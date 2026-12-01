'use strict';
'require baseclass';
'require rpc';
'require ui';

const callSaveSettings = rpc.declare({ object: 'luci.tungbox', method: 'save_settings', params: ['expected_revision', 'section', 'values'] });
const callListRuleSets = rpc.declare({ object: 'luci.tungbox', method: 'list_rule_sets' });
const callPreviewRuleSet = rpc.declare({ object: 'luci.tungbox', method: 'preview_rule_set', params: ['tag', 'query', 'offset'] });
const callRefreshRuleSet = rpc.declare({ object: 'luci.tungbox', method: 'refresh_rule_set', params: ['tag'] });
const callStatus = rpc.declare({ object: 'luci.tungbox', method: 'status' });
const callGetConfig = rpc.declare({ object: 'luci.tungbox', method: 'get_config' });
const callGetTask = rpc.declare({ object: 'luci.tungbox', method: 'get_task', params: ['task_id'] });
const callApplyConfig = rpc.declare({ object: 'luci.tungbox', method: 'apply_config', params: ['expected_revision', 'idempotency_key', 'config'] });
const callConfirmTask = rpc.declare({ object: 'luci.tungbox', method: 'confirm_task', params: ['task_id'] });
const callSetMode = rpc.declare({ object: 'luci.tungbox', method: 'set_mode', params: ['mode'] });
const callSelectNode = rpc.declare({ object: 'luci.tungbox', method: 'select_node', params: ['group', 'node'] });
const callListSubs = rpc.declare({ object: 'luci.tungbox', method: 'list_subscriptions' });
const callPreviewSub = rpc.declare({ object: 'luci.tungbox', method: 'preview_subscription', params: ['content', 'url'] });
const callImportSub = rpc.declare({ object: 'luci.tungbox', method: 'import_subscription', params: ['name', 'source_type', 'content', 'url'] });
const callUpdateSub = rpc.declare({ object: 'luci.tungbox', method: 'update_subscription', params: ['id', 'name', 'url'] });
const callRefreshSub = rpc.declare({ object: 'luci.tungbox', method: 'refresh_subscription', params: ['id'] });
const callDeleteSub = rpc.declare({ object: 'luci.tungbox', method: 'delete_subscription', params: ['id'] });
const callListProxies = rpc.declare({ object: 'luci.tungbox', method: 'list_proxies' });
const callTestNodes = rpc.declare({ object: 'luci.tungbox', method: 'test_nodes', params: ['node'] });
const callListConnections = rpc.declare({ object: 'luci.tungbox', method: 'list_connections', params: ['offset', 'limit'] });
const callListLogs = rpc.declare({ object: 'luci.tungbox', method: 'list_logs', params: ['limit'] });
const callCoreInfo = rpc.declare({ object: 'luci.tungbox', method: 'core_info' });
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
				if (onDone) onDone();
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
							if (onDone) onDone();
						}).catch(function(err) {
							ui.addNotification(null, E('p', err.message), 'error');
						});
					})
				}, '确认生效')
			])
		]);
	}
});
