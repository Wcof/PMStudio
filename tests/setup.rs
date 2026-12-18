//! 从安装后 Skill 的公开命令验证项目配置、真实 MCP 和 Hook 行为。
use pm_studio::api;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn setup(root: &Path) -> Output {
    Command::new("node")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/.agents/skills/pm-studio/scripts/setup.mjs"
        ))
        .args([
            "--root",
            root.to_str().unwrap(),
            "--hosts",
            "all",
            "--binary",
            env!("CARGO_BIN_EXE_pm-studio"),
        ])
        .output()
        .unwrap()
}

#[cfg(unix)]
#[test]
fn old_runtime_is_rejected_before_new_skill_configuration_is_written() {
    use std::os::unix::fs::PermissionsExt;
    for version in [
        "2.2.0", "2.3.0", "2.3.1", "2.3.2", "2.3.3", "2.3.4", "2.3.5", "2.3.6", "2.4.0",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old-pm-studio");
        fs::write(
            &old,
            format!("#!/bin/sh\nprintf 'pm-studio {version}\\n'\n"),
        )
        .unwrap();
        fs::set_permissions(&old, fs::Permissions::from_mode(0o755)).unwrap();
        let output = Command::new("node")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/.agents/skills/pm-studio/scripts/setup.mjs"
            ))
            .args([
                "--root",
                dir.path().to_str().unwrap(),
                "--hosts",
                "codex",
                "--binary",
                old.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("--source"));
        assert!(!dir.path().join(".codex/config.toml").exists());
        assert!(!dir.path().join(".pm-studio/runtime/bin/pm-studio").exists());
    }
}

