import { digest, ensure, validGotoTarget } from './catalog.mjs';

const raw = new Set(['script', 'style', 'textarea', 'title', 'noscript', 'template', 'iframe', 'xmp']);
const voidTags = new Set([
  'area',
  'base',
  'br',
  'col',
  'embed',
  'hr',
  'img',
  'input',
  'link',
  'meta',
  'param',
  'source',
  'track',
  'wbr',
]);
const escape = (text) => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
const escapeAttr = (text) => escape(text).replaceAll('"', '&quot;');
const entities = { amp: '&', quot: '"', apos: "'", lt: '<', gt: '>', nbsp: '\u00a0' };

export function codedError(code, message) {
  const err = new Error(`${code}：${message}`);
  err.code = code;
  return err;
}

function lockError(message = '目标元素或其子元素已锁定，禁止修改') {
  return codedError('ELEMENT_LOCKED', message);
}

function visibleText(value) {
  return value.replace(/&(amp|quot|apos|lt|gt|nbsp|#\d+|#[xX][a-fA-F\d]+);/g, (rawEntity, name) => {
    if (Object.hasOwn(entities, name)) return entities[name];
    const code = name[1].toLowerCase() === 'x' ? parseInt(name.slice(2), 16) : Number(name.slice(1));
    return code <= 0x10ffff ? String.fromCodePoint(code) : rawEntity;
  });
}

