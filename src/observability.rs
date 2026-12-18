//! 本地运行探针。单一有界写入口，不记录业务正文，不参与工作区修订。
use crate::{
    api,
    contracts::{StudioError, StudioResult, digest, validate_id},
    delivery::{ArtifactManifest, CheckStatus},
    workflow::{Stage, Task},
    workspace::checked_path,
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
const MAX_EVENT_BYTES: u64 = 32 * 1024;
const DIRECTORY: &str = ".pm-studio/runtime/observability";
static SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// 调用者信息来自传输适配层；宿主与会话为声明值，不作为授权依据。
pub struct Invocation {
    pub transport: &'static str,
    pub client: Option<String>,
    pub request_id: Option<String>,
}

/// 诊断只查询保留窗口，单次执行必须隶属明确任务。
#[derive(Debug, Default, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticsInput {
    pub task_id: Option<String>,
    pub run_id: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckObservation {
    check: String,
    reported_status: Option<CheckStatus>,
    satisfied: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    schema_version: u32,
    timestamp_ms: u64,
    event_id: String,
    runtime_version: String,
    process_id: u32,
    transport: String,
    purpose: String,
    host: String,
    session_hash: Option<String>,
    request_hash: Option<String>,
    event: String,
    tool: Option<String>,
    task_id: Option<String>,
    artifact_id: Option<String>,
    outcome: String,
    duration_ms: u64,
    error_code: Option<String>,
    gate_passed: Option<bool>,
    artifact_digest: Option<String>,
    verification_digest: Option<String>,
    issue_count: usize,
    decision: Option<String>,
    baseline_saved: Option<bool>,
    #[serde(default)]
    run_id: Option<String>,
    #[serde(default)]
    stage: Option<Stage>,
    #[serde(default)]
    stage_after: Option<Stage>,
    #[serde(default)]
    task_revision: Option<u64>,
    #[serde(default)]
    task_revision_after: Option<u64>,
    #[serde(default)]
    method_id: Option<String>,
    #[serde(default)]
    method_reference: Option<String>,
    #[serde(default)]
    method_version: Option<String>,
    #[serde(default)]
    method_digest: Option<String>,
    #[serde(default)]
    parent_event_id: Option<String>,
    #[serde(default)]
    hook_invocation_hash: Option<String>,
    #[serde(default)]
    check_execution: Option<String>,
    #[serde(default)]
    checks: Vec<CheckObservation>,
    #[serde(default)]
    checked_task_ids: Vec<String>,
}

/// Hook 只能提交固定元数据；正文、任意键和非法枚举均拒绝。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookObservation {
    pub invocation_id: String,
    pub host: String,
    pub session_id: Option<String>,
    pub task_id: Option<String>,
    pub event: String,
    pub outcome: String,
    pub duration_ms: u64,
    pub error_code: Option<String>,
    pub issue_count: usize,
    pub decision: String,
    pub baseline_saved: bool,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub checked_task_ids: Vec<String>,
}

fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn host(value: &str) -> &str {
    match value {
        "WorkBuddy" => "workbuddy",
        "CodeBuddy" => "codebuddy",
        "Codex" | "codex-mcp-client" => "codex",
        "Claude Code" => "claude-code",
        "AtomCode" => "atomcode",
        "codex" | "claude-code" | "codebuddy" | "workbuddy" | "zcode" | "deepseek-harness"
        | "atomcode" | "cli" => value,
        _ => "unknown",
    }
}

