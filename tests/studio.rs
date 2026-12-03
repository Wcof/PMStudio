use pm_studio::{api, contracts::digest, workspace::Workspace};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};
use tempfile::TempDir;

struct Project {
    directory: TempDir,
    operation: usize,
}

impl Project {
    fn new() -> Self {
        Self::with_mode("project")
    }
    fn with_mode(mode: &str) -> Self {
        let directory = tempfile::tempdir().unwrap();
        api::execute(directory.path(), "project_open", json!({"initialize":{"schema_version":1,"id":"shop","name":"商城","mode":mode,"data_root":"product/pm","personal_roots":[]}})).unwrap();
        Self {
            directory,
            operation: 0,
        }
    }
    fn root(&self) -> &Path {
        self.directory.path()
    }
    fn call(&self, name: &str, args: Value) -> Value {
        api::execute(self.root(), name, args).unwrap()
    }
    fn revision(&self) -> String {
        self.call("project_open", json!({}))["revision"]
            .as_str()
            .unwrap()
            .into()
    }
    fn write(&mut self, name: &str, mut input: Value) -> Value {
        if name == "artifact_register" {
            let mut ids = input["inputs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_str().unwrap().to_owned())
                .collect::<Vec<_>>();
            let mut digests = serde_json::Map::new();
            while let Some(id) = ids.pop() {
                if digests.contains_key(&id) {
                    continue;
                }
                let record = self.call("context_read", json!({"id":id}));
                digests.insert(id, record["digest"].clone());
                ids.extend(
                    record["record"]["source_refs"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|id| id.as_str().unwrap().to_owned()),
                );
            }
            input["input_digests"] = Value::Object(digests);
        }
        self.operation += 1;
        self.call(name, json!({"operation_id":format!("op-{}",self.operation),"expected_revision":self.revision(),"input":input}))
    }
    fn changes(&mut self, records: Vec<Value>, artifacts: Vec<Value>) {
        self.operation += 1;
        let id = format!("preview-{}", self.operation);
        self.call("changes_prepare", json!({"operation_id":id,"expected_revision":self.revision(),"reason":"测试要求的资料与产物","records":records,"artifacts":artifacts}));
        self.write("changes_apply", json!({"id":id}));
    }
    fn task(&self) -> Value {
        self.call("task_resume", json!({"id":"task"}))["task"].clone()
    }
    fn checkpoint(&mut self, stage: &str, result: Value) {
        self.write("task_checkpoint", json!({"id":"task","task_revision":self.task()["revision"],"stage":stage,"result":result}));
    }
}

fn source(id: &str, kind: &str, body: &str) -> Value {
    json!({"schema_version":1,"id":id,"title":body,"kind":"source","status":"proposed","source_refs":[],"relations":[],"rationale":"","revisit_when":null,"source":{"kind":kind,"locator":format!("session/{id}"),"captured_at":"2026-12-03","published_at":null,"access_status":"obtained"},"body":body})
}

fn decision(id: &str, supersedes: Option<&str>) -> Value {
    json!({"schema_version":1,"id":id,"title":"退货期限","kind":"decision","status":"accepted","source_refs":["user"],"relations":supersedes.map(|id|vec![json!({"kind":"supersedes","target":id})]).unwrap_or_default(),"rationale":"用户明确要求","revisit_when":null,"source":null,"body":format!("商城退货规则 {id}")})
}

fn contract(interaction: &str, scope: &str, strategy: &str) -> Value {
    json!({"goal":"商城退货规则","interaction":interaction,"scope":scope,"strategy":strategy,"artifacts":if interaction=="deliver"{vec!["spec"]}else{vec![]},"acceptance":["明确退货规则"],"authorization_basis":"用户请求","context_refs":["user"]})
}

fn result() -> Value {
    json!({"summary":"完成该阶段业务分析","source_refs":["model"],"evidence":[],"unresolved":[]})
}

fn assessment() -> Value {
    json!({"questions":["退货期限如何确定"],"domain_model":"用户、商品、订单、支付、履约和售后","model_sources":["model"],"external_sources":[],"options":["7 天","15 天"],"recommendation":"按本项目要求采用 15 天","conflicts":[],"search_limitations":["本用例仅验证已给规则，真实外部研究单独验收"]})
}

#[test]
fn eight_task_contracts_complete_through_public_api() {
    for interaction in ["discuss", "deliver"] {
        for scope in ["demo", "project"] {
            for strategy in ["model_first", "search_first"] {
                let mut project = Project::with_mode(scope);
                project.changes(
                    vec![
                        source("user", "user_statement", "商城退货期限 15 天"),
                        source("model", "model_inference", "商城售后模型与异常"),
                    ],
                    vec![],
                );
                project.write(
                    "task_start",
                    json!({"id":"task","contract":contract(interaction,scope,strategy)}),
                );
                assert_eq!(project.task()["stage"], "knowledge");
                project.checkpoint("knowledge", result());
                let mut synthesis = result();
                synthesis["assessment"] = assessment();
                synthesis["acceptance"] =
                    json!([{"criterion":"明确退货规则","evidence_refs":["user"]}]);
                project.checkpoint("synthesis", synthesis);
                if interaction == "deliver" {
                    project.changes(vec![],vec![json!({"path":"product/pm/artifacts/spec.md","content":"# 售后规则\n签收后 15 天内申请退货。"})]);
                    project.write("artifact_register",json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user","model"],"checks":[]}));
                    project.checkpoint("delivery", result());
                    assert!(
                        !project.call("artifact_status", json!({"id":"spec"}))["passed"]
                            .as_bool()
                            .unwrap()
                    );
                    project.write("artifact_check", json!({"id":"spec","reports":[]}));
                    project.checkpoint("validation", result());
                }
                project.write(
                    "task_finish",
                    json!({"id":"task","task_revision":project.task()["revision"]}),
                );
                assert_eq!(project.task()["status"], "completed");
                assert!(project.root().join("product/pm/handoffs/task.md").is_file());
            }
        }
    }
}

#[test]
fn retries_are_idempotent_and_conflicting_reuse_fails() {
    let mut project = Project::new();
    project.changes(vec![source("user", "user_statement", "商城")], vec![]);
    let request = json!({"operation_id":"start","expected_revision":project.revision(),"input":{"id":"task","contract":contract("discuss","project","model_first")}});
    let first = project.call("task_start", request.clone());
    assert_eq!(first, project.call("task_start", request.clone()));
    let mut changed = request;
    changed["input"]["contract"]["goal"] = json!("新目标");
    assert_eq!(
        api::execute(project.root(), "task_start", changed)
            .unwrap_err()
            .code,
        "OPERATION_CONFLICT"
    );
}

#[test]
fn stale_inputs_block_progress_and_revise_rebuilds_context() {
    let mut project = Project::new();
    project.changes(
        vec![
            source("user", "user_statement", "商城"),
            source("model", "model_inference", "商城规则"),
        ],
        vec![],
    );
    project.write(
        "task_start",
        json!({"id":"task","contract":contract("discuss","project","model_first")}),
    );
    let path = project.root().join("product/pm/sources/user.md");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(path, format!("{text}\n新增规则")).unwrap();
    let request = json!({"operation_id":"stale","expected_revision":project.revision(),"input":{"id":"task","task_revision":1,"stage":"knowledge","result":result()}});
    assert_eq!(
        api::execute(project.root(), "task_checkpoint", request)
            .unwrap_err()
            .code,
        "STALE_INPUT"
    );
    project.write("task_revise",json!({"id":"task","task_revision":1,"contract":contract("discuss","project","model_first")}));
    assert!(project.task()["inputs"].as_object().unwrap().is_empty());
    project.checkpoint("context", result());
    project.checkpoint("knowledge", result());
}

#[test]
fn invalid_inputs_cannot_write_internal_state_or_escape_root() {
    let project = Project::new();
    for path in [
        "../outside.md",
        "product/pm/artifacts/../../../../outside.md",
        ".pm-studio/runs/fake.json",
        "product/pm/artifacts/.pm-studio-write-hidden",
    ] {
        let request = json!({"operation_id":"invalid","expected_revision":project.revision(),"reason":"test","records":[],"artifacts":[{"path":path,"content":"bad"}]});
        assert_eq!(
            api::execute(project.root(), "changes_prepare", request)
                .unwrap_err()
                .code,
            "PATH_REJECTED"
        );
    }
    assert_eq!(
        api::execute(project.root(), "project_open", json!({"unexpected":true}))
            .unwrap_err()
            .code,
        "INVALID_INPUT"
    );
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(
            outside.path(),
            project.root().join("product/pm/artifacts/link"),
        )
        .unwrap();
        assert_eq!(
            api::execute(project.root(), "project_open", json!({}))
                .unwrap_err()
                .code,
            "PATH_REJECTED"
        );
    }
}

#[test]
fn supersession_invalidates_transitive_artifacts_and_preserves_history() {
    let mut project = Project::new();
    project.changes(
        vec![
            source("user", "user_statement", "商城"),
            decision("old", None),
        ],
        vec![json!({"path":"product/pm/artifacts/spec.md","content":"商城规则"})],
    );
    project.write("artifact_register",json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["old"],"checks":[]}));
    project.write("artifact_check", json!({"id":"spec","reports":[]}));
    assert_eq!(
        project.call("artifact_status", json!({"id":"spec"}))["passed"],
        true
    );
    project.changes(vec![decision("new", Some("old"))], vec![]);
    assert_eq!(
        project.call("context_read", json!({"id":"old"}))["record"]["status"],
        "superseded"
    );
    assert_eq!(
        project.call("artifact_status", json!({"id":"spec"}))["passed"],
        false
    );
    assert_eq!(
        project.call("impact", json!({"changed":["old"]}))["artifacts"],
        json!(["spec"])
    );
}

