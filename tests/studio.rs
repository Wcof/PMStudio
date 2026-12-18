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
            if input["kind"] == "document" && input.get("verification_cases").is_none() {
                // 固定输入回归只核对文档全文；产品验收测试另行提供业务用例。
                let text =
                    fs::read_to_string(self.root().join(input["path"].as_str().unwrap())).unwrap();
                input["verification_cases"] = json!([{"id":"document-text","check":"business_review","procedure":"读取文档，核对本用例明确给定的完整规则","expected":text,"covers":["acceptance:明确退货规则"]}]);
            }
            for case in input["verification_cases"].as_array_mut().unwrap() {
                if case.get("assertions").is_none() {
                    case["assertions"] = json!([{"id":"value","pointer":"/value","operator":"equal","operand":{"kind":"literal","value":case["expected"]}}]);
                    case["expected"] = json!({"value":true});
                }
            }
            if input["kind"] != "implementation" && input.get("business_rules").is_none() {
                let check = if input["kind"] == "prototype" {
                    "browser_interaction"
                } else {
                    "business_review"
                };
                let case = input["verification_cases"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .find(|case| case["check"] == check)
                    .unwrap();
                case["covers"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!("rule:fixture"));
                let id = case["id"].clone();
                input["business_rules"] = json!([{"id":"fixture","source_refs":[input["inputs"][0]],"decision":"固定协议夹具值，真实业务回归另行测试","status":"decided","actor":"测试观察者","precondition":"固定输入已准备","effect":"读到指定值","failure":"值不符则拒绝","success_case":id,"failure_case":null,"no_failure_reason":"仅校验本用例固定读值；门禁失败路径由独立测试覆盖"}]);
            }
            if input["kind"] != "implementation" && input.get("rule_contract").is_none() {
                let path = format!(
                    "product/pm/artifacts/{}-rules.json",
                    input["id"].as_str().unwrap()
                );
                let mut rules = input["business_rules"].clone();
                for rule in rules.as_array_mut().unwrap() {
                    for field in ["success_case", "failure_case", "no_failure_reason"] {
                        rule.as_object_mut().unwrap().remove(field);
                    }
                }
                fs::write(self.root().join(&path), serde_json::to_vec(&rules).unwrap()).unwrap();
                input["rule_contract"] = json!(path);
            }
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
    fn report(&self, id: &str, check: &str, status: &str, values: Vec<(&str, Value)>) -> Value {
        let state = self.call("artifact_status", json!({"id":id}));
        let report_path = format!("product/pm/artifacts/{id}-{check}.json");
        let results = values.into_iter().enumerate().map(|(index, (case_id, raw))| {
            let log_path = if index == 0 { format!("product/pm/artifacts/{id}-{check}.log") } else { format!("product/pm/artifacts/{id}-{check}-{index}.log") };
            let mut observations = if raw.is_null() { Value::Null } else { json!({"value":raw}) };
            if !observations.is_null() && check == "browser_interaction" {
                observations = json!({"sample":{"text":observations["value"]},"_execution":state["manifest"]["verification_cases"].as_array().unwrap().iter().find(|case|case["id"]==case_id).map(|case|case["steps"].clone()).unwrap_or(json!([]))});
            }
            if !observations.is_null() && check == "business_review" {
                let document = state["manifest"]["path"].as_str().unwrap();
                observations["citations"] = json!([{"path":document,"quote":fs::read_to_string(self.root().join(document)).unwrap()}]);
                observations["rationale"] = json!("协议夹具：核对固定输入全文；不证明真实模型的业务审阅能力");
            }
            let mut attachments = Vec::new();
            if matches!(check, "layout" | "visual") && !observations.is_null() {
                let mut layout = Vec::new();
                let mut reviews = Vec::new();
                for page in state["manifest"]["prototype_plan"]["pages"].as_array().unwrap() {
                    for viewport in state["manifest"]["prototype_plan"]["viewports"].as_array().unwrap() {
                        let screenshot = format!("product/pm/artifacts/fixture-{}-{}.png", page["id"].as_str().unwrap(), viewport["id"].as_str().unwrap());
                        // 有效的单色 PNG 只用于验证证据协议，真实截图由浏览器回归覆盖。
                        let width = viewport["width"].as_u64().unwrap() as u32;
                        let height = viewport["height"].as_u64().unwrap() as u32;
                        let mut encoder = png::Encoder::new(fs::File::create(self.root().join(&screenshot)).unwrap(), width, height);
                        encoder.set_depth(png::BitDepth::One);
                        let mut writer = encoder.write_header().unwrap();
                        writer.write_image_data(&vec![0; (width.div_ceil(8) * height) as usize]).unwrap();
                        writer.finish().unwrap();
                        attachments.push(screenshot.clone());
                        layout.push(json!({"page":page["id"],"viewport":viewport["id"],"width":viewport["width"],"height":viewport["height"],"document_width":viewport["width"],"screenshot":screenshot}));
                        for page_state in page["states"].as_array().unwrap() {
                            reviews.push(json!({"page":page["id"],"state":page_state,"viewport":viewport["id"],"screenshot":screenshot,"design_ref":state["manifest"]["prototype_plan"]["design_refs"][0],"observation":"协议夹具的固定观察，不证明实际视觉效果","blockers":[]}));
                        }
                    }
                }
                if check == "layout" {
                    observations["layout"] = json!(layout);
                } else {
                    observations["visual_reviews"] = json!(reviews);
                }
            }
            let actual = state["manifest"]["verification_cases"].as_array().unwrap().iter().find(|case| case["id"] == case_id).map(|case| {
                if observations.is_null() { Value::Null } else { pm_studio::delivery::verification::evaluate_assertions(&serde_json::from_value(case.clone()).unwrap(), &observations) }
            }).unwrap_or(json!({}));
            fs::write(self.root().join(&log_path), serde_json::to_vec(&json!({"schema_version":1,"target_digest":state["manifest"]["artifact_digest"],"verification_digest":state["manifest"]["verification_digest"],"executor":"fixture-observer","case_id":case_id,"observations":observations,"errors":[],"attachments":attachments})).unwrap()).unwrap();
            json!({"case_id":case_id,"actual":actual,"evidence":[log_path]})
        }).collect::<Vec<_>>();
        fs::write(self.root().join(&report_path), serde_json::to_vec(&json!({"schema_version":2,"target_digest":state["manifest"]["artifact_digest"],"verification_digest":state["manifest"]["verification_digest"],"executor":"fixture-observer","check":check,"results":results})).unwrap()).unwrap();
        json!({"target_digest":state["manifest"]["artifact_digest"],"executor":"fixture-observer","check":check,"status":status,"evidence":[report_path],"limitations":["仅用于门禁协议回归，不代表真实浏览器执行"]})
    }
    fn review_document(&mut self, id: &str) {
        let state = self.call("artifact_status", json!({"id":id}));
        let actual = fs::read_to_string(
            self.root()
                .join(state["manifest"]["path"].as_str().unwrap()),
        )
        .unwrap();
        let report = self.report(
            id,
            "business_review",
            "passed",
            vec![("document-text", json!(actual))],
        );
        self.write("artifact_check", json!({"id":id,"reports":[report]}));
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
    json!({"questions":["退货期限如何确定"],"domain_model":"用户、商品、订单、支付、履约和售后","model_sources":["model"],"external_sources":[],"options":["7 天","15 天"],"recommendation":"按本项目要求采用 15 天","conflicts":[],"search_limitations":["本用例只核对用户已给定规则"],"research":{"mode":"bounded_change","rationale":"仅核对用户给定的退货期限，没有新产品或外部事实判断","basis_refs":["user"],"comparisons":[]}})
}

// 小型固定页面用于验证登记/摘要协议，浏览器效果不由此夹具证明。
fn plan_fixture(register: &mut Value) {
    let plan = &mut register["prototype_plan"];
    plan["design_refs"] = json!(["user"]);
    plan["state_model"] = json!("固定样例商品；各页使用同一商品 ID 与购物车状态");
    let mut steps = Vec::new();
    let mut covers = Vec::new();
    for page in plan["pages"].as_array_mut().unwrap() {
        page["audience"] = json!("买家");
        page["layout"] = json!("按用户指定的简洁商城布局");
        covers.push(format!("page:{}", page["id"].as_str().unwrap()));
        for action in page["actions"].as_array().unwrap() {
            for state in page["states"].as_array().unwrap() {
                steps.push(json!({"page":page["id"],"action":action,"state":state}));
            }
        }
    }
    plan["journeys"] = json!([{"id":"purchase","actor":"买家","object":"cup-1","precondition":"商品有库存，购物车为空","steps":steps,"outcome":"购买状态在各页保持一致"}]);
    let page = plan["pages"][0]["id"].clone();
    register["verification_cases"] = json!(["browser_interaction","accessibility","business_content","visual","layout"].into_iter().map(|check| json!({"id":check,"check":check,"procedure":"此固定夹具验证结构化结果绑定；真实浏览器另行验证","expected":{"value":true},"assertions":[{"id":"value","pointer":if check=="browser_interaction" {"/sample/text"} else {"/value"},"operator":"equal","operand":{"kind":"literal","value":"fixture-observed"}}],"steps":if check=="browser_interaction" {json!([{"action":"open","page":page},{"action":"observe","id":"sample","selector":"body","storage_key":null}])} else {json!([])},"covers":if check=="browser_interaction" {vec!["journey:purchase".into()]} else {covers.clone()}})).collect::<Vec<_>>());
}

#[test]
fn bundled_design_research_is_offline_bound_to_content_and_tracks_revision() {
    let mut project = Project::new();
    let reference = project.call(
        "method_read",
        json!({"id":"prototype-plan","reference":"platform-web.md"}),
    );
    let mut local = source(
        "baseline",
        "project_document",
        reference["content"].as_str().unwrap(),
    );
    local["title"] = json!("内置 Web 设计规范");
    local["source"]["locator"] = json!("pm-studio:prototype-plan/platform-web.md");
    project.changes(
        vec![
            source("user", "user_statement", "开发一个开放平台"),
            source(
                "model",
                "model_inference",
                "公开门户、文档与控制台各自服务不同任务",
            ),
            local,
        ],
        vec![],
    );
    let mut offline = assessment();
    offline["research"] = json!({"mode":"bundled","rationale":"网络不可用，使用本地设计基线形成原型方向","basis_refs":[],"comparisons":[{"source_ref":"baseline","question":"如何组织不同页面","observation":"内置 W01/W02/W03 区分门户、文档与控制台","applicability":"适用于本次开放平台的任务分区；不证明竞品现状","decision":"分开阅读布局与对象管理布局"}],"bundled_sources":[{"source_ref":"baseline","method_id":"prototype-plan","method_version":reference["version"],"reference":"platform-web.md","digest":reference["digest"]}]});
    offline["search_limitations"] = json!(["网络连接失败；当前竞品未核验"]);
    for (pointer, bad) in [
        ("/research/bundled_sources/0/digest", json!("invented")),
        ("/research/bundled_sources/0/method_version", json!("0.0.0")),
        (
            "/research/bundled_sources/0/reference",
            json!("v1-source.md"),
        ),
        ("/research/bundled_sources", json!([])),
        ("/research/comparisons", json!([])),
        ("/research/comparisons/0/observation", json!("")),
        ("/search_limitations", json!([])),
    ] {
        let mut invalid = offline.clone();
        *invalid.pointer_mut(pointer).unwrap() = bad;
        let result = pm_studio::knowledge::validate(
            &Workspace::open(project.root()).unwrap(),
            serde_json::from_value(invalid).unwrap(),
        );
        assert!(
            result.is_err(),
            "invalid bundled evidence accepted: {pointer}"
        );
    }
    let mut wrong_mode = offline.clone();
    wrong_mode["research"]["mode"] = json!("bounded_change");
    wrong_mode["research"]["basis_refs"] = json!(["user"]);
    wrong_mode["research"]["comparisons"] = json!([]);
    assert!(
        pm_studio::knowledge::validate(
            &Workspace::open(project.root()).unwrap(),
            serde_json::from_value(wrong_mode).unwrap()
        )
        .is_err()
    );
    let path = project.root().join("product/pm/sources/baseline.md");
    let original = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("{original}\n伪造额外规则")).unwrap();
    assert_eq!(
        pm_studio::knowledge::validate(
            &Workspace::open(project.root()).unwrap(),
            serde_json::from_value(offline.clone()).unwrap()
        )
        .unwrap_err()
        .code,
        "INVALID_BUNDLED_SOURCE"
    );
    fs::write(&path, &original).unwrap();
    let reuse = project.call(
        "method_read",
        json!({"id":"prototype-plan","reference":"design-reuse.md"}),
    );
    let mut reuse_source = source(
        "reuse",
        "project_document",
        reuse["content"].as_str().unwrap(),
    );
    reuse_source["source"]["locator"] = json!("pm-studio:prototype-plan/design-reuse.md");
    project.changes(vec![reuse_source], vec![]);
    let mut with_reuse = offline.clone();
    with_reuse["research"]["comparisons"][0]["source_ref"] = json!("reuse");
    with_reuse["research"]["bundled_sources"][0] = json!({"source_ref":"reuse","method_id":"prototype-plan","method_version":reuse["version"],"reference":"design-reuse.md","digest":reuse["digest"]});
    pm_studio::knowledge::validate(
        &Workspace::open(project.root()).unwrap(),
        serde_json::from_value(with_reuse).unwrap(),
    )
    .unwrap();

    let mut task_contract = contract("discuss", "project", "model_first");
    task_contract["goal"] = json!("形成开放平台的离线设计方向");
    task_contract["acceptance"] = json!(["区分文档阅读和应用管理"]);
    project.write("task_start", json!({"id":"task","contract":task_contract}));
    project.checkpoint("knowledge", result());
    let mut synthesis = result();
    synthesis["assessment"] = offline.clone();
    synthesis["acceptance"] =
        json!([{"criterion":"区分文档阅读和应用管理","evidence_refs":["baseline"]}]);
    project.checkpoint("synthesis", synthesis);
    project.write(
        "task_finish",
        json!({"id":"task","task_revision":project.task()["revision"]}),
    );
    assert_eq!(project.task()["status"], "completed");

    // 完整交付也必须实际关联内置依据；仅完成研究记录不足以通过。
    project.changes(vec![], vec![json!({"path":"product/pm/artifacts/app.html","content":"<main data-trace-page='app'><p data-trace-ref='user'>应用</p><button>创建</button></main>"})]);
    let mut delivery = contract("deliver", "project", "model_first");
    delivery["artifacts"] = json!(["app"]);
    delivery["acceptance"] = json!(["创建应用"]);
    project.write("task_start", json!({"id":"delivery","contract":delivery}));
    let error = api::execute(project.root(), "artifact_status", json!({"id":"app"})).unwrap_err();
    assert_eq!(error.code, "ARTIFACT_UNREGISTERED");
    assert_eq!(error.message, "app");
    assert_eq!(
        project.call("task_resume", json!({"id":"delivery"}))["unverified_artifacts"],
        json!(["app"])
    );
    assert_eq!(
        project.call("task_resume", json!({"id":"delivery"}))["delivery_status"]["app"]["state"],
        "unregistered"
    );
    for stage in ["knowledge", "synthesis"] {
        let task = project.call("task_resume", json!({"id":"delivery"}))["task"].clone();
        let mut stage_result = result();
        if stage == "synthesis" {
            stage_result["assessment"] = offline.clone();
        }
        project.write("task_checkpoint", json!({"id":"delivery","task_revision":task["revision"],"stage":stage,"result":stage_result}));
    }
    let mut registration = json!({"id":"app","kind":"prototype","path":"product/pm/artifacts/app.html","inputs":["user","baseline"],"checks":[],"prototype_plan":{"design_basis":"内置 W03 资源管理布局","tokens":{"text":"#111"},"pages":[{"id":"app","primary_job":"创建应用","trace_refs":["user"],"required_text":["应用"],"actions":["创建"],"states":["已创建"]}]}});
    plan_fixture(&mut registration);
    registration["verification_cases"][0]["covers"]
        .as_array_mut()
        .unwrap()
        .push(json!("acceptance:创建应用"));
    project.write("artifact_register", registration.clone());
    for applied in [false, true] {
        if applied {
            registration["prototype_plan"]["design_refs"] = json!(["baseline"]);
            project.write("artifact_register", registration.clone());
        }
        let reports = [
            "browser_interaction",
            "accessibility",
            "business_content",
            "visual",
            "layout",
        ]
        .into_iter()
        .map(|check| {
            project.report(
                "app",
                check,
                "passed",
                vec![(check, json!("fixture-observed"))],
            )
        })
        .collect::<Vec<_>>();
        project.write("artifact_check", json!({"id":"app","reports":reports}));
        if !applied {
            let task = project.call("task_resume", json!({"id":"delivery"}))["task"].clone();
            project.write("task_checkpoint",json!({"id":"delivery","task_revision":task["revision"],"stage":"delivery","result":result()}));
        }
        let task = project.call("task_resume", json!({"id":"delivery"}))["task"].clone();
        let mut validation = result();
        validation["acceptance"] =
            json!([{"criterion":"创建应用","evidence_refs":["artifact:app"]}]);
        let response = api::execute(
            project.root(),
            "task_checkpoint",
            json!({"operation_id":if applied {"applied-design"} else {"unapplied-design"},"expected_revision":project.revision(),"input":{"id":"delivery","task_revision":task["revision"],"stage":"validation","result":validation}}),
        );
        if applied {
            response.unwrap();
        } else {
            assert_eq!(response.unwrap_err().code, "RESEARCH_NOT_APPLIED");
        }
    }
    let task = project.call("task_resume", json!({"id":"delivery"}))["task"].clone();
    project.write(
        "task_finish",
        json!({"id":"delivery","task_revision":task["revision"]}),
    );
    fs::write(&path, format!("{original}\n伪造额外规则")).unwrap();
    let resumed = project.call("task_resume", json!({"id":"task"}));
    assert!(
        resumed["invalidated_inputs"]
            .as_array()
            .unwrap()
            .contains(&json!("baseline"))
    );
    assert!(!resumed["completion_issues"].as_array().unwrap().is_empty());
}

