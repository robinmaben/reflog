# Architecture

Quick reference for anyone working on reflog — covers both runtime modes, data flow, file layout, and key decisions.

## Runtime Modes

reflog runs in two modes. The React frontend is shared; only the backend differs.

### Desktop (Tauri) — primary

```
┌─────────────────────────────────────────┐
│              Tauri Shell                │
│  ┌───────────────────────────────────┐  │
│  │    OS Webview (React + Primer)    │  │
│  └──────────────┬────────────────────┘  │
│                IPC (invoke)             │
│  ┌──────────────┴────────────────────┐  │
│  │         Rust Backend              │  │
│  │  Commands (read)  Collectors (write) │
│  │        └──────┬──────┘            │  │
│  │          SQLite DB                │  │
│  └───────────────────────────────────┘  │
└─────────────────────────────────────────┘
```

- Single process. No HTTP server.
- Frontend calls Rust via `window.__TAURI_INTERNALS__` → `invoke()`.
- `api.ts` detects Tauri at runtime and routes calls accordingly.
- Background collectors run on a timer (10s delay, then every 5 min).
- Refresh button triggers `run_all_collectors()` synchronously.
- Auth: shells out to `az.cmd` (Windows) / `az` (macOS/Linux) for ADO tokens.

### Web (FastAPI) — fallback

```
PS/Python collectors → SQLite DB ← FastAPI (:8000) ← React+Vite (:5173)
```

- Two processes: API server + Vite dev server.
- Frontend uses standard `fetch()` to `localhost:8000`.
- Collectors are PowerShell/Python scripts run manually or via `run.py`.
- Auth: `run.py` calls `az.cmd` before collection.

## Data Flow

```
1. Collectors fetch data from ADO REST API + local git repos
2. Data is written to SQLite (INSERT OR REPLACE / ON CONFLICT DO UPDATE)
3. Frontend queries backend (IPC or HTTP), which reads SQLite
4. UI renders tables, board, activity log from the query results
```

All collectors are idempotent. Running them again overwrites stale data.

## SQLite Schema (9 tables)

| Table | Purpose | Key |
|-------|---------|-----|
| `repos` | Tracked repositories | name |
| `branches` | Local + worktree branches per repo | repo_id, name |
| `branch_commits` | Last 10 commits per branch (v2) | branch_id, hash |
| `pull_requests` | PRs (mine, reviewing, completed) | repo_id, pr_id |
| `pr_threads` | PR review thread content (v2) | pr_id, thread_id |
| `builds` | Pipeline builds per repo | repo_id, pipeline_id, build_number |
| `agent_sessions` | Copilot/Claude sessions | session_id |
| `board_items` | Kanban cards with position ordering | id |
| `settings` | UI preferences (theme, layout, etc.) | key |

Schema source: `schema.sql`

## File Layout

