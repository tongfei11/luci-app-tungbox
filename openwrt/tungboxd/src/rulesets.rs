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
    let result = Command::new(binary).args(["rule-set", "decompile", "--output"])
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
        json!({"tag":tag, "cached":meta.is_some(), "bytes":meta.map(|m|m.len()),
            "source":fs::read_to_string(path.with_extension("source")).unwrap_or_else(|_| "not_cached".into())})
    }).collect();
    json!({"items":items})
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
