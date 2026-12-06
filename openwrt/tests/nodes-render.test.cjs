const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

// LuCI DOM.append accepts a flat array of nodes; nested arrays become text.
function E(tag, attrs, children) {
  if (arguments.length === 2) children = attrs;
  const values = Array.isArray(children) ? children : [children];
  assert.ok(values.every(value => !Array.isArray(value)), 'LuCI children must be flat');
  return { tag, attrs: attrs || {}, children: values.filter(value => value != null) };
}
const source = fs.readFileSync(path.join(__dirname,
  '../luci-app-tungbox/htdocs/luci-static/resources/view/tungbox/nodes.js'), 'utf8');
const page = new Function('view', 'ui', 'api', 'E', 'window', source)(
  { extend: value => value }, { createHandlerFn: () => () => {} }, {}, E,
  { setTimeout: () => {} });
function text(node) {
  return typeof node === 'object' ? node.children.map(text).join(' ') : String(node);
}
test('multiple proxy groups render their node rows while enabled or stopped', () => {
  for (const enabled of [true, false]) {
    const result = page.render([{ enabled }, { proxies: {
      proxy: { all: ['node-a'], now: 'node-a' },
      auto: { all: ['node-b'], now: 'node-b' },
      'node-a': { type: 'Trojan' }, 'node-b': { type: 'Shadowsocks' }
    } }]);
    assert.equal(result.children.filter(node => node.attrs && node.attrs.class === 'tb-node-group').length, 2);
    assert.match(text(result), /node-a/);
    assert.match(text(result), /node-b/);
  }
});
test('empty subscription renders a useful empty state', () => {
  assert.match(text(page.render([{ enabled: false }, { proxies: {} }])), /暂无可用代理分组/);
});

function descendants(node) {
  if (!node || typeof node !== 'object') return [];
  return [node].concat(node.children.flatMap(descendants));
}
test('nodes use cards with selectable and automatic group behavior', () => {
  const tree = descendants(page.render([{ enabled: true }, { proxies: {
    proxy: { type: 'Selector', all: ['node-a'], now: 'node-a' },
    auto: { type: 'URLTest', all: ['node-a'], now: 'node-a' },
    'node-a': { type: 'Trojan' }
  } }]));
  const selects = tree.filter(n => n.attrs.class === 'tb-node-select');
  assert.equal(selects.length, 2);
  assert.equal(selects[0].attrs.disabled, null);
  assert.equal(selects[1].attrs.disabled, true);
  assert.ok(selects.every(n => n.attrs['aria-pressed'] === 'true'));
  assert.equal(tree.filter(n => n.attrs.class === 'tb-node-delay').length, 2);
  assert.ok(!tree.some(n => n.tag === 'table' || /^(tr|td|th|table)( |$)/.test(n.attrs.class || '')));
});

test('manual proxy group precedes automatic group regardless of API order', () => {
  const result=page.render([{enabled:true},{proxies:{
    auto:{type:'URLTest',all:['node-a'],now:'node-a'},
    proxy:{type:'Selector',all:['node-a'],now:'node-a'}
  }}]);
  const groups=result.children.filter(n=>n.attrs&&n.attrs.class==='tb-node-group');
  assert.match(text(groups[0]), /代理组/);
});

test('node selection is staged and saved explicitly', async () => {
  const writes=[];
  function dom(tag,attrs={},children=[]) {
    const n={tag,attrs,children:(Array.isArray(children)?children:[children]).filter(v=>v!=null),disabled:!!attrs.disabled,setAttribute(k,v){this.attrs[k]=v;},classList:{toggle(){}}};
    n.children.forEach(c=>{if(c&&typeof c==='object')c.parentNode=n;});return n;
  }
  const p=new Function('view','ui','api','E','window',source)({extend:o=>o},{createHandlerFn:(_,f)=>f},{selectNode:async(...args)=>writes.push(args)},dom,{setTimeout:()=>{},location:{reload:()=>{}}});
  const tree=descendants(p.render([{enabled:true},{proxies:{proxy:{type:'Selector',all:['a','b'],now:'a'}}}]));
  const target=tree.find(n=>n.attrs['aria-label']==='选择节点：b');
  const save=tree.find(n=>n.tag==='button'&&n.children[0]==='保存');
  target.attrs.click();assert.deepEqual(writes,[]);assert.equal(save.disabled,false);assert.equal(target.attrs['aria-pressed'],'true');
  await save.attrs.click();assert.deepEqual(writes,[['proxy','b']]);
});
