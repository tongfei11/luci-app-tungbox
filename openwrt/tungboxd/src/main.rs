mod clash;
mod config;
mod core_mgr;
mod core_update;
mod generator;
mod nftables;
mod network;
mod rpc;
mod rulesets;
mod state;
mod subscription;

use config::AppConfig;
use nftables::render_nftables_ruleset;
use state::{now_unix, DaemonState, SystemApplier};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("help");

    let data_dir = PathBuf::from(arg_value(&args, "--data-dir").unwrap_or("/etc/tungbox"));
    let run_dir = PathBuf::from(arg_value(&args, "--run-dir").unwrap_or("/tmp/tungbox"));
    let socket_path =
        PathBuf::from(arg_value(&args, "--socket").unwrap_or("/tmp/tungbox/tungboxd.sock"));

    match cmd {
        "daemon" => {
            let applier = Arc::new(SystemApplier {
                run_dir: run_dir.clone(),
            });
            let mut st = match DaemonState::load(data_dir, run_dir) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("failed to initialize tungboxd state: {e}");
                    std::process::exit(1);
                }
            };
            let _ = std::fs::remove_file(applier.run_dir.join("stopping"));
            if let Err(e) = rulesets::prepare(&st.active_config) {
                eprintln!("rule set initialization warning: {e}");
            }
            if let Err(e) = st.recover_on_boot(applier.as_ref()) {
                eprintln!("boot recovery warning: {e}");
            }
            if let Err(e) = st.restore_runtime(applier.as_ref()) {
                st.degraded_reason = Some(format!("startup recovery failed: {e}"));
            }
            let shared = Arc::new(Mutex::new(st));

            // Background confirmation-timeout watchdog thread with crash-recovery backoff
            let watchdog_state = Arc::clone(&shared);
            let watchdog_applier = Arc::clone(&applier);
            std::thread::spawn(move || {
                let mut consecutive_failures: u32 = 0;
                let mut next_retry_at: u64 = 0;
                loop {
                    std::thread::sleep(Duration::from_secs(2));
                    if let Ok(mut guard) = watchdog_state.lock() {
                        if watchdog_applier.run_dir.join("stopping").exists() {
                            consecutive_failures = 0;
                            continue;
                        }
                        let now = now_unix();
                        guard.check_confirmation_timeout(now, watchdog_applier.as_ref());
                        if !guard.active_config.enabled {
                            consecutive_failures = 0;
                            continue;
                        }
                        if watchdog_applier.core_process_running() {
                            consecutive_failures = 0;
                            continue;
                        }
                        if now < next_retry_at {
                            continue;
                        }
                        guard.push_log("Core exited; restoring active configuration");
                        match guard.restore_runtime(watchdog_applier.as_ref()) {
                            Ok(()) => {
                                consecutive_failures = 0;
                                next_retry_at = 0;
                            }
                            Err(e) => {
                                consecutive_failures += 1;
                                if consecutive_failures >= 5 {
                                    guard.active_config.enabled = false;
                                    let _ = guard
                                        .active_config
                                        .save_atomic(&guard.data_dir.join("config.json"));
                                    guard.degraded_reason = Some(format!(
                                        "core recovery failed {consecutive_failures} times, disabled automatically: {e}"
                                    ));
                                    consecutive_failures = 0;
                                } else {
                                    let backoff = 2u64 << consecutive_failures.min(4);
                                    next_retry_at = now + backoff;
                                    guard.degraded_reason = Some(format!(
                                        "core recovery failed ({consecutive_failures}/5, retry in {backoff}s): {e}"
                                    ));
                                }
                            }
                        }
                    }
                }
            });

            if let Err(e) = rpc::serve_unix_socket(&socket_path, shared, applier) {
                eprintln!("tungboxd unix socket error: {e}");
                std::process::exit(1);
            }
        }
        "nft-preview" => {
            let cfg = AppConfig::load_or_default(&data_dir.join("config.json"))
                .unwrap_or_default();
            println!("{}", render_nftables_ruleset(&cfg));
        }
        "stop" => {
            let _ = std::fs::create_dir_all(&run_dir);
            let _ = std::fs::write(run_dir.join("stopping"), b"1");
            if let Err(error) = (SystemApplier { run_dir }).stop_runtime() {
                eprintln!("stop failed: {error}"); std::process::exit(1);
            }
        }
        _ => {
            println!("tungboxd - TungBox OpenWrt management daemon");
            println!("Usage: tungboxd <daemon|nft-preview|stop> [--data-dir PATH] [--run-dir PATH] [--socket PATH]");
        }
    }
}

fn arg_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
}

