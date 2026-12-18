import { el, box, btn, small, chip, date, icon, label } from './elements.mjs';
import { brand, globalTabs } from './topnav.mjs';
import { createPluginFrame, enabledPluginViews, pluginPermissionLabel } from './plugin_host.mjs';

const pluginName = (home, id) =>
  home?.plugins?.find((plugin) => plugin.id === id)?.name || id;
const sourceName = (source) =>
  ({ builtin: '内置', declarative: '声明式', process: '进程', mcp: 'MCP', slot: '插槽', invalid: '无效' })[source] || source;
const severityTone = (severity) =>
  severity === 'error' ? 'red' : severity === 'warning' ? 'amber' : '';
const kindLabel = (kind) =>
  ({ message: '消息', system: '系统', task: '任务', review: '待复核' })[kind] || kind || '消息';
const statusTone = (status) =>
  status === 'failed' || status === 'blocked'
    ? 'red'
    : ['waiting_input', 'waiting_capability'].includes(status)
      ? 'amber'
      : status === 'completed'
        ? 'green'
        : status === 'cancelled'
          ? ''
          : 'blue';
const countOf = (items, test) => items.filter(test).length;

function card(title, count, className, ...children) {
  return el(
    'section',
    'wb-card' + (className ? ' ' + className : ''),
    box(
      'heading',
      el('h2', '', title, count != null && el('span', 'count', count)),
      null,
    ),
    ...children,
  );
}

function empty(text) {
  return box('empty', text);
}

function notificationItem(home, item, handlers) {
  const read = Boolean(item.read);
  const open = item.route
    ? btn('查看', () => handlers.onOpenRoute(item.route), 'link', 'arrow')
    : null;
  const toggle = btn(
    read ? '标为未读' : '标为已读',
    () =>
      handlers.onAction('workbench_notification_action', {
        id: item.key,
        action: read ? 'unread' : 'read',
      }),
    'link',
  );
  const archive = btn(
    '归档',
    () =>
      handlers.onAction('workbench_notification_action', {
        id: item.key,
        action: 'archive',
      }),
    'link',
  );
  return el(
    'article',
    'wb-item' + (read ? '' : ' unread'),
    box(
      'wb-item-head',
      el('span', 'wb-dot', read ? '' : '·'),
      el('strong', 'truncate', item.title),
      chip(kindLabel(item.kind), severityTone(item.severity)),
    ),
    item.summary && el('p', 'wb-summary', item.summary),
    box(
      'wb-meta',
      small([item.source || pluginName(home, item.plugin), date(item.time, true)].filter(Boolean).join(' · ')),
      box('wb-item-actions', open, toggle, archive),
    ),
  );
}

function todoItem(home, item, handlers) {
  const done = item.status === 'done';
  const check = btn(
    '',
    () =>
      handlers.onAction('workbench_todo_update', {
        id: item.id,
        plugin: item.plugin,
        status: done ? 'open' : 'done',
      }),
    'wb-check' + (done ? ' done' : ''),
    done ? 'ok' : null,
    done ? '重新打开待办 ' + item.title : '完成待办 ' + item.title,
  );
  const meta = [
    pluginName(home, item.plugin),
    item.due ? '截止 ' + item.due : null,
    item.priority && item.priority !== 'normal' ? (item.priority === 'high' ? '高优先级' : '低优先级') : null,
  ].filter(Boolean);
  return el(
    'article',
    'wb-todo' + (done ? ' done' : ''),
    check,
    box(
      'wb-todo-body',
      el('strong', 'truncate', item.title),
      item.notes && el('p', 'wb-summary', item.notes),
      box('wb-meta', small(meta.join(' · '))),
    ),
  );
}

