//! Markdown 知识、来源和决定的语义校验、检索与健康检查。

pub mod experience;

use crate::{
    contracts::{FileChange, StudioError, StudioResult, digest, validate_id},
    workspace::Workspace,
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    Source,
    Requirement,
    Constraint,
    Concept,
    Observation,
    Assumption,
    Decision,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RecordStatus {
    Proposed,
    Accepted,
    Superseded,
}

#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceMetadata {
    pub kind: SourceKind,
    pub locator: String,
    pub captured_at: String,
    pub published_at: Option<String>,
    pub access_status: AccessStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    UserStatement,
    ProjectDocument,
    ExternalObservation,
    ModelInference,
    ImplementationEvidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccessStatus {
    Obtained,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Relation {
    pub kind: RelationKind,
    pub target: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    References,
    DerivedFrom,
    DependsOn,
    Supersedes,
    Contradicts,
}

/// 记录正文独立于元数据，普通编辑器修改后会进入新的项目修订。
#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeRecord {
    pub schema_version: u32,
    pub id: String,
    pub title: String,
    pub kind: RecordKind,
    pub status: RecordStatus,
    pub source_refs: Vec<String>,
    pub relations: Vec<Relation>,
    pub rationale: String,
    pub revisit_when: Option<String>,
    pub source: Option<SourceMetadata>,
    pub body: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContextHit {
    pub id: String,
    pub path: String,
    pub digest: String,
    pub score: usize,
    pub record: KnowledgeRecord,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContextBundle {
    pub hits: Vec<ContextHit>,
    pub total: usize,
    pub truncated: bool,
    pub revision: String,
}

/// 把知识格式转换成普通 YAML frontmatter 与 Markdown 正文。
pub fn serialize_record(record: &KnowledgeRecord) -> StudioResult<String> {
    let mut metadata = serde_json::to_value(record)?;
    metadata
        .as_object_mut()
        .ok_or_else(|| StudioError::new("INVALID_RECORD", "记录元数据无效", "修正记录结构"))?
        .remove("body");
    let yaml = serde_yaml_ng::to_string(&metadata)
        .map_err(|error| StudioError::new("INVALID_RECORD", error.to_string(), "修正元数据"))?;
    Ok(format!("---\n{yaml}---\n{}\n", record.body.trim()))
}

/// 解析完整记录，对格式错误给出明确定位。
pub fn parse_record(content: &str, path: &str) -> StudioResult<KnowledgeRecord> {
    let rest = content
        .strip_prefix("---\n")
        .ok_or_else(|| StudioError::new("INVALID_RECORD", path, "补齐 YAML frontmatter"))?;
    let (header, body) = rest
        .split_once("\n---\n")
        .ok_or_else(|| StudioError::new("INVALID_RECORD", path, "补齐元数据结束分隔行"))?;
    let mut metadata: serde_json::Value = serde_yaml_ng::from_str(header).map_err(|error| {
        StudioError::new(
            "INVALID_RECORD",
            format!("{path}: {error}"),
            "修正 YAML 元数据",
        )
    })?;
    metadata
        .as_object_mut()
        .ok_or_else(|| StudioError::new("INVALID_RECORD", path, "元数据必须是映射"))?
        .insert("body".into(), body.trim().into());
    let record: KnowledgeRecord = serde_json::from_value(metadata)?;
    validate_id(&record.id)?;
    if record.schema_version != 1 {
        return Err(StudioError::new(
            "SCHEMA_UNSUPPORTED",
            path,
            "使用支持该记录版本的程序",
        ));
    }
    Ok(record)
}

/// 读取项目的完整记录集，重复身份会被拒绝。
pub fn records(workspace: &Workspace) -> StudioResult<BTreeMap<String, ContextHit>> {
    let mut records = BTreeMap::new();
    for folder in ["knowledge", "decisions", "sources"] {
        for path in workspace.files(&workspace.data_path(folder))? {
            if !path.ends_with(".md") {
                continue;
            }
            let content = workspace.read(&path)?;
            let record = parse_record(&content, &path)?;
            let id = record.id.clone();
            if records
                .insert(
                    id.clone(),
                    ContextHit {
                        id: id.clone(),
                        path,
                        digest: digest(content.as_bytes()),
                        score: 0,
                        record,
                    },
                )
                .is_some()
            {
                return Err(StudioError::new(
                    "DUPLICATE_ID",
                    id,
                    "为每条记录保留唯一 ID",
                ));
            }
        }
    }
    for (path, content) in workspace.personal_files()? {
        let id = format!("personal-{}", &digest(path.as_bytes())[..20]);
        let record = KnowledgeRecord {
            schema_version: 1,
            id: id.clone(),
            title: path.clone(),
            kind: RecordKind::Source,
            status: RecordStatus::Proposed,
            source_refs: Vec::new(),
            relations: Vec::new(),
            rationale: String::new(),
            revisit_when: None,
            source: Some(SourceMetadata {
                kind: SourceKind::ProjectDocument,
                locator: path.clone(),
                captured_at: "本次文件读取".into(),
                published_at: None,
                access_status: AccessStatus::Obtained,
            }),
            body: content.clone(),
        };
        if records
            .insert(
                id.clone(),
                ContextHit {
                    id: id.clone(),
                    path,
                    digest: digest(content.as_bytes()),
                    score: 0,
                    record,
                },
            )
            .is_some()
        {
            return Err(StudioError::new(
                "DUPLICATE_ID",
                id,
                "个人库 ID 前缀由系统保留",
            ));
        }
    }
    Ok(records)
}

/// 汇总直接来源和传递依赖摘要，任务与产物共用同一依赖边界。
pub fn dependency_digests(
    inventory: &BTreeMap<String, ContextHit>,
    references: &[String],
) -> StudioResult<BTreeMap<String, String>> {
    let mut digests = BTreeMap::new();
    let mut pending = references.to_vec();
    while let Some(id) = pending.pop() {
        if digests.contains_key(&id) {
            continue;
        }
        let hit = inventory.get(&id).ok_or_else(|| {
            StudioError::new("BROKEN_REFERENCE", &id, "补齐所引用的来源和依赖记录")
        })?;
        digests.insert(id, hit.digest.clone());
        pending.extend(hit.record.source_refs.clone());
        pending.extend(
            hit.record
                .relations
                .iter()
                .filter(|relation| {
                    matches!(
                        relation.kind,
                        RelationKind::DependsOn | RelationKind::DerivedFrom
                    )
                })
                .map(|relation| relation.target.clone()),
        );
    }
    Ok(digests)
}

/// 按标题、内容、ID 与中文双字片段召回，优先返回有效决定。
pub fn retrieve(
    workspace: &Workspace,
    query: &str,
    limit: usize,
    budget: usize,
) -> StudioResult<ContextBundle> {
    if query.trim().is_empty() || !(1..=100).contains(&limit) || !(256..=200_000).contains(&budget)
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "查询、数量或预算无效",
            "使用非空查询、1 至 100 条和 256 至 200000 字符预算",
        ));
    }
    let terms = search_terms(query);
    let mut hits: Vec<ContextHit> = records(workspace)?
        .into_values()
        .filter_map(|mut hit| {
            let content =
                format!("{} {} {}", hit.id, hit.record.title, hit.record.body).to_lowercase();
            hit.score = terms
                .iter()
                .filter(|term| content.contains(term.as_str()))
                .count();
            if hit.score == 0 {
                None
            } else {
                if hit.record.status == RecordStatus::Accepted {
                    hit.score += 2;
                }
                Some(hit)
            }
        })
        .collect();
    hits.sort_by(|left, right| {
        left.path
            .starts_with("personal:")
            .cmp(&right.path.starts_with("personal:"))
            .then(
                left.record
                    .status
                    .eq(&RecordStatus::Superseded)
                    .cmp(&right.record.status.eq(&RecordStatus::Superseded)),
            )
            .then(right.score.cmp(&left.score))
            .then(left.id.cmp(&right.id))
    });
    let total = hits.len();
    hits.truncate(limit);
    let mut remaining = budget;
    let mut truncated = total > limit;
    for hit in &mut hits {
        let body: String = hit.record.body.chars().take(remaining).collect();
        truncated |= body.chars().count() < hit.record.body.chars().count();
        remaining -= body.chars().count();
        hit.record.body = body;
    }
    Ok(ContextBundle {
        hits,
        total,
        truncated,
        revision: workspace.snapshot()?.revision,
    })
}

