'use strict';
'require view';
'require ui';
'require view.tungbox.api as api';

const MAC_RE = /^[0-9a-fA-F]{2}([:-][0-9a-fA-F]{2}){5}$/;

return view.extend({
	load: function() {
		return Promise.all([api.getConfig(), api.hostHints()]);
	},

	policyLabel: function(p) {
		return {
			rule: '按规则分流',
			force_proxy: '强制代理',
			bypass: '不走代理',
			block: '屏蔽外网'
		}[p] || p;
	},

	openDeviceModal: function(existing, onSave) {
		const isEdit = !!existing;
		const macInput = E('input', {
			type: 'text',
			class: 'cbi-input-text',
			value: existing ? existing.mac : '',
			disabled: isEdit || null,
			placeholder: 'aa:bb:cc:dd:ee:ff'
		});
		const nameInput = E('input', {
			type: 'text',
			class: 'cbi-input-text',
			value: existing ? (existing.name || '') : '',
			placeholder: '设备备注名'
		});
		const ipInput = E('input', {
			type: 'text',
			class: 'cbi-input-text',
			value: existing ? (existing.ipv4 || '') : '',
			placeholder: '可选 IPv4（强制代理用，自动发现会填充）'
		});
		const policySel = E('select', { class: 'cbi-input-select' }, [
			E('option', { value: 'rule', selected: (existing && existing.policy === 'rule') || null }, '按规则分流'),
			E('option', { value: 'force_proxy', selected: (existing && existing.policy === 'force_proxy') || null }, '强制代理'),
			E('option', { value: 'bypass', selected: (!existing || existing.policy === 'bypass') || null }, '不走代理'),
			E('option', { value: 'block', selected: (existing && existing.policy === 'block') || null }, '屏蔽外网')
		]);

		ui.showModal(isEdit ? '编辑设备策略' : '添加设备', [
			E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, 'MAC 地址'), E('div', { class: 'cbi-value-field' }, macInput)]),
			E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '备注名'), E('div', { class: 'cbi-value-field' }, nameInput)]),
			E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, 'IPv4 地址'), E('div', { class: 'cbi-value-field' }, ipInput)]),
			E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '设备策略'), E('div', { class: 'cbi-value-field' }, policySel)]),
			E('div', { class: 'right', style: 'margin-top:12px;' }, [
				E('button', { class: 'btn', click: ui.hideModal }, '取消'),
				' ',
				E('button', {
					class: 'btn cbi-button-apply',
					click: ui.createHandlerFn(this, function() {
						const mac = macInput.value.trim().replace(/-/g, ':').toLowerCase();
						if (!MAC_RE.test(mac)) {
							ui.addNotification(null, E('p', 'MAC 地址格式不正确，应为 aa:bb:cc:dd:ee:ff'), 'error');
							return;
						}
						return onSave({
							mac: mac,
							name: nameInput.value.trim() || mac,
							ipv4: ipInput.value.trim() || null,
							ipv6: existing ? existing.ipv6 : null,
							policy: policySel.value,
							outbound_group: existing ? existing.outbound_group : null
						}).then(() => ui.hideModal());
					})
				}, '保存')
			])
		]);
	},

	render: function(results) {
		const self = this;
		const cfgWrap = results[0] || {};
		const activeCfg = cfgWrap.active || {};
		const hints = results[1] || {};

		const byMac = {};
		(activeCfg.devices || []).forEach(function(d) {
			if (d && d.mac && MAC_RE.test(d.mac)) {
				byMac[d.mac.toLowerCase()] = Object.assign({}, d, { mac: d.mac.toLowerCase() });
			}
		});
		Object.keys(hints).forEach(function(macRaw) {
			const mac = macRaw.replace(/-/g, ':').toLowerCase();
			if (!MAC_RE.test(mac)) return;
			const info = hints[macRaw] || {};
			if (!byMac[mac]) {
				byMac[mac] = {
					mac: mac,
					name: info.name || mac,
					ipv4: (info.ipaddrs && info.ipaddrs[0]) || null,
					ipv6: (info.ip6addrs && info.ip6addrs[0]) || null,
					policy: activeCfg.default_device_policy || 'bypass',
					outbound_group: null
				};
			} else {
				if (!byMac[mac].name && info.name) byMac[mac].name = info.name;
				if (info.ipaddrs && info.ipaddrs[0]) byMac[mac].ipv4 = info.ipaddrs[0];
				if (info.ip6addrs && info.ip6addrs[0]) byMac[mac].ipv6 = info.ip6addrs[0];
			}
		});

		const deviceList = Object.keys(byMac).sort().map((m) => byMac[m]);
		const defaultPolicySelect = E('select', { class: 'cbi-input-select' }, [
			E('option', { value: 'bypass', selected: (activeCfg.default_device_policy === 'bypass') || null }, '默认不走代理（白名单：仅接管指定设备）'),
			E('option', { value: 'rule', selected: (activeCfg.default_device_policy === 'rule') || null }, '默认按规则分流（全网接管，可单独排除设备）')
		]);

		const applyDevices = function(nextDevices, nextDefaultPolicy) {
			const next = JSON.parse(JSON.stringify(activeCfg));
			next.default_device_policy = nextDefaultPolicy || defaultPolicySelect.value;
			next.devices = nextDevices.filter((d) => d && MAC_RE.test(d.mac));
			return api.applyConfig(cfgWrap.revision || activeCfg.revision || 1, next)
				.then(function(task) {
					if (task.status === 'awaiting_confirm') {
						api.showConfirmModal(task, () => window.location.reload());
					} else {
						window.location.reload();
					}
				})
				.catch((err) => ui.addNotification(null, E('p', err.message), 'error'));
		};

		const rows = deviceList.map(function(dev) {
			return E('div', { class: 'tr' }, [
				E('div', { class: 'td left' }, dev.name || dev.mac),
				E('div', { class: 'td left' }, dev.mac),
				E('div', { class: 'td left' }, [dev.ipv4 || '-', dev.ipv6 ? ' / ' + dev.ipv6 : ''].join('')),
				E('div', { class: 'td left' }, self.policyLabel(dev.policy)),
				E('div', { class: 'td right', style: 'white-space:nowrap;' }, [
					E('button', {
						class: 'btn cbi-button-edit',
						click: function() {
							self.openDeviceModal(dev, function(updated) {
								const list = deviceList.map((d) => d.mac === updated.mac ? updated : d);
								return applyDevices(list);
							});
						}
					}, '编辑'),
					' ',
					E('button', {
						class: 'btn cbi-button-remove',
						click: ui.createHandlerFn(this, function() {
							const list = deviceList.filter((d) => d.mac !== dev.mac);
							return applyDevices(list);
						})
					}, '删除')
				])
			]);
		});

		return E('div', { class: 'cbi-map tb-page' }, [
            E('link', { rel: 'stylesheet', href: '/luci-static/resources/tungbox.css?v=0324' }, []),
			E('div', { style: 'display:flex;justify-content:space-between;align-items:center;' }, [
				E('h2', {}, '设备管理'),
				E('button', {
					class: 'btn cbi-button-action',
					click: function() {
						self.openDeviceModal(null, function(created) {
							const list = deviceList.filter((d) => d.mac !== created.mac);
							list.push(created);
							return applyDevices(list);
						});
					}
				}, '＋ 添加设备')
			]),
			E('p', { class: 'cbi-section-descr' }, '按 MAC 识别局域网设备并分别控制策略：按规则分流、强制代理、不走代理（不吃 Fake-IP）或屏蔽外网。提示：手机/电脑开启「随机 MAC」会导致策略失效。'),

			E('div', { class: 'cbi-section' }, [
				E('h3', {}, '默认接管策略'),
				E('div', { class: 'cbi-value' }, [
					E('label', { class: 'cbi-value-title' }, '未单独配置设备的默认策略'),
					E('div', { class: 'cbi-value-field' }, [
						defaultPolicySelect,
						' ',
						E('button', {
							class: 'btn cbi-button-apply',
							click: ui.createHandlerFn(this, () => applyDevices(deviceList, defaultPolicySelect.value))
						}, '保存默认策略')
					])
				])
			]),

			E('div', { class: 'cbi-section' }, [
				E('h3', {}, '已发现与已配置设备'),
				E('div', { class: 'table' }, [
					E('div', { class: 'tr table-titles' }, [
						E('div', { class: 'th left' }, '设备名'),
						E('div', { class: 'th left' }, 'MAC'),
						E('div', { class: 'th left' }, 'IPv4 / IPv6'),
						E('div', { class: 'th left' }, '策略'),
						E('div', { class: 'th right' }, '操作')
					])
				].concat(rows.length ? rows : [E('div', { class: 'tr' }, [E('div', { class: 'td left' }, '暂未发现设备，可点击右上角「＋ 添加设备」')])]))
			])
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
