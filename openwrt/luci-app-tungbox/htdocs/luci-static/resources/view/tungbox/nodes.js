'use strict';
'require view';
'require ui';
'require view.tungbox.api as api';

return view.extend({
	load: function() {
		return Promise.all([api.status(), api.listProxies().catch(() => ({ proxies: {} }))]);
	},

	formatDelay: function(ms) {
		if (ms === null || ms === undefined) {
			return E('span', { style: 'color:#d9534f;' }, '超时');
		}
		const color = ms < 150 ? '#28a745' : (ms < 400 ? '#f0ad4e' : '#d9534f');
		return E('span', { style: 'color:' + color + ';font-weight:bold;' }, ms + ' ms');
	},

	runDelayTest: function(delayCells, singleNode, statusBanner) {
		const self = this;
		const targets = singleNode ? [singleNode] : Object.keys(delayCells);
		targets.forEach(function(name) {
			if (delayCells[name]) {
				delayCells[name].forEach(function(cell) { cell.textContent = '测速中...'; });
			}
		});
		if (statusBanner && !singleNode) {
			statusBanner.textContent = '正在测速中...';
		}
		return api.testNodes(singleNode || '')
			.then(function(res) {
				const delays = (res && res.delays) || {};
				Object.keys(delays).forEach(function(name) {
					if (delayCells[name]) {
						delayCells[name].forEach(function(cell) {
							cell.textContent = '';
							cell.appendChild(self.formatDelay(delays[name]));
						});
					}
				});
				if (statusBanner && !singleNode) {
					statusBanner.textContent = '测速完成（方式：' + (res.mode === 'clash_api' ? 'Core 实时测速' : '离线 TCP 握手测速') + '）';
				}
			})
			.catch(function(err) {
				if (statusBanner) statusBanner.textContent = '测速失败：' + err.message;
			});
	},

	render: function(results) {
		const self = this;
		const st = results[0] || {};
		const proxyResp = results[1] || {};
		const proxies = proxyResp.proxies || {};
		const groups = Object.keys(proxies).filter(function(k) {
			const p = proxies[k];
			return p && Array.isArray(p.all) && p.all.length > 0;
		}).sort(function(a, b) {
            const rank = k => k === 'proxy' ? 0 : (String(proxies[k].type || '').toLowerCase() === 'selector' ? 1 : 2);
            return rank(a) - rank(b) || a.localeCompare(b);
        });

		let saving = false;
        const pending = {};
        const selectionButtons = {};
        const saveNote = E('span', { role: 'status', class: 'tb-save-note' }, '选择节点后点击保存生效');
        const save = E('button', { type:'button',class:'btn cbi-button-apply',disabled:true,click:function() {
            if (saving) return Promise.resolve();
            saving = true;
            save.disabled = true;
            reset.disabled = true;
            const entries = Object.entries(pending);
            Object.values(selectionButtons).flat().forEach(item => { item.button.disabled = true; });
            return entries.reduce((chain, entry) => chain.then(() => api.selectNode(entry[0],entry[1])).then(() => {
                proxies[entry[0]].now = entry[1]; delete pending[entry[0]];
            }), Promise.resolve()).then(() => window.location.reload()).catch(err => {
                saving = false; reset.disabled = false;
                saveNote.textContent = '保存失败：' + err.message + '；已成功的选择已保留，可重试剩余选择。';
                save.disabled = !Object.keys(pending).length;
                Object.values(selectionButtons).flat().forEach(item => { item.button.disabled = false; });
            });
        } },'保存');
        const reset = E('button',{type:'button',class:'btn cbi-button-reset',click:()=>window.location.reload()},'重置');
        const delayCells = {};
		const statusBanner = E('span', { style: 'margin-left:12px;color:#666;' }, '');

		const sections = groups.map(function(groupName) {
			const g = proxies[groupName];
			const selectable = String(g.type || 'Selector').toLowerCase() === 'selector';
			return E('div', { class: 'tb-node-group' }, [
				E('div', { class: 'tb-group-heading' }, [
					E('h3', {}, groupName === 'proxy' ? '代理组' : (groupName === 'auto' ? '自动选择' : groupName)),
					E('span', { class: 'tb-group-meta' }, (selectable ? '手动选择' : '自动选择') + ' · ' + g.all.length + ' 个节点')
				]),
				E('p', { class: 'tb-group-current' }, '➜ ' + (g.now || '尚未选择')),
				E('div', { class: 'tb-node-grid' }, g.all.map(function(nodeName) {
					const active = g.now === nodeName;
					const meta = proxies[nodeName] || {};
					const isGroup = Array.isArray(meta.all);
					const realNode = !isGroup && !['auto', 'direct', 'reject', 'block'].includes(nodeName.toLowerCase());
					const delay = E('span', {}, realNode ? '待测速' : '—');
					if (realNode) {
						if (!delayCells[nodeName]) delayCells[nodeName] = [];
						delayCells[nodeName].push(delay);
					}
                    const select = function() {
                        if (nodeName === proxies[groupName].now) delete pending[groupName];
                        else pending[groupName] = nodeName;
                        (selectionButtons[groupName] || []).forEach(function(item) {
                            const selected = item.name === nodeName;
                            item.button.setAttribute('aria-pressed',String(selected));
                            item.button.parentNode.classList.toggle('is-selected',selected);
                        });
                        save.disabled = !Object.keys(pending).length;
                        saveNote.textContent = Object.keys(pending).length ? '有未保存的节点选择' : '选择节点后点击保存生效';
                    };
                    const button = E('button', {
                        class:'tb-node-select',type:'button',disabled:!selectable || null,'aria-pressed':String(active),
                        'aria-label':(selectable ? '选择节点：' : '自动选择节点：') + nodeName,click:select
                    },[
                        E('span',{class:'tb-node-name',title:nodeName},nodeName),
                        E('span',{class:'tb-node-meta'},(isGroup ? '自动选择' : meta.type || '代理') + (active ? ' · 当前生效' : ''))
                    ]);
                    if (selectable) {
                        if (!selectionButtons[groupName]) selectionButtons[groupName] = [];
                        selectionButtons[groupName].push({name:nodeName,button:button});
                    }
					return E('div', { class: 'tb-node-tile' + (active ? ' is-selected' : '') }, [
                        button,
						realNode ? E('button', {
							class: 'tb-node-delay', type: 'button', title: '点击测速',
							'aria-label': '测速：' + nodeName,
							click: () => self.runDelayTest(delayCells, nodeName, statusBanner)
						}, [delay]) : E('span', { class: 'tb-node-delay' }, [delay])
					]);
				}))
			]);
		});

		// Auto-run delay test when entering the Nodes page if nodes exist
		if (Object.keys(delayCells).length > 0) {
			window.setTimeout(function() {
				self.runDelayTest(delayCells, '', statusBanner);
			}, 200);
		}

		return E('div', { class: 'cbi-map tb-page tb-nodes' }, [
            E('link', { rel: 'stylesheet', href: '/luci-static/resources/tungbox.css?v=0324' }, []),
			E('style', {}, `
.tb-nodes{--tb-selected:var(--tb-soft);--tb-border:var(--tb-line);--tb-surface:var(--tb-panel)}
.tb-nodes .tb-node-group{padding:16px;margin-top:16px;border:1px solid var(--tb-border);border-radius:12px;background:var(--tb-surface)}
.tb-nodes .tb-group-heading{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.tb-nodes .tb-group-heading h3{margin:0;font-size:15px;font-weight:700;border:0;padding:0}
.tb-nodes .tb-group-meta,.tb-nodes .tb-node-meta{color:var(--tb-muted);font-size:11px}
.tb-nodes .tb-group-current{font-size:12px;color:var(--tb-muted);margin:6px 0 14px;overflow-wrap:anywhere}
.tb-nodes .tb-node-grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:8px}
.tb-nodes .tb-node-tile{display:flex;align-items:center;min-width:0;min-height:46px;border:1px solid var(--tb-border);border-radius:8px;background:var(--tb-surface);overflow:hidden}
.tb-nodes .tb-node-tile.is-selected{background:var(--tb-selected);border-color:var(--tb-accent);box-shadow:inset 0 0 0 .5px var(--tb-accent)}
.tb-nodes .tb-node-select{display:flex;flex-direction:column;gap:4px;flex:1;min-width:0;text-align:left;padding:6px 10px;background:none;border:0;border-radius:0;box-shadow:none;color:inherit;cursor:pointer;margin:0;line-height:15px}
.tb-nodes .tb-node-select:disabled{opacity:1;cursor:default;color:inherit}
.tb-nodes .tb-node-name{font-size:12px;font-weight:500;max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.tb-nodes .tb-node-delay{flex-shrink:0;margin:0 8px 0 0;padding:4px;font-size:11px;font-variant-numeric:tabular-nums;background:none;border:0;box-shadow:none;color:var(--tb-muted);white-space:nowrap;line-height:20px}
.tb-nodes button.tb-node-delay{cursor:pointer}.tb-nodes button.tb-node-delay:hover{background:var(--tb-selected);border-radius:5px}
.tb-nodes button:focus-visible{outline:2px solid var(--tb-accent);outline-offset:-2px}
@media(max-width:600px){.tb-nodes .tb-node-grid{grid-template-columns:minmax(0,1fr)}}

			`),
			E('div', { style: 'display:flex;justify-content:space-between;align-items:center;' }, [
				E('div', {}, [E('h2', { style: 'display:inline;' }, '节点'), statusBanner]),
				Object.keys(delayCells).length > 0 ? E('button', {
					class: 'btn cbi-button-action',
					click: () => self.runDelayTest(delayCells, '', statusBanner)
				}, '全部测速') : ''
			]),
			!st.enabled
				? E('div', { class: 'alert-message info' }, '透明代理当前未开启：你仍可查看节点、预选节点并进行离线 TCP 延迟测速。')
				: ''
		].concat(sections.length ? sections : [E('p', {}, '暂无可用代理分组，请先在「订阅」页导入订阅。')], [E('div',{class:'tb-save-bar'},[saveNote,reset,save])]));
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
