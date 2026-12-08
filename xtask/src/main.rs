//! The `cargo xtask` command line: gate tooling (`docs/gate.md`).
//!
//! Every check is a subcommand named like the check. Exit code 0 means the check passed, 1 that
//! it found something, and 2 that it could not run.
//!
//! Adding a check is one arm in `run`: call the check's `run(root, ci, out)`, which gathers its
//! own inputs and returns a verdict, and let `report::emit` write it. Also add it to
//! `gate::run_check`, which the compiler asks for. `gate` is the one subcommand with many
//! verdicts: `gate::run` (like `gate::run_pr` for `pr`) writes its own table, so its arm does not
//! go through `report::emit`; under GitHub Actions it hands all verdicts to `report::publish`
//! (annotations and the step summary) instead.

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use xtask::branch::Phase;
use xtask::caches;
use xtask::checks::{
    ac_trace, approval,
    cargo_cmds::{self, Packages},
    commit_msg, coverage, engine_free, lints, pr_body, pr_title, slow, ui,
};
use xtask::gate;
use xtask::git::Git;
use xtask::github::gh_cli::GhCli;
use xtask::github::settings;
use xtask::verdict::{Check, Verdict};
use xtask::view::Shared;
use xtask::{Error, ci, needs, platforms, release, report, tools, watch};

