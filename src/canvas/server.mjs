import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { randomUUID } from 'node:crypto';
import { openProject } from './project.mjs';
import { ensure, manifest, asset, typeOf } from './catalog.mjs';
import { instrument } from './source.mjs';
import { render } from './export.mjs';

const files = new Set(manifest.browser);
const servers = [];
const cleanups = [];
// 只有从工作台主动发起对照时才向预览端暴露这一次选中的版本。
let comparison;
const local = (name) => fs.readFileSync(new URL(name, import.meta.url));
function reply(res, data, type = 'application/json', code = 200) {
  res.writeHead(code, { 'Content-Type': type });
  res.end(type === 'application/json' && !Buffer.isBuffer(data) ? JSON.stringify(data) : data);
}
async function body(req, max = 128 * 1024) {
  const chunks = [];
  let size = 0;
  for await (const chunk of req) {
    size += chunk.length;
    ensure(size <= max, '提交内容过大');
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString('utf8'));
}
// POST /upload 仅接受光栅图并按文件头魔数核实（拒绝 SVG 等同源脚本风险）。
function rasterImageType(buffer) {
  if (buffer.length >= 8 && buffer.subarray(0, 8).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]))) return 'png';
  if (buffer.length >= 3 && buffer[0] === 0xff && buffer[1] === 0xd8 && buffer[2] === 0xff) return 'jpeg';
  if (buffer.length >= 6 && (buffer.subarray(0, 6).toString() === 'GIF87a' || buffer.subarray(0, 6).toString() === 'GIF89a')) return 'gif';
  if (buffer.length >= 12 && buffer.subarray(0, 4).toString() === 'RIFF' && buffer.subarray(8, 12).toString() === 'WEBP') return 'webp';
  if (buffer.length >= 12 && buffer.subarray(4, 8).toString() === 'ftyp' && /avif|avis/.test(buffer.subarray(8, 12).toString('latin1'))) return 'avif';
  return null;
}
async function serve(handler) {
  const server = http.createServer(async (req, res) => {
    res.setHeader('Cache-Control', 'no-store');
    res.setHeader('X-Content-Type-Options', 'nosniff');
    res.setHeader('Referrer-Policy', 'no-referrer');
    try {
      const origin = 'http://127.0.0.1:' + server.address().port;
      ensure('http://' + req.headers.host === origin);
      await handler(req, res, new URL(req.url, origin).pathname.slice(1), origin);
    } catch (error) {
      const explicitCode =
        typeof error.code === 'string' &&
        ['WORKSPACE_BUSY', 'EDIT_CONFLICT', 'UNDO_CONFLICT', 'ELEMENT_LOCKED', 'GROUP_OWNERSHIP_MISMATCH', 'REQUEST_NOT_OWNED', 'REQUEST_ALREADY_CLAIMED', 'REQUEST_CANCELLED'].includes(
          error.code,
        )
          ? error.code
          : null;
      const status = explicitCode === 'WORKSPACE_BUSY' ? 409 : 400;
      const message = explicitCode
        ? error.message
        : !error.code?.startsWith('E')
          ? error.message
          : error.code === 'EACCES' || error.code === 'EPERM'
            ? '没有权限读写文件（' + error.code + '）：请检查文件权限'
            : error.code === 'ENOENT'
              ? '找不到文件（ENOENT）：文件可能已被移动或删除'
              : error.code === 'EEXIST'
                ? '文件正在被其他操作写入（EEXIST）：请稍后重试'
                : '无法访问文件（' + error.code + '）：' + error.message;
      if (!res.headersSent)
        reply(
          res,
          explicitCode ? { code: explicitCode, error: message } : { error: message },
          'application/json',
          status,
        );
      else res.destroy();
    }
  });
  servers.push(server);
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  return 'http://127.0.0.1:' + server.address().port;
}

