//! 契约 B：统一工作台派单总线（项目级 + 个人级 requests.json）。
//!
//! 与 design_requests 的 canvas 队列透明桥接；本文件同时提供 doc_edit 复用的 PID 文件锁。

use super::workbench_dir;
use crate::{
    contracts::{StudioError, StudioResult, digest, validate_id},
    design::{self, DesignRequestsInput},
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const REQUEST_LEASE_MS: u64 = 300_000;
const MAX_REQUESTS: usize = 200;
const MAX_PROMPT_CHARS: usize = 4000;
const MAX_SNIPPET_BYTES: usize = 2048;
const LOCK_WAIT_MS: u64 = 2000;

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchRequestsInput {
    /// list | create | claim | renew | release | force_release | complete | reject | cancel
    #[serde(default)]
    pub action: Option<String>,
    /// project | personal | all（默认 project；未初始化项目时自动回退 personal）
    #[serde(default)]
    pub scope: Option<String>,
    /// workbench | project | doc | canvas
    #[serde(default)]
    pub kind: Option<String>,
    /// pending | claimed | done | rejected | cancelled
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub prompt: Option<String>,
    /// { file, anchor, digest, snippet, directory, board_id, selectors }
    #[serde(default)]
    pub target: Option<Value>,
    /// claim 的认领者名称
    #[serde(default)]
    pub actor: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    /// 由插件桥接自动标注的来源插件
    #[serde(default)]
    pub source_plugin: Option<String>,
    /// 可选：首页向指定项目派单时显式给出项目根目录
    #[serde(default)]
    pub project_root: Option<String>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn clock() -> String {
    let ms = now_ms();
    let mut days = (ms / 86_400_000) as i64;
    days += 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    format!("{year:04}{month:02}{day:02}")
}

fn fresh_id(state: &Value) -> String {
    for attempt in 0..1000u32 {
        let seed = format!(
            "{}:{}:{}",
            now_ms(),
            state["requests"].as_array().map_or(0, Vec::len),
            attempt
        );
        let id = format!("req-{}-{}", clock(), &digest(seed.as_bytes())[..8]);
        if !state["requests"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["id"] == id))
        {
            return id;
        }
    }
    format!("req-{}", now_ms())
}

/// 通用 PID 文件锁：create_new 抢锁，死 PID 立即回收，损坏文件 30 秒后回收。
pub(crate) struct FileLock {
    path: PathBuf,
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

fn pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let result = unsafe { kill(pid as i32, 0) };
        if result == 0 {
            return true;
        }
        // ESRCH（3）表示进程不存在；其余（例如 EPERM）仍视为存活。
        std::io::Error::last_os_error().raw_os_error() != Some(3)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
}

pub(crate) fn acquire_lock(lock_path: &Path) -> StudioResult<FileLock> {
    if let Some(parent) = lock_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let started = Instant::now();
    loop {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(lock_path)
        {
            Ok(mut file) => {
                let _ = file.write_all(
                    json!({"pid": std::process::id(), "created_at": now_ms()})
                        .to_string()
                        .as_bytes(),
                );
                let _ = file.sync_all();
                return Ok(FileLock {
                    path: lock_path.to_path_buf(),
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let content = fs::read_to_string(lock_path).unwrap_or_default();
                let pid = serde_json::from_str::<Value>(&content)
                    .ok()
                    .and_then(|value| value.get("pid").and_then(Value::as_u64))
                    .map(|pid| pid as u32);
                if let Some(pid) = pid {
                    if pid != std::process::id() && !pid_alive(pid) {
                        let _ = fs::remove_file(lock_path);
                        continue;
                    }
                } else {
                    let stale = fs::metadata(lock_path)
                        .and_then(|metadata| metadata.modified())
                        .ok()
                        .and_then(|modified| modified.elapsed().ok())
                        .is_some_and(|elapsed| elapsed > Duration::from_secs(30));
                    if stale {
                        let _ = fs::remove_file(lock_path);
                        continue;
                    }
                }
                if started.elapsed() >= Duration::from_millis(LOCK_WAIT_MS) {
                    return Err(StudioError::new(
                        "WORKSPACE_BUSY",
                        "工作台派单队列正在写入，请稍后重试",
                        "等待其他进程完成写入后重试",
                    ));
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(error) => return Err(error.into()),
        }
    }
}

enum Store {
    Project(PathBuf),
    Personal(PathBuf),
}

impl Store {
    fn file(&self) -> PathBuf {
        match self {
            Store::Project(root) => root.join(".pm-studio/workbench/requests.json"),
            Store::Personal(dir) => dir.join("requests.json"),
        }
    }
    fn lock(&self) -> PathBuf {
        let mut value = self.file();
        value.set_extension("lock");
        value
    }
    fn root_string(&self) -> Option<String> {
        match self {
            Store::Project(root) => Some(root.display().to_string()),
            Store::Personal(_) => None,
        }
    }
}

fn is_initialized(root: &Path) -> bool {
    root.join(".pm-studio/project.json").is_file()
}

fn normalize_root(root: &Path) -> PathBuf {
    root.canonicalize().unwrap_or_else(|_| root.to_path_buf())
}

fn select_store(root: &Path, input: &WorkbenchRequestsInput) -> StudioResult<Store> {
    let requested = input.scope.as_deref().unwrap_or("project");
    if let Some(hint) = input.project_root.as_deref() {
        let path = PathBuf::from(hint);
        if !path.is_absolute() || hint.contains('\0') {
            return Err(StudioError::new(
                "PATH_REJECTED",
                hint,
                "project_root 使用绝对路径",
            ));
        }
        let canonical = path.canonicalize()?;
        if !is_initialized(&canonical) {
            return Err(StudioError::new(
                "PATH_REJECTED",
                hint,
                "project_root 不是已初始化 PM Studio 的项目",
            ));
        }
        return Ok(Store::Project(canonical));
    }
    if requested == "personal" {
        return Ok(Store::Personal(workbench_dir()?));
    }
    if requested == "all" {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "scope=all 只能用于 list",
            "改用 project 或 personal",
        ));
    }
    if requested != "project" && requested != "personal" {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "未知 scope",
            "scope 使用 project、personal 或 all",
        ));
    }
    let canonical = normalize_root(root);
    if is_initialized(&canonical) {
        Ok(Store::Project(canonical))
    } else if input.scope.is_none() || input.scope.as_deref() == Some("project") {
        // 当前目录未初始化项目时，默认自动回退个人级派单队列。
        Ok(Store::Personal(workbench_dir()?))
    } else {
        Ok(Store::Personal(workbench_dir()?))
    }
}

fn load_state(file: &Path) -> StudioResult<Value> {
    if !file.is_file() {
        return Ok(json!({"schema_version": 1, "requests": []}));
    }
    let bytes = fs::read(file)?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(StudioError::new(
            "SIZE_LIMIT",
            "requests.json 超过 4 MiB",
            "清理旧派单",
        ));
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| {
        StudioError::new(
            "INVALID_INPUT",
            "requests.json 数据损坏",
            "从备份恢复派单文件",
        )
    })?;
    if value.get("requests").and_then(Value::as_array).is_none() {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "requests.json 缺少 requests 数组",
            "从备份恢复派单文件",
        ));
    }
    Ok(value)
}

