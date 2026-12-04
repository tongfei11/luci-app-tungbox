# 协议参数覆盖矩阵（0334）

核对对象：TungBox 把订阅节点转成 sing-box outbound 的两条路径，即 Clash/Clash.Meta YAML（[`clash.rs`](../openwrt/tungboxd/src/clash.rs)）和 sing-box JSON 订阅（`sanitize_singbox_outbound`）。内核为 sing-box 1.13.21（OpenWrt 25.12 ARM64 VM 2223 实测）。

**依据来源**
- sing-box 字段：官方文档 [outbound](https://sing-box.sagernet.org/configuration/outbound/) 及 shared/tls、dial、multiplex、v2ray-transport、udp-over-tcp 页面（取自 v1.13.21 标签）。
- Clash 键名：mihomo 官方文档 [proxies](https://wiki.metacubex.one/config/proxies/)。
- 字段名是否被内核接受，一律以 `sing-box check` 实测为准；文档与实测不一致时以实测为准，并在“依据”列注明。无法确认的标“未核实”。

**状态含义**
| 状态 | 含义 |
|---|---|
| 已支持 | Clash YAML 路径能转换到该字段，有对应单元测试，且转换结果通过 `sing-box check` |
| 已支持（仅 JSON 透传） | Clash 无对应键；sing-box JSON 订阅里出现时原样保留，已通过 `sing-box check` |
| 部分 | 能导入，但语义有差异或只覆盖部分取值，差异写在“依据”列 |
| 未支持（可补） | sing-box 能实现、但本轮没做，原因写在“依据”列 |
| 未支持（内核无对应） | sing-box 1.13.21 没有该字段或该取值，或当前固件内核未编译该协议。不能补，节点会被跳过或该键被忽略（见“依据”） |
| 故意不支持 | 会绕过 TungBox 路由、改变出口网卡、读设备文件，或属于不应由订阅控制的选项 |
| 未核实 | 文档与实测都不足以确认 |
| 不适用 | 仅入站字段，或已弃用 |

**验证方式**：`单元测试 + sing-box check` 表示测试里先断言转换后的 JSON 字段，再把整个 outbound 交给 `sing-box check`。运行方式见末尾“复现”。


## 1. 通用与 TLS

字段来源：[sing-box shared/tls](https://sing-box.sagernet.org/configuration/shared/tls/)、[mihomo tls](https://wiki.metacubex.one/config/proxies/tls/)。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| `server` | `server` | 已支持 | [`clash.rs:204`](../openwrt/tungboxd/src/clash.rs#L204)；端口范围校验 1–65535，字符串端口可解析 | 单元测试 + sing-box check：[`unknown_types_and_invalid_ports_are_rejected`](../openwrt/tungboxd/src/clash_tests.rs#L341) |
| `server_port` | `port` | 已支持 | [`clash.rs:204`](../openwrt/tungboxd/src/clash.rs#L204)；端口范围校验 1–65535，字符串端口可解析 | 单元测试 + sing-box check：[`unknown_types_and_invalid_ports_are_rejected`](../openwrt/tungboxd/src/clash_tests.rs#L341) |
| `tag` | `name` | 已支持 | [`clash.rs:218`](../openwrt/tungboxd/src/clash.rs#L218)、[`clash.rs:822`](../openwrt/tungboxd/src/clash.rs#L822)；保留名 direct/proxy/auto 与重名会自动加后缀 | 单元测试（`renames_reserved_and_duplicate_tags`） |
| `tls.enabled` | `tls`（trojan/hysteria/hysteria2/tuic/anytls 恒启用；vmess/vless 在 `network: h2` 或有 reality-opts 时自动启用） | 已支持 | [`clash.rs:496`](../openwrt/tungboxd/src/clash.rs#L496) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.server_name` | `sni` / `servername` | 已支持 | [`clash.rs:514`](../openwrt/tungboxd/src/clash.rs#L514)；Reality 且未填 SNI 时回退为 `server` | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.insecure` | `skip-cert-verify` | 已支持 | [`clash.rs:521`](../openwrt/tungboxd/src/clash.rs#L521) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.alpn` | `alpn` | 已支持 | [`clash.rs:524`](../openwrt/tungboxd/src/clash.rs#L524) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.disable_sni` | `disable-sni`（mihomo 仅在 TUIC 页文档化） | 已支持 | [`clash.rs:527`](../openwrt/tungboxd/src/clash.rs#L527) | 单元测试 + sing-box check：[`tuic_fields`](../openwrt/tungboxd/src/clash_tests.rs#L291) |
| `tls.min_version` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | sing-box JSON 订阅整体透传；实测 1.13.21 通过 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `tls.max_version` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | sing-box JSON 订阅整体透传；实测 1.13.21 通过 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `tls.cipher_suites` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | sing-box JSON 订阅整体透传；实测 1.13.21 通过 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `tls.curve_preferences` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | sing-box JSON 订阅整体透传；实测 1.13.21 通过 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `tls.certificate` | —（Clash 无自定义 CA 键） | 已支持（仅 JSON 透传） | 内联 PEM，透传 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `tls.certificate_public_key_sha256` | — | 已支持（仅 JSON 透传） | 透传 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| —（无等价字段） | `fingerprint`（整张证书的 SHA-256 指纹） | 未支持（内核无对应） | sing-box 只有“公钥哈希”，与整证书指纹无法互相换算。与 `skip-cert-verify: true` 同时出现时跳过节点（避免把“固定证书”静默降级成“不校验”）；单独出现时忽略、仍走系统 CA 校验。[`clash.rs:509`](../openwrt/tungboxd/src/clash.rs#L509) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.certificate_path` | — | 故意不支持 | 读设备本地文件，且报错会回显文件内容；JSON 订阅含任意 `*_path` 键（`tcp_multi_path` 除外）即跳过节点。[`clash.rs:811`](../openwrt/tungboxd/src/clash.rs#L811) | 单元测试 + sing-box check：[`singbox_json_rejects_chains_and_file_paths`](../openwrt/tungboxd/src/clash_tests.rs#L390) |
| `tls.client_certificate` | `certificate`（内联 PEM） | 已支持 | 0334 新增：按行拆成数组；必须与 `private-key` 成对。[`clash.rs:551`](../openwrt/tungboxd/src/clash.rs#L551) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.client_key` | `private-key`（内联 PEM） | 已支持 | 同上。[`clash.rs:552`](../openwrt/tungboxd/src/clash.rs#L552) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.client_certificate_path` | `certificate`（填文件路径时） | 故意不支持 | 读设备文件；路径形式的 Clash 值在 `pem_lines` 中被拒绝，JSON 的 `_path` 键被拒绝。[`clash.rs:81`](../openwrt/tungboxd/src/clash.rs#L81) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.client_key_path` | `private-key`（填文件路径时） | 故意不支持 | 读设备文件；路径形式的 Clash 值在 `pem_lines` 中被拒绝，JSON 的 `_path` 键被拒绝。[`clash.rs:81`](../openwrt/tungboxd/src/clash.rs#L81) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.fragment` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | 透传 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `tls.fragment_fallback_delay` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | 透传 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `tls.record_fragment` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | 透传 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `tls.kernel_tx` | — | 已支持（仅 JSON 透传） | 透传；文档说明 kTLS RX 必然降低性能，仅在订阅自带时保留 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `tls.kernel_rx` | — | 已支持（仅 JSON 透传） | 透传；文档说明 kTLS RX 必然降低性能，仅在订阅自带时保留 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `tls.ech.enabled` | `ech-opts.enable` | 已支持 | 0334 新增（此前整个节点被跳过）。[`clash.rs:503`](../openwrt/tungboxd/src/clash.rs#L503) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.ech.config` | `ech-opts.config`（裸 base64） | 已支持 | 0334 新增：包成 `-----BEGIN ECH CONFIGS-----` PEM 行；留空则由内核走 DNS 查询。[`clash.rs:63`](../openwrt/tungboxd/src/clash.rs#L63) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.ech.query_server_name` | `ech-opts.query-server-name` | 已支持 | 0334 新增。[`clash.rs:544`](../openwrt/tungboxd/src/clash.rs#L544) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.ech.config_path` | — | 故意不支持 | 读设备文件；JSON 的 `_path` 键被拒绝。 | 单元测试 + sing-box check：[`singbox_json_rejects_chains_and_file_paths`](../openwrt/tungboxd/src/clash_tests.rs#L390) |
| `tls.ech.pq_signature_schemes_enabled` | — | 不适用 | sing-box 1.12.0 起已弃用且不再生效 | 仅读文档 |
| `tls.ech.dynamic_record_sizing_disabled` | — | 不适用 | sing-box 1.12.0 起已弃用且不再生效 | 仅读文档 |
| `tls.utls.enabled` / `fingerprint` | `client-fingerprint`、顶层 `global-client-fingerprint` | 已支持 | 0334：值转小写并校验（`iOS`→`ios`，纯数字 `360` 按 YAML 数字处理，未知值忽略）；QUIC 类协议不写 uTLS。[`clash.rs:57`](../openwrt/tungboxd/src/clash.rs#L57)、[`clash.rs:49`](../openwrt/tungboxd/src/clash.rs#L49)；[`subscription.rs:336`](../openwrt/tungboxd/src/subscription.rs#L336) | 单元测试 + sing-box check：[`vless_fields_and_reality`](../openwrt/tungboxd/src/clash_tests.rs#L152) |
| `tls.reality.enabled` | `reality-opts`（非空即启用） | 已支持 | [`clash.rs:494`](../openwrt/tungboxd/src/clash.rs#L494) | 单元测试 + sing-box check：[`vless_fields_and_reality`](../openwrt/tungboxd/src/clash_tests.rs#L152) |
| `tls.reality.public_key` | `reality-opts.public-key` | 已支持 | [`clash.rs:560`](../openwrt/tungboxd/src/clash.rs#L560) | 单元测试 + sing-box check：[`vless_fields_and_reality`](../openwrt/tungboxd/src/clash_tests.rs#L152) |
| `tls.reality.short_id` | `reality-opts.short-id` | 已支持 | [`clash.rs:561`](../openwrt/tungboxd/src/clash.rs#L561) | 单元测试 + sing-box check：[`vless_fields_and_reality`](../openwrt/tungboxd/src/clash_tests.rs#L152) |
| — | `reality-opts.support-x25519mlkem768` | 未核实 | sing-box 无同名字段；`curve_preferences` 里的 `X25519MLKEM768` 可能对应，但两边文档都没写明等价关系，未核实。当前忽略。 | 仅读文档 |
| —（无对应字段） | `name-cert-verify` | 未支持（内核无对应） | 只改证书 DNSName 校验目标、不改 SNI，sing-box 无此字段。当前忽略。 | 仅读文档 |
| —（无对应字段） | `shadow-tls-opts` | 未支持（内核无对应） | sing-box 的 ShadowTLS 是独立 outbound 且依赖 `detour` 链，tlsmirror/restls/jls 无实现。0334 起整节点跳过并给出原因（此前静默忽略后会连不上）。[`clash.rs:211`](../openwrt/tungboxd/src/clash.rs#L211) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| —（无对应字段） | `restls-opts` | 未支持（内核无对应） | sing-box 的 ShadowTLS 是独立 outbound 且依赖 `detour` 链，tlsmirror/restls/jls 无实现。0334 起整节点跳过并给出原因（此前静默忽略后会连不上）。[`clash.rs:211`](../openwrt/tungboxd/src/clash.rs#L211) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| —（无对应字段） | `jls-opts` | 未支持（内核无对应） | sing-box 的 ShadowTLS 是独立 outbound 且依赖 `detour` 链，tlsmirror/restls/jls 无实现。0334 起整节点跳过并给出原因（此前静默忽略后会连不上）。[`clash.rs:211`](../openwrt/tungboxd/src/clash.rs#L211) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| —（无对应字段） | `tlsmirror-opts` | 未支持（内核无对应） | sing-box 的 ShadowTLS 是独立 outbound 且依赖 `detour` 链，tlsmirror/restls/jls 无实现。0334 起整节点跳过并给出原因（此前静默忽略后会连不上）。[`clash.rs:211`](../openwrt/tungboxd/src/clash.rs#L211) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tls.key` / `key_path` / `client_authentication` / `acme.*` / `ech.key*` / `reality.handshake` 等 | — | 不适用 | 仅入站（Server only），出站不适用 | 仅读文档 |

## 2. 拨号字段（Dial Fields）

字段来源：[sing-box shared/dial](https://sing-box.sagernet.org/configuration/shared/dial/)、[mihomo index](https://wiki.metacubex.one/config/proxies/index/)。故意不支持的字段会让订阅节点绕过 TungBox 的路由或接口选择。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| `detour` | `dialer-proxy` | 故意不支持 | 链式代理会绕过 TungBox 的分组与路由；Clash 节点整体跳过，JSON 节点整体跳过。[`clash.rs:209`](../openwrt/tungboxd/src/clash.rs#L209)、[`clash.rs:725`](../openwrt/tungboxd/src/clash.rs#L725) | 单元测试 + sing-box check：[`dial_fields_that_would_bypass_routing_are_dropped_or_rejected`](../openwrt/tungboxd/src/clash_tests.rs#L244) |
| `bind_interface` | `interface-name` | 故意不支持 | 改变出口网卡，绕过透明代理路由。Clash 键被忽略，JSON 键被删除后节点仍可用。[`clash.rs:732`](../openwrt/tungboxd/src/clash.rs#L732) | 单元测试 + sing-box check：[`singbox_json_keeps_valid_fields_and_strips_routing_fields`](../openwrt/tungboxd/src/clash_tests.rs#L375) |
| `inet4_bind_address` | — | 故意不支持 | 同上，JSON 键被删除。 | 单元测试 + sing-box check：[`singbox_json_keeps_valid_fields_and_strips_routing_fields`](../openwrt/tungboxd/src/clash_tests.rs#L375) |
| `inet6_bind_address` | — | 故意不支持 | 同上，JSON 键被删除。 | 单元测试 + sing-box check：[`singbox_json_keeps_valid_fields_and_strips_routing_fields`](../openwrt/tungboxd/src/clash_tests.rs#L375) |
| `routing_mark` | `routing-mark` | 故意不支持 | 会和 TungBox 的 nftables 标记冲突或绕过规则。Clash 键被忽略，JSON 键被删除。 | 单元测试 + sing-box check：[`singbox_json_keeps_valid_fields_and_strips_routing_fields`](../openwrt/tungboxd/src/clash_tests.rs#L375) |
| `netns` | — | 故意不支持 | 指向宿主网络命名空间，可绕过路由；JSON 键被删除。 | 单元测试 + sing-box check：[`singbox_json_keeps_valid_fields_and_strips_routing_fields`](../openwrt/tungboxd/src/clash_tests.rs#L375) |
| `network_strategy` | — | 故意不支持 | 文档注明仅 Android/Apple 图形客户端有效；0334 实测与 `tcp_fast_open` 同时出现会让 `sing-box check` 报 conflict，且属于选网策略，JSON 键被删除。[`clash.rs:737`](../openwrt/tungboxd/src/clash.rs#L737) | 单元测试 + sing-box check：[`singbox_json_keeps_valid_fields_and_strips_routing_fields`](../openwrt/tungboxd/src/clash_tests.rs#L375) |
| `network_type` | — | 故意不支持 | 文档注明仅 Android/Apple 图形客户端有效；0334 实测与 `tcp_fast_open` 同时出现会让 `sing-box check` 报 conflict，且属于选网策略，JSON 键被删除。[`clash.rs:737`](../openwrt/tungboxd/src/clash.rs#L737) | 单元测试 + sing-box check：[`singbox_json_keeps_valid_fields_and_strips_routing_fields`](../openwrt/tungboxd/src/clash_tests.rs#L375) |
| `fallback_network_type` | — | 故意不支持 | 文档注明仅 Android/Apple 图形客户端有效；0334 实测与 `tcp_fast_open` 同时出现会让 `sing-box check` 报 conflict，且属于选网策略，JSON 键被删除。[`clash.rs:737`](../openwrt/tungboxd/src/clash.rs#L737) | 单元测试 + sing-box check：[`singbox_json_keeps_valid_fields_and_strips_routing_fields`](../openwrt/tungboxd/src/clash_tests.rs#L375) |
| `domain_resolver` | —（Clash `ip-version` 见下） | 故意不支持 | 由 TungBox 统一生成 DNS，订阅自带的解析器标签在本配置里不存在，实测会报 `domain resolver not found`；JSON 键被删除。 | 单元测试 + sing-box check：[`singbox_json_keeps_valid_fields_and_strips_routing_fields`](../openwrt/tungboxd/src/clash_tests.rs#L375) |
| `domain_strategy` | — | 故意不支持 | 1.12 起弃用，1.13.21 实测 `sing-box check` 直接以 ERROR 失败；JSON 键被删除。 | 单元测试 + sing-box check：[`singbox_json_keeps_valid_fields_and_strips_routing_fields`](../openwrt/tungboxd/src/clash_tests.rs#L375) |
| `domain_resolver.strategy`（等价于 IPv4/IPv6 偏好） | `ip-version` | 未支持（可补） | 可补：需要映射到 TungBox 生成配置里的 DNS server tag，并定义与现有双栈兜底策略（0332）的优先级，本轮不做。 | 仅读文档 |
| `tcp_fast_open` | `tfo` | 已支持 | [`clash.rs:669`](../openwrt/tungboxd/src/clash.rs#L669) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `tcp_multi_path` | `mptcp` | 已支持 | [`clash.rs:672`](../openwrt/tungboxd/src/clash.rs#L672)；JSON 侧注意键名以 `_path` 结尾，0334 修正了此前被误判为文件路径而整节点跳过的问题 | 单元测试 + sing-box check：[`singbox_json_keeps_valid_fields_and_strips_routing_fields`](../openwrt/tungboxd/src/clash_tests.rs#L375) |
| `network`（`tcp` / `udp`） | `udp` | 部分 | 仅 `udp: false` 且协议有 `network` 字段时写入 `network: tcp`。Clash 缺省等于 `udp: false`，而 sing-box 缺省 TCP+UDP 同开，所以未写 `udp` 的 Clash 节点在 TungBox 里会多出 UDP。[`clash.rs:674`](../openwrt/tungboxd/src/clash.rs#L674) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `connect_timeout` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | JSON 订阅透传，不影响路由选择 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `tcp_keep_alive` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | JSON 订阅透传，不影响路由选择 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `tcp_keep_alive_interval` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | JSON 订阅透传，不影响路由选择 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `disable_tcp_keep_alive` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | JSON 订阅透传，不影响路由选择 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `udp_fragment` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | JSON 订阅透传，不影响路由选择 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `reuse_addr` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | JSON 订阅透传，不影响路由选择 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `bind_address_no_port` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | JSON 订阅透传，不影响路由选择 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `fallback_delay` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | JSON 订阅透传，不影响路由选择 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |

## 3. 多路复用与 UDP over TCP

字段来源：[sing-box shared/multiplex](https://sing-box.sagernet.org/configuration/shared/multiplex/)、[sing-box shared/udp-over-tcp](https://sing-box.sagernet.org/configuration/shared/udp-over-tcp/)、[mihomo index](https://wiki.metacubex.one/config/proxies/index/) 的 `smux`。多路复用只写入 shadowsocks / vmess / vless / trojan。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| `multiplex.enabled` | `smux.enabled` | 已支持 | [`clash.rs:680`](../openwrt/tungboxd/src/clash.rs#L680) | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |
| `multiplex.protocol` | `smux.protocol` | 已支持 | [`clash.rs:680`](../openwrt/tungboxd/src/clash.rs#L680) | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |
| `multiplex.max_connections` | `smux.max-connections` | 已支持 | [`clash.rs:693`](../openwrt/tungboxd/src/clash.rs#L693) | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |
| `multiplex.min_streams` | `smux.min-streams` | 已支持 | [`clash.rs:693`](../openwrt/tungboxd/src/clash.rs#L693) | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |
| `multiplex.max_streams` | `smux.max-streams` | 已支持 | 与上两项互斥：二者任一存在时丢弃 `max_streams`（文档：Conflict）。JSON 路径同样处理。[`clash.rs:702`](../openwrt/tungboxd/src/clash.rs#L702) | 单元测试 + sing-box check：[`singbox_json_drops_conflicting_combinations`](../openwrt/tungboxd/src/clash_tests.rs#L401) |
| `multiplex.padding` | `smux.padding` | 已支持 | [`clash.rs:705`](../openwrt/tungboxd/src/clash.rs#L705) | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |
| `multiplex.brutal.enabled` | `smux.brutal-opts.enabled` | 已支持 | 0334 新增；`up`/`down` 默认 Mbps，必须同时给出才写入。[`clash.rs:708`](../openwrt/tungboxd/src/clash.rs#L708) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `multiplex.brutal.up_mbps` | `smux.brutal-opts.up` | 已支持 | 0334 新增；`up`/`down` 默认 Mbps，必须同时给出才写入。[`clash.rs:708`](../openwrt/tungboxd/src/clash.rs#L708) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| `multiplex.brutal.down_mbps` | `smux.brutal-opts.down` | 已支持 | 0334 新增；`up`/`down` 默认 Mbps，必须同时给出才写入。[`clash.rs:708`](../openwrt/tungboxd/src/clash.rs#L708) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| —（无对应字段） | `smux.statistic` | 未支持（内核无对应） | sing-box 无此二项，忽略。 | 仅读文档 |
| —（无对应字段） | `smux.only-tcp` | 未支持（内核无对应） | sing-box 无此二项，忽略。 | 仅读文档 |
| （冲突规则）vless `flow` 与 `multiplex` | `flow` + `smux` | 已支持 | 同时出现时只保留 flow，丢弃 multiplex（`sing-box check` 虽能通过，但不应同时写入）。Clash 与 JSON 两条路径都处理。[`clash.rs:677`](../openwrt/tungboxd/src/clash.rs#L677) | 单元测试 + sing-box check：[`vless_fields_and_reality`](../openwrt/tungboxd/src/clash_tests.rs#L152)；单元测试 + sing-box check：[`singbox_json_drops_conflicting_combinations`](../openwrt/tungboxd/src/clash_tests.rs#L401) |
| `udp_over_tcp.enabled`（shadowsocks） | `udp-over-tcp` | 已支持 | 0334：未指定版本时写 `version: 1`（mihomo 缺省 v1，sing-box 缺省 v2，不写会导致与服务端协商不一致）；与 multiplex 互斥，启用 UoT 时丢弃 multiplex。[`clash.rs:249`](../openwrt/tungboxd/src/clash.rs#L249) | 单元测试 + sing-box check：[`shadowsocks_fields`](../openwrt/tungboxd/src/clash_tests.rs#L90) |
| `udp_over_tcp.version`（shadowsocks） | `udp-over-tcp-version` | 已支持 | 0334：未指定版本时写 `version: 1`（mihomo 缺省 v1，sing-box 缺省 v2，不写会导致与服务端协商不一致）；与 multiplex 互斥，启用 UoT 时丢弃 multiplex。[`clash.rs:249`](../openwrt/tungboxd/src/clash.rs#L249) | 单元测试 + sing-box check：[`shadowsocks_fields`](../openwrt/tungboxd/src/clash_tests.rs#L90) |
| `udp_over_tcp`（socks / naive） | —（Clash 无对应键） | 已支持（仅 JSON 透传） | socks 在 JSON 路径透传；naive 见第 12 节 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |

## 4. 传输层（V2Ray Transport）

字段来源：[sing-box shared/v2ray-transport](https://sing-box.sagernet.org/configuration/shared/v2ray-transport/)、[mihomo transport](https://wiki.metacubex.one/config/proxies/transport/)。只对 vmess / vless / trojan 写入。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| `transport.type: http` | `network: h2`（并自动启用 TLS）/ `network: http` | 已支持 | [`clash.rs:605`](../openwrt/tungboxd/src/clash.rs#L605)、[`clash.rs:614`](../openwrt/tungboxd/src/clash.rs#L614) | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| `transport.host` | `h2-opts.host` / `http-opts.headers.Host` | 已支持 | [`clash.rs:609`](../openwrt/tungboxd/src/clash.rs#L609) | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| `transport.path` | `h2-opts.path` / `http-opts.path` | 部分 | `http-opts.path` 是列表，sing-box 只有单个字符串，只取第一个。 | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| `transport.method` | `http-opts.method` | 已支持 | [`clash.rs:617`](../openwrt/tungboxd/src/clash.rs#L617) | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| `transport.headers`（http） | `http-opts.headers`（除 Host） | 已支持 | [`clash.rs:627`](../openwrt/tungboxd/src/clash.rs#L627) | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| `transport.idle_timeout`（http） | — | 已支持（仅 JSON 透传） | 透传 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `transport.ping_timeout`（http） | — | 已支持（仅 JSON 透传） | 透传 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `transport.type: ws` + `path` | `network: ws` + `ws-opts.path` | 已支持 | [`clash.rs:574`](../openwrt/tungboxd/src/clash.rs#L574) | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| `transport.headers`（ws） | `ws-opts.headers` | 已支持 | [`clash.rs:643`](../openwrt/tungboxd/src/clash.rs#L643) | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| `transport.max_early_data` | `ws-opts.max-early-data` | 已支持 | [`clash.rs:583`](../openwrt/tungboxd/src/clash.rs#L583) | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| `transport.early_data_header_name` | `ws-opts.early-data-header-name` | 已支持 | [`clash.rs:583`](../openwrt/tungboxd/src/clash.rs#L583) | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| `transport.type: grpc` + `service_name` | `network: grpc` + `grpc-opts.grpc-service-name` | 已支持 | [`clash.rs:589`](../openwrt/tungboxd/src/clash.rs#L589) | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| `transport.idle_timeout`（grpc） | `grpc-opts.ping-interval` | 部分 | 0334 新增：秒数写成 `idle_timeout`。mihomo 的 ping-interval 是心跳间隔，sing-box 的 idle_timeout 是“空闲多久后探活”，语义相近但不完全相同。 | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| `transport.ping_timeout`（grpc） | — | 已支持（仅 JSON 透传） | 透传 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `transport.permit_without_stream`（grpc） | — | 已支持（仅 JSON 透传） | 透传 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| —（无对应字段） | `grpc-opts.grpc-user-agent` | 未支持（内核无对应） | sing-box gRPC 传输无这些字段，忽略。 | 仅读文档 |
| —（无对应字段） | `grpc-opts.max-connections` | 未支持（内核无对应） | sing-box gRPC 传输无这些字段，忽略。 | 仅读文档 |
| —（无对应字段） | `grpc-opts.min-streams` | 未支持（内核无对应） | sing-box gRPC 传输无这些字段，忽略。 | 仅读文档 |
| —（无对应字段） | `grpc-opts.max-streams` | 未支持（内核无对应） | sing-box gRPC 传输无这些字段，忽略。 | 仅读文档 |
| `transport.type: httpupgrade` + `path` / `headers` | `ws-opts.v2ray-http-upgrade: true`，或 `network: httpupgrade` | 已支持 | [`clash.rs:598`](../openwrt/tungboxd/src/clash.rs#L598) | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| `transport.host`（httpupgrade） | `ws-opts.headers.Host` / `httpupgrade-opts.headers.Host` | 已支持 | 0334：HTTPUpgrade 的 Host 取自专用 `host` 字段，所以把 Host 头提升到 `host`，其余头保留。[`clash.rs:643`](../openwrt/tungboxd/src/clash.rs#L643) | 单元测试 + sing-box check：[`transports`](../openwrt/tungboxd/src/clash_tests.rs#L182) |
| —（无对应字段） | `ws-opts.v2ray-http-upgrade-fast-open` | 未支持（内核无对应） | sing-box httpupgrade 无 fast-open，忽略。 | 仅读文档 |
| `transport.type: quic` | —（Clash 无对应键） | 已支持（仅 JSON 透传） | JSON 订阅透传，实测 1.13.21 通过 | 单元测试 + sing-box check：[`singbox_json_passthrough_of_protocol_fields`](../openwrt/tungboxd/src/clash_tests.rs#L427) |
| —（内核不识别） | `network: xhttp` + `xhttp-opts.*`（含 `reuse-settings`、`download-settings`） | 未支持（内核无对应） | 1.13.21 实测：`unknown transport type: xhttp`。节点跳过并给出原因。 | 单元测试 + sing-box check：[`vless_fields_and_reality`](../openwrt/tungboxd/src/clash_tests.rs#L152) |
| —（内核不识别） | `network: mkcp` + `mkcp-opts.*` | 未支持（内核无对应） | 1.13.21 实测：`unknown transport type: mkcp`。节点跳过并给出原因。 | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |
| —（内核不识别） | `network: mekya` + `mekya-opts.*` | 未支持（内核无对应） | 1.13.21 实测：`同 mkcp 的处理方式；实测 mkcp 返回 unknown transport type`。节点跳过并给出原因。 | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |

## 5. Shadowsocks

字段来源：[sing-box outbound/shadowsocks](https://sing-box.sagernet.org/configuration/outbound/shadowsocks/)、[mihomo ss](https://wiki.metacubex.one/config/proxies/ss/)。`network`、`udp_over_tcp`、`multiplex` 见第 2、3 节。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| `method` | `cipher` | 已支持 | 0334：必填并校验为 sing-box 接受的 18 种（含 2022 系列与 legacy 的 ctr/cfb/rc4-md5/chacha20-ietf/xchacha20）。否则整份配置会在内核启动时失败。[`clash.rs:17`](../openwrt/tungboxd/src/clash.rs#L17)、[`clash.rs:44`](../openwrt/tungboxd/src/clash.rs#L44) | 单元测试 + sing-box check：[`shadowsocks_fields`](../openwrt/tungboxd/src/clash_tests.rs#L90) |
| —（内核不识别） | `cipher`: `aes-*-ccm` / `aes-*-gcm-siv` / `chacha8-*` / `lea-*` / `aegis-*` / `aez-384` / `deoxys-ii-256-128` / `rabbit128-poly1305` | 未支持（内核无对应） | 1.13.21 实测 `unknown method`（ccm、chacha8、aegis、lea、gcm-siv 已逐个测试）；其余同属 mihomo 专有，未逐个测。Clash 与 JSON 路径都会跳过该节点。 | 单元测试 + sing-box check：[`shadowsocks_fields`](../openwrt/tungboxd/src/clash_tests.rs#L90)；单元测试 + sing-box check：[`singbox_json_skips_nodes_the_kernel_would_refuse`](../openwrt/tungboxd/src/clash_tests.rs#L415) |
| `password` | `password` | 已支持 | [`clash.rs:243`](../openwrt/tungboxd/src/clash.rs#L243) | 单元测试 + sing-box check：[`shadowsocks_fields`](../openwrt/tungboxd/src/clash_tests.rs#L90) |
| `plugin` / `plugin_opts`（obfs-local） | `plugin: obfs` / `obfs-local` / `simple-obfs`，`plugin-opts.mode` / `host` | 已支持 | [`clash.rs:446`](../openwrt/tungboxd/src/clash.rs#L446) | 单元测试 + sing-box check：[`shadowsocks_fields`](../openwrt/tungboxd/src/clash_tests.rs#L90) |
| `plugin` / `plugin_opts`（v2ray-plugin） | `plugin: v2ray-plugin`，`plugin-opts.mode` / `tls` / `host` / `path` | 已支持 | sing-box 内置 v2ray-plugin 只支持 websocket 模式；写入键为 mode、tls、host、path。 | 单元测试 + sing-box check：[`shadowsocks_fields`](../openwrt/tungboxd/src/clash_tests.rs#L90) |
| `plugin_opts`（v2ray-plugin 其他键） | `plugin-opts.mux` / `headers` / `skip-cert-verify` / `fingerprint` / `v2ray-http-upgrade` | 未核实 | 实测 `sing-box check` 不校验 plugin_opts 内的键（未知键 `bogus=1` 也通过），无法用 check 证明内核是否识别这些键，且官方文档没有列出 plugin_opts 可用键。当前忽略。 | sing-box check 实测（无法区分，故标未核实） |
| —（内核不识别） | `plugin`: `gost-plugin` / `shadow-tls` / `restls` / `kcptun` / `jls` | 未支持（内核无对应） | sing-box 只支持 `obfs-local` 与 `v2ray-plugin`（文档原文）；节点跳过并给出原因。 | 单元测试 + sing-box check：[`shadowsocks_fields`](../openwrt/tungboxd/src/clash_tests.rs#L90) |
| `tls` | `tls` | 不适用 | Shadowsocks outbound 无 tls 字段（实测 `unknown field "tls"`），代码对 ss 不输出 TLS | 单元测试 + sing-box check：[`shadowsocks_fields`](../openwrt/tungboxd/src/clash_tests.rs#L90) |

## 6. VMess

字段来源：[sing-box outbound/vmess](https://sing-box.sagernet.org/configuration/outbound/vmess/)、[mihomo vmess](https://wiki.metacubex.one/config/proxies/vmess/)。`tls`、`transport`、`multiplex`、`network` 及拨号字段见第 1–4 节，不重复列出。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| `uuid` | `uuid` | 已支持 | [`clash.rs:255`](../openwrt/tungboxd/src/clash.rs#L255) | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |
| `security` | `cipher` | 已支持 | 0334：仅允许 auto / none / zero / aes-128-gcm / chacha20-poly1305。文档列了 legacy 的 `aes-128-ctr`，但 1.13.21 实测 `unsupported security type`，所以跳过节点。[`clash.rs:37`](../openwrt/tungboxd/src/clash.rs#L37) | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |
| `alter_id` | `alterId` / `alter-id` | 已支持 | [`clash.rs:262`](../openwrt/tungboxd/src/clash.rs#L262) | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |
| `global_padding` | `global-padding` | 已支持 | [`clash.rs:266`](../openwrt/tungboxd/src/clash.rs#L266) | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |
| `authenticated_length` | `authenticated-length` | 已支持 | [`clash.rs:269`](../openwrt/tungboxd/src/clash.rs#L269) | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |
| `packet_encoding`（`packetaddr` / `xudp`） | `packet-encoding`，兼容 `xudp: true` / `packet-addr: true` | 已支持 | [`clash.rs:409`](../openwrt/tungboxd/src/clash.rs#L409) | 单元测试 + sing-box check：[`vmess_fields`](../openwrt/tungboxd/src/clash_tests.rs#L128) |

## 7. VLESS

字段来源：[sing-box outbound/vless](https://sing-box.sagernet.org/configuration/outbound/vless/)、[mihomo vless](https://wiki.metacubex.one/config/proxies/vless/)。`tls`（含 Reality）、`transport`、`multiplex`、`network` 及拨号字段见第 1–4 节，不重复列出。JSON 路径中 Reality 缺 uTLS 时自动补 `chrome`（内核要求 `uTLS is required by reality client`）。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| `uuid` | `uuid` | 已支持 | [`clash.rs:255`](../openwrt/tungboxd/src/clash.rs#L255) | 单元测试 + sing-box check：[`vless_fields_and_reality`](../openwrt/tungboxd/src/clash_tests.rs#L152) |
| `flow` | `flow` | 已支持 | 0334：只允许 `xtls-rprx-vision`；`xtls-rprx-vision-udp443`、`xtls-rprx-origin` 经实测被内核拒绝，改为跳过节点。[`clash.rs:277`](../openwrt/tungboxd/src/clash.rs#L277) | 单元测试 + sing-box check：[`vless_fields_and_reality`](../openwrt/tungboxd/src/clash_tests.rs#L152) |
| `packet_encoding` | `packet-encoding`（`xudp` / `packetaddr`） | 已支持 | 注意：sing-box 对 vless 缺省使用 xudp，Clash 缺省为不封装。未写该键时不覆盖内核缺省。 | 单元测试 + sing-box check：[`vless_fields_and_reality`](../openwrt/tungboxd/src/clash_tests.rs#L152) |
| —（无对应字段） | `encryption`（`mlkem768x25519plus...`） | 未支持（内核无对应） | 1.13.21 实测 `unknown field "encryption"`。非空且不是 `none` 时跳过节点；空串或 `none` 视为未启用。[`clash.rs:283`](../openwrt/tungboxd/src/clash.rs#L283) | 单元测试 + sing-box check：[`vless_fields_and_reality`](../openwrt/tungboxd/src/clash_tests.rs#L152) |

## 8. Trojan

字段来源：[sing-box outbound/trojan](https://sing-box.sagernet.org/configuration/outbound/trojan/)、[mihomo trojan](https://wiki.metacubex.one/config/proxies/trojan/)。`tls`（必选）、`transport`、`multiplex`、`network` 及拨号字段见第 1–4 节，不重复列出。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| `password` | `password` | 已支持 | [`clash.rs:287`](../openwrt/tungboxd/src/clash.rs#L287) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| —（无对应字段） | `ss-opts.enabled`（trojan-go 的 SS AEAD 层） | 未支持（内核无对应） | sing-box 无此层，直接连会握手失败。0334 起启用时跳过节点。[`clash.rs:289`](../openwrt/tungboxd/src/clash.rs#L289) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| —（无对应字段） | `ss-opts.method`（trojan-go 的 SS AEAD 层） | 未支持（内核无对应） | sing-box 无此层，直接连会握手失败。0334 起启用时跳过节点。[`clash.rs:289`](../openwrt/tungboxd/src/clash.rs#L289) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |
| —（无对应字段） | `ss-opts.password`（trojan-go 的 SS AEAD 层） | 未支持（内核无对应） | sing-box 无此层，直接连会握手失败。0334 起启用时跳过节点。[`clash.rs:289`](../openwrt/tungboxd/src/clash.rs#L289) | 单元测试 + sing-box check：[`trojan_and_tls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L203) |

## 9. Hysteria（v1）与 Hysteria2

字段来源：[sing-box outbound/hysteria](https://sing-box.sagernet.org/configuration/outbound/hysteria/)、[sing-box outbound/hysteria2](https://sing-box.sagernet.org/configuration/outbound/hysteria2/)、[mihomo hysteria](https://wiki.metacubex.one/config/proxies/hysteria/)、[mihomo hysteria2](https://wiki.metacubex.one/config/proxies/hysteria2/)。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| `server_ports`（hysteria） | `ports`、`mport` | 已支持 | [`clash.rs:431`](../openwrt/tungboxd/src/clash.rs#L431) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| `hop_interval`（hysteria） | `hop-interval` | 已支持 | [`clash.rs:431`](../openwrt/tungboxd/src/clash.rs#L431) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| `up_mbps`（hysteria，必填） | `up`（支持 `Mbps`/`Gbps`/`Kbps` 后缀，缺省 Mbps） | 已支持 | 0334：缺任一项时跳过节点（内核报 `missing upload speed` 会让整份配置失效）。[`clash.rs:324`](../openwrt/tungboxd/src/clash.rs#L324)、[`clash.rs:148`](../openwrt/tungboxd/src/clash.rs#L148) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| `down_mbps`（hysteria，必填） | `down`（支持 `Mbps`/`Gbps`/`Kbps` 后缀，缺省 Mbps） | 已支持 | 0334：缺任一项时跳过节点（内核报 `missing upload speed` 会让整份配置失效）。[`clash.rs:324`](../openwrt/tungboxd/src/clash.rs#L324)、[`clash.rs:148`](../openwrt/tungboxd/src/clash.rs#L148) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| `up`（带单位字符串） | — | 已支持（仅 JSON 透传） | JSON 透传（实测 1.13.21 通过）；缺少时同样会被跳过 | 单元测试 + sing-box check：[`singbox_json_skips_nodes_the_kernel_would_refuse`](../openwrt/tungboxd/src/clash_tests.rs#L415) |
| `down`（带单位字符串） | — | 已支持（仅 JSON 透传） | JSON 透传（实测 1.13.21 通过）；缺少时同样会被跳过 | 单元测试 + sing-box check：[`singbox_json_skips_nodes_the_kernel_would_refuse`](../openwrt/tungboxd/src/clash_tests.rs#L415) |
| `auth_str` | `auth-str` / `auth_str` | 已支持 | [`clash.rs:317`](../openwrt/tungboxd/src/clash.rs#L317) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| `auth`（base64） | `auth` | 已支持 | [`clash.rs:318`](../openwrt/tungboxd/src/clash.rs#L318) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| `obfs`（hysteria，字符串） | `obfs` | 已支持 | [`clash.rs:335`](../openwrt/tungboxd/src/clash.rs#L335) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| `recv_window_conn` | `recv-window-conn` | 已支持 | 0334 新增。[`clash.rs:326`](../openwrt/tungboxd/src/clash.rs#L326) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| `recv_window` | `recv-window` | 已支持 | 0334 新增。[`clash.rs:329`](../openwrt/tungboxd/src/clash.rs#L329) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| `disable_mtu_discovery` | `disable_mtu_discovery` / `disable-mtu-discovery` | 已支持 | 0334 新增。[`clash.rs:332`](../openwrt/tungboxd/src/clash.rs#L332) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| —（无对应字段） | `protocol: wechat-video` | 未支持（内核无对应） | sing-box hysteria 只有 UDP（实测 `protocol` 字段不存在）；非 udp 的节点跳过。`fast-open` 无对应字段，忽略。[`clash.rs:320`](../openwrt/tungboxd/src/clash.rs#L320) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| —（无对应字段） | `protocol: faketcp` | 未支持（内核无对应） | sing-box hysteria 只有 UDP（实测 `protocol` 字段不存在）；非 udp 的节点跳过。`fast-open` 无对应字段，忽略。[`clash.rs:320`](../openwrt/tungboxd/src/clash.rs#L320) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| —（无对应字段） | `fast-open` | 未支持（内核无对应） | sing-box hysteria 只有 UDP（实测 `protocol` 字段不存在）；非 udp 的节点跳过。`fast-open` 无对应字段，忽略。[`clash.rs:320`](../openwrt/tungboxd/src/clash.rs#L320) | 单元测试 + sing-box check：[`hysteria_fields`](../openwrt/tungboxd/src/clash_tests.rs#L254) |
| `server_ports`（hysteria2） | `ports` | 已支持 | [`clash.rs:431`](../openwrt/tungboxd/src/clash.rs#L431) | 单元测试 + sing-box check：[`hysteria2_fields`](../openwrt/tungboxd/src/clash_tests.rs#L275) |
| `hop_interval`（hysteria2） | `hop-interval` | 部分 | `hop-interval` 在 mihomo 可写区间 `15-30`，sing-box 只有单值，0334 取区间下限；sing-box 无 `hop_interval_max`（实测 unknown field）。 | 单元测试 + sing-box check：[`hysteria2_fields`](../openwrt/tungboxd/src/clash_tests.rs#L275) |
| `up_mbps`（hysteria2，可选） | `up` | 已支持 | 不填时内核用 BBR | 单元测试 + sing-box check：[`hysteria2_fields`](../openwrt/tungboxd/src/clash_tests.rs#L275) |
| `down_mbps`（hysteria2，可选） | `down` | 已支持 | 不填时内核用 BBR | 单元测试 + sing-box check：[`hysteria2_fields`](../openwrt/tungboxd/src/clash_tests.rs#L275) |
| `password` | `password` | 已支持 | [`clash.rs:293`](../openwrt/tungboxd/src/clash.rs#L293) | 单元测试 + sing-box check：[`hysteria2_fields`](../openwrt/tungboxd/src/clash_tests.rs#L275) |
| `obfs.type` | `obfs: salamander` | 已支持 | [`clash.rs:304`](../openwrt/tungboxd/src/clash.rs#L304) | 单元测试 + sing-box check：[`hysteria2_fields`](../openwrt/tungboxd/src/clash_tests.rs#L275) |
| `obfs.password` | `obfs-password` | 已支持 | [`clash.rs:304`](../openwrt/tungboxd/src/clash.rs#L304) | 单元测试 + sing-box check：[`hysteria2_fields`](../openwrt/tungboxd/src/clash_tests.rs#L275) |
| —（内核不识别） | `obfs: gecko` | 未支持（内核无对应） | 1.13.21 实测 `unknown obfs type: gecko`；节点跳过。 | 单元测试 + sing-box check：[`hysteria2_fields`](../openwrt/tungboxd/src/clash_tests.rs#L275) |
| —（内核不识别） | `obfs-min-packet-size` | 未支持（内核无对应） | 1.13.21 实测 `unknown obfs type: gecko`；节点跳过。 | 单元测试 + sing-box check：[`hysteria2_fields`](../openwrt/tungboxd/src/clash_tests.rs#L275) |
| —（内核不识别） | `obfs-max-packet-size` | 未支持（内核无对应） | 1.13.21 实测 `unknown obfs type: gecko`；节点跳过。 | 单元测试 + sing-box check：[`hysteria2_fields`](../openwrt/tungboxd/src/clash_tests.rs#L275) |
| `brutal_debug` | — | 已支持（仅 JSON 透传） | 透传 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| —（无对应字段） | `bbr-profile` | 未支持（内核无对应） | sing-box 无这些字段，忽略（只影响性能调优）。 | 仅读文档 |
| —（无对应字段） | `handshake-timeout` | 未支持（内核无对应） | sing-box 无这些字段，忽略（只影响性能调优）。 | 仅读文档 |
| —（无对应字段） | `initial-stream-receive-window` | 未支持（内核无对应） | sing-box 无这些字段，忽略（只影响性能调优）。 | 仅读文档 |
| —（无对应字段） | `max-stream-receive-window` | 未支持（内核无对应） | sing-box 无这些字段，忽略（只影响性能调优）。 | 仅读文档 |
| —（无对应字段） | `initial-connection-receive-window` | 未支持（内核无对应） | sing-box 无这些字段，忽略（只影响性能调优）。 | 仅读文档 |
| —（无对应字段） | `max-connection-receive-window` | 未支持（内核无对应） | sing-box 无这些字段，忽略（只影响性能调优）。 | 仅读文档 |
| —（无对应字段） | `realm-opts`（`enable: true`） | 未支持（内核无对应） | 无对应字段，0334 起启用时跳过节点。[`clash.rs:301`](../openwrt/tungboxd/src/clash.rs#L301) | 单元测试 + sing-box check：[`hysteria2_fields`](../openwrt/tungboxd/src/clash_tests.rs#L275) |

## 10. TUIC（v5）

字段来源：[sing-box outbound/tuic](https://sing-box.sagernet.org/configuration/outbound/tuic/)、[mihomo tuic](https://wiki.metacubex.one/config/proxies/tuic/)。`tls`（必选，含 `disable_sni`）与 `network` 见第 1、2 节。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| `uuid` | `uuid` | 已支持 | [`clash.rs:338`](../openwrt/tungboxd/src/clash.rs#L338) | 单元测试 + sing-box check：[`tuic_fields`](../openwrt/tungboxd/src/clash_tests.rs#L291) |
| `password` | `password` | 已支持 | [`clash.rs:338`](../openwrt/tungboxd/src/clash.rs#L338) | 单元测试 + sing-box check：[`tuic_fields`](../openwrt/tungboxd/src/clash_tests.rs#L291) |
| `congestion_control` | `congestion-controller` | 已支持 | 0334：只允许 cubic / new_reno / bbr（`bbr2` 实测被内核拒绝）。[`clash.rs:346`](../openwrt/tungboxd/src/clash.rs#L346) | 单元测试 + sing-box check：[`tuic_fields`](../openwrt/tungboxd/src/clash_tests.rs#L291) |
| `udp_relay_mode` | `udp-relay-mode`（native / quic） | 已支持 | 0334：限制取值；与 `udp_over_stream` 互斥，后者为真时不写（实测两者同时存在报 conflict）。[`clash.rs:354`](../openwrt/tungboxd/src/clash.rs#L354) | 单元测试 + sing-box check：[`tuic_fields`](../openwrt/tungboxd/src/clash_tests.rs#L291) |
| `udp_over_stream` | `udp-over-stream` | 已支持 | [`clash.rs:351`](../openwrt/tungboxd/src/clash.rs#L351) | 单元测试 + sing-box check：[`tuic_fields`](../openwrt/tungboxd/src/clash_tests.rs#L291) |
| `zero_rtt_handshake` | `reduce-rtt` | 已支持 | [`clash.rs:359`](../openwrt/tungboxd/src/clash.rs#L359) | 单元测试 + sing-box check：[`tuic_fields`](../openwrt/tungboxd/src/clash_tests.rs#L291) |
| `heartbeat` | `heartbeat-interval`（毫秒） | 已支持 | [`clash.rs:362`](../openwrt/tungboxd/src/clash.rs#L362) | 单元测试 + sing-box check：[`tuic_fields`](../openwrt/tungboxd/src/clash_tests.rs#L291) |
| —（无对应字段） | `token`（TUIC v4） | 未支持（内核无对应） | sing-box 只支持 v5，v4 节点跳过。[`clash.rs:340`](../openwrt/tungboxd/src/clash.rs#L340) | 单元测试 + sing-box check：[`tuic_fields`](../openwrt/tungboxd/src/clash_tests.rs#L291) |
| —（无对应字段） | `request-timeout` | 未支持（内核无对应） | 实测 `unknown field`，忽略。 | 仅读文档 |
| —（无对应字段） | `max-udp-relay-packet-size` | 未支持（内核无对应） | 实测 `unknown field`，忽略。 | 仅读文档 |
| —（无对应字段） | `fast-open` | 未支持（内核无对应） | 无对应字段，忽略。 | 仅读文档 |
| —（无对应字段） | `max-open-streams` | 未支持（内核无对应） | 无对应字段，忽略。 | 仅读文档 |
| —（无对应字段） | `bbr-profile` | 未支持（内核无对应） | 无对应字段，忽略。 | 仅读文档 |
| `server`（用 `server_name` 保留 SNI） | `ip`（覆盖 DNS 结果） | 未支持（可补） | 可补：令 `server` = `ip`、`tls.server_name` = 原 `server`（未显式给 sni 时）。涉及证书校验与 SNI 语义，需要单独评估，本轮不做。 | 仅读文档 |

## 11. AnyTLS

字段来源：[sing-box outbound/anytls](https://sing-box.sagernet.org/configuration/outbound/anytls/)、[mihomo anytls](https://wiki.metacubex.one/config/proxies/anytls/)。Base64/URI 订阅目前只解析 AnyTLS，见第 14 节。`tls`（必选）见第 1 节。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| `password` | `password` | 已支持 | [`clash.rs:365`](../openwrt/tungboxd/src/clash.rs#L365) | 单元测试 + sing-box check：[`anytls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L311) |
| `idle_session_check_interval` | `idle-session-check-interval`（秒） | 已支持 | [`clash.rs:368`](../openwrt/tungboxd/src/clash.rs#L368) | 单元测试 + sing-box check：[`anytls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L311) |
| `idle_session_timeout` | `idle-session-timeout`（秒） | 已支持 | [`clash.rs:371`](../openwrt/tungboxd/src/clash.rs#L371) | 单元测试 + sing-box check：[`anytls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L311) |
| `min_idle_session` | `min-idle-session` | 已支持 | [`clash.rs:374`](../openwrt/tungboxd/src/clash.rs#L374) | 单元测试 + sing-box check：[`anytls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L311) |
| `client_metadata`（1.13.16 起） | `client-metadata` | 已支持 | 0334 新增，字符串原样透传，未填不写（mihomo 1.19.30 起也不再默认发送）。[`clash.rs:376`](../openwrt/tungboxd/src/clash.rs#L376) | 单元测试 + sing-box check：[`anytls_fields`](../openwrt/tungboxd/src/clash_tests.rs#L311) |

## 12. Naive

字段来源：[sing-box outbound/naive](https://sing-box.sagernet.org/configuration/outbound/naive/)。mihomo 官方 proxies 目录没有 naive 页面，所以 Clash 键名一律未核实。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| 整个 outbound | `type: naive` | 未支持（内核无对应） | VM 2223 的 sing-box 1.13.21 编译标签为 `with_clash_api,with_gvisor,with_quic,with_tailscale,with_utls,with_wireguard`，不含 `with_naive_outbound`，实测 `naive outbound is not included in this build`。含 naive 节点会让整份配置启动失败，所以 0334 起 Clash 与 JSON 两条路径都跳过 naive 节点。若以后固件包带 naive，可恢复。[`clash.rs:42`](../openwrt/tungboxd/src/clash.rs#L42) | 单元测试 + sing-box check：[`http_socks_and_naive`](../openwrt/tungboxd/src/clash_tests.rs#L324)；单元测试 + sing-box check：[`singbox_json_skips_nodes_the_kernel_would_refuse`](../openwrt/tungboxd/src/clash_tests.rs#L415) |
| `username` | 未核实 | 未核实 | 字段名在 sing-box 文档中存在；实测 decode 阶段通过（其后因内核未编译 naive 失败） | 仅读文档 |
| `password` | 未核实 | 未核实 | 字段名在 sing-box 文档中存在；实测 decode 阶段通过（其后因内核未编译 naive 失败） | 仅读文档 |
| `insecure_concurrency` | 未核实 | 未核实 | 实测 decode 阶段通过（同上），无法验证语义 | 仅读文档 |
| `extra_headers` | 未核实 | 未核实 | 实测 decode 阶段通过（同上），无法验证语义 | 仅读文档 |
| `quic` | 未核实 | 未核实 | 实测 decode 阶段通过（同上），无法验证语义 | 仅读文档 |
| `quic_congestion_control` | 未核实 | 未核实 | 实测 decode 阶段通过（同上），无法验证语义 | 仅读文档 |
| `udp_over_tcp` | 未核实 | 未核实 | 实测 decode 阶段通过（同上），无法验证语义 | 仅读文档 |
| `tls`（仅 `server_name` / `certificate` / `ech` 生效） | 未核实 | 未核实 | 文档说明 | 仅读文档 |

## 13. HTTP 与 SOCKS

字段来源：[sing-box outbound/http](https://sing-box.sagernet.org/configuration/outbound/http/)、[sing-box outbound/socks](https://sing-box.sagernet.org/configuration/outbound/socks/)、[mihomo http](https://wiki.metacubex.one/config/proxies/http/)、[mihomo socks](https://wiki.metacubex.one/config/proxies/socks/)。http 的 `tls` 见第 1 节。

| sing-box 字段 | Clash 键 | 状态 | 依据 | 验证方式 |
|---|---|---|---|---|
| `username`（http） | `username` | 已支持 | [`clash.rs:378`](../openwrt/tungboxd/src/clash.rs#L378) | 单元测试 + sing-box check：[`http_socks_and_naive`](../openwrt/tungboxd/src/clash_tests.rs#L324) |
| `password`（http） | `password` | 已支持 | [`clash.rs:378`](../openwrt/tungboxd/src/clash.rs#L378) | 单元测试 + sing-box check：[`http_socks_and_naive`](../openwrt/tungboxd/src/clash_tests.rs#L324) |
| `headers`（http） | `headers` | 已支持 | 0334 新增。[`clash.rs:384`](../openwrt/tungboxd/src/clash.rs#L384) | 单元测试 + sing-box check：[`http_socks_and_naive`](../openwrt/tungboxd/src/clash_tests.rs#L324) |
| `path`（http） | —（Clash 无对应键） | 已支持（仅 JSON 透传） | JSON 透传 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| `username`（socks） | `username` | 已支持 | 同上（Clash `socks5` 映射为 sing-box `socks`） | 单元测试 + sing-box check：[`http_socks_and_naive`](../openwrt/tungboxd/src/clash_tests.rs#L324) |
| `password`（socks） | `password` | 已支持 | 同上（Clash `socks5` 映射为 sing-box `socks`） | 单元测试 + sing-box check：[`http_socks_and_naive`](../openwrt/tungboxd/src/clash_tests.rs#L324) |
| `version`（socks） | —（Clash 无对应键） | 已支持（仅 JSON 透传） | JSON 透传（`4` / `4a` / `5`） | 单元测试 + sing-box check：[`singbox_json_passthrough_of_protocol_fields`](../openwrt/tungboxd/src/clash_tests.rs#L427) |
| `network`（socks） | `udp: false` | 部分 | 同第 2 节 `network` 的说明 | 单元测试 + sing-box check：[`http_socks_and_naive`](../openwrt/tungboxd/src/clash_tests.rs#L324) |
| `udp_over_tcp`（socks） | —（Clash 无对应键） | 已支持（仅 JSON 透传） | JSON 透传 | 单元测试 + sing-box check：[`singbox_json_passthrough_matrix`](../openwrt/tungboxd/src/clash_tests.rs#L447) |
| —（无对应字段） | `socks5` 的 `tls: true` | 未支持（内核无对应） | sing-box socks 无 tls 字段（实测 unknown field），直接忽略会变成明文代理，所以 0334 起跳过节点。[`clash.rs:382`](../openwrt/tungboxd/src/clash.rs#L382) | 单元测试 + sing-box check：[`http_socks_and_naive`](../openwrt/tungboxd/src/clash_tests.rs#L324) |

## 14. 导入格式现状（不计入统计）

| 格式 | 现状 |
|---|---|
| Clash / Clash.Meta YAML | 支持，见上文各节 |
| sing-box JSON（含 Base64 包裹） | 支持：保留节点字段，按上文规则删除/拒绝/规整 |
| Base64 / 纯文本 URI 列表 | 本轮不做。目前只解析 `anytls://`（[`subscription.rs:161`](../openwrt/tungboxd/src/subscription.rs#L161)），其余协议的 URI 整行计入跳过 |
| 跳过原因展示 | 守护进程已通过 RPC 的 `skipped` 返回原因，但 UI 只显示跳过数量，另有改动处理，本轮不做 |


## 汇总

| 状态 | 行数 |
|---|---|
| 已支持 | 89 |
| 已支持（仅 JSON 透传） | 31 |
| 部分 | 5 |
| 未支持（可补） | 2 |
| 未支持（内核无对应） | 43 |
| 故意不支持 | 15 |
| 未核实 | 10 |
| 不适用 | 4 |
| 合计 | 199 |

- 覆盖率（已支持 + 仅 JSON 透传）÷（已支持 + 仅 JSON 透传 + 部分 + 未支持可补 + 未支持内核无）：**120/170 = 71%**。
- 剔除内核无对应字段后，可实现范围内：**120/127 = 94%**；其中“部分” 5 行有语义差异，“未支持（可补）” 2 行本轮未做（`ip-version`、TUIC `ip`）。
- 测试：`cargo test` 共 71 项（0333 为 52 项，新增 19 项）全部通过；设置 `TUNGBOX_SINGBOX_CHECK_SSH` 后，转换结果与 JSON 订阅导入结果都会逐个交给 VM 2223 的 sing-box 1.13.21 校验。
- 故意不支持 15 行，均为安全或路由边界：`detour`/`dialer-proxy` 链式代理会绕过 TungBox 的分组与路由；`bind_interface`、`inet4/6_bind_address`、`netns`、`network_strategy` 系列改变出口网卡；`routing_mark` 与 nftables 标记冲突；`domain_resolver`/`domain_strategy` 由 TungBox 统一生成 DNS；`*_path` 本地文件字段会让内核读设备文件，且报错回显文件内容。
- 未核实 10 行：Naive 的 Clash 键名（mihomo 无文档页）、v2ray-plugin 的附加 plugin-opts、`reality-opts.support-x25519mlkem768` 与 `curve_preferences` 的对应关系。

## 本轮发现并修复的既有问题（0333 → 0334）

- JSON 订阅里的 `tcp_multi_path` 因键名以 `_path` 结尾被当作文件路径，节点整体被跳过。
- 内核会在启动时拒绝的取值此前会被写入配置，一个坏节点就让整份配置失效：Shadowsocks 不支持的 cipher 或缺 cipher、VMess `aes-128-ctr`、VLESS `xtls-rprx-vision-udp443`、TUIC `bbr2`、Hysteria 缺 up/down、naive（固件内核未编译）。现在这些节点在导入时被跳过并带原因。
- 静默忽略后会得到错误行为的字段：socks5 的 `tls: true`（变成明文）、trojan-go `ss-opts`、`shadow-tls-opts` / `restls-opts` / `jls-opts` / `tlsmirror-opts`、hysteria2 `realm-opts`。现在整节点跳过。
- Shadowsocks UDP over TCP 未写版本时，Clash 缺省 v1、sing-box 缺省 v2，已显式写 v1。
- `client-fingerprint: iOS` 会写出内核不认识的 `iOS`（内核只认小写 `ios`）；`client-fingerprint: 360` 被 YAML 解析为数字而丢失。
- JSON 里的 `network_strategy` 与 `tcp_fast_open` 同时出现时内核报 conflict，现在随选网字段一并删除。
- JSON 里 Reality 缺 uTLS 内核会拒绝，现补 `chrome`；`multiplex` 与 UoT / vless flow 共存、TUIC `udp_over_stream` 与 `udp_relay_mode` 共存会被规整。


## 复现

```sh
cd openwrt/tungboxd
# 只跑转换断言（没有 sing-box 时 check 步骤会打印 SKIPPED）
cargo test
# 完整验证：把每个转换结果交给 VM 2223 上的 sing-box check
TUNGBOX_SINGBOX_CHECK_SSH='-p 2223 root@127.0.0.1' TUNGBOX_REQUIRE_SINGBOX_CHECK=1 cargo test
```
`TUNGBOX_REQUIRE_SINGBOX_CHECK=1` 会把“找不到 sing-box”变成失败，防止测试在无内核环境里静默通过。本机装有 `sing-box` 时也可直接使用。测试文件里的密码、UUID、证书和私钥都是假值（证书为一次性自签，私钥无任何用途）。
