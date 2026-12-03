//! 跨模块的稳定标识、修订、错误与文件变更契约。

use rmcp::schemars;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub type StudioResult<T> = Result<T, StudioError>;

/// 可序列化的领域错误，CLI 与 MCP 使用相同结构。
#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
pub struct StudioError {
    pub code: String,
    pub message: String,
    pub affected_refs: Vec<String>,
    pub retryable: bool,
    pub next_action: String,
}

impl StudioError {
    /// 构造带恢复提示的错误，保留具体对象供宿主处理。
    pub fn new(code: &str, message: impl Into<String>, next_action: &str) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            affected_refs: Vec::new(),
            retryable: matches!(code, "REVISION_CONFLICT" | "WORKSPACE_BUSY"),
            next_action: next_action.into(),
        }
    }
}

impl std::fmt::Display for StudioError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for StudioError {}
impl From<std::io::Error> for StudioError {
    fn from(error: std::io::Error) -> Self {
        Self::new(
            "IO_ERROR",
            error.to_string(),
            "检查文件路径、权限与可用空间后重试",
        )
    }
}
impl From<serde_json::Error> for StudioError {
    fn from(error: serde_json::Error) -> Self {
        Self::new("INVALID_INPUT", error.to_string(), "按工具 schema 修正输入")
    }
}

/// 对原始字节计算内容摘要，所有修订和验证共用该算法。
pub fn digest(content: &[u8]) -> String {
    format!("{:x}", Sha256::digest(content))
}

/// ID 仅用于记录身份，禁止通过 ID 拼接任意路径。
pub fn validate_id(id: &str) -> StudioResult<()> {
    if id.is_empty()
        || id.len() > 100
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    {
        return Err(StudioError::new(
            "INVALID_ID",
            id,
            "使用 1 至 100 位英文、数字、短横线或下划线",
        ));
    }
    Ok(())
}

/// 用户可审阅的单文件变更，只允许相对当前工作区的受管理路径。
#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileChange {
    pub path: String,
    pub content: String,
}

/// 一组变更绑定读取修订和操作 ID，用于冲突检测与幂等提交。
#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeSet {
    pub operation_id: String,
    pub expected_revision: String,
    pub reason: String,
    pub changes: Vec<FileChange>,
}

/// 提交回执在重复操作时原样返回。
#[derive(Debug, Clone, Serialize, Deserialize, rmcp::schemars::JsonSchema)]
pub struct CommitReceipt {
    pub operation_id: String,
    pub revision: String,
    pub paths: Vec<String>,
}
