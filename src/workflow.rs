//! 任务契约、检查点和接续，宿主执行模型与工具动作。

use crate::{
    contracts::{ChangeSet, FileChange, StudioError, StudioResult, validate_id},
    knowledge::{self, Assessment},
    memory,
    workspace::Workspace,
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Interaction {
    Discuss,
    Deliver,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Demo,
    Project,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    ModelFirst,
    SearchFirst,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Running,
    WaitingInput,
    WaitingCapability,
    Failed,
    Completed,
    Cancelled,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Context,
    Knowledge,
    Synthesis,
    Delivery,
    Validation,
    Finish,
}

/// 明确任务目标和交付集合，三种选择分别保存。
#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskContract {
    pub goal: String,
    pub interaction: Interaction,
    pub scope: Scope,
    pub strategy: Strategy,
    pub artifacts: Vec<String>,
    pub acceptance: Vec<String>,
    pub authorization_basis: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub context_refs: Vec<String>,
    #[serde(default = "default_steps")]
    pub max_steps: u64,
}

fn default_steps() -> u64 {
    64
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AcceptanceEvidence {
    pub criterion: String,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StageResult {
    pub summary: String,
    pub source_refs: Vec<String>,
    pub evidence: Vec<String>,
    pub unresolved: Vec<String>,
    #[serde(default)]
    pub assessment: Option<Assessment>,
    #[serde(default)]
    pub acceptance: Vec<AcceptanceEvidence>,
}

#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub schema_version: u32,
    pub id: String,
    pub contract: TaskContract,
    pub status: TaskStatus,
    pub stage: Stage,
    pub revision: u64,
    pub inputs: BTreeMap<String, String>,
    pub results: BTreeMap<String, StageResult>,
    pub history: Vec<StageResult>,
}

/// 每次接续返回当前任务及失效依据，宿主根据材料继续执行。
pub fn resume(workspace: &Workspace, id: &str) -> StudioResult<serde_json::Value> {
    let task = read_task(workspace, id)?;
    let inventory = memory::records(workspace)?;
    let stale: Vec<&String> = task
        .inputs
        .iter()
        .filter_map(|(id, expected)| match inventory.get(id) {
            Some(hit) if &hit.digest == expected => None,
            _ => Some(id),
        })
        .collect();
    Ok(
        serde_json::json!({"task":task,"invalidated_inputs":stale,"next_action":next_action(&task, !stale.is_empty()),"project_revision":workspace.snapshot()?.revision}),
    )
}

/// 创建任务并真实检索内部知识，保存召回记录及摘要。
pub fn start(
    workspace: &Workspace,
    id: &str,
    contract: TaskContract,
    operation_id: &str,
) -> StudioResult<serde_json::Value> {
    validate_id(id)?;
    validate_contract(&contract)?;
    validate_scope(workspace, &contract)?;
    let path = format!(".pm-studio/runs/{id}.json");
    if workspace.files(".pm-studio/runs")?.contains(&path) {
        return Err(StudioError::new(
            "TASK_EXISTS",
            id,
            "使用 task_resume 继续，或新建关联任务",
        ));
    }
    let context = memory::retrieve(workspace, &contract.goal, 20, 20000)?;
    let mut hits: Vec<String> = context.hits.iter().map(|hit| hit.id.clone()).collect();
    hits.extend(contract.context_refs.clone());
    hits.sort();
    hits.dedup();
    let inventory = memory::records(workspace)?;
    let inputs = memory::dependency_digests(&inventory, &hits)?;
    if let Some(parent) = &contract.parent_id {
        read_task(workspace, parent)?;
    }
    let task = Task {
        schema_version: 1,
        id: id.into(),
        contract,
        status: TaskStatus::Running,
        stage: Stage::Knowledge,
        revision: 1,
        inputs,
        results: BTreeMap::from([(
            "context".into(),
            StageResult {
                summary: "已检索内部知识".into(),
                source_refs: hits,
                evidence: Vec::new(),
                unresolved: Vec::new(),
                assessment: None,
                acceptance: Vec::new(),
            },
        )]),
        history: Vec::new(),
    };
    save_task(workspace, &task, operation_id, "创建任务并检索内部知识")?;
    Ok(
        serde_json::json!({"task":task,"context":context,"next_action":next_action(&task,false),"project_revision":workspace.snapshot()?.revision}),
    )
}

/// 检查点只接受当前阶段、任务修订及可解析来源，失败保留当前状态。
pub fn checkpoint(
    workspace: &Workspace,
    id: &str,
    expected_revision: u64,
    stage: Stage,
    result: StageResult,
    operation_id: &str,
) -> StudioResult<serde_json::Value> {
    let mut task = read_task(workspace, id)?;
    ensure_editable(&task, expected_revision)?;
    ensure_running(&task)?;
    if stage != task.stage || stage == Stage::Finish {
        return Err(StudioError::new(
            "STAGE_CONFLICT",
            "阶段与当前任务不一致",
            "重新读取 task_resume 后提交当前阶段",
        ));
    }
    if result.summary.trim().is_empty() {
        return Err(StudioError::new(
            "INVALID_RESULT",
            "阶段结果缺少结论",
            "提交实际执行结果",
        ));
    }
    let inventory = memory::records(workspace)?;
    if stage == Stage::Context {
        task.inputs.clear();
    } else {
        ensure_current(workspace, &task)?;
    }
    for reference in &result.source_refs {
        let hit = inventory.get(reference).ok_or_else(|| {
            StudioError::new("BROKEN_REFERENCE", reference, "先记录来源再提交结果")
        })?;
        task.inputs.insert(reference.clone(), hit.digest.clone());
    }
    if stage == Stage::Knowledge && result.source_refs.is_empty() {
        return Err(StudioError::new(
            "SOURCE_REQUIRED",
            "知识展开需引用已记录的模型推断或外部来源",
            "通过知识变更记录实际材料",
        ));
    }
    if stage == Stage::Synthesis {
        let assessment = result.assessment.as_ref().ok_or_else(|| {
            StudioError::new(
                "ASSESSMENT_REQUIRED",
                "综合阶段需结构化研讨结果",
                "填写问题、领域结构、候选方案、来源和推荐",
            )
        })?;
        knowledge::validate(workspace, assessment.clone())?;
        for id in assessment
            .model_sources
            .iter()
            .chain(&assessment.external_sources)
        {
            let hit = inventory
                .get(id)
                .ok_or_else(|| StudioError::new("BROKEN_REFERENCE", id, "补齐来源"))?;
            task.inputs.insert(id.clone(), hit.digest.clone());
        }
    }
    for acceptance in &result.acceptance {
        if !task.contract.acceptance.contains(&acceptance.criterion)
            || acceptance.evidence_refs.is_empty()
        {
            return Err(StudioError::new(
                "INVALID_ACCEPTANCE",
                &acceptance.criterion,
                "验收结果需对应契约原文并附已登记证据",
            ));
        }
        for reference in &acceptance.evidence_refs {
            if let Some(artifact) = reference.strip_prefix("artifact:") {
                if !task.contract.artifacts.iter().any(|id| id == artifact) {
                    return Err(StudioError::new(
                        "INVALID_ACCEPTANCE",
                        reference,
                        "引用本任务要求的产物",
                    ));
                }
                crate::delivery::ensure_delivered(workspace, &[artifact.into()])?;
            } else {
                let hit = inventory.get(reference).ok_or_else(|| {
                    StudioError::new("BROKEN_REFERENCE", reference, "先记录实际验收证据")
                })?;
                task.inputs.insert(reference.clone(), hit.digest.clone());
            }
        }
    }
    if stage == Stage::Validation {
        crate::delivery::ensure_delivered(workspace, &task.contract.artifacts)?;
    }
    let direct = task.inputs.keys().cloned().collect::<Vec<_>>();
    task.inputs
        .extend(memory::dependency_digests(&inventory, &direct)?);
    task.results.insert(stage_name(stage).into(), result);
    task.stage = match stage {
        Stage::Context => Stage::Knowledge,
        Stage::Knowledge => Stage::Synthesis,
        Stage::Synthesis => {
            if task.contract.artifacts.is_empty() {
                Stage::Finish
            } else {
                Stage::Delivery
            }
        }
        Stage::Delivery => Stage::Validation,
        Stage::Validation | Stage::Finish => Stage::Finish,
    };
    task.status = TaskStatus::Running;
    task.revision += 1;
    save_task(workspace, &task, operation_id, "保存阶段检查点")?;
    resume(workspace, id)
}

/// 修改范围后重新从知识阶段核对，旧结果保留到历史。
pub fn revise(
    workspace: &Workspace,
    id: &str,
    expected_revision: u64,
    contract: TaskContract,
    operation_id: &str,
) -> StudioResult<serde_json::Value> {
    validate_contract(&contract)?;
    validate_scope(workspace, &contract)?;
    let mut task = read_task(workspace, id)?;
    ensure_editable(&task, expected_revision)?;
    task.contract = contract;
    task.history
        .extend(std::mem::take(&mut task.results).into_values());
    task.inputs.clear();
    task.stage = Stage::Context;
    task.status = TaskStatus::Running;
    task.revision += 1;
    save_task(
        workspace,
        &task,
        operation_id,
        "更新任务范围并使阶段结果失效",
    )?;
    resume(workspace, id)
}

/// 等待、失败和取消保存明确原因，恢复不会抹去已有结果。
pub fn set_status(
    workspace: &Workspace,
    id: &str,
    expected_revision: u64,
    status: TaskStatus,
    reason: String,
    operation_id: &str,
) -> StudioResult<serde_json::Value> {
    let mut task = read_task(workspace, id)?;
    if status == TaskStatus::Cancelled
        && task.revision >= task.contract.max_steps
        && task.revision == expected_revision
        && !matches!(task.status, TaskStatus::Completed | TaskStatus::Cancelled)
    {
        // 预算耗尽仍允许用户停止任务。
    } else {
        ensure_editable(&task, expected_revision)?;
    }
    if status == TaskStatus::Completed || reason.trim().is_empty() {
        return Err(StudioError::new(
            "INVALID_STATUS",
            "完成只能通过 task_finish，状态变化需理由",
            "提供等待、取消或失败原因",
        ));
    }
    task.status = status;
    task.history.push(StageResult {
        summary: reason,
        source_refs: Vec::new(),
        evidence: Vec::new(),
        unresolved: Vec::new(),
        assessment: None,
        acceptance: Vec::new(),
    });
    task.revision += 1;
    save_task(workspace, &task, operation_id, "更新任务运行状态")?;
    resume(workspace, id)
}

/// 完成前核对输入修订、实际产物和验收记录，再生成可读接续摘要。
pub fn finish(
    workspace: &Workspace,
    id: &str,
    expected_revision: u64,
    operation_id: &str,
) -> StudioResult<serde_json::Value> {
    let mut task = read_task(workspace, id)?;
    ensure_editable(&task, expected_revision)?;
    ensure_running(&task)?;
    if task.stage != Stage::Finish {
        return Err(StudioError::new(
            "INCOMPLETE_TASK",
            "还有未完成阶段",
            "继续 task_resume 返回的步骤",
        ));
    }
    ensure_current(workspace, &task)?;
    crate::delivery::ensure_delivered(workspace, &task.contract.artifacts)?;
    if !task.results.contains_key("synthesis") {
        return Err(StudioError::new(
            "INCOMPLETE_TASK",
            "缺少综合结果",
            "记录综合与任务验收结论",
        ));
    }
    if task
        .results
        .values()
        .any(|result| !result.unresolved.is_empty())
    {
        return Err(StudioError::new(
            "UNRESOLVED_TASK",
            id,
            "修订任务并解决阻塞项，或在契约中明确缩小范围",
        ));
    }
    for criterion in &task.contract.acceptance {
        if !task.results.values().any(|result| {
            result
                .acceptance
                .iter()
                .any(|evidence| &evidence.criterion == criterion)
        }) {
            return Err(StudioError::new(
                "ACCEPTANCE_INCOMPLETE",
                criterion,
                "提交逐条验收依据后完成",
            ));
        }
    }
    task.status = TaskStatus::Completed;
    task.revision += 1;
    let summary = format!(
        "# {}\n\n任务 `{}` 已完成。\n\n## 本轮结果\n\n{}\n\n## 后续接续\n\n读取项目当前修订与知识，基于本任务建立关联增量。\n",
        task.contract.goal,
        task.id,
        task.results
            .values()
            .map(|result| format!("- {}", result.summary))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let changes = vec![
        FileChange {
            path: format!(".pm-studio/runs/{id}.json"),
            content: serde_json::to_string_pretty(&task)?,
        },
        FileChange {
            path: workspace.data_path(&format!("handoffs/{id}.md")),
            content: summary,
        },
    ];
    let receipt = workspace.commit(ChangeSet {
        operation_id: operation_id.into(),
        expected_revision: workspace.snapshot()?.revision,
        reason: "任务完成与接续摘要".into(),
        changes,
    })?;
    Ok(serde_json::json!({"task":task,"receipt":receipt}))
}

pub fn read_task(workspace: &Workspace, id: &str) -> StudioResult<Task> {
    validate_id(id)?;
    let task: Task = serde_json::from_str(&workspace.read(&format!(".pm-studio/runs/{id}.json"))?)?;
    if task.schema_version != 1 || task.id != id {
        return Err(StudioError::new("INVALID_TASK", id, "核对任务版本和 ID"));
    }
    Ok(task)
}

fn save_task(
    workspace: &Workspace,
    task: &Task,
    operation_id: &str,
    reason: &str,
) -> StudioResult<()> {
    workspace.commit(ChangeSet {
        operation_id: operation_id.into(),
        expected_revision: workspace.snapshot()?.revision,
        reason: reason.into(),
        changes: vec![FileChange {
            path: format!(".pm-studio/runs/{}.json", task.id),
            content: serde_json::to_string_pretty(task)?,
        }],
    })?;
    Ok(())
}

fn validate_contract(contract: &TaskContract) -> StudioResult<()> {
    if contract.goal.trim().is_empty()
        || contract.authorization_basis.trim().is_empty()
        || contract.acceptance.is_empty()
    {
        return Err(StudioError::new(
            "INVALID_CONTRACT",
            "目标、授权依据和验收条件不能为空",
            "根据用户要求填写任务契约",
        ));
    }
    for id in &contract.artifacts {
        validate_id(id)?;
    }
    if contract.max_steps < 4
        || contract.max_steps > 500
        || contract.acceptance.len() > 100
        || contract
            .acceptance
            .iter()
            .any(|item| item.trim().is_empty())
        || contract.goal.len() > 20_000
    {
        return Err(StudioError::new(
            "INVALID_CONTRACT",
            "任务预算或验收超限",
            "使用 4 至 500 步、1 至 100 条非空验收及有界目标",
        ));
    }
    if contract.interaction == Interaction::Deliver && contract.artifacts.is_empty() {
        return Err(StudioError::new(
            "INVALID_CONTRACT",
            "交付任务未指定产物",
            "列出本次需要的产物 ID",
        ));
    }
    for id in &contract.context_refs {
        validate_id(id)?;
    }
    if let Some(parent) = &contract.parent_id {
        validate_id(parent)?;
    }
    Ok(())
}

fn validate_scope(workspace: &Workspace, contract: &TaskContract) -> StudioResult<()> {
    let valid = matches!(
        (workspace.config().mode, contract.scope),
        (crate::workspace::ProjectMode::Demo, Scope::Demo)
            | (crate::workspace::ProjectMode::Project, Scope::Project)
    );
    if !valid {
        return Err(StudioError::new(
            "SCOPE_CONFLICT",
            "任务范围与工作区维护模式不一致",
            "独立 Demo 使用单独工作区，转长期先执行 project_promote",
        ));
    }
    Ok(())
}

fn ensure_editable(task: &Task, revision: u64) -> StudioResult<()> {
    if task.revision != revision {
        return Err(StudioError::new(
            "REVISION_CONFLICT",
            "任务修订不一致",
            "重新读取任务",
        ));
    }
    if matches!(task.status, TaskStatus::Completed | TaskStatus::Cancelled) {
        return Err(StudioError::new(
            "TASK_CLOSED",
            &task.id,
            "为新请求创建关联任务",
        ));
    }
    if task.revision >= task.contract.max_steps {
        return Err(StudioError::new(
            "BUDGET_EXHAUSTED",
            &task.id,
            "保存结果并创建范围更明确的关联任务",
        ));
    }
    Ok(())
}

fn ensure_running(task: &Task) -> StudioResult<()> {
    if task.status != TaskStatus::Running {
        return Err(StudioError::new(
            "TASK_WAITING",
            &task.id,
            "先解决等待条件并通过 task_status 恢复 running",
        ));
    }
    Ok(())
}

fn ensure_current(workspace: &Workspace, task: &Task) -> StudioResult<()> {
    let inventory = memory::records(workspace)?;
    for (id, expected) in &task.inputs {
        if inventory.get(id).is_none_or(|hit| &hit.digest != expected) {
            return Err(StudioError::new(
                "STALE_INPUT",
                id,
                "通过 task_revise 重新核对变化后的知识",
            ));
        }
    }
    Ok(())
}

fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Context => "context",
        Stage::Knowledge => "knowledge",
        Stage::Synthesis => "synthesis",
        Stage::Delivery => "delivery",
        Stage::Validation => "validation",
        Stage::Finish => "finish",
    }
}

