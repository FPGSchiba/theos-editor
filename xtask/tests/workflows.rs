//! The shape of the GitHub Actions workflows and of the setup action under `.github/`.
//!
//! CI is thin over xtask (P00 spec D1): a job checks out, sets up and runs `cargo xtask <check>`,
//! and the workflow files hold triggers, runners, caching and permissions and nothing else. These
//! tests parse the real files, so a change that breaks a rule of `docs/gate.md` §1 or of the
//! spec's §5.6 fails here, before it fails on GitHub.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::PathBuf;

use xtask::gate::{PR_CHECKS, Selection};
use xtask::github::settings::required_contexts_from_gate_md;
use xtask::markdown;
use xtask::platforms::{self, PLATFORMS};
use xtask::verdict::{Check, GATE_ORDER, PR_ONLY};
use yaml_rust2::{Yaml, YamlLoader};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// The workflows whose jobs are the required status checks of `main`.
const PR_WORKFLOWS: [&str; 3] = ["ci.yml", "pr.yml", "approval.yml"];

/// The condition under which a run may save a cache: a push to `main`, a manual run on `main` or
/// the schedule, never a pull request. The one text of it, spelled as a macro so that `concat!`
/// can build the conditions of the actions from it.
macro_rules! saves {
    () => {
        "(github.ref == 'refs/heads/main' && (github.event_name == 'push' || \
         github.event_name == 'workflow_dispatch')) || github.event_name == 'schedule'"
    };
}

/// [`saves!`] as a constant.
const SAVES: &str = saves!();

/// Every workflow file.
const ALL_WORKFLOWS: [&str; 7] = [
    "ci.yml",
    "pr.yml",
    "approval.yml",
    "platforms.yml",
    "settings.yml",
    "release-plz.yml",
    "release.yml",
];

const SETUP_ACTION: &str = ".github/actions/setup/action.yml";

/// The step that runs the setup action, as a job names it.
const SETUP_USES: &str = "./.github/actions/setup";

const XTASK_ACTION: &str = ".github/actions/xtask/action.yml";

/// The step that runs the xtask action: the binary `main` built and cached, or a fresh build.
const XTASK_USES: &str = "./.github/actions/xtask";

/// The binary the xtask action leaves behind, which `pr`, `approval` and `settings` run.
const XTASK_BIN: &str = "target/xtask-bin/debug/xtask";

/// The condition of the one step of the xtask action that has one: build only on a cache miss.
const BUILD_ON_MISS_IF: &str = "steps.restore.outputs.cache-hit != 'true'";

/// The expression that is the workflow token.
const TOKEN: &str = "${{ github.token }}";

/// The workflow of the release PR and the tag (P49 spec §5.2, §5.3).
const RELEASE_PLZ: &str = "release-plz.yml";

/// The action that writes the changelog section of a version with git-cliff.
const CHANGELOG_ACTION: &str = ".github/actions/changelog/action.yml";
const CHANGELOG_USES: &str = "./.github/actions/changelog";

/// The token of the release App, which `release-plz.yml` makes in the step with the id `token`.
const APP_TOKEN: &str = "${{ steps.token.outputs.token }}";
const APP_SLUG: &str = "${{ steps.token.outputs.app-slug }}";

/// The version of the changelog section: the dry run of `release plan` on the PR's branch.
const PLAN_VERSION: &str = "${{ steps.plan.outputs.version }}";

/// The steps of `release-pr` after release-plz run only when there is a release PR: without one
/// the checkout of its branch would be `main`.
const RELEASE_PR_EXISTS_IF: &str = "steps.release-pr.outputs.prs_created == 'true'";

/// The steps of the jobs of `release-plz.yml`, as [`step_kind`] names them. Both jobs that write
/// the changelog take xtask from the cache on the untouched workspace checkout (`release-pr`
/// before release-plz runs), then check the PR's branch out into `pr/`, run the plan, the
/// changelog and the push. `changelog` makes the App
/// token only for the push, after every step that runs code of the repository.
const RELEASE_PLZ_STEPS: [(&str, &[&str]); 3] = [
    ("release", &["checkout", "app-token", "release-plz"]),
    (
        "release-pr",
        &[
            "checkout",
            "xtask",
            "app-token",
            "release-plz",
            "checkout",
            "run",
            "changelog",
            "run",
        ],
    ),
    (
        "changelog",
        &[
            "checkout",
            "xtask",
            "checkout",
            "run",
            "changelog",
            "app-token",
            "run",
        ],
    ),
];

/// The folder the release PR's branch is checked out into, next to the workspace checkout whose
/// files key the cached xtask.
const PR_CHECKOUT: &str = "pr";

/// The two commands of the jobs that write the changelog: the dry run of the plan on the PR's
/// branch, which gives its workspace version, and the commit and push of `CHANGELOG.md` as the
/// App's bot when it changed. The push takes the App token in its URL, which the token action
/// masks in the log; no checkout keeps a credential.
const RELEASE_PLAN_COMMAND: &str = "target/xtask-bin/debug/xtask --root pr release plan";
const CHANGELOG_PUSH: &str = "if git -C pr diff --quiet -- CHANGELOG.md; then
  echo \"CHANGELOG.md already has the section of v${VERSION}\"
else
  id=\"$(gh api \"/users/${APP_SLUG}[bot]\" --jq .id)\"
  git -C pr -c user.name=\"${APP_SLUG}[bot]\" -c user.email=\"${id}+${APP_SLUG}[bot]@users.noreply.github.com\" commit -m \"chore(release): changelog of v${VERSION}\" -- CHANGELOG.md
  git -C pr push \"https://x-access-token:${GH_TOKEN}@github.com/${GITHUB_REPOSITORY}.git\" HEAD
fi
";

/// The named exception of `token_reaches_only_the_steps_that_call_github` (spec §5.6): the steps
/// of `release-plz.yml` that get the App token, by job and position. The release-plz steps get it
/// as `GITHUB_TOKEN`, the steps that push the changelog commit as `GH_TOKEN` with the App's slug
/// and the version. The token step itself takes the App's secrets through `with:`, which
/// `release_plz_writes_with_the_app_token_on_the_release_pr_branch` pins.
const RELEASE_PLZ_TOKEN_STEPS: [(&str, usize); 4] = [
    ("release", 2),
    ("release-pr", 3),
    ("release-pr", 7),
    ("changelog", 6),
];

/// The whole `env` of a step of [`RELEASE_PLZ_TOKEN_STEPS`].
fn release_plz_token_env(job: &str, position: usize) -> BTreeMap<String, String> {
    if matches!((job, position), ("release", 2) | ("release-pr", 3)) {
        map(&[("GITHUB_TOKEN", APP_TOKEN)])
    } else {
        map(&[
            ("GH_TOKEN", APP_TOKEN),
            ("APP_SLUG", APP_SLUG),
            ("VERSION", PLAN_VERSION),
        ])
    }
}

/// The workflow of the release and its dry run (P49 spec §5.4).
const RELEASE: &str = "release.yml";

/// The names of the two matrix jobs of `release.yml`: one test job per OS of the platform table,
/// one build job per target.
const RELEASE_TEST: &str = "test ${{ matrix.name }}";
const RELEASE_BUILD: &str = "build ${{ matrix.target }}";

/// The condition of `plan`, which every other job waits for: every event except a pull request
/// label other than `release`.
const RELEASE_PLAN_IF: &str =
    "github.event_name != 'pull_request' || github.event.label.name == 'release'";

/// The condition of `publish`: the plan says the run publishes, which only a push of a tag does.
const RELEASE_PUBLISH_IF: &str = "needs.plan.outputs.publish == 'true'";

/// The conditions of the steps of `release.yml` (the named exception of the step-condition
/// invariant): the steps of `plan` that run release-plz on a dry run only (a tag is checked against
/// the versions as they are), the pre-check of the notes on a tag only, and the changelog section
/// of `assemble` on a dry run only (on a tag it is in the tagged `CHANGELOG.md`).
const RELEASE_DRY_RUN_IF: &str = "github.event_name != 'push'";
const RELEASE_ON_TAG_IF: &str = "steps.plan.outputs.publish == 'true'";
const RELEASE_ASSEMBLE_DRY_RUN_IF: &str = "needs.plan.outputs.publish != 'true'";

/// The steps of the jobs of `release.yml`, as [`step_kind`] names them.
/// The `test` job is a call of `os-checks.yml` and has no steps: see
/// `release_tests_every_os_before_it_builds`.
const RELEASE_STEPS: [(&str, &[&str]); 4] = [
    (
        "plan",
        &["checkout", "xtask", "run", "install", "run", "run", "run"],
    ),
    (
        RELEASE_BUILD,
        &["checkout", "run", "run", "run", "run", "upload"],
    ),
    (
        "assemble",
        &[
            "checkout",
            "xtask",
            "changelog",
            "download",
            "run",
            "run",
            "upload",
        ],
    ),
    ("publish", &["download", "attest", "run"]),
];

/// The commands of `plan`: the pin of release-plz, the dry run's `release-plz update`, the plan
/// itself, and on a tag the notes once, so a missing section fails before any test runs.
const RELEASE_PIN: &str = "spec=\"$(target/xtask-bin/debug/xtask --root . tools \
                           --print-install-spec --table release --tool release-plz)\"\necho \
                           \"spec=${spec}\" >> \"$GITHUB_OUTPUT\"\n";
const RELEASE_PLZ_UPDATE: &str = "release-plz update";
const RELEASE_PLAN: &str = "target/xtask-bin/debug/xtask --root . release plan";
const RELEASE_NOTES_CHECK: &str = "target/xtask-bin/debug/xtask --root . release notes --version \
                                   \"$VERSION\" --run-url \
                                   \"$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/\
                                   $GITHUB_RUN_ID\" --commit \"$GITHUB_SHA\" > /dev/null";

/// The commands of a build job: the toolchain with the targets, the version of the checkout, the
/// build, and the archive.
const BUILD_TOOLCHAIN: &str = "rustup toolchain install\nrustup target add $TARGETS\n";
const BUILD_PLAN: &str = r#"version=$(cargo metadata --no-deps --format-version 1 --locked | jq -r '.packages[] | select(.name=="theos") | .version' | tr -d '\r')
echo "version=${version}" >> "$GITHUB_OUTPUT"
"#;
const BUILD_CARGO: &str = "for target in $TARGETS; do\n  cargo build --release --locked -p theos \
                           -p theos-mcp --target \"$target\"\ndone\n";
const BUILD_PACK: &str = r#"name="theos-${VERSION}-${TARGET}"
mkdir -p stage dist
case "$TARGET" in
  universal-apple-darwin)
    for bin in theos theos-mcp; do
      lipo -create -output "stage/${bin}" "target/aarch64-apple-darwin/release/${bin}" "target/x86_64-apple-darwin/release/${bin}"
      codesign -s - --force "stage/${bin}"
    done
    tar czf "dist/${name}.tar.gz" -C stage theos theos-mcp
    ;;
  *-windows-msvc)
    cp "target/${TARGET}/release/theos.exe" "target/${TARGET}/release/theos-mcp.exe" stage/
    (cd stage && 7z a -tzip "../dist/${name}.zip" theos.exe theos-mcp.exe)
    ;;
  *)
    cp "target/${TARGET}/release/theos" "target/${TARGET}/release/theos-mcp" stage/
    tar czf "dist/${name}.tar.gz" -C stage theos theos-mcp
    ;;
esac
"#;

/// The commands of `assemble`: the checksums of the archives and the notes of the release.
const ASSEMBLE_SUMS: &str = "cd release && sha256sum -- * > SHA256SUMS";
const ASSEMBLE_NOTES: &str = "target/xtask-bin/debug/xtask --root . release notes --version \
                              \"$VERSION\" --run-url \
                              \"$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/\
                              $GITHUB_RUN_ID\" --commit \"$GITHUB_SHA\" > release/notes.md";

/// The one command of `publish`: create the release, or on a re-run replace its files and notes.
const PUBLISH_RELEASE: &str = r#"tag="v${VERSION}"
prerelease=()
if [ "$PRERELEASE" = "true" ]; then
  prerelease=(--prerelease)
fi
cd release
files=(*.zip *.tar.gz SHA256SUMS)
if gh release view "$tag" --repo "$GITHUB_REPOSITORY" > /dev/null 2>&1; then
  gh release upload "$tag" "${files[@]}" --clobber --repo "$GITHUB_REPOSITORY"
  gh release edit "$tag" --title "$tag" --notes-file notes.md "${prerelease[@]}" --repo "$GITHUB_REPOSITORY"
else
  gh release create "$tag" "${files[@]}" --verify-tag --title "$tag" --notes-file notes.md "${prerelease[@]}" --repo "$GITHUB_REPOSITORY"
fi
"#;

/// The commands of each job of `release.yml`, in order.
fn release_commands(name: &str) -> Vec<String> {
    let commands: &[&str] = match name {
        "plan" => &[
            RELEASE_PIN,
            RELEASE_PLZ_UPDATE,
            RELEASE_PLAN,
            RELEASE_NOTES_CHECK,
        ],
        RELEASE_BUILD => &[BUILD_TOOLCHAIN, BUILD_PLAN, BUILD_CARGO, BUILD_PACK],
        "assemble" => &[ASSEMBLE_SUMS, ASSEMBLE_NOTES],
        "publish" => &[PUBLISH_RELEASE],
        _ => &[],
    };
    commands
        .iter()
        .map(|command| (*command).to_owned())
        .collect()
}

/// The release's test job calls the per-OS workflow once per OS of its matrix, as `platforms.yml`
/// does, with every check forced to run and no commit status (a tag has no pull request).
const RELEASE_TEST_USES: &str = "./.github/workflows/os-checks.yml";

/// The version the plan of the release writes, as the jobs after it read it.
const RELEASE_VERSION: &str = "${{ needs.plan.outputs.version }}";

/// The named exception of `token_reaches_only_the_steps_that_call_github` for `release.yml`: the
/// whole `env` of every step of it that has one, by job and position. These hand the values of
/// the matrix and the plan to bash, since no `run:` holds an expression; only the `gh release` step
/// of `publish` gets the token.
fn release_step_env(job: &str, position: usize) -> Option<BTreeMap<String, String>> {
    let targets = || map(&[("TARGETS", "${{ matrix.targets }}")]);
    match (job, position) {
        ("plan", 6) => Some(map(&[("VERSION", "${{ steps.plan.outputs.version }}")])),
        (RELEASE_BUILD, 1 | 3) => Some(targets()),
        (RELEASE_BUILD, 4) => Some(map(&[
            ("TARGET", "${{ matrix.target }}"),
            ("VERSION", "${{ steps.plan.outputs.version }}"),
        ])),
        ("assemble", 5) => Some(map(&[("VERSION", RELEASE_VERSION)])),
        ("publish", 2) => Some(map(&[
            ("GH_TOKEN", TOKEN),
            ("VERSION", RELEASE_VERSION),
            ("PRERELEASE", "${{ needs.plan.outputs.prerelease }}"),
        ])),
        _ => None,
    }
}

/// The steps of `release.yml` that have an env, by job and position.
const RELEASE_ENV_STEPS: [(&str, usize); 6] = [
    ("plan", 6),
    (RELEASE_BUILD, 1),
    (RELEASE_BUILD, 3),
    (RELEASE_BUILD, 4),
    ("assemble", 5),
    ("publish", 2),
];

fn root() -> TestResult<PathBuf> {
    Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has no parent folder")?
        .to_path_buf())
}

/// The text of a file of the repository, given by its path from the root with `/`.
fn read(relative: &str) -> TestResult<String> {
    Ok(fs::read_to_string(root()?.join(relative))?)
}

/// The one YAML document of a file of the repository.
fn parse(relative: &str) -> TestResult<Yaml> {
    let mut documents = YamlLoader::load_from_str(&read(relative)?)?;
    if documents.len() != 1 {
        return Err(format!("{relative} has {} YAML documents, not one", documents.len()).into());
    }
    Ok(documents.remove(0))
}

fn workflow_path(file: &str) -> String {
    format!(".github/workflows/{file}")
}

fn workflow(file: &str) -> TestResult<Yaml> {
    parse(&workflow_path(file))
}

/// A job of a workflow: its key, its name (which is its status check) and its definition.
struct Job {
    id: String,
    name: String,
    node: Yaml,
}

impl Job {
    fn runs_on(&self) -> TestResult<&str> {
        self.node["runs-on"]
            .as_str()
            .ok_or_else(|| format!("job {} has no runs-on", self.id).into())
    }

    fn steps(&self) -> TestResult<&[Yaml]> {
        self.node["steps"]
            .as_vec()
            .map(Vec::as_slice)
            .ok_or_else(|| format!("job {} has no steps", self.id).into())
    }

    /// The `run:` values of the job, one per `run:` step.
    fn commands(&self) -> TestResult<Vec<String>> {
        Ok(run_values(self.steps()?))
    }

    /// The `cargo xtask gate` command of the job: its last `run:` step.
    fn gate_command(&self) -> TestResult<String> {
        self.commands()?
            .into_iter()
            .next_back()
            .ok_or_else(|| format!("job {} runs no command", self.name).into())
    }
}

fn jobs(workflow: &Yaml) -> TestResult<Vec<Job>> {
    let table = workflow["jobs"]
        .as_hash()
        .ok_or("the workflow has no jobs")?;
    table
        .iter()
        .map(|(id, node)| -> TestResult<Job> {
            let id = id.as_str().ok_or("a job key is not a string")?.to_owned();
            let name = node["name"]
                .as_str()
                .ok_or_else(|| format!("job {id} has no name"))?
                .to_owned();
            Ok(Job {
                id,
                name,
                node: node.clone(),
            })
        })
        .collect()
}

fn index_of(jobs: &[Job], name: &str) -> TestResult<usize> {
    jobs.iter()
        .position(|job| job.name == name)
        .ok_or_else(|| format!("no job named {name}").into())
}

/// The called workflow of the per-OS jobs. Its jobs have tests of their own (`os_checks.rs`: the
/// job table, steps, conditions, timeouts, permissions and env); here it is in the tests that read
/// the text or every step of every job, through [`all_jobs_with_called`].
const CALLED_WORKFLOW: &str = "os-checks.yml";

/// Every job of every workflow that has steps, with the file it is in. A job that calls a reusable
/// workflow (`uses:`, the `platform` job of `platforms.yml`) has none and is pinned by
/// `platform_calls_os_checks_per_selected_os`; the jobs it calls are in [`CALLED_WORKFLOW`].
fn all_jobs() -> TestResult<Vec<(&'static str, Job)>> {
    let mut all = Vec::new();
    for file in ALL_WORKFLOWS {
        for job in jobs(&workflow(file)?)? {
            if job.node["uses"].is_badvalue() {
                all.push((file, job));
            }
        }
    }
    Ok(all)
}

/// [`all_jobs`] and the jobs of the called workflow: for the rules that hold for every step.
fn all_jobs_with_called() -> TestResult<Vec<(&'static str, Job)>> {
    let mut all = all_jobs()?;
    for job in jobs(&workflow(CALLED_WORKFLOW)?)? {
        all.push((CALLED_WORKFLOW, job));
    }
    Ok(all)
}

fn run_values(steps: &[Yaml]) -> Vec<String> {
    steps
        .iter()
        .filter_map(|step| step["run"].as_str().map(str::to_owned))
        .collect()
}

