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
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let cli = Cli::parse();
    let (line, code) = match cli.command {
        Command::Status => match Endpoint::for_current_user() {
            Ok(endpoint) => drakos_cli::status::run(&endpoint).await,
            Err(_) => ("Couldn't reach Drakos.".to_string(), 1),
        },
    };
    println!("{line}");
    std::process::exit(code);
}
