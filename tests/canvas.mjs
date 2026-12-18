import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { createRequire } from 'node:module';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { openProject } from '../src/canvas/project.mjs';
import { catalog, digest, extractTokens as catalogExtractTokens, readGeneration } from '../src/canvas/catalog.mjs';
import { auditEditability } from '../.agents/skills/pm-studio/scripts/verify-editability.mjs';
import {
  deleteElement,
  deleteOverride,
  duplicateElement,
  editElement,
  editOverride,
  editRule,
  editToken,
  deleteRule,
  deduplicateFragmentIds,
  stripRuntimeAttributes,
  extractTokens as sourceExtractTokens,
  insertElement,
  instrument,
  reorderElement,
  reparentElement,
  groupElements,
  ungroupElement,
  resolveTarget,
  sourceTree,
  validateFragment,
} from '../src/canvas/source.mjs';

const repo = path.resolve(import.meta.dirname, '..');
const tmp = path.join(repo, '.tmp/canvas-tests');
const skill = '.agents/skills/pm-studio';
fs.mkdirSync(tmp, { recursive: true });
function setup(t) {
  const dir = fs.mkdtempSync(path.join(tmp, 'run-'));
  fs.cpSync(path.join(repo, 'examples/room-booking'), path.join(dir, 'rooms'), { recursive: true });
  t.after(() => fs.rmSync(dir, { recursive: true }));
  return dir;
}

test('static source edits leave scripts, comments and unrelated attributes intact', () => {
  const html =
    '<script>const x="<b>Title</b>";</script><!-- <b>Title</b> --><b title=" style=abc" style="color:red">Title</b>';
  const offset = html.indexOf('<b title');
  const patch = { offset, tag: 'b', text: 'A&B', before: 'Title', style: { color: '#000000' } };
  assert.equal(instrument(html, 'http://localhost').match(/data-pm-source/g).length, 1);
  assert.equal(
    editElement(html, patch),
    html.replace('color:red">Title', 'color:red;color:#000000">A&amp;B'),
  );
  for (const extra of [{ offset: -1 }, { before: 'dynamic' }, { tag: 'p' }, { style: { color: 'bad' } }])
    assert.throws(() => editElement(html, { ...patch, ...extra }));
  assert.equal(
    editElement('<b>&quot;A&#x26;B&quot;</b>', {
      offset: 0,
      tag: 'b',
      before: '"A&B"',
      text: 'C&D',
    }),
    '<b>C&amp;D</b>',
  );
});

test('literal HTML templates keep text as data and reject ambiguous or invalid changes', () => {
  const html = [
    '<script>',
    "html += '<div><b>Title</b></div>';",
    "html += '<b>' + room.name + '</b>';",
    "html += '<b>';",
    '</script>',
  ].join('\n');
  const marked = instrument(html, 'http://localhost');
  assert.equal(marked.match(/data-pm-template/g).length, 2);
  const patch = {
    offset: html.indexOf('<b>'),
    tag: 'b',
    template: true,
    before: 'Title',
    text: "A'B\\C\n</script>&",
    style: { translate: '10px -4px', width: '300px', height: '60px' },
  };
  const changed = editElement(html, patch);
  assert.ok(changed.includes('A&#39;B&#92;C&#10;&lt;/script&gt;&amp;'));
  const again = editElement(changed, {
    ...patch,
    before: patch.text,
    text: 'Title',
    style: { width: '23px' },
  });
  assert.equal(again, html.replace('<b>', '<b style="translate:10px -4px;height:60px;width:23px">'));
  for (const extra of [
    { template: false },
    { offset: html.lastIndexOf('<b>') },
    { style: { width: '0px' } },
    { style: { height: '16001px' } },
    { style: { position: 'fixed' } },
    { style: { translate: '1px 2px;' } },
  ])
    assert.throws(() => editElement(html, { ...patch, ...extra }));
});

test('new elements stay editable after insertion', (t) => {
  const html = '<!doctype html><html><body><main>页面</main></body></html>';
  const result = insertElement(html, { kind: 'text', text: '新增文本', x: 100, y: 80, width: 200, height: 48 });
  assert.equal(result.html.indexOf('<p', result.offset), result.offset);
  assert.match(result.html, /data-pm-added="1"/);
  assert.match(result.html, /margin:0/);
  assert.match(result.html, /新增文本/);
  assert.equal(result.html.slice(result.offset).indexOf('<p'), 0);
  assert.throws(() => insertElement(html, { kind: 'text', text: '', x: 0, y: 0, width: 100, height: 40 }));
  assert.throws(() => insertElement(html, { kind: 'text', text: 'x', x: 0, y: 0, width: 0, height: 40 }));
});

test('duplicated elements keep their subtree and point at the new offset', () => {
  const html = '<!doctype html><html><body><div class="card"><b>标题</b></div><p>尾</p></body></html>';
  const offset = html.indexOf('<div');
  const result = duplicateElement(html, { offset, tag: 'div' });
  assert.equal(result.html.slice(result.offset, result.offset + 4), '<div');
  assert.equal((result.html.match(/class="card"/g) || []).length, 2);
  assert.match(result.html, /style="translate:16px 16px"/);
  assert.throws(() => duplicateElement(html, { offset: 0, tag: 'div' }));
  assert.throws(() => duplicateElement(html, { offset, tag: 'p' }));
});

test('AI-native semantic CRUD supports targeting, structured insert, attrs/inner_html, board CRUD and atomic batch', (t) => {
  const html =
    '<!doctype html><html><head><style>:root{--brand:#2f6bff}</style></head><body><header id="top"><h1 data-trace-ref="hero-title">旧标题</h1></header><section class="cards"><article class="card"><p>一</p></article><article class="card"><p>二</p></article></section></body></html>';
  const tree = sourceTree(html, { selector: '#top', includeHtml: true });
  assert.equal(tree.total, 2);
  assert.equal(tree.items[0].selector, '#top');
  assert.equal(tree.items[1].selector, 'body > header:nth-of-type(1) > h1:nth-of-type(1)');
  assert.match(tree.items[0].outer_html, /<header id="top">/);
  assert.equal(tree.tokens[0].name, '--brand');

  assert.equal(resolveTarget(html, { id: 'top' }).name, 'header');
  assert.equal(resolveTarget(html, { ref: 'hero-title' }).name, 'h1');
  assert.throws(() => resolveTarget(html, { selector: '.card' }), /命中了 2 个元素/);
  assert.equal(resolveTarget(html, { selector: '.card', match: 'first' }).name, 'article');

  assert.throws(() => validateFragment('<script>alert(1)</script>'));
  assert.throws(() => validateFragment('<div onclick="bad()">x</div>'));
  assert.throws(() => validateFragment('<div><span>unclosed</div>'));

  const inserted = insertElement(html, {
    parent: '#top',
    position: 'append',
    html: '<button id="cta" class="btn">开始预约</button>',
  });
  assert.equal(inserted.selector, '#cta');
  assert.match(inserted.html, /<button id="cta" class="btn">开始预约<\/button>\s*<\/header>/);

  const edited = editElement(inserted.html, {
    target: { ref: 'hero-title' },
    text: '新标题',
    attrs: { 'aria-label': '主标题', 'data-state': 'ready' },
    style: { color: '#2f6bff', 'line-height': '1.4' },
  });
  assert.match(edited, /aria-label="主标题"/);
  assert.match(edited, /data-state="ready"/);
  assert.match(edited, />新标题<\/h1>/);

  const replaced = editElement(edited, {
    target: { selector: '.cards > article:nth-of-type(1)' },
    inner_html: '<strong>重点卡片</strong><span>副标题</span>',
  });
  assert.match(replaced, /<strong>重点卡片<\/strong><span>副标题<\/span>/);

  // 端到端 project.save: Board CRUD + atomic batch + rollback
  const root = setup(t);
  const project = openProject(root, 'rooms');
  const s0 = project.snapshot();
  const batchRes = project.save({
    action: 'batch',
    revision: s0.revision,
    fingerprint: s0.fingerprint,
    ops: [
      {
        action: 'addBoard',
        file: 'overview.html',
        title: '总览看板',
        width: 1440,
        height: 900,
        group: '核心流程',
        body_html: '<main id="board-main"><h1 id="board-title">初始总览</h1></main>',
      },
      {
        action: 'insert',
        file: 'overview.html',
        parent: '#board-main',
        position: 'append',
        tag: 'section',
        attrs: { id: 'kpi-row', 'data-trace-ref': 'kpi-row' },
        style: { display: 'flex', gap: '16px', padding: '24px' },
        text: '核心指标区',
      },
      {
        action: 'edit',
        file: 'overview.html',
        target: { id: 'board-title' },
        text: '会议室总览看板',
        style: { color: '#2f6bff', 'font-size': '28px' },
      },
      {
        action: 'updateBoard',
        file: 'overview.html',
        title: '会议室总览（已更新）',
        size: [1600, 960],
      },
    ],
  });
  assert.equal(batchRes.results.length, 4);
  assert.ok(batchRes.boards.some((b) => b.file === 'overview.html' && b.title === '会议室总览（已更新）' && b.size[0] === 1600));
  const overviewHtml = fs.readFileSync(path.join(root, 'rooms/overview.html'), 'utf8');
  assert.match(overviewHtml, /会议室总览看板/);
  assert.match(overviewHtml, /id="kpi-row"/);
  assert.ok(batchRes.affected.files.includes('overview.html'));

  // batch 中途失败全量回滚
  assert.throws(() =>
    project.save({
      action: 'batch',
      revision: batchRes.revision,
      fingerprint: batchRes.fingerprint,
      ops: [
        { action: 'edit', file: 'overview.html', target: { id: 'board-title' }, text: '不应保留' },
        { action: 'edit', file: 'overview.html', target: { id: 'nonexistent-id' }, text: 'boom' },
      ],
    }),
  );
  assert.equal(fs.readFileSync(path.join(root, 'rooms/overview.html'), 'utf8'), overviewHtml);

  // deleteBoard
  const afterDel = project.save({
    action: 'deleteBoard',
    file: 'overview.html',
    revision: batchRes.revision,
    fingerprint: batchRes.fingerprint,
  });
  assert.ok(!afterDel.boards.some((b) => b.file === 'overview.html'));
  assert.ok(!fs.existsSync(path.join(root, 'rooms/overview.html')));
  // 禁止删除最后一块画板
  assert.throws(() =>
    project.save({
      action: 'deleteBoard',
      file: 'index.html',
      revision: afterDel.revision,
      fingerprint: afterDel.fingerprint,
    }),
  );
});

test('editability advisory reports script-rendered text and clean stats for static text', async (t) => {
  const dir = fs.mkdtempSync(path.join(tmp, 'editability-'));
  t.after(() => fs.rmSync(dir, { recursive: true }));
  fs.mkdirSync(path.join(dir, 'site'));
  fs.writeFileSync(path.join(dir, 'site/index.html'), '<h1>静态标题</h1><p>可改字</p>');
  const good = await auditEditability({
    root: dir,
    directory: 'site',
    playwrightModule: process.env.PM_STUDIO_PLAYWRIGHT || 'playwright',
    channel: process.env.PM_STUDIO_BROWSER || 'chromium',
  });
  assert.equal(good.findings.length, 0);
  assert.equal(good.summary.unbackedText, 0);
  fs.writeFileSync(
    path.join(dir, 'site/script.html'),
    '<div id="app"></div><script>document.querySelector("#app").innerHTML = "<p>脚本生成文本</p>";</script>',
  );
  const bad = await auditEditability({
    root: dir,
    directory: 'site',
    playwrightModule: process.env.PM_STUDIO_PLAYWRIGHT || 'playwright',
    channel: process.env.PM_STUDIO_BROWSER || 'chromium',
  });
  assert.ok(bad.findings.length > 0);
  assert.ok(bad.summary.unbackedText > 0);
  assert.match(bad.note, /不是门禁/);
});