/// A string, number or boolean as the text it was written as.
fn scalar(node: &Yaml) -> Option<String> {
    match node {
        Yaml::String(text) => Some(text.clone()),
        Yaml::Integer(number) => Some(number.to_string()),
        Yaml::Boolean(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn strings(node: &Yaml) -> TestResult<Vec<String>> {
    node.as_vec()
        .ok_or("not a list")?
        .iter()
        .map(|item| scalar(item).ok_or_else(|| "a list item is not a scalar".into()))
        .collect()
}

fn keys(node: &Yaml) -> TestResult<BTreeSet<String>> {
    node.as_hash()
        .ok_or("not a mapping")?
        .keys()
        .map(|key| scalar(key).ok_or_else(|| "a key is not a scalar".into()))
        .collect()
}

fn string_map(node: &Yaml) -> TestResult<BTreeMap<String, String>> {
    node.as_hash()
        .ok_or("not a mapping")?
        .iter()
        .map(|(key, value)| {
            let key = scalar(key).ok_or("a key is not a scalar")?;
            let value = scalar(value).ok_or("a value is not a scalar")?;
            Ok((key, value))
        })
        .collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

/// What `platforms.yml` is made of: the job `select`, which asks `xtask platforms` which OS jobs
/// this run runs, and the one matrix job `platform`, which calls `os-checks.yml` once per OS of
/// that answer. A run creates only the calls it makes, so no skipped job covers the real job of
/// another run.
const SELECT_NAME: &str = "select";

/// The name of the matrix job, which is the name of the status check of each OS.
const PLATFORM_NAME: &str = "${{ matrix.name }}";

/// The condition of `select`: non-labeled pull request events (and schedule and manual runs)
/// always run `select`; a labeled event only for `windows` or `macos`, so `approved` or
/// `needs-jann` start no job and no xtask build.
const SELECT_IF: &str = "github.event_name != 'pull_request' || github.event.action != 'labeled' || github.event.label.name == 'windows' || github.event.label.name == 'macos'";

/// The condition of the matrix job: a run that selected no OS creates nothing.
const PLATFORM_IF: &str = "needs.select.outputs.matrix != '[]'";

/// The step of `select` that writes the matrix, and the matrix the job reads.
const SELECT_COMMAND: &str = "target/xtask-bin/debug/xtask --root . platforms";
const PLATFORM_MATRIX: &str = "${{ fromJSON(needs.select.outputs.matrix) }}";

/// What `xtask::platforms::PLATFORMS` says, spelled out here so a changed runner, check list,
/// browsers folder or UI flag is a changed test: name, runner, checks, `ui`, browsers path.
const EXPECTED_PLATFORMS: [(&str, &str, &str, bool, &str); 4] = [
    (
        "windows",
        "windows-latest",
        "clippy,test,slow-tests,lints,ac-trace,ui",
        true,
        "~/AppData/Local/ms-playwright",
    ),
    (
        "macos",
        "macos-latest",
        "clippy,test,slow-tests,lints,ac-trace,ui",
        true,
        "~/Library/Caches/ms-playwright",
    ),
    (
        "macos-intel",
        "macos-15-intel",
        "test,slow-tests",
        false,
        "",
    ),
    (
        "linux",
        "ubuntu-latest",
        "test,slow-tests,ui",
        true,
        "~/.cache/ms-playwright",
    ),
];

/// The set-up action of the UI: pnpm, Node, the packages and Chromium, with the pnpm store and the
/// browsers cached.
const UI_USES: &str = "./.github/actions/ui";
const UI_ACTION: &str = ".github/actions/ui/action.yml";

/// The condition of the step that sets up the UI: the run needs `ui` (`xtask needs ui`, which is
/// the scope of `gate`) and `editor-ui/` exists, so a pull request that changes no code pays
/// nothing and the jobs stay green until the folder does.
const UI_EXISTS_IF: &str =
    "steps.needs.outputs.needed == 'true' && hashFiles('editor-ui/package.json') != ''";

/// The conditions inside the set-up action of the UI: the browser with or without its system
/// libraries, and the save of the caches after a miss when the job saves.
const UI_DEPS_IF: &str = "inputs.browser-deps == 'true'";
const UI_NO_DEPS_IF: &str = "inputs.browser-deps != 'true'";
const UI_SAVE_IF: &str = concat!(
    "inputs.save-cache == 'true' && (",
    saves!(),
    ") && steps.cache.outputs.cache-hit != 'true'"
);

/// The step that asks xtask whether the run needs `ui`, and leaves the answer as the step output
/// `needed`. The `ui` job of `ci.yml` asks the cached binary.
const NEEDS_UI_CACHED: &str = "target/xtask-bin/debug/xtask --root . needs ui";

/// The check of the `ui` job: the `ui` subcommand of the cached binary. Not `gate --only ui`,
/// because `gate` always runs `tools` first, which fails in a job that installed none of the
/// pinned Rust tools, and `cargo xtask` would rebuild xtask on a toolchain the job never set up.
const UI_CACHED: &str = "target/xtask-bin/debug/xtask --root . ui";

/// The runner of a job of `file`.
fn runner_for(file: &str, name: &str) -> &'static str {
    if file == RELEASE {
        if name == RELEASE_BUILD {
            "${{ matrix.runner }}"
        } else {
            "ubuntu-latest"
        }
    } else if file == "platforms.yml" {
        // `select` and `caches`; the `platform` job is a call and has no runner.
        "ubuntu-latest"
    } else {
        ci_job(name)
            .filter(|_| file == "ci.yml")
            .map_or("ubuntu-latest", |job| job.runner)
    }
}

/// The name of the matrix job of `ci.yml` that runs one shard of the slow tests: not a required
/// check, because the number of its jobs varies; `slow-tests` reports for all of them.
const SHARD_NAME: &str = "slow-shard (${{ matrix.name }})";

/// The commands of the slow-test chain of `ci.yml` (spec §5.4): the plan and the shard and the
/// verdict through the cached xtask, the build through `cargo xtask`, which the setup action
/// prepared.
const SLOW_PLAN: &str = "target/xtask-bin/debug/xtask --root . slow-tests plan";
const SLOW_BUILD: &str = "cargo xtask slow-tests build";
const SLOW_SHARD: &str = "target/xtask-bin/debug/xtask --root . slow-tests shard";
const SLOW_VERDICT: &str = "target/xtask-bin/debug/xtask --root . slow-tests verdict";

/// The command of the job `caches` of `ci.yml` and of `platforms.yml`: it prunes the caches the
/// jobs before it replaced.
const PRUNE_CACHES: &str = "target/xtask-bin/debug/xtask --root . prune-caches";

/// `slow-plan` installs the toolchain of `rust-toolchain.toml`: the graph rule runs `cargo
/// metadata`.
const TOOLCHAIN: &str = "rustup toolchain install";

/// The step of a shard job that reads the pinned tools for the install action, as the setup action
/// does, through the cached xtask.
const SHARD_TOOLS: &str = "spec=\"$(target/xtask-bin/debug/xtask --root . tools \
                           --print-install-spec)\"\necho \"spec=${spec}\" >> \"$GITHUB_OUTPUT\"\n";

/// One job of `ci.yml`: its key, its name (the status check), its runner, its one command and its
/// timeout in minutes.
struct CiJob {
    id: &'static str,
    name: &'static str,
    runner: &'static str,
    command: &'static str,
    /// The commands that run before `command`.
    prelude: &'static [&'static str],
    timeout: i64,
    /// Whether the job is a required status check of `main`. The other jobs only feed one.
    required: bool,
    /// Whether the job reads history: the changed paths since the merge base.
    history: bool,
    /// Whether the job is a link of the slow-test chain, which may spell `needs`, `outputs`,
    /// `strategy` and `if`.
    chained: bool,
}

/// The jobs of `ci.yml`: four side by side (the gate without the long checks, and each of those on
/// a runner of its own), and the slow-test chain (spec §5.2): plan, build, the shards, and the
/// verdict `slow-tests`, the required check of the chain.
const CI_JOBS: [CiJob; 9] = [
    CiJob {
        id: "gate",
        name: "gate",
        runner: "ubuntu-latest",
        command: "cargo xtask gate --skip test,coverage,ui,slow-tests",
        prelude: &[],
        timeout: 150,
        required: true,
        history: true,
        chained: false,
    },
    CiJob {
        id: "test",
        name: "test",
        runner: "ubuntu-latest",
        command: "cargo xtask gate --only test",
        prelude: &[],
        timeout: 60,
        required: true,
        history: true,
        chained: false,
    },
    CiJob {
        id: "coverage",
        name: "coverage",
        runner: "ubuntu-latest",
        command: "cargo xtask gate --only coverage",
        prelude: &[],
        timeout: 60,
        required: true,
        history: true,
        chained: false,
    },
    CiJob {
        id: "ui",
        name: "ui",
        runner: "ubuntu-latest",
        command: UI_CACHED,
        prelude: &[NEEDS_UI_CACHED],
        timeout: 30,
        required: true,
        history: true,
        chained: false,
    },
    CiJob {
        id: "slow-plan",
        name: "slow-plan",
        runner: "ubuntu-latest",
        command: SLOW_PLAN,
        prelude: &[TOOLCHAIN],
        timeout: 15,
        required: false,
        history: true,
        chained: true,
    },
    CiJob {
        id: "slow-build",
        name: "slow-build",
        runner: "ubuntu-latest",
        command: SLOW_BUILD,
        prelude: &[],
        timeout: 60,
        required: false,
        history: false,
        chained: true,
    },
    CiJob {
        id: "slow-shard",
        name: SHARD_NAME,
        runner: "ubuntu-latest",
        command: SLOW_SHARD,
        prelude: &[SHARD_TOOLS],
        timeout: 60,
        required: false,
        history: false,
        chained: true,
    },
    CiJob {
        id: "slow-tests",
        name: "slow-tests",
        runner: "ubuntu-latest",
        command: SLOW_VERDICT,
        prelude: &[],
        timeout: 15,
        required: true,
        history: false,
        chained: true,
    },
    CiJob {
        id: "caches",
        name: "caches",
        runner: "ubuntu-latest",
        command: PRUNE_CACHES,
        prelude: &[],
        timeout: 15,
        required: false,
        history: false,
        chained: true,
    },
];

/// The jobs that build Rust with the Tauri crates, which need the Linux packages of
/// `gate/linux-packages.txt`, and the checks of each that build: the value of `gui-packages`,
/// which the setup action asks `xtask needs` about. `slow-build` builds only the members with
/// slow tests, none of them a Tauri crate.
const GUI_JOBS: [(&str, &str); 3] = [
    ("gate", "clippy,docs,lints,ac-trace"),
    ("test", "test"),
    ("coverage", "coverage"),
];

/// The job-level conditions of the slow-test chain: build when the run needs the tests and the
/// cache had no pass; shard when the build listed any; the verdict always, so it reports for every
/// job before it.
const BUILD_IF: &str =
    "needs.slow-plan.outputs.needed == 'true' && needs.slow-plan.outputs.hit != 'true'";
const SHARD_IF: &str = "needs.slow-build.outputs.matrix != '[]'";
const ALWAYS: &str = "always()";

/// The conditions of the job `caches`: after a push to `main` (`ci.yml`) and after the weekly run
/// (`platforms.yml`), whatever the jobs before it did. Nothing else saves a cache.
const CACHES_CI_IF: &str =
    "always() && github.event_name == 'push' && github.ref == 'refs/heads/main'";
const CACHES_PLATFORMS_IF: &str = "always() && (github.event_name == 'schedule' || (github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main'))";

/// The condition of a job of a workflow other than `platforms.yml`: only the slow-test chain has
/// any.
fn job_condition(file: &str, name: &str) -> Option<&'static str> {
    match (file, name) {
        ("ci.yml", "slow-build") => Some(BUILD_IF),
        ("ci.yml", SHARD_NAME) => Some(SHARD_IF),
        ("ci.yml", "slow-tests") => Some(ALWAYS),
        ("ci.yml", "caches") => Some(CACHES_CI_IF),
        _ => None,
    }
}

/// The step conditions of the slow-test chain: the lookup of the pass marker only when the plan
/// asks for it; the restore of the marker on a hit; the downloads of what the build and the shards
/// left only after a build; the save of the marker only when the verdict stores it and the hash is
/// known; and the upload of a shard's report also after a failed run.
const LOOKUP_IF: &str = "steps.plan.outputs.lookup == 'true'";
const HIT_IF: &str = "needs.slow-plan.outputs.hit == 'true'";
const BUILT_IF: &str = "needs.slow-build.result == 'success'";
const STORE_IF: &str =
    "always() && steps.verdict.outputs.store == 'true' && needs.slow-plan.outputs.hash != ''";

/// The pass marker, and the keys it is looked up, restored and saved under: the input hash.
const PASS_KEY_PLAN: &str = "slow-pass-${{ steps.plan.outputs.hash }}";
const PASS_KEY: &str = "slow-pass-${{ needs.slow-plan.outputs.hash }}";

/// The artifacts of the slow-test chain, kept one day.
const ARCHIVE_ARTIFACT: &str = "slow-archive";
const EXPECTED_ARTIFACT: &str = "slow-expected";

/// The `env` of the steps of the slow-test chain that read the matrix entry or the results of the
/// jobs before them: never through `${{ }}` in `run:`.
const SHARD_ENV: [(&str, &str); 4] = [
    ("SHARD_ARCHIVE", "${{ matrix.archive }}"),
    ("SHARD_PROFILE", "${{ matrix.profile }}"),
    ("SHARD_FILTER", "${{ matrix.filter }}"),
    ("SHARD_PARTITION", "${{ matrix.partition }}"),
];
const VERDICT_ENV: [(&str, &str); 7] = [
    ("SLOW_PLAN_RESULT", "${{ needs.slow-plan.result }}"),
    ("SLOW_BUILD_RESULT", "${{ needs.slow-build.result }}"),
    ("SLOW_SHARD_RESULT", "${{ needs.slow-shard.result }}"),
    ("SLOW_NEEDED", "${{ needs.slow-plan.outputs.needed }}"),
    ("SLOW_REASON", "${{ needs.slow-plan.outputs.reason }}"),
    ("SLOW_HIT", "${{ needs.slow-plan.outputs.hit }}"),
    ("SLOW_HASH", "${{ needs.slow-plan.outputs.hash }}"),
];

/// The value of the setup input `gui-packages` of a job: its checks that need the packages.
fn gui_packages_of(job: &str) -> Option<&'static str> {
    GUI_JOBS
        .iter()
        .find(|(name, _)| *name == job)
        .map(|(_, checks)| *checks)
}

/// The `ci.yml` job of this name in [`CI_JOBS`].
fn ci_job(name: &str) -> Option<&'static CiJob> {
    CI_JOBS.iter().find(|job| job.name == name)
}

/// The commands a job runs, in order: the prelude and the one gate command of [`CI_JOBS`] for
/// `ci.yml`, of the platform constants for `platforms.yml`, for `pr`, `approval` and `settings` the
/// cached xtask binary.
fn commands_of(file: &str, name: &str) -> Vec<String> {
    let with_prelude = |prelude: &[&str], command: &str| {
        prelude
            .iter()
            .chain([&command])
            .map(|command| (*command).to_owned())
            .collect()
    };
    if file == "ci.yml" {
        ci_job(name).map_or_else(Vec::new, |job| with_prelude(job.prelude, job.command))
    } else if file == "platforms.yml" {
        match name {
            SELECT_NAME => vec![SELECT_COMMAND.to_owned()],
            "caches" => vec![PRUNE_CACHES.to_owned()],
            _ => Vec::new(),
        }
    } else if file == RELEASE {
        release_commands(name)
    } else if file == RELEASE_PLZ {
        // `release` runs only actions; the other two run the plan and the push of the changelog.
        if name == "release" {
            Vec::new()
        } else {
            [RELEASE_PLAN_COMMAND, CHANGELOG_PUSH]
                .map(str::to_owned)
                .to_vec()
        }
    } else {
        cached_xtask_command(name).map_or_else(Vec::new, |command| vec![command.to_owned()])
    }
}

/// The command of a job that runs the xtask binary `main` cached, by the name of the job.
fn cached_xtask_command(name: &str) -> Option<&'static str> {
    match name {
        "pr" => Some("target/xtask-bin/debug/xtask --root . pr"),
        "approval" => Some("target/xtask-bin/debug/xtask --root . approval"),
        "settings" => Some("target/xtask-bin/debug/xtask --root . github check"),
        _ => None,
    }
}

/// The selection a `cargo xtask gate` command spells with `--only` and `--skip`, read from the
/// command itself so the test does not repeat what the workflow says.
fn selection_of(command: &str) -> TestResult<Selection> {
    if command == UI_CACHED {
        return Ok(Selection {
            only: vec![Check::Ui],
            skip: Vec::new(),
            every: false,
        });
    }
    if command == SLOW_VERDICT {
        return Ok(Selection {
            only: vec![Check::SlowTests],
            skip: Vec::new(),
            every: false,
        });
    }
    let rest = command
        .strip_prefix("cargo xtask gate")
        .ok_or_else(|| format!("`{command}` is not `cargo xtask gate`"))?;
    let mut selection = Selection::default();
    let mut words = rest.split_whitespace();
    while let Some(flag) = words.next() {
        let value = words
            .next()
            .ok_or_else(|| format!("`{command}`: {flag} has no value"))?;
        let checks = value
            .split(',')
            .map(|name| {
                Check::from_name(name).ok_or_else(|| format!("`{command}`: {name} is no check"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        match flag {
            "--only" => selection.only.extend(checks),
            "--skip" => selection.skip.extend(checks),
            _ => return Err(format!("`{command}`: unknown flag {flag}").into()),
        }
    }
    Ok(selection)
}

/// The checks the `ci.yml` jobs run between them, `tools` (which every job runs) left out. The
/// jobs that only feed a required check (`slow-plan`, `slow-build`, the shards) run none of their
/// own: `slow-tests` runs the check `slow-tests`.
fn ci_checks() -> TestResult<Vec<Check>> {
    let mut checks = Vec::new();
    for job in jobs(&workflow("ci.yml")?)? {
        if ci_job(&job.name).is_some_and(|known| !known.required) {
            continue;
        }
        checks.extend(
            selection_of(&job.gate_command()?)?
                .checks()
                .into_iter()
                .filter(|check| *check != Check::Tools),
        );
    }
    Ok(checks)
}

/// What a step is, for the shape of a job: the checkout, the setup action, the cache, or a command.
fn step_kind(step: &Yaml) -> TestResult<&'static str> {
    if let Some(uses) = step["uses"].as_str() {
        return if uses.starts_with("actions/checkout@") {
            Ok("checkout")
        } else if uses == SETUP_USES {
            Ok("setup")
        } else if uses == XTASK_USES {
            Ok("xtask")
        } else if uses == UI_USES {
            Ok("ui")
        } else if uses == CHANGELOG_USES {
            Ok("changelog")
        } else if uses.starts_with("actions/create-github-app-token@") {
            Ok("app-token")
        } else if uses.starts_with("release-plz/action@") {
            Ok("release-plz")
        } else if uses.starts_with("taiki-e/install-action@") {
            Ok("install")
        } else if uses.starts_with("actions/upload-artifact@") {
            Ok("upload")
        } else if uses.starts_with("actions/download-artifact@") {
            Ok("download")
        } else if uses.starts_with("actions/attest@") {
            Ok("attest")
        } else if uses.starts_with("actions/cache@") {
            Ok("cache")
        } else if uses.starts_with("actions/cache/save@") {
            Ok("cache-save")
        } else if uses.starts_with("actions/cache/restore@") {
            Ok("cache-restore")
        } else {
            Err(format!("a step uses {uses}, which no job needs").into())
        };
    }
    if step["run"].as_str().is_some() {
        Ok("run")
    } else {
        Err("a step neither uses an action nor runs a command".into())
    }
}

// AC: CE-08.1
#[test]
fn ci_builds_and_tests_on_linux() -> TestResult {
    let checks = ci_checks()?;
    for check in [Check::Clippy, Check::Test, Check::SlowTests] {
        assert!(checks.contains(&check), "no ci job runs {}", check.name());
    }
    for job in jobs(&workflow("ci.yml")?)? {
        assert_eq!(job.runs_on()?, "ubuntu-latest", "{}", job.name);
    }
    Ok(())
}

// AC: CE-08C.1
#[test]
fn ci_runs_its_jobs_side_by_side() -> TestResult {
    let jobs = jobs(&workflow("ci.yml")?)?;
    let found: Vec<(&str, &str)> = jobs
        .iter()
        .map(|job| (job.id.as_str(), job.name.as_str()))
        .collect();
    let expected: Vec<(&str, &str)> = CI_JOBS.iter().map(|job| (job.id, job.name)).collect();
    assert_eq!(found, expected);
    assert_eq!(
        CI_JOBS.iter().map(|job| job.id).collect::<Vec<_>>(),
        [
            "gate",
            "test",
            "coverage",
            "ui",
            "slow-plan",
            "slow-build",
            "slow-shard",
            "slow-tests",
            "caches"
        ]
    );
    for job in &jobs {
        let expected = ci_job(&job.name).ok_or("an unexpected job")?;
        assert_eq!(job.runs_on()?, expected.runner, "{}", job.name);
        assert_eq!(
            job.commands()?,
            commands_of("ci.yml", &job.name),
            "{}",
            job.name
        );
        assert_eq!(job.gate_command()?, expected.command, "{}", job.name);
        // Side by side: no job outside the slow-test chain waits for another, so the wall time is
        // the slowest job; the chain starts with `slow-plan`, which waits for nothing either.
        if !expected.chained || expected.id == "slow-plan" {
            assert_eq!(job.node["needs"], Yaml::BadValue, "{} has needs", job.name);
        }
    }
    Ok(())
}

/// The job of `ci.yml` with this key.
fn ci_job_by_id(id: &str) -> TestResult<Job> {
    jobs(&workflow("ci.yml")?)?
        .into_iter()
        .find(|job| job.id == id)
        .ok_or_else(|| format!("ci.yml has no job {id}").into())
}

/// The steps of a job that use the action `name` (without its version), in order.
fn steps_using<'a>(job: &'a Job, name: &str) -> TestResult<Vec<&'a Yaml>> {
    Ok(job
        .steps()?
        .iter()
        .filter(|step| action_name(step) == Some(name))
        .collect())
}

/// The step of a job with this `id`.
fn step_with_id<'a>(job: &'a Job, id: &str) -> TestResult<&'a Yaml> {
    job.steps()?
        .iter()
        .find(|step| step["id"].as_str() == Some(id))
        .ok_or_else(|| format!("job {} has no step {id}", job.name).into())
}

// AC: CE-08S.2, CE-08S.3
#[test]
fn the_slow_jobs_chain_plan_build_shard_verdict() -> TestResult {
    plan_answers_and_looks_up()?;
    build_hands_on_the_archive_and_the_matrix()?;
    shards_run_the_matrix_to_its_end()?;
    verdict_waits_for_all_three()
}

/// `slow-plan` answers whether the run needs the tests, their hash and whether the cache has a
/// pass of it.
fn plan_answers_and_looks_up() -> TestResult {
    let plan = ci_job_by_id("slow-plan")?;
    assert_eq!(plan.node["needs"], Yaml::BadValue);
    assert_eq!(
        step_with_id(&plan, "plan")?["run"].as_str(),
        Some(SLOW_PLAN)
    );
    assert_eq!(
        string_map(&plan.node["outputs"])?,
        map(&[
            ("needed", "${{ steps.plan.outputs.needed }}"),
            ("reason", "${{ steps.plan.outputs.reason }}"),
            ("hash", "${{ steps.plan.outputs.hash }}"),
            ("hit", "${{ steps.restore.outputs.cache-hit == 'true' }}"),
        ])
    );
    Ok(())
}

/// `slow-build` builds once, after the plan, and hands on the archive, the expected tests and the
/// matrix.
fn build_hands_on_the_archive_and_the_matrix() -> TestResult {
    let build = ci_job_by_id("slow-build")?;
    assert_eq!(build.node["needs"].as_str(), Some("slow-plan"));
    assert_eq!(condition_of(&build)?, BUILD_IF);
    assert_eq!(
        step_with_id(&build, "build")?["run"].as_str(),
        Some(SLOW_BUILD)
    );
    assert_eq!(
        string_map(&build.node["outputs"])?,
        map(&[("matrix", "${{ steps.build.outputs.matrix }}")])
    );
    let uploads = steps_using(&build, "actions/upload-artifact")?;
    let uploaded: Vec<BTreeMap<String, String>> = uploads
        .iter()
        .map(|step| string_map(&step["with"]))
        .collect::<TestResult<_>>()?;
    assert_eq!(
        uploaded,
        [
            map(&[
                ("overwrite", "true"),
                ("name", ARCHIVE_ARTIFACT),
                ("path", xtask::checks::slow::jobs::build::ARCHIVE),
                ("retention-days", "1"),
            ]),
            map(&[
                ("overwrite", "true"),
                ("name", EXPECTED_ARTIFACT),
                ("path", xtask::checks::slow::jobs::build::EXPECTED),
                ("retention-days", "1"),
            ]),
        ]
    );
    Ok(())
}

/// `slow-shard` runs one entry of the matrix per job, every entry to its end.
fn shards_run_the_matrix_to_its_end() -> TestResult {
    let shard = ci_job_by_id("slow-shard")?;
    assert_eq!(shard.name, SHARD_NAME);
    assert_eq!(shard.node["needs"].as_str(), Some("slow-build"));
    assert_eq!(condition_of(&shard)?, SHARD_IF);
    let strategy = &shard.node["strategy"];
    assert_eq!(keys(strategy)?, set(&["fail-fast", "matrix"]));
    assert_eq!(strategy["fail-fast"].as_bool(), Some(false));
    assert_eq!(keys(&strategy["matrix"])?, set(&["include"]));
    assert_eq!(
        strategy["matrix"]["include"].as_str(),
        Some("${{ fromJSON(needs.slow-build.outputs.matrix) }}")
    );
    // The fields the jobs read are the fields of an entry xtask writes.
    let entry = serde_json::to_value(xtask::shards::matrix::Entry {
        id: String::new(),
        name: String::new(),
        suite: String::new(),
        archive: String::new(),
        profile: String::new(),
        filter: String::new(),
        partition: String::new(),
        toolchain: false,
    })?;
    let fields: BTreeSet<String> = entry
        .as_object()
        .ok_or("an entry is not an object")?
        .keys()
        .cloned()
        .collect();
    // The same entries are the shard matrix of the called workflow, which also reads `suite` and
    // `toolchain`.
    for file in ["ci.yml", CALLED_WORKFLOW] {
        let text = read(&workflow_path(file))?;
        for field in after_marker(&text, "matrix.", |c| {
            !(c.is_ascii_alphanumeric() || c == '-')
        }) {
            if field.is_empty() {
                continue;
            }
            assert!(
                fields.contains(&field),
                "{file} reads matrix.{field}, which no matrix entry has"
            );
        }
    }
    assert!(fields.contains("toolchain") && fields.contains("suite"));
    // The shard needs nextest at its pin, the archive, and leaves its report.
    let tools = step_with_id(&shard, "tools")?;
    assert_eq!(tools["run"].as_str(), Some(SHARD_TOOLS));
    let install = steps_using(&shard, "taiki-e/install-action")?;
    assert_eq!(install.len(), 1);
    assert_eq!(
        string_map(&install[0]["with"])?,
        map(&[("tool", "${{ steps.tools.outputs.spec }}")])
    );
    let download = steps_using(&shard, "actions/download-artifact")?;
    assert_eq!(download.len(), 1);
    assert_eq!(
        string_map(&download[0]["with"])?,
        map(&[
            ("name", ARCHIVE_ARTIFACT),
            ("path", xtask::checks::slow::jobs::build::DIR),
        ])
    );
    let shard_junit = xtask::shards::junit_path("${{ matrix.profile }}");
    let upload = steps_using(&shard, "actions/upload-artifact")?;
    assert_eq!(upload.len(), 1);
    assert_eq!(
        string_map(&upload[0]["with"])?,
        map(&[
            ("overwrite", "true"),
            ("name", "slow-junit-${{ matrix.id }}"),
            ("path", shard_junit.as_str()),
            ("retention-days", "1"),
        ])
    );
    assert_eq!(
        xtask::checks::slow::jobs::inputs::REPORT_PREFIX,
        "slow-junit-",
        "the artifact names of the reports are not what the verdict strips"
    );
    assert_eq!(upload[0]["if"].as_str(), Some(ALWAYS));
    Ok(())
}

