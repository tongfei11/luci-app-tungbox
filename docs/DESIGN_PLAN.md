# `luci-app-tungbox` 完整架构与实施设计方案

> 版本：v0.1（初始架构方案）  
> 参考基线：TungBox `0.4.1(0309)`（Swift 6 / macOS，内置 `sing-box 1.14.2`）  
> 目标平台：OpenWrt 24.10（`opkg` / `.ipk`）与 OpenWrt 25.12（`apk` / `.apk`）  
> 核心技术栈：Go 静态辅助工具（`tungbox-ctl`）+ `procd` + `rpcd`（ucode）+ LuCI JS + `sing-box`

---

## 1. 项目定位与设计原则

### 1.1 核心目标

将 TungBox 在 macOS 上经过验证的代理管理逻辑完整移植到 OpenWrt 路由器：

1. **体验克制一致**：保留 TungBox「开箱即用、只暴露高频核心项、隐藏易误配底层字段」的设计哲学。
2. **路由器原生可靠**：基于 `procd`、`fw4`（nftables）、`dnsmasq` 与 `ubus/rpcd` 深度集成，支持断电重启自恢复、配置校验失败自动回滚、关闭代理无损还原网络。
3. **逻辑高保真复用**：通过 Go 静态二进制 `tungbox-ctl` 复刻 TungBox 的订阅解析、Clash YAML 转换、单订阅规则投影、DNS/Fake-IP/Hosts 生成，并以 TungBox 现有单元测试构建等价黄金测试集（Golden Tests）。
4. **双版本无缝打包**：一套源码结构同时产出 OpenWrt 24.10 `.ipk` 与 OpenWrt 25.12 `.apk`，并适配目标固件的 `sing-box` 版本差异（1.12.x～1.14.x）。

### 1.2 功能映射边界（TungBox macOS → OpenWrt）

| TungBox 模块 | macOS 实现 | OpenWrt（`luci-app-tungbox`）映射方案 | 变更说明 |
|---|---|---|---|
| **核心运行方式** | 用户代理 + TUN Daemon 双实例 | **单 `sing-box` 实例**（`procd` 托管） | 路由器内存受限，单实例同时承载 Mixed 代理端口与透明代理，避免双份配置与内存翻倍 |
| **系统代理 / TUN 开关** | 两个独立开关 | **「代理端口（HTTP/SOCKS）」与「局域网透明代理」两个独立开关** | 可单独开启端口供局域网设备手动指代理，或开启透明代理接管全网流量 |
| **出站模式** | Rule / Global / Direct 实时切换 | 原样保留，经 `rpcd` → 本地 Clash API 实时切换 | `clash_mode` 规则与 `全局` selector 生成逻辑完全一致 |
| **订阅管理** | URL / 文件 / 剪贴板导入；sing-box JSON / Base64 JSON / Clash YAML；定时刷新；流量与到期解析 | 原样保留（剪贴板改为 Web 文本框粘贴导入；定时刷新由 `cron` / `procd` 触发 `tungbox-ctl`） | 每个订阅独立目录、基础配置、自定义规则与规则集 |
| **节点与测速** | Selector / URLTest / Fallback 展示、单节点/分组/全部测速、延迟与当前选中同步 | 原样保留，经 `rpcd` 代理 Clash API | 支持 `urlTestURL`、`interval`、`tolerance` 配置 |
| **规则与规则集** | 域名/后缀/关键字/通配符/正则/CIDR/LAN/RULE-SET/进程；单订阅自定义规则集；远程 SRS 缓存 | 保留全部网络层与规则集能力；**进程规则替换为「局域网设备分流（源 IP / MAC / 子网）」** | 路由器无法感知客户端进程名，设备级分流更符合网关场景 |
| **DNS / Fake-IP / Hosts** | 国内/国外上游、解析策略、Fake-IP 网段与排除、自定义 Hosts 与系统 Hosts | 保留全部策略，并与 OpenWrt **`dnsmasq` 联动** | 保护 `.lan`/`.local` 局域网解析与 DHCP 静态租约，关闭代理自动恢复 `dnsmasq` |
| **连接与日志** | 实时连接列表/搜索/断连；应用+Core 汇总日志与级别过滤 | 保留连接管理与日志查看（`logread` + `sing-box` 日志文件过滤） | LuCI 端分页/限流读取，避免低配路由器浏览器卡顿 |
| **状态栏 / 外观 / 应用更新** | macOS 菜单栏、MD3 主题、GitHub App 更新 | 状态入口集成到 **LuCI Overview 状态卡片**；复用 LuCI 原生主题 | 不做 macOS 专属 UI 逻辑 |

