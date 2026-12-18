# PM Studio 原型模块整体实施方案：AI 原生版 Figma（双轨协同架构 · 定稿 v3）

> **交接说明（致执行工程师 / Carbon）**
> 本文档已完成两轮代码级对抗复核，锁定了并发锁、同页热重放、人/AI 隔离撤销、检查点防覆盖、`canvas.json` 条目级合并、锁定子树与继承、指令租约及全部边界决策（无二选一待定项）。请严格按 **WP0 → WP6** 顺序执行，先建立全绿基线再逐包推进。

---

## 一、核心蓝图、路由原则与工程铁律

### 1. 三行双轨路由蓝图（后续所有 WP 的总纲）

**顶层是给人用的快速人机交互（HCI），底层是给 AI 用的结构化原生引擎（AI-Native），二者共享同一份 HTML / CSS / `canvas.json` 事实源。**

| 路由行 | 适用场景 | 执行路径 | 耗时与 Token 特征 | 对应交付包 |
| :--- | :--- | :--- | :--- | :--- |
| **第 1 行｜0-Token 人工直操** | 改文案、换色、微调位置大小、删元素、随手补按钮/卡片/图片、跨页复制粘贴、图层调序、排画板、导出 | 本地画布直接操作（拖放 / 快捷键 / 多选对齐 / 属性面板） | 本地即时响应，**0 Token**，不调用模型 | **WP0、WP4、WP5** |
| **第 2 行｜AI 原生高杠杆** | 从 0 到 1 建多页原型、生成复杂业务数据与结构、整套换视觉风格、补交互流转、多页批量重构 | AI 原生引擎（分片并发 `batch` CRUD + 组件/规则/Token + `design_measure` 空间自检 + 多 Agent 光标） | 按需消耗 Token，**按轮次支持一键整轮撤回** | **WP1、WP2** |
| **第 3 行｜人机无缝接力** | 人手动搭草稿/补控件 → 交给 AI 完善细节；或 AI 画完初稿 → 人锁定精修部分并原地定点派单 | 单一语义 HTML 原稿接力（人写语义标签、锁定协议护栏、`⌘I` 定点派单直传子树、同页自动重放） | 减少重复读全文，**最低 Token、最高可控度** | **WP1、WP3、WP4、WP5** |

### 2. 六条工程铁律
1. **单一事实源**：严禁另建与 HTML/CSS 长期双写的专有设计文件或中间 AST。所有人工操作与 AI CRUD 统一写回原型目录内的可读 HTML/CSS/`canvas.json`，元数据、检查点、指令队列与临时活动留在 `.pm-studio/canvas/<hash>/`。
2. **M7 / M4 职责边界（对齐 `AGENTS.md`）**：M7 设计工作台仅拥有画板、布局、标注、编辑历史、检查点、指令队列与设计审阅状态。**完成 `design_requests`、点击审阅条「采纳」、处理 Comment Pin 或切换锁定均属于设计态，严禁修改 M4 的产物业务验收通过状态**。
3. **协议护栏与人机不打架**：
   - 锁定（有效继承 `--pm-locked: 1`）是**面向协议层的防 AI 误改护栏（Protocol Guardrail）**，而非操作系统级安全沙箱（本机进程本可直接读写文件，本地 HTTP 仅做 Host/Origin 同源校验）。`project.save` 默认启用锁定拦截，仅同源浏览器界面解锁或显式 `force_locked` 例外放行；
   - 人与 AI 各自拥有独立撤销轨迹，任何撤销与检查点回滚在写盘前必须核对文件连续性，严禁悄悄吞掉另一方的中途修改。
4. **本机安全与无外部依赖边界**：
   - 仅监听 `127.0.0.1`，双端口分离预览与工作台；
   - `POST /upload` **禁止上传 SVG**（仅接受光栅图 `png`/`jpg`/`jpeg`/`webp`/`gif`/`avif` 并校验文件头魔数，防止同源预览 XSS）；
   - `design_measure` 的 `screenshot_path` 仅允许写入项目内 `.tmp/` 或 `.pm-studio/tmp/`（严禁写到项目外或原型目录内）；
   - `data-pm-goto` 仅允许原型目录内的相对 `.html`/`.htm`（可选 `?state=[\w-]+`）或 `#back`，拒绝外链与脚本协议；
   - `src/canvas/catalog.mjs` 保持零内部依赖（供 `src/design.rs` 内嵌运行，**不得 import `source.mjs`**），Token 解析在两边均实现时必须由专项单测锁死结果完全一致。
