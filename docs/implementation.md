# PM Studio 2.0 实施清单

用户于 2026-12-03 确认 D2 并授权开发、项目改名和 GitHub 仓库改名。基线固定为 `4e87e95cf15355561a84b108ea9ebae860437ee7`。开发采用 Repository Quality Guard 0.22.6 的 normal 模式，默认 Profile。

## 范围与目录

`src/` 保存八个领域模块（新增 3.0 `workbench`）及 CLI／MCP 接入，`methods/` 保存按需读取的方法和来源登记，`.agents/skills/pm-studio/` 保存独立可安装的前置入口及完整任务协议，`adapters/` 保存宿主配置示例、DSH 工作台适配与协议指针，`tests/` 保存真实入口行为测试，`docs/` 保存协议与使用资料。`.tmp/pm-studio-development/` 保存开发证据，`.tmp/pm-studio-bootstrap/` 保存通用入口的安装与验证证据。

`src/workspace/migration/` 保存 V1 输入格式的解析与发现。`discovery.rs` 只读识别规则文件、setup 凭据和原有产物，返回配置候选、字段和文件摘要。导入写入继续由 `migration.rs` 生成预览，并复用工作区事务提交。验证包含自定义目录、配置冲突、路径越界、模板字段映射、重复摄入和原文更新后保留既有决定。

开发构建遵循最小重建：Rust 检查、测试、Clippy 与安装共用仓库 `target/` 和增量缓存，不新建多个 target 或反复构建复制新包，仅在源码确实变化时增量编译。项目内已安装程序需要更新时，直接替换正在使用的 `.pm-studio/runtime/bin/pm-studio`，不保留多份新构建副本。只有旧构建产物确实无法复用时，才清理归属明确、可重建且已不用的对应产物；可复用缓存、运行中的程序和用户项目保留。

### 项目工作空间

`src/studio.rs` 聚合已有领域记录。`src/studio/` 保存本地服务、浏览器视图、样式和启动器。构建时与随包画布一起嵌入程序，运行时从单进程独占的临时目录加载，退出时回收。浏览器只通过本机服务访问所选项目。最近项目列表独立于业务数据。`tests/project_studio.mjs` 经真实程序和浏览器验收，`.tmp/studio-boards/` 保存本轮只读对照与测试证据。

`studio` 默认打开项目列表。需求与执行仍归原宿主，浏览器没有创建项目或任务的接口。`discovery.mjs` 在独立线程里按真实目录合并候选。遇到独立 Git 仓库或另一个 PM Studio 配置时停止向上匹配。所有入口都检查项目配置、项目级 Skill、安装回执中的目录、CLI 与 MCP 探测结果，以及实际程序的 SHA-256。只验证文件，不调用项目内程序。安装不代表宿主信任或这次会话调用过插件。

下表来自本机索引与 `tests/project_studio.mjs` 隔离样例。宿主版本可能改变存储格式。每种来源最多取 4096 条记录。仅提取工作目录与时间，返回已安装项目的来源汇总。JSON 文件可能包含对话字段，解析后丢弃，无正文索引、持久化或传输。数据库按只读模式查询。单个索引不可用时保留其他结果，整轮检索超时则保留显式目录及最近路径。

| 宿主 | 本地索引 | 目录及时间 |
| --- | --- | --- |
| Codex | `.codex/state_*.sqlite` 的 threads | 未归档的 cwd、updated_at |
| Claude Code | `.claude/projects/*/*.jsonl` | 文件前 64 KiB 内首个非子代理顶层 cwd、文件修改时间 |
| DeepSeek Harness | `.dsh/storages/session_projcache/sessions/*.json` | record.identity.cwd、缓存文件修改时间 |
| ZCode | `.zcode/v2/tasks-index.sqlite` 的 tasks | 本地未删除且未归档的 workspace_path、updated_at |
| WorkBuddy | `.workbuddy/workbuddy.db` 的 sessions | 未删除的 cwd、updated_at |
| AtomCode | `.atomcode/sessions/*/*.meta` | working_dir、updated_at |

`status.mjs` 将等待输入、受阻和运行中的任务优先展示。已结束任务的引用失效、验收缺失或读取警告会触发待复核。取消不计入完成，全部取消和无任务单独显示。最近活动取会话、任务、文档和实际调用时间的最大值。项目摘要与留图共用一次核心读取。首页不执行原型脚本，只有用户主动生成封面才加载可信页面。封面只保留在当前进程中，不写入验收记录。

