//! The coverage of the commit a pull request is compared with.
//!
//! `measure_with` gives the per-crate coverage of a commit, which is the merge base of the pull
//! request and `main`. The commit is checked out in a temporary work tree at
//! `target/xtask/coverage/wt`, the tests run there under `cargo llvm-cov` in the build directory
//! of the head (`build_dir`), and the work tree is removed again whatever happened. A work tree
//! left behind by a run that was killed is replaced.
//!
//! The head's build directory is shared, so that cargo reuses the compiled dependencies and only
//! the workspace crates are built again. That is safe because the head's export is parsed before
//! the baseline runs, so whatever the baseline run does to the directory cannot change the head's
//! numbers, and because the units of the work tree's workspace crates have other paths than the
//! head's, so cargo builds them apart.
//!
//! The result is cached in `target/xtask/coverage/cache/<sha>-<toolchain>-<llvm-cov>.json`, with
//! the commit, the first twelve hex digits of the sha256 of the lines `release:` and
//! `commit-hash:` of `rustc -vV` and the version of cargo-llvm-cov. The toolchain in the name is
//! the one that measures: the baseline is measured by the cargo that runs the gate, in the work
//! tree, so the `rust-toolchain.toml` of the baseline commit does not decide which rustc is used
//! and is not part of the name. The rustc is the one that goes with that cargo (see
//! [`capture_rustc_version`](crate::process::capture_rustc_version)).
//!
//! The file is `{"commit": "<sha>", "crates": {...}}`: the per-crate numbers, not cargo-llvm-cov's
//! export, because an export has the absolute paths of the place it was made in and the numbers
//! are all the comparison needs. An entry that cannot be read, has no `commit` (the plain map of
//! earlier versions) or has a `commit` that differs from its name is ignored.
//!
//! When the merge base has no entry, `find` takes the entry of the nearest ancestor of the merge
//! base that is cached (the fewest commits between it and the merge base, then the smaller sha),
//! and `note` names it in the verdict. Only when no entry of the toolchain and cargo-llvm-cov
//! at hand is an ancestor is the merge base measured. `store` keeps the entry of `HEAD` and the
//! nearest ancestors of it, `KEEP` entries in all.
//!
//! A commit without `xtask/Cargo.toml` has no baseline: it is the one before the gate existed,
//! and there is nothing to run there, so `measure_with` gives `None`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{
    CrateCoverage, Llvm, Run, io_error, llvm_cov_report_command, llvm_cov_test_command,
    parse_llvm_cov, work_dir,
};
use crate::git::Git;
use crate::worktree::in_worktree;
use crate::{Error, Result};

type Coverage = BTreeMap<String, CrateCoverage>;

/// The file whose presence says that the commit has the gate.
const XTASK_MANIFEST: &str = "xtask/Cargo.toml";

/// How many entries the cache keeps: the one of `HEAD` and the nearest ancestors of it.
pub(crate) const KEEP: usize = 30;

/// Where a [`Baseline`] came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// The cache has the merge base itself.
    Exact,
    /// The cache has the nearest ancestor of the merge base that it has.
    Ancestor,
    /// Nothing usable was cached, so the merge base was measured.
    Measured,
}

/// The coverage a pull request is compared with, and the commit it is the coverage of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Baseline {
    /// The commit that was measured.
    pub commit: String,
    /// Its coverage per crate.
    pub coverage: Coverage,
    /// Where it came from.
    pub source: Source,
}

/// What the verdict says about the baseline. `merge_base` is the commit of the comparison; the
/// shas are cut to twelve digits.
pub(crate) fn note(baseline: &Baseline, merge_base: &str) -> String {
    let short = |sha: &str| sha.get(..12).unwrap_or(sha).to_owned();
    let merge_base = short(merge_base);
    match baseline.source {
        Source::Exact => format!("baseline: the merge base {merge_base}, from the cache"),
        Source::Ancestor => format!(
            "baseline: {}, the nearest cached ancestor of the merge base {merge_base}, which is \
             not cached",
            short(&baseline.commit)
        ),
        Source::Measured => format!(
            "baseline: the merge base {merge_base}, measured: no cached baseline of it or of an \
             ancestor"
        ),
    }
}

