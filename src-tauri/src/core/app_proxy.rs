use crate::config::{
    Config, MixedPort,
    app_proxy::{AppProxyNodeBinding, AppProxyProtocol, AppProxyRuleMode, AppProxySettings},
};
use crate::core::{
    CoreManager,
    manager::RunningMode,
    service::{
        active_service_supports_app_proxy, get_app_proxy_flows_by_service, get_app_proxy_status_by_service,
        sync_app_proxy_by_service,
    },
};
use anyhow::{Result, bail};
use clash_verge_logging::{Type, logging};
use clash_verge_service_ipc::{
    AppProxyAction as ServiceAction, AppProxyEndpoint, AppProxyFlow, AppProxyProtocol as ServiceProtocol,
    AppProxyRuleSpec, AppProxyStatus, AppProxySyncRequest,
};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct AppProxyStatusView {
    pub supported_platform: bool,
    pub service_running: bool,
    pub service_supports_app_proxy: bool,
    pub dll_available: bool,
    pub running: bool,
    pub enabled: bool,
    pub active_endpoints: u32,
    pub active_rules: u32,
    pub mixed_port: u16,
    pub relay_tcp_port: u16,
    pub relay_udp_port: u16,
    pub bindings: Vec<AppProxyNodeBinding>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct AppProxyFlowView {
    pub id: String,
    pub pid: u32,
    pub proxy_config_id: u32,
    pub rule_id: u32,
    pub age_ms: u32,
    pub sent: f64,
    pub received: f64,
    pub port: u16,
    pub is_udp: bool,
    pub is_ipv6: bool,
    pub process_name: String,
    pub host: String,
}

impl From<AppProxyFlow> for AppProxyFlowView {
    fn from(flow: AppProxyFlow) -> Self {
        Self {
            id: flow.id.to_string(),
            pid: flow.pid,
            proxy_config_id: flow.proxy_config_id,
            rule_id: flow.rule_id,
            age_ms: flow.age_ms,
            sent: flow.sent as f64,
            received: flow.received as f64,
            port: flow.port,
            is_udp: flow.is_udp,
            is_ipv6: flow.is_ipv6,
            process_name: flow.process_name,
            host: flow.host,
        }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct RunningProcessInfo {
    pub name: String,
    pub path: Option<String>,
    pub pid: u32,
}

fn node_endpoint_id(node: &str) -> String {
    format!("node:{node}")
}

fn extract_clash_auth(config: &serde_yaml_ng::Mapping) -> (Option<String>, Option<String>) {
    let Some(entries) = config.get("authentication").and_then(serde_yaml_ng::Value::as_sequence) else {
        return (None, None);
    };
    for entry in entries {
        if let Some(pair) = entry.as_str()
            && let Some((user, pass)) = pair.split_once(':')
        {
            return (Some(user.to_owned()), Some(pass.to_owned()));
        }
    }
    (None, None)
}

async fn build_sync_request(settings: &AppProxySettings) -> AppProxySyncRequest {
    let mixed_port = MixedPort::effective().await;
    let bindings = crate::enhance::app_proxy::current_bindings();
    let (auth_user, auth_pass) = {
        let runtime = Config::runtime().await;
        let runtime_arc = runtime.latest_arc();
        runtime_arc.config.as_ref().map_or((None, None), extract_clash_auth)
    };

    let mut endpoints = Vec::with_capacity(1 + bindings.len());
    endpoints.push(AppProxyEndpoint {
        id: "default".to_owned(),
        proxy_type: "socks5".to_owned(),
        host: "127.0.0.1".to_owned(),
        port: mixed_port,
        username: auth_user,
        password: auth_pass,
        send_domain_to_proxy: settings.send_domain_to_proxy,
    });

    let mut node_to_endpoint = HashMap::with_capacity(bindings.len());
    for binding in &bindings {
        let endpoint_id = node_endpoint_id(&binding.node);
        endpoints.push(AppProxyEndpoint {
            id: endpoint_id.clone(),
            proxy_type: "socks5".to_owned(),
            host: "127.0.0.1".to_owned(),
            port: binding.port,
            username: None,
            password: None,
            send_domain_to_proxy: settings.send_domain_to_proxy,
        });
        node_to_endpoint.insert(binding.node.clone(), endpoint_id);
    }

    let rules = settings
        .rules
        .iter()
        .map(|rule| {
            let protocol = match rule.protocol {
                AppProxyProtocol::Tcp => ServiceProtocol::Tcp,
                AppProxyProtocol::Udp => ServiceProtocol::Udp,
                AppProxyProtocol::Both => ServiceProtocol::Both,
            };
            let (action, endpoint_id) = match rule.mode {
                AppProxyRuleMode::Rules => (ServiceAction::Proxy, Some("default".to_owned())),
                AppProxyRuleMode::Node => {
                    let chosen = rule
                        .target_node
                        .as_deref()
                        .map(str::trim)
                        .and_then(|node| node_to_endpoint.get(node).cloned())
                        .or_else(|| Some("default".to_owned()));
                    (ServiceAction::Proxy, chosen)
                }
                AppProxyRuleMode::Direct => (ServiceAction::Direct, None),
                AppProxyRuleMode::Block => (ServiceAction::Block, None),
            };
            AppProxyRuleSpec {
                process_name: rule.process_name.clone(),
                target_hosts: rule.target_hosts.clone(),
                target_ports: rule.target_ports.clone(),
                target_domains: rule.target_domains.clone(),
                protocol,
                action,
                endpoint_id,
                localhost_via_proxy: rule.localhost_via_proxy,
                enabled: rule.enabled,
            }
        })
        .collect();

    AppProxySyncRequest {
        enabled: settings.enabled,
        endpoints,
        rules,
        relay_tcp_port: settings.relay_tcp_port,
        relay_udp_port: settings.relay_udp_port,
    }
}

async fn status_view_from(raw: Option<AppProxyStatus>, last_error: Option<String>) -> AppProxyStatusView {
    let service_running = matches!(*CoreManager::global().get_running_mode(), RunningMode::Service);
    let service_supports = service_running && active_service_supports_app_proxy();
    let mixed_port = MixedPort::effective().await;
    let bindings = crate::enhance::app_proxy::current_bindings();

    let settings = Config::verge().await.latest_arc().app_proxy.clone().unwrap_or_default();

    match raw {
        Some(status) => AppProxyStatusView {
            supported_platform: cfg!(target_os = "windows"),
            service_running,
            service_supports_app_proxy: service_supports,
            dll_available: status.available,
            running: status.running,
            enabled: status.enabled,
            active_endpoints: u32::try_from(status.active_endpoints).unwrap_or(u32::MAX),
            active_rules: u32::try_from(status.active_rules).unwrap_or(u32::MAX),
            mixed_port,
            relay_tcp_port: status.relay_tcp_port,
            relay_udp_port: status.relay_udp_port,
            bindings,
            last_error: last_error.or(status.last_error),
        },
        None => AppProxyStatusView {
            supported_platform: cfg!(target_os = "windows"),
            service_running,
            service_supports_app_proxy: service_supports,
            dll_available: false,
            running: false,
            enabled: false,
            active_endpoints: 0,
            active_rules: 0,
            mixed_port,
            relay_tcp_port: settings.relay_tcp_port,
            relay_udp_port: settings.relay_udp_port,
            bindings,
            last_error,
        },
    }
}

pub(crate) async fn sync_strict() -> Result<AppProxyStatusView> {
    let settings = Config::verge().await.latest_arc().app_proxy.clone().unwrap_or_default();

    if !cfg!(target_os = "windows") {
        if settings.enabled {
            bail!("应用代理（ProxyBridge）目前仅支持 Windows 平台");
        }
        return Ok(status_view_from(None, None).await);
    }

    let service_running = matches!(*CoreManager::global().get_running_mode(), RunningMode::Service);
    if !service_running {
        if settings.enabled {
            bail!("应用代理需要启用并运行 Clash Verge Service（服务模式）");
        }
        return Ok(status_view_from(None, None).await);
    }

    if !active_service_supports_app_proxy() {
        if settings.enabled {
            bail!("当前安装的 Clash Verge Service 版本不支持应用代理，请重新安装最新版服务");
        }
        return Ok(status_view_from(None, None).await);
    }

    if !settings.enabled {
        let request = build_sync_request(&settings).await;
        let status = sync_app_proxy_by_service(&request).await?;
        crate::core::app_proxy_overlay::notify_refresh();
        return Ok(status_view_from(Some(status), None).await);
    }

    settings.validate()?;
    let request = build_sync_request(&settings).await;
    let status = sync_app_proxy_by_service(&request).await?;
    crate::core::app_proxy_overlay::notify_refresh();
    Ok(status_view_from(Some(status), None).await)
}

pub(crate) async fn sync_best_effort() {
    #[cfg(target_os = "windows")]
    {
        if !matches!(*CoreManager::global().get_running_mode(), RunningMode::Service)
            || !active_service_supports_app_proxy()
        {
            return;
        }
        let settings = Config::verge().await.latest_arc().app_proxy.clone().unwrap_or_default();
        if !settings.enabled {
            let request = build_sync_request(&settings).await;
            if let Err(error) = sync_app_proxy_by_service(&request).await {
                logging!(debug, Type::Service, "App Proxy pause skipped: {error:#}");
            }
            return;
        }
        if let Err(error) = sync_strict().await {
            logging!(warn, Type::Service, "App Proxy auto-sync failed: {error:#}");
        }
    }
}

pub(crate) async fn status() -> AppProxyStatusView {
    if !cfg!(target_os = "windows") {
        return status_view_from(
            None,
            Some("App Proxy (ProxyBridge) is only supported on Windows".to_owned()),
        )
        .await;
    }
    if !matches!(*CoreManager::global().get_running_mode(), RunningMode::Service) {
        return status_view_from(None, None).await;
    }
    if !active_service_supports_app_proxy() {
        return status_view_from(
            None,
            Some("Installed Clash Verge Service does not support App Proxy; reinstall service".to_owned()),
        )
        .await;
    }
    match get_app_proxy_status_by_service().await {
        Ok(raw) => status_view_from(Some(raw), None).await,
        Err(error) => status_view_from(None, Some(format!("{error:#}"))).await,
    }
}

pub(crate) async fn flows() -> Result<Vec<AppProxyFlowView>> {
    if !cfg!(target_os = "windows")
        || !matches!(*CoreManager::global().get_running_mode(), RunningMode::Service)
        || !active_service_supports_app_proxy()
    {
        return Ok(Vec::new());
    }
    let items = get_app_proxy_flows_by_service().await?;
    Ok(items.into_iter().map(AppProxyFlowView::from).collect())
}

async fn close_stale_connections_if_configured() {
    let should_close = Config::verge().await.data_arc().auto_close_connection.unwrap_or(true);
    if !should_close {
        return;
    }
    crate::process::AsyncHandler::spawn(|| async {
        if let Err(err) = crate::core::handle::Handle::mihomo().close_all_connections().await {
            logging!(
                debug,
                Type::Core,
                "App Proxy skipped closing stale Mihomo connections: {err}"
            );
        }
    });
}

pub(crate) async fn toggle_rule_direct_mode(rule_id: &str) -> Result<AppProxyRuleMode> {
    let mut settings = Config::verge().await.latest_arc().app_proxy.clone().unwrap_or_default();
    let Some(rule) = settings.rules.iter_mut().find(|r| r.id == rule_id) else {
        bail!("App Proxy rule '{rule_id}' not found");
    };
    let next_mode = rule.toggle_direct_mode();
    let patch = crate::config::IVerge {
        app_proxy: Some(settings),
        ..Default::default()
    };
    crate::feat::patch_verge(&patch, false).await?;
    close_stale_connections_if_configured().await;
    crate::core::app_proxy_overlay::notify_refresh();
    Ok(next_mode)
}

pub(crate) async fn set_rule_target(rule_id: &str, mode: AppProxyRuleMode, target_node: Option<String>) -> Result<()> {
    let mut settings = Config::verge().await.latest_arc().app_proxy.clone().unwrap_or_default();
    let Some(rule) = settings.rules.iter_mut().find(|r| r.id == rule_id) else {
        bail!("App Proxy rule '{rule_id}' not found");
    };
    let cleaned_node = target_node
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if mode == AppProxyRuleMode::Node && cleaned_node.is_none() {
        bail!("Target node is required when switching to node mode");
    }
    rule.mode = mode;
    if matches!(mode, AppProxyRuleMode::Rules | AppProxyRuleMode::Node) {
        rule.last_proxy_mode = Some(mode);
    }
    if mode == AppProxyRuleMode::Node {
        rule.target_node = cleaned_node;
    } else if mode == AppProxyRuleMode::Rules {
        rule.target_node = None;
    }
    let patch = crate::config::IVerge {
        app_proxy: Some(settings),
        ..Default::default()
    };
    crate::feat::patch_verge(&patch, false).await?;
    close_stale_connections_if_configured().await;
    crate::core::app_proxy_overlay::notify_refresh();
    Ok(())
}

#[cfg(target_os = "windows")]
pub(crate) fn list_running_processes() -> Result<Vec<RunningProcessInfo>> {
    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt as _;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        bail!("CreateToolhelp32Snapshot failed: {}", std::io::Error::last_os_error());
    }

    let mut by_name: BTreeMap<String, RunningProcessInfo> = BTreeMap::new();
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

    if unsafe { Process32FirstW(snapshot, &raw mut entry) } != 0 {
        loop {
            let name_len = entry
                .szExeFile
                .iter()
                .position(|&ch| ch == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = OsString::from_wide(&entry.szExeFile[..name_len])
                .to_string_lossy()
                .into_owned();
            let pid = entry.th32ProcessID;
            let key = name.to_ascii_lowercase();

            if pid > 4
                && !name.is_empty()
                && !matches!(
                    key.as_str(),
                    "verge-mihomo.exe"
                        | "verge-mihomo-alpha.exe"
                        | "clash-verge.exe"
                        | "clash-verge-service.exe"
                        | "svchost.exe"
                        | "system"
                        | "registry"
                )
                && !by_name.contains_key(&key)
            {
                let path = query_process_image_path(
                    pid,
                    OpenProcess,
                    PROCESS_QUERY_LIMITED_INFORMATION,
                    QueryFullProcessImageNameW,
                    CloseHandle,
                );
                by_name.insert(key, RunningProcessInfo { name, path, pid });
            }

            if unsafe { Process32NextW(snapshot, &raw mut entry) } == 0 {
                break;
            }
        }
    }

    unsafe {
        CloseHandle(snapshot);
    }

    Ok(by_name.into_values().collect())
}

#[cfg(target_os = "windows")]
fn query_process_image_path(
    pid: u32,
    open_process: unsafe extern "system" fn(u32, i32, u32) -> windows_sys::Win32::Foundation::HANDLE,
    access: u32,
    query_name: unsafe extern "system" fn(windows_sys::Win32::Foundation::HANDLE, u32, *mut u16, *mut u32) -> i32,
    close_handle: unsafe extern "system" fn(windows_sys::Win32::Foundation::HANDLE) -> i32,
) -> Option<String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt as _;

    let handle = unsafe { open_process(access, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe { query_name(handle, 0, buf.as_mut_ptr(), &raw mut len) } != 0;
    unsafe {
        close_handle(handle);
    }
    if ok && len > 0 {
        Some(OsString::from_wide(&buf[..len as usize]).to_string_lossy().into_owned())
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn list_running_processes() -> Result<Vec<RunningProcessInfo>> {
    Ok(Vec::new())
}
