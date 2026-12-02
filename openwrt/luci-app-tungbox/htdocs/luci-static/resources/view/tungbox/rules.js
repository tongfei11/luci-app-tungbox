'use strict';
'require view';
'require ui';
'require view.tungbox.api as api';

return view.extend({
	load: function() {
		return Promise.all([api.getConfig(), api.listRuleSets()]);
	},

    renderRuleSetBrowser: function(info) {
        const items = info.items || [];
        const labels = {};
        const labelText = item => item.tag+' · '+(item.cached?(item.source==='bundled'?'内置缓存':'已下载缓存'):'未下载');
        const select = E('select', {class:'cbi-input-select','aria-label':'规则集'}, items.map(item=>E('option',{value:item.tag},item.tag)));
        const search = E('input',{type:'search',class:'cbi-input-text',placeholder:'搜索域名、IP 或匹配类型','aria-label':'搜索规则'});
        const status = E('p',{'aria-live':'polite'},'');
        const body = E('div',{});
        let offset=0, total=0, request=0, refreshing=false;
        const previous = E('button',{type:'button',class:'btn',click:()=>{offset=Math.max(0,offset-100);load();}},'上一页');
        const next = E('button',{type:'button',class:'btn',click:()=>{offset+=100;load();}},'下一页');
        const refresh = E('button',{type:'button',class:'btn',click:()=>download()},'刷新此规则集');
        const load = function() {
            const version=++request;
            status.textContent='正在读取本地规则内容…';
            return api.previewRuleSet(select.value,search.value.trim(),offset)
                .then(function(result){
                    if(version!==request)return;
                    total=result.total||0;body.textContent='';
                    if(!result.cached){status.textContent='此地址尚无本地缓存，点击「刷新此规则集」下载。';return;}
                    status.textContent='本地缓存 · '+total+' 条匹配项'+(total?' · 显示 '+(offset+1)+'–'+Math.min(offset+100,total):'')+'（每页 100 条）';
                    (result.rows||[]).forEach(row=>body.appendChild(E('div',{style:'display:flex;gap:16px;padding:8px 0;border-bottom:1px solid #ddd;'},[
                        E('code',{style:'flex:0 0 140px;'},row.type),E('span',{style:'min-width:0;overflow-wrap:anywhere;'},row.value)
                    ])));
                    if(!total)body.appendChild(E('p',{},'没有匹配的规则。'));
                }).catch(function(err){if(version===request){body.textContent='';status.textContent=err.message;}})
                .finally(function(){if(version===request){previous.disabled=offset===0;next.disabled=offset+100>=total;}});
        };
        const download = function() {
            if(refreshing)return;
            const tag=select.value;refreshing=true;refresh.disabled=true;
            return api.refreshRuleSet(tag).then(()=>api.listRuleSets()).then(function(data){
                (data.items||[]).forEach(item=>{if(labels[item.tag])labels[item.tag].textContent=labelText(item);});
                if(select.value===tag)return load();
            }).catch(err=>ui.addNotification(null,E('p',err.message),'error'))
                .finally(function(){refreshing=false;refresh.disabled=false;});
        };
        select.addEventListener('change',function(){offset=0;load();});
        const form=E('form',{submit:function(event){event.preventDefault();offset=0;load();}},[
            E('div',{style:'display:flex;gap:8px;flex-wrap:wrap;'},[select,search,E('button',{type:'submit',class:'btn'},'搜索'),refresh])
        ]);
        window.setTimeout(()=>load(),0);
        return E('div',{class:'cbi-section'},[
            E('h3',{},'默认规则集内容'),
            E('p',{},'展示本机 SRS 缓存实际解码的匹配项。地址在「配置 → 规则集」修改；缓存存在不代表代理正在运行。订阅自带规则的完整导入尚未接入。'),
            E('div',{style:'display:flex;gap:8px;flex-wrap:wrap;margin-bottom:12px;'},items.map(item=>{labels[item.tag]=E('span',{style:'padding:8px;border:1px solid #ddd;border-radius:6px;'},labelText(item));return labels[item.tag];})),
            form,status,body,E('div',{style:'display:flex;gap:8px;margin-top:12px;'},[previous,next])
        ]);
    },

	openRuleModal: function(existing, onSave) {
		const isEdit = !!existing;
		const typeSelect = E('select', { class: 'cbi-input-select' }, [
			E('option', { value: 'domain_suffix', selected: (!existing || existing.match_type === 'domain_suffix') || null }, '域名后缀 (domain_suffix)'),
			E('option', { value: 'domain', selected: (existing && existing.match_type === 'domain') || null }, '完整域名 (domain)'),
			E('option', { value: 'domain_keyword', selected: (existing && existing.match_type === 'domain_keyword') || null }, '域名关键字 (domain_keyword)'),
			E('option', { value: 'ip_cidr', selected: (existing && existing.match_type === 'ip_cidr') || null }, '目标 IP CIDR (ip_cidr)'),
			E('option', { value: 'source_ip_cidr', selected: (existing && existing.match_type === 'source_ip_cidr') || null }, '源设备/网段 CIDR (source_ip_cidr)'),
			E('option', { value: 'rule_set', selected: (existing && existing.match_type === 'rule_set') || null }, '规则集 (rule_set)')
		]);
		const valInput = E('input', {
			type: 'text',
			class: 'cbi-input-text',
			value: existing ? existing.value : '',
			placeholder: '例如 google.com 或 192.168.1.50/32'
		});
		const outSelect = E('select', { class: 'cbi-input-select' }, [
			E('option', { value: 'proxy', selected: (!existing || existing.outbound === 'proxy') || null }, '代理 (proxy)'),
			E('option', { value: 'direct', selected: (existing && existing.outbound === 'direct') || null }, '直连 (direct)')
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

	render: function(results) {
        const cfgWrap = results[0];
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

		return E('div', { class: 'cbi-map tb-page' }, [
            E('link', { rel: 'stylesheet', href: '/luci-static/resources/tungbox.css?v=0324' }, []),
			E('div', { style: 'display:flex;justify-content:space-between;align-items:center;' }, [
				E('h2', {}, '规则'),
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

			self.renderRuleSetBrowser(results[1] || {}),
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
