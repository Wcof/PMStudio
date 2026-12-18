# PM Studio

PM Studio 4.0 是标准产品经理工作台：在现有 Agent 宿主中研讨需求、交付和迭代。默认入口是工作台首页（消息通知、人的待办、Agent 任务、统计指标与项目概览），原有项目、任务、文档、原型和画布继续保留。主体只保留工作台核心与协议，消息、待办、任务等能力以插件接入；工作台也可以作为插件融入 DeepSeek Harness 等开放插件库的宿主。

[安装与接入](INSTALL.md) · [3.0 工作台设计](docs/pm-studio-v3-design.md) · [工作台与插件协议](.agents/skills/pm-studio/references/workbench.md) · [内置画布](.agents/skills/pm-studio/references/canvas.md) · [方法目录](methods/README.md) · [2.0 完整设计](docs/pm-studio-v2-design.md) · [2.5 架构展示](docs/pm-studio-architecture.html) · [当前进度](ROADMAP.md) · [English](README.en.md)

## 工作台首页

从本仓库启动 4.0.0 本地工作台，使用 Node.js 22.20 或更新版本。

```sh
cargo build --locked
./target/debug/pm-studio studio
```

启动后进入「工作台」首页：

- **消息与通知**：任务等待输入、受阻/失败、产物待复核和插件消息；支持已读、归档，不复制任务或消息正文，不保存提示词或密钥。
- **我的待办**：人的行动，可快速添加、设置优先级/截止、勾选完成；与 Agent 任务分开，勾选待办不会修改任务状态。
- **Agent 任务**：PM Studio 原有任务，由 Agent 宿主按阶段执行与验收；工作台只展示状态、下一步和入口，不能在待办中勾选完成。
- **统计指标**：活跃项目、待我处理的 Agent 任务、文档、原型等，由各插件贡献定义并汇总。
- **项目与插件**：查看项目概览、进入原有项目工作区，或启用/禁用/安装/移除工作台插件。

