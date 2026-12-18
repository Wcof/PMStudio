# 安装与接入

先核对已有程序、项目和宿主工具。安装与产品工作可在同一请求中推进，复用用户已有授权。

## 完成首次安装

`npx skills add` 只分发 Skill 文件，不执行 PM Studio 安装器。首次产品请求必须先执行随包脚本，手动安装也可直接运行：

```sh
node "/absolute/skill/pm-studio/scripts/setup.mjs" --root "/absolute/product" --hosts all
```

`--hosts` 支持 `codex`、`claude-code`、`codebuddy`、`workbuddy`、`zcode`、`deepseek-harness`、`atomcode`，可用逗号组合。`all` 生成七种宿主的项目配置。AtomCode 仅生成项目 MCP 与共享 Skill，任务完成前使用显式 CLI 检查；不配置未经验证的原生 Hook。WorkBuddy 桌面与 CodeBuddy CLI 使用不同目录，不能互作别名。未指定宿主时明确报错。

安装器获取官方源码并使用 Cargo 构建项目内程序，也可用 `--source "/absolute/PMStudio"` 指定本地源码，或用 `--binary "/absolute/pm-studio"` 复制已验证程序。首次构建需要 Git 和 Rust 1.89+；已安装程序可直接复用。Node 使用安装 Skill 时的现有环境，无额外 npm 依赖。

当前协议要求运行时 3.0.0 或兼容后续版本（2.5.x/2.6.x 缺少工作台工具，协议探测会拒绝）；旧程序必须从更新源码重建。前置包包含自研画布、操作手册、工作台协议、业务验收协议、浏览器执行器、设计研究与资产复用指南。升级先探测候选程序，再替换项目内程序。安装探针检查 `design_snapshot`、`design_generation`、`workbench_home`、`workbench_plugins`、`workbench_protocol` 的工具登记，实际调用 `workbench_protocol`，并读取 `prototype-plan` 的 `canvas.md` 和 `design-reuse.md`，只有版本号相同但缺少这些参考的旧构建不能通过接入核验。[内置画布](canvas.md) 使用 Node.js 标准库。截图和演示文稿导出、浏览器执行器所需 Playwright／浏览器按实际环境复用，不由安装器自动全局安装。旧报告保留但不继承通过，按 [验证协议](verification.md) 重新验收。

安装过程会初始化未初始化的项目（默认 `project` 模式、目录名作为项目名、数据目录 `pm`；独立 Demo 指定 `--mode demo`），合并 MCP 和 Hook 配置，并通过实际 stdio 握手、CLI 与 MCP 工具名称一致性和方法调用验证程序。已有项目配置沿用。其他服务器、Hook 和权限设置保留；同名冲突、无效 JSON 或指向其他位置的符号链接明确拒绝。被修改配置的原文备份位于 `.pm-studio/runtime/backups/`。

结果写入 `.pm-studio/setup.json`，操作提示保存到 `.pm-studio/START.md` 并显示在终端。`configuration: written` 只表示文件生成；`registration` 区分项目配置、用户级登记、待导入和待加载 overlay；`session: not_verified` 和 `activation_ready: false` 表示尚无宿主会话验收。`--check` 退出 0 只表示本地核验通过，不检测或批准宿主信任。安装器不修改任何信任记录。

WorkBuddy 桌面的自定义 MCP 管理读取用户目录的 `mcp.json`。默认只生成项目内 `.pm-studio/workbuddy-mcp.json` 供导入；已获用户授权时，可显式指定真实用户配置目录：

```sh
node "/absolute/skill/pm-studio/scripts/setup.mjs" --root "/absolute/product" --hosts workbuddy --workbuddy-config "/absolute/user/.workbuddy"
```

该选项仅合并命名为 `pm-studio-<项目路径摘要>` 的服务，保留其他服务，原文备份仍在产品项目内。后续重装保留登记位置，但没有显式选项时不改写用户级注册；`--check` 会沿回执核对此位置。JSON 排版与字段顺序变化不影响该注册核验。服务绑定该项目，不可在其他产品会话中误用。桌面可能缓存列表；在 MCP 编辑器重新保存配置或重启宿主后审核新增服务。不要修改 `mcp-approvals.json` 来消除提示。

DeepSeek Harness 的 overlay 需显式加载或经桌面 MCP 管理添加服务；项目文件本身不会自动注册。默认配置官方 Web／桌面 profile 的 `mcp-manager` 管理项，由它挂载 MCP client，因此服务能进入管理列表。自定义 profile 必须包含该管理器；已有服务应合并保留。确认当前宿主安装了 `@deepseek-ai/dsh-hooks-claude-code` 后才加 `--deepseek-hooks`，否则使用下述显式任务检查。已显式启用的桥接配置会在重装和检查中保留。上游有该插件不代表已安装桌面也包含它。

