//! 内求、外求与综合结果的结构和来源检查。

use crate::{
    capabilities,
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
    /// 旧任务可读取；缺失时不能通过新的综合与完成检查。
    #[serde(default)]
    pub research: Option<Research>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Research {
    pub mode: ResearchMode,
    pub rationale: String,
    pub basis_refs: Vec<String>,
    pub comparisons: Vec<Comparison>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bundled_sources: Vec<BundledSource>,
}

/// 内置参考的确切身份；全文由目录核对，不能用模型自写材料替代。
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BundledSource {
    pub source_ref: String,
    pub method_id: String,
    pub method_version: String,
    pub reference: String,
    pub digest: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResearchMode {
    Conducted,
    Reused,
    Bundled,
    UserOffline,
    BoundedChange,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Comparison {
    pub source_ref: String,
    pub question: String,
    pub observation: String,
    pub applicability: String,
    pub decision: String,
}

/// 返回具体展开维度，搜索预算和互动方式由当前任务契约约束。
pub fn brief(goal: String, strategy: Strategy) -> serde_json::Value {
    serde_json::json!({"goal":goal,"strategy":strategy,"first":"context_search","dimensions":["角色与权限","核心实体与关系","主流程与状态","业务规则与边界","异常与恢复","成熟方案及取舍"],"order":match strategy{Strategy::ModelFirst=>vec!["读取内部知识","展开模型已有知识","研究相似产品的任务结构、交互及视觉取舍","综合并给出推荐"],Strategy::SearchFirst=>vec!["读取内部知识","自主开展外部研究","模型补全业务结构","综合并给出推荐"]},"provenance":"模型推断、实际外部观察、项目决定分别记录来源和适用条件"})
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
    if assessment.model_sources.is_empty() {
        return Err(StudioError::new(
            "INCOMPLETE_ASSESSMENT",
            "缺少模型展开或外部核验状态",
            "记录模型来源和结构化研究依据，检索限制不能代替研究",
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
    let research = assessment.research.as_ref().ok_or_else(|| {
        StudioError::new(
            "RESEARCH_REQUIRED",
            "缺少结构化研究依据",
            "研究相似产品并记录采用与不采用的依据；离线或局部修改需引用用户指令或既有范围",
        )
    })?;
    if research.rationale.trim().is_empty() {
        return Err(StudioError::new(
            "RESEARCH_REQUIRED",
            "缺少研究范围理由",
            "说明研究覆盖范围及剩余限制",
        ));
    }
    if research.mode != ResearchMode::Bundled && !research.bundled_sources.is_empty() {
        return Err(StudioError::new(
            "INVALID_RESEARCH",
            "内置来源只能用于 bundled 模式",
            "区分本地规范与实际外部观察",
        ));
    }
    let comparison_refs = match research.mode {
        ResearchMode::Conducted | ResearchMode::Reused => assessment.external_sources.clone(),
        ResearchMode::Bundled => {
            if !assessment.external_sources.is_empty()
                || !assessment
                    .search_limitations
                    .iter()
                    .any(|text| !text.trim().is_empty())
            {
                return Err(StudioError::new(
                    "INVALID_RESEARCH",
                    "内置规范不能冒充外部研究，且必须说明离线限制",
                    "external_sources 留空，记录真实失败或离线原因及当前竞品未核验范围",
                ));
            }
            validate_bundled_sources(&inventory, &research.bundled_sources)?
        }
        ResearchMode::UserOffline | ResearchMode::BoundedChange => {
            if research.basis_refs.is_empty() || !research.comparisons.is_empty() {
                return Err(StudioError::new(
                    "INVALID_RESEARCH",
                    "研究例外缺少依据或冒充已研究",
                    "引用明确离线指令或局部修改的既有范围；已研究材料使用 conducted/reused",
                ));
            }
            Vec::new()
        }
    };
    if matches!(
        research.mode,
        ResearchMode::Conducted | ResearchMode::Reused | ResearchMode::Bundled
    ) && research.comparisons.is_empty()
    {
        return Err(StudioError::new(
            "RESEARCH_REQUIRED",
            "缺少实际参考对照",
            "记录观察、适用条件与具体设计取舍，不以链接清单代替研究",
        ));
    }
    for comparison in &research.comparisons {
        if !comparison_refs.contains(&comparison.source_ref)
            || [
                &comparison.question,
                &comparison.observation,
                &comparison.applicability,
                &comparison.decision,
            ]
            .iter()
            .any(|text| text.trim().is_empty())
        {
            return Err(StudioError::new(
                "INVALID_RESEARCH",
                &comparison.source_ref,
                "引用已核对的来源，补齐问题、观察、适用性和取舍",
            ));
        }
    }
    for id in &research.basis_refs {
        let source = inventory
            .get(id)
            .and_then(|hit| hit.record.source.as_ref())
            .ok_or_else(|| {
                StudioError::new(
                    "INVALID_RESEARCH",
                    id,
                    "研究范围依据必须是已登记的用户指令或项目材料",
                )
            })?;
        let allowed = match research.mode {
            ResearchMode::UserOffline => source.kind == SourceKind::UserStatement,
            _ => matches!(
                source.kind,
                SourceKind::UserStatement | SourceKind::ProjectDocument
            ),
        };
        if !allowed || source.access_status != AccessStatus::Obtained {
            return Err(StudioError::new(
                "INVALID_RESEARCH",
                id,
                "不能用模型自己的推断授权跳过研究",
            ));
        }
    }
    Ok(
        serde_json::json!({"assessment":assessment,"status":"structured","limitations":if research.mode == ResearchMode::Bundled {vec!["基于随包内置规范，当前竞品未核验", "结构校验不代表业务结论或审美已被用户采纳"]} else {vec!["结构校验不代表业务结论已被用户采纳"]}}),
    )
}

/// 复用目录版本和摘要校验，将保存的来源全文与实际随包规范绑定。
fn validate_bundled_sources(
    inventory: &std::collections::BTreeMap<String, memory::ContextHit>,
    sources: &[BundledSource],
) -> StudioResult<Vec<String>> {
    if sources.is_empty() {
        return Err(StudioError::new(
            "RESEARCH_REQUIRED",
            "未提供内置来源",
            "先用 method_read 读取实际规范",
        ));
    }
    let mut ids = Vec::new();
    for source in sources {
        if source.method_id != "prototype-plan"
            || !matches!(
                source.reference.as_str(),
                "design-style.md"
                    | "design-reuse.md"
                    | "platform-web.md"
                    | "platform-mobile.md"
                    | "visual-review.md"
            )
            || ids.contains(&source.source_ref)
        {
            return Err(StudioError::new(
                "INVALID_BUNDLED_SOURCE",
                &source.source_ref,
                "引用当前设计规范，每个来源只登记一次",
            ));
        }
        let bundled = capabilities::read(
            &source.method_id,
            Some(&source.method_version),
            Some(&source.reference),
        )?;
        let hit = inventory.get(&source.source_ref).ok_or_else(|| {
            StudioError::new(
                "BROKEN_REFERENCE",
                &source.source_ref,
                "先保存读取到的规范全文",
            )
        })?;
        if !hit.record.source.as_ref().is_some_and(|metadata| {
            metadata.kind == SourceKind::ProjectDocument
                && metadata.access_status == AccessStatus::Obtained
        }) || bundled["digest"].as_str() != Some(source.digest.as_str())
            || bundled["content"].as_str().map(str::trim) != Some(hit.record.body.trim())
        {
            return Err(StudioError::new(
                "INVALID_BUNDLED_SOURCE",
                &source.source_ref,
                "保存实际 method_read 全文与回执摘要；不得修改规范或伪造已读状态",
            ));
        }
        ids.push(source.source_ref.clone());
    }
    Ok(ids)
}
