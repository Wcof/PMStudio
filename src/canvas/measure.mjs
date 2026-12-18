// design_measure：用本机 Playwright 在真实 Chrome 中做一次有界的空间测量。
// 只读；不修改原型文件。所有外部网络请求都会被 page.route 阻断。
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.htm': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.gif': 'image/gif',
  '.webp': 'image/webp',
  '.avif': 'image/avif',
  '.svg': 'image/svg+xml',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.ttf': 'font/ttf',
  '.mp4': 'video/mp4',
  '.webm': 'video/webm',
};

function makeError(code, message) {
  const error = new Error(message);
  error.code = code;
  return error;
}

export async function measure(payload, { timeoutMs = 15000 } = {}) {
  const { root, directory, file, state = null, viewport = null, selectors = null, screenshotPath = null } = payload;
  const base = path.join(root, directory);
  const textOf = (x) => (x || '').replace(/\s+/g, ' ').trim().slice(0, 120);

  let server = null;
  let browser = null;
  let page = null;
  const hard = new Promise((_, reject) => {
    const timer = setTimeout(() => reject(makeError('MEASURE_TIMEOUT', `design_measure 超过 ${timeoutMs}ms 未完成`)), timeoutMs);
    timer.unref?.();
  });

  const work = (async () => {
    server = http.createServer((req, res) => {
      try {
        const pathname = decodeURIComponent(new URL(req.url, 'http://127.0.0.1').pathname.slice(1));
        const target = path.normalize(path.join(base, pathname));
        if (target !== base && !target.startsWith(base + path.sep)) {
          res.writeHead(404).end();
          return;
        }
        const data = fs.readFileSync(target);
        res.setHeader('Content-Type', TYPES[path.extname(target).toLowerCase()] || 'application/octet-stream');
        res.setHeader('Cache-Control', 'no-store');
        res.end(data);
      } catch {
        res.writeHead(404).end();
      }
    });
    await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
    const origin = 'http://127.0.0.1:' + server.address().port;

    let pw;
    try {
      pw = createRequire(path.join(root, 'package.json'))(process.env.PM_STUDIO_PLAYWRIGHT || 'playwright');
    } catch (error) {
      throw makeError(
        'MEASURE_UNAVAILABLE',
        '本机未安装 Playwright，无法使用 design_measure；请安装 Playwright 或设置 PM_STUDIO_PLAYWRIGHT 为模块绝对路径（' + error.message + '）',
      );
    }
    const channel = process.env.PM_STUDIO_BROWSER || 'chromium';
    browser = await pw.chromium.launch({ headless: true, ...(channel === 'chromium' ? {} : { channel }) });
    page = await browser.newPage({ viewport: { width: viewport?.[0] || 1920, height: viewport?.[1] || 1080 } });
    page.setDefaultTimeout(Math.max(1000, timeoutMs - 2000));
    await page.route('**/*', (route) => {
      try {
        const url = new URL(route.request().url());
        if (url.origin === origin || url.protocol === 'data:' || url.protocol === 'blob:') return route.continue();
        return route.abort();
      } catch {
        return route.abort();
      }
    });

    const url = origin + '/' + encodeURIComponent(file) + (state ? '?state=' + encodeURIComponent(state) : '');
    await page.goto(url, { waitUntil: 'load' });

    const raw = await page.evaluate((selectorList) => {
      const round = (n) => Math.round(n * 10) / 10;
      const selectorOf = (node) => {
        if (!(node instanceof Element) || !node.closest('body') || ['html', 'body'].includes(node.localName)) return null;
        const parts = [];
        for (let item = node; item && item !== document.body; item = item.parentElement) {
          if (item.id && /^[a-zA-Z][\w-]*$/.test(item.id) && document.querySelectorAll('#' + CSS.escape(item.id)).length === 1) {
            parts.unshift('#' + item.id);
            return parts.join(' > ');
          }
          const parent = item.parentElement;
          if (!parent) return null;
          const same = [...parent.children].filter((child) => child.localName === item.localName);
          parts.unshift(item.localName + ':nth-of-type(' + (same.indexOf(item) + 1) + ')');
        }
        return ['body', ...parts].join(' > ');
      };
      const nameOf = (node) => {
        const v = node.getAttribute('aria-label') || node.getAttribute('alt') || node.getAttribute('placeholder') || node.getAttribute('title');
        if (v && v.trim()) return v.trim().slice(0, 80);
        const t = (node.innerText || node.textContent || '').replace(/\s+/g, ' ').trim();
        return t ? t.slice(0, 80) : '';
      };
      const styleOf = (node) => {
        const s = getComputedStyle(node);
        return {
          display: s.display,
          position: s.position,
          visibility: s.visibility,
          opacity: s.opacity,
          color: s.color,
          backgroundColor: s.backgroundColor,
          fontSize: s.fontSize,
          fontWeight: s.fontWeight,
          borderRadius: s.borderRadius,
          padding: s.padding,
          border: s.border,
          boxShadow: s.boxShadow,
          gap: s.gap,
          overflow: s.overflow,
          textAlign: s.textAlign,
        };
      };
      const all = [...document.querySelectorAll('body *')].filter(
        (el) => !['SCRIPT', 'STYLE', 'TEMPLATE', 'NOSCRIPT', 'LINK', 'META'].includes(el.tagName),
      );
      const pool = selectorList && selectorList.length
        ? selectorList.flatMap((sel) => [...document.querySelectorAll(sel)])
        : all;
      const seen = new Set();
      const elements = [];
      for (const el of pool) {
        if (seen.has(el) || elements.length >= 400) break;
        seen.add(el);
        const r = el.getBoundingClientRect();
        const s = getComputedStyle(el);
        const style = styleOf(el);
        const visible = s.display !== 'none' && s.visibility !== 'hidden' && Number(s.opacity) > 0 && (r.width > 0 || r.height > 0);
        const clippedByAncestor = (() => {
          let p = el.parentElement;
          while (p && p !== document.body) {
            const ps = getComputedStyle(p);
            if (['hidden', 'clip', 'auto', 'scroll'].includes(ps.overflowX) || ['hidden', 'clip', 'auto', 'scroll'].includes(ps.overflowY)) {
              const pr = p.getBoundingClientRect();
              if (r.left < pr.left - 1 || r.right > pr.right + 1 || r.top < pr.top - 1 || r.bottom > pr.bottom + 1) return true;
            }
            p = p.parentElement;
          }
          return false;
        })();
        elements.push({
          selector: selectorOf(el),
          tag: el.localName,
          name: nameOf(el),
          text: (el.innerText || el.textContent || '').replace(/\s+/g, ' ').trim().slice(0, 200),
          rect: { x: round(r.x), y: round(r.y), width: round(r.width), height: round(r.height) },
          computed: style,
          visible,
          clipped: clippedByAncestor || r.left < -1 || r.top < -1 || r.right > innerWidth + 1 || r.bottom > innerHeight + 1,
        });
      }

      const issues = [];
      const docEl = document.documentElement;
      const scrollWidth = Math.max(docEl.scrollWidth, document.body?.scrollWidth || 0);
      const scrollHeight = Math.max(docEl.scrollHeight, document.body?.scrollHeight || 0);
      const horizontalOverflow = scrollWidth > innerWidth + 1;
      if (horizontalOverflow) {
        issues.push({ code: 'HORIZONTAL_OVERFLOW', message: `页面横向溢出：scrollWidth ${scrollWidth} > viewport ${innerWidth}` });
      }
      const visibleEls = all.filter((el) => {
        const s = getComputedStyle(el);
        const r = el.getBoundingClientRect();
        return s.display !== 'none' && s.visibility !== 'hidden' && Number(s.opacity) > 0 && r.width > 1 && r.height > 1;
      });
      for (const el of visibleEls) {
        const s = getComputedStyle(el);
        const r = el.getBoundingClientRect();
        if (r.left < -1 || r.top < -1 || r.right > innerWidth + 1 || r.bottom > innerHeight + 1) {
          if (!['HTML', 'BODY'].includes(el.tagName))
            issues.push({ code: 'OUT_OF_BOUNDS', selector: selectorOf(el), message: `${nameOf(el) || el.localName} 越出视口` });
        }
        if (
          el.scrollWidth > el.clientWidth + 2 &&
          ['hidden', 'clip'].includes(s.overflowX) &&
          s.textOverflow !== 'ellipsis'
        ) {
          issues.push({ code: 'CLIPPED', selector: selectorOf(el), message: `${nameOf(el) || el.localName} 可能被裁切` });
        }
        if (el.matches('button,a,input,select,textarea') && !nameOf(el) && !el.labels?.length && !el.getAttribute('aria-label') && !el.getAttribute('aria-labelledby') && !el.title) {
          issues.push({ code: 'UNNAMED_CONTROL', selector: selectorOf(el), message: '控件缺少可访问名称' });
        }
        if (el.childElementCount === 0 && el.textContent.trim() && parseFloat(s.fontSize) < 11) {
          issues.push({ code: 'SMALL_FONT', selector: selectorOf(el), message: `${nameOf(el) || el.localName} 字号 ${s.fontSize} < 11px` });
        }
      }
      for (const parent of [document.body, ...document.querySelectorAll('body *')]) {
        if (!parent || !parent.children) continue;
        const kids = [...parent.children].filter((el) => {
          if (el.closest('svg')) return false;
          const s = getComputedStyle(el);
          const r = el.getBoundingClientRect();
          return s.display !== 'none' && s.visibility !== 'hidden' && r.width > 1 && r.height > 1;
        });
        for (let i = 0; i < kids.length && i < 120; i++)
          for (let j = i + 1; j < kids.length && j < 120; j++) {
            const a = kids[i].getBoundingClientRect(), b = kids[j].getBoundingClientRect();
            const ix = Math.min(a.right, b.right) - Math.max(a.left, b.left);
            const iy = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
            if (ix > 4 && iy > 4 && ix * iy > 16) {
              issues.push({ code: 'SIBLING_OVERLAP', selector: selectorOf(kids[i]), message: `${nameOf(kids[i]) || kids[i].localName} 与 ${nameOf(kids[j]) || kids[j].localName} 重叠` });
            }
          }
      }
      return {
        viewport: { width: innerWidth, height: innerHeight },
        scroll_size: { width: scrollWidth, height: scrollHeight },
        horizontal_overflow: horizontalOverflow,
        elements,
        issues: issues.slice(0, 200),
        title: document.title,
      };
    }, selectors || null);

    let screenshot = null;
    if (screenshotPath) {
      fs.mkdirSync(path.dirname(screenshotPath), { recursive: true });
      await page.screenshot({ path: screenshotPath, fullPage: false });
      screenshot = { path: screenshotPath, bytes: fs.statSync(screenshotPath).size };
    }
    return { ...raw, ...(screenshot ? { screenshot } : {}) };
  })();

  try {
    return await Promise.race([work, hard]);
  } finally {
    try { await page?.close(); } catch {}
    try { await browser?.close(); } catch {}
    try { server?.close(); } catch {}
  }
}