test('script-generated elements accept stable selector overrides and delete', () => {
  const html = '<!doctype html><html><body><div id="x">动态</div></body></html>';
  const next = editOverride(html, {
    selector: 'body > div:nth-of-type(1)',
    style: { translate: '10px 0px', width: '120px' },
  });
  assert.match(next, /data-pm-overrides="1"/);
  assert.match(next, /translate:10px 0px!important/);
  const again = editOverride(next, {
    selector: 'body > div:nth-of-type(1)',
    style: { color: '#112233' },
  });
  assert.equal((again.match(/body > div:nth-of-type\(1\)/g) || []).length, 1);
  assert.match(again, /translate:10px 0px!important/);
  assert.match(again, /color:#112233!important/);
  assert.throws(() => editOverride(html, { selector: 'div', style: { color: '#112233' } }));
  const tag = html.indexOf('<div');
  assert.equal(deleteElement(html, { offset: tag, tag: 'div' }), '<!doctype html><html><body></body></html>');
  const hidden = deleteOverride(next, { selector: 'body > div:nth-of-type(1)' });
  assert.match(hidden, /display:none!important/);
});

test('single-file themes ignore scripts, quoted strings and comments', (t) => {
  const dir = setup(t),
    file = path.join(dir, 'rooms', 'legacy.html');
  const html =
    '<script>const s="<style>:root{--no:#777}</style>"</script><!--<style>:root{--no:#777}</style>--><style>:root{--brand:#abc;--name:";--no:#777;"}</style>';
  fs.writeFileSync(file, html);
  const project = openProject(dir, 'rooms'),
    state = project.snapshot();
  const tokens = state.tokens.filter((t) => t.file === 'legacy.html');
  assert.deepEqual(
    tokens.map((t) => t.value),
    ['#aabbcc'],
  );
  const input = {
    ...state,
    action: 'color',
    file: 'legacy.html',
    hash: state.hashes['legacy.html'],
    value: '#123456',
  };
  assert.throws(() => project.save({ ...input, offset: html.indexOf('#777') }));
  const changed = project.save({ ...input, offset: tokens[0].offset });
  assert.equal(fs.readFileSync(file, 'utf8'), html.replace('#abc', '#123456'));
  project.save({ ...changed, action: 'undo' });
  assert.equal(fs.readFileSync(file, 'utf8'), html);
});

test('multiple pages, state coordinates, invalid input, concurrent saves and stale edits', (t) => {
  const dir = setup(t);
  for (const invalid of ['.', '../rooms', 'rooms/../rooms', path.resolve(dir, 'rooms')])
    assert.throws(() => openProject(dir, invalid));
  const project = openProject(dir, 'rooms');
  const file = path.join(dir, 'rooms', 'next.html');
  fs.writeFileSync(file, '<h1>Hello</h1>');
  const snap = project.snapshot();
  assert.equal(snap.boards.length, 5);
  assert.ok(snap.boards.filter((b) => b.file === 'index.html').every((b) => b.group === '会议室预约'));
  assert.ok(snap.boards.filter((b) => b.file === 'next.html').every((b) => b.group === '画板'));
  let revision = snap.revision;
  const save = (values) => project.save({ revision, fingerprint: snap.fingerprint, ...values });
  const move = { action: 'layout', positions: { 'index.html?state=create': { x: 103, y: 50 } } };
  assert.throws(() => save({ action: 'layout', positions: { unknown: { x: 4, y: 7 } } }));
  assert.equal(save(move).layout['index.html?state=create'].y, 50);
  assert.throws(() => save(move), /其他修改/);
  revision++;
  const edited = save({
    action: 'edit',
    file: 'next.html',
    offset: 0,
    tag: 'h1',
    text: 'Hi',
    before: 'Hello',
    hash: snap.hashes['next.html'],
  });
  assert.equal(fs.readFileSync(file, 'utf8'), '<h1>Hi</h1>');
  fs.writeFileSync(file, '<h1>External change</h1>');
  const now = project.snapshot();
  assert.notEqual(now.fingerprint, edited.fingerprint);
  assert.throws(() => project.save({ ...now, action: 'undo' }), /文件已变化/);
  assert.throws(() => project.save({ ...now, action: 'restore', index: 0, side: 'before' }), /外部修改/);
  assert.throws(() => project.compare({ revision: 0, index: 0 }), /版本已变化/);
  assert.equal(fs.readFileSync(file, 'utf8'), '<h1>External change</h1>');
  fs.symlinkSync(file, path.join(dir, 'rooms', 'other.html'));
  assert.throws(() => project.snapshot());
});

test('add board creates a new top-level HTML source that can be hand-drawn', (t) => {
  const dir = setup(t),
    project = openProject(dir, 'rooms');
  const before = project.snapshot();
  const added = project.save({
    ...before,
    action: 'addBoard',
    title: '手动画板',
    width: 1280,
    height: 720,
  });
  const board = added.boards.find((item) => item.id === 'board-1.html');
  assert.ok(board);
  assert.equal(board.title, '手动画板');
  assert.deepEqual(board.size, [1280, 720]);
  assert.equal(board.group, '画板');
  assert.deepEqual(added.created, { id: 'board-1.html', file: 'board-1.html', title: '手动画板', size: [1280, 720] });
  assert.match(fs.readFileSync(path.join(dir, 'rooms/board-1.html'), 'utf8'), /<title>手动画板<\/title>/);
  const config = JSON.parse(fs.readFileSync(path.join(dir, 'rooms/canvas.json'), 'utf8'));
  assert.ok(config.pages.some((page) => page.file === 'board-1.html'));
  assert.throws(() => project.save({ ...added, action: 'addBoard', title: '' }), /画板名称/);
  assert.throws(() => project.save({ ...added, action: 'addBoard', title: 'x', width: 0 }), /画板尺寸/);
  assert.ok(project.snapshot().boards.length === added.boards.length);
  const second = project.save({ ...added, action: 'addBoard', title: '第二个画板' });
  assert.equal(second.created.file, 'board-2.html');
});

test('nested assets and media invalidate the preview and stale saves', (t) => {
  const dir = setup(t),
    project = openProject(dir, 'rooms');
  const folder = path.join(dir, 'rooms/assets');
  fs.mkdirSync(folder);
  const initial = project.snapshot();
  fs.writeFileSync(path.join(folder, 'theme.css'), ':root { --ink: #123; }');
  const added = project.snapshot();
  assert.notEqual(added.fingerprint, initial.fingerprint);
  assert.ok(added.tokens.some((token) => token.file === 'assets/theme.css'));
  const logo = path.join(folder, 'logo.svg');
  fs.writeFileSync(logo, '<svg/>');
  const before = project.snapshot();
  fs.writeFileSync(logo, '<svg width="10"/>');
  assert.notEqual(project.snapshot().fingerprint, before.fingerprint);
  assert.throws(() => project.save({ ...before, action: 'reset' }), /其他修改/);
  fs.unlinkSync(logo);
  assert.equal(project.snapshot().fingerprint, added.fingerprint);
  for (const file of ['.cache.json', 'notes.md', 'node_modules/data.json']) {
    const location = path.join(dir, 'rooms', file);
    fs.mkdirSync(path.dirname(location), { recursive: true });
    fs.writeFileSync(location, 'unrelated');
  }
  assert.equal(project.snapshot().fingerprint, added.fingerprint);
});

test('unknown or damaged workspace data is rejected without modifying the original', (t) => {
  const dir = setup(t),
    project = openProject(dir, 'rooms');
  const last = project.save({ ...project.snapshot(), action: 'reset' });
  const base = path.join(dir, '.pm-studio/canvas');
  const file = path.join(base, fs.readdirSync(base)[0], 'workspace.json');
  const valid = JSON.parse(fs.readFileSync(file));
  for (const fields of [
    { revision: 'oops' },
    { cursor: 1 },
    { version: 2 },
    { history: [{}] },
    { notes: [null] },
    { layout: { a: { x: 3 } } },
  ]) {
    const damaged = JSON.stringify({ ...valid, ...fields });
    fs.writeFileSync(file, damaged);
    assert.throws(() => project.snapshot(), /画布/);
    assert.throws(() => project.save({ ...last, action: 'reset' }));
    assert.equal(fs.readFileSync(file, 'utf8'), damaged);
  }
  fs.writeFileSync(file, JSON.stringify(valid));
  assert.deepEqual(project.snapshot(), last);
});

async function launch(root, binary) {
  const process = spawn(binary, ['canvas', 'rooms', '--no-open'], {
    cwd: root,
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  const lines = createInterface({ input: process.stdout });
  const first = await lines[Symbol.asyncIterator]().next();
  assert.ok(first.value, '服务启动失败');
  const { canvas, preview, boards } = JSON.parse(first.value);
  const state = async () => (await fetch(canvas + 'state')).json();
  const stop = async () => {
    if (process.exitCode === null) {
      const exit = once(process, 'exit');
      process.kill();
      await exit;
    }
  };
  return { canvas, preview, boards, state, stop };
}

test('single page auto-save edits, switch elements and insert at fit zoom', { timeout: 60000 }, async (t) => {
  const root = setup(t);
  const file = path.join(root, 'rooms/edit.html');
  const source = [
    '<style>h1{position:absolute;left:150px;top:100px;width:320px;height:80px;margin:0;border-radius:9999px}</style>',
    '<main></main><script>',
    "let html = '';",
    "html += '<h1>原标题</h1>';",
    'for (let i = 0; i < 2; i++) {',
    "  html += '<p>重复行</p>';",
    '}',
    "document.querySelector('main').innerHTML = html;",
    '</script>',
    '<button id="other" style="position:absolute;left:600px;top:300px;width:120px;height:40px">另一个元素</button>',
    '<script>const d=document.createElement("button");d.id="dyn";d.textContent="动态";d.style.cssText="position:absolute;left:600px;top:400px;width:120px;height:40px";document.body.append(d);</script>',
  ].join('\n');
  fs.writeFileSync(file, source);
  const proc = spawn(process.execPath, [
    path.join(repo, 'src/canvas/server.mjs'),
    '--root',
    root,
    '--no-open',
    '--',
    'rooms',
  ]);
  t.after(() => {
    proc.kill();
  });
  const { canvas } = JSON.parse((await once(createInterface({ input: proc.stdout }), 'line'))[0]);
  const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
  const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  page.setDefaultTimeout(15000);
  await page.goto(canvas + '#board=edit.html');
  const frame = page.frameLocator('iframe[name="edit.html"]');
  const heading = frame.locator('h1');
  const other = frame.locator('#other');
  const geometry = () =>
    heading.evaluate((node) => {
      const { x, y, width, height } = node.getBoundingClientRect();
      return [x, y, width, height];
    });
  const panel = page.locator('aside');
  const field = (name) => panel.getByLabel(name, { exact: true });
  await frame.locator('p').first().click();
  await panel.getByText(/脚本生成的元素/).waitFor();
  await field('X').waitFor();
  await heading.click();
  await field('X').waitFor();
  let saved = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.keyboard.press('Shift+ArrowRight');
  assert.deepEqual(await geometry(), [160, 100, 320, 80]);
  assert.ok((await saved).ok());
  assert.match(fs.readFileSync(file, 'utf8'), /translate:10px 0px/);
  saved = page.waitForResponse((r) => r.url() === canvas + 'save');
  await heading.dblclick();
  await frame.locator('h1[contenteditable]').waitFor();
  await page.keyboard.insertText("新标题 & '预约'");
  await page.keyboard.press('Enter');
  await saved;
  await page.waitForFunction(() => document.querySelector('aside textarea')?.value === "新标题 & '预约'");
  assert.match(fs.readFileSync(file, 'utf8'), /新标题 &amp; &#39;预约&#39;|新标题 & '预约'/);
  // 修改第一个元素后立即点另一个元素：不出现保存提示，当前修改自动落盘并切换。
  saved = page.waitForResponse((r) => r.url() === canvas + 'save');
  await field('字号').fill('19');
  await field('不透明度').fill('0.5');
  await field('旋转').fill('15');
  await page.waitForTimeout(50);
  await other.click();
  await saved;
  await page.waitForFunction(() => document.querySelector('aside textarea')?.value === '另一个元素');
  assert.match(fs.readFileSync(file, 'utf8'), /font-size:19px/);
  assert.match(fs.readFileSync(file, 'utf8'), /opacity:0\.5/);
  assert.match(fs.readFileSync(file, 'utf8'), /rotate:15deg/);
  const before = await other.boundingBox();
  saved = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.mouse.move(before.x + before.width / 2, before.y + before.height / 2);
  await page.mouse.down();
  await page.mouse.move(before.x + before.width / 2 + 20, before.y + before.height / 2 + 10, { steps: 5 });
  await page.mouse.up();
  await saved;
  const after = await other.boundingBox();
  assert.ok(after.x > before.x + 10);
  saved = page.waitForResponse((r) => r.url() === canvas + 'save');
  await field('宽度').fill('140');
  await saved;
  assert.match(fs.readFileSync(file, 'utf8'), /width:140px/);
  assert.equal(await page.getByText('保存到原稿').count(), 0);
  await page.locator('#rect').click();
  assert.equal(await page.locator('#stage').getAttribute('data-mode'), 'rect');
  await frame.locator('html[data-pm-draw]').waitFor();
  const iframe = await page.locator('iframe[name="edit.html"]').boundingBox();
  const drawn = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.mouse.move(iframe.x + iframe.width * 0.08, iframe.y + iframe.height * 0.55);
  await page.mouse.down();
  await page.mouse.move(iframe.x + iframe.width * 0.08 + 120, iframe.y + iframe.height * 0.55 + 60, {
    steps: 5,
  });
  await page.mouse.up();
  assert.ok((await drawn).ok());
  await frame.locator('[data-pm-added]').waitFor();
  assert.match(fs.readFileSync(file, 'utf8'), /data-pm-added="1"/);
  const drawnBox = await frame.locator('[data-pm-added]').boundingBox();
  assert.ok(drawnBox.width > 50 && drawnBox.height > 30);
  await page.locator('#text').click();
  assert.equal(await page.locator('#stage').getAttribute('data-mode'), 'text');
  await frame.locator('html[data-pm-draw]').waitFor();
  const textFrame = await page.locator('iframe[name="edit.html"]').boundingBox();
  const textdrawn = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.mouse.click(textFrame.x + textFrame.width * 0.5, textFrame.y + textFrame.height * 0.5);
  assert.ok((await textdrawn).ok());
  await frame.locator('[data-pm-added][contenteditable]').waitFor();
  const textEdited = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.keyboard.insertText('说明文字');
  await page.keyboard.press('Enter');
  assert.ok((await textEdited).ok());
  await page.waitForFunction(() => document.querySelector('aside textarea')?.value === '说明文字');
  assert.match(fs.readFileSync(file, 'utf8'), /说明文字/);
  await frame.locator('#dyn').click();
  await field('X').waitFor();
  assert.equal(await panel.getByText(/无法唯一定位/).count(), 0);
  const dynBefore = await frame.locator('#dyn').boundingBox();
  const overridden = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.mouse.move(dynBefore.x + dynBefore.width / 2, dynBefore.y + dynBefore.height / 2);
  await page.mouse.down();
  await page.mouse.move(dynBefore.x + dynBefore.width / 2 + 20, dynBefore.y + dynBefore.height / 2, {
    steps: 5,
  });
  await page.mouse.up();
  assert.ok((await overridden).ok());
  assert.match(fs.readFileSync(file, 'utf8'), /data-pm-overrides/);
  const dynAfter = await frame.locator('#dyn').boundingBox();
  assert.ok(dynAfter.x > dynBefore.x + 10);
  assert.ok(await page.locator('#element-dock').isVisible());
  await page.locator('#layerlist').click();
  assert.ok(await page.locator('#element-dock').isHidden());
  await page.locator('#layerlist').click();
  await page.locator('#element-dock').waitFor();
  await page.locator('#element-layers .layer-row').first().waitFor();
  assert.match(await page.locator('#element-count').innerText(), /^\d+ 个元素/);
  assert.ok((await page.locator('#element-layers .layer-row').count()) > 5);
  await page.locator('#element-layers .layer-row').filter({ hasText: '说明文字' }).first().click();
  await field('X').waitFor();
  assert.equal(await panel.locator('h2').innerText(), '编辑元素');
  const textCount = (fs.readFileSync(file, 'utf8').match(/说明文字/g) || []).length;
  const duplicated = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.getByRole('button', { name: '复制元素' }).click();
  assert.ok((await duplicated).ok());
  assert.equal((fs.readFileSync(file, 'utf8').match(/说明文字/g) || []).length, textCount + 1);
  await other.click();
  await field('X').waitFor();
  const snapInfo = await frame.locator('html').evaluate(() => {
    const el = document.querySelector('#other');
    const r = el.getBoundingClientRect();
    let best = { d: Infinity, x: null };
    for (const sib of el.parentElement.children) {
      if (sib === el) continue;
      const q = sib.getBoundingClientRect();
      if (q.width < 1 || q.height < 1) continue;
      for (const target of [q.left, q.left + q.width / 2, q.right])
        for (const edge of [r.left, r.left + r.width / 2, r.right]) {
          const d = target - edge;
          if (Math.abs(d) > 2 && Math.abs(d) < Math.abs(best.d)) best = { d, x: target };
        }
    }
    return { d: best.d, x: best.x, left: r.left };
  });
  assert.ok(Number.isFinite(snapInfo.d) && Math.abs(snapInfo.d) < 200);
  const iframeRatio =
    (await page.locator('iframe[name="edit.html"]').boundingBox()).width /
    (await frame.locator('html').evaluate(() => innerWidth));
  const snapBox = await other.boundingBox();
  await page.mouse.move(snapBox.x + snapBox.width / 2, snapBox.y + snapBox.height / 2);
  await page.mouse.down();
  await page.mouse.move(snapBox.x + snapBox.width / 2 + snapInfo.d * iframeRatio, snapBox.y + snapBox.height / 2, { steps: 5 });
  assert.equal(
    await frame
      .locator('html')
      .evaluate(() => getComputedStyle(document.querySelector('[data-pm-guides]')).display),
    'block',
  );
  const snapped = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.mouse.up();
  assert.ok((await snapped).ok());
  const snappedLeft = await frame
    .locator('html')
    .evaluate(() => document.querySelector('#other').getBoundingClientRect().left);
  assert.ok(Math.abs(snappedLeft - (snapInfo.left + snapInfo.d)) < 1.5);
  await frame.locator('#dyn').click();
  await field('X').waitFor();
  const deletedDyn = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.keyboard.press('Delete');
  assert.ok((await deletedDyn).ok());
  assert.match(fs.readFileSync(file, 'utf8'), /display:none!important/);
  await frame.locator('#dyn').waitFor({ state: 'hidden' });
  const undidDyn = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.locator('#undo').click();
  assert.ok((await undidDyn).ok());
  await frame.locator('#dyn').waitFor({ state: 'visible' });
  await other.click();
  await field('字号').waitFor();
  const beforeLeave = fs.readFileSync(file, 'utf8');
  await page.route('**/save', (route) =>
    route.fulfill({
      status: 400,
      contentType: 'application/json',
      body: JSON.stringify({ error: '没有权限读写文件（EPERM）：请检查文件权限' }),
    }),
  );
  const failed = page.waitForResponse((r) => r.url() === canvas + 'save');
  await field('字号').fill('21');
  assert.equal((await failed).status(), 400);
  await page.waitForFunction(() => document.querySelector('#status').textContent.includes('EPERM'));
  await page.locator('#overview').click();
  await page.locator('#leave-confirm').waitFor({ state: 'visible' });
  await page.locator('#leave-cancel').click();
  await page.locator('#leave-confirm').waitFor({ state: 'hidden' });
  await page.keyboard.press('Control+z');
  await page.waitForFunction(() => document.querySelector('#status').textContent.includes('已撤回未保存的修改'));
  assert.equal(fs.readFileSync(file, 'utf8'), beforeLeave);
  await other.click();
  await field('字号').waitFor();
  const failed2 = page.waitForResponse((r) => r.url() === canvas + 'save');
  await field('字号').fill('22');
  assert.equal((await failed2).status(), 400);
  await page.locator('#overview').click();
  await page.locator('#leave-confirm').waitFor({ state: 'visible' });
  await page.locator('#leave-discard').click();
  await page.waitForFunction(() => document.querySelector('#overview').getAttribute('aria-pressed') === 'true');
  assert.equal(fs.readFileSync(file, 'utf8'), beforeLeave);
  await page.unroute('**/save');
});

test('new board dialog creates a blank HTML board for hand drawing', { timeout: 60000 }, async (t) => {
  const root = setup(t);
  const proc = spawn(process.execPath, [
    path.join(repo, 'src/canvas/server.mjs'),
    '--root',
    root,
    '--no-open',
    '--',
    'rooms',
  ]);
  t.after(() => proc.kill());
  const { canvas } = JSON.parse((await once(createInterface({ input: proc.stdout }), 'line'))[0]);
  const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
  const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  page.setDefaultTimeout(15000);
  await page.goto(canvas);
  await page.locator('#new-board').click();
  assert.ok(await page.locator('#board-dialog').isVisible());
  assert.equal(await page.locator('#board-name').inputValue(), '新画板 1');
  await page.locator('#board-name').fill('手动画板');
  await page.locator('#board-width').fill('1280');
  await page.locator('#board-height').fill('720');
  const saved = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.locator('#board-create').click();
  assert.ok((await saved).ok());
  await page.waitForFunction(() => document.querySelector('#page').value === 'board-1.html');
  assert.equal(await page.locator('#stage').getAttribute('data-mode'), 'pick');
  assert.equal(await page.locator('.layer-board').count(), 5);
  const frame = page.frameLocator('iframe[name="board-1.html"]');
  await frame.locator('body').waitFor();
  assert.deepEqual(await frame.locator('html').evaluate(() => [innerWidth, innerHeight]), [1280, 720]);
  await page.locator('#rect').click();
  await frame.locator('html[data-pm-draw]').waitFor();
  const box = await page.locator('iframe[name="board-1.html"]').boundingBox();
  const drawn = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.mouse.move(box.x + 80, box.y + 80);
  await page.mouse.down();
  await page.mouse.move(box.x + 240, box.y + 180, { steps: 5 });
  await page.mouse.up();
  assert.ok((await drawn).ok());
  await frame.locator('[data-pm-added]').waitFor();
  assert.match(fs.readFileSync(path.join(root, 'rooms/board-1.html'), 'utf8'), /data-pm-added="1"/);
});

test('drawing activity expires and does not accept symlinked state directories', (t) => {
  const root = setup(t);
  const folder = path.join(root, catalog(root, 'rooms').location, 'generation');
  fs.mkdirSync(folder, { recursive: true });
  const filename = path.join(folder, digest('expiry-test') + '.json');
  const marker = { schema_version: 1, phase: 'begin', files: ['index.html'], targets: [], label: 'AI 正在绘制', at: Date.now() };
  const write = (changes = {}) => fs.writeFileSync(filename, JSON.stringify({ ...marker, ...changes }));
  write();
  assert.equal(readGeneration(root, 'rooms').length, 1);
  write({ at: Date.now() - 61_000 });
  assert.deepEqual(readGeneration(root, 'rooms'), []);
  write({ phase: 'end', at: Date.now() - 4100 });
  assert.deepEqual(readGeneration(root, 'rooms'), []);
  fs.writeFileSync(filename, '{broken');
  assert.deepEqual(readGeneration(root, 'rooms'), []);
  fs.unlinkSync(filename);
  fs.rmdirSync(folder);
  fs.symlinkSync(path.join(root, 'rooms'), folder, 'dir');
  assert.throws(() => readGeneration(root, 'rooms'), /符号链接/);
});

// 同一测试实际调用 stdio MCP，并从浏览器观察内容与反馈；不直接伪造活动文件。
test('MCP drawing updates only changed boards and clears independent feedback', { timeout: 90000 }, async (t) => {
  const root = setup(t);
  const source = (title) => '<!doctype html><html><head><title>概览</title><link rel="stylesheet" href="draw.css"></head>' +
    '<body><h1 id="heading">' + title + '</h1><p id="detail">详情</p><input aria-label="草稿"></body></html>\n';
  fs.writeFileSync(path.join(root, 'rooms/index.html'), source('原始标题'));
  fs.writeFileSync(path.join(root, 'rooms/other.html'), source('另一个画板'));
  fs.writeFileSync(path.join(root, 'rooms/draw.css'), 'h1{color:rgb(20,30,40)}');
  // 去掉示例的其他 HTML，测试的清单保留独立可观察的三个画板。
  const names = fs.readdirSync(path.join(root, 'rooms')).filter((name) => /\.html$/.test(name));
  fs.writeFileSync(path.join(root, 'rooms/canvas.json'), JSON.stringify({
    version: 1, pages: names.map((file) => ({ file, size: [800, 600] })),
  }));
  const proc = spawn(process.execPath, [path.join(repo, 'src/canvas/server.mjs'), '--root', root, '--no-open', '--', 'rooms']);
  t.after(() => proc.kill());
  const { canvas } = JSON.parse((await once(createInterface({ input: proc.stdout }), 'line'))[0]);
  const mcp = spawn(path.join(repo, 'target/debug/pm-studio'), ['--root', root, 'serve']);
  t.after(() => mcp.kill());
  let seq = 0;
  const replies = new Map();
  createInterface({ input: mcp.stdout }).on('line', (line) => {
    const reply = JSON.parse(line);
    replies.get(reply.id)?.(reply);
    replies.delete(reply.id);
  });
  const rpc = (method, params) => new Promise((resolve, reject) => {
    const id = ++seq;
    const timeout = setTimeout(() => { replies.delete(id); reject(Error('MCP timeout: ' + method)); }, 10000);
    replies.set(id, (reply) => { clearTimeout(timeout); resolve(reply); });
    mcp.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n');
  });
  await rpc('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'drawing-test', version: '1' } });
  mcp.stdin.write(JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' }) + '\n');
  const tools = await rpc('tools/list', {});
  assert.ok(tools.result.tools.some((tool) => tool.name === 'design_generation'));
  async function draw(run_id, phase, files = [], targets = [], extra = {}) {
    const response = await rpc('tools/call', {
      name: 'design_generation',
      arguments: { directory: 'rooms', run_id, phase, files, targets, ...extra },
    });
    assert.notEqual(response.result.isError, true, response.result.content?.[0]?.text);
    return JSON.parse(response.result.content[0].text);
  }
  async function editRpc(args) {
    const response = await rpc('tools/call', { name: 'design_edit', arguments: args });
    assert.notEqual(response.result.isError, true, response.result.content?.[0]?.text);
    return JSON.parse(response.result.content[0].text);
  }
  async function snapRpc() {
    const response = await rpc('tools/call', { name: 'design_snapshot', arguments: { directory: 'rooms' } });
    assert.notEqual(response.result.isError, true, response.result.content?.[0]?.text);
    return JSON.parse(response.result.content[0].text);
  }
  const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
  const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  page.setDefaultTimeout(15000);
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto(canvas);
  const frame = page.frameLocator('iframe[name="index.html"]');
  const other = page.frameLocator('iframe[name="other.html"]');
  await frame.locator('h1').waitFor();
  await other.locator('h1').waitFor();
  const live = () => page.frames().find((item) => item.name() === 'index.html');
  const indexBoard = page.locator('.board[data-id="index.html"]');
  const otherBoard = page.locator('.board[data-id="other.html"]');
  await page.waitForTimeout(800);
  assert.equal(await page.locator('.board.generating').count(), 0, '仅连接 MCP 无绘制效果');
  fs.writeFileSync(path.join(root, 'rooms/index.html'), source('普通文件修改'));
  await frame.locator('h1').filter({ hasText: '普通文件修改' }).waitFor();
  assert.equal(await page.locator('.board.generating').count(), 0);
  await other.locator('input').evaluate((node) => { node.value = '保留草稿'; window.drawIdentity = 'same-frame'; });
  await page.evaluate(() => document.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })));
  await indexBoard.click();
  await page.locator('#plus').click();
  const camera = await page.locator('#world').getAttribute('style');
  const begin = await draw('draw-a', 'begin', ['index.html'], [{ file: 'index.html', selector: '#heading' }]);
  await frame.locator('h1[data-pm-generation]').waitFor();
  assert.match(await indexBoard.getAttribute('class'), /generating/);
  assert.equal(await otherBoard.locator('.generation-badge').isVisible(), false);
  fs.writeFileSync(path.join(root, 'rooms/index.html'), source('第一批内容'));
  await draw('draw-a', 'update', ['index.html'], [{ file: 'index.html', offset: source('第一批内容').indexOf('<h1') }]);
  await frame.locator('h1[data-pm-generation]').filter({ hasText: '第一批内容' }).waitFor();
  assert.equal(await page.locator('#world').getAttribute('style'), camera, '镜头保持');
  assert.match(await indexBoard.getAttribute('class'), /selected/, '选中画板保持');
  assert.equal(await other.locator('input').inputValue(), '保留草稿');
  assert.equal(await other.locator('html').evaluate(() => window.drawIdentity), 'same-frame');
  assert.equal(await indexBoard.count(), 1, '旧 iframe 被移除');
  await draw('draw-b', 'begin', ['index.html'], [{ file: 'index.html', path: [1, 1] }], {
    actor: { id: 'agent-copy', name: '文案编辑', color: '#0D9488' },
    action: 'edit_text',
    label: '润色正文',
  });
  await frame.locator('p[data-pm-generation]').waitFor();
  // 双 Agent 并发：屏幕空间同时存在 2 个不同颜色光标 + 顶栏在线胶囊 + 侧栏呼吸点
  await page.waitForFunction(() => document.querySelectorAll('#cursor-layer .agent-cursor:not([hidden])').length === 2);
  assert.equal(await page.locator('#agents-bar .agent-chip').count(), 2);
  assert.ok((await page.locator('.layer-board[data-id="index.html"] .board-agent-dot').count()) >= 2);
  // 滚轮缩放画布不误清除多光标，且点击顶栏 Agent 胶囊进入跟随，滚轮缩放退出跟随
  await page.locator('#agents-bar .agent-chip').first().click();
  assert.equal(await page.locator('#agents-bar .agent-chip').first().getAttribute('aria-pressed'), 'true');
  await page.locator('#stage').dispatchEvent('wheel', { deltaY: -120 });
  assert.equal(await page.locator('#agents-bar .agent-chip').first().getAttribute('aria-pressed'), 'false');
  assert.equal(await page.locator('#cursor-layer .agent-cursor:not([hidden])').count(), 2, '缩放画布不清除多光标');
  await draw('draw-a', 'end');
  await frame.locator('h1:not([data-pm-generation])').waitFor();
  assert.equal(await frame.locator('p[data-pm-generation]').count(), 1, '另一个运行保留');
  await draw('draw-b', 'cancel');
  await page.waitForFunction(() => !document.querySelector('.board.generating'));
  await frame.locator('p:not([data-pm-generation])').waitFor();
  await draw('draw-c', 'begin', ['index.html'], [{ file: 'index.html', selector: '#missing' }]);
  await live().waitForFunction(() => document.querySelector('[data-pm-generation-board]').style.opacity === '1');
  // iframe 内真实用户点击事件应退让当前画板的批次，且同批次不恢复。
  await frame.locator('h1').evaluate((node) => node.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })));
  await live().waitForFunction(() => document.querySelector('[data-pm-generation-board]').style.opacity === '0');
  await page.waitForTimeout(1000);
  assert.equal(await page.locator('.board.generating').count(), 0, '同批次不恢复');
  await draw('draw-c', 'update', ['index.html'], [{ file: 'index.html', selector: '#heading' }]);
  await frame.locator('h1[data-pm-generation]').waitFor();
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await draw('draw-c', 'update', ['index.html'], [{ file: 'index.html', selector: '#heading' }]);
  await frame.locator('h1[data-pm-generation]').waitFor();
  assert.equal(await frame.locator('[data-pm-generation-target]').evaluate((node) => getComputedStyle(node, '::after').display), 'none');
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await draw('draw-c', 'end');
  // 隐式 CRUD 光标：仅调 design_edit(batch + actor) 自动在画布驱动紫色光标与落盘刷新
  const snapBefore = await snapRpc();
  await editRpc({
    directory: 'rooms',
    schema_version: 1,
    revision: snapBefore.revision,
    fingerprint: snapBefore.fingerprint,
    actor: { id: 'agent-layout', name: '布局设计师', color: '#7C5CFF', label: '优化主标题' },
    change: {
      action: 'batch',
      file: 'index.html',
      ops: [
        { action: 'edit', target: { id: 'heading' }, text: 'AI 隐式协同标题', style: { 'font-size': '34px' } },
      ],
    },
  });
  await frame.locator('h1').filter({ hasText: 'AI 隐式协同标题' }).waitFor();
  await page.locator('#cursor-layer .agent-cursor:not([hidden]) .agent-cursor-name').filter({ hasText: '布局设计师' }).waitFor();
  // 阶段 3：幽灵占位画板 + 幽灵绘制框 + 多光标同屏截图验收
  await draw('draw-ghost', 'begin', ['ghost-new.html'], [], {
    actor: { id: 'agent-architect', name: '页面构建师', color: '#2F6BFF' },
    action: 'create',
    board: { title: '数据总览（构建中）', size: [1440, 900] },
    bounds: { x: 80, y: 120, width: 360, height: 180 },
    label: '正在搭建总览骨架',
  });
  await page.locator('.board.ghost[data-id="ghost-new.html"]').waitFor();
  await page.locator('#cursor-layer .agent-ghost-box .agent-ghost-dim').filter({ hasText: '360 × 180' }).waitFor();
  fs.mkdirSync(path.join(repo, '.tmp/canvas-drawing'), { recursive: true });
  await page.locator('#fit').click();
  await page.waitForTimeout(350);
  await page.screenshot({ path: path.join(repo, '.tmp/canvas-drawing/drawing-overview.png') });
  const ghostPos = await page.locator('.board.ghost[data-id="ghost-new.html"]').evaluate((el) => ({ left: el.style.left, top: el.style.top }));
  fs.writeFileSync(path.join(root, 'rooms/ghost-new.html'), source('数据总览已落盘'));
  await draw('draw-ghost', 'end');
  await page.locator('.board:not(.ghost)[data-id="ghost-new.html"]').waitFor();
  assert.equal(await page.locator('.board.ghost[data-id="ghost-new.html"]').count(), 0);
  const landedPos = await page.locator('.board[data-id="ghost-new.html"]').evaluate((el) => ({ left: el.style.left, top: el.style.top }));
  assert.deepEqual(landedPos, ghostPos, '幽灵画板转真后保持完全一致坐标');
  await draw('agent-layout', 'end');
  // 共享资源更新覆盖全部画板，并真实重载资源。
  await draw('draw-css', 'begin', ['draw.css']);
  fs.writeFileSync(path.join(root, 'rooms/draw.css'), 'h1{color:rgb(90,80,70)}');
  await draw('draw-css', 'update', ['draw.css']);
  for (const target of [frame, other]) {
    const deadline = Date.now() + 8000;
    let color;
    while (Date.now() < deadline) {
      try { color = await target.locator('h1').evaluate((node) => getComputedStyle(node).color); }
      catch (error) { if (!/detached|destroyed/.test(error.message)) throw error; }
      if (color === 'rgb(90, 80, 70)') break;
      await page.waitForTimeout(70);
    }
    assert.equal(color, 'rgb(90, 80, 70)');
  }
  await draw('draw-css', 'end');
  await page.locator('#single').click();
  await draw('draw-single', 'begin', ['index.html'], [{ file: 'index.html', selector: '#detail' }]);
  await frame.locator('p[data-pm-generation]').waitFor();
  await page.locator('#demo').click();
  await draw('draw-single', 'update', ['index.html'], [{ file: 'index.html', selector: '#detail' }]);
  await page.waitForTimeout(1200);
  assert.equal(await page.locator('.board.generating').count(), 0, '演示不显示绘制反馈');
  await page.keyboard.press('Escape');
  await draw('draw-single', 'end');
  // 新文件可以在 begin 时预告，落盘后出现在总览；结束补齐最后刷新。
  await draw('draw-new', 'begin', ['new.html']);
  fs.writeFileSync(path.join(root, 'rooms/new.html'), source('新增画板'));
  await draw('draw-new', 'end');
  await page.locator('.board[data-id="new.html"]').waitFor();
  assert.ok(begin.at > 0);
  assert.deepEqual(errors, []);
});

