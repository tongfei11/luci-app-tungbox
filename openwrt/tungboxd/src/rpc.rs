use crate::config::AppConfig;
use crate::core_mgr::{
    clash_api_get_json, clash_api_node_delay, clash_api_select_node, clash_api_set_mode,
    inspect_core, measure_tcp_delay,
};
use crate::state::{now_unix, DaemonState, RuntimeApplier};
use crate::subscription::{
    delete_subscription, fetch_url_proxy_first, list_subscriptions, load_subscription_meta,
    load_subscription_outbounds, preview_import, reconcile_selections, save_subscription,
    save_subscription_meta, SubscriptionMeta,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Debug, Deserialize)]
pub struct RpcRequest {
    pub method: String,
    #[serde(default)]
    pub params: Value,
    /// Caller permission passed by rpcd/ucode bridge ("read" | "write")
    #[serde(default = "default_read_role")]
    pub role: String,
}

fn default_read_role() -> String {
    "read".to_string()
}

#[derive(Debug, Serialize)]
pub struct RpcResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl RpcResponse {
    pub fn ok(data: Value) -> Self {
        Self {
            ok: true,
            data: Some(data),
            error: None,
        }
    }
    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            data: None,
            error: Some(msg.into()),
        }
    }
}

fn requires_write_role(method: &str) -> bool {
    !matches!(
        method,
        "status"
            | "get_config"
            | "list_rule_sets"
            | "preview_rule_set"
            | "get_custom_rule_set"
            | "download_rule_set"
            | "get_task"
            | "list_subscriptions"
            | "preview_subscription"
            | "list_proxies"
            | "test_nodes"
            | "list_connections"
            | "list_logs"
            | "core_info"
            | "check_site"
            | "probe_ip"
    )
}