fn base(transport: &str, client: Option<&str>, request: Option<&str>) -> Event {
    let declared = std::env::var("PM_STUDIO_HOST").unwrap_or_default();
    let source = if host(&declared) != "unknown" {
        &declared
    } else if std::env::var("CODEBUDDY_PROJECT_CONFIG_DIR").as_deref() == Ok(".workbuddy") {
        "workbuddy"
    } else {
        client.unwrap_or("unknown")
    };
    let purpose = match std::env::var("PM_STUDIO_PURPOSE").as_deref() {
        Ok("setup_probe") => "setup_probe",
        Ok("verification") => "verification",
        Ok("hook_check") => "hook_check",
        _ if client == Some("pm-studio-setup") => "setup_probe",
        _ => "usage",
    };
    let time = timestamp();
    Event {
        schema_version: 2,
        timestamp_ms: time,
        event_id: format!(
            "{}-{}-{}",
            time,
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ),
        runtime_version: env!("CARGO_PKG_VERSION").into(),
        process_id: std::process::id(),
        transport: transport.into(),
        purpose: purpose.into(),
        host: host(source).into(),
        session_hash: std::env::var("PM_STUDIO_SESSION_ID")
            .ok()
            .filter(|v| !v.is_empty())
            .map(|v| digest(v.as_bytes())),
        request_hash: request.map(|v| digest(v.as_bytes())),
        event: "tool_call".into(),
        tool: None,
        task_id: None,
        artifact_id: None,
        outcome: "started".into(),
        duration_ms: 0,
        error_code: None,
        gate_passed: None,
        artifact_digest: None,
        verification_digest: None,
        issue_count: 0,
        decision: None,
        baseline_saved: None,
        run_id: None,
        stage: None,
        stage_after: None,
        task_revision: None,
        task_revision_after: None,
        method_id: None,
        method_reference: None,
        method_version: None,
        method_digest: None,
        parent_event_id: None,
        hook_invocation_hash: std::env::var("PM_STUDIO_HOOK_INVOCATION_ID")
            .ok()
            .map(|id| digest(id.as_bytes())),
        check_execution: None,
        checks: Vec::new(),
        checked_task_ids: Vec::new(),
    }
}