function taskItem(home, item, handlers) {
  const route = item.route;
  const request = item.workbench_request;
  const requestStatus = request?.status;
  const statusText = requestStatus === 'pending' ? '待认领' : requestStatus === 'claimed' ? '已认领' : label(item.status);
  const lease = request?.lease_expires_at
    ? Math.max(0, Math.ceil((request.lease_expires_at - Date.now()) / 60000)) + ' 分钟后到期'
    : null;
  const requestActions = request
    ? box(
        'wb-item-actions wb-request-actions',
        btn(
          '复制认领提示',
          () =>
            handlers.onCopy?.(
              `请用 pm-studio workbench_requests 认领派单：action=claim，id=${request.id}，actor=<你的名字>，run_id=<你的 run id>`,
              '已复制认领提示',
            ),
          'link',
        ),
        requestStatus === 'pending' || requestStatus === 'claimed'
          ? btn(
              '取消派单',
              () =>
                handlers.onAction('workbench_requests', {
                  action: 'cancel',
                  id: request.id,
                  scope: request.scope,
                  ...(request.scope === 'project' && request.project_root ? { project_root: request.project_root } : {}),
                  reason: '用户在工作台取消',
                }),
              'link',
            )
          : null,
        requestStatus === 'claimed'
          ? btn(
              '超时释放',
              () =>
                handlers.onAction('workbench_requests', {
                  action: 'force_release',
                  id: request.id,
                  scope: request.scope,
                  ...(request.scope === 'project' && request.project_root ? { project_root: request.project_root } : {}),
                }),
              'link',
            )
          : null,
      )
    : null;
  return el(
    'article',
    'wb-item wb-task-item',
    box(
      'wb-item-head',
      el('strong', 'truncate', item.title),
      chip(statusText, requestStatus === 'pending' ? 'amber' : requestStatus === 'claimed' ? 'blue' : statusTone(item.status)),
    ),
    box(
      'wb-meta',
      small(
        [item.project_name || pluginName(home, item.plugin), item.stage ? label(item.stage) : null, lease]
          .filter(Boolean)
          .join(' · '),
      ),
      route && !request && btn('打开任务', () => handlers.onOpenRoute(route), 'link', 'arrow'),
    ),
    item.next_action && el('p', 'wb-summary', item.next_action),
    requestActions,
  );
}

function metricCard(home, item) {
  return el(
    'div',
    'wb-metric' + (item.tone ? ' ' + item.tone : ''),
    small(item.label),
    el('strong', '', String(item.value), item.unit && el('span', 'wb-unit', item.unit)),
    item.detail && small(item.detail),
    small(pluginName(home, item.plugin)),
  );
}

function projectRow(home, project, handlers) {
  return btn(
    [
      el(
        'span',
        'wb-project-body',
        el('strong', 'truncate', project.name),
        small(
          [
            project.tasks ? project.tasks + ' 个任务' : null,
            project.needs_action ? project.needs_action + ' 项待处理' : null,
            project.docs ? project.docs + ' 份文档' : null,
            project.prototypes ? project.prototypes + ' 套原型' : null,
          ]
            .filter(Boolean)
            .join(' · ') || '暂无内容',
        ),
      ),
      project.updated ? small(date(project.updated, true)) : null,
      icon('arrow'),
    ],
    () => handlers.onOpenProject(project.root),
    'wb-project-row',
    null,
    '打开项目 ' + project.name,
  );
}

function pluginsPanel(home, handlers) {
  const plugins = home.plugins || [];
  const path = el('input', {
    type: 'text',
    placeholder: '本地插件目录绝对路径（包含 plugin.json）',
    'aria-label': '插件目录',
  });
  const install = btn(
    '安装插件',
    async () => {
      const source = path.value.trim();
      if (!source) return handlers.notify('请填写插件目录的绝对路径');
      await handlers.onAction(
        'workbench_plugin_install',
        { source },
        '插件已安装',
      );
    },
    'button secondary',
    'plus',
  );
  const rows = plugins.map((plugin) => {
    const toggle = btn(
      plugin.enabled ? '禁用' : '启用',
      () =>
        handlers.onAction('workbench_plugin_set_enabled', {
          id: plugin.id,
          enabled: !plugin.enabled,
        }),
      'link',
    );
    const remove =
      plugin.source === 'builtin'
        ? null
        : btn(
            '移除',
            () => handlers.onAction('workbench_plugin_remove', { id: plugin.id }),
            'link',
          );
    const mcpState = plugin.mcp ? 'MCP · 懒加载' : null;
    return el(
      'article',
      'wb-plugin',
      box(
        'wb-item-head',
        el('strong', 'truncate', plugin.name),
        chip(plugin.enabled ? '已启用' : '已禁用', plugin.enabled ? 'green' : ''),
        chip('v' + plugin.protocol, 'blue'),
        chip(pluginPermissionLabel(plugin), ['process', 'mcp'].includes(plugin.runtime_kind) ? 'amber' : 'green'),
        chip(sourceName(plugin.source)),
      ),
      box(
        'wb-meta',
        small(
          [
            plugin.id,
            plugin.version,
            (plugin.capabilities || []).join('、'),
            'Skill ' + (plugin.skill_count ?? (plugin.skills || []).length),
            mcpState,
          ]
            .filter(Boolean)
            .join(' · '),
        ),
        box('wb-item-actions', toggle, remove),
      ),
      plugin.description && small(plugin.description),
      plugin.error && el('p', 'wb-error', plugin.error),
    );
  });
  return [
    box(
      'heading',
      small('主体只保留首页、核心和协议；消息、待办、任务、文档、原型通过插件接入。'),
      null,
    ),
    box('wb-install', path, install),
    el('div', 'wb-plugin-list', rows),
  ];
}

