use crate::config::{AppConfig, DevicePolicy, TransparentRouteMode};
use std::process::Command;

pub const NFT_TABLE_NAME: &str = "tungbox";
pub const FWMARK_PROXY: u32 = 0x1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompatibilityReport {
    pub flow_offloading_active: bool,
    pub warnings: Vec<String>,
    pub blockers: Vec<String>,
}

/// Detect whether software/hardware Flow Offloading is enabled in firewall4 ruleset.
/// Flow offloading bypasses netfilter hooks and conflicts with transparent proxying.
pub fn inspect_flow_offloading(ruleset_text: &str) -> CompatibilityReport {
    let lower = ruleset_text.to_ascii_lowercase();
    let active = lower.contains("flowtable ") || lower.contains("flow offload @");
    let mut blockers = Vec::new();
    if active {
        blockers.push(
            "Flow Offloading (software/hardware) is enabled in firewall4; disable it before enabling transparent proxy."
                .to_string(),
        );
    }
    CompatibilityReport {
        flow_offloading_active: active,
        warnings: Vec::new(),
        blockers,
    }
}

/// Render an isolated `table inet tungbox` nftables ruleset.
/// All TungBox rules live exclusively inside this table so rollback/cleanup is a single
/// `delete table inet tungbox` without touching OpenWrt's own `inet fw4` table.
pub fn render_nftables_ruleset(cfg: &AppConfig) -> String {
    let mut out = String::new();
    out.push_str(&format!("table inet {NFT_TABLE_NAME}\n"));
    out.push_str(&format!("delete table inet {NFT_TABLE_NAME}\n\n"));

    if !cfg.enabled {
        return out;
    }

    let mut managed_macs: Vec<String> = Vec::new();
    let mut bypass_macs: Vec<String> = Vec::new();
    let mut blocked_macs: Vec<String> = Vec::new();

    for dev in &cfg.devices {
        match dev.policy {
            DevicePolicy::Rule | DevicePolicy::ForceProxy => managed_macs.push(dev.mac.clone()),
            DevicePolicy::Bypass => bypass_macs.push(dev.mac.clone()),
            DevicePolicy::Block => blocked_macs.push(dev.mac.clone()),
        }
    }

    out.push_str(&format!("table inet {NFT_TABLE_NAME} {{\n"));

    // MAC sets for per-device control
    out.push_str("    set managed_macs {\n        type ether_addr\n");
    if !managed_macs.is_empty() {
        out.push_str(&format!("        elements = {{ {} }}\n", managed_macs.join(", ")));
    }
    out.push_str("    }\n\n");

    out.push_str("    set bypass_macs {\n        type ether_addr\n");
    if !bypass_macs.is_empty() {
        out.push_str(&format!("        elements = {{ {} }}\n", bypass_macs.join(", ")));
    }
    out.push_str("    }\n\n");

    out.push_str("    set blocked_macs {\n        type ether_addr\n");
    if !blocked_macs.is_empty() {
        out.push_str(&format!("        elements = {{ {} }}\n", blocked_macs.join(", ")));
    }
    out.push_str("    }\n\n");

    // Drop blocked devices before auto_redirect can turn forwarding into input.
    out.push_str("    chain early_device_guard {\n        type filter hook prerouting priority -160; policy accept;\n");
    out.push_str(&format!("        iifname != \"{}\" return\n        fib daddr type {{ local, broadcast, multicast }} return\n",cfg.lan_proxy.interface));
    out.push_str(&format!("        ether saddr @blocked_macs fib daddr oifname != \"{}\" drop\n",cfg.lan_proxy.interface));
    if cfg.default_device_policy == DevicePolicy::Block {
        let allowed: Vec<_> = cfg.devices.iter().filter(|d|d.policy!=DevicePolicy::Block).map(|d|d.mac.clone()).collect();
        let predicate=if allowed.is_empty(){String::new()}else{format!("ether saddr != {{ {} }} ",allowed.join(", "))};
        out.push_str(&format!("        {}fib daddr oifname != \"{}\" drop\n",predicate,cfg.lan_proxy.interface));
    }
    out.push_str("    }\n\n");

    // 1. Device Block chain (drop WAN forwarding directly in netfilter, zero sing-box CPU)
    out.push_str("    chain forward_guard {\n");
    out.push_str("        type filter hook forward priority -10; policy accept;\n");
    out.push_str(&format!(
        "        iifname \"{}\" oifname != \"{}\" ether saddr @blocked_macs drop\n",
        cfg.lan_proxy.interface, cfg.lan_proxy.interface
    ));
    out.push_str("    }\n\n");

    // REDIRECT targets the LAN interface address, not loopback. The DNS listener
    // therefore binds wildcard; only LAN and local traffic may reach its port.
    out.push_str("    chain dns_input_guard {\n        type filter hook input priority -10; policy accept;\n");
    for protocol in ["udp", "tcp"] {
        out.push_str(&format!("        iifname != {{ \"{}\", \"lo\" }} {} dport {} drop\n", cfg.lan_proxy.interface, protocol, cfg.dns.listen_port));
    }
    out.push_str("    }\n\n");

    // 2. LAN Proxy WAN guard: explicitly drop WAN access to LAN proxy port
    if cfg.is_lan_proxy_effective() {
        out.push_str("    chain input_guard {\n");
        out.push_str("        type filter hook input priority -10; policy accept;\n");
        out.push_str(&format!(
            "        iifname != \"{}\" tcp dport {} drop\n",
            cfg.lan_proxy.interface, cfg.lan_proxy.port
        ));
        out.push_str(&format!(
            "        iifname != \"{}\" udp dport {} drop\n",
            cfg.lan_proxy.interface, cfg.lan_proxy.port
        ));
        out.push_str("    }\n\n");
    }

    // 3. DNS isolation: only managed devices have UDP/TCP 53 redirected to sing-box DNS port.
    // Unmanaged/bypass devices continue using dnsmasq directly and never receive Fake-IPs.
    out.push_str("    chain dns_redirect {\n");
    out.push_str("        type nat hook prerouting priority dstnat - 5; policy accept;\n");
    out.push_str(&format!(
        "        iifname != \"{}\" return\n",
        cfg.lan_proxy.interface
    ));
    out.push_str("        ether saddr @blocked_macs return\n");
    out.push_str("        ether saddr @bypass_macs return\n");
    if matches!(
        cfg.default_device_policy,
        DevicePolicy::Bypass | DevicePolicy::Block
    ) {
        out.push_str(&format!(
            "        ether saddr @managed_macs udp dport 53 redirect to :{}\n",
            cfg.dns.listen_port
        ));
        out.push_str(&format!(
            "        ether saddr @managed_macs tcp dport 53 redirect to :{}\n",
            cfg.dns.listen_port
        ));
    } else {
        out.push_str(&format!(
            "        udp dport 53 redirect to :{}\n",
            cfg.dns.listen_port
        ));
        out.push_str(&format!(
            "        tcp dport 53 redirect to :{}\n",
            cfg.dns.listen_port
        ));
    }
    out.push_str("    }\n\n");

    // 4. Transparent traffic marking (when using plugin-managed nftables route mode)
    if cfg.transparent_route_mode == TransparentRouteMode::Nftables {
        out.push_str("    chain prerouting_mark {\n");
        out.push_str("        type filter hook prerouting priority mangle; policy accept;\n");
        out.push_str(&format!(
            "        iifname != \"{}\" return\n",
            cfg.lan_proxy.interface
        ));
        out.push_str("        fib daddr type { local, broadcast, multicast } return\n");
        out.push_str("        ip daddr { 10.0.0.0/8, 127.0.0.0/8, 169.254.0.0/16, 172.16.0.0/12, 192.168.0.0/16 } return\n");
        out.push_str("        ip6 daddr { ::1/128, fc00::/7, fe80::/10 } return\n");
        out.push_str("        ether saddr @blocked_macs return\n");
        out.push_str("        ether saddr @bypass_macs return\n");

        if matches!(
            cfg.default_device_policy,
            DevicePolicy::Bypass | DevicePolicy::Block
        ) {
            out.push_str(&format!(
                "        ether saddr @managed_macs meta l4proto {{ tcp, udp }} meta mark set {FWMARK_PROXY}\n"
            ));
        } else {
            out.push_str(&format!(
                "        meta l4proto {{ tcp, udp }} meta mark set {FWMARK_PROXY}\n"
            ));
        }
        out.push_str("    }\n");
    }

    out.push_str("}\n");
    out
}

