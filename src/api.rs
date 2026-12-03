//! CLI 与 MCP 共用的类型化请求边界和操作去重。

use crate::{
    capabilities::{self, HostCapability},
    contracts::{ChangeSet, FileChange, StudioError, StudioResult, digest},
    delivery::{self, CheckReport},
    memory::{self, KnowledgeRecord},
    workflow::{self, Stage, StageResult, TaskContract, TaskStatus},
    workspace::{ProjectConfig, Workspace},
};
use rmcp::{
    model::Tool,
    schemars::{self, JsonSchema},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Empty {}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenInput {
    pub initialize: Option<ProjectConfig>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchInput {
    pub query: String,
    pub limit: usize,
    pub budget: usize,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdInput {
    pub id: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MethodSearch {
    pub query: String,
    pub limit: usize,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MethodRead {
    pub id: String,
    pub version: Option<String>,
    pub reference: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mutation<T> {
    pub operation_id: String,
    pub expected_revision: String,
    pub input: T,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StartInput {
    pub id: String,
    pub contract: TaskContract,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckpointInput {
    pub id: String,
    pub task_revision: u64,
    pub stage: Stage,
    pub result: StageResult,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviseInput {
    pub id: String,
    pub task_revision: u64,
    pub contract: TaskContract,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatusInput {
    pub id: String,
    pub task_revision: u64,
    pub status: TaskStatus,
    pub reason: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FinishInput {
    pub id: String,
    pub task_revision: u64,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangesInput {
    pub operation_id: String,
    pub expected_revision: String,
    pub reason: String,
    pub records: Vec<KnowledgeRecord>,
    pub artifacts: Vec<FileChange>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckInput {
    pub id: String,
    pub reports: Vec<CheckReport>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImpactInput {
    pub changed: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapabilityInput {
    pub needs: Vec<String>,
    pub available: Vec<HostCapability>,
    #[serde(default)]
    pub setup_plans: Vec<capabilities::SetupPlan>,
}

/// Schema 与分发从同一个请求枚举生成，避免两份接口定义漂移。
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "tool",
    content = "arguments",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Request {
    /// 按规格条款校验代码位置和实际测试报告，保存采纳决定的关联。
    AlignmentCheck(delivery::alignment::AlignmentInput),
    /// 为已注册个人知识库准备经验和来源快照，保存可重试的沉淀计划。
    ExperiencePrepare(Mutation<memory::experience::ExperienceInput>),
    /// 执行已准备的跨库沉淀，分别提交目标知识和项目回执，中断后可重复调用。
    ExperienceApply(IdInput),
    /// 只读发现 V1 配置、产物和字段，冲突时要求显式选择，返回可导入批次。
    ImportDiscover(crate::workspace::migration::discovery::DiscoverInput),
    /// 读取 V1 文本原文并生成可审阅导入计划，用 changes_apply 提交。
    ImportPrepare(crate::workspace::migration::ImportInput),
    /// 核对用户意图和演示假设，将 Demo 工作区转为持续项目。
    ProjectPromote(Mutation<crate::workspace::migration::PromoteInput>),
    /// 打开绑定的本地工作区。首次初始化时填写 initialize，已有项目传 null。
    ProjectOpen(OpenInput),
    /// 按目标检索项目与个人知识。先执行此步骤再展开模型知识或外部研究。
    ContextSearch(SearchInput),
    /// 按稳定 ID 读取完整知识、来源和摘要。
    ContextRead(IdInput),
    /// 按目标搜索方法摘要，正文通过 method_read 按需读取。
    MethodSearch(MethodSearch),
    /// 读取指定方法及固定版本的操作材料。
    MethodRead(MethodRead),
    /// 创建三维任务并检索内部知识。写入返回可重复的回执，随后 task_resume。
    TaskStart(Mutation<StartInput>),
    /// 读取任务、过期输入及下一步所需材料。
    TaskResume(IdInput),
    /// 列出持久任务，换会话时用稳定 ID 接续。
    TaskList(Empty),
    /// 保存当前阶段的真实结果，检查来源与综合结构。
    TaskCheckpoint(Mutation<CheckpointInput>),
    /// 修订目标或范围，使旧阶段失效并从内部知识重新开始。
    TaskRevise(Mutation<ReviseInput>),
    /// 保存等待、失败、取消或恢复状态及原因。
    TaskStatus(Mutation<StatusInput>),
    /// 仅在全部阶段、逐条验收和实际产物检查通过后完成任务。
    TaskFinish(Mutation<FinishInput>),
    /// 准备知识和产物变更，返回完整预览。记录由领域校验，禁止直接写任务状态。
    ChangesPrepare(ChangesInput),
    /// 应用已审阅的变更预览，input.id 为准备操作的 ID。
    ChangesApply(Mutation<IdInput>),
    /// 为已生成产物登记来源摘要和必须执行的检查。
    ArtifactRegister(Mutation<delivery::RegisterInput>),
    /// 检查文件并保存宿主的真实执行证据。
    ArtifactCheck(Mutation<CheckInput>),
    /// 查询内容与来源是否过期，以及仍缺失或失败的检查。
    ArtifactStatus(IdInput),
    /// 根据真实引用计算受影响知识和产物。
    Impact(ImpactInput),
    /// 检查知识的格式、断链、替代与冲突。
    KnowledgeHealth(Empty),
    /// 将本次实际可用工具按能力类别匹配，并列出缺失能力。
    CapabilityMatch(CapabilityInput),
}

/// 返回与实际反序列化入口一致的 MCP schemas。
pub fn tools() -> StudioResult<Vec<Tool>> {
    let schema = serde_json::to_value(schemars::schema_for!(Request))?;
    let variants = schema["oneOf"]
        .as_array()
        .ok_or_else(|| StudioError::new("SCHEMA_ERROR", "缺少请求分支", "检查 schema 生成器"))?;
    let mut tools = Vec::new();
    for variant in variants {
        let name = variant["properties"]["tool"]["const"]
            .as_str()
            .ok_or_else(|| StudioError::new("SCHEMA_ERROR", "缺少工具名", "检查 schema 生成器"))?;
        let mut input = variant["properties"]["arguments"].clone();
        if let Some(reference) = input["$ref"].as_str() {
            let key = reference.strip_prefix("#/$defs/").ok_or_else(|| {
                StudioError::new("SCHEMA_ERROR", reference, "仅支持本地 schema 引用")
            })?;
            input = schema["$defs"][key].clone();
        }
        let mut definitions = serde_json::Map::new();
        let mut pending = schema_references(&input);
        while let Some(key) = pending.pop() {
            if definitions.contains_key(&key) {
                continue;
            }
            let definition = schema["$defs"]
                .get(&key)
                .ok_or_else(|| StudioError::new("SCHEMA_ERROR", &key, "修复缺失的 schema 引用"))?
                .clone();
            pending.extend(schema_references(&definition));
            definitions.insert(key, definition);
        }
        if !definitions.is_empty() {
            input["$defs"] = Value::Object(definitions);
        }
        let object = input
            .as_object()
            .ok_or_else(|| StudioError::new("SCHEMA_ERROR", name, "输入 schema 必须为对象"))?
            .clone();
        tools.push(Tool::new(
            name.to_owned(),
            variant["description"].as_str().unwrap_or(name).to_owned(),
            object,
        ));
    }
    Ok(tools)
}

fn schema_references(value: &Value) -> Vec<String> {
    match value {
        Value::Object(object) => object
            .iter()
            .flat_map(|(key, value)| {
                if key == "$ref" {
                    value
                        .as_str()
                        .and_then(|value| value.strip_prefix("#/$defs/"))
                        .map(str::to_owned)
                        .into_iter()
                        .collect()
                } else {
                    schema_references(value)
                }
            })
            .collect(),
        Value::Array(items) => items.iter().flat_map(schema_references).collect(),
        _ => Vec::new(),
    }
}

/// 边界先解析所有类型和未知字段，再打开工作区产生副作用。
pub fn execute(root: &Path, name: &str, arguments: Value) -> StudioResult<Value> {
    if serde_json::to_vec(&arguments)?.len() > 8 * 1024 * 1024 {
        return Err(StudioError::new("SIZE_LIMIT", "请求超过 8 MiB", "拆分输入"));
    }
    let request: Request = serde_json::from_value(json!({"tool":name,"arguments":arguments}))?;
    match request {
        Request::MethodSearch(input) => return capabilities::search(&input.query, input.limit),
        Request::MethodRead(input) => {
            return capabilities::read(
                &input.id,
                input.version.as_deref(),
                input.reference.as_deref(),
            );
        }
        Request::CapabilityMatch(input) => {
            return capabilities::match_tools(input.needs, input.available, input.setup_plans);
        }
        Request::ProjectOpen(input) => {
            return match input.initialize {
                Some(config) => Ok(serde_json::to_value(Workspace::initialize(root, config)?)?),
                None => Ok(serde_json::to_value(Workspace::open(root)?.snapshot()?)?),
            };
        }
        Request::ExperienceApply(input) => return memory::experience::apply(root, &input.id),
        _ => {}
    }
    let mut workspace = Workspace::open(root)?;
    match request {
        Request::AlignmentCheck(input) => delivery::alignment::check(&workspace, input),
        Request::ExperiencePrepare(input) => {
            mutate(&mut workspace, name, input, memory::experience::prepare)
        }
        Request::ImportPrepare(input) => crate::workspace::migration::prepare(&workspace, input),
        Request::ImportDiscover(input) => {
            crate::workspace::migration::discovery::discover(&workspace, input)
        }
        Request::ProjectPromote(input) => mutate(
            &mut workspace,
            name,
            input,
            crate::workspace::migration::promote,
        ),
        Request::ContextSearch(input) => Ok(serde_json::to_value(memory::retrieve(
            &workspace,
            &input.query,
            input.limit,
            input.budget,
        )?)?),
        Request::ContextRead(input) => {
            let hit = memory::records(&workspace)?
                .remove(&input.id)
                .ok_or_else(|| {
                    StudioError::new(
                        "RECORD_NOT_FOUND",
                        input.id,
                        "先用 context_search 查询可用记录",
                    )
                })?;
            Ok(serde_json::to_value(hit)?)
        }
        Request::TaskResume(input) => workflow::resume(&workspace, &input.id),
        Request::TaskList(_) => {
            let mut tasks = Vec::new();
            for path in workspace.files(".pm-studio/runs")? {
                if path.ends_with(".json") {
                    let task: workflow::Task = serde_json::from_str(&workspace.read(&path)?)?;
                    tasks.push(json!({"id":task.id,"goal":task.contract.goal,"status":task.status,"stage":task.stage,"revision":task.revision}));
                }
            }
            Ok(json!({"tasks":tasks}))
        }
        Request::TaskStart(input) => mutate(
            &mut workspace,
            name,
            input,
            |workspace, input, operation| {
                workflow::start(workspace, &input.id, input.contract, operation)
            },
        ),
        Request::TaskCheckpoint(input) => mutate(
            &mut workspace,
            name,
            input,
            |workspace, input, operation| {
                workflow::checkpoint(
                    workspace,
                    &input.id,
                    input.task_revision,
                    input.stage,
                    input.result,
                    operation,
                )
            },
        ),
        Request::TaskRevise(input) => mutate(
            &mut workspace,
            name,
            input,
            |workspace, input, operation| {
                workflow::revise(
                    workspace,
                    &input.id,
                    input.task_revision,
                    input.contract,
                    operation,
                )
            },
        ),
        Request::TaskStatus(input) => mutate(
            &mut workspace,
            name,
            input,
            |workspace, input, operation| {
                workflow::set_status(
                    workspace,
                    &input.id,
                    input.task_revision,
                    input.status,
                    input.reason,
                    operation,
                )
            },
        ),
        Request::TaskFinish(input) => mutate(
            &mut workspace,
            name,
            input,
            |workspace, input, operation| {
                workflow::finish(workspace, &input.id, input.task_revision, operation)
            },
        ),
        Request::ChangesPrepare(input) => {
            let mut changes = memory::prepare_records(&workspace, input.records)?;
            for artifact in input.artifacts {
                if !artifact
                    .path
                    .starts_with(&workspace.data_path("artifacts/"))
                {
                    return Err(StudioError::new(
                        "PATH_REJECTED",
                        artifact.path,
                        "公开文件变更仅接受 artifacts 目录下产物",
                    ));
                }
                changes.push(artifact);
            }
            workspace.prepare(&ChangeSet {
                operation_id: input.operation_id,
                expected_revision: input.expected_revision,
                reason: input.reason,
                changes,
            })
        }
        Request::ChangesApply(input) => mutate(
            &mut workspace,
            name,
            input,
            |workspace, input, operation| {
                crate::contracts::validate_id(&input.id)?;
                let mut change: ChangeSet = serde_json::from_str(
                    &workspace.read(&format!(".pm-studio/prepared/{}.json", input.id))?,
                )?;
                change.operation_id = operation.into();
                Ok(serde_json::to_value(workspace.commit(change)?)?)
            },
        ),
        Request::ArtifactRegister(input) => mutate(&mut workspace, name, input, delivery::register),
        Request::ArtifactCheck(input) => mutate(
            &mut workspace,
            name,
            input,
            |workspace, input, operation| {
                delivery::check(workspace, &input.id, input.reports, operation)
            },
        ),
        Request::ArtifactStatus(input) => delivery::status(&workspace, &input.id),
        Request::Impact(input) => delivery::impact(&workspace, input.changed),
        Request::KnowledgeHealth(_) => memory::health(&workspace),
        _ => Err(StudioError::new(
            "UNKNOWN_TOOL",
            name,
            "使用 tools 查看支持接口",
        )),
    }
}

fn mutate<T: Serialize>(
    workspace: &mut Workspace,
    tool: &str,
    request: Mutation<T>,
    operation: impl FnOnce(&Workspace, T, &str) -> StudioResult<Value>,
) -> StudioResult<Value> {
    let fingerprint = digest(&serde_json::to_vec(
        &json!({"tool":tool,"request":request}),
    )?);
    if let Some(receipt) = workspace.begin_operation(
        &request.operation_id,
        fingerprint,
        &request.expected_revision,
    )? {
        return Ok(serde_json::to_value(receipt)?);
    }
    operation(workspace, request.input, &request.operation_id)?;
    Ok(serde_json::to_value(
        workspace.receipt(&request.operation_id)?,
    )?)
}
