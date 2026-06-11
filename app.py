"""Control Center — repo tabs, diary, kanban todos, team activity."""

import json
import re
import sqlite3
import subprocess
from datetime import datetime, timezone
from pathlib import Path

import pandas as pd
import streamlit as st
import yaml

ROOT = Path(__file__).resolve().parent
CONFIG_PATH = ROOT / "config.yaml"


@st.cache_resource
def get_config():
    return yaml.safe_load(CONFIG_PATH.read_text(encoding="utf-8"))


@st.cache_resource
def get_db_path():
    config = get_config()
    return str(ROOT / config["db"]["path"])


def query(sql, params=()):
    conn = sqlite3.connect(get_db_path())
    conn.row_factory = sqlite3.Row
    rows = conn.execute(sql, params).fetchall()
    conn.close()
    return [dict(r) for r in rows]


def execute(sql, params=()):
    conn = sqlite3.connect(get_db_path())
    conn.execute(sql, params)
    conn.commit()
    conn.close()


def get_last_sync():
    rows = query("SELECT MAX(last_synced) as ts FROM repos")
    return rows[0]["ts"] if rows and rows[0]["ts"] else "Never"


def age_str(iso_str):
    if not iso_str:
        return ""
    try:
        if iso_str.endswith("Z"):
            iso_str = iso_str[:-1] + "+00:00"
        dt = datetime.fromisoformat(iso_str)
        if dt.tzinfo is None:
            dt = dt.replace(tzinfo=timezone.utc)
        delta = datetime.now(timezone.utc) - dt
        hours = delta.total_seconds() / 3600
        if hours < 1:
            return f"{int(hours * 60)}m"
        if hours < 24:
            return f"{hours:.0f}h"
        return f"{delta.days}d"
    except (ValueError, TypeError):
        return ""


def duration_str(start, end):
    if not start or not end:
        return ""
    try:
        s = datetime.fromisoformat(start.replace("Z", "+00:00"))
        e = datetime.fromisoformat(end.replace("Z", "+00:00"))
        mins = (e - s).total_seconds() / 60
        return f"{mins:.0f}m"
    except (ValueError, TypeError):
        return ""


VOTE_MAP = {10: "✅", 5: "👍", 0: "—", -5: "⏳", -10: "❌", None: "—"}
RESULT_MAP = {
    "succeeded": "✅", "partiallySucceeded": "⚠️", "failed": "❌",
    "canceled": "🚫", "inProgress": "⏳", "notStarted": "🔲", None: "—",
}
SESSION_STATUS = {"active": "🟢", "stale": "🟡", "completed": "⚪"}
AGENT_TYPE = {"copilot": "🤖 Copilot", "claude": "🟣 Claude"}

KANBAN_COLUMNS = ["inbox", "today", "in_progress", "done"]
KANBAN_LABELS = {"inbox": "📥 Inbox", "today": "📌 Today", "in_progress": "🔨 In Progress", "done": "✅ Done"}
KANBAN_MARKERS = {"inbox": "- [ ]", "today": "- [>]", "in_progress": "- [/]", "done": "- [x]"}

# ─── Page config ───
st.set_page_config(page_title="Control Center", page_icon="🎛️", layout="wide", initial_sidebar_state="collapsed")

config = get_config()
user_id = config["user"]["id"]
base_url = config["ado"]["base_url"]
TODO_PATH = Path(config["todo"]["output"])

# ─── Kanban helpers ───
def write_kanban_md(board: dict[str, list[str]]):
    """Write kanban board back to control-center.md in Obsidian."""
    today = datetime.now().strftime("%Y-%m-%d")
    headers = {"inbox": "Inbox", "today": "Today", "in_progress": "In Progress", "done": "Done"}
    lines = [f"# Control Center", f"_Updated {today}_", ""]
    for col in KANBAN_COLUMNS:
        lines.append(f"## {headers[col]}")
        marker = KANBAN_MARKERS[col]
        for item in board[col]:
            lines.append(f"{marker} {item}")
        lines.append("")
    TODO_PATH.write_text("\n".join(lines), encoding="utf-8")


