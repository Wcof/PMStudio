// 屏幕空间多 Agent 光标层 + 幽灵绘制框 + 点击波纹（独立于 #world 缩放，始终保持 1:1 清晰度）。
const REDUCED_MOTION = () => window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;

const ACTION_ICONS = {
  inspect: '<circle cx="6" cy="6" r="3.4" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M8.6 8.6L11 11" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>',
  create: '<path d="M6 2.5v7M2.5 6h7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>',
  edit_text: '<path d="M3 3h6M6 3v6M4.5 9h3" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>',
  edit_style: '<circle cx="6" cy="6" r="2.2" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M6 1.8v1.4M6 8.8v1.4M1.8 6h1.4M8.8 6h1.4" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>',
  layout: '<rect x="2.2" y="2.2" width="3" height="7.6" rx="0.8" fill="none" stroke="currentColor" stroke-width="1.3"/><rect x="6.8" y="2.2" width="3" height="4.6" rx="0.8" fill="none" stroke="currentColor" stroke-width="1.3"/>',
  delete: '<path d="M3.2 3.2l5.6 5.6M8.8 3.2l-5.6 5.6" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>',
};

function createCursorNode(run) {
  const el = document.createElement('div');
  el.className = 'agent-cursor';
  el.dataset.runId = run.id;
  el.dataset.action = run.action || 'update';
  el.style.setProperty('--agent-color', run.actor.color);
  el.innerHTML =
    '<div class="agent-cursor-ripple" aria-hidden="true"></div>' +
    '<svg class="agent-cursor-pointer" width="20" height="22" viewBox="0 0 20 22" fill="none" aria-hidden="true">' +
    '<path d="M2.2 1.8L17.4 10.6L10.4 12.4L7.2 19.2L2.2 1.8Z" fill="var(--agent-color)" stroke="#ffffff" stroke-width="1.7" stroke-linejoin="round"/>' +
    '</svg>' +
    '<div class="agent-cursor-pill">' +
    '<svg class="agent-cursor-action" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"></svg>' +
    '<strong class="agent-cursor-name"></strong>' +
    '<span class="agent-cursor-label"></span>' +
    '</div>';
  return el;
}

function createGhostBoxNode(run) {
  const box = document.createElement('div');
  box.className = 'agent-ghost-box';
  box.dataset.runId = run.id;
  box.style.setProperty('--agent-color', run.actor.color);
  const dim = document.createElement('span');
  dim.className = 'agent-ghost-dim';
  box.append(dim);
  return box;
}