#[cfg(unix)]
#[test]
fn failed_upgrade_probe_preserves_installed_program_and_configuration() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(setup(root).status.success());
    let paths = [
        ".pm-studio/runtime/bin/pm-studio",
        ".pm-studio/setup.json",
        ".mcp.json",
        ".agents/skills/pm-studio/canvas/server.mjs",
    ];
    let snapshot =
        || paths.map(|file| pm_studio::contracts::digest(&fs::read(root.join(file)).unwrap()));
    let before = snapshot();
    let candidate = root.join("candidate");
    // 空目录、两端工具不一致、MCP 进程中断都必须在替换前拒绝。
    for behavior in [
        "tools) echo '[]'; exit 0;;",
        r#"tools) "$PM_TARGET" tools | sed 's/"task_list"/"other_tool"/g'; exit 0;;"#,
        "--root) exit 1;;",
    ] {
        let script = format!(
            r#"#!/bin/sh
case "$1" in
{behavior}
esac
exec "$PM_TARGET" "$@"
"#
        );
        fs::write(&candidate, script).unwrap();
        fs::set_permissions(&candidate, fs::Permissions::from_mode(0o755)).unwrap();
        let output = Command::new("node")
            .env("PM_TARGET", env!("CARGO_BIN_EXE_pm-studio"))
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/.agents/skills/pm-studio/scripts/setup.mjs"
            ))
            .arg("--root")
            .arg(root)
            .args(["--hosts", "all", "--binary"])
            .arg(&candidate)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{behavior}");
        assert_eq!(snapshot(), before);
    }
    assert!(
        Command::new(root.join(paths[0]))
            .args(["tools"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn setup_installs_runtime_mcp_hooks_and_preserves_other_settings() {
    let dir = tempfile::Builder::new()
        .prefix("product with spaces ")
        .tempdir()
        .unwrap();
    fs::create_dir(dir.path().join(".claude")).unwrap();
    fs::write(
        dir.path().join(".mcp.json"),
        r#"{"mcpServers":{"other":{"command":"keep-me"}}}"#,
    )
    .unwrap();
    fs::write(dir.path().join(".claude/settings.json"), r#"{"permissions":{"deny":["Bash(rm *)"]},"hooks":{"Stop":[{"hooks":[{"type":"command","command":"existing-hook"}]}]}}"#).unwrap();
    let output = setup(dir.path());
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["verification"]["mcp"], "passed");
    assert_eq!(report["hosts"].as_array().unwrap().len(), 7);
    assert_eq!(report["activation_ready"], false);
    let workbuddy = report["hosts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["host"] == "workbuddy")
        .unwrap();
    assert_eq!(workbuddy["registration"], "import_required");
    let mcp: Value =
        serde_json::from_slice(&fs::read(dir.path().join(".mcp.json")).unwrap()).unwrap();
    assert_eq!(mcp["mcpServers"]["other"]["command"], "keep-me");
    assert!(Path::new(mcp["mcpServers"]["pm-studio"]["command"].as_str().unwrap()).is_file());
    let settings_path = dir.path().join(".claude/settings.json");
    let before = fs::read(&settings_path).unwrap();
    let settings: Value = serde_json::from_slice(&before).unwrap();
    assert_eq!(settings["permissions"]["deny"][0], "Bash(rm *)");
    assert_eq!(settings["hooks"]["Stop"].as_array().unwrap().len(), 2);
    for path in [
        ".codex/config.toml",
        ".codex/hooks.json",
        ".codebuddy/settings.json",
        ".workbuddy/settings.json",
        ".workbuddy/skills/pm-studio/SKILL.md",
        ".workbuddy/commands/PM.md",
        ".pm-studio/START.md",
        ".zcode/config.json",
        ".pm-studio/deepseek.cordis.yml",
        ".pm-studio/project.json",
    ] {
        assert!(dir.path().join(path).is_file(), "{path}");
    }
    let output = setup(dir.path());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(settings_path).unwrap(), before);
}

#[test]
fn atomcode_installation_is_portable_repeatable_and_keeps_existing_mcp_configuration() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let original = json!({"mcpServers":{"other-mcp":{"command":"keep-existing","args":[]}}});
    fs::write(root.join(".mcp.json"), original.to_string()).unwrap();
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(".agents/skills/pm-studio/scripts/setup.mjs");
    let output = Command::new("node")
        .arg(source)
        .args([
            "--root",
            root.to_str().unwrap(),
            "--hosts",
            "atomcode",
            "--binary",
            env!("CARGO_BIN_EXE_pm-studio"),
            "--mode",
            "demo",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["hosts"][0]["host"], "atomcode");
    assert_eq!(report["hosts"][0]["hook"], "explicit_cli_required");
    assert_eq!(report["activation_ready"], false);
    let config: Value = serde_json::from_slice(&fs::read(root.join(".mcp.json")).unwrap()).unwrap();
    assert_eq!(
        config["mcpServers"]["other-mcp"],
        original["mcpServers"]["other-mcp"]
    );
    assert_eq!(config["mcpServers"].as_object().unwrap().len(), 2);
    for unexpected in [
        ".codex",
        ".claude",
        ".workbuddy",
        ".zcode",
        ".pm-studio/deepseek.cordis.yml",
        ".hooks.json",
    ] {
        assert!(!root.join(unexpected).exists(), "{unexpected}");
    }
    for reference in ["canvas.md", "design-reuse.md"] {
        assert_eq!(
            fs::read(
                root.join(".agents/skills/pm-studio/references")
                    .join(reference)
            )
            .unwrap(),
            fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join(".agents/skills/pm-studio/references")
                    .join(reference)
            )
            .unwrap()
        );
    }
    let installed = root.join(".agents/skills/pm-studio/scripts/setup.mjs");
    let before_reinstall = fs::read(root.join(".mcp.json")).unwrap();
    for check in [false, true] {
        let mut command = Command::new("node");
        command
            .arg(&installed)
            .args(["--root", root.to_str().unwrap(), "--hosts", "atomcode"]);
        if check {
            command.arg("--check");
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(fs::read(root.join(".mcp.json")).unwrap(), before_reinstall);
    }
    let binary = root.join(".pm-studio/runtime/bin/pm-studio");
    let read = Command::new(binary)
        .env("PM_STUDIO_HOST", "AtomCode")
        .args([
            "--root",
            root.to_str().unwrap(),
            "call",
            "method_read",
            "--input",
            r#"{"id":"prototype-plan","reference":"canvas.md"}"#,
        ])
        .output()
        .unwrap();
    assert!(read.status.success());
    let body: Value = serde_json::from_slice(&read.stdout).unwrap();
    assert!(body["content"].as_str().unwrap().contains("内置画布"));
    let events =
        fs::read_to_string(root.join(".pm-studio/runtime/observability/events.jsonl")).unwrap();
    assert!(
        events
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .any(|event| event["host"] == "atomcode" && event["tool"] == "method_read")
    );
    let mut conflict = config;
    conflict["mcpServers"]["pm-studio"]["command"] = json!("another-project");
    fs::write(root.join(".mcp.json"), conflict.to_string()).unwrap();
    let output = Command::new("node")
        .arg(installed)
        .args(["--root", root.to_str().unwrap(), "--hosts", "atomcode"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(
        fs::read_to_string(root.join(".mcp.json")).unwrap(),
        conflict.to_string()
    );
}

fn hook(root: &Path, host: &str, event: &str) -> Value {
    let mut child = Command::new("node")
        .arg(root.join(".pm-studio/runtime/hook.mjs"))
        .args([
            "--root",
            root.to_str().unwrap(),
            "--binary",
            env!("CARGO_BIN_EXE_pm-studio"),
            "--host",
            host,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin
        .write_all(
            json!({"session_id":"test-session","cwd":root,"hook_event_name":event})
                .to_string()
                .as_bytes(),
        )
        .unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn mutate(root: &Path, tool: &str, input: Value) {
    let revision = api::execute(root, "project_open", json!({})).unwrap()["revision"].clone();
    api::execute(root, tool, json!({"operation_id":format!("op-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()),"expected_revision":revision,"input":input})).unwrap();
}

#[test]
fn hooks_block_new_unfinished_tasks_but_allow_waiting_and_unrelated_turns() {
    let dir = tempfile::tempdir().unwrap();
    assert!(setup(dir.path()).status.success());
    let hosts = [
        "codex",
        "claude-code",
        "codebuddy",
        "workbuddy",
        "zcode",
        "deepseek-harness",
    ];
    for host in hosts {
        hook(dir.path(), host, "UserPromptSubmit");
        assert_eq!(hook(dir.path(), host, "Stop"), json!({}));
    }
    mutate(
        dir.path(),
        "task_start",
        json!({"id":"task","contract":{"goal":"讨论售后","interaction":"discuss","scope":"project","strategy":"model_first","artifacts":[],"acceptance":["确认范围"],"authorization_basis":"用户要求"}}),
    );
    for host in hosts {
        let blocked = hook(dir.path(), host, "Stop");
        if ["codebuddy", "workbuddy"].contains(&host) {
            assert_eq!(blocked["hookSpecificOutput"]["permissionDecision"], "deny");
        } else {
            assert_eq!(blocked["decision"], "block");
        }
        assert!(blocked["reason"].as_str().unwrap().contains("尚未完成"));
        for _ in 0..2 {
            assert!(hook(dir.path(), host, "Stop")["reason"].is_string());
        }
        let stopped = hook(dir.path(), host, "Stop");
        assert!(stopped["decision"].is_null());
        assert!(stopped["continue"].is_null());
        assert!(
            stopped["systemMessage"]
                .as_str()
                .unwrap()
                .contains("任务仍未完成")
        );
    }
    mutate(
        dir.path(),
        "task_status",
        json!({"id":"task","task_revision":1,"status":"waiting_input","reason":"等待用户确认范围"}),
    );
    for host in hosts {
        assert_eq!(hook(dir.path(), host, "Stop"), json!({}));
    }
    mutate(
        dir.path(),
        "task_status",
        json!({"id":"task","task_revision":2,"status":"running","reason":"用户补充了目标"}),
    );
    for host in hosts {
        hook(dir.path(), host, "UserPromptSubmit");
        assert_eq!(hook(dir.path(), host, "Stop"), json!({}));
    }
}

#[test]
fn hook_errors_have_bounded_retries_and_reset_on_the_next_prompt() {
    let dir = tempfile::tempdir().unwrap();
    assert!(setup(dir.path()).status.success());
    let project = dir.path().join(".pm-studio/project.json");
    let config = fs::read(&project).unwrap();
    for host in [
        "codex",
        "claude-code",
        "codebuddy",
        "workbuddy",
        "zcode",
        "deepseek-harness",
    ] {
        for broken_project in [false, true] {
            if broken_project {
                hook(dir.path(), host, "UserPromptSubmit");
                fs::write(&project, "{invalid").unwrap();
            }
            for _ in 0..3 {
                let blocked = hook(dir.path(), host, "Stop");
                assert!(blocked["reason"].as_str().unwrap().contains("无法完成检查"));
                if ["codebuddy", "workbuddy"].contains(&host) {
                    assert_eq!(blocked["hookSpecificOutput"]["permissionDecision"], "deny");
                } else {
                    assert_eq!(blocked["decision"], "block");
                }
            }
            let stopped = hook(dir.path(), host, "Stop");
            assert!(stopped["decision"].is_null());
            assert!(stopped["continue"].is_null());
            assert!(
                stopped["systemMessage"]
                    .as_str()
                    .unwrap()
                    .contains("自动重试结束")
            );
            fs::write(&project, &config).unwrap();
            hook(dir.path(), host, "UserPromptSubmit");
            assert_eq!(hook(dir.path(), host, "Stop"), json!({}));
        }
    }
}

#[test]
fn invalid_or_conflicting_configuration_fails_before_installation() {
    for contents in [
        "{invalid",
        r#"{"mcpServers":{"pm-studio":{"command":"another-product"}}}"#,
    ] {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(".mcp.json"), contents).unwrap();
        let result = setup(dir.path());
        assert!(!result.status.success());
        assert_eq!(
            fs::read_to_string(dir.path().join(".mcp.json")).unwrap(),
            contents
        );
        assert!(!dir.path().join(".pm-studio/project.json").exists());
        assert!(!dir.path().join(".codex/config.toml").exists());
    }
}

#[cfg(unix)]
#[test]
fn installation_refuses_symlinked_configuration_directories() {
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("sentinel"), "keep").unwrap();
    for target in [outside.path().to_path_buf(), outside.path().join("missing")] {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(&target, dir.path().join(".codex")).unwrap();
        let output = setup(dir.path());
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("配置路径不能是符号链接"));
        assert!(!dir.path().join(".pm-studio/project.json").exists());
    }
    assert_eq!(
        fs::read_to_string(outside.path().join("sentinel")).unwrap(),
        "keep"
    );
    assert!(!outside.path().join("config.toml").exists());
}

#[test]
fn check_detects_missing_hook_without_repairing_or_claiming_success() {
    let dir = tempfile::tempdir().unwrap();
    assert!(setup(dir.path()).status.success());
    let check = || {
        Command::new("node")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/.agents/skills/pm-studio/scripts/setup.mjs"
            ))
            .args([
                "--root",
                dir.path().to_str().unwrap(),
                "--hosts",
                "all",
                "--check",
            ])
            .output()
            .unwrap()
    };
    assert!(check().status.success());
    let file = dir.path().join(".codex/hooks.json");
    fs::write(&file, "{}").unwrap();
    assert!(!check().status.success());
    assert_eq!(fs::read_to_string(file).unwrap(), "{}");
}

#[test]
fn desktop_registration_is_explicit_preserves_services_and_never_grants_trust() {
    let dir = tempfile::tempdir().unwrap();
    let user_config = tempfile::tempdir().unwrap();
    let registry = user_config.path().join("mcp.json");
    let approvals = user_config.path().join("mcp-approvals.json");
    fs::write(
        &registry,
        r#"{"mcpServers":{"existing":{"command":"keep"}}}"#,
    )
    .unwrap();
    fs::write(&approvals, "{\"existing\":true}").unwrap();
    fs::write(
        dir.path().join("AGENTS.md"),
        "# 用户项目\n保留原有产品规则。\n",
    )
    .unwrap();
    assert!(setup(dir.path()).status.success());
    assert!(!fs::read_to_string(&registry).unwrap().contains("pm-studio"));
    let invoke = |check: bool, explicit: bool| {
        let mut command = Command::new("node");
        command
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/.agents/skills/pm-studio/scripts/setup.mjs"
            ))
            .args(["--root", dir.path().to_str().unwrap(), "--hosts", "all"]);
        if explicit {
            command.args(["--workbuddy-config", user_config.path().to_str().unwrap()]);
        }
        if check {
            command.arg("--check");
        }
        command.output().unwrap()
    };
    let output = invoke(false, true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let host = report["hosts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|host| host["host"] == "workbuddy")
        .unwrap();
    assert_eq!(host["registration"], "user_registry_written");
    assert_eq!(host["session"], "not_verified");
    assert_eq!(report["activation_ready"], false);
    let saved = fs::read(&registry).unwrap();
    let config: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(config["mcpServers"]["existing"]["command"], "keep");
    assert_eq!(config["mcpServers"].as_object().unwrap().len(), 2);
    assert_eq!(
        config["mcpServers"][host["server_name"].as_str().unwrap()]["args"][1],
        dir.path().canonicalize().unwrap().to_str().unwrap()
    );
    assert!(invoke(false, true).status.success());
    assert_eq!(fs::read(&registry).unwrap(), saved);
    assert_eq!(
        fs::read_to_string(&approvals).unwrap(),
        "{\"existing\":true}"
    );
    // Native editors may reorder keys or change whitespace without changing the server.
    let reformatted = format!("{}\n\n", serde_json::to_string(&config).unwrap());
    fs::write(&registry, &reformatted).unwrap();
    assert!(invoke(true, true).status.success());
    assert!(invoke(false, true).status.success());
    assert_eq!(fs::read_to_string(&registry).unwrap(), reformatted);
    let reinstall = invoke(false, false);
    assert!(reinstall.status.success());
    let reinstalled: Value = serde_json::from_slice(&reinstall.stdout).unwrap();
    assert_eq!(reinstalled["workbuddy_config"], report["workbuddy_config"]);
    let retained = reinstalled["hosts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|host| host["host"] == "workbuddy")
        .unwrap();
    assert_eq!(retained["registration"], "previous_registry_not_checked");
    assert_eq!(fs::read_to_string(&registry).unwrap(), reformatted);
    assert!(invoke(true, false).status.success());
    fs::write(
        &registry,
        r#"{"mcpServers":{"existing":{"command":"keep"}}}"#,
    )
    .unwrap();
    let checked = invoke(true, false);
    assert!(!checked.status.success());
    assert!(!fs::read_to_string(&registry).unwrap().contains("pm-studio"));
    let instructions = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
    assert!(instructions.starts_with("# 用户项目\n保留原有产品规则。\n"));
    assert_eq!(
        instructions
            .matches("<!-- BEGIN PM STUDIO ROUTING -->")
            .count(),
        1
    );
    assert!(instructions.contains("帮我做一个需求"));
    assert!(instructions.contains("/PM Studio"));
    let command = fs::read_to_string(dir.path().join(".workbuddy/commands/PM.md")).unwrap();
    assert!(command.contains("$ARGUMENTS"));
    assert!(command.contains(".agents/skills/pm-studio/SKILL.md"));
}

#[test]
fn deepseek_default_does_not_require_an_uninstalled_hook_plugin() {
    let dir = tempfile::tempdir().unwrap();
    let output = setup(dir.path());
    assert!(output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let host = report["hosts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|host| host["host"] == "deepseek-harness")
        .unwrap();
    assert_eq!(host["registration"], "overlay_load_required");
    assert_eq!(host["hook"], "explicit_cli_required");
    let overlay: Value = serde_json::from_slice(
        &fs::read(dir.path().join(".pm-studio/deepseek.cordis.yml")).unwrap(),
    )
    .unwrap();
    assert_eq!(overlay.as_array().unwrap().len(), 1);
    assert_eq!(overlay[0]["id"], "mcp-manager");
    let servers = overlay[0]["config"]["servers"].as_object().unwrap();
    assert_eq!(servers.len(), 1);
    let server = &servers[host["server_name"].as_str().unwrap()];
    assert_eq!(server["transport"], "stdio");
    assert_eq!(server["args"][2], "serve");
}

#[test]
fn deepseek_explicit_hook_bridge_survives_reinstall_and_check() {
    let dir = tempfile::tempdir().unwrap();
    assert!(setup(dir.path()).status.success());
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/.agents/skills/pm-studio/scripts/setup.mjs"
    );
    let invoke = |option: &str| {
        Command::new("node")
            .arg(script)
            .args([
                "--root",
                dir.path().to_str().unwrap(),
                "--hosts",
                "all",
                option,
            ])
            .output()
            .unwrap()
    };
    assert!(invoke("--deepseek-hooks").status.success());
    let overlay = dir.path().join(".pm-studio/deepseek.cordis.yml");
    let expected = fs::read(&overlay).unwrap();
    let parsed: Value = serde_json::from_slice(&expected).unwrap();
    assert_eq!(
        parsed[1]["insert"][0]["name"],
        "@deepseek-ai/dsh-hooks-claude-code"
    );
    assert!(setup(dir.path()).status.success());
    assert_eq!(fs::read(&overlay).unwrap(), expected);
    assert!(invoke("--check").status.success());
}

#[test]
fn installation_preserves_conflicting_user_slash_commands() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".workbuddy/commands")).unwrap();
    let file = dir.path().join(".workbuddy/commands/PM.md");
    fs::write(&file, "user command").unwrap();
    assert!(!setup(dir.path()).status.success());
    assert_eq!(fs::read_to_string(&file).unwrap(), "user command");
    assert!(!dir.path().join(".pm-studio/project.json").exists());
}

#[test]
fn installation_updates_copied_skills_without_discarding_host_notes() {
    let dir = tempfile::tempdir().unwrap();
    let skill = dir.path().join(".workbuddy/skills/pm-studio");
    fs::create_dir_all(&skill).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: pm-studio\ndescription: old\n---\nOld entry\n",
    )
    .unwrap();
    fs::write(skill.join("notes.md"), "user notes").unwrap();
    let result = setup(dir.path());
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        fs::read(skill.join("SKILL.md")).unwrap(),
        fs::read(dir.path().join(".agents/skills/pm-studio/SKILL.md")).unwrap()
    );
    assert_eq!(
        fs::read_to_string(skill.join("notes.md")).unwrap(),
        "user notes"
    );
    assert!(skill.join("agents/openai.yaml").is_file());
    assert_eq!(
        fs::read(skill.join("references/design-baseline.md")).unwrap(),
        fs::read(
            dir.path()
                .join(".agents/skills/pm-studio/references/design-baseline.md")
        )
        .unwrap()
    );
}

#[test]
fn completed_task_hook_rechecks_actual_inputs_and_evidence() {
    let dir = tempfile::tempdir().unwrap();
    assert!(setup(dir.path()).status.success());
    let root = dir.path();
    let record = json!({"schema_version":1,"id":"model","title":"售后方案","kind":"source","status":"proposed","source_refs":[],"relations":[],"rationale":"","revisit_when":null,"source":{"kind":"model_inference","locator":"session/model","captured_at":"2026-12-03","published_at":null,"access_status":"obtained"},"body":"退货期限 15 天"});
    let mut user = record.clone();
    user["id"] = json!("user");
    user["source"]["kind"] = json!("user_statement");
    user["source"]["locator"] = json!("session/user");
    user["body"] = json!("仅核对给定规则：退货期限 15 天");
    let revision = api::execute(root, "project_open", json!({})).unwrap()["revision"].clone();
    api::execute(root,"changes_prepare",json!({"operation_id":"source","expected_revision":revision,"reason":"保存研讨依据","records":[record,user],"artifacts":[{"path":"pm/artifacts/spec.md","content":"退货期限 15 天"}]})).unwrap();
    mutate(root, "changes_apply", json!({"id":"source"}));
    mutate(
        root,
        "task_start",
        json!({"id":"task","contract":{"goal":"售后方案","interaction":"deliver","scope":"project","strategy":"model_first","artifacts":["spec"],"acceptance":["明确期限"],"authorization_basis":"用户要求","context_refs":["model"]}}),
    );
    let digest =
        api::execute(root, "context_read", json!({"id":"model"})).unwrap()["digest"].clone();
    fs::write(root.join("pm/artifacts/rules.json"), serde_json::to_vec(&json!([{"id":"term","source_refs":["model"],"decision":"15 天","status":"decided","actor":"买家","precondition":"查看规则","effect":"读到期限","failure":"错误内容拒绝"}])).unwrap()).unwrap();
    mutate(
        root,
        "artifact_register",
        json!({"id":"spec","kind":"document","path":"pm/artifacts/spec.md","rule_contract":"pm/artifacts/rules.json","inputs":["model"],"input_digests":{"model":digest},"checks":[],"business_rules":[{"id":"term","source_refs":["model"],"decision":"15 天","status":"decided","actor":"买家","precondition":"查看规则","effect":"读到期限","failure":"错误内容拒绝","success_case":"term","failure_case":null,"no_failure_reason":"固定文档读取；失败路径另行覆盖"}],"verification_cases":[{"id":"term","check":"business_review","procedure":"读取文档核对用户给定期限","expected":{"text":true},"assertions":[{"id":"text","pointer":"/text","operator":"equal","operand":{"kind":"literal","value":"退货期限 15 天"}}],"covers":["acceptance:明确期限","rule:term"]}]}),
    );
    let state = api::execute(root, "artifact_status", json!({"id":"spec"})).unwrap();
    let target = &state["manifest"]["artifact_digest"];
    let actual = fs::read_to_string(root.join("pm/artifacts/spec.md")).unwrap();
    fs::write(root.join("pm/artifacts/review.log"), serde_json::to_vec(&json!({"schema_version":1,"target_digest":target,"verification_digest":state["manifest"]["verification_digest"],"executor":"fixture-reader","case_id":"term","observations":{"text":actual,"citations":[{"path":"pm/artifacts/spec.md","quote":actual}],"rationale":"读取给定期限原文核对固定预期"},"errors":[],"attachments":[]})).unwrap()).unwrap();
    fs::write(root.join("pm/artifacts/review.json"), serde_json::to_vec(&json!({"schema_version":2,"target_digest":target,"verification_digest":state["manifest"]["verification_digest"],"executor":"fixture-reader","check":"business_review","results":[{"case_id":"term","actual":{"text":true},"evidence":["pm/artifacts/review.log"]}]})).unwrap()).unwrap();
    mutate(
        root,
        "artifact_check",
        json!({"id":"spec","reports":[{"target_digest":target,"executor":"fixture-reader","check":"business_review","status":"passed","evidence":["pm/artifacts/review.json"],"limitations":[]}]}),
    );
    for stage in ["knowledge", "synthesis", "delivery", "validation"] {
        let revision =
            api::execute(root, "task_resume", json!({"id":"task"})).unwrap()["task"]["revision"]
                .clone();
        let mut result = json!({"summary":"完成业务分析","source_refs":["model"],"evidence":[],"unresolved":[],"acceptance":[{"criterion":"明确期限","evidence_refs":["model"]}]});
        if stage == "synthesis" {
            result["assessment"] = json!({"questions":["期限如何确定"],"domain_model":"订单与售后","model_sources":["model"],"external_sources":[],"options":["7 天","15 天"],"recommendation":"15 天","conflicts":[],"search_limitations":["固定输入回归"],"research":{"mode":"bounded_change","rationale":"仅验证用户给定期限","basis_refs":["user"],"comparisons":[]}});
        }
        mutate(
            root,
            "task_checkpoint",
            json!({"id":"task","task_revision":revision,"stage":stage,"result":result}),
        );
    }
    let revision =
        api::execute(root, "task_resume", json!({"id":"task"})).unwrap()["task"]["revision"]
            .clone();
    mutate(
        root,
        "task_finish",
        json!({"id":"task","task_revision":revision}),
    );
    let check_input = json!({"operation_id":"observed-check","expected_revision":api::execute(root,"project_open",json!({})).unwrap()["revision"],"input":{"id":"spec","reports":[]}});
    let checked = Command::new(env!("CARGO_BIN_EXE_pm-studio"))
        .args([
            "--root",
            root.to_str().unwrap(),
            "call",
            "artifact_check",
            "--input",
            &check_input.to_string(),
        ])
        .env("PM_STUDIO_TASK_ID", "task")
        .env("PM_STUDIO_RUN_ID", "observed-cli")
        .output()
        .unwrap();
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    let observed = pm_studio::observability::diagnostics(root).unwrap();
    assert_eq!(observed["counts"]["usage:cli:success"], 1);
    assert_eq!(observed["latest_gates"]["usage:spec"]["gate_passed"], true);
    assert!(observed["latest_gates"]["usage:spec"]["verification_digest"].is_string());
    hook(root, "codex", "UserPromptSubmit");
    assert_eq!(hook(root, "codex", "Stop"), json!({}));
    let task_path = root.join(".pm-studio/runs/task.json");
    let original_task = fs::read(&task_path).unwrap();
    let mut legacy_task: Value = serde_json::from_slice(&original_task).unwrap();
    legacy_task["results"]["synthesis"]["assessment"]
        .as_object_mut()
        .unwrap()
        .remove("research");
    fs::write(&task_path, serde_json::to_vec(&legacy_task).unwrap()).unwrap();
    let blocked = hook(root, "codex", "Stop");
    assert!(blocked.to_string().contains("RESEARCH_REQUIRED"));
    fs::write(&task_path, original_task).unwrap();
    fs::write(
        root.join("pm/artifacts/spec.md"),
        "改为 30 天，未经重新检查",
    )
    .unwrap();
    let result = hook(root, "codex", "Stop");
    assert_eq!(result["decision"], "block");
    let observed = pm_studio::observability::diagnostics(root).unwrap();
    assert_eq!(
        observed["latest_gates"]["hook_check:spec"]["gate_passed"],
        false
    );
    assert!(
        observed["latest_gates"]["hook_check:spec"]["issue_count"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(
        result["reason"]
            .as_str()
            .unwrap()
            .contains("产物 spec 未通过")
    );
    assert_eq!(
        api::execute(root, "task_resume", json!({"id":"task"})).unwrap()["task"]["status"],
        "completed"
    );
    // 历史完成任务的登记丢失：保存有问题的基线，但不毒化新任务。
    fs::remove_file(root.join("pm/manifests/spec.json")).unwrap();
    assert!(hook(root, "workbuddy", "UserPromptSubmit")["hookSpecificOutput"].is_object());
    assert_eq!(hook(root, "workbuddy", "Stop"), json!({}));
    mutate(
        root,
        "task_start",
        json!({"id":"new-task","contract":{"goal":"新需求","interaction":"discuss","scope":"project","strategy":"model_first","artifacts":[],"acceptance":["确认范围"],"authorization_basis":"用户要求"}}),
    );
    let blocked = hook(root, "workbuddy", "Stop");
    assert_eq!(blocked["hookSpecificOutput"]["permissionDecision"], "deny");
    assert!(blocked["reason"].as_str().unwrap().contains("new-task"));
    assert!(!blocked["reason"].as_str().unwrap().contains("缺少有效"));
    let diag = pm_studio::observability::diagnostics(root).unwrap();
    assert_eq!(
        diag["latest_hooks"]["usage:workbuddy:UserPromptSubmit"]["baseline_saved"],
        true
    );
    assert!(
        diag["latest_hooks"]["usage:workbuddy:UserPromptSubmit"]["issue_count"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert_eq!(
        diag["latest_hooks"]["usage:workbuddy:Stop"]["decision"],
        "block_requested"
    );
    assert_eq!(diag["unfinished_calls"], 0);
    let explicit = Command::new("node")
        .arg(root.join(".pm-studio/runtime/hook.mjs"))
        .args([
            "--root",
            root.to_str().unwrap(),
            "--binary",
            env!("CARGO_BIN_EXE_pm-studio"),
            "--host",
            "cli",
            "--task",
            "task",
        ])
        .env("PM_STUDIO_RUN_ID", "observed-cli")
        .output()
        .unwrap();
    assert_eq!(explicit.status.code(), Some(2));
    assert_eq!(
        serde_json::from_slice::<Value>(&explicit.stdout).unwrap()["passed"],
        false
    );
    let output = Command::new(env!("CARGO_BIN_EXE_pm-studio"))
        .args([
            "--root",
            root.to_str().unwrap(),
            "diagnostics",
            "--task",
            "task",
            "--run",
            "observed-cli",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let diag: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(diag["counts"]["usage:cli:success"], 1);
    assert_eq!(
        diag["latest_hooks"]["usage:cli:ExplicitCheck"]["outcome"],
        "failed"
    );
    assert_eq!(diag["host_enforcement"], "not_verified");
    assert!(
        diag["uncorrelated_task_events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["event"] == "Stop" && event["run_id"].is_null())
    );
    let hook_hash = &diag["latest_hooks"]["usage:cli:ExplicitCheck"]["hook_invocation_hash"];
    assert!(
        diag["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["purpose"] == "hook_check"
                && event["task_id"] == "task"
                && &event["hook_invocation_hash"] == hook_hash)
    );
}

#[test]
fn diagnostics_separates_setup_calls_and_keeps_inputs_private() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(setup(root).status.success());
    let original = api::execute(root, "project_open", json!({})).unwrap()["revision"].clone();
    let output = Command::new(env!("CARGO_BIN_EXE_pm-studio"))
        .args([
            "--root",
            root.to_str().unwrap(),
            "call",
            "method_search",
            "--input",
            r#"{"query":"secret-prompt-value","limit":1}"#,
        ])
        .env("PM_STUDIO_HOST", "workbuddy")
        .env("PM_STUDIO_SESSION_ID", "private-session-value")
        .output()
        .unwrap();
    assert!(output.status.success());
    let output = Command::new(env!("CARGO_BIN_EXE_pm-studio"))
        .args([
            "--root",
            root.to_str().unwrap(),
            "call",
            "task_resume",
            "--input",
            r#"{"id":"absent"}"#,
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let diag = pm_studio::observability::diagnostics(root).unwrap();
    assert!(diag["counts"]["setup_probe:mcp:success"].as_u64().unwrap() >= 3);
    assert_eq!(diag["counts"]["usage:cli:success"], 1);
    assert_eq!(diag["counts"]["usage:cli:error"], 1);
    assert_eq!(diag["errors"]["IO_ERROR"], 1);
    assert_eq!(diag["host_enforcement"], "not_verified");
    assert_eq!(diag["unfinished_calls"], 0);
    let log =
        fs::read_to_string(root.join(".pm-studio/runtime/observability/events.jsonl")).unwrap();
    assert!(!log.contains("secret-prompt-value"));
    assert!(!log.contains("private-session-value"));
    let observed = log
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|e| e["host"] == "workbuddy")
        .unwrap();
    assert_eq!(observed["session_hash"].as_str().unwrap().len(), 64);
    assert_eq!(
        api::execute(root, "project_open", json!({})).unwrap()["revision"],
        original
    );
    let file = root.join(".pm-studio/runtime/observability/events.jsonl");
    let before = fs::read(&file).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_pm-studio"))
        .args(["--root", root.to_str().unwrap(), "diagnostics"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(fs::read(file).unwrap(), before);
}

#[test]
fn observations_are_bounded_validate_input_and_tolerate_storage_failure() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(setup(root).status.success());
    let log = root.join(".pm-studio/runtime/observability/events.jsonl");
    let observation = json!({"invocation_id":"bounded-hook","host":"workbuddy","session_id":"session","task_id":null,"event":"Stop","outcome":"failed","duration_ms":12,"error_code":"CHECK_FAILED","issue_count":2,"decision":"block_requested","baseline_saved":true});
    for _ in 0..4 {
        fs::write(&log, vec![b'\n'; 2 * 1024 * 1024]).unwrap();
        pm_studio::observability::observe_hook(
            root,
            serde_json::from_value(observation.clone()).unwrap(),
        )
        .unwrap();
    }
    let dir_log = log.parent().unwrap();
    assert!(dir_log.join("events.1.jsonl").exists());
    assert!(dir_log.join("events.2.jsonl").exists());
    assert!(!dir_log.join("events.3.jsonl").exists());
    let mut invalid = observation.clone();
    invalid["prompt"] = json!("secret");
    assert!(serde_json::from_value::<pm_studio::observability::HookObservation>(invalid).is_err());
    let mut invalid = observation;
    invalid["error_code"] = json!("secret credential value");
    assert!(
        pm_studio::observability::observe_hook(root, serde_json::from_value(invalid).unwrap())
            .is_err()
    );
    fs::remove_file(&log).unwrap();
    fs::create_dir(&log).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_pm-studio"))
        .args([
            "--root",
            root.to_str().unwrap(),
            "call",
            "project_open",
            "--input",
            "{}",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("PM_STUDIO_OBSERVATION_FAILED"));
}

#[test]
fn concurrent_cli_calls_preserve_complete_event_pairs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(setup(root).status.success());
    let mut children = Vec::new();
    for _ in 0..12 {
        children.push(
            Command::new(env!("CARGO_BIN_EXE_pm-studio"))
                .args([
                    "--root",
                    root.to_str().unwrap(),
                    "call",
                    "method_search",
                    "--input",
                    r#"{"query":"workspace","limit":1}"#,
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
    }
    for child in children {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
    }
    let report = pm_studio::observability::diagnostics(root).unwrap();
    assert_eq!(report["counts"]["usage:cli:success"], 12);
    assert_eq!(report["unfinished_calls"], 0);
    assert_eq!(report["malformed_lines"], 0);
}

#[cfg(unix)]
#[test]
fn observation_symlinks_are_rejected_without_touching_external_data() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    api::execute(dir.path(),"project_open",json!({"initialize":{"schema_version":1,"id":"probe","name":"probe","mode":"project","data_root":"pm","personal_roots":[]}})).unwrap();
    fs::create_dir_all(dir.path().join(".pm-studio/runtime")).unwrap();
    fs::write(outside.path().join("events.jsonl"), "sentinel").unwrap();
    std::os::unix::fs::symlink(
        outside.path(),
        dir.path().join(".pm-studio/runtime/observability"),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_pm-studio"))
        .args([
            "--root",
            dir.path().to_str().unwrap(),
            "call",
            "project_open",
            "--input",
            "{}",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("PM_STUDIO_OBSERVATION_FAILED"));
    assert_eq!(
        fs::read_to_string(outside.path().join("events.jsonl")).unwrap(),
        "sentinel"
    );
    assert_eq!(
        pm_studio::observability::diagnostics(dir.path())
            .unwrap_err()
            .code,
        "PATH_REJECTED"
    );
}

#[test]
fn diagnostics_exposes_unfinished_and_malformed_observations() {
    let dir = tempfile::tempdir().unwrap();
    assert!(setup(dir.path()).status.success());
    let input = json!({"invocation_id":"interrupted-hook","host":"workbuddy","session_id":"session","task_id":null,"event":"Stop","outcome":"started","duration_ms":0,"error_code":null,"issue_count":0,"decision":"none","baseline_saved":false});
    pm_studio::observability::observe_hook(dir.path(), serde_json::from_value(input).unwrap())
        .unwrap();
    let mut log = fs::OpenOptions::new()
        .append(true)
        .open(
            dir.path()
                .join(".pm-studio/runtime/observability/events.jsonl"),
        )
        .unwrap();
    log.write_all(b"{invalid\n").unwrap();
    let diag = pm_studio::observability::diagnostics(dir.path()).unwrap();
    assert_eq!(diag["unfinished_calls"], 1);
    assert_eq!(diag["malformed_lines"], 1);
    assert!(diag["latest_hooks"]["usage:workbuddy:Stop"].is_null());
}

#[test]
fn diagnostics_preserves_legacy_events_and_exposes_retention_limits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    api::execute(root,"project_open",json!({"initialize":{"schema_version":1,"id":"history","name":"历史观测","mode":"project","data_root":"pm","personal_roots":[]}})).unwrap();
    let input = json!({"invocation_id":"legacy-hook","host":"codex","session_id":null,"task_id":null,"event":"Stop","outcome":"success","duration_ms":0,"error_code":null,"issue_count":0,"decision":"allow","baseline_saved":true});
    pm_studio::observability::observe_hook(root, serde_json::from_value(input.clone()).unwrap())
        .unwrap();
    let file = root.join(".pm-studio/runtime/observability/events.jsonl");
    let mut legacy: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    legacy["schema_version"] = json!(1);
    for field in [
        "run_id",
        "stage",
        "stage_after",
        "task_revision",
        "task_revision_after",
        "method_id",
        "method_reference",
        "method_version",
        "method_digest",
        "parent_event_id",
        "hook_invocation_hash",
        "check_execution",
        "checks",
        "checked_task_ids",
    ] {
        legacy.as_object_mut().unwrap().remove(field);
    }
    fs::write(&file, format!("{legacy}\n")).unwrap();
    fs::rename(&file, file.with_file_name("events.1.jsonl")).unwrap();
    for index in 0..130 {
        let mut event = input.clone();
        event["invocation_id"] = json!(format!("hook-{index}"));
        event["outcome"] = json!("started");
        pm_studio::observability::observe_hook(
            root,
            serde_json::from_value(event.clone()).unwrap(),
        )
        .unwrap();
        event["outcome"] = json!("success");
        pm_studio::observability::observe_hook(root, serde_json::from_value(event).unwrap())
            .unwrap();
    }
    let diag = pm_studio::observability::diagnostics(root).unwrap();
    assert_eq!(diag["events"], 261);
    assert_eq!(diag["malformed_lines"], 0);
    assert_eq!(diag["retention"]["rotated_files_present"], true);
    assert_eq!(diag["retention"]["history_complete"], false);
    assert_eq!(diag["retention"]["completed_without_start"], 1);
    assert_eq!(diag["timeline"].as_array().unwrap().len(), 256);
    assert_eq!(diag["timeline_truncated"], true);
    assert_eq!(diag["unfinished_calls"], 0);
    let scoped = api::execute(
        root,
        "runtime_diagnostics",
        json!({"task_id":"deleted-task","run_id":"old-run"}),
    )
    .unwrap();
    assert_eq!(scoped["task_state"]["status"], "unavailable");
    assert_eq!(scoped["task_state"]["error_code"], "IO_ERROR");
}
