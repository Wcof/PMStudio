//! 3.0 工作台核心行为：人的待办、消息通知、Agent 任务分离、插件协议与声明式/进程插件。
use pm_studio::{api, contracts::digest, workspace::Workspace};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

struct Bench {
    home: tempfile::TempDir,
    project: tempfile::TempDir,
}

fn run_tool(home: &Path, args: &[&str], input: &Value) -> (bool, Value) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pm-studio"))
        .args(args)
        .env("PM_STUDIO_HOME", home)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("PM_STUDIO_HOST", "cli")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if output.status.success() {
        (true, serde_json::from_str(&stdout).unwrap())
    } else {
        (
            false,
            serde_json::from_str(&stderr).unwrap_or_else(|_| json!({"message": stderr})),
        )
    }
}

fn action(home: &Path, tool: &str, input: Value) -> Value {
    let (ok, value) = run_tool(home, &["workbench-action", tool, "--input", "-"], &input);
    assert!(ok, "{tool}: {value}");
    value
}

fn action_error(home: &Path, tool: &str, input: Value) -> Value {
    let (ok, value) = run_tool(home, &["workbench-action", tool, "--input", "-"], &input);
    assert!(!ok, "{tool} 应失败: {value}");
    value
}

fn home(bench: &Bench, projects: Vec<String>) -> Value {
    let (ok, value) = run_tool(
        bench.home.path(),
        &["workbench-data", "--input", "-"],
        &json!({"projects": projects}),
    );
    assert!(ok, "{value}");
    value
}

impl Bench {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        Self { home, project }
    }
    fn init_project(&self) -> String {
        let snapshot = api::execute(
            self.project.path(),
            "project_open",
            json!({"initialize":{"schema_version":1,"id":"shop","name":"商城","mode":"project","data_root":"pm","personal_roots":[]}}),
        )
        .unwrap();
        snapshot["revision"].as_str().unwrap().to_owned()
    }
    fn waiting_task(&self) -> String {
        let revision = self.init_project();
        let id = "task-wait";
        api::execute(
            self.project.path(),
            "task_start",
            json!({
                "operation_id":"start",
                "expected_revision":revision,
                "input":{
                    "id":id,
                    "contract":{
                        "goal":"商城退货规则需要确认",
                        "interaction":"discuss",
                        "scope":"project",
                        "strategy":"model_first",
                        "artifacts":[],
                        "acceptance":["确认退货期限"],
                        "parent_id":null,
                        "authorization_basis":"测试用户提出"
                    }
                }
            }),
        )
        .unwrap();
        let task = api::execute(self.project.path(), "task_resume", json!({"id": id})).unwrap();
        let task_revision = task["task"]["revision"].as_u64().unwrap();
        let workspace = Workspace::open(self.project.path()).unwrap();
        let project_revision = workspace.snapshot().unwrap().revision;
        drop(workspace);
        api::execute(
            self.project.path(),
            "task_status",
            json!({
                "operation_id":"wait",
                "expected_revision":project_revision,
                "input":{
                    "id":id,
                    "task_revision":task_revision,
                    "status":"waiting_input",
                    "reason":"等待用户确认退货期限"
                }
            }),
        )
        .unwrap();
        id.to_owned()
    }
}

#[test]
fn protocol_builtin_plugins_and_human_todo_separation() {
    let bench = Bench::new();
    let tools = api::tools().unwrap();
    for name in [
        "workbench_home",
        "workbench_plugins",
        "workbench_plugin_install",
        "workbench_todo_create",
        "workbench_todo_update",
        "workbench_protocol",
    ] {
        assert!(
            tools.iter().any(|tool| tool.name == name),
            "缺少工具 {name}"
        );
    }
    let protocol = action(bench.home.path(), "workbench_protocol", json!({}));
    assert_eq!(protocol["protocol"], 1);
    assert!(protocol["manifest"]["example"]["id"].is_string());
    let plugins = action(bench.home.path(), "workbench_plugins", json!({}));
    let ids = plugins["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|plugin| plugin["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(ids.contains(&"local-todos"));
    assert!(ids.contains(&"local-inbox"));
    assert!(ids.contains(&"pm-tasks"));
    assert!(ids.contains(&"pm-documents"));
    assert!(ids.contains(&"pm-prototypes"));

    let todo = action(
        bench.home.path(),
        "workbench_todo_create",
        json!({"title":"写周报","priority":"high"}),
    );
    assert_eq!(todo["plugin"], "local-todos");
    assert_eq!(todo["human"], true);
    assert_eq!(todo["status"], "open");
    let id = todo["id"].as_str().unwrap().to_owned();
    let done = action(
        bench.home.path(),
        "workbench_todo_update",
        json!({"id":id,"plugin":"local-todos","status":"done"}),
    );
    assert_eq!(done["status"], "done");
    assert!(done["completed_at"].as_u64().is_some());
    let reopened = action(
        bench.home.path(),
        "workbench_todo_update",
        json!({"id":id,"plugin":"local-todos","status":"open"}),
    );
    assert_eq!(reopened["status"], "open");
    assert!(reopened["completed_at"].is_null());

    let message = action(
        bench.home.path(),
        "workbench_message_add",
        json!({"title":"系统消息","summary":"欢迎使用工作台"}),
    );
    let key = message["key"].as_str().unwrap().to_owned();
    let page = home(&bench, vec![]);
    assert_eq!(page["todos"].as_array().unwrap().len(), 1);
    assert_eq!(page["notifications"].as_array().unwrap().len(), 1);
    assert_eq!(page["notifications"][0]["key"], key);
    action(
        bench.home.path(),
        "workbench_notification_action",
        json!({"id":key,"action":"read"}),
    );
    let page = home(&bench, vec![]);
    assert_eq!(page["notifications"][0]["read"], true);
    action(
        bench.home.path(),
        "workbench_notification_action",
        json!({"id":key,"action":"archive"}),
    );
    let page = home(&bench, vec![]);
    assert!(page["notifications"].as_array().unwrap().is_empty());

    let error = action_error(
        bench.home.path(),
        "workbench_todo_update",
        json!({"id":"missing","status":"done"}),
    );
    assert_eq!(error["code"], "TODO_NOT_FOUND");
}

#[test]
fn agent_tasks_stay_separate_from_human_todos() {
    let bench = Bench::new();
    let task_id = bench.waiting_task();
    let project = bench.project.path().canonicalize().unwrap();
    let page = home(&bench, vec![project.display().to_string()]);
    let projects = page["projects"].as_array().unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0]["name"], "商城");
    assert_eq!(
        projects[0]["key"],
        digest(project.to_string_lossy().as_bytes())[..24]
    );
    let tasks = page["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0]["id"], task_id);
    assert_eq!(tasks[0]["plugin"], "pm-tasks");
    assert_eq!(tasks[0]["needs_action"], true);
    assert_eq!(tasks[0]["agent"], true);
    assert_eq!(tasks[0]["route"]["page"], "task");
    assert!(page["todos"].as_array().unwrap().is_empty());
    let notifications = page["notifications"].as_array().unwrap();
    assert!(notifications.iter().any(|item| {
        item["plugin"] == "pm-tasks"
            && item["title"].as_str().unwrap().contains("任务等待输入")
            && item["route"]["id"] == task_id
    }));
    assert!(page["metrics"].as_array().unwrap().iter().any(|metric| {
        metric["key"] == "pm-tasks:agent_tasks_needs_action" && metric["value"] == 1
    }));
    let error = action_error(
        bench.home.path(),
        "workbench_todo_update",
        json!({"id":task_id,"status":"done"}),
    );
    assert_eq!(error["code"], "TODO_NOT_FOUND");
}