/// Gate tooling for the theos-editor workspace (`docs/gate.md`).
#[derive(Parser)]
#[command(name = "xtask")]
struct Cli {
    /// The repository root. Defaults to the workspace this xtask was built from.
    #[arg(long, global = true, value_name = "DIR")]
    root: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check that the installed tools have the versions pinned in `gate/tools.toml`.
    Tools {
        /// Install the pinned tools that are missing or at another version (takes minutes and
        /// needs the network), then check them.
        #[arg(long, conflicts_with = "print_install_spec")]
        install: bool,
        /// Print the pins as `name@version,…`, the form the setup action takes, and nothing
        /// else.
        #[arg(long)]
        print_install_spec: bool,
        /// The table of `gate/tools.toml` whose pins `--print-install-spec` prints: `tools`, the
        /// tools of the gate, or `release`, the release tools.
        #[arg(long, requires = "print_install_spec", default_value = "tools", value_parser = ["tools", "release"])]
        table: String,
        /// Print only the pin of this tool of the table, such as `cargo-nextest` or, with
        /// `--table release`, `git-cliff`.
        #[arg(long, requires = "print_install_spec")]
        tool: Option<String>,
    },
    /// Check the formatting of every crate.
    Fmt,
    /// Run clippy on every crate with warnings denied.
    Clippy,
    /// Run the tests and the doc tests of every crate, without the slow tests.
    Test,
    /// Run the slow tests of every crate: the tests with a name segment that starts with `slow_`.
    ///
    /// On a pull request under GitHub Actions they run only when the pull request changes a crate
    /// with slow tests, a crate it depends on, or the toolchain, cargo configuration or nextest
    /// profiles; or when the build part of the root `Cargo.toml` or the build graph of a crate
    /// with slow tests changes. Otherwise the check is reported as not needed, with the reason. Run
    /// as this subcommand anywhere else they always run; `cargo xtask gate` can still report them
    /// as not needed for a change that touches no code (`docs/gate.md` §1).
    SlowTests {
        /// A job of the slow-test workflow (CI only); without one the slow tests run here.
        #[command(subcommand)]
        job: Option<SlowJob>,
    },
    /// Build the documentation of every crate with warnings denied.
    Docs,
    /// Check licences, advisories, bans and sources.
    Deny,
    /// Check that no engine crate is a dependency without the feature `engine`.
    EngineFree,
    /// Measure line coverage per crate and compare it with the floors and the baseline.
    ///
    /// The baseline is the merge base of `HEAD` and the base revision, measured in a temporary
    /// work tree and cached in `target/xtask/coverage/cache`. Under GitHub Actions a push to
    /// `main` also stores its own result there.
    Coverage {
        /// The revision to compare with. Default: the base commit of the pull request under
        /// GitHub Actions, else `origin/main`.
        #[arg(long, value_name = "REV")]
        base: Option<String>,
    },
    /// Check the lint list, the tool configuration and the attributes in the sources.
    Lints,
    /// Check that every acceptance criterion of the phase has a tagged test, and that every tag
    /// names a criterion.
    ///
    /// The phase is the one of the branch: the head branch of the pull request under GitHub
    /// Actions, else the branch that is checked out. Only `phase/PNN-…` has a phase; elsewhere
    /// only the rules for tags are checked.
    AcTrace {
        /// The phase to check, instead of the phase of the branch.
        #[arg(long, value_name = "PNN")]
        phase: Option<Phase>,
    },
    /// Check `editor-ui/`: install, svelte-check, eslint, vitest and playwright (not needed
    /// without `editor-ui/package.json`, nor for a change that touches no code, as for `gate`).
    Ui,
    /// Say whether a run needs any of the checks: `true` or `false`.
    ///
    /// Decides as `gate` does (`docs/gate.md` §1, pull requests that change no code), so CI can
    /// skip installing what a check needs when the check is not needed. `ui` is also not needed
    /// without `editor-ui/package.json`. Under GitHub Actions the answer is also appended to
    /// the step outputs as `needed=true` or `needed=false`.
    Needs {
        /// Also require that `Cargo.lock` names this package: the answer is `false` when it does
        /// not. The Linux packages of the GUI use `webkit2gtk`.
        #[arg(long, value_name = "NAME")]
        requires_package: Option<String>,
        /// The checks to ask about, comma separated.
        #[arg(required = true, value_delimiter = ',', value_parser = gate::parse_selectable)]
        checks: Vec<Check>,
    },
    /// Pick the operating systems a `platforms` run tests and print them as a JSON matrix.
    ///
    /// Decided from the event: the schedule runs `windows` and `macos`, a manual run the ones it
    /// asks for, a label on a pull request the platform it names, and a push to a pull request
    /// `windows` and `macos` when the run's scope runs any of their checks. Under GitHub Actions
    /// the matrix is also appended to the step outputs as `matrix=[...]`. With `--all` the matrix
    /// lists every entry of the table, `linux` included, whatever the event is (the release's
    /// tests).
    ///
    /// With a job (CI only) it is one job of the per-OS workflow instead.
    Platforms {
        /// List every operating system instead of the event's selection.
        #[arg(long)]
        all: bool,
        /// Run every selected check of a job even for a change that touches only non-code paths
        /// (a release run).
        #[arg(long, global = true)]
        every: bool,
        /// A job of the per-OS workflow (CI only); without one the platforms are picked.
        #[command(subcommand)]
        job: Option<PlatformJob>,
    },
    /// Check that every commit of the branch is a Conventional Commit.
    ///
    /// Under GitHub Actions the commits and the branch come from the event. Any flag here
    /// replaces the event and takes the rest from git instead.
    CommitMsg {
        /// The commit before the first one to check. Default: the merge base of the head and
        /// `origin/main`.
        #[arg(long, value_name = "REV")]
        base: Option<String>,
        /// The last commit to check. Default: `HEAD`.
        #[arg(long, value_name = "REV")]
        head: Option<String>,
        /// The branch the commits are on, which decides whether `Phase:` is needed. Default:
        /// the branch that is checked out.
        #[arg(long, value_name = "NAME")]
        branch: Option<String>,
    },
    /// Check that the pull request title is a Conventional Commit that matches the branch.
    ///
    /// Under GitHub Actions the title and the branch come from the pull request event. A title
    /// only exists on a pull request, so anywhere else `--title` is needed; it replaces the event.
    PrTitle {
        /// The title to check.
        #[arg(long, value_name = "TEXT")]
        title: Option<String>,
        /// The branch the pull request is from, which decides how the title must end. Default:
        /// the branch that is checked out.
        #[arg(long, value_name = "NAME", requires = "title")]
        branch: Option<String>,
    },
    /// Check that the pull request description has every section of the template, filled.
    ///
    /// Under GitHub Actions the description comes from the pull request event. A description
    /// only exists on a pull request, so anywhere else `--body-file` is needed; it replaces the
    /// event.
    PrBody {
        /// A file with the description to check.
        #[arg(long, value_name = "PATH")]
        body_file: Option<PathBuf>,
    },
    /// Check that a pull request touching a protected path has the label `approved`, given for
    /// the content it has now.
    ///
    /// Only runs under GitHub Actions for a pull request, with `GH_TOKEN` and
    /// `GITHUB_REPOSITORY` set: it reads and changes the labels and comments of the pull request.
    /// Run from the base commit, it reads `gate/protected-paths.toml` there.
    Approval,
    /// Run every check that needs no pull request, in order, and print one verdict table.
    ///
    /// Runs `tools`, `fmt`, `lints`, `engine-free`, `commit-msg`, `clippy`, `docs`, `deny`,
    /// `test`, `coverage`, `slow-tests` and `ac-trace` with the same code as their subcommands
    /// (the CI jobs run this command too), and goes on after a check fails. Outside GitHub Actions
    /// the slow tests run whenever the change touches code, as on a push to `main`; on a pull
    /// request in CI `slow-tests` decides by its own rule. It leaves out `pr-title`, `pr-body` and
    /// `approval`. When a tool is not the pinned version, nothing but `tools` runs, because
    /// versions decide verdicts. Exit code 1 when any check failed.
    ///
    /// `--only` and `--skip` choose checks (`tools` is always the first check); when a pull
    /// request or the working tree changes only paths no check reads, every selected check but
    /// `commit-msg` is reported as not needed, except on a `phase/` branch and in a run that a
    /// label started (`docs/gate.md` §1 has the full rule).
    Gate {
        /// Run only these checks, comma separated.
        #[arg(long, value_delimiter = ',', value_parser = gate::parse_selectable, conflicts_with = "skip")]
        only: Vec<Check>,
        /// Run every check except these, comma separated.
        #[arg(long, value_delimiter = ',', value_parser = gate::parse_selectable)]
        skip: Vec<Check>,
        /// Run every selected check even when the change touches only non-code paths (a release
        /// run).
        #[arg(long)]
        every: bool,
    },
    /// Run `pr-title` and `pr-body` and print one table.
    Pr,
    /// Watch a pull request and print one line whenever its state changes, until it is merged or
    /// closed (`docs/specs/phases/P53-pr-watch.md`).
    ///
    /// Meant for Monitor: every line is flushed as it is written. Exit code 0 when the pull
    /// request ended, 1 when there is no pull request to watch (with `--after-merge`: also when
    /// the pull request is still open).
    PrWatch(PrWatchArgs),
    /// Delete the Actions caches of `main` that a newer save of the same job and OS replaced: of
    /// each family of keys the newest entry stays.
    ///
    /// Needs `actions: write`; `gh` takes its token from `GH_TOKEN`. Exit code 1 when a delete
    /// failed (the others still ran).
    PruneCaches {
        /// The repository as `owner/name`. Default: `GITHUB_REPOSITORY`, else the URL of the
        /// remote `origin`.
        #[arg(long, value_name = "OWNER/NAME")]
        repo: Option<String>,
    },
    /// Check or apply the repository settings: the rulesets, the merge settings and the labels
    /// kept in `gate/` (`docs/gate.md` §6).
    Github {
        /// The repository as `owner/name`. Default: `GITHUB_REPOSITORY`, else the URL of the
        /// remote `origin`.
        #[arg(long, global = true, value_name = "OWNER/NAME")]
        repo: Option<String>,
        #[command(subcommand)]
        action: GithubAction,
    },
    /// Check that a generator command follows the generator protocol (`docs/generators.md`): runs
    /// one recipe with seed 1 and prints one line per broken rule, then `pass` or `FAIL`.
    GeneratorCheck(GeneratorCheckArgs),
    /// The steps of the release workflow: `plan`, `notes`.
    Release {
        #[command(subcommand)]
        command: release::Command,
    },
}

