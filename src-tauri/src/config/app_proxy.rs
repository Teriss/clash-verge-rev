use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

pub(crate) const DEFAULT_LISTENER_BASE_PORT: u16 = 17_890;
pub(crate) const DEFAULT_RELAY_TCP_PORT: u16 = 34_020;
pub(crate) const DEFAULT_RELAY_UDP_PORT: u16 = 34_021;
pub(crate) const DEFAULT_OVERLAY_BG_COLOR: &str = "#ffffff";
pub(crate) const DEFAULT_OVERLAY_OPACITY: u8 = 78;
pub(crate) const MAX_NODE_LISTENERS: usize = 31;

const fn default_listener_base_port() -> u16 {
    DEFAULT_LISTENER_BASE_PORT
}

const fn default_relay_tcp_port() -> u16 {
    DEFAULT_RELAY_TCP_PORT
}

const fn default_relay_udp_port() -> u16 {
    DEFAULT_RELAY_UDP_PORT
}

fn default_overlay_bg_color() -> String {
    DEFAULT_OVERLAY_BG_COLOR.to_owned()
}

const fn default_overlay_opacity() -> u8 {
    DEFAULT_OVERLAY_OPACITY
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

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum AppProxyOverlayPosition {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    #[default]
    BottomRight,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum AppProxyOverlayVisibility {
    /// Always show while the target application window is visible.
    Always,
    /// Show only when the target application window is active/focused.
    #[default]
    ActiveOnly,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, specta::Type)]
#[serde(default)]
pub struct AppProxyOverlaySettings {
    /// Master switch for the per-application floating traffic & mode HUD.
    pub enabled: bool,
    /// Anchor corner/edge relative to the target application window (3x3 grid excluding center).
    pub position: AppProxyOverlayPosition,
    /// Show always while visible or only when the target window is active.
    pub visibility: AppProxyOverlayVisibility,
    /// Hex RGB background color for the translucent floating HUD (e.g. `#ffffff`).
    #[serde(default = "default_overlay_bg_color")]
    pub background_color: String,
    /// Background opacity percentage (35..=96).
    #[serde(default = "default_overlay_opacity")]
    pub opacity: u8,
}

impl Default for AppProxyOverlaySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            position: AppProxyOverlayPosition::default(),
            visibility: AppProxyOverlayVisibility::default(),
            background_color: default_overlay_bg_color(),
            opacity: DEFAULT_OVERLAY_OPACITY,
        }
    }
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
    /// Remembered proxy mode (`Rules` or `Node`) so quick-toggling Direct <-> Proxy restores it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_proxy_mode: Option<AppProxyRuleMode>,
    /// Whether to display the floating overlay HUD on this application's window.
    #[serde(default = "default_true")]
    pub show_overlay: bool,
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

impl AppProxyRule {
    /// Toggle between Direct mode and Proxy mode (`Rules` or `Node`), remembering the previous proxy mode.
    pub(crate) fn toggle_direct_mode(&mut self) -> AppProxyRuleMode {
        match self.mode {
            AppProxyRuleMode::Direct => {
                let has_target_node = self
                    .target_node
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|node| !node.is_empty());
                let restored = match self.last_proxy_mode {
                    Some(AppProxyRuleMode::Node) if has_target_node => AppProxyRuleMode::Node,
                    Some(AppProxyRuleMode::Rules) => AppProxyRuleMode::Rules,
                    _ if has_target_node => AppProxyRuleMode::Node,
                    _ => AppProxyRuleMode::Rules,
                };
                self.mode = restored;
                restored
            }
            AppProxyRuleMode::Rules | AppProxyRuleMode::Node => {
                self.last_proxy_mode = Some(self.mode);
                self.mode = AppProxyRuleMode::Direct;
                AppProxyRuleMode::Direct
            }
            AppProxyRuleMode::Block => {
                let has_target_node = self
                    .target_node
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|node| !node.is_empty());
                let target = match self.last_proxy_mode {
                    Some(AppProxyRuleMode::Node) if has_target_node => AppProxyRuleMode::Node,
                    _ => AppProxyRuleMode::Rules,
                };
                self.mode = target;
                target
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, specta::Type)]
#[serde(default)]
pub struct AppProxySettings {
    pub enabled: bool,
    /// Starting local loopback port for dedicated per-node Mihomo listeners.
    #[serde(default = "default_listener_base_port")]
    pub listener_base_port: u16,
    /// Local TCP relay port used internally by ProxyBridge WinDivert redirection.
    #[serde(default = "default_relay_tcp_port")]
    pub relay_tcp_port: u16,
    /// Local UDP relay port used internally by ProxyBridge WinDivert redirection.
    #[serde(default = "default_relay_udp_port")]
    pub relay_udp_port: u16,
    /// Forward DNS-snooped hostnames to Clash (SOCKS5h) so Clash domain rules & Fake-IP apply.
    #[serde(default = "default_true")]
    pub send_domain_to_proxy: bool,
    #[serde(default)]
    pub overlay: AppProxyOverlaySettings,
    #[serde(default)]
    pub rules: Vec<AppProxyRule>,
}

