//! Field-level conversion tests. Every converted outbound is fed to `sing-box check`.
//!
//! Set `TUNGBOX_SINGBOX_CHECK_SSH` (for example `-p 2223 root@127.0.0.1`) to validate on a remote
//! sing-box, or put a local `sing-box` binary on PATH. Without either the check step is skipped
//! with a notice, unless `TUNGBOX_REQUIRE_SINGBOX_CHECK=1` is set, which turns the skip into a failure.
use super::*;
use crate::subscription::preview_import;
use std::io::Write;
use std::process::{Command, Stdio};

const CERT_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIBYzCCAQqgAwIBAgIUKG7A1wP1M61+FMPCNvF78z0AxGAwCgYIKoZIzj0EAwIw\nFzEVMBMGA1UEAwwMdGVzdC5pbnZhbGlkMCAXDTI2MTIwNDA2MjU0MFoYDzIxMjYx\nMTEwMDYyNTQwWjAXMRUwEwYDVQQDDAx0ZXN0LmludmFsaWQwWTATBgcqhkjOPQIB\nBggqhkjOPQMBBwNCAARHTwsK81bci8i8UZEzOnQpvWijV1cQn0tTqA4s9t7SAOFm\n/25ED3PgX1k9oU2aaY5qmzgBwN9hetazHDh21t4iozIwMDAdBgNVHQ4EFgQUrrWp\nnkkAygi03yTO64UUyGXtCkowDwYDVR0TAQH/BAUwAwEB/zAKBggqhkjOPQQDAgNH\nADBEAiBgAWMm8IYZ5O6K5+JmuRKKpB+bFGy7LFBS8GPREswWIgIgUSm4hJIq0Fbq\nq4kndWNK3hgb0hfW7R5N7Rb4cU3byRY=\n-----END CERTIFICATE-----\n";
const KEY_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgf175oim2W3AQPpmG\nR/4TGoR9UrgtIQZ4kpb4GRSB3oehRANCAARHTwsK81bci8i8UZEzOnQpvWijV1cQ\nn0tTqA4s9t7SAOFm/25ED3PgX1k9oU2aaY5qmzgBwN9hetazHDh21t4i\n-----END PRIVATE KEY-----\n";
const ECH_BODY: &str = "AET+DQBAAAAgACDiP+GTD08lPySbCwcYWwPDT6grT3Vl9ZBeaqz+PbN2GQAMAAEAAQABAAIAAQADAAlhLmV4YW1wbGUAAA==";
const REALITY_KEY: &str = "jNXHt1yRo0vDuchQlIP6Z0ZvjT3KtzVI-T4E7RoLJS0";
const UUID: &str = "b831381d-6324-4d53-ad4f-8cda48b30811";
const SS2022_KEY_16: &str = "AAAAAAAAAAAAAAAAAAAAAA==";
const SS2022_KEY_32: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

static CHECK_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn run_singbox_check(config: &Value) -> Option<Result<(), String>> {
    let _guard = CHECK_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut command = if let Ok(args) = std::env::var("TUNGBOX_SINGBOX_CHECK_SSH") {
        let mut cmd = Command::new("ssh");
        cmd.args(["-o", "ConnectTimeout=8", "-o", "ControlMaster=auto", "-o", "ControlPath=/tmp/tungbox-check-%C", "-o", "ControlPersist=20"]);
        cmd.args(args.split_whitespace());
        cmd.arg("f=$(mktemp /tmp/tungbox-check.XXXXXX) && cat >$f && sing-box check -c $f 2>&1; rc=$?; rm -f $f; exit $rc");
        cmd
    } else if Command::new("sing-box").arg("version").output().is_ok() {
        let mut cmd = Command::new("sh");
        cmd.arg("-c");
        cmd.arg("f=$(mktemp) && cat >$f && sing-box check -c $f 2>&1; rc=$?; rm -f $f; exit $rc");
        cmd
    } else {
        return None;
    };
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    child.stdin.take()?.write_all(config.to_string().as_bytes()).ok()?;
    let output = child.wait_with_output().ok()?;
    if output.status.success() {
        return Some(Ok(()));
    }
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    Some(Err(text.chars().take(400).collect()))
}

fn assert_singbox_accepts(outbound: &Value) {
    let config = json!({ "log": { "level": "error" }, "outbounds": [outbound] });
    match run_singbox_check(&config) {
        Some(Ok(())) => {}
        Some(Err(err)) => panic!("sing-box check rejected {}: {err}", outbound["tag"]),
        None => {
            assert!(
                std::env::var("TUNGBOX_REQUIRE_SINGBOX_CHECK").is_err(),
                "TUNGBOX_REQUIRE_SINGBOX_CHECK is set but no sing-box is reachable"
            );
            eprintln!("SKIPPED sing-box check for {}", outbound["tag"]);
        }
    }
}

fn convert_value(proxy: Value) -> Result<Value, String> {
    let obj = proxy.as_object().expect("proxy object").clone();
    let raw_type = obj.get("type").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
    convert_clash_proxy(&obj, "n", &raw_type, None).map(|(_, value)| value)
}

fn convert_yaml(proxy: &str) -> Result<Value, String> {
    convert_value(serde_yaml::from_str(proxy).expect("valid test YAML"))
}

