// 插件视图宿主：浏览器侧 pm-studio-plugin-v2 postMessage 桥接（沙箱 iframe，无 allow-same-origin）
// 与 Node 侧内置 pm-prototypes 画布进程适配器。两端共享同一文件，但不在顶层导入 node:*。

export function enabledPluginViews(plugins, slot) {
  return (plugins || [])
    .filter((plugin) => plugin.enabled !== false)
    .flatMap((plugin) =>
      (plugin.contributes?.views || [])
        .filter((view) => view.slot === slot)
        .map((view) => ({
          ...view,
          pluginId: plugin.id,
          pluginName: plugin.name,
          plugin,
        })),
    )
    .toSorted((a, b) => (a.order ?? 100) - (b.order ?? 100));
}

export function pluginPermissionLabel(plugin) {
  return plugin?.permission_label ||
    (['process', 'mcp'].includes(plugin?.runtime_kind) ? '本地进程 · 宿主同权限' : '只读/沙箱视图');
}

function frameUrl(view, token) {
  const safe = String(view.entry).split('/').map(encodeURIComponent).join('/');
  return `/plugin-view/${encodeURIComponent(view.pluginId)}/${safe}#pm_channel=${encodeURIComponent(token)}`;
}

export function createPluginFrame(view, options = {}) {
  const frame = document.createElement('iframe');
  const token = Array.from(crypto.getRandomValues(new Uint32Array(4)))
    .map((value) => value.toString(16).padStart(8, '0'))
    .join('');
  frame.className = 'plugin-frame ' + (options.className || '');
  frame.setAttribute('sandbox', 'allow-scripts allow-forms');
  frame.setAttribute('referrerpolicy', 'no-referrer');
  frame.setAttribute('loading', 'lazy');
  frame.title = `${view.title} · ${view.pluginName || view.pluginId} 插件视图`;
  frame.src = frameUrl(view, token);
  let destroyed = false;
  let lastHeight = 0;
  const context = () => ({
    project: options.project
      ? { key: options.project.key || null, name: options.project.name || null }
      : null,
    theme: options.theme || document.documentElement.dataset.theme || 'light',
    plugin: {
      id: view.pluginId,
      name: view.pluginName,
      version: view.plugin?.version || '',
      view: { id: view.id, title: view.title, slot: view.slot },
    },
  });
  const reply = (msg, ok, result, error) => {
    if (destroyed) return;
    frame.contentWindow?.postMessage(
      {
        protocol: 'pm-studio-plugin-v2',
        channel: token,
        request_id: msg.request_id ?? null,
        ok,
        result: ok ? result ?? null : undefined,
        error: ok ? undefined : String(error || '操作失败'),
      },
      '*',
    );
  };
  const receive = async (event) => {
    if (destroyed || event.source !== frame.contentWindow) return;
    const msg = event.data;
    if (!msg || typeof msg !== 'object') return;
    if (msg.protocol !== 'pm-studio-plugin-v2' || msg.channel !== token) return;
    const payload = msg.payload && typeof msg.payload === 'object' ? msg.payload : {};
    try {
      if (msg.action === 'getContext') {
        return reply(msg, true, context());
      }
      if (msg.action === 'notify') {
        options.notify?.(String(payload.text || payload.message || '').slice(0, 500));
        return reply(msg, true, { shown: true });
      }
      if (msg.action === 'resize') {
        const height = Math.max(120, Math.min(2400, Math.round(Number(payload.height) || 0)));
        lastHeight = height;
        frame.style.height = height + 'px';
        return reply(msg, true, { height });
      }
      if (msg.action === 'dispatchRequest') {
        const result = await options.dispatchRequest?.({
          prompt: String(payload.prompt || payload.text || '').slice(0, 4000),
          kind: payload.kind || 'workbench',
          target: payload.target || null,
        });
        return reply(msg, true, result ?? { dispatched: true });
      }
      if (msg.action === 'callPluginTool') {
        const tool = String(payload.tool || payload.name || '');
        const input = payload.input || payload.arguments || {};
        const result = await options.callPluginTool?.(tool, input);
        return reply(msg, true, result ?? null);
      }
      if (msg.action === 'navigate') {
        options.navigate?.({ page: payload.page || '', id: payload.id || '', anchor: payload.anchor || '' });
        return reply(msg, true, { navigated: true });
      }
      return reply(msg, false, null, '未知的插件桥接动作');
    } catch (error) {
      reply(msg, false, null, error?.message || error);
    }
  };
  window.addEventListener('message', receive);
  const observer =
    typeof ResizeObserver === 'undefined'
      ? null
      : new ResizeObserver(() => {
          // 高度由 iframe 内 resize 动作或样式控制；观察器只保证移动端不溢出。
          if (!destroyed && lastHeight === 0) frame.style.minHeight = '120px';
        });
  observer?.observe(frame);
  return {
    element: frame,
    token,
    destroy() {
      destroyed = true;
      window.removeEventListener('message', receive);
      observer?.disconnect();
      frame.remove();
    },
  };
}

