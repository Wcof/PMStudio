// 工作台和只读设计查询共用此文件。只允许 Node 内置依赖，查询无需运行项目脚本。
import fs from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';
export const digest = (bytes) => createHash('sha256').update(bytes).digest('hex');
export function ensure(condition, message = '画布参数无效') {
  if (!condition) throw Error(message);
}

export const manifest = JSON.parse(
  process.argv[1] === 'pm-studio-snapshot'
    ? process.argv[2]
    : fs.readFileSync(new URL('./manifest.json', import.meta.url), 'utf8'),
);
ensure(manifest.version === 1, '请更新配套的画布程序');
const { types } = manifest;
export const typeOf = (file) => types[path.extname(file).slice(1).toLowerCase()];
export const limit = 3 * 1024 * 1024;
const empty = () => ({ version: 1, revision: 0, layout: {}, notes: [], history: [], cursor: 0 });
export const obj = (value) => value && typeof value === 'object' && !Array.isArray(value);
const label = (value) => typeof value === 'string' && value.trim() && value.length <= 160;
const validSize = (arr) =>
  Array.isArray(arr) && arr.length === 2 && arr.every((n) => Number.isInteger(n) && n >= 100 && n <= 8000);

export function directory(base, name, create = false) {
  ensure(name && !path.isAbsolute(name), '需要项目内原型相对目录');
  let dir = base;
  for (const part of name.split(/[\\/]/)) {
    ensure(
      part && (create || !part.startsWith('.')) && part !== '..' && part !== '.' && part !== 'node_modules',
      '需要项目内独立原型目录',
    );
    dir = path.join(dir, part);
    if (create && !fs.existsSync(dir)) fs.mkdirSync(dir, { mode: 0o700 });
    ensure(fs.lstatSync(dir).isDirectory(), '目录不能包含符号链接');
  }
  return dir;
}

export function asset(root, file) {
  ensure(typeof file === 'string' && Object.hasOwn(types, path.extname(file).slice(1).toLowerCase()));
  const parts = file.split('/');
  const name = parts.pop();
  ensure(!name.startsWith('.') && !/[\\:]/.test(file));
  const parent = parts.length ? directory(root, parts.join('/')) : root;
  const target = path.join(parent, name);
  const stat = fs.lstatSync(target);
  ensure(
    stat.isFile() && stat.nlink === 1 && fs.realpathSync(target).startsWith(root + path.sep),
    '请使用常规原型文件',
  );
  return target;
}

export function read(file, max = limit) {
  const stat = fs.lstatSync(file);
  ensure(stat.isFile() && stat.nlink === 1 && stat.size <= max, '文件非普通文件或过大');
  return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(fs.readFileSync(file));
}