/// Convert, then require sing-box to accept the result.
fn ok(proxy: &str) -> Value {
    let outbound = convert_yaml(proxy).unwrap_or_else(|err| panic!("conversion failed: {err}\n{proxy}"));
    assert_singbox_accepts(&outbound);
    outbound
}

fn ok_value(proxy: Value) -> Value {
    let outbound = convert_value(proxy).unwrap_or_else(|err| panic!("conversion failed: {err}"));
    assert_singbox_accepts(&outbound);
    outbound
}

fn rejected(proxy: &str) -> String {
    convert_yaml(proxy).expect_err(proxy)
}

#[test]
fn shadowsocks_fields() {
    for method in SS_METHODS {
        let key = if method.contains("aes-256") || method.contains("chacha20") && method.starts_with("2022") {
            SS2022_KEY_32
        } else {
            SS2022_KEY_16
        };
        let password = if method.starts_with("2022") { key } else { "pw" };
        let out = ok(&format!("{{name: n, type: ss, server: s.example, port: 8388, cipher: {method}, password: '{password}'}}"));
        assert_eq!(out["method"], *method);
        assert_eq!(out["server"], "s.example");
        assert_eq!(out["server_port"], 8388);
    }
    for method in ["aes-128-ccm", "chacha8-ietf-poly1305", "aegis-128l", "lea-128-gcm", "aes-128-gcm-siv"] {
        let err = rejected(&format!("{{name: n, type: ss, server: s, port: 1, cipher: {method}, password: p}}"));
        assert!(err.contains("unsupported Shadowsocks cipher"), "{err}");
    }
    assert!(rejected("{name: n, type: ss, server: s, port: 1, password: p}").contains("missing Shadowsocks cipher"));

    let uot = ok("{name: n, type: ss, server: s.example, port: 1, cipher: aes-128-gcm, password: p, udp-over-tcp: true, smux: {enabled: true}}");
    assert_eq!(uot["udp_over_tcp"], json!({"enabled": true, "version": 1}));
    assert!(uot.get("multiplex").is_none(), "UoT and multiplex must not be combined");
    let uot2 = ok("{name: n, type: ss, server: s.example, port: 1, cipher: aes-128-gcm, password: p, udp-over-tcp: true, udp-over-tcp-version: 2}");
    assert_eq!(uot2["udp_over_tcp"], json!({"enabled": true, "version": 2}));

    let obfs = ok("{name: n, type: ss, server: s.example, port: 1, cipher: aes-128-gcm, password: p, plugin: obfs, plugin-opts: {mode: tls, host: o.example}}");
    assert_eq!((obfs["plugin"].as_str(), obfs["plugin_opts"].as_str()), (Some("obfs-local"), Some("obfs=tls;obfs-host=o.example")));
    let v2ray = ok("{name: n, type: ss, server: s.example, port: 1, cipher: aes-128-gcm, password: p, plugin: v2ray-plugin, plugin-opts: {mode: websocket, tls: true, host: v.example, path: /p}}");
    assert_eq!(v2ray["plugin_opts"], "mode=websocket;tls;host=v.example;path=/p");
    for plugin in ["shadow-tls", "restls", "kcptun", "gost-plugin", "jls"] {
        let err = rejected(&format!("{{name: n, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p, plugin: {plugin}}}"));
        assert!(err.contains("unsupported Shadowsocks plugin"), "{err}");
    }
    let tcp_only = ok("{name: n, type: ss, server: s.example, port: 1, cipher: aes-128-gcm, password: p, udp: false}");
    assert_eq!(tcp_only["network"], "tcp");
}

#[test]
fn vmess_fields() {
    for cipher in VMESS_SECURITY {
        let out = ok(&format!("{{name: n, type: vmess, server: v.example, port: 443, uuid: {UUID}, alterId: 1, cipher: {cipher}}}"));
        assert_eq!(out["security"], *cipher);
        assert_eq!(out["alter_id"], 1);
    }
    assert!(rejected(&format!("{{name: n, type: vmess, server: v, port: 1, uuid: {UUID}, cipher: aes-128-ctr}}")).contains("unsupported VMess cipher"));
    let out = ok(&format!("{{name: n, type: vmess, server: v.example, port: 443, uuid: {UUID}, global-padding: true, authenticated-length: true, packet-encoding: packetaddr, udp: false, smux: {{enabled: true, protocol: yamux, max-connections: 2, min-streams: 4, padding: true}}}}"));
    assert_eq!(out["global_padding"], true);
    assert_eq!(out["authenticated_length"], true);
    assert_eq!(out["packet_encoding"], "packetaddr");
    assert_eq!(out["network"], "tcp");
    assert_eq!(out["multiplex"], json!({"enabled": true, "protocol": "yamux", "max_connections": 2, "min_streams": 4, "padding": true}));
    let xudp = ok(&format!("{{name: n, type: vmess, server: v.example, port: 443, uuid: {UUID}, xudp: true}}"));
    assert_eq!(xudp["packet_encoding"], "xudp");
    for network in ["mkcp", "mekya", "kcp", "quic"] {
        let err = rejected(&format!("{{name: n, type: vmess, server: v, port: 1, uuid: {UUID}, network: {network}}}"));
        assert!(err.contains("unsupported transport"), "{err}");
    }
    let tlsmirror = rejected(&format!("{{name: n, type: vmess, server: v, port: 1, uuid: {UUID}, tls: true, tlsmirror-opts: {{primary-key: xxxx}}}}"));
    assert!(tlsmirror.contains("tlsmirror-opts is not supported"), "{tlsmirror}");
}