// ── Node 侧：内置 pm-prototypes 适配器（从 projects.mjs 迁入的进程生命周期）────────────

let canvasConfig = null;
const canvasProcesses = new Map();

export function configureCanvasHost(config) {
  canvasConfig = config;
}

export function releaseCanvas(key, dir, owner) {
  const name = key + ':' + dir;
  const child = canvasProcesses.get(name);
  if (child?.owners.delete(owner) && !child.owners.size) {
    canvasProcesses.delete(name);
    child.kill();
  }
}

export function stopCanvasHost() {
  for (const child of canvasProcesses.values()) child.kill();
  canvasProcesses.clear();
}

export function canvasHostCount() {
  return canvasProcesses.size;
}

/**
 * 启动或复用同一目录的嵌入画布进程。调用前 projects.mjs 已确认项目与目录有效；
 * 这里在 spawn 之前核对 pm-prototypes 插件当前启用状态（禁用则 PLUGIN_DISABLED）。
 */
export async function acquireCanvas({ key, dir, owner = 'window', root }) {
  if (!canvasConfig) throw Error('画布插件宿主未初始化');
  if (!(await canvasConfig.isPrototypeEnabled())) {
    throw Error('PLUGIN_DISABLED：插件 pm-prototypes 已禁用，请在插件管理中启用后重试');
  }
  const id = key + ':' + dir;
  const open = canvasProcesses.get(id);
  if (open) {
    open.owners.add(owner);
    return open.ready;
  }
  if (canvasProcesses.size >= 8) throw Error('同时打开的画布过多，请关闭其他画布后重试');
  const { spawn } = await import('node:child_process');
  const path = await import('node:path');
  const child = spawn(
    process.execPath,
    [
      path.join(import.meta.dirname, 'canvas/server.mjs'),
      '--root',
      root,
      '--studio-origin',
      canvasConfig.studioOrigin,
      '--no-open',
      '--',
      dir,
    ],
    { stdio: ['ignore', 'pipe', 'ignore'] },
  );
  child.owners = new Set([owner]);
  canvasProcesses.set(id, child);
  child.ready = new Promise((resolve, reject) => {
    const timer = setTimeout(fail, 12000);
    function fail() {
      clearTimeout(timer);
      child.kill();
      reject(Error('画布启动失败，请检查原型文件后重试'));
    }
    child.once('error', fail);
    child.once('exit', () => {
      if (canvasProcesses.get(id) === child) canvasProcesses.delete(id);
      clearTimeout(timer);
      reject(Error('画布已关闭，请重新打开'));
    });
    let line = '';
    child.stdout.setEncoding('utf8');
    child.stdout.on('data', (chunk) => {
      line += chunk;
      if (line.length > 4096) return fail();
      if (!line.includes('\n')) return;
      try {
        const result = JSON.parse(line);
        if (!/^http:\/\/127\.0\.0\.1:\d+\/$/.test(result.canvas)) throw Error('bad url');
        clearTimeout(timer);
        resolve({ url: result.canvas });
      } catch {
        fail();
      }
    });
  });
  return child.ready;
}