def sync_board_to_db(board: dict[str, list[str]]):
    """Sync kanban board to SQLite."""
    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    conn = sqlite3.connect(get_db_path())
    conn.execute("DELETE FROM todos")
    for col in KANBAN_COLUMNS:
        for text in board[col]:
            conn.execute(
                "INSERT INTO todos (category, text, source_file, updated_at) VALUES (?, ?, ?, ?)",
                (col, text, str(TODO_PATH), now),
            )
    conn.commit()
    conn.close()


def load_board_from_db() -> dict[str, list[str]]:
    board = {c: [] for c in KANBAN_COLUMNS}
    rows = query("SELECT category, text FROM todos ORDER BY id")
    for r in rows:
        col = r["category"] if r["category"] in KANBAN_COLUMNS else "inbox"
        board[col].append(r["text"])
    return board


def move_item(board, from_col, to_col, idx):
    if 0 <= idx < len(board[from_col]):
        item = board[from_col].pop(idx)
        board[to_col].append(item)
    return board


# ─── Hero panel (replaces sidebar) ───
# Hide sidebar completely
st.markdown("<style>[data-testid='stSidebar']{display:none}</style>", unsafe_allow_html=True)

all_repos = query("SELECT id, name FROM repos ORDER BY name")
repo_map = {r["id"]: r["name"] for r in all_repos}

my_pr_count = query("SELECT COUNT(*) as c FROM pull_requests WHERE author_id = ? AND status = 'active'", (user_id,))[0]["c"]
attention_count = query(
    "SELECT COUNT(*) as c FROM pull_requests WHERE author_id = ? AND status = 'active' AND thread_count_active > 0",
    (user_id,),
)[0]["c"]
review_count = query(
    """SELECT COUNT(*) as c FROM pull_requests
       WHERE (author_id IS NULL OR author_id != ?) AND status = 'active'
             AND (vote_status IS NULL OR vote_status = 0)""",
    (user_id,),
)[0]["c"]
failed_count = query("SELECT COUNT(*) as c FROM builds WHERE result = 'failed'")[0]["c"]
merged_count = query("SELECT COUNT(*) as c FROM pull_requests WHERE author_id = ? AND status = 'completed'", (user_id,))[0]["c"]

# Compact hero strip
hero_cols = st.columns([3, 1, 1, 1, 1, 1, 2])
hero_cols[0].markdown("### 🎛️ Control Center")
hero_cols[1].metric("My PRs", my_pr_count)
hero_cols[2].metric("🔴 Threads", attention_count)
hero_cols[3].metric("👀 Review", review_count)
hero_cols[4].metric("❌ Fails", failed_count)
hero_cols[5].metric("✅ Merged", merged_count)

with hero_cols[6]:
    sync_col1, sync_col2 = st.columns([1, 2])
    sync_col2.caption(f"Synced: {get_last_sync()}")
    if sync_col1.button("🔄", help="Refresh all data"):
        with st.spinner("Collecting..."):
            result = subprocess.run(
                ["powershell", "-ExecutionPolicy", "Bypass", "-File",
                 str(ROOT / "collect_all.ps1"), "-DefaultOnly"],
                capture_output=True, text=True, cwd=str(ROOT), timeout=120,
            )
            if result.returncode != 0:
                st.error(result.stderr[-300:])
            st.cache_resource.clear()
            st.rerun()

st.markdown("---")

# ─── Main tabs ───
repo_names = [r["name"] for r in all_repos]
tab_labels = ["📋 Diary", "📥 Todos"] + repo_names
tabs = st.tabs(tab_labels)

