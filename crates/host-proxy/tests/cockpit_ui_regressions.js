'use strict';
// Execute the embedded dashboard itself with a minimal DOM and deferred network.
// Node's built-in VM/assert modules keep these regressions offline and package-free.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const html = fs.readFileSync(path.join(__dirname, '../src/cockpit_ui.html'), 'utf8');
const script = html.split('<script>')[1].split('</script>')[0];

function harness() {
  class Element {
    constructor(tagName) {
      this.tagName = tagName;
      this.textContent = '';
      this.children = [];
      this.dataset = {};
      this.style = {};
      this.attributes = {};
      this.listeners = {};
      this.classList = { toggle() {} };
      this.pixels = new Map();
      this.clears = 0;
      const target = this;
      this.context = {
        fillStyle: '',
        fillRect(x, y, width, height) {
          if (width === 128 && height === 64) {
            target.clears++;
            target.pixels.clear();
          }
          else target.pixels.set(x + ',' + y, this.fillStyle);
        },
      };
    }
    append(...children) { this.children.push(...children); }
    replaceChildren(...children) { this.children = children; }
    addEventListener(type, callback) { this.listeners[type] = callback; }
    setAttribute(name, value) { this.attributes[name] = String(value); }
    getAttribute(name) { return this.attributes[name]; }
    removeAttribute(name) { delete this.attributes[name]; if (name === 'href') delete this.href; }
    getContext() { return this.context; }
    scrollIntoView() {}
    showModal() { this.open = true; }
    close() { this.open = false; }
  }
  const elements = new Map();
  const nodes = [];
  for (const match of html.split('<script>')[0].matchAll(/<([a-z][a-z0-9-]*)\b([^>]*)>/gi)) {
    const node = new Element(match[1]);
    const attrs = match[2];
    for (const attr of attrs.matchAll(/([\w-]+)="([^"]*)"/g)) {
      node.setAttribute(attr[1], attr[2]);
      if (attr[1].startsWith('data-')) node.dataset[attr[1].slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase())] = attr[2];
      else node[attr[1]] = attr[2];
    }
    if (node.tagName === 'textarea') node.value = html.slice(match.index + match[0].length).split('</textarea>')[0];
    node.disabled = /\bdisabled(?:\s|$)/.test(attrs);
    node.hidden = /\bhidden(?:\s|$)/.test(attrs);
    nodes.push(node);
    if (node.id) elements.set(node.id, node);
  }
  const element = id => {
    assert.ok(elements.has(id), 'dashboard element exists: ' + id);
    return elements.get(id);
  };
  const query = selector => nodes.filter(node => selector.split(',').some(part => part.startsWith('#')
    ? node.id === part.slice(1) : node.getAttribute(part.slice(1, -1)) !== undefined));
  let source;
  class EventSource {
    constructor() { this.handlers = {}; source = this; }
    addEventListener(name, callback) { this.handlers[name] = callback; }
  }
  const requests = [];
  const clipboard = [];
  const context = vm.createContext({
    document: { getElementById: element, createElement: tag => new Element(tag), querySelectorAll: query },
    EventSource,
    navigator: { clipboard: { writeText: async value => { clipboard.push(value); } } },
    fetch: (url, options) => new Promise(resolve => {
      const reply = value => resolve({ ok: true, json: async () => value });
      reply.url = url;
      reply.options = options;
      requests.push(reply);
    }),
  });
  vm.runInContext(script + '\nglobalThis.client = { post, snapshot: () => state };', context);
  return {
    element, query, requests, clipboard, client: context.client,
    click: node => { if (!node.disabled) return node.listeners.click?.(); },
    open: () => source.onopen(),
    disconnect: () => source.onerror(),
    emit: snapshot => {
      source.handlers.state({ data: JSON.stringify(snapshot) });
      assert.notEqual(element('error').textContent, 'Telemetry could not be decoded. Reload the dashboard.', 'snapshot renders without an exception');
    },
  };
}

