# prototype-plan

保留设计来源、业务内容与检查。

## 适用与输入

根据用户目标由 method_search 发现。输入为当前 TaskContract、相关 ContextBundle、已有产物和宿主实际可用能力。知识来源需要保留稳定 ID。

## 业务步骤

先写清一个用户当下要做的决定，带入有难度的真实内容试排。需要比较时让候选共享同一尺度，需要跟踪时让对象与状态持续可见。把代表页实际打开，核对不点击时能知道什么、第一步怎么做、错误后能否接着做。将关键值和反例写进已有用例，随包检查器能固定时钟、观察控件并按步骤截图。先看图改正妨碍判断的地方，再扩展到其余页面。

原型统一使用 PM Studio 内置画布，读取 canvas.md，运行 `pm-studio canvas <原型目录>`。用同一份源码承载单页、整体总览和真实交互。为每套原型建立独立目录，验收材料放在目录外。接续时用 `design_snapshot` 检查当前画板、资源和待处理反馈。

画布型原型按任务协议默认交付单页设计与整体总览：单页完成后，在同一原型目录的总览画布汇集本轮全部业务界面和关键状态，保留可编辑画板；以单页为维护原稿，后续修改同步总览。交付前核对覆盖与内容一致，并提供两种入口。总览不增加业务页数，具体排布由内容决定；用户明确的其他组织方式优先。

1. 本地读取 design-style.md；新设计或视觉重做读取 design-reuse.md，实际研究相关产品和界面，自主选择主体系，发现并复用真实组件与 Token，完成研究和综合检查点后批量制作。默认桌面 Web、1920×1080，不自动增加手机适配。Web 读 platform-web.md；只有明确要求 H5／小程序／App 时按目标读 platform-mobile.md，交付前读 visual-review.md。这些规范和改编的第三方方法随程序分发，不以联网为前提。结合已有设计、用户要求及可获得的相似产品研究确定核心任务、产品分区和设计取舍；联网失败用协议规定的 bundled 来源继续，不把模型记忆当已访问参考。
2. 按角色、需求、完整流程与信息架构推导页面和状态，不预设页数或沿用旧原型数量；随需要增加、拆分或合并，记录需求对应关系和划分理由。制定 PrototypePlan：design_basis 写上述依据、平台、方向、参考采用及不采用项、限制；design_refs 关联实际读取的来源；tokens 落到实际样式，pages 按任务选择 audience、layout；state_model 说明对象、权限与状态。新产品先检查代表页面，再完成约定范围内全部页面；已有局部改动复用已定方向。字段格式、无依据的旧目标修订及分批交付遵循任务协议。
3. 定义 journeys，以同一 object、明确 actor 和 precondition 经过各页 action/state 到达 outcome。所有承诺交付的动作与状态纳入旅程；包含关键异常。角色切换需显式操作，不能点击页面就偷偷更换身份；创建后返回、筛选后明细与统计必须一致。
4. 已有项目沿用框架和组件。Demo 可用本地模拟数据，但必须明确模拟范围，并让状态在约定的跳转／刷新范围内连续。沿用 PRD 的 rule_contract，不独立缩减或改写规则。共享业务对象、状态迁移和权限逻辑驱动所有页面，参数表、请求示例和模拟接口共用定义；区分沙箱与生产演示计量。用户当前选择的身份、凭据、环境与对象必须传入执行逻辑；不能回退到首个有效对象而掩盖无效输入。输入范围、格式、到期与恢复条件真正参与校验，导出产生可读取文件，密钥／鉴权等示例逻辑自洽；不以固定 toast 伪装实现。
5. 页面根用 data-trace-page，业务内容用 data-trace-ref；追溯 ID 留在元数据，不出现在面向最终用户的主界面。公开门户、文档阅读、管理列表、配置表单按任务组织，不能把全部页面做成同一套卡片加表格。画布原型的可编辑性提示（非硬性要求）：可多考虑真实 HTML 文本与控件，图片、canvas 或伪元素承载主要内容会更难编辑；可留意可见元素能否在内置画布中选中、移动、改样式和删除，纯文本可改字。脚本循环或拼接字符串生成的内容可回写性较弱，可考虑静态 HTML 或稳定 DOM 层级与选择器。是否调整由任务目标和取舍决定。交付前可用随包 verify-editability.mjs 查看真实浏览器的可编辑性统计和 findings 提醒。
6. 生成前定义 business_rules、带 assertions 的 verification_cases 和可执行 steps，产物落盘后通过 artifact_register 登记；再使用随 Skill 分发的 verify-browser.mjs 或等价宿主执行器运行真实浏览器：整条旅程与非法输入、返回／刷新、角色边界；逐页键盘／焦点和可访问性；仅按已登记目标视口做布局测量和截图审阅。比较明确预期与实际结果，禁止 every(Boolean) 或固定 passed；视觉不能仅靠背景色／导航 CSS 通过。
7. artifact_register 登记 plan、用例、输入摘要、supporting_files 和 prototype_pages。Scaffold 运行后导出路由 DOM，Pencil 使用可检查 HTML 导出并绑定设计文件。artifact_check 提交协议规定的逐项 JSON 执行证据及截图／日志。缺少真实执行时记录 unavailable，不声称高保真或已完成；修改产物后重新登记和检查。

## 参考材料

需要具体公式、字段或示例时，使用 method_read 的 reference 参数读取下列材料。参考原文中的 V1 调度、固定交付集合和路径约定属于历史版本。当前任务采用 TaskContract、NextAction 和本方法的步骤。

- `v1-source.md`。V1 业务原文与历史流程。当前执行协议在 method.md 中。
- `design-style.md`。生成原型前必读：当前版本的设计依据、页面布局和视觉审阅协议。
- `design-reuse.md`。新设计或视觉重做时读取：产品研究、设计体系选用、代码组件与真实资产复用和代表页面对照修正，模型按任务自主选择。
- `platform-web.md`。Web 内置规范与典型页面布局，无网络也可执行。
- `platform-mobile.md`。H5、小程序、iOS 与 Android 的内置设计及验证约束，按目标平台读取。
- `visual-review.md`。交付前必读：方向、实际画面、具体缺陷、修正与复验。
- `canvas.md`。默认画布命令、状态声明、编辑与版本、反馈读取及交付复核。
- `third-party-skills.md`。第三方方法固定来源、许可和接入边界；完整许可另列于本方法参考目录。
- `prototype-templates.md`。业务结构、字段或示例参考 prototype-templates
- `sketch-prototype-example.md`。业务结构、字段或示例参考 sketch-prototype-example
- `technical-design.md`。业务结构、字段或示例参考 technical-design
- `v1-pinned.md`。V1 历史约束的迁移依据

## 结果与持续更新

分析结果通过 StageResult 保存。综合阶段填写 Assessment，结论关联 source_refs，阻塞问题列入 unresolved。长期决定保存采纳依据，默认取舍以假设记录。产物登记输入摘要，逐条验收引用真实证据，task_finish 检查通过后结束。下一轮从当前修订继续。

## 来源

升级自 `V1:skills/visualization/pm-sketch/SKILL.md@4e87e95`。本目录保留原始参考供业务核对，方法通过 MCP 按需读取。

2.2 的设计流程选择性改编 Anthropic frontend-design、Impeccable、UI UX Pro Max 和 Vercel Web Interface Guidelines；固定修订、修改范围及完整许可见 third-party-skills.md。平台基线直接核对官方文档，执行不需要在线下载第三方 Skill。