/// CLI 与 MCP 共用的观察边界，日志失败仅写 stderr，不把成功事务改报失败。
pub fn execute(
    root: &Path,
    name: &str,
    mut arguments: Value,
    invocation: Invocation,
) -> StudioResult<Value> {
    // 查询不产生业务调用，避免诊断自身污染本次执行证据。
    if name == "runtime_diagnostics" {
        return api::execute(root, name, arguments);
    }
    if invocation.transport == "cli"
        && arguments.get("_trace").is_none()
        && let (Ok(task), Ok(run)) = (
            std::env::var("PM_STUDIO_TASK_ID"),
            std::env::var("PM_STUDIO_RUN_ID"),
        )
        && !task.is_empty()
        && !run.is_empty()
        && let Some(object) = arguments.as_object_mut()
    {
        object.insert("_trace".into(), json!({"task_id":task,"run_id":run}));
    }
    let mut event = base(
        invocation.transport,
        invocation.client.as_deref(),
        invocation.request_id.as_deref(),
    );
    event.tool = Some(
        if api::tools()?.iter().any(|tool| tool.name == name) {
            name
        } else {
            "unknown_tool"
        }
        .into(),
    );
    let id = arguments
        .pointer("/input/id")
        .or_else(|| arguments.get("id"))
        .and_then(Value::as_str)
        .filter(|id| validate_id(id).is_ok());
    if name.starts_with("task_") {
        event.task_id = id.map(str::to_owned);
    }
    if name.starts_with("artifact_") {
        event.artifact_id = id.map(str::to_owned);
    }
    if let Ok(Some(trace)) = api::trace_context(&arguments) {
        // 调用的真实 task 目标优先；关联冲突由 API 拒绝，不能写进其他任务。
        if event.task_id.as_ref().is_none_or(|id| id == &trace.task_id) {
            event.task_id = Some(trace.task_id);
            event.run_id = Some(trace.run_id);
        }
    }
    // design_measure / design_requests 以显式 run_id 关联（不要求属于 task 的 _trace）。
    if matches!(
        name,
        "design_measure" | "design_requests" | "workbench_requests" | "doc_edit"
    ) && let Some(run_id) = arguments.get("run_id").and_then(Value::as_str)
        && validate_id(run_id).is_ok()
    {
        event.run_id = Some(run_id.to_owned());
    }
    // Hook 按逐任务读取关联；没有 run ID 时只保留任务归属，不猜测本次执行。
    if event.task_id.is_none()
        && invocation.transport == "cli"
        && std::env::var("PM_STUDIO_PURPOSE").as_deref() == Ok("hook_check")
    {
        event.task_id = std::env::var("PM_STUDIO_TASK_ID")
            .ok()
            .filter(|id| validate_id(id).is_ok());
    }
    if let Some(task) = event
        .task_id
        .as_deref()
        .and_then(|id| read_task_snapshot(root, id).ok())
    {
        event.stage = Some(task.stage);
        event.task_revision = Some(task.revision);
    }
    record(root, &event);
    let started = Instant::now();
    let result = api::execute(root, name, arguments);
    event.timestamp_ms = timestamp();
    event.duration_ms = started.elapsed().as_millis() as u64;
    if let Some(task) = event
        .task_id
        .as_deref()
        .and_then(|id| read_task_snapshot(root, id).ok())
    {
        event.stage_after = Some(task.stage);
        event.task_revision_after = Some(task.revision);
    }
    match &result {
        Ok(value) => {
            if name == "method_read" {
                event.method_id = value["method_id"]
                    .as_str()
                    .or_else(|| value.pointer("/method/id").and_then(Value::as_str))
                    .map(str::to_owned);
                event.method_reference = value["reference"].as_str().map(str::to_owned);
                event.method_version = value["version"]
                    .as_str()
                    .or_else(|| value.pointer("/method/version").and_then(Value::as_str))
                    .map(str::to_owned);
                event.method_digest = value["digest"].as_str().map(str::to_owned);
            }
            event.gate_passed = value.get("passed").and_then(Value::as_bool);
            event.issue_count = [
                "stale_inputs",
                "missing_or_failed_checks",
                "verification_issues",
            ]
            .iter()
            .filter_map(|key| value.get(key).and_then(Value::as_array))
            .map(Vec::len)
            .sum();
            event.outcome = "success".into();
            if name == "task_finish" {
                event.gate_passed = Some(true);
            }
            event.artifact_digest = value
                .pointer("/manifest/artifact_digest")
                .and_then(Value::as_str)
                .map(str::to_owned);
            event.verification_digest = value
                .pointer("/manifest/verification_digest")
                .and_then(Value::as_str)
                .map(str::to_owned);
        }
        Err(error) => {
            event.outcome = "error".into();
            event.error_code = Some(error.code.clone());
            if name == "task_finish" {
                event.gate_passed = Some(false);
            }
        }
    }
    if name == "artifact_check" {
        event.check_execution = Some(
            if result.is_ok() {
                "receipt_returned"
            } else {
                "request_rejected"
            }
            .into(),
        );
    }
    if name == "artifact_status"
        && let Ok(value) = &result
    {
        fill_gate(&mut event, value);
    }
    record(root, &event);
    // 变更回执不包含门禁状态，另记当前快照；它与回执分开，避免把保存成功当验收通过。
    if result.is_ok()
        && name == "artifact_check"
        && let Some(id) = &event.artifact_id
    {
        let snapshot = api::execute(root, "artifact_status", json!({"id":id}));
        let mut gate = base(
            invocation.transport,
            invocation.client.as_deref(),
            invocation.request_id.as_deref(),
        );
        gate.event = "gate_snapshot".into();
        gate.tool = Some("artifact_status".into());
        gate.artifact_id = Some(id.clone());
        gate.task_id = event.task_id.clone();
        gate.run_id = event.run_id.clone();
        gate.stage = event.stage_after;
        gate.task_revision = event.task_revision_after;
        gate.parent_event_id = Some(event.event_id.clone());
        match snapshot {
            Ok(value) => {
                fill_gate(&mut gate, &value);
                gate.outcome = "success".into();
                gate.gate_passed = value["passed"].as_bool();
                gate.issue_count = [
                    "stale_inputs",
                    "missing_or_failed_checks",
                    "verification_issues",
                ]
                .iter()
                .filter_map(|key| value.get(key).and_then(Value::as_array))
                .map(Vec::len)
                .sum();
                gate.artifact_digest = value
                    .pointer("/manifest/artifact_digest")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                gate.verification_digest = value
                    .pointer("/manifest/verification_digest")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
            }
            Err(error) => {
                gate.outcome = "error".into();
                gate.error_code = Some(error.code);
            }
        }
        record(root, &gate);
    }
    result
}

