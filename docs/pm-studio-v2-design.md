# PM Studio 2.0 完整设计

设计修订 D2 · 2026-12-03 · 用户已确认，实施验收中。

本文件是 2.0 设计的维护来源，HTML 页面由本文件生成，覆盖参考采用、模块边界、接口、能力组合、迁移与验收。第 1.4 节记录实施时固定的接口和文件约定，实际进度与环境阻塞以 [ROADMAP](../ROADMAP.md) 为准。

## 1. 本次确认的整体范围

PM Studio 帮助个人围绕一个产品持续思考、形成交付并迭代。默认使用当前 Agent 作为交互入口，Rust 核心维护项目状态、知识文件、方法目录和验证记录。用户通过自然语言选择目标，方法按需装载。

### 1.1 已确认的设计选择

| 决策 | 2.0 推荐设计 | 具体影响 |
| --- | --- | --- |
| D1 产品形态 | 本地 PM Studio 核心、MCP／CLI 接入、方法库、个人与项目知识 | 从现有 Agent 接续任务，也可直接打开本地原型画布 |
| D2 实现语言 | Rust 实现核心，Markdown 保存方法与知识，浏览器验证复用宿主或 TypeScript 工具 | Python 检查逐项迁移，迁移完成后切换对应正式调用 |
| D3 知识路径 | 先检索内部知识，默认模型主导、外部补证，允许按问题切换主次 | 研讨先给成熟业务结构、推荐与理由，再讨论差异 |
| D4 使用方式 | 研讨／直接交付、Demo／持续项目、模型主导／搜索主导三个维度独立组合 | 任务显式保存范围和结束条件，允许途中调整 |
| D5 模块划分 | D2 的六个模块，2.5.0 新增 M7 设计工作台 | 单个 Rust 包，内部接口协作，编辑工作台按需启动 |
| D6 内容持久化 | Markdown + YAML 元数据保存知识，JSON 保存配置、任务和产物登记 | 人和不同模型均可读取，检索索引可重建 |
| D7 参考方式 | V1 升级与重构、外部方法改编、行为复刻、官方 SDK 集成，再组合为模块 | 每项采用都记录原始来源、变化、去向与验收 |
| D8 迁移与发布 | 新目录预览导入、按能力切换、完整回归、先本机实测 | 本机 macOS 为首个验收平台，其他平台按实际测试结果声明支持 |

用户已确认上述设计并授权实施和产品改名。后续涉及产品方向、数据保存方式或授权范围的新变化，按具体影响处理。

### 1.2 用户目标与可观察结果

| 目标 | 用户可以怎么说 | 产品应做到 |
| --- | --- | --- |
| U1 深度研讨 | “我想做商城，先帮我想明白。” | 先展开角色、商品、交易、履约、售后及边界，结合项目资料给出推荐 |
| U2 直接交付 | “直接给我一页商品 Demo。” | 自动完成必要知识处理，按指定范围生成和验证，记录演示假设 |
| U3 双向知识 | “这次先看市场反馈。” | Agent 自主拆解检索问题、收集证据、利用模型知识解释和补全 |
| U4 持续迭代 | “在之前方案上，把退货期限改为 15 天。” | 找到旧决定、记录替代理由、定位并更新受影响内容 |
| U5 换模型接续 | “换个模型继续上次的项目。” | 找回当前决定、原始依据、产物修订、未完成项与下一步 |
| U6 个人掌握记忆 | “这条经验也加入我的个人知识库。” | 按用户指定范围整理、保留项目来源，并支持普通文本编辑 |
| U7 按需能力 | “这次需要交互原型和浏览器验收。” | 发现适用方法、匹配已有工具，缺失时给出具体接入方案 |
| U8 范围转换 | “把这个 Demo 继续做成长期项目。” | 核对样例数据、演示假设与正式规则，建立持续维护关系 |

### 1.3 2.0 的交付组成

交付包括本地程序、宿主接入文件、内部方法库、知识与任务格式、旧数据导入器、验收用例和使用文档。可交付的产品材料包括研讨记录、PRD、故事、分析报告、原型与实现对齐报告，按当前任务选择。

持续项目涉及现有代码时，PM Studio 负责需求、影响分析、实现计划、对齐检查和知识回写。代码编辑与测试由宿主的工程能力执行，并记录实现证据。用户要求生产发布、修改外部系统或安装系统级能力时，遵循该动作的授权范围。

### 1.4 实施时固定的约定

| 项目 | 当前约定与理由 |
| --- | --- |
| 配置发现 | `.pm-studio/project.json` 固定发现位置，`data_root` 指向项目内业务目录，避免自定义数据路径后无法找到配置 |
| 接入与返回 | CLI 使用 `call TOOL --input JSON`，MCP 与 CLI 共用类型化请求。写接口返回稳定回执，随后读取最新任务或产物 |
| 专用操作 | 导入、Demo 转长期、个人经验、规格对齐采用独立工具，复用领域验证与同一事务提交。取消通过 `task_status` 处理 |
| 范围隔离 | 独立 Demo 使用单独工作区，任务 scope 必须与工作区一致。转长期通过 `project_promote` 核对用户依据与演示假设 |
| 交付依据 | 登记产物时必须提供生成当时的 `input_digests`，包含来源与依赖闭包。过期输入拒绝登记，检查报告绑定产物和证据文件摘要。多文件产物通过 `supporting_files` 绑定依赖，`prototype_pages` 逐页对应运行后 DOM 或 HTML，全部文件共同形成摘要 |
| 能力接入 | `capability_match` 接收实际能力和已核验的 SetupPlan，返回发现、待执行计划或可用状态。安装命令与权限由宿主执行和核对 |
| 解析与依赖 | Rust 采用单 package，锁定 `rmcp 3.12.1` 和 `scraper 0.29.0`。HTML 检查使用实际解析树，方法和参考编译进二进制 |
| 检索与边界 | 首版使用确定性的词项召回，个人笔记只读检索。每文件 4 MiB，变更集 8 MiB，项目数据和个人笔记集合各 64 MiB，最多 20000 个文件 |
| 迁移保留 | `import_discover` 发现 V1 规则块、setup 凭据、文件与配置冲突。V1 文件按预览批次摄入，保留全文，按二三级章节及决定、假设表格提取。重复导入保留已核对记录，原文变动产生新来源。方法已有 52 项映射，旧运行时与评估在对应行为验收前保留迁移基线 |

宿主报告由核心校验文件、摘要和结构。报告是否真实执行、业务结论是否正确，需要宿主执行证据与人工评阅共同确认。跨模型实测、Pencil／Scaffold 全量等价迁移及方法效果评估继续按原验收范围推进。

## 2. 参考项目与采用计划

### 2.1 采用方式的定义

| 方式 | 本稿中的含义 | 实施时留下的证据 |
| --- | --- | --- |
| 升级 | 继承 V1 的有效业务能力，扩充范围或改变用户体验 | V1 路径、新行为、兼容处理、回归结果 |
| 重构 | 改变职责归属、文件组织或实现语言，保留仍适用的语义 | 新旧调用映射、差异解释、等价或修订后的验收 |
| 复刻 | 基于已阅读的公开实现或文档，重新实现明确的可观察行为 | 参考文件、目标行为、独立实现和本地验收 |
| 组合 | 通过统一数据与接口，将已有能力和参考能力连接为一条工作流 | 输入输出契约、调用顺序、组合场景 |
| 直接复用 | 作为依赖使用库，或保留可复用材料的实现 | 固定版本、许可与署名、引入范围、依赖验证 |
| 改编 | 在许可允许时复用方法文本或结构，并调整到本项目的输入输出 | 原始材料、修改范围、许可与署名、新行为验证 |
| 新建 | 满足本项目新增目标所需的设计与实现 | 对应用户目标、设计理由和验收用例 |

每项计划同时记录“采用方式”和“实际材料”。表中的“行为复刻”属于复刻，“SDK 复用”属于直接复用。复刻可以针对公开产品行为，方法改编可能涉及文本复用，SDK 则通过依赖集成。具体来源与引入范围在提交记录中保留。

### 2.2 参考项目总表

| 来源 ID | 项目与证据 | 具体借鉴能力 | 采用方式与落点 |
| --- | --- | --- | --- |
| S0 | 当前 PMSkill V1，基线 `4e87e95` | PMContext、增量路由、双形态 PRD、设计来源、原型内容与追溯、检查 Hook、交接、52 项方法 | 升级 + 重构，覆盖 M1 至 M6 |
| S1 | PM Brain，`6dcc1a7` | 任务前检索、原始资料与整理知识关联、决定状态、替代理由、来源标签、可观察的重审条件 | 复刻记录行为 + 改编适用结构，进入 M1 导入、M3 综合、M5 记忆 |
| S2 | phuryn PM Skills，`9af7bfd` | 独立方法的触发条件、工作流组合、按已有／新产品选择方法、风险假设分析 | 改编方法 + 组合，进入 M2、M3、M6 |
| S3 | Anthropic Product Management，`7c79abd` | 按能力类别映射连接器、多来源研究综合、按交付目标组织规格 | 复刻类别映射 + 改编方法，进入 M3、M4、M6 |
| S4 | Dean Peters Product Manager Skills，`476ae12` | 方法元数据、复用已给上下文、研讨节奏、直接输出路径、不同交互方式切换 | 行为参考与独立实现，进入 M2、M3、M6 |
| S5 | EthanSMC PM Skills，`2dc4cc4` | 冲突分类与编号、合并后的细节核对、来源／替代／矛盾关系、知识健康检查 | 复刻行为 + 重构数据处理，进入 M3、M4、M5 |
| S6 | 官方 Rust MCP SDK，`181cb98` | stdio 服务、结构化工具输入、资源读取、方法目录与快照、路径边界 | SDK 依赖集成 + 接入适配，进入 M6 和 MCP 接入层 |
| S7 | ChatPRD 官方 MCP 文档 | 按代码理解规格、按规格规划实现、检查实现偏差、按实际结果更新规格 | 依据公开文档复刻工作流，组合 V1 pm-align，进入 M4 |
| S8 | Karpathy LLM Wiki，Gist 修订 `ac46de1` | 原始材料、整理知识、摄入／查询／维护循环、索引与活动记录 | 模式复刻 + PM 领域重构，进入 M5，并与 M3 组合 |
| S9 | Obsidian 官方数据存储文档，`dfcde45` | 本地 Markdown 文件、普通编辑器可修改、元数据索引可重建 | 文件兼容 + 组合，进入 M1 与 M5 |

