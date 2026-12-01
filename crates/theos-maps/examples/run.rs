//! The developer example (spec §5.15): runs recipes over a range of seeds.
//!
//! ```text
//! cargo run -p theos-maps --release --example run -- <recipe>… --seeds 1..8 --out <dir>
//!     [--recipes <dir>] [--from <package> --input <name>=<value>…] [--keep-going]
//! ```
//!
//! For each recipe and seed it writes the run's outputs and its `manifest.json` (canonical JSON)
//! into `<out>/<recipe>/s<seed>/`, and for each recipe a contact sheet of the seeds' sheet
//! renders (`truth` for terrain, `plan` for a settlement, `blueprint` for an interior, the first
//! of [`SHEET_RENDERS`] a run wrote) as `<out>/<recipe>/contact-sheet.png`. `--from` runs every
//! recipe as a child map of that parent package, with the inputs of `--input` (a settlement's
//! or an interior's `feature`, for one). On stdout it writes a Markdown table of the parity
//! metrics (and the settlement metrics) per seed, their medians and the number of seeds that
//! pass the recipe's constraints, then a table of each run's constraint results. `--seeds`
//! includes both ends; the runs go in `--jobs` threads, one world each.

use std::fs::File;
use std::io::{BufReader, Write};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
use clap::Parser;
use serde_json::Value;
use theos_maps::kernels::stats;
use theos_maps::metrics::PATHS as TERRAIN_PATHS;
use theos_maps::stages::settlement::metrics::PATHS as SETTLEMENT_PATHS;
use theos_maps::{
    CancelToken, Progress, RunManifest, RunOptions, RunRequest, describe, render, run,
};

/// The tiles in one row of a contact sheet.
const SHEET_COLUMNS: usize = 4;

/// The renders a contact sheet is made of, in order of preference: the first one a run wrote.
const SHEET_RENDERS: [&str; 3] = ["truth", "plan", "blueprint"];

/// The command line.
#[derive(Debug, Parser)]
#[command(about = "Runs recipes and writes each seed's outputs and a contact sheet")]
struct Args {
    /// The ids of the recipes to run.
    #[arg(required = true)]
    recipe: Vec<String>,
    /// The seeds, `first..last` with both ends included, or a single seed.
    #[arg(long, default_value = "1..8", value_parser = seeds)]
    seeds: RangeInclusive<u64>,
    /// The folder the outputs go to; created when missing.
    #[arg(long)]
    out: PathBuf,
    /// A folder of recipes that win over the built-in ones by id; may be given more than once.
    #[arg(long = "recipes", value_name = "DIR")]
    recipe_dirs: Vec<PathBuf>,
    /// How many runs go at once.
    #[arg(long, default_value_t = 4)]
    jobs: usize,
    /// A failed run is reported and left out instead of stopping the others.
    #[arg(long)]
    keep_going: bool,
    /// The parent package every run starts from (a child map).
    #[arg(long)]
    from: Option<PathBuf>,
    /// A recipe input as `<name>=<value>`; the value is a string. May be given more than once.
    #[arg(long = "input", value_name = "NAME=VALUE", value_parser = input)]
    inputs: Vec<(String, String)>,
}

/// Parses `<name>=<value>`.
fn input(text: &str) -> Result<(String, String), String> {
    let (name, value) = text
        .split_once('=')
        .ok_or_else(|| format!("`{text}` is not <name>=<value>"))?;
    if name.is_empty() {
        return Err(format!("`{text}` names no input"));
    }
    Ok((name.to_owned(), value.to_owned()))
}

/// Parses `first..last` (both included) or a single seed.
fn seeds(text: &str) -> Result<RangeInclusive<u64>, String> {
    let number = |s: &str| {
        s.trim()
            .parse::<u64>()
            .map_err(|e| format!("`{s}` is not a seed: {e}"))
    };
    let (first, last) = match text.split_once("..") {
        Some((first, last)) => (number(first)?, number(last)?),
        None => (number(text)?, number(text)?),
    };
    if first > last {
        return Err(format!("`{text}` holds no seed: {first} is above {last}"));
    }
    Ok(first..=last)
}

/// One finished run.
struct Done {
    /// The run's place in the list of runs: recipes in the order given, seeds ascending.
    job: usize,
    /// The recipe id.
    recipe: String,
    /// The seed.
    seed: u64,
    /// The folder of the run's outputs.
    dir: PathBuf,
    /// What `run` returned.
    manifest: RunManifest,
    /// The run summary, read back from the package.
    summary: Value,
}

/// Fails unless every recipe is one `describe` offers; a broken recipe file gives its error.
fn check_recipes(recipes: &[String], recipe_dirs: &[PathBuf]) -> Result<()> {
    let description = describe(recipe_dirs)?;
    for id in recipes {
        let problem = description
            .problems
            .iter()
            .find(|p| p.id.as_deref() == Some(id));
        if let Some(p) = problem {
            bail!("recipe `{id}` ({}): {}", p.file.display(), p.message);
        }
        if !description.recipes.iter().any(|r| r.id == *id) {
            bail!("unknown recipe `{id}`");
        }
    }
    Ok(())
}

