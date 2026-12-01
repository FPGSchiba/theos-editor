//! The body of the helper task `OpenAndPropose`: one agent session in its own process, for the
//! two-process tests of `sessions.rs`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use theos_studio::propose::propose;
use theos_studio::session::Session;

use crate::common::{Error, TestResult};
use crate::propose::{edit, request, set_title};

const SHRINE_LINE: &str = "Synthetic text of the shrine.";

/// What one helper process is told.
pub struct Job {
    pub root: PathBuf,
    pub git_config: PathBuf,
    pub barrier: PathBuf,
    pub tag: String,
    pub creates: usize,
    pub done: PathBuf,
    pub release: PathBuf,
}

/// Waits up to 60 s for the file `path`.
fn wait_for(path: &Path) -> TestResult {
    let start = Instant::now();
    while !path.exists() {
        if start.elapsed() > Duration::from_secs(60) {
            return Err(format!("timed out waiting for {}", path.display()).into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

/// The ids of the truths and clues in `worktree` that the fixture does not hold.
fn new_ids(worktree: &Path) -> Result<Vec<String>, Error> {
    let mut ids = Vec::new();
    for dir in ["lore/truths", "lore/clues"] {
        for entry in std::fs::read_dir(worktree.join(dir))? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            let stem = name.trim_end_matches(".md");
            if !matches!(stem, "T-001" | "T-002" | "T-003" | "C-001" | "C-002") {
                ids.push(stem.to_owned());
            }
        }
    }
    ids.sort();
    Ok(ids)
}

fn truth(tag: &str, n: usize) -> Value {
    json!({
        "op": "create", "kind": "truth",
        "fields": { "title": format!("Synthetic truth {tag} {n}"), "target": "hinted" },
        "body": format!("Synthetic statement {tag} {n}.\n")
    })
}

fn clue(tag: &str, n: usize) -> Value {
    json!({
        "op": "create", "kind": "clue",
        "fields": {
            "title": format!("Synthetic clue {tag} {n}"), "reveals": "T-001",
            "moves_to": "hinted", "where": ["fates-shrine"], "gate": "T1",
            "vector": format!("synthetic vector {tag} {n}")
        },
        "body": format!("Synthetic clue text {tag} {n}.\n")
    })
}

/// Opens a session after the barrier, proposes, writes the done file (the session id on the first
/// line, then the new ids) and holds the session until the release file exists.
pub fn run(job: &Job) -> TestResult {
    let config = job.git_config.to_str().ok_or("config path")?;
    let git = theos_vcs::Git::find()?.with_env(&[
        ("GIT_CONFIG_GLOBAL", config),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_AUTHOR_NAME", "Synthetic"),
        ("GIT_AUTHOR_EMAIL", "synthetic@example.invalid"),
        ("GIT_COMMITTER_NAME", "Synthetic"),
        ("GIT_COMMITTER_EMAIL", "synthetic@example.invalid"),
    ]);
    let tag = job.tag.as_str();
    wait_for(&job.barrier)?;
    let mut session = Session::open(&job.root, &git, "synthetic-helper", "", &[])?;
    let hall = format!("{tag}-hall");
    let first = request(
        &format!("Synthetic {tag} hall and shrine"),
        json!([
            {
                "op": "create", "kind": "location", "id": hall,
                "fields": { "title": format!("Synthetic hall {tag}"), "parent": "f04-synthetic" }
            },
            edit(
                "fates-shrine",
                SHRINE_LINE,
                &format!("Synthetic text of the shrine, edited by {tag}.")
            ),
        ]),
    )?;
    propose(&mut session, &git, "codex_propose", &first)?;
    for start in (1..=job.creates).step_by(2) {
        let end = (start + 1).min(job.creates);
        let mut steps = Vec::new();
        for n in start..=end {
            steps.push(truth(tag, n));
            steps.push(clue(tag, n));
        }
        let batch = request(
            &format!("Synthetic {tag} records {start}"),
            Value::Array(steps),
        )?;
        propose(&mut session, &git, "codex_propose", &batch)?;
    }
    let last = request(
        &format!("Synthetic {tag} retitle"),
        json!([set_title(&hall, &format!("Synthetic hall {tag}, retitled"))]),
    )?;
    propose(&mut session, &git, "codex_propose", &last)?;

    let mut lines = vec![session.id().to_owned()];
    lines.extend(new_ids(&job.root.join(&session.file.worktree))?);
    let pending = job.done.with_extension("tmp");
    std::fs::write(&pending, lines.join("\n"))?;
    std::fs::rename(&pending, &job.done)?;
    wait_for(&job.release)?;
    session.close(&git)?;
    Ok(())
}