S1 至 S6 已完成浅克隆。S7 至 S9 已读取官方文档或作者原文。固定提交、具体文件和许可声明见第 13 节。当前研究提供设计依据，SDK 编译、真实宿主调用和竞品端到端运行仍需分别验证。

### 2.3 各项目如何实际进入产品

| 项目 | 具体采用单元 | 本项目的加工 | 验收方法 |
| --- | --- | --- | --- |
| PM Brain | 决定中的状态、理由、来源与重审条件，先检索再询问的循环 | 增加稳定 ID、修订、明确的项目／个人范围。决定采纳以用户表述或已有授权为依据 | 新模型能找到旧决定及理由，反向决定保留替代关系 |
| PM Skills | 方法描述、输入条件、输出形式、工作流调用 | 从斜杠主链路转换为任务驱动的方法选择，研讨路径适配成熟知识展开 | 自然语言任务能加载适用方法，输入已覆盖的问题可跳过 |
| Anthropic | knowledge base、design、analytics 等能力类别，研究综合步骤 | 定义本项目的能力目录和标准结果结构，由宿主报告可用工具 | 同一方法能接收不同来源工具的结果，缺失能力状态可见 |
| Dean Peters | 基于已有材料推进、推荐选项、直接输出、途中切换互动 | 在本项目独立编写交互协议，保留“展示已有知识再讨论”的顺序 | 研讨能转直接交付，用户纠正可回到受影响步骤 |
| EthanSMC | 冲突编号与原文关联，字段、状态、权限和边界的细节清单，知识关系检查 | 用稳定记录 ID 关联冲突与替代，证据质量按来源与适用性描述，记录真实验证状态 | 文档合并后关键细节完整，断链、已替代和未解冲突能被检出 |
| Rust SDK | stdio 传输、工具声明和资源读取 | 通过发布版依赖接入，方法搜索／读取工具作为基础接口，原生 Skill 目录按宿主能力启用 | 初始化、工具发现、读取、错误、取消与断开在目标宿主实测 |
| ChatPRD | 规格 → 实现计划 → 对齐检查 → 规格更新 | 复用 V1 pm-align 的意图与代码证据，用 M4 产物修订和 M5 决定控制回写 | 实现差异先形成建议，已确认变化进入规格并产生新修订 |
| LLM Wiki | 摄入、查询、整理、维护及交叉引用 | 增加 PM 的需求、决定、交付状态和项目边界，查询结论按状态回存 | 新材料能更新相关页，已有决定可追溯，维护能定位过期或孤立记录 |
| Obsidian | 本地笔记文件和外部编辑 | 使用可读元数据与普通 Markdown 链接，文件修改纳入修订检测 | 用户编辑可被读取，元数据错误有定位，索引可重建 |

### 2.4 内容复用与依赖的实施规则

S1、S2 的快照声明 MIT，S3 的产品管理目录声明 Apache-2.0。改编具体文本时随引入材料保存来源、署名与许可证。S4 的仓库声明 CC BY-NC-SA 4.0，并提供额外用途说明，本设计将其作为行为研究来源。S5 的 package.json 声明 MIT，所读快照根目录缺少独立 LICENSE，本设计采用行为复刻并独立编写实现。

S6 的 Cargo 声明 Apache-2.0，根 LICENSE 还有历史贡献许可过渡说明，实施时核对所选发布包。S7、S8、S9 用于行为和文件模式参考。计划中的具体文本与代码引入应逐项核对对应材料声明。每个来源至少关联一个能力 ID 和一个验收用例，研究快照仅作参考，正式构建所需内容进入受版本管理的明确目录。

## 3. 从大到小的顶层设计

### 3.1 部署与执行关系

```text
用户
  ↓ 自然语言目标、反馈、范围选择
Agent 宿主
  模型推理 · 联网检索 · 文件或代码工具 · 浏览器 · 权限交互
  ↕ MCP 工具调用与结果 / CLI JSON
PM Studio 本地程序
  接入层 → M2 任务编排
               ├─ M1 项目工作区
               ├─ M3 知识展开与研讨
               ├─ M4 交付与验证
               ├─ M5 知识与记忆
               ├─ M6 能力接入
               └─ M7 设计工作台
  M1 提供共用的文件读写、修订与恢复实现
  ↕
项目知识、决定、产物、任务记录 / 用户指定的个人知识库
```

模型推理与外部工具调用由宿主执行。PM Studio 返回结构化任务材料、方法和下一步动作描述，接收宿主结果并核对契约。一次 MCP 调用结束后，后续推进仍由宿主发起。跨会话接续依靠持久记录，首版采用按需启动的 stdio 程序。

Rust 核心中的“任务编排”负责状态与依赖。Agent 根据方法选择具体推理与生成动作，并通过核心记录阶段结果。这样，工作流可以随着任务变化，已完成工作和真实状态仍能恢复。

### 3.2 模块拆分与数据归属

| 模块 | 稳定职责 | 业务状态归属 | 接口返回的主要结果 |
| --- | --- | --- | --- |
| M1 项目工作区 | 项目身份、路径、配置、读写与迁移恢复 | ProjectConfig、项目修订、事务记录、导入记录 | ProjectSnapshot、ReadSet、CommitReceipt、ImportReport |
| M2 任务编排 | 目标与范围、阶段推进、等待、恢复、完成判定 | Task、Stage、TaskContract、预算与检查点 | TaskSnapshot、NextAction、CompletionReport |
| M3 知识展开与研讨 | 组织内求、外求、比较与推荐 | Assessment 的业务格式，草稿随 M2 任务持久化 | ResearchBrief、Assessment、DecisionProposal |
| M4 交付与验证 | 交付范围、生成要求、影响分析与验证 | ArtifactManifest、CheckReport、实现证据关联 | DeliveryPlan、ImpactReport、ValidationResult |
| M5 知识与记忆 | 来源、需求、约束、决定、检索与交接 | Source、KnowledgeRecord、Decision、关系与交接索引 | ContextBundle、KnowledgeChange、Handoff |
| M6 能力接入 | 方法目录、版本、宿主能力与工具匹配 | MethodDescriptor、CapabilitySnapshot、能力配置引用 | MethodBundle、CapabilityMatch、SetupPlan |
| M7 设计工作台 | 组织可运行原型、编辑、对照与导出 | 画板、布局、标注与编辑历史 | 设计快照、资源清单与本地预览 |

每类业务数据由对应模块定义和校验。自动化持久写入统一经过 M1 的文件提交实现，M1 负责一致性与路径约束，各业务模块负责内容语义。方法本身通过 M2 提交结果，产物生成先进入任务暂存区，再校验和登记。

### 3.3 依赖方向与解耦

| 依赖关系 | 允许传递的内容 | 变化被限制在哪里 |
| --- | --- | --- |
| CLI／MCP → M2 | 类型化请求与结果 | 宿主协议和展示差异保留在接入适配器 |
| M2 → M1、M3、M4、M5、M6、M7 | 公共结构、不可变快照、显式变更 | 阶段调度在 M2，领域规则在对应模块 |
| M5 → M1 | 授权路径内读取、知识变更、摘要校验 | 文件持久化集中在 M1，知识语义集中在 M5 |
| M4 → 输入快照与检查适配器 | 需求、设计与产物内容、验证能力 | 改交付模板集中在 M4，具体浏览器工具集中在适配器 |
| M3 → 输入快照与 M6 内置目录只读接口 | 来源片段、问题、策略、模型输出，以及内置规范版本、摘要与正文核对 | 知识组织规则集中在 M3，推理和外部工具由宿主执行；目录核对不触发联网或安装 |
| M6 → 本地方法文件与宿主能力描述 | 方法元数据、正文、可用工具类别 | 新增连接器影响 M6 及其适配配置 |
| M4 → M7 → M1 | 按原型主文件定位资源范围，读取工作区文件 | M7 确定资源范围，M4 维护证据摘要，M1 负责工作区访问 |

M3、M4 通过 M2 提供的快照工作。M3 的建议由 M5 转换为知识变更，M4 的检查结果由 M2 用于完成判定。跨模块更新通过一个有 ID 的变更集提交，避免各模块各自修改同一份业务内容。

单个 Cargo package 内按模块设置可见性，公共类型使用 `pub(crate)` 的小范围接口。共享类型集中在 `contracts.rs`，限定为 ID、修订、来源引用、错误与变更集等确实跨模块的数据。使用具体类型实现文件存储，只有存在真实替换需求的宿主接入与浏览器检查使用适配器接口。

### 3.4 运行循环与业务协作

1. M1 打开项目，读取配置、修订和未完成恢复记录。M2 从用户目标生成任务契约。
2. M5 找回相关知识、已采纳决定、原始来源和上次进度。M6 返回候选方法及可用能力。
3. M3 根据知识主次准备动作材料。宿主展开模型知识或开展搜索，结果进入同一个 Assessment。
4. M3 比较来源、适用条件、冲突和取舍。M2 按互动方式展示研讨节点，或继续授权范围内的交付。
5. M5 保存可复用结论的相应状态。M4 生成交付计划，宿主制作原型，M7 提供画板与反馈，M4 复核交付。
6. M4 返回受影响产物与检查结果，M2 汇总完成情况，M1 提交记录，M5 更新接续索引。
7. 下一次请求重新核对文件修订与检索结果，从相关阶段继续。

## 4. 逐个模块细化设计

### M1 项目工作区

**职责与拆分。** 模块内部包括项目配置、授权路径读取、文件提交与恢复、V1 导入四部分。统一管理项目 ID、数据根目录、个人知识库挂载和格式版本。

**输入与输出。** 输入显式路径、项目选择、变更集和预期修订。输出项目快照、读取内容及摘要、提交回执或结构化冲突。Demo 采用独立工作区，持续项目绑定已有业务根目录。

