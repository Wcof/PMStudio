//! 契约 C：单源双读 PRD 引擎（Markdown ↔ M4 rule_contract + doc_read / doc_edit）。
//!
//! Markdown 是唯一内容源：带 `[R01]` 锚点的规则条款由解析器确定性投影为
//! verify_rule_contract 能直接核对的 8 字段 JSON；侧车只保存锁、历史与批注，永不写 artifacts。

use crate::{
    contracts::{StudioError, StudioResult, digest, validate_id},
    workspace::checked_path,
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_DOC_BYTES: u64 = 2 * 1024 * 1024;
const HISTORY_LIMIT: usize = 40;
const CHECKPOINT_LIMIT: usize = 16;
const MAX_BATCH: usize = 32;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn invalid(message: impl Into<String>, action: &str) -> StudioError {
    StudioError::new("INVALID_INPUT", message, action)
}

fn norm(path: &str) -> String {
    path.replace('\\', "/")
}

fn checked_doc(root: &Path, path: &str) -> StudioResult<PathBuf> {
    if path.is_empty() || path.len() > 2048 || path.contains('\0') {
        return Err(StudioError::new(
            "PATH_REJECTED",
            path,
            "使用工作区内相对 Markdown 路径",
        ));
    }
    let file = checked_path(root, &norm(path))?;
    if file
        .extension()
        .and_then(|ext| ext.to_str())
        .is_none_or(|ext| !ext.eq_ignore_ascii_case("md"))
    {
        return Err(StudioError::new(
            "PATH_REJECTED",
            path,
            "doc_read/doc_edit 只接受 .md 文件",
        ));
    }
    let metadata = fs::metadata(&file)?;
    if !metadata.is_file() || metadata.len() > MAX_DOC_BYTES {
        return Err(StudioError::new("SIZE_LIMIT", path, "单文件上限 2 MiB"));
    }
    Ok(file)
}

fn read_doc_text(root: &Path, path: &str) -> StudioResult<(String, String)> {
    let file = checked_doc(root, path)?;
    let bytes = fs::read(&file)?;
    let text = String::from_utf8(bytes.clone())
        .map_err(|_| StudioError::new("INVALID_ENCODING", path, "PRD 必须是 UTF-8 文本"))?;
    Ok((text, digest(&bytes)))
}

fn write_atomic_doc(path: &Path, text: &str) -> StudioResult<()> {
    let parent = path
        .parent()
        .ok_or_else(|| invalid("文档缺少父目录", "使用工作区内路径"))?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("doc");
    let temporary = parent.join(format!(
        ".pm-doc-write-{name}-{}",
        &digest(format!("{}:{}", std::process::id(), now_ms()).as_bytes())[..12]
    ));
    let result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(Into::into)
}

fn sidecar_dir(root: &Path, path: &str) -> PathBuf {
    root.join(".pm-studio/docs")
        .join(&digest(norm(path).as_bytes())[..20])
}

fn load_sidecar_json(dir: &Path, name: &str, default: Value) -> StudioResult<Value> {
    let path = dir.join(name);
    if !path.is_file() {
        return Ok(default);
    }
    let bytes = fs::read(&path)?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err(StudioError::new("SIZE_LIMIT", name, "侧车文件过大"));
    }
    Ok(serde_json::from_slice(&bytes)?)
}

fn save_sidecar_json(dir: &Path, name: &str, value: &Value) -> StudioResult<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(name);
    let temporary = dir.join(format!(".doc-sidecar-{name}-{}", now_ms()));
    let bytes = serde_json::to_vec_pretty(value)?;
    fs::write(&temporary, &bytes)?;
    fs::rename(&temporary, &path)?;
    Ok(())
}

// ─────────────────────────── Markdown parser ───────────────────────────

#[derive(Debug, Clone)]
struct ParsedSection {
    anchor: String,
    explicit: bool,
    level: usize,
    title: String,
    start: usize, // 0-based line index, inclusive
    end: usize,   // 0-based line index, exclusive
    parent: Option<usize>,
    locked: bool,
    effective_locked: bool,
    is_rule: bool,
    rule_status: Option<String>,
    rule: Option<Value>,
}

#[derive(Debug, Clone)]
struct ParsedDoc {
    lines: Vec<String>,
    frontmatter: Value,
    sections: Vec<ParsedSection>,
    rules: Vec<Value>,
    diagnostics: Vec<Value>,
}

fn parse_frontmatter(lines: &[String]) -> (Value, usize) {
    if lines
        .first()
        .is_some_and(|line| line.trim_end_matches('\r').trim() == "---")
    {
        for index in 1..lines.len() {
            if lines[index].trim_end_matches('\r').trim() == "---" {
                let raw = lines[1..index].join("\n");
                let value = serde_yaml_ng::from_str::<Value>(&raw).unwrap_or(Value::Null);
                let front = if value.is_object() { value } else { json!({}) };
                return (front, index + 1);
            }
        }
    }
    (json!({}), 0)
}

fn heading_parts(line: &str) -> Option<(usize, String)> {
    let line = line.trim_end_matches('\r').trim_start();
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    if line.len() == hashes
        || !line
            .as_bytes()
            .get(hashes)
            .is_some_and(u8::is_ascii_whitespace)
    {
        return None;
    }
    Some((hashes, line[hashes..].trim().to_owned()))
}

fn split_anchor(raw: &str) -> (Option<String>, String) {
    let Some(open) = raw.find('[') else {
        return (None, raw.to_owned());
    };
    let Some(close_rel) = raw[open + 1..].find(']') else {
        return (None, raw.to_owned());
    };
    let inside = &raw[open + 1..open + 1 + close_rel];
    if !inside.is_empty()
        && inside.len() <= 100
        && inside
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        let mut rest = String::new();
        rest.push_str(&raw[..open]);
        rest.push_str(&raw[open + 1 + close_rel + 1..]);
        (Some(inside.to_owned()), rest)
    } else {
        (None, raw.to_owned())
    }
}

fn parse_rule_fields(lines: &[String], start: usize, end: usize) -> Option<Map<String, Value>> {
    let mut fields = Map::new();
    for line in lines.iter().take(end).skip(start) {
        let trimmed = line.trim_start();
        let Some(content) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        else {
            continue;
        };
        let content = content.trim_start();
        let (key, value) = if let Some(rest) = content.strip_prefix("**") {
            let Some(end_marker) = rest.find("**") else {
                continue;
            };
            let key = rest[..end_marker].trim();
            let after = rest[end_marker + 2..].trim_start();
            let Some(value) = after.strip_prefix(':').or_else(|| after.strip_prefix('：')) else {
                continue;
            };
            (key.to_owned(), value.trim().to_owned())
        } else if let Some(index) = content.find([':', '：']) {
            (
                content[..index].trim().to_owned(),
                content[index
                    + content[index..]
                        .chars()
                        .next()
                        .map(char::len_utf8)
                        .unwrap_or(1)..]
                    .trim()
                    .to_owned(),
            )
        } else {
            continue;
        };
        let key = key.to_ascii_lowercase();
        if matches!(
            key.as_str(),
            "status" | "source_refs" | "actor" | "precondition" | "decision" | "effect" | "failure"
        ) {
            fields.insert(key, Value::String(value));
        }
    }
    (!fields.is_empty()).then_some(fields)
}