#[test]
fn vless_fields_and_reality() {
    let vision = ok(&format!("{{name: n, type: vless, server: v.example, port: 443, uuid: {UUID}, flow: xtls-rprx-vision, tls: true, servername: v.example, packet-encoding: xudp, smux: {{enabled: true}}}}"));
    assert_eq!(vision["flow"], "xtls-rprx-vision");
    assert_eq!(vision["packet_encoding"], "xudp");
    assert!(vision.get("multiplex").is_none());
    for flow in ["xtls-rprx-vision-udp443", "xtls-rprx-origin"] {
        let err = rejected(&format!("{{name: n, type: vless, server: v, port: 1, uuid: {UUID}, flow: {flow}}}"));
        assert!(err.contains("unsupported VLESS flow"), "{err}");
    }
    assert!(rejected(&format!("{{name: n, type: vless, server: v, port: 1, uuid: {UUID}, encryption: 'mlkem768x25519plus.native.0rtt.x'}}")).contains("encryption"));
    let plain_enc = ok(&format!("{{name: n, type: vless, server: v.example, port: 1, uuid: {UUID}, encryption: '', packet-encoding: packetaddr}}"));
    assert_eq!(plain_enc["packet_encoding"], "packetaddr");

    let reality = ok(&format!("{{name: n, type: vless, server: v.example, port: 443, uuid: {UUID}, tls: true, reality-opts: {{public-key: {REALITY_KEY}, short-id: abcd}}}}"));
    assert_eq!(reality["tls"]["reality"], json!({"enabled": true, "public_key": REALITY_KEY, "short_id": "abcd"}));
    assert_eq!(reality["tls"]["server_name"], "v.example");
    assert_eq!(reality["tls"]["utls"]["fingerprint"], "chrome");
    let ios = ok(&format!("{{name: n, type: vless, server: v.example, port: 443, uuid: {UUID}, tls: true, client-fingerprint: iOS}}"));
    assert_eq!(ios["tls"]["utls"]["fingerprint"], "ios");
    let bogus = ok(&format!("{{name: n, type: vless, server: v.example, port: 443, uuid: {UUID}, tls: true, client-fingerprint: nonsense}}"));
    assert!(bogus["tls"].get("utls").is_none());
    for fingerprint in UTLS_FINGERPRINTS {
        let out = ok(&format!("{{name: n, type: vless, server: v.example, port: 443, uuid: {UUID}, tls: true, client-fingerprint: {fingerprint}}}"));
        assert_eq!(out["tls"]["utls"]["fingerprint"], *fingerprint);
    }
    let xhttp = rejected(&format!("{{name: n, type: vless, server: v, port: 1, uuid: {UUID}, tls: true, network: xhttp}}"));
    assert!(xhttp.contains("unsupported transport 'xhttp'"), "{xhttp}");
}

#[test]
fn transports() {
    let base = format!("type: vless, server: v.example, port: 443, uuid: {UUID}, tls: true");
    let ws = ok(&format!("{{name: n, {base}, network: ws, ws-opts: {{path: /w, headers: {{Host: h.example, X-A: b}}, max-early-data: 2048, early-data-header-name: Sec-WebSocket-Protocol}}}}"));
    assert_eq!(ws["transport"], json!({"type": "ws", "path": "/w", "headers": {"Host": "h.example", "X-A": "b"}, "max_early_data": 2048, "early_data_header_name": "Sec-WebSocket-Protocol"}));
    let upgrade = ok(&format!("{{name: n, {base}, network: ws, ws-opts: {{path: /u, headers: {{Host: h.example, X-A: b}}, v2ray-http-upgrade: true}}}}"));
    assert_eq!(upgrade["transport"], json!({"type": "httpupgrade", "path": "/u", "host": "h.example", "headers": {"X-A": "b"}}));
    let httpupgrade = ok(&format!("{{name: n, {base}, network: httpupgrade, httpupgrade-opts: {{path: /u, headers: {{Host: h.example}}}}}}"));
    assert_eq!(httpupgrade["transport"], json!({"type": "httpupgrade", "path": "/u", "host": "h.example"}));
    let grpc = ok(&format!("{{name: n, {base}, network: grpc, grpc-opts: {{grpc-service-name: svc, ping-interval: 30}}}}"));
    assert_eq!(grpc["transport"], json!({"type": "grpc", "service_name": "svc", "idle_timeout": "30s"}));
    let h2 = ok(&format!("{{name: n, {base}, network: h2, h2-opts: {{host: [a.example, b.example], path: /h}}}}"));
    assert_eq!(h2["transport"], json!({"type": "http", "host": ["a.example", "b.example"], "path": "/h"}));
    let http = ok(&format!("{{name: n, {base}, network: http, http-opts: {{method: POST, path: [/a, /b], headers: {{Host: [x.example], X-T: [y]}}}}}}"));
    assert_eq!(http["transport"], json!({"type": "http", "method": "POST", "path": "/a", "host": ["x.example"], "headers": {"X-T": ["y"]}}));
    let tcp = ok(&format!("{{name: n, {base}, network: tcp}}"));
    assert!(tcp.get("transport").is_none());
    let trojan_ws = ok("{name: n, type: trojan, server: t.example, port: 443, password: p, network: ws, ws-opts: {path: /t}}");
    assert_eq!(trojan_ws["transport"]["type"], "ws");
}