#[test]
fn declarative_plugin_installs_contributes_and_can_be_disabled() {
    let bench = Bench::new();
    let source = tempfile::tempdir().unwrap();
    let dir = source.path().join("acme-todos");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("plugin.json"),
        serde_json::to_vec(&json!({
            "protocol":1,
            "id":"acme-todos",
            "name":"Acme 待办",
            "version":"1.0.0",
            "description":"声明式测试插件",
            "scope":"personal",
            "runtime":{"kind":"declarative"},
            "capabilities":{
                "todos":true,
                "notifications":true,
                "metrics":true,
                "cards":true
            }
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("todos.json"),
        serde_json::to_vec(&json!({"items":[{"id":"a1","title":"外部待办","priority":"high"}]}))
            .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("messages.json"),
        serde_json::to_vec(&json!({"items":[{"id":"m1","title":"外部消息","summary":"来自插件","severity":"warning"}]})).unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("metrics.json"),
        serde_json::to_vec(
            &json!({"items":[{"key":"ext","label":"外部指标","value":7,"unit":"个"}]}),
        )
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("cards.json"),
        serde_json::to_vec(&json!({"items":[{"id":"reading","title":"阅读清单","items":[{"title":"条目","summary":"摘要"}]}]})).unwrap(),
    )
    .unwrap();
    let installed = action(
        bench.home.path(),
        "workbench_plugin_install",
        json!({"source": dir.display().to_string()}),
    );
    assert_eq!(installed["installed"], true);
    assert_eq!(installed["plugin"]["id"], "acme-todos");
    assert_eq!(installed["plugin"]["source"], "declarative");
    assert!(
        installed["plugin"]["path"]
            .as_str()
            .unwrap()
            .ends_with("acme-todos")
    );
    let page = home(&bench, vec![]);
    assert!(
        page["todos"]
            .as_array()
            .unwrap()
            .iter()
            .any(|todo| todo["key"] == "acme-todos:a1")
    );
    assert!(
        page["notifications"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["key"] == "acme-todos:m1")
    );
    assert!(
        page["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|metric| metric["key"] == "acme-todos:ext" && metric["value"] == 7)
    );
    assert!(
        page["custom_cards"]
            .as_array()
            .unwrap()
            .iter()
            .any(|card| card["title"] == "阅读清单")
    );

    let created = action(
        bench.home.path(),
        "workbench_todo_create",
        json!({"title":"插件新待办","plugin":"acme-todos"}),
    );
    assert_eq!(created["plugin"], "acme-todos");
    let updated = action(
        bench.home.path(),
        "workbench_todo_update",
        json!({"id":"a1","plugin":"acme-todos","title":"外部待办已改"}),
    );
    assert_eq!(updated["title"], "外部待办已改");
    let page = home(&bench, vec![]);
    assert!(
        page["todos"]
            .as_array()
            .unwrap()
            .iter()
            .any(|todo| todo["title"] == "插件新待办")
    );

    action(
        bench.home.path(),
        "workbench_plugin_set_enabled",
        json!({"id":"acme-todos","enabled":false}),
    );
    let page = home(&bench, vec![]);
    assert!(
        !page["todos"]
            .as_array()
            .unwrap()
            .iter()
            .any(|todo| todo["plugin"] == "acme-todos")
    );
    assert!(
        !page["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|metric| metric["plugin"] == "acme-todos")
    );
    action(
        bench.home.path(),
        "workbench_plugin_set_enabled",
        json!({"id":"acme-todos","enabled":true}),
    );
    action(
        bench.home.path(),
        "workbench_plugin_remove",
        json!({"id":"acme-todos"}),
    );
    let plugins = action(bench.home.path(), "workbench_plugins", json!({}));
    assert!(
        !plugins["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .any(|plugin| plugin["id"] == "acme-todos")
    );
    let duplicate_error = action_error(
        bench.home.path(),
        "workbench_plugin_remove",
        json!({"id":"acme-todos"}),
    );
    assert_eq!(duplicate_error["code"], "PLUGIN_NOT_FOUND");
}

#[test]
fn process_plugin_snapshot_actions_and_ai_tool_call() {
    let bench = Bench::new();
    let source = tempfile::tempdir().unwrap();
    let dir = source.path().join("proc-plugin");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("plugin.json"),
        serde_json::to_vec(&json!({
            "protocol":1,
            "id":"proc-plugin",
            "name":"进程插件",
            "version":"1.0.0",
            "description":"进程协议测试",
            "scope":"personal",
            "runtime":{"kind":"process","command":"node","args":["index.mjs"]},
            "capabilities":{"todos":true,"notifications":true,"metrics":true},
            "tools":[{"name":"echo","description":"回显输入","input_schema":{"type":"object"}}]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("index.mjs"),
        r#"import fs from 'node:fs';
const store = 'store.json';
const load = () => fs.existsSync(store) ? JSON.parse(fs.readFileSync(store, 'utf8')) : { items: [] };
const save = (value) => fs.writeFileSync(store, JSON.stringify(value));
let buffer = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', (chunk) => {
  buffer += chunk;
  if (!buffer.includes('\n')) return;
  const request = JSON.parse(buffer.split('\n')[0]);
  const reply = (result) => process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: request.id, result }) + '\n');
  if (request.method === 'snapshot') {
    const data = load();
    reply({
      todos: data.items,
      notifications: [{ id: 'proc-msg', title: '进程消息', summary: '来自进程插件' }],
      metrics: [{ key: 'proc', label: '进程指标', value: data.items.length }],
    });
  } else if (request.method === 'action' && request.params.capability === 'todo') {
    const data = load();
    const input = request.params.input;
    if (request.params.action === 'create') {
      const item = { ...input, id: 'proc-' + data.items.length, title: input.title };
      data.items.push(item);
      save(data);
      reply(item);
    } else {
      const item = data.items.find((entry) => entry.id === input.id);
      if (!item) return reply(null);
      Object.assign(item, Object.fromEntries(Object.entries(input).filter(([, value]) => value !== null && value !== undefined)));
      save(data);
      reply(item);
    }
  } else if (request.method === 'tool' && request.params.name === 'echo') {
    reply({ echo: request.params.input });
  } else {
    process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: request.id, error: { message: 'unsupported' } }) + '\n');
  }
});
"#,
    )
    .unwrap();
    let installed = action(
        bench.home.path(),
        "workbench_plugin_install",
        json!({"source": dir.display().to_string()}),
    );
    assert_eq!(installed["plugin"]["source"], "process");
    let created = action(
        bench.home.path(),
        "workbench_todo_create",
        json!({"title":"进程待办","plugin":"proc-plugin"}),
    );
    assert_eq!(created["plugin"], "proc-plugin");
    assert_eq!(created["title"], "进程待办");
    let page = home(&bench, vec![]);
    assert!(
        page["todos"]
            .as_array()
            .unwrap()
            .iter()
            .any(|todo| todo["plugin"] == "proc-plugin")
    );
    assert!(
        page["notifications"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["key"] == "proc-plugin:proc-msg")
    );
    assert!(
        page["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|metric| metric["key"] == "proc-plugin:proc" && metric["value"] == 1)
    );
    let called = action(
        bench.home.path(),
        "workbench_plugin_call",
        json!({"plugin":"proc-plugin","tool":"echo","input":{"message":"你好"}}),
    );
    assert_eq!(called["echo"]["message"], "你好");
    let unknown = action_error(
        bench.home.path(),
        "workbench_plugin_call",
        json!({"plugin":"proc-plugin","tool":"missing","input":{}}),
    );
    assert_eq!(unknown["code"], "PLUGIN_TOOL_NOT_FOUND");
}

