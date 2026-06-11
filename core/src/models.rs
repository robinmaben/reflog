use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct StatusResponse {
    pub configured: bool,
    pub db_exists: bool,
    pub needs_setup: bool,
    pub current: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub demo: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct SetupRequest {
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub ado_org: String,
    #[serde(default)]
    pub ado_project: String,
    #[serde(default)]
    pub ado_project_id: String,
    #[serde(default)]
    pub projects_root: String,
    #[serde(default)]
    pub todo_source: String,
    #[serde(default)]
    pub todo_output: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StatsResponse {
    pub my_prs: i64,
    pub threads: i64,
    pub review: i64,
    pub fails: i64,
    pub merged: i64,
    pub last_sync: Option<String>,
    pub user_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct TimelineEvent {
    #[serde(rename = "type")]
    pub event_type: String,
    pub icon: String,
    pub title: String,
    pub description: Option<String>,
    pub repo: Option<String>,
    pub branch: Option<String>,
    pub pr_id: Option<i64>,
    pub url: Option<String>,
    pub threads: Option<i64>,
    pub author: Option<String>,
    pub timestamp: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct BoardMoveRequest {
    pub item_id: i64,
    pub to_column: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct BoardAddRequest {
    pub title: String,
    #[serde(default = "default_inbox")]
    pub column: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_priority")]
    pub priority: String,
}

#[allow(dead_code)]
fn default_inbox() -> String {
    "inbox".to_string()
}

#[allow(dead_code)]
fn default_priority() -> String {
    "medium".to_string()
}

#[derive(Debug, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct WorktreeRequest {
    pub repo_name: String,
    pub branch_name: String,
    #[serde(default)]
    pub item_id: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct OkResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stderr: Option<String>,
}

impl OkResponse {
    pub fn ok() -> Self {
        Self {
            ok: true,
            error: None,
            path: None,
            branch: None,
            stderr: None,
        }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            path: None,
            branch: None,
            stderr: None,
        }
    }
}