#[test]
fn research_cannot_be_skipped_by_a_free_text_limitation() {
    let mut project = Project::new();
    project.changes(
        vec![
            source("user", "user_statement", "开发一个开放平台"),
            source("model", "model_inference", "应用、密钥与 API"),
        ],
        vec![],
    );
    project.write(
        "task_start",
        json!({"id":"task","contract":contract("discuss","project","model_first")}),
    );
    project.checkpoint("knowledge", result());
    let mut synthesis = result();
    synthesis["assessment"] = assessment();
    synthesis["assessment"]
        .as_object_mut()
        .unwrap()
        .remove("research");
    synthesis["assessment"]["search_limitations"] = json!(["不涉及时效信息，因此无需外部检索"]);
    let response = api::execute(
        project.root(),
        "task_checkpoint",
        json!({"operation_id":"no-research","expected_revision":project.revision(),"input":{"id":"task","task_revision":project.task()["revision"],"stage":"synthesis","result":synthesis}}),
    );
    assert!(response.is_err(), "新产品研究不能被一句自由文本绕过");
}

#[test]
fn run_diagnostics_keep_parallel_tasks_and_external_claims_distinct() {
    use pm_studio::observability::{self, Invocation};
    let mut project = Project::new();
    project.changes(
        vec![
            source("user", "user_statement", "规则依据"),
            source("model", "model_inference", "分析依据"),
        ],
        vec![],
    );
    for id in ["task-a", "task-b"] {
        project.write(
            "task_start",
            json!({"id":id,"contract":contract("discuss","project","model_first")}),
        );
    }
    std::thread::scope(|scope| {
        for (task, run, reference) in [
            ("task-a", "run-a", "design-reuse.md"),
            ("task-b", "run-b", "platform-web.md"),
        ] {
            let root = project.root();
            scope.spawn(move || observability::execute(root, "method_read", json!({"id":"prototype-plan","reference":reference,"_trace":{"task_id":task,"run_id":run}}), Invocation{transport:"mcp",client:Some("AtomCode".into()),request_id:Some("private-request".into())}).unwrap());
        }
    });
    let invoke = |tool: &str, args: Value| {
        observability::execute(
            project.root(),
            tool,
            args,
            Invocation {
                transport: "mcp",
                client: Some("AtomCode".into()),
                request_id: None,
            },
        )
    };
    let trace = json!({"task_id":"task-a","run_id":"run-a"});
    invoke(
        "method_search",
        json!({"query":"private-query-body","limit":1,"_trace":trace}),
    )
    .unwrap();
    let checkpoint = json!({"operation_id":"record-stage","expected_revision":project.revision(),"input":{"id":"task-a","task_revision":1,"stage":"knowledge","result":{"summary":"private-stage-report","source_refs":["model"],"evidence":[],"unresolved":[],"activities":[{"tool":"web.search","outcome":"succeeded","evidence_refs":["model"]}]}},"_trace":trace});
    let mut invalid = checkpoint.clone();
    invalid["input"]["result"]["activities"][0]["evidence_refs"] = json!(["absent-source"]);
    assert_eq!(
        invoke("task_checkpoint", invalid).unwrap_err().code,
        "BROKEN_REFERENCE"
    );
    assert_eq!(
        project.call("task_resume", json!({"id":"task-a"}))["task"]["revision"],
        1
    );
    invoke("task_checkpoint", checkpoint).unwrap();
    observability::observe_hook(project.root(), serde_json::from_value(json!({"invocation_id":"native-stop","host":"codex","session_id":"private-session","task_id":null,"checked_task_ids":["task-a","task-b"],"event":"Stop","outcome":"success","duration_ms":1,"error_code":null,"issue_count":0,"decision":"allow","baseline_saved":true})).unwrap()).unwrap();
    let log_path = project
        .root()
        .join(".pm-studio/runtime/observability/events.jsonl");
    let before = fs::read(&log_path).unwrap();
    let revision = project.revision();
    let diag = project.call(
        "runtime_diagnostics",
        json!({"task_id":"task-a","run_id":"run-a"}),
    );
    assert_eq!(diag["project_id"], "shop");
    assert_eq!(diag["runs"].as_object().unwrap().len(), 1);
    assert_eq!(
        diag["runs"]["task-a:run-a:usage"]["methods"],
        json!(["prototype-plan:design-reuse.md"])
    );
    assert_eq!(diag["counts"]["usage:mcp:success"], 3);
    assert_eq!(diag["counts"]["usage:mcp:error"], 1);
    assert_eq!(diag["uncorrelated_task_event_count"], 1);
    assert_eq!(diag["unfinished_calls"], 0);
    let events = diag["timeline"].as_array().unwrap();
    assert!(
        events
            .iter()
            .all(|e| e["task_id"] == "task-a" && e["run_id"] == "run-a")
    );
    let checkpoint_event = events
        .iter()
        .find(|e| e["tool"] == "task_checkpoint" && e["outcome"] == "success")
        .unwrap();
    assert_eq!(checkpoint_event["stage"], "knowledge");
    assert_eq!(checkpoint_event["stage_after"], "synthesis");
    assert_eq!(checkpoint_event["task_revision_after"], 2);
    let stages = diag["task_state"]["stage_reports"].as_array().unwrap();
    let knowledge = stages
        .iter()
        .find(|stage| stage["stage"] == "knowledge")
        .unwrap();
    assert_eq!(knowledge["activity_origin"], "model_declared");
    assert_eq!(knowledge["activities"][0]["tool"], "web.search");
    assert!(!events.iter().any(|e| e["tool"] == "web.search"));
    assert_eq!(fs::read(&log_path).unwrap(), before);
    assert_eq!(project.revision(), revision);
    let log = String::from_utf8(before).unwrap();
    for secret in [
        "private-query-body",
        "private-stage-report",
        "private-session",
        "private-request",
        "web.search",
    ] {
        assert!(!log.contains(secret), "{secret}");
    }
    assert_eq!(
        api::execute(
            project.root(),
            "task_resume",
            json!({"id":"task-b","_trace":trace})
        )
        .unwrap_err()
        .code,
        "INVALID_TRACE"
    );
    assert!(api::execute(project.root(),"method_read",json!({"id":"prototype-plan","_trace":{"task_id":"task-a","run_id":"run-a","prompt":"secret"}})).is_err());
    assert!(
        project.call("runtime_diagnostics", json!({"task_id":"task-b"}))["runs"]
            .as_object()
            .unwrap()
            .contains_key("task-b:run-b:usage")
    );
    assert_eq!(
        api::execute(
            project.root(),
            "runtime_diagnostics",
            json!({"run_id":"run-a"})
        )
        .unwrap_err()
        .code,
        "INVALID_INPUT"
    );
}

