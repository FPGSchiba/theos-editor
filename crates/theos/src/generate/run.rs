//! `theos gen run`: a run of one generator and recipe over seeds into `--out`.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, bail};
use serde_json::{Map, Value};
use theos_studio::generate::Registry;
use theos_studio::generate::request::{RunRequest, prepare_with};
use theos_studio::generate::run::{Owner, RunFile, RunFolder, RunHandle, SeedState, start};

use super::sheet;
use crate::{Exit, output};

/// How often the run is looked at for progress lines and Ctrl+C.
const POLL: Duration = Duration::from_millis(100);

/// What `theos gen run` was asked.
pub(crate) struct Options {
    /// The generator id.
    pub generator: String,
    /// The recipe id.
    pub recipe: String,
    /// The seeds.
    pub seeds: Vec<u64>,
    /// The inputs as given.
    pub inputs: Map<String, Value>,
    /// A recipe file for a built-in generator.
    pub recipe_file: Option<PathBuf>,
    /// The file to start from.
    pub from: Option<PathBuf>,
    /// The run folder.
    pub out: PathBuf,
    /// The project folder.
    pub project: Option<PathBuf>,
    /// Print `run.json`.
    pub json: bool,
}

/// `key=value` of `--input`: the value is JSON when it parses, else text.
pub(crate) fn input(text: &str) -> Result<(String, Value), String> {
    let (key, value) = text
        .split_once('=')
        .filter(|(key, _)| !key.is_empty())
        .ok_or_else(|| format!("`{text}` is not `key=value`"))?;
    let value = serde_json::from_str(value).unwrap_or_else(|_| Value::String(value.to_owned()));
    Ok((key.to_owned(), value))
}

/// Runs the request, printing progress to `err` and the result to `out`.
///
/// # Errors
/// The run is refused (exit 2): `--out` is in use, a bad request, an unusable option.
pub(crate) fn run(
    options: Options,
    out: &mut impl Write,
    err: &mut impl Write,
) -> anyhow::Result<Exit> {
    check_out(&options.out)?;
    if let Some(from) = options.from.as_ref().filter(|from| !from.is_file()) {
        bail!("--from {} is not a file", from.display());
    }
    let workspace = output::workspace(options.project.as_deref())?;
    // Kept until the run ends: the registry reads its recipes from this folder.
    let recipes = tempfile::tempdir().context("cannot make a temporary folder")?;
    let registry = match &options.recipe_file {
        Some(file) => {
            let folder = copy_recipe(file, recipes.path())?;
            let registry = Registry::for_workspace_with(&workspace, &[folder])?;
            if registry.adapter(&options.generator) != Some("builtin") {
                bail!("--recipe-file needs a built-in generator: the protocol has no recipe files");
            }
            registry
        }
        None => Registry::for_workspace(&workspace)?,
    };
    let request = RunRequest {
        generator: options.generator,
        recipe: options.recipe,
        seeds: options.seeds,
        inputs: options.inputs,
        parent: None,
        from: None,
    };
    let prepared = prepare_with(
        &registry,
        &workspace,
        None,
        &request,
        options.from.as_deref(),
    )?;
    let interrupted = interrupt_flag(err);
    let handle = start(
        &registry,
        prepared,
        Owner::Cli,
        RunFolder::At(options.out.clone()),
    )?;
    let run = follow(handle, &interrupted, err)?;
    if options.json {
        output::json(out, &run)?;
    } else {
        write!(out, "{}", table(&run)).context("cannot write the output")?;
    }
    // The seeds are done whatever the sheet does: a failure is only a warning.
    match sheet::write(&run, &options.out) {
        Ok(Some(_)) => {}
        Ok(None) => writeln!(err, "no seed has a PNG output: no contact sheet")?,
        Err(error) => writeln!(err, "warning: no contact sheet: {error:#}")?,
    }
    Ok(if interrupted.load(Ordering::SeqCst) {
        Exit::Interrupted
    } else if run.seeds.iter().all(|seed| seed.state == SeedState::Done) {
        Exit::Ok
    } else {
        Exit::Errors
    })
}

/// `out` must not exist or be an empty folder.
fn check_out(out: &Path) -> anyhow::Result<()> {
    if !out.exists() {
        return Ok(());
    }
    let empty = out.is_dir()
        && std::fs::read_dir(out)
            .with_context(|| format!("cannot read {}", out.display()))?
            .next()
            .is_none();
    if empty {
        Ok(())
    } else {
        bail!("--out {} exists and is not an empty folder", out.display())
    }
}

/// Copies the recipe file into `folder`, which becomes a recipe folder of the registry.
fn copy_recipe(file: &Path, folder: &Path) -> anyhow::Result<PathBuf> {
    let name = file
        .file_name()
        .with_context(|| format!("--recipe-file {} is not a file", file.display()))?;
    std::fs::copy(file, folder.join(name))
        .with_context(|| format!("cannot read the recipe file {}", file.display()))?;
    Ok(folder.to_path_buf())
}

/// A flag Ctrl+C sets.
fn interrupt_flag(err: &mut impl Write) -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    let handler = Arc::clone(&flag);
    if let Err(error) = ctrlc::set_handler(move || handler.store(true, Ordering::SeqCst)) {
        // Only a note: the run itself is fine without the handler.
        let _ = writeln!(err, "warning: Ctrl+C will not cancel the run: {error}");
    }
    flag
}

/// Prints one progress line per change until every seed has ended; cancels the run once when
/// `interrupted` is set. The run as it ended.
fn follow(
    handle: RunHandle,
    interrupted: &AtomicBool,
    err: &mut impl Write,
) -> anyhow::Result<RunFile> {
    let mut shown: BTreeMap<u64, String> = BTreeMap::new();
    let mut cancelled = false;
    loop {
        let run = handle.snapshot();
        for seed in &run.seeds {
            let mut line = state_word(seed.state);
            if let Some(progress) = &seed.progress {
                line = format!(
                    "{line} {} {}/{}",
                    progress.stage, progress.done, progress.total
                );
            }
            if shown.get(&seed.seed) != Some(&line) {
                writeln!(err, "s{}: {line}", seed.seed)?;
                shown.insert(seed.seed, line);
            }
        }
        if !run.seeds.iter().any(|seed| seed.state.is_open()) {
            return Ok(handle.wait());
        }
        if !cancelled && interrupted.load(Ordering::SeqCst) {
            writeln!(err, "cancelling")?;
            handle.cancel();
            cancelled = true;
        }
        std::thread::sleep(POLL);
    }
}

fn state_word(state: SeedState) -> String {
    serde_json::to_value(state)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The results table: a line per seed.
fn table(run: &RunFile) -> String {
    let rows: Vec<Vec<String>> = run
        .seeds
        .iter()
        .map(|seed| {
            let results = if seed.results.is_empty() {
                String::new()
            } else {
                Value::Object(seed.results.clone()).to_string()
            };
            vec![
                format!("s{}", seed.seed),
                state_word(seed.state),
                results,
                seed.message.clone().unwrap_or_default(),
            ]
        })
        .collect();
    output::columns(&rows)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::input;

    #[test]
    fn input_is_json_when_it_parses() {
        assert_eq!(input("n=3"), Ok(("n".to_owned(), json!(3))));
        assert_eq!(input("b=true"), Ok(("b".to_owned(), json!(true))));
        assert_eq!(input("s=autumn"), Ok(("s".to_owned(), json!("autumn"))));
        assert_eq!(input("s=\"x\""), Ok(("s".to_owned(), json!("x"))));
        assert!(input("novalue").is_err());
        assert!(input("=1").is_err());
    }
}