// 零内部依赖的 HTML <style> 扫描与 6 类 Design Token 提取（与 source.mjs 保持完全一致，由单测锁死）。
const rawHtmlBlocks = new Set(['script', 'style', 'textarea', 'title', 'noscript', 'template', 'iframe', 'xmp']);
function scanStyleSheetsInHtml(html, onStyle) {
  const token = /<!--[\s\S]*?(?:-->|$)|<([a-z][\w:-]*)(?=[\s/>])(?:[^<>"']|"[^"]*"|'[^']*')*>/gi;
  for (let m; (m = token.exec(html)); ) {
    if (!m[1]) continue;
    const name = m[1].toLowerCase();
    if (!rawHtmlBlocks.has(name)) continue;
    const openTag = m[0];
    const end = new RegExp('</' + name + '\\s*>', 'ig');
    end.lastIndex = token.lastIndex;
    const close = end.exec(html);
    if (!close) break;
    if (name === 'style' && !/\bdata-pm-overrides\b/i.test(openTag)) {
      onStyle(html.slice(token.lastIndex, close.index), token.lastIndex);
    }
    token.lastIndex = end.lastIndex;
  }
}

function classifyDesignToken(name, raw) {
  if (!/^--[a-zA-Z0-9-]+$/.test(name) || name === '--pm-locked') return null;
  if (!raw || raw.length > 240 || /[{}<>\\]|@import|url\s*\(/i.test(raw)) return null;
  if (/^#[a-f0-9]{3}(?:[a-f0-9]{3})?$/i.test(raw)) {
    const value =
      raw.length === 4
        ? ('#' + raw.slice(1).replace(/[\da-f]/gi, (c) => c + c)).toLowerCase()
        : raw.toLowerCase();
    return { category: 'color', value };
  }
  const shadowLike =
    /^(?:none|(?:-?(?:\d{1,3}(?:\.\d+)?px|0)\s+){2,4}(?:inset\s+)?(?:#[a-f0-9]{3,8}|rgba?\([\d.,\s%/]+\))(?:\s*,\s*(?:inset\s+)?(?:-?(?:\d{1,3}(?:\.\d+)?px|0)\s+){2,4}(?:#[a-f0-9]{3,8}|rgba?\([\d.,\s%/]+\)))*)$/i;
  if (
    (/shadow|elevation/i.test(name) && shadowLike.test(raw)) ||
    (raw.toLowerCase() !== 'none' && shadowLike.test(raw))
  ) {
    return { category: 'shadow', value: raw };
  }
  if (/font/i.test(name) && !/size|weight/i.test(name)) {
    if (/^[a-zA-Z0-9\u4e00-\u9fa5\s,'"-]+$/.test(raw) && /[a-zA-Z\u4e00-\u9fa5]/.test(raw)) {
      return { category: 'font-family', value: raw };
    }
  }
  if (/^(?:0|\d+(?:\.\d+)?(?:px|rem|em))$/.test(raw)) {
    if (/font-size|text-(?:xs|sm|md|base|lg|xl|\dxl)|^--fs-/i.test(name)) {
      return { category: 'font-size', value: raw };
    }
    if (/radius|rounded|corner/i.test(name)) {
      return { category: 'radius', value: raw };
    }
    if (/space|spacing|gap|pad|padding|margin|gutter|unit|control|size/i.test(name)) {
      return { category: 'spacing', value: raw };
    }
  }
  if (/radius|rounded|corner/i.test(name) && /^(?:0|\d+(?:\.\d+)?(?:px|rem|%))$/.test(raw)) {
    return { category: 'radius', value: raw };
  }
  return null;
}

export function extractTokens(css, html = false) {
  const out = [];
  if (html) {
    scanStyleSheetsInHtml(css, (sheet, start) => {
      for (const token of extractTokens(sheet, false)) {
        out.push({ ...token, offset: start + token.offset });
      }
    });
    return out;
  }
  const noComments = css.replace(/\/\*[\s\S]*?(?:\*\/|$)/g, (m) => ' '.repeat(m.length));
  const structureMask = noComments.replace(/"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'/g, (m) => ' '.repeat(m.length));
  for (const group of structureMask.matchAll(/:root\s*\{([^{}]*)\}/g)) {
    const bodyStart = group.index + group[0].indexOf('{') + 1;
    const bodyEnd = group.index + group[0].lastIndexOf('}');
    let cursor = bodyStart;
    while (cursor < bodyEnd) {
      let end = cursor;
      let quote = null;
      let paren = 0;
      while (end < bodyEnd) {
        const ch = noComments[end];
        if (quote) {
          if (ch === '\\') end++;
          else if (ch === quote) quote = null;
        } else if (ch === '"' || ch === "'") {
          quote = ch;
        } else if (ch === '(') {
          paren++;
        } else if (ch === ')') {
          paren = Math.max(0, paren - 1);
        } else if (ch === ';' && paren === 0) {
          break;
        }
        end++;
      }
      const segment = noComments.slice(cursor, end);
      const colon = segment.indexOf(':');
      if (colon > 0) {
        const rawName = segment.slice(0, colon).trim();
        const afterColon = segment.slice(colon + 1);
        const leadingWs = afterColon.length - afterColon.trimStart().length;
        const rawVal = afterColon.trim();
        if (rawVal) {
          const classified = classifyDesignToken(rawName, rawVal);
          if (classified) {
            const valOffset = cursor + colon + 1 + leadingWs;
            out.push({
              name: rawName,
              category: classified.category,
              value: classified.value,
              raw: css.slice(valOffset, valOffset + rawVal.length),
              length: rawVal.length,
              offset: valOffset,
            });
          }
        }
      }
      cursor = end + 1;
    }
  }
  return out;
}

export function colors(css, html = false) {
  return extractTokens(css, html).filter((t) => t.category === 'color');
}

// 静态扫描 HTML 内的合法 data-pm-goto 目标（供 WP2.2 元素级流转连线与 designSnapshot 使用，零外部依赖）。
export function validGotoTarget(raw) {
  if (typeof raw !== 'string') return null;
  const val = raw.trim();
  if (!val || val.length > 200) return null;
  if (val === '#back') return { kind: 'back', target: '#back' };
  const m = val.match(/^([a-zA-Z0-9][a-zA-Z0-9._-]{0,80}\.html?)(?:\?state=([\w-]{1,64}))?$/i);
  if (!m) return null;
  return {
    kind: 'board',
    file: m[1],
    state: m[2] || null,
    target: m[2] ? `${m[1]}?state=${m[2]}` : m[1],
  };
}

function scanElementLinksInHtml(html, fromBoards, boards) {
  const out = [];
  const token = /<!--[\s\S]*?(?:-->|$)|<([a-z][\w:-]*)(?=[\s/>])((?:[^<>"']|"[^"]*"|'[^']*')*)>/gi;
  let idx = 0;
  for (let m; (m = token.exec(html)); ) {
    if (!m[1]) continue;
    const tag = m[1].toLowerCase();
    if (rawHtmlBlocks.has(tag)) {
      const end = new RegExp('</' + tag + '\\s*>', 'ig');
      end.lastIndex = token.lastIndex;
      const close = end.exec(html);
      if (!close) break;
      token.lastIndex = end.lastIndex;
      continue;
    }
    const rest = m[2] || '';
    const gotoMatch = rest.match(/\sdata-pm-goto\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i);
    if (!gotoMatch) continue;
    const rawGoto = gotoMatch[1] ?? gotoMatch[2] ?? gotoMatch[3] ?? '';
    const parsed = validGotoTarget(rawGoto);
    if (!parsed || parsed.kind !== 'board') continue;
    const targetBoard =
      boards.find((b) => b.id === parsed.target) ||
      (!parsed.state ? boards.find((b) => b.file === parsed.file) : null);
    if (!targetBoard) continue;
    const idMatch = rest.match(/\sid\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i);
    const elId = idMatch ? (idMatch[1] ?? idMatch[2] ?? idMatch[3] ?? '').trim() : '';
    const selector =
      elId && /^[a-zA-Z][\w-]*$/.test(elId)
        ? '#' + elId
        : `[data-pm-goto="${rawGoto.replace(/["\\]/g, '')}"]`;
    for (const fromBoard of fromBoards) {
      if (fromBoard.id === targetBoard.id) continue;
      out.push({
        from: fromBoard.id,
        to: targetBoard.id,
        selector,
        offset: m.index,
        key: `${fromBoard.id}->${targetBoard.id}@${idx++}`,
      });
    }
  }
  return out;
}

export const AGENT_PALETTE = [
  '#2F6BFF',
  '#7C5CFF',
  '#0D9488',
  '#E11D74',
  '#0284C7',
  '#16A34A',
  '#9333EA',
  '#D97706',
];
const validColor = (value) => typeof value === 'string' && /^#[a-f0-9]{6}$/i.test(value);
const validAction = new Set([
  'navigate',
  'inspect',
  'create',
  'edit_text',
  'edit_style',
  'layout',
  'delete',
  'update',
]);

export function actorColor(id) {
  let hash = 0;
  const text = String(id || 'agent');
  for (let i = 0; i < text.length; i++) hash = ((hash << 5) - hash + text.charCodeAt(i)) | 0;
  return AGENT_PALETTE[Math.abs(hash) % AGENT_PALETTE.length];
}

// 活动标记是可丢弃的短期投影；损坏标记不影响原稿和设计工作区。
export function readGeneration(base, relative) {
  const { base: home, location } = catalog(base, relative);
  const folder = path.join(home, location, 'generation');
  let parent = home;
  for (const part of path.relative(home, folder).split(path.sep)) {
    parent = path.join(parent, part);
    if (!fs.existsSync(parent)) return [];
    ensure(fs.lstatSync(parent).isDirectory(), '绘制状态目录不能包含符号链接');
  }
  const output = [];
  for (const name of fs.readdirSync(folder).filter((item) => /^[a-f0-9]{64}\.json$/.test(item)).sort()) {
    try {
      const value = JSON.parse(read(path.join(folder, name), 256 * 1024));
      ensure(
        obj(value) &&
          value.schema_version === 1 &&
          ['begin', 'update', 'end', 'cancel'].includes(value.phase) &&
          Number.isSafeInteger(value.at) &&
          typeof value.label === 'string' &&
          [...value.label].length <= 120 &&
          Array.isArray(value.files) &&
          value.files.length <= 64 &&
          value.files.every((item) => typeof item === 'string' && item.length <= 2048) &&
          Array.isArray(value.targets) &&
          value.targets.length <= 64 &&
          value.targets.every((item) => obj(item) && value.files.includes(item.file)),
      );
      const id = name.slice(0, -5);
      const ttl =
        Number.isSafeInteger(value.ttl_ms) && value.ttl_ms >= 1000 && value.ttl_ms <= 60_000
          ? value.ttl_ms
          : ['end', 'cancel'].includes(value.phase)
            ? 4000
            : 60_000;
      const age = Date.now() - value.at;
      if (age < -5000 || age > ttl) continue;
      const rawActor = obj(value.actor) ? value.actor : {};
      const actorId =
        typeof rawActor.id === 'string' && rawActor.id.trim() ? rawActor.id.trim().slice(0, 64) : id.slice(0, 8);
      const actorName =
        typeof rawActor.name === 'string' && rawActor.name.trim()
          ? rawActor.name.trim().slice(0, 40)
          : typeof value.run_id === 'string' && value.run_id.trim()
            ? value.run_id.trim().slice(0, 40)
            : 'Agent';
      const color = validColor(rawActor.color) ? rawActor.color : actorColor(actorId);
      const action = validAction.has(value.action) ? value.action : 'update';
      let board = null;
      if (obj(value.board)) {
        const bTitle =
          typeof value.board.title === 'string' && value.board.title.trim()
            ? value.board.title.trim().slice(0, 120)
            : null;
        const bSize = validSize(value.board.size) ? value.board.size : null;
        if (bTitle || bSize) board = { ...(bTitle ? { title: bTitle } : {}), ...(bSize ? { size: bSize } : {}) };
      }
      let bounds = null;
      if (
        obj(value.bounds) &&
        ['x', 'y', 'width', 'height'].every((k) => Number.isFinite(value.bounds[k])) &&
        value.bounds.width >= 1 &&
        value.bounds.height >= 1 &&
        value.bounds.width <= 16000 &&
        value.bounds.height <= 16000
      ) {
        bounds = {
          x: Math.round(value.bounds.x),
          y: Math.round(value.bounds.y),
          width: Math.round(value.bounds.width),
          height: Math.round(value.bounds.height),
        };
      }
      output.push({
        ...value,
        id,
        actor: { id: actorId, name: actorName, color },
        action,
        ...(board ? { board } : {}),
        ...(bounds ? { bounds } : {}),
        committed: value.committed === true,
        ttl_ms: ttl,
      });
    } catch {
      /* Ignore a malformed or expired local activity marker. */
    }
  }
  return output.sort((a, b) => b.at - a.at).slice(0, 8);
}

// 快照是总览、并发检查和 ZIP 的唯一文件集合。隐藏目录与依赖不进入交付。
function inventory(root) {
  const hashes = {};
  const content = new Map();
  let bytes = 0,
    count = 0;
  function collect(folder, depth) {
    ensure(depth <= 64, '原型目录过深');
    for (const name of fs.readdirSync(path.join(root, folder)).sort()) {
      if (name.startsWith('.') || name === 'node_modules') continue;
      const file = folder + name;
      ensure(++count <= 2000 && file.length <= 2048, '原型目录过大，请分模块打开');
      ensure(!/[\\:\x00-\x1f]/.test(name), '原型包含特殊路径');
      const stat = fs.lstatSync(path.join(root, file));
      ensure(!stat.isSymbolicLink(), '原型不能包含符号链接');
      if (stat.isDirectory()) {
        collect(file + '/', depth + 1);
        continue;
      }
      if (!Object.hasOwn(types, path.extname(file).slice(1).toLowerCase())) continue;
      bytes += stat.size;
      ensure(bytes <= 64 * 1024 * 1024, '原型资源超过 64 MiB，请分模块打开');
      const target = asset(root, file);
      if (file === 'canvas.json' || /\.css$/i.test(file) || (!folder && /\.html?$/i.test(file))) {
        const text = read(target);
        content.set(file, text);
        hashes[file] = digest(text);
      } else hashes[file] = digest(fs.readFileSync(target));
    }
  }
  collect('', 0);
  return { hashes, content };
}

export function discover(root, tokenExtractor = extractTokens) {
  const { hashes, content } = inventory(root);
  const names = Object.keys(hashes);
  const config = content.has('canvas.json') ? JSON.parse(content.get('canvas.json')) : { version: 1 };
  ensure(
    config?.version === 1 &&
      (config.title === undefined || label(config.title)) &&
      Array.isArray(config.pages ?? []) &&
      (config.pages ?? []).every(obj) &&
      Array.isArray(config.links ?? []),
    'canvas.json 版本或清单不正确',
  );
  const files = names.filter((n) => !n.includes('/') && /\.html?$/i.test(n));
  const pages = [...(config.pages ?? [])];
  for (const file of files) if (!pages.some((p) => p.file === file)) pages.push({ file });
  ensure(pages.length > 0, '目录顶层没有 HTML 页面');
  const boards = [],
    tokens = [],
    seen = new Set();
  for (const page of pages) {
    const { file, size = [1920, 1080], states = {}, group = '画板' } = page;
    ensure(
      files.includes(file) &&
        !seen.has(file) &&
        validSize(size) &&
        obj(states) &&
        label(group) &&
        !/[?#]/.test(file),
      '请检查页面、状态和画板尺寸',
    );
    seen.add(file);
    const html = content.get(file);
    for (const token of tokenExtractor(html, true)) tokens.push({ ...token, file });
    const title = page.title ?? html.match(/<title>([^<]*)<\/title>/i)?.[1] ?? file;
    ensure(label(title));
    if (!Object.keys(states).length) boards.push({ id: file, file, title, size, group });
    for (const [key, text] of Object.entries(states)) {
      ensure(/^[\w-]{1,64}$/.test(key) && label(text), '无效的状态名');
      boards.push({ id: file + '?state=' + key, file, title: text, size, state: key, group });
    }
  }
  ensure(boards.length <= 500, '请按模块拆分超过 500 块画板的原型');
  for (const [file, text] of content) {
    if (/\.css$/i.test(file)) tokens.push(...tokenExtractor(text, false).map((c) => ({ ...c, file })));
  }
  const links = config.links ?? [];
  ensure(
    links.every(
      (pair) =>
        Array.isArray(pair) && pair.length === 2 && pair.every((id) => boards.some((b) => b.id === id)),
    ),
    '流程连线引用了不存在的画板',
  );
  const element_links = [];
  for (const file of files) {
    const html = content.get(file);
    const fromBoards = boards.filter((b) => b.file === file);
    element_links.push(...scanElementLinksInHtml(html, fromBoards, boards));
  }
  return {
    boards,
    links,
    element_links,
    tokens,
    hashes,
    title: config.title || path.basename(root),
    fingerprint: digest(JSON.stringify(hashes)),
  };
}

export const point = (n) => Number.isFinite(n) && Math.abs(n) <= 1000000;
export const validPoints = (points) =>
  Array.isArray(points) &&
  points.length <= 1000 &&
  points.every((p) => Array.isArray(p) && p.length === 2 && p.every((n) => n >= 0 && n <= 1 && point(n)));

export function validateState(data) {
  ensure(data?.version === 1, '画布版本不兼容，请使用配套版本打开，已保留原文件');
  const { revision, cursor, history, layout, notes } = data;
  ensure(
    Number.isSafeInteger(revision) &&
      revision >= 0 &&
      Number.isSafeInteger(cursor) &&
      cursor >= 0 &&
      Array.isArray(history) &&
      cursor <= history.length &&
      history.length <= 80 &&
      history.every(
        (h) =>
          obj(h) &&
          typeof h.file === 'string' &&
          /\.(html?|css)$/i.test(h.file) &&
          label(h.at) &&
          !(h.before === null && h.after === null) &&
          [h.before, h.after].every(
            (v) => v === null || (typeof v === 'string' && Buffer.byteLength(v) <= limit),
          ) &&
          (h.owner === undefined || h.owner === 'human' || h.owner === 'ai') &&
          (h.undone === undefined || typeof h.undone === 'boolean') &&
          (h.group_id === undefined || h.group_id === null || label(h.group_id)) &&
          (h.actor_id === undefined || h.actor_id === null || label(h.actor_id)),
      ) &&
      obj(layout) &&
      Object.values(layout).every((pos) => obj(pos) && point(pos.x) && point(pos.y)) &&
      Array.isArray(notes) &&
      notes.length <= 500 &&
      notes.every(
        (n) =>
          obj(n) &&
          label(n.key) &&
          typeof n.id === 'string' &&
          n.id.length &&
          label(n.at) &&
          typeof n.resolved === 'boolean' &&
          typeof n.message === 'string' &&
          n.message.trim() &&
          n.message.length <= 2000 &&
          validPoints(n.points) &&
          (n.selector === undefined || n.selector === null || (typeof n.selector === 'string' && n.selector.length <= 512)),
      ),
    '画布工作区数据异常，请检查 workspace.json 或从备份恢复，已保留原文件',
  );
  return data;
}

export function catalog(project, relative) {
  const base = fs.realpathSync(project),
    root = directory(base, relative);
  const location = '.pm-studio/canvas/' + digest(path.relative(base, root)).slice(0, 20);
  const filename = path.join(base, location, 'workspace.json');
  function load() {
    if (!fs.existsSync(filename)) return empty();
    let parent = base;
    for (const part of location.split('/')) {
      parent = path.join(parent, part);
      ensure(fs.lstatSync(parent).isDirectory(), '画布工作区不能使用符号链接');
    }
    let data;
    try {
      data = JSON.parse(read(filename, 40 * 1024 * 1024));
    } catch {
      throw Error('无法读取画布工作区，请检查 workspace.json，已保留原文件');
    }
    return validateState(data);
  }
  return { base, root, location, filename, load };
}

// 仅交接未处理的反馈文本。历史原稿、标注轨迹和页面正文留在工作台。
export function designSnapshot(project, relative) {
  const { root, load } = catalog(project, relative);
  const { title, boards, links, fingerprint, hashes } = discover(root);
  const { revision, notes } = load();
  const open = notes.filter((n) => !n.resolved);
  return {
    schema_version: 1,
    directory: relative,
    title,
    boards,
    links,
    fingerprint,
    files: Object.keys(hashes),
    revision,
    pending_count: open.length,
    feedback: open
      .slice(-20)
      .map(({ key, id, message, at }) => ({
        key,
        id,
        message,
        at,
        attached: boards.some((b) => b.id === id),
      })),
  };
}
