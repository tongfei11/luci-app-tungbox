'use strict';
'require view';
'require ui';
'require view.tungbox.api as api';

return view.extend({
	load: function() {
		return Promise.all([api.listSubscriptions(), api.getConfig()]);
	},

	openImportModal: function() {
		const nameInput = E('input', { type: 'text', class: 'cbi-input-text', placeholder: '订阅名称' });
		const urlInput = E('input', { type: 'text', class: 'cbi-input-text', placeholder: '订阅 URL（优先走代理，不通回退直连）' });
		const textInput = E('textarea', { class: 'cbi-input-textarea', rows: 5, placeholder: '或直接粘贴 sing-box JSON / Base64 / Clash YAML' });
		const previewBox = E('div', { class: 'cbi-section-descr', style: 'margin-top:8px;' }, '');

		ui.showModal('导入新订阅', [
			E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '名称'), E('div', { class: 'cbi-value-field' }, nameInput)]),
			E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '订阅 URL'), E('div', { class: 'cbi-value-field' }, urlInput)]),
			E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '粘贴内容'), E('div', { class: 'cbi-value-field' }, textInput)]),
			previewBox,
			E('div', { class: 'right', style: 'margin-top:12px;' }, [
				E('button', { class: 'btn', click: ui.hideModal }, '取消'),
				' ',
				E('button', {
					class: 'btn cbi-button-neutral',
					click: ui.createHandlerFn(this, function() {
						previewBox.textContent = '正在校验并拉取...';
						return api.previewSubscription(textInput.value, urlInput.value)
							.then(function(p) {
								previewBox.textContent = '校验通过：格式 ' + p.format + '，可用节点 ' + p.node_count + ' 个，跳过 ' + (p.skipped ? p.skipped.length : 0) + ' 项。';
							})
							.catch(function(err) { previewBox.textContent = '校验失败：' + err.message; });
					})
				}, '校验并预览'),
				' ',
				E('button', {
					class: 'btn cbi-button-action',
					click: ui.createHandlerFn(this, function() {
						const srcType = textInput.value.trim() ? 'text' : 'url';
						return api.importSubscription(nameInput.value || '未命名订阅', srcType, textInput.value, urlInput.value)
							.then(function(res) {
								ui.hideModal();
								if (res.auto_selected) {
									ui.addNotification(null, E('p', '已导入并自动设为当前生效订阅，节点列表已就绪。'), 'info');
								}
								window.location.reload();
							})
							.catch(function(err) { previewBox.textContent = '保存失败：' + err.message; });
					})
				}, '保存订阅')
			])
		]);
	},

	openEditModal: function(sub) {
		const nameInput = E('input', { type: 'text', class: 'cbi-input-text', value: sub.name || '' });
		const urlInput = E('input', { type: 'text', class: 'cbi-input-text', placeholder: '留空保持原 URL，或填写新订阅 URL' });

		ui.showModal('编辑订阅：' + sub.name, [
			E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '名称'), E('div', { class: 'cbi-value-field' }, nameInput)]),
			E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '订阅 URL'), E('div', { class: 'cbi-value-field' }, urlInput)]),
			E('div', { class: 'right', style: 'margin-top:12px;' }, [
				E('button', { class: 'btn', click: ui.hideModal }, '取消'),
				' ',
				E('button', {
					class: 'btn cbi-button-apply',
					click: ui.createHandlerFn(this, function() {
						return api.updateSubscription(sub.id, nameInput.value.trim(), urlInput.value.trim())
							.then(function() {
								ui.hideModal();
								window.location.reload();
							})
							.catch(function(err) { ui.addNotification(null, E('p', err.message), 'error'); });
					})
				}, '保存修改')
			])
		]);
	},

	render: function(results) {
		const self = this;
		const subData = results[0] || {};
		const cfgWrap = results[1] || {};
		const activeCfg = cfgWrap.active || {};
		const items = subData.items || [];
		const activeId = subData.active_subscription || '';
		const activeSub = items.find((s) => s.id === activeId);

		const detailBox = E('div', { class: 'cbi-section-descr', style: 'margin-top:8px;' }, '点选列表中的订阅可在此查看详情；点击「切换订阅」提交生效。');

		return E('div', { class: 'cbi-map tb-page' }, [
            E('link', { rel: 'stylesheet', href: '/luci-static/resources/tungbox.css?v=0324' }, []),
			E('div', { style: 'display:flex;justify-content:space-between;align-items:center;' }, [
				E('h2', {}, '订阅管理'),
				E('button', {
					class: 'btn cbi-button-action',
					click: () => self.openImportModal()
				}, '＋ 导入订阅')
			]),
			E('p', {}, '当前生效订阅：' + (activeSub ? activeSub.name + ' (' + activeSub.node_count + ' 节点)' : (activeId || '无'))),

			E('div', { class: 'cbi-section' }, [
				E('h3', {}, '已保存订阅'),
				E('div', { class: 'table' }, [
					E('div', { class: 'tr table-titles' }, [
						E('div', { class: 'th left' }, '名称'),
						E('div', { class: 'th left' }, '节点数'),
						E('div', { class: 'th left' }, '状态'),
						E('div', { class: 'th right' }, '操作')
					])
				].concat(items.length ? items.map(function(sub) {
					const isCurrent = sub.id === activeId;
					return E('div', { class: 'tr' }, [
						E('div', {
							class: 'td left',
							style: 'cursor:pointer;',
							click: function() {
								detailBox.textContent = '详情：' + sub.name + ' (' + sub.id + ') · 节点数 ' + sub.node_count + ' · 来源 ' + (sub.source_url || sub.source_type) + (sub.last_error ? ' · 上次错误: ' + sub.last_error : '');
							}
						}, isCurrent ? E('strong', {}, sub.name + ' [当前生效]') : sub.name),
						E('div', { class: 'td left' }, sub.node_count + ' 个'),
						E('div', { class: 'td left' }, sub.last_error ? ('刷新异常: ' + sub.last_error) : '正常'),
						E('div', { class: 'td right', style: 'white-space:nowrap;' }, [
							E('button', {
								class: 'btn cbi-button-apply',
								disabled: isCurrent,
								click: ui.createHandlerFn(this, function() {
									const next = JSON.parse(JSON.stringify(activeCfg));
									next.active_subscription = sub.id;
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
							}, isCurrent ? '生效中' : '切换订阅'),
							' ',
							E('button', {
								class: 'btn cbi-button-neutral',
								disabled: !sub.source_url,
								click: ui.createHandlerFn(this, function() {
									return api.refreshSubscription(sub.id)
										.then(function(res) {
											ui.addNotification(null, E('p', '订阅已刷新，共 ' + res.node_count + ' 个节点。'), 'info');
											window.location.reload();
										})
										.catch((err) => ui.addNotification(null, E('p', err.message), 'error'));
								})
							}, '刷新'),
							' ',
							E('button', {
								class: 'btn cbi-button-edit',
								click: () => self.openEditModal(sub)
							}, '编辑'),
							' ',
							E('button', {
								class: 'btn cbi-button-remove',
								click: ui.createHandlerFn(this, function() {
									return api.deleteSubscription(sub.id)
										.then(() => window.location.reload())
										.catch((err) => ui.addNotification(null, E('p', err.message), 'error'));
								})
							}, '删除')
						])
					]);
				}) : [E('div', { class: 'tr' }, [E('div', { class: 'td left' }, '暂无订阅，请点击右上角「＋ 导入订阅」')])])),
				detailBox
			])
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