首页在 `library.mjs` 展示项目卡片，双击进入。项目内只设「任务」和「原型」。任务按工作流顺序展示执行阶段，将交付验收、研究决策、执行记录和文档关联到任务。原型由 `prototype.mjs` 管理每个目录的内嵌画布，按视口加载，离开时释放对应实例。M7 负责总览、编排和单页编辑，父页核对消息来源与窗口，保护未保存的草稿。编辑原稿后返回任务会重读当前验收。移动画板只更新布局。

启动时临时目录内保留本次程序与静态资源，进程退出时回收。单个项目加载失败仍可切换，刷新失败保留上次内容。支持 Service Worker 的浏览器首次成功加载后仅缓存首页和样式。同一地址服务中断时可重新打开静态入口。接口、原型、封面与会话不缓存。

### 2026-12-16 3.0 工作台

`src/workbench.rs` 实现工作台核心：个人作用域（`PM_STUDIO_HOME/workbench/`）、插件清单与能力协议、声明式 JSON 插件与 stdio JSON-RPC 进程插件、人的待办、消息通知展示状态、指标聚合与项目 Agent 任务只读聚合。核心只保存通知已读/归档状态，不复制插件正文；`workbench_todo_update` 只操作人的待办，Agent 任务通过项目任务管理。

`src/api.rs` 新增 11 个 `workbench_*` 工具，原有 28 个工具与项目格式保留；`src/main.rs` 增加 `workbench-data` 与 `workbench-action` 命令，供工作台前端调用且不写项目运行日志。`src/studio/workbench.mjs` 与 `workbenchView` 渲染默认首页：消息通知、我的待办、Agent 任务、统计指标、项目、插件管理；项目列表下沉为「项目」导航，原有项目内任务/原型/文档页面不变。`src/studio/index.html` 离线静态首页标题改为「工作台」。

插件协议参考位于 `.agents/skills/pm-studio/references/workbench.md`，示例位于 `examples/workbench-plugins/`。`adapters/dsh-workbench/` 提供 DSH Host + Client bundle（6 个 `pm_studio_*` 工具与 `/pm-studio-workbench` 同源路由、主面板与侧栏入口），`adapters/dsh-workbench-mcp/` 提供配置型 MCP bundle。DSH Host 工具 schema 通过安装版 `assertSupportedJsonSchema` 校验，路由与工具用 mock Cordis 验证，Client 用 mock ModuleLoader 验证槽位注册；DSH 桌面真实安装与渲染仍需单独验收。

## 施工与验收

### 2026-12-13 目标复核

