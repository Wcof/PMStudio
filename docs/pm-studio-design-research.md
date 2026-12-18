# PM Studio 跨平台设计与第三方 Skill 采用研究

研究日期：2026-12-04。范围以 Web 为主，覆盖 H5、微信小程序及 iOS／Android App；其他小程序宿主需另核对其官方规范。本轮采用方式是将适用方法改编为 PM Studio 的按需参考，保留来源和许可，不安装第三方运行程序、浏览器扩展、Hook 或全局 Skill。

## 结论与模块归属

2026-12-12 增补的执行入口是 [设计研究与资产复用](../.agents/skills/pm-studio/references/design-reuse.md)。它随前置 Skill 分发并嵌入 `prototype-plan`，连接实际产品／画面研究、主体系自主选择、真实组件与 Token、代表页面对照修正和全量视觉证据；原有第三方方法与许可继续复用。

设计质量需要三种不同的依据：真实同类产品解决什么任务、平台规定如何操作、品牌与视觉如何表达。设计 Skill 可改善推理和审阅，但不能替代这些依据，也不能替代实际渲染验收。

- M3 研究同类产品，区分功能、视觉与平台依据，保存具体观察及采用理由。
- M4 的 `prototype-plan` 负责设计方向、平台约束、代表页面、完整原型和视觉复审。正文通过现有 `method_read` 按需读取，继续使用现有 PrototypePlan 和验证接口。
- M2 将设计方向与视觉用例纳入任务，M5 保存认可的设计决定与反对理由，M6 匹配搜索、浏览器、设计及平台工具。
- 同一产品可以有发现、阅读、操作等不同页面任务。品牌统一不等于统一套卡片；Web、H5、小程序和原生 App 的共享内容与平台差异分别说明。

## 第三方 Skill 比较与采用决定

以下是直接阅读的仓库原文，不是排行榜或真实模型效果排名。固定修订、原始文件及许可见 [第三方来源与许可](../methods/prototype-plan/references/third-party-skills.md)。

| 项目 | 核验到的能力 | 本项目采用方式 | 限制与不采用部分 |
| --- | --- | --- | --- |
| Anthropic `frontend-design` | 从产品主题与真实内容形成视觉方向；先计划、核对 brief，再制作与截图自评 | 改编为设计方向记录、代表页面和针对任务的表达 | 不把独特性当管理界面的首要目标；不照搬默认风格禁令、强制确认或固定配色数量 |
| Impeccable | 分操作型与阅读型界面；有 critique、adapt、排版和布局参考 | 改编页面任务分流、具体缺陷评审、适配与复验方法 | 不引入其引擎、扩展、Hook、生图与上下文文件系统；不强制每次做多个方案或评分达标 |
| UI UX Pro Max | 本地风格／配色／排版／UX 查询；依据产品和已知技术栈选择；主设计规范与页面覆盖 | 借鉴统一基础规范加局部例外、先验证推荐适用性 | 查询库不是实时竞品研究；不引入整套 CSV、检索脚本，不默认框架，不直接把推荐数字当标准 |
| Vercel `web-design-guidelines` | 读取固定版本界面规则，定位文件与行号问题 | 改编其上游 MIT 规则中的语义、焦点、表单、内容与布局审查 | 源码审查不能证明视觉好看；不照搬英文大小写、所有状态写入 URL、固定列表虚拟化阈值等规则 |
| Expo 官方 Skills | `expo-native-ui`、`expo-design-system`、`expo-web-to-native` 覆盖原生组件、平台差异、键盘及任务实测 | 在项目已使用 Expo／React Native 时作为可选专用能力 | 不是通用 Web 设计 Skill；版本相关 API 需按项目 SDK 核验，不将其依赖偏好注入其他栈；本轮不复制其代码 |
| `ehmo/platform-design-skills` | 分 Web、iOS、Android 等平台整理规则，有官方与辅助来源区分 | 保留为平台检查候选，关键要求回到官方原文核验 | 是社区整理，不是 Apple／Google 官方 Skill；未引入其全文和第三方汇编 PDF |
| shadcn 官方 `shadcn` Skill | 识别项目组件配置，查询与组合组件，包含项目样式约定 | 仅已有 shadcn 项目按需使用 | 组件实施方法不能独立决定产品视觉方向；本轮未安装或移植其实现 |