/// 写入经过校验的 Hook 事件。显式命令失败可见，Hook 适配器决定如何提示。
pub fn observe_hook(root: &Path, input: HookObservation) -> StudioResult<Value> {
    if validate_id(&input.invocation_id).is_err()
        || host(&input.host) == "unknown"
        || !["UserPromptSubmit", "Stop", "ExplicitCheck", "InvalidInput"]
            .contains(&input.event.as_str())
        || !["started", "success", "failed", "error", "skipped"].contains(&input.outcome.as_str())
        || !["none", "allow", "block_requested", "retry_exhausted"]
            .contains(&input.decision.as_str())
        || input.duration_ms > 300_000
        || input.issue_count > 100_000
        || input.session_id.as_ref().is_some_and(|s| s.len() > 512)
        || input
            .task_id
            .as_ref()
            .is_some_and(|s| validate_id(s).is_err())
        || input
            .run_id
            .as_ref()
            .is_some_and(|id| validate_id(id).is_err())
        || (input.run_id.is_some() && input.task_id.is_none())
        || input.checked_task_ids.len() > 128
        || input
            .checked_task_ids
            .iter()
            .any(|id| validate_id(id).is_err())
        || input.error_code.as_ref().is_some_and(|s| {
            s.len() > 64 || !s.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')
        })
    {
        return Err(StudioError::new(
            "INVALID_OBSERVATION",
            "Hook 观测字段不合法",
            "按固定元数据协议提交，不包含正文",
        ));
    }
    let mut event = base("hook", None, None);
    event.event_id = input.invocation_id;
    event.host = input.host;
    event.session_hash = input.session_id.map(|s| digest(s.as_bytes()));
    event.task_id = input.task_id;
    event.run_id = input.run_id;
    event.checked_task_ids = input.checked_task_ids;
    event.hook_invocation_hash = Some(digest(event.event_id.as_bytes()));
    event.event = input.event;
    event.outcome = input.outcome;
    event.duration_ms = input.duration_ms;
    event.error_code = input.error_code;
    event.issue_count = input.issue_count;
    event.decision = Some(input.decision);
    event.baseline_saved = Some(input.baseline_saved);
    append(root, &event)?;
    Ok(json!({"recorded":true,"event_id":event.event_id}))
}

/// 读取快照不打开会恢复事务的工作区，诊断及旁路观测不修改业务状态。
fn read_task_snapshot(root: &Path, id: &str) -> StudioResult<Task> {
    validate_id(id)?;
    let file = fs::File::open(checked_path(root, &format!(".pm-studio/runs/{id}.json"))?)?;
    if file.metadata()?.len() > 4 * 1024 * 1024 {
        return Err(StudioError::new(
            "SIZE_LIMIT",
            "任务快照超限",
            "检查项目任务文件",
        ));
    }
    let task: Task = serde_json::from_reader(file.take(4 * 1024 * 1024 + 1))?;
    if task.id != id || task.schema_version != 1 {
        return Err(StudioError::new(
            "INVALID_OBSERVATION",
            "任务快照身份或版本不符",
            "核对任务文件",
        ));
    }
    Ok(task)
}

