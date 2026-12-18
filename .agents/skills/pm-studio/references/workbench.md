# PM Studio 4.0 工作台与插件协议（v2）

PM Studio 4.0 的默认入口是**工作台首页**：消息通知、人的待办、Agent 任务、统计指标、项目概览与插件状态。主体只保留首页、工作台核心、协议和接入协议；消息、待办、任务、文档、原型都是插件贡献。

`protocol: 1` 清单与原有 5 个内置插件 ID 全量兼容；`protocol: 2` 增加 MCP 懒启动、Skill 渐进披露、`contributes` 视图/指令与沙箱 iframe 桥接。

## 核心边界

- **人的待办（todos）**：面向人的行动，由人创建和完成；可以用 `workbench_todo_create` / `workbench_todo_update`，或安装第三方待办插件。
- **Agent 任务（tasks）**：PM Studio 原有任务，由 Agent 宿主按阶段执行与验收；只读展示在首页，不能像待办一样勾选完成，也不能用 `workbench_todo_update` 修改。
- **消息通知（notifications）**：由各插件产生，核心只保存已读/归档展示状态，不复制插件正文；不保存提示词、参数正文或密钥。
- **统计指标（metrics）**：各插件声明并拥有定义；首页只渲染，避免虚荣指标，优先待处理、待复核、验证与项目状态。
- **插件（plugins）**：声明式插件读取插件目录内的 JSON 数据文件，不执行代码；进程插件通过 stdio JSON-RPC 提供 `snapshot` / `action` / `tool`，3 秒超时。

## 工作台工具

CLI/MCP 共用同一组工具，使用 `pm-studio tools` 查看完整 schema：

| 工具 | 用途 |
| --- | --- |
| `workbench_home` | 读取首页聚合；可传入项目根目录列表，省略时使用当前项目与最近项目 |
| `workbench_plugins` | 列出内置与已安装插件、能力、工具和错误 |
| `workbench_protocol` | 读取协议版本、清单示例、数据格式与 AI 快速接入步骤 |
| `workbench_plugin_install` | 安装本地插件目录（绝对路径），复制到个人工作台并校验 |
| `workbench_plugin_set_enabled` | 启用或禁用插件 |
| `workbench_plugin_remove` | 移除第三方插件；内置插件只能禁用 |
| `workbench_plugin_call` | 调用进程插件 / v2 MCP 插件声明的工具 |
| `workbench_plugin_tools` | 懒启动并返回指定 v2 MCP / v1 进程插件的工具列表（可选 refresh） |
| `workbench_plugin_skill_read` | 按需读取指定插件的 SKILL.md 或 references/ 参考文件（单次 ≤ 256 KiB） |
| `workbench_requests` | 统一工作台派单总线（list/create/claim/renew/release/force_release/complete/reject/cancel，含 canvas 桥接） |
| `workbench_todo_create` | 创建人的待办，默认使用 `local-todos`，可指定待办插件 |
| `workbench_todo_update` | 更新/完成人的待办 |
| `workbench_notification_action` | 标记通知已读、未读、归档或取消归档 |
| `workbench_message_add` | 向本地消息插件添加消息 |

CLI 快速读取（不写项目运行日志）：

```sh
pm-studio workbench-data --input '{}'
pm-studio workbench-action workbench_protocol --input '{}'
pm-studio workbench-action workbench_todo_create --input '{"title":"写周报"}'
```

## 插件清单

在插件目录提供 `plugin.json`：

```json
{
  "protocol": 1,
  "id": "acme-todos",
  "name": "Acme 待办",
  "version": "1.0.0",
  "description": "读取本地 JSON 待办",
  "scope": "personal",
  "runtime": { "kind": "declarative" },
  "capabilities": {
    "todos": true,
    "metrics": true
  }
}
```

- `id`：1 至 64 位小写字母、数字或短横线；全局唯一。
- `scope`：`personal`、`project` 或 `both`。
- `runtime.kind`：`declarative`（默认，只读 JSON 数据）或 `process`（`command` + 可选 `args`，通过 stdio JSON-RPC 通信）。
- `capabilities`：`todos`、`notifications`、`tasks`、`metrics`、`cards`，值为 `true` 或 `{ "file": "相对路径" }`。
- `tools`：进程插件可声明工具名、说明和输入 schema，由 `workbench_plugin_call` 调用。

声明式数据文件默认名：`todos.json`、`messages.json`、`tasks.json`、`metrics.json`、`cards.json`。完整字段示例以 `workbench_protocol` 返回为准。声明式待办支持 `title`、`notes`、`status`、`due`、`priority`、`source_ref`；缺少 `id` 时由核心生成稳定键。

## 进程插件协议

每行一个 JSON-RPC 2.0 对象，stdin 写入请求后关闭，stdout 返回一行结果：

```json
{"jsonrpc":"2.0","id":1,"method":"snapshot","params":{}}
{"jsonrpc":"2.0","id":1,"result":{"todos":[],"notifications":[],"tasks":[],"metrics":[],"cards":[]}}
```

