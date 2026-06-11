"""Create and seed a standalone demo database with realistic test data.

Usage:
    python demo/seed_demo_db.py          # creates demo.db in project root
    python demo/seed_demo_db.py --path /tmp/demo.db
"""

import json
import sqlite3
from datetime import datetime, timedelta, timezone
from pathlib import Path
from random import Random

ROOT = Path(__file__).resolve().parent.parent
SCHEMA = ROOT / "schema.sql"


def _ts(dt: datetime) -> str:
    return dt.strftime("%Y-%m-%dT%H:%M:%SZ")


def _now() -> datetime:
    return datetime.now(timezone.utc)


# ── Realistic fake data pools ──

REPOS = [
    {"name": "payments-service", "guid": "a1b2c3d4-0001-4000-8000-000000000001", "default_branch": "main"},
    {"name": "web-portal", "guid": "a1b2c3d4-0002-4000-8000-000000000002", "default_branch": "main"},
    {"name": "auth-gateway", "guid": "a1b2c3d4-0003-4000-8000-000000000003", "default_branch": "main"},
    {"name": "data-pipeline", "guid": "a1b2c3d4-0004-4000-8000-000000000004", "default_branch": "develop"},
    {"name": "mobile-api", "guid": "a1b2c3d4-0005-4000-8000-000000000005", "default_branch": "main"},
]

DEMO_USER = {"name": "Alex Chen", "id": "demo-user-001", "email": "alex.chen@contoso.com"}

TEAM = [
    {"name": "Jordan Rivera", "id": "demo-user-002"},
    {"name": "Sam Patel", "id": "demo-user-003"},
    {"name": "Morgan Kim", "id": "demo-user-004"},
    {"name": "Casey Brooks", "id": "demo-user-005"},
    {"name": "Taylor Nguyen", "id": "demo-user-006"},
]

PR_TITLES_MINE = [
    "Add retry logic to payment webhook handler",
    "Refactor auth token refresh flow",
    "Fix race condition in session cache invalidation",
    "Update API rate limiter to use sliding window",
    "Add OpenTelemetry tracing to checkout flow",
    "Migrate user preferences to new schema",
    "Implement feature flag for dark mode rollout",
    "Fix memory leak in WebSocket connection pool",
]

PR_TITLES_TEAM = [
    "Add pagination to transaction history endpoint",
    "Upgrade React Router to v7",
    "Fix CORS headers for mobile app preflight",
    "Add integration tests for SSO login flow",
    "Refactor database connection pooling",
    "Implement webhook signature verification",
    "Add Prometheus metrics to API gateway",
    "Fix timezone handling in report generation",
    "Update CI pipeline to use Node 22",
    "Add request body validation middleware",
]

BRANCH_PREFIXES = ["users/alex.chen/", "feature/", "bugfix/", "hotfix/"]
BRANCH_NAMES = [
    "payment-retry-logic", "auth-token-refresh", "session-cache-fix",
    "rate-limiter-v2", "otel-tracing", "schema-migration",
    "dark-mode-flag", "websocket-leak-fix", "transaction-pagination",
    "react-router-upgrade", "cors-mobile-fix", "sso-integration-tests",
]

COMMIT_MESSAGES = [
    "fix: handle edge case in error recovery",
    "feat: add structured logging",
    "refactor: extract helper for token validation",
    "test: add coverage for retry scenarios",
    "chore: update dependencies",
    "fix: correct off-by-one in pagination",
    "feat: implement graceful shutdown",
    "docs: update API changelog",
]

PIPELINE_NAMES = ["CI Build", "Deploy Staging", "Deploy Production", "Security Scan", "Integration Tests"]
PIPELINE_CATEGORIES = ["ci", "deploy", "deploy", "security", "test"]

BOARD_ITEMS = [
    # inbox
    ("inbox", "todo", "Review RFC for new caching strategy"),
    ("inbox", "todo", "Update team onboarding docs"),
    ("inbox", "review", "Review: Add Prometheus metrics"),
    # today
    ("today", "pr", "Fix race condition in session cache"),
    ("today", "todo", "Respond to design review feedback"),
    ("today", "todo", "Update sprint retro notes"),
    # in_progress
    ("in_progress", "pr", "Add OpenTelemetry tracing to checkout"),
    ("in_progress", "session", "Claude: refactor auth token refresh"),
    # to_be_released
    ("to_be_released", "pr", "Migrate user preferences to new schema"),
    ("to_be_released", "pr", "Update API rate limiter"),
    # done
    ("done", "todo", "Set up monitoring alerts for payment service"),
    ("done", "pr", "Fix memory leak in WebSocket pool"),
    ("done", "todo", "Write post-mortem for outage #247"),
]