function mockPanel() {
  return card(
    '自定义区域',
    '示例',
    'span-5',
    small('以下为示例数据，用于展示后续插件卡片与个人自定义区域；接入后由协议约束规范。'),
    el(
      'div',
      'wb-mock',
      el(
        'div',
        'wb-mock-box',
        box('wb-mock-head', el('strong', '', '今日安排'), chip('示例')),
        el(
          'ul',
          'wb-mock-list',
          el('li', '', el('span', 'wb-mock-time', '09:30'), '需求评审'),
          el('li', '', el('span', 'wb-mock-time', '14:00'), '用户访谈'),
          el('li', '', el('span', 'wb-mock-time', '16:30'), '交付复核'),
        ),
      ),
      el(
        'div',
        'wb-mock-box',
        box('wb-mock-head', el('strong', '', '本周节奏'), chip('示例')),
        el(
          'div',
          'wb-bars',
          ...[38, 62, 46, 78, 58, 32, 22].map((_, index) =>
            el('span', 'wb-bar b' + (index + 1)),
          ),
        ),
        small('示例数据，后续由日程/统计插件提供'),
      ),
    ),
  );
}

function dispatchBar(home, handlers) {
  const project = el(
    'select',
    { 'aria-label': '派单目标项目' },
    el('option', { value: '' }, '个人工作台（不限项目）'),
    ...(home.projects || []).map((item) =>
      el('option', { value: item.root || '' }, item.name || '未命名项目'),
    ),
  );
  const input = el('input', {
    type: 'text',
    placeholder: '一句话告诉 Agent 要做什么…',
    'aria-label': '向 Agent 派单',
  });
  const submit = el('button', { className: 'button', type: 'submit' }, '提交派单');
  const form = el(
    'form',
    'wb-dispatch-form',
    project,
    input,
    submit,
  );
  form.onsubmit = async (event) => {
    event.preventDefault();
    const prompt = input.value.trim();
    if (!prompt) return;
    const target = project.value;
    input.value = '';
    await handlers.onAction(
      'workbench_requests',
      {
        action: 'create',
        kind: 'workbench',
        prompt,
        ...(target ? { scope: 'project', project_root: target } : { scope: 'personal' }),
      },
      '已向 Agent 派单',
    );
  };
  return el(
    'section',
    'wb-dispatch',
    el('h2', '', '向 Agent 派单'),
    small('一句话发起：提交后进入 Agent 任务列表，由外部宿主按 workbench_requests 认领执行。'),
    form,
  );
}

let activeHomeFrames = [];

export function disposeWorkbenchFrames() {
  for (const frame of activeHomeFrames) frame.destroy?.();
  activeHomeFrames = [];
}