/// The cached baseline of the commit `merge_base`, or else of its nearest cached ancestor, or
/// `None` when the cache has neither. Nothing is measured.
///
/// # Errors
///
/// Fails when `merge_base` is unknown or git or the toolchain cannot be asked.
pub(crate) fn find(
    llvm: &dyn Llvm,
    root: &Path,
    merge_base: &str,
    cache_dir: &Path,
) -> Result<Option<Baseline>> {
    let git = Git::new(root);
    let sha = git.rev_parse(merge_base)?;
    let suffix = name_suffix(llvm, root)?;
    if let Some(coverage) = read_cache(&cache_dir.join(format!("{sha}{suffix}")), &sha) {
        return Ok(Some(Baseline {
            commit: sha,
            coverage,
            source: Source::Exact,
        }));
    }
    let mut nearest: Option<(u64, Entry)> = None;
    for entry in entries(cache_dir, &suffix) {
        // A commit this repository does not know, or one that is not behind the merge base, is
        // not a candidate.
        if !git.is_ancestor(&entry.commit, &sha).unwrap_or(false) {
            continue;
        }
        let Ok(distance) = git.count(&format!("{}..{sha}", entry.commit)) else {
            continue;
        };
        let better = nearest
            .as_ref()
            .is_none_or(|(best, held)| (distance, &entry.commit) < (*best, &held.commit));
        if better {
            nearest = Some((distance, entry));
        }
    }
    Ok(nearest.map(|(_, entry)| Baseline {
        commit: entry.commit,
        coverage: entry.coverage,
        source: Source::Ancestor,
    }))
}

/// The baseline of the merge base `sha` from [`find`], else measured with `llvm` in a temporary
/// work tree that builds in `build_dir` and cached, and `None` when the commit has no
/// `xtask/Cargo.toml`. A relative `root` is taken from the current directory, because the paths in
/// the export are absolute.
///
/// # Errors
///
/// Fails when `sha` is unknown, git or cargo cannot run, the tests fail at the commit, or the
/// export is not what cargo-llvm-cov writes or has none of the files of the work tree.
pub(crate) fn measure_with(
    llvm: &dyn Llvm,
    root: &Path,
    sha: &str,
    cache_dir: &Path,
    build_dir: &Path,
) -> Result<Option<Baseline>> {
    // The paths in the export are absolute, and the work tree must be found from where cargo
    // runs, so a root that is relative would match none of them.
    let root = std::path::absolute(root).map_err(io_error(root))?;
    let git = Git::new(&root);
    let sha = git.rev_parse(sha)?;
    if git.show(&sha, XTASK_MANIFEST)?.is_none() {
        return Ok(None);
    }
    if let Some(found) = find(llvm, &root, &sha, cache_dir)? {
        return Ok(Some(found));
    }
    let cache = cache_file(llvm, &root, &sha, cache_dir)?;
    let work = work_dir(&root);
    let measured = in_worktree(&git, &work.join("wt"), &sha, |tree| {
        let export = work.join("base.json");
        // An export of an earlier run must not be taken for this one.
        if export.exists() {
            fs::remove_file(&export).map_err(io_error(&export))?;
        }
        let short = sha.get(..12).unwrap_or(&sha);
        let (args, why) = match llvm.run(tree, &export, Some(build_dir))? {
            Run::Measured => (None, String::new()),
            Run::TestsFailed => (
                Some(llvm_cov_test_command(Some(build_dir)).args),
                format!("the tests failed at the baseline commit {short}"),
            ),
            Run::ReportFailed => (
                Some(llvm_cov_report_command(&export, Some(build_dir)).args),
                format!(
                    "the tests passed at the baseline commit {short}, but `cargo llvm-cov \
                     report` could not merge the profiles or write the export"
                ),
            ),
        };
        if let Some(args) = args {
            return Err(Error::Command {
                program: "cargo".to_owned(),
                args,
                status: None,
                stderr: format!(
                    "{why}, so its coverage cannot be measured; cargo's output is above"
                ),
            });
        }
        let json = fs::read_to_string(&export).map_err(io_error(&export))?;
        parse_llvm_cov(&json, &llvm.cargo_root(tree)?)
    })?;
    write_cache(&cache, &sha, &measured)?;
    Ok(Some(Baseline {
        commit: sha,
        coverage: measured,
        source: Source::Measured,
    }))
}

/// Puts `coverage`, the head result of the commit `sha`, in the cache where `measure_with` looks
/// for a baseline, and removes the entries that are not among the [`KEEP`] nearest ancestors of
/// `sha` (itself included).
pub(crate) fn store(
    llvm: &dyn Llvm,
    root: &Path,
    sha: &str,
    cache_dir: &Path,
    coverage: &Coverage,
) -> Result<()> {
    let git = Git::new(root);
    let sha = git.rev_parse(sha)?;
    let cache = cache_file(llvm, root, &sha, cache_dir)?;
    write_cache(&cache, &sha, coverage)?;
    let mut ancestors = Vec::new();
    let mut others = Vec::new();
    for entry in entries(cache_dir, &name_suffix(llvm, root)?) {
        let distance = match git.is_ancestor(&entry.commit, &sha) {
            Ok(true) => git.count(&format!("{}..{sha}", entry.commit)).ok(),
            _ => None,
        };
        match distance {
            Some(distance) => ancestors.push((distance, entry)),
            None => others.push(entry),
        }
    }
    ancestors.sort_by(|(a, left), (b, right)| (a, &left.commit).cmp(&(b, &right.commit)));
    let dropped = ancestors.split_off(KEEP.min(ancestors.len()));
    for entry in dropped.into_iter().map(|(_, entry)| entry).chain(others) {
        fs::remove_file(&entry.path).map_err(io_error(&entry.path))?;
    }
    Ok(())
}

