"""FastAPI backend — serves data from SQLite for the React frontend."""

import json
import re
import shutil
import sqlite3
from collections import deque
from datetime import datetime, timezone
from pathlib import Path

from fastapi import FastAPI, HTTPException
from fastapi.middleware.cors import CORSMiddleware

ROOT = Path(__file__).resolve().parent.parent
DB_PATH = ROOT / "control-center.db"
DEMO_DB_PATH = ROOT / "demo.db"
CONFIG_PATH = ROOT / "config.yaml"
TEMPLATE_PATH = ROOT / "config.template.yaml"

app = FastAPI(title="reflog API")
app.add_middleware(
    CORSMiddleware,
    allow_origins=["http://localhost:5173", "http://localhost:5174", "http://localhost:3000"],
    allow_methods=["*"],
    allow_headers=["*"],
)


# ─── Onboarding ───
@app.get("/api/status")
def get_status(demo: bool = False):
    """Check if the app is configured and ready. Returns current config values if available."""
    if demo:
        return {"configured": True, "db_exists": DEMO_DB_PATH.exists(), "needs_setup": False, "current": {
            "display_name": "Alex Chen", "email": "alex.chen@contoso.com", "user_id": DEMO_USER_ID,
            "ado_org": "contoso", "ado_project": "project", "ado_project_id": "demo",
            "projects_root": "/projects", "todo_source": "", "todo_output": "",
        }, "demo": True}
    configured = CONFIG_PATH.exists()
    db_exists = DB_PATH.exists()
    needs_setup = not configured
    current = {}
    if configured:
        import yaml
        cfg = yaml.safe_load(CONFIG_PATH.read_text(encoding="utf-8"))
        current = {
            "display_name": cfg.get("user", {}).get("display_name", ""),
            "email": cfg.get("user", {}).get("email", ""),
            "user_id": cfg.get("user", {}).get("id", ""),
            "ado_org": cfg.get("ado", {}).get("org", ""),
            "ado_project": cfg.get("ado", {}).get("project", ""),
            "ado_project_id": cfg.get("ado", {}).get("project_id", ""),
            "projects_root": cfg.get("projects_root", ""),
            "todo_source": cfg.get("todo", {}).get("source", ""),
            "todo_output": cfg.get("todo", {}).get("output", ""),
        }
    return {"configured": configured, "db_exists": db_exists, "needs_setup": needs_setup, "current": current}


@app.post("/api/setup")
def run_setup(data: dict):
    """First-run setup: create config.yaml from user input."""
    import yaml

    # Start from template
    if TEMPLATE_PATH.exists():
        template = yaml.safe_load(TEMPLATE_PATH.read_text(encoding="utf-8"))
    else:
        template = {}

    # Apply user values
    template["ado"] = {
        "org": data.get("ado_org", ""),
        "project": data.get("ado_project", ""),
        "project_id": data.get("ado_project_id", ""),
        "base_url": f"https://{data.get('ado_org', '')}.visualstudio.com/DefaultCollection/{data.get('ado_project', '')}",
        "api_version": "7.0",
    }
    template["user"] = {
        "display_name": data.get("display_name", ""),
        "id": data.get("user_id", ""),
        "email": data.get("email", ""),
    }
    template["projects_root"] = data.get("projects_root", "")
    template["repos"] = {}
    import os
    default_reflog_dir = os.path.join(os.path.expanduser("~"), ".reflog")
    template["todo"] = {
        "source": data.get("todo_source", ""),
        "output": data.get("todo_output", os.path.join(default_reflog_dir, "tasks.md")),
    }
    template["db"] = {"path": "control-center.db"}
    template["dashboard"] = {"port": 8501, "refresh_interval_seconds": 300}

    CONFIG_PATH.write_text(yaml.dump(template, default_flow_style=False, sort_keys=False), encoding="utf-8")

    # Init DB
    import subprocess
    subprocess.run(["python", str(ROOT / "init_db.py")], cwd=str(ROOT), timeout=10)

    return {"ok": True}


def get_db(demo: bool = False):
    path = DEMO_DB_PATH if demo else DB_PATH
    conn = sqlite3.connect(str(path))
    conn.row_factory = sqlite3.Row
    return conn


