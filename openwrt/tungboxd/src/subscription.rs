use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionMeta {
    pub id: String,
    pub name: String,
    pub source_type: String, // url | file | text
    #[serde(default)]
    pub source_url: Option<String>,
    pub node_count: usize,
    pub updated_at: u64,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub selected_outbounds: BTreeMap<String, String>,
}

impl SubscriptionMeta {
    /// Redact query tokens / credentials in subscription URL for read views and logs.
    pub fn redacted(&self) -> Self {
        let mut copy = self.clone();
        copy.source_url = copy.source_url.as_deref().map(redact_url);
        copy
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPreview {
    pub format: String,
    pub node_count: usize,
    pub protocols: BTreeMap<String, usize>,
    pub skipped: Vec<SkippedEntry>,
    pub outbounds: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkippedEntry {
    pub name: String,
    pub reason: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefreshResult {
    pub subscription_id: String,
    pub node_count: usize,
    pub fallback_notices: Vec<String>,
    pub used_proxy: bool,
}

pub fn redact_url(url: &str) -> String {
    if let Some((base, _query)) = url.split_once('?') {
        format!("{base}?***")
    } else {
        url.to_string()
    }
}

/// Parse sing-box JSON, Clash YAML, or plain/Base64 URI lists into sing-box outbounds.
/// Security boundary: only extracts supported proxy outbound definitions; never imports
/// listen addresses, file paths, or Clash API settings from untrusted subscriptions.
pub fn preview_import(raw: &str) -> Result<ImportPreview, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("subscription content is empty".to_string());
    }

    // 1. Direct sing-box JSON
    if trimmed.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            return extract_singbox_outbounds(&val, "sing-box-json");
        }
    }

    // 2. Base64-encoded sing-box JSON, Clash YAML, or URI list
    if let Some(decoded) = try_decode_base64(trimmed) {
        let dt = decoded.trim();
        if dt.starts_with('{') {
            if let Ok(val) = serde_json::from_str::<Value>(dt) {
                return extract_singbox_outbounds(&val, "base64-json");
            }
        }
        if let Ok(yaml_val) = serde_yaml::from_str::<Value>(dt) {
            if yaml_val.get("proxies").is_some() {
                return convert_clash_yaml(&yaml_val, "base64-clash-yaml");
            }
        }
        if dt.lines().any(|line| line.contains("://")) {
            return convert_uri_list(dt, "base64-uri-list");
        }
    }

    // 3. Clash YAML
    if let Ok(yaml_val) = serde_yaml::from_str::<Value>(trimmed) {
        if yaml_val.get("proxies").is_some() {
            return convert_clash_yaml(&yaml_val, "clash-yaml");
        }
    }

    if trimmed.lines().any(|line| line.contains("://")) {
        return convert_uri_list(trimmed, "uri-list");
    }

    Err("unsupported subscription format (expected sing-box JSON, Clash YAML, or plain/Base64 URI list)"
        .to_string())
}

fn decode_uri_component(input: &str) -> Result<String, String> {
    let mut bytes = Vec::with_capacity(input.len());
    let mut remaining = input.as_bytes().iter().copied();
    while let Some(byte) = remaining.next() {
        if byte == b'%' {
            let high = remaining.next().and_then(|v| (v as char).to_digit(16));
            let low = remaining.next().and_then(|v| (v as char).to_digit(16));
            match (high, low) {
                (Some(high), Some(low)) => bytes.push((high * 16 + low) as u8),
                _ => return Err("invalid URI percent encoding".to_string()),
            }
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).map_err(|_| "invalid URI UTF-8".to_string())
}

fn convert_uri_list(raw: &str, format: &str) -> Result<ImportPreview, String> {
    let mut outbounds = Vec::new();
    let mut skipped = Vec::new();
    for (index, line) in raw.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let name = format!("URI entry {}", index + 1);
        match parse_anytls_uri(line, &name) {
            Ok(outbound) => outbounds.push(outbound),
            Err(reason) => skipped.push(SkippedEntry { name, reason }),
        }
    }
    if outbounds.is_empty() {
        return Err("no supported proxy nodes found in URI subscription".to_string());
    }
    Ok(ImportPreview {
        format: format.to_string(),
        node_count: outbounds.len(),
        protocols: BTreeMap::from([("anytls".to_string(), outbounds.len())]),
        skipped,
        outbounds,
    })
}