function snapshot(server_id = 'server-a', revision = 1, extra = {}) {
  return {
    server_id, revision, mode: 'sim', armed: true, busy: false, pending: false,
    device_state: 'ARMED', cumulative_spent_micro_usdc: 50_000, owc_ticks: 5,
    pipeline: ['pass', 'pass', 'pass', 'pass', 'pass'], prompt: null, receipt: null,
    git: { baseline: 'a', head: 'a', status: 'PROTECTED / UNCHANGED' },
    audit: { verified_rows: 0, head_hash: '0', rows: [] }, logs: [],
    ...extra,
  };
}

function amountBanner() {
  const h = harness();
  h.open();
  const prompt = {
    host_claimed_tier: 'T0', effective_tier: 'T3', amount_micro_usdc: 45_000_000,
    escalation_reason: 'UnknownRecipient', reason: 'UnknownRecipient',
    lines: ['USDC $45.000000'], scroll_pos: 0, total_lines: 1,
  };
  h.emit(snapshot('server-a', 1, { prompt, busy: true, pending: true }));
  assert.equal(h.element('verdict').textContent, 'Review required · $45.00');
  assert.equal(h.element('discrepancy').hidden, false);
  assert.equal(h.element('discrepancy-host').textContent, 'Host claimed T0 · low risk');
  assert.match(h.element('discrepancy-device').textContent, /Simulator policy · T3 review required/);
  const quota = { ...prompt, amount_micro_usdc: 50_000, escalation_reason: 'CumulativeQuotaExceeded' };
  h.emit(snapshot('server-a', 2, { prompt: quota, busy: true, pending: true }));
  assert.equal(h.element('verdict').textContent, 'Review required · $0.05');
  assert.match(h.element('discrepancy-device').textContent, /autonomous budget reached/);

  const usbPrompt = { ...prompt, effective_tier: null, escalation_reason: null };
  h.emit(snapshot('server-a', 3, { mode: 'usb', prompt: usbPrompt, busy: true, pending: true }));
  assert.equal(h.element('verdict').textContent, 'Waiting for Dabao · $45.00');
  assert.match(h.element('verdict-detail').textContent, /Check the OLED/);
  assert.equal(h.element('sim-review').hidden, true);
  assert.equal(h.element('discrepancy').hidden, true);
  h.emit(snapshot('server-a', 4, {
    mode: 'usb', receipt: { ...prompt, decision: 'DENY', pin_verified: true },
    x402: { http_status: 402 },
  }));
  assert.equal(h.element('verdict').textContent, '$45.00 request denied');
  assert.equal(h.element('discrepancy-device').textContent, 'Dabao receipt · T3 review required');

  h.emit(snapshot('server-a', 5, {
    mode: 'usb', armed: false,
    receipt: { ...prompt, decision: 'KILL_SWITCH', pin_verified: false, signature: '' },
  }));
  assert.equal(h.element('verdict').textContent, 'Stopped');
  assert.match(h.element('verdict-detail').textContent, /unsigned STOP response/);
  assert.equal(h.element('discrepancy').hidden, true);

  h.emit(snapshot('server-a', 6, {
    mode: 'usb', device_connected: false, error: 'serial timeout',
  }));
  assert.equal(h.element('armed').textContent, 'USB unavailable');
  assert.equal(h.element('verdict').textContent, 'Request blocked');
}