# ─── Demo mode ───
@app.post("/api/demo/init")
def init_demo(demo: bool = False):
    """Create (or reset) the demo database with seed data. Only works with demo=true."""
    if not demo:
        return {"error": "Demo init requires ?demo=true"}
    from demo.seed_demo_db import create_demo_db
    create_demo_db(DEMO_DB_PATH)
    return {"ok": True, "path": str(DEMO_DB_PATH)}


@app.get("/api/demo/status")
def demo_status():
    """Check if demo DB exists and is ready."""
    return {"ready": DEMO_DB_PATH.exists()}


def rows_to_dicts(rows):
    return [dict(r) for r in rows]


def _session_events_path(session_id: str) -> Path:
    if not re.fullmatch(r"[A-Za-z0-9_-]+", session_id):
        raise HTTPException(status_code=400, detail="Invalid session id")
    return Path.home() / ".copilot" / "session-state" / session_id / "events.jsonl"


def _event_content(event: dict) -> tuple[str | None, str]:
    event_type = event.get("type")
    if event_type == "user.message":
        role = "user"
    elif event_type == "assistant.message":
        role = "assistant"
    else:
        return None, ""

    data = event.get("data") or {}
    content = data.get("content") or data.get("transformedContent") or ""
    return role, content.strip()


def read_session_transcript(session_id: str, limit: int = 120) -> dict:
    path = _session_events_path(session_id)
    if not path.exists():
        raise HTTPException(status_code=404, detail="Session transcript not found")

    message_limit = max(1, min(limit, 400))
    messages = deque(maxlen=message_limit)
    total_messages = 0
    skipped_lines = 0

    with path.open("r", encoding="utf-8") as f:
        for line in f:
            try:
                event = json.loads(line)
            except json.JSONDecodeError:
                skipped_lines += 1
                continue

            role, content = _event_content(event)
            if not role or not content:
                continue

            data = event.get("data") or {}
            total_messages += 1
            messages.append({
                "role": role,
                "timestamp": event.get("timestamp"),
                "content": content,
                "model": data.get("model"),
            })

    last_modified = datetime.fromtimestamp(path.stat().st_mtime, timezone.utc).isoformat()
    return {
        "session_id": session_id,
        "source_path": str(path),
        "last_modified": last_modified,
        "messages": list(messages),
        "message_count": total_messages,
        "returned_count": len(messages),
        "truncated": total_messages > len(messages),
        "skipped_lines": skipped_lines,
    }


DEMO_USER_ID = "demo-user-001"


def _get_user_id(demo: bool) -> str:
    if demo:
        return DEMO_USER_ID
    import yaml
    config = yaml.safe_load((ROOT / "config.yaml").read_text(encoding="utf-8"))
    return config["user"]["id"]


# ─── Stats ───
@app.get("/api/stats")
def get_stats(demo: bool = False):
    user_id = _get_user_id(demo)
    conn = get_db(demo)
    my_prs = conn.execute(
        "SELECT COUNT(*) as c FROM pull_requests WHERE author_id = ? AND status = 'active'", (user_id,)
    ).fetchone()["c"]
    threads = conn.execute(
        "SELECT COUNT(*) as c FROM pull_requests WHERE author_id = ? AND status = 'active' AND thread_count_active > 0",
        (user_id,),
    ).fetchone()["c"]
    review = conn.execute(
        """SELECT COUNT(*) as c FROM pull_requests
           WHERE (author_id IS NULL OR author_id != ?) AND status = 'active'
                 AND (vote_status IS NULL OR vote_status = 0)""",
        (user_id,),
    ).fetchone()["c"]
    fails = conn.execute("SELECT COUNT(*) as c FROM builds WHERE result = 'failed'").fetchone()["c"]
    merged = conn.execute(
        "SELECT COUNT(*) as c FROM pull_requests WHERE author_id = ? AND status = 'completed'", (user_id,)
    ).fetchone()["c"]
    last_sync = conn.execute("SELECT MAX(last_synced) as ts FROM repos").fetchone()["ts"]
    conn.close()
    return {"my_prs": my_prs, "threads": threads, "review": review, "fails": fails, "merged": merged, "last_sync": last_sync, "user_id": user_id}