顶部导航的「项目」进入原有项目列表。从 Codex、Claude Code、DeepSeek Harness、ZCode、WorkBuddy 与 AtomCode 的本地会话记录提取目录与时间，按真实目录合并。只列出完整安装 PM Studio 的项目。检索与安装依据见[项目工作空间](docs/implementation.md#项目工作空间)。

- 项目列表按最近活动排序，可搜索项目、路径或宿主，筛选进行中、待处理和已完成。状态取自任务和当前验收，来源表示目录有对应宿主会话。需要继续开发时回到原宿主，完成后刷新项目。
- 找不到会话时，用「打开本地项目」补充已安装的目录，或运行 `./target/debug/pm-studio studio ../plan ../demo`。最近记录只保存目录。`--no-open` 只打印本机地址。
- 单击选中项目卡片，双击打开。用键盘聚焦后按 Enter，触屏轻点即可进入。点击左上角返回首页更换项目。
- 进入「任务」查看 AI 的执行流程、交付验收、研究与决策和执行记录。进入「文档」查看 PRD 等项目文档。用 ⌘ K 或 Ctrl K 搜索项目内的内容。
- 进入「原型」查看全部画板。拖动画板调整编排，双击进入单页编辑，点「返回总览」回到原来的视角。单页编辑用「矩形」「文字」工具在画布直接画出元素，再改字、拖动、缩放或调整样式；切换到「交互」可操作原型。保存编辑会修改原稿。
- 项目缩略图优先使用登记的验收截图。无截图时，可在可信原型上点「生成封面」，通过 Playwright 和 Chromium 截取入口画板。封面仅在本次运行期间保留。
- 支持 Service Worker 的浏览器首次加载成功后，同一地址服务中断可显示静态首页。重新启动时使用新的本机地址。浏览器不离线缓存项目内容。

## 工作台插件与接入

工作台插件协议见 [工作台与插件协议](.agents/skills/pm-studio/references/workbench.md)，示例在 [examples/workbench-plugins](examples/workbench-plugins/README.md)：

- 声明式插件：只需 `plugin.json` 与 `todos.json` / `messages.json` / `metrics.json` / `tasks.json` / `cards.json`，不执行代码。
- 进程插件：`runtime.kind = process`，通过 stdio JSON-RPC 提供 `snapshot` / `action` / `tool`，3 秒超时。
- 人的待办使用 `workbench_todo_create` / `workbench_todo_update`；Agent 任务只读展示，不能通过待办工具修改。

AI 可通过 `workbench_protocol` 读取清单与数据格式，写插件目录后调用 `workbench_plugin_install` 安装，再用 `workbench_home` / `workbench_plugin_call` 验证。CLI 提供 `workbench-data` 与 `workbench-action`，不写项目运行日志：

```sh
./target/debug/pm-studio workbench-data --input '{}'
./target/debug/pm-studio workbench-action workbench_protocol --input '{}'
./target/debug/pm-studio workbench-action workbench_todo_create --input '{"title":"写周报"}'
```

融入 DeepSeek Harness：

- `adapters/dsh-workbench/`：完整 bundle，Host 注册工作台工具与同源路由，Client 在 DSH 左侧导航增加 PM Studio 入口并在主面板显示工作台首页。
- `adapters/dsh-workbench-mcp/`：配置型 MCP bundle，通过 `pm-studio serve` 暴露全部 MCP 工具，不增加界面。

个人工作台数据位于 `PM_STUDIO_HOME`（默认 `~/.pm-studio`）下的 `workbench/`；项目数据格式与修订规则不变。原有工具全部保留，4.0 后 CLI 与 stdio MCP 共享 **50 个工具**。

## PM Studio 4.0 标准工作台

- 插件协议 v2：`protocol: 2` 支持 `runtime.kind: "mcp" | "slot"`、标准 MCP 懒启动/连接池、Skill 渐进披露（`workbench_plugin_skill_read`）与 `contributes` 的 `home-card` / `project-tab` / `sidebar-panel` 插槽；沙箱 iframe 无 `allow-same-origin`，经 `pm-studio-plugin-v2` 白名单桥接。5 个旧内置插件 ID 保持，新增 `pm-discovery` 与 `pm-verify`。
- 统一派单总线：`workbench_requests` 支持 list/create/claim/renew/release/force_release/complete/reject/cancel，5 分钟租约、`run_id` 归属与 `kind: canvas` 透明桥接。首页「向 Agent 派单」一句话入口提交后进入 Agent 任务列表。
- 单源双读 PRD：`doc_read` 有界读 outline/section/contract/comments/history；`doc_edit` 支持章节、规则、表格、批注、batch、锁护栏、同文件跨章节自动 rebase 与人/AI 隔离撤销；`doc_compile_contract` 把 Markdown 规则确定性投影为 M4 `rule_contract`，不改写 ArtifactManifest 验收态。
- 0-Token 人工直操：文档视图双击改段/改表自动保存、锁条款、Comment Pin、⌘I 局部派单与 AI 审阅浮条；调研视图按 SourceKind 分三级置信度并确认/驳回/补研；验收视图聚合规则覆盖矩阵、双向跳转与复盘回流 Memory。
- 示例：`examples/workbench-plugins/weekly-brief/`（非 PM 周报插槽）与 `examples/workbench-plugins/mcp-reference/`（零依赖标准 MCP 连接器模板）。实现方案见 [标准工作台实施总方案](docs/pm-studio-standard-workbench-plan.md)。

## 使用方式

在产品项目目录安装通用前置 [pm-studio Skill](.agents/skills/pm-studio/SKILL.md)，再完成程序、MCP 与 Hook 接入。

安装入口需要 Node.js 22.20 或更新版本。首次构建 PM Studio 程序需要 Git 和 Rust 1.89 或更新版本，Agent 会按安装指引检查环境。

```sh
npx skills add Wcof/PMStudio --skill pm-studio
```

该命令只安装 Skill 文件。首次对 Agent 说“用 PM Studio 初始化当前项目并配置当前宿主”时，Agent 必须执行随包安装器。也可直接运行（将 `codex` 换成实际宿主；全部宿主用 `all`）：

```sh
node .agents/skills/pm-studio/scripts/setup.mjs --root "$PWD" --hosts codex
```

安装器支持 Codex、Claude Code、WorkBuddy／CodeBuddy、ZCode、DeepSeek Harness 和 AtomCode，安装项目内程序、初始化并验证实际 MCP 调用。其他服务器、Hook 与权限配置保留。Codex／ZCode 的项目级信任、宿主重新加载，以及 DeepSeek overlay 的启动加载，按安装回执完成。加 `--check` 可检查安装状态。

AtomCode 使用 `--hosts atomcode`，生成项目 `.mcp.json` 与共享 Skill，完成前使用显式任务检查。原型统一使用项目自带画布。

画布型原型默认交付“单页设计＋整体总览”：保留可独立查看的单页，完成后将全部业务界面与关键状态汇集到同一可编辑总览画布，后续修改同步更新。用户可明确选择其他组织方式，详见 [画布交付规则](.agents/skills/pm-studio/references/workflow.md#canvas-delivery)。

可用 `--agent codex`、`--agent claude-code`、`--agent codebuddy` 等选择 Skill 安装目标。WorkBuddy 桌面使用 `.workbuddy` 项目入口，MCP 还需用户级登记；使用 `--hosts workbuddy` 后按回执导入，或显式提供 `--workbuddy-config`。DeepSeek Harness 的 overlay 也需显式加载，默认不依赖未安装的 Hook 桥接插件。安装位置与权限步骤见 [安装说明](INSTALL.md)。

在产品目录的新会话里直接说“帮我做一个需求：……”，即可由已发现的 Skill 接入产品流程。显式入口：Claude Code、CodeBuddy、WorkBuddy 使用 `/pm-studio` 或安装器提供的 `/PM Studio`；Codex 使用 `/skills` 选择 PM Studio 或 `$pm-studio`。其他宿主的 `/PM Studio` 仅在能够作为文本送达模型时生效。两种入口都遵循宿主权限，详细触发条件和重装验收见 [安装协议](.agents/skills/pm-studio/references/install.md)。

安装后可直接告诉 Agent “用 PM Studio 讨论商城成熟方案”“根据当前规则直接生成一页 Demo”或“将退货期限改为 15 天，更新相关规格与页面”。Agent 先检索内部知识，按需读取方法，通过阶段检查点推进。

| 选择 | 对行为的影响 |
| --- | --- |
| 研讨 / 直接交付 | 控制用户参与节点与自主完成的范围 |
| Demo / 持续项目 | 控制交付范围与后续维护关系 |
| 模型主导 / 搜索主导 | 控制知识展开与外部研究顺序 |

三种选择独立保存。模型知识、用户声明、项目材料、互联网观察和实现证据分别记录来源。当前项目中的决定、引用关系与产物摘要供后续会话继续使用。

### 恢复上次任务

当前源码为 3.0.0。先用 `task_list` 确认任务，再用 `task_resume` 核对当前依据。`completed` 保留历史结果。若 `invalidated_inputs` 或 `completion_issues` 非空，按提示复核来源、文件和验收条款。已结束任务的后续工作通过 `task_start` 的 `parent_id` 建立关联，保留原历史。修订中的任务会在上下文阶段重新绑定显式来源和依赖。

接续结果中的 `delivery_status` 列出各产物状态，`unverified_artifacts` 标明待核对项，`rule_consumers` 给出共享规则的引用关系。未登记的产物会返回 `ARTIFACT_UNREGISTERED`。原型的布局与视觉截图都须完整解码并符合登记尺寸。只有 PNG 文件头、像素损坏或缺少结束块时，需要重新采集有效截图。程序仍需审阅者核对画面内容。详见 [验收协议](.agents/skills/pm-studio/references/verification.md)。

## 内置画布

八个模块如何协作见 [3.0 工作台设计](docs/pm-studio-v3-design.md)（2.5 模块架构见[架构展示](docs/pm-studio-architecture.html)）。M7 设计工作台负责可编辑原型和反馈，M4 负责交付验收，3.0 新增的 workbench 负责首页、插件协议与人的待办。任务接续时，`task_resume.delivery_status` 给出独立原型的 `design_snapshot` 参数。CLI 和 MCP 可在不启动浏览器时读取画板、流程和待处理反馈。

2.5.0 的 [画布源码](src/canvas/) 在构建时编入 pm-studio 程序，并随安装落到项目的 Skill 目录，使用 Node.js 和浏览器，无需另装设计插件。项目内的 HTML、CSS 和脚本同时驱动总览、单页、演示与试用。先在仓库体验 [会议室预约](examples/room-booking/README.md)。

```sh
cargo build --locked
./target/debug/pm-studio call design_snapshot --input '{"directory":"examples/room-booking"}'
./target/debug/pm-studio canvas examples/room-booking
```

通过 MCP 绘制时，Agent 用 `design_generation` 报告开始、每批写入和结束，画布局部刷新并显示目标描边、柔光和轻粒子。普通文件变化只刷新内容。用户操作会隐藏当前批次反馈；并行运行分别结束，60 秒无更新自动过期。详见 [绘制实时反馈](.agents/skills/pm-studio/references/canvas.md#canvas-generation)。

独立打开画布时，左侧按分组列出全部画板，右侧大画布展示所有页面。在画布上拖动画板调整位置与排布，点击画板可选中聚焦，双击画板进入单页编辑。单页中左侧常驻「图层」悬浮窗列出当前画板元素层级，点击可选元素、悬停可预览；用「矩形」「文字」工具直接拖动画出元素，拖动元素移位，拖 8 个控制点缩放大，双击纯文本改字。右侧可精确调整坐标、宽高与样式，修改会在短暂停顿后自动写回原型，选中后可「复制元素」或按 Ctrl/Command+D 复制。支持撤销、重做、Delete 删除和版本对照。按 ⌘ K 或 Ctrl K 查找命令。左侧「新增画板」可新建空白画板并直接进入单页编辑。「演示」按画板顺序翻页；旁边的「试用」直接打开当前画板的原稿 HTML，可点击、输入和跳转，底部可重新开始或退出。安装后从产品项目根目录运行以下命令，将示例路径换成实际原型目录。

```sh
.pm-studio/runtime/bin/pm-studio canvas pm/artifacts/prototype
.pm-studio/runtime/bin/pm-studio canvas pm/artifacts/prototype --feedback
```

每套原型使用独立子目录。该目录中的网页、脚本、样式表、JSON 和支持的媒体文件会随 ZIP 导出，并参与交付复核。请把截图、报告和私人材料放在目录外。交付目录内的 `.cache/` 和 `node_modules/` 为本地缓存，不计入修订或项目容量，业务写入会拒绝这两类路径。旧项目直接存放在 `artifacts/` 根的原型仍按显式文件和同层 `canvas.json` 核对。

工作台只监听本机。加 `--no-open` 获取两个本地入口，停止前台进程后用相同命令重开。ZIP 可导出交互演示与网页原稿。PNG、PDF 和图片式 PPTX 需要 Playwright 与 Chromium。多状态配置、导出范围与文件摘要见 [画布手册](.agents/skills/pm-studio/references/canvas.md)。

## 本地运行

需要 Rust 1.89 或更新版本。

```sh
cargo build --locked --release
./target/release/pm-studio --version
./target/release/pm-studio tools
./target/release/pm-studio --root /absolute/path/to/project serve
```

CLI 与 MCP 使用同一接口。CLI 的 `call TOOL --input JSON` 返回 JSON，`@FILE` 读取输入文件，`-` 从标准输入读取。首次初始化的示例见安装文档。

2.3.2 增加本地运行探针：`pm-studio --root /absolute/product diagnostics` 汇总实际 MCP／CLI 调用、原生 Hook、显式检查与门禁结果，区分安装探测和真实使用。日志最多保留 3 份、每份 2 MiB，不记录提示词、参数正文或密钥，不上传网络。修复旧任务缺文件导致新会话 Hook 起点丢失，以及 Buddy 的阻断输出。诊断不代替宿主信任或续跑验收，详见 [运行观测](docs/pm-studio-runtime-observation.md)。

2.3.4 支持按项目、任务与本次执行查询：内部 MCP 调用 `runtime_diagnostics`，或 CLI 使用 `diagnostics --task <task_id> --run <run_id>`。工具 `_trace` 关联执行，时间线记录阶段前后状态、方法读取及逐项 Check；Hook 保留检查任务与调用关联。阶段汇报复用任务结果，外部工具使用标为模型声明，缺少关联、保留窗口与宿主执行边界明确显示，不规定模型的工具顺序或设计选择。

## 核心模块

| 模块 | 实际职责 |
| --- | --- |
| workspace | 项目配置、路径约束、锁、修订、恢复事务、V1 导入与范围转换 |
| workflow | 任务契约、知识失效、阶段检查点、等待、接续与逐条验收 |
| knowledge | 内求、外求与综合结果的结构和来源校验 |
| delivery | 产物登记、内容检查、证据摘要、影响分析、原型与实现对齐 |
| memory | Markdown 记录、来源、决定替代、项目和个人库检索、经验沉淀 |
| capabilities | 52 项方法与 113 份参考（含设计规范及许可）的按需读取、版本校验、工具匹配和具体接入计划 |
| design | 原型画板、静态资源、编辑历史、标注、导出与只读设计快照 |
| workbench | 3.0 工作台核心：首页聚合、个人作用域、插件清单/协议、人的待办与通知展示状态、声明式与进程插件 |

项目配置位于 `.pm-studio/project.json`，任务与事务记录位于 `.pm-studio/`。默认业务目录为 `pm/`，知识使用 YAML frontmatter 与 Markdown，产物、回执及任务使用有版本的 JSON。个人 Markdown 知识库通过注册根目录检索，经验沉淀保留来源快照和独立提交回执。

产物登记必须提供生成时的 `input_digests`，记录直接来源与传递依赖的摘要。来源变更后旧产物和旧检查自动标记过期。单文件上限 4 MiB，变更集 8 MiB，项目数据和个人笔记集合各 64 MiB，个人库根必须存在且互不重叠。

多文件交付通过 `supporting_files` 绑定源码和资源，`prototype_pages` 将页面 ID 对应到实际 HTML 或浏览器导出的 DOM 快照。任一声明文件变化会使检查过期。`import_discover` 识别 V1 规则块和 setup 凭据，返回配置冲突、文件盘点及导入批次。`import_prepare` 保留原文，映射事实、规则、验收、决定和假设，重复摄入保留首次来源及已有核对状态。

2.1 的综合阶段要求结构化研究依据。`model_first` 只改变顺序；新产品与原型默认研究相似产品的流程、信息架构和设计，保存实际观察及采用取舍。已有研究可复用，用户明确离线或局部修改可引用真实依据记录例外。检索工具由宿主提供，Rust 核心校验研究记录，不自动代替宿主浏览网页。

2.2 内置 Web、H5、微信小程序、iOS／Android 设计基线和视觉复审方法，随程序打包，读取不依赖第三方网站。只有前置 Skill 时也有简版设计基线。断网或研究工具不可用时使用 `bundled` 模式记录内置规范的版本、摘要与完整来源，继续不依赖实时资料的设计；当前竞品仍标未核验，用户明确要求的实时研究与实际页面检查不被豁免。第三方方法采用范围、固定修订与许可见 [设计研究](docs/pm-studio-design-research.md)。

2.3.3 将设计研究、资产复用与视觉证据接到生成链。新设计与视觉重做按 [设计研究与资产复用](.agents/skills/pm-studio/references/design-reuse.md) 自主选择相关产品和主设计体系，核对并复用真实组件与 Token，先查看代表页面再扩展全部范围。指南同时随 `prototype-plan` 的 `design-reuse.md` 分发。视觉报告需绑定实际 PNG、页面状态、视口、设计来源与具体观察，存在未解决阻断问题时不能通过；画布和 HTML 分别复审，几何检查不替代画面验收。

原型不预设页数，按角色、需求、完整流程与信息架构规划，必要页面随需求增加。重做时重新评估旧页面划分，旧产物页数不自动成为本轮约束。2.2.1 移除单份计划的页面、旅程与步骤数量上限；文件及证据容量保护仍适用，容量不足时按流程分批交付并保留全部验收要求。先验证代表页面后继续完成约定范围，不能将样页当完整交付。

默认目标为桌面 Web、1920×1080 CSS px，不自动增加手机适配。明确要求其他尺寸、H5、小程序或 App 时，在原型计划登记目标视口及需求来源；布局门禁仅检查这些尺寸。

2.3.1 登记协议要求 `business_rules` 明确决定、角色、条件、成功后果、失败处理和正反用例；未决关键规则不能通过。`verification_cases` 保存断言、实际操作及覆盖范围。随 Skill 分发的浏览器执行器采集同一对象的跨页状态、权限后果、下载文件、请求示例和目标视口截图，核心从独立观察日志重算，拒绝矛盾的 passed。产物与验收契约分别绑定摘要，改预期也须重验。文档与对应原型还须引用同一 `rule_contract` 文件，登记核对完整规则定义；业务证据不能只有布尔结论，文档引文必须来自已登记文件，浏览器执行记录须对应登记步骤，时间边界可用隔离时钟验证。文档业务复审与视觉判断仍需真实审阅，机器检查不证明规则无遗漏或审美满意。协议和执行命令见 [可复算验收](.agents/skills/pm-studio/references/verification.md)。旧产物保留可读，需按 manifest 3／报告 2 重新登记并实际验证，不会自动改写原有 PRD 或 Demo。

## 会议室预约示例

直接打开 [桌面 Demo](examples/room-booking/index.html)，按 [操作说明](examples/room-booking/README.md) 核对 [PRD](examples/room-booking/prd.md) 与 [共享规则](examples/room-booking/rules.json)。假数据刷新后恢复。浏览器检查按固定时区和时刻执行，失败时查看 `failures` 的断言及证据位置。样例和 [跨模型研究](docs/pm-studio-harness-research.md) 说明已验证范围与局限。

## 验证与开发

```sh
cargo fmt --check
cargo check --locked
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
# 运行本地方法检索对照，输出分组统计和每条候选
node evals/check-method-search.mjs
python3.11 -m unittest tests.test_post_generation_hook tests.test_repository_contract -q
# 已有 Playwright 模块和 Chrome 时；先由 cargo test 构建 CLI
PM_STUDIO_PLAYWRIGHT=/absolute/path/to/playwright PM_STUDIO_BROWSER=chrome node --test tests/browser_verification.mjs tests/canvas.mjs tests/project_studio.mjs tests/workbench.mjs
PM_STUDIO_PLAYWRIGHT=/absolute/path/to/playwright PM_STUDIO_BROWSER=chrome node evals/room-booking.mjs
```

Rust 行为测试覆盖实际 CLI、stdio MCP、八种任务契约、重试、锁、修订冲突、中断恢复、知识替代、原型完成门禁、V1 导入与个人库沉淀。Python 命令执行保留的 V1 回归。宿主与真实模型的实测范围、未完成验收和质量报告状态统一记录在 ROADMAP。

构建与验证复用仓库同一份 `target/` 和增量缓存，仅在源码变化时增量编译，不新建多个 target 或反复构建新包。项目内已安装程序更新时直接替换正在使用的 `.pm-studio/runtime/bin/pm-studio`，不再额外保留多份新构建副本。

## 参考来源

设计借鉴 PM Brain、phuryn PM Skills、Anthropic Product Management、Dean Peters Product Manager Skills、EthanSMC PM Skills、ChatPRD、LLM Wiki 与 Obsidian 的工作流和文件组织。固定修订、许可和采用方式见完整设计第 13 节。MCP 使用官方 Rust SDK。

## V1 迁移对照

以下链接保留原有业务材料和检查基线。2.0 入口通过 MCP 或 CLI 按需读取方法，安装时用 `--skill pm-studio` 选择前置入口，迁移对照用于查阅旧能力来源。

<details>
<summary>查看全部 52 项来源映射</summary>

| V1 材料 | PM Studio 方法 |
| --- | --- |
| [/pm-setup](skills/setup/pm-setup/SKILL.md) | [workspace-setup](methods/workspace-setup/method.md) |
| [/pm-need](skills/discovery/pm-need/SKILL.md) | [task-orchestration](methods/task-orchestration/method.md) |
| [/pm-parallel](skills/discovery/pm-parallel/SKILL.md) | [task-collaboration](methods/task-collaboration/method.md) |
| [/pm-conflict-resolver](skills/utility/pm-conflict-resolver/SKILL.md) | [conflict-recovery](methods/conflict-recovery/method.md) |
| [/pm-collect](skills/discovery/pm-collect/SKILL.md) | [context-intake](methods/context-intake/method.md) |
| [/pm-refine](skills/discovery/pm-refine/SKILL.md) | [knowledge-expansion](methods/knowledge-expansion/method.md) |
| [/pm-grill](skills/discovery/pm-grill/SKILL.md) | [assumption-review](methods/assumption-review/method.md) |
| [/pm-assumption](skills/discovery/pm-assumption/SKILL.md) | [assumption-analysis](methods/assumption-analysis/method.md) |
| [/pm-ideation](skills/discovery/pm-ideation/SKILL.md) | [option-generation](methods/option-generation/method.md) |
| [/pm-interview](skills/discovery/pm-interview/SKILL.md) | [interview-design](methods/interview-design/method.md) |
| [/pm-market](skills/discovery/pm-market/SKILL.md) | [market-research](methods/market-research/method.md) |
| [/pm-persona](skills/discovery/pm-persona/SKILL.md) | [persona](methods/persona/method.md) |
| [/pm-businessmodel](skills/discovery/pm-businessmodel/SKILL.md) | [business-model](methods/business-model/method.md) |
| [/pm-strategy](skills/discovery/pm-strategy/SKILL.md) | [strategy](methods/strategy/method.md) |
| [/pm-vision](skills/discovery/pm-vision/SKILL.md) | [product-vision](methods/product-vision/method.md) |
| [/pm-positioning](skills/discovery/pm-positioning/SKILL.md) | [positioning](methods/positioning/method.md) |
| [/pm-pestle](skills/discovery/pm-pestle/SKILL.md) | [macro-analysis](methods/macro-analysis/method.md) |
| [/pm-ost](skills/discovery/pm-ost/SKILL.md) | [opportunity-map](methods/opportunity-map/method.md) |
| [/pm-metrics](skills/discovery/pm-metrics/SKILL.md) | [metrics-design](methods/metrics-design/method.md) |
| [/pm-northstar](skills/discovery/pm-northstar/SKILL.md) | [north-star-review](methods/north-star-review/method.md) |
| [/pm-prd](skills/delivery/pm-prd/SKILL.md) | [spec-plan](methods/spec-plan/method.md) |
| [/pm-aiprd](skills/delivery/pm-aiprd/SKILL.md) | [engineering-spec](methods/engineering-spec/method.md) |
| [/pm-humanprd](skills/delivery/pm-humanprd/SKILL.md) | [review-spec](methods/review-spec/method.md) |
| [/pm-stories](skills/delivery/pm-stories/SKILL.md) | [stories](methods/stories/method.md) |
| [/pm-sketch](skills/visualization/pm-sketch/SKILL.md) | [prototype-plan](methods/prototype-plan/method.md) |
| [/pm-ia](skills/visualization/pm-ia/SKILL.md) | [information-architecture](methods/information-architecture/method.md) |
| [/pm-flow](skills/visualization/pm-flow/SKILL.md) | [process-flow](methods/process-flow/method.md) |
| [/pm-state](skills/visualization/pm-state/SKILL.md) | [state-model](methods/state-model/method.md) |
| [/pm-journey](skills/visualization/pm-journey/SKILL.md) | [journey-map](methods/journey-map/method.md) |
| [/pm-wireframe](skills/visualization/pm-wireframe/SKILL.md) | [wireframe](methods/wireframe/method.md) |
| [/pm-align](skills/delivery/pm-align/SKILL.md) | [implementation-alignment](methods/implementation-alignment/method.md) |
| [/pm-premortem](skills/delivery/pm-premortem/SKILL.md) | [delivery-risk-review](methods/delivery-risk-review/method.md) |
| [/pm-prioritize](skills/delivery/pm-prioritize/SKILL.md) | [prioritization](methods/prioritization/method.md) |
| [/pm-roadmap](skills/delivery/pm-roadmap/SKILL.md) | [outcome-roadmap](methods/outcome-roadmap/method.md) |
| [/pm-sprint](skills/delivery/pm-sprint/SKILL.md) | [iteration-plan](methods/iteration-plan/method.md) |
| [/pm-triage](skills/delivery/pm-triage/SKILL.md) | [issue-triage](methods/issue-triage/method.md) |
| [/pm-release](skills/delivery/pm-release/SKILL.md) | [release-material](methods/release-material/method.md) |
| [/pm-retro](skills/delivery/pm-retro/SKILL.md) | [retrospective](methods/retrospective/method.md) |
| [/pm-meeting](skills/delivery/pm-meeting/SKILL.md) | [meeting-synthesis](methods/meeting-synthesis/method.md) |
| [/pm-stakeholder](skills/delivery/pm-stakeholder/SKILL.md) | [stakeholder-plan](methods/stakeholder-plan/method.md) |
| [/pm-okr](skills/delivery/pm-okr/SKILL.md) | [objective-plan](methods/objective-plan/method.md) |
| [/pm-experiment](skills/delivery/pm-experiment/SKILL.md) | [experiment-plan](methods/experiment-plan/method.md) |
| [/pm-abtest](skills/delivery/pm-abtest/SKILL.md) | [experiment-evaluation](methods/experiment-evaluation/method.md) |
| [/pm-cohort](skills/delivery/pm-cohort/SKILL.md) | [cohort-analysis](methods/cohort-analysis/method.md) |
| [/pm-sql](skills/delivery/pm-sql/SKILL.md) | [query-design](methods/query-design/method.md) |
| [/pm-pricing](skills/delivery/pm-pricing/SKILL.md) | [pricing-analysis](methods/pricing-analysis/method.md) |
| [/pm-gtm](skills/delivery/pm-gtm/SKILL.md) | [go-to-market](methods/go-to-market/method.md) |
| [/pm-battlecard](skills/delivery/pm-battlecard/SKILL.md) | [competitive-brief](methods/competitive-brief/method.md) |
| [/pm-legal](skills/utility/pm-legal/SKILL.md) | [compliance-review](methods/compliance-review/method.md) |
| [/pm-summary](skills/utility/pm-summary/SKILL.md) | [summary](methods/summary/method.md) |
| [/pm-handoff](skills/delivery/pm-handoff/SKILL.md) | [handoff](methods/handoff/method.md) |
| [/pm-skillauthor](skills/discovery/pm-skillauthor/SKILL.md) | [method-maintenance](methods/method-maintenance/method.md) |

</details>

## 许可

PM Studio 采用 MIT 许可证，历史作者归属保留在 [LICENSE](LICENSE) 中。随仓库提供的 Repository Quality Guard 工程技能遵循其目录内的 [Apache-2.0 许可证](.agents/skills/repository-quality-guard/LICENSE)。