诊断命令只核验，不补写缺失配置；还调用可用的 `codex mcp get`、`claude mcp get`，报告原生发现状态。其他宿主需界面核验，不能从配置推断已授权：

```sh
node "/absolute/skill/pm-studio/scripts/setup.mjs" --root "/absolute/product" --hosts all --check
```

原生 Hook 记录本轮开始时的任务状态，在结束时检查本轮新增或变化的任务，以及完成记录的输入、产物和证据是否失效。等待用户、等待能力、失败和取消状态不会伪装成完成；无关旧任务不会阻止普通问答。相同失败最多要求继续 3 次，随后保留未完成状态和诊断，避免 DeepSeek 桥接层无限继续。Hook 不替代任务 API 的完成门禁，也不等同于尚在迁移中的 V1 原型检查器。

旧完成任务缺少产物登记时，错误保留在该任务的基线中，不中断其他任务检查；该任务本轮发生变化或显式检查时仍失败。`pm-studio --root /absolute/product diagnostics` 只读汇总实际调用与 Hook，安装输出的 `runtime_observation` 为当时快照。日志位于 `.pm-studio/runtime/observability/`，最多 3 份、每份 2 MiB，记录元数据和摘要，不收集正文或凭据、不远传。`setup_probe`、`usage`、`hook_check`、`verification` 分开；宿主／会话为声明信息，`block_requested` 不证明实际续跑。日志失败提示 `PM_STUDIO_OBSERVATION_FAILED`，不改写已成功的业务提交。

宿主还未加载原生 Hook 时，对当前任务执行显式检查：

```sh
node "/absolute/product/.pm-studio/runtime/hook.mjs" --root "/absolute/product" --binary "/absolute/product/.pm-studio/runtime/bin/pm-studio" --host cli --task task-id
```

退出码 0 且 `passed: true` 才表示任务已完成并且当前证据通过。没有真实业务任务时，不创建假任务来证明安装成功。

## 两种入口与重装验收

自然语言入口：在产品目录打开新会话，直接说“帮我做一个需求：……”。宿主必须发现 `pm-studio` Skill，且允许模型调用；安装器向已有 `AGENTS.md` 追加路由，不覆盖原规则。Skill 的描述包含中文触发语，Codex 元数据允许隐式调用。模型选择本身仍需真实会话验证，不能靠匹配文案就宣布成功。

显式入口：Claude Code、CodeBuddy、WorkBuddy 用 `/pm-studio`；安装器提供 `/PM` 命令，让 `/PM Studio` 进入同一流程。Codex 用 `/skills` 选择显示名 PM Studio，或 `$pm-studio`。不支持自定义斜杠命令的宿主，只有把 `/PM Studio` 当文本送达模型时才走项目路由；否则使用技能菜单或“启动 PM Studio”。两种入口共用同一工作流和权限要求。

1. 核对安装来源。尚未发布的源码修改需要从本地源码安装；再次从 GitHub 安装不会获得未推送修复。
2. 在目标目录安装 Skill 并运行本脚本，阅读终端与 `START.md` 的宿主动作。WorkBuddy 显式登记或导入；DeepSeek 显式加载配置。
3. 在宿主打开目标目录的新会话，检查技能菜单与 MCP 列表。由用户确认宿主要求的项目、服务或 Hook 信任；本地 stdio 服务没有 OAuth 登录流程，Hook 也不保证单独弹窗。
4. 会话实际调用 `project_open` 确认绑定目录，再调用 `method_search`、`method_read`。安装器自带探针与这个检查分开记录。
5. 分别发送自然语言需求和显式入口，确认读取本 Skill、内部知识和任务协议。缺少真实模型调用时标为未验证。
6. 用真实产品会话验证 `UserPromptSubmit`、`Stop`；未完成任务应要求继续，等待输入允许返回。缺少原生 Hook 时必须执行显式 CLI 检查，不宣称原生 Hook 已工作。

## 复用可用入口

若宿主已暴露 PM Studio 工具，先调用 `project_open` 核对项目。MCP 服务由启动参数绑定目录，需要匹配本次产品目录。

若有命令工具，先检查 `pm-studio --version` 和 `pm-studio tools`。也检查用户提供的程序绝对路径、项目中记录的安装位置及已有源码的 `target/release/pm-studio`。Windows 程序名为 `pm-studio.exe`。