fn parse_anytls_uri(raw: &str, default_name: &str) -> Result<Value, String> {
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| "invalid proxy URI".to_string())?;
    if !scheme.eq_ignore_ascii_case("anytls") {
        return Err("unsupported proxy URI scheme".to_string());
    }
    let (rest, fragment) = rest.split_once('#').unwrap_or((rest, ""));
    let name = decode_uri_component(fragment)?;
    let (authority, query) = rest.split_once('?').unwrap_or((rest, ""));
    // Accept the conventional empty path, but no arbitrary path or userinfo delimiter.
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    let (password, address) = authority
        .split_once('@')
        .ok_or_else(|| "missing URI password".to_string())?;
    let password = decode_uri_component(password)?;
    if password.is_empty() {
        return Err("empty URI password".to_string());
    }
    let (server, port) = if let Some(ipv6) = address.strip_prefix('[') {
        let (server, tail) = ipv6
            .split_once(']')
            .ok_or_else(|| "invalid IPv6 address".to_string())?;
        server
            .parse::<std::net::Ipv6Addr>()
            .map_err(|_| "invalid IPv6 address".to_string())?;
        (server, tail.strip_prefix(':').unwrap_or(""))
    } else {
        let (server, port) = address
            .split_once(':')
            .ok_or_else(|| "missing URI port".to_string())?;
        if server.is_empty()
            || server.chars().any(|c| c.is_whitespace() || c.is_control() || "/@[]%\\".contains(c))
        {
            return Err("invalid URI server".to_string());
        }
        (server, port)
    };
    let port = if !port.is_empty() && port.bytes().all(|c| c.is_ascii_digit()) {
        port.parse::<u16>().ok().filter(|port| *port > 0)
    } else {
        None
    }
    .ok_or_else(|| "invalid URI port".to_string())?;

    let mut tls = Map::new();
    tls.insert("enabled".to_string(), json!(true));
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = decode_uri_component(key)?;
        let value = decode_uri_component(value)?;
        match key.as_str() {
            "sni" if !value.is_empty() => {
                tls.insert("server_name".to_string(), json!(value));
            }
            "insecure" | "allowInsecure" => {
                let insecure = match value.to_ascii_lowercase().as_str() {
                    "1" | "true" => true,
                    "0" | "false" => false,
                    _ => return Err("invalid URI insecure flag".to_string()),
                };
                tls.insert("insecure".to_string(), json!(insecure));
            }
            "fp" if !value.is_empty() => {
                tls.insert("utls".to_string(), json!({"enabled":true,"fingerprint":value}));
            }
            "alpn" if !value.is_empty() => {
                let alpn: Vec<_> = value.split(',').map(str::trim).filter(|v| !v.is_empty()).collect();
                tls.insert("alpn".to_string(), json!(alpn));
            }
            _ => {} // Never copy arbitrary subscription settings into the outbound.
        }
    }
    Ok(json!({
        "type":"anytls", "tag":if name.is_empty() { default_name } else { &name },
        "server":server, "server_port":port, "password":password, "tls":tls
    }))
}

fn try_decode_base64(input: &str) -> Option<String> {
    let compact: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    for engine in [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD] {
        if let Ok(bytes) = engine.decode(&compact) {
            if let Ok(text) = String::from_utf8(bytes) {
                return Some(text);
            }
        }
    }
    None
}