/// 知识变更在写入前核对引用与决定依据，并维护替代记录的状态。
pub fn prepare_records(
    workspace: &Workspace,
    proposed: Vec<KnowledgeRecord>,
) -> StudioResult<Vec<FileChange>> {
    let mut inventory = records(workspace)?;
    let ids: BTreeSet<String> = proposed.iter().map(|record| record.id.clone()).collect();
    if ids.len() != proposed.len() {
        return Err(StudioError::new(
            "DUPLICATE_ID",
            "同一变更中 ID 重复",
            "合并同一记录的修改",
        ));
    }
    let mut changes = BTreeMap::new();
    let proposed_by_id: BTreeMap<String, KnowledgeRecord> = proposed
        .iter()
        .map(|record| (record.id.clone(), record.clone()))
        .collect();
    for record in proposed {
        validate_id(&record.id)?;
        if record.id.starts_with("personal-") {
            return Err(StudioError::new(
                "READ_ONLY_SCOPE",
                &record.id,
                "个人材料先作为来源引用，需要沉淀时使用独立知识库变更",
            ));
        }
        if record.schema_version != 1
            || record.title.trim().is_empty()
            || record.body.trim().is_empty()
        {
            return Err(StudioError::new(
                "INVALID_RECORD",
                &record.id,
                "补齐版本、标题和正文",
            ));
        }
        if record.kind == RecordKind::Source && record.source.is_none() {
            return Err(StudioError::new(
                "SOURCE_REQUIRED",
                &record.id,
                "填写来源类型、定位、日期与获取状态",
            ));
        }
        if record.kind != RecordKind::Source && record.source_refs.is_empty() {
            return Err(StudioError::new(
                "SOURCE_REQUIRED",
                &record.id,
                "关联用户声明、项目文档或模型推断来源",
            ));
        }
        if record.kind == RecordKind::Decision
            && record.status == RecordStatus::Accepted
            && record.rationale.trim().is_empty()
        {
            return Err(StudioError::new(
                "DECISION_BASIS_REQUIRED",
                &record.id,
                "填写采纳依据及授权来源",
            ));
        }
        if let Some(existing) = inventory.get(&record.id) {
            if existing.record.kind == RecordKind::Decision
                && existing.record.status == RecordStatus::Accepted
                && serde_json::to_value(&existing.record)? != serde_json::to_value(&record)?
            {
                return Err(StudioError::new(
                    "DECISION_IMMUTABLE",
                    &record.id,
                    "已采纳决定的变化创建新记录并使用 supersedes 关联旧决定",
                ));
            }
            if existing.record.status == RecordStatus::Superseded
                && record.status != RecordStatus::Superseded
            {
                return Err(StudioError::new(
                    "INVALID_STATUS",
                    &record.id,
                    "已替代决定保留历史，新取舍创建新决定",
                ));
            }
        } else if record.status == RecordStatus::Superseded {
            return Err(StudioError::new(
                "INVALID_STATUS",
                &record.id,
                "新记录使用 proposed 或 accepted",
            ));
        }
        let mut has_decision_basis = false;
        for reference in &record.source_refs {
            let target = proposed_by_id
                .get(reference)
                .or_else(|| inventory.get(reference).map(|hit| &hit.record));
            if let Some(target) = target
                && let Some(source) = &target.source
            {
                if source.access_status != AccessStatus::Obtained {
                    return Err(StudioError::new(
                        "UNVERIFIED_SOURCE",
                        reference,
                        "未获得的材料只能记录为访问限制",
                    ));
                }
                has_decision_basis |= matches!(
                    source.kind,
                    SourceKind::UserStatement | SourceKind::ProjectDocument
                );
            }
        }
        if record.kind == RecordKind::Decision
            && record.status == RecordStatus::Accepted
            && !has_decision_basis
        {
            return Err(StudioError::new(
                "DECISION_BASIS_REQUIRED",
                &record.id,
                "已采纳决定需引用用户指令或项目规则来源",
            ));
        }
        for reference in record
            .source_refs
            .iter()
            .chain(record.relations.iter().map(|relation| &relation.target))
        {
            if reference == &record.id
                || (!ids.contains(reference) && !inventory.contains_key(reference))
            {
                return Err(StudioError::new(
                    "BROKEN_REFERENCE",
                    reference,
                    "补齐被引用记录或修正 ID",
                ));
            }
        }
        if let Some(source) = &record.source
            && (source.locator.trim().is_empty() || source.captured_at.trim().is_empty())
        {
            return Err(StudioError::new(
                "INVALID_SOURCE",
                &record.id,
                "填写实际来源定位与获取日期",
            ));
        }
        for relation in &record.relations {
            if relation.kind == RelationKind::Supersedes {
                if ids.contains(&relation.target) {
                    return Err(StudioError::new(
                        "INVALID_SUPERSESSION",
                        &relation.target,
                        "先保存原决定，再在后续变更中替代",
                    ));
                }
                let previous = inventory.get_mut(&relation.target).ok_or_else(|| {
                    StudioError::new("BROKEN_REFERENCE", &relation.target, "补齐原决定")
                })?;
                if previous.record.kind != RecordKind::Decision
                    || record.kind != RecordKind::Decision
                    || record.status != RecordStatus::Accepted
                    || previous.record.status != RecordStatus::Accepted
                {
                    return Err(StudioError::new(
                        "INVALID_SUPERSESSION",
                        &relation.target,
                        "用已采纳的新决定替代当前已采纳决定",
                    ));
                }
                previous.record.status = RecordStatus::Superseded;
                changes.insert(previous.path.clone(), serialize_record(&previous.record)?);
            }
        }
        let folder = match record.kind {
            RecordKind::Source => "sources",
            RecordKind::Decision => "decisions",
            _ => "knowledge",
        };
        let path = workspace.data_path(&format!("{folder}/{}.md", record.id));
        if let Some(existing) = inventory.get(&record.id)
            && existing.path != path
        {
            return Err(StudioError::new(
                "RECORD_KIND_CONFLICT",
                record.id,
                "保留记录类别或创建新 ID",
            ));
        }
        changes.insert(path, serialize_record(&record)?);
    }
    Ok(changes
        .into_iter()
        .map(|(path, content)| FileChange { path, content })
        .collect())
}

