'use strict';
'require baseclass';
'require rpc';
'require ui';

const callStartRead = rpc.declare({ object: 'luci.tungbox', method: 'start_read_operation', params: ['method', 'params'] });
const callStartWrite = rpc.declare({ object: 'luci.tungbox', method: 'start_write_operation', params: ['method', 'params'] });
const callGetOperation = rpc.declare({ object: 'luci.tungbox', method: 'get_operation', params: ['job_id'] });

// Each RPC returns quickly; only this operation's button waits for its result.
function background(method, fields, write) {
    return function() {
        const args = arguments, params = {};
        fields.forEach((field,i) => { params[field] = args[i]; });
        const started = Date.now();
        function poll(job) {
            if (job.error) throw new Error(job.error);
            if (!job.pending) return { ok:true, data:job.result };
            if (Date.now()-started > 120000) throw new Error('后台任务仍未完成，请刷新状态后再操作');
            return new Promise(resolve=>window.setTimeout(resolve,300))
                .then(()=>callGetOperation(job.job_id).then(unwrap)).then(poll);
        }
        return (write?callStartWrite:callStartRead)(method,params).then(unwrap).then(poll);
    };
}

const callGetCustomRuleSet = background('get_custom_rule_set', ['tag'], false);
const callSaveCustomRuleSet = background('save_custom_rule_set', ['expected_revision', 'tag', 'content'], true);
const callDeleteCustomRuleSet = background('delete_custom_rule_set', ['expected_revision', 'tag'], true);
const callDownloadRuleSet = background('download_rule_set', ['tag'], false);
const callProbeIP = background('probe_ip', ['provider'], false);
const callCheckSite = background('check_site', ['target'], false);
const callUpdateCore = background('update_core', [], true);
const callSaveSettings = background('save_settings', ['expected_revision', 'section', 'values'], true);
const callListRuleSets = rpc.declare({ object: 'luci.tungbox', method: 'list_rule_sets' });
const callPreviewRuleSet = background('preview_rule_set', ['tag', 'query', 'offset'], false);
const callRefreshRuleSet = background('refresh_rule_set', ['tag'], true);
const callStatus = rpc.declare({ object: 'luci.tungbox', method: 'status' });
const callGetConfig = rpc.declare({ object: 'luci.tungbox', method: 'get_config' });
const callGetTask = rpc.declare({ object: 'luci.tungbox', method: 'get_task', params: ['task_id'] });
const callApplyConfig = background('apply_config', ['expected_revision', 'idempotency_key', 'config'], true);
const callConfirmTask = background('confirm_task', ['task_id'], true);
const callSetMode = background('set_mode', ['mode'], true);
const callSelectNode = background('select_node', ['group', 'node'], true);
const callListSubs = rpc.declare({ object: 'luci.tungbox', method: 'list_subscriptions' });
const callPreviewSub = background('preview_subscription', ['content', 'url'], false);
const callImportSub = background('import_subscription', ['name', 'source_type', 'content', 'url'], true);
const callUpdateSub = background('update_subscription', ['id', 'name', 'url'], true);
const callRefreshSub = background('refresh_subscription', ['id'], true);
const callDeleteSub = background('delete_subscription', ['id'], true);
const callListProxies = background('list_proxies', [], false);
const callTestNodes = background('test_nodes', ['node'], false);
const callListConnections = background('list_connections', ['offset', 'limit'], false);
const callListLogs = rpc.declare({ object: 'luci.tungbox', method: 'list_logs', params: ['limit'] });
const callCoreInfo = background('core_info', [], false);
const callHostHints = rpc.declare({ object: 'luci-rpc', method: 'getHostHints' });

function unwrap(resp) {
	if (!resp || resp.ok === false) {
		throw new Error((resp && resp.error) || 'TungBox 后台调用失败');
	}
	return resp.data;
}

function makeIdempotencyKey(prefix) {
	return (prefix || 'tx') + '-' + Date.now() + '-' + Math.random().toString(36).slice(2, 8);
}

