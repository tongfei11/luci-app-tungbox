const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const source=fs.readFileSync(path.join(__dirname,'../luci-app-tungbox/htdocs/luci-static/resources/view/tungbox/connectivity.js'),'utf8');
class Node {
 constructor(tag,attrs={},children=[]){this.tag=tag;this.attrs={...attrs};this.className=attrs.class||'';this.children=[];this.listeners={};this.isConnected=true;this.append(...(Array.isArray(children)?children:[children]));}
 append(...nodes){for(const n of nodes){if(n!=null){this.children.push(n);if(typeof n==='object')n.parentNode=this;}}}
 appendChild(n){this.append(n);return n;}
 setAttribute(k,v){this.attrs[k]=String(v);if(k==='class')this.className=String(v);}
 addEventListener(k,v){this.listeners[k]=v;}
 removeEventListener(k){delete this.listeners[k];}
 remove(){if(this.parentNode)this.parentNode.children=this.parentNode.children.filter(n=>n!==this);this.isConnected=false;}
 get textContent(){return this.children.map(n=>typeof n==='object'?n.textContent:String(n)).join('');}
 set textContent(value){this.children=[String(value)];}
}
function walk(n){return typeof n==='object'?[n,...n.children.flatMap(walk)]:[];}
function setup(overrides={}){
 let start,concurrent=0,maxConcurrent=0,fetches=0,clock=10;
 const calls=[],timers=new Map(),listeners={};let id=0;
 const win={setTimeout:(fn,ms)=>{timers.set(++id,{fn,ms});return id;},clearTimeout:key=>timers.delete(key),addEventListener:(k,fn)=>{listeners[k]=fn;},removeEventListener:k=>delete listeners[k]};
 const document={hidden:false,body:new Node('body'),createElementNS:(_,tag)=>new Node(tag),createElement:tag=>new Node(tag),addEventListener:(k,fn)=>{listeners[k]=fn;},removeEventListener:k=>delete listeners[k]};
 const api={getProbeIP:async provider=>{calls.push(['ip',provider]);return {ip:'203.0.113.4',geo:'测试位置'};},checkSite:async target=>{calls.push(['site',target]);return{ok:true,latency_ms:150,http_status:403};},...overrides};
 for(const name of ['getProbeIP','checkSite']){const fn=api[name];api[name]=async(...args)=>{concurrent++;maxConcurrent=Math.max(concurrent,maxConcurrent);try{return await fn(...args);}finally{concurrent--;}};}
 class IO {constructor(fn){start=fn;}observe(){}disconnect(){}}
 class MO {observe(){}disconnect(){}}
 class Image {set src(value){this.url=value;if(value)queueMicrotask(()=>{clock+=20;if(this.onload)this.onload();});}}
 const fetch=async url=>{fetches++;return {ok:true,json:async()=>({ip:'198.51.100.10',country:'测试国家',isp:'测试网络'}),text:async()=> '当前 IP：198.51.100.10 来自于：测试位置'};};
 const page=new Function('baseclass','api','E','document','window','IntersectionObserver','MutationObserver','Image','fetch','performance','AbortController','TextDecoder','atob',source)({extend:o=>o},api,(...args)=>new Node(...args),document,win,IO,MO,Image,fetch,{now:()=>clock},AbortController,TextDecoder,atob);
 const root=page.render();document.body.appendChild(root);
 return {root,tree:()=>walk(root),start:()=>start([{isIntersecting:true}]),calls,timers,listeners,document,get fetches(){return fetches;},get maxConcurrent(){return maxConcurrent;},async flush(){for(let i=0;i<30;i++)await Promise.resolve();},async sample(){const t=[...timers].filter(([,t])=>t.ms===800);for(const [key,value] of t){timers.delete(key);value.fn();}for(let i=0;i<30;i++)await Promise.resolve();}};
}
function button(s,label){return s.tree().find(n=>n.attrs['aria-label']===label);}
function click(n){return n.attrs.click?n.attrs.click():n.listeners.click();}
function cards(s,kind){return s.tree().filter(n=>n.className.split(' ').includes(kind));}
test('reference layout has four IP cards, four access cards and three real toolbar actions',()=>{
 const s=setup();assert.equal(cards(s,'tb-ip-card').length,4);assert.equal(cards(s,'tb-check-card').length,4);assert.equal(cards(s,'tb-network-tool').length,3);assert.ok(s.root.textContent.includes('IP 地址'));assert.ok(s.root.textContent.includes('访问检查'));assert.equal(s.calls.length,0,'do not send requests before visible');
});
test('default router mode queues at most two jobs, renders actual samples and HTTP reachability',async()=>{
 const s=setup();s.start();await s.flush();assert.equal(s.maxConcurrent,2);assert.equal(s.fetches,0);assert.equal(s.calls.filter(c=>c[0]==='ip').length,4);assert.equal(s.calls.filter(c=>c[0]==='site').length,4);
 assert.ok(cards(s,'tb-check-card').every(n=>n.textContent.includes('150ms')));
 const metric=s.tree().find(n=>n.className==='tb-check-delay');assert.match(metric.title,/HTTP 403/);
 await s.sample();await s.sample();assert.equal(s.calls.filter(c=>c[0]==='site').length,12);
 assert.ok(s.tree().some(n=>n.tag==='svg'&&n.attrs['aria-label']==='最近 3 次成功检测延迟'));
});
test('privacy toggles real IP text without leaking into titles or aria labels',async()=>{
 const s=setup();s.start();await s.flush();assert.ok(s.root.textContent.includes('203.0.113.4'));click(button(s,'隐藏 IP 地址'));assert.ok(!s.root.textContent.includes('203.0.113.4'));assert.ok(s.tree().every(n=>!JSON.stringify(n.attrs).includes('203.0.113.4')));click(button(s,'显示 IP 地址'));assert.ok(s.root.textContent.includes('203.0.113.4'));
});
test('source switch uses browser requests and images instead of router APIs',async()=>{
 const s=setup();s.start();await s.flush();const before=s.calls.length;click(button(s,'切换为浏览器检测'));await s.flush();assert.equal(s.calls.length,before);assert.equal(s.fetches,3);assert.ok(s.root.textContent.includes('检测来源：当前浏览器'));assert.ok(s.tree().some(n=>n.className==='tb-check-delay'&&n.textContent==='20'));
 const frame=s.document.body.children.find(n=>n.tag==='iframe');assert.ok(frame);assert.equal(frame.attrs.sandbox,'allow-scripts');assert.ok(!frame.attrs.sandbox.includes('allow-same-origin'));
});
test('one provider failure is isolated and cancelled old results cannot overwrite refresh',async()=>{
 let resolveOld;let count=0;
 const s=setup({getProbeIP:async provider=>{if(provider==='pcol')throw new Error('unavailable');if(provider==='ipip'&&++count===1)return new Promise(resolve=>resolveOld=resolve);return {ip:'203.0.113.9',geo:'新结果'};}});s.start();await s.flush();assert.ok(cards(s,'tb-ip-card')[0].textContent.includes('查询失败'));click(button(s,'刷新所有检测'));resolveOld({ip:'192.0.2.1',geo:'旧结果'});await s.flush();assert.ok(!s.root.textContent.includes('192.0.2.1'));assert.ok(s.root.textContent.includes('203.0.113.9'));
});
test('hidden document pauses polling and pagehide clears pending work',async()=>{
 const s=setup();s.start();await s.flush();assert.ok([...s.timers.values()].some(t=>t.ms>=50000));s.document.hidden=true;s.listeners.visibilitychange();assert.equal(s.timers.size,0);s.document.hidden=false;s.listeners.visibilitychange();await s.flush();assert.ok(s.timers.size);s.listeners.pagehide();assert.equal(s.timers.size,0);
});

