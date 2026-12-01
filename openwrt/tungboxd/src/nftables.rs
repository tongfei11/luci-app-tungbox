use crate::config::{AppConfig, DevicePolicy, TransparentRouteMode};
use std::process::Command;

pub const NFT_TABLE_NAME: &str = "tungbox";
pub const FWMARK_PROXY: u32 = 0x1;
pub const ROUTE_TABLE_ID: u32 = 100;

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

    // 1. Device Block chain (drop WAN forwarding directly in netfilter, zero sing-box CPU)
    out.push_str("    chain forward_guard {\n");
    out.push_str("        type filter hook forward priority -10; policy accept;\n");
    out.push_str(&format!(
        "        iifname \"{}\" oifname != \"{}\" ether saddr @blocked_macs drop\n",
        cfg.lan_proxy.interface, cfg.lan_proxy.interface
    ));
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
    if cfg.default_device_policy == DevicePolicy::Bypass {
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

        if cfg.default_device_policy == DevicePolicy::Bypass {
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
    let _ = Command::new("nft")
        .args(["delete", "table", "inet", NFT_TABLE_NAME])
        .output();
    let _ = Command::new("ip")
        .args([
            "rule",
            "del",
            "fwmark",
            &FWMARK_PROXY.to_string(),
            "lookup",
            &ROUTE_TABLE_ID.to_string(),
        ])
        .output();
    let _ = Command::new("ip")
        .args([
            "-6",
            "rule",
            "del",
            "fwmark",
            &FWMARK_PROXY.to_string(),
            "lookup",
            &ROUTE_TABLE_ID.to_string(),
        ])
        .output();
}