fn is_supported_proxy_type(ty: &str) -> bool {
    matches!(
        ty,
        "vmess"
            | "vless"
            | "trojan"
            | "shadowsocks"
            | "hysteria"
            | "hysteria2"
            | "tuic"
            | "anytls"
            | "naive"
            | "http"
            | "socks"
            | "wireguard"
    )
}

fn extract_singbox_outbounds(doc: &Value, format: &str) -> Result<ImportPreview, String> {
    let raw_outbounds = doc
        .get("outbounds")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "sing-box JSON missing 'outbounds' array".to_string())?;

    let mut outbounds = Vec::new();
    let mut protocols = BTreeMap::new();
    let mut skipped = Vec::new();

    for item in raw_outbounds {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let ty = obj
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let tag = obj
            .get("tag")
            .and_then(|v| v.as_str())
            .unwrap_or("<unnamed>")
            .to_string();

        if matches!(ty.as_str(), "direct" | "block" | "dns" | "selector" | "urltest") {
            continue;
        }
        if !is_supported_proxy_type(&ty) {
            skipped.push(SkippedEntry {
                name: tag,
                reason: format!("unsupported outbound type '{ty}'"),
            });
            continue;
        }
        *protocols.entry(ty).or_insert(0) += 1;
        outbounds.push(item.clone());
    }

    if outbounds.is_empty() {
        return Err("no supported proxy nodes found in subscription".to_string());
    }

    Ok(ImportPreview {
        format: format.to_string(),
        node_count: outbounds.len(),
        protocols,
        skipped,
        outbounds,
    })
}

fn convert_clash_yaml(doc: &Value, format: &str) -> Result<ImportPreview, String> {
    let proxies = doc
        .get("proxies")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Clash YAML missing 'proxies' list".to_string())?;

    let mut outbounds = Vec::new();
    let mut protocols = BTreeMap::new();
    let mut skipped = Vec::new();

    for p in proxies {
        let Some(obj) = p.as_object() else {
            continue;
        };
        let name = obj
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("<unnamed>")
            .to_string();
        let raw_type = obj
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        match convert_clash_proxy(obj, &name, &raw_type) {
            Ok((sb_type, outbound)) => {
                *protocols.entry(sb_type).or_insert(0) += 1;
                outbounds.push(outbound);
            }
            Err(reason) => skipped.push(SkippedEntry { name, reason }),
        }
    }

    if outbounds.is_empty() {
        return Err("no supported proxy nodes converted from Clash YAML".to_string());
    }

    Ok(ImportPreview {
        format: format.to_string(),
        node_count: outbounds.len(),
        protocols,
        skipped,
        outbounds,
    })
}

