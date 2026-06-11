// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ado;
mod collectors;
mod commands;
mod config;
mod db;
mod demo;
mod models;
mod pty;
mod supervisor;

use db::AppDb;
use pty::PtyManager;
use supervisor::Supervisor;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(AppDb::new().expect("Failed to initialize database"))
        .manage(PtyManager::new())
        .manage(Supervisor::new())
        .invoke_handler(tauri::generate_handler![
            // Status & setup
            commands::status::get_status,
            commands::status::setup_config,
            commands::status::init_demo,
            commands::status::demo_status,
            // Data queries
            commands::data::get_stats,
            commands::data::get_timeline,
            commands::data::get_pull_requests,
            commands::data::get_branches,
            commands::data::get_builds,
            commands::data::get_sessions,
            commands::data::get_session_transcript,
            commands::data::get_repos,
            // v2: Enriched data
            commands::data::get_branch_commits,
            commands::data::get_pr_threads,
            commands::data::get_build_for_branch,
            commands::data::get_build_timeline,
            // v2: Actions
            commands::data::approve_pr,
            commands::data::resolve_thread,
            // Board
            commands::board::get_board,
            commands::board::move_board_item,
            commands::board::add_board_item,
            commands::board::update_board_item,
            commands::board::delete_board_item,
            // Collectors
            collectors::trigger_refresh,
            // Settings
            commands::settings::get_settings,
            commands::settings::update_settings,
            // Worktree
            commands::worktree::create_worktree,
            // PTY
            commands::pty::pty_spawn,
            commands::pty::pty_write,
            commands::pty::pty_resize,
            commands::pty::pty_kill,
            commands::pty::pty_attach,
            // Supervisor
            commands::supervisor::supervisor_load_config,
            commands::supervisor::supervisor_list,
            commands::supervisor::supervisor_start,
            commands::supervisor::supervisor_stop,
            commands::supervisor::supervisor_restart,
            commands::supervisor::supervisor_get_logs,
            commands::supervisor::supervisor_run_command,
        ])
        .setup(|app| {
            // Spawn background collection timer
            let _handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                // Wait 10 seconds before first collection
                tokio::time::sleep(std::time::Duration::from_secs(10)).await;

                loop {
                    let cfg_path = config::config_path();
                    if cfg_path.exists() {
                        if let Ok(cfg) = config::Config::load(&cfg_path) {
                            if let Err(e) = collectors::run_all_collectors(&cfg).await {
                                eprintln!("Background collection error: {e}");
                            }
                        }
                    }
                    // Default 5-minute interval
                    tokio::time::sleep(std::time::Duration::from_secs(300)).await;
                }
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
