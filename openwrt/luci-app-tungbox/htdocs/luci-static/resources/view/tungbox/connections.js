'use strict';
'require view';
'require view.tungbox.api as api';

return view.extend({
	load: function() {
		return Promise.all([
			api.listConnections(0, 50).catch(() => ({ total: 0, connections: [] })),
			api.listLogs(100).catch(() => ({ lines: [] }))
		]);
	},

	render: function(results) {
		const connData = results[0] || {};
		const conns = connData.connections || [];
		const logs = (results[1] && results[1].lines) || [];

		return E('div', { class: 'cbi-map tb-page' }, [
            E('link', { rel: 'stylesheet', href: '/luci-static/resources/tungbox.css?v=0324' }, []),
			E('h2', {}, '连接与日志'),

			E('div', { class: 'cbi-section' }, [
				E('h3', {}, '活跃连接（当前显示 ' + conns.length + ' / 共 ' + (connData.total || 0) + ' 条）'),
				E('div', { class: 'table' }, [
					E('div', { class: 'tr table-titles' }, [
						E('div', { class: 'th left' }, '来源'),
						E('div', { class: 'th left' }, '目标'),
						E('div', { class: 'th left' }, '出站 / 规则')
					])
				].concat(conns.length ? conns.map(function(c) {
					const meta = c.metadata || {};
					return E('div', { class: 'tr' }, [
						E('div', { class: 'td left' }, (meta.sourceIP || '-') + ':' + (meta.sourcePort || '')),
						E('div', { class: 'td left' }, (meta.host || meta.destinationIP || '-') + ':' + (meta.destinationPort || '')),
						E('div', { class: 'td left' }, ((c.chains && c.chains.join(' → ')) || '-') + ' (' + (c.rule || '-') + ')')
					]);
				}) : [E('div', { class: 'tr' }, [E('div', { class: 'td left' }, '暂无活跃连接')])]))
			]),

			E('div', { class: 'cbi-section' }, [
				E('h3', {}, '运行日志（已自动脱敏令牌与密码）'),
				E('pre', { style: 'max-height:360px;overflow:auto;padding:8px;background:#111;color:#ddd;' },
					logs.length ? logs.join('\n') : '暂无日志')
			])
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
