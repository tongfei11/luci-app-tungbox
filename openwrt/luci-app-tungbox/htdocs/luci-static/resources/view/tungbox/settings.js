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
        const currentVersion = E('span', {}, coreInfo.installed ? coreInfo.version : '未安装');
        const updateStatus = E('span', { role:'status','aria-live':'polite',class:'tb-muted' }, '更新来源：当前固件的签名软件源');
        const updateLog = E('pre', { class:'tb-update-log',hidden:true }, '');
        let updating = false;
        const updateButton = E('button', { type:'button',class:'btn cbi-button-action',disabled:coreInfo.update_method !== 'apk' || null,click: function() {
            if (updating) return Promise.resolve();
            updating = true;updateButton.disabled = true;updateStatus.textContent = '正在更新 sing-box，请稍候…';
            updateLog.hidden = true;
            return api.updateCore().then(function(result) {
                currentVersion.textContent = result.after || result.before || coreInfo.version;
                updateStatus.textContent = result.updated ? 'sing-box 已更新：' + result.before + ' → ' + result.after : '软件源中的 sing-box 已是最新版本';
                updateLog.textContent = result.output || '';
                updateLog.hidden = !result.output;
            }).catch(function(err) {
                updateStatus.textContent = '更新失败：' + err.message;
                ui.addNotification(null,E('p',updateStatus.textContent),'error');
            }).finally(function() { updating=false;updateButton.disabled=false; });
        } }, '更新 sing-box');
		const sections = [
			{ id: 'dns', title: 'DNS', fields: [field('国内 DNS', local),field('国外 DNS（经代理）',proxy),field('解析策略',strategy),field('Fake-IP 网段（IPv4）',range)], values: () => ({local_server:local.value.trim(),proxy_server:proxy.value.trim(),strategy:strategy.value,fakeip_range:range.value.trim()}) },
			{ id: 'tun', title: 'TUN 与接管', fields: [field('透明接管路线',route),field('MTU（默认 1500）',mtu),field('协议栈',stack),field('接管路由器本机流量',selfProxy)], values: () => ({transparent_route_mode:route.value,mtu:Number(mtu.value),stack:stack.value,router_self_proxy:selfProxy.checked}) },
			{ id: 'core', title: '组件更新', fields: [
                field('TungBox 版本',E('span',{},coreInfo.tungbox_version || '未知版本')),
                field('sing-box 版本',E('div',{class:'tb-inline-controls'},[currentVersion,updateButton])),
                field('更新状态',E('div',{},[updateStatus, coreInfo.update_method !== 'apk' ? E('div',{class:'cbi-value-description'},'当前安装方式不支持通过 APK 更新。') : '',updateLog])),
                field('内核功能',E('span',{class:'tb-build-tags'},(coreInfo.build_tags || []).join(' · ') || '未检测到')),
                field('Core 二进制路径',binary),field('资源下载时代理优先',proxyFirst)
			], values: () => ({binary_path:binary.value.trim(),proxy_first_fetch:proxyFirst.checked}) }
		];
		const tabs = [], panels = [];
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
				save.disabled=true;
				return api.saveSettings(revision,section.id,section.values()).then(function(task) {
					if (task.status === 'awaiting_confirm') {
						api.showConfirmModal(task, () => api.getConfig().then(current=>{revision=current.revision;}));
					} else if (task.status === 'succeeded') { return finishSave(section); }
					else { throw new Error(task.message || '保存未成功，请检查运行状态'); }
				}).catch(err=>ui.addNotification(null,E('p',err.message),'error'))
				.finally(function(){save.disabled=false;});
			}) }, section.id === 'core' ? '保存组件设置' : '保存');
			tabs.push(E('button', { type:'button',role:'tab',id:'tb-tab-'+section.id,'aria-controls':'tb-panel-'+section.id,'aria-selected':String(index===0),tabindex:index===0?0:-1,
				click:()=>switchTab(index),keydown:function(event){
					let next=index;
					if(event.key==='ArrowRight')next=(index+1)%sections.length;
					else if(event.key==='ArrowLeft')next=(index+sections.length-1)%sections.length;
					else if(event.key==='Home')next=0;else if(event.key==='End')next=sections.length-1;else return;
					event.preventDefault();switchTab(next);tabs[next].focus();
				} },section.title));
			panels.push(E('div', { class:'cbi-section',role:'tabpanel',id:'tb-panel-'+section.id,'aria-labelledby':'tb-tab-'+section.id,style:index===0?'':'display:none',hidden:index!==0 ? true : null },[
				...section.fields,E('div',{class:'tb-save-bar'},[save])
			]));
		});
		return E('div',{class: 'cbi-map tb-page tb-settings'},[
            E('link', { rel: 'stylesheet', href: '/luci-static/resources/tungbox.css?v=0325' }, []),
            E('div',{class:'tb-tabs',role:'tablist','aria-label':'配置分类'},tabs),...panels
		]);
	},
	handleSaveApply:null,handleSave:null,handleReset:null
});
