use crate::{config::AppConfig, core_mgr::inspect_core, generator::generate_singbox_config_with_lan_addr, nftables::render_nftables_ruleset, state::{DaemonState,RuntimeApplier}, subscription::load_subscription_outbounds};
use serde_json::{json,Value};
use std::{fs,path::Path,process::Command};

pub const BUILD_VERSION: &str = include_str!("../../../BUILD_VERSION");
pub fn supported(cfg: &AppConfig) -> bool {
    cfg.core.binary_path == "/usr/bin/sing-box" && Path::new("/usr/bin/apk").exists()
}
pub fn info(cfg: &AppConfig) -> Value {
    let mut info = json!(inspect_core(&cfg.core.binary_path));
    info["tungbox_version"] = json!(BUILD_VERSION.trim());
    info["update_method"] = json!(if supported(cfg) {"apk"} else {"unsupported"});
    info
}
fn apk(args: &[&str], seconds: &str) -> Result<String,String> {
    let out = Command::new("timeout").arg(seconds).arg("/usr/bin/apk").args(args).output().map_err(|e|format!("无法执行 APK：{e}"))?;
    let text=format!("{}{}",String::from_utf8_lossy(&out.stdout),String::from_utf8_lossy(&out.stderr));
    if !out.status.success() { return Err(format!("APK 操作失败（{}）：{}",out.status,text.chars().take(4000).collect::<String>())); }
    Ok(text)
}
fn restore(binary: &str, backup: &Path) -> Result<(),String> {
    let tmp=Path::new(binary).with_extension("tungbox-restore");
    fs::copy(backup,&tmp).map_err(|e|format!("复制旧内核失败：{e}"))?;
    fs::rename(&tmp,binary).map_err(|e|format!("恢复旧内核失败：{e}"))
}
pub fn update(state: &mut DaemonState, applier: &dyn RuntimeApplier) -> Result<Value,String> {
    if state.pending_task_id.is_some() { return Err("请先完成当前网络变更确认，再更新内核".into()); }
    let cfg=state.active_config.clone();
    if !supported(&cfg) { return Err("仅支持更新 /usr/bin/sing-box 对应的固件 APK 软件包".into()); }
    let before=inspect_core(&cfg.core.binary_path);
    if !before.installed { return Err("未检测到有效 sing-box，请先通过固件包管理器安装".into()); }
    // Fail before changing packages if this binary is not package-managed.
    let package_before=apk(&["info","-v","--installed","sing-box"],"5")?;
    if package_before.trim().is_empty() { return Err("sing-box 未由 APK 管理，无法自动更新".into()); }
    let outbounds=cfg.active_subscription.as_deref().and_then(|id|load_subscription_outbounds(&state.data_dir,id).ok()).unwrap_or_default();
    let lan_proxy_addr = if cfg.is_lan_proxy_effective() {
        crate::network::interface_ipv4(&cfg.lan_proxy.interface)
            .ok()
            .map(|addr| addr.to_string())
    } else {
        None
    };
    let generated=generate_singbox_config_with_lan_addr(&cfg,&outbounds,lan_proxy_addr.as_deref())?;
    fs::create_dir_all(&state.run_dir).map_err(|e|e.to_string())?;
    let backup=state.run_dir.join("sing-box.before-update");
    fs::copy(&cfg.core.binary_path,&backup).map_err(|e|format!("备份旧内核失败：{e}"))?;
    let log=match apk(&["update"],"45") {
        Ok(text)=>text,Err(err)=>{let _=fs::remove_file(&backup);return Err(err);}
    };
    let upgraded=apk(&["upgrade","sing-box"],"60");
    let validate = upgraded.and_then(|output| {
        let after=inspect_core(&cfg.core.binary_path);
        if !after.installed || !after.supports_clash_api { return Err("新内核缺少 Clash API 能力或无法运行".into()); }
        applier.check_core_config(&cfg.core.binary_path,&generated)?;
        let package_after=apk(&["info","-v","--installed","sing-box"],"5")?;
        let changed=before.version!=after.version || package_before!=package_after;
        if changed && cfg.enabled {
            applier.apply_runtime(&cfg,&generated,&render_nftables_ruleset(&cfg))?;
            if !applier.local_health_probe(&cfg) {return Err("更新后运行检查失败".into());}
        }
        Ok(json!({"before":before.version,"after":after.version,"updated":changed,"output":format!("{log}\n{output}").chars().take(6000).collect::<String>()}))
    });
    match validate {
        Ok(value)=>{let _=fs::remove_file(backup);Ok(value)},
        Err(err)=>{
            restore(&cfg.core.binary_path,&backup)?;
            if cfg.enabled {
                if let Err(rollback)=applier.apply_runtime(&cfg,&generated,&render_nftables_ruleset(&cfg)).and_then(|_|if applier.local_health_probe(&cfg){Ok(())}else{Err("旧内核运行检查失败".into())}) {
                    applier.teardown_transparent();
                    state.active_config.enabled=false;
                    state.degraded_reason=Some(format!("内核更新失败且恢复运行失败：{rollback}"));
                    return Err(format!("{err}；旧二进制已恢复，恢复运行失败，透明接管已关闭：{rollback}"));
                }
            }
            Err(format!("{err}；已恢复旧内核二进制。APK 包记录及依赖可能已变化，请检查组件状态。"))
        }
    }
}
