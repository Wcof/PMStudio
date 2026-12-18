//! 编译时打包的按需方法目录，与宿主报告的实际工具能力匹配。

use crate::{
    contracts::{FileChange, StudioError, StudioResult, digest},
    memory::search_terms,
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MethodDescriptor {
    pub id: String,
    pub version: String,
    pub module: String,
    pub description: String,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub capabilities: Vec<String>,
    pub source: String,
    pub body: String,
    pub references: Vec<MethodReference>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MethodReference {
    pub id: String,
    pub description: String,
    pub content: String,
}

/// 方法随二进制分发，正文只在指定读取时返回。
pub fn catalog() -> StudioResult<Vec<MethodDescriptor>> {
    Ok(serde_json::from_str(include_str!(concat!(
        env!("OUT_DIR"),
        "/method-catalog.json"
    )))?)
}

/// 查询目标与输入，返回摘要而不注入全部方法正文。
pub fn search(query: &str, limit: usize) -> StudioResult<serde_json::Value> {
    if query.trim().is_empty() || !(1..=52).contains(&limit) {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "方法查询或数量无效",
            "提供任务目的和 1 至 52 条限制",
        ));
    }
    let mut terms = search_terms(query);
    // 中英文相邻时也保留完整 ID 和业务缩写，如「用 /pm-ia梳理」。
    terms.extend(
        query
            .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '-' && ch != '_')
            .filter(|word| word.len() >= 2 && word.bytes().any(|b| b.is_ascii_alphabetic()))
            .map(str::to_ascii_lowercase),
    );
    let mut matches = catalog()?
        .into_iter()
        .filter_map(|method| {
            // 只使用随包来源元数据中的领域词，不把历史流程或参考正文加入搜索结果。
            let vocabulary = method
                .references
                .iter()
                .find(|r| r.id == "v1-source.md")
                .and_then(|r| {
                    r.content
                        .lines()
                        .find_map(|line| line.strip_prefix("description: "))
                })
                .and_then(|line| line.split_once("mentions "))
                .map_or("", |(_, terms)| terms);
            let searchable = format!(
                "{} {} {} {} {}",
                method.id,
                method.description,
                method.inputs.join(" "),
                method.outputs.join(" "),
                vocabulary
            )
            .to_lowercase();
            let named = terms.contains(&method.id)
                || method
                    .inputs
                    .iter()
                    .any(|id| id.starts_with("pm-") && terms.contains(id));
            let score = usize::from(named) * terms.len()
                + terms
                    .iter()
                    .filter(|term| searchable.contains(term.as_str()))
                    .count();
            if score == 0 {
                None
            } else {
                Some((score, method))
            }
        })
        .collect::<Vec<_>>();
    matches.sort_by(|left, right| right.0.cmp(&left.0).then(left.1.id.cmp(&right.1.id)));
    let total = matches.len();
    matches.truncate(limit);
    Ok(
        serde_json::json!({"methods":matches.into_iter().map(|(score,method)|serde_json::json!({"id":method.id,"version":method.version,"module":method.module,"description":method.description,"inputs":method.inputs,"outputs":method.outputs,"capabilities":method.capabilities,"score":score})).collect::<Vec<_>>(),"total":total}),
    )
}

/// 读取确切版本，返回完整方法与摘要以便任务复现。
pub fn read(
    id: &str,
    version: Option<&str>,
    reference: Option<&str>,
) -> StudioResult<serde_json::Value> {
    let method = catalog()?
        .into_iter()
        .find(|method| method.id == id)
        .ok_or_else(|| {
            StudioError::new("METHOD_NOT_FOUND", id, "使用 method_search 查询可用方法")
        })?;
    if version.is_some_and(|version| version != method.version) {
        return Err(StudioError::new(
            "METHOD_VERSION_UNAVAILABLE",
            id,
            "使用当前目录版本或安装所需发布版本",
        ));
    }
    if let Some(reference) = reference {
        let item = method
            .references
            .iter()
            .find(|item| item.id == reference)
            .ok_or_else(|| {
                StudioError::new("REFERENCE_NOT_FOUND", reference, "先读取方法的参考目录")
            })?;
        return Ok(
            serde_json::json!({"method_id":method.id,"version":method.version,"reference":item.id,"description":item.description,"content":item.content,"digest":digest(item.content.as_bytes())}),
        );
    }
    let mut value = serde_json::to_value(&method)?;
    value["references"] = serde_json::json!(method.references.iter().map(|item|serde_json::json!({"id":item.id,"description":item.description,"digest":digest(item.content.as_bytes())})).collect::<Vec<_>>());
    Ok(serde_json::json!({"digest":digest(method.body.as_bytes()),"method":value}))
}