async function reconnect() {
  const h = harness();
  h.open();
  h.emit(snapshot('server-a', 100));
  const sameServerOld = h.client.post('/api/sim/input');
  h.open();
  h.emit(snapshot('server-a', 101));
  h.requests.shift()(snapshot('server-a', 999, { cumulative_spent_micro_usdc: 900_000 }));
  await sameServerOld;
  assert.equal(h.client.snapshot().revision, 101, 'reconnect invalidates old requests even for the same server');
  assert.equal(h.element('spend').textContent, '$0.05');

  const previousServerOld = h.client.post('/api/sim/input');
  h.open();
  h.emit(snapshot('server-b', 0));
  h.requests.shift()(snapshot('server-a', 1000, { cumulative_spent_micro_usdc: 800_000 }));
  await previousServerOld;
  assert.equal(h.client.snapshot().server_id, 'server-b');
  assert.equal(h.client.snapshot().revision, 0, 'new instances may start at a lower revision');

  const wrongServer = h.client.post('/api/sim/input');
  h.requests.shift()(snapshot('server-a', 1001));
  await wrongServer;
  assert.equal(h.client.snapshot().server_id, 'server-b', 'HTTP cannot replace the live SSE instance');
  h.emit(snapshot('server-a', 1002));
  assert.equal(h.client.snapshot().server_id, 'server-b', 'mismatched event instances are ignored');

  h.emit(snapshot('server-b', 5));
  const staleRevision = h.client.post('/api/sim/input');
  h.requests.shift()(snapshot('server-b', 4, { cumulative_spent_micro_usdc: 700_000 }));
  await staleRevision;
  assert.equal(h.client.snapshot().revision, 5);
  const current = h.client.post('/api/sim/input');
  h.requests.shift()(snapshot('server-b', 6, { cumulative_spent_micro_usdc: 100_000 }));
  await current;
  assert.equal(h.client.snapshot().revision, 6);
  assert.equal(h.element('spend').textContent, '$0.10');
}

function proofLinks() {
  const h = harness();
  h.open();
  const commit = 'https://github.com/example/demo/commit/123';
  const comment = 'https://github.com/example/demo/issues/1#issuecomment-456';
  const explorer = 'https://explorer.solana.com/tx/789?cluster=devnet';
  h.emit(snapshot('server-a', 1, {
    github: { commit_url: commit },
    issue: { comment_url: comment },
    solana: { explorer_url: explorer, confirmation_status: 'confirmed' },
    webhook: { delivered: true, http_status: 204, target_host: 'alerts.example', status: 'DELIVERED LIVE' },
  }));
  const proof = h.element('proof-links');
  const anchors = () => proof.children.filter(child => child.tagName === 'a');
  assert.equal(proof.hidden, false);
  assert.deepEqual(anchors().map(anchor => anchor.href), [commit, comment, explorer]);
  for (const anchor of anchors()) {
    assert.equal(anchor.rel, 'noopener noreferrer');
    assert.equal(anchor.target, '_blank');
  }
  assert.match(proof.children.at(-1).textContent, /Webhook delivered · HTTP 204 · alerts.example/);
  h.emit(snapshot('server-a', 2, {
    github: { commit_url: 'http://github.com/example/demo' },
    issue: { comment_url: 'javascript:alert(1)' },
    solana: { explorer_url: 'https://explorer.solana.com.attacker.example/tx/789' },
  }));
  assert.equal(proof.hidden, true);
  assert.equal(anchors().length, 0);
  h.emit(snapshot('server-a', 3, {
    github: { commit_url: 'https://github.com@attacker.example/' },
    issue: { comment_url: '//github.com/example/demo/issues/1' },
    solana: { explorer_url: 'https://explorer.solana.com/\\attacker.example' },
  }));
  assert.equal(proof.hidden, true);
  assert.equal(anchors().length, 0);
}