#[test]
fn trojan_and_tls_fields() {
    let base = "type: trojan, server: t.example, port: 443, password: p";
    let out = ok(&format!("{{name: n, {base}, sni: sni.example, alpn: [h2, http/1.1], skip-cert-verify: true, tfo: true, mptcp: true, udp: false}}"));
    assert_eq!(out["tls"], json!({"enabled": true, "server_name": "sni.example", "insecure": true, "alpn": ["h2", "http/1.1"]}));
    assert_eq!((out["tcp_fast_open"].as_bool(), out["tcp_multi_path"].as_bool(), out["network"].as_str()), (Some(true), Some(true), Some("tcp")));
    let ech = ok(&format!("{{name: n, {base}, sni: sni.example, ech-opts: {{enable: true, config: {ECH_BODY}, query-server-name: q.example}}}}"));
    assert_eq!(ech["tls"]["ech"]["enabled"], true);
    assert_eq!(ech["tls"]["ech"]["query_server_name"], "q.example");
    assert_eq!(ech["tls"]["ech"]["config"][0], "-----BEGIN ECH CONFIGS-----");
    assert_eq!(ech["tls"]["ech"]["config"].as_array().unwrap().last().unwrap(), "-----END ECH CONFIGS-----");
    let dns_ech = ok(&format!("{{name: n, {base}, sni: sni.example, ech-opts: {{enable: true}}}}"));
    assert_eq!(dns_ech["tls"]["ech"], json!({"enabled": true}));
    let disabled_ech = ok(&format!("{{name: n, {base}, ech-opts: {{enable: false, config: {ECH_BODY}}}}}"));
    assert!(disabled_ech["tls"].get("ech").is_none());
    assert!(rejected(&format!("{{name: n, {base}, ech-opts: {{enable: true, config: '!!!'}}}}")).contains("invalid ECH config"));

    let mtls = ok_value(json!({"name": "n", "type": "trojan", "server": "t.example", "port": 443, "password": "p", "certificate": CERT_PEM, "private-key": KEY_PEM}));
    assert_eq!(mtls["tls"]["client_certificate"][0], "-----BEGIN CERTIFICATE-----");
    assert_eq!(mtls["tls"]["client_key"][0], "-----BEGIN PRIVATE KEY-----");
    assert!(rejected(&format!("{{name: n, {base}, certificate: /etc/ssl/c.pem, private-key: /etc/ssl/k.pem}}")).contains("file paths are not supported"));
    let half = convert_value(json!({"name": "n", "type": "trojan", "server": "t", "port": 1, "password": "p", "certificate": CERT_PEM})).unwrap_err();
    assert!(half.contains("requires both"), "{half}");

    assert!(rejected(&format!("{{name: n, {base}, ss-opts: {{enabled: true, method: aes-128-gcm, password: x}}}}")).contains("ss-opts"));
    ok(&format!("{{name: n, {base}, ss-opts: {{enabled: false}}}}"));
    for key in UNSUPPORTED_TLS_WRAPPERS {
        let err = rejected(&format!("{{name: n, {base}, {key}: {{password: x}}}}"));
        assert!(err.contains(key), "{err}");
    }
    let pinned = rejected(&format!("{{name: n, {base}, skip-cert-verify: true, fingerprint: 'AA:BB'}}"));
    assert!(pinned.contains("fingerprint pinning"), "{pinned}");
    let name_verify = ok(&format!("{{name: n, {base}, name-cert-verify: other.example}}"));
    assert!(name_verify["tls"].get("name_cert_verify").is_none());

    let mux = ok(&format!("{{name: n, {base}, smux: {{enabled: true, protocol: h2mux, max-streams: 8, brutal-opts: {{enabled: true, up: 50, down: '100 Mbps'}}}}}}"));
    assert_eq!(mux["multiplex"], json!({"enabled": true, "protocol": "h2mux", "max_streams": 8, "brutal": {"enabled": true, "up_mbps": 50, "down_mbps": 100}}));
    let dead_mux = ok(&format!("{{name: n, {base}, smux: {{enabled: false, protocol: smux}}}}"));
    assert!(dead_mux.get("multiplex").is_none());
}

#[test]
fn dial_fields_that_would_bypass_routing_are_dropped_or_rejected() {
    let base = "type: trojan, server: t.example, port: 443, password: p";
    let out = ok(&format!("{{name: n, {base}, interface-name: eth0, routing-mark: 1234, ip-version: ipv4}}"));
    for key in ["bind_interface", "routing_mark", "detour", "domain_resolver", "domain_strategy", "inet4_bind_address"] {
        assert!(out.get(key).is_none(), "{key} must not be emitted");
    }
    assert!(rejected(&format!("{{name: n, {base}, dialer-proxy: other}}")).contains("dialer-proxy"));
}

