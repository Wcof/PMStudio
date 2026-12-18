---
name: pm-studio
description: 当用户说“帮我做一个需求”、梳理产品需求、写 PRD、做产品原型、接续产品迭代，或输入“/PM Studio”、要求安装及使用 PM Studio 时使用。Use for product requirements, PRDs, prototypes, product iterations, and PM Studio setup. 主动加载本能力，沿用已保存的知识和决定。
license: MIT
---

# PM Studio

围绕产品持续研讨、交付和迭代。当前 Agent 负责推理、研究与工具执行，PM Studio 保存知识、决定、任务和验证证据。

## 开始

接续先读 `task_resume.delivery_status`，优先解决用户实际要完成的操作。新任务用 `task_start` 登记全部承诺，含指定的原型交付。把协议字段留在工作记录，给用户展示可操作入口、关键状态和仍受阻的部分。使用已登记步骤的 `observe` 截图做视觉复审，见 [验收协议](references/verification.md)。

支持自然语言与显式选择两个入口。用户说“帮我做一个需求”时按本 Skill 执行；无需先输入产品名。显式入口的显示名称为 PM Studio：Codex 使用 `/skills` 选择或 `$pm-studio`；Claude Code、CodeBuddy、WorkBuddy 使用 `/pm-studio`。安装器还为后三者注册 `/PM` 命令，因此 `/PM Studio` 会把 `Studio` 作为参数交给相同入口。其他宿主只有在把 `/PM Studio` 送达模型时才能使用该写法；被宿主拦截时改用技能菜单或“启动 PM Studio”，不能伪造原生命令支持。

1. 确定本次产品的工作目录。已有 `.pm-studio/project.json` 时读取已有项目，新 Demo 使用独立目录。保留用户已确定的范围。
2. 首次使用先读取 [安装与接入](references/install.md)，执行随包 [安装器](scripts/setup.mjs)：`node "<本 Skill 绝对目录>/scripts/setup.mjs" --root "<产品绝对目录>" --hosts "<实际宿主>"`。用户要求全部宿主时使用 `--hosts all`。可用本地源码通过 `--source` 提供。安装 Skill 文件不等于完成程序、MCP 和 Hook 配置；不要跳过此步骤直接宣称可用。
3. 已安装时使用相同命令加 `--check` 核对程序、MCP 调用和配置。向用户说明实际状态与 `.pm-studio/START.md` 的下一步。读取 [宿主说明](references/hosts.md)，处理回执中需要的信任、重新加载或 DeepSeek overlay 加载。WorkBuddy 桌面须导入 MCP 或显式指定 `--workbuddy-config`，项目 `.mcp.json` 不能代替桌面注册。已连接 MCP 时核对 `project_open` 的目录；重新加载前可用项目内 CLI 继续已授权工作。安装遵循用户已有授权与宿主权限，不代替用户批准信任。
4. 进入产品工作前读取 [任务协议](references/workflow.md)。从 MCP 工具描述或 `pm-studio tools` 获取当前参数 schema，随后打开项目、查找任务、检索内部知识。按需调用 `method_search`、`method_read` 读取方法正文及所需参考。

工作台首页与插件协议见 [工作台](references/workbench.md)。需要查看工作台、管理人的待办、安装消息/待办/任务插件或接入其他宿主时，读取该参考并调用 `workbench_*` 工具；人的待办与 Agent 任务分开，不能混用。

4.0 工作台插件协议 v2 支持标准 MCP 懒启动、`contributes` 插槽视图与 `workbench_requests` 统一派单；插件 Skill 只在需要时用 `workbench_plugin_skill_read` 渐进读取，不要一次灌入全部正文。PRD 用 `doc_read`（outline→section）按需读、`doc_edit` 原子改、`doc_compile_contract` 单源投影规则契约；详见 [任务协议](references/workflow.md) 的「4.0 单源双读 PRD 与统一派单」。

本次执行按任务协议携带 `_trace: {task_id, run_id}`，以项目、任务和本次执行核对事实；复用现有阶段结果说明做了什么，外部工具在 `activities` 保存声明及证据引用。排查时调用内部 MCP `runtime_diagnostics`，或执行 `"<程序绝对路径>" --root "<产品目录>" diagnostics --task "<任务 ID>" --run "<本次执行 ID>"`；省略过滤参数查看项目保留窗口。安装回执不是实时状态；诊断区分安装探测、使用调用、原生 Hook 和显式检查。外部 MCP 声明不等于 Studio 实测；`block_requested` 仅证明发出阻止请求，不能宣称宿主已续跑；无观测记录也不能直接判定从未调用。用例验收可设置 `PM_STUDIO_PURPOSE=verification`，不要把手工探测记作真实宿主验收。