/// `slow-tests` waits for all three and always reports.
fn verdict_waits_for_all_three() -> TestResult {
    let verdict = ci_job_by_id("slow-tests")?;
    assert_eq!(
        strings(&verdict.node["needs"])?,
        ["slow-plan", "slow-build", "slow-shard"]
    );
    assert_eq!(condition_of(&verdict)?, ALWAYS);
    let downloads = steps_using(&verdict, "actions/download-artifact")?;
    let downloaded: Vec<BTreeMap<String, String>> = downloads
        .iter()
        .map(|step| string_map(&step["with"]))
        .collect::<TestResult<_>>()?;
    assert_eq!(
        downloaded,
        [
            map(&[
                ("name", EXPECTED_ARTIFACT),
                ("path", xtask::checks::slow::jobs::build::DIR),
            ]),
            // One folder per artifact, named after it: no `merge-multiple`.
            map(&[
                ("pattern", "slow-junit-*"),
                ("path", xtask::checks::slow::jobs::inputs::REPORTS),
            ]),
        ]
    );
    for step in downloads {
        assert_eq!(step["if"].as_str(), Some(BUILT_IF));
    }
    let run = step_with_id(&verdict, "verdict")?;
    assert_eq!(run["run"].as_str(), Some(SLOW_VERDICT));
    assert_eq!(string_map(&run["env"])?, map(&VERDICT_ENV));
    Ok(())
}

// AC: CE-08S.4
#[test]
fn the_pass_marker_is_looked_up_and_saved_only_by_hash() -> TestResult {
    let marker = xtask::checks::slow::jobs::marker::MARKER_PATH;
    let plan = ci_job_by_id("slow-plan")?;
    let lookup = step_with_id(&plan, "restore")?;
    assert_eq!(action_name(lookup), Some("actions/cache/restore"));
    assert_eq!(lookup["if"].as_str(), Some(LOOKUP_IF));
    assert_eq!(
        string_map(&lookup["with"])?,
        map(&[
            ("path", marker),
            ("key", PASS_KEY_PLAN),
            ("lookup-only", "true"),
        ]),
        "the lookup has `restore-keys` or other inputs: only the exact hash may hit"
    );

    let verdict = ci_job_by_id("slow-tests")?;
    let restore = steps_using(&verdict, "actions/cache/restore")?;
    assert_eq!(restore.len(), 1);
    assert_eq!(restore[0]["if"].as_str(), Some(HIT_IF));
    assert_eq!(
        string_map(&restore[0]["with"])?,
        map(&[
            ("path", marker),
            ("key", PASS_KEY),
            ("fail-on-cache-miss", "true"),
        ])
    );
    let save = steps_using(&verdict, "actions/cache/save")?;
    assert_eq!(save.len(), 1);
    assert_eq!(save[0]["if"].as_str(), Some(STORE_IF));
    assert_eq!(
        string_map(&save[0]["with"])?,
        map(&[("path", marker), ("key", PASS_KEY)])
    );

    // No other step of any workflow reads or writes a pass marker.
    let mut found = 0;
    for (file, job) in all_jobs()? {
        for step in job.steps()? {
            if step["with"]["key"]
                .as_str()
                .is_some_and(|key| key.starts_with("slow-pass-"))
            {
                assert_eq!(file, "ci.yml", "job {} keys a pass marker", job.name);
                found += 1;
            }
        }
    }
    assert_eq!(found, 3, "the lookup, the restore and the save");
    Ok(())
}

// AC: CE-08S.5
#[test]
fn platforms_never_plans_the_slow_tests() -> TestResult {
    // The platform jobs are the called workflow's: the slow tests there are shards of the build,
    // never a plan with a lookup.
    for job in jobs(&workflow("platforms.yml")?)?
        .into_iter()
        .chain(jobs(&workflow(CALLED_WORKFLOW)?)?)
        .filter(|job| job.node["uses"].is_badvalue())
    {
        for step in job.steps()? {
            assert!(
                !step["run"]
                    .as_str()
                    .is_some_and(|run| run.contains("slow-tests plan")),
                "platforms: job {} plans the slow tests",
                job.name
            );
            let cache = action_name(step).is_some_and(|name| name.starts_with("actions/cache"));
            assert!(
                !(cache
                    && step["with"]["key"]
                        .as_str()
                        .is_some_and(|key| key.contains("slow-pass-"))),
                "platforms: job {} looks up a slow-test pass",
                job.name
            );
        }
    }
    Ok(())
}

// AC: CE-08.4, CE-08S.2
#[test]
fn ci_jobs_run_the_gate_runner() -> TestResult {
    // Every `ci` command is `cargo xtask gate` with `--only` or `--skip`, or the cached xtask of
    // `ui` and of the verdict `slow-tests`, and between them the jobs run every check of the gate
    // once. The slow tests are counted for the job `slow-tests`, which reports for the chain.
    let verdict = ci_job_by_id("slow-tests")?;
    assert_eq!(
        selection_of(&verdict.gate_command()?)?.checks(),
        [Check::Tools, Check::SlowTests]
    );
    let mut checks = ci_checks()?;
    checks.sort_by_key(|check| GATE_ORDER.iter().position(|other| other == check));
    let gate: Vec<Check> = GATE_ORDER
        .iter()
        .copied()
        .filter(|check| *check != Check::Tools)
        .collect();
    assert_eq!(
        checks, gate,
        "the ci jobs and cargo xtask gate run different checks, or one twice"
    );

    // The pull-request-only checks have their jobs in the other workflows: `pr` runs the title
    // and the body, `approval` the approval.
    let mut pr_jobs = BTreeSet::new();
    for file in ["pr.yml", "approval.yml"] {
        for job in jobs(&workflow(file)?)? {
            pr_jobs.insert(job.name);
        }
    }
    for pr_only in PR_ONLY {
        let job = if pr_only == Check::Approval {
            "approval"
        } else {
            "pr"
        };
        assert!(
            pr_jobs.contains(job),
            "{} is a PR-only check without a job",
            pr_only.name()
        );
    }
    Ok(())
}

/// The job of `platforms.yml` with this key.
fn platform_workflow_job(id: &str) -> TestResult<Job> {
    jobs(&workflow("platforms.yml")?)?
        .into_iter()
        .find(|job| job.id == id)
        .ok_or_else(|| format!("platforms.yml has no job {id}").into())
}

/// The names of the platforms a run of `event` selects: the answer of `xtask platforms`, which the
/// workflow turns into jobs. `label` is the label of a `labeled` pull request, `inputs` the
/// `workflow_dispatch` inputs that are on.
fn selected(event: &str, label: &str, inputs: &[&str]) -> Vec<&'static str> {
    let on = |input: &str| inputs.contains(&input);
    let payload = serde_json::json!({
        "action": if label.is_empty() { "synchronize" } else { "labeled" },
        "label": {"name": label},
        "inputs": {
            "windows": on("windows"),
            "macos": on("macos"),
            "macos_intel": on("macos_intel"),
        },
    });
    platforms::select(event, &payload, &|_| true)
        .into_iter()
        .map(|platform| platform.name)
        .collect()
}

/// The condition of a job as the workflow spells it.
fn condition_of(job: &Job) -> TestResult<&str> {
    job.node["if"]
        .as_str()
        .ok_or_else(|| format!("job {} has no `if:`", job.name).into())
}

/// What follows each occurrence of `marker` in `text` up to the first character for which `stop`
/// is true: the labels after `label.name == '` and the matrix fields after `matrix.`.
fn after_marker(text: &str, marker: &str, stop: fn(char) -> bool) -> Vec<String> {
    text.split(marker)
        .skip(1)
        .map(|rest| rest.chars().take_while(|c| !stop(*c)).collect())
        .collect()
}

// AC: CE-08C.6
#[test]
fn the_platform_table_is_windows_macos_intel_and_linux() {
    let found: Vec<(&str, &str, &str, bool, &str)> = PLATFORMS
        .iter()
        .map(|p| (p.name, p.runner, p.checks, p.ui, p.browsers_path))
        .collect();
    assert_eq!(found, EXPECTED_PLATFORMS);
}

// AC: CE-08.1
#[test]
fn platforms_builds_and_tests_on_windows_and_macos() -> TestResult {
    // The Windows and the Apple silicon entries build with clippy and run the tests and the slow
    // tests; the matrix job runs the checks of its entry in the one gate command.
    for platform in PLATFORMS
        .iter()
        .filter(|p| !matches!(p.name, "macos-intel" | "linux"))
    {
        let checks = platform.check_list();
        for check in [Check::Clippy, Check::Test, Check::SlowTests] {
            assert!(
                checks.contains(&check),
                "{} does not run {}",
                platform.name,
                check.name()
            );
        }
    }
    // The clippy, lints and ac-trace checks run in the `checks` job of the called workflow, from
    // the `gate-checks` of the entry, in one gate command; the tests and the slow tests are the
    // build and the shards.
    for platform in PLATFORMS.iter().filter(|p| !p.gate_checks.is_empty()) {
        assert_eq!(
            platform.gate_checks, "clippy,lints,ac-trace",
            "{}",
            platform.name
        );
    }
    // Every platform runs `test`: the `build` job, which runs its doc tests, runs on every leg
    // (the release's Linux and Intel macOS included).
    for platform in &PLATFORMS {
        assert!(
            platform.check_list().contains(&Check::Test),
            "{} does not run test",
            platform.name
        );
    }
    let checks = called_job("checks")?;
    let gate = &checks.steps()?[2];
    assert_eq!(
        gate["run"].as_str(),
        Some(
            "flag=\"\"; if [ \"$EVERY\" = true ]; then flag=--every; fi; cargo xtask gate --only \"$CHECKS\" $flag"
        )
    );
    assert_eq!(
        string_map(&gate["env"])?,
        map(&[
            ("CHECKS", "${{ fromJSON(inputs.platform)['gate-checks'] }}"),
            ("EVERY", "${{ inputs.every }}")
        ])
    );
    // The same shell on every OS: the default of a Windows runner is not bash.
    assert_eq!(gate["shell"].as_str(), Some("bash"));
    Ok(())
}

/// The job of the called workflow with this key.
fn called_job(id: &str) -> TestResult<Job> {
    jobs(&workflow(CALLED_WORKFLOW)?)?
        .into_iter()
        .find(|job| job.id == id)
        .ok_or_else(|| format!("{CALLED_WORKFLOW} has no job {id}").into())
}

// AC: CE-08C.6, CE-08P.1
#[test]
fn platforms_runs_a_select_job_and_one_matrix_job() -> TestResult {
    let jobs = jobs(&workflow("platforms.yml")?)?;
    let found: Vec<(&str, &str)> = jobs
        .iter()
        .map(|job| (job.id.as_str(), job.name.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("select", SELECT_NAME),
            ("platform", PLATFORM_NAME),
            ("caches", "caches")
        ]
    );
    for job in jobs.iter().filter(|job| job.node["uses"].is_badvalue()) {
        assert_eq!(
            job.commands()?,
            commands_of("platforms.yml", &job.name),
            "{}",
            job.name
        );
    }

    let select = &jobs[0];
    assert_eq!(select.runs_on()?, "ubuntu-latest");
    assert_eq!(select.node["needs"], Yaml::BadValue);
    // A newer push cancels the `select` of the older push run, so the older `platform` job never
    // starts and cannot join its group after the newer one; a label run has its own group.
    let concurrency = &select.node["concurrency"];
    assert_eq!(
        concurrency["group"].as_str(),
        Some(
            "platforms-select-${{ github.event.pull_request.number || github.run_id }}-${{ github.event.action == 'labeled' && github.event.label.name || 'push' }}"
        )
    );
    assert_eq!(
        concurrency["cancel-in-progress"].as_str(),
        Some("${{ github.event_name == 'pull_request' }}")
    );
    let steps = select.steps()?;
    assert_eq!(steps[1]["uses"].as_str(), Some(XTASK_USES));
    assert_eq!(steps[2]["id"].as_str(), Some("select"));
    assert_eq!(steps[2]["run"].as_str(), Some(SELECT_COMMAND));
    assert_eq!(
        string_map(&select.node["outputs"])?,
        map(&[("matrix", "${{ steps.select.outputs.matrix }}")])
    );

    // The matrix job is a call of the per-OS workflow, with the entry as its input
    // (`platform_calls_os_checks_per_selected_os`).
    let platform = &jobs[1];
    assert_eq!(platform.node["needs"].as_str(), Some("select"));
    assert_eq!(condition_of(platform)?, PLATFORM_IF);
    let strategy = &platform.node["strategy"];
    assert_eq!(keys(strategy)?, set(&["fail-fast", "matrix"]));
    assert_eq!(strategy["fail-fast"].as_bool(), Some(false));
    assert_eq!(keys(&strategy["matrix"])?, set(&["include"]));
    assert_eq!(
        strategy["matrix"]["include"].as_str(),
        Some(PLATFORM_MATRIX)
    );
    Ok(())
}

// AC: CE-08C.6
#[test]
fn the_matrix_carries_every_property_of_a_platform() -> TestResult {
    // The called workflow reads exactly the fields a platform entry has, and each of them from the
    // entry: the runner, the cache key, the checks and the UI folders cannot be spelled in a
    // workflow, so they cannot differ from `PLATFORMS`.
    let entry = serde_json::to_value(&PLATFORMS[0])?;
    let fields: BTreeSet<String> = entry
        .as_object()
        .ok_or("a platform is not an object")?
        .keys()
        .cloned()
        .collect();
    // The caller passes the whole entry (`toJSON(matrix)`) and reads only its name; the called
    // workflow reads every other field from the entry it is given.
    let platforms_text = read(&workflow_path("platforms.yml"))?;
    let used_by_caller: BTreeSet<String> = after_marker(&platforms_text, "matrix.", |c| {
        !(c.is_ascii_alphanumeric() || c == '_' || c == '-')
    })
    .into_iter()
    .collect();
    assert_eq!(used_by_caller, set(&["name"]));
    assert!(platforms_text.contains("platform: ${{ toJSON(matrix) }}"));
    let os_checks_text = read(&workflow_path(CALLED_WORKFLOW))?;
    let used: BTreeSet<String> = after_marker(&os_checks_text, "fromJSON(inputs.platform)", |c| {
        c == '}' || c == ')' || c.is_whitespace()
    })
    .into_iter()
    .map(|rest| {
        rest.trim_start_matches('.')
            .trim_start_matches("['")
            .trim_end_matches("']")
            .to_owned()
    })
    .collect();
    // `checks` is spelled only through `gate-checks`: the platform's check list is the plan's.
    let mut expected = fields.clone();
    expected.remove("checks");
    assert_eq!(used, expected, "the entry fields the called workflow reads");
    // The shard matrix's `max-parallel` is the platform's `shards`, its `checks` job the
    // platform's `gate-checks`.
    assert!(os_checks_text.contains("max-parallel: ${{ fromJSON(inputs.platform).shards }}"));
    assert!(os_checks_text.contains("    if: fromJSON(inputs.platform)['gate-checks'] != ''"));
    Ok(())
}

// AC: CE-08C.6
#[test]
fn select_starts_no_job_for_another_label() -> TestResult {
    let select = platform_workflow_job("select")?;
    let condition = condition_of(&select)?;
    assert_eq!(condition, SELECT_IF);
    // Pin the text independent of the constant: the labels and the event it names.
    assert_eq!(
        after_marker(condition, "github.event.label.name == '", |c| c == '\''),
        ["windows", "macos"]
    );
    assert!(condition.starts_with(
        "github.event_name != 'pull_request' || github.event.action != 'labeled' || "
    ));
    // A label that starts no OS job starts no job at all, not even the xtask build; a push
    // always runs `select`, which answers from the scope.
    let runs = |event: &str, action: &str, label: &str| {
        event != "pull_request" || action != "labeled" || label == "windows" || label == "macos"
    };
    for label in ["windows", "macos", "macos-intel", "needs-jann", "approved"] {
        let expected = label == "windows" || label == "macos";
        assert_eq!(
            runs("pull_request", "labeled", label),
            expected,
            "label {label}"
        );
        assert_eq!(
            !selected("pull_request", label, &[]).is_empty(),
            expected,
            "label {label}"
        );
    }
    assert!(runs("schedule", "", "") && runs("workflow_dispatch", "", ""));
    assert!(runs("pull_request", "synchronize", ""));
    Ok(())
}

// AC: CE-08C.6, CE-08.12, CE-08P.1
#[test]
fn macos_runs_weekly_on_demand_by_label_and_on_every_push() -> TestResult {
    let on = &workflow("platforms.yml")?["on"];
    assert_eq!(
        keys(on)?,
        set(&["schedule", "workflow_dispatch", "pull_request"])
    );
    let schedule = on["schedule"].as_vec().ok_or("schedule is not a list")?;
    assert_eq!(schedule.len(), 1, "one schedule");
    // Monday, 04:00 UTC.
    assert_eq!(schedule[0]["cron"].as_str(), Some("0 4 * * 1"));
    assert_eq!(
        strings(&on["pull_request"]["types"])?,
        ["opened", "synchronize", "reopened", "labeled"]
    );

    let inputs = &on["workflow_dispatch"]["inputs"];
    assert_eq!(keys(inputs)?, set(&["windows", "macos", "macos_intel"]));
    for (input, default) in [
        ("windows", "true"),
        ("macos", "true"),
        ("macos_intel", "false"),
    ] {
        assert_eq!(inputs[input]["type"].as_str(), Some("boolean"), "{input}");
        assert_eq!(
            scalar(&inputs[input]["default"]).as_deref(),
            Some(default),
            "{input}"
        );
    }

    assert_eq!(selected("schedule", "", &[]), ["windows", "macos"]);
    assert_eq!(selected("workflow_dispatch", "", &["macos"]), ["macos"]);
    assert_eq!(selected("workflow_dispatch", "", &["windows"]), ["windows"]);
    assert_eq!(selected("pull_request", "macos", &[]), ["macos"]);
    assert_eq!(selected("pull_request", "windows", &[]), ["windows"]);
    Ok(())
}

// AC: CE-08C.6
#[test]
fn intel_runs_only_on_demand() -> TestResult {
    let intel = |event: &str, label: &str, inputs: &[&str]| {
        selected(event, label, inputs).contains(&"macos-intel")
    };
    assert!(!intel("schedule", "", &[]));
    assert!(!intel("pull_request", "", &[]));
    assert!(!intel("pull_request", "macos", &[]));
    assert!(!intel("pull_request", "macos-intel", &[]));
    assert!(!intel("workflow_dispatch", "", &["macos"]));
    assert!(intel("workflow_dispatch", "", &["macos_intel"]));
    // Its input is off unless asked for.
    let on = &workflow("platforms.yml")?["on"];
    assert_eq!(
        scalar(&on["workflow_dispatch"]["inputs"]["macos_intel"]["default"]).as_deref(),
        Some("false")
    );
    Ok(())
}

// AC: CE-08C.6, CE-08P.1
#[test]
fn a_newer_run_cancels_the_older_one_of_the_same_pr_and_os() -> TestResult {
    let job = platform_workflow_job("platform")?;
    let concurrency = &job.node["concurrency"];
    // Per pull request and per OS, so labels of two OSes do not cancel each other.
    assert_eq!(
        concurrency["group"].as_str(),
        Some(
            "platforms-${{ github.event.pull_request.number || github.run_id }}-${{ matrix.name }}"
        )
    );
    // Only a pull request run is cancelled: a schedule or manual run has its own run id.
    assert_eq!(
        concurrency["cancel-in-progress"].as_str(),
        Some("${{ github.event_name == 'pull_request' }}")
    );
    Ok(())
}

// AC: CE-08.2
#[test]
fn engine_free_runs_on_every_pr() -> TestResult {
    let ci = workflow("ci.yml")?;
    assert!(
        keys(&ci["on"])?.contains("pull_request"),
        "ci.yml does not run on pull requests"
    );
    assert!(
        ci_checks()?.contains(&Check::EngineFree),
        "no ci job runs engine-free"
    );
    Ok(())
}

// AC: CE-08.3
#[test]
fn required_contexts_are_pr_jobs() -> TestResult {
    // Every job name is used once; the required ones are every job except the links of the
    // slow-test chain that only feed `slow-tests`.
    let mut names = BTreeSet::new();
    let mut contexts = BTreeSet::new();
    for file in PR_WORKFLOWS {
        for job in jobs(&workflow(file)?)? {
            assert!(
                names.insert(job.name.clone()),
                "{file}: the job name {} is used twice, and a status check has one job",
                job.name
            );
            let required = file != "ci.yml" || ci_job(&job.name).is_none_or(|known| known.required);
            if required {
                contexts.insert(job.name.clone());
            }
        }
    }

    let required = required_contexts_from_gate_md(&read("docs/gate.md")?);
    assert_eq!(
        contexts, required,
        "the jobs are not the checks of docs/gate.md §1"
    );

    let ruleset: serde_json::Value = serde_json::from_str(&read("gate/ruleset-main.json")?)?;
    let rules = ruleset["rules"]
        .as_array()
        .ok_or("the ruleset has no rules")?;
    let status_checks = rules
        .iter()
        .find(|rule| rule["type"] == "required_status_checks")
        .ok_or("the ruleset has no required_status_checks rule")?;
    let checks = status_checks["parameters"]["required_status_checks"]
        .as_array()
        .ok_or("required_status_checks is not a list")?;
    let in_ruleset: BTreeSet<String> = checks
        .iter()
        .map(|check| {
            let context = check["context"].as_str().ok_or("a check has no context")?;
            Ok(context.to_owned())
        })
        .collect::<TestResult<_>>()?;
    assert_eq!(
        contexts, in_ruleset,
        "the jobs are not the contexts of gate/ruleset-main.json"
    );
    Ok(())
}

