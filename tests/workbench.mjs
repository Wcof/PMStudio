import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { createHash, randomUUID } from 'node:crypto';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { createRequire } from 'node:module';
import { spawn, execFileSync } from 'node:child_process';
import http from 'node:http';
import vm from 'node:vm';

const repo = path.resolve(import.meta.dirname, '..');
const bin = process.env.PM_STUDIO_BIN || path.join(repo, 'target/debug/pm-studio');
const read = (file) => JSON.parse(fs.readFileSync(file, 'utf8'));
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
function install(root, name = '产品') {
  call(root, 'project_open', {
    initialize: {
      schema_version: 1,
      id: 'project-' + randomUUID(),
      name,
      mode: 'project',
      data_root: 'pm',
      personal_roots: [],
    },
  });
  const binary = path.join(root, '.pm-studio/runtime/bin/pm-studio');
  write(binary, 'project-local-binary');
  write(path.join(root, '.agents/skills/pm-studio/SKILL.md'), '---\nname: pm-studio\n---\n');
  write(path.join(root, '.pm-studio/setup.json'), {
    schema_version: 1,
    root,
    binary,
    version: 'pm-studio 3.0.0',
    provenance: { binary_sha256: createHash('sha256').update('project-local-binary').digest('hex') },
    verification: { cli: 'passed', mcp: 'passed' },
  });
}
function waitingTask(root, revision) {
  const id = 'task-' + randomUUID();
  call(root, 'task_start', {
    expected_revision: revision,
    operation_id: 'start-' + randomUUID(),
    input: {
      id,
      contract: {
        goal: '商城退货规则需要确认',
        interaction: 'discuss',
        scope: 'project',
        strategy: 'model_first',
        artifacts: [],
        acceptance: ['明确退货期限'],
        parent_id: null,
        authorization_basis: '用户在宿主中提出预约讨论',
      },
    },
  });
  const task = call(root, 'task_resume', { id })?.task;
  call(root, 'task_status', {
    operation_id: 'wait-' + randomUUID(),
    expected_revision: call(root, 'project_open', {}).revision,
    input: { id, task_revision: task.revision, status: 'waiting_input', reason: '等待确认退货期限' },
  });
  return id;
}
async function start(t) {
  const tmp = path.join(repo, '.tmp/workbench-ui');
  fs.mkdirSync(tmp, { recursive: true });
  const dir = fs.mkdtempSync(path.join(tmp, 'case-'));
  const home = path.join(dir, 'home');
  const root = path.join(dir, 'A 项目');
  fs.mkdirSync(root);
  fs.mkdirSync(home);
  const child = spawn(bin, ['studio', '--no-open'], {
    cwd: dir,
    env: {
      ...process.env,
      HOME: dir,
      USERPROFILE: dir,
      PM_STUDIO_HOME: home,
      PM_STUDIO_HOST: 'workbuddy',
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
  const post = async (method, input = {}, status = 200) => {
    const response = await fetch(studio + 'api/' + method, {
      method: 'POST',
      headers: { origin: studio.slice(0, -1), 'Content-Type': 'application/json' },
      body: JSON.stringify(input),
    });
    const value = await response.json();
    assert.equal(response.status, status, JSON.stringify(value).slice(0, 240));
    return value;
  };
  const action = (tool, input) => post('workbench_action', { tool, input });
  return { studio, dir, home, root, post, action };
}

test('workbench API separates human todos, notifications, metrics and agent tasks', async (t) => {
  const { home, root, post, action } = await start(t);
  install(root, '商城');
  write(path.join(home, 'recent.json'), { version: 1, paths: [root] });
  const revision = call(root, 'project_open', {}).revision;
  const taskId = waitingTask(root, revision);
  const empty = await post('workbench');
  assert.ok(Array.isArray(empty.plugins) && empty.plugins.some((plugin) => plugin.id === 'pm-tasks'));
  assert.equal(empty.projects.length, 1);
  assert.equal(empty.projects[0].name, '商城');
  assert.equal(empty.tasks[0].id, taskId);
  assert.equal(empty.tasks[0].agent, true);
  assert.equal(empty.todos.length, 0);
  assert.ok(empty.notifications.some((item) => item.plugin === 'pm-tasks'));
  assert.ok(empty.metrics.some((metric) => metric.key === 'pm-tasks:agent_tasks_needs_action' && metric.value === 1));

  const todo = await action('workbench_todo_create', { title: '写周报', priority: 'high' });
  assert.equal(todo.plugin, 'local-todos');
  assert.equal(todo.human, true);
  const message = await action('workbench_message_add', { title: '系统消息', summary: '欢迎' });
  let page = await post('workbench');
  assert.equal(page.todos.length, 1);
  assert.ok(page.notifications.some((item) => item.key === message.key));
  await action('workbench_notification_action', { id: message.key, action: 'read' });
  page = await post('workbench');
  assert.equal(page.notifications.find((item) => item.key === message.key).read, true);
  await action('workbench_notification_action', { id: message.key, action: 'archive' });
  page = await post('workbench');
  assert.equal(page.notifications.some((item) => item.key === message.key), false);
  const done = await action('workbench_todo_update', { id: todo.id, plugin: todo.plugin, status: 'done' });
  assert.equal(done.status, 'done');
  await post('workbench_action', { tool: 'not_allowed', input: {} }, 400);
});

test('workbench installs, disables and removes declarative plugins', async (t) => {
  const { dir, post, action } = await start(t);
  const plugin = path.join(dir, 'plugin');
  write(path.join(plugin, 'plugin.json'), {
    protocol: 1,
    id: 'acme-messages',
    name: 'Acme 消息',
    version: '1.0.0',
    scope: 'personal',
    runtime: { kind: 'declarative' },
    capabilities: { todos: true, notifications: true, metrics: true, cards: true },
  });
  write(path.join(plugin, 'todos.json'), { items: [{ id: 'a1', title: '插件待办' }] });
  write(path.join(plugin, 'messages.json'), { items: [{ id: 'm1', title: '插件消息' }] });
  write(path.join(plugin, 'metrics.json'), { items: [{ key: 'ext', label: '插件指标', value: 3 }] });
  write(path.join(plugin, 'cards.json'), {
    items: [{ id: 'reading', title: '阅读清单', items: [{ title: '条目' }] }],
  });
  const installed = await action('workbench_plugin_install', { source: plugin });
  assert.equal(installed.installed, true);
  let page = await post('workbench');
  assert.ok(page.todos.some((item) => item.key === 'acme-messages:a1'));
  assert.ok(page.notifications.some((item) => item.key === 'acme-messages:m1'));
  assert.ok(page.metrics.some((metric) => metric.key === 'acme-messages:ext' && metric.value === 3));
  assert.ok(page.custom_cards.some((card) => card.title === '阅读清单'));
  await action('workbench_plugin_set_enabled', { id: 'acme-messages', enabled: false });
  page = await post('workbench');
  assert.equal(page.todos.some((item) => item.plugin === 'acme-messages'), false);
  assert.equal(page.custom_cards.some((card) => card.plugin === 'acme-messages'), false);
  await action('workbench_plugin_set_enabled', { id: 'acme-messages', enabled: true });
  await action('workbench_plugin_remove', { id: 'acme-messages' });
  page = await post('workbench');
  assert.equal(page.plugins.some((item) => item.id === 'acme-messages'), false);
});

test(
  'workbench is the default home and still reaches projects and agent tasks',
  { timeout: 60000 },
  async (t) => {
    const { studio, home, root, post, action } = await start(t);
    install(root, '商城');
    write(path.join(home, 'recent.json'), { version: 1, paths: [root] });
    const revision = call(root, 'project_open', {}).revision;
    waitingTask(root, revision);
    await action('workbench_todo_create', { title: '写周报' });
    const { chromium } = createRequire(import.meta.url)(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
    const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 } });
    page.setDefaultTimeout(8000);
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto(studio);
    await page.getByRole('heading', { name: '工作台' }).waitFor();
    await page.getByRole('heading', { name: '消息与通知' }).waitFor();
    await page.getByRole('heading', { name: '我的待办' }).waitFor();
    await page.getByRole('heading', { name: 'Agent 任务' }).waitFor();
    await page.getByRole('heading', { name: '统计指标' }).waitFor();
    await page.getByText('写周报').waitFor();
    await page.getByLabel('新建待办').fill('评审 PRD');
    await page.getByRole('button', { name: '添加', exact: true }).click();
    await page.getByText('评审 PRD').waitFor();
    await page.getByRole('button', { name: '完成待办 评审 PRD' }).click();
    await page.getByRole('button', { name: '重新打开待办 评审 PRD' }).waitFor();
    await page.getByRole('button', { name: '打开任务', exact: true }).click();
    await page.locator('.project-name').filter({ hasText: '商城' }).waitFor();
    await page.getByRole('button', { name: '返回我的项目', exact: true }).click();
    await page.getByRole('heading', { name: '我的项目' }).waitFor();
    await page.getByRole('button', { name: '工作台', exact: true }).click();
    await page.getByRole('heading', { name: '工作台' }).waitFor();
    assert.deepEqual(errors, []);
  },
);

test('DSH adapter registers host tools, same-origin route and client slots', async () => {
  const dir = fs.mkdtempSync(path.join(repo, '.tmp/workbench-ui/dsh-'));
  const previous = process.env.PM_STUDIO_HOME;
  process.env.PM_STUDIO_HOME = dir;
  try {
    const mod = await import('../adapters/dsh-workbench/index.js');
    const tools = new Map();
    const routes = [];
    const ctx = {
      tools: {
        register(definition) {
          tools.set(definition.name, definition);
          return () => tools.delete(definition.name);
        },
      },
      webServer: {
        register(route) {
          routes.push(route);
          return () => {};
        },
      },
      effect(callback) {
        return callback();
      },
    };
    mod.apply(ctx, { binary: path.resolve(bin), projects: [] });
    assert.deepEqual(
      [...tools.keys()].sort(),
      [
        'pm_studio_plugin_call',
        'pm_studio_plugin_skill_read',
        'pm_studio_plugin_tools',
        'pm_studio_todo_create',
        'pm_studio_todo_update',
        'pm_studio_workbench_home',
        'pm_studio_workbench_plugins',
        'pm_studio_workbench_protocol',
        'pm_studio_workbench_requests',
      ],
    );
    assert.equal(routes.length, 1);
    assert.equal(routes[0].path, '/pm-studio-workbench');
    assert.equal(routes[0].auth, 'required');
    const protocol = await tools.get('pm_studio_workbench_protocol').execute({}, {});
    assert.equal(protocol.protocol, 1);
    const created = await tools.get('pm_studio_todo_create').execute({ title: 'DSH 待办' }, {});
    assert.equal(created.plugin, 'local-todos');
    const server = http.createServer((request, response) => {
      routes[0].handler(request, response).catch((error) => {
        response.writeHead(500);
        response.end(String(error));
      });
    });
    await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
    try {
      const origin = 'http://127.0.0.1:' + server.address().port;
      const homeResponse = await fetch(origin + '/pm-studio-workbench/home');
      assert.equal(homeResponse.status, 200);
      const home = await homeResponse.json();
      assert.ok(home.todos.some((todo) => todo.title === 'DSH 待办'));
      const actionResponse = await fetch(origin + '/pm-studio-workbench/action', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          tool: 'workbench_todo_update',
          input: { id: created.id, plugin: created.plugin, status: 'done' },
        }),
      });
      assert.equal(actionResponse.status, 200);
      assert.equal((await actionResponse.json()).status, 'done');
      const invalid = await fetch(origin + '/pm-studio-workbench/action', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ tool: 'not_allowed', input: {} }),
      });
      assert.equal(invalid.status, 400);
    } finally {
      await new Promise((resolve) => server.close(resolve));
    }

    let spec;
    const source = fs.readFileSync(
      path.join(repo, 'adapters/dsh-workbench/client.js'),
      'utf8',
    );
    vm.runInNewContext(source, {
      window: { __ModuleLoader__: { load(value) { spec = value; } } },
    });
    assert.equal(spec.id, '@local/pm-studio-workbench');
    const React = {
      createElement() {
        return {};
      },
      useState(value) {
        return [value, () => {}];
      },
      useEffect() {},
    };
    const plugin = spec.factory((name) => {
      if (name === 'react') return React;
      throw new Error('unexpected require ' + name);
    });
    const registered = [];
    plugin.apply({
      slots: {
        inject(_name, callback) {
          return callback();
        },
        register(options, component) {
          registered.push([options, typeof component]);
          return () => {};
        },
      },
    });
    assert.deepEqual(
      registered.map(([options, kind]) => [options.name, options.key || options.id, kind]),
      [
        ['main', 'pm-studio-workbench', 'function'],
        ['sidebar.panellist', 'pm-studio-workbench', 'function'],
      ],
    );
  } finally {
    if (previous === undefined) delete process.env.PM_STUDIO_HOME;
    else process.env.PM_STUDIO_HOME = previous;
    fs.rmSync(dir, { force: true, recursive: true });
  }
});