/// The arguments of `generator-check`.
#[derive(Args)]
struct GeneratorCheckArgs {
    /// The recipe to run. Default: the first one that needs no input a person must give.
    #[arg(long)]
    recipe: Option<String>,
    /// Seconds after which the generator is stopped.
    #[arg(long, default_value_t = 120)]
    timeout: u64,
    /// The generator command, without `describe` or `run`.
    #[arg(last = true, required = true)]
    command: Vec<std::ffi::OsString>,
}

/// The arguments of `pr-watch`.
#[derive(Args)]
struct PrWatchArgs {
    /// The pull request. Default: the one of the branch that is checked out.
    pr: Option<u64>,
    /// Seconds between two polls (at least 10).
    #[arg(long, default_value_t = watch::DEFAULT_INTERVAL.as_secs(), value_parser = clap::value_parser!(u64).range(watch::MIN_INTERVAL.as_secs()..))]
    interval: u64,
    /// Watch the checks of a merged pull request until they finish.
    #[arg(long)]
    after_merge: bool,
}

/// The jobs of the slow-test workflow; each runs only under GitHub Actions.
#[derive(Subcommand, Clone, Copy)]
enum SlowJob {
    /// Decide whether the run needs the slow tests, compute their input hash and say whether to
    /// look up a cached pass. Appends `needed`, `reason`, `hash` and `lookup` to the step outputs.
    Plan,
    /// Build the members with slow tests into `target/slow-tests/slow.tar.zst`, list their slow
    /// tests into `target/slow-tests/expected.json` and append the shard `matrix` to the step
    /// outputs.
    Build,
    /// Run one entry of the shard matrix from the archive: the tests of `SHARD_FILTER`, in the
    /// partition `SHARD_PARTITION` when that is not empty (`SHARD_ARCHIVE` and `SHARD_PROFILE` name
    /// the archive and the profile). Fails when a test fails.
    Shard,
    /// The required check `slow-tests`: one verdict from the job results (`SLOW_*_RESULT`), the
    /// plan (`SLOW_NEEDED`, `SLOW_REASON`, `SLOW_HIT`, `SLOW_HASH`), the expected tests and every
    /// report under `target/slow-tests/reports/`. Appends the table of the slow tests to the job
    /// summary, writes the pass marker on a full pass and appends `store` to the step outputs.
    Verdict,
}