5. **明确不做（防范围蔓延）**：不做矢量贝塞尔钢笔网络、不做云账号/远程多人协同、不做第三方设计插件市场。
6. **仓库流程与观测合规（对齐 `AGENTS.md`）**：
   - 复用仓库单一 Cargo `target` 增量编译；新增 `src/canvas/*.mjs` 同步登记到 `src/canvas/manifest.json`；
   - 新增接口（`design_measure`、`design_requests`）须纳入 `observability` 统一记录与显式 `run_id` 关联（仅记调用身份、版本、耗时、错误码与摘要，不记正文与密钥）；
   - 新增接口前按 `repository-quality-guard` 执行目录生成与能力检索，完成后跑同基线 `audit` 与 `verify`（若本机仍触发既有 `mappingproxy` dataclass 启动错误，如实记录退出码与 stderr，不编造结论，结合 Cargo 与行为测试验收）。

---

## 二、当前基线与前置清理

当前仓库已具备：
- 统一语义寻址 `resolveTarget`、`addBoard`/`updateBoard`/`deleteBoard`、`batch` 原子事务（[source.mjs](file:///Users/ldh/Downloads/project/PMStudio/src/canvas/source.mjs)、[project.mjs](file:///Users/ldh/Downloads/project/PMStudio/src/canvas/project.mjs)）；
- 8 色 Figma 风格多 Agent 光标（主色 `#2F6BFF`）、`actor` 隐式联动、SSE `GET /events`、顶栏在线胶囊与跟随、左侧画板呼吸点、幽灵占位画板、幽灵绘制框与落盘 Diff Flash（[design.rs](file:///Users/ldh/Downloads/project/PMStudio/src/design.rs)、[cursors.mjs](file:///Users/ldh/Downloads/project/PMStudio/src/canvas/cursors.mjs)、[viewport.mjs](file:///Users/ldh/Downloads/project/PMStudio/src/canvas/viewport.mjs)、[bridge.js](file:///Users/ldh/Downloads/project/PMStudio/src/canvas/bridge.js)）。

**已知既有回归缺口（WP0 必须首先修绿）**：
1. [studio.css](file:///Users/ldh/Downloads/project/PMStudio/src/canvas/studio.css#L1392) 隐藏了底栏 `#layerlist`/`#theme`/`#check`/`#notes`，导致 `tests/canvas.mjs` 中 2 项既有浏览器用例超时；
2. `tests/project_studio.mjs` L433 对嵌入态 `#sidebar-toggle` 初始 `aria-pressed="false"` 的断言失败。

---

## 三、分包实施方案（WP0 – WP6）

### WP0：全绿基线收口与工具栏入口统一（服务：第 1 行｜前置门禁）

**目标**：在引入任何新功能前统一入口并建立全绿测试基线。

- **改动文件**：`src/canvas/index.html`、`src/canvas/studio.css`、`src/canvas/studio.mjs`、`tests/canvas.mjs`、`tests/project_studio.mjs`
- **明确决策（无二选一）**：
  1. **入口统一**：取消 `studio.css` L1392 对 `#layerlist`/`#theme`/`#check`/`#notes` 的硬隐藏，梳理为清晰唯一的交互入口——底栏 `#tools` 清晰展示核心创作与切换工具（含单页 `#layerlist`），主题/反馈/检查/版本按钮均真实可见、可点击、无幽灵隐藏 DOM；
  2. **嵌入态左侧画板栏默认收起**：当 `embedded === true`（嵌入项目工作台页）时，`sidebarCollapsed` 初始化为 `true`（释放工作台内嵌画布空间，点击 `#sidebar-toggle` 可随时展开），独立运行 `pm-studio canvas`（`embedded === false`）时保持默认展开。该行为与 `tests/project_studio.mjs` L433 断言完全一致；
  3. **WP0 出口门禁**：`cargo test --locked` 以及 `tests/canvas.mjs`、`tests/project_studio.mjs`、`tests/workbench.mjs` 全部通过（零失败），方可进入 WP1。

---

### WP1：非阻塞并发锁、同页热重放、隔离撤销、安全检查点、锁定与样式/组件引擎（服务：第 1 / 2 / 3 行）

#### 1.1 非阻塞文件锁、死进程即时回收、`canvas.json` 条目级合并与同页自动重放
- **改动文件**：`src/canvas/project.mjs`、`src/canvas/server.mjs`、`src/canvas/studio.mjs`、`src/canvas/inspector.mjs`、`src/design.rs`
- **锁机制（彻底消除事件循环阻塞与 30s 卡死）**：
  - 锁文件 `.pm-studio/canvas/<hash>/writing.lock` 写入 JSON `{ pid, started_at, token }`；
  - **两套等待原语**：
    - `server.mjs` HTTP 服务调用异步 `saveAsync()`：遇到 `EEXIST` 时使用 `setTimeout` 异步退避（15ms → 30ms → 60ms，总预算 **3000ms**），**绝不阻塞 Node 事件循环与 SSE 推送**；
    - Rust `interact()` 短生命周期 CLI 子进程调用同步 `save()`：使用 `Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, delayMs)` 休眠等待，不忙等空转 CPU。
  - **死进程立即回收**：
    - 读取 `writing.lock` 后，若解析出有效 `pid > 0`，立即通过 `process.kill(pid, 0)` 检测：抛出 `ESRCH`（持锁进程已退出）则**立即回收（0 秒等待）**并重试；
    - 仅当锁文件内容损坏/读不出有效 `pid` 且 `mtime` 超过 **30 秒**时，才按超时回收；
    - **防 PID 复用**：`pid` 仍存活但 `started_at` 已超过 **120 秒**（远超任何合法事务的持锁时长）时，视为原进程退出后 PID 被复用，同样回收；回收一律先比对锁文件 `token` 未变再删除，避免误删新持锁者。
  - **人工自动保存遇到 `WORKSPACE_BUSY` 排队重试**：`studio.mjs` / `inspector.mjs` 收到 HTTP `409`（`WORKSPACE_BUSY`）时不立刻报错，状态显示「正在排队保存…」并自动退避重试最多 4 次（覆盖约 6 秒），全部失败才报可读错误。
- **文件级并发与 `canvas.json` 条目级合并**：
  - 人工与 AI 均支持 `scope: "file"` + `file_hashes: { [file]: sha256 }`，仅校验本次目标 HTML/CSS 文件摘要（保留全局 `revision`/`fingerprint` 模式向后兼容）；
  - **`canvas.json` 不做整文件摘要校验**：`addBoard`、`updateBoard`、`deleteBoard` 在持锁临界区内重读最新 `canvas.json`，仅按目标 `file` 合并对应页面条目（`addBoard` 自动分配 `board-N.html` 也在锁内计算防重名）及相关 `links`，多 Agent 并行建页与人工改名其他画板互不冲突。
- **同一画板的人机并发（自动选择器重放）**：
  - 当同源浏览器人工编辑（`POST /save` 携带 `selector`、编辑意图及**本次触及字段的原值 `before_fields`**：文案、各样式键、各属性）因 AI 刚修改了同一份 HTML 导致 `file_hashes` 不匹配时，`server.mjs`/`project.mjs` 在锁内执行**一次安全自动重放**：
    1. 仅用稳定 `selector` 在最新磁盘 HTML 中重新定位目标元素（`path` 在 AI 插入/删除兄弟节点后可能指向另一元素，**不用于重放**，只用于界面重新选中的降级）；
    2. 校验目标唯一命中、标签 `tag` 一致、未被锁定，且**本次触及的每个字段当前值仍等于 `before_fields`**（文案、每个样式键、每个属性逐项比对；AI 只改了同一元素的其他样式键时仍可重放）；
    3. 满足条件则将人的修改落盘到最新 HTML，返回 `{ ...result, rebased: true }`；若目标被删、选择器不再唯一或任一触及字段已被 AI 改动，则明确返回 `EDIT_CONFLICT` 提示用户，不静默覆盖；
  - 浏览器收到 SSE 文件变更刷新当前查看画板时，自动按稳定 `selector`（降级 `path`）重新锚定人的当前选中元素。

#### 1.2 人/AI 隔离撤销历史与防中途覆盖的轮次检查点（Checkpoints）
- **改动文件**：`src/canvas/catalog.mjs`、`src/canvas/project.mjs`、`src/canvas/studio.mjs`、`src/design.rs`
- **清晰的双层历史模型（替代单一全局 `cursor + splice`）**：
  1. **细粒度时间线（`workspace.json` 的 `history[]`，按 `owner` 分别配额：人工最多 40 条、AI 最多 40 条，合计 ≤ 16 MiB）**：
     - **人工与 AI 的单文件编辑均进入 `history[]`**（因此版本面板、`compare` 前后对照与 `restore` 还原继续完整展示人工与 AI 全部编辑）；
     - **配额互不挤占**：AI 一轮多页生成只淘汰 AI 自己最旧的记录，绝不把人工的 `⌘Z` 深度挤到 0；超出字节上限时优先淘汰已被检查点覆盖的最旧 AI 记录；
     - 人工 `addBoard` / `deleteBoard` 也记为人工记录（新建 `before = null`、删除 `after = null`，`canvas.json` 按条目记录），使人工 `⌘Z` 能撤回新建/删除画板；
     - 每条记录扩展为 `{ id, file, before, after, at, owner: "human" | "ai", actor_id, group_id, summary, undone: false }`（同时在快照中保留派生的 `cursor` 整数字段以兼容既有 API/测试）；
     - **撤销（`undo`）与重做（`redo`）按 `owner` 独立计算**：
       - 人工按 `⌘Z`（`owner: "human"`）查找最新一条 `owner === "human" && !undone` 的记录（若属同一人工 `group_id` 如多选对齐则整组回退），逐文件核对当前磁盘摘要等于 `after` → 恢复 `before` → 置 `undone = true`；
       - 重做（`owner`）查找该 `owner` 在其最后一条有效记录之后最早的 `undone === true` 记录/组，核对磁盘等于 `before` → 恢复 `after` → 置 `undone = false`；
       - **重做栈清空规则**：某 `owner` 产生新的正向写入时，**只清理该 `owner` 自己所有 `undone === true` 的记录**，绝不破坏另一方的重做栈；
       - **同页撤销重放**：若整文件摘要不匹配（例如人改完后 AI 又改了同页其他区块），对单元素编辑记录按 1.1 同样规则做一次反向重放——按 `selector` 定位，逐项核对本次触及字段当前值仍等于该记录的 `after` 值，满足则只把这些字段恢复为 `before` 值；
       - 整文件与反向重放都无法安全执行时，拒绝写入并返回 `UNDO_CONFLICT`（附冲突文件名）。
     - **AI 调用 `undo`/`redo`/`restore` 的明确语义**：
       - AI 通过 `design_edit` 调用 `undo`/`redo` 时，**强制限定 `owner: "ai"`**（若带 `actor.id` 则进一步限定同 `actor_id`），绝不允许 AI 误撤人工编辑；
       - `restore` 仍须核对当前磁盘基线，避免覆盖外部修改，并记为一条新的正向 `history` 记录。
  2. **独立轮次检查点（`.pm-studio/canvas/<hash>/checkpoints/<group_id>.json`，最多 16 轮 / 总计 32 MiB / 单轮 16 MiB）**：
     - **占槽规则（防单步挤爆）**：
       - 仅当 AI 显式传入 `group_id`、或执行 `batch` / `syncComponent` / `addBoard` / `deleteBoard` 时才创建或追加检查点；
       - 不带 `group_id` 的单步 AI `design_edit` 仅记入 `history[]`，**不占用** 16 个检查点槽位；
       - 人工分组操作（多选对齐、成组、跨页粘贴）只走 `history[]` 的人工 `group_id`，**不占用** AI 检查点槽位。
     - **`group_id` 生命周期**：`DesignEditInput`（`design_edit`）与 `project.save` 新增可选 `group_id`（经 `validate_id` 校验）；`batch` / `syncComponent` / `addBoard` / `deleteBoard` 未传时自动生成并在返回值中给出 `group_id`，AI 后续同轮调用与 `design_requests(complete)` 复用该值。
     - **`group_id` 所有权绑定**：每个检查点记录 `{ owner: "ai", actor_id }`，拒绝不同 `actor_id` 或不同 `owner` 复用同一个 `group_id`（返回 `GROUP_OWNERSHIP_MISMATCH`）。
     - **防中途覆盖（连续性校验）**：
       - 首次将某文件写入检查点时记录 `{ before, after }`（`addBoard` 新建文件 `before = null`，`deleteBoard` 删除文件 `after = null`）；
       - 同一 `group_id` 再次修改该文件前，**必须核对当前磁盘摘要是否等于该检查点上次记录的 `after`**；若不一致，说明中途被他人（如人）改过，立即标记该文件 `interrupted: true` 并置整轮 `rollback_available: false, rollback_reason: "文件 <file> 在本轮中途被其他修改介入，不可整轮撤回"`（不覆盖原 `before`，防止日后整轮撤回抹掉人的中途修改！）。
     - **`canvas.json` 条目级记录与撤回**：
       - 检查点不保存整份 `canvas.json`，而是记录 `board_entries: { [file]: { before_page, after_page, before_links, after_links } }`；
       - 执行 `undoGroup({ group_id })` 时，仅核对与恢复本轮涉及的 `file` 对应页面条目与连线，**不影响人在之后新建或重命名的其他画板**！
     - **超容量降级**：单轮或总容量超出检查点限额时，置 `rollback_available: false, rollback_reason: "超过检查点存储上限，本轮不可整轮撤回"`，并在返回值与审阅浮条如实呈现。

#### 1.3 严谨的锁定保护（默认拦截 + 子树递归 + 仅内联来源）
- **改动文件**：`src/canvas/source.mjs`、`src/canvas/project.mjs`、`src/canvas/server.mjs`、`src/design.rs`
- **三条收严规则**：
  1. **完整拦截矩阵（含子树递归检测）**：
     - 除检查目标节点自身的 `effectiveLocked(target)`（沿祖先链找最近显式 `--pm-locked`，`'0'` 可显式解锁子元素，与 `bridge.js` 完全一致）外；
     - 对所有破坏性操作（`delete`、`inner_html`、改写非纯文本容器、`deleteBoard`、`syncComponent`），**必须递归检查目标子树内是否存在任何 `effectiveLocked(descendant) === true` 的后代节点**，命中即拒绝并返回 `ELEMENT_LOCKED`；
     - 完整拦截动作：`edit`、`delete`、`inner_html`、`duplicate`、`insert`（目标父容器被锁）、`override`、`deleteOverride`、`reorder`/`reparent`（移入/移出/重排被锁元素或其内部）、**`group`/`ungroup`**（成员或容器被锁）、`syncComponent`（跳过被锁实例）、`deleteBoard`（板内含被锁元素）、直接包含被锁 `#id` 的 `editRule`；
     - 全局 `editToken` 与不直接命中被锁 `#id` 的共享类 `editRule` 明确放行，以支持整套换肤。
  2. **锁定声明唯一来源（消除静态与计算样式分歧）**：
     - `editRule` 与 `editToken` **显式禁止写入 `--pm-locked`**；锁定只允许写入元素内联 `style`，或针对脚本生成节点写入 `override`（`<style data-pm-overrides>` 中 `body > …:nth-of-type(n)` 路径选择器）；
     - 静态 `effectiveLocked()` 同时读取两种来源：源码节点按内联祖先链判定；`override` 目标按路径前缀判定——若该路径或其任一前缀路径的覆盖规则声明 `--pm-locked: 1`（且更近的前缀未声明 `0`），则该 `override` 与其后代路径的 `override` 一律拦截；确保静态判断与浏览器 `getComputedStyle` 一致。
  3. **默认启用**：`project.save` 默认执行锁定拦截；Rust `design.rs` 剥离所有内部信任字段；仅同源浏览器界面在用户显式点击解锁时透传解锁许可（或用户明确要求时传 `force_locked: true`）。

#### 1.4 完整 Design Tokens（支持 `var(--x)`）、CSS 类规则 CRUD 与跨页组件同步
- **改动文件**：`src/canvas/source.mjs`、`src/canvas/catalog.mjs`、`src/canvas/project.mjs`、`src/design.rs`
- **实施项**：
  1. **样式白名单升级**：
     - `color`、`background-color`、`border-color` 及 `border` 颜色段除 `#RRGGBB` 外允许 **`var(--[a-zA-Z0-9-]+)`**；
     - `width`、`height` 除 `1..16000px` 外允许 **`100%`、`auto`、`fit-content`、`max-content`、`min-content`**（继续拒绝 `0px` 和 `16001px`）；
     - `box-shadow` 允许预设值与 `var(--[a-zA-Z0-9-]+)`；
     - **属性白名单 `safeAttrName` 补入 `hidden`**（传 `""` 添加、`null` 移除），供弹窗/抽屉/Tab 面板设置初始隐藏状态。
  2. **6 类 Token 提取与双端一致性单测**：`source.mjs` 与 `catalog.mjs` 均提取 `:root` 中的颜色、字号、字体、圆角、间距、阴影变量（保留旧 `colors()` 导出）；新增单测锁死两处对同一组 CSS/HTML 的提取结果完全一致；新增 `editToken`（兼容 `color`）。
  3. **CSS 类规则 CRUD**：新增 `editRule` / `deleteRule`，按精确选择器读写 `.css` 或 HTML `<style>` 声明块（严禁写入 `--pm-locked`、严禁 `@import`/危险 `url()`）。
  4. **零构建跨页组件同步（`syncComponent`）**：更新 `components/<name>.html` 并同步所有未锁定的 `data-pm-component="<name>"` 实例，所有修改归入同一 `group_id` 检查点。

---

### WP2：AI 空间感知闭环（`design_measure`）与声明式交互契约（服务：第 2 / 3 行）

#### 2.1 新增共享 CLI/MCP 工具 `design_measure`
- **改动文件**：`src/design.rs`、`src/api.rs`、**新增 `src/canvas/measure.mjs`**（登记到 `manifest.json` 的 `runtime`）
- **输入与安全护栏**：
  - `directory`、`file`、`state?`、`viewport?`、`selectors?`（上限 64）、`actor?`、`run_id?`（接入 `observability`）；
  - `screenshot_path?`：**严格限制在项目内 `.tmp/` 或 `.pm-studio/tmp/` 相对路径**（`checked_path` 校验，拒绝项目外路径与原型目录内路径）；
  - **三条运行硬约束**：
    1. 本机缺少 Playwright 时**优雅降级**返回清晰可操作错误，不破坏其他画布工具；
    2. 单次测量硬超时 **15 秒**，超时自动清理临时预览端口与浏览器页面；
    3. 测量页通过 `page.route` **封锁全部非本机预览源的外网请求**。
- **返回**：`viewport`、`scroll_size`、`horizontal_overflow`、`elements[]`（真实 `rect`、计算样式、可见与裁切状态）、`issues[]`（横向溢出、裁切、可见兄弟重叠、越界、无名控件、过小字号 `< 11px`）、可选 `screenshot`。

#### 2.2 声明式交互契约、运行范围声明与元素级连线
- **改动文件**：`src/canvas/bridge.js`、`src/canvas/package.mjs`、`src/canvas/catalog.mjs`、`src/canvas/viewport.mjs`
- **规范**：
  - `data-pm-goto`（严格限定原型目录内相对 `.html`/`.htm` + 可选 `?state=[\w-]+` 或 `#back`）、`data-pm-toggle="#id"`、`data-pm-tab-group`/`data-pm-tab`/`data-pm-tab-panel`（配合属性白名单新增的 `hidden`）、`data-pm-toast`；
  - **运行范围明确说明**：
    - 画布内（交互/演示/试用）及单独访问本地预览端口（`preview` URL）：由 `server.mjs` 自动注入的 `bridge.js` 解释执行，开箱生效；
    - ZIP 导出包：由 `package.mjs` 自动注入 `< 2 KiB` 无依赖解释器，解压离线可交互；
    - 脱离服务直接 `file://` 双击原型目录内裸 HTML：保持原稿纯净不强行注入脚本，首屏静态可见；独立分享交互体验走 ZIP 导出包或本地预览服务。
  - `catalog.mjs` 扫描 `data-pm-goto` 生成元素级连线，总览从起点元素边缘拉出流转曲线。

---

### WP3：画布内「人 → AI」反向闭环与插件化工作台集成（服务：第 3 行）

#### 3.1 带并发认领、租约超时与取消状态的指令队列（`design_requests`）
- **改动文件**：`src/design.rs`、`src/api.rs`、`src/canvas/catalog.mjs`、`src/canvas/project.mjs`、`src/canvas/server.mjs`、内置任务插件
- **数据结构（`.pm-studio/canvas/<hash>/requests.json`，独立非阻塞文件锁，上限 200 条）**：
  - 字段：`id`、`status`（`pending | claimed | done | rejected | cancelled`）、`file`、`board_id`、`file_hash`、`targets[]`（稳定 `selector` + `path` + `bounds`）、`prompt`（<= 2000 字符）、`snippet`（**<= 4096 字节**）、`created_at`、`actor`、`run_id`、`lease_expires_at`、`group_id`、`resolution_note`。
- **共享工具 `design_requests`（接入 `observability` 与 `run_id`）**：
  - `list`：按状态筛选；
  - **归属校验**：`renew`、`complete`、`reject` 必须由当前认领者（`run_id` 一致且租约未被他人重领）发起，否则返回 `REQUEST_NOT_OWNED`，防止租约过期被重领后原 Agent 迟到提交；
  - `claim`（必填 `id`、`actor`、`run_id`）：在 `requests.lock` 内原子校验 `status === "pending"` 或 `status === "claimed" && Date.now() > lease_expires_at`，**保证并发认领仅一个 Agent 成功**（其余返回 `REQUEST_ALREADY_CLAIMED`）；写入 **5 分钟租约 `lease_expires_at`**（支持 `renew` 或同 `run_id` 的 `design_generation` 自动续期）；**认领时按 `selector` 对当前磁盘 HTML 自动重解析目标，直接返回 `{ request, stale, resolved_targets, subtree, file_hash, revision, fingerprint, tokens }`**，省去 AI 额外一次 `design_read`；
  - `release`（人工或超时释放回 `pending`）；
  - `complete`（带 `id`、`run_id`、`group_id`、`note`）：若指令已被人取消则返回 `REQUEST_CANCELLED`；完成后触发画布审阅浮条（**不改变 M4 验收状态**）；
  - `reject`（带 `id`、`run_id`、`reason`）。
- **工作台 3.0 插件化集成（严禁硬编码进 `workbench.rs` 核心）**：
  - **决策：扩展内置任务插件 `pm-tasks`**。在 `workbench.rs` 中 `pm-tasks` 已有的插件贡献分支内（受 `enabled.contains("pm-tasks")` 门控，与现有 PM Agent 任务同一来源）把 `pending` / `claimed` 画布指令贡献为 Agent 任务，键名 `pm-tasks:canvas:<project_key>:<request_id>`；不在首页聚合、项目发现等核心逻辑里新增扫描，用户停用 `pm-tasks` 即同时隐藏画布指令。

#### 3.2 画布前端：`⌘I` 指令条、取消/释放操作、元素级 Comment Pin 与审阅浮条
- **改动文件**：`src/canvas/index.html`、`src/canvas/studio.css`、`src/canvas/studio.mjs`、`src/canvas/bridge.js`、`src/canvas/viewport.mjs`
- **交互**：
  1. 选中 1–N 个元素按 `⌘I` / `Ctrl+I` 提交 `POST /request`（就地文本编辑、输入框聚焦时不拦截 `⌘I`，保持输入行为不变）；指令角标支持人随时点**「取消指令」**（置 `cancelled`）或**「释放重试」**（解除卡死的 `claimed`）；
  2. AI 完成带 `group_id` 的写入后浮出审阅条：`[● Agent 名 · 摘要] [采纳] [整轮撤回]`（按显式 `group_id` 调用 `undoGroup`；若 `rollback_available === false` 则置灰并提示原因）；
  3. `note` 支持元素级 Comment Pin（锚定 `selector`），卡片支持一键「转为 AI 指令」。

---

### WP4：0-Token 人工极速创作套件（服务：第 1 / 3 行）

#### 4.1 语义快捷元件、光栅图上传与 `human_draft` 暴露
- **改动文件**：`src/canvas/source.mjs`、`src/canvas/project.mjs`、`src/canvas/server.mjs`、`src/canvas/index.html`、`src/canvas/studio.mjs`、`src/canvas/bridge.js`
- **细节锁定**：
  - 快捷文字（`kind: "text"`）生成 `<p data-pm-added="1" style="margin:0;...">`（带 `margin:0` 避免浏览器默认段落外边距导致跳位）；
  - 快捷矩形/容器（`kind: "box"`）生成 `<div data-pm-added="1" ...>`（**不加无名 `role="region"`**）；快捷元件面板的卡片容器生成 `<section data-pm-added="1" aria-label="内容卡片" ...>`（带可访问名称，避免触发 `design_measure` 误报）；
  - 其余 0-Token 快捷语义元件：按钮（`<button type="button" data-pm-added="1">`）、输入框（`<input type="text" data-pm-added="1" />`）、标签（`<span data-pm-added="1">`）、分割线（`<hr data-pm-added="1" />`）、本地光栅图（`POST /upload` 仅接受 `png/jpg/jpeg/webp/gif/avif` 且校验文件头魔数、单文件 `<= 4 MiB`，**严格拒绝 SVG**，落盘 `assets/` 后插入 `<img data-pm-added="1" alt="..." />`）；
  - `design_read`（`sourceTree`）每节点显式输出 `human_draft: boolean` 与 `locked: boolean`。

#### 4.2 双模拖拽：Auto Layout 蓝线重排 + 安全防跳位自由定位（Absolute）
- **改动文件**：`src/canvas/source.mjs`、`src/canvas/project.mjs`、`src/canvas/bridge.js`、`src/canvas/inspector.mjs`
- **细节锁定**：
  - 新增 `reorder` / `reparent` 原子动作（禁止把父节点移入自身子树，自动清理多余 `translate`）；
  - Flex/Grid 容器内默认拖动显示 `#2F6BFF` 蓝色插入线，松手调用 `reorder` 真实重排 DOM；
  - **防跳位自由定位规则**：
    0. 若直接父容器已是 `relative` / `absolute`（已构成包含块），不改父容器，直接按父容器内边距框写入精确 `left`/`top`；
    1. 切换某元素为 `position: absolute` 前，检查其直接父容器：仅当父容器当前为 `position: static`、**未被锁定**、且父容器内**不存在其他已处于 `position: absolute` 的后代元素**（避免改变其他绝对定位元素的包含块引发连带跳位）时，在单次 `batch` 中为父容器补 `position: relative` 并按父容器内边距框写入精确 `left`/`top`；
    2. 若父容器被锁定或已含其他 `absolute` 后代，则**不改动父容器**，改为相对该元素当前实际包含块（最近的已定位祖先；没有则为初始包含块，而非 `body`）计算精确 `left`/`top` 直接写入，保证自身和其他元素均零跳位；
    3. 文档与界面提示明确说明：元素脱离流式容器后，同级兄弟元素补位重排属于标准 Auto Layout / Absolute Position 预期行为。

#### 4.3 多选、对齐分布、成组/解组、跨画板粘贴与图层拖拽
- **改动文件**：`src/canvas/bridge.js`、`src/canvas/inspector.mjs`、`src/canvas/source.mjs`、`src/canvas/project.mjs`、`src/canvas/studio.mjs`
- **实施项**：
  1. `Shift+Click` 与空白区拉框多选；多选面板提供 6 项对齐、2 项等距分布、批量样式、成组 `group` / 解组 `ungroup`（归入单个 `owner: "human"` 的 `group_id`，一次 `⌘Z` 整组撤回）；
  2. `⌘C` / `⌘V` 剪贴板（同页偏移 `16px`；跨画板粘贴完整子树并自动清洗重复 `id`）；
  3. 左侧 `#element-layers` 支持拖拽调序与移入/移出容器（`reparent`，受锁定保护）。

---

### WP5：无限画布原地直编与进阶属性检查器（服务：第 1 / 3 行）

- **改动文件**：`src/canvas/viewport.mjs`、`src/canvas/studio.mjs`、`src/canvas/inspector.mjs`、`src/canvas/bridge.js`、`src/canvas/studio.css`
- **实施项**：
  1. **无限画布原地直编**：保留顶栏 4 视图入口；总览选中画板且缩放 `z >= 0.45` 时允许直接点击画板内元素就地改字、拖动与调右侧属性，按 `Esc` 退回画板编排；
  2. **进阶属性面板**：自由定位开关、锁定防误改开关、尺寸模式（`px` / `100%` / `fit-content`）、边框与 4 档阴影预设、统一/独立四边内边距与圆角、**项目 Token 色块（点击直接写入 `var(--token)`）**、`<img>` 本地光栅图替换。

---

### WP6：协议文档、RQG 质量流程与可量化验收门禁

#### 1. 同步文档
- `.agents/skills/pm-studio/references/canvas.md`
- `.agents/skills/pm-studio/references/workflow.md`
- `docs/pm-studio-canvas-interaction.md`
- `ROADMAP.md`

#### 2. 必过验收清单（全部实测，不跳过）
1. **RQG 质量流程**：新增 `design_measure`、`design_requests` 前跑目录生成与能力检索；完成后跑同基线 `audit` 与 `verify`（如遇既有 `mappingproxy` dataclass 启动错误，如实贴出原始退出码与日志，结合 Cargo 与测试证据验收）。
2. **静态与增量构建**：
   - `for f in src/canvas/*.mjs src/canvas/*.js; do node --check "$f" || exit 1; done`
   - `cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings && cargo build --locked`
3. **Rust 全量测试（`cargo test --locked` 全部通过）**：
   - 覆盖：
     - 死 PID 残留锁立即回收、损坏锁超时回收、PID 复用超 120 秒回收且不误删新锁（`token` 比对）、不同文件并发与并发 `addBoard` 条目级合并；
     - 同页重放：AI 改同元素其他样式键时人工重放成功，AI 改了人触及的同一字段时返回 `EDIT_CONFLICT`；
     - 操作者隔离撤销、按 `owner` 分配额（AI 写满 40 条后人工记录不被淘汰）、人工新建/删除画板可 `⌘Z`、同页反向撤销重放、`UNDO_CONFLICT`、含 `addBoard`/`deleteBoard`/`canvas.json` 条目级的 `undoGroup`、**中途被他人修改后的 `interrupted` 防覆盖拒绝**、单步不占 16 槽、`group_id` 所有权校验；
     - 锁定保护默认拦截（含子树含锁定后代、`group`/`ungroup`、`insert`/`override`/`deleteBoard`、子元素 `--pm-locked:0` 显式解锁、`override` 路径前缀锁定拦截、禁止 `editRule`/`editToken` 写 `--pm-locked`、全局 `editToken` 放行）；
     - `design_measure`（几何/溢出/重叠、`screenshot_path` 限 `.tmp/`、无 Playwright 优雅降级、外网封锁、15s 超时）；
     - `design_requests`（并发 `claim` 仅一胜出、租约超时重领、原认领者迟到 `complete` 返回 `REQUEST_NOT_OWNED`、取消状态、`claim` 直返最新子树、观测记录与 `run_id`、Workbench 插件化任务聚合、不改 M4 验收态）。
4. **Node + Chrome 端到端全量测试（全部通过，零失败）**：
   - `PM_STUDIO_PLAYWRIGHT=<本机playwright路径> PM_STUDIO_BROWSER=chrome node --test tests/canvas.mjs tests/project_studio.mjs tests/workbench.mjs`
   - 专项用例必须覆盖：
     - `catalog.mjs` 与 `source.mjs` Token 提取完全一致；
     - `POST /upload` 拒绝 SVG，接收 PNG；`data-pm-goto` 拒绝外链与脚本协议；`hidden` 属性驱动 `data-pm-toggle` 弹窗正常切换；
     - **同页与跨页人机并发**：AI 改画板 A 区块 1 的同时人在画板 A 改区块 2 触发自动重放成功；AI 改画板 B 时人在画板 A 保存成功；人按 `⌘Z` 只撤人工改动；AI 新建画板后人又重命名其他画板，点 AI 审阅条「整轮撤回」依然成功且不破坏人的画板；
     - **0-Token 完整流**：文字工具 `<p style="margin:0">` 不跳位、卡片容器带可访问名称、Auto Layout 蓝线重排、自由定位在父级含其他 absolute 后代或被锁时不引发连带跳位、点选 Token 色块写 `var(--...)` 后 AI `editToken` 换肤同步变色、多选对齐成组、跨画板 `⌘C`/`⌘V`、图层拖拽、锁定元素；
     - **反向闭环流**：`⌘I` 派单 → `claim` 一次拿子树 → `design_edit(batch + group_id)` → `complete` → 审阅条「整轮撤回」恢复全部文件与 `canvas.json` 条目。
5. **真实 Chrome 视觉截图复核**：保存 4 张截图至 `.tmp/ai-native-figma-verify/` 并逐张目视确认（总览多光标+幽灵画板+元素连线；0-Token 多选对齐+Token 色块属性面板+快捷元件栏；Auto Layout 蓝线拖拽+图层树；`⌘I` 指令框+Comment Pin+审阅浮条）。
6. **包内资源与单实例检查**：确认 `src/canvas/` 源码与编入二进制的 `studio.json` 一致；若本机已有 `pm-studio studio` 运行，在同一端口原地重启验证。