// 页面和工作台分开监听。页面只读静态文件，工作台只接受同源写入。
function prototype(project, studio, parent) {
  return (req, res, name) => {
    ensure(req.method === 'GET');
    res.setHeader(
      'Content-Security-Policy',
      `sandbox allow-scripts allow-same-origin allow-forms allow-downloads allow-modals; default-src 'self' data: blob:; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; object-src 'none'; frame-ancestors 'self' ` +
        studio() +
        (parent ? ' ' + parent : '') +
        "; base-uri 'self'; form-action 'self'",
    );
    if (name === '__studio.js') return reply(res, local('bridge.js'), 'text/javascript');
    if (name === 'favicon.ico') return res.writeHead(204).end();
    const version = name.match(/^__compare\/([a-f0-9-]+)\/(before|after)\/(.+)$/);
    if (version) ensure(comparison && version[1] === comparison.key, '版本预览已过期');
    const relative = decodeURIComponent(version?.[3] || name || 'index.html');
    const file = asset(project.root, relative);
    const saved = version && relative === comparison.entry.file ? comparison.entry[version[2]] : undefined;
    const type = typeOf(file);
    if (type === 'text/html') {
      ensure(fs.statSync(file).size <= 3 * 1024 * 1024);
      return reply(
        res,
        instrument(saved ?? fs.readFileSync(file, 'utf8'), studio()),
        'text/html; charset=utf-8',
      );
    }
    if (saved !== undefined) return reply(res, saved, type + '; charset=utf-8');
    res.setHeader('Content-Type', type);
    fs.createReadStream(file)
      .on('error', () => res.destroy())
      .pipe(res);
  };
}
function createEventHub(project) {
  const clients = new Set();
  const watchers = new Map();
  let debounce = null;
  let lastPayload = '';

  function send(res, event, data) {
    try {
      res.write(`event: ${event}\ndata: ${data}\n\n`);
    } catch {
      clients.delete(res);
    }
  }

  function broadcast(force = false) {
    if (!clients.size) return;
    ensureGenWatch();
    let payload;
    try {
      payload = JSON.stringify(project.activity());
    } catch {
      return;
    }
    if (!force && payload === lastPayload) return;
    lastPayload = payload;
    for (const res of [...clients]) send(res, 'activity', payload);
  }

  function schedule() {
    if (debounce || !clients.size) return;
    debounce = setTimeout(() => {
      debounce = null;
      broadcast(false);
    }, 30);
  }

  function watchDir(key, dir) {
    if (watchers.has(key) || !fs.existsSync(dir)) return;
    try {
      const watcher = fs.watch(dir, { persistent: false }, () => schedule());
      watcher.on('error', () => {
        watcher.close();
        watchers.delete(key);
      });
      watchers.set(key, watcher);
    } catch {
      /* Fallback polling handles platforms where fs.watch is unavailable. */
    }
  }

  function ensureGenWatch() {
    watchDir('root', project.root);
    if (fs.existsSync(project.generationDir)) {
      watchDir('gen', project.generationDir);
    } else {
      const parent = path.dirname(project.generationDir);
      if (fs.existsSync(parent)) watchDir('gen-parent', parent);
      else {
        const grand = path.dirname(parent);
        if (fs.existsSync(grand)) watchDir('gen-grand', grand);
      }
    }
  }

  const heartbeat = setInterval(() => {
    if (!clients.size) return;
    ensureGenWatch();
    for (const res of [...clients]) {
      try {
        res.write(': ping\n\n');
      } catch {
        clients.delete(res);
      }
    }
  }, 15000);
  heartbeat.unref?.();

  cleanups.push(() => {
    clearTimeout(debounce);
    clearInterval(heartbeat);
    for (const watcher of watchers.values()) watcher.close();
    watchers.clear();
    for (const res of clients) {
      try {
        res.end();
      } catch {
        /* ignore */
      }
    }
    clients.clear();
  });

  return {
    attach(req, res) {
      ensure(clients.size < 32, '实时连接过多');
      res.writeHead(200, {
        'Content-Type': 'text/event-stream; charset=utf-8',
        'Cache-Control': 'no-store',
        Connection: 'keep-alive',
      });
      res.write('retry: 1000\n\n');
      clients.add(res);
      ensureGenWatch();
      try {
        const payload = JSON.stringify(project.activity());
        lastPayload = payload;
        send(res, 'activity', payload);
      } catch {
        /* ignore initial error */
      }
      req.on('close', () => clients.delete(res));
    },
    notify() {
      schedule();
    },
  };
}

