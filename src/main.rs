use pm_studio::{
    api,
    contracts::{StudioError, StudioResult},
    observability::{self, DiagnosticsInput, Invocation},
};
use std::{io::Read, path::PathBuf};

#[tokio::main]
async fn main() {
    let result = run().await;
    pm_studio::workbench::mcp_client::shutdown_all();
    if let Err(error) = result {
        eprintln!(
            "{}",
            serde_json::to_string(&error).unwrap_or_else(|_| error.to_string())
        );
        std::process::exit(1);
    }
}

async fn run() -> StudioResult<()> {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() || args == ["--help"] {
        println!(
            "PM Studio\n\npm-studio [--root PATH] studio [PROJECT ...] [--no-open]\npm-studio [--root PATH] tools\npm-studio [--root PATH] call TOOL --input JSON|@FILE|-\npm-studio [--root PATH] workbench-data --input JSON|@FILE|-\npm-studio [--root PATH] workbench-action TOOL --input JSON|@FILE|-\npm-studio [--root PATH] canvas DIR [--no-open | --feedback]\npm-studio [--root PATH] serve\npm-studio [--root PATH] diagnostics [--task ID [--run ID]]\npm-studio [--root PATH] observe-hook --input -\npm-studio --version\n\n未指定 --root 时使用当前目录。JSON 输出供脚本与 Agent 调用。输入 - 从 stdin 读取。工具 schema 可通过 tools 查看。"
        );
        return Ok(());
    }
    if args == ["--version"] {
        println!("pm-studio {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let explicit_root = args.first().is_some_and(|arg| arg == "--root");
    let root = if explicit_root {
        if args.len() < 3 {
            return Err(usage());
        }
        let root = PathBuf::from(args.remove(1));
        args.remove(0);
        root
    } else {
        std::env::current_dir()?
    };
    match args.as_slice() {
        [command, flags @ ..] if command == "studio" => {
            if flags.iter().any(|f| f.starts_with('-') && f != "--no-open") {
                return Err(usage());
            }
            return pm_studio::studio::launch(&root, flags, explicit_root);
        }
        [command] if command == "studio-assets" => {
            print!("{}", include_str!(concat!(env!("OUT_DIR"), "/studio.json")));
        }
        [command] if command == "studio-data" => {
            println!("{}", pm_studio::studio::project(&root)?);
        }
        [command, flag, input] if command == "workbench-data" && flag == "--input" => {
            let arguments: serde_json::Value = serde_json::from_str(&read_argument(input)?)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&api::execute(&root, "workbench_home", arguments)?)?
            );
        }
        [command, tool, flag, input] if command == "workbench-action" && flag == "--input" => {
            if !tool.starts_with("workbench_") {
                return Err(usage());
            }
            let arguments: serde_json::Value = serde_json::from_str(&read_argument(input)?)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&observability::execute(
                    &root,
                    tool,
                    arguments,
                    Invocation {
                        transport: "cli",
                        client: None,
                        request_id: None,
                    }
                )?)?
            );
        }
        [command, flag, input] if command == "studio-doc-read" && flag == "--input" => {
            let arguments: serde_json::Value = serde_json::from_str(&read_argument(input)?)?;
            let input: pm_studio::doc::DocReadInput = serde_json::from_value(arguments)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&pm_studio::doc::doc_read(&root, &input)?)?
            );
        }
        [command, flag, input] if command == "doc-edit-ui" && flag == "--input" => {
            let arguments: serde_json::Value = serde_json::from_str(&read_argument(input)?)?;
            let input: pm_studio::doc::DocEditInput = serde_json::from_value(arguments)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&pm_studio::doc::doc_edit_ui(&root, &input)?)?
            );
        }
        [command, flag, input] if command == "studio-record-decide" && flag == "--input" => {
            let arguments: serde_json::Value = serde_json::from_str(&read_argument(input)?)?;
            let id = arguments["id"].as_str().ok_or_else(usage)?;
            let decision = arguments["decision"].as_str().ok_or_else(usage)?;
            let rationale = arguments["rationale"].as_str();
            println!(
                "{}",
                serde_json::to_string_pretty(&pm_studio::memory::record_decide(
                    &root, id, decision, rationale
                )?)?
            );
        }
        [command, flag, input] if command == "studio-retro-record" && flag == "--input" => {
            let arguments: serde_json::Value = serde_json::from_str(&read_argument(input)?)?;
            let title = arguments["title"].as_str().ok_or_else(usage)?;
            let body = arguments["body"].as_str().ok_or_else(usage)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&pm_studio::memory::retro_record(
                    &root, title, body
                )?)?
            );
        }
        [command, directory, flags @ ..] if command == "canvas" => {
            if flags.len() > 1
                || flags
                    .iter()
                    .any(|flag| !matches!(flag.as_str(), "--no-open" | "--feedback"))
            {
                return Err(usage());
            }
            return pm_studio::design::launch(&root, directory, flags);
        }
        [command, task_flag, task] if command == "diagnostics" && task_flag == "--task" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&observability::diagnostics_for(
                    &root,
                    DiagnosticsInput {
                        task_id: Some(task.clone()),
                        run_id: None
                    }
                )?)?
            );
        }
        [command, task_flag, task, run_flag, run]
            if command == "diagnostics" && task_flag == "--task" && run_flag == "--run" =>
        {
            println!(
                "{}",
                serde_json::to_string_pretty(&observability::diagnostics_for(
                    &root,
                    DiagnosticsInput {
                        task_id: Some(task.clone()),
                        run_id: Some(run.clone())
                    }
                )?)?
            );
        }
        [command] if command == "diagnostics" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&observability::diagnostics(&root)?)?
            );
        }
        [command, flag, input]
            if command == "observe-hook" && flag == "--input" && input == "-" =>
        {
            let input = serde_json::from_str(&read_input(std::io::stdin())?)?;
            println!("{}", observability::observe_hook(&root, input)?);
        }
        [command] if command == "tools" => {
            println!("{}", serde_json::to_string_pretty(&api::tools()?)?)
        }
        [command] if command == "serve" => pm_studio::mcp::serve(root).await.map_err(|error| {
            StudioError::new(
                "MCP_ERROR",
                error.to_string(),
                "检查 MCP 客户端握手与 stdio 配置",
            )
        })?,
        [command, tool, flag, input] if command == "call" && flag == "--input" => {
            let content = read_argument(input)?;
            let arguments = serde_json::from_str(&content)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&observability::execute(
                    &root,
                    tool,
                    arguments,
                    Invocation {
                        transport: "cli",
                        client: None,
                        request_id: None
                    }
                )?)?
            );
        }
        _ => return Err(usage()),
    }
    Ok(())
}

fn read_input(reader: impl Read) -> StudioResult<String> {
    let mut content = String::new();
    reader
        .take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut content)?;
    if content.len() > 8 * 1024 * 1024 {
        return Err(StudioError::new("SIZE_LIMIT", "输入超过 8 MiB", "拆分请求"));
    }
    Ok(content)
}

fn read_argument(input: &str) -> StudioResult<String> {
    if let Some(path) = input.strip_prefix('@') {
        read_input(std::fs::File::open(path)?)
    } else if input == "-" {
        read_input(std::io::stdin())
    } else {
        Ok(input.to_owned())
    }
}

fn usage() -> StudioError {
    StudioError::new(
        "CLI_USAGE",
        "命令参数无效",
        "运行 pm-studio --help 查看用法",
    )
}
