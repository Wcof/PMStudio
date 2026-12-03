//! 原型内容约束，按本次页面计划核对实际 HTML，浏览器行为由宿主验证。

use crate::contracts::{StudioError, StudioResult};
use rmcp::schemars;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PrototypePlan {
    pub design_basis: String,
    pub tokens: BTreeMap<String, String>,
    pub pages: Vec<PagePlan>,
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
}

pub fn validate_plan(plan: &PrototypePlan, inputs: &BTreeMap<String, String>) -> StudioResult<()> {
    if plan.design_basis.trim().is_empty()
        || plan.tokens.is_empty()
        || plan.pages.is_empty()
        || plan.pages.len() > 100
    {
        return Err(StudioError::new(
            "INVALID_DESIGN_PLAN",
            "原型缺少设计依据、令牌或页面计划",
            "填写本次范围内的设计与页面内容",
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