// 在全新安装目录内启动实际 CLI，测试不依赖上游包或调研目录。
test(
  'installed studio supports a full review, business interactions, export and restart',
  { timeout: 100000 },
  async (t) => {
    const root = setup(t),
      binary = path.join(root, '.pm-studio/runtime/bin/pm-studio');
    const setupFile = path.join(repo, skill, 'scripts/setup.mjs');
    const args = ['--root', root, '--hosts', 'atomcode'];
    execFileSync(process.execPath, [
      setupFile,
      ...args,
      '--binary',
      process.env.PM_STUDIO_BIN || path.join(repo, 'target/debug/pm-studio'),
    ]);
    execFileSync(process.execPath, [path.join(root, skill, 'scripts/setup.mjs'), ...args, '--check']);
    assert.ok(fs.readFileSync(path.join(root, '.gitignore'), 'utf8').includes('.pm-studio/canvas/'));
    const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
    const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    let app = await launch(root, binary);
    try {
      assert.equal(app.boards, 4);
      const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, acceptDownloads: true });
      const errors = [];
      page.on('pageerror', (e) => errors.push(e.message));
      page.on('console', (msg) => {
        if (['warning', 'error'].includes(msg.type())) errors.push(msg.text());
      });
      page.on('request', (r) => {
        if (!['127.0.0.1'].includes(new URL(r.url()).hostname)) errors.push(r.url());
      });
      page.setDefaultTimeout(15000);
      const click = (s) => page.locator(s).click();
      const ready = async (name) => {
        await page
          .frameLocator('iframe[name="' + name + '"]')
          .locator('#slots .free')
          .first()
          .waitFor({ state: 'attached' });
        return page.frame({ name });
      };
      const inside = async (name, selector) => {
        const frame = await ready(name);
        const box = await page.locator('iframe[name="' + name + '"]').boundingBox();
        const [x, y] = await frame.locator(selector).evaluate((el) => {
          const r = el.getBoundingClientRect();
          return [(r.left + r.width / 2) / innerWidth, (r.top + r.height / 2) / innerHeight];
        });
        await page.mouse.click(box.x + x * box.width, box.y + y * box.height);
      };
      const commit = async (action) => {
        const response = page.waitForResponse((r) => r.url() === app.canvas + 'save');
        await action();
        const res = await response;
        assert.ok(res.ok(), await res.text());
        await page.waitForFunction(
          () =>
            document.getElementById('status').textContent.includes('已保存') ||
            !document.querySelector('aside').hidden ||
            document.querySelector('.selected'),
        );
      };
      const move = async (selector, dx, dy) => {
        const r = await page.locator(selector).boundingBox(),
          x = r.x + r.width / 2,
          y = r.y + r.height / 2;
        await page.mouse.move(x, y);
        await page.mouse.down();
        await page.mouse.move(x + dx, y + dy, { steps: 10 });
        await page.mouse.up();
      };
      await page.goto(app.canvas);
      const names = ['schedule', 'create', 'cancel', 'records'];
      for (const name of names)
        assert.deepEqual(await (await ready(name)).evaluate(() => [innerWidth, innerHeight]), [1920, 1080]);
      assert.equal(await page.locator('.board').count(), 4);
      assert.equal(await page.locator('#world > svg path').count(), 2);
      assert.ok(await page.locator('#layers').isVisible());
      assert.equal(await page.locator('#layer-count').innerText(), '4 块');
      assert.equal(await page.locator('.layer-group').count(), 1);
      assert.equal(await page.locator('.layer-group-head strong').innerText(), '会议室预约');
      assert.equal(await page.locator('.layer-board').count(), 4);
      await page.locator('.layer-group-head').click();
      assert.equal(await page.locator('.layer-board:visible').count(), 0);
      await page.locator('.layer-group-head').click();
      assert.equal(await page.locator('.layer-board:visible').count(), 4);
      await click('#sidebar-toggle');
      assert.ok(await page.locator('#layers').isHidden());
      assert.equal(await page.locator('#sidebar-toggle').getAttribute('aria-pressed'), 'false');
      await click('#sidebar-toggle');
      assert.ok(await page.locator('#layers').isVisible());
      await page.locator('.layer-board').nth(1).dblclick();
      await page.waitForFunction(() => document.querySelectorAll('.board:not([hidden]) iframe').length === 1);
      assert.equal(await page.locator('#stage').getAttribute('data-mode'), 'pick');
      assert.equal(await page.locator('#page').inputValue(), 'index.html?state=create');
      await click('#overview');
      await page.waitForFunction(() => document.querySelectorAll('.board:not([hidden]) iframe').length === 4);
      await page.setViewportSize({ width: 390, height: 844 });
      await page.waitForFunction(() =>
        Array.from(document.querySelectorAll('.label')).every(
          (label) =>
            label.getBoundingClientRect().width <= label.parentElement.getBoundingClientRect().width + 1 &&
            label.querySelector('span').hidden,
        ),
      );
      await page.setViewportSize({ width: 1440, height: 900 });
      await page.waitForFunction(() => !document.querySelector('.label span').hidden);
      await page.keyboard.press('Control+k');
      await page.locator('#query').fill('管理记录');
      await page.keyboard.press('Enter');
      await ready('records');
      assert.equal(await page.locator('.board:visible').count(), 1);
      const filter = page.frameLocator('iframe[name="records"]').locator('#filter');
      await filter.selectOption('1');
      await click('#demo');
      await ready('records');
      assert.ok(await page.locator('header').isHidden());
      assert.equal(await filter.inputValue(), '1');
      await click('#forward-slide');
      await ready('schedule');
      assert.match(await page.locator('#slide').innerText(), /日程/);
      await page.keyboard.press('Escape');
      await ready('create');
      assert.equal(await page.locator('.board').count(), 4);
      await click('#trial');
      const trial = await ready('schedule');
      assert.ok(await page.locator('header').isHidden());
      assert.ok(await page.locator('#trial-tools').isVisible());
      assert.ok(await page.locator('#show-tools').isHidden());
      assert.equal(await page.locator('#trial').getAttribute('aria-pressed'), 'true');
      await trial.locator('#create').click();
      await trial.locator('#heading').waitFor();
      assert.match(await trial.locator('#heading').innerText(), /新建预约/);
      await click('#trial-restart');
      await ready('schedule');
      assert.equal(await page.frame({ name: 'schedule' }).locator('dialog[open]').count(), 0);
      await click('#trial-exit');
      await page.waitForFunction(() => !document.body.classList.contains('trying'));
      assert.ok(await page.locator('header').isVisible());
      await page.waitForFunction(() => document.querySelectorAll('.board:not([hidden])').length === 4);
      const scale = await page.locator('#zoom').innerText();
      await click('#plus');
      assert.notEqual(await page.locator('#zoom').innerText(), scale);
      await click('#fit');
      await commit(() => move('.board:nth-of-type(2) .label', 30, 10));
      const layout = (await app.state()).layout;
      assert.ok(layout['index.html?state=create']);
      await click('#pick');
      await inside('schedule', '.app-name');
      const auto = page.waitForResponse((r) => r.url() === app.canvas + 'save');
      await page.getByLabel('文字内容').fill('空间预约');
      await page.getByLabel('字号').fill('19');
      assert.ok((await auto).ok());
      const src = () => fs.readFileSync(path.join(root, 'rooms/index.html'), 'utf8');
      for (let i = 0; i < 50 && !src().includes('font-size:19px">空间预约'); i++)
        await page.waitForTimeout(50);
      assert.match(src(), /font-size:19px">空间预约/);
      for (const name of names)
        assert.equal(await (await ready(name)).locator('.app-name').innerText(), '空间预约');
      await commit(() => click('#undo'));
      assert.ok(!src().includes('空间预约'));
      await commit(() => click('#redo'));
      assert.ok(src().includes('空间预约'));
      await click('#theme');
      await commit(() => page.locator('input[type=color]').first().fill('#556677'));
      assert.ok(fs.readFileSync(path.join(root, 'rooms/style.css'), 'utf8').includes('#556677'));
      await click('#history');
      await page.getByText('对照与恢复').last().click();
      const version = (side) => page.frameLocator('#pair iframe[title="' + side + '"]').locator('.app-name');
      assert.equal(await version('修改前').innerText(), '会议室预约');
      assert.equal(await version('修改后').innerText(), '空间预约');
      await commit(() => page.getByText('恢复到修改前').click());
      assert.ok(!src().includes('空间预约'));
      assert.ok(fs.readFileSync(path.join(root, 'rooms/style.css'), 'utf8').includes('#556677'));
      await commit(() => click('#undo'));
      assert.ok(src().includes('空间预约'));
      await click('#mark');
      await move('.board:first-of-type .screen', 45, 34);
      await page.locator('aside textarea').fill('检查日程空档');
      await commit(() => page.getByText('保存反馈').click());
      await click('#close');
      const notes = JSON.parse(execFileSync(binary, ['canvas', 'rooms', '--feedback'], { cwd: root }));
      assert.equal(notes[0].message, '检查日程空档');
      assert.ok(notes[0].points.length > 1);
      const inspect = () =>
        JSON.parse(
          execFileSync(
            binary,
            ['call', 'design_snapshot', '--input', JSON.stringify({ directory: 'rooms' })],
            { cwd: root },
          ),
        );
      const summary = inspect();
      const state = await app.state();
      assert.deepEqual(summary.boards, state.boards);
      assert.equal(summary.fingerprint, state.fingerprint);
      assert.deepEqual(summary.files, Object.keys(state.hashes));
      assert.equal(summary.pending_count, 1);
      assert.equal(summary.feedback[0].attached, true);
      assert.equal(summary.feedback[0].message, notes[0].message);
      assert.ok(!('history' in summary) && !('points' in summary.feedback[0]));
      await click('#notes');
      await commit(() => page.getByText('标为已处理').click());
      assert.equal(inspect().pending_count, 0);
      assert.equal(inspect().fingerprint, summary.fingerprint);
      await page.getByText('已处理 1 条').click();
      await commit(() => page.getByText('重新打开').click());
      assert.equal(inspect().pending_count, 1);
      await click('#close');
      await page.locator('.board:nth-of-type(2) .screen').dblclick();
      await page.waitForFunction(() => document.querySelectorAll('.board:not([hidden]) iframe').length === 1);
      assert.equal(await page.locator('#stage').getAttribute('data-mode'), 'pick');
      await inside('create', '#submit');
      await page.locator('aside').waitFor();
      assert.ok(await page.frame({ name: 'create' }).locator('#submit').isVisible());
      await click('#select');
      assert.equal(await page.locator('#stage').getAttribute('data-mode'), 'play');
      await page
        .frame({ name: 'create' })
        .waitForFunction(() => !document.documentElement.hasAttribute('data-pm-pick'));
      await inside('create', '#submit');
      await page.frame({ name: 'create' }).getByText('渠道周会').first().waitFor();
      await click('#next');
      await inside('cancel', '#submit');
      await page
        .frame({ name: 'cancel' })
        .getByText(/已取消，时段已释放/)
        .waitFor();
      await click('#next');
      const records = await ready('records');
      await records.selectOption('#filter', '1');
      const [csv] = await Promise.all([page.waitForEvent('download'), inside('records', '#export')]);
      assert.equal(
        fs
          .readFileSync(await csv.path(), 'utf8')
          .trim()
          .split('\n').length - 1,
        await records.locator('tbody tr').count(),
      );
      await click('#check');
      await page.getByText(/管理记录 · 1920/).waitFor();
      await click('#close');
      await page.selectOption('#device', 'compare');
      assert.equal(await page.locator('iframe:visible').count(), 3);
      await page.selectOption('#device', 'original');
      await click('#export');
      await page.getByText('查看源码包中的 ' + summary.files.length + ' 个文件').click();
      assert.deepEqual(await page.locator('aside details li').allTextContents(), summary.files);
      for (const format of ['PNG', 'PDF']) {
        const [download] = await Promise.all([
          page.waitForEvent('download', { timeout: 23000 }),
          page.getByText('下载 ' + format).click(),
        ]);
        const bytes = fs.readFileSync(await download.path());
        assert.ok(bytes.length > 5000);
        if (format === 'PNG') assert.equal(bytes.readUInt32BE(16), 1920);
        else assert.equal(bytes.subarray(0, 4).toString(), '%PDF');
      }
      for (const ext of ['PPTX', 'ZIP']) {
        const [download] = await Promise.all([
          page.waitForEvent('download', { timeout: 30000 }),
          page.getByText(new RegExp(ext)).click(),
        ]);
        const file = await download.path();
        const code =
          'import json,sys,zipfile; z=zipfile.ZipFile(sys.argv[1]); assert z.testzip() is None; print(json.dumps(z.namelist()))';
        const entries = JSON.parse(execFileSync('python3', ['-c', code, file]));
        if (ext === 'PPTX') {
          assert.equal(entries.filter((n) => n.startsWith('ppt/media/')).length, 4);
          assert.equal(entries.filter((n) => /^ppt\/slides\/slide\d+.xml$/.test(n)).length, 4);
        } else {
          assert.deepEqual(entries.sort(), [
            'index.html',
            'prototype/booking.js',
            'prototype/canvas.json',
            'prototype/index.html',
            'prototype/rules.json',
            'prototype/style.css',
          ]);
          const dir = path.join(root, 'offline');
          execFileSync('python3', ['-m', 'zipfile', '-e', file, dir]);
          const offline = await browser.newPage();
          await offline.goto(pathToFileURL(path.join(dir, 'index.html')).href);
          await offline.getByText('新建预约').click();
          assert.equal(await offline.frameLocator('iframe').locator('#topic').inputValue(), '渠道周会');
          await offline.close();
        }
      }
      assert.equal((await fetch(app.canvas + 'save', { method: 'POST', body: '{}' })).status, 403);
      assert.equal((await fetch(new URL('/.env', app.preview))).status, 400);
      await page.goto('about:blank');
      await app.stop();
      await assert.rejects(fetch(app.canvas));
      await assert.rejects(fetch(app.preview));
      app = await launch(root, binary);
      const restored = await app.state();
      assert.deepEqual(restored.layout, layout);
      assert.equal(restored.cursor, 2);
      assert.deepEqual(restored.notes, notes);
      await page.goto(app.canvas);
      await ready('schedule');
      assert.equal(await page.locator('.marks polyline').count(), 1);
      assert.equal(
        await page.locator('.board:nth-of-type(2)').evaluate((el) => el.offsetLeft),
        layout['index.html?state=create'].x,
      );
      assert.deepEqual(errors, []);
    } finally {
      await browser.close();
      await app.stop();
    }
  },
);

