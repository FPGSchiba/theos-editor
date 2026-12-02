//! `range::log`: the non-merge first-parent commits of a range with files and trailers; the
//! repositories are synthetic.

use std::path::PathBuf;

use theos_vcs::range::{self, RangeCommit};
use theos_vcs::status::Change;

use crate::common::Sandbox;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const BODY: &str = "synthetic record\nwith a few lines of text\nso that git finds a rename\n\
                    similar to its source, line three\nand line four\n";

fn repo(sandbox: &Sandbox) -> Result<PathBuf> {
    let top = sandbox.init("repo")?;
    Sandbox::write(&top.join("a.md"), BODY)?;
    sandbox.commit(&top, "base")?;
    Ok(top)
}

fn log(
    sandbox: &Sandbox,
    top: &std::path::Path,
    base: &str,
    tip: &str,
) -> Result<Vec<RangeCommit>> {
    Ok(range::log(&sandbox.git()?, top, base, tip)?)
}

#[test]
fn lists_non_merge_first_parent_newest_first() -> Result {
    let sandbox = Sandbox::new()?;
    let top = repo(&sandbox)?;
    sandbox.run(&top, &["switch", "-q", "-c", "agent"])?;
    Sandbox::write(&top.join("one.md"), "one\n")?;
    sandbox.commit(&top, "one")?;
    Sandbox::write(&top.join("two.md"), "two\n")?;
    sandbox.commit(&top, "two")?;
    sandbox.run(&top, &["switch", "-q", "main"])?;
    Sandbox::write(&top.join("m.md"), "main\n")?;
    sandbox.commit(&top, "on main")?;
    sandbox.run(&top, &["switch", "-q", "agent"])?;
    sandbox.run(
        &top,
        &[
            "-c",
            "user.name=Synthetic",
            "-c",
            "user.email=synthetic@example.invalid",
            "merge",
            "-q",
            "--no-ff",
            "-m",
            "merge main",
            "main",
        ],
    )?;
    Sandbox::write(&top.join("three.md"), "three\n")?;
    sandbox.commit(&top, "three")?;

    let found = log(&sandbox, &top, "main~1", "agent")?;

    let subjects: Vec<&str> = found.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["three", "two", "one"]);
    Ok(())
}

#[test]
fn files_and_renames() -> Result {
    let sandbox = Sandbox::new()?;
    let top = repo(&sandbox)?;
    // The user's setting must not hide the rename.
    sandbox.run(&top, &["config", "diff.renames", "false"])?;
    sandbox.run(&top, &["mv", "a.md", "b.md"])?;
    Sandbox::write(&top.join("c d.md"), "new\n")?;
    sandbox.commit(&top, "rename and add")?;

    let found = log(&sandbox, &top, "HEAD~1", "HEAD")?;

    assert_eq!(found.len(), 1);
    let files: Vec<_> = found[0]
        .files
        .iter()
        .map(|f| (f.change, f.path.clone(), f.from.clone()))
        .collect();
    assert_eq!(
        files,
        [
            (Change::Renamed, b"b.md".to_vec(), Some(b"a.md".to_vec())),
            (Change::Added, b"c d.md".to_vec(), None),
        ]
    );
    Ok(())
}

#[test]
fn trailers_and_message() -> Result {
    let sandbox = Sandbox::new()?;
    let top = repo(&sandbox)?;
    Sandbox::write(&top.join("x.md"), "x\n")?;
    let message = "propose x\n\nA body line.\n\nProposal: s-0001.2\nCo-Authored-By: Synthetic <s@example.invalid>";
    sandbox.commit(&top, message)?;

    let found = log(&sandbox, &top, "HEAD~1", "HEAD")?;

    assert_eq!(found[0].subject, "propose x");
    assert_eq!(found[0].message, format!("{message}\n"));
    let trailers: Vec<_> = found[0]
        .trailers
        .iter()
        .map(|t| (t.key.as_str(), t.value.as_str()))
        .collect();
    assert_eq!(
        trailers,
        [
            ("Proposal", "s-0001.2"),
            ("Co-Authored-By", "Synthetic <s@example.invalid>")
        ]
    );
    Ok(())
}

#[test]
fn a_commit_without_files_has_none() -> Result {
    let sandbox = Sandbox::new()?;
    let top = repo(&sandbox)?;
    sandbox.run(
        &top,
        &[
            "-c",
            "user.name=Synthetic",
            "-c",
            "user.email=synthetic@example.invalid",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "empty",
        ],
    )?;
    Sandbox::write(&top.join("y.md"), "y\n")?;
    sandbox.commit(&top, "after")?;

    let found = log(&sandbox, &top, "HEAD~2", "HEAD")?;

    let shape: Vec<_> = found
        .iter()
        .map(|c| (c.subject.as_str(), c.files.len()))
        .collect();
    assert_eq!(shape, [("after", 1), ("empty", 0)]);
    Ok(())
}

#[test]
fn empty_range() -> Result {
    let sandbox = Sandbox::new()?;
    let top = repo(&sandbox)?;
    assert_eq!(log(&sandbox, &top, "HEAD", "HEAD")?.len(), 0);
    Ok(())
}
