# 画布双交互设计

原型内容由同一份 HTML／CSS 原稿拥有。AI 以结构化语义与显式事务编辑，人以设计工作区直接操作；两种交互共享定位、修订检测和编辑历史。无需让 AI 模拟人的鼠标，也无需让人手填 AI 协议。

## 内容与事务

- 只读元素查询不执行原型脚本，返回文件摘要、元素层级、原稿偏移、稳定 CSS 选择器、标签、语义名称、纯文本、内联样式、可选精简 `outer_html`、`:root` 主题变量和可编辑能力。分页与局部查询（`selector`/`id`/`ref`/`max_depth`）限制上下文大小；动态运行时节点须明确标识能力限制。
- AI 与 UI 共用 `openProject.save` 事务，支持完整画板 CRUD（`addBoard`/`updateBoard`/`deleteBoard`）、元素语义寻址 CRUD（`id`/`ref`/`selector`/`path`/`offset`）、结构化插入与属性/内部片段更新，以及单锁全量回滚的原子 `batch` 批量事务（最多 32 步）。每次提交带工作区 revision、原稿 fingerprint 及文件 hash，保存失败保留原稿与草稿，撤销／重做复用现有历史。
- 协同可见层采用屏幕空间多 Agent 光标（8 色协作者配色、弹簧飞行、顶栏在线胶囊与点击跟随、侧栏画板呼吸点、幽灵占位画板、幽灵绘制框与落盘 Diff Flash），通过本机 SSE 低延迟同步；`design_edit` 与带 `actor` 的 `design_read` 自动驱动隐式光标，平移/缩放不误清屏，画板内直接交互局部退让。
- 可见与锁定是内容级编辑：隐藏写入可逆样式，锁定写入画布专用元素标识；运行原型的交互与视觉不因锁定改变。UI 不以自己维护的列表充当第二份原稿。

## 工作区

参考 Figma 的固定侧栏、轻量工具条、灰色无限画布、图层高亮与分组属性。左栏容纳页面与当前画板图层，右栏为设计属性与反馈／版本等上下文面板。中央留给原型，工具按钮采用一致 SVG 与明确快捷键提示。

总览保留全部真实画板；单页编辑使用同一原稿。选择、拖动、八控制点、对齐提示、就地文本输入、自动保存继续保留；补足图层折叠与搜索、隐藏与锁定、可预期的平移缩放和跨 iframe 快捷键。属性按位置、布局、外观与文字分组，保存中／失败均有真实反馈。

## 验收与边界

对照范围为原型设计的工作区与关键操作，完整 Figma 的矢量网络、多人协作、组件变体、云文件及插件市场不在本机原型画布本轮范围。不能用 DOM 数量或测试通过替代真实视觉复核。实际参考、采用项与验证结果随实施补充。


## 3.0 AI 原生画布（v3）

- **双轨事务**：`design_edit` 支持 `scope:"file"` + `file_hashes` 文件摘要校验与 `group_id` 轮次检查点；同页人工编辑在 AI 改了同元素其他样式键时按稳定 selector + `before_fields` 自动重放，触字段冲突返回 `EDIT_CONFLICT`。
- **隔离历史**：`history[]` 按 `owner` 分账（各 40 条、总 16MiB）；`undo`/`redo` 按 owner 独立，同页字段级反向重放，冲突 `UNDO_CONFLICT`；`undoGroup` 按 `board_entries` 条目级恢复 `canvas.json`；中途被他人改过置 `interrupted` 防覆盖。
- **锁定护栏**：祖先链 `--pm-locked`（`0` 解锁）＋子树递归拦截；`editRule`/`editToken` 不得写锁；全局 `editToken` 放行；默认拦截，仅同源浏览器解锁或 `force_locked` 例外。
- **样式与组件**：6 类 Token（颜色/字号/字体/圆角/间距/阴影）双端一致；`editToken`、`editRule`/`deleteRule`、`syncComponent`；`reorder`/`reparent`/`group`/`ungroup`。
- **空间自检**：只读 `design_measure` 返回 viewport、scroll_size、horizontal_overflow、elements、issues；screenshot_path 限项目内 .tmp/ 或 .pm-studio/tmp/。
- **人 → AI 指令**：`design_requests` pending→claimed→done/rejected/cancelled 的原子认领与 5 分钟租约；⌘I 派单、Comment Pin「转为 AI 指令」、审阅条「采纳 / 整轮撤回」（设计审阅态，不改 M4 业务验收）。
- **0-Token 人工套件**：快捷语义元件（text→p margin:0、card→section aria-label）、光栅上传（拒 SVG）、Flex/Grid 蓝线 reorder、防跳位自由定位、多选对齐/分布/成组、跨画板 ⌘C/⌘V、图层拖拽、总览 zoom≥0.45 原地直编、进阶属性面板与 Token 色块。
- **声明式交互**：`data-pm-goto`（仅原型内相对 HTML 或 #back）、`data-pm-toggle`、`data-pm-tab-*`、`data-pm-toast`；server 注入的 bridge 与 ZIP 内 <2KiB 解释器负责执行，直接 file:// 不注入。