#[test]
fn canvas_requests_contribute_as_agent_tasks_only_through_pm_tasks() {
    let bench = Bench::new();
    bench.init_project();
    let root = bench.project.path();
    let directory = "pm/artifacts/proto";
    fs::create_dir_all(root.join(directory)).unwrap();
    fs::write(
        root.join(directory).join("index.html"),
        "<h1 id=\"t\">标题</h1>",
    )
    .unwrap();
    let canvas = root.join(format!(
        ".pm-studio/canvas/{}",
        &digest(directory.as_bytes())[..20]
    ));
    fs::create_dir_all(&canvas).unwrap();
    fs::write(
        canvas.join("requests.json"),
        json!({"version":1,"requests":[{
            "id":"req-1","status":"pending","file":"index.html","board_id":"index.html",
            "file_hash":"a","targets":[{"selector":"#t"}],"prompt":"请把标题改短","snippet":"",
            "created_at":1,"actor":"human","run_id":null,"lease_expires_at":null,
            "group_id":null,"resolution_note":null
        },{
            "id":"req-2","status":"done","file":"index.html","board_id":"index.html",
            "file_hash":"a","targets":[],"prompt":"已完成的不显示","snippet":"",
            "created_at":2,"actor":"human","run_id":null,"lease_expires_at":null,
            "group_id":null,"resolution_note":null
        }]})
        .to_string(),
    )
    .unwrap();
    let page = home(&bench, vec![root.display().to_string()]);
    let tasks = page["tasks"].as_array().unwrap();
    let task = tasks
        .iter()
        .find(|t| t["key"].as_str().unwrap_or("").contains(":canvas:"))
        .expect("canvas request task contributed");
    assert_eq!(task["plugin"], "pm-tasks");
    assert!(
        task["key"]
            .as_str()
            .unwrap()
            .starts_with("pm-tasks:canvas:")
    );
    assert!(task["key"].as_str().unwrap().ends_with(":req-1"));
    assert!(task["title"].as_str().unwrap().contains("请把标题改短"));
    assert!(
        !tasks
            .iter()
            .any(|t| t["key"].as_str().unwrap_or("").ends_with(":req-2"))
    );

    action(
        bench.home.path(),
        "workbench_plugin_set_enabled",
        json!({"id":"pm-tasks","enabled":false}),
    );
    let hidden = home(&bench, vec![root.display().to_string()]);
    assert!(
        !hidden["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["key"].as_str().unwrap_or("").contains(":canvas:"))
    );
    action(
        bench.home.path(),
        "workbench_plugin_set_enabled",
        json!({"id":"pm-tasks","enabled":true}),
    );
}

#[test]
fn protocol_v2_slots_skills_manifest_validation_and_skill_read_hold() {
    let bench = Bench::new();
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/workbench-plugins/weekly-brief");
    let installed = action(
        bench.home.path(),
        "workbench_plugin_install",
        json!({"source": source.display().to_string()}),
    );
    assert_eq!(installed["plugin"]["protocol"], 2);
    assert_eq!(installed["plugin"]["permission_label"], "只读/沙箱视图");
    assert_eq!(installed["plugin"]["skill_count"], 1);
    assert!(installed["plugin"]["skills"][0]["title"].is_string());
    assert!(installed["plugin"]["skills"][0].get("content").is_none());
    let views = installed["plugin"]["contributes"]["views"]
        .as_array()
        .unwrap();
    assert_eq!(views[0]["slot"], "home-card");
    assert_eq!(views[0]["entry"], "ui/index.html");
    let commands = installed["plugin"]["contributes"]["commands"]
        .as_array()
        .unwrap();
    assert_eq!(commands[0]["dispatch_kind"], "workbench");

    let skill = action(
        bench.home.path(),
        "workbench_plugin_skill_read",
        json!({"plugin": "weekly-brief", "skill": "brief-style"}),
    );
    assert!(skill["content"].as_str().unwrap().contains("简报写作风格"));
    assert!(skill["bytes"].as_u64().unwrap() > 0);
    let reference = action(
        bench.home.path(),
        "workbench_plugin_skill_read",
        json!({"plugin": "weekly-brief", "skill": "brief-style", "reference": "persona.md"}),
    );
    assert!(reference["content"].as_str().unwrap().contains("读者画像"));
    let escaped = action_error(
        bench.home.path(),
        "workbench_plugin_skill_read",
        json!({"plugin": "weekly-brief", "skill": "brief-style", "reference": "../plugin.json"}),
    );
    assert_eq!(escaped["code"], "PATH_REJECTED");

    // 摘要 > 160 字符：拒绝安装。
    let bad = tempfile::tempdir().unwrap();
    let bad_dir = bad.path().join("long-skill");
    fs::create_dir_all(bad_dir.join("skills/a")).unwrap();
    fs::write(bad_dir.join("skills/a/SKILL.md"), "# skill").unwrap();
    fs::write(
        bad_dir.join("plugin.json"),
        serde_json::to_vec(&json!({
            "protocol":2,"id":"long-skill","name":"长摘要","version":"1.0.0","scope":"personal",
            "runtime":{"kind":"slot"},
            "skills":[{"id":"a","title":"a","summary":"字".repeat(161),"path":"skills/a/SKILL.md"}]
        }))
        .unwrap(),
    )
    .unwrap();
    let error = action_error(
        bench.home.path(),
        "workbench_plugin_install",
        json!({"source": bad_dir.display().to_string()}),
    );
    assert_eq!(error["code"], "INVALID_INPUT");

    // 第三方 builtin: 前缀、路径穿越、非法 http 与未知协议都要拒绝。
    for (id, manifest) in [
        (
            "builtin-view",
            json!({"protocol":2,"id":"builtin-view","name":"b","version":"1","scope":"personal","runtime":{"kind":"slot"},"contributes":{"views":[{"id":"x","title":"x","slot":"home-card","entry":"builtin:x"}]}}),
        ),
        (
            "traverse-view",
            json!({"protocol":2,"id":"traverse-view","name":"t","version":"1","scope":"personal","runtime":{"kind":"slot"},"contributes":{"views":[{"id":"x","title":"x","slot":"home-card","entry":"../x.html"}]}}),
        ),
        (
            "bad-url",
            json!({"protocol":2,"id":"bad-url","name":"u","version":"1","scope":"personal","runtime":{"kind":"mcp"},"mcp":{"transport":"http","url":"http://192.168.1.10:9000/mcp"}}),
        ),
        (
            "https-url",
            json!({"protocol":2,"id":"https-url","name":"u","version":"1","scope":"personal","runtime":{"kind":"mcp"},"mcp":{"transport":"http","url":"https://127.0.0.1:9000/mcp"}}),
        ),
        (
            "old-protocol",
            json!({"protocol":3,"id":"old-protocol","name":"p","version":"1","scope":"personal","runtime":{"kind":"declarative"}}),
        ),
    ] {
        let dir = bad.path().join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("plugin.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        let error = action_error(
            bench.home.path(),
            "workbench_plugin_install",
            json!({"source": dir.display().to_string()}),
        );
        let expected = match id {
            "old-protocol" => "PLUGIN_PROTOCOL_UNSUPPORTED",
            "traverse-view" => "PATH_REJECTED",
            _ => "INVALID_INPUT",
        };
        assert_eq!(error["code"], expected, "{id}: {error}");
    }

    #[cfg(unix)]
    {
        let sym = tempfile::tempdir().unwrap();
        let sym_dir = sym.path().join("sym-skill");
        fs::create_dir_all(sym_dir.join("skills")).unwrap();
        let outside = sym.path().join("outside.md");
        fs::write(&outside, "# outside").unwrap();
        std::os::unix::fs::symlink(&outside, sym_dir.join("skills/x.md")).unwrap();
        fs::write(
            sym_dir.join("plugin.json"),
            serde_json::to_vec(&json!({
                "protocol":2,"id":"sym-skill","name":"符号链接","version":"1.0.0","scope":"personal",
                "runtime":{"kind":"slot"},
                "skills":[{"id":"x","title":"x","summary":"x","path":"skills/x.md"}]
            }))
            .unwrap(),
        )
        .unwrap();
        let error = action_error(
            bench.home.path(),
            "workbench_plugin_install",
            json!({"source": sym_dir.display().to_string()}),
        );
        assert_eq!(error["code"], "PATH_REJECTED");
    }
}

fn process_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

#[test]
fn protocol_v2_mcp_stdio_pool_http_lazy_and_eviction_hold() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let bench = Bench::new();
    let old_home = std::env::var_os("PM_STUDIO_HOME");
    let old_host = std::env::var_os("PM_STUDIO_HOST");
    unsafe {
        std::env::set_var("PM_STUDIO_HOME", bench.home.path());
        std::env::set_var("PM_STUDIO_HOST", "cli");
    }
    let root = bench.project.path();
    let source = tempfile::tempdir().unwrap();

    // ── stdio mock MCP：探针文件只应在真正调用时出现，且同一进程复用连接 ──
    let dir = source.path().join("mock-mcp");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("server.mjs"),
        r#"import fs from 'node:fs';
fs.appendFileSync('probe.txt', 'start\n');
fs.writeFileSync('pid.txt', String(process.pid));
let buffer = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', (chunk) => {
  buffer += chunk;
  let index;
  while ((index = buffer.indexOf('\n')) >= 0) {
    const line = buffer.slice(0, index); buffer = buffer.slice(index + 1);
    if (!line.trim()) continue;
    const request = JSON.parse(line);
    if (request.method === 'initialize') {
      process.stdout.write(JSON.stringify({jsonrpc:'2.0',id:request.id,result:{protocolVersion:'2024-11-05',capabilities:{tools:{}},serverInfo:{name:'mock-mcp',version:'1.0.0'}}})+'\n');
    } else if (request.method === 'notifications/initialized') {
    } else if (request.method === 'tools/list') {
      process.stdout.write(JSON.stringify({jsonrpc:'2.0',id:request.id,result:{tools:[{name:'echo',description:'回显',inputSchema:{type:'object'}},{name:'add',description:'相加',inputSchema:{type:'object'}}]}})+'\n');
    } else if (request.method === 'tools/call') {
      const name = request.params.name;
      const args = request.params.arguments || {};
      const text = name === 'echo' ? JSON.stringify(args) : String((args.a||0) + (args.b||0));
      process.stdout.write(JSON.stringify({jsonrpc:'2.0',id:request.id,result:{content:[{type:'text',text}],isError:false}})+'\n');
    }
  }
});
"#,
    )
    .unwrap();
    fs::write(
        dir.join("plugin.json"),
        serde_json::to_vec(&json!({
            "protocol":2,"id":"mock-mcp","name":"Mock MCP","version":"1.0.0","scope":"personal","pack":"community",
            "runtime":{"kind":"mcp"},
            "mcp":{"transport":"stdio","command":"node","args":["server.mjs"],"timeout_ms":5000},
            "skills":[{"id":"guide","title":"指南","summary":"简短指南","path":"guide.md"}],
            "contributes":{"views":[{"id":"panel","title":"面板","slot":"home-card","entry":"panel.html"}]}
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(dir.join("guide.md"), "# guide").unwrap();
    fs::write(dir.join("panel.html"), "<p>mcp panel</p>").unwrap();

    let installed = api::execute(
        root,
        "workbench_plugin_install",
        json!({"source": dir.display().to_string()}),
    )
    .unwrap();
    assert_eq!(
        installed["plugin"]["permission_label"],
        "本地进程 · 宿主同权限"
    );
    assert_eq!(installed["plugin"]["mcp"]["status"], "lazy");
    let installed_dir = std::path::PathBuf::from(installed["plugin"]["path"].as_str().unwrap());
    let probe = installed_dir.join("probe.txt");
    assert!(!probe.exists());
    let _ = api::execute(root, "workbench_home", json!({"projects":[]})).unwrap();
    assert!(!probe.exists(), "workbench_home 绝不能启动 MCP 进程");
    let _ = api::execute(root, "workbench_plugins", json!({})).unwrap();
    assert!(!probe.exists(), "workbench_plugins 绝不能启动 MCP 进程");

    let tools = api::execute(root, "workbench_plugin_tools", json!({"plugin":"mock-mcp"})).unwrap();
    assert_eq!(tools["source"], "mcp");
    assert_eq!(tools["tools"].as_array().unwrap().len(), 2);
    assert!(probe.exists(), "workbench_plugin_tools 首次调用才懒启动");
    assert_eq!(fs::read_to_string(&probe).unwrap().lines().count(), 1);
    let tools_cached =
        api::execute(root, "workbench_plugin_tools", json!({"plugin":"mock-mcp"})).unwrap();
    assert_eq!(tools_cached["cached"], true);
    assert_eq!(
        fs::read_to_string(&probe).unwrap().lines().count(),
        1,
        "同进程 tools 缓存且连接复用"
    );
    let called = api::execute(
        root,
        "workbench_plugin_call",
        json!({"plugin":"mock-mcp","tool":"echo","input":{"message":"你好"}}),
    )
    .unwrap();
    assert!(
        called["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("你好")
    );
    assert_eq!(
        fs::read_to_string(&probe).unwrap().lines().count(),
        1,
        "首次 call 复用同一 MCP 子进程"
    );
    let added = api::execute(
        root,
        "workbench_plugin_call",
        json!({"plugin":"mock-mcp","tool":"add","input":{"a":2,"b":3}}),
    )
    .unwrap();
    assert_eq!(added["content"][0]["text"], "5");
    assert_eq!(fs::read_to_string(&probe).unwrap().lines().count(), 1);
    let missing = api::execute(
        root,
        "workbench_plugin_call",
        json!({"plugin":"mock-mcp","tool":"nope","input":{}}),
    )
    .unwrap_err();
    assert_eq!(missing.code, "PLUGIN_TOOL_NOT_FOUND");
    assert_eq!(pm_studio::workbench::mcp_client::pool_size(), 1);

    let pid: u32 = fs::read_to_string(installed_dir.join("pid.txt"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(process_alive(pid));
    api::execute(
        root,
        "workbench_plugin_set_enabled",
        json!({"id":"mock-mcp","enabled":false}),
    )
    .unwrap();
    assert_eq!(
        pm_studio::workbench::mcp_client::pool_size(),
        0,
        "disabled 立即销毁池中进程"
    );
    assert!(!process_alive(pid), "disabled 杀死了 MCP 子进程");
    api::execute(
        root,
        "workbench_plugin_set_enabled",
        json!({"id":"mock-mcp","enabled":true}),
    )
    .unwrap();
    let _ = api::execute(
        root,
        "workbench_plugin_tools",
        json!({"plugin":"mock-mcp","refresh":true}),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(&probe).unwrap().lines().count(),
        2,
        "重新启用后新建连接"
    );
    let pid2: u32 = fs::read_to_string(installed_dir.join("pid.txt"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    api::execute(root, "workbench_plugin_remove", json!({"id":"mock-mcp"})).unwrap();
    assert_eq!(pm_studio::workbench::mcp_client::pool_size(), 0);
    assert!(!process_alive(pid2), "移除插件会销毁池中进程");

    // ── loopback HTTP mock MCP：不预探测；支持 Content-Length 与 chunked 响应 ──
    {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let count = Arc::new(AtomicUsize::new(0));
        let counter = count.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut data = Vec::new();
                let mut buffer = [0u8; 4096];
                let mut header_end = None;
                let mut expected = None;
                loop {
                    let n = stream.read(&mut buffer).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    data.extend_from_slice(&buffer[..n]);
                    if header_end.is_none()
                        && let Some(index) = data.windows(4).position(|w| w == b"\r\n\r\n")
                    {
                        header_end = Some(index);
                        let headers = String::from_utf8_lossy(&data[..index]).to_lowercase();
                        expected = headers.lines().find_map(|line| {
                            line.strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        });
                    }
                    if let (Some(index), Some(length)) = (header_end, expected)
                        && data.len() >= index + 4 + length
                    {
                        break;
                    }
                }
                let Some(index) = header_end else { continue };
                let body = String::from_utf8_lossy(&data[index + 4..]).to_string();
                let request: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                counter.fetch_add(1, Ordering::SeqCst);
                let id = request.get("id").cloned().unwrap_or(Value::Null);
                let method = request["method"].as_str().unwrap_or("");
                let result = match method {
                    "initialize" => {
                        json!({"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"serverInfo":{"name":"http-mock","version":"1"}})
                    }
                    "tools/list" => {
                        json!({"tools":[{"name":"ping","description":"心跳","inputSchema":{"type":"object"}}]})
                    }
                    "tools/call" => {
                        json!({"content":[{"type":"text","text":"pong"}],"isError":false})
                    }
                    _ => json!({}),
                };
                let payload = if id.is_null() {
                    "{}".to_string()
                } else {
                    serde_json::to_string(&json!({"jsonrpc":"2.0","id":id,"result":result}))
                        .unwrap()
                };
                let response = if method == "tools/list" {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                        payload.len(),
                        payload
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        payload.len(),
                        payload
                    )
                };
                let _ = stream.write_all(response.as_bytes());
            }
        });
        let http_dir = source.path().join("http-mcp");
        fs::create_dir_all(&http_dir).unwrap();
        fs::write(http_dir.join("plugin.json"), serde_json::to_vec(&json!({
            "protocol":2,"id":"http-mcp","name":"HTTP MCP","version":"1.0.0","scope":"personal",
            "runtime":{"kind":"mcp"},
            "mcp":{"transport":"http","url":format!("http://127.0.0.1:{port}/mcp"),"timeout_ms":5000}
        })).unwrap()).unwrap();
        api::execute(
            root,
            "workbench_plugin_install",
            json!({"source": http_dir.display().to_string()}),
        )
        .unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 0);
        let _ = api::execute(root, "workbench_home", json!({"projects":[]})).unwrap();
        assert_eq!(
            count.load(Ordering::SeqCst),
            0,
            "workbench_home 不探测 HTTP MCP"
        );
        let list =
            api::execute(root, "workbench_plugin_tools", json!({"plugin":"http-mcp"})).unwrap();
        assert_eq!(list["tools"][0]["name"], "ping");
        let after = count.load(Ordering::SeqCst);
        assert!(after > 0, "首次 tools 才访问 loopback HTTP");
        let cached =
            api::execute(root, "workbench_plugin_tools", json!({"plugin":"http-mcp"})).unwrap();
        assert_eq!(cached["cached"], true);
        assert_eq!(count.load(Ordering::SeqCst), after, "缓存不重复请求");
        let called = api::execute(
            root,
            "workbench_plugin_call",
            json!({"plugin":"http-mcp","tool":"ping","input":{}}),
        )
        .unwrap();
        assert_eq!(called["content"][0]["text"], "pong");
        let refreshed = api::execute(
            root,
            "workbench_plugin_tools",
            json!({"plugin":"http-mcp","refresh":true}),
        )
        .unwrap();
        assert_eq!(refreshed["cached"], false);
        assert!(count.load(Ordering::SeqCst) > after);
    }

    match old_home {
        Some(value) => unsafe { std::env::set_var("PM_STUDIO_HOME", value) },
        None => unsafe { std::env::remove_var("PM_STUDIO_HOME") },
    }
    match old_host {
        Some(value) => unsafe { std::env::set_var("PM_STUDIO_HOST", value) },
        None => unsafe { std::env::remove_var("PM_STUDIO_HOST") },
    }
}

fn request_call(home: &Path, root: &Path, input: &Value) -> (bool, Value) {
    run_tool(
        home,
        &[
            "--root",
            root.to_str().unwrap(),
            "call",
            "workbench_requests",
            "--input",
            "-",
        ],
        input,
    )
}

#[test]
fn workbench_requests_state_machine_concurrency_lease_and_observability_hold() {
    let bench = Bench::new();
    bench.init_project();
    let root = bench.project.path().canonicalize().unwrap();
    let created = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"create","scope":"project","kind":"doc","prompt":"把登录锁定策略补充异常恢复说明",
            "target":{"file":"pm/artifacts/prd.md","anchor":"R01","digest":"abc","snippet":"### [R01] 锁定"}}),
    );
    assert!(created.0, "{:?}", created.1);
    let id = created.1["request"]["id"].as_str().unwrap().to_owned();
    assert_eq!(created.1["request"]["status"], "pending");
    assert_eq!(created.1["request"]["kind"], "doc");
    assert_eq!(created.1["request"]["claimed_by"], Value::Null);
    assert_eq!(created.1["request"]["lease_expires_at"], Value::Null);

    // 双线程并发 claim：仅一个成功，另一个 REQUEST_ALREADY_CLAIMED。
    let home = bench.home.path().to_path_buf();
    let root_clone = root.clone();
    let id_clone = id.clone();
    let left = std::thread::spawn(move || {
        request_call(
            &home,
            &root_clone,
            &json!({"action":"claim","scope":"project","id":id_clone,"actor":"agent-a","run_id":"run-a"}),
        )
    });
    let home = bench.home.path().to_path_buf();
    let root_clone = root.clone();
    let id_clone = id.clone();
    let right = std::thread::spawn(move || {
        request_call(
            &home,
            &root_clone,
            &json!({"action":"claim","scope":"project","id":id_clone,"actor":"agent-b","run_id":"run-b"}),
        )
    });
    let left = left.join().unwrap();
    let right = right.join().unwrap();
    assert_ne!(left.0, right.0, "双线程 claim 只能一个成功");
    let (winner, loser) = if left.0 {
        (left.1, right.1)
    } else {
        (right.1, left.1)
    };
    assert_eq!(winner["request"]["status"], "claimed");
    let winner_run = winner["request"]["run_id"].as_str().unwrap().to_owned();
    let other_run = if winner_run == "run-a" {
        "run-b"
    } else {
        "run-a"
    };
    assert_eq!(loser["code"], "REQUEST_ALREADY_CLAIMED");

    let wrong_renew = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"renew","scope":"project","id":id,"run_id":other_run}),
    );
    assert!(!wrong_renew.0);
    assert_eq!(wrong_renew.1["code"], "REQUEST_NOT_OWNED");
    let renewed = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"renew","scope":"project","id":id,"run_id":winner_run}),
    );
    assert!(renewed.0);
    assert!(renewed.1["request"]["lease_expires_at"].as_u64().unwrap() > 0);
    let wrong_complete = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"complete","scope":"project","id":id,"run_id":other_run}),
    );
    assert!(!wrong_complete.0);
    assert_eq!(wrong_complete.1["code"], "REQUEST_NOT_OWNED");
    let wrong_reject = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"reject","scope":"project","id":id,"run_id":other_run,"reason":"x"}),
    );
    assert_eq!(wrong_reject.1["code"], "REQUEST_NOT_OWNED");

    // 租约过期后新 Agent 可接管。
    let requests_path = root.join(".pm-studio/workbench/requests.json");
    let mut state: Value =
        serde_json::from_str(&fs::read_to_string(&requests_path).unwrap()).unwrap();
    state["requests"][0]["lease_expires_at"] = json!(1);
    fs::write(&requests_path, serde_json::to_vec(&state).unwrap()).unwrap();
    let takeover = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"claim","scope":"project","id":id,"actor":"agent-c","run_id":"run-c"}),
    );
    assert!(takeover.0, "{:?}", takeover.1);
    assert_eq!(takeover.1["request"]["run_id"], "run-c");
    let completed = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"complete","scope":"project","id":id,"run_id":"run-c","note":"完成"}),
    );
    assert!(completed.0, "{:?}", completed.1);
    assert_eq!(completed.1["request"]["status"], "done");
    let again = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"claim","scope":"project","id":id,"actor":"agent-d","run_id":"run-d"}),
    );
    assert!(!again.0);
    assert_eq!(again.1["code"], "REQUEST_ALREADY_CLAIMED");

    // cancel 与 force_release。
    let second = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"create","scope":"project","prompt":"第二个派单"}),
    )
    .1;
    let second_id = second["request"]["id"].as_str().unwrap().to_owned();
    let cancelled = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"cancel","scope":"project","id":second_id,"reason":"不需要了"}),
    );
    assert_eq!(cancelled.1["request"]["status"], "cancelled");
    let late = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"complete","scope":"project","id":second_id,"run_id":"run-x"}),
    );
    assert_eq!(late.1["code"], "REQUEST_CANCELLED");
    let third = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"create","scope":"project","prompt":"第三个派单"}),
    )
    .1;
    let third_id = third["request"]["id"].as_str().unwrap().to_owned();
    let claimed = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"claim","scope":"project","id":third_id,"actor":"x","run_id":"run-x"}),
    );
    assert!(claimed.0);
    let freed = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"force_release","scope":"project","id":third_id}),
    );
    assert_eq!(freed.1["request"]["status"], "pending");
    assert_eq!(freed.1["request"]["run_id"], Value::Null);

    // 死 PID 锁文件立即回收（不等待 2 秒超时）。
    let lock_path = root.join(".pm-studio/workbench/requests.lock");
    fs::write(
        &lock_path,
        json!({"pid": 999_999_999u32, "created_at": 0}).to_string(),
    )
    .unwrap();
    let started = std::time::Instant::now();
    let listed = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"list","scope":"project"}),
    );
    assert!(listed.0, "{:?}", listed.1);
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert!(!lock_path.exists());

    // observability：记录 run_id，但绝不写入 prompt 明文。
    let secret = "SUPER_SECRET_PROMPT_DO_NOT_LOG_7c1f";
    let observed = pm_studio::observability::execute(
        &root,
        "workbench_requests",
        json!({"action":"create","scope":"project","prompt":secret,"run_id":"run-observable-2"}),
        pm_studio::observability::Invocation {
            transport: "cli",
            client: None,
            request_id: None,
        },
    );
    assert!(observed.is_ok(), "{observed:?}");
    let log =
        fs::read_to_string(root.join(".pm-studio/runtime/observability/events.jsonl")).unwrap();
    assert!(log.contains("workbench_requests") && log.contains("run-observable-2"));
    assert!(
        !log.contains(secret),
        "observability 绝不能记录 prompt 明文"
    );
    assert!(
        !log.contains("登录锁定策略"),
        "observability 绝不能记录原始 prompt"
    );
}

