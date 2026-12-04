use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

const RESERVED_TAGS: [&str; 3] = ["direct", "proxy", "auto"];
const QUIC_TYPES: [&str; 4] = ["hysteria", "hysteria2", "tuic", "naive"];
const ALWAYS_TLS_TYPES: [&str; 6] = ["trojan", "hysteria", "hysteria2", "tuic", "anytls", "naive"];
const NETWORK_FIELD_TYPES: [&str; 7] = [
    "shadowsocks",
    "vmess",
    "vless",
    "trojan",
    "socks",
    "hysteria",
    "hysteria2",
];
const MULTIPLEX_TYPES: [&str; 4] = ["shadowsocks", "vmess", "vless", "trojan"];

fn get_str<'a>(obj: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| obj.get(*key).and_then(|v| v.as_str()))
        .filter(|v| !v.is_empty())
}

fn get_u64(obj: &Map<String, Value>, keys: &[&str]) -> Option<u64> {
    keys.iter().find_map(|key| match obj.get(*key)? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    })
}

fn get_bool(obj: &Map<String, Value>, keys: &[&str]) -> Option<bool> {
    keys.iter().find_map(|key| match obj.get(*key)? {
        Value::Bool(b) => Some(*b),
        Value::String(s) if s.eq_ignore_ascii_case("true") => Some(true),
        Value::String(s) if s.eq_ignore_ascii_case("false") => Some(false),
        _ => None,
    })
}

fn string_list(value: &Value) -> Vec<String> {
    match value {
        Value::String(s) if !s.is_empty() => vec![s.clone()],
        Value::Array(items) => items
            .iter()
            .filter_map(|v| v.as_str())
            .filter(|v| !v.is_empty())
            .map(|v| v.to_string())
            .collect(),
        _ => Vec::new(),
    }
}

