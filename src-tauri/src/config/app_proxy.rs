use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

pub(crate) const DEFAULT_LISTENER_BASE_PORT: u16 = 17_890;
pub(crate) const MAX_NODE_LISTENERS: usize = 31;

const fn default_listener_base_port() -> u16 {
    DEFAULT_LISTENER_BASE_PORT
}

const fn default_true() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum AppProxyRuleMode {
    /// Route through Clash default rules (mixed-port).
    #[default]
    Rules,
    /// Pin directly to a specific Mihomo proxy node or proxy group via a dedicated listener.
    Node,
    /// Bypass Clash completely (DIRECT).
    Direct,
    /// Block connections from this application (BLOCK).
    Block,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum AppProxyProtocol {
    Tcp,
    Udp,
    #[default]
    Both,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq, specta::Type)]
#[serde(default)]
pub struct AppProxyRule {
    pub id: String,
    /// Executable image name or wildcard supported by ProxyBridge (e.g. `chrome.exe`, `git.exe`).
    pub process_name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub mode: AppProxyRuleMode,
    /// Target Mihomo proxy node or proxy group name when `mode == AppProxyRuleMode::Node`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_node: Option<String>,
    pub protocol: AppProxyProtocol,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_hosts: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_ports: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_domains: Option<String>,
    pub localhost_via_proxy: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, specta::Type)]
#[serde(default)]
pub struct AppProxySettings {
    pub enabled: bool,
    /// Starting local loopback port for dedicated per-node Mihomo listeners.
    #[serde(default = "default_listener_base_port")]
    pub listener_base_port: u16,
    /// Forward DNS-snooped hostnames to Clash (SOCKS5h) so Clash domain rules & Fake-IP apply.
    #[serde(default = "default_true")]
    pub send_domain_to_proxy: bool,
    #[serde(default)]
    pub rules: Vec<AppProxyRule>,
}

impl Default for AppProxySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            listener_base_port: DEFAULT_LISTENER_BASE_PORT,
            send_domain_to_proxy: true,
            rules: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, specta::Type)]
pub struct AppProxyNodeBinding {
    pub node: String,
    pub listener_name: String,
    pub port: u16,
    pub fallback_to_rules: bool,
}

impl AppProxySettings {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            self.listener_base_port >= 1024,
            "App Proxy listener base port must be >= 1024"
        );
        let mut distinct_nodes = Vec::new();
        for rule in &self.rules {
            if !rule.enabled {
                continue;
            }
            let proc_name = rule.process_name.trim();
            ensure!(
                !proc_name.is_empty(),
                "Enabled App Proxy rule has an empty process name"
            );
            if rule.mode == AppProxyRuleMode::Node {
                let node = rule.target_node.as_deref().map_or_default(str::trim);
                ensure!(
                    !node.is_empty(),
                    "App Proxy rule for '{proc_name}' uses node mode without a target node"
                );
                if !distinct_nodes.iter().any(|existing: &String| existing == node) {
                    distinct_nodes.push(node.to_owned());
                }
            }
        }
        ensure!(
            distinct_nodes.len() <= MAX_NODE_LISTENERS,
            "App Proxy supports at most {MAX_NODE_LISTENERS} distinct pinned nodes simultaneously"
        );
        Ok(())
    }
}
