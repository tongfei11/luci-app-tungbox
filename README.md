# luci-app-tungbox

**TungBox** 的 OpenWrt 路由器版本（LuCI 应用 + Go 轻量核心引擎 + `sing-box`）。

- 完整继承 [TungBox](https://github.com/tongfei11/TungBox) 的订阅解析、Clash YAML 转换、分订阅自定义规则/规则集、DNS/Fake-IP/Hosts 与克制的交互体验。
- 同时兼容 **OpenWrt 24.10（`.ipk` / `opkg`）** 与 **OpenWrt 25.12（`.apk` / Alpine Package Keeper）**。
- 后端采用静态编译的 Go 辅助工具（`tungbox-ctl`）+ `procd` 进程守护 + `rpcd` 认证代理 + LuCI JS 前端，路由器侧单 `sing-box` 实例运行。

## 设计方案

完整架构、功能映射、网络与防火墙联动设计及分阶段实施计划请参阅：

- [docs/DESIGN_PLAN.md](docs/DESIGN_PLAN.md)

## 当前状态

项目初始化与架构设计阶段（Milestone 0 准备中）。