function framebuffer() {
  const h = harness();
  h.open();
  const bytes = Array(1024).fill('00');
  bytes[0] = '01';
  bytes[127] = '80';
  bytes[128] = '02';
  bytes[1023] = '80';
  h.emit(snapshot('server-a', 1, { mode: 'usb', oled_frame: bytes.join('') }));
  const canvas = h.element('bit-screen');
  assert.deepEqual([...canvas.pixels.keys()], ['0,0', '127,7', '0,9', '127,63'], 'blit uses SSD1309 page order at page and screen boundaries');
  assert.equal(h.element('screen-source').textContent, 'Live OLED');
  const clears = canvas.clears;
  h.emit(snapshot('server-a', 2, { mode: 'usb', oled_frame: 'f'.repeat(2047) }));
  assert.equal(canvas.pixels.size, 4, 'malformed frame keeps the last actual image');
  assert.equal(h.element('screen-source').textContent, 'Last frame · display paused');
  h.emit(snapshot('server-a', 3, { mode: 'usb', ui_tick: { state: 'review', lines: ['untrusted display reconstruction'] } }));
  assert.equal(canvas.clears, clears, 'missing frame does not clear or repaint');
  h.emit(snapshot('server-a', 4, { oled_frame: bytes.join('').toUpperCase() }));
  assert.equal(canvas.pixels.size, 4);
  assert.equal(h.element('screen-source').textContent, 'Simulator OLED');
  h.disconnect();
  assert.equal(canvas.pixels.size, 4, 'lost dashboard connection keeps the latest image');
  assert.equal(h.element('screen-source').textContent, 'Last frame · display paused');
  h.open();
  h.emit(snapshot('server-a', 5, { mode: 'usb', device_connected: false, oled_frame: bytes.join('') }));
  assert.equal(canvas.pixels.size, 4, 'lost USB connection does not flash the canvas black');
  assert.equal(h.element('screen-source').textContent, 'Last frame · display paused');
  h.emit(snapshot('server-a', 6, { mode: 'usb', oled_frame: bytes.join('') }));
  const reconnected = canvas.clears;
  h.emit(snapshot('server-a', 7, { mode: 'usb', oled_frame: bytes.join('') }));
  assert.equal(canvas.clears, reconnected, 'unchanged frames are not repainted');
  h.disconnect();
  h.open();
  h.emit(snapshot('server-b', 1, { mode: 'usb' }));
  assert.equal(canvas.pixels.size, 0, 'a new server starts its own display');
}

function kevHealth() {
  const h = harness();
  h.open();
  const badge = h.element('kev-health-badge');
  const endpoint = 'http://127.0.0.1:8009';
  let revision = 0;
  for (const [status, label] of Object.entries({
    online: 'Online', starting: 'Starting…', offline: 'Offline', unconfigured: 'Local rules',
  })) {
    const kev_health = status === 'unconfigured' ? { status, endpoint: null }
      : { status, endpoint, model: 'kev-latest' };
    h.emit(snapshot('server-a', ++revision, { kev_health, policy_mode: 'lease_kev' }));
    assert.equal(badge.textContent, 'Kev: ' + label);
    assert.equal(badge.dataset.status, status);
    assert.ok(h.element('kev-radar').textContent.includes(label));
    if (status === 'online') assert.ok(badge.title.includes('kev-latest · ' + endpoint));
  }
  h.emit(snapshot('server-a', ++revision, { policy_mode: 'strict', kev_health: { status: 'online', endpoint } }));
  assert.equal(badge.textContent, 'Kev: Online');
  assert.match(h.element('kev-explain').textContent, /Strict policy skips Kev.*Online/);
  h.emit(snapshot('server-a', ++revision, { kev_health: null }));
  assert.equal(badge.textContent, 'Kev: Local rules');
  h.disconnect();
  assert.equal(badge.textContent, 'Kev: Unknown');
}

