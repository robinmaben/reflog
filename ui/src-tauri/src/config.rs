use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub ado: AdoConfig,
    pub user: UserConfig,
    pub projects_root: String,
    #[serde(default)]
    pub repos: HashMap<String, RepoConfig>,
    #[serde(default)]
    pub todo: TodoConfig,
    #[serde(default)]
    pub db: DbConfig,
    #[serde(default)]
    pub dashboard: DashboardConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdoConfig {
    pub org: String,
    pub project: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default = "default_api_version")]
    pub api_version: String,
}

fn default_api_version() -> String {
    "7.0".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserConfig {
    pub display_name: String,
    pub id: String,
    #[serde(default)]
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoConfig {
    #[serde(default)]
    pub guid: String,
    #[serde(default = "default_branch")]
    pub default_branch: String,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub worktree_root: Option<String>,
    #[serde(default)]
    pub pipelines: Vec<PipelineConfig>,
}

fn default_branch() -> String {
    "main".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineConfig {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TodoConfig {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub output: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbConfig {
    #[serde(default = "default_db_path")]
    pub path: String,
}

impl Default for DbConfig {
    fn default() -> Self {
        Self {
            path: default_db_path(),
        }
    }
}

fn default_db_path() -> String {
    "control-center.db".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DashboardConfig {
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_refresh")]
    pub refresh_interval_seconds: u64,
}

fn default_port() -> u16 {
    8501
}

fn default_refresh() -> u64 {
    300
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let content =
            std::fs::read_to_string(path).map_err(|e| format!("Failed to read config: {e}"))?;
        serde_yaml::from_str(&content).map_err(|e| format!("Failed to parse config: {e}"))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let content =
            serde_yaml::to_string(self).map_err(|e| format!("Failed to serialize config: {e}"))?;
        std::fs::write(path, content).map_err(|e| format!("Failed to write config: {e}"))
    }
}

/// Resolve the app root directory (where config.yaml, schema.sql, etc. live).
/// In development this is the repo root; in production it's next to the executable.
pub fn app_root() -> PathBuf {
    // Check for REFLOG_ROOT env override first
    if let Ok(root) = std::env::var("REFLOG_ROOT") {
        return PathBuf::from(root);
    }
    // In dev, walk up from src-tauri to find schema.sql
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    // src-tauri -> ui -> repo root
    for _ in 0..3 {
        if dir.join("schema.sql").exists() {
            return dir;
        }
        if let Some(parent) = dir.parent() {
            dir = parent.to_path_buf();
        }
    }
    dir
}

pub fn config_path() -> PathBuf {
    app_root().join("config.yaml")
}

pub fn template_path() -> PathBuf {
    app_root().join("config.template.yaml")
}

pub fn db_path() -> PathBuf {
    app_root().join("control-center.db")
}

pub fn demo_db_path() -> PathBuf {
    app_root().join("demo.db")
}

pub fn workspace_config_path() -> PathBuf {
    app_root().join("reflog.yaml")
}

pub fn supervisor_status_path() -> PathBuf {
    app_root().join("supervisor-status.json")
}

/// Process definition from reflog.yaml
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessDef {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_proc_cwd")]
    pub cwd: String,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default = "default_restart_policy")]
    pub restart: String, // "on-crash" | "always" | "never"
    /// Commands run sequentially before the main process starts
    #[serde(default)]
    pub on_start: Vec<String>,
    /// Commands run after the process stops
    #[serde(default)]
    pub on_stop: Vec<String>,
    /// Named quick-action commands (shown in sidebar dropdown)
    #[serde(default)]
    pub commands: HashMap<String, String>,
}

fn default_proc_cwd() -> String {
    ".".to_string()
}

fn default_restart_policy() -> String {
    "on-crash".to_string()
}

/// Parsed reflog.yaml content
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkspaceConfig {
    #[serde(default)]
    pub processes: Vec<ProcessDef>,
}

impl WorkspaceConfig {
    pub fn load(path: &Path) -> Result<Self, String> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read reflog.yaml: {e}"))?;
        serde_yaml::from_str(&content).map_err(|e| format!("Failed to parse reflog.yaml: {e}"))
    }
}

pub fn schema_sql() -> &'static str {
    include_str!("../../../schema.sql")
}
