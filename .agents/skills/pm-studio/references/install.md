# 安装与接入

先核对已有程序、项目和宿主工具。安装与产品工作可在同一请求中推进，复用用户已有授权。

## 复用可用入口

若宿主已暴露 PM Studio 工具，先调用 `project_open` 核对项目。MCP 服务由启动参数绑定目录，需要匹配本次产品目录。

若有命令工具，先检查 `pm-studio --version` 和 `pm-studio tools`。也检查用户提供的程序绝对路径、项目中记录的安装位置及已有源码的 `target/release/pm-studio`。Windows 程序名为 `pm-studio.exe`。

发现可用程序后用绝对路径调用，CLI 的每次操作都显式传入产品目录。MCP 和 CLI 共用当前程序的参数 schema，可直接使用其中可用的一条路径。

## 程序缺失时

源码构建需要 Git 和 Rust 1.89 或更新版本。优先使用用户提供的本地 PM Studio 源码，检查 `Cargo.toml` 的包名为 `pm-studio`，并存在 `Cargo.lock`、`build.rs`、`src/` 与 `methods/`。Skill 安装位置只保存接入指引。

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