impl Default for AppProxySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            listener_base_port: DEFAULT_LISTENER_BASE_PORT,
            relay_tcp_port: DEFAULT_RELAY_TCP_PORT,
            relay_udp_port: DEFAULT_RELAY_UDP_PORT,
            send_domain_to_proxy: true,
            overlay: AppProxyOverlaySettings::default(),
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
        ensure!(
            self.relay_tcp_port >= 1024 && self.relay_udp_port >= 1024,
            "App Proxy relay TCP/UDP ports must be >= 1024"
        );
        ensure!(
            self.relay_tcp_port != self.relay_udp_port,
            "App Proxy relay TCP and UDP ports must be different"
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

    fn active_pinned_nodes(&self) -> Vec<String> {
        if !self.enabled {
            return Vec::new();
        }
        let mut nodes = Vec::new();
        for rule in &self.rules {
            if !rule.enabled || rule.mode != AppProxyRuleMode::Node {
                continue;
            }
            if let Some(node) = rule.target_node.as_deref().map(str::trim).filter(|s| !s.is_empty())
                && !nodes.iter().any(|existing: &String| existing == node)
            {
                nodes.push(node.to_owned());
            }
        }
        nodes
    }

    /// Returns true only when Mihomo's generated `verge-app-proxy-*` listener or sniffer configuration would change.
    pub(crate) fn needs_clash_reload(&self, next: &Self) -> bool {
        let prev_sniffer = self.enabled && self.send_domain_to_proxy;
        let next_sniffer = next.enabled && next.send_domain_to_proxy;
        if prev_sniffer != next_sniffer {
            return true;
        }
        let prev_nodes = self.active_pinned_nodes();
        let next_nodes = next.active_pinned_nodes();
        if prev_nodes != next_nodes {
            return true;
        }
        !next_nodes.is_empty()
            && (self.listener_base_port != next.listener_base_port
                || self.relay_tcp_port != next.relay_tcp_port
                || self.relay_udp_port != next.relay_udp_port)
    }

    /// Returns true when ProxyBridge service rules/endpoints/ports changed (ignores overlay-only or note edits).
    pub(crate) fn needs_service_sync(&self, next: &Self) -> bool {
        if self.enabled != next.enabled
            || self.relay_tcp_port != next.relay_tcp_port
            || self.relay_udp_port != next.relay_udp_port
            || self.send_domain_to_proxy != next.send_domain_to_proxy
        {
            return true;
        }
        if self.rules.len() != next.rules.len() {
            return true;
        }
        self.rules.iter().zip(&next.rules).any(|(a, b)| {
            a.enabled != b.enabled
                || a.process_name != b.process_name
                || a.mode != b.mode
                || a.target_node != b.target_node
                || a.protocol != b.protocol
                || a.target_hosts != b.target_hosts
                || a.target_ports != b.target_ports
                || a.target_domains != b.target_domains
                || a.localhost_via_proxy != b.localhost_via_proxy
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_direct_mode_preserves_and_restores_pinned_node() {
        let mut rule = AppProxyRule {
            id: "r1".to_owned(),
            process_name: "chrome.exe".to_owned(),
            enabled: true,
            mode: AppProxyRuleMode::Node,
            target_node: Some("HK-01".to_owned()),
            last_proxy_mode: None,
            show_overlay: true,
            protocol: AppProxyProtocol::Both,
            target_hosts: None,
            target_ports: None,
            target_domains: None,
            localhost_via_proxy: false,
            note: None,
        };

        assert_eq!(rule.toggle_direct_mode(), AppProxyRuleMode::Direct);
        assert_eq!(rule.mode, AppProxyRuleMode::Direct);
        assert_eq!(rule.last_proxy_mode, Some(AppProxyRuleMode::Node));
        assert_eq!(rule.target_node.as_deref(), Some("HK-01"));

        assert_eq!(rule.toggle_direct_mode(), AppProxyRuleMode::Node);
        assert_eq!(rule.mode, AppProxyRuleMode::Node);
        assert_eq!(rule.target_node.as_deref(), Some("HK-01"));
    }

    #[test]
    fn toggle_direct_mode_roundtrips_rules_mode() {
        let mut rule = AppProxyRule {
            id: "r2".to_owned(),
            process_name: "git.exe".to_owned(),
            enabled: true,
            mode: AppProxyRuleMode::Rules,
            ..Default::default()
        };

        assert_eq!(rule.toggle_direct_mode(), AppProxyRuleMode::Direct);
        assert_eq!(rule.toggle_direct_mode(), AppProxyRuleMode::Rules);
    }
}
