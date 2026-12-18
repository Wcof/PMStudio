//! WP4 单源双读 PRD 引擎回归：投影与 M4 rule_contract、锁护栏、rebase、隔离撤销与 interrupted。
use pm_studio::{api, doc::DocEditInput, workspace::Workspace};
use serde_json::{Value, json};
use std::fs;
use tempfile::TempDir;

struct DocProject {
    directory: TempDir,
}

impl DocProject {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        api::execute(
            directory.path(),
            "project_open",
            json!({"initialize":{"schema_version":1,"id":"doc-project","name":"文档项目","mode":"project","data_root":"pm","personal_roots":[]}}),
        )
        .unwrap();
        Self { directory }
    }
    fn root(&self) -> &std::path::Path {
        self.directory.path()
    }
    fn write(&self, relative: &str, text: &str) {
        let path = self.root().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fn call(&self, name: &str, input: Value) -> Value {
        api::execute(self.root(), name, input).unwrap()
    }
    fn error(&self, name: &str, input: Value) -> Value {
        serde_json::to_value(api::execute(self.root(), name, input).unwrap_err()).unwrap()
    }
}

fn edit(value: Value) -> DocEditInput {
    serde_json::from_value(value).unwrap()
}

const PRD: &str = r#"---
doc_type: prd
doc_id: prd-auth-v1
version: "1.0"
rule_contract_path: pm/artifacts/prd-auth.rules.json
---

# 认证需求

## 背景

用户登录需要可预期、可恢复的错误提示。

### [R01] 连续登录失败锁定账号 <!-- pm:locked -->
- **status**: decided
- **source_refs**: src-user-01, dec-auth-02
- **actor**: 未登录用户
- **precondition**: 账号处于正常状态且 15 分钟内密码连续错误 5 次
- **decision**: 锁定账号 30 分钟并拒绝后续密码校验
- **effect**: 返回 ACCOUNT_LOCKED 与剩余锁定秒数，写入安全审计日志
- **failure**: 未满 5 次错误或时间窗过期时不锁定，仅累计失败次数

### [R02] 登录成功回跳原页面
- **status**: assumed
- **source_refs**: src-user-02
- **actor**: 已登录用户
- **precondition**: 用户在登录前被重定向到登录页
- **decision**: 登录成功后回到原页面
- **effect**: 进入原目标页
- **failure**: 原页面不可用时回到首页
"#;

