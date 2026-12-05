use std::net::Ipv4Addr;
use std::process::Command;

/// Return the primary global IPv4 address assigned to a network interface.
pub fn interface_ipv4(interface: &str) -> Result<Ipv4Addr, String> {
    let output = Command::new("ip")
        .args(["-o", "-4", "addr", "show", "dev", interface, "scope", "global"])
        .output()
        .map_err(|e| format!("cannot inspect LAN interface '{interface}': {e}"))?;

    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if detail.is_empty() {
            format!("cannot inspect LAN interface '{interface}'")
        } else {
            format!("cannot inspect LAN interface '{interface}': {detail}")
        });
    }

    let mut addresses = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        let Some(index) = fields.iter().position(|field| *field == "inet") else {
            continue;
        };
        let Some(address) = fields.get(index + 1).and_then(|value| value.split('/').next()) else {
            continue;
        };
        let Ok(address) = address.parse::<Ipv4Addr>() else {
            continue;
        };
        if !address.is_unspecified()
            && !address.is_loopback()
            && !address.is_link_local()
            && !address.is_multicast()
        {
            addresses.push((address, fields.contains(&"secondary")));
        }
    }

    addresses
        .iter()
        .find(|(_, secondary)| !secondary)
        .or_else(|| addresses.first())
        .map(|(address, _)| *address)
        .ok_or_else(|| format!("LAN interface '{interface}' has no usable IPv4 address"))
}