#[allow(clippy::needless_range_loop)]
fn parse_doc(text: &str) -> ParsedDoc {
    let lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let (frontmatter, body_start) = parse_frontmatter(&lines);
    let mut sections: Vec<ParsedSection> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut fence = false;
    for index in body_start..lines.len() {
        let rawline = lines[index].trim_end_matches('\r');
        let trimmed = rawline.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let Some((level, raw)) = heading_parts(&lines[index]) else {
            continue;
        };
        let (explicit_anchor, after_anchor) = split_anchor(&raw);
        let locked = after_anchor.contains("<!-- pm:locked -->");
        let title = after_anchor
            .replace("<!-- pm:locked -->", "")
            .trim()
            .trim_end_matches('#')
            .trim()
            .to_owned();
        while stack
            .last()
            .is_some_and(|last| sections[*last].level >= level)
        {
            stack.pop();
        }
        let parent = stack.last().copied();
        let index_section = sections.len();
        sections.push(ParsedSection {
            anchor: explicit_anchor.clone().unwrap_or_default(),
            explicit: explicit_anchor.is_some(),
            level,
            title: if title.is_empty() {
                "未命名章节".to_owned()
            } else {
                title
            },
            start: index,
            end: lines.len(),
            parent,
            locked,
            effective_locked: locked,
            is_rule: false,
            rule_status: None,
            rule: None,
        });
        stack.push(index_section);
    }
    for index in 0..sections.len() {
        let mut end = lines.len();
        for next in index + 1..sections.len() {
            if sections[next].level <= sections[index].level {
                end = sections[next].start;
                break;
            }
        }
        sections[index].end = end;
        sections[index].effective_locked = sections[index].locked;
    }
    // 两遍只读 `.locked` 计算 effective_locked：
    // 1) 向下传播：祖先带锁 → 所有子孙受保护（不误锁兄弟章节）；
    // 2) 向上传播：子孙带锁 → 祖先不可整段替换或删除。
    for index in 0..sections.len() {
        let mut ancestor = sections[index].parent;
        while let Some(parent) = ancestor {
            if sections[parent].locked {
                sections[index].effective_locked = true;
                break;
            }
            ancestor = sections[parent].parent;
        }
    }
    for index in 0..sections.len() {
        if sections[index].locked {
            let mut ancestor = sections[index].parent;
            while let Some(parent) = ancestor {
                sections[parent].effective_locked = true;
                ancestor = sections[parent].parent;
            }
        }
    }
    let mut used_anchor: BTreeSet<String> = BTreeSet::new();
    let mut paths = vec!["".to_owned(); sections.len()];
    for index in 0..sections.len() {
        let mut titles = vec![sections[index].title.clone()];
        let mut parent = sections[index].parent;
        while let Some(up) = parent {
            titles.push(sections[up].title.clone());
            parent = sections[up].parent;
        }
        titles.reverse();
        paths[index] = titles.join(" / ");
        if !sections[index].explicit {
            let mut base = format!("sec-{}", &digest(paths[index].as_bytes())[..10]);
            let mut attempt = 1;
            while used_anchor.contains(&base) {
                attempt += 1;
                base = format!("sec-{}-{attempt}", &digest(paths[index].as_bytes())[..10]);
            }
            sections[index].anchor = base;
        }
        used_anchor.insert(sections[index].anchor.clone());
    }
    let required = [
        "status",
        "source_refs",
        "actor",
        "precondition",
        "decision",
        "effect",
        "failure",
    ];
    let mut diagnostics: Vec<Value> = Vec::new();
    let mut rules: Vec<Value> = Vec::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for index in 0..sections.len() {
        if !sections[index].explicit {
            continue;
        }
        let fields = parse_rule_fields(&lines, sections[index].start + 1, sections[index].end);
        let Some(fields) = fields else { continue };
        sections[index].is_rule = true;
        let rule_id = sections[index].anchor.clone();
        if seen.insert(rule_id.clone(), index).is_some() {
            diagnostics.push(json!({
                "code": "DUPLICATE_RULE_ID", "rule_id": rule_id,
                "message": format!("重复的业务规则 ID：[{rule_id}]"),
                "line": sections[index].start + 1,
            }));
        }
        for field in required {
            if !fields.contains_key(field) {
                diagnostics.push(json!({
                    "code": "MISSING_RULE_FIELD", "rule_id": rule_id, "field": field,
                    "message": format!("规则 [{rule_id}] 缺少必填字段 {field}"),
                    "line": sections[index].start + 1,
                }));
            }
        }
        let status = fields
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        sections[index].rule_status = Some(status.clone());
        if !["decided", "assumed", "unresolved"].contains(&status.as_str()) {
            diagnostics.push(json!({
                "code": "INVALID_RULE_STATUS", "rule_id": rule_id,
                "message": format!("规则 [{rule_id}] status 必须是 decided | assumed | unresolved"),
                "line": sections[index].start + 1,
            }));
            continue;
        }
        if required.iter().any(|field| !fields.contains_key(*field)) {
            continue;
        }
        if status == "unresolved" {
            diagnostics.push(json!({
                "code": "UNRESOLVED_RULE", "rule_id": rule_id, "severity": "warning",
                "message": format!("规则 [{rule_id}] 状态为 unresolved，进入 M4 交付前需人工拍板"),
                "line": sections[index].start + 1,
            }));
        }
        let source_refs = fields["source_refs"]
            .as_str()
            .unwrap_or("")
            .split([',', '，', '、'])
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| Value::String(text.to_owned()))
            .collect::<Vec<_>>();
        let value = json!({
            "id": rule_id,
            "source_refs": source_refs,
            "decision": fields["decision"],
            "status": status,
            "actor": fields["actor"],
            "precondition": fields["precondition"],
            "effect": fields["effect"],
            "failure": fields["failure"],
        });
        sections[index].rule = Some(value.clone());
        rules.push(value);
    }
    ParsedDoc {
        lines,
        frontmatter,
        sections,
        rules,
        diagnostics,
    }
}

fn section_json(doc: &ParsedDoc, index: usize, comments: &Value, full: bool) -> Value {
    let section = &doc.sections[index];
    let content = doc.lines[section.start..section.end].join("\n");
    let comment_count = comments["comments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|comment| comment["anchor"].as_str() == Some(section.anchor.as_str()))
        .count();
    let mut value = json!({
        "anchor": section.anchor,
        "explicit": section.explicit,
        "level": section.level,
        "title": section.title,
        "locked": section.locked,
        "effective_locked": section.effective_locked,
        "is_rule": section.is_rule,
        "rule_status": section.rule_status,
        "line_start": section.start + 1,
        "line_end": section.end,
        "char_count": content.chars().count(),
        "comment_count": comment_count,
    });
    if full {
        value["content"] = json!(content);
        value["tables"] = json!(parse_tables(doc, index));
    }
    value
}

fn section_by_anchor(doc: &ParsedDoc, anchor: &str) -> Option<usize> {
    doc.sections
        .iter()
        .position(|section| section.anchor == anchor)
}

fn own_end(doc: &ParsedDoc, index: usize) -> usize {
    let section = &doc.sections[index];
    if let Some(next) = doc.sections.get(index + 1)
        && next.start < section.end
    {
        return next.start;
    }
    section.end
}

fn text_by_anchor(doc: &ParsedDoc, anchor: &str, own_only: bool) -> Option<String> {
    section_by_anchor(doc, anchor).map(|index| {
        let end = if own_only {
            own_end(doc, index)
        } else {
            doc.sections[index].end
        };
        doc.lines[doc.sections[index].start..end].join("\n")
    })
}

// ─────────────────────────── doc_read ───────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocReadInput {
    /// 项目内相对 Markdown 路径
    pub path: String,
    /// outline | section | contract | comments | history
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub anchors: Option<Vec<String>>,
    #[serde(default)]
    pub anchor: Option<String>,
    /// [start, end] 行号（1-based，包含两端）
    #[serde(default)]
    pub line_range: Option<Vec<u64>>,
}

