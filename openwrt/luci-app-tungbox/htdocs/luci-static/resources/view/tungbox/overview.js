'use strict';
'require view';
'require ui';
'require view.tungbox.api as api';

return view.extend({
	load: function() {
		return Promise.all([
			api.status(),
			api.getConfig(),
			api.listProxies().catch(() => ({ proxies: {} }))
		]);
	},

	runConnectivityCheck: function(container) {
		container.innerHTML = '';
		const targets = [
			{ label: '国内直连 IP', url: 'https://myip.ipip.net/json' },
			{ label: '国外代理 IP', url: 'https://api.ip.sb/geoip' },
			{ label: 'Google 连通性', url: 'https://www.gstatic.com/generate_204', mode: 'no-cors' },
			{ label: 'GitHub 连通性', url: 'https://github.com/favicon.ico', mode: 'no-cors' }
		];

		targets.forEach(function(item) {
			const valEl = E('span', {}, '检测中...');
			container.appendChild(E('div', { class: 'tr' }, [
				E('div', { class: 'td left' }, item.label),
				E('div', { class: 'td left' }, valEl)
			]));

			const started = performance.now();
			fetch(item.url, { mode: item.mode || 'cors', cache: 'no-store' })
				.then(function(resp) {
					const ms = Math.round(performance.now() - started);
					if (item.mode === 'no-cors') {
						valEl.textContent = '可达 (' + ms + ' ms)';
						return;
					}
					return resp.json().then(function(data) {
						const ip = (data && (data.ip || (data.data && data.data.ip))) || '未知';
						const loc = (data && (data.country || (data.data && data.data.location && data.data.location.join(' ')))) || '';
						valEl.textContent = ip + (loc ? ' (' + loc + ')' : '') + ' · ' + ms + ' ms';
					});
				})
				.catch(function() {
					valEl.textContent = '不可达 / 超时';
				});
		});
	},

	render: function(results) {
		const self = this;
		const st = results[0] || {};
		const cfgWrap = results[1] || {};
		const activeCfg = cfgWrap.active || {};
		const proxies = (results[2] && results[2].proxies) || {};
		const mainGroup = proxies.proxy || { all: [], now: '-' };

		if (st.pending_task && st.pending_task.status === 'awaiting_confirm') {
			api.showConfirmModal(st.pending_task, () => window.location.reload());
		}

		const applyPatch = function(mutator, confirmNote) {
			const next = JSON.parse(JSON.stringify(activeCfg));
			mutator(next);
			if (confirmNote) {
				ui.addNotification(null, E('p', confirmNote), 'info');
			}
			return api.applyConfig(cfgWrap.revision || activeCfg.revision || 1, next)
				.then(function(task) {
					if (task.status === 'awaiting_confirm') {
						api.showConfirmModal(task, () => window.location.reload());
					} else {
						window.location.reload();
					}
				})
				.catch(function(err) {
					ui.addNotification(null, E('p', err.message), 'error');
				});
		};

		const modeSelect = E('select', {
			class: 'cbi-input-select',
			change: function(ev) {
				api.setMode(ev.target.value)
					.then(() => ui.addNotification(null, E('p', '出站模式已切换为 ' + ev.target.value), 'info'))
					.catch((err) => ui.addNotification(null, E('p', err.message), 'error'));
			}
		}, [
			E('option', { value: 'rule', selected: st.outbound_mode === 'rule' || null }, '规则模式 (Rule)'),
			E('option', { value: 'global', selected: st.outbound_mode === 'global' || null }, '全局模式 (Global)'),
			E('option', { value: 'direct', selected: st.outbound_mode === 'direct' || null }, '直连模式 (Direct)')
		]);

		const dnsModeSelect = E('select', {
			class: 'cbi-input-select',
			change: function(ev) {
				const targetMode = ev.target.value;
				applyPatch(
					(c) => { c.dns_mode = targetMode; },
					'切换 DNS 模式将重启 sing-box Core 并进入限时确认。'
				);
			}
		}, [
			E('option', { value: 'fakeip', selected: st.dns_mode === 'fakeip' || null }, 'Fake-IP'),
			E('option', { value: 'redir_host', selected: st.dns_mode === 'redir_host' || null }, 'Redir-Host (真实 IP)')
		]);

		const nodeSelect = E('select', {
			class: 'cbi-input-select',
			disabled: !(mainGroup.all && mainGroup.all.length) || null,
			change: function(ev) {
				api.selectNode('proxy', ev.target.value)
					.then(() => ui.addNotification(null, E('p', '主策略组节点已切换为 ' + ev.target.value), 'info'))
					.catch((err) => ui.addNotification(null, E('p', err.message), 'error'));
			}
		}, (mainGroup.all && mainGroup.all.length)
			? mainGroup.all.map(function(name) {
				return E('option', { value: name, selected: mainGroup.now === name || null }, name);
			})
			: [E('option', { value: '' }, '请先导入订阅')]);

		const probeTable = E('div', { class: 'table' }, [
			E('div', { class: 'tr' }, [
				E('div', { class: 'td left' }, '点击下方「开始检测」在当前浏览器侧探测国内外出口 IP 与分流连通性。')
			])
		]);

		return E('div', { class: 'cbi-map' }, [
			E('h2', {}, 'TungBox 概览'),
			st.degraded_reason ? E('div', { class: 'alert-message warning' }, '降级告警：' + st.degraded_reason) : '',

			E('div', { class: 'cbi-section' }, [
				E('h3', {}, '主开关与高频控制'),
				E('div', { class: 'table' }, [
					E('div', { class: 'tr' }, [
						E('div', { class: 'td left' }, '透明代理主服务'),
						E('div', { class: 'td left' }, [
							E('strong', {}, st.enabled ? '运行中' : '已停用'),
							' ',
							E('button', {
								class: 'btn ' + (st.enabled ? 'cbi-button-reset' : 'cbi-button-apply'),
								click: ui.createHandlerFn(this, function() {
									return applyPatch(
										(c) => { c.enabled = !st.enabled; },
										st.enabled ? '关闭透明代理将撤销接管并停止 Core（局域网代理同步停用）。' : '开启透明代理将应用规则并进入限时确认。'
									);
								})
							}, st.enabled ? '关闭透明代理' : '开启透明代理')
						])
					]),
					E('div', { class: 'tr' }, [
						E('div', { class: 'td left' }, '出站模式'),
						E('div', { class: 'td left' }, modeSelect)
					]),
					E('div', { class: 'tr' }, [
						E('div', { class: 'td left' }, 'DNS 解析模式'),
						E('div', { class: 'td left' }, dnsModeSelect)
					]),
					E('div', { class: 'tr' }, [
						E('div', { class: 'td left' }, '主策略组快速选节点'),
						E('div', { class: 'td left' }, nodeSelect)
					]),
					E('div', { class: 'tr' }, [
						E('div', { class: 'td left' }, '当前生效订阅 / 修订号'),
						E('div', { class: 'td left' }, (st.active_subscription || '未选择') + ' · Rev ' + (st.active_revision || 1))
					]),
					E('div', { class: 'tr' }, [
						E('div', { class: 'td left' }, '局域网代理状态'),
						E('div', { class: 'td left' }, st.lan_proxy_effective
							? '已生效 (' + st.lan_proxy_addr + ')'
							: (st.lan_proxy_configured ? '已配置，等待开启透明代理后生效' : '未启用（可在「局域网代理」菜单配置）'))
					])
				])
			]),

			E('div', { class: 'cbi-section' }, [
				E('h3', {}, '外网 IP 与分流连通性检查 (ip.skk.moe 风格)'),
				E('p', { class: 'cbi-section-descr' }, '在当前浏览器侧按需检测国内外出口 IP 与延迟。若当前管理终端在「设备管理」中被设为「不走代理」，此处仅反映未接管状态。'),
				probeTable,
				E('div', { class: 'right' }, [
					E('button', {
						class: 'btn cbi-button-action',
						click: function() { self.runConnectivityCheck(probeTable); }
					}, '开始检测')
				])
			])
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
