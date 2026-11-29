//! New project and adopt a folder (P14 §5.9).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use theos_studio::Workspace;
use theos_studio::new_project::{
    Adopted, Created, NewProject, NewProjectError, SKELETON, Start, adopt, create, create_with_git,
    manifest,
};
use theos_vcs::Git;

use crate::common::{Error, TestResult};

fn spec(name: &str) -> NewProject {
    NewProject {
        name: name.to_owned(),
        kind: "content".to_owned(),
        parts: ["codex", "atlas", "changes"].map(str::to_owned).to_vec(),
        start: Start::Skeleton,
        git: false,
        remote: None,
    }
}

/// A git without global or system configuration and with an author.
fn sandbox(dir: &Path) -> Result<Git, Error> {
    let config = dir.join("empty-gitconfig");
    std::fs::write(&config, "")?;
    let config = config.to_string_lossy().into_owned();
    Ok(Git::find()?.with_env(&[
        ("GIT_CONFIG_GLOBAL", config.as_str()),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_AUTHOR_NAME", "Test"),
        ("GIT_AUTHOR_EMAIL", "test@example.invalid"),
        ("GIT_COMMITTER_NAME", "Test"),
        ("GIT_COMMITTER_EMAIL", "test@example.invalid"),
    ]))
}

/// Runs plain git in `dir` with no global configuration and returns its stdout.
fn git_out(dir: &Path, args: &[&str]) -> Result<String, Error> {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    assert!(out.status.success(), "git {args:?}: {out:?}");
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Creates the project without git, in `location` (the sandbox file lives there, so use a
/// sub-folder as the location).
fn made(location: &Path, spec: &NewProject) -> Result<PathBuf, Error> {
    let Created { root, .. } = create_with_git(location, spec, None, None)?;
    Ok(root)
}

fn dirs_and_files(root: &Path) -> Result<(BTreeSet<String>, BTreeSet<String>), Error> {
    let mut dirs = BTreeSet::new();
    let mut files = BTreeSet::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            let rel = path
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                dirs.insert(rel);
                stack.push(path);
            } else {
                files.insert(rel);
            }
        }
    }
    Ok((dirs, files))
}

fn hashes(root: &Path, skip: &str) -> Result<Vec<(String, Vec<u8>)>, Error> {
    let (_, files) = dirs_and_files(root)?;
    let mut out = Vec::new();
    for file in files.into_iter().filter(|f| f != skip) {
        let bytes = std::fs::read(root.join(&file))?;
        out.push((file, Sha256::digest(bytes).to_vec()));
    }
    Ok(out)
}

// AC: CE-38.2
#[test]
fn skeleton_tree_matches_p01_and_p20() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let root = made(tmp.path(), &spec("tower"))?;
    let (dirs, files) = dirs_and_files(&root)?;
    let mut want: BTreeSet<String> = BTreeSet::from([".theos".to_owned()]);
    for leaf in SKELETON {
        let mut prefix = String::new();
        for part in leaf.split('/') {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(part);
            want.insert(prefix.clone());
        }
        assert!(files.contains(&format!("{leaf}/.gitkeep")), "{leaf}");
    }
    assert_eq!(dirs, want);
    Ok(())
}

// AC: CE-38.2
#[test]
fn new_project_opens_without_errors() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let root = made(tmp.path(), &spec("tower"))?;
    let ws = Workspace::open(&root)?;
    let findings = ws.index().findings()?;
    assert!(
        findings
            .iter()
            .all(|f| f.severity != theos_content::Severity::Error),
        "{findings:?}"
    );
    Ok(())
}

// AC: CE-38.2
#[test]
fn git_has_one_commit_and_the_hook() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let git = sandbox(tmp.path())?;
    let mut s = spec("tower");
    s.git = true;
    let theos = std::env::current_exe()?;
    let Created { root, hook } = create_with_git(tmp.path(), &s, Some(&theos), Some(&git))?;
    assert!(hook);
    assert_eq!(
        git_out(&root, &["rev-list", "--count", "HEAD"])?.trim(),
        "1"
    );
    assert!(git_out(&root, &["ls-files"])?.contains("theos.toml"));
    let pre = std::fs::read_to_string(root.join(".git/hooks/pre-commit"))?;
    assert!(pre.contains("# theos pre-commit hook"));
    Ok(())
}

#[test]
fn no_theos_means_no_hook() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let git = sandbox(tmp.path())?;
    let mut s = spec("tower");
    s.git = true;
    let Created { root, hook } = create_with_git(tmp.path(), &s, None, Some(&git))?;
    assert!(!hook);
    assert!(!root.join(".git/hooks/pre-commit").exists());
    Ok(())
}

#[test]
fn empty_start_writes_only_the_manifest_files() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let mut s = spec("bare");
    s.start = Start::Empty;
    let root = made(tmp.path(), &s)?;
    let (dirs, files) = dirs_and_files(&root)?;
    assert_eq!(dirs, BTreeSet::from([".theos".to_owned()]));
    let want: BTreeSet<String> = [
        "theos.toml",
        ".theos/settings.toml",
        ".theos/.gitignore",
        ".gitattributes",
    ]
    .map(str::to_owned)
    .into();
    assert_eq!(files, want);
    assert_eq!(
        std::fs::read_to_string(root.join(".theos/.gitignore"))?,
        "cache/\n"
    );
    Ok(())
}

