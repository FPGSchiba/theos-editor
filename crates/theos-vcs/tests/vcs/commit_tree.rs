//! `commit_tree`: trailers, the commit of a tree, the guarded ref update, the checkout of paths;
//! the repositories are synthetic.

use std::path::{Path, PathBuf};

use theos_vcs::commit::Trailer;
use theos_vcs::commit_tree::{
    Ident, checkout_paths, commit_tree, committer, remove_paths, update_ref, with_trailers,
};
use theos_vcs::{CommitId, GitError};

use crate::common::Sandbox;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn rev(sandbox: &Sandbox, top: &Path, name: &str) -> Result<String> {
    Ok(sandbox.run(top, &["rev-parse", name])?.trim().to_owned())
}

/// A repository with `a.md`, `b.md`, `c.md` committed on `main`, and a branch `side` whose commit
/// changes `a.md`. Returns the top and the commit of `side`.
fn with_side(sandbox: &Sandbox) -> Result<(PathBuf, CommitId)> {
    let top = sandbox.init("repo")?;
    for name in ["a.md", "b.md", "c.md"] {
        Sandbox::write(&top.join(name), "base\n")?;
    }
    sandbox.commit(&top, "base")?;
    sandbox.run(&top, &["checkout", "-q", "-b", "side"])?;
    Sandbox::write(&top.join("a.md"), "side\n")?;
    sandbox.commit(&top, "side")?;
    let side = CommitId(rev(sandbox, &top, "HEAD")?);
    sandbox.run(&top, &["checkout", "-q", "main"])?;
    Ok((top, side))
}

// AC: CE-24.1
#[test]
fn trailers_go_last_with_hash_lines() -> Result {
    let sandbox = Sandbox::new()?;
    let top = sandbox.init("repo")?;
    let trailer = Trailer {
        key: "Approved-by".to_owned(),
        value: "Jann <j@example.invalid>".to_owned(),
    };

    let text = with_trailers(
        &sandbox.git()?,
        &top,
        "Subject\n\n# T-012 heading\n",
        &[trailer],
    )?;

    assert!(text.contains("# T-012 heading"), "{text:?}");
    assert!(
        text.trim_end()
            .ends_with("Approved-by: Jann <j@example.invalid>"),
        "{text:?}"
    );
    Ok(())
}

// AC: CE-24.1
#[test]
fn a_bad_trailer_key_is_refused() -> Result {
    let sandbox = Sandbox::new()?;
    let top = sandbox.init("repo")?;
    let trailer = Trailer {
        key: "bad key".to_owned(),
        value: "x".to_owned(),
    };

    let result = with_trailers(&sandbox.git()?, &top, "Subject\n", &[trailer]);

    assert!(result.is_err());
    Ok(())
}

// AC: CE-24.1
#[test]
fn update_ref_refuses_moved_head() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, side) = with_side(&sandbox)?;
    let main = CommitId(rev(&sandbox, &top, "main")?);
    let git = sandbox.git()?;

    // `old` is not where `main` is.
    let result = update_ref(&git, &top, "refs/heads/main", &main, &side, "approve");

    assert!(matches!(result, Err(GitError::Failed { .. })), "{result:?}");
    assert_eq!(rev(&sandbox, &top, "main")?, main.0);

    update_ref(&git, &top, "refs/heads/main", &side, &main, "approve")?;
    assert_eq!(rev(&sandbox, &top, "main")?, side.0);
    Ok(())
}

// AC: CE-24.1
#[test]
fn commit_tree_writes_a_commit_on_the_parent() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, _) = with_side(&sandbox)?;
    let parent = CommitId(rev(&sandbox, &top, "main")?);
    let tree = rev(&sandbox, &top, "side^{tree}")?;
    let git = sandbox.git()?.with_env(&[
        ("GIT_COMMITTER_NAME", "Synthetic"),
        ("GIT_COMMITTER_EMAIL", "synthetic@example.invalid"),
        ("GIT_AUTHOR_NAME", "Synthetic"),
        ("GIT_AUTHOR_EMAIL", "synthetic@example.invalid"),
    ]);

    let id = commit_tree(&git, &top, &tree, &parent, "Subject\n\n# kept\n")?;

    assert_eq!(rev(&sandbox, &top, &format!("{id}^"))?, parent.0);
    assert_eq!(rev(&sandbox, &top, &format!("{id}^{{tree}}"))?, tree);
    assert_eq!(
        sandbox.run(&top, &["log", "-1", "--format=%B", &id.0])?,
        "Subject\n\n# kept\n\n"
    );
    Ok(())
}

// AC: CE-24.1
#[test]
fn checkout_paths_touches_only_given() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, side) = with_side(&sandbox)?;
    Sandbox::write(&top.join("b.md"), "unstaged\n")?;
    Sandbox::write(&top.join("c.md"), "staged\n")?;
    sandbox.run(&top, &["add", "c.md"])?;

    checkout_paths(&sandbox.git()?, &top, &side, &[b"a.md".as_slice()])?;

    assert_eq!(std::fs::read_to_string(top.join("a.md"))?, "side\n");
    assert_eq!(std::fs::read_to_string(top.join("b.md"))?, "unstaged\n");
    assert_eq!(std::fs::read_to_string(top.join("c.md"))?, "staged\n");
    assert_eq!(
        sandbox.run(&top, &["status", "--porcelain"])?,
        "M  a.md\n M b.md\nM  c.md\n"
    );
    Ok(())
}

// AC: CE-24.1
#[test]
fn remove_paths_drops_index_entry_and_file() -> Result {
    let sandbox = Sandbox::new()?;
    let (top, _) = with_side(&sandbox)?;
    Sandbox::write(&top.join("b.md"), "other\n")?;

    remove_paths(&sandbox.git()?, &top, &[b"a.md".as_slice()])?;

    assert!(!top.join("a.md").exists());
    assert_eq!(
        sandbox.run(&top, &["status", "--porcelain"])?,
        "D  a.md\n M b.md\n"
    );
    Ok(())
}

// AC: CE-24.1
#[test]
fn committer_reads_env() -> Result {
    let sandbox = Sandbox::new()?;
    let top = sandbox.init("repo")?;
    let git = sandbox.git()?.with_env(&[
        ("GIT_COMMITTER_NAME", "Synthetic Name"),
        ("GIT_COMMITTER_EMAIL", "synthetic@example.invalid"),
    ]);

    assert_eq!(
        committer(&git, &top)?,
        Ident {
            name: "Synthetic Name".to_owned(),
            email: "synthetic@example.invalid".to_owned(),
        }
    );
    Ok(())
}