/// The jobs of the per-OS workflow; each runs only under GitHub Actions. The platform of the leg
/// comes from `PLATFORM` (JSON).
#[derive(Subcommand, Clone, Copy)]
enum PlatformJob {
    /// Build the tests into archives under `target/platform`, run the doc tests on that build
    /// (their outcome goes into the plan), write `expected.json`, copy this binary there and
    /// append the shard `matrix` to the step outputs.
    Build,
    /// Run one entry of the shard matrix (`SHARD_ARCHIVE`, `SHARD_PROFILE`, `SHARD_FILTER`,
    /// `SHARD_PARTITION`) from the archive. Fails when a test fails.
    Shard,
    /// One verdict for the leg from the job results (`BUILD_RESULT`, `SHARD_RESULT`,
    /// `CHECKS_RESULT`, `UI_RESULT`), the plan and the reports under
    /// `target/platform/reports/`. Appends `status=success|failure|none` to the step outputs.
    Verdict,
}

#[derive(Subcommand)]
enum GithubAction {
    /// Compare the repository on GitHub with `gate/ruleset-*.json` and `gate/repo-settings.toml`
    /// and report every difference.
    ///
    /// Only reads. `gh` takes its token from `GH_TOKEN`, or else uses the login it has stored.
    /// Settings that the token cannot read are reported as not checked.
    Check,
    /// Change the repository on GitHub to match `gate/ruleset-*.json` and
    /// `gate/repo-settings.toml`: create or replace both rulesets, patch the merge settings and
    /// set the labels.
    ///
    /// This changes security settings of the live repository. Run it only after Jann has agreed.
    Apply,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    init_logging();
    match run(&cli) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            // `{error}`, not `{error:#}`: the alternate form adds the chain of sources, and
            // `Error::Io` already has its source in its own message, so it would be said twice.
            // Nothing is lost, because no error here is wrapped by anyhow: `run` folds the
            // cause into the message where it adds context.
            // `write_error` marks every line, so no text of an error can start a workflow command.
            // If stderr is closed there is nobody left to tell.
            let _ = report::write_error(&mut std::io::stderr(), &error);
            ExitCode::from(2)
        }
    }
}

/// Runs a cargo check over the whole workspace: the standalone subcommands never narrow to the
/// gate package.
fn cargo_workspace(
    check: Check,
    root: &Path,
    ci: Option<&ci::CiEvent>,
    out: &mut dyn Write,
) -> xtask::Result<Verdict> {
    cargo_cmds::run(check, root, ci, Packages::Workspace, out)
}

