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

/// Build a minimal DNS query for the given absolute name (A record, class IN).
fn dns_query_bytes(name: &str, id: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(32);
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&[0x01, 0x00]); // standard query, recursion desired
    out.extend_from_slice(&[0x00, 0x01]); // questions: 1
    out.extend_from_slice(&[0x00; 6]); // answers/ns/arcount: 0
    for label in name.split('.').filter(|l| !l.is_empty()) {
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    out.extend_from_slice(&[0x00, 0x01]); // QTYPE=A
    out.extend_from_slice(&[0x00, 0x01]); // QCLASS=IN
    out
}

/// Verify the Core DNS inbound actually answers, not just that the process/API is up.
/// The probe asks for a `.lan` name: sing-box routes those to local dnsmasq, so a
/// response (even NXDOMAIN) proves the listener + resolution chain works without
/// depending on the (possibly unreachable) proxy node.
pub fn dns_inbound_ready(dns_port: u16, budget: Duration) -> bool {
    use std::net::UdpSocket;
    let socket = match UdpSocket::bind("127.0.0.1:0") {
        Ok(s) => s,
        Err(_) => return false,
    };
    let deadline = Instant::now() + budget;
    let query = dns_query_bytes("tungbox-readycheck.lan", 0x5442);
    while Instant::now() < deadline {
        let _ = socket.set_write_timeout(Some(Duration::from_millis(300)));
        let _ = socket.set_read_timeout(Some(Duration::from_millis(500)));
        let reply = socket
            .send_to(&query, ("127.0.0.1", dns_port))
            .and_then(|_| {
                let mut buf = [0u8; 512];
                socket.recv(&mut buf).map(|n| (buf, n))
            })
            .map(|(buf, n)| {
                // DNS response: matching transaction ID, QR flag set.
                n >= 12 && buf[0..2] == [0x54, 0x42] && buf[2] & 0x80 != 0
            })
            .unwrap_or(false);
        if reply {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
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
        "{method} {path} HTTP/1.0\r\nHost: {addr}\r\nConnection: close\r\n"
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
        .take(8 * 1024 * 1024)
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
        let current = clash_api_get_json(addr, secret, "/configs")?;
        if current["mode"].as_str() == Some(mode) {
            Ok(())
        } else {
            Err(format!("Core mode readback mismatch: requested {mode}, actual {}", current["mode"]))
        }
    } else {
        Err(format!("Clash API PATCH /configs failed ({status}): {resp}"))
    }
}

#[cfg(test)]
mod mode_tests {
    use super::*;
    use std::{net::TcpListener, thread};

    fn set_mode_with_response(response: &str) -> (Result<(), String>, usize) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        listener.set_nonblocking(true).unwrap();
        let response = response.to_string();
        let server = thread::spawn(move || {
            let mut requests = 0;
            for body in ["", response.as_str()] {
                let deadline = Instant::now() + Duration::from_secs(1);
                loop {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            stream.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
                            let mut request = [0; 2048];
                            let length = stream.read(&mut request).unwrap();
                            let method = if requests == 0 { "PATCH" } else { "GET" };
                            assert!(String::from_utf8_lossy(&request[..length]).starts_with(&format!("{method} /configs ")));
                            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
                            requests += 1;
                            break;
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => return requests,
                    }
                }
            }
            requests
        });
        let result = clash_api_set_mode(&address, "", "rule");
        (result, server.join().unwrap())
    }

    #[test]
    fn mode_change_requires_matching_core_readback() {
        let (result, requests) = set_mode_with_response(r#"{"mode":"rule"}"#);
        assert!(result.is_ok());
        assert_eq!(requests, 2);
    }

    #[test]
    fn successful_patch_does_not_hide_a_rejected_mode() {
        let (result, _) = set_mode_with_response(r#"{"mode":"direct"}"#);
        assert!(result.is_err());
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
    let mut bearer_pos = 0;
    while let Some(rel) = out[bearer_pos..].find("Bearer ") {
        let start = bearer_pos + rel + 7;
        let rest = &out[start..];
        let token_len = rest
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .unwrap_or(rest.len());
        out.replace_range(start..start + token_len, "***");
        bearer_pos = start + 3;
    }
    for key in ["token=", "password=", "secret=", "key="] {
        let mut pos = 0;
        while let Some(rel) = out[pos..].find(key) {
            let start = pos + rel + key.len();
            let rest = &out[start..];
            let val_len = rest
                .find(|c: char| c == '&' || c.is_whitespace() || c == '"' || c == '\'')
                .unwrap_or(rest.len());
            out.replace_range(start..start + val_len, "***");
            pos = start + 3;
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


fn connectivity_target(target: &str) -> Option<&'static str> {
    match target {
        "baidu" => Some("https://www.baidu.com/favicon.ico"),
        "netease" => Some("https://s1.music.126.net/style/favicon.ico"),
        "github" => Some("https://github.com/favicon.ico"),
        "youtube" => Some("https://www.youtube.com/favicon.ico"),
        _ => None,
    }
}
fn proxy_endpoint_reachable(proxy_url: &str) -> bool {
    let host_port = proxy_url
        .strip_prefix("http://")
        .or_else(|| proxy_url.strip_prefix("https://"))
        .unwrap_or(proxy_url)
        .split('/')
        .next()
        .unwrap_or("");
    let Ok(mut addrs) = host_port.to_socket_addrs() else {
        return false;
    };
    let Some(addr) = addrs.next() else {
        return false;
    };
    TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok()
}

fn connectivity_result(output: &str, success: bool, via: &str) -> Value {
    let mut values=output.split_whitespace();
    let status=values.next().and_then(|v|v.parse::<u16>().ok()).unwrap_or(0);
    let seconds=values.next().and_then(|v|v.parse::<f64>().ok()).filter(|v|v.is_finite() && *v>=0.0);
    let tcp=values.next().and_then(|v|v.parse::<f64>().ok()).filter(|v|v.is_finite() && *v>0.0);
    let tls=values.next().and_then(|v|v.parse::<f64>().ok()).filter(|v|v.is_finite() && *v>0.0);
    let ok=success && ((200..400).contains(&status) || status==403 || status==404) && seconds.is_some();
    serde_json::json!({"ok":ok,"via":via,"latency_ms":tls.or(tcp).or(seconds).map(|s|(s*1000.0).round() as u64),"http_status":status,
        "error":if ok {None} else if status>=400 {Some(format!("HTTP {status}"))} else {Some("连接失败或超时".into())}})
}
/// Only fixed public favicon targets are accepted; never forward arbitrary URLs.
/// When `proxy` is `Some`, routes through sing-box's internal loopback proxy and reports
/// a distinct error if the proxy listener is not running; when `None` (main switch off),
/// probes directly from the router.
pub fn check_site(target: &str, proxy: Option<&str>) -> Result<Value,String> {
    let url=connectivity_target(target).ok_or_else(||"不支持的检测目标".to_string())?;
    let via = if proxy.is_some() { "proxy" } else { "direct" };
    let mut cmd = Command::new("curl");
    cmd.args(["-sSI","--proto","=https","--proto-redir","=https","--connect-timeout","3","--max-time","6"]);
    if let Some(proxy_url) = proxy {
        if !proxy_endpoint_reachable(proxy_url) {
            return Ok(serde_json::json!({
                "ok": false,
                "via": via,
                "latency_ms": null,
                "http_status": 0,
                "error": "核心代理未运行",
            }));
        }
        cmd.args(["--proxy", proxy_url, "--noproxy", ""]);
    }
    let output=cmd.args(["-o","/dev/null","-w","%{http_code} %{time_total} %{time_connect} %{time_appconnect}","--",url]).output().map_err(|e|format!("无法执行访问检查：{e}"))?;
    Ok(connectivity_result(&String::from_utf8_lossy(&output.stdout),output.status.success(),via))
}
#[cfg(test)] mod dns_probe_tests {
    use super::*;
    #[test] fn query_is_well_formed() {
        let q = dns_query_bytes("tungbox-readycheck.lan", 0x5442);
        assert_eq!(&q[0..2], &[0x54, 0x42]);
        assert_eq!(&q[2..4], &[0x01, 0x00]); // QR=0, RD=1
        assert_eq!(&q[4..6], &[0x00, 0x01]); // one question
        // labels: "tungbox-readycheck"(18) "lan"(3) root(0) then A/IN
        assert_eq!(q[12], 18);
        assert_eq!(&q[13..31], b"tungbox-readycheck");
        assert_eq!(q[31], 3);
        assert_eq!(&q[32..35], b"lan");
        assert_eq!(q[35], 0);
        assert_eq!(&q[36..40], &[0x00, 0x01, 0x00, 0x01]);
        assert_eq!(q.len(), 40);
    }
    #[test] fn dead_port_is_not_ready() {
        // Nothing listens on this loopback port: recv must error, not report ready.
        assert!(!dns_inbound_ready(1, Duration::from_millis(60)));
    }
}

#[cfg(test)] mod connectivity_tests {
    use super::*;
    #[test] fn probe_requires_successful_http_response_and_finite_timing() {
        let result=connectivity_result("200 0.1574",true,"proxy");assert_eq!(result["ok"],true);assert_eq!(result["latency_ms"],157);assert_eq!(result["via"],"proxy");
        assert_eq!(connectivity_result("200 0.9 0.1 0.15",true,"direct")["latency_ms"],150);
        assert_eq!(connectivity_result("403 0.2 0.1 0.15",true,"proxy")["ok"],true);
        for (text,success) in [("000 6.0",false),("200 NaN",true),("200 -1",true),("malformed",true)] {assert_eq!(connectivity_result(text,success,"proxy")["ok"],false);}
    }
    #[test] fn only_known_targets_can_be_probed() {
        assert!(connectivity_target("github").is_some());
        for target in ["http://127.0.0.1","file:///etc/passwd","github;id","", "https://example.com"] {assert!(connectivity_target(target).is_none());assert!(check_site(target, None).is_err());}
    }
    #[test] fn unreachable_proxy_reports_core_not_running() {
        let result = check_site("github", Some("http://127.0.0.1:1")).unwrap();
        assert_eq!(result["ok"], false);
        assert_eq!(result["via"], "proxy");
        assert_eq!(result["error"], "核心代理未运行");
    }
}


