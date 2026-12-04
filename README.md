# luci-app-tungbox

TungBox 的 OpenWrt 版本：Rust 管理守护进程 + ucode/rpcd 桥接 + LuCI 前端，使用 sing-box 代理内核。

当前编译版本：`0334`。实现从 TungBox-main 的 `9379841`（0317）迁入；主要开发与联调基线为 OpenWrt 25.12 ARM64 VM。0334 按协议逐字段核对节点导入并补齐缺口（ECH、客户端证书内联 PEM、Hysteria 窗口参数、HTTP 头、多路复用 Brutal、HTTPUpgrade Host 等），拒绝内核启动时会报错的节点取值，见 [协议参数覆盖矩阵](docs/PROTOCOL_PARAM_COVERAGE.md)。0333 补全 Clash YAML 节点字段导入（ALPN、传输选项、多路复用、Hysteria2/TUIC/Shadowsocks 插件等），对 sing-box JSON 订阅节点做字段清洗，不支持的节点计入“跳过”数量,原因由 RPC 的 `skipped` 字段返回；Base64/URI 列表仍只支持 AnyTLS。0332 修正规则模式 DNS 分流和直连模式启动后的热切换兜底。模拟 LAN 的 IPv4 转发、透明 UDP/QUIC、权限及断电恢复已有验收，真实 IPv6 目的出口和其他硬件兼容性仍有限制，见 [0331 完整批次验收报告](docs/ACCEPTANCE_0331_2026-12-03.md)。

- [最终设计方案](docs/DESIGN_PLAN.md)
- [开发、构建与 VM 部署说明](openwrt/README.md)
- [会话衔接与迁移记录](docs/SESSION_HANDOFF.md)

入口：**服务 → TungBox**。包含概览、节点、订阅、规则、设备管理、局域网代理、连接与日志、配置。

规则模式下，Redir-Host 中默认域名规则命中的直连域名使用国内 DNS，代理域名使用代理 DNS；Fake-IP 对 A/AAAA 保留虚拟地址和域名映射，核心按规则选择出站，direct 通过本地 DNS 解析真实地址并选择地址族，避免将不可达的真实 AAAA 提前固定给客户端。全局与直连模式切换时，DNS 策略同步跟随。自定义规则含 IP 条件、未知出站或替换标准规则集来源时，DNS 分流采取保守策略，不能保证仍能应用默认域名优化。

**IPv6 与 App 访问：**“配置 → DNS → 解析策略”的默认“IPv4 优先”仍允许 AAAA 应答，不能保证客户端优先使用 IPv4。若路由器无法直连 IPv6，App 可能在 TUN 接受连接后遭遇上游 IPv6 失败，且未必自动重试 IPv4。可明确选择已有的“仅 IPv4”，使经过 TungBox DNS 的域名查询不再返回 AAAA，包括 Fake-IP 的 IPv6 应答；这也影响仅支持 IPv6 的服务，不控制客户端自带 DNS、缓存或写死的 IPv6 地址。IPv6 出口正常时可保留双栈；本版没有仅凭接口 up 就自动判断 IPv6 可用或自动禁用 IPv6。

**按域名保留 IPv4 策略：**“配置 → DNS → IPv4 域名策略”支持添加、编辑、删除域名及其子域名，最多 256 项，默认留空。命中时仅返回空的 AAAA 应答（NOERROR），A 查询和直连/代理规则保持原逻辑；保存并确认后持久生效。“添加微信常用域名”只填充草稿，需要保存，不覆盖现有条目，也不保证覆盖微信全部请求。该策略可在 Redir-Host、Fake-IP 和模式切换中使用；列表不控制客户端绕过路由器 DNS 的请求、缓存或写死的 IPv6 地址。LAN 名称解析仍优先交给 dnsmasq。

自动识别 App 并记忆失败尚未实现。当前规则库由用户管理；不会把节点抖动、TLS 错误或一次超时直接记成 IPv6 不可用。未来自动学习需要按实际出站和域名核实 IPv6 失败、IPv4 成功，并具备有效期、重新探测和撤销机制。Fake-IP 的域名连接保留核心地址族选择能力，不等于已经实现持久自动学习。

0332 隔离 VM 的真实 IPv6 目的地址无可用出口，返回真实 AAAA 的双栈 TUN 路径存在 TLS 失败；定向域名策略和 Fake-IP 域名连接用于避免这一路径。网络路径验证不等于微信消息、朋友圈实机验收。代理短请求与完整下载分别验收，当前链路的 2 MB 下载仍有超时，不能据此宣称全部性能目标达标。

```sh
cargo test --manifest-path openwrt/tungboxd/Cargo.toml
./openwrt/scripts/build-rust.sh host
./openwrt/scripts/run-vm.sh
./openwrt/scripts/deploy-vm.sh
```

本地 VM 镜像与数据位于 `.local-docs/openwrt-vm/`，不纳入 Git。旧项目保留原始副本，后续开发以本仓库为准。