/// Runs the subcommand and says whether it passed.
fn run(cli: &Cli) -> anyhow::Result<bool> {
    let root = cli.root.clone().unwrap_or_else(default_root);
    tracing::debug!(root = %root.display(), "repository root");
    // The cause goes into the message, so that the plain `{error}` of `main` shows it.
    let ci = ci::from_env()
        .map_err(|error| anyhow::anyhow!("cannot read the GitHub Actions event: {error}"))?;
    let shared = Shared::new();
    let mut out = std::io::stdout().lock();
    // One arm per subcommand. A built check reads `<module>::run(&root, ci.as_ref(), &mut out)?`;
    // the checks that read code (`lints`, `ac-trace`) also take `&shared`, the view built on first
    // use.
    let verdict: Verdict = match &cli.command {
        Command::Tools {
            print_install_spec: true,
            table,
            tool,
            ..
        } => return print_install_spec(&root, table, tool.as_deref(), &mut out),
        Command::Tools { install, .. } => {
            if *install {
                tools::install_missing(&root)?;
            }
            tools::run(&root, ci.as_ref(), &mut out)?
        }
        Command::Fmt => cargo_workspace(Check::Fmt, &root, ci.as_ref(), &mut out)?,
        Command::Clippy => cargo_workspace(Check::Clippy, &root, ci.as_ref(), &mut out)?,
        Command::Test => cargo_workspace(Check::Test, &root, ci.as_ref(), &mut out)?,
        Command::SlowTests { job } => return run_slow(&root, *job, ci.as_ref(), &mut out),
        Command::Docs => cargo_workspace(Check::Docs, &root, ci.as_ref(), &mut out)?,
        Command::Deny => cargo_workspace(Check::Deny, &root, ci.as_ref(), &mut out)?,
        Command::EngineFree => engine_free::run(&root, ci.as_ref(), &mut out)?,
        Command::Coverage { base } => {
            coverage::run_with_base(&root, ci.as_ref(), base.as_deref(), &mut out)?
        }
        Command::Lints => lints::run(&root, ci.as_ref(), &shared, &mut out)?,
        Command::AcTrace { phase: None } => ac_trace::run(&root, ci.as_ref(), &shared, &mut out)?,
        Command::AcTrace { phase } => {
            ac_trace::run_phase(&root, *phase, ci.is_some(), &shared, &mut out)?
        }
        Command::Ui => return run_ui(&root, ci.as_ref(), &mut out),
        Command::Needs {
            checks,
            requires_package,
        } => {
            let package = requires_package.as_deref();
            return Ok(needs::run(&root, ci.as_ref(), checks, package, &mut out)?);
        }
        Command::Platforms { all, job, every } => {
            return run_platforms(&root, *all, *job, *every, ci.as_ref(), &mut out);
        }
        Command::Release { command } => return run_release(command, &root, &mut out),
        Command::CommitMsg {
            base: None,
            head: None,
            branch: None,
        } => commit_msg::run(&root, ci.as_ref(), &mut out)?,
        Command::CommitMsg { base, head, branch } => {
            let git = Git::new(&root);
            let range = commit_msg::local_range(&git, base.as_deref(), head.as_deref())?;
            let branch = commit_msg::branch_kind(&git, branch.as_deref())?;
            let known_acs = commit_msg::known_acs(&root)?;
            commit_msg::check(&git, &range, &branch, &known_acs)?
        }
        Command::PrTitle { title: None, .. } => pr_title::run(&root, ci.as_ref(), &mut out)?,
        Command::PrTitle {
            title: Some(title),
            branch,
        } => {
            let branch = commit_msg::branch_kind(&Git::new(&root), branch.as_deref())?;
            pr_title::check_title(title, &branch, None)
        }
        Command::PrBody { body_file: None } => pr_body::run(&root, ci.as_ref(), &mut out)?,
        Command::PrBody {
            body_file: Some(path),
        } => check_body_file(&root, path)?,
        Command::Approval => approval::run(&root, ci.as_ref(), &mut out)?,
        Command::Gate { only, skip, every } => {
            let selection = gate::Selection {
                only: only.clone(),
                skip: skip.clone(),
                every: *every,
            };
            let outcome = gate::run(&root, ci.as_ref(), &selection, &mut out)?;
            return finish(
                &outcome.verdicts,
                outcome.every_because.as_deref(),
                ci.is_some(),
                &mut out,
            );
        }
        Command::Pr => {
            let verdicts = gate::run_pr(&root, ci.as_ref(), &mut out)?;
            return finish(&verdicts, None, ci.is_some(), &mut out);
        }
        Command::PrWatch(args) => return run_pr_watch(&root, args, &mut out),
        Command::PruneCaches { repo } => return run_prune_caches(&root, repo.as_deref(), &mut out),
        Command::GeneratorCheck(args) => return run_generator_check(args, &mut out),
        Command::Github { repo, action } => match action {
            GithubAction::Check => settings::run_check(&root, repo.as_deref())?,
            GithubAction::Apply => settings::run_apply(&root, repo.as_deref())?,
        },
    };
    report::emit(&verdict, ci.is_some(), &mut out)?;
    Ok(verdict.passed())
}

