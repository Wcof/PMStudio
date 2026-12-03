---
name: pm-studio
description: Use when the user wants to use or set up PM Studio, discuss product requirements, create a PRD or product prototype, or continue a product iteration using saved knowledge and decisions. 适用于产品研讨、直接交付、持续迭代，以及 PM Studio 的安装和跨 Agent 接续。
license: MIT
---

# PM Studio

围绕产品持续研讨、交付和迭代。当前 Agent 负责推理、研究与工具执行，PM Studio 保存知识、决定、任务和验证证据。

## 开始

1. 确定本次产品的工作目录。已有 `.pm-studio/project.json` 时读取已有项目，新 Demo 使用独立目录。保留用户已确定的范围。
2. 检查当前可见工具和程序。已连接 PM Studio MCP 时，核对 `project_open` 返回的项目与本次目录一致。具备命令执行能力时也可使用 `pm-studio` CLI。二者使用相同工具名和参数结构。
3. 首次使用、程序缺失或接入失败时，读取 [安装与接入](references/install.md)。需要判断宿主安装目录或 MCP 配置时，读取 [宿主说明](references/hosts.md)。安装遵循用户已有授权与宿主权限。
4. 进入产品工作前读取 [任务协议](references/workflow.md)。从 MCP 工具描述或 `pm-studio tools` 获取当前参数 schema，随后打开项目、查找任务、检索内部知识。按需调用 `method_search`、`method_read` 读取方法正文及所需参考。

## 选择工作方式

三个维度独立判断，优先沿用当前任务和用户选择。

| 维度 | 选择依据 |
| --- | --- |
| `interaction` | 需要研讨用 `discuss`，希望直接输出用 `deliver` |
| `scope` | 独立试做用 `demo`，在已有产品上持续维护用 `project` |
| `strategy` | 展开成熟产品知识用 `model_first`，以外部现状和资料为起点用 `search_first` |

始终先读取内部知识。模型主导时先展开角色、流程、规则、状态和异常，再针对关键事实补外部证据。搜索主导时先研究外部材料，再综合产品结构。时效性事实需要查证，模型推断记录其适用条件与来源类型。

研讨时给出可讨论的具体业务内容和建议，集中确认影响方向的问题。直接交付时按用户已授权范围采用合理假设，保存决定及依据，完成对应产物与检查。后续变更从已有任务、来源和产物接续。

## 使用边界

- Skill 目录中的相对链接均相对于本文件或对应参考文件。安装后可独立读取，运行方法由程序提供。
- 核对实际可调用的文件、命令、MCP、搜索和浏览器能力。DeepSeek 等模型的工具执行由宿主提供。
- 宿主只能对话时，可读取本 Skill 和参考材料进行研讨并输出建议，明确文件持久化及执行状态。具备工具的宿主继续完成保存、调用和验证。
- 写入使用当前修订和稳定操作 ID。返回提交回执后读取最新状态，恢复或换宿主时重新读取上下文。
- 产物完成依据实际检查。浏览器、搜索或模型调用不可用时记录具体限制和剩余工作。
