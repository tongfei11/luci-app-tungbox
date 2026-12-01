const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
function E(tag,attrs,children){
 if(arguments.length===2){children=attrs;attrs={};}
 return {tag,attrs:attrs||{},children:(Array.isArray(children)?children:[children]).filter(v=>v!=null)};
}
function walk(n){return n&&typeof n==='object'?[n,...n.children.flatMap(walk)]:[];}
const source=fs.readFileSync(path.join(__dirname,'../luci-app-tungbox/htdocs/luci-static/resources/view/tungbox/overview.js'),'utf8');
const page=new Function('view','ui','api','E',source)({extend:o=>o},{createHandlerFn:(_,fn)=>fn},{},E);
test('overview selects only runtime node, mode and DNS option',()=>{
 const tree=walk(page.render([{enabled:true,outbound_mode:'rule',dns_mode:'fakeip'},{active:{}},{proxies:{proxy:{all:['auto','美国 03','法国 01'],now:'美国 03'}}}]));
 const selects=tree.filter(n=>n.tag==='select');
 for(const s of selects)assert.equal(s.children.filter(o=>o.attrs.selected!=null).length,1,'HTML selected=false still selects an option');
 assert.equal(selects[2].children.find(o=>o.attrs.selected!=null).attrs.value,'美国 03');
 assert.ok(selects[2].attrs.disabled==null,'node selector must be enabled');
});