/// `generator-check`: prints the conformance report of a generator. Says whether it passed.
fn run_generator_check(args: &GeneratorCheckArgs, out: &mut dyn Write) -> anyhow::Result<bool> {
    let timeout = std::time::Duration::from_secs(args.timeout);
    let command = &args.command;
    Ok(xtask::generator_check::run(
        command,
        args.recipe.as_deref(),
        timeout,
        out,
    )?)
}

/// `prune-caches`: says what it kept and deleted. Says whether every delete worked.
fn run_prune_caches(root: &Path, repo: Option<&str>, out: &mut dyn Write) -> anyhow::Result<bool> {
    let github = GhCli::for_checkout(root, repo)?;
    Ok(caches::run(&github, out)?)
}

/// `pr-watch`: resolves the pull request, then polls it until it ends. Says whether it ended.
fn run_pr_watch(root: &Path, args: &PrWatchArgs, out: &mut dyn Write) -> anyhow::Result<bool> {
    let github = match GhCli::for_checkout(root, None) {
        Ok(github) => github,
        Err(error) => return cannot_watch(out, &error),
    };
    let git = Git::new(root);
    let pr = match watch::resolve_pr(&github, &git, args.pr) {
        Ok(Ok(pr)) => pr,
        Ok(Err(reason)) => {
            watch::write_line(out, &reason)?;
            return Ok(false);
        }
        Err(error) => return cannot_watch(out, &error),
    };
    let options = watch::Options {
        pr,
        interval: std::time::Duration::from_secs(args.interval),
    };
    let outcome = if args.after_merge {
        watch::after_merge::watch(&github, &mut watch::RealSleeper, &options, out)?
    } else {
        let mut conflicts = watch::GitConflicts { git };
        watch::watch(
            &github,
            &mut conflicts,
            &mut watch::RealSleeper,
            &options,
            out,
        )?
    };
    match outcome {
        watch::Outcome::Ended => Ok(true),
        watch::Outcome::NotMerged(_) => Ok(false),
        watch::Outcome::NotFound(reason) => {
            watch::write_line(out, &reason)?;
            Ok(false)
        }
    }
}

/// The one line that says the watch could not start, on stdout where Monitor reads it.
fn cannot_watch(out: &mut dyn Write, error: &Error) -> anyhow::Result<bool> {
    watch::write_line(out, &watch::cannot_watch(error))?;
    Ok(false)
}

/// `slow-tests`: the check without a job; with one, a CI job (only under GitHub Actions, with the
/// step output file).
fn run_slow(
    root: &Path,
    job: Option<SlowJob>,
    ci: Option<&ci::CiEvent>,
    out: &mut dyn Write,
) -> anyhow::Result<bool> {
    let Some(job) = job else {
        let verdict = slow::run(root, ci, false, out)?;
        report::emit(&verdict, ci.is_some(), out)?;
        return Ok(verdict.passed());
    };
    let Some(event) = ci else {
        anyhow::bail!("the `slow-tests` jobs run only under GitHub Actions");
    };
    let output = std::env::var_os(xtask::github_output::OUTPUT_FILE)
        .map(PathBuf::from)
        .ok_or_else(xtask::github_output::not_set)?;
    match job {
        SlowJob::Plan => {
            let runner = slow::jobs::runner_from_env()?;
            slow::jobs::plan::run(root, event, &runner, &output, out)?;
        }
        SlowJob::Build => slow::jobs::build::run(root, &output, out)?,
        SlowJob::Shard => return Ok(slow::jobs::shard::run(root)?),
        SlowJob::Verdict => return Ok(slow::jobs::verdict::run(root, &output, out)?),
    }
    Ok(true)
}