/// `<cache_dir>/<sha>-<toolchain>-<llvm-cov>.json`, see the module documentation.
fn cache_file(llvm: &dyn Llvm, root: &Path, sha: &str, cache_dir: &Path) -> Result<PathBuf> {
    Ok(cache_dir.join(format!("{sha}{}", name_suffix(llvm, root)?)))
}

/// `-<toolchain>-<llvm-cov>.json`: what the names of the entries of this run end with.
fn name_suffix(llvm: &dyn Llvm, root: &Path) -> Result<String> {
    let toolchain = short_hash(&llvm.toolchain(root)?);
    let version = llvm.version(root)?;
    Ok(format!("-{toolchain}-{version}.json"))
}

/// One readable entry of the cache.
struct Entry {
    commit: String,
    coverage: Coverage,
    path: PathBuf,
}

/// The readable entries of `cache_dir` whose names end with `suffix`.
fn entries(cache_dir: &Path, suffix: &str) -> Vec<Entry> {
    let Ok(dir) = fs::read_dir(cache_dir) else {
        return Vec::new();
    };
    let mut found: Vec<Entry> = dir
        .filter_map(|item| {
            let path = item.ok()?.path();
            let name = path.file_name()?.to_str()?;
            let commit = name.strip_suffix(suffix)?;
            let coverage = read_cache(&path, commit)?;
            Some(Entry {
                commit: commit.to_owned(),
                coverage,
                path,
            })
        })
        .collect();
    found.sort_by(|a, b| a.commit.cmp(&b.commit));
    found
}

#[derive(Serialize, Deserialize)]
struct CacheFile {
    commit: String,
    crates: Coverage,
}