/// 从核心的当前状态派生逐项检查，报告存在不代表满足当前验收。
fn fill_gate(event: &mut Event, value: &Value) {
    let Ok(manifest) = serde_json::from_value::<ArtifactManifest>(value["manifest"].clone()) else {
        return;
    };
    event.check_execution = Some("evaluated".into());
    event.checks = manifest
        .required_checks
        .iter()
        .map(|check| {
            let report = manifest
                .reports
                .iter()
                .find(|report| &report.check == check);
            let missing = value["missing_or_failed_checks"]
                .as_array()
                .is_none_or(|items| items.iter().any(|item| item.as_str() == Some(check)));
            CheckObservation {
                check: check.clone(),
                reported_status: report.map(|report| report.status),
                satisfied: !missing
                    && value["current"] == true
                    && value["verification_issues"]
                        .as_array()
                        .is_some_and(Vec::is_empty),
            }
        })
        .collect();
}

fn record(root: &Path, event: &Event) {
    // 项目初始化前没有合法日志根；初始化成功后的结果仍会被记录。
    if !root.join(".pm-studio/project.json").exists() {
        return;
    }
    if let Err(error) = append(root, event) {
        eprintln!("PM_STUDIO_OBSERVATION_FAILED: {}", error.code);
    }
}

fn append(root: &Path, event: &Event) -> StudioResult<()> {
    let directory = checked_path(root, DIRECTORY)?;
    fs::create_dir_all(&directory)?;
    let lock_path = checked_path(root, &format!("{DIRECTORY}/events.lock"))?;
    let mut options = OpenOptions::new();
    options.create(true).read(true).write(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let lock = options.open(lock_path)?;
    let started = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) if started.elapsed().as_millis() < 500 => {
                std::thread::sleep(std::time::Duration::from_millis(5))
            }
            Err(_) => {
                return Err(StudioError::new(
                    "OBSERVATION_BUSY",
                    "观测日志繁忙",
                    "稍后查看 diagnostics",
                ));
            }
        }
    }
    let result = (|| -> StudioResult<()> {
        let file = checked_path(root, &format!("{DIRECTORY}/events.jsonl"))?;
        let mut bytes = serde_json::to_vec(event)?;
        bytes.push(b'\n');
        if bytes.len() as u64 > MAX_EVENT_BYTES {
            return Err(StudioError::new(
                "SIZE_LIMIT",
                "观测事件超限",
                "仅记录固定元数据",
            ));
        }
        if fs::metadata(&file).map(|m| m.len()).unwrap_or(0) + bytes.len() as u64 > MAX_LOG_BYTES {
            let previous = checked_path(root, &format!("{DIRECTORY}/events.1.jsonl"))?;
            let oldest = checked_path(root, &format!("{DIRECTORY}/events.2.jsonl"))?;
            if oldest.exists() {
                fs::remove_file(&oldest)?;
            }
            if previous.exists() {
                fs::rename(&previous, &oldest)?;
            }
            fs::rename(&file, &previous)?;
        }
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(file)?.write_all(&bytes)?;
        Ok(())
    })();
    let _ = lock.unlock();
    result
}

/// 只读汇总保留窗口内的观测。未知状态不推断为通过，不修改安装回执。
pub fn diagnostics(root: &Path) -> StudioResult<Value> {
    diagnostics_for(root, DiagnosticsInput::default())
}