fn read_comments(dir: &Path) -> Value {
    load_sidecar_json(dir, "comments.json", json!({"version": 1, "comments": []}))
        .unwrap_or_else(|_| json!({"version": 1, "comments": []}))
}

fn read_history(dir: &Path) -> Value {
    load_sidecar_json(
        dir,
        "history.json",
        json!({"version": 1, "entries": [], "checkpoints": []}),
    )
    .unwrap_or_else(|_| json!({"version": 1, "entries": [], "checkpoints": []}))
}

pub fn doc_read(root: &Path, input: &DocReadInput) -> StudioResult<Value> {
    let root = root.canonicalize()?;
    let (text, file_digest) = read_doc_text(&root, &input.path)?;
    let doc = parse_doc(&text);
    let dir = sidecar_dir(&root, &input.path);
    let comments = read_comments(&dir);
    let mode = input.mode.as_deref().unwrap_or("outline");
    match mode {
        "outline" => {
            let sections: Vec<Value> = (0..doc.sections.len())
                .map(|index| section_json(&doc, index, &comments, false))
                .collect();
            Ok(json!({
                "path": norm(&input.path),
                "file_digest": file_digest,
                "char_count": text.chars().count(),
                "frontmatter": doc.frontmatter,
                "doc_id": doc.frontmatter.get("doc_id").cloned().unwrap_or(Value::Null),
                "doc_type": doc.frontmatter.get("doc_type").cloned().unwrap_or(Value::Null),
                "outline": sections,
                "sections": sections,
                "rule_count": doc.rules.len(),
                "diagnostics": doc.diagnostics,
            }))
        }
        "section" => {
            let mut anchors: Vec<String> = input.anchors.clone().unwrap_or_default();
            if let Some(anchor) = input.anchor.as_deref() {
                anchors.push(anchor.to_owned());
            }
            let range = input.line_range.as_ref();
            if anchors.is_empty() && range.is_none() {
                return Err(invalid(
                    "section 模式需要 anchors 或 line_range",
                    "传入 anchors 数组",
                ));
            }
            if anchors.len() > 16 {
                return Err(invalid("anchors 最多 16 个", "减少 anchors"));
            }
            let mut out_sections = Vec::new();
            let mut tables_all = Vec::new();
            for anchor in &anchors {
                let index = section_by_anchor(&doc, anchor).ok_or_else(|| {
                    StudioError::new("ANCHOR_NOT_FOUND", anchor, "先用 doc_read outline 查看锚点")
                })?;
                let value = section_json(&doc, index, &comments, true);
                tables_all.extend(value["tables"].as_array().cloned().unwrap_or_default());
                out_sections.push(value);
            }
            if let Some(range) = range {
                if range.len() != 2 || range[0] == 0 || range[1] < range[0] {
                    return Err(invalid(
                        "line_range 需要 [start, end] 两个 1-based 行号",
                        "传入合法区间",
                    ));
                }
                let start = (range[0] as usize).saturating_sub(1).min(doc.lines.len());
                let end = (range[1] as usize).min(doc.lines.len());
                let content = doc.lines[start.min(end)..end].join("\n");
                out_sections.push(json!({
                    "anchor": null, "line_start": start + 1, "line_end": end,
                    "content": content, "char_count": content.chars().count(),
                }));
            }
            Ok(json!({
                "path": norm(&input.path), "file_digest": file_digest,
                "sections": out_sections, "tables": tables_all,
            }))
        }
        "contract" => Ok(json!({
            "path": norm(&input.path), "file_digest": file_digest,
            "rules": doc.rules, "rule_count": doc.rules.len(), "diagnostics": doc.diagnostics,
        })),
        "comments" => {
            let items = comments["comments"].as_array().cloned().unwrap_or_default();
            let mut groups: BTreeMap<String, Vec<Value>> = BTreeMap::new();
            for comment in &items {
                let anchor = comment["anchor"].as_str().unwrap_or("").to_owned();
                groups.entry(anchor).or_default().push(comment.clone());
            }
            Ok(json!({
                "path": norm(&input.path), "file_digest": file_digest,
                "comments": items,
                "groups": groups.into_iter().map(|(anchor, items)| json!({"anchor": anchor, "comments": items})).collect::<Vec<_>>(),
            }))
        }
        "history" => {
            let history = read_history(&dir);
            let entries = history["entries"].as_array().cloned().unwrap_or_default();
            let checkpoints = history["checkpoints"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let summary: Vec<Value> = entries
                .iter()
                .map(|entry| json!({
                    "id": entry["id"], "at": entry["at"], "owner": entry["owner"],
                    "actor_id": entry["actor_id"], "group_id": entry["group_id"],
                    "undone": entry["undone"], "summary": entry["summary"],
                    "anchors": entry.get("anchors").cloned().unwrap_or(json!([])),
                    "before_digest": entry["before_digest"], "after_digest": entry["after_digest"],
                }))
                .collect();
            Ok(json!({
                "path": norm(&input.path), "file_digest": file_digest,
                "history": summary, "entries": summary, "checkpoints": checkpoints,
                "undoable_human": entries.iter().filter(|entry| {
                    entry["owner"] == "human" && entry["undone"] != true
                }).count(),
            }))
        }
        other => Err(invalid(
            format!("未知 doc_read mode {other}"),
            "使用 outline、section、contract、comments 或 history",
        )),
    }
}

// ─────────────────────────── doc_compile_contract ───────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocCompileContractInput {
    pub path: String,
    /// true 时把确定性投影写入 rule_contract_path（默认同目录 <stem>.rules.json）
    #[serde(default)]
    pub write: Option<bool>,
    #[serde(default)]
    pub rule_contract_path: Option<String>,
}

fn fatal_diagnostics(diagnostics: &[Value]) -> bool {
    diagnostics.iter().any(|diagnostic| {
        matches!(
            diagnostic["code"].as_str(),
            Some("DUPLICATE_RULE_ID" | "MISSING_RULE_FIELD" | "INVALID_RULE_STATUS")
        )
    })
}

