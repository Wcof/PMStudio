# PM Studio

本地产品工作空间，支持与 Agent 深度研讨、直接交付和持续迭代。Rust 核心保存项目、知识、决定、任务与验证结果，模型推理和外部工具由当前 Agent 执行。

[安装与接入](INSTALL.md) · [方法目录](methods/README.md) · [完整设计](docs/pm-studio-v2-design.md) · [架构展示](docs/pm-studio-upgrade-plan.html) · [当前进度](ROADMAP.md) · [English](README.en.md)

## 使用方式

在产品项目目录安装通用前置 [pm-studio Skill](.agents/skills/pm-studio/SKILL.md)，让 Agent 按随包指引检查程序、初始化并使用项目。

安装入口需要 Node.js 22.20 或更新版本。首次构建 PM Studio 程序需要 Git 和 Rust 1.89 或更新版本，Agent 会按安装指引检查环境。

```sh
npx skills add Wcof/PMStudio --skill pm-studio
```

可用 `--agent codex`、`--agent claude-code`、`--agent codebuddy` 等选择宿主，WorkBuddy 使用项目的 `.codebuddy/skills/`。使用 DeepSeek 的 Agent 按实际宿主接入。前置 Skill 支持按需读取安装与任务协议，当前可用工具决定使用 CLI 或 MCP。安装位置、原生导入和 GitHub 分发命令见 [安装说明](INSTALL.md)。

安装后可直接告诉 Agent “用 PM Studio 讨论商城成熟方案”“根据当前规则直接生成一页 Demo”或“将退货期限改为 15 天，更新相关规格与页面”。Agent 先检索内部知识，按需读取方法，通过阶段检查点推进。

| 选择 | 对行为的影响 |
| --- | --- |
| 研讨 / 直接交付 | 控制用户参与节点与自主完成的范围 |
| Demo / 持续项目 | 控制交付范围与后续维护关系 |
| 模型主导 / 搜索主导 | 控制知识展开与外部研究顺序 |

三种选择独立保存。模型知识、用户声明、项目材料、互联网观察和实现证据分别记录来源。当前项目中的决定、引用关系与产物摘要供后续会话继续使用。

## 本地运行

需要 Rust 1.89 或更新版本。

```sh
cargo build --locked --release
./target/release/pm-studio --version
./target/release/pm-studio tools
./target/release/pm-studio --root /absolute/path/to/project serve
```

CLI 与 MCP 使用同一接口。CLI 的 `call TOOL --input JSON` 返回 JSON，`@FILE` 读取输入文件，`-` 从标准输入读取。首次初始化的示例见安装文档。

## 核心模块

| 模块 | 实际职责 |
| --- | --- |
| workspace | 项目配置、路径约束、锁、修订、恢复事务、V1 导入与范围转换 |
| workflow | 任务契约、知识失效、阶段检查点、等待、接续与逐条验收 |
| knowledge | 内求、外求与综合结果的结构和来源校验 |
| delivery | 产物登记、内容检查、证据摘要、影响分析、原型与实现对齐 |
| memory | Markdown 记录、来源、决定替代、项目和个人库检索、经验沉淀 |
| capabilities | 52 项方法与 103 份参考的按需读取、版本校验、工具匹配和具体接入计划 |

项目配置位于 `.pm-studio/project.json`，任务与事务记录位于 `.pm-studio/`。默认业务目录为 `pm/`，知识使用 YAML frontmatter 与 Markdown，产物、回执及任务使用有版本的 JSON。个人 Markdown 知识库通过注册根目录检索，经验沉淀保留来源快照和独立提交回执。

产物登记必须提供生成时的 `input_digests`，记录直接来源与传递依赖的摘要。来源变更后旧产物和旧检查自动标记过期。单文件上限 4 MiB，变更集 8 MiB，项目数据和个人笔记集合各 64 MiB，个人库根必须存在且互不重叠。

多文件交付通过 `supporting_files` 绑定源码和资源，`prototype_pages` 将页面 ID 对应到实际 HTML 或浏览器导出的 DOM 快照。任一声明文件变化会使检查过期。`import_discover` 识别 V1 规则块和 setup 凭据，返回配置冲突、文件盘点及导入批次。`import_prepare` 保留原文，映射事实、规则、验收、决定和假设，重复摄入保留首次来源及已有核对状态。

