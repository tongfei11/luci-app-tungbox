use crate::config::{default_rule_set_urls, AppConfig};
use serde_json::{json, Value};
use std::{fs, path::{Path, PathBuf}, process::Command};

pub fn cache_path(tag: &str, url: &str) -> String {
    // URL-specific files keep old and candidate sources separate for rollback.
    let hash = url.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("/tmp/tungbox/rulesets/{}-{hash:016x}.srs", tag.replace('!', "_"))
}
fn builtin_path(tag: &str) -> PathBuf {
    Path::new("/usr/share/tungbox/rulesets").join(format!("{}.srs", tag.replace('!', "_")))
}
fn source<'a>(cfg: &'a AppConfig, tag: &str) -> Result<&'a str, String> {
    cfg.rule_set_urls.get(tag).map(String::as_str).ok_or_else(|| "unknown rule set".into())
}
fn decompile(binary: &str, path: &Path, output: &Path) -> Result<(), String> {
    let result = Command::new(binary).args(["--disable-color", "rule-set", "decompile", "--output"])
        .arg(output).arg(path).output().map_err(|e| e.to_string())?;
    if !result.status.success() { return Err("规则集校验失败，请使用有效的 sing-box SRS 文件".into()); }
    Ok(())
}
pub fn ensure(cfg: &AppConfig, tag: &str, refresh: bool) -> Result<(), String> {
    let url = source(cfg, tag)?;
    let path = PathBuf::from(cache_path(tag, url));
    if path.exists() && !refresh { return Ok(()); }
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("srs.tmp");
    let result = (|| {
        let bundled = !refresh && default_rule_set_urls().get(tag).map(String::as_str) == Some(url) && builtin_path(tag).exists();
        if bundled { fs::copy(builtin_path(tag), &tmp).map_err(|e| e.to_string())?; }
        else {
            let mut downloaded = false;
            let mut proxies = vec![None];
            if cfg.core.proxy_first_fetch { proxies.insert(0, Some("http://127.0.0.1:17890")); }
            for proxy in proxies {
                let mut cmd = Command::new("curl");
                cmd.args(["-fsSL", "--proto", "=http,https", "--proto-redir", "=http,https", "--connect-timeout", "3", "--max-time", "10", "--max-filesize", "8388608", "--output"]).arg(&tmp);
                if let Some(proxy) = proxy { cmd.args(["--proxy", proxy]); } else { cmd.args(["--noproxy", "*"]); }
                if cmd.arg("--").arg(url).output().map(|o| o.status.success()).unwrap_or(false) { downloaded = true; break; }
            }
            if !downloaded { return Err("规则集下载失败，已有缓存保留".into()); }
        }
        decompile(&cfg.core.binary_path, &tmp, &path.with_extension("check.json"))?;
        fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(path.with_extension("json"));
        let _ = fs::write(path.with_extension("source"), if bundled { "bundled" } else { "downloaded" });
        Ok(())
    })();
    let _ = fs::remove_file(tmp);
    let _ = fs::remove_file(path.with_extension("check.json"));
    result
}
pub fn prepare(cfg: &AppConfig) -> Result<(), String> {
    for tag in cfg.rule_set_urls.keys() { ensure(cfg, tag, false)?; }
    Ok(())
}
pub fn list(cfg: &AppConfig) -> Value {
    let items: Vec<Value> = cfg.rule_set_urls.iter().map(|(tag, url)| {
        let path = PathBuf::from(cache_path(tag, url));
        let meta = fs::metadata(&path).ok();
        json!({"tag":tag, "url":url, "cached":meta.is_some(), "bytes":meta.as_ref().map(|m|m.len()),
            "size":meta.as_ref().map(|m|m.len()), "updated_at":meta.and_then(|m|m.modified().ok()).and_then(|t|t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d|d.as_secs()),
            "source":fs::read_to_string(path.with_extension("source")).unwrap_or_else(|_| "not_cached".into())})
    }).collect();
    let custom_items: Vec<Value> = cfg.custom_rule_sets.iter().map(|(tag,set)| json!({"tag":tag,"size":set.content.len(),"updated_at":set.updated_at})).collect();
    json!({"items":items,"custom_items":custom_items,"standard_rules":standard_rules()})
}