fn convert_clash_proxy(
    obj: &Map<String, Value>,
    name: &str,
    raw_type: &str,
) -> Result<(String, Value), String> {
    let server = obj
        .get("server")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing server".to_string())?;
    let port = obj
        .get("port")
        .and_then(|v| v.as_u64())
        .filter(|&p| p > 0 && p <= 65535)
        .ok_or_else(|| "invalid port".to_string())?;

    let mut out = Map::new();
    out.insert("tag".to_string(), json!(name));
    out.insert("server".to_string(), json!(server));
    out.insert("server_port".to_string(), json!(port));

    let sb_type = match raw_type {
        "ss" | "shadowsocks" => {
            out.insert("type".to_string(), json!("shadowsocks"));
            if let Some(m) = obj.get("cipher").and_then(|v| v.as_str()) {
                out.insert("method".to_string(), json!(m));
            }
            if let Some(pw) = obj.get("password").and_then(|v| v.as_str()) {
                out.insert("password".to_string(), json!(pw));
            }
            "shadowsocks"
        }
        "vmess" => {
            out.insert("type".to_string(), json!("vmess"));
            if let Some(uuid) = obj.get("uuid").and_then(|v| v.as_str()) {
                out.insert("uuid".to_string(), json!(uuid));
            }
            if let Some(sec) = obj.get("cipher").and_then(|v| v.as_str()) {
                out.insert("security".to_string(), json!(sec));
            }
            if let Some(aid) = obj.get("alterId").and_then(|v| v.as_u64()) {
                out.insert("alter_id".to_string(), json!(aid));
            }
            apply_clash_tls_and_transport(obj, &mut out);
            "vmess"
        }
        "vless" => {
            out.insert("type".to_string(), json!("vless"));
            if let Some(uuid) = obj.get("uuid").and_then(|v| v.as_str()) {
                out.insert("uuid".to_string(), json!(uuid));
            }
            if let Some(flow) = obj.get("flow").and_then(|v| v.as_str()) {
                if !flow.is_empty() {
                    out.insert("flow".to_string(), json!(flow));
                }
            }
            apply_clash_tls_and_transport(obj, &mut out);
            "vless"
        }
        "trojan" => {
            out.insert("type".to_string(), json!("trojan"));
            if let Some(pw) = obj.get("password").and_then(|v| v.as_str()) {
                out.insert("password".to_string(), json!(pw));
            }
            apply_clash_tls_and_transport(obj, &mut out);
            "trojan"
        }
        "hysteria2" => {
            out.insert("type".to_string(), json!("hysteria2"));
            if let Some(pw) = obj.get("password").and_then(|v| v.as_str()) {
                out.insert("password".to_string(), json!(pw));
            }
            apply_clash_tls_and_transport(obj, &mut out);
            "hysteria2"
        }
        "hysteria" => {
            out.insert("type".to_string(), json!("hysteria"));
            if let Some(pw) = obj
                .get("auth-str")
                .or_else(|| obj.get("auth_str"))
                .and_then(|v| v.as_str())
            {
                out.insert("auth_str".to_string(), json!(pw));
            }
            apply_clash_tls_and_transport(obj, &mut out);
            "hysteria"
        }
        "tuic" => {
            out.insert("type".to_string(), json!("tuic"));
            if let Some(uuid) = obj.get("uuid").and_then(|v| v.as_str()) {
                out.insert("uuid".to_string(), json!(uuid));
            }
            if let Some(pw) = obj.get("password").and_then(|v| v.as_str()) {
                out.insert("password".to_string(), json!(pw));
            }
            apply_clash_tls_and_transport(obj, &mut out);
            "tuic"
        }
        "anytls" => {
            out.insert("type".to_string(), json!("anytls"));
            if let Some(pw) = obj.get("password").and_then(|v| v.as_str()) {
                out.insert("password".to_string(), json!(pw));
            }
            apply_clash_tls_and_transport(obj, &mut out);
            "anytls"
        }
        "naive" => {
            out.insert("type".to_string(), json!("naive"));
            if let Some(u) = obj.get("username").and_then(|v| v.as_str()) {
                out.insert("username".to_string(), json!(u));
            }
            if let Some(pw) = obj.get("password").and_then(|v| v.as_str()) {
                out.insert("password".to_string(), json!(pw));
            }
            apply_clash_tls_and_transport(obj, &mut out);
            "naive"
        }
        "http" => {
            out.insert("type".to_string(), json!("http"));
            if let Some(u) = obj.get("username").and_then(|v| v.as_str()) {
                out.insert("username".to_string(), json!(u));
            }
            if let Some(pw) = obj.get("password").and_then(|v| v.as_str()) {
                out.insert("password".to_string(), json!(pw));
            }
            "http"
        }
        "socks5" | "socks" => {
            out.insert("type".to_string(), json!("socks"));
            if let Some(u) = obj.get("username").and_then(|v| v.as_str()) {
                out.insert("username".to_string(), json!(u));
            }
            if let Some(pw) = obj.get("password").and_then(|v| v.as_str()) {
                out.insert("password".to_string(), json!(pw));
            }
            "socks"
        }
        other => return Err(format!("unsupported Clash proxy type '{other}'")),
    };

    Ok((sb_type.to_string(), Value::Object(out)))
}

