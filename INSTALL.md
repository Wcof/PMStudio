# 安装 PM Studio

## 先安装通用入口

使用 Node.js 22.20 或更新版本，在产品项目目录执行以下命令，按提示选择当前 Agent。

```sh
npx skills add Wcof/PMStudio --skill pm-studio
```

`--skill pm-studio` 选择单个前置入口，随包携带安装脚本、宿主说明与任务协议。该命令只安装 Skill，不自动注册 MCP 或 Hook。安装后对 Agent 说“用 PM Studio 初始化这个产品，配置当前宿主，先讨论商城需求”，Agent 必须执行随包安装器。

也可以在终端直接完成接入：

```sh
node .agents/skills/pm-studio/scripts/setup.mjs --root "$PWD" --hosts all
```

`all` 配置 Codex、Claude Code、WorkBuddy／CodeBuddy、ZCode、DeepSeek Harness 和 AtomCode；单个或多个宿主用 `--hosts codex` 或 `--hosts claude-code,zcode`。安装器复用或构建项目内程序，保留其他 MCP、Hook 与权限配置，通过真实 stdio 调用后写出 `.pm-studio/setup.json`。可以用 `--source /absolute/PMStudio` 提供本地源码，或用 `--binary /absolute/pm-studio` 提供现有程序；默认首次初始化为持续项目，独立 Demo 用 `--mode demo`。

配置生成后读取 `.pm-studio/START.md` 并完成宿主的项目级信任和重新加载。WorkBuddy 桌面还需导入 `.pm-studio/workbuddy-mcp.json`，或显式指定用户级目录执行注册：

```sh
node .agents/skills/pm-studio/scripts/setup.mjs --root "$PWD" --hosts all --workbuddy-config "$HOME/.workbuddy"
```

只有显式指定该选项才写用户级 MCP 配置，服务名包含项目摘要并绑定当前项目，其他服务原样保留。DeepSeek Harness 需加载生成的 MCP overlay，或在桌面 MCP 管理中添加程序与参数；只有确认安装了官方 Hook 桥接插件时才加 `--deepseek-hooks`。安装器不修改信任记录。具体位置和依据见 [宿主说明](.agents/skills/pm-studio/references/hosts.md)。

检查当前状态：

```sh
node .agents/skills/pm-studio/scripts/setup.mjs --root "$PWD" --hosts all --check
```

此检查验证配置和直接 MCP 调用；只有宿主内的实际调用才能证明该会话已接入。

AtomCode 单独安装使用 `--hosts atomcode`，读取项目 `.mcp.json` 和共享 Skill；本适配使用显式 CLI 任务检查，不生成原生 Hook。原型统一使用 PM Studio 内置画布，由程序在本机启动。安装探针实际读取 `prototype-plan` 的 `canvas.md`。

已有源码时可从本地路径安装。当前分发与验证状态见 [ROADMAP](ROADMAP.md)。

```sh
npx skills add /absolute/path/to/PMStudio --skill pm-studio
```

以下为固定目标的项目级安装示例，本地源码和 GitHub 来源都可使用这些参数。

```sh
npx skills add Wcof/PMStudio --skill pm-studio --agent codex
npx skills add Wcof/PMStudio --skill pm-studio --agent claude-code
npx skills add Wcof/PMStudio --skill pm-studio --agent codebuddy
npx skills add Wcof/PMStudio --skill pm-studio --agent universal
```

WorkBuddy 桌面的实际项目目录为 `.workbuddy`，与 CodeBuddy CLI 分开；安装器会建立其 Skill 链接、命令和 Hook。使用 DeepSeek 的工具按实际宿主选择目标。`universal` 将文件写入共享的 `.agents/skills/`。其他宿主可原生导入整个 Skill 文件夹，或让 Agent 读取已安装的 `SKILL.md`。

## 打开本地工作台

