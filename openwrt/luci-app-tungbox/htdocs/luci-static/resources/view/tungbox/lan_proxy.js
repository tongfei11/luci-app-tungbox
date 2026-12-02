'use strict';
'require view';
'require ui';
'require view.tungbox.api as api';

return view.extend({
	load: function() {
		return Promise.all([api.status(), api.getConfig()]);
	},

	render: function(results) {
		const st = results[0] || {};
		const cfgWrap = results[1] || {};
		const activeCfg = cfgWrap.active || {};
		const lp = activeCfg.lan_proxy || {};

		const enabledCheck = E('input', { type: 'checkbox', checked: (!!lp.enabled) || null });
		const ifaceInput = E('input', { type: 'text', class: 'cbi-input-text', value: lp.interface || 'br-lan' });
		const listenInput = E('input', { type: 'text', class: 'cbi-input-text', value: lp.listen_addr || '192.168.1.1' });
		const portInput = E('input', { type: 'number', class: 'cbi-input-text', value: lp.port || 7890 });
		const authCheck = E('input', { type: 'checkbox', checked: (!!lp.auth_enabled) || null });
		const userInput = E('input', { type: 'text', class: 'cbi-input-text', value: lp.username || '' });
		const passInput = E('input', { type: 'password', class: 'cbi-input-text', placeholder: '留空则保持原密码' });

		return E('div', { class: 'cbi-map tb-page' }, [
            E('link', { rel: 'stylesheet', href: '/luci-static/resources/tungbox.css?v=0325' }, []),

			E('div', { class: 'cbi-section' }, [
				E('h3', {}, '端口与安全设置'),
				E('p', { class: 'cbi-section-descr' }, (st.lan_proxy_effective ? '运行地址：' + st.lan_proxy_addr + '。' : !st.enabled ? '保存设置后，需在首页开启主开关才会生效。' : '') + '仅监听指定 LAN 地址，拒绝 WAN 入站。'),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '启用局域网代理'), E('div', { class: 'cbi-value-field' }, enabledCheck)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, 'LAN 接口'), E('div', { class: 'cbi-value-field' }, ifaceInput)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '监听 LAN IP'), E('div', { class: 'cbi-value-field' }, listenInput)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '端口'), E('div', { class: 'cbi-value-field' }, portInput)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '启用账密认证'), E('div', { class: 'cbi-value-field' }, authCheck)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '用户名'), E('div', { class: 'cbi-value-field' }, userInput)]),
				E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '密码'), E('div', { class: 'cbi-value-field' }, passInput)]),
				E('div', { class: 'right' }, [
					E('button', {
						class: 'btn cbi-button-apply',
						click: ui.createHandlerFn(this, function() {
							const next = JSON.parse(JSON.stringify(activeCfg));
							next.lan_proxy.enabled = enabledCheck.checked;
							next.lan_proxy.interface = ifaceInput.value.trim();
							next.lan_proxy.listen_addr = listenInput.value.trim();
							next.lan_proxy.port = parseInt(portInput.value, 10) || 7890;
							next.lan_proxy.auth_enabled = authCheck.checked;
							next.lan_proxy.username = userInput.value.trim();
							if (passInput.value) next.lan_proxy.password = passInput.value;
							return api.applyConfig(cfgWrap.revision || 1, next)
								.then(task => {
                                    if (task.status === 'awaiting_confirm') api.showConfirmModal(task, () => window.location.reload());
                                    else if (task.status === 'succeeded') window.location.reload();
                                    else throw new Error(task.message || '保存未成功');
                                })
								.catch((err) => ui.addNotification(null, E('p', err.message), 'error'));
						})
					}, '保存并应用')
				])
			])
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