fn write_state(file: &Path, state: &Value) -> StudioResult<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = file.with_file_name(format!(
        ".requests-write-{}",
        &digest(format!("{}:{}", std::process::id(), now_ms()).as_bytes())[..16]
    ));
    let bytes = serde_json::to_vec_pretty(state)?;
    let result = (|| -> std::io::Result<()> {
        let mut handle = fs::File::create(&temporary)?;
        handle.write_all(&bytes)?;
        handle.sync_all()?;
        fs::rename(&temporary, file)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(Into::into)
}

fn status_of(item: &Value) -> &str {
    item.get("status").and_then(Value::as_str).unwrap_or("")
}

fn find_index(state: &Value, id: &str) -> Option<usize> {
    state["requests"].as_array().and_then(|items| {
        items
            .iter()
            .position(|item| item["id"].as_str() == Some(id))
    })
}

fn require_id(input: &WorkbenchRequestsInput) -> StudioResult<&str> {
    input
        .id
        .as_deref()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| StudioError::new("INVALID_INPUT", "缺少 id", "传入派单 id"))
}

fn require_run(input: &WorkbenchRequestsInput) -> StudioResult<&str> {
    input
        .run_id
        .as_deref()
        .filter(|id| validate_id(id).is_ok())
        .ok_or_else(|| StudioError::new("INVALID_INPUT", "缺少有效 run_id", "传入 run_id"))
}