pub fn doc_compile_contract(root: &Path, input: &DocCompileContractInput) -> StudioResult<Value> {
    let root = root.canonicalize()?;
    let (text, file_digest) = read_doc_text(&root, &input.path)?;
    let doc = parse_doc(&text);
    let front = doc.frontmatter.clone();
    let default_path = {
        let normalized_path = norm(&input.path);
        let path = Path::new(&normalized_path);
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("prd");
        let parent = path
            .parent()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        if parent.is_empty() {
            format!("{stem}.rules.json")
        } else {
            format!("{parent}/{stem}.rules.json")
        }
    };
    let target = input
        .rule_contract_path
        .clone()
        .or_else(|| {
            front
                .get("rule_contract_path")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or(default_path);
    let target_norm = norm(&target);
    let under_artifacts =
        target_norm.contains("artifacts/") || target_norm.starts_with("artifacts/");
    if !under_artifacts || target_norm.contains("..") || target_norm.starts_with('/') {
        return Err(StudioError::new(
            "PATH_REJECTED",
            target,
            "rule_contract_path 必须在 artifacts/ 下",
        ));
    }
    let fatal = fatal_diagnostics(&doc.diagnostics);
    let rules_json = serde_json::to_string_pretty(&doc.rules)?;
    let bytes = format!("{rules_json}\n");
    let contract_digest = digest(bytes.as_bytes());
    let mut result = json!({
        "path": target_norm,
        "digest": contract_digest,
        "rule_count": doc.rules.len(),
        "diagnostics": doc.diagnostics,
        "fatal": fatal,
        "written": false,
        "source_digest": file_digest,
        "rules": doc.rules,
    });
    if input.write.unwrap_or(false) && !fatal {
        let target_path = checked_path(&root, &target_norm)?;
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)?;
        }
        write_atomic_doc(&target_path, &bytes)?;
        result["written"] = json!(true);
    }
    Ok(result)
}

// ─────────────────────────── Markdown 表格解析与重建 ───────────────────────────

#[derive(Debug, Clone)]
struct TableBlock {
    start: usize,
    end: usize,
    header: Vec<String>,
    rows: Vec<Vec<String>>,
    separator: String,
}

fn split_table_row(line: &str) -> Vec<String> {
    let mut text = line.trim();
    if text.starts_with('|') {
        text = &text[1..];
    }
    if text.ends_with('|') {
        text = &text[..text.len() - 1];
    }
    text.split('|').map(|cell| cell.trim().to_owned()).collect()
}

fn is_table_separator(line: &str) -> bool {
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains('|')
        && compact.chars().all(|c| c == '|' || c == '-' || c == ':')
        && compact.contains('-')
}

fn find_tables(doc: &ParsedDoc, index: usize) -> Vec<TableBlock> {
    let section = &doc.sections[index];
    let mut blocks = Vec::new();
    let mut i = section.start + 1;
    while i + 1 < section.end {
        if doc.lines[i].contains('|') && is_table_separator(&doc.lines[i + 1]) {
            let header = split_table_row(&doc.lines[i]);
            let separator = doc.lines[i + 1].clone();
            let mut rows = Vec::new();
            let mut j = i + 2;
            while j < section.end && doc.lines[j].contains('|') && !doc.lines[j].trim().is_empty() {
                rows.push(split_table_row(&doc.lines[j]));
                j += 1;
            }
            blocks.push(TableBlock {
                start: i,
                end: j,
                header,
                rows,
                separator,
            });
            i = j;
        } else {
            i += 1;
        }
    }
    blocks
}

fn parse_tables(doc: &ParsedDoc, index: usize) -> Vec<Value> {
    find_tables(doc, index)
        .into_iter()
        .enumerate()
        .map(|(table_index, block)| {
            json!({
                "table_index": table_index,
                "line_start": block.start + 1,
                "line_end": block.end,
                "headers": block.header,
                "columns": block.header,
                "rows": block.rows,
                "row_count": block.rows.len(),
            })
        })
        .collect()
}

fn format_table(block: &TableBlock) -> Vec<String> {
    let columns = block
        .header
        .len()
        .max(block.rows.iter().map(Vec::len).max().unwrap_or(0));
    let mut widths = vec![0usize; columns];
    for row in std::iter::once(&block.header).chain(block.rows.iter()) {
        for (index, cell) in row.iter().enumerate().take(columns) {
            widths[index] = widths[index].max(cell.chars().count()).max(3);
        }
    }
    let render = |row: &[String]| {
        let cells: Vec<String> = (0..columns)
            .map(|index| {
                let cell = row.get(index).cloned().unwrap_or_default();
                let pad = widths[index].saturating_sub(cell.chars().count());
                format!("{cell}{}", " ".repeat(pad))
            })
            .collect();
        format!("| {} |", cells.join(" | "))
    };
    let separator = block.separator.clone();
    std::iter::once(render(&block.header))
        .chain(std::iter::once(separator))
        .chain(block.rows.iter().map(|row| render(row)))
        .collect()
}

// ─────────────────────────── doc_edit ───────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocEditInput {
    /// 项目内相对 Markdown 路径
    #[serde(default)]
    pub path: String,
    /// replace_section | insert_section | delete_section | upsert_rule | edit_table_cell |
    /// upsert_table_row | delete_table_row | set_lock | comment_add | comment_resolve |
    /// comment_delete | batch | undo | redo | undo_group | accept_group
    pub action: String,
    #[serde(default)]
    pub anchor: Option<String>,
    #[serde(default)]
    pub new_anchor: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub level: Option<u32>,
    #[serde(default)]
    pub content: Option<String>,
    /// 仅替换本章节自身导语（到首个子标题之前），保留全部子章节。
    #[serde(default)]
    pub own_only: Option<bool>,
    #[serde(default)]
    pub position: Option<String>,
    #[serde(default)]
    pub relative_to: Option<String>,
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default)]
    pub expected_digest: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub actor_id: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub rule: Option<Value>,
    #[serde(default)]
    pub rule_id: Option<String>,
    #[serde(default)]
    pub source_refs: Option<Value>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub decision: Option<String>,
    #[serde(default)]
    pub actor: Option<String>,
    #[serde(default)]
    pub precondition: Option<String>,
    #[serde(default)]
    pub effect: Option<String>,
    #[serde(default)]
    pub failure: Option<String>,
    #[serde(default)]
    pub table_index: Option<u32>,
    #[serde(default)]
    pub row: Option<u32>,
    #[serde(default)]
    pub column: Option<u32>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub values: Option<Vec<String>>,
    #[serde(default)]
    pub cells: Option<Vec<String>>,
    #[serde(default)]
    pub row_values: Option<Vec<String>>,
    #[serde(default)]
    pub locked: Option<bool>,
    #[serde(default)]
    pub comment_id: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub comment_text: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub ops: Option<Vec<Value>>,
}

fn require_anchor(input: &DocEditInput) -> StudioResult<&str> {
    input
        .anchor
        .as_deref()
        .filter(|anchor| !anchor.is_empty())
        .ok_or_else(|| invalid("缺少 anchor", "传入目标章节 anchor"))
}

fn require_section(doc: &ParsedDoc, anchor: &str) -> StudioResult<usize> {
    section_by_anchor(doc, anchor).ok_or_else(|| {
        StudioError::new("ANCHOR_NOT_FOUND", anchor, "先用 doc_read outline 查看锚点")
    })
}

fn clause_lock(doc: &ParsedDoc, index: usize, allow_locked: bool) -> StudioResult<()> {
    if doc.sections[index].effective_locked && !allow_locked {
        return Err(StudioError::new(
            "CLAUSE_LOCKED",
            doc.sections[index].anchor.clone(),
            "该章节被人工锁定（含子树或祖先锁），先用文档视图解锁",
        ));
    }
    Ok(())
}

