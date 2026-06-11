# reflog

**Your Azure DevOps work and your AI coding agents, in one local-first dashboard.**

reflog brings your repos, branches, pull requests, builds, and Copilot agent sessions into a single view, so everything you're shipping lives in one place instead of scattered across tabs.

**Local-first. Nothing hosted, nothing exposed.**

## Two Modes

| Mode | Stack | Use case |
|------|-------|----------|
| **Desktop (Tauri)** | React + Vite + Primer, Rust backend, SQLite | Single executable, native window, built-in collectors |
| **Web** | React + Vite + Primer, FastAPI backend, SQLite | Browser-based, Python/PS collectors |

## Prerequisites

- Node.js 18+ and npm
- Azure CLI (`az`) logged in
- Git

**Desktop mode also needs:**
- Rust toolchain (`rustup`)
- Windows: Visual Studio build tools (C++ workload)

**Web mode also needs:**
- Python 3.12+ (`python` on PATH)
- PowerShell 7+

## Setup

```bash
# 1. Clone
git clone https://github.com/<owner>/reflog.git reflog
cd reflog

# 2. Configure
cp config.template.yaml config.yaml   # Edit with your ADO org, repos, paths

# 3. Install frontend
cd ui && npm install && cd ..
```

### Finding your ADO IDs

`config.yaml` needs a few Azure DevOps GUIDs. With the Azure CLI (`az`) logged in, set your org and project once, then run:

```bash
ORG=https://dev.azure.com/YOUR_ORG
PROJECT=YOUR_PROJECT

# Project GUID (for ado.project_id)
az devops project show --org $ORG --project $PROJECT --query id -o tsv

# Repo GUID (for repos.<name>.guid). Run once per repo.
az repos show --org $ORG --project $PROJECT --repository YOUR_REPO --query id -o tsv

# Pipeline IDs (for repos.<name>.pipelines[].id)
az pipelines list --org $ORG --project $PROJECT -o table

# Your user GUID (for user.id)
az rest --method get --resource 499b84ac-1321-427f-aa17-267ca6975798 \
  --uri "$ORG/_apis/connectionData?api-version=7.1-preview" \
  --query authenticatedUser.id -o tsv
```

Prefer a UI? Skip the CLI and enter these on the app's **Setup** page on first run, then add your repos in `config.yaml`.

## Desktop Mode (Tauri)

The Tauri app is a native desktop window with built-in Rust collectors — no Python or PowerShell needed. Collectors run automatically on launch (10s delay) then every 5 minutes. You can also trigger a refresh from the UI.

```bash
cd ui && npx tauri dev
```

> **Windows note:** If you get linker errors, you may need to set MSVC env vars.
> The build uses Visual Studio's C++ toolchain for native compilation.

### Building a release binary

```bash
cd ui && npx tauri build
```

The `.exe` / `.msi` will be in `ui/src-tauri/target/release/bundle/`.

## Web Mode (FastAPI)

```bash
# Install Python deps
pip install -r requirements.txt

# Init database
python init_db.py

# Run (auth check + collect + serve API)
python run.py
```

Then in a separate terminal:

```bash
cd ui && npm run dev
```

Open **http://localhost:5173**

### Options

```bash
python run.py                # collect + serve API on port 8000
python run.py --serve-only   # skip collection, just start API
python run.py --collect      # collect only, don't start server
```

## Development

```bash
# Frontend (hot reload on both modes)
cd ui && npm run dev

# Tauri dev (frontend + Rust backend with hot reload)
cd ui && npx tauri dev

# Build check
cd ui && npx vite build

# Tests
cd ui && npx playwright test
```

A pre-commit hook runs `vite build` to catch syntax/import errors before commits.

## Local session KB extraction

Reflog can extract a local KB from Copilot session checkpoints without reading raw transcript events.

```bash
python tools/session_kb.py
```

The output goes under `~/.copilot/session-kb/<timestamp>`. The tool refuses to write inside this repo and `session-kb/` is ignored by git.

To map your own repo names and keywords, copy `tools/session_kb.config.example.yaml` to `tools/session_kb.config.yaml` (gitignored) and edit it. The tool runs with generic defaults if you skip this.

## Architecture

### Desktop (Tauri)
```
Rust collectors → SQLite DB ← Rust IPC commands ← React + Vite (native webview)
```

### Web
```
PowerShell/Python collectors → SQLite DB ← FastAPI (port 8000) ← React + Vite (port 5173)
```

The frontend auto-detects the environment — when running inside Tauri, API calls go through IPC; otherwise they use HTTP fetch to the FastAPI backend.

All Azure DevOps identifiers (repo GUIDs, pipeline IDs, user ID) live in your local `config.yaml`, which is gitignored.

## Open source safety

This repository is intended to be safe to publish without local secrets. Keep machine-specific settings in ignored files such as `config.yaml`, `.env.local`, local databases, and workspace folders. Before publishing a fork or release, run a tracked-file and history scan for secrets and review commit author metadata if privacy matters.

---

## Workspace (desktop)

The desktop app includes a **terminal-first workspace** — one window that runs your dev stack and AI agents next to live Azure DevOps context.

- Embedded terminals (xterm.js with a Rust `portable-pty` backend, ConPTY on Windows) with multiple switchable sessions
- A process supervisor that tracks PIDs and health, and auto-restarts named processes across launches
- A collapsible ADO panel (PRs, branches, builds, threads) that follows the current branch
- CLI agent integration through `reflog` JSON subcommands (`reflog ps --json`, `reflog builds --json`)

Design notes, the data-ownership model, and the evolution write-up live under [`docs/`](docs/).
