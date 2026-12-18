import test from 'node:test';
import { projectStatus } from '../src/studio/status.mjs';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { createHash, randomUUID } from 'node:crypto';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { createRequire } from 'node:module';
import { DatabaseSync } from 'node:sqlite';
import { spawn, execFileSync } from 'node:child_process';

const repo = path.resolve(import.meta.dirname, '..');
const bin = process.env.PM_STUDIO_BIN || path.join(repo, 'target/debug/pm-studio');
const read = (file) => JSON.parse(fs.readFileSync(file, 'utf8'));
function digest(root) {
  const h = createHash('sha256');
  for (const name of fs.readdirSync(root, { recursive: true }).sort()) {
    h.update(name);
    const file = path.join(root, name);
    if (fs.statSync(file).isFile()) h.update(fs.readFileSync(file));
  }
  return h.digest('hex');
}
function write(file, data) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, typeof data === 'string' ? data : JSON.stringify(data));
}
function call(root, tool, input) {
  return JSON.parse(
    execFileSync(bin, ['--root', root, 'call', tool, '--input', '-'], {
      input: JSON.stringify(input),
      env: { PATH: process.env.PATH, PM_STUDIO_HOST: 'cli' },
    }),
  );
}
function install(root, name = '产品', mode = 'project') {
  call(root, 'project_open', {
    initialize: {
      schema_version: 1,
      id: 'project-' + randomUUID(),
      name,
      mode,
      data_root: 'pm',
      personal_roots: [],
    },
  });
  // 仿照安装器的目录及回执。测试目录中的程序不可执行，界面必须使用正在运行的核心。
  const binary = path.join(
    root,
    '.pm-studio/runtime/bin',
    process.platform === 'win32' ? 'pm-studio.exe' : 'pm-studio',
  );
  write(binary, 'project-local-binary');
  write(path.join(root, '.agents/skills/pm-studio/SKILL.md'), '---\nname: pm-studio\n---\n');
  write(path.join(root, '.pm-studio/setup.json'), {
    schema_version: 1,
    root,
    binary,
    version: 'pm-studio 2.3.2',
    provenance: { binary_sha256: createHash('sha256').update('project-local-binary').digest('hex') },
    verification: { cli: 'passed', mcp: 'passed' },
  });
}
function discussion(root, revision, goal = '讨论预约范围') {
  const id = 'req-' + randomUUID();
  call(root, 'task_start', {
    expected_revision: revision,
    operation_id: 'start-' + randomUUID(),
    input: {
      id,
      contract: {
        goal,
        interaction: 'discuss',
        scope: 'project',
        strategy: 'model_first',
        artifacts: [],
        acceptance: ['明确时区', '明确用户角色'],
        parent_id: null,
        authorization_basis: '用户在宿主中提出预约讨论',
      },
    },
  });
  return id;
}
async function start(t, isolate = false) {
  const tmp = path.join(repo, '.tmp/studio-projects/project-hub');
  fs.mkdirSync(tmp, { recursive: true });
  const dir = fs.mkdtempSync(path.join(tmp, 'case-'));
  const home = path.join(dir, 'recent'),
    root = path.join(dir, 'A 项目'),
    other = path.join(dir, 'B');
  for (const item of [root, other]) fs.mkdirSync(item);
  const launcher = isolate ? path.join(dir, path.basename(bin)) : bin;
  if (isolate) fs.copyFileSync(bin, launcher);
  const child = spawn(launcher, ['studio', '--no-open'], {
    cwd: dir,
    env: {
      ...process.env,
      ...(isolate ? { TMPDIR: dir, TMP: dir, TEMP: dir } : {}),
      HOME: dir,
      USERPROFILE: dir,
      CODEX_HOME: path.join(dir, '.codex'),
      CLAUDE_CONFIG_DIR: path.join(dir, '.claude'),
      PM_STUDIO_HOME: home,
      PM_STUDIO_HOST: 'workbuddy',
      PM_STUDIO_PURPOSE: 'setup_probe',
      PM_STUDIO_TASK_ID: 'foreign',
      PM_STUDIO_RUN_ID: 'foreign',
    },
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  t.after(async () => {
    if (child.exitCode === null && child.signalCode === null) {
      const exit = once(child, 'exit');
      child.kill();
      await exit;
    }
    fs.rmSync(dir, { force: true, recursive: true });
  });
  const { studio } = JSON.parse((await once(createInterface({ input: child.stdout }), 'line'))[0]);
  assert.match(studio, /^http:\/\/127\.0\.0\.1:\d+\/$/);
  const post = async (method, input = {}, status = 200, origin = studio.slice(0, -1)) => {
    const response = await fetch(studio + 'api/' + method, {
      method: 'POST',
      headers: { origin, 'Content-Type': 'application/json' },
      body: JSON.stringify(input),
    });
    const value = await response.json();
    assert.equal(response.status, status, JSON.stringify(value).slice(0, 240));
    return value;
  };
  return { studio, root, other, home, post, launcher, dir, child };
}

test('running workspace survives removal and replacement of the launch binary', async (t) => {
  const { post, root, other, launcher } = await start(t, true);
  install(root);
  install(other, '第二个项目', 'demo');
  const { key, revision } = await post('open', { path: root });
  const before = digest(root);
  fs.renameSync(launcher, launcher + '.old');
  assert.equal((await post('refresh', { key })).revision, revision);
  assert.equal(digest(root), before);
  fs.writeFileSync(launcher, 'replaced', { flag: 'wx' });
  await post('open', { path: other });
  assert.equal((await post('open', { path: root })).key, key);
  assert.equal(digest(root), before);
});

test('missing session executable reports a runtime problem and preserves the project', async (t) => {
  const { post, root, launcher } = await start(t, true);
  install(root);
  const { key } = await post('open', { path: root });
  const before = digest(root);
  const dir = path.dirname(launcher);
  const session = fs
    .readdirSync(dir)
    .find((name) => name.startsWith('pm-studio-') && fs.statSync(path.join(dir, name)).isDirectory());
  const program = path.join(dir, session, process.platform === 'win32' ? 'pm-studio.exe' : 'pm-studio');
  fs.renameSync(program, program + '.old');
  assert.match((await post('refresh', { key }, 400)).error, /核心程序已丢失，请重新启动/);
  assert.equal(digest(root), before);
});

test(
  'home survives unavailable modules, list, project and refresh requests',
  { timeout: 40000 },
  async (t) => {
    const { studio, root, other, post } = await start(t);
    install(root, '第一个项目');
    install(other, '另一个项目');
    await post('open', { path: root });
    await post('open', { path: other });
    const before = digest(root);
    const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
    const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 390, height: 840 } });
    page.setDefaultTimeout(6000);
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    const button = (name) => page.getByRole('button', { name, exact: true });
    const home = page.getByRole('heading', { name: '工作台' });
    const project = (path) => page.locator('.project-entry:visible').filter({ hasText: path });
    const issue = page.getByRole('alert');
    await page.route('**/app.mjs', (route) => route.abort());
    await page.goto(studio);
    await home.waitFor();
    await page.getByRole('link', { name: '重新加载' }).waitFor();
    await page.unroute('**/app.mjs');
    await page.route('**/api/workbench', (route) => route.abort());
    await page.reload();
    await issue.waitFor();
    assert.ok(await home.isVisible());
    await page.unroute('**/api/workbench');
    await button('重试').click();
    await page.getByRole('heading', { name: '我的待办' }).waitFor();
    await page.route('**/api/list', (route) => route.abort());
    await button('项目').click();
    await page.getByRole('heading', { name: '我的项目' }).waitFor();
    await issue.waitFor();
    await button('打开本地项目').click();
    await button('取消').click();
    await page.unroute('**/api/list');
    await button('重试').click();
    await project(root).dblclick();
    await page.locator('.project-name').filter({ hasText: '第一个项目' }).waitFor();
    await page.route('**/api/open', (route) =>
      route.request().postDataJSON().path === root
        ? route.fulfill({ status: 400, json: { error: '原项目暂不可用' } })
        : route.continue(),
    );
    await page.reload();
    await issue.getByText(/原项目暂不可用/).waitFor();
    assert.ok(await page.getByRole('heading', { name: '我的项目' }).isVisible());
    assert.equal(await page.locator('dialog[open]').count(), 0);
    await project(root).dblclick();
    await issue.getByText(/原项目暂不可用/).waitFor();
    assert.equal(await page.locator('.project-entry').count(), 2);
    await project(other).dblclick();
    const current = page.locator('.project-name').filter({ hasText: '另一个项目' });
    await current.waitFor();
    await button('原型').click();
    await page.getByText('此项目还没有原型').waitFor();
    await button('任务').click();
    await page.route('**/api/refresh', (route) => route.fulfill({ status: 200, body: 'invalid' }));
    await button('刷新').click();
    await issue.getByText(/上次/).waitFor();
    assert.ok(await current.isVisible());
    await button('文档').click();
    assert.ok(await issue.isVisible());
    await page.unroute('**/api/refresh');
    await button('重试').click();
    await issue.waitFor({ state: 'hidden' });
    assert.equal(await page.locator('.primary-nav [aria-current=page]:visible').innerText(), '文档');
    assert.equal(digest(root), before);
    assert.deepEqual(errors, []);
  },
);

