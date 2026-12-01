const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
function E(tag,attrs,children){
 const n={tag,attrs:attrs||{},children:Array.isArray(children)?children:[children].filter(x=>x!=null),value:attrs?.value||'',disabled:false,textContent:'',events:{},addEventListener(k,fn){this.events[k]=fn;},appendChild(c){this.children.push(c);}};
 if(tag==='select')n.value=n.children[0]?.value;return n;
}
const walk=n=>n&&typeof n==='object'?[n,...n.children.flatMap(walk)]:[];
const source=fs.readFileSync(path.join(__dirname,'../luci-app-tungbox/htdocs/luci-static/resources/view/tungbox/rules.js'),'utf8');
test('rule download does not disable selecting or searching other cached sets',async()=>{
 let finish; const downloads=new Promise(resolve=>{finish=resolve;});const reads=[];
 const api={refreshRuleSet:()=>downloads,listRuleSets:async()=>({items:[]}),previewRuleSet:async tag=>{reads.push(tag);return{cached:true,total:0,rows:[]};}};
 const page=new Function('view','ui','api','E','window',source)({extend:o=>o},{},api,E,{setTimeout(){}});
 const tree=walk(page.renderRuleSetBrowser({items:[{tag:'geoip-cn'},{tag:'geosite-cn'}]}));
 const select=tree.find(n=>n.tag==='select');const search=tree.find(n=>n.tag==='input');
 const refresh=tree.find(n=>n.tag==='button'&&n.children[0]==='刷新此规则集');
 const job=refresh.attrs.click();assert.equal(refresh.disabled,true);
 assert.equal(select.disabled,false);assert.equal(search.disabled,false);
 select.value='geosite-cn';select.events.change();await Promise.resolve();
 assert.deepEqual(reads,['geosite-cn']);finish();await job;
 assert.equal(refresh.disabled,false);
});