/// 健康检查报告错误定位，真实不可读状态不会转换为空知识库。
pub fn health(workspace: &Workspace) -> StudioResult<serde_json::Value> {
    let mut malformed = Vec::new();
    for folder in ["knowledge", "decisions", "sources"] {
        for path in workspace.files(&workspace.data_path(folder))? {
            if !path.ends_with(".md") {
                continue;
            }
            let parsed = workspace
                .read(&path)
                .and_then(|content| parse_record(&content, &path));
            if let Err(error) = parsed {
                malformed.push(serde_json::json!({"path":path,"error":error}));
            }
        }
    }
    if !malformed.is_empty() {
        return Ok(
            serde_json::json!({"status":"invalid","findings":malformed,"next_action":"修复列出的记录后重新检查关系"}),
        );
    }
    let inventory = records(workspace)?;
    let mut findings = Vec::new();
    for hit in inventory.values() {
        for reference in hit
            .record
            .source_refs
            .iter()
            .chain(hit.record.relations.iter().map(|relation| &relation.target))
        {
            match inventory.get(reference) {
                None => findings.push(serde_json::json!({"code":"BROKEN_REFERENCE","record":hit.id,"target":reference})),
                Some(target) if target.record.status == RecordStatus::Superseded => findings.push(serde_json::json!({"code":"SUPERSEDED_REFERENCE","record":hit.id,"target":reference})),
                Some(_) => {},
            }
        }
        if hit.record.source_refs.is_empty() && hit.record.kind != RecordKind::Source {
            findings.push(serde_json::json!({"code":"SOURCE_REQUIRED","record":hit.id}));
        }
        if hit
            .record
            .relations
            .iter()
            .any(|relation| relation.kind == RelationKind::Contradicts)
        {
            findings.push(serde_json::json!({"code":"CONTRADICTION_REVIEW","record":hit.id}));
        }
    }
    Ok(
        serde_json::json!({"record_count":inventory.len(),"findings":findings,"revision":workspace.snapshot()?.revision}),
    )
}