/// The summary of a run, from the manifest inside its package.
fn read_summary(dir: &Path, manifest: &RunManifest) -> Result<Value> {
    let name = manifest
        .outputs
        .get("package")
        .context("the run wrote no package")?;
    let path = dir.join(name);
    let file = File::open(&path).with_context(|| format!("cannot open {}", path.display()))?;
    let package = theos_map_format::read(BufReader::new(file))
        .with_context(|| format!("cannot read {}", path.display()))?;
    Ok(package.manifest.summary)
}

/// Runs `recipe` with `seed` into `<out>/<recipe>/s<seed>/` and writes its `manifest.json`.
fn run_seed(job: usize, recipe: &str, seed: u64, args: &Args) -> Result<Done> {
    let dir = args.out.join(recipe).join(format!("s{seed}"));
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let request = RunRequest {
        recipe: recipe.to_owned(),
        seed,
        inputs: args
            .inputs
            .iter()
            .map(|(name, value)| (name.clone(), Value::String(value.clone())))
            .collect(),
        from: args.from.clone(),
        notes: Vec::new(),
        options: RunOptions::default(),
    };
    let started = Instant::now();
    let manifest = run(
        &request,
        &args.recipe_dirs,
        &dir,
        &mut |_: &Progress| {},
        &CancelToken::new(),
    )
    .with_context(|| format!("{recipe} seed {seed}"))?;
    let json = theos_map_format::json::to_canonical_vec(
        &theos_map_format::json::to_checked_value(&manifest)?,
    )?;
    let path = dir.join("manifest.json");
    std::fs::write(&path, json).with_context(|| format!("cannot write {}", path.display()))?;
    let summary = read_summary(&dir, &manifest)?;
    writeln!(
        std::io::stdout().lock(),
        "{recipe} s{seed}: done in {:.1} s",
        started.elapsed().as_secs_f64()
    )?;
    Ok(Done {
        job,
        recipe: recipe.to_owned(),
        seed,
        dir,
        manifest,
        summary,
    })
}

/// Runs every recipe and seed in `args.jobs` threads and returns the runs in job order. The
/// first error stops the threads from taking more runs, unless `--keep-going` is given.
fn run_all(args: &Args) -> Result<Vec<Done>> {
    let jobs: Vec<(&str, u64)> = args
        .recipe
        .iter()
        .flat_map(|r| args.seeds.clone().map(move |s| (r.as_str(), s)))
        .collect();
    let next = AtomicUsize::new(0);
    let threads = args.jobs.min(jobs.len()).max(1);
    let worker = || -> Result<Vec<Done>> {
        let mut done = Vec::new();
        loop {
            let job = next.fetch_add(1, Ordering::Relaxed);
            let Some(&(recipe, seed)) = jobs.get(job) else {
                return Ok(done);
            };
            match run_seed(job, recipe, seed, args) {
                Ok(d) => done.push(d),
                Err(e) if args.keep_going => {
                    writeln!(std::io::stdout().lock(), "{recipe} s{seed}: FAILED: {e:#}")?;
                }
                Err(e) => {
                    next.store(jobs.len(), Ordering::Relaxed);
                    return Err(e);
                }
            }
        }
    };
    let mut all = thread::scope(|scope| {
        let handles: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
        let mut all = Vec::new();
        for handle in handles {
            all.extend(handle.join().map_err(|_| anyhow!("a run panicked"))??);
        }
        Ok::<_, anyhow::Error>(all)
    })?;
    all.sort_by_key(|d| d.job);
    Ok(all)
}

/// The number at the dotted `path` of `summary`.
fn metric(summary: &Value, path: &str) -> Option<f64> {
    path.split('.')
        .try_fold(summary, |value, key| value.get(key))?
        .as_f64()
}

/// A table cell: the number to two decimals at most (the summary's own precision), or `-`
/// when the summary has none.
fn cell(value: Option<f64>) -> String {
    value.map_or_else(
        || "-".to_owned(),
        |v| ((v * 100.0).round() / 100.0).to_string(),
    )
}

/// The metric paths of the table: the terrain parity metrics and the settlement metrics that
/// at least one run reports, terrain's first.
fn table_paths(done: &[Done]) -> Vec<&'static str> {
    TERRAIN_PATHS
        .iter()
        .chain(SETTLEMENT_PATHS.iter())
        .copied()
        .filter(|p| done.iter().any(|d| metric(&d.summary, p).is_some()))
        .collect()
}