pub fn dispatch_rpc(
    req: RpcRequest,
    state: &mut DaemonState,
    applier: &dyn RuntimeApplier,
) -> RpcResponse {
    if requires_write_role(&req.method) && req.role != "write" {
        return RpcResponse::err(format!(
            "permission denied: method '{}' requires write role",
            req.method
        ));
    }

    match req.method.as_str() {
        "status" => {
            let pending = req_pending_task(state);
            let lan_proxy_addr = if state.active_config.is_lan_proxy_effective() {
                crate::network::interface_ipv4(&state.active_config.lan_proxy.interface)
                    .ok()
                    .map(|addr| format!("{}:{}", addr, state.active_config.lan_proxy.port))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            RpcResponse::ok(json!({
                "enabled": state.active_config.enabled,
                "outbound_mode": state.active_config.outbound_mode,
                "dns_mode": state.active_config.dns_mode,
                "active_subscription": state.active_config.active_subscription,
                "lan_proxy_configured": state.active_config.lan_proxy.enabled,
                "lan_proxy_effective": state.active_config.is_lan_proxy_effective(),
                "lan_proxy_addr": lan_proxy_addr,
                "desired_revision": state.desired_config.revision,
                "active_revision": state.active_config.revision,
                "confirmed_revision": state.last_known_good.revision,
                "degraded_reason": state.degraded_reason,
                "pending_task": pending,
                "core": inspect_core(&state.active_config.core.binary_path),
            }))
        }

        "get_config" => RpcResponse::ok(json!({
            "active": state.active_config.redacted(),
            "desired": state.desired_config.redacted(),
            "revision": state.active_config.revision,
        })),

        "save_settings" => {
            let section = req.params["section"].as_str().unwrap_or("");
            let candidate = match state.active_config.patch_settings(section, &req.params["values"]) {
                Ok(c) => c, Err(e) => return RpcResponse::err(e),
            };
            match state.apply_candidate(candidate, req.params["expected_revision"].as_u64().unwrap_or(0), None, applier) {
                Ok(task) => RpcResponse::ok(json!(task)), Err(e) => RpcResponse::err(e),
            }
        }
        "list_rule_sets" => RpcResponse::ok(crate::rulesets::list(&state.active_config)),
        "preview_rule_set" => {
            match crate::rulesets::preview(&state.active_config, req.params["tag"].as_str().unwrap_or(""), req.params["query"].as_str().unwrap_or(""), req.params["offset"].as_u64().unwrap_or(0) as usize) {
                Ok(data) => RpcResponse::ok(data), Err(e) => RpcResponse::err(e),
            }
        }
        "refresh_rule_set" => {
            if state.pending_task_id.is_some() { return RpcResponse::err("请先确认或等待当前网络变更回滚"); }
            match crate::rulesets::ensure(&state.active_config, req.params["tag"].as_str().unwrap_or(""), true) {
                Ok(()) => RpcResponse::ok(json!({"refreshed":true})), Err(e) => RpcResponse::err(e),
            }
        }

        "get_custom_rule_set" => {
            match state.active_config.custom_rule_sets.get(req.params["tag"].as_str().unwrap_or("")) {
                Some(set) => RpcResponse::ok(json!({"tag":req.params["tag"],"content":set.content})),
                None => RpcResponse::err("自定义规则集不存在"),
            }
        }
        "download_rule_set" => match crate::rulesets::download(&state.active_config,req.params["tag"].as_str().unwrap_or("")) {
            Ok(data)=>RpcResponse::ok(data),Err(err)=>RpcResponse::err(err),
        },
        "save_custom_rule_set" | "delete_custom_rule_set" => {
            let tag=req.params["tag"].as_str().unwrap_or("");
            let mut candidate=state.active_config.clone();
            if req.params["expected_revision"].as_u64()!=Some(candidate.revision) {return RpcResponse::err("配置已变化，请刷新页面后重试");}
            if state.pending_task_id.is_some() {return RpcResponse::err("请先确认当前网络变更");}
            if req.method=="save_custom_rule_set" {
                let content=req.params["content"].as_str().unwrap_or("");
                if let Err(err)=crate::rulesets::validate_custom(tag,content) {return RpcResponse::err(err);}
                candidate.custom_rule_sets.insert(tag.to_string(),crate::config::CustomRuleSet {content:content.into(),updated_at:now_unix()});
                if let Err(err)=candidate.validate() {return RpcResponse::err(err);}
                if let Err(err)=crate::rulesets::compile_custom(&candidate.core.binary_path,&state.run_dir,content) {return RpcResponse::err(err);}
            } else {
                if candidate.custom_rules.iter().any(|r|r.match_type=="rule_set"&&r.value==tag) {return RpcResponse::err("此规则集仍被自定义规则引用，请先移除引用");}
                if candidate.custom_rule_sets.remove(tag).is_none() {return RpcResponse::err("自定义规则集不存在");}
            }
            let expected=state.active_config.revision;
            match state.apply_candidate(candidate,expected,None,applier) {
                Ok(task) if task.status==crate::state::TaskStatus::Succeeded=>RpcResponse::ok(json!({"revision":state.active_config.revision})),
                Ok(task)=>RpcResponse::err(task.message.unwrap_or_else(||"保存未成功，原配置已保留".into())),
                Err(err)=>RpcResponse::err(err),
            }
        }
        "get_task" => {
            let Some(task_id) = req.params.get("task_id").and_then(|v| v.as_str()) else {
                return RpcResponse::err("missing params.task_id");
            };
            match state.tasks.get(task_id) {
                Some(t) => RpcResponse::ok(json!(t)),
                None => RpcResponse::err(format!("task '{task_id}' not found")),
            }
        }

        "apply_config" => {
            let expected_revision = req
                .params
                .get("expected_revision")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let idempotency_key = req
                .params
                .get("idempotency_key")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let Some(cfg_val) = req.params.get("config") else {
                return RpcResponse::err("missing params.config");
            };
            let candidate: AppConfig = match serde_json::from_value(cfg_val.clone()) {
                Ok(c) => c,
                Err(e) => return RpcResponse::err(format!("invalid config payload: {e}")),
            };
            match state.apply_candidate(candidate, expected_revision, idempotency_key, applier) {
                Ok(task) => RpcResponse::ok(json!(task)),
                Err(e) => RpcResponse::err(e),
            }
        }

        "confirm_task" => {
            let Some(task_id) = req.params.get("task_id").and_then(|v| v.as_str()) else {
                return RpcResponse::err("missing params.task_id");
            };
            match state.confirm_task(task_id, applier) {
                Ok(task) => RpcResponse::ok(json!(task)),
                Err(e) => RpcResponse::err(e),
            }
        }

        "set_mode" => {
            let Some(mode_str) = req.params.get("mode").and_then(|v| v.as_str()) else {
                return RpcResponse::err("missing params.mode");
            };
            let parsed = match mode_str {
                "rule" => crate::config::OutboundMode::Rule,
                "global" => crate::config::OutboundMode::Global,
                "direct" => crate::config::OutboundMode::Direct,
                other => return RpcResponse::err(format!("invalid mode '{other}'")),
            };
            if state.active_config.enabled {
                if let Err(e) = clash_api_set_mode(
                    &state.active_config.core.clash_api_addr,
                    &state.active_config.core.clash_api_secret,
                    mode_str,
                ) {
                    return RpcResponse::err(e);
                }
            }
            state.active_config.outbound_mode = parsed;
            state.desired_config.outbound_mode = parsed;
            state.last_known_good.outbound_mode = parsed;
            let _ = state
                .desired_config
                .save_atomic(&state.data_dir.join("config.json"));
            RpcResponse::ok(json!({ "outbound_mode": parsed }))
        }

        "select_node" => {
            let Some(group) = req.params.get("group").and_then(|v| v.as_str()) else {
                return RpcResponse::err("missing params.group");
            };
            let Some(node) = req.params.get("node").and_then(|v| v.as_str()) else {
                return RpcResponse::err("missing params.node");
            };
            if state.active_config.enabled {
                if let Err(e) = clash_api_select_node(
                    &state.active_config.core.clash_api_addr,
                    &state.active_config.core.clash_api_secret,
                    group,
                    node,
                ) {
                    return RpcResponse::err(e);
                }
            }
            if let Some(sub_id) = state.active_config.active_subscription.clone() {
                if let Ok(mut meta) = load_subscription_meta(&state.data_dir, &sub_id) {
                    meta.selected_outbounds
                        .insert(group.to_string(), node.to_string());
                    let _ = save_subscription_meta(&state.data_dir, &meta);
                }
            }
            RpcResponse::ok(json!({ "group": group, "node": node }))
        }

        "list_subscriptions" => {
            let subs: Vec<SubscriptionMeta> = list_subscriptions(&state.data_dir)
                .into_iter()
                .map(|m| m.redacted())
                .collect();
            RpcResponse::ok(json!({
                "active_subscription": state.active_config.active_subscription,
                "items": subs,
            }))
        }

        "preview_subscription" => {
            let content_opt = req
                .params
                .get("content")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let url_opt = req
                .params
                .get("url")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());

            let raw = if let Some(content) = content_opt {
                content.to_string()
            } else if let Some(url) = url_opt {
                let proxy = if state.active_config.enabled && state.active_config.core.proxy_first_fetch {
                    Some("http://127.0.0.1:17890")
                } else {
                    None
                };
                match fetch_url_proxy_first(url, proxy) {
                    Ok((text, _used_proxy)) => text,
                    Err(e) => return RpcResponse::err(e),
                }
            } else {
                return RpcResponse::err("请填写订阅 URL 或粘贴订阅内容");
            };

            match preview_import(&raw) {
                Ok(preview) => RpcResponse::ok(json!({
                    "format": preview.format,
                    "node_count": preview.node_count,
                    "protocols": preview.protocols,
                    "skipped": preview.skipped,
                })),
                Err(e) => RpcResponse::err(e),
            }
        }

        "import_subscription" => {
            let name = req
                .params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Imported Subscription")
                .trim()
                .to_string();
            let source_type = req
                .params
                .get("source_type")
                .and_then(|v| v.as_str())
                .unwrap_or("text")
                .to_string();
            let content_opt = req
                .params
                .get("content")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let source_url = req
                .params
                .get("url")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let raw = if let Some(content) = content_opt {
                content.to_string()
            } else if let Some(ref url) = source_url {
                let proxy = if state.active_config.enabled && state.active_config.core.proxy_first_fetch {
                    Some("http://127.0.0.1:17890")
                } else {
                    None
                };
                match fetch_url_proxy_first(url, proxy) {
                    Ok((text, _)) => text,
                    Err(e) => return RpcResponse::err(e),
                }
            } else {
                return RpcResponse::err("请填写订阅 URL 或粘贴订阅内容");
            };

            let preview = match preview_import(&raw) {
                Ok(p) => p,
                Err(e) => return RpcResponse::err(e),
            };
            let id = format!("sub-{}", now_unix());
            let meta = SubscriptionMeta {
                id: id.clone(),
                name,
                source_type,
                source_url,
                node_count: preview.node_count,
                updated_at: now_unix(),
                last_error: None,
                selected_outbounds: Default::default(),
            };
            if let Err(e) = save_subscription(&state.data_dir, &meta, &preview.outbounds) {
                return RpcResponse::err(e);
            }
            // Auto-select the first imported subscription if none is active yet
            let mut auto_selected = false;
            if state.active_config.active_subscription.is_none() {
                state.active_config.active_subscription = Some(id.clone());
                state.desired_config.active_subscription = Some(id.clone());
                state.last_known_good.active_subscription = Some(id.clone());
                let _ = state
                    .desired_config
                    .save_atomic(&state.data_dir.join("config.json"));
                let _ = state
                    .last_known_good
                    .save_atomic(&state.data_dir.join("last_known_good.json"));
                auto_selected = true;
            }
            RpcResponse::ok(json!({
                "subscription": meta.redacted(),
                "skipped": preview.skipped,
                "auto_selected": auto_selected,
            }))
        }

        "update_subscription" => {
            let Some(id) = req.params.get("id").and_then(|v| v.as_str()) else {
                return RpcResponse::err("missing params.id");
            };
            let mut meta = match load_subscription_meta(&state.data_dir, id) {
                Ok(m) => m,
                Err(e) => return RpcResponse::err(e),
            };
            if let Some(name) = req
                .params
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            {
                meta.name = name.to_string();
            }
            if let Some(url) = req
                .params
                .get("url")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
            {
                if url.is_empty() {
                    meta.source_url = None;
                } else {
                    meta.source_url = Some(url.to_string());
                    meta.source_type = "url".to_string();
                }
            }
            meta.updated_at = now_unix();
            if let Err(e) = save_subscription_meta(&state.data_dir, &meta) {
                return RpcResponse::err(e);
            }
            RpcResponse::ok(json!({ "subscription": meta.redacted() }))
        }

        "refresh_subscription" => {
            let Some(id) = req.params.get("id").and_then(|v| v.as_str()) else {
                return RpcResponse::err("missing params.id");
            };
            let mut meta = match load_subscription_meta(&state.data_dir, id) {
                Ok(m) => m,
                Err(e) => return RpcResponse::err(e),
            };
            let Some(ref url) = meta.source_url else {
                return RpcResponse::err("该订阅没有配置远程 URL，无法自动刷新");
            };
            let proxy = if state.active_config.enabled && state.active_config.core.proxy_first_fetch {
                Some("http://127.0.0.1:17890")
            } else {
                None
            };
            let (raw, used_proxy) = match fetch_url_proxy_first(url, proxy) {
                Ok(res) => res,
                Err(e) => {
                    meta.last_error = Some(e.clone());
                    let _ = save_subscription_meta(&state.data_dir, &meta);
                    return RpcResponse::err(e);
                }
            };
            let preview = match preview_import(&raw) {
                Ok(p) => p,
                Err(e) => {
                    meta.last_error = Some(e.clone());
                    let _ = save_subscription_meta(&state.data_dir, &meta);
                    return RpcResponse::err(e);
                }
            };
            let tags: Vec<String> = preview
                .outbounds
                .iter()
                .filter_map(|o| o.get("tag").and_then(|v| v.as_str()).map(|s| s.to_string()))
                .collect();
            let (updated_sel, notices) = reconcile_selections(&meta.selected_outbounds, &tags);
            meta.node_count = preview.node_count;
            meta.updated_at = now_unix();
            meta.last_error = None;
            meta.selected_outbounds = updated_sel;
            if let Err(e) = save_subscription(&state.data_dir, &meta, &preview.outbounds) {
                return RpcResponse::err(e);
            }
            RpcResponse::ok(json!({
                "subscription": meta.redacted(),
                "node_count": preview.node_count,
                "fallback_notices": notices,
                "used_proxy": used_proxy,
            }))
        }

        "delete_subscription" => {
            let Some(id) = req.params.get("id").and_then(|v| v.as_str()) else {
                return RpcResponse::err("missing params.id");
            };
            if let Err(e) = delete_subscription(&state.data_dir, id) {
                return RpcResponse::err(e);
            }
            if state.active_config.active_subscription.as_deref() == Some(id) {
                let next_id = list_subscriptions(&state.data_dir)
                    .first()
                    .map(|m| m.id.clone());
                state.active_config.active_subscription = next_id.clone();
                state.desired_config.active_subscription = next_id.clone();
                state.last_known_good.active_subscription = next_id;
                let _ = state
                    .desired_config
                    .save_atomic(&state.data_dir.join("config.json"));
                let _ = state
                    .last_known_good
                    .save_atomic(&state.data_dir.join("last_known_good.json"));
            }
            RpcResponse::ok(json!({
                "deleted": id,
                "active_subscription": state.active_config.active_subscription,
            }))
        }

        "list_proxies" => {
            // Always provide groups & nodes from the active subscription so the Nodes page
            // and Overview selector work even before transparent proxy is started.
            let mut proxies_map = Map::new();
            if let Some(sub_id) = state.active_config.active_subscription.as_deref() {
                let meta = load_subscription_meta(&state.data_dir, sub_id).ok();
                if let Ok(outbounds) = load_subscription_outbounds(&state.data_dir, sub_id) {
                    let mut all_tags = Vec::new();
                    for node in &outbounds {
                        let Some(tag) = node.get("tag").and_then(|v| v.as_str()) else {
                            continue;
                        };
                        all_tags.push(tag.to_string());
                        proxies_map.insert(
                            tag.to_string(),
                            json!({
                                "name": tag,
                                "type": node.get("type").and_then(|v| v.as_str()).unwrap_or("unknown"),
                                "server": node.get("server").and_then(|v| v.as_str()).unwrap_or(""),
                                "port": node.get("server_port").and_then(|v| v.as_u64()).unwrap_or(0),
                            }),
                        );
                    }
                    let mut selector_all = vec!["auto".to_string()];
                    selector_all.extend(all_tags.iter().cloned());
                    let default_now = meta
                        .as_ref()
                        .and_then(|m| m.selected_outbounds.get("proxy").cloned())
                        .filter(|s| selector_all.contains(s))
                        .or_else(|| all_tags.first().cloned())
                        .unwrap_or_else(|| "direct".to_string());
                    proxies_map.insert(
                        "proxy".to_string(),
                        json!({
                            "name": "proxy",
                            "type": "Selector",
                            "now": default_now,
                            "all": selector_all,
                        }),
                    );
                    proxies_map.insert(
                        "auto".to_string(),
                        json!({
                            "name": "auto",
                            "type": "URLTest",
                            "now": all_tags.first().cloned().unwrap_or_else(|| "direct".to_string()),
                            "all": all_tags,
                        }),
                    );
                }
            }

            if state.active_config.enabled {
                if let Ok(live) = clash_api_get_json(
                    &state.active_config.core.clash_api_addr,
                    &state.active_config.core.clash_api_secret,
                    "/proxies",
                ) {
                    if let Some(live_obj) = live.get("proxies").and_then(|v| v.as_object()) {
                        for (k, v) in live_obj {
                            proxies_map.insert(k.clone(), v.clone());
                        }
                    }
                }
            }

            RpcResponse::ok(json!({
                "enabled": state.active_config.enabled,
                "active_subscription": state.active_config.active_subscription,
                "proxies": Value::Object(proxies_map),
            }))
        }

        "test_nodes" => {
            let target_node = req
                .params
                .get("node")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let Some(sub_id) = state.active_config.active_subscription.as_deref() else {
                return RpcResponse::ok(json!({ "delays": {} }));
            };
            let outbounds = match load_subscription_outbounds(&state.data_dir, sub_id) {
                Ok(o) => o,
                Err(e) => return RpcResponse::err(e),
            };

            let mut targets: Vec<(String, String, u16)> = Vec::new();
            for o in &outbounds {
                let Some(tag) = o.get("tag").and_then(|v| v.as_str()) else {
                    continue;
                };
                if let Some(ref only) = target_node {
                    if tag != only {
                        continue;
                    }
                }
                let server = o
                    .get("server")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let port = o.get("server_port").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
                targets.push((tag.to_string(), server, port));
            }

            let use_clash_api = state.active_config.enabled;
            let clash_addr = state.active_config.core.clash_api_addr.clone();
            let clash_secret = state.active_config.core.clash_api_secret.clone();

            // Probe in bounded batches of 6 threads so router CPU/sockets stay bounded
            let mut delays: BTreeMap<String, Option<u64>> = BTreeMap::new();
            for chunk in targets.chunks(6) {
                let mut handles = Vec::new();
                for (tag, server, port) in chunk.iter().cloned() {
                    let addr = clash_addr.clone();
                    let secret = clash_secret.clone();
                    handles.push(std::thread::spawn(move || {
                        let d = if use_clash_api {
                            clash_api_node_delay(&addr, &secret, &tag)
                                .or_else(|| measure_tcp_delay(&server, port, 2500))
                        } else {
                            measure_tcp_delay(&server, port, 2500)
                        };
                        (tag, d)
                    }));
                }
                for h in handles {
                    if let Ok((tag, d)) = h.join() {
                        delays.insert(tag, d);
                    }
                }
            }

            RpcResponse::ok(json!({
                "mode": if use_clash_api { "clash_api" } else { "tcp_probe" },
                "delays": delays,
            }))
        }

        "list_connections" => {
            let offset = req.params.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let limit = req.params.get("limit").and_then(|v| v.as_u64()).unwrap_or(50).min(200) as usize;
            if !state.active_config.enabled {
                return RpcResponse::ok(json!({ "total": 0, "connections": [] }));
            }
            match clash_api_get_json(
                &state.active_config.core.clash_api_addr,
                &state.active_config.core.clash_api_secret,
                "/connections",
            ) {
                Ok(v) => {
                    let all = v
                        .get("connections")
                        .and_then(|c| c.as_array())
                        .cloned()
                        .unwrap_or_default();
                    let total = all.len();
                    let page: Vec<Value> = all.into_iter().skip(offset).take(limit).collect();
                    RpcResponse::ok(json!({
                        "total": total,
                        "offset": offset,
                        "limit": limit,
                        "connections": page,
                    }))
                }
                Err(e) => RpcResponse::err(e),
            }
        }

        "list_logs" => {
            let limit = req.params.get("limit").and_then(|v| v.as_u64()).unwrap_or(100).min(256) as usize;
            let lines: Vec<String> = state.logs.iter().rev().take(limit).cloned().collect();
            RpcResponse::ok(json!({ "lines": lines }))
        }

        "probe_ip" => {
            let proxy = if state.active_config.enabled { Some("http://127.0.0.1:17890") } else { None };
            match crate::core_mgr::probe_ip(req.params["provider"].as_str().unwrap_or(""), proxy) {
                Ok(result)=>RpcResponse::ok(result),Err(err)=>RpcResponse::err(err),
            }
        },
        "check_site" => {
            let proxy = if state.active_config.enabled { Some("http://127.0.0.1:17890") } else { None };
            match crate::core_mgr::check_site(req.params["target"].as_str().unwrap_or(""), proxy) {
                Ok(result)=>RpcResponse::ok(result),Err(err)=>RpcResponse::err(err),
            }
        },
        "core_info" => RpcResponse::ok(crate::core_update::info(&state.active_config)),
        "update_core" => match crate::core_update::update(state,applier) {
            Ok(data)=>RpcResponse::ok(data),Err(err)=>RpcResponse::err(err),
        },

        other => RpcResponse::err(format!("unknown RPC method '{other}'")),
    }
}

