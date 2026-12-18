# PM Studio 4.0：标准产品经理工作台与开放插槽内核实施总方案

> **文档状态**：定稿可执行方案（WP0 → WP7 全链路，零二义性契约）
> **基线版本**：PM Studio `3.0.0`（Rust 8 模块 / 44 个 CLI+MCP 共享工具 / AI 原生画布 v3 已验收）
> **执行方式**：请严格按 `WP0 → WP7` 串行推进；每个 WP 必须先通过本阶段门禁测试，再进入下一个 WP。

---

## 第 0 章：执行总纲与核心定位

### 0.1 产品定位公式

```text
PM Studio = 角色无关的通用 AI 工作台内核（Slot Kernel）
          + 官方可插拔 PM 能力包（5 项原子能力，全部吃狗粮走同一套插件协议）
          + 零内置大模型 / 零重型 Runtime（推理与执行交由外部个人 Agent 宿主完成）
```

1. **通用工作台内核（Role-Agnostic Kernel）**：内核只维护工作台首页、项目/空间容器、人的待办（`todos`）、消息通知（`notifications`）、Agent 任务与派单总线（`tasks` / `requests`）、插件宿主与插槽协议。未来切换为 CEO / 自媒体 / 研发工作台，只需替换插件包，无需重写内核。
2. **零内置大模型，做外部 Agent 的外骨骼**：PM Studio **不内置 LLM Runtime**，不管理模型 API Key。所有推理与执行留在 WorkBuddy、Claude Code、Codex、DeepSeek Harness（DSH）等外部个人 Agent 宿主中；工作台通过标准 MCP、渐进披露 Skill 和统一派单队列，让外部 Agent 高效、可控、可审计地读写项目资产。
3. **双层交互哲学（顶层给人看，底层给 AI 用）**：
   - **顶层（给人）**：人机交互友好，支持低延迟 0-Token 人工直操、可视化审阅、锁定约束与局部派单；
   - **底层（给 AI / Skill-to-Skill）**：结构化、可寻址、可校验、并发安全的机器契约，支持上游 Skill 产出直接被下游 Skill 消费（例如 PRD 规则契约直接驱动原型生成与浏览器验收）。

### 0.2 五项官方 PM 原子能力映射

| 原子能力 | 对应官方内置插件 ID（保留旧 ID 零破坏） | 顶层（给人） | 底层（给 AI / Skill） |
| :--- | :--- | :--- | :--- |
| 1. 项目管理与派单 | `pm-tasks`（保留） | 首页“一句话发起”意图入口、任务阶段流转、待办与 Agent 任务严格分离 | `workbench_requests` 统一派单总线 + 现有 `task_*` 工作流 |
| 2. 需求调研 | `pm-discovery`（新增） | 三级置信度看板（用户原话 / 外部实证 / 模型推断），一键确认转硬约束或驳回补研 | 复用 `SourceKind` / `RecordStatus` + 向内先验挖掘与向外 Web 检索证据链 |
| 3. 文档编写（PM PRD） | `pm-documents`（保留并升级） | 0-Token 双击改段/改表、锁条款、Comment Pin、`⌘I` 选段派单 + 审阅浮条 | 单源双读 Markdown 自动投影 M4 `rule_contract` + `doc_read` / `doc_edit` |
| 4. 原型设计 | `pm-prototypes`（保留，解耦为 v2 插件） | AI 原生 Figma 画布（支持工作台嵌入、独立运行、禁用即隐藏） | `design_snapshot` / `design_read` / `design_edit` / `design_generation` / `design_measure` |
| 5. 验收与复盘 | `pm-verify`（新增） | 规则覆盖矩阵、PRD `[#R01]` ↔ 原型 `data-trace-ref` 双向跳转、一键沉淀复盘经验 | 串联 M4 `verify_rule_contract` + `design_measure` + `Memory` 回流下轮向内调研 |

> **向后兼容约束**：现有 5 个内置插件 ID（`local-todos`、`local-inbox`、`pm-tasks`、`pm-documents`、`pm-prototypes`）必须保持原 ID 不变，确保用户既有 `~/.pm-studio/workbench/preferences.json` 禁用配置与现有测试零破坏；新增 2 个官方内置插件 `pm-discovery` 和 `pm-verify`（默认启用）。

### 0.3 三行工作流路由蓝图（每个 WP 必须对齐）

| 路由行 | 场景 | 执行路径 | 核心保障 | 服务的 WP |
| :--- | :--- | :--- | :--- | :--- |
| **第 1 行：0-Token 人工直操** | 没 Token、快速改文案/改表/锁需求/拖画板/管待办 | 浏览器直接编辑（零 LLM 调用），自动保存写回唯一原稿 | 不被 AI 并发打断；人类 `⌘Z` 只撤人类改动；同文件跨区改动自动 rebase | WP3 / WP4 / WP5 |
| **第 2 行：AI 高杠杆整轮生成** | 一句话发起调研 → PRD → 原型 → 验收 | 外部宿主 Agent 通过 MCP + 渐进 Skill + 原子 CRUD 批量生成 | 懒启动 MCP 不卡首页；按锚点切片读不爆上下文；整轮 `group_id` 可一键撤回 | WP1 / WP2 / WP4 / WP6 |
| **第 3 行：人机无缝接力** | 人定规矩/标批注/下局部指令，AI 精修，人审阅采纳 | 锁定条款/元素保护 + `⌘I` 派单总线 + 审阅浮条 + 复盘回流 Memory | 锁保护默认开启；派单带租约防死锁；审阅采纳不篡改 M4 验收态 | WP2 / WP4 / WP5 / WP6 |

### 0.4 工程红线（硬性约束，不得违背）

1. **零新增 Cargo 外部依赖，保持 `--locked` 离线可编译**：`Cargo.toml` 已锁定依赖，禁止引入 `reqwest` 等新 crate。MCP `stdio` 使用 `std::process::Command` + `serde_json`；本地 loopback MCP `http` 直接使用 `std::net::TcpStream` 实现最小 HTTP/1.1 POST（限定回环地址）。
2. **100% 兼容既有 44 个工具与 v1 插件**：不得删除、重命名或破坏既有 44 个工具的输入输出结构；`protocol: 1` 声明式与进程插件（如 `examples/workbench-plugins/declarative-todos`、`process-notes`）必须原样通过全部现有测试。
3. **严守 `workbench.rs` 内核边界与 M7/M4 职责边界**：
   - 通用工作台内核不得硬编码特定插件的业务 UI 逻辑；官方 PM 插件通过同一套 `contributes` 元数据与插槽宿主挂载。
   - **M7/M4 隔离**：完成/采纳画布指令、完成/采纳 PRD 派单、点击审阅浮条“采纳”、或调用 `doc_compile_contract` 均**不得**改变 M4 `ArtifactManifest` 的验证通过状态；交付验收态仅由 `artifact_register` / `artifact_verify` 决定。
4. **观测与隐私红线**：所有新增共享 CLI/MCP 工具必须经由 `observability::execute` 记录（包含 `tool`、`run_id`、`task_id`、`outcome`、`duration_ms`、`error_code`），**严禁**将 `prompt`、文档正文、`snippet`、插件环境变量或密钥写入运行日志。
5. **构建与服务复用**：始终复用仓库同一份 Cargo `target`；不频繁全量重建；本地验证复用同一端口的 `pm-studio studio` 实例（支持 `PM_STUDIO_PORT`），测试完毕清理临时服务。
6. **质量与验收诚实性**：新增对外接口前按 `.agents/skills/repository-quality-guard/SKILL.md` 执行流程；如 RQG 在当前环境仍因既有 `mappingproxy` 启动错误退出 1，必须如实记录实际命令与退出码，严禁伪造 RQG 通过结论，并以 `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、Node 单测及真实 Chrome Playwright 截图作为真实证据。

---

## 第 1 章：三大底层硬契约（实施前全部锁死）

> **原则**：本章定义的 Schema、错误码、锁协议、安全边界为唯一权威规范，WP1–WP6 严格照此实现，不得自行弱化或引入“二选一”。

### 1.1 契约 A：开放标准插件协议 v2（`plugin.json`）

#### A.1 清单版本与向后兼容
- `src/workbench.rs` 接受 `protocol: 1` 与 `protocol: 2`（`LATEST_PROTOCOL_VERSION = 2`），其他版本返回 `PLUGIN_PROTOCOL_UNSUPPORTED`。
- `protocol: 1` 插件仅允许 v1 字段；`protocol: 2` 向下兼容全部 v1 字段，并新增 `runtime.kind = "mcp" | "slot"`、`mcp`、`skills`、`contributes`。
- 为防止意外拼写错误，结构体仍保持 `#[serde(deny_unknown_fields)]`。