---

## 2. 总体系统架构

```mermaid
flowchart TD
    Browser["浏览器 (LuCI Web UI)"] -->|"HTTPS / ubus RPC (受 ACL 保护)"| RPCD["rpcd (ucode: luci.tungbox)"]
    RPCD -->|"配置/订阅/校验/规则操作"| CTL["tungbox-ctl (Go 静态单文件 CLI)"]
    RPCD -->|"实时模式/节点/测速/连接"| ClashAPI["sing-box Clash API (127.0.0.1:9090 + secret)"]
    RPCD -->|"启停/重载/状态"| InitD["/etc/init.d/tungbox (procd)"]

    CTL -->|"读写全局与开关配置"| UCI["UCI (/etc/config/tungbox)"]
    CTL -->|"读写订阅与自定义规则"| DataDir["/etc/tungbox/ (profiles, rules, rulesets)"]
    CTL -->|"下载缓存 SRS"| CacheDir["/var/cache/tungbox/rulesets/"]
    CTL -->|"原子生成 + sing-box check 校验"| RunCfg["/var/run/tungbox/config.json"]

    InitD -->|"守护进程 & 崩溃重启"| SingBox["sing-box 单实例"]
    InitD -->|"透明代理启用/停用钩子"| FW4["fw4 (nftables) & 路由策略"]
    InitD -->|"DNS 接管与恢复钩子"| Dnsmasq["dnsmasq"]
    SingBox --- RunCfg
    SingBox --- ClashAPI
```

### 2.1 为什么选择「Go 静态 CLI + `procd` + LuCI JS」

1. **零脚本运行环境依赖**：OpenWrt 路由器上没有 Swift，且 `jq`/Python/Node 在小闪存设备上开销大；Go 编译为单一静态二进制（`CGO_ENABLED=0` + `-ldflags="-s -w"`，按需 UPX/裁剪后约 3~5 MB），开箱即用。
2. **与 TungBox 逻辑 1:1 对齐**：Clash YAML 解析、11 种代理协议（VMess/VLESS/Trojan/SS/Hysteria/Hysteria2/TUIC/AnyTLS/Naive/HTTP/SOCKS）及其传输/TLS/uTLS/Reality/ECH/Multiplex 参数转换、复杂规则投影与旧配置修复，用 Go 强类型实现最易维护且可直接跑单元测试。
3. **不常驻内存**：`tungbox-ctl` 仅在「配置变更、订阅刷新、校验生成」时短时运行，日常转发期间内存中**只有 `sing-box` 一个核心进程**，不额外占用常驻 RAM。
4. **原生 LuCI 架构**：前端采用 OpenWrt 24.10 / 25.12 标准客户端渲染 LuCI JS（`luci.view` + `form.Map` / 自定义视图），通过 `rpcd` ucode 暴露受鉴权的 `ubus` 方法，符合上游 OpenWrt 规范。

---

## 3. 目录结构与 OpenWrt 双版本打包方案

### 3.1 仓库目录规划

