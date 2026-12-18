# 业务契约与可复算验收

登记前读取本文件。字段以当前 `artifact_register` schema 为准；本协议适用 manifest 3、执行报告 2。旧报告可读，但需要真实复核后重新登记，不能修改版本号继承通过。

## 范围与规则

未指定平台时采用桌面 Web，默认 `viewports` 为 `[{"id":"desktop","width":1920,"height":1080,"source_ref":null}]`，单位为 CSS px。不自动制作移动导航或增加 390 px 验收。用户明确要求其他桌面尺寸、H5、小程序或 App 时，登记实际目标尺寸，`source_ref` 引用对应用户指令或项目规范。原生能力仍需原生环境核验。

文档与原型的 `business_rules` 逐条记录：`id`、`source_refs`、`decision`、`status`（`decided` 或有依据的 `assumed`）、`actor`、`precondition`、`effect`、`failure`、`success_case`、`failure_case`。`unresolved` 不允许作为完成的交付规则。条件分支应有触发条件；“停止或降级”没有条件不能当决定。确实没有拒绝分支的只读规则可令 `failure_case:null` 并填写 `no_failure_reason`；权限、状态迁移、必填参数和数据变更不能借此略过负例。正反用例分别引用 `rule:<id>`，原型对应 `browser_interaction`，PRD 对应 `business_review`。

从需求核对规则清单，再由规则推导页面动作和状态。不能为了通过门禁省略规则或删除负例。PRD、原型、示例和验证使用相同业务定义：角色及对象 ID、状态迁移、允许操作、scope、环境与计量口径。生产模拟调用应产生本地日志和计量；沙箱是否计费单独决定。不要求生产后端。

## 从用户动作确定观察

将页面初始可见的业务文案放进 `required_text`。切换角色、打开弹窗或异步加载后才出现的内容，在对应状态执行 `observe` 并断言文案、可见性与操作结果，保留相应旅程和截图。不要为了让结构检查命中而在首屏展示无权限操作。

把需求改写成一个现场可判断的问题。用户在第一屏需要比较什么，哪些信息能直接支持下一步，动作后哪个对象应改变，失败后哪些值必须保持？先用代表状态验证，再扩展其他旅程。例：预约工具在当地 13:15 试订当天 08:00，核对拒绝原因和记录数。仅看到日期下限不足以证明时刻正确。

首个 `open` 可填写 `fixed_time_ms`（Unix 毫秒）和 `timezone_id`（如 `Asia/Shanghai`），在页面脚本启动前设置，作用域为单条用例。固定时钟与 `advance_time` 分开使用。单元素 `observe` 可读 `in_viewport`、`enabled`、`focused` 和 `value`。首屏判断以当前视口完整容纳可见元素为准，不证明未被遮挡。需要看图时设 `screenshot:true`，执行器附上该步的视口截图，复审后引用原文件。截图与布局、视觉声明的 CSS 尺寸保持一致。

## 断言与观察

登记规则前先保存 `rule_contract` JSON 文件到 artifacts 目录，内容为规则对象数组，字段等于 `business_rules` 去掉 `success_case/failure_case/no_failure_reason`。文档和对应原型登记同一路径；核心自动纳入文件摘要，要求完整 ID 集合和定义逐字段一致，各产物只另行绑定自己的用例。同一任务同时交付文档和原型时，原型采用其中一份文档的规则文件；局部任务先明确本轮范围。修改规则后关联产物重新登记和验证。PRD 正文引用该文件并按相同定义展开。机器可检查显式清单的一致性，无法证明模型没有从原始需求中漏提规则。

业务审阅回看需求、主流程、异常表、规则表和示例，核对它们与规则文件是否一致。`business_review` 的观察必须包含 `citations:[{path,quote}]` 与非空 `rationale`，引用已登记文件的真实原文并解释核对结果。核心验证引文存在及文件摘要，解释是否正确仍由审阅者负责。业务用例至少有一条断言读取具体值（状态码、ID、数值或正文等），不能只有 `completed:true`、`status403:true`；同一路径与自身比较无效。

`browser_interaction` 必须登记可执行 `steps`（从 open 开始，含 observe/download/request_example），断言引用这些步骤采集的观察。执行器将实际完成的步骤按序保存到 `observations._execution`；核心比较登记步骤与执行记录，错误和执行中断不能报通过。其他执行器遵循相同协议，不能先算布尔结论再手写观察。

每条 `verification_cases` 保留 `id/check/procedure/covers`，新增 `assertions`；`expected` 是所有断言 ID 到 `true` 的对象。例如：

