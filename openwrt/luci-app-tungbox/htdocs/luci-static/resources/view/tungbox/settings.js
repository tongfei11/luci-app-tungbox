'use strict';
'require view';
'require ui';
'require view.tungbox.api as api';

return view.extend({
	load: function() {
		return Promise.all([api.getConfig(), api.coreInfo()]);
	},

	render: function(results) {
		const cfgWrap = results[0] || {};
		const activeCfg = cfgWrap.active || {};
		const coreInfo = results[1] || {};
		const dns = activeCfg.dns || {};
		const tun = activeCfg.tun || {};
		const core = activeCfg.core || {};

		// DNS inputs
		const localDns = E('input', { type: 'text', class: 'cbi-input-text', value: dns.local_server || '223.5.5.5' });
		const proxyDns = E('input', { type: 'text', class: 'cbi-input-text', value: dns.proxy_server || 'https://1.1.1.1/dns-query' });
		const strategySel = E('select', { class: 'cbi-input-select' }, [
			E('option', { value: 'prefer_ipv4', selected: dns.strategy === 'prefer_ipv4' }, 'IPv4 优先 (默认)'),
			E('option', { value: 'prefer_ipv6', selected: dns.strategy === 'prefer_ipv6' }, 'IPv6 优先'),
			E('option', { value: 'ipv4_only', selected: dns.strategy === 'ipv4_only' }, '仅 IPv4'),
			E('option', { value: 'ipv6_only', selected: dns.strategy === 'ipv6_only' }, '仅 IPv6')
		]);
		const fakeipRange = E('input', { type: 'text', class: 'cbi-input-text', value: dns.fakeip_range || '198.18.0.0/15' });

		// TUN & routing inputs
		const routeModeSel = E('select', { class: 'cbi-input-select' }, [
			E('option', { value: 'nftables', selected: activeCfg.transparent_route_mode === 'nftables' }, '插件自管 nftables 表（推荐，按设备精确隔离与回滚）'),
			E('option', { value: 'auto_redirect', selected: activeCfg.transparent_route_mode === 'auto_redirect' }, 'sing-box 内置 auto_redirect')
		]);
		const mtuInput = E('input', { type: 'number', class: 'cbi-input-text', value: tun.mtu || 1500 });
		const stackSel = E('select', { class: 'cbi-input-select' }, [
			E('option', { value: 'mixed', selected: tun.stack === 'mixed' }, 'Mixed'),
			E('option', { value: 'system', selected: tun.stack === 'system' }, 'System'),
			E('option', { value: 'gvisor', selected: tun.stack === 'gvisor' }, 'gVisor')
		]);
		const routerSelfCheck = E('input', { type: 'checkbox', checked: !!activeCfg.router_self_proxy });

		// Core & system inputs
		const coreBinInput = E('input', { type: 'text', class: 'cbi-input-text', value: core.binary_path || '/usr/bin/sing-box' });
		const proxyFirstCheck = E('input', { type: 'checkbox', checked: core.proxy_first_fetch !== false });

		return E('div', { class: 'cbi-map' }, [
			E('h2', {}, '配置'),

			E('div', { class: 'cbi-section' }, [
				E('h3', {}, '1. DNS 设置'),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '国内 DNS'), E('div', { class: 'cbi-value-field' }, localDns)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '国外 DNS（经代理）'), E('div', { class: 'cbi-value-field' }, proxyDns)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '解析策略'), E('div', { class: 'cbi-value-field' }, strategySel)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, 'Fake-IP 网段 (IPv4)'), E('div', { class: 'cbi-value-field' }, fakeipRange)])
			]),

			E('div', { class: 'cbi-section' }, [
				E('h3', {}, '2. TUN 与接管参数'),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '透明接管路线'), E('div', { class: 'cbi-value-field' }, routeModeSel)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, 'TUN MTU（默认 1500，PPPoE 可调低）'), E('div', { class: 'cbi-value-field' }, mtuInput)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '协议栈'), E('div', { class: 'cbi-value-field' }, stackSel)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '接管路由器本机流量（默认关闭）'), E('div', { class: 'cbi-value-field' }, routerSelfCheck)])
			]),

			E('div', { class: 'cbi-section' }, [
				E('h3', {}, '3. Core 与系统'),
				E('div', { class: 'cbi-value' }, [
					E('label', { class: 'cbi-value-title' }, '当前 Core 版本与编译标签'),
					E('div', { class: 'cbi-value-field' }, coreInfo.installed
						? (coreInfo.version + ' · Tags: ' + (coreInfo.build_tags || []).join(', '))
						: '未检测到 sing-box 可执行文件')
				]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, 'Core 二进制路径'), E('div', { class: 'cbi-value-field' }, coreBinInput)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '更新订阅 / SRS / Core 时代理优先、不通回退直连'), E('div', { class: 'cbi-value-field' }, proxyFirstCheck)])
			]),

			E('div', { class: 'right' }, [
				E('button', {
					class: 'btn cbi-button-apply',
					click: ui.createHandlerFn(this, function() {
						const next = JSON.parse(JSON.stringify(activeCfg));
						next.dns.local_server = localDns.value.trim();
						next.dns.proxy_server = proxyDns.value.trim();
						next.dns.strategy = strategySel.value;
						next.dns.fakeip_range = fakeipRange.value.trim();
						next.transparent_route_mode = routeModeSel.value;
						next.tun.mtu = parseInt(mtuInput.value, 10) || 1500;
						next.tun.stack = stackSel.value;
						next.router_self_proxy = routerSelfCheck.checked;
						next.core.binary_path = coreBinInput.value.trim();
						next.core.proxy_first_fetch = proxyFirstCheck.checked;

						return api.applyConfig(cfgWrap.revision || 1, next)
							.then(function(task) {
								if (task.status === 'awaiting_confirm') {
									api.showConfirmModal(task, () => window.location.reload());
								} else {
									window.location.reload();
								}
							})
							.catch((err) => ui.addNotification(null, E('p', err.message), 'error'));
					})
				}, '保存并应用配置')
			])
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