fn build_heading(level: usize, anchor: Option<&str>, title: &str, locked: bool) -> String {
    let mut line = format!(
        "{} {}",
        "#".repeat(level.clamp(1, 6)),
        if let Some(anchor) = anchor {
            format!("[{anchor}] {title}")
        } else {
            title.to_owned()
        }
    );
    if locked {
        line.push_str(" <!-- pm:locked -->");
    }
    line.trim_end().to_owned()
}

fn end_insert_index(doc: &ParsedDoc) -> usize {
    if doc.lines.last().is_some_and(|line| line.is_empty()) {
        doc.lines.len() - 1
    } else {
        doc.lines.len()
    }
}

fn text_after_table_edit(
    doc: &ParsedDoc,
    index: usize,
    input: &DocEditInput,
) -> StudioResult<String> {
    let blocks = find_tables(doc, index);
    let table_index = input.table_index.unwrap_or(0) as usize;
    let block = blocks.get(table_index).cloned().ok_or_else(|| {
        StudioError::new(
            "TABLE_NOT_FOUND",
            table_index.to_string(),
            "先用 doc_read section 查看 tables",
        )
    })?;
    let mut block = block;
    match input.action.as_str() {
        "edit_table_cell" => {
            let row = input
                .row
                .ok_or_else(|| invalid("edit_table_cell 需要 row", "传入数据行索引"))?
                as usize;
            let column = input
                .column
                .ok_or_else(|| invalid("edit_table_cell 需要 column", "传入列索引"))?
                as usize;
            let value = input.value.clone().unwrap_or_default();
            let target = block.rows.get_mut(row).ok_or_else(|| {
                StudioError::new("TABLE_ROW_NOT_FOUND", row.to_string(), "核对行号")
            })?;
            if column >= target.len() {
                return Err(StudioError::new(
                    "TABLE_COLUMN_NOT_FOUND",
                    column.to_string(),
                    "核对列号",
                ));
            }
            target[column] = value;
        }
        "upsert_table_row" => {
            let row = input.row.unwrap_or(block.rows.len() as u32) as usize;
            let values = input
                .values
                .clone()
                .or_else(|| input.cells.clone())
                .or_else(|| input.row_values.clone())
                .unwrap_or_default();
            if row > block.rows.len() {
                return Err(StudioError::new(
                    "TABLE_ROW_NOT_FOUND",
                    row.to_string(),
                    "只能追加或更新已有数据行",
                ));
            }
            let mut new_row = vec![String::new(); block.header.len()];
            for (index, value) in values.into_iter().enumerate() {
                if index < new_row.len() {
                    new_row[index] = value;
                }
            }
            if row == block.rows.len() {
                block.rows.push(new_row);
            } else {
                block.rows[row] = new_row;
            }
        }
        "delete_table_row" => {
            let row = input
                .row
                .ok_or_else(|| invalid("delete_table_row 需要 row", "传入数据行索引"))?
                as usize;
            if row >= block.rows.len() {
                return Err(StudioError::new(
                    "TABLE_ROW_NOT_FOUND",
                    row.to_string(),
                    "核对行号",
                ));
            }
            block.rows.remove(row);
        }
        _ => unreachable!(),
    }
    let formatted = format_table(&block);
    let mut lines = doc.lines.clone();
    lines.splice(block.start..block.end, formatted);
    Ok(lines.join("\n"))
}

fn text_value(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) => Some(text.trim().to_owned()),
        Some(Value::Array(items)) => Some(
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(", "),
        ),
        Some(Value::Null) | None => None,
        Some(other) => Some(other.to_string()),
    }
}

fn rule_block_from_input(
    op: &DocEditInput,
) -> StudioResult<(String, Option<String>, String, usize)> {
    let empty = Map::new();
    let object = op
        .rule
        .as_ref()
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| op.rule_id.clone())
        .or_else(|| op.anchor.clone())
        .ok_or_else(|| invalid("upsert_rule 需要 rule.id / rule_id / anchor", "传入规则 id"))?;
    validate_id(&id)?;
    let pick = |key: &str, top: &Option<String>| -> Option<String> {
        object
            .get(key)
            .and_then(|value| text_value(Some(value)))
            .or_else(|| top.as_ref().map(|text| text.trim().to_owned()))
    };
    let source_refs = object
        .get("source_refs")
        .and_then(|value| text_value(Some(value)))
        .or_else(|| {
            op.source_refs
                .as_ref()
                .and_then(|value| text_value(Some(value)))
        })
        .unwrap_or_default();
    let status = pick("status", &op.status)
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !["decided", "assumed", "unresolved"].contains(&status.as_str()) {
        return Err(invalid(
            "upsert_rule status 必须是 decided | assumed | unresolved",
            "检查规则 status",
        ));
    }
    let fields = [
        ("decision", pick("decision", &op.decision)),
        ("actor", pick("actor", &op.actor)),
        ("precondition", pick("precondition", &op.precondition)),
        ("effect", pick("effect", &op.effect)),
        ("failure", pick("failure", &op.failure)),
    ];
    for (name, value) in &fields {
        if value.as_deref().is_none_or(|text| text.is_empty()) {
            return Err(invalid(
                format!("upsert_rule 缺少 {name}"),
                "补齐 8 个结构化规则字段",
            ));
        }
    }
    if source_refs.is_empty() {
        return Err(invalid(
            "upsert_rule 缺少 source_refs",
            "补齐 8 个结构化规则字段",
        ));
    }
    let clean = |text: &str| text.replace(['\n', '\r'], " ").trim().to_owned();
    let mut content = String::new();
    content.push_str(&format!("- **status**: {}\n", clean(&status)));
    content.push_str(&format!("- **source_refs**: {}\n", clean(&source_refs)));
    for (name, value) in fields {
        content.push_str(&format!(
            "- **{name}**: {}\n",
            clean(value.as_deref().unwrap_or(""))
        ));
    }
    let explicit_title = op
        .title
        .as_deref()
        .or_else(|| object.get("title").and_then(Value::as_str))
        .map(clean)
        .filter(|text| !text.is_empty());
    Ok((
        id,
        explicit_title,
        content.trim_end().to_owned(),
        op.level.unwrap_or(3) as usize,
    ))
}

