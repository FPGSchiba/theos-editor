//! The shape of `.github/workflows/os-checks.yml`, the called workflow that runs the per-OS jobs,
//! and of the `platform` job of `platforms.yml` that calls it (P56 spec §5.3).
//!
//! The workflow is called once per operating system: by `platforms.yml` for each selected OS, and
//! by the release workflow (P49) for its four. These tests parse the real files, so a change that
//! breaks one of the rules below fails here, before it fails on GitHub.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::PathBuf;

use yaml_rust2::{Yaml, YamlLoader};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const OS_CHECKS: &str = "os-checks.yml";
const PLATFORMS: &str = "platforms.yml";

/// The entry the called workflow reads its OS from.
const PLATFORM: &str = "fromJSON(inputs.platform)";

/// The pending and the final status step texts: the status of `platforms result / <os>`.
const PENDING: &str = "gh api --method POST \"repos/$GITHUB_REPOSITORY/statuses/$SHA\" -f state=pending -f context=\"platforms result / $NAME\" -f description=running -f target_url=\"$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID\"";
const RESULT: &str = "STATE=\"${STATE:-error}\"; gh api --method POST \"repos/$GITHUB_REPOSITORY/statuses/$SHA\" -f state=\"$STATE\" -f context=\"platforms result / $NAME\" -f description=\"finished with $STATE\" -f target_url=\"$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID\"";

fn read(file: &str) -> TestResult<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has no parent folder")?
        .to_path_buf();
    Ok(fs::read_to_string(
        root.join(".github/workflows").join(file),
    )?)
}

fn workflow(file: &str) -> TestResult<Yaml> {
    let mut documents = YamlLoader::load_from_str(&read(file)?)?;
    if documents.len() != 1 {
        return Err(format!("{file} has {} YAML documents", documents.len()).into());
    }
    Ok(documents.remove(0))
}

/// The job `id` of a workflow.
fn job(file: &str, id: &str) -> TestResult<Yaml> {
    let node = workflow(file)?["jobs"][id].clone();
    if node.is_badvalue() {
        return Err(format!("{file} has no job {id}").into());
    }
    Ok(node)
}

fn ids(file: &str) -> TestResult<Vec<String>> {
    workflow(file)?["jobs"]
        .as_hash()
        .ok_or("no jobs")?
        .keys()
        .map(|key| Ok(key.as_str().ok_or("a job id")?.to_owned()))
        .collect()
}

fn steps(job: &Yaml) -> TestResult<&[Yaml]> {
    Ok(job["steps"].as_vec().ok_or("a job has no steps")?)
}

fn scalar(node: &Yaml) -> Option<String> {
    match node {
        Yaml::String(text) => Some(text.clone()),
        Yaml::Boolean(value) => Some(value.to_string()),
        Yaml::Integer(value) => Some(value.to_string()),
        _ => None,
    }
}