# ═══════════════════════════════════════════
# DIARY TAB
# ═══════════════════════════════════════════
with tabs[0]:
    col_prev, col_now, col_next = st.columns(3)

    # ── PREVIOUS: Recently merged PRs + completed builds ──
    with col_prev:
        st.subheader("⏪ Previous")
        st.caption("Recently merged & completed")

        merged = query(
            """SELECT p.*, r.name as repo_name FROM pull_requests p
               JOIN repos r ON r.id = p.repo_id
               WHERE p.author_id = ? AND p.status = 'completed'
               ORDER BY p.closed_date DESC, p.created_date DESC LIMIT 15""",
            (user_id,),
        )
        if merged:
            for pr in merged:
                age = age_str(pr["closed_date"] or pr["created_date"])
                st.markdown(
                    f"**✅ #{pr['pr_id']}** {pr['title']}  \n"
                    f"`{pr['repo_name']}` · merged {age} ago"
                )
        else:
            st.caption("No recently merged PRs.")

    # ── CURRENT: Active branches, in-progress PRs, running builds ──
    with col_now:
        st.subheader("▶️ Current")
        st.caption("Active work right now")

        # Active PRs (mine, non-draft)
        active = query(
            """SELECT p.*, r.name as repo_name FROM pull_requests p
               JOIN repos r ON r.id = p.repo_id
               WHERE p.author_id = ? AND p.status = 'active' AND p.is_draft = 0
               ORDER BY p.thread_count_active DESC""",
            (user_id,),
        )
        if active:
            for pr in active:
                threads = f"💬 {pr['thread_count_active']}" if pr['thread_count_active'] else ""
                vote = VOTE_MAP.get(pr["vote_status"], "")
                st.markdown(
                    f"**🔵 #{pr['pr_id']}** {pr['title']}  \n"
                    f"`{pr['repo_name']}` · `{pr['source_branch']}` {vote} {threads}"
                )

        # Active branches with recent commits
        recent_branches = query(
            """SELECT b.*, r.name as repo_name FROM branches b
               JOIN repos r ON r.id = b.repo_id
               WHERE b.last_commit_date IS NOT NULL
               ORDER BY b.last_commit_date DESC LIMIT 8"""
        )
        if recent_branches:
            st.markdown("---")
            for b in recent_branches:
                wt = " 🔀" if b["is_worktree"] else ""
                st.markdown(
                    f"`{b['repo_name']}` · `{b['branch_name']}`{wt}  \n"
                    f"_{b['last_commit_msg'] or ''}_  · {age_str(b['last_commit_date'])} ago"
                )

        # Running/recent builds on my branches
        my_builds = query(
            """SELECT b.*, r.name as repo_name FROM builds b
               JOIN repos r ON r.id = b.repo_id
               WHERE b.status = 'inProgress'
               ORDER BY b.start_time DESC LIMIT 5"""
        )
        if my_builds:
            st.markdown("---")
            for b in my_builds:
                st.markdown(f"⏳ **{b['pipeline_name']}** `{b['source_branch']}` — building...")

    # ── NEXT: PRs needing action, reviews pending ──
    with col_next:
        st.subheader("⏩ Next")
        st.caption("Needs your attention")

        # My PRs with active threads
        threaded = query(
            """SELECT p.*, r.name as repo_name FROM pull_requests p
               JOIN repos r ON r.id = p.repo_id
               WHERE p.author_id = ? AND p.status = 'active' AND p.thread_count_active > 0
               ORDER BY p.thread_count_active DESC""",
            (user_id,),
        )
        if threaded:
            st.markdown("**Respond to threads:**")
            for pr in threaded:
                st.markdown(
                    f"💬 **#{pr['pr_id']}** {pr['title']}  \n"
                    f"`{pr['repo_name']}` · {pr['thread_count_active']} active threads"
                )

        # Drafts to finalize
        drafts = query(
            """SELECT p.*, r.name as repo_name FROM pull_requests p
               JOIN repos r ON r.id = p.repo_id
               WHERE p.author_id = ? AND p.status = 'active' AND p.is_draft = 1
               ORDER BY p.created_date DESC""",
            (user_id,),
        )
        if drafts:
            st.markdown("**Finalize drafts:**")
            for pr in drafts:
                st.markdown(
                    f"📝 **#{pr['pr_id']}** {pr['title']}  \n"
                    f"`{pr['repo_name']}` · {age_str(pr['created_date'])} old"
                )

        # PRs to review
        to_review = query(
            """SELECT p.*, r.name as repo_name FROM pull_requests p
               JOIN repos r ON r.id = p.repo_id
               WHERE (p.author_id IS NULL OR p.author_id != ?) AND p.status = 'active'
                     AND (p.vote_status IS NULL OR p.vote_status = 0)
               ORDER BY p.created_date ASC""",
            (user_id,),
        )
        if to_review:
            st.markdown("**Review these:**")
            for pr in to_review:
                st.markdown(
                    f"👀 **#{pr['pr_id']}** {pr['title']}  \n"
                    f"`{pr['repo_name']}` · by {pr['author']} · {age_str(pr['created_date'])} old"
                )

        # Failed builds
        fails = query(
            """SELECT b.*, r.name as repo_name FROM builds b
               JOIN repos r ON r.id = b.repo_id
               WHERE b.result = 'failed'
               ORDER BY b.start_time DESC LIMIT 5"""
        )
        if fails:
            st.markdown("**Fix failed builds:**")
            for b in fails:
                st.markdown(f"❌ **{b['pipeline_name']}** `{b['source_branch']}` · {age_str(b['start_time'])} ago")

        if not threaded and not drafts and not to_review and not fails:
            st.success("🎉 Nothing pending!")