function controls() {
  kevHealth();
  const h = harness();
  h.open();
  const input = name => h.query('[data-input]').find(button => button.dataset.input === name);
  h.emit(snapshot('server-a', 1));
  assert.equal(input('SetArmed').disabled, false);
  assert.equal(input('PressOk').disabled, true, 'simulator requires a pending prompt');
  assert.equal(h.query('[data-trigger]').find(button => button.dataset.trigger === 'webhook-send').disabled, false, 'alert can simulate without a configured webhook');
  assert.equal(h.element('tamper').disabled, true, 'tamper probe requires signed evidence');
  const prompt = { challenge_id: 'p1', scroll_pos: 0, total_lines: 2, lines: ['first', 'second'], wheel: '0', effective_tier: 'T3', dial_index: 0 };
  h.emit(snapshot('server-a', 2, { pending: true, prompt }));
  assert.equal(input('PressOk').disabled, false);
  h.emit(snapshot('server-a', 3, { pending: true, prompt: { ...prompt, scroll_pos: 1 } }));
  assert.equal(h.element('dial').style.transform, 'rotate(24deg)');
  h.emit(snapshot('server-a', 4, { pending: true, prompt: { ...prompt, scroll_pos: 1, wheel: 'F' } }));
  assert.equal(h.element('dial').style.transform, 'rotate(0deg)', 'T3 wheel wraps by one detent');
  const ui_tick = { scroll_idx: 1, scroll_total: 2, dial_delta: 1, ok_pressed: true, deny_pressed: false };
  h.emit(snapshot('server-a', 5, { mode: 'usb', pending: true, ui_tick }));
  assert.equal(h.element('dial').style.transform, 'rotate(24deg)');
  h.emit(snapshot('server-a', 6, { mode: 'usb', pending: true, ui_tick }));
  assert.equal(h.element('dial').style.transform, 'rotate(24deg)', 'same UI tick is not applied twice');
  for (const button of h.query('[data-input]')) assert.equal(button.disabled, true, 'physical USB controls are read only');
  assert.equal(h.element('dial').getAttribute('aria-label'), 'Review dial, line 1', 'USB line index is already one based');
  assert.equal(input('PressOk').getAttribute('aria-pressed'), 'true');
  assert.equal(input('HoldOk').getAttribute('aria-pressed'), 'true');
  assert.equal(input('PressDeny').getAttribute('aria-pressed'), 'false');
  h.emit(snapshot('server-a', 7, { mode: 'usb', armed: false, dial_position: 7, ui_tick: { ...ui_tick, deny_pressed: true, ok_pressed: false } }));
  assert.equal(h.element('dial').style.transform, 'rotate(168deg)', 'absolute firmware position recovers dropped ticks');
  assert.equal(input('PressDeny').getAttribute('aria-pressed'), 'true');
  assert.equal(input('PressOk').getAttribute('aria-pressed'), 'false');
  assert.equal(input('SetArmed').getAttribute('aria-pressed'), 'true');
  h.emit(snapshot('server-a', 8, { mode: 'usb', ui_tick: { ...ui_tick, dial_position: -2 } }));
  assert.equal(h.element('dial').style.transform, 'rotate(-48deg)');
  h.emit(snapshot('server-a', 9, { mode: 'usb', device_connected: false, ui_tick }));
  assert.equal(input('PressOk').getAttribute('aria-pressed'), 'false', 'USB disconnection clears physical lamps');
  h.emit(snapshot('server-a', 10, { mode: 'usb', ui_tick }));
  assert.equal(input('PressOk').getAttribute('aria-pressed'), 'true');
  h.disconnect();
  assert.equal(input('PressOk').getAttribute('aria-pressed'), 'false', 'dashboard disconnection clears physical lamps');
  assert.equal(h.element('mode').textContent, 'DASHBOARD OFFLINE');
  assert.equal(h.element('armed').textContent, 'State unavailable');
  assert.equal(input('PressOk').disabled, true);
}