def create_demo_db(db_path: Path):
    """Create a fresh demo database with realistic seed data."""
    # Fixed seed for consistent data across runs
    rng = Random(42)

    # Remove existing demo db
    if db_path.exists():
        db_path.unlink()

    # Initialize schema
    schema = SCHEMA.read_text(encoding="utf-8")
    conn = sqlite3.connect(str(db_path))
    conn.executescript(schema)

    now = _now()

    # ── Repos ──
    for repo in REPOS:
        conn.execute(
            "INSERT INTO repos (name, paths, ado_repo_id, default_branch, last_synced) VALUES (?, ?, ?, ?, ?)",
            (repo["name"], json.dumps([f"/projects/{repo['name']}"]), repo["guid"], repo["default_branch"], _ts(now - timedelta(minutes=5))),
        )

    # ── Branches ──
    for repo_id, repo in enumerate(REPOS, 1):
        # Default branch
        conn.execute(
            "INSERT INTO branches (repo_id, path, branch_name, is_worktree, last_commit_hash, last_commit_msg, last_commit_date, updated_at) VALUES (?, ?, ?, 0, ?, ?, ?, ?)",
            (repo_id, f"/projects/{repo['name']}", repo["default_branch"], f"abc{rng.randint(1000,9999)}", rng.choice(COMMIT_MESSAGES), _ts(now - timedelta(hours=rng.randint(1, 24))), _ts(now)),
        )
        # Feature branches
        for j in range(rng.randint(1, 3)):
            bn = rng.choice(BRANCH_PREFIXES) + rng.choice(BRANCH_NAMES)
            age = timedelta(hours=rng.randint(2, 72))
            conn.execute(
                "INSERT OR IGNORE INTO branches (repo_id, path, branch_name, is_worktree, worktree_name, last_commit_hash, last_commit_msg, last_commit_date, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                (repo_id, f"/projects/{repo['name']}", bn, rng.randint(0, 1), bn.split("/")[-1] if rng.randint(0, 1) else None, f"def{rng.randint(1000,9999)}", rng.choice(COMMIT_MESSAGES), _ts(now - age), _ts(now)),
            )

    # ── Pull Requests — mine ──
    pr_num = 1000
    for i, title in enumerate(PR_TITLES_MINE):
        repo_id = (i % len(REPOS)) + 1
        age_days = rng.uniform(0.2, 14)
        created = now - timedelta(days=age_days)
        status = "active" if i < 5 else "completed"
        is_draft = 1 if i == 4 else 0
        closed = _ts(now - timedelta(days=rng.uniform(0, 2))) if status == "completed" else None
        vote = rng.choice([0, 0, 5, 10, -5]) if status == "active" else 10
        threads_active = rng.randint(0, 4) if status == "active" else 0
        threads_resolved = rng.randint(0, 6)
        reviewers = json.dumps([
            {"name": TEAM[j]["name"], "vote": rng.choice([0, 0, 5, 10]) if status == "completed" else rng.choice([0, 0, 5, 10, -5])}
            for j in range(rng.randint(2, 4))
        ])
        branch = rng.choice(BRANCH_PREFIXES) + title.lower().replace(" ", "-")[:30]
        desc = f"## Summary\nThis PR {title.lower()}.\n\n## Changes\n- Updated core logic\n- Added tests\n- Updated documentation"

        conn.execute(
            """INSERT INTO pull_requests (repo_id, pr_id, title, author, author_id, status, is_draft, source_branch, target_branch,
               created_date, vote_status, thread_count_active, thread_count_resolved, closed_date, description, reviewers, last_pushed, url, updated_at)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (repo_id, pr_num + i, title, DEMO_USER["name"], DEMO_USER["id"], status, is_draft, branch, REPOS[repo_id - 1]["default_branch"],
             _ts(created), vote, threads_active, threads_resolved, closed, desc, reviewers, _ts(now - timedelta(hours=rng.randint(1, 48))),
             f"https://dev.azure.com/contoso/project/_git/{REPOS[repo_id-1]['name']}/pullrequest/{pr_num+i}", _ts(now)),
        )

    # ── Pull Requests — team ──
    for i, title in enumerate(PR_TITLES_TEAM):
        repo_id = (i % len(REPOS)) + 1
        author = TEAM[i % len(TEAM)]
        age_days = rng.uniform(0.5, 10)
        created = now - timedelta(days=age_days)
        status = "active" if i < 7 else "completed"
        is_draft = 1 if i == 6 else 0
        closed = _ts(now - timedelta(days=rng.uniform(0, 3))) if status == "completed" else None
        # My vote on their PRs
        my_vote = 0 if i < 3 else rng.choice([0, 5, 10])  # First 3 are "needs review"
        threads_active = rng.randint(0, 3) if status == "active" else 0
        reviewers = json.dumps([
            {"name": DEMO_USER["name"], "vote": my_vote},
            {"name": TEAM[(i + 1) % len(TEAM)]["name"], "vote": rng.choice([0, 5, 10])},
        ])
        branch = f"users/{author['name'].split()[0].lower()}/{title.lower().replace(' ', '-')[:25]}"
        desc = f"## What\n{title}\n\n## Why\nImproves reliability and performance."

        conn.execute(
            """INSERT INTO pull_requests (repo_id, pr_id, title, author, author_id, status, is_draft, source_branch, target_branch,
               created_date, vote_status, thread_count_active, thread_count_resolved, closed_date, description, reviewers, last_pushed, url, updated_at)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (repo_id, pr_num + 100 + i, title, author["name"], author["id"], status, is_draft, branch, REPOS[repo_id - 1]["default_branch"],
             _ts(created), my_vote, threads_active, rng.randint(0, 5), closed, desc, reviewers, _ts(now - timedelta(hours=rng.randint(1, 36))),
             f"https://dev.azure.com/contoso/project/_git/{REPOS[repo_id-1]['name']}/pullrequest/{pr_num+100+i}", _ts(now)),
        )

    # ── Builds ──
    build_num = 1
    for repo_id in range(1, len(REPOS) + 1):
        for pip_idx, (pname, pcat) in enumerate(zip(PIPELINE_NAMES, PIPELINE_CATEGORIES)):
            for k in range(rng.randint(2, 5)):
                age = timedelta(hours=rng.randint(1, 96))
                start = now - age
                dur = timedelta(minutes=rng.randint(2, 25))
                result = rng.choice(["succeeded", "succeeded", "succeeded", "failed", "partiallySucceeded"])
                status = "completed"
                conn.execute(
                    """INSERT OR IGNORE INTO builds (repo_id, pipeline_id, pipeline_name, build_number, status, result, source_branch, start_time, finish_time, url, updated_at)
                       VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                    (repo_id, pip_idx + 1, pname, f"{build_num}", status, result, rng.choice(["refs/heads/main", "refs/heads/develop", f"refs/heads/feature/{rng.choice(BRANCH_NAMES)}"]),
                     _ts(start), _ts(start + dur), f"https://dev.azure.com/contoso/project/_build/results?buildId={build_num}", _ts(now)),
                )
                build_num += 1

    # ── Agent Sessions ──
    session_configs = [
        ("copilot", "active", "payments-service", "users/alex.chen/payment-retry-logic", "Implementing retry with exponential backoff"),
        ("claude", "active", "auth-gateway", "users/alex.chen/auth-token-refresh", "Refactoring token refresh to use rotating keys"),
        ("copilot", "stale", "web-portal", "feature/dark-mode-flag", "Adding feature flag infrastructure"),
        ("claude", "completed", "data-pipeline", "bugfix/schema-migration", "Migrated user preferences table"),
        ("copilot", "active", "mobile-api", "feature/cors-mobile-fix", "Fixing CORS preflight for React Native"),
        ("claude", "stale", "payments-service", "feature/otel-tracing", "Adding OpenTelemetry spans to payment flow"),
    ]
    for i, (agent, status, repo_name, branch, summary) in enumerate(session_configs):
        repo_id = next((j + 1 for j, r in enumerate(REPOS) if r["name"] == repo_name), 1)
        age = timedelta(hours=rng.randint(1, 72))
        conn.execute(
            """INSERT INTO agent_sessions (repo_id, path, agent_type, session_id, branch, summary, created_date, last_modified, status, updated_at)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (repo_id, f"/projects/{repo_name}", agent, f"demo-session-{i:03d}", branch, summary,
             _ts(now - age - timedelta(hours=2)), _ts(now - age), status, _ts(now)),
        )

    # ── Board Items ──
    for col, item_type, title in BOARD_ITEMS:
        age = timedelta(hours=rng.randint(1, 120))
        conn.execute(
            "INSERT INTO board_items (board_column, type, title, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
            (col, item_type, title, _ts(now - age), _ts(now - timedelta(hours=rng.randint(0, 24)))),
        )

    # ── Settings ──
    conn.execute("INSERT INTO settings (key, value) VALUES ('branch_prefix', 'users/alex.chen/')")
    conn.execute("INSERT INTO settings (key, value) VALUES ('theme', 'day')")

    conn.commit()
    conn.close()
    print(f"Demo database created at {db_path}")
    return db_path


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser()
    parser.add_argument("--path", default=str(ROOT / "demo.db"))
    args = parser.parse_args()
    create_demo_db(Path(args.path))
