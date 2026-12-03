//! 只读发现 V1 配置和材料，输出导入批次与待核对项。

use crate::{
    contracts::{StudioError, StudioResult, digest},
    workspace::{Workspace, checked_path},
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiscoverInput {
    pub rules_file: Option<String>,
    pub artifact_root: Option<String>,
}

#[derive(Debug, Serialize)]
struct Configuration {
    path: String,
    fields: BTreeMap<String, Value>,
    artifact_root: Option<String>,
}

/// 发现阶段保留旧配置字段与检查报告，不把历史状态转换为当前验收结果。
pub fn discover(workspace: &Workspace, input: DiscoverInput) -> StudioResult<Value> {
    let rules = match input.rules_file.as_deref() {
        Some("AGENTS.md") => vec!["AGENTS.md"],
        Some("CLAUDE.md") => vec!["CLAUDE.md"],
        None => vec!["AGENTS.md", "CLAUDE.md"],
        Some(path) => {
            return Err(StudioError::new(
                "INVALID_IMPORT",
                path,
                "rules_file 选择 AGENTS.md 或 CLAUDE.md",
            ));
        }
    };
    let mut configurations = Vec::new();
    for path in rules {
        if !workspace.exists(path)? {
            if input.rules_file.is_some() {
                return Err(StudioError::new(
                    "IMPORT_CONFIG_MISSING",
                    path,
                    "选择存在的规则文件或省略 rules_file",
                ));
            }
            continue;
        }
        let content = workspace.read(path)?;
        let mut in_block = false;
        let mut fields = BTreeMap::new();
        for line in content.lines() {
            if let Some(title) = line.trim().strip_prefix("## ") {
                in_block = title.trim() == "PMSkill";
            } else if in_block
                && let Some(field) = line.trim().strip_prefix("- ")
                && let Some((key, value)) = field.split_once('：').or_else(|| field.split_once(':'))
                && fields
                    .insert(key.trim().to_owned(), json!(value.trim()))
                    .is_some()
            {
                return Err(StudioError::new(
                    "IMPORT_CONFIG_CONFLICT",
                    format!("{path} 重复字段 {key}"),
                    "核对旧配置后再发现",
                ));
            }
        }
        if !fields.is_empty() {
            let root = fields
                .get("产物目录")
                .and_then(Value::as_str)
                .map(|path| local_path(workspace, path))
                .transpose()?;
            configurations.push(Configuration {
                path: path.into(),
                fields,
                artifact_root: root,
            });
        }
    }
    let explicit = input
        .artifact_root
        .as_deref()
        .map(|path| local_path(workspace, path))
        .transpose()?;
    let mut candidates = configurations
        .iter()
        .filter_map(|config| config.artifact_root.clone())
        .collect::<Vec<_>>();
    if let Some(root) = &explicit {
        candidates = vec![root.clone()];
    } else if candidates.is_empty() {
        candidates.push("docs/pm-context".into());
    }
    candidates.sort();
    candidates.dedup();
    for root in candidates.clone() {
        let path = format!("{root}/.pmskill-setup.stamp");
        if workspace.exists(&path)? {
            let fields: BTreeMap<String, Value> = serde_yaml_ng::from_str(&workspace.read(&path)?)
                .map_err(|error| {
                    StudioError::new(
                        "INVALID_IMPORT_CONFIG",
                        format!("{path}: {error}"),
                        "修复 YAML 凭据或显式导入原文",
                    )
                })?;
            let configured = match fields.get("product_dir") {
                Some(Value::String(value)) => Some(local_path(workspace, value)?),
                None => None,
                _ => {
                    return Err(StudioError::new(
                        "INVALID_IMPORT_CONFIG",
                        &path,
                        "product_dir 必须为文本路径",
                    ));
                }
            };
            if explicit.is_none()
                && let Some(configured) = &configured
            {
                candidates.push(configured.clone());
            }
            configurations.push(Configuration {
                path,
                fields,
                artifact_root: configured,
            });
        }
    }
    candidates.sort();
    candidates.dedup();
    let fields_conflict = ["language", "kb"].into_iter().any(|field| {
        let mut values = configurations
            .iter()
            .filter_map(|config| {
                config.fields.get(field).or_else(|| {
                    config.fields.get(if field == "language" {
                        "语言"
                    } else {
                        "知识库"
                    })
                })
            })
            .collect::<Vec<_>>();
        values.dedup();
        values.len() > 1
    });
    if candidates.len() != 1
        || (input.rules_file.is_none() && fields_conflict && explicit.is_none())
    {
        return Ok(
            json!({"status":"conflict","configurations":configurations,"candidate_roots":candidates,
            "import_batches":[],"findings":["旧配置内容不一致，指定 rules_file 或 artifact_root 后重新发现"]}),
        );
    }
    let root = &candidates[0];
    if root == &workspace.config().data_root
        || root.starts_with(&format!("{}/", workspace.config().data_root))
        || workspace
            .config()
            .data_root
            .starts_with(&format!("{root}/"))
        || root.starts_with(".pm-studio")
    {
        return Err(StudioError::new(
            "IMPORT_SCOPE_OVERLAP",
            root,
            "V1 产物与新业务目录使用独立路径",
        ));
    }
    let mut findings = Vec::new();
    if fields_conflict {
        findings.push("已按显式选择扫描，语言或知识库字段仍需核对".to_owned());
    }
    if !workspace.exists(&format!("{root}/pm-context.md"))? {
        findings.push("PMContext 文件缺失".into());
    }
    let mut files = workspace.files(root)?;
    files.extend(configurations.iter().map(|config| config.path.clone()));
    if workspace.exists("CONTEXT.md")? {
        files.push("CONTEXT.md".into());
    }
    if workspace.exists("docs/adr")? {
        files.extend(workspace.files("docs/adr")?);
    }
    files.sort();
    files.dedup();
    let mut inventory = Vec::new();
    let mut importable = Vec::new();
    for path in files {
        let extension = Path::new(&path)
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        let text = matches!(
            extension,
            "md" | "txt"
                | "json"
                | "yaml"
                | "yml"
                | "html"
                | "css"
                | "js"
                | "ts"
                | "tsx"
                | "vue"
                | "stamp"
        );
        let bytes = workspace.read_bytes(&path)?;
        if text {
            std::str::from_utf8(&bytes).map_err(|error| {
                StudioError::new(
                    "INVALID_IMPORT",
                    format!("{path}: {error}"),
                    "使用 UTF-8 原文",
                )
            })?;
            if !bytes.is_empty() {
                importable.push(path.clone());
            } else {
                findings.push(format!("{path} 是空文件"));
            }
        }
        let role = if path.ends_with("pm-context.md") {
            "context"
        } else if path.contains("report")
            || path.contains("manifest")
            || path.contains("profile")
            || path.contains("content-plan")
        {
            "historical_evidence"
        } else if path.contains("/prd/") || path.contains("/sketch/") {
            "historical_artifact"
        } else {
            "source"
        };
        inventory.push(
            json!({"path":path,"digest":digest(&bytes),"bytes":bytes.len(),"text":text,"role":role,
            "verification":"requires_revalidation"}),
        );
    }
    let batches = importable
        .chunks(30)
        .map(|paths| paths.to_vec())
        .collect::<Vec<_>>();
    Ok(
        json!({"status":"ready","artifact_root":root,"configurations":configurations,"files":inventory,
        "import_batches":batches,"findings":findings,
        "configuration_mapping":{"product_dir":"原始材料位置，导入写入当前 data_root","language":"保存在来源供宿主沿用","kb":"保存在来源，宿主核对授权后通过新项目 personal_roots 注册","agent_rules_file":"来源定位","setup_time":"历史来源时间","pmcontext_exists":"以实际文件盘点核对"},
        "requires_review":["核对字段差异与未知配置","导入批次超出事务容量时继续拆分","历史产物和检查需重新登记及验证","二进制材料保留位置和摘要"]}),
    )
}

/// 旧配置可以使用项目内绝对路径或 ./ 前缀，读取仍受工作区路径边界约束。
fn local_path(workspace: &Workspace, value: &str) -> StudioResult<String> {
    let value = value.trim().trim_matches('`').trim_end_matches('/');
    let path = Path::new(value);
    let relative = if path.is_absolute() {
        path.strip_prefix(workspace.root()).map_err(|_| {
            StudioError::new(
                "PATH_REJECTED",
                value,
                "将 V1 材料放在当前项目内或由宿主明确摄入",
            )
        })?
    } else {
        Path::new(value.strip_prefix("./").unwrap_or(value))
    };
    let relative = relative
        .to_str()
        .ok_or_else(|| StudioError::new("PATH_REJECTED", value, "使用 UTF-8 路径"))?;
    checked_path(workspace.root(), relative)?;
    Ok(relative.to_owned())
}
