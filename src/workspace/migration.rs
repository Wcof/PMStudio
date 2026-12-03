//! V1 材料导入与 Demo 转长期，保留原文、来源和假设状态。

pub mod discovery;

use crate::{
    contracts::{ChangeSet, FileChange, StudioError, StudioResult, digest, validate_id},
    memory::{
        self, AccessStatus, KnowledgeRecord, RecordKind, RecordStatus, SourceKind, SourceMetadata,
    },
    workspace::{ProjectMode, Workspace},
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportInput {
    pub operation_id: String,
    pub expected_revision: String,
    pub paths: Vec<String>,
    pub captured_at: String,
}

/// 来源全文与分节记录一同进入预览，未知格式仍保存在原始来源中。
pub fn prepare(workspace: &Workspace, input: ImportInput) -> StudioResult<serde_json::Value> {
    validate_id(&input.operation_id)?;
    if input.paths.is_empty() || input.paths.len() > 30 || input.captured_at.trim().is_empty() {
        return Err(StudioError::new(
            "INVALID_IMPORT",
            "导入路径或日期无效",
            "指定 1 至 30 个 V1 文本材料及导入日期",
        ));
    }
    let mut records = Vec::new();
    let mut imported = Vec::new();
    for path in input.paths {
        let content = workspace.read(&path)?;
        if content.trim().is_empty() {
            return Err(StudioError::new(
                "INVALID_IMPORT",
                path,
                "导入非空 UTF-8 原始材料",
            ));
        }
        let content_digest = digest(content.as_bytes());
        let path_digest = digest(path.as_bytes());
        let source_id = format!("v1-source-{}-{}", &path_digest[..12], &content_digest[..12]);
        records.push(KnowledgeRecord {
            schema_version: 1,
            id: source_id.clone(),
            title: format!("V1 原始材料 {path}"),
            kind: RecordKind::Source,
            status: RecordStatus::Proposed,
            source_refs: vec![],
            relations: vec![],
            rationale: "按原文导入，未推断采纳状态".into(),
            revisit_when: None,
            source: Some(SourceMetadata {
                kind: SourceKind::ProjectDocument,
                locator: path.clone(),
                captured_at: input.captured_at.clone(),
                published_at: None,
                access_status: AccessStatus::Obtained,
            }),
            body: content.clone(),
        });
        let sections = if path.ends_with(".md") {
            markdown_sections(&content)
        } else {
            Vec::new()
        };
        let mut mapping = Vec::new();
        for (index, (title, body)) in sections.into_iter().enumerate() {
            if body.trim().is_empty() {
                continue;
            }
            let kind = if title.contains("假设")
                || title.contains("风险")
                || title.contains("缺口")
                || body.contains("[假设]")
                || body.contains("[待确认]")
            {
                RecordKind::Assumption
            } else if title.contains("决策") {
                RecordKind::Decision
            } else if title.contains("约束") || title.ends_with(" / 规则") {
                RecordKind::Constraint
            } else if title.ends_with(" / 事实") {
                RecordKind::Observation
            } else {
                RecordKind::Requirement
            };
            let id = format!(
                "v1-section-{}-{}-{index}",
                &path_digest[..12],
                &content_digest[..12]
            );
            mapping.push(serde_json::json!({"id":id,"heading":title,"kind":kind,"status":"proposed","conflict":body.contains("[冲突]")}));
            records.push(KnowledgeRecord {
                schema_version: 1,
                id,
                title,
                kind,
                status: RecordStatus::Proposed,
                source_refs: vec![source_id.clone()],
                relations: vec![],
                rationale: "导入原有章节，采纳状态等待本项目核对".into(),
                revisit_when: None,
                source: None,
                body,
            });
        }
        imported.push(serde_json::json!({"path":path,"digest":content_digest,"source_id":source_id,"fields":mapping}));
    }
    // 同一内容重新摄入保留首次来源日期，已有人核对的记录也不会被重新降为 proposed。
    let existing = memory::records(workspace)?;
    records.retain(|record| !existing.contains_key(&record.id));
    let mut changes = memory::prepare_records(workspace, records)?;
    let report = serde_json::json!({"schema_version":1,"sources":imported,"mapping":"全文保存为来源，二三级章节与决定、假设表格逐项映射为 proposed 记录","unknown_content":"保留在来源正文中","requires_review":["历史决定的适用范围","演示数据与假设","未验证的原型检查"]});
    let report_id = &digest(&serde_json::to_vec(&report["sources"])?)[..20];
    changes.push(FileChange {
        path: workspace.data_path(&format!("imports/{report_id}.json")),
        content: serde_json::to_string_pretty(&report)?,
    });
    let preview = workspace.prepare(&ChangeSet {
        operation_id: input.operation_id,
        expected_revision: input.expected_revision,
        reason: "导入 V1 原文与分节知识".into(),
        changes,
    })?;
    Ok(serde_json::json!({"report":report,"preview":preview}))
}

/// 解析 V1 模板的章节和表格，保留每项原文，围栏中的示例标题不参与映射。
fn markdown_sections(content: &str) -> Vec<(String, String)> {
    let mut sections = Vec::new();
    let mut parent = String::new();
    let mut title = String::new();
    let mut lines = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for line in content.lines() {
        let trimmed = line.trim_start();
        let marker = trimmed.chars().next().unwrap_or(' ');
        let count = trimmed.chars().take_while(|value| *value == marker).count();
        if matches!(marker, '`' | '~') && count >= 3 {
            if fence.is_none() {
                fence = Some((marker, count));
            } else if fence.is_some_and(|(open, length)| marker == open && count >= length) {
                fence = None;
            }
            lines.push(line);
            continue;
        }
        let heading = if fence.is_none() {
            if let Some(heading) = line.strip_prefix("## ") {
                parent = heading.into();
                Some(parent.clone())
            } else {
                line.strip_prefix("### ")
                    .map(|heading| format!("{parent} / {heading}"))
            }
        } else {
            None
        };
        if let Some(heading) = heading {
            if !title.is_empty() && !lines.join("\n").trim().is_empty() {
                sections.push((title, lines.join("\n")));
            }
            title = heading;
            lines.clear();
        } else {
            lines.push(line);
        }
    }
    if !title.is_empty() {
        sections.push((title, lines.join("\n")));
    }
    let mut mapped = Vec::new();
    for (title, body) in sections {
        // 固定表格逐行保存列名及原值，来源、理由、置信度和验证计划因此仍可逐项核对。
        let rows = body
            .lines()
            .filter(|line| line.trim_start().starts_with('|'))
            .collect::<Vec<_>>();
        if (title.contains("决策日志") || title.contains("假设清单"))
            && rows.len() > 2
            && rows[1].contains("---")
        {
            for row in &rows[2..] {
                let label = row
                    .trim_start_matches('|')
                    .split('|')
                    .next()
                    .unwrap_or("")
                    .trim();
                mapped.push((
                    format!("{title} / {label}"),
                    format!("{}\n{}\n{row}", rows[0], rows[1]),
                ));
            }
        } else {
            mapped.push((title, body));
        }
    }
    mapped
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PromoteInput {
    pub basis_ref: String,
    pub reviewed_assumptions: Vec<String>,
    pub reason: String,
}

/// 范围转换在同一提交中保存配置与核对记录，产物仍需按新任务重新验收。
pub fn promote(
    workspace: &Workspace,
    input: PromoteInput,
    operation: &str,
) -> StudioResult<serde_json::Value> {
    if workspace.config().mode != ProjectMode::Demo {
        return Err(StudioError::new(
            "SCOPE_CONFLICT",
            "当前已是持续项目",
            "直接建立后续增量任务",
        ));
    }
    let records = memory::records(workspace)?;
    let basis = records
        .get(&input.basis_ref)
        .and_then(|hit| hit.record.source.as_ref());
    if !basis.is_some_and(|source| {
        source.kind == SourceKind::UserStatement && source.access_status == AccessStatus::Obtained
    }) || input.reason.trim().is_empty()
    {
        return Err(StudioError::new(
            "DECISION_BASIS_REQUIRED",
            input.basis_ref,
            "记录用户转换范围的明确意图及理由",
        ));
    }
    for hit in records
        .values()
        .filter(|hit| hit.record.kind == RecordKind::Assumption)
    {
        if !input.reviewed_assumptions.contains(&hit.id) {
            return Err(StudioError::new(
                "ASSUMPTION_REVIEW_REQUIRED",
                &hit.id,
                "核对演示假设后列入 reviewed_assumptions",
            ));
        }
    }
    let mut config = workspace.config().clone();
    config.mode = ProjectMode::Project;
    let changes = vec![
        FileChange {
            path: ".pm-studio/project.json".into(),
            content: serde_json::to_string_pretty(&config)?,
        },
        FileChange {
            path: workspace.data_path("scope-transition.json"),
            content: serde_json::to_string_pretty(&input)?,
        },
    ];
    Ok(serde_json::to_value(workspace.commit(ChangeSet {
        operation_id: operation.into(),
        expected_revision: workspace.snapshot()?.revision,
        reason: input.reason,
        changes,
    })?)?)
}