#[test]
fn doc_projection_read_outline_section_contract_and_m4_verify_hold() {
    let project = DocProject::new();
    project.write("pm/artifacts/prd-auth.md", PRD);

    let outline = project.call("doc_read", json!({"path":"pm/artifacts/prd-auth.md"}));
    assert_eq!(outline["file_digest"].as_str().unwrap().len(), 64);
    assert_eq!(outline["doc_id"], "prd-auth-v1");
    let sections = outline["sections"].as_array().unwrap();
    assert!(
        sections
            .iter()
            .any(|item| item["anchor"] == "R01" && item["is_rule"] == true)
    );
    let r01 = sections
        .iter()
        .find(|item| item["anchor"] == "R01")
        .unwrap();
    assert_eq!(r01["locked"], true);
    assert_eq!(r01["effective_locked"], true);
    assert_eq!(r01["rule_status"], "decided");
    assert!(r01["line_start"].as_u64().unwrap() > 0);
    assert!(
        sections
            .iter()
            .all(|item| item["anchor"].as_str().unwrap().len() >= 3)
    );

    let section = project.call(
        "doc_read",
        json!({"path":"pm/artifacts/prd-auth.md","mode":"section","anchors":["R01"]}),
    );
    assert!(
        section["sections"][0]["content"]
            .as_str()
            .unwrap()
            .contains("锁定账号 30 分钟")
    );
    assert_eq!(section["sections"][0]["locked"], true);

    let contract = project.call(
        "doc_read",
        json!({"path":"pm/artifacts/prd-auth.md","mode":"contract"}),
    );
    assert_eq!(contract["rules"].as_array().unwrap().len(), 2);
    assert_eq!(contract["rules"][0]["id"], "R01");
    assert_eq!(
        contract["rules"][0]["source_refs"],
        json!(["src-user-01", "dec-auth-02"])
    );
    assert_eq!(contract["diagnostics"].as_array().unwrap().len(), 0);

    let dry_run = project.call(
        "doc_compile_contract",
        json!({"path":"pm/artifacts/prd-auth.md","write":false}),
    );
    let compile = project.call(
        "doc_compile_contract",
        json!({"path":"pm/artifacts/prd-auth.md","write":true}),
    );
    assert_eq!(dry_run["written"], false);
    assert_eq!(dry_run["digest"], compile["digest"]);
    assert_eq!(compile["written"], true);
    assert_eq!(compile["rule_count"], 2);
    assert_eq!(compile["path"], "pm/artifacts/prd-auth.rules.json");
    let rules: Value = serde_json::from_slice(
        &fs::read(project.root().join("pm/artifacts/prd-auth.rules.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(rules.as_array().unwrap().len(), 2);
    assert_eq!(rules[0].as_object().unwrap().len(), 8);

    // 用投影出的规则构造 ArtifactManifest，直接跑 M4 的 verify_rule_contract。
    let business_rules: Vec<Value> = rules
        .as_array()
        .unwrap()
        .iter()
        .cloned()
        .map(|mut business_rule| {
            business_rule["success_case"] = json!("case-success");
            business_rule["failure_case"] = Value::Null;
            business_rule["no_failure_reason"] = json!("仅用于投影一致性校验");
            business_rule
        })
        .collect();
    let manifest: pm_studio::delivery::ArtifactManifest = serde_json::from_value(json!({
        "schema_version": 3, "id": "doc-auth", "kind": "document",
        "path": "pm/artifacts/prd-auth.md",
        "input_digests": {}, "artifact_digest": "x", "verification_digest": "",
        "file_digests": {"pm/artifacts/prd-auth.rules.json": compile["digest"]},
        "prototype_pages": {}, "required_checks": [], "reports": [],
        "prototype_plan": null, "verification_cases": [],
        "business_rules": business_rules, "rule_contract": "pm/artifacts/prd-auth.rules.json"
    }))
    .unwrap();
    let workspace = Workspace::open(project.root()).unwrap();
    pm_studio::delivery::verification::verify_rule_contract(&workspace, &manifest).unwrap();

    // 改一条规则字段但不重新投影：契约文件仍是旧值，M4 的核对会失败。
    let mut stale_rules: Value = rules.clone();
    stale_rules[0]["decision"] = json!("未经重新投影的新决定");
    fs::write(
        project.root().join("pm/artifacts/prd-auth.rules.json"),
        serde_json::to_vec(&stale_rules).unwrap(),
    )
    .unwrap();
    assert!(
        pm_studio::delivery::verification::verify_rule_contract(&workspace, &manifest).is_err()
    );
}

#[test]
fn doc_lock_matrix_includes_ancestors_subtrees_and_human_only_set_lock() {
    let project = DocProject::new();
    let text = "# 文\n\n## [P] 父章节\n\n导语\n\n### [C] 子章节 <!-- pm:locked -->\n内容\n\n### [C2] 兄弟子章节\n兄弟内容\n\n## [X] 其他\n内容\n";
    project.write("pm/artifacts/lock.md", text);
    // 1) 锁子章节 C：C 和其祖先 P 均为 CLAUSE_LOCKED，但同级兄弟 C2 和 X 仍可编辑。
    for anchor in ["C", "P"] {
        let error = project.error("doc_edit", json!({"path":"pm/artifacts/lock.md","action":"replace_section","anchor":anchor,"content":"改写"}));
        assert_eq!(error["code"], "CLAUSE_LOCKED", "{anchor}: {error}");
        let error = project.error(
            "doc_edit",
            json!({"path":"pm/artifacts/lock.md","action":"delete_section","anchor":anchor}),
        );
        assert_eq!(error["code"], "CLAUSE_LOCKED");
    }
    let sibling_ok = project.call("doc_edit", json!({"path":"pm/artifacts/lock.md","action":"replace_section","anchor":"C2","content":"兄弟已更新"}));
    assert_eq!(sibling_ok["changed"], true);

    let lock_error = project.error(
        "doc_edit",
        json!({"path":"pm/artifacts/lock.md","action":"set_lock","anchor":"X","locked":true}),
    );
    assert_eq!(lock_error["code"], "LOCK_HUMAN_ONLY");

    // 2) 解锁 C 后，锁父章节 P：子章节 C 与 C2 必须继承锁定（向下传播），但兄弟 X 不受影响。
    let unlocked = pm_studio::doc::doc_edit_ui(
        project.root(),
        &edit(
            json!({"path":"pm/artifacts/lock.md","action":"set_lock","anchor":"C","locked":false}),
        ),
    )
    .unwrap();
    assert_eq!(unlocked["changed"], true);
    pm_studio::doc::doc_edit_ui(
        project.root(),
        &edit(
            json!({"path":"pm/artifacts/lock.md","action":"set_lock","anchor":"P","locked":true}),
        ),
    )
    .unwrap();
    for anchor in ["P", "C", "C2"] {
        let error = project.error("doc_edit", json!({"path":"pm/artifacts/lock.md","action":"replace_section","anchor":anchor,"content":"改写"}));
        assert_eq!(
            error["code"], "CLAUSE_LOCKED",
            "父锁应向下保护 {anchor}: {error}"
        );
        let error = project.error(
            "doc_edit",
            json!({"path":"pm/artifacts/lock.md","action":"delete_section","anchor":anchor}),
        );
        assert_eq!(error["code"], "CLAUSE_LOCKED");
    }
    let x_ok = project.call("doc_edit", json!({"path":"pm/artifacts/lock.md","action":"replace_section","anchor":"X","content":"其他可改"}));
    assert_eq!(x_ok["changed"], true);

    // 3) 人工 UI 用 own_only 编辑父章节导语时，绝不能删除任何子章节。
    pm_studio::doc::doc_edit_ui(
        project.root(),
        &edit(json!({
            "path":"pm/artifacts/lock.md","action":"replace_section","anchor":"P",
            "content":"更新后的父导语","own_only":true
        })),
    )
    .unwrap();
    let after_parent_edit =
        fs::read_to_string(project.root().join("pm/artifacts/lock.md")).unwrap();
    assert!(after_parent_edit.contains("更新后的父导语"));
    assert!(
        after_parent_edit.contains("### [C] 子章节")
            && after_parent_edit.contains("### [C2] 兄弟子章节"),
        "own_only 编辑父章节必须保留所有子章节：{after_parent_edit}"
    );

    // 解锁 P 后 AI 可以编辑 C。
    pm_studio::doc::doc_edit_ui(
        project.root(),
        &edit(
            json!({"path":"pm/artifacts/lock.md","action":"set_lock","anchor":"P","locked":false}),
        ),
    )
    .unwrap();
    let replaced = project.call("doc_edit", json!({"path":"pm/artifacts/lock.md","action":"replace_section","anchor":"C","content":"已解锁内容"}));
    assert_eq!(replaced["changed"], true);
    assert!(
        fs::read_to_string(project.root().join("pm/artifacts/lock.md"))
            .unwrap()
            .contains("已解锁内容")
    );
    assert_eq!(pm_studio::doc::doc_edit_ui(project.root(), &edit(json!({"path":"pm/artifacts/lock.md","action":"set_lock","anchor":"X","locked":true}))).unwrap()["changed"], true);
    let locked = fs::read_to_string(project.root().join("pm/artifacts/lock.md")).unwrap();
    assert!(locked.contains("## [X] 其他 <!-- pm:locked -->"));
}

const REBASE_DOC: &str = "# 文档\n\n## [R01] 规则一\n- **status**: decided\n- **source_refs**: user\n- **actor**: 用户\n- **precondition**: 前置一\n- **decision**: 决定一\n- **effect**: 效果一\n- **failure**: 失败一\n\n## [R02] 规则二\n- **status**: decided\n- **source_refs**: user\n- **actor**: 用户\n- **precondition**: 前置二\n- **decision**: 决定二\n- **effect**: 效果二\n- **failure**: 失败二\n";

#[test]
fn doc_rebase_conflict_undo_isolation_and_interrupted_checkpoint_hold() {
    let project = DocProject::new();
    project.write("pm/artifacts/rebase.md", REBASE_DOC);
    let original_digest =
        project.call("doc_read", json!({"path":"pm/artifacts/rebase.md"}))["file_digest"]
            .as_str()
            .unwrap()
            .to_owned();

    // AI 改 R02。
    let ai = project.call("doc_edit", json!({
        "path":"pm/artifacts/rebase.md","action":"replace_section","anchor":"R02",
        "content":"- **status**: decided\n- **source_refs**: user\n- **actor**: 用户\n- **precondition**: 前置二\n- **decision**: AI 修改的决定二\n- **effect**: 效果二\n- **failure**: 失败二",
        "owner":"ai","actor_id":"agent-a","group_id":"g-1","summary":"AI 改 R02"
    }));
    assert_eq!(ai["changed"], true);
    // AI 通道严禁伪造 owner=human。
    let spoof = project.error(
        "doc_edit",
        json!({
            "path":"pm/artifacts/rebase.md","action":"replace_section","anchor":"R01",
            "content":"伪造人类","owner":"human"
        }),
    );
    assert_eq!(spoof["code"], "INVALID_INPUT");

    // 人类（通过人工 UI 通道）持有旧 expected_digest 改另一个章节 R01 → 自动 rebase 成功，双方修改保留。
    let human = pm_studio::doc::doc_edit_ui(
        project.root(),
        &edit(json!({
            "path":"pm/artifacts/rebase.md","action":"replace_section","anchor":"R01","expected_digest":original_digest,
            "content":"- **status**: decided\n- **source_refs**: user\n- **actor**: 用户\n- **precondition**: 前置一\n- **decision**: 人类修改的决定一\n- **effect**: 效果一\n- **failure**: 失败一",
            "owner":"human","actor_id":"human-1","summary":"人类改 R01"
        })),
    )
    .unwrap();
    assert_eq!(human["rebased"], true);
    let text = fs::read_to_string(project.root().join("pm/artifacts/rebase.md")).unwrap();
    assert!(text.contains("人类修改的决定一") && text.contains("AI 修改的决定二"));

    // AI 调用 undo 不能伪造 owner=human，且默认 undo 只能针对 AI 自身（不碰人类）。
    let spoof_undo = project.error(
        "doc_edit",
        json!({"path":"pm/artifacts/rebase.md","action":"undo","owner":"human"}),
    );
    assert_eq!(spoof_undo["code"], "INVALID_INPUT");

    // 人类 undo（通过人工 UI 通道）只撤最新 human 条目，不碰 AI：回到「AI 改 R02、R01 原文」的状态。
    let undone = pm_studio::doc::doc_edit_ui(
        project.root(),
        &edit(json!({"path":"pm/artifacts/rebase.md","action":"undo","owner":"human"})),
    )
    .unwrap();
    assert_eq!(undone["undone"], true);
    let text = fs::read_to_string(project.root().join("pm/artifacts/rebase.md")).unwrap();
    assert!(!text.contains("人类修改的决定一"));
    assert!(
        text.contains("AI 修改的决定二"),
        "human undo 不应撤 AI 的改动"
    );
    let after_undo = project.call(
        "doc_read",
        json!({"path":"pm/artifacts/rebase.md","mode":"history"}),
    );
    assert!(
        after_undo["history"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["owner"] == "human" && e["undone"] == true)
    );

    // 同一章节被并发修改：旧的 expected_digest 必须 REVISION_CONFLICT。
    let before = project.call("doc_read", json!({"path":"pm/artifacts/rebase.md"}))["file_digest"]
        .as_str()
        .unwrap()
        .to_owned();
    project.call("doc_edit", json!({"path":"pm/artifacts/rebase.md","action":"replace_section","anchor":"R01","content":"决定一 AI 再改","owner":"ai","actor_id":"agent-a"}));
    let conflict = pm_studio::doc::doc_edit_ui(
        project.root(),
        &edit(json!({"path":"pm/artifacts/rebase.md","action":"replace_section","anchor":"R01","content":"冲突内容","expected_digest":before,"owner":"human"})),
    )
    .unwrap_err();
    assert_eq!(conflict.code, "REVISION_CONFLICT");

    // interrupted：AI 同 group 第 1 步 → 人类插改 → 同 group 第 2 步，则 interrupted 且 undo_group 拒绝。
    let step1 = project.call("doc_edit", json!({"path":"pm/artifacts/rebase.md","action":"replace_section","anchor":"R01","content":"AI g2 第 1 步","owner":"ai","actor_id":"agent-b","group_id":"g-2"}));
    assert_eq!(step1["changed"], true);
    pm_studio::doc::doc_edit_ui(
        project.root(),
        &edit(json!({"path":"pm/artifacts/rebase.md","action":"replace_section","anchor":"R02","content":"人类中途改 R02","owner":"human","actor_id":"human-1"})),
    )
    .unwrap();
    project.call("doc_edit", json!({"path":"pm/artifacts/rebase.md","action":"replace_section","anchor":"R01","content":"AI g2 第 2 步","owner":"ai","actor_id":"agent-b","group_id":"g-2"}));
    let history = project.call(
        "doc_read",
        json!({"path":"pm/artifacts/rebase.md","mode":"history"}),
    );
    let cp = history["checkpoints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["group_id"] == "g-2")
        .unwrap();
    assert_eq!(cp["interrupted"], true, "{cp}");
    let blocked = project.error("doc_edit", json!({"path":"pm/artifacts/rebase.md","action":"undo_group","group_id":"g-2","actor_id":"agent-b"}));
    assert_eq!(blocked["code"], "UNDO_CONFLICT");
    let text_after = fs::read_to_string(project.root().join("pm/artifacts/rebase.md")).unwrap();
    assert!(
        text_after.contains("人类中途改 R02"),
        "undo_group 拒绝时保留人类修改"
    );
    let accepted = project.call(
        "doc_edit",
        json!({"path":"pm/artifacts/rebase.md","action":"accept_group","group_id":"g-2"}),
    );
    assert_eq!(accepted["accepted"], true);
    assert_eq!(
        fs::read_to_string(project.root().join("pm/artifacts/rebase.md")).unwrap(),
        text_after
    );
}

#[test]
fn doc_tables_comments_batch_and_upsert_rule_are_atomic() {
    let project = DocProject::new();
    let text = "# T\n\n## [TBL] 表格\n\n说明\n\n| 名称 | 值 |\n| --- | --- |\n| A | 1 |\n| B | 2 |\n\n## [R03] 现有\n正文\n";
    project.write("pm/artifacts/table.md", text);
    let digest_before =
        project.call("doc_read", json!({"path":"pm/artifacts/table.md"}))["file_digest"].clone();
    let table = project.call(
        "doc_read",
        json!({"path":"pm/artifacts/table.md","mode":"section","anchors":["TBL"]}),
    );
    assert_eq!(table["tables"][0]["headers"][0], "名称");
    assert_eq!(table["tables"][0]["rows"][0][1], "1");
    project.call("doc_edit", json!({"path":"pm/artifacts/table.md","action":"edit_table_cell","anchor":"TBL","table_index":0,"row":0,"column":1,"value":"99"}));
    assert!(
        fs::read_to_string(project.root().join("pm/artifacts/table.md"))
            .unwrap()
            .contains("99")
    );
    project.call("doc_edit", json!({"path":"pm/artifacts/table.md","action":"upsert_table_row","anchor":"TBL","table_index":0,"row":2,"values":["C","3"]}));
    let table2 = project.call(
        "doc_read",
        json!({"path":"pm/artifacts/table.md","mode":"section","anchors":["TBL"]}),
    );
    assert_eq!(table2["tables"][0]["rows"].as_array().unwrap().len(), 3);
    project.call("doc_edit", json!({"path":"pm/artifacts/table.md","action":"delete_table_row","anchor":"TBL","table_index":0,"row":1}));
    let table3 = project.call(
        "doc_read",
        json!({"path":"pm/artifacts/table.md","mode":"section","anchors":["TBL"]}),
    );
    assert_eq!(table3["tables"][0]["rows"].as_array().unwrap().len(), 2);

    // comment add 不改正文摘要。
    let before_comment =
        project.call("doc_read", json!({"path":"pm/artifacts/table.md"}))["file_digest"].clone();
    let comment = project.call("doc_edit", json!({"path":"pm/artifacts/table.md","action":"comment_add","anchor":"TBL","text":"这里需要确认"}));
    assert_eq!(comment["file_digest"], before_comment);
    let comments = project.call(
        "doc_read",
        json!({"path":"pm/artifacts/table.md","mode":"comments"}),
    );
    assert_eq!(comments["comments"].as_array().unwrap().len(), 1);
    let comment_id = comments["comments"][0]["id"].as_str().unwrap().to_owned();
    let resolved = project.call(
        "doc_edit",
        json!({"path":"pm/artifacts/table.md","action":"comment_resolve","comment_id":comment_id}),
    );
    assert_eq!(resolved["comment"]["resolved"], true);
    project.call(
        "doc_edit",
        json!({"path":"pm/artifacts/table.md","action":"comment_delete","comment_id":comment_id}),
    );
    assert_eq!(
        project.call(
            "doc_read",
            json!({"path":"pm/artifacts/table.md","mode":"comments"})
        )["comments"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    // batch 原子：第 2 步合法、第 3 步非法 -> 原稿完全不变。
    let snapshot = fs::read_to_string(project.root().join("pm/artifacts/table.md")).unwrap();
    let error = project.error(
        "doc_edit",
        json!({"path":"pm/artifacts/table.md","action":"batch","ops":[
            {"action":"replace_section","anchor":"R03","content":"第一条成功"},
            {"action":"replace_section","anchor":"NOPE","content":"不存在"}
        ]}),
    );
    assert_eq!(error["code"], "ANCHOR_NOT_FOUND");
    assert_eq!(
        fs::read_to_string(project.root().join("pm/artifacts/table.md")).unwrap(),
        snapshot
    );

    // upsert_rule 生成 8 字段规则块，可被投影，且标题行下不出现重复标题文本。
    let upsert = project.call(
        "doc_edit",
        json!({"path":"pm/artifacts/table.md","action":"upsert_rule","rule":{
            "id":"R09","title":"审批规则","status":"decided","source_refs":["user"],
            "actor":"用户","precondition":"前","decision":"新决定","effect":"效果","failure":"失败"
        }}),
    );
    assert_eq!(upsert["changed"], true);
    let raw_table = fs::read_to_string(project.root().join("pm/artifacts/table.md")).unwrap();
    assert!(raw_table.contains("### [R09] 审批规则\n- **status**: decided"));
    assert_eq!(
        raw_table.matches("审批规则").count(),
        1,
        "upsert_rule 不应重复写标题行：{raw_table}"
    );
    let contract = project.call(
        "doc_read",
        json!({"path":"pm/artifacts/table.md","mode":"contract"}),
    );
    assert!(
        contract["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == "R09")
    );
    assert_eq!(
        contract["rules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == "R09")
            .unwrap()["decision"],
        "新决定"
    );
    assert_ne!(
        digest_before,
        project.call("doc_read", json!({"path":"pm/artifacts/table.md"}))["file_digest"].clone()
    );
}

#[test]
fn doc_compile_contract_reports_duplicate_missing_and_unresolved_diagnostics() {
    let project = DocProject::new();
    let bad = "# 坏文档\n\n## [R01] 一\n- status: decided\n- source_refs: user\n- actor: u\n- precondition: p\n- decision: d\n- effect: e\n\n## [R01] 二\n- **status**: decided\n- **source_refs**: user\n- **actor**: u\n- **precondition**: p\n- **decision**: d\n- **effect**: e\n- **failure**: f\n\n## [R02] 待定\n- **status**: unresolved\n- **source_refs**: user\n- **actor**: u\n- **precondition**: p\n- **decision**: d\n- **effect**: e\n- **failure**: f\n";
    project.write("pm/artifacts/bad.md", bad);
    let result = project.call(
        "doc_compile_contract",
        json!({"path":"pm/artifacts/bad.md","write":true}),
    );
    let codes: Vec<&str> = result["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(codes.contains(&"DUPLICATE_RULE_ID"));
    assert!(codes.contains(&"MISSING_RULE_FIELD"));
    assert!(codes.contains(&"UNRESOLVED_RULE"));
    assert_eq!(result["fatal"], true);
    assert_eq!(result["written"], false);
    assert!(!project.root().join("pm/artifacts/bad.rules.json").exists());
}