```text
luci-app-tungbox/
├── docs/
│   └── DESIGN_PLAN.md                 # 本文档
├── tungbox-ctl/                       # Go 后端核心引擎（独立 Go Module）
│   ├── go.mod
│   ├── cmd/tungbox-ctl/main.go        # CLI 入口（子命令：render/check/sub/rule/dns/compat）
│   ├── internal/
│   │   ├── model/                     # 对齐 TungBox Models.swift
│   │   ├── parser/                    # sing-box JSON / Base64 / Clash YAML 转换器
│   │   ├── projector/                 # 规则投影、自定义规则集、Clash Mode、Hosts 注入
│   │   ├── dns/                       # DNS / Fake-IP / Hosts 配置生成与校验
│   │   ├── tun/                       # OpenWrt 透明代理入站（TUN+auto_redirect / TProxy）生成
│   │   ├── compat/                    # sing-box 1.12~1.14 版本探测与字段兼容修复
│   │   ├── ruleset/                   # SRS 规则集缓存与校验
│   │   ├── uci/                       # UCI 配置读取/快照
│   │   └── store/                     # /etc/tungbox 持久化管理与原子回滚
│   └── testdata/                      # 从 TungBox Swift 测试提取的黄金测试样例
├── package/                           # OpenWrt Package 定义（标准 feed 结构）
│   ├── tungbox-ctl/
│   │   └── Makefile                   # 编译/打包 tungbox-ctl（支持本地交叉编译与 SDK）
│   └── luci-app-tungbox/
│       ├── Makefile                   # LuCI 应用包（同时兼容 24.10 ipk 与 25.12 apk）
│       ├── root/
│       │   ├── etc/config/tungbox     # 默认 UCI 配置
│       │   ├── etc/init.d/tungbox     # procd 服务脚本（含启动前检查与回滚）
│       │   ├── etc/hotplug.d/iface/99-tungbox # WAN 变化联动
│       │   ├── usr/libexec/tungbox/   # dnsmasq/fw4 联动脚本与紧急恢复脚本
│       │   ├── usr/share/rpcd/ucode/luci.tungbox # ubus RPC 服务
│       │   ├── usr/share/rpcd/acl.d/luci-app-tungbox.json
│       │   └── usr/share/luci/menu.d/luci-app-tungbox.json
│       ├── htdocs/luci-static/resources/
│       │   ├── view/tungbox/          # LuCI JS 页面（overview/subs/nodes/rules/dns/conns/logs/settings）
│       │   └── tungbox/               # 共享 RPC 客户端、格式化工具、样式
│       └── po/zh_Hans/tungbox.po      # 中文翻译
└── .github/
    └── workflows/
        ├── test.yml                   # Go 单元测试 + 黄金样例比对 + shellcheck + LuCI 语法检查
        └── release.yml                # OpenWrt 24.10 (.ipk) & 25.12 (.apk) 多架构打包发布
```

### 3.2 OpenWrt 24.10（`.ipk`）与 25.12（`.apk`）双兼容策略

OpenWrt 25.12 将包管理器从 `opkg` 切换为 **Alpine Package Keeper（`apk`）**，但底层构建系统依然使用 OpenWrt Makefile / SDK：

1. **Makefile 统一规范**：
   - `luci-app-tungbox/Makefile` 使用标准 `$(TOPDIR)/feeds/luci/luci.mk` 规范，`PKG_ARCH:=all`（纯 JS/ucode/脚本，架构无关）。
   - `tungbox-ctl/Makefile` 单独按 CPU 架构构建（`x86_64`、`aarch64_generic`、`aarch64_cortex-a53`、`arm_cortex-a7_neon-vfpv4`、`mipsel_24kc` 等），由 `luci-app-tungbox` 通过 `LUCI_DEPENDS:=+tungbox-ctl +sing-box +ca-bundle +kmod-tun +kmod-nft-tproxy` 依赖拉取。
   - 不在 `postinst`/`prerm` 中硬编码 `opkg` 命令；所有安装后初始化（如 `uci-defaults`、清理 LuCI 缓存 `/tmp/luci-indexcache`）使用 OpenWrt 通用的 `/etc/uci-defaults/99-luci-app-tungbox`。
