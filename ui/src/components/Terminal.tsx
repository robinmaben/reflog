import { useEffect, useRef } from 'react'
import { Terminal as XTerm } from '@xterm/xterm'
import type { ITheme } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import { WebglAddon } from '@xterm/addon-webgl'
import '@xterm/xterm/css/xterm.css'

// Primer-based ANSI palette using Primer dark surface colors.
// The terminal box always uses a dark background (universal convention)
// even when the surrounding UI chrome is Primer light.
const PRIMER_TERMINAL_THEME: ITheme = {
  background: '#1c2128',
  foreground: '#adbac7',
  cursor: '#adbac7',
  cursorAccent: '#1c2128',
  selectionBackground: '#264f7840',
  // ANSI 0-7
  black: '#1c2128',
  red: '#ff7b72',
  green: '#3fb950',
  yellow: '#d29922',
  blue: '#58a6ff',
  magenta: '#bc8cff',
  cyan: '#39c5cf',
  white: '#b3b1ad',
  // ANSI 8-15 (bright)
  brightBlack: '#6e7681',
  brightRed: '#ffa198',
  brightGreen: '#56d364',
  brightYellow: '#e3b341',
  brightBlue: '#79c0ff',
  brightMagenta: '#d2a8ff',
  brightCyan: '#56d4dd',
  brightWhite: '#f0f6fc',
}

interface TerminalProps {
  sessionId: string
  shell?: string
  cwd?: string
  /** Called when the PTY read loop exits (process exited or window closed) */
  onExit?: () => void
  /** Extra CSS class applied to the container div */
  className?: string
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown
  }
}

function isTauri(): boolean {
  return typeof window !== 'undefined' && !!window.__TAURI_INTERNALS__
}

export default function Terminal({
  sessionId,
  shell,
  cwd,
  onExit,
  className,
}: TerminalProps) {
  const containerRef = useRef<HTMLDivElement>(null)
  const termRef = useRef<XTerm | null>(null)
  const fitRef = useRef<FitAddon | null>(null)

  useEffect(() => {
    if (!isTauri()) return

    const container = containerRef.current
    if (!container) return

    // ── Bootstrap xterm.js ──────────────────────────────────────────────
    const term = new XTerm({
      theme: PRIMER_TERMINAL_THEME,
      fontFamily: '"Cascadia Code", "Fira Code", "Consolas", monospace',
      fontSize: 13,
      lineHeight: 1.2,
      cursorStyle: 'bar',
      cursorBlink: true,
      scrollback: 1000,
      allowProposedApi: true,
    })

    const fitAddon = new FitAddon()
    term.loadAddon(fitAddon)
    term.open(container)

    const syncPtySize = () => {
      const dims = fitAddon.proposeDimensions()
      if (!dims) return
      import('@tauri-apps/api/core').then(({ invoke }) => {
        invoke('pty_resize', { sessionId, rows: dims.rows, cols: dims.cols }).catch(() => {})
      })
    }

    const fitTerminal = () => {
      fitAddon.fit()
      syncPtySize()
    }

    fitTerminal()

    try {
      const webglAddon = new WebglAddon()
      webglAddon.onContextLoss(() => { webglAddon.dispose() })
      term.loadAddon(webglAddon)
    } catch { /* fall back to DOM renderer */ }

    termRef.current = term
    fitRef.current = fitAddon

    const defaultShell = shell ?? (navigator.platform.startsWith('Win') ? 'pwsh.exe' : 'bash')
    const defaultCwd = cwd ?? '.'

    let unlistenOutput: (() => void) | undefined
    let unlistenExit: (() => void) | undefined
    let unlistenWindowResize: (() => void) | undefined
    let fitTimer: number | undefined
    let rafId: number | undefined
    let disposed = false

    rafId = window.requestAnimationFrame(() => {
      if (!disposed) fitTerminal()
    })

    fitTimer = window.setTimeout(() => {
      if (!disposed) fitTerminal()
    }, 40)

    const onWindowResize = () => {
      if (!disposed) fitTerminal()
    }
    window.addEventListener('resize', onWindowResize)

    import('@tauri-apps/api/window').then(({ getCurrentWindow }) => {
      if (disposed) return
      getCurrentWindow().onResized(() => {
        if (!disposed) fitTerminal()
      }).then((unlisten) => {
        if (disposed) {
          unlisten()
        } else {
          unlistenWindowResize = unlisten
        }
      }).catch(() => {})
    }).catch(() => {})

    // ── Attach to existing session OR spawn new one ─────────────────────
    // Phase 5: check if the PTY session is already alive (e.g. navigated away and back)
    Promise.all([
      import('@tauri-apps/api/core'),
      import('@tauri-apps/api/event'),
    ]).then(([{ invoke }, { listen }]) => {
      if (disposed) return

      // Listen for output events first so we don't miss output during attach
      listen<string>(`pty-output-${sessionId}`, (event) => {
        term.write(event.payload)
      }).then((unlisten) => {
        if (disposed) { unlisten() } else { unlistenOutput = unlisten }
      })

      listen<null>(`pty-exited-${sessionId}`, () => {
        onExit?.()
      }).then((unlisten) => {
        if (disposed) { unlisten() } else { unlistenExit = unlisten }
      })

      // Try to attach to existing session — replay scrollback if alive
      invoke<string | null>('pty_attach', { sessionId }).then((scrollback) => {
        if (scrollback !== null) {
          // Session alive: replay buffered output
          term.write(scrollback)
        } else {
          // No session: spawn fresh PTY
          invoke('pty_spawn', { shell: defaultShell, cwd: defaultCwd, sessionId })
            .catch((err: unknown) => {
              term.writeln(`\r\n\x1b[31mFailed to start shell: ${err}\x1b[0m\r\n`)
            })
        }
      })
    })

    // ── Forward user keystrokes → PTY ───────────────────────────────────
    const dataDispose = term.onData((data) => {
      import('@tauri-apps/api/core').then(({ invoke }) => {
        invoke('pty_write', { sessionId, data }).catch(() => {})
      })
    })

    // ── Resize PTY when container size changes ──────────────────────────
    const resizeObserver = new ResizeObserver(() => {
      fitTerminal()
    })
    resizeObserver.observe(container)

    // ── Cleanup: detach xterm.js but DO NOT kill the PTY ───────────────
    // The PTY stays alive in Rust so navigating away and back preserves the session.
    // The parent (Workspace) is responsible for calling pty_kill explicitly on tab close.
    return () => {
      disposed = true
      if (rafId !== undefined) window.cancelAnimationFrame(rafId)
      if (fitTimer !== undefined) window.clearTimeout(fitTimer)
      window.removeEventListener('resize', onWindowResize)
      resizeObserver.disconnect()
      dataDispose.dispose()
      unlistenOutput?.()
      unlistenExit?.()
      unlistenWindowResize?.()
      term.dispose()
      termRef.current = null
      fitRef.current = null
    }
  }, [sessionId]) // re-run only if sessionId changes

  if (!isTauri()) {
    return (
      <div
        data-testid="terminal-web-placeholder"
        style={{
          background: PRIMER_TERMINAL_THEME.background,
          color: PRIMER_TERMINAL_THEME.foreground,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          height: '100%',
          fontFamily: 'monospace',
          fontSize: 13,
          borderRadius: 6,
        }}
      >
        Terminal is only available in the desktop app.
      </div>
    )
  }

  return (
    <div
      ref={containerRef}
      data-testid="terminal-container"
      className={`reflog-terminal ${className || ''}`}
      style={{ width: '100%', height: '100%' }}
    />
  )
}
