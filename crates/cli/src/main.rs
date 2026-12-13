use clap::{Parser, Subcommand};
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
        Command::Mcp => unreachable!("handled above"),
    };
    println!("{line}");
    std::process::exit(code);
}