#[test]
fn run_checks_expose_missing_failed_unavailable_passed_and_stale_evidence() {
    use pm_studio::observability::{self, Invocation};
    let mut project = Project::new();
    project.changes(
        vec![source("user", "user_statement", "退货规则")],
        vec![json!({"path":"product/pm/artifacts/spec.md","content":"退货规则"})],
    );
    project.write(
        "task_start",
        json!({"id":"task","contract":contract("deliver","project","model_first")}),
    );
    project.write("artifact_register",json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user"],"checks":[]}));
    let invoke = |name: &str, mut args: Value| {
        args["_trace"] = json!({"task_id":"task","run_id":"review"});
        observability::execute(
            project.root(),
            name,
            args,
            Invocation {
                transport: "cli",
                client: None,
                request_id: None,
            },
        )
    };
    invoke("artifact_status", json!({"id":"spec"})).unwrap();
    let missing = project.call(
        "runtime_diagnostics",
        json!({"task_id":"task","run_id":"review"}),
    );
    let checks = missing["latest_gates"]["usage:spec"]["checks"]
        .as_array()
        .unwrap();
    assert!(
        checks
            .iter()
            .all(|check| check["reported_status"].is_null() && check["satisfied"] == false)
    );
    for (index, status, actual) in [
        (0, "failed", json!("错误规则")),
        (1, "unavailable", Value::Null),
        (2, "passed", json!("退货规则")),
    ] {
        let report = project.report(
            "spec",
            "business_review",
            status,
            vec![("document-text", actual)],
        );
        invoke("artifact_check",json!({"operation_id":format!("review-{index}"),"expected_revision":project.revision(),"input":{"id":"spec","reports":[report]}})).unwrap();
        let diag = project.call(
            "runtime_diagnostics",
            json!({"task_id":"task","run_id":"review"}),
        );
        let gate = &diag["latest_gates"]["usage:spec"];
        assert_eq!(gate["gate_passed"], status == "passed");
        assert!(gate["parent_event_id"].is_string());
        let check = gate["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|check| check["check"] == "business_review")
            .unwrap();
        assert_eq!(check["reported_status"], status);
        assert_eq!(check["satisfied"], status == "passed");
    }
    assert!(invoke("artifact_check",json!({"operation_id":"invalid-report","expected_revision":project.revision(),"input":{"id":"spec","reports":[{"check":"business_review","status":"passed","target_digest":"wrong","executor":"fixture","evidence":[],"limitations":[]}]}})).is_err());
    let diag = project.call(
        "runtime_diagnostics",
        json!({"task_id":"task","run_id":"review"}),
    );
    assert!(
        diag["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["check_execution"] == "request_rejected"
                && e["error_code"] == "INVALID_EVIDENCE")
    );
    fs::write(
        project.root().join("product/pm/artifacts/spec.md"),
        "过期的新规则",
    )
    .unwrap();
    invoke("artifact_status", json!({"id":"spec"})).unwrap();
    let diag = project.call(
        "runtime_diagnostics",
        json!({"task_id":"task","run_id":"review"}),
    );
    assert_eq!(diag["latest_gates"]["usage:spec"]["gate_passed"], false);
    assert!(
        diag["latest_gates"]["usage:spec"]["checks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|check| check["satisfied"] == false)
    );
    let mut other = contract("discuss", "project", "model_first");
    other["context_refs"] = json!([]);
    api::execute(project.root(),"task_start",json!({"operation_id":"other-task","expected_revision":project.revision(),"input":{"id":"other","contract":other}})).unwrap();
    assert_eq!(
        api::execute(
            project.root(),
            "artifact_status",
            json!({"id":"spec","_trace":{"task_id":"other","run_id":"review"}})
        )
        .unwrap_err()
        .code,
        "INVALID_TRACE"
    );
}

#[test]
fn a_passed_label_cannot_override_failed_evidence() {
    let mut project = Project::new();
    project.changes(vec![source("user", "user_statement", "退货规则")], vec![
        json!({"path":"product/pm/artifacts/spec.md","content":"退货规则"}),
        json!({"path":"product/pm/artifacts/failed.json","content":"{\"allPassed\":false,\"missingSections\":[\"验收\"]}"})
    ]);
    project.write("artifact_register", json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user"],"checks":["business_review"]}));
    let state = project.call("artifact_status", json!({"id":"spec"}));
    let response = api::execute(
        project.root(),
        "artifact_check",
        json!({"operation_id":"false-pass","expected_revision":project.revision(),"input":{"id":"spec","reports":[{"target_digest":state["manifest"]["artifact_digest"],"executor":"reviewer","check":"business_review","status":"passed","evidence":["product/pm/artifacts/failed.json"],"limitations":[]}]}}),
    );
    assert!(
        response.is_err(),
        "不能只根据 passed 标签接受失败或不可解析的证据"
    );
}

#[test]
fn execution_results_are_compared_to_registered_expectations_without_truthiness() {
    let mut project = Project::new();
    project.changes(
        vec![source("user", "user_statement", "密钥必须实际轮换")],
        vec![json!({"path":"product/pm/artifacts/spec.md","content":"密钥轮换规则"})],
    );
    project.write("artifact_register", json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user"],"checks":[],"verification_cases":[{"id":"rotation","check":"business_review","procedure":"轮换后比较新旧凭据及旧凭据失效状态","expected":{"key":"key-1","changed":true,"oldKeyValid":false},"covers":[]}]}));
    for (index, values) in [
        vec![("rotation", json!("轮换失败"))],
        vec![("rotation", json!({"changed":"true","oldKeyValid":false}))],
        vec![("rotation", json!(null))],
        vec![],
        vec![("unknown", json!(true))],
        vec![("rotation", json!(true)), ("rotation", json!(true))],
    ]
    .into_iter()
    .enumerate()
    {
        let report = project.report("spec", "business_review", "passed", values);
        assert_eq!(api::execute(project.root(), "artifact_check", json!({"operation_id":format!("bad-{index}"),"expected_revision":project.revision(),"input":{"id":"spec","reports":[report]}})).unwrap_err().code, "INVALID_EVIDENCE");
    }
    for (status, actual, expected_pass) in [
        (
            "failed",
            json!({"key":"key-1","changed":false,"oldKeyValid":true}),
            false,
        ),
        ("unavailable", Value::Null, false),
        (
            "passed",
            json!({"key":"key-1","changed":true,"oldKeyValid":false}),
            true,
        ),
    ] {
        let report = project.report(
            "spec",
            "business_review",
            status,
            vec![("rotation", actual)],
        );
        project.write("artifact_check", json!({"id":"spec","reports":[report]}));
        let state = project.call("artifact_status", json!({"id":"spec"}));
        assert_eq!(state["passed"], expected_pass);
    }
    let manifest_path = project.root().join("product/pm/manifests/spec.json");
    let mut legacy: Value = serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    legacy["schema_version"] = json!(1);
    fs::write(manifest_path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let state = project.call("artifact_status", json!({"id":"spec"}));
    assert_eq!(state["passed"], false, "旧协议报告不能静默继续通过");
    assert!(!state["verification_issues"].as_array().unwrap().is_empty());
}

#[test]
fn research_requires_observations_or_a_real_user_basis_and_tracks_their_revision() {
    let mut project = Project::new();
    let mut external = source(
        "reference",
        "external_observation",
        "官方文档将文档导航与应用管理区分；本例为来源协议夹具",
    );
    external["source"]["locator"] = json!("https://example.com/reference");
    project.changes(
        vec![
            source(
                "user",
                "user_statement",
                "只做离线方案，联网能力不可用时保留限制",
            ),
            source("model", "model_inference", "应用与密钥模型"),
            external,
        ],
        vec![],
    );
    let mut offline = assessment();
    offline["research"]["mode"] = json!("user_offline");
    offline["research"]["basis_refs"] = json!(["model"]);
    assert_eq!(
        pm_studio::knowledge::validate(
            &Workspace::open(project.root()).unwrap(),
            serde_json::from_value(offline.clone()).unwrap()
        )
        .unwrap_err()
        .code,
        "INVALID_RESEARCH"
    );
    offline["research"]["basis_refs"] = json!(["user"]);
    pm_studio::knowledge::validate(
        &Workspace::open(project.root()).unwrap(),
        serde_json::from_value(offline).unwrap(),
    )
    .unwrap();
    let mut researched = assessment();
    researched["external_sources"] = json!(["reference"]);
    researched["research"] = json!({"mode":"conducted","rationale":"核对开发者任务如何组织","basis_refs":[],"comparisons":[{"source_ref":"reference","question":"文档与应用管理如何衔接","observation":"文档导航独立于应用管理","applicability":"两类用户任务不同，适用于本次开发者平台","decision":"分别设计文档阅读布局和应用管理布局，沿用当前品牌"}]});
    project.write(
        "task_start",
        json!({"id":"task","contract":contract("discuss","project","model_first")}),
    );
    project.checkpoint("knowledge", result());
    let mut synthesis = result();
    synthesis["assessment"] = researched;
    synthesis["acceptance"] = json!([{"criterion":"明确退货规则","evidence_refs":["model"]}]);
    project.checkpoint("synthesis", synthesis);
    project.write(
        "task_finish",
        json!({"id":"task","task_revision":project.task()["revision"]}),
    );
    let reference = project.root().join("product/pm/sources/reference.md");
    let previous = fs::read_to_string(&reference).unwrap();
    fs::write(reference, format!("{previous}\n来源更新")).unwrap();
    assert!(
        project.call("task_resume", json!({"id":"task"}))["invalidated_inputs"]
            .as_array()
            .unwrap()
            .contains(&json!("reference"))
    );
}

#[test]
fn prototype_actions_and_pages_need_journey_and_review_coverage() {
    use pm_studio::delivery::{prototype, verification};
    let mut registration = json!({"prototype_plan":{"design_basis":"用户指定布局","tokens":{"text":"#111"},"pages":[{"id":"app","primary_job":"创建应用","trace_refs":["user"],"required_text":["应用"],"actions":["创建"],"states":["已创建"]}]}});
    plan_fixture(&mut registration);
    let inputs = std::collections::BTreeMap::from([("user".into(), "digest".into())]);
    let mut plan: prototype::PrototypePlan =
        serde_json::from_value(registration["prototype_plan"].clone()).unwrap();
    prototype::validate_plan(&plan, &inputs).unwrap();
    plan.pages[0].actions.push("导出".into());
    assert_eq!(
        prototype::validate_plan(&plan, &inputs).unwrap_err().code,
        "UNCOVERED_JOURNEY"
    );
    plan.pages[0].actions.pop();
    plan.journeys[0].steps[0].page = "missing".into();
    assert_eq!(
        prototype::validate_plan(&plan, &inputs).unwrap_err().code,
        "INVALID_JOURNEY"
    );
    plan.journeys[0].steps[0].page = "app".into();
    let mut cases: Vec<verification::VerificationCase> =
        serde_json::from_value(registration["verification_cases"].clone()).unwrap();
    let checks = [
        "browser_interaction",
        "business_content",
        "visual",
        "accessibility",
        "layout",
    ]
    .map(String::from);
    verification::validate_cases(&checks, &cases, Some(&plan)).unwrap();
    cases[0].covers.clear();
    assert!(verification::validate_cases(&checks, &cases, Some(&plan)).is_err());
}

#[test]
fn prototype_size_follows_content_and_keeps_coverage_guards() {
    for count in [1, 7, 128] {
        let mut project = Project::new();
        let pages = (0..count)
            .map(|i| {
                json!({
                    "id":format!("page-{i}"),"primary_job":format!("查看分区 {i}"),
                    "trace_refs":["user"],"required_text":[format!("分区 {i}")],
                    "actions":["查看"],"states":["已展示"]
                })
            })
            .collect::<Vec<_>>();
        let html = (0..count).map(|i| format!(
            "<section data-trace-page=\"page-{i}\"><article data-trace-ref=\"user\">分区 {i}</article><button>查看</button></section>"
        )).collect::<String>();
        project.changes(
            vec![source("user", "user_statement", "页面按业务分区需要展开")],
            vec![json!({"path":"product/pm/artifacts/sections.html","content":html})],
        );
        let mut register = json!({"id":"sections","kind":"prototype",
            "path":"product/pm/artifacts/sections.html","inputs":["user"],"checks":[],
            "prototype_plan":{"design_basis":"各业务分区分别呈现，不预设数量",
                "tokens":{"text":"#111"},"pages":pages}});
        plan_fixture(&mut register);
        // 同时覆盖一条跨全部页面的旅程和每个分区的独立入口。
        for i in 0..count {
            register["prototype_plan"]["journeys"].as_array_mut().unwrap().push(json!({
                "id":format!("section-{i}"),"actor":"买家","object":"cup-1",
                "precondition":"从对应分区进入","steps":[{"page":format!("page-{i}"),"action":"查看","state":"已展示"}],
                "outcome":"展示所选分区"
            }));
            register["verification_cases"][0]["covers"]
                .as_array_mut()
                .unwrap()
                .push(json!(format!("journey:section-{i}")));
        }
        project.write("artifact_register", register.clone());
        let manifest =
            project.call("artifact_status", json!({"id":"sections"}))["manifest"].clone();
        assert_eq!(
            manifest["prototype_plan"]["pages"]
                .as_array()
                .unwrap()
                .len(),
            count
        );
        assert_eq!(
            manifest["prototype_plan"]["journeys"]
                .as_array()
                .unwrap()
                .len(),
            count + 1
        );
        assert_eq!(
            manifest["prototype_plan"]["journeys"][0]["steps"]
                .as_array()
                .unwrap()
                .len(),
            count
        );
        project.write("artifact_check", json!({"id":"sections","reports":[]}));
        let status = project.call("artifact_status", json!({"id":"sections"}));
        assert_eq!(status["manifest"]["reports"][0]["status"], "passed");
        // 内容结构通过不代表浏览器、视觉等检查已经执行。
        assert_eq!(status["passed"], false);

        if count == 128 {
            register["input_digests"] = manifest["input_digests"].clone();
            for (index, expected_code) in [
                "INVALID_DESIGN_PLAN",
                "INVALID_CONTENT_PLAN",
                "UNCOVERED_JOURNEY",
                "INVALID_EVIDENCE",
            ]
            .into_iter()
            .enumerate()
            {
                let mut invalid = register.clone();
                match index {
                    0 => invalid["prototype_plan"]["pages"] = json!([]),
                    1 => invalid["prototype_plan"]["pages"][127]["id"] = json!("page-0"),
                    2 => {
                        invalid["prototype_plan"]["pages"][127]["actions"] = json!(["查看", "导出"])
                    }
                    _ => {
                        invalid["verification_cases"][3]["covers"]
                            .as_array_mut()
                            .unwrap()
                            .pop();
                    }
                }
                let error = api::execute(project.root(), "artifact_register", json!({
                    "operation_id":format!("invalid-{index}"),"expected_revision":project.revision(),"input":invalid
                })).unwrap_err();
                assert_eq!(error.code, expected_code);
            }
        }
    }
}

#[test]
fn passing_an_artifact_does_not_satisfy_an_uncovered_task_acceptance() {
    let mut project = Project::new();
    project.changes(
        vec![
            source("user", "user_statement", "退货期限 15 天"),
            source("model", "model_inference", "售后规则"),
        ],
        vec![json!({"path":"product/pm/artifacts/spec.md","content":"退货期限 15 天"})],
    );
    project.write(
        "task_start",
        json!({"id":"task","contract":contract("deliver","project","model_first")}),
    );
    project.checkpoint("knowledge", result());
    let mut synthesis = result();
    synthesis["assessment"] = assessment();
    synthesis["acceptance"] = json!([{"criterion":"明确退货规则","evidence_refs":["user"]}]);
    project.checkpoint("synthesis", synthesis);
    project.write("artifact_register", json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user"],"checks":[],"verification_cases":[{"id":"document-text","check":"business_review","procedure":"读取文档全文","expected":"退货期限 15 天","covers":[]}]}));
    project.review_document("spec");
    project.checkpoint("delivery", result());
    let response = api::execute(
        project.root(),
        "task_checkpoint",
        json!({"operation_id":"uncovered","expected_revision":project.revision(),"input":{"id":"task","task_revision":project.task()["revision"],"stage":"validation","result":result()}}),
    );
    assert_eq!(response.unwrap_err().code, "ACCEPTANCE_UNTESTED");
    assert_eq!(project.task()["stage"], "validation");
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
                    project.review_document("spec");
                    project.checkpoint("validation", result());
                }
                project.write(
                    "task_finish",
                    json!({"id":"task","task_revision":project.task()["revision"]}),
                );
                assert_eq!(project.task()["status"], "completed");
                assert!(project.root().join("product/pm/handoffs/task.md").is_file());
                let resume = || project.call("task_resume", json!({"id":"task"}));
                let finished = resume();
                assert_eq!(finished["completion_issues"], json!([]));
                if interaction == "deliver" {
                    assert_eq!(finished["delivery_status"]["spec"]["state"], "verified");
                    assert_eq!(finished["unverified_artifacts"], json!([]));
                    let path = finished["delivery_status"]["spec"]["rule_contract"]
                        .as_str()
                        .unwrap();
                    assert_eq!(finished["rule_consumers"][path], json!(["spec"]));
                    let evidence = project
                        .root()
                        .join("product/pm/artifacts/spec-business_review.log");
                    let original = fs::read(&evidence).unwrap();
                    fs::write(&evidence, "{}").unwrap();
                    let revision = project.revision();
                    let stale = resume();
                    assert_eq!(stale["delivery_status"]["spec"]["state"], "pending");
                    assert_eq!(stale["unverified_artifacts"], json!(["spec"]));
                    assert!(
                        stale["completion_issues"]
                            .to_string()
                            .contains("DELIVERY_INCOMPLETE")
                    );
                    assert_eq!(stale["task"], finished["task"]);
                    assert_eq!(stale["next_action"]["stale"], true);
                    assert_eq!(stale["next_action"]["terminal"], true);
                    assert!(!stale["next_action"].to_string().contains("task_revise"));
                    assert_eq!(project.revision(), revision);
                    fs::write(&evidence, original).unwrap();
                    assert_eq!(resume()["completion_issues"], json!([]));
                    assert!(!finished["next_action"].to_string().contains("task_finish"));
                    // 同名产物可被其它任务重新登记，须按原任务的验收条款复核。
                    project.write("artifact_register",json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user","model"],"checks":[],"verification_cases":[{"id":"document-text","check":"business_review","procedure":"核对全文","expected":"# 售后规则\n签收后 15 天内申请退货。","covers":[]}]}));
                    project.review_document("spec");
                    assert_eq!(
                        project.call("artifact_status", json!({"id":"spec"}))["passed"],
                        true
                    );
                    let replaced = project.call("task_resume", json!({"id":"task"}));
                    assert!(
                        replaced["completion_issues"]
                            .to_string()
                            .contains("ACCEPTANCE_UNTESTED")
                    );
                }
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
    assert!(project.task()["inputs"]["user"].is_string());
    project.checkpoint("knowledge", result());
    let path = project.root().join("product/pm/sources/user.md");
    let original = fs::read_to_string(&path).unwrap();
    fs::write(path, format!("{original}\n再次变更")).unwrap();
    assert_eq!(
        project.call("task_resume", json!({"id":"task"}))["invalidated_inputs"],
        json!(["user"])
    );
}

#[test]
fn revision_rejects_broken_references_before_writing() {
    let mut project = Project::new();
    project.changes(
        vec![source("user", "user_statement", "已给定的约束")],
        vec![],
    );
    let original = contract("discuss", "project", "model_first");
    project.write("task_start", json!({"id":"task","contract":original}));
    let mut child = original.clone();
    child["parent_id"] = json!("task");
    project.write("task_start", json!({"id":"child","contract":child}));
    let revision = project.revision();
    for (index, field, value) in [
        (0, "parent_id", json!("task")),
        (1, "parent_id", json!("absent")),
        (2, "context_refs", json!(["absent"])),
        (3, "parent_id", json!("child")),
    ] {
        let mut invalid = original.clone();
        invalid[field] = value;
        let response = api::execute(
            project.root(),
            "task_revise",
            json!({"operation_id":format!("bad-revision-{index}"),"expected_revision":revision,"input":{"id":"task","task_revision":1,"contract":invalid}}),
        );
        assert!(response.is_err(), "{field}");
        assert_eq!(project.revision(), revision);
    }
}

#[test]
fn invalid_inputs_cannot_write_internal_state_or_escape_root() {
    let project = Project::new();
    for path in [
        "../outside.md",
        "product/pm/artifacts/../../../../outside.md",
        ".pm-studio/runs/fake.json",
        "product/pm/artifacts/.pm-studio-write-hidden",
        "product/pm/artifacts/rooms/.cache/partial.json",
        "product/pm/artifacts/rooms/assets/node_modules/ignored.js",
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
    project.review_document("spec");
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
    let root = directory.path();
    fs::create_dir(root.join("demo")).unwrap();
    fs::write(root.join("demo/index.html"), "<title>商品商城</title>").unwrap();
    let arguments = json!({"directory":"demo"});
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"design_snapshot","arguments":arguments}})).unwrap();
    let response: Value =
        serde_json::from_str(&receiver.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap();
    let reply: Value =
        serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let cli = Command::new(binary)
        .arg("--root")
        .arg(root)
        .args(["call", "design_snapshot", "--input", &arguments.to_string()])
        .output()
        .unwrap();
    assert!(cli.status.success());
    assert_eq!(reply, serde_json::from_slice::<Value>(&cli.stdout).unwrap());
    assert_eq!(reply["boards"][0]["title"], "商品商城");
    assert!(!root.join(".pm-studio/canvas").exists());
    for path in [
        "/",
        "../demo",
        "demo/..",
        ".pm-studio",
        "node_modules",
        "demo/index.html",
    ] {
        assert_eq!(
            api::execute(root, "design_snapshot", json!({"directory":path}))
                .unwrap_err()
                .code,
            "PATH_REJECTED"
        );
    }
    fs::write(root.join("demo/canvas.json"), r#"{"version":2}"#).unwrap();
    assert_eq!(
        api::execute(root, "design_snapshot", arguments)
            .unwrap_err()
            .code,
        "DESIGN_UNAVAILABLE"
    );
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
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"method_read","arguments":{"id":"prototype-plan","reference":"design-reuse.md","_trace":{"task_id":"mcp-task","run_id":"mcp-run"}}}})).unwrap();
    let response: Value =
        serde_json::from_str(&receiver.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap();
    assert_ne!(response["result"]["isError"], true);
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"runtime_diagnostics","arguments":{"task_id":"mcp-task","run_id":"mcp-run"}}})).unwrap();
    let response: Value =
        serde_json::from_str(&receiver.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap();
    assert_ne!(response["result"]["isError"], true);
    let body: Value =
        serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(body["counts"]["usage:mcp:success"], 1);
    assert_eq!(
        body["runs"]["mcp-task:mcp-run:usage"]["methods"],
        json!(["prototype-plan:design-reuse.md"])
    );
    drop(input);
    child.wait().unwrap();
    let observed = pm_studio::observability::diagnostics(directory.path()).unwrap();
    assert_eq!(observed["counts"]["usage:mcp:success"], 4);
    assert_eq!(observed["latest_calls"]["usage:mcp"]["task_id"], "mcp-task");
    assert_eq!(observed["unfinished_calls"], 0);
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
    let mut register = json!({"id":"bundle","kind":"prototype","path":"product/pm/artifacts/index.html",
    "supporting_files":["product/pm/artifacts/style.css"],"prototype_pages":{"shop":"product/pm/artifacts/shop.html","checkout":"product/pm/artifacts/checkout.html"},
    "inputs":["user"],"checks":[],"prototype_plan":{"design_basis":"简洁商城","tokens":{"text":"#111"},"pages":[
        {"id":"shop","primary_job":"浏览商品","trace_refs":["user"],"required_text":["茶杯"],"actions":["购买"],"states":["库存充足"]},
        {"id":"checkout","primary_job":"提交订单","trace_refs":["user"],"required_text":["订单"],"actions":["提交"],"states":["提交成功"]}
    ]}});
    plan_fixture(&mut register);
    let isolated = "product/pm/artifacts/rooms";
    let dir = project.root().join(isolated);
    fs::create_dir_all(dir.join("assets")).unwrap();
    for file in ["index.html", "shop.html", "checkout.html", "style.css"] {
        fs::copy(dir.parent().unwrap().join(file), dir.join(file)).unwrap();
    }
    let mut rooms = register.clone();
    rooms["id"] = json!("rooms");
    rooms["path"] = json!(format!("{isolated}/index.html"));
    rooms["prototype_pages"] = json!({"shop":format!("{isolated}/shop.html"), "checkout":format!("{isolated}/checkout.html")});
    rooms["supporting_files"] = json!([]);
    fs::write(dir.join("assets/icon.svg"), "<svg/>").unwrap();
    project.write("artifact_register", rooms.clone());
    let mut delivery = contract("deliver", "project", "model_first");
    delivery["artifacts"] = json!(["rooms"]);
    project.write(
        "task_start",
        json!({"id":"room-review","contract":delivery}),
    );
    let snapshot = project.call("artifact_status", json!({"id":"rooms"}));
    let resumed = project.call("task_resume", json!({"id":"room-review"}));
    let args = resumed["delivery_status"]["rooms"]["design_snapshot"].clone();
    assert_eq!(args, json!({"directory":isolated}));
    let revision = project.revision();
    let design = project.call("design_snapshot", args);
    assert_eq!(project.revision(), revision);
    // 依赖目录和构建缓存可超过项目容量，不能挤占原型或接续任务的空间。
    for folder in [".cache", "assets/node_modules"] {
        fs::create_dir_all(dir.join(folder)).unwrap();
        fs::File::create(dir.join(folder).join("ignored.js"))
            .unwrap()
            .set_len(65 * 1024 * 1024)
            .unwrap();
    }
    assert_eq!(
        project.call("design_snapshot", json!({"directory":isolated})),
        design
    );
    assert_eq!(
        project.call("artifact_status", json!({"id":"rooms"})),
        snapshot
    );
    assert_eq!(
        project.call("task_resume", json!({"id":"room-review"}))["project_revision"],
        revision
    );
    // 普通隐藏文件仍有业务修订保护，且不会发布入画布。
    fs::write(dir.join(".draft.json"), "draft").unwrap();
    assert_ne!(project.revision(), revision);
    assert_eq!(
        project.call("design_snapshot", json!({"directory":isolated})),
        design
    );
    for file in design["files"].as_array().unwrap() {
        assert!(
            snapshot["manifest"]["file_digests"][format!("{isolated}/{}", file.as_str().unwrap())]
                .is_string()
        );
    }
    assert!(
        snapshot["manifest"]["file_digests"][format!("{isolated}/assets/icon.svg")].is_string()
    );
    for name in [
        "new.html",
        "assets/theme.css",
        "assets/icon.svg",
        "assets/photo.PNG",
        "app.mjs",
    ] {
        fs::write(dir.join(name), "changed").unwrap();
        let stale = project.call("artifact_status", json!({"id":"rooms"}));
        assert!(
            stale["stale_inputs"]
                .as_array()
                .unwrap()
                .contains(&json!(format!("{isolated}/{name}")))
        );
        project.write("artifact_register", rooms.clone());
    }
    fs::remove_file(dir.join("assets/icon.svg")).unwrap();
    assert_eq!(
        project.call("artifact_status", json!({"id":"rooms"}))["current"],
        false
    );
    project.write("artifact_register", rooms);
    fs::write(dir.join(".cache.json"), "unrelated").unwrap();
    fs::write(
        dir.parent().unwrap().join("separate-evidence.png"),
        "screenshot",
    )
    .unwrap();
    assert_eq!(
        project.call("artifact_status", json!({"id":"rooms"}))["current"],
        true
    );
    project.write("artifact_register", register.clone());
    let state = project.call("artifact_status", json!({"id":"bundle"}));
    assert_eq!(state["passed"], false);
    let reports = [
        "browser_interaction",
        "accessibility",
        "business_content",
        "visual",
        "layout",
    ]
    .into_iter()
    .map(|check| {
        project.report(
            "bundle",
            check,
            "passed",
            vec![(check, json!("fixture-observed"))],
        )
    })
    .collect::<Vec<_>>();
    project.write("artifact_check", json!({"id":"bundle","reports":reports}));
    assert_eq!(
        project.call("artifact_status", json!({"id":"bundle"}))["passed"],
        true
    );
    let canvas = "product/pm/artifacts/canvas.json";
    fs::write(project.root().join(canvas), r#"{"version":1}"#).unwrap();
    let added = project.call("artifact_status", json!({"id":"bundle"}));
    assert_eq!(added["passed"], false);
    assert!(
        added["stale_inputs"]
            .as_array()
            .unwrap()
            .contains(&json!(canvas))
    );
    project.write("artifact_register", register.clone());
    let registered = project.call("artifact_status", json!({"id":"bundle"}));
    assert_eq!(registered["current"], true);
    assert!(registered["manifest"]["file_digests"][canvas].is_string());
    fs::write(
        project.root().join(canvas),
        r#"{"version":1,"title":"新版"}"#,
    )
    .unwrap();
    let modified = project.call("artifact_status", json!({"id":"bundle"}));
    assert!(
        modified["stale_inputs"]
            .as_array()
            .unwrap()
            .contains(&json!(canvas))
    );
    assert_eq!(api::execute(project.root(), "artifact_check", json!({"operation_id":"stale-canvas","expected_revision":project.revision(),"input":{"id":"bundle","reports":[]}})).unwrap_err().code, "STALE_ARTIFACT");
    fs::remove_file(project.root().join(canvas)).unwrap();
    let removed = project.call("artifact_status", json!({"id":"bundle"}));
    assert!(
        removed["stale_inputs"]
            .as_array()
            .unwrap()
            .contains(&json!(canvas))
    );
    project.write("artifact_register", register.clone());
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
    let mut register = json!({"id":"demo","kind":"prototype","path":"product/pm/artifacts/shop.html","inputs":["user"],"checks":[],"prototype_plan":{"design_basis":"用户要求简洁商城","tokens":{"text":"#111111"},"pages":[{"id":"shop","primary_job":"浏览商品并加入购物车","trace_refs":["user"],"required_text":["茶杯"],"actions":["加入购物车"],"states":["购物车为空","已加入"]}]}});
    plan_fixture(&mut register);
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
fn visual_review_requires_bound_screenshots_states_and_observations() {
    let mut project = Project::new();
    project.changes(
        vec![source("user", "user_statement", "商城商品与购物车")],
        vec![json!({"path":"product/pm/artifacts/shop.html","content":"<section data-trace-page='shop'><article data-trace-ref='user'>茶杯<button>加入购物车</button></article></section>"})],
    );
    let mut register = json!({"id":"demo","kind":"prototype","path":"product/pm/artifacts/shop.html","inputs":["user"],"checks":[],"prototype_plan":{"design_basis":"用户要求简洁商城","tokens":{"text":"#111111"},"pages":[{"id":"shop","primary_job":"浏览商品并加入购物车","trace_refs":["user"],"required_text":["茶杯"],"actions":["加入购物车"],"states":["购物车为空","已加入"]}]}});
    plan_fixture(&mut register);
    project.write("artifact_register", register);
    let report = project.report(
        "demo",
        "visual",
        "passed",
        vec![("visual", json!("fixture-observed"))],
    );
    let path = project.root().join("product/pm/artifacts/demo-visual.log");
    let valid: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for (operation, pointer, value) in [
        ("geometry-only", "/observations/visual_reviews", Value::Null),
        ("no-picture", "/attachments", json!([])),
        (
            "empty-review",
            "/observations/visual_reviews/0/observation",
            json!(" "),
        ),
        (
            "wrong-design",
            "/observations/visual_reviews/0/design_ref",
            json!("unused-library"),
        ),
        (
            "wrong-state",
            "/observations/visual_reviews/0/state",
            json!("not-in-plan"),
        ),
        (
            "wrong-viewport",
            "/observations/visual_reviews/0/viewport",
            json!("mobile"),
        ),
        ("no-states", "/observations/visual_reviews", json!([])),
        (
            "partial-states",
            "/observations/visual_reviews",
            json!([valid["observations"]["visual_reviews"][0]]),
        ),
        (
            "open-blocker",
            "/observations/visual_reviews/0/blockers",
            json!(["状态文字不可见"]),
        ),
    ] {
        let mut log = valid.clone();
        *log.pointer_mut(pointer).unwrap() = value;
        fs::write(&path, serde_json::to_vec(&log).unwrap()).unwrap();
        assert_eq!(
            api::execute(project.root(), "artifact_check", json!({"operation_id":operation,"expected_revision":project.revision(),"input":{"id":"demo","reports":[report]}})).unwrap_err().code,
            "INVALID_EVIDENCE",
            "{operation}"
        );
    }
    let mut blocked = valid.clone();
    blocked["observations"]["visual_reviews"][0]["blockers"] = json!(["状态文字不可见"]);
    fs::write(&path, serde_json::to_vec(&blocked).unwrap()).unwrap();
    let mut failed = report.clone();
    failed["status"] = json!("failed");
    project.write("artifact_check", json!({"id":"demo","reports":[failed]}));
    assert!(
        project.call("artifact_status", json!({"id":"demo"}))["missing_or_failed_checks"]
            .as_array()
            .unwrap()
            .contains(&json!("visual"))
    );
    let screenshot = project
        .root()
        .join(valid["attachments"][0].as_str().unwrap());
    let png = fs::read(&screenshot).unwrap();
    {
        let mut writer = png::Encoder::new(fs::File::create(&screenshot).unwrap(), 1, 1)
            .write_header()
            .unwrap();
        writer.write_image_data(&[0]).unwrap();
        writer.finish().unwrap();
    }
    fs::write(&path, serde_json::to_vec(&valid).unwrap()).unwrap();
    assert_eq!(api::execute(project.root(), "artifact_check", json!({"operation_id":"wrong-visual-size","expected_revision":project.revision(),"input":{"id":"demo","reports":[report]}})).unwrap_err().code, "INVALID_EVIDENCE");
    fs::write(&screenshot, "0 elements outside the board").unwrap();
    fs::write(&path, serde_json::to_vec(&valid).unwrap()).unwrap();
    assert_eq!(api::execute(project.root(), "artifact_check", json!({"operation_id":"log-as-image","expected_revision":project.revision(),"input":{"id":"demo","reports":[report]}})).unwrap_err().code, "INVALID_EVIDENCE");
    fs::write(&screenshot, &png[..24]).unwrap();
    assert_eq!(api::execute(project.root(), "artifact_check", json!({"operation_id":"header-as-image","expected_revision":project.revision(),"input":{"id":"demo","reports":[report]}})).unwrap_err().code, "INVALID_EVIDENCE");
    fs::write(&screenshot, &png[..png.len() - 12]).unwrap();
    assert_eq!(api::execute(project.root(), "artifact_check", json!({"operation_id":"missing-iend","expected_revision":project.revision(),"input":{"id":"demo","reports":[report]}})).unwrap_err().code, "INVALID_EVIDENCE");
    let mut damaged = png.clone();
    let data = damaged
        .windows(4)
        .position(|marker| marker == b"IDAT")
        .unwrap()
        + 4;
    damaged[data] ^= 1;
    fs::write(&screenshot, damaged).unwrap();
    assert_eq!(api::execute(project.root(), "artifact_check", json!({"operation_id":"damaged-data","expected_revision":project.revision(),"input":{"id":"demo","reports":[report]}})).unwrap_err().code, "INVALID_EVIDENCE");
    fs::write(&screenshot, png).unwrap();
    project.write("artifact_check", json!({"id":"demo","reports":[report]}));
    assert!(
        !project.call("artifact_status", json!({"id":"demo"}))["missing_or_failed_checks"]
            .as_array()
            .unwrap()
            .contains(&json!("visual"))
    );
    let unavailable = project.report(
        "demo",
        "visual",
        "unavailable",
        vec![("visual", Value::Null)],
    );
    project.write(
        "artifact_check",
        json!({"id":"demo","reports":[unavailable]}),
    );
    assert!(
        project.call("artifact_status", json!({"id":"demo"}))["missing_or_failed_checks"]
            .as_array()
            .unwrap()
            .contains(&json!("visual"))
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
    project.review_document("spec");
    assert_eq!(
        project.call("artifact_status", json!({"id":"spec"}))["passed"],
        true
    );
    fs::write(
        project
            .root()
            .join("product/pm/artifacts/spec-business_review.log"),
        "检查失败",
    )
    .unwrap();
    assert_eq!(
        project.call("artifact_status", json!({"id":"spec"}))["passed"],
        false
    );
}

#[test]
fn independent_observations_cannot_be_overridden_by_a_success_report() {
    let mut project = Project::new();
    project.changes(
        vec![source("user", "user_statement", "新应用返回后仍可见")],
        vec![json!({"path":"product/pm/artifacts/spec.md","content":"新应用返回后仍可见"})],
    );
    project.write("artifact_register", json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user"],"checks":[],"verification_cases":[{"id":"visible","check":"business_review","procedure":"检查创建后真实观察","expected":"app-1","covers":[]}]}));
    let report = project.report(
        "spec",
        "business_review",
        "passed",
        vec![("visible", json!("missing"))],
    );
    let report_path = project.root().join(report["evidence"][0].as_str().unwrap());
    let mut execution: Value = serde_json::from_slice(&fs::read(&report_path).unwrap()).unwrap();
    execution["results"][0]["actual"] = json!({"value":true});
    fs::write(&report_path, serde_json::to_vec(&execution).unwrap()).unwrap();
    let request = |operation: &str, report: Value| json!({"operation_id":operation,"expected_revision":project.revision(),"input":{"id":"spec","reports":[report]}});
    assert_eq!(
        api::execute(project.root(), "artifact_check", request("forged", report))
            .unwrap_err()
            .code,
        "INVALID_EVIDENCE"
    );

    let report = project.report(
        "spec",
        "business_review",
        "passed",
        vec![("visible", json!("app-1"))],
    );
    let log_path = project
        .root()
        .join("product/pm/artifacts/spec-business_review.log");
    let valid: Value = serde_json::from_slice(&fs::read(&log_path).unwrap()).unwrap();
    for (operation, pointer, value) in [
        ("error-hidden", "/errors", json!(["创建后页面没有该应用"])),
        ("wrong-object", "/case_id", json!("other")),
        ("wrong-digest", "/target_digest", json!("old")),
        ("missing-observation", "/observations", json!({})),
    ] {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        fs::write(&log_path, serde_json::to_vec(&invalid).unwrap()).unwrap();
        assert_eq!(
            api::execute(
                project.root(),
                "artifact_check",
                request(operation, report.clone())
            )
            .unwrap_err()
            .code,
            "INVALID_EVIDENCE",
            "{operation}"
        );
    }
    fs::write(&log_path, serde_json::to_vec(&valid).unwrap()).unwrap();
    let mut execution: Value = serde_json::from_slice(&fs::read(&report_path).unwrap()).unwrap();
    execution["results"][0]["evidence"] = report["evidence"].clone();
    fs::write(&report_path, serde_json::to_vec(&execution).unwrap()).unwrap();
    assert_eq!(
        api::execute(
            project.root(),
            "artifact_check",
            request("self-reference", report)
        )
        .unwrap_err()
        .code,
        "INVALID_EVIDENCE"
    );
}

#[test]
fn changed_verification_contract_rejects_old_observations_for_identical_files() {
    let mut project = Project::new();
    project.changes(
        vec![source("user", "user_statement", "规则保持确定")],
        vec![json!({"path":"product/pm/artifacts/spec.md","content":"规则保持确定"})],
    );
    let mut registration = json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user"],"checks":[],"verification_cases":[{"id":"rule","check":"business_review","procedure":"核对规则正文","expected":"规则保持确定","covers":[]}]});
    project.write("artifact_register", registration.clone());
    let before = project.call("artifact_status", json!({"id":"spec"}))["manifest"].clone();
    let report = project.report(
        "spec",
        "business_review",
        "passed",
        vec![("rule", json!("规则保持确定"))],
    );
    registration["verification_cases"][0]["procedure"] = json!("增加额度耗尽后拒绝调用的核对");
    project.write("artifact_register", registration);
    let after = project.call("artifact_status", json!({"id":"spec"}))["manifest"].clone();
    assert_eq!(before["artifact_digest"], after["artifact_digest"]);
    assert_ne!(before["verification_digest"], after["verification_digest"]);
    let mut remapped: pm_studio::delivery::ArtifactManifest =
        serde_json::from_value(after.clone()).unwrap();
    remapped.path = "product/pm/artifacts/other.md".into();
    assert!(pm_studio::delivery::verification::validate_manifest(&remapped).is_err());
    let error = api::execute(project.root(), "artifact_check", json!({"operation_id":"stale-contract","expected_revision":project.revision(),"input":{"id":"spec","reports":[report]}})).unwrap_err();
    assert_eq!(error.code, "INVALID_EVIDENCE");
    let fresh = project.report(
        "spec",
        "business_review",
        "passed",
        vec![("rule", json!("规则保持确定"))],
    );
    project.write("artifact_check", json!({"id":"spec","reports":[fresh]}));
    assert_eq!(
        project.call("artifact_status", json!({"id":"spec"}))["passed"],
        true
    );
}

#[test]
fn boolean_conclusions_empty_steps_and_self_comparisons_are_rejected() {
    use pm_studio::delivery::verification::{VerificationCase, validate_cases};
    let case = json!({"id":"permission","check":"browser_interaction","procedure":"选中只读密钥并尝试写入","covers":[],"expected":{"status":true},"assertions":[{"id":"status","pointer":"/response/text","operator":"equal","operand":{"kind":"literal","value":"403"}}],"steps":[{"action":"open","page":"sandbox"},{"action":"click","selector":"#send"},{"action":"observe","id":"response","selector":"#response","storage_key":null}]});
    let parsed: VerificationCase = serde_json::from_value(case.clone()).unwrap();
    validate_cases(&["browser_interaction".into()], &[parsed], None).unwrap();
    for (pointer, replacement) in [
        ("/assertions/0/operand/value", json!(true)),
        (
            "/assertions/0/operand",
            json!({"kind":"observation","pointer":"/response/text"}),
        ),
        ("/assertions/0/pointer", json!("/not-collected/status")),
        ("/steps", json!([])),
        ("/steps/2/id", json!("_execution")),
    ] {
        let mut invalid = case.clone();
        *invalid.pointer_mut(pointer).unwrap() = replacement;
        let parsed = serde_json::from_value(invalid).unwrap();
        assert!(
            validate_cases(&["browser_interaction".into()], &[parsed], None).is_err(),
            "{pointer}"
        );
    }
    let mut document = case;
    document["check"] = json!("business_review");
    document["steps"] = json!([]);
    document["assertions"][0]["operand"]["value"] = json!({"documented":true});
    assert!(
        validate_cases(
            &["business_review".into()],
            &[serde_json::from_value(document).unwrap()],
            None
        )
        .is_err()
    );
}

#[test]
fn shared_rule_contract_rejects_omissions_drift_and_unbound_files() {
    use pm_studio::delivery::{ArtifactKind, ArtifactManifest, verification::verify_rule_contract};
    let mut project = Project::new();
    project.changes(
        vec![source("user", "user_statement", "只读密钥不得写入")],
        vec![json!({"path":"product/pm/artifacts/spec.md","content":"只读密钥不得写入"})],
    );
    project.write("artifact_register", json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user"],"checks":[]}));
    let manifest: ArtifactManifest = serde_json::from_value(
        project.call("artifact_status", json!({"id":"spec"}))["manifest"].clone(),
    )
    .unwrap();
    let workspace = Workspace::open(project.root()).unwrap();
    verify_rule_contract(&workspace, &manifest).unwrap();
    for variant in [
        "missing-rule",
        "changed-precondition",
        "missing-contract",
        "unbound-contract",
        "duplicate-definition",
    ] {
        let mut invalid = manifest.clone();
        match variant {
            "missing-rule" => invalid.business_rules.clear(),
            "changed-precondition" => {
                invalid.business_rules[0].precondition = "无需入驻审核".into()
            }
            "missing-contract" => invalid.rule_contract = None,
            "unbound-contract" => {
                invalid
                    .file_digests
                    .remove(manifest.rule_contract.as_ref().unwrap());
            }
            _ => {
                let file = project
                    .root()
                    .join(manifest.rule_contract.as_ref().unwrap());
                let mut rules: Vec<Value> =
                    serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
                rules.push(rules[0].clone());
                fs::write(file, serde_json::to_vec(&rules).unwrap()).unwrap();
            }
        }
        assert!(
            verify_rule_contract(&workspace, &invalid).is_err(),
            "{variant}"
        );
    }
    let mut prototype = manifest.clone();
    prototype.id = "prototype".into();
    prototype.kind = ArtifactKind::Prototype;
    prototype.rule_contract = Some("product/pm/artifacts/different-rules.json".into());
    fs::write(
        project.root().join("product/pm/manifests/prototype.json"),
        serde_json::to_vec(&prototype).unwrap(),
    )
    .unwrap();
    assert_eq!(
        pm_studio::delivery::ensure_delivered(&workspace, &["spec".into(), "prototype".into()])
            .unwrap_err()
            .code,
        "RULE_CONTRACT_MISMATCH"
    );
    drop(workspace);
    assert_eq!(
        project.call("artifact_status", json!({"id":"spec"}))["passed"],
        false
    );
}

#[test]
fn document_and_prototype_can_complete_using_the_same_rule_inventory() {
    let mut project = Project::new();
    project.changes(vec![source("user","user_statement","核对同一规则的文档和原型")], vec![
        json!({"path":"product/pm/artifacts/spec.md","content":"应用状态需要验证"}),
        json!({"path":"product/pm/artifacts/app.html","content":"<main data-trace-page='app'><p data-trace-ref='user'>应用</p><button>创建</button></main>"}),
    ]);
    project.write("artifact_register",json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user"],"checks":[]}));
    project.review_document("spec");
    let document = project.call("artifact_status", json!({"id":"spec"}))["manifest"].clone();
    let mut prototype = json!({"id":"app","kind":"prototype","path":"product/pm/artifacts/app.html","inputs":["user"],"checks":[],"rule_contract":document["rule_contract"],"business_rules":document["business_rules"],"prototype_plan":{"design_basis":"桌面应用状态","tokens":{"text":"#111"},"pages":[{"id":"app","primary_job":"创建应用","trace_refs":["user"],"required_text":["应用"],"actions":["创建"],"states":["已创建"]}]}});
    plan_fixture(&mut prototype);
    prototype["verification_cases"][0]["covers"]
        .as_array_mut()
        .unwrap()
        .push(json!("rule:fixture"));
    prototype["business_rules"][0]["success_case"] = json!("browser_interaction");
    project.write("artifact_register", prototype);
    let reports = [
        "browser_interaction",
        "business_content",
        "accessibility",
        "visual",
        "layout",
    ]
    .into_iter()
    .map(|check| {
        project.report(
            "app",
            check,
            "passed",
            vec![(check, json!("fixture-observed"))],
        )
    })
    .collect::<Vec<_>>();
    project.write("artifact_check", json!({"id":"app","reports":reports}));
    let workspace = Workspace::open(project.root()).unwrap();
    pm_studio::delivery::ensure_delivered(&workspace, &["spec".into(), "app".into()]).unwrap();
    drop(workspace);
    let file = project
        .root()
        .join(document["rule_contract"].as_str().unwrap());
    let mut rules: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    rules[0]["effect"] = json!("新增审批前置条件");
    fs::write(file, serde_json::to_vec(&rules).unwrap()).unwrap();
    for id in ["spec", "app"] {
        assert_eq!(
            project.call("artifact_status", json!({"id":id}))["passed"],
            false
        );
    }
}

#[test]
fn review_requires_actual_registered_quotes_and_explanation() {
    let mut project = Project::new();
    project.changes(vec![source("user","user_statement","返回明确状态码")],vec![json!({"path":"product/pm/artifacts/spec.md","content":"POST 成功返回 201，拒绝返回 403"})]);
    project.write("artifact_register", json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user"],"checks":[]}));
    let report = project.report(
        "spec",
        "business_review",
        "passed",
        vec![("document-text", json!("POST 成功返回 201，拒绝返回 403"))],
    );
    let file = project
        .root()
        .join("product/pm/artifacts/spec-business_review.log");
    let valid: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    for (index, (pointer, value)) in [
        ("/observations/citations", json!([])),
        ("/observations/citations/0/quote", json!("POST 返回 200")),
        (
            "/observations/citations/0/path",
            json!("product/pm/artifacts/unregistered.md"),
        ),
        ("/observations/rationale", json!(" ")),
        ("/observations/value", json!(true)),
    ]
    .into_iter()
    .enumerate()
    {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        fs::write(&file, serde_json::to_vec(&invalid).unwrap()).unwrap();
        assert_eq!(api::execute(project.root(),"artifact_check",json!({"operation_id":format!("review-{index}"),"expected_revision":project.revision(),"input":{"id":"spec","reports":[report.clone()]}})).unwrap_err().code,"INVALID_EVIDENCE");
    }
    fs::write(file, serde_json::to_vec(&valid).unwrap()).unwrap();
    project.write("artifact_check", json!({"id":"spec","reports":[report]}));
    assert_eq!(
        project.call("artifact_status", json!({"id":"spec"}))["passed"],
        true
    );
}

#[test]
fn business_rules_require_decisions_sources_and_distinct_failure_cases() {
    let mut project = Project::new();
    project.changes(
        vec![source("user", "user_statement", "审核需原因并支持重提")],
        vec![
            json!({"path":"product/pm/artifacts/spec.md","content":"驳回必须填写原因；修改后重提"}),
        ],
    );
    project.write("artifact_register", json!({"id":"spec","kind":"document","path":"product/pm/artifacts/spec.md","inputs":["user"],"checks":[]}));
    let registered = project.call("artifact_status", json!({"id":"spec"}))["manifest"].clone();
    let mut manifest: pm_studio::delivery::ArtifactManifest =
        serde_json::from_value(registered).unwrap();
    let mut failure = manifest.verification_cases[0].clone();
    failure.id = "missing-reason".into();
    manifest.verification_cases.push(failure);
    manifest.business_rules[0].failure_case = Some("missing-reason".into());
    manifest.business_rules[0].no_failure_reason = None;
    pm_studio::delivery::verification::validate_rules(&manifest).unwrap();
    for value in ["unresolved", "unknown"] {
        let mut invalid = serde_json::to_value(&manifest).unwrap();
        invalid["business_rules"][0]["status"] = json!(value);
        let parsed = serde_json::from_value::<pm_studio::delivery::ArtifactManifest>(invalid);
        assert!(
            parsed.is_err()
                || pm_studio::delivery::verification::validate_rules(&parsed.unwrap()).is_err()
        );
    }
    for failure in ["missing", "document-text"] {
        manifest.business_rules[0].failure_case = Some(failure.into());
        assert!(pm_studio::delivery::verification::validate_rules(&manifest).is_err());
    }
    manifest.business_rules[0].failure_case = Some("missing-reason".into());
    manifest.business_rules[0].source_refs = vec!["unregistered".into()];
    assert!(pm_studio::delivery::verification::validate_rules(&manifest).is_err());
}

#[test]
fn desktop_is_default_and_additional_viewports_need_a_requirement_source() {
    use pm_studio::delivery::prototype::{PrototypePlan, validate_plan};
    let mut registration = json!({"prototype_plan":{"design_basis":"桌面应用","tokens":{"text":"#111"},"pages":[{"id":"app","primary_job":"创建应用","trace_refs":["user"],"required_text":["应用"],"actions":["创建"],"states":["已创建"]}]}});
    plan_fixture(&mut registration);
    let mut plan: PrototypePlan =
        serde_json::from_value(registration["prototype_plan"].clone()).unwrap();
    let inputs = std::collections::BTreeMap::from([("user".into(), "digest".into())]);
    assert_eq!(plan.viewports.len(), 1);
    assert_eq!(
        (plan.viewports[0].width, plan.viewports[0].height),
        (1920, 1080)
    );
    validate_plan(&plan, &inputs).unwrap();
    plan.viewports[0].width = 390;
    assert_eq!(
        validate_plan(&plan, &inputs).unwrap_err().code,
        "INVALID_VIEWPORT"
    );
    plan.viewports[0].source_ref = Some("user".into());
    validate_plan(&plan, &inputs).unwrap();
    plan.viewports.push(plan.viewports[0].clone());
    assert!(validate_plan(&plan, &inputs).is_err());
}

#[test]
fn a_layout_boolean_cannot_override_overflow_measurements() {
    let mut project = Project::new();
    project.changes(vec![source("user", "user_statement", "桌面应用")], vec![json!({"path":"product/pm/artifacts/app.html","content":"<main data-trace-page='app'><button data-trace-ref='user'>应用</button></main>"})]);
    let mut registration = json!({"id":"app","kind":"prototype","path":"product/pm/artifacts/app.html","inputs":["user"],"checks":[],"prototype_plan":{"design_basis":"桌面应用","tokens":{"text":"#111"},"pages":[{"id":"app","primary_job":"创建应用","trace_refs":["user"],"required_text":["应用"],"actions":["创建"],"states":["已创建"]}]}});
    plan_fixture(&mut registration);
    project.write("artifact_register", registration);
    let mut report = project.report(
        "app",
        "layout",
        "passed",
        vec![("layout", json!("fixture-observed"))],
    );
    let log_path = project.root().join("product/pm/artifacts/app-layout.log");
    let mut log: Value = serde_json::from_slice(&fs::read(&log_path).unwrap()).unwrap();
    let screenshot = project.root().join(log["attachments"][0].as_str().unwrap());
    let png = fs::read(&screenshot).unwrap();
    fs::write(&screenshot, &png[..24]).unwrap();
    assert_eq!(api::execute(project.root(), "artifact_check", json!({"operation_id":"layout-header","expected_revision":project.revision(),"input":{"id":"app","reports":[report]}})).unwrap_err().code, "INVALID_EVIDENCE");
    fs::write(&screenshot, png).unwrap();
    log["observations"]["layout"][0]["document_width"] = json!(2100);
    fs::write(&log_path, serde_json::to_vec(&log).unwrap()).unwrap();
    assert_eq!(api::execute(project.root(), "artifact_check", json!({"operation_id":"overflow","expected_revision":project.revision(),"input":{"id":"app","reports":[report]}})).unwrap_err().code, "INVALID_EVIDENCE");
    report["status"] = json!("failed");
    project.write("artifact_check", json!({"id":"app","reports":[report]}));
    let state = project.call("artifact_status", json!({"id":"app"}));
    assert!(
        state["missing_or_failed_checks"]
            .as_array()
            .unwrap()
            .contains(&json!("layout"))
    );
}

#[test]
fn registered_bundle_rejects_links_to_an_old_version_even_if_it_exists() {
    let files = std::collections::BTreeMap::from([
        ("pm/artifacts/current.html".into(), "digest".into()),
        ("pm/artifacts/assets/style.css".into(), "digest".into()),
    ]);
    assert!(
        pm_studio::delivery::prototype::inspect_links(
            "<a href='./current.html?app=1'>应用</a><link href='assets/style.css'>",
            "pm/artifacts/current.html",
            &files
        )
        .unwrap()
        .is_empty()
    );
    assert_eq!(
        pm_studio::delivery::prototype::inspect_links(
            "<a href='old.html'>旧应用</a>",
            "pm/artifacts/current.html",
            &files
        )
        .unwrap()
        .len(),
        1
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
            "tests/setup.rs",
            "tests/browser_verification.mjs",
        ]
        .contains(&path);
        assert!(
            runtime_directory || public_file,
            "unexpected package file: {path}"
        );
    }
    let canvas: Value = serde_json::from_str(include_str!("../src/canvas/manifest.json")).unwrap();
    for group in ["browser", "runtime"] {
        for file in canvas[group].as_array().unwrap() {
            let name = format!("src/canvas/{}", file.as_str().unwrap());
            assert!(manifest.lines().any(|path| path == name), "missing {name}");
        }
    }
    assert!(manifest.lines().any(|path| path == "src/design.rs"));
    for required in [
        "SKILL.md",
        "references/canvas.md",
        "references/design-reuse.md",
        "scripts/setup.mjs",
        "scripts/hook.mjs",
        "agents/openai.yaml",
    ] {
        assert!(
            manifest
                .lines()
                .any(|path| path == format!(".agents/skills/pm-studio/{required}"))
        );
    }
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
            assert!(path.canonicalize().unwrap().starts_with(&root));
            if path == root.join("agents/openai.yaml") {
                let content = fs::read_to_string(&path).unwrap();
                let config: serde_yaml_ng::Value = serde_yaml_ng::from_str(&content).unwrap();
                assert_eq!(
                    config["interface"]["display_name"].as_str(),
                    Some("PM Studio")
                );
                assert_eq!(
                    config["policy"]["allow_implicit_invocation"].as_bool(),
                    Some(true)
                );
                assert!(
                    config["interface"]["default_prompt"]
                        .as_str()
                        .unwrap()
                        .contains("$pm-studio")
                );
                continue;
            }
            if matches!(
                path.extension().and_then(|ext| ext.to_str()),
                Some("mjs" | "py" | "js" | "html" | "css")
            ) {
                assert!(
                    [
                        root.join("scripts/setup.mjs"),
                        root.join("scripts/hook.mjs"),
                        root.join("scripts/verify-browser.mjs"),
                        root.join("scripts/verify-editability.mjs"),
                        root.join("scripts/request-example.py"),
                    ]
                    .contains(&path)
                );
                continue;
            }
            assert_eq!(path.extension().and_then(|ext| ext.to_str()), Some("md"));
            let content = fs::read_to_string(&path).unwrap();
            for link in content.split("](").skip(1) {
                let target = link.split(')').next().unwrap();
                if target.starts_with("https://") || target.starts_with('#') {
                    continue;
                }
                let (filename, anchor) = target
                    .split_once('#')
                    .map_or((target, None), |(file, anchor)| (file, Some(anchor)));
                let target = path.parent().unwrap().join(filename);
                let resolved = target.canonicalize().unwrap_or_else(|error| {
                    panic!("{} -> {}: {error}", path.display(), target.display())
                });
                assert!(resolved.starts_with(&root));
                assert!(resolved.is_file());
                if let Some(anchor) = anchor {
                    assert!(
                        fs::read_to_string(&resolved)
                            .unwrap()
                            .contains(&format!("id=\"{anchor}\"")),
                        "{} 缺少锚点 {anchor}",
                        resolved.display()
                    );
                }
            }
        }
    }
}

#[test]
fn method_search_respects_named_methods_and_domain_vocabulary() {
    for (query, expected) in [
        ("/pm-need 我想做个会员体系重构 --auto", "task-orchestration"),
        (
            "使用 /PM-IA梳理访谈、需求、原型和市场竞争",
            "information-architecture",
        ),
        (
            "用 process-flow 说明角色与权限、来源和检索规则",
            "process-flow",
        ),
        ("TAM SAM SOM", "market-research"),
        ("置信区间 显著性 SRM", "experiment-evaluation"),
    ] {
        let found = pm_studio::capabilities::search(query, 1).unwrap();
        assert_eq!(found["methods"][0]["id"], expected, "{query}");
        assert!(found["methods"][0].get("body").is_none());
    }
    assert_eq!(
        pm_studio::capabilities::search("pm-unknown-zzz", 5).unwrap()["total"],
        0
    );
}

#[test]
fn bundled_methods_have_separate_readable_references_and_fixed_versions() {
    let methods = pm_studio::capabilities::catalog().unwrap();
    assert_eq!(methods.len(), 52);
    let canvas = pm_studio::capabilities::read("prototype-plan", None, Some("canvas.md")).unwrap();
    assert_eq!(
        canvas["content"].as_str().unwrap(),
        include_str!("../.agents/skills/pm-studio/references/canvas.md")
    );
    assert_eq!(
        pm_studio::capabilities::read("prototype-plan", None, Some("penpot.md"))
            .unwrap_err()
            .code,
        "REFERENCE_NOT_FOUND"
    );
    for query in ["设计体系 组件复用", "shadcn", "UI UX Pro Max"] {
        let found = pm_studio::capabilities::search(query, 5).unwrap();
        assert!(
            found["methods"]
                .as_array()
                .unwrap()
                .iter()
                .any(|method| method["id"] == "prototype-plan"),
            "{query}"
        );
    }
    let reuse =
        pm_studio::capabilities::read("prototype-plan", None, Some("design-reuse.md")).unwrap();
    assert_eq!(
        reuse["content"].as_str().unwrap(),
        include_str!("../.agents/skills/pm-studio/references/design-reuse.md")
    );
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
fn design_generation_validates_targets_and_keeps_business_state_unchanged() {
    let project = Project::new();
    let root = project.root();
    fs::create_dir(root.join("demo")).unwrap();
    fs::write(root.join("demo/index.html"), "<h1>画板</h1>").unwrap();
    let revision = project.revision();
    let input = json!({"directory":"demo","run_id":"draw-1","phase":"begin","files":["index.html"],"targets":[{"file":"index.html","selector":"h1"}],"label":"正在绘制标题"});
    let mut invalid = Vec::new();
    for file in [
        "../index.html",
        "/index.html",
        "a/../../index.html",
        "node_modules/a.js",
        ".secret/a.html",
        "a\\b.html",
        "a:bad.html",
        "a.txt",
    ] {
        let mut value = input.clone();
        value["files"] = json!([file]);
        invalid.push(value);
    }
    for target in [
        json!({"file":"index.html"}),
        json!({"file":"other.html","selector":"h1"}),
        json!({"file":"index.html","selector":"h1","offset":0}),
        json!({"file":"index.html","path":[]}),
        json!({"file":"index.html","offset":3145729}),
        json!({"file":"index.html","selector":"h1\n"}),
    ] {
        let mut value = input.clone();
        value["targets"] = json!([target]);
        invalid.push(value);
    }
    for (field, value) in [
        ("files", json!([])),
        ("phase", json!("waiting")),
        ("run_id", json!("../bad")),
        ("label", json!(" ")),
        ("unexpected", json!(true)),
    ] {
        let mut body = input.clone();
        body[field] = value;
        invalid.push(body);
    }
    for body in invalid {
        assert!(
            api::execute(root, "design_generation", body.clone()).is_err(),
            "{body}"
        );
        assert!(
            !root.join(".pm-studio/canvas").exists(),
            "无效输入不能产生绘制副作用"
        );
    }
    let started = project.call("design_generation", input);
    let updated = project.call("design_generation", json!({"directory":"demo","run_id":"draw-1","phase":"update","files":["index.html"],"targets":[{"file":"index.html","offset":0}]}));
    assert!(updated["at"].as_u64() > started["at"].as_u64());
    let ended = project.call(
        "design_generation",
        json!({"directory":"demo","run_id":"draw-1","phase":"end"}),
    );
    assert_eq!(ended["files"], json!(["index.html"]));
    assert_eq!(project.revision(), revision);
    assert_eq!(
        fs::read_to_string(root.join("demo/index.html")).unwrap(),
        "<h1>画板</h1>"
    );
    // 尚未创建的文件可以预告，终态可取消；不会替 Agent 创建文件。
    project.call(
        "design_generation",
        json!({"directory":"demo","run_id":"draw-2","phase":"begin","files":["new.HTML"],"targets":[{"file":"new.HTML","selector":"h1"}]}),
    );
    project.call(
        "design_generation",
        json!({"directory":"demo","run_id":"draw-2","phase":"cancel"}),
    );
    assert!(!root.join("demo/new.HTML").exists());
    let folder = root.join(format!(
        ".pm-studio/canvas/{}/generation",
        &pm_studio::contracts::digest(b"demo")[..20]
    ));
    let marker = folder.join(format!("{}.json", pm_studio::contracts::digest(b"draw-1")));
    let mut expired: Value = serde_json::from_slice(&fs::read(&marker).unwrap()).unwrap();
    expired["at"] = json!(0);
    fs::write(&marker, serde_json::to_vec(&expired).unwrap()).unwrap();
    project.call(
        "design_generation",
        json!({"directory":"demo","run_id":"draw-3","phase":"begin","files":["index.html"]}),
    );
    assert!(!marker.exists(), "过期标记被清理");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("demo/index.html"), root.join("demo/link.html"))
            .unwrap();
        assert!(
            api::execute(
                root,
                "design_generation",
                json!({"directory":"demo","run_id":"bad","phase":"begin","files":["link.html"]})
            )
            .is_err()
        );
    }
    for index in 4..=9 {
        project.call("design_generation", json!({"directory":"demo","run_id":format!("draw-{index}"),"phase":"begin","files":["index.html"]}));
    }
    assert_eq!(
        api::execute(
            root,
            "design_generation",
            json!({"directory":"demo","run_id":"draw-10","phase":"begin","files":["index.html"]})
        )
        .unwrap_err()
        .code,
        "GENERATION_LIMIT"
    );
}

#[test]
fn design_ai_native_crud_and_implicit_presence_work_together() {
    let project = Project::new();
    let root = project.root();
    fs::create_dir(root.join("demo")).unwrap();
    fs::write(
        root.join("demo/index.html"),
        "<!doctype html><html><body><main id=\"app\"><h1 data-trace-ref=\"hero\">初始标题</h1></main></body></html>",
    )
    .unwrap();
    // 校验 design_generation 新增字段的输入边界
    assert!(
        api::execute(
            root,
            "design_generation",
            json!({"directory":"demo","run_id":"bad-color","phase":"begin","files":["index.html"],"actor":{"color":"orange"}})
        )
        .is_err()
    );
    assert!(
        api::execute(
            root,
            "design_generation",
            json!({"directory":"demo","run_id":"bad-bounds","phase":"begin","files":["index.html"],"bounds":{"x":0,"y":0,"width":0,"height":100}})
        )
        .is_err()
    );
    // design_read 支持 selector / include_html 与 actor 隐式 inspect 活动
    let read = project.call(
        "design_read",
        json!({
            "directory": "demo",
            "file": "index.html",
            "selector": "#app",
            "include_html": true,
            "actor": {"id": "agent-reader", "name": "审阅者", "color": "#0D9488"}
        }),
    );
    assert_eq!(read["total"], 2);
    assert_eq!(read["items"][0]["selector"], "#app");
    assert!(
        read["items"][0]["outer_html"]
            .as_str()
            .unwrap()
            .contains("初始标题")
    );

    // design_edit 支持 batch 原子事务与隐式多光标活动落盘
    let edited = project.call(
        "design_edit",
        json!({
            "directory": "demo",
            "schema_version": 1,
            "revision": read["revision"],
            "fingerprint": read["fingerprint"],
            "actor": {"id": "agent-builder", "name": "构建师", "color": "#2F6BFF", "label": "构建首页与子页"},
            "change": {
                "action": "batch",
                "file": "index.html",
                "ops": [
                    {"action": "edit", "target": {"ref": "hero"}, "text": "重构后标题", "style": {"color": "#2f6bff"}},
                    {"action": "insert", "parent": "#app", "position": "append", "html": "<p id=\"sub\">说明文案</p>"},
                    {"action": "addBoard", "file": "detail.html", "title": "详情页", "width": 1440, "height": 900, "body_html": "<h2 id=\"d-title\">详情</h2>"}
                ]
            }
        }),
    );
    assert_eq!(edited["results"].as_array().unwrap().len(), 3);
    let html = fs::read_to_string(root.join("demo/index.html")).unwrap();
    assert!(html.contains("重构后标题") && html.contains("id=\"sub\""));
    assert!(root.join("demo/detail.html").is_file());

    let folder = root.join(format!(
        ".pm-studio/canvas/{}/generation",
        &pm_studio::contracts::digest(b"demo")[..20]
    ));
    let marker = folder.join(format!(
        "{}.json",
        pm_studio::contracts::digest(b"agent-builder")
    ));
    let marker_json: Value = serde_json::from_slice(&fs::read(&marker).unwrap()).unwrap();
    assert_eq!(marker_json["actor"]["name"], "构建师");
    assert_eq!(marker_json["actor"]["color"], "#2F6BFF");
    assert_eq!(marker_json["committed"], true);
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

#[test]
fn canvas_design_lock_reclaim_file_scope_and_addboard_merge_hold() {
    let project = Project::new();
    let root = project.root();
    fs::create_dir(root.join("demo")).unwrap();
    fs::write(
        root.join("demo/index.html"),
        "<!doctype html><html><body><div id=\"a\">A</div><div id=\"b\">B</div><div id=\"c\">C</div></body></html>",
    )
    .unwrap();
    let read = project.call(
        "design_read",
        json!({"directory":"demo","file":"index.html"}),
    );
    let hash = read["hash"].as_str().unwrap().to_owned();
    let revision = read["revision"].clone();
    let fingerprint = read["fingerprint"].clone();
    let canvas_dir = root.join(format!(
        ".pm-studio/canvas/{}",
        &pm_studio::contracts::digest(b"demo")[..20]
    ));
    fs::create_dir_all(&canvas_dir).unwrap();
    let lock = canvas_dir.join("writing.lock");
    fs::write(
        &lock,
        json!({"pid": 99999999u64, "started_at": 1, "token": "dead"}).to_string(),
    )
    .unwrap();
    let started = std::time::Instant::now();
    let edited = project.call(
        "design_edit",
        json!({"directory":"demo","schema_version":1,"revision":revision,"fingerprint":fingerprint,
            "change":{"action":"edit","file":"index.html","selector":"#a","text":"A2","hash":hash}}),
    );
    assert!(started.elapsed() < Duration::from_secs(1));
    assert!(
        fs::read_to_string(root.join("demo/index.html"))
            .unwrap()
            .contains("A2")
    );

    // 不同文件并发：scope=file 只校验目标文件摘要，即使全局 revision 已过期也能落盘。
    let next_hash = edited["hashes"]["index.html"].as_str().unwrap().to_owned();
    let scoped = project.call(
        "design_edit",
        json!({"directory":"demo","schema_version":1,"scope":"file",
            "file_hashes":{"index.html": next_hash},
            "change":{"action":"edit","file":"index.html","selector":"#b","text":"B2","hash":next_hash}}),
    );
    assert!(
        fs::read_to_string(root.join("demo/index.html"))
            .unwrap()
            .contains("B2")
    );
    let stale = api::execute(
        root,
        "design_edit",
        json!({"directory":"demo","schema_version":1,"scope":"file",
            "file_hashes":{"index.html": "0".repeat(64)},
            "change":{"action":"edit","file":"index.html","selector":"#c","text":"C2"}}),
    );
    assert!(stale.is_err());

    // 并发 addBoard：同一旧快照两次 scope=file 调用，board-N 在锁内分配且两个 canvas.json 条目都保留。
    let _ = scoped;
    for _ in 0..2 {
        project.call(
            "design_edit",
            json!({"directory":"demo","schema_version":1,"scope":"file","file_hashes":{},
                "change":{"action":"addBoard","title":"新板","width":800,"height":600}}),
        );
    }
    let config: Value =
        serde_json::from_str(&fs::read_to_string(root.join("demo/canvas.json")).unwrap()).unwrap();
    let files: Vec<_> = config["pages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|page| page["file"].as_str())
        .collect();
    assert!(files.contains(&"board-1.html") && files.contains(&"board-2.html"));
    assert!(root.join("demo/board-1.html").is_file() && root.join("demo/board-2.html").is_file());
}

#[test]
fn canvas_design_checkpoints_undo_isolation_and_lock_guards_hold() {
    let project = Project::new();
    let root = project.root();
    fs::create_dir(root.join("demo")).unwrap();
    fs::write(
        root.join("demo/index.html"),
        "<!doctype html><html><body><div id=\"a\" style=\"--pm-locked:1\"><span id=\"child\">x</span></div><div id=\"b\">B</div></body></html>",
    )
    .unwrap();
    let read = project.call(
        "design_read",
        json!({"directory":"demo","file":"index.html"}),
    );
    let locked = api::execute(
        root,
        "design_edit",
        json!({"directory":"demo","schema_version":1,"revision":read["revision"],"fingerprint":read["fingerprint"],
            "change":{"action":"edit","file":"index.html","selector":"#child","text":"不能改","hash":read["hash"]}}),
    );
    assert_eq!(locked.unwrap_err().code, "ELEMENT_LOCKED");

    let unlocked = project.call(
        "design_read",
        json!({"directory":"demo","file":"index.html","selector":"#b"}),
    );
    let batch = project.call(
        "design_edit",
        json!({"directory":"demo","schema_version":1,"revision":unlocked["revision"],"fingerprint":unlocked["fingerprint"],
            "change":{"action":"batch","ops":[
                {"action":"edit","file":"index.html","selector":"#b","text":"B2","hash":unlocked["hash"]},
                {"action":"addBoard","file":"new.html","title":"新板","width":800,"height":600,"body_html":"<main id=\"m\">新</main>"}
            ]}}),
    );
    let group = batch["group_id"].as_str().unwrap().to_owned();
    assert_eq!(batch["rollback_available"], true);
    assert!(root.join("demo/new.html").is_file());
    let undone = project.call(
        "design_edit",
        json!({"directory":"demo","schema_version":1,"revision":batch["revision"],"fingerprint":batch["fingerprint"],
            "change":{"action":"undoGroup","group_id":group}}),
    );
    assert!(undone["undone_group"].is_string());
    assert!(!root.join("demo/new.html").exists());
    assert!(
        !fs::read_to_string(root.join("demo/index.html"))
            .unwrap()
            .contains("B2")
    );
    assert!(
        !fs::read_to_string(root.join("demo/canvas.json"))
            .unwrap()
            .contains("new.html")
    );

    // 单步 AI 编辑不占 16 个检查点槽位。
    let slots_before = undone["checkpoints"].as_array().unwrap().len();
    let single = project.call(
        "design_edit",
        json!({"directory":"demo","schema_version":1,"revision":undone["revision"],"fingerprint":undone["fingerprint"],
            "change":{"action":"edit","file":"index.html","selector":"#b","text":"B3","hash":undone["hashes"]["index.html"]}}),
    );
    assert!(single.get("group_id").is_none());
    assert_eq!(
        single["checkpoints"].as_array().unwrap().len(),
        slots_before
    );

    // group_id 所有权：不同 actor 不能复用同一检查点。
    let g = project.call(
        "design_edit",
        json!({"directory":"demo","schema_version":1,"revision":single["revision"],"fingerprint":single["fingerprint"],
            "actor":{"id":"agent-a","name":"甲"},"group_id":"grp-owner-x",
            "change":{"action":"edit","file":"index.html","selector":"#b","text":"B4","hash":single["hashes"]["index.html"]}}),
    );
    let mismatch = api::execute(
        root,
        "design_edit",
        json!({"directory":"demo","schema_version":1,"revision":g["revision"],"fingerprint":g["fingerprint"],
            "actor":{"id":"agent-b","name":"乙"},"group_id":"grp-owner-x",
            "change":{"action":"edit","file":"index.html","selector":"#b","text":"B5","hash":g["hashes"]["index.html"]}}),
    );
    assert_eq!(mismatch.unwrap_err().code, "GROUP_OWNERSHIP_MISMATCH");
}

#[test]
fn design_measure_validates_paths_and_reports_real_browser_geometry_when_available() {
    let project = Project::new();
    let root = project.root();
    fs::create_dir(root.join("demo")).unwrap();
    fs::write(
        root.join("demo/index.html"),
        "<!doctype html><html><body style=\"margin:0\"><div id=\"wide\" style=\"width:2400px;height:40px\">很宽</div><p id=\"tiny\" style=\"font-size:8px;margin:0\">小字</p><button id=\"bare\"></button></body></html>",
    )
    .unwrap();
    let rejected = api::execute(
        root,
        "design_measure",
        json!({"directory":"demo","file":"index.html","screenshot_path":"demo/shot.png"}),
    )
    .unwrap_err();
    assert_eq!(rejected.code, "PATH_REJECTED");
    let escaped = api::execute(
        root,
        "design_measure",
        json!({"directory":"demo","file":"index.html","screenshot_path":"../shot.png"}),
    )
    .unwrap_err();
    assert_eq!(escaped.code, "PATH_REJECTED");
    assert_eq!(
        api::execute(
            root,
            "design_measure",
            json!({"directory":"demo","file":"index.html","selectors":[""]})
        )
        .unwrap_err()
        .code,
        "INVALID_INPUT"
    );

    let result = pm_studio::observability::execute(
        root,
        "design_measure",
        json!({"directory":"demo","file":"index.html","run_id":"measure-run-1","selectors":["#wide","#tiny","#bare"],"viewport":[1280,800]}),
        pm_studio::observability::Invocation {
            transport: "cli",
            client: None,
            request_id: None,
        },
    );
    match result {
        Ok(value) => {
            assert_eq!(value["viewport"]["width"], 1280);
            assert_eq!(value["horizontal_overflow"], true);
            let codes: Vec<&str> = value["issues"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|issue| issue["code"].as_str())
                .collect();
            assert!(codes.contains(&"HORIZONTAL_OVERFLOW"));
            assert!(codes.contains(&"SMALL_FONT"));
            assert!(codes.contains(&"UNNAMED_CONTROL"));
            let log =
                fs::read_to_string(root.join(".pm-studio/runtime/observability/events.jsonl"))
                    .unwrap();
            assert!(log.contains("design_measure") && log.contains("measure-run-1"));
        }
        Err(error) => assert_eq!(error.code, "MEASURE_UNAVAILABLE"),
    }
}

#[test]
fn design_requests_claim_lease_cancel_and_observability_hold() {
    let project = Project::new();
    let root = project.root();
    fs::create_dir(root.join("demo")).unwrap();
    fs::write(
        root.join("demo/index.html"),
        "<!doctype html><html><body><h1 id=\"t\">标题</h1></body></html>",
    )
    .unwrap();
    let file_hash =
        digest("<!doctype html><html><body><h1 id=\"t\">标题</h1></body></html>".as_bytes());
    let canvas = root.join(format!(".pm-studio/canvas/{}", &digest(b"demo")[..20]));
    fs::create_dir_all(&canvas).unwrap();
    let request = |id: &str| {
        json!({"id":id,"status":"pending","file":"index.html","board_id":"index.html",
            "file_hash":file_hash.clone(),"targets":[{"selector":"#t"}],"prompt":"请改标题","snippet":"",
            "created_at":1,"actor":"human","run_id":null,"lease_expires_at":null,
            "group_id":null,"resolution_note":null})
    };
    fs::write(
        canvas.join("requests.json"),
        json!({"version":1,"requests":[request("req-one"),request("req-two"),request("req-three")]}).to_string(),
    )
    .unwrap();
    let listed = project.call(
        "design_requests",
        json!({"directory":"demo","action":"list","status":"pending"}),
    );
    assert_eq!(listed["requests"].as_array().unwrap().len(), 3);

    let claimed = project.call(
        "design_requests",
        json!({"directory":"demo","action":"claim","id":"req-one","actor":"agent-a","run_id":"run-one"}),
    );
    assert_eq!(claimed["request"]["status"], "claimed");
    assert_eq!(claimed["stale"], false);
    assert_eq!(claimed["resolved_targets"][0]["ok"], true);
    assert!(!claimed["subtree"].as_array().unwrap().is_empty());
    assert_eq!(claimed["file_hash"], file_hash);
    let again = api::execute(
        root,
        "design_requests",
        json!({"directory":"demo","action":"claim","id":"req-one","actor":"agent-b","run_id":"run-two"}),
    )
    .unwrap_err();
    assert_eq!(again.code, "REQUEST_ALREADY_CLAIMED");

    let wrong = api::execute(
        root,
        "design_requests",
        json!({"directory":"demo","action":"complete","id":"req-one","run_id":"run-other","group_id":"grp-1"}),
    )
    .unwrap_err();
    assert_eq!(wrong.code, "REQUEST_NOT_OWNED");
    let done = project.call(
        "design_requests",
        json!({"directory":"demo","action":"complete","id":"req-one","run_id":"run-one","group_id":"grp-1","note":"改好了"}),
    );
    assert_eq!(done["request"]["status"], "done");

    // 租约超时后可被另一个 run 重领，原认领者迟到 complete 返回 REQUEST_NOT_OWNED。
    let claimed_two = project.call(
        "design_requests",
        json!({"directory":"demo","action":"claim","id":"req-two","actor":"agent-a","run_id":"run-a"}),
    );
    assert_eq!(claimed_two["request"]["status"], "claimed");
    let mut state: Value =
        serde_json::from_str(&fs::read_to_string(canvas.join("requests.json")).unwrap()).unwrap();
    for row in state["requests"].as_array_mut().unwrap() {
        if row["id"] == "req-two" {
            row["lease_expires_at"] = json!(1);
        }
    }
    fs::write(canvas.join("requests.json"), state.to_string()).unwrap();
    let reclaimed = project.call(
        "design_requests",
        json!({"directory":"demo","action":"claim","id":"req-two","actor":"agent-b","run_id":"run-b"}),
    );
    assert_eq!(reclaimed["request"]["run_id"], "run-b");
    let late = api::execute(
        root,
        "design_requests",
        json!({"directory":"demo","action":"complete","id":"req-two","run_id":"run-a","group_id":"grp-2"}),
    )
    .unwrap_err();
    assert_eq!(late.code, "REQUEST_NOT_OWNED");

    // 取消后 complete 返回 REQUEST_CANCELLED。
    let claimed_three = project.call(
        "design_requests",
        json!({"directory":"demo","action":"claim","id":"req-three","actor":"agent-c","run_id":"run-c"}),
    );
    assert_eq!(claimed_three["request"]["status"], "claimed");
    let cancelled = project.call(
        "design_requests",
        json!({"directory":"demo","action":"cancel","id":"req-three"}),
    );
    assert_eq!(cancelled["request"]["status"], "cancelled");
    let after_cancel = api::execute(
        root,
        "design_requests",
        json!({"directory":"demo","action":"complete","id":"req-three","run_id":"run-c","group_id":"grp-3"}),
    )
    .unwrap_err();
    assert_eq!(after_cancel.code, "REQUEST_CANCELLED");

    // observability 记录显式 run_id
    let _ = pm_studio::observability::execute(
        root,
        "design_requests",
        json!({"directory":"demo","action":"list","run_id":"run-observable-1"}),
        pm_studio::observability::Invocation {
            transport: "cli",
            client: None,
            request_id: None,
        },
    )
    .unwrap();
    let log =
        fs::read_to_string(root.join(".pm-studio/runtime/observability/events.jsonl")).unwrap();
    assert!(log.contains("design_requests") && log.contains("run-observable-1"));
}

#[test]
fn design_generation_without_requests_file_skips_lease_renewal_quickly() {
    let project = Project::new();
    let root = project.root();
    fs::create_dir(root.join("demo")).unwrap();
    fs::write(root.join("demo/index.html"), "<h1>画板</h1>").unwrap();
    let requests = root.join(format!(
        ".pm-studio/canvas/{}/requests.json",
        &pm_studio::contracts::digest(b"demo")[..20]
    ));
    assert!(!requests.exists());
    let started = std::time::Instant::now();
    for index in 0..7 {
        project.call(
            "design_generation",
            json!({
                "directory": "demo",
                "run_id": format!("renew-{index}"),
                "phase": "begin",
                "files": ["index.html"]
            }),
        );
    }
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(5),
        "无 requests.json 时 design_generation 应走早退快路径，实际耗时 {elapsed:?}"
    );
    assert!(!requests.exists(), "早退路径不得创建空 requests.json");
}