2. **CI 双 SDK 构建矩阵**：
   - 使用 `openwrt/sdk:24.10.x` 生成 `.ipk` 包；
   - 使用 `openwrt/sdk:25.12.x` 生成 OpenWrt `.apk` 包；
   - Release 资产按 `openwrt-24.10-ipk` 与 `openwrt-25.12-apk` 分类归档，并提供校验和（`SHA256SUMS`）。

### 3.3 `sing-box` 版本兼容矩阵

- **已知差异**：TungBox `0.4.1` 内置 `sing-box 1.14.2`，而 OpenWrt 25.12 官方 packages 源当前提供 `sing-box 1.13.21`（24.10 源可能更旧或需用户安装较新核心）。
- **应对策略**：
  1. `tungbox-ctl` 渲染配置前先执行 `sing-box version` 解析主/次版本号（要求 `>= 1.12.0`；检测到 `< 1.12.0` 时在 LuCI 明确告警并提示升级核心）。
  2. 在 `internal/compat` 中按实测版本号做特性门控（例如 `dns.servers` 新格式、`route.default_domain_resolver`、`tun.auto_redirect` 参数字段、Legacy 字段自动迁移），确保同一份订阅在 `1.13.x` 与 `1.14.x` 上都能通过 `sing-box check`。
  3. 明确检测 `sing-box` 编译 tag（`with_gvisor`、`with_utls`、`with_clash_api`、`with_acme`、`with_quic` 等）：若官方固件自带的 `sing-box` 缺少 `with_gvisor`，自动将 TUN `stack` 回退为 `system` 并在界面提示，避免启动直接 FATAL。

---

## 4. 核心模块详细设计

### 4.1 配置存储与 UCI 模型

采用「**控制面进 UCI，数据面进 `/etc/tungbox/`，运行态进 `/var/run/tungbox/`**」的分层原则，避免把大体积订阅 JSON 塞进 UCI 导致性能下降：

- **`/etc/config/tungbox`（UCI）**：
  - `config global 'main'`：
    - `enabled`（总开关）
    - `active_subscription`（当前激活订阅 ID）
    - `proxy_mode`（`Rule` / `Global` / `Direct`）
    - `mixed_enabled`（独立代理端口开关，默认 `1`）
    - `mixed_port`（默认 `7890`）、`mixed_lan_access`（是否监听 `0.0.0.0` 允许局域网访问）
    - `transparent_enabled`（局域网透明代理开关，默认 `0`，首次显式开启）
    - `transparent_mode`（`tun` 默认 / `tproxy` 备选）
    - `clash_api_port`（默认 `9090`，仅监听 `127.0.0.1`）、`clash_api_secret`（首次安装自动生成随机高熵密钥）
    - `urltest_url`、`urltest_interval`（默认 `3m`）、`urltest_tolerance`（默认 `50`）
    - `sub_refresh_interval`（0=关闭 / 30m / 1h / 6h / 12h / 24h）
    - `log_level`（`info` / `warn` / `error` / `debug`）
  - `config transparent 'tun'`：
    - `stack`（`mixed` / `system` / `gvisor`，启动前按内核 tag 校验）
    - `mtu`（默认 `1500` 或 `9000`，路由器场景默认 `1500` 更稳妥）
    - `strict_route`（默认 `0`）、`endpoint_independent_nat`（默认 `0`）
    - `auto_redirect`（默认 `1`，与 `fw4` 联动）
    - `route_exclude`（默认保留私网段 `10.0.0.0/8`、`172.16.0.0/12`、`192.168.0.0/16` 等）
  - `config dns 'dns'`：
    - `local_server`（默认 `223.5.5.5`）
    - `proxy_server`（默认 `https://1.1.1.1/dns-query`）
    - `strategy`（`ipv4_only` / `prefer_ipv4` / `prefer_ipv6` / `ipv6_only`，默认 `ipv4_only`）
    - `fakeip_enabled`（默认 `1`）、`fakeip_range`（默认 `198.18.0.0/15`）、`fakeip_excludes`
    - `read_system_hosts`（默认 `1`，读取 OpenWrt `/etc/hosts` 与 DHCP 租约）、`custom_hosts`
    - `dnsmasq_integration`（默认 `1`，自动接管与恢复 `dnsmasq`）
    - `dns_listen_port`（默认 `5353`，供 `dnsmasq` 转发）
  - `config device_rule`（多条，替代 macOS 进程分流）：
    - `enabled`、`name`、`match_type`（`ip` / `cidr` / `mac`）、`value`、`action`（`direct` / `proxy` / `block` / 指定出站 tag）

