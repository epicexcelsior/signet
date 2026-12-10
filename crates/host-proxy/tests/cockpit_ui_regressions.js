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
    constructor() {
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
    document: { getElementById: element, createElement: () => new Element(), querySelectorAll: () => [] },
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
  h.emit(snapshot('server-a', 1, { prompt }));
  assert.equal(h.element('discrepancy').hidden, false);
  assert.equal(h.element('discrepancy-host').textContent, 'HOST CLAIMED: T0 SAFE');
  assert.equal(h.element('discrepancy-device').textContent, 'DABAO SILICON OVERRIDE: T3 ($45.00 · UnknownRecipient)');
  const quota = { ...prompt, amount_micro_usdc: 50_000, escalation_reason: 'CumulativeQuotaExceeded' };
  h.emit(snapshot('server-a', 2, { prompt: quota }));
  assert.equal(h.element('discrepancy-device').textContent, 'DABAO SILICON OVERRIDE: T3 ($0.05 · CumulativeQuotaExceeded)');
  assert.ok(!h.element('discrepancy-device').textContent.includes('$45.00'));
  h.emit(snapshot('server-a', 3, { receipt: quota }));
  assert.equal(h.element('discrepancy').hidden, false);
  assert.ok(h.element('discrepancy-device').textContent.includes('$0.05'));
  h.emit(snapshot('server-a', 4, { prompt: { ...quota, amount_micro_usdc: null } }));
  assert.equal(h.element('discrepancy').hidden, true);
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

const cases = { 'amount-banner': amountBanner, reconnect };
assert.ok(cases[process.argv[2]], 'unknown dashboard regression');
const deadline = setTimeout(() => { console.error('Dashboard regression did not complete'); process.exitCode = 1; }, 3000);
Promise.resolve(cases[process.argv[2]]()).then(
  () => clearTimeout(deadline),
  error => { clearTimeout(deadline); console.error(error); process.exitCode = 1; },
);
