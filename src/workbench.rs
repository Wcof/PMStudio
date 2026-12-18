//! 3.0 工作台核心：个人作用域、插件宿主、人类待办与 Agent 任务分离，以及首页聚合。
//!
//! 这里只定义协议和通用能力。消息、待办、任务、文档、原型都作为插件贡献数据；
//! 核心不直接实现它们的业务规则，只负责发现、校验、聚合和隔离失败。

use crate::{
    contracts::{StudioError, StudioResult, digest},
    studio,
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeSet,
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub mod mcp_client;
pub mod requests;

const PROTOCOL_VERSION: u32 = 1;
const LATEST_PROTOCOL_VERSION: u32 = 2;
const MAX_PLUGIN_FILES: usize = 100;
const MAX_PLUGIN_BYTES: u64 = 2 * 1024 * 1024;
const MAX_DATA_BYTES: u64 = 4 * 1024 * 1024;
const MAX_HOME_ITEMS: usize = 200;
const PROCESS_TIMEOUT: Duration = Duration::from_secs(3);

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn next_id(prefix: &str) -> String {
    let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", now_ms())
}

fn invalid(message: impl Into<String>, action: &str) -> StudioError {
    StudioError::new("INVALID_INPUT", message, action)
}

/// 个人工作台根目录。沿用现有 PM_STUDIO_HOME，便于安装、测试和多个 profile 隔离。
pub fn personal_home() -> StudioResult<PathBuf> {
    if let Some(value) = env::var_os("PM_STUDIO_HOME")
        && !value.is_empty()
    {
        return Ok(PathBuf::from(value));
    }
    let home = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            StudioError::new(
                "HOME_UNAVAILABLE",
                "找不到当前用户目录",
                "设置 HOME 或 PM_STUDIO_HOME 后重试",
            )
        })?;
    Ok(PathBuf::from(home).join(".pm-studio"))
}

fn workbench_dir() -> StudioResult<PathBuf> {
    Ok(personal_home()?.join("workbench"))
}

fn plugins_dir(workbench: &Path) -> PathBuf {
    workbench.join("plugins")
}

fn safe_relative(path: &str) -> StudioResult<PathBuf> {
    if path.is_empty() || path.len() > 200 || path.contains(['\\', ':']) || path.starts_with('/') {
        return Err(StudioError::new(
            "PATH_REJECTED",
            path,
            "插件文件使用插件目录内的相对路径",
        ));
    }
    let mut output = PathBuf::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(StudioError::new(
                "PATH_REJECTED",
                path,
                "插件路径不能包含空段或上级目录",
            ));
        }
        output.push(part);
    }
    Ok(output)
}

fn read_bounded(path: &Path, limit: u64) -> StudioResult<Vec<u8>> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(StudioError::new(
            "SIZE_LIMIT",
            path.display().to_string(),
            "减小工作台文件或插件数据大小",
        ));
    }
    Ok(fs::read(path)?)
}

fn write_atomic(path: &Path, content: &[u8]) -> StudioResult<()> {
    let parent = path.parent().ok_or_else(|| {
        StudioError::new(
            "PATH_REJECTED",
            path.display().to_string(),
            "提供有效父目录",
        )
    })?;
    fs::create_dir_all(parent)?;
    let name = path
        .file_name()
        .ok_or_else(|| StudioError::new("PATH_REJECTED", "文件名为空", "使用普通文件名"))?
        .to_string_lossy();
    let temporary = parent.join(format!(".workbench-write-{name}-{}", next_id("tmp")));
    let result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(content)?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(Into::into)
}

fn write_json(path: &Path, value: &Value) -> StudioResult<()> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    write_atomic(path, &bytes)
}

fn read_json(path: &Path, limit: u64) -> StudioResult<Value> {
    let bytes = read_bounded(path, limit)?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn load_json_or_default(path: &Path, default: Value) -> StudioResult<Value> {
    if !path.exists() {
        return Ok(default);
    }
    read_json(path, MAX_DATA_BYTES)
}

fn extract_items(value: &Value) -> Vec<Value> {
    if let Some(array) = value.as_array() {
        return array.clone();
    }
    value
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn clean_item(mut value: Value) -> Value {
    if let Some(object) = value.as_object_mut() {
        for key in ["plugin", "key", "read", "archived"] {
            object.remove(key);
        }
    }
    value
}

fn load_items_file(path: &Path) -> StudioResult<Vec<Value>> {
    let value = load_json_or_default(path, json!({"schema_version": 1, "items": []}))?;
    Ok(extract_items(&value))
}

fn save_items_file(path: &Path, items: &[Value]) -> StudioResult<()> {
    write_json(
        path,
        &json!({"schema_version": 1, "items": items.iter().map(|v| clean_item(v.clone())).collect::<Vec<_>>()}),
    )
}

fn item_id(value: &Value, index: usize) -> String {
    value
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty() && id.len() <= 120)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let bytes = serde_json::to_vec(value).unwrap_or_default();
            format!("item-{}-{}", &digest(&bytes)[..12], index)
        })
}

fn text_field(value: &Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn normalize_todo(value: &Value, plugin: &str, index: usize) -> Option<Value> {
    let title = text_field(value, &["title", "content", "text"]);
    if title.is_empty() || title.len() > 500 {
        return None;
    }
    let id = item_id(value, index);
    let raw_status = text_field(value, &["status"]);
    let status = match raw_status.as_str() {
        "done" | "completed" | "complete" => "done",
        "snoozed" | "snooze" | "later" => "snoozed",
        _ => "open",
    };
    let priority = match text_field(value, &["priority"]).as_str() {
        "high" | "p1" | "urgent" => "high",
        "low" | "p3" => "low",
        _ => "normal",
    };
    let notes = text_field(value, &["notes", "note", "description"]);
    let due = value
        .get("due")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 80)
        .map(str::to_owned);
    let source_ref = value
        .get("source_ref")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let created_at = value
        .get("created_at")
        .and_then(Value::as_u64)
        .unwrap_or_else(now_ms);
    let updated_at = value
        .get("updated_at")
        .and_then(Value::as_u64)
        .unwrap_or(created_at);
    let completed_at = value
        .get("completed_at")
        .and_then(Value::as_u64)
        .or_else(|| (status == "done").then_some(updated_at));
    Some(json!({
        "id": id,
        "key": format!("{plugin}:{id}"),
        "plugin": plugin,
        "title": title,
        "notes": notes,
        "status": status,
        "due": due,
        "priority": priority,
        "source_ref": source_ref,
        "created_at": created_at,
        "updated_at": updated_at,
        "completed_at": completed_at,
        "human": true,
    }))
}

fn normalize_notification(value: &Value, plugin: &str, index: usize) -> Option<Value> {
    let title = text_field(value, &["title", "subject", "text"]);
    if title.is_empty() || title.len() > 500 {
        return None;
    }
    let id = item_id(value, index);
    let summary = text_field(value, &["summary", "body", "description"]);
    let kind = {
        let kind = text_field(value, &["kind", "type"]);
        if kind.is_empty() {
            "message".to_owned()
        } else {
            kind
        }
    };
    let severity = {
        let severity = text_field(value, &["severity", "level"]);
        if severity.is_empty() {
            "info".to_owned()
        } else {
            severity
        }
    };
    let mut source = text_field(value, &["source", "project_name"]);
    if source.is_empty() {
        source = plugin.to_owned();
    }
    let link = value.get("link").and_then(Value::as_str).map(str::to_owned);
    let route = value.get("route").filter(|v| v.is_object()).cloned();
    let time = value
        .get("time")
        .or_else(|| value.get("created_at"))
        .and_then(Value::as_u64)
        .unwrap_or_else(now_ms);
    Some(json!({
        "id": id,
        "key": format!("{plugin}:{id}"),
        "plugin": plugin,
        "title": title,
        "summary": summary,
        "kind": kind,
        "severity": severity,
        "source": source,
        "link": link,
        "route": route,
        "time": time,
        "read": false,
        "archived": false,
    }))
}

fn normalize_external_task(value: &Value, plugin: &str, index: usize) -> Option<Value> {
    let title = text_field(value, &["title", "goal", "name"]);
    if title.is_empty() || title.len() > 500 {
        return None;
    }
    let id = item_id(value, index);
    let status = {
        let status = text_field(value, &["status"]);
        if status.is_empty() {
            "running".to_owned()
        } else {
            status
        }
    };
    let needs_action = value
        .get("needs_action")
        .and_then(Value::as_bool)
        .unwrap_or(matches!(
            status.as_str(),
            "waiting_input" | "waiting_capability" | "blocked" | "failed"
        ));
    Some(json!({
        "id": id,
        "key": format!("{plugin}:{id}"),
        "plugin": plugin,
        "title": title,
        "goal": text_field(value, &["goal", "title"]),
        "status": status,
        "stage": text_field(value, &["stage"]),
        "project": text_field(value, &["project"]),
        "project_name": text_field(value, &["project_name"]),
        "next_action": text_field(value, &["next_action", "summary"]),
        "updated": value.get("updated").and_then(Value::as_u64).unwrap_or_else(now_ms),
        "needs_action": needs_action,
        "agent": true,
        "route": value.get("route").filter(|v| v.is_object()).cloned(),
    }))
}

fn normalize_metric(value: &Value, plugin: &str, index: usize) -> Option<Value> {
    let key = {
        let key = text_field(value, &["key", "id", "name"]);
        if key.is_empty() {
            format!("metric-{index}")
        } else {
            key
        }
    };
    let label = {
        let label = text_field(value, &["label", "title"]);
        if label.is_empty() { key.clone() } else { label }
    };
    let raw = value.get("value").cloned().unwrap_or(Value::Null);
    if raw.is_null() || raw.is_array() || raw.is_object() {
        return None;
    }
    Some(json!({
        "key": format!("{plugin}:{key}"),
        "plugin": plugin,
        "label": label,
        "value": raw,
        "unit": text_field(value, &["unit"]),
        "detail": text_field(value, &["detail", "description"]),
        "tone": text_field(value, &["tone"]),
        "link": value.get("link").cloned().unwrap_or(Value::Null),
    }))
}

fn normalize_custom_cards(value: &Value, plugin: &str) -> Vec<Value> {
    let cards = if let Some(array) = value.as_array() {
        array.clone()
    } else {
        value
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    cards
        .into_iter()
        .filter_map(|card| {
            let title = text_field(&card, &["title", "label"]);
            if title.is_empty() {
                return None;
            }
            let id = {
                let id = text_field(&card, &["id"]);
                if id.is_empty() {
                    format!("card-{}", &digest(title.as_bytes())[..8])
                } else {
                    id
                }
            };
            let items = card
                .get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|item| {
                    let title = text_field(&item, &["title", "label", "text"]);
                    (!title.is_empty()).then(|| {
                        json!({
                            "title": title,
                            "summary": text_field(&item, &["summary", "description"]),
                            "badge": text_field(&item, &["badge", "status"]),
                            "link": item.get("link").cloned().unwrap_or(Value::Null),
                        })
                    })
                })
                .collect::<Vec<_>>();
            Some(json!({
                "id": format!("{plugin}:{id}"),
                "plugin": plugin,
                "title": title,
                "kind": "list",
                "items": items,
            }))
        })
        .collect()
}

#[derive(Debug, Clone)]
enum Runtime {
    Builtin,
    Declarative,
    Process { command: String, args: Vec<String> },
}

#[derive(Debug, Clone)]
struct McpConfig {
    transport: String,
    command: Option<String>,
    args: Vec<String>,
    cwd: Option<String>,
    url: Option<String>,
    timeout_ms: u64,
}

#[derive(Debug, Clone)]
struct PluginEntry {
    id: String,
    name: String,
    version: String,
    description: String,
    source: String,
    scope: String,
    protocol: u32,
    pack: String,
    runtime_kind: String,
    enabled: bool,
    capabilities: Map<String, Value>,
    capability_names: Vec<String>,
    tools: Vec<Value>,
    skills: Vec<Value>,
    contributes: Value,
    mcp: Option<McpConfig>,
    runtime: Runtime,
    dir: Option<PathBuf>,
    error: Option<String>,
}

