//! 内求、外求与综合结果的结构和来源检查。

use crate::{
    contracts::{StudioError, StudioResult},
    memory::{self, AccessStatus, SourceKind},
    workflow::Strategy,
    workspace::Workspace,
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Assessment {
    pub questions: Vec<String>,
    pub domain_model: String,
    pub model_sources: Vec<String>,
    pub external_sources: Vec<String>,
    pub options: Vec<String>,
    pub recommendation: String,
    pub conflicts: Vec<String>,
    pub search_limitations: Vec<String>,
}

/// 返回具体展开维度，搜索预算和互动方式由当前任务契约约束。
pub fn brief(goal: String, strategy: Strategy) -> serde_json::Value {
    serde_json::json!({"goal":goal,"strategy":strategy,"first":"context_search","dimensions":["角色与权限","核心实体与关系","主流程与状态","业务规则与边界","异常与恢复","成熟方案及取舍"],"order":match strategy{Strategy::ModelFirst=>vec!["读取内部知识","展开模型已有知识","针对关键事实外部核验","综合并给出推荐"],Strategy::SearchFirst=>vec!["读取内部知识","自主开展外部研究","模型补全业务结构","综合并给出推荐"]},"provenance":"模型推断、实际外部观察、项目决定分别记录来源和适用条件"})
}

/// 综合引用只能指向已登记来源，访问失败不能作为已读外部证据。
pub fn validate(workspace: &Workspace, assessment: Assessment) -> StudioResult<serde_json::Value> {
    if assessment.questions.is_empty()
        || assessment.domain_model.trim().is_empty()
        || assessment.options.is_empty()
        || assessment.recommendation.trim().is_empty()
    {
        return Err(StudioError::new(
            "INCOMPLETE_ASSESSMENT",
            "综合结果缺少问题、领域结构、候选方案或建议",
            "补齐实际分析",
        ));
    }
    if assessment.model_sources.is_empty()
        || (assessment.external_sources.is_empty() && assessment.search_limitations.is_empty())
    {
        return Err(StudioError::new(
            "INCOMPLETE_ASSESSMENT",
            "缺少模型展开或外部核验状态",
            "记录模型来源，并提供实际外部来源或说明本轮检索限制与范围理由",
        ));
    }
    let inventory = memory::records(workspace)?;
    for (references, kind) in [
        (&assessment.model_sources, SourceKind::ModelInference),
        (
            &assessment.external_sources,
            SourceKind::ExternalObservation,
        ),
    ] {
        for id in references {
            let hit = inventory
                .get(id)
                .ok_or_else(|| StudioError::new("BROKEN_REFERENCE", id, "先记录真实来源"))?;
            let source =
                hit.record.source.as_ref().ok_or_else(|| {
                    StudioError::new("INVALID_SOURCE", id, "引用带来源元数据的记录")
                })?;
            if source.kind != kind || source.access_status != AccessStatus::Obtained {
                return Err(StudioError::new(
                    "UNVERIFIED_SOURCE",
                    id,
                    "修正来源类别或记录访问限制",
                ));
            }
        }
    }
    Ok(
        serde_json::json!({"assessment":assessment,"status":"structured","limitations":["结构校验不代表业务结论已被用户采纳"]}),
    )
}