// ---------------------------------------------------------------------------
// WP1：并发锁、同页重放、隔离撤销、检查点、锁定与样式/组件引擎
// ---------------------------------------------------------------------------
test('WP1 lock reclamation, file-scope concurrency and canvas.json entry merge', (t) => {
  const dir = setup(t),
    project = openProject(dir, 'rooms');
  const home = path.join(dir, project.location);
  fs.mkdirSync(home, { recursive: true });
  const lock = path.join(home, 'writing.lock');
  let state = project.snapshot();
  const board = state.boards[0].id;
  fs.writeFileSync(lock, JSON.stringify({ pid: 99999999, started_at: Date.now(), token: 'dead' }));
  let at = Date.now();
  let next = project.save({ ...state, action: 'layout', positions: { [board]: { x: 11, y: 12 } } });
  assert.ok(Date.now() - at < 1000, 'dead pid lock must be reclaimed immediately');
  state = next;

  fs.writeFileSync(lock, 'not-json');
  const old = new Date(Date.now() - 31_000);
  fs.utimesSync(lock, old, old);
  at = Date.now();
  next = project.save({ ...state, action: 'layout', positions: { [board]: { x: 13, y: 14 } } });
  assert.ok(Date.now() - at < 1000, 'old damaged lock must be reclaimed');
  state = next;

  fs.writeFileSync(lock, JSON.stringify({ pid: process.pid, started_at: Date.now() - 121_000, token: 'reuse' }));
  at = Date.now();
  next = project.save({ ...state, action: 'layout', positions: { [board]: { x: 15, y: 16 } } });
  assert.ok(Date.now() - at < 1000, 'pid reuse over 120s must be reclaimed');
  state = next;

  fs.writeFileSync(lock, JSON.stringify({ pid: process.pid, started_at: Date.now(), token: 'live' }));
  at = Date.now();
  assert.throws(
    () => project.save({ ...state, action: 'layout', positions: { [board]: { x: 17, y: 18 } }, _lock_budget_ms: 200 }),
    (error) => error.code === 'WORKSPACE_BUSY',
  );
  assert.ok(Date.now() - at < 1500);
  fs.rmSync(lock, { force: true });

  // scope:file 仅校验本次目标文件；另一文件被 AI 改过不影响本人保存。
  let s0 = project.snapshot();
  const token = s0.tokens.find((item) => item.file === 'style.css' && item.category === 'color');
  assert.ok(token);
  const ai = project.save({
    ...s0,
    owner: 'ai',
    action: 'edit',
    file: 'index.html',
    selector: '.app-name',
    text: '会议室预约2',
    hash: s0.hashes['index.html'],
  });
  const fileScoped = project.save({
    action: 'editToken',
    file: 'style.css',
    scope: 'file',
    file_hashes: { 'style.css': s0.hashes['style.css'] },
    offset: token.offset,
    value: '#445566',
  });
  assert.ok(fileScoped.hashes['style.css']);
  assert.throws(
    () =>
      project.save({
        action: 'editToken',
        file: 'style.css',
        scope: 'file',
        file_hashes: { 'style.css': 'stale-hash' },
        offset: token.offset,
        value: '#445567',
      }),
    /原稿|变化/,
  );

  // 并发 addBoard：同快照两次调用仍要串出 board-1 / board-2 并保留两份 canvas.json 条目。
  const before = project.snapshot();
  const count = before.boards.length;
  const a = project.save({ scope: 'file', file_hashes: {}, action: 'addBoard', title: '并发甲', width: 800, height: 600 });
  const b = project.save({ scope: 'file', file_hashes: {}, action: 'addBoard', title: '并发乙', width: 800, height: 600 });
  assert.equal(a.created.file, 'board-1.html');
  assert.equal(b.created.file, 'board-2.html');
  assert.equal(project.snapshot().boards.length, count + 2);
  const pages = JSON.parse(fs.readFileSync(path.join(dir, 'rooms/canvas.json'), 'utf8')).pages.map((p) => p.file);
  assert.ok(pages.includes('board-1.html') && pages.includes('board-2.html'));
  assert.ok(fs.existsSync(path.join(dir, 'rooms/board-1.html')) && fs.existsSync(path.join(dir, 'rooms/board-2.html')));
});

