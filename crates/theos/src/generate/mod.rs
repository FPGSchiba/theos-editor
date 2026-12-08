//! `theos gen list | describe | run` (P09 §5.11): the generators of a project and runs of them
//! into a folder. It never writes records or the binaries folder.
//!
//! - `seeds`: `--seeds`.
//! - `show`: `list` and `describe`.
//! - `run`: `run`.
//! - `sheet`: the contact sheet of a run.

mod run;
mod seeds;
mod sheet;
mod show;

use std::io::Write;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use serde_json::Value;

use crate::{Exit, output};

/// What `theos gen` does.
#[derive(Subcommand)]
pub(crate) enum Action {
    /// List the generators of the project.
    List,
    /// Print one generator with its recipes and inputs.
    Describe {
        /// The generator id.
        generator: String,
    },
    /// Run a recipe over seeds into a folder; exit 1 when a seed failed, 130 on Ctrl+C.
    Run {
        /// The generator id.
        generator: String,
        /// The recipe id.
        recipe: String,
        /// The seeds: `1-4`, `1,5,9` or `1-3,8`.
        #[arg(long, value_parser = seeds::seed_list)]
        seeds: seeds::Seeds,
        /// The run folder; it must not exist or be empty.
        #[arg(long)]
        out: PathBuf,
        /// A recipe file for a built-in generator; it wins over a recipe with the same id.
        #[arg(long)]
        recipe_file: Option<PathBuf>,
        /// An input as `key=value`; the value is JSON when it parses, else text.
        #[arg(long = "input", value_parser = run::input)]
        inputs: Vec<(String, Value)>,
        /// A file to start from.
        #[arg(long)]
        from: Option<PathBuf>,
    },
}

/// Runs `action` on the project and prints its result.
///
/// # Errors
/// Fails when there is no project, or the request is refused.
pub(crate) fn run(
    action: Action,
    project: Option<&Path>,
    json: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> anyhow::Result<Exit> {
    match action {
        Action::List => {
            show::list(&output::workspace(project)?, json, out)?;
            Ok(Exit::Ok)
        }
        Action::Describe { generator } => {
            show::describe(&output::workspace(project)?, &generator, json, out)?;
            Ok(Exit::Ok)
        }
        Action::Run {
            generator,
            recipe,
            seeds,
            out: folder,
            recipe_file,
            inputs,
            from,
        } => run::run(
            run::Options {
                generator,
                recipe,
                seeds: seeds.0,
                inputs: inputs.into_iter().collect(),
                recipe_file,
                from,
                out: folder,
                project: project.map(Path::to_path_buf),
                json,
            },
            out,
            err,
        ),
    }
}