fn req_pending_task(state: &DaemonState) -> Option<Value> {
    let id = state.pending_task_id.as_deref()?;
    state.tasks.get(id).map(|t| json!(t))
}

#[derive(Clone)]
struct Operation {
    id: u64,
    method: String,
    finished: bool,
    result: Option<Value>,
    error: Option<String>,
}
struct RpcService {
    state: Arc<Mutex<DaemonState>>,
    published: Mutex<DaemonState>,
    operations: Mutex<Vec<Operation>>,
    write_busy: std::sync::atomic::AtomicBool,
    sequence: std::sync::atomic::AtomicU64,
    applier: Arc<dyn RuntimeApplier>,
}
impl RpcService {
    fn new(state: Arc<Mutex<DaemonState>>, applier: Arc<dyn RuntimeApplier>) -> Self {
        let snapshot = state.lock().unwrap().clone();
        Self { state, published: Mutex::new(snapshot), operations: Mutex::new(Vec::new()),
            write_busy: std::sync::atomic::AtomicBool::new(false), sequence: std::sync::atomic::AtomicU64::new(1), applier }
    }
    fn snapshot(&self) -> DaemonState {
        match self.state.try_lock() {
            Ok(guard) => { let snapshot=guard.clone(); *self.published.lock().unwrap()=snapshot.clone(); snapshot },
            Err(_) => self.published.lock().unwrap().clone(),
        }
    }
    fn reply(op: &Operation) -> RpcResponse {
        RpcResponse::ok(json!({"job_id":op.id,"pending":!op.finished,"result":op.result,"error":op.error}))
    }
    fn handle(self: &Arc<Self>, req: RpcRequest) -> RpcResponse {
        if req.method == "get_operation" {
            let jobs=self.operations.lock().unwrap();
            return match jobs.iter().find(|o|Some(o.id)==req.params["job_id"].as_u64()) {
                Some(op)=>Self::reply(op),None=>RpcResponse::err("任务记录已过期，请刷新状态")
            };
        }
        if req.method == "start_read_operation" || req.method == "start_write_operation" {
            let method=req.params["method"].as_str().unwrap_or("").to_string();
            let allowed=["probe_ip","check_site","test_nodes","preview_subscription","preview_rule_set","list_proxies","list_connections","core_info",
                "apply_config","save_settings","confirm_task","set_mode","select_node","import_subscription",
                "update_subscription","refresh_subscription","delete_subscription","refresh_rule_set",
                "download_rule_set","get_custom_rule_set","save_custom_rule_set","delete_custom_rule_set","update_core"];
            if !allowed.contains(&method.as_str()) {return RpcResponse::err("unsupported background operation");}
            let write=requires_write_role(&method);
            if write && (req.method!="start_write_operation" || req.role!="write") {
                return RpcResponse::err("permission denied: write operation requires write role");
            }
            use std::sync::atomic::Ordering::SeqCst;
            if write && self.write_busy.swap(true,SeqCst) {return RpcResponse::err("正在应用另一项变更，请完成后再保存；页面浏览不受影响");}
            let mut jobs=self.operations.lock().unwrap();
            if jobs.iter().filter(|o|!o.finished).count()>=4 || (method=="test_nodes" && jobs.iter().any(|o|!o.finished&&o.method==method)) {
                if write {self.write_busy.store(false,SeqCst);}
                return RpcResponse::err("同类后台任务正在进行，请稍后重试");
            }
            if jobs.len()>=16 { if let Some(i)=jobs.iter().position(|o|o.finished) {jobs.remove(i);} }
            let id=self.sequence.fetch_add(1,SeqCst);
            let op=Operation{id,method:method.clone(),finished:false,result:None,error:None};
            let reply=Self::reply(&op);jobs.push(op);drop(jobs);
            let snapshot=self.snapshot();
            let service=Arc::clone(self);
            let params=req.params["params"].clone();
            std::thread::spawn(move || {
                let request=RpcRequest {method,params,role:if write {"write"} else {"read"}.into()};
                let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if write {
                        let mut state=service.state.lock().unwrap();
                        let result=dispatch_rpc(request,&mut state,service.applier.as_ref());
                        *service.published.lock().unwrap()=state.clone();
                        result
                    } else {
                        let mut local=snapshot;
                        dispatch_rpc(request,&mut local,service.applier.as_ref())
                    }
                })).unwrap_or_else(|_|RpcResponse::err("后台任务执行失败"));
                if let Some(op)=service.operations.lock().unwrap().iter_mut().find(|o|o.id==id) {
                    op.result=result.data;op.error=result.error;op.finished=true;
                }
                if write {service.write_busy.store(false,SeqCst);}
            });
            return reply;
        }
        // Fast read requests use the latest published state while a transaction is
        // applying. Only conflicting writes are rejected; the UI never waits on I/O.
        if !requires_write_role(&req.method) {
            return dispatch_rpc(req,&mut self.snapshot(),self.applier.as_ref());
        }
        if self.write_busy.load(std::sync::atomic::Ordering::SeqCst) {
            return RpcResponse::err("另一项变更正在进行，请稍后重试");
        }
        match self.state.try_lock() {
            Ok(mut state) => {
                let response=dispatch_rpc(req,&mut state,self.applier.as_ref());
                *self.published.lock().unwrap()=state.clone();response
            },
            Err(_)=>RpcResponse::err("后台正在应用配置，请稍后重试"),
        }
    }
}

