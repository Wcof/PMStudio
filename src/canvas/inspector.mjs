// 元素属性直接写入预览并自动提交。无需先保存再选择下一个元素。
export function inspectElement(cell, info, { section, el, button, save, close, note, status, syncStudio, tokens = [] }) {
  const post = (message) => cell.frame.contentWindow?.postMessage(message, cell.origin);
  const feedback = button('添加反馈', () => note(cell.id, [], info.text || '', info.selector || null));
  const kind = /^h[1-6]$/.test(info.tag) ? '标题' : info.text ? '文字' : '图层';
  const caption = el('strong', cell.title + ' · ' + kind);
  caption.className = 'element-name';
  section.append(caption);
  const override = !Number.isInteger(info.offset);
  const effectiveOverrideSel = info.overrideSelector || info.selector;
  if ((override && !effectiveOverrideSel) || info.file !== cell.file || !info.geometry) {
    section.append(el('p', '无法唯一定位原稿。可选择外层容器调整布局，或添加反馈。'), feedback);
    post({ type: 'reset' });
    return;
  }
  const { offset, tag, template } = info;
  const selector = override ? effectiveOverrideSel : info.selector;
  const key = override ? 'selector:' + selector : 'offset:' + offset;
  if (override) section.append(el('p', '脚本生成的元素：可移动、缩放和修改样式；文字请在源码中调整。'));
  let hash = info.hash,
    baselineText = info.text,
    baselineStyle = { ...(info.originalStyle || {}) },
    draft = info.draft,
    rect = info.geometry,
    revision = 0,
    waiting = false,
    saving = false,
    disposed = false,
    timer = null,
    selectAfter = null;
  const edited = new Set();
  const changed = () =>
    waiting || saving || draft.text !== undefined || Object.keys(draft.style).length > 0;
  const fields = new Map();
  const controls = el('div');
  controls.className = 'properties';
  const heading = (text) => { const title = el('div', text); title.className = 'property-heading'; return title; };
  function syncControls() {
    const pending = changed();
    feedback.disabled = pending;
    for (const id of ['device', 'page']) document.getElementById(id).disabled = pending;
    for (const input of section.querySelectorAll('input,textarea,select'))
      input.disabled = saving || waiting;
    syncStudio();
  }
  function preview(change) {
    clearTimeout(timer);
    timer = null;
    waiting = true;
    syncControls();
    post({ type: 'preview', offset, selector, ...change, revision: ++revision });
  }
  function schedule() {
    clearTimeout(timer);
    timer = null;
    if (disposed || saving || waiting || !changed()) return;
    timer = setTimeout(commit, 300);
  }
  async function commit() {
    timer = null;
    if (disposed || saving || waiting || !changed()) return;
    if (![...edited].every((input) => input.reportValidity())) return;
    if (text && draft.text !== undefined && !text.reportValidity()) return;
    const beforeFields = {};
    if (!override) {
      if (draft.text !== undefined) beforeFields.text = baselineText;
      if (draft.style && Object.keys(draft.style).length > 0) {
        beforeFields.style = {};
        for (const k of Object.keys(draft.style)) {
          const kLower = k.toLowerCase();
          beforeFields.style[kLower] = Object.hasOwn(baselineStyle, kLower) ? baselineStyle[kLower] : null;
        }
      }
    }
    const payload = override
      ? {
          action: 'override',
          file: cell.file,
          selector,
          path: info.path,
          hash,
          style: draft.style,
          selectAfterPath: Array.isArray(selectAfter) ? selectAfter : null,
          autosave: true,
        }
      : {
          action: 'edit',
          file: cell.file,
          offset,
          selector,
          path: info.path,
          hash,
          tag,
          template,
          before: baselineText,
          before_fields: beforeFields,
          text: draft.text,
          style: draft.style,
          selectAfterPath: Array.isArray(selectAfter) ? selectAfter : null,
          autosave: true,
        };
    saving = true;
    syncControls();
    const response = await save(payload);
    saving = false;
    if (!response || disposed) {
      syncControls();
      return;
    }
    hash = response.hashes[cell.file];
    if (!override && payload.text !== undefined) baselineText = payload.text;
    if (!override && payload.style) {
      for (const [k, v] of Object.entries(payload.style)) {
        const kLower = k.toLowerCase();
        if (v === null) delete baselineStyle[kLower];
        else baselineStyle[kLower] = v;
      }
    }
    draft = { style: {} };
    syncControls();
    selectAfter = null;
    if (changed()) schedule();
  }
  function flush(target) {
    if (Number.isInteger(target) || Array.isArray(target)) selectAfter = target;
    clearTimeout(timer);
    timer = null;
    if (!changed()) {
      if (selectAfter !== null) {
        post(
          Array.isArray(selectAfter)
            ? { type: 'select', path: selectAfter }
            : { type: 'select', offset: selectAfter },
        );
        selectAfter = null;
      }
      return;
    }
    if (waiting || saving) return;
    commit();
  }
  function field(group, name, key, value, type, min, max, onInput) {
    const label = el('label', name),
      input = el('input');
    input.type = type;
    if (type === 'number') {
      input.min = min;
      input.max = max;
      input.step = 'any';
      input.required = true;
    }
    input.value = value ?? '#ffffff';
    if (value === null) {
      input.title = '透明';
      input.className = 'transparent';
    }
    input.oninput = () => {
      input.classList.remove('transparent');
      input.removeAttribute('title');
      edited.add(input);
      if (input.validity.valid) onInput(input.value);
    };
    label.append(input);
    group.append(label);
    fields.set(key, input);
  }
  if (info.movable) {
    for (const [key, name] of [
      ['x', 'X'],
      ['y', 'Y'],
      ['width', '宽度'],
      ['height', '高度'],
    ]) {
      const size = key === 'width' || key === 'height';
      field(controls, name, key, rect[key], 'number', size ? 1 : -99999, size ? 16000 : 99999, (value) => {
        preview({ geometry: { [key]: Number(value) } });
      });
    }
  } else section.append(el('p', '此元素暂不支持拖动，可继续修改可用属性或添加反馈。'));
  section.append(heading('位置与尺寸'), controls);
  let text;
  if (info.text) {
    text = el('textarea');
    text.setAttribute('aria-label', '文字内容');
    text.maxLength = 4000;
    text.required = true;
    text.oninput = () => preview({ text: text.value });
    section.append(heading('文字内容'), text);
  }
  const styles = el('div');
  styles.className = 'properties';
  for (const [name, key, initial, min, max] of [
    ['字号', 'font-size', info.font, 6, 299],
    ['字重', 'font-weight', info.weight, 100, 999],
    ['文字色', 'color', info.color],
    ['背景色', 'background-color', info.background],
    ['圆角', 'border-radius', info.radius, 0, 999],
    ['内边距', 'padding', info.padding, 0, 999],
    ['不透明度', 'opacity', info.opacity, 0, 1],
    ['旋转', 'rotate', info.rotation, -360, 360],
  ]) {
    const color = min === undefined;
    field(styles, name, key, initial, color ? 'color' : 'number', min, max, (value) => {
      preview({
        style: {
          [key]:
            value + (color || ['font-weight', 'opacity'].includes(key) ? '' : key === 'rotate' ? 'deg' : 'px'),
        },
      });
    });
  }
  const alignLabel = el('label', '文字对齐'),
    align = el('select');
  for (const [key, name] of [
    ['', '保持原样'],
    ['left', '左对齐'],
    ['center', '居中'],
    ['right', '右对齐'],
  ])
    align.add(new Option(name, key));
  align.onchange = () => preview({ style: { 'text-align': align.value } });
  alignLabel.append(align);
  const actions = el('div');
  actions.className = 'edit-actions';
  const hint = el('span', '修改会自动保存');
  hint.className = 'auto-save';
  actions.append(hint, button('完成', close));
  const ungroup = info.group ? button('解组', () => {
    const payload = { action: 'ungroup', file: cell.file, hash };
    if (Number.isInteger(offset)) { payload.offset = offset; payload.tag = tag; }
    else payload.selector = selector;
    save(payload);
  }) : null;
  const duplicate = button('复制元素', () => {
    if (changed()) return status('请等待自动保存完成');
    save({ action: 'duplicate', file: cell.file, offset, tag, hash });
  });
  if (override || template) duplicate.disabled = true;
  const remove = button('删除元素', () => {
    if (saving) return status('正在保存，请稍后重试');
    disposed = true;
    clearTimeout(timer);
    timer = null;
    post({ type: 'reset', offset, selector });
    if (!override) save({ action: 'delete', file: cell.file, hash, offset, tag });
    else save({ action: 'deleteOverride', file: cell.file, hash, selector });
  });
  const layout = el('div');
  layout.className = 'layout-properties';
  const directionLabel = el('label', '自动布局'), direction = el('select');
  direction.setAttribute('aria-label', '自动布局');
  for (const [value, name] of [['keep','保持原布局'],['row','横向'],['column','纵向']]) direction.add(new Option(name, value));
  direction.value = info.layout === 'flex' ? info.direction : 'keep';
  direction.onchange = () => { if (direction.value !== 'keep') preview({style:{display:'flex','flex-direction':direction.value}}); };
  directionLabel.append(direction);
  layout.append(directionLabel);
  const gaps = el('div'); gaps.className = 'properties';
  field(gaps, '间距', 'gap', info.gap, 'number', 0, 999, value => preview({style:{gap:value+'px'}}));
  layout.append(gaps);
  for (const [key, label, initial, options] of [
    ['align-items','交叉轴对齐',info.alignItems,[['flex-start','起点'],['center','居中'],['flex-end','终点'],['stretch','拉伸']]],
    ['justify-content','主轴分布',info.justifyContent,[['flex-start','起点'],['center','居中'],['flex-end','终点'],['space-between','两端分布']]],
  ]) {
    const row = el('label',label), select = el('select');
    select.add(new Option('保持原样',''));
    for (const [value,text] of options) select.add(new Option(text,value));
    select.value = options.some(([value]) => value === initial) ? initial : '';
    select.onchange = () => { if(select.value) preview({style:{[key]:select.value}}); };
    row.append(select); layout.append(row);
  }
  section.append(heading('外观与排版'), styles, alignLabel, heading('布局'), layout);

  // ── 进阶属性：自由定位、锁定、尺寸模式、边框、阴影、Token 色块与图片替换 ──
  const advanced = el('div');
  advanced.className = 'properties advanced-properties';
  const absBtn = button('自由定位', () => post({ type: 'absolute-request' }));
  absBtn.title = '脱离流式布局：按当前位置写入绝对定位，不移动其他元素';
  advanced.append(absBtn);
  const lockBtn = button(info.locked ? '解除锁定' : '锁定防误改', () => {
    const lockChange = { action: 'edit', file: cell.file, hash, style: { '--pm-locked': info.locked ? '0' : '1' } };
    if (info.locked && !Number.isInteger(info.offset)) lockChange.selector = selector;
    else Object.assign(lockChange, Number.isInteger(info.offset) ? { offset, tag } : { selector });
    save(lockChange);
  });
  advanced.append(lockBtn);
  const sizeMode = el('select');
  sizeMode.setAttribute('aria-label', '尺寸模式');
  for (const [v, n] of [['', '尺寸模式'], ['100%', '宽度 100%'], ['fit-content', '宽度 fit-content']]) sizeMode.add(new Option(n, v));
  sizeMode.onchange = () => { if (sizeMode.value) preview({ style: { width: sizeMode.value } }); };
  advanced.append(sizeMode);
  const border = el('select');
  border.setAttribute('aria-label', '边框');
  border.add(new Option('边框样式', ''));
  for (const v of ['none', '1px solid #cbd5e1', '1px solid #2f6bff', '2px solid #0f172a']) border.add(new Option(v, v));
  border.onchange = () => { if (border.value) preview({ style: { border: border.value } }); };
  advanced.append(border);
  const sideDetails = document.createElement('details');
  sideDetails.className = 'advanced-sides';
  const sideSummary = document.createElement('summary');
  sideSummary.textContent = '独立四边内边距与圆角';
  sideDetails.append(sideSummary);
  const sides = el('div');
  sides.className = 'properties';
  const sideValues = {
    'padding-top': info.paddingTop,
    'padding-right': info.paddingRight,
    'padding-bottom': info.paddingBottom,
    'padding-left': info.paddingLeft,
  };
  for (const [key, label] of [['padding-top', '上内边距'], ['padding-right', '右内边距'], ['padding-bottom', '下内边距'], ['padding-left', '左内边距']])
    field(sides, label, key, sideValues[key] ?? '', 'number', 0, 999, (value) => preview({ style: { [key]: value + 'px' } }));
  const corners = el('div');
  corners.className = 'properties';
  const cornerValues = {
    'border-top-left-radius': info.radiusTopLeft,
    'border-top-right-radius': info.radiusTopRight,
    'border-bottom-right-radius': info.radiusBottomRight,
    'border-bottom-left-radius': info.radiusBottomLeft,
  };
  for (const [key, label] of [['border-top-left-radius', '左上圆角'], ['border-top-right-radius', '右上圆角'], ['border-bottom-right-radius', '右下圆角'], ['border-bottom-left-radius', '左下圆角']])
    field(corners, label, key, cornerValues[key] ?? '', 'number', 0, 999, (value) => preview({ style: { [key]: value + 'px' } }));
  sideDetails.append(sides, corners);
  advanced.append(sideDetails);
  for (const [i, shadow] of ['none', '0 1px 3px rgba(0,0,0,0.1)', '0 4px 12px rgba(0,0,0,0.15)', '0 12px 32px rgba(0,0,0,0.2)'].entries()) {
    const b = button('阴影 ' + (i + 1), () => preview({ style: { 'box-shadow': shadow } }));
    b.title = shadow;
    advanced.append(b);
  }
  const tokenTarget = document.createElement('select');
  tokenTarget.setAttribute('aria-label', 'Token 作用目标');
  for (const [value, name] of [['color', '文字色'], ['background-color', '背景色'], ['border-color', '边框色']])
    tokenTarget.add(new Option(name, value));
  advanced.append(tokenTarget);
  for (const token of tokens.filter((t) => t.category === 'color').slice(0, 12)) {
    const sw = document.createElement('button');
    sw.type = 'button';
    sw.className = 'token-swatch';
    sw.title = token.value;
    const dot = document.createElement('span');
    dot.className = 'token-dot';
    dot.style.background = token.value;
    const nm = document.createElement('span');
    nm.className = 'token-name';
    nm.textContent = token.name;
    sw.append(dot, nm);
    sw.onclick = () => preview({ style: { [tokenTarget.value]: 'var(' + token.name + ')' } });
    advanced.append(sw);
  }
  if (info.tag === 'img') {
    const replace = document.createElement('input');
    replace.type = 'file';
    replace.accept = 'image/png,image/jpeg,image/webp,image/gif,image/avif';
    replace.setAttribute('aria-label', '替换图片');
    replace.onchange = async () => {
      const file = replace.files?.[0];
      if (!file) return;
      const data = await new Promise((resolve, reject) => {
        const fr = new FileReader();
        fr.onload = () => resolve(String(fr.result));
        fr.onerror = () => reject(fr.error);
        fr.readAsDataURL(file);
      });
      const uploaded = await (await fetch('/upload', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ name: file.name, data }) })).json();
      if (uploaded.path) save({ action: 'edit', file: cell.file, hash, offset, tag, attrs: { src: uploaded.path, alt: file.name } });
      else status(uploaded.error || '上传失败');
    };
    advanced.append(replace);
  }
  section.append(heading('进阶'), advanced, heading('操作'), feedback, duplicate, remove, ...(ungroup ? [ungroup] : []), actions);
  function update(next) {
    if ((waiting || next.revision !== undefined) && next.revision !== revision) return;
    if (!next.draft || !next.geometry || next.hash !== hash) return;
    waiting = false;
    draft = next.draft;
    rect = next.geometry;
    for (const key of ['x', 'y', 'width', 'height']) {
      const input = fields.get(key);
      if (input && document.activeElement !== input) input.value = rect[key];
    }
    if (text && document.activeElement !== text) text.value = draft.text ?? baselineText;
    syncControls();
    if (changed()) {
      if (selectAfter !== null) commit();
      else schedule();
    }
  }
  update(info);
  return {
    cell,
    offset,
    tag,
    template,
    selector,
    path: info.path,
    key,
    changed,
    update,
    flush,
    geometry: () => ({ ...rect }),
    cancelDraft() {
      disposed = true;
      clearTimeout(timer);
      timer = null;
      waiting = false;
      draft = { style: {} };
      post({ type: 'reset', offset, selector });
    },
    reset() {
      disposed = true;
      clearTimeout(timer);
      post({ type: 'reset', offset, selector });
    },
  };
}