**本地核心可用于有复核的产品工作。完整产品仍待真实会话验收。** [D2 用户目标](pm-studio-v2-design.md#12-用户目标与可观察结果)覆盖面合理。当前最大的误判风险是把“能读到方法、能接收报告、能启动服务”当作用户已经拿到可用结果。阶段成果按下面的可观察结果分别判定，不折算为项目完成百分比。

| 目标 | 2.5.0 可复核的结果 | 仍需补齐的证据 |
| --- | --- | --- |
| U1 研讨、U3 双向知识 | 八种契约都能推进。缺少研究依据、访问失败冒充已读、离线材料摘要错误均会阻断 | 真实模型能否提出关键追问、辨认来源冲突并把取舍用于产品 |
| U2 直接交付 | CLI 可完成条款交付。[会议室样例](../examples/room-booking/README.md) 的 PRD、HTML 和自研画布四状态已分别复核。另见 [跨模型研究与故障复测](pm-studio-harness-research.md) | 真实模型一句话自动产出、审美与业务完整性分别验收 |
| U4 持续迭代、U5 换模型接续 | 决定替代与依赖失效有回归。修订保留显式上下文，接续复核产物、验收覆盖与证据，返回逐项状态、失效项及共享规则消费者。文件改动保持历史完成状态并报告当前失效 | 两个独立模型接手同一项目，按 D2 的商城故事更新关联文档、原型及说明 |
| U6 个人记忆、U8 转长期 | 个人库来源快照、失败重试、导入去重和转长期前的假设核对通过 | 跨库并发、更多中断位置、迁移规则人工复核 |
| U7 按需能力 | 52 项方法可读。隔离安装后 MCP 协议探测到 39 个工具（含 3.0 工作台工具），CLI 和显式检查可调用 | 真实宿主发现、信任、调用和阻断后续跑，旧场景在模型下的实际交付效果 |

**检索对照。** 以 `evals/pm-*.json` 的原始问题调用 `method_search`，限制 5 项。按 `methods/registry.json` 的历史别名映射预期方法，仅在返回候选后对照标签。旧工作区与本轮使用相同 179 条输入。首位命中从 50 增至 91，前五位命中从 90 增至 126。两条泛化提问各自对应 21 个不同目标，单凭问句无法区分。其余 137 条中首位从 49 增至 90，前五位从 85 增至 123，原先前五位命中的均保留，6 条首位结果退到第 2 至 5 位。此批样本参与了调整，只用作回归。真实会话另用未见过的问题，保存候选、选用理由和最终交付，按事先定义的验收条款独立评阅。

**复现和边界。** 运行 `cargo test --locked` 后执行 `node evals/check-method-search.mjs`。可用 `PM_STUDIO_BIN` 指定对比程序。当前对照只测试方法发现。截图通过锁定的 `png` 0.18.1 逐行解码，复用同一份字节计算摘要。新增依赖用于解码压缩像素与核对结束块，避免自写图片格式解析器。已核对 [0.18.1 发布记录](https://docs.rs/crate/png/0.18.1)、[维护者合并修复](https://github.com/image-rs/image-png/pull/675) 和 [上游变更记录](https://github.com/image-rs/image-png/blob/master/CHANGES.md) 对 [需求 645](https://github.com/image-rs/image-png/issues/645) 的引用。该需求对应改动仍标为未发布，个例不能代表整体响应时效。Rust 1.89.0 隔离全目标 check 通过，完整测试运行于 1.96。

### M7 设计工作台

2.5.0 在原有 M1 至 M6 上增加 M7。`src/design.rs` 负责工作台入口、设计查询和交付资源范围。`src/canvas/` 中的 `manifest.json` 声明分发文件、浏览器公开文件和资源类型，`catalog.mjs` 读取原稿与版本化状态，`project.mjs` 负责编辑事务。M4 继续拥有 `prototype-plan` 与验收结论。共用的 `artifacts/` 根目录按旧协议登记，独立 HTML 原型子目录内保存交付源码和素材，截图、报告和日志放在该目录外。验证涉及独立原型与共享目录、编辑冲突、旧状态兼容、安装失败保留旧程序、CLI 与 MCP 只读结果一致。`.tmp/studio-architecture/` 保存本轮验证与架构复核。

### 内置画布

2.4.0 将 [画布源码](../src/canvas/)（构建时编入程序并随安装落到项目 Skill 目录）与 [手册](../.agents/skills/pm-studio/references/canvas.md) 随 Skill 安装。CLI 在项目根启动 Node.js，独立回环端口分别承载编辑工作台和静态预览。`viewport.mjs` 管理坐标、画板与 SVG，`bridge.js` 管理元素选框与预览，`inspector.mjs` 管理属性预览与自动保存，`source.mjs` 定位可编辑片段，`catalog.mjs` 读取资源与状态，`project.mjs` 管理编辑保存，`export-panel.mjs` 展示文件清单，`export.mjs` 和 `package.mjs` 输出单页及整套原型。仓库维护全部画布运行代码，无上游设计插件或画布引擎依赖。

`src/delivery.rs` 在登记、检查和接续时向 M7 读取原型文件集合。添加、修改或移除资源均使旧验证失效。运行 `node --test tests/canvas.mjs` 验证隔离安装、布局、编辑冲突、重启、业务操作与导出。原型画布统一由内置画布承载。当前边界为静态页面和本地资源，动态组件使用标注反馈。完整研发工程接入、外部设计包互导和跨模型效果仍待验证。

### 运行观测与宿主 Hook

`src/observability.rs` 在 CLI／MCP 边界记录本地调用元数据，Hook 经 `observe-hook` 复用同一有界日志写入者；`diagnostics` 只读汇总，数据不参与业务修订。日志目录 `.pm-studio/runtime/observability/` 与 Hook 会话快照各司其职，不建立第二套业务状态。旧任务读取异常隔离到任务，Buddy 返回宿主可识别的阻断标记。协议与已确认故障见 [运行观测](pm-studio-runtime-observation.md)，本次证据位于 `.tmp/runtime-observation/`。验收涵盖真实 CLI/MCP、失败门禁、丢失历史登记、并发、隐私边界、轮转、路径拒绝及宿主实际解析器；整轮模型续跑另验。

### 内置跨平台设计规范

2.2 将 Web 页面任务模式、H5／微信小程序／iOS／Android 设计约束、视觉复审和第三方改编许可随 `prototype-plan` 打包，目录共 52 方法、111 参考。前置 Skill 另带简版设计基线，安装器同步复制并拒绝旧 2.1 程序。来源与采用决定见 [设计研究](pm-studio-design-research.md)。

内置画布手册、设计研究与资产复用指南统一维护于前置 Skill 的 references，并作为 `prototype-plan` 参考嵌入程序，方法参考当前共 113 份；前置 Skill 另含 3.0 工作台协议参考 `references/workbench.md`。安装探针实际读取 `canvas.md`、`design-reuse.md` 和 `workbench_protocol`。AtomCode 保留 `--hosts atomcode` 安装适配、本地会话发现与显式 CLI 检查，不再列入验收范围。

`design-reuse.md` 同样以 Skill 参考为唯一正文，同时嵌入 `prototype-plan`：连接产品／视觉研究、模型自主选体系、真实资产发现和截图反馈。安装器随包分发该指南，协议探针读取该参考以拒绝缺失内容的旧构建。`delivery/verification` 校验 `visual_reviews` 的页面／状态／目标视口覆盖、设计引用、PNG 附件与尚存阻断问题；机器校验不代替审美判断，真实模型效果单独验收。

`Assessment.research` 增加 `bundled` 模式及 `bundled_sources`，复用现有方法版本、摘要和知识来源格式核对真实内置全文；不新增网络运行依赖。任务输入绑定内置来源，原型必须应用比较来源；篡改正文、伪造摘要、旧版本、缺失比较、混充外部研究和未说明限制均拒绝。保留旧模式兼容读取，实时研究要求和视觉实测不因离线豁免。测试从公开方法／任务接口验证离线设计接续、拒绝路径及来源失效，并验证安装和打包。结果以 ROADMAP 为准，真实模型视觉效果另验。

### 业务契约与观察验收

2.3.1 默认桌面 Web、1920×1080 CSS px；额外尺寸须引用需求来源。业务规则连接来源、决定、角色、条件、后果和正反用例；manifest 3 和执行报告 2 分别绑定产物与验收契约摘要。`delivery/verification` 从独立观察重算断言，`delivery/prototype` 检查交付文件引用；随包 `verify-browser.mjs` 采集 UI、实际下载、请求示例和布局证据，`request-example.py` 只解析字面请求。规则通过共享 `rule_contract` 文件校验完整集合和定义；业务观察拒绝纯布尔结论，PRD 审查核对真实引文，浏览器保留实际步骤和时间推进证据。协议位于前置 Skill 的 `references/verification.md`，分发增至 11 文件。

Rust 验证矛盾、陈旧与缺失证据拒绝；Node 回归使用真实浏览器验证正反产品行为及 CLI 联通，R2 原文件在隔离副本中复测失败且摘要不变。布局不代替视觉判断，关键规则遗漏仍需业务复审；完整验证结果见 ROADMAP。

### 生成质量修复

2.1 修复外部研究可被自由文本跳过、设计参考未进入执行、页面没有完整旅程、报告自报通过及重装继续使用旧程序的问题。详细失败证据、接口所有者、升级边界和效果验证限制见 [生成质量修复记录](pm-studio-generation-quality.md)。代码回归通过公开 CLI/MCP 共用 API；旧案例在隔离副本复核，保留原文件。当前验收结果统一见 ROADMAP。

### 2026-12-15 范围调整

原型统一使用自研内置画布，移除 Penpot 通道、手册、社区研究、方法参考登记与安装探针；52 项方法和 113 份参考随程序分发。AtomCode 保留安装适配、本地会话发现与显式 CLI 检查，不再列入验收范围。历史任务中的远程画布要求按新范围处理，不作为当前验收阻塞。

### 首次接入修复

`.agents/skills/pm-studio/scripts/` 随 Skill 分发可执行安装器和宿主 Hook。安装器负责项目内运行程序、保留已有配置的 MCP／Hook 合并、真实 stdio 探测与安装回执；Hook 复用 CLI 的任务及产物检查，业务判定仍由 Rust 核心提供。`tests/setup.rs` 从真实命令入口验证安装和失败路径。

本轮范围为 Codex、Claude Code、CodeBuddy CLI、WorkBuddy 桌面、ZCode、DeepSeek Harness 与 AtomCode 七种宿主。WorkBuddy 与 CodeBuddy 的配置路径分开：桌面读取用户级 `mcp.json` 和项目 `.workbuddy/`，显式 `--workbuddy-config` 才合并用户级注册。DeepSeek overlay 写入官方 `mcp-manager` 的服务集合，默认不依赖已安装桌面缺少的 Hook 桥接插件。安装文件、程序可调用、宿主已加载分别记录，不将生成配置等同于宿主验收。AtomCode 保留安装适配与本地会话发现，不列入验收范围。

验收包括空目录安装、源码重装、路径空格、保留其他服务器和 Hook、冲突与无效配置拒绝、符号链接拒绝、MCP 握手和方法调用、当前回合的未完成任务与失效证据检查、无关任务不阻塞，以及业务失败和检查异常的重试上限。另覆盖用户注册的 JSON 排版变化、登记位置保留、独立 Skill 副本更新、用户命令冲突和 DeepSeek 可选桥接配置保留。自然语言路由、`/PM Studio` 与各宿主原生命令限制写入随包协议和启动指南。

本次修复基线为 `ef4539916f578847200aced4d2ceefb74e4d1e95`。Rust 1.89 的 43 项测试（30 项原有集成、12 项安装与 Hook 回归、1 项锁生命周期回归）、格式、全目标编译、Clippy 和隔离打包通过；Python 35 项回归、179 个场景结构检查通过。当次 Skill 分发 7 个文件，2.2 另加入简版设计基线。安装与原生调用诊断证据保存在 `.tmp/pm-studio-activation/`，此前首次安装证据保留于 `.tmp/pm-studio-setup/`。

并行回归稳定复现文件锁句柄被子进程继承后，仅关闭父句柄仍暂时占锁。新增 `WorkspaceLock` 在释放时显式解锁，覆盖初始化／打开失败路径；同一 open file description 的克隆句柄测试先失败后通过，未增加重试或弱化互斥检查。源码重装另修复 Cargo 对已存在程序的拒绝，显式源码安装更新项目内程序。

WorkBuddy 5.11.3 已实测在 MCP 管理中显示 `pm-studio-4842f6ea` 和首次连接的“信任”按钮，未代替用户点击。桌面存在列表缓存，配置编辑器保存后已刷新。Claude Code 原生命令显示等待批准；Codex 原生命令尚未发现未信任项目的服务。DeepSeek Harness 0.2.2-rc.5 默认 profile 已保留原配置并加入 MCP 管理器注册，但缺少官方 Hook 桥接插件，使用显式 CLI 完成检查。用户要求先完成自动化，ZCode、DeepSeek 界面及全部真实模型触发与 Hook 事件仍未验收；Carnis 产品身份待确认。源码修复尚未提交或推送，远端 Skill 不包含本轮新增脚本。

| 阶段 | 目标与改动范围 | 验证与交付 | 状态 |
| --- | --- | --- | --- |
| 命名 | 产品文案、仓库目录、GitHub 名称、remote 和分发标识统一 | 已回读 GitHub 与 remote，当前文档采用 PM Studio，历史格式保留归属 | 源码与仓库完成，桌面项目路径需重新打开 |
| P0 | 领域契约、版本化格式、SDK 与依赖、方法迁移登记 | 已固定 schema 与 rmcp 发布包，真实 stdio 握手、目录、写入和错误通过 | 核心完成，宿主完整任务待验收 |
| P1 | 项目读写、可恢复提交、来源与决定、检索和任务接续 | 锁、越界、重复操作、恢复冲突、传递来源失效、个人经验重试通过 | 本地行为通过 |
| P2 | 方法发现、宿主推进、内求／外求、交付与完成检查 | 八种契约、CLI／MCP、单页商城与真实浏览器通过 | 本地通过，真实模型效果未完成 |
| P3 | 增量影响、决定替代、规格往返、全部方法与 V1 导入 | 52 方法、113 参考（含内置设计、许可与内置画布手册）、决定替代、规格对齐、V1 配置发现和字段映射、去重和 Demo 转长期 | 部分完成，旧原型全量等价迁移与效果评估待完成 |
| P4 | 干净安装、目标宿主、完整故事、文档和质量验收 | 构建与隔离打包持续核验，RQG 同基线审计 | 进行中，跨模型和质量协议仍有阻塞 |

## 失败路径与完成条件

公开输入拒绝未知关键字段、非法枚举、路径越界、无效状态迁移和过期修订。未执行的浏览器或模型检查保持未验证。文件提交的恢复记录必须能用于重试，外部修改返回具体冲突。每项行为以独立输入和预期结果验证，测试经公开 CLI／MCP 或领域入口执行。

产品代码与模型效果分别验收，最终报告列出已通过、未通过及无法运行的范围。全量完成需核对 D2 原始 A01 至 A14、2.5.0 增补的 A15 和首条完整验收故事。

## 名称迁移记录

- GitHub 已从 `Wcof/PMSkill` 改为 `Wcof/PMStudio`，回读确认，remote 已更新。
- 本地目录已从 `PMSkill` 改为 `PMStudio`。当前桌面项目登记仍指向旧目录，工具只能关联已登记的 linked worktree，需使用新目录继续工作。
- V1 的 `.pmskill-setup.stamp`、`## PMSkill` 配置块和历史记录作为导入格式保留来源身份。2.0 新格式采用 `pm/` 与 `.pm-studio/`。

## 验收映射

| 验收 | 已有证据 | 尚待完成 |
| --- | --- | --- |
| A01 | CLI 与真实 MCP 初始化、任务写入、路径和修订测试；隔离目录从 GitHub 源码安装程序，带空格路径及文件输入通过；GitHub Linux CI 的构建、测试和打包通过 | 其他平台尚未执行真实安装 |
| A02 | 八种契约逐阶段完成的公开 API 测试 | 各组合的真实模型输出效果评估 |
| A03 | 领域展开方法包含角色、实体、流程、规则、异常和取舍 | 独立真实模型任务的业务覆盖与追问评阅 |
| A04 | 来源类型、日期、访问失败及综合冲突结构已实现 | 真实外部搜索与冲突处理的宿主端故事 |
| A05 | 单页商城的购物车、库存、下单、焦点、响应式与对比度实测 | 页面由当前开发 Agent 编写，外部宿主自动生成效果尚未验证 |
| A06 | 7 天改 15 天的决定替代、影响定位、重新生成与完成 | 已覆盖本地完整增量故事 |
| A07 | 缺代码和测试时拒绝已实现，失败测试报告拒绝，代码摘要可追溯 | 更大代码库的语义对齐效果评阅 |
| A08 | 持久任务读取、输入变更失效、重新核对上下文已通过 | 至少两个真实可用模型的独立会话接续被宿主环境阻塞 |
| A09 | 来源、查询、格式错误定位、个人库检索、跨库失败重试、目标已提交而源回执未保存的恢复、跨项目经验 ID 冲突保护通过 | 跨库并发与所有中断位置的完整故障覆盖 |
| A10 | 文件锁、重复操作、恢复、外部冲突、任务修订、越界恢复通过 | 宿主多任务真实并行及合并故事 |
| A11 | V1 配置块及 setup 凭据发现、自定义路径、配置冲突、全文及二三级字段和决定／假设表格映射、重复导入、原文更新与旧决定保护通过。真实看板 6 份来源映射 39 项字段，5 份原材料保持原摘要 | 二进制历史原型保留定位与摘要，由宿主按本次契约重新登记；旧字段的业务采纳仍需核对 |
| A12 | 方法按需读取、版本拒绝、缺能力与 SetupPlan 校验；Skills CLI 的 universal、codex、claude-code、codebuddy 目标各安装一个完整入口 | 宿主内自动发现、模型调用及 WorkBuddy／DeepSeek 实际会话仍需验证 |
| A13 | 52 项映射；2.2 增加设计规范与许可至 111 参考，读取及分发回归见 ROADMAP；旧 179 场景结构通过 | 已运行 179 条方法检索对照，实际任务调用和真实方法效果评估仍待完成 |
| A14 | 失败、缺证据、过期输入、修改证据、非法字段与路径均有拒绝测试。多文件产物绑定源码和资源摘要，按页面检查实际 HTML，脚本和隐藏节点不能代替可见业务内容 | Pencil／Scaffold 所有 V1 失败类型的等价迁移。运行后 DOM／HTML 导出适配已提供，专有设计报告的全量对应尚待验证 |
| A15 | 设计快照在 CLI 和 MCP 一致。实测重启保留布局与反馈、嵌套资源增删改触发复核、缓存不挤占项目容量。隔离升级保留 23 条模拟反馈，候选探测失败保留程序、配置和回执 | 完整旧安装器与真实宿主升级、切换程序后多文件配置写入中断的恢复、跨模型使用反馈改进成品的效果 |

## 证据与覆盖边界

Rust 集成测试位于 `tests/studio.rs`，Python 回归继续执行既有 35 项用例。端到端商城的任务、来源、决定、页面、报告和截图位于 `.tmp/pm-studio-development/shop-demo/`，汇总为 `demo-evaluation.json`。程序由 `src/` 和 `methods/` 构建，通用前置入口位于 `.agents/skills/pm-studio/`，宿主配置示例位于 `adapters/`。

通用入口通过 Skills CLI 的四种项目级目标安装验证，使用 Node 24 与 Skills CLI 1.10.0。每个目标仅安装 `pm-studio`，4 个 Markdown 文件的摘要与源码一致，全部相对链接可独立解析。`workflow-smoke.json` 记录项目内程序经 24 次独立 CLI 调用完成知识保存、研讨结束及后续任务关联。该证据覆盖安装与协议行为，模型自主选择和宿主会话效果另行验收。证据统一位于 `.tmp/pm-studio-bootstrap/`。

Cargo 包含规则按仓库根目录锚定，分发回归拒绝混入其他本地配置与临时文件。前置 Skill 及其参考同时进入 Cargo 源码包。当前 2.0 体验版本已按用户授权推送至 GitHub，远端 Skill 安装、源码构建、CLI 接续及 Linux CI 通过，具体提交与证据统一记录于 ROADMAP。

Codex 探针能够启动服务并发现工具，调用被宿主的 `approval policy is never` 拒绝。Claude Code 探针返回 `401 Invalid API key`。探针保存在 `.tmp/pm-studio-development/`，未将这些结果记为跨模型成功。

RQG 使用固定基线、normal 模式与 generic profile。当前发行版对本项目 Rust 接口没有生成生产符号审计，Rust 的行为证据来自 Cargo 与人工调用链检查。QG240 将既有 `unittest` 文件标为测试协议阻断。当前完整结果以根目录 `修改说明.md` 与 ROADMAP 的最近验证记录为准。

最低版本核验将 Rust 1.89 工具链安装在本任务临时目录。安装器的默认自更新额外把本机 rustup 从 1.29.0 更新为 1.29.3，当前默认编译器读数为 rustc 1.96.0。后续命令显式选择项目内 1.89 工具链。


### 2026-12-17 PM Studio 4.0 标准工作台（WP0→WP7）

按 `docs/pm-studio-standard-workbench-plan.md` 完成：`src/workbench/mcp_client.rs`（零新 crate 的标准 MCP stdio/HTTP 客户端与 8 进程连接池）、`src/workbench/requests.rs`（PID 锁、统一派单、canvas 桥接）、`src/doc.rs`（单源双读 PRD 解析/投影/原子编辑/锁护栏/rebase/隔离撤销/检查点）；`src/studio/plugin_host.mjs`、`slots.mjs`、`prd_view.mjs`、`discovery_view.mjs`、`verify_view.mjs` 平铺并注册进 `server.mjs` `assets` 与 `studio.json`。新增 6 个共享 CLI/MCP 工具（`workbench_plugin_tools`、`workbench_plugin_skill_read`、`workbench_requests`、`doc_read`、`doc_edit`、`doc_compile_contract`）后工具总数为 **50**；5 个既有内置插件 ID 与 protocol 1 清单保持兼容，新增 `pm-discovery`、`pm-verify`。`examples/workbench-plugins/` 新增 `weekly-brief` 与 `mcp-reference` 模板。验收证据在 `.tmp/standard-workbench-verify/verification.md`。
