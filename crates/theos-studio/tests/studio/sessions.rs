//! Two agent sessions in two processes (P07 §5.15): CE-23.1 and CE-23.2.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use theos_studio::Workspace;
use theos_studio::create::{NewRequest, create};
use theos_studio::propose::propose;

use crate::common::{Error, HelperProcess, TestResult, spawn_helper};
use crate::helper::HelperTask;
use crate::propose::{git_of, open, project, request};
use crate::repo::Repo;

const TAGS: [&str; 2] = ["alpha", "bravo"];
const CREATES: usize = 10;
const SHRINE: &str = "world/synthetic-band/f04-synthetic/fates-shrine.md";

/// One helper process and the files it signals through.
struct Agent {
    tag: &'static str,
    process: HelperProcess,
    done: PathBuf,
    release: PathBuf,
}

/// What a finished helper reported.
struct Report {
    session: String,
    ids: Vec<String>,
}

impl Agent {
    /// Waits for the done file and reads it. A helper makes seven proposals, each waiting its
    /// turn at the repo lock; in a full, loaded test run that takes more than the 30 s a start
    /// signal gets, so it gets as long as the helper's exit does.
    fn report(&mut self) -> Result<Report, Error> {
        self.process
            .wait_for_within(&self.done, Duration::from_secs(300))?;
        let text = std::fs::read_to_string(&self.done)?;
        let mut lines = text.lines().map(str::to_owned);
        let session = lines.next().ok_or("no session id")?;
        Ok(Report {
            session,
            ids: lines.collect(),
        })
    }

    /// Lets the helper close its session and waits for it to exit.
    fn finish(&mut self) -> TestResult {
        std::fs::write(&self.release, "release")?;
        let status = self.process.wait()?;
        assert!(status.success(), "helper {} exited with {status}", self.tag);
        Ok(())
    }
}

/// Starts both helpers, then creates the barrier, so that they race.
fn race(repo: &Repo, scratch: &Path) -> Result<Vec<Agent>, Error> {
    let barrier = scratch.join("barrier");
    let mut agents = Vec::new();
    for tag in TAGS {
        let done = scratch.join(format!("{tag}.done"));
        let release = scratch.join(format!("{tag}.release"));
        let process = spawn_helper(&HelperTask::OpenAndPropose {
            project: repo.top().to_path_buf(),
            git_config: repo.config_path().to_path_buf(),
            barrier: barrier.clone(),
            tag: tag.to_owned(),
            creates: CREATES,
            done: done.clone(),
            release: release.clone(),
        })?;
        agents.push(Agent {
            tag,
            process,
            done,
            release,
        });
    }
    std::fs::write(&barrier, "go")?;
    Ok(agents)
}

/// Starts the race and collects both reports.
fn raced(repo: &Repo, scratch: &Path) -> Result<(Vec<Agent>, Vec<Report>), Error> {
    let mut agents = race(repo, scratch)?;
    let reports = agents
        .iter_mut()
        .map(Agent::report)
        .collect::<Result<Vec<_>, _>>()?;
    Ok((agents, reports))
}

type Files = BTreeMap<String, Vec<u8>>;

/// Every file of the working tree by path and bytes, `.git` and `.theos` left out: the cache and
/// the session registry change by design.
fn tree(top: &Path) -> Result<Files, Error> {
    fn walk(top: &Path, dir: &Path, found: &mut Files) -> TestResult {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            let rel = path.strip_prefix(top)?.to_string_lossy().replace('\\', "/");
            if rel == ".git" || rel == ".theos" {
                continue;
            }
            if path.is_dir() {
                walk(top, &path, found)?;
            } else {
                found.insert(rel, std::fs::read(&path)?);
            }
        }
        Ok(())
    }
    let mut found = Files::new();
    walk(top, top, &mut found)?;
    Ok(found)
}

/// What the human tree holds: its files, its index file and its status.
fn human_state(repo: &Repo) -> Result<(Files, Vec<u8>, String), Error> {
    let status = repo.run(&["--no-optional-locks", "status", "--porcelain"])?;
    Ok((
        tree(repo.top())?,
        std::fs::read(repo.top().join(".git/index"))?,
        status,
    ))
}

/// The number of an id such as `T-0912`.
fn number(id: &str) -> Result<u64, Error> {
    Ok(id.rsplit('-').next().ok_or("id")?.parse()?)
}

/// The numbers of the ids of `prefix` in `ids`.
fn numbers(ids: &[String], prefix: &str) -> Result<Vec<u64>, Error> {
    ids.iter()
        .filter(|id| id.starts_with(&format!("{prefix}-")))
        .map(|id| number(id))
        .collect()
}

/// The lowest and highest of `numbers`.
fn span(numbers: &[u64]) -> Result<(u64, u64), Error> {
    let low = numbers.iter().min().ok_or("no ids")?;
    let high = numbers.iter().max().ok_or("no ids")?;
    Ok((*low, *high))
}

fn lines(text: &str) -> BTreeSet<String> {
    text.lines().map(str::to_owned).collect()
}

