# reflog — Product Spec

## Purpose

A single screen to understand where all my work stands — across repos, PRs, builds, and tasks. Designed for a senior engineer juggling multiple repos and workstreams. Named after git's reflog — your personal reference log.

**Brand**: reflog | getreflog.dev

Three experiences:

1. **Overview**: The primary working view — filterable tables of PRs, branches, builds, sessions. Detail panel for context.
2. **Reflog panel**: Reverse-chron activity feed for catching up after a break. Toggleable from the top bar.
3. **Board**: Kanban-style task management with PR/session linking.

---

## Experience 1: Overview (primary view)

### Layout
- **Repo filter** (top, full-width): Pill filters for All + each repo. Takes visual precedence — everything below is scoped to the selected repo.
- **Main area** (left): Category tabs (PRs, Branches, Builds, Sessions) with content tables
- **Hover card** (popup on click): Shows when an item is clicked — WHY context, branch, threads, reviewers, status. Dismisses on Esc, click outside, or ✕ button. Not a panel.

### Tabs (below repo filter)
PRs | Branches | Sessions | Builds | Activity Log

All tabs are scoped to the selected repo filter.

### PR View
- Split into **My PRs**, **Assigned to me** (red, unvoted reviews), and **Team PRs** sections
- Filter pills: Active (default) | Merged | Draft — toggleable (click active to uncheck = show all)
- Team PRs have **Created by** author filter pills (first names, derived from data)
- Team PRs show **Reviewer badges**: first name + vote icon per reviewer
- PR column: `#12345: Title` as one clickable link to ADO
- Columns: Repo, PR (linked), Status, Threads, Reviewers, Last pushed, Created at
- Everything sorted by most recent first

### Detail Panel (on click — persistent right side)

Clicking any row opens a detail panel on the right. Panel varies by entity type. Close via ✕ or Esc.

#### PR Detail
- **Header**: PR icon (colored by status) + title + ✕ close + external link
- **Why**: PR description excerpt (~300 chars)
- **Branch**: monospace blue pill + "Copy" button
- **Build status**: Latest build for this PR's branch — result badge + duration + link
- **Threads**: Active + resolved count. If active > 0, show inline thread previews:
  - Each thread: comment author, first ~100 chars, "Resolve" button
  - Compact: collapsed by default, expand on click
- **Reviewers**: Name + vote badge (Approved/Waiting/Rejected) as a vertical list
- **Vote**: Current user's vote status
- **Board card**: If linked to a board item, show column position + "Move to Today" quick action
- **Actions**:
  - Approve PR (one-click vote=10)
  - Copy branch name
  - Open in embedded terminal (Tauri shell)
- **Copilot Summary** (planned): Button that invokes copilot-sdk on-click to generate 1-2 line summary

#### Branch Detail
- **Header**: Branch name + repo + worktree badge (if applicable)
- **Commit timeline**: Last 10 commits in reverse chronological order
  - Each: hash (short), message, author, relative time
  - Visual: vertical line with commit dots (mini git-log)
- **Linked PR**: If a PR exists for this branch, show PR title + status + thread count
- **Actions**:
  - Copy branch name
  - Open in embedded terminal

#### Build Detail
- **Header**: Pipeline name + build number + result badge
- **Meta**: Started by (requester), start time, end time, duration
- **Branch/PR**: Source branch + linked PR ID (if PR build)
- **Failed steps** (only for failed builds): Step name, error message, duration
  - Fetched from `/_apis/build/builds/{id}/timeline` on demand, not pre-collected
  - Only shown when result = failed
- **Actions**:
  - Retry build (only if build is expired — ADO builds expire after 30 days)
  - Open build in ADO

### Build Table (enriched)
- Columns: Repo, Pipeline, Build #, Result, Branch/PR, Started by, Duration, When
- Failed builds show expandable row with step failure details
- Duration calculated from `start_time` to `finish_time`

### Branch Table (enriched)
- Columns: Repo, Branch, Last Commit, Commit count, Age
- Clickable rows open branch detail with commit timeline

### Embedded Terminal
Tauri supports `tauri-plugin-shell` for spawning processes. The detail panel can embed a terminal pane that:
- Opens the correct worktree/repo directory
- Resumes or starts a shell session for that branch context
- Stays docked in the detail panel area

