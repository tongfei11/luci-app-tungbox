# 0328 IP 与访问检查模块

参考用户指定的 OpenClash 源码：

- 模板：https://github.com/vernesong/OpenClash/blob/master/luci-app-openclash/luasrc/view/openclash/myip.htm
- 脚本：https://github.com/vernesong/OpenClash/blob/master/luci-app-openclash/root/www/luci-static/resources/openclash/js/myip.js
- 样式：https://github.com/vernesong/OpenClash/blob/master/luci-app-openclash/root/www/luci-static/resources/openclash/css/oc-client.css
- 后端：https://github.com/vernesong/OpenClash/blob/master/luci-app-openclash/luasrc/controller/openclash.lua

## 源码核对

模块是 OpenClash 自身实现，并非嵌入 ip.skk.moe 网页。左右两个面板各含 2×2 卡片，分别展示 PConline / IPIP.NET / IP.SB / IPIFY，以及百度 / 网易云音乐 / GitHub / YouTube。

原版默认路由器模式，IP 与访问检查会同步切换为浏览器或路由器来源。路由器访问延迟优先使用 TLS 握手时间，其次 TCP 连接时间和总时间；403/404 表示服务器已响应，不代表业务授权通过。曲线仅保存真实的历史成功样本（最多 10 个）。

原版地球按钮另含流媒体解锁功能，依赖 OpenClash/Mihomo 专用检测接口；本轮复刻用户截图中的 IP + 访问检查部分，工具栏提供隐私、来源切换和刷新。

## TungBox 适配

- 原生 LuCI 模块独立实现布局及状态，放在首页基本配置与保存按钮之后。
- 路由器模式使用只读后台任务，不阻塞页面 RPC；只允许固定服务目标，拒绝任意地址或文件路径。
- 路由器模式在主开关开启时通过本机 sing-box 内部代理（`127.0.0.1:17890`）发起探测，真实反映经代理后的出口 IP 与目标可达性；若核心代理未监听则返回明确的「核心代理未运行」提示，避免与网络不通混淆。主开关关闭时回退为路由器直连探测。
- 浏览器模式使用当前终端网络；请求失败、超时或跨域限制按卡片展示，禁止将失败结果标为成功。
- PConline GBK 文本在浏览器解码；浏览器 JSONP 隔离于 sandbox iframe，避免第三方脚本访问 LuCI 管理页。
- 修改检测来源不会改变代理配置；页面不可见时暂停定时检测，刷新或卸载后旧结果不可覆盖新状态。
- MIT 来源声明随插件提供于 tungbox-connectivity-NOTICE.txt。
