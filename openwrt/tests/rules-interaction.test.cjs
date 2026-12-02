const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
function E(tag,attrs={},children=[]) {
 const n={tag,attrs,children:(Array.isArray(children)?children:[children]).filter(x=>x!=null),value:attrs.value||'',disabled:!!attrs.disabled,textContent:'',appendChild(c){this.children.push(c);}};
 if(tag==='select')n.value=(n.children.find(c=>c.attrs?.selected)||n.children[0])?.attrs.value||'';
 if(tag==='textarea')n.value=String(children);
 return n;
}
const walk=n=>n&&typeof n==='object'?[n,...(n.children||[]).flatMap(walk)]:[];
const text=n=>typeof n==='object'?(n.children||[]).map(text).join(' '):String(n);
const source=fs.readFileSync(path.join(__dirname,'../luci-app-tungbox/htdocs/luci-static/resources/view/tungbox/rules.js'),'utf8');
function setup(api={}) {
 let modal=[],title='',hides=0,reloads=0;
 const ui={showModal:(t,c)=>{title=t;modal=c;},hideModal:()=>{hides++;},addNotification(){}};
 const win={setTimeout(){},location:{reload(){reloads++;}}};
 const page=new Function('view','ui','api','E','window',source)({extend:o=>o},ui,api,E,win);
 return{page,get modal(){return modal.flatMap(walk);},get title(){return title;},get hides(){return hides;},get reloads(){return reloads;}};
}
const findButton=(tree,label)=>tree.find(n=>n.tag==='button'&&n.children[0]===label);
const fixture={items:[{tag:'geoip-cn',cached:true,size:1024},{tag:'geosite-cn',cached:true}],custom_items:[{tag:'my-sites',size:64}],standard_rules:[{label:'国内 IP',match_type:'rule_set',value:'geoip-cn',outbound:'direct'}]};
test('rules show custom rules first and rule sets as lists without loading entries',()=>{
 let reads=0;const s=setup({previewRuleSet:()=>{reads++;}});
 const root=s.page.render([{active:{custom_rules:[]}},fixture]);
 const headings=walk(root).filter(n=>n.tag==='h3').map(text);
 assert.deepEqual(headings,['自定义规则','标准规则','标准规则集','自定义规则集']);
 assert.equal(reads,0);assert.equal(walk(root).filter(n=>n.tag==='textarea').length,0);
 const standard=root.children.find(n=>n.tag==='section'&&n.children[0]?.children[0]==='标准规则集');
 const controls=walk(standard).filter(n=>n.tag==='button').map(text);
 assert.deepEqual(controls,['查看','下载','更新缓存','查看','下载','更新缓存']);
});
test('opening rule set viewer loads only that set and supports searching',async()=>{
 const reads=[];const s=setup({previewRuleSet:async(...args)=>{reads.push(args);return{cached:true,total:1,rows:[{type:'domain_suffix',value:'a.cn'}]};}});
 await s.page.openRuleSetPreview('geosite-cn');
 assert.deepEqual(reads,[['geosite-cn','',0]]);
 const search=s.modal.find(n=>n.tag==='input');search.value='a.cn';
 const form=s.modal.find(n=>n.tag==='form');form.attrs.submit({preventDefault(){}});await Promise.resolve();
 assert.deepEqual(reads[1],['geosite-cn','a.cn',0]);
});
test('cache refresh leaves other list actions available',async()=>{
 let finish;const waits=new Promise(resolve=>finish=resolve);const reads=[];
 const s=setup({refreshRuleSet:()=>waits,listRuleSets:async()=>fixture,previewRuleSet:async tag=>{reads.push(tag);return{cached:true,total:0,rows:[]};}});
 const tree=walk(s.page.render([{active:{}},fixture]));const refresh=findButton(tree,'更新缓存');
 const job=refresh.attrs.click();await Promise.resolve();assert.equal(refresh.disabled,true);
 const views=tree.filter(n=>n.tag==='button'&&n.children[0]==='查看');assert.equal(views[1].disabled,false);
 await views[1].attrs.click();assert.deepEqual(reads,['geosite-cn']);finish();await job;assert.equal(refresh.disabled,false);
});
test('custom ruleset editor validates JSON and preserves draft after backend failure',async()=>{
 const writes=[];const s=setup({saveCustomRuleSet:async(...args)=>{writes.push(args);throw new Error('revision conflict');}});
 await s.page.openRuleSetEditor(null,7);
 const name=s.modal.find(n=>n.tag==='input'),editor=s.modal.find(n=>n.tag==='textarea');name.value='my-sites';
 const save=findButton(s.modal,'保存');editor.value='not json';await save.attrs.click();assert.deepEqual(writes,[]);assert.equal(s.hides,0);
 editor.value='{"version":3,"rules":[{"domain_suffix":["a.cn"]}]}';await save.attrs.click();
 assert.deepEqual(writes,[[7,'my-sites',editor.value]]);assert.equal(s.hides,0);assert.equal(save.disabled,false);assert.equal(editor.value.includes('a.cn'),true);
});
test('editing custom ruleset loads source JSON and keeps its name fixed',async()=>{
 const s=setup({getCustomRuleSet:async tag=>({tag,content:'{"version":3,"rules":[]}'})});
 await s.page.openRuleSetEditor({tag:'my-sites'},9);
 assert.equal(s.modal.find(n=>n.tag==='input').attrs.disabled,true);
 assert.equal(s.modal.find(n=>n.tag==='textarea').value,'{"version":3,"rules":[]}');
});
test('custom rule network confirmation stays open after editor save',async()=>{
 let confirmed=0;const s=setup({applyConfig:async()=>({status:'awaiting_confirm'}),showConfirmModal(){confirmed++;}});
 const root=s.page.render([{active:{},revision:3},{}]);await findButton(walk(root),'添加规则').attrs.click();
 s.modal.find(n=>n.tag==='input').value='a.cn';await findButton(s.modal,'保存').attrs.click();
 assert.equal(confirmed,1);assert.equal(s.hides,1);
});
