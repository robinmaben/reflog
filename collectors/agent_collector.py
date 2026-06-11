"""
Agent session collector.
- Copilot sessions: via copilot-sdk list_sessions() if available, else filesystem scan
- Claude sessions: filesystem scan of .claude/ directories
Writes to agent_sessions table in control-center.db.
"""

import json
import os
import sqlite3
import subprocess
from datetime import datetime, timezone, timedelta
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parent.parent
CONFIG = yaml.safe_load((ROOT / "config.yaml").read_text(encoding="utf-8"))
DB_PATH = ROOT / CONFIG["db"]["path"]
PROJECTS_ROOT = Path(CONFIG["projects_root"])
NOW = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

STALE_THRESHOLD = timedelta(hours=1)
COMPLETED_THRESHOLD = timedelta(hours=24)
IGNORED_SCAN_DIRS = {".git", "node_modules", "target", "dist", "build", ".venv", "venv", "__pycache__"}


def get_db():
    return sqlite3.connect(str(DB_PATH))


def get_repo_id(conn, name):
    row = conn.execute("SELECT id FROM repos WHERE name = ?", (name,)).fetchone()
    return row[0] if row else None


def to_utc_iso(timestamp):
    return datetime.fromtimestamp(timestamp, tz=timezone.utc).isoformat()


def classify_session(last_modified_str):
    """Classify session as active/stale/completed based on last modified time."""
    if not last_modified_str:
        return "completed"
    try:
        if last_modified_str.endswith("Z"):
            last_modified_str = last_modified_str[:-1] + "+00:00"
        last_mod = datetime.fromisoformat(last_modified_str)
        if last_mod.tzinfo is None:
            last_mod = last_mod.replace(tzinfo=timezone.utc)
        age = datetime.now(timezone.utc) - last_mod
        if age < STALE_THRESHOLD:
            return "active"
        elif age < COMPLETED_THRESHOLD:
            return "stale"
        else:
            return "completed"
    except (ValueError, TypeError):
        return "completed"


def upsert_session(conn, data):
    conn.execute(
        """INSERT INTO agent_sessions
           (repo_id, path, agent_type, session_id, worktree_name, branch, summary,
            created_date, last_modified, status, metadata, updated_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
           ON CONFLICT(agent_type, session_id) DO UPDATE SET
               last_modified=excluded.last_modified, status=excluded.status,
               summary=excluded.summary, metadata=excluded.metadata, updated_at=excluded.updated_at""",
        (
            data.get("repo_id"),
            data["path"],
            data["agent_type"],
            data["session_id"],
            data.get("worktree_name"),
            data.get("branch"),
            data.get("summary"),
            data.get("created_date"),
            data.get("last_modified"),
            data["status"],
            json.dumps(data.get("metadata")) if data.get("metadata") else None,
            NOW,
        ),
    )


def latest_file_mtime(root: Path, skip_git: bool = True):
    """Return the newest file mtime under root while skipping large/generated folders."""
    newest = None
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = [
            name for name in dirnames
            if name not in IGNORED_SCAN_DIRS and not (skip_git and name == ".git")
        ]
        for filename in filenames:
            path = Path(dirpath) / filename
            try:
                mtime = path.stat().st_mtime
            except OSError:
                continue
            newest = mtime if newest is None else max(newest, mtime)
    return newest


def session_state_mtime(session_dir: Path):
    """Use top-level session artifacts so large copied file snapshots are not rescanned."""
    newest = None
    candidates = [
        session_dir / "workspace.yaml",
        session_dir / "events.jsonl",
        session_dir / "session.db",
        session_dir / "checkpoints",
        session_dir / "files",
    ]
    for path in candidates:
        try:
            mtime = path.stat().st_mtime
        except OSError:
            continue
        newest = mtime if newest is None else max(newest, mtime)
    return newest


