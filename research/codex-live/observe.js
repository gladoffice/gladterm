// The socket is privileged. Only this reviewed process sees it; plugins read JSONL.
const fs = require('node:fs');
const out = fs.openSync('/events', 'a');
const include = process.argv.includes('--include-text');
const ws = new WebSocket('ws://127.0.0.1:8888');
let thread;
let active = false;
let listing = false;

function send(id, method, params = {}) {
    ws.send(JSON.stringify({id, method, params}));
}

function publish(event, fields = {}, text = undefined) {
    if (text !== undefined) {
        fields.bytes = Buffer.byteLength(text);
        if (include) fields.text = text;
    }
    fs.writeSync(out, JSON.stringify({event, ...fields}) + '\n');
}

function list() {
    listing = true;
    send(2, 'thread/list', {modelProviders: ['local']});
}

function onEvent(method, p) {
    // A new TUI thread has no rollout to resume until its first message.
    if (!thread && method === 'thread/status/changed' && p.status.type === 'active') {
        active = true;
        if (!listing) list();
    }
    // Titles and other background work can also emit status changes.
    if (!thread || p.threadId !== thread) return;
    switch (method) {
        case 'item/started':
        case 'item/completed':
            publish(method, {item: p.item.type}, method === 'item/completed' &&
                    p.item.type === 'agentMessage' ? p.item.text : undefined);
            break;
        case 'item/agentMessage/delta':
            publish(method, {item: 'agentMessage'}, p.delta);
            break;
        case 'turn/started':
        case 'turn/completed':
            publish(method, {status: p.turn.status});
            break;
        case 'thread/status/changed':
            publish(method, {status: p.status.type, flags: p.status.activeFlags || []});
            break;
        // Never answer a server request. Leave the full context and decision to the TUI.
        case 'item/permissions/requestApproval':
        case 'item/fileChange/requestApproval':
        case 'item/commandExecution/requestApproval':
        case 'serverRequest/resolved':
        case 'error':
            publish(method);
            break;
    }
}

ws.onopen = () => send(1, 'initialize', {
    clientInfo: {name: 'gladterm-observer', title: 'GladTerm observer', version: '0.1.0'},
});
ws.onmessage = ({data}) => {
    const {method, id, result, error, params} = JSON.parse(data);
    if (method) return onEvent(method, params);
    if (error) throw Error(error.message);
    if (id === 1) {
        send(undefined, 'initialized');
        list();
    } else if (id === 2) {
        if (result.data.length === 0) {
            if (active) setTimeout(list, 100);
            else listing = false;
        } else {
            if (result.data.length !== 1) throw Error('Run only one thread in the sample app-server.');
            thread = result.data[0].id;
            send(3, 'thread/resume', {threadId: thread, excludeTurns: true});
        }
    } else if (id === 3) {
        const {status} = result.thread;
        publish('observer/ready', {status: status.type, flags: status.activeFlags || []});
    }
};
ws.onclose = () => process.exit(1);