test('local projects keep separate revisions, recent paths and pending transactions', async (t) => {
  const { post, root, other, home } = await start(t);
  await post('list', {}, 403, 'https://example.invalid');
  await post('open', { path: 'relative' }, 400);
  assert.deepEqual(fs.readdirSync(root), []);
  await post('create', { path: root }, 400);
  install(root);
  const data = await post('open', { path: root });
  await post('canvas', { key: data.key, dir: 'pm' }, 400);
  await post('cover', { key: data.key, dir: 'pm', id: 'index.html' }, 400);
  const config = path.join(root, '.pm-studio/project.json');
  const filename = path.join(other, 'private.md');
  fs.writeFileSync(filename, 'personal content only 45732');
  fs.writeFileSync(config, JSON.stringify({ ...read(config), personal_roots: [other] }));
  const before = digest(root);
  const { key, revision, ...details } = await post('refresh', { key: data.key });
  assert.equal(before, digest(root));
  assert.doesNotMatch(JSON.stringify(details), /personal content only 45732/);
  await post('task', { key, revision }, 400);
  assert.equal(before, digest(root));
  discussion(root, revision);
  const next = await post('refresh', { key });
  assert.equal(next.tasks.length, 1);
  assert.ok(next.events.some((e) => e.host === 'cli' && e.purpose === 'usage'));
  assert.ok(!next.events.some((e) => e.run === 'foreign' || e.host === 'workbuddy'));
  assert.deepEqual(read(path.join(home, 'recent.json')), { version: 1, paths: [root] });
  const transactions = path.join(root, '.pm-studio/transactions');
  const file = path.join(
    transactions,
    fs.readdirSync(transactions).find((f) => f.endsWith('.json')),
  );
  fs.writeFileSync(file, JSON.stringify({ ...read(file), receipt: null }));
  const incomplete = digest(root);
  assert.match((await post('open', { path: root }, 400)).error, /未完成提交/);
  assert.equal(digest(root), incomplete);
});

test('project list reads only registered, unchanged covers without opening a project', async (t) => {
  const { studio, root, other, home, post } = await start(t);
  install(root);
  install(other, '会议室');
  fs.mkdirSync(home);
  const recent = path.join(home, 'recent.json');
  fs.writeFileSync(recent, JSON.stringify({ version: 1, paths: [root, other] }));
  const dir = path.join(other, 'pm');
  fs.mkdirSync(path.join(dir, 'artifacts'), { recursive: true });
  fs.mkdirSync(path.join(dir, 'manifests'), { recursive: true });
  const png = Buffer.from(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=',
    'base64',
  );
  const file = 'pm/artifacts/shot-1-home.png';
  const entry = 'pm/artifacts/index.html';
  fs.writeFileSync(path.join(other, file), png);
  fs.writeFileSync(path.join(other, entry), '<h1>会议室</h1>');
  fs.writeFileSync(
    path.join(dir, 'manifests/rooms.json'),
    JSON.stringify({
      schema_version: 1,
      id: 'rooms',
      kind: 'prototype',
      path: entry,
      input_digests: {},
      artifact_digest: 'old',
      required_checks: [],
      prototype_pages: { home: entry },
      reports: [
        {
          target_digest: 'old',
          executor: 'browser',
          check: 'visual',
          status: 'failed',
          evidence: [],
          limitations: [],
          evidence_digests: { [file]: createHash('sha256').update(png).digest('hex') },
        },
      ],
    }),
  );
  const before = digest(other);
  const { key } = (await post('list')).paths[1];
  const cover = () => fetch(studio + 'cover/' + key, { headers: { 'Sec-Fetch-Site': 'same-origin' } });
  const result = await cover();
  assert.equal(result.status, 200);
  assert.deepEqual(Buffer.from(await result.arrayBuffer()), png);
  await post('refresh', { key }, 400);
  assert.equal(digest(other), before);
  assert.deepEqual(read(recent), { version: 1, paths: [root, other] });
  fs.appendFileSync(path.join(other, file), 'changed');
  assert.equal((await cover()).status, 204);
});