/// `platforms` with the step output file that GitHub Actions names in `GITHUB_OUTPUT`; with a job,
/// that job of the per-OS workflow.
fn run_platforms(
    root: &Path,
    all: bool,
    job: Option<PlatformJob>,
    every: bool,
    ci: Option<&ci::CiEvent>,
    out: &mut dyn Write,
) -> anyhow::Result<bool> {
    if let Some(job) = job {
        return run_platform_job(root, job, every, ci, out);
    }
    let output_file = std::env::var_os(xtask::github_output::OUTPUT_FILE);
    Ok(platforms::run(root, all, output_file.as_deref(), out)?)
}

/// `release` with the step output file that GitHub Actions names in `GITHUB_OUTPUT`.
fn run_release(
    command: &release::Command,
    root: &Path,
    out: &mut dyn Write,
) -> anyhow::Result<bool> {
    let output_file = std::env::var_os(xtask::github_output::OUTPUT_FILE);
    Ok(release::run(command, root, output_file.as_deref(), out)?)
}

/// `tools --print-install-spec`: the pins of the gate's table `tools`, or of the table `release`,
/// all of it or one tool of it, as one line `name@version,…`. Only that line goes to stdout: the
/// setup and changelog actions capture it.
fn print_install_spec(
    root: &Path,
    table: &str,
    tool: Option<&str>,
    out: &mut dyn Write,
) -> anyhow::Result<bool> {
    let pins = if table == "release" {
        release::config::release_tool_pins(root, tool)?
    } else {
        tools::tool_pins(root, tool)?
    };
    writeln!(out, "{}", tools::install_spec(&pins))?;
    Ok(true)
}

/// A job of the per-OS workflow (only under GitHub Actions, with the step output file).
fn run_platform_job(
    root: &Path,
    job: PlatformJob,
    every: bool,
    ci: Option<&ci::CiEvent>,
    out: &mut dyn Write,
) -> anyhow::Result<bool> {
    use xtask::platforms::{build, shard, verdict};
    if ci.is_none() {
        anyhow::bail!("the `platforms` jobs run only under GitHub Actions");
    }
    let output = || {
        std::env::var_os(xtask::github_output::OUTPUT_FILE)
            .map(PathBuf::from)
            .ok_or_else(xtask::github_output::not_set)
    };
    match job {
        PlatformJob::Build => build::run(root, ci, every, &output()?, out)?,
        PlatformJob::Shard => return Ok(shard::run(root)?),
        PlatformJob::Verdict => return Ok(verdict::run(root, &output()?, out)?),
    }
    Ok(true)
}

/// The `ui` check with the scope of the run: the table, and under GitHub Actions the summary with
/// why every check ran, when the scope says so. Says whether it passed.
fn run_ui(root: &Path, ci: Option<&ci::CiEvent>, out: &mut dyn Write) -> anyhow::Result<bool> {
    let (verdict, every_because) = ui::run_scoped(root, ci, out)?;
    report::emit_because(&verdict, every_because.as_deref(), ci.is_some(), out)?;
    Ok(verdict.passed())
}

/// The verdict of `pr-body` for the description in the file at `path`, instead of the event's.
fn check_body_file(root: &Path, path: &Path) -> anyhow::Result<Verdict> {
    let template = pr_body::read_template(root)?;
    let body = std::fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(pr_body::check_body(&template, Some(&body)))
}

/// Publishes the verdicts of a multi-check run under GitHub Actions, with why every check ran
/// when the gate says so, and says whether all passed.
fn finish(
    verdicts: &[Verdict],
    every_because: Option<&str>,
    in_ci: bool,
    out: &mut dyn Write,
) -> anyhow::Result<bool> {
    if in_ci {
        report::publish(verdicts, every_because, out)?;
    }
    Ok(verdicts.iter().all(Verdict::passed))
}

/// The workspace root: the parent of the directory this xtask was built from.
fn default_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map_or_else(|| manifest_dir.to_path_buf(), Path::to_path_buf)
}

/// Logs to stderr, filtered by `XTASK_LOG` (default: warnings and errors).
fn init_logging() {
    let filter = EnvFilter::builder()
        .with_env_var("XTASK_LOG")
        .with_default_directive(LevelFilter::WARN.into())
        .from_env_lossy();
    // A subscriber that is already installed is as good as ours.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .with_target(false)
        .without_time()
        .try_init();
}