- `snapshot`：返回该插件提供的全部数据；核心按声明能力读取并规范化。
- `action`：`params: { capability: "todo", action: "create" | "update", input: {...} }`，返回创建/更新后的待办对象。
- `tool`：`params: { name: "声明的工具名", input: {...} }`，返回任意 JSON。

## AI 快速接入

1. 调用 `workbench_protocol` 和 `workbench_plugins`，确认协议与现有插件。
2. 在本地目录写 `plugin.json` 和可选数据文件；简单消息/待办/指标/卡片只需声明式 JSON，不需要代码。
3. 需要外部服务或工具时写进程插件 `index.mjs`，实现 `snapshot` / `action` / `tool`。
4. 调用 `workbench_plugin_install` 安装（绝对目录路径）；安装和写操作遵循宿主审批。
5. 用 `workbench_home` 验证首页贡献，用 `workbench_plugin_call` 验证工具。

示例插件见仓库 `examples/workbench-plugins/`。插件目录最多 100 个文件、总计 2 MiB，拒绝符号链接；进程插件在当前用户权限下运行，不是安全沙箱。

## 融入其他宿主

工作台核心与界面分离；DeepSeek Harness 适配见 `adapters/dsh-workbench/`（Host 工具 + Client 主面板）和 `adapters/dsh-workbench-mcp/`（轻量 MCP 工具）。工作台业务插件只依赖工作台协议，不需要知道 DSH 或其他宿主。


## 协议 v2：标准 MCP、Skill 与插槽视图（4.0）

`protocol: 2` 向下兼容全部 v1 字段，并新增 `pack`、`runtime.kind: "mcp" | "slot"`、`mcp`、`skills`、`contributes`；结构体仍 `deny_unknown_fields`，未知字段直接拒绝。`protocol: 1` 只允许 v1 字段（出现 v2 字段会报 `INVALID_INPUT`），其他版本报 `PLUGIN_PROTOCOL_UNSUPPORTED`。

```json
{
  "protocol": 2, "id": "acme-research-mcp", "name": "Acme 调研连接器", "version": "1.0.0",
  "scope": "both", "pack": "community", "runtime": { "kind": "mcp" },
  "mcp": { "transport": "stdio", "command": "node", "args": ["server.mjs"], "timeout_ms": 8000 },
  "skills": [{ "id": "research-guide", "title": "资料检索方法", "summary": "何时调用以及如何输出出处", "path": "skills/research-guide/SKILL.md" }],
  "contributes": {
    "views": [{ "id": "main", "title": "资料检索", "slot": "home-card", "entry": "ui/index.html", "order": 50, "standalone": false }],
    "commands": [{ "id": "quick-search", "title": "快速检索本地资料", "dispatch_kind": "workbench", "prompt_template": "请使用 acme-research-mcp 检索 {{input}} 并汇总出处" }]
  }
}
```

- `mcp.transport: "stdio"`：`command` 非空 ≤300 字符，`args` ≤32 项、每项 ≤500；可选 `cwd` 必须在插件目录内（`safe_relative`），`timeout_ms` 1000..=30000 默认 8000。不得与 `runtime.command/args` 混用。
- `mcp.transport: "http"`：`url` 严格为 `http://(127.0.0.1|localhost):<port>(/path)?`，拒绝 HTTPS、非回环主机、`@` 认证信息与控制字符；`connect-src 'none'` 只约束 iframe，不代替这里的 URL 白名单。
- 禁止在 `plugin.json` 声明 env/密钥；凭证由用户自己的本机环境管理，不写入清单与观测日志。
- `skills` ≤16 项；`title` ≤80 字、`summary` ≤160 字（超限拒绝安装），`path` 指向插件目录内存在的 `.md`，拒绝符号链接、单文件 ≤256 KiB。`workbench_home` / `workbench_plugins` 只返回 `{id,title,summary,path}` 摘要数组，**不返回正文**；需要时调用 `workbench_plugin_skill_read({plugin,skill,reference?})`，`reference` 是同一 Skill 目录下 `references/<safe_relative>`。
- `contributes.views` ≤8：`slot` 只允许 `home-card | project-tab | sidebar-panel`，第三方 `entry` 必须是插件目录内存在的相对 `.html`（拒绝符号链接与路径穿越），第三方禁止 `builtin:` 前缀；仅内置插件可用 `entry: "builtin:<view_id>"`。`contributes.commands` ≤16，可绑定本插件 `tool` 或 `dispatch_kind: "workbench"` + `prompt_template`。
- 内置 7 个官方插件：`local-todos`、`local-inbox`、`pm-tasks`、`pm-documents`、`pm-prototypes`（旧 ID 保留）+ `pm-discovery`、`pm-verify`（新增，默认启用）。`pm-tasks/pm-documents/pm-prototypes/pm-discovery/pm-verify` 以 `project-tab` 贡献项目页插槽，`pm-prototypes` 标记 `standalone: true`。

