//! 任务契约、检查点和接续，宿主执行模型与工具动作。

use crate::{
    contracts::{ChangeSet, FileChange, StudioError, StudioResult, validate_id},
    knowledge::{self, Assessment},
    memory,
    workspace::Workspace,
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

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
#[serde(rename_all = "snake_case")]
pub enum ActivityOutcome {
    Succeeded,
    Failed,
    Unavailable,
    Skipped,
}

/// 模型对外部工具使用的阶段声明；不冒充 Studio 的传输层观测。
#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolActivity {
    pub tool: String,
    pub outcome: ActivityOutcome,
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
    #[serde(default)]
    pub activities: Vec<ToolActivity>,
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

pub(crate) fn completion_issues(workspace: &Workspace, task: &Task) -> Vec<String> {
    if task.status == TaskStatus::Completed {
        validate_delivery(workspace, task)
            .err()
            .map(|error| error.to_string())
            .into_iter()
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    }
}

/// 每次接续返回当前任务及失效依据，宿主根据材料继续执行。
pub fn resume(workspace: &Workspace, id: &str) -> StudioResult<serde_json::Value> {
    let task = read_task(workspace, id)?;
    let inventory = memory::records(workspace)?;
    let stale = invalidated_inputs(&task, &inventory);
    let completion_issues = completion_issues(workspace, &task);
    let mut delivery_status = BTreeMap::new();
    let mut unverified = Vec::new();
    let mut rule_consumers = BTreeMap::<String, Vec<&str>>::new();
    for artifact in &task.contract.artifacts {
        let progress = crate::delivery::progress(workspace, artifact);
        if progress["state"] != "verified" {
            unverified.push(artifact);
        }
        if let Some(path) = progress["rule_contract"].as_str() {
            rule_consumers
                .entry(path.to_owned())
                .or_default()
                .push(artifact);
        }
        delivery_status.insert(artifact, progress);
    }
    Ok(serde_json::json!({
        "task":task, "invalidated_inputs":stale, "completion_issues":completion_issues,
        "delivery_status":delivery_status,
        "unverified_artifacts":unverified, "rule_consumers":rule_consumers,
        "next_action":next_action(&task, !stale.is_empty() || !completion_issues.is_empty()),
        "project_revision":workspace.snapshot()?.revision
    }))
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
    validate_parent(workspace, id, &contract)?;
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
                activities: Vec::new(),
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
        task.inputs = memory::dependency_digests(&inventory, &task.contract.context_refs)?;
    } else {
        ensure_current(workspace, &task)?;
    }
    if result.activities.len() > 64 {
        return Err(StudioError::new(
            "SIZE_LIMIT",
            "阶段工具声明超过 64 项",
            "按阶段汇总同类工具使用",
        ));
    }
    for activity in &result.activities {
        if activity.tool.is_empty()
            || activity.tool.len() > 128
            || !activity
                .tool
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.:".contains(&b))
            || activity.evidence_refs.len() > 64
        {
            return Err(StudioError::new(
                "INVALID_ACTIVITY",
                "工具声明格式无效",
                "仅保存工具标识及来源／产物 ID，不填写 URL 或凭据",
            ));
        }
        for reference in &activity.evidence_refs {
            if let Some(id) = reference.strip_prefix("artifact:") {
                if !task
                    .contract
                    .artifacts
                    .iter()
                    .any(|artifact| artifact == id)
                {
                    return Err(StudioError::new(
                        "INVALID_ACTIVITY",
                        reference,
                        "引用本任务的产物",
                    ));
                }
                crate::delivery::read_manifest(workspace, id)?;
            } else {
                let hit = inventory.get(reference).ok_or_else(|| {
                    StudioError::new("BROKEN_REFERENCE", reference, "先保存实际工具结果的来源")
                })?;
                task.inputs.insert(reference.clone(), hit.digest.clone());
            }
        }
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
            .chain(
                assessment
                    .research
                    .iter()
                    .flat_map(|research| &research.basis_refs),
            )
            .chain(assessment.research.iter().flat_map(|research| {
                research
                    .bundled_sources
                    .iter()
                    .map(|source| &source.source_ref)
            }))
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
        validate_delivery(workspace, &task)?;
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

/// 修改范围后重新核对上下文，旧结果保留到历史。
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
    validate_parent(workspace, id, &contract)?;
    memory::dependency_digests(&memory::records(workspace)?, &contract.context_refs)?;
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
        activities: Vec::new(),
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
    validate_delivery(workspace, &task)?;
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

/// 创建和修订共用关联校验，旧任务链中已有的循环同样不能继续引用。
fn validate_parent(workspace: &Workspace, id: &str, contract: &TaskContract) -> StudioResult<()> {
    let mut seen = BTreeSet::from([id.to_owned()]);
    let mut parent = contract.parent_id.clone();
    while let Some(current) = parent {
        if !seen.insert(current.clone()) {
            return Err(StudioError::new(
                "INVALID_CONTRACT",
                current,
                "选择无循环关联的父任务",
            ));
        }
        parent = read_task(workspace, &current)?.contract.parent_id;
    }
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

/// 同时检查旧版修订可能遗漏的显式上下文与已绑定的来源摘要。
pub(crate) fn invalidated_inputs<'a>(
    task: &'a Task,
    inventory: &BTreeMap<String, memory::ContextHit>,
) -> Vec<&'a String> {
    let mut stale: Vec<&String> = task
        .inputs
        .iter()
        .filter_map(|(id, expected)| match inventory.get(id) {
            Some(hit) if &hit.digest == expected => None,
            _ => Some(id),
        })
        .collect();
    if task.stage != Stage::Context {
        stale.extend(
            task.contract
                .context_refs
                .iter()
                .filter(|id| !task.inputs.contains_key(*id)),
        );
        stale.sort();
        stale.dedup();
    }
    stale
}

fn ensure_current(workspace: &Workspace, task: &Task) -> StudioResult<()> {
    if let Some(id) = invalidated_inputs(task, &memory::records(workspace)?)
        .into_iter()
        .next()
    {
        return Err(StudioError::new(
            "STALE_INPUT",
            id,
            "通过 task_revise 重新核对变化后的知识",
        ));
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

/// 验证、完成和历史接续使用相同的当前文件、用例覆盖和研究依据。
fn validate_delivery(workspace: &Workspace, task: &Task) -> StudioResult<()> {
    crate::delivery::ensure_delivered(workspace, &task.contract.artifacts)?;
    crate::delivery::ensure_acceptance(
        workspace,
        &task.contract.artifacts,
        &task.contract.acceptance,
    )?;
    let assessment = task
        .results
        .get("synthesis")
        .and_then(|result| result.assessment.clone())
        .ok_or_else(|| {
            StudioError::new(
                "RESEARCH_REQUIRED",
                &task.id,
                "修订任务，补齐综合阶段的研究依据",
            )
        })?;
    knowledge::validate(workspace, assessment.clone())?;
    if let Some(research) = &assessment.research
        && matches!(
            research.mode,
            knowledge::ResearchMode::Conducted
                | knowledge::ResearchMode::Reused
                | knowledge::ResearchMode::Bundled
        )
    {
        for id in &task.contract.artifacts {
            let manifest = crate::delivery::read_manifest(workspace, id)?;
            if let Some(plan) = &manifest.prototype_plan
                && !plan.design_refs.iter().any(|reference| {
                    research
                        .comparisons
                        .iter()
                        .any(|comparison| &comparison.source_ref == reference)
                })
            {
                return Err(StudioError::new(
                    "RESEARCH_NOT_APPLIED",
                    id,
                    "原型 design_refs 必须关联本任务实际研究的来源，并在 design_basis 说明适用取舍",
                ));
            }
        }
    }
    Ok(())
}

fn next_action(task: &Task, stale: bool) -> serde_json::Value {
    let terminal = matches!(task.status, TaskStatus::Completed | TaskStatus::Cancelled);
    let stage = if stale && !terminal {
        Stage::Context
    } else {
        task.stage
    };
    let instruction = match stage {
        Stage::Context => "检索内部知识，读取当前决定和原始资料，再提交上下文检查点。",
        Stage::Knowledge => match task.contract.strategy {
            Strategy::ModelFirst => {
                "先展开角色、实体、流程、状态与异常，再实际研究相似产品；视觉借鉴须查看界面。新设计读取 prototype-plan 的 design-reuse.md，自主选择主体系和真实资产。model_first 只改变顺序；网络不可用时用 bundled 记录确切来源、摘要和限制。"
            }
            Strategy::SearchFirst => {
                "从内部知识缺口生成检索问题，实际获取外部资料与相关界面，再补全领域结构。新设计读取 prototype-plan 的 design-reuse.md，比较任务适用性与真实资产。记录实际来源和失败；网络不可用时用 bundled 继续不依赖实时事实的设计。"
            }
        },
        Stage::Synthesis => {
            if task.contract.interaction == Interaction::Discuss {
                "给出已展开的业务结构、建议和理由，与用户讨论项目差异，记录决定与未决问题。"
            } else {
                "在任务授权内自主综合，保存默认假设、研究观察与采用取舍；设计任务还记录主体系和实际资产。提交本阶段后再批量制作，不能绕过 Studio 记录宣称交付。"
            }
        }
        Stage::Delivery => {
            "对照用户原话和 delivery_status 核实全部交付。原型统一使用内置画布，按 prototype-plan 的 canvas.md 核对单页、总览和交互，接续时用 design_snapshot 查看待处理反馈。原型先用代表数据检验首屏能否支持核心决定，复用已选组件与 Token，观察并修正后扩展。登记产物与输入摘要，独立推进未阻塞项。"
        }
        Stage::Validation => {
            "按 verification_cases 核对实际结果与证据，原型执行完整旅程、跨页状态及异常；visual_reviews 绑定截图、页面状态、视口和设计依据，记录具体观察与未解决问题。画布和 HTML 分别复审，几何检查不代替视觉。"
        }
        Stage::Finish => "调用 task_finish 核对完成条件并保存接续摘要。",
    };
    let methods = match stage {
        Stage::Context => vec!["context-intake"],
        Stage::Knowledge => vec!["knowledge-expansion", "market-research"],
        Stage::Synthesis => vec!["assumption-review"],
        Stage::Delivery => vec!["spec-plan", "prototype-plan"],
        Stage::Validation => vec!["spec-plan", "prototype-plan", "implementation-alignment"],
        Stage::Finish => vec!["handoff"],
    };
    let condition = match task.status {
        TaskStatus::Cancelled => "任务已取消。继续工作时用 parent_id 创建关联任务。",
        TaskStatus::Completed if stale => {
            "历史任务已完成，当前依据或交付验证已失效。核对 invalidated_inputs 与 completion_issues，使用 parent_id 创建关联任务并重新验证。"
        }
        TaskStatus::Completed => "任务已完成。新需求使用 parent_id 创建关联任务。",
        _ if task.revision >= task.contract.max_steps => {
            "步数预算已用尽，可通过 task_status 取消或创建关联任务。"
        }
        _ if stale => "先调用 task_revise，重新建立上下文。",
        TaskStatus::Running => "提交当前阶段的真实结果。",
        _ => "解决等待或失败原因后，通过 task_status 恢复 running。",
    };
    let active =
        task.status == TaskStatus::Running && !stale && task.revision < task.contract.max_steps;
    serde_json::json!({
        "stage":stage,"instruction":if active { instruction } else { condition },
        "strategy":task.contract.strategy,"scope":task.contract.scope,"stale":stale,
        "task_revision":task.revision,"inputs":task.inputs,"methods":if terminal { vec![] } else { methods },
        "capabilities":match (active,stage) {
            (true,Stage::Knowledge) => vec!["search"], (true,Stage::Validation) => vec!["browser","code"], _ => vec![]
        },
        "resume_condition":condition,"terminal":terminal,
        "result_schema":{"summary":"实际结果","source_refs":"已记录来源 ID","assessment":"synthesis 阶段必须填写结构化综合结果","acceptance":"逐条契约验收及 evidence_refs","evidence":"实际执行证据","unresolved":"仍未解决的阻塞问题"}
    })
}
