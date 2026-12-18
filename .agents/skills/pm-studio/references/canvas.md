# PM Studio 内置画布

原型统一使用内置画布。安装后从项目根运行以下命令，替换最后的相对路径。工作台仅在本机开放，默认打开浏览器，自动化环境加 `--no-open` 从首行 JSON 读取 `canvas` 与 `preview`。关闭前台进程会释放端口，重开使用相同命令。无需插件或云账号。

```sh
.pm-studio/runtime/bin/pm-studio canvas pm/artifacts/prototype
.pm-studio/runtime/bin/pm-studio canvas pm/artifacts/prototype --feedback
.pm-studio/runtime/bin/pm-studio call design_snapshot --input '{"directory":"pm/artifacts/prototype"}'
```

只选择项目内专用的可信原型目录，放入可直接运行的 HTML、样式、脚本和本地资源。服务会执行其中的页面脚本，禁止把含有私密数据、依赖目录或符号链接的工程根目录当作画布。默认收录顶层 HTML 文件，每个页面一个 1920×1080 桌面画板。页面清单可选，放在原型目录的 `canvas.json` 中。多状态用稳定的英文标识，页面自行读取查询参数 `state` 初始化真实场景。独立预览也应能进入这些状态。仅按用户要求增加其他视口。

```json
{
  "version": 1,
  "title": "会议室预约",
  "pages": [
    {
      "file": "index.html",
      "group": "会议室预约",
      "states": {"schedule":"日程","create":"新建预约"}
    }
  ],
  "links": [["index.html?state=schedule", "index.html?state=create"]]
}
```

页面可选 `title`、`size`（如 `[390,844]`）和 `group`。`group` 决定画布左侧的分组名称，同一页面的状态归入同一分组；未填写时归入「画板」。链接两端使用页面相对文件名和可选状态参数。未列出的顶层 HTML 也会展示。

## 操作与保存

双击项目卡片，切换到「原型」即可查看所有画板。每个原型目录有独立的总览，可用目录选择器定位。没有保存过布局时，画板随可用空间自动排列。单击选中，双击或选中后按 Enter 进入单页编辑。点击「返回总览」可回到原来的位置和缩放比例。切换项目前请保存或取消修改。只有一份 HTML 且没有声明其他状态时，总览只显示一张画板。

通过命令独立打开时，左侧显示分组和画板列表，右侧是放置全部画板的大画布。在画布上拖动画板调整位置和先后排布，拖动会保存到当前项目的布局；按 Shift 框选多个画板，滚轮缩放，空格拖动平移。点击左侧画板或画布中的画板可选中并聚焦，双击画板（或左侧画板项）进入单页编辑，默认选中「编辑」。切到「交互」操作原型按钮和表单。按 ⌘ K 或 Ctrl K 搜索命令与画板。演示时使用底部按钮切换或退出。「试用」在演示旁边，把当前画板按原稿 HTML 直接打开成整窗页面：可像真实用户一样点击、输入和跳转链接，不按画板顺序翻页；底部可「重新开始」或「退出试用」。它不另做一份页面，与总览、单页、演示共用同一份 HTML、CSS、脚本和预览地址，画布编辑与覆盖项直接生效。总览、单页、演示和试用保留当前页面实例，重新载入或保存原稿会重新渲染页面。

