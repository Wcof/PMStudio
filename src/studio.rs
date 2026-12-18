//! 可视化应用层。聚合项目内已保存的事实，任务声明和当前验收分开返回。
use crate::{
    contracts::{StudioError, StudioResult},
    delivery, memory, observability, workflow,
    workspace::{Workspace, checked_path},
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path, process::Command};

pub fn launch(root: &Path, flags: &[String], explicit: bool) -> StudioResult<()> {
    let mut cmd = Command::new("node");
    cmd.args([
        "--input-type=module",
        "--eval",
        include_str!("studio/bootstrap.mjs"),
        "--",
    ])
    .arg(std::env::current_exe()?);
    if explicit
        || (flags.iter().all(|s| s == "--no-open")
            && root.join(".pm-studio/project.json").is_file())
    {
        cmd.arg(root);
    }
    cmd.args(flags);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(cmd.exec().into())
    }
    #[cfg(not(unix))]
    if cmd.status()?.success() {
        Ok(())
    } else {
        Err(StudioError::new(
            "STUDIO_FAILED",
            "无法启动工作空间",
            "检查 Node.js 与项目目录",
        ))
    }
}

fn modified(ws: &Workspace, file: &str) -> StudioResult<u64> {
    Ok(checked_path(ws.root(), file)?
        .metadata()?
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64)
}

fn stored_ids(ws: &Workspace, folder: &str) -> StudioResult<Vec<String>> {
    let prefix = format!("{folder}/");
    Ok(ws
        .files(folder)?
        .iter()
        .filter_map(|p| {
            p.replace(std::path::MAIN_SEPARATOR, "/")
                .strip_prefix(&prefix)?
                .strip_suffix(".json")
                .map(str::to_owned)
        })
        .collect())
}

fn artifact(ws: &Workspace, id: &str) -> StudioResult<Value> {
    let m = delivery::read_manifest(ws, id)?;
    if m.id != id || !m.path.starts_with(&ws.data_path("artifacts/")) {
        return Err(StudioError::new(
            "INVALID_ARTIFACT",
            id,
            "核对登记文件的标识与路径",
        ));
    }
    let progress = delivery::progress(ws, id);
    let screenshots: Vec<_> = m
        .reports
        .iter()
        .flat_map(|r| r.evidence_digests.iter())
        .filter(|(p, _)| p.ends_with(".png") && p.starts_with(&ws.data_path("artifacts/")))
        .take(12)
        .collect();
    let reports: Vec<_> = m
        .reports
        .iter()
        .map(|r| {
            json!({
                "check": r.check, "status": r.status,
                "evidence": r.evidence, "executor": r.executor
            })
        })
        .collect();
    Ok(json!({
        "id":id,
        "path": m.path,
        "kind": m.kind,
        "inputs": m.input_digests.keys().collect::<Vec<_>>(),
        "required": m.required_checks,
        "reports": reports,
        "plan": m.prototype_plan,
        "pages": m.prototype_pages,
        "rules": m.business_rules,
        "screenshots": screenshots,
        "progress": progress
    }))
}

