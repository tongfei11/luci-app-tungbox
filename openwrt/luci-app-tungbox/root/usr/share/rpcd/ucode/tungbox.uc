'use strict';

import { connect } from 'socket';

const SOCK_PATH = '/tmp/tungbox/tungboxd.sock';

function forward(method, params, role) {
	const sock = connect({ path: SOCK_PATH });
	if (!sock) {
		return { ok: false, error: 'tungboxd daemon is not reachable' };
	}

	const payload = sprintf('%J\n', {
		method: method,
		params: params || {},
		role: role || 'read'
	});
	sock.send(payload);

	let raw = '';
	while (true) {
		const chunk = sock.recv(65536);
		if (!chunk || length(chunk) === 0)
			break;
		raw += chunk;
		if (index(raw, '\n') >= 0)
			break;
	}
	sock.close();

	try {
		return json(raw);
	} catch (e) {
		return { ok: false, error: 'invalid response from tungboxd' };
	}
}

const methods = {
    probe_ip: {args:{provider:'string'},call:req=>forward('probe_ip',req.args,'read')},
    check_site: {args:{target:'string'},call:req=>forward('check_site',req.args,'read')},
    get_custom_rule_set: {args:{tag:'string'},call:req=>forward('get_custom_rule_set',req.args,'read')},
    download_rule_set: {args:{tag:'string'},call:req=>forward('download_rule_set',req.args,'read')},
    save_custom_rule_set: {args:{expected_revision:0,tag:'string',content:'string'},call:req=>forward('save_custom_rule_set',req.args,'write')},
    delete_custom_rule_set: {args:{expected_revision:0,tag:'string'},call:req=>forward('delete_custom_rule_set',req.args,'write')},
    update_core: {call:()=>forward('update_core',{},'write')},
    start_read_operation: { args: { method: 'string', params: {} }, call: (req) => forward('start_read_operation', req.args, 'read') },
    start_write_operation: { args: { method: 'string', params: {} }, call: (req) => forward('start_write_operation', req.args, 'write') },
    get_operation: { args: { job_id: 0 }, call: (req) => forward('get_operation', req.args, 'read') },
    save_settings: { args: { expected_revision: 0, section: 'string', values: {} }, call: (req) => forward('save_settings', req.args, 'write') },
    list_rule_sets: { call: () => forward('list_rule_sets', {}, 'read') },
    preview_rule_set: { args: { tag: 'string', query: 'string', offset: 0 }, call: (req) => forward('preview_rule_set', req.args, 'read') },
    refresh_rule_set: { args: { tag: 'string' }, call: (req) => forward('refresh_rule_set', req.args, 'write') },
	status:               { call: () => forward('status', {}, 'read') },
	get_config:           { call: () => forward('get_config', {}, 'read') },
	get_task:             { args: { task_id: 'string' }, call: (req) => forward('get_task', req.args, 'read') },
	list_subscriptions:   { call: () => forward('list_subscriptions', {}, 'read') },
	preview_subscription: { args: { content: 'string', url: 'string' }, call: (req) => forward('preview_subscription', req.args, 'read') },
	list_proxies:         { call: () => forward('list_proxies', {}, 'read') },
	test_nodes:           { args: { node: 'string' }, call: (req) => forward('test_nodes', req.args, 'read') },
	list_connections:     { args: { offset: 0, limit: 50 }, call: (req) => forward('list_connections', req.args, 'read') },
	list_logs:            { args: { limit: 100 }, call: (req) => forward('list_logs', req.args, 'read') },
	core_info:            { call: () => forward('core_info', {}, 'read') },

	apply_config:         { args: { expected_revision: 0, idempotency_key: 'string', config: {} }, call: (req) => forward('apply_config', req.args, 'write') },
	confirm_task:         { args: { task_id: 'string' }, call: (req) => forward('confirm_task', req.args, 'write') },
	set_mode:             { args: { mode: 'string' }, call: (req) => forward('set_mode', req.args, 'write') },
	select_node:          { args: { group: 'string', node: 'string' }, call: (req) => forward('select_node', req.args, 'write') },
	import_subscription:  { args: { name: 'string', source_type: 'string', content: 'string', url: 'string' }, call: (req) => forward('import_subscription', req.args, 'write') },
	update_subscription:  { args: { id: 'string', name: 'string', url: 'string' }, call: (req) => forward('update_subscription', req.args, 'write') },
	refresh_subscription: { args: { id: 'string' }, call: (req) => forward('refresh_subscription', req.args, 'write') },
	delete_subscription:  { args: { id: 'string' }, call: (req) => forward('delete_subscription', req.args, 'write') }
};

return { 'luci.tungbox': methods };