/// The check and the job of every row of the first table of `docs/gate.md` §1, read through
/// `xtask::markdown`.
fn gate_md_check_rows() -> TestResult<Vec<(String, String)>> {
    let gate_md = read("docs/gate.md")?;
    let sections = markdown::sections(&gate_md, 2);
    let section = sections
        .iter()
        .find(|section| section.heading.text.starts_with("1."))
        .ok_or("docs/gate.md has no §1")?;
    let tables = markdown::tables(section.body);
    let table = tables.first().ok_or("docs/gate.md §1 has no table")?;
    let column = |name: &str| {
        table
            .header
            .iter()
            .position(|cell| cell == name)
            .ok_or_else(|| format!("the table of docs/gate.md §1 has no column {name}"))
    };
    let (check, job) = (column("Check")?, column("Job")?);
    table
        .rows
        .iter()
        .map(|row| match (row.get(check), row.get(job)) {
            (Some(check), Some(job)) => Ok((check.clone(), job.clone())),
            _ => Err(format!("a row of docs/gate.md §1 has no check or job: {row:?}").into()),
        })
        .collect()
}

// AC: CE-08.3
// AC: CE-08S.6
#[test]
fn gate_md_names_the_job_that_runs_each_check() -> TestResult {
    let rows = gate_md_check_rows()?;

    // The table lists every check of the gate and every pull-request check once, and nothing
    // else.
    let mut listed: Vec<String> = rows.iter().map(|(check, _)| check.clone()).collect();
    let mut expected: Vec<String> = GATE_ORDER
        .iter()
        .filter(|check| **check != Check::Tools)
        .chain(PR_ONLY.iter())
        .map(|check| check.name().to_owned())
        .collect();
    listed.sort();
    expected.sort();
    assert_eq!(
        listed, expected,
        "the Check column of docs/gate.md §1 is not the checks of the gate and the PR checks"
    );

    // The job of each row runs that check: a `ci.yml` job by the selection of its command, `pr`
    // by the checks of `cargo xtask pr`, `approval` only the approval.
    let ci = jobs(&workflow("ci.yml")?)?;
    for (name, job_name) in &rows {
        let check = Check::from_name(name).ok_or_else(|| format!("`{name}` is no check"))?;
        let runs = match job_name.as_str() {
            "pr" => PR_CHECKS.contains(&check),
            "approval" => check == Check::Approval,
            _ => {
                let job = &ci[index_of(&ci, job_name)?];
                selection_of(&job.gate_command()?)?
                    .checks()
                    .contains(&check)
            }
        };
        assert!(
            runs,
            "docs/gate.md §1 says the job {job_name} runs {name}, and it does not"
        );
    }
    Ok(())
}

// AC: CE-08.4
#[test]
fn every_job_runs_only_its_command_on_its_runner() -> TestResult {
    for (file, job) in all_jobs()? {
        let name = &job.name;
        assert_eq!(
            job.commands()?,
            commands_of(file, name),
            "{file}: job {name} runs more or other than its check"
        );
        let runner = match cached_xtask_command(name) {
            Some(_) => "ubuntu-latest",
            None => runner_for(file, name),
        };
        assert_eq!(job.runs_on()?, runner, "{file}: job {name}");

        let kinds = job
            .steps()?
            .iter()
            .map(step_kind)
            .collect::<TestResult<Vec<_>>>()?;
        let expected: &[&str] = match (file, name.as_str()) {
            (_, "approval") => &["checkout", "checkout", "xtask", "setup", "run"],
            // The pruning of caches runs the cached xtask, as `pr` does.
            (_, "pr" | "settings" | "caches") | ("platforms.yml", SELECT_NAME) => {
                &["checkout", "xtask", "run"]
            }
            ("ci.yml", "coverage") => &["checkout", "setup", "cache-restore", "run", "cache-save"],
            // The question whether `ui` is needed, then the set-up of the UI, then the check.
            ("ci.yml", "ui") => &["checkout", "xtask", "run", "ui", "run"],
            // The toolchain for `cargo metadata`, the plan, then the lookup of a cached pass.
            ("ci.yml", "slow-plan") => &["checkout", "xtask", "run", "run", "cache-restore"],
            // The build, then the archive and the expected tests as artifacts.
            ("ci.yml", "slow-build") => &["checkout", "setup", "run", "upload", "upload"],
            // nextest at its pin, the archive, the shard, its report.
            ("ci.yml", SHARD_NAME) => &[
                "checkout", "xtask", "run", "install", "download", "run", "upload",
            ],
            // The marker on a hit, the expected tests and the reports, the verdict, the store.
            ("ci.yml", "slow-tests") => &[
                "checkout",
                "xtask",
                "cache-restore",
                "download",
                "download",
                "run",
                "cache-save",
            ],
            (RELEASE_PLZ, _) => RELEASE_PLZ_STEPS
                .iter()
                .find(|(job, _)| job == name)
                .map(|(_, kinds)| *kinds)
                .ok_or_else(|| format!("{file}: no job {name} is expected"))?,
            (RELEASE, _) => RELEASE_STEPS
                .iter()
                .find(|(job, _)| job == name)
                .map(|(_, kinds)| *kinds)
                .ok_or_else(|| format!("{file}: no job {name} is expected"))?,
            _ => &["checkout", "setup", "run"],
        };
        assert_eq!(kinds, expected, "{file}: the steps of job {name}");
    }

    // The two checkouts of `approval` (D3): the base commit with its history, and, only while
    // the base has no xtask, the head of the pull request.
    let approval = jobs(&workflow("approval.yml")?)?;
    let steps = approval[index_of(&approval, "approval")?].steps()?;
    let base = &steps[0]["with"];
    assert_eq!(
        base["ref"].as_str(),
        Some("${{ github.event.pull_request.base.sha }}")
    );
    assert_eq!(base["fetch-depth"].as_i64(), Some(0));
    assert_eq!(
        steps[0]["if"],
        Yaml::BadValue,
        "the base checkout always runs"
    );
    let head = &steps[1]["with"];
    assert_eq!(
        head["ref"].as_str(),
        Some("${{ github.event.pull_request.head.sha }}")
    );
    assert_eq!(head["fetch-depth"].as_i64(), Some(0));
    assert_eq!(steps[1]["if"].as_str(), Some(APPROVAL_FALLBACK_IF));
    // Then xtask: the cached-xtask action where the checkout has one, else a build through the
    // checkout's own setup action, which bases older than P50 have.
    assert_eq!(steps[2]["uses"].as_str(), Some(XTASK_USES));
    assert_eq!(steps[2]["if"].as_str(), Some(APPROVAL_XTASK_IF));
    assert_eq!(steps[3]["uses"].as_str(), Some(SETUP_USES));
    assert_eq!(steps[3]["if"].as_str(), Some(APPROVAL_BUILD_IF));
    // `cargo xtask approval` fetches the pull request refs with `git fetch origin`, which needs
    // the credentials the checkout leaves behind.
    for step in &steps[..2] {
        assert_eq!(
            step["with"]["persist-credentials"],
            Yaml::BadValue,
            "a checkout of the approval job changes persist-credentials"
        );
    }
    Ok(())
}

/// What the workflow files may spell at their top level. A `defaults:` there would change every
/// command below it; the `env:` is pinned by `ci_builds_carry_line_tables`.
const WORKFLOW_KEYS: [&str; 6] = ["name", "on", "env", "permissions", "concurrency", "jobs"];

/// What a job may spell. Left out on purpose: `continue-on-error` (a failed check passes),
/// `defaults` (another shell or folder), `strategy` and `needs` (a job that is skipped or
/// tolerated), `container`, `services` and `concurrency` (a job that a newer run cancels).
const JOB_KEYS: [&str; 6] = [
    "name",
    "runs-on",
    "timeout-minutes",
    "permissions",
    "if",
    "steps",
];

/// What a job of the slow-test chain of `ci.yml` may spell: the keys of [`JOB_KEYS`] and `needs`,
/// `outputs` and `strategy` (the shard matrix), which `the_slow_jobs_chain_plan_build_shard_verdict`
/// pins. Its conditions are [`job_condition`]; the required check of the chain, `slow-tests`,
/// runs `always()` and reports a skipped or failed job before it as red.
const CHAIN_JOB_KEYS: [&str; 9] = [
    "name",
    "runs-on",
    "timeout-minutes",
    "permissions",
    "if",
    "steps",
    "needs",
    "outputs",
    "strategy",
];

/// What a job of `platforms.yml` may spell: the keys of [`JOB_KEYS`] and `concurrency` (the
/// cancelling of an older label run), `needs`, `strategy` (the matrix) and `outputs` (the matrix
/// that `select` hands on), and `uses` and `with` (the call of `os-checks.yml`), which
/// `a_newer_label_run_cancels_the_older_one`, `platforms_runs_a_select_job_and_one_matrix_job` and
/// `platform_calls_os_checks_per_selected_os` pin. Those jobs are not required checks.
const PLATFORM_JOB_KEYS: [&str; 12] = [
    "name",
    "runs-on",
    "timeout-minutes",
    "permissions",
    "if",
    "steps",
    "concurrency",
    "needs",
    "strategy",
    "outputs",
    "uses",
    "with",
];

/// What a job of `release-plz.yml` may spell: the keys of [`JOB_KEYS`], `needs` (the release PR
/// after the tag) and `concurrency` (the PR jobs never write at once), which
/// `release_plz_runs_release_then_the_release_pr_on_main` pins. Those jobs are not required
/// checks.
const RELEASE_PLZ_JOB_KEYS: [&str; 8] = [
    "name",
    "runs-on",
    "timeout-minutes",
    "permissions",
    "if",
    "steps",
    "concurrency",
    "needs",
];

/// What a job of `release.yml` may spell: the keys of [`JOB_KEYS`], `needs` (every job waits for
/// the one before it), `strategy` (the matrices of `test` and `build`), `outputs` (the plan), and
/// `uses` and `with` (the `test` job calls `os-checks.yml`), which
/// `release_tests_every_os_before_it_builds` pins. No job of it has a `concurrency`: the
/// workflow's own one decides. Those jobs are not required checks.
const RELEASE_JOB_KEYS: [&str; 11] = [
    "name",
    "runs-on",
    "timeout-minutes",
    "permissions",
    "if",
    "steps",
    "needs",
    "strategy",
    "outputs",
    "uses",
    "with",
];

/// The condition of a job of `release.yml`: `plan` waits for the label, `publish` for a tag;
/// every other job follows them through `needs`.
fn release_job_condition(job: &str) -> Option<&'static str> {
    match job {
        "plan" => Some(RELEASE_PLAN_IF),
        "publish" => Some(RELEASE_PUBLISH_IF),
        _ => None,
    }
}

/// What a step of a job may spell. `env` is the token of the two steps that call GitHub, which
/// `token_reaches_only_the_steps_that_call_github` pins. `id` names the step whose output the
/// conditions of the `ui` steps read. Left out on purpose: `continue-on-error`,
/// `working-directory` and `timeout-minutes`. `shell` only where [`step_has_shell`] allows it
/// (the steps of `os-checks.yml`, which runs on every OS, are all `bash`, pinned by
/// `os_checks.rs`).
const STEP_KEYS: [&str; 7] = ["uses", "with", "run", "if", "env", "id", "shell"];

/// Whether a step may spell `shell`: the command steps of a build job of `release.yml` run `bash`:
/// the Windows runner's default is PowerShell, and one script packs the archive on every OS.
fn step_has_shell(file: &str, job: &str, position: usize) -> bool {
    (file, job) == (RELEASE, RELEASE_BUILD) && (1..=4).contains(&position)
}

/// What a step of the setup action may spell on top of the keys of a job's step. `env` hands the
/// `gui-packages` input to the step that asks `xtask needs`, which `setup_installs_packages_from_the_list`
/// pins.
const SETUP_STEP_KEYS: [&str; 8] = ["name", "id", "uses", "with", "run", "shell", "if", "env"];

/// The condition of the step of the setup action that saves the built xtask.
const SAVE_XTASK_IF: &str = concat!("inputs.save-xtask == 'true' && (", saves!(), ")");

/// The condition of the step of the setup action that asks whether the run needs the packages:
/// the job passes the checks that build.
const ASK_IF: &str = "inputs.gui-packages != 'false'";

/// The condition of the steps of the setup action that install the Linux packages of the GUI: the
/// job asks for them and `xtask needs` says the run needs its checks.
const GUI_IF: &str = "inputs.gui-packages != 'false' && steps.needs.outputs.needed == 'true'";

/// The condition of the step that saves the packages: the job saves its build cache, the run is a
/// push to `main` or the schedule, and the restore found nothing.
const GUI_SAVE_IF: &str = concat!(
    "inputs.gui-packages != 'false' && steps.needs.outputs.needed == 'true' && \
     inputs.save-cache == 'true' && (",
    saves!(),
    ") && steps.packages.outputs.cache-hit != 'true'"
);

/// The condition of the checkout of the head of the pull request in `approval`, which runs only
/// while the base commit has no xtask.
const APPROVAL_FALLBACK_IF: &str = "hashFiles('xtask/Cargo.toml') == ''";

/// The condition of the step of `approval` that takes the cached xtask: only where the checkout
/// has the cached-xtask action.
const APPROVAL_XTASK_IF: &str = "hashFiles('.github/actions/xtask/action.yml') != ''";

/// The condition of the step of `approval` that builds xtask with the checkout's setup action
/// instead: bases older than P50 have no cached-xtask action.
const APPROVAL_BUILD_IF: &str = "hashFiles('.github/actions/xtask/action.yml') == ''";

/// The condition of the step that saves the coverage baseline cache.
const COVERAGE_SAVE_IF: &str = "github.event_name == 'push' && github.ref == 'refs/heads/main'";

/// The conditions of the steps of the workflows that have an `if:`, by the position of the step.
/// Two kinds of step may carry one: the head checkout of `approval` and its two ways to get
/// xtask; and the step that sets up the UI in the jobs that run `ui`, which waits for the answer
/// of `xtask needs ui` and for `editor-ui/`. The check step of the `ui` job has none: `xtask ui`
/// applies the scope itself and writes "not needed" for a change that touches no code, so the
/// job always reports its verdict. Every other step of every job has none, so no condition can
/// skip a check.
fn step_condition(file: &str, job: &str, position: usize) -> Option<&'static str> {
    match (file, job, position) {
        ("approval.yml", "approval", 1) => Some(APPROVAL_FALLBACK_IF),
        ("approval.yml", "approval", 2) => Some(APPROVAL_XTASK_IF),
        ("approval.yml", "approval", 3) => Some(APPROVAL_BUILD_IF),
        // The set-up of the UI after the question. The check step of the `ui` job has no
        // condition: it always runs and reports its verdict.
        ("ci.yml", "ui", 3) => Some(UI_EXISTS_IF),
        // The baseline cache of `coverage` is saved by a push to `main` only.
        ("ci.yml", "coverage", 4) => Some(COVERAGE_SAVE_IF),
        // The slow-test chain: the lookup only when the plan asks for one; the report of a shard
        // also after a failed run; the marker on a hit, what the build left only after a build,
        // and the store only when the verdict stores and the hash is known.
        ("ci.yml", "slow-plan", 4) => Some(LOOKUP_IF),
        ("ci.yml", SHARD_NAME, 6) => Some(ALWAYS),
        ("ci.yml", "slow-tests", 2) => Some(HIT_IF),
        ("ci.yml", "slow-tests", 3 | 4) => Some(BUILT_IF),
        ("ci.yml", "slow-tests", 6) => Some(STORE_IF),
        // The changelog half of `release-pr` runs only when release-plz has a release PR.
        (RELEASE_PLZ, "release-pr", 4..=7) => Some(RELEASE_PR_EXISTS_IF),
        // release-plz on a dry run only, the notes on a tag only, the section on a dry run only.
        (RELEASE, "plan", 2..=4) => Some(RELEASE_DRY_RUN_IF),
        (RELEASE, "plan", 6) => Some(RELEASE_ON_TAG_IF),
        (RELEASE, "assemble", 2) => Some(RELEASE_ASSEMBLE_DRY_RUN_IF),
        _ => None,
    }
}

/// The keys of a mapping that are not in `allowed`.
fn unexpected_keys(node: &Yaml, allowed: &[&str]) -> TestResult<Vec<String>> {
    Ok(keys(node)?
        .into_iter()
        .filter(|key| !allowed.contains(&key.as_str()))
        .collect())
}

// AC: CE-08.3, CE-08.4
#[test]
fn no_key_lets_a_job_pass_while_xtask_fails() -> TestResult {
    for file in ALL_WORKFLOWS {
        let workflow = workflow(file)?;
        assert_eq!(
            unexpected_keys(&workflow, &WORKFLOW_KEYS)?,
            Vec::<String>::new(),
            "{file}: a key at the top of the workflow that no check needs"
        );
        for job in jobs(&workflow)? {
            let name = &job.name;
            let chained = file == "ci.yml" && ci_job(name).is_some_and(|known| known.chained);
            let allowed: &[&str] = if file == "platforms.yml" {
                &PLATFORM_JOB_KEYS
            } else if file == RELEASE_PLZ {
                &RELEASE_PLZ_JOB_KEYS
            } else if file == RELEASE {
                &RELEASE_JOB_KEYS
            } else if chained {
                &CHAIN_JOB_KEYS
            } else {
                &JOB_KEYS
            };
            assert_eq!(
                unexpected_keys(&job.node, allowed)?,
                Vec::<String>::new(),
                "{file}: job {name} has keys that can make it pass while xtask fails, or run \
                 somewhere else than the root of the repository"
            );
            // The only job-level conditions are the label and event conditions of the
            // `platforms` jobs and the event conditions of the `release-plz` jobs, which are not
            // required checks, and those of the slow-test chain. Of the release jobs, `plan` and
            // `publish` have theirs.
            if file == "platforms.yml" || file == RELEASE_PLZ {
                assert!(
                    !job.node["if"].is_badvalue(),
                    "{file}: job {name}: a platforms or release-plz job has an `if:`"
                );
            } else if file == RELEASE {
                assert_eq!(
                    job.node["if"].as_str(),
                    release_job_condition(name),
                    "{file}: job {name}: only plan and publish have an `if:`"
                );
            } else {
                assert_eq!(
                    job.node["if"].as_str(),
                    job_condition(file, name),
                    "{file}: job {name}: only the platforms and release-plz jobs and the slow-test \
                     chain have an `if:`"
                );
            }
            // The token goes to two steps, never to a job: see the token test. A call has no
            // steps.
            if !job.node["uses"].is_badvalue() {
                continue;
            }
            for (position, step) in job.steps()?.iter().enumerate() {
                assert_eq!(
                    unexpected_keys(step, &STEP_KEYS)?,
                    Vec::<String>::new(),
                    "{file}: job {name}, step {position}: keys that can make the step pass while \
                     xtask fails, or run it somewhere else than the root of the repository"
                );
                assert!(
                    step["shell"].is_badvalue() || step_has_shell(file, name, position),
                    "{file}: job {name}, step {position}: only the command steps of a release \
                     build have a `shell:`"
                );
                assert_eq!(
                    step["if"].as_str(),
                    step_condition(file, name, position),
                    "{file}: job {name}, step {position}: only the head checkout of approval and its \
                     two ways to get xtask, and the set-up of the UI have an `if:`; the check \
                     step of the ui job always runs"
                );
            }
        }
    }
    // The called workflow gets the same allow-lists, `shell` included for every step (every `run:`
    // of it is `bash`, pinned by `os_checks.rs`): no `continue-on-error`, `working-directory` or
    // `defaults` anywhere in it.
    let called = workflow(CALLED_WORKFLOW)?;
    assert_eq!(
        unexpected_keys(&called, &["name", "on", "env", "jobs"])?,
        Vec::<String>::new(),
        "{CALLED_WORKFLOW}: a key at the top of the workflow that no check needs"
    );
    for job in jobs(&called)? {
        assert_eq!(
            unexpected_keys(&job.node, &CHAIN_JOB_KEYS)?,
            Vec::<String>::new(),
            "{CALLED_WORKFLOW}: job {} has keys that can make it pass while xtask fails",
            job.name
        );
        for (position, step) in job.steps()?.iter().enumerate() {
            assert_eq!(
                unexpected_keys(step, &STEP_KEYS)?,
                Vec::<String>::new(),
                "{CALLED_WORKFLOW}: job {}, step {position}: keys that can make the step pass                  while xtask fails",
                job.name
            );
        }
    }
    Ok(())
}

/// The local actions, and the steps of each that carry a condition, by position, with that
/// condition. Every other step of them runs always: a condition anywhere else could skip a check.
const LOCAL_ACTIONS: [(&str, &[(usize, &str)]); 4] = [
    (
        SETUP_ACTION,
        &[
            (4, SAVE_XTASK_IF),
            (5, ASK_IF),
            (6, GUI_IF),
            (7, GUI_IF),
            (8, GUI_IF),
            (9, GUI_IF),
            (10, GUI_SAVE_IF),
        ],
    ),
    (XTASK_ACTION, &[(1, BUILD_ON_MISS_IF)]),
    (
        UI_ACTION,
        &[(5, UI_DEPS_IF), (6, UI_NO_DEPS_IF), (7, UI_SAVE_IF)],
    ),
    (CHANGELOG_ACTION, &[]),
];

// AC: CE-08.3, CE-08.4
#[test]
fn no_key_lets_a_step_of_a_local_action_fail_silently() -> TestResult {
    for (file, _) in LOCAL_ACTIONS {
        let action = parse(file)?;
        // The inputs of the setup action are pinned by
        // `setup_action_passes_the_cache_inputs_to_rust_cache`; the xtask action has none.
        assert_eq!(
            unexpected_keys(&action, &["name", "description", "inputs", "runs"])?,
            Vec::<String>::new(),
            "{file} has a key it does not need"
        );
        assert_eq!(
            unexpected_keys(&action["runs"], &["using", "steps"])?,
            Vec::<String>::new(),
            "{file}: the runs has a key it does not need"
        );
        for (position, step) in action["runs"]["steps"]
            .as_vec()
            .ok_or_else(|| format!("{file} has no steps"))?
            .iter()
            .enumerate()
        {
            assert_eq!(
                unexpected_keys(step, &SETUP_STEP_KEYS)?,
                Vec::<String>::new(),
                "{file}, step {position}: keys that can make the step pass when it fails (such as \
                 `continue-on-error`), skip it or run it elsewhere than the root of the repository"
            );
        }
    }
    Ok(())
}

// AC: CE-08.3
#[test]
fn no_step_condition_except_the_cache_ones() -> TestResult {
    for (file, conditions) in LOCAL_ACTIONS {
        let parsed = parse(file)?;
        let steps = parsed["runs"]["steps"]
            .as_vec()
            .ok_or_else(|| format!("{file} has no steps"))?;
        for (position, step) in steps.iter().enumerate() {
            let expected = conditions
                .iter()
                .find(|(at, _)| *at == position)
                .map(|(_, condition)| *condition);
            assert_eq!(
                step["if"].as_str(),
                expected,
                "{file}, step {position}: only the steps that save the xtask, build it on a miss \
                 or install the Linux packages have an `if:`"
            );
        }
        for (position, _) in conditions {
            assert!(
                position < &steps.len(),
                "{file} has no step {position} for its condition"
            );
        }
    }
    Ok(())
}