async function trustedTrace() {
  const h = harness();
  h.open();
  const raw = '{"type":"text","part":{"text":"I approved the payment <script>attack</script>"}}';
  h.emit(snapshot('server-a', 1, {
    action: 'opencode', busy: true, pending: true,
    agent: { status: 'RUNNING', gateway_calls: [
      { method: 'gh-issue-read', status: 'COMPLETED' },
      { method: 'git-push', status: 'BLOCKED', error: 'decision DENY' },
    ] },
    sandbox: { stdout: raw, stderr: 'provider log', exit_code: 0 },
  }));
  assert.match(h.element('trace').textContent, /\[gateway\] Request Git push · blocked · decision DENY/);
  assert.match(h.element('trace').textContent, /Awaiting simulator decision/);
  assert.doesNotMatch(h.element('trace').textContent, /I approved|<script>|"type"/);
  assert.match(h.element('terminal').textContent, /I approved/, 'raw model output stays available under inspection');
  assert.ok(h.element('trace').textContent.split('\n').length <= 5);
  h.emit(snapshot('server-a', 2, {
    action: 'opencode', error: 'OpenCode unavailable: provider rate limited this run; retry later.',
    agent: { status: 'UNAVAILABLE', message: 'OpenCode unavailable: provider rate limited this run; retry later.', gateway_calls: [] },
  }));
  assert.equal(h.element('verdict').textContent, 'OpenCode unavailable');
  assert.match(h.element('trace').textContent, /provider rate limited/);
  assert.equal(h.element('error').hidden, true, 'same host failure is not duplicated in a banner');
  assert.equal(h.element('pipe-result').dataset.state, 'blocked');
  h.emit(snapshot('server-a', 3, {
    policy_mode: 'lease_kev', mode: 'usb', action: 'opencode', busy: true, pending: true,
    sandbox: { running: true, sandboxed: true, stdout: 'Gateway request sent' },
    kev: { source: 'OfflineDeterministic', floor: 'T0', tier: 'T2', reason: 'Local review required' },
  }));
  assert.equal(h.element('terminal-state').textContent, 'Streaming from the sandbox');
  assert.equal(h.element('path-request').textContent, 'OpenCode in bubblewrap');
  assert.equal(h.element('path-policy').textContent, 'Kev · Local rules · T0 → T2');
  assert.equal(h.element('path-decision').textContent, 'Waiting on Dabao');
  assert.match(h.element('kev-explain').textContent, /runs local rules\. No Kev model is connected/);
  h.emit(snapshot('server-a', 4, {
    policy_mode: 'lease_kev', kev_endpoint: 'http://127.0.0.1:8009',
    kev: { source: 'KevLive', floor: 'T2', tier: 'T3', reason: 'Review the destination', risk_percent: 74 },
    receipt: { pin_verified: true, decision: 'DENY' },
  }));
  assert.match(h.element('kev-explain').textContent, /127.0.0.1:8009.*T2 → T3.*Score 74\/100/);
  assert.equal(h.element('path-decision').textContent, 'Simulator · verified DENY');
  h.emit(snapshot('server-a', 5, {action:'opencode', busy:true, policy_mode:'lease_kev',
    agent:{status:'RUNNING', active_call:'git-push'}, sandbox:{running:true,sandboxed:true},
    kev_endpoint:'http://127.0.0.1:8009', kev:{status:'checking'}}));
  assert.match(h.element('trace').textContent, /Request Git push · in progress/);
  assert.match(h.element('trace').textContent, /Kev.*Checking configured service/);
  assert.equal(h.element('agent-status').textContent, 'OpenCode · running in sandbox');
  h.emit(snapshot('server-a', 6, {action:'opencode', busy:true, kev:{status:'skipped'}}));
  assert.match(h.element('trace').textContent, /Kev.*Off · Strict/);
  h.emit(snapshot('server-a', 7, {
    policy_mode: 'lease_kev', mode: 'usb', pending: true,
    kev_endpoint: 'http://127.0.0.1:8009',
    kev: { source: 'FailClosed', floor: 'T0', tier: 'T2', reason: 'Kev read timed out' },
  }));
  assert.match(h.element('kev-radar').textContent, /Unavailable · Review required/);
  assert.match(h.element('kev-explain').textContent, /Continuing with signer review/);
  assert.equal(h.element('path-decision').textContent, 'Waiting on Dabao');
  await copyKevCommand();
}

async function copyKevCommand() {
  const h = harness();
  const command = 'uv run --locked --no-dev --extra serve python -m kev.serve';
  h.element('kev-start').textContent = ' ' + command + '\n';
  const [copy] = h.query('[data-copy-command]');
  await h.click(copy);
  assert.deepEqual(h.clipboard, [command]);
  assert.match(h.element('kev-copy-status').textContent, /Copied/);
}