# ═══════════════════════════════════════════
# TODOS KANBAN TAB
# ═══════════════════════════════════════════
with tabs[1]:
    board = load_board_from_db()

    # Add new item
    with st.expander("➕ Add item", expanded=False):
        new_text = st.text_input("Task", key="new_todo_text", label_visibility="collapsed", placeholder="New task...")
        add_col = st.selectbox("Column", KANBAN_COLUMNS, format_func=lambda c: KANBAN_LABELS[c], key="new_todo_col")
        if st.button("Add", key="add_todo") and new_text.strip():
            board[add_col].append(new_text.strip())
            sync_board_to_db(board)
            write_kanban_md(board)
            st.rerun()

    # Render columns
    cols = st.columns(4)
    for ci, col_name in enumerate(KANBAN_COLUMNS):
        with cols[ci]:
            items = board[col_name]
            st.markdown(f"### {KANBAN_LABELS[col_name]} ({len(items)})")
            st.markdown("---")

            for idx, item in enumerate(items):
                # Card container
                st.markdown(f"**{item}**")

                # Move buttons
                btn_cols = st.columns(4)
                moved = False

                if col_name != "inbox":
                    prev_col = KANBAN_COLUMNS[KANBAN_COLUMNS.index(col_name) - 1]
                    if btn_cols[0].button("◀", key=f"l_{col_name}_{idx}", help=f"Move to {KANBAN_LABELS[prev_col]}"):
                        board = move_item(board, col_name, prev_col, idx)
                        moved = True

                if col_name != "done":
                    next_col = KANBAN_COLUMNS[KANBAN_COLUMNS.index(col_name) + 1]
                    if btn_cols[1].button("▶", key=f"r_{col_name}_{idx}", help=f"Move to {KANBAN_LABELS[next_col]}"):
                        board = move_item(board, col_name, next_col, idx)
                        moved = True

                if btn_cols[3].button("🗑", key=f"d_{col_name}_{idx}", help="Delete"):
                    board[col_name].pop(idx)
                    moved = True

                if moved:
                    sync_board_to_db(board)
                    write_kanban_md(board)
                    st.rerun()

                st.markdown("---")