#[test]
fn workbench_requests_canvas_bridge_and_doc_claim_scoped_content_hold() {
    let bench = Bench::new();
    bench.init_project();
    let root = bench.project.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("demo")).unwrap();
    fs::write(root.join("demo/index.html"), "<!doctype html><h1>标题</h1>").unwrap();

    let created = request_call(
        bench.home.path(),
        &root,
        &json!({
            "action":"create","scope":"project","kind":"canvas","prompt":"请把标题改短",
            "target":{"directory":"demo","file":"index.html","board_id":"index.html","selectors":["h1"]}
        }),
    );
    assert!(created.0, "{:?}", created.1);
    let id = created.1["id"].as_str().unwrap().to_owned();
    assert_eq!(created.1["status"], "pending");

    let list = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"list","scope":"project","kind":"canvas"}),
    );
    assert!(list.0, "{:?}", list.1);
    assert!(
        list.1["requests"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == id)
    );
    let claimed = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"claim","scope":"project","kind":"canvas","id":id,"actor":"agent-c","run_id":"run-c","target":{"directory":"demo"}}),
    );
    assert!(claimed.0, "{:?}", claimed.1);
    assert_eq!(claimed.1["request"]["status"], "claimed");
    let done = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"complete","scope":"project","kind":"canvas","id":id,"run_id":"run-c","group_id":"grp-c","target":{"directory":"demo"}}),
    );
    assert!(done.0, "{:?}", done.1);
    assert_eq!(done.1["request"]["status"], "done");

    // doc claim 会重定位章节并返回 current_digest / stale / scoped_content。
    fs::create_dir_all(root.join("product/pm/artifacts")).unwrap();
    let doc = "---\ndoc_type: prd\n---\n# PRD\n\n## [R01] 账号锁定\n- **status**: decided\n- **decision**: 锁定账号\n\n## 其他\n无关内容\n";
    fs::write(root.join("product/pm/artifacts/prd.md"), doc).unwrap();
    let digest = digest(doc.as_bytes());
    let doc_req = request_call(
        bench.home.path(),
        &root,
        &json!({
            "action":"create","scope":"project","kind":"doc","prompt":"补充异常恢复说明",
            "target":{"file":"product/pm/artifacts/prd.md","anchor":"R01","digest":digest,"snippet":"### 锁定"}
        }),
    );
    let doc_id = doc_req.1["request"]["id"].as_str().unwrap().to_owned();
    let claimed_doc = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"claim","scope":"project","id":doc_id,"actor":"agent-d","run_id":"run-d"}),
    );
    assert!(claimed_doc.0, "{:?}", claimed_doc.1);
    assert_eq!(claimed_doc.1["stale"], false);
    assert!(
        claimed_doc.1["scoped_content"]
            .as_str()
            .unwrap()
            .contains("[R01] 账号锁定")
    );
    assert!(
        !claimed_doc.1["scoped_content"]
            .as_str()
            .unwrap()
            .contains("无关内容")
    );
    assert_eq!(claimed_doc.1["current_digest"], digest);
    // make digest stale
    fs::write(
        root.join("product/pm/artifacts/prd.md"),
        format!("{doc}追加\n"),
    )
    .unwrap();
    let doc2 = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"create","scope":"project","kind":"doc","prompt":"stale","target":{"file":"product/pm/artifacts/prd.md","anchor":"R01","digest":digest}}),
    );
    let doc2_id = doc2.1["request"]["id"].as_str().unwrap().to_owned();
    let claimed2 = request_call(
        bench.home.path(),
        &root,
        &json!({"action":"claim","scope":"project","id":doc2_id,"actor":"agent-d","run_id":"run-d2"}),
    );
    assert_eq!(claimed2.1["stale"], true);
    assert!(
        claimed2.1["scoped_content"]
            .as_str()
            .unwrap()
            .contains("账号锁定")
    );
}