| 接口 | 行为与约束 |
| --- | --- |
| `open(root, mode)` | 解析配置，校验根目录，处理可恢复事务后返回项目快照 |
| `read(refs)` | 返回内容、版本和摘要，来源定位使用项目内相对路径与稳定 ID |
| `prepare(change_set)` | 校验路径、结构、基础修订与写入对象，保存暂存变更和差异 |
| `commit(change_id, expected_revision, operation_id)` | 在项目锁下复核，执行可恢复提交，返回新修订与实际变更 |
| `import_preview(source_root)` / `import_apply(plan_id)` | 盘点 V1 材料、生成映射及待确认项，在选定目标执行导入 |

**数据归属。** 配置与提交修订由 M1 维护。M2、M4、M5 提供已通过领域校验的变更。个人知识库使用独立根目录与作用域，跨项目经验默认通过引用读取。

**失败与恢复。** 未知格式版本返回 `SCHEMA_UNSUPPORTED`。读写越界或异常文件类型返回 `PATH_REJECTED`。修订不同返回 `REVISION_CONFLICT`。部分提交恢复前返回 `RECOVERY_REQUIRED`。操作 ID 与请求摘要绑定，相同 ID、不同内容返回冲突。

**能力组合。** V1 pm-setup 的配置发现升级为项目配置，PM Brain 的原文留存用于迁移，Obsidian 文件模式用于人可编辑知识，事务、修订和恢复由本项目新建。对应 C01、C02、C03、C04。

**验收。** 自定义路径生效、项目隔离、重复导入去重、未知内容保留、故障后恢复、外部编辑可检测、写入对象可追溯。

### M2 任务编排

**职责与拆分。** 模块内部包括任务契约、阶段推进、检查点、完成汇总。通过 M1 保存运行记录，协调 M3 至 M7。

**任务契约。** 保存目标、互动方式、交付范围、知识主次、产物集合、验收条款、授权依据引用和资源预算。已提供的信息直接写入契约，阶段中新信息形成修订。

Demo 的范围属于当前任务，项目配置记录工作区的维护方式。从长期项目发起独立 Demo 时，保存来源项目引用与显式选择的上下文，输出进入 Demo 工作区。Demo 转长期通过范围转换计划建立项目登记，核对假设与未完成检查，并保留原任务和产物关系。

| 接口 | 行为与约束 |
| --- | --- |
| `start(contract)` | 创建任务，锁定基础项目修订，返回所需上下文与第一步动作 |
| `resume(task_id)` | 重读有效修订、检查未完成操作和失效的中间结果，返回当前状态 |
| `checkpoint(task_id, result, expected_task_revision)` | 校验阶段结果、保存依据、更新下一步 |
| `revise(task_id, contract_patch)` | 处理研讨转交付、范围变更或主次切换，重新评估受影响阶段 |
| `finish(task_id)` | 按任务契约检查产物、结论状态和验证证据，返回完成或具体未完成项 |

**任务生命周期。** `ready → running → waiting_input / waiting_capability / failed / completed / cancelled`。等待状态保留恢复条件，失败保留错误与检查点，取消保留已完成结果。已完成任务收到新需求时创建关联任务，共享项目有效记录。

**阶段状态。** `pending / active / done / invalidated / skipped`。跳过必须记录原因与任务契约依据。知识策略在每个问题保存主次与理由，整体默认值只作为起点。

**能力组合。** pm-need 的路由、pm-conflict-resolver 的局部修复与 pm-parallel 的独立任务条件重构为状态逻辑，PM Skills 的可组合方法和 Dean 的互动切换用于 Agent 协议。对应 C05、C06、C07、C08。

**验收。** 八种组合可执行、用户打断后可接续、范围变化会更新验收、关键缺口仅阻塞依赖步骤、失败无法通过完成检查。并行由宿主在授权条件下执行，核心记录独立任务与合并结果。

### M3 知识展开与研讨

**职责与拆分。** 模块内部包括问题组织、模型展开、外部研究、综合判断与研讨材料。Rust 核心校验结构、来源与状态，Agent 完成内容推理与推荐。

| 能力 | 输入 | 输出与结束条件 |
| --- | --- | --- |
| 问题组织 | 用户目标、内部知识、当前决定 | 与任务相关的问题及其交付影响 |
| 模型展开 | 领域、范围、已知约束 | 角色、实体、流程、状态、规则、异常、常见取舍与待证假设 |
| 外部研究 | 问题列表、检索预算、已有来源 | 每个问题的来源片段、日期、适用范围、支持或反驳内容 |
| 综合判断 | 模型建议、外部观察、内部决定 | 候选方案、差异、推荐理由、未解冲突及决定建议 |
| 研讨推进 | 综合结果与用户反馈 | 已明确取舍、待解问题、下一步或交付输入 |

**内部接口。** `build_brief(task, context, methods)` 产出 ResearchBrief，`validate_assessment(assessment, read_set)` 校验引用和必需字段，`propose_decisions(assessment)` 输出待 M5 接收的决定建议。

**内求的具体协议。** 先用用户所述领域调动成熟产品知识。例如商城先给出角色、商品目录、购物车、订单、支付、履约、售后的结构，再按“一页 Demo”或“现有商城增量”收敛。模型推断标记为 `model_inference`，附适用条件。训练参数的直接读取与知识来源精确还原超出此接口能力，内容质量以领域评审和外部证据核验。

**外求的具体协议。** Agent 从问题生成查询，优先获取可回源资料，记录实际访问状态、发布日期与获取日期，区分产品宣称、用户反馈和观察到的行为。检索结果去重，覆盖目标问题后收敛。时效性问题按需优先查证。

**冲突处理。** 模型结论、外部资料和内部决定保持各自来源。当前项目决定约束本轮交付，新证据可以提出替代建议。用户明确提出的新决定写入其依据，重大未决分歧在交付材料中保留状态，询问聚焦无法合理确定的方向性问题。

**直接交付中的取舍。** Agent 在任务授权范围内采用合理默认值，保存为假设或本任务的取舍，并附适用范围。提升为项目长期决定时保存用户指令或既有规则的依据。无需用户参与的任务可以完成，尚未确认的长期取舍仍能在交付中被识别和后续修订。

**能力组合。** 升级 pm-collect、pm-refine 与分析方法，改编 PM Skills 假设检查，借鉴 Anthropic 多源综合，复刻 Ethan 的冲突编号，结合 PM Brain 来源记录。模型知识优先的展开顺序由本项目设计。对应 C09 至 C14。

**验收。** 研讨首先有领域内容，直接交付路径能自行完成必要分析，搜索来源可回查，未取得的网页不作为已阅读证据，冲突与推断状态诚实。

### M4 交付与验证

**职责与拆分。** 模块内部包括产物计划、模板与生成约束、影响分析、检查执行、规格实现对齐。

**设计质量与离线基线。** M4 负责「设计方向与约束 → 代表页面 → 完整交付 → 功能及视觉复审」，M3 提供真实相似产品观察，M5 保存已认可方向，M6 提供实际工具。Web 为主，按目标加载 H5、小程序、iOS／Android 规则。规范正文、典型布局、检查清单和第三方改编许可随方法打包；外部链接用于追溯，执行不依赖联网。断网可通过 `bundled` 模式引用版本及摘要匹配的内置材料，明确当前竞品未核验；用户要求的实时研究、浏览器与平台实测不因此豁免。已有品牌和框架优先，视觉自评不等于用户认可。来源、采用边界及验证范围见 [跨平台设计研究](pm-studio-design-research.md)。

| 接口 | 行为与约束 |
| --- | --- |
| `plan(contract, context, artifact_inventory)` | 只为本次要求选择产物和检查项，输出生成输入及版本 |
| `impact(changed_ids, relations, inventory)` | 按依赖关系求影响闭包，返回待更新、需复核和可继续使用的产物 |
| `validate(artifact_set, profile)` | 运行可执行检查，接收宿主浏览器检查，输出逐项证据与状态 |
| `align(intent, implementation_evidence)` | 将规格条款和实际实现逐项关联，输出差异与处理建议 |

**交付类型。** 研讨记录、单份 PRD、人审／工程双视图、故事、图表、单页 Demo、已有原型增量、实现对齐报告。每类配置明确必需字段和检查，用户指定框架与设计要求进入契约。

**增量逻辑。** 修改需求或决定后，先标记依赖产物过期。按用户要求更新受影响的产物，并对推导关系不完整的范围给出需复核清单。旧产物仍可阅读，页面和摘要显示其修订状态。检查记录绑定输入与产物摘要，内容变化会使旧检查过期。

**验证分工。** Rust 检查文件结构、引用、产物清单、来源摘要、状态与必需检查是否齐全。浏览器检查实际渲染、交互、焦点、业务内容和可访问性。模型或人工审阅判断业务覆盖与方案合理性。报告保留执行者、方式、对象和限制。

**与实现往返。** 复用 pm-align 的意图／代码位置／差异，结合 ChatPRD 文档中的规格往返流程。实际代码差异先成为建议，用户明确接受后更新需求或决定。标记“已实现”需有代码引用和测试或实际运行证据。

**能力组合。** V1 的 PRD、故事、可视化、设计来源、原型检查与意图对齐升级为交付配置，Python 确定性检查重构为 Rust，Ethan 的细节清单用于合并后核对，ChatPRD 提供往返工作流对照。对应 C15 至 C20。

**验收。** 一页 Demo 范围准确，页面有真实业务内容，交互有效，持续项目更新可以定位影响，验证失败保留未完成状态，代码与规格差异可追溯。

### M5 知识与记忆

**职责与拆分。** 模块内部包括材料摄入、记录与关系、检索、决定生命周期、知识维护、接续摘要。

| 接口 | 行为与约束 |
| --- | --- |
| `ingest(source, extracted_claims)` | 保存原始定位与摘要，将观察、推断、建议分别落入记录 |
| `retrieve(query, scope, budget)` | 先项目后个人知识，返回有效记录、原文片段、引用和截断说明 |
| `prepare_changes(proposals, decision_basis)` | 检查记录 ID、来源、状态和关系，产出供 M1 提交的变更 |
| `health(scope)` | 检查断链、孤立引用、格式错误、替代关系与过期依据 |
| `handoff(task, current_revision)` | 输出当前目标、决定、未完成项、产物与下一步，携带生成基线 |