fn validate_kind(kind: &str) -> StudioResult<()> {
    if matches!(kind, "workbench" | "project" | "doc" | "canvas") {
        Ok(())
    } else {
        Err(StudioError::new(
            "INVALID_INPUT",
            "未知派单 kind",
            "kind 使用 workbench、project、doc 或 canvas",
        ))
    }
}

fn truncate_utf8(mut text: String, max: usize) -> String {
    if text.len() <= max {
        return text;
    }
    let mut cut = max;
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    text.truncate(cut);
    text
}

fn clean_target(target: Option<Value>) -> Value {
    let Some(Value::Object(map)) = target else {
        return Value::Null;
    };
    let pick = |key: &str| map.get(key).cloned().unwrap_or(Value::Null);
    let snippet = map
        .get("snippet")
        .and_then(Value::as_str)
        .map(|text| Value::String(truncate_utf8(text.to_owned(), MAX_SNIPPET_BYTES)))
        .unwrap_or(Value::Null);
    let selectors = map
        .get("selectors")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    json!({
        "file": pick("file"),
        "anchor": pick("anchor"),
        "digest": pick("digest"),
        "snippet": snippet,
        "directory": pick("directory"),
        "board_id": pick("board_id"),
        "selectors": selectors,
    })
}

fn new_request(
    state: &Value,
    _root: &Path,
    input: &WorkbenchRequestsInput,
    store: &Store,
) -> StudioResult<Value> {
    let prompt = input.prompt.as_deref().unwrap_or("").trim().to_owned();
    if prompt.is_empty() || prompt.chars().count() > MAX_PROMPT_CHARS {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "prompt 必填且不超过 4000 字符",
            "填写一句话派单目标",
        ));
    }
    let kind = input.kind.as_deref().unwrap_or("workbench");
    validate_kind(kind)?;
    let now = now_ms();
    let id = fresh_id(state);
    Ok(json!({
        "id": id,
        "kind": kind,
        "status": "pending",
        "prompt": prompt,
        "project_root": store.root_string(),
        "source_plugin": input.source_plugin,
        "target": clean_target(input.target.clone()),
        "created_by": "human",
        "created_at": now,
        "updated_at": now,
        "claimed_by": null,
        "run_id": null,
        "lease_expires_at": null,
        "group_id": null,
        "note": null,
        "reason": null,
    }))
}

fn counts(state: &Value) -> Value {
    let mut pending = 0u64;
    let mut claimed = 0u64;
    let mut done = 0u64;
    let mut rejected = 0u64;
    let mut cancelled = 0u64;
    for item in state["requests"].as_array().into_iter().flatten() {
        match status_of(item) {
            "pending" => pending += 1,
            "claimed" => claimed += 1,
            "done" => done += 1,
            "rejected" => rejected += 1,
            "cancelled" => cancelled += 1,
            _ => {}
        }
    }
    json!({"pending": pending, "claimed": claimed, "done": done, "rejected": rejected, "cancelled": cancelled})
}

fn prune(state: &mut Value) {
    let Some(items) = state["requests"].as_array_mut() else {
        return;
    };
    while items.len() > MAX_REQUESTS {
        if let Some(index) = items
            .iter()
            .position(|item| matches!(status_of(item), "done" | "rejected" | "cancelled"))
        {
            items.remove(index);
        } else {
            break;
        }
    }
}

fn scoped_doc_section(root: &Path, file: &str, anchor: &str) -> Option<(String, String)> {
    let path = crate::workspace::checked_path(root, file).ok()?;
    let text = fs::read_to_string(path).ok()?;
    let digest = digest(text.as_bytes());
    let lines: Vec<&str> = text.lines().collect();
    let mut start = None;
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with('#') {
            continue;
        }
        if line.contains(&format!("[{anchor}]")) {
            start = Some(index);
            break;
        }
    }
    let start = start?;
    let level = lines[start].chars().take_while(|c| *c == '#').count();
    let mut end = lines.len();
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        let heading = line.trim_start();
        if heading.starts_with('#') {
            let next_level = heading.chars().take_while(|c| *c == '#').count();
            if next_level <= level {
                end = index;
                break;
            }
        }
    }
    Some((lines[start..end].join("\n"), digest))
}

fn claim_view(request: &Value, state: &Value) -> Value {
    let _ = state;
    request.clone()
}

