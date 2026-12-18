// 只读宿主索引。每次刷新在独立线程里解析，浏览器只收到通过安装核验的目录和来源汇总。
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { pathToFileURL } from 'node:url';
import { Worker, parentPort, workerData } from 'node:worker_threads';
import { createRequire } from 'node:module';

function localFile(root, relative) {
  let file = root;
  for (const part of relative.split('/')) {
    file = path.join(file, part);
    if (fs.lstatSync(file).isSymbolicLink()) throw Error('项目安装路径无效');
  }
  const stat = fs.statSync(file);
  if (!stat.isFile() || !stat.size) throw Error('缺少安装文件');
  return { file, stat };
}
function metadata(root, relative, max) {
  const { file, stat } = localFile(root, relative);
  if (stat.size > max) throw Error('元数据过大');
  return fs.readFileSync(file, 'utf8');
}
// 同一运行文件只在初次核验和替换后计算摘要，避免每张缩略图都重新读取程序。
const hashes = new Map();
function binaryDigest({ file, stat }) {
  const identity = [stat.dev, stat.ino, stat.size, stat.mtimeMs, stat.ctimeMs].join(':');
  const prior = hashes.get(file);
  if (prior?.identity === identity) return prior.digest;
  if (stat.size > 256 * 1024 * 1024) return null;
  const hash = createHash('sha256');
  const chunk = Buffer.alloc(128 * 1024);
  const fd = fs.openSync(file, 'r');
  try {
    let n;
    while ((n = fs.readSync(fd, chunk))) hash.update(chunk.subarray(0, n));
  } finally {
    fs.closeSync(fd);
  }
  const digest = hash.digest('hex');
  hashes.set(file, { identity, digest });
  return digest;
}
export function installation(root) {
  try {
    const setup = JSON.parse(metadata(root, '.pm-studio/setup.json', 4 * 1024 * 1024));
    const binary = localFile(
      root,
      '.pm-studio/runtime/bin/' + (process.platform === 'win32' ? 'pm-studio.exe' : 'pm-studio'),
    );
    if (
      setup.schema_version !== 1 ||
      setup.root !== root ||
      setup.binary !== binary.file ||
      !/^pm-studio \d+\./.test(setup.version) ||
      setup.verification?.cli !== 'passed' ||
      setup.verification?.mcp !== 'passed' ||
      !/^[a-f0-9]{64}$/.test(setup.provenance?.binary_sha256) ||
      binaryDigest(binary) !== setup.provenance.binary_sha256
    )
      return null;
    const skill = metadata(root, '.agents/skills/pm-studio/SKILL.md', 256 * 1024);
    if (!/^---\r?\n/.test(skill) || !/^name: pm-studio\s*$/m.test(skill.split(/\r?\n---\s*\r?\n/)[0]))
      return null;
    const config = JSON.parse(metadata(root, '.pm-studio/project.json', 256 * 1024));
    if (config.schema_version === 1 && typeof config.name === 'string' && config.name.trim() && config.id)
      return config.name;
  } catch {
    /* 目录未安装、已移动或安装不完整 */
  }
  return null;
}