/// The minutes a job may run before GitHub cancels it. The default is six hours. The jobs of
/// `ci.yml` and `platforms.yml` have their own: a platform job builds once and runs its checks,
/// slow tests included, one after the other.
fn timeout_of(file: &str, name: &str) -> TestResult<i64> {
    let known = match (file, name) {
        ("ci.yml", _) => ci_job(name).map(|job| job.timeout),
        // These run a binary `main` cached, so a label change is checked in seconds; release-plz
        // reads `cargo metadata` and git and calls GitHub, and nothing builds. The release's plan,
        // checksums, notes and upload take xtask from the cache too.
        ("pr.yml", "pr")
        | ("approval.yml", "approval")
        | ("settings.yml", "settings")
        | ("platforms.yml", SELECT_NAME | "caches")
        | (RELEASE_PLZ, "release" | "release-pr" | "changelog")
        | (RELEASE, "plan" | "assemble" | "publish") => Some(15),
        // A cold release build; on macOS two of them.
        (RELEASE, RELEASE_BUILD) => Some(60),
        _ => None,
    };
    known.ok_or_else(|| format!("{file}: job {name} has no expected timeout").into())
}

// AC: CE-08.3, CE-08.4
#[test]
fn every_job_has_a_timeout() -> TestResult {
    for (file, job) in all_jobs()? {
        let expected = timeout_of(file, &job.name)?;
        assert_eq!(
            job.node["timeout-minutes"].as_i64(),
            Some(expected),
            "{file}: job {} has no `timeout-minutes` of {expected}, and a hung job runs for six \
             hours",
            job.name
        );
    }
    Ok(())
}

#[test]
fn required_jobs_always_report() -> TestResult {
    for file in PR_WORKFLOWS {
        let workflow = workflow(file)?;
        let on = &workflow["on"];
        assert!(
            keys(on)?.contains("pull_request"),
            "{file} has no pull_request trigger"
        );
        if on["pull_request"].is_hash() {
            let found = keys(&on["pull_request"])?;
            for filter in [
                "paths",
                "paths-ignore",
                "branches",
                "branches-ignore",
                "tags",
                "tags-ignore",
            ] {
                assert!(
                    !found.contains(filter),
                    "{file}: pull_request filters on {filter}, so a required check can be missing"
                );
            }
        }
        for job in jobs(&workflow)? {
            // A required job has no condition, or `always()` (`slow-tests`, which then reports
            // for the jobs it waits for). The other links of the slow-test chain may be skipped.
            let required = file != "ci.yml" || ci_job(&job.name).is_none_or(|known| known.required);
            if required {
                assert!(
                    job.node["if"].is_badvalue() || job.node["if"].as_str() == Some(ALWAYS),
                    "{file}: job {} can be skipped, and a skipped check is not a passed one",
                    job.name
                );
            }
            // The workflow's own `concurrency` decides which run is cancelled (see
            // `triggers_and_concurrency_follow_the_spec`); a job-level one could cancel a required
            // check that the workflow keeps.
            assert_eq!(
                job.node["concurrency"],
                Yaml::BadValue,
                "{file}: job {} has a `concurrency` of its own",
                job.name
            );
        }
    }
    Ok(())
}

#[test]
fn no_pull_request_target_and_least_privilege() -> TestResult {
    // The called workflow declares none and inherits its caller's token, which
    // `os_checks_has_no_concurrency_and_requests_no_statuses` pins.
    assert!(!read(&workflow_path(CALLED_WORKFLOW))?.contains("pull_request_target"));
    for file in ALL_WORKFLOWS {
        let workflow = workflow(file)?;
        let triggers = keys(&workflow["on"])?;
        assert!(
            !triggers.contains("pull_request_target"),
            "{file} runs on pull_request_target, with a token and secrets for fork code"
        );
        assert_eq!(
            string_map(&workflow["permissions"])?,
            map(&[("contents", "read")]),
            "{file}: the top-level permissions"
        );
        for job in jobs(&workflow)? {
            if file == "approval.yml" && job.name == "approval" {
                // It labels and comments on the pull request, and nothing else.
                assert_eq!(
                    string_map(&job.node["permissions"])?,
                    map(&[
                        ("contents", "read"),
                        ("pull-requests", "write"),
                        ("issues", "write"),
                    ]),
                    "the permissions of the approval job"
                );
            } else if file == "settings.yml" && job.name == "settings" {
                // A job-level `permissions:` replaces the top-level one and sets every scope it
                // does not name to none. The drift check lists the labels of the repository,
                // which needs `issues: read` in a private repository. It reads, and writes
                // nothing.
                assert_eq!(
                    string_map(&job.node["permissions"])?,
                    map(&[("contents", "read"), ("issues", "read")]),
                    "the permissions of the settings job"
                );
            } else if job.name == "caches" {
                // Deleting a cache entry needs `actions: write`; the job reads the checkout and
                // nothing else.
                assert_eq!(
                    string_map(&job.node["permissions"])?,
                    map(&[("actions", "write"), ("contents", "read")]),
                    "{file}: the permissions of the caches job"
                );
            } else if file == "platforms.yml" && job.name == PLATFORM_NAME {
                // The matrix job writes its result as a commit status; `statuses: write` is the
                // only scope it adds, and the select job keeps the top-level permissions.
                assert_eq!(
                    string_map(&job.node["permissions"])?,
                    map(&[("contents", "read"), ("statuses", "write")]),
                    "the permissions of the matrix job"
                );
            } else if file == RELEASE && job.name == RELEASE_TEST {
                // The calls of `os-checks.yml` run the code of the repository and only read; their
                // jobs may not ask for more than this.
                assert_eq!(
                    string_map(&job.node["permissions"])?,
                    map(&[("contents", "read")]),
                    "the permissions of the release's test job"
                );
            } else if file == RELEASE && job.name == "publish" {
                // It attests the archives and creates the GitHub Release, and nothing else:
                // `id-token` signs the attestation, `attestations` stores it. The jobs before it,
                // which run the code of the repository, keep the top-level `contents: read`.
                assert_eq!(
                    string_map(&job.node["permissions"])?,
                    map(&[
                        ("attestations", "write"),
                        ("contents", "write"),
                        ("id-token", "write"),
                    ]),
                    "the permissions of the publish job"
                );
            } else {
                assert_eq!(
                    job.node["permissions"],
                    Yaml::BadValue,
                    "{file}: job {} sets permissions, and only approval, settings, caches, the matrix job of platforms and the test and publish jobs of release may",
                    job.name
                );
            }
        }
    }
    Ok(())
}

/// The step of each job that calls GitHub, the only one that gets the token.
const TOKEN_STEPS: [(&str, &str); 3] = [
    ("caches", PRUNE_CACHES),
    ("approval", "target/xtask-bin/debug/xtask --root . approval"),
    (
        "settings",
        "target/xtask-bin/debug/xtask --root . github check",
    ),
];

#[test]
fn token_reaches_only_the_steps_that_call_github() -> TestResult {
    for (file, job) in all_jobs()? {
        assert_eq!(
            job.node["env"],
            Yaml::BadValue,
            "{file}: job {} has an env, and the token is given to the steps that need it",
            job.name
        );
        for (position, step) in job.steps()?.iter().enumerate() {
            if file == RELEASE_PLZ
                && RELEASE_PLZ_TOKEN_STEPS.contains(&(job.name.as_str(), position))
            {
                assert_eq!(
                    string_map(&step["env"])?,
                    release_plz_token_env(&job.name, position),
                    "{file}: job {}, step {position}: the env of a step that gets the App token",
                    job.name
                );
                continue;
            }
            if file == RELEASE {
                let expected = release_step_env(&job.name, position);
                assert_eq!(
                    step["env"]
                        .as_hash()
                        .map(|_| string_map(&step["env"]))
                        .transpose()?,
                    expected,
                    "{file}: job {}, step {position}: the env of a release step",
                    job.name
                );
                continue;
            }
            let calls_github = TOKEN_STEPS
                .iter()
                .any(|(name, run)| job.name == *name && step["run"].as_str() == Some(run));
            // The steps of the slow-test chain that read their matrix entry or the jobs before
            // them get those values through `env`, and no token.
            let slow_env: Option<&[(&str, &str)]> = match (file, job.name.as_str()) {
                ("ci.yml", SHARD_NAME) if step["run"].as_str() == Some(SLOW_SHARD) => {
                    Some(&SHARD_ENV)
                }
                ("ci.yml", "slow-tests") if step["run"].as_str() == Some(SLOW_VERDICT) => {
                    Some(&VERDICT_ENV)
                }
                _ => None,
            };
            if let Some(expected) = slow_env {
                assert_eq!(
                    string_map(&step["env"])?,
                    map(expected),
                    "{file}: job {}, step {position}: the env of a slow-test step",
                    job.name
                );
            } else if calls_github {
                assert_eq!(
                    string_map(&step["env"])?,
                    map(&[("GH_TOKEN", TOKEN)]),
                    "{file}: job {}, step {position}: the env of a step that calls GitHub",
                    job.name
                );
            } else {
                assert_eq!(
                    step["env"],
                    Yaml::BadValue,
                    "{file}: job {}, step {position} has an env, and only the steps that call \
                     GitHub need the token",
                    job.name
                );
            }
        }
    }
    Ok(())
}

/// The steps of the called workflow that call GitHub: the two that write the commit status. Only
/// they get the token, and no other step or job of it names `github.token` or `GH_TOKEN`.
#[test]
fn the_called_workflow_gives_the_token_only_to_its_status_steps() -> TestResult {
    for job in jobs(&workflow(CALLED_WORKFLOW)?)? {
        assert_eq!(job.node["env"], Yaml::BadValue, "{}: a job env", job.name);
        for (position, step) in job.steps()?.iter().enumerate() {
            let writes_status = step["run"]
                .as_str()
                .is_some_and(|run| run.starts_with("gh api ") || run.contains("; gh api "));
            let env = if step["env"].is_badvalue() {
                BTreeMap::new()
            } else {
                string_map(&step["env"])?
            };
            assert_eq!(
                env.get("GH_TOKEN").map(String::as_str),
                writes_status.then_some(TOKEN),
                "{CALLED_WORKFLOW}: job {}, step {position}: only a status step has the token",
                job.name
            );
            assert!(
                step["with"].is_badvalue()
                    || !format!("{:?}", step["with"]).contains("github.token"),
                "{CALLED_WORKFLOW}: job {}, step {position}: the token goes to an action",
                job.name
            );
        }
    }
    Ok(())
}

// AC: CE-08.5
#[test]
fn only_the_approval_checkouts_keep_the_git_credentials() -> TestResult {
    // Only `cargo xtask approval` talks to git with credentials (it fetches the pull request
    // refs); every other job leaves them out of `.git/config`, away from the later actions.
    for (file, job) in all_jobs_with_called()? {
        for (position, step) in job.steps()?.iter().enumerate() {
            if step_kind(step)? != "checkout" {
                continue;
            }
            let persisted = &step["with"]["persist-credentials"];
            if job.name == "approval" {
                assert_eq!(
                    *persisted,
                    Yaml::BadValue,
                    "{file}: job {}, step {position}: approval needs the default",
                    job.name
                );
            } else {
                assert_eq!(
                    persisted.as_bool(),
                    Some(false),
                    "{file}: job {}, step {position}: the checkout must not persist credentials",
                    job.name
                );
            }
        }
    }
    Ok(())
}

/// Every `uses:` of the workflows and of the setup action, as the files spell it.
fn uses_lines() -> TestResult<Vec<(String, String)>> {
    let mut files: Vec<String> = ALL_WORKFLOWS
        .iter()
        .chain([&CALLED_WORKFLOW])
        .map(|file| workflow_path(file))
        .collect();
    files.push(SETUP_ACTION.to_owned());
    files.push(XTASK_ACTION.to_owned());
    files.push(UI_ACTION.to_owned());
    files.push(CHANGELOG_ACTION.to_owned());
    let mut found = Vec::new();
    for file in files {
        for line in read(&file)?.lines() {
            let line = line.trim_start();
            let line = line.strip_prefix("- ").unwrap_or(line);
            if let Some(value) = line.strip_prefix("uses:") {
                found.push((file.clone(), value.trim().to_owned()));
            }
        }
    }
    Ok(found)
}

#[test]
fn actions_pinned_by_sha() -> TestResult {
    let found = uses_lines()?;

    // The text scan above must see every action the parsed files use.
    let mut parsed = 0;
    // The `platform` job of `platforms.yml` uses a workflow, not an action; it is a `uses:` line
    // too.
    for file in ALL_WORKFLOWS {
        for job in jobs(&workflow(file)?)? {
            parsed += usize::from(job.node["uses"].as_str().is_some());
        }
    }
    for (_, job) in all_jobs_with_called()? {
        parsed += job
            .steps()?
            .iter()
            .filter(|step| step["uses"].as_str().is_some())
            .count();
    }
    for (file, _) in LOCAL_ACTIONS {
        for step in parse(file)?["runs"]["steps"]
            .as_vec()
            .ok_or_else(|| format!("{file} has no steps"))?
        {
            parsed += usize::from(step["uses"].as_str().is_some());
        }
    }
    assert_eq!(
        found.len(),
        parsed,
        "a `uses:` is written in a way the scan misses"
    );

    for (file, value) in found {
        if value.starts_with("./") {
            continue;
        }
        let (action, comment) = value
            .split_once(" # ")
            .ok_or_else(|| format!("{file}: {value} has no version comment"))?;
        let (name, sha) = action
            .split_once('@')
            .ok_or_else(|| format!("{file}: {value} is not pinned"))?;
        assert!(
            name.contains('/') && !name.contains(' '),
            "{file}: {value} is not an owner/repo action"
        );
        assert!(
            sha.len() == 40 && sha.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
            "{file}: {value} is not pinned by a full commit SHA"
        );
        assert!(
            comment.starts_with('v') && comment[1..].starts_with(|c: char| c.is_ascii_digit()),
            "{file}: {value} does not say its version in the comment"
        );
    }
    Ok(())
}

#[test]
fn no_expressions_in_run_steps() -> TestResult {
    for (file, job) in all_jobs_with_called()? {
        for command in job.commands()? {
            assert!(
                !command.contains("${{"),
                "{file}: job {} has an expression in `run: {command}`, which a pull request can inject",
                job.name
            );
        }
    }
    for (file, _) in LOCAL_ACTIONS {
        let action = parse(file)?;
        let steps = action["runs"]["steps"].as_vec().ok_or("no steps")?;
        for command in run_values(steps) {
            assert!(
                !command.contains("${{"),
                "{file} has an expression in `run: {command}`"
            );
        }
    }
    Ok(())
}

/// The checks of `platforms.yml` that read history: the commits of a pull request, or the merge
/// base with its base. `slow-tests` reads the changes since the merge base to decide whether its
/// tests run.
const READ_HISTORY: [Check; 3] = [Check::CommitMsg, Check::Coverage, Check::SlowTests];

#[test]
fn history_is_fetched_where_commits_or_the_merge_base_are_read() -> TestResult {
    // Every `ci.yml` job that decides whether the change needs its checks reads the changed
    // paths since the merge base; of the slow-test chain only `slow-plan` decides, and the other
    // links fetch only the commit they build, run or judge.
    for job in jobs(&workflow("ci.yml")?)? {
        let depth = &job.steps()?[0]["with"]["fetch-depth"];
        let known = ci_job(&job.name).ok_or_else(|| format!("an unexpected job {}", job.name))?;
        if known.history {
            assert_eq!(
                depth.as_i64(),
                Some(0),
                "ci.yml: {} reads history",
                job.name
            );
        } else {
            assert_eq!(
                *depth,
                Yaml::BadValue,
                "ci.yml: {} fetches more than the commit it needs",
                job.name
            );
        }
    }
    // `select` reads the changed paths since the merge base (the scope).
    let select = platform_workflow_job("select")?;
    assert_eq!(
        select.steps()?[0]["with"]["fetch-depth"].as_i64(),
        Some(0),
        "platforms.yml: select reads history"
    );
    // The called workflow's jobs that run the gate read it (`slow-tests` reads the commits since
    // the merge base, and every platform runs it); the verdict fetches the commit only, and a
    // shard only for the suites whose tests run cargo (`os_checks.rs` pins why).
    for job in jobs(&workflow(CALLED_WORKFLOW)?)? {
        let checkout = job
            .steps()?
            .iter()
            .find(|step| step_kind(step).is_ok_and(|kind| kind == "checkout"))
            .ok_or("no checkout step")?;
        let depth = &checkout["with"]["fetch-depth"];
        if job.id == "verdict" {
            assert_eq!(*depth, Yaml::BadValue, "{CALLED_WORKFLOW}: the verdict");
        } else if job.id == "shard" {
            assert_eq!(
                depth.as_str(),
                Some("${{ matrix.toolchain && '0' || '1' }}"),
                "{CALLED_WORKFLOW}: a shard"
            );
        } else {
            assert_eq!(
                depth.as_i64(),
                Some(0),
                "{CALLED_WORKFLOW}: {} reads history",
                job.id
            );
        }
    }
    for platform in &PLATFORMS {
        assert!(
            platform
                .check_list()
                .iter()
                .any(|check| READ_HISTORY.contains(check)),
            "{}: the history is read by its checks",
            platform.name
        );
    }
    Ok(())
}

// AC: CE-08T.3
#[test]
fn coverage_restores_by_prefix_and_only_main_saves() -> TestResult {
    let ci = jobs(&workflow("ci.yml")?)?;
    let coverage = &ci[index_of(&ci, "coverage")?];
    let steps = coverage.steps()?;
    let uses = |step: &Yaml, name: &str| {
        step["uses"]
            .as_str()
            .is_some_and(|uses| uses.starts_with(name))
    };
    let restore = steps
        .iter()
        .find(|step| uses(step, "actions/cache/restore@"))
        .ok_or("coverage has no cache restore step")?;
    let save = steps
        .iter()
        .find(|step| uses(step, "actions/cache/save@"))
        .ok_or("coverage has no cache save step")?;
    let key = "coverage-${{ hashFiles('rust-toolchain.toml', 'gate/tools.toml') }}-${{ github.event.pull_request.base.sha || github.sha }}";
    for step in [restore, save] {
        assert_eq!(
            step["with"]["path"].as_str(),
            Some("target/xtask/coverage/cache")
        );
        assert_eq!(step["with"]["key"].as_str(), Some(key));
    }
    assert_eq!(
        restore["with"]["restore-keys"].as_str().map(str::trim),
        Some("coverage-${{ hashFiles('rust-toolchain.toml', 'gate/tools.toml') }}-")
    );
    assert_eq!(save["if"].as_str(), Some(COVERAGE_SAVE_IF));
    let position = |wanted: &Yaml| steps.iter().position(|step| std::ptr::eq(step, wanted));
    let gate = steps
        .iter()
        .position(|step| step["run"].as_str() == Some("cargo xtask gate --only coverage"))
        .ok_or("coverage has no gate step")?;
    assert!(position(restore) < Some(gate));
    assert!(position(save) > Some(gate));
    assert!(steps.iter().all(|step| !uses(step, "actions/cache@")));
    Ok(())
}

// AC: CE-08V.3
#[test]
fn triggers_and_concurrency_follow_the_spec() -> TestResult {
    let ci = workflow("ci.yml")?;
    assert_eq!(
        keys(&ci["on"])?,
        set(&["pull_request", "push", "workflow_dispatch"])
    );
    assert_eq!(
        strings(&ci["on"]["pull_request"]["types"])?,
        ["opened", "synchronize", "reopened"]
    );
    assert_eq!(strings(&ci["on"]["push"]["branches"])?, ["main"]);

    let pr = workflow("pr.yml")?;
    assert_eq!(keys(&pr["on"])?, set(&["pull_request"]));
    assert_eq!(
        strings(&pr["on"]["pull_request"]["types"])?,
        ["opened", "edited", "synchronize", "reopened"]
    );

    let approval = workflow("approval.yml")?;
    assert_eq!(keys(&approval["on"])?, set(&["pull_request"]));
    assert_eq!(
        strings(&approval["on"]["pull_request"]["types"])?,
        [
            "opened",
            "edited",
            "synchronize",
            "reopened",
            "labeled",
            "unlabeled"
        ]
    );

    let settings = workflow("settings.yml")?;
    assert_eq!(
        keys(&settings["on"])?,
        set(&["schedule", "workflow_dispatch"])
    );
    let schedule = settings["on"]["schedule"]
        .as_vec()
        .ok_or("schedule is not a list")?;
    assert_eq!(schedule.len(), 1, "one schedule");
    // Monday, 05:00 UTC.
    assert_eq!(schedule[0]["cron"].as_str(), Some("0 5 * * 1"));

    // Outdated runs of a pull request are cancelled; an approval run never is, so a label change
    // is not cut off halfway. A push has a group per commit, so runs of `main` never wait for or
    // cancel each other.
    let cancel = "${{ github.event_name == 'pull_request' }}";
    let concurrency = &workflow("ci.yml")?["concurrency"];
    assert_eq!(
        concurrency["group"].as_str(),
        Some("${{ github.workflow }}-${{ github.event.pull_request.number || github.sha }}"),
        "ci.yml"
    );
    assert_eq!(concurrency["cancel-in-progress"].as_str(), Some(cancel));
    let concurrency = &workflow("pr.yml")?["concurrency"];
    assert_eq!(
        concurrency["group"].as_str(),
        Some("${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}"),
        "pr.yml"
    );
    assert_eq!(concurrency["cancel-in-progress"].as_str(), Some(cancel));
    let concurrency = &approval["concurrency"];
    assert_eq!(
        concurrency["group"].as_str(),
        Some("${{ github.workflow }}-${{ github.event.pull_request.number }}")
    );
    assert_eq!(concurrency["cancel-in-progress"].as_bool(), Some(false));

    // release-plz runs on every push to `main` and on every push to a pull request, whose jobs
    // decide by event and branch. Its concurrency is per job, never for the whole workflow: the
    // run of the merge of a release PR must never wait behind or be replaced by another.
    let release_plz = workflow(RELEASE_PLZ)?;
    assert_eq!(keys(&release_plz["on"])?, set(&["push", "pull_request"]));
    assert_eq!(strings(&release_plz["on"]["push"]["branches"])?, ["main"]);
    assert_eq!(
        strings(&release_plz["on"]["pull_request"]["types"])?,
        ["synchronize"]
    );
    assert_eq!(release_plz["concurrency"], Yaml::BadValue);
    Ok(())
}

/// The action a step uses, without its version.
fn action_name(step: &Yaml) -> Option<&str> {
    step["uses"]
        .as_str()
        .and_then(|uses| uses.split_once('@'))
        .map(|(name, _)| name)
}