可视化入口 `studio` 需要 3.0.0。使用本仓库构建的 `./target/debug/pm-studio studio /absolute/product` 启动默认的「工作台」首页（消息通知、人的待办、Agent 任务、统计指标、项目概览与插件管理），通过顶部「项目」进入原有项目列表。在已安装新版程序的项目中也可直接执行 `.pm-studio/runtime/bin/pm-studio studio`。旧安装的目录、Skill 和程序摘要仍与安装回执一致时，无需为浏览升级。仅初始化目录或复制 Skill 不会进入项目列表。工作台使用 Node.js 标准库，仅监听本机，按 Ctrl C 停止服务。最近项目路径保存在 `~/.pm-studio/recent.json`，工作台个人数据保存在 `~/.pm-studio/workbench/`，可用 `PM_STUDIO_HOME` 指定单独目录。浏览会读取已配置的个人库以核对修订，界面只列项目记录。打开画布会运行相应的网页，请选择可信项目。旧项目若把多个文件放在同一原型目录，导出 ZIP 前请核对文件清单。工作台插件协议见 [工作台参考](.agents/skills/pm-studio/references/workbench.md)；融入 DeepSeek Harness 的适配见 `adapters/dsh-workbench/` 与 `adapters/dsh-workbench-mcp/`。

## 画布与宿主升级

新版 Skill 需要 3.0.0 或兼容的后续版本（2.5.x/2.6.x 可安装但缺少工作台工具，协议探测会拒绝）。更新 Skill 文件后，使用 `--source /absolute/path/to/PMStudio` 从已更新源码重新安装，或用 `--binary /absolute/path/to/pm-studio` 提供新版程序；随后以同一宿主参数运行 `--check`。安装器发现旧程序会明确失败，不将新协议与旧程序混用。普通重跑会复用已有程序，不等于更新源码。前置包随带画布源码、操作手册、工作台协议、验收协议、浏览器执行器和设计研究指南。升级时从新版入口执行安装器，避免沿用旧版分发清单。

安装器先在项目内临时目录核验候选程序的版本、CLI 和 MCP 的工具名称一致性，必需工具包括 `design_snapshot`、`design_generation`、`workbench_home`、`workbench_plugins`、`workbench_protocol`，并实际调用 `workbench_protocol`。探测失败时保留当前程序、配置和安装回执。探测后的配置写入按文件备份，若在这个阶段中断，核对安装器提示与备份后重试。原有版本 1 的 `canvas.json` 和画布工作区沿用原路径。旧项目首次复核时，如新发现资源，请重新登记并复验。

默认原型目录示例为 `pm/artifacts/prototype`。准备好该目录中的静态 HTML 后运行 `.pm-studio/runtime/bin/pm-studio canvas pm/artifacts/prototype`。工作台使用 Node.js 标准库。PNG、PDF、PPTX 导出和浏览器验收复用已有 Playwright 与 Chromium。布局、标注和版本记录保存在 `.pm-studio/canvas/`，安装器将其加入项目的 `.gitignore`。详见 [画布手册](.agents/skills/pm-studio/references/canvas.md)。

旧任务与文件保留。旧产物 manifest 可以读取，但不会继续显示检查通过；按新任务协议补齐研究、旅程、business_rules、目标视口和带断言的 verification_cases，复核后重新登记，并生成独立观察日志。旧报告不能改版本或复制 passed。MCP 服务进程和 Skill 缓存可能仍在旧会话中，升级后重新加载宿主会话并核对程序版本及 method_read 返回的版本。未指定适配时，默认仅验收桌面 1920×1080。

## 开始使用与验收

在目标项目的新会话直接说“帮我做一个需求：……”。显式启动则在 Claude Code、CodeBuddy、WorkBuddy 输入 `/PM Studio` 或 `/pm-studio`；Codex 使用 `/skills` 选择 PM Studio 或 `$pm-studio`。其他宿主若拦截 `/PM Studio`，使用技能菜单或“启动 PM Studio”。

先检查 Skill 可见，再检查 MCP 服务与绑定目录，按宿主提示由用户完成信任，最后实际调用 `project_open`、`method_search`、`method_read`，分别测试两种入口与真实 Hook 事件。没有弹窗不等于故障或已授权：本地 stdio MCP 没有 OAuth 登录，Hook 也不保证单独弹窗。完整步骤见 [安装协议](.agents/skills/pm-studio/references/install.md)。本地未推送的修复需要从本地源码安装，不能通过重复安装 GitHub 旧版本获得。