test(
  'filter installed projects, read tasks and files, edit boards and return to the gallery',
  { timeout: 90000 },
  async (t) => {
    const { studio, root, other, post } = await start(t);
    const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
    const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 } });
    page.setDefaultTimeout(8000);
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    const button = (name) => page.getByRole('button', { name, exact: true });
    const click = (name) => button(name).click();
    const field = (name) => page.getByLabel(name, { exact: true });
    const alert = page.locator('[role=alert]');
    await page.goto(studio);
    await click('项目');
    await click('打开本地项目');
    await field('项目目录').fill(other);
    fs.writeFileSync(path.join(other, 'existing.txt'), '保留');
    await click('打开项目');
    await alert.waitFor();
    assert.match(await alert.innerText(), /安装/);
    assert.deepEqual(fs.readdirSync(other), ['existing.txt']);
    await click('取消');
    install(root, '预约');
    const projectData = await post('open', { path: root });
    discussion(root, projectData.revision);
    const dir = path.join(root, 'pm/artifacts');
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(
      path.join(dir, 'prd.md'),
      '# 预约文档\n\n用户可以预约\n<script>document.title="错误"</script>\n\n## 预约范围\n\n预约范围说明\n\n### 约束\n\n限制说明',
    );
    fs.cpSync(path.join(repo, 'examples/room-booking'), path.join(dir, 'demo'), { recursive: true });
    await click('刷新项目');
    const entry = page.locator('.project-entry');
    await entry.locator('.chip').filter({ hasText: '进行中' }).waitFor();
    await click('已完成');
    assert.equal(await entry.count(), 0);
    await click('进行中');
    await field('搜索项目或目录').fill('不存在');
    assert.equal(await entry.count(), 0);
    await field('搜索项目或目录').fill('预约');
    await entry.click();
    assert.equal(await entry.getAttribute('aria-pressed'), 'true');
    assert.equal(await page.locator('.project-bar').count(), 0);
    await entry.dblclick();
    await page.locator('.task-card').first().click();
    assert.equal(await page.locator('.acceptance-list li').count(), 2);
    assert.ok(await page.locator('.task-timeline [aria-current=step]').isVisible());
    await page.getByText('AI 执行流程').waitFor();
    await page.locator('.task-log').waitFor();
    assert.deepEqual(await page.locator('.primary-nav button').allInnerTexts(), ['任务', '调研', '文档', '原型', '验收']);
    assert.deepEqual(await page.locator('.task-nav button').allInnerTexts(), [
      '任务列表',
      '交付验收',
      '研究与决策',
      '执行记录',
    ]);
    assert.equal(await page.getByRole('button', { name: /切换项目|概览/ }).count(), 0);
    assert.equal(await page.getByText(/新建需求|新建项目|新建迭代|复制 AI 指令/).count(), 0);
    const before = digest(root);
    await click('搜索项目');
    await field('关键词').fill('预约范围');
    await page.keyboard.press('Escape');
    await page.locator('dialog').waitFor({ state: 'hidden' });
    await click('文档');
    await field('搜索文档').pressSequentially('用户可以');
    await page.locator('.doc-card').click();
    assert.equal(await page.locator('.primary-nav [aria-current=page]:visible').innerText(), '文档');
    assert.equal(await page.locator('.task-nav').count(), 0);
    assert.equal(await page.locator('article script').count(), 0);
    assert.match((await page.locator('article').allInnerTexts()).join('\n'), /<script>/);
    assert.deepEqual(await page.locator('.doc-toc-link').allInnerTexts(), ['预约文档', '预约范围', '约束']);
    await page.locator('.doc-toc-link').nth(1).click();
    assert.equal(await page.locator('#doc-section-1').isVisible(), true);
    assert.equal(await page.locator('.doc-toc-link').nth(1).getAttribute('aria-current'), 'true');
    await page.goBack();
    assert.equal(await field('搜索文档').inputValue(), '用户可以');
    await click('任务');
    for (const tab of ['交付验收', '研究与决策', '执行记录']) {
      await click(tab);
      assert.equal(await page.locator('.task-nav [aria-current]').innerText(), tab);
      assert.equal(await page.locator('.primary-nav [aria-current]').innerText(), '任务');
    }
    await page.route('**/api/canvas', (r) => r.abort(), { times: 1 });
    await click('原型');
    await page.locator('.canvas-host .notice').waitFor();
    await click('重试');
    const frame = page.frameLocator('.canvas-frame');
    const boards = frame.locator('.board:visible');
    await boards.nth(3).waitFor();
    await frame.locator('iframe[data-ready]').nth(3).waitFor({ state: 'attached' });
    assert.equal(await boards.count(), 4);
    assert.equal(page.context().pages().length, 1);
    assert.equal(await page.locator('.primary-nav [aria-current]').innerText(), '原型');
    assert.equal(await page.locator('.task-nav').count(), 0);
    assert.equal(await frame.locator('#sidebar-toggle').getAttribute('aria-pressed'), 'true');
    assert.ok(await frame.locator('#layers').isVisible());
    assert.ok(await frame.locator('#boards-head').isVisible());
    assert.ok(await frame.locator('#element-dock').isHidden());
    assert.equal(await frame.locator('#home-edit').count(), 0);
    const shot = page.waitForResponse((res) => res.url().endsWith('/api/cover'), { timeout: 25000 });
    await click('生成封面');
    assert.equal((await shot).status(), 200);
    await button('更新封面').waitFor();
    for (const [width, host] of [
      [1920, 0],
      [1440, 560],
      [1440, 940],
      [320, 0],
      [1440, 0],
    ]) {
      await page.setViewportSize({ width, height: 900 });
      await page.evaluate((margin) => {
        document.body.style.marginLeft = margin + 'px';
      }, host);
      await frame.locator('#fit').click();
      const { left, right, overflow } = await page.evaluate(() => {
        const root = document.querySelector('#app').getBoundingClientRect();
        const surface = document.querySelector('.canvas-frame').getBoundingClientRect();
        return {
          left: surface.left - root.left,
          right: root.right - surface.right,
          overflow: document.documentElement.scrollWidth > innerWidth,
        };
      });
      assert.deepEqual([left, right, overflow], [0, 0, false]);
      assert.equal(await boards.count(), 4);
      assert.ok(
        await boards.evaluateAll((items) =>
          items.every((b) => {
            const r = b.getBoundingClientRect();
            return r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight;
          }),
        ),
      );
    }
    const target = boards.nth(2);
    const expected = await target.getAttribute('data-id');
    await target.click();
    assert.equal(await boards.count(), 4);
    await frame.locator('#minus').click();
    const transform = () => frame.locator('#world').evaluate((n) => n.style.transform);
    const camera = await transform();
    await target.dblclick();
    await frame.locator('#single[aria-pressed=true]').waitFor();
    await frame.locator('#pick[aria-pressed=true]').waitFor();
    assert.equal(await boards.count(), 1);
    assert.equal(await frame.locator('#page').inputValue(), expected);
    await frame.locator('#overview').click();
    assert.equal(await boards.count(), 4);
    assert.equal(await transform(), camera);
    await boards.first().dblclick();
    await frame.locator('#single[aria-pressed=true]').waitFor();
    await frame.locator('#pick[aria-pressed=true]').waitFor();
    await frame.frameLocator('.board:visible iframe').locator('.app-name').first().click();
    await frame.getByLabel('文字内容').fill('未保存的文字');
    await click('任务');
    await page.locator('#toast').filter({ hasText: '请先保存' }).waitFor();
    assert.equal(await frame.getByLabel('文字内容').inputValue(), '未保存的文字');
    await frame.locator('#close').click();
    await page.keyboard.press('Escape');
    await boards.nth(3).waitFor();
    assert.equal(digest(root), before);
    const second = path.join(other, 'new');
    fs.mkdirSync(second);
    install(second, '第二个项目', 'demo');
    await post('open', { path: second });
    await page.setViewportSize({ width: 390, height: 844 });
    await click('返回我的项目');
    await click('全部');
    await field('搜索项目或目录').fill('');
    const firstProject = page.locator('.project-entry').filter({ hasText: root });
    const image = firstProject.locator('img');
    await image.waitFor();
    assert.equal(
      await image.evaluate(async (img) => {
        await img.decode();
        return img.naturalWidth;
      }),
      640,
    );
    assert.equal((await fetch(new URL(await image.getAttribute('src'), studio))).status, 403);
    await page.locator('.project-entry').filter({ hasText: second }).press('Enter');
    await page.locator('.project-name').filter({ hasText: '第二个项目' }).waitFor();
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await click('返回我的项目');
    await firstProject.hover();
    await click('从最近项目移除 预约');
    await firstProject.waitFor({ state: 'detached' });
    assert.equal(digest(root), before);
    assert.deepEqual(errors, []);
  },
);

