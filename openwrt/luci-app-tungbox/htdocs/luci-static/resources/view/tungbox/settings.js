'use strict';
'require view';
'require ui';
'require view.tungbox.api as api';

return view.extend({
	load: function() { return Promise.all([api.getConfig(), api.coreInfo()]); },
	render: function(results) {
		const wrap = results[0] || {};
		const cfg = wrap.active || {};
		let revision = wrap.revision || 1;
		let saving = false;
		const coreInfo = results[1] || {};
		const dns = cfg.dns || {}, tun = cfg.tun || {}, core = cfg.core || {};
		const input = (value, type) => E('input', { type: type || 'text', class: 'cbi-input-text', value: value });
		const check = value => E('input', { type: 'checkbox', checked: value || null });
		const select = (value, options) => E('select', { class: 'cbi-input-select' }, options.map(o => E('option', { value: o[0], selected: value === o[0] || null }, o[1])));
		const field = (name, control) => E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, name), E('div', { class: 'cbi-value-field' }, control)]);
		const local = input(dns.local_server || '223.5.5.5');
		const proxy = input(dns.proxy_server || 'https://1.1.1.1/dns-query');
		const strategy = select(dns.strategy || 'prefer_ipv4', [['prefer_ipv4','IPv4 优先'],['prefer_ipv6','IPv6 优先'],['ipv4_only','仅 IPv4'],['ipv6_only','仅 IPv6']]);
		const range = input(dns.fakeip_range || '198.18.0.0/15');
		const route = select(cfg.transparent_route_mode || 'nftables', [['nftables','插件自管 nftables'],['auto_redirect','sing-box auto_redirect']]);
		const mtu = input(tun.mtu || 1500, 'number');
		const stack = select(tun.stack || 'mixed', [['mixed','Mixed'],['system','System'],['gvisor','gVisor']]);
		const selfProxy = check(!!cfg.router_self_proxy);
		const binary = input(core.binary_path || '/usr/bin/sing-box');
		const proxyFirst = check(core.proxy_first_fetch !== false);
		const tags = ['geosite-private','geosite-cn','geoip-cn','geosite-geolocation-!cn'];
		const urls = {}, defaults = {};
		tags.forEach(function(tag) {
			defaults[tag] = 'https://raw.githubusercontent.com/SagerNet/' + (tag === 'geoip-cn' ? 'sing-geoip' : 'sing-geosite') + '/rule-set/' + tag + '.srs';
			urls[tag] = input((cfg.rule_set_urls || {})[tag] || defaults[tag]);
		});
		const sections = [
			{ id: 'dns', title: 'DNS', fields: [field('国内 DNS', local),field('国外 DNS（经代理）',proxy),field('解析策略',strategy),field('Fake-IP 网段（IPv4）',range)], values: () => ({local_server:local.value.trim(),proxy_server:proxy.value.trim(),strategy:strategy.value,fakeip_range:range.value.trim()}) },
			{ id: 'tun', title: 'TUN 与接管', fields: [field('透明接管路线',route),field('MTU（默认 1500）',mtu),field('协议栈',stack),field('接管路由器本机流量',selfProxy)], values: () => ({transparent_route_mode:route.value,mtu:Number(mtu.value),stack:stack.value,router_self_proxy:selfProxy.checked}) },
			{ id: 'rulesets', title: '规则集', fields: [
				E('p', {}, '四个默认规则集用于私网、国内域名、国内 IP 直连与非中国域名代理。可修改下载地址；启用代理时会下载并校验，失败保留原配置。'),
				...tags.map(tag => field(tag, urls[tag])),
				E('button', { type:'button',class:'btn',click: () => tags.forEach(tag => {urls[tag].value = defaults[tag];}) }, '恢复默认地址'),
				E('p', {}, '恢复默认地址后需保存。已下载内容和逐项刷新在「规则」页查看。')
			], values: () => Object.fromEntries(tags.map(tag => [tag,urls[tag].value.trim()])) },
			{ id: 'core', title: 'Core 与系统', fields: [
				field('当前 Core', E('span', {}, coreInfo.installed ? coreInfo.version + ' · ' + (coreInfo.build_tags || []).join(', ') : '未检测到 sing-box')),
				field('Core 二进制路径',binary),field('更新资源时代理优先，失败回退直连',proxyFirst)
			], values: () => ({binary_path:binary.value.trim(),proxy_first_fetch:proxyFirst.checked}) }
		];
		const tabs = [], panels = [], saveButtons = [];
		const switchTab = function(index) {
			tabs.forEach(function(button,i) { button.setAttribute('aria-selected',String(i===index)); button.tabIndex=i===index?0:-1; });
			panels.forEach(function(panel,i) { panel.hidden=i!==index; panel.style.display=i===index?'':'none'; });
		};
		const finishSave = function(section) {
			return api.getConfig().then(function(current) {
				revision = current.revision;
				ui.addNotification(null,E('p',section.title + '配置已保存。'),'info');
			});
		};
		sections.forEach(function(section,index) {
			const save = E('button', { type:'button',class:'btn cbi-button-apply',click: ui.createHandlerFn(this,function() {
				if (saving) return;
				saving=true; saveButtons.forEach(b=>{b.disabled=true;});
				return api.saveSettings(revision,section.id,section.values()).then(function(task) {
					if (task.status === 'awaiting_confirm') {
						api.showConfirmModal(task, () => api.getConfig().then(current=>{revision=current.revision;}));
					} else if (task.status === 'succeeded') { return finishSave(section); }
					else { throw new Error(task.message || '保存未成功，请检查运行状态'); }
				}).catch(err=>ui.addNotification(null,E('p',err.message),'error'))
				.finally(function(){saving=false;saveButtons.forEach(b=>{b.disabled=false;});});
			}) }, '保存' + section.title + '配置');
			saveButtons.push(save);
			tabs.push(E('button', { type:'button',role:'tab',id:'tb-tab-'+section.id,'aria-controls':'tb-panel-'+section.id,'aria-selected':String(index===0),tabindex:index===0?0:-1,
				click:()=>switchTab(index),keydown:function(event){
					let next=index;
					if(event.key==='ArrowRight')next=(index+1)%sections.length;
					else if(event.key==='ArrowLeft')next=(index+sections.length-1)%sections.length;
					else if(event.key==='Home')next=0;else if(event.key==='End')next=sections.length-1;else return;
					event.preventDefault();switchTab(next);tabs[next].focus();
				} },section.title));
			panels.push(E('div', { class:'cbi-section',role:'tabpanel',id:'tb-panel-'+section.id,'aria-labelledby':'tb-tab-'+section.id,style:index===0?'':'display:none',hidden:index!==0 ? true : null },[
				E('h3',{},section.title),...section.fields,E('div',{class:'right',style:'margin-top:16px;'},[save])
			]));
		});
		return E('div',{class:'cbi-map tb-settings'},[
			E('style',{},'.tb-settings [role=tablist]{display:flex;gap:4px;flex-wrap:wrap;border-bottom:1px solid #ccc;margin-bottom:20px}.tb-settings [role=tab]{padding:10px 16px;background:none;border:0;border-bottom:2px solid transparent;cursor:pointer;color:inherit}.tb-settings [role=tab][aria-selected=true]{border-bottom-color:#3265a8;color:#3265a8;font-weight:600}.tb-settings [role=tab]:focus-visible{outline:2px solid #3265a8}.tb-settings [hidden]{display:none!important}.tb-settings input[type=text]{max-width:100%}'),
			E('h2',{},'配置'),E('div',{role:'tablist','aria-label':'配置分类'},tabs),...panels
		]);
	},
	handleSaveApply:null,handleSave:null,handleReset:null
});