- **`/etc/tungbox/`（持久化数据目录，纳入 sysupgrade 备份列表 `/etc/sysupgrade.conf`）**：
  - `subscriptions.json`：订阅列表及流量/到期/上次错误状态
  - `profiles/<sub_id>/base.json`：订阅原始解析后的基线配置
  - `profiles/<sub_id>/custom-rules.json`：单订阅自定义规则
  - `profiles/<sub_id>/custom-rulesets/*.yaml`：单订阅自定义规则集（与 TungBox YAML 格式 100% 互通）
  - `ruleset-urls.json`：远程 SRS 地址覆盖配置
  - `last-good.json`：最近一次校验通过并成功启动的完整配置（用于回滚）

- **`/var/cache/tungbox/` 与 `/var/run/tungbox/`（tmpfs，不磨损路由器闪存）**：
  - `/var/cache/tungbox/rulesets/*.srs`：SRS 规则集缓存（内置 4 个基础 SRS 打包在 `/usr/share/tungbox/rulesets/` 作为离线兜底）
  - `/var/run/tungbox/config.json`：当前运行配置（权限 `0600`，属主 `root`）
  - `/var/run/tungbox/cache.db`：`sing-box` Clash 缓存与 Fake-IP 缓存

### 4.2 订阅解析与配置生成管线（`tungbox-ctl`）

完整复刻 TungBox 的纯函数式配置管线，确保每次变更都可预测、可测试：

```text
订阅源 (URL / 本地文件 / 粘贴内容)
   │
   ▼
[1. 格式识别与转换] internal/parser
   ├─ sing-box JSON → 直接规范化
   ├─ Base64 JSON   → 解码后规范化
   └─ Clash YAML    → 转换 11 种节点协议 + 传输/TLS/uTLS/Reality/ECH/Multiplex
                      + 代理组 (Selector/URLTest/Fallback) + 规则映射
   │
   ▼
[2. 保存订阅基线] profiles/<id>/base.json（保留旧基线直至新配置校验通过）
   │
   ▼
[3. 规则投影] internal/projector (对齐 RuleConfigProjector + ProxyModeConfig)
   ├─ 前置托管规则：sniff → protocol:dns hijack-dns → hosts override/resolve/direct
   ├─ 模式规则：clash_mode:direct → direct，clash_mode:global → 全局
   ├─ 局域网设备分流规则（source_ip_cidr / mac 解析）
   ├─ 单订阅自定义规则 + 自定义规则集（无效依赖整组跳过并上报诊断）
   └─ 订阅基础规则 + 内置 4 个 SRS 规则集兜底
   │
   ▼
[4. DNS / Fake-IP / Hosts 注入] internal/dns (对齐 DNSConfig)
   ├─ 构建 dns-local / dns-proxy / dns-hosts / fakeip
   ├─ 注入本地 DNS 入站（direct/dns inbounds 供 dnsmasq 转发）
   └─ 自动修复悬空的 route.default_domain_resolver
   │
   ▼
[5. 入站与 Clash API 装配] internal/tun + internal/compat
   ├─ 按 mixed_enabled 注入 mixed inbound
   ├─ 按 transparent_enabled 注入 tun (auto_route + auto_redirect) 或 tproxy inbound
   ├─ 注入 127.0.0.1:9090 + secret + default_mode
   └─ 按实测 sing-box 版本与编译 tag 做兼容性适配
   │
   ▼
[6. 原子校验与提交]
   └─ 写入 config.json.tmp → 执行 `sing-box check -c config.json.tmp`
      ├─ 成功 → 原子 rename 为 /var/run/tungbox/config.json 并更新 last-good.json
      └─ 失败 → 保留旧配置并返回结构化错误给 LuCI
```

