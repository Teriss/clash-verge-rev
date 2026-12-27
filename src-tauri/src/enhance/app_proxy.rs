use crate::config::app_proxy::{
    AppProxyNodeBinding, AppProxyRuleMode, AppProxySettings, DEFAULT_LISTENER_BASE_PORT, MAX_NODE_LISTENERS,
};
use anyhow::Result;
use clash_verge_logging::{Type, logging};
use parking_lot::RwLock;
use serde_yaml_ng::{Mapping, Value};
use std::collections::HashSet;
use std::sync::LazyLock;

const LISTENER_PREFIX: &str = "verge-app-proxy-";
const BUILTIN_OUTBOUNDS: [&str; 4] = ["DIRECT", "REJECT", "REJECT-DROP", "PASS"];

static ACTIVE_BINDINGS: LazyLock<RwLock<Vec<AppProxyNodeBinding>>> = LazyLock::new(|| RwLock::new(Vec::new()));

pub(crate) fn current_bindings() -> Vec<AppProxyNodeBinding> {
    ACTIVE_BINDINGS.read().clone()
}

fn set_current_bindings(bindings: Vec<AppProxyNodeBinding>) {
    *ACTIVE_BINDINGS.write() = bindings;
}

fn collect_used_ports(config: &Mapping, existing_listeners: &[Value]) -> HashSet<u16> {
    let mut used = HashSet::new();
    for key in ["port", "socks-port", "mixed-port", "redir-port", "tproxy-port"] {
        if let Some(port) = config
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|p| u16::try_from(p).ok())
            && port != 0
        {
            used.insert(port);
        }
    }
    for listener in existing_listeners {
        if let Some(port) = listener
            .get("port")
            .and_then(Value::as_u64)
            .and_then(|p| u16::try_from(p).ok())
            && port != 0
        {
            used.insert(port);
        }
    }
    used
}

fn collect_static_outbounds(config: &Mapping) -> HashSet<String> {
    let mut names: HashSet<String> = BUILTIN_OUTBOUNDS.iter().map(|&s| s.to_owned()).collect();
    for key in ["proxies", "proxy-groups"] {
        if let Some(items) = config.get(key).and_then(Value::as_sequence) {
            for item in items {
                if let Some(name) = item.get("name").and_then(Value::as_str) {
                    names.insert(name.to_owned());
                }
            }
        }
    }
    names
}

fn has_proxy_providers(config: &Mapping) -> bool {
    config
        .get("proxy-providers")
        .and_then(Value::as_mapping)
        .is_some_and(|map| !map.is_empty())
}

fn allocate_port(start: u16, used: &mut HashSet<u16>) -> Result<u16> {
    let base = if start >= 1024 {
        start
    } else {
        DEFAULT_LISTENER_BASE_PORT
    };
    let mut candidate = base;
    for _ in 0..4096 {
        if candidate >= 1024 && !used.contains(&candidate) {
            used.insert(candidate);
            return Ok(candidate);
        }
        candidate = if candidate == u16::MAX { 1024 } else { candidate + 1 };
    }
    anyhow::bail!("No free local port available for App Proxy Mihomo listeners")
}

/// Injects a default Mihomo TLS/HTTP/QUIC sniffer when App Proxy is active and the user has not
/// configured a custom `sniffer` block. This recovers real hostnames from TLS ClientHello SNI even
/// when long-running apps reuse expired OS/Chromium DNS entries (including GFW-poisoned IPs) or DoH.
fn ensure_default_sniffer(config: &mut Mapping) {
    let has_custom_sniffer = config.get("sniffer").is_some_and(|val| !matches!(val, Value::Null));
    if has_custom_sniffer {
        return;
    }

    let mut http_cfg = Mapping::new();
    http_cfg.insert(
        "ports".into(),
        Value::Sequence(vec![Value::from(80_u64), Value::from("8080-8880")]),
    );
    http_cfg.insert("override-destination".into(), true.into());

    let mut tls_cfg = Mapping::new();
    tls_cfg.insert(
        "ports".into(),
        Value::Sequence(vec![Value::from(443_u64), Value::from(8443_u64)]),
    );

    let mut quic_cfg = Mapping::new();
    quic_cfg.insert(
        "ports".into(),
        Value::Sequence(vec![Value::from(443_u64), Value::from(8443_u64)]),
    );

    let mut sniff_map = Mapping::new();
    sniff_map.insert("HTTP".into(), Value::Mapping(http_cfg));
    sniff_map.insert("TLS".into(), Value::Mapping(tls_cfg));
    sniff_map.insert("QUIC".into(), Value::Mapping(quic_cfg));

    let mut sniffer = Mapping::new();
    sniffer.insert("enable".into(), true.into());
    sniffer.insert("force-dns-mapping".into(), true.into());
    sniffer.insert("parse-pure-ip".into(), true.into());
    sniffer.insert("override-destination".into(), true.into());
    sniffer.insert("sniff".into(), Value::Mapping(sniff_map));

    config.insert("sniffer".into(), Value::Mapping(sniffer));
}