#[test]
fn workspace_lock_and_prepared_revision_protect_concurrent_writes() {
    let project = Project::new();
    let lock = Workspace::open(project.root()).unwrap();
    assert_eq!(
        Workspace::open(project.root()).err().unwrap().code,
        "WORKSPACE_BUSY"
    );
    drop(lock);
    project.call("changes_prepare",json!({"operation_id":"preview","expected_revision":project.revision(),"reason":"test","records":[],"artifacts":[{"path":"product/pm/artifacts/test.md","content":"first"}]}));
    fs::write(
        project.root().join("product/pm/artifacts/external.md"),
        "external edit",
    )
    .unwrap();
    let request = json!({"operation_id":"apply","expected_revision":project.revision(),"input":{"id":"preview"}});
    assert_eq!(
        api::execute(project.root(), "changes_apply", request)
            .unwrap_err()
            .code,
        "REVISION_CONFLICT"
    );
    assert!(!project.root().join("product/pm/artifacts/test.md").exists());
}

#[test]
fn incomplete_transaction_recovers_and_external_conflict_is_preserved() {
    for conflict in [false, true] {
        let project = Project::new();
        let request = json!({"operation_id":"crash","expected_revision":project.revision(),"reason":"interrupted write","changes":[{"path":"product/pm/artifacts/a.md","content":"new a"},{"path":"product/pm/artifacts/b.md","content":"new b"}]});
        fs::write(project.root().join(".pm-studio/transactions/crash.json"),serde_json::to_vec(&json!({"request":request,"request_digest":digest(&serde_json::to_vec(&request).unwrap()),"before":{"product/pm/artifacts/a.md":null,"product/pm/artifacts/b.md":null},"receipt":null})).unwrap()).unwrap();
        fs::write(
            project.root().join("product/pm/artifacts/a.md"),
            if conflict { "external" } else { "new a" },
        )
        .unwrap();
        if conflict {
            assert_eq!(
                Workspace::open(project.root()).err().unwrap().code,
                "RECOVERY_CONFLICT"
            );
            assert_eq!(
                fs::read_to_string(project.root().join("product/pm/artifacts/a.md")).unwrap(),
                "external"
            );
            assert!(!project.root().join("product/pm/artifacts/b.md").exists());
        } else {
            let workspace = Workspace::open(project.root()).unwrap();
            assert_eq!(
                workspace.read("product/pm/artifacts/b.md").unwrap(),
                "new b"
            );
            assert_eq!(workspace.receipt("crash").unwrap().paths.len(), 2);
        }
    }
}