#### A.2 `plugin.json` v2 完整结构

```json
{
  "protocol": 2,
  "id": "acme-research-mcp",
  "name": "Acme 调研连接器",
  "version": "1.0.0",
  "description": "通过标准 MCP 提供本地资料检索与自定义工作台卡片",
  "scope": "both",
  "pack": "community",
  "runtime": {
    "kind": "mcp"
  },
  "mcp": {
    "transport": "stdio",
    "command": "node",
    "args": ["server.mjs"],
    "timeout_ms": 8000
  },
  "skills": [
    {
      "id": "research-guide",
      "title": "资料检索方法",
      "summary": "说明何时调用检索工具以及如何输出带出处的摘要",
      "path": "skills/research-guide/SKILL.md"
    }
  ],
  "capabilities": {
    "metrics": { "file": "metrics.json" },
    "cards": { "file": "cards.json" }
  },
  "contributes": {
    "views": [
      {
        "id": "main",
        "title": "资料检索",
        "slot": "home-card",
        "entry": "ui/index.html",
        "order": 50,
        "standalone": false
      }
    ],
    "commands": [
      {
        "id": "quick-search",
        "title": "快速检索本地资料",
        "description": "向宿主 Agent 派发一次资料检索请求",
        "dispatch_kind": "workbench",
        "prompt_template": "请使用 acme-research-mcp 检索关于 {{input}} 的资料并汇总出处"
      }
    ]
  }
}
```

#### A.3 字段校验硬规则
1. **`runtime.kind`**：
   - `"declarative"`：同 v1，禁止配置 `command`/`args`/`mcp`；
   - `"process"`：同 v1，保留 `command`/`args`，走既有 stdio JSON-RPC `snapshot`/`action`/`tool`；
   - `"mcp"`：必须提供合法 `mcp` 对象，禁止与 `runtime.command` 混用；
   - `"slot"`：纯视图 + 可选声明式数据 + 可选 `skills`/`commands`，无需后台进程。
2. **`mcp` 配置校验**：
   - `transport: "stdio"`：`command` 非空（<= 300 字符），`args` <= 32 项（每项 <= 500 字符）；可选 `cwd`（须经 `safe_relative` 校验且位于插件目录内）；可选 `timeout_ms`（1000..=30000，默认 8000）。
   - `transport: "http"`：`url` 必须严格匹配 `^http://(127\.0\.0\.1|localhost):\d{1,5}(/.*)?$`；**拒绝任何非回环主机、非 HTTP 协议、认证信息 `@` 或控制字符**，防止 SSRF 与本地核心越权外连；可选 `timeout_ms`（1000..=30000，默认 8000）。
   - **禁止声明敏感环境变量明文**：`plugin.json` 不提供 `env` 字段（如确需外部凭证，由用户在宿主环境或插件独立本机配置中管理，不落入清单或观测日志）。
3. **`skills` 渐进披露校验**：
   - 最多 16 项；每项 `id` 符合 `validate_id`，`title` <= 80 字符，`summary` <= 160 字符，`path` 经 `safe_relative` 校验且必须指向插件目录内存在的 `.md` 文件（拒绝符号链接，单文件 <= 256 KiB）。
   - `workbench_home` 与 `workbench_plugins` **仅返回** `{ id, title, summary, path }` 摘要数组，绝不返回 `SKILL.md` 全文，防止多插件安装后撑爆宿主上下文。
   - 新增共享工具 `workbench_plugin_skill_read({ plugin, skill, reference? })`：按需读取指定插件的 `SKILL.md` 全文，或同目录 `references/<safe_relative>` 下的参考文件（单次读取上限 256 KiB）。
4. **`contributes` 校验**：
   - `views`：最多 8 项；`slot` 仅允许 `"home-card" | "project-tab" | "sidebar-panel"`；
     - 第三方插件的 `entry` 必须为插件目录内的相对 `.html` 路径（经 `safe_relative` 校验且文件存在）；
     - 仅内置插件允许 `entry` 使用 `"builtin:<view_id>"` 标识（第三方插件使用 `builtin:` 前缀直接拒绝，返回 `INVALID_INPUT`）。
   - `commands`：最多 16 项；每项 `id` 符合 `validate_id`，`title` <= 80 字符，可绑定 `tool`（同插件工具名）或 `dispatch_kind` + `prompt_template`。

#### A.4 MCP 懒启动、进程复用与生命周期
1. **严格懒启动**：`workbench_home` 与 `workbench_plugins` **绝不**启动任何 `runtime.kind == "mcp"` 的插件进程，也不对 `transport == "http"` 发起网络探测；静态元数据完全从 `plugin.json` 与声明式 JSON 读取。
2. **标准 MCP 协议握手机制**（零新 crate，Rust 原生实现 `src/workbench/mcp_client.rs`）：
   - `stdio` 通道：启动子进程后，按 MCP JSON-RPC 2.0 换行分隔协议发送：
     1. `{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"pm-studio-workbench","version":"<pkg>"}}}`
     2. 读取响应后发送通知 `{"jsonrpc":"2.0","method":"notifications/initialized"}`
     3. 发送 `tools/list`（工具发现）或 `tools/call`（`params: { name, arguments }`）
   - `http` 通道：使用 `std::net::TcpStream` 连接回环 `127.0.0.1:<port>`，发送 HTTP/1.1 `POST <path>`（`Content-Type: application/json`, `Accept: application/json`），支持响应体读取（上限 2 MiB，支持 `Content-Length` 与 chunked 编码，读超时受 `timeout_ms` 控制）。
3. **长驻进程复用池（`McpClientPool`）**：
   - 在 Rust 进程内维护全局有界连接池（`OnceLock<Mutex<McpClientPool>>`）：最多 8 个活跃 `stdio` MCP 子进程，单进程空闲超过 120 秒自动回收，总池满时 LRU 淘汰最久未用进程。
   - 调用 `workbench_plugin_set_enabled({ enabled: false })` 或 `workbench_plugin_remove` 时，立即从池中终止并清理对应插件进程。
   - 新增工具 `workbench_plugin_tools({ plugin, refresh? })`：懒启动并缓存 `tools/list` 结果（内存缓存 + 可选 `refresh: true` 刷新）；`workbench_plugin_call` 自动兼容 v1 `process` 插件（发 `tool` 方法）与 v2 `mcp` 插件（发标准 `tools/call`）。

#### A.5 Web iframe 视图宿主与诚实安全边界
1. **第三方插件静态托管**：`src/studio/server.mjs` 新增路由 `GET /plugin-view/<plugin_id>/<relative_path>`（按 `new URL(req.url, origin).pathname` 解析，忽略 query）：
   - 仅当插件已安装且 `enabled === true` 时提供服务；路径经严格 canonicalize + 插件目录前缀核对 + 拒绝符号链接；仅允许白名单静态 MIME（`.html/.css/.js/.mjs/.json/.svg/.png/.jpg/.jpeg/.webp`）。
   - 强制返回不透明源隔离 CSP 响应头（**不授予 `allow-same-origin`**，且用 `connect-src 'none'` 彻底禁止 iframe 直接 `fetch` 工作台 `/api/*` 或外网；同时显式放行本插件自身路径前缀以允许加载同目录静态资源）：
     ```text
     Content-Security-Policy: sandbox allow-scripts allow-forms; default-src 'none'; script-src <origin>/plugin-view/<plugin_id>/ 'unsafe-inline'; style-src <origin>/plugin-view/<plugin_id>/ 'unsafe-inline'; img-src <origin>/plugin-view/<plugin_id>/ data: blob:; font-src <origin>/plugin-view/<plugin_id>/ data:; connect-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors <origin>
     ```