test(
  'multiple prototype directories retain independent layouts and edited sources',
  { timeout: 60000 },
  async (t) => {
    const { studio, root, post } = await start(t);
    install(root, '双画布');
    const dirs = ['first', 'second'].map((name) => path.join(root, 'pm/artifacts', name));
    for (const dir of dirs) fs.cpSync(path.join(repo, 'examples/room-booking'), dir, { recursive: true });
    const firstFile = path.join(dirs[0], 'index.html');
    const untouched = digest(dirs[1]),
      original = fs.readFileSync(firstFile, 'utf8');
    const { key } = await post('open', { path: root });
    const input = { key, dir: 'pm/artifacts/first', embedded: true };
    await post('canvas', { ...input, embedded: 'yes' }, 400);
    const tab = await post('canvas', input),
      other = await post('canvas', input);
    assert.equal(tab.url, other.url);
    assert.notEqual(tab.owner, other.owner);
    await post('release', { key, dir: input.dir, owner: tab.owner });
    const response = await fetch(other.url);
    assert.ok(
      response.headers
        .get('content-security-policy')
        .includes('frame-ancestors ' + new URL(studio).origin + ';'),
    );
    await post('release', { key, dir: input.dir, owner: other.owner });
    const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
    const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1360, height: 920 }, hasTouch: true });
    page.setDefaultTimeout(8000);
    await page.goto(studio);
    await page.getByRole('button', { name: '项目', exact: true }).click();
    await page.locator('.project-entry').tap();
    await page.getByRole('button', { name: '原型', exact: true }).click();
    const group = page.locator('.prototype-group');
    const first = group.first().frameLocator('iframe.canvas-frame');
    const second = group.last().frameLocator('iframe.canvas-frame');
    await first.locator('.board:visible').nth(3).waitFor();
    await second.locator('.board:visible').nth(3).waitFor();
    assert.equal(await group.count(), 2);
    const target = first.locator('.board').nth(2);
    const pos = () => target.evaluate((n) => [n.style.left, n.style.top]);
    const initial = await pos();
    const r = await target.locator('.label').boundingBox();
    const saved = () => page.waitForResponse((res) => res.url().endsWith('/save'));
    const moved = saved();
    await page.mouse.move(r.x + 24, r.y + r.height / 2);
    await page.mouse.down();
    await page.mouse.move(r.x + 42, r.y + r.height / 2 + 15, { steps: 5 });
    await page.mouse.up();
    assert.equal((await moved).status(), 200);
    const changed = await pos();
    assert.notDeepEqual(initial, changed);
    assert.equal(fs.readFileSync(firstFile, 'utf8'), original);
    await page.reload();
    await first.locator('.board:visible').nth(3).waitFor();
    assert.deepEqual(await pos(), changed);
    await first.locator('.board').first().dblclick();
    await first.locator('#single[aria-pressed=true]').waitFor();
    await first.locator('#pick[aria-pressed=true]').waitFor();
    await first.frameLocator('.board:visible iframe').locator('.app-name').first().click();
    const edited = saved();
    await first.getByLabel('文字内容').fill('隔离会议室');
    assert.equal((await edited).status(), 200);
    assert.match(fs.readFileSync(firstFile, 'utf8'), /隔离会议室/);
    const undone = saved();
    await first.locator('#undo').click();
    assert.equal((await undone).status(), 200);
    assert.equal(fs.readFileSync(firstFile, 'utf8'), original);
    assert.equal(digest(dirs[1]), untouched);
  },
);

