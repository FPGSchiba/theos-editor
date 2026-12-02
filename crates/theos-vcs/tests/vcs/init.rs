//! `init` and `remote_add`.

use theos_vcs::{init, repo};

use crate::common::Sandbox;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

// AC: CE-38.2
#[test]
fn init_makes_a_repo_on_main() -> Result {
    let sandbox = Sandbox::new()?;
    let folder = sandbox.path().join("project");
    std::fs::create_dir_all(&folder)?;

    init::init(&sandbox.git()?, &folder)?;

    let top = repo::top(&sandbox.git()?, &folder)?;
    assert_eq!(top.canonicalize()?, folder.canonicalize()?);
    let head = sandbox.run(&folder, &["symbolic-ref", "HEAD"])?;
    assert_eq!(head.trim(), "refs/heads/main");
    Ok(())
}

// AC: CE-38.2
#[test]
fn remote_add_sets_origin() -> Result {
    let sandbox = Sandbox::new()?;
    let folder = sandbox.init("project")?;

    init::remote_add(
        &sandbox.git()?,
        &folder,
        "origin",
        "https://example.com/a/b.git",
    )?;

    let url = sandbox.run(&folder, &["remote", "get-url", "origin"])?;
    assert_eq!(url.trim(), "https://example.com/a/b.git");
    Ok(())
}

// AC: CE-38.2
#[test]
fn remote_add_with_spaces_in_url_is_one_argument() -> Result {
    let sandbox = Sandbox::new()?;
    let folder = sandbox.init("project")?;

    init::remote_add(&sandbox.git()?, &folder, "origin", "/some path/with spaces")?;

    let url = sandbox.run(&folder, &["config", "--get", "remote.origin.url"])?;
    assert_eq!(url.trim(), "/some path/with spaces");
    Ok(())
}
