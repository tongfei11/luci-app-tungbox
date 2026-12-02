const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
function E(tag,attrs={},children=[]){
 const node={tag,attrs,children:(Array.isArray(children)?children:[children]).filter(v=>v!=null),value:attrs.value||'',checked:!!attrs.checked,disabled:!!attrs.disabled};
 if(tag==='select')node.value=(node.children.find(o=>o.attrs.selected)||node.children[0])?.attrs.value||'';
 return node;
}
function walk(n){return n&&typeof n==='object'?[n,...n.children.flatMap(walk)]:[];}
const source=fs.readFileSync(path.join(__dirname,'../luci-app-tungbox/htdocs/luci-static/resources/view/tungbox/overview.js'),'utf8');
function setup(overrides={}){
 const writes=[], notifications=[];let reloads=0,confirm;
 const active={enabled:true,outbound_mode:'rule',dns_mode:'fakeip',revision:12};
 const api={applyConfig:async(rev,cfg)=>{writes.push(['config',rev,cfg]);return {status:'succeeded'};},selectNode:async(...args)=>writes.push(['node',...args]),getConfig:async()=>({active,revision:13}),showConfirmModal:(task,cb)=>{confirm=cb;},...overrides};
 const win={addEventListener:()=>{},removeEventListener:()=>{},location:{reload:()=>reloads++}};
 const page=new Function('view','ui','api','E','window','connectivity',source)({extend:o=>o},{createHandlerFn:(_,fn)=>fn,addNotification:(_,el)=>notifications.push(el)},api,E,win,{render:()=>E('section',{class:'tb-network-widget'},[])});
 const tree=walk(page.render([{...active},{active,revision:12},{proxies:{proxy:{all:['auto','美国 03','法国 01'],now:'美国 03'}}},{tungbox_version:'0325',version:'1.13.21'}]));
 const controls=Object.fromEntries(tree.filter(n=>n.attrs.id).map(n=>[n.attrs.id,n]));
 const save=tree.find(n=>n.tag==='button'&&n.children[0]==='保存');
 const reset=tree.find(n=>n.tag==='button'&&n.children[0]==='重置');
 return {tree,controls,save,reset,writes,notifications,get reloads(){return reloads;},confirm:(ok)=>confirm(ok)};
}
test('overview selects only runtime node, mode and DNS option',()=>{
 const {tree,controls}=setup();
 for(const s of tree.filter(n=>n.tag==='select'))assert.equal(s.children.filter(o=>o.attrs.selected!=null).length,1);
 assert.equal(controls['tb-node'].value,'美国 03');
 assert.equal(controls['tb-node'].disabled,false);
});
test('switch, mode, DNS and node changes remain drafts until save; reset discards all',()=>{
 const s=setup();
 s.controls['tb-enabled'].checked=false;s.controls['tb-enabled'].attrs.change();
 for(const [id,value] of [['tb-mode','global'],['tb-dns','redir_host'],['tb-node','法国 01']]){s.controls[id].value=value;s.controls[id].attrs.change();}
 assert.equal(s.save.disabled,false);assert.deepEqual(s.writes,[]);
 s.reset.attrs.click();assert.equal(s.controls['tb-enabled'].checked,true);assert.equal(s.controls['tb-mode'].value,'rule');assert.equal(s.controls['tb-dns'].value,'fakeip');assert.equal(s.controls['tb-node'].value,'美国 03');assert.equal(s.save.disabled,true);assert.deepEqual(s.writes,[]);
});
test('one save applies switch, mode and DNS together; duplicate submit is ignored',async()=>{
 const s=setup();s.controls['tb-enabled'].checked=false;s.controls['tb-mode'].value='global';s.controls['tb-dns'].value='redir_host';
 const pending=s.save.attrs.click();await s.save.attrs.click();await pending;
 assert.equal(s.writes.length,1);assert.equal(s.writes[0][1],12);assert.equal(s.writes[0][2].enabled,false);assert.equal(s.writes[0][2].outbound_mode,'global');assert.equal(s.writes[0][2].dns_mode,'redir_host');assert.equal(s.reloads,1);
});
test('node-only draft uses save and does not restart Core',async()=>{
 const s=setup();s.controls['tb-node'].value='法国 01';s.controls['tb-node'].attrs.change();assert.deepEqual(s.writes,[]);
 await s.save.attrs.click();assert.deepEqual(s.writes,[['node','proxy','法国 01']]);
});
test('failed save preserves editable drafts',async()=>{
 const s=setup({applyConfig:async()=>{throw new Error('revision conflict');}});s.controls['tb-mode'].value='global';await s.save.attrs.click();
 assert.equal(s.controls['tb-mode'].value,'global');assert.equal(s.save.disabled,false);assert.equal(s.controls['tb-enabled'].disabled,false);assert.equal(s.reloads,0);assert.equal(s.notifications.length,1);
});
test('node selection waits for successful network confirmation; timeout never selects node',async()=>{
 for(const confirmed of [false,true]){
  const s=setup({applyConfig:async()=>({status:'awaiting_confirm'})});s.controls['tb-dns'].value='redir_host';s.controls['tb-node'].value='法国 01';await s.save.attrs.click();assert.deepEqual(s.writes,[]);
  await s.confirm(confirmed);assert.deepEqual(s.writes,confirmed?[['node','proxy','法国 01']]:[]);
 }
});


test('overview exposes configuration before the full diagnostic module and shows both component versions',()=>{
 const {tree}=setup();
 const root=tree[0];
 assert.ok(root.children.findIndex(n=>n.attrs?.class==='cbi-section tb-basic-settings')<root.children.findIndex(n=>n.attrs?.class==='tb-network-widget'));
 assert.ok(!root.children.some(n=>n.tag==='h2'));
 const versions=tree.find(n=>n.attrs.class==='tb-component-versions');
 assert.match(versions.children.join(''),/TungBox 0325.*sing-box 1.13.21/);
});