pub(super) fn apply(config: &mut Mapping, settings: Option<&AppProxySettings>) -> Result<()> {
    let bindings = apply_and_plan(config, settings)?;
    set_current_bindings(bindings);
    Ok(())
}

fn apply_and_plan(config: &mut Mapping, settings: Option<&AppProxySettings>) -> Result<Vec<AppProxyNodeBinding>> {
    let mut listeners: Vec<Value> = match config.remove("listeners") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Sequence(items)) => items
            .into_iter()
            .filter(|item| {
                !item
                    .get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|name| name.starts_with(LISTENER_PREFIX))
            })
            .collect(),
        Some(other) => {
            config.insert("listeners".into(), other);
            anyhow::bail!("Expected a sequence for listeners in Mihomo configuration");
        }
    };

    let Some(settings) = settings.filter(|s| s.enabled) else {
        if !listeners.is_empty() {
            config.insert("listeners".into(), listeners.into());
        }
        return Ok(Vec::new());
    };

    settings.validate()?;

    if settings.send_domain_to_proxy {
        ensure_default_sniffer(config);
    }

    let mut target_nodes: Vec<String> = Vec::new();
    for rule in &settings.rules {
        if !rule.enabled || rule.mode != AppProxyRuleMode::Node {
            continue;
        }
        if let Some(node) = rule.target_node.as_deref().map(str::trim).filter(|s| !s.is_empty())
            && !target_nodes.iter().any(|existing| existing == node)
        {
            if target_nodes.len() >= MAX_NODE_LISTENERS {
                break;
            }
            target_nodes.push(node.to_owned());
        }
    }

    if target_nodes.is_empty() {
        if !listeners.is_empty() {
            config.insert("listeners".into(), listeners.into());
        }
        return Ok(Vec::new());
    }

    let mut used_ports = collect_used_ports(config, &listeners);
    used_ports.insert(settings.relay_tcp_port);
    used_ports.insert(settings.relay_udp_port);
    let static_outbounds = collect_static_outbounds(config);
    let allow_dynamic_provider_nodes = has_proxy_providers(config);
    let mut bindings = Vec::with_capacity(target_nodes.len());

    for (index, node) in target_nodes.into_iter().enumerate() {
        let port = allocate_port(settings.listener_base_port, &mut used_ports)?;
        let listener_name = format!("{LISTENER_PREFIX}{index}");
        let node_known = static_outbounds.contains(&node) || allow_dynamic_provider_nodes;

        let mut entry = Mapping::new();
        entry.insert("name".into(), listener_name.as_str().into());
        entry.insert("type".into(), "mixed".into());
        entry.insert("listen".into(), "127.0.0.1".into());
        entry.insert("port".into(), u64::from(port).into());
        entry.insert("udp".into(), true.into());

        if node_known {
            entry.insert("proxy".into(), node.as_str().into());
        } else {
            logging!(
                warn,
                Type::Config,
                "App Proxy pinned node '{}' not found in current profile; listener {} will fall back to Clash rules",
                node,
                listener_name
            );
        }

        listeners.push(Value::Mapping(entry));
        bindings.push(AppProxyNodeBinding {
            node,
            listener_name,
            port,
            fallback_to_rules: !node_known,
        });
    }

    config.insert("listeners".into(), listeners.into());
    Ok(bindings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::app_proxy::{AppProxyProtocol, AppProxyRule};

    fn make_rule(id: &str, proc_name: &str, mode: AppProxyRuleMode, target_node: Option<&str>) -> AppProxyRule {
        AppProxyRule {
            id: id.to_owned(),
            process_name: proc_name.to_owned(),
            enabled: true,
            mode,
            target_node: target_node.map(str::to_owned),
            last_proxy_mode: None,
            show_overlay: true,
            protocol: AppProxyProtocol::Both,
            target_hosts: None,
            target_ports: None,
            target_domains: None,
            localhost_via_proxy: false,
            note: None,
        }
    }

    #[test]
    fn generates_deduplicated_node_listeners_avoiding_port_conflicts() -> Result<()> {
        let mut config: Mapping = serde_yaml_ng::from_str(
            r"
mixed-port: 17890
proxies:
  - { name: 'HK-01', type: ss }
  - { name: 'JP-02', type: ss }
proxy-groups:
  - { name: 'Streaming', type: select, proxies: ['HK-01', 'JP-02'] }
listeners:
  - { name: 'user-custom', type: socks, listen: '127.0.0.1', port: 17891 }
",
        )?;

        let settings = AppProxySettings {
            enabled: true,
            listener_base_port: 17890,
            send_domain_to_proxy: true,
            rules: vec![
                make_rule("1", "app1.exe", AppProxyRuleMode::Node, Some("HK-01")),
                make_rule("2", "app2.exe", AppProxyRuleMode::Node, Some("HK-01")),
                make_rule("3", "app3.exe", AppProxyRuleMode::Node, Some("Streaming")),
                make_rule("4", "app4.exe", AppProxyRuleMode::Rules, None),
            ],
            ..Default::default()
        };

        let bindings = apply_and_plan(&mut config, Some(&settings))?;

        let listeners = config["listeners"]
            .as_sequence()
            .ok_or_else(|| anyhow::anyhow!("listeners sequence"))?;
        assert_eq!(listeners.len(), 3);
        assert_eq!(listeners[0]["name"], "user-custom");
        assert_eq!(listeners[1]["name"], "verge-app-proxy-0");
        assert_eq!(listeners[1]["port"], 17892);
        assert_eq!(listeners[1]["proxy"], "HK-01");
        assert_eq!(listeners[1]["udp"], true);
        assert_eq!(listeners[2]["name"], "verge-app-proxy-1");
        assert_eq!(listeners[2]["port"], 17893);
        assert_eq!(listeners[2]["proxy"], "Streaming");

        assert_eq!(bindings.len(), 2);
        assert_eq!(bindings[0].node, "HK-01");
        assert_eq!(bindings[0].port, 17892);
        assert!(!bindings[0].fallback_to_rules);
        assert_eq!(bindings[1].node, "Streaming");
        assert_eq!(bindings[1].port, 17893);
        Ok(())
    }

    #[test]
    fn missing_node_falls_back_gracefully_without_proxy_providers() -> Result<()> {
        let mut config: Mapping = serde_yaml_ng::from_str(
            r"
proxies:
  - { name: 'US-01', type: ss }
",
        )?;
        let settings = AppProxySettings {
            enabled: true,
            listener_base_port: 18000,
            send_domain_to_proxy: true,
            rules: vec![make_rule("1", "app.exe", AppProxyRuleMode::Node, Some("Removed-Node"))],
            ..Default::default()
        };

        let bindings = apply_and_plan(&mut config, Some(&settings))?;

        let listeners = config["listeners"]
            .as_sequence()
            .ok_or_else(|| anyhow::anyhow!("listeners sequence"))?;
        assert_eq!(listeners.len(), 1);
        assert!(listeners[0].get("proxy").is_none());
        assert_eq!(bindings.len(), 1);
        assert!(bindings[0].fallback_to_rules);
        Ok(())
    }

    #[test]
    fn enables_default_sniffer_for_app_proxy_without_overwriting_custom_config() -> Result<()> {
        let mut config: Mapping = serde_yaml_ng::from_str("mixed-port: 7890\n")?;
        let settings = AppProxySettings {
            enabled: true,
            send_domain_to_proxy: true,
            ..Default::default()
        };
        apply_and_plan(&mut config, Some(&settings))?;
        assert_eq!(config["sniffer"]["enable"], true);
        assert_eq!(config["sniffer"]["parse-pure-ip"], true);
        assert_eq!(config["sniffer"]["override-destination"], true);

        let mut custom: Mapping = serde_yaml_ng::from_str("sniffer:\n  enable: false\n")?;
        apply_and_plan(&mut custom, Some(&settings))?;
        assert_eq!(custom["sniffer"]["enable"], false);
        Ok(())
    }
}
