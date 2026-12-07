use crate::config::AppConfig;
use crate::nftables::{cleanup_nftables_and_routes, render_nftables_ruleset};
use crate::subscription::load_subscription_outbounds;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Queued,
    Validating,
    Applying,
    AwaitingConfirm,
    Succeeded,
    Failed,
    RolledBack,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRecord {
    pub task_id: String,
    pub idempotency_key: Option<String>,
    pub status: TaskStatus,
    pub step: String,
    pub message: Option<String>,
    pub expected_revision: u64,
    pub target_revision: u64,
    pub created_at: u64,
    pub updated_at: u64,
    pub confirm_deadline: Option<u64>,
}

/// Minimal persistent marker written to flash only on state transitions
/// (AwaitingConfirm / Committed / RolledBack) so power-loss recovery works
/// without wearing out router flash.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentTxMarker {
    pub state: String, // "awaiting_confirm" | "committed" | "rolled_back" | "degraded"
    pub task_id: String,
    pub confirmed_revision: u64,
    pub pending_revision: Option<u64>,
    pub updated_at: u64,
}

/// Pluggable runtime applier so unit tests can verify validation, rollback,
/// timeout, and crash-recovery without touching host firewall/network.
pub trait RuntimeApplier: Send + Sync {
    fn prepare_rulesets(&self, _cfg: &AppConfig) -> Result<(), String> { Ok(()) }
    fn check_core_config(&self, binary_path: &str, config_json: &Value) -> Result<(), String>;
    fn apply_runtime(&self, cfg: &AppConfig, config_json: &Value, nft_ruleset: &str)
        -> Result<(), String>;
    fn local_health_probe(&self, cfg: &AppConfig) -> bool;
    fn teardown_transparent(&self);
}

pub struct DryRunApplier {
    pub fail_check: bool,
    pub fail_apply: bool,
    pub probe_ok: bool,
}

impl Default for DryRunApplier {
    fn default() -> Self {
        Self {
            fail_check: false,
            fail_apply: false,
            probe_ok: true,
        }
    }
}

impl RuntimeApplier for DryRunApplier {
    fn check_core_config(&self, _binary_path: &str, _config_json: &Value) -> Result<(), String> {
        if self.fail_check {
            Err("simulated sing-box check failure".to_string())
        } else {
            Ok(())
        }
    }

    fn apply_runtime(
        &self,
        _cfg: &AppConfig,
        _config_json: &Value,
        _nft_ruleset: &str,
    ) -> Result<(), String> {
        if self.fail_apply {
            Err("simulated runtime apply failure".to_string())
        } else {
            Ok(())
        }
    }

    fn local_health_probe(&self, _cfg: &AppConfig) -> bool {
        self.probe_ok
    }

    fn teardown_transparent(&self) {}
}

pub struct SystemApplier {
    pub run_dir: PathBuf,
}

impl SystemApplier {
    fn runtime_lock(&self) -> Result<fs::File, String> {
        fs::create_dir_all(&self.run_dir).map_err(|e|e.to_string())?;
        let lock=fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(self.run_dir.join("runtime.lock")).map_err(|e|e.to_string())?;
        lock.lock().map_err(|e|format!("runtime lock failed: {e}"))?;
        Ok(lock)
    }

    pub fn stop_runtime(&self) -> Result<(), String> {
        let _lock=self.runtime_lock()?;
        self.stop_core_process();
        cleanup_nftables_and_routes();
        Ok(())
    }

    fn pid_file(&self) -> PathBuf {
        self.run_dir.join("sing-box.pid")
    }

    #[cfg(target_os = "linux")]
    fn owns_core_pid(&self, pid: u32) -> bool {
        let Ok(raw) = fs::read(format!("/proc/{pid}/cmdline")) else { return false; };
        let args: Vec<&[u8]> = raw.split(|b|*b==0).collect();
        args.get(1)==Some(&b"run".as_slice()) && args.get(2)==Some(&b"-c".as_slice()) && args.get(3).map(|a|*a==self.run_dir.join("sing-box.json").to_string_lossy().as_bytes()).unwrap_or(false)
    }