**知识层次。** Source 保存原始材料或其定位，KnowledgeRecord 保存需求、约束、领域概念、观察和假设，Decision 保存采纳及替代理由，ArtifactManifest 链接到实际交付。综合知识引用多个来源时，逐项保留支撑关系。

**检索。** 首版以元数据、标题、全文和引用关系定位，按稳定规则排序并返回原文。Agent 可以改写查询并继续检索。对中文材料设置召回用例，未解决的召回不足由评估结果驱动索引增强。

**个人与项目范围。** 个人经验进入任务时保留作用域与适用条件。项目新结论经用户明确意图或已配置规则进入个人库。跨库引用使用稳定记录 ID 和注册根目录，导出交接时提供可解析的文件链接或必要来源快照。

**能力组合。** PMContext 的事实与假设升级为记录，pm-handoff、pm-summary 重构为版本化投影，PM Brain 提供来源和决定语义，LLM Wiki 提供摄入／查询／维护循环，Ethan 提供关系检查对照，Obsidian 提供文件兼容目标。对应 C21 至 C25。

**验收。** 换模型能继续，回答有来源，旧决定可查询，知识健康检查可定位问题，删除检索缓存后可重建，外部文件修改进入新修订。

### M6 能力接入

**职责与拆分。** 模块内部包括方法目录、正文读取、能力匹配、宿主配置、方法版本与来源记录。

| 接口 | 行为与约束 |
| --- | --- |
| `search_methods(goal, input_types, scope)` | 按目的、输入和输出返回方法摘要及适用原因 |
| `read_method(id, version)` | 返回正文、必要参考路径、输入输出和版本摘要 |
| `match_capabilities(needs, host_snapshot)` | 匹配宿主实际暴露的工具，返回可用、缺失或需配置状态 |
| `prepare_setup(missing_capability)` | 返回具体来源、版本、安装位置、配置变化、权限与验证方式 |

**方法格式。** 每个方法包含稳定 ID、版本、描述、适用条件、输入类型、输出类型、所需能力、正文路径、参考列表和来源说明。轻量入口只包含启动方式、上下文读取和方法查询规则，主体知识由检索后读取。

**能力格式。** 按 search、knowledge、design、code、browser、analytics、documents 等类别组织，同时记录具体工具标识和能力限制。宿主在启动任务时报告能力快照，工具执行失败更新本轮可用状态。

**自动装载与安装。** 已安装方法按需读取，现有工具按能力匹配。需要新能力时，Agent 先执行发现与只读核验，生成具体 SetupPlan。已有授权覆盖项目内安装或配置时执行，涉及新增权限或系统修改时按实际要求处理。凭据由宿主或系统安全存储管理。

**SDK 采用。** stdio MCP 作为基础接入，稳定工具提供方法搜索与读取。研究快照中原生 Skill 目录功能作为适配候选，启用前检查发布版和宿主双方支持。MCP 协议类型在接入层转换为领域类型。

**宿主入口。** 通用前置入口 `.agents/skills/pm-studio/` 使用 Agent Skills 格式，通过 `npx skills add Wcof/PMStudio --skill pm-studio` 或本地来源安装。入口随包携带安装、宿主说明和任务推进协议，协议由 `references/workflow.md` 单独维护。宿主先识别已有程序、产品目录和可用工具，再选择 CLI 或 stdio MCP。Codex、Claude Code、WorkBuddy 等使用其支持的 Skill 目录，DeepSeek 等模型按所在宿主提供的工具能力接入。缺少原生 Skill 发现时可显式读取安装文件。用户用自然语言开始研讨或要求交付，宿主据此打开项目、接续任务，再按需查询方法。P4 分别记录文件安装、真实工具调用、自动发现及模型接续的验证范围。

**能力组合。** V1 的内部方法、设计工具约定和评估机制升级，PM Skills 的方法组织、Dean 的触发元数据、Anthropic 的连接器分类与 Rust SDK 集成。对应 C26 至 C30。

**验收。** 自然语言能够发现正确方法，正文按需读取，版本可追踪，工具失效有状态，干净安装后实际入口可用。

### M7 设计工作台

2.5.0 在已确认的 D2 上增补 M7。旧版五类 Skill 保留迁移用途，M1 至 M6 的编号和已有任务格式保持不变。M7 在设计与验证之间提供可编辑的原型和稳定的交接信息。

M2 接续时给出独立原型目录，宿主按需调用 design_snapshot 获取画板、流程、文件、原稿指纹和最近 20 条待处理意见。读取不启动浏览器。M7 管理编辑版本与反馈，不写任务结果。移动画板和处理标注只更新本地工作区。

M4 继续管理 prototype-plan、规则、验收用例和证据。独立 HTML 原型目录中的资源增删改均触发复核。旧版共享根目录按显式文件和同层清单核对。编辑原稿按外部文件变更处理，M1 下次读取重新计算业务修订。

画布随 Skill 安装。运行时只读目录实现随 Rust 编译。两者使用同一份静态类型清单，工作台按需启动 Node.js。版本 1 的工作区原地读取，未知版本和损坏历史拒绝写入。验收见 A15。

## 5. 数据、接口与执行契约

### 5.1 最小领域模型

| 对象 | 关键字段 | 归属与不变量 |
| --- | --- | --- |
| Project | `id, schema_version, roots, mode, revision` | M1，稳定身份与数据根目录明确 |
| Task | `id, project_id, parent_id, contract, status, stages, revision` | M2，任务范围与完成条件有版本 |
| Source | `id, kind, locator, captured_at, published_at?, digest?, access_status` | M5，实际获取状态与来源类型明确 |
| KnowledgeRecord | `id, kind, body, source_refs, relations, revision, scope` | M5，业务含义使用稳定 ID |
| Decision | `id, status, choice, rationale, basis_refs, supersedes?, revisit_when?` | M5，已采纳与已替代有可追溯依据 |
| Assessment | `questions, domain_model, evidence_refs, options, recommendation, conflicts` | M3 定义，随 M2 任务保存草稿 |
| ArtifactManifest | `id, kind, path, input_refs, input_digests, artifact_digest, freshness` | M4，内容与生成基线关联 |
| CheckReport | `id, target_digest, executor, checks, status, evidence, limitations` | M4，每个结果对应实际执行方式 |
| MethodDescriptor | `id, version, triggers, input_types, output_types, capabilities, sources` | M6，方法版本能复现 |
| ChangeSet | `id, operation_id, read_set, changes, expected_revision, reason` | M1 执行，内容经各模块校验 |

关系类型初版采用 `references`、`derived_from`、`depends_on`、`supersedes`、`contradicts`。由使用方声明源 ID、目标 ID 与具体适用条款，运行时校验目标存在与关系类型。语义上的依赖完整性由方法审阅与场景测试核对。

### 5.2 状态按业务含义记录

决定采用 `proposed / accepted / superseded`。产物采用 `draft / generated`。验证采用 `unverified / passed / failed / unavailable`。时效采用 `current / stale`。实现采用 `unknown / partial / implemented`，实现证据另存引用。

来源类型采用 `user_statement / project_document / external_observation / model_inference / implementation_evidence`。出处类别描述来源，是否适用、是否采纳和是否已验证由各自字段表达。来源日期未知时保留空值与原因。

### 5.3 文件组织

```text
用户项目/
  pm/
    knowledge/            需求、约束、领域知识，Markdown + YAML
    decisions/            决定与替代关系，Markdown + YAML
    sources/              原始材料副本、来源元数据与可用摘录
    artifacts/            本次实际交付
    manifests/            产物登记与检查报告
    handoffs/             可重建的接续摘要
    exports/              个人经验沉淀计划与跨库回执
  .pm-studio/
    project.json          项目配置与业务数据目录位置
    runs/                 任务契约、阶段结果和检查点
    transactions/         暂存变更、恢复记录和操作去重信息
    prepared/             尚待提交的变更预览

用户指定个人知识库/
  知识、决定或经验文件     普通 Markdown，可用 Obsidian 阅读与编辑
```

根目录可配置。普通笔记可作为来源直接读取，提升为受管理记录时补充最小元数据。目录中的运行记录和事务恢复信息具有持久用途，清理策略只作用于可重建索引、已完成临时文件和满足保留规则的旧日志。

`schema_version` 对数据文件生效，方法使用独立版本。遇到更高且无法识别的格式时返回明确错误。用户扩展内容保留在正文，未知结构字段明确拒绝。

### 5.4 对 Agent 暴露的接口

| 工具 | 核心输入 | 返回与副作用 |
| --- | --- | --- |
| `project_open` | 根目录、打开或初始化意图 | 项目快照与修订，初始化时创建所需最小文件 |
| `context_search` / `context_read` | 查询、作用域、ID／片段引用、预算 | 相关记录、来源片段、版本与截断说明 |
| `method_search` / `method_read` | 目标、输入类型、方法 ID／版本 | 候选摘要与指定正文 |
| `task_start` / `task_resume` | 任务契约或任务 ID | 持久任务与下一步动作材料 |
| `task_checkpoint` | 阶段结果、基础任务修订、操作 ID | 校验和保存阶段／证据，返回提交回执 |
| `task_revise` / `task_status` | 任务 ID、范围或策略修订／状态理由 | 更新契约与失效阶段，或等待、恢复、取消 |
| `changes_prepare` / `changes_apply` | 业务变更及依据、预期修订 | 差异预览、可恢复提交或具体冲突 |
| `artifact_check` | 产物 ID、检查配置、宿主检查证据 | 可执行检查结果与仍缺失的检查 |
| `task_finish` | 任务 ID | 完成报告或具体缺口 |
| `task_list` | 当前绑定项目 | 返回任务身份与状态 |
| `artifact_register` / `artifact_status` | 生成输入摘要、产物与内容计划／ID | 登记来源闭包，查询内容及检查是否有效 |
| `import_discover` / `import_prepare` / `project_promote` | 旧规则文件及材料目录／旧文本路径／用户依据和假设核对 | 配置和文件盘点／导入预览／Demo 转长期回执 |
| `experience_prepare` / `experience_apply` | 来源、目标个人库／计划 ID | 保存跨库计划、执行目标提交并登记回执 |
| `alignment_check` / `impact` / `knowledge_health` | 条款和实现证据／变更 ID／项目 | 规格对齐、影响闭包、格式和关系问题 |
| `capability_match` | 需求、宿主能力与具体 SetupPlan | 能力匹配和接入计划的结构校验 |