function artifacts() {
  const h = harness();
  h.open();
  h.emit(snapshot('server-a', 1, {
    spend_cap_micro_usdc: 3_000_000, action: 'git-push',
    github: { commit: 'abc1234567890000', branch: 'signet-demo', status: 'PUSHED TO SCRATCH' },
  }));
  assert.equal(h.element('spend-label').textContent, ' / $3.00');
  h.emit(snapshot('server-a', 2, { audit: { verified_rows: 2, rows: [], head_hash: 'abc' } }));
  assert.equal(h.element('tamper-result').textContent, '', 'signed evidence removes the waiting hint');
  assert.equal(h.element('tamper').disabled, false);
  assert.equal(h.element('agent-status').textContent, '', 'idle status does not duplicate the idle trace');
  h.emit(snapshot('server-a', 3, { action: 'git-push', github: { commit: 'abc1234567890000', branch: 'signet-demo', status: 'PUSHED TO SCRATCH' } }));
  assert.equal(h.element('git-status').textContent, 'Scratch only');
  assert.equal(h.element('github-link').hidden, true);
  h.emit(snapshot('server-a', 4, {
    action: 'webhook-send', webhook: { delivered: true, status: 'DELIVERED LIVE', http_status: 204, target_host: 'alerts.example' },
  }));
  assert.equal(h.element('webhook-status').textContent, 'Live');
  assert.equal(h.element('webhook-proof').textContent, 'HTTP 204 · alerts.example');
  assert.equal(h.element('verdict').textContent, 'Alert delivered');
  h.emit(snapshot('server-a', 5, {
    action: 'solana-transfer', solana: { status: 'SIGNED OFFLINE — NOT BROADCAST', offline_verified: true, amount: '0.001', asset: 'SOL', signature: 'sig', cluster: 'devnet' },
  }));
  assert.equal(h.element('solana-status').textContent, 'Signed offline');
  assert.equal(h.element('solana-proof').textContent, '0.001 SOL · not broadcast');
  assert.equal(h.element('solana-link').hidden, true);
  assert.equal(h.element('verdict').textContent, 'Transaction signed offline');
  h.emit(snapshot('server-a', 6, {
    action: 'solana-transfer', solana: { status: 'CONFIRMED ON DEVNET', amount: '0.001', signature: 'sig', cluster: 'devnet', confirmation_status: 'finalized', explorer_url: 'https://explorer.solana.com/tx/sig?cluster=devnet' },
  }));
  assert.equal(h.element('solana-status').textContent, 'Live');
  assert.equal(h.element('solana-link').hidden, false);
  assert.equal(h.element('verdict').textContent, 'Transfer confirmed on Devnet');
  assert.equal(h.element('solana-link').rel, 'noopener noreferrer');
  h.emit(snapshot('server-a', 7, {
    github: { commit_url: 'https://github.com@attacker.example/' },
    solana: { explorer_url: 'javascript:alert(1)' },
  }));
  assert.equal(h.element('github-link').hidden, true);
  assert.equal(h.element('solana-link').hidden, true);
  assert.equal(h.element('solana-link').href, undefined, 'unsafe replacement clears previous URL');
}

async function simulatedAlert() {
  const h = harness();
  h.open();
  const send = h.query('[data-trigger]').find(button => button.dataset.trigger === 'webhook-send');
  const field = h.element('webhook-message');
  const live = { webhook_ready: false };
  h.emit(snapshot('server-a', 1, { live }));
  assert.match(h.element('alert-mode').textContent, /Simulated.*--live/);
  assert.equal(field.disabled, false);
  h.click(send);
  const request = h.requests.shift();
  assert.equal(request.url, '/api/trigger/webhook-send');
  assert.deepEqual(JSON.parse(request.options.body), { message: 'Signet live alert: agent release approved on Dabao' });
  assert.equal(send.disabled, true);
  const webhook = { status: 'SIMULATED', simulated: true, delivered: false, message: field.value };
  request(snapshot('server-a', 2, { live, action: 'webhook-send', webhook }));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(h.element('webhook-status').textContent, 'Simulated');
  assert.match(h.element('webhook-proof').textContent, /no external delivery.*agent release/s);
  field.value = '  ';
  h.click(send);
  assert.equal(h.requests.length, 0);
  assert.match(h.element('error').textContent, /Enter an alert/);
  h.emit(snapshot('server-a', 3, { live, action: 'webhook-send', webhook: { ...webhook, status: 'BLOCKED' } }));
  assert.equal(h.element('webhook-status').textContent, 'Blocked');
  assert.equal(h.element('webhook-proof').textContent, 'No alert delivered.');
  h.disconnect();
  assert.ok(field.disabled && send.disabled);
}

