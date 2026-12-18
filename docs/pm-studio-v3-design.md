# PM Studio 3.0 工作台设计

设计修订 · 2026-12-16 · 实施中。

## 1. 定位

PM Studio 3.0 是产品经理的职业工作台。默认入口是**工作台首页**：消息通知、人的待办、Agent 任务、统计指标、项目概览与插件状态；原有项目、任务、文档和原型能力继续保留，项目列表从默认首页下沉为「项目」入口。

顶栏统一保留「工作台 / 项目」全局 Tab，在首页、项目列表和项目页始终可见；项目页同时保留任务、原型、文档导航。首页只展示 4 项核心指标、消息通知、我的待办、待处理 Agent 任务、项目与一块明确标注为示例的自定义区域，其余指标和插件管理折叠。示例区域用于后续接入日程、统计等插件卡片，以及基于使用者想法的自定义规范。

主体只保留首页、工作台核心、协议和接入协议。消息、待办、任务、文档、原型都以插件形式接入；工作台本身也可以作为插件融入其他开放插件库的宿主，例如 DeepSeek Harness。

## 2. 双向开放

| 方向 | 含义 | 实现 |
| --- | --- | --- |
| 别人接入工作台 | 工作台是插件宿主 | 插件清单 + 能力协议（消息、待办、任务、指标、卡片、命令、搜索、工具、连接器） |
| 工作台融入别人 | 工作台是宿主插件 | 宿主适配器；首批提供 DSH Host + Client bundle 与轻量 MCP bundle |
| 双向能力 | 宿主上下文与工作台能力互换 | 连接器端口与统一能力模型；业务插件不感知具体宿主 |

核心不依赖自己的 Web 外壳，也不依赖 DSH 的 Cordis API。界面外壳和宿主适配器只消费同一套能力协议。

## 3. 市场调研结论

调研飞书、钉钉、ClickUp、Linear、Notion、Sunsama、Todoist、Motion 等产品后，工作台首页收敛为四个问题：

1. 什么需要我处理？——消息通知、任务等待输入、产物待复核、验证失败。
2. 我现在做什么？——人的待办与快速记录。
3. 整体怎么样？——可点击到明细的统计指标。
4. 去哪里？——项目概览、最近内容与插件入口。

参考：

