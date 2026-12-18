import { el, box, btn, small, icon, label } from './elements.mjs';
import { prototypeView } from './prototype.mjs';
import { library } from './library.mjs';
import { workbenchView, disposeWorkbenchFrames } from './workbench.mjs';
import { globalTabs } from './topnav.mjs';
import { api } from './client.mjs';
import { render, titleFor, artifactName } from './view.mjs';
import { projectTabs, projectNav, isBuiltinTab, pluginTabFrame, sidebarPanelViews } from './slots.mjs';
import { prdView } from './prd_view.mjs';
import { discoveryView } from './discovery_view.mjs';
import { verifyView } from './verify_view.mjs';

const app = document.querySelector('#app'),
  dialog = document.querySelector('dialog'),
  toast = document.querySelector('#toast');
const taskSections = {
  tasks: '任务列表',
  review: '交付验收',
  knowledge: '研究与决策',
  events: '执行记录',
};
const sections = {
  ...taskSections,
  docs: '文档',
  discovery: '调研',
  verify: '验收',
};
const parents = { task: 'tasks', doc: 'docs', record: 'knowledge' };
const detailTitles = { task: '任务详情', doc: '阅读文档', record: '资料详情', review: '验收详情' };
let canvas,
  data,
  workbench,
  workbenchError,
  menu = { paths: [] },
  route,
  stale,
  toastTimer,
  refreshing = false,
  busy = false,
  serial = 0,
  slotFrames = [],
  prdViewInstance = null,
  catalogLoading = false;