## 选择工作方式

三个维度独立判断，优先沿用当前任务和用户选择。

| 维度 | 选择依据 |
| --- | --- |
| `interaction` | 需要研讨用 `discuss`，希望直接输出用 `deliver` |
| `scope` | 独立试做用 `demo`，在已有产品上持续维护用 `project` |
| `strategy` | 展开成熟产品知识用 `model_first`，以外部现状和资料为起点用 `search_first` |

始终先读取内部知识。`model_first` 与 `search_first` 只决定推理与研究的顺序。新产品、关键流程或新原型默认实际检索并打开相似产品的一手材料，研究用户任务、信息架构、交互和视觉表达；不能以“没有时效性事实”跳过。已有可靠研究可以复用并说明适用范围。联网或研究工具不可用时，读取随包内置规范并按任务协议记录 `bundled` 来源、版本、摘要与限制，继续不依赖实时资料的设计；不能伪装成已完成当前竞品研究。用户明确要求的实时研究仍保留未完成项。用户明确离线、或只改已有范围内的局部内容时，也可引用真实指令或项目材料记录对应例外。

生成原型前读取 `prototype-plan` 及其 `design-style.md`，新设计或视觉重做时读取 [设计研究与资产复用](references/design-reuse.md)，按目标读取 `platform-web.md`／`platform-mobile.md`，交付前读 `visual-review.md`。这些正文随程序打包，`method_read` 不依赖网络；运行时缺失时先读随 Skill 携带的 [简版设计基线](references/design-baseline.md)。实际研究相关产品与界面，自主选择适合任务的主体系，发现并复用真实组件／Token，先看代表页面再完成全部范围；不能只换配色或列外部链接。研究与综合检查点在批量制作前完成，Studio 报错按 schema 修正，不绕过任务记录宣称交付。生成 PRD 时读取 `spec-plan`，先定义可观察验收，再实现和验证。结构门禁、浏览器行为、视觉审阅分别提供证据；内部追溯 ID 留在元数据中。

原型统一使用 [PM Studio 内置画布](references/canvas.md)，运行项目内程序的 `canvas <原型目录>` 命令。单页、总览、演示、试用与交互预览共用同一份源码。接续原型时，用 `design_snapshot` 读取待处理反馈与资源范围。用户打开画布时，实际绘制通过 `design_generation` 报告各批写入与终态，规则见 [绘制实时反馈](references/canvas.md#canvas-generation)。画布由 PM Studio 自带实现承载，不接入外部设计台或远程画布。

未指定终端时默认桌面 Web、1920×1080 CSS px；只有明确要求其他桌面尺寸、H5、小程序或 App 时才增加对应适配。登记与验收前读 [业务契约与可复算验收](references/verification.md)，使用随包执行器采集原始观察，不手填成功结论。

原型规模按角色、需求、流程和信息架构推导，不预设页数；必要页面随需求增加。重做时重新评估旧页面划分，不把旧产物页数当成本轮约束。先检查代表页面后继续完成全部约定范围，具体规划与验收遵循任务协议。

画布型原型默认保留单页设计，并在完成后汇集到同一整体总览画布；后续修改同步更新总览。执行与交付核对见 [画布交付规则](references/workflow.md#canvas-delivery)，不需要用户每次另行提出。

研讨时给出可讨论的具体业务内容和建议，集中确认影响方向的问题。直接交付时按用户已授权范围采用合理假设，保存决定及依据，完成对应产物与检查。后续变更从已有任务、来源和产物接续。

## 使用边界

- Skill 目录中的相对链接均相对于本文件或对应参考文件。安装后可独立读取，运行方法由程序提供。
- 核对实际可调用的文件、命令、MCP、搜索和浏览器能力。DeepSeek 等模型的工具执行由宿主提供。
- 宿主只能对话时，可读取本 Skill 和参考材料进行研讨并输出建议，明确文件持久化及执行状态。具备工具的宿主继续完成保存、调用和验证。
- 写入使用当前修订和稳定操作 ID。返回提交回执后读取最新状态，恢复或换宿主时重新读取上下文。
- 产物完成依据实际检查。浏览器、搜索或模型调用不可用时记录具体限制和剩余工作。
- 原生 Hook 尚未加载的会话，完成前运行 `node "<产品目录>/.pm-studio/runtime/hook.mjs" --root "<产品目录>" --binary "<程序绝对路径>" --host cli --task "<任务 ID>"`。只有退出码 0 且 `passed: true` 才可报告该任务检查通过。宿主 Hook 不替代 `task_finish`。
