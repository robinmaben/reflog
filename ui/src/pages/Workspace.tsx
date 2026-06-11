import { useState, useCallback, useEffect, useRef } from 'react'
import { IconButton, Tooltip } from '@primer/react'
import { PlusIcon, XIcon, ChevronDownIcon, ChevronUpIcon, SyncIcon, PlayIcon, StopIcon } from '@primer/octicons-react'
import Terminal from '../components/Terminal'
import {
  supervisorLoadConfig,
  supervisorList,
  supervisorStart,
  supervisorStop,
  supervisorRestart,
  supervisorRunCommand,
  fetchPullRequests,
  fetchBranches,
  fetchBuilds,
  type ProcessInfo,
} from '../api'

interface Tab {
  id: string
  sessionId: string
  title: string
  exited: boolean
}

// Initialized to 1 — the first tab is created with index 1 in useState.
// Each subsequent addTab() increments this before calling makeTab().
let tabCounter = 1

function makeTab(index: number): Tab {
  const sessionId = crypto.randomUUID()
  return { id: sessionId, sessionId, title: `Shell ${index}`, exited: false }
}

// ─── Status badge helpers ──────────────────────────────────────────────────────

function statusColor(proc: ProcessInfo): string {
  switch (proc.status.state) {
    case 'running': return '#1a7f37'
    case 'crashed': return '#d1242f'
    case 'restarting': return '#f0883e'
    default: return '#57606a'
  }
}

function statusLabel(proc: ProcessInfo): string {
  switch (proc.status.state) {
    case 'running': return `running (pid ${'pid' in proc.status ? proc.status.pid : ''})`
    case 'crashed': return `crashed (${'exit_code' in proc.status ? proc.status.exit_code : ''})`
    case 'restarting': return 'restarting…'
    default: return 'stopped'
  }
}

// ─── Supervisor Sidebar ────────────────────────────────────────────────────────