fn next_action(task: &Task, stale: bool) -> serde_json::Value {
    let stage = if stale { Stage::Context } else { task.stage };
    let instruction = match stage {
        Stage::Context => "检索内部知识，读取当前决定和原始资料，再提交上下文检查点。",
        Stage::Knowledge => match task.contract.strategy {
            Strategy::ModelFirst => {
                "先展开成熟领域的角色、实体、流程、状态、异常和取舍，再针对时效与关键假设外部核验。将推断与实际来源分别记入知识。"
            }
            Strategy::SearchFirst => {
                "从内部知识缺口生成检索问题，获取外部资料，再用模型补全领域结构。记录实际来源和访问失败。"
            }
        },
        Stage::Synthesis => {
            if task.contract.interaction == Interaction::Discuss {
                "给出已展开的业务结构、建议和理由，与用户讨论项目差异，记录决定与未决问题。"
            } else {
                "在任务授权内自主综合，记录默认假设和取舍，按指定范围继续交付。"
            }
        }
        Stage::Delivery => {
            "按任务产物集合生成文件，保留需求引用、业务内容和设计约束，登记产物与输入摘要。"
        }
        Stage::Validation => {
            "运行产物检查和实际交互检查，报告绑定文件摘要与执行证据，失败时修复并重试。"
        }
        Stage::Finish => "调用 task_finish 核对完成条件并保存接续摘要。",
    };
    let methods = match stage {
        Stage::Context => vec!["context-intake"],
        Stage::Knowledge => vec!["knowledge-expansion", "market-research"],
        Stage::Synthesis => vec!["assumption-review"],
        Stage::Delivery => vec!["spec-plan", "prototype-plan"],
        Stage::Validation => vec!["implementation-alignment"],
        Stage::Finish => vec!["handoff"],
    };
    serde_json::json!({"stage":stage,"instruction":instruction,"strategy":task.contract.strategy,"scope":task.contract.scope,"stale":stale,"task_revision":task.revision,"inputs":task.inputs,"methods":methods,"capabilities":if stage==Stage::Knowledge{vec!["search"]}else if stage==Stage::Validation{vec!["browser","code"]}else{vec![]},"resume_condition":if stale{"先调用 task_revise，重新建立上下文"}else if task.status!=TaskStatus::Running{"核对终态或解决等待条件"}else{"提交当前阶段的真实结果"},"result_schema":{"summary":"实际结果","source_refs":"已记录来源 ID","assessment":"synthesis 阶段必须填写结构化综合结果","acceptance":"逐条契约验收及 evidence_refs","evidence":"实际执行证据","unresolved":"仍未解决的阻塞问题"},"terminal":matches!(task.status,TaskStatus::Completed|TaskStatus::Cancelled)})
}
