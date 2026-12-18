import { el, box, btn, chip, date, icon } from './elements.mjs';
import { api } from './client.mjs';
import { globalTabs } from './topnav.mjs';

const states = {
  running: ['进行中', 'blue'],
  waiting: ['待确认', 'amber'],
  blocked: ['受阻', 'red'],
  review: ['待复核', 'amber'],
  completed: ['已完成', 'green'],
  cancelled: ['已取消'],
  idle: ['暂无任务'],
  unavailable: ['暂不可用', 'red'],
};
const filters = [
  ['all', '全部'],
  ['running', '进行中'],
  ['action', '待处理'],
  ['completed', '已完成'],
];
const needsAction = ['waiting', 'blocked', 'review', 'unavailable'];
const match = (state, filter) =>
  filter === 'all' || filter === state || (filter === 'action' && needsAction.includes(state));
const view = { filter: 'all', query: '' };

export function library(
  menu,
  status,
  { openPath, projectForm, projectImage, reload, brand, forget, goWorkbench },
) {
  const search = el('input', {
    type: 'search',
    placeholder: '搜索项目或目录',
    'aria-label': '搜索项目或目录',
    value: view.query,
  });
  const tabs = box('row filters');
  const list = box('project-list');
  const toolbar = el(
    'header',
    'topbar library-bar',
    brand(),
    globalTabs('projects', { onWorkbench: goWorkbench, onProjects: reload }),
    el('label', 'library-search', icon('search'), search),
    btn('', reload, 'icon', 'refresh', '刷新项目'),
    btn('打开本地项目', projectForm, 'button secondary', 'folder'),
  );
  let selected;
  const rows = menu.paths.map((project) => {
    const { path, name, hosts, key } = project;
    const state = el('span', 'state');
    const updated = el('span', 'activity');
    const title = el(
      'span',
      'project-title',
      el('strong', { className: 'truncate', title: name }, name),
      state,
    );
    const source = el('span', 'sources', hosts.length ? hosts.join('、') : '本地目录');
    const entry = btn(
      [
        projectImage(project),
        el('span', 'project-info', title, el('span', { className: 'small truncate', title: path }, path)),
        el('span', 'project-meta', source, updated),
      ],
      (e) => {
        if (!e.detail || e.pointerType === 'touch') return openPath(path);
        selected?.setAttribute('aria-pressed', 'false');
        selected = entry;
        selected.setAttribute('aria-pressed', 'true');
      },
      'project-entry',
    );
    entry.ondblclick = () => openPath(path);
    entry.setAttribute('aria-pressed', 'false');
    entry.title = '双击打开 ' + name;
    const card = box(
      'project-card',
      entry,
      !hosts.length && btn('', () => forget(project), 'icon forget', 'x', '从最近项目移除 ' + name),
    );
    const row = { card, project };
    async function load() {
      try {
        const summary = await api('summary', { key });
        if (!Object.hasOwn(states, summary.status)) throw Error();
        row.state = summary.status;
        row.updated = summary.updated;
      } catch {
        row.state = 'unavailable';
        row.updated = project.updated;
      }
      state.replaceChildren(chip(...states[row.state]));
      updated.textContent = row.updated ? date(row.updated, true) : '暂无活动';
      if (list.isConnected) paint();
    }
    row.load = load;
    return row;
  });
  function paint() {
    const term = view.query.toLowerCase().trim();
    if (!selected?.isConnected)
      rows.sort((a, b) => (b.updated || b.project.updated) - (a.updated || a.project.updated));
    const found = rows.filter(({ project: p }) =>
      [p.name, p.path, ...p.hosts].some((s) => s.toLowerCase().includes(term)),
    );
    const shown = found.filter((row) => match(row.state, view.filter));
    for (const tab of tabs.children) tab.setAttribute('aria-pressed', String(tab.value === view.filter));
    const empty = !rows.length
      ? '未发现已安装 PM Studio 的项目。可在宿主中安装后刷新，或打开已安装的本地目录。'
      : rows.some((row) => !row.state)
        ? '正在读取项目状态…'
        : '没有符合条件的项目';
    if (!shown.length) list.replaceChildren(...(status && !rows.length ? [] : [box('empty', empty)]));
    else {
      list.querySelector('.empty')?.remove();
      const visible = new Set(shown.map((r) => r.card));
      for (const node of [...list.children]) if (!visible.has(node)) node.remove();
      shown.forEach(({ card }, index) => {
        if (list.children[index] !== card) list.insertBefore(card, list.children[index] || null);
      });
    }
  }
  for (const [key, label] of filters) {
    const tab = btn(
      label,
      () => {
        view.filter = key;
        paint();
      },
      '',
    );
    tab.value = key;
    tabs.append(tab);
  }
  search.oninput = () => {
    view.query = search.value;
    paint();
  };
  search.onkeydown = (e) => {
    if (e.key === 'Enter' && !e.isComposing) list.querySelector('.project-entry')?.click();
  };
  paint();
  if (!status || status.getAttribute('role') === 'alert') for (const row of rows) row.load();
  return el(
    'div',
    'library-page',
    toolbar,
    el(
      'main',
      'content library',
      box('heading library-heading', el('h1', '', '我的项目', el('span', 'count', menu.paths.length)), tabs),
      menu.warning && box('notice', menu.warning),
      el('div', { className: 'project-status', 'aria-live': 'polite' }, status),
      list,
    ),
  );
}
