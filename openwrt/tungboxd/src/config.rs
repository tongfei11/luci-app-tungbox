use serde::{Deserialize, Serialize};
use std::fs;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutboundMode {
    Rule,
    Global,
    Direct,
}

impl Default for OutboundMode {
    fn default() -> Self {
        Self::Rule
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DnsMode {
    Fakeip,
    RedirHost,
}

impl Default for DnsMode {
    fn default() -> Self {
        Self::Fakeip
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransparentRouteMode {
    Nftables,
    AutoRedirect,
}

impl Default for TransparentRouteMode {
    fn default() -> Self {
        Self::Nftables
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DevicePolicy {
    Rule,
    ForceProxy,
    Bypass,
    Block,
}

impl Default for DevicePolicy {
    fn default() -> Self {
        Self::Bypass
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRule {
    pub mac: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ipv4: Option<String>,
    #[serde(default)]
    pub ipv6: Option<String>,
    #[serde(default)]
    pub policy: DevicePolicy,
    /// Optional target proxy group when policy is ForceProxy
    #[serde(default)]
    pub outbound_group: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanProxyConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_lan_iface")]
    pub interface: String,
    #[serde(default = "default_lan_listen")]
    pub listen_addr: String,
    #[serde(default = "default_lan_port")]
    pub port: u16,
    #[serde(default)]
    pub auth_enabled: bool,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
}

fn default_lan_iface() -> String {
    "br-lan".to_string()
}
fn default_lan_listen() -> String {
    "192.168.1.1".to_string()
}
fn default_lan_port() -> u16 {
    7890
}

impl Default for LanProxyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            interface: default_lan_iface(),
            listen_addr: default_lan_listen(),
            port: default_lan_port(),
            auth_enabled: false,
            username: String::new(),
            password: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TunConfig {
    #[serde(default = "default_tun_iface")]
    pub interface_name: String,
    #[serde(default = "default_tun_stack")]
    pub stack: String,
    #[serde(default = "default_tun_mtu")]
    pub mtu: u16,
    #[serde(default)]
    pub strict_route: bool,
    #[serde(default)]
    pub endpoint_independent_nat: bool,
    #[serde(default = "default_route_exclude")]
    pub route_exclude: Vec<String>,
}

fn default_tun_iface() -> String {
    "tun_tungbox".to_string()
}
fn default_tun_stack() -> String {
    "mixed".to_string()
}
fn default_tun_mtu() -> u16 {
    1500
}
fn default_route_exclude() -> Vec<String> {
    vec![
        "10.0.0.0/8".to_string(),
        "100.64.0.0/10".to_string(),
        "127.0.0.0/8".to_string(),
        "169.254.0.0/16".to_string(),
        "172.16.0.0/12".to_string(),
        "192.168.0.0/16".to_string(),
        "::1/128".to_string(),
        "fc00::/7".to_string(),
        "fe80::/10".to_string(),
    ]
}

impl Default for TunConfig {
    fn default() -> Self {
        Self {
            interface_name: default_tun_iface(),
            stack: default_tun_stack(),
            mtu: default_tun_mtu(),
            strict_route: false,
            endpoint_independent_nat: false,
            route_exclude: default_route_exclude(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsConfig {
    #[serde(default = "default_local_dns")]
    pub local_server: String,
    #[serde(default = "default_proxy_dns")]
    pub proxy_server: String,
    #[serde(default = "default_dns_strategy")]
    pub strategy: String,
    #[serde(default)]
    pub ipv4_only_domains: Vec<String>,
    #[serde(default = "default_fakeip_range")]
    pub fakeip_range: String,
    #[serde(default = "default_fakeip_range6")]
    pub fakeip_range6: String,
    #[serde(default = "default_fakeip_excludes")]
    pub fakeip_excludes: Vec<String>,
    #[serde(default = "default_dns_listen_port")]
    pub listen_port: u16,
    #[serde(default = "default_dnsmasq_port")]
    pub dnsmasq_port: u16,
    #[serde(default)]
    pub custom_hosts: Vec<HostEntry>,
    #[serde(default)]
    pub read_system_hosts: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostEntry {
    pub domain: String,
    pub ip: String,
}

fn default_local_dns() -> String {
    "223.5.5.5".to_string()
}
fn default_proxy_dns() -> String {
    "https://1.1.1.1/dns-query".to_string()
}
fn default_dns_strategy() -> String {
    "prefer_ipv4".to_string()
}
fn default_fakeip_range() -> String {
    "198.18.0.0/15".to_string()
}
fn default_fakeip_range6() -> String {
    "2001:2::/48".to_string()
}
fn default_fakeip_excludes() -> Vec<String> {
    vec![
        "lan".to_string(),
        "local".to_string(),
        "arpa".to_string(),
        "ntp.org".to_string(),
        "msftncsi.com".to_string(),
        "msftconnecttest.com".to_string(),
    ]
}
fn default_dns_listen_port() -> u16 {
    1053
}
fn default_dnsmasq_port() -> u16 {
    53
}

impl Default for DnsConfig {
    fn default() -> Self {
        Self {
            local_server: default_local_dns(),
            proxy_server: default_proxy_dns(),
            strategy: default_dns_strategy(),
            ipv4_only_domains: Vec::new(),
            fakeip_range: default_fakeip_range(),
            fakeip_range6: default_fakeip_range6(),
            fakeip_excludes: default_fakeip_excludes(),
            listen_port: default_dns_listen_port(),
            dnsmasq_port: default_dnsmasq_port(),
            custom_hosts: Vec::new(),
            read_system_hosts: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreConfig {
    #[serde(default = "default_core_bin")]
    pub binary_path: String,
    #[serde(default = "default_clash_api_addr")]
    pub clash_api_addr: String,
    #[serde(default = "default_clash_secret")]
    pub clash_api_secret: String,
    #[serde(default)]
    pub auto_refresh_interval_min: u32,
    #[serde(default = "default_true")]
    pub proxy_first_fetch: bool,
}

fn default_core_bin() -> String {
    "/usr/bin/sing-box".to_string()
}
fn default_clash_api_addr() -> String {
    "127.0.0.1:9090".to_string()
}
fn default_clash_secret() -> String {
    "tungbox-local-secret".to_string()
}
fn default_true() -> bool {
    true
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            binary_path: default_core_bin(),
            clash_api_addr: default_clash_api_addr(),
            clash_api_secret: default_clash_secret(),
            auto_refresh_interval_min: 0,
            proxy_first_fetch: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomRule {
    pub id: String,
    pub match_type: String,
    pub value: String,
    pub outbound: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl CustomRule {
    pub fn is_unsupported_on_router(&self) -> bool {
        matches!(
            self.match_type.to_ascii_lowercase().as_str(),
            "process_name" | "process_path"
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomRuleSet {
    pub content: String,
    pub updated_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub custom_rule_sets: BTreeMap<String, CustomRuleSet>,
    #[serde(default = "default_rule_set_urls")]
    pub rule_set_urls: BTreeMap<String, String>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub outbound_mode: OutboundMode,
    #[serde(default)]
    pub dns_mode: DnsMode,
    #[serde(default)]
    pub active_subscription: Option<String>,
    #[serde(default = "default_revision")]
    pub revision: u64,
    #[serde(default = "default_confirm_timeout")]
    pub confirm_timeout_sec: u64,
    #[serde(default)]
    pub router_self_proxy: bool,
    #[serde(default)]
    pub transparent_route_mode: TransparentRouteMode,
    #[serde(default)]
    pub default_device_policy: DevicePolicy,
    #[serde(default)]
    pub lan_proxy: LanProxyConfig,
    #[serde(default)]
    pub tun: TunConfig,
    #[serde(default)]
    pub dns: DnsConfig,
    #[serde(default)]
    pub core: CoreConfig,
    #[serde(default)]
    pub devices: Vec<DeviceRule>,
    #[serde(default)]
    pub custom_rules: Vec<CustomRule>,
}

pub fn default_rule_set_urls() -> BTreeMap<String, String> {
    ["geosite-private", "geosite-cn", "geoip-cn", "geosite-geolocation-!cn"].iter().map(|tag| {
        let repo = if *tag == "geoip-cn" { "sing-geoip" } else { "sing-geosite" };
        (tag.to_string(), format!("https://raw.githubusercontent.com/SagerNet/{repo}/rule-set/{tag}.srs"))
    }).collect()
}

fn default_revision() -> u64 {
    1
}
fn default_confirm_timeout() -> u64 {
    90
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            rule_set_urls: default_rule_set_urls(),
            custom_rule_sets: BTreeMap::new(),
            enabled: false,
            outbound_mode: OutboundMode::Rule,
            dns_mode: DnsMode::Fakeip,
            active_subscription: None,
            revision: 1,
            confirm_timeout_sec: 90,
            router_self_proxy: false,
            transparent_route_mode: TransparentRouteMode::Nftables,
            default_device_policy: DevicePolicy::Bypass,
            lan_proxy: LanProxyConfig::default(),
            tun: TunConfig::default(),
            dns: DnsConfig::default(),
            core: CoreConfig::default(),
            devices: Vec::new(),
            custom_rules: Vec::new(),
        }
    }
}

impl AppConfig {
    pub fn patch_settings(&self, section: &str, values: &serde_json::Value) -> Result<Self, String> {
        let values = values.as_object().ok_or("settings values must be an object")?;
        let (target, allowed): (&str, &[&str]) = match section {
            "dns" => ("dns", &["local_server", "proxy_server", "strategy", "fakeip_range", "ipv4_only_domains"]),
            "tun" => ("", &["transparent_route_mode", "mtu", "stack", "router_self_proxy"]),
            "core" => ("core", &["binary_path", "proxy_first_fetch"]),
            "rulesets" => ("rule_set_urls", &["geosite-private", "geosite-cn", "geoip-cn", "geosite-geolocation-!cn"]),
            _ => return Err("unknown settings section".into()),
        };
        let mut doc = serde_json::to_value(self).map_err(|e| e.to_string())?;
        for (key, value) in values {
            if !allowed.contains(&key.as_str()) { return Err(format!("field {key} is not allowed in {section}")); }
            if section == "tun" {
                if key == "mtu" || key == "stack" { doc["tun"][key] = value.clone(); }
                else { doc[key] = value.clone(); }
            } else { doc[target][key] = value.clone(); }
        }
        let next: Self = serde_json::from_value(doc).map_err(|e| e.to_string())?;
        next.validate()?;
        Ok(next)
    }

    /// Load config from JSON file, falling back to safe defaults if missing.
    pub fn load_or_default(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path).map_err(|e| format!("read config failed: {e}"))?;
        let mut cfg: Self =
            serde_json::from_str(&raw).map_err(|e| format!("parse config failed: {e}"))?;
        cfg.normalize();
        Ok(cfg)
    }

    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create config dir failed: {e}"))?;
        }
        let tmp = path.with_extension("json.tmp");
        let data = serde_json::to_string_pretty(self)
            .map_err(|e| format!("serialize config failed: {e}"))?;
        fs::write(&tmp, data).map_err(|e| format!("write temp config failed: {e}"))?;
        fs::rename(&tmp, path).map_err(|e| format!("commit config failed: {e}"))?;
        Ok(())
    }

    pub fn normalize(&mut self) {
        for dev in &mut self.devices {
            dev.mac = normalize_mac(&dev.mac);
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.dns.ipv4_only_domains.len() > 256 {
            return Err("IPv4 域名策略最多支持 256 项".into());
        }
        for domain in &self.dns.ipv4_only_domains {
            if domain.is_empty() || domain.len() > 253 || domain.split('.').any(|label|
                label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-')
                    || !label.chars().all(|character| character.is_ascii_alphanumeric() || character == '-')) {
                return Err(format!("无效的 IPv4 策略域名：{domain}，请填写普通域名，不含协议或通配符"));
            }
        }
        if self.custom_rule_sets.len() > 32 { return Err("最多支持 32 个自定义规则集".into()); }
        let mut total_bytes = 0;
        for (tag, set) in &self.custom_rule_sets {
            crate::rulesets::validate_custom(tag, &set.content)?;
            total_bytes += set.content.len();
        }
        if total_bytes > 1024 * 1024 { return Err("自定义规则集总大小不能超过 1 MiB".into()); }
        for rule in &self.custom_rules {
            if rule.match_type == "rule_set" && !self.rule_set_urls.contains_key(&rule.value) && !self.custom_rule_sets.contains_key(&rule.value) {
                return Err(format!("规则引用了不存在的规则集：{}", rule.value));
            }
        }
        let defaults = default_rule_set_urls();
        if self.rule_set_urls.len() != 4 || self.rule_set_urls.iter().any(|(tag, url)|
            !defaults.contains_key(tag) || !(url.starts_with("https://") || url.starts_with("http://")) || url.chars().any(char::is_whitespace)) {
            return Err("four known rule sets with HTTP(S) URLs are required".into());
        }
        for interface in [&self.tun.interface_name, &self.lan_proxy.interface] {
            if interface.is_empty() || interface.len() > 15 || !interface.chars().all(|c|c.is_ascii_alphanumeric() || "_-.".contains(c)) {
                return Err("invalid network interface name".into());
            }
        }
        if self.tun.mtu < 576 || self.tun.mtu > 9000 {
            return Err(format!("invalid TUN MTU {}, expected 576..=9000", self.tun.mtu));
        }
        if !is_loopback_addr(&self.core.clash_api_addr) {
            return Err(format!(
                "Clash API address '{}' must bind to loopback (127.0.0.1 or [::1])",
                self.core.clash_api_addr
            ));
        }
        if self.lan_proxy.port == 0 {
            return Err("LAN proxy port cannot be 0".to_string());
        }
        if self.lan_proxy.listen_addr == "0.0.0.0" || self.lan_proxy.listen_addr == "::" {
            return Err(
                "LAN proxy must bind to a specific LAN address, not 0.0.0.0 or ::".to_string(),
            );
        }
        if self.lan_proxy.auth_enabled
            && (self.lan_proxy.username.trim().is_empty()
                || self.lan_proxy.password.trim().is_empty())
        {
            return Err("LAN proxy auth enabled but username or password is empty".to_string());
        }
        for dev in &self.devices {
            if !is_valid_mac(&dev.mac) {
                return Err(format!("invalid MAC address: {}", dev.mac));
            }
        }
        Ok(())
    }

    /// True if changing from `old` to `self` can interrupt management/DNS connectivity
    /// and therefore requires timed LuCI confirmation before permanent commit.
    /// When transparent proxy is disabled both before and after, edits do not mutate
    /// live router networking and can be saved immediately without confirmation.
    pub fn requires_timed_confirmation(&self, old: &Self) -> bool {
        if !self.enabled && !old.enabled {
            return false;
        }
        self.enabled != old.enabled
            || self.dns_mode != old.dns_mode
            || self.dns != old.dns
            || self.rule_set_urls != old.rule_set_urls
            || self.tun != old.tun
            || self.core != old.core
            || self.default_device_policy != old.default_device_policy
            || self.devices != old.devices
            || self.router_self_proxy != old.router_self_proxy
            || self.transparent_route_mode != old.transparent_route_mode
    }

    /// LAN proxy is only effective when transparent proxy (main service) is enabled.
    pub fn is_lan_proxy_effective(&self) -> bool {
        self.enabled && self.lan_proxy.enabled
    }

    /// Return a sanitized copy safe for read-only RPC responses.
    pub fn redacted(&self) -> Self {
        let mut copy = self.clone();
        if !copy.lan_proxy.password.is_empty() {
            copy.lan_proxy.password = "********".to_string();
        }
        if !copy.core.clash_api_secret.is_empty() {
            copy.core.clash_api_secret = "********".to_string();
        }
        copy
    }
}

pub fn normalize_mac(raw: &str) -> String {
    raw.trim().replace('-', ":").to_ascii_lowercase()
}

pub fn is_valid_mac(mac: &str) -> bool {
    let parts: Vec<&str> = mac.split(':').collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
}

pub fn is_loopback_addr(addr: &str) -> bool {
    let trimmed = addr.trim();
    trimmed.starts_with("127.0.0.1:")
        || trimmed.starts_with("[::1]:")
        || trimmed.starts_with("localhost:")
}
