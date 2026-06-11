# Copilot instructions for reflog

## Project shape

reflog is a personal engineering dashboard for ADO repos, PRs, branches, builds, agent sessions, and a kanban board.

It has two runtimes:

- Desktop: React and Vite in a Tauri shell, with Rust collectors, Rust IPC commands, and SQLite.
- Web: React and Vite frontend, FastAPI backend on port 8000, PowerShell and Python collectors, and SQLite.

Keep runtime parity in mind. When adding or changing data flows, check all relevant surfaces:

- `ui/src/api.ts` decides between Tauri `invoke()` and HTTP fetch.
- `api/server.py` owns web endpoints.
- `ui/src-tauri/src/main.rs` registers desktop IPC commands.
- `ui/src-tauri/src/commands/` owns desktop command handlers.
- `schema.sql` is the shared SQLite contract.

Do not fix only the FastAPI path if the feature also appears in desktop mode, and do not add a Tauri command without updating `ui/src/api.ts` when the frontend needs it.

## Build, run, and validation commands

Use PowerShell from the repo root unless noted.

### Setup

```powershell
python -m pip install -r requirements.txt
python init_db.py
Set-Location .\ui
npm install
```

### Web mode

```powershell
python run.py                # auth check, collect, then serve API on port 8000
python run.py --serve-only   # serve API without collection
python run.py --collect      # collect only
```

Run the frontend in another terminal:

```powershell
Set-Location .\ui
npm run dev                  # Vite on port 5173
```

### Desktop mode

```powershell
Set-Location .\ui
npx tauri dev
npx tauri build
```

### Collectors and refresh

Stats and dashboard data come from collectors writing to SQLite.

```powershell
powershell -ExecutionPolicy Bypass -File .\collect_all.ps1 -DefaultOnly
powershell -ExecutionPolicy Bypass -File .\collect_all.ps1 -Loop -IntervalSeconds 300 -DefaultOnly
python run.py --collect
```

`POST /api/refresh` in web mode runs `collect_all.ps1 -DefaultOnly` synchronously, then refreshes board data. It can take up to a few minutes because it runs external ADO and git collectors.

Tauri desktop mode starts background collection after a 10 second delay and repeats every 5 minutes from `ui/src-tauri/src/main.rs`.

### Validation

```powershell
Set-Location .\ui
npm run build
npm run lint
```

Playwright is configured, but `ui/package.json` has no `test` script. Use the direct command, and start both the API and Vite first because `ui/playwright.config.ts` does not start servers.

```powershell
python run.py --serve-only
Set-Location .\ui
npm run dev
npx playwright test
```

Rust checks run from the repo root:

```powershell
cargo check
cargo test
cargo check -p reflog-core
cargo check -p reflog-cli
cargo check -p reflog-app
```

There is no committed Python test runner. Do not invent one.

## Local process runbook

Known local ports:

- FastAPI: `http://localhost:8000`
- Vite: `http://localhost:5173`

Health check:

```powershell
Invoke-RestMethod http://localhost:8000/api/status
```

When restarting a process on Windows, first resolve the PID, then stop it with a literal PID value.

```powershell
Get-NetTCPConnection -LocalPort 8000 | Select-Object OwningProcess
Stop-Process -Id 12345 -Force
```

After stopping the backend, restart with:

```powershell
python run.py --serve-only
```

## Config and local data

`config.yaml` is gitignored personal configuration. It contains ADO organization, project, repo GUIDs, local repo paths, user ID, and local task paths.

Use `config.template.yaml` for examples in docs or PRs. Do not commit `config.yaml`, SQLite databases, or local task files. If the user explicitly asks to inspect local config, show only the fields needed for the task unless they ask for the full YAML.

Rust uses `REFLOG_ROOT` as an override when it cannot find the repo root. The shared config and DB path logic lives in `core/src/config.rs`.

## Data model conventions

The SQLite schema in `schema.sql` is shared by Python collectors, FastAPI, Rust collectors, Tauri commands, and the UI. Before changing a table or column, search all of these areas:

- `collectors/`
- `api/server.py`
- `core/src/`
- `ui/src-tauri/src/`
- `ui/src/api.ts`
- `ui/src/pages/` and `ui/src/components/`

Collectors should update existing rows by stable keys where possible. UI pages should reload after refresh events when their data depends on collector output.
