const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const source=fs.readFileSync(path.join(__dirname,'../luci-app-tungbox/htdocs/luci-static/resources/view/tungbox/connections.js'),'utf8');
function E(tag,attrs={},children=[]){return {tag,attrs,children:(Array.isArray(children)?children:[children]).filter(v=>v!=null)};}
function walk(n){return n&&typeof n==='object'?[n,...n.children.flatMap(walk)]:[];}
test('connections and logs are separate main tabs and fetch/render only their content',async()=>{
 const menu=JSON.parse(fs.readFileSync(path.join(__dirname,'../luci-app-tungbox/root/usr/share/luci/menu.d/luci-app-tungbox.json')));
 assert.equal(menu['admin/services/tungbox/connections'].title,'连接');assert.equal(menu['admin/services/tungbox/logs'].title,'日志');
 for(const leaf of ['connections','logs']){
  const calls=[];
  const page=new Function('view','api','E','window',source)({extend:o=>o},{listConnections:async()=>{calls.push('connections');return {connections:[],total:0};},listLogs:async()=>{calls.push('logs');return {lines:['example log']};}},E,{location:{pathname:'/cgi-bin/luci/admin/services/tungbox/'+leaf}});
  const tree=walk(page.render(await page.load()));
  assert.deepEqual(calls,[leaf]);assert.ok(tree.some(n=>n.attrs.id==='tb-panel-'+leaf));
  assert.ok(!tree.some(n=>n.attrs.id==='tb-panel-'+(leaf==='logs'?'connections':'logs')));
 }
});
