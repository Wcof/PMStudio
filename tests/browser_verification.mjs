import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { runBrowserVerification } from '../.agents/skills/pm-studio/scripts/verify-browser.mjs';

const hash = text => createHash('sha256').update(text).digest('hex');
const equal = (id, pointer, value) => ({ id, pointer, operator: 'equal', operand: { kind: 'literal', value } });
const same = (id, pointer, other) => ({ id, pointer, operator: 'equal', operand: { kind: 'observation', pointer: other } });
const click = selector => ({ action: 'click', selector });
const observe = id => ({ action: 'observe', id, selector: '#result', storage_key: 'fixture' });
const fill = (selector, value) => ({ action: 'fill', selector, value });

// Small independent product fixture. Faults change product behaviour, not assertions or the runner.
function product(fault) {
  return `<!doctype html><meta charset="utf-8"><style>body{min-width:${fault === 'layout' ? 2100 : fault === 'mobile-good' ? 0 : 700}px}pre{white-space:pre-wrap;overflow-wrap:anywhere}</style>
<input id="name"><button id="create">Create</button><button id="key">Generate key</button>
<button id="submit">Submit</button><button id="role">Switch role</button><input id="reason">
<button id="reject">Reject</button><button id="approve">Approve</button><button id="disable">Disable</button><button id="use-key">Use key</button>
<input id="credential"><button id="call">Call</button><button id="export">Export</button>
<p id="result">ready</p><a id="return" href="app.html">Return</a><pre id="example"></pre>
<button id="start-window">Start window</button><button id="retry">Retry</button>
<script>
const fault=${JSON.stringify(fault)};
let s=JSON.parse(localStorage.getItem('fixture') || '{"app":null,"role":"developer","calls":0,"logs":[],"reason":""}');
function result(text){document.querySelector('#result').textContent=text;document.querySelector('#result').dataset.appId=s.app?.id || '';localStorage.setItem('fixture',JSON.stringify(s));}
document.querySelector('#create').onclick=()=>{s.app={id:'app-'+Date.now(),name:document.querySelector('#name').value,status:'draft',key:null,enabled:false,scope:fault==='scope'?'events:read':'events:write'};result('created');if(fault==='route')location.href='old.html';};
document.querySelector('#start-window').onclick=()=>{s.blockedUntil=Date.now()+30000;result('429');};
document.querySelector('#retry').onclick=()=>result(fault==='time'||Date.now()<s.blockedUntil?'429':'200');
document.querySelector('#key').onclick=()=>{s.app.key='key-'+s.app.id;s.app.enabled=true;document.querySelector('#credential').value=s.app.key;result('key-created');};
document.querySelector('#submit').onclick=()=>{s.app.status='pending';result('submitted');};
document.querySelector('#role').onclick=()=>{s.role=s.role==='developer'?'operator':'developer';result(s.role);};
document.querySelector('#reject').onclick=()=>{const r=document.querySelector('#reason').value;if(s.role!=='operator'||(!r&&fault!=='review'))return result('rejected-input');s.app.status='rejected';s.reason=r;result('rejected');};
document.querySelector('#approve').onclick=()=>{if(s.role!=='operator'&&fault!=='role')return result('forbidden');s.app.status='live';result('approved');};
document.querySelector('#disable').onclick=()=>{s.app.enabled=false;result('disabled');};
document.querySelector('#use-key').onclick=()=>{document.querySelector('#credential').value=s.app.key;};
document.querySelector('#call').onclick=()=>{const k=document.querySelector('#credential').value;if(fault!=='auth'&&(!s.app.enabled||k!==s.app.key||s.app.status!=='live'||s.app.scope!=='events:write'))return result('denied');if(fault!=='meter'){s.calls++;s.logs.push({app_id:s.app.id,status:201});}result('201');};
document.querySelector('#export').onclick=()=>{if(fault==='export')return result('exported');const csv='app_id,calls\\n'+s.app.id+','+s.calls+'\\n';const url=URL.createObjectURL(new Blob([csv],{type:'text/csv'}));const a=document.createElement('a');a.href=url;a.download='usage.csv';a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);};
result('ready');
document.querySelector('#example').textContent=${JSON.stringify(fault === 'example' ? 'curl -X POST https://api.example.com/events -H "Authorization: Bearer demo"' : `curl -X POST https://api.example.com/events -H 'Authorization: Bearer demo' -H 'Content-Type: application/json' -d '{"event_type":"created","payload":{"id":"1"}}'`)};
</script>`;
}

const onboarding = [{ action: 'open', page: 'app' }, fill('#name', 'Independent app'), click('#create'), observe('created'), click('#key'), click('#submit')];
const approve = [click('#role'), click('#approve')];
const cases = [
  {
    id: 'lifecycle', check: 'browser_interaction',
    steps: [...onboarding, click('#approve'), observe('forbidden'), click('#role'), click('#reject'), observe('missing-reason'), fill('#reason', 'Missing callback'), click('#reject'), observe('rejected'), click('#role'), click('#submit'), ...approve, observe('approved'), click('#return'), { action: 'wait_for', selector: '#create' }, { action: 'reload' }, observe('returned')],
    assertions: [equal('no-escalation', '/forbidden/text', 'forbidden'), equal('reason-required', '/missing-reason/storage/app/status', 'pending'), equal('reason-saved', '/rejected/storage/reason', 'Missing callback'), equal('live', '/approved/storage/app/status', 'live'), same('same-id', '/created/storage/app/id', '/returned/storage/app/id')],
  },
  {
    id: 'auth-and-meter', check: 'browser_interaction',
    steps: [...onboarding, ...approve, observe('before'), click('#call'), observe('success'), fill('#credential', 'unknown'), click('#call'), observe('unknown'), click('#use-key'), click('#disable'), click('#call'), observe('disabled')],
    assertions: [equal('scope', '/before/storage/app/scope', 'events:write'), equal('success', '/success/text', '201'), equal('count', '/success/storage/calls', 1), same('log-owner', '/success/storage/logs/0/app_id', '/before/storage/app/id'), equal('unknown-denied', '/unknown/text', 'denied'), equal('disabled-denied', '/disabled/text', 'denied'), equal('failures-not-billed', '/disabled/storage/calls', 1)],
  },
  {
    id: 'export', check: 'browser_interaction', steps: [...onboarding, ...approve, click('#call'), { action: 'download', id: 'csv', selector: '#export' }],
    assertions: [equal('filename', '/csv/filename', 'usage.csv'), { id: 'rows', pointer: '/csv/text', operator: 'contains', operand: { kind: 'literal', value: ',1\n' } }],
  },
  {
    id: 'example', check: 'browser_interaction', steps: [{ action: 'open', page: 'app' }, { action: 'request_example', id: 'request', selector: '#example', language: 'curl' }],
    assertions: [equal('method', '/request/method', 'POST'), equal('event-type', '/request/body/event_type', 'created'), equal('payload', '/request/body/payload/id', '1')],
  },
];

const timeCase = { id: 'window', check: 'browser_interaction', steps: [
    { action: 'open', page: 'app' }, click('#start-window'), observe('blocked'),
    { action: 'advance_time', milliseconds: 29000 }, click('#retry'), observe('before'),
    { action: 'advance_time', milliseconds: 1000 }, click('#retry'), observe('boundary'),
    { action: 'advance_time', milliseconds: 1000 }, click('#retry'), observe('after'),
  ], assertions: [equal('blocked', '/blocked/text', '429'), equal('before', '/before/text', '429'), equal('boundary', '/boundary/text', '200'), equal('after', '/after/text', '200')] };

async function runFixture(fault, selectedCases, { check = 'browser_interaction', viewports = [{ id: 'desktop', width: 1920, height: 1080, source_ref: null }] } = {}) {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'pm-studio-browser-'));
  try {
    await fs.mkdir(path.join(root, 'pm/artifacts'), { recursive: true });
    const html = product(fault);
    await fs.writeFile(path.join(root, 'pm/artifacts/app.html'), html);
    const manifest = { schema_version: 3, verification_digest: hash('isolated-runner-fixture'), id: 'product', kind: 'prototype', path: 'pm/artifacts/app.html', artifact_digest: hash(html), file_digests: { 'pm/artifacts/app.html': hash(html) }, prototype_pages: { app: 'pm/artifacts/app.html' }, prototype_plan: { pages: [{ id: 'app' }], viewports }, verification_cases: selectedCases.map(c => ({ ...c, expected: Object.fromEntries(c.assertions.map(a => [a.id, true])) })) };
    await fs.writeFile(path.join(root, 'manifest.json'), JSON.stringify(manifest));
    const result = await runBrowserVerification({ root, manifestPath: 'manifest.json', outputDir: 'pm/artifacts/run', check, playwrightModule: process.env.PM_STUDIO_PLAYWRIGHT, channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    const report = JSON.parse(await fs.readFile(path.join(root, result.report.evidence[0])));
    return { ...result, reportData: report };
  } finally { await fs.rm(root, { recursive: true, force: true }); }
}

test('a registered observation captures the actual input and keyboard focus in the viewport', async () => {
  const result = await runFixture('', [{ id: 'focus', check: 'browser_interaction', steps: [
    { action: 'open', page: 'app', fixed_time_ms: 1797138900000, timezone_id: 'Asia/Shanghai' },
    fill('#name', '预约'), { action: 'observe', id: 'field', selector: '#name', screenshot: true },
  ], assertions: [equal('value', '/field/value', '预约'), equal('visible', '/field/in_viewport', true),
    equal('focus', '/field/focused', true), equal('usable', '/field/enabled', true),
    equal('image', '/field/screenshot', 'pm/artifacts/run/focus-field.png')] }]);
  assert.equal(result.report.status, 'passed', JSON.stringify(result));
});

test('a real same-object journey covers roles, review recovery, credentials, metering and export', async () => {
  const result = await runFixture('', cases);
  assert.equal(result.report.status, 'passed', JSON.stringify(result));
  assert.deepEqual(result.failures, []);
});

test('a mismatch with no execution error points to evidence without echoing captured content', async () => {
  const result = await runFixture('', [{ id: 'draft', check: 'browser_interaction', steps: [
    { action: 'open', page: 'app' }, fill('#name', 'private draft'), { action: 'observe', id: 'field', selector: '#name' },
  ], assertions: [equal('visible', '/field/visible', true), equal('saved', '/field/value', 'private expectation')] }]);
  assert.equal(result.report.status, 'failed');
  assert.deepEqual(result.errors[0].errors, []);
  assert.deepEqual(result.failures, [{ case_id: 'draft', assertion_id: 'saved', pointer: '/field/value',
    operator: 'equal', expected: true, actual: false, evidence: 'pm/artifacts/run/draft.observations.json' }]);
});

test('registered CLI contracts accept browser observations and reject relabelled failures', async () => {
  const binary = path.resolve(process.env.PM_STUDIO_BIN || 'target/debug/pm-studio');
  for (const fault of ['', 'auth']) {
    const root = await fs.mkdtemp(path.join(os.tmpdir(), 'pm-studio-integrated-'));
    try {
      const call = (tool, input) => JSON.parse(execFileSync(binary, ['--root', root, 'call', tool, '--input', '-'], { input: JSON.stringify(input), encoding: 'utf8', stdio: 'pipe' }));
      let operation = 0;
      const write = (tool, input) => call(tool, { operation_id: `op-${++operation}`, expected_revision: call('project_open', {}).revision, input });
      call('project_open', { initialize: { schema_version: 1, id: 'test', name: 'Browser integration', mode: 'demo', data_root: 'pm', personal_roots: [] } });
      call('changes_prepare', { operation_id: 'prepare', expected_revision: call('project_open', {}).revision, reason: 'Independent browser acceptance', records: [{ schema_version: 1, id: 'user', title: 'Auth contract', kind: 'source', status: 'proposed', source_refs: [], relations: [], rationale: '', revisit_when: null, source: { kind: 'user_statement', locator: 'test/user', captured_at: '2026-12-05', published_at: null, access_status: 'obtained' }, body: 'Unknown and disabled keys must fail; a successful call increments the same app usage once.' }], artifacts: [{ path: 'pm/artifacts/app.html', content: product(fault) }] });
      write('changes_apply', { id: 'prepare' });
      const businessCases = [...cases, timeCase].map(c => ({ ...c, procedure: `Execute ${c.id} through the UI`, covers: ['journey:lifecycle', 'rule:auth'], expected: Object.fromEntries(c.assertions.map(a => [a.id, true])) }));
      const reviews = ['visual', 'accessibility', 'business_content', 'layout'].map(check => ({ id: check, check, procedure: 'Inspect registered page', covers: ['page:app'], assertions: [equal('observed', '/observed', 'review-required')], expected: { observed: true } }));
      reviews.find(review => review.check === 'layout').assertions = [equal('observed', '/measured', 1)];
      await fs.writeFile(path.join(root, 'pm/artifacts/rules.json'), JSON.stringify([{ id: 'auth', source_refs: ['user'], decision: 'Invalid keys fail without billing', status: 'decided', actor: 'Developer', precondition: 'Approved app', effect: 'Valid call increments usage', failure: 'Unknown or disabled credentials rejected' }]));
      write('artifact_register', { id: 'product', kind: 'prototype', path: 'pm/artifacts/app.html', rule_contract: 'pm/artifacts/rules.json', inputs: ['user'], input_digests: { user: call('context_read', { id: 'user' }).digest }, checks: [], prototype_plan: { design_basis: 'Isolated desktop test', design_refs: ['user'], tokens: { text: '#111' }, state_model: 'One application ID shared by credentials, audit and usage', pages: [{ id: 'app', audience: 'Developer and operator', layout: 'Desktop test controls', primary_job: 'Complete onboarding', trace_refs: ['user'], required_text: ['Create'], actions: ['Create'], states: ['live'] }], journeys: [{ id: 'lifecycle', actor: 'Developer', object: 'New app', precondition: 'No app', steps: [{ page: 'app', action: 'Create', state: 'live' }], outcome: 'Approved app can call; invalid keys fail' }] }, verification_cases: [...businessCases, ...reviews], business_rules: [{ id: 'auth', source_refs: ['user'], decision: 'Invalid keys fail without billing', status: 'decided', actor: 'Developer', precondition: 'Approved app', effect: 'Valid call increments usage', failure: 'Unknown or disabled credentials rejected', success_case: 'lifecycle', failure_case: 'auth-and-meter', no_failure_reason: null }] });
      const manifest = call('artifact_status', { id: 'product' }).manifest;
      await fs.writeFile(path.join(root, 'manifest.json'), JSON.stringify(manifest));
      const result = await runBrowserVerification({ root, manifestPath: 'manifest.json', outputDir: 'pm/artifacts/run', playwrightModule: process.env.PM_STUDIO_PLAYWRIGHT, channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
      write('artifact_check', { id: 'product', reports: [result.report] });
      const status = call('artifact_status', { id: 'product' });
      assert.equal(status.manifest.reports.find(r => r.check === 'browser_interaction').status, fault ? 'failed' : 'passed');
      assert.equal(status.passed, false, 'Unperformed visual and accessibility reviews remain incomplete');
      if (!fault) {
        const layout = await runBrowserVerification({ root, manifestPath: 'manifest.json', outputDir: 'pm/artifacts/layout', check: 'layout', playwrightModule: process.env.PM_STUDIO_PLAYWRIGHT, channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
        write('artifact_check', { id: 'product', reports: [layout.report] });
        const checked = call('artifact_status', { id: 'product' });
        assert.equal(checked.missing_or_failed_checks.includes('layout'), false);
        assert.equal(checked.passed, false);
        const execution = JSON.parse(await fs.readFile(path.join(root, result.report.evidence[0])));
        const logfile = path.join(root, execution.results[0].evidence[0]);
        const original = await fs.readFile(logfile);
        const log = JSON.parse(original);
        log.observations._execution.pop();
        await fs.writeFile(logfile, JSON.stringify(log));
        assert.throws(() => write('artifact_check', { id: 'product', reports: [result.report] }), error => String(error.stderr).includes('INVALID_EVIDENCE'));
        assert.equal(call('artifact_status', { id: 'product' }).passed, false);
        await fs.writeFile(logfile, original);
        const clockfile = path.join(root, execution.results.find(r => r.case_id === 'window').evidence[0]);
        const clocklog = JSON.parse(await fs.readFile(clockfile));
        clocklog.observations._clock = [];
        await fs.writeFile(clockfile, JSON.stringify(clocklog));
        assert.throws(() => write('artifact_check', { id: 'product', reports: [result.report] }), error => String(error.stderr).includes('INVALID_EVIDENCE'));
      }
      if (fault) assert.throws(() => write('artifact_check', { id: 'product', reports: [{ ...result.report, status: 'passed' }] }), error => String(error.stderr).includes('INVALID_EVIDENCE'));
    } finally { await fs.rm(root, { recursive: true, force: true }); }
  }
});

for (const [fault, id, assertion] of [
  ['role', 'lifecycle', 'no-escalation'], ['review', 'lifecycle', 'reason-required'],
  ['scope', 'auth-and-meter', 'scope'], ['auth', 'auth-and-meter', 'unknown-denied'],
  ['meter', 'auth-and-meter', 'count'], ['export', 'export', 'rows'], ['example', 'example', 'event-type'],
]) {
  test(`product defect ${fault} cannot pass unchanged assertions`, async () => {
    const result = await runFixture(fault, cases.filter(c => c.id === id));
    assert.equal(result.report.status, 'failed');
    assert.equal(result.reportData.results[0].actual[assertion], false);
  });
}

test('navigation to a previous unregistered product version is rejected', async () => {
  const result = await runFixture('route', [{ ...cases[0], steps: [...onboarding, { action: 'wait_for', selector: '#does-not-exist' }] }]);
  assert.equal(result.report.status, 'failed');
  assert.ok(result.errors[0].errors.some(error => error.includes('old.html')));
});

test('layout checks only requested sizes and records actual screenshots', async () => {
  const layout = [{ id: 'layout', check: 'layout', steps: [], assertions: [equal('pages', '/measured', 1)] }];
  assert.equal((await runFixture('', layout, { check: 'layout' })).report.status, 'passed');
  assert.equal((await runFixture('layout', layout, { check: 'layout' })).report.status, 'failed');
  assert.equal((await runFixture('', layout, { check: 'layout', viewports: [{ id: 'mobile', width: 390, height: 844, source_ref: 'user' }] })).report.status, 'failed');
  assert.equal((await runFixture('mobile-good', layout, { check: 'layout', viewports: [{ id: 'mobile', width: 390, height: 844, source_ref: 'user' }] })).report.status, 'passed');
});

test('time rules test the boundary and recovery rather than only displaying Retry-After', async () => {
  assert.equal((await runFixture('', [timeCase])).report.status, 'passed');
  const broken = await runFixture('time', [timeCase]);
  assert.equal(broken.report.status, 'failed');
  assert.equal(broken.reportData.results[0].actual.after, false);
});

test('literal Python and executing JavaScript examples expose their real body and query', async () => {
  // The fixture has an editable code element through a user-facing input: no runner evaluate step.
  const examples = [
    ['python', "import requests\nres = requests.post('https://api.example.com/events', json={'event_type':'created','payload':{'id':'1'}})"],
    ['node', "const res = await fetch('https://api.example.com/events?user_id=42', {method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify({event_type:'created',payload:{id:'1'}})}); const data = await res.json();"],
  ];
  for (const [language, code] of examples) {
    const root = await fs.mkdtemp(path.join(os.tmpdir(), 'pm-studio-example-'));
    try {
      await fs.mkdir(path.join(root, 'pm/artifacts'), { recursive: true });
      const html = `<pre id="code">${code.replace(/&/g, '&amp;').replace(/</g, '&lt;')}</pre>`;
      await fs.writeFile(path.join(root, 'pm/artifacts/app.html'), html);
      const assertions = [equal('body', '/request/body/event_type', 'created')];
      if (language === 'node') assertions.push(equal('query', '/request/query/user_id/0', '42'));
      await fs.writeFile(path.join(root, 'manifest.json'), JSON.stringify({ schema_version: 3, verification_digest: hash('isolated-runner-fixture'), id: 'examples', kind: 'prototype', path: 'pm/artifacts/app.html', artifact_digest: hash(html), file_digests: { 'pm/artifacts/app.html': hash(html) }, prototype_pages: { app: 'pm/artifacts/app.html' }, prototype_plan: { pages: [{ id: 'app' }], viewports: [{ id: 'desktop', width: 1920, height: 1080 }] }, verification_cases: [{ id: 'example', check: 'browser_interaction', assertions, expected: Object.fromEntries(assertions.map(a => [a.id, true])), steps: [{ action: 'open', page: 'app' }, { action: 'request_example', id: 'request', selector: '#code', language }] }] }));
      const result = await runBrowserVerification({ root, manifestPath: 'manifest.json', outputDir: 'pm/artifacts/run', playwrightModule: process.env.PM_STUDIO_PLAYWRIGHT, channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
      assert.equal(result.report.status, 'passed', JSON.stringify(result));
    } finally { await fs.rm(root, { recursive: true, force: true }); }
  }
});