/// 中文使用连续双字召回，英文使用单词，规则固定且可解释。
pub fn search_terms(query: &str) -> BTreeSet<String> {
    let mut terms = BTreeSet::new();
    for token in query.to_lowercase().split(|character: char| {
        !character.is_alphanumeric() && character != '-' && character != '_'
    }) {
        if token.is_empty() {
            continue;
        }
        terms.insert(token.to_string());
        let chars: Vec<char> = token.chars().collect();
        if chars.iter().any(|character| !character.is_ascii()) {
            for pair in chars.windows(2) {
                terms.insert(pair.iter().collect());
            }
        }
    }
    terms
}

/// Studio 本地同源「调研拍板」：只改 KnowledgeRecord 的 status 与 rationale，走标准 Workspace 修订。
pub fn record_decide(
    root: &std::path::Path,
    id: &str,
    decision: &str,
    rationale: Option<&str>,
) -> StudioResult<serde_json::Value> {
    let workspace = Workspace::open(root)?;
    let inventory = records(&workspace)?;
    let hit = inventory
        .get(id)
        .ok_or_else(|| StudioError::new("RECORD_NOT_FOUND", id, "刷新调研视图后重试"))?;
    let original = hit.record.clone();
    let next_status = match decision {
        "accept" => RecordStatus::Accepted,
        "supersede" | "reject" => RecordStatus::Superseded,
        other => {
            return Err(StudioError::new(
                "INVALID_INPUT",
                format!("未知 record_decide 决定 {other}"),
                "decision 使用 accept 或 supersede",
            ));
        }
    };
    let mut updated = original.clone();
    updated.status = next_status;
    let note = rationale.map(str::trim).filter(|text| !text.is_empty());
    if let Some(note) = note {
        let line = format!("人工拍板：{note}");
        updated.rationale = if original.rationale.trim().is_empty() {
            line
        } else if original.rationale.contains(&line) {
            original.rationale.clone()
        } else {
            format!("{}\n{line}", original.rationale.trim_end())
        };
    } else if updated.rationale.trim().is_empty() {
        updated.rationale = if decision == "accept" {
            "工作台人工确认采纳为事实".into()
        } else {
            "工作台人工标记驳回/替代".into()
        };
    }
    let changes = prepare_records(&workspace, vec![updated.clone()])?;
    let revision = workspace.snapshot()?.revision;
    let operation_id = format!(
        "record-decide-{}",
        &digest(format!("{id}:{decision}:{revision}").as_bytes())[..20]
    );
    let change = crate::contracts::ChangeSet {
        operation_id: operation_id.clone(),
        expected_revision: revision,
        reason: "工作台人工确认调研记录状态与 rationale".into(),
        changes,
    };
    workspace.prepare(&change)?;
    let receipt = workspace.commit(change)?;
    Ok(serde_json::json!({
        "id": id,
        "status": match next_status { RecordStatus::Accepted => "accepted", RecordStatus::Superseded => "superseded", _ => "proposed" },
        "rationale": updated.rationale,
        "operation_id": operation_id,
        "revision": receipt.revision,
    }))
}