fn apply_clash_tls_and_transport(src: &Map<String, Value>, dst: &mut Map<String, Value>) {
    let tls_enabled = src.get("tls").and_then(|v| v.as_bool()).unwrap_or(false)
        || matches!(
            src.get("type").and_then(|v| v.as_str()),
            Some("trojan" | "hysteria" | "hysteria2" | "tuic" | "anytls" | "naive")
        );

    if tls_enabled {
        let mut tls = Map::new();
        tls.insert("enabled".to_string(), json!(true));
        if let Some(sni) = src
            .get("servername")
            .or_else(|| src.get("sni"))
            .and_then(|v| v.as_str())
        {
            if !sni.is_empty() {
                tls.insert("server_name".to_string(), json!(sni));
            }
        }
        if let Some(insecure) = src.get("skip-cert-verify").and_then(|v| v.as_bool()) {
            tls.insert("insecure".to_string(), json!(insecure));
        }
        if let Some(fp) = src.get("client-fingerprint").and_then(|v| v.as_str()) {
            tls.insert("utls".to_string(), json!({ "enabled": true, "fingerprint": fp }));
        }
        if let Some(reality) = src.get("reality-opts").and_then(|v| v.as_object()) {
            let mut r = Map::new();
            r.insert("enabled".to_string(), json!(true));
            if let Some(pk) = reality.get("public-key").and_then(|v| v.as_str()) {
                r.insert("public_key".to_string(), json!(pk));
            }
            if let Some(sid) = reality.get("short-id").and_then(|v| v.as_str()) {
                r.insert("short_id".to_string(), json!(sid));
            }
            tls.insert("reality".to_string(), Value::Object(r));
        }
        dst.insert("tls".to_string(), Value::Object(tls));
    }

    if let Some(network) = src.get("network").and_then(|v| v.as_str()) {
        match network {
            "ws" => {
                let mut tr = Map::new();
                tr.insert("type".to_string(), json!("ws"));
                if let Some(opts) = src.get("ws-opts").and_then(|v| v.as_object()) {
                    if let Some(path) = opts.get("path").and_then(|v| v.as_str()) {
                        tr.insert("path".to_string(), json!(path));
                    }
                    if let Some(headers) = opts.get("headers") {
                        tr.insert("headers".to_string(), headers.clone());
                    }
                }
                dst.insert("transport".to_string(), Value::Object(tr));
            }
            "grpc" => {
                let mut tr = Map::new();
                tr.insert("type".to_string(), json!("grpc"));
                if let Some(opts) = src.get("grpc-opts").and_then(|v| v.as_object()) {
                    if let Some(sn) = opts.get("grpc-service-name").and_then(|v| v.as_str()) {
                        tr.insert("service_name".to_string(), json!(sn));
                    }
                }
                dst.insert("transport".to_string(), Value::Object(tr));
            }
            "httpupgrade" => {
                let mut tr = Map::new();
                tr.insert("type".to_string(), json!("httpupgrade"));
                dst.insert("transport".to_string(), Value::Object(tr));
            }
            _ => {}
        }
    }
}

/// Reconcile selected outbounds after a subscription refresh:
/// keep still-existing selections; fallback vanished nodes to the group's default and record notice.
pub fn reconcile_selections(
    previous: &BTreeMap<String, String>,
    available_tags: &[String],
) -> (BTreeMap<String, String>, Vec<String>) {
    let mut updated = BTreeMap::new();
    let mut notices = Vec::new();
    let fallback = available_tags
        .first()
        .cloned()
        .unwrap_or_else(|| "direct".to_string());

    for (group, selected) in previous {
        if available_tags.iter().any(|t| t == selected) || selected == "auto" {
            updated.insert(group.clone(), selected.clone());
        } else {
            notices.push(format!(
                "group '{group}': previous node '{selected}' vanished, fell back to '{fallback}'"
            ));
            updated.insert(group.clone(), fallback.clone());
        }
    }
    (updated, notices)
}

