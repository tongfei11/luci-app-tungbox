# luci-app-tungbox

TungBox 的 OpenWrt 版本：Rust 管理守护进程 + ucode/rpcd 桥接 + LuCI 前端，使用 sing-box 代理内核。

当前编译版本：`0331`。实现从 TungBox-main 的 `9379841`（0317）迁入；主要开发与联调基线为 OpenWrt 25.12 ARM64 VM。模拟 LAN 的 IPv4 转发、透明 UDP/QUIC、权限及断电恢复已验收，真实 IPv6 目的出口和其他硬件兼容性仍有限制，见 [0331 完整批次验收报告](docs/ACCEPTANCE_0331_2026-12-03.md)。

- [最终设计方案](docs/DESIGN_PLAN.md)
- [开发、构建与 VM 部署说明](openwrt/README.md)
- [会话衔接与迁移记录](docs/SESSION_HANDOFF.md)

入口：**服务 → TungBox**。包含概览、节点、订阅、规则、设备管理、局域网代理、连接与日志、配置。

```sh
cargo test --manifest-path openwrt/tungboxd/Cargo.toml
./openwrt/scripts/build-rust.sh host
./openwrt/scripts/run-vm.sh
./openwrt/scripts/deploy-vm.sh
```

本地 VM 镜像与数据位于 `.local-docs/openwrt-vm/`，不纳入 Git。旧项目保留原始副本，后续开发以本仓库为准。