### 4.3 透明代理、防火墙（`fw4`）与 `dnsmasq` 联动

这是 OpenWrt 移植中**风险最高、必须优先在 VM 实测**的核心环节：

1. **透明代理数据面（默认 `TUN + auto_redirect`）**：
   - OpenWrt 24.10 与 25.12 均默认使用 **`fw4`（nftables）**。
   - `sing-box` 1.12+ 在 Linux 上支持 `tun` 入站配合 `auto_route: true` + `auto_redirect: true`，可直接通过 nftables 将 LAN 转发流量透明重定向到 TUN 设备，无需手动维护复杂的自定义 mangle/iptables 脚本。
   - **关键保护项**：
     - 显式排除路由器本机 LAN 网段管理流量（LuCI 80/443、SSH 22）及保留私网 CIDR，避免任何异常导致无法登录 LuCI。
     - 明确处理 `fw4` 重载：在 `/etc/hotplug.d/iface/99-tungbox` 和 firewall reload 钩子中检测规则完整性，必要时触发 `sing-box` 规则重建或平滑重载。
     - 保留 `TProxy` 作为备选模式（供极少数内核未开启完整 TUN 或特定硬件 offload 场景切换）。
   - **设备级分流（MAC → IP 解析）**：对于配置为按 MAC 分流的设备，启动/刷新时结合 `/etc/config/dhcp` 静态租约与 `ip neigh` 解析对应 IPv4/IPv6，并在 `dnsmasq` 租约变更时联动刷新；对于静态 IP / CIDR 直接生成 `source_ip_cidr` 规则。

2. **`dnsmasq` 联动与无损恢复**：
   - **设计目标**：局域网设备继续向路由器 53 端口（`dnsmasq`）查询；局域网本地主机名（`.lan`、DHCP 租约、`/etc/hosts`）仍由 `dnsmasq` 本地应答；外部域名由 `dnsmasq` 转发至 `sing-box` 本地 DNS（`127.0.0.1:5353`），由 `sing-box` 按国内外分流 + Fake-IP 处理。
   - **启用接管时（仅修改独立配置段，不破坏用户原有自定义）**：
     - 在接管前快照 `dnsmasq` 原有 `noresolv`、`server`、`cachesize` 配置到 `/var/run/tungbox/dnsmasq.backup`。
     - 设置 `dnsmasq`：`noresolv=1`、上游指向 `127.0.0.1#5353`、当开启 Fake-IP 时设置 `cachesize=0`（防止 `dnsmasq` 缓存 Fake-IP 导致重启后 IP 漂移），并保留 `local=/lan/` 等本地域名配置。
     - 重载 `dnsmasq`。
   - **停用透明代理 / 停止服务 / 服务崩溃回滚时**：
     - 从 `/var/run/tungbox/dnsmasq.backup` 还原 `dnsmasq` 配置并重载，清理 nftables/路由残留，确保局域网立刻恢复直连上网。

### 4.4 安全模型与 `rpcd` 接口设计

