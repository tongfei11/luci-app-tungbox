# 四款代理复测结果

2026-12-03 0331 更新：已重新完成四款同节点对照，最新样本包含真实请求失败及下载超时，见 [0331 验收与性能报告](ACCEPTANCE_0331_2026-12-03.md)。下文保留旧轮次数据，不能替代最新结果。

2026-12-02：性能采集完成，完整功能验收尚未完成。

2026-12-03 更新：0330 已提交，新增 DNS 入站故障回滚、整机重启、未确认配置重启恢复及短时连续透明请求验证。功能最新状态见 `ACCEPTANCE_0330_2026-12-03.md`；下文“未关闭问题”为 0329 当时记录，不代表均在 0330 复现。四款性能数据未重测。

隔离 OpenWrt ARM64 VM，2 vCPU / 512 MB，同一 Trojan 节点；正反顺序各一轮，八轮出口哈希一致。通过插件启动的本机 SOCKS 入口测试，每款串行 6 次、并发合计 8 次、1 MB 下载两次。

| 软件 | 串行成功 | 并发成功 | TTFB 中位数 ms | 下载平均 Mbps |
|---|---:|---:|---:|---:|
| TungBox | 6/6 | 8/8 | 3428.8 | 1.780 |
| OpenClash | 6/6 | 7/8 | 3411.2 | 1.811 |
| PassWall | 6/6 | 7/8 | 3375.4 | 1.745 |
| SSR Plus | 6/6 | 8/8 | 3450.1 | 1.853 |

TungBox 本轮小样本表现接近其他三款，不能据此推断峰值性能或长期稳定性。手机热点与公网链路影响未消除；本轮并非 LAN 透明代理吞吐对照。

功能实测成功：两种路由模式的 IPv4 透明 HTTPS、防火墙重载后 HTTPS、SOCKS5 UDP/STUN、WAN 重连后 HTTPS、Core 崩溃恢复、服务重启。90 秒未确认回滚后 DNS 模式与预期一致，最终 active/confirmed revision 为 85，pending_task 为空。

未关闭问题：配置切换后 DNS 超时、rule/force_proxy 超时。block 仅观察到 DNS 超时，不足以证明完整屏蔽；bypass 不能仅依靠受限公网网站判断。IPv6 Fake-IP HTTPS 有成功样本，Redir-Host 出现 EOF；热点 IPv6 上游能力未独立验证。

先前宿主机 DNS 转发进程缺失导致 PassWall/SSR Plus 超时，恢复后重新采集本报告的八轮。失败样本单独保留，未用于比较。

原始性能数据：`.local-docs/benchmark/0329-common-performance.json`。
功能数据：`.local-docs/benchmark/0329-final-results.json`。
失败轮：`.local-docs/benchmark/resume-without-dns-bridge-performance.json`。

结束后已恢复隔离 VM 的 TungBox 服务，并读回进程及正常状态。本轮未修改产品代码；已有工作区代码变更尚未在本轮收尾。
