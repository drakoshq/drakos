use std::path::PathBuf;

use clap::{Parser, Subcommand};
use drakos_cli::path::{self, Action};
use drakos_platform::ipc::Endpoint;

#[derive(Parser)]
#[command(
    name = "drakos",
    version,
    about = "Secrets and passwords for developers."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show whether Drakos is running and the vault is locked.
    Status,
    /// Serve the Drakos MCP tools on stdin and stdout, for your AI agent.
    Mcp,
    /// Put the folder that holds drakos on your user PATH (Windows).
    Path {
        #[command(subcommand)]
        action: PathAction,
        /// The folder to use instead of the one that holds this drakos.
        #[arg(long, global = true)]
        dir: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum PathAction {
    /// Add the folder to your user PATH.
    Add,
    /// Remove the folder from your user PATH.
    Remove,
    /// Exit 0 if the folder is on your user PATH, 1 if not.
    Status,
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let cli = Cli::parse();
    if let Command::Mcp = cli.command {
        // stdout carries the protocol: nothing else may be printed.
        let code = match Endpoint::for_current_user() {
            Ok(endpoint) => i32::from(drakos_mcp::run_stdio(endpoint).await.is_err()),
            Err(_) => 1,
        };
        std::process::exit(code);
    }
    let (line, code) = match cli.command {
        Command::Status => match Endpoint::for_current_user() {
            Ok(endpoint) => drakos_cli::status::run(&endpoint).await,
            Err(_) => ("Couldn't reach Drakos.".to_string(), 1),
        },
        Command::Path { action, dir } => {
            let action = match action {
                PathAction::Add => Action::Add,
                PathAction::Remove => Action::Remove,
                PathAction::Status => Action::Status,
            };
            match dir.or_else(path::own_dir) {
                Some(dir) => path::run(action, &dir),
                None => ("Couldn't find the folder that holds drakos.".to_string(), 2),
            }
        }
        Command::Mcp => unreachable!("handled above"),
    };
    println!("{line}");
    std::process::exit(code);
}