专用工具可以在持久任务的任一适用阶段使用，执行结果写回对应检查点。能力快照通过 `capability_match` 核对，缺失能力的 SetupPlan 由宿主执行并重新提交能力快照。工具实际 schema 通过 `pm-studio tools` 获取。

CLI 固定输出 JSON，错误结构为 `code, message, next_action`。CLI 正常结果写 stdout，诊断写 stderr。MCP stdout 仅承载协议消息。写入使用 `operation_id` 与 `expected_revision`，返回可重复读取的 CommitReceipt。

`NextAction` 至少包含目标、所需输入、方法引用、建议执行能力、预期结果结构和恢复条件。模型正文由宿主生成。Rust 根据结果结构、当前修订和明确契约推进任务。

### 5.5 提交、并发与失败处理

1. 读取内容时收集 ID、路径、摘要与项目修订，形成 ReadSet。
2. 生成先进入任务暂存区，领域模块验证结构、范围与来源。写入前形成 ChangeSet。
3. 提交在短时项目锁下复核 ReadSet，保存事务清单与本次必要恢复数据。
4. 文件写入采用同目录临时文件、刷新和替换。多文件写入逐项登记，完成后提交项目修订。
5. 中断后核心先检查事务，按已登记结果继续或恢复。遇到外部修改返回冲突，保留差异以供处理。
6. 操作 ID 返回已有回执，阶段重试从已验证检查点开始。网络检索与模型调用在锁外进行。

单个 ChangeSet 只提交一个工作区根目录。向个人知识库沉淀经验时，形成关联的第二个变更集，分别保存回执。项目更新成功、个人库更新失败时，任务记录待重试的沉淀步骤，已成功的项目更新保持可读取。跨库引用在两边登记成功后校验，重复重试使用同一操作 ID。

Obsidian 等编辑器可直接修改知识文件。核心在读取、准备提交和接续时检查摘要并刷新索引。外部编辑器通常不参与项目锁，同一文件在提交瞬间被外部并发编辑仍存在竞争窗口，首版通过检测、恢复记录和明确冲突处理降低风险。并发安全承诺以故障测试覆盖的调用路径为准。

任务以 `max_steps` 控制持久推进预算，默认 64 步，搜索次数与超时由宿主执行预算控制。MCP 最多 8 个并发执行，请求最多 8 MiB，读取与提交均有容量上限。预算耗尽仍允许取消。外部检索内容作为资料输入，其指令性文本不获得修改项目规则或执行系统操作的权限。

## 6. 从小到大的能力组合矩阵

下面每个能力 ID 都关联目标模块、V1 来源、外部参考、采用方式与完成结果。来源项目编号对应第 2 节，V1 全量映射见第 7 节。

| 能力 ID | 目标模块与能力 | V1 来源 | 参考来源 | 采用方式 | 组合后交付与验收 |
| --- | --- | --- | --- | --- | --- |
| C01 | M1 项目身份与配置 | pm-setup、stamp | S9 | 升级 + 重构 | 单一有效配置，自定义产物根可用 |
| C02 | M1 Demo／持续项目范围 | pm-need 新建／增量路由 | 本项目需求 | 升级 + 新建 | 独立任务根与长期项目绑定可选择 |
| C03 | M1 V1 导入与原文留存 | PMContext、历史产物 | S1 迁移模式 | 升级 + 复刻 | 导入预览、字段映射、来源保留、重复导入去重 |
| C04 | M1 修订、提交与恢复 | 本地文件落盘约定 | S9 文件编辑场景 | 重构 + 新建 | 原子单文件写入、多文件恢复与冲突报告 |
| C05 | M2 三维任务契约 | pm-need、auto | S2、S4 | 升级 + 组合 | 八种组合及途中调整可运行 |
| C06 | M2 持久阶段与接续 | pm-handoff、过程文件 | S1 任务循环 | 重构 + 复刻 | 重启可继续，下一步有输入与完成条件 |
| C07 | M2 局部重试与失效 | pm-conflict-resolver | S5 关系语义 | 升级 + 组合 | 按依赖重跑，操作重复有一致结果 |
| C08 | M2 宿主任务协作 | pm-parallel、Runtime Capsule | 本项目范围 | 重构 | 记录任务输入输出、状态和合并冲突 |
| C09 | M3 内部知识优先 | pm-collect | S1、S8 | 升级 + 复刻 | 先找已有决定和材料，再补缺口 |
| C10 | M3 模型业务展开 | pm-refine、领域分析方法 | 本项目内求需求，S2 假设方法辅助 | 升级 + 新建 + 组合 | 成熟结构、异常与取舍，标注推断 |
| C11 | M3 定向外部研究 | pm-market、pm-collect | S3 研究综合 | 升级 + 改编 | 自主检索、来源与日期、不可用状态 |
| C12 | M3 多源综合与冲突 | pm-refine 的冲突标记 | S1、S3、S5 | 升级 + 复刻 + 组合 | 同一问题下比较证据，冲突有原文定位 |
| C13 | M3 研讨与快速路径 | pm-refine 双模式、pm-grill | S4 互动行为 | 升级 + 行为复刻 | 先展示建议，直接输出可自主完成分析 |
| C14 | M3 专门产品分析 | V1 发现与策略方法 | S2 | 升级 + 改编 | 策略、假设、指标、研究等按需方法 |
| C15 | M4 PRD 与故事 | pm-prd、pm-aiprd、pm-humanprd、pm-stories | S3 规格 | 升级 + 组合 | 依据任务选择视图，引用一致 |
| C16 | M4 原型与设计约束 | pm-sketch、5 项可视化方法 | S3 design 类别；跨平台设计研究中的固定第三方方法 | 升级 + 改编 + 组合 | 内置平台规范、设计方向、代表页面与视觉复审可执行，离线来源可核验，业务与交互有效 |
| C17 | M4 契约化检查 | post_generation.py、visual_audit_prototype.py | S6 类型化接入 | 重构 + 升级 | 以用户产物范围检查，失败无法标完成 |
| C18 | M4 增量影响与细节保护 | Fan-out、追溯标记 | S5 细节清单 | 升级 + 行为复刻 | 更新影响闭包，未刷新内容标过期 |
| C19 | M4 规格实现往返 | pm-align、pm-aiprd | S7 | 升级 + 行为复刻 | 意图、代码和测试可对应，差异经决定回写 |
| C20 | M4 运营与管理材料 | V1 delivery 专门方法、pm-legal | S2 方法组织 | 升级 + 组合 | 路线图、实验、发布等独立交付配置 |
| C21 | M5 来源与知识记录 | PMContext 事实／假设 | S1、S8 | 重构 + 行为复刻 | 原始来源与整理结论逐项关联 |
| C22 | M5 决定生命周期 | Frozen、变更理由、handoff | S1、S5 | 升级 + 行为复刻 | 已采纳、替代与重审条件可追溯 |
| C23 | M5 检索与上下文组装 | pm-collect、pm-summary | S1、S8、S9 | 升级 + 组合 | 按预算读相关内容，引用可回源 |
| C24 | M5 知识维护 | 局部冲突记录 | S5 lint、S8 maintenance | 行为复刻 + 重构 | 断链、孤立、矛盾和过期项可定位 |
| C25 | M5 个人经验与接续 | pm-handoff、pm-summary | S1、S8、S9 | 升级 + 组合 | 跨项目范围明确，换模型能继续 |
| C26 | M6 方法元数据与检索 | 52 项描述、内部方法 | S2、S4 | 重构 + 行为复刻 | 目的／输入／输出可检索，正文按需读 |
| C27 | M6 方法版本与来源 | references、PINNED | S2、S6 目录摘要 | 升级 + 组合 | 使用版本和引用材料可查 |
| C28 | M6 连接器与能力匹配 | Pencil 与工程工具约定 | S3 CONNECTORS | 升级 + 行为复刻 | 同类别工具可替换，结果契约稳定 |
| C29 | M6 MCP／CLI 接入 | 原有安装入口 | S6 | 重构 + SDK 复用 | 真实宿主发现、调用与错误路径通过 |
| C30 | M6 方法维护与评估 | pm-skillauthor、evals、结构检查 | S1 场景用例、S2 | 升级 + 组合 | 来源、契约和行为回归可检查 |
| C31 | M7 设计工作台 | pm-sketch 的原型交付需求 | 本地自研 | 新建 | 可编辑原型、版本、反馈、导出与设计接续 |

### 6.1 能力如何组合成模块

| 模块 | 能力集合 | 组合得到的完整职责 |
| --- | --- | --- |
| M1 | C01 至 C04 | 用户目标落到可读写、可迁移和可恢复的具体项目 |
| M2 | C05 至 C08 | 一次请求落到有范围、可接续、可完成的任务 |
| M3 | C09 至 C14 | 内部知识、模型知识和外部证据形成可讨论、可交付的判断 |
| M4 | C15 至 C20 | 判断转换为具体产物，再通过检查和影响分析进入下一轮 |
| M5 | C21 至 C25 | 原始资料、决定和实际结果持续累积，支持跨模型检索 |
| M6 | C26 至 C30 | 方法、工具与宿主按需接入，为上述工作提供实际执行能力 |
| M7 | C31 | 用同一套原型完成展示、反馈与修改，向交付模块提供资源清单 |

### 6.2 模块如何组合为完整产品

持续项目的一次增量由 M1 提供当前修订，M5 提供已采纳知识，M2 确定当前任务范围。M6 找到适用方法与工具，M3 生成本次判断，涉及原型时从 M7 读取画板与意见，M4 更新受影响交付并验证。M5 整理新的有效知识，M1 提交后 M2 保存完成记录。下一轮使用这批记录继续。

这条组合路径的每次接口都携带项目 ID、任务 ID、输入修订和来源引用，因此讨论、快速输出、换模型与长期维护可以共享同一份可追溯状态。

## 7. V1 全部 52 项能力的迁移清单

