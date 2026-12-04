//! The commit of `--version` and the `cargo:` lines that keep it current.
//!
//! Everything here is pure: git and the filesystem come in as functions, so the unit tests decide
//! what git answers and which files exist.

use std::path::{Path, PathBuf};

/// Runs git with the arguments in a folder; its trimmed, non-empty stdout, or `None` on any
/// failure.
pub(crate) type GitRunner<'a> = &'a dyn Fn(&Path, &[&str]) -> Option<String>;

/// Whether a path exists.
pub(crate) type Exists<'a> = &'a dyn Fn(&Path) -> bool;

/// The commit a build without git or an override reports.
pub(crate) const UNKNOWN: &str = "unknown";

/// The commit: a non-blank `env_commit` first, else `git rev-parse HEAD` in `dir`, else
/// [`UNKNOWN`].
pub(crate) fn commit(dir: &Path, env_commit: Option<&str>, git: GitRunner<'_>) -> String {
    env_commit
        .filter(|commit| !commit.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| git(dir, &["rev-parse", "HEAD"]))
        .unwrap_or_else(|| UNKNOWN.to_owned())
}

/// Every `cargo:` line of the build script, in the order it prints them.
pub(crate) fn cargo_lines(
    dir: &Path,
    env_commit: Option<&str>,
    git: GitRunner<'_>,
    exists: Exists<'_>,
) -> Vec<String> {
    let mut lines = vec!["cargo:rerun-if-env-changed=THEOS_COMMIT".to_owned()];
    let commit = commit(dir, env_commit, git);
    lines.extend(
        watched_paths(dir, git, exists)
            .iter()
            .map(|path| format!("cargo:rerun-if-changed={}", path.display())),
    );
    lines.push(format!("cargo:rustc-env=THEOS_COMMIT={commit}"));
    lines
}

/// The paths cargo watches. A missing watched path is always dirty to cargo, so only existing
/// paths are returned.
fn watched_paths(dir: &Path, git: GitRunner<'_>, exists: Exists<'_>) -> Vec<PathBuf> {
    // `logs/HEAD` changes on every commit, checkout and reset, also when the branch's ref lives
    // only in `packed-refs` (after `git gc`), where a new commit touches neither HEAD nor
    // `packed-refs`.
    let mut paths: Vec<PathBuf> = ["HEAD", "packed-refs", "logs/HEAD"]
        .into_iter()
        .filter_map(|name| git_path(dir, name, git))
        .filter(|path| exists(path))
        .collect();
    // An attached HEAD moves with its branch's ref; a detached one (a tag build) has none. A
    // packed ref has no loose file yet: its folder then shows the file a commit creates.
    if let Some(reference) = git(dir, &["symbolic-ref", "-q", "HEAD"])
        && let Some(path) = git_path(dir, &reference, git)
    {
        let watched = if exists(&path) {
            Some(path)
        } else {
            path.parent().map(Path::to_path_buf)
        };
        paths.extend(watched.filter(|path| exists(path)));
    }
    paths
}

