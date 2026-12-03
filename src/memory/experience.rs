//! 个人经验沉淀采用两个独立工作区提交，项目记录保留可重试的状态。

use crate::{
    contracts::{
        ChangeSet, CommitReceipt, FileChange, StudioError, StudioResult, digest, validate_id,
    },
    memory::{
        self, AccessStatus, KnowledgeRecord, RecordKind, RecordStatus, SourceKind, SourceMetadata,
    },
    workspace::{ProjectConfig, ProjectMode, Workspace},
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExperienceInput {
    pub id: String,
    pub personal_root: usize,
    pub source_refs: Vec<String>,
    pub title: String,
    pub body: String,
    pub authorization_ref: String,
    pub captured_at: String,
    pub initialize_target: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportPlan {
    schema_version: u32,
    id: String,
    target_root: std::path::PathBuf,
    initialize_target: bool,
    records: Vec<KnowledgeRecord>,
    target_change: Option<ChangeSet>,
    receipt: Option<CommitReceipt>,
}

pub fn prepare(
    workspace: &Workspace,
    input: ExperienceInput,
    operation: &str,
) -> StudioResult<serde_json::Value> {
    validate_id(&input.id)?;
    if input.source_refs.is_empty()
        || input.body.trim().is_empty()
        || input.title.trim().is_empty()
        || input.captured_at.trim().is_empty()
    {
        return Err(StudioError::new(
            "INVALID_EXPERIENCE",
            &input.id,
            "提供经验正文、来源与日期",
        ));
    }
    let target_root = workspace
        .config()
        .personal_roots
        .get(input.personal_root)
        .ok_or_else(|| {
            StudioError::new(
                "UNREGISTERED_ROOT",
                input.personal_root.to_string(),
                "使用已注册的个人知识库",
            )
        })?
        .canonicalize()?;
    if target_root.starts_with(workspace.root()) || workspace.root().starts_with(&target_root) {
        return Err(StudioError::new(
            "SCOPE_CONFLICT",
            target_root.display().to_string(),
            "使用与当前项目独立的个人知识库",
        ));
    }
    let inventory = memory::records(workspace)?;
    let authorization = inventory
        .get(&input.authorization_ref)
        .and_then(|hit| hit.record.source.as_ref());
    if !authorization.is_some_and(|source| {
        matches!(
            source.kind,
            SourceKind::UserStatement | SourceKind::ProjectDocument
        ) && source.access_status == AccessStatus::Obtained
    }) {
        return Err(StudioError::new(
            "DECISION_BASIS_REQUIRED",
            &input.authorization_ref,
            "关联用户沉淀意图或已配置项目规则",
        ));
    }
    let mut records = Vec::new();
    let mut source_refs = Vec::new();
    for id in input.source_refs {
        let hit = inventory
            .get(&id)
            .ok_or_else(|| StudioError::new("BROKEN_REFERENCE", &id, "读取现有知识记录"))?;
        let source_id = format!(
            "snapshot-{}",
            &digest(format!("{}:{}:{}", workspace.config().id, id, hit.digest).as_bytes())[..24]
        );
        source_refs.push(source_id.clone());
        records.push(KnowledgeRecord {
            schema_version: 1,
            id: source_id,
            title: hit.record.title.clone(),
            kind: RecordKind::Source,
            status: RecordStatus::Proposed,
            source_refs: vec![],
            relations: vec![],
            rationale: "项目知识的来源快照".into(),
            revisit_when: None,
            source: Some(SourceMetadata {
                kind: SourceKind::ProjectDocument,
                locator: format!("{}#{}@{}", workspace.root().display(), id, hit.digest),
                captured_at: input.captured_at.clone(),
                published_at: None,
                access_status: AccessStatus::Obtained,
            }),
            body: memory::serialize_record(&hit.record)?,
        });
    }
    records.push(KnowledgeRecord {
        schema_version: 1,
        id: input.id.clone(),
        title: input.title,
        kind: RecordKind::Concept,
        status: RecordStatus::Proposed,
        source_refs,
        relations: vec![],
        rationale: format!("依据 {} 沉淀", input.authorization_ref),
        revisit_when: None,
        source: None,
        body: input.body,
    });
    let path = workspace.data_path(&format!("exports/{}.json", input.id));
    if workspace.exists(&path)? {
        return Err(StudioError::new(
            "EXPORT_EXISTS",
            input.id,
            "使用 experience_apply 继续已有沉淀，新的经验使用新 ID",
        ));
    }
    let plan = ExportPlan {
        schema_version: 1,
        id: input.id,
        target_root,
        initialize_target: input.initialize_target,
        records,
        target_change: None,
        receipt: None,
    };
    save_plan(workspace, &plan, operation)?;
    Ok(serde_json::to_value(plan)?)
}

/// 先保存目标修订与具体变更，再提交目标库，最后保存项目回执。失败保留原计划。
pub fn apply(root: &Path, id: &str) -> StudioResult<serde_json::Value> {
    validate_id(id)?;
    let mut plan =
        {
            let workspace = Workspace::open(root)?;
            let plan: ExportPlan = serde_json::from_str(
                &workspace.read(&workspace.data_path(&format!("exports/{id}.json")))?,
            )?;
            if plan.schema_version != 1 || plan.id != id {
                return Err(StudioError::new(
                    "INVALID_EXPORT",
                    id,
                    "核对已准备的经验计划",
                ));
            }
            if !workspace.config().personal_roots.iter().any(|registered| {
                registered.canonicalize().ok().as_ref() == Some(&plan.target_root)
            }) {
                return Err(StudioError::new(
                    "UNREGISTERED_ROOT",
                    id,
                    "恢复原注册知识库后重试",
                ));
            }
            if plan.receipt.is_some() {
                return Ok(serde_json::to_value(plan)?);
            }
            plan
        };
    if plan.target_change.is_none() {
        let config_path = plan.target_root.join(".pm-studio/project.json");
        if !config_path.exists() {
            if !plan.initialize_target {
                return Err(StudioError::new(
                    "PROJECT_NOT_INITIALIZED",
                    plan.target_root.display().to_string(),
                    "先初始化目标库，保留项目中的待沉淀记录",
                ));
            }
            Workspace::initialize(
                &plan.target_root,
                ProjectConfig {
                    schema_version: 1,
                    id: format!(
                        "personal-{}",
                        &digest(plan.target_root.to_string_lossy().as_bytes())[..16]
                    ),
                    name: "个人产品知识库".into(),
                    mode: ProjectMode::Project,
                    data_root: "pm-studio".into(),
                    personal_roots: vec![],
                },
            )?;
        }
        let target = Workspace::open(&plan.target_root)?;
        let inventory = memory::records(&target)?;
        let mut pending = Vec::new();
        for record in &plan.records {
            if let Some(existing) = inventory.get(&record.id) {
                if record.kind != RecordKind::Source
                    || existing.record.kind != RecordKind::Source
                    || record.body != existing.record.body
                    || record.source.as_ref().map(|source| &source.locator)
                        != existing
                            .record
                            .source
                            .as_ref()
                            .map(|source| &source.locator)
                {
                    return Err(StudioError::new(
                        "EXPORT_TARGET_CONFLICT",
                        &record.id,
                        "保留目标库内容，为新经验选择不同 ID 后重新准备",
                    ));
                }
            } else {
                pending.push(record.clone());
            }
        }
        let changes = memory::prepare_records(&target, pending)?;
        let operation_id = format!(
            "export-{}",
            &digest(format!("{}:{id}", root.display()).as_bytes())[..24]
        );
        plan.target_change = Some(ChangeSet {
            operation_id,
            expected_revision: target.snapshot()?.revision,
            reason: "沉淀已选择的个人经验与来源快照".into(),
            changes,
        });
        drop(target);
        let workspace = Workspace::open(root)?;
        save_plan(
            &workspace,
            &plan,
            &format!("export-plan-{}", &digest(id.as_bytes())[..24]),
        )?;
    }
    let change = plan
        .target_change
        .clone()
        .ok_or_else(|| StudioError::new("INVALID_EXPORT", id, "目标变更缺失"))?;
    let target = Workspace::open(&plan.target_root)?;
    plan.receipt = Some(target.commit(change)?);
    drop(target);
    let workspace = Workspace::open(root)?;
    save_plan(
        &workspace,
        &plan,
        &format!("export-done-{}", &digest(id.as_bytes())[..24]),
    )?;
    Ok(serde_json::to_value(plan)?)
}

fn save_plan(workspace: &Workspace, plan: &ExportPlan, operation: &str) -> StudioResult<()> {
    workspace.commit(ChangeSet {
        operation_id: operation.into(),
        expected_revision: workspace.snapshot()?.revision,
        reason: "保存个人经验沉淀进度".into(),
        changes: vec![FileChange {
            path: workspace.data_path(&format!("exports/{}.json", plan.id)),
            content: serde_json::to_string_pretty(plan)?,
        }],
    })?;
    Ok(())
}