/// Writes the Markdown table: a row per run with the metrics of [`table_paths`] and `pass`,
/// then per recipe a row of the medians with the number of seeds that pass.
fn write_table(out: &mut impl Write, recipes: &[String], done: &[Done]) -> Result<()> {
    let paths = table_paths(done);
    let names: Vec<&str> = paths
        .iter()
        .map(|p| p.strip_prefix("stages.settlement_metrics.").unwrap_or(p))
        .collect();
    writeln!(out, "| recipe | seed | {} | pass |", names.join(" | "))?;
    writeln!(out, "|---|---|{}---|", "---|".repeat(paths.len()))?;
    for recipe in recipes {
        let runs: Vec<&Done> = done.iter().filter(|d| d.recipe == *recipe).collect();
        let mut passes = 0;
        for d in &runs {
            let pass = d.manifest.results.get("pass").and_then(Value::as_bool);
            passes += usize::from(pass == Some(true));
            let cells: Vec<String> = paths.iter().map(|p| cell(metric(&d.summary, p))).collect();
            let pass = pass.map_or_else(|| "-".to_owned(), |p| p.to_string());
            writeln!(
                out,
                "| {recipe} | {} | {} | {pass} |",
                d.seed,
                cells.join(" | ")
            )?;
        }
        let medians: Vec<String> = paths
            .iter()
            .map(|p| {
                let values: Vec<f64> = runs.iter().filter_map(|d| metric(&d.summary, p)).collect();
                cell(stats::median(&values).ok())
            })
            .collect();
        writeln!(
            out,
            "| {recipe} | median | {} | {passes} of {} |",
            medians.join(" | "),
            runs.len()
        )?;
    }
    Ok(())
}

/// The suffixes of the result keys that only restate a constraint's range or verdict.
const RANGE_SUFFIXES: [&str; 3] = ["_min", "_max", "_ok"];

/// Writes the constraint results of every run: a row per run, a column per constrained value of
/// the recipe's first run (`pass` last), `-` where a run has no such key, and the value marked
/// `(out)` where its `_ok` result is false.
fn write_results(out: &mut impl Write, recipes: &[String], done: &[Done]) -> Result<()> {
    for recipe in recipes {
        let runs: Vec<&Done> = done.iter().filter(|d| d.recipe == *recipe).collect();
        let Some(first) = runs.first() else {
            continue;
        };
        let mut keys: Vec<&str> = first
            .manifest
            .results
            .keys()
            .map(String::as_str)
            .filter(|k| *k != "pass" && !RANGE_SUFFIXES.iter().any(|s| k.ends_with(s)))
            .collect();
        keys.push("pass");
        writeln!(out, "| recipe | seed | {} |", keys.join(" | "))?;
        writeln!(out, "|---|---|{}", "---|".repeat(keys.len()))?;
        for d in runs {
            let cells: Vec<String> = keys
                .iter()
                .map(|k| {
                    let value = match d.manifest.results.get(*k) {
                        Some(Value::Number(n)) => cell(n.as_f64()),
                        Some(v) => v.to_string(),
                        None => "-".to_owned(),
                    };
                    let ok = d.manifest.results.get(&format!("{k}_ok"));
                    if ok == Some(&Value::Bool(false)) {
                        format!("{value} (out)")
                    } else {
                        value
                    }
                })
                .collect();
            writeln!(out, "| {recipe} | {} | {} |", d.seed, cells.join(" | "))?;
        }
        writeln!(out)?;
    }
    Ok(())
}

/// Writes `<out>/<recipe>/contact-sheet.png` from the sheet render (see [`SHEET_RENDERS`]) of
/// every seed of each recipe and names each sheet on `out`.
fn write_sheets(out: &mut impl Write, args: &Args, done: &[Done]) -> Result<()> {
    for recipe in &args.recipe {
        let tiles = done
            .iter()
            .filter(|d| d.recipe == *recipe)
            .map(|d| {
                let render = SHEET_RENDERS
                    .iter()
                    .find_map(|name| d.manifest.outputs.get(*name))
                    .with_context(|| {
                        format!(
                            "{recipe} seed {}: the run wrote none of the renders {SHEET_RENDERS:?}",
                            d.seed
                        )
                    })?;
                Ok((format!("{recipe} s{}", d.seed), d.dir.join(render)))
            })
            .collect::<Result<Vec<_>>>()?;
        if tiles.is_empty() {
            continue;
        }
        let path = args.out.join(recipe).join("contact-sheet.png");
        render::contact_sheet(&tiles, SHEET_COLUMNS.min(tiles.len()), &path)
            .with_context(|| format!("cannot write {}", path.display()))?;
        writeln!(out, "contact sheet: {}", path.display())?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let args = Args::parse();
    let started = Instant::now();
    check_recipes(&args.recipe, &args.recipe_dirs)?;
    let done = run_all(&args)?;
    let mut out = std::io::stdout().lock();
    writeln!(out)?;
    write_table(&mut out, &args.recipe, &done)?;
    writeln!(out)?;
    write_results(&mut out, &args.recipe, &done)?;
    write_sheets(&mut out, &args, &done)?;
    writeln!(
        out,
        "{} runs in {:.1} s",
        done.len(),
        started.elapsed().as_secs_f64()
    )?;
    Ok(())
}