test(
  'v4 WP1: weekly-brief slot plugin mounts sandboxed home-card and postMessage bridge',
  { timeout: 60000 },
  async (t) => {
    const { studio, post, action, dir } = await start(t);
    const source = path.join(repo, 'examples/workbench-plugins/weekly-brief');
    const installed = await action('workbench_plugin_install', { source });
    assert.equal(installed.plugin.protocol, 2);
    assert.equal(installed.plugin.permission_label, '只读/沙箱视图');
    assert.equal(installed.plugin.skill_count, 1);
    const { chromium } = createRequire(import.meta.url)(
      process.env.PM_STUDIO_PLAYWRIGHT || 'playwright',
    );
    const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    page.setDefaultTimeout(8000);
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto(studio);
    await page.getByRole('heading', { name: '工作台' }).waitFor();
    const frameElement = page.locator('.wb-plugin-card iframe');
    await frameElement.waitFor();
    const sandbox = await frameElement.getAttribute('sandbox');
    assert.equal(sandbox, 'allow-scripts allow-forms');
    assert.equal(sandbox.includes('allow-same-origin'), false);
    const frame = page.frameLocator('.wb-plugin-card iframe');
    await frame.locator('#context-btn').waitFor();
    const contextReply = await frame.locator('body').evaluate(
      () =>
        new Promise((resolve) => {
          const channel = new URLSearchParams(location.hash.slice(1)).get('pm_channel');
          const handler = (event) => {
            if (event.data?.request_id === 'test-context') {
              window.removeEventListener('message', handler);
              resolve(event.data);
            }
          };
          window.addEventListener('message', handler);
          window.parent.postMessage(
            { protocol: 'pm-studio-plugin-v2', channel, request_id: 'test-context', action: 'getContext', payload: {} },
            '*',
          );
          setTimeout(() => resolve(null), 4000);
        }),
    );
    assert.equal(contextReply.ok, true);
    assert.equal(contextReply.result.plugin.id, 'weekly-brief');
    assert.equal(typeof contextReply.result.theme, 'string');
    const blocked = await frame.locator('body').evaluate(
      () =>
        new Promise((resolve) => {
          const handler = (event) => {
            if (event.data?.request_id === 'wrong-channel') resolve('replied');
          };
          window.addEventListener('message', handler);
          window.parent.postMessage(
            { protocol: 'pm-studio-plugin-v2', channel: 'wrong', request_id: 'wrong-channel', action: 'getContext', payload: {} },
            '*',
          );
          setTimeout(() => resolve('silent'), 500);
        }),
    );
    assert.equal(blocked, 'silent');
    await frame.locator('#notify-btn').click();
    await page.locator('#toast').filter({ hasText: '周报卡片已准备就绪' }).waitFor();
    assert.equal(await page.locator('.wb-plugin-card').count(), 1);
    await page.locator('.wb-plugins-fold > summary').click();
    const row = page.locator('.wb-plugin').filter({ hasText: '周报工作台' });
    await row.getByRole('button', { name: '禁用', exact: true }).click();
    await page.waitForFunction(() => document.querySelectorAll('.wb-plugin-card').length === 0);
    assert.equal(await page.locator('.wb-plugin-card').count(), 0);
    assert.deepEqual(errors, []);
  },
);