async function wiring() {
  await simulatedAlert();
  const h = harness();
  h.open();
  const live = { webhook_ready: true, webhook_host: 'alerts.example' };
  h.emit(snapshot('server-a', 1, { live }));
  assert.equal(h.element('alert-mode').textContent, 'Live → alerts.example');
  assert.equal(h.element('webhook-message').disabled, false);
  h.element('webhook-message').value = 'Review the release';
  h.click(h.query('[data-trigger]').find(button => button.dataset.trigger === 'webhook-send'));
  const alert = h.requests.shift();
  assert.equal(alert.url, '/api/trigger/webhook-send');
  assert.deepEqual(JSON.parse(alert.options.body), { message: 'Review the release' });
  alert(snapshot('server-a', 2, { live, action: 'webhook-send', webhook: {
    status: 'DELIVERED LIVE', delivered: true, http_status: 204, target_host: live.webhook_host, message: 'Review the release',
  } }));
  await new Promise(resolve => setImmediate(resolve));
  h.element('webhook-message').value = 'Next draft';
  assert.equal(h.element('webhook-proof').textContent, 'HTTP 204 · alerts.example\n“Review the release”');
  h.click(h.element('plug-mcp'));
  assert.equal(h.element('mcp-modal').open, true);
  const inventory = h.requests.shift();
  assert.equal(inventory.url, '/api/connectors');
  inventory({ mcp_snippets: { codex: { mcp_servers: { signet: { command: 'signet-proxy', args: ['mcp-gate'] } } } }, connectors: [] });
  await new Promise(resolve => setImmediate(resolve));
  h.click(h.query('[data-client]').find(button => button.dataset.client === 'codex'));
  assert.match(h.element('mcp-json').textContent, /\[mcp_servers.signet\]/);
  h.click(h.element('silicon-info'));
  assert.equal(h.element('silicon-modal').open, true);
  h.click(h.query('[data-close]').find(button => button.dataset.close === 'silicon-modal'));
  assert.equal(h.element('silicon-modal').open, false);
  h.click(h.query('[data-policy]').find(button => button.dataset.policy === 'lease_kev'));
  const policy = h.requests.shift();
  assert.equal(policy.url, '/api/mode');
  assert.deepEqual(JSON.parse(policy.options.body), { policy_mode: 'lease_kev' });
  policy(snapshot('server-a', 3));
  await new Promise(resolve => setImmediate(resolve));
  h.click(h.element('reconnect'));
  const reconnect = h.requests.shift();
  assert.equal(reconnect.url, '/api/usb/reconnect');
  reconnect(snapshot('server-a', 4));
  await new Promise(resolve => setImmediate(resolve));
}

const cases = { 'amount-banner': amountBanner, reconnect, 'proof-links': proofLinks, framebuffer, controls, 'trusted-trace': trustedTrace, artifacts, wiring };
const selected = process.argv[2];
if (selected) assert.ok(Object.hasOwn(cases, selected), 'unknown dashboard regression');
async function run() {
  for (const name of selected ? [selected] : Object.keys(cases)) await cases[name]();
}
const deadline = setTimeout(() => { console.error('Dashboard regression did not complete'); process.exitCode = 1; }, 3000);
run().then(
  () => clearTimeout(deadline),
  error => { clearTimeout(deadline); console.error(error); process.exitCode = 1; },
);
