//! Comando chamado pelo Claude Code. Qualquer falha sai em silêncio com código 0.

use std::io::Read;
use std::time::Duration;

fn main() {
    let mut raw = String::new();
    if std::io::stdin().read_to_string(&mut raw).is_err() {
        return;
    }
    let Ok(event) = serde_json::from_str::<serde_json::Value>(&raw) else { return };
    let Some(secret) = dock_lib::read_secret() else { return };
    let project = std::env::var("CLAUDE_PROJECT_DIR").unwrap_or_else(|_| event["cwd"].as_str().unwrap_or("").into());
    let wait = if event["hook_event_name"] == "PermissionRequest" { 45 } else { 3 };
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
    let pipe = dock_lib::pipe_name();
    if let Some(out) = rt.block_on(dock_lib::ask(&pipe, &secret, &event, &project, Duration::from_secs(wait))) {
        println!("{out}");
    }
}