```json
{
  "id":"application-roundtrip",
  "check":"browser_interaction",
  "procedure":"创建应用后，沿 UI 返回列表并刷新，核对同一个应用",
  "covers":["rule:application-create","journey:onboarding"],
  "expected":{"visible":true,"same-id":true},
  "assertions":[
    {"id":"visible","pointer":"/returned/visible","operator":"equal","operand":{"kind":"literal","value":true}},
    {"id":"same-id","pointer":"/returned/attributes/data-app-id","operator":"equal","operand":{"kind":"observation","pointer":"/created/attributes/data-app-id"}}
  ],
  "steps":[
    {"action":"open","page":"apps"},
    {"action":"fill","selector":"#name","value":"验收应用"},
    {"action":"click","selector":"#create"},
    {"action":"observe","id":"created","selector":"#application","storage_key":null},
    {"action":"reload"},
    {"action":"observe","id":"returned","selector":"#application","storage_key":null}
  ]
}
```

`pointer` 按 JSON Pointer 读取原始观察；`operand` 为 `literal/value` 或 `observation/pointer`。支持 `equal`、`not_equal`、`contains`、`at_least`、`at_most`；缺路径、非法类型都是失败。相同对象核对稳定 ID，计量读取前后数值，不能只比较提示或名称。计量精确增量可分别记录已知初始计数和预期最终计数，或同时核对新增日志的应用 ID、状态和数量。时间、随机 ID 不应写死为前次演示值。

每条结果的 `evidence[0]` 指向独立观察 JSON：

```json
{
  "schema_version":1,
  "target_digest":"登记返回的摘要",
  "verification_digest":"登记返回的验收契约摘要",
  "executor":"实际执行者",
  "case_id":"application-roundtrip",
  "observations":{
    "created":{"attributes":{"data-app-id":"app_123"}},
    "returned":{"visible":false,"attributes":{"data-app-id":"app_123"}},
    "_execution":[
      {"action":"open","page":"apps"},
      {"action":"fill","selector":"#name","value":"验收应用"},
      {"action":"click","selector":"#create"},
      {"action":"observe","id":"created","selector":"#application","storage_key":null},
      {"action":"reload"},
      {"action":"observe","id":"returned","selector":"#application","storage_key":null}
    ]
  },
  "errors":[],
  "attachments":[]
}
```

执行报告 `schema_version:2`，包含 `target_digest/verification_digest/executor/check/results`。两个摘要直接取自登记结果：前者绑定产物字节，后者绑定规则、用例、计划与来源。验收条件变化后，即使 HTML 未变，也不能重放旧观察。上述用例的 `actual` 必须是 `{"visible":false,"same-id":true}`，报告 `status` 为 `failed`。核心从原始观察重算后比较 actual，不允许抄写 expected。任一日志 errors 非空会使报告失败；未执行的 `observations:null` 对应 `actual:null`，整体 `unavailable`。失败优先于不可用。报告不能引用自身充当观察，附件和观察文件都绑定摘要。完全伪造而自洽的证据不在机器可证明范围内。

## 随包浏览器执行器

静态 HTML 原型优先使用 `scripts/verify-browser.mjs`，复用宿主或项目已有 Playwright 与浏览器。缺失时明确报告，可在已授权项目内安装；不安装全局依赖。执行器仅启动临时本地服务，使用独立浏览器存储，网络请求限制在已登记文件集合。运行期间产物变动会拒绝结果。每次使用新的证据目录，不覆盖前次失败记录。

```sh
node "<Skill目录>/scripts/verify-browser.mjs" --root "<产品目录>" --manifest "pm/manifests/prototype.json" --output "pm/artifacts/check-run" --check browser_interaction
```

可选 `--playwright "<Playwright模块绝对路径>"`、`--channel chrome`。生成 `submission.json`，由 Agent 通过正常写入封套提交 `artifact_check`；脚本不改任务状态。退出 0 为登记断言通过，1 为观察到失败，2 为环境或协议错误。`visual` 和文档业务判断不能由此脚本自动批准。

检查失败时，先按返回的 `failures` 定位用例、断言、观察指针和证据文件。`errors` 只记录执行异常，空数组仍可能有断言不符。按原始规则查看观察、修正产物并重跑原用例。涉及上限时同时试刚好允许和刚好越界的输入。筛选导出时核对实际下载的全部记录及顺序，检查漏项和多余项。

`steps` 支持以下真实 UI 操作，不接受任意 `evaluate` 或直接写存储的步骤：

| action | 字段 | 行为 |
| --- | --- | --- |
| open | page | 打开计划内页面 ID |
| click/check | selector | 点击或勾选 |
| fill/select | selector, value | 填写或选择 |
| press | selector, key | 键盘操作 |
| wait_for | selector | 等待目标可见；异步跳转后等待目标业务内容 |
| reload | 无 | 刷新当前页 |
| advance_time | milliseconds | 推进隔离浏览器时钟，记录推进前后时间；仅验证本地模拟的等待／到期逻辑，不能替代真实服务时间 |
| observe | id, selector, storage_key（可空） | 记录 URL、匹配数量、可见性、文本、属性和指定本地 JSON 状态；只用于本地演示，不读取真实凭据 |
| download | id, selector | 点击并保存实际下载，记录文件名、字节与文本；只变 toast 会超时失败 |
| request_example | id, selector, language | 读取页面上的实际请求示例，采集 method/path/query/headers/body |

