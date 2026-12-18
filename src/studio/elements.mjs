// 只有第二个参数可以设置属性。项目内容一律作为文本或已构造的节点追加。
export function el(tag, options, ...children) {
  const node = document.createElement(tag);
  if (typeof options === 'string') node.className = options;
  else
    for (const [key, value] of Object.entries(options ?? {})) {
      if (value == null) continue;
      if (key.startsWith('aria-')) {
        node.setAttribute(key, String(value));
        continue;
      }
      if (value === false) continue;
      if (key.startsWith('on') && typeof value === 'function') node.addEventListener(key.slice(2), value);
      else if (key === 'className') node.className = value;
      else node.setAttribute(key, value === true ? '' : String(value));
    }
  for (const value of children.flat(Infinity)) {
    if (value instanceof Node || typeof value === 'string' || typeof value === 'number') node.append(value);
  }
  return node;
}
const paths = {
  prev: 'M15 6l-6 6 6 6',
  layers: 'M12 3 2 8l10 5 10-5zM2 12l10 5 10-5M2 16l10 5 10-5',
  note: 'M4 4h16v13H9l-5 4zM8 9h8m-8 4h5',
  iteration: 'M6 7h10a5 5 0 0 1 0 10H6m4-4-4 4 4 4M9 3 5 7l4 4',

  home: 'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
  tasks: 'M9 5H4v15h16V5h-5M9 3h6v4H9zM8 13l3 3 5-5',
  docs: 'M5 3h9l5 5v13H5zM14 3v6h5M9 13h6m-6 4h5',
  designs: 'M4 7h16v11H4zM8 3v18M16 3v18M2 7h20M2 18h20',
  review: 'M12 2l8 3v6c0 5-4 9-8 11-4-2-8-6-8-11V5zM8 11l3 3 5-5',
  knowledge: 'M12 6Q8 3 3 5v14q5-2 9 1 4-3 9-1V5q-5-2-9 1v14',
  decisions: 'M6 4v12m0-4c0-4 12 2 12-5M3 18a3 3 0 1 0 6 0 3 3 0 1 0-6 0M15 5a3 3 0 1 0 6 0 3 3 0 1 0-6 0',
  events: 'M3 12h4l3-8 4 16 3-8h4',
  folder: 'M3 7V5h7l2 2h9v12H3zM3 10h18',
  search: 'M17 17l4 4M19 11a8 8 0 1 1-16 0 8 8 0 1 1 16 0',
  plus: 'M12 5v14M5 12h14',
  refresh: 'M20 4v6h-6M4 20v-6h6M4 10a8 8 0 0 1 15-2l1 2M4 14l1 2a8 8 0 0 0 15-2',
  arrow: 'M9 6l6 6-6 6',
  expand: 'M6 18 18 6M7 6h11v11',
  down: 'M6 9l6 6 6-6',
  x: 'M6 6l12 12M18 6 6 18',
  ok: 'M5 12l5 5L20 7',
  copy: 'M8 8h12v13H8zM4 16V3h12',
  screen: 'M3 4h18v13H3zM12 17v4m-4 0h8',
};
export function icon(name) {
  const ns = 'http://www.w3.org/2000/svg',
    svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  const p = document.createElementNS(ns, 'path');
  p.setAttribute('d', paths[name] || paths.folder);
  svg.append(p);
  return svg;
}
export function btn(text, fn, cls = 'button', symbol, label) {
  const b = el('button', cls, symbol && icon(symbol), text);
  b.type = 'button';
  b.onclick = fn;
  if (label) {
    b.title = label;
    b.setAttribute('aria-label', label);
  }
  return b;
}
export const box = (cls, ...kids) => el('div', cls, ...kids),
  small = (t) => el('span', 'small', t),
  chip = (text, tone = '') => el('span', 'chip ' + tone, text);