- 左侧「全部画板」旁的「新增画板」可新建一份顶层空白 HTML 原稿（填写画板名称、宽度和高度，默认 1920×1080），创建后直接进入单页编辑，可用「矩形」「文字」等工具手动画。新画板与其余画板同源，自动参与总览、演示、试用、导出和 `design_snapshot`。
- 拖动元素调整位置，拖动选框 8 个控制点改大小（四角等比，四边单向）。拖动时与同级元素的边缘或中线对齐会显示粉色参考线并自动吸附。选中后方向键移动 1 像素，按住 Shift 移动 10 像素，Delete 删除。右侧可以输入 X、Y、宽度和高度，使用原画板的 CSS 像素。
- 单页编辑工具栏提供「矩形」「文字」绘制工具：选工具后在画布拖出边界，单击创建默认大小；文字元素创建后直接进入输入。新元素写入原稿并自动选中，可继续改字、拖动或调整样式，也可用撤销恢复。
- 单页编辑左侧常驻「图层」悬浮窗，按缩进列出当前画板的元素层级（标签和文字名）；点击图层可选中对应元素，悬停可预览位置。「图层」工具按钮和悬浮窗关闭按钮可收起或再次展开。选中元素后可「复制元素」或按 Ctrl/Command+D 复制一个偏移 16px 的副本，副本会自动选中。
- 双击纯文本就地改字，按 Enter 结束输入。文字、颜色、字号、不透明度、旋转和间距也可以在右侧修改。调整共享源码会影响所有引用它的状态。
- 元素修改无需手动保存：改字、拖动、改尺寸和右侧属性都会在短暂停顿后自动写入原稿并刷新选择。改完一个元素可以直接点下一个元素，当前修改会先自动保存再切换。
- 原稿在画布外被改动时（例如 Agent 通过工具写文件），画布轮询发现文件摘要变化后会给对应画板一次短暂的暖色描边和柔光，提示「这块刚更新」；约 2.4 秒自动消失，用户开始操作则立即消失。它只标记变化的文件，不声称定位到具体元素，也不进入导出与交付摘要。画布内自己发起的新增元素仍由自动选中来指示。
- 保存失败时不会锁死：提示会给出具体原因，可按 Ctrl/Command+Z 撤回未保存的修改；切换画板或视图会弹出「未保存的修改」确认，可继续编辑，或选择「不保存，撤回并离开」。
- 可写回唯一定位的静态 HTML，以及内嵌脚本里独立一行、用单引号追加的固定 HTML 片段。脚本生成的节点使用稳定路径选择器写入 `data-pm-overrides` 样式块，同样可拖动、缩放、改样式，并可用 `display:none` 覆盖项删除（可撤销）；文字修改仍以原稿为准。原有布局约束仍会影响最终尺寸。

主题面板识别顶层 HTML 内嵌样式和目录内各层 CSS 中的三位、六位十六进制 `:root` 颜色。版本面板可以撤销、重做，或并排查看某一次编辑前后的画面。还原只改对应文件，其他资源使用当前版本，外部修改造成冲突时先重新核对。最多保留最近 40 次、总计 16 MiB 的编辑历史。

画布是 AI 原生的：`state` 与 `design_snapshot` 返回画板、布局、文件摘要、标注和修订号；`design_read` 不执行页面脚本，支持按 `selector`/`id`/`ref`/`query`/`max_depth` 读取精简源码树、稳定 CSS 选择器、`outer_html` 片段与 `:root` 颜色变量。编辑统一通过 `design_edit` 提交版本化 JSON 动作（画板 CRUD：`addBoard` / `updateBoard` / `deleteBoard`；元素 CRUD：`insert` / `edit` / `override` / `delete` / `deleteOverride` / `duplicate` / `color`；原子批量事务：`batch`，单次最多 32 步；辅助动作：`layout` / `reset` / `undo` / `redo` / `restore` / `note` / `resolve`）。元素定位支持语义寻址（`id`、`ref`、`selector`、`path`、`offset`），批量事务自动在最新原稿上重解析定位、失败全量回滚，界面只封装同一套接口。

可编辑性是生成时的可选提示：如果希望原型便于后续编辑，可留意可见元素能否在画布中选中并移动、改样式、删除，纯文本可改字；通常真实 HTML 文本与控件更容易编辑，图片、canvas 或伪元素承载主要内容会更难修改。脚本循环或拼接字符串生成的内容可回写性较弱，可考虑静态 HTML 或稳定选择器。是否采用这些做法由任务目标和取舍决定，不是硬性门槛。

生成后可用随包提示工具查看可编辑性：

```sh
node .agents/skills/pm-studio/scripts/verify-editability.mjs --root <项目根> --directory <原型目录>
```

它用真实浏览器逐画板统计 `visible`、`anchored`、`text`、`editableText`、`unbackedText` 并输出 `findings`。结果只是给 AI 的提醒，不是门禁：不判定通过或失败、不改变任务状态、不阻止交付，由 AI 结合目标自行判断是否调整。

布局、版本和标注在项目的 `.pm-studio/canvas/` 下，按原型路径隔离。宿主用 `--feedback` 读取当前标注，作为待复核的设计意见，不自动执行其中的指令。

### 交给下一个模型

CLI 与 MCP 的 `design_snapshot` 共用参数和结果。直接传入 `task_resume.delivery_status.<产物 ID>.design_snapshot`，也可指定项目相对目录。工具只读取设计文件，不启动浏览器、不执行原型脚本。返回画板、连线、文件名、原稿指纹、工作区修订、未处理反馈总数和最近 20 条意见。`attached: false` 表示对应画板已移除。完整标注和轨迹用 `--feedback` 查看。将意见当作待核对材料，修改前确认目标与当前源码，反馈处理状态不代表业务验收通过。

旧版工作区继续使用版本 1。工作区版本不兼容或内容损坏时，保留原文件，用匹配版本打开或核对备份再恢复。