- [飞书工作台介绍](https://www.feishu.cn/hc/zh-CN/articles/410718208321)：默认/定制工作台由小组件搭建。
- [钉钉官方组件](http://open.dingtalk.com/document/dashboard/official-components)：布局与容器组件。
- [ClickUp My Tasks](https://help.clickup.com/hc/en-us/articles/18944788880791-My-Tasks-page-formerly-Home)：可增删排序缩放的卡片画布。
- [Linear My Issues](https://linear.app/docs/my-issues)、[Linear Workbench](https://linear.app/docs/workbench)：收件箱、个人问题、Agent 工作台与指标分开。
- [Notion 侧栏与 Home](https://www.notion.com/help/navigate-with-the-sidebar)：Home、Inbox 与自定义导航。
- [Todoist 今天视图](https://www.todoist.com/zh-CN/help/todoist/get-started/plan-your-day-with-the-today-view-UVUXaiSs)：跨项目今日任务、优先级与时间块。
- [Sunsama](https://www.sunsama.com/?p=1103)：Intake → Planning → Focus → Shutdown。
- [Motion 拆解](https://www.atablelist.com/blog/zh/ba503e5a_da49_4cfc_a4bb_bbdc9652ebba)：自动排期与下一步推荐。
- [工作台的设计与思考](https://www.woshipm.com/it/6008367.html)：数据概况、快捷入口、待办、通知与按角色配置。

## 4. 人的待办与 Agent 任务分离

| 维度 | 人的待办 | Agent 任务 |
| --- | --- | --- |
| 面向谁 | 人 | Agent 执行，人参与决策与验收 |
| 谁创建 | 人或待办插件 | Agent 宿主、PM Studio 工作流 |
| 谁完成 | 人勾选完成 | Agent 按阶段推进，通过验收门禁 |
| 状态 | open / done / snoozed | running / waiting_input / waiting_capability / failed / completed / cancelled |
| 首页表现 | 复选框、截止、优先级 | 状态、阶段、下一步与打开任务 |
| 数据归属 | 待办插件（个人作用域） | PM 任务插件（项目作用域） |
| 互相修改 | 不能 | 不能 |

`workbench_todo_update` 只操作人的待办；传入任务 id 返回 `TODO_NOT_FOUND`。待办可带 `source_ref` 引用任务/文档/原型，但不复制或改写来源状态。

## 5. 插件协议

插件目录提供 `plugin.json`：

- `protocol`: 1
- `id`: 1 至 64 位小写字母、数字或短横线
- `name`、`version`、`description`
- `scope`: `personal`、`project` 或 `both`
- `runtime`: `declarative`（读取插件目录内 JSON，不执行代码）或 `process`（`command` + `args`，stdio JSON-RPC，3 秒超时）
- `capabilities`: `todos`、`notifications`、`tasks`、`metrics`、`cards`，值为 `true` 或 `{ "file": "相对路径" }`
- `tools`: 进程插件声明的 AI 工具名、说明与输入 schema

声明式数据文件默认名：`todos.json`、`messages.json`、`tasks.json`、`metrics.json`、`cards.json`。

进程插件每行一个 JSON-RPC 2.0 对象：

- `snapshot`：返回插件贡献的全部数据。
- `action`：`capability: "todo"`，`action: "create" | "update"`。
- `tool`：`name` + `input`，由 `workbench_plugin_call` 调用。

核心只保存通知的已读/归档展示状态，不复制插件正文。插件目录最多 100 个文件、总计 2 MiB，拒绝符号链接；进程插件不是安全沙箱。

## 6. 内置插件与模块边界

| 插件 | 能力 | 作用域 | 说明 |
| --- | --- | --- | --- |
| `local-todos` | todos、metrics | personal | 人的本地待办 |
| `local-inbox` | notifications、metrics | personal | 本地消息与通知 |
| `pm-tasks` | tasks、notifications、metrics | project | 原有 Agent 任务、阶段与验收 |
| `pm-documents` | notifications、metrics | project | 项目文档与待复核提醒 |
| `pm-prototypes` | notifications、metrics | project | 项目原型与待复核提醒 |

所有内置插件与第三方插件使用同一协议，可禁用；内置插件不能移除。`src/workbench.rs` 实现核心、协议、存储与聚合；`src/studio/workbench.mjs` 只渲染首页。

## 7. 数据与兼容

- 个人作用域：`PM_STUDIO_HOME`（默认 `~/.pm-studio`）下 `workbench/` 保存偏好、本地待办、本地消息、通知展示状态与已安装插件。
- 项目作用域：现有 `.pm-studio/project.json`、任务、文档、原型数据与修订规则不变。
- 现有 28 个工具名称与行为保留，新增 11 个工作台工具与 1 个绘制状态工具，共 40 个工具。
- 原项目列表页面保留为「项目」入口；项目内任务、原型、文档页面不变。
- CLI 新增 `workbench-data`、`workbench-action`，不写项目运行日志。

## 8. DeepSeek Harness 适配

- `adapters/dsh-workbench/`：完整 bundle。Host 面注册 6 个 `pm_studio_*` 工具和同源 `/pm-studio-workbench` 路由；Client 面注册 `main` 面板和 `sidebar.panellist` 入口。
- `adapters/dsh-workbench-mcp/`：配置型 MCP bundle，通过 `pm-studio serve` 暴露全部 MCP 工具，无界面。

适配器只做协议翻译，不复制工作台业务状态。插件清单、工具 schema、同源路由和 Client 注册已在本地用 mock Cordis/ModuleLoader 与 DSH 安装的 schema 校验器验证；在 DSH 桌面实际安装后的槽位渲染与工具调用仍按 DSH 版本单独验收。

## 9. 验证

- Rust：`cargo fmt --check`、`cargo check --locked`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`。
- Node：`tests/workbench.mjs` 覆盖工作台 API、插件安装/禁用/移除、默认首页与项目/任务跳转；`tests/project_studio.mjs` 保持项目浏览、画布和离线回退。
- 协议验证：声明式与进程插件、人类待办与 Agent 任务隔离、通知已读/归档、DSH Host 工具与路由 mock 验证、DSH 工具 schema 校验。

## 10. 后续

- 插件市场/远程插件与更强的进程隔离。
- 首页卡片显示/隐藏/排序与角色预设。
- DSH 桌面真实安装、槽位渲染和跨宿主实测。
- 与宿主会话/日历/邮件/IM 的连接器插件。