#[cfg(test)]
mod tests {
    use super::config::*;
    use super::core_mgr::{parse_singbox_version_output, sanitize_log_line};
    use super::generator::generate_singbox_config;
    use super::nftables::{inspect_flow_offloading, render_nftables_ruleset};
    use super::rpc::{dispatch_rpc, RpcRequest};
    use super::state::{now_unix, DaemonState, DryRunApplier, TaskStatus};
    use super::subscription::{preview_import, reconcile_selections};
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn temp_dirs(tag: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("tungboxd-test-{tag}-{}", now_unix()));
        let _ = std::fs::remove_dir_all(&base);
        (base.join("data"), base.join("run"))
    }

    #[test]
    fn settings_sections_preserve_other_sections_and_secrets() {
        let mut original = AppConfig::default();
        original.core.clash_api_secret = "real-secret".into();
        original.lan_proxy.password = "real-password".into();
        let changed = original.patch_settings("dns", &json!({"local_server":"119.29.29.29"})).unwrap();
        assert_eq!(changed.dns.local_server, "119.29.29.29");
        assert_eq!(changed.tun, original.tun);
        assert_eq!(changed.core, original.core);
        assert_eq!(changed.lan_proxy, original.lan_proxy);
        assert!(original.patch_settings("dns", &json!({"core":{}})).is_err());
        assert!(original.patch_settings("rulesets", &json!({"unknown":"https://example.com/a.srs"})).is_err());
        assert!(original.patch_settings("rulesets", &json!({"geoip-cn":"file:///tmp/a"})).is_err());
    }

    #[test]
    fn old_configs_gain_four_default_rule_sets_and_runtime_references() {
        let cfg: AppConfig = serde_json::from_value(json!({})).unwrap();
        assert_eq!(cfg.rule_set_urls.len(), 4);
        let sb = generate_singbox_config(&cfg, &[]).unwrap();
        assert_eq!(sb["route"]["rule_set"].as_array().unwrap().len(), 4);
        let referenced: Vec<&str> = sb["route"]["rules"].as_array().unwrap().iter()
            .filter_map(|r| r["rule_set"].as_array().and_then(|a| a[0].as_str())).collect();
        assert_eq!(referenced, vec!["geosite-private", "geosite-cn", "geosite-geolocation-!cn", "geoip-cn"]);
        for tag in cfg.rule_set_urls.keys() {
            assert!(sb["route"]["rules"].as_array().unwrap().iter().any(|r| r["rule_set"] == json!([tag])));
        }
    }

    #[test]
    fn default_config_uses_router_safe_defaults() {
        let cfg = AppConfig::default();
        assert!(!cfg.enabled);
        assert!(!cfg.lan_proxy.enabled);
        assert!(!cfg.is_lan_proxy_effective());
        assert_eq!(cfg.tun.mtu, 1500);
        assert_eq!(cfg.dns.strategy, "prefer_ipv4");
        assert_eq!(cfg.dns_mode, DnsMode::Fakeip);
        assert_eq!(cfg.default_device_policy, DevicePolicy::Rule);
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn lan_proxy_depends_on_transparent_proxy() {
        let mut cfg = AppConfig::default();
        cfg.lan_proxy.enabled = true;
        assert!(!cfg.is_lan_proxy_effective());

        let sb_disabled = generate_singbox_config(&cfg, &[]).unwrap();
        let inbounds = sb_disabled["inbounds"].as_array().unwrap();
        assert!(!inbounds.iter().any(|i| i["tag"] == "lan-mixed-in"));

        cfg.enabled = true;
        assert!(cfg.is_lan_proxy_effective());
        let sb_enabled = generate_singbox_config(&cfg, &[]).unwrap();
        let inbounds = sb_enabled["inbounds"].as_array().unwrap();
        assert!(inbounds.iter().any(|i| i["tag"] == "lan-mixed-in"));
    }

    #[test]
    fn device_management_policies_generate_expected_nftables_and_force_proxy_rules() {
        let mut cfg = AppConfig::default();
        cfg.enabled = true;
        cfg.default_device_policy = DevicePolicy::Bypass;
        cfg.lan_proxy.enabled = true;
        cfg.devices = vec![
            DeviceRule {
                mac: "AA-BB-CC-DD-EE-01".to_string(),
                name: "TestPhone".to_string(),
                ipv4: Some("192.168.1.101".to_string()),
                ipv6: None,
                policy: DevicePolicy::Rule,
                outbound_group: None,
            },
            DeviceRule {
                mac: "AA:BB:CC:DD:EE:02".to_string(),
                name: "AppleTV".to_string(),
                ipv4: Some("192.168.1.102".to_string()),
                ipv6: Some("fd00::102".to_string()),
                policy: DevicePolicy::ForceProxy,
                outbound_group: Some("proxy".to_string()),
            },
            DeviceRule {
                mac: "AA:BB:CC:DD:EE:03".to_string(),
                name: "BypassNAS".to_string(),
                ipv4: Some("192.168.1.103".to_string()),
                ipv6: None,
                policy: DevicePolicy::Bypass,
                outbound_group: None,
            },
            DeviceRule {
                mac: "AA:BB:CC:DD:EE:04".to_string(),
                name: "IoTCam".to_string(),
                ipv4: Some("192.168.1.104".to_string()),
                ipv6: None,
                policy: DevicePolicy::Block,
                outbound_group: None,
            },
        ];
        cfg.normalize();

        let nft = render_nftables_ruleset(&cfg);
        assert!(nft.contains("table inet tungbox"));
        assert!(nft.contains("aa:bb:cc:dd:ee:01"));
        assert!(nft.contains("aa:bb:cc:dd:ee:02"));
        assert!(nft.contains("set bypass_macs"));
        assert!(nft.contains("aa:bb:cc:dd:ee:03"));
        assert!(nft.contains("set blocked_macs"));
        assert!(nft.contains("aa:bb:cc:dd:ee:04"));
        assert!(nft.contains("ether saddr @blocked_macs drop"));
        assert!(nft.contains("redirect to :1053"));
        assert!(nft.contains("tcp dport 7890 drop"));

        let sb = generate_singbox_config(&cfg, &[]).unwrap();
        let rules = sb["route"]["rules"].as_array().unwrap();
        assert!(rules.iter().any(|r| {
            r.get("source_ip_cidr")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().any(|x| x == "192.168.1.102/32"))
                .unwrap_or(false)
                && r["outbound"] == "proxy"
        }));
    }

    #[test]
    fn timed_confirmation_timeout_auto_rolls_back_and_boot_recovers() {
        let (data_dir, run_dir) = temp_dirs("rollback");
        let applier = DryRunApplier::default();
        let mut st = DaemonState::load(data_dir.clone(), run_dir.clone()).unwrap();

        let mut next = st.active_config.clone();
        next.enabled = true;
        next.confirm_timeout_sec = 30;

        // First apply enters AwaitingConfirm
        let tx = st
            .apply_candidate(next.clone(), 1, Some("idem-1".to_string()), &applier)
            .unwrap();
        assert_eq!(tx.status, TaskStatus::AwaitingConfirm);
        assert!(st.active_config.enabled);

        // Idempotent retry returns the same task without re-applying
        let tx_dup = st
            .apply_candidate(next, 1, Some("idem-1".to_string()), &applier)
            .unwrap();
        assert_eq!(tx_dup.task_id, tx.task_id);

        // Simulate power loss before confirmation: reload state and run boot recovery
        let mut rebooted = DaemonState::load(data_dir.clone(), run_dir.clone()).unwrap();
        assert!(rebooted.recover_on_boot(&applier).unwrap());
        assert!(!rebooted.active_config.enabled);
        assert_eq!(rebooted.active_config.revision, 1);

        // Now test normal timeout auto-rollback
        let mut next2 = rebooted.active_config.clone();
        next2.enabled = true;
        next2.confirm_timeout_sec = 10;
        let tx2 = rebooted.apply_candidate(next2, 1, None, &applier).unwrap();
        let expired_now = tx2.confirm_deadline.unwrap() + 1;
        let rolled = rebooted
            .check_confirmation_timeout(expired_now, &applier)
            .unwrap();
        assert_eq!(rolled.status, TaskStatus::RolledBack);
        assert!(!rebooted.active_config.enabled);
    }

    #[test]
    fn revision_conflict_and_readonly_rbac_are_enforced() {
        let (data_dir, run_dir) = temp_dirs("rbac");
        let applier = DryRunApplier::default();
        let mut st = DaemonState::load(data_dir, run_dir).unwrap();

        // Read-only account cannot call write method
        let denied = dispatch_rpc(
            RpcRequest {
                method: "set_mode".to_string(),
                params: json!({ "mode": "global" }),
                role: "read".to_string(),
            },
            &mut st,
            &applier,
        );
        assert!(!denied.ok);
        assert!(denied.error.unwrap().contains("permission denied"));

        // Stale revision rejected
        let stale = st.apply_candidate(AppConfig::default(), 99, None, &applier);
        assert!(stale.is_err());
        assert!(stale.unwrap_err().contains("revision conflict"));
    }

    #[test]
    fn clash_yaml_subscription_preview_and_reconcile_work() {
        let yaml = r#"
proxies:
  - name: HK-01
    type: vless
    server: hk.example.com
    port: 443
    uuid: 11111111-1111-1111-1111-111111111111
    tls: true
    servername: hk.example.com
    network: ws
    ws-opts:
      path: /ws
  - name: BadNode
    type: unknown_proto
    server: bad.example.com
    port: 443
"#;
        let preview = preview_import(yaml).unwrap();
        assert_eq!(preview.format, "clash-yaml");
        assert_eq!(preview.node_count, 1);
        assert_eq!(preview.skipped.len(), 1);

        let mut prev = BTreeMap::new();
        prev.insert("proxy".to_string(), "JP-Old".to_string());
        let (updated, notices) = reconcile_selections(&prev, &["HK-01".to_string()]);
        assert_eq!(updated.get("proxy").unwrap(), "HK-01");
        assert_eq!(notices.len(), 1);
    }

    #[test]
    fn flow_offloading_core_tags_and_log_redaction() {
        let report = inspect_flow_offloading("table inet fw4 { flowtable ft { hook ingress priority 0; } }");
        assert!(report.flow_offloading_active);
        assert!(!report.blockers.is_empty());

        let core = parse_singbox_version_output(
            "/usr/bin/sing-box",
            "sing-box version 1.14.2\nTags: with_gvisor, with_quic, with_utls, with_clash_api\n",
        );
        assert!(core.installed);
        assert_eq!(core.version.as_deref(), Some("1.14.2"));
        assert!(core.supports_clash_api);
        assert!(!core.supports_naive);

        let safe = sanitize_log_line("GET https://sub.example.com?token=abc123 Authorization: Bearer supersecret");
        assert!(!safe.contains("abc123"));
        assert!(!safe.contains("supersecret"));
    }

    #[test]
    fn singbox_1_13_has_no_legacy_inbound_sniff_fields() {
        let cfg = AppConfig::default();
        let sb = generate_singbox_config(&cfg, &[]).unwrap();
        let tun = &sb["inbounds"][0];
        assert!(tun.get("sniff").is_none());
        assert!(tun.get("sniff_override_destination").is_none());
        let rules = sb["route"]["rules"].as_array().unwrap();
        assert!(rules.iter().any(|r| r.get("action") == Some(&json!("sniff"))));
    }

    #[test]
    fn first_subscription_auto_selects_offline_nodes_and_device_edit_saves_when_stopped() {
        let (data_dir, run_dir) = temp_dirs("sub-and-dev");
        let applier = DryRunApplier::default();
        let mut st = DaemonState::load(data_dir, run_dir).unwrap();

        let yaml = "proxies:\n  - name: JP-01\n    type: shadowsocks\n    server: 1.1.1.1\n    port: 443\n    cipher: aes-128-gcm\n    password: pass\n";
        let imp = dispatch_rpc(
            RpcRequest {
                method: "import_subscription".to_string(),
                params: json!({ "name": "Demo", "source_type": "text", "content": yaml, "url": "" }),
                role: "write".to_string(),
            },
            &mut st,
            &applier,
        );
        assert!(imp.ok, "import failed: {:?}", imp.error);
        let imp_data = imp.data.unwrap();
        assert_eq!(imp_data["auto_selected"], true);
        let sub_id = imp_data["subscription"]["id"].as_str().unwrap().to_string();

        // Even with enabled == false, list_proxies returns nodes from active subscription
        let proxies = dispatch_rpc(
            RpcRequest {
                method: "list_proxies".to_string(),
                params: json!({}),
                role: "read".to_string(),
            },
            &mut st,
            &applier,
        );
        assert!(proxies.ok);
        let p_data = proxies.data.unwrap();
        assert_eq!(p_data["proxies"]["proxy"]["now"], "JP-01");

        // Editing device policy while service is stopped commits immediately (no confirmation hang)
        let mut next = st.active_config.clone();
        next.devices.push(DeviceRule {
            mac: "aa:bb:cc:dd:ee:ff".to_string(),
            name: "MacBook".to_string(),
            ipv4: Some("192.168.1.50".to_string()),
            ipv6: None,
            policy: DevicePolicy::ForceProxy,
            outbound_group: None,
        });
        let tx = st.apply_candidate(next, 1, None, &applier).unwrap();
        assert_eq!(tx.status, TaskStatus::Succeeded);
        assert_eq!(st.active_config.devices.len(), 1);

        // Update and delete subscription
        let upd = dispatch_rpc(
            RpcRequest {
                method: "update_subscription".to_string(),
                params: json!({ "id": sub_id, "name": "DemoRenamed", "url": "" }),
                role: "write".to_string(),
            },
            &mut st,
            &applier,
        );
        assert!(upd.ok);
        let del = dispatch_rpc(
            RpcRequest {
                method: "delete_subscription".to_string(),
                params: json!({ "id": sub_id }),
                role: "write".to_string(),
            },
            &mut st,
            &applier,
        );
        assert!(del.ok);
        assert!(st.active_config.active_subscription.is_none());
    }
}