test('six local session sources deduplicate installed roots and exclude unrelated and stale records', async (t) => {
  const { post, root, other, dir, home, studio } = await start(t);
  install(root, '预约');
  install(other, '未安装');
  const receipt = path.join(other, '.pm-studio/setup.json');
  fs.renameSync(receipt, receipt + '.old');
  const nested = path.join(root, 'src');
  fs.mkdirSync(nested);
  const decoy = path.join(dir, 'archived');
  fs.mkdirSync(decoy);
  install(decoy, '已归档');
  const repoInside = path.join(nested, 'other-repository');
  fs.mkdirSync(path.join(repoInside, '.git'), { recursive: true });
  write(path.join(dir, '.atomcode/sessions/two/nested.meta'), {
    working_dir: repoInside,
    updated_at: 8000000000000,
  });
  const secret = 'sensitive-session-message';
  function table(file, schema, rows) {
    const name = path.join(dir, file);
    fs.mkdirSync(path.dirname(name), { recursive: true });
    const db = new DatabaseSync(name);
    db.exec('CREATE TABLE ' + schema);
    for (const row of rows)
      db.prepare(
        'INSERT INTO ' + schema.split('(')[0] + ' VALUES (' + row.map(() => '?').join(',') + ')',
      ).run(...row);
    db.close();
  }
  table('.codex/state_5.sqlite', 'threads(cwd,updated_at,archived,title)', [
    [nested, 1797000000, 0, secret],
    [root, 1797000001, 0, secret],
    [other, 1797000002, 0, secret],
    [decoy, 1797000003, 1, secret],
  ]);
  table('.zcode/v2/tasks-index.sqlite', 'tasks(workspace_path,updated_at,host_id,archived,deleted)', [
    [root, 1797000002000, 'local', 0, 0],
    [decoy, 1797000002000, 'remote', 0, 0],
    [decoy, 1797000002000, 'local', 1, 0],
  ]);
  table('.workbuddy/workbuddy.db', 'sessions(cwd,updated_at,deleted_at)', [
    [root, 1797000003000, null],
    [decoy, 1797000004000, 42],
  ]);
  write(
    path.join(dir, '.claude/projects/a/session.jsonl'),
    'broken\n' +
      JSON.stringify({ message: { cwd: decoy } }) +
      '\n' +
      JSON.stringify({ cwd: root, message: secret }),
  );
  write(path.join(dir, '.dsh/storages/session_projcache/sessions/record.json'), {
    record: { identity: { cwd: root, createdAt: 1797000005000 }, rows: { message: secret } },
  });
  write(path.join(dir, '.atomcode/sessions/one/session.meta'), {
    working_dir: root,
    updated_at: 1797000006000,
    name: secret,
  });
  write(path.join(dir, '.atomcode/sessions/one/invalid.meta'), '{');
  write(path.join(home, 'recent.json'), { version: 1, paths: [other, root] });
  const before = digest(root);
  const list = await post('list');
  assert.equal(list.warning, '');
  assert.equal(list.paths.length, 1);
  const [{ hosts, key }] = list.paths;
  assert.deepEqual(hosts, ['Codex', 'Claude Code', 'DeepSeek Harness', 'ZCode', 'WorkBuddy', 'AtomCode']);
  assert.equal(list.paths[0].path, root);
  assert.ok(list.paths[0].updated < 8000000000000);
  assert.doesNotMatch(JSON.stringify(list), /sensitive-session-message|未安装|已归档/);
  assert.deepEqual(Object.keys(await post('summary', { key })).sort(), ['status', 'updated']);
  assert.equal((await post('summary', { key })).status, 'idle');
  await post('open', { path: other }, 400);
  assert.equal(digest(root), before);
  await post('open', { path: root });
  fs.copyFileSync(path.join(root, '.pm-studio/setup.json'), receipt);
  await post('open', { path: other }, 400);
  const { binary } = read(path.join(root, '.pm-studio/setup.json'));
  write(binary, 'broken');
  await post('open', { path: root }, 400);
  write(binary, 'project-local-binary');
  await post('open', { path: root });
  fs.renameSync(path.join(root, '.agents/skills/pm-studio/SKILL.md'), path.join(root, 'removed-skill.md'));
  await post('summary', { key }, 400);
  await post('refresh', { key }, 400);
  await post('open', { path: root }, 400);
  assert.equal(
    (await fetch(studio + 'cover/' + key, { headers: { 'Sec-Fetch-Site': 'same-origin' } })).status,
    400,
  );
  assert.deepEqual((await post('list')).paths, []);
});

test('bad host index and broken project do not hide a healthy project', async (t) => {
  const { post, root, other, dir, home } = await start(t);
  install(root);
  install(other);
  write(path.join(dir, '.zcode/v2/tasks-index.sqlite'), 'broken');
  write(path.join(home, 'recent.json'), { version: 1, paths: [root, other] });
  write(path.join(root, '.pm-studio/transactions/bad.json'), '{');
  const { paths, warning } = await post('list');
  assert.match(warning, /ZCode/);
  assert.equal(paths.length, 2);
  await post('summary', { key: paths[0].key }, 400);
  assert.equal((await post('summary', { key: paths[1].key })).status, 'idle');
  assert.equal((await post('open', { path: other })).key, paths[1].key);
});

test(
  'offline fallback after first visit caches only static home and stylesheet',
  { timeout: 30000 },
  async (t) => {
    const { studio, root, post, child } = await start(t);
    install(root, '项目不应缓存');
    await post('open', { path: root });
    const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
    const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    t.after(() => browser.close());
    const page = await browser.newPage();
    page.setDefaultTimeout(7000);
    await page.goto(studio);
    await page.getByRole('button', { name: '项目', exact: true }).click();
    await page.locator('.project-entry .chip').waitFor();
    await page.waitForFunction(() => navigator.serviceWorker.controller);
    assert.deepEqual(
      await page.evaluate(async () =>
        (await (await caches.open((await caches.keys())[0])).keys())
          .map((req) => new URL(req.url).pathname)
          .sort(),
      ),
      ['/', '/studio.css'],
    );
    const exit = once(child, 'exit');
    child.kill();
    await exit;
    await page.reload();
    await page.getByRole('link', { name: '重新加载' }).waitFor();
    assert.doesNotMatch(await page.locator('body').innerText(), /项目不应缓存/);
  },
);