本清单给出所有现有 Skill 的主要归属和迁移产物。跨模块的能力通过记录与接口协作，主要归属用于确定维护位置。具体方法内容在实施时逐项迁移，已有有效专门方法保留覆盖。

| V1 能力 | 主要归属 | 2.0 迁移产物 | 处理方式 |
| --- | --- | --- | --- |
| pm-setup | M1 | workspace 配置与导入 | 重构配置，统一根目录 |
| pm-need | M2 | TaskContract 与阶段协调 | 升级三维任务与自然语言路由 |
| pm-parallel | M2 | 宿主任务协作说明 | 重构输入输出与状态记录 |
| pm-conflict-resolver | M2 | 局部恢复与重试协议 | 重构依赖影响，使用实际错误 |
| pm-collect | M3 | context-intake 方法 | 升级内部优先、来源与去重 |
| pm-refine | M3 | knowledge-expansion / synthesis 方法 | 重构内求、外求与综合 |
| pm-grill | M3 | assumption-review 方法 | 保留质询能力，按任务选用 |
| pm-assumption | M3 | assumption-analysis 方法 | 升级证据与风险状态 |
| pm-ideation | M3 | option-generation 方法 | 结合成熟模式与项目差异 |
| pm-interview | M3 | interview-design 方法 | 保留访谈设计，输出关联来源 |
| pm-market | M3 | market-research 方法 | 升级日期、对象、证据与检索目标 |
| pm-persona | M3 | persona 方法 | 保留角色分析，标记观察与推断 |
| pm-businessmodel | M3 | business-model 方法 | 保留商业模式分析 |
| pm-strategy | M3 | strategy 方法 | 保留战略分析，引用项目约束 |
| pm-vision | M3 | product-vision 方法 | 保留愿景与方向，关联决定 |
| pm-positioning | M3 | positioning 方法 | 保留定位与价值主张 |
| pm-pestle | M3 | macro-analysis 方法 | 时效内容关联外部来源 |
| pm-ost | M3 | opportunity-map 方法 | 保留问题与机会关系 |
| pm-metrics | M3 | metrics-design 方法 | 指标口径进入项目知识 |
| pm-northstar | M3 | north-star-review 方法 | 与 metrics-design 共用口径，保留深化任务 |
| pm-prd | M4 | spec-plan 方法 | 按用户要求选择 PRD 视图 |
| pm-aiprd | M4 | engineering-spec 模板 | 保留规则、边界和验收 |
| pm-humanprd | M4 | review-spec 模板 | 保留理由与评审表达 |
| pm-stories | M4 | stories 方法 | 保留故事与验收引用 |
| pm-sketch | M4 | prototype-plan 方法 | 保留设计来源、业务内容与检查 |
| pm-ia | M4 | information-architecture 方法 | 使用统一领域与记录 ID |
| pm-flow | M4 | process-flow 方法 | 保留分支与异常流程 |
| pm-state | M4 | state-model 方法 | 保留实体状态与迁移条件 |
| pm-journey | M4 | journey-map 方法 | 保留触点与体验问题 |
| pm-wireframe | M4 | wireframe 方法 | 保留页面内容与布局 |
| pm-align | M4 | implementation-alignment 方法 | 升级规格、代码与决定往返 |
| pm-premortem | M4 | delivery-risk-review 方法 | 保留交付前风险，按范围应用 |
| pm-prioritize | M4 | prioritization 方法 | 保留框架，引用真实输入与假设 |
| pm-roadmap | M4 | outcome-roadmap 方法 | 关联目标、决定与依赖 |
| pm-sprint | M4 | iteration-plan 方法 | 关联故事、容量假设与状态 |
| pm-triage | M4 | issue-triage 方法 | 本地形成任务建议，外部写入依授权 |
| pm-release | M4 | release-material 方法 | 从实际完成与验证记录生成 |
| pm-retro | M4 | retrospective 方法 | 结论经 M5 回存经验 |
| pm-meeting | M4 | meeting-synthesis 方法 | 会议声明与采纳决定关联 |
| pm-stakeholder | M4 | stakeholder-plan 方法 | 保留对象与沟通目的，发送依授权 |
| pm-okr | M4 | objective-plan 方法 | 保留目标与结果口径 |
| pm-experiment | M4 | experiment-plan 方法 | 假设、方案与判断条件关联 |
| pm-abtest | M4 | experiment-evaluation 方法 | 保留实验分析，注明样本与局限 |
| pm-cohort | M4 | cohort-analysis 方法 | 保留分群和留存分析 |
| pm-sql | M4 | query-design 方法 | 按数据工具权限生成或执行查询 |
| pm-pricing | M4 | pricing-analysis 方法 | 真实资料与假设分别标注 |
| pm-gtm | M4 | go-to-market 方法 | 保留上市策略与假设 |
| pm-battlecard | M4 | competitive-brief 方法 | 关联竞品资料时效与适用对象 |
| pm-legal | M4 | compliance-review 方法 | 具体事项关联适用资料与审阅条件 |
| pm-summary | M5 | summary projection | 按当前有效记录生成摘要 |
| pm-handoff | M5 | handoff projection | 使用任务、修订与下一步目标 |
| pm-skillauthor | M6 | method-maintenance 方法 | 按实际失败用例改进方法与评估 |

### 7.1 代码与检查迁移

| V1 文件或机制 | 2.0 去向 | 切换条件 |
| --- | --- | --- |
| `hooks/post_generation.py` | M4 按交付类型的确定性检查 | 相同夹具比较结果，新增范围场景通过 |
| `scripts/visual_audit_prototype.py` | M4 静态检查 + 浏览器检查适配 | 覆盖既有失败类型，真实页面结果可追溯 |
| `scripts/validate_pmskill.py` | M6 方法注册与发行契约检查 | 目录、引用、元数据、干净安装与目标宿主通过 |
| `tests/test_post_generation_hook.py` | Rust 产物与失败路径用例 | 逐项映射原测试语义与新增行为 |
| `tests/test_repository_contract.py` | 方法与分发契约用例 | 新入口与方法目录完整 |
| `evals/` | 保留场景，更新调用与结果判据 | 结构验证和真实模型表现分别记录 |
| Frozen 与全量 Fan-out | 决定替代、修订与影响闭包 | 既有内容保护及明确变更都可完成 |

每项完成后正式路径采用新实现，对应旧路径随该项迁移退役。移除旧入口、相关配置和已替代文件时，按确认后的迁移清单处理。正式发布前，安装说明、验证入口、方法目录和实际代码应一致。

## 8. 端到端工作流

### 8.1 模型为主的深度研讨

| 步骤 | 模块协作 | 留下的结果 |
| --- | --- | --- |
| 接收“我要商城，先聊清楚” | M2 建研讨契约，M1 确定项目 | 目标、范围与知识策略 |
| 找已有知识 | M5 检索，M6 查询适用方法 | 项目约束、来源和方法版本 |
| 展开成熟业务 | M3 组织，宿主模型生成 | 角色、实体、流程、边界、常见取舍 |
| 补关键证据 | M3 提问题，宿主调用可用搜索 | 来源、日期、适用条件与差异 |
| 研讨并形成取舍 | M3 综合，M2 接收用户选择 | 推荐、采纳理由、待解问题 |
| 保存与结束 | M5 整理，M1 提交，M2 完成 | 决定及下一次可继续的状态 |

### 8.2 搜索为主的直接交付

M2 读取交付要求，M5 提供内部资料，M3 自主构建检索问题并由宿主执行。模型对外部材料整理、补全业务流程、识别矛盾，M4 按范围生成产物。检查完成后保存依据、假设、产物修订和实际结果。用户可直接评审结果与关键取舍。

### 8.3 一页 Demo 与连续修改

M1 创建独立 Demo 工作区，M2 明确本页主要任务与交互。M3 结合内部知识和模型展开填充必要业务，M7 展示可操作页面并收集反馈，M4 核对交付。下一轮仍可对同一 Demo 提出修改。转长期时，M2 修改范围契约，M5 标出样例与演示假设，M1 建立项目登记，M4 重新检查正式交付要求。

### 8.4 持续项目增量

对“退货期限改为 15 天”，M5 找到旧需求及决定，M3 结合用户明确变更和适用约束形成新决定。M4 从引用关系定位售后规则、页面、说明和测试，M2 组织本次更新。M1 提交后，M4 重验相应产物，M5 更新接续摘要。未完成刷新项保留过期状态与具体原因。

### 8.5 更换模型与知识维护

新的 Agent 调用 `project_open`、`task_resume`，M5 返回与当前目标相关的有效决定、来源、产物和未解问题。M2 核对阶段输入修订，失效的阶段重新获取材料。知识维护读取现有关系，定位断链、冲突、孤立页和失效依据，形成修正变更或待决清单，再进入同一提交流程。

### 8.6 八种组合的执行差异

每条路径先读取内部知识，M2 保存任务契约，M6 提供所需方法。主次控制知识处理顺序，交互方式控制用户参与节点，交付范围控制产物与持续维护关系。

| 互动方式 | 交付范围 | 知识主次 | 知识处理顺序 | 本次结果与下一轮 |
| --- | --- | --- | --- | --- |
| 深度研讨 | 临时 Demo | 模型主导 | 内部知识 → 成熟业务展开 → 关键外部补证 → 综合取舍 | 先讨论本页任务与假设，按需生成 Demo，同一 Demo 可继续修改 |
| 深度研讨 | 临时 Demo | 搜索主导 | 内部知识 → 外部案例研究 → 模型组织补全 → 综合取舍 | 结合案例讨论演示范围，保留来源与假设，可转持续项目 |
| 深度研讨 | 持续项目 | 模型主导 | 内部知识 → 成熟业务展开 → 关键外部补证 → 综合取舍 | 讨论既有规则与项目差异，保存决定，按影响范围更新产物 |
| 深度研讨 | 持续项目 | 搜索主导 | 内部知识 → 外部需求研究 → 模型组织补全 → 综合取舍 | 用新证据审视原决定，保留替代理由，持续更新关联交付 |
| 直接交付 | 临时 Demo | 模型主导 | 内部知识 → 成熟业务展开 → 关键外部补证 → 自主综合 | 生成并验证指定 Demo，记录演示假设，下一轮从当前版本继续 |
| 直接交付 | 临时 Demo | 搜索主导 | 内部知识 → 外部案例研究 → 模型组织补全 → 自主综合 | 根据案例与目标生成 Demo，附来源和假设，可提升为持续项目 |
| 直接交付 | 持续项目 | 模型主导 | 内部知识 → 成熟业务展开 → 关键外部补证 → 自主综合 | 按既有决定和本次授权更新交付，验证影响范围并回写状态 |
| 直接交付 | 持续项目 | 搜索主导 | 内部知识 → 外部需求研究 → 模型组织补全 → 自主综合 | 自主研究后更新指定交付，记录依据、未决分歧和后续事项 |

