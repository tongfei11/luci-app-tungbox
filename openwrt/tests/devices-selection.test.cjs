const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const source=fs.readFileSync(path.join(__dirname,'../luci-app-tungbox/htdocs/luci-static/resources/view/tungbox/devices.js'),'utf8');
function E(tag,attrs={},children=[]){const n={tag,attrs,children:(Array.isArray(children)?children:[children]).filter(x=>x!=null),value:attrs.value||'',disabled:!!attrs.disabled};if(tag==='select')n.value=(n.children.find(x=>x.attrs.selected)||n.children[0])?.attrs.value||'';return n;}
function walk(n){return n&&typeof n==='object'?[n,...n.children.flatMap(walk)]:[];}
function text(n){return typeof n==='object'?n.children.map(text).join(' '):String(n);}
function setup(config={},hints={},overrides={}){let modal=[],reloads=0;const calls=[];const api={applyConfig:async(rev,cfg)=>{calls.push({rev,cfg});return{status:'succeeded'};},...overrides};const ui={createHandlerFn:(_,fn)=>fn,showModal:(_,content)=>{modal=content;},hideModal:()=>{modal=[];},addNotification:()=>{}};const page=new Function('view','ui','api','E','window',source)({extend:o=>o},ui,api,E,{location:{reload:()=>reloads++}});const root=page.render([{active:{default_device_policy:'bypass',devices:[],...config},revision:7},hints]);return{root,tree:walk(root),calls,get modal(){return modal.flatMap(walk);},get reloads(){return reloads;}};}
const hints={'AA:BB:CC:DD:EE:01':{name:'我的手机',ipaddrs:['192.168.1.10']},'aa:bb:cc:dd:ee:02':{name:'平板',ipaddrs:['192.168.1.11']}};
function button(tree,label){return tree.find(n=>n.tag==='button'&&text(n)===label);}
test('discovered devices are selectable without manual MAC or IP fields',async()=>{
 const s=setup({},hints);assert.ok(!text(s.root).includes('添加设备'));
 await button(walk(s.tree.find(n=>n.attrs.class==='tr'&&text(n).includes('我的手机'))),'设置策略').attrs.click();
 assert.equal(s.modal.filter(n=>n.tag==='input').length,1,'only remark is editable');
 assert.ok(text(s.modal.find(n=>n.attrs.class==='tb-device-identity')).includes('192.168.1.10'));
 const policy=s.modal.find(n=>n.tag==='select');policy.value='force_proxy';await button(s.modal,'保存').attrs.click();
 assert.equal(s.calls.length,1);assert.equal(s.calls[0].cfg.devices.length,1,'do not save every discovered device');
 assert.equal(s.calls[0].cfg.devices[0].mac,'aa:bb:cc:dd:ee:01');assert.equal(s.calls[0].cfg.devices[0].ipv4,'192.168.1.10');assert.equal(s.calls[0].cfg.devices[0].policy,'force_proxy');
});
test('saving default policy does not create policies for discovered devices',async()=>{
 const s=setup({},hints);await button(s.tree,'保存默认策略').attrs.click();assert.deepEqual(s.calls[0].cfg.devices,[]);
});
test('reset removes only the selected saved policy and leaves discovered device visible',async()=>{
 const s=setup({devices:[{mac:'aa:bb:cc:dd:ee:01',name:'手机',policy:'rule'}]},hints);
 assert.equal(s.tree.filter(n=>n.tag==='button'&&text(n)==='恢复默认').length,1);
 await button(s.tree,'恢复默认').attrs.click();assert.deepEqual(s.calls[0].cfg.devices,[]);assert.ok(text(s.root).includes('我的手机')||text(s.root).includes('手机'));
});
test('empty discovery provides refresh guidance without manual addition',()=>{
 const s=setup();assert.ok(text(s.root).includes('暂未发现设备'));assert.ok(button(s.tree,'刷新设备'));assert.ok(!text(s.root).includes('添加设备'));
});
test('failed policy save retains the editor',async()=>{
 const s=setup({},hints,{applyConfig:async()=>{throw new Error('revision conflict');}});await button(s.tree,'设置策略').attrs.click();await button(s.modal,'保存').attrs.click();assert.ok(s.modal.length);assert.equal(s.reloads,0);
});

test('force proxy requires an automatically obtained IP and keeps the editor open',async()=>{
 const s=setup({}, {'aa:bb:cc:dd:ee:01':{name:'手机'}});await button(s.tree,'设置策略').attrs.click();s.modal.find(n=>n.tag==='select').value='force_proxy';await button(s.modal,'保存').attrs.click();assert.equal(s.calls.length,0);assert.ok(s.modal.length);
});
test('network confirmation is not closed by the device editor',async()=>{
 let confirm=false;const s=setup({},hints,{applyConfig:async()=>({status:'awaiting_confirm'}),showConfirmModal:()=>{confirm=true;}});await button(s.tree,'设置策略').attrs.click();await button(s.modal,'保存').attrs.click();assert.equal(confirm,true);assert.equal(s.reloads,0);assert.ok(s.modal.length);
});
