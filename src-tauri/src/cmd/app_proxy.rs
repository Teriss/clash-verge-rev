use super::{CmdResult, StringifyErr as _};
use crate::config::app_proxy::AppProxyRuleMode;
use crate::core::app_proxy::{AppProxyFlowView, AppProxyStatusView, RunningProcessInfo};
use crate::core::app_proxy_overlay::AppProxyOverlayStateView;

#[tauri::command]
#[specta::specta]
pub async fn get_app_proxy_status() -> CmdResult<AppProxyStatusView> {
    Ok(crate::core::app_proxy::status().await)
}

#[tauri::command]
#[specta::specta]
pub async fn get_app_proxy_flows() -> CmdResult<Vec<AppProxyFlowView>> {
    crate::core::app_proxy::flows().await.stringify_err()
}

#[tauri::command]
#[specta::specta]
pub async fn sync_app_proxy() -> CmdResult<AppProxyStatusView> {
    crate::core::app_proxy::sync_strict().await.stringify_err()
}

#[tauri::command]
#[specta::specta]
pub async fn list_running_processes() -> CmdResult<Vec<RunningProcessInfo>> {
    tokio::task::spawn_blocking(crate::core::app_proxy::list_running_processes)
        .await
        .map_err(|err| super::CommandFailure::plain(format!("process enumeration failed: {err}")))?
        .stringify_err()
}

#[tauri::command]
#[specta::specta]
pub async fn toggle_app_proxy_rule_direct(rule_id: String) -> CmdResult<AppProxyRuleMode> {
    crate::core::app_proxy::toggle_rule_direct_mode(&rule_id)
        .await
        .stringify_err()
}

#[tauri::command]
#[specta::specta]
pub async fn set_app_proxy_rule_target(
    rule_id: String,
    mode: AppProxyRuleMode,
    target_node: Option<String>,
) -> CmdResult<()> {
    crate::core::app_proxy::set_rule_target(&rule_id, mode, target_node)
        .await
        .stringify_err()
}

#[tauri::command]
#[specta::specta]
pub fn get_app_proxy_overlay_state(label: String) -> Option<AppProxyOverlayStateView> {
    crate::core::app_proxy_overlay::current_state_for_label(&label)
}

#[tauri::command]
#[specta::specta]
pub fn set_app_proxy_overlay_expanded(label: String, expanded: bool) {
    crate::core::app_proxy_overlay::set_expanded_for_label(&label, expanded);
}

#[tauri::command]
#[specta::specta]
pub fn preview_app_proxy_overlay_style(background_color: String, opacity: u8) {
    crate::core::app_proxy_overlay::preview_style(background_color, opacity);
}