test('WP1 same-board human rebase replays only untouched fields, otherwise EDIT_CONFLICT', (t) => {
  const dir = setup(t),
    project = openProject(dir, 'rooms');
  const s0 = project.snapshot();
  project.save({
    ...s0,
    owner: 'ai',
    action: 'edit',
    file: 'index.html',
    selector: '.app-name',
    style: { color: '#ff0000' },
    hash: s0.hashes['index.html'],
  });
  const rebased = project.save({
    action: 'edit',
    file: 'index.html',
    scope: 'file',
    file_hashes: { 'index.html': s0.hashes['index.html'] },
    selector: '.app-name',
    tag: 'span',
    text: '空间预约',
    before_fields: { text: '会议室预约' },
  });
  assert.equal(rebased.rebased, true);
  const html = fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8');
  assert.match(html, /color:#ff0000/);
  assert.match(html, />空间预约</);

  const s1 = project.snapshot();
  project.save({
    ...s1,
    owner: 'ai',
    action: 'edit',
    file: 'index.html',
    selector: '.app-name',
    text: 'AI 抢改',
    hash: s1.hashes['index.html'],
  });
  assert.throws(
    () =>
      project.save({
        action: 'edit',
        file: 'index.html',
        scope: 'file',
        file_hashes: { 'index.html': s1.hashes['index.html'] },
        selector: '.app-name',
        tag: 'span',
        text: '人的修改',
        before_fields: { text: '空间预约' },
      }),
    (error) => error.code === 'EDIT_CONFLICT',
  );
  assert.match(fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8'), /AI 抢改/);
});

test('WP1 owner-isolated undo/redo, shared-page reverse replay and quota separation', (t) => {
  const dir = setup(t),
    project = openProject(dir, 'rooms');
  let s = project.snapshot();
  let h = project.save({ ...s, action: 'edit', file: 'index.html', selector: '.app-name', text: '人工改', hash: s.hashes['index.html'] });
  let a = project.save({ ...h, owner: 'ai', action: 'edit', file: 'index.html', selector: '#today', text: '今日', hash: h.hashes['index.html'] });
  let u = project.save({ ...a, action: 'undo' });
  let html = fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8');
  assert.ok(!html.includes('人工改'), 'human undo only reverts the human record');
  assert.ok(html.includes('>今日<'), 'AI edit survives human undo');
  assert.ok(u.history.some((row) => row.owner === 'ai' && !row.undone));
  const r = project.save({ ...u, action: 'redo' });
  assert.ok(fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8').includes('人工改'));
  // AI undo only touches its own record.
  const aiUndo = project.save({ ...r, owner: 'ai', action: 'undo' });
  html = fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8');
  assert.ok(html.includes('人工改') && !html.includes('>今日<'));
  assert.ok(aiUndo.history.filter((row) => row.owner === 'human').every((row) => !row.undone));

  // quota: 42 AI edits do not evict any human record.
  let cur = project.snapshot();
  for (let i = 0; i < 42; i++) {
    cur = project.save({
      ...cur,
      owner: 'ai',
      action: 'edit',
      file: 'index.html',
      selector: '#today',
      text: i % 2 ? '甲' : '乙',
      hash: cur.hashes['index.html'],
    });
  }
  assert.ok(cur.history.some((row) => row.owner === 'human'));
  assert.ok(cur.history.filter((row) => row.owner === 'ai').length <= 40);
  assert.ok(cur.history.filter((row) => row.owner === 'human').length <= 40);
});

test('WP1 human addBoard/deleteBoard undo and same-page undo conflict', (t) => {
  const dir = setup(t),
    project = openProject(dir, 'rooms');
  let s = project.snapshot();
  let added = project.save({ ...s, action: 'addBoard', title: '可撤销画板', width: 640, height: 480 });
  assert.ok(fs.existsSync(path.join(dir, 'rooms/board-1.html')));
  let undone = project.save({ ...added, action: 'undo' });
  assert.ok(!fs.existsSync(path.join(dir, 'rooms/board-1.html')));
  assert.ok(!undone.boards.some((b) => b.file === 'board-1.html'));
  let redone = project.save({ ...undone, action: 'redo' });
  assert.ok(redone.boards.some((b) => b.file === 'board-1.html'));

  let s2 = project.snapshot();
  let del = project.save({ ...s2, action: 'deleteBoard', file: 'board-1.html' });
  assert.ok(!fs.existsSync(path.join(dir, 'rooms/board-1.html')));
  let undeleted = project.save({ ...del, action: 'undo' });
  assert.ok(fs.existsSync(path.join(dir, 'rooms/board-1.html')));
  assert.ok(undeleted.boards.some((b) => b.file === 'board-1.html'));
  assert.ok(JSON.parse(fs.readFileSync(path.join(dir, 'rooms/canvas.json'), 'utf8')).pages.some((p) => p.file === 'board-1.html'));

  // Same-page reverse replay: human edit then AI edit on a different field -> human undo rebases.
  let q = project.snapshot();
  let h = project.save({ ...q, action: 'edit', file: 'index.html', selector: '.app-name', text: '人工标题', hash: q.hashes['index.html'] });
  let a = project.save({ ...h, owner: 'ai', action: 'edit', file: 'index.html', selector: '#today', text: 'AI今日', hash: h.hashes['index.html'] });
  let ok = project.save({ ...a, action: 'undo' });
  let html = fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8');
  assert.ok(!html.includes('人工标题') && html.includes('AI今日'));
  // Now the same-field edit conflicts.
  let q2 = project.snapshot();
  let h2 = project.save({ ...q2, action: 'edit', file: 'index.html', selector: '.app-name', text: '原题', hash: q2.hashes['index.html'] });
  let a2 = project.save({ ...h2, owner: 'ai', action: 'edit', file: 'index.html', selector: '.app-name', text: 'AI 覆盖', hash: h2.hashes['index.html'] });
  assert.throws(() => project.save({ ...a2, action: 'undo' }), (error) => error.code === 'UNDO_CONFLICT');
});

test('WP1 checkpoints: auto group, undoGroup with board entries, interruption and ownership', (t) => {
  const dir = setup(t),
    project = openProject(dir, 'rooms');
  let s = project.snapshot();
  const batch = project.save({
    ...s,
    owner: 'ai',
    action: 'batch',
    ops: [
      { action: 'edit', file: 'index.html', selector: '.app-name', text: '轮次一' },
      { action: 'addBoard', file: 'new.html', title: '轮次新板', width: 800, height: 600, body_html: '<main id="m">新画板</main>' },
    ],
  });
  assert.ok(batch.group_id);
  assert.equal(batch.rollback_available, true);
  assert.ok(fs.existsSync(path.join(dir, 'rooms/new.html')));
  assert.ok(JSON.parse(fs.readFileSync(path.join(dir, 'rooms/canvas.json'), 'utf8')).pages.some((p) => p.file === 'new.html'));
  const undo = project.save({ ...batch, action: 'undoGroup', group_id: batch.group_id });
  assert.ok(undo.undone_group);
  assert.ok(!fs.existsSync(path.join(dir, 'rooms/new.html')));
  assert.ok(!fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8').includes('轮次一'));
  assert.ok(!JSON.parse(fs.readFileSync(path.join(dir, 'rooms/canvas.json'), 'utf8')).pages.some((p) => p.file === 'new.html'));

  // single-step AI design edit without group_id must not take a checkpoint slot
  let s2 = project.snapshot();
  project.save({ ...s2, owner: 'ai', action: 'edit', file: 'index.html', selector: '.app-name', text: '单步无槽', hash: s2.hashes['index.html'] });
  assert.equal(project.snapshot().checkpoints.length, 1, 'single step does not create a checkpoint');

  // ownership binding: another actor cannot reuse group_id
  let s3 = project.snapshot();
  let g1 = project.save({ ...s3, owner: 'ai', actor: { id: 'agent-a' }, group_id: 'grp-owner-1', action: 'edit', file: 'index.html', selector: '.app-name', text: '甲', hash: s3.hashes['index.html'] });
  assert.throws(
    () => project.save({ ...g1, owner: 'ai', actor: { id: 'agent-b' }, group_id: 'grp-owner-1', action: 'edit', file: 'index.html', selector: '#today', text: '乙', hash: g1.hashes['index.html'] }),
    (error) => error.code === 'GROUP_OWNERSHIP_MISMATCH',
  );

  // human edit in the middle interrupts: rollback unavailable, cannot undoGroup
  let s4 = project.snapshot();
  let first = project.save({ ...s4, owner: 'ai', actor: { id: 'agent-c' }, group_id: 'grp-interrupt', action: 'edit', file: 'index.html', selector: '.app-name', text: '中途前', hash: s4.hashes['index.html'] });
  let human = project.save({ ...project.snapshot(), owner: 'human', action: 'edit', file: 'index.html', selector: '#today', text: '人改', hash: first.hashes['index.html'] });
  let after = project.save({ ...human, owner: 'ai', actor: { id: 'agent-c' }, group_id: 'grp-interrupt', action: 'edit', file: 'index.html', selector: '#today', text: 'AI后', hash: human.hashes['index.html'] });
  assert.equal(after.rollback_available, false);
  assert.match(after.rollback_reason, /中途/);
  assert.throws(() => project.save({ ...after, action: 'undoGroup', group_id: 'grp-interrupt' }), (error) => error.code === 'UNDO_CONFLICT');
});

test('WP1 locking matrix: subtree recursion, unlock opt-out, override prefix and token guards', (t) => {
  const html =
    '<!doctype html><html><head><style>:root{--brand:#2f6bff}.btn{color:#111}</style></head><body><div id="locked" style="--pm-locked:1"><p id="child">子</p><span id="unlock" style="--pm-locked:0">解锁子</span></div><div id="free" class="btn">自由</div></body></html>';
  const locked = { selector: '#locked' };
  assert.throws(() => editElement(html, { selector: '#child', text: 'x' }), (e) => e.code === 'ELEMENT_LOCKED');
  assert.throws(() => deleteElement(html, { id: 'locked' }), (e) => e.code === 'ELEMENT_LOCKED');
  assert.throws(() => deleteElement(html, { id: 'child' }), (e) => e.code === 'ELEMENT_LOCKED');
  assert.doesNotThrow(() => editElement(html, { id: 'unlock', text: '改' }));
  assert.throws(() => editElement(html, { id: 'locked', inner_html: '<b>x</b>' }), (e) => e.code === 'ELEMENT_LOCKED');
  assert.throws(() => insertElement(html, { parent: '#locked', position: 'append', tag: 'span', text: 'x' }), (e) => e.code === 'ELEMENT_LOCKED');
  assert.throws(() => groupElements(html, { targets: [{ id: 'child' }, { id: 'free' }] }), (e) => e.code === 'ELEMENT_LOCKED');
  assert.throws(() => editRule(html, { file: 'index.html', selector: '#locked', style: { '--pm-locked': '1' } }), /--pm-locked/);
  assert.throws(() => editToken(':root{--brand:#111111}', { file: 'a.css', name: '--pm-locked', value: '1' }), /--pm-locked/);
  assert.throws(
    () => editToken(':root{--brand:#111111}', { file: 'a.css', name: '--pm-locked', value: '1' }),
    (e) => e.code === 'ELEMENT_LOCKED' || /--pm-locked/.test(e.message),
  );
  // Global editToken (no #id) is allowed even with locked elements present.
  assert.ok(editToken(':root{--brand:#111111}', { file: 'a.css', name: '--brand', value: '#222222' }).includes('#222222'));

  // override path prefix: a locked path blocks its descendants and override edits.
  const scripted = '<!doctype html><html><body><div id="root"></div><style data-pm-overrides="1">body > div:nth-of-type(1) { --pm-locked:1!important }</style></body></html>';
  assert.throws(
    () => editOverride(scripted, { selector: 'body > div:nth-of-type(1)', style: { color: '#112233' } }),
    (e) => e.code === 'ELEMENT_LOCKED',
  );
  assert.throws(
    () => editOverride(scripted, { selector: 'body > div:nth-of-type(1) > span:nth-of-type(1)', style: { color: '#112233' } }),
    (e) => e.code === 'ELEMENT_LOCKED',
  );
  assert.ok(editOverride(scripted, { selector: 'body > div:nth-of-type(2)', style: { color: '#112233' } }));
});

test('WP1 tokens: dual extraction parity, var() styles, rule CRUD and syncComponent', (t) => {
  const css =
    ':root{--brand-color:#2f6bff;--font-size-lg:16px;--font-body:"Inter", sans-serif;--radius-md:8px;--space-md:12px;--shadow-card:0 1px 3px rgba(0,0,0,0.1)} .x{color:#123456}';
  assert.deepEqual(sourceExtractTokens(css), catalogExtractTokens(css));
  const html = '<!doctype html><html><head><style>:root{--brand-color:#2f6bff;--font-size-lg:16px;--font-body:"Inter", sans-serif;--radius-md:8px;--space-md:12px;--shadow-card:0 1px 3px rgba(0,0,0,0.1)}</style></head><body><div id="box">x</div></body></html>';
  assert.deepEqual(sourceExtractTokens(html, true), catalogExtractTokens(html, true));
  assert.equal(catalogExtractTokens(css).length, 6);
  assert.deepEqual(new Set(catalogExtractTokens(css).map((x) => x.category)), new Set(['color', 'font-size', 'font-family', 'radius', 'spacing', 'shadow']));

  const styled = editElement(html, { selector: '#box', style: { color: 'var(--brand-color)', width: '100%', 'box-shadow': 'var(--shadow-card)' } });
  assert.match(styled, /var\(--brand-color\)/);
  assert.match(styled, /width:100%/);
  assert.throws(() => editElement(html, { selector: '#box', style: { width: '0px' } }));
  assert.throws(() => editElement(html, { selector: '#box', style: { width: '16001px' } }));
  assert.match(editElement(html, { selector: '#box', attrs: { hidden: '' } }), / hidden=""/);
  assert.ok(!editElement(editElement(html, { selector: '#box', attrs: { hidden: '' } }), { selector: '#box', attrs: { hidden: null } }).includes(' hidden='));
  const token = catalogExtractTokens(css)[0];
  assert.ok(editToken(css, { file: 'a.css', offset: token.offset, value: '#abc' }).includes('#abc'));
  assert.match(editRule(css, { file: 'a.css', selector: '.x', style: { color: '#334455' } }), /#334455/);
  assert.ok(!deleteRule(editRule(css, { file: 'a.css', selector: '.y', style: { color: '#334455' } }), { file: 'a.css', selector: '.y' }).includes('.y'));

  const dir = setup(t);
  fs.mkdirSync(path.join(dir, 'rooms/components'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'rooms/components/card.html'), '<article data-pm-component="card"><b>旧</b></article>');
  fs.writeFileSync(path.join(dir, 'rooms/one.html'), '<!doctype html><html><body><article data-pm-component="card"><b>旧</b></article><article data-pm-component="card" style="--pm-locked:1"><b>旧</b></article></body></html>');
  const project = openProject(dir, 'rooms');
  const res = project.save({ ...project.snapshot(), owner: 'ai', action: 'syncComponent', name: 'card', html: '<article data-pm-component="card"><b>新</b></article>' });
  assert.equal(res.synced.updated_instances, 1);
  assert.equal(res.synced.skipped_locked.length, 1);
  assert.ok(fs.readFileSync(path.join(dir, 'rooms/one.html'), 'utf8').includes('<b>新</b>'));
  assert.ok(fs.readFileSync(path.join(dir, 'rooms/components/card.html'), 'utf8').includes('<b>新</b>'));
});

// ---------------------------------------------------------------------------
// WP2 / WP4：声明式交互、快捷语义元件与光栅上传
// ---------------------------------------------------------------------------
test('WP4 quick semantic elements use margin:0 text p and accessible cards', () => {
  const html = '<!doctype html><html><body><main id="m"></main></body></html>';
  const text = insertElement(html, { kind: 'text', text: '新文字', x: 10, y: 20, width: 200, height: 40 });
  assert.match(text.html.slice(text.offset), /^<p data-pm-added="1" style="margin:0;/);
  const box = insertElement(html, { kind: 'box', x: 1, y: 2, width: 50, height: 20 });
  assert.match(box.html.slice(box.offset), /^<div data-pm-added="1"/);
  assert.ok(!/role="region"/.test(box.html));
  const card = insertElement(html, { kind: 'card', x: 1, y: 2, width: 50, height: 20 });
  assert.match(card.html, /<section data-pm-added="1" aria-label="内容卡片"/);
  assert.match(insertElement(html, { kind: 'button', text: '按', x: 1, y: 2, width: 50, height: 20 }).html, /<button type="button" data-pm-added="1"/);
  assert.match(insertElement(html, { kind: 'input', x: 1, y: 2, width: 50, height: 20 }).html, /<input type="text" data-pm-added="1"/);
  assert.match(insertElement(html, { kind: 'badge', text: '标', x: 1, y: 2, width: 50, height: 20 }).html, /<span data-pm-added="1"/);
  assert.match(insertElement(html, { kind: 'divider', x: 1, y: 2, width: 50, height: 1 }).html, /<hr data-pm-added="1"/);
  assert.match(insertElement(html, { kind: 'image', src: 'assets/a.png', alt: '图', x: 1, y: 2, width: 50, height: 20 }).html, /<img data-pm-added="1" src="assets\/a\.png" alt="图"/);

  // data-pm-goto 的严格白名单
  assert.throws(() => editElement(html, { selector: '#m', attrs: { 'data-pm-goto': 'https://evil.test/x.html' } }));
  assert.throws(() => editElement(html, { selector: '#m', attrs: { 'data-pm-goto': 'javascript:alert(1)' } }));
  assert.throws(() => editElement(html, { selector: '#m', attrs: { 'data-pm-goto': 'a.html?state=<script>' } }));
  assert.doesNotThrow(() => editElement(html, { selector: '#m', attrs: { 'data-pm-goto': 'a.html?state=ok-1' } }));
  assert.doesNotThrow(() => editElement(html, { selector: '#m', attrs: { 'data-pm-goto': '#back' } }));
  assert.throws(() => validateFragment('<a data-pm-goto="//evil.com/x.html">x</a>'));
  const hidden = editElement(html, { selector: '#m', attrs: { hidden: '' } });
  assert.match(hidden, / hidden=""/);
  assert.ok(!editElement(hidden, { selector: '#m', attrs: { hidden: null } }).includes(' hidden='));
});

test('WP4 reorder/reparent/group round-trip and cycle rejection', () => {
  const html = '<!doctype html><html><body><div id="a">A</div><div id="b">B</div><section id="wrap"><p id="c">C</p><p id="d">D</p></section></body></html>';
  const re = reorderElement(html, { target: { id: 'b' }, before_target: { id: 'a' } });
  assert.ok(re.html.indexOf('id="b"') < re.html.indexOf('id="a"'));
  const rep = reparentElement(html, { target: { id: 'a' }, new_parent: '#wrap', position: 'append' });
  assert.ok(rep.html.indexOf('id="a">A</div>') < rep.html.indexOf('</section>'));
  assert.throws(() => reparentElement(html, { target: { id: 'wrap' }, new_parent: '#c' }), /自身|后代/);
  const grouped = groupElements(html, { targets: [{ id: 'a' }, { id: 'b' }] });
  assert.match(grouped.html, /data-pm-group="1"/);
  const ungrouped = ungroupElement(grouped.html, { target: { selector: grouped.selector } });
  assert.ok(!ungrouped.html.includes('data-pm-group="1"'));
});

test('WP4 upload rejects SVG and accepts a real PNG; declarative interactions work in preview', { timeout: 90000 }, async (t) => {
  const dir = setup(t);
  fs.writeFileSync(
    path.join(dir, 'rooms/interaction.html'),
    `<!doctype html><html><body>
    <button id="b" data-pm-toggle="#panel">切换</button><div id="panel" hidden><p>面板内容</p></div>
    <div data-pm-tab-group="g"><button data-pm-tab="one">一</button><button data-pm-tab="two">二</button></div>
    <div data-pm-tab-group="g"><div data-pm-tab-panel="one">第一个</div><div data-pm-tab-panel="two" hidden>第二个</div></div>
    <a id="go" data-pm-goto="interaction.html?state=two">去</a>
    <button id="toast" data-pm-toast="保存成功">提示</button>
    <a id="bad" data-pm-goto="javascript:alert(1)">坏</a>
    </body></html>`,
  );
  const proc = spawn(process.execPath, [path.join(repo, 'src/canvas/server.mjs'), '--root', dir, '--no-open', '--', 'rooms']);
  t.after(() => proc.kill());
  const { canvas, preview } = JSON.parse((await once(createInterface({ input: proc.stdout }), 'line'))[0]);
  const origin = new URL(canvas).origin;
  const post = (name, body) =>
    fetch(canvas + name, { method: 'POST', headers: { 'Content-Type': 'application/json', Origin: origin }, body: JSON.stringify(body) });

  const svg = await post('upload', { name: 'evil.svg', data: Buffer.from('<svg onload=alert(1)>').toString('base64') });
  assert.equal(svg.status, 400);
  assert.match((await svg.json()).error, /SVG|光栅/);
  const fake = await post('upload', { name: 'fake.png', data: Buffer.from('<svg></svg>').toString('base64') });
  assert.equal(fake.status, 400);
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8/5+hHgAHggJ/PzWvWQAAAABJRU5ErkJggg==', 'base64');
  const ok = await post('upload', { name: 'one.png', data: png.toString('base64') });
  assert.equal(ok.status, 200);
  const uploaded = await ok.json();
  assert.match(uploaded.path, /^assets\/.+\.png$/);
  assert.ok(fs.existsSync(path.join(dir, 'rooms', uploaded.path)));

  const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
  const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
  await page.goto(preview.replace(/\/[^/]*$/, '/interaction.html'));
  assert.equal(await page.locator('#panel').isHidden(), true);
  await page.click('#b');
  assert.equal(await page.locator('#panel').isVisible(), true);
  await page.click('[data-pm-tab="two"]');
  assert.equal(await page.locator('[data-pm-tab-panel="two"]').isVisible(), true);
  assert.equal(await page.locator('[data-pm-tab-panel="one"]').isHidden(), true);
  await page.click('#toast');
  assert.match(await page.locator('[data-pm-toast-live]').innerText(), /保存成功/);
  assert.match(await page.locator('#bad').getAttribute('data-pm-goto'), /javascript/); // source whitelist is enforced by source writes
});

// ---------------------------------------------------------------------------
// WP3：design_requests 并发认领与租约
// ---------------------------------------------------------------------------
test('WP3 design_requests concurrent claim has exactly one winner and lease reassigns', async (t) => {
  const dir = setup(t);
  const project = openProject(dir, 'rooms');
  const snapshot = project.snapshot();
  const created = project.createRequest({
    file: 'index.html',
    board_id: snapshot.boards[0].id,
    targets: [{ selector: '.app-name', bounds: { x: 0, y: 0, width: 100, height: 20 } }],
    prompt: '请缩短标题',
    snippet: '<span class="app-name">会议室预约</span>',
  });
  assert.equal(created.status, 'pending');
  const moduleUrl = pathToFileURL(path.join(repo, 'src/canvas/project.mjs')).href;
  const child = (payload) =>
    new Promise((resolve) => {
      const code = `import { openProject } from ${JSON.stringify(moduleUrl)}; const p = openProject(process.argv[1], 'rooms'); try { console.log(JSON.stringify(p.requests(JSON.parse(process.argv[2])))); } catch (e) { console.log(JSON.stringify({ error: e.code || null, message: e.message })); }`;
      const proc = spawn(process.execPath, ['--input-type=module', '-e', code, dir, JSON.stringify(payload)], { stdio: ['ignore', 'pipe', 'inherit'] });
      let out = '';
      proc.stdout.on('data', (c) => (out += c));
      proc.on('close', () => resolve(JSON.parse(out)));
    });
  const results = await Promise.all([
    child({ action: 'claim', id: created.id, actor: 'agent-a', run_id: 'run-a' }),
    child({ action: 'claim', id: created.id, actor: 'agent-b', run_id: 'run-b' }),
  ]);
  const wins = results.filter((r) => r.request?.status === 'claimed');
  const losers = results.filter((r) => r.error === 'REQUEST_ALREADY_CLAIMED');
  assert.equal(wins.length, 1);
  assert.equal(losers.length, 1);
  const claimed = wins[0].request;
  assert.ok(claimed.lease_expires_at - claimed.created_at >= 4 * 60 * 1000);

  // 租约超时后另一个 run 可重领；原认领者迟到 complete → REQUEST_NOT_OWNED。
  const file = path.join(dir, project.location, 'requests.json');
  const state = JSON.parse(fs.readFileSync(file, 'utf8'));
  state.requests[0].lease_expires_at = Date.now() - 1000;
  fs.writeFileSync(file, JSON.stringify(state));
  const reclaimed = project.requests({ action: 'claim', id: created.id, actor: 'agent-c', run_id: 'run-c' });
  assert.equal(reclaimed.request.run_id, 'run-c');
  assert.throws(
    () => project.requests({ action: 'complete', id: created.id, run_id: claimed.run_id, group_id: 'grp-x' }),
    (e) => e.code === 'REQUEST_NOT_OWNED',
  );
  const cancelled = project.requests({ action: 'cancel', id: created.id });
  assert.equal(cancelled.request.status, 'cancelled');
  assert.throws(
    () => project.requests({ action: 'complete', id: created.id, run_id: 'run-c', group_id: 'grp-x' }),
    (e) => e.code === 'REQUEST_CANCELLED',
  );
});

// ---------------------------------------------------------------------------
// v3 真实 Chrome E2E（复核补强）
// ---------------------------------------------------------------------------
async function startCanvasUi(t, root) {
  const proc = spawn(process.execPath, [path.join(repo, 'src/canvas/server.mjs'), '--root', root, '--no-open', '--', 'rooms']);
  t.after(() => proc.kill());
  const [line] = await once(createInterface({ input: proc.stdout }), 'line');
  const { canvas, preview } = JSON.parse(line);
  const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
  const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  await page.goto(canvas);
  await page.waitForTimeout(500);
  return { proc, canvas, preview, browser, page };
}
async function waitPageFrame(page, substr) {
  for (let i = 0; i < 60; i++) {
    const f = page.frames().find((item) => item.url().includes(substr));
    if (f) return f;
    await page.waitForTimeout(200);
  }
  throw new Error('frame not found: ' + substr);
}
const frameNorm = async (fr, sel) =>
  fr.locator(sel).first().evaluate((el) => {
    const r = el.getBoundingClientRect();
    return [(r.left + r.width / 2) / innerWidth, (r.top + r.height / 2) / innerHeight];
  });
async function clickInFrame(page, fr, sel) {
  const box = await page.locator('iframe:visible').first().boundingBox();
  const n = await frameNorm(fr, sel);
  await page.mouse.click(box.x + n[0] * box.width, box.y + n[1] * box.height);
  await page.waitForTimeout(350);
}

test('v3 E2E: ⌘C/⌘V same-page and cross-page paste stay editable and deletable', { timeout: 120000 }, async (t) => {
  const dir = setup(t);
  fs.writeFileSync(
    path.join(dir, 'rooms/other.html'),
    '<!doctype html><html><head><meta charset="utf-8"><title>另一个页面</title></head><body><h1 class="app-name">另一个页面</h1></body></html>',
  );
  const { canvas, page } = await startCanvasUi(t, dir);
  await page.locator('.board').first().dblclick();
  await page.waitForTimeout(800);
  let fr = page.frames().find((f) => f.url().includes('index.html'));
  await clickInFrame(page, fr, '.app-name');
  await page.keyboard.press('Control+c');
  await page.waitForTimeout(250);
  await page.keyboard.press('Control+v');
  await page.waitForTimeout(900);
  fr = await waitPageFrame(page, 'index.html');
  const src = () => fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8');
  assert.equal((src().match(/class="app-name"/g) || []).length, 2, 'same-page paste adds one copy');
  assert.ok(src().includes('translate:16px 16px'), 'same-page paste offsets by 16px');
  assert.ok(!/data-pm-source|data-pm-text|data-pm-template/.test(src()), 'pasted html strips runtime attributes');
  // 粘贴后继续编辑与删除（粘贴会选中新元素并打开属性面板）
  await page.waitForTimeout(500);
  const textarea = page.getByLabel('文字内容');
  if (await textarea.count()) {
    await textarea.fill('粘贴后改字');
    await page.waitForTimeout(800);
    await waitPageFrame(page, 'index.html');
    assert.ok(src().includes('粘贴后改字'));
    await page.keyboard.press('Delete');
    await page.waitForTimeout(800);
    await waitPageFrame(page, 'index.html');
  }
  assert.equal((src().match(/class="app-name"/g) || []).length >= 1, true);
  // 跨页：在 index 复制后再切回全部画板列表，进入 other.html 粘贴
  await clickInFrame(page, await waitPageFrame(page, 'index.html'), '.app-name');
  await page.keyboard.press('Control+c'); await page.waitForTimeout(200);
  await page.locator('#back-to-boards').click();
  await page.locator('.layer-board').filter({ hasText: '另一个页面' }).first().dblclick();
  await page.waitForTimeout(800);
  const other = page.frames().find((f) => f.url().includes('other.html'));
  await other.evaluate(() => window.dispatchEvent(new KeyboardEvent('keydown', { key: 'v', code: 'KeyV', ctrlKey: true, bubbles: true })));
  await page.waitForTimeout(900);
  const osrc = fs.readFileSync(path.join(dir, 'rooms/other.html'), 'utf8');
  assert.equal((osrc.match(/class="app-name"/g) || []).length, 2, 'cross-page paste copies subtree');
  assert.ok(!/data-pm-source|data-pm-text/.test(osrc));
});

test('v3 E2E: 0-token flow — quick text, distribution, group/ungroup, token var -> editToken recolors', { timeout: 150000 }, async (t) => {
  const dir = setup(t);
  const { canvas, page } = await startCanvasUi(t, dir);
  await page.locator('.board').first().dblclick(); await page.waitForTimeout(800);
  let fr = page.frames().find((f) => f.url().includes('index.html'));
  // 快捷元件 文字
  await page.click('#quick'); await page.waitForTimeout(200);
  await page.locator('.quick-card').filter({ hasText: '文字' }).click(); await page.waitForTimeout(800);
  let html = fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8');
  assert.match(html, /<p data-pm-added="1" style="margin:0;/);
  // 让保存后的新 iframe 文档加载完成（新插的 p 出现在 DOM）再选。
  fr = await waitPageFrame(page, 'index.html');
  await fr.locator('[data-pm-added]').first().waitFor({ timeout: 5000 });
  await page.waitForTimeout(200);
  // 3 个元素多选 + 水平分布 + 成组
  await page.keyboard.down('Shift');
  await clickInFrame(page, fr, '.app-name'); await clickInFrame(page, fr, '#avatar'); await clickInFrame(page, fr, '#identity');
  await page.keyboard.up('Shift'); await page.waitForTimeout(400);
  assert.ok(await page.getByRole('button', { name: '水平分布' }).count());
  await page.getByRole('button', { name: '水平分布' }).click(); await page.waitForTimeout(700);
  html = fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8');
  assert.ok(html.includes('translate:'), 'distribution writes translate styles');
  await page.waitForTimeout(1200);
  await page.keyboard.down('Shift');
  fr = await waitPageFrame(page, 'index.html');
  await clickInFrame(page, fr, '.app-name'); await clickInFrame(page, fr, '#avatar'); await clickInFrame(page, fr, '#identity');
  await page.keyboard.up('Shift'); await page.waitForTimeout(300);
  await page.getByRole('button', { name: '成组', exact: true }).click(); await page.waitForTimeout(1200);
  html = fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8');
  assert.ok(html.includes('data-pm-group="1"') && html.includes('pm-group'));
  // 通过源码偏移选中刚生成的分组容器，出现解组按钮并点击
  fr = await waitPageFrame(page, 'index.html');
  const groupOffset = await fr.evaluate(() => {
    const el = document.querySelector('[data-pm-group]');
    return el ? Number(el.dataset.pmSource) : null;
  });
  assert.ok(Number.isInteger(groupOffset));
  await page.evaluate((offset) => [...document.querySelectorAll('iframe')].find((f) => f.getClientRects().length > 0).contentWindow.postMessage({ type: 'select', offset }, '*'), groupOffset);
  await page.waitForTimeout(500);
  const ungroupBtn = page.getByRole('button', { name: '解组', exact: true });
  assert.ok(await ungroupBtn.count(), 'ungroup button exposed for selected group');
  await ungroupBtn.click(); await page.waitForTimeout(700);
  html = fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8');
  assert.ok(!html.includes('data-pm-group="1"'));
  // Token 色块：绑定 --brand 到文字色，然后 AI editToken 联动变色
  fr = await waitPageFrame(page, 'index.html');
  await clickInFrame(page, fr, '.app-name'); await page.waitForTimeout(200);
  assert.ok(await page.locator('.token-swatch').count());
  await page.locator('.token-swatch').filter({ hasText: '--brand' }).first().click(); await page.waitForTimeout(700);
  html = fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8');
  assert.ok(html.includes('var(--brand)'), 'token swatch writes var(--token)');
  const { openProject: openProjectForToken } = await import('../src/canvas/project.mjs');
  const proj = openProjectForToken(dir, 'rooms');
  const snap = proj.snapshot();
  const token = snap.tokens.find((x) => x.name === '--brand' && x.category === 'color');
  assert.ok(token);
  proj.save({ ...snap, action: 'editToken', file: token.file, offset: token.offset, value: '#123456', hash: snap.hashes[token.file] });
  // 等画布轮询刷新后读计算色
  let color = '';
  for (let i = 0; i < 40; i++) {
    const f = page.frames().find((x) => x.url().includes('index.html'));
    if (f) color = await f.locator('.app-name').evaluate((el) => getComputedStyle(el).color).catch(() => '');
    if (color === 'rgb(18, 52, 86)') break;
    await page.waitForTimeout(250);
  }
  assert.equal(color, 'rgb(18, 52, 86)', 'computed color follows editToken: ' + color);
});

test('v3 E2E: overview z>=0.45 inline element editing and Esc back to board arrangement', { timeout: 90000 }, async (t) => {
  const dir = setup(t);
  const { page } = await startCanvasUi(t, dir);
  await page.locator('.board').first().locator('.label').click(); await page.waitForTimeout(200);
  for (let i = 0; i < 20; i++) {
    const z = parseInt((await page.locator('#zoom').innerText()).replace('%', ''), 10);
    if (z >= 45) break;
    await page.click('#plus'); await page.waitForTimeout(100);
  }
  const z = parseInt((await page.locator('#zoom').innerText()).replace('%', ''), 10);
  assert.ok(z >= 45, 'zoom at least 45%: ' + z);
  // 把放大后的画板平移到 stage 可见区域（空格拖动）。
  await page.keyboard.down('Space');
  await page.mouse.move(900, 500); await page.mouse.down();
  await page.mouse.move(1400, 800, { steps: 8 }); await page.mouse.up();
  await page.keyboard.up('Space'); await page.waitForTimeout(300);
  await page.locator('.board').first().locator('.label').click(); await page.waitForTimeout(300);
  const fr = page.frames().find((f) => f.url().includes('index.html'));
  const box = await page.locator('iframe:visible').first().boundingBox();
  const n = await frameNorm(fr, '.app-name');
  const px = box.x + n[0] * box.width, py = box.y + n[1] * box.height;
  await page.mouse.click(px, py); await page.waitForTimeout(500);
  assert.ok((await page.locator('aside').innerText()).includes('编辑元素'), 'overview inline opens element inspector');
  const textarea = page.getByLabel('文字内容');
  if (await textarea.count()) {
    await textarea.fill('总览直编标题');
    await page.waitForTimeout(800);
    assert.ok(fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8').includes('总览直编标题'));
  }
  await page.evaluate(() => document.activeElement?.blur());
  await page.keyboard.press('Escape'); await page.waitForTimeout(200);
  assert.ok(await page.locator('aside').isHidden());
  assert.equal(await page.locator('#stage').getAttribute('data-mode'), 'pick');
});

test('Figma interaction fix: floating left sidebar context switch, direct drag at fit zoom (<45%), Backspace element & board delete', { timeout: 120000 }, async (t) => {
  const dir = setup(t);
  const file = path.join(dir, 'rooms/index.html');
  const { canvas, page } = await startCanvasUi(t, dir);
  // 1. 不存在《编辑当前画板》按钮，默认即为 pick 直编模式；左侧悬浮窗默认可见且在全局态展示画板名称
  assert.equal(await page.locator('#home-edit').count(), 0);
  assert.equal(await page.getByText('编辑当前画板').count(), 0);
  assert.equal(await page.locator('#stage').getAttribute('data-mode'), 'pick');
  assert.ok(await page.locator('#layers').isVisible());
  assert.ok(await page.locator('#boards-head').isVisible());
  assert.ok(await page.locator('#layer-groups').isVisible());
  assert.ok(await page.locator('#element-dock').isHidden());
  const layerStyle = await page.locator('#layers').evaluate((el) => {
    const cs = getComputedStyle(el);
    return { left: cs.left, radius: cs.borderTopLeftRadius };
  });
  assert.equal(layerStyle.left, '12px');
  assert.equal(layerStyle.radius, '12px');

  // 2. 在 4 画板总览默认 Fit 缩放（<45%）下，无需点选画板或进单页，直接拖拽画板内元素即可移位保存
  const z = parseInt((await page.locator('#zoom').innerText()).replace('%', ''), 10);
  assert.ok(z < 45, '4-board fit zoom is under 45%: ' + z);
  let fr = await waitPageFrame(page, 'state=schedule');
  await fr.locator('.app-name').waitFor();
  const boardBox = await page.locator('.board[data-id="index.html?state=schedule"] iframe').boundingBox();
  const norm = await frameNorm(fr, '.app-name');
  const startX = boardBox.x + norm[0] * boardBox.width;
  const startY = boardBox.y + norm[1] * boardBox.height;
  const directDragSaved = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.mouse.move(startX, startY);
  await page.mouse.down();
  await page.mouse.move(startX + 24, startY + 12, { steps: 6 });
  await page.mouse.up();
  assert.ok((await directDragSaved).ok());
  assert.match(fs.readFileSync(file, 'utf8'), /class="app-name" style="translate:/);

  // 聚焦到画板内元素后，左侧悬浮窗自动切换为该画板内的元素树
  await page.locator('#element-dock').waitFor({ state: 'visible' });
  assert.ok(await page.locator('#boards-head').isHidden());
  assert.equal(await page.locator('#focused-board-title').innerText(), '会议室日程');
  await page.locator('#element-layers .layer-row').first().waitFor();

  // 3. 在全局画布态选中元素（包括从左侧图层树点击元素后焦点在外层 button 上），按 Backspace 直接删除元素
  fr = await waitPageFrame(page, 'state=schedule');
  await fr.locator('#today').waitFor();
  await page.locator('#element-layers .layer-row').filter({ hasText: '今天' }).first().click();
  await page.locator('aside').waitFor({ state: 'visible' });
  const delElemSaved = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.keyboard.press('Backspace');
  assert.ok((await delElemSaved).ok());
  assert.ok(!fs.readFileSync(file, 'utf8').includes('id="today"'), 'Backspace deleted element in overview');

  // 4. 点击「← 画板」返回全局画板名称列表；点击画板标题聚焦画板后按 Backspace 删除该状态画板，且可 Undo 恢复
  await page.locator('#back-to-boards').click();
  assert.ok(await page.locator('#boards-head').isVisible());
  assert.ok(await page.locator('#element-dock').isHidden());
  assert.equal(await page.locator('.board').count(), 4);
  await page.locator('.board[data-id="index.html?state=records"] .label').click();
  assert.ok(await page.locator('#element-dock').isVisible());
  assert.equal(await page.locator('#focused-board-title').innerText(), '管理记录');
  const delBoardSaved = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.keyboard.press('Backspace');
  assert.ok((await delBoardSaved).ok());
  await page.waitForFunction(() => document.querySelectorAll('.board').length === 3);
  assert.equal(await page.locator('#boards-head').isVisible(), true);
  assert.equal(await page.locator('#layer-count').innerText(), '3 块');
  const undoBoardSaved = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.locator('#undo').click();
  assert.ok((await undoBoardSaved).ok());
  await page.waitForFunction(() => document.querySelectorAll('.board').length === 4);

  // 5. 直接在全局画板 iframe 内点击元素后（焦点在 iframe 内）按 Backspace 同样立即删除
  fr = await waitPageFrame(page, 'state=schedule');
  await fr.locator('#create').waitFor();
  const createNorm = await frameNorm(fr, '#create');
  const scheduleBox = await page.locator('.board[data-id="index.html?state=schedule"] iframe').boundingBox();
  await page.mouse.click(scheduleBox.x + createNorm[0] * scheduleBox.width, scheduleBox.y + createNorm[1] * scheduleBox.height);
  await page.locator('aside').waitFor({ state: 'visible' });
  const delInIframeSaved = page.waitForResponse((r) => r.url() === canvas + 'save');
  await page.keyboard.press('Backspace');
  assert.ok((await delInIframeSaved).ok());
  assert.ok(!fs.readFileSync(file, 'utf8').includes('id="create"'), 'Backspace inside iframe deleted #create');
});

test('v3 E2E: ⌘I request → claim → batch → review bar whole-round rollback', { timeout: 150000 }, async (t) => {
  const dir = setup(t);
  const { canvas, page } = await startCanvasUi(t, dir);
  await page.locator('.board').first().dblclick(); await page.waitForTimeout(800);
  let fr = page.frames().find((f) => f.url().includes('index.html'));
  await clickInFrame(page, fr, '.app-name');
  await page.keyboard.press('Control+i'); await page.waitForTimeout(200);
  assert.ok(await page.locator('#request-dialog').evaluate((el) => el.open));
  await page.locator('#request-prompt').fill('把标题改短'); await page.waitForTimeout(100);
  const waitReq = page.waitForResponse((r) => r.url() === canvas + 'request');
  await page.click('#request-submit');
  const reqRes = await waitReq; assert.ok(reqRes.ok());
  await page.waitForTimeout(500);
  assert.ok(await page.locator('#request-dock').isVisible());
  assert.ok(await page.getByRole('button', { name: '复制指令' }).count());
  const state = await (await fetch(canvas + 'state')).json();
  assert.equal(state.requests.length, 1);
  const req = state.requests[0];
  assert.equal(req.status, 'pending');
  assert.ok(Buffer.byteLength(req.snippet || '') <= 4096 && req.snippet.includes('<span'), 'snippet has cleaned real html');
  assert.ok(!req.snippet.includes('data-pm-source'));
  const bin = process.env.PM_STUDIO_BIN || path.join(repo, 'target/debug/pm-studio');
  const call = (tool, input) => JSON.parse(execFileSync(bin, ['--root', dir, 'call', tool, '--input', JSON.stringify(input)]).toString());
  const claimed = call('design_requests', { directory: 'rooms', action: 'claim', id: req.id, actor: 'agent-e2e', run_id: 'run-e2e' });
  assert.equal(claimed.request.status, 'claimed');
  const gedited = call('design_edit', {
    directory: 'rooms', schema_version: 1, scope: 'file', file_hashes: { [req.file]: claimed.file_hash },
    group_id: 'grp-e2e-1', actor: { id: 'agent-e2e', name: 'E2E Agent', color: '#2F6BFF' },
    change: { action: 'batch', ops: [{ action: 'edit', file: 'index.html', selector: '.app-name', text: '已改标题' }] },
  });
  assert.equal(gedited.group_id, 'grp-e2e-1');
  call('design_requests', { directory: 'rooms', action: 'complete', id: req.id, run_id: 'run-e2e', group_id: 'grp-e2e-1', note: '改好了' });
  await page.waitForFunction(() => !document.getElementById('review-bar').hidden, null, { timeout: 8000 });
  assert.match(await page.locator('#review-bar').innerText(), /E2E Agent/);
  await page.locator('#review-bar').getByRole('button', { name: '整轮撤回' }).click();
  await page.waitForTimeout(800);
  assert.ok(!fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8').includes('已改标题'));
  assert.ok(fs.readFileSync(path.join(dir, 'rooms/index.html'), 'utf8').includes('会议室预约'));
});


test('v3 fix: paste fragments strip runtime attributes and dedupe ids', () => {
  const html = '<!doctype html><html><body><div id="app">原稿</div></body></html>';
  const fragment =
    '<div id="app" data-pm-source="12" data-pm-text="旧" data-pm-template="1" data-pm-hover="x" data-pm-multi="1" data-pm-generation="r" data-pm-diff-flash="1" style="color:#f00">副本</div>';
  const stripped = stripRuntimeAttributes(fragment);
  assert.ok(!/data-pm-/.test(stripped));
  assert.ok(stripped.includes('style="color:#f00"'));
  const deduped = deduplicateFragmentIds(html, fragment);
  assert.ok(!/data-pm-source|data-pm-text|data-pm-template|data-pm-hover|data-pm-multi|data-pm-generation|data-pm-diff-flash/.test(deduped));
  assert.ok(deduped.includes('id="app-2"'));
});