fn apply_single_edit(text: &str, op: &DocEditInput, allow_locked: bool) -> StudioResult<String> {
    let doc = parse_doc(text);
    match op.action.as_str() {
        "replace_section" => {
            let index = require_section(&doc, require_anchor(op)?)?;
            clause_lock(&doc, index, allow_locked)?;
            let section = &doc.sections[index];
            let own_only = op.own_only.unwrap_or(false);
            let splice_end = if own_only {
                own_end(&doc, index)
            } else {
                section.end
            };
            let heading = if let Some(title) = op.title.as_deref() {
                build_heading(
                    section.level,
                    section.explicit.then_some(section.anchor.as_str()),
                    title,
                    section.locked,
                )
            } else {
                doc.lines[section.start].clone()
            };
            let content = op.content.clone().unwrap_or_default();
            let mut replacement: Vec<String> = vec![heading];
            let trimmed = content.trim_end_matches('\n');
            if !trimmed.is_empty() {
                replacement.extend(trimmed.split('\n').map(str::to_owned));
            }
            if own_only && splice_end < section.end {
                replacement.push(String::new());
            }
            let mut lines = doc.lines.clone();
            lines.splice(section.start..splice_end, replacement);
            Ok(lines.join("\n"))
        }
        "insert_section" => {
            let new_anchor = op
                .new_anchor
                .clone()
                .or_else(|| op.anchor.clone())
                .ok_or_else(|| {
                    invalid(
                        "insert_section 需要新章节 anchor",
                        "传入 anchor 或 new_anchor",
                    )
                })?;
            validate_id(&new_anchor)?;
            if doc
                .sections
                .iter()
                .any(|section| section.anchor == new_anchor)
            {
                return Err(StudioError::new(
                    "DUPLICATE_ANCHOR",
                    new_anchor,
                    "显式锚点不能重复",
                ));
            }
            let target = op
                .relative_to
                .clone()
                .or_else(|| op.before.clone())
                .or_else(|| op.after.clone())
                .or_else(|| {
                    if op.new_anchor.is_some() {
                        op.anchor.clone()
                    } else {
                        None
                    }
                });
            let mut position = op.position.clone().unwrap_or_else(|| {
                if op.before.is_some() {
                    "before".into()
                } else if op.after.is_some() {
                    "after".into()
                } else {
                    "end".into()
                }
            });
            if op.before.is_some() {
                position = "before".into();
            }
            if op.after.is_some() {
                position = "after".into();
            }
            let level = op.level.unwrap_or(2).clamp(1, 6) as usize;
            let title = op.title.clone().unwrap_or_else(|| "新章节".to_owned());
            let content = op.content.clone().unwrap_or_default();
            let block = format!(
                "{}\n{}",
                build_heading(level, Some(&new_anchor), &title, false),
                content.trim_end_matches('\n')
            );
            let insert_at = match (target.as_deref(), position.as_str()) {
                (Some(target_anchor), "before") => doc
                    .sections
                    .get(require_section(&doc, target_anchor)?)
                    .map(|s| s.start)
                    .unwrap(),
                (Some(target_anchor), "after") => doc
                    .sections
                    .get(require_section(&doc, target_anchor)?)
                    .map(|s| s.end)
                    .unwrap(),
                _ => end_insert_index(&doc),
            };
            let mut lines = doc.lines.clone();
            lines.splice(insert_at..insert_at, block.split('\n').map(str::to_owned));
            Ok(lines.join("\n"))
        }
        "delete_section" => {
            let index = require_section(&doc, require_anchor(op)?)?;
            clause_lock(&doc, index, allow_locked)?;
            let section = &doc.sections[index];
            let mut lines = doc.lines.clone();
            lines.splice(section.start..section.end, std::iter::empty::<String>());
            Ok(lines.join("\n"))
        }
        "upsert_rule" => {
            let (id, explicit_title, block_content, level) = rule_block_from_input(op)?;
            let existing = section_by_anchor(&doc, &id);
            if let Some(index) = existing {
                clause_lock(&doc, index, allow_locked)?;
            }
            let (title, locked) = match existing {
                Some(index) => (
                    explicit_title.unwrap_or_else(|| doc.sections[index].title.clone()),
                    doc.sections[index].locked,
                ),
                None => (
                    explicit_title.unwrap_or_else(|| format!("规则 {id}")),
                    false,
                ),
            };
            let mut block = String::new();
            block.push_str(&build_heading(level, Some(&id), &title, locked));
            block.push('\n');
            block.push_str(&block_content);
            let mut lines = doc.lines.clone();
            match existing {
                Some(index) => {
                    let section = &doc.sections[index];
                    lines.splice(
                        section.start..section.end,
                        block.split('\n').map(str::to_owned),
                    );
                }
                None => {
                    let at = end_insert_index(&doc);
                    lines.splice(at..at, block.split('\n').map(str::to_owned));
                }
            }
            Ok(lines.join("\n"))
        }
        "edit_table_cell" | "upsert_table_row" | "delete_table_row" => {
            let index = require_section(&doc, require_anchor(op)?)?;
            clause_lock(&doc, index, allow_locked)?;
            text_after_table_edit(&doc, index, op)
        }
        "set_lock" => {
            if !allow_locked {
                return Err(StudioError::new(
                    "LOCK_HUMAN_ONLY",
                    "set_lock 只能由人工 UI 通道调用",
                    "在文档视图中点击锁定/解锁",
                ));
            }
            let index = require_section(&doc, require_anchor(op)?)?;
            let want = op.locked.unwrap_or(!doc.sections[index].locked);
            let mut lines = doc.lines.clone();
            let line = lines[doc.sections[index].start].trim_end().to_owned();
            let line = if want {
                if line.contains("<!-- pm:locked -->") {
                    line
                } else {
                    format!("{line} <!-- pm:locked -->")
                }
            } else {
                line.replace("<!-- pm:locked -->", "").trim_end().to_owned()
            };
            lines[doc.sections[index].start] = line;
            Ok(lines.join("\n"))
        }
        other => Err(invalid(
            format!("该动作不是文本编辑动作：{other}"),
            "检查 doc_edit action",
        )),
    }
}

fn history_entry(
    before: &str,
    after: &str,
    owner: &str,
    actor_id: &str,
    group_id: Option<&str>,
    summary: &str,
) -> Value {
    json!({
        "id": format!("entry-{}", &digest(format!("{}:{}:{}", now_ms(), before.len(), after.len()).as_bytes())[..16]),
        "at": now_ms(),
        "owner": owner,
        "actor_id": actor_id,
        "group_id": group_id,
        "undone": false,
        "before": before,
        "after": after,
        "before_digest": digest(before.as_bytes()),
        "after_digest": digest(after.as_bytes()),
        "summary": summary,
    })
}

#[allow(clippy::too_many_arguments)]
fn touch_checkpoint(
    history: &mut Value,
    group_id: &str,
    actor_id: &str,
    owner: &str,
    before: &str,
    after: &str,
    entry_id: &str,
    summary: &str,
) -> StudioResult<()> {
    let checkpoints = history["checkpoints"].as_array_mut().unwrap();
    let before_digest = digest(before.as_bytes());
    let after_digest = digest(after.as_bytes());
    if let Some(checkpoint) = checkpoints
        .iter_mut()
        .find(|item| item["group_id"] == group_id)
    {
        if checkpoint["actor_id"].as_str() != Some(actor_id)
            || checkpoint["owner"].as_str() != Some(owner)
        {
            return Err(StudioError::new(
                "GROUP_OWNERSHIP_MISMATCH",
                group_id,
                "同一 group_id 只能由首次创建的 actor_id 复用",
            ));
        }
        if checkpoint["interrupted"].as_bool() != Some(true)
            && checkpoint["after_digest"].as_str() != Some(before_digest.as_str())
        {
            checkpoint["interrupted"] = json!(true);
            checkpoint["interrupted_at"] = json!(now_ms());
        }
        checkpoint["after_digest"] = json!(after_digest);
        checkpoint["after"] = json!(after);
        checkpoint["updated_at"] = json!(now_ms());
        if let Some(steps) = checkpoint["steps"].as_array_mut() {
            steps.push(json!(entry_id));
        }
    } else {
        checkpoints.push(json!({
            "group_id": group_id,
            "owner": owner,
            "actor_id": actor_id,
            "created_at": now_ms(),
            "updated_at": now_ms(),
            "steps": [entry_id],
            "before": before,
            "after": after,
            "before_digest": before_digest,
            "after_digest": after_digest,
            "interrupted": false,
            "accepted": false,
            "summary": summary,
        }));
        while checkpoints.len() > CHECKPOINT_LIMIT {
            checkpoints.remove(0);
        }
    }
    Ok(())
}