fn string_map(node: &Yaml) -> TestResult<BTreeMap<String, String>> {
    let mut found = BTreeMap::new();
    for (key, value) in node.as_hash().ok_or("not a mapping")? {
        found.insert(
            key.as_str().ok_or("a key")?.to_owned(),
            scalar(value).ok_or("a value")?,
        );
    }
    Ok(found)
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

fn keys(node: &Yaml) -> BTreeSet<String> {
    node.as_hash()
        .map(|hash| {
            hash.keys()
                .filter_map(|key| key.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn needs(job: &Yaml) -> Vec<String> {
    match &job["needs"] {
        Yaml::String(one) => vec![one.clone()],
        Yaml::Array(many) => many
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

/// The `run:` text of every step of a job.
fn commands(job: &Yaml) -> TestResult<Vec<String>> {
    Ok(steps(job)?
        .iter()
        .filter_map(|step| step["run"].as_str().map(str::to_owned))
        .collect())
}

/// The first step of a job that uses `action` (a prefix such as `actions/checkout@`).
fn step_using<'a>(job: &'a Yaml, action: &str) -> TestResult<&'a Yaml> {
    steps(job)?
        .iter()
        .find(|step| step["uses"].as_str().is_some_and(|u| u.starts_with(action)))
        .ok_or_else(|| format!("no step uses {action}").into())
}

// AC: CE-08T.2
#[test]
fn os_checks_is_a_called_workflow_with_three_inputs() -> TestResult {
    let file = workflow(OS_CHECKS)?;
    assert_eq!(keys(&file["on"]), set(&["workflow_call"]));
    let inputs = &file["on"]["workflow_call"]["inputs"];
    assert_eq!(keys(inputs), set(&["platform", "every", "status"]));
    assert_eq!(inputs["platform"]["type"].as_str(), Some("string"));
    assert_eq!(inputs["platform"]["required"].as_bool(), Some(true));
    assert_eq!(inputs["every"]["type"].as_str(), Some("boolean"));
    assert_eq!(inputs["every"]["default"].as_bool(), Some(false));
    assert_eq!(inputs["status"]["type"].as_str(), Some("boolean"));
    assert_eq!(inputs["status"]["default"].as_bool(), Some(false));
    // No outputs and no secrets: a caller needs only the success of its job.
    assert_eq!(keys(&file["on"]["workflow_call"]), set(&["inputs"]));
    Ok(())
}

// AC: CE-08T.2
#[test]
fn os_checks_job_graph() -> TestResult {
    assert_eq!(
        ids(OS_CHECKS)?,
        ["build", "shard", "checks", "ui", "verdict"]
    );
    let runner = format!("${{{{ {PLATFORM}.runner }}}}");
    let expect = [
        // A cold Intel macOS build of the release (#88 measured it) needs far more than an hour.
        ("build", "build", 150),
        ("shard", "shard (${{ matrix.name }})", 60),
        ("checks", "checks", 60),
        ("ui", "ui", 30),
        ("verdict", "verdict", 15),
    ];
    for (id, name, timeout) in expect {
        let node = job(OS_CHECKS, id)?;
        assert_eq!(node["name"].as_str(), Some(name), "{id}: name");
        assert_eq!(node["timeout-minutes"].as_i64(), Some(timeout), "{id}");
        let on = if id == "verdict" {
            "ubuntu-latest"
        } else {
            &runner
        };
        assert_eq!(node["runs-on"].as_str(), Some(on), "{id}: runs-on");
    }

    let build = job(OS_CHECKS, "build")?;
    assert_eq!(needs(&build), Vec::<String>::new());
    assert!(build["if"].is_badvalue());
    assert_eq!(
        string_map(&build["outputs"])?,
        map(&[("matrix", "${{ steps.build.outputs.matrix }}")])
    );

    let shard = job(OS_CHECKS, "shard")?;
    assert_eq!(needs(&shard), ["build"]);
    assert_eq!(
        shard["if"].as_str(),
        Some("needs.build.outputs.matrix != '[]'")
    );
    let strategy = &shard["strategy"];
    assert_eq!(
        keys(strategy),
        set(&["fail-fast", "max-parallel", "matrix"])
    );
    assert_eq!(strategy["fail-fast"].as_bool(), Some(false));
    // The number of shard jobs that run at once is the platform's, so a macOS leg stays inside
    // its runners.
    assert_eq!(
        strategy["max-parallel"].as_str(),
        Some(format!("${{{{ {PLATFORM}.shards }}}}").as_str())
    );
    assert_eq!(
        strategy["matrix"]["include"].as_str(),
        Some("${{ fromJSON(needs.build.outputs.matrix) }}")
    );

    // `checks` exists for a platform with `gate-checks`, `ui` for one with `ui`.
    let checks = job(OS_CHECKS, "checks")?;
    assert_eq!(needs(&checks), Vec::<String>::new());
    assert_eq!(
        checks["if"].as_str(),
        Some(format!("{PLATFORM}['gate-checks'] != ''").as_str())
    );
    let ui = job(OS_CHECKS, "ui")?;
    assert_eq!(needs(&ui), Vec::<String>::new());
    assert_eq!(ui["if"].as_str(), Some(format!("{PLATFORM}.ui").as_str()));

    let verdict = job(OS_CHECKS, "verdict")?;
    assert_eq!(
        needs(&verdict),
        ["build", "shard", "checks", "ui"],
        "the verdict waits for every job"
    );
    Ok(())
}

// The doc tests of `test` run in `build`, which runs on every leg (Windows, macOS, Intel macOS and
// the release's Linux) with no condition, after the setup and as the build step itself
// (`platforms build`, unit-tested to run them on its build). No other job runs them, and no step
// of any job has a condition on `gate-checks`: the `checks` job has it, as a whole.
// AC: CE-08T.2, CE-08R.6
#[test]
fn the_build_job_runs_the_doc_tests_on_every_leg() -> TestResult {
    let build = job(OS_CHECKS, "build")?;
    assert!(build["if"].is_badvalue(), "build runs on every leg");
    let steps_of_build = steps(&build)?;
    let step = steps_of_build
        .iter()
        .find(|step| step["id"].as_str() == Some("build"))
        .ok_or("build has no step `build`")?;
    assert!(step["if"].is_badvalue(), "the build step runs on every leg");
    assert_eq!(
        step["run"].as_str(),
        Some(
            "flag=\"\"; if [ \"$EVERY\" = true ]; then flag=--every; fi; cargo xtask platforms $flag build"
        )
    );
    assert_eq!(
        string_map(&step["env"])?,
        map(&[("EVERY", "${{ inputs.every }}")])
    );
    let text = read(OS_CHECKS)?;
    assert!(
        !text.contains("doc-tests"),
        "only the build runs the doc tests"
    );
    for id in ["build", "shard", "checks", "ui", "verdict"] {
        for step in steps(&job(OS_CHECKS, id)?)? {
            assert!(
                !step["if"]
                    .as_str()
                    .is_some_and(|c| c.contains("gate-checks")),
                "{id}: a step depends on gate-checks"
            );
        }
    }
    let checks = job(OS_CHECKS, "checks")?;
    let gate = steps(&checks)?.last().ok_or("checks has no steps")?;
    assert!(
        gate["run"]
            .as_str()
            .is_some_and(|run| run.contains("cargo xtask gate --only \"$CHECKS\"")),
        "the last step of checks is the gate"
    );
    Ok(())
}

// AC: CE-08T.2
#[test]
fn platform_calls_os_checks_per_selected_os() -> TestResult {
    let platform = job(PLATFORMS, "platform")?;
    assert_eq!(platform["name"].as_str(), Some("${{ matrix.name }}"));
    assert_eq!(platform["needs"].as_str(), Some("select"));
    assert_eq!(
        platform["if"].as_str(),
        Some("needs.select.outputs.matrix != '[]'")
    );
    assert_eq!(
        platform["uses"].as_str(),
        Some("./.github/workflows/os-checks.yml")
    );
    // A call is a job of its own: no runner, no steps, no timeout.
    for key in ["runs-on", "steps", "timeout-minutes"] {
        assert!(platform[key].is_badvalue(), "a caller job has {key}");
    }
    assert_eq!(
        keys(&platform),
        set(&[
            "name",
            "needs",
            "if",
            "strategy",
            "concurrency",
            "permissions",
            "uses",
            "with"
        ])
    );
    assert_eq!(
        keys(&platform["strategy"]),
        set(&["fail-fast", "matrix"]),
        "one call per OS, none waiting for another"
    );
    assert_eq!(platform["strategy"]["fail-fast"].as_bool(), Some(false));
    assert_eq!(
        platform["strategy"]["matrix"]["include"].as_str(),
        Some("${{ fromJSON(needs.select.outputs.matrix) }}")
    );
    assert_eq!(
        string_map(&platform["permissions"])?,
        map(&[("contents", "read"), ("statuses", "write")])
    );
    assert_eq!(
        string_map(&platform["with"])?,
        map(&[
            ("platform", "${{ toJSON(matrix) }}"),
            ("every", "false"),
            (
                "status",
                "${{ github.event_name == 'pull_request' && github.event.pull_request.head.repo.full_name == github.repository }}"
            ),
        ])
    );
    assert!(platform["secrets"].is_badvalue());
    Ok(())
}

// AC: CE-08T.2
#[test]
fn the_build_uploads_the_engine_archive_apart() -> TestResult {
    let build = job(OS_CHECKS, "build")?;
    // Two artifacts: the engine archive apart, so only the engine's shard downloads it.
    let uploads: Vec<&Yaml> = steps(&build)?
        .iter()
        .filter(|step| {
            step["uses"]
                .as_str()
                .is_some_and(|uses| uses.starts_with("actions/upload-artifact@"))
        })
        .collect();
    assert_eq!(
        uploads.len(),
        3,
        "the build, the plan and the engine archive"
    );
    assert_eq!(
        string_map(&uploads[0]["with"])?,
        map(&[
            ("name", &format!("${{{{ {PLATFORM}.name }}}}-build")),
            (
                "path",
                "target/platform/\n!target/platform/engine.tar.zst\n"
            ),
            ("retention-days", "1"),
            ("compression-level", "0"),
            ("overwrite", "true"),
        ])
    );
    assert_eq!(
        string_map(&uploads[2]["with"])?,
        map(&[
            ("name", &format!("${{{{ {PLATFORM}.name }}}}-engine")),
            ("path", "target/platform/engine.tar.zst"),
            ("retention-days", "1"),
            ("compression-level", "0"),
            ("overwrite", "true"),
            // A run that builds only the gate package has no engine archive.
            ("if-no-files-found", "ignore"),
        ])
    );
    Ok(())
}

// AC: CE-08T.2
#[test]
fn a_shard_sets_up_only_what_its_entry_needs() -> TestResult {
    let shard = job(OS_CHECKS, "shard")?;
    let shard_steps = steps(&shard)?;
    // A shard sets up only what its entry needs: the history and the toolchain for the suites
    // whose tests run cargo, nextest alone at its pin, the engine archive for the engine's shard.
    let kinds: Vec<String> = steps(&shard)?
        .iter()
        .map(|step| {
            step["uses"].as_str().map_or_else(
                || "run".to_owned(),
                |uses| uses.split('@').next().unwrap_or(uses).to_owned(),
            )
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "actions/checkout",
            "actions/download-artifact",
            "actions/download-artifact",
            "run",
            "run",
            "run",
            "run",
            "taiki-e/install-action",
            "run",
            "actions/upload-artifact",
        ]
    );
    assert_eq!(
        string_map(&shard_steps[0]["with"])?,
        map(&[
            ("fetch-depth", "${{ matrix.toolchain && '0' || '1' }}"),
            ("persist-credentials", "false"),
        ])
    );
    assert!(shard_steps[1]["if"].is_badvalue());
    assert_eq!(
        string_map(&shard_steps[1]["with"])?,
        map(&[
            ("name", &format!("${{{{ {PLATFORM}.name }}}}-build")),
            ("path", "target/platform"),
        ])
    );
    assert_eq!(
        shard_steps[2]["if"].as_str(),
        Some("matrix.suite == 'engine'")
    );
    assert_eq!(
        string_map(&shard_steps[2]["with"])?,
        map(&[
            ("name", &format!("${{{{ {PLATFORM}.name }}}}-engine")),
            ("path", "target/platform"),
        ])
    );
    assert_eq!(shard_steps[5]["if"].as_str(), Some("matrix.toolchain"));
    assert_eq!(
        shard_steps[5]["run"]
            .as_str()
            .and_then(|run| run.lines().next()),
        Some("rustup toolchain install")
    );
    assert_eq!(
        shard_steps[6]["run"].as_str(),
        Some(
            "spec=\"$(target/platform/xtask --root . tools --print-install-spec --tool \
             cargo-nextest)\"\necho \"spec=${spec}\" >> \"$GITHUB_OUTPUT\"\n"
        )
    );
    assert_eq!(shard_steps[6]["id"].as_str(), Some("tools"));
    assert_eq!(
        string_map(&shard_steps[7]["with"])?,
        map(&[("tool", "${{ steps.tools.outputs.spec }}")])
    );
    Ok(())
}

// The shard starts `cargo-nextest` directly, not through cargo and rustup's proxy, so the job
// sets what `cargo nextest run` gives the tests: the toolchain (`RUSTUP_TOOLCHAIN`) and its cargo
// (`CARGO`). A test that runs cargo in a fixture outside the workspace has no
// `rust-toolchain.toml` to pick the pinned toolchain; without them it got the runner's default
// cargo, whose build layout and lock handling differ (live run 47186223607, Windows and macOS).
// AC: CE-08T.2
#[test]
fn a_shard_that_runs_cargo_gives_its_tests_the_pinned_toolchain() -> TestResult {
    let shard = job(OS_CHECKS, "shard")?;
    let install = steps(&shard)?
        .iter()
        .find(|step| {
            step["run"]
                .as_str()
                .is_some_and(|run| run.starts_with("rustup toolchain install"))
        })
        .ok_or("no toolchain step")?;
    assert_eq!(install["if"].as_str(), Some("matrix.toolchain"));
    assert_eq!(
        install["run"].as_str(),
        Some(
            "rustup toolchain install\n\
             toolchain=\"$(rustup show active-toolchain | cut -d ' ' -f 1)\"\n\
             cargo=\"$(rustup which cargo)\"\n\
             echo \"RUSTUP_TOOLCHAIN=${toolchain}\" >> \"$GITHUB_ENV\"\n\
             echo \"CARGO=${cargo}\" >> \"$GITHUB_ENV\"\n"
        )
    );
    Ok(())
}

// AC: CE-08T.2
#[test]
fn shards_run_from_the_build_s_archive_at_the_same_path() -> TestResult {
    let shard = job(OS_CHECKS, "shard")?;
    let found = commands(&shard)?;
    assert!(found.iter().any(|c| c == "chmod +x target/platform/xtask*"));
    // The same checkout path as the build, so the archive's paths resolve: no remap, no
    // `path:` on the checkout.
    assert!(
        !read(OS_CHECKS)?.contains("workspace-remap"),
        "the shards run the archive where it was built"
    );
    assert!(step_using(&shard, "actions/checkout@")?["with"]["path"].is_badvalue());
    let run = steps(&shard)?
        .iter()
        .find(|step| !step["env"]["SHARD_ARCHIVE"].is_badvalue())
        .ok_or("no shard step")?;
    assert_eq!(
        run["run"].as_str(),
        Some("target/platform/xtask --root . platforms shard")
    );
    assert_eq!(
        string_map(&run["env"])?,
        map(&[
            ("SHARD_ARCHIVE", "${{ matrix.archive }}"),
            ("SHARD_PROFILE", "${{ matrix.profile }}"),
            ("SHARD_FILTER", "${{ matrix.filter }}"),
            ("SHARD_PARTITION", "${{ matrix.partition }}"),
        ])
    );
    // The test binaries of Linux load the GUI libraries.
    let apt = steps(&shard)?
        .iter()
        .find(|step| step["run"].as_str().is_some_and(|r| r.contains("apt-get")))
        .ok_or("no apt step")?;
    assert_eq!(apt["if"].as_str(), Some("runner.os == 'Linux'"));
    assert!(
        apt["run"]
            .as_str()
            .is_some_and(|r| r.contains("gate/linux-packages.txt"))
    );
    // The report is uploaded also when the shard failed, under the entry's id.
    let report = steps(&shard)?.last().ok_or("no steps")?;
    assert_eq!(report["if"].as_str(), Some("always()"));
    assert_eq!(
        report["with"]["name"].as_str(),
        Some(format!("${{{{ {PLATFORM}.name }}}}-junit-${{{{ matrix.id }}}}").as_str())
    );
    Ok(())
}

// AC: CE-08T.2
#[test]
fn the_verdict_runs_always_on_linux() -> TestResult {
    let verdict = job(OS_CHECKS, "verdict")?;
    assert_eq!(verdict["runs-on"].as_str(), Some("ubuntu-latest"));
    assert_eq!(verdict["if"].as_str(), Some("always()"));
    let found = steps(&verdict)?;
    let step = found
        .iter()
        .find(|step| step["id"].as_str() == Some("verdict"))
        .ok_or("no verdict step")?;
    assert_eq!(
        step["run"].as_str(),
        Some("target/xtask-bin/debug/xtask --root . platforms verdict")
    );
    assert_eq!(
        string_map(&step["env"])?,
        map(&[
            ("PLATFORM", "${{ inputs.platform }}"),
            ("BUILD_RESULT", "${{ needs.build.result }}"),
            ("SHARD_RESULT", "${{ needs.shard.result }}"),
            ("CHECKS_RESULT", "${{ needs.checks.result }}"),
            ("UI_RESULT", "${{ needs.ui.result }}"),
        ])
    );
    let downloads: Vec<&Yaml> = found
        .iter()
        .filter(|step| {
            step["uses"]
                .as_str()
                .is_some_and(|u| u.starts_with("actions/download-artifact@"))
        })
        .collect();
    assert_eq!(downloads.len(), 2);
    assert_eq!(
        downloads[0]["if"].as_str(),
        Some("needs.build.result == 'success'")
    );
    // Only the small plan, not the archives of the build, at the path `platforms verdict` reads.
    assert_eq!(
        string_map(&downloads[0]["with"])?,
        map(&[
            ("name", &format!("${{{{ {PLATFORM}.name }}}}-plan")),
            ("path", "target/platform"),
        ])
    );
    let build = job(OS_CHECKS, "build")?;
    let plan = steps(&build)?
        .iter()
        .filter(|step| {
            step["uses"]
                .as_str()
                .is_some_and(|uses| uses.starts_with("actions/upload-artifact@"))
        })
        .nth(1)
        .ok_or("the build uploads no plan")?;
    assert_eq!(
        string_map(&plan["with"])?,
        map(&[
            ("name", &format!("${{{{ {PLATFORM}.name }}}}-plan")),
            ("path", "target/platform/expected.json"),
            ("retention-days", "1"),
            ("overwrite", "true"),
        ])
    );
    assert_eq!(
        string_map(&downloads[1]["with"])?,
        map(&[
            ("pattern", &format!("${{{{ {PLATFORM}.name }}}}-junit-*")),
            ("path", "target/platform/reports"),
        ])
    );
    Ok(())
}

// AC: CE-08T.2
#[test]
fn os_checks_has_no_concurrency_and_requests_no_statuses() -> TestResult {
    let file = workflow(OS_CHECKS)?;
    // The callers decide what cancels: a push never cancels a release dry run.
    assert!(file["concurrency"].is_badvalue());
    assert!(
        file["permissions"].is_badvalue(),
        "a called workflow inherits the token of its caller"
    );
    for id in ids(OS_CHECKS)? {
        let node = job(OS_CHECKS, &id)?;
        assert!(node["concurrency"].is_badvalue(), "{id}");
        // The token and the values reach the steps that need them, never a whole job.
        assert!(node["env"].is_badvalue(), "{id}: a job-level env");
        match id.as_str() {
            "shard" | "checks" | "ui" => assert_eq!(
                string_map(&node["permissions"])?,
                map(&[("contents", "read")]),
                "{id}: it never writes a status"
            ),
            _ => assert!(node["permissions"].is_badvalue(), "{id}"),
        }
    }
    assert!(!read(OS_CHECKS)?.contains("pull_request_target"));
    Ok(())
}

// AC: CE-08T.2, CE-08P.1
#[test]
fn the_status_steps_follow_the_input() -> TestResult {
    let build = job(OS_CHECKS, "build")?;
    let pending = &steps(&build)?[0];
    assert_eq!(pending["if"].as_str(), Some("inputs.status"));
    assert_eq!(pending["run"].as_str(), Some(PENDING));
    assert_eq!(pending["shell"].as_str(), Some("bash"));
    assert_eq!(
        string_map(&pending["env"])?,
        map(&[
            ("SHA", "${{ github.event.pull_request.head.sha }}"),
            ("NAME", &format!("${{{{ {PLATFORM}.name }}}}")),
            ("GH_TOKEN", "${{ github.token }}"),
        ])
    );

    let verdict = job(OS_CHECKS, "verdict")?;
    let last = steps(&verdict)?.last().ok_or("no steps")?;
    assert_eq!(
        last["if"].as_str(),
        Some("${{ always() && inputs.status && steps.verdict.outputs.status != 'none' }}")
    );
    assert_eq!(last["run"].as_str(), Some(RESULT));
    assert_eq!(last["shell"].as_str(), Some("bash"));
    assert_eq!(
        string_map(&last["env"])?,
        map(&[
            ("SHA", "${{ github.event.pull_request.head.sha }}"),
            ("NAME", &format!("${{{{ {PLATFORM}.name }}}}")),
            ("STATE", "${{ steps.verdict.outputs.status }}"),
            ("GH_TOKEN", "${{ github.token }}"),
        ])
    );
    // No other step writes a status.
    for id in ids(OS_CHECKS)? {
        for run in commands(&job(OS_CHECKS, &id)?)? {
            assert_eq!(
                run.contains("gh api "),
                run == PENDING || run == RESULT,
                "{id}: {run}"
            );
        }
    }
    Ok(())
}

// AC: CE-08T.2
#[test]
fn the_release_can_call_os_checks() -> TestResult {
    let file = workflow(OS_CHECKS)?;
    let call = &file["on"]["workflow_call"];
    // The release passes `platform`, `every: true` and `status: false`: it has no pull request
    // to write a status to.
    assert!(call["secrets"].is_badvalue());
    assert_eq!(call["inputs"]["status"]["default"].as_bool(), Some(false));
    assert_eq!(call["inputs"]["every"]["default"].as_bool(), Some(false));
    let text = read(OS_CHECKS)?;
    assert!(!text.contains("secrets."), "no secret is read");
    // No job of the workflow may ask for more than `contents: read`, which the release grants.
    assert!(!text.contains("statuses: write"));
    assert!(!text.contains("actions: write"));
    // The Linux needs follow the runner, not the name of the entry.
    assert!(text.contains("runner.os == 'Linux'"));
    assert!(!text.contains("== 'linux'"));
    // The called workflow sets what it builds with: its caller's `env` does not reach it.
    assert_eq!(
        string_map(&file["env"])?,
        map(&[
            ("CARGO_PROFILE_DEV_DEBUG", "line-tables-only"),
            ("CARGO_PROFILE_TEST_DEBUG", "line-tables-only"),
        ])
    );
    Ok(())
}

// AC: CE-08T.1
#[test]
fn os_checks_saves_only_through_setup() -> TestResult {
    let text = read(OS_CHECKS)?;
    for forbidden in [
        "actions/cache",
        "github.ref",
        "refs/heads/main",
        "save-xtask",
    ] {
        assert!(
            !text.contains(forbidden),
            "os-checks.yml spells {forbidden}: every save goes through the actions, which carry \
             the save condition"
        );
    }
    for id in ids(OS_CHECKS)? {
        for step in steps(&job(OS_CHECKS, &id)?)? {
            if step["uses"].as_str() != Some("./.github/actions/setup") {
                continue;
            }
            let key = step["with"]["cache-key"].as_str().ok_or("no cache-key")?;
            // `<os>-build` and `<os>-checks`, which the schedule saves; the release's Linux leg
            // restores the caches `main` saves for the same builds instead: `ci`'s `test` (the
            // whole workspace's tests) and `gate` (xtask, for `ui`). By the runner, as every
            // Linux need of the workflow.
            let (kind, linux) = if id == "build" {
                ("build", "test")
            } else {
                ("checks", "gate")
            };
            let expected = format!(
                "${{{{ runner.os == 'Linux' && '{linux}' || format('{{0}}-{kind}', {PLATFORM}.name) }}}}"
            );
            assert_eq!(key, expected, "{id}");
            // A literal or nothing: no expression decides whether a job saves.
            if let Some(save) = scalar(&step["with"]["save-cache"]) {
                assert_eq!(save, "false", "{id}");
            }
        }
    }
    // Only the build saves the Rust cache, once per OS; `checks` shares the key family but
    // restores its own, and `ui` only restores.
    let ui = job(OS_CHECKS, "ui")?;
    assert_eq!(
        scalar(&step_using(&ui, "./.github/actions/setup")?["with"]["save-cache"]).as_deref(),
        Some("false")
    );
    Ok(())
}

// AC: CE-08T.2
#[test]
fn every_run_step_of_os_checks_has_a_shell_and_no_expression() -> TestResult {
    for id in ids(OS_CHECKS)? {
        for (position, step) in steps(&job(OS_CHECKS, &id)?)?.iter().enumerate() {
            if let Some(run) = step["run"].as_str() {
                assert_eq!(
                    step["shell"].as_str(),
                    Some("bash"),
                    "{id}, step {position}"
                );
                assert!(!run.contains("${{"), "{id}, step {position}: {run}");
            }
        }
    }
    Ok(())
}