#[test]
fn cli_and_real_stdio_mcp_share_schemas_and_errors() {
    let directory = tempfile::tempdir().unwrap();
    let binary = env!("CARGO_BIN_EXE_pm-studio");
    let output = Command::new(binary).args(["--version"]).output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        format!("pm-studio {}", env!("CARGO_PKG_VERSION"))
    );
    let mut child = Command::new(binary)
        .args(["--root", directory.path().to_str().unwrap(), "serve"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if sender.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"studio-test","version":"1"}}})).unwrap();
    let initialize: Value =
        serde_json::from_str(&receiver.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap();
    assert_eq!(initialize["result"]["serverInfo"]["name"], "pm-studio");
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}})
    )
    .unwrap();
    let listed: Value =
        serde_json::from_str(&receiver.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap();
    assert_eq!(
        listed["result"]["tools"].as_array().unwrap().len(),
        api::tools().unwrap().len()
    );
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"method_search","arguments":{"query":"商城需求","limit":5}}})).unwrap();
    let response: Value =
        serde_json::from_str(&receiver.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap();
    assert_ne!(response["result"]["isError"], true);
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"task_finish","arguments":{"invalid":true}}})).unwrap();
    let response: Value =
        serde_json::from_str(&receiver.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap();
    assert_eq!(response["result"]["isError"], true);
    let mut task_contract = contract("discuss", "project", "model_first");
    task_contract["context_refs"] = json!([]);
    let mut revision = Value::Null;
    for (id, name, mut arguments) in [
        (
            5,
            "project_open",
            json!({"initialize": {"schema_version": 1, "id": "mcp", "name": "MCP 写任务", "mode": "project", "data_root": "pm", "personal_roots": []}}),
        ),
        (
            6,
            "task_start",
            json!({"operation_id": "mcp-start", "expected_revision": "", "input": {"id": "mcp-task", "contract": task_contract}}),
        ),
        (7, "task_resume", json!({"id": "mcp-task"})),
    ] {
        if name == "task_start" {
            arguments["expected_revision"] = revision.clone();
        }
        writeln!(input, "{}", json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": arguments}})).unwrap();
        let response: Value =
            serde_json::from_str(&receiver.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap();
        assert_ne!(response["result"]["isError"], true, "{response}");
        let body: Value =
            serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        if name == "project_open" {
            revision = body["revision"].clone();
        }
        if name == "task_resume" {
            assert_eq!(body["task"]["status"], "running");
            assert_eq!(body["task"]["contract"]["goal"], "商城退货规则");
        }
    }
    drop(input);
    child.wait().unwrap();
}

#[test]
fn v1_discovery_resolves_custom_configuration_and_preserves_all_setup_fields() {
    let project = Project::new();
    fs::create_dir_all(project.root().join("legacy/specs/prd")).unwrap();
    fs::write(project.root().join("AGENTS.md"), "# 项目\n## PMSkill\n- 产物目录：`legacy/specs/`\n- 语言：中文\n- 知识库：~/notes\n- 自定义字段：保留\n## 其他\n- 产物目录：ignore\n").unwrap();
    fs::write(project.root().join("legacy/specs/.pmskill-setup.stamp"), "product_dir: legacy/specs/\nlanguage: 中文\nkb: ~/notes\nsetup_time: 2026-01-01\nagent_rules_file: AGENTS.md\npmcontext_exists: true\ncustom: retained\n").unwrap();
    fs::write(
        project.root().join("legacy/specs/pm-context.md"),
        "# PMContext\n## 概述\n商城\n",
    )
    .unwrap();
    fs::write(
        project.root().join("legacy/specs/prd/ai-prd.md"),
        "商城规格",
    )
    .unwrap();
    let before = project.revision();
    let report = project.call("import_discover", json!({}));
    assert_eq!(report["status"], "ready");
    assert_eq!(report["artifact_root"], "legacy/specs");
    assert_eq!(report["configurations"][0]["fields"]["自定义字段"], "保留");
    assert_eq!(report["configurations"][1]["fields"]["custom"], "retained");
    assert_eq!(report["files"].as_array().unwrap().len(), 4);
    assert_eq!(report["import_batches"][0].as_array().unwrap().len(), 4);
    assert_eq!(project.revision(), before);
    assert!(
        project.call("project_open", json!({}))["config"]["personal_roots"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn v1_discovery_reports_conflicts_and_rejects_unsafe_or_overlapping_paths() {
    let project = Project::new();
    for (file, root) in [("AGENTS.md", "legacy-a"), ("CLAUDE.md", "legacy-b")] {
        fs::write(
            project.root().join(file),
            format!("## PMSkill\n- 产物目录：{root}\n"),
        )
        .unwrap();
        fs::create_dir(project.root().join(root)).unwrap();
    }
    assert_eq!(
        project.call("import_discover", json!({}))["status"],
        "conflict"
    );
    assert_eq!(
        project.call("import_discover", json!({"rules_file":"AGENTS.md"}))["artifact_root"],
        "legacy-a"
    );
    for (path, code) in [
        ("../outside", "PATH_REJECTED"),
        ("product/pm", "IMPORT_SCOPE_OVERLAP"),
    ] {
        assert_eq!(
            api::execute(
                project.root(),
                "import_discover",
                json!({"artifact_root":path})
            )
            .unwrap_err()
            .code,
            code
        );
    }
    fs::write(
        project.root().join("legacy-a/.pmskill-setup.stamp"),
        "product_dir: legacy-b\n",
    )
    .unwrap();
    assert_eq!(
        project.call("import_discover", json!({"rules_file":"AGENTS.md"}))["status"],
        "conflict"
    );
    assert_eq!(
        project.call("import_discover", json!({"artifact_root":"legacy-a"}))["status"],
        "ready"
    );
    fs::write(
        project.root().join("legacy-a/.pmskill-setup.stamp"),
        "product_dir: [\n",
    )
    .unwrap();
    assert_eq!(
        api::execute(
            project.root(),
            "import_discover",
            json!({"artifact_root":"legacy-a"})
        )
        .unwrap_err()
        .code,
        "INVALID_IMPORT_CONFIG"
    );
}

#[test]
fn v1_template_mapping_preserves_decision_rows_assumptions_and_verified_records() {
    let mut project = Project::new();
    let original = "# PMContext\n## 购物车\n### 事实\n已支持商品列表\n### 规则\n每人限购 2 件\n### 验收\n超限提示\n## 决策日志\n| 决策点 | 最终选择 | 理由 | 来源 |\n|---|---|---|---|\n| 退货 | 7 天 | 历史要求 | PM |\n| 支付 | 模拟 | Demo | PM |\n## 假设清单与验证计划\n| 假设 | 置信度 | 验证方式 |\n|---|---|---|\n| 用户愿意购买 | 6 | 访谈 |\n## 代码示例\n```md\n## 假标题\n### 规则\n```\n";
    fs::write(project.root().join("legacy.md"), original).unwrap();
    let report = project.call("import_prepare", json!({"operation_id":"v1-fields","expected_revision":project.revision(),"paths":["legacy.md"],"captured_at":"2026-01-01"}));
    project.write("changes_apply", json!({"id":"v1-fields"}));
    let fields = report["report"]["sources"][0]["fields"].as_array().unwrap();
    assert_eq!(fields.len(), 7);
    assert_eq!(fields[0]["kind"], "observation");
    assert_eq!(fields[1]["kind"], "constraint");
    assert_eq!(fields[2]["kind"], "requirement");
    assert_eq!(fields[5]["kind"], "assumption");
    let id = fields[3]["id"].clone();
    let mut decision = project.call("context_read", json!({"id":id}))["record"].clone();
    assert!(
        decision["body"]
            .as_str()
            .unwrap()
            .contains("| 退货 | 7 天 | 历史要求 | PM |")
    );
    decision["status"] = json!("accepted");
    decision["rationale"] = json!("按用户已有要求核对");
    project.changes(vec![decision.clone()], vec![]);
    let source_id = report["report"]["sources"][0]["source_id"].clone();
    project.call("import_prepare", json!({"operation_id":"v1-repeat","expected_revision":project.revision(),"paths":["legacy.md"],"captured_at":"2026-12-03"}));
    project.write("changes_apply", json!({"id":"v1-repeat"}));
    assert_eq!(
        project.call("context_read", json!({"id":id}))["record"],
        decision
    );
    assert_eq!(
        project.call("context_read", json!({"id":source_id}))["record"]["source"]["captured_at"],
        "2026-01-01"
    );
    fs::write(
        project.root().join("legacy.md"),
        original.replace("7 天", "15 天"),
    )
    .unwrap();
    let changed = project.call("import_prepare", json!({"operation_id":"v1-changed","expected_revision":project.revision(),"paths":["legacy.md"],"captured_at":"2026-12-03"}));
    project.write("changes_apply", json!({"id":"v1-changed"}));
    assert_eq!(
        project.call("context_read", json!({"id":id}))["record"],
        decision
    );
    assert_ne!(changed["report"]["sources"][0]["fields"][3]["id"], id);
    assert_eq!(
        changed["report"]["sources"][0]["fields"][3]["status"],
        "proposed"
    );
}

#[test]
fn v1_import_is_repeatable_and_retains_unknown_content() {
    let mut project = Project::new();
    let original = "# PMContext\n\n原始背景\n\n## 用户场景\n买家申请退货。\n\n## 未知扩展\ncustom_field: untouched\n";
    fs::write(project.root().join("legacy.md"), original).unwrap();
    for index in 0..2 {
        let id = format!("import-{index}");
        let report=project.call("import_prepare",json!({"operation_id":id,"expected_revision":project.revision(),"paths":["legacy.md"],"captured_at":"2026-12-03"}));
        project.write("changes_apply", json!({"id":id}));
        let source_id = report["report"]["sources"][0]["source_id"].clone();
        assert_eq!(
            project.call("context_read", json!({"id":source_id}))["record"]["body"],
            original.trim()
        );
    }
    assert_eq!(
        fs::read_dir(project.root().join("product/pm/sources"))
            .unwrap()
            .count(),
        1
    );
    assert_eq!(
        fs::read_dir(project.root().join("product/pm/knowledge"))
            .unwrap()
            .count(),
        2
    );
    assert_eq!(
        fs::read_to_string(project.root().join("legacy.md")).unwrap(),
        original
    );
}

#[test]
fn personal_notes_are_searchable_and_experience_retries_after_target_setup() {
    let vault = tempfile::tempdir().unwrap();
    fs::write(
        vault.path().join("商城经验.md"),
        "商城售后应区分退款与退货。",
    )
    .unwrap();
    let directory = tempfile::tempdir().unwrap();
    api::execute(directory.path(),"project_open",json!({"initialize":{"schema_version":1,"id":"shop","name":"商城","mode":"project","data_root":"product/pm","personal_roots":[vault.path()]}})).unwrap();
    let mut project = Project {
        directory,
        operation: 0,
    };
    let hits = project.call(
        "context_search",
        json!({"query":"商城","limit":5,"budget":1000}),
    );
    assert!(
        hits["hits"][0]["path"]
            .as_str()
            .unwrap()
            .starts_with("personal:")
    );
    project.changes(
        vec![
            source("user", "user_statement", "请将商城经验沉淀到个人库"),
            source("model", "model_inference", "商城售后流程"),
        ],
        vec![],
    );
    project.write("experience_prepare",json!({"id":"returns-learning","personal_root":0,"source_refs":["model"],"title":"售后流程经验","body":"退款与退货分别建模。","authorization_ref":"user","captured_at":"2026-12-03","initialize_target":false}));
    assert_eq!(
        api::execute(
            project.root(),
            "experience_apply",
            json!({"id":"returns-learning"})
        )
        .unwrap_err()
        .code,
        "PROJECT_NOT_INITIALIZED"
    );
    assert!(
        project
            .root()
            .join("product/pm/exports/returns-learning.json")
            .is_file()
    );
    api::execute(vault.path(),"project_open",json!({"initialize":{"schema_version":1,"id":"personal","name":"个人库","mode":"project","data_root":"pm-studio","personal_roots":[]}})).unwrap();
    let first = project.call("experience_apply", json!({"id":"returns-learning"}));
    assert!(first["receipt"].is_object());
    assert_eq!(
        first,
        project.call("experience_apply", json!({"id":"returns-learning"}))
    );
    let learned = api::execute(
        vault.path(),
        "context_read",
        json!({"id":"returns-learning"}),
    )
    .unwrap();
    assert_eq!(learned["record"]["body"], "退款与退货分别建模。");
    assert_eq!(
        fs::read_to_string(vault.path().join("商城经验.md")).unwrap(),
        "商城售后应区分退款与退货。"
    );
}

#[test]
fn experience_resume_after_target_commit_preserves_receipt_and_rejects_id_collision() {
    let vault = tempfile::tempdir().unwrap();
    let directory = tempfile::tempdir().unwrap();
    api::execute(directory.path(), "project_open", json!({"initialize":{"schema_version":1,"id":"shop","name":"商城","mode":"project","data_root":"product/pm","personal_roots":[vault.path()]}})).unwrap();
    let mut project = Project {
        directory,
        operation: 0,
    };
    project.changes(
        vec![
            source("user", "user_statement", "沉淀经验"),
            source("model", "model_inference", "退款流程"),
        ],
        vec![],
    );
    project.write("experience_prepare", json!({"id":"refunds","personal_root":0,"source_refs":["model"],"title":"退款经验","body":"退款前核对订单","authorization_ref":"user","captured_at":"2026-12-03","initialize_target":true}));
    let completed = project.call("experience_apply", json!({"id":"refunds"}));
    let target_revision =
        api::execute(vault.path(), "project_open", json!({})).unwrap()["revision"].clone();
    // 重建真实中断边界，目标已提交，源项目仍只有待提交计划且没有完成事务。
    let mut interrupted = completed.clone();
    interrupted["receipt"] = Value::Null;
    fs::write(
        project.root().join("product/pm/exports/refunds.json"),
        serde_json::to_vec(&interrupted).unwrap(),
    )
    .unwrap();
    fs::remove_file(project.root().join(format!(
        ".pm-studio/transactions/export-done-{}.json",
        &digest(b"refunds")[..24]
    )))
    .unwrap();
    let resumed = project.call("experience_apply", json!({"id":"refunds"}));
    assert_eq!(resumed["receipt"], completed["receipt"]);
    assert_eq!(
        api::execute(vault.path(), "project_open", json!({})).unwrap()["revision"],
        target_revision
    );

    let second = tempfile::tempdir().unwrap();
    api::execute(second.path(), "project_open", json!({"initialize":{"schema_version":1,"id":"other-shop","name":"另一商城","mode":"project","data_root":"product/pm","personal_roots":[vault.path()]}})).unwrap();
    let mut another = Project {
        directory: second,
        operation: 0,
    };
    another.changes(
        vec![source("user", "user_statement", "沉淀另一经验")],
        vec![],
    );
    another.write("experience_prepare", json!({"id":"refunds","personal_root":0,"source_refs":["user"],"title":"不同经验","body":"另一种业务规则","authorization_ref":"user","captured_at":"2026-12-03","initialize_target":false}));
    assert_eq!(
        api::execute(another.root(), "experience_apply", json!({"id":"refunds"}))
            .unwrap_err()
            .code,
        "EXPORT_TARGET_CONFLICT"
    );
    assert_eq!(
        api::execute(vault.path(), "context_read", json!({"id":"refunds"})).unwrap()["record"]["body"],
        "退款前核对订单"
    );
}

#[test]
fn demo_promotion_requires_user_basis_and_assumption_review() {
    let directory = tempfile::tempdir().unwrap();
    api::execute(directory.path(),"project_open",json!({"initialize":{"schema_version":1,"id":"shop","name":"商城","mode":"demo","data_root":"product/pm","personal_roots":[]}})).unwrap();
    let mut project = Project {
        directory,
        operation: 0,
    };
    let mut assumption = decision("mock-payment", None);
    assumption["kind"] = json!("assumption");
    assumption["status"] = json!("proposed");
    project.changes(
        vec![
            source("user", "user_statement", "Demo 转持续维护"),
            assumption,
        ],
        vec![],
    );
    let request = json!({"operation_id":"promote-missing","expected_revision":project.revision(),"input":{"basis_ref":"user","reviewed_assumptions":[],"reason":"持续维护"}});
    assert_eq!(
        api::execute(project.root(), "project_promote", request)
            .unwrap_err()
            .code,
        "ASSUMPTION_REVIEW_REQUIRED"
    );
    project.write("project_promote",json!({"basis_ref":"user","reviewed_assumptions":["mock-payment"],"reason":"用户确认长期维护，支付仍为演示假设"}));
    assert_eq!(
        project.call("project_open", json!({}))["config"]["mode"],
        "project"
    );
}

#[test]
fn prototype_content_requires_renderable_business_text_and_controls() {
    use pm_studio::delivery::prototype::{PrototypePlan, inspect};
    let plan: PrototypePlan = serde_json::from_value(json!({"design_basis":"商城","tokens":{"text":"#111"},"pages":[
        {"id":"shop","primary_job":"购买商品","trace_refs":["user"],"required_text":["茶杯"],"actions":["购买"],"states":["有库存"]}
    ]})).unwrap();
    for content in [
        "<section data-trace-page='shop'><script>茶杯</script><button data-trace-ref='user'>购买</button></section>",
        "<section data-trace-page='shop'><div hidden><article data-trace-ref='user'>茶杯</article></div></section>",
        "<section data-trace-page='shop'><article aria-hidden='true' data-trace-ref='user'>茶杯</article></section>",
    ] {
        assert!(!inspect(content, &plan).unwrap().is_empty());
    }
    assert!(inspect("<section data-trace-page='shop'><article data-trace-ref='user'>茶杯<button>购买</button></article></section>", &plan).unwrap().is_empty());
}

#[test]
fn prototype_bundle_checks_each_page_and_invalidates_when_supporting_files_change() {
    let mut project = Project::new();
    project.changes(vec![source("user", "user_statement", "商城原型")], vec![
        json!({"path":"product/pm/artifacts/index.html","content":"<main>商城入口</main>"}),
        json!({"path":"product/pm/artifacts/shop.html","content":"<section data-trace-page='shop'><article data-trace-ref='user'>茶杯<button>购买</button></article></section>"}),
        json!({"path":"product/pm/artifacts/checkout.html","content":"<section data-trace-page='checkout'><form data-trace-ref='user'>订单<button>提交</button></form></section>"}),
        json!({"path":"product/pm/artifacts/style.css","content":"body {color: #111}"}),
        json!({"path":"product/pm/artifacts/review.txt","content":"独立评阅夹具，全部计划检查通过"}),
    ]);
    let register = json!({"id":"bundle","kind":"prototype","path":"product/pm/artifacts/index.html",
    "supporting_files":["product/pm/artifacts/style.css"],"prototype_pages":{"shop":"product/pm/artifacts/shop.html","checkout":"product/pm/artifacts/checkout.html"},
    "inputs":["user"],"checks":[],"prototype_plan":{"design_basis":"简洁商城","tokens":{"text":"#111"},"pages":[
        {"id":"shop","primary_job":"浏览商品","trace_refs":["user"],"required_text":["茶杯"],"actions":["购买"],"states":["库存充足"]},
        {"id":"checkout","primary_job":"提交订单","trace_refs":["user"],"required_text":["订单"],"actions":["提交"],"states":["提交成功"]}
    ]}});
    project.write("artifact_register", register.clone());
    let state = project.call("artifact_status", json!({"id":"bundle"}));
    let reports = ["browser_interaction","accessibility","business_content","visual"].into_iter().map(|check| json!({
        "check":check,"status":"passed","executor":"test-fixture-review","target_digest":state["manifest"]["artifact_digest"],
        "evidence":["product/pm/artifacts/review.txt"],"limitations":["此用例验证报告绑定，真实浏览器另行实测"]
    })).collect::<Vec<_>>();
    project.write("artifact_check", json!({"id":"bundle","reports":reports}));
    assert_eq!(
        project.call("artifact_status", json!({"id":"bundle"}))["passed"],
        true
    );
    fs::write(
        project.root().join("product/pm/artifacts/style.css"),
        "body {color: #fff}",
    )
    .unwrap();
    let changed = project.call("artifact_status", json!({"id":"bundle"}));
    assert_eq!(changed["passed"], false);
    assert!(
        changed["stale_inputs"]
            .as_array()
            .unwrap()
            .contains(&json!("product/pm/artifacts/style.css"))
    );
    assert_eq!(api::execute(project.root(), "artifact_check", json!({"operation_id":"stale-bundle","expected_revision":project.revision(),"input":{"id":"bundle","reports":[]}})).unwrap_err().code, "STALE_ARTIFACT");
    fs::write(
        project.root().join("product/pm/artifacts/checkout.html"),
        "<nav>订单</nav>",
    )
    .unwrap();
    project.write("artifact_register", register);
    project.write("artifact_check", json!({"id":"bundle","reports":[]}));
    let failed = project.call("artifact_status", json!({"id":"bundle"}));
    assert!(
        failed["missing_or_failed_checks"]
            .as_array()
            .unwrap()
            .contains(&json!("content"))
    );
}

#[test]
fn prototype_shell_and_missing_browser_evidence_cannot_pass() {
    let mut project = Project::new();
    project.changes(vec![source("user","user_statement","商城商品与购物车")],vec![json!({"path":"product/pm/artifacts/shop.html","content":"<section data-trace-page='shop'><span data-trace-ref='user'>TODO</span></section>"})]);
    let register = json!({"id":"demo","kind":"prototype","path":"product/pm/artifacts/shop.html","inputs":["user"],"checks":[],"prototype_plan":{"design_basis":"用户要求简洁商城","tokens":{"text":"#111111"},"pages":[{"id":"shop","primary_job":"浏览商品并加入购物车","trace_refs":["user"],"required_text":["茶杯"],"actions":["加入购物车"],"states":["购物车为空","已加入"]}]}});
    project.write("artifact_register", register.clone());
    project.write("artifact_check", json!({"id":"demo","reports":[]}));
    assert_eq!(
        project.call("artifact_status", json!({"id":"demo"}))["passed"],
        false
    );
    fs::write(project.root().join("product/pm/artifacts/shop.html"),"<section data-trace-page='shop'><article data-trace-ref='user'>茶杯<button>加入购物车</button></article></section>").unwrap();
    project.write("artifact_register", register);
    project.write("artifact_check", json!({"id":"demo","reports":[]}));
    let state = project.call("artifact_status", json!({"id":"demo"}));
    assert_eq!(state["passed"], false);
    assert!(
        state["missing_or_failed_checks"]
            .as_array()
            .unwrap()
            .contains(&json!("browser_interaction"))
    );
    assert!(
        !state["missing_or_failed_checks"]
            .as_array()
            .unwrap()
            .contains(&json!("content"))
    );
    let report = json!({"target_digest":state["manifest"]["artifact_digest"],"executor":"browser","check":"browser_interaction","status":"passed","evidence":["missing.json"],"limitations":[]});
    let request = json!({"operation_id":"fake-report","expected_revision":project.revision(),"input":{"id":"demo","reports":[report]}});
    assert_eq!(
        api::execute(project.root(), "artifact_check", request)
            .unwrap_err()
            .code,
        "IO_ERROR"
    );
}

#[test]
fn evidence_modification_invalidates_a_previous_check() {
    let mut project = Project::new();
    project.changes(
        vec![source("user", "user_statement", "商城规则")],
        vec![
            json!({"path":"product/pm/artifacts/spec.md","content":"商城规则"}),
            json!({"path":"product/pm/artifacts/review.txt","content":"逐条核对规则通过"}),
        ],
    );
    project.write("artifact_register",json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user"],"checks":["business_review"]}));
    let state = project.call("artifact_status", json!({"id":"spec"}));
    project.write("artifact_check",json!({"id":"spec","reports":[{"target_digest":state["manifest"]["artifact_digest"],"executor":"reviewer","check":"business_review","status":"passed","evidence":["product/pm/artifacts/review.txt"],"limitations":[]}]}));
    assert_eq!(
        project.call("artifact_status", json!({"id":"spec"}))["passed"],
        true
    );
    fs::write(
        project.root().join("product/pm/artifacts/review.txt"),
        "检查失败",
    )
    .unwrap();
    assert_eq!(
        project.call("artifact_status", json!({"id":"spec"}))["passed"],
        false
    );
}

#[test]
fn unavailable_sources_and_missing_acceptance_block_completion() {
    let mut project = Project::new();
    let mut missing = source("external", "external_observation", "访问失败");
    missing["source"]["access_status"] = json!("unavailable");
    project.changes(
        vec![
            source("user", "user_statement", "商城"),
            source("model", "model_inference", "商城"),
            missing,
        ],
        vec![],
    );
    project.write(
        "task_start",
        json!({"id":"task","contract":contract("discuss","project","search_first")}),
    );
    project.checkpoint("knowledge", result());
    let mut bad = result();
    bad["assessment"] = assessment();
    bad["assessment"]["external_sources"] = json!(["external"]);
    let request = json!({"operation_id":"bad-source","expected_revision":project.revision(),"input":{"id":"task","task_revision":2,"stage":"synthesis","result":bad}});
    assert_eq!(
        api::execute(project.root(), "task_checkpoint", request)
            .unwrap_err()
            .code,
        "UNVERIFIED_SOURCE"
    );
    let mut synthesis = result();
    synthesis["assessment"] = assessment();
    project.checkpoint("synthesis", synthesis);
    let request = json!({"operation_id":"finish","expected_revision":project.revision(),"input":{"id":"task","task_revision":project.task()["revision"]}});
    assert_eq!(
        api::execute(project.root(), "task_finish", request)
            .unwrap_err()
            .code,
        "ACCEPTANCE_INCOMPLETE"
    );
}

#[test]
fn package_contains_only_runtime_and_public_bootstrap_files() {
    let output = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "package",
            "--offline",
            "--locked",
            "--allow-dirty",
            "--list",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest = String::from_utf8(output.stdout).unwrap();
    for path in manifest.lines() {
        let runtime_directory = ["src/", "methods/", "adapters/", ".agents/skills/pm-studio/"]
            .iter()
            .any(|prefix| path.starts_with(prefix));
        let public_file = [
            ".cargo_vcs_info.json",
            "Cargo.toml",
            "Cargo.toml.orig",
            "Cargo.lock",
            "build.rs",
            "README.md",
            "README.en.md",
            "INSTALL.md",
            "LICENSE",
            "tests/studio.rs",
        ]
        .contains(&path);
        assert!(
            runtime_directory || public_file,
            "unexpected package file: {path}"
        );
    }
    assert!(
        manifest
            .lines()
            .any(|path| path == ".agents/skills/pm-studio/SKILL.md")
    );
}

#[test]
fn portable_skill_references_resolve_inside_distribution() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".agents/skills/pm-studio")
        .canonicalize()
        .unwrap();
    let entry = fs::read_to_string(root.join("SKILL.md")).unwrap();
    let metadata: serde_yaml_ng::Value =
        serde_yaml_ng::from_str(entry.split("---").nth(1).unwrap()).unwrap();
    assert_eq!(metadata["name"].as_str(), Some("pm-studio"));
    assert!(!metadata["description"].as_str().unwrap().is_empty());
    assert_ne!(metadata["disable-model-invocation"].as_bool(), Some(true));

    let mut directories = vec![root.clone()];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                directories.push(path);
                continue;
            }
            assert_eq!(path.extension().and_then(|ext| ext.to_str()), Some("md"));
            assert!(path.canonicalize().unwrap().starts_with(&root));
            let content = fs::read_to_string(&path).unwrap();
            for link in content.split("](").skip(1) {
                let target = link.split(')').next().unwrap();
                if target.starts_with("https://") || target.starts_with('#') {
                    continue;
                }
                let target = path.parent().unwrap().join(target);
                let resolved = target.canonicalize().unwrap_or_else(|error| {
                    panic!("{} -> {}: {error}", path.display(), target.display())
                });
                assert!(resolved.starts_with(&root));
                assert!(resolved.is_file());
            }
        }
    }
}

#[test]
fn bundled_methods_have_separate_readable_references_and_fixed_versions() {
    let methods = pm_studio::capabilities::catalog().unwrap();
    assert_eq!(methods.len(), 52);
    for method in methods {
        let bundle =
            pm_studio::capabilities::read(&method.id, Some(&method.version), None).unwrap();
        assert!(
            bundle["method"]["body"]
                .as_str()
                .unwrap()
                .contains("业务步骤")
        );
        for reference in bundle["method"]["references"].as_array().unwrap() {
            assert!(reference.get("content").is_none());
            let body =
                pm_studio::capabilities::read(&method.id, None, reference["id"].as_str()).unwrap();
            assert!(!body["content"].as_str().unwrap().is_empty());
        }
    }
    assert_eq!(
        pm_studio::capabilities::read("knowledge-expansion", Some("missing"), None)
            .unwrap_err()
            .code,
        "METHOD_VERSION_UNAVAILABLE"
    );
}

#[test]
fn recovery_rejects_unmanaged_paths_before_any_write() {
    let project = Project::new();
    fs::write(project.root().join("README.md"), "user content").unwrap();
    let request = json!({
        "operation_id": "unsafe-recovery",
        "expected_revision": project.revision(),
        "reason": "interrupted write",
        "changes": [
            {"path": "product/pm/artifacts/safe.md", "content": "safe"},
            {"path": "README.md", "content": "overwrite"}
        ]
    });
    let journal = json!({
        "request": request,
        "request_digest": digest(&serde_json::to_vec(&request).unwrap()),
        "before": {"product/pm/artifacts/safe.md": null, "README.md": digest(b"user content")},
        "receipt": null
    });
    fs::write(
        project
            .root()
            .join(".pm-studio/transactions/unsafe-recovery.json"),
        serde_json::to_vec(&journal).unwrap(),
    )
    .unwrap();
    assert_eq!(
        Workspace::open(project.root()).err().unwrap().code,
        "PATH_REJECTED"
    );
    assert_eq!(
        fs::read_to_string(project.root().join("README.md")).unwrap(),
        "user content"
    );
    assert!(!project.root().join("product/pm/artifacts/safe.md").exists());
}

#[test]
fn accepted_decisions_require_supersession_and_generation_requires_original_digests() {
    let mut project = Project::new();
    project.changes(
        vec![
            source("user", "user_statement", "7 天退货"),
            decision("returns", None),
        ],
        vec![],
    );
    let original = project.call("context_read", json!({"id": "user"}))["digest"].clone();
    let mut edited = decision("returns", None);
    edited["body"] = json!("原地改为 15 天");
    let rejected = api::execute(
        project.root(),
        "changes_prepare",
        json!({
            "operation_id": "edit-decision", "expected_revision": project.revision(),
            "reason": "change policy", "records": [edited], "artifacts": []
        }),
    )
    .unwrap_err();
    assert_eq!(rejected.code, "DECISION_IMMUTABLE");
    project.changes(
        vec![source("user", "user_statement", "15 天退货")],
        vec![json!({"path": "product/pm/artifacts/old.md", "content": "旧需求生成的规格"})],
    );
    let stale = api::execute(
        project.root(),
        "artifact_register",
        json!({
            "operation_id": "register-stale", "expected_revision": project.revision(),
            "input": {"id": "old", "kind": "document", "path": "product/pm/artifacts/old.md",
                "inputs": ["user"], "input_digests": {"user": original}, "checks": []}
        }),
    )
    .unwrap_err();
    assert_eq!(stale.code, "STALE_GENERATION");
    assert!(
        !project
            .root()
            .join("product/pm/manifests/old.json")
            .exists()
    );
}

#[test]
fn alignment_needs_code_and_passing_evidence_and_health_locates_malformed_notes() {
    let mut project = Project::new();
    project.changes(
        vec![source("user", "user_statement", "退货期限 15 天")],
        vec![],
    );
    let item = json!({
        "requirement_ref": "user", "implementation": "implemented", "code_path": null,
        "code_line": null, "test_evidence": null, "difference": "", "recommendation": "保留",
        "accepted_decision": null
    });
    assert_eq!(
        api::execute(project.root(), "alignment_check", json!({"items": [item]}))
            .unwrap_err()
            .code,
        "IMPLEMENTATION_UNVERIFIED"
    );
    fs::write(project.root().join("policy.txt"), "returns_days=15\n").unwrap();
    let evidence = json!({"command": "policy-check", "exit_code": 0,
        "checks": ["returns_days=15"], "observed_output": "15"});
    fs::write(project.root().join("result.json"), evidence.to_string()).unwrap();
    let verified = json!({
        "requirement_ref": "user", "implementation": "implemented", "code_path": "policy.txt",
        "code_line": 1, "test_evidence": "result.json", "difference": "", "recommendation": "保留",
        "accepted_decision": null
    });
    let alignment = project.call("alignment_check", json!({"items": [verified]}));
    assert_eq!(
        alignment["items"][0]["code_digest"],
        digest(b"returns_days=15\n")
    );
    let mut failed = evidence;
    failed["exit_code"] = json!(1);
    fs::write(project.root().join("result.json"), failed.to_string()).unwrap();
    assert_eq!(
        api::execute(
            project.root(),
            "alignment_check",
            json!({"items": [verified]})
        )
        .unwrap_err()
        .code,
        "INVALID_EVIDENCE"
    );
    fs::write(
        project.root().join("product/pm/knowledge/broken.md"),
        "---\ninvalid: [\n---\n",
    )
    .unwrap();
    let health = project.call("knowledge_health", json!({}));
    assert_eq!(health["status"], "invalid");
    assert_eq!(
        health["findings"][0]["path"],
        "product/pm/knowledge/broken.md"
    );
}

#[test]
fn missing_capabilities_require_concrete_plans_and_successful_host_recheck() {
    let project = Project::new();
    let initial = project.call(
        "capability_match",
        json!({"needs": ["browser"], "available": []}),
    );
    assert_eq!(initial["capabilities"][0]["status"], "discovery_required");
    let plan = json!({
        "category": "browser", "package": "test-browser", "version": "1.0.0",
        "official_source": "https://example.com/test-browser", "checked_at": "2026-12-03",
        "source_evidence": "测试夹具中的来源核验记录", "working_directory": ".tools/browser",
        "install": {"program": "installer", "args": ["test-browser@1.0.0"]},
        "configuration_changes": [{"path": ".tools/browser/config.json", "content": "{}"}],
        "verify": {"program": "test-browser", "args": ["--version"]},
        "expected_result": "1.0.0", "permissions": ["项目目录写入"],
        "authorization_basis": "用户授权项目内安装"
    });
    let planned = project.call(
        "capability_match",
        json!({"needs": ["browser"], "available": [], "setup_plans": [plan]}),
    );
    assert_eq!(planned["capabilities"][0]["status"], "planned");
    assert!(!project.root().join(".tools").exists());
    let available = project.call("capability_match", json!({"needs": ["browser"], "available": [
        {"category": "browser", "tool_name": "browser.open", "available": true, "limitations": []}
    ]}));
    assert_eq!(available["capabilities"][0]["status"], "available");
    let mut escaped = plan;
    escaped["working_directory"] = json!("../global");
    assert_eq!(
        api::execute(
            project.root(),
            "capability_match",
            json!({"needs": ["browser"], "available": [], "setup_plans": [escaped]})
        )
        .unwrap_err()
        .code,
        "PATH_REJECTED"
    );
}

#[test]
fn scope_mismatch_fails_and_waiting_task_can_resume_or_cancel_at_budget() {
    let mut project = Project::new();
    project.changes(vec![source("user", "user_statement", "研讨商城")], vec![]);
    assert_eq!(
        api::execute(
            project.root(),
            "task_start",
            json!({
                "operation_id": "wrong-scope", "expected_revision": project.revision(),
                "input": {"id": "task", "contract": contract("discuss", "demo", "model_first")}
            })
        )
        .unwrap_err()
        .code,
        "SCOPE_CONFLICT"
    );
    let mut limited = contract("discuss", "project", "model_first");
    limited["max_steps"] = json!(4);
    project.write("task_start", json!({"id": "task", "contract": limited}));
    project.write("task_status", json!({"id": "task", "task_revision": project.task()["revision"], "status": "waiting_capability", "reason": "等待浏览器"}));
    assert_eq!(project.task()["status"], "waiting_capability");
    project.write("task_status", json!({"id": "task", "task_revision": project.task()["revision"], "status": "running", "reason": "浏览器已就绪"}));
    project.write("task_status", json!({"id": "task", "task_revision": project.task()["revision"], "status": "failed", "reason": "预算测试"}));
    project.write("task_status", json!({"id": "task", "task_revision": project.task()["revision"], "status": "cancelled", "reason": "用户停止"}));
    assert_eq!(project.task()["status"], "cancelled");
}

#[test]
fn oversized_collections_and_overlapping_personal_roots_are_rejected() {
    let project = Project::new();
    let large = fs::File::create(project.root().join("product/pm/artifacts/large.bin")).unwrap();
    large.set_len(65 * 1024 * 1024).unwrap();
    assert_eq!(
        api::execute(project.root(), "project_open", json!({}))
            .unwrap_err()
            .code,
        "SIZE_LIMIT"
    );
    let directory = tempfile::tempdir().unwrap();
    let vault = tempfile::tempdir().unwrap();
    assert_eq!(api::execute(directory.path(), "project_open", json!({"initialize": {
        "schema_version": 1, "id": "overlap", "name": "overlap", "mode": "project", "data_root": "pm",
        "personal_roots": [vault.path(), vault.path()]
    }})).unwrap_err().code, "SCOPE_CONFLICT");
    assert!(!directory.path().join(".pm-studio").exists());
}

#[test]
fn task_tracks_transitive_sources_even_when_search_does_not_recall_them() {
    let mut project = Project::new();
    let rule = json!({"schema_version": 1, "id": "rule", "title": "Policy", "kind": "concept",
        "status": "proposed", "source_refs": ["underlying"], "relations": [], "rationale": "",
        "revisit_when": null, "source": null, "body": "Derived policy"});
    project.changes(
        vec![
            source("underlying", "project_document", "alpha"),
            rule,
            source("model", "model_inference", "model"),
        ],
        vec![],
    );
    let mut task_contract = contract("discuss", "project", "model_first");
    task_contract["goal"] = json!("targetflow");
    task_contract["context_refs"] = json!(["rule"]);
    project.write(
        "task_start",
        json!({"id": "task", "contract": task_contract}),
    );
    assert!(project.task()["inputs"].get("underlying").is_some());
    project.changes(
        vec![source("underlying", "project_document", "beta")],
        vec![],
    );
    let failure = api::execute(
        project.root(),
        "task_checkpoint",
        json!({
            "operation_id": "stale-dependency", "expected_revision": project.revision(),
            "input": {"id": "task", "task_revision": 1, "stage": "knowledge", "result": result()}
        }),
    )
    .unwrap_err();
    assert_eq!(failure.code, "STALE_INPUT");
    assert_eq!(project.task()["stage"], "knowledge");
}
