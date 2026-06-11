-- Control Center SQLite Schema

CREATE TABLE IF NOT EXISTS repos (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT    NOT NULL UNIQUE,
    paths       TEXT    NOT NULL,  -- JSON array of local paths
    ado_repo_id TEXT    NOT NULL,
    default_branch TEXT NOT NULL,
    last_synced TEXT
);

CREATE TABLE IF NOT EXISTS branches (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    repo_id         INTEGER NOT NULL REFERENCES repos(id),
    path            TEXT    NOT NULL,
    branch_name     TEXT    NOT NULL,
    is_worktree     INTEGER NOT NULL DEFAULT 0,
    worktree_name   TEXT,
    last_commit_hash TEXT,
    last_commit_msg  TEXT,
    last_commit_date TEXT,
    updated_at      TEXT    NOT NULL,
    UNIQUE(repo_id, path, branch_name)
);

CREATE TABLE IF NOT EXISTS pull_requests (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    repo_id             INTEGER NOT NULL REFERENCES repos(id),
    pr_id               INTEGER NOT NULL,
    title               TEXT    NOT NULL,
    author              TEXT    NOT NULL,
    author_id           TEXT,
    status              TEXT    NOT NULL,  -- active, completed, abandoned
    is_draft            INTEGER NOT NULL DEFAULT 0,
    source_branch       TEXT,
    target_branch       TEXT,
    created_date        TEXT,
    vote_status         INTEGER,  -- ADO vote value: 10=approved, 5=approved_with_suggestions, 0=no_vote, -5=waiting, -10=rejected
    thread_count_active INTEGER DEFAULT 0,
    thread_count_resolved INTEGER DEFAULT 0,
    closed_date         TEXT,
    description         TEXT,  -- first ~300 chars of PR description for timeline context
    reviewers           TEXT,  -- JSON array of {name, vote} for reviewer status
    last_pushed         TEXT,  -- last push/update timestamp
    url                 TEXT,
    updated_at          TEXT    NOT NULL,
    UNIQUE(repo_id, pr_id)
);

CREATE TABLE IF NOT EXISTS builds (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    repo_id         INTEGER NOT NULL REFERENCES repos(id),
    pr_id           INTEGER,  -- nullable, only for PR builds
    pipeline_id     INTEGER NOT NULL,
    pipeline_name   TEXT    NOT NULL,
    build_number    TEXT,
    status          TEXT    NOT NULL,  -- notStarted, inProgress, completed, cancelling, postponed
    result          TEXT,              -- succeeded, partiallySucceeded, failed, canceled, none
    source_branch   TEXT,
    start_time      TEXT,
    finish_time     TEXT,
    requested_by    TEXT,              -- who triggered the build
    url             TEXT,
    updated_at      TEXT    NOT NULL,
    UNIQUE(repo_id, pipeline_id, build_number)
);

CREATE TABLE IF NOT EXISTS agent_sessions (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    repo_id         INTEGER REFERENCES repos(id),
    path            TEXT    NOT NULL,
    agent_type      TEXT    NOT NULL,  -- copilot, claude
    session_id      TEXT,
    worktree_name   TEXT,
    branch          TEXT,
    summary         TEXT,
    created_date    TEXT,
    last_modified   TEXT,
    status          TEXT    NOT NULL DEFAULT 'active',  -- active, stale, completed
    metadata        TEXT,  -- JSON
    updated_at      TEXT    NOT NULL,
    UNIQUE(agent_type, session_id)
);

CREATE TABLE IF NOT EXISTS board_items (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    board_column TEXT   NOT NULL DEFAULT 'inbox',  -- inbox, today, in_progress, to_be_released, done
    type        TEXT    NOT NULL DEFAULT 'todo',    -- todo, pr, review, session
    title       TEXT    NOT NULL,
    description TEXT,               -- task description
    priority    TEXT    NOT NULL DEFAULT 'medium',  -- low, medium, high, urgent
    labels      TEXT,               -- JSON array of label strings
    pr_id       INTEGER,            -- linked PR
    repo_name   TEXT,               -- repo context
    branch      TEXT,               -- branch context
    build_status TEXT,              -- pending, running, success, failure
    session_id  TEXT,               -- linked session
    assignee    TEXT,               -- assigned person
    url         TEXT,               -- clickable link
    metadata    TEXT,               -- JSON
    position    INTEGER NOT NULL DEFAULT 0,  -- ordering within column
    created_at  TEXT    NOT NULL,
    updated_at  TEXT    NOT NULL
);

-- Indexes for common queries
CREATE INDEX IF NOT EXISTS idx_branches_repo ON branches(repo_id);
CREATE INDEX IF NOT EXISTS idx_pr_repo ON pull_requests(repo_id);
CREATE INDEX IF NOT EXISTS idx_pr_author ON pull_requests(author_id);
CREATE INDEX IF NOT EXISTS idx_builds_repo ON builds(repo_id);
CREATE INDEX IF NOT EXISTS idx_builds_pipeline ON builds(pipeline_id);
CREATE INDEX IF NOT EXISTS idx_agent_status ON agent_sessions(status);
CREATE INDEX IF NOT EXISTS idx_board_column ON board_items(board_column);
CREATE INDEX IF NOT EXISTS idx_board_type ON board_items(type);

-- v2: Branch commit history (last 10 per branch)
CREATE TABLE IF NOT EXISTS branch_commits (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    branch_id   INTEGER NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    hash        TEXT    NOT NULL,
    short_hash  TEXT    NOT NULL,
    message     TEXT    NOT NULL,
    author      TEXT    NOT NULL,
    commit_date TEXT    NOT NULL,
    UNIQUE(branch_id, hash)
);

CREATE INDEX IF NOT EXISTS idx_branch_commits_branch ON branch_commits(branch_id);

-- v2: PR thread content (review comments)
CREATE TABLE IF NOT EXISTS pr_threads (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    repo_id     INTEGER NOT NULL REFERENCES repos(id),
    pr_id       INTEGER NOT NULL,
    thread_id   INTEGER NOT NULL,
    status      TEXT    NOT NULL,  -- active, fixed, closed, wontFix, pending
    author      TEXT,
    content     TEXT,              -- first ~200 chars of comment body
    created_date TEXT,
    updated_date TEXT,
    UNIQUE(repo_id, pr_id, thread_id)
);

CREATE INDEX IF NOT EXISTS idx_pr_threads_pr ON pr_threads(repo_id, pr_id);

CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
