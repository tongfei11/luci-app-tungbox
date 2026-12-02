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
			{ label: '出口 IP（IPIP）', url: 'https://myip.ipip.net/json' },
			{ label: '出口 IP（IP.SB）', url: 'https://api.ip.sb/geoip' },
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
            const controller = new AbortController();
            const timeout = window.setTimeout(() => controller.abort(), 10000);
			fetch(item.url, { mode: item.mode || 'cors', cache: 'no-store', signal: controller.signal })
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
				}).finally(() => window.clearTimeout(timeout));
		});
	},

	render: function(results) {
		const self = this;
		const st = results[0] || {};
		const cfgWrap = results[1] || {};
		const activeCfg = cfgWrap.active || {};
		const proxies = (results[2] && results[2].proxies) || {};
		const mainGroup = Object.assign({ all: [], now: '' }, proxies.proxy || {});

		if (st.pending_task && st.pending_task.status === 'awaiting_confirm') {
			api.showConfirmModal(st.pending_task, () => window.location.reload());
		}

        let busy = false;
        const initial = { enabled: !!st.enabled, mode: st.outbound_mode || activeCfg.outbound_mode || 'rule', dns: st.dns_mode || activeCfg.dns_mode || 'fakeip', node: mainGroup.now || '' };
        const note = E('span', { class: 'tb-save-note', role: 'status', 'aria-live': 'polite' }, '所有修改点击保存后生效');
        const enabledCheck = E('input', { id: 'tb-enabled', type: 'checkbox', checked: initial.enabled || null, change: updateDirty }, []);
        const select = (id, value, options) => E('select', { id: id, class: 'cbi-input-select', change: updateDirty }, options.map(o => E('option', { value: o[0], selected: value === o[0] || null }, o[1])));
        const modeSelect = select('tb-mode', initial.mode, [['rule','规则模式 (Rule)'],['global','全局模式 (Global)'],['direct','直连模式 (Direct)']]);
        const dnsModeSelect = select('tb-dns', initial.dns, [['fakeip','Fake-IP'],['redir_host','Redir-Host (真实 IP)']]);
        const nodeSelect = select('tb-node', initial.node, mainGroup.all.length ? mainGroup.all.map(n => [n,n === 'auto' ? '自动选择' : n]) : [['','请先导入订阅']]);
        nodeSelect.disabled = !mainGroup.all.length;
        function dirty() {
            return enabledCheck.checked !== initial.enabled || modeSelect.value !== initial.mode || dnsModeSelect.value !== initial.dns || (mainGroup.all.length && nodeSelect.value !== initial.node);
        }
        function updateDirty() {
            save.disabled = busy || !dirty();
            note.textContent = dirty() ? '有未保存的修改' : '所有修改点击保存后生效';
        }
        function setBusy(value) {
            busy = value;
            [enabledCheck,modeSelect,dnsModeSelect,reset].forEach(el => { el.disabled = value; });
            nodeSelect.disabled = value || !mainGroup.all.length;
            save.disabled = value || !dirty();
        }
        function fail(err) {
            note.textContent = '保存失败：' + err.message + '。请检查运行状态后重试。';
            ui.addNotification(null, E('p', note.textContent), 'error');
            setBusy(false);
        }
        const save = E('button', { type: 'button', class: 'btn cbi-button-apply', disabled: true, click: function() {
            if (busy || !dirty()) return Promise.resolve();
            setBusy(true);
            note.textContent = '正在保存…';
            const next = JSON.parse(JSON.stringify(activeCfg));
            next.enabled = enabledCheck.checked;
            next.outbound_mode = modeSelect.value;
            next.dns_mode = dnsModeSelect.value;
            const nodeChanged = mainGroup.all.length && nodeSelect.value !== initial.node;
            const recordConfig = function() {
                return api.getConfig().then(function(current) {
                    Object.assign(activeCfg, current.active);
                    cfgWrap.revision = current.revision;
                    initial.enabled = next.enabled; initial.mode = next.outbound_mode; initial.dns = next.dns_mode;
                });
            };
            const finish = function() {
                return (nodeChanged ? api.selectNode('proxy', nodeSelect.value) : Promise.resolve()).then(() => {
                    window.removeEventListener('beforeunload', beforeLeave);
                    window.location.reload();
                }).catch(fail);
            };
            const configChanged = next.enabled !== initial.enabled || next.outbound_mode !== initial.mode || next.dns_mode !== initial.dns;
            if (!configChanged) return finish();
            return api.applyConfig(cfgWrap.revision || activeCfg.revision || 1, next).then(function(task) {
                if (task.status === 'awaiting_confirm') {
                    note.textContent = '配置已应用，等待确认网络变更';
                    api.showConfirmModal(task, function(confirmed) {
                        if (confirmed) return recordConfig().then(finish).catch(fail);
                        window.removeEventListener('beforeunload', beforeLeave);
                        window.location.reload();
                    });
                } else if (task.status === 'succeeded') return recordConfig().then(finish);
                else throw new Error(task.message || '配置未成功应用');
            }).catch(fail);
        } }, '保存');
        const reset = E('button', { type: 'button', class: 'btn cbi-button-reset', click: function() {
            enabledCheck.checked = initial.enabled;
            modeSelect.value = initial.mode;
            dnsModeSelect.value = initial.dns;
            nodeSelect.value = initial.node;
            updateDirty();
        } }, '重置');
        function beforeLeave(event) {
            if (!dirty()) return;
            event.preventDefault();
            event.returnValue = '';
        }
        window.addEventListener('beforeunload', beforeLeave);
        const field = (title, control, id, help) => E('div', { class: 'cbi-value' }, [
            E('label', { class: 'cbi-value-title', for: id }, title),
            E('div', { class: 'cbi-value-field' }, [control, help ? E('div', { class: 'cbi-value-description' }, help) : ''])
        ]);
        const statusCard = (title, value, detail) => E('div', { class: 'tb-status-card' }, [E('span', { class: 'tb-status-label' }, title),E('strong', {}, value),E('small', {}, detail)]);

        const probeTable = E('div', { class: 'table tb-probes' }, ['出口 IP（IPIP）','出口 IP（IP.SB）','Google 连通性','GitHub 连通性'].map(label => E('div', { class:'tr' }, [E('div',{class:'td'},label),E('div',{class:'td'},'待检测')])));

        return E('div', { class: 'cbi-map tb-page tb-overview' }, [
            E('link', { rel: 'stylesheet', href: '/luci-static/resources/tungbox.css?v=0324' }, []),
            E('h2', {}, 'TungBox'),
            E('p', { class: 'cbi-section-descr' }, '透明代理、节点选择与分流设置。顶部显示当前状态，下方修改保存后生效。'),
            st.degraded_reason ? E('div', { class: 'alert-message warning' }, '降级告警：' + st.degraded_reason) : '',
            E('div', { class: 'tb-status-grid' }, [
                statusCard('透明代理', st.enabled ? '已启用' : '已停用', '当前生效配置'),
                statusCard('出站模式', {rule:'规则模式',global:'全局模式',direct:'直连模式'}[st.outbound_mode] || '未知', '当前节点：' + (mainGroup.now || '未选择')),
                statusCard('DNS 模式', st.dns_mode === 'fakeip' ? 'Fake-IP' : 'Redir-Host', '修订号：' + (st.active_revision || 1)),
                statusCard('局域网代理', st.lan_proxy_effective ? '已生效' : '未生效', st.lan_proxy_effective ? st.lan_proxy_addr : st.lan_proxy_configured ? '等待主服务开启' : '未启用')
            ]),
            E('div', { class: 'cbi-section' }, [
                E('div', { class: 'tb-section-heading' }, [E('h3', {}, '连通性检测'),E('button', { type:'button',class:'btn cbi-button-action',click:()=>self.runConnectivityCheck(probeTable) }, '开始检测')]),
                E('p', { class:'cbi-section-descr' }, '检测当前浏览器的出口与连接；结果取决于管理终端的设备策略。'),probeTable
            ]),
            E('div', { class: 'cbi-section' }, [
                E('h3', {}, '基本设置'),
                field('主开关',enabledCheck,'tb-enabled','启用透明代理。关闭后局域网代理也将停用。'),
                field('代理节点',nodeSelect,'tb-node'),
                field('出站模式',modeSelect,'tb-mode'),
                field('DNS 解析模式',dnsModeSelect,'tb-dns','修改 DNS 或透明接管配置后，需在倒计时内确认网络正常。'),
                field('当前订阅',E('span',{},st.active_subscription || '未选择'),null),
                E('div', { class:'tb-save-bar' }, [note,reset,save])
            ])
        ]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
