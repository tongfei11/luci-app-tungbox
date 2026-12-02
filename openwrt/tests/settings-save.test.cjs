const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const source = fs.readFileSync(path.join(__dirname,'../luci-app-tungbox/htdocs/luci-static/resources/view/tungbox/settings.js'),'utf8');
function E(tag, attrs, children) {
  const node={tag,attrs:attrs||{},children:Array.isArray(children)?children:[children].filter(v=>v!=null),style:{},setAttribute(k,v){this.attrs[k]=v;},focus(){}};
  node.value=node.attrs.value;
  node.checked=!!node.attrs.checked;
  if(tag==='select')node.value=(node.children.find(n=>n.attrs.selected)||node.children[0]).attrs.value;
  return node;
}
function walk(node){return node&&typeof node==='object'?[node,...node.children.flatMap(walk)]:[];}
test('each settings tab submits only its section and preserves other drafts',async()=>{
  const calls=[];
  const api={saveSettings:async(revision,section,values)=>{calls.push({revision,section,values});return {status:'succeeded'};},getConfig:async()=>({revision:2})};
  const page=new Function('view','ui','api','E',source)({extend:o=>o},{createHandlerFn:(_,fn)=>fn,addNotification(){}},api,E);
  const tree=walk(page.render([{revision:1,active:{}},{}]));
  const tabs=tree.filter(n=>n.attrs.role==='tab');
  assert.deepEqual(tabs.map(n=>n.children[0]),['DNS','TUN 与接管','组件更新']);
  const dns=tree.find(n=>n.attrs.id==='tb-panel-dns');
  assert.ok(!dns.attrs.hidden);
  const tun=tree.find(n=>n.attrs.id==='tb-panel-tun');
  const mtu=walk(tun).find(n=>n.tag==='input'&&n.attrs.type==='number');mtu.value='1400';
  await walk(dns).find(n=>n.tag==='button').attrs.click();
  assert.equal(calls[0].section,'dns');
  assert.deepEqual(Object.keys(calls[0].values).sort(),['fakeip_range','local_server','proxy_server','strategy']);
  assert.equal(mtu.value,'1400');
  await walk(tun).find(n=>n.tag==='button').attrs.click();
  assert.equal(calls[1].section,'tun');assert.equal(calls[1].revision,2);assert.equal(calls[1].values.mtu,1400);
  tabs[2].attrs.click();
  const panels=tree.filter(n=>n.attrs.role==='tabpanel');assert.equal(panels.filter(n=>!n.hidden).length,1);
  assert.equal(panels.find(n=>!n.hidden).attrs.id,'tb-panel-core');
});


test('component update button invokes update API and reads back the resulting version',async()=>{
  let updates=0;
  const api={updateCore:async()=>{updates++;return {before:'1.13.21',after:'1.13.22',updated:true,output:'Upgrade complete'};}};
  const page=new Function('view','ui','api','E',source)({extend:o=>o},{createHandlerFn:(_,fn)=>fn,addNotification(){}},api,E);
  const tree=walk(page.render([{revision:1,active:{}},{installed:true,version:'1.13.21',tungbox_version:'0325',update_method:'apk'}]));
  const update=tree.find(n=>n.tag==='button'&&n.children[0]==='更新 sing-box');
  assert.ok(update);await update.attrs.click();assert.equal(updates,1);
  assert.ok(tree.some(n=>n.textContent==='1.13.22'));
  assert.ok(tree.some(n=>n.textContent==='Upgrade complete'));
});

test('unsupported installations cannot offer an enabled update action',()=>{
  const page=new Function('view','ui','api','E',source)({extend:o=>o},{createHandlerFn:(_,fn)=>fn,addNotification(){}},{},E);
  const tree=walk(page.render([{active:{}},{installed:true,version:'custom',update_method:'unsupported'}]));
  assert.equal(tree.find(n=>n.tag==='button'&&n.children[0]==='更新 sing-box').attrs.disabled,true);
});
