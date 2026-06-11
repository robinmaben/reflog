use chrono::{Duration, Utc};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use rusqlite::{params, Connection};
use serde_json::json;

fn ts(dt: chrono::DateTime<Utc>) -> String {
    dt.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

struct DemoUser {
    name: &'static str,
    id: &'static str,
}

struct TeamMember {
    name: &'static str,
    id: &'static str,
}

pub fn seed_demo_db(conn: &Connection) -> Result<(), String> {
    let mut rng = StdRng::seed_from_u64(42);
    let now = Utc::now();

    let repos = vec![
        ("payments-service", "a1b2c3d4-0001-4000-8000-000000000001", "main"),
        ("web-portal", "a1b2c3d4-0002-4000-8000-000000000002", "main"),
        ("auth-gateway", "a1b2c3d4-0003-4000-8000-000000000003", "main"),
        ("data-pipeline", "a1b2c3d4-0004-4000-8000-000000000004", "develop"),
        ("mobile-api", "a1b2c3d4-0005-4000-8000-000000000005", "main"),
    ];

    let demo_user = DemoUser { name: "Alex Chen", id: "demo-user-001" };

    let team: Vec<TeamMember> = vec![
        TeamMember { name: "Jordan Rivera", id: "demo-user-002" },
        TeamMember { name: "Sam Patel", id: "demo-user-003" },
        TeamMember { name: "Morgan Kim", id: "demo-user-004" },
        TeamMember { name: "Casey Brooks", id: "demo-user-005" },
        TeamMember { name: "Taylor Nguyen", id: "demo-user-006" },
    ];

    let pr_titles_mine = vec![
        "Add retry logic to payment webhook handler",
        "Refactor auth token refresh flow",
        "Fix race condition in session cache invalidation",
        "Update API rate limiter to use sliding window",
        "Add OpenTelemetry tracing to checkout flow",
        "Migrate user preferences to new schema",
        "Implement feature flag for dark mode rollout",
        "Fix memory leak in WebSocket connection pool",
    ];

    let pr_titles_team = vec![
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
    ];

    let branch_prefixes = ["users/alex.chen/", "feature/", "bugfix/", "hotfix/"];
    let branch_names = [
        "payment-retry-logic", "auth-token-refresh", "session-cache-fix",
        "rate-limiter-v2", "otel-tracing", "schema-migration",
        "dark-mode-flag", "websocket-leak-fix", "transaction-pagination",
        "react-router-upgrade", "cors-mobile-fix", "sso-integration-tests",
    ];

    let commit_messages = [
        "fix: handle edge case in error recovery",
        "feat: add structured logging",
        "refactor: extract helper for token validation",
        "test: add coverage for retry scenarios",
        "chore: update dependencies",
        "fix: correct off-by-one in pagination",
        "feat: implement graceful shutdown",
        "docs: update API changelog",
    ];

    let pipeline_names = ["CI Build", "Deploy Staging", "Deploy Production", "Security Scan", "Integration Tests"];

    // Repos
    for (name, guid, default_branch) in &repos {
        let paths = serde_json::to_string(&vec![format!("/projects/{name}")]).unwrap();
        conn.execute(
            "INSERT INTO repos (name, paths, ado_repo_id, default_branch, last_synced) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![name, paths, guid, default_branch, ts(now - Duration::minutes(5))],
        ).map_err(|e| format!("seed repos: {e}"))?;
    }

    // Branches
    for (repo_id_0, (name, _, default_branch)) in repos.iter().enumerate() {
        let repo_id = (repo_id_0 + 1) as i64;
        let hours: i64 = rng.gen_range(1..24);
        conn.execute(
            "INSERT INTO branches (repo_id, path, branch_name, is_worktree, last_commit_hash, last_commit_msg, last_commit_date, updated_at) VALUES (?1, ?2, ?3, 0, ?4, ?5, ?6, ?7)",
            params![
                repo_id,
                format!("/projects/{name}"),
                default_branch,
                format!("abc{}", rng.gen_range(1000..9999)),
                commit_messages[rng.gen_range(0..commit_messages.len())],
                ts(now - Duration::hours(hours)),
                ts(now),
            ],
        ).map_err(|e| format!("seed branches: {e}"))?;

        let num_feature = rng.gen_range(1..=3);
        for _ in 0..num_feature {
            let bn = format!(
                "{}{}",
                branch_prefixes[rng.gen_range(0..branch_prefixes.len())],
                branch_names[rng.gen_range(0..branch_names.len())]
            );
            let age_h: i64 = rng.gen_range(2..72);
            let is_wt: i64 = rng.gen_range(0..=1);
            let wt_name: Option<String> = if rng.gen_range(0..=1) == 1 {
                bn.split('/').last().map(|s| s.to_string())
            } else {
                None
            };
            let _ = conn.execute(
                "INSERT OR IGNORE INTO branches (repo_id, path, branch_name, is_worktree, worktree_name, last_commit_hash, last_commit_msg, last_commit_date, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    repo_id,
                    format!("/projects/{name}"),
                    bn,
                    is_wt,
                    wt_name,
                    format!("def{}", rng.gen_range(1000..9999)),
                    commit_messages[rng.gen_range(0..commit_messages.len())],
                    ts(now - Duration::hours(age_h)),
                    ts(now),
                ],
            );
        }
    }

    // Pull Requests - mine
    let pr_base = 1000;
    let vote_choices = [0, 0, 5, 10, -5];
    let vote_completed = [0, 5, 10];
    for (i, title) in pr_titles_mine.iter().enumerate() {
        let repo_id = ((i % repos.len()) + 1) as i64;
        let age_hours: i64 = rng.gen_range(5..336);
        let created = now - Duration::hours(age_hours);
        let status = if i < 5 { "active" } else { "completed" };
        let is_draft: i64 = if i == 4 { 1 } else { 0 };
        let closed: Option<String> = if status == "completed" {
            Some(ts(now - Duration::hours(rng.gen_range(0..48))))
        } else {
            None
        };
        let vote: i64 = if status == "active" {
            vote_choices[rng.gen_range(0..vote_choices.len())]
        } else {
            10
        };
        let threads_active: i64 = if status == "active" { rng.gen_range(0..4) } else { 0 };
        let threads_resolved: i64 = rng.gen_range(0..6);

        let num_reviewers = rng.gen_range(2..=4).min(team.len());
        let reviewers: Vec<serde_json::Value> = (0..num_reviewers)
            .map(|j| {
                let v: i64 = if status == "completed" {
                    vote_completed[rng.gen_range(0..vote_completed.len())]
                } else {
                    vote_choices[rng.gen_range(0..vote_choices.len())]
                };
                json!({"name": team[j].name, "vote": v})
            })
            .collect();
        let reviewers_json = serde_json::to_string(&reviewers).unwrap();

        let branch = format!(
            "{}{}",
            branch_prefixes[rng.gen_range(0..branch_prefixes.len())],
            title.to_lowercase().replace(' ', "-").chars().take(30).collect::<String>()
        );
        let desc = format!(
            "## Summary\nThis PR {}.\n\n## Changes\n- Updated core logic\n- Added tests\n- Updated documentation",
            title.to_lowercase()
        );
        let repo_name = repos[i % repos.len()].0;
        let last_pushed = ts(now - Duration::hours(rng.gen_range(1..48)));

        conn.execute(
            "INSERT INTO pull_requests (repo_id, pr_id, title, author, author_id, status, is_draft, source_branch, target_branch, created_date, vote_status, thread_count_active, thread_count_resolved, closed_date, description, reviewers, last_pushed, url, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
            params![
                repo_id, pr_base + i as i64, title, demo_user.name, demo_user.id, status, is_draft,
                branch, repos[i % repos.len()].2, ts(created), vote, threads_active, threads_resolved,
                closed, desc, reviewers_json, last_pushed,
                format!("https://dev.azure.com/contoso/project/_git/{}/pullrequest/{}", repo_name, pr_base + i as i64),
                ts(now),
            ],
        ).map_err(|e| format!("seed my PRs: {e}"))?;
    }

    // Pull Requests - team
    for (i, title) in pr_titles_team.iter().enumerate() {
        let repo_id = ((i % repos.len()) + 1) as i64;
        let author = &team[i % team.len()];
        let age_hours: i64 = rng.gen_range(12..240);
        let created = now - Duration::hours(age_hours);
        let status = if i < 7 { "active" } else { "completed" };
        let is_draft: i64 = if i == 6 { 1 } else { 0 };
        let closed: Option<String> = if status == "completed" {
            Some(ts(now - Duration::hours(rng.gen_range(0..72))))
        } else {
            None
        };
        let my_vote: i64 = if i < 3 { 0 } else { vote_completed[rng.gen_range(0..vote_completed.len())] };
        let threads_active: i64 = if status == "active" { rng.gen_range(0..3) } else { 0 };

        let reviewers = json!([
            {"name": demo_user.name, "vote": my_vote},
            {"name": team[(i + 1) % team.len()].name, "vote": vote_completed[rng.gen_range(0..vote_completed.len())]},
        ]);
        let reviewers_json = serde_json::to_string(&reviewers).unwrap();
        let first_name = author.name.split_whitespace().next().unwrap_or("user").to_lowercase();
        let branch = format!(
            "users/{}/{}",
            first_name,
            title.to_lowercase().replace(' ', "-").chars().take(25).collect::<String>()
        );
        let desc = format!("## What\n{title}\n\n## Why\nImproves reliability and performance.");
        let repo_name = repos[i % repos.len()].0;

        conn.execute(
            "INSERT INTO pull_requests (repo_id, pr_id, title, author, author_id, status, is_draft, source_branch, target_branch, created_date, vote_status, thread_count_active, thread_count_resolved, closed_date, description, reviewers, last_pushed, url, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
            params![
                repo_id, (pr_base + 100 + i as i64), title, author.name, author.id, status, is_draft,
                branch, repos[i % repos.len()].2, ts(created), my_vote, threads_active, rng.gen_range(0i64..5),
                closed, desc, reviewers_json, ts(now - Duration::hours(rng.gen_range(1..36))),
                format!("https://dev.azure.com/contoso/project/_git/{}/pullrequest/{}", repo_name, pr_base + 100 + i as i64),
                ts(now),
            ],
        ).map_err(|e| format!("seed team PRs: {e}"))?;
    }

    // Builds
    let mut build_num = 1i64;
    let results = ["succeeded", "succeeded", "succeeded", "failed", "partiallySucceeded"];
    for repo_id_0 in 0..repos.len() {
        let repo_id = (repo_id_0 + 1) as i64;
        for (pip_idx, pname) in pipeline_names.iter().enumerate() {
            let count = rng.gen_range(2..=5);
            for _ in 0..count {
                let age_h: i64 = rng.gen_range(1..96);
                let start = now - Duration::hours(age_h);
                let dur_m: i64 = rng.gen_range(2..25);
                let result = results[rng.gen_range(0..results.len())];
                let src_branches = ["refs/heads/main", "refs/heads/develop"];
                let src = if rng.gen_range(0..3) < 2 {
                    src_branches[rng.gen_range(0..src_branches.len())].to_string()
                } else {
                    format!("refs/heads/feature/{}", branch_names[rng.gen_range(0..branch_names.len())])
                };

                let _ = conn.execute(
                    "INSERT OR IGNORE INTO builds (repo_id, pipeline_id, pipeline_name, build_number, status, result, source_branch, start_time, finish_time, url, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                    params![
                        repo_id, (pip_idx + 1) as i64, pname, build_num.to_string(), "completed", result,
                        src, ts(start), ts(start + Duration::minutes(dur_m)),
                        format!("https://dev.azure.com/contoso/project/_build/results?buildId={build_num}"),
                        ts(now),
                    ],
                );
                build_num += 1;
            }
        }
    }

    // Agent Sessions
    let sessions = vec![
        ("copilot", "active", "payments-service", "users/alex.chen/payment-retry-logic", "Implementing retry with exponential backoff"),
        ("claude", "active", "auth-gateway", "users/alex.chen/auth-token-refresh", "Refactoring token refresh to use rotating keys"),
        ("copilot", "stale", "web-portal", "feature/dark-mode-flag", "Adding feature flag infrastructure"),
        ("claude", "completed", "data-pipeline", "bugfix/schema-migration", "Migrated user preferences table"),
        ("copilot", "active", "mobile-api", "feature/cors-mobile-fix", "Fixing CORS preflight for React Native"),
        ("claude", "stale", "payments-service", "feature/otel-tracing", "Adding OpenTelemetry spans to payment flow"),
    ];
    for (i, (agent, status, repo_name, branch, summary)) in sessions.iter().enumerate() {
        let repo_id = repos.iter().position(|r| r.0 == *repo_name).map(|p| (p + 1) as i64).unwrap_or(1);
        let age_h: i64 = rng.gen_range(1..72);
        conn.execute(
            "INSERT INTO agent_sessions (repo_id, path, agent_type, session_id, branch, summary, created_date, last_modified, status, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                repo_id, format!("/projects/{repo_name}"), agent, format!("demo-session-{i:03}"),
                branch, summary,
                ts(now - Duration::hours(age_h + 2)), ts(now - Duration::hours(age_h)),
                status, ts(now),
            ],
        ).map_err(|e| format!("seed sessions: {e}"))?;
    }

    // Board Items
    let board_items = vec![
        ("inbox", "todo", "Review RFC for new caching strategy"),
        ("inbox", "todo", "Update team onboarding docs"),
        ("inbox", "review", "Review: Add Prometheus metrics"),
        ("today", "pr", "Fix race condition in session cache"),
        ("today", "todo", "Respond to design review feedback"),
        ("today", "todo", "Update sprint retro notes"),
        ("in_progress", "pr", "Add OpenTelemetry tracing to checkout"),
        ("in_progress", "session", "Claude: refactor auth token refresh"),
        ("to_be_released", "pr", "Migrate user preferences to new schema"),
        ("to_be_released", "pr", "Update API rate limiter"),
        ("done", "todo", "Set up monitoring alerts for payment service"),
        ("done", "pr", "Fix memory leak in WebSocket pool"),
        ("done", "todo", "Write post-mortem for outage #247"),
    ];
    for (col, item_type, title) in &board_items {
        let age_h: i64 = rng.gen_range(1..120);
        conn.execute(
            "INSERT INTO board_items (board_column, type, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![col, item_type, title, ts(now - Duration::hours(age_h)), ts(now - Duration::hours(rng.gen_range(0..24)))],
        ).map_err(|e| format!("seed board: {e}"))?;
    }

    // Settings
    conn.execute("INSERT INTO settings (key, value) VALUES ('branch_prefix', 'users/alex.chen/')", [])
        .map_err(|e| format!("seed settings: {e}"))?;
    conn.execute("INSERT INTO settings (key, value) VALUES ('theme', 'day')", [])
        .map_err(|e| format!("seed settings: {e}"))?;

    Ok(())
}