2. **显式 `postMessage` 桥接协议（`pm-studio-plugin-v2`）**：
   - 因不透明源 iframe 的 `event.origin === "null"`，宿主在挂载每个 iframe 时生成一次性随机 `channel_token`（通过 URL fragment `#pm_channel=<token>` 注入），收到 `message` 时**严格双校验** `event.source === iframe.contentWindow && msg.protocol === 'pm-studio-plugin-v2' && msg.channel === channelToken`；回包仅向 `iframe.contentWindow` 发送并附带同 `request_id` 与 `channel`。
   - 白名单动作仅限 6 项：
     - `getContext`：返回当前工作台只读摘要（项目 key/name、当前主题、插件自身声明信息，不含其他插件私有数据）；
     - `dispatchRequest`：向统一派单总线提交一条待宿主 Agent 执行的请求（自动标注 `source_plugin: plugin.id`）；
     - `callPluginTool`：**仅允许调用本插件自身声明的 MCP/process 工具**（禁止跨插件越权调用）；
     - `navigate`：请求工作台跳转到合法内部路由（如 `{ page: "docs", id: ... }`）；
     - `notify`：触发工作台轻提示 toast；
     - `resize`：报告视图高度（钳位在 `120..=2400` px）。
3. **诚实安全声明**：
   - `runtime.kind` 为 `process` 或 `mcp` 的插件以当前操作系统用户权限运行，**不是操作系统级安全沙箱**；
   - `workbench_protocol`、插件安装弹窗与插件管理列表必须显式展示权限标签：
     - `declarative` / `slot` → `只读/沙箱视图`
     - `process` / `mcp` → `本地进程 · 宿主同权限`

---

### 1.2 契约 B：统一工作台派单总线（`workbench_requests`）

#### B.1 设计目标
将 v3 画布已验证的 `design_requests` 模型泛化为跨工作台、跨文档、跨画布的统一异步派单队列，让人类在任何入口（首页、PRD、调研、画布）发出的指令都能被外部个人 Agent（WorkBuddy / Claude Code / Codex / DSH）原子认领、带租约执行、可取消、可审计。

#### B.2 存储布局与非阻塞并发锁
1. **项目级派单文件**：`<project_root>/.pm-studio/workbench/requests.json`，锁文件 `<project_root>/.pm-studio/workbench/requests.lock`。
2. **个人级派单文件**（首页未指定项目时）：`<workbench_dir>/requests.json`，锁文件 `<workbench_dir>/requests.lock`。
3. **跨进程并发锁规则（Rust 侧统一实现 `src/workbench/requests.rs`）**：
   - 使用 `OpenOptions::new().write(true).create_new(true)` 创建锁文件，写入 JSON `{"pid": <u32>, "created_at": <u64_ms>}`；
   - 抢锁失败（`AlreadyExists`）时：
     1. 读取锁文件 PID；在 Unix 上通过检测进程存活（`kill -0` 等价 syscall 或读取状态，不引入新 crate 可用 `std::process::Command` 仅在锁存在且超过 200ms 时检测，或使用 `#[cfg(unix)]` `unsafe extern "C" { fn kill(pid: i32, sig: i32) -> i32; }` 判断 `ESRCH` — 零依赖且微秒级！），若持锁进程已退出则**立即回收死锁**；
     2. 若锁文件损坏读不出 PID 且 mtime 超过 **30 秒**，自动回收；
     3. 否则休眠 15ms 重试，总等待上限 **2000ms**，超时返回可重试错误 `WORKSPACE_BUSY`；
   - 文件落盘采用同目录临时文件 + `fs::rename` 原子替换；队列容量上限 **200 条**（保留所有 `pending`/`claimed`，自动裁剪最旧的已终结记录）。

#### B.3 请求记录 Schema（`schema_version: 1`）

```json
{
  "id": "req-20261217-a1b2c3d4",
  "kind": "doc",
  "status": "pending",
  "prompt": "把登录锁定策略补充异常恢复说明，并与 R02 对齐",
  "project_root": "/abs/path/to/project",
  "source_plugin": "pm-documents",
  "target": {
    "file": "artifacts/prd.md",
    "anchor": "rule-login-lockout",
    "digest": "sha256-of-file-at-dispatch",
    "snippet": "### [rule-login-lockout] ... (<= 2048 bytes)",
    "directory": null,
    "board_id": null,
    "selectors": []
  },
  "created_by": "human",
  "created_at": 1797510000000,
  "updated_at": 1797510000000,
  "claimed_by": null,
  "run_id": null,
  "lease_expires_at": null,
  "group_id": null,
  "note": null,
  "reason": null
}
```

- `kind` 枚举：`"workbench" | "project" | "doc" | "canvas"`。
- `status` 状态机：
  - `pending` → `claimed`（原子 `claim`）| `cancelled`（人工取消）
  - `claimed` → `claimed`（同 `run_id` 续租，或租约过期后被新 Agent 接管）| `pending`（`release` 或人工 `force_release`）| `done`（同 `run_id` 完成）| `rejected`（同 `run_id` 拒绝并附 `reason`）| `cancelled`（人工取消）
  - `done` / `rejected` / `cancelled` 为终态，拒绝再次 `claim`/`complete`。
- `prompt` 上限 4000 字符；`snippet` 自动截断至 2048 字节；**两者均严禁写入 `observability` 日志**。

#### B.4 工具接口 `workbench_requests` 与 `design_requests` 无损桥接
- 新增共享 CLI/MCP 工具 `workbench_requests`：
  - `action`: `"list" | "create" | "claim" | "renew" | "release" | "force_release" | "complete" | "reject" | "cancel"`（默认 `"list"`）
  - `scope`: `"project" | "personal" | "all"`（默认 `"project"`，当当前目录未初始化项目时自动回退 `"personal"`）
  - `kind`: 可选筛选或创建类型 `"workbench" | "project" | "doc" | "canvas"`
  - `status`: 可选筛选 `"pending" | "claimed" | "done" | "rejected" | "cancelled"`
  - `id`, `prompt`, `target`, `actor`, `run_id`, `group_id`, `note`, `reason`
- **原子 `claim` 增强返回（最低 Token 原则）**：
  - 当 `kind == "doc"` 且 `target.file` 与 `target.anchor` 存在时，`claim` 自动按当前磁盘文件重新定位该章节，并返回 `{ request, current_digest, stale: bool, scoped_content }`，外部 Agent 无需再额外调用一次全文件读取！
  - 当 `kind == "canvas"` 时，`workbench_requests` 透明桥接调用 `crate::design::design_requests`，保留 `design_requests` 的全部既有语义、锁与返回（含按 selector 重定位的子树片段）。
- **租约自动续期**：
  - `LEASE_MS = 300_000`（5 分钟）；
  - `doc_edit` 携带 `run_id` 写入时，若 `.pm-studio/workbench/requests.json` 存在，自动在锁内续期该 `run_id` 认领中的 `doc` 请求租约（文件不存在时立即早退，零开销）；
  - `design_generation` 保持既有的 `renew_canvas_request_lease` 早退 + 续租行为。
- **`pm-tasks` 聚合**：`src/workbench.rs` 的 `pm-tasks` 内置插件在聚合首页与项目任务时，同时汇总个人与项目 `workbench_requests`（去重已由 `canvas` 桥接的条目）中 `pending` / `claimed` 的派单，且停用 `pm-tasks` 即整体隐藏。

---

### 1.3 契约 C：单源双读 PRD 引擎（Markdown ↔ M4 `rule_contract` + `doc_read` / `doc_edit`）

#### C.1 单源双读 Markdown 规范（人可读、AI 可解析、零双写漂移）
一个受 PM Studio 管理的 PRD Markdown 文件（位于 `<project>/artifacts/**/*.md` 或项目配置文档路径，单文件上限 2 MiB）保持 100% 标准 GitHub Flavored Markdown 可读性，仅通过以下轻量约定即可自动投影机器契约：

1. **可选 YAML Frontmatter**（文档元信息）：
   ```yaml
   ---
   doc_type: prd
   doc_id: prd-auth-v1
   version: "1.0"
   rule_contract_path: artifacts/prd-auth.rules.json
   ---
   ```