fn ip_probe_url(provider: &str) -> Option<&'static str> {
    match provider {
        "pcol"=>Some("https://whois.pconline.com.cn/ipJson.jsp?json=true"),
        "ipip"=>Some("https://myip.ipip.net/"),
        "ipsb"=>Some("https://api.ip.sb/geoip"),
        "ipify"=>Some("https://api.ipify.org/?format=json"),
        _=>None,
    }
}
fn parse_ip_probe(provider: &str, data: &[u8]) -> Result<Value,String> {
    if provider=="pcol" {
        use base64::Engine;
        return Ok(serde_json::json!({"raw_base64":base64::engine::general_purpose::STANDARD.encode(data),"encoding":"gbk"}));
    }
    let text=std::str::from_utf8(data).map_err(|_|"IP 服务返回了无法识别的文本".to_string())?;
    let (ip,geo)=if provider=="ipip" {
        let ip=text.split_once("当前 IP：").and_then(|(_,s)|s.split_whitespace().next()).ok_or("IPIP 返回格式异常")?;
        let geo=text.split_once("来自于：").map(|(_,s)|s.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        (ip.to_string(),geo)
    } else {
        let doc:Value=serde_json::from_str(text).map_err(|_|"IP 服务返回格式异常")?;
        let ip=doc["ip"].as_str().ok_or("未返回 IP 地址")?.to_string();
        let geo=["country","region","city","isp"].iter().filter_map(|key|doc[*key].as_str()).filter(|s|!s.is_empty()).collect::<Vec<_>>().join(" ");
        (ip,geo)
    };
    if ip.parse::<std::net::IpAddr>().is_err() {return Err("IP 服务返回了无效地址".into());}
    Ok(serde_json::json!({"ip":ip,"geo":geo}))
}
fn ip_probe_result(provider: &str, stdout: &[u8], stderr: &[u8], success: bool, via: &str) -> Value {
    if !success {
        let detail: String = sanitize_log_line(&String::from_utf8_lossy(stderr))
            .trim()
            .chars()
            .take(180)
            .collect();
        let error = if detail.is_empty() {
            "IP 查询失败或超时".to_string()
        } else {
            format!("IP 查询失败或超时：{detail}")
        };
        return serde_json::json!({ "ok": false, "via": via, "error": error });
    }
    match parse_ip_probe(provider, stdout) {
        Ok(mut parsed) => {
            if let Some(obj) = parsed.as_object_mut() {
                obj.insert("ok".into(), serde_json::json!(true));
                obj.insert("via".into(), serde_json::json!(via));
            }
            parsed
        }
        Err(error) => serde_json::json!({ "ok": false, "via": via, "error": error }),
    }
}
pub fn probe_ip(provider: &str, proxy: Option<&str>) -> Result<Value,String> {
    let base=ip_probe_url(provider).ok_or_else(||"不支持的 IP 查询来源".to_string())?;
    let via = if proxy.is_some() { "proxy" } else { "direct" };
    let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    let url=format!("{base}{}z={nonce}",if base.contains('?'){"&"}else{"?"});
    let mut cmd = Command::new("curl");
    cmd.args(["-fsSL","--proto","=https","--proto-redir","=https","--connect-timeout","3","--max-time","8","--max-filesize","262144"]);
    if let Some(proxy_url) = proxy {
        if !proxy_endpoint_reachable(proxy_url) {
            return Ok(serde_json::json!({
                "ok": false,
                "via": via,
                "error": "核心代理未运行",
            }));
        }
        cmd.args(["--proxy", proxy_url, "--noproxy", ""]);
    }
    let output=cmd.args(["-A","Mozilla/5.0 TungBox IP Check","--",&url]).output().map_err(|e|format!("无法查询 IP：{e}"))?;
    Ok(ip_probe_result(provider, &output.stdout, &output.stderr, output.status.success(), via))
}
#[cfg(test)] mod ip_probe_tests {
    use super::*;
    #[test] fn source_parsers_require_real_ip_addresses() {
        assert_eq!(parse_ip_probe("ipip","当前 IP：203.0.113.7  来自于：中国 安徽 联通".as_bytes()).unwrap()["ip"],"203.0.113.7");
        assert_eq!(parse_ip_probe("ipsb",br#"{"ip":"2001:db8::1","country":"CN","isp":"test"}"#).unwrap()["geo"],"CN test");
        assert!(parse_ip_probe("ipify",br#"{"ip":"<script>"}"#).is_err());
        assert!(ip_probe_url("http://127.0.0.1").is_none());
        assert!(probe_ip("file:///etc/passwd", None).is_err());
        let stopped = probe_ip("ipify", Some("http://127.0.0.1:1")).unwrap();
        assert_eq!(stopped["ok"], false);
        assert_eq!(stopped["via"], "proxy");
        assert_eq!(stopped["error"], "核心代理未运行");
        let timed_out = ip_probe_result("ipify", b"", b"curl: (28) Operation timed out", false, "direct");
        assert_eq!(timed_out["ok"], false);
        assert_eq!(timed_out["via"], "direct");
        assert!(timed_out["error"].as_str().unwrap().contains("IP 查询失败或超时"));
        let bad_resp = ip_probe_result("ipify", br#"{"ip":"<script>"}"#, b"", true, "proxy");
        assert_eq!(bad_resp["ok"], false);
        assert_eq!(bad_resp["via"], "proxy");
        assert_eq!(bad_resp["error"], "IP 服务返回了无效地址");
    }

    #[test] fn sanitize_log_line_redacts_multiple_secrets() {
        let line = "Authorization: Bearer tok1 then Bearer tok2 url?token=abc&token=def&password=p1&password=p2";
        let out = sanitize_log_line(line);
        for leak in ["tok1", "tok2", "abc", "def", "p1", "p2"] {
            assert!(!out.contains(leak), "leaked {leak} in {out}");
        }
    }
}