#[test]
fn hysteria_fields() {
    let base = "type: hysteria, server: h.example, port: 443, sni: h.example, alpn: [h3]";
    let out = ok(&format!("{{name: n, {base}, auth-str: secret, up: '30 Mbps', down: '1 Gbps', obfs: o, recv-window-conn: 12582912, recv-window: 52428800, disable_mtu_discovery: true, ports: '20000-30000', hop-interval: 20, udp: false}}"));
    assert_eq!((out["up_mbps"].as_u64(), out["down_mbps"].as_u64()), (Some(30), Some(1000)));
    assert_eq!(out["auth_str"], "secret");
    assert_eq!(out["obfs"], "o");
    assert_eq!((out["recv_window_conn"].as_u64(), out["recv_window"].as_u64()), (Some(12582912), Some(52428800)));
    assert_eq!(out["disable_mtu_discovery"], true);
    assert_eq!(out["server_ports"], json!(["20000:30000"]));
    assert_eq!(out["hop_interval"], "20s");
    assert_eq!(out["network"], "tcp");
    assert_eq!(out["tls"]["alpn"], json!(["h3"]));
    assert!(out["tls"].get("utls").is_none());
    let base64_auth = ok(&format!("{{name: n, {base}, auth: QUFBQQ==, up: 10, down: 10}}"));
    assert_eq!(base64_auth["auth"], "QUFBQQ==");
    assert!(rejected(&format!("{{name: n, {base}, auth-str: s}}")).contains("up and down"));
    assert!(rejected(&format!("{{name: n, {base}, auth-str: s, up: 10}}")).contains("up and down"));
    assert!(rejected(&format!("{{name: n, {base}, auth-str: s, up: 10, down: 10, protocol: faketcp}}")).contains("protocol"));
}

#[test]
fn hysteria2_fields() {
    let base = "type: hysteria2, server: h.example, port: 443, password: p, sni: h.example";
    let out = ok(&format!("{{name: n, {base}, up: '50 Mbps', down: '200', obfs: salamander, obfs-password: o, ports: '20000-30000,40000', hop-interval: '15-30', alpn: [h3], skip-cert-verify: true}}"));
    assert_eq!((out["up_mbps"].as_u64(), out["down_mbps"].as_u64()), (Some(50), Some(200)));
    assert_eq!(out["obfs"], json!({"type": "salamander", "password": "o"}));
    assert_eq!(out["server_ports"], json!(["20000:30000", "40000:40000"]));
    assert_eq!(out["hop_interval"], "15s");
    assert_eq!(out["tls"]["insecure"], true);
    let ech = ok(&format!("{{name: n, {base}, ech-opts: {{enable: true, config: {ECH_BODY}}}}}"));
    assert_eq!(ech["tls"]["ech"]["enabled"], true);
    assert!(rejected(&format!("{{name: n, {base}, obfs: gecko, obfs-password: o}}")).contains("unsupported hysteria2 obfs"));
    assert!(rejected(&format!("{{name: n, {base}, realm-opts: {{enable: true}}}}")).contains("realm-opts"));
    ok(&format!("{{name: n, {base}, realm-opts: {{enable: false}}, bbr-profile: standard, handshake-timeout: 30}}"));
}

#[test]
fn tuic_fields() {
    let base = format!("type: tuic, server: t.example, port: 443, uuid: {UUID}, password: p, sni: t.example");
    let out = ok(&format!("{{name: n, {base}, congestion-controller: new_reno, udp-relay-mode: quic, reduce-rtt: true, heartbeat-interval: 10000, disable-sni: true, alpn: [h3], udp: false}}"));
    assert_eq!(out["congestion_control"], "new_reno");
    assert_eq!(out["udp_relay_mode"], "quic");
    assert_eq!(out["zero_rtt_handshake"], true);
    assert_eq!(out["heartbeat"], "10000ms");
    assert_eq!(out["tls"]["disable_sni"], true);
    let stream = ok(&format!("{{name: n, {base}, udp-relay-mode: native, udp-over-stream: true}}"));
    assert_eq!(stream["udp_over_stream"], true);
    assert!(stream.get("udp_relay_mode").is_none());
    for control in ["cubic", "new_reno", "bbr"] {
        ok(&format!("{{name: n, {base}, congestion-controller: {control}}}"));
    }
    assert!(rejected(&format!("{{name: n, {base}, congestion-controller: bbr2}}")).contains("congestion controller"));
    assert!(rejected(&format!("{{name: n, {base}, udp-relay-mode: other}}")).contains("udp-relay-mode"));
    assert!(rejected("{name: n, type: tuic, server: t, port: 1, token: TOKEN}").contains("TUIC v4"));
}

#[test]
fn anytls_fields() {
    let out = ok("{name: n, type: anytls, server: a.example, port: 443, password: p, sni: a.example, alpn: [h2], client-fingerprint: Chrome, idle-session-check-interval: 30, idle-session-timeout: '45s', min-idle-session: 2, client-metadata: meta, skip-cert-verify: true}");
    assert_eq!(out["idle_session_check_interval"], "30s");
    assert_eq!(out["idle_session_timeout"], "45s");
    assert_eq!(out["min_idle_session"], 2);
    assert_eq!(out["client_metadata"], "meta");
    assert_eq!(out["tls"]["utls"]["fingerprint"], "chrome");
    let ech = ok(&format!("{{name: n, type: anytls, server: a.example, port: 443, password: p, ech-opts: {{enable: true, config: {ECH_BODY}}}}}"));
    assert_eq!(ech["tls"]["ech"]["enabled"], true);
    assert!(ok("{name: n, type: anytls, server: a.example, port: 443, password: p}").get("client_metadata").is_none());
}

