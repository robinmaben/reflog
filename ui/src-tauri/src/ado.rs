use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use serde_json::Value;
use std::process::Command;

use crate::config::Config;

const ADO_RESOURCE: &str = "499b84ac-1321-427f-aa17-267ca6975798";

/// Get an Azure DevOps access token via the Azure CLI.
pub fn get_ado_token() -> Result<String, String> {
    let az = if cfg!(windows) { "az.cmd" } else { "az" };
    let output = Command::new(az)
        .args([
            "account",
            "get-access-token",
            "--resource",
            ADO_RESOURCE,
            "--query",
            "accessToken",
            "-o",
            "tsv",
        ])
        .output()
        .map_err(|e| format!("Failed to run az CLI: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("az CLI failed: {stderr}"));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Build authorization headers for ADO API calls.
pub fn ado_headers(token: &str) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    let val = format!("Bearer {token}");
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_str(&val).map_err(|e| format!("Invalid header value: {e}"))?,
    );
    Ok(headers)
}

/// Make a GET request to an ADO API endpoint.
pub async fn ado_get(config: &Config, token: &str, path: &str) -> Result<Value, String> {
    let path = path.trim_end_matches('&');
    let url = format!(
        "{}{}{}api-version={}",
        config.ado.base_url,
        path,
        if path.contains('?') { "&" } else { "?" },
        config.ado.api_version
    );

    let client = reqwest::Client::new();
    let headers = ado_headers(token)?;

    let resp = client
        .get(&url)
        .headers(headers)
        .send()
        .await
        .map_err(|e| format!("ADO request failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("ADO API error {status}: {body}"));
    }

    resp.json::<Value>()
        .await
        .map_err(|e| format!("Failed to parse ADO response: {e}"))
}