/// The first twelve hex digits of the sha256 of `text`.
fn short_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .take(6)
        .fold(String::new(), |mut hex, byte| {
            // Writing to a `String` cannot fail.
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// The numbers of the entry at `path`, when it can be read and says it is of `commit`.
fn read_cache(path: &Path, commit: &str) -> Option<Coverage> {
    let text = fs::read_to_string(path).ok()?;
    let file: CacheFile = serde_json::from_str(&text).ok()?;
    (file.commit == commit && file.crates.values().all(|c| c.covered <= c.count))
        .then_some(file.crates)
}

/// Writes the entry through a temporary file, so that a run that is killed does not leave half
/// of one.
fn write_cache(path: &Path, commit: &str, coverage: &Coverage) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io_error(dir))?;
    }
    let file = CacheFile {
        commit: commit.to_owned(),
        crates: coverage.clone(),
    };
    let mut text = serde_json::to_string_pretty(&file).map_err(|_| Error::Parse {
        what: "the coverage to cache".to_owned(),
        message: "it cannot be written as JSON".to_owned(),
    })?;
    text.push('\n');
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, text).map_err(io_error(&temporary))?;
    fs::rename(&temporary, path).map_err(io_error(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::{TestResult, commit, git, init_repo};
    use serde_json::json;
    use std::cell::{Cell, RefCell};

    /// What the fake llvm-cov gives as the toolchain that measures, as `rustc -vV` has it.
    const TOOLCHAIN: &str =
        "release: 1.99.1\ncommit-hash: 5f94df4780000000000000000000000000000000";
    /// The first twelve hex digits of the sha256 of `TOOLCHAIN`.
    const TOOLCHAIN_HASH: &str = "f68bdbdd0a7c";
    /// Another toolchain, and the first twelve hex digits of the sha256 of it.
    const OTHER_TOOLCHAIN: &str =
        "release: 2.0.0\ncommit-hash: 5f94df4780000000000000000000000000000000";
    const OTHER_TOOLCHAIN_HASH: &str = "b839c233ecec";

    /// A `cargo llvm-cov` that gives `covered` of 100 lines to crate `a`, and notes what it saw
    /// in the directory it ran in.
    struct FakeLlvm {
        version: &'static str,
        toolchain: &'static str,
        covered: u64,
        fails: bool,
        runs: Cell<u32>,
        markers: RefCell<Vec<String>>,
        dirs: RefCell<Vec<PathBuf>>,
        targets: RefCell<Vec<Option<PathBuf>>>,
    }

    impl FakeLlvm {
        fn new(covered: u64) -> Self {
            Self {
                version: "0.9.1",
                toolchain: TOOLCHAIN,
                covered,
                fails: false,
                runs: Cell::new(0),
                markers: RefCell::new(Vec::new()),
                dirs: RefCell::new(Vec::new()),
                targets: RefCell::new(Vec::new()),
            }
        }
    }

    impl Llvm for FakeLlvm {
        fn version(&self, _root: &Path) -> Result<String> {
            Ok(self.version.to_owned())
        }

        fn toolchain(&self, _root: &Path) -> Result<String> {
            Ok(self.toolchain.to_owned())
        }

        fn build_dir(&self, root: &Path) -> Result<PathBuf> {
            Ok(root.join("build"))
        }

        fn run(&self, dir: &Path, output: &Path, target_dir: Option<&Path>) -> Result<Run> {
            self.runs.set(self.runs.get() + 1);
            self.dirs.borrow_mut().push(dir.to_path_buf());
            self.targets
                .borrow_mut()
                .push(target_dir.map(Path::to_path_buf));
            let marker = fs::read_to_string(dir.join("marker.txt")).map_err(io_error(dir))?;
            self.markers.borrow_mut().push(marker);
            if self.fails {
                return Ok(Run::TestsFailed);
            }
            // Absolute, as the compiler writes them.
            let absolute = std::path::absolute(dir).map_err(io_error(dir))?;
            let export = json!({
                "type": "llvm.coverage.json.export",
                "data": [{ "files": [{
                    "filename": format!("{}/crates/a/src/lib.rs", absolute.display()),
                    "summary": { "lines": { "count": 100, "covered": self.covered } },
                }]}],
            });
            fs::write(output, export.to_string()).map_err(io_error(output))?;
            Ok(Run::Measured)
        }
    }

    /// `super::measure_with` with only the numbers, for the tests that do not look at the source.
    fn measure_with(
        llvm: &dyn Llvm,
        root: &Path,
        sha: &str,
        cache_dir: &Path,
        build_dir: &Path,
    ) -> Result<Option<Coverage>> {
        super::measure_with(llvm, root, sha, cache_dir, build_dir)
            .map(|found| found.map(|baseline| baseline.coverage))
    }

    /// Writes the entry of `sha` as the fake llvm-cov and the toolchain `hash` name it.
    fn put(cache: &Path, sha: &str, hash: &str, coverage: &Coverage) -> TestResult {
        fs::create_dir_all(cache)?;
        let file = json!({ "commit": sha, "crates": coverage });
        fs::write(
            cache.join(format!("{sha}-{hash}-0.9.1.json")),
            file.to_string(),
        )?;
        Ok(())
    }

    /// The build directory of the head that the tests hand to `measure_with`.
    fn build() -> PathBuf {
        PathBuf::from("head-build")
    }

    /// Leaves something at the path of the work tree: the repository, the path, the commit.
    type Leave = fn(&Path, &Path, &str) -> TestResult;

    fn a(covered: u64) -> Coverage {
        BTreeMap::from([(
            "a".to_owned(),
            CrateCoverage {
                covered,
                count: 100,
            },
        )])
    }

    /// A repository whose first commit has `xtask/Cargo.toml` and a marker file, and whose
    /// second commit changes the marker. Returns the repository, its first commit
    /// and the cache directory.
    fn repo() -> TestResult<(tempfile::TempDir, String, PathBuf)> {
        let dir = init_repo()?;
        let path = dir.path();
        fs::write(path.join(".gitignore"), "target\n")?;
        fs::create_dir(path.join("xtask"))?;
        fs::write(path.join("xtask").join("Cargo.toml"), "[package]\n")?;
        fs::write(path.join("marker.txt"), "first")?;
        let first = commit(path, "feat: first")?;
        fs::write(path.join("marker.txt"), "second")?;
        commit(path, "feat: second")?;
        let cache = work_dir(path).join("cache");
        Ok((dir, first, cache))
    }

    fn entries(cache: &Path) -> TestResult<Vec<String>> {
        let mut names = Vec::new();
        if cache.exists() {
            for entry in fs::read_dir(cache)? {
                names.push(entry?.file_name().to_string_lossy().into_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    fn worktrees(dir: &Path) -> TestResult<usize> {
        Ok(git(dir, &["worktree", "list"])?.lines().count())
    }

    #[test]
    fn a_commit_without_xtask_has_no_baseline() -> TestResult {
        let dir = init_repo()?;
        fs::write(dir.path().join("marker.txt"), "x")?;
        let sha = commit(dir.path(), "feat: before the gate")?;
        let llvm = FakeLlvm::new(50);
        let cache = work_dir(dir.path()).join("cache");
        assert_eq!(
            measure_with(&llvm, dir.path(), &sha, &cache, &build())?,
            None
        );
        assert_eq!(llvm.runs.get(), 0);
        assert_eq!(entries(&cache)?, Vec::<String>::new());
        Ok(())
    }

    #[test]
    fn the_baseline_is_measured_in_a_work_tree_of_its_commit_which_is_removed() -> TestResult {
        let (dir, first, cache) = repo()?;
        let llvm = FakeLlvm::new(70);
        let measured = measure_with(&llvm, dir.path(), &first, &cache, &build())?;
        // The numbers are those of the export that was made inside the work tree.
        assert_eq!(measured, Some(a(70)));
        // The work tree had the commit that was asked for, not `HEAD`.
        assert_eq!(*llvm.markers.borrow(), ["first"]);
        assert_eq!(worktrees(dir.path())?, 1);
        assert!(!work_dir(dir.path()).join("wt").exists());
        Ok(())
    }

    #[test]
    fn the_cache_name_has_the_commit_the_toolchain_and_the_llvm_cov_version() -> TestResult {
        let (dir, first, cache) = repo()?;
        measure_with(&FakeLlvm::new(70), dir.path(), &first, &cache, &build())?;
        assert_eq!(
            entries(&cache)?,
            [format!("{first}-{TOOLCHAIN_HASH}-0.9.1.json")]
        );
        // A short name for the commit gives the same entry.
        let llvm = FakeLlvm::new(10);
        assert_eq!(
            measure_with(&llvm, dir.path(), &first[..10], &cache, &build())?,
            Some(a(70))
        );
        assert_eq!(llvm.runs.get(), 0);
        Ok(())
    }

    #[test]
    fn the_cache_key_names_the_toolchain_that_measures_not_the_one_in_the_commit() -> TestResult {
        let (dir, _, cache) = repo()?;
        // The commit asks for another toolchain, but the baseline is measured with the cargo
        // that runs the gate, so only that one is in the name.
        fs::write(
            dir.path().join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"2.0.0\"\n",
        )?;
        let second = commit(dir.path(), "chore: ask for another toolchain")?;
        measure_with(&FakeLlvm::new(70), dir.path(), &second, &cache, &build())?;
        assert_eq!(
            entries(&cache)?,
            [format!("{second}-{TOOLCHAIN_HASH}-0.9.1.json")]
        );
        Ok(())
    }

    #[test]
    fn another_measuring_toolchain_is_another_entry() -> TestResult {
        let (dir, first, cache) = repo()?;
        measure_with(&FakeLlvm::new(70), dir.path(), &first, &cache, &build())?;
        let other = FakeLlvm {
            toolchain: OTHER_TOOLCHAIN,
            ..FakeLlvm::new(60)
        };
        assert_eq!(
            measure_with(&other, dir.path(), &first, &cache, &build())?,
            Some(a(60))
        );
        assert_eq!(other.runs.get(), 1);
        assert_eq!(
            entries(&cache)?,
            [
                format!("{first}-{OTHER_TOOLCHAIN_HASH}-0.9.1.json"),
                format!("{first}-{TOOLCHAIN_HASH}-0.9.1.json"),
            ]
        );
        // Each toolchain finds its own entry again.
        let again = FakeLlvm::new(10);
        assert_eq!(
            measure_with(&again, dir.path(), &first, &cache, &build())?,
            Some(a(70))
        );
        assert_eq!(again.runs.get(), 0);
        Ok(())
    }

    #[test]
    fn a_toolchain_that_cannot_be_named_is_an_error_before_anything_runs() -> TestResult {
        struct NoToolchain;
        impl Llvm for NoToolchain {
            fn version(&self, _root: &Path) -> Result<String> {
                Ok("0.9.1".to_owned())
            }
            fn toolchain(&self, _root: &Path) -> Result<String> {
                Err(Error::Missing {
                    what: "the toolchain".to_owned(),
                })
            }
            fn build_dir(&self, root: &Path) -> Result<PathBuf> {
                Ok(root.join("build"))
            }

            fn run(&self, _dir: &Path, _out: &Path, _target: Option<&Path>) -> Result<Run> {
                panic!("nothing runs without a cache name");
            }
        }
        let (dir, first, cache) = repo()?;
        let result = measure_with(&NoToolchain, dir.path(), &first, &cache, &build());
        assert!(matches!(result, Err(Error::Missing { .. })), "{result:?}");
        assert_eq!(worktrees(dir.path())?, 1);
        Ok(())
    }

    /// A repository inside the workspace's `target` folder, so that a path to it relative to the
    /// folder the tests run in exists on every system: `../target/<name>`.
    fn relative_repo() -> TestResult<(tempfile::TempDir, PathBuf)> {
        let base = Path::new("..").join("target");
        fs::create_dir_all(&base)?;
        let dir = tempfile::tempdir_in(&base)?;
        let relative = base.join(
            dir.path()
                .file_name()
                .ok_or("temporary directory has no name")?,
        );
        git(dir.path(), &["init", "-q", "-b", "main"])?;
        git(dir.path(), &["config", "core.autocrlf", "false"])?;
        fs::write(dir.path().join(".gitignore"), "target\n")?;
        fs::create_dir(dir.path().join("xtask"))?;
        fs::write(dir.path().join("xtask").join("Cargo.toml"), "[package]\n")?;
        fs::write(dir.path().join("marker.txt"), "first")?;
        commit(dir.path(), "feat: first")?;
        Ok((dir, relative))
    }

    #[test]
    fn a_relative_root_is_made_absolute_before_the_run() -> TestResult {
        let (dir, relative) = relative_repo()?;
        assert!(relative.is_relative());
        let sha = git(dir.path(), &["rev-parse", "HEAD"])?;
        let cache = work_dir(&relative).join("cache");
        let llvm = FakeLlvm::new(70);
        // The export has absolute paths, so a root that is not absolute would find none of them.
        let measured = measure_with(&llvm, &relative, &sha, &cache, &build())?;
        assert_eq!(measured, Some(a(70)));
        let dirs = llvm.dirs.borrow();
        assert_eq!(dirs.len(), 1);
        assert!(dirs[0].is_absolute(), "{:?}", dirs[0]);
        assert!(!work_dir(&relative).join("wt").exists());
        assert_eq!(worktrees(dir.path())?, 1);
        Ok(())
    }

    #[test]
    fn a_cached_baseline_is_not_measured_again() -> TestResult {
        let (dir, first, cache) = repo()?;
        let llvm = FakeLlvm::new(70);
        measure_with(&llvm, dir.path(), &first, &cache, &build())?;
        let again = FakeLlvm::new(10);
        assert_eq!(
            measure_with(&again, dir.path(), &first, &cache, &build())?,
            Some(a(70))
        );
        assert_eq!(again.runs.get(), 0);
        Ok(())
    }

    #[test]
    fn a_cache_entry_of_another_toolchain_or_llvm_cov_is_not_used() -> TestResult {
        let (dir, first, cache) = repo()?;
        fs::create_dir_all(&cache)?;
        let stale = serde_json::to_string(&a(1))?;
        fs::write(
            cache.join(format!("{first}-000000000000-0.9.1.json")),
            &stale,
        )?;
        fs::write(
            cache.join(format!("{first}-{TOOLCHAIN_HASH}-0.9.0.json")),
            &stale,
        )?;
        let llvm = FakeLlvm::new(70);
        assert_eq!(
            measure_with(&llvm, dir.path(), &first, &cache, &build())?,
            Some(a(70))
        );
        assert_eq!(llvm.runs.get(), 1);
        assert_eq!(entries(&cache)?.len(), 3);
        // Another version of cargo-llvm-cov is another entry too.
        let newer = FakeLlvm {
            version: "0.9.2",
            ..FakeLlvm::new(60)
        };
        assert_eq!(
            measure_with(&newer, dir.path(), &first, &cache, &build())?,
            Some(a(60))
        );
        assert_eq!(entries(&cache)?.len(), 4);
        Ok(())
    }

    #[test]
    fn a_cache_entry_that_cannot_be_read_is_measured_again() -> TestResult {
        let (dir, first, cache) = repo()?;
        fs::create_dir_all(&cache)?;
        let entry = cache.join(format!("{first}-{TOOLCHAIN_HASH}-0.9.1.json"));
        let wrong = [
            "",
            "not json",
            "[1, 2]",
            r#"{"a": {"covered": "x", "count": 1}}"#,
            r#"{"a": {"covered": 5, "count": 1}}"#,
            r#"{"a": {"covered": 5, "count": 10}}"#,
        ];
        for text in wrong {
            fs::write(&entry, text)?;
            let llvm = FakeLlvm::new(70);
            assert_eq!(
                measure_with(&llvm, dir.path(), &first, &cache, &build())?,
                Some(a(70)),
                "{text}"
            );
            assert_eq!(llvm.runs.get(), 1, "{text}");
            assert_eq!(read_cache(&entry, &first), Some(a(70)), "{text}");
        }
        Ok(())
    }

    #[test]
    fn a_failed_run_is_an_error_without_a_work_tree_or_a_cache_entry() -> TestResult {
        let (dir, first, cache) = repo()?;
        let llvm = FakeLlvm {
            fails: true,
            ..FakeLlvm::new(70)
        };
        let result = measure_with(&llvm, dir.path(), &first, &cache, &build());
        let Err(Error::Command {
            program, stderr, ..
        }) = &result
        else {
            panic!("{result:?}");
        };
        assert_eq!(program, "cargo");
        assert!(stderr.contains(&first[..12]), "{stderr}");
        assert_eq!(worktrees(dir.path())?, 1);
        assert!(!work_dir(dir.path()).join("wt").exists());
        assert_eq!(entries(&cache)?, Vec::<String>::new());
        Ok(())
    }

    #[test]
    fn an_export_of_an_earlier_run_is_not_taken_for_this_one() -> TestResult {
        struct Silent;
        impl Llvm for Silent {
            fn version(&self, _root: &Path) -> Result<String> {
                Ok("0.9.1".to_owned())
            }
            fn toolchain(&self, _root: &Path) -> Result<String> {
                Ok("release: 1.99.1".to_owned())
            }
            fn build_dir(&self, root: &Path) -> Result<PathBuf> {
                Ok(root.join("build"))
            }

            fn run(&self, _dir: &Path, _out: &Path, _target: Option<&Path>) -> Result<Run> {
                Ok(Run::Measured)
            }
        }
        let (dir, first, cache) = repo()?;
        let work = work_dir(dir.path());
        fs::create_dir_all(&work)?;
        fs::write(work.join("base.json"), r#"{"data": []}"#)?;
        let result = measure_with(&Silent, dir.path(), &first, &cache, &build());
        assert!(matches!(result, Err(Error::Io { .. })), "{result:?}");
        assert_eq!(worktrees(dir.path())?, 1);
        Ok(())
    }

    #[test]
    fn an_unknown_commit_is_an_error() -> TestResult {
        let (dir, _, cache) = repo()?;
        let llvm = FakeLlvm::new(70);
        let unknown = measure_with(&llvm, dir.path(), "no-such-commit", &cache, &build());
        assert!(matches!(unknown, Err(Error::Command { .. })), "{unknown:?}");
        let option = measure_with(&llvm, dir.path(), "--output=x", &cache, &build());
        assert!(matches!(option, Err(Error::Parse { .. })), "{option:?}");
        assert_eq!(llvm.runs.get(), 0);
        Ok(())
    }

    #[test]
    fn what_a_killed_run_left_behind_is_replaced() -> TestResult {
        let (dir, first, cache) = repo()?;
        let path = dir.path();
        let tree = work_dir(path).join("wt");
        let leftovers: [(&str, Leave); 3] = [
            ("a registered work tree", |path, tree, first| {
                git(
                    path,
                    &[
                        "worktree",
                        "add",
                        "-q",
                        "--detach",
                        &tree.to_string_lossy(),
                        first,
                    ],
                )?;
                Ok(())
            }),
            ("a directory that is no work tree", |_, tree, _| {
                fs::create_dir_all(tree.join("deep"))?;
                fs::write(tree.join("deep").join("file.txt"), "left")?;
                Ok(())
            }),
            (
                "a registered work tree whose directory is gone",
                |path, tree, first| {
                    git(
                        path,
                        &[
                            "worktree",
                            "add",
                            "-q",
                            "--detach",
                            &tree.to_string_lossy(),
                            first,
                        ],
                    )?;
                    fs::remove_dir_all(tree)?;
                    Ok(())
                },
            ),
        ];
        for (what, leave) in leftovers {
            leave(path, &tree, &first)?;
            let llvm = FakeLlvm::new(70);
            let measured = measure_with(&llvm, path, &first, &cache, &build())?;
            assert_eq!(measured, Some(a(70)), "{what}");
            assert_eq!(worktrees(path)?, 1, "{what}");
            assert!(!tree.exists(), "{what}");
            fs::remove_dir_all(&cache)?;
        }
        Ok(())
    }

    #[test]
    fn the_head_result_of_a_push_is_what_the_next_pull_request_finds() -> TestResult {
        let (dir, first, cache) = repo()?;
        store(&FakeLlvm::new(0), dir.path(), &first, &cache, &a(88))?;
        assert_eq!(
            entries(&cache)?,
            [format!("{first}-{TOOLCHAIN_HASH}-0.9.1.json")]
        );
        let llvm = FakeLlvm::new(10);
        assert_eq!(
            measure_with(&llvm, dir.path(), &first, &cache, &build())?,
            Some(a(88))
        );
        assert_eq!(llvm.runs.get(), 0);
        // The entry is written whole, without the temporary file it went through.
        assert_eq!(entries(&cache)?.len(), 1);
        Ok(())
    }

    // AC: CE-08V.2
    #[test]
    fn the_tests_of_the_work_tree_run_in_the_given_build_directory() -> TestResult {
        let (dir, first, cache) = repo()?;
        let llvm = FakeLlvm::new(70);
        measure_with(&llvm, dir.path(), &first, &cache, &build())?;
        assert_eq!(*llvm.targets.borrow(), [Some(build())]);
        Ok(())
    }

    // AC: CE-08T.3
    #[test]
    fn an_exact_baseline_is_used() -> TestResult {
        let (dir, first, cache) = repo()?;
        put(&cache, &first, TOOLCHAIN_HASH, &a(77))?;
        let llvm = FakeLlvm::new(10);
        let found = find(&llvm, dir.path(), &first, &cache)?.ok_or("no baseline")?;
        assert_eq!(found.source, Source::Exact);
        assert_eq!(found.commit, first);
        assert_eq!(found.coverage, a(77));
        assert_eq!(llvm.runs.get(), 0);
        assert_eq!(
            note(&found, &first),
            format!("baseline: the merge base {}, from the cache", &first[..12])
        );
        Ok(())
    }

    // AC: CE-08T.3
    #[test]
    fn an_ancestor_s_baseline_is_used_and_named() -> TestResult {
        let (dir, first, cache) = repo()?;
        let second = git(dir.path(), &["rev-parse", "HEAD"])?;
        let third = commit(dir.path(), "feat: third")?;
        put(&cache, &first, TOOLCHAIN_HASH, &a(60))?;
        put(&cache, &second, TOOLCHAIN_HASH, &a(80))?;
        let llvm = FakeLlvm::new(10);
        let found = super::measure_with(&llvm, dir.path(), &third, &cache, &build())?
            .ok_or("no baseline")?;
        // The nearer of the two cached ancestors wins, and nothing is measured.
        assert_eq!(found.source, Source::Ancestor);
        assert_eq!(found.commit, second);
        assert_eq!(found.coverage, a(80));
        assert_eq!(llvm.runs.get(), 0);
        assert_eq!(
            note(&found, &third),
            format!(
                "baseline: {}, the nearest cached ancestor of the merge base {}, which is not \
                 cached",
                &second[..12],
                &third[..12]
            )
        );
        Ok(())
    }

    // AC: CE-08T.3
    #[test]
    fn a_non_ancestor_is_refused_and_measured() -> TestResult {
        let (dir, first, cache) = repo()?;
        let path = dir.path();
        git(path, &["switch", "-q", "-c", "side", &first])?;
        let side = commit(path, "fix: on the side")?;
        git(path, &["switch", "-q", "main"])?;
        let second = git(path, &["rev-parse", "HEAD"])?;
        put(&cache, &side, TOOLCHAIN_HASH, &a(95))?;
        let llvm = FakeLlvm::new(70);
        assert_eq!(find(&llvm, path, &second, &cache)?, None);
        let found =
            super::measure_with(&llvm, path, &second, &cache, &build())?.ok_or("no baseline")?;
        assert_eq!(found.source, Source::Measured);
        assert_eq!(found.coverage, a(70));
        assert_eq!(llvm.runs.get(), 1);
        assert_eq!(
            note(&found, &second),
            format!(
                "baseline: the merge base {}, measured: no cached baseline of it or of an \
                 ancestor",
                &second[..12]
            )
        );
        Ok(())
    }

    // AC: CE-08T.3
    #[test]
    fn a_file_without_its_commit_is_ignored() -> TestResult {
        let (dir, first, cache) = repo()?;
        let second = git(dir.path(), &["rev-parse", "HEAD"])?;
        fs::create_dir_all(&cache)?;
        // The plain map of earlier versions.
        fs::write(
            cache.join(format!("{first}-{TOOLCHAIN_HASH}-0.9.1.json")),
            serde_json::to_string(&a(60))?,
        )?;
        // A commit that is not the one of the name.
        let other = json!({ "commit": second, "crates": a(70) });
        fs::write(
            cache.join(format!("{second}-{TOOLCHAIN_HASH}-0.9.1.json")),
            other.to_string().replace(&second, &first),
        )?;
        let third = commit(dir.path(), "feat: third")?;
        let llvm = FakeLlvm::new(10);
        assert_eq!(find(&llvm, dir.path(), &third, &cache)?, None);
        assert_eq!(find(&llvm, dir.path(), &first, &cache)?, None);
        Ok(())
    }

    // AC: CE-08T.3
    #[test]
    fn another_toolchain_s_file_is_not_a_candidate() -> TestResult {
        let (dir, first, cache) = repo()?;
        let second = git(dir.path(), &["rev-parse", "HEAD"])?;
        put(&cache, &first, OTHER_TOOLCHAIN_HASH, &a(60))?;
        let llvm = FakeLlvm::new(10);
        assert_eq!(find(&llvm, dir.path(), &second, &cache)?, None);
        Ok(())
    }

    // AC: CE-08T.3
    #[test]
    fn store_keeps_the_nearest_ancestors() -> TestResult {
        let (dir, first, cache) = repo()?;
        let mut shas = vec![first];
        for n in 0..30 {
            shas.push(commit(dir.path(), &format!("feat: more {n}"))?);
        }
        assert_eq!(shas.len(), 31);
        // The entries of the first thirty are there; storing the 31st leaves thirty in all.
        for sha in &shas[..30] {
            put(&cache, sha, TOOLCHAIN_HASH, &a(50))?;
        }
        // An entry of another toolchain is not this run's to prune.
        put(&cache, &shas[0], OTHER_TOOLCHAIN_HASH, &a(50))?;
        store(&FakeLlvm::new(0), dir.path(), &shas[30], &cache, &a(88))?;
        let names = entries(&cache)?;
        assert_eq!(names.len(), 31, "{names:?}");
        let ours = names
            .iter()
            .filter(|name| name.ends_with(&format!("-{TOOLCHAIN_HASH}-0.9.1.json")))
            .count();
        assert_eq!(ours, KEEP);
        // The oldest of this run's entries is the one that went.
        assert!(
            !cache
                .join(format!("{}-{TOOLCHAIN_HASH}-0.9.1.json", shas[0]))
                .exists()
        );
        assert!(
            cache
                .join(format!("{}-{TOOLCHAIN_HASH}-0.9.1.json", shas[30]))
                .exists()
        );
        Ok(())
    }

    #[test]
    fn the_short_hash_is_twelve_hex_digits_of_sha256() {
        assert_eq!(short_hash(TOOLCHAIN), TOOLCHAIN_HASH);
        assert_eq!(short_hash(""), "e3b0c44298fc");
    }
}