// AC: CE-38.4
#[test]
fn game_kind_is_refused() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let mut s = spec("game");
    s.kind = "game".to_owned();
    assert!(matches!(manifest(&s), Err(NewProjectError::GameKind)));
    assert!(matches!(
        create(tmp.path(), &s, None),
        Err(NewProjectError::GameKind)
    ));
    assert!(!tmp.path().join("game").exists());
    Ok(())
}

#[test]
fn manifest_uses_parts_enabled() -> TestResult {
    let mut s = spec("tower");
    s.parts = ["changes", "codex", "settings"].map(str::to_owned).to_vec();
    let text = manifest(&s)?;
    assert_eq!(
        text,
        "[project]\nname = \"tower\"\nkind = \"content\"\nschema_version = 1\n\n[parts]\nenabled = [\"codex\", \"changes\"]\n"
    );
    s.parts.push("nonsense".to_owned());
    assert!(matches!(
        manifest(&s),
        Err(NewProjectError::UnknownPart { .. })
    ));
    Ok(())
}

// AC: CE-38.3
#[test]
fn adopt_adds_theos_toml_and_changes_nothing() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let folder = tmp.path().join("existing");
    std::fs::create_dir_all(folder.join("notes"))?;
    std::fs::write(folder.join("notes/a.md"), "hello\r\nworld")?;
    std::fs::write(folder.join("b.txt"), "b")?;
    git_out(&folder, &["init", "-q", "-b", "main"])?;
    git_out(&folder, &["add", "b.txt"])?;
    std::fs::write(folder.join("b.txt"), "changed after staging")?;
    std::fs::create_dir_all(folder.join(".theos"))?;
    std::fs::write(folder.join(".theos/settings.toml"), "# mine\n")?;
    let before = hashes(&folder, ".git/index")?;

    let parts = vec!["codex".to_owned()];
    assert!(matches!(
        adopt(&folder, "existing", &parts)?,
        Adopted::Adopted
    ));

    let after = hashes(&folder, ".git/index")?;
    for (file, hash) in &before {
        assert_eq!(
            after.iter().find(|(f, _)| f == file).map(|(_, h)| h),
            Some(hash),
            "{file}"
        );
    }
    assert!(folder.join("theos.toml").is_file());
    assert!(folder.join(".theos/.gitignore").is_file());
    assert_eq!(
        std::fs::read_to_string(folder.join(".theos/settings.toml"))?,
        "# mine\n"
    );
    Ok(())
}

// AC: CE-38.3
#[test]
fn adopt_of_a_project_writes_nothing() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let root = made(tmp.path(), &spec("tower"))?;
    let before = hashes(&root, "")?;
    let (dirs_before, _) = dirs_and_files(&root)?;
    assert!(matches!(
        adopt(&root, "tower", &[])?,
        Adopted::AlreadyAProject
    ));
    assert_eq!(hashes(&root, "")?, before);
    assert_eq!(dirs_and_files(&root)?.0, dirs_before);
    Ok(())
}

#[test]
fn not_empty_target_refused() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let target = tmp.path().join("tower");
    std::fs::create_dir(&target)?;
    std::fs::write(target.join("x"), "x")?;
    assert!(matches!(
        create(tmp.path(), &spec("tower"), None),
        Err(NewProjectError::NotEmpty { .. })
    ));
    assert_eq!(std::fs::read_to_string(target.join("x"))?, "x");
    // An empty one is accepted.
    let empty = tmp.path().join("empty");
    std::fs::create_dir(&empty)?;
    create(tmp.path(), &spec("empty"), None)?;
    assert!(empty.join("theos.toml").is_file());
    Ok(())
}

#[test]
fn bad_names_are_refused() -> TestResult {
    let tmp = tempfile::tempdir()?;
    for name in [
        "", "a/b", "a\\b", "..", "CON", "nul.txt", "Com1", "lpt9.md", "foo.", "foo ", " foo",
        "con ", "CON.", "nul .txt", "a:b", "a?b", "a\u{7}b",
    ] {
        assert!(
            matches!(
                create(tmp.path(), &spec(name), None),
                Err(NewProjectError::BadName { .. })
            ),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn name_with_spaces_and_non_ascii_created() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let root = made(tmp.path(), &spec("T\u{fc}rme von Theos"))?;
    assert!(root.join("theos.toml").is_file());
    Workspace::open(&root)?;
    Ok(())
}

#[test]
fn failure_leaves_nothing() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let parent = tmp.path().join("not-a-folder");
    std::fs::write(&parent, "file")?;
    assert!(create(&parent, &spec("tower"), None).is_err());
    assert_eq!(std::fs::read_to_string(&parent)?, "file");
    assert_eq!(std::fs::read_dir(tmp.path())?.count(), 1);
    Ok(())
}

#[test]
fn adopt_writes_theos_toml_last() -> TestResult {
    let tmp = tempfile::tempdir()?;
    std::fs::write(tmp.path().join(".theos"), "a file")?;
    assert!(adopt(tmp.path(), "x", &[]).is_err());
    assert!(!tmp.path().join("theos.toml").exists());
    Ok(())
}
