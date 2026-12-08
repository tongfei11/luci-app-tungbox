'use strict';
'require baseclass';
'require view.tungbox.api as api';

const SITE_TARGETS = [
    { id:'baidu', name:'百度搜索', url:'https://www.baidu.com/favicon.ico' },
    { id:'netease', name:'网易云音乐', url:'https://s1.music.126.net/style/favicon.ico' },
    { id:'github', name:'GitHub', url:'https://github.com/favicon.ico' },
    { id:'youtube', name:'YouTube', url:'https://www.youtube.com/favicon.ico' }
];
let previousDispose;

function scope() {
    const cleanups = new Set();
    return { cancelled:false, cleanups:cleanups, cancel:function() {
        this.cancelled=true; [...cleanups].forEach(fn=>fn()); cleanups.clear();
    } };
}
function wait(ms, run) {
    return new Promise(resolve=>{
        const cancel=()=>{window.clearTimeout(timer);run.cleanups.delete(cancel);resolve(false);};
        const timer=window.setTimeout(()=>{run.cleanups.delete(cancel);resolve(true);},ms);
        run.cleanups.add(cancel);
        if(run.cancelled)cancel();
    });
}
function request(url, format, run) {
    const controller=new AbortController();
    const cancel=()=>controller.abort();
    const timer=window.setTimeout(cancel,7000);
    run.cleanups.add(cancel);
    return fetch(url,{cache:'no-store',signal:controller.signal,credentials:'omit'})
        .then(response=>{if(!response.ok)throw new Error('HTTP '+response.status);return format==='json'?response.json():response.text();})
        .finally(()=>{window.clearTimeout(timer);run.cleanups.delete(cancel);});
}
function probeBrowser(target, run) {
    return new Promise(resolve=>{
        const image=new Image(), started=performance.now();
        let finished=false;
        const finish=value=>{if(finished)return;finished=true;window.clearTimeout(timer);run.cleanups.delete(cancel);image.onload=image.onerror=null;resolve(value);};
        const cancel=()=>{finish(null);image.src='';};
        const timer=window.setTimeout(()=>finish({ok:false,error:'连接超时'}),6000);
        image.onload=()=>finish({ok:true,latency_ms:Math.max(1,Math.round(performance.now()-started))});
        image.onerror=()=>finish({ok:false,error:'连接失败'});
        run.cleanups.add(cancel);
        image.referrerPolicy='no-referrer';
        image.src=target.url+'?tungbox='+Date.now()+'-'+Math.random().toString(36).slice(2);
        if(run.cancelled)cancel();
    });
}
// Isolate the provider's JSONP script from LuCI's authenticated page and globals.
function pconline(run) {
    return new Promise((resolve,reject)=>{
        const frame=document.createElement('iframe');
        frame.hidden=true;frame.setAttribute('sandbox','allow-scripts');
        frame.setAttribute('aria-hidden','true');frame.referrerPolicy='no-referrer';
        const nonce=Date.now()+'-'+Math.random().toString(36).slice(2);
        let finished=false;
        const finish=(error,data)=>{if(finished)return;finished=true;window.clearTimeout(timer);window.removeEventListener('message',receive);run.cleanups.delete(cancel);frame.remove();error?reject(error):resolve(data);};
        const cancel=()=>finish(new Error('检测已取消'));
        const receive=event=>{
            if(event.source!==frame.contentWindow || !event.data || event.data.nonce!==nonce || event.data.type!=='tungbox-pconline')return;
            if(!event.data.data || typeof event.data.data.ip!=='string')return finish(new Error('服务响应无效'));
            finish(null,event.data.data);
        };
        const timer=window.setTimeout(()=>finish(new Error('检测超时')),7000);
        window.addEventListener('message',receive);run.cleanups.add(cancel);
        const url='https://whois.pconline.com.cn/ipJson.jsp?z='+encodeURIComponent(nonce);
        frame.srcdoc='<!doctype html><meta charset="utf-8"><script>window.IPCallBack=function(d){parent.postMessage({type:"tungbox-pconline",nonce:'+JSON.stringify(nonce)+',data:{ip:d.ip,pro:d.pro,city:d.city,addr:d.addr}},"*")};<\/script><script charset="gbk" src="'+url+'"><\/script>';
        document.body.appendChild(frame);
        if(run.cancelled)cancel();
    });
}
function svgIcon(name) {
    const node=document.createElementNS('http://www.w3.org/2000/svg','svg');
    node.setAttribute('viewBox','0 0 24 24');node.setAttribute('aria-hidden','true');
    const paths={
        eye:'M2 12s3-7 10-7 10 7 10 7-3 7-10 7S2 12 2 12Z M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0',
        router:'M4 15h16v5H4z M8 15V4 M16 15V4 M7 18h.1 M11 18h.1',
        globe:'M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20 M2 12h20 M12 2c-6 6-6 14 0 20 M12 2c6 6 6 14 0 20',
        refresh:'M20 7V2 M20 7h-5 M20 7a9 9 0 1 0 1 9',
        baidu:'M8 15c-3 2-3 6 0 6 2 0 2-1 4-1s2 1 4 1c3 0 3-4 0-6-2-2-6-2-8 0 M6 10h.1 M10 6h.1 M15 6h.1 M19 10h.1',
        netease:'M12 3a9 9 0 1 0 9 9 M15 3v9a4 4 0 1 1-4-4h4 M15 3l4-1',
        github:'M8 21v-3c-4 1-4-2-5-2 M16 21v-4c0-1-.4-2-1-2 4-.5 6-2 6-6 0-2-1-3-2-4l-.2-3-4 2c-2-.5-4-.5-6 0L5 2v3C4 6 3 7 3 9c0 4 2 5.5 6 6-.6.5-1 1-1 2',
        youtube:'M3 5h18v14H3z M10 9l5 3-5 3z'
    };
    const path=document.createElementNS('http://www.w3.org/2000/svg','path');path.setAttribute('d',paths[name] || paths.globe);
    path.setAttribute('fill','none');path.setAttribute('stroke','currentColor');path.setAttribute('stroke-width',name==='baidu'?'3':'1.8');path.setAttribute('stroke-linecap','round');path.setAttribute('stroke-linejoin','round');node.appendChild(path);return node;
}
function sparkline(samples) {
    const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
    svg.setAttribute('viewBox','0 0 80 28');svg.setAttribute('class','tb-check-sparkline');svg.setAttribute('aria-label','最近 '+samples.length+' 次成功检测延迟');
    if(!samples.length)return svg;
    const low=Math.min(...samples),high=Math.max(...samples),span=Math.max(high-low,20);
    const points=samples.map((value,index)=>[samples.length===1?40:4+index*72/(samples.length-1),24-(value-low)*20/span]);
    const path=document.createElementNS('http://www.w3.org/2000/svg',samples.length===1?'circle':'polyline');
    if(samples.length===1){path.setAttribute('cx',points[0][0]);path.setAttribute('cy',points[0][1]);path.setAttribute('r','2');path.setAttribute('fill','currentColor');}
    else{path.setAttribute('points',points.map(p=>p.join(',')).join(' '));path.setAttribute('fill','none');path.setAttribute('stroke','currentColor');path.setAttribute('stroke-width','2.5');path.setAttribute('stroke-linecap','round');path.setAttribute('stroke-linejoin','round');}
    svg.appendChild(path);return svg;
}
function locationLabel(data) {
    return [data.country,data.region || data.pro,data.city,data.isp || data.organization].filter((value,index,all)=>typeof value==='string' && value.trim() && all.indexOf(value)===index).join(' ');
}
function validIP(value) { return typeof value==='string' && /^[0-9a-fA-F:.]{3,64}$/.test(value) && /[.:]/.test(value); }

