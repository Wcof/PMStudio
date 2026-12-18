//! M7 设计工作台。设计快照供宿主接续，交付只依赖静态文件集合。
use crate::{
    contracts::{StudioError, StudioResult},
    workspace::{Workspace, checked_path},
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const MANIFEST: &str = include_str!("canvas/manifest.json");
const CATALOG: &str = include_str!("canvas/catalog.mjs");
const STUDIO_ASSETS: &str = include_str!(concat!(env!("OUT_DIR"), "/studio.json"));

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActorInput {
    /// Agent 稳定标识（多 Agent 并行时用于区分不同光标和配色）。
    pub id: Option<String>,
    /// 显示在画布光标胶囊上的 Agent 名称，最多 40 个字符。
    pub name: Option<String>,
    /// 可选自定义 HEX 颜色（#RRGGBB）；省略时按 id 从 8 色协作者色板自动分配。
    pub color: Option<String>,
    /// 可选当前动作说明，覆盖默认状态文案，最多 120 个字符。
    pub label: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GenerationAction {
    Navigate,
    Inspect,
    Create,
    EditText,
    EditStyle,
    Layout,
    Delete,
    Update,
}

impl GenerationAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Navigate => "navigate",
            Self::Inspect => "inspect",
            Self::Create => "create",
            Self::EditText => "edit_text",
            Self::EditStyle => "edit_style",
            Self::Layout => "layout",
            Self::Delete => "delete",
            Self::Update => "update",
        }
    }

    fn parse_str(value: &str) -> Self {
        match value {
            "navigate" => Self::Navigate,
            "inspect" => Self::Inspect,
            "create" => Self::Create,
            "edit_text" => Self::EditText,
            "edit_style" => Self::EditStyle,
            "layout" => Self::Layout,
            "delete" => Self::Delete,
            _ => Self::Update,
        }
    }

    fn default_label(self) -> &'static str {
        match self {
            Self::Navigate => "切换画板",
            Self::Inspect => "正在查看",
            Self::Create => "正在绘制",
            Self::EditText => "正在修改文案",
            Self::EditStyle => "正在调整样式",
            Self::Layout => "正在调整布局",
            Self::Delete => "正在移除元素",
            Self::Update => "正在更新",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GhostBoardHint {
    /// 预告新画板的标题，供总览显示幽灵占位画板。
    pub title: Option<String>,
    /// 预告新画板的尺寸 [宽, 高]，默认 [1920, 1080]。
    pub size: Option<[u32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GhostBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesignInput {
    /// 项目根下的独立原型相对目录，使用 / 分隔。
    pub directory: String,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesignReadInput {
    pub directory: String,
    pub file: String,
    pub query: Option<String>,
    pub cursor: Option<usize>,
    pub limit: Option<usize>,
    /// 按 CSS 选择器限定读取子树。
    pub selector: Option<String>,
    /// 按元素 id 限定读取子树。
    pub id: Option<String>,
    /// 按 data-trace-ref 或 data-pm-id 限定读取子树。
    #[serde(rename = "ref")]
    pub trace_ref: Option<String>,
    /// 限制返回的最大嵌套层级（0 表示仅目标自身）。
    pub max_depth: Option<usize>,
    /// 是否附带节点精简 outer_html 片段。
    pub include_html: Option<bool>,
    /// 可选 Agent 身份；提供时会在画布短暂显示「正在查看」光标。
    pub actor: Option<ActorInput>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesignEditInput {
    pub directory: String,
    /// 画布事务版本，当前为 1。
    pub schema_version: u32,
    /// 全局修订号（默认全局校验模式必填；scope = "file" 时可省略）。
    #[serde(default)]
    pub revision: Option<u64>,
    /// 全局原稿指纹（默认全局校验模式必填；scope = "file" 时可省略）。
    #[serde(default)]
    pub fingerprint: Option<String>,
    /// 并发校验粒度："global"（默认）或 "file"（仅校验 file_hashes 指定目标文件，支持多 Agent 跨文件并发与 canvas.json 条目合并）。
    #[serde(default)]
    pub scope: Option<String>,
    /// scope = "file" 时校验的目标文件 SHA-256 摘要表。
    #[serde(default)]
    pub file_hashes: Option<BTreeMap<String, String>>,
    /// 可选轮次检查点标识（同轮多次调用复用同一 group_id，支持整轮原子撤回）。
    #[serde(default)]
    pub group_id: Option<String>,
    /// 用户明确授权修改已锁定元素时设为 true；默认 false 启用锁定协议护栏拦截。
    #[serde(default)]
    pub force_locked: Option<bool>,
    /// 与画布 save 共用的单次或批量动作（edit/insert/delete/duplicate/override/deleteOverride/color/editToken/editRule/deleteRule/syncComponent/reorder/reparent/group/ungroup/addBoard/updateBoard/deleteBoard/batch/layout/reset/undo/redo/undoGroup/restore/note/resolve）。
    pub change: Value,
    /// 可选 Agent 身份；编辑落盘后自动在画布驱动该 Agent 光标与落盘 Diff Flash。
    pub actor: Option<ActorInput>,
}

/// 只运行程序随包模块，AI 与浏览器复用同一个原稿查询和事务所有者。
pub(crate) fn interact(root: &Path, input: Value, write: bool) -> StudioResult<Value> {
    let root = root.canonicalize()?;
    let directory = input["directory"].as_str().unwrap_or("");
    check_directory(&root, directory)?;
    if write && input["schema_version"] != 1 {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "不支持的画布事务版本",
            "使用 schema_version 1",
        ));
    }
    if write {
        if let Some(scope) = input.get("scope").and_then(Value::as_str)
            && !matches!(scope, "global" | "file")
        {
            return Err(StudioError::new(
                "INVALID_INPUT",
                "无效的并发范围 scope",
                "使用 global 或 file",
            ));
        }
        let is_file_scope = input.get("scope").and_then(Value::as_str) == Some("file");
        if !is_file_scope
            && (input.get("revision").and_then(Value::as_u64).is_none()
                || input
                    .get("fingerprint")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty))
        {
            return Err(StudioError::new(
                "INVALID_INPUT",
                "全局模式需要提供 revision 与 fingerprint",
                "传 revision/fingerprint 或使用 scope:\"file\" 搭配 file_hashes",
            ));
        }
        if let Some(gid) = input.get("group_id").and_then(Value::as_str) {
            crate::contracts::validate_id(gid)?;
        }
    }
    let actor: Option<ActorInput> = if input.get("actor").is_some() && !input["actor"].is_null() {
        let parsed: ActorInput =
            serde_json::from_value(input["actor"].clone()).map_err(|error| {
                StudioError::new("INVALID_INPUT", error.to_string(), "检查 actor 字段")
            })?;
        validate_actor(&parsed)?;
        Some(parsed)
    } else {
        None
    };

    let mut child = Command::new("node")
        .args([
            "--input-type=module",
            "--eval",
            r#"
          import fs from 'node:fs';
          const { assets, input, root, write } = JSON.parse(fs.readFileSync(0, 'utf8'));
          process.argv[1] = 'pm-studio-snapshot';
          process.argv[2] = assets['canvas/manifest.json'];
          const urls = new Map();
          function module(name) {
            if (urls.has(name)) return urls.get(name);
            const code = assets['canvas/' + name].replace(/(['"])\.\/([a-z-]+\.mjs)\1/g, (_, quote, dependency) => quote + module(dependency) + quote);
            const url = 'data:text/javascript;base64,' + Buffer.from(code).toString('base64');
            urls.set(name, url);
            return url;
          }
          try {
            const { openProject } = await import(module('project.mjs'));
            const project = openProject(root, input.directory);
            const change = input.change;
            const forbidden = ['revision','fingerprint','autosave','owner','_browser_unlock','_lock_budget_ms','force_locked'];
            if (write && (!change || typeof change !== 'object' || Array.isArray(change) || forbidden.some(key => Object.hasOwn(change,key)))) throw Error('无效的编辑动作');
            const allowed = ['edit','override','insert','delete','deleteOverride','duplicate','color','editToken','editRule','deleteRule','syncComponent','reorder','reparent','group','ungroup','undo','redo','undoGroup','restore','layout','reset','note','resolve','addBoard','updateBoard','deleteBoard','batch'];
            if (write && !allowed.includes(change.action)) throw Error('不支持的画布操作');
            const result = write ? project.save({
                ...change,
                owner: 'ai',
                ...(input.actor == null ? {} : { actor: input.actor }),
                ...(input.revision == null ? {} : { revision: input.revision }),
                ...(input.fingerprint == null ? {} : { fingerprint: input.fingerprint }),
                ...(input.scope == null ? {} : { scope: input.scope }),
                ...(input.file_hashes == null ? {} : { file_hashes: input.file_hashes }),
                ...(input.group_id == null ? {} : { group_id: input.group_id }),
                ...(input.force_locked === true ? { force_locked: true } : {}),
              })
              : project.elements({
                  file: input.file,
                  ...(input.query == null ? {} : { query: input.query }),
                  ...(input.cursor == null ? {} : { cursor: input.cursor }),
                  ...(input.limit == null ? {} : { limit: input.limit }),
                  ...(input.selector == null ? {} : { selector: input.selector }),
                  ...(input.id == null ? {} : { id: input.id }),
                  ...(input.ref == null ? {} : { ref: input.ref }),
                  ...(input.max_depth == null ? {} : { max_depth: input.max_depth }),
                  ...(input.include_html == null ? {} : { include_html: input.include_html }),
                });
            process.stdout.write(JSON.stringify(result));
          } catch (error) { console.error(error.message); process.exitCode = 1; }
        "#,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(node_error)?;
    let payload = serde_json::json!({
        "assets": serde_json::from_str::<Value>(STUDIO_ASSETS)?,
        "input": input,
        "root": root,
        "write": write
    });
    let bytes = serde_json::to_vec(&payload)?;
    child
        .stdin
        .take()
        .ok_or_else(|| StudioError::new("CANVAS_RUNTIME", "无法打开画布输入", "重试"))?
        .write_all(&bytes)?;
    let output = child.wait_with_output().map_err(node_error)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let code = [
            "WORKSPACE_BUSY",
            "EDIT_CONFLICT",
            "UNDO_CONFLICT",
            "ELEMENT_LOCKED",
            "GROUP_OWNERSHIP_MISMATCH",
        ]
        .into_iter()
        .find(|prefix| stderr.starts_with(&format!("{prefix}：")))
        .unwrap_or("DESIGN_CONFLICT");
        return Err(StudioError::new(
            code,
            stderr,
            "重新读取 design_read 或核对锁定与并发状态后再编辑",
        ));
    }
    let result: Value = serde_json::from_slice(&output.stdout)?;

    // 隐式光标联动：CRUD 完成后自动写入短期活动标记，不阻断已完成业务写入。
    if write {
        emit_implicit_edit_presence(&root, directory, actor.as_ref(), &result);
    } else if let Some(ref read_actor) = actor {
        emit_implicit_read_presence(&root, directory, read_actor, &input);
    }
    Ok(result)
}

fn sanitize_actor_id(actor: Option<&ActorInput>) -> String {
    let raw = actor
        .and_then(|a| a.id.as_deref().or(a.name.as_deref()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("agent-crud");
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(48)
        .collect();
    if cleaned.trim_matches('-').is_empty() {
        "agent-crud".into()
    } else {
        cleaned
    }
}

fn emit_implicit_edit_presence(
    root: &Path,
    directory: &str,
    actor: Option<&ActorInput>,
    result: &Value,
) {
    let Some(affected) = result.get("affected").and_then(Value::as_object) else {
        return;
    };
    let files: Vec<String> = affected
        .get("files")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if files.is_empty() {
        return;
    }
    let action_str = affected
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("update");
    let action = GenerationAction::parse_str(action_str);
    let mut targets = Vec::new();
    if let Some(arr) = affected.get("targets").and_then(Value::as_array) {
        for item in arr.iter().take(16) {
            let Some(file) = item.get("file").and_then(Value::as_str) else {
                continue;
            };
            if !files.iter().any(|f| f == file) {
                continue;
            }
            if let Some(selector) = item.get("selector").and_then(Value::as_str) {
                targets.push(GenerationTarget {
                    file: file.to_owned(),
                    offset: None,
                    selector: Some(selector.to_owned()),
                    path: None,
                });
            } else if let Some(offset) = item.get("offset").and_then(Value::as_u64) {
                targets.push(GenerationTarget {
                    file: file.to_owned(),
                    offset: Some(offset as usize),
                    selector: None,
                    path: None,
                });
            }
        }
    }
    let run_id = sanitize_actor_id(actor);
    let resolved_actor = ActorInput {
        id: Some(
            actor
                .and_then(|a| a.id.clone())
                .unwrap_or_else(|| run_id.clone()),
        ),
        name: Some(
            actor
                .and_then(|a| a.name.clone())
                .unwrap_or_else(|| "AI Agent".into()),
        ),
        color: actor.and_then(|a| a.color.clone()),
        label: actor.and_then(|a| a.label.clone()),
    };
    let label = resolved_actor
        .label
        .clone()
        .unwrap_or_else(|| action.default_label().into());
    let _ = write_generation_marker(
        root,
        GenerationInput {
            directory: directory.to_owned(),
            run_id,
            phase: GenerationPhase::Update,
            files,
            targets,
            label: Some(label),
            actor: Some(resolved_actor),
            action: Some(action),
            board: None,
            bounds: None,
            committed: Some(true),
        },
        Some(12_000),
    );
}

fn emit_implicit_read_presence(root: &Path, directory: &str, actor: &ActorInput, input: &Value) {
    let Some(file) = input.get("file").and_then(Value::as_str) else {
        return;
    };
    let mut targets = Vec::new();
    if let Some(selector) = input.get("selector").and_then(Value::as_str) {
        targets.push(GenerationTarget {
            file: file.to_owned(),
            offset: None,
            selector: Some(selector.to_owned()),
            path: None,
        });
    } else if let Some(id) = input.get("id").and_then(Value::as_str) {
        targets.push(GenerationTarget {
            file: file.to_owned(),
            offset: None,
            selector: Some(format!("#{}", id.trim_start_matches('#'))),
            path: None,
        });
    }
    let run_id = sanitize_actor_id(Some(actor));
    let label = actor
        .label
        .clone()
        .unwrap_or_else(|| GenerationAction::Inspect.default_label().into());
    let _ = write_generation_marker(
        root,
        GenerationInput {
            directory: directory.to_owned(),
            run_id,
            phase: GenerationPhase::Update,
            files: vec![file.to_owned()],
            targets,
            label: Some(label),
            actor: Some(actor.clone()),
            action: Some(GenerationAction::Inspect),
            board: None,
            bounds: None,
            committed: Some(false),
        },
        Some(5_000),
    );
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GenerationPhase {
    Begin,
    Update,
    End,
    Cancel,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationTarget {
    pub file: String,
    pub offset: Option<usize>,
    pub selector: Option<String>,
    pub path: Option<Vec<usize>>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationInput {
    /// 项目内独立原型目录。
    pub directory: String,
    /// 本次绘制的唯一运行标识。
    pub run_id: String,
    /// 仅在实际写入期间报告；结束或失败必须发送终态。
    pub phase: GenerationPhase,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub targets: Vec<GenerationTarget>,
    pub label: Option<String>,
    /// 可选多 Agent 光标身份（id/name/color）。
    #[serde(default)]
    pub actor: Option<ActorInput>,
    /// 可选语义动作意图，用于画布呈现对应光标态与微交互。
    #[serde(default)]
    pub action: Option<GenerationAction>,
    /// 可选预告画板信息（begin 阶段预告尚未落盘的新 HTML 时用于渲染幽灵占位画板）。
    #[serde(default)]
    pub board: Option<GhostBoardHint>,
    /// 可选绘制框坐标（create 阶段用于渲染幽灵绘制框）。
    #[serde(default)]
    pub bounds: Option<GhostBounds>,
    /// 是否刚完成落盘提交（前端用于触发 Diff Flash 与点击波纹）。
    #[serde(default)]
    pub committed: Option<bool>,
}

fn validate_actor(actor: &ActorInput) -> StudioResult<()> {
    if let Some(id) = actor.id.as_deref()
        && (id.trim().is_empty() || id.chars().count() > 64 || id.chars().any(char::is_control))
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "actor.id 无效",
            "使用 1 至 64 个普通字符",
        ));
    }
    if let Some(name) = actor.name.as_deref()
        && (name.trim().is_empty()
            || name.chars().count() > 40
            || name.chars().any(char::is_control))
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "actor.name 无效",
            "使用 1 至 40 个普通字符",
        ));
    }
    if let Some(color) = actor.color.as_deref() {
        let bytes = color.as_bytes();
        let ok =
            bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit);
        if !ok {
            return Err(StudioError::new(
                "INVALID_INPUT",
                "actor.color 无效",
                "使用六位十六进制颜色如 #2F6BFF",
            ));
        }
    }
    if let Some(label) = actor.label.as_deref()
        && (label.trim().is_empty()
            || label.chars().count() > 120
            || label.chars().any(char::is_control))
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "actor.label 无效",
            "使用 1 至 120 个普通字符",
        ));
    }
    Ok(())
}

fn check_directory(root: &Path, directory: &str) -> StudioResult<()> {
    if directory.contains(['\\', ':'])
        || directory
            .split('/')
            .any(|part| part.is_empty() || part.starts_with('.') || part == "node_modules")
        || !checked_path(root, directory)?.is_dir()
    {
        return Err(StudioError::new(
            "PATH_REJECTED",
            "找不到可用的原型目录",
            "选择项目内独立的原型相对目录",
        ));
    }
    Ok(())
}

/// 从编译时固定的只读目录实现读取画板与反馈。避免 MCP 查询执行项目里的脚本。
pub(crate) fn snapshot(root: &Path, input: DesignInput) -> StudioResult<Value> {
    let root = root.canonicalize()?;
    check_directory(&root, &input.directory)?;
    let script = format!(
        "{CATALOG}\n{}",
        r#"
        try {
          process.stdout.write(JSON.stringify(designSnapshot(process.argv[3], process.argv[4])));
        } catch (error) {
          console.error(error instanceof SyntaxError ? '请检查 canvas.json 的格式' : error.message);
          process.exitCode = 1;
        }"#
    );
    let output = Command::new("node")
        .args([
            "--input-type=module",
            "--eval",
            &script,
            "--",
            "pm-studio-snapshot",
            MANIFEST,
        ])
        .arg(root)
        .arg(input.directory)
        .output()
        .map_err(node_error)?;
    if !output.status.success() {
        return Err(StudioError::new(
            "DESIGN_UNAVAILABLE",
            String::from_utf8_lossy(&output.stderr).trim(),
            "核对原型目录、画布清单与本地工作区版本",
        ));
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// 保存短期的单次绘制状态，供对应本机画布通过 SSE / 轮询显示。
pub(crate) fn generation(root: &Path, input: GenerationInput) -> StudioResult<Value> {
    let root = root.canonicalize()?;
    let directory = input.directory.clone();
    let run_id = input.run_id.clone();
    let value = write_generation_marker(&root, input, None)?;
    renew_canvas_request_lease(&root, &directory, &run_id);
    Ok(value)
}

/// 同 run_id 的 design_generation 调用自动续期已认领画布指令的 5 分钟租约。
/// 复用 project.mjs 的 requests 锁内操作（renewByRun），不越过 requests.lock 写文件。
fn renew_canvas_request_lease(root: &Path, directory: &str, run_id: &str) {
    let path = root.join(format!(
        ".pm-studio/canvas/{}/requests.json",
        &crate::contracts::digest(directory.as_bytes())[..20]
    ));
    if !path.is_file() {
        return;
    }
    let _ = design_requests(
        root,
        DesignRequestsInput {
            directory: directory.to_owned(),
            action: Some("renewByRun".to_owned()),
            id: None,
            status: None,
            actor: None,
            run_id: Some(run_id.to_owned()),
            group_id: None,
            note: None,
            reason: None,
            file: None,
            board_id: None,
            prompt: None,
            snippet: None,
            targets: None,
        },
    );
}

fn write_generation_marker(
    root: &Path,
    input: GenerationInput,
    ttl_override: Option<u64>,
) -> StudioResult<Value> {
    check_directory(root, &input.directory)?;
    crate::contracts::validate_id(&input.run_id)?;
    if let Some(ref actor) = input.actor {
        validate_actor(actor)?;
    }
    if let Some(ref board) = input.board {
        if let Some(ref title) = board.title
            && (title.trim().is_empty()
                || title.chars().count() > 120
                || title.chars().any(char::is_control))
        {
            return Err(StudioError::new(
                "INVALID_INPUT",
                "预告画板标题无效",
                "使用 1 至 120 个普通字符",
            ));
        }
        if let Some([w, h]) = board.size
            && (!(100..=8000).contains(&w) || !(100..=8000).contains(&h))
        {
            return Err(StudioError::new(
                "INVALID_INPUT",
                "预告画板尺寸无效",
                "宽和高须在 100 至 8000 之间",
            ));
        }
    }
    if let Some(ref bounds) = input.bounds
        && (!bounds.x.is_finite()
            || !bounds.y.is_finite()
            || !bounds.width.is_finite()
            || !bounds.height.is_finite()
            || bounds.width < 1.0
            || bounds.height < 1.0
            || bounds.width > 16000.0
            || bounds.height > 16000.0)
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "绘制框尺寸无效",
            "检查 bounds 的 x/y/width/height",
        ));
    }
    if input.files.len() > 64 || input.targets.len() > 64 {
        return Err(StudioError::new(
            "SIZE_LIMIT",
            "绘制目标超过 64 项",
            "拆分本次画布更新",
        ));
    }
    if matches!(
        input.phase,
        GenerationPhase::Begin | GenerationPhase::Update
    ) && input.files.is_empty()
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "绘制中需要指定文件",
            "提供本次绘制涉及的画布文件",
        ));
    }
    for file in &input.files {
        validate_generation_file(root, &input.directory, file)?;
    }
    for target in &input.targets {
        validate_generation_file(root, &input.directory, &target.file)?;
        let selectors = usize::from(target.offset.is_some())
            + usize::from(target.selector.is_some())
            + usize::from(target.path.is_some());
        if !Path::new(&target.file)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
            || !input.files.contains(&target.file)
            || selectors != 1
            || target.offset.is_some_and(|offset| offset > 3 * 1024 * 1024)
            || target.selector.as_ref().is_some_and(|selector| {
                selector.is_empty()
                    || selector.len() > 512
                    || selector.chars().any(char::is_control)
            })
            || target.path.as_ref().is_some_and(|path| {
                path.is_empty() || path.len() > 64 || path.iter().any(|index| *index > 10_000)
            })
        {
            return Err(StudioError::new(
                "INVALID_INPUT",
                "绘制元素定位无效",
                "检查文件与元素定位方式",
            ));
        }
    }
    if input.label.as_ref().is_some_and(|label| {
        label.trim().is_empty()
            || label.chars().count() > 120
            || label.chars().any(char::is_control)
    }) {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "绘制标签无效",
            "使用 1 至 120 个普通字符",
        ));
    }

    let directory_hash = crate::contracts::digest(input.directory.as_bytes());
    let run_hash = crate::contracts::digest(input.run_id.as_bytes());
    let relative = format!(".pm-studio/canvas/{}/generation", &directory_hash[..20]);
    let folder = checked_path(root, &relative)?;
    fs::create_dir_all(&folder)?;
    let folder = checked_path(root, &relative)?;
    // 独立活动锁不触发业务事务恢复，也不改变项目修订。
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(checked_path(root, &format!("{relative}/writing.lock"))?)?;
    lock.try_lock()
        .map_err(|_| StudioError::new("WORKSPACE_BUSY", "绘制状态正在更新", "稍后重试本批状态"))?;
    let mut now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    for entry in fs::read_dir(&folder)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !entry.file_type()?.is_file()
            || name.len() != 69
            || !name.ends_with(".json")
            || !name.as_bytes()[..64].iter().all(u8::is_ascii_hexdigit)
        {
            continue;
        }
        let expired = (entry.metadata()?.len() <= 256 * 1024)
            .then(|| fs::read(&path).ok())
            .flatten()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|value| {
                let at = value.get("at")?.as_u64()? as u128;
                let terminal = matches!(value.get("phase")?.as_str()?, "end" | "cancel");
                let ttl = value
                    .get("ttl_ms")
                    .and_then(Value::as_u64)
                    .map(u128::from)
                    .unwrap_or(if terminal { 4000 } else { 60_000 });
                Some(now.saturating_sub(at) > ttl)
            })
            .unwrap_or(true);
        if expired {
            fs::remove_file(path)?;
        }
    }
    let mut active = 0;
    for entry in fs::read_dir(&folder)? {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && entry.path().extension().and_then(|ext| ext.to_str()) == Some("json")
        {
            active += 1;
        }
    }
    let relative_file = format!("{relative}/{run_hash}.json");
    let target = checked_path(root, &relative_file)?;
    if !target.exists() && active >= 8 {
        return Err(StudioError::new(
            "GENERATION_LIMIT",
            "同时绘制的运行已达 8 个",
            "等待已有画布绘制结束",
        ));
    }
    let phase = match input.phase {
        GenerationPhase::Begin => "begin",
        GenerationPhase::Update => "update",
        GenerationPhase::End => "end",
        GenerationPhase::Cancel => "cancel",
    };
    let previous = if target.exists() && fs::metadata(&target)?.len() <= 256 * 1024 {
        serde_json::from_slice::<Value>(&fs::read(&target)?).ok()
    } else {
        None
    };
    if let Some(at) = previous.as_ref().and_then(|value| value["at"].as_u64()) {
        now = now.max(u128::from(at.saturating_add(1)));
    }
    let files = if input.files.is_empty() {
        previous
            .as_ref()
            .and_then(|value| serde_json::from_value::<Vec<String>>(value["files"].clone()).ok())
            .unwrap_or_default()
    } else {
        input.files
    };
    for file in &files {
        validate_generation_file(root, &input.directory, file)?;
    }
    let action_value = input.action.map(GenerationAction::as_str).unwrap_or(
        if matches!(input.phase, GenerationPhase::Begin) {
            "create"
        } else {
            "update"
        },
    );
    let actor_obj = if let Some(ref a) = input.actor {
        serde_json::json!({
            "id": a.id.clone().unwrap_or_else(|| input.run_id.clone()),
            "name": a.name.clone().unwrap_or_else(|| input.run_id.clone()),
            "color": a.color,
        })
    } else if let Some(prev_actor) = previous.as_ref().and_then(|v| v.get("actor")).cloned() {
        prev_actor
    } else {
        serde_json::json!({
            "id": input.run_id,
            "name": input.run_id,
        })
    };
    let default_label = input
        .actor
        .as_ref()
        .and_then(|a| a.label.clone())
        .or_else(|| input.action.map(|a| a.default_label().to_owned()))
        .unwrap_or_else(|| "AI 正在绘制".into());
    let mut marker = serde_json::json!({
        "schema_version": 1,
        "run_id": input.run_id,
        "phase": phase,
        "action": action_value,
        "actor": actor_obj,
        "files": files,
        "targets": input.targets,
        "label": input.label.unwrap_or(default_label),
        "committed": input.committed.unwrap_or(false),
        "at": now,
    });
    if let Some(board) = input.board {
        marker["board"] = serde_json::to_value(board)?;
    }
    if let Some(bounds) = input.bounds {
        marker["bounds"] = serde_json::to_value(bounds)?;
    }
    if let Some(ttl) = ttl_override {
        marker["ttl_ms"] = serde_json::json!(ttl);
    }
    let bytes = serde_json::to_vec(&marker)?;
    let temporary_relative = format!(
        "{relative}/.generation-{run_hash}-{}-{now}.tmp",
        std::process::id()
    );
    let temporary = checked_path(root, &temporary_relative)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let result = (|| -> std::io::Result<()> {
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, &target)?;
        fs::File::open(&folder)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result?;
    Ok(serde_json::json!({
        "run_id": input.run_id,
        "phase": phase,
        "action": action_value,
        "files": marker["files"],
        "at": marker["at"]
    }))
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesignMeasureInput {
    /// 项目根下的独立原型相对目录。
    pub directory: String,
    /// 原型目录内的顶层 HTML 文件。
    pub file: String,
    /// 可选画板状态（?state=...）。
    pub state: Option<String>,
    /// 可选测量视口 [宽, 高]，默认 1920×1080。
    pub viewport: Option<[u32; 2]>,
    /// 可选：只测量这些 CSS 选择器命中的元素（最多 64 个）。
    pub selectors: Option<Vec<String>>,
    /// 可选 Agent 身份（沿用多 Agent 光标约定）。
    pub actor: Option<ActorInput>,
    /// 本次调用的显式 run_id，供 observability 关联。
    pub run_id: Option<String>,
    /// 可选截图保存路径：仅允许项目内 .tmp/ 或 .pm-studio/tmp/ 的相对路径。
    pub screenshot_path: Option<String>,
}

/// 用本机 Playwright 做有界空间测量：三条硬约束（缺 Playwright 优雅降级、15 秒硬超时、外网封锁）。
pub(crate) fn measure(root: &Path, input: DesignMeasureInput) -> StudioResult<Value> {
    let root = root.canonicalize()?;
    check_directory(&root, &input.directory)?;
    if input.file.is_empty()
        || input.file.contains(['/', '\\'])
        || input.file.chars().any(char::is_control)
        || !(input.file.to_ascii_lowercase().ends_with(".html")
            || input.file.to_ascii_lowercase().ends_with(".htm"))
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "design_measure 的 file 必须是原型目录内的顶层 HTML 文件",
            "传入 directory 相对路径的顶层 html 文件名",
        ));
    }
    let file_path = checked_path(&root, &format!("{}/{}", input.directory, input.file))?;
    if !file_path.is_file() {
        return Err(StudioError::new(
            "PATH_REJECTED",
            input.file.clone(),
            "确认原型目录中存在该 HTML 文件",
        ));
    }
    if let Some(state) = input.state.as_deref()
        && (state.is_empty()
            || state.len() > 64
            || !state
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "state 仅支持 1 至 64 位字母、数字、下划线和连字符",
            "检查 state 参数",
        ));
    }
    if let Some([w, h]) = input.viewport
        && (!(100..=8000).contains(&w) || !(100..=8000).contains(&h))
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "viewport 须在 100 至 8000 之间",
            "传入 [宽, 高] 像素",
        ));
    }
    let selectors = input.selectors.clone().unwrap_or_default();
    if selectors.len() > 64
        || selectors.iter().any(|selector| {
            selector.is_empty() || selector.len() > 256 || selector.chars().any(char::is_control)
        })
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "selectors 最多 64 个，每个 1 至 256 字符",
            "缩小选择器列表",
        ));
    }
    if let Some(run) = input.run_id.as_deref() {
        crate::contracts::validate_id(run)?;
    }
    let screenshot_abs = if let Some(screenshot) = input.screenshot_path.as_deref() {
        let allowed = screenshot.starts_with(".tmp/") || screenshot.starts_with(".pm-studio/tmp/");
        if !allowed
            || screenshot.contains('\\')
            || screenshot.contains(':')
            || screenshot
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(StudioError::new(
                "PATH_REJECTED",
                screenshot,
                "screenshot_path 仅允许项目内 .tmp/ 或 .pm-studio/tmp/ 的相对路径",
            ));
        }
        let absolute = checked_path(&root, screenshot)?;
        if let Some(parent) = absolute.parent() {
            fs::create_dir_all(parent)?;
        }
        Some(absolute.to_string_lossy().to_string())
    } else {
        None
    };
    let payload = serde_json::json!({
        "assets": serde_json::from_str::<Value>(STUDIO_ASSETS)?,
        "input": {
            "directory": input.directory,
            "file": input.file,
            "state": input.state,
            "viewport": input.viewport,
            "selectors": if selectors.is_empty() { Value::Null } else { serde_json::to_value(&selectors)? },
            "screenshot_abs": screenshot_abs,
            "screenshot_path": input.screenshot_path,
        },
        "root": root,
    });
    let script = r#"
      import fs from 'node:fs';
      const { assets, input, root } = JSON.parse(fs.readFileSync(0, 'utf8'));
      try {
        const url = 'data:text/javascript;base64,' + Buffer.from(assets['canvas/measure.mjs']).toString('base64');
        const { measure } = await import(url);
        const out = await measure({ root, directory: input.directory, file: input.file, state: input.state, viewport: input.viewport, selectors: input.selectors, screenshotPath: input.screenshot_abs }, { timeoutMs: 15000 });
        if (out && out.screenshot) out.screenshot.path = input.screenshot_path;
        process.stdout.write(JSON.stringify(out));
      } catch (error) {
        console.error((error && error.code ? error.code + '：' : '') + (error && error.message ? error.message : String(error)));
        process.exitCode = 1;
      }
    "#;
    let mut child = Command::new("node")
        .args(["--input-type=module", "--eval", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(node_error)?;
    child
        .stdin
        .take()
        .ok_or_else(|| StudioError::new("CANVAS_RUNTIME", "无法打开测量输入", "重试"))?
        .write_all(&serde_json::to_vec(&payload)?)?;
    // stdout 可能超过管道缓冲：必须边等边读，否则子进程会阻塞在 write 上。
    use std::io::Read as _;
    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| StudioError::new("CANVAS_RUNTIME", "无法读取测量输出", "重试"))?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| StudioError::new("CANVAS_RUNTIME", "无法读取测量错误", "重试"))?;
    let stdout_reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout_pipe.read_to_string(&mut text);
        text
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr_pipe.read_to_string(&mut text);
        text
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(16);
    loop {
        match child.try_wait()? {
            Some(status) => {
                let stdout = stdout_reader.join().unwrap_or_default();
                let stderr = stderr_reader.join().unwrap_or_default();
                if !status.success() {
                    let stderr = stderr.trim().to_owned();
                    let code = ["MEASURE_UNAVAILABLE", "MEASURE_TIMEOUT"]
                        .into_iter()
                        .find(|prefix| stderr.starts_with(&format!("{prefix}：")))
                        .unwrap_or("MEASURE_FAILED");
                    return Err(StudioError::new(
                        code,
                        stderr,
                        "检查 Playwright 安装、PM_STUDIO_PLAYWRIGHT、选择器与 viewport 后重试",
                    ));
                }
                return Ok(serde_json::from_str(&stdout)?);
            }
            None => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(StudioError::new(
                        "MEASURE_TIMEOUT",
                        "design_measure 超过 15 秒未完成，已清理临时预览与浏览器页面",
                        "减少选择器或缩小测量范围后重试",
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesignRequestsInput {
    /// 项目根下的独立原型相对目录。
    pub directory: String,
    /// list | claim | renew | release | complete | reject | cancel
    pub action: Option<String>,
    /// 指令 id。
    pub id: Option<String>,
    /// list 按状态筛选：pending | claimed | done | rejected | cancelled。
    pub status: Option<String>,
    /// claim 时写入的认领者名称。
    pub actor: Option<String>,
    /// 认领者的显式 run_id（归属校验与 observability 关联共用）。
    pub run_id: Option<String>,
    /// complete 时关联的轮次检查点 group_id。
    pub group_id: Option<String>,
    /// complete / cancel 的说明。
    pub note: Option<String>,
    /// reject 的原因。
    pub reason: Option<String>,
    /// create：目标画布文件（顶层 HTML）、画板、待办提示与选择器。
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub board_id: Option<String>,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub snippet: Option<String>,
    #[serde(default)]
    pub targets: Option<Vec<Value>>,
}

/// 画布内「人 → AI」指令队列：原子认领、5 分钟租约与取消状态。
pub(crate) fn design_requests(root: &Path, input: DesignRequestsInput) -> StudioResult<Value> {
    let root = root.canonicalize()?;
    check_directory(&root, &input.directory)?;
    let action = input.action.as_deref().unwrap_or("list");
    if ![
        "list",
        "claim",
        "renew",
        "release",
        "complete",
        "reject",
        "cancel",
        "renewByRun",
        "create",
    ]
    .contains(&action)
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "不支持的 design_requests 操作",
            "使用 list / claim / renew / release / complete / reject / cancel",
        ));
    }
    if input
        .run_id
        .as_deref()
        .is_some_and(|id| crate::contracts::validate_id(id).is_err())
    {
        return Err(StudioError::new(
            "INVALID_ID",
            "run_id 不合法",
            "使用 1 至 100 位英文、数字、短横线或下划线",
        ));
    }
    if let Some(group_id) = input.group_id.as_deref() {
        crate::contracts::validate_id(group_id)?;
    }
    if action == "claim"
        && (input.id.is_none()
            || input.actor.as_deref().is_none_or(|a| a.trim().is_empty())
            || input.run_id.is_none())
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "claim 必填 id、actor 与 run_id",
            "补齐认领参数",
        ));
    }
    if matches!(action, "renew" | "complete" | "reject")
        && (input.id.is_none() || input.run_id.is_none())
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "该操作需要 id 与 run_id",
            "补齐参数",
        ));
    }
    if action == "complete" && input.group_id.is_none() {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "complete 需要 group_id",
            "传入本轮写入的 group_id",
        ));
    }
    let payload = serde_json::json!({
        "assets": serde_json::from_str::<Value>(STUDIO_ASSETS)?,
        "input": {
            "directory": input.directory,
            "action": action,
            "id": input.id,
            "status": input.status,
            "actor": input.actor,
            "run_id": input.run_id,
            "group_id": input.group_id,
            "note": input.note,
            "reason": input.reason,
            "file": input.file,
            "board_id": input.board_id,
            "prompt": input.prompt,
            "snippet": input.snippet,
            "targets": input.targets,
        },
        "root": root,
    });
    let script = r#"
      import fs from 'node:fs';
      const { assets, input, root } = JSON.parse(fs.readFileSync(0, 'utf8'));
      process.argv[1] = 'pm-studio-snapshot';
      process.argv[2] = assets['canvas/manifest.json'];
      const urls = new Map();
      function module(name) {
        if (urls.has(name)) return urls.get(name);
        const code = assets['canvas/' + name].replace(/(['"])\.\/([a-z-]+\.mjs)\1/g, (_, quote, dependency) => quote + module(dependency) + quote);
        const url = 'data:text/javascript;base64,' + Buffer.from(code).toString('base64');
        urls.set(name, url);
        return url;
      }
      try {
        const { openProject } = await import(module('project.mjs'));
        const project = openProject(root, input.directory);
        const result = project.requests(input);
        process.stdout.write(JSON.stringify(result));
      } catch (error) { console.error(error.message); process.exitCode = 1; }
    "#;
    let mut child = Command::new("node")
        .args(["--input-type=module", "--eval", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(node_error)?;
    child
        .stdin
        .take()
        .ok_or_else(|| StudioError::new("CANVAS_RUNTIME", "无法打开指令队列输入", "重试"))?
        .write_all(&serde_json::to_vec(&payload)?)?;
    let output = child.wait_with_output().map_err(node_error)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let code = [
            "REQUEST_NOT_OWNED",
            "REQUEST_ALREADY_CLAIMED",
            "REQUEST_CANCELLED",
        ]
        .into_iter()
        .find(|prefix| stderr.starts_with(&format!("{prefix}：")))
        .unwrap_or("DESIGN_REQUESTS_FAILED");
        return Err(StudioError::new(
            code,
            stderr,
            "重新 list 指令并核对认领者 run_id 与租约状态",
        ));
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn validate_generation_file(root: &Path, directory: &str, file: &str) -> StudioResult<()> {
    if file.is_empty()
        || file.len() > 2048
        || file.contains(['\\', ':'])
        || file.chars().any(char::is_control)
        || file
            .split('/')
            .any(|part| part.is_empty() || part.starts_with('.') || part == "node_modules")
    {
        return Err(StudioError::new(
            "PATH_REJECTED",
            file,
            "使用原型目录内的普通文件",
        ));
    }
    let manifest: Value = serde_json::from_str(MANIFEST)?;
    let extension = Path::new(file)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if manifest["types"].get(extension).is_none() {
        return Err(StudioError::new(
            "PATH_REJECTED",
            file,
            "绘制状态只接受画布支持的文件",
        ));
    }
    let relative = format!("{directory}/{file}");
    let path = checked_path(root, &relative)?;
    // begin 可以预告新文件；已存在对象仍必须是边界内的普通文件。
    if path.exists() && (!path.is_file() || fs::metadata(path)?.len() > 64 * 1024 * 1024) {
        return Err(StudioError::new(
            "PATH_REJECTED",
            file,
            "找不到有效的画布文件",
        ));
    }
    Ok(())
}

fn node_error(error: std::io::Error) -> StudioError {
    StudioError::new(
        "CANVAS_RUNTIME",
        error.to_string(),
        "检查 Node.js 安装和可执行路径",
    )
}

/// 画布源码随程序编译；仓库或未安装 Skill 的项目直接从内嵌资源落到临时目录运行。
fn bundled_canvas() -> StudioResult<std::path::PathBuf> {
    let assets: Value = serde_json::from_str(STUDIO_ASSETS)
        .map_err(|error| StudioError::new("CANVAS_RUNTIME", error.to_string(), "重新构建程序"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let directory =
        std::env::temp_dir().join(format!("pm-studio-canvas-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory)
        .map_err(|error| StudioError::new("CANVAS_RUNTIME", error.to_string(), "检查临时目录"))?;
    for (name, content) in assets.as_object().into_iter().flatten() {
        let Some(file) = name.strip_prefix("canvas/") else {
            continue;
        };
        let Some(text) = content.as_str() else {
            continue;
        };
        if file.is_empty() || file.contains(['/', '\\']) {
            continue;
        }
        std::fs::write(directory.join(file), text).map_err(|error| {
            StudioError::new("CANVAS_RUNTIME", error.to_string(), "检查临时目录")
        })?;
    }
    if !directory.join("server.mjs").is_file() {
        return Err(StudioError::new(
            "CANVAS_RUNTIME",
            "程序缺少内置画布资源",
            "重新构建程序",
        ));
    }
    Ok(directory)
}

/// 仅显式打开工作台时启动前台进程，查询及交付检查不会监听端口。
pub fn launch(root: &Path, directory: &str, flags: &[String]) -> StudioResult<()> {
    let root = root.canonicalize()?;
    check_directory(&root, directory)?;
    let script = match checked_path(&root, ".agents/skills/pm-studio/canvas/server.mjs")
        .ok()
        .filter(|path| path.is_file())
    {
        Some(path) => path,
        None => bundled_canvas()?.join("server.mjs"),
    };
    let mut node = Command::new("node");
    node.arg(script)
        .arg("--root")
        .arg(root)
        .args(flags)
        .arg("--")
        .arg(directory);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(node_error(node.exec()))
    }
    #[cfg(not(unix))]
    if node.status().map_err(node_error)?.success() {
        Ok(())
    } else {
        Err(StudioError::new(
            "CANVAS_FAILED",
            "画布运行失败",
            "检查原型目录与 Node.js 环境",
        ))
    }
}

/// 共享 artifacts 根可能还有文档和验证报告，只把独立 HTML 原型目录作为整套资源。
pub(crate) fn prototype_directory<'a>(workspace: &Workspace, entry: &'a str) -> Option<&'a str> {
    let (directory, file) = entry.rsplit_once('/')?;
    let extension = Path::new(file).extension()?.to_str()?.to_ascii_lowercase();
    (matches!(extension.as_str(), "htm" | "html")
        && directory.starts_with(&workspace.data_path("artifacts/")))
    .then_some(directory)
}

/// 每次重新枚举，旧摘要中的路径由 M4 保留以便识别删除。交付核验不依赖 Node 或编辑历史。
pub(crate) fn extend_files(
    workspace: &Workspace,
    entry: &str,
    paths: &mut BTreeSet<String>,
) -> StudioResult<()> {
    let Some((dir, _)) = entry.rsplit_once('/') else {
        return Ok(());
    };
    if prototype_directory(workspace, entry).is_none() {
        let config = format!("{dir}/canvas.json");
        if workspace.exists(&config)? {
            paths.insert(config);
        }
        return Ok(());
    }
    let manifest: Value = serde_json::from_str(MANIFEST)?;
    for path in workspace.files(dir)? {
        let path = path.replace(std::path::MAIN_SEPARATOR, "/");
        let Some(name) = path.strip_prefix(dir).and_then(|p| p.strip_prefix('/')) else {
            continue;
        };
        if name
            .split('/')
            .any(|part| part.starts_with('.') || part == "node_modules")
        {
            continue;
        }
        if let Some(ext) = Path::new(name).extension().and_then(|ext| ext.to_str())
            && manifest["types"].get(ext.to_ascii_lowercase()).is_some()
        {
            paths.insert(path);
        }
    }
    Ok(())
}