fn filter_requests(state: &Value, kind: Option<&str>, status: Option<&str>) -> Vec<Value> {
    state["requests"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| kind.is_none_or(|kind| item["kind"].as_str() == Some(kind)))
        .filter(|item| status.is_none_or(|status| status_of(item) == status))
        .cloned()
        .collect()
}

fn annotate_scope(mut items: Vec<Value>, scope: &str) -> Vec<Value> {
    for item in &mut items {
        if let Some(object) = item.as_object_mut() {
            object.insert("scope".into(), Value::String(scope.into()));
        }
    }
    items
}

fn canvas_requests(root: &Path) -> Vec<Value> {
    let base = root.join(".pm-studio/canvas");
    let Ok(entries) = fs::read_dir(&base) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path().join("requests.json");
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        for item in value["requests"].as_array().into_iter().flatten() {
            let mut ours = item.clone();
            if let Some(object) = ours.as_object_mut() {
                object.insert("kind".into(), json!("canvas"));
                object.insert("scope".into(), json!("project"));
                object.insert("project_root".into(), json!(root.display().to_string()));
                object.insert(
                    "canvas_directory".into(),
                    json!(entry.file_name().to_string_lossy().to_string()),
                );
            }
            out.push(ours);
        }
    }
    out
}

fn canvas_bridge(root: &Path, input: &WorkbenchRequestsInput) -> StudioResult<Value> {
    let target = input.target.clone().unwrap_or(Value::Null);
    let directory = target
        .get("directory")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            StudioError::new(
                "INVALID_INPUT",
                "canvas 派单需要 target.directory",
                "传入目标原型目录的相对路径",
            )
        })?;
    let action = match input.action.as_deref().unwrap_or("list") {
        "force_release" => "release",
        other => other,
    };
    design::design_requests(
        root,
        DesignRequestsInput {
            directory: directory.to_owned(),
            action: Some(action.to_owned()),
            id: input.id.clone(),
            status: input.status.clone(),
            actor: input.actor.clone(),
            run_id: input.run_id.clone(),
            group_id: input.group_id.clone(),
            note: input.note.clone(),
            reason: input.reason.clone(),
            file: target
                .get("file")
                .and_then(Value::as_str)
                .map(str::to_owned),
            board_id: target
                .get("board_id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            prompt: input.prompt.clone(),
            snippet: target
                .get("snippet")
                .and_then(Value::as_str)
                .map(str::to_owned),
            targets: target
                .get("selectors")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|selector| json!({"selector": selector}))
                        .collect()
                }),
        },
    )
}