test('project state requires current tasks and evidence independently of session recency', () => {
  const done = { status: 'completed', contract: { artifacts: ['prd'] }, stale: [], issues: [] };
  const state = (tasks, progress = 'verified') =>
    projectStatus({ tasks, warnings: [], artifacts: [{ id: 'prd', progress: { state: progress } }] });
  assert.equal(state([]), 'idle');
  assert.equal(state([done]), 'completed');
  assert.equal(state([done, { status: 'running' }]), 'running');
  assert.equal(state([done, { status: 'waiting_input' }]), 'waiting');
  assert.equal(state([{ status: 'failed' }]), 'blocked');
  assert.equal(state([{ status: 'cancelled' }]), 'cancelled');
  assert.equal(state([done], 'pending'), 'review');
  assert.equal(state([done], 'unregistered'), 'review');
  assert.equal(state([{ ...done, stale: ['changed'] }]), 'review');
  assert.equal(state([{ ...done, issues: ['invalid'] }]), 'review');
});

test(
  'v4 WP3: pm-prototypes three-state slot host, third-party project tab and standalone canvas',
  { timeout: 120000 },
  async (t) => {
    const { studio, root, home, post, dir } = await start(t);
    install(root, '三态项目');
    const proto = path.join(root, 'pm/artifacts/proto');
    fs.mkdirSync(proto, { recursive: true });
    fs.writeFileSync(path.join(proto, 'index.html'), '<!doctype html><h1 id="hero">三态画布</h1>');
    const source = path.join(dir, 'slot-tab-plugin');
    fs.mkdirSync(path.join(source, 'ui'), { recursive: true });
    fs.writeFileSync(
      path.join(source, 'plugin.json'),
      JSON.stringify({
        protocol: 2,
        id: 'ext-slot',
        name: '外部插槽',
        version: '1.0.0',
        scope: 'project',
        pack: 'community',
        runtime: { kind: 'slot' },
        contributes: {
          views: [
            { id: 'panel', title: '外部面板', slot: 'project-tab', entry: 'ui/tab.html', order: 50, standalone: false },
          ],
        },
      }),
    );
    fs.writeFileSync(path.join(source, 'ui/tab.html'), '<!doctype html><p>外部项目面板 就绪</p>');
    await post('workbench_action', { tool: 'workbench_plugin_install', input: { source } });
    const opened = await post('open', { path: root });
    const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
    const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    page.setDefaultTimeout(10000);
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto(studio);
    await page.getByRole('heading', { name: '工作台' }).waitFor();
    await page.locator('.wb-project-row').first().click();
    await page.locator('.project-name').filter({ hasText: '三态项目' }).waitFor();
    let names = await page.locator('.primary-nav button').allInnerTexts();
    assert.deepEqual(names, ['任务', '调研', '文档', '原型', '验收', '外部面板']);
    await page.getByRole('button', { name: '原型', exact: true }).click();
    await page.locator('.canvas-host iframe.canvas-frame').first().waitFor({ timeout: 20000 });
    await page.getByRole('button', { name: '外部面板', exact: true }).click();
    const externalFrame = page.locator('.slot-tab iframe').first();
    await externalFrame.waitFor();
    assert.equal(await externalFrame.getAttribute('sandbox'), 'allow-scripts allow-forms');
    await page.frameLocator('.slot-tab iframe').getByText('外部项目面板 就绪').waitFor();
    await page.getByRole('button', { name: '任务', exact: true }).click();

    await post('workbench_action', {
      tool: 'workbench_plugin_set_enabled',
      input: { id: 'pm-prototypes', enabled: false },
    });
    await page.reload();
    await page.locator('.project-name').filter({ hasText: '三态项目' }).waitFor();
    await page.waitForFunction(() => ![...document.querySelectorAll('.primary-nav button')].some((b) => b.textContent === '原型'));
    names = await page.locator('.primary-nav button').allInnerTexts();
    assert.equal(names.includes('原型'), false);
    assert.deepEqual(names, ['任务', '调研', '文档', '验收', '外部面板']);
    const denied = await post('canvas', { key: opened.key, dir: 'pm/artifacts/proto', embedded: true }, 400);
    assert.match(denied.error, /PLUGIN_DISABLED|已禁用/);
    await page.getByRole('button', { name: '文档', exact: true }).click();
    await page.locator('.primary-nav [aria-current=page]').waitFor();

    await post('workbench_action', {
      tool: 'workbench_plugin_set_enabled',
      input: { id: 'pm-prototypes', enabled: true },
    });
    await page.reload();
    await page.locator('.project-name').filter({ hasText: '三态项目' }).waitFor();
    await page.waitForFunction(() => [...document.querySelectorAll('.primary-nav button')].some((b) => b.textContent === '原型'));

    // 独立态：即使工作台禁用了 pm-prototypes，独立 `pm-studio canvas` 仍正常启动。
    await post('workbench_action', {
      tool: 'workbench_plugin_set_enabled',
      input: { id: 'pm-prototypes', enabled: false },
    });
    const child = spawn(bin, ['--root', root, 'canvas', 'pm/artifacts/proto', '--no-open'], {
      env: { ...process.env, PM_STUDIO_HOME: home, PM_STUDIO_HOST: 'cli' },
      stdio: ['ignore', 'pipe', 'inherit'],
    });
    t.after(() => child.kill());
    const [line] = await once(createInterface({ input: child.stdout }), 'line');
    const started = JSON.parse(line);
    assert.match(started.canvas, /^http:\/\/127\.0\.0\.1:\d+\/$/);
    assert.ok(started.boards >= 1);
    child.kill();
    assert.deepEqual(errors, []);
  },
);

