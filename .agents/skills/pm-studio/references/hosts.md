# 宿主说明

PM Studio 按宿主可执行的能力接入。模型提供推理，宿主提供文件、命令、MCP、搜索和浏览器工具。以下说明用于选择安装位置与调用路径，具体权限和配置按当前宿主核对。

## 安装前置 Skill

Skills CLI 支持按名称选择 Skill，以及项目级安装。安装命令在本次产品根目录执行，使用 `--skill pm-studio` 选择通用入口。选择的 Agent 决定 Skill 写入位置。

```sh
npx skills add Wcof/PMStudio --skill pm-studio
```

使用本地开发源码时，将 `Wcof/PMStudio` 替换为源码的绝对路径。需要固定安装目标时加 `--agent`，自动化安装还可加 `--yes --copy`。Skills CLI 与运行程序分别检查 Node 和 Rust 的需求，Node 版本以所运行 CLI 的 `engines` 为准。

| 宿主 | 安装目标与发现位置 | 调用方式 |
| --- | --- | --- |
| Codex | `--agent codex`，项目 `.agents/skills/pm-studio/` | CLI，或配置 stdio MCP |
| Claude Code | `--agent claude-code`，项目 `.claude/skills/pm-studio/` | CLI，或配置 stdio MCP |
| CodeBuddy CLI | `--agent codebuddy`，项目 `.codebuddy/skills/pm-studio/` | CLI 或项目 stdio MCP |
| WorkBuddy 桌面 | 先安装到共享目录，再用 `--hosts workbuddy` 建立 `.workbuddy/skills/pm-studio/` 入口 | CLI 或用户级 MCP 注册 |
| Cursor、Cline、OpenCode 等 | 使用 Skills CLI 的当前对应 `--agent` 目标 | 按当前可见工具选择 CLI 或 MCP |
| 使用 DeepSeek 的 Agent | 使用实际宿主的安装目标，沿用该宿主的 Skill 发现方式 | 宿主执行 CLI 或 MCP，模型名称不决定安装目录 |
| DeepSeek Harness | `--agent universal` 写入 `.agents/skills/pm-studio/`；官方文件系统插件扫描 `.agents/skills/` 和 `.dsh/skills/` | CLI 或已加载的官方 MCP 插件 |
| AtomCode | 随包安装器 `--hosts atomcode` 写入 `.agents/skills/pm-studio/` 和 AGENTS.md 路由 | 项目 `.mcp.json` 的 stdio MCP，或 CLI |
| 其他可读文件的 Agent | 使用宿主文档规定的 Skill 导入入口，或让 Agent 读取安装后的 `SKILL.md` | 有命令用 CLI，有已配置 MCP 用 MCP |

`universal` 表示共享文件安装位置。宿主是否自动读取，取决于其 Skill 发现机制。原生导入时携带整个 `pm-studio/` 文件夹及 `references/`。

安装后可直接提出“用 PM Studio 讨论商城方案”或“接续这个产品，直接更新规格和原型”。若宿主尚未发现 Skill，重新加载会话，或明确提供已安装的 `SKILL.md` 路径让 Agent 读取。

## MCP 配置示例

通常由 [随包安装器](../scripts/setup.mjs) 完成配置。`--hosts all` 覆盖下表，用户级注册必须显式指定。PM Studio 是本仓库提供的 Skill 与本地服务，不是这些厂商预装的官方插件；宿主不会因 Skills CLI 复制文件就弹出 MCP 授权。

| 宿主 | MCP 配置 | 原生 Hook 配置 | 配置后还需完成 |
| --- | --- | --- | --- |
| Codex | `.codex/config.toml` | `.codex/hooks.json` | 项目信任、通过 `/hooks` 审核定义、重新加载 |
| Claude Code | `.mcp.json` | `.claude/settings.json` 的 `hooks` | 宿主授权与重新加载 |
| CodeBuddy CLI | `.mcp.json` | `.codebuddy/settings.json` 的 `hooks` | 宿主授权与重新加载 |
| WorkBuddy 桌面 | 用户配置目录的 `mcp.json`，通常为 `~/.workbuddy/mcp.json` | 项目 `.workbuddy/settings.json` 的 `hooks` | 导入生成的 JSON 或显式指定 `--workbuddy-config`；刷新桌面并审核信任 |
| ZCode | `.zcode/config.json` 的 `mcp.servers` | 同文件的 `hooks.events`，启用 `hooks.enabled` | 在项目设置中分别信任 MCP 与 Hook，`/reload` 或新建会话 |
| DeepSeek Harness | 生成 `.pm-studio/deepseek.cordis.yml`，或在桌面 MCP 管理中填写服务 | 默认显式 CLI 检查；仅 `--deepseek-hooks` 生成桥接插件配置 | overlay 必须由支持 `--patch` 的启动入口加载；桌面当前 profile 不会自动读取项目 overlay |
| AtomCode | 项目 `.mcp.json` 的 `mcpServers` | 不生成原生 Hook，使用显式 CLI 检查 | 在目标目录新开会话，核对实际工具与 Skill 发现；不修改登录、模型和信任 |

