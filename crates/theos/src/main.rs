//! The `theos` command line: `check`, `ledger`, `schema`, `formalism`, `new`, `review`, `session`,
//! `gen` and `hook install`.
//!
//! The binary only parses arguments, calls `theos-studio` and prints. A finding is one line,
//! `path:line:column: severity rule: message` (`path: severity rule: message` when it has no
//! position), which P49's problem matcher reads. Exit codes: 0 when the
//! command ran without error findings, 1 when `check` found errors, 2 when it could not run or
//! `new` refused, 3 when `review approve` waits for uncommitted edits; `gen run` also exits 1 when a
//! seed failed and 130 on Ctrl+C.

mod check;
mod diff_text;
mod formalism;
mod generate;
mod hook;
mod ledger;
mod new;
mod output;
mod review;
mod schema;
mod session;
mod word_lines;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::LazyLock;

use clap::{Parser, Subcommand};
use theos_studio::report;

/// The text of `--version` after the binary's name: version, commit, schema version and
/// generator protocol.
static LONG_VERSION: LazyLock<String> = LazyLock::new(|| {
    theos_studio::build_info("theos", env!("CARGO_PKG_VERSION"), env!("THEOS_COMMIT"))
        .long_version()
});

/// The `theos` command line.
#[derive(Parser)]
#[command(version, long_version = LONG_VERSION.as_str(), about)]
struct Cli {
    /// Print one JSON document on stdout instead of text.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

/// A command of the binary.
#[derive(Subcommand)]
enum Command {
    /// Check the project and print its findings; exit 1 when there is an error.
    Check {
        /// The project folder; the project above the current folder by default.
        folder: Option<PathBuf>,
        /// Check what git would commit (the index) instead of the working tree.
        #[arg(long)]
        staged: bool,
        /// The folder of the binaries to check; the user settings name it by default.
        #[arg(long, conflicts_with = "staged")]
        binaries: Option<PathBuf>,
    },
    /// Print the reveal ledger of every truth.
    Ledger {
        /// The project folder; the project above the current folder by default.
        folder: Option<PathBuf>,
    },
    /// Print every kind and rule, or the fields and body of one kind.
    Schema {
        /// The kind to describe; every kind and rule by default.
        kind: Option<String>,
        /// The project whose configured severities to show; the one above the current folder
        /// by default.
        #[arg(long)]
        project: Option<PathBuf>,
    },
    /// Regenerate the Shared Formalism mirror and print each path written.
    Formalism {
        /// The project folder; the project above the current folder by default.
        folder: Option<PathBuf>,
    },
    /// Make a record of a kind from its template; exit 2 when it would introduce an error.
    New {
        /// The kind of the record.
        kind: String,
        /// The id; the next number of a numbered kind by default.
        id: Option<String>,
        /// The title of the record.
        #[arg(long)]
        title: Option<String>,
        /// A field to set, as `field=value`; a list is written `[a, b]`.
        #[arg(long = "set", value_parser = new::field_value)]
        set: Vec<(String, String)>,
        /// The project folder; the project above the current folder by default.
        #[arg(long)]
        project: Option<PathBuf>,
    },
    /// Review the proposals of agent sessions.
    Review {
        #[command(subcommand)]
        action: review::Action,
        /// The project folder; the project above the current folder by default.
        #[arg(long, global = true)]
        project: Option<PathBuf>,
    },
    /// List, pause, resume or close agent sessions.
    Session {
        #[command(subcommand)]
        action: session::Action,
        /// The project folder; the project above the current folder by default.
        #[arg(long, global = true)]
        project: Option<PathBuf>,
    },
    /// List, describe or run the generators of the project.
    Gen {
        #[command(subcommand)]
        action: generate::Action,
        /// The project folder; the project above the current folder by default.
        #[arg(long, global = true)]
        project: Option<PathBuf>,
    },
    /// Install or manage git's hooks for the project.
    Hook {
        #[command(subcommand)]
        action: HookAction,
    },
}

/// What `theos hook` does.
#[derive(Subcommand)]
enum HookAction {
    /// Write git's pre-commit and pre-merge-commit hooks, which run `theos check --staged` on the
    /// project.
    Install {
        /// The project folder; the project above the current folder by default.
        folder: Option<PathBuf>,
        /// Keep a hook that is not ours as `<hook>.before-theos` and install ours.
        #[arg(long)]
        force: bool,
    },
}

/// How a command ended.
enum Exit {
    /// It ran and found no error.
    Ok,
    /// `check` ran and found at least one error.
    Errors,
    /// It could not run.
    Refused,
    /// `review approve` waits for the human's uncommitted edits.
    Waiting,
    /// `gen run` was cancelled by Ctrl+C.
    Interrupted,
}

impl From<Exit> for ExitCode {
    fn from(exit: Exit) -> ExitCode {
        match exit {
            Exit::Ok => ExitCode::SUCCESS,
            Exit::Errors => ExitCode::from(1),
            Exit::Refused => ExitCode::from(2),
            Exit::Waiting => ExitCode::from(3),
            Exit::Interrupted => ExitCode::from(130),
        }
    }
}

/// Runs the command, writing results to `out` and notes to `err`.
fn run(cli: Cli, out: &mut impl Write, err: &mut impl Write) -> anyhow::Result<Exit> {
    let json = cli.json;
    match cli.command {
        Command::Check {
            folder,
            staged,
            binaries,
        } => check::run(
            check::Options {
                folder,
                staged,
                binaries,
                json,
            },
            out,
            err,
        ),
        Command::Ledger { folder } => {
            ledger::run(folder.as_deref(), json, out, err).map(|()| Exit::Ok)
        }
        Command::Schema { kind, project } => {
            schema::run(kind.as_deref(), project.as_deref(), json, out).map(|()| Exit::Ok)
        }
        Command::Formalism { folder } => {
            formalism::run(folder.as_deref(), json, out).map(|()| Exit::Ok)
        }
        Command::New {
            kind,
            id,
            title,
            set,
            project,
        } => new::run(
            &new::Options {
                kind,
                id,
                title,
                set,
                project,
                json,
            },
            out,
            err,
        ),
        Command::Review { action, project } => {
            review::run(action, project.as_deref(), json, out, err)
        }
        Command::Session { action, project } => {
            session::run(action, project.as_deref(), json, out, err)
        }
        Command::Gen { action, project } => {
            generate::run(action, project.as_deref(), json, out, err)
        }
        Command::Hook {
            action: HookAction::Install { folder, force },
        } => hook::run(folder.as_deref(), force, json, out),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let mut stdout = std::io::stdout().lock();
    let mut stderr = std::io::stderr().lock();
    match run(cli, &mut stdout, &mut stderr) {
        Ok(exit) => exit.into(),
        Err(error) => {
            let _ = writeln!(stderr, "error: {}", report(error.as_ref()));
            Exit::Refused.into()
        }
    }
}