// AC: CE-23.1
#[test]
fn two_sessions_never_touch_human_or_each_other() -> TestResult {
    let repo = project()?;
    let scratch = tempfile::tempdir()?;
    let base = repo.run(&["rev-parse", "HEAD"])?.trim().to_owned();
    let before = human_state(&repo)?;
    assert_eq!(before.2, "", "the human tree starts clean");

    let (mut agents, reports) = raced(&repo, scratch.path())?;

    assert!(human_state(&repo)? == before, "the human tree changed");
    assert_eq!(repo.run(&["rev-parse", "HEAD"])?.trim(), base);
    let mut added_by = Vec::new();
    for (agent, report) in agents.iter().zip(&reports) {
        let range = format!("{base}..agent/{}", report.session);
        let added = lines(&repo.run(&["diff", "--name-only", "--diff-filter=A", &range])?);
        let changed = lines(&repo.run(&["diff", "--name-only", &range])?);
        // The branch holds its own records and the shared shrine, nothing else.
        assert!(changed.contains(SHRINE), "{changed:?}");
        assert!(changed.iter().all(|p| added.contains(p) || p == SHRINE));
        let other = TAGS.iter().find(|t| **t != agent.tag).ok_or("tag")?;
        assert!(added.iter().all(|p| !p.contains(other)), "{added:?}");
        // Every commit carries only its own session trailer.
        let log = repo.run(&["log", "--format=%B", &range])?;
        let trailers: BTreeSet<&str> = log.lines().filter(|l| l.starts_with("Session:")).collect();
        assert_eq!(
            trailers,
            BTreeSet::from([format!("Session: {}", report.session).as_str()])
        );
        // The session's worktree holds the fixture and what its branch added, nothing more.
        let worktree = repo
            .top()
            .join(".theos/cache/worktrees")
            .join(&report.session);
        let in_worktree: BTreeSet<String> = tree(&worktree)?.into_keys().collect();
        let expected: BTreeSet<String> = tree(repo.top())?
            .into_keys()
            .chain(added.iter().cloned())
            .collect();
        assert_eq!(in_worktree, expected, "worktree of {}", agent.tag);
        added_by.push(added);
    }
    assert!(added_by[0].is_disjoint(&added_by[1]));
    assert_ne!(reports[0].session, reports[1].session);
    for agent in &mut agents {
        agent.finish()?;
    }
    assert!(human_state(&repo)? == before, "the human tree changed");
    Ok(())
}

/// The id `create` (`theos new`) gives a new record of `kind` in the human tree.
fn human_new(repo: &Repo, kind: &str) -> Result<String, Error> {
    let mut workspace = Workspace::open(repo.top())?;
    let set = if kind == "clue" {
        vec![("reveals".to_owned(), "T-001".to_owned())]
    } else {
        Vec::new()
    };
    let request = NewRequest {
        kind,
        id: None,
        title: None,
        set: &set,
    };
    Ok(create(&mut workspace, &request)?.id)
}

// AC: CE-23.2
#[test]
fn ids_never_collide() -> TestResult {
    let repo = project()?;
    let scratch = tempfile::tempdir()?;
    let (mut agents, reports) = raced(&repo, scratch.path())?;

    let all: Vec<String> = reports.iter().flat_map(|r| r.ids.clone()).collect();
    assert_eq!(all.len(), 4 * CREATES);
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len());
    let mut truth_highest = 0;
    for (prefix, kind) in [("T", "truth"), ("C", "clue")] {
        let mut spans = Vec::new();
        for report in &reports {
            let own = numbers(&report.ids, prefix)?;
            assert_eq!(own.len(), CREATES, "{:?}", report.ids);
            spans.push(span(&own)?);
        }
        assert!(
            spans[0].1 < spans[1].0 || spans[1].1 < spans[0].0,
            "{prefix} blocks overlap: {spans:?}"
        );
        // `theos new` while both sessions are open picks outside both blocks.
        let n = number(&human_new(&repo, kind)?)?;
        for (low, high) in &spans {
            assert!(n < *low || n > *high, "{prefix}-{n} lies in {low}..{high}");
        }
        if prefix == "T" {
            truth_highest = spans[0].1.max(spans[1].1);
        }
    }

    // A third session opened after one of them closed reserves above both.
    agents[0].finish()?;
    let git = git_of(&repo)?;
    let mut third = open(&repo, &git, &[])?;
    let step = serde_json::json!([{
        "op": "create", "kind": "truth",
        "fields": { "title": "Synthetic third truth", "target": "hinted" },
        "body": "Synthetic.\n"
    }]);
    propose(
        &mut third,
        &git,
        "codex_propose",
        &request("Synthetic third", step)?,
    )?;
    let block = third.file.ids.get("T").and_then(|b| b.first()).copied();
    let block = block.ok_or("the third session holds no block")?;
    assert!(block[0] > truth_highest, "{block:?} vs {truth_highest}");
    third.close(&git)?;
    agents[1].finish()?;
    Ok(())
}