/// 验收复盘回流：把经验写为 accepted 的 constraint 知识记录（走标准 Workspace 修订）。
pub fn retro_record(
    root: &std::path::Path,
    title: &str,
    body: &str,
) -> StudioResult<serde_json::Value> {
    let workspace = Workspace::open(root)?;
    let inventory = records(&workspace)?;
    let mut proposed = Vec::new();
    let mut source_id = inventory.keys().next().cloned();
    if source_id.is_none() {
        let id = format!(
            "retro-source-{}",
            &digest(format!("{title}:{body}").as_bytes())[..12]
        );
        proposed.push(KnowledgeRecord {
            schema_version: 1,
            id: id.clone(),
            title: "验收复盘来源".into(),
            kind: RecordKind::Source,
            status: RecordStatus::Accepted,
            source_refs: Vec::new(),
            relations: Vec::new(),
            rationale: "工作台验收复盘".into(),
            revisit_when: None,
            source: Some(SourceMetadata {
                kind: SourceKind::ProjectDocument,
                locator: "pm-studio://workbench/retro".into(),
                captured_at: "2026-12-17".into(),
                published_at: None,
                access_status: AccessStatus::Obtained,
            }),
            body: "工作台验收复盘沉淀".into(),
        });
        source_id = Some(id);
    }
    let revision = workspace.snapshot()?.revision;
    let id = format!(
        "retro-{}",
        &digest(format!("{title}:{body}:{revision}").as_bytes())[..12]
    );
    let record = KnowledgeRecord {
        schema_version: 1,
        id: id.clone(),
        title: title.trim().to_owned(),
        kind: RecordKind::Constraint,
        status: RecordStatus::Accepted,
        source_refs: vec![source_id.unwrap_or_default()],
        relations: Vec::new(),
        rationale: "工作台验收复盘沉淀，可复用于下一轮向内调研".into(),
        revisit_when: None,
        source: None,
        body: body.trim().to_owned(),
    };
    proposed.push(record);
    let changes = prepare_records(&workspace, proposed)?;
    let operation_id = format!("retro-record-{}", &digest(id.as_bytes())[..12]);
    let change = crate::contracts::ChangeSet {
        operation_id: operation_id.clone(),
        expected_revision: revision,
        reason: "工作台验收复盘沉淀为可复用经验".into(),
        changes,
    };
    workspace.prepare(&change)?;
    let receipt = workspace.commit(change)?;
    Ok(
        serde_json::json!({"id": id, "title": title.trim(), "status": "accepted", "revision": receipt.revision}),
    )
}