2. **章节锚点与条款锁**：
   - 任意 `##` / `###` / `####` 标题支持显式锚点 `[<id>]`（`<id>` 符合 `validate_id`，即 `[A-Za-z0-9_-]{1,100}`）；未写显式锚点时，由解析器按标题层级路径生成稳定派生 ID（`sec-<sha256前10位>`）供读取定位，但不参与 `rule_contract` 投影。
   - 在标题行末尾添加 HTML 注释 `<!-- pm:locked -->` 即锁定该章节及其所有嵌套子章节（渲染给普通 Markdown 阅读器时完全不可见，保持纯净阅读体验）。
3. **业务规则条款块（精确对齐 `src/delivery/verification.rs:108` `BusinessRule`）**：
   任何带 `[<rule_id>]` 锚点且正文中包含结构化规则字段列表（支持 `- **key**: value` 或 `- key: value`，全半角冒号均可）的章节，自动识别为业务规则条款：
   ```markdown
   ### [R01] 连续登录失败锁定账号 <!-- pm:locked -->
   - **status**: decided
   - **source_refs**: src-user-01, dec-auth-02
   - **actor**: 未登录用户
   - **precondition**: 账号处于正常状态且 15 分钟内密码连续错误 5 次
   - **decision**: 锁定账号 30 分钟并拒绝后续密码校验
   - **effect**: 返回 ACCOUNT_LOCKED 与剩余锁定秒数，写入安全审计日志
   - **failure**: 未满 5 次错误或时间窗过期时不锁定，仅累计失败次数
   ```
   - **自动投影输出**：`doc_compile_contract` 将所有规则条款确定性地投影为 JSON 数组，每项精确包含 `verify_rule_contract` 核对的 8 个字段：
     `id`, `source_refs`（按逗号/顿号切分去空）, `decision`, `status`（`decided | assumed | unresolved`）, `actor`, `precondition`, `effect`, `failure`。
   - **校验诊断**：解析器同时返回 `diagnostics`：
     - `DUPLICATE_RULE_ID`（同一文档内重复 `[R01]` → 拒绝投影）；
     - `MISSING_RULE_FIELD`（某条规则缺少 8 个必填字段之一 → 返回具体缺失项与行号）；
     - `UNRESOLVED_RULE`（`status == "unresolved"` → 给出醒目警告，提醒进入 M4 交付前需人工拍板）。
   - **M4 联动**：当 `write: true` 且无致命错误时，将 JSON 原子写入 `rule_contract_path`（默认同目录 `<stem>.rules.json`，必须在 `artifacts/` 下），返回 `{ path, digest, rule_count, diagnostics }`。**明确边界**：投影只更新规则契约文件，不修改任何 `ArtifactManifest` 验收通过状态；旧验收因文件摘要变更自然失效并要求重验。

#### C.2 `doc_read`（防爆上下文的有界读取工具）
新增共享 CLI/MCP 工具 `doc_read`：
- `path`: 项目内相对 Markdown 路径（须经工作区路径校验，禁止越界/符号链接）
- `mode`: `"outline" | "section" | "contract" | "comments" | "history"`（默认 `"outline"`）
  - `outline`：返回文档元信息、`file_digest`、全部章节树（`anchor`, `level`, `title`, `locked`, `effective_locked`, `is_rule`, `rule_status`, `line_start`, `line_end`, `char_count`, `comment_count`）——让 AI 用极少 Token 掌握 50 页 PRD 全貌；
  - `section`：传入 `anchors: Vec<String>`（最多 16 个）或 `line_range: [start, end]`，仅返回对应章节原文、锁定态、表格解析结果与 `file_digest`；
  - `contract`：返回即时解析的 `rules[]`、`diagnostics[]` 与当前 `file_digest`（纯只读，不落盘）；
  - `comments`：返回该文档挂接的所有 Comment Pin（按章节锚点分组，含 `open` / `resolved`）；
  - `history`：返回人/AI 历史摘要与可撤回的 AI `group_id` 检查点列表。

#### C.3 `doc_edit`（AI 原生原子 CRUD + 锁保护 + 人/AI 隔离撤销）
新增共享 CLI/MCP 工具 `doc_edit`（同时由 Studio 前端 0-Token 编辑接口复用同一引擎）：
- **支持动作（`action`）**：
  - `replace_section`：替换指定 `anchor` 章节正文（保留标题与锁标记，或同时更新标题）；
  - `insert_section`：在指定 `anchor` 之前/之后/末尾插入新章节（带显式锚点去重校验）；
  - `delete_section`：删除指定 `anchor` 章节（同时检查子树是否含锁定章节！）；
  - `upsert_rule`：按 8 个结构化字段创建或更新指定 `[rule_id]` 规则条款块（保证格式 100% 合法可投影）；
  - `edit_table_cell` / `upsert_table_row` / `delete_table_row`：按 `anchor` + `table_index` + 行/列精确修改 Markdown 表格（保持列对齐）；
  - `set_lock`：设置或解除指定章节的 `<!-- pm:locked -->`（**仅限人工 UI 通道**，AI 调用直接返回 `LOCK_HUMAN_ONLY`）；
  - `comment_add` / `comment_resolve` / `comment_delete`：管理挂在章节锚点上的 Comment Pin（存入 `.pm-studio/docs/<hash>/comments.json`，不污染 Markdown 正文，不改变文档摘要）；
  - `batch`：单次原子执行 1..=32 条上述操作（全成功或全回滚）；
  - `undo` / `redo` / `undo_group` / `accept_group`：按操作者隔离的撤销与审阅浮条操作。
- **并发、锁保护与撤销隔离硬规则（复用画布 v3 已验证的工程标准）**：
  1. **侧车目录**：`.pm-studio/docs/<sha256(path)[0..20]>/` 下存放 `writing.lock`、`history.json`、`comments.json`；绝不写入 `artifacts/`，不触发 M1 修订噪音。
  2. **并发锁**：与契约 B 相同的非阻塞 PID 锁（死 PID 立即回收，30s 损坏回退，2s 有界等待 → `WORKSPACE_BUSY`）。
  3. **默认保护 + 子树锁检查**：
     - 所有 CLI/MCP 调用默认 `allow_locked = false`（绝不信任调用方自报 `owner: "human"` 绕过锁）；只有 `pm-studio studio` 本地同源人工写通道传入显式内部标志（且文档明确说明此为防误改协议护栏，非 OS 安全边界）才允许编辑锁定章节或切换锁状态。
     - `effective_locked` 递归检查**祖先章节 + 目标自身 + 目标子树内所有子章节**：只要任意一级带 `<!-- pm:locked -->`，破坏性操作（`replace_section`、`delete_section`、`upsert_rule`、`edit_table_*`）一律拒绝并返回 `CLAUSE_LOCKED`。
  4. **同文件跨章节自动 rebase（守住第 1 行与第 3 行接力）**：
     - 写入支持 `expected_digest`；若 AI 刚改了 `[R02]` 而人保存 `[R01]` 导致文件摘要变化：引擎在锁内基于最新文件内容重新定位目标 `anchor`，若该目标章节自身未被并发修改（章节摘要一致）且无锁冲突，则**自动重放一次并成功落盘**；仅当同一章节本身发生并发修改时才返回 `REVISION_CONFLICT`。
  5. **人/AI 隔离撤销与 `group_id` 检查点防覆盖**：
     - 历史上限 40 条，每条记录带 `owner: "human" | "ai"`、`actor_id`、`group_id`、`undone: bool`、`before`、`after`、`summary`；
     - 人类 `⌘Z` 仅撤回最新一条未撤销的 `human` 条目，绝不误撤 AI 改动；
     - AI 整轮操作通过显式 `group_id`（绑定首次创建的 `actor_id` 与 `owner`，拒绝他人复用）写入最多 16 个独立检查点槽位（单步无 `group_id` 调用与人类操作不占槽位）；
     - **中途插入保护（`interrupted`）**：每次同 `group_id` 续写检查点前，核对当前文件摘要是否等于该检查点上次记录的 `after_digest`；若不一致，说明中间被人类改过，自动将该检查点标记为 `interrupted: true`，后续 `undo_group` 拒绝覆盖并返回 `UNDO_CONFLICT`，保护人类中途修改不被吞掉。
     - `accept_group` 仅清除 UI 审阅浮条状态，**绝不**修改 M4 产物验收状态。

---

## 第 2 章：串行工作包（WP0 → WP7）详细实施与门禁

