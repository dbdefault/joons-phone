use std::process::ExitCode;

use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

use joons_phone::mcp::serve_stdio;
use joons_phone::tools;
use joons_phone::{MODULE, REVISION};

#[derive(Parser)]
#[command(name = "joons-phone", version = REVISION, about = MODULE)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the pure programs exposed as tools.
    List,
    /// Run one tool (pure program) with arguments after --.
    Run {
        tool: String,
        #[arg(long)]
        confirm: bool,
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// Run the MCP server over stdio.
    Serve,
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

#[tokio::main]
async fn main() -> ExitCode {
    init_tracing();
    let cli = Cli::parse();
    let result = match cli.command {
        Command::List => Ok(serde_json::json!({
            "host": tools::host_info(),
            "tools": tools::PROGRAMS.iter().map(|p| serde_json::json!({
                "tool": p.tool, "program": p.name, "command": p.command,
                "read_only": p.read_only, "description": p.description,
            })).collect::<Vec<_>>()
        })),
        Command::Run {
            tool,
            confirm,
            args,
        } => tools::run(&tool, &args, confirm).await,
        Command::Serve => {
            return match serve_stdio().await {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("error: mcp server error: {e}");
                    ExitCode::FAILURE
                }
            };
        }
    };
    match result {
        Ok(value) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&value).unwrap_or_default()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