def match_repo(conn, cwd: str | None, git_root: str | None, repository: str | None):
    paths_to_match = [p.lower() for p in (cwd, git_root) if p]
    repo_name_hint = repository.rsplit("/", 1)[-1].lower() if repository and "/" in repository else None

    for repo_name, repo_cfg in CONFIG["repos"].items():
        if repo_name_hint and repo_name_hint == repo_name.lower():
            return get_repo_id(conn, repo_name)

        for rel_path in repo_cfg["paths"]:
            full_path = str(PROJECTS_ROOT / rel_path).lower()
            if any(full_path in path for path in paths_to_match):
                return get_repo_id(conn, repo_name)

    return None


def try_copilot_sdk(conn):
    """Try to collect sessions via copilot-sdk. Returns True if successful."""
    try:
        from copilot import CopilotClient
    except ImportError:
        print("  copilot-sdk not installed, falling back to filesystem scan")
        return False

    try:
        import asyncio

        async def _list():
            client = CopilotClient()
            return await client.list_sessions()

        sessions = asyncio.run(_list())
        print(f"  copilot-sdk returned {len(sessions)} sessions")

        for s in sessions:
            cwd = getattr(s.context, "cwd", "") if s.context else ""
            git_root = getattr(s.context, "git_root", "") if s.context else ""
            branch = getattr(s.context, "branch", "") if s.context else ""

            # Match to a repo
            repo_id = None
            worktree_name = None
            for repo_name, repo_cfg in CONFIG["repos"].items():
                for rel_path in repo_cfg["paths"]:
                    full_path = str(PROJECTS_ROOT / rel_path)
                    if git_root and full_path.lower() in git_root.lower():
                        repo_id = get_repo_id(conn, repo_name)
                        break
                if repo_id:
                    break

            last_mod = s.modified_time if hasattr(s, "modified_time") else None
            status = classify_session(last_mod)

            upsert_session(conn, {
                "repo_id": repo_id,
                "path": cwd or git_root or "unknown",
                "agent_type": "copilot",
                "session_id": s.session_id,
                "worktree_name": worktree_name,
                "branch": branch,
                "summary": getattr(s, "summary", None),
                "created_date": getattr(s, "start_time", None),
                "last_modified": last_mod,
                "status": status,
                "metadata": {"source": "copilot-sdk"},
            })

        return True
    except Exception as e:
        print(f"  copilot-sdk error: {e}, falling back to filesystem scan")
        return False


def scan_copilot_worktrees(conn):
    """Scan worktree directories for copilot-created worktrees (copilot-worktree-* pattern)."""
    for repo_name, repo_cfg in CONFIG["repos"].items():
        wt_root_rel = repo_cfg.get("worktree_root")
        if not wt_root_rel:
            continue

        wt_root = PROJECTS_ROOT / wt_root_rel
        if not wt_root.exists():
            continue

        repo_id = get_repo_id(conn, repo_name)
        for wt_dir in wt_root.iterdir():
            if not wt_dir.is_dir():
                continue
            if not wt_dir.name.startswith("copilot-worktree"):
                continue

            # Get branch from git
            branch = ""
            try:
                result = subprocess.run(
                    ["git", "-C", str(wt_dir), "branch", "--show-current"],
                    capture_output=True, text=True, timeout=5
                )
                if result.returncode == 0:
                    branch = result.stdout.strip()
            except Exception:
                pass

            # Get last modified time from directory
            try:
                mtime = latest_file_mtime(wt_dir)
                if mtime is None:
                    raise ValueError("no files found")
                last_mod = datetime.fromtimestamp(mtime, tz=timezone.utc).isoformat()
            except (ValueError, StopIteration):
                last_mod = None

            status = classify_session(last_mod)
            upsert_session(conn, {
                "repo_id": repo_id,
                "path": str(wt_dir),
                "agent_type": "copilot",
                "session_id": f"wt-{wt_dir.name}",
                "worktree_name": wt_dir.name,
                "branch": branch,
                "summary": None,
                "created_date": None,
                "last_modified": last_mod,
                "status": status,
                "metadata": {"source": "filesystem", "type": "worktree"},
            })
            print(f"    {wt_dir.name}: {branch} [{status}]")


