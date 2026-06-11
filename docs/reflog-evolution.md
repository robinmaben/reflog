# Reflog → xTerm: Evolution Analysis

## Where Reflog Is Today

Reflog is a **local engineering dashboard** — a read-heavy, UI-heavy bird's-eye view across Azure DevOps repos. It answers: *"What's the current state of my PRs, branches, builds, and tasks?"*

**Strengths worth keeping**:
- Dual Tauri/Web architecture (proven, lightweight, ~5 MB native binary)
- Clean collector → SQLite → UI pipeline
- Rich contextual detail panels (PR threads, build failures, commit timelines)
- Demo mode with deterministic seed data
- Background auto-collection in Tauri mode

**The gap you identified**: Reflog shows you *what happened* but doesn't help you *do things*. It's a read-only dashboard when what you actually need during a coding session is an operational workspace.

---

## The Core Reframe: From Dashboard to Workspace

The Solo thesis — and your xTerm direction — points to a different job:

| | Reflog today | Where it should go |
| --- | --- | --- |
| **Primary job** | "Show me the state of my repos" | "Run my agents and stack, keep everything healthy, give me context when I need it" |
| **Interaction mode** | Read-mostly, refresh-driven | Interactive — type into terminals, start/stop processes, respond to agent prompts |
| **Data flow** | Periodic batch collection → database → UI tables | Live process supervision → real-time status + on-demand enrichment from ADO |
| **Value moment** | When you open the app to check status | Every second it's running alongside your editor |
| **Session model** | Open, glance, close | Open at start of work, runs all day, close when done |

---

## What to Keep, What to Drop, What to Add

### Keep (Reflog's real advantages)

1. **Tauri + Rust + React architecture** — this is exactly what Solo uses and it's proven for this category. You already have the hard parts working.
2. **ADO integration** — Solo has zero awareness of your repos, PRs, or builds. Your ADO collectors are a genuine differentiator that Solo can't match.
3. **SQLite local-first data** — right storage model for a local workspace.
4. **Config-as-YAML** — aligns with the shared-manifest pattern.
5. **Primer design system** — clean, accessible, familiar to developers.

### Drop or Demote

1. **Full-page table views as the primary surface** — tables of PRs, branches, and builds are useful but they shouldn't be the *main thing*. Demote them to a context panel or "intel" sidebar that enriches the workspace view.
2. **The kanban board as a separate tab** — the board duplicates ADO work items. It's better replaced by process-aware cards (running agent, running dev server, crashed queue worker) that reflect what you're actually doing *right now*.
3. **The activity log as a standalone view** — fold activity into per-process log buffers and notifications.
4. **Batch-only collection model** — the 5-minute poll cycle is fine for background enrichment, but the primary interaction model should be real-time process supervision, not periodic data refresh.

### Add (the workspace layer)

These are ordered by impact, not difficulty:

#### 1. Managed Process Supervision (the biggest missing piece)

Let users define commands in config.yaml and run them from the app:

```yaml
# Evolution of your existing config.yaml
workspaces:
  my-service:
    path: ~/Projects/my-service
    processes:
      - name: API Server
        command: npm run dev
        auto_restart: true
      - name: Queue Worker
        command: python manage.py runworker
        auto_restart: true
        watch: ["*.py"]
      - name: Claude Code
        command: claude
        type: agent
    ado:
      repo_guid: "..."
      pipelines: [123, 456]
```

Each process gets a PTY-backed terminal, lifecycle state (running/stopped/crashed/restarting), and crash detection with rate-limited auto-restart. You already have the Rust backend; add a process supervisor module alongside your existing collectors.

#### 2. Unified Sidebar with Live Status

Replace the current tab-based layout with a workspace sidebar:

```
┌─────────────┬────────────────────────────────────┐
│ WORKSPACE   │                                    │
│             │  [Active terminal / detail view]   │
│ ■ API Server│                                    │
│   Running   │  $ npm run dev                     │
│ ■ Worker    │  > Server listening on :3000       │
│   Crashed ⚠ │  > Connected to Redis              │
│ ■ Claude    │  > ...                             │
│   Working   │                                    │
│             │                                    │
│ ─────────── │                                    │
│ CONTEXT     │                                    │
│ 2 PRs open  │                                    │
│ Build ✓     │                                    │
│ 3 threads   │                                    │
│             │                                    │
└─────────────┴────────────────────────────────────┘
```