// Shared by the generator and UI so the displayed standard list stays authoritative.
pub fn standard_rules() -> Vec<Value> {
    vec![
        json!({"label":"私有网络", "match_type":"ip_is_private", "value":"true", "outbound":"direct"}),
        json!({"label":"私有域名", "match_type":"rule_set", "value":"geosite-private", "outbound":"direct"}),
        json!({"label":"中国域名", "match_type":"rule_set", "value":"geosite-cn", "outbound":"direct"}),
        json!({"label":"非中国域名", "match_type":"rule_set", "value":"geosite-geolocation-!cn", "outbound":"proxy"}),
        json!({"label":"中国 IP", "match_type":"rule_set", "value":"geoip-cn", "outbound":"direct"}),
    ]
}

pub fn validate_custom(tag: &str, content: &str) -> Result<Value, String> {
    if tag.is_empty() || tag.len() > 64 || !tag.bytes().all(|c|c.is_ascii_alphanumeric() || c == b'-' || c == b'_') || default_rule_set_urls().contains_key(tag) {
        return Err("规则集名称需为 1–64 位字母、数字、短横线或下划线，且不能使用标准名称".into());
    }
    if content.len() > 256 * 1024 { return Err("单个规则集不能超过 256 KiB".into()); }
    let doc: Value = serde_json::from_str(content).map_err(|e|format!("JSON 格式错误：{e}"))?;
    if !matches!(doc["version"].as_u64(),Some(1..=4)) || !doc["rules"].is_array() || doc["rules"].as_array().unwrap().is_empty() {
        return Err("请提供包含 version (1–4) 和非空 rules 数组的 sing-box JSON 规则集".into());
    }
    Ok(doc)
}

pub fn compile_custom(binary: &str, run_dir: &Path, content: &str) -> Result<(), String> {
    fs::create_dir_all(run_dir).map_err(|e|e.to_string())?;
    let input = run_dir.join("custom-check.json");
    let output = run_dir.join("custom-check.srs");
    let result = (|| {
        fs::write(&input,content).map_err(|e|e.to_string())?;
        let result = Command::new(binary).args(["--disable-color","rule-set","compile","--output"]).arg(&output).arg(&input).output().map_err(|e|format!("无法校验规则集：{e}"))?;
        if !result.status.success() { return Err(format!("sing-box 规则集校验失败：{}",String::from_utf8_lossy(&result.stderr).chars().take(1600).collect::<String>())); }
        Ok(())
    })();
    let _ = fs::remove_file(input);let _ = fs::remove_file(output);
    result
}