export function workbenchView(home, handlers) {
  disposeWorkbenchFrames();
  const header = el(
    'header',
    'topbar workbench-bar',
    brand(),
    globalTabs('workbench', {
      onWorkbench: () => {},
      onProjects: handlers.onOpenProjects,
    }),
    box('tools', btn('', handlers.onRefresh, 'icon', 'refresh', '刷新工作台')),
  );
  if (!home) {
    const status = handlers.error
      ? el(
          'div',
          { className: 'notice recovery', role: 'alert' },
          el('span', '', handlers.error),
          btn('重试', handlers.onRefresh, 'link', 'refresh'),
        )
      : box('empty', '正在读取工作台…');
    return el(
      'div',
      'library-page workbench-page',
      header,
      el(
        'main',
        'content workbench',
        box('wb-intro', box('wb-greeting', el('h1', '', '工作台'), small('你的职业工作台'))),
        status,
      ),
    );
  }
  const now = new Date();
  const hour = now.getHours();
  const greeting = hour < 6 ? '夜深了' : hour < 12 ? '早上好' : hour < 18 ? '下午好' : '晚上好';
  const dateText = new Intl.DateTimeFormat('zh-CN', {
    timeZone: 'Asia/Shanghai',
    year: 'numeric',
    month: 'long',
    day: 'numeric',
    weekday: 'long',
  }).format(now);
  const projects = home.projects || [];
  const metrics = home.metrics || [];
  const activeProjects =
    metrics.find((metric) => metric.key === 'pm-tasks:projects_active')?.value ??
    projects.length;
  const stats = [
    ['未读通知', home.counts?.notifications_unread ?? 0, '条', (home.counts?.notifications_unread ?? 0) > 0],
    ['Agent 任务待处理', home.counts?.tasks_action ?? 0, '项', (home.counts?.tasks_action ?? 0) > 0],
    ['未完成待办', home.counts?.todos_open ?? 0, '项', (home.counts?.todos_open ?? 0) > 0],
    ['活跃项目', activeProjects, '个', false],
  ];
  const intro = box(
    'wb-intro',
    box('wb-greeting', el('h1', '', '工作台'), small(greeting + ' · ' + dateText)),
  );
  const statsView = el(
    'section',
    'wb-stats-section',
    el('h2', 'wb-stats-title', '统计指标'),
    el(
      'div',
      'wb-stats',
      stats.map(([title, value, unit, warning]) =>
        el(
          'div',
          'wb-stat' + (warning ? ' warning' : ''),
          small(title),
          el('strong', '', String(value), el('span', 'wb-unit', unit)),
        ),
      ),
    ),
  );
  const warning = home.warnings?.length
    ? box('notice', home.warnings.map((item) => box('', item)))
    : null;

  const homeCardViews = enabledPluginViews(home.plugins || [], 'home-card');
  const homeCards = homeCardViews.map((view) => {
    const frame = createPluginFrame(view, {
      project: null,
      theme: document.documentElement.dataset.theme || 'light',
      notify: handlers.notify,
      dispatchRequest: async (payload) => handlers.onPluginDispatch?.(view, payload),
      callPluginTool: async (tool, input) => handlers.onPluginCall?.(view.pluginId, tool, input),
      navigate: (target) => handlers.onNavigate?.(target),
    });
    activeHomeFrames.push(frame);
    return el(
      'section',
      'wb-plugin-card',
      box(
        'wb-plugin-card-head',
        el('h3', '', view.title),
        small([view.pluginName, 'v' + (view.plugin?.protocol || 2), pluginPermissionLabel(view.plugin)].filter(Boolean).join(' · ')),
      ),
      frame.element,
    );
  });
  const pluginCommands = (home.plugins || [])
    .filter((plugin) => plugin.enabled !== false)
    .flatMap((plugin) => (plugin.contributes?.commands || []).map((command) => ({ ...command, plugin })));
  const commandBar = pluginCommands.length
    ? el(
        'section',
        'wb-commands',
        el('h2', '', '插件快捷指令'),
        box(
          'wb-command-list',
          pluginCommands.map((command) =>
            btn(
              command.title,
              async () => {
                if (command.tool) await handlers.onPluginCall?.(command.plugin.id, command.tool, {});
                else
                  await handlers.onPluginDispatch?.({
                    pluginId: command.plugin.id,
                    pluginName: command.plugin.name,
                    title: command.title,
                    prompt: (command.prompt_template || command.title).replace('{{input}}', '（来自工作台快捷指令）'),
                  }, { prompt: (command.prompt_template || command.title).replace('{{input}}', '（来自工作台快捷指令）') });
              },
              'button secondary',
              null,
              command.description || command.title,
            ),
          ),
        ),
      )
    : null;

  const notifications = (home.notifications || []).filter(
    (item) => item.kind !== 'task',
  );
  const notificationCard = card(
    '消息与通知',
    notifications.length,
    'span-5',
    notifications.length
      ? box(
          'wb-list',
          notifications.slice(0, 8).map((item) => notificationItem(home, item, handlers)),
        )
      : empty('暂无消息通知'),
  );

  const openTodos = (home.todos || []).filter((item) => item.status !== 'done');
  const doneCount = countOf(home.todos || [], (item) => item.status === 'done');
  const doneTodos = (home.todos || [])
    .filter((item) => item.status === 'done')
    .slice(0, 3);
  const todoInput = el('input', {
    type: 'text',
    placeholder: '添加人的待办，回车保存',
    'aria-label': '新建待办',
  });
  const todoForm = el(
    'form',
    'wb-todo-form',
    todoInput,
    btn('添加', () => {}, 'button secondary', 'plus'),
  );
  const submitTodo = async (event) => {
    event?.preventDefault?.();
    const title = todoInput.value.trim();
    if (!title) return;
    todoInput.value = '';
    await handlers.onAction('workbench_todo_create', { title }, '已添加待办');
  };
  todoForm.onsubmit = submitTodo;
  todoForm.querySelector('button').type = 'submit';
  const todoCard = card(
    '我的待办',
    openTodos.length,
    'span-4',
    small(
      doneCount
        ? '待办是人的行动，由你完成；已完成 ' + doneCount + ' 项。'
        : '待办是人的行动，由你完成；与 Agent 任务分开。',
    ),
    todoForm,
    openTodos.length || doneTodos.length
      ? box(
          'wb-list',
          [...openTodos.slice(0, 10), ...doneTodos].map((item) =>
            todoItem(home, item, handlers),
          ),
        )
      : empty('今天还没有待办，添加一条开始吧'),
  );

  const tasks = home.tasks || [];
  const actionTasks = tasks.filter((item) => item.needs_action || item.workbench_request);
  const taskCard = card(
    'Agent 任务',
    actionTasks.length,
    'span-3',
    small('由 Agent 宿主执行与验收；这里只展示需要你处理的项。'),
    actionTasks.length
      ? box('wb-list', actionTasks.slice(0, 5).map((item) => taskItem(home, item, handlers)))
      : empty('暂无待处理的 Agent 任务'),
  );

  const projectCard = card(
    '项目',
    projects.length,
    'span-7',
    box(
      'heading',
      small('保留原有项目、任务、文档与原型能力。'),
      btn('全部项目', handlers.onOpenProjects, 'link', 'arrow'),
    ),
    projects.length
      ? box('wb-list', projects.slice(0, 6).map((project) => projectRow(home, project, handlers)))
      : empty('还没有已安装 PM Studio 的项目'),
  );

  const metricsMore = metrics.length
    ? el(
        'details',
        'wb-more span-12',
        el('summary', '', '全部指标'),
        el('div', 'wb-metrics', metrics.map((item) => metricCard(home, item))),
      )
    : null;

  const pluginCount = home.plugins?.length || 0;
  const enabledPlugins = countOf(home.plugins || [], (plugin) => plugin.enabled);
  const pluginsFold = el(
    'details',
    'wb-plugins-fold span-12',
    el(
      'summary',
      '',
      el('span', '', '插件与接入'),
      small(enabledPlugins + '/' + pluginCount + ' 已启用'),
    ),
    el('div', 'wb-plugins-body', ...pluginsPanel(home, handlers)),
  );

  return el(
    'div',
    'library-page workbench-page',
    header,
    el(
      'main',
      'content workbench',
      intro,
      dispatchBar(home, handlers),
      statsView,
      warning,
      homeCards.length ? el('section', 'wb-home-cards', el('h2', 'wb-section-title', '插件卡片'), el('div', 'wb-home-card-grid', homeCards)) : null,
      commandBar,
      el(
        'div',
        'wb-grid',
        notificationCard,
        todoCard,
        taskCard,
        projectCard,
        mockPanel(),
        metricsMore,
        pluginsFold,
      ),
    ),
  );
}