const row = (...items) => box('row', items);
function recovery(message, retry) {
  return el(
    'div',
    { className: 'notice recovery', role: 'alert' },
    el('span', '', message),
    btn('重试', retry, 'link', 'refresh'),
  );
}
const close = () => {
  if (!busy) dialog.close();
};
function notify(message) {
  toast.textContent = message;
  toast.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (toast.hidden = true), 3500);
}
async function copy(text, message = '已复制') {
  try {
    await navigator.clipboard.writeText(text);
    notify(message);
  } catch {
    const field = el('textarea', { readOnly: true, rows: 5, 'aria-label': '复制内容' }, text);
    modal('手动复制', field);
    field.select();
  }
}
function modal(title, ...children) {
  dialog.replaceChildren(
    box('heading', el('h2', { id: 'dialog-title' }, title), btn('', close, 'icon', 'x', '关闭')),
    ...children,
  );
  if (!dialog.open) dialog.showModal();
  dialog.querySelector('input,textarea')?.focus();
}
dialog.oncancel = (e) => {
  if (busy) e.preventDefault();
};
function canLeave() {
  if (!canvas?.dirty()) return true;
  notify('请先保存或取消画布中的修改，等待保存完成');
  return false;
}
function disposeCanvas() {
  canvas?.dispose();
  canvas = null;
  disposeWorkbenchFrames();
}
function disposeSlots() {
  for (const frame of slotFrames) frame.destroy?.();
  slotFrames = [];
}
function go(page, id = '', board, anchor = '') {
  if (page === 'cover') return makeCover(id, board);
  if (!canLeave()) return;
  if (page === 'canvas') page = 'designs';
  if (page === route.page && id === route.id && !board && anchor === (route.anchor || '')) return;
  history.replaceState({ ...route, y: scrollY }, '');
  route = { key: data.key, page, id, board, filter: route.filter, anchor };
  history.pushState(route, '');
  draw();
}
const brand = () => box('brand', el('span', 'logo', icon('layers')), el('span', 'brand-name', 'PM Studio'));
function navigation(items, selected, title, cls) {
  return el(
    'nav',
    { 'aria-label': title, className: cls },
    Object.entries(items).map(([key, name]) => {
      const tab = btn(name, () => go(key), 'nav-item', cls === 'primary-nav' ? key : null);
      if (key === selected) tab.setAttribute('aria-current', 'page');
      return tab;
    }),
  );
}
function slotOptions(view) {
  return {
    project: data ? { key: data.key, name: data.name } : null,
    theme: document.documentElement.dataset.theme || 'light',
    notify,
    dispatchRequest: async (payload) => {
      await api('workbench_action', {
        tool: 'workbench_requests',
        input: {
          action: 'create',
          scope: 'project',
          project_root: data.root,
          kind: payload.kind || 'workbench',
          prompt: payload.prompt,
          source_plugin: view.pluginId,
          target: payload.target || null,
        },
      });
      notify('已向 Agent 派单');
      refresh();
      return { dispatched: true };
    },
    callPluginTool: async (tool, input) =>
      api('workbench_action', {
        tool: 'workbench_plugin_call',
        input: { plugin: view.pluginId, tool, input },
      }),
    navigate: (target) => go(target.page || 'tasks', target.id || '', undefined, target.anchor || ''),
  };
}
function slotFrame(view) {
  const frame = pluginTabFrame(view, slotOptions(view));
  slotFrames.push(frame);
  return frame.element;
}
function draw(y = 0) {
  const recheck = canvas?.changed() && route.page !== 'designs';
  disposeCanvas();
  disposeSlots();
  prdViewInstance?.dispose();
  prdViewInstance = null;
  app.classList.add('project-open');
  const { page, id } = route;
  const tabs = projectTabs(workbench?.plugins);
  const tab = tabs.find((item) => item.page === page);
  const designs = page === 'designs';
  const section = parents[page] || page;
  const primary =
    tab?.page || (section === 'docs' ? 'docs' : section === 'designs' ? 'designs' : 'tasks');
  const isDetail = Boolean(parents[page] || (page === 'review' && id));
  const title = isDetail ? detailTitles[page] : sections[section] || tab?.title || page;
  document.title = data.name + ' · ' + title + ' · PM Studio';
  const heading = el('h1', isDetail ? 'detail-heading' : 'visually-hidden', title);
  const header = el(
    'div',
    'app-header',
    el(
      'header',
      'topbar project-bar',
      box(
        'project-left',
        brand(),
        globalTabs('projects', {
          onWorkbench: () => showWorkbench(true),
          onProjects: allProjects,
        }),
        el('span', 'bar-divider'),
        box(
          'identity',
          btn(icon('prev'), allProjects, 'return-home', null, '返回我的项目'),
          el('strong', { className: 'truncate project-name', title: data.root }, data.name),
          btn('', () => copy(data.root), 'icon copy-root', 'copy', '复制项目路径'),
        ),
      ),
      projectNav(tabs, primary, (next) => go(next)),
      box(
        'tools',
        btn(
          [el('span', '', '搜索'), el('kbd', '', menu.mac ? '⌘ K' : 'Ctrl K')],
          searchMenu,
          'search',
          'search',
          '搜索项目',
        ),
        btn('', refresh, 'icon', 'refresh', '刷新'),
      ),
    ),
  );
  const pageHeading = isDetail
    ? box(
        'detail-head',
        btn(sections[section], () => go(section), 'link', 'prev', '返回' + sections[section]),
        heading,
      )
    : heading;
  const warning = data.warnings.length
    ? box(
        'notice',
        data.warnings.map((w) => box('', w)),
      )
    : null;
  const main = el(
    'main',
    'content ' + section,
    primary === 'tasks' && navigation(taskSections, section, '任务资料', 'task-nav'),
    pageHeading,
    stale,
    warning,
  );
  if (designs) {
    canvas = prototypeView(data, route, go);
    main.append(canvas.element);
  } else if (page === 'doc') {
    const document = data.docs.find((item) => item.path === route.id);
    if (document) {
      prdViewInstance = prdView(data, document, { go, copy, onRefresh: refresh, notify, route });
      main.append(prdViewInstance.element);
    } else {
      main.append(box('empty', '此记录已不可用，请返回文档列表'));
    }
  } else if (page === 'discovery') {
    main.append(discoveryView(data, { go, copy, onRefresh: refresh, notify }).element);
  } else if (page === 'verify') {
    main.append(verifyView(data, { go, copy, onRefresh: refresh, notify }).element);
  } else if (tab && !isBuiltinTab(tab)) {
    main.append(el('section', 'slot-tab', heading, slotFrame(tab)));
  } else {
    main.append(
      render(data, route, {
        go,
        copy,
        onRefresh: refresh,
        onFilter: (value) => (route.filter = value),
      }),
    );
  }
  const sideViews = sidebarPanelViews(workbench?.plugins);
  if (sideViews.length) {
    main.append(
      el(
        'aside',
        'slot-sidebar',
        sideViews.map((view) => el('section', 'slot-sidebar-panel', el('h2', '', view.title), slotFrame(view))),
      ),
    );
  }
  app.replaceChildren(header, main);
  scrollTo(0, y);
  if (recheck) refresh();
  if (!workbench && data) ensurePluginCatalog();
}
async function ensurePluginCatalog() {
  if (workbench || catalogLoading) return;
  catalogLoading = true;
  try {
    const next = await api('workbench');
    if (!workbench) workbench = next;
    if (data && route?.key === data.key) draw(scrollY);
  } catch {
    /* 插件目录暂不可用时保留降级导航 */
  } finally {
    catalogLoading = false;
  }
}
function keepCurrent(message) {
  stale?.remove();
  stale = recovery(message + '。当前显示上次读取的内容。', refresh);
  app.querySelector('main')?.prepend(stale);
}
async function refresh() {
  if (refreshing || !data || busy || !canLeave()) return;
  const seq = ++serial;
  refreshing = true;
  try {
    const next = await api('refresh', { key: data.key });
    if (seq !== serial || dialog.open || !canLeave()) return;
    data = next;
    stale = null;
    draw(scrollY);
    notify('已刷新');
  } catch (e) {
    if (seq === serial) keepCurrent(e.message);
  } finally {
    refreshing = false;
  }
}
function enter(next, state, push = false) {
  serial++;
  stale = null;
  data = next;
  dialog.close();
  route =
    state?.key === next.key && state.page !== 'home'
      ? state
      : { key: next.key, page: 'tasks', id: '', filter: '' };
  if (push || !state) history.pushState(route, '');
  else history.replaceState(route, '');
  draw(route.y);
}
function formFor(action, submit, ...fields) {
  const error = el('p', { role: 'alert' });
  const save = el('button', { className: 'button', type: 'submit' }, action);
  const form = el(
    'form',
    'stack',
    fields,
    error,
    box('actions', btn('取消', close, 'button secondary'), save),
  );
  form.onsubmit = async (e) => {
    e.preventDefault();
    if (busy) return;
    const values = Object.fromEntries(new FormData(form));
    busy = true;
    serial++;
    for (const control of form.elements) control.disabled = true;
    save.textContent = '请稍候…';
    error.textContent = '';
    try {
      await submit(values);
    } catch (e) {
      error.textContent = e.message;
    } finally {
      busy = false;
      for (const control of form.elements) control.disabled = false;
      save.textContent = action;
    }
  };
  return form;
}
function projectForm() {
  const input = el('input', {
    name: 'path',
    required: true,
    placeholder: '粘贴本地目录的绝对路径',
    'aria-label': '项目目录',
  });
  const choose = btn(
    '选择目录',
    async () => {
      choose.disabled = true;
      try {
        const result = await api('pick');
        if (result.path) input.value = result.path;
      } catch (e) {
        form.querySelector('[role=alert]').textContent = e.message;
      } finally {
        choose.disabled = false;
      }
    },
    'button secondary',
    'folder',
  );
  const form = formFor(
    '打开项目',
    async (values) => enter(await api('open', { path: values.path.trim() })),
    box('field', '项目目录', row(input, menu.mac && choose)),
  );
  modal('打开本地项目', form);
  return form;
}
async function openPath(path, state) {
  if (busy) return;
  const seq = ++serial;
  const notice = app.querySelector('.project-status');
  const name = menu.paths.find((p) => p.path === path)?.name || path;
  notice?.replaceChildren(small('正在打开 ' + name + '…'));
  try {
    const next = await api('open', { path });
    if (seq === serial) enter(next, state);
  } catch (e) {
    if (seq !== serial) return;
    notice?.replaceChildren(recovery(name + ' 暂时无法打开。' + e.message, () => openPath(path, state)));
  }
}
function projectImage(project) {
  const cover = el(
    'span',
    { className: 'project-image', 'aria-hidden': true },
    icon('folder'),
    el('span', 'monogram', project.name.slice(0, 2).toUpperCase()),
  );
  const image = el('img', {
    alt: '',
    loading: 'lazy',
    draggable: 'false',
    decoding: 'async',
    onload: () => cover.replaceChildren(image),
    onerror: () => {
      image.remove();
      cover.title = '暂无可用封面';
    },
  });
  cover.append(image);
  image.src = '/cover/' + project.key;
  return cover;
}
async function makeCover(dir, id) {
  const project = data;
  notify('正在生成项目封面…');
  try {
    const cover = await api('cover', { key: project.key, dir, id });
    if (project !== data) return;
    data.cover = cover;
    canvas?.updateCover();
    notify('已生成封面，本次工作台运行期间可用');
  } catch (e) {
    notify(e.message);
  }
}
async function forget(project) {
  if (busy) return;
  const seq = ++serial;
  try {
    await api('forget', { path: project.path });
    if (seq !== serial) return;
    menu.paths = menu.paths.filter((p) => p.key !== project.key);
    landing();
  } catch (e) {
    if (seq === serial) notify(e.message);
  }
}
function allProjects() {
  showProjects(true);
}
function landing(status) {
  document.title = '我的项目 · PM Studio';
  app.classList.remove('project-open');
  app.replaceChildren(
    library(menu, status, {
      brand,
      forget,
      openPath,
      projectImage,
      projectForm,
      goWorkbench: () => showWorkbench(true),
      reload: () => showProjects(false),
    }),
  );
}
function searchMenu() {
  if (!data) return app.querySelector('.library-search input')?.focus();
  const input = el('input', {
    type: 'search',
    placeholder: '搜索任务、文档、画板、资料或交付',
    'aria-label': '关键词',
  });
  const results = box('results');
  const entries = [
    ...data.tasks.map((t) => [titleFor(t), '任务', 'task', t.id, '', t.contract.goal]),
    ...data.docs.map((d) => [d.title, '文档', 'doc', d.path, '', d.body]),
    ...data.designs.flatMap((d) => d.boards.map((b) => [b.title, '画板', 'canvas', d.dir, b.id])),
    ...data.records.map(({ record: r }) => [r.title, label(r.kind), 'record', r.id, '', r.body]),
    ...data.artifacts.map((a) => [artifactName(data, a), '验收', 'review', a.id, '', a.path]),
  ];
  input.oninput = () => {
    const query = input.value.toLowerCase().trim();
    const found = entries.filter((entry) => entry.some((v) => v?.toLowerCase().includes(query)));
    results.replaceChildren(
      ...found.map(([title, kind, page, id, b]) =>
        btn(
          [small(kind), el('span', 'truncate', title), icon('arrow')],
          () => {
            close();
            go(page, id, b);
          },
          'command-item',
        ),
      ),
    );
    if (!found.length) results.append(box('empty', '没有匹配结果'));
  };
  input.onkeydown = (e) => {
    if (e.key === 'Escape' && !e.isComposing) {
      e.preventDefault();
      close();
    }
    if (!e.isComposing && e.key === 'Enter') results.querySelector('button')?.click();
  };
  input.oninput();
  modal('搜索项目', input, results);
}
window.addEventListener('keydown', (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    if (!dialog.open) searchMenu();
  }
});
function drawWorkbench(y = 0) {
  disposeCanvas();
  app.classList.remove('project-open');
  document.title = '工作台 · PM Studio';
  app.replaceChildren(
    workbenchView(workbench, {
      error: workbenchError,
      onOpenProjects: () => showProjects(true),
      onOpenProject: (root) => openProjectRoute(root, 'tasks', ''),
      onOpenRoute: openRouteFromWorkbench,
      onAction: workbenchAction,
      onRefresh: () => refreshWorkbench(),
      notify,
      onCopy: copy,
      onPluginCall: (pluginId, tool, input) =>
        api('workbench_action', {
          tool: 'workbench_plugin_call',
          input: { plugin: pluginId, tool, input },
        }),
      onPluginDispatch: async (view, payload) => {
        await api('workbench_action', {
          tool: 'workbench_requests',
          input: {
            action: 'create',
            scope: 'personal',
            kind: payload.kind || 'workbench',
            prompt: payload.prompt,
            source_plugin: view.pluginId || view.plugin?.id || null,
            target: payload.target || null,
          },
        });
        await refreshWorkbench();
      },
      onNavigate: (target) => {
        if (target.page === 'projects') showProjects(true);
        else if (target.page === 'workbench') showWorkbench(false);
      },
    }),
  );
  scrollTo(0, y);
}
async function loadWorkbench(seq) {
  try {
    const next = await api('workbench');
    if (seq !== serial) return;
    workbench = next;
    workbenchError = null;
  } catch (e) {
    if (seq !== serial) return;
    workbenchError = e.message;
  }
  if (!data && route?.page === 'workbench') drawWorkbench();
}
async function showWorkbench(push = true) {
  if (!canLeave()) return;
  close();
  disposeCanvas();
  const seq = ++serial;
  data = null;
  stale = null;
  route = { key: null, page: 'workbench', id: '', filter: '' };
  if (push) history.pushState(route, '');
  else history.replaceState(route, '');
  workbench = null;
  workbenchError = null;
  drawWorkbench();
  await loadWorkbench(seq);
}
async function showProjects(push = true) {
  if (!canLeave()) return;
  close();
  disposeCanvas();
  const seq = ++serial;
  data = null;
  stale = null;
  route = { key: null, page: 'projects', id: '', filter: '' };
  if (push) history.pushState(route, '');
  else history.replaceState(route, '');
  landing(small('正在检索本机会话…'));
  scrollTo(0, 0);
  try {
    const next = await api('list');
    if (seq !== serial) return;
    menu = next;
    landing();
  } catch (e) {
    if (seq === serial) landing(recovery(e.message, () => showProjects(false)));
  }
}
async function refreshWorkbench() {
  if (busy || !canLeave()) return;
  const seq = ++serial;
  busy = true;
  try {
    const next = await api('workbench');
    if (seq !== serial) return;
    workbench = next;
    workbenchError = null;
    if (!data && route?.page === 'workbench') drawWorkbench(scrollY);
    notify('已刷新');
  } catch (e) {
    if (seq !== serial) return;
    workbenchError = e.message;
    if (!data && route?.page === 'workbench') drawWorkbench(scrollY);
    notify(e.message);
  } finally {
    busy = false;
  }
}
async function workbenchAction(tool, input, message = '已更新') {
  if (busy) return;
  busy = true;
  try {
    await api('workbench_action', { tool, input });
    const next = await api('workbench');
    workbench = next;
    workbenchError = null;
    if (!data && route?.page === 'workbench') drawWorkbench(scrollY);
    notify(message);
  } catch (e) {
    notify(e.message);
  } finally {
    busy = false;
  }
}
async function openProjectRoute(root, page = 'tasks', id = '') {
  if (busy || !canLeave()) return;
  const seq = ++serial;
  busy = true;
  try {
    const next = await api('open', { path: root });
    if (seq !== serial) return;
    busy = false;
    enter(next, { key: next.key, page, id, filter: '' }, true);
  } catch (e) {
    if (seq === serial) notify(e.message);
  } finally {
    busy = false;
  }
}
function openRouteFromWorkbench(target) {
  if (!target || !target.project) return;
  const project = (workbench?.projects || []).find((item) => item.key === target.project);
  if (!project) {
    notify('对应项目已不可用，请刷新工作台');
    return;
  }
  openProjectRoute(project.root, target.page || 'tasks', target.id || '');
}
async function initialize(state) {
  disposeCanvas();
  const seq = ++serial;
  data = null;
  workbench = null;
  workbenchError = null;
  route = null;
  scrollTo(0, 0);
  if (state?.key) {
    route = state;
    landing(small('正在检索本机会话…'));
    try {
      const next = await api('list');
      if (seq !== serial) return;
      menu = next;
      landing();
      const path = menu.paths.find((p) => p.key === state.key)?.path;
      if (path) await openPath(path, state);
      else await showWorkbench(false);
    } catch {
      if (seq === serial) landing(recovery('项目列表读取失败', () => showProjects(false)));
    }
    return;
  }
  if (state?.page === 'projects') {
    await showProjects(false);
    return;
  }
  await showWorkbench(false);
}
window.onpopstate = (e) => {
  if (busy || dialog.open || !canLeave()) {
    history.pushState(route, '');
    return;
  }
  const state = e.state;
  if (!state || state.page === 'workbench') {
    showWorkbench(false);
    return;
  }
  if (state.page === 'projects') {
    showProjects(false);
    return;
  }
  if (!data || state.key !== data.key) return initialize(state);
  if (data) {
    route = state;
    draw(route.y);
  }
};
window.addEventListener('pagehide', disposeCanvas);
window.addEventListener('pageshow', (e) => {
  if (e.persisted && route?.page === 'designs') draw(scrollY);
});
history.scrollRestoration = 'manual';
initialize(history.state);
if ('serviceWorker' in navigator && location.protocol === 'http:') {
  navigator.serviceWorker.register('./offline.mjs').catch(() => {});
}