```
control-center/
├── api/server.py              # FastAPI backend (web mode only)
├── collectors/                # PowerShell/Python collectors (web mode only)
│   ├── git_collector.ps1
│   ├── pr_collector.ps1
│   ├── build_collector.ps1
│   ├── agent_collector.py
│   └── board_collector.py
├── config.yaml                # User config (gitignored) — ADO org, repos, paths
├── config.template.yaml       # Template for config.yaml
├── schema.sql                 # SQLite schema definition
├── run.py                     # Web mode entry point
├── init_db.py                 # DB initializer
├── ui/
│   ├── src/
│   │   ├── api.ts             # Dual-mode API client (Tauri IPC or HTTP fetch)
│   │   ├── App.tsx            # Router + demo mode detection
│   │   ├── components/
│   │   │   └── HeroBar.tsx    # Top bar: nav, stats, refresh, settings
│   │   ├── pages/
│   │   │   ├── Overview.tsx   # Main view: repo filter → tabs → tables → detail panel
│   │   │   ├── Board.tsx      # Kanban: 5 columns, @dnd-kit drag-and-drop
│   │   │   ├── Settings.tsx   # Config editor
│   │   │   └── Setup.tsx      # First-run onboarding
│   │   └── index.css          # Global styles
│   ├── src-tauri/
│   │   ├── src/
│   │   │   ├── main.rs        # Tauri builder + background collector timer
│   │   │   ├── ado.rs         # ADO auth (az CLI) + REST GET helper
│   │   │   ├── config.rs      # YAML config loader
│   │   │   ├── db.rs          # SQLite connection + generic query_to_json()
│   │   │   ├── models.rs      # Rust structs for all entities
│   │   │   ├── demo.rs        # Demo DB seeder
│   │   │   ├── collectors/    # Rust collectors (git, PR, build, session, board)
│   │   │   └── commands/      # Tauri IPC commands (data, board, settings, status, worktree)
│   │   ├── Cargo.toml         # Rust dependencies
│   │   └── tauri.conf.json    # Tauri app config
│   └── vite.config.ts         # Vite config (strictPort, TAURI_ env prefix)
├── docs/
│   └── ARCHITECTURE.md        # ← you are here
├── spec.md                    # Product spec (UI design decisions)
└── plan.md                    # Development plan + phase tracking
```

## Key Design Decisions

### Dual-mode API client (`api.ts`)
```typescript
const isTauri = '__TAURI_INTERNALS__' in window;

// Every API function checks this:
if (isTauri) {
  return invoke('command_name', { args });
} else {
  return fetch(`http://localhost:8000/api/...`).then(r => r.json());
}
```
One frontend codebase, two backends. The detection happens once at module load.

### Primer React v38
Using `@primer/react` v38 (GitHub's design system). Important constraints:
- **No `Box` component** — removed in v38. Use `<div>` with inline styles.
- **No `sx` prop** — removed in v38. Use `style` or `block` prop.
- **`Tooltip` needs interactive children** — wrap with `<IconButton>`, not `<span>`.

### @dnd-kit drag-and-drop
Board uses `@dnd-kit/core` v6 + `@dnd-kit/sortable` v10.
- `DragEndEvent`, `DragOverEvent`, `DragStartEvent` are **types only** — must use `import type`.
- Kanban columns use `useDroppable`; cards use `useSortable`.
- Position-based ordering: each card has a `position` column in SQLite.

### Board auto-sync
After collection, `_sync_board_from_data()` automatically:
- Creates board items for user branches → `in_progress`
- Creates items for active PRs → `to_be_released`
- Moves merged PR items → `done`

### Config
All ADO identifiers live in `config.yaml` (gitignored):
- ADO org, project, project_id, base_url, api_version
- User display_name, id, email
- Per-repo: GUID, local paths, worktree_root, pipeline definitions
- Todo source/output paths (for Obsidian sync)

## Collector Details

Each collector fetches data and upserts into SQLite:

| Collector | Source | What it does |
|-----------|--------|-------------|
| **git** | Local repos | Scans branches + worktrees, extracts last commit metadata, stores last 10 commits per branch |
| **PR** | ADO REST API | Fetches my active + reviewing + recent completed PRs, thread counts, reviewer votes, thread comment bodies |
| **build** | ADO REST API | Fetches recent builds per pipeline, extracts PR ID from source branch, requester, duration. Failed build step details fetched on-demand |
| **session** | Filesystem | Scans copilot-worktree-* and .claude/ dirs, classifies by mtime |
| **board** | DB + markdown | Auto-populates from PR/branch data, syncs with Obsidian markdown file |

Both Rust and PowerShell/Python collectors exist with ~95% feature parity. The Rust versions are used in Tauri mode; PS/Python in web mode.

## Demo Mode

Append `?demo` to the URL (or pass `demo: true` to IPC commands). Uses a separate `demo.db` seeded with deterministic fake data (Random seed 42). Useful for screenshots and testing without real ADO credentials.