export function date(ts, full = false) {
  return ts
    ? new Intl.DateTimeFormat('zh-CN', {
        timeZone: 'Asia/Shanghai',
        ...(full
          ? {
              year: 'numeric',
              hour: '2-digit',
              minute: '2-digit',
              hour12: false,
            }
          : {}),
        month: '2-digit',
        day: '2-digit',
      }).format(ts)
    : '—';
}
const names = {
  accepted: '已采纳',
  proposed: '待确认',
  constraint: '约束',
  observation: '观察',
  assumption: '假设',
  user_statement: '用户陈述',
  project_document: '项目资料',
  model_inference: '模型推断',
  external_observation: '外部资料',
  tool_call: '工具调用',
  ExplicitCheck: '验收检查',
  unknown: '未知',
  accessibility: '可访问性',
  layout: '页面布局',
  interaction: '交互',

  running: '进行中',
  waiting_input: '待补充信息',
  waiting_capability: '缺少能力',
  failed: '失败',
  error: '出错',
  skipped: '已跳过',
  unavailable: '不可用',
  completed: '已结束',
  cancelled: '已取消',
  verified: '已通过',
  pending: '待复验',
  unregistered: '未登记',
  unreadable: '无法读取',
  knowledge: '知识研究',
  context: '上下文',
  synthesis: '需求综合',
  delivery: '制作交付',
  validation: '验收',
  finish: '结束',
  source: '来源',
  decision: '决策',
  concept: '概念',
  requirement: '需求',
  document: '文档',
  prototype: '原型',
  business_content: '业务内容',
  business_review: '业务评审',
  visual: '视觉评审',
  browser_interaction: '浏览器交互',
  usage: '实际使用',
  verification: '验证',
  setup_probe: '安装探测',
  hook_check: '宿主检查',
  success: '成功',
  succeeded: '成功',
  ok: '成功',
  blocked: '已阻断',
  passed: '通过',
  pass: '通过',
  active: '生效中',
  superseded: '已替代',
};
export const label = (v) => (Object.hasOwn(names, v) ? names[v] : v || '未记录'),
  badge = (v) =>
    chip(
      label(v),
      ['verified', 'success', 'ok', 'succeeded', 'passed', 'pass'].includes(v)
        ? 'green'
        : ['failed', 'error', 'unreadable', 'blocked'].includes(v)
          ? 'red'
          : ['pending', 'waiting_input', 'waiting_capability'].includes(v)
            ? 'amber'
            : v === 'running'
              ? 'blue'
              : '',
    );
function inline(line) {
  return line
    .split(/(`[^`]+`|\*\*[^*]+\*\*)/g)
    .map((part, i) =>
      i % 2
        ? part.startsWith('`')
          ? el('code', '', part.slice(1, -1))
          : el('strong', '', part.slice(2, -2))
        : part,
    );
}
export function markdown(body) {
  const article = el('article', 'markdown');
  let pre, list, table;
  for (const line of body.split(/\r?\n/)) {
    if (line.startsWith('```')) {
      if (pre) pre = null;
      else {
        pre = el('pre');
        article.append(pre);
      }
      list = table = null;
      continue;
    }
    if (pre) {
      pre.append(line + '\n');
      continue;
    }
    if (line.startsWith('|')) {
      if (/^\|[ :|-]+$/.test(line)) continue;
      const tag = table ? 'td' : 'th';
      if (!table) {
        table = el('table');
        article.append(box('scroll', table));
      }
      table.append(
        el(
          'tr',
          '',
          line
            .replace(/^\||\|\s*$/g, '')
            .split('|')
            .map((c) => el(tag, '', inline(c.trim()))),
        ),
      );
      list = null;
      continue;
    }
    table = null;
    if (/^[-*] /.test(line)) {
      if (!list) {
        list = el('ul');
        article.append(list);
      }
      list.append(el('li', '', inline(line.slice(2))));
      continue;
    }
    list = null;
    const heading = line.match(/^(#{1,6}) (.*)/);
    if (heading) article.append(el('h' + Math.min(heading[1].length + 1, 5), '', inline(heading[2])));
    else if (line.trim()) article.append(el('p', '', inline(line)));
  }
  return article;
}