Skill 本身是轻量指引。Agent 发现程序缺失时，按 [随包安装协议](.agents/skills/pm-studio/references/install.md) 复用源码、构建项目内程序或报告具体缺口。Skills CLI 的 Node 需求以其当前 `engines` 为准，PM Studio 程序构建需要 Rust 1.89 或更新版本。

## 构建

使用 Rust 1.89 或更新版本，在仓库根执行。

```sh
git clone https://github.com/Wcof/PMStudio.git
cd PMStudio
cargo build --locked --release
./target/release/pm-studio --version
```

程序位于 `target/release/pm-studio`。方法和参考内容已打包，可将程序放入用户指定目录。路径包含空格时使用引号。

重复开发与验证复用仓库同一份 `target/` 和增量缓存，仅在源码变化时增量构建，不新建多个 target 或反复复制新包。更新项目内已安装程序时，直接替换正在使用的 `.pm-studio/runtime/bin/pm-studio`。

## 初始化产品项目

将下面命令的根路径替换为实际产品项目。运行前确认该目录是本次工作区。

```sh
/path/to/pm-studio --root /path/to/product call project_open --input '{"initialize":{"schema_version":1,"id":"shop","name":"商城","mode":"demo","data_root":"pm","personal_roots":[]}}'
```

已有项目用 `project_open --input '{}'` 打开。`mode` 可选 `demo` 或 `project`，`data_root` 是项目内普通相对目录。`personal_roots` 填用户授权的个人 Markdown 库绝对路径，最多 16 个。

为独立 Demo 创建单独目录。对已有产品继续迭代时，绑定原产品目录。V1 材料先通过 `import_discover --input '{}'` 发现配置和文件。双规则文件或 setup 凭据冲突时，核对返回内容后指定 `rules_file` 或 `artifact_root`。按返回的 `import_batches` 调用 `import_prepare` 生成完整预览，再用 `changes_apply` 提交。导入目标 `data_root` 与 V1 原目录分别保存。

发现报告保留语言、个人知识库和未知配置字段。个人库挂载由宿主核对用户授权后填入新项目配置。历史产物保留为来源，随后按本次任务重新登记与检查。

## 接入宿主

[通用前置 Skill](.agents/skills/pm-studio/SKILL.md) 是自然语言使用入口。安装后按需读取 [任务推进协议](.agents/skills/pm-studio/references/workflow.md)，有命令执行能力的宿主可以直接使用 CLI。

需要 MCP 时，[适配目录](adapters/README.md) 提供 Codex 和 Claude Code 配置模板。替换程序及项目绝对路径后，合入目标项目已有配置。其他宿主使用其官方支持的 stdio 配置，启动同一程序和 `--root PRODUCT_PATH serve` 参数。

Codex 使用项目 `.codex/config.toml` 中的 `mcp_servers.pm-studio`。Claude Code 使用项目 `.mcp.json` 中的 `mcpServers.pm-studio`。宿主需要完成自身的项目信任、MCP 工具授权和模型认证。配置加载后先调用 `method_search`、`method_read` 和 `project_open` 核对连接。

## CLI 调用

```sh
/path/to/pm-studio tools
/path/to/pm-studio --root /path/to/product call method_search --input '{"query":"商城需求","limit":5}'
/path/to/pm-studio --root /path/to/product call method_read --input '{"id":"knowledge-expansion"}'
/path/to/pm-studio --root /path/to/product call task_list --input '{}'
```

写接口使用唯一 `operation_id`、当前项目 `expected_revision` 和类型化 `input`。任务检查点同时提交 `task_revision`。变更预览、来源和证据都需按对应工具 schema 提供。工具结果返回稳定回执后，通过读取接口取得最新状态。

## 数据与恢复

`.pm-studio/project.json` 是配置发现位置，业务文件默认保存在 `pm/`。项目文件可用普通编辑器维护，外部修改进入内容修订。并发写入检测修订冲突，未完成事务在下一次打开时恢复。恢复遇到外部修改返回具体冲突，需要保留双方内容并核对。

知识库与项目文件应纳入用户自己的备份方式。跨库经验沉淀先保存项目计划，再提交个人库，最后保存项目回执。失败时使用相同经验 ID 重试。
