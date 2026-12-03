# 安装 PM Studio

## 先安装通用入口

使用 Node.js 22.20 或更新版本，在产品项目目录执行以下命令，按提示选择当前 Agent。

```sh
npx skills add Wcof/PMStudio --skill pm-studio
```

`--skill pm-studio` 选择单个前置入口，随包携带安装、宿主说明与任务协议。安装后对 Agent 说“用 PM Studio 初始化这个产品，先讨论商城需求”，即可让它检查已有程序并按授权完成安装和初始化。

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

WorkBuddy 官方项目文档支持 `.codebuddy/skills/`，可使用 `codebuddy` 目标。使用 DeepSeek 的工具按实际宿主选择目标。`universal` 将文件写入共享的 `.agents/skills/`，宿主是否自动发现需按其能力核对。其他宿主可原生导入整个 Skill 文件夹，或让 Agent 读取已安装的 `SKILL.md`。详细说明和官方依据见 [宿主说明](.agents/skills/pm-studio/references/hosts.md)。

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
