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
      this.classList = { toggle() {} };
    }
    append(...children) { this.children.push(...children); }
    replaceChildren(...children) { this.children = children; }
    addEventListener() {}
    setAttribute() {}
    getContext() { return { fillRect() {}, fillText() {} }; }
  }
  const elements = new Map();
  const element = id => {
    if (!elements.has(id)) elements.set(id, new Element());
    return elements.get(id);
  };
  let source;
  class EventSource {
    constructor() { this.handlers = {}; source = this; }
    addEventListener(name, callback) { this.handlers[name] = callback; }
  }
  const requests = [];
  const context = vm.createContext({
    document: { getElementById: element, createElement: tag => new Element(tag), querySelectorAll: () => [] },
    EventSource,
    fetch: () => new Promise(resolve => requests.push(value => resolve({ ok: true, json: async () => value }))),
  });
  vm.runInContext(script + '\nglobalThis.client = { post, snapshot: () => state };', context);
  return {
    element, requests, client: context.client,
    open: () => source.onopen(),
    emit: snapshot => source.handlers.state({ data: JSON.stringify(snapshot) }),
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

const cases = { 'amount-banner': amountBanner, reconnect, 'proof-links': proofLinks };
assert.ok(cases[process.argv[2]], 'unknown dashboard regression');
const deadline = setTimeout(() => { console.error('Dashboard regression did not complete'); process.exitCode = 1; }, 3000);
Promise.resolve(cases[process.argv[2]]()).then(
  () => clearTimeout(deadline),
  error => { clearTimeout(deadline); console.error(error); process.exitCode = 1; },
);