return baseclass.extend({
    render:function() {
        if(previousDispose)previousDispose();
        let hidden=false,mode='router',ipRun,siteRun,disposed=false,started=false,ipTimer,siteTimer;
        try {
            hidden=window.localStorage.getItem('tungbox.connectivity.hide_ip')==='true';
            mode=window.localStorage.getItem('tungbox.connectivity.mode')==='browser'?'browser':'router';
        } catch(error) {}
        const remember=(key,value)=>{try{window.localStorage.setItem('tungbox.connectivity.'+key,value);}catch(error){}};
        let activeJobs=0;
        const queue=[];
        function drain() {
            while(activeJobs<2 && queue.length) {
                const job=queue.shift();
                if(job.run.cancelled){job.resolve(null);continue;}
                activeJobs++;
                Promise.resolve().then(job.work).then(job.resolve,job.reject).finally(()=>{activeJobs--;drain();});
            }
        }
        function enqueue(run,work) { return new Promise((resolve,reject)=>{queue.push({run:run,work:work,resolve:resolve,reject:reject});drain();}); }
        function clearPolling(){window.clearTimeout(ipTimer);window.clearTimeout(siteTimer);}
        function scheduleIP(){ipTimer=window.setTimeout(()=>{if(disposed || document.hidden)return;refreshIPs();scheduleIP();},50000+Math.round(Math.random()*30000));}
        function scheduleSites(){siteTimer=window.setTimeout(()=>{if(disposed || document.hidden)return;checkSites();scheduleSites();},20000+Math.round(Math.random()*30000));}
        const ipValues={},ipCards={},siteCards={},samples={},ipSequence={};
        const context=E('span',{class:'tb-network-context'},'检测来源：'+(mode==='router'?'路由器':'当前浏览器')+' · 网络可达不代表站点功能可用');
        const renderIP=id=>{
            const state=ipValues[id] || {},card=ipCards[id];
            card.value.textContent=state.ip ? hidden ? '•••.•••.•••.•••' : state.ip : state.error || '检测中…';
            card.value.className='tb-ip-value'+(state.error?' is-error':'');
            card.geo.textContent=state.geo || (state.ip ? '仅提供 IP 地址' : state.error ? '可单独点击卡片重试' : '正在查询出口与位置');
        };
        const paintSite=(target,result)=>{
            const card=siteCards[target.id];
            const success=result && result.ok && Number.isFinite(result.latency_ms);
            if(success){samples[target.id].push(Math.max(1,Math.round(result.latency_ms)));samples[target.id]=samples[target.id].slice(-10);}
            const delay=success?samples[target.id][samples[target.id].length-1]:null;
            card.metric.textContent=success?delay:result && result.error || '待检测';
            card.metric.title=success ? mode==='router' ? '网络建连耗时 · HTTP '+(result.http_status || '未知')+'（仅表示网络可达）' : '浏览器资源加载耗时' : result && result.error || '待检测';
            card.unit.textContent=success?'ms':'';
            card.card.className='tb-check-card'+(success?(delay<=500?' is-fast':delay<=1000?' is-medium':' is-slow'):' is-unavailable');
            card.dot.setAttribute('aria-label',success?'连接成功':'连接失败');
            card.chart.textContent='';card.chart.appendChild(sparkline(samples[target.id]));
        };
        const queryIP=(id,run)=>{
            const version=ipSequence[id]=(ipSequence[id] || 0)+1;
            ipValues[id]={};renderIP(id);
            const stamp='z='+Date.now()+'-'+Math.random().toString(36).slice(2);
            let promise;
            if(mode==='router')promise=enqueue(run,()=>api.getProbeIP(id==='pconline'?'pcol':id)).then(data=>{
                if(!data)return {};
                if(data.ok===false)throw new Error(data.error || '查询失败');
                if(data.raw_base64){
                    const bytes=Uint8Array.from(atob(data.raw_base64),char=>char.charCodeAt(0));
                    const raw=new TextDecoder(data.encoding || 'gbk').decode(bytes).trim();
                    const doc=JSON.parse(raw.match(/\{[\s\S]*\}/)?.[0] || raw);
                    return {ip:doc.ip,geo:[doc.pro,doc.city,doc.addr && doc.addr.trim().split(/\s+/).pop()].filter(Boolean).join(' ')};
                }
                return data;
            });
            else if(id==='pconline')promise=pconline(run).then(data=>({ip:data.ip,geo:[data.pro,data.city,data.addr && data.addr.trim().split(/\s+/).pop()].filter(Boolean).join(' ')}));
            else if(id==='ipip')promise=request('https://myip.ipip.net?'+stamp,'text',run).then(text=>{
                const ip=text.match(/当前 IP[：:]\s*([0-9a-fA-F:.]+)/),geo=text.match(/来自于[：:]\s*(.+)/);
                if(!ip)throw new Error('服务响应无效');return {ip:ip[1],geo:geo?geo[1].trim():''};
            });
            else if(id==='ipsb')promise=request('https://api.ip.sb/geoip?'+stamp,'json',run).then(data=>({ip:data.ip,geo:locationLabel(data)}));
            else promise=request('https://api.ipify.org/?format=json&'+stamp,'json',run).then(data=>({ip:data.ip,geo:''}));
            return promise.then(data=>{
                if(run.cancelled || disposed || ipSequence[id]!==version)return;
                if(!validIP(data.ip))throw new Error('服务响应无效');
                ipValues[id]=data;
                if(ipValues.ipsb && ipValues.ipify && ipValues.ipsb.ip===ipValues.ipify.ip){ipValues.ipify.geo=ipValues.ipsb.geo;renderIP('ipify');}
                renderIP(id);
            }).catch(error=>{
                if(run.cancelled || disposed || ipSequence[id]!==version)return;
                const message=error && typeof error.message==='string' && error.message.includes('核心代理未运行')
                    ? '核心代理未运行'
                    : error && error.name==='AbortError' ? '检测超时' : '查询失败';
                ipValues[id]={error:message};renderIP(id);
            });
        };
        const checkSites=()=>{
            if(siteRun)siteRun.cancel();siteRun=scope();const run=siteRun;
            SITE_TARGETS.forEach(async target=>{
                const card=siteCards[target.id];card.metric.textContent='检测中…';card.unit.textContent='';
                for(let index=0;index<3 && !run.cancelled && !disposed;index++){
                    let result;
                    try{result=mode==='router'?await enqueue(run,()=>api.checkSite(target.id)):await probeBrowser(target,run);}
                    catch(error){result={ok:false,error:'检测失败'};}
                    if(run.cancelled || disposed)return;
                    paintSite(target,result);
                    if(index<2 && !await wait(800,run))return;
                }
            });
        };
        const refreshIPs=()=>{
            if(ipRun)ipRun.cancel();ipRun=scope();
            Object.keys(ipCards).forEach(id=>queryIP(id,ipRun));
        };
        const refresh=()=>{
            started=true;clearPolling();
            refreshIPs();checkSites();
            if(!document.hidden){scheduleIP();scheduleSites();}
        };
        const ipGrid=E('div',{class:'tb-network-grid'},['pconline','ipip','ipsb','ipify'].map((id,index)=>{
            const value=E('strong',{class:'tb-ip-value','aria-live':'polite'},'待检测'),geo=E('span',{class:'tb-ip-location'},'');
            const card=E('button',{type:'button',class:'tb-ip-card','aria-label':'重新查询 '+['PConline','IPIP.NET','IP.SB','IPIFY'][index],click:()=>{
                if(!ipRun || ipRun.cancelled)ipRun=scope();queryIP(id,ipRun);
            }},[E('span',{class:'tb-card-label'},['PConline','IPIP.NET','IP.SB','IPIFY'][index]),value,geo]);
            ipCards[id]={value:value,geo:geo};return card;
        }));
        const siteGrid=E('div',{class:'tb-network-grid'},SITE_TARGETS.map(target=>{
            samples[target.id]=[];
            const metric=E('strong',{class:'tb-check-delay'},'待检测'),unit=E('span',{class:'tb-check-unit'},''),dot=E('span',{class:'tb-check-dot','aria-label':'待检测'},[]),chart=E('div',{class:'tb-check-chart'},[]);
            const card=E('div',{class:'tb-check-card is-unavailable'},[
                E('span',{class:'tb-card-label tb-site-'+target.id},[svgIcon(target.id),E('span',{},target.name)]),
                E('div',{class:'tb-check-metric','aria-live':'polite'},[metric,unit,dot]),chart
            ]);
            siteCards[target.id]={card:card,metric:metric,unit:unit,dot:dot,chart:chart};return card;
        }));
        const privacy=E('button',{type:'button',class:'tb-network-tool','aria-label':hidden?'显示 IP 地址':'隐藏 IP 地址','aria-pressed':String(hidden),title:hidden?'显示 IP 地址':'隐藏 IP 地址',click:()=>{
            hidden=!hidden;remember('hide_ip',String(hidden));privacy.setAttribute('aria-pressed',String(hidden));privacy.setAttribute('aria-label',hidden?'显示 IP 地址':'隐藏 IP 地址');privacy.title=hidden?'显示 IP 地址':'隐藏 IP 地址';Object.keys(ipCards).forEach(renderIP);
        }},[svgIcon('eye')]);
        let modeButton;
        const switchMode=()=>{
            mode=mode==='router'?'browser':'router';remember('mode',mode);
            modeButton.setAttribute('aria-pressed',String(mode==='router'));
            modeButton.setAttribute('aria-label',mode==='router'?'切换为浏览器检测':'切换为路由器检测');
            modeButton.title='当前：'+(mode==='router'?'路由器':'浏览器')+'检测，点击切换';
            modeButton.textContent='';modeButton.appendChild(svgIcon(mode==='router'?'router':'globe'));
            SITE_TARGETS.forEach(target=>{samples[target.id]=[];siteCards[target.id].chart.textContent='';});
            context.textContent='检测来源：'+(mode==='router'?'路由器':'当前浏览器')+' · 网络可达不代表站点功能可用';
            refresh();
        };
        modeButton=E('button',{type:'button',class:'tb-network-tool','aria-label':mode==='router'?'切换为浏览器检测':'切换为路由器检测','aria-pressed':String(mode==='router'),title:'当前：'+(mode==='router'?'路由器':'浏览器')+'检测，点击切换'},[svgIcon(mode==='router'?'router':'globe')]);
        modeButton.addEventListener('click',switchMode);
        const root=E('div',{class:'tb-network-widget'},[
            E('link',{rel:'stylesheet',href:'/luci-static/resources/tungbox-connectivity.css?v=0330'},[]),
            E('div',{class:'tb-network-columns'},[
                E('section',{class:'tb-network-panel'},[E('div',{class:'tb-network-heading'},[E('h3',{class:'tb-network-title'},'IP 地址')]),ipGrid]),
                E('section',{class:'tb-network-panel'},[E('div',{class:'tb-network-heading'},[
                    E('h3',{class:'tb-network-title'},'访问检查'),
                    E('div',{class:'tb-network-tools',role:'group','aria-label':'检测工具'},[privacy,modeButton,E('button',{type:'button',class:'tb-network-tool','aria-label':'刷新所有检测',title:'刷新所有检测',click:refresh},[svgIcon('refresh')])])
                ]),siteGrid])
            ]),
            E('div',{class:'tb-network-footer'},[context,E('span',{},['布局参考 ',E('a',{href:'https://ip.skk.moe',target:'_blank',rel:'noopener noreferrer'},'ip.skk.moe')])])
        ]);
        let observer,visibilityObserver;
        const dispose=()=>{if(disposed)return;disposed=true;clearPolling();document.removeEventListener('visibilitychange',visibilityChange);if(ipRun)ipRun.cancel();if(siteRun)siteRun.cancel();if(observer)observer.disconnect();if(visibilityObserver)visibilityObserver.disconnect();window.removeEventListener('pagehide',dispose);};
        const visibilityChange=()=>{
            if(!started || disposed)return;
            if(document.hidden){clearPolling();if(ipRun)ipRun.cancel();if(siteRun)siteRun.cancel();}
            else if(root.isConnected)refresh();
        };
        document.addEventListener('visibilitychange',visibilityChange);
        previousDispose=dispose;
        const start=()=>{if(started || disposed)return;started=true;refresh();};
        if(typeof IntersectionObserver!=='undefined'){
            visibilityObserver=new IntersectionObserver(entries=>{if(entries.some(entry=>entry.isIntersecting)){visibilityObserver.disconnect();start();}},{rootMargin:'80px'});
            visibilityObserver.observe(root);
        }else window.setTimeout(()=>{if(root.isConnected)start();},0);
        if(typeof MutationObserver!=='undefined'){
            observer=new MutationObserver(()=>{if(started && !root.isConnected)dispose();});observer.observe(document.body,{childList:true,subtree:true});
        }
        window.addEventListener('pagehide',dispose);
        return root;
    }
});
