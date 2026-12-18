# PM Studio 维护进度

## 当前状态

当前源码与本机调试构建为 4.0.0。可用 `./target/debug/pm-studio studio` 打开工作台首页：消息通知、人的待办、Agent 任务、统计指标、项目概览与插件状态；「项目」入口保留原项目列表。主体只保留工作台核心、首页与协议，消息、待办、任务、文档、原型作为内置/第三方插件接入；人的待办与 Agent 任务分开。支持声明式 JSON 插件、stdio JSON-RPC 进程插件，以及 `workbench_*` CLI/MCP 工具；DSH 适配 bundle 位于 `adapters/dsh-workbench/` 与 `adapters/dsh-workbench-mcp/`。详见 [3.0 工作台设计](docs/pm-studio-v3-design.md) 与 [工作台与插件协议](.agents/skills/pm-studio/references/workbench.md)。4.0 标准工作台按 [标准工作台与开放插槽内核实施总方案](docs/pm-studio-standard-workbench-plan.md) 完成 WP0→WP7：50 个共享工具、协议 v2、统一派单、单源双读 PRD、三级置信度调研、验收复盘飞轮。

原 2.6.0 项目浏览、任务、文档、原型与自研画布能力保留；项目格式与旧任务约定不变。按 [8 项用户目标](docs/implementation.md#2026-12-13-目标复核) 继续验收。[会议室预约](examples/room-booking/README.md) 已复核 PRD、可运行原型和自研画布的四个状态。原型统一由自研内置画布承载，外部 Penpot 通道及手册已移除；AtomCode 保留安装适配与本地会话发现，不再列入验收范围。原 Demo 和 plan 的 2.3.2 安装保持原状。本轮 [跨模型研究](docs/pm-studio-harness-research.md) 发现简化材料不能保证规则应用正确，已补上失败断言定位及样例验收漏项。真实多模型交付仍待验证。

用户已确认 [2.0 完整设计 D2](docs/pm-studio-v2-design.md) 并授权实施及推送 GitHub 供真实体验。开发基线为 `4e87e95cf15355561a84b108ea9ebae860437ee7`，当前按 2.0 体验版本交付，完整验收状态见下文。产品、目录、GitHub 仓库及 remote 已改为 PM Studio／PMStudio。

Rust 本地核心已经提供八个模块（新增 `workbench`，见 [3.0 工作台设计](docs/pm-studio-v3-design.md)）、CLI 与 stdio MCP 共享的 50 个工具、52 项方法和 113 份参考（含设计研究、规范、许可与自研画布）；前置 Skill 另含工作台协议参考。支持持久任务、内部知识检索、内求与外求的来源和综合契约、决定替代、产物验证、增量影响、个人经验及 V1 文本导入；3.0 新增工作台首页、插件宿主与双向宿主适配。用户从现有 Agent 宿主进入，方法按需读取。当前仍处于实施验收阶段，P2 至 P4 的真实模型、完整迁移和质量协议验收存在待完成项。

通用前置 Skill 位于 `.agents/skills/pm-studio/`，通过 `npx skills add Wcof/PMStudio --skill pm-studio` 分发，随包携带安装、宿主和任务协议。宿主按工具能力选择 CLI 或 MCP，模型提供方与宿主分别识别。体验版本 `bb96c1e` 已推送至 GitHub `main`，远端 CI、Skill 安装、远端源码构建及 CLI 接续均已通过。

当前工作区已修复首次接入及重装缺口，覆盖七种宿主配置与双启动入口。WorkBuddy 桌面已在原生 MCP 管理中显示服务与信任按钮；DeepSeek 的默认 profile 已补入 MCP 管理器注册，当前安装包无 Hook 桥接插件，使用显式 CLI 检查。`plan` 已在此前版本重装并通过只读核验；本轮尚未提交或推送，GitHub 安装入口仍为此前版本。宿主真实模型调用、自然语言触发和 Hook 事件继续单独验收。

`plan` 最近安装的 2.3.2 已修复共享规则契约、纯布尔证据放行、缺执行步骤及无引文审阅漏洞；此前 PRD／Demo 在新核心下均未通过，原案例保留。本地 MCP／CLI、Hook 和交付门禁探针已修复旧任务缺文件中断 Hook 起点、Buddy 拒绝输出未触发阻断的问题；当前源码继续增强运行关联。继承研究、离线设计、按需求确定页数及默认桌面 1920×1080。详见 [生成质量修复记录](docs/pm-studio-generation-quality.md) 与 [运行观测说明](docs/pm-studio-runtime-observation.md)。

原型通过 `design_generation` 接收 MCP 明确报告的绘制活动：仅在实际绘制时显示目标高亮与轻粒子，随文件落盘增量刷新，保留镜头与未变化画板的运行状态。宿主模型是否按协议自动续报仍需真实会话验收。

原型统一使用 [PM Studio 内置画布](.agents/skills/pm-studio/references/canvas.md)。从仓库运行 `./target/debug/pm-studio canvas examples/room-booking`，安装后使用项目内程序和实际原型目录。单页、总览、演示与试用使用同一套 HTML、CSS 与脚本。工作台与预览仅监听本机，未引入外部设计插件。M2 接续提供独立原型目录，M7 的 `design_snapshot` 返回画板、流程、原稿指纹与反馈。M4 复核独立目录内支持的资源，旧共享 `artifacts/` 根目录沿用显式文件与同层清单。

[使用与构建](README.md) · [安装和宿主配置](INSTALL.md) · [实施清单与 A01 至 A15 证据](docs/implementation.md) · [架构与方案 HTML](docs/pm-studio-upgrade-plan.html)

## 进行中与阻塞

- 3.0 工作台已完成核心、首页、插件协议、示例、AI 接入与 DSH 适配 bundle；插件市场/远程插件、进程插件强隔离、首页卡片自定义布局和 DSH 桌面真实安装后的槽位渲染/工具调用仍待后续验收。RQG 在本机仍因既有 `mappingproxy` dataclass 启动错误退出 1，无有效审计结论。
- 2.5.0 接入静态 HTML 与本地资源。旧版安装器未完整留存，隔离升级使用实际 2.4.0 程序与模拟版本 1 工作区。候选核验后多文件配置写入中断的恢复仍待验证。任意动态组件反向编辑、外部设计包互导、开发服务器接入和全插件等价性未完成。真实宿主跨模型交付与视觉盲评尚缺。

- 2.3.4 运行关联、2.3.3 视觉证据及此前 Hook／共享规则门禁已完成对应自动化，真实宿主加载新探针与完整续跑仍待验收。内置设计与离线协议保留禁网及分发证据。真实模型从一句话生成到外部研究、原型视觉与业务闭环的完整效果尚未重新验收，H5／小程序／App 目标环境实测也未完成。机器验证不能证明宿主诚实浏览或独立判断审美，旧开放平台任务保持待复核状态。本轮未提交／推送，远端 Skill 安装仍不能获得本地改动。

- 通用入口真实会话仍未全部验收。`plan` 的 Claude Code 等待批准，Codex 原生命令仍未发现项目服务。2026-12-05 WorkBuddy 会话已实际加载 Skill 并执行 60 次 MCP 调用；原生 Hook 因旧任务缺文件而失败。新 Hook 已通过本机发行包解析器验证（blocking=true）和标记为 verification 的手动回放；尚未观察重装后完整宿主续跑，diagnostics 不将安装／回放视为真实使用。ZCode／DeepSeek 界面与其他宿主模型触发、Hook 事件待验收；Carnis 身份待确认。详见 `plan/.pm-studio/ACCEPTANCE.md` 及运行观测说明。
- 跨宿主、跨模型实测受环境阻塞。Codex 探针已启动服务并发现工具，但实际调用返回 `MCP tool call requires approval, but approval policy is never`。Claude Code 返回 `401 Invalid API key`。A08 的两个真实模型独立会话接续尚未通过。探针证据位于 `.tmp/pm-studio-development/`。
- 旧能力完整迁移继续按设计推进。52 项方法及参考已打包，V1 配置发现和字段映射已通过真实材料导入。旧 Python 原型检查、Pencil／Scaffold 全量等价行为和真实模型效果尚未全部完成。179 个场景已用 2.0 方法检索实际调用，尚缺各自端到端交付。旧 `skills/`、`hooks/` 与 `evals/` 保留为迁移基线，当前分发入口为 Rust 程序。
- 质量流程采用 `repository-quality-guard 0.22.6`、normal 模式及固定基线。审计发现已触达的旧视觉检查器存在反射序列化、说明和类型抑制问题，本轮已修复并回归。五份此前的 .tmp 备份含 AGENTS.md，触发 QG187 和 QG179。旧 Python unittest 触发 QG240。保留原备份和测试，不修改质量规则。RQG 当前对 Rust 未生成生产接口语义分析，Rust 需结合 Cargo 和人工证据验收。完整报告为本地 `修改说明.md`。
- Codex 桌面仍登记旧目录，需要从 `/Users/ldh/Downloads/project/PMStudio` 重新打开项目。
- 默认编译器为 rustc 1.96.0。2.3.6 另用临时 RUSTUP_HOME、禁用自更新的 1.89.0 环境做最低版本检查，保留日志，已清理本轮隔离编译副本。此前 rustup 自更新记录见实施清单。

## 最近完成

- 2026-12-17 PM Studio 4.0 标准产品经理工作台与开放插槽内核（WP0→WP7）：插件协议 v2（标准 MCP 懒启动/连接池、Skill 渐进披露、contributes 插槽视图、沙箱 iframe + postMessage 白名单）、统一派单总线 `workbench_requests`、pm-prototypes 三态解耦与通用 slots 宿主、单源双读 PRD 引擎 `doc_read`/`doc_edit`/`doc_compile_contract`、0-Token PRD 与三级置信度调研视图、验收矩阵与复盘回流、`weekly-brief` 与 `mcp-reference` 模板。工具 44→50；6 张真实 Chrome 截图与证据见 `.tmp/standard-workbench-verify/verification.md`。
- 2026-12-17 AI 原生画布 v3：按 docs/pm-studio-ai-native-figma-plan.md 的 WP0→WP6 实施——统一工具栏与嵌入态侧栏默认收起；非阻塞并发锁（saveAsync/Atomics.wait、死 PID 回收）、scope:file 与 canvas.json 条目级合并、同页 selector 重放、人/AI 隔离撤销、group_id 轮次检查点与 interrupted 防覆盖、锁定子树护栏、6 类 Token/editRule/syncComponent；design_measure 空间自检、design_requests 指令队列与 pm-tasks 工作台插件贡献；0-Token 快捷元件/光栅上传/蓝线 reorder/防跳位绝对定位/多选对齐/粘贴/图层拖拽；总览原地直编与进阶属性；声明式 data-pm-goto/toggle/tab/toast 与 ZIP 离线解释器。验收：cargo test --locked 全绿、三套 Node/Chrome 全量、4 张真实 Chrome 截图见 .tmp/ai-native-figma-verify/。


- 2026-12-16 22:22 MCP 绘制实时反馈已接通：新增共享 CLI／MCP 的 `design_generation`（begin／update／end／cancel），仅由宿主明确报告的绘制活动触发目标元素描边、柔光、轻粒子与画板标签；按文件摘要增量刷新并保留镜头、选中画板和未变化 iframe 状态，共享资源变化刷新全部画板。用户操作隐藏当前批次，并行运行独立清除，活动 60 秒无更新过期，支持减少动态效果。普通文件修改只刷新内容。协议、前置 Skill、安装探针及中英文使用说明已同步，工具共 40 个；原有文件变化推断生成态方案已替换。
- 2026-12-16 17:55 画布源码从隐藏的 `.agents/skills/pm-studio/canvas/` 迁到工程源码目录 `src/canvas/`：`build.rs` 从 `src/canvas` 编入 `studio.json`，`src/design.rs` 直接读取内嵌画布资源（仓库内未安装 Skill 也可 `pm-studio canvas`），安装器 `setup.mjs` 改从程序的 `studio-assets` 落盘到用户项目 `.agents/skills/pm-studio/canvas`；`verify-editability.mjs` 同时兼容源码目录和安装目录。分发仍由程序内嵌资源保障。
- 2026-12-16 17:41 画布新增「新增画板」：左侧画板列表旁的按钮可新建顶层空白 HTML 原稿（名称、宽度、高度，默认 1920×1080），创建后直接进入单页编辑并用「矩形」「文字」工具手动画；新画板自动进入 `canvas.json`、总览、演示、试用、导出与 `design_snapshot`。底层为 `project.save` 新增 `addBoard` 动作：校验名称与尺寸，找 `board-N.html` 无障碍文件名，写 HTML 模板和配置，失败回滚。
- 2026-12-16 17:34 画布在「演示」旁新增「试用」视图：直接以整窗 iframe 打开当前画板的原稿 HTML（同一预览源、同一份 HTML/CSS/脚本，不生成截图或转译），可像真实用户一样点击、输入和跳转链接，不按画板顺序翻页；底部提供「重新开始」和「退出试用」。复用画布画板/状态模型与保留的 iframe 实例，单页、演示与试用切换不丢状态。
- 2026-12-16 17:23 按用户要求将可编辑性工具改为提示型：`verify-editability.mjs` 去掉 passed 判定和失败退出码，只输出统计与 findings 提醒；规范文字改为可选提示、非硬性要求，保留 AI 自由发挥。
- 2026-12-16 17:19 新增随包 `verify-editability.mjs` 可编辑性提示工具：真实浏览器逐画板统计 visible/anchored/text/editableText/unbackedText 与 findings（仅提醒）。
- 2026-12-16 17:10 画布可编辑性前移到生成提示：prototype-plan 方法、任务协议与 canvas 手册以非硬性提示形式补充可编辑性要点，不设生成限制。
- 2026-12-16 17:03 脚本生成元素也可删除：原先 Delete 对无 `data-pm-source` 的元素只给“暂不支持删除”，现按稳定路径选择器写入 `data-pm-overrides` 的 `display:none` 覆盖项并持久化（可撤销），新增 `deleteOverride` 源码函数与 JSON 动作。
- 2026-12-16 16:50 画布未保存修改的退出路径：保存失败后可 Ctrl/Command+Z 撤回未保存修改；切换画板/视图时弹「未保存的修改」确认，确认「不保存，撤回并离开」会先撤回草稿再切换，不再卡住。
- 2026-12-16 16:45 修复画布「无法访问文件，请检查路径、权限和并发修改」误导提示：复现为 61907 服务受 workspace-write 沙箱限制，保存 demo 时创建 `.pm-studio/canvas` 抛 EPERM；以完整权限重启 61907 恢复保存，server 错误映射按 EACCES/EPERM、ENOENT、EEXIST 区分显示具体原因。
- 2026-12-16 16:20 单页编辑新增左侧常驻「图层」悬浮窗：显示当前画板元素层级并可按缩进浏览，点击选中元素、悬停预览定位；顶部「图层」按钮与悬浮窗关闭按钮可收起/展开。
- 2026-12-16 16:10 画布属性面板补充：右侧新增不透明度（0–1）与旋转（deg）字段，写入 style 白名单；数字输入允许小数。
- 2026-12-16 16:05 画布拖动对齐参考线：拖动元素时对同级元素的边缘与中线自动吸附，显示粉色对齐线；不改原稿 HTML，只在预览层生效。
- 2026-12-16 16:00 画布新增元素图层面板与元素复制：单页「图层」按钮在右侧按缩进列出当前画板元素（标签、名称），点击图层选中对应元素、悬停预览；选中元素可「复制元素」或 Ctrl/Command+D 生成偏移 16px 的副本并自动选中，新增 `duplicate` JSON 动作与源码函数。
- 2026-12-16 15:05 画布编辑改为 Figma 式直接操作：工具栏新增「矩形」「文字」绘制工具，拖动或单击直接画出元素并进入输入；选框 8 个控制点、Delete 删除；脚本生成的动态元素通过稳定选择器写入 `data-pm-overrides` 样式块，可拖动、缩放和改样式；保留自动保存与 AI 原生 JSON 动作。
- 2026-12-16 14:42 同一项目只保留一个本地工作台服务：启动前复用已运行实例，更新代码或界面后在同一端口原地重启；清理重复的 54747 服务，仅保留项目原有 61907。
- 2026-12-16 14:35 项目页合并为单行顶栏：品牌、工作台/项目入口、返回与项目名、任务/原型/文档主入口及搜索刷新合并到同一行；窄屏自动收起次级入口并保留返回按钮。工作台支持 `PM_STUDIO_PORT` 固定端口，重启保持同一地址。
- 2026-12-16 统一工作台顶栏与精简首页：`工作台 / 项目` 全局 Tab 在首页、项目列表、项目页持续可见，项目页同时保留任务/原型/文档导航；工作台首页收敛为 4 项核心指标、消息与通知、我的待办、Agent 任务、项目、示例自定义区域，全部指标与插件管理折叠展示。Node 工作台 4 项、项目工作台 11 项通过，Chrome 验证 1440/390 宽度与跨页面 Tab 往返。
- 2026-12-16 3.0.0 工作台升级：默认首页改为工作台；实现 `src/workbench.rs` 核心（个人作用域、插件清单/协议、声明式与进程插件、人的待办/Agent 任务分离、通知展示状态、指标与首页聚合）、11 个 `workbench_*` 工具与 `workbench-data` / `workbench-action` CLI；前端新增工作台首页与插件管理，项目列表下沉为「项目」入口；新增示例插件、AI 接入参考与 DSH Host/Client + MCP 适配 bundle。保留原有 28 个工具、项目格式与项目页面。
- 2026-12-15 19:30 文档详情右侧增加悬浮目录，按 Markdown 标题生成链接并高亮当前项。单页元素编辑改为自动保存：文字、拖动、尺寸与样式改动短暂停顿后直接写入原稿，切换元素先自动保存当前修改；所有静态元素（含 SVG/按钮）均可拖动，重载后按元素路径恢复选择。新增、改字、拖动与样式编辑无需保存按钮。

## 最近验证

- 2026-12-16 22:22 绘制反馈：`cargo fmt --check`、`cargo check --locked`、全目标 Clippy（`-D warnings`）、Rust 全量 80 项、Python 35 项、Node／Chrome 31 项通过（画布 16／项目工作台 11／工作台 4）。新增真实 stdio MCP → 浏览器用例覆盖无绘制、连续写入、三种元素定位、用户操作退让、并行结束／取消、共享 CSS、新增画板、单页与演示、减少动态效果、镜头与其他画板草稿保留；另测活动过期、损坏／符号链接状态及无效输入。7 份受影响随包画布资源与源码一致；手册调整后独立复查可移植链接通过。`RQG audit`／`verify` 同基线 `ef4539916f578847200aced4d2ceefb74e4d1e95` 均因既有 `mappingproxy` dataclass 启动错误退出 1，未生成当前 C／E／W 或有效审计结论。截图与日志见 `.tmp/canvas-drawing/`；实际模型宿主自动续报仍待真实会话验收。
- 2026-12-16 18:20 生成态提示后：`tests/canvas.mjs` 15 项通过（新增浏览器用例验证外部写文件后画板出现临时高亮、内容同步、约 2.4 秒自动消失以及用户操作立即清除）；三个画布源码文件 `node --check` 通过。只改画布 JS、手册与进度，未改 Rust；`cargo build --locked` 已重建一次并确认新资源编入 `studio.json`。
- 2026-12-16 17:55 画布源码迁移后：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 79 项、`tests/canvas.mjs` 14 项、`tests/project_studio.mjs`/`tests/workbench.mjs` 15 项通过；仓库内 `./target/debug/pm-studio canvas examples/room-booking --no-open` 由内嵌资源直接启动成功。
- 2026-12-16 17:41 新增画板后：`tests/canvas.mjs` 14 项通过（新增 addBoard 单元用例与 new board dialog 浏览器用例：填名称/1280×720 创建、进入单页 pick、画板列表 5 块、iframe 1280×720、矩形拖画写入 `data-pm-added`）；`cargo test --locked` 79 项与 `cargo fmt --check` 通过。
- 2026-12-16 17:34 试用视图后：`tests/canvas.mjs` 12 项通过（含 installed studio 用例的 #trial 进入、header 隐藏、Trial 工具条可见、在试用 iframe 内点击「新建预约」、重新开始清掉弹窗、退出回到总览）；`cargo test --locked` 79 项与 `cargo fmt --check` 通过。
- 2026-12-16 17:23 提示型调整后：`tests/canvas.mjs` 12 项通过；editability 用例改为检查 findings（静态空、脚本生成非空）与 notes 非门禁。
- 2026-12-16 17:19 可编辑性工具后：`tests/canvas.mjs` 12 项通过。
- 2026-12-16 17:10 可编辑性生成约束后：方法与协议文档已同步（prototype-plan 方法、task workflow、canvas 手册）。
- 2026-12-16 17:03 动态元素删除后：`tests/canvas.mjs` single-page 用例通过（`#dyn` 按 Delete 写入 `display:none!important` 并隐藏，Undo 后恢复可见）；`deleteOverride` 单测通过。
- 2026-12-16 16:50 未保存修改退出后：`tests/canvas.mjs` single-page 浏览器用例通过（`/save` 400 → 切换弹确认 → 继续编辑 → Ctrl+Z 撤回 → 再次失败 → 「不保存，撤回并离开」后回到总览且原稿未变）。
- 2026-12-16 16:45 权限修复后：61907 上改 demo 字号 `/save` 返回 200、文件写入成功，随后恢复 demo 原文件并清理测试生成的 `.pm-studio/canvas`；`node --check` 通过。
- 2026-12-16 16:20 左侧图层面板后：`cargo build --locked`、`cargo test --locked`（79 项）通过；`tests/canvas.mjs` 11 项、`tests/project_studio.mjs` 11 项、`tests/workbench.mjs` 4 项通过（含默认可见的 `#element-dock`、折叠切换、元素行选中）。
- 2026-12-16 16:10 画布属性补充后：single-page 浏览器用例通过（字号/不透明度/旋转自动保存写回且 `font-size:19px`、`opacity:0.5`、`rotate:15deg` 匹配）。
- 2026-12-16 16:05 画布对齐参考线后：single-page 浏览器用例通过（拖动吸附到同级元素中线并显示 `data-pm-guides` 参考线）。
- 2026-12-16 16:00 画布图层面板与复制后：`cargo fmt --check`、`cargo build --locked`、`cargo test --locked`（79 项）通过；`tests/canvas.mjs` 11 项通过（新增元素图层列表选中与复制元素、duplicate 单元用例），`tests/project_studio.mjs` 11 项、`tests/workbench.mjs` 4 项通过。
- 2026-12-16 15:05 画布 Figma 式操作后：`cargo build --locked`、`cargo test --locked`（79 项）通过；`tests/canvas.mjs` 10 项通过（矩形/文字绘制、8 控制点、动态元素 override、删除），`tests/project_studio.mjs` 11 项、`tests/workbench.mjs` 4 项通过。
- 2026-12-16 3.0.0 工作台：`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`（79 项：1 单元／21 安装与 Hook／53 集成／4 工作台）通过；Node 测试 38 项中工作台 4 项、项目工作台 11 项及画布/浏览器回归通过（两项既有自动保存/画布时序用例在并发整组运行时偶发超时，单独复跑通过，按既有测试时序竞争记录）。Chrome 实测工作台默认首页、人的待办新增/完成、消息通知已读/归档、Agent 任务打开、插件安装/禁用/移除、390 与 1440 宽度无横向溢出；DSH Host 工具 schema 用安装版 `assertSupportedJsonSchema` 校验通过，Host 工具/同源路由与 Client 主面板/侧栏槽位用 mock Cordis/ModuleLoader 验证通过。DSH 桌面真实安装与槽位渲染、跨宿主实际工具调用仍待单独验收。
- 2026-12-15 19:30 文档目录与自动保存后：`cargo build --locked` 增量通过，`cargo test --locked` 75 项通过；`node --test tests/canvas.mjs` 9 项通过（自动保存、改字后未等待立即切换元素、拖动按钮、新增元素、插入路径重选），`node --test tests/project_studio.mjs` 11 项通过（含文档目录跳转）。
- 2026-12-15 18:55 文档一级入口与新增元素后：`cargo build --locked` 增量检查通过，`cargo test --locked` 75 项通过；`node --test tests/canvas.mjs` 9 项通过（新增 insertElement 及保存后自动选中、改字用例），`node --test tests/project_studio.mjs` 11 项通过。
- 2026-12-15 16:01 复用仓库 target，fmt、check、Clippy、Rust 75 项、Node 34 项通过。首轮编辑测试读取旧标题，改为等待预览同步，补测延迟拖动回报和尺寸写回。27 份内嵌资源与源码一致。Chrome 在 320、390、820、1440 像素检查项目、任务和原型，plan 展示 8 张画板，demo 展示 1 张。两项目检查范围内 1518 份文件摘要不变。证据见 .tmp/studio-boards/，仓库质量阻塞见上文。