function SupervisorSidebar() {
  const [processes, setProcesses] = useState<ProcessInfo[]>([])
  const [loadError, setLoadError] = useState<string | null>(null)
  const [actionError, setActionError] = useState<string | null>(null)
  const [openCommands, setOpenCommands] = useState<string | null>(null) // Phase 8
  const pollRef = useRef<number | undefined>(undefined)

  const refresh = useCallback(async () => {
    try {
      const list = await supervisorList()
      setProcesses(list)
    } catch (_) {
      // Supervisor not loaded yet — ignore
    }
  }, [])

  const loadConfig = useCallback(async () => {
    setLoadError(null)
    try {
      await supervisorLoadConfig()
      await refresh()
    } catch (e) {
      setLoadError(e instanceof Error ? e.message : String(e))
    }
  }, [refresh])

  const handleStart = useCallback(async (name: string) => {
    setActionError(null)
    try {
      await supervisorStart(name)
      await refresh()
    } catch (e) {
      setActionError(`Start failed: ${e}`)
    }
  }, [refresh])

  const handleStop = useCallback(async (name: string) => {
    setActionError(null)
    try {
      await supervisorStop(name)
      await refresh()
    } catch (e) {
      setActionError(`Stop failed: ${e}`)
    }
  }, [refresh])

  const handleRestart = useCallback(async (name: string) => {
    setActionError(null)
    try {
      await supervisorRestart(name)
      await refresh()
    } catch (e) {
      setActionError(`Restart failed: ${e}`)
    }
  }, [refresh])

  // Phase 8: run a named quick-action command
  const handleRunCommand = useCallback(async (name: string, key: string) => {
    setActionError(null)
    setOpenCommands(null)
    try {
      await supervisorRunCommand(name, key)
    } catch (e) {
      setActionError(`Command failed: ${e}`)
    }
  }, [])

  useEffect(() => {
    refresh()
    // Phase 7: event-driven updates from Rust supervisor
    let unlistenFn: (() => void) | undefined
    import('@tauri-apps/api/event').then(({ listen }) => {
      listen('supervisor-update', () => { refresh() })
        .then((unlisten) => { unlistenFn = unlisten })
    })
    // Keep a slow poll as background sync (every 10s instead of 3s)
    pollRef.current = window.setInterval(refresh, 10_000)
    return () => {
      window.clearInterval(pollRef.current)
      unlistenFn?.()
    }
  }, [refresh])

  return (
    <div
      data-testid="supervisor-sidebar"
      style={{
        width: 220,
        flexShrink: 0,
        borderRight: '1px solid #d0d7de',
        background: '#f6f8fa',
        display: 'flex',
        flexDirection: 'column',
        overflow: 'hidden',
      }}
    >
      {/* Header */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        padding: '8px 10px 6px',
        borderBottom: '1px solid #d0d7de',
        flexShrink: 0,
      }}>
        <span style={{ fontWeight: 600, fontSize: 11, color: '#656d76', textTransform: 'uppercase', letterSpacing: '0.05em' }}>
          Processes
        </span>
        <div style={{ display: 'flex', gap: 4 }}>
          <Tooltip text="Refresh" direction="e">
            <IconButton icon={SyncIcon} variant="invisible" size="small" aria-label="Refresh processes" onClick={refresh} />
          </Tooltip>
          <button
            onClick={loadConfig}
            style={{
              fontSize: 10, padding: '2px 6px', cursor: 'pointer',
              background: '#0969da', color: '#fff', border: 'none', borderRadius: 4,
            }}
          >
            Load YAML
          </button>
        </div>
      </div>

      {/* Error banners */}
      {(loadError || actionError) && (
        <div style={{ padding: '6px 10px', fontSize: 11, color: '#d1242f', background: '#fff1f0', flexShrink: 0 }}>
          {loadError || actionError}
        </div>
      )}

      {/* Process list */}
      <div style={{ flex: 1, overflow: 'auto' }}>
        {processes.length === 0 ? (
          <div style={{ padding: '12px 10px', fontSize: 11, color: '#57606a' }}>
            No processes.<br />Add them to <code>reflog.yaml</code> and click Load YAML.
          </div>
        ) : (
          processes.map((proc) => (
            <div
              key={proc.name}
              data-testid={`proc-${proc.name}`}
              style={{ padding: '8px 10px', borderBottom: '1px solid #eaeef2' }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 2 }}>
                <span style={{
                  width: 8, height: 8, borderRadius: '50%',
                  background: statusColor(proc), flexShrink: 0,
                }} />
                <span style={{ fontWeight: 600, fontSize: 12, color: '#1f2328', flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {proc.name}
                </span>
                {/* Phase 7: attention badge on crash */}
                {proc.status.state === 'crashed' && (
                  <span title={`Crashed (exit code: ${'exit_code' in proc.status ? proc.status.exit_code : '?'})`}
                    style={{ fontSize: 9, background: '#d1242f', color: '#fff', borderRadius: 999, padding: '1px 5px', fontWeight: 700 }}>
                    !
                  </span>
                )}
              </div>
              <div style={{ fontSize: 11, color: statusColor(proc), paddingLeft: 14, marginBottom: 4 }}>
                {statusLabel(proc)}
                {proc.restart_count > 0 && (
                  <span style={{ color: '#57606a', marginLeft: 4 }}>({proc.restart_count}↺)</span>
                )}
              </div>
              <div style={{ display: 'flex', gap: 4, paddingLeft: 14 }}>
                {proc.status.state !== 'running' && proc.status.state !== 'restarting' && (
                  <button
                    aria-label={`Start ${proc.name}`}
                    onClick={() => handleStart(proc.name)}
                    style={{ fontSize: 10, padding: '2px 6px', cursor: 'pointer', background: '#1a7f37', color: '#fff', border: 'none', borderRadius: 4, display: 'flex', alignItems: 'center', gap: 2 }}
                  >
                    <PlayIcon size={10} /> Start
                  </button>
                )}
                {(proc.status.state === 'running' || proc.status.state === 'restarting') && (
                  <button
                    aria-label={`Stop ${proc.name}`}
                    onClick={() => handleStop(proc.name)}
                    style={{ fontSize: 10, padding: '2px 6px', cursor: 'pointer', background: '#d1242f', color: '#fff', border: 'none', borderRadius: 4, display: 'flex', alignItems: 'center', gap: 2 }}
                  >
                    <StopIcon size={10} /> Stop
                  </button>
                )}
                <button
                  aria-label={`Restart ${proc.name}`}
                  onClick={() => handleRestart(proc.name)}
                  style={{ fontSize: 10, padding: '2px 6px', cursor: 'pointer', background: '#f6f8fa', color: '#1f2328', border: '1px solid #d0d7de', borderRadius: 4, display: 'flex', alignItems: 'center', gap: 2 }}
                >
                  <SyncIcon size={10} /> Restart
                </button>
              </div>
              {/* Phase 8: named quick-action commands */}
              {proc.commands.length > 0 && (
                <div style={{ paddingLeft: 14, marginTop: 4, position: 'relative' }}>
                  <button
                    onClick={() => setOpenCommands(openCommands === proc.name ? null : proc.name)}
                    style={{ fontSize: 10, padding: '2px 6px', cursor: 'pointer', background: '#f6f8fa', color: '#0969da', border: '1px solid #d0d7de', borderRadius: 4 }}
                  >
                    ⚡ Commands ▾
                  </button>
                  {openCommands === proc.name && (
                    <div style={{
                      position: 'absolute', left: 0, top: 22, zIndex: 10,
                      background: '#fff', border: '1px solid #d0d7de', borderRadius: 6,
                      boxShadow: '0 2px 8px rgba(0,0,0,0.15)', minWidth: 160,
                    }}>
                      {proc.commands.map((key) => (
                        <button
                          key={key}
                          onClick={() => handleRunCommand(proc.name, key)}
                          style={{
                            display: 'block', width: '100%', textAlign: 'left',
                            padding: '6px 10px', fontSize: 11, cursor: 'pointer',
                            background: 'none', border: 'none', borderBottom: '1px solid #eaeef2',
                            color: '#1f2328',
                          }}
                        >
                          {key}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>
          ))
        )}
      </div>
    </div>
  )
}

// ─── ADO Context Panel ─────────────────────────────────────────────────────────

type AdoTab = 'prs' | 'branches' | 'builds'

function AdoPanel() {
  const [open, setOpen] = useState(false)
  const [tab, setTab] = useState<AdoTab>('prs')
  const [prs, setPrs] = useState<any[]>([])
  const [branches, setBranches] = useState<any[]>([])
  const [builds, setBuilds] = useState<any[]>([])
  const [loading, setLoading] = useState(false)

  const loadData = useCallback(async (t: AdoTab) => {
    setLoading(true)
    try {
      if (t === 'prs') {
        const data = await fetchPullRequests()
        setPrs((data as any[]).slice(0, 20))
      } else if (t === 'branches') {
        const data = await fetchBranches()
        setBranches((data as any[]).slice(0, 20))
      } else {
        const data = await fetchBuilds()
        setBuilds((data as any[]).slice(0, 20))
      }
    } catch (_) {
      // Silently ignore — ADO not configured yet
    } finally {
      setLoading(false)
    }
  }, [])

  const toggle = () => {
    const next = !open
    setOpen(next)
    if (next) loadData(tab)
  }

  const switchTab = (t: AdoTab) => {
    setTab(t)
    if (open) loadData(t)
  }

  return (
    <div
      data-testid="ado-panel"
      style={{ flexShrink: 0, borderTop: '1px solid #d0d7de', background: '#f6f8fa', display: 'flex', flexDirection: 'column' }}
    >
      <div
        onClick={toggle}
        style={{ display: 'flex', alignItems: 'center', gap: 6, padding: '4px 10px', cursor: 'pointer', userSelect: 'none', height: 28 }}
      >
        {open ? <ChevronDownIcon size={14} /> : <ChevronUpIcon size={14} />}
        <span style={{ fontSize: 11, fontWeight: 600, color: '#656d76', textTransform: 'uppercase', letterSpacing: '0.05em' }}>
          ADO Context
        </span>
      </div>

      {open && (
        <div style={{ height: 240, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
          <div style={{ display: 'flex', gap: 0, borderBottom: '1px solid #d0d7de', flexShrink: 0, padding: '0 8px' }}>
            {(['prs', 'branches', 'builds'] as AdoTab[]).map((t) => (
              <button
                key={t}
                onClick={() => switchTab(t)}
                style={{
                  fontSize: 11, padding: '4px 10px', cursor: 'pointer', background: 'none', border: 'none',
                  borderBottom: tab === t ? '2px solid #0969da' : '2px solid transparent',
                  fontWeight: tab === t ? 600 : 400,
                  color: tab === t ? '#1f2328' : '#656d76',
                }}
              >
                {t === 'prs' ? 'Pull Requests' : t === 'branches' ? 'Branches' : 'Builds'}
              </button>
            ))}
            <button
              onClick={() => loadData(tab)}
              style={{ marginLeft: 'auto', fontSize: 11, padding: '4px 8px', cursor: 'pointer', background: 'none', border: 'none', color: '#0969da' }}
            >
              ↻ Refresh
            </button>
          </div>

          <div style={{ flex: 1, overflow: 'auto', padding: '4px 0' }}>
            {loading && (
              <div style={{ padding: '12px 10px', fontSize: 12, color: '#57606a' }}>Loading…</div>
            )}
            {!loading && tab === 'prs' && (
              prs.length === 0
                ? <div style={{ padding: '12px 10px', fontSize: 12, color: '#57606a' }}>No pull requests found.</div>
                : prs.map((pr, i) => (
                  <div key={pr.id ?? i} style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '4px 12px', fontSize: 12, borderBottom: '1px solid #eaeef2' }}>
                    <span style={{ color: '#0969da', fontWeight: 500, minWidth: 40 }}>#{pr.pr_id ?? pr.id}</span>
                    <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{pr.title}</span>
                    <span style={{ fontSize: 11, color: '#57606a', flexShrink: 0 }}>{pr.status}</span>
                  </div>
                ))
            )}
            {!loading && tab === 'branches' && (
              branches.length === 0
                ? <div style={{ padding: '12px 10px', fontSize: 12, color: '#57606a' }}>No branches found.</div>
                : branches.map((b, i) => (
                  <div key={b.id ?? i} style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '4px 12px', fontSize: 12, borderBottom: '1px solid #eaeef2' }}>
                    <span style={{ fontFamily: 'monospace', flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{b.name}</span>
                    <span style={{ fontSize: 11, color: '#57606a', flexShrink: 0 }}>{b.creator_name ?? b.author}</span>
                  </div>
                ))
            )}
            {!loading && tab === 'builds' && (
              builds.length === 0
                ? <div style={{ padding: '12px 10px', fontSize: 12, color: '#57606a' }}>No builds found.</div>
                : builds.map((b, i) => (
                  <div key={b.id ?? i} style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '4px 12px', fontSize: 12, borderBottom: '1px solid #eaeef2' }}>
                    <span style={{ color: '#0969da', minWidth: 50 }}>#{b.build_number ?? b.id}</span>
                    <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{b.pipeline_name ?? b.definition}</span>
                    <span style={{ fontSize: 11, color: b.result === 'succeeded' ? '#1a7f37' : b.result === 'failed' ? '#d1242f' : '#57606a', flexShrink: 0 }}>
                      {b.result ?? b.status}
                    </span>
                  </div>
                ))
            )}
          </div>
        </div>
      )}
    </div>
  )
}

// ─── Main Workspace ────────────────────────────────────────────────────────────

export default function Workspace() {
  const [tabs, setTabs] = useState<Tab[]>(() => [makeTab(1)])
  const [activeId, setActiveId] = useState<string>(() => tabs[0].id)

  const addTab = useCallback(() => {
    tabCounter += 1
    const tab = makeTab(tabCounter)
    setTabs((prev) => [...prev, tab])
    setActiveId(tab.id)
  }, [])

  const closeTab = useCallback(
    (id: string) => {
      // Phase 5: explicitly kill the PTY so the shell exits (navigation away does NOT kill it)
      import('@tauri-apps/api/core').then(({ invoke }) => {
        invoke('pty_kill', { sessionId: id }).catch(() => {})
      })
      setTabs((prev) => {
        const next = prev.filter((t) => t.id !== id)
        if (id === activeId && next.length > 0) {
          setActiveId(next[next.length - 1].id)
        }
        return next
      })
    },
    [activeId],
  )

  const markExited = useCallback((id: string) => {
    setTabs((prev) =>
      prev.map((t) => (t.id === id ? { ...t, exited: true } : t)),
    )
  }, [])

  return (
    <div className="ws-root">

      {/* ── Left sidebar: supervisor ── */}
      <SupervisorSidebar />

      {/* ── Right: terminal area + ADO panel ── */}
      <div className="ws-right">

        {/* Tab strip */}
        <div className="ws-tabs">
          {tabs.map((tab) => (
            <div
              key={tab.id}
              onClick={() => setActiveId(tab.id)}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 8,
                padding: '6px 12px',
                cursor: 'pointer',
                fontSize: 13,
                fontWeight: tab.id === activeId ? 600 : 400,
                color: tab.exited ? '#d1242f' : tab.id === activeId ? '#1f2328' : '#656d76',
                borderBottom: tab.id === activeId ? '2px solid #0969da' : '2px solid transparent',
                userSelect: 'none',
              }}
            >
              <span>{tab.title}{tab.exited ? ' [exited]' : ''}</span>
              <Tooltip text={`Close ${tab.title}`} direction="s">
                <IconButton
                  icon={XIcon}
                  variant="invisible"
                  size="small"
                  aria-label={`Close ${tab.title}`}
                  onClick={(e) => { e.stopPropagation(); closeTab(tab.id) }}
                />
              </Tooltip>
            </div>
          ))}

          <Tooltip text="New terminal tab" direction="s">
            <IconButton
              icon={PlusIcon}
              variant="invisible"
              size="small"
              aria-label="New terminal tab"
              onClick={addTab}
            />
          </Tooltip>
        </div>

        {/* Terminal panels — absolutely positioned to fill available space */}
        <div className="ws-terminal-area">
          {tabs.map((tab) => (
            <div
              key={tab.id}
              className="ws-terminal-pane"
              style={{ display: tab.id === activeId ? 'block' : 'none' }}
            >
              <Terminal
                sessionId={tab.sessionId}
                onExit={() => markExited(tab.id)}
              />
            </div>
          ))}

          {tabs.length === 0 && (
            <div style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              height: '100%',
              color: '#656d76',
              fontSize: 13,
            }}>
              No terminal tabs open.{' '}
              <button
                onClick={addTab}
                style={{ marginLeft: 6, color: '#0969da', background: 'none', border: 'none', cursor: 'pointer', fontSize: 13 }}
              >
                Open one
              </button>
            </div>
          )}
        </div>

        {/* ADO context panel (Phase 3) */}
        <div className="ws-ado">
          <AdoPanel />
        </div>
      </div>
    </div>
  )
}