---

## Experience 2: Activity Log (tab)

### What it is
A tab alongside PRs/Branches/Sessions/Builds — at the same level, scoped by the same repo filter. Uses the `HistoryIcon` (git reflog icon).

### Filters
- **My Activity** (default): PRs I created/merged, my failed builds
- **Team Activity**: All above + team PR creates/updates + team build starts (limited view — we only know PR metadata and build triggers, not their full context)

### What it shows
Reverse-chronological git-log-style timeline with colored commit nodes:
- 🟣 PR merged, 🟢 PR open, ⚪ PR draft, 🔴 Build failed, ⚫ Session

### Not a log dump
- Descriptions are truncated to ~2 lines
- Scoped to selected repo filter
- Same level as other content tabs (not a sidebar)

---

## Experience 3: Board

Kanban-style task board with 5 columns:

| Column | Meaning |
|--------|---------|
| **Inbox** | New things that landed |
| **Today** | Committing to work on today |
| **In Progress** | Actively being worked |
| **To Be Released** | Work complete, pending deployment |
| **Done** | Completed |

### Key decisions
- Every card is a *task*. PRs and sessions are *attributes* of a task, not separate items.
- Cards link to PRs/sessions by branch match
- Auto-populate only creates cards for truly unmatched PRs
- Merged PRs auto-move to "To Be Released" (not straight to Done)
- Board syncs to Obsidian .md with HTML comment metadata
- Create worktree from any card: picks repo, auto-names branch from settings prefix

### Rich Task Cards (v2)
Each card shows (when available):
- **Priority bar** (left edge): colored by priority (low/medium/high/urgent)
- **Title**: task name, bold
- **Labels**: small colored pills
- **PR section**: PR # + status icon + thread count badge (if threads > 0)
- **Build status**: result badge (succeeded/failed) inline with PR
- **Reviewer summary**: compact "2/3 approved" or "Waiting for review"
- **Branch**: monospace, small
- **Description preview**: first line, muted, truncated

Cards are intentionally dense but scannable. Double-click to edit. Click to select + show detail.

### New data for collectors (v2)
| Data | Source | Collection strategy |
|------|--------|-------------------|
| Build step failures | ADO `builds/{id}/timeline` | On-demand when build result = failed |
| Branch commit log | Local git `git log -10` | During git collection, last 10 per branch |
| PR thread content | ADO `pullRequests/{id}/threads` | During PR collection, fetch comment bodies |
| Build requester | ADO builds `requestedFor` | During build collection |
| Build duration | Calculated | `finish_time - start_time` |

---

## Hero Bar

Clean, compact top strip:

```
🔀 reflog                Last refresh 3h ago  [⚙] [↔] [🔄]
```

- App name (left)
- Relative sync time + utility icons (right): settings, wide mode, refresh
- Refresh shows spinner + "Refreshing..." during collection
- No nav tabs — all content is under the repo filter + tab bar

---

## Settings (⚙ gear icon)

- Branch prefix (default: `users/{username}/`)
- Theme (light/dark/auto)
- Layout (responsive/force wide)
- All user-specific config derives from `config.yaml`

---

## Planned: Copilot Summary

In the detail panel, a "Summarize" button that:
1. Invokes copilot-sdk on-click (not precomputed)
2. Reads the PR diff or description
3. Generates 1-2 line summary of key changes
4. Displays below the WHY section in the detail panel

This is read-only — no LLM in the collection loop.

---

## Packaging

**Primary**: Tauri v2 desktop app — native window, Rust backend, ~5MB bundle. Single binary with built-in collectors (no Python/PowerShell needed). Run with `npx tauri dev` or build with `npx tauri build`.

**Fallback**: Web mode — FastAPI backend + Vite dev server in browser. Two processes, but no Rust toolchain needed.

See `docs/ARCHITECTURE.md` for full details on both modes.

---

## What this is NOT

- Not a replacement for ADO boards — no sprint planning, no story points
- Not a CI/CD dashboard — no pipeline configuration, no deployment tracking
- Not a team dashboard — this is *my* view of *my* work
- Not real-time — manual refresh, no websockets or cron jobs
