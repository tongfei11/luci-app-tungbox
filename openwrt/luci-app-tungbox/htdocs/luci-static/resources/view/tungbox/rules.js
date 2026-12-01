'use strict';
'require view';
'require ui';
'require view.tungbox.api as api';

return view.extend({
	load: function() {
		return api.getConfig();
	},

	openRuleModal: function(existing, onSave) {
		const isEdit = !!existing;
		const typeSelect = E('select', { class: 'cbi-input-select' }, [
			E('option', { value: 'domain_suffix', selected: !existing || existing.match_type === 'domain_suffix' }, '域名后缀 (domain_suffix)'),
			E('option', { value: 'domain', selected: existing && existing.match_type === 'domain' }, '完整域名 (domain)'),
			E('option', { value: 'domain_keyword', selected: existing && existing.match_type === 'domain_keyword' }, '域名关键字 (domain_keyword)'),
			E('option', { value: 'ip_cidr', selected: existing && existing.match_type === 'ip_cidr' }, '目标 IP CIDR (ip_cidr)'),
			E('option', { value: 'source_ip_cidr', selected: existing && existing.match_type === 'source_ip_cidr' }, '源设备/网段 CIDR (source_ip_cidr)'),
			E('option', { value: 'rule_set', selected: existing && existing.match_type === 'rule_set' }, '规则集 (rule_set)')
		]);
		const valInput = E('input', {
			type: 'text',
			class: 'cbi-input-text',
			value: existing ? existing.value : '',
			placeholder: '例如 google.com 或 192.168.1.50/32'
		});
		const outSelect = E('select', { class: 'cbi-input-select' }, [
			E('option', { value: 'proxy', selected: !existing || existing.outbound === 'proxy' }, '代理 (proxy)'),
			E('option', { value: 'direct', selected: existing && existing.outbound === 'direct' }, '直连 (direct)')
		]);

		ui.showModal(isEdit ? '编辑规则' : '添加规则', [
			E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '匹配类型'), E('div', { class: 'cbi-value-field' }, typeSelect)]),
			E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '匹配值'), E('div', { class: 'cbi-value-field' }, valInput)]),
			E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '目标出站'), E('div', { class: 'cbi-value-field' }, outSelect)]),
			E('div', { class: 'right', style: 'margin-top:12px;' }, [
				E('button', { class: 'btn', click: ui.hideModal }, '取消'),
				' ',
				E('button', {
					class: 'btn cbi-button-apply',
					click: ui.createHandlerFn(this, function() {
						if (!valInput.value.trim()) {
							ui.addNotification(null, E('p', '匹配值不能为空'), 'error');
							return;
						}
						return onSave({
							id: existing ? existing.id : ('rule-' + Date.now()),
							match_type: typeSelect.value,
							value: valInput.value.trim(),
							outbound: outSelect.value,
							enabled: true
						}).then(() => ui.hideModal());
					})
				}, '保存')
			])
		]);
	},

	render: function(cfgWrap) {
		const self = this;
		const activeCfg = (cfgWrap && cfgWrap.active) || {};
		const rules = activeCfg.custom_rules || [];

		const saveRules = function(nextRules) {
			const next = JSON.parse(JSON.stringify(activeCfg));
			next.custom_rules = nextRules;
			return api.applyConfig(cfgWrap.revision || activeCfg.revision || 1, next)
				.then(() => window.location.reload())
				.catch((err) => ui.addNotification(null, E('p', err.message), 'error'));
		};

		return E('div', { class: 'cbi-map' }, [
			E('div', { style: 'display:flex;justify-content:space-between;align-items:center;' }, [
				E('h2', {}, '规则与规则集'),
				E('button', {
					class: 'btn cbi-button-action',
					click: function() {
						self.openRuleModal(null, function(created) {
							const copy = rules.slice();
							copy.push(created);
							return saveRules(copy);
						});
					}
				}, '＋ 添加规则')
			]),
			E('p', { class: 'cbi-section-descr' }, '路由器无法识别远端终端的进程名与进程路径；从桌面端迁移的 process_name/process_path 规则会被自动跳过，建议改为设备策略或源网段规则。'),

			E('div', { class: 'cbi-section' }, [
				E('h3', {}, '自定义规则'),
				E('div', { class: 'table' }, [
					E('div', { class: 'tr table-titles' }, [
						E('div', { class: 'th left' }, '类型'),
						E('div', { class: 'th left' }, '匹配值'),
						E('div', { class: 'th left' }, '目标出站'),
						E('div', { class: 'th right' }, '操作')
					])
				].concat(rules.length ? rules.map(function(r, idx) {
					const unsupported = r.match_type === 'process_name' || r.match_type === 'process_path';
					return E('div', { class: 'tr' }, [
						E('div', { class: 'td left' }, r.match_type + (unsupported ? ' [路由器不支持，已跳过]' : '')),
						E('div', { class: 'td left' }, r.value),
						E('div', { class: 'td left' }, r.outbound),
						E('div', { class: 'td right', style: 'white-space:nowrap;' }, [
							E('button', {
								class: 'btn cbi-button-edit',
								click: function() {
									self.openRuleModal(r, function(updated) {
										const copy = rules.slice();
										copy[idx] = updated;
										return saveRules(copy);
									});
								}
							}, '编辑'),
							' ',
							E('button', {
								class: 'btn cbi-button-remove',
								click: ui.createHandlerFn(this, function() {
									const copy = rules.slice();
									copy.splice(idx, 1);
									return saveRules(copy);
								})
							}, '删除')
						])
					]);
				}) : [E('div', { class: 'tr' }, [E('div', { class: 'td left' }, '暂无自定义规则，点击右上角「＋ 添加规则」')])]))
			])
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