/// 不走项目安装的可执行文件，不将浏览记为模型调用。仅向本机界面投影当前项目的记录。
pub fn project(root: &Path) -> StudioResult<Value> {
    let ws = Workspace::inspect(root)?;
    let config = ws.config();
    let revision = ws.snapshot()?.revision;
    let mut warnings = Vec::new();
    let records = memory::records(&ws)
        .map_err(|e| {
            warnings.push(format!(
                "知识记录读取失败（{}），请核对记录格式和引用。",
                e.code
            ))
        })
        .ok();
    let mut ids: BTreeSet<_> = stored_ids(&ws, &ws.data_path("manifests"))?
        .into_iter()
        .collect();
    let mut tasks = vec![];
    for id in stored_ids(&ws, ".pm-studio/runs")? {
        match workflow::read_task(&ws, &id) {
            Ok(task) => {
                ids.extend(task.contract.artifacts.iter().cloned());
                let invalid = records
                    .as_ref()
                    .map(|r| workflow::invalidated_inputs(&task, r));
                let date = modified(&ws, &format!(".pm-studio/runs/{id}.json"))?;
                tasks.push(json!({
                    "id":id,
                    "updated": date,
                    "contract": task.contract,
                    "status": task.status,
                    "stage": task.stage,
                    "revision": task.revision,
                    "inputs": task.inputs.keys().collect::<Vec<_>>(),
                    "results": task.results,
                    "history": task.history,
                    "stale": invalid,
                    "issues": workflow::completion_issues(&ws,&task)
                }));
            }
            Err(e) => warnings.push(format!("无法读取任务 {id}（{}）", e.code)),
        }
    }
    tasks.sort_by_key(|t| std::cmp::Reverse(t["updated"].as_u64()));
    let artifacts: Vec<_> = ids
        .iter()
        .map(|id| {
            artifact(&ws, id).unwrap_or_else(|e| {
                let state = if e.code == "ARTIFACT_UNREGISTERED" {
                    "unregistered"
                } else {
                    "unreadable"
                };
                json!({"id":id,"progress":{"state":state,"error_code":e.code}})
            })
        })
        .collect();
    let mut docs = vec![];
    let mut directories = BTreeSet::new();
    let base = ws.data_path("artifacts");
    for path in ws.files(&base)? {
        let path = path.replace(std::path::MAIN_SEPARATOR, "/");
        if path
            .split('/')
            .any(|s| s.starts_with('.') || s == "node_modules")
        {
            continue;
        }
        let ext = Path::new(&path)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match ext.as_str() {
            "md" | "txt" => {
                let body = ws.read(&path)?;
                let title = body
                    .lines()
                    .find_map(|line| line.strip_prefix("# "))
                    .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(&path));
                docs.push(
                    json!({"title":title,"path":path,"body":body,"updated":modified(&ws,&path)?}),
                );
            }
            "html" | "htm" => {
                if let Some((dir, _)) = path.rsplit_once('/') {
                    directories.insert(dir.to_string());
                }
            }
            _ => (),
        }
    }
    docs.sort_by_key(|d| std::cmp::Reverse(d["updated"].as_u64()));
    let local: Vec<_> = records
        .iter()
        .flat_map(|r| r.values())
        .filter(|h| !h.id.starts_with("personal-"))
        .map(|h| json!({"path":h.path,"record":h.record}))
        .collect();
    let mut events = vec![];
    match observability::diagnostics(ws.root()) {
        Ok(d) => {
            if d["malformed_lines"] != 0 {
                warnings.push("部分执行记录损坏，已跳过。".into());
            }
            for e in d["timeline"].as_array().into_iter().flatten().rev() {
                if e["outcome"] == "started" {
                    continue;
                }
                events.push(json!({
                    "time":e["timestamp_ms"],
                    "tool": e["tool"],
                    "event": e["event"],
                    "outcome": e["outcome"],
                    "host": e["host"],
                    "transport": e["transport"],
                    "purpose": e["purpose"],
                    "duration": e["duration_ms"],
                    "task": e["task_id"],
                    "run": e["run_id"],
                    "error": e["error_code"]
                }));
            }
        }
        Err(e) => warnings.push(format!("运行记录不可用（{}）", e.code)),
    }
    if ws.snapshot()?.revision != revision {
        return Err(StudioError::new(
            "REVISION_CONFLICT",
            "读取期间原稿有变化",
            "请刷新后重试",
        ));
    }
    Ok(json!({
        "version":env!("CARGO_PKG_VERSION"),
        "name": config.name,
        "id": config.id,
        "mode": config.mode,
        "dataRoot": config.data_root,
        "revision": revision,
        "tasks": tasks,
        "records": local,
        "artifacts": artifacts,
        "docs": docs,
        "directories": directories,
        "events": events,
        "warnings": warnings
    }))
}