## 验证与开发

```sh
cargo fmt --check
cargo check --locked
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python3.11 -m unittest tests.test_post_generation_hook tests.test_repository_contract -q
```

Rust 行为测试覆盖实际 CLI、stdio MCP、八种任务契约、重试、锁、修订冲突、中断恢复、知识替代、原型完成门禁、V1 导入与个人库沉淀。Python 命令执行保留的 V1 回归。宿主与真实模型的实测范围、未完成验收和质量报告状态统一记录在 ROADMAP。

## 参考来源

设计借鉴 PM Brain、phuryn PM Skills、Anthropic Product Management、Dean Peters Product Manager Skills、EthanSMC PM Skills、ChatPRD、LLM Wiki 与 Obsidian 的工作流和文件组织。固定修订、许可和采用方式见完整设计第 13 节。MCP 使用官方 Rust SDK。

## V1 迁移对照

以下链接保留原有业务材料和检查基线。2.0 入口通过 MCP 或 CLI 按需读取方法，安装时用 `--skill pm-studio` 选择前置入口，迁移对照用于查阅旧能力来源。

<details>
<summary>查看全部 52 项来源映射</summary>

| V1 材料 | PM Studio 方法 |
| --- | --- |
| [/pm-setup](skills/setup/pm-setup/SKILL.md) | [workspace-setup](methods/workspace-setup/method.md) |
| [/pm-need](skills/discovery/pm-need/SKILL.md) | [task-orchestration](methods/task-orchestration/method.md) |
| [/pm-parallel](skills/discovery/pm-parallel/SKILL.md) | [task-collaboration](methods/task-collaboration/method.md) |
| [/pm-conflict-resolver](skills/utility/pm-conflict-resolver/SKILL.md) | [conflict-recovery](methods/conflict-recovery/method.md) |
| [/pm-collect](skills/discovery/pm-collect/SKILL.md) | [context-intake](methods/context-intake/method.md) |
| [/pm-refine](skills/discovery/pm-refine/SKILL.md) | [knowledge-expansion](methods/knowledge-expansion/method.md) |
| [/pm-grill](skills/discovery/pm-grill/SKILL.md) | [assumption-review](methods/assumption-review/method.md) |
| [/pm-assumption](skills/discovery/pm-assumption/SKILL.md) | [assumption-analysis](methods/assumption-analysis/method.md) |
| [/pm-ideation](skills/discovery/pm-ideation/SKILL.md) | [option-generation](methods/option-generation/method.md) |
| [/pm-interview](skills/discovery/pm-interview/SKILL.md) | [interview-design](methods/interview-design/method.md) |
| [/pm-market](skills/discovery/pm-market/SKILL.md) | [market-research](methods/market-research/method.md) |
| [/pm-persona](skills/discovery/pm-persona/SKILL.md) | [persona](methods/persona/method.md) |
| [/pm-businessmodel](skills/discovery/pm-businessmodel/SKILL.md) | [business-model](methods/business-model/method.md) |
| [/pm-strategy](skills/discovery/pm-strategy/SKILL.md) | [strategy](methods/strategy/method.md) |
| [/pm-vision](skills/discovery/pm-vision/SKILL.md) | [product-vision](methods/product-vision/method.md) |
| [/pm-positioning](skills/discovery/pm-positioning/SKILL.md) | [positioning](methods/positioning/method.md) |
| [/pm-pestle](skills/discovery/pm-pestle/SKILL.md) | [macro-analysis](methods/macro-analysis/method.md) |
| [/pm-ost](skills/discovery/pm-ost/SKILL.md) | [opportunity-map](methods/opportunity-map/method.md) |
| [/pm-metrics](skills/discovery/pm-metrics/SKILL.md) | [metrics-design](methods/metrics-design/method.md) |
| [/pm-northstar](skills/discovery/pm-northstar/SKILL.md) | [north-star-review](methods/north-star-review/method.md) |
| [/pm-prd](skills/delivery/pm-prd/SKILL.md) | [spec-plan](methods/spec-plan/method.md) |
| [/pm-aiprd](skills/delivery/pm-aiprd/SKILL.md) | [engineering-spec](methods/engineering-spec/method.md) |
| [/pm-humanprd](skills/delivery/pm-humanprd/SKILL.md) | [review-spec](methods/review-spec/method.md) |
| [/pm-stories](skills/delivery/pm-stories/SKILL.md) | [stories](methods/stories/method.md) |
| [/pm-sketch](skills/visualization/pm-sketch/SKILL.md) | [prototype-plan](methods/prototype-plan/method.md) |
| [/pm-ia](skills/visualization/pm-ia/SKILL.md) | [information-architecture](methods/information-architecture/method.md) |
| [/pm-flow](skills/visualization/pm-flow/SKILL.md) | [process-flow](methods/process-flow/method.md) |
| [/pm-state](skills/visualization/pm-state/SKILL.md) | [state-model](methods/state-model/method.md) |
| [/pm-journey](skills/visualization/pm-journey/SKILL.md) | [journey-map](methods/journey-map/method.md) |
| [/pm-wireframe](skills/visualization/pm-wireframe/SKILL.md) | [wireframe](methods/wireframe/method.md) |
| [/pm-align](skills/delivery/pm-align/SKILL.md) | [implementation-alignment](methods/implementation-alignment/method.md) |
| [/pm-premortem](skills/delivery/pm-premortem/SKILL.md) | [delivery-risk-review](methods/delivery-risk-review/method.md) |
| [/pm-prioritize](skills/delivery/pm-prioritize/SKILL.md) | [prioritization](methods/prioritization/method.md) |
| [/pm-roadmap](skills/delivery/pm-roadmap/SKILL.md) | [outcome-roadmap](methods/outcome-roadmap/method.md) |
| [/pm-sprint](skills/delivery/pm-sprint/SKILL.md) | [iteration-plan](methods/iteration-plan/method.md) |
| [/pm-triage](skills/delivery/pm-triage/SKILL.md) | [issue-triage](methods/issue-triage/method.md) |
| [/pm-release](skills/delivery/pm-release/SKILL.md) | [release-material](methods/release-material/method.md) |
| [/pm-retro](skills/delivery/pm-retro/SKILL.md) | [retrospective](methods/retrospective/method.md) |
| [/pm-meeting](skills/delivery/pm-meeting/SKILL.md) | [meeting-synthesis](methods/meeting-synthesis/method.md) |
| [/pm-stakeholder](skills/delivery/pm-stakeholder/SKILL.md) | [stakeholder-plan](methods/stakeholder-plan/method.md) |
| [/pm-okr](skills/delivery/pm-okr/SKILL.md) | [objective-plan](methods/objective-plan/method.md) |
| [/pm-experiment](skills/delivery/pm-experiment/SKILL.md) | [experiment-plan](methods/experiment-plan/method.md) |
| [/pm-abtest](skills/delivery/pm-abtest/SKILL.md) | [experiment-evaluation](methods/experiment-evaluation/method.md) |
| [/pm-cohort](skills/delivery/pm-cohort/SKILL.md) | [cohort-analysis](methods/cohort-analysis/method.md) |
| [/pm-sql](skills/delivery/pm-sql/SKILL.md) | [query-design](methods/query-design/method.md) |
| [/pm-pricing](skills/delivery/pm-pricing/SKILL.md) | [pricing-analysis](methods/pricing-analysis/method.md) |
| [/pm-gtm](skills/delivery/pm-gtm/SKILL.md) | [go-to-market](methods/go-to-market/method.md) |
| [/pm-battlecard](skills/delivery/pm-battlecard/SKILL.md) | [competitive-brief](methods/competitive-brief/method.md) |
| [/pm-legal](skills/utility/pm-legal/SKILL.md) | [compliance-review](methods/compliance-review/method.md) |
| [/pm-summary](skills/utility/pm-summary/SKILL.md) | [summary](methods/summary/method.md) |
| [/pm-handoff](skills/delivery/pm-handoff/SKILL.md) | [handoff](methods/handoff/method.md) |
| [/pm-skillauthor](skills/discovery/pm-skillauthor/SKILL.md) | [method-maintenance](methods/method-maintenance/method.md) |

</details>

## 许可

PM Studio 采用 MIT 许可证，历史作者归属保留在 [LICENSE](LICENSE) 中。随仓库提供的 Repository Quality Guard 工程技能遵循其目录内的 [Apache-2.0 许可证](.agents/skills/repository-quality-guard/LICENSE)。
