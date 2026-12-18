// 只有本机进程管理项目目录和最近列表。浏览器通过项目键操作已打开的项目。
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { execFile, spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { promisify } from 'node:util';
import { digest, designSnapshot, asset, ensure } from './canvas/catalog.mjs';
import { projectStatus } from './status.mjs';
import { discover, installation } from './discovery.mjs';
import { render } from './canvas/export.mjs';
import { acquireCanvas, configureCanvasHost, releaseCanvas, stopCanvasHost } from './plugin_host.mjs';

const run = promisify(execFile);
const home = process.env.PM_STUDIO_HOME || path.join(os.homedir(), '.pm-studio');
const file = path.join(home, 'recent.json');
const limit = 20;
function recent() {
  if (!fs.existsSync(file)) return [];
  const s = fs.lstatSync(file);
  ensure(s.isFile() && s.size < 128 * 1024, '最近项目文件无效，已保留原文件');
  const { version, paths } = JSON.parse(fs.readFileSync(file, 'utf8'));
  ensure(
    version === 1 && Array.isArray(paths) && paths.every((v) => typeof v === 'string' && path.isAbsolute(v)),
    '最近项目格式不兼容',
  );
  return paths.slice(0, limit);
}
function remember(paths) {
  fs.mkdirSync(home, { recursive: true, mode: 0o700 });
  const tmp = file + '.' + randomUUID();
  try {
    fs.writeFileSync(tmp, JSON.stringify({ version: 1, paths: paths.slice(0, limit) }), {
      flag: 'wx',
      mode: 0o600,
      flush: true,
    });
    fs.renameSync(tmp, file);
  } finally {
    fs.rmSync(tmp, { force: true });
  }
}
function directory(value) {
  ensure(
    typeof value === 'string' && value.length <= 4096 && path.isAbsolute(value) && !value.includes('\0'),
    '请填写本机项目的绝对路径',
  );
  const root = fs.realpathSync(value);
  ensure(fs.statSync(root).isDirectory() && root !== path.parse(root).root, '请选择一个项目目录');
  return root;
}
const identifier = (root) => digest(root).slice(0, 24);
const active = new Map();
const running = new Set();
let program, studioOrigin;
export function stop() {
  for (const proc of running) proc.kill();
  stopCanvasHost();
}

async function core(root) {
  return runCore(['--root', root, 'studio-data']);
}
async function runCore(args, timeout = 30000) {
  ensure(running.size < 6, '有多个操作在进行，请稍后重试');
  const job = run(program, args, {
    env: {
      PATH: process.env.PATH,
      PM_STUDIO_HOST: 'cli',
      ...(process.env.HOME ? { HOME: process.env.HOME } : {}),
      ...(process.env.USERPROFILE ? { USERPROFILE: process.env.USERPROFILE } : {}),
      ...(process.env.PM_STUDIO_HOME ? { PM_STUDIO_HOME: process.env.PM_STUDIO_HOME } : {}),
    },
    maxBuffer: 32 * 1024 * 1024,
    timeout,
  });
  running.add(job.child);
  try {
    return JSON.parse((await job).stdout);
  } catch (e) {
    if (e.code === 'ENOENT') throw Error('工作台核心程序已丢失，请重新启动 PM Studio');
    if (e.code === 'EACCES' || e.code === 'EPERM')
      throw Error('工作台核心程序无法执行，请检查程序的执行权限后重新启动 PM Studio');
    if (e.code === 'ERR_CHILD_PROCESS_STDIO_MAXBUFFER')
      throw Error('项目返回的数据量过大，请检查项目记录大小');
    if (e.killed) throw Error('工作台核心程序响应超时或被中断，请刷新后重试');
    let code, message;
    try {
      const parsed = JSON.parse(e.stderr);
      code = parsed.code;
      message = parsed.message;
    } catch {
      throw Error('工作台核心程序未返回有效结果，请重新启动 PM Studio');
    }
    const hint = {
      WORKSPACE_BUSY: '项目正在写入，请稍后刷新',
      RECOVERY_REQUIRED: '发现未完成提交，请先在原宿主恢复项目',
      SCHEMA_UNSUPPORTED: '当前版本无法读取该项目，请核对程序版本',
      REVISION_CONFLICT: '项目内容已变化，请刷新后重试',
      SIZE_LIMIT: '超过工作空间容量，请检查项目文件大小',
      PATH_REJECTED: '项目路径存在异常，请检查符号链接或目录权限',
      INVALID_INPUT: '项目记录的格式异常，请检查配置、任务和交付文件',
      PLUGIN_EXISTS: '已存在同名插件，先移除后再安装',
      PLUGIN_NOT_FOUND: '未找到插件，请刷新插件列表',
      PLUGIN_PROTOCOL_UNSUPPORTED: '插件协议版本不受支持，请按接入协议修正',
      PLUGIN_INVALID: '插件清单或数据文件无效，请核对后重试',
      PLUGIN_DISABLED: '插件已禁用，请先启用',
      PLUGIN_TOOL_NOT_FOUND: '插件未声明该工具',
      PLUGIN_ACTION_FAILED: '插件执行失败，请检查插件实现',
      TODO_NOT_FOUND: '待办不存在或已变化，请刷新后重试',
    };
    throw Error(hint[code] || message || '项目操作失败（' + code + '）');
  } finally {
    running.delete(job.child);
  }
}
function coreEnv() {
  return {
    PATH: process.env.PATH,
    PM_STUDIO_HOST: 'cli',
    ...(process.env.HOME ? { HOME: process.env.HOME } : {}),
    ...(process.env.USERPROFILE ? { USERPROFILE: process.env.USERPROFILE } : {}),
    ...(process.env.PM_STUDIO_HOME ? { PM_STUDIO_HOME: process.env.PM_STUDIO_HOME } : {}),
  };
}
/** 通过 stdin 传 JSON 给核心（doc_edit 可达 512 KiB，避免命令行参数上限）。 */
function runCoreInput(args, input) {
  return new Promise((resolve, reject) => {
    if (running.size >= 6) return reject(Error('有多个操作在进行，请稍后重试'));
    const child = spawn(program, args, { env: coreEnv(), stdio: ['pipe', 'pipe', 'pipe'] });
    running.add(child);
    const out = [];
    const err = [];
    child.stdout.on('data', (chunk) => out.push(chunk));
    child.stderr.on('data', (chunk) => err.push(chunk));
    child.on('error', (error) => {
      running.delete(child);
      reject(error);
    });
    child.on('close', (code) => {
      running.delete(child);
      if (code === 0) {
        try {
          resolve(JSON.parse(Buffer.concat(out).toString('utf8')));
        } catch {
          reject(Error('工作台核心程序未返回有效结果，请重新启动 PM Studio'));
        }
        return;
      }
      let parsed = null;
      try {
        parsed = JSON.parse(Buffer.concat(err).toString('utf8'));
      } catch {
        /* fallthrough */
      }
      reject(Error(parsed?.message || parsed?.code || '文档操作失败'));
    });
    child.stdin.end(JSON.stringify(input));
  });
}

const workbenchTools = new Set([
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
function workbenchRoots() {
  const paths = new Set([...listed.values()].map((entry) => entry.path));
  try {
    for (const item of recent()) {
      try {
        if (installation(item)) paths.add(item);
      } catch {
        /* 单个最近目录失效不影响工作台 */
      }
    }
  } catch {
    /* 最近记录不可用时只使用已发现项目 */
  }
  return [...paths];
}
async function workbenchData(initial = []) {
  if (!listed.size) {
    try {
      await projectList(initial);
    } catch {
      /* 会话索引不可用时核心仍可读取个人作用域与最近项目 */
    }
  }
  return runCore([
    'workbench-data',
    '--input',
    JSON.stringify({ projects: workbenchRoots() }),
  ]);
}
async function workbenchAction(tool, input) {
  return runCore(['workbench-action', tool, '--input', JSON.stringify(input)]);
}
async function load(root) {
  ensure(installation(root), '未找到与此目录匹配的完整 PM Studio 安装，请在原宿主检查插件安装。');
  const data = await core(root);
  const key = identifier(root);
  const warnings = data.warnings;
  const designs = [];
  const shots = new Map();
  for (const item of data.artifacts) {
    for (const [name, hash] of item.screenshots || []) {
      if (!/^[a-f0-9]{64}$/.test(hash)) continue;
      shots.set(hash, name);
    }
  }
  for (const dir of data.directories) {
    try {
      const { boards, links, title, feedback, pending_count, revision, fingerprint } = designSnapshot(
        root,
        dir,
      );
      designs.push({
        dir,
        fingerprint,
        title,
        boards,
        links,
        feedback,
        pending: pending_count,
        revision,
      });
    } catch (e) {
      warnings.push('画布 ' + dir + ' 未能载入，请检查清单、资源和工作区版本。');
    }
  }
  if (!active.has(key) && active.size >= limit) active.delete(active.keys().next().value);
  const prior = active.get(key)?.cover;
  const cover =
    prior && designs.find((d) => d.dir === prior.dir)?.fingerprint === prior.fingerprint ? prior : null;
  active.set(key, {
    root,
    cover,
    candidates: coverShots(data),
    dirs: new Set(designs.map((d) => d.dir)),
    shots,
  });
  return { ...data, root, key, designs, cover: cover && { dir: cover.dir, id: cover.id } };
}
function current(key) {
  const item = active.get(key);
  ensure(
    item && directory(item.root) === item.root && installation(item.root),
    '项目已移动或安装已失效，请返回项目列表',
  );
  return item;
}
/** 取得已启用第三方插件的规范目录；不存在或已禁用时返回 null（/plugin-view 调用）。 */
export async function pluginViewRoot(pluginId) {
  if (typeof pluginId !== 'string' || !/^[a-z0-9-]{1,64}$/.test(pluginId)) return null;
  try {
    const data = await workbenchData();
    const plugin = (data.plugins || []).find((item) => item.id === pluginId);
    if (!plugin || !plugin.enabled || plugin.source === 'builtin' || !plugin.path) return null;
    return fs.realpathSync(plugin.path);
  } catch {
    return null;
  }
}
export function screenshot(key, hash) {
  const { root, shots } = current(key);
  return readShot(root, shots.get(hash), hash);
}
function readShot(root, name, hash) {
  const file = asset(root, name);
  ensure(fs.statSync(file).size <= 4 * 1024 * 1024);
  const bytes = fs.readFileSync(file);
  ensure(digest(bytes) === hash && bytes.subarray(0, 8).toString('hex') === '89504e470d0a1a0a', '截图已变更');
  return bytes;
}
function coverShots(data) {
  return data.artifacts
    .filter((a) => a.kind === 'prototype')
    .flatMap((a) => {
      const entry = Object.keys(a.pages).find((id) => a.pages[id] === a.path);
      const priority = ([file]) =>
        file
          .split('/')
          .pop()
          .replace(/^shot-\d+-/, '') ===
        entry + '.png';
      return a.screenshots.toSorted((a, b) => Number(priority(b)) - Number(priority(a)));
    })
    .slice(0, 12);
}

// 列表只下发摘要。缩略图和状态复用一次核心读取，按需打开项目时再读取全文。
let listed = new Map();
const readers = new Set();
function summary(key) {
  const entry = listed.get(key);
  ensure(entry && installation(entry.path), '项目已移除或安装已失效，请刷新列表');
  if (!entry.read)
    entry.read = (async () => {
      while (readers.size >= 3) await Promise.race(readers);
      const job = core(entry.path);
      const slot = job.catch(() => null);
      readers.add(slot);
      try {
        const data = await job;
        entry.shots = coverShots(data);
        const activity = data.events.filter((e) => e.purpose === 'usage').map((e) => e.time);
        return {
          status: projectStatus(data),
          updated: Math.max(
            entry.updated,
            data.tasks[0]?.updated || 0,
            data.docs[0]?.updated || 0,
            ...activity,
          ),
        };
      } finally {
        readers.delete(slot);
      }
    })();
  return entry.read;
}
const pending = new Map();
export async function thumbnail(key) {
  const entry = listed.get(key);
  ensure(entry || active.has(key));
  if (pending.has(key)) return pending.get(key);
  const task = async () => {
    const item = active.has(key) && current(key);
    const root = item ? item.root : directory(entry.path);
    ensure(installation(root));
    if (item?.cover) return item.cover.bytes;
    if (!item && !entry.shots) await summary(key);
    const candidates = item ? item.candidates : entry.shots;
    for (const [name, hash] of candidates) {
      try {
        return readShot(root, name, hash);
      } catch {
        // 该张留图已过期或移除，尝试下一张有摘要的留图。
      }
    }
    return null;
  };
  const promise = task().finally(() => pending.delete(key));
  pending.set(key, promise);
  return promise;
}

let capturing = false;
async function captureCover({ key, dir, id }) {
  const item = current(key);
  ensure(!capturing, '请等待缩略图生成完成');
  capturing = true;
  try {
    const { url } = await acquireCanvas({ key, dir, owner: 'cover', root: item.root });
    const state = await (await fetch(url + 'state', { signal: AbortSignal.timeout(10000) })).json();
    ensure(
      state.boards.some((b) => b.id === id),
      '画板已变化，请刷新后重试',
    );
    // 工作台只加载自己的浏览器依赖，绝不从被打开的项目查找 Node 模块。
    const { bytes } = await render(
      import.meta.dirname,
      state.preview,
      state,
      { id, format: 'png' },
      null,
      640,
    );
    ensure(bytes.length <= 4 * 1024 * 1024, '缩略图超过 4 MiB');
    ensure(
      current(key) === item && designSnapshot(item.root, dir).fingerprint === state.fingerprint,
      '原稿已变化，请刷新后重试',
    );
    item.cover = { dir, id, bytes, fingerprint: state.fingerprint };
    return { dir, id };
  } finally {
    releaseCanvas(key, dir, 'cover');
    capturing = false;
  }
}
async function chooseDirectory() {
  ensure(process.platform === 'darwin', '请粘贴本地项目路径');
  try {
    return {
      path: (
        await run(
          'osascript',
          ['-e', 'POSIX path of (choose folder with prompt "选择 PM Studio 项目目录")'],
          { timeout: 90000 },
        )
      ).stdout.trimEnd(),
    };
  } catch (e) {
    if (e.stderr?.includes('(-128)')) return { path: null };
    throw Error('目录选择器不可用，可粘贴目录路径');
  }
}

async function projectList(initial) {
  const warnings = [],
    paths = new Map();
  let saved = [];
  try {
    saved = recent();
  } catch {
    warnings.push('最近项目记录不可用，仍可检索宿主会话。');
  }
  try {
    const { projects, unavailable } = await discover();
    for (const project of projects) paths.set(project.path, project);
    if (unavailable.length) warnings.push(unavailable.join('、') + ' 的会话索引暂不可用。');
  } catch {
    warnings.push('会话检索暂不可用，请刷新或打开本地项目。');
  }
  for (const p of [...initial, ...saved]) {
    try {
      const root = directory(p);
      const name = installation(root);
      if (!name) throw Error();
      if (!paths.has(root)) paths.set(root, { path: root, name, hosts: [], updated: 0 });
    } catch {
      if (initial.includes(p)) warnings.push('指定目录不可用或未完整安装 PM Studio。');
    }
  }
  const result = [...paths.values()].map((p) => ({ ...p, key: identifier(p.path) }));
  listed = new Map(result.map((p) => [p.key, { ...p }]));
  return { mac: process.platform === 'darwin', warning: [...new Set(warnings)].join(''), paths: result };
}

const fields = {
  list: [],
  workbench: [],
  workbench_action: ['tool', 'input'],
  open: ['path'],
  forget: ['path'],
  refresh: ['key'],
  canvas: ['key', 'dir', 'embedded'],
  release: ['key', 'dir', 'owner'],
  cover: ['key', 'dir', 'id'],
  pick: [],
  summary: ['key'],
  doc_read: ['key', 'path', 'mode', 'anchors', 'anchor', 'line_range'],
  doc_edit: ['key', 'path', 'action', 'anchor', 'new_anchor', 'title', 'level', 'content', 'own_only', 'position', 'relative_to', 'before', 'after', 'expected_digest', 'run_id', 'group_id', 'actor_id', 'owner', 'summary', 'rule', 'rule_id', 'source_refs', 'status', 'decision', 'actor', 'precondition', 'effect', 'failure', 'table_index', 'row', 'column', 'value', 'values', 'cells', 'row_values', 'locked', 'comment_id', 'text', 'comment_text', 'author', 'ops'],
  doc_compile_contract: ['key', 'path', 'write', 'rule_contract_path'],
  record_decide: ['key', 'id', 'decision', 'rationale'],
  retro_record: ['key', 'title', 'body'],
};
export function setup(binary, paths, origin) {
  program = binary;
  studioOrigin = origin;
  configureCanvasHost({
    studioOrigin: origin,
    isPrototypeEnabled: async () => {
      try {
        const data = await workbenchData();
        return data.plugins?.find((plugin) => plugin.id === 'pm-prototypes')?.enabled === true;
      } catch {
        return false;
      }
    },
  });
  return [...new Set(paths.map((p) => path.resolve(p)))].slice(0, limit);
}
export async function request(method, input, initial) {
  ensure(
    Object.hasOwn(fields, method) &&
      input &&
      typeof input === 'object' &&
      !Array.isArray(input) &&
      Object.keys(input).every((k) => fields[method].includes(k)),
    '请求无效',
  );
  if (method === 'list') return projectList(initial);
  if (method === 'workbench') return workbenchData(initial);
  if (method === 'retro_record') {
    const item = current(input.key);
    return runCoreInput(['--root', item.root, 'studio-retro-record', '--input', '-'], {
      title: input.title,
      body: input.body,
    });
  }
  if (method === 'record_decide') {
    const item = current(input.key);
    const payload = { ...input };
    delete payload.key;
    return runCoreInput(['--root', item.root, 'studio-record-decide', '--input', '-'], payload);
  }
  if (method === 'doc_read' || method === 'doc_edit' || method === 'doc_compile_contract') {
    const item = current(input.key);
    const payload = { ...input };
    delete payload.key;
    if (method === 'doc_edit') {
      return runCoreInput(['--root', item.root, 'doc-edit-ui', '--input', '-'], payload);
    }
    if (method === 'doc_read') {
      return runCoreInput(['--root', item.root, 'studio-doc-read', '--input', '-'], payload);
    }
    return runCoreInput(['--root', item.root, 'call', method, '--input', '-'], payload);
  }
  if (method === 'workbench_action') {
    ensure(
      typeof input.tool === 'string' && workbenchTools.has(input.tool),
      '请求无效',
    );
    ensure(
      input.input &&
        typeof input.input === 'object' &&
        !Array.isArray(input.input) &&
        JSON.stringify(input.input).length <= 256 * 1024,
      '请求无效',
    );
    return workbenchAction(input.tool, input.input);
  }
  if (method === 'summary') return summary(input.key);
  if (method === 'pick') return chooseDirectory();
  if (method === 'forget') {
    const saved = recent().filter((p) => p !== input.path);
    remember(saved);
    const i = initial.indexOf(input.path);
    if (i >= 0) initial.splice(i, 1);
    const item = active.get(identifier(input.path));
    if (item) item.cover = null;
    return { ok: true };
  }
  if (method === 'release') {
    ensure(typeof input.owner === 'string' && /^[a-f0-9-]{36}$/.test(input.owner));
    releaseCanvas(input.key, input.dir, input.owner);
    return { ok: true };
  }
  if (method === 'canvas') {
    const { root, dirs } = current(input.key);
    ensure(dirs.has(input.dir), '请选择当前项目的原型');
    if (input.embedded === undefined) {
      return acquireCanvas({ key: input.key, dir: input.dir, owner: 'window', root });
    }
    ensure(input.embedded === true);
    const owner = randomUUID();
    return { ...(await acquireCanvas({ key: input.key, dir: input.dir, owner, root })), owner };
  }
  if (method === 'cover') return captureCover(input);
  if (method === 'refresh') return load(current(input.key).root);
  const root = directory(input.path);
  const result = await load(root);
  if (listed.get(result.key)?.hosts.length) return result;
  try {
    remember([root, ...recent().filter((p) => p !== root)]);
  } catch {
    result.warnings.push('最近项目列表未保存。');
  }
  return result;
}