### MCP 懒启动与连接池

- `workbench_home` / `workbench_plugins` **绝不**启动 `runtime.kind: "mcp"` 的进程，也不对 HTTP 地址探测；静态元数据完全来自 `plugin.json`。
- 首次 `workbench_plugin_tools` 或 `workbench_plugin_call` 才进行标准 MCP 2024-11-05 握手：`initialize` → 读响应 → `notifications/initialized` → `tools/list` / `tools/call`。
- stdio 使用进程内 `McpClientPool`：最多 8 个活跃子进程，空闲 120 秒回收，满池 LRU 淘汰；`workbench_plugin_set_enabled(false)` 或 `workbench_plugin_remove` 立即终止对应子进程。`tools/list` 结果在内存缓存，`refresh: true` 重新询问。
- HTTP 使用 `std::net::TcpStream` 回环 POST，支持 Content-Length 与 chunked，响应上限 2 MiB，超时受 `timeout_ms` 控制。
- `runtime.kind: "process"` 仍是 v1 的一次性 stdio JSON-RPC（snapshot/action/tool，3 秒）；`runtime.kind: "slot"` 无后台进程。

### 沙箱 iframe 与诚实权限声明

- `GET /plugin-view/<plugin_id>/<relative_path>` 仅在插件已安装且 `enabled === true` 时提供；canonicalize + 前缀检查 + 拒绝符号链接，白名单静态 MIME（html/css/js/mjs/json/svg/png/jpg/jpeg/webp）。
- 响应头：`Content-Security-Policy: sandbox allow-scripts allow-forms; default-src 'none'; script-src <origin>/plugin-view/<id>/ 'unsafe-inline'; style-src <origin>/plugin-view/<id>/ 'unsafe-inline'; img-src <origin>/plugin-view/<id>/ data: blob:; font-src <origin>/plugin-view/<id>/ data:; connect-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors <origin>`。**绝不**授予 `allow-same-origin`，iframe 源为不透明 `null`，`connect-src 'none'` 禁止它直接 fetch `/api/*` 或外网。
- 宿主挂载时生成一次性 `channel_token`，通过 URL fragment `#pm_channel=<token>` 注入。收到的 `message` 必须满足 `event.source === iframe.contentWindow && msg.protocol === 'pm-studio-plugin-v2' && msg.channel === channelToken` 才处理；回包仅 `iframe.contentWindow.postMessage(..., '*')` 并附同 `request_id` 与 `channel`。
- 白名单动作仅 6 个：`getContext`（项目 key/name、主题、插件自身声明信息）、`dispatchRequest`（向统一派单总线创建，自动标 `source_plugin`）、`callPluginTool`（只能调用本插件自身工具）、`navigate`（合法内部路由）、`notify`（轻提示）、`resize`（高度钳位 120..=2400px）。
- 权限标签：`declarative` / `slot` → **只读/沙箱视图**；`process` / `mcp` → **本地进程 · 宿主同权限**（不是 OS 级安全沙箱）。`workbench_protocol`、安装回执与插件管理列表展示协议版本、权限标签、Skill 摘要数与 MCP 懒加载状态。

### 统一派单总线 `workbench_requests`

- 项目级 `<project>/.pm-studio/workbench/requests.json`，个人级 `<PM_STUDIO_HOME>/workbench/requests.json`；同名 `.lock` 用 `create_new` PID 锁（死 PID 立即回收、30 秒损坏回退、最多等 2 秒后 `WORKSPACE_BUSY`），原子 rename 落盘，容量 200 条（裁剪最旧终态）。
- `kind`: `workbench | project | doc | canvas`；`status`: `pending → claimed → done | rejected`，`pending|claimed → cancelled`。`claim` 必须 `id + actor + run_id`，租约 300000ms，过期可被新 Agent 接管；`renew`/`complete`/`reject` 校验 `run_id` 归属（`REQUEST_NOT_OWNED`）；`force_release` 为人工释放。
- `claim` 对 `kind: "doc"` 自动按当前磁盘文件重定位 anchor，返回 `{request,current_digest,stale,scoped_content}`；`kind: "canvas"` 透明桥接 `design_requests`（含 selector 子树片段）。`doc_edit` 带 `run_id` 自动在锁内续期对应 doc 租约；`design_generation` 继续自动续期 canvas 租约。
- `prompt` ≤4000 字符；`snippet` 截断至 2048 字节；两者与文档正文**绝不**写入 observability 日志（只记 tool/run_id/outcome/duration_ms/error_code）。
- `pm-tasks` 聚合个人与项目的 pending/claimed 派单（画布队列已由 canvas 路径贡献则去重），停用 `pm-tasks` 即整体隐藏。
- 示例插件：`examples/workbench-plugins/weekly-brief`（v2 slot 非 PM 周报卡片）与 `examples/workbench-plugins/mcp-reference`（标准 MCP 连接器模板，`node server.mjs`）。
