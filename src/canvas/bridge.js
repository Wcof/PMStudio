// 仅传递选中元素的可编辑字段和版面测量，由外层工作台确认后才允许写入。
(() => {
  const { origin, hash: initialHash } = document.currentScript.dataset;
  let hash = initialHash;
  if (parent === window) {
    // 独立访问本地预览端口（非 iframe）：不启用编辑协议，但声明式交互必须开箱生效。
    document.addEventListener(
      'click',
      (e) => {
        const t = e.target instanceof Element ? e.target.closest('[data-pm-goto],[data-pm-toggle],[data-pm-tab],[data-pm-toast]') : null;
        if (!t) return;
        const g = t.getAttribute('data-pm-goto');
        if (g !== null) {
          if (g === '#back') { history.back(); return; }
          if (/^[a-zA-Z0-9][a-zA-Z0-9._-]{0,80}\.(?:html|htm)(?:\?state=[\w-]{1,64})?$/i.test(g)) { e.preventDefault(); location.href = new URL(g, location.href).href; }
          return;
        }
        const w = t.getAttribute('data-pm-toggle');
        if (w !== null) { e.preventDefault(); let n = null; try { n = document.querySelector(w); } catch {} if (n) { n.hidden = !n.hidden; t.setAttribute('aria-expanded', String(!n.hidden)); } return; }
        const b = t.getAttribute('data-pm-tab');
        if (b !== null) { e.preventDefault(); const h = t.closest('[data-pm-tab-group]'); const ts = h ? h.querySelectorAll('[data-pm-tab]') : document.querySelectorAll('[data-pm-tab]'); for (const n of ts) n.setAttribute('aria-selected', String(n.getAttribute('data-pm-tab') === b)); const ps = document.querySelectorAll('[data-pm-tab-panel]'); for (const n of ps) if (!h || h.contains(n) || !n.getAttribute('data-pm-tab-group')) n.hidden = n.getAttribute('data-pm-tab-panel') !== b; return; }
        const m = t.getAttribute('data-pm-toast');
        if (m !== null) { e.preventDefault(); let x = document.querySelector('[data-pm-toast-live]'); if (!x) { x = document.createElement('div'); x.setAttribute('data-pm-toast-live', ''); x.style.cssText = 'position:fixed;left:50%;bottom:24px;transform:translateX(-50%);background:#111827;color:#fff;padding:8px 14px;border-radius:8px;font:14px system-ui;z-index:2147483647'; document.documentElement.append(x); } x.textContent = m; clearTimeout(x._t); x._t = setTimeout(() => { x.textContent = ''; }, 2200); }
      },
      true,
    );
    return;
  }
  const send = (data) =>
    parent.postMessage(
      {
        ...data,
        hash,
        file: decodeURIComponent(location.pathname.slice(1)),
        state: new URLSearchParams(location.search).get('state') || null,
      },
      origin,
    );
  const RUNTIME_ATTR_RE = /\s+(?:data-pm-source|data-pm-text|data-pm-template|data-pm-hover|data-pm-multi|data-pm-generation(?:-target)?|data-pm-diff-flash)(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+))?/gi;
  const cleanHtml = (html) => String(html).replace(RUNTIME_ATTR_RE, '');
  const truncateBytes = (text, max = 4096) => {
    const enc = new TextEncoder();
    if (enc.encode(text).length <= max) return text;
    let lo = 0, hi = text.length;
    while (lo < hi) {
      const mid = Math.ceil((lo + hi) / 2);
      if (enc.encode(text.slice(0, mid)).length <= max) lo = mid;
      else hi = mid - 1;
    }
    return text.slice(0, lo);
  };
  const cleanOuter = (node) => truncateBytes(cleanHtml(node.outerHTML), 4096);
  const pathOf = (node) => {
    const path = [];
    for (let item = node; item && item.parentElement; item = item.parentElement)
      path.unshift(Array.prototype.indexOf.call(item.parentElement.children, item));
    return path;
  };
  const selectorOf = (node) => {
    if (!(node instanceof Element) || !node.closest('body') || ['html', 'body'].includes(node.localName))
      return null;
    const parts = [];
    for (let item = node; item && item !== document.body; item = item.parentElement) {
      const parent = item.parentElement;
      if (!parent) return null;
      const same = [...parent.children].filter((child) => child.localName === item.localName);
      parts.unshift(item.localName + ':nth-of-type(' + (same.indexOf(item) + 1) + ')');
    }
    return ['body', ...parts].join(' > ');
  };
  const stableSelectorOf = (node) => {
    if (!(node instanceof Element) || !node.closest('body') || ['html', 'body'].includes(node.localName))
      return null;
    const parts = [];
    for (let item = node; item && item !== document.body; item = item.parentElement) {
      if (
        item.id &&
        /^[a-zA-Z][\w-]*$/.test(item.id) &&
        document.querySelectorAll('#' + CSS.escape(item.id)).length === 1
      ) {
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
  function multiPayload() {
    const items = [];
    for (const node of multiNodes) {
      if (!(node instanceof Element) || !node.isConnected) continue;
      const r = node.getBoundingClientRect();
      items.push({
        selector: stableSelectorOf(node) || selectorOf(node),
        offset: node.dataset.pmSource !== undefined && document.querySelectorAll('[data-pm-source="' + node.dataset.pmSource + '"]').length === 1 ? Number(node.dataset.pmSource) : null,
        path: pathOf(node),
        tag: node.localName,
        text: (node.innerText || '').trim().slice(0, 60),
        geometry: { x: Math.round(r.x + scrollX), y: Math.round(r.y + scrollY), width: Math.round(r.width), height: Math.round(r.height) },
        translate: getComputedStyle(node).translate || 'none',
        outer: cleanHtml(node.outerHTML).slice(0, 20000),
      });
      node.setAttribute('data-pm-multi', '');
    }
    return items;
  }
  const parseRawInlineStyle = (styleAttr) => {
    const out = {};
    if (typeof styleAttr !== 'string' || !styleAttr.trim()) return out;
    for (const part of styleAttr.split(';')) {
      const at = part.indexOf(':');
      if (at < 0) continue;
      const k = part.slice(0, at).trim().toLowerCase();
      const v = part.slice(at + 1).replace(/\s*!important\s*$/i, '').trim();
      if (k) out[k] = v;
    }
    return out;
  };
  function layerName(node) {
    const value =
      node.getAttribute('aria-label') || node.getAttribute('placeholder') || node.getAttribute('alt');
    if (value && value.trim()) return value.trim().slice(0, 40);
    const own = [...node.childNodes]
      .filter((item) => item.nodeType === 3)
      .map((item) => item.textContent)
      .join(' ')
      .replace(/\s+/g, ' ')
      .trim();
    if (own) return own.slice(0, 40);
    const heading = node.querySelector(':scope > h1, :scope > h2, :scope > h3, :scope > h4, :scope > h5, :scope > h6');
    if (heading) return heading.textContent.replace(/\s+/g, ' ').trim().slice(0, 40);
    return node.localName;
  }
  function layerItems() {
    const items = [];
    let truncated = false;
    const visit = (node, depth) => {
      if (items.length >= 400) {
        truncated = true;
        return;
      }
      if (!(node instanceof Element)) return;
      if (['script', 'style', 'link', 'meta', 'template', 'noscript'].includes(node.localName)) return;
      const style = getComputedStyle(node);
      if (style.display === 'none') return;
      const rect = node.getBoundingClientRect();
      if (!rect.width && !rect.height) return;
      items.push({
        path: pathOf(node),
        depth,
        tag: node.localName,
        name: layerName(node),
        children: [...node.children].some((child) => !['script','style','link','meta','template','noscript'].includes(child.localName)),
        offset: node.dataset.pmSource && document.querySelectorAll('[data-pm-source="' + node.dataset.pmSource + '"]').length === 1 ? Number(node.dataset.pmSource) : null,
        selector: selectorOf(node),
        template: node.dataset.pmTemplate === '1',
        hidden: style.visibility === 'hidden',
        locked: style.getPropertyValue('--pm-locked').trim() === '1',
        selected: node === selected?.node,
      });
      for (const child of node.children) visit(child, depth + 1);
    };
    for (const node of document.body.children) visit(node, 0);
    return { type: 'layers', items, total: items.length, truncated };
  }
  function layerNodeAt(path) {
    let item = document.documentElement;
    for (const index of path) item = item?.children?.[index];
    return item instanceof Element ? item : null;
  }
  let picking = false,
    multiNodes = new Set(),
    drawing = null,
    drawStart = null,
    drawBox = null,
    hovered;
  function highlight(node) {
    if (hovered === node) return;
    hovered?.removeAttribute('data-pm-hover');
    hovered = node;
    hovered?.setAttribute('data-pm-hover', '');
  }
  const css = document.createElement('style');
  css.textContent =
    '[data-pm-hover]{outline:2px solid #3159ef!important;outline-offset:1px;cursor:move!important}';
  css.textContent += 'html[data-pm-pick] *{touch-action:none!important;transition:none!important}';
  css.textContent += 'html[data-pm-draw] *{cursor:crosshair!important;user-select:none!important}';
  css.textContent += '[data-pm-multi]{outline:2px dashed #7C5CFF!important;outline-offset:1px}';
  document.head.append(css);
  const generationStyle = document.createElement('style');
  generationStyle.textContent =
    '[data-pm-generation-target]{all:initial;position:fixed;pointer-events:none;box-sizing:border-box;' +
    'z-index:2147483644;border:1.5px solid var(--pm-agent-color,#2F6BFF);border-radius:4px;' +
    'box-shadow:0 0 0 3px color-mix(in srgb,var(--pm-agent-color,#2F6BFF) 14%,transparent);' +
    'transition:left 120ms ease-out,top 120ms ease-out,width 120ms ease-out,height 120ms ease-out}' +
    '[data-pm-generation-target][data-pm-action="create"]{border-style:dashed;' +
    'background:color-mix(in srgb,var(--pm-agent-color,#2F6BFF) 7%,transparent)}' +
    '[data-pm-generation-target]::after{content:"";position:absolute;top:-3px;right:-3px;width:6px;height:6px;' +
    'border-radius:50%;background:var(--pm-agent-color,#2F6BFF);border:1.5px solid #fff;' +
    'box-shadow:0 0 0 2px color-mix(in srgb,var(--pm-agent-color,#2F6BFF) 26%,transparent);' +
    'animation:pm-agent-pulse 1.6s ease-in-out infinite}' +
    '[data-pm-diff-flash]{animation:pm-diff-flash 900ms cubic-bezier(.22,1,.36,1) 1}' +
    '@keyframes pm-agent-pulse{0%,100%{transform:scale(1);opacity:1}50%{transform:scale(1.35);opacity:.65}}' +
    '@keyframes pm-diff-flash{0%{box-shadow:inset 0 0 0 999px color-mix(in srgb,var(--pm-flash-color,#2F6BFF) 20%,transparent),0 0 0 3px color-mix(in srgb,var(--pm-flash-color,#2F6BFF) 32%,transparent)}100%{box-shadow:inset 0 0 0 999px transparent,0 0 0 0 transparent}}' +
    '@media(prefers-reduced-motion:reduce){[data-pm-generation-target]{transition:none}[data-pm-generation-target]::after{display:none}[data-pm-diff-flash]{animation:none}}';
  document.head.append(generationStyle);
  const generationBoard = document.createElement('div');
  generationBoard.dataset.pmGenerationBoard = '';
  generationBoard.style.cssText =
    'all:initial;position:fixed;inset:0;pointer-events:none;z-index:2147483644;' +
    'box-shadow:inset 0 0 0 2px var(--pm-board-color,#2F6BFF),inset 0 0 22px color-mix(in srgb,var(--pm-board-color,#2F6BFF) 10%,transparent);opacity:0;transition:opacity 180ms ease';
  document.documentElement.append(generationBoard);
  const generationRuns = new Map();
  function syncBoardBorder() {
    const boardRun = [...generationRuns.values()].find((run) => run.board);
    if (boardRun) {
      generationBoard.style.setProperty('--pm-board-color', boardRun.color || '#2F6BFF');
      generationBoard.style.opacity = '1';
    } else {
      generationBoard.style.opacity = '0';
    }
  }
  function clearGeneration(runId) {
    const entries = runId ? [[runId, generationRuns.get(runId)]] : [...generationRuns];
    for (const [id, run] of entries) {
      if (!run) continue;
      clearTimeout(run.timer);
      generationRuns.delete(id);
      for (const overlay of run.overlays) overlay.remove();
      for (const node of run.nodes)
        if (![...generationRuns.values()].some((other) => other.nodes.includes(node))) {
          node.removeAttribute('data-pm-generation');
          node.style.removeProperty('--pm-agent-color');
        }
      send({ type: 'generation-rects', runId: id, rects: [] });
    }
    syncBoardBorder();
  }
  function positionGeneration() {
    for (const [runId, run] of generationRuns) {
      const rects = [];
      run.nodes.forEach((node, i) => {
        const rect = node.getBoundingClientRect();
        rects.push({
          left: Math.round(rect.left),
          top: Math.round(rect.top),
          width: Math.round(rect.width),
          height: Math.round(rect.height),
        });
        Object.assign(run.overlays[i].style, {
          left: rect.left - 2 + 'px',
          top: rect.top - 2 + 'px',
          width: rect.width + 4 + 'px',
          height: rect.height + 4 + 'px',
        });
      });
      send({ type: 'generation-rects', runId, rects });
    }
  }
  function flashNodes(nodes, color) {
    for (const node of nodes) {
      node.style.setProperty('--pm-flash-color', color);
      node.removeAttribute('data-pm-diff-flash');
      void node.offsetWidth;
      node.setAttribute('data-pm-diff-flash', '');
      setTimeout(() => {
        node.removeAttribute('data-pm-diff-flash');
        node.style.removeProperty('--pm-flash-color');
      }, 950);
    }
  }
  function generation(msg) {
    if (typeof msg.runId !== 'string' || !Number.isSafeInteger(msg.at)) return;
    if (generationRuns.get(msg.runId)?.at === msg.at) return;
    clearGeneration(msg.runId);
    if (generationRuns.size >= 8) return;
    const color = typeof msg.color === 'string' && /^#[a-f0-9]{6}$/i.test(msg.color) ? msg.color : '#2F6BFF';
    const action = typeof msg.action === 'string' ? msg.action : 'update';
    const nodes = [],
      overlays = [];
    for (const target of Array.isArray(msg.targets) ? msg.targets : []) {
      if (nodes.length >= 8) break;
      let node = null;
      if (Number.isInteger(target.offset))
        node = document.querySelector('[data-pm-source="' + target.offset + '"]');
      if (!node && typeof target.selector === 'string') {
        try {
          node = document.querySelector(target.selector);
        } catch {
          /* 无效定位只显示画板提示 */
        }
      }
      if (!node && Array.isArray(target.path)) node = layerNodeAt(target.path);
      if (
        node?.closest('body') &&
        node !== document.body &&
        node.getClientRects().length &&
        !nodes.includes(node)
      ) {
        node.setAttribute('data-pm-generation', '');
        node.style.setProperty('--pm-agent-color', color);
        const overlay = document.createElement('div');
        overlay.dataset.pmGenerationTarget = msg.runId;
        overlay.dataset.pmAction = action;
        overlay.style.setProperty('--pm-agent-color', color);
        overlay.setAttribute('aria-hidden', 'true');
        document.documentElement.append(overlay);
        nodes.push(node);
        overlays.push(overlay);
      }
    }
    const ttl = Number.isSafeInteger(msg.ttlMs) ? msg.ttlMs : 60_000;
    const run = { at: msg.at, color, nodes, overlays, board: msg.board || !nodes.length };
    generationRuns.set(msg.runId, run);
    run.timer = setTimeout(() => clearGeneration(msg.runId), Math.max(0, ttl - (Date.now() - msg.at)));
    syncBoardBorder();
    positionGeneration();
    if (msg.committed && nodes.length) flashNodes(nodes, color);
  }
  for (const type of ['pointerdown', 'keydown'])
    document.addEventListener(
      type,
      () => {
        if (!generationRuns.size) return;
        clearGeneration();
        send({ type: 'generation-interaction' });
      },
      true,
    );
  window.addEventListener('scroll', positionGeneration, true);
  window.addEventListener('resize', positionGeneration);
  window.addEventListener('pagehide', () => clearGeneration());
  function check() {
    const issues = [];
    if (document.documentElement.scrollWidth > innerWidth + 1) issues.push('页面出现横向滚动');
    for (const node of document.querySelectorAll('body *')) {
      if (!node.getClientRects().length) continue;
      const style = getComputedStyle(node);
      const name = (node.innerText || node.localName).trim().slice(0, 28);
      if (
        node.scrollWidth > node.clientWidth + 2 &&
        ['hidden', 'clip'].includes(style.overflowX) &&
        style.textOverflow !== 'ellipsis'
      )
        issues.push(name + ' 可能被裁切');
      if (
        node.matches('button,a,input,select,textarea') &&
        !node.textContent.trim() &&
        !node.labels?.length &&
        !node.getAttribute('aria-label') &&
        !node.hasAttribute('aria-labelledby') &&
        !node.title
      )
        issues.push(name + ' 缺少可访问名称');
      if (issues.length >= 40) break;
    }
    send({ type: 'issues', issues });
  }
  // 选框只存在于画布预览中，坐标使用 iframe 内的 CSS 像素。
  let selected,
    drag,
    timer,
    lastTap = null,
    scale = 1;
  const guides = document.createElement('div');
  guides.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:2147483645;display:none';
  guides.dataset.pmGuides = '1';
  const guideX = document.createElement('div'),
    guideY = document.createElement('div');
  guideX.style.cssText = 'position:absolute;top:0;bottom:0;width:1px;background:#ff2d6f';
  guideY.style.cssText = 'position:absolute;left:0;right:0;height:1px;background:#ff2d6f';
  guides.append(guideX, guideY);
  document.documentElement.append(guides);
  const reorderLine = document.createElement('div');
  reorderLine.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483645;background:#2F6BFF;display:none;border-radius:2px';
  document.documentElement.append(reorderLine);
  function hideReorderLine() { reorderLine.style.display = 'none'; }

  const marqueeBox = document.createElement('div');
  marqueeBox.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483645;border:1.5px solid #2F6BFF;background:#2F6BFF1a;border-radius:2px;display:none';
  document.documentElement.append(marqueeBox);
  let marquee = null;
  function clearMarquee() { marquee = null; marqueeBox.style.display = 'none'; }

  function flowReorder(e) {
    const node = selected?.node;
    const parent = node?.parentElement;
    if (!node || !parent || node.dataset.pmSource === undefined) return null;
    const ds = getComputedStyle(parent).display;
    if (!ds.includes('flex')) return null;
    const pr = parent.getBoundingClientRect();
    if (
      e.clientX < pr.left - 16 ||
      e.clientX > pr.right + 16 ||
      e.clientY < pr.top - 16 ||
      e.clientY > pr.bottom + 16
    )
      return null;
    const vertical = !getComputedStyle(parent).flexDirection.startsWith('row');
    const all = [...parent.children].filter(
      (c) => !['script', 'style', 'template', 'noscript'].includes(c.localName) && c.getClientRects().length,
    );
    const myIdx = all.indexOf(node);
    if (myIdx < 0 || all.length < 2) return null;
    const sibs = all.filter((c) => c !== node);
    const hitIdx = sibs.findIndex((c) => {
      const rc = c.getBoundingClientRect();
      const mid = vertical ? rc.top + rc.height / 2 : rc.left + rc.width / 2;
      const pos = vertical ? e.clientY : e.clientX;
      return pos < mid;
    });
    const newSlot = hitIdx < 0 ? sibs.length : hitIdx;
    if (newSlot === myIdx) return null;
    const hit = hitIdx < 0 ? null : sibs[hitIdx];
    const anchor = hit || sibs[sibs.length - 1];
    const off = anchor.dataset.pmSource;
    if (off === undefined) return null;
    const ar = anchor.getBoundingClientRect();
    if (vertical) Object.assign(reorderLine.style, { left: ar.left + 'px', top: (hit ? ar.top - 2 : ar.bottom + 2) + 'px', width: ar.width + 'px', height: '3px', display: 'block' });
    else Object.assign(reorderLine.style, { left: (hit ? ar.left - 2 : ar.right + 2) + 'px', top: ar.top + 'px', width: '3px', height: ar.height + 'px', display: 'block' });
    return hit ? { before_target: { offset: Number(off) } } : { after_target: { offset: Number(off) } };
  }
  function clearGuides() {
    guides.style.display = 'none';
  }
  function showGuides(x, y) {
    guides.style.display = 'block';
    guideX.style.display = x === null ? 'none' : '';
    guideX.style.left = x === null ? '0' : x - scrollX + 'px';
    guideY.style.display = y === null ? 'none' : '';
    guideY.style.top = y === null ? '0' : y - scrollY + 'px';
  }
  function snapBounds(bounds, size) {
    const parent = selected?.node.parentElement;
    if (!parent) return;
    const limit = Math.max(2, 6 / Math.max(scale, 0.2));
    const xs = [],
      ys = [];
    for (const sibling of parent.children) {
      if (sibling === selected.node) continue;
      const style = getComputedStyle(sibling);
      if (style.display === 'none' || style.visibility === 'hidden') continue;
      const rect = sibling.getBoundingClientRect();
      if (rect.width < 1 || rect.height < 1) continue;
      xs.push(rect.left + scrollX, rect.left + rect.width / 2 + scrollX, rect.right + scrollX);
      ys.push(rect.top + scrollY, rect.top + rect.height / 2 + scrollY, rect.bottom + scrollY);
    }
    let dx = null,
      dy = null,
      x = null,
      y = null;
    for (const edge of [bounds.x, bounds.x + size.width / 2, bounds.x + size.width])
      for (const target of xs) {
        const delta = target - edge;
        if (Math.abs(delta) <= limit && (dx === null || Math.abs(delta) < Math.abs(dx))) {
          dx = delta;
          x = target;
        }
      }
    for (const edge of [bounds.y, bounds.y + size.height / 2, bounds.y + size.height])
      for (const target of ys) {
        const delta = target - edge;
        if (Math.abs(delta) <= limit && (dy === null || Math.abs(delta) < Math.abs(dy))) {
          dy = delta;
          y = target;
        }
      }
    if (dx !== null) bounds.x += dx;
    if (dy !== null) bounds.y += dy;
    if (dx !== null || dy !== null) showGuides(x, y);
    else clearGuides();
  }
  const overlay = document.createElement('div');
  overlay.style.cssText = 'all:initial;position:fixed;inset:0;pointer-events:none;z-index:2147483647';
  const box = document.createElement('div');
  overlay.attachShadow({ mode: 'open' }).append(box);
  box.style.cssText = 'position:absolute;outline:var(--stroke) solid #3159ef';
  for (const edge of ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']) {
    const dot = document.createElement('div');
    dot.dataset.edge = edge;
    dot.style.cssText =
      'position:absolute;pointer-events:auto;touch-action:none;box-sizing:border-box;' +
      'width:var(--grip);height:var(--grip);border:var(--stroke) solid #3159ef;background:white;' +
      'transform:translate(-50%,-50%);border-radius:15%;left:' +
      (edge.endsWith('e') ? '100%' : edge.endsWith('w') ? '0' : '50%') +
      ';top:' +
      (edge.startsWith('s') ? '100%' : edge.startsWith('n') ? '0' : '50%') +
      ';cursor:' +
      (edge === 'n' || edge === 's'
        ? 'ns'
        : edge === 'e' || edge === 'w'
          ? 'ew'
          : edge) +
      '-resize';
    box.append(dot);
  }
  function outline() {
    if (!selected) return;
    const rect = selected.node.getBoundingClientRect();
    for (const key of ['left', 'top', 'width', 'height']) box.style[key] = rect[key] + 'px';
    box.style.setProperty('--stroke', 1.5 / scale + 'px');
    box.style.setProperty('--grip', Math.min(10 / scale, rect.width * 0.45, rect.height * 0.48) + 'px');
  }
  const observer = new ResizeObserver(outline);
  window.addEventListener('scroll', outline, true);
  function stopTyping() {
    if (!selected?.typing) return;
    const { node, editable } = selected;
    if (editable === null) node.removeAttribute('contenteditable');
    else node.setAttribute('contenteditable', editable);
    selected.typing = false;
    box.style.visibility = '';
    window.getSelection()?.removeAllRanges();
  }
  function reset(clearMulti = false) {
    clearTimeout(timer);
    drag = null;
    highlight(null);
    observer.disconnect();
    overlay.remove();
    if (clearMulti) {
      for (const n of multiNodes) n.removeAttribute('data-pm-multi');
      multiNodes = new Set();
    }
    if (!selected) return;
    stopTyping();
    const { node, original, originalText, draft } = selected;
    if (Object.keys(draft.style).length) {
      if (original === null) node.removeAttribute('style');
      else node.setAttribute('style', original);
    }
    if (draft.text !== undefined && node.textContent === draft.text) node.textContent = originalText;
    selected = null;
  }
  const rgb = (value) =>
    '#' +
    (value.match(/\d+/g) || [])
      .slice(0, 3)
      .map((n) => Number(n).toString(16).padStart(2, '0'))
      .join('');
  function pick(node) {
    const offset = node.dataset.pmSource;
    const unique =
      offset && document.querySelectorAll('[data-pm-source="' + CSS.escape(offset) + '"]').length === 1;
    const overrideSelector = selectorOf(node);
    const selector = unique ? stableSelectorOf(node) || overrideSelector : overrideSelector;
    const style = getComputedStyle(node);
    const text = node.childElementCount ? null : node.textContent.trim();
    const translation = style.translate === 'none' || !style.translate ? '0px' : style.translate;
    const rawStyleAttr = node.getAttribute('style');
    const info = {
      tag: node.localName,
      offset: unique ? Number(offset) : null,
      selector,
      overrideSelector,
      template: node.dataset.pmTemplate === '1',
      path: pathOf(node),
      outer: cleanOuter(node),
      group: node.hasAttribute('data-pm-group') || node.dataset.pmGroup === '1',
      text: unique && text && text === node.dataset.pmText ? text : null,
      originalStyle: parseRawInlineStyle(rawStyleAttr),
      color: rgb(style.color),
      background: style.backgroundColor === 'rgba(0, 0, 0, 0)' ? null : rgb(style.backgroundColor),
      font: parseInt(style.fontSize),
      weight: style.fontWeight,
      radius: parseInt(style.borderRadius),
      padding: parseInt(style.paddingLeft),
      paddingTop: parseInt(style.paddingTop) || 0,
      paddingRight: parseInt(style.paddingRight) || 0,
      paddingBottom: parseInt(style.paddingBottom) || 0,
      paddingLeft: parseInt(style.paddingLeft) || 0,
      radiusTopLeft: parseInt(style.borderTopLeftRadius) || 0,
      radiusTopRight: parseInt(style.borderTopRightRadius) || 0,
      radiusBottomRight: parseInt(style.borderBottomRightRadius) || 0,
      radiusBottomLeft: parseInt(style.borderBottomLeftRadius) || 0,
      opacity: style.opacity,
      rotation: style.rotate === 'none' ? 0 : parseFloat(style.rotate) || 0,
      layout: style.display,
      gap: parseFloat(style.gap) || 0,
      direction: style.flexDirection,
      alignItems: style.alignItems,
      justifyContent: style.justifyContent,
      locked: style.getPropertyValue('--pm-locked').trim() === '1',
      movable:
        node instanceof Element &&
        !['html', 'body'].includes(node.localName) &&
        /^-?[\d.]+px( -?[\d.]+px)?$/.test(translation),
    };
    if (!unique && !selector) return send({ type: 'element', ...info });
    const [tx, ty = 0] = translation.split(' ').map(parseFloat);
    selected = {
      node,
      info,
      tx,
      ty,
      original: node.getAttribute('style'),
      editable: node.getAttribute('contenteditable'),
      originalText: info.text ? node.textContent : null,
      inline: style.display === 'inline',
      flex: getComputedStyle(node.parentElement).display.endsWith('flex'),
      draft: { style: {} },
    };
    highlight(null);
    document.documentElement.append(overlay);
    for (const dot of box.children) dot.hidden = !info.movable;
    observer.observe(node);
    outline();
  }
  function geometry() {
    const rect = selected.node.getBoundingClientRect();
    return {
      x: Math.round(rect.x + scrollX),
      y: Math.round(rect.y + scrollY),
      width: Math.round(rect.width),
      height: Math.round(rect.height),
    };
  }
  function report(revision) {
    clearTimeout(timer);
    if (selected)
      send({ type: 'element', ...selected.info, draft: selected.draft, geometry: geometry(), revision });
  }
  function preview(draft, bounds) {
    const { node, original, info, inline, flex, tx, ty } = selected;
    if (original === null) node.removeAttribute('style');
    else node.setAttribute('style', original);
    if (info.text && (draft.text !== undefined || selected.draft.text !== undefined))
      node.textContent = draft.text ?? selected.originalText;
    selected.draft = draft;
    const rules = draft.style;
    if (info.movable && bounds) {
      if (inline) rules.display = 'inline-block';
      for (const dim of ['width', 'height']) {
        if (bounds[dim] === undefined) continue;
        rules[dim] = Math.max(1, Math.min(16000, bounds[dim])) + 'px';
        rules['box-sizing'] = 'border-box';
        if (dim === 'width' && flex) rules['flex-shrink'] = '0';
      }
      delete rules.translate;
    }
    for (const [key, value] of Object.entries(rules)) node.style.setProperty(key, value);
    if (info.movable && bounds) {
      // Flex 和居中布局在改宽高时会重排，测量后补偿位移，保留页面已有 transform。
      const rect = node.getBoundingClientRect();
      const dx = Math.round(bounds.x - rect.x - scrollX + tx);
      const dy = Math.round(bounds.y - rect.y - scrollY + ty);
      if (dx !== tx || dy !== ty) node.style.translate = rules.translate = dx + 'px ' + dy + 'px';
    }
    outline();
  }
  function block(e) {
    e.preventDefault();
    e.stopImmediatePropagation();
  }
  function typing() {
    if (!selected?.info.text) return;
    selected.typing = true;
    box.style.visibility = 'hidden';
    const node = selected.node;
    node.contentEditable = 'plaintext-only';
    node.focus({ preventScroll: true });
    window.getSelection().selectAllChildren(node);
    report();
  }
  const matchesSelected = (msg) =>
    Boolean(
      selected &&
        ((Number.isInteger(msg.offset) && msg.offset === selected.info.offset) ||
          (typeof msg.selector === 'string' && msg.selector === selected.info.selector)),
    );
  window.addEventListener('message', (e) => {
    if (e.origin !== origin || e.source !== parent || !e.data) return;
    const msg = e.data;
    if (msg.type === 'check') return check();
    if (msg.type === 'measure-selectors') {
      const rects = [];
      for (const sel of Array.isArray(msg.selectors) ? msg.selectors : []) {
        try {
          const node = document.querySelector(sel);
          if (!node) continue;
          const r = node.getBoundingClientRect();
          if (!r.width || !r.height) continue;
          rects.push({ selector: sel, x: Math.round(r.left + scrollX), y: Math.round(r.top + scrollY), width: Math.round(r.width), height: Math.round(r.height) });
        } catch {}
      }
      return send({ type: 'selector-rects', rects });
    }
    if (msg.type === 'link-rects') {
      const items = [];
      for (const node of document.querySelectorAll('[data-pm-goto]')) {
        const r = node.getBoundingClientRect();
        if (!r.width || !r.height) continue;
        let selector = null;
        const id = node.id;
        if (id && /^[a-zA-Z][\w-]*$/.test(id) && document.querySelectorAll('#' + CSS.escape(id)).length === 1)
          selector = '#' + id;
        else selector = '[data-pm-goto="' + (node.getAttribute('data-pm-goto') || '').replace(/["\\]/g, '') + '"]';
        items.push({ selector, x: Math.round(r.left + scrollX), y: Math.round(r.top + scrollY), width: Math.round(r.width), height: Math.round(r.height) });
      }
      return send({ type: 'link-rects', items });
    }
    if (msg.type === 'absolute-request') {
      if (!selected?.node) return;
      const node = selected.node;
      const r = node.getBoundingClientRect();
      const parent = node.parentElement;
      const ps = getComputedStyle(parent);
      const round = Math.round;
      const target = Number.isInteger(selected.info.offset)
        ? { offset: selected.info.offset, tag: node.localName }
        : { selector: stableSelectorOf(node) };
      const parentTarget = parent.dataset.pmSource
        ? { offset: Number(parent.dataset.pmSource), tag: parent.localName }
        : { selector: stableSelectorOf(parent) };
      const lockOf = (el) => getComputedStyle(el).getPropertyValue('--pm-locked').trim() === '1';
      let ops = [];
      if (ps.position !== 'static') {
        const pr = parent.getBoundingClientRect();
        ops = [{ action: 'edit', ...target, style: { position: 'absolute', left: round(r.left - pr.left - parent.clientLeft + parent.scrollLeft) + 'px', top: round(r.top - pr.top - parent.clientTop + parent.scrollTop) + 'px', translate: null } }];
      } else {
        const otherAbs = [...parent.querySelectorAll('*')].some((el) => el !== node && getComputedStyle(el).position === 'absolute');
        if (!lockOf(parent) && !otherAbs) {
          const pr = parent.getBoundingClientRect();
          ops = [
            { action: 'edit', ...parentTarget, style: { position: 'relative' } },
            { action: 'edit', ...target, style: { position: 'absolute', left: round(r.left - pr.left - parent.clientLeft) + 'px', top: round(r.top - pr.top - parent.clientTop) + 'px', translate: null } },
          ];
        } else {
          let cb = parent;
          while (cb && cb !== document.documentElement && getComputedStyle(cb).position === 'static') cb = cb.parentElement;
          let left, top;
          if (cb && cb !== document.documentElement && getComputedStyle(cb).position !== 'static') {
            const cr = cb.getBoundingClientRect();
            left = round(r.left - cr.left - cb.clientLeft + cb.scrollLeft);
            top = round(r.top - cr.top - cb.clientTop + cb.scrollTop);
          } else {
            left = round(r.left + scrollX);
            top = round(r.top + scrollY);
          }
          ops = [{ action: 'edit', ...target, style: { position: 'absolute', left: left + 'px', top: top + 'px', translate: null } }];
        }
      }
      return send({ type: 'ops', ops, summary: '自由定位' });
    }
    if (msg.type === 'copy-request') {
      let node = null;
      if (typeof msg.selector === 'string') { try { const h = document.querySelectorAll(msg.selector); if (h.length === 1) node = h[0]; } catch {} }
      if (!node && Number.isInteger(msg.offset)) node = document.querySelector('[data-pm-source="' + msg.offset + '"]');
      if (node) send({ type: 'copy-result', items: [{ html: cleanHtml(node.outerHTML).slice(0, 20000), file: decodeURIComponent(location.pathname.slice(1)) }] });
      return;
    }
    if (msg.type === 'generation') return generation(msg);
    if (msg.type === 'generation-clear') return clearGeneration(msg.runId);
    if (msg.type === 'layers') return send(layerItems());
    if (msg.type === 'hover') return highlight(msg.path ? layerNodeAt(msg.path) : null);
    if (
      msg.type === 'reset' &&
      ((msg.offset === undefined && msg.selector === undefined) || matchesSelected(msg))
    )
      return reset(msg.offset === undefined && msg.selector === undefined);
    if (
      msg.type === 'select' &&
      (typeof msg.selector === 'string' || Number.isInteger(msg.offset) || Array.isArray(msg.path))
    ) {
      let node = null;
      if (typeof msg.selector === 'string' && msg.selector.trim()) {
        try {
          const hits = document.querySelectorAll(msg.selector);
          if (hits.length === 1) node = hits[0];
        } catch {
          /* fallback to path/offset */
        }
      }
      if (!node && Array.isArray(msg.path)) {
        let item = document.documentElement;
        for (const index of msg.path) item = item?.children?.[index];
        if (item instanceof Element) node = item;
      }
      if (!node && Number.isInteger(msg.offset))
        node = document.querySelector('[data-pm-source="' + msg.offset + '"]');
      if (node && node !== document.body && node !== document.documentElement) {
        reset();
        pick(node);
        report();
        if (msg.typing && selected?.info.text) typing();
      }
      return;
    }
    if (msg.type === 'commit' && matchesSelected(msg)) {
      if (typeof msg.hash === 'string') hash = msg.hash;
      selected.original = selected.node.getAttribute('style');
      selected.originalText = selected.node.textContent;
      if (selected.info.text) selected.info.text = selected.node.textContent.trim();
      const next = getComputedStyle(selected.node).translate;
      if (next && next !== 'none') {
        const [tx, ty = 0] = next.split(' ').map(parseFloat);
        selected.tx = tx || 0;
        selected.ty = ty || 0;
      }
      selected.draft = { style: {} };
      return;
    }
    if (msg.type === 'scale' || msg.type === 'mode') {
      scale = msg.scale || 1;
      outline();
    }
    if (msg.type === 'mode') {
      picking = msg.mode === 'pick';
      drawing = msg.mode === 'rect' ? 'box' : msg.mode === 'text' ? 'text' : null;
      document.documentElement.toggleAttribute('data-pm-pick', picking);
      document.documentElement.toggleAttribute('data-pm-draw', Boolean(drawing));
      drawEnd();
      if (!picking) reset();
    }
    if (msg.type === 'preview' && matchesSelected(msg)) {
      stopTyping();
      // 每次只合并面板刚改的字段，保留尚在传回面板途中的拖动和原位改字。
      const draft = { ...selected.draft, style: { ...selected.draft.style, ...msg.style } };
      if (draft.style['text-align'] === '') delete draft.style['text-align'];
      if (msg.text !== undefined) {
        if (msg.text === selected.info.text) delete draft.text;
        else draft.text = msg.text;
      }
      const { x, y } = geometry();
      preview(draft, msg.geometry && { x, y, ...msg.geometry });
      report(msg.revision);
    }
  });
  function drawEnd() {
    drawBox?.remove();
    drawBox = null;
    drawStart = null;
  }
  window.addEventListener(
    'pointerdown',
    (e) => {
      if (!drawing || e.button !== 0 || !e.isPrimary) return;
      block(e);
      window.focus();
      drawStart = { id: e.pointerId, x: e.clientX, y: e.clientY };
      drawBox = document.createElement('div');
      drawBox.style.cssText =
        'position:fixed;pointer-events:none;z-index:2147483646;border:1.5px solid #3955d7;' +
        'background:#3955d71a;border-radius:2px;left:' +
        e.clientX +
        'px;top:' +
        e.clientY +
        'px;width:0;height:0';
      document.documentElement.append(drawBox);
      e.composedPath()[0]?.setPointerCapture?.(e.pointerId);
    },
    true,
  );
  window.addEventListener(
    'pointermove',
    (e) => {
      if (!drawing || !drawStart || e.pointerId !== drawStart.id || !drawBox) return;
      block(e);
      const left = Math.min(drawStart.x, e.clientX),
        top = Math.min(drawStart.y, e.clientY),
        width = Math.abs(e.clientX - drawStart.x),
        height = Math.abs(e.clientY - drawStart.y);
      Object.assign(drawBox.style, {
        left: left + 'px',
        top: top + 'px',
        width: width + 'px',
        height: height + 'px',
      });
    },
    true,
  );
  window.addEventListener(
    'pointerup',
    (e) => {
      if (!drawing || !drawStart || e.pointerId !== drawStart.id) return;
      block(e);
      const left = Math.min(drawStart.x, e.clientX),
        top = Math.min(drawStart.y, e.clientY),
        width = Math.abs(e.clientX - drawStart.x),
        height = Math.abs(e.clientY - drawStart.y);
      const kind = drawing;
      drawEnd();
      send({
        type: 'draw',
        kind,
        x: Math.round(left + scrollX),
        y: Math.round(top + scrollY),
        width: Math.round(width),
        height: Math.round(height),
      });
    },
    true,
  );
  window.addEventListener('pointercancel', drawEnd, true);
  window.addEventListener('pointercancel', () => { if (marquee) clearMarquee(); }, true);
  window.addEventListener(
    'wheel',
    (e) => {
      if (!picking && !drawing) return;
      e.preventDefault();
      send({
        type: 'wheel',
        deltaX: e.deltaX,
        deltaY: e.deltaY,
        clientX: e.clientX,
        clientY: e.clientY,
        shiftKey: e.shiftKey,
      });
    },
    { passive: false, capture: true },
  );
  window.addEventListener(
    'pointerdown',
    (e) => {
      if (!picking || e.button !== 0 || !e.isPrimary) return;
      if (getComputedStyle(e.target).getPropertyValue('--pm-locked').trim() === '1') { block(e); return; }
      const node = e.target;
      const edge = node === overlay ? e.composedPath()[0].dataset?.edge : undefined;
      if (!e.shiftKey && !edge && (node === document.body || node === document.documentElement)) {
        block(e);
        stopTyping();
        reset();
        marquee = { id: e.pointerId, x: e.clientX, y: e.clientY };
        Object.assign(marqueeBox.style, { display: 'block', left: e.clientX + 'px', top: e.clientY + 'px', width: '0px', height: '0px' });
        e.composedPath()[0]?.setPointerCapture?.(e.pointerId);
        return;
      }
      if (e.shiftKey && !edge) {
        block(e);
        if (multiNodes.has(node)) multiNodes.delete(node);
        else multiNodes.add(node);
        send({ type: 'multi', items: multiPayload() });
        return;
      }
      if (!e.shiftKey && multiNodes.size) {
        multiNodes = new Set();
        send({ type: 'multi', items: [] });
      }
      if (selected?.typing && node === selected.node) return;
      block(e);
      stopTyping();
      if (!edge && node !== selected?.node) {
        if (selected && (selected.draft.text !== undefined || Object.keys(selected.draft.style).length))
          return send({
            type: 'pending',
            target: Number(node.dataset.pmSource) || null,
            targetPath: pathOf(node),
          });
        reset();
        pick(node);
      }
      if (!selected) return;
      // 拦截原型默认点击后，焦点仍可能在外层工具栏，方向键会错误地翻页。
      window.focus();
      drag = { id: e.pointerId, x: e.clientX, y: e.clientY, edge, rect: geometry(), start: selected.draft };
      e.composedPath()[0].setPointerCapture(e.pointerId);
    },
    true,
  );
  window.addEventListener(
    'pointermove',
    (e) => {
      if (!picking) return;
      if (marquee && e.pointerId === marquee.id) {
        block(e);
        Object.assign(marqueeBox.style, {
          left: Math.min(marquee.x, e.clientX) + 'px',
          top: Math.min(marquee.y, e.clientY) + 'px',
          width: Math.abs(e.clientX - marquee.x) + 'px',
          height: Math.abs(e.clientY - marquee.y) + 'px',
        });
        return;
      }
      if (!drag) return highlight(e.target === overlay || e.target === selected?.node ? null : e.target);
      if (e.pointerId !== drag.id || !selected?.info.movable) return;
      const dx = Math.round(e.clientX - drag.x),
        dy = Math.round(e.clientY - drag.y);
      if (!drag.changed && Math.hypot(dx, dy) * scale < 3) return;
      if (!drag.edge && selected?.node.parentElement) {
        const candidate = flowReorder(e);
        if (candidate) {
          drag.changed = true;
          drag.reorderTarget = candidate;
          clearTimeout(timer);
          return;
        }
        drag.reorderTarget = null;
      }
      hideReorderLine();
      drag.changed = true;
      clearTimeout(timer);
      const { edge, rect, start } = drag;
      const bounds = { x: rect.x, y: rect.y };
      if (edge) {
        const west = edge.endsWith('w'),
          north = edge.startsWith('n');
        bounds.width = Math.max(1, rect.width + (west ? -dx : dx));
        bounds.height = Math.max(1, rect.height + (north ? -dy : dy));
        if (west) bounds.x += rect.width - bounds.width;
        if (north) bounds.y += rect.height - bounds.height;
      } else {
        bounds.x += dx;
        bounds.y += dy;
        snapBounds(bounds, rect);
      }
      preview({ ...start, style: { ...start.style } }, bounds);
    },
    true,
  );
  window.addEventListener(
    'pointerup',
    (e) => {
      if (marquee && marquee.id === e.pointerId) {
        block(e);
        const left = Math.min(marquee.x, e.clientX), top = Math.min(marquee.y, e.clientY);
        const right = Math.max(marquee.x, e.clientX), bottom = Math.max(marquee.y, e.clientY);
        clearMarquee();
        if (right - left <= 3 && bottom - top <= 3) {
          for (const n of multiNodes) n.removeAttribute('data-pm-multi');
          multiNodes = new Set();
          if (
            lastTap &&
            performance.now() - lastTap.time < 420 &&
            Math.hypot(e.clientX - lastTap.x, e.clientY - lastTap.y) * scale < 12
          ) {
            lastTap = null;
            send({ type: 'open-board' });
            return;
          }
          lastTap = { time: performance.now(), x: e.clientX, y: e.clientY };
          send({ type: 'board-select' });
          return;
        }
        lastTap = null;
        const hits = [];
        for (const el of document.body.querySelectorAll('*')) {
          if (['SCRIPT', 'STYLE', 'TEMPLATE', 'NOSCRIPT'].includes(el.tagName) || el.closest('svg')) continue;
          if (!el.getClientRects().length) continue;
          const r = el.getBoundingClientRect();
          const cx = r.left + r.width / 2, cy = r.top + r.height / 2;
          if (cx >= left && cx <= right && cy >= top && cy <= bottom) hits.push(el);
        }
        multiNodes = new Set(hits.slice(0, 40));
        send({ type: 'multi', items: multiPayload() });
        return;
      }
      if (!drag || drag.id !== e.pointerId) return;
      const changed = drag.changed;
      const reorderTarget = drag.reorderTarget;
      drag = null;
      clearGuides();
      hideReorderLine();
      clearTimeout(timer);
      if (reorderTarget && selected) {
        lastTap = null;
        send({ type: 'reorder', target: { offset: selected.info.offset, tag: selected.info.tag }, ...reorderTarget });
        return;
      }
      if (changed) {
        lastTap = null;
        report();
      } else {
        if (
          lastTap &&
          performance.now() - lastTap.time < 420 &&
          Math.hypot(e.clientX - lastTap.x, e.clientY - lastTap.y) * scale < 12
        ) {
          lastTap = null;
          if (selected?.info.text) typing();
          else {
            reset();
            send({ type: 'open-board' });
          }
          return;
        }
        lastTap = { time: performance.now(), x: e.clientX, y: e.clientY };
        timer = setTimeout(report, 300);
      }
    },
    true,
  );
  window.addEventListener(
    'pointercancel',
    () => {
      if (drag && selected) {
        preview(drag.start);
        drag = null;
        clearGuides();
        hideReorderLine();
        report();
      }
    },
    true,
  );
  window.addEventListener('pointerleave', () => highlight(null));
  for (const type of ['click', 'dblclick', 'auxclick', 'dragstart']) {
    window.addEventListener(
      type,
      (e) => {
        if (drawing) {
          block(e);
          return;
        }
        if (!picking) return;
        block(e);
      },
      true,
    );
  }
  window.addEventListener(
    'input',
    (e) => {
      if (!selected?.typing || e.target !== selected.node) return;
      e.stopImmediatePropagation();
      selected.draft.text = selected.node.textContent;
      report();
    },
    true,
  );
  window.addEventListener(
    'keydown',
    (e) => {
      if (picking && selected && !e.isComposing) {
        if (e.key === 'Escape') {
          block(e);
          send({ type: 'escape' });
          reset();
          return;
        }
        if (e.key === 'Enter') {
          block(e);
          if (selected.typing) {
            stopTyping();
            report();
          } else typing();
          return;
        }
        if (!selected.typing && e.key.startsWith('Arrow') && selected.info.movable) {
          block(e);
          const rect = geometry();
          const step = e.shiftKey ? 10 : 1;
          preview(selected.draft, {
            x: rect.x + step * ((e.key === 'ArrowRight') - (e.key === 'ArrowLeft')),
            y: rect.y + step * ((e.key === 'ArrowDown') - (e.key === 'ArrowUp')),
          });
          report();
          return;
        }
        if (!selected.typing && (e.key === 'Delete' || e.key === 'Backspace')) {
          block(e);
          const info = selected.info;
          if (!Number.isInteger(selected.info.offset)) {
            if (info.selector) {
              reset();
              send({ type: 'deleteOverride', selector: info.selector });
              return;
            }
            send({ type: 'notice', message: '找不到这个元素的稳定选择器，暂时无法删除' });
            return;
          }
          reset();
          send({
            type: 'delete',
            offset: info.offset,
            tag: info.tag,
            selector: info.selector,
            path: info.path,
          });
          return;
        }
        if (!selected.typing && (e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'd') {
          block(e);
          if (!Number.isInteger(selected.info.offset)) {
            send({ type: 'notice', message: '脚本生成的元素暂不支持复制' });
            return;
          }
          send({ type: 'duplicate', offset: selected.info.offset, tag: selected.info.tag });
          return;
        }
        if (!selected.typing && !e.shiftKey && (e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'z') {
          block(e);
          if (Object.keys(selected.draft.style).length || selected.draft.text !== undefined) send({ type: 'undoDraft' });
          else send({ type: 'shortcut', key: 'undo' });
          return;
        }
      }
      if (picking && !selected && !e.isComposing && (e.key === 'Delete' || e.key === 'Backspace')) {
        const editingField =
          e.target instanceof Element &&
          (e.target.matches('input,textarea,select,[contenteditable]') || e.target.isContentEditable);
        if (!editingField) {
          block(e);
          if (multiNodes.size > 0) {
            const items = multiPayload();
            for (const n of multiNodes) n.removeAttribute('data-pm-multi');
            multiNodes = new Set();
            send({ type: 'delete-multi', items });
          } else {
            send({ type: 'delete-board' });
          }
          return;
        }
      }
      if ((e.metaKey || e.ctrlKey) && !e.shiftKey && e.key.toLowerCase() === 'v') {
        const editingField = e.target instanceof Element && e.target.matches('input,textarea,select,[contenteditable]');
        if (!editingField) { block(e); send({ type: 'paste-request' }); return; }
      }
      if ((e.metaKey || e.ctrlKey) && !e.shiftKey && e.key.toLowerCase() === 'c' && selected && !selected.typing) {
        block(e);
        send({ type: 'copy-result', items: [{ html: cleanHtml(selected.node.outerHTML).slice(0, 20000), file: decodeURIComponent(location.pathname.slice(1)) }] });
        return;
      }
      if (e.key === 'Escape' && !e.defaultPrevented && !document.querySelector('dialog[open]'))
        send({ type: 'escape' });
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        send({ type: 'commands' });
      }
      if ((e.metaKey || e.ctrlKey) && !e.shiftKey && e.key.toLowerCase() === 'i') {
        if (!e.target.matches('input,textarea,select,[contenteditable]')) {
          block(e);
          send({ type: 'shortcut', key: 'request' });
        }
      }
      if (!selected?.typing && !e.target.matches('input,textarea,select,[contenteditable]')) {
        const key = (e.metaKey || e.ctrlKey) && e.shiftKey && e.key.toLowerCase() === 'z' ? 'redo'
          : !e.metaKey && !e.ctrlKey ? ({ v:'pick', e:'pick', h:'hand', f:'frame', r:'rect', t:'text', c:'notes', l:'layerlist', '1':e.shiftKey ? 'fit' : null })[e.key.toLowerCase()] : null;
        if (key) { block(e); send({ type:'shortcut', key }); }
        if (e.code === 'Space') { block(e); send({ type:'pan', active:true }); }
      }
    },
    true,
  );
  window.addEventListener('keyup', (e) => { if (e.code === 'Space') send({ type:'pan', active:false }); }, true);
  window.addEventListener('blur', () => send({ type:'pan', active:false }));
  // 声明式交互契约：仅在非编辑态（交互/演示/试用/预览）解释执行。
  function gotoAllowed(raw) {
    if (raw === '#back') return true;
    return /^[a-zA-Z0-9][a-zA-Z0-9._-]{0,80}\.(?:html|htm)(?:\?state=[\w-]{1,64})?$/i.test(raw || '');
  }
  function showToast(message) {
    let node = document.querySelector('[data-pm-toast-live]');
    if (!node) {
      node = document.createElement('div');
      node.setAttribute('data-pm-toast-live', '');
      node.setAttribute('role', 'status');
      node.style.cssText =
        'position:fixed;left:50%;bottom:24px;transform:translateX(-50%);z-index:2147483647;' +
        'background:#111827;color:#fff;padding:8px 14px;border-radius:8px;font:14px system-ui;pointer-events:none;opacity:0;transition:opacity .2s';
      document.documentElement.append(node);
    }
    node.textContent = message;
    node.style.opacity = '1';
    clearTimeout(node._timer);
    node._timer = setTimeout(() => { node.style.opacity = '0'; }, 2200);
  }
  document.addEventListener(
    'click',
    (e) => {
      if (picking || drawing || !(e.target instanceof Element)) return;
      const hit = e.target.closest('[data-pm-goto],[data-pm-toggle],[data-pm-tab],[data-pm-toast]');
      if (!hit) return;
      const goto = hit.getAttribute('data-pm-goto');
      if (goto !== null) {
        e.preventDefault();
        if (!gotoAllowed(goto)) return;
        if (goto === '#back') {
          history.back();
          return;
        }
        location.href = new URL(goto, location.href).href;
        return;
      }
      const toggle = hit.getAttribute('data-pm-toggle');
      if (toggle !== null) {
        e.preventDefault();
        let target = null;
        try { target = document.querySelector(toggle); } catch {}
        if (target) {
          const next = !target.hidden;
          target.hidden = next;
          hit.setAttribute('aria-expanded', String(!next));
        }
        return;
      }
      const tab = hit.getAttribute('data-pm-tab');
      if (tab !== null) {
        e.preventDefault();
        const groupHost = hit.closest('[data-pm-tab-group]');
        const groupName = groupHost ? groupHost.getAttribute('data-pm-tab-group') : hit.getAttribute('data-pm-tab-group');
        const tabs = [...document.querySelectorAll('[data-pm-tab]')].filter((node) =>
          groupHost ? groupHost.contains(node) : (node.getAttribute('data-pm-tab-group') || null) === (groupName || null),
        );
        const panels = [...document.querySelectorAll('[data-pm-tab-panel]')].filter((node) => {
          const panelGroup = node.getAttribute('data-pm-tab-group');
          const val = node.getAttribute('data-pm-tab-panel');
          return (groupName === null || panelGroup === null || panelGroup === groupName) && (val === tab || (groupHost && groupHost.contains(node) && val === tab));
        });
        for (const node of tabs) {
          const active = node === hit || node.getAttribute('data-pm-tab') === tab;
          node.setAttribute('aria-selected', String(active));
        }
        for (const node of panels) node.hidden = node.getAttribute('data-pm-tab-panel') !== tab;
        return;
      }
      const toast = hit.getAttribute('data-pm-toast');
      if (toast !== null) {
        e.preventDefault();
        showToast(toast);
      }
    },
    true,
  );
  window.addEventListener('DOMContentLoaded', () => send({ type: 'ready' }));
})();

