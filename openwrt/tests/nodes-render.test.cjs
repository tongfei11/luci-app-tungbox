const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

// LuCI DOM.append accepts a flat array of nodes; nested arrays become text.
function E(tag, attrs, children) {
  if (arguments.length === 2) children = attrs;
  const values = Array.isArray(children) ? children : [children];
  assert.ok(values.every(value => !Array.isArray(value)), 'LuCI children must be flat');
  return { tag, children: values.filter(value => value != null) };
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
    assert.equal(result.children.filter(node => node.tag === 'div' &&
      node.children.some(child => child.tag === 'h3')).length, 2);
    assert.match(text(result), /node-a/);
    assert.match(text(result), /node-b/);
  }
});
test('empty subscription renders a useful empty state', () => {
  assert.match(text(page.render([{ enabled: false }, { proxies: {} }])), /暂无可用代理分组/);
});