/// 从同一日志派生任务时间线；当前任务声明与单次执行的观测保持独立。
pub fn diagnostics_for(root: &Path, query: DiagnosticsInput) -> StudioResult<Value> {
    if let Some(id) = &query.task_id {
        validate_id(id)?;
    }
    if let Some(id) = &query.run_id {
        validate_id(id)?;
    }
    if query.run_id.is_some() && query.task_id.is_none() {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "单次执行查询缺少 task_id",
            "同时指定任务与 run_id",
        ));
    }
    let task_state = query.task_id.as_deref().map(|id| match read_task_snapshot(root, id) {
        Ok(task) => {
            let stages: Vec<Value> = task.results.into_iter().map(|(stage, result)| json!({"stage":stage,"origin":"task_record","activity_origin":"model_declared","summary":result.summary,"source_refs":result.source_refs,"evidence":result.evidence,"activities":result.activities,"unresolved":result.unresolved})).collect();
            json!({"scope":"current_task_across_runs","id":task.id,"status":task.status,"stage":task.stage,"revision":task.revision,"stage_reports":stages})
        }
        Err(error) => json!({"scope":"current_task_across_runs","id":id,"status":"unavailable","error_code":error.code}),
    });
    let config_file = fs::File::open(checked_path(root, ".pm-studio/project.json")?)?;
    let config: crate::workspace::ProjectConfig =
        serde_json::from_reader(config_file.take(4 * 1024 * 1024 + 1))?;
    let mut counts = BTreeMap::<String, usize>::new();
    let mut last_hooks = BTreeMap::<String, Value>::new();
    let mut errors = BTreeMap::<String, usize>::new();
    let mut latest_calls = BTreeMap::<String, Value>::new();
    let mut latest_gates = BTreeMap::<String, Value>::new();
    let mut malformed = 0usize;
    let mut pending = BTreeMap::new();
    let mut total = 0;
    let mut timeline = VecDeque::new();
    let mut timeline_count = 0;
    let mut uncorrelated = VecDeque::new();
    let mut uncorrelated_count = 0;
    let mut runs = BTreeMap::<String, RunSummary>::new();
    let mut rotated = false;
    let mut first_timestamp = None;
    let mut last_timestamp = None;
    let mut completed_without_start = 0usize;
    for name in ["events.2.jsonl", "events.1.jsonl", "events.jsonl"] {
        let path = checked_path(root, &format!("{DIRECTORY}/{name}"))?;
        if !path.exists() {
            continue;
        }
        rotated |= name != "events.jsonl";
        let file = fs::File::open(path)?;
        if file.metadata()?.len() > MAX_LOG_BYTES + MAX_EVENT_BYTES {
            return Err(StudioError::new(
                "SIZE_LIMIT",
                "观测日志超限",
                "检查日志文件",
            ));
        }
        for line in BufReader::new(file.take(MAX_LOG_BYTES + MAX_EVENT_BYTES)).lines() {
            let event: Event = match serde_json::from_str(&line?) {
                Ok(v) => v,
                Err(_) => {
                    malformed += 1;
                    continue;
                }
            };
            if ![1, 2].contains(&event.schema_version) {
                malformed += 1;
                continue;
            }
            first_timestamp = Some(
                first_timestamp
                    .map_or(event.timestamp_ms, |time: u64| time.min(event.timestamp_ms)),
            );
            last_timestamp = Some(
                last_timestamp.map_or(event.timestamp_ms, |time: u64| time.max(event.timestamp_ms)),
            );
            if query.task_id.as_ref().is_some_and(|id| {
                event.task_id.as_ref() != Some(id) && !event.checked_task_ids.contains(id)
            }) {
                continue;
            }
            if query
                .run_id
                .as_ref()
                .is_some_and(|id| event.run_id.as_ref() != Some(id))
            {
                if event.run_id.is_none() {
                    uncorrelated_count += 1;
                    uncorrelated.push_back(serde_json::to_value(&event)?);
                    if uncorrelated.len() > 64 {
                        uncorrelated.pop_front();
                    }
                }
                continue;
            }
            total += 1;
            timeline_count += 1;
            timeline.push_back(serde_json::to_value(&event)?);
            if timeline.len() > 256 {
                timeline.pop_front();
            }
            if let (Some(task), Some(run)) = (&event.task_id, &event.run_id) {
                let key = format!("{task}:{run}:{}", event.purpose);
                let summary = runs.entry(key).or_insert_with(|| RunSummary {
                    task_id: task.clone(),
                    run_id: run.clone(),
                    purpose: event.purpose.clone(),
                    ..RunSummary::default()
                });
                summary.first_timestamp_ms = Some(
                    summary
                        .first_timestamp_ms
                        .map_or(event.timestamp_ms, |time| time.min(event.timestamp_ms)),
                );
                summary.last_timestamp_ms = Some(
                    summary
                        .last_timestamp_ms
                        .map_or(event.timestamp_ms, |time| time.max(event.timestamp_ms)),
                );
                if let Some(stage) = event.stage {
                    summary.stages.insert(
                        serde_json::to_value(stage)?
                            .as_str()
                            .unwrap_or("unknown")
                            .into(),
                    );
                }
                if let Some(method) = &event.method_id {
                    summary.methods.insert(format!(
                        "{}:{}",
                        method,
                        event.method_reference.as_deref().unwrap_or("body")
                    ));
                }
                if event.outcome != "started" && event.event != "gate_snapshot" {
                    *summary
                        .calls
                        .entry(format!(
                            "{}:{}:{}",
                            event.transport,
                            event.tool.as_deref().unwrap_or(&event.event),
                            event.outcome
                        ))
                        .or_default() += 1;
                }
            }
            if event.outcome == "started" {
                pending.insert(event.event_id.clone(), event.timestamp_ms);
                continue;
            }
            if pending.remove(&event.event_id).is_none() && event.event != "gate_snapshot" {
                completed_without_start += 1;
            }
            if event.event != "gate_snapshot" {
                *counts
                    .entry(format!(
                        "{}:{}:{}",
                        event.purpose, event.transport, event.outcome
                    ))
                    .or_default() += 1;
            }
            if let Some(code) = &event.error_code {
                *errors.entry(code.clone()).or_default() += 1;
            }
            if event.gate_passed.is_some()
                || event.event == "gate_snapshot"
                || event.tool.as_deref() == Some("artifact_status")
            {
                let key = if let Some(id) = &event.artifact_id {
                    format!("{}:{}", event.purpose, id)
                } else {
                    format!(
                        "{}:task:{}",
                        event.purpose,
                        event.task_id.as_deref().unwrap_or("unknown")
                    )
                };
                latest_gates.insert(key, serde_json::to_value(&event)?);
            }
            if event.transport == "hook" {
                last_hooks.insert(
                    format!("{}:{}:{}", event.purpose, event.host, event.event),
                    serde_json::to_value(&event)?,
                );
            } else if event.event == "tool_call" {
                latest_calls.insert(
                    format!("{}:{}", event.purpose, event.transport),
                    serde_json::to_value(&event)?,
                );
            }
        }
    }
    Ok(
        json!({"schema_version":2,"runtime_version":env!("CARGO_PKG_VERSION"),"project_id":config.id,"query":query,"events":total,
        "counts":counts,"errors":errors,"latest_calls":latest_calls,"latest_hooks":last_hooks,"latest_gates":latest_gates,
        "unfinished_calls":pending.len(),"malformed_lines":malformed,"host_enforcement":"not_verified",
        "scope":"retained_log_window","limits":{"file_bytes":MAX_LOG_BYTES,"files":3},
        "timeline":timeline,"timeline_truncated":timeline_count > 256,"runs":runs,"task_state":task_state,
        "uncorrelated_task_events":uncorrelated,"uncorrelated_task_event_count":uncorrelated_count,"uncorrelated_truncated":uncorrelated_count > 64,
        "retention":{"rotated_files_present":rotated,"first_timestamp_ms":first_timestamp,"last_timestamp_ms":last_timestamp,"history_complete":false,"completed_without_start":completed_without_start},
        "evidence_boundary":{"studio_calls":"locally_observed","external_tools":"model_declared_not_independently_observed","missing_events":"not_observed_not_proof_of_nonexecution","hook_run_link":"explicit_only"},
        "identity":"host_and_session_are_declared_not_authorization","installation_receipt":".pm-studio/setup.json"}),
    )
}

#[derive(Default, Serialize)]
struct RunSummary {
    task_id: String,
    run_id: String,
    purpose: String,
    first_timestamp_ms: Option<u64>,
    last_timestamp_ms: Option<u64>,
    stages: BTreeSet<String>,
    methods: BTreeSet<String>,
    calls: BTreeMap<String, usize>,
}