- **Clash API 不裸露**：始终绑定 `127.0.0.1:<port>`，强制配置随机 `secret`（从 UCI 读取，仅 `root` 可读）。
- **受控 RPC 代理**：LuCI 前端不直接请求 9090 端口，而是调用 `ubus` 对象 `luci.tungbox`（由 `/usr/share/rpcd/ucode/luci.tungbox` 实现，受 `/usr/share/rpcd/acl.d/luci-app-tungbox.json` 权限控制，需登录 LuCI 管理员会话）：
  - `status`：运行状态、sing-box 版本、当前订阅、出站模式、双开关状态、内存/运行时间
  - `control`：`start` / `stop` / `restart` / `reload` / `set_mode` / `toggle_mixed` / `toggle_transparent`
  - `subscriptions`：`list` / `add` / `update` / `delete` / `refresh` / `activate`
  - `nodes`：`groups` / `select` / `delay_test`（单节点、分组、全部）
  - `rules`：`list` / `add_custom` / `update_custom` / `delete_custom` / `rulesets` / `refresh_srs`
  - `connections`：`list` / `close` / `close_all`
  - `logs`：`tail`（支持级别与关键词过滤）
  - `diagnostics`：`check_config` / `compat_report` / `restore_network`

### 4.5 LuCI 前端页面规划

侧边栏菜单置于 `Services → TungBox`（并在 LuCI `Status → Overview` 注入轻量状态卡片）：

1. **概览（Overview）**：核心状态卡、`sing-box` 版本与兼容性指示、**代理端口开关**、**透明代理开关**、出站模式分段切换（规则 / 全局 / 直连）、当前订阅与选中节点、实时上传/下载速率与活跃连接数、一键诊断/恢复。
2. **订阅（Subscriptions）**：订阅卡片列表（名称、更新时间、已用/剩余流量条、到期时间、错误提示）、URL/文件/粘贴导入、手动刷新、定时刷新策略、切换激活订阅。
3. **节点（Nodes）**：按当前模式展示代理组（Selector / URLTest / Fallback）、节点协议/传输/TLS/UDP 标签、延迟色标、单节点/分组/全部测速、即时切换。
4. **规则与设备（Rules）**：自定义规则与自定义规则集（按订阅隔离）、内置/远程 SRS 规则集缓存管理、**局域网设备分流（IP/MAC/CIDR）**。
5. **DNS 与 Hosts**：国内/国外上游、解析策略、Fake-IP 开关与高级折叠项（网段/排除列表）、自定义 Hosts、`dnsmasq` 联动状态。
6. **连接（Connections）**：实时连接表（来源设备、目标、规则、出站、流量）、关键词搜索、关闭单条/全部连接。
7. **日志（Logs）**：分级过滤（INFO/WARN/ERROR/DEBUG）、关键词搜索、复制与清空。
8. **设置（Settings）**：代理端口设置、透明代理设置（TUN/TProxy、协议栈、MTU、严格路由、排除网段）、测速参数、安全回滚与核心诊断。

---

## 5. 故障安全与断网自愈机制（关键红线）

路由器一旦配置失误容易导致全屋断网甚至失联，必须在架构层面设立 5 道防线：

1. **提交前强制校验**：任何配置/订阅/规则修改都必须先生成临时文件并通过 `sing-box check`，未通过直接拒绝生效并展示可读报错。
2. **启动探活 + 自动回滚**：`init.d/tungbox` 启动 `sing-box` 后，在 5 秒内轮询 Clash API `/version` 确认真正就绪；若启动崩溃或超时，自动回退到 `last-good.json` 重试；若仍失败则自动关闭透明代理并还原 `dnsmasq`，确保基础联网不受影响。
3. **管理通道硬白名单**：透明代理规则默认放行 LAN 到路由器本机的管理端口（SSH/HTTP/HTTPS）及私网保留地址，防止自锁。
4. **WAN / 防火墙热插拔自愈**：通过 `/etc/hotplug.d/iface/99-tungbox` 监听 WAN `ifup` 事件，网络切换或拨号重连后自动校验路由与 DNS 状态。
5. **一键紧急恢复**：提供 `/usr/libexec/tungbox/emergency-restore.sh`（同时可在 LuCI 与 SSH 执行），无条件停止 `sing-box`、清理残留规则、还原 `dnsmasq` 配置。