const AUTO_INCLUDE: &str = "/usr/share/nftables.d/ruleset-post/10-tungbox-auto-guard.nft";
const ROUTE_OWNER: &str = "/tmp/tungbox-route-owner";
const FORWARD_INCLUDE: &str = "/usr/share/nftables.d/chain-pre/forward/90-tungbox.nft";
const INPUT_INCLUDE: &str = "/usr/share/nftables.d/chain-pre/input/90-tungbox.nft";

fn forward_allow_rules(cfg: &AppConfig) -> String {
    format!("iifname \"{}\" accept comment \"tungbox-forward\"\noifname \"{}\" accept comment \"tungbox-forward\"\n", cfg.tun.interface_name, cfg.tun.interface_name)
}

fn input_allow_rules(cfg: &AppConfig) -> String {
    format!("iifname \"{}\" accept comment \"tungbox-input\"\n", cfg.tun.interface_name)
}

fn allow_tun_forwarding(cfg: &AppConfig) -> Result<(), String> {
    std::fs::create_dir_all(std::path::Path::new(FORWARD_INCLUDE).parent().unwrap()).map_err(|e|e.to_string())?;
    std::fs::write(FORWARD_INCLUDE, forward_allow_rules(cfg)).map_err(|e|e.to_string())?;
    std::fs::create_dir_all(std::path::Path::new(INPUT_INCLUDE).parent().unwrap()).map_err(|e|e.to_string())?;
    std::fs::write(INPUT_INCLUDE, input_allow_rules(cfg)).map_err(|e|e.to_string())?;
    for direction in ["iifname", "oifname"] {
        let result = Command::new("nft").args(["insert","rule","inet","fw4","forward",direction,cfg.tun.interface_name.as_str(),"accept","comment","\"tungbox-forward\""]).output().map_err(|e|e.to_string())?;
        if !result.status.success() { return Err(format!("fw4 integration failed: {}",String::from_utf8_lossy(&result.stderr).trim())); }
    }
    let input_res = Command::new("nft").args(["insert","rule","inet","fw4","input","iifname",cfg.tun.interface_name.as_str(),"accept","comment","\"tungbox-input\""]).output().map_err(|e|e.to_string())?;
    if !input_res.status.success() { return Err(format!("fw4 input integration failed: {}",String::from_utf8_lossy(&input_res.stderr).trim())); }
    Ok(())
}