test(
  'v4 WP2: home dispatch bar creates pending request, CLI claim shows claimed, cancel/complete flow',
  { timeout: 60000 },
  async (t) => {
    const { studio, home, post } = await start(t);
    const cliRequest = (input) =>
      JSON.parse(
        execFileSync(bin, ['call', 'workbench_requests', '--input', '-'], {
          input: JSON.stringify(input),
          env: { PATH: process.env.PATH, PM_STUDIO_HOME: home, PM_STUDIO_HOST: 'cli' },
        }),
      );
    const { chromium } = createRequire(import.meta.url)(
      process.env.PM_STUDIO_PLAYWRIGHT || 'playwright',
    );
    const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    page.setDefaultTimeout(8000);
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto(studio);
    await page.getByRole('heading', { name: '向 Agent 派单' }).waitFor();
    await page.getByLabel('向 Agent 派单').fill('整理本周三条重点');
    await page.getByRole('button', { name: '提交派单', exact: true }).click();
    await page.getByText('派单：整理本周三条重点').waitFor();
    let data = await post('workbench');
    let task = data.tasks.find((item) => item.workbench_request?.status === 'pending');
    assert.ok(task, '提交后首页 Agent 任务出现 pending 派单');
    assert.equal(task.workbench_request.scope, 'personal');
    const id = task.workbench_request.id;

    cliRequest({ action: 'claim', scope: 'personal', id, actor: 'agent-x', run_id: 'run-x' });
    await page.getByRole('button', { name: '刷新工作台' }).click();
    await page.getByText('已认领').waitFor();
    data = await post('workbench');
    task = data.tasks.find((item) => item.workbench_request?.id === id);
    assert.equal(task.workbench_request.status, 'claimed');
    assert.equal(task.workbench_request.lease_expires_at > 0, true);

    await page.getByRole('button', { name: '取消派单' }).click();
    await page.waitForFunction(
      () => ![...document.querySelectorAll('.wb-task-item')].some((node) => node.textContent.includes('整理本周三条重点')),
    );
    const cancelled = cliRequest({ action: 'list', scope: 'personal', status: 'cancelled' });
    assert.ok(cancelled.requests.some((item) => item.id === id));

    await page.getByLabel('向 Agent 派单').fill('写一条发布公告');
    await page.getByRole('button', { name: '提交派单', exact: true }).click();
    await page.getByText('派单：写一条发布公告').waitFor();
    data = await post('workbench');
    const next = data.tasks.find((item) => item.workbench_request?.status === 'pending');
    cliRequest({ action: 'claim', scope: 'personal', id: next.workbench_request.id, actor: 'agent-y', run_id: 'run-y' });
    cliRequest({ action: 'complete', scope: 'personal', id: next.workbench_request.id, run_id: 'run-y', group_id: 'grp-y', note: '已完成' });
    await page.getByRole('button', { name: '刷新工作台' }).click();
    await page.waitForFunction(
      () => ![...document.querySelectorAll('.wb-task-item')].some((node) => node.textContent.includes('写一条发布公告')),
    );
    const done = cliRequest({ action: 'list', scope: 'personal', status: 'done' });
    assert.ok(done.requests.some((item) => item.id === next.workbench_request.id));
    assert.deepEqual(errors, []);
  },
);