fn duration_value(value: &Value, plain_unit: &str) -> Option<String> {
    match value {
        Value::Number(n) => n.as_u64().filter(|v| *v > 0).map(|v| format!("{v}{plain_unit}")),
        Value::String(s) => {
            let s = s.trim();
            if s.is_empty() {
                None
            } else if s.bytes().all(|c| c.is_ascii_digit()) {
                s.parse::<u64>().ok().filter(|v| *v > 0).map(|v| format!("{v}{plain_unit}"))
            } else if ["ms", "s", "m", "h"].iter().any(|unit| {
                s.strip_suffix(unit)
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
            }) {
                Some(s.to_string())
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Clash bandwidth values: plain numbers are Mbps; strings may carry a bit-rate unit.
fn parse_mbps(value: &Value) -> Option<u64> {
    let (number, unit) = match value {
        Value::Number(n) => (n.as_u64()?, String::new()),
        Value::String(s) => {
            let s = s.trim();
            let split = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
            if split == 0 {
                return None;
            }
            (s[..split].parse().ok()?, s[split..].trim().to_ascii_lowercase())
        }
        _ => return None,
    };
    let mbps = match unit.as_str() {
        "" | "mbps" | "m" => number,
        "gbps" | "g" => number.checked_mul(1000)?,
        "kbps" | "k" => number.div_ceil(1000),
        _ => return None,
    };
    Some(mbps).filter(|v| *v > 0)
}

fn server_ports(value: &Value) -> Option<Vec<String>> {
    let raw = match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let mut ports = Vec::new();
    for part in raw.split(',') {
        let part = part.trim().replace('-', ":");
        let (start, end) = part.split_once(':').unwrap_or((part.as_str(), part.as_str()));
        let start = start.parse::<u16>().ok().filter(|p| *p > 0)?;
        let end = end.parse::<u16>().ok().filter(|p| *p >= start)?;
        ports.push(format!("{start}:{end}"));
    }
    Some(ports).filter(|p| !p.is_empty())
}

fn escape_plugin_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if matches!(c, '\\' | ';' | '=') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

pub fn convert_clash_proxy(
    obj: &Map<String, Value>,
    name: &str,
    raw_type: &str,
    default_fingerprint: Option<&str>,
) -> Result<(String, Value), String> {
    let server = get_str(obj, &["server"]).ok_or_else(|| "missing server".to_string())?;
    let port = get_u64(obj, &["port"])
        .filter(|port| *port > 0 && *port <= 65535)
        .ok_or_else(|| "invalid port".to_string())?;
    if obj.get("dialer-proxy").is_some_and(|v| v.as_str().is_some_and(|s| !s.is_empty())) {
        return Err("dialer-proxy chains are not supported".to_string());
    }

    let mut out = Map::new();
    out.insert("tag".to_string(), json!(name));
    out.insert("server".to_string(), json!(server));
    out.insert("server_port".to_string(), json!(port));

    let sb_type = match raw_type {
        "ss" | "shadowsocks" => "shadowsocks",
        "socks5" | "socks" => "socks",
        "vmess" | "vless" | "trojan" | "hysteria2" | "hysteria" | "tuic" | "anytls" | "naive"
        | "http" => raw_type,
        other => return Err(format!("unsupported Clash proxy type '{other}'")),
    };
    out.insert("type".to_string(), json!(sb_type));

    let mut has_flow = false;
    match sb_type {
        "shadowsocks" => {
            if let Some(method) = get_str(obj, &["cipher"]) {
                out.insert("method".to_string(), json!(method));
            }
            if let Some(password) = get_str(obj, &["password"]) {
                out.insert("password".to_string(), json!(password));
            }
            apply_ss_plugin(obj, &mut out)?;
            if get_bool(obj, &["udp-over-tcp"]).unwrap_or(false) {
                let mut uot = Map::new();
                uot.insert("enabled".to_string(), json!(true));
                if let Some(version) = get_u64(obj, &["udp-over-tcp-version"]).filter(|v| *v == 1 || *v == 2) {
                    uot.insert("version".to_string(), json!(version));
                }
                out.insert("udp_over_tcp".to_string(), Value::Object(uot));
            }
        }
        "vmess" => {
            insert_str(&mut out, "uuid", obj, &["uuid"]);
            insert_str(&mut out, "security", obj, &["cipher"]);
            if let Some(alter_id) = get_u64(obj, &["alterId", "alter-id"]) {
                out.insert("alter_id".to_string(), json!(alter_id));
            }
            if get_bool(obj, &["global-padding"]).unwrap_or(false) {
                out.insert("global_padding".to_string(), json!(true));
            }
            if get_bool(obj, &["authenticated-length"]).unwrap_or(false) {
                out.insert("authenticated_length".to_string(), json!(true));
            }
            apply_packet_encoding(obj, &mut out);
        }
        "vless" => {
            insert_str(&mut out, "uuid", obj, &["uuid"]);
            if let Some(flow) = get_str(obj, &["flow"]) {
                has_flow = true;
                out.insert("flow".to_string(), json!(flow));
            }
            if get_str(obj, &["encryption"]).is_some_and(|v| v != "none") {
                return Err("VLESS encryption is not supported".to_string());
            }
            apply_packet_encoding(obj, &mut out);
        }
        "trojan" => insert_str(&mut out, "password", obj, &["password"]),
        "hysteria2" => {
            insert_str(&mut out, "password", obj, &["password"]);
            apply_hysteria_bandwidth(obj, &mut out);
            if let Some(obfs) = get_str(obj, &["obfs"]) {
                if !obfs.eq_ignore_ascii_case("salamander") {
                    return Err(format!("unsupported hysteria2 obfs '{obfs}'"));
                }
                let mut value = Map::new();
                value.insert("type".to_string(), json!("salamander"));
                if let Some(password) = get_str(obj, &["obfs-password"]) {
                    value.insert("password".to_string(), json!(password));
                }
                out.insert("obfs".to_string(), Value::Object(value));
            }
            apply_hysteria_ports(obj, &mut out);
        }
        "hysteria" => {
            insert_str(&mut out, "auth_str", obj, &["auth-str", "auth_str"]);
            insert_str(&mut out, "auth", obj, &["auth"]);
            if get_str(obj, &["protocol"]).is_some_and(|v| !v.eq_ignore_ascii_case("udp")) {
                return Err("hysteria protocol other than udp is not supported".to_string());
            }
            apply_hysteria_bandwidth(obj, &mut out);
            insert_str(&mut out, "obfs", obj, &["obfs"]);
            apply_hysteria_ports(obj, &mut out);
        }
        "tuic" => {
            if obj.get("token").is_some() {
                return Err("TUIC v4 is not supported".to_string());
            }
            insert_str(&mut out, "uuid", obj, &["uuid"]);
            insert_str(&mut out, "password", obj, &["password"]);
            insert_str(&mut out, "congestion_control", obj, &["congestion-controller", "congestion_controller"]);
            if get_bool(obj, &["udp-over-stream"]).unwrap_or(false) {
                out.insert("udp_over_stream".to_string(), json!(true));
            } else {
                insert_str(&mut out, "udp_relay_mode", obj, &["udp-relay-mode"]);
            }
            if get_bool(obj, &["reduce-rtt"]).unwrap_or(false) {
                out.insert("zero_rtt_handshake".to_string(), json!(true));
            }
            if let Some(heartbeat) = obj.get("heartbeat-interval").and_then(|v| duration_value(v, "ms")) {
                out.insert("heartbeat".to_string(), json!(heartbeat));
            }
        }
        "anytls" => {
            insert_str(&mut out, "password", obj, &["password"]);
            if let Some(value) = obj.get("idle-session-check-interval").and_then(|v| duration_value(v, "s")) {
                out.insert("idle_session_check_interval".to_string(), json!(value));
            }
            if let Some(value) = obj.get("idle-session-timeout").and_then(|v| duration_value(v, "s")) {
                out.insert("idle_session_timeout".to_string(), json!(value));
            }
            if let Some(value) = get_u64(obj, &["min-idle-session"]).filter(|v| *v > 0) {
                out.insert("min_idle_session".to_string(), json!(value));
            }
        }
        "naive" | "http" | "socks" => {
            insert_str(&mut out, "username", obj, &["username"]);
            insert_str(&mut out, "password", obj, &["password"]);
        }
        _ => {}
    }

    if sb_type != "socks" {
        apply_clash_tls(obj, sb_type, server, default_fingerprint, &mut out)?;
    }
    if matches!(sb_type, "vmess" | "vless" | "trojan") {
        apply_clash_transport(obj, &mut out)?;
    }
    apply_dial_and_multiplex(obj, sb_type, has_flow, &mut out);
    Ok((sb_type.to_string(), Value::Object(out)))
}

fn insert_str(out: &mut Map<String, Value>, key: &str, src: &Map<String, Value>, keys: &[&str]) {
    if let Some(value) = get_str(src, keys) {
        out.insert(key.to_string(), json!(value));
    }
}

fn apply_packet_encoding(src: &Map<String, Value>, out: &mut Map<String, Value>) {
    let encoding = match get_str(src, &["packet-encoding"]) {
        Some("xudp") => Some("xudp"),
        Some("packetaddr") => Some("packetaddr"),
        _ if get_bool(src, &["xudp"]).unwrap_or(false) => Some("xudp"),
        _ if get_bool(src, &["packet-addr"]).unwrap_or(false) => Some("packetaddr"),
        _ => None,
    };
    if let Some(encoding) = encoding {
        out.insert("packet_encoding".to_string(), json!(encoding));
    }
}

fn apply_hysteria_bandwidth(src: &Map<String, Value>, out: &mut Map<String, Value>) {
    if let Some(up) = src.get("up").and_then(parse_mbps) {
        out.insert("up_mbps".to_string(), json!(up));
    }
    if let Some(down) = src.get("down").and_then(parse_mbps) {
        out.insert("down_mbps".to_string(), json!(down));
    }
}

fn apply_hysteria_ports(src: &Map<String, Value>, out: &mut Map<String, Value>) {
    if let Some(ports) = ["ports", "mport"].iter().find_map(|key| src.get(*key)).and_then(server_ports) {
        out.insert("server_ports".to_string(), json!(ports));
        if let Some(interval) = src.get("hop-interval").and_then(|v| duration_value(v, "s")) {
            out.insert("hop_interval".to_string(), json!(interval));
        }
    }
}

fn apply_ss_plugin(src: &Map<String, Value>, out: &mut Map<String, Value>) -> Result<(), String> {
    let Some(plugin) = get_str(src, &["plugin"]) else {
        return Ok(());
    };
    let opts = src.get("plugin-opts").and_then(|v| v.as_object());
    let opt_str = |key: &str| opts.and_then(|o| get_str(o, &[key]));
    let opt_bool = |key: &str| opts.and_then(|o| get_bool(o, &[key])).unwrap_or(false);
    match plugin {
        "obfs" | "obfs-local" | "simple-obfs" => {
            let mut parts = Vec::new();
            if let Some(mode) = opt_str("mode") {
                parts.push(format!("obfs={}", escape_plugin_value(mode)));
            }
            if let Some(host) = opt_str("host") {
                parts.push(format!("obfs-host={}", escape_plugin_value(host)));
            }
            out.insert("plugin".to_string(), json!("obfs-local"));
            out.insert("plugin_opts".to_string(), json!(parts.join(";")));
        }
        "v2ray-plugin" => {
            let mut parts = vec![format!("mode={}", escape_plugin_value(opt_str("mode").unwrap_or("websocket")))];
            if opt_bool("tls") {
                parts.push("tls".to_string());
            }
            if let Some(host) = opt_str("host") {
                parts.push(format!("host={}", escape_plugin_value(host)));
            }
            if let Some(path) = opt_str("path") {
                parts.push(format!("path={}", escape_plugin_value(path)));
            }
            out.insert("plugin".to_string(), json!("v2ray-plugin"));
            out.insert("plugin_opts".to_string(), json!(parts.join(";")));
        }
        other => return Err(format!("unsupported Shadowsocks plugin '{other}'")),
    }
    Ok(())
}

fn apply_clash_tls(
    src: &Map<String, Value>,
    sb_type: &str,
    server: &str,
    default_fingerprint: Option<&str>,
    out: &mut Map<String, Value>,
) -> Result<(), String> {
    if sb_type == "shadowsocks" {
        return Ok(());
    }
    let reality = src.get("reality-opts").and_then(|v| v.as_object());
    let network = get_str(src, &["network"]).unwrap_or("tcp");
    let tls_enabled = get_bool(src, &["tls"]).unwrap_or(false)
        || ALWAYS_TLS_TYPES.contains(&sb_type)
        || reality.is_some()
        || (matches!(sb_type, "vmess" | "vless") && network == "h2");
    if !tls_enabled {
        return Ok(());
    }
    if src
        .get("ech-opts")
        .and_then(|v| v.as_object())
        .is_some_and(|ech| get_bool(ech, &["enable"]).unwrap_or(false))
    {
        return Err("ECH is not supported yet".to_string());
    }
    let insecure = get_bool(src, &["skip-cert-verify"]);
    if get_str(src, &["fingerprint"]).is_some() && insecure == Some(true) {
        return Err("certificate fingerprint pinning is not supported".to_string());
    }

    let mut tls = Map::new();
    tls.insert("enabled".to_string(), json!(true));
    let sni = get_str(src, &["servername", "sni"]);
    if let Some(sni) = sni {
        tls.insert("server_name".to_string(), json!(sni));
    } else if reality.is_some() {
        tls.insert("server_name".to_string(), json!(server));
    }
    if let Some(insecure) = insecure {
        tls.insert("insecure".to_string(), json!(insecure));
    }
    if let Some(alpn) = src.get("alpn").map(string_list).filter(|v| !v.is_empty()) {
        tls.insert("alpn".to_string(), json!(alpn));
    }
    if sb_type == "tuic" && get_bool(src, &["disable-sni"]).unwrap_or(false) {
        tls.insert("disable_sni".to_string(), json!(true));
    }
    let fingerprint = get_str(src, &["client-fingerprint"])
        .or(default_fingerprint)
        .or(reality.map(|_| "chrome"))
        .filter(|_| !QUIC_TYPES.contains(&sb_type));
    if let Some(fingerprint) = fingerprint {
        tls.insert("utls".to_string(), json!({ "enabled": true, "fingerprint": fingerprint }));
    }
    if let Some(reality) = reality {
        let mut value = Map::new();
        value.insert("enabled".to_string(), json!(true));
        insert_str(&mut value, "public_key", reality, &["public-key"]);
        insert_str(&mut value, "short_id", reality, &["short-id"]);
        tls.insert("reality".to_string(), Value::Object(value));
    }
    out.insert("tls".to_string(), Value::Object(tls));
    Ok(())
}

fn apply_clash_transport(src: &Map<String, Value>, out: &mut Map<String, Value>) -> Result<(), String> {
    let network = get_str(src, &["network"]).unwrap_or("tcp");
    let opts_of = |keys: &[&str]| keys.iter().find_map(|key| src.get(*key)?.as_object());
    let mut transport = Map::new();
    match network {
        "tcp" => return Ok(()),
        "ws" => {
            let opts = opts_of(&["ws-opts", "ws-opt"]);
            let upgrade = opts.is_some_and(|o| get_bool(o, &["v2ray-http-upgrade"]).unwrap_or(false));
            transport.insert("type".to_string(), json!(if upgrade { "httpupgrade" } else { "ws" }));
            if let Some(opts) = opts {
                insert_str(&mut transport, "path", opts, &["path"]);
                if let Some(headers) = opts.get("headers").filter(|v| v.is_object()) {
                    transport.insert("headers".to_string(), headers.clone());
                }
                if !upgrade {
                    if let Some(size) = get_u64(opts, &["max-early-data"]).filter(|v| *v > 0) {
                        transport.insert("max_early_data".to_string(), json!(size));
                        insert_str(&mut transport, "early_data_header_name", opts, &["early-data-header-name"]);
                    }
                }
            }
        }
        "grpc" => {
            transport.insert("type".to_string(), json!("grpc"));
            if let Some(opts) = opts_of(&["grpc-opts", "grpc-opt"]) {
                insert_str(&mut transport, "service_name", opts, &["grpc-service-name"]);
            }
        }
        "httpupgrade" => {
            transport.insert("type".to_string(), json!("httpupgrade"));
            if let Some(opts) = opts_of(&["httpupgrade-opts", "http-upgrade-opts", "ws-opts"]) {
                insert_str(&mut transport, "path", opts, &["path"]);
                if let Some(headers) = opts.get("headers").filter(|v| v.is_object()) {
                    transport.insert("headers".to_string(), headers.clone());
                }
            }
        }
        "h2" => {
            transport.insert("type".to_string(), json!("http"));
            if let Some(opts) = opts_of(&["h2-opts", "h2-opt"]) {
                if let Some(host) = opts.get("host").map(string_list).filter(|v| !v.is_empty()) {
                    transport.insert("host".to_string(), json!(host));
                }
                insert_str(&mut transport, "path", opts, &["path"]);
            }
        }
        "http" => {
            transport.insert("type".to_string(), json!("http"));
            if let Some(opts) = opts_of(&["http-opts", "http-opt"]) {
                insert_str(&mut transport, "method", opts, &["method"]);
                if let Some(path) = opts.get("path").map(string_list).and_then(|v| v.into_iter().next()) {
                    transport.insert("path".to_string(), json!(path));
                }
                if let Some(headers) = opts.get("headers").and_then(|v| v.as_object()) {
                    let mut rest = Map::new();
                    for (key, value) in headers {
                        if key.eq_ignore_ascii_case("host") {
                            transport.insert("host".to_string(), json!(string_list(value)));
                        } else {
                            rest.insert(key.clone(), value.clone());
                        }
                    }
                    if !rest.is_empty() {
                        transport.insert("headers".to_string(), Value::Object(rest));
                    }
                }
            }
        }
        other => return Err(format!("unsupported transport '{other}'")),
    }
    out.insert("transport".to_string(), Value::Object(transport));
    Ok(())
}

fn apply_dial_and_multiplex(
    src: &Map<String, Value>,
    sb_type: &str,
    has_flow: bool,
    out: &mut Map<String, Value>,
) {
    if get_bool(src, &["tfo"]).unwrap_or(false) {
        out.insert("tcp_fast_open".to_string(), json!(true));
    }
    if get_bool(src, &["mptcp"]).unwrap_or(false) {
        out.insert("tcp_multi_path".to_string(), json!(true));
    }
    if get_bool(src, &["udp"]) == Some(false) && NETWORK_FIELD_TYPES.contains(&sb_type) {
        out.insert("network".to_string(), json!("tcp"));
    }
    if !MULTIPLEX_TYPES.contains(&sb_type) || has_flow {
        return;
    }
    let Some(smux) = src.get("smux").and_then(|v| v.as_object()) else {
        return;
    };
    if !get_bool(smux, &["enabled"]).unwrap_or(false) {
        return;
    }
    let protocol = get_str(smux, &["protocol"]).unwrap_or("h2mux");
    if !matches!(protocol, "smux" | "yamux" | "h2mux") {
        return;
    }
    let mut mux = Map::new();
    mux.insert("enabled".to_string(), json!(true));
    mux.insert("protocol".to_string(), json!(protocol));
    let max_connections = get_u64(smux, &["max-connections"]).filter(|v| *v > 0);
    let min_streams = get_u64(smux, &["min-streams"]).filter(|v| *v > 0);
    let max_streams = get_u64(smux, &["max-streams"]).filter(|v| *v > 0);
    if let Some(value) = max_connections {
        mux.insert("max_connections".to_string(), json!(value));
    }
    if let Some(value) = min_streams {
        mux.insert("min_streams".to_string(), json!(value));
    }
    if let Some(value) = max_streams.filter(|_| max_connections.is_none() && min_streams.is_none()) {
        mux.insert("max_streams".to_string(), json!(value));
    }
    if get_bool(smux, &["padding"]).unwrap_or(false) {
        mux.insert("padding".to_string(), json!(true));
    }
    out.insert("multiplex".to_string(), Value::Object(mux));
}

/// Remove or reject fields in an externally supplied sing-box outbound that would let a
/// subscription steer routing, read device files, or break the generated configuration.
pub fn sanitize_singbox_outbound(outbound: &mut Value) -> Result<(), String> {
    let Some(obj) = outbound.as_object_mut() else {
        return Err("outbound is not an object".to_string());
    };
    if obj.get("detour").is_some_and(|v| v.as_str().is_some_and(|s| !s.is_empty())) {
        return Err("detour chains are not supported".to_string());
    }
    if contains_path_field(&Value::Object(obj.clone())) {
        return Err("local file path fields are not allowed in subscriptions".to_string());
    }
    for key in [
        "detour",
        "bind_interface",
        "inet4_bind_address",
        "inet6_bind_address",
        "routing_mark",
        "netns",
        "domain_resolver",
        "domain_strategy",
    ] {
        obj.remove(key);
    }
    Ok(())
}

fn contains_path_field(value: &Value) -> bool {
    match value {
        Value::Object(map) => map
            .iter()
            .any(|(key, value)| key.ends_with("_path") || contains_path_field(value)),
        Value::Array(items) => items.iter().any(contains_path_field),
        _ => false,
    }
}

/// Give every outbound a non-empty tag that is unique and does not shadow TungBox's own groups.
pub fn ensure_unique_tags(outbounds: &mut [Value]) {
    let mut used: BTreeSet<String> = RESERVED_TAGS.iter().map(|tag| tag.to_string()).collect();
    for outbound in outbounds {
        let Some(obj) = outbound.as_object_mut() else {
            continue;
        };
        let base = obj
            .get("tag")
            .and_then(|v| v.as_str())
            .filter(|tag| !tag.is_empty())
            .unwrap_or("node")
            .to_string();
        let mut tag = base.clone();
        let mut suffix = 2;
        while used.contains(&tag) {
            tag = format!("{base} {suffix}");
            suffix += 1;
        }
        used.insert(tag.clone());
        obj.insert("tag".to_string(), json!(tag));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subscription::preview_import;

    const FIXTURE: &str = r#"
global-client-fingerprint: firefox
proxies:
  - {name: ws-cdn, type: vless, server: a.example, port: "443", uuid: b831381d-6324-4d53-ad4f-8cda48b30811, tls: true, servername: cdn.example, alpn: [h2, http/1.1], network: ws, ws-opts: {path: /ws, headers: {Host: cdn.example}, max-early-data: 2048, early-data-header-name: Sec-WebSocket-Protocol}, packet-encoding: xudp, tfo: true, smux: {enabled: true, protocol: smux, max-connections: 4, min-streams: 4, padding: true}}
  - {name: reality, type: vless, server: b.example, port: 443, uuid: b831381d-6324-4d53-ad4f-8cda48b30811, flow: xtls-rprx-vision, tls: true, reality-opts: {public-key: jNXHt1yRo0vDuchQlIP6Z0ZvjT3KtzVI-T4E7RoLJS0, short-id: abcd}, smux: {enabled: true}}
  - {name: vmess-h2, type: vmess, server: c.example, port: 443, uuid: b831381d-6324-4d53-ad4f-8cda48b30811, alterId: "0", cipher: auto, network: h2, h2-opts: {host: [h.example], path: /h2}, global-padding: true, authenticated-length: true, xudp: true, udp: false}
  - {name: trojan-grpc, type: trojan, server: d.example, port: 443, password: p, sni: t.example, client-fingerprint: safari, network: grpc, grpc-opts: {grpc-service-name: svc}}
  - {name: trojan-http, type: trojan, server: d.example, port: 443, password: p, network: http, http-opts: {method: GET, path: [/a, /b], headers: {Host: [x.example], X-Test: [y]}}}
  - {name: hy2, type: hysteria2, server: e.example, port: 443, password: p, up: 50 Mbps, down: "200", obfs: salamander, obfs-password: o, ports: 20000-30000, hop-interval: 30, alpn: [h3], client-fingerprint: chrome}
  - {name: tuic, type: tuic, server: f.example, port: 443, uuid: b831381d-6324-4d53-ad4f-8cda48b30811, password: p, congestion-controller: bbr, udp-relay-mode: native, reduce-rtt: true, heartbeat-interval: 10000, disable-sni: true, alpn: [h3]}
  - {name: tuic-uos, type: tuic, server: f.example, port: 443, uuid: b831381d-6324-4d53-ad4f-8cda48b30811, password: p, udp-relay-mode: native, udp-over-stream: true}
  - {name: anytls, type: anytls, server: g.example, port: 443, password: p, idle-session-check-interval: 30, idle-session-timeout: 30, min-idle-session: 2}
  - {name: ss-obfs, type: ss, server: h.example, port: 8388, cipher: aes-128-gcm, password: p, plugin: obfs, plugin-opts: {mode: http, host: o.example}, udp-over-tcp: true, udp-over-tcp-version: 2}
  - {name: ss-v2ray, type: ss, server: h.example, port: 8388, cipher: aes-128-gcm, password: p, plugin: v2ray-plugin, plugin-opts: {mode: websocket, tls: true, host: v.example, path: /v}, tls: true}
  - {name: ss-shadow-tls, type: ss, server: h.example, port: 8388, cipher: aes-128-gcm, password: p, plugin: shadow-tls}
  - {name: xhttp, type: vless, server: i.example, port: 443, uuid: b831381d-6324-4d53-ad4f-8cda48b30811, tls: true, network: xhttp}
  - {name: pinned, type: trojan, server: j.example, port: 443, password: p, skip-cert-verify: true, fingerprint: AA:BB}
  - {name: ech, type: trojan, server: j.example, port: 443, password: p, ech-opts: {enable: true, config: abc}}
  - {name: chained, type: trojan, server: j.example, port: 443, password: p, dialer-proxy: other}
  - {name: http-tls, type: http, server: k.example, port: 443, username: u, password: p, tls: true}
  - {name: direct, type: socks5, server: l.example, port: 1080, udp: false}
  - {name: direct, type: socks5, server: l.example, port: 1081}
"#;

    #[test]
    fn converts_clash_fields_and_reports_unsupported_nodes() {
        let preview = preview_import(FIXTURE).unwrap();
        let by_tag = |tag: &str| {
            preview
                .outbounds
                .iter()
                .find(|o| o["tag"] == tag)
                .unwrap_or_else(|| panic!("missing {tag}"))
        };

        let ws = by_tag("ws-cdn");
        assert_eq!(ws["server_port"], 443);
        assert_eq!(ws["tls"]["alpn"], json!(["h2", "http/1.1"]));
        assert_eq!(ws["tls"]["utls"]["fingerprint"], "firefox");
        assert_eq!(ws["transport"]["max_early_data"], 2048);
        assert_eq!(ws["transport"]["early_data_header_name"], "Sec-WebSocket-Protocol");
        assert_eq!(ws["packet_encoding"], "xudp");
        assert_eq!(ws["tcp_fast_open"], true);
        assert_eq!(ws["multiplex"]["protocol"], "smux");
        assert_eq!(ws["multiplex"]["padding"], true);

        let reality = by_tag("reality");
        assert_eq!(reality["tls"]["server_name"], "b.example");
        assert_eq!(reality["tls"]["utls"]["fingerprint"], "firefox");
        assert!(reality.get("multiplex").is_none());

        let vmess = by_tag("vmess-h2");
        assert_eq!(vmess["transport"], json!({"type": "http", "host": ["h.example"], "path": "/h2"}));
        assert_eq!(vmess["tls"]["enabled"], true);
        assert_eq!(vmess["alter_id"], 0);
        assert_eq!(vmess["global_padding"], true);
        assert_eq!(vmess["packet_encoding"], "xudp");
        assert_eq!(vmess["network"], "tcp");

        assert_eq!(by_tag("trojan-grpc")["tls"]["utls"]["fingerprint"], "safari");
        assert_eq!(by_tag("trojan-grpc")["transport"]["service_name"], "svc");
        let http = by_tag("trojan-http");
        assert_eq!(http["transport"]["path"], "/a");
        assert_eq!(http["transport"]["host"], json!(["x.example"]));
        assert_eq!(http["transport"]["headers"], json!({"X-Test": ["y"]}));

        let hy2 = by_tag("hy2");
        assert_eq!(hy2["up_mbps"], 50);
        assert_eq!(hy2["down_mbps"], 200);
        assert_eq!(hy2["obfs"], json!({"type": "salamander", "password": "o"}));
        assert_eq!(hy2["server_ports"], json!(["20000:30000"]));
        assert_eq!(hy2["hop_interval"], "30s");
        assert!(hy2["tls"].get("utls").is_none());

        let tuic = by_tag("tuic");
        assert_eq!(tuic["congestion_control"], "bbr");
        assert_eq!(tuic["udp_relay_mode"], "native");
        assert_eq!(tuic["zero_rtt_handshake"], true);
        assert_eq!(tuic["heartbeat"], "10000ms");
        assert_eq!(tuic["tls"]["disable_sni"], true);
        let uos = by_tag("tuic-uos");
        assert_eq!(uos["udp_over_stream"], true);
        assert!(uos.get("udp_relay_mode").is_none());

        assert_eq!(by_tag("anytls")["idle_session_timeout"], "30s");
        assert_eq!(by_tag("anytls")["min_idle_session"], 2);

        let obfs = by_tag("ss-obfs");
        assert_eq!(obfs["plugin"], "obfs-local");
        assert_eq!(obfs["plugin_opts"], "obfs=http;obfs-host=o.example");
        assert_eq!(obfs["udp_over_tcp"], json!({"enabled": true, "version": 2}));
        assert_eq!(by_tag("ss-v2ray")["plugin_opts"], "mode=websocket;tls;host=v.example;path=/v");
        assert!(by_tag("ss-v2ray").get("tls").is_none());
        assert_eq!(by_tag("http-tls")["tls"]["enabled"], true);

        let skipped: std::collections::BTreeMap<_, _> =
            preview.skipped.iter().map(|s| (s.name.as_str(), s.reason.as_str())).collect();
        for name in ["ss-shadow-tls", "xhttp", "pinned", "ech", "chained"] {
            assert!(skipped.contains_key(name), "{name} should be skipped");
        }
        assert_eq!(preview.node_count, preview.outbounds.len());
    }

    #[test]
    fn renames_reserved_and_duplicate_tags() {
        let preview = preview_import(FIXTURE).unwrap();
        let tags: Vec<&str> = preview.outbounds.iter().filter_map(|o| o["tag"].as_str()).collect();
        assert!(tags.contains(&"direct 2"));
        assert!(tags.contains(&"direct 3"));
        let unique: BTreeSet<_> = tags.iter().collect();
        assert_eq!(unique.len(), tags.len());
        assert!(!tags.contains(&"direct"));
    }

    #[test]
    fn sanitizes_singbox_json_outbounds() {
        let raw = r#"{"outbounds":[
            {"type":"trojan","tag":"ok","server":"a.example","server_port":443,"password":"p","bind_interface":"eth0","routing_mark":7,"domain_resolver":"x","tls":{"enabled":true}},
            {"type":"trojan","tag":"chain","server":"a.example","server_port":443,"password":"p","detour":"ok"},
            {"type":"trojan","tag":"file","server":"a.example","server_port":443,"password":"p","tls":{"enabled":true,"certificate_path":"/etc/passwd"}},
            {"type":"trojan","tag":"proxy","server":"b.example","server_port":443,"password":"p","transport":{"type":"ws","path":"/ws"}},
            {"type":"wireguard","tag":"wg"}
        ]}"#;
        let preview = preview_import(raw).unwrap();
        assert_eq!(preview.node_count, 2);
        let first = &preview.outbounds[0];
        assert!(first.get("bind_interface").is_none());
        assert!(first.get("routing_mark").is_none());
        assert!(first.get("domain_resolver").is_none());
        assert_eq!(preview.outbounds[1]["tag"], "proxy 2");
        assert_eq!(preview.outbounds[1]["transport"]["path"], "/ws");
        let names: Vec<&str> = preview.skipped.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["chain", "file", "wg"]);
    }

    #[test]
    fn parses_bandwidth_and_port_ranges() {
        assert_eq!(parse_mbps(&json!("1 Gbps")), Some(1000));
        assert_eq!(parse_mbps(&json!("500kbps")), Some(1));
        assert_eq!(parse_mbps(&json!("fast")), None);
        assert_eq!(server_ports(&json!("443,5000-6000")), Some(vec!["443:443".to_string(), "5000:6000".to_string()]));
        assert_eq!(server_ports(&json!("6000-5000")), None);
    }
}