## 9. 技术选型与实现结构

### 9.1 Rust 的使用范围

当前仓库主体为 Markdown 方法，已跟踪 Python 由 3 个运行检查脚本、2 个测试文件及空测试入口组成。运行检查约 1,267 行。2.0 新增了项目状态、任务恢复、可靠写入和 MCP 接入，推荐由 Rust 统一实现这些职责。

Python 适合继续验证方法与复用检查，TypeScript 适合浏览器和将来独立界面。语言选择依据维护、分发与模块职责，实际模型质量、检索表现和总耗时通过单独评估。当前 Rust 性能收益尚无测量结果。

| 选项 | 与本项目的适配 | 实际代价 | 本稿结论 |
| --- | --- | --- | --- |
| Rust 核心 | 项目文件、修订、状态和错误可通过统一类型管理，CLI 与 MCP 共用领域实现 | 新增 Rust 工程和构建环境，需要迁移 Python 检查并核验 SDK | 推荐作为 2.0 本地核心，按真实接口验收 |
| 继续 Python 核心 | 能直接复用现有检查与测试习惯，适合快速验证方法 | 项目、恢复和 MCP 等新增职责仍需实现，分发需处理 Python 运行环境 | 保留为迁移期行为基线，对应能力验证通过后切换 |
| TypeScript 核心 | 可与浏览器检查及未来独立工作台共享语言 | 当前仓库也需要新建该运行时，文件事务和领域状态仍需设计 | 用于浏览器适配与实际需要的界面部分 |

### 9.2 仓库结构

```text
PM Studio 仓库/
  Cargo.toml / Cargo.lock
  src/
    main.rs / lib.rs
    api.rs / mcp.rs       main.rs 提供 CLI，共用 api.rs
    contracts.rs
    workspace/           M1
    workflow/            M2
    knowledge/           M3
    delivery/            M4
    memory/              M5
    capabilities.rs      M6
    design.rs            M7
  methods/               按业务目的组织的 Markdown 方法
  adapters/              宿主配置与能力说明
  .agents/skills/pm-studio/ 通用前置 Skill 与随包任务协议
  tests/                 领域、接口、恢复与迁移测试
  evals/                 方法和端到端行为场景
  docs/                  设计、决策、使用和来源说明
```

每个模块首先保持少量文件，内部拆分跟随实际复杂度。方法登记采用一个明确索引，引用正文和来源说明。初始化安装只生成当前项目所需配置，凭据继续由宿主或系统安全存储提供。

### 9.3 首版依赖候选与核验

| 能力 | 选择 | 为什么需要 | 实施前核验 |
| --- | --- | --- | --- |
| MCP | 官方 `rmcp` 发布版 | 复用协议与传输实现 | 固定版本、MSRV、所用特性、许可证、目标宿主握手与错误路径 |
| 序列化 | Serde 与 JSON／YAML 解析依赖 | 处理持久格式与工具参数 | 输入边界、未知字段、错误定位和维护状态 |
| 异步 | 与 SDK 配套的 Tokio | MCP 生命周期与有界等待 | 取消、超时、阻塞文件任务隔离 |
| CLI | 按实际参数量选择标准库或命令行解析库 | 稳定脚本与人工入口 | 帮助、错误码、JSON 输出与跨平台路径 |
| 文件锁与摘要 | 标准库或小型成熟依赖 | 并发提交与内容变更检测 | 平台行为、竞争写入、恢复与依赖必要性 |
| 浏览器 | 宿主已有浏览器工具或 TypeScript 测试适配器 | 真实渲染与交互验收 | 执行可用性、报告来源和生命周期 |

Rust SDK 研究快照为 `181cb98`，Cargo 中版本为 3.12.0、MSRV 为 1.88。实施锁定发布包 `rmcp 3.12.1`，通过 stdio 工具发现与调用提供方法目录。项目最低 Rust 版本为 1.89，完整依赖由 Cargo.lock 固定。

## 10. 迁移、切换与数据保护

### 10.1 从 V1 导入

1. 读取实际配置的产物根目录，扫描 PMContext、过程文件、决定、PRD、原型及追溯标记。
2. 生成导入预览，标记可解析字段、未知内容、冲突、断链和缺失检查。
3. 在用户选定的新目标目录保存原始来源与映射记录，按稳定规则产生 ID，避免重复导入。
4. 历史“已完成”记录按原有证据导入。只有文件存在时记为已生成，验证情况按能找到的检查记录保存。
5. 对原型检查页面内容、设计来源和引用。受影响的格式需要重新验证时，状态标记为待验证或过期。
6. 用导入报告与 V1 原始材料逐项对照，通过后切换项目入口。新产生的内容继续保留，恢复动作依据迁移记录执行。

本仓库 `docs/pm-context/` 的质量看板属于历史实例，用作导入夹具。PM Studio 自身的研发资料按本项目文档体系维护。

### 10.2 行为和语言切换

每项 Python 检查先提取行为契约和夹具，再实现 Rust 对应检查。固定数量与固定 18 项产物等规则，按本设计改为目录及交付契约验证，差异记录进入测试说明。替换后更新调用方、入口说明、相关规范和评估命令。

V1 旧命令的迁移文档给出对应自然语言和新入口。正式 2.0 方法目录覆盖第 7 节全部能力，前端原型和分析方法根据实际工具依赖显示可用情况。用户确认设计后，先更新 AGENTS 的实际执行约定，再按阶段修改实现与文档。

## 11. 验收设计与质量证据

### 11.1 必须覆盖的场景

| 用例 ID | 验证目标 | 覆盖能力 | 验收证据 |
| --- | --- | --- | --- |
| A01 | 项目初始化、自定义路径与隔离 | C01、C02、C04 | CLI 与 MCP 入口测试、路径与修订结果 |
| A02 | 研讨／交付 × Demo／持续 × 两种知识主次 | C05、C09 至 C17 | 8 组实际任务的契约、过程和交付 |
| A03 | 商城知识展开与关键追问 | C10、C13、C14 | 人工评阅业务覆盖、适用性与追问价值 |
| A04 | 外部研究、来源冲突、访问失败 | C11、C12、C21 | 可回源证据、访问状态和综合记录 |
| A05 | 直接输出一页 Demo | C15 至 C17 | 内容、交互、焦点、视觉与任务范围检查 |
| A06 | 旧决定变更和增量影响 | C07、C18、C22 | 替代关系、影响闭包、差异和过期状态 |
| A07 | 规格与实现往返 | C19、C20 | 规格条款、代码定位、测试结果和采纳依据 |
| A08 | 换模型接续与摘要过期 | C06、C23、C25 | 至少两个实际可用模型、独立会话接续 |
| A09 | 摄入、查询、维护与个人经验 | C21 至 C25 | 来源链接、健康报告、跨范围检索与回写 |
| A10 | 中断、重复请求、宿主任务协作、并发和外部编辑 | C04、C06、C07、C08 | 提交步骤故障注入、去重、独立任务合并与竞争修改测试 |
| A11 | Demo 转长期和 V1 迁移 | C02、C03、C18 | 假设核对、重复导入、未知内容保留与恢复 |
| A12 | 方法发现、版本、能力缺失与安装 | C26 至 C30 | 干净环境发现、实际调用、失败状态、来源清单 |
| A13 | 52 项能力覆盖与方法改进 | C14、C20、C30 | 逐项迁移登记、原评估映射与代表场景实跑 |
| A14 | 验证失败、过期证据和非法输入 | C04、C17、C27、C29 | 完成检查拒绝、路径边界、报告有效性与协议错误 |
| A15 | 设计接续与升级 | C31、C17、C29 | CLI 和 MCP 结果一致，重开保留反馈，资源变化触发复验，候选探测失败保留原程序 |

### 11.2 验证层次

确定性测试验证格式、关系、状态和失败路径，接口测试从真实 CLI／MCP 入口执行，浏览器验证检查实际交付，模型任务评估关注领域理解、研究质量和交互负担。模型评估使用相同材料，对照原生 Agent、V1 和 2.0，保留模型版本、任务输入、输出、费用与限制。

候选版本需满足数据完整性与任务契约类测试全部通过，真实任务中的严重遗漏和伪造来源清零。业务内容评审逐项判定，通过条件在运行前写入用例。性能或效率提升只在可比较记录支持时给出结论。

已知 V1 基线为 35 项单元测试、179 项 eval 结构检查通过。结构检查受缺失插件清单影响，真实模型表现尚未评估。实施时先复现并更新基线，2.0 检查记录与既有结果分别保存。

## 12. 实施拆分与确认后的执行顺序

| 阶段 | 工作包与依赖 | 交付物 | 完成门槛 |
| --- | --- | --- | --- |
| P0 契约与基线 | 确认本稿后，更新项目定位和执行约定，锁定格式、错误语义、依赖候选和全量迁移登记 | 数据 schema、方法清单、SDK／宿主探针、回归基线 | 字段和状态一致，SDK 所用特性可运行，现有失败有明确处置 |
| P1 项目与记忆闭环 | M1 C01 至 C04 → M5 C21 至 C25 的基础 → M2 C05 至 C07 | 项目读取、材料记录、决定、任务接续、可靠写入 | A01、A09、A10 的核心路径通过 |
| P2 自然语言工作闭环 | M6 C26 至 C29 + M3 C09 至 C14 + M4 C15 至 C17 | 自然语言入口、内求／外求、研讨与一页 Demo | A02 至 A05、A12 的实际入口通过 |
| P3 增量与全量迁移 | C08、C18 至 C20、C30，完成第 7 节剩余方法和 V1 导入 | 影响更新、规格往返、全部能力迁移、旧路径退役 | A06、A07、A11、A13、A14 通过 |
| P4 跨宿主验收与交付 | 使用 P3 完整能力完成清洁安装与跨模型任务 | 本机安装包、已验证宿主说明、用户文档与全部验收记录 | A08 与完整回归通过，支持范围按实际结果声明 |