fn history_snapshot_baseline(history: &Value, expected_digest: &str) -> Option<String> {
    let entries = history["entries"].as_array()?;
    for entry in entries.iter().rev() {
        if entry["after_digest"].as_str() == Some(expected_digest)
            && let Some(text) = entry["after"].as_str()
        {
            return Some(text.to_owned());
        }
        if entry["before_digest"].as_str() == Some(expected_digest)
            && let Some(text) = entry["before"].as_str()
        {
            return Some(text.to_owned());
        }
    }
    None
}

fn rebase_anchor(input: &DocEditInput) -> Option<String> {
    if input.anchor.is_some() {
        input.anchor.clone()
    } else if let Some(ops) = &input.ops {
        ops.iter()
            .find_map(|op| op.get("anchor").and_then(Value::as_str).map(str::to_owned))
    } else {
        None
    }
}

fn doc_edit_impl(root: &Path, input: &DocEditInput, ui: bool) -> StudioResult<Value> {
    let root = root.canonicalize()?;
    if input.path.is_empty() {
        return Err(StudioError::new(
            "PATH_REJECTED",
            "",
            "传入项目内相对 Markdown 路径",
        ));
    }
    let dir = sidecar_dir(&root, &input.path);
    fs::create_dir_all(&dir)?;
    let lock = crate::workbench::requests::acquire_lock(&dir.join("writing.lock"))?;
    let result = doc_edit_locked(&root, &dir, input, ui);
    drop(lock);
    if result.is_ok()
        && let Some(run_id) = input.run_id.as_deref()
    {
        let _ = crate::workbench::requests::renew_doc_lease_by_run(&root, run_id);
    }
    result
}

