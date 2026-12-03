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
| WorkBuddy | `--agent codebuddy` 写入项目 `.codebuddy/skills/pm-studio/`，WorkBuddy 官方项目文档声明读取该目录 | 检查当前命令和 MCP 工具后选择 |
| Cursor、Cline、OpenCode 等 | 使用 Skills CLI 的当前对应 `--agent` 目标 | 按当前可见工具选择 CLI 或 MCP |
| 使用 DeepSeek 的 Agent | 使用实际宿主的安装目标，沿用该宿主的 Skill 发现方式 | 宿主执行 CLI 或 MCP，模型名称不决定安装目录 |
| DeepSeek Harness | 可先用 `--agent universal` 将文件放到项目 `.agents/skills/pm-studio/`，再明确让会话读取其中 `SKILL.md` | 官方说明支持工作区文件和命令，可据此使用 CLI；自动发现方式需按实际版本核对 |
| 其他可读文件的 Agent | 使用宿主文档规定的 Skill 导入入口，或让 Agent 读取安装后的 `SKILL.md` | 有命令用 CLI，有已配置 MCP 用 MCP |

`universal` 表示共享文件安装位置。宿主是否自动读取，取决于其 Skill 发现机制。原生导入时携带整个 `pm-studio/` 文件夹及 `references/`。

安装后可直接提出“用 PM Studio 讨论商城方案”或“接续这个产品，直接更新规格和原型”。若宿主尚未发现 Skill，重新加载会话，或明确提供已安装的 `SKILL.md` 路径让 Agent 读取。

## MCP 配置示例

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
- [Claude Code Skills](https://code.claude.com/docs/en/skills)
- [Claude Code MCP](https://code.claude.com/docs/en/mcp)
- [WorkBuddy 项目目录与 Skill 加载](https://www.codebuddy.cn/docs/workbuddy/From-Beginner-to-Expert-Guide/Function-Description/Project)
- [DeepSeek 工具调用](https://api-docs.deepseek.com/guides/tool_calls)
- [DeepSeek Harness 工作区与命令](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/user/guide/index.md)