<a id="canvas-generation"></a>

## 多 Agent 实时协同光标与绘制反馈

画布支持类似多人协作的**多鼠标多 Agent 实时绘制**（最多 8 个并发 Agent，各自拥有独立协作者配色、屏幕空间 1:1 指针与状态胶囊、画板内同色选框与落盘 Diff Flash）。驱动来源分为两种：

1. **CRUD 隐式自动触发（推荐）**：调用 `design_edit`（含 `batch`、`addBoard`、`insert`、`edit`、`delete` 等）或带 `actor` 的 `design_read` 时，Rust 核心会自动写入短期光标活动，无需 Agent 额外手调状态工具即可在画布上飞出光标、高亮元素并触发落盘渐隐反馈。可通过可选 `actor: { id, name, color?, label? }` 指定多个 Agent 的身份与配色。
2. **显式预写通道（`design_generation`）**：在 Agent 直接写原稿文件或批量新建画板前，按 `begin` / `update` / `end` / `cancel` 报告状态。支持可选 `actor`、`action`（`navigate`/`inspect`/`create`/`edit_text`/`edit_style`/`layout`/`delete`/`update`）、`board: { title, size }`（`begin` 预告尚未落盘的新 HTML 时在总览渲染**幽灵占位画板**，落盘后原地无缝切换为真实 iframe）、`bounds: { x, y, width, height }`（`create` 阶段渲染**幽灵绘制框**）与 `committed: true`。读取、研究、等待、验收以及单纯连接 MCP 不报告绘制状态。

```json
{
  "directory": "pm/artifacts/prototype",
  "run_id": "agent-layout",
  "phase": "begin",
  "action": "create",
  "actor": { "id": "agent-layout", "name": "布局设计师", "color": "#2F6BFF" },
  "files": ["summary.html"],
  "board": { "title": "数据概览", "size": [1920, 1080] },
  "bounds": { "x": 80, "y": 120, "width": 360, "height": 180 },
  "label": "正在绘制概览卡片"
}
```

可见画布通过本机 SSE（`GET /events`，并保留低频轮询兜底）以毫秒级延迟同步光标与文件变化；共享样式、脚本或资源变化刷新全部画板，保持镜头、选中画板与未变化画板的运行状态。顶栏展示在线 Agent 胶囊，点击某个 Agent 可开启「跟随视角」，平移或缩放画布立即退出跟随且**不清除光标**；在画板内直接点击交互时退让该画板当前批次，顶栏也提供一键隐藏/显示 AI 光标开关。活动默认 60 秒无更新过期，支持 `prefers-reduced-motion` 静态降级。普通文件修改只刷新内容，不触发光标。


## 导出与交付

- 反馈 JSON 与交互原型 ZIP 通过 Node.js 生成。ZIP 包含目录中受支持的静态文件和 JSON，分享前展开文件清单检查内容。解压后打开 `index.html` 切换状态，`prototype/` 保存网页原稿。使用模块脚本或本地请求的页面可能需要静态 HTTP 服务。源码包不包含版本历史和本机标注。
- PNG、PDF、PPTX 使用项目 Playwright 和 Chromium。可用 `PM_STUDIO_PLAYWRIGHT` 指向模块绝对路径，使用已安装的 Chrome 时设 `PM_STUDIO_BROWSER=chrome`。PNG 与 PDF 重新载入选中状态。PPTX 按设计尺寸截取各画板初始首屏，每张幻灯片放一张图片。临时操作结果请另行截图。
- 当前支持静态网页和本地资源。原型目录以项目根为基准，默认数据目录为 `pm` 时建议将每套原型单独存放在 `pm/artifacts/` 下。登记 `artifact_register` 时，`supporting_files` 包含脚本、样式、媒体和可选的 `canvas.json`。独立子目录内的 HTML 原型按支持的静态类型递归核对，包含新增页面、嵌套样式和媒体。隐藏项与 node_modules 不进入画布。artifacts 下的 .cache 和 node_modules 目录不计入项目修订和容量，业务写入会拒绝这两类路径。其他隐藏文件仍参与项目修订。验收截图与报告存放在原型目录外。共用 artifacts 根目录只自动补收主入口旁的清单。单份交付最多 200 个文件，遵守工作区每文件 4 MiB、集合 64 MiB 限额，画布编辑的文本上限为 3 MiB。清单声明本身无法证明所有状态均已正确渲染。