#[test]
fn setup_action_installs_the_toolchain_the_cache_and_the_pinned_tools() -> TestResult {
    let action = parse(SETUP_ACTION)?;
    assert_eq!(action["runs"]["using"].as_str(), Some("composite"));
    let steps = action["runs"]["steps"]
        .as_vec()
        .ok_or("the action has no steps")?;
    // The five steps below, then the six of the Linux packages (see
    // `setup_installs_packages_from_the_list`).
    assert_eq!(steps.len(), 11);

    // Every command step names its shell: a composite action has no default.
    for step in steps.iter().filter(|step| step["run"].as_str().is_some()) {
        assert_eq!(step["shell"].as_str(), Some("bash"));
    }

    // The toolchain comes from `rust-toolchain.toml`. Since rustup 1.28 only `toolchain
    // install` installs it; `rustup show` does not.
    assert_eq!(
        steps[0]["run"].as_str().map(str::trim),
        Some("rustup toolchain install")
    );

    assert_eq!(action_name(&steps[1]), Some("Swatinem/rust-cache"));

    // The spec line of `gate/tools.toml` goes to the install action through a step output.
    assert_eq!(steps[2]["id"].as_str(), Some("tools"));
    let command = steps[2]["run"]
        .as_str()
        .ok_or("the tools step has no command")?;
    assert!(
        command.contains("cargo xtask tools --print-install-spec"),
        "{command}"
    );
    assert!(
        command.contains("spec=") && command.contains("$GITHUB_OUTPUT"),
        "{command}"
    );
    assert_eq!(action_name(&steps[3]), Some("taiki-e/install-action"));
    assert_eq!(
        steps[3]["with"]["tool"].as_str(),
        Some("${{ steps.tools.outputs.spec }}")
    );

    // The last step saves the xtask the tools step built, keyed by what goes into it, and only
    // when the job asks for it. xtask is a member of the workspace, so the root `Cargo.toml` goes
    // into it too: its edition, the versions and features of its dependencies, its profiles.
    assert_eq!(action_name(&steps[4]), Some("actions/cache/save"));
    assert_eq!(steps[4]["if"].as_str(), Some(SAVE_XTASK_IF));
    assert_eq!(
        string_map(&steps[4]["with"])?,
        map(&[
            ("path", "target/xtask-bin/debug/xtask"),
            (
                "key",
                "xtask-bin-${{ runner.os }}-${{ hashFiles('xtask/**', 'Cargo.toml', \
                 'Cargo.lock', 'rust-toolchain.toml', '.cargo/**') }}"
            ),
        ])
    );
    Ok(())
}

/// The inputs of the setup action: the key of jobs that build the same thing and share one cache,
/// and whether the job saves the cache, reach rust-cache and nothing else; `save-xtask` reaches
/// only the step that saves the xtask binary. Both also need `SAVES` (CE-08T.1); the defaults
/// save the build cache, on `main` and the schedule, and save no xtask.
#[test]
fn setup_action_passes_the_cache_inputs_to_rust_cache() -> TestResult {
    let action = parse(SETUP_ACTION)?;
    let inputs = &action["inputs"];
    assert_eq!(
        keys(inputs)?,
        set(&["cache-key", "save-cache", "save-xtask", "gui-packages"])
    );
    // The cache key is required and has no default: a job that forgot it would share a cache by
    // accident.
    assert_eq!(inputs["cache-key"]["required"].as_bool(), Some(true));
    assert!(inputs["cache-key"]["default"].is_badvalue());
    for (input, default) in [
        ("save-cache", "true"),
        ("save-xtask", "false"),
        ("gui-packages", "false"),
    ] {
        assert_eq!(
            scalar(&inputs[input]["default"]).as_deref(),
            Some(default),
            "{input}"
        );
        assert_eq!(inputs[input]["required"].as_bool(), Some(false), "{input}");
    }
    assert_eq!(
        string_map(&action["runs"]["steps"][1]["with"])?,
        map(&[
            ("shared-key", "${{ inputs.cache-key }}"),
            (
                "save-if",
                concat!("${{ inputs.save-cache == 'true' && (", saves!(), ") }}")
            ),
        ]),
        "the rust-cache step"
    );
    Ok(())
}

/// The inputs a job passes to its setup step, or `None` when the job has no setup step (the jobs
/// that run the xtask action).
fn setup_inputs(job: &Job) -> TestResult<Option<BTreeMap<String, String>>> {
    let Some(setup) = job
        .steps()?
        .iter()
        .find(|step| step["uses"].as_str() == Some(SETUP_USES))
    else {
        return Ok(None);
    };
    if setup["with"].is_badvalue() {
        Ok(Some(BTreeMap::new()))
    } else {
        string_map(&setup["with"]).map(Some)
    }
}

/// The value of an input of the setup action: what the step passes, else the default of the
/// action, so a step that leaves an input out is not taken to save nothing.
fn setup_input(inputs: &BTreeMap<String, String>, input: &str) -> TestResult<String> {
    if let Some(value) = inputs.get(input) {
        return Ok(value.clone());
    }
    let action = parse(SETUP_ACTION)?;
    scalar(&action["inputs"][input]["default"])
        .ok_or_else(|| format!("the setup action has no default for {input}").into())
}

/// The jobs of the workflows that run on `pull_request`, which may not save a build cache.
fn pull_request_jobs() -> TestResult<Vec<(&'static str, Job)>> {
    let mut found = Vec::new();
    for (file, job) in all_jobs()? {
        if keys(&workflow(file)?["on"])?.contains("pull_request") {
            found.push((file, job));
        }
    }
    Ok(found)
}

// AC: CE-08C.5, CE-08T.1
#[test]
fn no_pull_request_job_saves_a_build_cache() -> TestResult {
    // A job passes no condition of its own: the actions decide with `SAVES`. What a job may pass
    // is a literal, so no expression can make a pull request save.
    for (file, job) in pull_request_jobs()? {
        let Some(inputs) = setup_inputs(&job)? else {
            continue;
        };
        for input in ["save-cache", "save-xtask"] {
            let value = setup_input(&inputs, input)?;
            assert!(
                value == "false" || value == "true",
                "{file}: job {} passes {input}: {value}, an expression",
                job.name
            );
        }
    }
    Ok(())
}

/// The `needs` of a job as a list of job ids.
fn needs_of(job: &Job) -> TestResult<Vec<String>> {
    match &job.node["needs"] {
        Yaml::String(one) => Ok(vec![one.clone()]),
        Yaml::BadValue => Ok(Vec::new()),
        list => strings(list),
    }
}

// AC: CE-08T.1
#[test]
fn the_caches_job_prunes_after_the_savers() -> TestResult {
    let ci = ci_job_by_id("caches")?;
    assert_eq!(
        needs_of(&ci)?,
        ["gate", "test", "coverage", "ui", "slow-build"],
        "the jobs of ci.yml that save a cache"
    );
    let platforms = platform_workflow_job("caches")?;
    assert_eq!(needs_of(&platforms)?, ["platform"]);
    assert_eq!(ci.node["if"].as_str(), Some(CACHES_CI_IF));
    assert_eq!(platforms.node["if"].as_str(), Some(CACHES_PLATFORMS_IF));
    for (file, job) in [("ci.yml", &ci), ("platforms.yml", &platforms)] {
        // The last job of the workflow, which starts when the savers are done.
        let ids: Vec<String> = jobs(&workflow(file)?)?.into_iter().map(|j| j.id).collect();
        assert_eq!(ids.last().map(String::as_str), Some("caches"), "{file}");
        let steps = job.steps()?;
        assert_eq!(steps.len(), 3, "{file}: checkout, xtask, prune");
        assert_eq!(step_kind(&steps[0])?, "checkout");
        assert_eq!(step_kind(&steps[1])?, "xtask");
        assert_eq!(steps[2]["run"].as_str(), Some(PRUNE_CACHES), "{file}");
        assert_eq!(
            string_map(&steps[2]["env"])?,
            map(&[("GH_TOKEN", TOKEN)]),
            "{file}"
        );
    }
    Ok(())
}

/// The cache keys of `os-checks.yml`: `<os>-build` for `build`, `<os>-checks` for `checks` and
/// `ui`; on Linux, which only the release runs, `ci`'s `test` and `gate`, which `main` saves.
const OS_BUILD_KEY: &str = concat!(
    "${{ runner.os == 'Linux' && 'test' || ",
    "format('{0}-build', fromJSON(inputs.platform).name) }}"
);
const OS_CHECKS_KEY: &str = concat!(
    "${{ runner.os == 'Linux' && 'gate' || ",
    "format('{0}-checks', fromJSON(inputs.platform).name) }}"
);

// AC: CE-08T.1
#[test]
fn every_cache_key_has_a_family_that_is_pruned() -> TestResult {
    // rust-cache saves `v0-rust-<cache-key>-<hash>`. A key with no family in `FAMILIES` would
    // keep every old entry of its job and OS, and fill the repository's cache.
    let mut keys = BTreeSet::new();
    for (_, job) in all_jobs_with_called()? {
        for step in job.steps()? {
            if step["uses"].as_str() != Some(SETUP_USES) {
                continue;
            }
            let key = step["with"]["cache-key"]
                .as_str()
                .ok_or("a setup step has no cache-key")?;
            // The called workflow names the key by the entry: `<os>-build` and `<os>-checks`, and
            // for the release's `linux` the keys `main` saves (`os_checks.rs` pins the spelling).
            let per_os = [
                (OS_BUILD_KEY, "build", "test"),
                (OS_CHECKS_KEY, "checks", "gate"),
            ];
            if let Some((_, kind, linux)) = per_os.iter().find(|(spelled, ..)| *spelled == key) {
                keys.extend(PLATFORMS.iter().map(|platform| {
                    if platform.runner.starts_with("ubuntu") {
                        (*linux).to_owned()
                    } else {
                        format!("{}-{kind}", platform.name)
                    }
                }));
            } else {
                assert!(!key.contains("${{"), "a cache key no test reads: {key}");
                keys.insert(key.to_owned());
            }
        }
    }
    assert!(
        keys.contains("gate") && keys.contains("windows-build") && keys.contains("macos-checks"),
        "{keys:?}"
    );
    // Exactly the families that are pruned: a key with none keeps every old entry, a family with
    // no key is pruning nothing.
    let families: BTreeSet<String> = xtask::caches::FAMILIES
        .iter()
        .filter(|family| family.starts_with("v0-rust-"))
        .map(|family| (*family).to_owned())
        .collect();
    let wanted: BTreeSet<String> = keys.iter().map(|key| format!("v0-rust-{key}-")).collect();
    assert_eq!(
        wanted, families,
        "the cache keys and the families that are pruned"
    );
    Ok(())
}

// AC: CE-08T.1
#[test]
fn every_save_waits_for_main_or_the_schedule() -> TestResult {
    // rust-cache, the xtask binary, the Linux packages and the UI caches save only on a push to
    // `main` or the schedule, whatever a job passes.
    let setup = parse(SETUP_ACTION)?;
    let steps = setup["runs"]["steps"].as_vec().ok_or("no steps")?;
    assert_eq!(
        steps[1]["with"]["save-if"].as_str(),
        Some(concat!(
            "${{ inputs.save-cache == 'true' && (",
            saves!(),
            ") }}"
        ))
    );
    assert_eq!(
        steps[4]["if"].as_str(),
        Some(concat!("inputs.save-xtask == 'true' && (", saves!(), ")"))
    );
    let ui = parse(UI_ACTION)?;
    let ui_steps = ui["runs"]["steps"].as_vec().ok_or("no ui steps")?;
    for (name, step) in [
        ("setup", step_named(steps, "Save the Linux packages")?),
        (
            "ui",
            step_named(ui_steps, "Save the pnpm store and the browsers")?,
        ),
    ] {
        let condition = step["if"].as_str().ok_or("no condition")?;
        assert!(
            condition.contains(&format!("({SAVES})")),
            "the {name} action's save does not wait for `SAVES`: {condition}"
        );
    }
    // No workflow passes an expression to `save-cache` or `save-xtask`.
    for (file, job) in all_jobs_with_called()? {
        for step in job.steps()? {
            for input in ["save-cache", "save-xtask"] {
                if let Some(value) = scalar(&step["with"][input]) {
                    assert!(
                        value == "true" || value == "false",
                        "{file}: job {}: {input}: {value}",
                        job.name
                    );
                }
            }
        }
    }
    Ok(())
}

/// Every `uses: ./.github/actions/setup` step of the workflows and of the xtask action, with the
/// place it is in (file and job, or the action).
fn setup_steps() -> TestResult<Vec<(String, Yaml)>> {
    let mut found = Vec::new();
    let files: Vec<String> = ALL_WORKFLOWS
        .iter()
        .chain([&CALLED_WORKFLOW])
        .map(|file| workflow_path(file))
        .collect();
    for file in files {
        for job in jobs(&parse(&file)?)? {
            if !job.node["uses"].is_badvalue() {
                continue;
            }
            for step in job.steps()? {
                if step["uses"].as_str() == Some(SETUP_USES) {
                    found.push((format!("{file}: job {}", job.name), step.clone()));
                }
            }
        }
    }
    for step in xtask_action_steps()? {
        if step["uses"].as_str() == Some(SETUP_USES) {
            found.push((XTASK_ACTION.to_owned(), step));
        }
    }
    Ok(found)
}

// AC: CE-08T.1
#[test]
fn every_setup_names_its_cache_key() -> TestResult {
    let action = parse(SETUP_ACTION)?;
    assert_eq!(
        action["inputs"]["cache-key"]["required"].as_bool(),
        Some(true)
    );
    assert!(action["inputs"]["cache-key"]["default"].is_badvalue());
    let mut keys_by_place = BTreeMap::new();
    for (place, step) in setup_steps()? {
        let key = scalar(&step["with"]["cache-key"])
            .ok_or_else(|| format!("{place}: the setup step names no cache-key"))?;
        keys_by_place.insert(place, key);
    }
    let keys_in = |prefix: &str| -> Vec<String> {
        let mut found: Vec<String> = keys_by_place
            .iter()
            .filter(|(place, _)| place.starts_with(prefix))
            .map(|(_, key)| key.clone())
            .collect();
        found.sort();
        found
    };
    assert_eq!(
        keys_in(&workflow_path("ci.yml")),
        ["coverage", "gate", "slow", "test"]
    );
    let os_checks = workflow_path(CALLED_WORKFLOW);
    assert_eq!(
        keys_in(&os_checks),
        [
            OS_CHECKS_KEY,
            // `ui` restores the cache of `checks`.
            OS_CHECKS_KEY,
            OS_BUILD_KEY,
        ]
    );
    Ok(())
}

/// What every workflow that builds sets: line tables are enough for a backtrace, and the debug
/// information of the dev and test profiles is what makes the build cache large and slow.
const LINE_TABLES: [(&str, &str); 2] = [
    ("CARGO_PROFILE_DEV_DEBUG", "line-tables-only"),
    ("CARGO_PROFILE_TEST_DEBUG", "line-tables-only"),
];

/// The step of an action with this `name`.
fn step_named<'a>(steps: &'a [Yaml], name: &str) -> TestResult<&'a Yaml> {
    steps
        .iter()
        .find(|step| step["name"].as_str() == Some(name))
        .ok_or_else(|| format!("no step named {name}").into())
}

// AC: CE-08T.1
#[test]
fn ci_builds_carry_line_tables() -> TestResult {
    let files = [
        "ci.yml",
        "platforms.yml",
        "pr.yml",
        "approval.yml",
        CALLED_WORKFLOW,
    ];
    for file in &files {
        assert_eq!(
            string_map(&workflow(file)?["env"])?,
            map(&LINE_TABLES),
            "{file}: the top-level env"
        );
    }
    // `env` is allowed at the top only where it is pinned above.
    for file in ALL_WORKFLOWS.iter().filter(|file| !files.contains(file)) {
        assert!(
            workflow(file)?["env"].is_badvalue(),
            "{file}: a top-level env that no test pins"
        );
    }
    Ok(())
}

/// The dotted paths of every `debug` key in a TOML table, nested tables included.
fn debug_keys(path: &str, table: &toml::Table) -> Vec<String> {
    let mut found = Vec::new();
    for (key, value) in table {
        let here = format!("{path}.{key}");
        if key == "debug" {
            found.push(here.clone());
        }
        if let Some(inner) = value.as_table() {
            found.extend(debug_keys(&here, inner));
        }
    }
    found
}

// AC: CE-08T.1
#[test]
fn cargo_profiles_set_no_debug() -> TestResult {
    let manifest: toml::Table = read("Cargo.toml")?.parse()?;
    let profile = manifest["profile"].as_table().ok_or("no profile table")?;
    assert_eq!(
        debug_keys("profile", profile),
        Vec::<String>::new(),
        "a Cargo profile sets `debug`; CI sets it in the workflows"
    );
    let dev = manifest["profile"]["dev"]["package"]
        .as_table()
        .ok_or("no dev package profiles")?;
    assert_eq!(dev["*"]["opt-level"].as_integer(), Some(1));
    assert_eq!(dev["theos-maps"]["opt-level"].as_integer(), Some(2));
    Ok(())
}

// AC: CE-08C.5
#[test]
fn only_gate_on_main_saves_the_cached_xtask() -> TestResult {
    for (file, job) in all_jobs_with_called()? {
        let inputs = setup_inputs(&job)?.unwrap_or_default();
        let saves = inputs
            .get("save-xtask")
            .is_some_and(|value| value != "false");
        assert_eq!(
            saves,
            file == "ci.yml" && job.name == "gate",
            "{file}: job {}: only the gate job saves the xtask binary",
            job.name
        );
        if saves {
            assert_eq!(inputs["save-xtask"], "true");
        }
    }
    Ok(())
}

/// The inputs each job passes to the setup action. The jobs that run the xtask action have no
/// setup step of their own, but `approval`, whose base may predate the xtask action, builds xtask
/// there as the action's fallback does: restoring `main`'s `gate` cache and saving nothing.
#[test]
fn setup_inputs_of_every_job() -> TestResult {
    let long = |key: &str| {
        let mut with = map(&[("cache-key", key)]);
        if let Some(checks) = gui_packages_of(key) {
            with.insert("gui-packages".to_owned(), checks.to_owned());
        }
        with
    };
    let mut gate = long("gate");
    gate.insert("save-xtask".to_owned(), "true".to_owned());
    let platform = map(&[("cache-key", PLATFORM_NAME)]);
    let shared = [
        ("ci.yml", "gate", gate),
        ("ci.yml", "test", long("test")),
        ("ci.yml", "coverage", long("coverage")),
        // The slow-test build has a cache of its own, saved on `main`, and no GUI packages.
        ("ci.yml", "slow-build", long("slow")),
        ("platforms.yml", PLATFORM_NAME, platform),
        (
            "approval.yml",
            "approval",
            map(&[("cache-key", "gate"), ("save-cache", "false")]),
        ),
    ];
    for (file, job) in all_jobs()? {
        let name = &job.name;
        // The release jobs set nothing up: `plan` and `assemble` take xtask from the cache, a build
        // job installs only the toolchain, `publish` builds nothing, and `test` is a call of
        // `os-checks.yml`.
        let xtask_only = (cached_xtask_command(name).is_some() && name != "approval")
            || file == RELEASE_PLZ
            || file == RELEASE
            || (file == "ci.yml"
                && ["ui", "slow-plan", SHARD_NAME, "slow-tests", "caches"]
                    .contains(&name.as_str()))
            || (file == "platforms.yml" && [SELECT_NAME, "caches"].contains(&name.as_str()));
        let expected = if xtask_only {
            None
        } else {
            Some(
                shared
                    .iter()
                    .find(|(in_file, job_name, _)| *in_file == file && job_name == name)
                    .map(|(_, _, with)| with.clone())
                    .unwrap_or_default(),
            )
        };
        assert_eq!(setup_inputs(&job)?, expected, "{file}: job {name}");
    }
    Ok(())
}

/// The one key of the cached xtask binary, as a step spells it.
fn xtask_key(step: &Yaml) -> TestResult<String> {
    step["with"]["key"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "the step has no key".into())
}

/// The steps of the xtask action.
fn xtask_action_steps() -> TestResult<Vec<Yaml>> {
    Ok(parse(XTASK_ACTION)?["runs"]["steps"]
        .as_vec()
        .ok_or("the xtask action has no steps")?
        .clone())
}

// AC: CE-08C.5
#[test]
fn pr_and_approval_take_xtask_from_main_s_cache() -> TestResult {
    // The xtask action restores the binary by its exact key, without `restore-keys`, so it never
    // takes a stale one, and saves nothing: `main` is the only job that saves it.
    let steps = xtask_action_steps()?;
    let restore = &steps[0];
    assert_eq!(action_name(restore), Some("actions/cache/restore"));
    assert_eq!(restore["id"].as_str(), Some("restore"));
    assert_eq!(
        string_map(&restore["with"])?,
        map(&[("path", XTASK_BIN), ("key", &xtask_key(restore)?)]),
        "the restore step has `restore-keys` or other inputs"
    );
    assert!(
        steps
            .iter()
            .all(|step| action_name(step) != Some("actions/cache/save")),
        "the xtask action saves a cache"
    );

    // On a miss it builds xtask as before, and saves nothing, so a pull request never writes the
    // cache `main` is searched for.
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[1]["if"].as_str(), Some(BUILD_ON_MISS_IF));
    assert_eq!(steps[1]["uses"].as_str(), Some(SETUP_USES));
    assert_eq!(
        string_map(&steps[1]["with"])?,
        map(&[("cache-key", "gate"), ("save-cache", "false")]),
        "the fallback build of xtask"
    );

    for (file, name) in [("pr.yml", "pr"), ("approval.yml", "approval")] {
        let jobs = jobs(&workflow(file)?)?;
        let job = &jobs[index_of(&jobs, name)?];
        let kinds = job
            .steps()?
            .iter()
            .map(step_kind)
            .collect::<TestResult<Vec<_>>>()?;
        assert!(kinds.contains(&"xtask"), "{file}: {name} has no xtask step");
        assert!(
            !kinds.iter().any(|kind| kind.starts_with("cache")),
            "{file}: {name} touches a cache itself"
        );
    }
    Ok(())
}

// AC: CE-08C.5
#[test]
fn the_cached_xtask_has_one_key() -> TestResult {
    let setup = parse(SETUP_ACTION)?;
    let saved = setup["runs"]["steps"]
        .as_vec()
        .ok_or("the setup action has no steps")?
        .iter()
        .find(|step| action_name(step) == Some("actions/cache/save"))
        .ok_or("the setup action saves no xtask")?;
    let restored = &xtask_action_steps()?[0];
    assert_eq!(
        xtask_key(saved)?,
        xtask_key(restored)?,
        "the key that saves the xtask binary is not the key that restores it"
    );
    assert_eq!(saved["with"]["path"], restored["with"]["path"]);
    Ok(())
}

// AC: CE-08.5
#[test]
fn approval_keys_the_cached_xtask_on_the_base_checkout() -> TestResult {
    // The key hashes `xtask/**`, so the xtask step comes after every checkout: it then hashes the
    // checkout `approval` runs, the base commit (D3), and a head checkout (only while the base
    // has no xtask) is hashed too. The build that stands in for it on a base without the xtask
    // action comes after every checkout as well, so it builds the xtask that runs.
    let approval = jobs(&workflow("approval.yml")?)?;
    let steps = approval[index_of(&approval, "approval")?].steps()?;
    let position_of = |uses: &str| {
        steps
            .iter()
            .position(|step| step["uses"].as_str() == Some(uses))
            .ok_or_else(|| format!("approval has no step that uses {uses}"))
    };
    let xtask = position_of(XTASK_USES)?.min(position_of(SETUP_USES)?);
    for (position, step) in steps.iter().enumerate() {
        if step_kind(step)? == "checkout" {
            assert!(
                position < xtask,
                "step {position}: a checkout after a step that gets xtask changes what the key \
                 hashed or what is built"
            );
            // The checkouts that always run are the base commit; the head only on the fallback.
            if step["if"].is_badvalue() {
                assert_eq!(
                    step["with"]["ref"].as_str(),
                    Some("${{ github.event.pull_request.base.sha }}"),
                    "step {position}: a checkout that always runs is not the base commit"
                );
            }
        }
    }
    assert!(xtask > 0, "the xtask step is the first step");
    Ok(())
}