pub fn serve_unix_socket(
    socket_path: &Path,
    state: Arc<Mutex<DaemonState>>,
    applier: Arc<dyn RuntimeApplier>,
) -> Result<(), String> {
    if socket_path.exists() {
        let _ = std::fs::remove_file(socket_path);
    }
    if let Some(parent) = socket_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create socket dir failed: {e}"))?;
    }
    let listener =
        UnixListener::bind(socket_path).map_err(|e| format!("bind unix socket failed: {e}"))?;

    let service=Arc::new(RpcService::new(state,applier));
    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let service = Arc::clone(&service);
                std::thread::spawn(move || {
                    handle_client(stream, service);
                });
            }
            Err(e) => eprintln!("unix accept error: {e}"),
        }
    }
    Ok(())
}

fn handle_client(
    mut stream: UnixStream,
    service: Arc<RpcService>,
) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
        return;
    }

    let resp = match serde_json::from_str::<RpcRequest>(&line) {
        Ok(req) => service.handle(req),
        Err(e) => RpcResponse::err(format!("invalid JSON-RPC request: {e}")),
    };

    if let Ok(text) = serde_json::to_string(&resp) {
        let _ = writeln!(stream, "{text}");
    }
}


#[cfg(test)]
mod interaction_tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;
    struct GateApplier { started: mpsc::Sender<()>, release: Mutex<mpsc::Receiver<()>> }
    impl RuntimeApplier for GateApplier {
        fn check_core_config(&self,_:&str,_:&Value)->Result<(),String>{Ok(())}
        fn apply_runtime(&self,_:&AppConfig,_:&Value,_:&str)->Result<(),String>{
            self.started.send(()).unwrap(); self.release.lock().unwrap().recv().unwrap();Ok(())
        }
        fn local_health_probe(&self,_:&AppConfig)->bool{true}
        fn teardown_transparent(&self){}
    }
    fn req(method:&str,params:Value,write:bool)->RpcRequest {
        RpcRequest{method:method.into(),params,role:if write{"write"}else{"read"}.into()}
    }
    #[test]
    fn slow_save_keeps_reads_and_job_polling_responsive_and_rejects_conflicting_write() {
        let dir=std::env::temp_dir().join(format!("tungbox-interaction-{}",std::process::id()));
        let state=Arc::new(Mutex::new(DaemonState::load(dir.join("data"),dir.join("run")).unwrap()));
        let (started_tx,started_rx)=mpsc::channel();let (release_tx,release_rx)=mpsc::channel();
        let service=Arc::new(RpcService::new(Arc::clone(&state),Arc::new(GateApplier{started:started_tx,release:Mutex::new(release_rx)})));
        let start=service.handle(req("start_write_operation",json!({"method":"save_settings","params":{"section":"dns","values":{},"expected_revision":1}}),true));
        let id=start.data.unwrap()["job_id"].clone();started_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        let (done_tx,done_rx)=mpsc::channel();let reader=Arc::clone(&service);
        let thread=std::thread::spawn(move||{
            assert!(reader.handle(req("get_config",json!({}),false)).ok);
            assert!(reader.handle(req("list_rule_sets",json!({}),false)).ok);
            assert!(reader.handle(req("get_operation",json!({"job_id":id}),false)).data.unwrap()["pending"].as_bool().unwrap());
            assert!(!reader.handle(req("start_write_operation",json!({"method":"save_settings","params":{}}),true)).ok);
            done_tx.send(()).unwrap();
        });
        let responsive=done_rx.recv_timeout(Duration::from_millis(500)).is_ok();
        release_tx.send(()).unwrap();thread.join().unwrap();
        assert!(responsive,"reading and navigation must not wait for network apply");
    }
    #[test]
    fn read_job_cannot_escalate_to_write() {
        let dir=std::env::temp_dir().join(format!("tungbox-permissions-{}",std::process::id()));
        let state=Arc::new(Mutex::new(DaemonState::load(dir.join("data"),dir.join("run")).unwrap()));
        let service=Arc::new(RpcService::new(state,Arc::new(crate::state::DryRunApplier::default())));
        for method in ["start_read_operation","start_write_operation"] {
            assert!(!service.handle(req(method,json!({"method":"save_settings","params":{}}),false)).ok);
        }
    }
}