/// 统一工作台派单总线的唯一入口。
pub fn handle(root: &Path, input: &WorkbenchRequestsInput) -> StudioResult<Value> {
    let action = input.action.as_deref().unwrap_or("list");
    if ![
        "list",
        "create",
        "claim",
        "renew",
        "release",
        "force_release",
        "complete",
        "reject",
        "cancel",
        "renewByRun",
    ]
    .contains(&action)
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "不支持的 workbench_requests 操作",
            "使用 list / create / claim / renew / release / force_release / complete / reject / cancel",
        ));
    }
    if input
        .run_id
        .as_deref()
        .is_some_and(|id| validate_id(id).is_err())
    {
        return Err(StudioError::new(
            "INVALID_ID",
            "run_id 不合法",
            "使用 1 至 100 位英文、数字、短横线或下划线",
        ));
    }
    if let Some(group_id) = input.group_id.as_deref() {
        validate_id(group_id)?;
    }

    if input.kind.as_deref() == Some("canvas") && !matches!(action, "list" | "create") {
        return canvas_bridge(root, input);
    }

    if action == "list" && (input.scope.as_deref() == Some("all") || input.kind.is_none()) {
        // scope=all 汇总两个作用域；普通 list 也可在 project 中看到画布队列的只读投影。
    }

    let mut stores = Vec::new();
    if input.scope.as_deref() == Some("all") {
        let canonical = normalize_root(root);
        if is_initialized(&canonical) {
            stores.push(Store::Project(canonical.clone()));
        }
        stores.push(Store::Personal(workbench_dir()?));
        let mut all = Vec::new();
        for store in &stores {
            let state = load_state(&store.file())?;
            let scope = match store {
                Store::Project(_) => "project",
                Store::Personal(_) => "personal",
            };
            all.extend(annotate_scope(
                filter_requests(&state, input.kind.as_deref(), input.status.as_deref()),
                scope,
            ));
        }
        if input.kind.is_none() || input.kind.as_deref() == Some("canvas") {
            let canonical = normalize_root(root);
            if is_initialized(&canonical) {
                let mut canvas = canvas_requests(&canonical);
                canvas.retain(|item| {
                    input
                        .status
                        .as_deref()
                        .is_none_or(|status| status_of(item) == status)
                });
                all.extend(canvas);
            }
        }
        all.sort_by_key(|item| std::cmp::Reverse(item["created_at"].as_u64().unwrap_or(0)));
        return Ok(json!({"requests": all, "scope": "all"}));
    }

    let store = select_store(root, input)?;
    let file = store.file();
    let lock = acquire_lock(&store.lock())?;
    let mut state = load_state(&file)?;
    let result = (|| -> StudioResult<Value> {
        match action {
            "list" => {
                let mut items =
                    filter_requests(&state, input.kind.as_deref(), input.status.as_deref());
                items = annotate_scope(
                    items,
                    match store {
                        Store::Project(_) => "project",
                        Store::Personal(_) => "personal",
                    },
                );
                if matches!(store, Store::Project(_))
                    && (input.kind.is_none() || input.kind.as_deref() == Some("canvas"))
                {
                    let mut canvas = canvas_requests(&normalize_root(root));
                    canvas.retain(|item| {
                        input
                            .status
                            .as_deref()
                            .is_none_or(|status| status_of(item) == status)
                    });
                    items.extend(canvas);
                }
                items.sort_by_key(|item| {
                    std::cmp::Reverse(item["created_at"].as_u64().unwrap_or(0))
                });
                Ok(json!({"requests": items, "counts": counts(&state)}))
            }
            "create" => {
                if input.kind.as_deref() == Some("canvas") {
                    return canvas_bridge(root, input);
                }
                let request = new_request(&state, root, input, &store)?;
                state["requests"]
                    .as_array_mut()
                    .unwrap()
                    .push(request.clone());
                prune(&mut state);
                write_state(&file, &state)?;
                Ok(json!({"request": request}))
            }
            "claim" => {
                let id = require_id(input)?;
                let actor = input
                    .actor
                    .as_deref()
                    .map(str::trim)
                    .filter(|a| !a.is_empty())
                    .ok_or_else(|| {
                        StudioError::new("INVALID_INPUT", "claim 必填 actor", "传入认领者名称")
                    })?;
                let run_id = require_run(input)?;
                let index = find_index(&state, id).ok_or_else(|| {
                    StudioError::new("REQUEST_NOT_FOUND", id, "先 list 查看可用派单")
                })?;
                let now = now_ms();
                let item = &mut state["requests"][index];
                let status = status_of(item).to_owned();
                if status == "cancelled" {
                    return Err(StudioError::new("REQUEST_CANCELLED", id, "派单已被取消"));
                }
                if !matches!(status.as_str(), "pending" | "claimed") {
                    return Err(StudioError::new(
                        "REQUEST_ALREADY_CLAIMED",
                        "该派单已经结束，不能认领",
                        "list 查看 pending 派单",
                    ));
                }
                let lease = item["lease_expires_at"].as_u64().unwrap_or(0);
                let expired = status == "claimed" && now > lease;
                if status == "claimed" && !expired && item["run_id"].as_str() != Some(run_id) {
                    return Err(StudioError::new(
                        "REQUEST_ALREADY_CLAIMED",
                        "该派单已被其他 Agent 认领",
                        "等待租约到期或联系认领者释放",
                    ));
                }
                item["status"] = json!("claimed");
                item["claimed_by"] = json!(actor.chars().take(80).collect::<String>());
                item["actor"] = json!(actor.chars().take(80).collect::<String>());
                item["run_id"] = json!(run_id);
                item["lease_expires_at"] = json!(now + REQUEST_LEASE_MS);
                item["updated_at"] = json!(now);
                state["requests"][index] = item.clone();
                write_state(&file, &state)?;
                let request = state["requests"][index].clone();
                let mut out = json!({"request": claim_view(&request, &state)});
                if request["kind"].as_str() == Some("doc") {
                    let file_rel = request["target"]["file"].as_str().unwrap_or("");
                    let anchor = request["target"]["anchor"].as_str().unwrap_or("");
                    if !file_rel.is_empty() && !anchor.is_empty() {
                        let base = request["project_root"]
                            .as_str()
                            .map(PathBuf::from)
                            .unwrap_or_else(|| normalize_root(root));
                        match scoped_doc_section(&base, file_rel, anchor) {
                            Some((content, current_digest)) => {
                                let stale = request["target"]["digest"]
                                    .as_str()
                                    .is_some_and(|digest| digest != current_digest);
                                out["current_digest"] = json!(current_digest);
                                out["stale"] = json!(stale);
                                out["scoped_content"] = json!(content);
                            }
                            None => {
                                out["current_digest"] = Value::Null;
                                out["stale"] = json!(true);
                                out["scoped_content"] = Value::Null;
                            }
                        }
                    }
                }
                Ok(out)
            }
            "renew" => {
                let id = require_id(input)?;
                let run_id = require_run(input)?;
                let index = find_index(&state, id).ok_or_else(|| {
                    StudioError::new("REQUEST_NOT_FOUND", id, "先 list 查看可用派单")
                })?;
                let now = now_ms();
                let item = &mut state["requests"][index];
                let status = status_of(item).to_owned();
                if status == "cancelled" {
                    return Err(StudioError::new("REQUEST_CANCELLED", id, "派单已被取消"));
                }
                if !(status == "claimed"
                    && item["run_id"].as_str() == Some(run_id)
                    && now <= item["lease_expires_at"].as_u64().unwrap_or(0))
                {
                    return Err(StudioError::new(
                        "REQUEST_NOT_OWNED",
                        "只有当前认领者可以续租",
                        "核对 id 与 run_id",
                    ));
                }
                item["lease_expires_at"] = json!(now + REQUEST_LEASE_MS);
                item["updated_at"] = json!(now);
                let request = item.clone();
                write_state(&file, &state)?;
                Ok(json!({"request": request, "lease_expires_at": request["lease_expires_at"]}))
            }
            "renewByRun" => {
                let run_id = require_run(input)?;
                let now = now_ms();
                let mut count = 0u64;
                let mut requests = state["requests"].as_array().cloned().unwrap_or_default();
                for item in &mut requests {
                    if status_of(item) == "claimed" && item["run_id"].as_str() == Some(run_id) {
                        item["lease_expires_at"] = json!(now + REQUEST_LEASE_MS);
                        item["updated_at"] = json!(now);
                        count += 1;
                    }
                }
                if count > 0 {
                    state["requests"] = json!(requests);
                    write_state(&file, &state)?;
                }
                Ok(json!({"renewed": count}))
            }
            "release" | "force_release" => {
                let id = require_id(input)?;
                let index = find_index(&state, id).ok_or_else(|| {
                    StudioError::new("REQUEST_NOT_FOUND", id, "先 list 查看可用派单")
                })?;
                let item = &mut state["requests"][index];
                let status = status_of(item).to_owned();
                if matches!(status.as_str(), "done" | "rejected" | "cancelled") {
                    return Err(StudioError::new(
                        "REQUEST_ALREADY_FINISHED",
                        "终态派单不能释放",
                        "刷新列表查看最新状态",
                    ));
                }
                if action == "release" && status == "claimed" {
                    let run_id = input
                        .run_id
                        .as_deref()
                        .filter(|id| validate_id(id).is_ok())
                        .ok_or_else(|| {
                            StudioError::new(
                                "INVALID_INPUT",
                                "release 需要 run_id",
                                "传入认领时的 run_id",
                            )
                        })?;
                    if item["run_id"].as_str() != Some(run_id) {
                        return Err(StudioError::new(
                            "REQUEST_NOT_OWNED",
                            "只有当前认领者可以释放",
                            "使用 force_release 或正确的 run_id",
                        ));
                    }
                }
                item["status"] = json!("pending");
                item["claimed_by"] = Value::Null;
                item["run_id"] = Value::Null;
                item["lease_expires_at"] = Value::Null;
                item["updated_at"] = json!(now_ms());
                let request = item.clone();
                write_state(&file, &state)?;
                Ok(json!({"request": request}))
            }
            "complete" | "reject" => {
                let id = require_id(input)?;
                let run_id = require_run(input)?;
                let index = find_index(&state, id).ok_or_else(|| {
                    StudioError::new("REQUEST_NOT_FOUND", id, "先 list 查看可用派单")
                })?;
                let item = &mut state["requests"][index];
                let status = status_of(item).to_owned();
                if status == "cancelled" {
                    return Err(StudioError::new(
                        "REQUEST_CANCELLED",
                        "派单已被取消",
                        "不能完成已取消的派单",
                    ));
                }
                if !(status == "claimed" && item["run_id"].as_str() == Some(run_id)) {
                    return Err(StudioError::new(
                        "REQUEST_NOT_OWNED",
                        "只有当前认领者可以完成或拒绝该派单",
                        "核对 id 与 run_id",
                    ));
                }
                let now = now_ms();
                item["status"] = json!(if action == "complete" {
                    "done"
                } else {
                    "rejected"
                });
                if let Some(group) = input.group_id.as_deref() {
                    item["group_id"] = json!(group);
                }
                if action == "complete" {
                    item["note"] = json!(
                        input
                            .note
                            .as_deref()
                            .map(|text| text.chars().take(2000).collect::<String>())
                    );
                } else {
                    item["reason"] = json!(
                        input
                            .reason
                            .as_deref()
                            .or(input.note.as_deref())
                            .map(|text| text.chars().take(2000).collect::<String>())
                    );
                }
                item["lease_expires_at"] = Value::Null;
                item["updated_at"] = json!(now);
                let request = item.clone();
                write_state(&file, &state)?;
                Ok(json!({"request": request}))
            }
            "cancel" => {
                let id = require_id(input)?;
                let index = find_index(&state, id).ok_or_else(|| {
                    StudioError::new("REQUEST_NOT_FOUND", id, "先 list 查看可用派单")
                })?;
                let item = &mut state["requests"][index];
                let status = status_of(item).to_owned();
                if !matches!(status.as_str(), "pending" | "claimed") {
                    return Err(StudioError::new(
                        "REQUEST_ALREADY_FINISHED",
                        "派单已经结束，不能取消",
                        "刷新列表查看最新状态",
                    ));
                }
                item["status"] = json!("cancelled");
                item["reason"] = json!(
                    input
                        .reason
                        .as_deref()
                        .or(input.note.as_deref())
                        .map(|text| text.chars().take(2000).collect::<String>())
                );
                item["lease_expires_at"] = Value::Null;
                item["updated_at"] = json!(now_ms());
                let request = item.clone();
                write_state(&file, &state)?;
                Ok(json!({"request": request}))
            }
            _ => unreachable!(),
        }
    })();
    drop(lock);
    result
}

