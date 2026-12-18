/**
 * Host half of the PM Studio workbench bundle.
 *
 * It exposes the workbench as DSH agent tools and a same-origin route for the
 * Client panel. The workbench core stays in the pm-studio program; this bundle
 * only translates between DSH and the workbench protocol.
 */
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';

const run = promisify(execFile);
const PREFIX = '/pm-studio-workbench';
const ACTIONS = new Set([
  'workbench_plugin_install',
  'workbench_plugin_set_enabled',
  'workbench_plugin_remove',
  'workbench_plugin_call',
  'workbench_plugin_tools',
  'workbench_plugin_skill_read',
  'workbench_requests',
  'workbench_todo_create',
  'workbench_todo_update',
  'workbench_notification_action',
  'workbench_message_add',
]);

export const inject = ['tools', 'webServer'];

function output() {
  return {
    schema: { type: 'object', additionalProperties: true },
    render: (_args, value) => [{ type: 'text', text: JSON.stringify(value) }],
  };
}

function jsonResponse(response, status, value) {
  const body = JSON.stringify(value);
  response.writeHead(status, {
    'content-type': 'application/json; charset=utf-8',
    'cache-control': 'no-store',
    'x-content-type-options': 'nosniff',
  });
  response.end(body);
}

async function readBody(request, limit = 256 * 1024) {
  const chunks = [];
  let size = 0;
  for await (const chunk of request) {
    size += chunk.length;
    if (size > limit) throw new Error('请求过大');
    chunks.push(chunk);
  }
  return Buffer.concat(chunks).toString('utf8');
}