export function createCursorLayer(stage) {
  const layer = document.createElement('div');
  layer.id = 'cursor-layer';
  layer.className = 'cursor-layer';
  layer.setAttribute('aria-hidden', 'true');
  stage.append(layer);

  const items = new Map(); // runId -> state
  const ghostBoxes = new Map(); // runId -> { el, file, bounds, color }
  let camera = { x: 0, y: 0, z: 1 };
  let cellLookup = () => null;
  let rectLookup = () => null;
  let dimmedBoardId = null;
  let hidden = false;
  let raf = 0;

  function worldToScreen(wx, wy) {
    return [camera.x + wx * camera.z, camera.y + wy * camera.z];
  }

  function resolveWorldTarget(run, index) {
    const file = run.targets?.[0]?.file || run.files.find((f) => /\.html?$/i.test(f)) || run.files[0];
    const cell = cellLookup(file);
    if (!cell) return null;

    if (run.bounds && ['create', 'layout', 'update'].includes(run.action)) {
      return {
        boardId: cell.id,
        file: cell.file,
        wx: cell.x + run.bounds.x + run.bounds.width,
        wy: cell.y + run.bounds.y + run.bounds.height,
        ghostBounds: {
          wx: cell.x + run.bounds.x,
          wy: cell.y + run.bounds.y,
          w: run.bounds.width,
          h: run.bounds.height,
        },
      };
    }

    const elemRect = rectLookup(cell.id, run.id);
    if (elemRect) {
      return {
        boardId: cell.id,
        file: cell.file,
        wx: cell.x + elemRect.left + Math.min(elemRect.width * 0.22, 28),
        wy: cell.y + elemRect.top + Math.min(elemRect.height * 0.3, 22),
        ghostBounds: null,
      };
    }

    // 仅画板级或幽灵画板阶段：按索引错开停靠点，避免多 Agent 重叠。
    const offset = (index % 4) * 56;
    return {
      boardId: cell.id,
      file: cell.file,
      wx: cell.x + Math.min(cell.w * 0.28 + offset, cell.w - 80),
      wy: cell.y + Math.min(cell.h * 0.24 + (index % 3) * 44, cell.h - 60),
      ghostBounds: null,
    };
  }

  function renderGhostBoxes() {
    for (const [id, item] of items) {
      const target = item.target;
      const show = !hidden && target?.ghostBounds && dimmedBoardId !== target.boardId;
      let box = ghostBoxes.get(id);
      if (!show) {
        if (box) {
          box.remove();
          ghostBoxes.delete(id);
        }
        continue;
      }
      if (!box) {
        box = createGhostBoxNode(item.run);
        layer.prepend(box);
        ghostBoxes.set(id, box);
      }
      box.style.setProperty('--agent-color', item.run.actor.color);
      const [sx, sy] = worldToScreen(target.ghostBounds.wx, target.ghostBounds.wy);
      const sw = Math.max(8, target.ghostBounds.w * camera.z);
      const sh = Math.max(8, target.ghostBounds.h * camera.z);
      box.style.transform = `translate3d(${sx.toFixed(1)}px, ${sy.toFixed(1)}px, 0)`;
      box.style.width = `${sw.toFixed(1)}px`;
      box.style.height = `${sh.toFixed(1)}px`;
      box.firstElementChild.textContent = `${target.ghostBounds.w} × ${target.ghostBounds.h}`;
    }
  }

  function applyPositions(immediate = false) {
    let moving = false;
    const reduced = REDUCED_MOTION();
    for (const item of items.values()) {
      if (!item.target || hidden) {
        item.el.hidden = true;
        continue;
      }
      item.el.hidden = false;
      item.el.classList.toggle('dimmed', dimmedBoardId !== null && dimmedBoardId === item.target.boardId);
      if (immediate || reduced || !item.positioned) {
        item.wx = item.target.wx;
        item.wy = item.target.wy;
        item.positioned = true;
      } else {
        const dx = item.target.wx - item.wx;
        const dy = item.target.wy - item.wy;
        if (Math.hypot(dx * camera.z, dy * camera.z) < 0.75) {
          item.wx = item.target.wx;
          item.wy = item.target.wy;
        } else {
          item.wx += dx * 0.22;
          item.wy += dy * 0.22;
          moving = true;
        }
      }
      const [sx, sy] = worldToScreen(item.wx, item.wy);
      item.el.style.transform = `translate3d(${sx.toFixed(1)}px, ${sy.toFixed(1)}px, 0)`;
    }
    renderGhostBoxes();
    if (moving && !raf) {
      raf = requestAnimationFrame(() => {
        raf = 0;
        applyPositions(false);
      });
    }
  }

  function pulseRipple(el) {
    if (REDUCED_MOTION()) return;
    const ripple = el.querySelector('.agent-cursor-ripple');
    if (!ripple) return;
    ripple.classList.remove('active');
    void ripple.offsetWidth;
    ripple.classList.add('active');
  }

  function sync(runs, lookupCell, lookupRect) {
    cellLookup = lookupCell;
    rectLookup = lookupRect;
    const activeIds = new Set(runs.map((r) => r.id));

    for (const [id, item] of items) {
      if (!activeIds.has(id)) {
        item.el.classList.add('leaving');
        const dying = item.el;
        items.delete(id);
        ghostBoxes.get(id)?.remove();
        ghostBoxes.delete(id);
        setTimeout(() => dying.remove(), REDUCED_MOTION() ? 0 : 220);
      }
    }

    runs.forEach((run, index) => {
      let item = items.get(run.id);
      const isNew = !item;
      if (!item) {
        const el = createCursorNode(run);
        layer.append(el);
        item = { el, run, wx: 0, wy: 0, positioned: false, lastAt: 0, target: null };
        items.set(run.id, item);
      }
      const updated = run.at !== item.lastAt;
      item.run = run;
      item.lastAt = run.at;
      item.el.style.setProperty('--agent-color', run.actor.color);
      item.el.dataset.action = run.action || 'update';
      item.el.classList.remove('leaving');

      const iconSvg = item.el.querySelector('.agent-cursor-action');
      const iconPath = ACTION_ICONS[run.action];
      if (iconPath) {
        iconSvg.innerHTML = iconPath;
        iconSvg.hidden = false;
      } else {
        iconSvg.innerHTML = '';
        iconSvg.hidden = true;
      }
      const nameEl = item.el.querySelector('.agent-cursor-name');
      const labelEl = item.el.querySelector('.agent-cursor-label');
      nameEl.textContent = run.actor.name;
      const cleanLabel = run.label && run.label !== run.actor.name ? run.label : '';
      labelEl.textContent = cleanLabel ? ' · ' + cleanLabel : '';
      labelEl.hidden = !cleanLabel;

      item.target = resolveWorldTarget(run, index);
      if (isNew && item.target) {
        // 首次出现从轻微偏移滑入，带出自然入场感
        item.wx = item.target.wx - 24 / Math.max(camera.z, 0.2);
        item.wy = item.target.wy - 18 / Math.max(camera.z, 0.2);
        item.positioned = true;
      }
      if (updated && run.committed) pulseRipple(item.el);
    });

    applyPositions(false);
  }

  function project(nextCamera) {
    camera = nextCamera;
    applyPositions(false);
  }

  function refreshTargets() {
    let i = 0;
    for (const item of items.values()) {
      item.target = resolveWorldTarget(item.run, i++);
    }
    applyPositions(false);
  }

  function setHidden(value) {
    hidden = Boolean(value);
    layer.hidden = hidden;
    applyPositions(true);
  }

  function setDimmedBoard(boardId) {
    dimmedBoardId = boardId || null;
    applyPositions(false);
  }

  function clear() {
    if (raf) {
      cancelAnimationFrame(raf);
      raf = 0;
    }
    for (const item of items.values()) item.el.remove();
    items.clear();
    for (const box of ghostBoxes.values()) box.remove();
    ghostBoxes.clear();
  }

  return { sync, project, refreshTargets, setHidden, setDimmedBoard, clear };
}