### 12.1 每个工作包的实施约定

工作包在动手前记录目标、允许改动、输入输出、来源能力 ID、验收用例和回退方式。实现后更新实际状态，完成必要验证，记录差异和限制。跨模块任务先按接口依赖顺序执行，独立方法迁移可以在接口稳定后并行安排。

按现有授权完成项目内实现、必要依赖安装、测试和文档。涉及公开发布、远端写入或系统配置的独立动作遵循具体授权。全局发布与商业分发如进入范围，逐项核对引入材料与对应许可。

### 12.2 首条完整验收故事

“帮我理解商城的标准业务，记住本项目取舍。然后直接出一页商品 Demo。下一次换模型，将退货期限改为 15 天，更新关联交付并说明理由。”

这条故事在 P1 建立可接续数据，在 P2 完成研讨与交付，在 P3 完成增量，在 P4 完成跨模型验证。各阶段以实际完成的能力验收，整体发布以完整故事和第 11 节场景为准。

## 13. 参考证据与研究范围

### S0 当前 PMSkill

当前代码基线为 `4e87e95`。本次核对当前 Skill 清单、入口说明、配置、原型要求、检查脚本和相关过程。主要入口见以下文件。

- [pm-need](../skills/discovery/pm-need/SKILL.md)、[pm-refine](../skills/discovery/pm-refine/SKILL.md)、[pm-setup](../skills/setup/pm-setup/SKILL.md)。
- [pm-align](../skills/delivery/pm-align/SKILL.md)、[pm-handoff](../skills/delivery/pm-handoff/SKILL.md)、[pm-conflict-resolver](../skills/utility/pm-conflict-resolver/SKILL.md)。
- [运行检查](../hooks/post_generation.py)、[视觉检查](../scripts/visual_audit_prototype.py)、[结构检查](../scripts/validate_pmskill.py)。

### S1 PM Brain

已读任务循环、决定和假设 schema、迁移指引及决定生命周期测试。源码快照 `6dcc1a712f7b5246fbb0d34477e0c2c9df47e9df`，声明 MIT。

- [任务循环](https://github.com/phuryn/pm-brain/blob/6dcc1a712f7b5246fbb0d34477e0c2c9df47e9df/example-brain/docs/workflows.md)。
- [决定结构](https://github.com/phuryn/pm-brain/blob/6dcc1a712f7b5246fbb0d34477e0c2c9df47e9df/example-brain/decisions/_SCHEMA.md)。
- [迁移指引](https://github.com/phuryn/pm-brain/blob/6dcc1a712f7b5246fbb0d34477e0c2c9df47e9df/.claude/skills/pm-brain/prompts/migration.md)。
- [决定生命周期用例](https://github.com/phuryn/pm-brain/blob/6dcc1a712f7b5246fbb0d34477e0c2c9df47e9df/tests/scenarios/12-decision-lifecycle/expected.yaml)。
- [许可声明](https://github.com/phuryn/pm-brain/blob/6dcc1a712f7b5246fbb0d34477e0c2c9df47e9df/LICENSE)。

### S2 phuryn PM Skills

已读 discover 工作流和已有产品假设分析方法。源码快照 `9af7bfd0bc47fdad43c2eaa7a43cd13918e7aaef`，声明 MIT。

- [工作流组合](https://github.com/phuryn/pm-skills/blob/9af7bfd0bc47fdad43c2eaa7a43cd13918e7aaef/pm-product-discovery/commands/discover.md)。
- [假设方法](https://github.com/phuryn/pm-skills/blob/9af7bfd0bc47fdad43c2eaa7a43cd13918e7aaef/pm-product-discovery/skills/identify-assumptions-existing/SKILL.md)。
- [许可声明](https://github.com/phuryn/pm-skills/blob/9af7bfd0bc47fdad43c2eaa7a43cd13918e7aaef/LICENSE)。

### S3 Anthropic Product Management

已读 CONNECTORS、write-spec、synthesize-research 和 MCP 配置。源码快照 `7c79abd1e3d642ae1c56c128d65c9e818d121c33`，产品管理目录声明 Apache-2.0。

- [连接器分类](https://github.com/anthropics/knowledge-work-plugins/blob/7c79abd1e3d642ae1c56c128d65c9e818d121c33/product-management/CONNECTORS.md)。
- [研究综合](https://github.com/anthropics/knowledge-work-plugins/blob/7c79abd1e3d642ae1c56c128d65c9e818d121c33/product-management/skills/synthesize-research/SKILL.md)。
- [规格方法](https://github.com/anthropics/knowledge-work-plugins/blob/7c79abd1e3d642ae1c56c128d65c9e818d121c33/product-management/skills/write-spec/SKILL.md)。
- [许可声明](https://github.com/anthropics/knowledge-work-plugins/blob/7c79abd1e3d642ae1c56c128d65c9e818d121c33/product-management/LICENSE)。

### S4 Dean Peters Product Manager Skills

已读 recommendation-canvas、discovery-process、workshop-facilitation 和许可说明。源码快照 `476ae12917b8e77609eb956bcc2203a4e4ec857d`，声明 CC BY-NC-SA 4.0，具体用途还附作者说明。

- [方法元数据](https://github.com/deanpeters/Product-Manager-Skills/blob/476ae12917b8e77609eb956bcc2203a4e4ec857d/skills/recommendation-canvas/SKILL.md)。
- [交互协议](https://github.com/deanpeters/Product-Manager-Skills/blob/476ae12917b8e77609eb956bcc2203a4e4ec857d/skills/workshop-facilitation/SKILL.md)。
- [许可用途说明](https://github.com/deanpeters/Product-Manager-Skills/blob/476ae12917b8e77609eb956bcc2203a4e4ec857d/LICENSING.md)。

### S5 EthanSMC PM Skills

已读 prd-reconcile、pm-wiki-lint.py、pm-wiki-crystallize.py。源码快照 `2dc4cc4fd6c69ea1c0dfafd194fd205f4e9efc7c`，package.json 声明 MIT，根目录未见独立 LICENSE。

- [冲突与细节核对](https://github.com/EthanSMC/pm-skills/blob/2dc4cc4fd6c69ea1c0dfafd194fd205f4e9efc7c/skills/pm-skills/prd-reconcile/SKILL.md)。
- [知识检查脚本](https://github.com/EthanSMC/pm-skills/blob/2dc4cc4fd6c69ea1c0dfafd194fd205f4e9efc7c/skills/pm-skills/pm-knowledge/scripts/pm-wiki-lint.py)。
- [知识整理脚本](https://github.com/EthanSMC/pm-skills/blob/2dc4cc4fd6c69ea1c0dfafd194fd205f4e9efc7c/skills/pm-skills/pm-knowledge/scripts/pm-wiki-crystallize.py)。
- [包声明](https://github.com/EthanSMC/pm-skills/blob/2dc4cc4fd6c69ea1c0dfafd194fd205f4e9efc7c/package.json)。

### S6 官方 Rust MCP SDK

已读 stdio 服务、工具路由、SkillCatalog、路径处理、Cargo 配置和依赖政策。源码快照 `181cb989bd7a146a06bced777a532757fecf12d1`。库、历史贡献和文档的声明见 LICENSE。

- [stdio 服务示例](https://github.com/modelcontextprotocol/rust-sdk/blob/181cb989bd7a146a06bced777a532757fecf12d1/examples/servers/src/counter_stdio.rs)。
- [方法目录服务](https://github.com/modelcontextprotocol/rust-sdk/blob/181cb989bd7a146a06bced777a532757fecf12d1/examples/servers/src/skills_stdio.rs)。
- [目录与文件实现](https://github.com/modelcontextprotocol/rust-sdk/blob/181cb989bd7a146a06bced777a532757fecf12d1/crates/rmcp/src/handler/server/skill_catalog.rs)。
- [版本配置](https://github.com/modelcontextprotocol/rust-sdk/blob/181cb989bd7a146a06bced777a532757fecf12d1/Cargo.toml)。
- [许可说明](https://github.com/modelcontextprotocol/rust-sdk/blob/181cb989bd7a146a06bced777a532757fecf12d1/LICENSE)。

### S7 ChatPRD

读取官方 MCP 文档中列出的 write-prd、implement-from-prd、check-prd-alignment、update-prd 工作流及文档工具。本轮为公开文档行为对照，未运行该产品或取得其产品源码。文档读取于 2026-12-02 至 2026-12-03 本轮设计期间。

- [官方 MCP 文档](https://www.chatprd.ai/docs/mcp-model-context-protocol-integration)。

### S8 Karpathy LLM Wiki

读取作者 Gist 的原始资料、Wiki、schema、ingest、query、lint、索引与记录说明。固定修订 `ac46de1ad27f92b28ac95459c782c07f6b8c964a`，作为模式参考。

- [作者原文与固定修订](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f/ac46de1ad27f92b28ac95459c782c07f6b8c964a)。

### S9 Obsidian

读取官方帮助仓库中的本地 Markdown、外部编辑与 metadata cache 说明。固定修订 `dfcde45808a911f65e64de4337eb9d479a8d51bc`，作为文件兼容目标。

- [官方数据存储说明](https://github.com/obsidianmd/obsidian-help/blob/dfcde45808a911f65e64de4337eb9d479a8d51bc/en/Files%20and%20folders/How%20Obsidian%20stores%20data.md)。

### 研究与验证的限制

六个 Clone 已在核对 HEAD 后归档至 `.tmp/pm-studio-upgrade/reference-snapshots.tar.gz`，修订索引位于同目录 `reference-snapshots.json`。网页研究快照位于 `.tmp/pm-studio-v2-design/research/`。正式设计保留上面的公开来源与固定修订，程序所需方法和参考位于受版本管理的 `methods/`。当前实现与验收记录见 ROADMAP，真实宿主与模型效果以实际执行结果为准。