### WP0：绿灯基线核验与回归护栏

- **目标**：在引入任何新功能前确认当前仓库全量编译与测试 100% 全绿，并为上轮已修复的热路径优化补充自动化回归测试。
- **服务的路由行**：基础工程质量保障（全行基线）。
- **具体任务**：
  1. 运行基线检查：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`。
  2. 运行现有 Node/Chrome 测试：`node --test tests/workbench.mjs tests/project_studio.mjs tests/canvas.mjs`（记录本机 Playwright 路径与浏览器可用状态）。
  3. 检查 `src/design.rs` 中 `renew_canvas_request_lease` 在无 `.pm-studio/canvas/<hash>/requests.json` 时的早退逻辑，补充 1 个单元/集成测试断言：无 `requests.json` 时连续 7 次 `design_generation` 调用耗时稳定可控且不创建空 `requests.json`。
- **WP0 退出门禁**：Rust 测试全绿（>= 87 项）、既有 Node/Chrome 套件全绿；如发现任何既有失败，必须先止血再进入 WP1。

---

### WP1：开放标准插件协议 v2 与角色无关内核

- **目标**：将工作台插件宿主升级至契约 A 定义的开放标准协议 v2（兼容 v1、懒启动标准 MCP、渐进披露 Agent Skill、VS Code 式 `contributes` 声明与沙箱 iframe 视图托管），并用 1 个非 PM 插件证明内核角色无关。
- **服务的路由行**：第 2 行（AI 高杠杆生态扩展）+ 通用内核底座。
- **核心改动文件**：
  - `src/workbench.rs`：扩展 `Manifest` / `PluginEntry` / `Runtime` 支持 `protocol: 1 | 2`、`mcp`、`skills`、`contributes`、`pack`；保持 5 个内置插件原有 ID，补充 `contributes.views` 声明；`protocol()` 返回 v1 + v2 完整规范与示例。
  - `src/workbench/mcp_client.rs`（新建）：实现标准 MCP `stdio` JSON-RPC 2.0 握手与 `McpClientPool`（上限 8 进程、120s 空闲回收、停用/移除即销毁），以及零新 crate 的 loopback-only `http` MCP 客户端（`127.0.0.1`/`localhost` 白名单校验 + 2 MiB 上限 + 超时控制）。
  - `src/api.rs`、`src/main.rs`：新增共享 CLI/MCP 工具 `workbench_plugin_tools`、`workbench_plugin_skill_read`，并接入 `observability::execute`。
  - `src/studio/server.mjs`、`src/studio/plugin_host.mjs`（新建）：实现 `/plugin-view/<plugin_id>/<relative_path>` 隔离 CSP 静态托管与 `pm-studio-plugin-v2` `postMessage` 白名单桥接；确保 `workbench_home` 绝不触发 MCP 进程启动。
  - `src/studio/workbench.mjs`、`src/studio/studio.css`：
    - 首页渲染已启用插件贡献的 `slot: "home-card"` 沙箱 iframe 视图与 `contributes.commands` 快捷指令入口；
    - 插件管理列表展示协议版本（`v1` / `v2`）、权限标签（`只读/沙箱视图` vs `本地进程 · 宿主同权限`）、已暴露 Skill 摘要数与 MCP 懒加载状态。
  - `examples/workbench-plugins/weekly-brief/`（新建，**非 PM 示范插件**）：使用 `protocol: 2` + `runtime.kind: "slot"` + `contributes.views`（`home-card` 独立 HTML）+ `skills/brief-style/SKILL.md` + `cards.json` 的轻量个人周报/内容运营插槽插件，证明非 PM 角色可零改动内核直接接入工作台。
- **WP1 退出门禁**：
  - 新增 `tests/workbench.rs` 测试覆盖：v1 插件完全向后兼容；v2 `mcp`（stdio mock server + loopback http mock server）懒启动验证（调用 `workbench_home` 不会创建探针文件，首次 `workbench_plugin_call` 才启动并复用）；禁用/移除插件销毁池中进程；拒绝非回环 MCP HTTP URL；拒绝符号链接与路径穿越；`workbench_plugin_skill_read` 渐进读取与 160 字摘要校验；
  - `tests/workbench.mjs` 新增 Chrome 用例：安装 `weekly-brief` 后首页渲染 `home-card` 沙箱 iframe（核验 `sandbox` 属性不含 `allow-same-origin`），通过 `postMessage` 桥接调用 `getContext` 与 `notify` 成功；停用后视图立即卸载；
  - `cargo test --locked` + `cargo clippy --locked --all-targets -- -D warnings` 全绿。

---

### WP2：统一工作台派单总线（`workbench_requests`）与首页意图入口

- **目标**：实现契约 B 定义的跨模块异步派单总线，将“一句话发起需求/文档修改/画布微调”的意图统一接入外部 Agent 宿主执行链路，同时 100% 兼容既有 `design_requests`。
- **服务的路由行**：第 2 行（一句话发起）+ 第 3 行（人机无缝接力）。
- **核心改动文件**：
  - `src/workbench/requests.rs`（新建）：实现项目级 + 个人级 `requests.json` 读写、非阻塞 PID 并发锁（死 PID 回收 / 30s 损坏回退 / 2s 有界等待 → `WORKSPACE_BUSY`）、状态机与原子 `claim`（含 5 分钟租约过期接管与 `REQUEST_ALREADY_CLAIMED` 互斥）、`renew` / `renewByRun` / `release` / `force_release` / `complete` / `reject` / `cancel`、以及对 `kind == "canvas"` 的 `crate::design::design_requests` 透明桥接。
  - `src/workbench.rs`：`pm-tasks` 内置插件在 `home()` 中汇总所有 `pending`/`claimed` 的 `workbench_requests`（与 canvas 请求去重），提供统一状态徽章与租约倒计时信息。
  - `src/api.rs`、`src/main.rs`、`src/observability.rs`：注册 `workbench_requests` 工具，确保 `observability` 记录 `run_id` / `task_id` / `outcome` / `error_code` 且绝不记录 `prompt` 或 `snippet`。
  - `src/studio/projects.mjs`、`src/studio/workbench.mjs`、`src/studio/app.mjs`：
    - Studio 后端 `workbenchTools` 白名单加入 `workbench_requests`、`workbench_plugin_tools`、`workbench_plugin_skill_read`；
    - 工作台首页新增简洁的 **「向 Agent 派单」意图输入条**（可选目标项目 + 一句话目标 + 提交按钮），提交后立即在“Agent 任务”列表出现一条 `pending` 派单，并支持一键复制给外部宿主的简短认领提示词、一键人工取消（`cancel`）或超时释放（`force_release`）。
- **WP2 退出门禁**：
  - Rust 并发与状态机测试：双线程并发 `claim` 同一请求仅 1 个成功；`run_id` 不匹配拒绝 `complete`/`renew`；租约过期后新 Agent 可接管；死 PID 锁文件自动回收；`kind: "canvas"` 桥接与既有 `design_requests` 测试 100% 绿；`observability` 日志核查不含 `prompt` 明文；
  - Node/Chrome 测试：首页意图条提交派单 → 列表显示 `pending` → 外部 CLI 模拟 `claim` → 刷新变 `claimed` → 点击“取消”或模拟 `complete` 流转正确。

---

### WP3：`pm-canvas` 吃狗粮重构为标准 v2 能力插件（含 DSH 适配升级）

- **目标**：证明 PM Studio 的旗舰原型能力不是硬编码特权模块，而是完全通过插槽宿主协议挂载的标准可插拔能力——实现**独立运行 / 嵌入工作台 / 禁用即隐藏**三态解耦，并同步升级 DSH 宿主适配。
- **服务的路由行**：第 1 行（人工直操）+ 通用工作台架构验证。
- **核心改动文件**：
  - `src/workbench.rs`：为内置插件 `pm-tasks`、`pm-documents`、`pm-prototypes` 补全标准 v2 `contributes.views`（`slot: "project-tab"`、`order`、`entry: "builtin:..."`、`standalone: true` 对 `pm-prototypes`）与 `pack: "pm"` 元数据。
  - `src/studio/slots.mjs`（新建）：项目页通用插槽宿主！根据 `workbench_plugins` 返回的已启用插件列表动态生成项目顶栏导航（不再在 `src/studio/app.mjs` 硬编码 `primarySections = { tasks, designs, docs }`）；同时支持渲染第三方插件贡献的 `slot: "project-tab"` 沙箱 iframe 标签页与 `slot: "sidebar-panel"` 侧栏面板。
  - `src/studio/plugin_host.mjs` & `src/studio/projects.mjs`：将 `canvas(key, dir, owner)` 的进程启动与生命周期管理迁入 `plugin_host.mjs` 的内置 `pm-prototypes` 插件适配器；启动前核对 `pm-prototypes` 插件当前启用状态，若已被禁用则拒绝启动并返回明确提示 `PLUGIN_DISABLED`（不崩溃、不留僵尸进程）。
  - `src/studio/app.mjs`、`src/studio/prototype.mjs`：通过 `slots.mjs` 挂载 `builtin:pm-canvas` 视图；保留 `dirty()` 离开拦截、`IntersectionObserver` 懒加载、`cover` 封面生成等全部既有体验。
  - `adapters/dsh-workbench/index.js`、`adapters/dsh-workbench/client.js`、`adapters/dsh-workbench-mcp/`：
    - `ACTIONS` 白名单与 DSH Host 工具补入 `pm_studio_workbench_requests`、`pm_studio_plugin_skill_read`、`pm_studio_plugin_tools`；
    - DSH Client 面板渲染首页派单输入与已启用插件的 `contributes.views` / `commands` 入口。
- **WP3 退出门禁**：
  - 三态自动化验收（新增于 `tests/project_studio.mjs` 与 `tests/workbench.mjs`）：
    1. **嵌入态**：默认启用 `pm-prototypes`，项目页显示“原型”Tab 且画布正常加载编辑；
    2. **禁用态**：调用 `workbench_plugin_set_enabled({ id: "pm-prototypes", enabled: false })`，项目页顶栏自动隐藏“原型”Tab，直接请求 `/api/canvas` 返回 `PLUGIN_DISABLED`，其余任务与文档功能照常运行；重新启用后立即恢复；
    3. **独立态**：即使工作台中禁用了 `pm-prototypes`，独立执行 `pm-studio canvas <dir> --no-open` 仍可正常启动独立画布服务；
  - 第三方插件贡献 `project-tab` 在项目页正常渲染沙箱 iframe；
  - DSH 适配器 mock 测试继续通过且新工具 schema 合法；`tests/canvas.mjs` 全量无回归。

---

### WP4：单源双读 PRD 引擎（AI 底层 CRUD + 自动投影 M4 `rule_contract`）

- **目标**：落地契约 C，打造与 AI 原生画布同等工程水准的文档引擎——让 AI 可以用极低 Token 精准读写 Markdown PRD、自动无漂移投影 M4 `rule_contract`，同时用锁定护栏、并发 rebase 和人/AI 隔离撤销彻底保护人类编辑。
- **服务的路由行**：第 1 行（0-Token 底层支撑）+ 第 2 行（AI 高杠杆生成）+ 第 3 行（人机接力护栏）。
- **核心改动文件**：
  - `src/doc.rs`（新建，或拆分为 `src/doc/mod.rs`、`parser.rs`、`edit.rs`、`store.rs`）：
    - **解析与投影器 (`parser.rs`)**：确定性解析 YAML frontmatter、标题章节树（显式 `[id]` 与派生 ID）、`<!-- pm:locked -->` 标记（含祖先/子树有效锁定态计算）、标准 Markdown 表格、以及 8 字段业务规则条款块；投影生成与 `src/delivery/verification.rs:476` `verify_rule_contract` 逐字节结构一致的 JSON 数组与 SHA-256 摘要，输出结构化 `diagnostics`。
    - **原子编辑与并发引擎 (`edit.rs` & `store.rs`)**：
      - 侧车目录 `.pm-studio/docs/<hash>/` 维护 `writing.lock`（非阻塞 PID 锁）、`history.json`（上限 40 条 + 16 个 AI `group_id` 检查点槽位）、`comments.json`；
      - 实现全部动作：`replace_section`、`insert_section`、`delete_section`、`upsert_rule`、`edit_table_cell`、`upsert_table_row`、`delete_table_row`、`set_lock`（仅人工通道）、`comment_add/resolve/delete`、`batch`（1..=32 步原子回滚）、`undo`、`redo`、`undo_group`、`accept_group`；
      - 实现同文件跨章节自动 rebase（摘要变更时按 `anchor` 复查目标章节摘要，未冲突自动重放）；
      - 实现 `group_id` 绑定 `actor_id` + `interrupted` 防覆盖检测；
      - 带 `run_id` 写入时自动续期对应 `workbench_requests` 的 `doc` 租约（无 `requests.json` 时早退）。
  - `src/lib.rs`、`src/api.rs`、`src/main.rs`：注册 3 个新共享 CLI/MCP 工具：`doc_read`、`doc_edit`、`doc_compile_contract`（均经 `observability::execute`，不记录正文）。
  - `src/studio/projects.mjs`、`src/studio/server.mjs`：为 Studio 本地同源 UI 暴露受控文档读/写/批注接口（`POST /api/doc_read`、`POST /api/doc_edit`、`POST /api/doc_compile_contract`），仅在此人工同源通道传递 `allow_locked = true` 标志；`server.mjs` 对 `/api/doc_edit` 放宽请求体上限至 512 KiB（其余 `/api/*` 路由保持既有 64 KiB 上限）。
- **WP4 退出门禁**：
  - 新增 `tests/doc.rs` 覆盖全部核心边界：
    1. 单源 Markdown 投影 `rule_contract` 后，直接调用 `artifact_register` + `verify_rule_contract` **100% 通过**；修改一条规则字段后未重新投影导致摘要不一致，M4 正确拒绝；
    2. `doc_read(outline)` 与 `doc_read(section)` 精准切片，返回 `file_digest` 与锁定态；
    3. 锁定护栏：AI 尝试 `replace_section` / `delete_section` 作用在锁定章节、锁定章节的子章节、或**包含锁定子章节的未锁定父章节**上，均返回 `CLAUSE_LOCKED`；AI 调 `set_lock` 返回 `LOCK_HUMAN_ONLY`；
    4. 并发与接力：AI 改 `[R02]` 后人类用旧 `expected_digest` 改 `[R01]`，自动 rebase 成功保留双方修改；同时改 `[R01]` 正确返回 `REVISION_CONFLICT`；
    5. 撤销隔离与 `interrupted`：AI `group_id` 写第 1 步 → 人类中途改同一文件 → AI 同 `group_id` 写第 2 步 → 触发 `interrupted: true`，`undo_group` 拒绝并保留人类改动；人类 `⌘Z` 仅撤人类改动；`accept_group` 不改变 M4 产物验收态。

---

### WP5：0-Token PRD 与三级置信度调研 UI（`pm-documents` 升级 + `pm-discovery` 新增）

- **目标**：把 WP4 的底层能力与既有 `Memory/Knowledge` 的 `SourceKind` 资产转化为真正顺手的产品经理日常工作区——不造重型富文本编辑器，而是实现极速 0-Token 轻直操与高信任度调研拍板界面。
- **服务的路由行**：第 1 行（0-Token 人工直操）+ 第 3 行（人机无缝接力）。
- **核心改动文件**：
  - `src/workbench.rs`：新增官方内置插件 `pm-discovery`（`id: "pm-discovery"`, `pack: "pm"`, `contributes.views: [{ id: "discovery", slot: "project-tab", title: "调研", entry: "builtin:pm-discovery", order: 15 }]`），并更新 `pm-documents` 视图元数据。
  - `src/studio/prd_view.mjs`（新建，挂载于 `builtin:pm-documents`）：
    - **阅读与大纲双栏**：保留既有右侧悬浮目录，左侧章节标题旁显示 `[R01]` 规则徽章（`decided` 绿 / `assumed` 琥珀 / `unresolved` 红）、锁图标与批注角标；
    - **0-Token 轻直操**（无重型富文本）：
      - 双击任意章节正文或点击“编辑本节”进入轻量 Markdown 原位编辑框，失焦或按 `⌘Enter` 自动保存（走 `doc_edit` 自动 rebase，顶部显示“修改会自动保存”）；
      - 双击 Markdown 表格单元格直接原地改值写回；
      - 章节工具微条：`锁定/解锁条款`（写 `<!-- pm:locked -->`）、`添加批注`（Comment Pin）、`⌘I 派单给 AI`（弹出轻指令框，带当前章节 `anchor` + `digest` + `snippet` 写入 `workbench_requests`）、`一键生成/更新规则契约`（调 `doc_compile_contract` 并展示诊断结果）；
      - 顶部 `⌘Z / ⇧⌘Z` 人类专属撤销/重做按钮；
    - **AI 审阅浮条（Review Bar）**：当文档存在未审阅的 AI `group_id` 修改时，底部浮现清晰审阅条（高对比度、无模糊遮挡），高亮受影响章节，提供 **「采纳（清除审阅态）」** 与 **「整轮撤回」**（若 `interrupted` 则置灰并提示原因）。
  - `src/studio/discovery_view.mjs`（新建，挂载于 `builtin:pm-discovery`）：
    - **三级置信度分组视图**：直接读取项目既有 `records`（复用 `src/memory.rs` 的 `SourceKind` 与 `RecordStatus`），清晰分栏或分色呈现：
      - 🟢 **已确认事实**（`UserStatement` / `ProjectDocument` / `ImplementationEvidence` 或 `status == accepted`）
      - 🔵 **外部实证观察**（`ExternalObservation`，展示 `locator` 来源链接与 `captured_at`）
      - 🟠 **模型先验推断（待确认）**（`ModelInference` 且 `status == proposed`）
    - **0-Token 人类拍板动作**（复用既有知识写入/更新通道，走标准工作区修订，不绕过 `Workspace`）：
      - **「确认采纳为事实」**：将 `ModelInference` / `Proposed` 记录升格为 `status: accepted`（附人类确认 rationale），后续 PRD/原型可直接引用为硬约束；
      - **「标记驳回 / 替代」**：将错误推断标为 `status: superseded`；
      - **「派单向外补研」**：一键向 `workbench_requests` 发一条调研任务（带当前记录 ID 与待核实问题），交由外部宿主 Agent 联网检索补充 `ExternalObservation`。
  - `src/studio/projects.mjs`、`src/studio/studio.css`：新增受控 API `POST /api/record_decide`（仅允许调用 Rust 核心更新既有 `KnowledgeRecord` 的 `status` 与 `rationale`，确保受工作区修订保护）；补齐清晰、克制的高可读性样式。
- **WP5 退出门禁**：
  - `tests/project_studio.mjs` 新增 Chrome 真实交互测试：
    1. PRD 视图：双击章节编辑并自动保存 → 刷新仍持久化 → 点击“锁定条款”显示锁徽章 → 外部模拟 AI 调 `doc_edit` 被 `CLAUSE_LOCKED` 拒绝 → 添加 Comment Pin 显示角标 → 按 `⌘I` 发送局部派单后在首页“Agent 任务”可见 → 外部模拟 AI 用 `group_id` 编辑未锁定章节后出现审阅浮条，点击“整轮撤回”恢复原稿且不影响人类已编辑章节；
    2. 调研视图：正确按 `SourceKind` 渲染三档徽章；点击某条 `ModelInference` 的“确认采纳”后记录状态更新为 `accepted` 且项目修订递增；点击“派单补研”在 `workbench_requests` 中生成对应记录；
  - 1440px 与 390px 宽度下无横向溢出、无元素重叠。

---

### WP6：验收复盘飞轮（`pm-verify`）与标准外部 MCP 连接器模板

- **目标**：打通 5 项原子能力的最后一环——把 PRD 规则契约、原型空间自检与 M4 交付证据可视化串联，并支持一键将复盘经验回流到 `Memory` 供下一轮向内调研使用；同时交付 1 个真实可跑的标准 MCP 连接器示例模板，验证生态闭环。
- **服务的路由行**：第 2 行（AI 验收闭环）+ 第 3 行（人机复盘接力）。
- **核心改动文件**：
  - `src/workbench.rs`：新增官方内置插件 `pm-verify`（`id: "pm-verify"`, `pack: "pm"`, `contributes.views: [{ id: "verify", slot: "project-tab", title: "验收", entry: "builtin:pm-verify", order: 40 }]`）。
  - `src/studio/verify_view.mjs`（新建，挂载于 `builtin:pm-verify`）：
    - **规则覆盖矩阵**：将项目 `rule_contract` 规则列表、M4 `ArtifactManifest` 验收报告（只读展示，不篡改 M4 状态）以及最新 `design_measure` 空间自检报告聚合在一张覆盖表中；
    - **双向定位跳转**：
      - 点击规则 ID（如 `[R01]`）直接跳转到 `pm-documents` 对应 PRD 章节并高亮滚动；
      - 点击关联页面/元素（`data-trace-ref` / `board_id`）直接跳转到 `pm-prototypes` 对应画板；
    - **一键发起修复派单**：对未覆盖规则或失败检查项，一键带失败上下文向 `workbench_requests` 发起修复派单；
    - **复盘经验回流 `Memory`**：提供“沉淀为可复用经验”轻表单，复用既有 `experience_prepare` + `experience_apply`（或项目内 `knowledge_record` `kind: decision/constraint`）将本次踩坑与设计结论固化进知识库，下轮 `context_search` 自动命中，形成向内调研飞轮。
  - `examples/workbench-plugins/mcp-reference/`（新建，**标准外部 MCP 接入模板**）：
    - 完整 `protocol: 2` 插件目录：`plugin.json`（`runtime.kind: "mcp"`, `transport: "stdio"`）、零外部依赖 Node.js MCP Server（`server.mjs`，实现标准 `initialize` / `notifications/initialized` / `tools/list` / `tools/call`）、`skills/usage/SKILL.md`、`ui/panel.html`（沙箱 iframe 视图通过 `postMessage` 调用自身 MCP 工具）与 `README.md` 接入说明。
- **WP6 退出门禁**：
  - Chrome 真实交互测试（`tests/project_studio.mjs`）：打开“验收”Tab，展示规则覆盖矩阵；点击 `[R01]` 跳转到 PRD 对应章节；点击原型追踪跳转至对应画板；提交 1 条复盘沉淀后在项目知识库 / `context_search` 中可检索到；
  - `tests/workbench.rs` + `tests/workbench.mjs` 实测安装 `examples/workbench-plugins/mcp-reference/`：首页不预启动子进程 → 调用 `workbench_plugin_tools` 与 `workbench_plugin_call` 返回真实 MCP 工具结果 → 沙箱 iframe 内通过 `postMessage` 调用本插件 MCP 工具成功 → 卸载插件后清理干净。

---

### WP7：协议/Skill 文档同步、打包清单与全链路验收门禁

- **目标**：同步所有随包文档、Skill、方法目录与打包资源，执行完整构建、自动化套件与真实 Chrome 视觉截图复核，交付无遗漏的验收证据包。
- **服务的路由行**：全链路交付验收。
- **核心改动文件**：
  - `build.rs`、`src/studio/server.mjs`：核对新增的顶层 `src/studio/*.mjs`（`slots.mjs`、`plugin_host.mjs`、`prd_view.mjs`、`discovery_view.mjs`、`verify_view.mjs`，必须平铺在 `src/studio/` 根目录以匹配 `build.rs` 的单层扫描逻辑）全部编入 `studio.json` 且在 `server.mjs` `assets` 表中注册，确保发布态（无源码目录运行 `pm-studio studio`）100% 可用。
  - `.agents/skills/pm-studio/references/workbench.md`：更新为 v2 开放插件协议手册（v1/v2 兼容、MCP 懒启动、Skill 渐进披露、沙箱 iframe 与诚实权限声明、统一派单总线）。
  - `.agents/skills/pm-studio/references/workflow.md` & `.agents/skills/pm-studio/SKILL.md`：补充 `workbench_requests` 认领与租约协议、`doc_read` / `doc_edit` / `doc_compile_contract` 单源双读 PRD 工作流、`workbench_plugin_skill_read` 渐进阅读协议。
  - `ROADMAP.md`、`README.md`、`README.en.md`、`docs/implementation.md`：更新实际工具总数（44 → 50，见第 3 章）、版本进度与验收记录。
- **WP7 最终验收门禁（全部必须执行并留存证据）**：
  1. `cargo fmt --check`
  2. `cargo clippy --locked --all-targets -- -D warnings`
  3. `cargo build --locked`（增量构建一次，确认 `build.rs` 打包全部前端资产无遗漏）
  4. `cargo test --locked`（串行/标准跑法，记录精确通过数，不得跳过任何用例）
  5. `node --check` 覆盖全部修改与新增的 `.mjs` / `.js` 文件
  6. Node + 真实 Chrome 全量测试（单独顺序运行，避免并行 Chrome CPU 争抢）：
     - `node --test tests/workbench.mjs`
     - `node --test tests/project_studio.mjs`
     - `node --test tests/canvas.mjs`
  7. RQG 流程：按 `.agents/skills/repository-quality-guard/SKILL.md` 执行并在验收报告中**如实记录实际输出与退出码**（若仍为 `mappingproxy` 环境错误则如实注明，绝不伪造通过）。
  8. **真实 Chrome 视觉截图证据包**（落盘到 `.tmp/standard-workbench-verify/`，不少于 5 张 1440×900 截图 + 1 张 390×844 移动端截图）：
     - `01-home-workbench-dispatch-and-slot-card.png`：首页（意图派单条 + Agent 任务 + 非 PM 插件 `weekly-brief` 沙箱卡片 + 插件权限标签）
     - `02-project-prd-0token-lock-review-bar.png`：项目 PRD 视图（规则锚点徽章 + 锁图标 + Comment Pin + AI 审阅浮条）
     - `03-project-discovery-confidence-board.png`：项目调研视图（`SourceKind` 三级置信度分栏 + 确认/补研按钮）
     - `04-project-verify-matrix-and-retro.png`：项目验收视图（规则覆盖矩阵 + 双向跳转入口 + 复盘沉淀表单）
     - `05-project-canvas-disabled-and-mcp-plugin.png`：停用 `pm-prototypes` 后顶栏整洁隐藏 + MCP 示范插件运行状态
     - `06-mobile-390-responsive.png`：390px 窄屏工作台无横向溢出验证
     - 同步生成 `.tmp/standard-workbench-verify/verification.md` 汇总全部命令结果、工具数量、文件清单与视觉自查结论。

---

## 第 3 章：工具增量清单与文件改动地图

### 3.1 CLI / MCP 共享工具增量（44 → 50 个，零破坏旧工具）

| 序号 | 新工具名 | 所属 WP | 作用 | 是否接入 `observability` |
| :--- | :--- | :--- | :--- | :--- |
| 45 | `workbench_plugin_tools` | WP1 | 懒启动发现并返回指定 v2 MCP / v1 进程插件的工具列表 | 是（不含参数正文） |
| 46 | `workbench_plugin_skill_read` | WP1 | 渐进披露按需读取指定插件的 `SKILL.md` 或 `references/` | 是（仅记插件/Skill ID） |
| 47 | `workbench_requests` | WP2 | 统一跨模块派单总线（list/create/claim/renew/release/force_release/complete/reject/cancel + canvas 桥接） | 是（记 `run_id`，禁记 `prompt`/`snippet`） |
| 48 | `doc_read` | WP4 | 有界切片读取 Markdown PRD（outline/section/contract/comments/history） | 是（不记文档正文） |
| 49 | `doc_edit` | WP4 | 原子编辑 Markdown PRD（章节/规则/表格/批注/批量/隔离撤销/锁护栏/自动 rebase） | 是（记 `run_id`，不记正文） |
| 50 | `doc_compile_contract` | WP4 | 单源 Markdown 确定性投影 M4 `rule_contract` JSON 与校验诊断 | 是（记规则数与摘要） |

### 3.2 新增与核心修改文件地图

```text
src/
├── workbench.rs                  # WP1/WP2/WP3/WP5/WP6：v2 清单、contributes、内置 pm-discovery/pm-verify、派单聚合
├── workbench/
│   ├── mcp_client.rs             # WP1（新建）：零依赖标准 MCP stdio 连接池 + loopback-only HTTP 客户端
│   └── requests.rs               # WP2（新建）：统一派单总线、PID 并发锁、租约与 canvas 桥接
├── doc.rs (或 src/doc/)           # WP4（新建）：单源 Markdown 解析/投影、doc_read/doc_edit、侧车历史与锁
├── api.rs / main.rs / lib.rs     # WP1/WP2/WP4：注册 6 个新共享工具与 CLI 子命令
├── observability.rs              # WP2/WP4：核验新工具观测摘要过滤（不落盘正文/提示词）
└── studio/
    ├── server.mjs                # WP1/WP4/WP7：/plugin-view/ 隔离托管、/api/doc_* 与 /api/record_decide 路由
    ├── plugin_host.mjs           # WP1/WP3（新建）：插件视图宿主、pm-prototypes 解耦生命周期、postMessage 桥接
    ├── slots.mjs                 # WP3（新建）：项目页通用插槽宿主（按已启用插件动态装配 Tab/侧栏）
    ├── projects.mjs              # WP2/WP3/WP4/WP5：解耦硬编码 canvas、接入新白名单工具与受控人工写入口
    ├── workbench.mjs             # WP1/WP2：首页派单输入条、沙箱 home-card 渲染、v2 权限标签
    ├── app.mjs                   # WP3：改由 slots.mjs 驱动项目顶栏与视图切换
    ├── prd_view.mjs              # WP5（新建）：0-Token PRD 轻直操、锁条款、Comment Pin、⌘I 派单与审阅浮条
    ├── discovery_view.mjs        # WP5（新建）：三级置信度调研看板与一键拍板/补研
    ├── verify_view.mjs           # WP6（新建）：规则覆盖矩阵、双向跳转与复盘回流 Memory
    └── studio.css                # WP1/WP2/WP5/WP6：工作台与三套新视图高可读样式

adapters/
└── dsh-workbench/                # WP3：同步新动作白名单、DSH Host 工具与 v2 视图槽位透传

examples/workbench-plugins/
├── weekly-brief/                 # WP1（新建）：非 PM 角色示范插槽插件（v2 slot + home-card + Skill）
└── mcp-reference/                # WP6（新建）：标准外部 MCP 连接器模板（v2 mcp stdio + Skill + 沙箱面板）

tests/
├── workbench.rs / workbench.mjs  # WP1/WP2/WP3/WP6：v2 协议、MCP 懒启动、派单并发、三态解耦测试
├── doc.rs                        # WP4（新建）：单源投影 M4 联动、锁护栏、rebase、隔离撤销测试
└── project_studio.mjs            # WP3/WP5/WP6：PRD 0-Token、调研三档拍板、验收双向跳转与复盘 E2E

.agents/skills/pm-studio/
├── SKILL.md                      # WP7：同步新工具与渐进 Skill 约定
└── references/
    ├── workbench.md              # WP7：升级为插件协议 v2 手册
    └── workflow.md               # WP7：补充单源 PRD 与统一派单工作流
```

---

## 第 4 章：已知环境与验证提示

1. **本机 Playwright 路径参考**（如环境未全局安装 `playwright`）：
   - 运行 Chrome E2E 时可优先检测本机已安装 Playwright 或通过环境变量注入：
     `PM_STUDIO_PLAYWRIGHT="/Users/ldh/Library/Application Support/MiMo Automation/Runtime/0.7.15/products/browser-replay/node_modules/playwright" PM_STUDIO_BROWSER=chrome`
2. **避免并发测试争抢 CPU**：
   - 运行 `cargo test --locked` 与 Chrome Playwright 测试时，请**依次顺序执行**，不要同时并行跑 Rust 测试与多实例无头 Chrome，防止本机瞬时 CPU 满载引发时序超时误报。
3. **绝对禁止项**：
   - 禁止修改 `Cargo.lock` 引入外部 HTTP/Async crate；
   - 禁止给第三方插件 iframe 添加 `allow-same-origin`；
   - 禁止在 `workbench_home` 加载时预启动 MCP 插件进程；
   - 禁止让“采纳审阅”或“完成派单”直接修改 M4 验收通过状态；
   - 禁止将 `prompt`、`snippet` 或文档正文写入 `observability` 日志；
   - 禁止跳过失败用例或把 RQG 启动异常伪装为通过。
