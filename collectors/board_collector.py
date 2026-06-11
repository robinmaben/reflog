"""
Board collector — universal kanban with typed cards.
Reads/writes control-center.md with sections: Inbox, Today, In Progress, Done.
Each item can carry metadata as an HTML comment (invisible in Obsidian).
Auto-populates PR, review, and session cards from DB on refresh.
"""

import json
import re
import sqlite3
from datetime import datetime, timezone, timedelta
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parent.parent
CONFIG = yaml.safe_load((ROOT / "config.yaml").read_text(encoding="utf-8"))
DB_PATH = ROOT / CONFIG["db"]["path"]
TODO_SOURCE = Path(CONFIG["todo"]["source"])
TODO_OUTPUT = Path(CONFIG["todo"]["output"])
NOW = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
USER_ID = CONFIG["user"]["id"]
BASE_URL = CONFIG["ado"]["base_url"]

COLUMNS = ["inbox", "today", "in_progress", "to_be_released", "done"]
COLUMN_HEADERS = {
    "inbox": "Inbox",
    "today": "Today",
    "in_progress": "In Progress",
    "to_be_released": "To Be Released",
    "done": "Done",
}
COLUMN_MARKERS = {
    "inbox": "- [ ]",
    "today": "- [>]",
    "in_progress": "- [/]",
    "to_be_released": "- [~]",
    "done": "- [x]",
}
MARKER_TO_COLUMN = {
    "[ ]": "inbox",
    "[>]": "today",
    "[/]": "in_progress",
    "[~]": "to_be_released",
    "[x]": "done",
}


def parse_metadata(comment: str) -> dict:
    """Parse <!-- key:value key2:value2 --> into dict."""
    meta = {}
    for match in re.finditer(r"(\w+):(\S+)", comment):
        meta[match.group(1)] = match.group(2)
    return meta


def format_metadata(meta: dict) -> str:
    """Format dict into <!-- key:value --> comment."""
    if not meta:
        return ""
    parts = " ".join(f"{k}:{v}" for k, v in meta.items())
    return f" <!-- {parts} -->"


def read_board_md(path: Path) -> dict[str, list[dict]]:
    """Parse control-center.md into column -> list of card dicts."""
    board = {col: [] for col in COLUMNS}
    if not path.exists():
        return board

    lines = path.read_text(encoding="utf-8").splitlines()
    current_col = "inbox"

    for line in lines:
        heading = re.match(r"^##\s+(.+)", line)
        if heading:
            title = heading.group(1).strip()
            for col, name in COLUMN_HEADERS.items():
                if title.lower() == name.lower():
                    current_col = col
                    break
            continue

        item = re.match(r"^\s*-\s*\[(.)\]\s+(.+)", line)
        if item:
            marker = f"[{item.group(1)}]"
            raw = item.group(2).strip()
            col = MARKER_TO_COLUMN.get(marker, current_col)

            # Extract metadata comment
            meta_match = re.search(r"<!--\s*(.+?)\s*-->", raw)
            meta = parse_metadata(meta_match.group(1)) if meta_match else {}
            title = re.sub(r"\s*<!--.*?-->\s*$", "", raw).strip()

            card = {
                "title": title,
                "type": meta.get("type", "todo"),
                "pr_id": int(meta["pr"]) if "pr" in meta else None,
                "repo_name": meta.get("repo"),
                "branch": meta.get("branch"),
                "session_id": meta.get("session"),
                "url": meta.get("url"),
            }
            board[col].append(card)

    return board


def write_board_md(path: Path, board: dict[str, list[dict]]):
    """Write board back to control-center.md with metadata comments."""
    today = datetime.now().strftime("%Y-%m-%d")
    lines = ["# Control Center", f"_Updated {today}_", ""]
    for col in COLUMNS:
        lines.append(f"## {COLUMN_HEADERS[col]}")
        marker = COLUMN_MARKERS[col]
        for card in board[col]:
            meta = {"type": card["type"]}
            if card.get("pr_id"):
                meta["pr"] = str(card["pr_id"])
            if card.get("repo_name"):
                meta["repo"] = card["repo_name"]
            if card.get("branch"):
                meta["branch"] = card["branch"]
            if card.get("session_id"):
                meta["session"] = card["session_id"]
            comment = format_metadata(meta)
            lines.append(f"{marker} {card['title']}{comment}")
        lines.append("")
    path.write_text("\n".join(lines), encoding="utf-8")


def get_board_keys(board: dict[str, list[dict]]) -> set:
    """Get unique keys for all cards on the board to avoid duplicates."""
    keys = set()
    for col in COLUMNS:
        for card in board[col]:
            if card.get("pr_id") and card.get("repo_name"):
                keys.add(f"pr:{card['repo_name']}:{card['pr_id']}")
            elif card.get("session_id"):
                keys.add(f"session:{card['session_id']}")
            else:
                keys.add(f"todo:{card['title']}")
    return keys


