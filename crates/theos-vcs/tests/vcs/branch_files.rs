//! `branch_files::paths`; the repositories are synthetic.

use theos_vcs::branch_files;

use crate::common::Sandbox;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[test]
fn lists_the_files_of_every_branch_of_the_namespace() -> Result {
    let sandbox = Sandbox::new()?;
    let top = sandbox.init("repo")?;
    Sandbox::write(&top.join("a/T-001.md"), "synthetic\n")?;
    sandbox.commit(&top, "first")?;
    let git = sandbox.git()?;
    let none = branch_files::paths(&git, &top, "refs/heads/agent/")?;
    assert_eq!(none.len(), 0, "{none:?}");
    sandbox.run(&top, &["checkout", "-q", "-b", "agent/s-0001"])?;
    Sandbox::write(&top.join("a/T-250.md"), "synthetic\n")?;
    sandbox.commit(&top, "second")?;
    sandbox.run(&top, &["checkout", "-q", "main"])?;
    let mut found = branch_files::paths(&git, &top, "refs/heads/agent/")?;
    found.sort();
    assert_eq!(found, ["a/T-001.md", "a/T-250.md"]);
    Ok(())
}