---

## 6. 分阶段实施路线图与验收标准

### Milestone 0：OpenWrt VM 验证实验室（优先验证高风险点）
- **任务**：
  - 搭建 QEMU / Docker OpenWrt 24.10 与 25.12 测试环境（含 LAN 客户端模拟）。
  - 实测官方源 `sing-box`（如 25.12 的 `1.13.21`）编译 tag 与 `1.14.2` 的配置差异。
  - 验证 `TUN + auto_redirect` 与 `fw4` 联动、`dnsmasq` 接管/恢复、WAN 重连、`fw4 reload`、异常崩溃回滚。
- **验收标准**：输出实测兼容报告；开启/关闭透明代理 10 次循环后，LAN 客户端 DNS、IPv4/IPv6、LuCI 访问与路由表 100% 干净还原。

### Milestone 1：Go 核心引擎 `tungbox-ctl`
- **任务**：
  - 实现 `parser`（sing-box JSON / Base64 / Clash YAML 11 协议）、`projector`（规则投影 + 自定义规则集 + Clash Mode + Hosts）、`dns`、`tun`、`compat`、`store`。
  - 从 `TungBox-main/Tests/TungBoxTests/` 抽取出核心测试向量作为 Go 黄金测试（Golden Tests）。
- **验收标准**：`go test ./...` 全通过；典型 Clash YAML / sing-box 订阅生成的配置与 TungBox 行为一致，且通过 `sing-box 1.13.x` 与 `1.14.x` 的 `sing-box check`。

### Milestone 2：OpenWrt 后台服务、网络联动与 `rpcd`
- **任务**：
  - 实现 UCI 默认配置、`/etc/init.d/tungbox`（`procd` + 探活回滚）、`dnsmasq` 联动与恢复脚本、hotplug 钩子、`luci.tungbox` ucode RPC 与 ACL。
- **验收标准**：不装前端即可通过 `uci` + `ubus call luci.tungbox ...` 完成订阅导入、激活、模式切换、测速、透明代理开关与崩溃自动恢复。

### Milestone 3：LuCI JS Web 前端
- **任务**：
  - 实现全部 8 个视图页面 + LuCI Overview 卡片 + 中文本地化（`zh_Hans`）。
- **验收标准**：在 OpenWrt 24.10 与 25.12 的默认 LuCI 主题（Bootstrap / Argon）下无 JS 报错、交互流畅，覆盖日常全部代理操作。

### Milestone 4：双格式打包（`.ipk` & `.apk`）与 CI 发布
- **任务**：
  - 完善 `package/tungbox-ctl/Makefile` 与 `package/luci-app-tungbox/Makefile`。
  - 配置 GitHub Actions 自动测试并同时构建 OpenWrt 24.10 `.ipk` 与 25.12 `.apk`（首批覆盖 `x86_64`、`aarch64_generic`、`arm_cortex-a7`）。
- **验收标准**：在干净的 24.10（`opkg install`）与 25.12（`apk add`）环境中一键安装、升级、卸载均无残留。

---

## 7. 待确认事项（进入 Milestone 0/1 前）

1. **首批硬件目标架构**：你手头计划优先实测的路由器平台是 `x86_64`（软路由）、`aarch64`（如 R2S/R4S/MT798x 硬路由），还是两者兼有？
2. **订阅格式兼容性优先级**：是否优先 100% 复刻 TungBox 现有的全部 11 种 Clash YAML 协议转换，还是第一版先覆盖常用协议（SS/VMess/VLESS/Trojan/Hysteria2/TUIC/AnyTLS）？
3. **sing-box 核心来源**：默认直接复用 OpenWrt 官方软件源自带的 `sing-box` 包，还是希望支持在 LuCI 中从 GitHub Release 一键下载/切换 `sing-box 1.14.x`（类似 TungBox 的 Core 管理 + SHA-256 校验）？
