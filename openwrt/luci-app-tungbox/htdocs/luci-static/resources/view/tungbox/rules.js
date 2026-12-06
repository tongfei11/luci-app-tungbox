'use strict';
'require view';
'require ui';
'require view.tungbox.api as api';

function table(headers, rows, empty) {
    return E('div', { class: 'table' }, [
        E('div', { class: 'tr table-titles' }, headers.map(label => E('div', { class: 'th left' }, label)))
    ].concat(rows.length ? rows : [E('div', { class: 'tr' }, [E('div', { class: 'td left', colspan: headers.length }, empty || '暂无内容')])]));
}
function row(values) {
    return E('div', { class: 'tr' }, values.map(value => E('div', { class: 'td left' }, value)));
}
function sizeLabel(value) {
    return value == null ? '—' : value < 1024 ? value + ' B' : (value / 1024).toFixed(1) + ' KB';
}
function dateLabel(value) {
    if (!value) return '—';
    const date = typeof value === 'number' ? new Date(value * 1000) : new Date(value);
    return Number.isNaN(date.getTime()) ? String(value) : date.toLocaleString();
}
function notify(err) { ui.addNotification(null, E('p', err.message || String(err)), 'error'); }
function button(label, action, kind) {
    const control = E('button', { type: 'button', class: 'btn ' + (kind || 'cbi-button-action'), click: function() {
        if (control.disabled) return;
        control.disabled = true;
        return Promise.resolve().then(action).catch(notify).finally(() => { control.disabled = false; });
    } }, label);
    return control;
}
function actions(controls) { return E('div', { class: 'tb-rule-actions', style: 'display:flex;gap:6px;flex-wrap:wrap;' }, controls); }
function download(file) {
    const content = file.data_base64 ? Uint8Array.from(atob(file.data_base64), c => c.charCodeAt(0)) : file.content;
    const url = URL.createObjectURL(new Blob([content], { type: file.mime || 'application/json;charset=utf-8' }));
    const link = E('a', { href: url, download: file.filename }, []);
    document.body.appendChild(link);
    link.click(); link.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

return view.extend({
    load: function() { return Promise.all([api.getConfig(), api.listRuleSets()]); },

    openRuleSetPreview: function(tag) {
        const search = E('input', { type: 'search', class: 'cbi-input-text', placeholder: '搜索域名、IP 或类型', 'aria-label': '搜索规则集内容' }, []);
        const body = E('div', { style: 'max-height:420px;overflow:auto;' }, []);
        const status = E('span', { role: 'status' }, '正在读取…');
        let offset = 0, total = 0, request = 0;
        const previous = button('上一页', () => { offset = Math.max(0, offset - 100); return load(); });
        const next = button('下一页', () => { offset += 100; return load(); });
        const load = function() {
            const version = ++request;
            status.textContent = '正在读取…';
            return api.previewRuleSet(tag, search.value.trim(), offset).then(function(result) {
                if (version !== request) return;
                total = result.total || 0; body.textContent = '';
                status.textContent = result.cached ? total + ' 条匹配项 · 每页 100 条' : '尚无缓存，请先更新缓存。';
                body.appendChild(table(['类型', '匹配值'], (result.rows || []).map(item => row([item.type, item.value])), '没有匹配项'));
            }).catch(function(err) { if (version === request) status.textContent = err.message; })
                .finally(function() { if (version === request) { previous.disabled = offset === 0; next.disabled = offset + 100 >= total; } });
        };
        ui.showModal('查看规则集 · ' + tag, [
            E('form', { submit: function(event) { event.preventDefault(); offset = 0; load(); } }, [
                actions([search, E('button', { type: 'submit', class: 'btn' }, '搜索')])
            ]), body,
            E('div', { style: 'display:flex;gap:8px;align-items:center;margin-top:12px;flex-wrap:wrap;' }, [status, previous, next, E('button', { type: 'button', class: 'btn', click: ui.hideModal }, '关闭')])
        ]);
        return load();
    },

    openRuleSetEditor: function(existing, revision) {
        const open = function(content) {
            const tag = E('input', { type: 'text', class: 'cbi-input-text', value: existing ? existing.tag : '', disabled: !!existing || null, placeholder: '例如 my-domains', 'aria-label': '规则集名称' }, []);
            const editor = E('textarea', { class: 'tb-code-editor', rows: 18, spellcheck: false, 'aria-label': '规则集 JSON 内容' }, content);
            const status = E('p', { role: 'status', class: 'cbi-value-description' }, '使用 sing-box JSON 源规则集；保存后可在自定义规则中按名称引用。');
            const save = E('button', { type: 'button', class: 'btn cbi-button-apply', click: function() {
                if (save.disabled) return;
                const name = tag.value.trim();
                try {
                    if (!/^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$/.test(name)) throw new Error('名称须为 1–64 个字母、数字、下划线或连字符，以字母或数字开头。');
                    const parsed = JSON.parse(editor.value);
                    if (!parsed || !Array.isArray(parsed.rules)) throw new Error('内容必须包含 rules 数组。');
                } catch (err) { status.textContent = '无法保存：' + err.message; return Promise.resolve(); }
                save.disabled = true; status.textContent = '正在保存…';
                return api.saveCustomRuleSet(revision, name, editor.value).then(function() {
                    ui.hideModal(); window.location.reload();
                }).catch(function(err) { status.textContent = '保存失败：' + err.message; })
                    .finally(function() { save.disabled = false; });
            } }, '保存');
            ui.showModal(existing ? '编辑规则集 · ' + existing.tag : '新建自定义规则集', [
                E('div', { class: 'tb-rules-editor' }, [
                    E('style', {}, '.tb-rules-editor{min-width:0}.tb-rules-editor .tb-code-editor{display:block;width:100%;box-sizing:border-box;min-height:320px;padding:12px;font:13px/1.6 ui-monospace,SFMono-Regular,Consolas,monospace;tab-size:2;white-space:pre;resize:vertical}.tb-rules-editor .cbi-value{padding:8px 0}.tb-rules-editor .cbi-value-title{width:100px}.tb-rules-editor .cbi-value-field{margin-left:120px}'),
                    E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, '规则集名称'), E('div', { class: 'cbi-value-field' }, tag)]),
                    editor, status
                ]),
                E('div', { class: 'right' }, [E('button', { type: 'button', class: 'btn', click: ui.hideModal }, '取消'), ' ', save])
            ]);
        };
        if (existing) return api.getCustomRuleSet(existing.tag).then(data => open(data.content));
        open(JSON.stringify({ version: 3, rules: [{ domain_suffix: ['example.com'] }] }, null, 2));
        return Promise.resolve();
    },

    openRuleModal: function(existing, onSave) {
        const field = (title, control) => E('div', { class: 'cbi-value' }, [E('label', { class: 'cbi-value-title' }, title), E('div', { class: 'cbi-value-field' }, control)]);
        const types = [['domain_suffix','域名后缀'],['domain','完整域名'],['domain_keyword','域名关键字'],['ip_cidr','目标 IP CIDR'],['source_ip_cidr','源设备 / 网段 CIDR'],['rule_set','规则集']];
        const type = E('select', { class: 'cbi-input-select', 'aria-label': '匹配类型' }, types.map(option => E('option', { value: option[0], selected: (existing ? existing.match_type === option[0] : option[0] === 'domain_suffix') || null }, option[1])));
        const value = E('input', { type: 'text', class: 'cbi-input-text', value: existing ? existing.value : '', placeholder: '域名、网段或规则集名称', 'aria-label': '匹配值' }, []);
        const outbound = E('select', { class: 'cbi-input-select', 'aria-label': '目标出站' }, [['proxy','代理'],['direct','直连']].map(option => E('option', { value: option[0], selected: (existing ? existing.outbound === option[0] : option[0] === 'proxy') || null }, option[1])));
        const status = E('p', { role: 'status' }, '');
        const save = E('button', { type: 'button', class: 'btn cbi-button-apply', click: function() {
            if (save.disabled) return;
            if (!value.value.trim()) { status.textContent = '匹配值不能为空'; return Promise.resolve(); }
            save.disabled = true;
            return onSave({ id: existing ? existing.id : 'rule-' + Date.now(), match_type: type.value, value: value.value.trim(), outbound: outbound.value, enabled: existing ? existing.enabled : true })
                .then(done => { if (done !== false) ui.hideModal(); }).catch(err => { status.textContent = '保存失败：' + err.message; }).finally(() => { save.disabled = false; });
        } }, '保存');
        ui.showModal(existing ? '编辑自定义规则' : '添加自定义规则', [field('匹配类型', type), field('匹配值', value), field('目标出站', outbound), status,
            E('div', { class: 'right' }, [E('button', { type: 'button', class: 'btn', click: ui.hideModal }, '取消'), ' ', save])]);
    },

    render: function(results) {
        const self = this, wrap = results[0] || {}, cfg = wrap.active || {}, info = results[1] || {};
        const rules = cfg.custom_rules || [], revision = wrap.revision || cfg.revision || 1;
        const saveRules = function(nextRules) {
            const next = JSON.parse(JSON.stringify(cfg)); next.custom_rules = nextRules;
            return api.applyConfig(revision, next).then(function(task) {
                if (task.status === 'awaiting_confirm') {
                    ui.hideModal(); api.showConfirmModal(task, () => window.location.reload()); return false;
                } else if (task.status === 'succeeded') window.location.reload();
                else throw new Error(task.message || '规则未保存');
            });
        };
        const customRows = rules.map(function(rule, index) {
            const unsupported = rule.match_type === 'process_name' || rule.match_type === 'process_path';
            return row([rule.match_type + (unsupported ? '（不支持，已跳过）' : ''), rule.value, rule.outbound,
                actions([button('编辑', () => self.openRuleModal(rule, updated => { const list = rules.slice(); list[index] = updated; return saveRules(list); }), 'cbi-button-edit'),
                    button('删除', () => saveRules(rules.filter((_, i) => i !== index)), 'cbi-button-remove')])]);
        });
        const standardRows = (info.standard_rules || []).map(item => row([item.label || item.match_type, item.value, item.outbound]));
        const standardSets = (info.items || []).map(function(item) {
            const state = E('span', {}, item.cached ? item.source === 'bundled' ? '内置缓存' : '已缓存' : '未缓存');
            const size = E('span', {}, sizeLabel(item.size == null ? item.bytes : item.size));
            const updated = E('span', {}, dateLabel(item.updated_at));
            return row([item.tag, state, size, updated, actions([
                button('查看', () => self.openRuleSetPreview(item.tag)),
                button('下载', () => api.downloadRuleSet(item.tag).then(download)),
                button('更新缓存', () => api.refreshRuleSet(item.tag).then(() => api.listRuleSets()).then(function(data) {
                    const fresh = (data.items || []).find(candidate => candidate.tag === item.tag);
                    if (fresh) { state.textContent = fresh.cached ? '已缓存' : '未缓存'; size.textContent = sizeLabel(fresh.size == null ? fresh.bytes : fresh.size); updated.textContent = dateLabel(fresh.updated_at); }
                }))
            ])]);
        });
        const customSets = (info.custom_items || []).map(item => row([item.tag, dateLabel(item.updated_at), sizeLabel(item.size == null ? item.bytes : item.size), actions([
            button('编辑', () => self.openRuleSetEditor(item, revision), 'cbi-button-edit'),
            button('下载', () => api.downloadRuleSet(item.tag).then(download)),
            button('删除', () => api.deleteCustomRuleSet(revision, item.tag).then(() => window.location.reload()), 'cbi-button-remove')
        ])]));
        return E('div', { class: 'cbi-map tb-page tb-rules' }, [
            E('link', { rel: 'stylesheet', href: '/luci-static/resources/tungbox.css?v=0325' }, []),
            E('section', { class: 'cbi-section' }, [
                E('div', { class: 'tb-section-heading' }, [E('h3', {}, '自定义规则'), button('添加规则', () => self.openRuleModal(null, created => saveRules(rules.concat([created]))))]),
                table(['类型', '匹配值', '目标出站', '操作'], customRows, '暂无自定义规则')
            ]),
            E('section', { class: 'cbi-section' }, [
                E('div', { class: 'tb-section-heading' }, [E('h3', {}, '自定义规则集'), button('新建规则集', () => self.openRuleSetEditor(null, revision))]),
                table(['名称', '更新时间', '文件大小', '操作'], customSets, '暂无自定义规则集')
            ]),
            E('section', { class: 'cbi-section' }, [E('h3', {}, '标准规则'), table(['规则', '匹配值', '目标出站'], standardRows, '暂无标准规则')]),
            E('section', { class: 'cbi-section' }, [E('h3', {}, '标准规则集'), table(['名称', '状态', '文件大小', '更新时间', '操作'], standardSets, '暂无标准规则集')])
        ]);
    },
    handleSaveApply: null, handleSave: null, handleReset: null
});