return baseclass.extend({
    getProbeIP: provider => callProbeIP(provider).then(unwrap),
    checkSite: target => callCheckSite(target).then(unwrap),
    getCustomRuleSet: tag => callGetCustomRuleSet(tag).then(unwrap),
    saveCustomRuleSet: (revision,tag,content) => callSaveCustomRuleSet(revision,tag,content).then(unwrap),
    deleteCustomRuleSet: (revision,tag) => callDeleteCustomRuleSet(revision,tag).then(unwrap),
    downloadRuleSet: tag => callDownloadRuleSet(tag).then(unwrap),
    updateCore: () => callUpdateCore().then(unwrap),
    saveSettings: (revision, section, values) => callSaveSettings(revision, section, values).then(unwrap),
    listRuleSets: () => callListRuleSets().then(unwrap),
    previewRuleSet: (tag, query, offset) => callPreviewRuleSet(tag, query || '', offset || 0).then(unwrap),
    refreshRuleSet: (tag) => callRefreshRuleSet(tag).then(unwrap),
	status: () => callStatus().then(unwrap),
	getConfig: () => callGetConfig().then(unwrap),
	getTask: (taskId) => callGetTask(taskId).then(unwrap),
	applyConfig: (expectedRevision, config, key) =>
		callApplyConfig(expectedRevision, key || makeIdempotencyKey('apply'), config).then(unwrap),
	confirmTask: (taskId) => callConfirmTask(taskId).then(unwrap),
	setMode: (mode) => callSetMode(mode).then(unwrap),
	selectNode: (group, node) => callSelectNode(group, node).then(unwrap),
	listSubscriptions: () => callListSubs().then(unwrap),
	previewSubscription: (content, url) => callPreviewSub(content || '', url || '').then(unwrap),
	importSubscription: (name, sourceType, content, url) =>
		callImportSub(name, sourceType, content || '', url || '').then(unwrap),
	updateSubscription: (id, name, url) => callUpdateSub(id, name || '', url || '').then(unwrap),
	refreshSubscription: (id) => callRefreshSub(id).then(unwrap),
	deleteSubscription: (id) => callDeleteSub(id).then(unwrap),
	listProxies: () => callListProxies().then(unwrap),
	testNodes: (node) => callTestNodes(node || '').then(unwrap),
	listConnections: (offset, limit) => callListConnections(offset || 0, limit || 50).then(unwrap),
	listLogs: (limit) => callListLogs(limit || 100).then(unwrap),
	coreInfo: () => callCoreInfo().then(unwrap),
	hostHints: () => callHostHints().catch(() => ({})),

	showConfirmModal: function(task, onDone) {
		const self = this;
		const deadline = task.confirm_deadline || (Math.floor(Date.now() / 1000) + 90);
		const countdownEl = E('strong', {}, '--');

		const timer = window.setInterval(function() {
			const left = Math.max(0, deadline - Math.floor(Date.now() / 1000));
			countdownEl.textContent = left + ' 秒';
			if (left <= 0) {
				window.clearInterval(timer);
				ui.hideModal();
				ui.addNotification(null, E('p', '确认超时，路由器后台已自动回滚至上一份可用配置。'), 'warning');
				if (onDone) onDone(false);
			}
		}, 1000);

		ui.showModal('确认网络变更', [
			E('p', '此次变更涉及透明接管或 DNS，已生效但尚未永久提交。'),
			E('p', ['如果当前管理页面可正常访问，请在 ', countdownEl, ' 内点击「确认生效」；超时将自动回滚。']),
			E('div', { class: 'right' }, [
				E('button', {
					class: 'btn cbi-button-action',
					click: ui.createHandlerFn(this, function() {
						return self.confirmTask(task.task_id).then(function() {
							window.clearInterval(timer);
							ui.hideModal();
							ui.addNotification(null, E('p', '变更已确认并永久提交。'), 'info');
							if (onDone) onDone(true);
						}).catch(function(err) {
							ui.addNotification(null, E('p', err.message), 'error');
						});
					})
				}, '确认生效')
			])
		]);
	}
});