impl PluginEntry {
    fn info(&self) -> Value {
        let local_process = matches!(self.runtime_kind.as_str(), "process" | "mcp");
        let (permission, permission_label) = match local_process {
            false => ("readonly-sandbox-view", "只读/沙箱视图"),
            true => ("local-process-host-privilege", "本地进程 · 宿主同权限"),
        };
        json!({
            "id": self.id,
            "name": self.name,
            "version": self.version,
            "description": self.description,
            "source": self.source,
            "scope": self.scope,
            "protocol": self.protocol,
            "pack": self.pack,
            "enabled": self.enabled,
            "capabilities": self.capability_names,
            "tools": self.tools,
            "skills": self.skills,
            "skill_count": self.skills.len(),
            "contributes": self.contributes,
            "permission": permission,
            "permission_label": permission_label,
            "runtime_kind": self.runtime_kind,
            "mcp": self.mcp.as_ref().map(|mcp| json!({
                "transport": mcp.transport,
                "lazy": true,
                "status": "lazy",
                "timeout_ms": mcp.timeout_ms,
            })),
            "error": self.error,
            "path": self.dir.as_ref().map(|dir| dir.display().to_string()),
        })
    }
    fn supports(&self, capability: &str) -> bool {
        self.capabilities.contains_key(capability)
    }
    fn capability_file(&self, capability: &str) -> StudioResult<String> {
        let default = match capability {
            "todos" => "todos.json",
            "notifications" => "messages.json",
            "tasks" => "tasks.json",
            "metrics" => "metrics.json",
            "cards" => "cards.json",
            _ => {
                return Err(invalid(
                    format!("未知插件能力 {capability}"),
                    "核对插件清单",
                ));
            }
        };
        match self.capabilities.get(capability) {
            Some(Value::Object(object)) => object
                .get("file")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| Some(default.to_owned()))
                .ok_or_else(|| invalid("插件能力配置无效", "使用 file 指定插件目录内的数据文件")),
            _ => Ok(default.to_owned()),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    protocol: u32,
    id: String,
    name: String,
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default = "default_scope")]
    scope: String,
    #[serde(default)]
    runtime: ManifestRuntime,
    #[serde(default)]
    capabilities: Map<String, Value>,
    #[serde(default)]
    tools: Vec<ManifestTool>,
    #[serde(default)]
    pack: Option<String>,
    #[serde(default)]
    mcp: Option<ManifestMcp>,
    #[serde(default)]
    skills: Vec<ManifestSkill>,
    #[serde(default)]
    contributes: Option<ManifestContributes>,
}