test(
  'v4 WP5: PRD 0-token edit, lock, comment pin, command dispatch and AI review bar; discovery confidence board',
  { timeout: 120000 },
  async (t) => {
    const { studio, root, post } = await start(t);
    install(root, '调研项目');
    const docPath = 'pm/artifacts/prd.md';
    fs.mkdirSync(path.join(root, 'pm/artifacts'), { recursive: true });
    fs.writeFileSync(
      path.join(root, docPath),
      '# 预约规则\n\n## [R01] 预约时段\n- **status**: decided\n- **source_refs**: rec-confirmed\n- **actor**: 用户\n- **precondition**: 已登录\n- **decision**: 可预约 9:00-18:00\n- **effect**: 选定时间段\n- **failure**: 未选时间不能提交\n\n## [R02] 取消规则\n取消需提前 1 小时，原说明保持可读。\n',
    );
    const record = (id, title, sourceKind, status, body) => ({
      schema_version: 1,
      id,
      title,
      kind: 'source',
      status,
      source_refs: [],
      relations: [],
      rationale: '',
      revisit_when: null,
      source: { kind: sourceKind, locator: 'https://example.test/' + id, captured_at: '2026-06-01', published_at: null, access_status: 'obtained' },
      body,
    });
    const rev = call(root, 'project_open', {}).revision;
    call(root, 'changes_prepare', {
      operation_id: 'seed-discovery', expected_revision: rev, reason: '调研看板测试数据', artifacts: [],
      records: [
        record('rec-confirmed', '用户原话：工作日可预约', 'user_statement', 'accepted', '用户确认工作日可预约。'),
        record('rec-external', '外部观察：竞品预约限制', 'external_observation', 'proposed', '竞品要求在 24 小时前取消。'),
        record('rec-infer', '模型推断：高峰时段加价', 'model_inference', 'proposed', '基于历史流量的推断。'),
        record('rec-infer2', '模型推断：短信提醒', 'model_inference', 'proposed', '可能需要短信提醒。'),
      ],
    });
    call(root, 'changes_apply', { operation_id: 'seed-discovery-apply', expected_revision: rev, input: { id: 'seed-discovery' } });
    const revAfterSeed = call(root, 'project_open', {}).revision;
    await post('open', { path: root });

    const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
    const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    page.setDefaultTimeout(10000);
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto(studio);
    await page.getByRole('heading', { name: '工作台' }).waitFor();
    await page.locator('.wb-project-row').first().click();
    await page.locator('.project-name').filter({ hasText: '调研项目' }).waitFor();

    // 调研视图：三级置信度分栏、确认采纳、派单补研。
    await page.getByRole('button', { name: '调研', exact: true }).click();
    await page.locator('.discovery-board').waitFor();
    assert.match(await page.locator('.discovery-column.discovery-confirmed').innerText(), /已确认事实/);
    assert.match(await page.locator('.discovery-column.discovery-confirmed').innerText(), /用户原话：工作日可预约/);
    assert.match(await page.locator('.discovery-column.discovery-external').innerText(), /外部实证观察/);
    assert.match(await page.locator('.discovery-column.discovery-external').innerText(), /https:\/\/example\.test\/rec-external/);
    assert.match(await page.locator('.discovery-column.discovery-inference').innerText(), /模型先验推断（待确认）/);
    const inferCard = page.locator('.discovery-card[data-record-id="rec-infer"]');
    await inferCard.getByRole('button', { name: '确认采纳为事实', exact: true }).click();
    await page.waitForFunction(() => document.querySelector('.discovery-card[data-record-id="rec-infer"] .chip')?.textContent.includes('已确认事实'));
    const accepted = call(root, 'context_read', { id: 'rec-infer' });
    assert.equal(accepted.record.status, 'accepted');
    assert.notEqual(call(root, 'project_open', {}).revision, revAfterSeed);
    const infer2 = page.locator('.discovery-card[data-record-id="rec-infer2"]');
    await infer2.getByRole('button', { name: '派单向外补研', exact: true }).click();
    await page.waitForTimeout(600);
    const reqs = call(root, 'workbench_requests', { action: 'list', scope: 'project' });
    assert.ok(reqs.requests.some((item) => (item.prompt || '').includes('rec-infer2')), JSON.stringify(reqs).slice(0, 500));
    await page.getByRole('button', { name: '标记驳回 / 替代', exact: true }).first().click();
    await page.waitForTimeout(300);

    // PRD 视图：规则徽章、双击编辑自动保存、锁定、批注、⌘I 派单、AI 审阅浮条。
    await page.getByRole('button', { name: '文档', exact: true }).click();
    await page.locator('.doc-card').click();
    await page.locator('.prd-view .prd-section').first().waitFor();
    assert.ok(await page.locator('.prd-section[data-anchor="R01"] .prd-rule-badge').innerText() === '[R01]');
    const body = page.locator('.prd-section[data-anchor="R01"] .prd-section-body');
    await body.dblclick();
    await page.locator('textarea.prd-editor').fill('新的预约时段说明：09:00-18:00 可预约');
    await page.locator('textarea.prd-editor').press('Control+Enter');
    await page.waitForFunction(() => document.querySelector('.prd-section[data-anchor="R01"]')?.textContent.includes('新的预约时段说明'));
    await page.reload();
    await page.locator('.prd-view .prd-section').first().waitFor();
    await page.waitForFunction(() => document.querySelector('.prd-section[data-anchor="R01"]')?.textContent.includes('新的预约时段说明'));
    // 编辑含子章节的父章节导语：必须只替换导语，绝不清空 R01/R02 子章节。
    await page.locator('.prd-section').first().getByRole('button', { name: '编辑本节', exact: true }).click();
    await page.locator('textarea.prd-editor').fill('这是父章节导语说明。');
    await page.locator('textarea.prd-editor').press('Control+Enter');
    await page.waitForFunction(() => document.querySelector('.prd-section')?.textContent.includes('这是父章节导语说明'));
    const diskAfterParentEdit = fs.readFileSync(path.join(root, docPath), 'utf8');
    assert.ok(diskAfterParentEdit.includes('这是父章节导语说明'));
    assert.ok(diskAfterParentEdit.includes('## [R01] 预约时段') && diskAfterParentEdit.includes('## [R02] 取消规则'));
    await page.locator('.prd-section[data-anchor="R01"]').getByRole('button', { name: '锁定条款', exact: true }).click();
    await page.locator('.prd-section[data-anchor="R01"] .prd-lock').waitFor();
    let blocked;
    try {
      call(root, 'doc_edit', { path: docPath, action: 'replace_section', anchor: 'R01', content: 'AI 不应写入' });
    } catch (e) {
      blocked = JSON.parse(e.stderr.toString());
    }
    assert.equal(blocked?.code, 'CLAUSE_LOCKED');
    await page.locator('.prd-section[data-anchor="R01"]').getByRole('button', { name: '添加批注', exact: true }).click();
    await page.getByLabel('批注内容').fill('这里需要确认时段边界');
    await page.getByRole('button', { name: '保存批注', exact: true }).click();
    await page.locator('.prd-section[data-anchor="R01"] .prd-comment-count').waitFor();
    assert.match(await page.locator('.prd-section[data-anchor="R01"] .prd-comments').innerText(), /这里需要确认时段边界/);
    await page.locator('.prd-section[data-anchor="R01"] .prd-section-body').click();
    await page.keyboard.press('Meta+i');
    await page.locator('.prd-request-dialog[open]').waitFor();
    await page.getByLabel('派单指令').fill('把预约时段边界写清楚');
    await page.getByRole('button', { name: '发送派单', exact: true }).click();
    await page.waitForTimeout(500);
    const afterDispatch = call(root, 'workbench_requests', { action: 'list', scope: 'project' });
    assert.ok(afterDispatch.requests.some((item) => item.kind === 'doc' && item.target?.anchor === 'R01' && (item.prompt || '').includes('把预约时段边界写清楚')));
    await page.getByRole('button', { name: '一键生成/更新规则契约', exact: true }).first().click();
    await page.waitForTimeout(500);
    assert.ok(fs.existsSync(path.join(root, 'pm/artifacts/prd.rules.json')));

    // 外部模拟 AI 用 group_id 改未锁定 R02 -> 审阅浮条出现 -> 整轮撤回恢复原稿且保留人类已编辑 R01。
    const beforeGroup = fs.readFileSync(path.join(root, docPath), 'utf8');
    call(root, 'doc_edit', {
      path: docPath, action: 'replace_section', anchor: 'R02',
      content: 'AI 整轮改的取消规则', owner: 'ai', actor_id: 'agent-review', group_id: 'g-review',
    });
    await page.reload();
    await page.locator('.prd-review-bar').waitFor();
    assert.match(await page.locator('.prd-review-bar').innerText(), /g-review/);
    await page.getByRole('button', { name: '整轮撤回', exact: true }).click();
    await page.waitForFunction(() => document.querySelector('.prd-section[data-anchor="R02"]')?.textContent.includes('取消需提前 1 小时'));
    assert.match(await page.locator('.prd-section[data-anchor="R01"]').innerText(), /新的预约时段说明/);
    assert.equal(await page.locator('.prd-review-bar').count(), 0);
    assert.ok(beforeGroup.includes('取消需提前 1 小时'));

    // 第二轮：采纳只清审阅态，不撤回内容。
    call(root, 'doc_edit', {
      path: docPath, action: 'replace_section', anchor: 'R02',
      content: '采纳后保留的 AI 修改', owner: 'ai', actor_id: 'agent-review-2', group_id: 'g-review-2',
    });
    await page.reload();
    await page.locator('.prd-review-bar').waitFor();
    await page.getByRole('button', { name: '采纳（清除审阅态）', exact: true }).click();
    await page.waitForFunction(() => !document.querySelector('.prd-review-bar'));
    assert.match(await page.locator('.prd-section[data-anchor="R02"]').innerText(), /采纳后保留的 AI 修改/);
    assert.deepEqual(errors, []);
  },
);

