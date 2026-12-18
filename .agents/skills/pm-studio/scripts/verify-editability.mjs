// 可编辑性提示工具：在真实浏览器中打开原型，统计可见元素是否带可回写的源标记。
// 结果只作提醒，不是门禁；它只读页面与工作区文件，不写任务状态，不修改原型。
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

const here = path.dirname(fileURLToPath(import.meta.url));
const installedCanvas = path.join(here, '../canvas');
const sourceCanvas = path.join(here, '../../../../src/canvas');
const canvasDir = fs.existsSync(path.join(installedCanvas, 'project.mjs'))
  ? installedCanvas
  : sourceCanvas;
const { openProject } = await import(pathToFileURL(path.join(canvasDir, 'project.mjs')).href);
const { instrument } = await import(pathToFileURL(path.join(canvasDir, 'source.mjs')).href);

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
};

export async function auditEditability({ root, directory, playwrightModule, channel = 'chromium' }) {
  const project = openProject(root, directory);
  const state = project.snapshot();
  const rootAbs = fs.realpathSync(root);
  const base = path.join(rootAbs, directory);
  const bridge = path.join(canvasDir, 'bridge.js');
  const server = http.createServer((req, res) => {
    try {
      const pathname = decodeURIComponent(new URL(req.url, 'http://localhost').pathname.slice(1));
      if (pathname === '__studio.js') {
        res.setHeader('Content-Type', 'text/javascript; charset=utf-8');
        res.end(fs.readFileSync(bridge));
        return;
      }
      const file = path.normalize(path.join(base, pathname));
      if (!file.startsWith(base + path.sep)) {
        res.writeHead(404).end();
        return;
      }
      const content = fs.readFileSync(file);
      res.setHeader('Content-Type', TYPES[path.extname(file).toLowerCase()] || 'application/octet-stream');
      if (path.extname(file).toLowerCase() === '.html') {
        res.end(instrument(content.toString('utf8'), 'http://127.0.0.1:' + server.address().port));
      } else res.end(content);
    } catch {
      res.writeHead(404).end();
    }
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const origin = 'http://127.0.0.1:' + server.address().port;
  const require = createRequire(import.meta.url);
  const { chromium } = require(playwrightModule || process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
  const browser = await chromium.launch({ headless: true, ...(channel === 'chromium' ? {} : { channel }) });
  const boards = [];
  try {
    for (const board of state.boards) {
      const page = await browser.newPage({ viewport: { width: board.size[0], height: board.size[1] } });
      try {
        const url = origin + '/' + encodeURIComponent(board.file) + (board.state ? '?state=' + encodeURIComponent(board.state) : '');
        await page.goto(url, { waitUntil: 'load' });
        await page.waitForTimeout(150);
        const report = await page.evaluate(() => {
          const visible = [...document.querySelectorAll('body *')].filter(
            (el) => el.getClientRects().length > 0 && !['SCRIPT', 'STYLE', 'TEMPLATE', 'NOSCRIPT'].includes(el.tagName),
          );
          const anchored = visible.filter((el) => el.hasAttribute('data-pm-source')).length;
          const text = visible.filter((el) => el.childElementCount === 0 && el.textContent.trim());
          const editable = text.filter((el) => el.hasAttribute('data-pm-text')).length;
          return { visible: visible.length, anchored, unbacked: visible.length - anchored, text: text.length, editableText: editable, unbackedText: text.length - editable };
        });
        boards.push({ id: board.id, file: board.file, state: board.state || null, ...report });
      } finally {
        await page.close();
      }
    }
  } finally {
    await browser.close();
    await new Promise((resolve) => server.close(resolve));
  }
  const totals = boards.reduce(
    (sum, board) => ({ visible: sum.visible + board.visible, anchored: sum.anchored + board.anchored, unbacked: sum.unbacked + board.unbacked, text: sum.text + board.text, editableText: sum.editableText + board.editableText, unbackedText: sum.unbackedText + board.unbackedText }),
    { visible: 0, anchored: 0, unbacked: 0, text: 0, editableText: 0, unbackedText: 0 },
  );
  const findings = boards
    .filter((board) => board.unbackedText > 0)
    .map((board) => `${board.id}: ${board.unbackedText} 个可见文本没有 data-pm-text，可能不能直接改字；可考虑改为静态 HTML 或可回写的单行模板`);
  return { schema_version: 1, directory, summary: totals, boards, findings, note: '仅作可编辑性提示，不是门禁；请结合任务目标自行判断是否调整。' };
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    const { values } = parseArgs({
      options: { root: { type: 'string' }, directory: { type: 'string' }, playwright: { type: 'string' }, channel: { type: 'string', default: 'chromium' } },
    });
    if (!values.root || !values.directory) throw Error('用法: node verify-editability.mjs --root <项目根> --directory <原型目录>');
    const result = await auditEditability(values);
    console.log(JSON.stringify(result, null, 2));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 2;
  }
}