    pub fn stop_core_process(&self) {
        let pid_path = self.pid_file();
        if let Ok(raw) = fs::read_to_string(&pid_path) {
            if let Ok(pid) = raw.trim().parse::<u32>() {
                if pid <= 1 { let _ = fs::remove_file(&pid_path); return; }
                #[cfg(target_os = "linux")]
                if !self.owns_core_pid(pid) { let _ = fs::remove_file(&pid_path); return; }
                let _ = std::process::Command::new("kill")
                    .arg(pid.to_string())
                    .output();
                // Wait for the old listener to close before spawning its replacement.
                // A fixed delay can race with sing-box shutdown after large rule sets load.
                for _ in 0..40 {
                    let stat = fs::read_to_string(format!("/proc/{pid}/stat"));
                    let exited = stat.as_ref().map(|s| s.rsplit_once(')').map(|(_,rest)| rest.trim_start().starts_with('Z')).unwrap_or(false)).unwrap_or(true);
                    if exited { break; }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                if fs::read_to_string(format!("/proc/{pid}/stat")).map(|s| !s.rsplit_once(')').map(|(_,r)| r.trim_start().starts_with('Z')).unwrap_or(false)).unwrap_or(false) {
                    let _ = std::process::Command::new("kill").args(["-9", &pid.to_string()]).output();
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
            let _ = fs::remove_file(&pid_path);
        }
    }

    pub fn core_process_running(&self) -> bool {
        let Some(pid) = fs::read_to_string(self.pid_file()).ok().and_then(|s| s.trim().parse::<u32>().ok()).filter(|p| *p > 1) else { return false; };
        #[cfg(target_os = "linux")]
        { self.owns_core_pid(pid) && fs::read_to_string(format!("/proc/{pid}/stat")).ok().and_then(|s|s.rsplit_once(')').map(|(_,r)|r.trim_start().starts_with('Z'))).map(|z|!z).unwrap_or(false) }
        #[cfg(not(target_os = "linux"))]
        { std::process::Command::new("kill").args(["-0", &pid.to_string()]).output().map(|o|o.status.success()).unwrap_or(false) }
    }

    fn start_core_process(&self, binary_path: &str, config_path: &PathBuf) -> Result<(), String> {
        self.stop_core_process();
        let log_path=self.run_dir.join("sing-box.log");
        if fs::metadata(&log_path).map(|m|m.len()>1024*1024).unwrap_or(false) { let _=fs::write(&log_path,b""); }
        let log_file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
            .map_err(|e| format!("open sing-box log failed: {e}"))?;
        let log_err = log_file
            .try_clone()
            .map_err(|e| format!("clone log handle failed: {e}"))?;

        let mut child = std::process::Command::new(binary_path)
            .args(["run", "-c", &config_path.to_string_lossy()])
            .stdout(std::process::Stdio::from(log_file))
            .stderr(std::process::Stdio::from(log_err))
            .spawn()
            .map_err(|e| format!("failed to spawn sing-box: {e}"))?;

        let pid = child.id();
        if let Err(e) = fs::write(self.pid_file(), pid.to_string()) {
            let _ = child.kill(); let _ = child.wait();
            return Err(format!("write core PID failed: {e}"));
        }
        // A dropped Child is not reaped. Retain a waiter so exited cores do not
        // accumulate as zombies or get mistaken for live processes by monitoring.
        std::thread::spawn(move || { let _ = child.wait(); });
        Ok(())
    }
}

impl RuntimeApplier for SystemApplier {
    fn prepare_rulesets(&self, cfg: &AppConfig) -> Result<(), String> {
        crate::rulesets::prepare(cfg)
    }

    fn check_core_config(&self, binary_path: &str, config_json: &Value) -> Result<(), String> {
        let _ = fs::create_dir_all(&self.run_dir);
        let candidate_path = self.run_dir.join("sing-box.candidate.json");
        let data = serde_json::to_string_pretty(config_json)
            .map_err(|e| format!("serialize candidate config failed: {e}"))?;
        fs::write(&candidate_path, data).map_err(|e| format!("write candidate failed: {e}"))?;
        crate::core_mgr::validate_singbox_config(binary_path, &candidate_path)
    }

    fn apply_runtime(
        &self,
        cfg: &AppConfig,
        config_json: &Value,
        nft_ruleset: &str,
    ) -> Result<(), String> {
        let _lock = self.runtime_lock()?;
        if self.run_dir.join("stopping").exists() { return Err("service is stopping".into()); }
        let active_path = self.run_dir.join("sing-box.json");
        let data = serde_json::to_string_pretty(config_json)
            .map_err(|e| format!("serialize active config failed: {e}"))?;
        fs::write(&active_path, data).map_err(|e| format!("write active config failed: {e}"))?;
        fs::write(self.run_dir.join("tungbox.nft"), nft_ruleset)
            .map_err(|e| format!("write nftables script failed: {e}"))?;

        if cfg.enabled {
            self.start_core_process(&cfg.core.binary_path, &active_path)?;
            // Wait briefly for Clash API to come up before applying firewall redirect
            let mut ready = false;
            for _ in 0..16 {
                if crate::core_mgr::clash_api_health_probe(
                    &cfg.core.clash_api_addr,
                    &cfg.core.clash_api_secret,
                ) && self.core_process_running() && std::path::Path::new(&format!("/sys/class/net/{}", cfg.tun.interface_name)).exists() {
                    ready = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            if !ready { return Err(format!("core did not become ready (process={}, api={}, tun={})",self.core_process_running(),crate::core_mgr::clash_api_health_probe(&cfg.core.clash_api_addr,&cfg.core.clash_api_secret),std::path::Path::new(&format!("/sys/class/net/{}",cfg.tun.interface_name)).exists())); }
            // The API and TUN checks alone do not prove the DNS inbound answers.
            // Probe it before redirecting LAN port 53 so a dead listener cannot
            // black-hole client DNS; the caller rolls back on Err.
            if !crate::core_mgr::dns_inbound_ready(cfg.dns.listen_port, std::time::Duration::from_secs(3)) {
                return Err(format!("core DNS inbound not answering on port {}", cfg.dns.listen_port));
            }
            crate::nftables::apply_managed_routes(cfg)?;
            crate::nftables::apply_nftables(nft_ruleset)?;
        } else {
            cleanup_nftables_and_routes();
            self.stop_core_process();
        }
        Ok(())
    }

    fn local_health_probe(&self, cfg: &AppConfig) -> bool {
        if !cfg.enabled {
            return true;
        }
        crate::core_mgr::clash_api_health_probe(&cfg.core.clash_api_addr, &cfg.core.clash_api_secret)
            && crate::core_mgr::dns_inbound_ready(cfg.dns.listen_port, std::time::Duration::from_secs(2))
    }

    fn teardown_transparent(&self) {
        let _ = self.stop_runtime();
    }
}

#[derive(Clone)]
pub struct DaemonState {
    pub data_dir: PathBuf,
    #[allow(dead_code)]
    pub run_dir: PathBuf,
    pub desired_config: AppConfig,
    pub active_config: AppConfig,
    pub last_known_good: AppConfig,
    pub degraded_reason: Option<String>,
    pub tasks: HashMap<String, TaskRecord>,
    pub idempotency_index: HashMap<String, String>,
    pub pending_task_id: Option<String>,
    pub logs: VecDeque<String>,
    task_seq: u64,
}

impl DaemonState {
    pub fn load(data_dir: PathBuf, run_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&data_dir).map_err(|e| format!("create data_dir failed: {e}"))?;
        fs::create_dir_all(&run_dir).map_err(|e| format!("create run_dir failed: {e}"))?;

        let cfg_path = data_dir.join("config.json");
        let lkg_path = data_dir.join("last_known_good.json");

        let desired_config = AppConfig::load_or_default(&cfg_path)?;
        let last_known_good = if lkg_path.exists() {
            AppConfig::load_or_default(&lkg_path)?
        } else {
            desired_config.clone()
        };

        Ok(Self {
            data_dir,
            run_dir,
            active_config: last_known_good.clone(),
            desired_config,
            last_known_good,
            degraded_reason: None,
            tasks: HashMap::new(),
            idempotency_index: HashMap::new(),
            pending_task_id: None,
            logs: VecDeque::with_capacity(256),
            task_seq: 0,
        })
    }

    pub fn push_log(&mut self, line: impl AsRef<str>) {
        let safe = crate::core_mgr::sanitize_log_line(line.as_ref());
        if self.logs.len() >= 256 {
            self.logs.pop_front();
        }
        self.logs.push_back(safe);
    }

    fn marker_path(&self) -> PathBuf {
        self.data_dir.join("tx_marker.json")
    }

    fn write_marker(&self, marker: &PersistentTxMarker) -> Result<(), String> {
        let path = self.marker_path();
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(marker)
            .map_err(|e| format!("serialize tx_marker failed: {e}"))?;
        fs::write(&tmp, text).map_err(|e| format!("write tx_marker failed: {e}"))?;
        fs::rename(&tmp, &path).map_err(|e| format!("commit tx_marker failed: {e}"))?;
        Ok(())
    }

    /// On boot/daemon restart: if persistent marker indicates an unconfirmed transaction
    /// was interrupted by crash/power loss, restore last_known_good automatically.
    pub fn recover_on_boot(&mut self, applier: &dyn RuntimeApplier) -> Result<bool, String> {
        let path = self.marker_path();
        if !path.exists() {
            return Ok(false);
        }
        let raw = fs::read_to_string(&path).map_err(|e| format!("read tx_marker failed: {e}"))?;
        let marker: PersistentTxMarker =
            serde_json::from_str(&raw).map_err(|e| format!("parse tx_marker failed: {e}"))?;

        if marker.state == "awaiting_confirm" {
            self.push_log(format!(
                "Boot recovery: detected unconfirmed transaction '{}', restoring revision {}",
                marker.task_id, self.last_known_good.revision
            ));
            let restore_cfg = self.last_known_good.clone();
            let outbounds = self.load_outbounds_for(&restore_cfg);
            applier.prepare_rulesets(&restore_cfg)?;
            let sb = self.runtime_config(&restore_cfg, &outbounds)?;
            let nft = render_nftables_ruleset(&restore_cfg);
            if let Err(err) = applier.apply_runtime(&restore_cfg, &sb, &nft) {
                applier.teardown_transparent();
                self.degraded_reason = Some(format!("boot recovery failed: {err}"));
            } else {
                self.desired_config = restore_cfg.clone();
                self.active_config = restore_cfg;
                let _ = self
                    .desired_config
                    .save_atomic(&self.data_dir.join("config.json"));
            }
            let _ = self.write_marker(&PersistentTxMarker {
                state: "rolled_back".to_string(),
                task_id: marker.task_id,
                confirmed_revision: self.last_known_good.revision,
                pending_revision: None,
                updated_at: now_unix(),
            });
            return Ok(true);
        }
        Ok(false)
    }

    /// Reconcile confirmed state on service startup and recover a crashed core.
    pub fn restore_runtime(&mut self, applier: &dyn RuntimeApplier) -> Result<(), String> {
        let cfg = self.active_config.clone();
        let result = (|| {
            if cfg.enabled { applier.prepare_rulesets(&cfg)?; }
            let config = self.runtime_config(&cfg, &self.load_outbounds_for(&cfg))?;
            if cfg.enabled { applier.check_core_config(&cfg.core.binary_path, &config)?; }
            applier.apply_runtime(&cfg, &config, &render_nftables_ruleset(&cfg))?;
            if !applier.local_health_probe(&cfg) { return Err("core failed local health check during recovery".into()); }
            Ok(())
        })();
        if let Err(error) = result {
            applier.teardown_transparent();
            return Err(error);
        }
        self.degraded_reason = None;
        Ok(())
    }

    /// Submit a candidate configuration change with revision conflict detection,
    /// idempotency key deduplication, sing-box validation, and timed confirmation.
    pub fn apply_candidate(
        &mut self,
        mut candidate: AppConfig,
        expected_revision: u64,
        idempotency_key: Option<String>,
        applier: &dyn RuntimeApplier,
    ) -> Result<TaskRecord, String> {
        if let Some(ref key) = idempotency_key {
            if let Some(existing_id) = self.idempotency_index.get(key) {
                if let Some(rec) = self.tasks.get(existing_id) {
                    return Ok(rec.clone());
                }
            }
        }

        if self.pending_task_id.is_some() {
            return Err("another network change is awaiting confirmation".to_string());
        }

        if expected_revision != self.active_config.revision {
            return Err(format!(
                "revision conflict: expected {}, current active revision is {}",
                expected_revision, self.active_config.revision
            ));
        }

        if candidate.lan_proxy.password == "********" {
            candidate.lan_proxy.password = self.active_config.lan_proxy.password.clone();
        }
        if candidate.core.clash_api_secret == "********" {
            candidate.core.clash_api_secret = self.active_config.core.clash_api_secret.clone();
        }
        candidate.normalize();
        candidate.validate()?;
        candidate.revision = self.active_config.revision + 1;

        self.task_seq += 1;
        let now = now_unix();
        let task_id = format!("tx-{now}-{}", self.task_seq);
        let mut record = TaskRecord {
            task_id: task_id.clone(),
            idempotency_key: idempotency_key.clone(),
            status: TaskStatus::Validating,
            step: "validate_config".to_string(),
            message: None,
            expected_revision,
            target_revision: candidate.revision,
            created_at: now,
            updated_at: now,
            confirm_deadline: None,
        };

        if candidate.enabled { applier.prepare_rulesets(&candidate)?; }
        let outbounds = self.load_outbounds_for(&candidate);
        let sb_json = match self.runtime_config(&candidate, &outbounds) {
            Ok(v) => v,
            Err(e) => {
                record.status = TaskStatus::Failed;
                record.message = Some(e.clone());
                self.store_task(record.clone());
                return Err(e);
            }
        };

        if candidate.enabled {
            if let Err(e) = applier.check_core_config(&candidate.core.binary_path, &sb_json) {
                record.status = TaskStatus::Failed;
                record.step = "sing_box_check".to_string();
                record.message = Some(e.clone());
                self.store_task(record.clone());
                return Err(e);
            }
        }

        let needs_confirm = candidate.requires_timed_confirmation(&self.active_config);
        let nft_ruleset = render_nftables_ruleset(&candidate);

        record.status = TaskStatus::Applying;
        record.step = "apply_runtime".to_string();
        record.updated_at = now_unix();

        if needs_confirm {
            // Write lightweight marker before mutating network so power loss triggers rollback
            self.write_marker(&PersistentTxMarker {
                state: "awaiting_confirm".to_string(),
                task_id: task_id.clone(),
                confirmed_revision: self.last_known_good.revision,
                pending_revision: Some(candidate.revision),
                updated_at: now_unix(),
            })?;
        }

        if let Err(e) = applier.apply_runtime(&candidate, &sb_json, &nft_ruleset) {
            self.push_log(format!("Apply failed on step apply_runtime: {e}; rolling back"));
            self.rollback_to_lkg(&mut record, &format!("apply failed: {e}"), applier);
            self.store_task(record.clone());
            return Ok(record);
        }

        if !applier.local_health_probe(&candidate) {
            self.push_log("Local health probe failed after apply; rolling back");
            self.rollback_to_lkg(&mut record, "local health probe failed", applier);
            self.store_task(record.clone());
            return Ok(record);
        }

        self.desired_config = candidate.clone();
        self.active_config = candidate.clone();
        self.degraded_reason = None;

        if needs_confirm {
            let deadline = now_unix() + candidate.confirm_timeout_sec;
            record.status = TaskStatus::AwaitingConfirm;
            record.step = "awaiting_confirm".to_string();
            record.confirm_deadline = Some(deadline);
            record.updated_at = now_unix();
            self.pending_task_id = Some(task_id.clone());
            self.store_task(record.clone());
            Ok(record)
        } else {
            self.commit_active(&mut record)?;
            self.store_task(record.clone());
            Ok(record)
        }
    }

    pub fn confirm_task(
        &mut self,
        task_id: &str,
        applier: &dyn RuntimeApplier,
    ) -> Result<TaskRecord, String> {
        if self.pending_task_id.as_deref() != Some(task_id) {
            return Err(format!("task '{task_id}' is not awaiting confirmation"));
        }
        let mut record = self
            .tasks
            .get(task_id)
            .cloned()
            .ok_or_else(|| format!("task '{task_id}' not found"))?;

        if !applier.local_health_probe(&self.active_config) {
            self.rollback_to_lkg(&mut record, "health probe failed at confirmation", applier);
            self.store_task(record.clone());
            return Ok(record);
        }

        self.commit_active(&mut record)?;
        self.store_task(record.clone());
        Ok(record)
    }

    /// Called periodically by daemon timer (or tests) to auto-rollback expired confirmations.
    pub fn check_confirmation_timeout(
        &mut self,
        now: u64,
        applier: &dyn RuntimeApplier,
    ) -> Option<TaskRecord> {
        let task_id = self.pending_task_id.clone()?;
        let deadline = self.tasks.get(&task_id)?.confirm_deadline?;
        if now < deadline {
            return None;
        }
        let mut record = self.tasks.get(&task_id)?.clone();
        self.push_log(format!(
            "Confirmation timed out for task '{task_id}', auto-rolling back to revision {}",
            self.last_known_good.revision
        ));
        self.rollback_to_lkg(&mut record, "confirmation timed out", applier);
        self.store_task(record.clone());
        Some(record)
    }

    fn commit_active(&mut self, record: &mut TaskRecord) -> Result<(), String> {
        self.last_known_good = self.active_config.clone();
        self.desired_config
            .save_atomic(&self.data_dir.join("config.json"))?;
        self.last_known_good
            .save_atomic(&self.data_dir.join("last_known_good.json"))?;
        self.write_marker(&PersistentTxMarker {
            state: "committed".to_string(),
            task_id: record.task_id.clone(),
            confirmed_revision: self.last_known_good.revision,
            pending_revision: None,
            updated_at: now_unix(),
        })?;
        self.pending_task_id = None;
        record.status = TaskStatus::Succeeded;
        record.step = "committed".to_string();
        record.confirm_deadline = None;
        record.updated_at = now_unix();
        Ok(())
    }

    fn rollback_to_lkg(
        &mut self,
        record: &mut TaskRecord,
        reason: &str,
        applier: &dyn RuntimeApplier,
    ) {
        let lkg = self.last_known_good.clone();
        let outbounds = self.load_outbounds_for(&lkg);
        let rollback_res = self.runtime_config(&lkg, &outbounds).and_then(|sb| {
            let nft = render_nftables_ruleset(&lkg);
            applier.apply_runtime(&lkg, &sb, &nft)
        });

        match rollback_res {
            Ok(()) => {
                self.active_config = lkg.clone();
                self.desired_config = lkg;
                self.degraded_reason = None;
                record.status = TaskStatus::RolledBack;
                record.step = "rolled_back".to_string();
                record.message = Some(reason.to_string());
                let _ = self.write_marker(&PersistentTxMarker {
                    state: "rolled_back".to_string(),
                    task_id: record.task_id.clone(),
                    confirmed_revision: self.last_known_good.revision,
                    pending_revision: None,
                    updated_at: now_unix(),
                });
            }
            Err(rb_err) => {
                // Degraded fallback: strip all transparent proxy rules so router stays reachable
                applier.teardown_transparent();
                self.active_config.enabled = false;
                self.degraded_reason = Some(format!(
                    "rollback failed ({rb_err}); transparent proxy disabled for safety"
                ));
                record.status = TaskStatus::Failed;
                record.step = "degraded".to_string();
                record.message = self.degraded_reason.clone();
                let _ = self.write_marker(&PersistentTxMarker {
                    state: "degraded".to_string(),
                    task_id: record.task_id.clone(),
                    confirmed_revision: self.last_known_good.revision,
                    pending_revision: None,
                    updated_at: now_unix(),
                });
            }
        }
        self.pending_task_id = None;
        record.confirm_deadline = None;
        record.updated_at = now_unix();
    }

    fn runtime_config(&self, cfg: &AppConfig, outbounds: &[Value]) -> Result<Value, String> {
        let lan_proxy_addr = if cfg.is_lan_proxy_effective() {
            crate::network::interface_ipv4(&cfg.lan_proxy.interface)
                .ok()
                .map(|addr| addr.to_string())
        } else {
            None
        };
        let mut doc = crate::generator::generate_singbox_config_with_lan_addr(
            cfg,
            outbounds,
            lan_proxy_addr.as_deref(),
        )?;
        if let Some(meta) = cfg.active_subscription.as_deref().and_then(|id| crate::subscription::load_subscription_meta(&self.data_dir, id).ok()) {
            if let Some(groups) = doc["outbounds"].as_array_mut() {
                for group in groups {
                    if group["type"] != "selector" { continue; }
                    if let Some(selected) = group["tag"].as_str().and_then(|tag| meta.selected_outbounds.get(tag)) {
                        if group["outbounds"].as_array().map(|xs| xs.iter().any(|v|v.as_str()==Some(selected.as_str()))).unwrap_or(false) {
                            group["default"] = serde_json::json!(selected);
                        }
                    }
                }
            }
        }
        Ok(doc)
    }

    fn load_outbounds_for(&self, cfg: &AppConfig) -> Vec<Value> {
        let Some(sub_id) = cfg.active_subscription.as_deref() else {
            return Vec::new();
        };
        load_subscription_outbounds(&self.data_dir, sub_id).unwrap_or_default()
    }

    fn store_task(&mut self, record: TaskRecord) {
        if let Some(ref key) = record.idempotency_key {
            self.idempotency_index
                .insert(key.clone(), record.task_id.clone());
        }
        self.tasks.insert(record.task_id.clone(), record);
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod lifecycle_regression_tests {
    use super::*;
    use crate::subscription::{save_subscription, SubscriptionMeta};
    use serde_json::json;
    #[test]
    fn recovery_preserves_selected_node_and_disabled_state() {
        let base=std::env::temp_dir().join(format!("tungbox-recovery-{}-{}",std::process::id(),now_unix()));
        let mut state=DaemonState::load(base.join("data"),base.join("run")).unwrap();
        let meta=SubscriptionMeta{id:"test".into(),name:"test".into(),source_type:"text".into(),source_url:None,node_count:2,updated_at:0,last_error:None,selected_outbounds:std::collections::BTreeMap::from([("proxy".into(),"second".into())])};
        let outbounds=vec![json!({"type":"socks","tag":"first","server":"127.0.0.1","server_port":1}),json!({"type":"socks","tag":"second","server":"127.0.0.1","server_port":2})];
        save_subscription(&state.data_dir,&meta,&outbounds).unwrap();
        state.active_config.active_subscription=Some("test".into());
        assert_eq!(state.runtime_config(&state.active_config,&outbounds).unwrap()["outbounds"][0]["default"],"second");
        // Disabled startup must work even if the core is absent or invalid.
        let applier=DryRunApplier{fail_check:true,..Default::default()};
        assert!(state.restore_runtime(&applier).is_ok());
        assert!(!state.active_config.enabled);
        let _=fs::remove_dir_all(base);
    }
}

#[cfg(test)]
mod failed_recovery_regression_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool,Ordering};
    struct Broken {cleaned:AtomicBool}
    impl RuntimeApplier for Broken {
        fn check_core_config(&self,_:&str,_:&Value)->Result<(),String>{Ok(())}
        fn apply_runtime(&self,_:&AppConfig,_:&Value,_:&str)->Result<(),String>{Err("partial routing failure".into())}
        fn local_health_probe(&self,_:&AppConfig)->bool{true}
        fn teardown_transparent(&self){self.cleaned.store(true,Ordering::SeqCst);}
    }
    #[test]
    fn failed_recovery_cleans_partial_runtime() {
        let base=std::env::temp_dir().join(format!("tungbox-failed-recovery-{}",std::process::id()));
        let mut state=DaemonState::load(base.join("data"),base.join("run")).unwrap();
        let applier=Broken{cleaned:AtomicBool::new(false)};
        assert!(state.restore_runtime(&applier).is_err());
        assert!(applier.cleaned.load(Ordering::SeqCst));
        let _=fs::remove_dir_all(base);
    }

    #[test]
    fn runtime_config_succeeds_without_lan_ipv4() {
        let base=std::env::temp_dir().join(format!("tungbox-lan-fallback-{}",std::process::id()));
        let state=DaemonState::load(base.join("data"),base.join("run")).unwrap();
        let mut cfg=AppConfig::default();
        cfg.enabled=true;
        cfg.lan_proxy.enabled=true;
        cfg.lan_proxy.interface="tb-missing0".into();
        let doc=state.runtime_config(&cfg,&[]).unwrap();
        let inbounds=doc["inbounds"].as_array().unwrap();
        assert!(inbounds.iter().any(|v|v["tag"]=="tun-in"));
        assert!(!inbounds.iter().any(|v|v["tag"]=="lan-mixed-in"));
        let _=fs::remove_dir_all(base);
    }
}