fn remove_managed_routes() {
    let _ = std::fs::remove_file(FORWARD_INCLUDE);
    let _ = std::fs::remove_file(INPUT_INCLUDE);
    // Delete only the runtime rules carrying our ownership comment.
    for (chain, comment) in [("forward", "comment \"tungbox-forward\""), ("input", "comment \"tungbox-input\"")] {
        if let Ok(output) = Command::new("nft").args(["-a", "list", "chain", "inet", "fw4", chain]).output() {
            for line in String::from_utf8_lossy(&output.stdout).lines().filter(|l|l.contains(comment)) {
                if let Some(handle) = line.split("# handle ").nth(1).map(str::trim).filter(|h|h.chars().all(|c|c.is_ascii_digit())) {
                    let _ = Command::new("nft").args(["delete","rule","inet","fw4",chain,"handle",handle]).output();
                }
            }
        }
    }
    if let Ok(interface) = std::fs::read_to_string(ROUTE_OWNER) {
        let interface=interface.trim();
        if !interface.is_empty() && interface.chars().all(|c|c.is_ascii_alphanumeric() || "_-.".contains(c)) {
            for family in ["-4", "-6"] {
                let _ = Command::new("ip").args([family,"rule","del","priority","8990","fwmark","1","lookup","100"]).output();
                let _ = Command::new("ip").args([family,"route","del","default","table","100","dev",interface,"proto","99"]).output();
            }
        }
        let _ = std::fs::remove_file(ROUTE_OWNER);
    }

}