# ─── Timeline ───
@app.get("/api/timeline")
def get_timeline(repo: str | None = None, scope: str = "mine", demo: bool = False):
    import yaml
    if demo:
        user_id = "demo-user-001"
    else:
        config = yaml.safe_load((ROOT / "config.yaml").read_text(encoding="utf-8"))
        user_id = config["user"]["id"]
    conn = get_db(demo)
    events = []

    # PRs
    conditions = []
    params = []
    if scope == "mine":
        conditions.append("p.author_id = ?")
        params.append(user_id)
    if repo:
        conditions.append("r.name = ?")
        params.append(repo)
    where = "WHERE " + " AND ".join(conditions) if conditions else ""

    rows = conn.execute(
        f"""SELECT p.*, r.name as repo_name FROM pull_requests p
            JOIN repos r ON r.id = p.repo_id
            {where}
            ORDER BY COALESCE(p.closed_date, p.created_date) DESC
            LIMIT 50""",
        params,
    ).fetchall()
    for r in rows:
        ts = r["closed_date"] or r["created_date"]
        icon = "merged" if r["status"] == "completed" else ("draft" if r["is_draft"] else "open")
        events.append({
            "type": "pr",
            "icon": icon,
            "title": r["title"],
            "description": r["description"],
            "repo": r["repo_name"],
            "branch": r["source_branch"],
            "pr_id": r["pr_id"],
            "url": r["url"],
            "threads": r["thread_count_active"],
            "author": r["author"],
            "timestamp": ts,
        })

    # Builds (failed only for timeline)
    build_filter = "AND r.name = ?" if repo else ""
    build_params = [repo] if repo else []
    rows = conn.execute(
        f"""SELECT b.*, r.name as repo_name FROM builds b
            JOIN repos r ON r.id = b.repo_id
            WHERE b.result = 'failed' {build_filter}
            ORDER BY b.start_time DESC LIMIT 20""",
        build_params,
    ).fetchall()
    for r in rows:
        events.append({
            "type": "build",
            "icon": "failed",
            "title": f"Build failed: {r['pipeline_name']}",
            "description": None,
            "repo": r["repo_name"],
            "branch": r["source_branch"],
            "pr_id": r["pr_id"],
            "url": r["url"],
            "threads": None,
            "timestamp": r["start_time"],
        })

    # Agent sessions
    session_filter = "AND r.name = ?" if repo else ""
    session_params = [repo] if repo else []
    rows = conn.execute(
        f"""SELECT a.*, r.name as repo_name FROM agent_sessions a
            LEFT JOIN repos r ON r.id = a.repo_id
            WHERE 1=1 {session_filter}
            ORDER BY a.last_modified DESC""",
        session_params,
    ).fetchall()
    for r in rows:
        events.append({
            "type": "session",
            "icon": r["status"],
            "title": r["summary"] or f"{r['agent_type'].title()} session on {r['branch'] or r['worktree_name'] or 'unknown'}",
            "description": r["summary"],
            "repo": r["repo_name"],
            "branch": r["branch"],
            "session_id": r["session_id"],
            "pr_id": None,
            "url": None,
            "threads": None,
            "timestamp": r["last_modified"] or r["created_date"],
        })

    # Sort all events by timestamp descending, filter out null timestamps
    events = [e for e in events if e.get("timestamp")]
    events.sort(key=lambda e: e["timestamp"] or "", reverse=True)
    conn.close()
    return events


# ─── Detail panel data ───
@app.get("/api/pull-requests")
def get_pull_requests(repo: str | None = None, status: str | None = None, demo: bool = False):
    conn = get_db(demo)
    q = """SELECT p.*, r.name as repo_name,
               (SELECT MAX(b.last_commit_date) FROM branches b
                WHERE b.repo_id = p.repo_id AND b.branch_name = p.source_branch) as last_pushed
           FROM pull_requests p
           JOIN repos r ON r.id = p.repo_id WHERE 1=1"""
    params = []
    if repo:
        q += " AND r.name = ?"
        params.append(repo)
    if status:
        q += " AND p.status = ?"
        params.append(status)
    q += " ORDER BY COALESCE(p.last_pushed, p.closed_date, p.created_date) DESC"
    rows = rows_to_dicts(conn.execute(q, params).fetchall())
    conn.close()
    return rows