test(
  'v4 WP6: verify matrix, rule jump, prototype jump and retro record into context_search',
  { timeout: 120000 },
  async (t) => {
    const { studio, root, post } = await start(t);
    install(root, '验收项目');
    fs.mkdirSync(path.join(root, 'pm/artifacts'), { recursive: true });
    fs.writeFileSync(
      path.join(root, 'pm/artifacts/verify-prd.md'),
      '# 验收规则\n\n## [R01] 锁定期限\n- **status**: decided\n- **source_refs**: user\n- **actor**: 用户\n- **precondition**: 连续失败\n- **decision**: 锁定 30 分钟\n- **effect**: 拒绝登录\n- **failure**: 未达阈值不锁\n',
    );
    const proto = path.join(root, 'pm/artifacts/proto');
    fs.mkdirSync(proto, { recursive: true });
    fs.writeFileSync(path.join(proto, 'index.html'), '<!doctype html><h1 data-trace-ref="R01">验收原型</h1>');
    await post('open', { path: root });

    const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
    const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    page.setDefaultTimeout(10000);
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto(studio);
    await page.getByRole('heading', { name: '工作台' }).waitFor();
    await page.locator('.wb-project-row').first().click();
    await page.locator('.project-name').filter({ hasText: '验收项目' }).waitFor();
    await page.getByRole('button', { name: '验收', exact: true }).click();
    await page.locator('.verify-view .verify-matrix').waitFor();
    const row = page.locator('.verify-rule-row[data-rule="R01"]');
    await row.waitFor();
    assert.match(await row.innerText(), /\[R01\]/);
    assert.match(await row.innerText(), /锁定 30 分钟/);
    await row.getByRole('button', { name: '[R01]', exact: true }).click();
    await page.locator('.prd-section[data-anchor="R01"].prd-jump-target').waitFor();
    assert.equal(await page.locator('.primary-nav [aria-current]').innerText(), '文档');
    await page.getByRole('button', { name: '验收', exact: true }).click();
    await page.locator('.verify-rule-row[data-rule="R01"]').waitFor();
    await page.locator('.verify-rule-row[data-rule="R01"]').getByRole('button', { name: '查看原型', exact: true }).click();
    await page.locator('.prototype-view').waitFor();
    await page.getByRole('button', { name: '验收', exact: true }).click();
    await page.locator('.verify-rule-row[data-rule="R01"]').waitFor();
    await page.getByLabel('复盘标题').fill('登录锁定复盘');
    await page.getByLabel('复盘内容').fill('登录锁定复盘：先明确定义失败阈值，再写异常恢复流程。');
    await page.getByRole('button', { name: '沉淀为可复用经验', exact: true }).click();
    await page.locator('.verify-notice').waitFor();
    const found = call(root, 'context_search', { query: '登录锁定复盘', limit: 10, budget: 4000 });
    assert.ok(JSON.stringify(found).includes('登录锁定复盘'), JSON.stringify(found).slice(0, 500));
    await page.locator('.verify-rule-row[data-rule="R01"]').getByRole('button', { name: '一键发起修复派单', exact: true }).click();
    await page.waitForTimeout(400);
    const requests = call(root, 'workbench_requests', { action: 'list', scope: 'project' });
    assert.ok(requests.requests.some((item) => item.source_plugin === 'pm-verify' && item.prompt.includes('[R01]')));
    assert.deepEqual(errors, []);
  },
);
