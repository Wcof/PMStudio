import path from 'node:path';
import { createRequire } from 'node:module';
import { ensure } from './catalog.mjs';
import { presentation, prototypeArchive } from './package.mjs';

// 复用项目已有浏览器执行环境。独立启动页面，避免把编辑器控件导出到成品。
export async function render(base, preview, state, { id, size, format }, root, maxEdge = Infinity) {
  const board = state.boards.find((row) => row.id === id);
  ensure(board && ['png', 'pdf', 'pptx', 'zip'].includes(format));
  if (format === 'zip') return prototypeArchive(root, state);
  let chromium;
  try {
    ({ chromium } = createRequire(path.join(base, 'package.json'))(
      process.env.PM_STUDIO_PLAYWRIGHT || 'playwright',
    ));
  } catch {
    throw Error('生成封面或导出图片需要 Playwright，可用 PM_STUDIO_PLAYWRIGHT 指定模块路径');
  }
  const channel = process.env.PM_STUDIO_BROWSER || 'chromium';
  const browser = await chromium.launch({ headless: true, ...(channel === 'chromium' ? {} : { channel }) });
  async function capture(board, [width, height] = board.size) {
    ensure(
      [width, height].every((n) => Number.isInteger(n) && n >= 100 && n <= 8000) &&
        width * height <= 20000000,
      '导出画板不能超过 2000 万像素',
    );
    // 封面保留画板原始布局，只缩小输出图片。
    const deviceScaleFactor = Math.min(1, maxEdge / Math.max(width, height));
    const page = await browser.newPage({
      viewport: { width, height },
      deviceScaleFactor,
      serviceWorkers: 'block',
    });
    try {
      page.setDefaultTimeout(12000);
      await page.route('**/*', (r) =>
        new URL(r.request().url()).origin === preview ? r.continue() : r.abort(),
      );
      const url = new URL('/' + encodeURIComponent(board.file), preview);
      if (board.state) url.searchParams.set('state', board.state);
      const res = await page.goto(url.href);
      ensure(res.ok(), '页面载入失败');
      await page.emulateMedia({ media: 'screen' });
      await page.evaluate(() => document.fonts.ready.then(() => true));
      if (format === 'pdf')
        return await page.pdf({ width: width + 'px', height: height + 'px', printBackground: true });
      return await page.screenshot({ animations: 'disabled' });
    } finally {
      await page.close();
    }
  }
  try {
    if (format === 'pptx') return await presentation(state.boards, capture);
    return { type: format === 'pdf' ? 'application/pdf' : 'image/png', bytes: await capture(board, size) };
  } finally {
    await browser.close();
  }
}
