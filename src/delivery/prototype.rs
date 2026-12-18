//! 原型内容约束，按本次页面计划核对实际 HTML，浏览器行为由宿主验证。

use crate::contracts::{StudioError, StudioResult};
use rmcp::schemars;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Local navigation and resources must belong to the same registered delivery bundle.
pub fn inspect_links(
    content: &str,
    page_path: &str,
    registered: &BTreeMap<String, String>,
) -> StudioResult<Vec<String>> {
    let html = Html::parse_document(content);
    let links = selector("a[href],script[src],link[href],img[src],iframe[src]")?;
    let mut findings = Vec::new();
    for element in html.select(&links) {
        let target = element
            .value()
            .attr("href")
            .or_else(|| element.value().attr("src"))
            .unwrap_or("");
        if target.starts_with('#')
            || target.starts_with('?')
            || target.starts_with("data:")
            || target.starts_with("https://")
            || target.starts_with("http://")
            || target.starts_with("mailto:")
            || target.starts_with("tel:")
            || target.starts_with("//")
        {
            continue;
        }
        let target = target.split(['?', '#']).next().unwrap_or("");
        if target.is_empty() {
            continue;
        }
        let mut parts = if target.starts_with('/') {
            Vec::new()
        } else {
            page_path.split('/').collect::<Vec<_>>()
        };
        if !target.starts_with('/') {
            parts.pop();
        }
        for part in target.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                _ => parts.push(part),
            }
        }
        let resolved = parts.join("/");
        if !registered.contains_key(&resolved) {
            findings.push(format!("{page_path} 引用未登记的路由或资源：{target}"));
        }
    }
    Ok(findings)
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PrototypePlan {
    pub design_basis: String,
    pub tokens: BTreeMap<String, String>,
    pub pages: Vec<PagePlan>,
    #[serde(default)]
    pub design_refs: Vec<String>,
    #[serde(default)]
    pub state_model: String,
    #[serde(default)]
    pub journeys: Vec<Journey>,
    /// 未声明适配范围时只验证桌面，不自动增加手机视口。
    #[serde(default = "desktop_viewports")]
    pub viewports: Vec<Viewport>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Viewport {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub source_ref: Option<String>,
}

fn desktop_viewports() -> Vec<Viewport> {
    vec![Viewport {
        id: "desktop".into(),
        width: 1920,
        height: 1080,
        source_ref: None,
    }]
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PagePlan {
    pub id: String,
    pub primary_job: String,
    pub trace_refs: Vec<String>,
    pub required_text: Vec<String>,
    pub actions: Vec<String>,
    pub states: Vec<String>,
    #[serde(default)]
    pub audience: String,
    #[serde(default)]
    pub layout: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Journey {
    pub id: String,
    pub actor: String,
    pub object: String,
    pub precondition: String,
    pub steps: Vec<JourneyStep>,
    pub outcome: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JourneyStep {
    pub page: String,
    pub action: String,
    pub state: String,
}

pub fn validate_plan(plan: &PrototypePlan, inputs: &BTreeMap<String, String>) -> StudioResult<()> {
    let mut viewport_ids = BTreeSet::new();
    if plan.viewports.is_empty()
        || plan.viewports.iter().any(|viewport| {
            !viewport_ids.insert(&viewport.id)
                || crate::contracts::validate_id(&viewport.id).is_err()
                || !(240..=7680).contains(&viewport.width)
                || !(240..=4320).contains(&viewport.height)
                || match &viewport.source_ref {
                    Some(source) => !inputs.contains_key(source),
                    None => viewport.width != 1920 || viewport.height != 1080,
                }
        })
    {
        return Err(StudioError::new(
            "INVALID_VIEWPORT",
            "视口缺失、重复、越界或缺少需求依据",
            "默认使用 1920×1080；额外尺寸引用明确需求或项目规范",
        ));
    }
    if plan.design_basis.trim().is_empty()
        || plan.tokens.is_empty()
        || plan.pages.is_empty()
        || plan.design_refs.is_empty()
        || plan
            .design_refs
            .iter()
            .any(|reference| !inputs.contains_key(reference))
        || plan.state_model.trim().is_empty()
        || plan.journeys.is_empty()
    {
        return Err(StudioError::new(
            "INVALID_DESIGN_PLAN",
            "原型缺少可追溯设计依据、状态模型、业务旅程或页面计划",
            "引用研究或用户设计依据，规划角色、状态连续性和完整任务路径",
        ));
    }
    let mut ids = BTreeSet::new();
    for page in &plan.pages {
        if !ids.insert(&page.id)
            || page.id.trim().is_empty()
            || page.primary_job.trim().is_empty()
            || page.trace_refs.is_empty()
            || page.required_text.is_empty()
            || page.actions.is_empty()
            || page.states.is_empty()
            || page.audience.trim().is_empty()
            || page.layout.trim().is_empty()
        {
            return Err(StudioError::new(
                "INVALID_CONTENT_PLAN",
                &page.id,
                "每页记录唯一 ID、主要任务、需求引用、业务文案、操作及状态",
            ));
        }
        if page
            .trace_refs
            .iter()
            .any(|reference| !inputs.contains_key(reference))
        {
            return Err(StudioError::new(
                "BROKEN_REFERENCE",
                &page.id,
                "页面引用必须属于产物输入",
            ));
        }
        if page
            .required_text
            .iter()
            .chain(&page.actions)
            .chain(&page.states)
            .any(|text| text.trim().is_empty())
        {
            return Err(StudioError::new(
                "INVALID_CONTENT_PLAN",
                &page.id,
                "业务文案、动作和状态使用非空内容",
            ));
        }
    }
    let mut journey_ids = BTreeSet::new();
    let mut actions = BTreeSet::new();
    let mut states = BTreeSet::new();
    for journey in &plan.journeys {
        crate::contracts::validate_id(&journey.id)?;
        if !journey_ids.insert(&journey.id)
            || journey.steps.is_empty()
            || [
                &journey.actor,
                &journey.object,
                &journey.precondition,
                &journey.outcome,
            ]
            .iter()
            .any(|text| text.trim().is_empty())
        {
            return Err(StudioError::new(
                "INVALID_JOURNEY",
                &journey.id,
                "每条旅程需唯一 ID、操作者、同一业务对象、前置状态、步骤和可观察结果",
            ));
        }
        for step in &journey.steps {
            let page = plan
                .pages
                .iter()
                .find(|page| page.id == step.page)
                .ok_or_else(|| {
                    StudioError::new("INVALID_JOURNEY", &step.page, "旅程只能引用计划内页面")
                })?;
            if !page.actions.contains(&step.action) || !page.states.contains(&step.state) {
                return Err(StudioError::new(
                    "INVALID_JOURNEY",
                    &journey.id,
                    "步骤动作及预期状态必须对应页面计划",
                ));
            }
            actions.insert((&page.id, &step.action));
            states.insert((&page.id, &step.state));
        }
    }
    for page in &plan.pages {
        if page
            .actions
            .iter()
            .any(|action| !actions.contains(&(&page.id, action)))
            || page
                .states
                .iter()
                .any(|state| !states.contains(&(&page.id, state)))
        {
            return Err(StudioError::new(
                "UNCOVERED_JOURNEY",
                &page.id,
                "每个承诺交付的动作和状态必须进入可执行旅程；未交付项应明确移出范围",
            ));
        }
    }
    Ok(())
}

pub fn inspect(content: &str, plan: &PrototypePlan) -> StudioResult<Vec<String>> {
    let html = Html::parse_document(content);
    let pages = selector("[data-trace-page]")?;
    let traces = selector("[data-trace-ref]")?;
    let business = selector("article,button,input,select,textarea,table,ul,ol,form")?;
    let mut findings = Vec::new();
    for page in &plan.pages {
        let matches = html
            .select(&pages)
            .filter(|element| element.value().attr("data-trace-page") == Some(&page.id))
            .collect::<Vec<_>>();
        if matches.len() != 1 {
            findings.push(format!("{} 页面标记缺失或重复", page.id));
            continue;
        }
        let element = matches[0];
        let text = element
            .descendants()
            .filter_map(|node| {
                let text = node.value().as_text()?;
                if node
                    .parent()
                    .and_then(scraper::ElementRef::wrap)
                    .is_some_and(visible)
                {
                    Some(text.as_ref())
                } else {
                    None
                }
            })
            .collect::<Vec<&str>>()
            .join(" ");
        if !element.select(&business).any(visible) {
            findings.push(format!("{} 缺少业务控件或内容元素", page.id));
        }
        for required in &page.required_text {
            if !text.contains(required) {
                findings.push(format!("{} 缺少计划文案 {}", page.id, required));
            }
        }
        let actual = element
            .select(&traces)
            .filter(|node| visible(*node))
            .filter_map(|element| element.value().attr("data-trace-ref"))
            .flat_map(str::split_whitespace)
            .collect::<BTreeSet<_>>();
        for reference in &page.trace_refs {
            if !actual.contains(reference.as_str()) {
                findings.push(format!("{} 缺少需求追溯 {}", page.id, reference));
            }
        }
        let lower = text.to_lowercase();
        if ["coming soon", "敬请期待", "待补充", "todo"]
            .iter()
            .any(|word| lower.contains(word))
        {
            findings.push(format!("{} 含未交付占位文案", page.id));
        }
    }
    Ok(findings)
}

fn visible(element: scraper::ElementRef<'_>) -> bool {
    std::iter::once(element)
        .chain(element.ancestors().filter_map(scraper::ElementRef::wrap))
        .all(|node| {
            let value = node.value();
            !matches!(value.name(), "script" | "style" | "template" | "noscript")
                && value.attr("hidden").is_none()
                && value.attr("aria-hidden") != Some("true")
        })
}

fn selector(value: &str) -> StudioResult<Selector> {
    Selector::parse(value).map_err(|error| {
        StudioError::new("SELECTOR_ERROR", error.to_string(), "修复内置 HTML 选择器")
    })
}
