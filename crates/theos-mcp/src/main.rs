//! The MCP server over stdio.
//!
//! `theos-mcp [--project <folder>]` serves the read tools of the content project to an MCP
//! client over stdin and stdout. stdout carries only the protocol; logs go to stderr, filtered
//! by `THEOS_LOG` (default `warn`).

mod agent;
mod prompts;
mod server;
mod state;
mod tools;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::LazyLock;
use std::time::Duration;

use clap::Parser;
use rmcp::ServiceExt;
use rmcp::service::ServerInitializeError;
use rmcp::transport::stdio;
use tracing_subscriber::EnvFilter;

use crate::server::Server;
use crate::state::{Locator, State};

/// How long the end of the server waits for its cancelled run to stop.
const RUN_STOP_WAIT: Duration = Duration::from_secs(15);

/// The text of `--version` after the binary's name: version, commit, schema version and
/// generator protocol.
static LONG_VERSION: LazyLock<String> = LazyLock::new(|| {
    theos_studio::build_info("theos-mcp", env!("CARGO_PKG_VERSION"), env!("THEOS_COMMIT"))
        .long_version()
});

/// The read tools of a Theos content project, as an MCP server over stdio.
#[derive(Parser)]
#[command(version, long_version = LONG_VERSION.as_str(), about)]
struct Args {
    /// The project folder. It must hold `theos.toml` and is never searched upward. Without it,
    /// the nearest folder at or above the current one that holds `theos.toml` is used.
    #[arg(long)]
    project: Option<PathBuf>,
}

/// Sends the logs to stderr, filtered by `THEOS_LOG`.
fn init_logging() {
    let filter = EnvFilter::try_from_env("THEOS_LOG").unwrap_or_else(|_| EnvFilter::new("warn"));
    // Only one subscriber can be installed; if one exists already, it stays.
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init()
        .ok();
}

/// Serves until the client closes stdin. A client that closes stdin before it said anything
/// is a normal end, not a failure.
async fn serve(locator: Locator) -> anyhow::Result<()> {
    let server = Server::new(State::new(locator));
    let service = match server.clone().serve(stdio()).await {
        Ok(service) => service,
        Err(ServerInitializeError::ConnectionClosed(_)) => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let waited = service.waiting().await;
    // Stdin is closed: the agent's run ends with its server (P09 ruling 6). A process generator
    // runs in a process group of its own and would outlive the server otherwise.
    let run = server
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take_run();
    if let Some(run) = run {
        stop_run(run);
    }
    // The session closes before the process exits. A failure is logged only.
    server
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .agent()
        .end(false);
    waited?;
    Ok(())
}

/// Cancels `run` and waits up to [`RUN_STOP_WAIT`] for its seeds to stop; a run that takes longer
/// is left with a warning. The wait runs on a thread of its own, so the process can exit after
/// the bound even when a seed never stops; nothing else runs on the runtime by now.
fn stop_run(run: theos_studio::generate::run::RunHandle) {
    let id = run.id().to_owned();
    run.cancel();
    let (stopped, waiting) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("theos-mcp-stop-run".to_owned())
        .spawn(move || {
            let _ = run.wait();
            // The receiver is gone when the bound passed first.
            stopped.send(()).ok();
        });
    if let Err(error) = spawned {
        tracing::warn!(run = %id, %error, "cannot wait for the cancelled run");
        return;
    }
    if waiting.recv_timeout(RUN_STOP_WAIT).is_err() {
        tracing::warn!(run = %id, "the cancelled run did not stop in time");
    }
}

/// Builds the runtime and serves on it.
fn run(locator: Locator) -> anyhow::Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(serve(locator))
}

fn main() -> ExitCode {
    let args = Args::parse();
    init_logging();
    let result = match args.project {
        Some(folder) => Ok(Locator::Given(folder)),
        None => std::env::current_dir().map(Locator::Search),
    }
    .map_err(anyhow::Error::from)
    .and_then(run);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("theos-mcp stopped: {error:#}");
            ExitCode::from(2)
        }
    }
}
