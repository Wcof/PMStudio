//! 规格与实现逐条对齐，输出建议及实际证据，采纳由知识决定控制。

use crate::{
    contracts::{StudioError, StudioResult, digest},
    memory::{self, RecordKind, RecordStatus},
    workspace::Workspace,
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AlignmentInput {
    pub items: Vec<AlignmentItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AlignmentItem {
    pub requirement_ref: String,
    pub implementation: ImplementationStatus,
    pub code_path: Option<String>,
    pub code_line: Option<usize>,
    pub test_evidence: Option<String>,
    pub difference: String,
    pub recommendation: String,
    pub accepted_decision: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImplementationStatus {
    Unknown,
    Partial,
    Implemented,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TestEvidence {
    command: String,
    exit_code: i32,
    checks: Vec<String>,
    observed_output: String,
}

pub fn check(workspace: &Workspace, input: AlignmentInput) -> StudioResult<serde_json::Value> {
    if input.items.is_empty() || input.items.len() > 100 {
        return Err(StudioError::new(
            "INVALID_ALIGNMENT",
            "条款数量超限",
            "提交 1 至 100 条规格对齐结果",
        ));
    }
    let records = memory::records(workspace)?;
    let mut items = Vec::new();
    for item in input.items {
        let requirement = records.get(&item.requirement_ref).ok_or_else(|| {
            StudioError::new(
                "BROKEN_REFERENCE",
                &item.requirement_ref,
                "引用当前规格条款记录",
            )
        })?;
        let mut code_digest = None;
        if let Some(path) = &item.code_path {
            let content = workspace.read(path)?;
            let line = item
                .code_line
                .ok_or_else(|| StudioError::new("INVALID_ALIGNMENT", path, "指定代码的有效行号"))?;
            if line == 0 || line > content.lines().count() {
                return Err(StudioError::new(
                    "INVALID_ALIGNMENT",
                    path,
                    "代码行号超出文件范围",
                ));
            }
            code_digest = Some(digest(content.as_bytes()));
        }
        let mut test_digest = None;
        if let Some(path) = &item.test_evidence {
            let content = workspace.read(path)?;
            let evidence: TestEvidence = serde_json::from_str(&content)?;
            if evidence.command.trim().is_empty()
                || evidence.exit_code != 0
                || evidence.checks.is_empty()
                || evidence.observed_output.trim().is_empty()
            {
                return Err(StudioError::new(
                    "INVALID_EVIDENCE",
                    path,
                    "提供实际命令、通过结果、检查项与观测输出",
                ));
            }
            test_digest = Some(digest(content.as_bytes()));
        }
        if item.implementation == ImplementationStatus::Implemented
            && (code_digest.is_none() || test_digest.is_none())
        {
            return Err(StudioError::new(
                "IMPLEMENTATION_UNVERIFIED",
                &item.requirement_ref,
                "已实现状态需要代码位置及真实运行报告",
            ));
        }
        if let Some(id) = &item.accepted_decision {
            let decision = records
                .get(id)
                .ok_or_else(|| StudioError::new("BROKEN_REFERENCE", id, "记录用户采纳的决定"))?;
            if decision.record.kind != RecordKind::Decision
                || decision.record.status != RecordStatus::Accepted
            {
                return Err(StudioError::new(
                    "DECISION_BASIS_REQUIRED",
                    id,
                    "只有当前已采纳决定可以作为规格更新依据",
                ));
            }
        }
        items.push(serde_json::json!({"requirement_digest":requirement.digest,"code_digest":code_digest,"test_digest":test_digest,"item":item}));
    }
    Ok(
        serde_json::json!({"items":items,"project_revision":workspace.snapshot()?.revision,"next_action":"差异经采纳决定确认后，通过 changes_prepare 更新相关知识和规格，再重新登记与检查产物","limitations":["文件与报告结构已核对，代码业务含义由宿主或人工逐条评阅"]}),
    )
}