test(
  'v4 WP6: mcp-reference sandbox iframe calls its own MCP tool through postMessage bridge',
  { timeout: 60000 },
  async (t) => {
    const { studio, action } = await start(t);
    const source = path.join(repo, 'examples/workbench-plugins/mcp-reference');
    const installed = await action('workbench_plugin_install', { source });
    assert.equal(installed.plugin.protocol, 2);
    assert.equal(installed.plugin.mcp.status, 'lazy');
    const { chromium } = createRequire(import.meta.url)(
      process.env.PM_STUDIO_PLAYWRIGHT || 'playwright',
    );
    const browser = await chromium.launch({ channel: process.env.PM_STUDIO_BROWSER || 'chromium' });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    page.setDefaultTimeout(12000);
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto(studio);
    await page.getByRole('heading', { name: '工作台' }).waitFor();
    const card = page.locator('.wb-plugin-card').filter({ hasText: 'MCP 面板' });
    await card.waitFor();
    const frameElement = card.locator('iframe');
    await frameElement.waitFor();
    assert.equal(await frameElement.getAttribute('sandbox'), 'allow-scripts allow-forms');
    const frame = page.frameLocator('.wb-plugin-card iframe');
    await frame.locator('#echo').waitFor();
    await frame.locator('#message').fill('你好 MCP');
    await frame.locator('#echo').click();
    let mcpResult = '';
    for (let attempt = 0; attempt < 120; attempt++) {
      mcpResult = await frame.locator('#result').innerText();
      if (mcpResult.includes('echo: 你好 MCP')) break;
      if (attempt === 40) await frame.locator('#echo').click();
      await page.waitForTimeout(200);
    }
    assert.match(mcpResult, /echo: 你好 MCP/);
    await action('workbench_plugin_remove', { id: 'mcp-reference' });
    await page.reload();
    await page.getByRole('heading', { name: '工作台' }).waitFor();
    await page.waitForFunction(() => !document.body.textContent.includes('MCP 面板'));
    assert.equal(await page.locator('.wb-plugin-card').count(), 0);
    assert.deepEqual(errors, []);
  },
);
