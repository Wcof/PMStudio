# PM Studio

本仓库维护本地产品工作空间 PM Studio。用户已确认 [2.0 完整设计 D2](docs/pm-studio-v2-design.md)，开发按该设计推进。接手先读 [ROADMAP.md](ROADMAP.md) 获取实际进度，再读 [README.md](README.md) 获取当前可运行入口。

## 2.0 工程约定

- 产品名为 PM Studio，仓库名为 PMStudio，Rust 包和程序名为 `pm-studio`。历史格式中的 PMSkill 标识由导入器识别。
- Rust 核心按 workspace、workflow、knowledge、delivery、memory、capabilities、design 七个模块组织。CLI 与 MCP 共用领域实现，宿主负责模型推理和外部工具调用。
- 3.0 新增 `workbench` 核心：默认首页为工作台，主体只保留首页、核心与插件协议；消息、待办、任务、文档、原型通过插件接入，人的待办与 Agent 任务分开。工作台也通过 `adapters/dsh-workbench/` 与 `adapters/dsh-workbench-mcp/` 作为插件融入 DeepSeek Harness。工作台协议参考位于 `.agents/skills/pm-studio/references/workbench.md`，示例位于 `examples/workbench-plugins/`。
- 默认首页为工作台（消息通知、人的待办、Agent 任务、统计指标、项目概览与插件管理）；顶部「项目」入口用项目卡片展示全部已安装项目，双击进入。项目内提供任务、原型、文档三个主入口。任务聚合执行阶段、交付验收、研究与决策、运行记录；文档展示 PRD 等文档；原型直接展示 M7 全部画板，双击进入单页编辑，可回到总览。需求、迭代与执行留在原宿主。只从宿主会话元数据、最近路径和用户指定目录发现候选，按真实目录合并。所有入口都须核对项目级 PM Studio 安装回执、Skill、程序与项目配置。仅汇总来源和时间，不收集对话正文。最近项目只记路径。浏览不回放未完成事务，不执行项目内安装的脚本。最近活动、任务状态、当前验收和运行观测分别展示。应用与画布随程序打包，仅监听本机。
- 通用前置入口位于 `.agents/skills/pm-studio/`，按 Agent Skills 格式分发。安装、宿主选择和任务协议随入口一起携带，任务协议只在该目录的 `references/workflow.md` 维护。宿主按实际能力选择 MCP 或 CLI，模型提供方与宿主分开识别。
- M7 设计工作台（design）拥有画板、静态资源范围、布局、标注和编辑历史。M4 拥有原型内容计划、交付登记和验收，读取 M7 的资源集合。M2 接续时返回设计查询入口。设计状态独立于交付证据，查看反馈和移动画板不改变业务通过状态。分发文件与静态类型以随包画布清单为准。
- M1 在业务目录的 `artifacts/` 下跳过 `.cache/` 和 `node_modules/` 两类目录，不将其纳入修订、容量统计或业务写入。其他隐藏文件仍受修订保护。交付所需资源放在普通目录。
- 原型统一使用 PM Studio 自研的内置画布。工作台、预览和编辑事务在 `src/canvas/` 独立实现（构建时编入程序并随安装落到项目 Skill 目录），不加载第三方设计台、插件或远程画布。单页、总览与交互预览共用原型源码，服务仅监听回环地址，限定项目内独立原型目录。随包手册见 `references/canvas.md`，业务和视觉验收仍须独立执行。
- 画布采用双交互层：HTML／CSS 原稿为唯一内容源，AI 通过有界元素树、显式定位和带修订的 JSON 事务读写；人的页面／图层、选择、拖动、属性和撤销操作投影到同一事务。界面参考 Figma 的工作区组织与操作习惯，保留 PM Studio 身份；不得另建与源码长期双写的设计文档。实施与验收见 [画布双交互设计](docs/pm-studio-canvas-interaction.md)。
- Skill 文件分发与运行环境接入是两个步骤。随包 `scripts/setup.mjs` 负责项目内程序、MCP、原生 Hook 配置及直接调用验证；`scripts/hook.mjs` 复用 CLI 检查本轮任务和证据。宿主配置以 `references/hosts.md` 为入口，安装回执必须区分配置生成、协议探测和宿主会话验收，不代替宿主信任。
- 运行观测由 Rust 的 `observability` 边界统一保存至项目内有容量上限的日志，MCP／CLI／Hook 复用同一写入口。仅保存调用身份、版本、耗时、错误码和门禁摘要；不保存提示词、参数正文、密钥或远传。安装探测与真实使用分开，宿主身份为声明值，Hook 请求阻断不等于宿主已续跑；观测失败不能改变已完成的业务写入结果。
- 每次执行以任务及显式 `run_id` 关联，不以项目全局活动任务推断归属；诊断复用现有任务结果和日志，区分 Studio 实际观测、模型声明与未知。外部 MCP 不在 Studio 的直接观测范围，日志保留窗口与缺失关联不能被解释为未执行。记录协议由随包任务协议维护，不增加固定工具顺序或设计约束。
- 知识和决定保存为可读 Markdown，任务、配置和产物记录使用有版本的 JSON。索引可重建，检查绑定内容摘要，完成状态必须有实际证据。
- 研究与验收协议由通用入口的 `references/workflow.md` 维护。新产品研究不能因 `model_first` 省略；产物完成由预先登记用例、实际结果和证据摘要共同判断，旧验证协议保留可读并要求重新验证。设计与旅程要求见 `methods/prototype-plan/`，根因与兼容边界见 [生成质量修复记录](docs/pm-studio-generation-quality.md)。
- 原型规模遵循任务协议的“按需求推导页面规模”：由需求与流程决定，随实际需要增加，不把旧产物页数或模型估计固化为约束；分批实施仍须覆盖完整交付范围。画布型原型默认同时交付单页设计与整体总览，完整规则在任务协议的“画布交付：单页设计与整体总览”维护。
- 文档与对应原型共享 `rule_contract` 规则文件，登记核对完整定义，文件摘要使变更后的证据失效。业务检查不能只提交布尔结论；原型保留实际步骤，文档保留绑定当前文件的引文及解释。门禁不替代自然语言语义与需求完整性的审阅。
- 未指定终端的原型默认桌面 Web、1920×1080 CSS px；仅在明确要求移动端或其他尺寸时登记额外视口与来源。业务契约、原始观察和断言共同决定验收，随包浏览器检查器负责可确定的路由、布局与交互采集；语义和审美审查不能冒充机器证明。
- 设计以随包规范为基础、联网研究为增强。Web／H5／小程序／App 规则和视觉复审由 M4 的 `prototype-plan` 按需分发，第三方改编保留固定来源与许可。网络不可用时按任务协议引用版本、摘要和全文匹配的内置材料，不冒充当前竞品核验；明确要求的实时研究仍保留未完成。采用边界见 [跨平台设计研究](docs/pm-studio-design-research.md)。
- 新设计和视觉重做通过随包 `design-reuse.md` 连接实际产品研究、主设计体系选用、真实组件／Token 复用及截图修正，模型按任务自主选择。研究与综合先于批量制作；画布和代码分别审阅，视觉证据合同见随包 `verification.md`，结构检查不证明画面质量。
- 本轮质量流程使用 [.agents/skills/repository-quality-guard/SKILL.md](.agents/skills/repository-quality-guard/SKILL.md)。新增接口前运行目录生成与能力检索，完成行为测试后执行相同基线的 audit 和 verify。Rust 额外使用 Cargo 的编译、测试、格式和 Clippy 检查，RQG 覆盖范围按实际报告声明。
- 开发不要频繁构建 Rust 包。复用仓库同一份 Cargo target 和增量缓存，仅在源码确实变化时增量构建，不新建多个 target 或无限复制新程序包；检查、测试、Clippy 与安装共用同一 target。工作台前端先直接验证源码，随包资源变更集中构建一次。项目内已安装程序需要更新时，直接替换正在使用的 `.pm-studio/runtime/bin/pm-studio`，不再额外构建或保留多份新包。只有旧构建产物确实无法复用时，先清理归属明确、可重建且已不用的对应产物，再重新生成。保留可复用缓存、运行中的程序和用户项目。
- 同一项目只保留一个本地工作台服务。启动前先检查该项目已运行的 `pm-studio studio` 实例与监听端口，已有服务直接复用该地址；更新代码或界面后在同一端口原地重启（可用 `PM_STUDIO_PORT` 固定端口），不另开新端口或重复启动。只关闭确认属于本项目的冗余实例，不停止其他项目服务、MCP 或宿主进程。
- 新目录的职责见 [实施清单](docs/implementation.md)。各阶段完成后同步进度与当前使用说明，任何未完成能力保留明确状态。

