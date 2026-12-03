use pm_studio::{
    api,
    contracts::{StudioError, StudioResult},
};
use std::{io::Read, path::PathBuf};

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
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
            "PM Studio 2.0\n\npm-studio [--root PATH] tools\npm-studio [--root PATH] call TOOL --input JSON|@FILE|-\npm-studio [--root PATH] serve\npm-studio --version\n\n未指定 --root 时使用当前目录。JSON 输出供脚本与 Agent 调用。输入 - 从 stdin 读取。工具 schema 可通过 tools 查看。"
        );
        return Ok(());
    }
    if args == ["--version"] {
        println!("pm-studio {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let root = if args.first().is_some_and(|arg| arg == "--root") {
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
            let content = if let Some(path) = input.strip_prefix('@') {
                read_input(std::fs::File::open(path)?)?
            } else if input == "-" {
                read_input(std::io::stdin())?
            } else {
                input.clone()
            };
            let arguments = serde_json::from_str(&content)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&api::execute(&root, tool, arguments)?)?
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

fn usage() -> StudioError {
    StudioError::new(
        "CLI_USAGE",
        "命令参数无效",
        "运行 pm-studio --help 查看用法",
    )
}