/// doc_edit 带 run_id 写入时在锁内续期该 run 认领中的 doc 请求。路径不存在立即早退。
pub fn renew_doc_lease_by_run(root: &Path, run_id: &str) -> StudioResult<u64> {
    let file = root.join(".pm-studio/workbench/requests.json");
    if !file.is_file() {
        return Ok(0);
    }
    let lock_path = file.with_extension("lock");
    let lock = acquire_lock(&lock_path)?;
    let mut state = load_state(&file)?;
    let now = now_ms();
    let mut count = 0u64;
    for item in state["requests"].as_array_mut().into_iter().flatten() {
        if item["kind"].as_str() == Some("doc")
            && status_of(item) == "claimed"
            && item["run_id"].as_str() == Some(run_id)
        {
            item["lease_expires_at"] = json!(now + REQUEST_LEASE_MS);
            item["updated_at"] = json!(now);
            count += 1;
        }
    }
    if count > 0 {
        write_state(&file, &state)?;
    }
    drop(lock);
    Ok(count)
}

/// 供 home 聚合只读使用：返回命中状态的请求（不取锁、不写）。
pub fn read_project_requests(root: &Path) -> Vec<Value> {
    let file = root.join(".pm-studio/workbench/requests.json");
    let Ok(bytes) = fs::read(&file) else {
        return Vec::new();
    };
    let Ok(state) = serde_json::from_slice::<Value>(&bytes) else {
        return Vec::new();
    };
    state["requests"].as_array().cloned().unwrap_or_default()
}

pub fn read_personal_requests() -> Vec<Value> {
    let Ok(dir) = workbench_dir() else {
        return Vec::new();
    };
    let file = dir.join("requests.json");
    let Ok(bytes) = fs::read(&file) else {
        return Vec::new();
    };
    let Ok(state) = serde_json::from_slice::<Value>(&bytes) else {
        return Vec::new();
    };
    state["requests"].as_array().cloned().unwrap_or_default()
}