export function apply(ctx, config = {}) {
  const binary = config.binary || process.env.PM_STUDIO_BIN || 'pm-studio';
  const projects = Array.isArray(config.projects) ? config.projects : [];
  const invoke = async (args) => {
    try {
      const { stdout } = await run(binary, args, {
        timeout: 30000,
        maxBuffer: 32 * 1024 * 1024,
        env: { ...process.env, PM_STUDIO_HOST: 'deepseek-harness' },
      });
      return JSON.parse(stdout);
    } catch (error) {
      const detail = String(error?.stderr || error?.message || error).trim();
      throw new Error(`PM Studio 工作台调用失败：${detail.slice(0, 500)}`);
    }
  };
  const home = () =>
    invoke(['workbench-data', '--input', JSON.stringify({ projects })]);
  const action = (tool, input = {}) =>
    invoke(['workbench-action', tool, '--input', JSON.stringify(input)]);
  const tool = (name, description, parameters, execute) =>
    ctx.effect(() =>
      ctx.tools.register({
        name,
        description,
        parameters,
        output: output(),
        execute: async (args) => execute(args ?? {}),
      }),
    );

  tool(
    'pm_studio_workbench_home',
    '读取 PM Studio 工作台首页：消息通知、人的待办、Agent 任务、统计指标、项目概览与插件状态。',
    { type: 'object', properties: {}, additionalProperties: false },
    async () => home(),
  );
  tool(
    'pm_studio_workbench_plugins',
    '列出 PM Studio 工作台的内置与已安装插件、能力、工具和错误。',
    { type: 'object', properties: {}, additionalProperties: false },
    async () => action('workbench_plugins'),
  );
  tool(
    'pm_studio_workbench_protocol',
    '读取 PM Studio 工作台插件协议、清单示例、数据格式与 AI 快速接入步骤。',
    { type: 'object', properties: {}, additionalProperties: false },
    async () => action('workbench_protocol'),
  );
  tool(
    'pm_studio_todo_create',
    '创建人的待办（不是 Agent 任务）。可指定待办插件，省略时使用 local-todos。',
    {
      type: 'object',
      properties: {
        title: { type: 'string', description: '待办标题' },
        notes: { type: 'string', description: '可选备注' },
        due: { type: 'string', description: '可选截止时间或日期' },
        priority: { type: 'string', enum: ['low', 'normal', 'high'] },
        plugin: { type: 'string', description: '可选待办插件 id' },
      },
      required: ['title'],
      additionalProperties: false,
    },
    async (args) => action('workbench_todo_create', args),
  );
  tool(
    'pm_studio_todo_update',
    '更新或完成人的待办。不能用于修改 Agent 任务状态。',
    {
      type: 'object',
      properties: {
        id: { type: 'string', description: '待办 id' },
        plugin: { type: 'string', description: '待办所属插件；同一 id 在多个插件时必填' },
        title: { type: 'string' },
        notes: { type: 'string' },
        status: { type: 'string', enum: ['open', 'done', 'snoozed'] },
        due: { type: 'string' },
        priority: { type: 'string', enum: ['low', 'normal', 'high'] },
      },
      required: ['id'],
      additionalProperties: false,
    },
    async (args) => action('workbench_todo_update', args),
  );
  tool(
    'pm_studio_plugin_call',
    '调用进程工作台插件声明的工具；先用 pm_studio_workbench_plugins 查看插件与工具。',
    {
      type: 'object',
      properties: {
        plugin: { type: 'string', description: '插件 id' },
        tool: { type: 'string', description: '插件声明的工具名' },
        input: { type: 'object', additionalProperties: true, description: '传给插件工具的参数对象' },
      },
      required: ['plugin', 'tool'],
      additionalProperties: false,
    },
    async (args) => {
      const result = await action('workbench_plugin_call', args);
      return { plugin: args.plugin, tool: args.tool, result };
    },
  );

  tool(
    'pm_studio_workbench_requests',
    '统一工作台派单总线：list/create/claim/renew/release/force_release/complete/reject/cancel；scope 可 project/personal/all。',
    {
      type: 'object',
      properties: {
        action: { type: 'string', enum: ['list', 'create', 'claim', 'renew', 'release', 'force_release', 'complete', 'reject', 'cancel'] },
        scope: { type: 'string', enum: ['project', 'personal', 'all'] },
        kind: { type: 'string', enum: ['workbench', 'project', 'doc', 'canvas'] },
        status: { type: 'string', enum: ['pending', 'claimed', 'done', 'rejected', 'cancelled'] },
        id: { type: 'string' },
        prompt: { type: 'string' },
        target: { type: 'object', additionalProperties: true },
        actor: { type: 'string' },
        run_id: { type: 'string' },
        group_id: { type: 'string' },
        note: { type: 'string' },
        reason: { type: 'string' },
        source_plugin: { type: 'string' },
        project_root: { type: 'string' },
      },
      additionalProperties: false,
    },
    async (args) => action('workbench_requests', args),
  );
  tool(
    'pm_studio_plugin_skill_read',
    '渐进披露按需读取指定插件 SKILL.md 或 references 参考文件（单次 <= 256 KiB）。',
    {
      type: 'object',
      properties: {
        plugin: { type: 'string', description: '插件 id' },
        skill: { type: 'string', description: '插件声明的 skill id' },
        reference: { type: 'string', description: '可选 references 相对路径' },
      },
      required: ['plugin', 'skill'],
      additionalProperties: false,
    },
    async (args) => action('workbench_plugin_skill_read', args),
  );
  tool(
    'pm_studio_plugin_tools',
    '懒启动并返回指定 v2 MCP / v1 进程插件声明的工具列表。',
    {
      type: 'object',
      properties: {
        plugin: { type: 'string', description: '插件 id' },
        refresh: { type: 'boolean', description: '是否刷新 tools/list 缓存' },
      },
      required: ['plugin'],
      additionalProperties: false,
    },
    async (args) => action('workbench_plugin_tools', args),
  );

  ctx.effect(() =>
    ctx.webServer.register({
      kind: 'prefix',
      path: PREFIX,
      auth: 'required',
      async handler(request, response) {
        try {
          const url = new URL(request.url, 'http://127.0.0.1');
          const route = url.pathname.slice(PREFIX.length) || '/';
          if (request.method === 'GET' && route === '/home') {
            return jsonResponse(response, 200, await home());
          }
          if (request.method === 'POST' && route === '/action') {
            let body;
            try {
              body = JSON.parse(await readBody(request));
            } catch {
              return jsonResponse(response, 400, { error: '请求格式无效' });
            }
            if (
              !body ||
              typeof body.tool !== 'string' ||
              !ACTIONS.has(body.tool) ||
              !body.input ||
              typeof body.input !== 'object' ||
              Array.isArray(body.input)
            ) {
              return jsonResponse(response, 400, { error: '请求无效' });
            }
            return jsonResponse(response, 200, await action(body.tool, body.input));
          }
          return jsonResponse(response, 404, { error: '未找到接口' });
        } catch (error) {
          return jsonResponse(response, 500, { error: error.message || String(error) });
        }
      },
    }),
  );
}
