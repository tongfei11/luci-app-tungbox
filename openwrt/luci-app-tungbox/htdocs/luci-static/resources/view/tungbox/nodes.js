'use strict';
'require view';
'require ui';
'require view.tungbox.api as api';

return view.extend({
	load: function() {
		return Promise.all([api.status(), api.listProxies().catch(() => ({ proxies: {} }))]);
	},

	formatDelay: function(ms) {
		if (ms === null || ms === undefined) {
			return E('span', { style: 'color:#d9534f;' }, '超时');
		}
		const color = ms < 150 ? '#28a745' : (ms < 400 ? '#f0ad4e' : '#d9534f');
		return E('span', { style: 'color:' + color + ';font-weight:bold;' }, ms + ' ms');
	},

	runDelayTest: function(delayCells, singleNode, statusBanner) {
		const self = this;
		const targets = singleNode ? [singleNode] : Object.keys(delayCells);
		targets.forEach(function(name) {
			if (delayCells[name]) {
				delayCells[name].innerHTML = '';
				delayCells[name].textContent = '测速中...';
			}
		});
		if (statusBanner && !singleNode) {
			statusBanner.textContent = '正在测速中...';
		}
		return api.testNodes(singleNode || '')
			.then(function(res) {
				const delays = (res && res.delays) || {};
				Object.keys(delays).forEach(function(name) {
					if (delayCells[name]) {
						delayCells[name].innerHTML = '';
						delayCells[name].appendChild(self.formatDelay(delays[name]));
					}
				});
				if (statusBanner && !singleNode) {
					statusBanner.textContent = '测速完成（方式：' + (res.mode === 'clash_api' ? 'Core 实时测速' : '离线 TCP 握手测速') + '）';
				}
			})
			.catch(function(err) {
				if (statusBanner) statusBanner.textContent = '测速失败：' + err.message;
			});
	},

	render: function(results) {
		const self = this;
		const st = results[0] || {};
		const proxyResp = results[1] || {};
		const proxies = proxyResp.proxies || {};
		const groups = Object.keys(proxies).filter(function(k) {
			const p = proxies[k];
			return p && Array.isArray(p.all) && p.all.length > 0;
		});

		const delayCells = {};
		const statusBanner = E('span', { style: 'margin-left:12px;color:#666;' }, '');

		const sections = groups.map(function(groupName) {
			const g = proxies[groupName];
			return E('div', { class: 'cbi-section' }, [
				E('h3', {}, groupName + ' (当前: ' + (g.now || '-') + ')'),
				E('div', { class: 'table' }, [
					E('div', { class: 'tr table-titles' }, [
						E('div', { class: 'th left' }, '节点名称'),
						E('div', { class: 'th left' }, '协议'),
						E('div', { class: 'th left' }, '延迟'),
						E('div', { class: 'th right' }, '操作')
					])
				].concat(g.all.map(function(nodeName) {
					const isActive = g.now === nodeName;
					const meta = proxies[nodeName] || {};
					const isRealNode = nodeName !== 'auto' && nodeName !== 'direct';
					const delayEl = E('div', { class: 'td left' }, isRealNode ? '待测速' : '-');
					if (isRealNode && !delayCells[nodeName]) {
						delayCells[nodeName] = delayEl;
					}
					return E('div', { class: 'tr' }, [
						E('div', { class: 'td left' }, isActive ? E('strong', {}, nodeName + ' [当前]') : nodeName),
						E('div', { class: 'td left' }, meta.type || '-'),
						delayEl,
						E('div', { class: 'td right', style: 'white-space:nowrap;' }, [
							isRealNode ? E('button', {
								class: 'btn cbi-button-neutral',
								click: () => self.runDelayTest(delayCells, nodeName, statusBanner)
							}, '测速') : '',
							isRealNode ? ' ' : '',
							E('button', {
								class: 'btn ' + (isActive ? 'cbi-button-neutral' : 'cbi-button-action'),
								disabled: isActive,
								click: ui.createHandlerFn(this, function() {
									return api.selectNode(groupName, nodeName)
										.then(() => window.location.reload())
										.catch((err) => ui.addNotification(null, E('p', err.message), 'error'));
								})
							}, isActive ? '已选中' : '切换')
						])
					]);
				})))
			]);
		});

		// Auto-run delay test when entering the Nodes page if nodes exist
		if (Object.keys(delayCells).length > 0) {
			window.setTimeout(function() {
				self.runDelayTest(delayCells, '', statusBanner);
			}, 200);
		}

		return E('div', { class: 'cbi-map' }, [
			E('div', { style: 'display:flex;justify-content:space-between;align-items:center;' }, [
				E('div', {}, [E('h2', { style: 'display:inline;' }, '节点与策略组'), statusBanner]),
				Object.keys(delayCells).length > 0 ? E('button', {
					class: 'btn cbi-button-action',
					click: () => self.runDelayTest(delayCells, '', statusBanner)
				}, '全部测速') : ''
			]),
			!st.enabled
				? E('div', { class: 'alert-message info' }, '透明代理当前未开启：你仍可查看节点、预选节点并进行离线 TCP 延迟测速。')
				: ''
		].concat(sections.length ? sections : [E('p', {}, '暂无可用代理分组，请先在「订阅」页导入订阅。')]));
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