test('router PCOnline decodes GBK payload without inserting executable scripts',async()=>{
 const raw=Buffer.from(JSON.stringify({ip:'203.0.113.7',pro:'Province',city:'City',addr:'Province City ISP'})).toString('base64');
 const s=setup({getProbeIP:async provider=>provider==='pcol'?{raw_base64:raw,encoding:'gbk'}:{ip:'203.0.113.9',geo:'Other'}});s.start();await s.flush();assert.ok(cards(s,'tb-ip-card')[0].textContent.includes('203.0.113.7'));assert.ok(cards(s,'tb-ip-card')[0].textContent.includes('Province City ISP'));assert.ok(!s.document.body.children.some(n=>n.tag==='iframe'));
});
test('manual refresh works in a background document while periodic checks stay paused',async()=>{
 const s=setup();s.document.hidden=true;click(button(s,'刷新所有检测'));await s.flush();assert.equal(s.calls.filter(c=>c[0]==='ip').length,4);assert.ok(![...s.timers.values()].some(t=>t.ms>=20000));
});
test('stopped core proxy surfaces explicit core-not-running status on IP and site cards',async()=>{
 const s=setup({
  getProbeIP:async()=>({ok:false,via:'proxy',error:'核心代理未运行'}),
  checkSite:async()=>({ok:false,via:'proxy',latency_ms:null,http_status:0,error:'核心代理未运行'})
 });
 s.start();await s.flush();
 assert.ok(cards(s,'tb-ip-card').every(n=>n.textContent.includes('核心代理未运行')));
 assert.ok(cards(s,'tb-check-card').every(n=>n.textContent.includes('核心代理未运行')));
});
