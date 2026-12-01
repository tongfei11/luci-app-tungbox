use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreInfo {
    pub binary_path: String,
    pub installed: bool,
    pub version: Option<String>,
    pub build_tags: Vec<String>,
    pub supports_clash_api: bool,
    pub supports_gvisor: bool,
    pub supports_utls: bool,
    pub supports_quic: bool,
    pub supports_naive: bool,
}

/// Inspect `sing-box version` output to determine installed version and build tags.
pub fn inspect_core(binary_path: &str) -> CoreInfo {
    let output = Command::new(binary_path).arg("version").output();
    match output {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            parse_singbox_version_output(binary_path, &text)
        }
        _ => CoreInfo {
            binary_path: binary_path.to_string(),
            installed: false,
            version: None,
            build_tags: Vec::new(),
            supports_clash_api: false,
            supports_gvisor: false,
            supports_utls: false,
            supports_quic: false,
            supports_naive: false,
        },
    }
}

pub fn parse_singbox_version_output(binary_path: &str, text: &str) -> CoreInfo {
    let mut version = None;
    let mut build_tags = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("sing-box version ") {
            version = Some(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("Tags:") {
            build_tags = rest
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }

    let has = |tag: &str| build_tags.iter().any(|t| t == tag);

    CoreInfo {
        binary_path: binary_path.to_string(),
        installed: version.is_some(),
        version,
        supports_clash_api: has("with_clash_api"),
        supports_gvisor: has("with_gvisor"),
        supports_utls: has("with_utls"),
        supports_quic: has("with_quic"),
        supports_naive: has("with_naive"),
        build_tags,
    }
}

/// Run `sing-box check -c <config_path>` before applying configuration.
pub fn validate_singbox_config(binary_path: &str, config_path: &Path) -> Result<(), String> {
    let output = Command::new(binary_path)
        .args(["check", "-c", &config_path.to_string_lossy()])
        .output()
        .map_err(|e| format!("failed to run sing-box check: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "sing-box check failed: {} {}",
            stderr.trim(),
            stdout.trim()
        ));
    }
    Ok(())
}

/// Minimal loopback-only HTTP/1.1 client for sing-box Clash API (zero external HTTP crate overhead).
pub fn clash_api_request(
    addr: &str,
    secret: &str,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> Result<(u16, String), String> {
    let mut stream = TcpStream::connect(addr).map_err(|e| format!("connect Clash API failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let payload = body.unwrap_or("");
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n"
    );
    if !secret.is_empty() {
        req.push_str(&format!("Authorization: Bearer {secret}\r\n"));
    }
    if body.is_some() {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", payload.len()));
    }
    req.push_str("\r\n");
    req.push_str(payload);

    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write Clash API request failed: {e}"))?;

    let mut resp = String::new();
    stream
        .read_to_string(&mut resp)
        .map_err(|e| format!("read Clash API response failed: {e}"))?;

    let (head, body_part) = resp
        .split_once("\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response from Clash API".to_string())?;
    let status_code = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| "missing HTTP status code from Clash API".to_string())?;

    Ok((status_code, body_part.to_string()))
}

pub fn clash_api_health_probe(addr: &str, secret: &str) -> bool {
    matches!(clash_api_request(addr, secret, "GET", "/version", None), Ok((200, _)))
}

pub fn clash_api_set_mode(addr: &str, secret: &str, mode: &str) -> Result<(), String> {
    let body = serde_json::json!({ "mode": mode }).to_string();
    let (status, resp) = clash_api_request(addr, secret, "PATCH", "/configs", Some(&body))?;
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(format!("Clash API PATCH /configs failed ({status}): {resp}"))
    }
}

pub fn clash_api_select_node(
    addr: &str,
    secret: &str,
    group: &str,
    node: &str,
) -> Result<(), String> {
    let body = serde_json::json!({ "name": node }).to_string();
    let path = format!("/proxies/{}", percent_encode_segment(group));
    let (status, resp) = clash_api_request(addr, secret, "PUT", &path, Some(&body))?;
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(format!("Clash API PUT {path} failed ({status}): {resp}"))
    }
}

pub fn clash_api_get_json(addr: &str, secret: &str, path: &str) -> Result<Value, String> {
    let (status, resp) = clash_api_request(addr, secret, "GET", path, None)?;
    if !(200..300).contains(&status) {
        return Err(format!("Clash API GET {path} failed ({status}): {resp}"));
    }
    serde_json::from_str(&resp).map_err(|e| format!("parse Clash API JSON failed: {e}"))
}

pub fn clash_api_node_delay(addr: &str, secret: &str, node: &str) -> Option<u64> {
    let path = format!(
        "/proxies/{}/delay?timeout=3000&url=https%3A%2F%2Fwww.gstatic.com%2Fgenerate_204",
        percent_encode_segment(node)
    );
    let val = clash_api_get_json(addr, secret, &path).ok()?;
    val.get("delay").and_then(|v| v.as_u64())
}

/// TCP handshake delay probe used when transparent proxy Core is stopped,
/// so the Nodes page can still inspect and benchmark nodes offline.
pub fn measure_tcp_delay(server: &str, port: u16, timeout_ms: u64) -> Option<u64> {
    let addr = format!("{server}:{port}").to_socket_addrs().ok()?.next()?;
    let start = Instant::now();
    TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms)).ok()?;
    Some(start.elapsed().as_millis().max(1) as u64)
}

/// Redact secrets, Bearer tokens, and query tokens before exposing logs to LuCI.
pub fn sanitize_log_line(line: &str) -> String {
    let mut out = line.to_string();
    if let Some(idx) = out.find("Bearer ") {
        let rest = &out[idx + 7..];
        let token_len = rest
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .unwrap_or(rest.len());
        out.replace_range(idx + 7..idx + 7 + token_len, "***");
    }
    for key in ["token=", "password=", "secret=", "key="] {
        while let Some(idx) = out.find(key) {
            let start = idx + key.len();
            let rest = &out[start..];
            if rest.starts_with("***") {
                break;
            }
            let val_len = rest
                .find(|c: char| c == '&' || c.is_whitespace() || c == '"' || c == '\'')
                .unwrap_or(rest.len());
            out.replace_range(start..start + val_len, "***");
        }
    }
    out
}

fn percent_encode_segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}