发现可用程序后用绝对路径调用，CLI 的每次操作都显式传入产品目录。MCP 和 CLI 共用当前程序的参数 schema，可直接使用其中可用的一条路径。

## 手动准备程序

无法运行安装器而需要手动准备时，源码构建需要 Git 和 Rust 1.89 或更新版本。优先使用用户提供的本地 PM Studio 源码，检查 `Cargo.toml` 的包名为 `pm-studio`，并存在 `Cargo.lock`、`build.rs`、`src/` 与 `methods/`。

需要取得源码时，从官方仓库克隆到本次产品的工具目录。以下路径需要替换为实际绝对路径，并遵循当前 shell 的引用方式。

```sh
git clone https://github.com/Wcof/PMStudio.git "/absolute/product/.pm-studio/runtime/source"
git -C "/absolute/product/.pm-studio/runtime/source" rev-parse HEAD
cargo install --path "/absolute/product/.pm-studio/runtime/source" --locked --root "/absolute/product/.pm-studio/runtime"
"/absolute/product/.pm-studio/runtime/bin/pm-studio" --version
"/absolute/product/.pm-studio/runtime/bin/pm-studio" tools
```

安装前核对实际源码和构建条件，记录来源、修订、程序路径与版本。已有源码目录先核对来源及工作区状态。用户提供了特定修订或本地工作副本时沿用该版本。目标已安装时先复用，并按用户要求处理升级。

如果取得的源码缺少 Rust 包或方法目录，明确报告源码与当前入口不匹配，请用户提供包含实现的工作副本或可用修订。缺少 Rust、网络或执行权限时说明具体缺口，按宿主规则取得所需条件后继续。

## 打开或初始化产品

先用读取操作检查已有项目。

```sh
"/absolute/path/to/pm-studio" --root "/absolute/product" call project_open --input '{}'
```

仅在确认这是首次初始化后，根据用户目标准备 JSON 输入。

```json
{
  "initialize": {
    "schema_version": 1,
    "id": "shop",
    "name": "商城",
    "mode": "demo",
    "data_root": "pm",
    "personal_roots": []
  }
}
```

将输入写入本次项目的临时请求文件，例如 `.tmp/pm-studio/init.json`，再调用。`@` 与文件路径组成同一个参数，适合复杂 JSON 和不同 shell。

```sh
"/absolute/path/to/pm-studio" --root "/absolute/product" call project_open --input "@/absolute/product/.tmp/pm-studio/init.json"
```

MCP 直接将同一 JSON 对象作为 `project_open` 的参数。`mode` 为 `demo` 或 `project`，`data_root` 是项目内相对目录。个人库填写用户已授权的绝对路径。配置保存于 `.pm-studio/project.json`。

初始化后读取 `task_list`，通过 `context_search` 检索内部知识，再调用 `method_search` 和 `method_read`。使用安装后的 [任务协议](workflow.md) 推进工作。

```sh
"/absolute/path/to/pm-studio" --root "/absolute/product" call task_list --input '{}'
"/absolute/path/to/pm-studio" --root "/absolute/product" call method_search --input '{"query":"商城需求","limit":5}'
"/absolute/path/to/pm-studio" --root "/absolute/product" call method_read --input '{"id":"knowledge-expansion"}'
```

命令退出码、stdout JSON 和 stderr 错误共同决定执行结果。状态写入后重新读取项目修订。初始化失败、知识读取失败或 MCP 绑定其他项目时先处理具体原因。

## 选择 MCP 或 CLI

CLI 可直接完成全部业务调用。宿主支持 stdio MCP 且需要接入时，以程序绝对路径作为 `command`，参数数组为 `['--root', '/absolute/product', 'serve']`。宿主负责启动、停止和重新加载服务，stdout 用于 MCP 协议。

配置格式按 [宿主说明](hosts.md) 和当前宿主官方文档核对。合入用户授权范围内的配置后，实际调用 `project_open`、`method_search` 与 `method_read` 验证。

## 跨会话接续

在用户选择的项目说明或已有运行记录中保存程序位置和产品根路径，供后续会话发现。读取 `.pm-studio/project.json` 和 `task_list` 后对未完成任务调用 `task_resume`，重新核对来源摘要。已完成任务的新需求通过 `TaskContract.parent_id` 建立后续任务。

旧 PMSkill 材料通过 `import_discover` 与 `import_prepare` 预览导入。具体写入、产物和验证规则见 [任务协议](workflow.md)。