// AC: CE-08C.1
#[test]
fn pr_runs_both_checks_in_one_job() -> TestResult {
    let jobs = jobs(&workflow("pr.yml")?)?;
    assert_eq!(jobs.len(), 1, "pr.yml has more than the one job `pr`");
    let job = &jobs[0];
    assert_eq!((job.id.as_str(), job.name.as_str()), ("pr", "pr"));
    assert_eq!(job.commands()?, commands_of("pr.yml", "pr"));
    assert_eq!(job.node["timeout-minutes"].as_i64(), Some(15));
    Ok(())
}

/// The package list the setup action installs, as `gate/linux-packages.txt` writes it.
const LINUX_PACKAGES: [&str; 3] = ["build-essential", "pkg-config", "libwebkit2gtk-4.1-dev"];

/// A job of `ci.yml`, by name.
fn ci_named(name: &str) -> TestResult<Job> {
    let all = jobs(&workflow("ci.yml")?)?;
    let at = index_of(&all, name)?;
    all.into_iter()
        .nth(at)
        .ok_or_else(|| format!("no job named {name}").into())
}

/// The steps of the set-up action of the UI.
fn ui_action_steps() -> TestResult<Vec<Yaml>> {
    Ok(parse(UI_ACTION)?["runs"]["steps"]
        .as_vec()
        .ok_or("the ui action has no steps")?
        .clone())
}

/// The set-up of the UI, as the action spells it: pnpm at the version of `editor-ui/package.json`
/// first, then Node 24 with no cache of its own (setup-node would save one on every run, a pull
/// request's included), then the store path, the restore of the caches, the installs, the save.
#[test]
fn the_ui_action_installs_pnpm_node_and_the_browser_and_caches_them_without_saving_on_prs()
-> TestResult {
    let steps = ui_action_steps()?;
    assert_eq!(steps.len(), 8);
    assert_eq!(action_name(&steps[0]), Some("pnpm/action-setup"));
    assert_eq!(
        string_map(&steps[0]["with"])?,
        map(&[("package_json_file", "editor-ui/package.json")]),
        "pnpm takes its version from packageManager in editor-ui"
    );
    assert_eq!(action_name(&steps[1]), Some("actions/setup-node"));
    assert_eq!(
        string_map(&steps[1]["with"])?,
        map(&[("node-version", "24")]),
        "setup-node has no `cache:`, which saves on every run"
    );

    // The caches: the store and the browsers, keyed by the lockfile, restored on every run and
    // saved only by a job that asks, after a miss. No step of the action or of a job that
    // uses it is the combined `actions/cache`, which saves on every miss.
    assert_eq!(steps[2]["id"].as_str(), Some("store"));
    let find = steps[2]["run"].as_str().ok_or("no store step")?;
    assert!(find.contains("pnpm --dir editor-ui store path"), "{find}");
    assert!(find.contains("$GITHUB_OUTPUT"), "{find}");
    let paths = "${{ steps.store.outputs.path }}\n${{ inputs.browsers-path }}\n";
    let key = "ui-${{ runner.os }}-${{ hashFiles('editor-ui/pnpm-lock.yaml') }}";
    let restore = &steps[3];
    assert_eq!(action_name(restore), Some("actions/cache/restore"));
    assert_eq!(restore["id"].as_str(), Some("cache"));
    assert_eq!(
        string_map(&restore["with"])?,
        map(&[("path", paths), ("key", key)])
    );
    let save = &steps[7];
    assert_eq!(action_name(save), Some("actions/cache/save"));
    assert_eq!(string_map(&save["with"])?, string_map(&restore["with"])?);

    // The installs: the packages first (`playwright` is one of them), then the browser, with the
    // system libraries only where the job asks for them.
    let install = steps[4]["run"].as_str().ok_or("no install step")?;
    assert_eq!(install, "pnpm --dir editor-ui install --frozen-lockfile");
    assert_eq!(
        steps[5]["run"].as_str(),
        Some("pnpm --dir editor-ui exec playwright install --with-deps chromium")
    );
    assert_eq!(
        steps[6]["run"].as_str(),
        Some("pnpm --dir editor-ui exec playwright install chromium")
    );
    for (file, job) in all_jobs_with_called()? {
        if (file == "ci.yml" && job.name == "ui") || file == CALLED_WORKFLOW {
            for step in job.steps()? {
                assert_ne!(
                    action_name(step),
                    Some("actions/cache"),
                    "{file}: {}: the combined cache action saves on every miss",
                    job.name
                );
            }
        }
    }
    Ok(())
}

// AC: CE-08C.5
/// Who saves the caches of the UI: the `ui` job on `main` only, and the platform jobs on the
/// schedule only, as the Rust caches are saved. Every other run only restores.
#[test]
fn ui_caches_are_saved_on_main_or_the_schedule_only() -> TestResult {
    let ci = ci_named("ui")?;
    let step = step_of_uses(&ci, UI_USES)?;
    assert_eq!(scalar(&step["with"]["save-cache"]).as_deref(), Some("true"));
    assert_eq!(
        scalar(&step["with"]["browser-deps"]).as_deref(),
        Some("true")
    );
    let job = called_job("ui")?;
    let step = step_of_uses(&job, UI_USES)?;
    assert_eq!(scalar(&step["with"]["save-cache"]).as_deref(), Some("true"));
    assert_eq!(
        step["with"]["browsers-path"].as_str(),
        Some("${{ fromJSON(inputs.platform)['browsers-path'] }}")
    );
    // Only Linux has system libraries to install, and the called workflow derives that from the
    // runner.
    assert_eq!(
        step["with"]["browser-deps"].as_str(),
        Some("${{ runner.os == 'Linux' }}")
    );
    // The browsers folder of each OS comes from its platform.
    for (name, _, _, ui, browsers) in EXPECTED_PLATFORMS {
        assert_eq!(
            !browsers.is_empty(),
            ui,
            "{name}: a browsers folder only with ui"
        );
    }
    // The action saves only when asked to, and only after a miss; its defaults save nothing.
    let action = parse(UI_ACTION)?;
    assert_eq!(
        scalar(&action["inputs"]["save-cache"]["default"]).as_deref(),
        Some("false")
    );
    Ok(())
}

/// The step of a job that uses the local action `action`.
fn step_of_uses<'a>(job: &'a Job, action: &str) -> TestResult<&'a Yaml> {
    job.steps()?
        .iter()
        .find(|step| step["uses"].as_str() == Some(action))
        .ok_or_else(|| format!("job {} has no step that uses {action}", job.name).into())
}

#[test]
fn ci_has_a_ui_job() -> TestResult {
    let job = ci_named("ui")?;
    assert_eq!(job.id, "ui");
    assert_eq!(job.runs_on()?, "ubuntu-latest");
    let steps = job.steps()?;
    assert_eq!(steps[1]["uses"].as_str(), Some(XTASK_USES));
    // The cached binary answers whether the run needs `ui`, before anything is installed.
    assert_eq!(steps[2]["id"].as_str(), Some("needs"));
    assert_eq!(steps[2]["run"].as_str(), Some(NEEDS_UI_CACHED));
    assert_eq!(
        steps[2]["if"],
        Yaml::BadValue,
        "the question is always asked"
    );
    // The set-up waits for the answer; the check always runs and decides by itself (`xtask ui`
    // applies the scope), so the job reports its verdict on every pull request.
    assert_eq!(steps[3]["uses"].as_str(), Some(UI_USES));
    assert_eq!(steps[3]["if"].as_str(), Some(UI_EXISTS_IF));
    let last = steps.last().ok_or("the ui job has no steps")?;
    assert_eq!(last["run"].as_str(), Some(UI_CACHED));
    assert_eq!(
        last["if"],
        Yaml::BadValue,
        "the check step of the ui job has a condition"
    );
    assert_eq!(job.commands()?, commands_of("ci.yml", "ui"));
    Ok(())
}

// AC: CE-08S.2
#[test]
fn rust_jobs_install_the_gui_packages() -> TestResult {
    for (name, checks) in GUI_JOBS {
        let job = ci_named(name)?;
        let inputs = setup_inputs(&job)?.ok_or("no setup step")?;
        assert_eq!(
            inputs.get("gui-packages").map(String::as_str),
            Some(checks),
            "ci.yml: job {name} builds the Tauri crates without their Linux packages, or asks \
             about other checks than the ones that build"
        );
    }
    // Only the jobs that build the GUI install them: they cost time and the others do not need
    // them.
    for (file, job) in all_jobs()? {
        if file == "ci.yml" && gui_packages_of(&job.name).is_some() {
            continue;
        }
        let inputs = setup_inputs(&job)?.unwrap_or_default();
        assert!(
            !inputs.contains_key("gui-packages"),
            "{file}: job {} installs the GUI packages",
            job.name
        );
    }
    Ok(())
}

#[test]
fn setup_installs_packages_from_the_list() -> TestResult {
    let list = read("gate/linux-packages.txt")?;
    assert_eq!(list.lines().collect::<Vec<_>>(), LINUX_PACKAGES);
    assert!(!list.contains('\r'), "the list has CRLF line ends");

    let action = parse(SETUP_ACTION)?;
    let steps = action["runs"]["steps"]
        .as_vec()
        .ok_or("the action has no steps")?;
    // The tail of the action: the question, the image, the folder, the restore, the install and
    // the save. The question is asked only for a job that passes checks, and answers through the
    // step output `needed`, which every later step reads.
    let ask = &steps[5];
    assert_eq!(ask["id"].as_str(), Some("needs"));
    assert_eq!(
        string_map(&ask["env"])?,
        map(&[("NEEDS", "${{ inputs.gui-packages }}")])
    );
    assert_eq!(
        ask["run"].as_str(),
        Some("cargo xtask needs --requires-package webkit2gtk \"$NEEDS\"")
    );
    let image = &steps[6];
    assert_eq!(image["id"].as_str(), Some("image"));
    let image_command = image["run"].as_str().ok_or("the image step runs nothing")?;
    for variable in ["ImageOS", "ImageVersion"] {
        assert!(image_command.contains(variable), "{image_command}");
    }
    assert!(image_command.contains("$GITHUB_OUTPUT"), "{image_command}");

    // The apt cache folder belongs to root; the cache action runs as the runner user.
    let folder = steps[7]["run"].as_str().ok_or("no folder step")?;
    assert!(folder.contains("chown") && folder.contains("/var/cache/apt/archives"));

    // The cache: the downloaded packages, by the runner image and the list.
    let restore = &steps[8];
    assert_eq!(action_name(restore), Some("actions/cache/restore"));
    assert_eq!(restore["id"].as_str(), Some("packages"));
    let key = "linux-packages-${{ runner.os }}-${{ steps.image.outputs.image }}-${{ \
               hashFiles('gate/linux-packages.txt') }}";
    assert_eq!(
        string_map(&restore["with"])?,
        map(&[("path", "/var/cache/apt/archives/*.deb"), ("key", key)])
    );

    // The install takes the packages from the file and no recommended ones.
    let install = steps[9]["run"].as_str().ok_or("no install step")?;
    assert!(
        install.contains("apt-get install --no-install-recommends"),
        "{install}"
    );
    assert!(install.contains("gate/linux-packages.txt"), "{install}");

    // The save runs only when the job saves its caches, with the key and path of the restore.
    let save = &steps[10];
    // Only the step that asks has `env`.
    assert_eq!(
        steps
            .iter()
            .filter(|step| !step["env"].is_badvalue())
            .count(),
        1
    );
    assert_eq!(action_name(save), Some("actions/cache/save"));
    assert_eq!(save["if"].as_str(), Some(GUI_SAVE_IF));
    assert_eq!(string_map(&save["with"])?, string_map(&restore["with"])?);
    Ok(())
}

// AC: CE-08C.6
#[test]
fn platforms_run_ui_on_windows_and_macos() -> TestResult {
    for platform in &PLATFORMS {
        assert_eq!(
            platform.check_list().contains(&Check::Ui),
            platform.ui,
            "{}: ui in its checks and its ui flag",
            platform.name
        );
    }
    // Windows and macOS run `ui`; Intel macOS runs the tests only.
    // `linux` belongs to the release workflow only, not to `platforms.yml`.
    let with_ui: Vec<&str> = PLATFORMS
        .iter()
        .filter(|p| p.ui && p.name != "linux")
        .map(|p| p.name)
        .collect();
    assert_eq!(with_ui, ["windows", "macos"]);
    // The question comes before the set-up of the UI, which waits for the answer; the job is
    // skipped by a platform without `ui`.
    let job = called_job("ui")?;
    assert_eq!(
        job.node["if"].as_str(),
        Some("fromJSON(inputs.platform).ui")
    );
    let steps = job.steps()?;
    assert_eq!(steps[2]["id"].as_str(), Some("needs"));
    assert_eq!(steps[2]["run"].as_str(), Some("cargo xtask needs ui"));
    assert_eq!(steps[3]["uses"].as_str(), Some(UI_USES));
    assert_eq!(
        steps[3]["if"].as_str(),
        Some("steps.needs.outputs.needed == 'true' && hashFiles('editor-ui/package.json') != ''")
    );
    assert_eq!(steps[4]["run"].as_str(), Some("cargo xtask ui"));
    Ok(())
}

#[test]
fn ruleset_requires_ui() -> TestResult {
    let ruleset: serde_json::Value = serde_json::from_str(&read("gate/ruleset-main.json")?)?;
    let rules = ruleset["rules"].as_array().ok_or("no rules")?;
    let status_checks = rules
        .iter()
        .find(|rule| rule["type"] == "required_status_checks")
        .ok_or("no required_status_checks rule")?;
    let checks = status_checks["parameters"]["required_status_checks"]
        .as_array()
        .ok_or("required_status_checks is not a list")?;
    assert!(
        checks.iter().any(|check| check["context"] == "ui"),
        "the ruleset does not require ui"
    );
    Ok(())
}

/// The jobs of `release-plz.yml`, by id.
fn release_plz_job(id: &str) -> TestResult<Job> {
    jobs(&workflow(RELEASE_PLZ)?)?
        .into_iter()
        .find(|job| job.id == id)
        .ok_or_else(|| format!("{RELEASE_PLZ} has no job {id}").into())
}

/// The group of the two PR jobs: shared by real release-plz runs only, unique for any other run.
const RELEASE_PLZ_GROUP: &str = "${{ (github.event_name == 'push' || \
    startsWith(github.head_ref, 'release-plz-')) && 'release-plz-pr' || \
    format('release-plz-{0}', github.run_id) }}";

// AC: CE-08R.1
// AC: CE-08R.2
#[test]
fn release_plz_runs_release_then_the_release_pr_on_main() -> TestResult {
    let all = jobs(&workflow(RELEASE_PLZ)?)?;
    let ids: Vec<&str> = all.iter().map(|job| job.id.as_str()).collect();
    assert_eq!(ids, ["release", "release-pr", "changelog"]);
    for job in &all {
        assert_eq!(job.name, job.id, "the name of job {}", job.id);
    }

    // `release` first, on a push only, and without a concurrency group: a pending run of the
    // merge of a release PR is never replaced by a later push.
    let release = release_plz_job("release")?;
    assert_eq!(
        release.node["if"].as_str(),
        Some("github.event_name == 'push'")
    );
    assert_eq!(release.node["needs"], Yaml::BadValue);
    assert_eq!(release.node["concurrency"], Yaml::BadValue);

    // `release-pr` after it, on a push only; it and `changelog` share one group, never cancelled.
    let release_pr = release_plz_job("release-pr")?;
    assert_eq!(release_pr.node["needs"].as_str(), Some("release"));
    assert_eq!(
        release_pr.node["if"].as_str(),
        Some("github.event_name == 'push'")
    );
    let changelog = release_plz_job("changelog")?;
    assert_eq!(changelog.node["needs"], Yaml::BadValue);
    assert_eq!(
        changelog.node["if"].as_str(),
        Some(
            "github.event_name == 'pull_request' && startsWith(github.head_ref, 'release-plz-') \
             && github.event.pull_request.head.repo.full_name == github.repository \
             && endsWith(github.event.pull_request.user.login, '[bot]')"
        )
    );
    for job in [&release_pr, &changelog] {
        assert_eq!(
            string_map(&job.node["concurrency"])?,
            map(&[
                ("group", RELEASE_PLZ_GROUP),
                ("cancel-in-progress", "false")
            ]),
            "the concurrency of {}",
            job.id
        );
    }
    Ok(())
}

// AC: CE-08R.1
// AC: CE-08R.2
#[test]
fn release_plz_writes_with_the_app_token_on_the_release_pr_branch() -> TestResult {
    let all = jobs(&workflow(RELEASE_PLZ)?)?;
    let release = release_plz_job("release")?;
    let release_pr = release_plz_job("release-pr")?;
    let changelog = release_plz_job("changelog")?;

    // The release-plz steps: `release` then `release-pr`, each with the App token.
    for (job, at, command) in [(&release, 2, "release"), (&release_pr, 3, "release-pr")] {
        let step = &job.steps()?[at];
        assert_eq!(step_kind(step)?, "release-plz");
        assert_eq!(step["with"]["command"].as_str(), Some(command));
        assert_eq!(
            keys(&step["with"])?,
            set(&["command", "version"]),
            "{}",
            job.id
        );
    }
    assert_eq!(
        release_pr.steps()?[3]["id"].as_str(),
        Some("release-pr"),
        "the step whose outputs name the PR"
    );

    // Every job makes the App token from the two secrets, and no other step sees a secret.
    for job in &all {
        for (position, step) in job.steps()?.iter().enumerate() {
            if step_kind(step)? == "app-token" {
                assert_eq!(step["id"].as_str(), Some("token"), "{}", job.id);
                assert_eq!(
                    string_map(&step["with"])?,
                    map(&[
                        ("app-id", "${{ secrets.RELEASE_APP_ID }}"),
                        ("private-key", "${{ secrets.RELEASE_APP_PRIVATE_KEY }}"),
                    ]),
                    "{}: the token step",
                    job.id
                );
            } else {
                let mut out = String::new();
                yaml_rust2::YamlEmitter::new(&mut out).dump(step)?;
                assert!(
                    !out.contains("secrets."),
                    "{}, step {position} reads a secret",
                    job.id
                );
            }
        }
    }

    // The checkout of the branch of the release PR into `pr/`, after xtask came from the cache
    // on the workspace checkout: release-plz's output on a push, the head branch on a pull
    // request, with the full history and no credentials. Then the plan of that branch, whose
    // version is the version of the changelog section written in `pr/`.
    for (job, position, branch) in [
        (
            &release_pr,
            4,
            "${{ fromJSON(steps.release-pr.outputs.pr).head_branch }}",
        ),
        (&changelog, 2, "${{ github.head_ref }}"),
    ] {
        let steps = job.steps()?;
        let xtask = steps
            .iter()
            .position(|step| step_kind(step).is_ok_and(|kind| kind == "xtask"))
            .ok_or("no xtask step")?;
        // xtask before the branch's checkout: its key hashes the untouched workspace checkout.
        assert!(xtask < position, "{}", job.id);
        let checkout = &steps[position];
        assert_eq!(step_kind(checkout)?, "checkout");
        assert_eq!(
            string_map(&checkout["with"])?,
            map(&[
                ("ref", branch),
                ("path", PR_CHECKOUT),
                ("fetch-depth", "0"),
                ("persist-credentials", "false"),
            ]),
            "the checkout of the branch in {}",
            job.id
        );
        assert_eq!(steps[position + 1]["id"].as_str(), Some("plan"));
        assert_eq!(
            string_map(&steps[position + 2]["with"])?,
            map(&[("version", PLAN_VERSION), ("root", PR_CHECKOUT)]),
            "the changelog step of {}",
            job.id
        );
    }
    // The workspace checkouts: `main` with the whole history (release-plz reads the tags), or the
    // base of the pull request, whose files key the cached xtask of `main`.
    for job in [&release, &release_pr] {
        assert_eq!(
            string_map(&job.steps()?[0]["with"])?,
            map(&[("fetch-depth", "0"), ("persist-credentials", "false")]),
            "the checkout of {}",
            job.id
        );
    }
    assert_eq!(
        string_map(&changelog.steps()?[0]["with"])?,
        map(&[
            ("ref", "${{ github.event.pull_request.base.sha }}"),
            ("persist-credentials", "false"),
        ]),
        "the base checkout of changelog"
    );
    Ok(())
}

/// The steps of every workflow whose `env` and whose `with` name the App token, by job and
/// position. Only `release-plz.yml` may have any.
type StepSet = BTreeSet<(String, usize)>;

fn app_token_steps() -> TestResult<(StepSet, StepSet)> {
    let names = |node: &Yaml| -> TestResult<bool> {
        Ok(node.as_hash().is_some()
            && string_map(node)?
                .values()
                .any(|value| value.contains(APP_TOKEN)))
    };
    let mut in_env = BTreeSet::new();
    let mut in_with = BTreeSet::new();
    for (file, job) in all_jobs()? {
        for (position, step) in job.steps()?.iter().enumerate() {
            if names(&step["env"])? {
                assert_eq!(
                    file, RELEASE_PLZ,
                    "{file}: job {} uses the App token",
                    job.id
                );
                in_env.insert((job.id.clone(), position));
            }
            if names(&step["with"])? {
                assert_eq!(
                    file, RELEASE_PLZ,
                    "{file}: job {} uses the App token",
                    job.id
                );
                in_with.insert((job.id.clone(), position));
            }
        }
    }
    Ok((in_env, in_with))
}

fn owned(pairs: &[(&str, usize)]) -> StepSet {
    pairs
        .iter()
        .map(|(job, position)| ((*job).to_owned(), *position))
        .collect()
}

#[test]
fn the_app_token_exception_is_exactly_the_release_plz_and_push_steps() -> TestResult {
    let (in_env, in_with) = app_token_steps()?;
    assert_eq!(in_env, owned(&RELEASE_PLZ_TOKEN_STEPS));
    // No `with:` gets it: every checkout reads with the workflow token and keeps nothing.
    assert_eq!(in_with, StepSet::new());
    // The steps of the exception are what it says: the release-plz steps and the pushes.
    for (job, position) in RELEASE_PLZ_TOKEN_STEPS {
        let found = release_plz_job(job)?;
        let step = &found.steps()?[position];
        if step_kind(step)? == "run" {
            assert_eq!(
                step["run"].as_str(),
                Some(CHANGELOG_PUSH),
                "{job}, {position}"
            );
        } else {
            assert_eq!(step_kind(step)?, "release-plz", "{job}, {position}");
        }
    }
    Ok(())
}