/// Fetch remote content with proxy-first and automatic direct fallback.
pub fn fetch_url_proxy_first(
    url: &str,
    local_proxy_url: Option<&str>,
) -> Result<(String, bool), String> {
    if let Some(proxy) = local_proxy_url {
        let out = Command::new("curl")
            .args([
                "-fsSL",
                "--connect-timeout",
                "4",
                "--max-time",
                "10",
                "-A",
                "sing-box",
                "--proxy",
                proxy,
                url,
            ])
            .output();
        if let Ok(output) = out {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout).to_string();
                return Ok((text, true));
            }
        }
    }

    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--connect-timeout",
            "6",
            "--max-time",
            "12",
            "-A",
            "sing-box",
            url,
        ])
        .output()
        .map_err(|e| format!("curl execution failed: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("拉取订阅失败: {}", stderr.trim()));
    }
    Ok((String::from_utf8_lossy(&out.stdout).to_string(), false))
}

pub fn subscription_dir(data_dir: &Path, sub_id: &str) -> PathBuf {
    data_dir.join("subscriptions").join(sub_id)
}

pub fn save_subscription(
    data_dir: &Path,
    meta: &SubscriptionMeta,
    outbounds: &[Value],
) -> Result<(), String> {
    let dir = subscription_dir(data_dir, &meta.id);
    fs::create_dir_all(&dir).map_err(|e| format!("create subscription dir failed: {e}"))?;

    let meta_json =
        serde_json::to_string_pretty(meta).map_err(|e| format!("serialize meta failed: {e}"))?;
    let nodes_json = serde_json::to_string_pretty(outbounds)
        .map_err(|e| format!("serialize outbounds failed: {e}"))?;

    let meta_tmp = dir.join("meta.json.tmp");
    let nodes_tmp = dir.join("outbounds.json.tmp");
    fs::write(&meta_tmp, meta_json).map_err(|e| format!("write meta failed: {e}"))?;
    fs::write(&nodes_tmp, nodes_json).map_err(|e| format!("write outbounds failed: {e}"))?;
    fs::rename(&meta_tmp, dir.join("meta.json")).map_err(|e| format!("commit meta failed: {e}"))?;
    fs::rename(&nodes_tmp, dir.join("outbounds.json"))
        .map_err(|e| format!("commit outbounds failed: {e}"))?;
    Ok(())
}

pub fn list_subscriptions(data_dir: &Path) -> Vec<SubscriptionMeta> {
    let root = data_dir.join("subscriptions");
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let meta_path = entry.path().join("meta.json");
        if let Ok(raw) = fs::read_to_string(meta_path) {
            if let Ok(meta) = serde_json::from_str::<SubscriptionMeta>(&raw) {
                items.push(meta);
            }
        }
    }
    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
}

pub fn load_subscription_meta(data_dir: &Path, sub_id: &str) -> Result<SubscriptionMeta, String> {
    let path = subscription_dir(data_dir, sub_id).join("meta.json");
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("read subscription meta '{sub_id}' failed: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse meta failed: {e}"))
}

pub fn save_subscription_meta(data_dir: &Path, meta: &SubscriptionMeta) -> Result<(), String> {
    let dir = subscription_dir(data_dir, &meta.id);
    fs::create_dir_all(&dir).map_err(|e| format!("create subscription dir failed: {e}"))?;
    let meta_json =
        serde_json::to_string_pretty(meta).map_err(|e| format!("serialize meta failed: {e}"))?;
    let meta_tmp = dir.join("meta.json.tmp");
    fs::write(&meta_tmp, meta_json).map_err(|e| format!("write meta failed: {e}"))?;
    fs::rename(&meta_tmp, dir.join("meta.json")).map_err(|e| format!("commit meta failed: {e}"))?;
    Ok(())
}