pub fn download(cfg: &AppConfig, tag: &str) -> Result<Value, String> {
    if let Some(set) = cfg.custom_rule_sets.get(tag) {
        return Ok(json!({"filename":format!("{tag}.json"),"content":set.content}));
    }
    let url = source(cfg,tag)?;
    let path = PathBuf::from(cache_path(tag,url));
    if !path.exists() { return Err("规则集尚未缓存，请先更新缓存".into()); }
    let bytes = fs::read(&path).map_err(|e|e.to_string())?;
    if bytes.len() > 8 * 1024 * 1024 { return Err("规则集超过 8 MiB，无法通过页面导出".into()); }
    use base64::Engine;
    Ok(json!({"filename":format!("{tag}.srs"),"data_base64":base64::engine::general_purpose::STANDARD.encode(bytes),"mime":"application/octet-stream"}))
}
fn walk_rows(value: &Value, query: &str, offset: usize, limit: usize, count: &mut usize, rows: &mut Vec<Value>) {
    match value {
        Value::Object(obj) => for (key, val) in obj {
            if key == "rules" { walk_rows(val, query, offset, limit, count, rows); }
            else {
                let vals = val.as_array().cloned().unwrap_or_else(|| vec![val.clone()]);
                for v in vals {
                    let text = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
                    if format!("{key} {text}").to_lowercase().contains(query) {
                        if *count >= offset && rows.len() < limit { rows.push(json!({"type":key,"value":text.chars().take(512).collect::<String>()})); }
                        *count += 1;
                    }
                }
            }
        },
        Value::Array(arr) => for v in arr { walk_rows(v, query, offset, limit, count, rows); },
        _ => ()
    }
}
pub fn preview(cfg: &AppConfig, tag: &str, query: &str, offset: usize) -> Result<Value, String> {
    let url = source(cfg, tag)?;
    let path = PathBuf::from(cache_path(tag, url));
    if !path.exists() { return Ok(json!({"cached":false,"rows":[],"total":0})); }
    let decoded = path.with_extension("json");
    if !decoded.exists() { decompile(&cfg.core.binary_path, &path, &decoded)?; }
    let doc: Value = serde_json::from_str(&fs::read_to_string(&decoded).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    let mut rows = Vec::new(); let mut total = 0;
    walk_rows(&doc["rules"], &query.chars().take(200).collect::<String>().to_lowercase(), offset, 100, &mut total, &mut rows);
    Ok(json!({"cached":true,"rows":rows,"total":total,"offset":offset,"limit":100}))
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn search_paginates_actual_entries() {
        let doc = json!([{"domain_suffix":["a.cn","b.com","c.cn"]},{"ip_cidr":["1.0.0.0/8"]}]);
        let mut rows=vec![]; let mut count=0;
        walk_rows(&doc,".cn",1,1,&mut count,&mut rows);
        assert_eq!(count,2); assert_eq!(rows[0]["value"],"c.cn");
        assert_ne!(cache_path("geoip-cn","https://a"),cache_path("geoip-cn","https://b"));
    }
}

#[cfg(test)] mod custom_tests {
    use super::*;
    use crate::{config::{CustomRule,CustomRuleSet},generator::generate_singbox_config};
    #[test] fn custom_source_validation_and_inline_generation() {
        let content=r#"{"version":3,"rules":[{"domain_suffix":["example.com"]}]}"#;
        assert!(validate_custom("my-domains",content).is_ok());
        for name in ["../escape","geosite-cn","","bad name","bad/name"] {assert!(validate_custom(name,content).is_err());}
        for invalid in ["not json",r#"{"rules":[]}"#,r#"{"version":3,"rules":[]}"#,r#"{"version":99,"rules":[{}]}"#] {assert!(validate_custom("valid",invalid).is_err());}
        let mut cfg=AppConfig::default();
        cfg.custom_rule_sets.insert("my-domains".into(),CustomRuleSet{content:content.into(),updated_at:1});
        cfg.custom_rules.push(CustomRule{id:"rule-1".into(),match_type:"rule_set".into(),value:"my-domains".into(),outbound:"proxy".into(),enabled:true});
        assert!(cfg.validate().is_ok());
        let generated=generate_singbox_config(&cfg,&[]).unwrap();
        let custom=generated["route"]["rule_set"].as_array().unwrap().iter().find(|r|r["tag"]=="my-domains").unwrap();
        assert_eq!(custom["type"],"inline");assert_eq!(custom["rules"][0]["domain_suffix"][0],"example.com");
        cfg.custom_rule_sets.clear();assert!(cfg.validate().unwrap_err().contains("不存在"));
    }
    #[test] fn standard_ui_rules_match_generated_rules_in_order() {
        let cfg=AppConfig::default();let generated=generate_singbox_config(&cfg,&[]).unwrap();
        let actual=generated["route"]["rules"].as_array().unwrap();
        let filtered:Vec<_>=actual.iter().filter(|r|r.get("ip_is_private").is_some()||r.get("rule_set").is_some()).collect();
        let standard=standard_rules();assert_eq!(filtered.len(),standard.len());
        for (rule,expected) in filtered.iter().zip(standard.iter()) {assert_eq!(rule["outbound"],expected["outbound"]);}
    }
}
