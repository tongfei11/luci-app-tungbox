'use strict';
'require view';
'require ui';
'require view.tungbox.api as api';

const MAC_RE = /^[0-9a-fA-F]{2}([:-][0-9a-fA-F]{2}){5}$/;
const normalizeMac = mac => String(mac || '').replace(/-/g, ':').toLowerCase();

return view.extend({
    load: function() { return Promise.all([api.getConfig(), api.hostHints()]); },

    policyLabel: function(policy) {
        return { rule:'按规则分流',force_proxy:'强制代理',bypass:'不走代理',block:'屏蔽外网' }[policy] || policy;
    },

    openDeviceModal: function(device, onSave) {
        const name = E('input', { type:'text',class:'cbi-input-text',value:device.name || '',placeholder:'设备备注', 'aria-label':'设备备注' }, []);
        const policy = E('select', { class:'cbi-input-select','aria-label':'设备策略' }, [
            ['rule','按规则分流'],['force_proxy','强制代理'],['bypass','不走代理'],['block','屏蔽外网']
        ].map(option => E('option', { value:option[0],selected:device.policy===option[0] || null },option[1])));
        const status = E('p', { role:'status',class:'cbi-value-description' }, '');
        const field = (title, control) => E('div', { class:'cbi-value' }, [E('label',{class:'cbi-value-title'},title),E('div',{class:'cbi-value-field'},control)]);
        const save = E('button', { type:'button',class:'btn cbi-button-apply',click:function() {
            if (save.disabled) return Promise.resolve();
            if (policy.value==='force_proxy' && !device.ipv4 && !device.ipv6) {
                status.textContent='设备尚未获取 IP 地址，请连接到路由器网络后刷新设备列表。';
                return Promise.resolve();
            }
            save.disabled=true;
            return onSave({mac:device.mac,name:name.value.trim() || device.name || '',ipv4:device.ipv4 || null,ipv6:device.ipv6 || null,policy:policy.value,outbound_group:device.outbound_group || null})
                .then(done=>{if(done!==false)ui.hideModal();})
                .catch(err=>{status.textContent='保存失败：'+err.message;})
                .finally(()=>{save.disabled=false;});
        } },'保存');
        ui.showModal('设置设备策略', [
            E('div', { class:'tb-device-identity' }, [
                E('strong',{},device.name || '未命名设备'),
                E('p',{},(device.ipv4 || device.ipv6 || '尚无 IP 地址')+' · '+device.mac),
                !device.discovered ? E('p',{class:'cbi-value-description'},'当前未发现此设备，保留其已保存的策略。') : ''
            ]),
            field('设备备注',name),field('设备策略',policy),status,
            E('div',{class:'right'},[E('button',{type:'button',class:'btn',click:ui.hideModal},'取消'),' ',save])
        ]);
    },

    render: function(results) {
        const self=this,wrap=results[0] || {},cfg=wrap.active || {},hints=results[1] || {};
        const configured={};
        (cfg.devices || []).forEach(function(device) {
            const mac=normalizeMac(device.mac);
            if(MAC_RE.test(mac))configured[mac]=Object.assign({},device,{mac:mac});
        });
        const byMac={};
        Object.keys(configured).forEach(mac=>{byMac[mac]=Object.assign({},configured[mac],{name:normalizeMac(configured[mac].name)===mac ? '' : configured[mac].name,configured:true,discovered:false});});
        Object.keys(hints).forEach(function(raw) {
            const mac=normalizeMac(raw),hint=hints[raw] || {};
            if(!MAC_RE.test(mac))return;
            const saved=configured[mac];
            byMac[mac]=Object.assign({mac:mac,name:hint.name || '',policy:cfg.default_device_policy || 'rule',outbound_group:null},saved || {},{
                discovered:true,configured:!!saved,name:(saved && normalizeMac(saved.name)!==mac && saved.name) || hint.name || '',
                ipv4:(hint.ipaddrs && hint.ipaddrs[0]) || (saved && saved.ipv4) || null,
                ipv6:(hint.ip6addrs && hint.ip6addrs[0]) || (saved && saved.ipv6) || null
            });
        });
        const devices=Object.values(byMac).sort((a,b)=>Number(b.discovered)-Number(a.discovered) || (a.name || a.mac).localeCompare(b.name || b.mac));
        const savedDevices=()=>Object.values(configured);
        const defaultPolicy=E('select',{class:'cbi-input-select','aria-label':'默认接管策略'},[
            E('option',{value:'rule',selected:cfg.default_device_policy!=='bypass' || null},'默认按当前模式走代理（可单独排除设备）'),
            E('option',{value:'bypass',selected:cfg.default_device_policy==='bypass' || null},'默认不走代理（仅接管指定设备）')
        ]);
        const apply=function(nextDevices,nextDefault) {
            const next=JSON.parse(JSON.stringify(cfg));
            next.devices=nextDevices;
            if(nextDefault!==undefined)next.default_device_policy=nextDefault;
            return api.applyConfig(wrap.revision || cfg.revision || 1,next).then(function(task) {
                if(task.status==='awaiting_confirm'){api.showConfirmModal(task,()=>window.location.reload());return false;}
                if(task.status!=='succeeded')throw new Error(task.message || '设备策略未保存');
                window.location.reload();return true;
            });
        };
        const notify=err=>ui.addNotification(null,E('p',err.message),'error');
        const rows=devices.map(device=>E('div',{class:'tr'},[
            E('div',{class:'td left'},[E('span',{},device.name || '未命名设备'),E('small',{style:'display:block;opacity:.7;'},device.mac)]),
            E('div',{class:'td left'},[device.ipv4,device.ipv6].filter(Boolean).join(' / ') || '尚无 IP 地址'),
            E('div',{class:'td left'},device.discovered ? '已发现' : '未发现（已保存策略）'),
            E('div',{class:'td left'},self.policyLabel(device.policy)+(device.configured ? '' : '（默认）')),
            E('div',{class:'td right'},[
                E('button',{type:'button',class:'btn cbi-button-edit',click:()=>self.openDeviceModal(device,updated=>apply(savedDevices().filter(d=>d.mac!==updated.mac).concat([updated])))},device.configured ? '编辑策略' : '设置策略'),
                device.configured ? E('button',{type:'button',class:'btn cbi-button-reset',style:'margin-left:6px;',click:ui.createHandlerFn(self,()=>apply(savedDevices().filter(d=>d.mac!==device.mac)).catch(notify))},'恢复默认') : ''
            ])
        ]));
        return E('div',{class:'cbi-map tb-page tb-devices'},[
            E('link',{rel:'stylesheet',href:'/luci-static/resources/tungbox.css?v=0325'},[]),
            E('div',{class:'cbi-section'},[
                E('h3',{},'默认接管策略'),
                E('div',{class:'cbi-value'},[E('label',{class:'cbi-value-title'},'未单独设置的设备'),E('div',{class:'cbi-value-field'},[
                    defaultPolicy,' ',E('button',{type:'button',class:'btn cbi-button-apply',click:ui.createHandlerFn(self,()=>apply(savedDevices(),defaultPolicy.value).catch(notify))},'保存默认策略')
                ])])
            ]),
            E('div',{class:'cbi-section'},[
                E('div',{class:'tb-section-heading'},[E('h3',{},'设备列表'),E('button',{type:'button',class:'btn cbi-button-action',click:()=>window.location.reload()},'刷新设备')]),
                E('div',{class:'table'},[
                    E('div',{class:'tr table-titles'},['设备','IP 地址','发现状态','当前策略','操作'].map(title=>E('div',{class:'th left'},title)))
                ].concat(rows.length ? rows : [E('div',{class:'tr'},[E('div',{class:'td left'},'暂未发现设备，请先将设备连接到路由器网络，再点击「刷新设备」。')])]))
            ])
        ]);
    },
    handleSaveApply:null,handleSave:null,handleReset:null
});