fn remove_auto_guards() {
    let _=std::fs::remove_file(AUTO_INCLUDE);
    for chain in ["prerouting","prerouting_udp_icmp","output","output_udp_icmp"] {
        if let Ok(output)=Command::new("nft").args(["-a","list","chain","inet","sing-box",chain]).output() {
            for line in String::from_utf8_lossy(&output.stdout).lines().filter(|l|l.contains("comment \"tungbox-auto-guard\"")) {
                if let Some(handle)=line.split("# handle ").nth(1).map(str::trim).filter(|s|s.chars().all(|c|c.is_ascii_digit())) {
                    let _=Command::new("nft").args(["delete","rule","inet","sing-box",chain,"handle",handle]).output();
                }
            }
        }
    }
}

fn auto_guard_rules(cfg: &AppConfig) -> String {
    let bypass: Vec<_>=cfg.devices.iter().filter(|d|d.policy==DevicePolicy::Bypass).map(|d|d.mac.clone()).collect();
    let managed: Vec<_>=cfg.devices.iter().filter(|d|d.policy!=DevicePolicy::Bypass).map(|d|d.mac.clone()).collect();
    let mut predicates=Vec::new();
    if !bypass.is_empty() { predicates.push(format!("ether saddr {{ {} }}",bypass.join(", "))); }
    if cfg.default_device_policy==DevicePolicy::Bypass {
        predicates.push(if managed.is_empty(){String::new()}else{format!("ether saddr != {{ {} }}",managed.join(", "))});
    }
    let mut rules=String::new();
    for chain in ["prerouting","prerouting_udp_icmp"] {
        for predicate in &predicates {
            rules.push_str(&format!("insert rule inet sing-box {} iifname \"{}\" {} meta mark set 0x2024 ct mark set 0x2024 return comment \"tungbox-auto-guard\"\n",chain,cfg.lan_proxy.interface,predicate));
        }
    }
    if !cfg.router_self_proxy {
        for chain in ["output","output_udp_icmp"] {
            rules.push_str(&format!("insert rule inet sing-box {} meta mark set 0x2024 return comment \"tungbox-auto-guard\"\n",chain));
        }
    }
    rules
}

/// Complete the policy-routing path when sing-box auto_route is disabled.
/// fw4's supported chain include keeps the owned allow rules across reloads.
pub fn apply_managed_routes(cfg: &AppConfig) -> Result<(), String> {
    remove_managed_routes();
    remove_auto_guards();
    if !cfg.enabled { return Ok(()); }
    if cfg.transparent_route_mode == TransparentRouteMode::AutoRedirect {
        allow_tun_forwarding(cfg)?;
        let rules=auto_guard_rules(cfg);
        return apply_nftables(&rules);
    }
    for family in ["-4", "-6"] {
        let routes=Command::new("ip").args(["-j",family,"route","show","table","100"]).output().map_err(|e|e.to_string())?;
        if serde_json::from_slice::<serde_json::Value>(&routes.stdout).ok().and_then(|v|v.as_array().map(|a|!a.is_empty())).unwrap_or(false) {
            return Err("routing table 100 is already owned by another component".into());
        }
        let rules=Command::new("ip").args(["-j",family,"rule","show"]).output().map_err(|e|e.to_string())?;
        if serde_json::from_slice::<serde_json::Value>(&rules.stdout).ok().and_then(|v|v.as_array().map(|a|a.iter().any(|r|r["priority"].as_u64()==Some(8990)))).unwrap_or(false) {
            return Err("routing rule priority 8990 is already in use".into());
        }
    }
    std::fs::write(ROUTE_OWNER,&cfg.tun.interface_name).map_err(|e|e.to_string())?;
    for family in ["-4", "-6"] {
        for args in [vec![family,"route","add","default","dev",cfg.tun.interface_name.as_str(),"table","100","proto","99"],vec![family,"rule","add","priority","8990","fwmark","1","lookup","100"]] {
            let result = Command::new("ip").args(args).output().map_err(|e|e.to_string())?;
            if !result.status.success() {
                if family == "-6" {
                    continue;
                }
                return Err(format!("policy routing failed: {}",String::from_utf8_lossy(&result.stderr).trim()));
            }
        }
    }
    allow_tun_forwarding(cfg)
}