实际阅读来源包括 [Anthropic 固定正文](https://github.com/anthropics/skills/blob/6e83444ffacecd38b93d1be8381967de84a427f6/skills/frontend-design/SKILL.md)、[Impeccable 固定正文](https://github.com/pbakaus/impeccable/blob/63469aab280ac4e0829ef97f85f7a224c85569ca/workspace/custom-skills/impeccable/SKILL.md)、[UI UX Pro Max 固定正文](https://github.com/nextlevelbuilder/ui-ux-pro-max-skill/blob/b37ebc7a00bbc9052216b908d6e6c12e869bc9c2/.claude/skills/ui-ux-pro-max/SKILL.md)、[Vercel 固定正文](https://github.com/vercel-labs/agent-skills/blob/5a37a6329fbad3666c3207392a6a7c0110e92efb/skills/web-design-guidelines/SKILL.md)、[Expo 固定目录](https://github.com/expo/skills/tree/1223b9b2e3e2081f6728369472601990515d9c58/plugins/expo/skills)、[社区平台规则](https://github.com/ehmo/platform-design-skills/tree/38dad6e1e3c7f0c430a87903b3237f52922e0f4c)、[shadcn 官方说明](https://ui.shadcn.com/docs/skills)。

## 各平台的推荐组合

以下为依据目标作出的选型建议，不代表已安装对应依赖。优先复用已有品牌、组件与框架；新项目根据用户任务选择一个基础体系。跨端共享品牌语义和业务状态，组件实现与导航遵守目标平台。

| 目标 | 推荐研究起点 | 适用判断与采用重点 |
| --- | --- | --- |
| Web 管理台、开放平台控制台 | [Ant Design](https://ant.design/docs/spec/introduce)、[TDesign](https://tdesign.tencent.com/) | Ant Design 明确面向企业产品，有导航、数据录入、展示与反馈模式。TDesign 可作为已有腾讯体系或多端产品的候选；组件选择仍需核对项目框架 |
| Web 开发工具、内容产品与品牌门户 | 真实同类产品 + Anthropic／Impeccable 的任务分流；已有 shadcn 项目复用其组件 | 分开设计能力发现、阅读文档和资源管理；组件库不能代替信息架构和品牌方向 |
| 企业协作、多平台产品 | [Fluent 2](https://fluent2.microsoft.design/) | 官网提供 Web、iOS、Android、Windows 组件入口；适合相应生态的参考，不统一移植桌面窗口样式 |
| 数据与企业工作流 | [Carbon](https://carbondesignsystem.com/guidelines/content/overview/) | 信息层级、内容、表单、数据表与状态模式可作参考；IBM 品牌与文案习惯不自动成为本项目规则 |
| React H5 | [Ant Design Mobile](https://github.com/ant-design/ant-design-mobile) | 移动 Web 组件、主题变量与触控体验；不等同原生 App 或微信小程序组件 |
| Vue H5 | [TDesign Mobile Vue](https://github.com/Tencent/tdesign-mobile-vue)、[Vant](https://github.com/youzan/vant) | 按已有栈、品牌和组件覆盖选择；真实手机浏览器／WebView 的键盘、返回和安全区必须另测 |
| 微信小程序 | [微信设计指南](https://developers.weixin.qq.com/miniprogram/design/)、[TDesign 小程序](https://github.com/Tencent/tdesign-miniprogram)、[WeUI](https://github.com/Tencent/weui) | 官方菜单预留、导航返回、减少输入、局部反馈与异常恢复；TDesign 是小程序组件实现，WeUI 是微信一致性设计参考，不能把 H5 包直接当小程序组件 |
| iOS App | [Apple HIG 布局](https://developer.apple.com/design/human-interface-guidelines/layout)、[可访问性](https://developer.apple.com/design/human-interface-guidelines/accessibility) | 原生导航、安全区、动态文字和系统状态；已有 Expo 才加载 Expo 专用 Skill |
| Android App | [Android 自适应布局](https://developer.android.com/develop/ui/compose/layouts/adaptive)、[可访问性](https://developer.android.com/develop/ui/compose/accessibility/api-defaults) | 按可用窗口空间与输入能力适配，采用 Material／原生交互；验证返回、键盘、触控及大屏 |

## 约束如何落地

设计入口为 [design-style.md](../methods/prototype-plan/references/design-style.md)，按目标读取 [Web 约束](../methods/prototype-plan/references/platform-web.md) 或 [移动端约束](../methods/prototype-plan/references/platform-mobile.md)，交付前读取 [视觉复审](../methods/prototype-plan/references/visual-review.md)。

1. 记录任务、平台、参考观察、采用与不采用项，形成设计方向。视觉研究需实际查看画面，文本资料只证明规则或功能事实。
2. 用已有 `design_basis`、`design_refs`、`tokens`、页面 `audience/layout` 保存方向与约束，不引入未经实现的新 API 字段。详细设计说明可作为产物的 `supporting_files`，参与摘要失效。
3. 新产品先检查能代表不同布局的页面，再展开其余页面。直接交付路径可自主选方向；已有局部修改复用基线，不强制增加方案选择和审批。
4. 原型用例同时覆盖任务成功、平台可用性、设计方向符合情况。报告包含对象、视口、观察、缺陷、修正和复验；用户认可单独记录，不由模型代填。

### 离线使用的两层交付

用户补充的离线要求已落实为正文和运行协议。前置 Skill 自带 `references/design-baseline.md`，即使运行时尚未安装，也能读取具体规则并开始设计。运行时把完整平台规范、视觉复审和许可编译进程序，`method_read` 不下载外部文件；网址仅用于溯源和后续更新。

研究门禁增加 `bundled` 模式。宿主将实际读取的全文保存为来源，同时记录方法 ID、版本、参考名和摘要，并填写本次采用取舍与研究限制。M3 复用 M6 的内置目录只读接口校验这些内容，M2 跟踪来源变化并要求原型关联实际比较来源。伪造摘要、替换正文、旧版本或未应用依据不能通过。它允许继续不依赖实时事实的设计，不将当前竞品研究或用户明确要求的实时核验记为完成。

需特别纠正的规则冲突：

- WCAG 2.2 AA 的目标尺寸条款是 24×24 CSS px 或满足所列例外，不是所有 Web 控件必须 44 px。PM Studio 对触屏主要操作推荐 44×44 CSS px，属于项目舒适度目标。
- 本次读取的 Apple 可访问性表格区分 iOS 默认控件尺寸 44×44 pt 与最小 28×28 pt。不能继续把旧 Skill 的“44 pt 是唯一官方最小值”当事实。
- Android 的 48 dp、iOS 的 pt、Web 的 CSS px、小程序的 rpx 不可直接互换。平台基线与实际触达范围分别核对。
- 中文字体需要检查真实中文、标点与混排。英文字符行长与字体配对不能直接套到中文界面。
- 官方规则、用户品牌、行业观察与模型建议分别记录；不将“禁止渐变”“禁止某字体”“每页都要强烈视觉符号”设为所有产品的硬门禁。

## 许可与接入边界

本轮采用 Anthropic、Impeccable 的 Apache-2.0 方法和 UI UX Pro Max、Vercel 上游的 MIT 方法。改编文件标注来源与修改范围，完整许可随 `prototype-plan` 参考打包。Impeccable 的原生平台衍生内容、字体、扩展和 consent 引擎未移植；其 NOTICE 的不相关条目不据此引入其他许可资产。Expo 与社区平台 Skill 仅作候选来源，不复制其代码或 PDF。

后续若实际引入外部 Skill 程序，先核对固定修订、完整相对引用、脚本副作用、下载来源、所需宿主与平台、许可和验证命令，再按现有 `capability_match/setup_plans` 接入。方法正文不自授权安装、全局配置或外部写入。当前集成不增加运行时依赖。

## 研究与验证边界

### 2026-12-12：组件资产与研究执行补查

本次网页搜索／打开工具未返回可引用正文，改用只读 HTTPS 请求直接读取一手原文，均返回 200；没有将空搜索结果当证据。固定 UI UX Pro Max 正文与 MIT 许可重新核对，确认其按产品查询设计方向、主规范加页面覆盖、实际结果与 Token 输出的机制；本次只改编选用方法，不移植数据库、脚本或推荐数值。

| 直接读取的一手来源 | 得到的事实与采用 | 边界 |
| --- | --- | --- |
| [Ant Design 设计说明](https://ant.design/docs/spec/introduce) | 面向企业产品抽象组件和页面，适合作为密集工作流候选 | 适用性判断不等于所有产品固定使用该体系 |
| [shadcn 官方 Skill](https://ui.shadcn.com/docs/skills)、[Blocks](https://ui.shadcn.com/blocks/dashboard) | 先读取项目配置并发现组件，再组合真实组件；Blocks 提供组合代码 | 代码资产需在实际栈中核对，不能自动成为可编辑画布组件，未实际安装或迁移框架 |

本次修复不以复刻外部品牌或保证“达到 Figma”作为机器通过条件；目标是研究有具体观察、选择有任务理由、资产确实使用、实际画面能发现并修正问题。真实模型执行与审美效果继续单独验收。

已读取上述 Skill 原文、采用文件的许可、官方设计文档和组件仓库说明；没有将其演示程序全部运行，不能据此声称某 Skill 产出效果排名第一。GitHub API 受限流，固定修订由浅克隆 HEAD 或 GitHub 页面 `currentOid` 核对，正文从固定修订获取。Vercel 规则还校验了 Skill 声明的 SHA-256。TDesign 页面和 Apple 入口是动态页面，分别改读官方仓库说明与 Apple 文档 JSON，未把页面壳当完整内容。原始访问记录保存在本轮 `.tmp/design-constraints-research/`，交付不依赖临时文件。

本轮完成 Rust 1.89 格式、全目标编译、Clippy、51 项 Rust 行为测试及 Cargo package 验证编译；安装回归确认简版基线随独立 Skill 副本同步，旧 2.1 程序在配置写入前被拒绝。原有 Python 35 项和 179 项 eval 结构检查通过，后者不代表模型效果。

实际将程序与离线协议测试复制到隔离目录，使用 macOS 沙箱禁止网络及读取仓库。先用网络绑定和源码读取探针确认拒绝生效，再从程序读取 9 份规范／来源／许可，全文与摘要一致；离线综合、原型关联、拒绝伪造及来源变动失效回归通过。4 份许可证与获取的原文逐字节一致，246 个相对链接、分发包内容、Skill 格式及 Markdown／HTML 设计摘要通过。可复核日志位于 `.tmp/design-constraints-research/`，运行和使用不依赖该目录。

同基线 RQG normal/generic 最终 verify 为 REJECT（退出码 1），C/E/W/I=0/38/8/97，新增普通质量债务为 0；16 项语义候选已完成裁决。既有 QG240 测试协议阻断和真实效果验收缺口未被豁免。真实模型重新生成的 Web 产品视觉效果，以及 H5／小程序／App 的实际运行验收仍需分别完成；自动化不能独立判定主观审美。研究结束时 `plan` 仍为 2.1，本地 2.2 尚未提交或推送；后续安装与体验状态见 [ROADMAP](../ROADMAP.md)。
