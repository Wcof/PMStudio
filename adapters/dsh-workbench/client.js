window.__ModuleLoader__.load({
  id: '@local/pm-studio-workbench',
  factory(require) {
    const React = require('react');
    const h = React.createElement;
    const { useEffect, useState } = React;
    const PREFIX = '/pm-studio-workbench';
    const styles = {
      page: {
        padding: '24px',
        display: 'flex',
        flexDirection: 'column',
        gap: '16px',
        color: 'var(--dsw-alias-label-primary)',
        minHeight: '100%',
        overflow: 'auto',
      },
      header: {
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: '12px',
        flexWrap: 'wrap',
      },
      title: { margin: 0, fontSize: '20px', fontWeight: 600 },
      muted: { color: 'var(--dsw-alias-label-secondary)', fontSize: '13px' },
      grid: {
        display: 'grid',
        gridTemplateColumns: 'repeat(auto-fit, minmax(280px, 1fr))',
        gap: '14px',
        alignItems: 'start',
      },
      card: {
        border: '1px solid var(--dsw-alias-border-l1)',
        background: 'var(--dsw-alias-bg-layer-1)',
        borderRadius: '12px',
        padding: '14px',
        display: 'flex',
        flexDirection: 'column',
        gap: '10px',
        minWidth: 0,
      },
      cardTitle: {
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: '8px',
        margin: 0,
        fontSize: '15px',
      },
      list: { display: 'flex', flexDirection: 'column', gap: '2px', maxHeight: '360px', overflow: 'auto' },
      item: {
        display: 'flex',
        flexDirection: 'column',
        gap: '4px',
        padding: '9px 0',
        borderBottom: '1px solid var(--dsw-alias-border-l1)',
      },
      row: { display: 'flex', alignItems: 'center', gap: '8px', flexWrap: 'wrap' },
      link: {
        border: 0,
        background: 'transparent',
        color: 'var(--dsw-alias-brand-primary)',
        cursor: 'pointer',
        padding: 0,
        font: 'inherit',
        fontSize: '13px',
      },
      button: {
        border: '1px solid var(--dsw-alias-border-l2)',
        background: 'var(--dsw-alias-bg-layer-1)',
        color: 'var(--dsw-alias-label-primary)',
        borderRadius: '8px',
        padding: '6px 10px',
        cursor: 'pointer',
        font: 'inherit',
      },
      input: {
        flex: 1,
        minWidth: 0,
        border: '1px solid var(--dsw-alias-border-l2)',
        background: 'var(--dsw-alias-bg-base)',
        color: 'var(--dsw-alias-label-primary)',
        borderRadius: '8px',
        padding: '7px 9px',
        font: 'inherit',
      },
      metrics: { display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(110px, 1fr))', gap: '8px' },
      metric: {
        border: '1px solid var(--dsw-alias-border-l1)',
        background: 'var(--dsw-alias-bg-layer-2)',
        borderRadius: '9px',
        padding: '9px',
        display: 'flex',
        flexDirection: 'column',
        gap: '2px',
      },
      metricValue: { fontSize: '20px', fontWeight: 600 },
      error: { color: 'var(--dsw-alias-state-error-primary)', fontSize: '13px' },
    };
    const pluginName = (data, id) =>
      data?.plugins?.find((plugin) => plugin.id === id)?.name || id;
    const label = (value) =>
      ({
        open: '未完成',
        done: '已完成',
        snoozed: '暂缓',
        running: '进行中',
        waiting_input: '等待输入',
        waiting_capability: '缺少能力',
        failed: '失败',
        completed: '已完成',
        cancelled: '已取消',
        blocked: '受阻',
      })[value] || value;
    const tone = (value) =>
      value === 'failed' || value === 'blocked'
        ? 'var(--dsw-alias-state-error-primary)'
        : ['waiting_input', 'waiting_capability'].includes(value)
          ? 'var(--dsw-alias-state-warn-primary)'
          : value === 'completed' || value === 'done'
            ? 'var(--dsw-alias-state-success-primary)'
            : 'var(--dsw-alias-label-secondary)';

    function WorkbenchIcon({ size = 18 }) {
      return h(
        'svg',
        { viewBox: '0 0 24 24', width: size, height: size, 'aria-hidden': true, fill: 'none', stroke: 'currentColor', strokeWidth: 1.75, strokeLinecap: 'round', strokeLinejoin: 'round' },
        h('path', { d: 'M12 3 2 8l10 5 10-5zM2 12l10 5 10-5M2 16l10 5 10-5' }),
      );
    }

    function WorkbenchPage() {
      const [data, setData] = useState(null);
      const [error, setError] = useState('');
      const [busy, setBusy] = useState(false);
      const [title, setTitle] = useState('');
      const [dispatch, setDispatch] = useState('');
      const load = async () => {
        try {
          const response = await fetch(PREFIX + '/home', { credentials: 'same-origin' });
          const value = await response.json();
          if (!response.ok) throw new Error(value.error || '无法读取工作台');
          setData(value);
          setError('');
        } catch (e) {
          setError(e.message || String(e));
        }
      };
      const act = async (tool, input) => {
        if (busy) return;
        setBusy(true);
        try {
          const response = await fetch(PREFIX + '/action', {
            method: 'POST',
            credentials: 'same-origin',
            headers: { 'content-type': 'application/json' },
            body: JSON.stringify({ tool, input }),
          });
          const value = await response.json();
          if (!response.ok) throw new Error(value.error || '操作失败');
          await load();
        } catch (e) {
          setError(e.message || String(e));
        } finally {
          setBusy(false);
        }
      };
      useEffect(() => {
        load();
      }, []);
      if (!data) {
        return h(
          'div',
          { style: styles.page },
          error
            ? h(
                'div',
                { style: styles.row },
                h('span', { style: styles.error }, error),
                h('button', { style: styles.button, onClick: load }, '重试'),
              )
            : h('span', { style: styles.muted }, '正在读取 PM Studio 工作台…'),
        );
      }
      const notifications = data.notifications || [];
      const todos = data.todos || [];
      const tasks = data.tasks || [];
      const metrics = data.metrics || [];
      const projects = data.projects || [];
      const openTodos = todos.filter((item) => item.status !== 'done');
      const submitTodo = async (event) => {
        event.preventDefault();
        const value = title.trim();
        if (!value) return;
        setTitle('');
        await act('workbench_todo_create', { title: value });
      };
      const submitDispatch = async (event) => {
        event.preventDefault();
        const value = dispatch.trim();
        if (!value) return;
        setDispatch('');
        await act('workbench_requests', { action: 'create', scope: 'personal', kind: 'workbench', prompt: value });
      };
      const enabledPlugins = (data.plugins || []).filter((plugin) => plugin.enabled !== false);
      const contributedViews = enabledPlugins.flatMap((plugin) =>
        (plugin.contributes?.views || []).map((view) => ({ ...view, plugin })),
      );
      const contributedCommands = enabledPlugins.flatMap((plugin) =>
        (plugin.contributes?.commands || []).map((command) => ({ ...command, plugin })),
      );
      return h(
        'div',
        { style: styles.page },
        h(
          'div',
          { style: styles.header },
          h(
            'div',
            null,
            h('h1', { style: styles.title }, 'PM Studio 工作台'),
            h('span', { style: styles.muted }, '人的待办与 Agent 任务分开；消息、待办、任务由插件协议提供。'),
          ),
          h(
            'div',
            { style: styles.row },
            h('span', { style: styles.muted }, `未读 ${data.counts?.notifications_unread ?? 0} · 待办 ${data.counts?.todos_open ?? 0} · Agent 待处理 ${data.counts?.tasks_action ?? 0}`),
            h('button', { style: styles.button, disabled: busy, onClick: load }, '刷新'),
          ),
        ),
        error && h('span', { style: styles.error }, error),
        h(
          'section',
          { style: styles.card },
          h('h2', { style: styles.cardTitle }, '向 Agent 派单'),
          h(
            'form',
            { style: styles.row, onSubmit: submitDispatch },
            h('input', {
              style: styles.input,
              value: dispatch,
              placeholder: '一句话告诉 Agent 要做什么',
              'aria-label': '向 Agent 派单',
              onChange: (event) => setDispatch(event.target.value),
            }),
            h('button', { style: styles.button, type: 'submit', disabled: busy }, '提交派单'),
          ),
        ),
        h(
          'section',
          { style: styles.card },
          h('h2', { style: styles.cardTitle }, '插件视图与快捷指令', h('span', { style: styles.muted }, contributedViews.length + ' 个视图 · ' + contributedCommands.length + ' 条指令')),
          contributedViews.length
            ? h(
                'div',
                { style: styles.list },
                contributedViews.map((view) =>
                  h(
                    'div',
                    { key: view.plugin.id + ':' + view.id, style: styles.item },
                    h('strong', null, view.title),
                    h('span', { style: styles.muted }, view.plugin.name + ' · ' + view.slot + ' · ' + view.entry),
                  ),
                ),
              )
            : h('span', { style: styles.muted }, '没有已启用插件贡献的视图'),
          contributedCommands.length
            ? h(
                'div',
                { style: styles.row },
                contributedCommands.map((command) =>
                  h(
                    'button',
                    {
                      key: command.plugin.id + ':' + command.id,
                      style: styles.button,
                      onClick: () =>
                        command.tool
                          ? act('workbench_plugin_call', { plugin: command.plugin.id, tool: command.tool, input: {} })
                          : act('workbench_requests', {
                              action: 'create',
                              scope: 'personal',
                              kind: 'workbench',
                              prompt: (command.prompt_template || command.title).replace('{{input}}', '（来自 DSH 快捷指令）'),
                              source_plugin: command.plugin.id,
                            }),
                    },
                    command.title,
                  ),
                ),
              )
            : null,
        ),
        h(
          'div',
          { style: styles.grid },
          h(
            'section',
            { style: styles.card },
            h('h2', { style: styles.cardTitle }, '消息与通知', h('span', { style: styles.muted }, notifications.length)),
            notifications.length
              ? h(
                  'div',
                  { style: styles.list },
                  notifications.slice(0, 20).map((item) =>
                    h(
                      'div',
                      { key: item.key, style: styles.item },
                      h(
                        'div',
                        { style: styles.row },
                        h('strong', null, item.title),
                        h('span', { style: { ...styles.muted, color: tone(item.severity === 'error' ? 'failed' : item.severity === 'warning' ? 'waiting_input' : '') } }, pluginName(data, item.plugin)),
                      ),
                      item.summary && h('span', { style: styles.muted }, item.summary),
                      h(
                        'div',
                        { style: styles.row },
                        item.route &&
                          h(
                            'button',
                            {
                              style: styles.link,
                              onClick: () => act('workbench_notification_action', { id: item.key, action: 'read' }),
                            },
                            item.read ? '标为未读' : '标为已读',
                          ),
                        h(
                          'button',
                          {
                            style: styles.link,
                            onClick: () => act('workbench_notification_action', { id: item.key, action: 'archive' }),
                          },
                          '归档',
                        ),
                      ),
                    ),
                  ),
                )
              : h('span', { style: styles.muted }, '暂无消息通知'),
          ),
          h(
            'section',
            { style: styles.card },
            h('h2', { style: styles.cardTitle }, '我的待办', h('span', { style: styles.muted }, openTodos.length)),
            h('span', { style: styles.muted }, '待办由人完成；Agent 任务不能在待办里勾选。'),
            h(
              'form',
              { style: styles.row, onSubmit: submitTodo },
              h('input', {
                style: styles.input,
                value: title,
                placeholder: '添加人的待办',
                'aria-label': '新建待办',
                onChange: (event) => setTitle(event.target.value),
              }),
              h('button', { style: styles.button, type: 'submit', disabled: busy }, '添加'),
            ),
            todos.length
              ? h(
                  'div',
                  { style: styles.list },
                  todos.slice(0, 20).map((item) =>
                    h(
                      'div',
                      { key: item.key, style: styles.item },
                      h(
                        'div',
                        { style: styles.row },
                        h('input', {
                          type: 'checkbox',
                          checked: item.status === 'done',
                          'aria-label': item.status === 'done' ? '重新打开待办 ' + item.title : '完成待办 ' + item.title,
                          onChange: () =>
                            act('workbench_todo_update', {
                              id: item.id,
                              plugin: item.plugin,
                              status: item.status === 'done' ? 'open' : 'done',
                            }),
                        }),
                        h('span', { style: item.status === 'done' ? { ...styles.muted, textDecoration: 'line-through' } : undefined }, item.title),
                      ),
                      h('span', { style: styles.muted }, [pluginName(data, item.plugin), item.due ? '截止 ' + item.due : null].filter(Boolean).join(' · ')),
                    ),
                  ),
                )
              : h('span', { style: styles.muted }, '还没有人的待办'),
          ),
          h(
            'section',
            { style: styles.card },
            h('h2', { style: styles.cardTitle }, 'Agent 任务', h('span', { style: styles.muted }, tasks.length)),
            h('span', { style: styles.muted }, '由 Agent 宿主执行与验收；工作台只展示状态和下一步。'),
            tasks.length
              ? h(
                  'div',
                  { style: styles.list },
                  tasks.slice(0, 20).map((item) =>
                    h(
                      'div',
                      { key: item.key, style: styles.item },
                      h(
                        'div',
                        { style: styles.row },
                        h('strong', null, item.title),
                        h('span', { style: { ...styles.muted, color: tone(item.status) } }, label(item.status)),
                      ),
                      h('span', { style: styles.muted }, [item.project_name || pluginName(data, item.plugin), item.stage ? label(item.stage) : null].filter(Boolean).join(' · ')),
                      item.next_action && h('span', { style: styles.muted }, item.next_action),
                    ),
                  ),
                )
              : h('span', { style: styles.muted }, '暂无 Agent 任务'),
          ),
          h(
            'section',
            { style: styles.card },
            h('h2', { style: styles.cardTitle }, '统计指标'),
            metrics.length
              ? h(
                  'div',
                  { style: styles.metrics },
                  metrics.map((item) =>
                    h(
                      'div',
                      { key: item.key, style: styles.metric },
                      h('span', { style: styles.muted }, item.label),
                      h('span', { style: styles.metricValue }, String(item.value), item.unit ? ' ' + item.unit : ''),
                      item.detail && h('span', { style: styles.muted }, item.detail),
                      h('span', { style: styles.muted }, pluginName(data, item.plugin)),
                    ),
                  ),
                )
              : h('span', { style: styles.muted }, '暂无指标'),
          ),
          h(
            'section',
            { style: styles.card },
            h('h2', { style: styles.cardTitle }, '项目', h('span', { style: styles.muted }, projects.length)),
            projects.length
              ? h(
                  'div',
                  { style: styles.list },
                  projects.slice(0, 12).map((project) =>
                    h(
                      'div',
                      { key: project.key, style: styles.item },
                      h('strong', null, project.name),
                      h(
                        'span',
                        { style: styles.muted },
                        [project.tasks ? project.tasks + ' 个任务' : null, project.needs_action ? project.needs_action + ' 项待处理' : null, project.docs ? project.docs + ' 份文档' : null, project.prototypes ? project.prototypes + ' 套原型' : null].filter(Boolean).join(' · ') || '暂无内容',
                      ),
                    ),
                  ),
                )
              : h('span', { style: styles.muted }, '还没有已安装 PM Studio 的项目'),
          ),
        ),
      );
    }

    return {
      inject: ['slots'],
      apply(ctx) {
        ctx.slots.inject('main', () =>
          ctx.slots.register({ name: 'main', key: 'pm-studio-workbench' }, WorkbenchPage),
        );
        ctx.slots.inject('sidebar.panellist', () =>
          ctx.slots.register(
            { name: 'sidebar.panellist', id: 'pm-studio-workbench', order: 20, label: 'PM Studio' },
            WorkbenchIcon,
          ),
        );
      },
    };
  },
});