#[cfg(test)] mod custom_rules_rpc_tests {
    use super::*;
    use crate::{config::{CustomRule,CustomRuleSet},state::DryRunApplier};
    #[test] fn ruleset_rbac_revision_references_and_failed_validation_preserve_config() {
        let dir=std::env::temp_dir().join(format!("tungbox-custom-rpc-{}",std::process::id()));
        let _=std::fs::remove_dir_all(&dir);
        let mut state=DaemonState::load(dir.join("data"),dir.join("run")).unwrap();
        let apply=DryRunApplier::default();
        let call=|method:&str,params:Value,write:bool,state:&mut DaemonState|dispatch_rpc(RpcRequest{method:method.into(),params,role:if write{"write"}else{"read"}.into()},state,&apply);
        assert!(!call("update_core",json!({}),false,&mut state).ok);
        assert!(!call("save_custom_rule_set",json!({}),false,&mut state).ok);
        let content=r#"{"version":3,"rules":[{"domain_suffix":["example.com"]}]}"#;
        state.active_config.custom_rule_sets.insert("test".into(),CustomRuleSet{content:content.into(),updated_at:1});
        assert!(call("get_custom_rule_set",json!({"tag":"test"}),false,&mut state).ok);
        let export=call("download_rule_set",json!({"tag":"test"}),false,&mut state);
        assert_eq!(export.data.unwrap()["content"],content);
        assert!(!call("save_custom_rule_set",json!({"expected_revision":99,"tag":"test","content":content}),true,&mut state).ok);
        assert!(!call("save_custom_rule_set",json!({"expected_revision":1,"tag":"test","content":"invalid"}),true,&mut state).ok);
        assert_eq!(state.active_config.custom_rule_sets["test"].content,content);
        state.active_config.custom_rules.push(CustomRule{id:"1".into(),match_type:"rule_set".into(),value:"test".into(),outbound:"proxy".into(),enabled:false});
        assert!(!call("delete_custom_rule_set",json!({"expected_revision":1,"tag":"test"}),true,&mut state).ok);
        state.active_config.custom_rules.clear();
        assert!(call("delete_custom_rule_set",json!({"expected_revision":1,"tag":"test"}),true,&mut state).ok);
        let loaded=AppConfig::load_or_default(&dir.join("data/config.json")).unwrap();
        assert!(!loaded.custom_rule_sets.contains_key("test"));assert_eq!(loaded.revision,2);
        let _=std::fs::remove_dir_all(dir);
    }
}