def auto_populate(board: dict[str, list[dict]]):
    """Enrich existing cards with PR/session data and auto-move merged items."""
    conn = sqlite3.connect(str(DB_PATH))
    conn.row_factory = sqlite3.Row
    keys = get_board_keys(board)
    added = 0

    # Build a branch->card index for linking
    branch_to_card: dict[str, dict] = {}
    for col in COLUMNS:
        for card in board[col]:
            if card.get("branch"):
                branch_to_card[card["branch"]] = card

    # Link my active PRs to existing cards (by branch match)
    rows = conn.execute(
        """SELECT p.*, r.name as repo_name FROM pull_requests p
           JOIN repos r ON r.id = p.repo_id
           WHERE p.author_id = ? AND p.status = 'active'""",
        (USER_ID,),
    ).fetchall()
    for r in rows:
        key = f"pr:{r['repo_name']}:{r['pr_id']}"
        if key in keys:
            continue
        # Try to link to an existing card by branch
        branch = r["source_branch"]
        if branch and branch in branch_to_card:
            card = branch_to_card[branch]
            card["pr_id"] = r["pr_id"]
            card["repo_name"] = r["repo_name"]
            card["url"] = r["url"]
            card["type"] = "todo"  # stays a todo, PR is metadata
            keys.add(key)
        else:
            # Create a new card only for truly unmatched PRs
            board["inbox"].append({
                "title": r["title"],
                "type": "todo",
                "pr_id": r["pr_id"],
                "repo_name": r["repo_name"],
                "branch": branch,
                "session_id": None,
                "url": r["url"],
            })
            keys.add(key)
            added += 1

    # Link sessions to existing cards by branch match (don't create cards for sessions)
    rows = conn.execute(
        "SELECT * FROM agent_sessions WHERE status IN ('active', 'stale')"
    ).fetchall()
    for r in rows:
        branch = r["branch"]
        if branch and branch in branch_to_card:
            card = branch_to_card[branch]
            if not card.get("session_id"):
                card["session_id"] = r["session_id"]

    # Auto-move merged PRs to to_be_released
    for col in ["inbox", "today", "in_progress"]:
        to_move = []
        for i, card in enumerate(board[col]):
            if card.get("pr_id"):
                row = conn.execute(
                    "SELECT status FROM pull_requests WHERE pr_id = ?", (card["pr_id"],)
                ).fetchone()
                if row and row["status"] == "completed":
                    to_move.append(i)
        for i in reversed(to_move):
            board["to_be_released"].append(board[col].pop(i))

    conn.close()

    if added:
        print(f"  Auto-added {added} items to Inbox")


def sync_to_db(board: dict[str, list[dict]]):
    """Write board into the board_items SQLite table."""
    conn = sqlite3.connect(str(DB_PATH))
    columns = {row[1] for row in conn.execute("PRAGMA table_info(board_items)").fetchall()}
    if "metadata" not in columns:
        conn.execute("ALTER TABLE board_items ADD COLUMN metadata TEXT")
    conn.execute("DELETE FROM board_items")
    for col in COLUMNS:
        for card in board[col]:
            conn.execute(
                """INSERT INTO board_items
                   (board_column, type, title, pr_id, repo_name, branch, session_id, url, metadata, created_at, updated_at)
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                (col, card["type"], card["title"], card.get("pr_id"),
                 card.get("repo_name"), card.get("branch"), card.get("session_id"),
                 card.get("url"), None, NOW, NOW),
            )
    conn.commit()
    conn.close()
    total = sum(len(board[c]) for c in COLUMNS)
    print(f"  Synced {total} items to DB")


def extract_from_source(source: Path) -> list[dict]:
    """Extract pending items from Todo 2026.md as todo cards."""
    if not source.exists():
        return []
    lines = source.read_text(encoding="utf-8").splitlines()
    items = []
    for line in lines:
        if re.match(r"^\s*-\s*\[x\]", line, re.IGNORECASE):
            continue
        if re.match(r"^#{1,3}\s+", line):
            continue
        cb = re.match(r"^\s*-\s*\[[ /]\]\s+(.+)", line)
        if cb:
            items.append({"title": cb.group(1).strip(), "type": "todo",
                          "pr_id": None, "repo_name": None, "branch": None,
                          "session_id": None, "url": None})
            continue
        num = re.match(r"^\s*\d+\.\s+(.+)", line)
        if num:
            text = num.group(1).strip()
            if text and "[x]" not in text.lower():
                items.append({"title": text, "type": "todo",
                              "pr_id": None, "repo_name": None, "branch": None,
                              "session_id": None, "url": None})
            continue
        sub = re.match(r"^\s{2,}-\s*\[[ /]\]\s+(.+)", line)
        if sub:
            items.append({"title": sub.group(1).strip(), "type": "todo",
                          "pr_id": None, "repo_name": None, "branch": None,
                          "session_id": None, "url": None})
    return items


def main():
    print("\n=== Board Collector ===")

    board = read_board_md(TODO_OUTPUT)
    existing_count = sum(len(board[c]) for c in COLUMNS)

    if existing_count == 0:
        print("  First run — extracting from Todo 2026.md")
        items = extract_from_source(TODO_SOURCE)
        board["inbox"] = items
        print(f"  Extracted {len(items)} items into Inbox")

    # Auto-populate from DB
    auto_populate(board)

    write_board_md(TODO_OUTPUT, board)
    print(f"  Wrote {TODO_OUTPUT.name}")

    sync_to_db(board)
    print("Board collection complete.")


if __name__ == "__main__":
    main()