fn copy_dir_for_test(source: &Path, dest: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = dest.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_for_test(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[test]
fn wp6_mcp_reference_template_lazy_real_mcp_call_and_removal_cleanup_hold() {
    let bench = Bench::new();
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/workbench-plugins/mcp-reference");
    let temp = tempfile::tempdir().unwrap();
    let copy = temp.path().join("mcp-reference");
    copy_dir_for_test(&source, &copy).unwrap();
    // 在复制品中插入探针，证明 workbench_home 不启动 MCP 子进程。
    let server = copy.join("server.mjs");
    let text = fs::read_to_string(&server).unwrap().replace(
        "import readline from 'node:readline';",
        "import readline from 'node:readline';\nimport __fs from 'node:fs';\n__fs.appendFileSync(new URL('./probe.txt', import.meta.url), 'start\\n');",
    );
    fs::write(&server, text).unwrap();
    let installed = action(
        bench.home.path(),
        "workbench_plugin_install",
        json!({"source": copy.display().to_string()}),
    );
    assert_eq!(installed["plugin"]["protocol"], 2);
    assert_eq!(
        installed["plugin"]["permission_label"],
        "本地进程 · 宿主同权限"
    );
    assert_eq!(installed["plugin"]["mcp"]["status"], "lazy");
    let installed_dir = std::path::PathBuf::from(installed["plugin"]["path"].as_str().unwrap());
    let probe = installed_dir.join("probe.txt");
    assert!(!probe.exists());
    let page = home(&bench, vec![]);
    assert!(!probe.exists(), "workbench_home 不得预启动 mcp-reference");
    assert!(
        page["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "mcp-reference")
    );
    let tools = action(
        bench.home.path(),
        "workbench_plugin_tools",
        json!({"plugin":"mcp-reference"}),
    );
    assert!(probe.exists());
    let names: Vec<&str> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names.contains(&"echo") && names.contains(&"add"));
    let echoed = action(
        bench.home.path(),
        "workbench_plugin_call",
        json!({"plugin":"mcp-reference","tool":"echo","input":{"message":"你好 MCP"}}),
    );
    assert!(
        echoed["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("你好 MCP")
    );
    let added = action(
        bench.home.path(),
        "workbench_plugin_call",
        json!({"plugin":"mcp-reference","tool":"add","input":{"a":4,"b":5}}),
    );
    assert_eq!(added["content"][0]["text"], "9");
    let skill = action(
        bench.home.path(),
        "workbench_plugin_skill_read",
        json!({"plugin":"mcp-reference","skill":"usage"}),
    );
    assert!(
        skill["content"]
            .as_str()
            .unwrap()
            .contains("workbench_plugin_tools")
    );
    let removed = action(
        bench.home.path(),
        "workbench_plugin_remove",
        json!({"id":"mcp-reference"}),
    );
    assert_eq!(removed["removed"], true);
    assert!(!installed_dir.exists(), "卸载插件后清理插件目录");
}