function workbench(project, preview, base, parent) {
  let rendering = false;
  const hub = createEventHub(project);
  return async (req, res, name, origin) => {
    res.setHeader(
      'Content-Security-Policy',
      "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-src " +
        preview +
        '; frame-ancestors ' +
        (parent || "'none'") +
        "; base-uri 'none'",
    );
    if (req.method === 'GET') {
      if (!name) name = 'index.html';
      if (files.has(name)) return reply(res, local(name), typeOf(name) + '; charset=utf-8');
      if (name === 'state') return reply(res, { ...project.snapshot(), preview });
      if (name === 'activity') return reply(res, project.activity());
      if (name === 'events') return hub.attach(req, res);
      return reply(res, { error: '不存在的资源' }, 'application/json', 404);
    }
    if (
      req.method !== 'POST' ||
      req.headers.origin !== origin ||
      req.headers['content-type'] !== 'application/json'
    ) {
      return reply(res, { error: '仅允许本地工作台提交' }, 'application/json', 403);
    }
    const input = await body(req, name === 'upload' ? 8 * 1024 * 1024 : undefined);
    if (name === 'elements') return reply(res, project.elements(input));
    if (name === 'save') {
      const safeInput = { ...input, owner: 'human' };
      delete safeInput.force_locked;
      delete safeInput._browser_unlock;
      delete safeInput._lock_budget_ms;
      if (
        ['edit', 'override'].includes(safeInput.action) &&
        safeInput.style &&
        typeof safeInput.style === 'object' &&
        !Array.isArray(safeInput.style) &&
        Object.keys(safeInput.style).length === 1 &&
        Object.hasOwn(safeInput.style, '--pm-locked')
      ) {
        safeInput._browser_unlock = true;
      }
      const saved = { ...(await project.saveAsync(safeInput)), preview };
      hub.notify();
      return reply(res, saved);
    }
    if (name === 'compare') {
      comparison = { key: randomUUID(), entry: project.compare(input) };
      return reply(res, { key: comparison.key, file: comparison.entry.file });
    }
    if (name === 'upload') {
      const filename = typeof input.name === 'string' ? input.name : '';
      const ext = (filename.toLowerCase().match(/\.(png|jpe?g|webp|gif|avif)$/) || [])[1];
      ensure(ext && !/\.svg$/i.test(filename), 'POST /upload 仅接受光栅图（png/jpg/jpeg/webp/gif/avif），禁止 SVG');
      ensure(typeof input.data === 'string' && input.data.length > 0, '缺少图片数据');
      const bytes = Buffer.from(input.data.replace(/^data:[^;]+;base64,/, ''), 'base64');
      ensure(bytes.length > 0 && bytes.length <= 4 * 1024 * 1024, '单张图片不得超过 4 MiB');
      const kind = rasterImageType(bytes);
      ensure(kind, '文件头不是受支持的光栅图（已拒绝 SVG 与伪造扩展名）');
      const normalizedExt = ext === 'jpeg' ? 'jpeg' : ext;
      const safeName = 'upload-' + Date.now().toString(36) + '-' + randomUUID().slice(0, 8) + '.' + normalizedExt;
      const assetsDir = path.join(project.root, 'assets');
      ensure(!fs.existsSync(assetsDir) || fs.lstatSync(assetsDir).isDirectory() && !fs.lstatSync(assetsDir).isSymbolicLink(), 'assets 不能是符号链接');
      fs.mkdirSync(assetsDir, { recursive: true });
      fs.writeFileSync(path.join(assetsDir, safeName), bytes, { flag: 'wx' });
      hub.notify();
      return reply(res, { path: 'assets/' + safeName, bytes: bytes.length, kind });
    }
    if (name === 'request') {
      const record = project.createRequest(input);
      hub.notify();
      return reply(res, record);
    }
    if (name === 'request-cancel' || name === 'request-release') {
      const result = project.requests({ action: name === 'request-cancel' ? 'cancel' : 'release', id: input.id });
      hub.notify();
      return reply(res, result);
    }
    ensure(name === 'export' && !rendering, '请等待当前导出完成');
    rendering = true;
    try {
      const state = project.snapshot();
      ensure(input.fingerprint === state.fingerprint, '原稿已更新，请刷新后再导出');
      const output = await render(base, preview, state, input, project.root);
      ensure(project.snapshot().fingerprint === state.fingerprint, '导出时原稿发生变化，请刷新后重试');
      reply(res, output.bytes, output.type);
    } finally {
      rendering = false;
    }
  };
}
function openBrowser(url) {
  const [cmd, ...args] =
    process.platform === 'darwin'
      ? ['open', url]
      : process.platform === 'win32'
        ? ['rundll32.exe', 'url.dll,FileProtocolHandler', url]
        : ['xdg-open', url];
  const child = spawn(cmd, args, { stdio: 'ignore' });
  child.on('error', () => console.error('请在浏览器打开 ' + url));
  child.unref();
}
async function start() {
  const { values, positionals } = parseArgs({
    options: {
      root: { type: 'string' },
      'no-open': { type: 'boolean' },
      feedback: { type: 'boolean' },
      'studio-origin': { type: 'string' },
    },
    allowPositionals: true,
  });
  ensure(positionals.length === 1, '用法 pm-studio canvas <原型目录> [--no-open | --feedback]');
  const base = fs.realpathSync(values.root || '.');
  const project = openProject(base, positionals[0]);
  if (values.feedback) return console.log(JSON.stringify(project.notes(), null, 2));
  const initial = project.snapshot();
  const parent = values['studio-origin'];
  if (parent !== undefined)
    ensure(/^http:\/\/127\.0\.0\.1:\d{1,5}$/.test(parent) && new URL(parent).origin === parent);
  const preview = await serve(prototype(project, () => studio, parent));
  const studio = await serve(workbench(project, preview, base, parent));
  const first = initial.boards[0];
  console.log(
    JSON.stringify({
      canvas: studio + '/',
      preview: preview + '/' + encodeURIComponent(first.file) + (first.state ? '?state=' + first.state : ''),
      boards: initial.boards.length,
    }),
  );
  if (!values['no-open']) openBrowser(studio + '/');
}
function stop() {
  for (const fn of cleanups) fn();
  for (const server of servers) {
    server.close();
    server.closeAllConnections();
  }
}
process.once('SIGINT', stop);
process.once('SIGTERM', stop);
start().catch((error) => {
  stop();
  console.error(error.message);
  process.exitCode = 1;
});