# ═══════════════════════════════════════════
# Per-repo tabs
# ═══════════════════════════════════════════
for i, repo_row in enumerate(all_repos):
    repo_id = repo_row["id"]
    repo_name = repo_row["name"]

    with tabs[i + 2]:
        col_left, col_right = st.columns([3, 2])

        with col_left:
            st.subheader("Branches")
            branches = query(
                "SELECT * FROM branches WHERE repo_id = ? ORDER BY is_worktree DESC, last_commit_date DESC",
                (repo_id,),
            )
            if branches:
                df = pd.DataFrame([{
                    "Branch": b["branch_name"],
                    "Type": "worktree" if b["is_worktree"] else "checkout",
                    "Worktree": b["worktree_name"] or "",
                    "Last Commit": b["last_commit_msg"] or "",
                    "Hash": b["last_commit_hash"] or "",
                    "Age": age_str(b["last_commit_date"]),
                } for b in branches])
                st.dataframe(df, width="stretch", hide_index=True)
            else:
                st.caption("No branches.")

        with col_right:
            st.subheader("Agent Sessions")
            sessions = query(
                """SELECT * FROM agent_sessions WHERE repo_id = ?
                   ORDER BY CASE status WHEN 'active' THEN 0 WHEN 'stale' THEN 1 ELSE 2 END,
                   last_modified DESC""",
                (repo_id,),
            )
            if sessions:
                for s in sessions:
                    status = SESSION_STATUS.get(s["status"], "⚪")
                    agent = AGENT_TYPE.get(s["agent_type"], s["agent_type"])
                    branch = s["branch"] or ""
                    wt = s["worktree_name"] or ""
                    mod = age_str(s["last_modified"])
                    label = f"{status} {agent}"
                    if branch:
                        label += f" — `{branch}`"
                    if wt:
                        label += f" ({wt})"
                    if mod:
                        label += f" · {mod} ago"
                    st.markdown(label)
            else:
                st.caption("No sessions.")

        # ── PRs: active + merged ──
        st.subheader("Pull Requests")
        prs = query(
            """SELECT * FROM pull_requests WHERE repo_id = ?
               ORDER BY
                   CASE status WHEN 'active' THEN 0 ELSE 1 END,
                   CASE WHEN author_id = ? THEN 0 ELSE 1 END,
                   thread_count_active DESC,
                   created_date DESC""",
            (repo_id, user_id),
        )
        if prs:
            df = pd.DataFrame([{
                "PR": f"#{p['pr_id']}",
                "Title": p["title"],
                "Author": p["author"],
                "Mine": "✓" if p["author_id"] == user_id else "",
                "Status": "🟢" if p["status"] == "active" else "✅ merged",
                "Threads": p["thread_count_active"] or 0,
                "Vote": VOTE_MAP.get(p["vote_status"], "—"),
                "Draft": "📝" if p["is_draft"] else "",
                "Branch": p["source_branch"],
                "Age": age_str(p["created_date"]),
                "URL": p["url"],
            } for p in prs])
            st.dataframe(
                df, width="stretch", hide_index=True,
                column_config={"URL": st.column_config.LinkColumn("Link", display_text="Open")},
            )
        else:
            st.caption("No PRs.")

        # ── Builds ──
        st.subheader("Builds")
        builds = query(
            "SELECT * FROM builds WHERE repo_id = ? ORDER BY pipeline_name, start_time DESC",
            (repo_id,),
        )
        if builds:
            df = pd.DataFrame([{
                "Pipeline": b["pipeline_name"],
                "Build": b["build_number"],
                "Result": RESULT_MAP.get(b["result"] or b["status"], "—"),
                "Branch": b["source_branch"],
                "Duration": duration_str(b["start_time"], b["finish_time"]),
                "When": age_str(b["start_time"]),
                "URL": b["url"],
            } for b in builds])
            st.dataframe(
                df, width="stretch", hide_index=True,
                column_config={"URL": st.column_config.LinkColumn("Link", display_text="Open")},
            )
        else:
            st.caption("No builds.")