@app.get("/api/branches")
def get_branches(repo: str | None = None, demo: bool = False):
    conn = get_db(demo)
    q = """SELECT b.*, r.name as repo_name FROM branches b
           JOIN repos r ON r.id = b.repo_id WHERE 1=1"""
    params = []
    if repo:
        q += " AND r.name = ?"
        params.append(repo)
    q += " ORDER BY b.last_commit_date DESC"
    rows = rows_to_dicts(conn.execute(q, params).fetchall())
    conn.close()
    return rows


@app.get("/api/builds")
def get_builds(repo: str | None = None, demo: bool = False):
    conn = get_db(demo)
    q = """SELECT b.*, r.name as repo_name FROM builds b
           JOIN repos r ON r.id = b.repo_id WHERE 1=1"""
    params = []
    if repo:
        q += " AND r.name = ?"
        params.append(repo)
    q += " ORDER BY b.start_time DESC"
    rows = rows_to_dicts(conn.execute(q, params).fetchall())
    conn.close()
    return rows


@app.get("/api/sessions")
def get_sessions(repo: str | None = None, demo: bool = False):
    conn = get_db(demo)
    q = """SELECT a.*, r.name as repo_name FROM agent_sessions a
           LEFT JOIN repos r ON r.id = a.repo_id WHERE 1=1"""
    params = []
    if repo:
        q += " AND r.name = ?"
        params.append(repo)
    q += " ORDER BY a.last_modified DESC"
    rows = rows_to_dicts(conn.execute(q, params).fetchall())
    conn.close()
    return rows


@app.get("/api/sessions/{session_id}/transcript")
def get_session_transcript(session_id: str, limit: int = 120):
    return read_session_transcript(session_id, limit)


@app.get("/api/repos")
def get_repos(demo: bool = False):
    conn = get_db(demo)
    rows = rows_to_dicts(conn.execute("SELECT * FROM repos ORDER BY name").fetchall())
    conn.close()
    return rows


# ─── Board ───
@app.get("/api/board")
def get_board(demo: bool = False):
    conn = get_db(demo)
    columns = {r["name"] for r in conn.execute("PRAGMA table_info(board_items)").fetchall()}
    if "position" not in columns:
        conn.execute("ALTER TABLE board_items ADD COLUMN position INTEGER NOT NULL DEFAULT 0")
    if "metadata" not in columns:
        conn.execute("ALTER TABLE board_items ADD COLUMN metadata TEXT")
    conn.commit()
    rows = rows_to_dicts(conn.execute("SELECT * FROM board_items ORDER BY position, id").fetchall())
    conn.close()
    # Group by column
    board = {"inbox": [], "today": [], "in_progress": [], "to_be_released": [], "done": []}
    for r in rows:
        col = r["board_column"] if r["board_column"] in board else "inbox"
        board[col].append(r)
    return board


@app.post("/api/board/move")
def move_board_item(item_id: int, to_column: str, position: int | None = None, demo: bool = False):
    if to_column not in ("inbox", "today", "in_progress", "to_be_released", "done"):
        return {"error": "Invalid column"}
    conn = get_db(demo)
    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    if position is not None:
        conn.execute(
            "UPDATE board_items SET board_column = ?, position = ?, updated_at = ? WHERE id = ?",
            (to_column, position, now, item_id),
        )
    else:
        # Place at end
        max_pos = conn.execute(
            "SELECT COALESCE(MAX(position), 0) + 1 FROM board_items WHERE board_column = ?", (to_column,)
        ).fetchone()[0]
        conn.execute(
            "UPDATE board_items SET board_column = ?, position = ?, updated_at = ? WHERE id = ?",
            (to_column, max_pos, now, item_id),
        )
    conn.commit()
    conn.close()
    if not demo:
        _sync_board_to_md()
    return {"ok": True}


@app.post("/api/board/reorder")
def reorder_board_items(data: dict, demo: bool = False):
    """Reorder items within a column. Expects {column: str, item_ids: [int, ...]}"""
    column = data.get("column", "")
    item_ids = data.get("item_ids", [])
    if column not in ("inbox", "today", "in_progress", "to_be_released", "done"):
        return {"error": "Invalid column"}
    conn = get_db(demo)
    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    for pos, item_id in enumerate(item_ids):
        conn.execute(
            "UPDATE board_items SET position = ?, updated_at = ? WHERE id = ? AND board_column = ?",
            (pos, now, int(item_id), column),
        )
    conn.commit()
    conn.close()
    if not demo:
        _sync_board_to_md()
    return {"ok": True}