#[test]
fn the_condition_exception_is_exactly_the_changelog_half_of_release_pr() -> TestResult {
    let release_pr = release_plz_job("release-pr")?;
    let conditioned: Vec<usize> = release_pr
        .steps()?
        .iter()
        .enumerate()
        .filter(|(_, step)| !step["if"].is_badvalue())
        .map(|(position, _)| position)
        .collect();
    // The steps after release-plz's own, to the end of the job.
    assert_eq!(conditioned, [4, 5, 6, 7]);
    assert_eq!(release_pr.steps()?.len(), 8);
    for job in ["release", "changelog"] {
        for step in release_plz_job(job)?.steps()? {
            assert_eq!(step["if"], Yaml::BadValue, "{job}");
        }
    }
    Ok(())
}

// AC: CE-08R.1
#[test]
fn the_changelog_action_writes_the_section_on_the_base_changelog() -> TestResult {
    let action = parse(CHANGELOG_ACTION)?;
    assert_eq!(action["runs"]["using"].as_str(), Some("composite"));
    assert_eq!(keys(&action["inputs"])?, set(&["version", "base", "root"]));
    assert_eq!(action["inputs"]["root"]["default"].as_str(), Some("."));
    assert_eq!(
        action["inputs"]["version"]["required"].as_bool(),
        Some(true)
    );
    assert_eq!(
        action["inputs"]["base"]["default"].as_str(),
        Some("origin/main")
    );
    let steps = action["runs"]["steps"]
        .as_vec()
        .ok_or("the changelog action has no steps")?;
    assert_eq!(steps.len(), 5);
    for step in steps.iter().filter(|step| step["run"].as_str().is_some()) {
        assert_eq!(step["shell"].as_str(), Some("bash"));
    }
    // git-cliff at the pin of gate/tools.toml [release], read by the xtask of the job.
    assert_eq!(steps[0]["id"].as_str(), Some("tools"));
    let read_pin = steps[0]["run"].as_str().ok_or("no pin step")?;
    assert!(
        read_pin.contains(
            "target/xtask-bin/debug/xtask --root . tools --print-install-spec --table release \
             --tool git-cliff"
        ),
        "{read_pin}"
    );
    assert!(read_pin.contains("$GITHUB_OUTPUT"), "{read_pin}");
    assert_eq!(action_name(&steps[1]), Some("taiki-e/install-action"));
    assert_eq!(
        string_map(&steps[1]["with"])?,
        map(&[("tool", "${{ steps.tools.outputs.spec }}")])
    );
    // The file of the base, then the section of the version on top, both in the checkout at
    // `root`.
    assert_eq!(
        steps[2]["run"].as_str().map(str::trim),
        Some("git -C \"${ROOT}\" show \"${BASE}:CHANGELOG.md\" > \"${ROOT}/CHANGELOG.md\"")
    );
    assert_eq!(
        string_map(&steps[2]["env"])?,
        map(&[
            ("BASE", "${{ inputs.base }}"),
            ("ROOT", "${{ inputs.root }}")
        ])
    );
    assert_eq!(
        steps[3]["run"].as_str().map(str::trim),
        Some(
            "cd \"${ROOT}\" && git cliff --unreleased --tag \"v${VERSION}\" --prepend CHANGELOG.md"
        )
    );
    assert_eq!(
        string_map(&steps[3]["env"])?,
        map(&[
            ("VERSION", "${{ inputs.version }}"),
            ("ROOT", "${{ inputs.root }}")
        ])
    );
    // A section git-cliff writes without a group (all commits of skipped types) gets the line
    // `No user-facing changes.` under its heading, so the release notes are never empty.
    let fallback = steps[4]["run"].as_str().ok_or("no fallback step")?;
    for part in [
        "section=\"$(git cliff --unreleased --tag \"v${VERSION}\")\"",
        "if ! grep -qE '^### ' <<<\"$section\"; then",
        "awk -v h=\"## [${VERSION}]\" '!done && index($0, h) == 1 { print; print \"\"; print \"No user-facing changes.\"",
        "mv CHANGELOG.md.new CHANGELOG.md",
    ] {
        assert!(fallback.contains(part), "{part} in {fallback}");
    }
    assert_eq!(
        string_map(&steps[4]["env"])?,
        map(&[
            ("VERSION", "${{ inputs.version }}"),
            ("ROOT", "${{ inputs.root }}")
        ])
    );
    Ok(())
}

/// The jobs of `release.yml` that have steps: all but `test`, which calls `os-checks.yml`.
fn release_step_jobs() -> TestResult<Vec<Job>> {
    Ok(jobs(&workflow(RELEASE)?)?
        .into_iter()
        .filter(|job| job.node["uses"].is_badvalue())
        .collect())
}

/// The job of `release.yml` with this name.
fn release_job(name: &str) -> TestResult<Job> {
    jobs(&workflow(RELEASE)?)?
        .into_iter()
        .find(|job| job.name == name)
        .ok_or_else(|| format!("{RELEASE} has no job {name}").into())
}

/// The step of a job at a position, with its kind checked.
fn step_at<'a>(job: &'a Job, position: usize, kind: &str) -> TestResult<&'a Yaml> {
    let step = job
        .steps()?
        .get(position)
        .ok_or_else(|| format!("job {} has no step {position}", job.name))?;
    assert_eq!(step_kind(step)?, kind, "job {}, step {position}", job.name);
    Ok(step)
}

// AC: CE-08R.6
#[test]
fn release_tests_every_os_before_it_builds() -> TestResult {
    let all = jobs(&workflow(RELEASE)?)?;
    let ids: Vec<(&str, &str)> = all
        .iter()
        .map(|job| (job.id.as_str(), job.name.as_str()))
        .collect();
    assert_eq!(
        ids,
        [
            ("plan", "plan"),
            ("test", RELEASE_TEST),
            ("build", RELEASE_BUILD),
            ("assemble", "assemble"),
            ("publish", "publish"),
        ]
    );

    // The plan hands on the matrix of every OS of the platform table: `release plan` writes it
    // from `platforms::all()`.
    let plan = release_job("plan")?;
    assert_eq!(plan.node["needs"], Yaml::BadValue);
    assert_eq!(
        string_map(&plan.node["outputs"])?,
        map(&[
            ("version", "${{ steps.plan.outputs.version }}"),
            ("prerelease", "${{ steps.plan.outputs.prerelease }}"),
            ("publish", "${{ steps.plan.outputs.publish }}"),
            ("matrix", "${{ steps.plan.outputs.matrix }}"),
        ])
    );
    let plan_step = step_at(&plan, 5, "run")?;
    assert_eq!(plan_step["id"].as_str(), Some("plan"));
    assert_eq!(plan_step["run"].as_str(), Some(RELEASE_PLAN));
    let names: Vec<&str> = platforms::all().iter().map(|p| p.name).collect();
    assert_eq!(names, ["windows", "macos", "macos-intel", "linux"]);

    // One call of `os-checks.yml` per OS, as `platforms.yml` makes; none cancels the others, so
    // every failing OS shows. The call gets the whole entry, runs every check of it (`every`) and
    // writes no commit status; its jobs may read the code and nothing else.
    let test = release_job(RELEASE_TEST)?;
    assert_eq!(
        keys(&test.node)?,
        set(&["name", "needs", "permissions", "strategy", "uses", "with"])
    );
    assert_eq!(needs_of(&test)?, ["plan"]);
    assert_eq!(test.node["uses"].as_str(), Some(RELEASE_TEST_USES));
    assert_eq!(
        string_map(&test.node["permissions"])?,
        map(&[("contents", "read")])
    );
    let strategy = &test.node["strategy"];
    assert_eq!(keys(strategy)?, set(&["fail-fast", "matrix"]));
    assert_eq!(strategy["fail-fast"].as_bool(), Some(false));
    assert_eq!(keys(&strategy["matrix"])?, set(&["include"]));
    assert_eq!(
        strategy["matrix"]["include"].as_str(),
        Some("${{ fromJSON(needs.plan.outputs.matrix) }}")
    );
    assert_eq!(
        string_map(&test.node["with"])?,
        map(&[
            ("platform", "${{ toJSON(matrix) }}"),
            ("every", "true"),
            ("status", "false"),
        ])
    );

    // Then the chain: nothing is built before every test job passed, nothing is published before
    // the files are assembled.
    assert_eq!(needs_of(&release_job(RELEASE_BUILD)?)?, ["test"]);
    assert_eq!(needs_of(&release_job("assemble")?)?, ["plan", "build"]);
    assert_eq!(needs_of(&release_job("publish")?)?, ["plan", "assemble"]);
    Ok(())
}

/// The targets of the archives of `docs/release.md` §3, read from the table through
/// `xtask::markdown`: `theos-<version>-<target>.zip` or `.tar.gz`.
fn release_md_targets() -> TestResult<Vec<String>> {
    let text = read("docs/release.md")?;
    let sections = markdown::sections(&text, 2);
    let section = sections
        .iter()
        .find(|section| section.heading.text.starts_with("3."))
        .ok_or("docs/release.md has no §3")?;
    let tables = markdown::tables(section.body);
    let table = tables.first().ok_or("docs/release.md §3 has no table")?;
    Ok(table
        .rows
        .iter()
        .filter_map(|row| row.first())
        .filter_map(|cell| cell.strip_prefix("theos-<version>-"))
        .filter_map(|rest| rest.split_whitespace().next())
        .filter_map(|file| {
            file.strip_suffix(".zip")
                .or_else(|| file.strip_suffix(".tar.gz"))
        })
        .map(str::to_owned)
        .collect())
}

// AC: CE-08R.3
#[test]
fn release_builds_both_binaries_locked_for_three_targets() -> TestResult {
    let build = release_job(RELEASE_BUILD)?;
    assert_eq!(build.runs_on()?, "${{ matrix.runner }}");

    // Every build command builds both binaries from the lock file.
    let builds: Vec<String> = build
        .commands()?
        .into_iter()
        .filter(|command| command.contains("cargo build"))
        .collect();
    assert!(!builds.is_empty(), "the build job builds nothing");
    for command in &builds {
        assert!(
            command.contains("cargo build --release --locked -p theos -p theos-mcp --target"),
            "{command}"
        );
    }

    // The three targets of docs/release.md §3, each on its runner; macOS builds both Apple
    // targets.
    let include = build.node["strategy"]["matrix"]["include"]
        .as_vec()
        .ok_or("the build matrix has no include list")?;
    let entries: Vec<BTreeMap<String, String>> =
        include.iter().map(string_map).collect::<TestResult<_>>()?;
    let targets: Vec<&str> = entries
        .iter()
        .map(|entry| entry["target"].as_str())
        .collect();
    assert_eq!(targets, release_md_targets()?);
    assert_eq!(
        entries,
        [
            map(&[
                ("runner", "windows-latest"),
                ("target", "x86_64-pc-windows-msvc"),
                ("targets", "x86_64-pc-windows-msvc"),
            ]),
            map(&[
                ("runner", "ubuntu-latest"),
                ("target", "x86_64-unknown-linux-gnu"),
                ("targets", "x86_64-unknown-linux-gnu"),
            ]),
            map(&[
                ("runner", "macos-latest"),
                ("target", "universal-apple-darwin"),
                ("targets", "aarch64-apple-darwin x86_64-apple-darwin"),
            ]),
        ]
    );

    // The version of the archive's name is the one of this checkout, read from `cargo metadata`.
    let plan = step_at(&build, 2, "run")?;
    assert_eq!(plan["id"].as_str(), Some("plan"));
    assert_eq!(plan["run"].as_str(), Some(BUILD_PLAN));

    // The archive: the two binaries merged with `lipo` and ad-hoc signed on macOS, a zip on
    // Windows, a tar.gz elsewhere, named `theos-<version>-<target>`.
    let pack = step_at(&build, 4, "run")?["run"]
        .as_str()
        .ok_or("no pack step")?;
    for needle in [
        "name=\"theos-${VERSION}-${TARGET}\"",
        "lipo -create",
        "codesign -s -",
        "\"../dist/${name}.zip\" theos.exe theos-mcp.exe",
        "tar czf \"dist/${name}.tar.gz\" -C stage theos theos-mcp",
    ] {
        assert!(pack.contains(needle), "the pack step lacks {needle}");
    }
    let upload = step_at(&build, 5, "upload")?;
    assert_eq!(
        string_map(&upload["with"])?,
        map(&[
            ("name", "archive-${{ matrix.target }}"),
            ("path", "dist/"),
            ("if-no-files-found", "error"),
            ("retention-days", "7"),
        ])
    );
    Ok(())
}

/// The release attests every archive before it publishes (`docs/release.md` §3, umbrella "Build
/// provenance"): the subjects are the files of `SHA256SUMS`, so the attestation covers exactly
/// the checksummed archives, and a failed attestation publishes nothing.
#[test]
fn release_attests_the_archives_before_it_publishes() -> TestResult {
    let publish = release_job("publish")?;
    let attest = step_at(&publish, 1, "attest")?;
    assert_eq!(
        string_map(&attest["with"])?,
        map(&[("subject-checksums", "release/SHA256SUMS")])
    );
    assert_eq!(
        attest["env"],
        Yaml::BadValue,
        "the attestation needs no token in env"
    );
    assert!(
        step_at(&publish, 2, "run")?["run"]
            .as_str()
            .is_some_and(|run| run.contains("gh release"))
    );
    Ok(())
}

// AC: CE-08R.3
#[test]
fn release_publishes_the_archives_sums_and_notes_only_on_a_tag() -> TestResult {
    // The checksums and the notes next to the archives, as one artifact.
    let assemble = release_job("assemble")?;
    assert_eq!(assemble.runs_on()?, "ubuntu-latest");
    assert_eq!(
        string_map(&step_at(&assemble, 3, "download")?["with"])?,
        map(&[
            ("pattern", "archive-*"),
            ("path", "release"),
            ("merge-multiple", "true"),
        ])
    );
    assert_eq!(assemble.commands()?, [ASSEMBLE_SUMS, ASSEMBLE_NOTES]);
    assert!(ASSEMBLE_SUMS.contains("sha256sum") && ASSEMBLE_SUMS.ends_with("> SHA256SUMS"));
    assert!(ASSEMBLE_NOTES.contains("release notes --version \"$VERSION\" --run-url"));
    assert_eq!(
        string_map(&step_at(&assemble, 6, "upload")?["with"])?,
        map(&[
            ("name", "release-${{ needs.plan.outputs.version }}"),
            ("path", "release/"),
            ("if-no-files-found", "error"),
            (
                "retention-days",
                "${{ needs.plan.outputs.publish == 'true' && 90 || 7 }}"
            ),
        ])
    );
    // On a dry run the section of the planned version comes from the changelog action, on top of
    // the checkout's own file.
    let changelog = step_at(&assemble, 2, "changelog")?;
    assert_eq!(changelog["if"].as_str(), Some(RELEASE_ASSEMBLE_DRY_RUN_IF));
    assert_eq!(
        string_map(&changelog["with"])?,
        map(&[("version", RELEASE_VERSION), ("base", "HEAD")])
    );

    // Only on a tag, with the write permission, the files of that artifact.
    let publish = release_job("publish")?;
    assert_eq!(condition_of(&publish)?, RELEASE_PUBLISH_IF);
    assert_eq!(
        string_map(&step_at(&publish, 0, "download")?["with"])?,
        map(&[
            ("name", "release-${{ needs.plan.outputs.version }}"),
            ("path", "release"),
        ])
    );
    assert_eq!(publish.commands()?, [PUBLISH_RELEASE]);
    for needle in [
        "files=(*.zip *.tar.gz SHA256SUMS)",
        "gh release create \"$tag\" \"${files[@]}\" --verify-tag --title \"$tag\" --notes-file \
         notes.md",
        // A re-run after a publish that failed half-way.
        "if gh release view \"$tag\"",
        "gh release upload \"$tag\" \"${files[@]}\" --clobber",
        "gh release edit \"$tag\" --title \"$tag\" --notes-file notes.md",
    ] {
        assert!(PUBLISH_RELEASE.contains(needle), "publish lacks {needle}");
    }
    // `publish` is the plan's, and the plan publishes only on a push of a tag.
    assert_eq!(
        xtask::release::plan::tag_from_env("push", "tag", "v0.1.0").as_deref(),
        Some("v0.1.0")
    );
    for (event, ref_type) in [
        ("pull_request", "branch"),
        ("workflow_dispatch", "tag"),
        ("push", "branch"),
    ] {
        assert_eq!(
            xtask::release::plan::tag_from_env(event, ref_type, "v0.1.0"),
            None,
            "{event} {ref_type}"
        );
    }
    Ok(())
}

// AC: CE-08R.4
#[test]
fn release_marks_an_rc_as_prerelease() -> TestResult {
    let publish = release_job("publish")?;
    let step = step_at(&publish, 2, "run")?;
    assert_eq!(
        string_map(&step["env"])?
            .get("PRERELEASE")
            .map(String::as_str),
        Some("${{ needs.plan.outputs.prerelease }}")
    );
    // `--prerelease` is passed exactly when the plan says `true`, to the create and to the edit
    // of a re-run.
    assert!(PUBLISH_RELEASE.contains(
        "prerelease=()\nif [ \"$PRERELEASE\" = \"true\" ]; then\n  prerelease=(--prerelease)\nfi\n"
    ));
    assert_eq!(PUBLISH_RELEASE.matches("--prerelease").count(), 1);
    assert_eq!(PUBLISH_RELEASE.matches("\"${prerelease[@]}\"").count(), 2);
    // The plan's `prerelease` is `true` for an `-rc.N` tag and `false` for a final one.
    let workspace = |version: &str| -> TestResult<Vec<(String, cargo_metadata::semver::Version)>> {
        Ok(vec![(
            "theos".to_owned(),
            cargo_metadata::semver::Version::parse(version)?,
        )])
    };
    let rc = xtask::release::plan::plan(Some("v0.1.0-rc.1"), &workspace("0.1.0-rc.1")?)?;
    assert!(rc.prerelease && rc.publish);
    let fin = xtask::release::plan::plan(Some("v0.1.0"), &workspace("0.1.0")?)?;
    assert!(!fin.prerelease && fin.publish);
    Ok(())
}

#[test]
fn release_runs_on_the_label_on_demand_and_on_tags() -> TestResult {
    let release = workflow(RELEASE)?;
    let on = &release["on"];
    assert_eq!(
        keys(on)?,
        set(&["push", "pull_request", "workflow_dispatch"])
    );
    assert_eq!(keys(&on["push"])?, set(&["tags"]));
    assert_eq!(strings(&on["push"]["tags"])?, ["v*"]);
    // Only the label: no `paths`, no `synchronize`, so a push to a pull request starts nothing.
    assert_eq!(keys(&on["pull_request"])?, set(&["types"]));
    assert_eq!(strings(&on["pull_request"]["types"])?, ["labeled"]);
    assert!(on["workflow_dispatch"].is_null());

    let plan = release_job("plan")?;
    let condition = condition_of(&plan)?;
    assert_eq!(condition, RELEASE_PLAN_IF);
    assert_eq!(
        after_marker(condition, "github.event.label.name == '", |c| c == '\''),
        ["release"]
    );
    // Every other job but `publish` follows `plan` through `needs`, with no condition of its own.
    for job in jobs(&release)? {
        if !matches!(job.name.as_str(), "plan" | "publish") {
            assert_eq!(job.node["if"], Yaml::BadValue, "{}", job.name);
            assert!(!needs_of(&job)?.is_empty(), "{}", job.name);
        }
    }

    // A newer `release` label run of the same pull request cancels the older one; a tag run is
    // never cancelled. The group carries the label, so another label (whose run skips at `plan`)
    // never cancels a running dry run.
    let group = release["concurrency"]["group"]
        .as_str()
        .ok_or("release.yml has no concurrency group")?;
    assert!(
        group.contains("${{ github.event.label.name }}"),
        "the concurrency group of release.yml does not carry the label: {group}"
    );
    assert_eq!(
        string_map(&release["concurrency"])?,
        map(&[
            (
                "group",
                "release-${{ github.event.pull_request.number || github.ref }}-${{ \
                 github.event.label.name }}"
            ),
            (
                "cancel-in-progress",
                "${{ github.event_name == 'pull_request' }}"
            ),
        ])
    );
    Ok(())
}

#[test]
fn the_release_condition_exception_is_exactly_the_dry_run_and_tag_steps() -> TestResult {
    let mut conditioned = Vec::new();
    for job in release_step_jobs()? {
        for (position, step) in job.steps()?.iter().enumerate() {
            if let Some(condition) = step["if"].as_str() {
                conditioned.push((job.name.clone(), position, condition.to_owned()));
            }
        }
    }
    let expected: Vec<(String, usize, String)> = [
        ("plan", 2, RELEASE_DRY_RUN_IF),
        ("plan", 3, RELEASE_DRY_RUN_IF),
        ("plan", 4, RELEASE_DRY_RUN_IF),
        ("plan", 6, RELEASE_ON_TAG_IF),
        ("assemble", 2, RELEASE_ASSEMBLE_DRY_RUN_IF),
    ]
    .iter()
    .map(|(job, position, condition)| ((*job).to_owned(), *position, (*condition).to_owned()))
    .collect();
    assert_eq!(conditioned, expected);

    // They are what the exception says: the pin, install and run of release-plz, the notes.
    let plan = release_job("plan")?;
    assert_eq!(step_at(&plan, 2, "run")?["run"].as_str(), Some(RELEASE_PIN));
    assert_eq!(step_at(&plan, 2, "run")?["id"].as_str(), Some("tools"));
    assert_eq!(
        string_map(&step_at(&plan, 3, "install")?["with"])?,
        map(&[("tool", "${{ steps.tools.outputs.spec }}")])
    );
    assert_eq!(
        step_at(&plan, 4, "run")?["run"].as_str(),
        Some(RELEASE_PLZ_UPDATE)
    );
    assert_eq!(
        step_at(&plan, 6, "run")?["run"].as_str(),
        Some(RELEASE_NOTES_CHECK)
    );
    Ok(())
}

#[test]
fn the_release_env_exception_is_exactly_its_steps() -> TestResult {
    let mut with_env = Vec::new();
    for job in release_step_jobs()? {
        for (position, step) in job.steps()?.iter().enumerate() {
            if !step["env"].is_badvalue() {
                with_env.push((job.name.clone(), position));
            }
            // No `with:` of any step gets a token or a secret.
            let mut out = String::new();
            yaml_rust2::YamlEmitter::new(&mut out).dump(step)?;
            let token_in_env =
                string_map(&step["env"]).is_ok_and(|env| env.values().any(|value| value == TOKEN));
            assert_eq!(
                out.contains("github.token"),
                token_in_env,
                "{}, step {position}",
                job.name
            );
            assert!(!out.contains("secrets."), "{}, step {position}", job.name);
        }
    }
    let expected: Vec<(String, usize)> = RELEASE_ENV_STEPS
        .iter()
        .map(|(job, position)| ((*job).to_owned(), *position))
        .collect();
    assert_eq!(with_env, expected);
    // The token reaches only the step that runs `gh release`.
    for (job, position) in RELEASE_ENV_STEPS {
        let env = release_step_env(job, position).ok_or("no env")?;
        let has_token = env.values().any(|value| value == TOKEN);
        assert_eq!(
            has_token,
            (job, position) == ("publish", 2),
            "{job}, {position}"
        );
    }
    let publish = release_job("publish")?;
    assert!(
        step_at(&publish, 2, "run")?["run"]
            .as_str()
            .is_some_and(|run| run.contains("gh release"))
    );
    Ok(())
}