#[test]
fn http_socks_and_naive() {
    let http = ok("{name: n, type: http, server: h.example, port: 8080, username: u, password: p, headers: {X-A: b}}");
    assert_eq!((http["username"].as_str(), http["password"].as_str()), (Some("u"), Some("p")));
    assert_eq!(http["headers"], json!({"X-A": "b"}));
    assert!(http.get("tls").is_none());
    let https = ok("{name: n, type: http, server: h.example, port: 443, tls: true, sni: h.example, skip-cert-verify: true}");
    assert_eq!(https["tls"]["insecure"], true);
    let socks = ok("{name: n, type: socks5, server: s.example, port: 1080, username: u, password: p, udp: false}");
    assert_eq!(socks["type"], "socks");
    assert_eq!(socks["network"], "tcp");
    assert!(socks.get("tls").is_none());
    assert!(rejected("{name: n, type: socks5, server: s, port: 1, tls: true}").contains("SOCKS over TLS"));
    let naive = rejected("{name: n, type: naive, server: n.example, port: 443, username: u, password: p}");
    assert!(naive.contains("naive"), "{naive}");
}

#[test]
fn unknown_types_and_invalid_ports_are_rejected() {
    assert!(rejected("{name: n, type: snell, server: s, port: 1}").contains("unsupported Clash proxy type"));
    assert!(rejected("{name: n, type: ssr, server: s, port: 1}").contains("unsupported Clash proxy type"));
    assert!(rejected("{name: n, type: trojan, server: s, port: 70000, password: p}").contains("invalid port"));
    assert!(rejected("{name: n, type: trojan, port: 443, password: p}").contains("missing server"));
}

fn singbox_json_import(outbound: Value) -> Result<Value, String> {
    let base = json!({"type": "trojan", "tag": "base", "server": "b.example", "server_port": 443, "password": "p"});
    let doc = json!({ "outbounds": [base, outbound, {"type": "direct", "tag": "direct"}] }).to_string();
    let preview = preview_import(&doc)?;
    if let Some(skipped) = preview.skipped.iter().find(|s| s.name == "n") {
        return Err(skipped.reason.clone());
    }
    preview.outbounds.into_iter().find(|o| o["tag"] == "n").ok_or_else(|| "node vanished".to_string())
}

fn with_defaults(outbound: Value) -> Value {
    let mut merged = json!({"tag": "n", "server": "a.example", "server_port": 443});
    merged.as_object_mut().unwrap().extend(outbound.as_object().unwrap().clone());
    merged
}

fn json_ok(outbound: Value) -> Value {
    let imported = singbox_json_import(with_defaults(outbound)).unwrap_or_else(|err| panic!("unexpectedly skipped: {err}"));
    assert_singbox_accepts(&imported);
    imported
}

fn json_skipped(outbound: Value) -> String {
    singbox_json_import(with_defaults(outbound)).expect_err("node should be skipped")
}

#[test]
fn singbox_json_keeps_valid_fields_and_strips_routing_fields() {
    let tls = json!({"enabled": true, "server_name": "a.example", "min_version": "1.2", "max_version": "1.3", "curve_preferences": ["X25519"], "fragment": true, "fragment_fallback_delay": "300ms", "record_fragment": true, "disable_sni": false, "ech": {"enabled": true, "query_server_name": "q.example"}, "utls": {"enabled": true, "fingerprint": "firefox"}});
    let out = json_ok(json!({"type": "trojan", "password": "p", "tls": tls, "connect_timeout": "5s", "tcp_fast_open": true, "tcp_multi_path": true, "tcp_keep_alive": "5m", "tcp_keep_alive_interval": "75s", "disable_tcp_keep_alive": false, "udp_fragment": true,
        "bind_interface": "eth0", "inet4_bind_address": "192.0.2.1", "inet6_bind_address": "2001:db8::1", "routing_mark": 1, "netns": "ns", "network_strategy": "default", "network_type": ["wifi"], "fallback_network_type": ["cellular"], "domain_resolver": "r", "domain_strategy": "ipv4_only"}));
    assert_eq!(out["connect_timeout"], "5s");
    assert_eq!(out["tcp_keep_alive"], "5m");
    assert_eq!(out["tls"]["curve_preferences"], json!(["X25519"]));
    assert_eq!(out["tls"]["fragment"], true);
    assert_eq!(out["tls"]["ech"]["query_server_name"], "q.example");
    for key in ["bind_interface", "inet4_bind_address", "inet6_bind_address", "routing_mark", "netns", "network_strategy", "network_type", "fallback_network_type", "domain_resolver", "domain_strategy"] {
        assert!(out.get(key).is_none(), "{key} must be stripped");
    }
}

#[test]
fn singbox_json_rejects_chains_and_file_paths() {
    assert!(json_skipped(json!({"type": "trojan", "password": "p", "detour": "other"})).contains("detour"));
    for (key, value) in [("certificate_path", json!("/etc/x")), ("client_certificate_path", json!("/etc/x")), ("client_key_path", json!("/etc/x"))] {
        let reason = json_skipped(json!({"type": "trojan", "password": "p", "tls": {"enabled": true, key: value}}));
        assert!(reason.contains("file path"), "{key}: {reason}");
    }
    let ech = json_skipped(json!({"type": "trojan", "password": "p", "tls": {"enabled": true, "ech": {"enabled": true, "config_path": "/etc/ech"}}}));
    assert!(ech.contains("file path"), "{ech}");
}