Codex 和 ZCode 的项目级信任不能通过复制文件代替。DeepSeek overlay 不修改默认 profile；缺少桥接插件时不能报告 Hook 就绪。ZCode 兼容 `.agents/skills/`。WorkBuddy 桌面会向侧进程传递 `CODEBUDDY_PROJECT_CONFIG_DIR=.workbuddy`，不能仅凭 CodeBuddy CLI 文档推断桌面配置路径。

显式入口与自然语言触发条件、授权说明及重装验收步骤统一见 [安装协议](install.md)。`Carnis` 尚未识别为确定的宿主，不将它猜作 Cordis，也不生成未经核对的配置。DeepSeek 作为模型运行于其他 Agent 时，使用实际 Agent 的接入方式。

Hook 注册 `UserPromptSubmit` 和 `Stop`，记录本轮起点并检查本轮变化；等待状态允许交还用户，本轮运行中的任务和新失效的完成证据要求继续处理。相同失败限制继续次数且保留未完成诊断。范围及显式检查见 [安装协议](install.md)。真实 MCP 探测通过，不代表宿主已信任配置或模型已调用工具。

Buddy 的 Stop 使用 `hookSpecificOutput.permissionDecision: deny` 和原因；`continue:false` 在已核对的 WorkBuddy 发行包中不设置 `blocking`，不会触发模型续跑。以实际宿主日志验收续跑，探针仅记录 `block_requested`。`diagnostics` 区分原生事件与 `ExplicitCheck`，不得将手动 CLI 通过当作原生 Hook 验收。

运行关联遵循 [任务协议](workflow.md#run-observation)。Hook 保存检查的任务与内部调用身份；原生多任务检查不自动推断 run，显式 `--task` 检查可从当前子进程的 `PM_STUDIO_RUN_ID` 关联本次执行。内部 MCP `runtime_diagnostics` 和 CLI 使用同一只读视图，外部 MCP 仍需宿主证据核实。

上述原生 Hook 仅适用于对应适配已生成并加载的宿主；AtomCode 使用显式任务检查。

原型统一由宿主启动 [PM Studio 内置画布](canvas.md)，通过项目内 CLI 打开本地工作台。不接入外部设计台或远程画布。

Codex 项目配置使用 TOML。程序和产品路径都替换为实际绝对路径。

```toml
[mcp_servers.pm-studio]
command = "/absolute/path/to/pm-studio"
args = ["--root", "/absolute/product", "serve"]
startup_timeout_sec = 20
tool_timeout_sec = 60
```

Claude Code 项目 `.mcp.json` 的示例为以下结构。

```json
{
  "mcpServers": {
    "pm-studio": {
      "type": "stdio",
      "command": "/absolute/path/to/pm-studio",
      "args": ["--root", "/absolute/product", "serve"]
    }
  }
}
```

其他宿主按官方配置格式填写相同启动程序与参数。配置写入时保留已有服务，按宿主要求完成信任和工具授权。连接后核对 `project_open` 返回的项目，再执行任务。需要手动操作的权限或认证步骤由用户完成。

## 官方依据

本目录的安装协议采用 Agent Skills 标准。宿主配置可能变化，增加宿主或遇到不匹配时重新查阅对应资料。

- [Agent Skills 规范](https://agentskills.io/specification)
- [Skills CLI 命令与安装目标](https://github.com/vercel-labs/skills)
- [Codex Skills](https://developers.openai.com/codex/skills)
- [Codex MCP](https://developers.openai.com/codex/mcp)
- [Codex Hooks](https://developers.openai.com/codex/hooks/)
- [Claude Code Skills](https://code.claude.com/docs/en/skills)
- [Claude Code MCP](https://code.claude.com/docs/en/mcp)
- [Claude Code Hooks](https://code.claude.com/docs/en/hooks)
- [WorkBuddy 项目目录与 Skill 加载](https://www.codebuddy.cn/docs/workbuddy/From-Beginner-to-Expert-Guide/Function-Description/Project)
- [CodeBuddy MCP](https://www.codebuddy.cn/docs/cli/mcp)
- [CodeBuddy Hooks](https://www.codebuddy.cn/docs/cli/hooks)
- [ZCode MCP](https://zcode.z.ai/cn/docs/mcp-services)
- [ZCode Hooks](https://zcode.z.ai/cn/docs/hooks)
- [ZCode Skills](https://zcode.z.ai/cn/docs/skill)
- [DeepSeek 工具调用](https://api-docs.deepseek.com/guides/tool_calls)
- [DeepSeek Harness 工作区与命令](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/user/guide/index.md)
- [DeepSeek Harness MCP 插件](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/mcp/mcp-client/README.md)
- [DeepSeek Harness Hook 桥接插件](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/experimental/hooks-claude-code/README.md)