/// Apply nftables ruleset on Linux/OpenWrt.
pub fn apply_nftables(ruleset: &str) -> Result<(), String> {
    let mut child = Command::new("nft")
        .args(["-f", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn nft failed: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        stdin
            .write_all(ruleset.as_bytes())
            .map_err(|e| format!("write nft stdin failed: {e}"))?;
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("wait nft failed: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "nft apply failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

/// Remove only TungBox's own nftables table and policy routing entries.
pub fn cleanup_nftables_and_routes() {
    remove_auto_guards();
    remove_managed_routes();
    let _ = Command::new("nft").args(["delete", "table", "inet", NFT_TABLE_NAME]).output();
}

#[cfg(test)]
mod regression_tests {
    use super::*;
    #[test]
    fn dns_listener_is_protected_even_without_lan_proxy() {
        let mut cfg = AppConfig::default(); cfg.enabled=true;
        let rules=render_nftables_ruleset(&cfg);
        assert!(rules.contains("iifname != { \"br-lan\", \"lo\" } udp dport 1053 drop"));
        assert!(rules.contains("iifname != { \"br-lan\", \"lo\" } tcp dport 1053 drop"));
    }

    #[test]
    fn fw4_input_rule_allows_tun_interface() {
        let cfg = AppConfig::default();
        let rules = input_allow_rules(&cfg);
        assert!(rules.contains("iifname \"tun_tungbox\" accept comment \"tungbox-input\""));
    }

    #[test]
    fn block_default_policy_does_not_redirect_unlisted_dns() {
        let mut cfg = AppConfig::default();
        cfg.enabled = true;
        cfg.default_device_policy = DevicePolicy::Block;
        let rules = render_nftables_ruleset(&cfg);
        let redirect_lines: Vec<&str> = rules
            .lines()
            .map(str::trim)
            .filter(|l| l.contains("redirect to :1053"))
            .collect();
        assert_eq!(redirect_lines.len(), 2);
        assert!(redirect_lines.iter().all(|l| l.starts_with("ether saddr @managed_macs ")));
        assert!(!rules.contains("\n        udp dport 53 redirect to :1053"));
        assert!(!rules.contains("\n        tcp dport 53 redirect to :1053"));
        let mark_lines: Vec<&str> = rules
            .lines()
            .map(str::trim)
            .filter(|l| l.contains("meta mark set 1"))
            .collect();
        assert_eq!(mark_lines.len(), 1);
        assert!(mark_lines[0].starts_with("ether saddr @managed_macs "));
    }
}

#[cfg(test)]
mod policy_regression_tests {
    use super::*;
    #[test]
    fn mac_only_bypass_escapes_auto_capture_and_block_precedes_dnat() {
        let mut cfg=AppConfig::default();cfg.enabled=true;cfg.transparent_route_mode=TransparentRouteMode::AutoRedirect;
        cfg.devices=vec![crate::config::DeviceRule{mac:"02:00:00:00:00:01".into(),name:String::new(),ipv4:None,ipv6:None,policy:DevicePolicy::Bypass,outbound_group:None}];
        let guards=auto_guard_rules(&cfg);
        assert!(guards.contains("ether saddr { 02:00:00:00:00:01 } meta mark set 0x2024"));
        assert!(guards.contains("prerouting_udp_icmp"));
        let nft=render_nftables_ruleset(&cfg);
        assert!(nft.contains("hook prerouting priority -160"));
        assert!(nft.contains("ether saddr @blocked_macs fib daddr oifname"));
    }
}