`request_example` 支持 `curl`、`python`、`node`／`javascript`。curl/Python 仅解析单次字面量请求，不执行代码或网络；动态表达式和未支持语法明确报错。JavaScript 在空白隔离浏览器中运行实际示例，所有请求被截获并返回模拟响应，不访问真实 API。每个接口、每种交付语言分别检查必填 body/query/path、请求头与 scope；复杂 SDK 示例需使用对应隔离执行器并保存同协议证据。复制反馈不能代替内容验证。

原型额外强制 `layout` 检查。用一个覆盖全部页面的 layout 用例，断言 `/measured` 等于计划的页面×视口数；执行器按登记范围逐页生成 PNG 和 `observations.layout`。核心独立核对 page/viewport 全覆盖、实际尺寸、document_width 及对应截图，不仅相信断言布尔值。默认只测 1920×1080，显式移动要求才增加移动视口。

视觉和业务复审由真实审阅者另行采集观察。`visual` 的独立观察在现有 `observations` 中保存 `visual_reviews`，每项含 `page`、`state`、`viewport`、`screenshot`、`design_ref`、`observation`、`blockers`。页面、状态、视口来自当前 PrototypePlan，`design_ref` 属于 `design_refs`；截图为实际查看的 PNG 文件路径，同时列入观察日志的 `attachments`。`observation` 描述对照已选方向后的具体画面，`blockers` 列出尚未解决的阻断问题，没有时为空数组。执行者沿用日志的 `executor`，说明是模型自评、其他评审者还是用户。

```json
{
  "visual_reviews":[{
    "page":"bookings","state":"有记录","viewport":"desktop",
    "screenshot":"pm/artifacts/review/bookings-ready.png",
    "design_ref":"chosen-design-system",
    "observation":"按已选表格密度核对，状态文字清楚可见，主操作与行操作层级分明；长会议主题完整显示",
    "blockers":[]
  }]
}
```

每个视觉用例通过 `covers` 中的 `page:<id>` 关联所观察页面，整份报告共同覆盖所有页面的已登记状态和目标视口，可拆分多个用例，不以固定截图数量验收；同一截图可以支持其中实际可见的多个状态。保留原断言所需观察和 actual 重算，核心另行检查上述覆盖、来源、附件及 PNG 完整性。布局和视觉截图均须能逐行解码到结束块，单张最多 33,177,600 像素（7680×4320），布局截图尺寸还须与登记视口一致。仅有文件头、截断或损坏的图片不能通过。有未解决的 blocker 时报告失败。未执行时 `observations:null`、`actual:null` 并报告 unavailable。旧观察缺少这些信息时重新查看和提交，不能补写成功结论继承通过。

修正记录保留前次截图、问题与复验说明，最终报告绑定当前产物。机器只能检查证据合同，不能证明截图未伪造、审阅解释正确或审美达到某工具的示例水平。布局通过不等于审美通过，文案命中不等于业务完成。内置画布与 HTML 分别提供实际画面；画布导出失败时尝试已授权浏览器查看／截图，不能用几何数据替代。缺少浏览器、截图或原生环境时保持未验证。

## 必查的业务后果

按当前需求选择相关项，不给所有产品强加开放平台功能：

- 创建后返回／刷新保留同一对象，合法状态下有下一步；旧版本路由不可混入交付集合。
- 状态改变真正影响后续操作；无效、禁用、无权限的输入应被拒绝。角色切换必须显式，越权操作不产生副作用。
- 审核通过、驳回原因、修改重提围绕同一对象；不能只核对队列数量减少。
- 调用、日志、用量、账单与导出遵守同一环境和口径，失败路径也核对计数与数据变化。
- 导航往返覆盖整个产品及关联分区，不能把多个独立通过的页面报告当整体闭环。

当需求涉及以下能力时，从其规则派生用例：同一应用下选择两个不同权限／状态的密钥，验证选择确实传入调用；访客和非运营角色尝试数据变更且核对零副作用；密钥提示关闭／刷新后明文不可见；轮换在宽限期内、到期边界和到期后分别调用；参数格式、范围、资源不存在、幂等键同参重放和异参冲突；限流等待后恢复；失败响应与日志比较同一个 request_id。不能用空字段测试代替格式／范围测试，也不能用“触发 429”代替“恢复成功”。只实现本地模拟不豁免这些已承诺规则。