pub fn delete_subscription(data_dir: &Path, sub_id: &str) -> Result<(), String> {
    let dir = subscription_dir(data_dir, sub_id);
    if !dir.exists() {
        return Err(format!("subscription '{sub_id}' not found"));
    }
    fs::remove_dir_all(&dir).map_err(|e| format!("delete subscription failed: {e}"))
}

pub fn load_subscription_outbounds(data_dir: &Path, sub_id: &str) -> Result<Vec<Value>, String> {
    let path = subscription_dir(data_dir, sub_id).join("outbounds.json");
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("read subscription outbounds '{sub_id}' failed: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse outbounds failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_plain_anytls_uri_with_encoded_fields_and_ipv6() {
        let preview = preview_import("anytls://p%40ss%3Aword@[2001:db8::1]:443?sni=tls.example&insecure=1&fp=chrome&alpn=h2%2Chttp%2F1.1&listen=0.0.0.0#%E6%B5%8B%E8%AF%95%20Node").unwrap();
        assert_eq!(preview.format, "uri-list");
        assert_eq!(preview.node_count, 1);
        assert_eq!(preview.protocols.get("anytls"), Some(&1));
        assert_eq!(preview.outbounds[0], json!({
            "type":"anytls", "tag":"测试 Node", "server":"2001:db8::1",
            "server_port":443, "password":"p@ss:word",
            "tls":{"enabled":true,"server_name":"tls.example","insecure":true,
                "utls":{"enabled":true,"fingerprint":"chrome"},"alpn":["h2","http/1.1"]}
        }));
    }

    #[test]
    fn imports_base64_anytls_uri_lists() {
        let raw = "anytls://secret@proxy.example:8443?insecure=0#One\nanytls://secret@proxy.example:443#Two";
        for encoded in [STANDARD.encode(raw), STANDARD_NO_PAD.encode(raw), URL_SAFE_NO_PAD.encode(raw)] {
            let preview = preview_import(&encoded).unwrap();
            assert_eq!(preview.format, "base64-uri-list");
            assert_eq!(preview.node_count, 2);
            assert_eq!(preview.outbounds[0]["tls"]["insecure"], false);
        }
    }

    #[test]
    fn mixed_uri_lists_report_skipped_without_disclosing_credentials() {
        let raw = "anytls://secret@proxy.example:443#Good\nvless://private@other.example:443#Other\nanytls://secret@proxy.example:0#Bad\n{\"inbounds\":[{\"listen\":\"0.0.0.0\"}]}";
        let preview = preview_import(raw).unwrap();
        assert_eq!(preview.node_count, 1);
        assert_eq!(preview.skipped.len(), 3);
        let skipped = serde_json::to_string(&preview.skipped).unwrap();
        assert!(!skipped.contains("private"));
        assert!(!skipped.contains("secret"));
        assert!(preview.outbounds[0].get("inbounds").is_none());
    }

    #[test]
    fn rejects_invalid_anytls_credentials_ports_and_addresses() {
        for raw in [
            "anytls://@proxy.example:443", "anytls://secret@proxy.example:0",
            "anytls://secret@proxy.example:65536", "anytls://secret@proxy.example:abc",
            "anytls://secret@proxy.example:-1", "anytls://secret@proxy.example:+443",
            "anytls://secret@proxy.example", "anytls://secret@:443",
            "anytls://secret@2001:db8::1:443", "anytls://secret@[invalid]:443",
            "anytls://%XX@proxy.example:443", "anytls://secret@proxy.example:443/path",
        ] {
            assert!(preview_import(raw).is_err(), "invalid URI accepted");
        }
    }

    #[test]
    fn preserves_json_and_yaml_imports() {
        assert_eq!(preview_import(r#"{"inbounds":[{"type":"http"}],"outbounds":[{"type":"anytls","tag":"A","server":"example.com","server_port":443,"password":"secret"}]}"#).unwrap().node_count, 1);
        assert_eq!(preview_import("proxies:\n  - name: A\n    type: anytls\n    server: example.com\n    port: 443\n    password: secret").unwrap().node_count, 1);
    }
}