def scan_copilot_session_state(conn):
    """Scan local Copilot CLI session-state folders."""
    session_root = Path.home() / ".copilot" / "session-state"
    if not session_root.exists():
        return

    count = 0
    for session_dir in session_root.iterdir():
        if not session_dir.is_dir():
            continue

        workspace_file = session_dir / "workspace.yaml"
        if not workspace_file.exists():
            continue

        try:
            data = yaml.safe_load(workspace_file.read_text(encoding="utf-8")) or {}
        except (OSError, yaml.YAMLError) as e:
            print(f"    Skipping {session_dir.name}: {e}")
            continue

        session_id = data.get("id") or session_dir.name
        cwd = data.get("cwd")
        git_root = data.get("git_root")
        repository = data.get("repository")
        mtime = session_state_mtime(session_dir)
        last_mod = to_utc_iso(mtime) if mtime is not None else data.get("updated_at")
        status = classify_session(last_mod)
        repo_id = match_repo(conn, cwd, git_root, repository)
        metadata = {
            "source": "local-session-state",
            "mc_session_id": data.get("mc_session_id"),
            "mc_task_id": data.get("mc_task_id"),
            "repository": repository,
            "host_type": data.get("host_type"),
            "client_name": data.get("client_name"),
        }

        upsert_session(conn, {
            "repo_id": repo_id,
            "path": cwd or git_root or str(session_dir),
            "agent_type": "copilot",
            "session_id": session_id,
            "worktree_name": None,
            "branch": data.get("branch"),
            "summary": data.get("name"),
            "created_date": data.get("created_at"),
            "last_modified": last_mod,
            "status": status,
            "metadata": {k: v for k, v in metadata.items() if v},
        })
        count += 1

    print(f"    Local session-state sessions: {count}")


def scan_claude_sessions(conn):
    """Scan .claude/ directories for Claude session artifacts."""
    for repo_name, repo_cfg in CONFIG["repos"].items():
        repo_id = get_repo_id(conn, repo_name)
        for rel_path in repo_cfg["paths"]:
            repo_path = PROJECTS_ROOT / rel_path
            claude_dir = repo_path / ".claude"
            if not claude_dir.exists():
                continue

            # Check .claude/worktrees/
            wt_dir = claude_dir / "worktrees"
            if wt_dir.exists():
                for session_dir in wt_dir.iterdir():
                    if not session_dir.is_dir():
                        continue

                    try:
                        mtime = latest_file_mtime(session_dir, skip_git=False)
                        if mtime is None:
                            raise ValueError("no files found")
                        last_mod = datetime.fromtimestamp(mtime, tz=timezone.utc).isoformat()
                    except (ValueError, StopIteration):
                        last_mod = None

                    status = classify_session(last_mod)
                    upsert_session(conn, {
                        "repo_id": repo_id,
                        "path": str(session_dir),
                        "agent_type": "claude",
                        "session_id": f"claude-{repo_name}-{session_dir.name}",
                        "worktree_name": session_dir.name,
                        "branch": None,
                        "summary": None,
                        "created_date": None,
                        "last_modified": last_mod,
                        "status": status,
                        "metadata": {"source": "filesystem", "repo": repo_name},
                    })
                    print(f"    Claude [{repo_name}] {session_dir.name}: [{status}]")


def main():
    print("\n=== Agent Session Collector ===")
    conn = get_db()

    # Clear old sessions
    conn.execute("DELETE FROM agent_sessions")
    conn.commit()

    # Copilot: try SDK first, fall back to filesystem
    print("\n  Copilot sessions:")
    sdk_ok = try_copilot_sdk(conn)
    if not sdk_ok:
        scan_copilot_worktrees(conn)
    scan_copilot_session_state(conn)

    # Claude: always filesystem
    print("\n  Claude sessions:")
    scan_claude_sessions(conn)

    conn.commit()
    conn.close()
    print("\nAgent session collection complete.")


if __name__ == "__main__":
    main()