const home = os.homedir();
function rows(file, sql) {
  if (!fs.lstatSync(file, { throwIfNoEntry: false })?.isFile()) return [];
  // 休眠中的 WAL 数据库不能因浏览列表创建 -shm 和 -wal 文件。有活动日志时使用宿主已有的共享索引。
  const url = pathToFileURL(file);
  if (!fs.existsSync(file + '-wal')) url.searchParams.set('immutable', '1');
  else if (!fs.existsSync(file + '-shm')) throw Error('索引暂不可读');
  const { DatabaseSync } = createRequire(import.meta.url)('node:sqlite');
  const db = new DatabaseSync(url.href, { readOnly: true });
  try {
    db.exec('PRAGMA query_only = ON; PRAGMA trusted_schema = OFF');
    return db.prepare(sql + ' ORDER BY updated DESC LIMIT 4096').all();
  } finally {
    db.close();
  }
}
function files(folder) {
  if (!fs.lstatSync(folder, { throwIfNoEntry: false })?.isDirectory()) return [];
  return fs.readdirSync(folder, { withFileTypes: true });
}
// 仅解析顶层会话头，跳过 Claude 子代理目录及正文中的嵌套路径。
function claude(file) {
  const fd = fs.openSync(file, 'r');
  try {
    const buffer = Buffer.alloc(65536);
    const length = fs.readSync(fd, buffer);
    for (const line of buffer.toString('utf8', 0, length).split('\n')) {
      if (!line.includes('"cwd"')) continue;
      try {
        const entry = JSON.parse(line);
        if (!entry.isSidechain && typeof entry.cwd === 'string') return { cwd: entry.cwd };
      } catch {
        /* 部分写入或截断 */
      }
    }
  } finally {
    fs.closeSync(fd);
  }
}
function sessions(folder, nested, suffix, read) {
  const folders = nested
    ? files(folder)
        .filter((f) => f.isDirectory())
        .map((f) => path.join(folder, f.name))
    : [folder];
  const result = [];
  for (const dir of folders.slice(0, 1024)) {
    for (const f of files(dir)) {
      if (!f.isFile() || !f.name.endsWith(suffix)) continue;
      const file = path.join(dir, f.name);
      try {
        const stat = fs.statSync(file);
        if (read !== claude && stat.size > 1024 * 1024) continue;
        const entry = read(file);
        if (entry?.cwd) result.push({ cwd: entry.cwd, updated: entry.updated || Math.floor(stat.mtimeMs) });
      } catch {
        /* 单个会话无效不影响同一来源的其他项目 */
      }
      if (result.length >= 4096) return result;
    }
  }
  return result;
}
const sources = {
  Codex() {
    const dir = process.env.CODEX_HOME || path.join(home, '.codex');
    const index = files(dir)
      .filter((f) => f.isFile() && /^state_\d+\.sqlite$/.test(f.name))
      .map((f) => f.name)
      .sort((a, b) => b.localeCompare(a, 'en', { numeric: true }))[0];
    return index
      ? rows(
          path.join(dir, index),
          'SELECT cwd, updated_at * 1000 AS updated FROM threads WHERE archived = 0',
        )
      : [];
  },
  'Claude Code': () =>
    sessions(
      path.join(process.env.CLAUDE_CONFIG_DIR || path.join(home, '.claude'), 'projects'),
      true,
      '.jsonl',
      claude,
    ),
  'DeepSeek Harness': () =>
    sessions(path.join(home, '.dsh/storages/session_projcache/sessions'), false, '.json', (file) => {
      const { cwd } = JSON.parse(fs.readFileSync(file, 'utf8')).record.identity;
      return { cwd };
    }),
  ZCode: () =>
    rows(
      path.join(home, '.zcode/v2/tasks-index.sqlite'),
      "SELECT workspace_path AS cwd, updated_at AS updated FROM tasks WHERE host_id = 'local' AND archived = 0 AND deleted = 0",
    ),
  WorkBuddy: () =>
    rows(
      path.join(home, '.workbuddy/workbuddy.db'),
      'SELECT cwd, updated_at AS updated FROM sessions WHERE deleted_at IS NULL',
    ),
  AtomCode: () =>
    sessions(path.join(home, '.atomcode/sessions'), true, '.meta', (file) => {
      const { working_dir: cwd, updated_at: updated } = JSON.parse(fs.readFileSync(file, 'utf8'));
      return { cwd, updated };
    }),
};

// 从会话工作目录向上查找最近的项目，遇到独立仓库或无效安装时不跨界。
function projectRoot(cwd) {
  if (typeof cwd !== 'string' || !path.isAbsolute(cwd) || cwd.length > 4096 || /^[/\\]{2}/.test(cwd)) return;
  try {
    let root = fs.realpathSync(cwd);
    if (!fs.statSync(root).isDirectory()) return;
    while (root !== path.dirname(root) && root !== home) {
      if (fs.existsSync(path.join(root, '.pm-studio/project.json'))) return root;
      if (fs.existsSync(path.join(root, '.git'))) return;
      root = path.dirname(root);
    }
  } catch {
    /* 会话目录已移走或不可访问 */
  }
}

function collect() {
  const projects = new Map(),
    checked = new Map(),
    unavailable = [];
  function owner(cwd) {
    if (!checked.has(cwd)) checked.set(cwd, projectRoot(cwd));
    const root = checked.get(cwd);
    if (!root || projects.has(root)) return projects.get(root);
    const name = installation(root);
    if (!name) return;
    const project = { path: root, name, hosts: [], updated: 0 };
    projects.set(root, project);
    return project;
  }
  for (const [host, read] of Object.entries(sources)) {
    try {
      for (const { cwd, updated } of read()) {
        const project = owner(cwd);
        if (!project) continue;
        if (!project.hosts.includes(host)) project.hosts.push(host);
        if (Number.isSafeInteger(updated) && updated < 8640000000000000)
          project.updated = Math.max(project.updated, updated);
      }
    } catch {
      unavailable.push(host);
    }
  }
  return { projects: [...projects.values()], unavailable };
}
if (workerData === 'studio-projects') parentPort.postMessage(collect());

let pending;
export function discover() {
  if (!pending)
    pending = new Promise((resolve, reject) => {
      const worker = new Worker(new URL(import.meta.url), {
        workerData: 'studio-projects',
        execArgv: ['--disable-warning=ExperimentalWarning'],
      });
      const timer = setTimeout(() => {
        worker.terminate();
        reject(Error('会话检索超时'));
      }, 4500);
      worker.once('message', resolve);
      worker.once('error', reject);
      worker.once('exit', () => clearTimeout(timer));
    }).finally(() => {
      pending = null;
    });
  return pending;
}