fn default_scope() -> String {
    "personal".into()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestRuntime {
    #[serde(default = "default_runtime_kind")]
    kind: String,
    command: Option<String>,
    #[serde(default)]
    args: Vec<String>,
}

impl Default for ManifestRuntime {
    fn default() -> Self {
        Self {
            kind: default_runtime_kind(),
            command: None,
            args: Vec::new(),
        }
    }
}

fn default_runtime_kind() -> String {
    "declarative".into()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestTool {
    name: String,
    description: String,
    #[serde(default)]
    input_schema: Option<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestMcp {
    transport: String,
    #[serde(default)]
    command: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestSkill {
    id: String,
    title: String,
    summary: String,
    path: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestContributes {
    #[serde(default)]
    views: Vec<ManifestView>,
    #[serde(default)]
    commands: Vec<ManifestCommand>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestView {
    id: String,
    title: String,
    slot: String,
    entry: String,
    #[serde(default)]
    order: Option<i64>,
    #[serde(default)]
    standalone: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestCommand {
    id: String,
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tool: Option<String>,
    #[serde(default)]
    dispatch_kind: Option<String>,
    #[serde(default)]
    prompt_template: Option<String>,
}

fn validate_plugin_id(id: &str) -> StudioResult<()> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || id.starts_with('-')
        || id.ends_with('-')
    {
        return Err(invalid(
            format!("插件标识 {id:?} 无效"),
            "使用 1 至 64 位小写字母、数字或短横线",
        ));
    }
    Ok(())
}

fn plugin_checked_path(dir: &Path, relative: &str) -> StudioResult<PathBuf> {
    let rel = safe_relative(relative)?;
    let candidate = dir.join(rel);
    let metadata = fs::symlink_metadata(&candidate).map_err(|_| {
        invalid(
            format!("插件文件不存在：{relative}"),
            "核对插件目录内的相对路径",
        )
    })?;
    if metadata.file_type().is_symlink() {
        return Err(StudioError::new(
            "PATH_REJECTED",
            relative,
            "插件文件不能是符号链接",
        ));
    }
    let root = dir.canonicalize()?;
    let target = candidate.canonicalize()?;
    if !target.starts_with(&root) {
        return Err(StudioError::new(
            "PATH_REJECTED",
            relative,
            "插件文件必须位于插件目录内",
        ));
    }
    Ok(target)
}

fn manifest_to_entry(
    manifest: Manifest,
    source: &str,
    dir: Option<PathBuf>,
    enabled: bool,
) -> StudioResult<PluginEntry> {
    let Manifest {
        protocol,
        id,
        name,
        version,
        description,
        scope,
        runtime: runtime_manifest,
        capabilities: capability_values,
        tools: manifest_tools,
        pack,
        mcp: mcp_manifest,
        skills: manifest_skills,
        contributes: manifest_contributes,
    } = manifest;
    validate_plugin_id(&id)?;
    if protocol != 1 && protocol != LATEST_PROTOCOL_VERSION {
        return Err(StudioError::new(
            "PLUGIN_PROTOCOL_UNSUPPORTED",
            format!("{id} 使用协议版本 {protocol}"),
            "按 workbench_protocol 的 v1 / v2 清单编写插件",
        ));
    }
    let is_v2 = protocol == LATEST_PROTOCOL_VERSION;
    if !is_v2
        && (pack.is_some()
            || mcp_manifest.is_some()
            || !manifest_skills.is_empty()
            || manifest_contributes.is_some())
    {
        return Err(invalid(
            "protocol:1 插件仅允许 v1 字段",
            "升级为 protocol:2 后使用 mcp、skills 与 contributes",
        ));
    }
    if name.trim().is_empty() || name.len() > 200 || version.trim().is_empty() || version.len() > 80
    {
        return Err(invalid(
            "插件名称或版本无效",
            "使用非空的 name 和 version 字段",
        ));
    }
    if !matches!(scope.as_str(), "personal" | "project" | "both") {
        return Err(invalid(
            format!("未知插件作用域 {scope}"),
            "scope 使用 personal、project 或 both",
        ));
    }
    let allowed = ["todos", "notifications", "tasks", "metrics", "cards"];
    let mut capabilities = Map::new();
    let mut capability_names = Vec::new();
    for (key, value) in capability_values {
        if !allowed.contains(&key.as_str()) {
            return Err(invalid(
                format!("未知插件能力 {key}"),
                "capabilities 只支持 todos、notifications、tasks、metrics、cards",
            ));
        }
        match &value {
            Value::Bool(false) | Value::Null => continue,
            Value::Bool(true) | Value::Object(_) => {}
            _ => {
                return Err(invalid(
                    format!("插件能力 {key} 配置无效"),
                    "能力使用 true 或 { \"file\": \"相对路径\" }",
                ));
            }
        }
        capability_names.push(key.clone());
        capabilities.insert(key, value);
    }
    let mut tools = Vec::new();
    let mut seen_tools = BTreeSet::new();
    for tool in manifest_tools {
        if tool.name.trim().is_empty()
            || tool.name.len() > 100
            || !seen_tools.insert(tool.name.clone())
        {
            return Err(invalid(
                "插件工具名无效或重复",
                "tools[].name 使用唯一且非空的名称",
            ));
        }
        tools.push(json!({
            "name": tool.name,
            "description": tool.description,
            "input_schema": tool.input_schema.unwrap_or_else(|| json!({"type": "object"})),
        }));
    }

    let mut skills = Vec::new();
    if !manifest_skills.is_empty() {
        if manifest_skills.len() > 16 {
            return Err(invalid("skills 最多 16 项", "减少插件 skills 数量"));
        }
        let Some(root) = dir.as_ref() else {
            return Err(invalid("插件缺少目录", "重新安装插件"));
        };
        let mut seen_skill = BTreeSet::new();
        for skill in manifest_skills {
            crate::contracts::validate_id(&skill.id)?;
            if skill.title.chars().count() > 80 || skill.summary.chars().count() > 160 {
                return Err(invalid(
                    "skill title <= 80 且 summary <= 160 字符",
                    "精简 skill 的标题或摘要",
                ));
            }
            if skill.title.trim().is_empty() || !seen_skill.insert(skill.id.clone()) {
                return Err(invalid("skill id 重复或标题为空", "使用唯一 skill id"));
            }
            let path = plugin_checked_path(root, &skill.path)?;
            if path
                .extension()
                .and_then(|value| value.to_str())
                .is_none_or(|ext| !ext.eq_ignore_ascii_case("md"))
                || fs::metadata(&path)?.len() > 256 * 1024
            {
                return Err(invalid(
                    "skill 必须是插件目录内不超过 256 KiB 的 .md 文件",
                    "把 SKILL.md 放入插件目录的 skills 子目录",
                ));
            }
            skills.push(json!({
                "id": skill.id,
                "title": skill.title,
                "summary": skill.summary,
                "path": skill.path,
            }));
        }
    }

    let mut contributes_views = Vec::new();
    let mut contributes_commands = Vec::new();
    if let Some(contributes) = manifest_contributes {
        if contributes.views.len() > 8 || contributes.commands.len() > 16 {
            return Err(invalid(
                "contributes 超过上限（views 8 / commands 16）",
                "精简插件贡献",
            ));
        }
        let mut view_ids = BTreeSet::new();
        for view in contributes.views {
            crate::contracts::validate_id(&view.id)?;
            if !view_ids.insert(view.id.clone()) {
                return Err(invalid("contributes.views id 重复", "使用唯一视图 id"));
            }
            if view.title.trim().is_empty()
                || view.title.chars().count() > 80
                || !matches!(
                    view.slot.as_str(),
                    "home-card" | "project-tab" | "sidebar-panel"
                )
            {
                return Err(invalid(
                    "view 的 title 或 slot 无效",
                    "slot 使用 home-card、project-tab 或 sidebar-panel",
                ));
            }
            if let Some(builtin_id) = view.entry.strip_prefix("builtin:") {
                if source != "builtin" {
                    return Err(invalid(
                        "第三方插件不能使用 builtin: 视图",
                        "第三方视图 entry 使用插件目录内的 .html 相对路径",
                    ));
                }
                crate::contracts::validate_id(builtin_id)?;
            } else {
                let root = dir
                    .as_ref()
                    .ok_or_else(|| invalid("插件缺少目录", "重新安装插件"))?;
                let path = plugin_checked_path(root, &view.entry)?;
                if !path.is_file()
                    || path
                        .extension()
                        .and_then(|value| value.to_str())
                        .is_none_or(|ext| !ext.eq_ignore_ascii_case("html"))
                {
                    return Err(invalid(
                        "view entry 必须是插件目录内存在的 .html 文件",
                        "把视图页面放入插件目录并填写相对路径",
                    ));
                }
            }
            contributes_views.push(json!({
                "id": view.id,
                "title": view.title,
                "slot": view.slot,
                "entry": view.entry,
                "order": view.order.unwrap_or(100),
                "standalone": view.standalone.unwrap_or(false),
            }));
        }
        let mut command_ids = BTreeSet::new();
        for command in contributes.commands {
            crate::contracts::validate_id(&command.id)?;
            if !command_ids.insert(command.id.clone()) || command.title.chars().count() > 80 {
                return Err(invalid(
                    "contributes.commands id 重复或 title 过长",
                    "修正命令贡献",
                ));
            }
            let mut normalized = json!({
                "id": command.id,
                "title": command.title,
                "description": command.description,
            });
            if let Some(tool) = command.tool.as_deref() {
                if !seen_tools.contains(tool) {
                    return Err(invalid(
                        "command.tool 必须是本插件声明的工具",
                        "核对 tools 名称",
                    ));
                }
                normalized["tool"] = json!(tool);
            } else if let Some(kind) = command.dispatch_kind.as_deref() {
                let template = command.prompt_template.as_deref().unwrap_or("");
                if kind != "workbench"
                    || template.trim().is_empty()
                    || template.chars().count() > 4000
                {
                    return Err(invalid(
                        "dispatch_kind 仅支持 workbench，且 prompt_template 必填",
                        "补齐命令的 dispatch_kind 与 prompt_template",
                    ));
                }
                normalized["dispatch_kind"] = json!(kind);
                normalized["prompt_template"] = json!(template);
            } else {
                return Err(invalid(
                    "command 需要 tool 或 dispatch_kind + prompt_template",
                    "补齐命令绑定",
                ));
            }
            contributes_commands.push(normalized);
        }
    }

    let mcp_config = match mcp_manifest {
        Some(mcp) => {
            if runtime_manifest.kind != "mcp" {
                return Err(invalid(
                    "只有 runtime.kind=mcp 才能配置 mcp",
                    "调整 runtime.kind 或移除 mcp 字段",
                ));
            }
            if runtime_manifest.command.is_some() || !runtime_manifest.args.is_empty() {
                return Err(invalid(
                    "mcp 插件不能同时配置 runtime.command/args",
                    "mcp 配置放入 mcp 对象",
                ));
            }
            let timeout_ms = mcp.timeout_ms.unwrap_or(8000);
            if !(1000..=30000).contains(&timeout_ms) {
                return Err(invalid("mcp.timeout_ms 必须在 1000..=30000", "调整超时"));
            }
            match mcp.transport.as_str() {
                "stdio" => {
                    let command = mcp.command.unwrap_or_default();
                    if command.trim().is_empty()
                        || command.len() > 300
                        || mcp.args.len() > 32
                        || mcp.args.iter().any(|arg| arg.len() > 500)
                    {
                        return Err(invalid(
                            "mcp stdio 需要有效 command，args 最多 32 项且每项 <= 500 字符",
                            "修正 mcp.command 与 mcp.args",
                        ));
                    }
                    if mcp.url.is_some() {
                        return Err(invalid("mcp stdio 不能配置 url", "移除 url"));
                    }
                    if let Some(cwd) = mcp.cwd.as_deref() {
                        let root = dir
                            .as_ref()
                            .ok_or_else(|| invalid("插件缺少目录", "重新安装插件"))?;
                        let path = plugin_checked_path(root, cwd)?;
                        if !path.is_dir() {
                            return Err(invalid("mcp.cwd 必须是插件目录内的目录", "修正 cwd"));
                        }
                    }
                    Some(McpConfig {
                        transport: "stdio".into(),
                        command: Some(command),
                        args: mcp.args,
                        cwd: mcp.cwd,
                        url: None,
                        timeout_ms,
                    })
                }
                "http" => {
                    let url = mcp.url.unwrap_or_default();
                    if let Err(message) = mcp_client::validate_loopback_url(&url) {
                        return Err(invalid(message, "mcp.url 只允许 loopback http 地址"));
                    }
                    if mcp.command.is_some() || !mcp.args.is_empty() || mcp.cwd.is_some() {
                        return Err(invalid("mcp http 不能配置 command/args/cwd", "只填写 url"));
                    }
                    Some(McpConfig {
                        transport: "http".into(),
                        command: None,
                        args: Vec::new(),
                        cwd: None,
                        url: Some(url),
                        timeout_ms,
                    })
                }
                other => {
                    return Err(invalid(
                        format!("未知 mcp.transport {other}"),
                        "transport 使用 stdio 或 http",
                    ));
                }
            }
        }
        None => None,
    };

    let runtime = match runtime_manifest.kind.as_str() {
        "declarative" => {
            if runtime_manifest.command.is_some()
                || !runtime_manifest.args.is_empty()
                || mcp_config.is_some()
            {
                return Err(invalid(
                    "声明式插件不能配置 command 或 args",
                    "声明式插件只读取插件目录中的 JSON 数据",
                ));
            }
            Runtime::Declarative
        }
        "process" => {
            let command = runtime_manifest.command.unwrap_or_default();
            if command.trim().is_empty()
                || command.len() > 300
                || runtime_manifest.args.len() > 32
                || runtime_manifest.args.iter().any(|arg| arg.len() > 500)
                || mcp_config.is_some()
            {
                return Err(invalid(
                    "进程插件缺少有效 command 或参数过长",
                    "runtime.kind=process 需要 command 与可选 args",
                ));
            }
            Runtime::Process {
                command,
                args: runtime_manifest.args,
            }
        }
        "mcp" => {
            if mcp_config.is_none() {
                return Err(invalid(
                    "runtime.kind=mcp 必须提供 mcp 对象",
                    "在 plugin.json 中添加 mcp 配置",
                ));
            }
            Runtime::Declarative
        }
        "slot" => {
            if !is_v2
                || runtime_manifest.command.is_some()
                || !runtime_manifest.args.is_empty()
                || mcp_config.is_some()
            {
                return Err(invalid(
                    "slot 插件无需后台进程，不能配置 command/args/mcp",
                    "仅声明 contributes.views、skills 与可选静态数据",
                ));
            }
            Runtime::Declarative
        }
        other => {
            return Err(invalid(
                format!("未知插件运行方式 {other}"),
                "runtime.kind 使用 declarative、process、mcp 或 slot",
            ));
        }
    };
    if dir.is_none() && !matches!(runtime, Runtime::Builtin) {
        return Err(invalid("插件缺少目录", "重新安装插件"));
    }
    Ok(PluginEntry {
        id,
        name: name.trim().to_owned(),
        version: version.trim().to_owned(),
        description: description.trim().to_owned(),
        source: source.to_owned(),
        scope,
        protocol,
        pack: pack.unwrap_or_else(|| "community".into()),
        runtime_kind: runtime_manifest.kind.clone(),
        enabled,
        capabilities,
        capability_names,
        tools,
        skills,
        contributes: json!({"views": contributes_views, "commands": contributes_commands}),
        mcp: mcp_config,
        runtime,
        dir,
        error: None,
    })
}

fn builtin(id: &str) -> PluginEntry {
    let (name, description, capabilities) = match id {
        "local-todos" => (
            "本地待办",
            "人的待办：快速记录、截止时间、优先级与完成状态。",
            vec!["todos", "metrics"],
        ),
        "local-inbox" => (
            "本地消息",
            "工作台本地消息与通知；第三方消息插件可替换或并行提供。",
            vec!["notifications", "metrics"],
        ),
        "pm-tasks" => (
            "PM Agent 任务",
            "PM Studio 原有任务：由 Agent 宿主执行、验收并保留阶段记录。",
            vec!["tasks", "notifications", "metrics"],
        ),
        "pm-documents" => (
            "PM 文档",
            "项目内 PRD 与知识文档，向工作台贡献文档指标与待复核通知。",
            vec!["notifications", "metrics"],
        ),
        "pm-prototypes" => (
            "PM 原型",
            "项目内原型与画布，向工作台贡献原型指标与待复核通知。",
            vec!["notifications", "metrics"],
        ),
        "pm-discovery" => (
            "PM 调研",
            "三级置信度调研：已确认事实、外部实证与模型先验推断的一键拍板。",
            vec!["notifications", "metrics"],
        ),
        "pm-verify" => (
            "PM 验收",
            "规则覆盖矩阵与复盘飞轮：串联 PRD 规则、原型自测与 M4 交付证据。",
            vec!["notifications", "metrics"],
        ),
        _ => ("未知插件", "", vec![]),
    };
    let views = match id {
        "pm-tasks" => json!([{
            "id": "tasks", "title": "任务", "slot": "project-tab",
            "entry": "builtin:pm-tasks", "order": 10, "standalone": false
        }]),
        "pm-documents" => json!([{
            "id": "docs", "title": "文档", "slot": "project-tab",
            "entry": "builtin:pm-documents", "order": 20, "standalone": false
        }]),
        "pm-prototypes" => json!([{
            "id": "designs", "title": "原型", "slot": "project-tab",
            "entry": "builtin:pm-prototypes", "order": 30, "standalone": true
        }]),
        "pm-discovery" => json!([{
            "id": "discovery", "title": "调研", "slot": "project-tab",
            "entry": "builtin:pm-discovery", "order": 15, "standalone": false
        }]),
        "pm-verify" => json!([{
            "id": "verify", "title": "验收", "slot": "project-tab",
            "entry": "builtin:pm-verify", "order": 40, "standalone": false
        }]),
        _ => json!([]),
    };
    let mut caps = Map::new();
    for capability in &capabilities {
        caps.insert((*capability).to_owned(), Value::Bool(true));
    }
    PluginEntry {
        id: id.to_owned(),
        name: name.to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        description: description.to_owned(),
        source: "builtin".to_owned(),
        scope: if id.starts_with("local-") {
            "personal"
        } else {
            "project"
        }
        .to_owned(),
        protocol: LATEST_PROTOCOL_VERSION,
        pack: "pm".to_owned(),
        runtime_kind: "builtin".to_owned(),
        enabled: true,
        capabilities: caps,
        capability_names: capabilities.into_iter().map(str::to_owned).collect(),
        tools: Vec::new(),
        skills: Vec::new(),
        contributes: json!({"views": views, "commands": []}),
        mcp: None,
        runtime: Runtime::Builtin,
        dir: None,
        error: None,
    }
}

fn builtin_plugins() -> Vec<PluginEntry> {
    [
        "local-todos",
        "local-inbox",
        "pm-tasks",
        "pm-documents",
        "pm-prototypes",
        "pm-discovery",
        "pm-verify",
    ]
    .into_iter()
    .map(builtin)
    .collect()
}

fn preferences_path(workbench: &Path) -> PathBuf {
    workbench.join("preferences.json")
}

fn load_disabled(workbench: &Path) -> StudioResult<BTreeSet<String>> {
    let value = load_json_or_default(
        &preferences_path(workbench),
        json!({"schema_version": 1, "disabled": []}),
    )?;
    let mut disabled = BTreeSet::new();
    if let Some(items) = value.get("disabled").and_then(Value::as_array) {
        for item in items {
            if let Some(id) = item.as_str() {
                disabled.insert(id.to_owned());
            }
        }
    }
    Ok(disabled)
}

fn save_disabled(workbench: &Path, disabled: &BTreeSet<String>) -> StudioResult<()> {
    write_json(
        &preferences_path(workbench),
        &json!({"schema_version": 1, "disabled": disabled.iter().collect::<Vec<_>>()}),
    )
}

fn load_plugins(workbench: &Path) -> StudioResult<Vec<PluginEntry>> {
    let disabled = load_disabled(workbench)?;
    let mut plugins = builtin_plugins();
    for plugin in &mut plugins {
        plugin.enabled = !disabled.contains(&plugin.id);
    }
    let dir = plugins_dir(workbench);
    if dir.is_dir() {
        let mut entries = fs::read_dir(&dir)?
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_dir())
            .collect::<Vec<_>>();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let manifest_path = path.join("plugin.json");
            if !manifest_path.is_file() {
                continue;
            }
            match fs::read(&manifest_path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Manifest>(&bytes).ok())
                .map(|manifest| {
                    let enabled = !disabled.contains(&manifest.id);
                    manifest_to_entry(manifest, "declarative", Some(path.clone()), enabled)
                }) {
                Some(Ok(mut plugin)) => {
                    plugin.source = plugin.runtime_kind.clone();
                    plugins.push(plugin);
                }
                Some(Err(error)) => plugins.push(PluginEntry {
                    id: name.clone(),
                    name: name.clone(),
                    version: "0".into(),
                    description: String::new(),
                    source: "invalid".into(),
                    scope: "personal".into(),
                    protocol: PROTOCOL_VERSION,
                    pack: "invalid".into(),
                    runtime_kind: "invalid".into(),
                    enabled: false,
                    capabilities: Map::new(),
                    capability_names: Vec::new(),
                    tools: Vec::new(),
                    skills: Vec::new(),
                    contributes: json!({"views": [], "commands": []}),
                    mcp: None,
                    runtime: Runtime::Declarative,
                    dir: Some(path),
                    error: Some(error.message),
                }),
                None => plugins.push(PluginEntry {
                    id: name.clone(),
                    name: name.clone(),
                    version: "0".into(),
                    description: String::new(),
                    source: "invalid".into(),
                    scope: "personal".into(),
                    protocol: PROTOCOL_VERSION,
                    pack: "invalid".into(),
                    runtime_kind: "invalid".into(),
                    enabled: false,
                    capabilities: Map::new(),
                    capability_names: Vec::new(),
                    tools: Vec::new(),
                    skills: Vec::new(),
                    contributes: json!({"views": [], "commands": []}),
                    mcp: None,
                    runtime: Runtime::Declarative,
                    dir: Some(path),
                    error: Some("plugin.json 无法解析".into()),
                }),
            }
        }
    }
    Ok(plugins)
}

fn process_call(plugin: &PluginEntry, method: &str, params: Value) -> Result<Value, String> {
    let (command, args) = match &plugin.runtime {
        Runtime::Process { command, args } => (command, args),
        _ => return Err("插件不是进程插件".into()),
    };
    let dir = plugin
        .dir
        .as_ref()
        .ok_or_else(|| "插件缺少目录".to_owned())?;
    let request = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let line = serde_json::to_string(&request).map_err(|error| error.to_string())?;
    let mut child = Command::new(command)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("无法启动插件 {}：{error}", plugin.id))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.write_all(b"\n"))
            .map_err(|error| format!("写入插件失败：{error}"))?;
    }
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_thread = thread::spawn(move || {
        let mut output = Vec::new();
        if let Some(mut stream) = stdout {
            let _ = stream.read_to_end(&mut output);
        }
        output
    });
    let stderr_thread = thread::spawn(move || {
        let mut output = Vec::new();
        if let Some(mut stream) = stderr {
            let _ = stream.read_to_end(&mut output);
        }
        output
    });
    let started = SystemTime::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed().unwrap_or_default() > PROCESS_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("插件 {} 响应超过 3 秒", plugin.id));
                }
                thread::sleep(Duration::from_millis(5));
            }
            Err(error) => return Err(format!("等待插件失败：{error}")),
        }
    };
    let stdout = stdout_thread.join().unwrap_or_default();
    let stderr = stderr_thread.join().unwrap_or_default();
    if !status.success() {
        return Err(format!(
            "插件 {} 退出失败：{}",
            plugin.id,
            String::from_utf8_lossy(&stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&stdout);
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .ok_or_else(|| format!("插件 {} 没有返回 JSON-RPC 结果", plugin.id))?;
    let response: Value =
        serde_json::from_str(line).map_err(|error| format!("插件返回不是 JSON：{error}"))?;
    if let Some(error) = response.get("error") {
        return Err(format!("插件返回错误：{error}"));
    }
    Ok(response.get("result").cloned().unwrap_or(Value::Null))
}

fn declarative_value(plugin: &PluginEntry, capability: &str) -> Result<Value, String> {
    let dir = plugin
        .dir
        .as_ref()
        .ok_or_else(|| "插件缺少目录".to_owned())?;
    let file = plugin
        .capability_file(capability)
        .map_err(|error| error.message)?;
    let relative = safe_relative(&file).map_err(|error| error.message)?;
    let path = dir.join(relative);
    if !path.exists() {
        return Ok(json!({"items": []}));
    }
    read_json(&path, MAX_DATA_BYTES).map_err(|error| error.message)
}

fn declarative_todos_path(plugin: &PluginEntry) -> Result<PathBuf, String> {
    let dir = plugin
        .dir
        .as_ref()
        .ok_or_else(|| "插件缺少目录".to_owned())?;
    let file = plugin
        .capability_file("todos")
        .map_err(|error| error.message)?;
    Ok(dir.join(safe_relative(&file).map_err(|error| error.message)?))
}

fn process_snapshot(plugin: &PluginEntry) -> Result<Value, String> {
    process_call(plugin, "snapshot", json!({}))
}

fn plugin_snapshot(plugin: &PluginEntry) -> Result<Value, String> {
    match &plugin.runtime {
        Runtime::Declarative => {
            let mut snapshot = Map::new();
            if plugin.supports("todos") {
                let value = declarative_value(plugin, "todos")?;
                snapshot.insert("todos".into(), Value::Array(extract_items(&value)));
            }
            if plugin.supports("notifications") {
                let value = declarative_value(plugin, "notifications")?;
                snapshot.insert("notifications".into(), Value::Array(extract_items(&value)));
            }
            if plugin.supports("tasks") {
                let value = declarative_value(plugin, "tasks")?;
                snapshot.insert("tasks".into(), Value::Array(extract_items(&value)));
            }
            if plugin.supports("metrics") {
                let value = declarative_value(plugin, "metrics")?;
                snapshot.insert("metrics".into(), Value::Array(extract_items(&value)));
            }
            if plugin.supports("cards") {
                let value = declarative_value(plugin, "cards")?;
                snapshot.insert("cards".into(), value);
            }
            Ok(Value::Object(snapshot))
        }
        Runtime::Process { .. } => {
            let value = process_snapshot(plugin)?;
            if !value.is_object() {
                return Err("插件 snapshot 必须返回对象".into());
            }
            Ok(value)
        }
        Runtime::Builtin => Ok(json!({})),
    }
}

fn apply_notification_state(mut item: Value, state: &Value) -> Option<Value> {
    let key = item.get("key")?.as_str()?.to_owned();
    let saved = state.get(&key);
    let read = saved
        .and_then(|value| value.get("read"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let archived = saved
        .and_then(|value| value.get("archived"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if archived {
        return None;
    }
    if let Some(object) = item.as_object_mut() {
        object.insert("read".into(), Value::Bool(read));
        object.insert("archived".into(), Value::Bool(false));
    }
    Some(item)
}

fn notification_state_path(workbench: &Path) -> PathBuf {
    workbench.join("notification-state.json")
}

fn load_notification_state(workbench: &Path) -> StudioResult<Value> {
    let value = load_json_or_default(
        &notification_state_path(workbench),
        json!({"schema_version": 1, "items": {}}),
    )?;
    Ok(value.get("items").cloned().unwrap_or_else(|| json!({})))
}

fn save_notification_state(workbench: &Path, items: &Value) -> StudioResult<()> {
    write_json(
        &notification_state_path(workbench),
        &json!({"schema_version": 1, "items": items}),
    )
}

fn local_todos_path(workbench: &Path) -> PathBuf {
    workbench.join("local-todos.json")
}

fn local_inbox_path(workbench: &Path) -> PathBuf {
    workbench.join("local-inbox.json")
}

fn project_key(root: &Path) -> String {
    digest(root.to_string_lossy().as_bytes())[..24].to_owned()
}

fn discover_projects(root: &Path, explicit: &[String], home: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut seen = BTreeSet::new();
    let mut add = |path: PathBuf| {
        if paths.len() >= 30 {
            return;
        }
        if let Ok(canonical) = path.canonicalize()
            && canonical.join(".pm-studio/project.json").is_file()
            && seen.insert(canonical.clone())
        {
            paths.push(canonical);
        }
    };
    if !explicit.is_empty() {
        for path in explicit {
            if path.len() > 4096 || path.contains('\0') {
                continue;
            }
            let candidate = PathBuf::from(path);
            let candidate = if candidate.is_absolute() {
                candidate
            } else {
                root.join(candidate)
            };
            add(candidate);
        }
    } else {
        add(root.to_path_buf());
        let recent = home.join("recent.json");
        if recent.is_file()
            && let Ok(value) = read_json(&recent, 128 * 1024)
            && let Some(items) = value.get("paths").and_then(Value::as_array)
        {
            for item in items {
                if let Some(path) = item.as_str() {
                    add(PathBuf::from(path));
                }
            }
        }
    }
    paths
}

struct ProjectView {
    root: PathBuf,
    key: String,
    data: Value,
}

fn read_projects(roots: &[PathBuf], warnings: &mut Vec<String>) -> Vec<ProjectView> {
    let mut projects = Vec::new();
    for root in roots {
        match studio::project(root) {
            Ok(data) => projects.push(ProjectView {
                key: project_key(root),
                root: root.clone(),
                data,
            }),
            Err(error) => warnings.push(format!(
                "项目 {} 暂时无法读取（{}）",
                root.display(),
                error.code
            )),
        }
    }
    projects
}

fn task_title(goal: &str) -> String {
    let goal = goal.trim();
    let lead = goal.split(['：', '。', '；', '\n']).next().unwrap_or(goal);
    let chosen = if lead.chars().count() >= 6 && lead.len() < goal.len() {
        lead
    } else {
        goal
    };
    if chosen.chars().count() > 80 {
        format!("{}…", chosen.chars().take(80).collect::<String>())
    } else {
        chosen.to_owned()
    }
}

fn request_task(
    item: &Value,
    project_key: Option<&str>,
    project_name: &str,
    project_root: Option<&str>,
    scope: &str,
) -> Option<Value> {
    let status = item["status"].as_str().unwrap_or("");
    if !matches!(status, "pending" | "claimed") || item["kind"].as_str() == Some("canvas") {
        return None;
    }
    let id = item["id"].as_str()?;
    let prompt = item["prompt"].as_str().unwrap_or("工作台派单");
    let title_value: String = prompt.chars().take(80).collect();
    let created = item["created_at"].as_u64().unwrap_or(0);
    let target = &item["target"];
    let next_action = [
        target["file"].as_str(),
        target["anchor"].as_str(),
        target["board_id"].as_str(),
        target["directory"].as_str(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    let key = match project_key {
        Some(key) => format!("pm-tasks:request:{key}:{id}"),
        None => format!("pm-tasks:personal:{id}"),
    };
    let route = project_key.map(|key| json!({"project": key, "page": "workbench", "id": id}));
    Some(json!({
        "id": id,
        "key": key,
        "plugin": "pm-tasks",
        "title": format!("派单：{}", title_value),
        "goal": prompt,
        "status": status,
        "stage": "workbench",
        "project": project_key,
        "project_name": project_name,
        "project_root": project_root,
        "next_action": next_action,
        "updated": created,
        "needs_action": status == "pending",
        "agent": true,
        "workbench_request": {
            "id": id,
            "kind": item["kind"],
            "status": status,
            "lease_expires_at": item["lease_expires_at"],
            "scope": scope,
            "project_root": project_root,
            "target": item["target"],
            "created_at": created,
        },
        "route": route,
    }))
}

fn project_contributions(
    project: &ProjectView,
    enabled: &BTreeSet<String>,
    notifications: &mut Vec<Value>,
    tasks: &mut Vec<Value>,
) -> Value {
    let data = &project.data;
    let name = data
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("未命名项目");
    let project_id = data.get("id").and_then(Value::as_str).unwrap_or("");
    let mode = data.get("mode").and_then(Value::as_str).unwrap_or("");
    let revision = data.get("revision").and_then(Value::as_str).unwrap_or("");
    let task_items = data
        .get("tasks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let docs = data
        .get("docs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let artifacts = data
        .get("artifacts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let directories = data
        .get("directories")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut updated = 0u64;
    let mut active_tasks = 0usize;
    let mut needs_action = 0usize;
    let mut waiting_input = 0usize;
    let mut blocked = 0usize;
    let mut failed = 0usize;
    let mut completed = 0usize;
    let mut pending_doc_artifacts = 0usize;
    let mut pending_prototype_artifacts = 0usize;

    for task in &task_items {
        let id = task.get("id").and_then(Value::as_str).unwrap_or("");
        let contract = task.get("contract").cloned().unwrap_or_else(|| json!({}));
        let goal = contract
            .get("goal")
            .and_then(Value::as_str)
            .unwrap_or("未命名任务");
        let status = task
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("running");
        let stage = task.get("stage").and_then(Value::as_str).unwrap_or("");
        let task_updated = task.get("updated").and_then(Value::as_u64).unwrap_or(0);
        updated = updated.max(task_updated);
        let stale = task
            .get("stale")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let issues = task
            .get("issues")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let history = task
            .get("history")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let next_action = history
            .last()
            .and_then(|item| item.get("summary"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let review = status == "completed" && (stale > 0 || issues > 0);
        let action = matches!(status, "waiting_input" | "waiting_capability" | "failed") || review;
        if status == "running" || action {
            active_tasks += 1;
        }
        if action {
            needs_action += 1;
        }
        match status {
            "waiting_input" => waiting_input += 1,
            "waiting_capability" | "blocked" => blocked += 1,
            "failed" => failed += 1,
            "completed" => completed += 1,
            _ => {}
        }
        let route = json!({
            "project": project.key,
            "page": "task",
            "id": id,
        });
        if enabled.contains("pm-tasks") {
            let title = task_title(goal);
            tasks.push(json!({
                "id": id,
                "key": format!("pm-tasks:{project_key}:{id}", project_key = project.key),
                "plugin": "pm-tasks",
                "title": title,
                "goal": goal,
                "status": status,
                "stage": stage,
                "project": project.key,
                "project_name": name,
                "project_root": project.root.display().to_string(),
                "next_action": next_action,
                "updated": task_updated,
                "needs_action": action,
                "agent": true,
                "route": route,
            }));
            if action {
                let (kind_title, severity, tag) = if review {
                    ("任务待复核", "warning", "review")
                } else {
                    match status {
                        "waiting_input" => ("任务等待输入", "warning", "waiting_input"),
                        "waiting_capability" => ("任务缺少能力", "warning", "waiting_capability"),
                        "failed" => ("任务失败", "error", "failed"),
                        _ => ("任务需要处理", "warning", "action"),
                    }
                };
                let id_key = format!("task-{}-{id}-{tag}", project.key);
                notifications.push(json!({
                    "id": id_key,
                    "key": format!("pm-tasks:{id_key}"),
                    "plugin": "pm-tasks",
                    "title": format!("{kind_title}：{}", task_title(goal)),
                    "summary": if next_action.is_empty() { goal } else { next_action.as_str() },
                    "kind": "task",
                    "severity": severity,
                    "source": name,
                    "link": null,
                    "route": route,
                    "time": task_updated,
                    "read": false,
                    "archived": false,
                }));
            }
        }
    }

    // pm-tasks 内置插件贡献：pending / claimed 的画布指令作为 Agent 任务（停用 pm-tasks 即隐藏）。
    if enabled.contains("pm-tasks") {
        for directory in &directories {
            let Some(directory) = directory.as_str() else {
                continue;
            };
            let path = project.root.join(format!(
                ".pm-studio/canvas/{}/requests.json",
                &crate::contracts::digest(directory.as_bytes())[..20]
            ));
            let Ok(bytes) = fs::read(&path) else { continue };
            let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            for request in value["requests"].as_array().into_iter().flatten() {
                let status = request["status"].as_str().unwrap_or("");
                if !matches!(status, "pending" | "claimed") {
                    continue;
                }
                let id = request["id"].as_str().unwrap_or("");
                let prompt = request["prompt"].as_str().unwrap_or("画布指令");
                let title: String = prompt.chars().take(80).collect();
                let created = request["created_at"].as_u64().unwrap_or(0);
                updated = updated.max(created);
                tasks.push(json!({
                    "id": id,
                    "key": format!("pm-tasks:canvas:{}:{}", project.key, id),
                    "plugin": "pm-tasks",
                    "title": format!("画布指令：{}", title),
                    "goal": prompt,
                    "status": status,
                    "stage": "canvas",
                    "project": project.key,
                    "project_name": name,
                    "project_root": project.root.display().to_string(),
                    "next_action": request["file"].as_str().unwrap_or(""),
                    "updated": created,
                    "needs_action": status == "pending",
                    "agent": true,
                    "canvas_request": {
                        "id": id,
                        "file": request["file"],
                        "board_id": request["board_id"],
                        "targets": request["targets"],
                        "snippet": request["snippet"],
                        "lease_expires_at": request["lease_expires_at"],
                    },
                    "route": {"project": project.key, "page": "prototype", "id": id},
                }));
            }
        }
        for request in crate::workbench::requests::read_project_requests(&project.root) {
            if let Some(task) = request_task(
                &request,
                Some(project.key.as_str()),
                name,
                Some(project.root.display().to_string().as_str()),
                "project",
            ) {
                updated = updated.max(task["updated"].as_u64().unwrap_or(0));
                tasks.push(task);
            }
        }
    }

    for doc in &docs {
        updated = updated.max(doc.get("updated").and_then(Value::as_u64).unwrap_or(0));
    }

    for artifact in &artifacts {
        let id = artifact.get("id").and_then(Value::as_str).unwrap_or("");
        let path = artifact.get("path").and_then(Value::as_str).unwrap_or("");
        let kind = artifact.get("kind").and_then(Value::as_str).unwrap_or("");
        let progress = artifact
            .get("progress")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let state = progress
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("pending");
        if matches!(state, "pending" | "unreadable") {
            let (plugin, label) = match kind {
                "document" => {
                    pending_doc_artifacts += 1;
                    ("pm-documents", "文档待复核")
                }
                "prototype" => {
                    pending_prototype_artifacts += 1;
                    ("pm-prototypes", "原型待复核")
                }
                _ => ("pm-tasks", "产物待复核"),
            };
            if enabled.contains(plugin) {
                let checks = progress
                    .get("missing_or_failed_checks")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join("、")
                    })
                    .unwrap_or_default();
                let summary = if checks.is_empty() {
                    path.to_owned()
                } else {
                    format!("{path} · {checks}")
                };
                let id_key = format!("artifact-{}-{id}-{state}", project.key);
                notifications.push(json!({
                    "id": id_key,
                    "key": format!("{plugin}:{id_key}"),
                    "plugin": plugin,
                    "title": format!("{label}：{}", if path.is_empty() { id } else { path }),
                    "summary": summary,
                    "kind": "review",
                    "severity": if state == "unreadable" { "error" } else { "warning" },
                    "source": name,
                    "link": null,
                    "route": {
                        "project": project.key,
                        "page": "review",
                        "id": id,
                    },
                    "time": updated,
                    "read": false,
                    "archived": false,
                }));
            }
        }
    }

    let pending_review = artifacts
        .iter()
        .filter(|artifact| {
            matches!(
                artifact
                    .get("progress")
                    .and_then(|value| value.get("state"))
                    .and_then(Value::as_str),
                Some("pending" | "unreadable")
            )
        })
        .count();
    let prototypes = directories.len().max(
        artifacts
            .iter()
            .filter(|artifact| artifact.get("kind").and_then(Value::as_str) == Some("prototype"))
            .count(),
    );
    json!({
        "key": project.key,
        "root": project.root.display().to_string(),
        "name": name,
        "id": project_id,
        "mode": mode,
        "revision": revision,
        "tasks": task_items.len(),
        "active_tasks": active_tasks,
        "needs_action": needs_action,
        "waiting_input": waiting_input,
        "blocked": blocked,
        "failed": failed,
        "completed": completed,
        "docs": docs.len(),
        "artifacts": artifacts.len(),
        "prototypes": prototypes,
        "pending_docs": pending_doc_artifacts,
        "pending_prototypes": pending_prototype_artifacts,
        "pending_review": pending_review,
        "updated": updated,
    })
}

fn sum_field(items: &[Value], field: &str) -> u64 {
    items
        .iter()
        .filter_map(|item| item.get(field).and_then(Value::as_u64))
        .sum()
}

fn sort_todos(items: &mut [Value]) {
    items.sort_by(|a, b| {
        let open_a = a.get("status").and_then(Value::as_str) != Some("done");
        let open_b = b.get("status").and_then(Value::as_str) != Some("done");
        open_b.cmp(&open_a).then_with(|| {
            b.get("updated_at")
                .and_then(Value::as_u64)
                .cmp(&a.get("updated_at").and_then(Value::as_u64))
        })
    });
}

fn sort_notifications(items: &mut [Value]) {
    items.sort_by(|a, b| {
        let unread_a = !a.get("read").and_then(Value::as_bool).unwrap_or(false);
        let unread_b = !b.get("read").and_then(Value::as_bool).unwrap_or(false);
        unread_b.cmp(&unread_a).then_with(|| {
            b.get("time")
                .and_then(Value::as_u64)
                .cmp(&a.get("time").and_then(Value::as_u64))
        })
    });
}

fn sort_tasks(items: &mut [Value]) {
    items.sort_by(|a, b| {
        let action_a = a
            .get("needs_action")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let action_b = b
            .get("needs_action")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        action_b.cmp(&action_a).then_with(|| {
            b.get("updated")
                .and_then(Value::as_u64)
                .cmp(&a.get("updated").and_then(Value::as_u64))
        })
    });
}

fn dedupe_by_key(items: Vec<Value>) -> Vec<Value> {
    let mut seen = BTreeSet::new();
    items
        .into_iter()
        .filter(|item| {
            item.get("key")
                .and_then(Value::as_str)
                .map(|key| seen.insert(key.to_owned()))
                .unwrap_or(true)
        })
        .collect()
}

fn collect_plugin_snapshot(
    plugin: &PluginEntry,
    notifications: &mut Vec<Value>,
    todos: &mut Vec<Value>,
    tasks: &mut Vec<Value>,
    metrics: &mut Vec<Value>,
    custom_cards: &mut Vec<Value>,
    warnings: &mut Vec<String>,
) {
    match plugin_snapshot(plugin) {
        Ok(snapshot) => {
            let add = |key: &str,
                       target: &mut Vec<Value>,
                       normalizer: fn(&Value, &str, usize) -> Option<Value>,
                       warnings: &mut Vec<String>| {
                if !plugin.supports(key) {
                    return;
                }
                let items = snapshot
                    .get(key)
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for (index, item) in items.iter().enumerate() {
                    match normalizer(item, &plugin.id, index) {
                        Some(value) => target.push(value),
                        None => warnings.push(format!(
                            "插件 {} 的 {key} 第 {} 项无效，已跳过",
                            plugin.id,
                            index + 1
                        )),
                    }
                }
            };
            add("todos", todos, normalize_todo, warnings);
            add(
                "notifications",
                notifications,
                normalize_notification,
                warnings,
            );
            add("tasks", tasks, normalize_external_task, warnings);
            add("metrics", metrics, normalize_metric, warnings);
            if plugin.supports("cards")
                && let Some(cards) = snapshot.get("cards")
            {
                custom_cards.extend(normalize_custom_cards(cards, &plugin.id));
            }
        }
        Err(error) => warnings.push(format!("插件 {} 读取失败：{error}", plugin.id)),
    }
}

/// 首页聚合：只读各插件贡献，不修改项目内容。
pub fn home(root: &Path, input: &WorkbenchHomeInput) -> StudioResult<Value> {
    let home_dir = personal_home()?;
    let workbench = workbench_dir()?;
    let plugins = load_plugins(&workbench)?;
    let enabled = plugins
        .iter()
        .filter(|plugin| plugin.enabled)
        .map(|plugin| plugin.id.clone())
        .collect::<BTreeSet<_>>();
    let state = load_notification_state(&workbench)?;
    let mut warnings = Vec::new();
    let mut notifications = Vec::new();
    let mut todos = Vec::new();
    let mut tasks = Vec::new();
    let mut metrics = Vec::new();
    let mut custom_cards = Vec::new();
    let roots = discover_projects(root, &input.projects, &home_dir);
    let projects = read_projects(&roots, &mut warnings);
    let mut project_summaries = Vec::new();
    for project in &projects {
        project_summaries.push(project_contributions(
            project,
            &enabled,
            &mut notifications,
            &mut tasks,
        ));
    }
    if enabled.contains("pm-tasks") {
        for request in crate::workbench::requests::read_personal_requests() {
            if let Some(task) = request_task(&request, None, "个人派单", None, "personal") {
                tasks.push(task);
            }
        }
    }
    if enabled.contains("pm-tasks") {
        let active_projects = project_summaries
            .iter()
            .filter(|project| {
                project
                    .get("active_tasks")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    > 0
                    || project
                        .get("needs_action")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        > 0
            })
            .count();
        metrics.push(json!({
            "key": "pm-tasks:projects_active",
            "plugin": "pm-tasks",
            "label": "活跃项目",
            "value": active_projects,
            "unit": "个",
            "detail": format!("共 {} 个项目", project_summaries.len()),
            "tone": "",
            "link": null,
        }));
        let active = sum_field(&project_summaries, "active_tasks");
        let needs_action = sum_field(&project_summaries, "needs_action");
        metrics.push(json!({
            "key": "pm-tasks:agent_tasks_active",
            "plugin": "pm-tasks",
            "label": "活跃 Agent 任务",
            "value": active,
            "unit": "项",
            "detail": format!("待我处理 {needs_action} 项"),
            "tone": "",
            "link": null,
        }));
        metrics.push(json!({
            "key": "pm-tasks:agent_tasks_needs_action",
            "plugin": "pm-tasks",
            "label": "待我处理的 Agent 任务",
            "value": needs_action,
            "unit": "项",
            "detail": format!(
                "等待输入 {} · 受阻 {} · 失败 {}",
                sum_field(&project_summaries, "waiting_input"),
                sum_field(&project_summaries, "blocked"),
                sum_field(&project_summaries, "failed")
            ),
            "tone": if needs_action > 0 { "warning" } else { "" },
            "link": null,
        }));
    }
    if enabled.contains("pm-documents") {
        let pending = sum_field(&project_summaries, "pending_docs");
        metrics.push(json!({
            "key": "pm-documents:documents",
            "plugin": "pm-documents",
            "label": "项目文档",
            "value": sum_field(&project_summaries, "docs"),
            "unit": "份",
            "detail": format!("共 {} 个项目", project_summaries.len()),
            "tone": "",
            "link": null,
        }));
        if pending > 0 {
            metrics.push(json!({
                "key": "pm-documents:pending_review",
                "plugin": "pm-documents",
                "label": "待复核文档",
                "value": pending,
                "unit": "项",
                "detail": "按当前项目汇总",
                "tone": "warning",
                "link": null,
            }));
        }
    }
    if enabled.contains("pm-prototypes") {
        let pending = sum_field(&project_summaries, "pending_prototypes");
        metrics.push(json!({
            "key": "pm-prototypes:prototypes",
            "plugin": "pm-prototypes",
            "label": "项目原型",
            "value": sum_field(&project_summaries, "prototypes"),
            "unit": "套",
            "detail": format!("共 {} 个项目", project_summaries.len()),
            "tone": "",
            "link": null,
        }));
        if pending > 0 {
            metrics.push(json!({
                "key": "pm-prototypes:pending_review",
                "plugin": "pm-prototypes",
                "label": "待复核原型",
                "value": pending,
                "unit": "项",
                "detail": "按当前项目汇总",
                "tone": "warning",
                "link": null,
            }));
        }
    }
    if enabled.contains("local-todos") {
        let items = load_items_file(&local_todos_path(&workbench))?;
        for (index, item) in items.iter().enumerate() {
            if let Some(todo) = normalize_todo(item, "local-todos", index) {
                todos.push(todo);
            }
        }
        let open = todos
            .iter()
            .filter(|todo| todo.get("status").and_then(Value::as_str) != Some("done"))
            .count();
        let done = todos.len().saturating_sub(open);
        metrics.push(json!({
            "key": "local-todos:open",
            "plugin": "local-todos",
            "label": "未完成待办",
            "value": open,
            "unit": "项",
            "detail": "由你完成，不属于 Agent 任务",
            "tone": if open > 0 { "warning" } else { "" },
            "link": null,
        }));
        metrics.push(json!({
            "key": "local-todos:done",
            "plugin": "local-todos",
            "label": "已完成待办",
            "value": done,
            "unit": "项",
            "detail": "本地待办记录",
            "tone": "",
            "link": null,
        }));
    }
    if enabled.contains("local-inbox") {
        let items = load_items_file(&local_inbox_path(&workbench))?;
        for (index, item) in items.iter().enumerate() {
            if let Some(notification) = normalize_notification(item, "local-inbox", index) {
                notifications.push(notification);
            }
        }
    }
    for plugin in &plugins {
        if !plugin.enabled || matches!(plugin.runtime, Runtime::Builtin) {
            continue;
        }
        if plugin.supports("todos") && !enabled.contains(&plugin.id) {
            continue;
        }
        collect_plugin_snapshot(
            plugin,
            &mut notifications,
            &mut todos,
            &mut tasks,
            &mut metrics,
            &mut custom_cards,
            &mut warnings,
        );
    }
    notifications = notifications
        .into_iter()
        .filter_map(|item| apply_notification_state(item, &state))
        .collect();
    notifications = dedupe_by_key(notifications);
    sort_notifications(&mut notifications);
    notifications.truncate(MAX_HOME_ITEMS);
    todos = dedupe_by_key(todos);
    sort_todos(&mut todos);
    todos.truncate(MAX_HOME_ITEMS);
    tasks = dedupe_by_key(tasks);
    sort_tasks(&mut tasks);
    tasks.truncate(MAX_HOME_ITEMS);
    if enabled.contains("local-inbox") {
        let unread = notifications
            .iter()
            .filter(|item| {
                item.get("plugin").and_then(Value::as_str) == Some("local-inbox")
                    && !item.get("read").and_then(Value::as_bool).unwrap_or(false)
            })
            .count();
        metrics.push(json!({
            "key": "local-inbox:unread",
            "plugin": "local-inbox",
            "label": "未读本地消息",
            "value": unread,
            "unit": "条",
            "detail": "本地消息插件",
            "tone": if unread > 0 { "warning" } else { "" },
            "link": null,
        }));
    }
    project_summaries.sort_by(|a, b| {
        b.get("updated")
            .and_then(Value::as_u64)
            .cmp(&a.get("updated").and_then(Value::as_u64))
    });
    let unread = notifications
        .iter()
        .filter(|item| !item.get("read").and_then(Value::as_bool).unwrap_or(false))
        .count();
    let todos_open = todos
        .iter()
        .filter(|item| item.get("status").and_then(Value::as_str) != Some("done"))
        .count();
    let tasks_action = tasks
        .iter()
        .filter(|item| {
            item.get("needs_action")
                .and_then(Value::as_bool)
                .unwrap_or(false)
        })
        .count();
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": PROTOCOL_VERSION,
        "generated_at": now_ms(),
        "scope": "personal",
        "plugins": plugins.iter().map(PluginEntry::info).collect::<Vec<_>>(),
        "projects": project_summaries,
        "notifications": notifications,
        "todos": todos,
        "tasks": tasks,
        "metrics": metrics,
        "custom_cards": custom_cards,
        "counts": {
            "notifications_unread": unread,
            "todos_open": todos_open,
            "tasks_action": tasks_action,
            "projects": project_summaries.len(),
        },
        "warnings": warnings,
    }))
}

pub fn plugins() -> StudioResult<Value> {
    let workbench = workbench_dir()?;
    let plugins = load_plugins(&workbench)?;
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": PROTOCOL_VERSION,
        "plugins": plugins.iter().map(PluginEntry::info).collect::<Vec<_>>(),
    }))
}

fn copy_plugin_tree(source: &Path, dest: &Path) -> StudioResult<()> {
    let mut count = 0usize;
    let mut bytes = 0u64;
    fn walk(
        source: &Path,
        dest: &Path,
        relative: &Path,
        count: &mut usize,
        bytes: &mut u64,
    ) -> StudioResult<()> {
        let entries = fs::read_dir(source)?;
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == ".git" || name == "node_modules" || name == ".DS_Store" {
                continue;
            }
            let file_type = entry.file_type()?;
            if file_type.is_symlink() {
                return Err(StudioError::new(
                    "PATH_REJECTED",
                    entry.path().display().to_string(),
                    "插件目录不能包含符号链接",
                ));
            }
            let path = entry.path();
            let target = dest.join(relative).join(name.as_ref());
            if file_type.is_dir() {
                fs::create_dir_all(&target)?;
                walk(&path, dest, &relative.join(name.as_ref()), count, bytes)?;
            } else if file_type.is_file() {
                *count += 1;
                if *count > MAX_PLUGIN_FILES {
                    return Err(StudioError::new(
                        "SIZE_LIMIT",
                        "插件文件数量超过 100",
                        "减少插件目录中的文件",
                    ));
                }
                let size = entry.metadata()?.len();
                *bytes += size;
                if *bytes > MAX_PLUGIN_BYTES {
                    return Err(StudioError::new(
                        "SIZE_LIMIT",
                        "插件大小超过 2 MiB",
                        "减少插件目录中的文件",
                    ));
                }
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&path, &target)?;
            }
        }
        Ok(())
    }
    walk(source, dest, Path::new(""), &mut count, &mut bytes)
}

fn validate_manifest_dir(dir: &Path) -> StudioResult<PluginEntry> {
    let manifest_path = dir.join("plugin.json");
    if !manifest_path.is_file() {
        return Err(invalid(
            "插件目录缺少 plugin.json",
            "在插件根目录提供 plugin.json",
        ));
    }
    let manifest: Manifest =
        serde_json::from_slice(&read_bounded(&manifest_path, MAX_DATA_BYTES)?)?;
    manifest_to_entry(manifest, "declarative", Some(dir.to_path_buf()), true)
}

pub fn install_plugin(input: &WorkbenchPluginInstallInput) -> StudioResult<Value> {
    let source = PathBuf::from(input.source.trim());
    if !source.is_absolute() || input.source.contains('\0') {
        return Err(invalid(
            "插件来源必须是绝对目录路径",
            "把插件文件写入本地目录后传入绝对路径",
        ));
    }
    let source = source.canonicalize()?;
    if !source.is_dir() {
        return Err(invalid("插件来源不是目录", "传入包含 plugin.json 的目录"));
    }
    let candidate = validate_manifest_dir(&source)?;
    let workbench = workbench_dir()?;
    let plugins = plugins_dir(&workbench);
    fs::create_dir_all(&plugins)?;
    let dest = plugins.join(&candidate.id);
    if dest.exists() {
        return Err(StudioError::new(
            "PLUGIN_EXISTS",
            candidate.id,
            "先移除同名插件或修改插件 id 后重试",
        ));
    }
    let staging = plugins.join(format!(".staging-{}", next_id("plugin")));
    fs::create_dir_all(&staging)?;
    let result = (|| -> StudioResult<Value> {
        copy_plugin_tree(&source, &staging)?;
        let mut installed = validate_manifest_dir(&staging)?;
        installed.enabled = !load_disabled(&workbench)?.contains(&installed.id);
        installed.source = installed.runtime_kind.clone();
        if matches!(installed.runtime, Runtime::Declarative)
            && installed.mcp.is_none()
            && installed.runtime_kind != "slot"
        {
            plugin_snapshot(&installed).map_err(|error| {
                StudioError::new(
                    "PLUGIN_INVALID",
                    error,
                    "修正声明式插件的数据文件后重新安装",
                )
            })?;
        }
        fs::rename(&staging, &dest)?;
        installed.dir = Some(dest.clone());
        Ok(json!({
            "installed": true,
            "plugin": installed.info(),
            "source": source.display().to_string(),
        }))
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

pub fn set_plugin_enabled(input: &WorkbenchPluginToggleInput) -> StudioResult<Value> {
    let workbench = workbench_dir()?;
    let plugins = load_plugins(&workbench)?;
    if !plugins.iter().any(|plugin| plugin.id == input.id) {
        return Err(StudioError::new(
            "PLUGIN_NOT_FOUND",
            input.id.clone(),
            "先用 workbench_plugins 查看可用插件",
        ));
    }
    let mut disabled = load_disabled(&workbench)?;
    if input.enabled {
        disabled.remove(&input.id);
    } else {
        disabled.insert(input.id.clone());
    }
    save_disabled(&workbench, &disabled)?;
    if !input.enabled {
        mcp_client::evict_plugin(&input.id);
    }
    Ok(json!({"id": input.id, "enabled": input.enabled}))
}

pub fn remove_plugin(input: &WorkbenchPluginRemoveInput) -> StudioResult<Value> {
    validate_plugin_id(&input.id)?;
    if builtin_plugins().iter().any(|plugin| plugin.id == input.id) {
        return Err(StudioError::new(
            "BUILTIN_PLUGIN",
            input.id.clone(),
            "内置插件只能禁用，不能移除",
        ));
    }
    let workbench = workbench_dir()?;
    let dir = plugins_dir(&workbench).join(&input.id);
    if !dir.is_dir() {
        return Err(StudioError::new(
            "PLUGIN_NOT_FOUND",
            input.id.clone(),
            "先用 workbench_plugins 查看已安装插件",
        ));
    }
    fs::remove_dir_all(&dir)?;
    mcp_client::evict_plugin(&input.id);
    let mut disabled = load_disabled(&workbench)?;
    disabled.remove(&input.id);
    save_disabled(&workbench, &disabled)?;
    Ok(json!({"id": input.id, "removed": true}))
}

fn find_plugin(workbench: &Path, id: &str) -> StudioResult<PluginEntry> {
    load_plugins(workbench)?
        .into_iter()
        .find(|plugin| plugin.id == id)
        .ok_or_else(|| {
            StudioError::new(
                "PLUGIN_NOT_FOUND",
                id,
                "先用 workbench_plugins 查看可用插件",
            )
        })
}

fn primary_todo_plugin(
    plugins: &[PluginEntry],
    requested: Option<&str>,
) -> StudioResult<PluginEntry> {
    if let Some(id) = requested {
        let plugin = plugins
            .iter()
            .find(|plugin| plugin.id == id)
            .cloned()
            .ok_or_else(|| {
                StudioError::new(
                    "PLUGIN_NOT_FOUND",
                    id,
                    "先用 workbench_plugins 查看待办插件",
                )
            })?;
        if !plugin.enabled || !plugin.supports("todos") {
            return Err(invalid(
                format!("插件 {} 未启用或未提供待办能力", id),
                "选择已启用的 todos 插件",
            ));
        }
        return Ok(plugin);
    }
    plugins
        .iter()
        .find(|plugin| plugin.id == "local-todos" && plugin.enabled && plugin.supports("todos"))
        .or_else(|| {
            plugins
                .iter()
                .find(|plugin| plugin.enabled && plugin.supports("todos"))
        })
        .cloned()
        .ok_or_else(|| {
            StudioError::new(
                "NO_TODO_PLUGIN",
                "没有可用的待办插件",
                "启用 local-todos 或安装第三方待办插件",
            )
        })
}

fn apply_todo_changes(
    item: &mut Value,
    title: Option<&str>,
    notes: Option<&str>,
    status: Option<&str>,
    due: Option<&str>,
    priority: Option<&str>,
) -> StudioResult<()> {
    let object = item
        .as_object_mut()
        .ok_or_else(|| invalid("待办记录格式无效", "重新读取待办后重试"))?;
    if let Some(title) = title {
        let title = title.trim();
        if title.is_empty() || title.len() > 500 {
            return Err(invalid("待办标题不能为空且不超过 500 字", "修改标题后重试"));
        }
        object.insert("title".into(), Value::String(title.to_owned()));
    }
    if let Some(notes) = notes {
        if notes.len() > 4000 {
            return Err(invalid("待办备注过长", "缩短备注到 4000 字内"));
        }
        object.insert("notes".into(), Value::String(notes.to_owned()));
    }
    if let Some(status) = status {
        let status = match status {
            "open" | "done" | "snoozed" => status,
            _ => return Err(invalid("待办状态无效", "status 使用 open、done 或 snoozed")),
        };
        object.insert("status".into(), Value::String(status.to_owned()));
        if status == "done" {
            object.insert("completed_at".into(), json!(now_ms()));
        } else {
            object.insert("completed_at".into(), Value::Null);
        }
    }
    if let Some(due) = due {
        if due.len() > 80 {
            return Err(invalid("截止时间过长", "使用 ISO 日期或简短文本"));
        }
        object.insert(
            "due".into(),
            if due.trim().is_empty() {
                Value::Null
            } else {
                Value::String(due.trim().to_owned())
            },
        );
    }
    if let Some(priority) = priority {
        let priority = match priority {
            "low" | "normal" | "high" => priority,
            _ => return Err(invalid("优先级无效", "priority 使用 low、normal 或 high")),
        };
        object.insert("priority".into(), Value::String(priority.to_owned()));
    }
    object.insert("updated_at".into(), json!(now_ms()));
    Ok(())
}

pub fn todo_create(input: &WorkbenchTodoCreateInput) -> StudioResult<Value> {
    let workbench = workbench_dir()?;
    let plugins = load_plugins(&workbench)?;
    let plugin = primary_todo_plugin(&plugins, input.plugin.as_deref())?;
    let title = input.title.trim();
    if title.is_empty() || title.len() > 500 {
        return Err(invalid("待办标题不能为空且不超过 500 字", "填写待办标题"));
    }
    let id = next_id("todo");
    let now = now_ms();
    let mut item = json!({
        "id": id,
        "title": title,
        "notes": input.notes.clone().unwrap_or_default(),
        "status": "open",
        "due": input.due.clone().filter(|value| !value.trim().is_empty()),
        "priority": input.priority.clone().unwrap_or_else(|| "normal".into()),
        "source_ref": input.source_ref.clone(),
        "created_at": now,
        "updated_at": now,
        "completed_at": null,
    });
    if item["priority"] != "low" && item["priority"] != "normal" && item["priority"] != "high" {
        item["priority"] = json!("normal");
    }
    if item["due"].as_str().is_some_and(|value| value.len() > 80) {
        return Err(invalid("截止时间过长", "使用 ISO 日期或简短文本"));
    }
    match &plugin.runtime {
        Runtime::Builtin | Runtime::Declarative => {
            let path = if plugin.runtime_is_builtin() {
                local_todos_path(&workbench)
            } else {
                declarative_todos_path(&plugin).map_err(|message| {
                    StudioError::new("PLUGIN_INVALID", message, "核对插件清单与数据文件")
                })?
            };
            let mut items = load_items_file(&path)?;
            items.push(clean_item(item.clone()));
            save_items_file(&path, &items)?;
        }
        Runtime::Process { .. } => {
            let result = process_call(
                &plugin,
                "action",
                json!({
                    "capability": "todo",
                    "action": "create",
                    "input": clean_item(item.clone()),
                }),
            )
            .map_err(|message| {
                StudioError::new("PLUGIN_ACTION_FAILED", message, "检查插件实现与协议")
            })?;
            if result.is_object() {
                item = result;
            } else if !result.is_null() {
                return Err(StudioError::new(
                    "PLUGIN_ACTION_FAILED",
                    "待办插件 action 必须返回待办对象",
                    "按 workbench_protocol 修正插件",
                ));
            }
        }
    }
    normalize_todo(&item, &plugin.id, 0)
        .ok_or_else(|| invalid("插件返回的待办无效", "核对插件返回的 id 与 title"))
}

impl PluginEntry {
    fn runtime_is_builtin(&self) -> bool {
        matches!(self.runtime, Runtime::Builtin)
    }
}

pub fn todo_update(input: &WorkbenchTodoUpdateInput) -> StudioResult<Value> {
    let workbench = workbench_dir()?;
    let plugins = load_plugins(&workbench)?;
    let plugin = if let Some(id) = input.plugin.as_deref() {
        primary_todo_plugin(&plugins, Some(id))?
    } else {
        let mut matches = Vec::new();
        for candidate in plugins
            .iter()
            .filter(|plugin| plugin.enabled && plugin.supports("todos"))
        {
            let exists =
                match &candidate.runtime {
                    Runtime::Builtin => {
                        let path = if candidate.id == "local-todos" {
                            local_todos_path(&workbench)
                        } else {
                            continue;
                        };
                        load_items_file(&path)?
                            .iter()
                            .any(|item| item.get("id").and_then(Value::as_str) == Some(&input.id))
                    }
                    Runtime::Declarative => {
                        let path = declarative_todos_path(candidate).map_err(|message| {
                            StudioError::new("PLUGIN_INVALID", message, "核对插件清单与数据文件")
                        })?;
                        load_items_file(&path)?
                            .iter()
                            .any(|item| item.get("id").and_then(Value::as_str) == Some(&input.id))
                    }
                    Runtime::Process { .. } => match plugin_snapshot(candidate) {
                        Ok(snapshot) => snapshot
                            .get("todos")
                            .and_then(Value::as_array)
                            .is_some_and(|items| {
                                items.iter().any(|item| {
                                    item.get("id").and_then(Value::as_str) == Some(&input.id)
                                })
                            }),
                        Err(_) => false,
                    },
                };
            if exists {
                matches.push(candidate.clone());
            }
        }
        match matches.len() {
            0 => {
                return Err(StudioError::new(
                    "TODO_NOT_FOUND",
                    input.id.clone(),
                    "先用 workbench_home 查看待办与所属插件",
                ));
            }
            1 => matches.remove(0),
            _ => {
                return Err(invalid(
                    format!("待办 {} 存在于多个插件中，请指定 plugin", input.id),
                    "传入 plugin 字段选择待办插件",
                ));
            }
        }
    };
    match &plugin.runtime {
        Runtime::Builtin | Runtime::Declarative => {
            let path = if plugin.runtime_is_builtin() {
                local_todos_path(&workbench)
            } else {
                declarative_todos_path(&plugin).map_err(|message| {
                    StudioError::new("PLUGIN_INVALID", message, "核对插件清单与数据文件")
                })?
            };
            let mut items = load_items_file(&path)?;
            let item = items
                .iter_mut()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(&input.id))
                .ok_or_else(|| {
                    StudioError::new(
                        "TODO_NOT_FOUND",
                        input.id.clone(),
                        "先用 workbench_home 查看待办",
                    )
                })?;
            apply_todo_changes(
                item,
                input.title.as_deref(),
                input.notes.as_deref(),
                input.status.as_deref(),
                input.due.as_deref(),
                input.priority.as_deref(),
            )?;
            let saved = clean_item(item.clone());
            save_items_file(&path, &items)?;
            normalize_todo(&saved, &plugin.id, 0)
                .ok_or_else(|| invalid("更新后的待办无效", "核对待办标题"))
        }
        Runtime::Process { .. } => {
            let result = process_call(
                &plugin,
                "action",
                json!({
                    "capability": "todo",
                    "action": "update",
                    "input": {
                        "id": input.id,
                        "title": input.title,
                        "notes": input.notes,
                        "status": input.status,
                        "due": input.due,
                        "priority": input.priority,
                    },
                }),
            )
            .map_err(|message| {
                StudioError::new("PLUGIN_ACTION_FAILED", message, "检查插件实现与协议")
            })?;
            normalize_todo(&result, &plugin.id, 0).ok_or_else(|| {
                StudioError::new(
                    "PLUGIN_ACTION_FAILED",
                    "待办插件 action 必须返回更新后的待办对象",
                    "按 workbench_protocol 修正插件",
                )
            })
        }
    }
}

pub fn notification_action(input: &WorkbenchNotificationActionInput) -> StudioResult<Value> {
    let action = input.action.as_str();
    if !matches!(action, "read" | "unread" | "archive" | "unarchive") {
        return Err(invalid(
            "通知操作无效",
            "action 使用 read、unread、archive 或 unarchive",
        ));
    }
    let workbench = workbench_dir()?;
    let mut state = load_notification_state(&workbench)?;
    let entry = state
        .as_object_mut()
        .ok_or_else(|| invalid("通知状态文件无效", "检查 notification-state.json"))?
        .entry(input.id.clone())
        .or_insert_with(|| json!({"read": false, "archived": false}));
    if let Some(object) = entry.as_object_mut() {
        match action {
            "read" => {
                object.insert("read".into(), Value::Bool(true));
            }
            "unread" => {
                object.insert("read".into(), Value::Bool(false));
            }
            "archive" => {
                object.insert("archived".into(), Value::Bool(true));
            }
            "unarchive" => {
                object.insert("archived".into(), Value::Bool(false));
            }
            _ => {}
        }
    }
    save_notification_state(&workbench, &state)?;
    Ok(
        json!({"id": input.id, "action": action, "state": state.get(&input.id).cloned().unwrap_or(Value::Null)}),
    )
}

pub fn message_add(input: &WorkbenchMessageAddInput) -> StudioResult<Value> {
    let workbench = workbench_dir()?;
    let plugins = load_plugins(&workbench)?;
    if !plugins
        .iter()
        .any(|plugin| plugin.id == "local-inbox" && plugin.enabled)
    {
        return Err(StudioError::new(
            "PLUGIN_DISABLED",
            "local-inbox",
            "先启用本地消息插件",
        ));
    }
    let title = input.title.trim();
    if title.is_empty() || title.len() > 500 {
        return Err(invalid("消息标题不能为空且不超过 500 字", "填写消息标题"));
    }
    let item = json!({
        "id": next_id("msg"),
        "title": title,
        "summary": input.summary.trim(),
        "kind": input.kind.clone().unwrap_or_else(|| "message".into()),
        "severity": input.severity.clone().unwrap_or_else(|| "info".into()),
        "source": input.source.clone().unwrap_or_else(|| "本地消息".into()),
        "link": input.link.clone(),
        "time": now_ms(),
    });
    let path = local_inbox_path(&workbench);
    let mut items = load_items_file(&path)?;
    items.push(clean_item(item.clone()));
    save_items_file(&path, &items)?;
    normalize_notification(&item, "local-inbox", 0)
        .ok_or_else(|| invalid("消息格式无效", "检查消息标题"))
}

pub fn plugin_call(input: &WorkbenchPluginCallInput) -> StudioResult<Value> {
    let workbench = workbench_dir()?;
    let plugin = find_plugin(&workbench, &input.plugin)?;
    if !plugin.enabled {
        return Err(StudioError::new(
            "PLUGIN_DISABLED",
            input.plugin.clone(),
            "先启用插件",
        ));
    }
    let input_value = Value::Object(input.input.clone().unwrap_or_default());
    if plugin.mcp.is_some() {
        let target = mcp_target(&plugin)?;
        let listed = mcp_client::list_tools(&target, false).map_err(|message| {
            StudioError::new("PLUGIN_TOOL_FAILED", message, "检查 MCP 插件实现")
        })?;
        let exists = listed["tools"].as_array().is_some_and(|tools| {
            tools
                .iter()
                .any(|tool| tool.get("name").and_then(Value::as_str) == Some(input.tool.as_str()))
        });
        if !exists {
            return Err(StudioError::new(
                "PLUGIN_TOOL_NOT_FOUND",
                input.tool.clone(),
                "先用 workbench_plugin_tools 查看插件工具",
            ));
        }
        return mcp_client::call_tool(&target, &input.tool, input_value).map_err(|message| {
            StudioError::new("PLUGIN_TOOL_FAILED", message, "检查 MCP 插件实现与输入")
        });
    }
    if !plugin
        .tools
        .iter()
        .any(|tool| tool.get("name").and_then(Value::as_str) == Some(input.tool.as_str()))
    {
        return Err(StudioError::new(
            "PLUGIN_TOOL_NOT_FOUND",
            input.tool.clone(),
            "先用 workbench_plugins 查看插件声明的工具",
        ));
    }
    if !matches!(plugin.runtime, Runtime::Process { .. }) {
        return Err(invalid(
            "只有进程插件或 MCP 插件可以提供工具调用",
            "使用声明式数据文件或改为 process / mcp 运行时",
        ));
    }
    process_call(
        &plugin,
        "tool",
        json!({"name": input.tool, "input": input_value}),
    )
    .map_err(|message| StudioError::new("PLUGIN_TOOL_FAILED", message, "检查插件工具实现与输入"))
}

fn mcp_target(plugin: &PluginEntry) -> StudioResult<mcp_client::McpTarget> {
    let mcp = plugin.mcp.as_ref().ok_or_else(|| {
        StudioError::new("PLUGIN_INVALID", plugin.id.clone(), "插件没有 mcp 配置")
    })?;
    let dir = plugin
        .dir
        .clone()
        .ok_or_else(|| StudioError::new("PLUGIN_INVALID", plugin.id.clone(), "插件缺少目录"))?;
    Ok(mcp_client::McpTarget {
        plugin_id: plugin.id.clone(),
        dir,
        transport: mcp.transport.clone(),
        command: mcp.command.clone(),
        args: mcp.args.clone(),
        cwd: mcp.cwd.clone(),
        url: mcp.url.clone(),
        timeout_ms: mcp.timeout_ms,
    })
}

/// 懒启动并返回指定 v2 MCP / v1 进程插件的工具列表。
pub fn plugin_tools(input: &WorkbenchPluginToolsInput) -> StudioResult<Value> {
    let workbench = workbench_dir()?;
    let plugin = find_plugin(&workbench, &input.plugin)?;
    if !plugin.enabled {
        return Err(StudioError::new(
            "PLUGIN_DISABLED",
            input.plugin.clone(),
            "先启用插件",
        ));
    }
    if plugin.mcp.is_some() {
        let target = mcp_target(&plugin)?;
        let value =
            mcp_client::list_tools(&target, input.refresh.unwrap_or(false)).map_err(|message| {
                StudioError::new("PLUGIN_TOOL_FAILED", message, "检查 MCP 插件实现")
            })?;
        return Ok(json!({
            "plugin": plugin.id,
            "protocol": plugin.protocol,
            "source": "mcp",
            "cached": value["cached"],
            "tools": value["tools"],
        }));
    }
    Ok(json!({
        "plugin": plugin.id,
        "protocol": plugin.protocol,
        "source": plugin.runtime_kind,
        "cached": true,
        "tools": plugin.tools,
    }))
}

/// 渐进披露：按需读取指定插件的 SKILL.md 或同目录 references/ 参考文件。
pub fn plugin_skill_read(input: &WorkbenchPluginSkillReadInput) -> StudioResult<Value> {
    let workbench = workbench_dir()?;
    let plugin = find_plugin(&workbench, &input.plugin)?;
    if !plugin.enabled {
        return Err(StudioError::new(
            "PLUGIN_DISABLED",
            input.plugin.clone(),
            "先启用插件",
        ));
    }
    let skill = plugin
        .skills
        .iter()
        .find(|skill| skill.get("id").and_then(Value::as_str) == Some(input.skill.as_str()))
        .cloned()
        .ok_or_else(|| {
            StudioError::new(
                "SKILL_NOT_FOUND",
                input.skill.clone(),
                "先用 workbench_plugins 查看该插件声明的 skill 摘要",
            )
        })?;
    let dir = plugin
        .dir
        .clone()
        .ok_or_else(|| StudioError::new("PLUGIN_INVALID", plugin.id.clone(), "插件缺少目录"))?;
    let skill_path = skill.get("path").and_then(Value::as_str).unwrap_or("");
    let (relative, reference) = match input.reference.as_deref() {
        None => (skill_path.to_owned(), None),
        Some(reference) => {
            let parent = Path::new(skill_path).parent().unwrap_or(Path::new(""));
            let combined = if parent.as_os_str().is_empty() {
                format!("references/{reference}")
            } else {
                format!(
                    "{}/references/{reference}",
                    parent.to_string_lossy().replace('\\', "/")
                )
            };
            (combined, Some(reference.to_owned()))
        }
    };
    let file = plugin_checked_path(&dir, &relative)?;
    if !file.is_file() || fs::metadata(&file)?.len() > 256 * 1024 {
        return Err(StudioError::new(
            "SIZE_LIMIT",
            relative,
            "skill 参考文件必须是不超过 256 KiB 的普通文件",
        ));
    }
    let bytes = fs::read(&file)?;
    let content = String::from_utf8(bytes.clone()).map_err(|_| {
        StudioError::new(
            "INVALID_ENCODING",
            relative.clone(),
            "skill 文件必须是 UTF-8 文本",
        )
    })?;
    Ok(json!({
        "plugin": plugin.id,
        "skill": skill,
        "reference": reference,
        "path": relative,
        "content": content,
        "bytes": bytes.len(),
        "digest": digest(&bytes),
    }))
}

pub fn protocol() -> Value {
    json!({
        "protocol": PROTOCOL_VERSION,
        "plugin_protocol": LATEST_PROTOCOL_VERSION,
        "protocol_versions": [1, 2],
        "summary": "PM Studio 4.0 工作台插件协议（protocol 1 全量兼容，protocol 2 增补 MCP 懒启动、Skill 渐进披露、contributes 与沙箱视图）。核心只提供首页、插件宿主和协议；插件贡献消息、待办、Agent 任务、指标、卡片与 AI 工具。",
        "principles": [
            "待办（todos）是人的行动，由人完成；Agent 任务（tasks）由 Agent 宿主执行和验收，不能在待办里勾选完成。",
            "每个插件拥有自己的数据；声明式插件把 JSON 数据放在插件目录内，进程插件通过 stdio JSON-RPC 返回快照。",
            "插件之间不直接依赖；跨插件引用使用 plugin:id 稳定键。",
            "核心只保存通知的已读/归档展示状态，不复制插件内容。"
        ],
        "manifest": {
            "file": "plugin.json",
            "fields": {
                "protocol": "必须为 1",
                "id": "1-64 位小写字母、数字或短横线，全局唯一",
                "name": "显示名称",
                "version": "插件版本",
                "description": "可选说明",
                "scope": "personal | project | both，默认 personal",
                "runtime": {
                    "declarative": "默认。读取插件目录内的 JSON 数据文件，不执行代码。",
                    "process": "{ \"kind\": \"process\", \"command\": \"node\", \"args\": [\"index.mjs\"] }，通过 stdio JSON-RPC 提供 snapshot/action/tool。"
                },
                "capabilities": {
                    "todos": "true 或 { \"file\": \"todos.json\" }",
                    "notifications": "true 或 { \"file\": \"messages.json\" }",
                    "tasks": "true 或 { \"file\": \"tasks.json\" }",
                    "metrics": "true 或 { \"file\": \"metrics.json\" }",
                    "cards": "true 或 { \"file\": \"cards.json\" }"
                },
                "tools": "可选：[{ \"name\": \"...\", \"description\": \"...\", \"input_schema\": { ... } }]，由 workbench_plugin_call 调用"
            },
            "example": {
                "protocol": 1,
                "id": "acme-todos",
                "name": "Acme 待办",
                "version": "1.0.0",
                "description": "从本地 JSON 文件读取待办",
                "scope": "personal",
                "runtime": { "kind": "declarative" },
                "capabilities": {
                    "todos": true,
                    "metrics": true
                }
            }
        },
        "manifest_v2": {
            "file": "plugin.json",
            "fields": {
                "protocol": "1 | 2；2 向下兼容全部 v1 字段，新增 pack、mcp、skills、contributes、runtime.kind=mcp|slot",
                "runtime.kind": "declarative | process | mcp | slot",
                "mcp": "{ transport: stdio|http, command, args, cwd, url, timeout_ms }（仅 runtime.kind=mcp）",
                "skills": "最多 16 项 { id, title, summary, path }，summary <= 160 字符，只返回摘要数组，正文用 workbench_plugin_skill_read 按需读取",
                "contributes.views": "最多 8 项 { id, title, slot: home-card|project-tab|sidebar-panel, entry, order, standalone }；第三方 entry 为插件目录内 .html 相对路径",
                "contributes.commands": "最多 16 项 { id, title, description, tool | dispatch_kind+prompt_template }"
            },
            "example": {
                "protocol": 2,
                "id": "acme-research-mcp",
                "name": "Acme 调研连接器",
                "version": "1.0.0",
                "scope": "both",
                "pack": "community",
                "runtime": { "kind": "mcp" },
                "mcp": { "transport": "stdio", "command": "node", "args": ["server.mjs"], "timeout_ms": 8000 },
                "skills": [{ "id": "research-guide", "title": "资料检索方法", "summary": "说明何时调用检索工具以及如何输出带出处的摘要", "path": "skills/research-guide/SKILL.md" }],
                "contributes": {
                    "views": [{ "id": "main", "title": "资料检索", "slot": "home-card", "entry": "ui/index.html", "order": 50, "standalone": false }],
                    "commands": [{ "id": "quick-search", "title": "快速检索本地资料", "description": "向宿主 Agent 派发一次资料检索请求", "dispatch_kind": "workbench", "prompt_template": "请使用 acme-research-mcp 检索关于 {{input}} 的资料并汇总出处" }]
                }
            }
        },
        "mcp_protocol": {
            "transport": "stdio JSON-RPC 2.0 换行分隔；initialize → notifications/initialized → tools/list / tools/call",
            "http": "仅 http://127.0.0.1|localhost:<port>/...；拒绝非回环、HTTPS、userinfo 与控制字符；响应 2 MiB 上限",
            "pool": "stdio 常驻连接池最多 8 个进程、120 秒空闲回收、LRU 淘汰；禁用或移除插件立即销毁",
            "lazy": "workbench_home 与 workbench_plugins 绝不启动 MCP 进程；workbench_plugin_tools 首次调用才启动"
        },
        "permissions": {
            "declarative": "只读/沙箱视图",
            "slot": "只读/沙箱视图",
            "process": "本地进程 · 宿主同权限",
            "mcp": "本地进程 · 宿主同权限"
        },
        "web_view_bridge": {
            "protocol": "pm-studio-plugin-v2",
            "channel": "挂载时生成一次性 channel_token，经 URL fragment #pm_channel=<token> 注入",
            "check": "event.source === iframe.contentWindow && msg.protocol === 'pm-studio-plugin-v2' && msg.channel === channelToken",
            "actions": ["getContext", "dispatchRequest", "callPluginTool", "navigate", "notify", "resize"],
            "sandbox": "allow-scripts allow-forms；绝不授予 allow-same-origin；connect-src 'none'"
        },
        "declarative_data": {
            "todos.json": {
                "items": [
                    {
                        "id": "optional-stable-id",
                        "title": "标题（必填）",
                        "notes": "可选备注",
                        "status": "open | done | snoozed",
                        "due": "2026-12-20",
                        "priority": "low | normal | high",
                        "source_ref": "可选来源引用"
                    }
                ]
            },
            "messages.json": {
                "items": [
                    {
                        "id": "optional-stable-id",
                        "title": "标题（必填）",
                        "summary": "摘要",
                        "kind": "message | system | task | review",
                        "severity": "info | warning | error",
                        "source": "来源名称",
                        "time": 1760000000000u64,
                        "link": "可选文本链接",
                        "route": { "project": "project-key", "page": "task", "id": "task-id" }
                    }
                ]
            },
            "tasks.json": {
                "items": [
                    {
                        "id": "optional-stable-id",
                        "title": "Agent 任务标题",
                        "goal": "目标",
                        "status": "running | waiting_input | waiting_capability | failed | completed",
                        "stage": "阶段",
                        "project": "project-key",
                        "project_name": "项目名称",
                        "next_action": "下一步",
                        "updated": 1760000000000u64,
                        "needs_action": true
                    }
                ]
            },
            "metrics.json": {
                "items": [
                    { "key": "open", "label": "未完成", "value": 3, "unit": "项", "detail": "说明" }
                ]
            },
            "cards.json": {
                "items": [
                    {
                        "id": "reading",
                        "title": "阅读清单",
                        "items": [
                            { "title": "条目", "summary": "摘要", "badge": "新", "link": "..." }
                        ]
                    }
                ]
            }
        },
        "process_protocol": {
            "transport": "每行一个 JSON-RPC 2.0 对象，stdin 写入请求后关闭，stdout 返回一行结果；3 秒超时。",
            "methods": {
                "snapshot": {
                    "params": {},
                    "result": "{ todos?: [], notifications?: [], tasks?: [], metrics?: [], cards?: [] }"
                },
                "action": {
                    "params": {
                        "capability": "todo",
                        "action": "create | update",
                        "input": { "id": "更新时必填", "title": "...", "status": "open|done|snoozed", "due": "...", "priority": "low|normal|high" }
                    },
                    "result": "创建或更新后的待办对象"
                },
                "tool": {
                    "params": { "name": "manifest 中声明的工具名", "input": {} },
                    "result": "任意 JSON 结果"
                }
            },
            "example": {
                "request": { "jsonrpc": "2.0", "id": 1, "method": "snapshot", "params": {} },
                "response": { "jsonrpc": "2.0", "id": 1, "result": { "todos": [], "metrics": [] } }
            }
        },
        "tools": {
            "workbench_home": "读取工作台首页：消息通知、人的待办、Agent 任务、指标、项目概览与插件状态。",
            "workbench_plugins": "列出内置与已安装插件、能力、工具和错误。",
            "workbench_plugin_install": "安装本地插件目录（绝对路径）；复制到个人工作台插件目录并校验清单。",
            "workbench_plugin_set_enabled": "启用或禁用插件。",
            "workbench_plugin_remove": "移除第三方插件。",
            "workbench_plugin_call": "调用进程插件声明的工具。",
            "workbench_plugin_tools": "懒启动并返回指定 v2 MCP / v1 进程插件的工具列表。",
            "workbench_plugin_skill_read": "按需读取指定插件的 SKILL.md 或 references 参考文件。",
            "workbench_requests": "统一工作台派单总线：list/create/claim/renew/release/force_release/complete/reject/cancel。",
            "doc_read": "有界切片读取 Markdown PRD：outline/section/contract/comments/history。",
            "doc_edit": "原子编辑 Markdown PRD：章节/规则/表格/批注/批量/隔离撤销/锁护栏/自动 rebase。",
            "doc_compile_contract": "单源 Markdown 确定性投影 M4 rule_contract JSON 与校验诊断。",
            "workbench_todo_create": "创建人的待办；默认使用 local-todos，也可指定待办插件。",
            "workbench_todo_update": "更新或完成人的待办；不能修改 Agent 任务状态。",
            "workbench_notification_action": "标记通知已读/未读/归档/取消归档。",
            "workbench_message_add": "向本地消息插件添加一条消息。",
            "workbench_protocol": "读取本协议、清单示例与数据格式。"
        },
        "ai_quickstart": [
            "1. 读取 workbench_protocol 与 workbench_home。",
            "2. 在本地目录写 plugin.json 与可选数据文件或 index.mjs。",
            "3. 调用 workbench_plugin_install（绝对目录路径），经用户确认后插件出现在工作台首页。",
            "4. 通过 workbench_plugins 发现能力与工具；用 workbench_plugin_call 调用进程插件工具。",
            "5. 人用 workbench_todo_*；Agent 任务只读展示并通过任务模块处理。"
        ]
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchHomeInput {
    /// 可选的项目根目录列表；省略时使用当前项目与最近项目。
    #[serde(default)]
    pub projects: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchEmpty {}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchPluginInstallInput {
    /// 包含 plugin.json 的本地插件目录绝对路径。
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchPluginToggleInput {
    pub id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchPluginRemoveInput {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchPluginCallInput {
    pub plugin: String,
    pub tool: String,
    /// 传给插件工具的参数对象。
    #[serde(default)]
    pub input: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchTodoCreateInput {
    pub title: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub due: Option<String>,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub source_ref: Option<String>,
    /// 可选：指定待办插件；省略时优先 local-todos。
    #[serde(default)]
    pub plugin: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchTodoUpdateInput {
    pub id: String,
    /// 待办所属插件；同一 id 存在于多个插件时必填。
    #[serde(default)]
    pub plugin: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub due: Option<String>,
    #[serde(default)]
    pub priority: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchNotificationActionInput {
    /// 首页通知的 key（plugin:id）。
    pub id: String,
    /// read | unread | archive | unarchive
    pub action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchMessageAddInput {
    pub title: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub severity: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub link: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchPluginToolsInput {
    /// 插件 id。
    pub plugin: String,
    /// true 时刷新内存中的 tools/list 缓存。
    #[serde(default)]
    pub refresh: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchPluginSkillReadInput {
    /// 插件 id。
    pub plugin: String,
    /// skills 数组中的 id。
    pub skill: String,
    /// 可选：读取同目录 references/<safe_relative> 参考文件。
    #[serde(default)]
    pub reference: Option<String>,
}