The sidebar shows two things: *active processes* (what's running right now) on top, and *enriched context* (your ADO data, compacted) at the bottom. Clicking a process shows its terminal. Clicking a context item opens a detail panel like you already have.

#### 3. MCP Bridge

Expose process state, logs, and ADO context to external agents through MCP:

```
MCP tools your agents could call:
  - list_processes()     → [{name, state, pid}]
  - get_logs(name, n)    → last N lines of output
  - restart(name)        → restart a managed process
  - get_prs()            → your current open PRs
  - get_build_status()   → latest build for current branch
  - get_pr_threads(id)   → unresolved review comments
```

This is where reflog's ADO data becomes uniquely powerful: your agents can ask "are there unresolved PR threads on this branch?" or "did the last build pass?" before writing code. Solo can't do this because it has no repo awareness.

#### 4. Notifications and Attention Routing

You already have crash data and build failure data. Surface them proactively:

- Native OS notifications when a process crashes or a build fails
- Badge counts on sidebar items (unresolved threads, failed builds)
- A simple attention queue: "Worker crashed 2 min ago", "PR #1234 has new comments"

#### 5. Trust and Safety (if you share config)

If config.yaml is committed to repos, add a trust review step when commands change after `git pull`. This prevents a teammate from accidentally (or maliciously) adding a command that runs on your machine.

---

## Evolution Path (Phased)

### Phase 1: Process Supervisor Core
**Goal**: Run and monitor commands from the app.

- Add a process supervisor module in Rust (start/stop/restart, PID tracking, crash detection)
- Add PTY-backed interactive terminals (you can use `portable-pty` or `tokio-pty-process`)
- Add process definitions to config.yaml alongside existing repo config
- Replace the current tab layout with a sidebar + terminal content area
- Keep existing ADO collectors running in the background — they now enrich the sidebar context section

**What changes in the UI**: The primary view shifts from tables to terminals. ADO data moves from "the main thing" to "helpful context alongside what you're doing."

### Phase 2: Agent Awareness + MCP
**Goal**: Agents can see your stack and your repos.

- Add an MCP server in the Rust backend
- Expose process lifecycle, log tailing, and restart as MCP tools
- Expose ADO data (PRs, builds, threads) as MCP read-only tools
- Agent processes get a `type: agent` flag with working/idle detection

**Why this matters**: No other tool in this space can combine local process supervision with ADO repo context for agents. This is reflog's unique position.

### Phase 3: Keyboard-First UX + Notifications
**Goal**: Daily-driver polish.

- Command palette for all actions (start process, open PR, switch workspace)
- Keyboard shortcuts for common flows (restart process, next/prev terminal)
- Native notifications for crashes, build failures, and new PR threads
- Attention badges on sidebar items

### Phase 4: Team Sharing
**Goal**: Teammates can use the same workspace definition.

- Split config into shared manifest (committed) and local overrides (gitignored)
- Trust review for changed commands after git operations
- "Open in editor" action per workspace

---

## Architectural Delta

What you need to add to the existing Rust backend:

```
core/src/
├── collectors/        ← KEEP (git, prs, builds, sessions)
├── commands/          ← KEEP (Tauri IPC handlers)
├── db/                ← KEEP (SQLite layer)
├── models/            ← KEEP (data types)
│
│  NEW MODULES:
├── supervisor/
│   ├── mod.rs         ← ProcessSupervisor: start, stop, restart, state machine
│   ├── pty.rs         ← PTY allocation and I/O bridging
│   ├── restart.rs     ← Crash detection, rate limiting, file-watch triggers
│   └── orphan.rs      ← PID tracking and orphan recovery on app restart
│
├── mcp/
│   ├── mod.rs         ← MCP server setup
│   ├── process_tools.rs  ← list_processes, get_logs, restart
│   └── ado_tools.rs      ← get_prs, get_build_status, get_threads
│
└── notify/
    └── mod.rs         ← Native notification dispatch (crash, build fail, new threads)
```

The frontend shift is mostly layout, not new pages:
- `Overview.tsx` → `Workspace.tsx` (sidebar + terminal area)
- Existing detail panels and tables become components *within* the sidebar context section
- New `Terminal.tsx` component using xterm.js (fits naturally in a project called "xTerm")

---

## The Unique Position

Solo is a *generic* process workspace — it knows nothing about your code, your PRs, or your build pipelines. It just runs commands and lets agents see output.

Reflog evolved into xTerm would be a *context-aware* developer workspace:

| Capability | Solo | Reflog → xTerm |
| --- | --- | --- |
| Run and supervise processes | ✓ | ✓ |
| Interactive terminals | ✓ | ✓ |
| Auto-restart on crash | ✓ | ✓ |
| MCP bridge for agents | ✓ (process state only) | ✓ (process state + repo context) |
| PR awareness | ✗ | ✓ (threads, votes, status) |
| Build awareness | ✗ | ✓ (pipeline results, failed steps) |
| Branch + commit context | ✗ | ✓ (recent commits, linked PRs) |
| Agent session tracking | ✗ | ✓ (Copilot/Claude session detection) |
| Team config sharing | ✓ (solo.yml) | ✓ (config.yaml) |
| Keyboard-first UX | ✓ | Needs work |
| Trust review for commands | ✓ | Needs work |

The two rightmost columns that are unique to your product — repo-aware MCP and integrated ADO context — are exactly the things an AI agent needs to write better code. That's the positioning edge.

---

## Summary

Reflog doesn't need a rewrite. It needs a **center-of-gravity shift**:

1. **From tables to terminals** — the primary surface becomes interactive process supervision, not read-only data tables.
2. **From periodic refresh to live state** — processes update in real time; ADO data enriches in the background.
3. **From dashboard to workspace** — something you leave open all day, not something you check and close.
4. **From read-only to actionable** — start, stop, restart, type into agents, approve PRs, all without leaving.

The existing ADO integration, Tauri architecture, and data model are all assets. The evolution is additive: a process supervisor, a terminal runtime, an MCP bridge, and a layout change.