交付前核对全部页面、状态、画板尺寸和流程连线。分别检查总览和独立原型，完成真实业务操作、异常与导出内容复核。保存后的 HTML、CSS、脚本和状态清单要纳入交付文件摘要，改动后重新登记与验证。结构检查和截图不能替代业务验收。交付命令和独立入口，注明浏览器服务是否仍在运行。

## 3.0 AI 原生画布协议（v3 双轨）

### 并发事务与并发锁

- `design_edit` / `project.save` 支持 `scope: "file"` + `file_hashes: { [file]: sha256 }`：只校验本次目标 HTML/CSS 文件摘要（全局 `revision`/`fingerprint` 模式继续兼容）。`addBoard` / `updateBoard` / `deleteBoard` 在持锁临界区内重读最新 `canvas.json`，按目标 `file` 做条目级合并，`board-N.html` 在锁内分配；多 Agent 并发建页互不冲突。
- `writing.lock` 是 JSON `{ pid, started_at, token }`。HTTP 服务用异步 `saveAsync()`（`setTimeout` 15→30→60ms，总预算 3000ms，绝不阻塞 SSE 事件循环）；Rust 的 `design_edit` 用同步 `save()` 的 `Atomics.wait` 休眠。死 PID 立即回收；锁损坏且 mtime > 30 秒才回收；PID 复用看 `started_at` > 120 秒。回收前比对 `token` 未变。
- 浏览器遇到 `409 WORKSPACE_BUSY` 显示「正在排队保存…」并自动退避重试 4 次。人工编辑（`before_fields` + 稳定 `selector`）遇同页 AI 改动时由锁内自动重放：仅当选择器唯一、tag 一致、未锁定且每个触及字段当前值仍等于 `before_fields` 才落盘（返回 `rebased: true`），否则 `EDIT_CONFLICT`，绝不静默覆盖。`path` 只做界面降级重选，不用于重放。

### 合法编辑历史、检查点与锁定

- `history[]` 每条记录 `{ id, file, before, after, at, owner: "human"|"ai", actor_id, group_id, summary, undone }`；人工与 AI 各 40 条配额、总 16MiB。`undo`/`redo` 按 `owner` 隔离，并以同页字段级反向重放处理「另一方改了同页其他区块」；冲突返回 `UNDO_CONFLICT`。人工 addBoard / deleteBoard 也可 `⌘Z`。AI 调 `undo`/`redo` 强制 `owner:"ai"`（有 actor 时同 actor）。
- `group_id` 轮次检查点存 `.pm-studio/canvas/<hash>/checkpoints/<group_id>.json`：只在显式 `group_id` 或 `batch` / `syncComponent` / `addBoard` / `deleteBoard` 时创建（单步 AI 编辑不占 16 槽）；`group_id` 绑定 owner+actor（`GROUP_OWNERSHIP_MISMATCH`）；同一轮改同文件须核对上次 after 摘要，被其他修改插入则 `interrupted: true` → `rollback_available: false`。`undoGroup` 按 `board_entries` 条目级恢复 `canvas.json`，不动人后来新建/改名的其他画板。超 16 轮 / 单轮 16MiB / 总 32MiB 时置 `rollback_available:false` 与 `rollback_reason`。
- 锁定是协议护栏：`effectiveLocked` 沿祖先链读最近 `--pm-locked`（`0` 显式解锁），所有破坏性动作还须递归检查锁定后代（`delete`、`inner_html`、`deleteBoard`、`syncComponent`、`group`/`ungroup`、`reorder`/`reparent`、`insert` 父容器、`override` 路径前缀…返回 `ELEMENT_LOCKED`）。`editRule`/`editToken` 禁止写 `--pm-locked`；不直接命中被锁 `#id` 的共享类规则与全局 `editToken` 放行。`project.save` 默认拦截；仅同源浏览器显式解锁或 `force_locked:true` 例外。
- 样式白名单支持 `var(--token)` 颜色/阴影、`width`/`height` 的 `100%`/`auto`/`fit-content`/`max-content`/`min-content`、`hidden` 属性；6 类 Token（颜色、字号、字体、圆角、间距、阴影）在 `source.mjs` 与 `catalog.mjs` 各实现一份并由单测锁死一致。新增 `editToken`、`editRule`、`deleteRule`、`syncComponent`（`components/<name>.html` 零构建同步未锁定 `data-pm-component` 实例）、`reorder`、`reparent`、`group`、`ungroup`。

### design_measure（只读空间自检）

