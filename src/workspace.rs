//! 工作区唯一自动化文件写入者，负责路径、锁、修订与可恢复提交。

pub mod migration;

use crate::contracts::{ChangeSet, CommitReceipt, StudioError, StudioResult, digest, validate_id};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Component, Path, PathBuf},
};

const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_TRANSACTION_BYTES: u64 = 16 * 1024 * 1024;
const MAX_WORKSPACE_FILES: usize = 20_000;
const MAX_COLLECTION_BYTES: u64 = 64 * 1024 * 1024;

/// 工作区配置以版本控制解析，知识目录允许项目内自定义位置。
#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub mode: ProjectMode,
    pub data_root: String,
    pub personal_roots: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectMode {
    Demo,
    Project,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectSnapshot {
    pub config: ProjectConfig,
    pub root: PathBuf,
    pub revision: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Journal {
    request: ChangeSet,
    request_digest: String,
    before: BTreeMap<String, Option<String>>,
    receipt: Option<CommitReceipt>,
}

struct Operation {
    id: String,
    fingerprint: String,
    revision: String,
}

/// 一个请求持有一个工作区锁，请求结束时显式释放。
pub struct Workspace {
    root: PathBuf,
    config: ProjectConfig,
    _lock: WorkspaceLock,
    operation: Option<Operation>,
}

impl Workspace {
    /// 新建项目，拒绝覆盖已有配置，接受明确的本地项目根目录。
    pub fn initialize(root: &Path, config: ProjectConfig) -> StudioResult<ProjectSnapshot> {
        validate_config(&config)?;
        fs::create_dir_all(root)?;
        let root = root.canonicalize()?;
        checked_path(&root, &config.data_root)?;
        let state = checked_path(&root, ".pm-studio")?;
        fs::create_dir_all(&state)?;
        let lock = acquire_lock(&root)?;
        let config_path = checked_path(&root, ".pm-studio/project.json")?;
        if config_path.exists() {
            return Err(StudioError::new(
                "PROJECT_EXISTS",
                config_path.display().to_string(),
                "使用 project_open 打开已有项目",
            ));
        }
        for relative in [
            "knowledge",
            "decisions",
            "sources",
            "artifacts",
            "manifests",
            "handoffs",
        ] {
            fs::create_dir_all(checked_path(
                &root,
                &format!("{}/{relative}", config.data_root),
            )?)?;
        }
        for relative in ["runs", "transactions", "prepared"] {
            fs::create_dir_all(state.join(relative))?;
        }
        write_atomic(&config_path, &serde_json::to_vec_pretty(&config)?)?;
        let workspace = Self {
            root,
            config,
            _lock: lock,
            operation: None,
        };
        workspace.snapshot()
    }

    /// 打开时恢复未完成提交，冲突必须先处理，避免继续写入不一致状态。
    pub fn open(root: &Path) -> StudioResult<Self> {
        let root = root.canonicalize()?;
        let lock = acquire_lock(&root)?;
        let config = Self::configuration(&root)?;
        let mut workspace = Self {
            root,
            config,
            _lock: lock,
            operation: None,
        };
        workspace.recover()?;
        workspace.config = serde_json::from_str(&workspace.read(".pm-studio/project.json")?)?;
        validate_config(&workspace.config)?;
        Ok(workspace)
    }

    fn configuration(root: &Path) -> StudioResult<ProjectConfig> {
        let config: ProjectConfig = serde_json::from_slice(&read_bounded(&checked_path(
            root,
            ".pm-studio/project.json",
        )?)?)?;
        if config.schema_version != 1 {
            return Err(StudioError::new(
                "SCHEMA_UNSUPPORTED",
                "无法读取该项目格式版本",
                "使用支持该版本的 PM Studio",
            ));
        }
        validate_config(&config)?;
        checked_path(root, &config.data_root)?;
        Ok(config)
    }

    /// 浏览项目时只借用已有锁，不创建状态文件，也不执行待恢复的写入。
    pub(crate) fn inspect(root: &Path) -> StudioResult<Self> {
        let root = root.canonicalize()?;
        let file = File::open(checked_path(&root, ".pm-studio/workspace.lock")?)?;
        file.try_lock_shared()
            .map_err(|_| StudioError::new("WORKSPACE_BUSY", "项目正在写入", "请稍后刷新"))?;
        // 界面不展示个人库正文，但修订计算须与写入使用同一份配置。
        let config = Self::configuration(&root)?;
        let workspace = Self {
            root,
            config,
            _lock: WorkspaceLock(file),
            operation: None,
        };
        for file in workspace.files(".pm-studio/transactions")? {
            if file.ends_with(".json") {
                let journal: Journal = serde_json::from_slice(&workspace.read_bytes(&file)?)?;
                if journal.receipt.is_none() {
                    return Err(StudioError::new(
                        "RECOVERY_REQUIRED",
                        "项目有未完成的提交",
                        "请在原宿主打开并恢复项目后再试",
                    ));
                }
            }
        }
        Ok(workspace)
    }

    /// 获取包括外部编辑在内的内容修订，调用方可据此准备变更。
    pub fn snapshot(&self) -> StudioResult<ProjectSnapshot> {
        Ok(ProjectSnapshot {
            config: self.config.clone(),
            root: self.root.clone(),
            revision: self.revision()?,
        })
    }

    pub fn config(&self) -> &ProjectConfig {
        &self.config
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 注册个人库只读，根路径和每个文件均经过普通文件边界检查。
    pub fn personal_files(&self) -> StudioResult<Vec<(String, String)>> {
        let mut output = Vec::new();
        let mut total_bytes = 0;
        for (index, root) in self.config.personal_roots.iter().enumerate() {
            let root = root.canonicalize()?;
            let mut paths = Vec::new();
            collect_files(&root, &root, &mut paths, None)?;
            paths.sort();
            for path in paths.into_iter().filter(|path| path.ends_with(".md")) {
                total_bytes += fs::metadata(checked_path(&root, &path)?)?.len();
                check_collection_size(total_bytes)?;
                let content = String::from_utf8(read_bounded(&checked_path(&root, &path)?)?)
                    .map_err(|error| {
                        StudioError::new(
                            "INVALID_ENCODING",
                            error.to_string(),
                            "将个人笔记转为 UTF-8",
                        )
                    })?;
                output.push((format!("personal:{index}/{path}"), content));
                if output.len() > MAX_WORKSPACE_FILES {
                    return Err(StudioError::new(
                        "SIZE_LIMIT",
                        "个人库文件超过 20000",
                        "缩小注册知识库范围",
                    ));
                }
            }
        }
        Ok(output)
    }

    /// 公共写接口先检查原始请求身份，重试返回同一提交回执。
    pub fn begin_operation(
        &mut self,
        id: &str,
        fingerprint: String,
        revision: &str,
    ) -> StudioResult<Option<CommitReceipt>> {
        validate_id(id)?;
        let path = checked_path(&self.root, &format!(".pm-studio/transactions/{id}.json"))?;
        if path.exists() {
            let journal: Journal =
                serde_json::from_slice(&read_limit(&path, MAX_TRANSACTION_BYTES)?)?;
            if journal.request_digest != fingerprint {
                return Err(StudioError::new(
                    "OPERATION_CONFLICT",
                    id,
                    "不同请求使用新的操作 ID",
                ));
            }
            return journal.receipt.map(Some).ok_or_else(|| {
                StudioError::new("RECOVERY_REQUIRED", id, "重新打开工作区恢复未完成事务")
            });
        }
        if revision != self.revision()? {
            return Err(StudioError::new(
                "REVISION_CONFLICT",
                "项目修订已变化",
                "重新读取项目并核对本次输入",
            ));
        }
        self.operation = Some(Operation {
            id: id.into(),
            fingerprint,
            revision: revision.into(),
        });
        Ok(None)
    }

    pub fn receipt(&self, id: &str) -> StudioResult<CommitReceipt> {
        validate_id(id)?;
        let path = checked_path(&self.root, &format!(".pm-studio/transactions/{id}.json"))?;
        let journal: Journal = serde_json::from_slice(&read_limit(&path, MAX_TRANSACTION_BYTES)?)?;
        journal
            .receipt
            .ok_or_else(|| StudioError::new("RECOVERY_REQUIRED", id, "重新打开工作区"))
    }

    /// 将数据目录下的业务路径转换为工作区相对路径。
    pub fn data_path(&self, relative: &str) -> String {
        format!("{}/{relative}", self.config.data_root)
    }

    /// 读取授权工作区内文件，路径和大小检查位于唯一文件边界。
    pub fn read(&self, relative: &str) -> StudioResult<String> {
        String::from_utf8(self.read_bytes(relative)?).map_err(|error| {
            StudioError::new(
                "INVALID_ENCODING",
                error.to_string(),
                "将材料转换为 UTF-8 文本",
            )
        })
    }

    pub fn read_bytes(&self, relative: &str) -> StudioResult<Vec<u8>> {
        let limit = if relative.starts_with(".pm-studio/transactions/")
            || relative.starts_with(".pm-studio/prepared/")
        {
            MAX_TRANSACTION_BYTES
        } else {
            MAX_FILE_BYTES
        };
        read_limit(&checked_path(&self.root, relative)?, limit)
    }

    pub fn exists(&self, relative: &str) -> StudioResult<bool> {
        Ok(checked_path(&self.root, relative)?.try_exists()?)
    }

    /// 按目录列出常规文件，拒绝符号链接与超量目录。
    pub fn files(&self, relative: &str) -> StudioResult<Vec<String>> {
        let path = checked_path(&self.root, relative)?;
        if !path.exists() {
            return Ok(Vec::new());
        }
        let mut files = Vec::new();
        let artifacts = self.root.join(self.data_path("artifacts"));
        collect_files(&self.root, &path, &mut files, Some(&artifacts))?;
        files.sort();
        let mut total_bytes = 0;
        for file in &files {
            total_bytes += fs::metadata(checked_path(&self.root, file)?)?.len();
            check_collection_size(total_bytes)?;
        }
        Ok(files)
    }

    /// 检查变更并保存预览，预览本身不改变业务修订。
    pub fn prepare(&self, request: &ChangeSet) -> StudioResult<serde_json::Value> {
        validate_id(&request.operation_id)?;
        let path = checked_path(
            &self.root,
            &format!(".pm-studio/prepared/{}.json", request.operation_id),
        )?;
        let content = serde_json::to_vec_pretty(request)?;
        if path.exists() {
            if read_limit(&path, MAX_TRANSACTION_BYTES)? != content {
                return Err(StudioError::new(
                    "OPERATION_CONFLICT",
                    &request.operation_id,
                    "对不同变更使用新的操作 ID",
                ));
            }
        } else {
            self.validate_change(request)?;
        }
        write_atomic(&path, &content)?;
        Ok(
            serde_json::json!({"operation_id":request.operation_id,"expected_revision":request.expected_revision,"changes":request.changes,"reason":request.reason}),
        )
    }

    /// 应用已保存预览，仍需核对当前修订，返回稳定回执。
    pub fn apply_prepared(&self, operation_id: &str) -> StudioResult<CommitReceipt> {
        validate_id(operation_id)?;
        let request: ChangeSet =
            serde_json::from_str(&self.read(&format!(".pm-studio/prepared/{operation_id}.json"))?)?;
        self.commit(request)
    }

    /// 提交一个工作区变更。重复 ID 与内容必须一致，文件替换可恢复。
    pub fn commit(&self, request: ChangeSet) -> StudioResult<CommitReceipt> {
        validate_id(&request.operation_id)?;
        let path = checked_path(
            &self.root,
            &format!(".pm-studio/transactions/{}.json", request.operation_id),
        )?;
        let request_digest = match &self.operation {
            Some(operation) => {
                if operation.id != request.operation_id || operation.revision != self.revision()? {
                    return Err(StudioError::new(
                        "REVISION_CONFLICT",
                        "操作期间项目发生变化",
                        "重新读取后重试",
                    ));
                }
                operation.fingerprint.clone()
            }
            None => digest(&serde_json::to_vec(&request)?),
        };
        if path.exists() {
            let existing: Journal =
                serde_json::from_slice(&read_limit(&path, MAX_TRANSACTION_BYTES)?)?;
            if existing.request_digest != request_digest {
                return Err(StudioError::new(
                    "OPERATION_CONFLICT",
                    request.operation_id,
                    "对不同变更使用新的操作 ID",
                ));
            }
            return existing.receipt.ok_or_else(|| {
                StudioError::new(
                    "RECOVERY_REQUIRED",
                    "事务尚未完成",
                    "重新打开项目以恢复事务",
                )
            });
        }
        self.validate_change(&request)?;
        let mut before = BTreeMap::new();
        for change in &request.changes {
            let target = checked_path(&self.root, &change.path)?;
            before.insert(
                change.path.clone(),
                if target.exists() {
                    Some(digest(&read_bounded(&target)?))
                } else {
                    None
                },
            );
        }
        let journal = Journal {
            request,
            request_digest,
            before,
            receipt: None,
        };
        write_atomic(&path, &serde_json::to_vec_pretty(&journal)?)?;
        self.complete_journal(path, journal)
    }

    fn validate_change(&self, request: &ChangeSet) -> StudioResult<()> {
        if request.expected_revision != self.revision()? {
            return Err(StudioError::new(
                "REVISION_CONFLICT",
                "项目自读取后已变化",
                "重新读取相关记录并准备变更",
            ));
        }
        self.validate_change_structure(request)
    }

    fn validate_change_structure(&self, request: &ChangeSet) -> StudioResult<()> {
        validate_id(&request.operation_id)?;
        if request.reason.trim().is_empty()
            || request.changes.is_empty()
            || request.changes.len() > 200
        {
            return Err(StudioError::new(
                "INVALID_CHANGE",
                "变更需包含理由及 1 至 200 个文件",
                "缩小变更范围并补充理由",
            ));
        }
        if serde_json::to_vec(request)?.len() as u64 > MAX_TRANSACTION_BYTES / 2 {
            return Err(StudioError::new(
                "SIZE_LIMIT",
                "变更集超过 8 MiB",
                "拆分变更",
            ));
        }
        let mut paths = BTreeSet::new();
        let artifacts = self.data_path("artifacts");
        for change in &request.changes {
            checked_path(&self.root, &change.path)?;
            if Path::new(&change.path)
                .ancestors()
                .skip(1)
                .any(|dir| dir.starts_with(&artifacts) && is_artifact_cache(dir))
            {
                return Err(StudioError::new(
                    "PATH_REJECTED",
                    &change.path,
                    "产物目录内的 .cache 和 node_modules 不参与修订，请使用普通目录",
                ));
            }
            if change.path == ".pm-studio/project.json" {
                let config: ProjectConfig = serde_json::from_str(&change.content)?;
                validate_config(&config)?;
                if config.id != self.config.id
                    || config.data_root != self.config.data_root
                    || config.personal_roots != self.config.personal_roots
                {
                    return Err(StudioError::new(
                        "SCOPE_CONFLICT",
                        &change.path,
                        "配置修改不能改变已有工作区身份和存储范围",
                    ));
                }
            }
            if change
                .path
                .split('/')
                .any(|part| part.starts_with(".pm-studio-write-"))
            {
                return Err(StudioError::new(
                    "PATH_REJECTED",
                    &change.path,
                    "该文件名前缀保留给原子写入",
                ));
            }
            let managed = change
                .path
                .starts_with(&format!("{}/", self.config.data_root))
                || change.path.starts_with(".pm-studio/runs/")
                || change.path == ".pm-studio/project.json";
            if !managed
                || !paths.insert(change.path.clone())
                || change.content.len() as u64 > MAX_FILE_BYTES
            {
                return Err(StudioError::new(
                    "PATH_REJECTED",
                    &change.path,
                    "变更只写业务数据和任务记录，路径唯一且每文件不超过 4 MiB",
                ));
            }
        }
        let mut files = self.files(&self.config.data_root)?;
        files.extend(self.files(".pm-studio/runs")?);
        files.push(".pm-studio/project.json".into());
        let mut sizes = BTreeMap::new();
        for path in files {
            sizes.insert(
                path.clone(),
                fs::metadata(checked_path(&self.root, &path)?)?.len(),
            );
        }
        for change in &request.changes {
            sizes.insert(change.path.clone(), change.content.len() as u64);
        }
        check_collection_size(sizes.values().sum())?;
        Ok(())
    }

    fn revision(&self) -> StudioResult<String> {
        let mut files = self.files(&self.config.data_root)?;
        files.extend(self.files(".pm-studio/runs")?);
        files.push(".pm-studio/project.json".into());
        files.sort();
        let mut entries = Vec::new();
        let mut total_bytes = 0;
        for path in files {
            total_bytes += fs::metadata(checked_path(&self.root, &path)?)?.len();
            check_collection_size(total_bytes)?;
            entries.push((path.clone(), digest(&self.read_bytes(&path)?)));
        }
        for (path, content) in self.personal_files()? {
            entries.push((path, digest(content.as_bytes())));
        }
        Ok(digest(&serde_json::to_vec(&entries)?))
    }

    fn recover(&self) -> StudioResult<()> {
        for relative in self.files(".pm-studio/transactions")? {
            if !relative.ends_with(".json") {
                continue;
            }
            let journal: Journal = serde_json::from_str(&self.read(&relative)?)?;
            if journal.receipt.is_none() {
                self.complete_journal(checked_path(&self.root, &relative)?, journal)?;
            }
        }
        Ok(())
    }

    fn complete_journal(&self, path: PathBuf, mut journal: Journal) -> StudioResult<CommitReceipt> {
        self.validate_change_structure(&journal.request)?;
        let expected_path = checked_path(
            &self.root,
            &format!(
                ".pm-studio/transactions/{}.json",
                journal.request.operation_id
            ),
        )?;
        if path != expected_path || journal.before.len() != journal.request.changes.len() {
            return Err(StudioError::new(
                "INVALID_JOURNAL",
                path.display().to_string(),
                "核对事务身份及文件清单后恢复",
            ));
        }
        // 先复核全部对象，避免检测到后部冲突前再推进部分写入。
        for change in &journal.request.changes {
            let target = checked_path(&self.root, &change.path)?;
            let current = if target.exists() {
                Some(digest(&read_bounded(&target)?))
            } else {
                None
            };
            if current
                != journal.before.get(&change.path).cloned().ok_or_else(|| {
                    StudioError::new("INVALID_JOURNAL", &change.path, "恢复缺失的事务元数据")
                })?
                && current != Some(digest(change.content.as_bytes()))
            {
                return Err(StudioError::new(
                    "RECOVERY_CONFLICT",
                    &change.path,
                    "保留当前文件与事务内容，解决外部编辑冲突后重新打开",
                ));
            }
        }
        for change in &journal.request.changes {
            let target = checked_path(&self.root, &change.path)?;
            let current = if target.exists() {
                Some(digest(&read_bounded(&target)?))
            } else {
                None
            };
            if current != journal.before[&change.path]
                && current != Some(digest(change.content.as_bytes()))
            {
                return Err(StudioError::new(
                    "RECOVERY_CONFLICT",
                    &change.path,
                    "写入期间发生外部编辑，解决冲突后恢复",
                ));
            }
            write_atomic(&target, change.content.as_bytes())?;
        }
        let receipt = CommitReceipt {
            operation_id: journal.request.operation_id.clone(),
            revision: self.revision()?,
            paths: journal
                .request
                .changes
                .iter()
                .map(|change| change.path.clone())
                .collect(),
        };
        journal.receipt = Some(receipt.clone());
        write_atomic(&path, &serde_json::to_vec_pretty(&journal)?)?;
        Ok(receipt)
    }
}

/// 拒绝绝对路径、父目录、符号链接与特殊文件，保护授权根目录。
pub fn checked_path(root: &Path, relative: &str) -> StudioResult<PathBuf> {
    let path = Path::new(relative);
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(StudioError::new(
            "PATH_REJECTED",
            relative,
            "使用当前工作区内的普通相对路径",
        ));
    }
    let mut target = root.to_path_buf();
    for part in path.components() {
        target.push(part);
        match fs::symlink_metadata(&target) {
            Ok(metadata)
                if metadata.file_type().is_symlink()
                    || !(metadata.is_dir() || metadata.is_file()) =>
            {
                return Err(StudioError::new(
                    "PATH_REJECTED",
                    target.display().to_string(),
                    "使用工作区内的常规文件或目录",
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(target)
}

/// 显式解锁，避免 fork 继承的句柄将锁延长到无关子进程 exec 或退出。
struct WorkspaceLock(File);

impl Drop for WorkspaceLock {
    fn drop(&mut self) {
        if let Err(error) = self.0.unlock() {
            eprintln!("PM Studio 工作区解锁失败：{error}");
        }
    }
}

fn acquire_lock(root: &Path) -> StudioResult<WorkspaceLock> {
    let path = checked_path(root, ".pm-studio/workspace.lock")?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    lock.try_lock().map_err(|error| {
        StudioError::new(
            "WORKSPACE_BUSY",
            error.to_string(),
            "等待当前写入结束后重试",
        )
    })?;
    Ok(WorkspaceLock(lock))
}

fn read_bounded(path: &Path) -> StudioResult<Vec<u8>> {
    read_limit(path, MAX_FILE_BYTES)
}

fn read_limit(path: &Path, limit: u64) -> StudioResult<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(StudioError::new(
            "SIZE_LIMIT",
            path.display().to_string(),
            "拆分超限文件或变更集",
        ));
    }
    Ok(bytes)
}

fn is_artifact_cache(directory: &Path) -> bool {
    matches!(
        directory.file_name().and_then(|name| name.to_str()),
        Some(".cache" | "node_modules")
    )
}

fn collect_files(
    root: &Path,
    directory: &Path,
    output: &mut Vec<String>,
    artifacts: Option<&Path>,
) -> StudioResult<()> {
    // 在统计文件数和字节数前跳过原型构建目录，个人库及其他业务目录保持原规则。
    if artifacts.is_some_and(|root| directory.starts_with(root)) && is_artifact_cache(directory) {
        return Ok(());
    }
    if directory
        .strip_prefix(root)
        .map_or(0, |path| path.components().count())
        > 64
    {
        return Err(StudioError::new(
            "SIZE_LIMIT",
            "目录深度超过 64",
            "缩小知识库范围",
        ));
    }
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(".pm-studio-write-")
        {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(root)
            .map_err(|error| {
                StudioError::new("PATH_REJECTED", error.to_string(), "检查项目根目录")
            })?
            .to_string_lossy()
            .to_string();
        let target = checked_path(root, &relative)?;
        if entry.file_type()?.is_dir() {
            collect_files(root, &target, output, artifacts)?;
        } else {
            output.push(relative);
        }
        if output.len() > MAX_WORKSPACE_FILES {
            return Err(StudioError::new(
                "SIZE_LIMIT",
                "工作区文件数超过 20000",
                "将资料按项目拆分",
            ));
        }
    }
    Ok(())
}

fn check_collection_size(bytes: u64) -> StudioResult<()> {
    if bytes > MAX_COLLECTION_BYTES {
        return Err(StudioError::new(
            "SIZE_LIMIT",
            "项目数据或个人笔记合计超过 64 MiB",
            "拆分工作区或缩小注册知识库范围",
        ));
    }
    Ok(())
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
    let temporary = checked_path(parent, &format!(".pm-studio-write-{name}"))?;
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&temporary)?;
    let result = (|| -> std::io::Result<()> {
        file.write_all(content)?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(Into::into)
}

fn validate_config(config: &ProjectConfig) -> StudioResult<()> {
    validate_id(&config.id)?;
    if config.schema_version != 1 || config.name.trim().is_empty() || config.name.len() > 500 {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "项目格式或名称无效",
            "使用 schema_version=1 和非空名称",
        ));
    }
    let path = Path::new(&config.data_root);
    if path
        .components()
        .any(|part| !matches!(part, Component::Normal(_)))
        || config.data_root.is_empty()
        || config
            .data_root
            .split('/')
            .any(|part| part.starts_with('.'))
    {
        return Err(StudioError::new(
            "PATH_REJECTED",
            &config.data_root,
            "数据目录使用项目内普通非隐藏相对路径",
        ));
    }
    if config.personal_roots.len() > 16
        || config.personal_roots.iter().any(|root| !root.is_absolute())
    {
        return Err(StudioError::new(
            "INVALID_INPUT",
            "个人库路径无效",
            "使用最多 16 个明确授权的绝对路径",
        ));
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    for root in &config.personal_roots {
        let canonical = root.canonicalize()?;
        if !canonical.is_dir()
            || roots
                .iter()
                .any(|existing| canonical.starts_with(existing) || existing.starts_with(&canonical))
        {
            return Err(StudioError::new(
                "SCOPE_CONFLICT",
                root.display().to_string(),
                "个人库必须是存在且相互不重叠的目录",
            ));
        }
        roots.push(canonical);
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod lock_tests {
    use super::*;

    #[test]
    fn releasing_workspace_lock_does_not_wait_for_inherited_descriptors() {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir(directory.path().join(".pm-studio")).unwrap();
        let lock = acquire_lock(directory.path()).unwrap();
        // dup 与 fork 继承句柄共享 open file description；模拟子进程尚未 exec。
        let inherited = lock.0.try_clone().unwrap();
        assert_eq!(
            acquire_lock(directory.path()).err().unwrap().code,
            "WORKSPACE_BUSY"
        );
        drop(lock);
        let next_request = acquire_lock(directory.path());
        drop(inherited);
        assert!(
            next_request.is_ok(),
            "请求结束必须释放锁，不能等待无关子进程关闭继承句柄"
        );
    }
}