fn doc_edit_locked(root: &Path, dir: &Path, input: &DocEditInput, ui: bool) -> StudioResult<Value> {
    let (text, file_digest) = read_doc_text(root, &input.path)?;
    let mut history = read_history(dir);
    if history["entries"].is_null() {
        history["entries"] = json!([]);
    }
    if history["checkpoints"].is_null() {
        history["checkpoints"] = json!([]);
    }
    let action = input.action.as_str();
    let default_owner = if ui { "human" } else { "ai" };
    match action {
        "undo" | "redo" => {
            if !ui && input.owner.as_deref() == Some("human") {
                return Err(invalid(
                    "AI 通道不能撤销人工修改（owner=human）",
                    "仅工作台人工 UI 可撤销人工修改",
                ));
            }
            let owner = if ui {
                input.owner.as_deref().unwrap_or("human")
            } else {
                "ai"
            };
            if !matches!(owner, "human" | "ai") {
                return Err(invalid("owner 只能是 human 或 ai", "使用默认 owner"));
            }
            let entries = history["entries"].as_array_mut().unwrap();
            let index = if action == "undo" {
                entries
                    .iter()
                    .rposition(|entry| entry["owner"] == owner && entry["undone"] != true)
            } else {
                entries
                    .iter()
                    .rposition(|entry| entry["owner"] == owner && entry["undone"] == true)
            };
            let Some(index) = index else {
                return Ok(json!({"undone": false, "file_digest": file_digest}));
            };
            let entry = entries[index].clone();
            let expected = if action == "undo" {
                entry["after_digest"].as_str().unwrap_or("")
            } else {
                entry["before_digest"].as_str().unwrap_or("")
            };
            if expected != file_digest {
                return Err(StudioError::new(
                    "UNDO_CONFLICT",
                    "文档在撤销前已再次变化",
                    "重新读取后重试",
                ));
            }
            let target = if action == "undo" {
                entry["before"].as_str().unwrap_or("")
            } else {
                entry["after"].as_str().unwrap_or("")
            };
            write_atomic_doc(&checked_doc(root, &input.path)?, target)?;
            entries[index]["undone"] = json!(action == "undo");
            let updated = entries[index].clone();
            save_sidecar_json(dir, "history.json", &history)?;
            return Ok(
                json!({"undone": action == "undo", "redo": action == "redo", "entry": updated, "file_digest": digest(target.as_bytes())}),
            );
        }
        "undo_group" => {
            let group_id = input
                .group_id
                .as_deref()
                .ok_or_else(|| invalid("undo_group 需要 group_id", "传入 group_id"))?;
            let checkpoints = history["checkpoints"].as_array_mut().unwrap();
            let index = checkpoints
                .iter()
                .position(|item| item["group_id"] == group_id)
                .ok_or_else(|| StudioError::new("GROUP_NOT_FOUND", group_id, "没有对应检查点"))?;
            let checkpoint = &mut checkpoints[index];
            if let Some(actor) = input.actor_id.as_deref()
                && checkpoint["actor_id"].as_str() != Some(actor)
            {
                return Err(StudioError::new(
                    "GROUP_OWNERSHIP_MISMATCH",
                    group_id,
                    "group_id 不属于该 actor_id",
                ));
            }
            if checkpoint["interrupted"].as_bool() == Some(true) {
                return Err(StudioError::new(
                    "UNDO_CONFLICT",
                    group_id,
                    "该轮次中途被人类修改（interrupted），拒绝覆盖",
                ));
            }
            if checkpoint["after_digest"].as_str() != Some(file_digest.as_str()) {
                checkpoint["interrupted"] = json!(true);
                save_sidecar_json(dir, "history.json", &history)?;
                return Err(StudioError::new(
                    "UNDO_CONFLICT",
                    group_id,
                    "该轮次之后文档又发生变化，拒绝覆盖",
                ));
            }
            let before = checkpoint["before"].as_str().unwrap_or("").to_owned();
            write_atomic_doc(&checked_doc(root, &input.path)?, &before)?;
            checkpoint["undone"] = json!(true);
            for entry in history["entries"].as_array_mut().unwrap() {
                if entry["group_id"] == group_id {
                    entry["undone"] = json!(true);
                }
            }
            save_sidecar_json(dir, "history.json", &history)?;
            return Ok(
                json!({"undone_group": true, "group_id": group_id, "file_digest": digest(before.as_bytes())}),
            );
        }
        "accept_group" => {
            let group_id = input
                .group_id
                .as_deref()
                .ok_or_else(|| invalid("accept_group 需要 group_id", "传入 group_id"))?;
            let checkpoints = history["checkpoints"].as_array_mut().unwrap();
            let checkpoint = checkpoints
                .iter_mut()
                .find(|item| item["group_id"] == group_id)
                .ok_or_else(|| StudioError::new("GROUP_NOT_FOUND", group_id, "没有对应检查点"))?;
            checkpoint["accepted"] = json!(true);
            checkpoint["accepted_at"] = json!(now_ms());
            save_sidecar_json(dir, "history.json", &history)?;
            return Ok(json!({"accepted": true, "group_id": group_id, "file_digest": file_digest}));
        }
        "comment_add" | "comment_resolve" | "comment_delete" => {
            let mut comments = read_comments(dir);
            let items = comments["comments"].as_array_mut().unwrap();
            if action == "comment_add" {
                let anchor = require_anchor(input)?;
                require_section(&parse_doc(&text), anchor)?;
                let body = input
                    .text
                    .clone()
                    .or_else(|| input.comment_text.clone())
                    .or_else(|| input.content.clone())
                    .unwrap_or_default();
                if body.trim().is_empty() || body.chars().count() > 4000 {
                    return Err(invalid("批注内容需 1 至 4000 字符", "填写批注"));
                }
                let comment = json!({
                    "id": format!("comment-{}", &digest(format!("{}:{}:{}", anchor, body, now_ms()).as_bytes())[..12]),
                    "anchor": anchor,
                    "text": body,
                    "author": input.author.clone().unwrap_or_else(|| "human".into()),
                    "created_at": now_ms(),
                    "resolved": false,
                    "resolved_at": null,
                });
                items.push(comment.clone());
                save_sidecar_json(dir, "comments.json", &comments)?;
                return Ok(json!({"comment": comment, "file_digest": file_digest}));
            }
            let comment_id = input
                .comment_id
                .as_deref()
                .ok_or_else(|| invalid("需要 comment_id", "传入 comment_id"))?;
            let index = items
                .iter()
                .position(|item| item["id"] == comment_id)
                .ok_or_else(|| {
                    StudioError::new(
                        "COMMENT_NOT_FOUND",
                        comment_id,
                        "先用 doc_read comments 查看批注",
                    )
                })?;
            if action == "comment_resolve" {
                items[index]["resolved"] = json!(true);
                items[index]["resolved_at"] = json!(now_ms());
                let comment = items[index].clone();
                save_sidecar_json(dir, "comments.json", &comments)?;
                return Ok(json!({"comment": comment, "file_digest": file_digest}));
            }
            items.remove(index);
            save_sidecar_json(dir, "comments.json", &comments)?;
            return Ok(json!({"deleted": comment_id, "file_digest": file_digest}));
        }
        _ => {}
    }

    // expected_digest + 同文件跨章节自动 rebase。
    let mut rebased = false;
    if let Some(expected) = input.expected_digest.as_deref()
        && expected != file_digest
    {
        let baseline = history_snapshot_baseline(&history, expected).ok_or_else(|| {
            StudioError::new(
                "REVISION_CONFLICT",
                "expected_digest 已过期",
                "重新读取文档后再编辑",
            )
        })?;
        let old = parse_doc(&baseline);
        let now = parse_doc(&text);
        let anchor = rebase_anchor(input).ok_or_else(|| {
            StudioError::new(
                "REVISION_CONFLICT",
                "缺少可重定位的 anchor",
                "重新读取文档后再编辑",
            )
        })?;
        let own_only = input.own_only.unwrap_or(false);
        match (
            text_by_anchor(&old, &anchor, own_only),
            text_by_anchor(&now, &anchor, own_only),
        ) {
            (Some(old_text), Some(new_text)) if old_text == new_text => {}
            (Some(_), Some(_)) => {
                return Err(StudioError::new(
                    "REVISION_CONFLICT",
                    "目标章节已被并发修改",
                    "重新读取后再编辑",
                ));
            }
            (None, None) => {}
            _ => {
                return Err(StudioError::new(
                    "REVISION_CONFLICT",
                    "目标章节已被删除或新增",
                    "重新读取后再编辑",
                ));
            }
        }
        rebased = true;
    }

    if !ui && input.owner.as_deref() == Some("human") {
        return Err(invalid(
            "AI 通道不能伪造 owner=human",
            "CLI/MCP 调用请使用默认 owner=ai",
        ));
    }
    let owner = if ui {
        input.owner.as_deref().unwrap_or(default_owner)
    } else {
        "ai"
    };
    if !matches!(owner, "human" | "ai") {
        return Err(invalid("owner 只能是 human 或 ai", "使用默认 owner"));
    }
    let actor_id = input.actor_id.clone().unwrap_or_else(|| {
        if owner == "human" {
            "human".into()
        } else {
            "ai".into()
        }
    });
    let summary = input
        .summary
        .clone()
        .unwrap_or_else(|| input.action.clone());
    let (new_text, changed) = if action == "batch" {
        let ops = input.ops.clone().unwrap_or_default();
        if ops.is_empty() || ops.len() > MAX_BATCH {
            return Err(invalid("batch 需要 1 至 32 条操作", "传入 ops"));
        }
        let mut working = text.clone();
        for (index, op_value) in ops.iter().enumerate() {
            let mut op: DocEditInput =
                serde_json::from_value(op_value.clone()).map_err(|error| {
                    invalid(
                        format!("batch 第 {} 条无效：{error}", index + 1),
                        "检查 ops 内字段",
                    )
                })?;
            if op.path.is_empty() {
                op.path = input.path.clone();
            }
            if matches!(
                op.action.as_str(),
                "comment_add"
                    | "comment_resolve"
                    | "comment_delete"
                    | "set_lock"
                    | "undo"
                    | "redo"
                    | "undo_group"
                    | "accept_group"
                    | "batch"
            ) {
                return Err(invalid(
                    "batch 只接受内容编辑动作",
                    "拆出批注/锁/撤销等外层操作",
                ));
            }
            working = apply_single_edit(&working, &op, ui)?;
        }
        (working, true)
    } else {
        let new_text = apply_single_edit(&text, input, ui)?;
        let changed = new_text != text;
        (new_text, changed)
    };

    if changed {
        let mut entry = history_entry(
            &text,
            &new_text,
            owner,
            &actor_id,
            input.group_id.as_deref(),
            &summary,
        );
        let mut anchors: Vec<String> = Vec::new();
        if let Some(anchor) = input.anchor.as_deref() {
            anchors.push(anchor.to_owned());
        }
        if let Some(ops) = input.ops.as_deref() {
            for op in ops {
                if let Some(anchor) = op.get("anchor").and_then(Value::as_str) {
                    anchors.push(anchor.to_owned());
                }
            }
        }
        entry["anchors"] = json!(anchors);
        let entry_id = entry["id"].as_str().unwrap_or("").to_owned();
        history["entries"].as_array_mut().unwrap().push(entry);
        while history["entries"].as_array().unwrap().len() > HISTORY_LIMIT {
            history["entries"].as_array_mut().unwrap().remove(0);
        }
        if owner == "ai"
            && let Some(group_id) = input.group_id.as_deref()
        {
            touch_checkpoint(
                &mut history,
                group_id,
                &actor_id,
                owner,
                &text,
                &new_text,
                &entry_id,
                &summary,
            )?;
        }
        write_atomic_doc(&checked_doc(root, &input.path)?, &new_text)?;
        save_sidecar_json(dir, "history.json", &history)?;
    }
    let final_digest = digest(new_text.as_bytes());
    Ok(json!({
        "path": norm(&input.path),
        "action": action,
        "file_digest": final_digest,
        "changed": changed,
        "rebased": rebased,
        "owner": owner,
        "group_id": input.group_id,
        "summary": summary,
        "entry_count": history["entries"].as_array().map_or(0, Vec::len),
    }))
}

pub fn doc_edit(root: &Path, input: &DocEditInput) -> StudioResult<Value> {
    doc_edit_impl(root, input, false)
}

/// 仅由 Studio 本地同源 UI 通道调用：显式内部标志允许锁定章节与 set_lock（防误改协议护栏，非 OS 安全边界）。
pub fn doc_edit_ui(root: &Path, input: &DocEditInput) -> StudioResult<Value> {
    doc_edit_impl(root, input, true)
}
