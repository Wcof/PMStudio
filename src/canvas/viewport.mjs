import { createCursorLayer } from './cursors.mjs';
const node = (tag, cls, text = '') => {
  const el = document.createElement(tag);
  el.className = cls;
  el.textContent = text;
  return el;
};
const svg = (tag, attrs = {}) => {
  const el = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [key, val] of Object.entries(attrs)) el.setAttribute(key, val);
  return el;
};
const px = (n) => n + 'px';
const clamp = (n, lo, hi) => Math.min(hi, Math.max(lo, n));
export function urlFor(row, origin) {
  const url = new URL('/' + encodeURIComponent(row.file), origin);
  if (row.state) url.searchParams.set('state', row.state);
  return url.href;
}

// 屏幕坐标只影响镜头。画板坐标与标注都在原型自己的坐标系里。
export function viewport(stage, events) {
  const world = stage.querySelector('#world'),
    box = stage.querySelector('#box');
  let x = 0,
    y = 0,
    z = 1,
    cells = [],
    links = [],
    elementLinks = [],
    elementLinkRects = new Map(),
    selected = new Set(),
    drag,
    space = false,
    currentMode = 'select';
  let overview = true,
    automatic = true,
    responsive = false,
    rowGap = 260,
    lastOverview,
    generationRuns = [];
  const embedded = document.body.classList.contains('embedded');
  const connectors = svg('svg', { width: 1, height: 1 });
  const retained = new Map();
  const ghostCells = new Map();
  const ghostPositions = new Map();
  const elementRects = new Map();
  const selectorRects = new Map();
  const cursors = createCursorLayer(stage);
  let fingerprint;
  const observe = new IntersectionObserver(
    (rows) => {
      for (const row of rows) {
        const frame = row.target.querySelector('iframe');
        if (row.isIntersecting && frame && !frame.hasAttribute('src')) frame.src = frame.dataset.href;
      }
    },
    { root: stage, rootMargin: '150px' },
  );
  function camera() {
    world.style.transform = `translate(${x}px,${y}px) scale(${z})`;
    world.style.setProperty('--inv', 1 / z);
    stage.style.backgroundPosition = `${x}px ${y}px`;
    document.querySelector('#zoom').textContent = Math.round(z * 100) + '%';
    for (const c of [...cells, ...ghostCells.values()]) {
      const width = c.w * z;
      if (!c.ghost && ['pick', 'rect', 'text'].includes(currentMode) && c.frame.dataset.ready)
        c.frame.contentWindow?.postMessage({ type: 'scale', scale: z }, c.origin);
      c.label.style.width = px(width);
      c.label.lastElementChild.hidden = width < 215;
      c.label.hidden = width < 50 || (overview && z * rowGap < 31);
    }
    cursors.project({ x, y, z });
  }
  function zoom(scale, atX = stage.clientWidth / 2, atY = stage.clientHeight / 2) {
    automatic = false;
    const next = clamp(scale, 0.015, 4);
    x = atX - ((atX - x) * next) / z;
    y = atY - ((atY - y) * next) / z;
    z = next;
    camera();
  }
  // 只在没有人工编排时，按剩余空间选择能让整组画板最大化的列数。
  function arrange(width, height) {
    const w = Math.max(...cells.map((c) => c.w));
    const h = Math.max(...cells.map((c) => c.h));
    let columns = 1,
      best = 0;
    for (let n = 1; n <= cells.length; n++) {
      const rows = Math.ceil(cells.length / n);
      const ratio = Math.min(width / (w * n + 168 * (n - 1)), (height - 42 * (rows - 1)) / (h * rows));
      if (ratio <= best || (n - 1) * (w + 168) > 1000000) continue;
      columns = n;
      best = ratio;
    }
    rowGap = Math.max(42, Math.ceil(42 / Math.max(best, 0.02)));
    cells.forEach((cell, i) => {
      cell.x = (i % columns) * (w + 168);
      cell.y = Math.floor(i / columns) * (h + rowGap);
    });
    position();
  }
  function fit(only) {
    const all = overview ? [...cells, ...ghostCells.values()] : cells;
    const target = only ? all.filter((row) => row.id === only) : all;
    if (!target.length) return;
    automatic = !only;
    const demo =
      document.body.classList.contains('presenting') ||
      document.body.classList.contains('trying');
    const compact = overview && embedded && stage.clientWidth > 720;
    const top = demo ? 8 : compact ? 50 : overview ? 102 : 90,
      bottom = demo ? 58 : stage.clientWidth <= 805 ? 148 : 105;
    const leftInset = demo ? 0 : parseFloat(getComputedStyle(document.body).getPropertyValue('--layers')) || 0;
    const availWidth = Math.max(64, stage.clientWidth - leftInset);
    const height = Math.max(90, stage.clientHeight - top - bottom);
    const width = Math.max(64, availWidth - (demo ? 16 : 64));
    if (responsive && !only) arrange(width, height);
    const l = Math.min(...target.map((b) => b.x)),
      t = Math.min(...target.map((b) => b.y));
    const w = Math.max(...target.map((b) => b.x + b.w)) - l,
      h = Math.max(...target.map((b) => b.y + b.h)) - t;
    z = Math.min(width / w, height / h, 1);
    x = leftInset + (availWidth - w * z) / 2 - l * z;
    y = top + (height - h * z) / 2 - t * z;
    camera();
  }
  function remember() {
    if (!overview) return;
    lastOverview = { x, y, z, automatic, width: stage.clientWidth, height: stage.clientHeight };
  }
  function select(ids, silent = false) {
    ids = ids.filter((id) => cells.some((cell) => cell.id === id));
    selected = new Set(ids);
    for (const c of cells) c.el.classList.toggle('selected', overview && selected.has(c.id));
    if (!silent) {
      if (ids.length) events.select(ids.at(-1));
      else events.deselect?.();
    }
  }
  function position() {
    for (const cell of cells) Object.assign(cell.el.style, { left: px(cell.x), top: px(cell.y) });
    connectors.replaceChildren();
    for (const [from, to] of links) {
      const a = cells.find((c) => c.id === from),
        b = cells.find((c) => c.id === to);
      if (!a || !b) continue;
      const ax = a.x + a.w / 2,
        ay = a.y + a.h / 2,
        bx = b.x + b.w / 2,
        by = b.y + b.h / 2;
      const vertical = Math.abs(by - ay) / (a.h + b.h) > Math.abs(bx - ax) / (a.w + b.w);
      const direction = (vertical ? by > ay : bx > ax) ? 1 : -1;
      const start = (vertical ? ay : ax) + (direction * (vertical ? a.h : a.w)) / 2;
      const end = (vertical ? by : bx) - (direction * (vertical ? b.h : b.w)) / 2;
      const mid = (start + end) / 2,
        y1 = vertical ? ax : ay,
        y2 = vertical ? bx : by,
        r = -24 * direction;
      connectors.append(
        svg('path', {
          transform: vertical ? 'matrix(0 1 1 0 0 0)' : '',
          d: `M${start} ${y1} C${mid} ${y1},${mid} ${y2},${end} ${y2} m${r} -14 L${end} ${y2} l${r} 14`,
          fill: 'none',
          stroke: '#8492c3',
          'stroke-width': 5,
        }),
      );
    }
    // 元素级连线：从 data-pm-goto 起点元素的边缘拉出流转曲线。
    for (const link of elementLinks) {
      const a = cells.find((c) => c.id === link.from),
        b = cells.find((c) => c.id === link.to);
      const rect = (elementLinkRects.get(link.from) || []).find((item) => item.selector === link.selector);
      if (!a || !b || !rect) continue;
      const ax = a.x + rect.x + rect.width / 2,
        ay = a.y + rect.y + rect.height / 2,
        bx = b.x + b.w / 2,
        by = b.y + b.h / 2;
      connectors.append(
        svg('path', {
          d: `M${ax} ${ay} C${ax} ${ay + 80},${bx} ${by - 80},${bx} ${by}`,
          fill: 'none',
          stroke: '#2F6BFF',
          'stroke-width': 3.5,
          'stroke-dasharray': '2 8',
          'stroke-linecap': 'round',
        }),
        svg('circle', { cx: ax, cy: ay, r: 4.5, fill: '#2F6BFF' }),
      );
    }
  }
  function setElementLinkRects(cellId, items) {
    elementLinkRects.set(cellId, Array.isArray(items) ? items : []);
    position();
  }
  function pen(cell, points) {
    const line = svg('polyline', {
      stroke: '#ee542d',
      fill: 'none',
      'stroke-linecap': 'round',
      'stroke-linejoin': 'round',
      'stroke-width': Math.max(3, 3 / z),
    });
    cell.marks.append(line);
    const draw = () =>
      line.setAttribute('points', points.map(([a, b]) => [a * cell.w, b * cell.h].join(',')).join(' '));
    draw();
    return draw;
  }
  function layoutCommentPins() {
    for (const cell of cells) {
      if (!cell.pinLayer) continue;
      for (const pin of cell.pinLayer.children) {
        const rect = (selectorRects.get(cell.id) || new Map()).get(pin.dataset.selector);
        if (!rect) {
          pin.style.display = 'none';
          continue;
        }
        pin.style.display = '';
        pin.style.left = Math.round(rect.x + rect.width - 10) + 'px';
        pin.style.top = Math.round(rect.y - 10) + 'px';
      }
    }
  }
  function setSelectorRects(cellId, rects) {
    selectorRects.set(cellId, new Map((Array.isArray(rects) ? rects : []).map((r) => [r.selector, r])));
    layoutCommentPins();
  }
  function notes(list) {
    for (const cell of cells) {
      cell.marks.replaceChildren();
      cell.pinLayer?.remove();
      cell.pinLayer = null;
      const notesHere = list.filter((n) => !n.resolved && n.id === cell.id);
      const withSelector = notesHere.filter((n) => typeof n.selector === 'string' && n.selector);
      if (withSelector.length) {
        const layer = document.createElement('div');
        layer.className = 'comment-pin-layer';
        for (const n of withSelector) {
          const pin = document.createElement('button');
          pin.type = 'button';
          pin.className = 'comment-pin';
          pin.dataset.selector = n.selector;
          pin.textContent = '●';
          pin.title = n.message;
          pin.setAttribute('aria-label', 'Comment Pin：' + n.message);
          pin.onclick = (e) => { e.stopPropagation(); events.notePin?.(cell.id, n); };
          layer.append(pin);
        }
        cell.el.append(layer);
        cell.pinLayer = layer;
      }
      for (const n of notesHere) {
        if (n.points.length) pen(cell, n.points);
      }
      if (withSelector.length)
        cell.frame.contentWindow?.postMessage(
          { type: 'measure-selectors', selectors: [...new Set(withSelector.map((n) => n.selector))] },
          cell.origin,
        );
    }
    layoutCommentPins();
  }
  function mode(value) {
    currentMode = value;
    stage.dataset.mode = value;
    for (const c of cells)
      if (c.frame.dataset.ready)
        c.frame.contentWindow?.postMessage({ type: 'mode', mode: value, scale: z }, c.origin);
  }
  function render(data, active, view, device, reload = false, changedFiles = null) {
    observe.disconnect();
    const positionsBefore = new Map(cells.map((cell) => [cell.id, { x: cell.x, y: cell.y }]));
    const cameraBefore = changedFiles ? { x, y, z, automatic, ids: [...selected] } : null;
    // 保留未变化的 iframe，包括当前隐藏的单页，避免清空表单与业务状态。
    if (reload || (fingerprint !== data.fingerprint && !changedFiles)) {
      retained.clear();
      ghostCells.clear();
      world.replaceChildren(connectors);
    } else {
      const shared = changedFiles?.some((file) => !/\.html?$/i.test(file));
      for (const [id, cell] of retained) {
        if (!data.boards.some((board) => board.id === id) || shared || changedFiles?.includes(cell.file)) {
          cell.el.remove();
          retained.delete(id);
        }
      }
      for (const cell of cells) {
        if (retained.get(cell.id) === cell) cell.el.hidden = true;
        else cell.el.remove();
      }
      for (const [file, ghost] of ghostCells) {
        if (data.boards.some((b) => b.file === file)) {
          ghost.el.remove();
          ghostCells.delete(file);
        }
      }
    }
    fingerprint = data.fingerprint;
    const compare = device === 'compare';
    overview = view === 'overview' && !compare;
    rowGap = 260;
    // 极长画板名可能使整组坐标超过 128 KiB 提交上限，此时沿用普通布局和局部保存。
    responsive =
      embedded &&
      overview &&
      !Object.keys(data.layout).length &&
      new TextEncoder().encode(JSON.stringify(data.boards.map((b) => b.id))).length +
        data.boards.length * 32 +
        256 <=
        128 * 1024;
    let rows = overview ? data.boards : data.boards.filter((b) => b.id === active);
    if (compare)
      rows = [
        [1920, 1080],
        [820, 1180],
        [390, 844],
      ].map((size) => ({ ...rows[0], size }));
    else if (device !== 'original')
      rows = rows.map((row) => ({ ...row, size: device.split('x').map(Number) }));
    const width = Math.max(...rows.map((row) => row.size[0])),
      height = Math.max(...rows.map((row) => row.size[1]));
    const cols = compare ? 3 : Math.max(1, Math.ceil(Math.sqrt(((rows.length * height) / width) * 1.65)));
    let edge = 0;
    cells = rows.map((row, i) => {
      const [w, h] = row.size;
      const inheritedGhost = !compare && overview && device === 'original' ? ghostPositions.get(row.file) : null;
      if (inheritedGhost) ghostPositions.delete(row.file);
      const pos = (changedFiles?.length && positionsBefore.get(row.id)) ||
        inheritedGhost ||
        (overview && device === 'original' && data.layout[row.id]) || {
        x: compare ? edge : (i % cols) * (width + 168),
        y: Math.floor(i / cols) * (height + 260),
      };
      edge += w + 122;
      const existing = !compare && retained.get(row.id);
      if (existing) {
        Object.assign(existing, { ...row, ...pos, w, h, movable: overview && device === 'original' });
        existing.label.querySelector('strong').textContent = row.title;
        existing.frame.title = row.title;
        existing.el.hidden = false;
        existing.el.classList.toggle('phone', w < 600);
        Object.assign(existing.el.style, { width: px(w), height: px(h) });
        existing.label.lastElementChild.textContent = w + ' × ' + h;
        existing.marks.setAttribute('viewBox', '0 0 ' + w + ' ' + h);
        observe.observe(existing.el);
        return existing;
      }
      const el = node('div', 'board' + (w < 600 ? ' phone' : ''));
      el.dataset.id = row.id;
      const label = node('div', 'label');
      const number = compare ? i + 1 : data.boards.findIndex((b) => b.id === row.id) + 1;
      label.append(
        node('em', '', String(number).padStart(2, '0')),
        node('strong', '', row.title),
        node('small', 'generation-badge', 'AI 正在绘制'),
        node('span', '', w + ' × ' + h),
      );
      label.querySelector('.generation-badge').hidden = true;
      const screen = node('div', 'screen'),
        frame = node('iframe', '');
      frame.title = row.title;
      frame.name = row.state || row.file;
      frame.allow = 'focus-without-user-activation';
      frame.dataset.href = urlFor(row, data.preview);
      frame.onload = () => {
        if (frame.hasAttribute('src')) {
          frame.dataset.ready = '1';
          frame.contentWindow?.postMessage({ type: 'mode', mode: currentMode, scale: z }, data.preview);
          generations(generationRuns);
        }
      };
      const marks = svg('svg', { class: 'marks', viewBox: `0 0 ${w} ${h}` });
      Object.assign(el.style, { width: px(w), height: px(h) });
      screen.append(frame, marks);
      el.append(label, screen);
      world.append(el);
      observe.observe(el);
      const cell = {
        ...row,
        ...pos,
        w,
        h,
        el,
        label,
        frame,
        marks,
        origin: data.preview,
        movable: overview && device === 'original',
      };
      if (!compare) retained.set(row.id, cell);
      return cell;
    });
    links = overview ? data.links : [];
    elementLinks = overview ? data.element_links || [] : [];
    position();
    const prior = overview && lastOverview;
    if (cameraBefore) {
      ({ x, y, z, automatic } = cameraBefore);
      camera();
    } else if (prior && prior.width === stage.clientWidth && prior.height === stage.clientHeight) {
      if (responsive) fit();
      ({ x, y, z, automatic } = prior);
      camera();
    } else fit();
    if (overview) lastOverview = undefined;
    notes(data.notes);
    select(cameraBefore ? cameraBefore.ids : prior ? [active] : [], true);
    generations(generationRuns);
  }
  function point(e) {
    const rect = stage.getBoundingClientRect();
    return [e.clientX - rect.left, e.clientY - rect.top];
  }
  function wheel(e) {
    events.userCamera?.();
    if (e.shiftKey) {
      x -= e.deltaY || e.deltaX;
      automatic = false;
      camera();
    } else zoom(z * Math.exp(-(e.deltaY || 0) * 0.002), ...point(e));
  }
  stage.onwheel = (e) => {
    e.preventDefault();
    wheel(e);
  };
  let tap;
  stage.onpointerdown = (e) => {
    if (drag || e.button > 1) return;
    const [a, b] = point(e),
      cell = cells.find((c) => c.el.contains(e.target)),
      onLabel = Boolean(cell && cell.label.contains(e.target));
    const kind =
      space || currentMode === 'hand' || e.button === 1
        ? 'pan'
        : cell && currentMode === 'mark'
          ? 'mark'
          : cell?.movable
            ? 'move'
            : e.shiftKey
              ? 'box'
              : 'pan';
    if (cell && !space) {
      if (e.shiftKey) select(selected.has(cell.id) ? [...selected] : [...selected, cell.id]);
      else if (!selected.has(cell.id) || onLabel) select([cell.id]);
    }
    if (!cell && !e.shiftKey) select([]);
    const moving = cells.filter((c) => selected.has(c.id)).map((c) => [c, c.x, c.y]);
    drag = { a, b, x, y, kind, cell, onLabel, moving, points: [], pointer: e.pointerId };
    if (kind === 'mark') drag.draw = pen(cell, drag.points);
    stage.setPointerCapture(e.pointerId);
    stage.focus();
    e.preventDefault();
  };
  stage.onpointermove = (e) => {
    if (!drag || drag.pointer !== e.pointerId) return;
    const [a, b] = point(e),
      dx = a - drag.a,
      dy = b - drag.b;
    if (!drag.changed && Math.hypot(dx, dy) < 3) return;
    drag.changed = true;
    if (drag.kind === 'pan') {
      events.userCamera?.();
      x = drag.x + dx;
      y = drag.y + dy;
      automatic = false;
      camera();
    }
    if (drag.kind === 'move') {
      for (const [c, cx, cy] of drag.moving) {
        c.x = Math.round(cx + dx / z);
        c.y = Math.round(cy + dy / z);
      }
      position();
    }
    if (drag.kind === 'mark' && drag.points.length < 1000) {
      const { cell } = drag;
      drag.points.push([
        clamp(((a - x) / z - cell.x) / cell.w, 0, 1),
        clamp(((b - y) / z - cell.y) / cell.h, 0, 1),
      ]);
      drag.draw();
    }
    if (drag.kind === 'box') {
      const l = Math.min(a, drag.a),
        t = Math.min(b, drag.b),
        w = Math.abs(dx),
        h = Math.abs(dy);
      Object.assign(box.style, { left: px(l), top: px(t), width: px(w), height: px(h) });
      box.hidden = false;
      select(
        cells
          .filter(
            (c) =>
              x + c.x * z < l + w &&
              x + (c.x + c.w) * z > l &&
              y + c.y * z < t + h &&
              y + (c.y + c.h) * z > t,
          )
          .map((c) => c.id),
      );
    }
  };
  stage.onpointerup = stage.onpointercancel = (e) => {
    if (!drag || drag.pointer !== e.pointerId) return;
    const d = drag;
    drag = null;
    box.hidden = true;
    if (e.type === 'pointercancel') {
      for (const [c, cx, cy] of d.moving) {
        c.x = cx;
        c.y = cy;
      }
      position();
      events.cancel();
      return;
    }
    if (!d.changed && d.cell && (currentMode === 'select' || d.onLabel) && overview) {
      if (tap?.id === d.cell.id && performance.now() - tap.time < 420) {
        tap = null;
        events.open(d.cell.id);
        return;
      }
      tap = { id: d.cell.id, time: performance.now() };
    } else tap = null;
    if (d.kind === 'move' && d.changed) {
      // 首次移动时固定整组坐标，避免下次打开后其余画板回到默认位置。
      const changed = responsive ? cells : d.moving.map(([c]) => c);
      responsive = false;
      events.move(Object.fromEntries(changed.map((c) => [c.id, { x: c.x, y: c.y }])));
    }
    if (d.kind === 'mark') events.mark(d.cell.id, d.points);
  };
  function pan(active) {
    space = active;
    stage.classList.toggle('space', space);
  }
  function ghostSlotFree(pos, w, h, ignoreFile) {
    const all = [...cells, ...ghostCells.values()].filter((c) => c.file !== ignoreFile);
    return !all.some(
      (c) =>
        pos.x < c.x + c.w + 24 &&
        pos.x + w + 24 > c.x &&
        pos.y < c.y + c.h + 24 &&
        pos.y + h + 24 > c.y,
    );
  }
  function nextGhostPosition(w, h, ignoreFile) {
    const existing = [...cells, ...ghostCells.values()].filter((c) => c.file !== ignoreFile);
    if (!existing.length) return { x: 0, y: 0 };
    const rightMost = existing.reduce((best, c) => (c.x + c.w > best.x + best.w ? c : best), existing[0]);
    let pos = { x: rightMost.x + rightMost.w + 168, y: rightMost.y };
    for (let i = 0; i < 40 && !ghostSlotFree(pos, w, h, ignoreFile); i++) pos = { x: pos.x + w + 48, y: pos.y };
    return pos;
  }
  function syncGhostBoards(runs) {
    if (!overview || !runs.length) {
      for (const [file, ghost] of ghostCells) {
        if (!runs.length) {
          ghost.el.remove();
          ghostCells.delete(file);
        } else {
          ghost.el.hidden = true;
          ghost.el.classList.remove('generating');
        }
      }
      return;
    }
    const wanted = new Map();
    for (const run of runs) {
      for (const file of run.files) {
        if (!/\.html?$/i.test(file) || cells.some((c) => c.file === file)) continue;
        if (!wanted.has(file)) wanted.set(file, run);
      }
    }
    for (const [file, ghost] of ghostCells) {
      if (!wanted.has(file)) {
        ghost.el.remove();
        ghostCells.delete(file);
      }
    }
    for (const [file, run] of wanted) {
      const [w, h] = run.board?.size || [1920, 1080];
      const title = run.board?.title || file.replace(/\.html?$/i, '');
      let ghost = ghostCells.get(file);
      if (!ghost) {
        let pos = ghostPositions.get(file);
        if (!pos || !ghostSlotFree(pos, w, h, file)) pos = nextGhostPosition(w, h, file);
        ghostPositions.set(file, pos);
        const el = node('div', 'board ghost generating' + (w < 600 ? ' phone' : ''));
        el.dataset.id = file;
        el.dataset.ghost = '1';
        el.style.setProperty('--agent-color', run.actor.color);
        const label = node('div', 'label');
        label.append(
          node('em', '', '新'),
          node('strong', '', title),
          node('small', 'generation-badge', run.label || '正在创建画板'),
          node('span', '', w + ' × ' + h),
        );
        const screen = node('div', 'screen ghost-screen');
        screen.innerHTML =
          '<div class="ghost-skeleton">' +
          '<div class="ghost-bar ghost-nav"></div>' +
          '<div class="ghost-bar ghost-hero"></div>' +
          '<div class="ghost-grid"><div class="ghost-card"></div><div class="ghost-card"></div><div class="ghost-card"></div></div>' +
          '</div>';
        Object.assign(el.style, { width: px(w), height: px(h), left: px(pos.x), top: px(pos.y) });
        el.append(label, screen);
        world.append(el);
        ghost = { id: file, file, title, x: pos.x, y: pos.y, w, h, el, label, ghost: true };
        ghostCells.set(file, ghost);
      } else {
        if (!ghostSlotFree({ x: ghost.x, y: ghost.y }, w, h, file)) {
          const pos = nextGhostPosition(w, h, file);
          ghost.x = pos.x; ghost.y = pos.y;
          ghost.el.style.left = pos.x + 'px'; ghost.el.style.top = pos.y + 'px';
          ghostPositions.set(file, pos);
        }
        ghost.el.hidden = false;
        ghost.el.classList.add('generating');
        ghost.el.style.setProperty('--agent-color', run.actor.color);
        ghost.label.querySelector('strong').textContent = title;
        ghost.label.querySelector('.generation-badge').textContent = run.label || '正在创建画板';
      }
    }
  }
  function findBoardForFile(file) {
    return (
      cells.find((c) => c.file === file) ||
      ghostCells.get(file) ||
      cells.find((c) => !c.el.hidden) ||
      null
    );
  }
  function generations(runs) {
    generationRuns = runs.slice(0, 8);
    syncGhostBoards(generationRuns);
    for (const cell of cells) {
      // 共享资源没有单一元素定位，提示所有受影响的画板。
      const matching = generationRuns.filter((run) =>
        run.files.some((file) => file === cell.file || !/\.html?$/i.test(file)),
      );
      cell.el.classList.toggle('generating', matching.length > 0);
      const lead = matching[0];
      if (lead) cell.el.style.setProperty('--agent-color', lead.actor.color);
      else cell.el.style.removeProperty('--agent-color');
      const badge = cell.el.querySelector('.generation-badge');
      badge.hidden = !matching.length;
      if (lead) {
        badge.textContent =
          matching.length > 1
            ? `${lead.actor.name} 等 ${matching.length} 个 Agent`
            : lead.label || lead.actor.name;
      }
      if (!cell.frame.dataset.ready) continue;
      const ids = new Set(matching.map((run) => run.id));
      for (const id of cell.generationIds || [])
        if (!ids.has(id)) {
          cell.frame.contentWindow?.postMessage({ type: 'generation-clear', runId: id }, cell.origin);
          elementRects.delete(cell.id + ':' + id);
        }
      cell.generationIds = ids;
      for (const run of matching) {
        const targets = run.targets.filter((target) => target.file === cell.file);
        cell.frame.contentWindow?.postMessage(
          {
            type: 'generation',
            runId: run.id,
            at: run.at,
            color: run.actor.color,
            agentName: run.actor.name,
            action: run.action,
            committed: run.committed,
            ttlMs: run.ttl_ms,
            targets,
            board: !targets.length,
          },
          cell.origin,
        );
      }
    }
    const activeSet = new Set(cells);
    for (const cell of retained.values()) {
      if (activeSet.has(cell)) continue;
      cell.el.classList.remove('generating');
      cell.el.style.removeProperty('--agent-color');
      const badge = cell.el.querySelector('.generation-badge');
      if (badge) badge.hidden = true;
      if (cell.generationIds?.size) {
        cell.frame.contentWindow?.postMessage({ type: 'generation-clear' }, cell.origin);
        for (const id of cell.generationIds) elementRects.delete(cell.id + ':' + id);
        cell.generationIds = new Set();
      }
    }
    cursors.sync(
      generationRuns,
      findBoardForFile,
      (boardId, runId) => elementRects.get(boardId + ':' + runId) || null,
    );
    camera();
  }
  function setGenerationRects(boardId, runId, rects) {
    const key = boardId + ':' + runId;
    if (Array.isArray(rects) && rects.length) elementRects.set(key, rects[0]);
    else elementRects.delete(key);
    cursors.refreshTargets();
  }
  function focusBoard(fileOrId) {
    const target =
      cells.find((c) => c.id === fileOrId || c.file === fileOrId) || ghostCells.get(fileOrId);
    if (!target) return false;
    automatic = false;
    const top = overview ? 102 : 90,
      bottom = 105;
    const leftInset = parseFloat(getComputedStyle(document.body).getPropertyValue('--layers')) || 0;
    const availWidth = Math.max(64, stage.clientWidth - leftInset);
    const height = Math.max(90, stage.clientHeight - top - bottom);
    const width = Math.max(64, availWidth - 64);
    z = Math.min(width / target.w, height / target.h, 0.92);
    x = leftInset + (availWidth - target.w * z) / 2 - target.x * z;
    y = top + (height - target.h * z) / 2 - target.y * z;
    camera();
    return true;
  }
  function clearGeneration() {
    generations([]);
    for (const ghost of ghostCells.values()) ghost.el.remove();
    ghostCells.clear();
    elementRects.clear();
    cursors.clear();
    // 隐藏的画板也可能持有高亮；切换回来时不能恢复旧批次。
    for (const cell of retained.values()) {
      cell.frame.contentWindow?.postMessage({ type: 'generation-clear' }, cell.origin);
      cell.el.classList.remove('generating');
      cell.el.style.removeProperty('--agent-color');
      cell.el.querySelector('.generation-badge').hidden = true;
      cell.generationIds = new Set();
    }
  }
  window.addEventListener('blur', () => pan(false));
  new ResizeObserver(() => {
    if (automatic) fit();
  }).observe(stage);
  return {
    render,
    mode,
    generations,
    setGenerationRects,
    setElementLinkRects,
    setSelectorRects,
    setCursorsHidden: (hidden) => cursors.setHidden(hidden),
    setDimmedBoard: (boardId) => cursors.setDimmedBoard(boardId),
    focusBoard,
    clearGeneration,
    pan,
    notes,
    fit,
    remember,
    select,
    selectedIds: () => [...selected],
    wheel,
    zoom,
    scale: () => z,
    cells: () => cells,
    busy: () => !!drag,
  };
}
