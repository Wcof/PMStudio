# PM Studio

本仓库维护本地产品工作空间 PM Studio。用户已确认 [2.0 完整设计 D2](docs/pm-studio-v2-design.md)，开发按该设计推进。接手先读 [ROADMAP.md](ROADMAP.md) 获取实际进度，再读 [README.md](README.md) 获取当前可运行入口。

## 2.0 工程约定

- 产品名为 PM Studio，仓库名为 PMStudio，Rust 包和程序名为 `pm-studio`。历史格式中的 PMSkill 标识由导入器识别。
- Rust 核心按 workspace、workflow、knowledge、delivery、memory、capabilities 六个模块组织。CLI 与 MCP 共用领域实现，宿主负责模型推理和外部工具调用。
- 通用前置入口位于 `.agents/skills/pm-studio/`，按 Agent Skills 格式分发。安装、宿主选择和任务协议随入口一起携带，任务协议只在该目录的 `references/workflow.md` 维护。宿主按实际能力选择 MCP 或 CLI，模型提供方与宿主分开识别。
- 知识和决定保存为可读 Markdown，任务、配置和产物记录使用有版本的 JSON。索引可重建，检查绑定内容摘要，完成状态必须有实际证据。
- 本轮质量流程使用 [.agents/skills/repository-quality-guard/SKILL.md](.agents/skills/repository-quality-guard/SKILL.md)。新增接口前运行目录生成与能力检索，完成行为测试后执行相同基线的 audit 和 verify。Rust 额外使用 Cargo 的编译、测试、格式和 Clippy 检查，RQG 覆盖范围按实际报告声明。
- 新目录的职责见 [实施清单](docs/implementation.md)。各阶段完成后同步进度与当前使用说明，任何未完成能力保留明确状态。

## V1 迁移基线

以下规则用于尚在迁移中的 V1 方法和检查。迁移一项能力时同步调用方、测试和文档，正式路径通过验收后退役该项旧入口。历史基线的业务过程位于各 Skill 的 `SKILL.md`，回归命令见 [CI 工作流](.github/workflows/ci.yml)。

Skills are organized into bucket folders under `skills/`:

- `setup/` — 初始化配置（含知识库路径）
- `discovery/` — 需求发现（collect + refine → PMContext，支持逐维追问和自主推断）
- `delivery/` — 交付（PRD 生成 + Pre-Mortem 风险分析）
- `visualization/` — 可视化（草图生成）
- `utility/` — 通用支撑（汇总、合规、局部冲突修复）

Every skill must have a reference in the top-level `README.md`. Each bucket folder has a `README.md` that lists every skill with a one-line description, grouped into **User-invoked** and **Model-invoked**.

Every `SKILL.md` is either user-invoked (`disable-model-invocation: true`, reachable only by the human) or model-invoked (model- or user-reachable). A user-invoked skill may invoke model-invoked skills, but never another user-invoked one.

**Key change**: /pm-need supports dual refine modes. Default mode (追问模式): Agent asks PM one dimension at a time, each question with a 3-part recommended answer. `--auto` mode (自主推断模式): Agent auto-infers all 8 dimensions, zero PM involvement, advances straight to PRD + prototype + summary docs. PM's intervention points: per-dimension answers in default mode, audit gate in `--auto` mode.

## Domain docs

Single-context: `CONTEXT.md` + `docs/adr/` at repo root.


**Incremental change**: When PMContext already exists, /pm-need must use Argument-first incremental routing and default Downstream Fan-out to refresh PRD, stories, sketch prototype, and summary docs. Use `--context-only` only when the user wants to skip downstream views.

**Sketch anti-shell rule**: /pm-sketch --prototype must first create `sketch/prototype-content-plan.json`; all route pages must render business content with `data-trace-page` and `data-trace-ref`, not just navigation shells.

## Prototype Design Profile

`/pm-sketch --prototype` must read `skills/visualization/pm-sketch/references/design-style.md` and write `docs/pm-context/sketch/prototype-design-profile.json` before Pencil MCP / Simple / Scaffold implementation. Pencil MCP briefs and manifests must carry this profile; local prototypes must map it to CSS tokens, layout patterns, and UE checks.

## Runtime Completion Gate

`/pm-sketch --prototype` and `/pm-need --auto` must run `python3 hooks/post_generation.py` with their skill name and configured artifact root before claiming completion. A non-zero exit is fail-closed: report findings, keep the run incomplete, fix, and rerun the Hook.