#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HostCapability {
    pub category: String,
    pub tool_name: String,
    pub available: bool,
    pub limitations: Vec<String>,
}

/// 宿主核验候选后提交具体接入方案，核心仅验证和展示方案。
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetupPlan {
    pub category: String,
    pub package: String,
    pub version: String,
    pub official_source: String,
    pub checked_at: String,
    pub source_evidence: String,
    pub working_directory: String,
    pub install: SetupCommand,
    pub configuration_changes: Vec<FileChange>,
    pub verify: SetupCommand,
    pub expected_result: String,
    pub permissions: Vec<String>,
    pub authorization_basis: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetupCommand {
    pub program: String,
    pub args: Vec<String>,
}

/// 可用性来自宿主快照，安装方案须由宿主按实际权限执行并重新验证。
pub fn match_tools(
    needs: Vec<String>,
    available: Vec<HostCapability>,
    setup_plans: Vec<SetupPlan>,
) -> StudioResult<serde_json::Value> {
    if needs.is_empty() || needs.len() > 32 || available.len() > 200 || setup_plans.len() > 32 {
        return Err(StudioError::new(
            "INVALID_CAPABILITY",
            "能力数量无效",
            "使用 1 至 32 项需求及最多 200 项工具",
        ));
    }
    let mut categories = std::collections::BTreeSet::new();
    for plan in &setup_plans {
        if !needs.contains(&plan.category)
            || !categories.insert(&plan.category)
            || [
                &plan.package,
                &plan.version,
                &plan.checked_at,
                &plan.source_evidence,
                &plan.expected_result,
                &plan.authorization_basis,
                &plan.install.program,
                &plan.verify.program,
            ]
            .iter()
            .any(|value| value.trim().is_empty())
            || !plan.official_source.starts_with("https://")
            || plan.official_source.len() <= 8
            || plan.permissions.is_empty()
        {
            return Err(StudioError::new(
                "INVALID_SETUP_PLAN",
                &plan.category,
                "提供唯一能力、固定版本、官方来源核验、权限依据及实际安装验证命令",
            ));
        }
        for path in std::iter::once(&plan.working_directory)
            .chain(plan.configuration_changes.iter().map(|change| &change.path))
        {
            if path.is_empty()
                || std::path::Path::new(path)
                    .components()
                    .any(|part| !matches!(part, std::path::Component::Normal(_)))
            {
                return Err(StudioError::new(
                    "PATH_REJECTED",
                    path,
                    "安装目录和配置使用项目内相对路径",
                ));
            }
        }
    }
    if needs.iter().any(|need| need.trim().is_empty())
        || available
            .iter()
            .any(|item| item.category.trim().is_empty() || item.tool_name.trim().is_empty())
    {
        return Err(StudioError::new(
            "INVALID_CAPABILITY",
            "能力或工具名称为空",
            "提供实际类别及工具名称",
        ));
    }
    let matches = needs
        .into_iter()
        .map(|need| {
            let tools = available
                .iter()
                .filter(|item| item.category == need && item.available)
                .collect::<Vec<_>>();
            let plan = setup_plans.iter().find(|plan| plan.category == need);
            let status = if !tools.is_empty() {
                "available"
            } else if plan.is_some() {
                "planned"
            } else {
                "discovery_required"
            };
            serde_json::json!({"category":need,"status":status,"tools":tools,"setup_plan":plan})
        })
        .collect::<Vec<_>>();
    Ok(
        serde_json::json!({"capabilities":matches,"execution":"宿主核对实际权限后执行具体计划，验证成功后重新提交能力快照。来源核验内容由宿主提供，核心只检查结构。"}),
    )
}