#[test]
fn singbox_json_drops_conflicting_combinations() {
    let vless = json_ok(json!({"type": "vless", "uuid": UUID, "flow": "xtls-rprx-vision", "multiplex": {"enabled": true}, "tls": {"enabled": true, "server_name": "a.example"}}));
    assert!(vless.get("multiplex").is_none());
    let tuic = json_ok(json!({"type": "tuic", "uuid": UUID, "password": "p", "udp_over_stream": true, "udp_relay_mode": "native", "tls": {"enabled": true, "server_name": "a.example"}}));
    assert!(tuic.get("udp_relay_mode").is_none());
    let ss = json_ok(json!({"type": "shadowsocks", "method": "aes-128-gcm", "password": "p", "udp_over_tcp": {"enabled": true, "version": 2}, "multiplex": {"enabled": true}}));
    assert!(ss.get("multiplex").is_none());
    let mux = json_ok(json!({"type": "trojan", "password": "p", "tls": {"enabled": true}, "multiplex": {"enabled": true, "max_connections": 2, "min_streams": 4, "max_streams": 8}}));
    assert!(mux["multiplex"].get("max_streams").is_none());
    let reality = json_ok(json!({"type": "vless", "uuid": UUID, "tls": {"enabled": true, "server_name": "a.example", "reality": {"enabled": true, "public_key": REALITY_KEY, "short_id": "abcd"}}}));
    assert_eq!(reality["tls"]["utls"]["fingerprint"], "chrome");
}

#[test]
fn singbox_json_skips_nodes_the_kernel_would_refuse() {
    assert!(json_skipped(json!({"type": "naive", "username": "u", "password": "p"})).contains("naive"));
    assert!(json_skipped(json!({"type": "shadowsocks", "method": "aes-128-ccm", "password": "p"})).contains("cipher"));
    assert!(json_skipped(json!({"type": "shadowsocks", "password": "p"})).contains("cipher"));
    assert!(json_skipped(json!({"type": "vmess", "uuid": UUID, "security": "aes-128-ctr"})).contains("VMess cipher"));
    assert!(json_skipped(json!({"type": "vless", "uuid": UUID, "flow": "xtls-rprx-origin"})).contains("VLESS flow"));
    assert!(json_skipped(json!({"type": "hysteria", "auth_str": "p", "tls": {"enabled": true}})).contains("up and down"));
    json_ok(json!({"type": "hysteria", "auth_str": "p", "up": "10 Mbps", "down": "20 Mbps", "tls": {"enabled": true, "server_name": "a.example"}}));
    assert!(json_skipped(json!({"type": "wireguard"})).contains("unsupported outbound type"));
}

#[test]
fn singbox_json_passthrough_of_protocol_fields() {
    json_ok(json!({"type": "hysteria2", "password": "p", "up_mbps": 10, "down_mbps": 20, "obfs": {"type": "salamander", "password": "o"}, "server_ports": ["20000:30000"], "hop_interval": "30s", "brutal_debug": true, "tls": {"enabled": true, "server_name": "a.example"}}));
    json_ok(json!({"type": "anytls", "password": "p", "idle_session_check_interval": "30s", "idle_session_timeout": "30s", "min_idle_session": 1, "client_metadata": "m", "tls": {"enabled": true, "server_name": "a.example"}}));
    json_ok(json!({"type": "socks", "version": "4a", "username": "u", "udp_over_tcp": {"enabled": true}}));
    json_ok(json!({"type": "http", "path": "/p", "headers": {"A": "b"}, "tls": {"enabled": true, "server_name": "a.example"}}));
    json_ok(json!({"type": "vmess", "uuid": UUID, "security": "auto", "alter_id": 0, "global_padding": true, "authenticated_length": true, "packet_encoding": "xudp", "transport": {"type": "grpc", "service_name": "s", "idle_timeout": "15s", "ping_timeout": "15s", "permit_without_stream": true}}));
    json_ok(json!({"type": "vmess", "uuid": UUID, "transport": {"type": "quic"}, "tls": {"enabled": true, "server_name": "a.example"}}));
}

#[test]
fn singbox_check_harness_rejects_invalid_outbounds() {
    let bad = json!({"log": {"level": "error"}, "outbounds": [{"type": "shadowsocks", "tag": "bad", "server": "s", "server_port": 1, "method": "aes-128-ccm", "password": "p"}]});
    match run_singbox_check(&bad) {
        Some(result) => assert!(result.is_err(), "harness must fail on an unknown cipher"),
        None => assert!(std::env::var("TUNGBOX_REQUIRE_SINGBOX_CHECK").is_err()),
    }
}