/// `git rev-parse --git-path <name>`, joined to `dir` because git answers relative to it (an
/// absolute answer stays as it is).
fn git_path(dir: &Path, name: &str, git: GitRunner<'_>) -> Option<PathBuf> {
    git(dir, &["rev-parse", "--git-path", name]).map(|answer| dir.join(answer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    /// A fake git: the answer to each argument list, `None` for every other call.
    struct FakeGit(BTreeMap<Vec<String>, String>);

    impl FakeGit {
        fn new(answers: &[(&[&str], &str)]) -> Self {
            Self(
                answers
                    .iter()
                    .map(|(args, answer)| {
                        (
                            args.iter().map(|arg| (*arg).to_owned()).collect(),
                            (*answer).to_owned(),
                        )
                    })
                    .collect(),
            )
        }

        fn run(&self, _dir: &Path, args: &[&str]) -> Option<String> {
            let key: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
            self.0.get(&key).cloned()
        }
    }

    fn no_git(_dir: &Path, _args: &[&str]) -> Option<String> {
        None
    }

    fn dir() -> PathBuf {
        PathBuf::from("repo").join("crates").join("theos")
    }

    const SHA: &str = "3f2a9c1e0b7d4c8f9a6e5d4c3b2a1f0e9d8c7b6a";

    /// The git of a worktree whose `--git-path` answers are relative to `dir`.
    fn worktree_git(symbolic_ref: Option<&str>) -> FakeGit {
        let mut answers: Vec<(&[&str], &str)> = vec![
            (&["rev-parse", "HEAD"], SHA),
            (&["rev-parse", "--git-path", "HEAD"], "../../.git/HEAD"),
            (
                &["rev-parse", "--git-path", "packed-refs"],
                "../../.git/packed-refs",
            ),
            (
                &["rev-parse", "--git-path", "logs/HEAD"],
                "../../.git/logs/HEAD",
            ),
            (
                &["rev-parse", "--git-path", "refs/heads/main"],
                "../../.git/refs/heads/main",
            ),
        ];
        if let Some(reference) = symbolic_ref {
            answers.push((&["symbolic-ref", "-q", "HEAD"], reference));
        }
        FakeGit::new(&answers)
    }

    fn in_git_dir(names: &[&str]) -> Vec<PathBuf> {
        names
            .iter()
            .map(|name| dir().join(format!("../../.git/{name}")))
            .collect()
    }

    fn rerun_lines(paths: &[PathBuf]) -> Vec<String> {
        paths
            .iter()
            .map(|path| format!("cargo:rerun-if-changed={}", path.display()))
            .collect()
    }

    fn lines_with(existing: &[PathBuf], git: &FakeGit, env_commit: Option<&str>) -> Vec<String> {
        let existing: BTreeSet<PathBuf> = existing.iter().cloned().collect();
        cargo_lines(
            &dir(),
            env_commit,
            &|dir, args| git.run(dir, args),
            &|path| existing.contains(path),
        )
    }

    #[test]
    fn a_set_theos_commit_wins_over_git() {
        let git = worktree_git(None);
        assert_eq!(
            commit(&dir(), Some("abc123"), &|dir, args| git.run(dir, args)),
            "abc123"
        );
    }

    #[test]
    fn a_blank_theos_commit_is_ignored() {
        let git = worktree_git(None);
        for blank in ["", "  ", "\t\n"] {
            assert_eq!(
                commit(&dir(), Some(blank), &|dir, args| git.run(dir, args)),
                SHA
            );
        }
    }

    #[test]
    fn the_commit_comes_from_git_rev_parse_head() {
        let git = worktree_git(None);
        assert_eq!(commit(&dir(), None, &|dir, args| git.run(dir, args)), SHA);
    }

    #[test]
    fn without_git_the_commit_is_unknown_and_nothing_is_watched() {
        let lines = cargo_lines(&dir(), None, &no_git, &|_| true);
        assert_eq!(
            lines,
            [
                "cargo:rerun-if-env-changed=THEOS_COMMIT",
                "cargo:rustc-env=THEOS_COMMIT=unknown",
            ]
        );
    }

    #[test]
    fn the_lines_start_with_the_env_watch_and_end_with_the_commit() {
        let git = worktree_git(None);
        let lines = lines_with(&in_git_dir(&["HEAD"]), &git, Some("from-env"));
        assert_eq!(
            lines.first().map(String::as_str),
            Some("cargo:rerun-if-env-changed=THEOS_COMMIT")
        );
        assert_eq!(
            lines.last().map(String::as_str),
            Some("cargo:rustc-env=THEOS_COMMIT=from-env")
        );
    }

    #[test]
    fn missing_files_are_not_watched() {
        let git = worktree_git(None);
        let lines = lines_with(&in_git_dir(&["HEAD"]), &git, None);
        let mut expected = vec!["cargo:rerun-if-env-changed=THEOS_COMMIT".to_owned()];
        expected.extend(rerun_lines(&in_git_dir(&["HEAD"])));
        expected.push(format!("cargo:rustc-env=THEOS_COMMIT={SHA}"));
        assert_eq!(lines, expected);
    }

    #[test]
    fn an_attached_head_with_a_loose_ref_watches_the_ref_file() {
        let git = worktree_git(Some("refs/heads/main"));
        let existing = in_git_dir(&["HEAD", "packed-refs", "logs/HEAD", "refs/heads/main"]);
        let lines = lines_with(&existing, &git, None);
        let mut expected = vec!["cargo:rerun-if-env-changed=THEOS_COMMIT".to_owned()];
        expected.extend(rerun_lines(&existing));
        expected.push(format!("cargo:rustc-env=THEOS_COMMIT={SHA}"));
        assert_eq!(lines, expected);
    }

    #[test]
    fn an_attached_head_with_a_packed_ref_watches_the_ref_folder() {
        let git = worktree_git(Some("refs/heads/main"));
        let mut existing = in_git_dir(&["HEAD", "packed-refs", "logs/HEAD"]);
        let folder = dir().join("../../.git/refs/heads/main");
        let folder = folder.parent().map(Path::to_path_buf).unwrap_or_default();
        existing.push(folder.clone());
        let lines = lines_with(&existing, &git, None);
        assert!(lines.contains(&format!("cargo:rerun-if-changed={}", folder.display())));
        assert!(
            !lines.iter().any(|line| line.ends_with("main")),
            "the missing loose ref itself is not watched: {lines:?}"
        );
    }

    #[test]
    fn a_packed_ref_whose_folder_is_missing_watches_nothing_for_the_ref() {
        let git = worktree_git(Some("refs/heads/main"));
        let existing = in_git_dir(&["HEAD"]);
        let lines = lines_with(&existing, &git, None);
        assert_eq!(lines.len(), 3, "{lines:?}");
    }

    #[test]
    fn a_detached_head_adds_no_ref_line() {
        let git = worktree_git(None);
        let mut existing = in_git_dir(&["HEAD", "packed-refs", "logs/HEAD", "refs/heads/main"]);
        existing.push(dir().join("../../.git/refs/heads"));
        let lines = lines_with(&existing, &git, None);
        assert!(
            !lines.iter().any(|line| line.contains("heads")),
            "{lines:?}"
        );
        assert_eq!(lines.len(), 5, "{lines:?}");
    }

    #[test]
    fn a_relative_git_path_answer_is_joined_to_the_folder() {
        let git = FakeGit::new(&[(&["rev-parse", "--git-path", "HEAD"], ".git/HEAD")]);
        assert_eq!(
            git_path(&dir(), "HEAD", &|dir, args| git.run(dir, args)),
            Some(dir().join(".git/HEAD"))
        );
    }

    #[test]
    fn an_absolute_git_path_answer_stays_as_it_is() {
        let absolute = std::env::temp_dir().join("repo").join(".git").join("HEAD");
        let answer = absolute.display().to_string();
        let git = FakeGit::new(&[(&["rev-parse", "--git-path", "HEAD"], answer.as_str())]);
        assert_eq!(
            git_path(&dir(), "HEAD", &|dir, args| git.run(dir, args)),
            Some(absolute)
        );
    }

    #[test]
    fn git_runs_in_the_given_folder() {
        let seen = std::cell::RefCell::new(Vec::new());
        let git = |dir: &Path, _args: &[&str]| -> Option<String> {
            seen.borrow_mut().push(dir.to_path_buf());
            None
        };
        let _ = cargo_lines(&dir(), None, &git, &|_| true);
        let seen = seen.into_inner();
        assert!(seen.len() >= 2, "{seen:?}");
        assert!(seen.iter().all(|folder| *folder == dir()), "{seen:?}");
    }
}