## V1 迁移基线

以下规则用于尚在迁移中的 V1 方法和检查。迁移一项能力时同步调用方、测试和文档，正式路径通过验收后退役该项旧入口。历史基线的业务过程位于各 Skill 的 `SKILL.md`，回归命令见 [CI 工作流](.github/workflows/ci.yml)。

Skills are organized into bucket folders under `skills/`:

- `setup/` — 初始化配置（含知识库路径）
- `discovery/` — 需求发现（collect + refine → PMContext，支持逐维追问和自主推断）
- `delivery/` — 交付（PRD 生成 + Pre-Mortem 风险分析）
- `visualization/` — 可视化（草图生成）
- `utility/` — 通用支撑（汇总、合规、局部冲突修复）

Every skill must have a reference in the top-level `README.md`. Each bucket folder has a `README.md` that lists every skill with a one-line description, grouped into **User-invoked** and **Model-invoked**.

Every `SKILL.md` is either user-invoked (`disable-model-invocation: true`, reachable only by the human) or model-invoked (model- or user-reachable). A user-invoked skill may invoke model-invoked skills, but never another user-invoked one.

**Key change**: /pm-need supports dual refine modes. Default mode (追问模式): Agent asks PM one dimension at a time, each question with a 3-part recommended answer. `--auto` mode (自主推断模式): Agent auto-infers all 8 dimensions, zero PM involvement, advances straight to PRD + prototype + summary docs. PM's intervention points: per-dimension answers in default mode, audit gate in `--auto` mode.

## Domain docs

Single-context: `CONTEXT.md` + `docs/adr/` at repo root.


**Incremental change**: When PMContext already exists, /pm-need must use Argument-first incremental routing and default Downstream Fan-out to refresh PRD, stories, sketch prototype, and summary docs. Use `--context-only` only when the user wants to skip downstream views.

**Sketch anti-shell rule**: /pm-sketch --prototype must first create `sketch/prototype-content-plan.json`; all route pages must render business content with `data-trace-page` and `data-trace-ref`, not just navigation shells.

## Prototype Design Profile

`/pm-sketch --prototype` must read `skills/visualization/pm-sketch/references/design-style.md` and write `docs/pm-context/sketch/prototype-design-profile.json` before Pencil MCP / Simple / Scaffold implementation. Pencil MCP briefs and manifests must carry this profile; local prototypes must map it to CSS tokens, layout patterns, and UE checks.

## Runtime Completion Gate

`/pm-sketch --prototype` and `/pm-need --auto` must run `python3 hooks/post_generation.py` with their skill name and configured artifact root before claiming completion. A non-zero exit is fail-closed: report findings, keep the run incomplete, fix, and rerun the Hook.