/// Every field below is copied unchanged from a sing-box JSON subscription and must survive import.
#[test]
fn singbox_json_passthrough_matrix() {
    let tls = |extra: Value| {
        let mut base = json!({"enabled": true, "server_name": "a.example"});
        base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        base
    };
    let cert: Vec<&str> = CERT_PEM.lines().collect();
    let key: Vec<&str> = KEY_PEM.lines().collect();
    let cases = vec![
        json!({"type": "trojan", "password": "p", "tls": tls(json!({"disable_sni": true, "insecure": true, "alpn": ["h2", "http/1.1"], "min_version": "1.2", "max_version": "1.3", "cipher_suites": ["TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256"], "curve_preferences": ["P256", "X25519"], "certificate_public_key_sha256": ["AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="]}))}),
        json!({"type": "trojan", "password": "p", "tls": tls(json!({"certificate": cert, "client_certificate": cert, "client_key": key, "fragment": true, "fragment_fallback_delay": "500ms", "record_fragment": true, "kernel_tx": true, "kernel_rx": true}))}),
        json!({"type": "trojan", "password": "p", "tls": tls(json!({"ech": {"enabled": true, "config": ["-----BEGIN ECH CONFIGS-----", ECH_BODY, "-----END ECH CONFIGS-----"], "query_server_name": "q.example"}, "utls": {"enabled": true, "fingerprint": "randomized"}}))}),
        json!({"type": "vless", "uuid": UUID, "tls": tls(json!({"reality": {"enabled": true, "public_key": REALITY_KEY, "short_id": "abcd"}, "utls": {"enabled": true, "fingerprint": "safari"}}))}),
        json!({"type": "trojan", "password": "p", "tls": tls(json!({})), "reuse_addr": true, "bind_address_no_port": true, "connect_timeout": "10s", "tcp_fast_open": true, "tcp_multi_path": true, "disable_tcp_keep_alive": true, "udp_fragment": true, "fallback_delay": "300ms"}),
        json!({"type": "trojan", "password": "p", "tls": tls(json!({})), "tcp_keep_alive": "5m", "tcp_keep_alive_interval": "75s", "network": "tcp"}),
        json!({"type": "trojan", "password": "p", "tls": tls(json!({})), "multiplex": {"enabled": true, "protocol": "smux", "max_connections": 4, "min_streams": 4, "padding": true, "brutal": {"enabled": true, "up_mbps": 50, "down_mbps": 100}}}),
        json!({"type": "trojan", "password": "p", "tls": tls(json!({})), "multiplex": {"enabled": true, "protocol": "yamux", "max_streams": 16}}),
        json!({"type": "trojan", "password": "p", "tls": tls(json!({})), "transport": {"type": "http", "host": ["h.example"], "path": "/p", "method": "GET", "headers": {"A": ["b"]}, "idle_timeout": "15s", "ping_timeout": "15s"}}),
        json!({"type": "trojan", "password": "p", "tls": tls(json!({})), "transport": {"type": "ws", "path": "/w", "headers": {"Host": "h.example"}, "max_early_data": 2048, "early_data_header_name": "Sec-WebSocket-Protocol"}}),
        json!({"type": "trojan", "password": "p", "tls": tls(json!({})), "transport": {"type": "grpc", "service_name": "s", "idle_timeout": "15s", "ping_timeout": "15s", "permit_without_stream": true}}),
        json!({"type": "trojan", "password": "p", "tls": tls(json!({})), "transport": {"type": "httpupgrade", "host": "h.example", "path": "/u", "headers": {"A": "b"}}}),
        json!({"type": "shadowsocks", "method": "2022-blake3-aes-128-gcm", "password": SS2022_KEY_16, "network": "tcp", "plugin": "obfs-local", "plugin_opts": "obfs=tls;obfs-host=o.example", "udp_over_tcp": {"enabled": true, "version": 2}}),
        json!({"type": "vmess", "uuid": UUID, "security": "chacha20-poly1305", "alter_id": 0, "global_padding": true, "authenticated_length": true, "packet_encoding": "packetaddr", "network": "udp", "multiplex": {"enabled": true}}),
        json!({"type": "vless", "uuid": UUID, "flow": "xtls-rprx-vision", "packet_encoding": "xudp", "network": "tcp", "tls": tls(json!({}))}),
        json!({"type": "trojan", "password": "p", "network": "udp", "tls": tls(json!({}))}),
        json!({"type": "hysteria", "auth": "QUFBQQ==", "up_mbps": 10, "down_mbps": 20, "obfs": "o", "recv_window_conn": 1000000, "recv_window": 2000000, "disable_mtu_discovery": true, "server_ports": ["20000:30000"], "hop_interval": "30s", "network": "tcp", "tls": tls(json!({}))}),
        json!({"type": "hysteria", "auth_str": "p", "up": "10 Mbps", "down": "20 Mbps", "tls": tls(json!({}))}),
        json!({"type": "hysteria2", "password": "p", "up_mbps": 10, "down_mbps": 20, "obfs": {"type": "salamander", "password": "o"}, "server_ports": ["20000:30000"], "hop_interval": "30s", "brutal_debug": true, "network": "tcp", "tls": tls(json!({}))}),
        json!({"type": "tuic", "uuid": UUID, "password": "p", "congestion_control": "new_reno", "udp_relay_mode": "quic", "zero_rtt_handshake": true, "heartbeat": "10s", "network": "tcp", "tls": tls(json!({}))}),
        json!({"type": "tuic", "uuid": UUID, "password": "p", "udp_over_stream": true, "tls": tls(json!({}))}),
        json!({"type": "anytls", "password": "p", "idle_session_check_interval": "30s", "idle_session_timeout": "30s", "min_idle_session": 1, "client_metadata": "m", "tls": tls(json!({}))}),
        json!({"type": "http", "username": "u", "password": "p", "path": "/p", "headers": {"A": "b"}, "tls": tls(json!({}))}),
        json!({"type": "socks", "version": "4a", "username": "u", "password": "p", "network": "tcp", "udp_over_tcp": {"enabled": true, "version": 2}}),
    ];
    for case in cases {
        let imported = json_ok(case.clone());
        for (key, value) in case.as_object().unwrap() {
            assert_eq!(imported.get(key), Some(value), "{key} must be preserved for {}", case["type"]);
        }
    }
}