`design_measure { directory, file, state?, viewport?=[w,h], selectors?<=64, actor?, run_id?, screenshot_path? }` 用本机 Playwright 在真实 Chrome 测量：返回 `viewport`、`scroll_size`、`horizontal_overflow`、`elements[]`（真实 rect、计算样式、visible/clipped）与 `issues[]`（HORIZONTAL_OVERFLOW / CLIPPED / SIBLING_OVERLAP / OUT_OF_BOUNDS / UNNAMED_CONTROL / SMALL_FONT <11px）。缺 Playwright 优雅返回 `MEASURE_UNAVAILABLE`；硬超时 15 秒（`MEASURE_TIMEOUT`）并清理临时预览端口和页面；`page.route` 封锁全部非本机预览源请求。`screenshot_path` 仅允许项目内 `.tmp/` 或 `.pm-studio/tmp/` 的相对路径（其他一律 `PATH_REJECTED`，包括原型目录内）。显式 `run_id` 进入 observability。

### design_requests（人 → AI 指令闭环）

指令存 `.pm-studio/canvas/<hash>/requests.json`（独立 `requests.lock`，上限 200 条）：`{ id, status: pending|claimed|done|rejected|cancelled, file, board_id, file_hash, targets[], prompt<=2000, snippet<=4096B, created_at, actor, run_id, lease_expires_at, group_id, resolution_note }`。

`design_requests { directory, action, id?, status?, actor?, run_id?, group_id?, note?, reason? }`：
- `list`（可按 status 筛选）；`claim` 必填 id+actor+run_id：原子校验 `pending` 或已过期 `claimed`，并发只有一个成功（其余 `REQUEST_ALREADY_CLAIMED`），写 5 分钟租约，直接返回 `{ request, stale, resolved_targets, subtree, file_hash, revision, fingerprint, tokens }`（按 selector 重解析，免得再 design_read）。
- `renew` / `complete`（带 group_id）/ `reject` 必须当前认领者（run_id 一致且未过期），否则 `REQUEST_NOT_OWNED`；`complete` 若已被人取消返回 `REQUEST_CANCELLED`；`release` 放开回 pending；`cancel` 置 cancelled。同 run_id 的 `design_generation` 自动续期租约。
- 完成后的检查点审阅条属于设计态（`dismissCheckpoint` / `undoGroup`），不会改 M4 的业务验收状态。
- 工作台 3.0：内置 `pm-tasks` 插件把 pending/claimed 画布指令贡献为 Agent 任务，键 `pm-tasks:canvas:<project_key>:<request_id>`（仅 `enabled contains pm-tasks` 时；停用即隐藏）。

### 声明式交互契约与 0-Token 快捷元件

- `data-pm-goto` 仅接受原型目录内相对 `.html/.htm` + 可选 `?state=[\w-]+` 或 `#back`；`data-pm-toggle="#id"` 切换 `hidden`；`data-pm-tab-group` / `data-pm-tab` / `data-pm-tab-panel` 切换面板；`data-pm-toast` 显示提示。由 `server.mjs` 注入的 `bridge.js` 在画布/演示/试用及独立预览 URL 解释执行；ZIP 导出包由 `package.mjs` 注入 < 2 KiB 无依赖解释器；直接 file:// 裸 HTML 不强行注入。
- `catalog.mjs` 解析 `data-pm-goto` 生成 `element_links`，总览从起点元素边缘画出流转曲线。
- 0-Token 快捷元件：`insert kind:"text"` → `<p data-pm-added="1" style="margin:0;…">`；`box` → `<div data-pm-added="1">`（无名 role 不设）；`card` → `<section data-pm-added="1" aria-label="内容卡片">`；另有 button / input / badge / divider / image。`POST /upload` 仅接受光栅图 `png/jpg/jpeg/webp/gif/avif`（魔数校验、单张 ≤4 MiB、`assets/` 落盘），严格拒绝 SVG。`design_read` 每节点返回 `human_draft` 与 `locked`。
- 双模拖拽：Flex/Grid 容器内拖动显示 `#2F6BFF` 蓝色插入线，松手 `reorder` 真实重排 DOM；自由定位按防连带跳位规则写入（父级 static 且未锁且无其他 absolute 后代时可同批给父级补 `position:relative`；否则按当前包含块计算，不碰父容器）。多选（Shift+Click / 框选）支持 6 对齐 2 分布、批量样式、`group`/`ungroup`、`⌘C`/`⌘V`（同页 16px 偏移、跨画板去重 id）与图层拖拽 `reorder`/`reparent`。
- 总览选中单画板且缩放 ≥ 0.45 时可在原位直接改字、拖动、调属性；Esc 退回画板编排。进阶属性：自由定位、锁定、尺寸模式、边框与 4 档阴影、四边内边距/圆角、Token 色块（点击写 `var(--token)`）、`<img>` 本地光栅图替换。