export function parseAttributes(openTag) {
  const attrs = {};
  for (const attr of openTag.matchAll(/\s+([^\s=/>]+)(?:\s*=\s*("[^"]*"|'[^']*'|[^\s>]+))?/g)) {
    const key = attr[1].toLowerCase();
    const rawVal = attr[2];
    attrs[key] =
      rawVal === undefined ? '' : visibleText(rawVal.replace(/^['"]|['"]$/g, '')).slice(0, 4000);
  }
  return attrs;
}

export function parseInlineStyleMap(openTag) {
  const map = new Map();
  const attrs = parseAttributes(openTag);
  if (typeof attrs.style !== 'string' || !attrs.style.trim()) return map;
  for (const part of attrs.style.split(';')) {
    const at = part.indexOf(':');
    if (at < 0) continue;
    const key = part.slice(0, at).trim().toLowerCase();
    const val = part
      .slice(at + 1)
      .replace(/\s*!important\s*$/i, '')
      .trim();
    if (key) map.set(key, val);
  }
  return map;
}

// 在预览里标记原始标签偏移。保存时只修改明确命中的片段，保留其他字节。
function tags(html, onStyle, templates = false) {
  const found = [];
  const token = /<!--[\s\S]*?(?:-->|$)|<([a-z][\w:-]*)(?=[\s/>])(?:[^<>"']|"[^"]*"|'[^']*')*>/gi;
  for (let m; (m = token.exec(html)); ) {
    if (!m[1]) continue;
    const name = m[1].toLowerCase();
    if (raw.has(name)) {
      const openTag = m[0];
      const end = new RegExp('</' + name + '\\s*>', 'ig');
      end.lastIndex = token.lastIndex;
      const close = end.exec(html);
      if (!close) break;
      if (name === 'style' && !/\bdata-pm-overrides\b/i.test(openTag)) {
        onStyle?.(html.slice(token.lastIndex, close.index), token.lastIndex);
      }
      // 只标记整行追加的单引号 HTML 常量。跳过插值、转义、拼接和不完整的片段。
      if (templates && name === 'script') {
        const script = html.slice(token.lastIndex, close.index);
        for (const row of script.matchAll(
          /^[ \t]*[a-z_$][\w$]*[ \t]*\+=[ \t]*'(<[^'\\\r\n]+>)';[ \t]*\r?$/gim,
        )) {
          const base = token.lastIndex + row.index + row[0].indexOf('<');
          for (const item of tags(row[1])) {
            if (!row[1].includes('</' + item.name + '>', item.end)) continue;
            found.push({ ...item, start: base + item.start, end: base + item.end, template: true });
          }
        }
      }
      token.lastIndex = end.lastIndex;
    } else if (!['html', 'head', 'meta', 'link', 'base', 'body'].includes(name)) {
      found.push({ name, tag: m[0], start: m.index, end: token.lastIndex });
    }
  }
  return found;
}

function findClose(html, item) {
  if (voidTags.has(item.name) || /\/\s*>$/.test(item.tag)) {
    return { closeStart: item.end, closeEnd: item.end, isVoid: true };
  }
  const token = new RegExp(
    '<(/?)' + item.name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '(?=[\\s/>])(?:[^<>"\']|"[^"]*"|\'[^\']*\')*>',
    'gi',
  );
  token.lastIndex = item.end;
  let depth = 1;
  for (let match; (match = token.exec(html)); ) {
    if (match[1]) depth--;
    else if (!/\/\s*>$/.test(match[0])) depth++;
    if (depth === 0) return { closeStart: match.index, closeEnd: token.lastIndex, isVoid: false };
  }
  return { closeStart: html.length, closeEnd: html.length, isVoid: false, unclosed: true };
}

function bodyChildIndex(html) {
  const hasHead = /<head(?:\s|>|\/)/i.test(html);
  const bodyAt = html.search(/<body(?:\s|>|\/)/i);
  const headAt = html.search(/<head(?:\s|>|\/)/i);
  return hasHead && (bodyAt < 0 || headAt < bodyAt) ? 1 : 0;
}

// 构建静态元素树（含闭合位置、父子关系、唯一 CSS 选择器与 DOM 路径），不执行脚本。
export function scanElements(html, templates = false) {
  const items = tags(html, null, templates);
  const nodes = [];
  const stack = [];
  const idCounts = new Map();
  const rootChildren = [];
  const bodyIdx = bodyChildIndex(html);

  for (const item of items) {
    while (
      stack.length &&
      (stack.at(-1).closeStart <= item.start || stack.at(-1).template !== !!item.template)
    ) {
      stack.pop();
    }
    const closed = findClose(html, item);
    const attrs = parseAttributes(item.tag);
    if (attrs.id) idCounts.set(attrs.id, (idCounts.get(attrs.id) || 0) + 1);
    const tail = html.slice(item.end, closed.closeStart);
    const hasChildTag = /<[a-z!/]/i.test(tail);
    const text = !closed.isVoid && !hasChildTag ? visibleText(tail.trim()) || null : null;
    const parent = stack.at(-1) || null;
    const node = {
      ...item,
      template: !!item.template,
      closeStart: closed.closeStart,
      closeEnd: closed.closeEnd,
      isVoid: closed.isVoid,
      unclosed: !!closed.unclosed,
      attrs,
      text,
      parent,
      depth: stack.length,
      children: [],
      path: null,
      selector: null,
    };
    if (parent) parent.children.push(node);
    else if (!node.template) rootChildren.push(node);
    nodes.push(node);
    if (!closed.isVoid && !closed.unclosed) stack.push(node);
  }

  function assignPaths(list, parentPath, parentChain) {
    const typeSeen = new Map();
    list.forEach((node, index) => {
      const nth = (typeSeen.get(node.name) || 0) + 1;
      typeSeen.set(node.name, nth);
      node.path = [...parentPath, index];
      const part = node.name + ':nth-of-type(' + nth + ')';
      const chain = [...parentChain, part];
      node.nthOfType = nth;
      node.structuralSelector = 'body > ' + chain.join(' > ');
      const id = node.attrs.id;
      node.selector =
        id && /^[a-zA-Z][\w-]*$/.test(id) && idCounts.get(id) === 1
          ? '#' + id
          : node.structuralSelector;
      assignPaths(node.children, node.path, chain);
    });
  }
  assignPaths(rootChildren, [bodyIdx], []);
  return nodes;
}

// 解析 <style data-pm-overrides> 覆盖声明表
export function parseOverridesMap(html) {
  const tag = /<style\b[^>]*data-pm-overrides[^>]*>([\s\S]*?)<\/style>/i;
  const existing = html.match(tag);
  const rules = new Map();
  if (!existing) return rules;
  for (const rule of existing[1].matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const declarations = new Map();
    for (const part of rule[2].split(';')) {
      const at = part.indexOf(':');
      if (at < 0) continue;
      declarations.set(
        part.slice(0, at).trim().toLowerCase(),
        part
          .slice(at + 1)
          .replace(/\s*!important\s*$/i, '')
          .trim(),
      );
    }
    rules.set(rule[1].trim(), declarations);
  }
  return rules;
}

// 静态判定节点有效锁定状态：沿祖先链找最近显式 --pm-locked，'0' 可显式解锁子元素（与浏览器 CSS 变量继承完全一致）。
export function effectiveLockedNode(node, overrideMap = new Map()) {
  if (!node || node.template) return false;
  for (let cur = node; cur; cur = cur.parent) {
    const ov = cur.structuralSelector ? overrideMap.get(cur.structuralSelector)?.get('--pm-locked') : undefined;
    if (ov === '1') return true;
    if (ov === '0') return false;
    const inl = parseInlineStyleMap(cur.tag).get('--pm-locked');
    if (inl === '1') return true;
    if (inl === '0') return false;
  }
  return false;
}

const overrideSelector = /^body(?: > [a-z][a-z0-9-]*(?::nth-of-type\(\d{1,4}\))?)+$/;

function overridePrefixes(selector) {
  const parts = selector.split(' > ');
  const prefixes = [];
  for (let len = parts.length; len >= 2; len--) {
    prefixes.push(parts.slice(0, len).join(' > '));
  }
  return prefixes;
}

export function effectiveLockedOverride(html, selector, nodes = null, overrideMap = null) {
  ensure(typeof selector === 'string' && overrideSelector.test(selector), '无效的元素选择器');
  const ovMap = overrideMap ?? parseOverridesMap(html);
  const scanned = nodes ?? (html ? scanElements(html, false) : []);
  for (const prefix of overridePrefixes(selector)) {
    const ov = ovMap.get(prefix)?.get('--pm-locked');
    if (ov === '1') return true;
    if (ov === '0') return false;
    const srcNode = scanned.find((n) => !n.template && n.structuralSelector === prefix);
    if (srcNode) {
      const inl = parseInlineStyleMap(srcNode.tag).get('--pm-locked');
      if (inl === '1') return true;
      if (inl === '0') return false;
    }
  }
  return false;
}

export function hasLockedDescendant(node, nodes, overrideMap) {
  if (!node || node.template) return false;
  for (const child of node.children) {
    if (effectiveLockedNode(child, overrideMap) || hasLockedDescendant(child, nodes, overrideMap)) {
      return true;
    }
  }
  if (node.structuralSelector) {
    const prefix = node.structuralSelector + ' > ';
    for (const sel of overrideMap.keys()) {
      if (sel.startsWith(prefix) && effectiveLockedOverride(null, sel, nodes, overrideMap)) {
        return true;
      }
    }
  }
  return false;
}

export function effectiveLocked(html, target) {
  const overrideMap = parseOverridesMap(html);
  const nodes = scanElements(html, false);
  if (typeof target === 'object' && target && Number.isInteger(target.start) && target.tag) {
    return effectiveLockedNode(target, overrideMap);
  }
  const resolved = resolveTarget(html, target, { allowTemplate: false });
  const node = nodes.find((n) => !n.template && n.start === resolved.start);
  return effectiveLockedNode(node, overrideMap);
}

export function boardHasLockedElements(html) {
  const nodes = scanElements(html, false);
  const overrideMap = parseOverridesMap(html);
  for (const n of nodes) {
    if (!n.template && effectiveLockedNode(n, overrideMap)) return true;
  }
  for (const sel of overrideMap.keys()) {
    if (overrideSelector.test(sel) && effectiveLockedOverride(html, sel, nodes, overrideMap)) {
      return true;
    }
  }
  return false;
}

export function hasLockedId(html, id) {
  const nodes = scanElements(html, false);
  const overrideMap = parseOverridesMap(html);
  return nodes.some((n) => !n.template && n.attrs.id === id && effectiveLockedNode(n, overrideMap));
}

export function instrument(html, studio) {
  const parts = [];
  let from = 0;
  for (const item of tags(html, null, true)) {
    const pos = item.start + item.name.length + 1;
    parts.push(html.slice(from, pos), ' data-pm-source="' + item.start + '"');
    if (item.template) parts.push(' data-pm-template="1"');
    const end = html.indexOf('<', item.end);
    if (
      end > item.end &&
      end - item.end <= 4000 &&
      new RegExp('^</' + item.name + '\\s*>', 'i').test(html.slice(end))
    ) {
      const text = html.slice(item.end, end).trim();
      if (text) parts.push(' data-pm-text="' + text.replaceAll('"', '&quot;') + '"');
    }
    from = pos;
  }
  const bridge =
    '<script src="/__studio.js" data-origin="' + studio + '" data-hash="' + digest(html) + '"></script>';
  return parts.join('') + html.slice(from) + bridge;
}

const cssVarPattern = /^var\(--[a-zA-Z0-9-]+\)$/;
const styles = {
  color: /^(?:#[a-f0-9]{6}|var\(--[a-zA-Z0-9-]+\))$/i,
  'background-color': /^(?:#[a-f0-9]{6}|transparent|var\(--[a-zA-Z0-9-]+\))$/i,
  'border-color': /^(?:#[a-f0-9]{6}|transparent|var\(--[a-zA-Z0-9-]+\))$/i,
  border: /^(?:none|\d{1,2}px\s+(?:solid|dashed|dotted)\s+(?:#[a-f0-9]{3,8}|var\(--[a-zA-Z0-9-]+\)))$/i,
  'border-width': /^\d{1,2}px$/,
  'border-style': /^(?:none|solid|dashed|dotted)$/,
  'box-shadow':
    /^(?:none|var\(--[a-zA-Z0-9-]+\)|(?:-?(?:\d{1,3}(?:\.\d+)?px|0)\s+){2,4}(?:inset\s+)?(?:#[a-f0-9]{3,8}|rgba?\([\d.,\s%/]+\))(?:\s*,\s*(?:inset\s+)?(?:-?(?:\d{1,3}(?:\.\d+)?px|0)\s+){2,4}(?:#[a-f0-9]{3,8}|rgba?\([\d.,\s%/]+\)))*)$/i,
  'font-size': /^(?:(?:[6-9]|[1-9]\d|[12]\d\d)px|var\(--[a-zA-Z0-9-]+\))$/,
  'font-family': /^(?:inherit|var\(--[a-zA-Z0-9-]+\)|[a-zA-Z0-9\u4e00-\u9fa5\s,'"-]{1,160})$/,
  'font-weight': /^[1-9]\d{2}$/,
  'line-height': /^(?:\d(?:\.\d{1,2})?|\d{1,3}px)$/,
  'letter-spacing': /^-?\d{1,2}(?:\.\d{1,2})?px$/,
  'border-radius': /^(?:\d{1,3}px(?:\s+\d{1,3}px){0,3}|50%|9999px|var\(--[a-zA-Z0-9-]+\))$/,
  'border-top-left-radius': /^(?:\d{1,3}px|var\(--[a-zA-Z0-9-]+\))$/,
  'border-top-right-radius': /^(?:\d{1,3}px|var\(--[a-zA-Z0-9-]+\))$/,
  'border-bottom-right-radius': /^(?:\d{1,3}px|var\(--[a-zA-Z0-9-]+\))$/,
  'border-bottom-left-radius': /^(?:\d{1,3}px|var\(--[a-zA-Z0-9-]+\))$/,
  padding: /^(?:\d{1,3}px(?:\s+\d{1,3}px){0,3}|var\(--[a-zA-Z0-9-]+\))$/,
  'padding-top': /^(?:\d{1,3}px|var\(--[a-zA-Z0-9-]+\))$/,
  'padding-right': /^(?:\d{1,3}px|var\(--[a-zA-Z0-9-]+\))$/,
  'padding-bottom': /^(?:\d{1,3}px|var\(--[a-zA-Z0-9-]+\))$/,
  'padding-left': /^(?:\d{1,3}px|var\(--[a-zA-Z0-9-]+\))$/,
  margin: /^(?:auto|0|-?\d{1,4}px)(?:\s+(?:auto|0|-?\d{1,4}px)){0,3}$/,
  'margin-top': /^(?:auto|0|-?\d{1,4}px)$/,
  'margin-right': /^(?:auto|0|-?\d{1,4}px)$/,
  'margin-bottom': /^(?:auto|0|-?\d{1,4}px)$/,
  'margin-left': /^(?:auto|0|-?\d{1,4}px)$/,
  'text-align': /^(left|center|right)$/,
  opacity: /^(?:0(?:\.\d+)?|1(?:\.0+)?)$/,
  rotate: /^-?\d{1,3}(?:\.\d+)?deg$/,
  translate: /^-?\d{1,5}px -?\d{1,5}px$/,
  width: /^(?:(?:[1-9]\d{0,3}|1[0-5]\d{3}|16000)px|100%|auto|fit-content|max-content|min-content)$/,
  height: /^(?:(?:[1-9]\d{0,3}|1[0-5]\d{3}|16000)px|100%|auto|fit-content|max-content|min-content)$/,
  'max-width': /^(?:none|\d{1,5}px|\d{1,3}%)$/,
  'min-width': /^(?:0|\d{1,5}px|\d{1,3}%)$/,
  'max-height': /^(?:none|\d{1,5}px|\d{1,3}%)$/,
  'min-height': /^(?:0|\d{1,5}px|\d{1,3}%)$/,
  position: /^(?:static|relative|absolute)$/,
  left: /^(?:auto|-?\d{1,5}px)$/,
  top: /^(?:auto|-?\d{1,5}px)$/,
  right: /^(?:auto|-?\d{1,5}px)$/,
  bottom: /^(?:auto|-?\d{1,5}px)$/,
  overflow: /^(?:visible|hidden|auto|scroll)$/,
  'object-fit': /^(?:contain|cover|fill|none|scale-down)$/,
  'z-index': /^-?\d{1,4}$/,
  'box-sizing': /^border-box$/,
  'flex-shrink': /^0$/,
  visibility: /^(?:visible|hidden)$/,
  display: /^(?:inline-block|inline-flex|none|block|flex|grid)$/,
  gap: /^(?:\d{1,3}px|var\(--[a-zA-Z0-9-]+\))$/,
  'flex-direction': /^(?:row|column)$/,
  'flex-wrap': /^(?:nowrap|wrap)$/,
  'align-items': /^(?:flex-start|center|flex-end|stretch|baseline)$/,
  'justify-content': /^(?:flex-start|center|flex-end|space-between|space-around|space-evenly)$/,
  'grid-template-columns':
    /^(?:repeat\(\d{1,2},\s*(?:1fr|minmax\(\d{1,4}px,\s*1fr\))\)|(?:\d{1,4}px|\d+fr|auto)(?:\s+(?:\d{1,4}px|\d+fr|auto)){0,11})$/,
  '--pm-locked': /^[01]$/,
};

const safeAttrName =
  /^(?:id|class|title|role|type|name|value|placeholder|alt|src|href|hidden|disabled|checked|selected|readonly|required|tabindex|aria-[a-z-]+|data-[a-z0-9-]+)$/;
const forbiddenAttrName = /^(?:data-pm-source|data-pm-template|data-pm-text)$/;

function checkSafeAttr(key, value) {
  const name = String(key).toLowerCase();
  ensure(safeAttrName.test(name) && !forbiddenAttrName.test(name), '不支持修改属性：' + key);
  if (value === null || value === undefined) return { name, value: null };
  ensure(typeof value === 'string' && value.length <= 2000 && !/[\x00-\x08\x0b\x0c\x0e-\x1f]/.test(value), '无效的属性值');
  if (name === 'href' || name === 'src') {
    ensure(!/^\s*(?:javascript|vbscript|data:text\/html)/i.test(value), '禁止不安全的链接协议');
  }
  if (name === 'data-pm-goto' && value !== '') {
    ensure(Boolean(validGotoTarget(value)), 'data-pm-goto 仅允许原型内相对 HTML（可选 ?state=）或 #back');
  }
  return { name, value };
}

// 静态校验 AI 提供的 HTML 片段：禁止脚本/事件注入，确保标签闭合合法。
export function validateFragment(fragment) {
  ensure(typeof fragment === 'string' && fragment.trim().length > 0 && fragment.length <= 64 * 1024, 'HTML 片段为空或超过 64 KiB');
  ensure(!/<\s*\/?\s*(?:script|iframe|object|embed|base|meta|link)\b/i.test(fragment), 'HTML 片段不允许包含脚本或危险嵌入标签');
  const token = /<!--[\s\S]*?(?:-->|$)|<(\/?)([a-z][\w:-]*)((?:[^<>"']|"[^"]*"|'[^']*')*)>/gi;
  const stack = [];
  let hasTag = false;
  for (let m; (m = token.exec(fragment)); ) {
    if (!m[2]) continue;
    hasTag = true;
    const closing = Boolean(m[1]);
    const name = m[2].toLowerCase();
    const rest = m[3] || '';
    if (!closing) {
      for (const attr of rest.matchAll(/\s+([^\s=/>]+)(?:\s*=\s*("[^"]*"|'[^']*'|[^\s>]+))?/g)) {
        const key = attr[1].toLowerCase();
        const val = (attr[2] || '').replace(/^['"]|['"]$/g, '');
        ensure(!key.startsWith('on'), 'HTML 片段不允许内联事件属性：' + key);
        if (['href', 'src', 'action', 'formaction'].includes(key)) {
          ensure(!/^\s*(?:javascript|vbscript|data:text\/html)/i.test(val), 'HTML 片段包含不安全链接');
        }
        if (key === 'data-pm-goto' && val !== '') {
          ensure(Boolean(validGotoTarget(val)), 'data-pm-goto 仅允许原型内相对 HTML（可选 ?state=）或 #back');
        }
      }
      if (!voidTags.has(name) && !/\/\s*$/.test(rest)) stack.push(name);
    } else {
      ensure(stack.length > 0 && stack.at(-1) === name, 'HTML 片段标签未正确闭合：' + name);
      stack.pop();
    }
  }
  ensure(stack.length === 0, 'HTML 片段缺少结束标签：' + stack.at(-1));
  return { hasTag };
}

// 静态解析常用 CSS 选择器（支持 #id, .class, tag, [attr="val"], >, 空格, :nth-of-type）
function parseSimpleSelector(rawPart) {
  const part = rawPart.trim();
  ensure(part.length > 0 && part.length <= 256, '无效的选择器片段');
  const spec = { tag: null, id: null, classes: [], attrs: [], nth: null, first: false, last: false };
  let rest = part;
  const tagMatch = rest.match(/^([a-z][\w-]*|\*)/i);
  if (tagMatch) {
    spec.tag = tagMatch[1] === '*' ? null : tagMatch[1].toLowerCase();
    rest = rest.slice(tagMatch[0].length);
  }
  while (rest.length) {
    let m;
    if ((m = rest.match(/^#([a-zA-Z_][\w-]*)/))) {
      spec.id = m[1];
    } else if ((m = rest.match(/^\.([a-zA-Z_][\w-]*)/))) {
      spec.classes.push(m[1]);
    } else if ((m = rest.match(/^\[([a-zA-Z_][\w:-]*)(?:=(?:"([^"]*)"|'([^']*)'|([^\]]*)))?\]/))) {
      spec.attrs.push({ name: m[1].toLowerCase(), value: m[2] ?? m[3] ?? m[4] ?? null });
    } else if ((m = rest.match(/^:nth-of-type\((\d{1,4})\)/i))) {
      spec.nth = Number(m[1]);
    } else if ((m = rest.match(/^:first-of-type\b/i))) {
      spec.first = true;
    } else if ((m = rest.match(/^:last-of-type\b/i))) {
      spec.last = true;
    } else {
      throw Error('暂不支持该 CSS 选择器语法：' + part);
    }
    rest = rest.slice(m[0].length);
  }
  return spec;
}

function matchesSimple(node, spec) {
  if (spec.tag && node.name !== spec.tag) return false;
  if (spec.id && node.attrs.id !== spec.id) return false;
  if (spec.classes.length) {
    const set = new Set((node.attrs.class || '').split(/\s+/).filter(Boolean));
    if (!spec.classes.every((c) => set.has(c))) return false;
  }
  for (const attr of spec.attrs) {
    if (!Object.hasOwn(node.attrs, attr.name)) return false;
    if (attr.value !== null && node.attrs[attr.name] !== attr.value) return false;
  }
  if (spec.nth !== null && node.nthOfType !== spec.nth) return false;
  if (spec.first && node.nthOfType !== 1) return false;
  if (spec.last) {
    const siblings = node.parent ? node.parent.children : [];
    const same = siblings.filter((s) => s.name === node.name);
    if (same.length && same.at(-1) !== node) return false;
  }
  return true;
}

function matchSelector(nodes, selector) {
  ensure(typeof selector === 'string' && selector.trim().length > 0 && selector.length <= 512, '无效的选择器');
  let clean = selector.trim();
  let requireTopLevel = false;
  if (/^(?:html\s*>\s*)?body\s*>\s*/i.test(clean)) {
    clean = clean.replace(/^(?:html\s*>\s*)?body\s*>\s*/i, '');
    requireTopLevel = true;
  } else if (/^(?:html\s*>\s*)?body\s+/i.test(clean)) {
    clean = clean.replace(/^(?:html\s*>\s*)?body\s+/i, '');
  }
  const tokens = [];
  let buf = '',
    inQuote = null,
    bracket = 0;
  for (let i = 0; i < clean.length; i++) {
    const ch = clean[i];
    if (inQuote) {
      buf += ch;
      if (ch === inQuote) inQuote = null;
      continue;
    }
    if (ch === '"' || ch === "'") {
      inQuote = ch;
      buf += ch;
    } else if (ch === '[') {
      bracket++;
      buf += ch;
    } else if (ch === ']') {
      bracket = Math.max(0, bracket - 1);
      buf += ch;
    } else if (!bracket && ch === '>') {
      if (buf.trim()) tokens.push(parseSimpleSelector(buf));
      if (tokens.at(-1) === ' ') tokens.pop();
      tokens.push('>');
      buf = '';
    } else if (!bracket && /\s/.test(ch)) {
      if (buf.trim()) {
        tokens.push(parseSimpleSelector(buf));
        tokens.push(' ');
        buf = '';
      }
    } else {
      buf += ch;
    }
  }
  if (buf.trim()) tokens.push(parseSimpleSelector(buf));
  if (tokens.at(-1) === ' ') tokens.pop();
  ensure(tokens.length > 0 && typeof tokens[0] === 'object' && typeof tokens.at(-1) === 'object', '无效的选择器');

  function checkChain(node, tokenIndex) {
    if (!matchesSimple(node, tokens[tokenIndex])) return false;
    if (tokenIndex === 0) return !requireTopLevel || node.parent === null;
    const comb = tokens[tokenIndex - 1];
    if (comb === '>') {
      return node.parent ? checkChain(node.parent, tokenIndex - 2) : false;
    }
    for (let anc = node.parent; anc; anc = anc.parent) {
      if (checkChain(anc, tokenIndex - 2)) return true;
    }
    return false;
  }

  return nodes.filter((node) => !node.template && checkChain(node, tokens.length - 1));
}

function normalizeTarget(input) {
  if (typeof input === 'string') return { selector: input };
  if (input?.target && typeof input.target === 'object') return input.target;
  return input || {};
}

// 统一语义寻址：支持 offset、id、ref (data-trace-ref / data-pm-id)、selector、path。
export function resolveTarget(html, input, { allowTemplate = false, scannedNodes = null } = {}) {
  const target = normalizeTarget(input);
  const template = target.template === true || input?.template === true;
  const nodes = scannedNodes ?? scanElements(html, allowTemplate || template);
  if (Number.isInteger(target.offset)) {
    const found = nodes.find(
      (n) =>
        n.start === target.offset &&
        (!target.tag || n.name === target.tag) &&
        n.template === template,
    );
    ensure(found, '找不到指定偏移的元素');
    return found;
  }
  let matches = [];
  if (typeof target.id === 'string' && target.id.trim()) {
    const id = target.id.trim().replace(/^#/, '');
    matches = nodes.filter((n) => !n.template && n.attrs.id === id);
  } else if (typeof target.ref === 'string' && target.ref.trim()) {
    const ref = target.ref.trim();
    matches = nodes.filter(
      (n) => !n.template && (n.attrs['data-trace-ref'] === ref || n.attrs['data-pm-id'] === ref),
    );
  } else if (typeof target.selector === 'string' && target.selector.trim()) {
    matches = matchSelector(nodes, target.selector);
  } else if (Array.isArray(target.path) && target.path.length) {
    const key = target.path.join('.');
    const bodyIdx = bodyChildIndex(html);
    const altKey = [bodyIdx, ...target.path].join('.');
    matches = nodes.filter(
      (n) => !n.template && n.path && (n.path.join('.') === key || n.path.join('.') === altKey),
    );
  } else {
    throw Error('缺少有效的元素定位（支持 offset / id / ref / selector / path）');
  }
  ensure(matches.length > 0, '未匹配到目标元素，请重新读取 design_read 核对定位');
  if (matches.length > 1 && target.match !== 'first') {
    const preview = matches
      .slice(0, 5)
      .map((n) => `${n.selector} (offset:${n.start})`)
      .join(', ');
    throw Error(`定位命中了 ${matches.length} 个元素，请缩小选择器或指定 match:"first"：${preview}`);
  }
  const found = matches[0];
  if (target.tag) ensure(found.name === target.tag, '目标元素标签不匹配');
  return found;
}

export function getElementFields(html, input) {
  const nodes = scanElements(html, false);
  const overrideMap = parseOverridesMap(html);
  const node = resolveTarget(html, input, { allowTemplate: false, scannedNodes: nodes });
  return {
    node,
    tag: node.name,
    selector: node.selector,
    structuralSelector: node.structuralSelector,
    offset: node.start,
    text: node.text,
    styleMap: parseInlineStyleMap(node.tag),
    attrs: node.attrs,
    locked: effectiveLockedNode(node, overrideMap),
    hasLockedDescendant: hasLockedDescendant(node, nodes, overrideMap),
  };
}

// 原稿级投影，不执行页面脚本。偏移仅在返回的文件摘要内有效。
export function sourceTree(
  html,
  { query = '', cursor = 0, limit = 100, selector, id, ref, maxDepth, includeHtml = false } = {},
) {
  ensure(typeof query === 'string' && query.length <= 200, '搜索最多 200 个字符');
  ensure(
    Number.isSafeInteger(cursor) && cursor >= 0 && Number.isInteger(limit) && limit > 0 && limit <= 400,
    '无效的分页范围',
  );
  if (maxDepth !== undefined && maxDepth !== null) {
    ensure(Number.isInteger(maxDepth) && maxDepth >= 0 && maxDepth <= 32, '无效的 max_depth');
  }
  const scanned = scanElements(html, true);
  const overrideMap = parseOverridesMap(html);
  let scoped = scanned;
  let baseDepth = 0;
  if (selector || id || ref) {
    const root = resolveTarget(html, { selector, id, ref }, { allowTemplate: false, scannedNodes: scanned });
    baseDepth = root.depth;
    scoped = scanned.filter(
      (n) =>
        (!n.template && n.start === root.start) ||
        (!n.template && n.start >= root.end && n.closeEnd <= root.closeStart),
    );
  }
  if (maxDepth !== undefined && maxDepth !== null) {
    scoped = scoped.filter((n) => n.depth - baseDepth <= maxDepth);
  }
  const nodes = scoped.map((item) => {
    const attributes = {};
    for (const key of [
      'id',
      'class',
      'aria-label',
      'role',
      'alt',
      'placeholder',
      'style',
      'href',
      'src',
      'type',
      'hidden',
      'data-trace-ref',
      'data-trace-page',
      'data-pm-id',
      'data-pm-component',
      'data-pm-goto',
      'data-pm-toggle',
      'data-pm-tab-group',
      'data-pm-tab',
      'data-pm-tab-panel',
      'data-pm-toast',
    ]) {
      if (Object.hasOwn(item.attrs, key)) attributes[key] = item.attrs[key];
    }
    const locked = effectiveLockedNode(item, overrideMap);
    const humanDraft = item.attrs['data-pm-added'] === '1';
    const out = {
      offset: item.start,
      parent: item.parent?.start ?? null,
      depth: item.depth - baseDepth,
      tag: item.name,
      selector: item.selector,
      path: item.path,
      name: attributes['aria-label'] || attributes.id || item.text?.slice(0, 80) || item.name,
      text: item.text?.slice(0, 4000) || null,
      attributes,
      template: item.template,
      locked,
      human_draft: humanDraft,
      capabilities: {
        text: !!item.text && !locked,
        style: !locked,
        attrs: !item.template && !locked,
        inner_html: !item.template && !item.isVoid && !item.unclosed && !locked,
        duplicate: !item.template && !locked,
        delete: !item.template && !locked,
      },
    };
    if (includeHtml) out.outer_html = html.slice(item.start, item.closeEnd).slice(0, 4000);
    return out;
  });
  const found = query
    ? nodes.filter((node) => JSON.stringify(node).toLowerCase().includes(query.toLowerCase()))
    : nodes;
  return {
    items: found.slice(cursor, cursor + limit),
    total: found.length,
    next_cursor: cursor + limit < found.length ? cursor + limit : null,
    tokens: cursor === 0 ? extractTokens(html, true) : undefined,
    runtime: 'not_executed',
  };
}

function applyStylesToOpenTag(startTag, style) {
  const entries = Object.entries(style);
  if (!entries.length) return startTag;
  const removals = new Set();
  const rules = [];
  for (const [key, val] of entries) {
    ensure(Object.hasOwn(styles, key), '无效的样式属性：' + key);
    if (val === null) {
      removals.add(key);
      continue;
    }
    ensure(typeof val === 'string' && styles[key].test(val), '无效的样式值');
    if (key === 'font-family' && !cssVarPattern.test(val)) {
      ensure(!/[{}<>\\;]|@import|url\s*\(/i.test(val), '无效的字体声明');
    }
    rules.push(key + ':' + val);
  }
  const attrs = [...startTag.matchAll(/\s+([^\s=/>]+)(?:\s*=\s*("[^"]*"|'[^']*'|[^\s>]+))?/g)];
  const attr = attrs.find((m) => m[1].toLowerCase() === 'style');
  if (attr) {
    ensure(/^['"]/.test(attr[2]), '请先规范现有 style 属性');
    const i = attr.index + attr[0].length - 1;
    const from = i - attr[2].length + 2;
    let prior = startTag.slice(from, i);
    if (!/['"\\/]/.test(prior)) {
      prior = prior
        .split(';')
        .filter((part) => {
          const at = part.indexOf(':');
          if (at < 0) return Boolean(part.trim());
          const key = part.slice(0, at).trim();
          const value = part.slice(at + 1).trim();
          if (removals.has(key)) return false;
          return !Object.hasOwn(style, key) || !styles[key].test(value);
        })
        .join(';');
    } else if (removals.size) {
      prior = prior
        .split(';')
        .filter((part) => {
          const at = part.indexOf(':');
          if (at < 0) return Boolean(part.trim());
          return !removals.has(part.slice(0, at).trim());
        })
        .join(';');
    }
    const merged = [prior, ...rules].filter(Boolean).join(';');
    if (!merged) {
      return startTag.slice(0, attr.index) + startTag.slice(attr.index + attr[0].length);
    }
    return startTag.slice(0, from) + merged + startTag.slice(i);
  }
  if (!rules.length) return startTag;
  return startTag.replace(/\/?>(?=$)/, ' style="' + rules.join(';') + '"$&');
}

function applyAttrsToOpenTag(startTag, attrs) {
  let out = startTag;
  for (const [rawKey, rawVal] of Object.entries(attrs)) {
    const { name, value } = checkSafeAttr(rawKey, rawVal);
    const regex = new RegExp(
      '\\s+' + name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '(?:\\s*=\\s*(?:"[^"]*"|\'[^\']*\'|[^\\s>]+))?',
      'i',
    );
    if (value === null) {
      out = out.replace(regex, '');
    } else if (regex.test(out)) {
      out = out.replace(regex, ' ' + name + '="' + escapeAttr(value) + '"');
    } else {
      out = out.replace(/\/?>(?=$)/, ' ' + name + '="' + escapeAttr(value) + '"$&');
    }
  }
  return out;
}

export function editElement(html, input, { allowLocked = false } = {}) {
  const { text, before, style = {}, attrs, inner_html, template = false } = input;
  const scanned = scanElements(html, template === true);
  const item = resolveTarget(html, input, { allowTemplate: template === true, scannedNodes: scanned });
  ensure(!/\sdata-pm-source\s*=/i.test(item.tag), '该元素来自脚本或组件，请通过标注修改');
  ensure(style && typeof style === 'object' && !Array.isArray(style), '无效的样式对象');
  if (!allowLocked && !item.template) {
    const overrideMap = parseOverridesMap(html);
    if (effectiveLockedNode(item, overrideMap)) throw lockError('目标元素已锁定，禁止修改');
    if (inner_html !== undefined || (text !== undefined && item.children.length > 0)) {
      if (hasLockedDescendant(item, scanned, overrideMap)) {
        throw lockError('目标容器内包含已锁定的子元素，禁止覆盖或改写');
      }
    }
  }
  if (attrs !== undefined) {
    ensure(attrs && typeof attrs === 'object' && !Array.isArray(attrs) && !item.template, '无效的 attrs 修改');
  }
  if (inner_html !== undefined) {
    ensure(!item.template && !item.isVoid && !item.unclosed, '该元素不支持 inner_html 替换');
    ensure(text === undefined, 'text 与 inner_html 不能同时提交');
    validateFragment(inner_html);
  }
  const hasStyle = Object.keys(style).length > 0;
  const hasAttrs = attrs && Object.keys(attrs).length > 0;
  ensure(hasStyle || hasAttrs || text !== undefined || inner_html !== undefined, '尚未修改');

  let tail = html.slice(item.end);
  if (text !== undefined) {
    ensure(typeof text === 'string' && text.trim() && text.length <= 4000, '请填写 1 至 4000 个字符');
    const end = tail.indexOf('<');
    const old = tail.slice(0, end);
    const encoded = (value) =>
      item.template
        ? escape(value).replace(/['\\\r\n\u2028\u2029]/g, (ch) => '&#' + ch.charCodeAt(0) + ';')
        : escape(value);
    const validLeaf = end >= 0 && new RegExp('^</' + item.name + '\\s*>', 'i').test(tail.slice(end));
    const matchesBefore =
      before === undefined
        ? true
        : typeof before === 'string' && visibleText(old.trim()) === before && before.length > 0;
    ensure(validLeaf && matchesBefore, '文字由脚本生成或包含嵌套标签，请通过标注修改');
    tail = (old.trim() ? old.replace(old.trim(), () => encoded(text)) : encoded(text)) + tail.slice(end);
  } else if (inner_html !== undefined) {
    tail = inner_html + html.slice(item.closeStart);
  }

  let start = item.tag;
  if (hasAttrs) start = applyAttrsToOpenTag(start, attrs);
  if (hasStyle) start = applyStylesToOpenTag(start, style);
  return html.slice(0, item.start) + start + tail;
}

// 6 类 Design Token 提取（与 catalog.mjs 保持逐字节一致，由单测锁死）
function classifyDesignToken(name, rawVal) {
  if (!/^--[a-zA-Z0-9-]+$/.test(name) || name === '--pm-locked') return null;
  if (!rawVal || rawVal.length > 240 || /[{}<>\\]|@import|url\s*\(/i.test(rawVal)) return null;
  if (/^#[a-f0-9]{3}(?:[a-f0-9]{3})?$/i.test(rawVal)) {
    const value =
      rawVal.length === 4
        ? ('#' + rawVal.slice(1).replace(/[\da-f]/gi, (c) => c + c)).toLowerCase()
        : rawVal.toLowerCase();
    return { category: 'color', value };
  }
  const shadowLike =
    /^(?:none|(?:-?(?:\d{1,3}(?:\.\d+)?px|0)\s+){2,4}(?:inset\s+)?(?:#[a-f0-9]{3,8}|rgba?\([\d.,\s%/]+\))(?:\s*,\s*(?:inset\s+)?(?:-?(?:\d{1,3}(?:\.\d+)?px|0)\s+){2,4}(?:#[a-f0-9]{3,8}|rgba?\([\d.,\s%/]+\)))*)$/i;
  if (
    (/shadow|elevation/i.test(name) && shadowLike.test(rawVal)) ||
    (rawVal.toLowerCase() !== 'none' && shadowLike.test(rawVal))
  ) {
    return { category: 'shadow', value: rawVal };
  }
  if (/font/i.test(name) && !/size|weight/i.test(name)) {
    if (/^[a-zA-Z0-9\u4e00-\u9fa5\s,'"-]+$/.test(rawVal) && /[a-zA-Z\u4e00-\u9fa5]/.test(rawVal)) {
      return { category: 'font-family', value: rawVal };
    }
  }
  if (/^(?:0|\d+(?:\.\d+)?(?:px|rem|em))$/.test(rawVal)) {
    if (/font-size|text-(?:xs|sm|md|base|lg|xl|\dxl)|^--fs-/i.test(name)) {
      return { category: 'font-size', value: rawVal };
    }
    if (/radius|rounded|corner/i.test(name)) {
      return { category: 'radius', value: rawVal };
    }
    if (/space|spacing|gap|pad|padding|margin|gutter|unit|control|size/i.test(name)) {
      return { category: 'spacing', value: rawVal };
    }
  }
  if (/radius|rounded|corner/i.test(name) && /^(?:0|\d+(?:\.\d+)?(?:px|rem|%))$/.test(rawVal)) {
    return { category: 'radius', value: rawVal };
  }
  return null;
}

export function extractTokens(css, html = false) {
  const out = [];
  if (html) {
    tags(css, (sheet, start) => {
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

export function editToken(css, { file, offset, name, value, upsert = false }) {
  ensure(typeof value === 'string' && value.trim().length > 0, '无效的 Token 值');
  const trimmed = value.trim();
  ensure(
    name !== '--pm-locked' && !trimmed.includes('--pm-locked'),
    '禁止在 Token 中声明 --pm-locked，锁定仅支持元素级样式',
  );
  ensure(!/[{};<>\\]|@import|url\s*\(/i.test(trimmed), 'Token 值包含不安全语法');
  const isHtml = /\.html?$/i.test(file || '');
  const list = extractTokens(css, isHtml);
  const token = Number.isInteger(offset)
    ? list.find((row) => row.offset === offset)
    : typeof name === 'string'
      ? list.find((row) => row.name === name)
      : null;
  if (token) {
    const check = classifyDesignToken(token.name, trimmed);
    ensure(check, 'Token 值不符合类型约束：' + token.name);
    return css.slice(0, token.offset) + trimmed + css.slice(token.offset + token.length);
  }
  ensure(upsert && typeof name === 'string' && /^--[a-zA-Z0-9-]+$/.test(name), '找不到对应的设计变量');
  ensure(classifyDesignToken(name, trimmed), '新增 Token 值不符合类型约束：' + name);
  if (isHtml) {
    let styleSpan = null;
    tags(css, (sheet, start) => {
      if (!styleSpan) styleSpan = { sheet, start, end: start + sheet.length };
    });
    if (styleSpan) {
      const updatedSheet = insertIntoRootBlock(styleSpan.sheet, name, trimmed);
      return css.slice(0, styleSpan.start) + updatedSheet + css.slice(styleSpan.end);
    }
    const block = `<style>:root { ${name}: ${trimmed}; }</style>\n`;
    const headClose = css.search(/<\/head\s*>/i);
    return headClose >= 0 ? css.slice(0, headClose) + block + css.slice(headClose) : block + css;
  }
  return insertIntoRootBlock(css, name, trimmed);
}

function insertIntoRootBlock(sheet, name, value) {
  const noComments = sheet.replace(/\/\*[\s\S]*?(?:\*\/|$)/g, (m) => ' '.repeat(m.length));
  const match = noComments.match(/:root\s*\{([^{}]*)\}/);
  if (match) {
    const closeBrace = match.index + match[0].lastIndexOf('}');
    const before = sheet.slice(0, closeBrace);
    const sep = before.trimEnd().endsWith('{') || before.trimEnd().endsWith(';') ? ' ' : '; ';
    return before + `${sep}${name}: ${value}; ` + sheet.slice(closeBrace);
  }
  return `:root {\n  ${name}: ${value};\n}\n` + sheet;
}

export function editColor(css, { file, offset, name, value }) {
  const isHtml = /\.html?$/i.test(file || '');
  const list = colors(css, isHtml);
  const token = Number.isInteger(offset)
    ? list.find((row) => row.offset === offset)
    : typeof name === 'string'
      ? list.find((row) => row.name === name)
      : null;
  ensure(
    token && typeof value === 'string' && /^#[a-f0-9]{6}$/i.test(value),
    '找不到对应的颜色变量或色值无效',
  );
  return css.slice(0, token.offset) + value + css.slice(token.offset + token.length);
}

// CSS 类规则 CRUD（支持 .css 文件与 HTML 内非 override 的 <style>）
export function extractRuleIds(selector) {
  if (typeof selector !== 'string') return [];
  return [...selector.matchAll(/#([a-zA-Z_][\w-]*)/g)].map((m) => m[1]);
}

function normalizeRuleSelector(selector) {
  ensure(typeof selector === 'string', '无效的规则选择器');
  const trimmed = selector.trim().replace(/\s+/g, ' ');
  ensure(
    trimmed.length >= 1 &&
      trimmed.length <= 256 &&
      !/[@{};<>\\]|\/\*|\*\//.test(trimmed) &&
      trimmed.toLowerCase() !== ':root',
    '不支持的 CSS 规则选择器：' + selector,
  );
  return trimmed;
}

function validateRuleDeclarations(style) {
  ensure(style && typeof style === 'object' && !Array.isArray(style), '无效的规则样式对象');
  const entries = Object.entries(style);
  ensure(entries.length > 0 && entries.length <= 64, '规则需提供 1 至 64 项声明');
  const validated = [];
  for (const [rawKey, rawVal] of entries) {
    const key = String(rawKey).trim().toLowerCase();
    ensure(
      key !== '--pm-locked' && !String(rawVal ?? '').includes('--pm-locked'),
      '禁止在 CSS 规则中写入 --pm-locked，锁定仅支持元素内联或覆盖样式',
    );
    ensure(/^(?:--[a-z0-9-]+|[a-z][a-z0-9-]*)$/.test(key), '无效的 CSS 属性名：' + rawKey);
    if (rawVal === null) {
      validated.push([key, null]);
      continue;
    }
    ensure(typeof rawVal === 'string', '无效的 CSS 属性值：' + rawKey);
    const val = rawVal.trim();
    ensure(
      val.length >= 1 &&
        val.length <= 240 &&
        !/[{};<>\\]|@import|expression\s*\(|javascript:|vbscript:|data:text\/html|url\s*\(/i.test(val),
      'CSS 属性值包含不安全语法：' + rawKey,
    );
    if (Object.hasOwn(styles, key)) {
      ensure(styles[key].test(val), `无效的样式值：${key}: ${val}`);
    }
    validated.push([key, val]);
  }
  return validated;
}

function scanTopLevelCssRules(sheet) {
  const rules = [];
  const clean = sheet.replace(/\/\*[\s\S]*?(?:\*\/|$)/g, (m) => ' '.repeat(m.length));
  let i = 0;
  while (i < clean.length) {
    while (i < clean.length && /\s/.test(clean[i])) i++;
    if (i >= clean.length) break;
    const selStart = i;
    while (i < clean.length && clean[i] !== '{') i++;
    if (i >= clean.length) break;
    const rawSel = clean.slice(selStart, i).trim().replace(/\s+/g, ' ');
    const braceStart = i;
    let depth = 0;
    let quote = null;
    while (i < clean.length) {
      const ch = clean[i];
      if (quote) {
        if (ch === '\\') i++;
        else if (ch === quote) quote = null;
      } else if (ch === '"' || ch === "'") {
        quote = ch;
      } else if (ch === '{') {
        depth++;
      } else if (ch === '}') {
        depth--;
        if (depth === 0) {
          i++;
          break;
        }
      }
      i++;
    }
    const ruleEnd = i;
    if (!rawSel.startsWith('@')) {
      rules.push({
        selector: rawSel,
        start: selStart,
        bodyStart: braceStart + 1,
        bodyEnd: ruleEnd - 1,
        end: ruleEnd,
      });
    }
  }
  return rules;
}

function editCssSheetRule(sheet, selector, styleEntries) {
  const rules = scanTopLevelCssRules(sheet);
  const hit = rules.find((r) => r.selector === selector);
  if (hit) {
    const map = new Map();
    const bodyText = sheet.slice(hit.bodyStart, hit.bodyEnd);
    for (const part of bodyText.split(';')) {
      const at = part.indexOf(':');
      if (at < 0) continue;
      const k = part.slice(0, at).trim().toLowerCase();
      const v = part.slice(at + 1).trim();
      if (k) map.set(k, v);
    }
    for (const [k, v] of styleEntries) {
      if (v === null) map.delete(k);
      else map.set(k, v);
    }
    const serialized = [...map].map(([k, v]) => `${k}: ${v}`).join('; ');
    const replacement = serialized ? `${selector} { ${serialized}; }` : '';
    return sheet.slice(0, hit.start) + replacement + sheet.slice(hit.end);
  }
  const active = styleEntries.filter(([, v]) => v !== null);
  ensure(active.length > 0, '未找到待清理的 CSS 规则：' + selector);
  const block = `${selector} { ${active.map(([k, v]) => `${k}: ${v}`).join('; ')}; }`;
  const sep = sheet.length && !sheet.endsWith('\n') ? '\n' : '';
  return sheet + sep + block + '\n';
}

export function editRule(text, { file, selector, style }) {
  const normSel = normalizeRuleSelector(selector);
  const entries = validateRuleDeclarations(style);
  if (/\.html?$/i.test(file || '')) {
    let styleSpan = null;
    tags(text, (sheet, start) => {
      if (!styleSpan) styleSpan = { sheet, start, end: start + sheet.length };
    });
    if (styleSpan) {
      const nextSheet = editCssSheetRule(styleSpan.sheet, normSel, entries);
      return text.slice(0, styleSpan.start) + nextSheet + text.slice(styleSpan.end);
    }
    const nextSheet = editCssSheetRule('', normSel, entries);
    const block = `<style>\n${nextSheet}</style>\n`;
    const headClose = text.search(/<\/head\s*>/i);
    return headClose >= 0 ? text.slice(0, headClose) + block + text.slice(headClose) : block + text;
  }
  return editCssSheetRule(text, normSel, entries);
}

export function deleteRule(text, { file, selector }) {
  const normSel = normalizeRuleSelector(selector);
  if (/\.html?$/i.test(file || '')) {
    let styleSpan = null;
    tags(text, (sheet, start) => {
      if (!styleSpan) {
        const rules = scanTopLevelCssRules(sheet);
        const hit = rules.find((r) => r.selector === normSel);
        if (hit) styleSpan = { sheet, start, end: start + sheet.length, hit };
      }
    });
    ensure(styleSpan, '找不到指定的 CSS 规则：' + normSel);
    const { sheet, start, end, hit } = styleSpan;
    const nextSheet = sheet.slice(0, hit.start) + sheet.slice(hit.end).replace(/^\s*\n/, '');
    return text.slice(0, start) + nextSheet + text.slice(end);
  }
  const rules = scanTopLevelCssRules(text);
  const hit = rules.find((r) => r.selector === normSel);
  ensure(hit, '找不到指定的 CSS 规则：' + normSel);
  return text.slice(0, hit.start) + text.slice(hit.end).replace(/^\s*\n/, '');
}

function buildDeclarativeNode(spec) {
  ensure(spec && typeof spec === 'object' && !Array.isArray(spec), '无效的节点定义');
  const tag = String(spec.tag || 'div').toLowerCase();
  ensure(
    /^[a-z][a-z0-9-]*$/.test(tag) && !['script', 'style', 'iframe', 'object', 'embed', 'html', 'head', 'body'].includes(tag),
    '不支持的节点标签：' + tag,
  );
  let open = '<' + tag;
  if (spec.attrs) {
    for (const [k, v] of Object.entries(spec.attrs)) {
      const { name, value } = checkSafeAttr(k, v);
      if (value !== null) open += ' ' + name + '="' + escapeAttr(value) + '"';
    }
  }
  if (spec.style && Object.keys(spec.style).length) {
    open = applyStylesToOpenTag(open + '>', spec.style);
  } else {
    open += '>';
  }
  if (voidTags.has(tag)) return open;
  let inner = '';
  if (typeof spec.text === 'string') inner = escape(spec.text);
  else if (typeof spec.html === 'string') {
    validateFragment(spec.html);
    inner = spec.html;
  } else if (Array.isArray(spec.children)) {
    ensure(spec.children.length <= 64, '子节点过多');
    inner = spec.children.map(buildDeclarativeNode).join('');
  }
  return open + inner + '</' + tag + '>';
}

// 剥离运行期注入的编辑属性（复制粘贴片段时绝不带回去）。
const RUNTIME_ATTR =
  /\s+(?:data-pm-source|data-pm-text|data-pm-template|data-pm-hover|data-pm-multi|data-pm-generation(?:-target)?|data-pm-diff-flash)(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+))?/gi;
export function stripRuntimeAttributes(fragment) {
  return fragment.replace(/<[a-z][\w:-]*(?:[^<>"']|"[^"]*"|'[^']*')*>/gi, (tag) => tag.replace(RUNTIME_ATTR, ''));
}

// 清洗跨页/同页粘贴 HTML 片段中的重复 id
export function deduplicateFragmentIds(html, fragment) {
  fragment = stripRuntimeAttributes(fragment);
  validateFragment(fragment);
  const existingIds = new Set(scanElements(html, false).map((n) => n.attrs.id).filter(Boolean));
  return fragment.replace(
    /(<[a-z][\w:-]*(?:[^<>"']|"[^"]*"|'[^']*')*?\sid\s*=\s*)(["'])([^"']+)\2/gi,
    (full, prefix, quote, rawId) => {
      let candidate = rawId;
      let n = 2;
      while (existingIds.has(candidate)) {
        candidate = `${rawId}-${n++}`;
      }
      existingIds.add(candidate);
      return `${prefix}${quote}${escapeAttr(candidate)}${quote}`;
    },
  );
}

// 新增元素：兼容 Figma 快捷元件，同时支持 AI 原生结构化片段和容器定位插入。
export function insertElement(html, input, { allowLocked = false } = {}) {
  let fragment;
  if (typeof input.html === 'string') {
    fragment = input.dedupe_ids ? deduplicateFragmentIds(html, input.html.trim()) : (validateFragment(input.html), input.html.trim());
  } else if (typeof input.tag === 'string') {
    fragment = buildDeclarativeNode(input);
  } else {
    const { kind = 'text', text = '', x, y, width, height, src, alt } = input;
    const supportedKinds = new Set(['text', 'box', 'paragraph', 'card', 'button', 'input', 'badge', 'divider', 'image']);
    ensure(supportedKinds.has(kind), '请选择新增元素类型');
    ensure(
      [x, y].every((value) => Number.isFinite(value) && Math.abs(value) <= 1000000),
      '请输入有效的位置',
    );
    ensure(
      [width, height].every((value) => Number.isInteger(value) && value >= 1 && value <= 16000),
      '请输入有效的宽高',
    );
    const value = typeof text === 'string' ? text.replace(/\r?\n/g, ' ').trim() : '';
    const basePos = [
      'position:absolute',
      'left:' + Math.round(x) + 'px',
      'top:' + Math.round(y) + 'px',
      'width:' + width + 'px',
      'height:' + height + 'px',
      'z-index:1000',
      'box-sizing:border-box',
    ];
    if (kind === 'paragraph' || kind === 'text') {
      ensure(value.length >= 1 && value.length <= 4000, '请填写 1 至 4000 个字符');
      const style = [
        'margin:0',
        ...basePos,
        'padding:8px',
        'border-radius:8px',
        'background-color:transparent',
        'color:#1f2937',
        'font-size:16px',
        'font-family:inherit',
        'line-height:1.5',
      ].join(';');
      fragment = '<p data-pm-added="1" style="' + style + '">' + escape(value) + '</p>';
    } else if (kind === 'card') {
      const labelText = (typeof input.ariaLabel === 'string' && input.ariaLabel.trim()) || '内容卡片';
      const style = [
        ...basePos,
        'display:flex',
        'flex-direction:column',
        'gap:12px',
        'padding:20px',
        'border-radius:12px',
        'background-color:#ffffff',
        'border:1px solid #e2e8f0',
        'box-shadow:0 1px 3px rgba(15,23,42,0.08)',
      ].join(';');
      fragment =
        '<section data-pm-added="1" aria-label="' +
        escapeAttr(labelText.slice(0, 80)) +
        '" style="' +
        style +
        '">' +
        (value ? escape(value) : '') +
        '</section>';
    } else if (kind === 'button') {
      const btnText = value || '主要操作';
      const style = [
        ...basePos,
        'padding:8px 16px',
        'border-radius:8px',
        'border:none',
        'background-color:#2f6bff',
        'color:#ffffff',
        'font-size:14px',
        'font-weight:600',
      ].join(';');
      fragment = '<button type="button" data-pm-added="1" style="' + style + '">' + escape(btnText) + '</button>';
    } else if (kind === 'input') {
      const ph = value || '请输入内容';
      const style = [
        ...basePos,
        'padding:8px 12px',
        'border-radius:8px',
        'border:1px solid #cbd5e1',
        'background-color:#ffffff',
        'color:#1f2937',
        'font-size:14px',
      ].join(';');
      fragment =
        '<input type="text" data-pm-added="1" aria-label="' +
        escapeAttr(ph.slice(0, 80)) +
        '" placeholder="' +
        escapeAttr(ph.slice(0, 120)) +
        '" style="' +
        style +
        '" />';
    } else if (kind === 'badge') {
      const badgeText = value || '状态标签';
      const style = [
        ...basePos,
        'display:inline-flex',
        'align-items:center',
        'justify-content:center',
        'padding:4px 10px',
        'border-radius:9999px',
        'background-color:#eef4ff',
        'color:#2f6bff',
        'font-size:12px',
        'font-weight:600',
      ].join(';');
      fragment = '<span data-pm-added="1" style="' + style + '">' + escape(badgeText) + '</span>';
    } else if (kind === 'divider') {
      const style = [
        'position:absolute',
        'left:' + Math.round(x) + 'px',
        'top:' + Math.round(y) + 'px',
        'width:' + width + 'px',
        'height:1px',
        'z-index:1000',
        'margin:0',
        'border:none',
        'background-color:#e2e8f0',
      ].join(';');
      fragment = '<hr data-pm-added="1" style="' + style + '" />';
    } else if (kind === 'image') {
      ensure(typeof src === 'string' && /^assets\/[a-zA-Z0-9._-]+\.(?:png|jpe?g|webp|gif|avif)$/i.test(src), '无效的图片资源路径');
      const altText = typeof alt === 'string' && alt.trim() ? alt.trim().slice(0, 120) : '上传图片';
      const style = [...basePos, 'object-fit:cover', 'border-radius:8px'].join(';');
      fragment =
        '<img data-pm-added="1" src="' +
        escapeAttr(src) +
        '" alt="' +
        escapeAttr(altText) +
        '" style="' +
        style +
        '" />';
    } else {
      ensure(value.length <= 4000 && (kind === 'box' || value.length > 0), '请填写 1 至 4000 个字符');
      const style = [
        ...basePos,
        'padding:8px',
        'border-radius:8px',
        kind === 'text' ? 'background-color:transparent' : 'background-color:#eef2ff',
        'color:#1f2937',
        'font-size:16px',
        'font-family:inherit',
        'line-height:1.5',
      ].join(';');
      fragment =
        '<div data-pm-added="1" style="' + style + '">' + (kind === 'text' ? escape(value) : '') + '</div>';
    }
  }

  const position = input.position || 'append';
  ensure(['append', 'prepend', 'before', 'after'].includes(position), '无效的插入位置');

  let insertAt;
  if (input.parent !== undefined && input.parent !== null) {
    const scanned = scanElements(html, false);
    const overrideMap = parseOverridesMap(html);
    const anchor = resolveTarget(html, input.parent, { allowTemplate: false, scannedNodes: scanned });
    if (!allowLocked) {
      const containerToCheck = position === 'before' || position === 'after' ? anchor.parent : anchor;
      if (containerToCheck && effectiveLockedNode(containerToCheck, overrideMap)) {
        throw lockError('目标父容器已锁定，禁止插入元素');
      }
    }
    if (position === 'before') insertAt = anchor.start;
    else if (position === 'after') insertAt = anchor.closeEnd;
    else if (position === 'prepend') {
      ensure(!anchor.isVoid && !anchor.unclosed, '目标容器不支持内部插入');
      insertAt = anchor.end;
    } else {
      ensure(!anchor.isVoid && !anchor.unclosed, '目标容器不支持内部插入');
      insertAt = anchor.closeStart;
    }
  } else {
    const lower = html.toLowerCase();
    if (position === 'prepend') {
      const m = html.match(/<body(?:\s[^>]*)?>/i);
      insertAt = m ? m.index + m[0].length : 0;
    } else {
      const at = lower.lastIndexOf('</body>');
      insertAt = at < 0 ? html.length : at;
    }
  }

  const prefix = insertAt > 0 && html[insertAt - 1] !== '\n' ? '\n' : '';
  const suffix = insertAt < html.length && html[insertAt] !== '\n' ? '\n' : '';
  const after = html.slice(0, insertAt) + prefix + fragment + suffix + html.slice(insertAt);
  const offset = insertAt + prefix.length;
  const created = scanElements(after, false).find((n) => n.start === offset);
  return { html: after, offset, selector: created?.selector || null, tag: created?.name || null };
}

// 脚本生成的节点没有唯一源码偏移，用稳定路径选择器写入覆盖样式。
export function editOverride(html, { selector, style = {} }, { allowLocked = false } = {}) {
  ensure(typeof selector === 'string' && overrideSelector.test(selector), '无效的元素选择器');
  ensure(style && typeof style === 'object' && !Array.isArray(style), '无效的样式');
  if (!allowLocked && effectiveLockedOverride(html, selector)) {
    throw lockError('目标元素或祖先路径已锁定，禁止覆盖样式');
  }
  const entries = Object.entries(style).map(([key, value]) => {
    ensure(
      Object.hasOwn(styles, key) && typeof value === 'string' && styles[key].test(value),
      '无效的样式值',
    );
    return key + ':' + value;
  });
  ensure(entries.length, '尚未修改');
  const tag = /<style\b[^>]*data-pm-overrides[^>]*>([\s\S]*?)<\/style>/i;
  const existing = html.match(tag);
  const rules = parseOverridesMap(html);
  const declarations = rules.get(selector) ?? new Map();
  for (const [key, value] of Object.entries(style)) declarations.set(key, value);
  rules.set(selector, declarations);
  const block =
    '<style data-pm-overrides="1">\n' +
    [...rules]
      .map(
        ([target, decls]) =>
          target +
          ' { ' +
          [...decls].map(([key, value]) => key + ':' + value + '!important').join('; ') +
          ' }',
      )
      .join('\n') +
    '\n</style>\n';
  if (existing)
    return html.slice(0, existing.index) + block + html.slice(existing.index + existing[0].length);
  const lower = html.toLowerCase();
  const at = lower.lastIndexOf('</body>');
  const insertAt = at < 0 ? html.length : at;
  return html.slice(0, insertAt) + block + html.slice(insertAt);
}

export function deleteOverride(html, { selector }, { allowLocked = false } = {}) {
  ensure(typeof selector === 'string' && overrideSelector.test(selector), '无效的元素选择器');
  if (!allowLocked) {
    const nodes = scanElements(html, false);
    const overrideMap = parseOverridesMap(html);
    if (effectiveLockedOverride(html, selector, nodes, overrideMap)) {
      throw lockError('目标元素已锁定，禁止删除');
    }
    const prefix = selector + ' > ';
    for (const sel of overrideMap.keys()) {
      if (sel.startsWith(prefix) && effectiveLockedOverride(html, sel, nodes, overrideMap)) {
        throw lockError('目标元素内部存在已锁定的子元素，禁止删除');
      }
    }
  }
  return editOverride(html, { selector, style: { display: 'none' } }, { allowLocked: true });
}

export function deleteElement(html, input, { allowLocked = false } = {}) {
  const scanned = scanElements(html, false);
  const item = resolveTarget(html, input, { allowTemplate: false, scannedNodes: scanned });
  ensure(!/\sdata-pm-source\s*=/i.test(item.tag), '该元素来自脚本或组件，请通过标注修改');
  ensure(!item.unclosed, '找不到元素结束标签');
  if (!allowLocked) {
    const overrideMap = parseOverridesMap(html);
    if (effectiveLockedNode(item, overrideMap) || hasLockedDescendant(item, scanned, overrideMap)) {
      throw lockError('目标元素或其子树包含已锁定节点，禁止删除');
    }
  }
  return html.slice(0, item.start) + html.slice(item.closeEnd);
}

export function duplicateElement(html, input, { allowLocked = false } = {}) {
  const scanned = scanElements(html, false);
  const item = resolveTarget(html, input, { allowTemplate: false, scannedNodes: scanned });
  ensure(!/\sdata-pm-source\s*=/i.test(item.tag), '该元素来自脚本或组件，请通过标注修改');
  ensure(!item.unclosed, '找不到元素结束标签');
  if (!allowLocked) {
    const overrideMap = parseOverridesMap(html);
    if (effectiveLockedNode(item, overrideMap)) {
      throw lockError('目标元素已锁定，禁止复制');
    }
  }
  const end = item.closeEnd;
  let snippet = html.slice(item.start, end);
  snippet = deduplicateFragmentIds(html, snippet);
  const copy = editElement(
    snippet,
    {
      offset: 0,
      tag: item.name,
      style: { translate: '16px 16px' },
    },
    { allowLocked: true },
  );
  const after = html.slice(0, end) + '\n' + copy + html.slice(end);
  const offset = end + 1;
  const created = scanElements(after, false).find((n) => n.start === offset);
  return { html: after, offset, selector: created?.selector || null, tag: item.name };
}

function stripTranslateFromElementHtml(elementHtml) {
  const nodes = scanElements(elementHtml, false);
  if (!nodes.length || nodes[0].start !== 0) return elementHtml;
  const rootNode = nodes[0];
  const updatedOpen = applyStylesToOpenTag(rootNode.tag, { translate: null });
  return updatedOpen + elementHtml.slice(rootNode.end);
}

// 同级重排（Auto Layout 蓝线拖拽与图层调序）
export function reorderElement(html, input, { allowLocked = false } = {}) {
  const scanned = scanElements(html, false);
  const overrideMap = parseOverridesMap(html);
  const item = resolveTarget(html, input.target ?? input, { allowTemplate: false, scannedNodes: scanned });
  ensure(!item.template && !item.unclosed, '目标元素不支持重排');
  if (!allowLocked) {
    if (effectiveLockedNode(item, overrideMap)) throw lockError('被移动的元素已锁定，禁止重排');
    if (item.parent && effectiveLockedNode(item.parent, overrideMap)) {
      throw lockError('父容器已锁定，禁止重排内部子元素');
    }
  }
  const siblings = item.parent
    ? item.parent.children
    : scanned.filter((n) => !n.template && n.parent === null);
  const currentIdx = siblings.findIndex((s) => s.start === item.start);
  ensure(currentIdx >= 0, '找不到同级节点上下文');

  let anchor = null;
  let placeAfter = false;
  if (input.before_target) {
    anchor = resolveTarget(html, input.before_target, { allowTemplate: false, scannedNodes: scanned });
    ensure((anchor.parent?.start ?? null) === (item.parent?.start ?? null), 'before_target 必须为同一父容器下的兄弟节点');
  } else if (input.after_target) {
    anchor = resolveTarget(html, input.after_target, { allowTemplate: false, scannedNodes: scanned });
    ensure((anchor.parent?.start ?? null) === (item.parent?.start ?? null), 'after_target 必须为同一父容器下的兄弟节点');
    placeAfter = true;
  } else if (Number.isInteger(input.index)) {
    const clamped = Math.max(0, Math.min(siblings.length, input.index));
    if (clamped >= siblings.length) {
      anchor = siblings.at(-1);
      placeAfter = true;
    } else {
      anchor = siblings[clamped];
    }
  } else {
    throw Error('reorder 需要指定 index、before_target 或 after_target');
  }

  let movedHtml = html.slice(item.start, item.closeEnd);
  if (input.clear_translate !== false) movedHtml = stripTranslateFromElementHtml(movedHtml);

  if (anchor.start === item.start) {
    const after = html.slice(0, item.start) + movedHtml + html.slice(item.closeEnd);
    const updated = scanElements(after, false).find((n) => n.start === item.start);
    return { html: after, offset: item.start, selector: updated?.selector || item.selector, tag: item.name };
  }

  const targetInsertPos = placeAfter ? anchor.closeEnd : anchor.start;
  let after;
  let newOffset;
  if (targetInsertPos < item.start) {
    after =
      html.slice(0, targetInsertPos) +
      movedHtml +
      html.slice(targetInsertPos, item.start) +
      html.slice(item.closeEnd);
    newOffset = targetInsertPos;
  } else {
    const withoutItem = html.slice(0, item.start) + html.slice(item.closeEnd);
    const shiftedPos = targetInsertPos - (item.closeEnd - item.start);
    after = withoutItem.slice(0, shiftedPos) + movedHtml + withoutItem.slice(shiftedPos);
    newOffset = shiftedPos;
  }
  const created = scanElements(after, false).find((n) => n.start === newOffset);
  return { html: after, offset: newOffset, selector: created?.selector || null, tag: item.name };
}

// 跨层级移动容器（禁止把父节点移入自身子树）
export function reparentElement(html, input, { allowLocked = false } = {}) {
  const scanned = scanElements(html, false);
  const overrideMap = parseOverridesMap(html);
  const item = resolveTarget(html, input.target ?? input, { allowTemplate: false, scannedNodes: scanned });
  ensure(!item.template && !item.unclosed, '目标元素不支持移入新容器');
  const position = input.position || 'append';
  ensure(['append', 'prepend', 'before', 'after'].includes(position), '无效的放置位置');

  let anchor = null;
  if (input.new_parent !== undefined && input.new_parent !== null && input.new_parent !== 'body') {
    anchor = resolveTarget(html, input.new_parent, { allowTemplate: false, scannedNodes: scanned });
    ensure(
      !(anchor.start >= item.start && anchor.closeEnd <= item.closeEnd),
      '不能将父元素移入自身或其后代子树中',
    );
  }
  if (!allowLocked) {
    if (effectiveLockedNode(item, overrideMap)) throw lockError('目标元素已锁定，禁止移动层级');
    if (item.parent && effectiveLockedNode(item.parent, overrideMap)) {
      throw lockError('原父容器已锁定，禁止移出子元素');
    }
    const targetParent = anchor ? (position === 'before' || position === 'after' ? anchor.parent : anchor) : null;
    if (targetParent && effectiveLockedNode(targetParent, overrideMap)) {
      throw lockError('目标父容器已锁定，禁止移入子元素');
    }
  }

  let movedHtml = html.slice(item.start, item.closeEnd);
  if (input.clear_translate !== false) movedHtml = stripTranslateFromElementHtml(movedHtml);
  if (input.style && Object.keys(input.style).length) {
    const innerNodes = scanElements(movedHtml, false);
    if (innerNodes.length && innerNodes[0].start === 0) {
      movedHtml = applyStylesToOpenTag(innerNodes[0].tag, input.style) + movedHtml.slice(innerNodes[0].end);
    }
  }

  let insertPos;
  if (anchor) {
    if (position === 'before') insertPos = anchor.start;
    else if (position === 'after') insertPos = anchor.closeEnd;
    else if (position === 'prepend') {
      ensure(!anchor.isVoid && !anchor.unclosed, '目标容器不支持内部放置');
      insertPos = anchor.end;
    } else {
      ensure(!anchor.isVoid && !anchor.unclosed, '目标容器不支持内部放置');
      insertPos = anchor.closeStart;
    }
  } else {
    const lower = html.toLowerCase();
    if (position === 'prepend') {
      const m = html.match(/<body(?:\s[^>]*)?>/i);
      insertPos = m ? m.index + m[0].length : 0;
    } else {
      const at = lower.lastIndexOf('</body>');
      insertPos = at < 0 ? html.length : at;
    }
  }

  let after;
  let newOffset;
  if (insertPos <= item.start) {
    after = html.slice(0, insertPos) + movedHtml + html.slice(insertPos, item.start) + html.slice(item.closeEnd);
    newOffset = insertPos;
  } else {
    const withoutItem = html.slice(0, item.start) + html.slice(item.closeEnd);
    const shifted = insertPos - (item.closeEnd - item.start);
    after = withoutItem.slice(0, shifted) + movedHtml + withoutItem.slice(shifted);
    newOffset = shifted;
  }
  const created = scanElements(after, false).find((n) => n.start === newOffset);
  return { html: after, offset: newOffset, selector: created?.selector || null, tag: item.name };
}

// 成组（group）与解组（ungroup）
export function groupElements(html, input, { allowLocked = false } = {}) {
  ensure(Array.isArray(input.targets) && input.targets.length >= 1 && input.targets.length <= 32, '成组需选择 1 至 32 个元素');
  const scanned = scanElements(html, false);
  const overrideMap = parseOverridesMap(html);
  const resolved = input.targets.map((t) => resolveTarget(html, t, { allowTemplate: false, scannedNodes: scanned }));
  const uniqueMap = new Map();
  for (const node of resolved) {
    ensure(!node.template && !node.unclosed, '所选元素不支持成组');
    uniqueMap.set(node.start, node);
  }
  const members = [...uniqueMap.values()].sort((a, b) => a.start - b.start);
  const parentStart = members[0].parent?.start ?? null;
  for (let i = 0; i < members.length; i++) {
    ensure((members[i].parent?.start ?? null) === parentStart, '成组元素必须位于同一父容器下');
    if (i > 0) ensure(members[i].start >= members[i - 1].closeEnd, '成组元素不能存在包含嵌套');
    if (!allowLocked && effectiveLockedNode(members[i], overrideMap)) {
      throw lockError('成组成员包含已锁定元素，禁止成组');
    }
  }
  if (!allowLocked && members[0].parent && effectiveLockedNode(members[0].parent, overrideMap)) {
    throw lockError('父容器已锁定，禁止成组');
  }

  const tag = String(input.tag || 'div').toLowerCase();
  ensure(['div', 'section', 'header', 'footer', 'nav', 'aside', 'article'].includes(tag), '不支持的组容器标签');
  let open = `<${tag} data-pm-added="1" data-pm-group="1" class="pm-group"`;
  if (input.attrs) open = applyAttrsToOpenTag(open + '>', input.attrs).slice(0, -1);
  const groupStyle = input.style && Object.keys(input.style).length ? input.style : { display: 'flex', gap: '12px' };
  open = applyStylesToOpenTag(open + '>', groupStyle);
  const inner = members.map((m) => html.slice(m.start, m.closeEnd)).join('\n');
  const groupHtml = `${open}\n${inner}\n</${tag}>`;

  let cursor = 0;
  const parts = [];
  members.forEach((m, idx) => {
    parts.push(html.slice(cursor, m.start));
    if (idx === 0) parts.push(groupHtml);
    cursor = m.closeEnd;
  });
  parts.push(html.slice(cursor));
  const after = parts.join('');
  const offset = members[0].start;
  const created = scanElements(after, false).find((n) => n.start === offset);
  return { html: after, offset, selector: created?.selector || null, tag };
}

export function ungroupElement(html, input, { allowLocked = false } = {}) {
  const scanned = scanElements(html, false);
  const overrideMap = parseOverridesMap(html);
  const container = resolveTarget(html, input.target ?? input, { allowTemplate: false, scannedNodes: scanned });
  ensure(!container.template && !container.isVoid && !container.unclosed, '目标元素不支持解组');
  ensure(container.children.length > 0, '目标容器没有可解组的子元素');
  if (!allowLocked) {
    if (effectiveLockedNode(container, overrideMap)) {
      throw lockError('组容器已锁定，禁止解组');
    }
    for (const child of container.children) {
      if (effectiveLockedNode(child, overrideMap)) {
        throw lockError('组内包含已锁定成员，禁止解组');
      }
    }
  }
  const inner = html.slice(container.end, container.closeStart).trim();
  const after = html.slice(0, container.start) + inner + html.slice(container.closeEnd);
  return { html: after, offset: container.start, ungrouped_count: container.children.length };
}