@app.post("/api/board/add")
def add_board_item(title: str, column: str = "inbox", description: str = "", priority: str = "medium", demo: bool = False):
    if column not in ("inbox", "today", "in_progress", "to_be_released", "done"):
        column = "inbox"
    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    conn = get_db(demo)
    conn.execute(
        """INSERT INTO board_items (board_column, type, title, description, priority, created_at, updated_at)
           VALUES (?, 'todo', ?, ?, ?, ?, ?)""",
        (column, title, description or None, priority, now, now),
    )
    conn.commit()
    conn.close()
    if not demo:
        _sync_board_to_md()
    return {"ok": True}


@app.put("/api/board/{item_id}")
def update_board_item(item_id: int, data: dict, demo: bool = False):
    """Update a board item's fields."""
    conn = get_db(demo)
    allowed = {"title", "description", "priority", "labels", "board_column", "type", "pr_id", "repo_name", "branch", "build_status", "assignee", "url"}
    updates = []
    params = []
    for key, value in data.items():
        if key in allowed:
            updates.append(f"{key} = ?")
            params.append(value)
    if not updates:
        conn.close()
        return {"error": "No valid fields to update"}
    updates.append("updated_at = ?")
    params.append(datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"))
    params.append(item_id)
    conn.execute(f"UPDATE board_items SET {', '.join(updates)} WHERE id = ?", params)
    conn.commit()
    conn.close()
    if not demo:
        _sync_board_to_md()
    return {"ok": True}


@app.delete("/api/board/{item_id}")
def delete_board_item(item_id: int, demo: bool = False):
    conn = get_db(demo)
    conn.execute("DELETE FROM board_items WHERE id = ?", (item_id,))
    conn.commit()
    conn.close()
    if not demo:
        _sync_board_to_md()
    return {"ok": True}


def _sync_board_from_data(demo: bool = False):
    """Auto-create/move board items based on branches & PRs.

    - User branch with no PR and no board item → create in 'in_progress'
    - User's active PR with no board item → create in 'to_be_released'
    - Existing board item whose branch now has a PR → move to 'to_be_released' (if still in inbox/today/in_progress)
    - PR merged → move to 'done' (if not already)
    """
    user_id = _get_user_id(demo)
    conn = get_db(demo)
    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    # Get settings for branch prefix
    try:
        defaults = DEMO_DEFAULTS if demo else _get_defaults()
        conn.execute("CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        rows = conn.execute("SELECT key, value FROM settings").fetchall()
        settings = dict(defaults)
        for r in rows:
            settings[r["key"]] = r["value"]
        branch_prefix = settings.get("branch_prefix", "")
    except Exception:
        branch_prefix = ""

    # Get all user's PRs (active + recently completed)
    prs = rows_to_dicts(conn.execute(
        """SELECT p.pr_id, p.title, p.status, p.source_branch, p.url, r.name as repo_name
           FROM pull_requests p JOIN repos r ON p.repo_id = r.id
           WHERE p.author_id = ?""",
        (user_id,),
    ).fetchall())

    # Get user's branches (matching prefix)
    if branch_prefix:
        branches = rows_to_dicts(conn.execute(
            """SELECT b.branch_name, r.name as repo_name
               FROM branches b JOIN repos r ON b.repo_id = r.id
               WHERE b.branch_name LIKE ?""",
            (f"{branch_prefix}%",),
        ).fetchall())
    else:
        branches = []

    # Get existing board items
    existing = rows_to_dicts(conn.execute("SELECT * FROM board_items").fetchall())
    existing_by_pr = {r["pr_id"]: r for r in existing if r["pr_id"]}
    existing_by_branch = {r["branch"]: r for r in existing if r["branch"] and not r["pr_id"]}

    # Map source_branch (refs/heads/...) → PR
    pr_by_branch = {}
    for pr in prs:
        src = (pr["source_branch"] or "").replace("refs/heads/", "")
        if src:
            pr_by_branch[src] = pr

    # 1) For each active PR: ensure a board item exists
    for pr in prs:
        if pr["pr_id"] in existing_by_pr:
            item = existing_by_pr[pr["pr_id"]]
            if pr["status"] == "completed" and item["board_column"] != "done":
                conn.execute(
                    "UPDATE board_items SET board_column = 'done', updated_at = ? WHERE id = ?",
                    (now, item["id"]),
                )
            elif pr["status"] == "active" and item["board_column"] in ("inbox", "today", "in_progress"):
                conn.execute(
                    "UPDATE board_items SET board_column = 'to_be_released', updated_at = ? WHERE id = ?",
                    (now, item["id"]),
                )
        elif pr["status"] == "active":
            src = (pr["source_branch"] or "").replace("refs/heads/", "")
            # Check if there's a branch-only board item we should upgrade
            if src in existing_by_branch:
                item = existing_by_branch[src]
                conn.execute(
                    "UPDATE board_items SET pr_id = ?, board_column = 'to_be_released', type = 'pr', url = ?, updated_at = ? WHERE id = ?",
                    (pr["pr_id"], pr["url"], now, item["id"]),
                )
                del existing_by_branch[src]
            else:
                conn.execute(
                    """INSERT INTO board_items (board_column, type, title, pr_id, repo_name, branch, url, created_at, updated_at, priority)
                       VALUES ('to_be_released', 'pr', ?, ?, ?, ?, ?, ?, ?, 'medium')""",
                    (pr["title"], pr["pr_id"], pr["repo_name"],
                     (pr["source_branch"] or "").replace("refs/heads/", ""),
                     pr["url"], now, now),
                )

    # 2) For each user branch with no PR: ensure a board item exists in in_progress
    for br in branches:
        bname = br["branch_name"]
        if bname in pr_by_branch:
            continue  # has a PR, handled above
        if bname in existing_by_branch:
            continue  # already has a board item
        # Check no existing item has this branch
        if any(r["branch"] == bname for r in existing):
            continue
        conn.execute(
            """INSERT INTO board_items (board_column, type, title, repo_name, branch, created_at, updated_at, priority)
               VALUES ('in_progress', 'todo', ?, ?, ?, ?, ?, 'medium')""",
            (bname.replace(branch_prefix, "").replace("/", " ").replace("-", " ").title(),
             br["repo_name"], bname, now, now),
        )

    conn.commit()
    conn.close()


@app.post("/api/refresh")
def trigger_refresh(demo: bool = False):
    if demo:
        return {"ok": True, "stderr": ""}
    import subprocess
    result = subprocess.run(
        ["powershell", "-ExecutionPolicy", "Bypass", "-File",
         str(ROOT / "collect_all.ps1"), "-DefaultOnly"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        cwd=str(ROOT),
        timeout=300,
    )
    if result.returncode == 0:
        _sync_board_from_data(demo=False)
        _sync_board_to_md()
    return {"ok": result.returncode == 0, "stderr": result.stderr[-300:] if result.stderr else ""}


# ─── Settings ───
def _get_defaults():
    import yaml
    config = yaml.safe_load((ROOT / "config.yaml").read_text(encoding="utf-8"))
    return {
        "branch_prefix": f"users/{config['user']['email'].split('@')[0]}/",
        "theme": "day",
        "force_wide": "false",
        "user_display_name": config["user"]["display_name"],
        "user_email": config["user"]["email"],
        "projects_root": config["projects_root"],
    }


DEMO_DEFAULTS = {
    "branch_prefix": "users/alex.chen/",
    "theme": "day",
    "force_wide": "false",
    "user_display_name": "Alex Chen",
    "user_email": "alex.chen@contoso.com",
    "projects_root": "/projects",
}


@app.get("/api/settings")
def get_settings(demo: bool = False):
    conn = get_db(demo)
    conn.execute("CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
    rows = conn.execute("SELECT key, value FROM settings").fetchall()
    conn.close()
    result = DEMO_DEFAULTS if demo else _get_defaults()
    for r in rows:
        result[r["key"]] = r["value"]
    return result


@app.put("/api/settings")
def update_settings(data: dict, demo: bool = False):
    conn = get_db(demo)
    conn.execute("CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
    for key, value in data.items():
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            (str(key), str(value)),
        )
    conn.commit()
    conn.close()
    return {"ok": True}


# ─── Worktree creation ───
@app.post("/api/worktree/create")
def create_worktree(repo_name: str, branch_name: str, item_id: int | None = None, demo: bool = False):
    """Create a git worktree for a repo with the given branch name."""
    if demo:
        return {"ok": False, "error": "Worktree creation disabled in demo mode"}

    import subprocess
    import re
    import yaml

    config = yaml.safe_load((ROOT / "config.yaml").read_text(encoding="utf-8"))
    repo_cfg = config["repos"].get(repo_name)
    if not repo_cfg:
        return {"ok": False, "error": f"Unknown repo: {repo_name}"}

    # Find the primary repo path
    projects_root = Path(config["projects_root"])
    repo_path = None
    for rel_path in repo_cfg["paths"]:
        candidate = projects_root / rel_path
        if (candidate / ".git").exists():
            repo_path = candidate
            break
    if not repo_path:
        return {"ok": False, "error": f"No local checkout found for {repo_name}"}

    # Determine worktree root
    wt_root = repo_cfg.get("worktree_root")
    if not wt_root:
        return {"ok": False, "error": f"No worktree_root configured for {repo_name}"}
    wt_root_path = projects_root / wt_root

    # Sanitize branch name
    safe_branch = re.sub(r'[^a-zA-Z0-9/_.-]', '-', branch_name)
    wt_dir_name = safe_branch.replace('/', '-')
    wt_path = wt_root_path / wt_dir_name

    if wt_path.exists():
        return {"ok": False, "error": f"Worktree already exists: {wt_path}"}

    # Fetch latest from remote
    subprocess.run(["git", "-C", str(repo_path), "fetch", "origin"], capture_output=True, timeout=30)

    # Create worktree with new branch
    default_branch = repo_cfg.get("default_branch", "main")
    result = subprocess.run(
        ["git", "-C", str(repo_path), "worktree", "add", "-b", safe_branch, str(wt_path), f"origin/{default_branch}"],
        capture_output=True, text=True, timeout=30,
    )

    if result.returncode != 0:
        return {"ok": False, "error": result.stderr.strip()[-300:]}

    # Update the board item if linked
    if item_id:
        conn = get_db()
        conn.execute(
            "UPDATE board_items SET branch = ?, board_column = 'in_progress', updated_at = ? WHERE id = ?",
            (safe_branch, datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"), item_id),
        )
        conn.commit()
        conn.close()
        _sync_board_to_md()

    # Open in VS Code
    subprocess.Popen(["code-insiders", str(wt_path)], creationflags=0x08000000 if hasattr(subprocess, 'CREATE_NO_WINDOW') else 0)

    return {"ok": True, "path": str(wt_path), "branch": safe_branch}


def _sync_board_to_md():
    """Sync board_items back to control-center.md."""
    import yaml
    config = yaml.safe_load((ROOT / "config.yaml").read_text(encoding="utf-8"))
    md_path = Path(config["todo"]["output"])
    conn = get_db()
    rows = conn.execute("SELECT * FROM board_items ORDER BY id").fetchall()
    conn.close()

    columns = {"inbox": [], "today": [], "in_progress": [], "to_be_released": [], "done": []}
    markers = {"inbox": "- [ ]", "today": "- [>]", "in_progress": "- [/]", "to_be_released": "- [~]", "done": "- [x]"}
    headers = {"inbox": "Inbox", "today": "Today", "in_progress": "In Progress", "to_be_released": "To Be Released", "done": "Done"}

    for r in rows:
        col = r["board_column"] if r["board_column"] in columns else "inbox"
        meta_parts = [f"type:{r['type']}"]
        if r["pr_id"]:
            meta_parts.append(f"pr:{r['pr_id']}")
        if r["repo_name"]:
            meta_parts.append(f"repo:{r['repo_name']}")
        if r["branch"]:
            meta_parts.append(f"branch:{r['branch']}")
        if r["session_id"]:
            meta_parts.append(f"session:{r['session_id']}")
        comment = f" <!-- {' '.join(meta_parts)} -->"
        columns[col].append(f"{markers[col]} {r['title']}{comment}")

    today = datetime.now().strftime("%Y-%m-%d")
    lines = [f"# Control Center", f"_Updated {today}_", ""]
    for col in ["inbox", "today", "in_progress", "to_be_released", "done"]:
        lines.append(f"## {headers[col]}")
        lines.extend(columns[col])
        lines.append("")

    md_path.write_text("\n".join(lines), encoding="utf-8")
