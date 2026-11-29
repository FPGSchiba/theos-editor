//! A new content project, and adopting an existing folder as one (P14 §5.9).
//!
//! [`create`] writes the project into a sibling temp folder and renames it into place, so a
//! failure while writing leaves nothing behind. Git runs after the rename, in the final folder:
//! if it fails, the files stay and the error names the folder that was created.
//! [`adopt`] only adds the three files a project needs and never touches an existing file.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use theos_content::SCHEMA_VERSION;
use theos_vcs::commit::{CommitRefused, commit};
use theos_vcs::init::{init, remote_add};
use theos_vcs::stage::stage;
use theos_vcs::{Git, GitError};
use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::error::StudioError;
use crate::hook::install_hook;
use crate::parts;

/// The folders of the Tower skeleton (P01 §4.1 as P20 §4.1 extends it), each with an empty
/// `.gitkeep`. Parent folders (`lore`, `story`, `canon`, `tools`, `tools/comfy`) come with them.
pub const SKELETON: &[&str] = &[
    "world",
    "people",
    "things",
    "enemies",
    "lore/topics",
    "lore/truths",
    "lore/beliefs",
    "lore/clues",
    "story/scripts",
    "story/quests",
    "concepts",
    "maps",
    "art",
    "dialogue",
    "canon/formalism",
    "tools/comfy/workflows",
    "tools/comfy/pipelines",
];

/// The comment of `.theos/settings.toml` (P01 §4.2).
const SETTINGS: &str =
    "# Project settings: generators are registered here (from P09). Tracked in git.\n";
/// `.theos/.gitignore`.
const THEOS_GITIGNORE: &str = "cache/\n";
/// The commit message of the first commit.
const FIRST_COMMIT: &str = "chore: new theos project";
/// Files git keeps as LF (P01 §4.3).
const LF_PATTERNS: &[&str] = &[
    "*.md",
    "*.toml",
    "*.yaml",
    "*.yml",
    "*.json",
    "*.py",
    "*.code-snippets",
    ".gitattributes",
    ".gitignore",
];
/// Names Windows reserves, with or without an extension.
const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// What a new project starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Only the manifest files.
    Empty,
    /// The manifest files and the folders of [`SKELETON`].
    Skeleton,
}

/// The form of the New project panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProject {
    /// The project name, also the folder name below the location.
    pub name: String,
    /// The kind of project; only `content` is built.
    pub kind: String,
    /// The parts to enable; parts that are always on are left out of `theos.toml`.
    pub parts: Vec<String>,
    /// What to start with.
    pub start: Start,
    /// Whether to make a repository with a first commit and the pre-commit hook.
    pub git: bool,
    /// A remote URL to add as `origin`; nothing is pushed.
    pub remote: Option<String>,
}

/// What [`create`] made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    /// The project folder.
    pub root: PathBuf,
    /// Whether git's pre-commit hook was installed (needs git and a `theos` program).
    pub hook: bool,
}

/// What [`adopt`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adopted {
    /// The folder has a `theos.toml`: nothing was written.
    AlreadyAProject,
    /// `theos.toml` and the `.theos` files were added.
    Adopted,
}

/// Why a project was not made.
#[non_exhaustive]
#[derive(Debug, thiserror::Error)]
pub enum NewProjectError {
    /// Game projects are not built.
    #[error("game projects need the engine extension and are not available yet")]
    GameKind,
    /// The target exists and is not empty.
    #[error("`{}` exists and is not empty", path.display())]
    NotEmpty {
        /// The target folder.
        path: PathBuf,
    },
    /// The name cannot be a folder name.
    #[error("`{name}` is not a usable project name")]
    BadName {
        /// The name.
        name: String,
    },
    /// A part name is not in the registry.
    #[error("`{part}` is not an editor part")]
    UnknownPart {
        /// The name.
        part: String,
    },
    /// A file operation failed; nothing was left behind.
    #[error("{}: {source}", path.display())]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// What went wrong.
        source: std::io::Error,
    },
    /// Git was asked for but is not available; nothing was written.
    #[error("git is not available: {source}")]
    GitNotFound {
        /// What went wrong.
        source: GitError,
    },
    /// Git failed after the files were written; the project folder stays.
    #[error("git failed in `{}` (the project was created): {source}", root.display())]
    Git {
        /// The created project folder.
        root: PathBuf,
        /// What went wrong.
        source: GitError,
    },
    /// The first commit failed after the files were written; the project folder stays.
    #[error("the first commit failed in `{}` (the project was created): {source}", root.display())]
    Commit {
        /// The created project folder.
        root: PathBuf,
        /// What went wrong.
        source: CommitRefused,
    },
    /// The hook could not be installed; the project folder stays.
    #[error("the hook was not installed in `{}` (the project was created): {source}", root.display())]
    Hook {
        /// The created project folder.
        root: PathBuf,
        /// What went wrong.
        source: Box<StudioError>,
    },
}

fn io(path: &Path, source: std::io::Error) -> NewProjectError {
    NewProjectError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// The `theos.toml` text of data model §13 for `spec`.
///
/// # Errors
///
/// [`NewProjectError::GameKind`] for any kind but `content`, [`NewProjectError::UnknownPart`]
/// for a part that is not in the registry.
pub fn manifest(spec: &NewProject) -> Result<String, NewProjectError> {
    manifest_text(&spec.name, &spec.kind, &spec.parts)
}

fn manifest_text(name: &str, kind: &str, wanted: &[String]) -> Result<String, NewProjectError> {
    if kind != "content" {
        return Err(NewProjectError::GameKind);
    }
    let all = parts::content();
    if let Some(part) = wanted.iter().find(|p| all.iter().all(|a| a.id != **p)) {
        return Err(NewProjectError::UnknownPart { part: part.clone() });
    }
    let mut enabled = Array::new();
    for part in all
        .iter()
        .filter(|a| !a.always && wanted.iter().any(|w| w == a.id))
    {
        enabled.push(part.id);
    }
    let mut project = Table::new();
    project["name"] = value(name);
    project["kind"] = value(kind);
    project["schema_version"] = value(SCHEMA_VERSION);
    let mut parts_table = Table::new();
    parts_table["enabled"] = value(enabled);
    parts_table.decor_mut().set_prefix("\n");
    let mut doc = DocumentMut::new();
    doc["project"] = Item::Table(project);
    doc["parts"] = Item::Table(parts_table);
    Ok(doc.to_string())
}

fn gitattributes() -> String {
    let rules: String = LF_PATTERNS
        .iter()
        .flat_map(|pattern| {
            [
                pattern,
                " text eol=lf
",
            ]
        })
        .collect();
    format!(
        "* text=auto
{rules}"
    )
}

fn check_name(name: &str) -> Result<(), NewProjectError> {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let bad = name.trim().is_empty()
        || name.starts_with(char::is_whitespace)
        || name.ends_with(|c: char| c == '.' || c.is_whitespace())
        || name.contains(|c: char| c.is_control() || r#"/\<>:"|?*"#.contains(c))
        || RESERVED.iter().any(|r| r.eq_ignore_ascii_case(stem));
    if bad {
        return Err(NewProjectError::BadName {
            name: name.to_owned(),
        });
    }
    Ok(())
}

/// The files every project has: path with `/`, then content.
fn base_files(
    name: &str,
    kind: &str,
    parts: &[String],
) -> Result<Vec<(String, String)>, NewProjectError> {
    Ok(vec![
        (".theos/settings.toml".to_owned(), SETTINGS.to_owned()),
        (".theos/.gitignore".to_owned(), THEOS_GITIGNORE.to_owned()),
        // Last, so a failure halfway leaves no `theos.toml` and a retry works.
        ("theos.toml".to_owned(), manifest_text(name, kind, parts)?),
    ])
}

fn write_file(root: &Path, rel: &str, text: &str) -> Result<(), NewProjectError> {
    let path = root.join(rel);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    }
    std::fs::write(&path, text).map_err(|e| io(&path, e))
}

/// Makes a content project in `location/<name>`, which must not exist or be empty, finding git
/// on the `PATH` when `spec.git` is set. See [`create_with_git`].
///
/// # Errors
///
/// As [`create_with_git`], plus [`NewProjectError::GitNotFound`] when git is not found (before anything is written).
pub fn create(
    location: &Path,
    spec: &NewProject,
    theos: Option<&Path>,
) -> Result<Created, NewProjectError> {
    // Judge the form before looking for git, so a refused form says why.
    manifest(spec)?;
    check_name(&spec.name)?;
    let git = if spec.git {
        Some(Git::find().map_err(|source| NewProjectError::GitNotFound { source })?)
    } else {
        None
    };
    create_with_git(location, spec, theos, git.as_ref())
}

/// [`create`] with the git to use. Files are written with LF into a sibling temp folder, which is
/// renamed to `location/<name>` (an empty folder there is replaced), so a failure up to there
/// leaves nothing behind. With `spec.git` and a `git`: init, the remote, stage, one commit
/// ("chore: new theos project"), and, when `theos` is `Some`, the pre-commit hook. A git failure
/// leaves the files in place and the error carries the created folder. Without `git` nothing
/// of git is done.
///
/// # Errors
///
/// [`NewProjectError::GameKind`], [`NewProjectError::BadName`], [`NewProjectError::UnknownPart`],
/// [`NewProjectError::NotEmpty`], [`NewProjectError::Io`], and after the rename
/// [`NewProjectError::Git`], [`NewProjectError::Commit`] and [`NewProjectError::Hook`].
pub fn create_with_git(
    location: &Path,
    spec: &NewProject,
    theos: Option<&Path>,
    git: Option<&Git>,
) -> Result<Created, NewProjectError> {
    check_name(&spec.name)?;
    let mut files = base_files(&spec.name, &spec.kind, &spec.parts)?;
    files.push((".gitattributes".to_owned(), gitattributes()));
    if spec.start == Start::Skeleton {
        files.extend(
            SKELETON
                .iter()
                .map(|dir| (format!("{dir}/.gitkeep"), String::new())),
        );
    }
    let target = location.join(&spec.name);
    if target.exists() {
        let empty = target.is_dir()
            && std::fs::read_dir(&target)
                .map_err(|e| io(&target, e))?
                .next()
                .is_none();
        if !empty {
            return Err(NewProjectError::NotEmpty { path: target });
        }
    }
    std::fs::create_dir_all(location).map_err(|e| io(location, e))?;
    let temp = tempfile::Builder::new()
        .prefix(".theos-new-")
        .tempdir_in(location)
        .map_err(|e| io(location, e))?;
    for (rel, text) in &files {
        write_file(temp.path(), rel, text)?;
    }
    if target.exists() {
        std::fs::remove_dir(&target).map_err(|e| io(&target, e))?;
    }
    std::fs::rename(temp.path(), &target).map_err(|e| io(&target, e))?;
    // The folder is in place; keep it (the temp guard would delete a path that is gone anyway).
    let _ = temp.keep();

    let hook = match git.filter(|_| spec.git) {
        Some(git) => run_git(git, &target, spec, &files, theos)?,
        None => false,
    };
    Ok(Created { root: target, hook })
}

fn run_git(
    git: &Git,
    root: &Path,
    spec: &NewProject,
    files: &[(String, String)],
    theos: Option<&Path>,
) -> Result<bool, NewProjectError> {
    let git_err = |source| NewProjectError::Git {
        root: root.to_path_buf(),
        source,
    };
    init(git, root).map_err(git_err)?;
    if let Some(url) = &spec.remote {
        remote_add(git, root, "origin", url).map_err(git_err)?;
    }
    let paths: Vec<&[u8]> = files.iter().map(|(rel, _)| rel.as_bytes()).collect();
    stage(git, root, &paths).map_err(git_err)?;
    commit(git, root, FIRST_COMMIT, &[]).map_err(|source| NewProjectError::Commit {
        root: root.to_path_buf(),
        source,
    })?;
    let Some(theos) = theos else {
        return Ok(false);
    };
    install_hook(root, git, theos, false).map_err(|source| NewProjectError::Hook {
        root: root.to_path_buf(),
        source: Box::new(source),
    })?;
    Ok(true)
}

/// Makes `folder` a content project without touching what is in it. With a `theos.toml` there
/// it writes nothing; otherwise it writes `theos.toml`, `.theos/settings.toml` and
/// `.theos/.gitignore`, keeping any of the last two that exists. No commit is made.
///
/// # Errors
///
/// [`NewProjectError::BadName`], [`NewProjectError::UnknownPart`] and [`NewProjectError::Io`].
pub fn adopt(folder: &Path, name: &str, parts: &[String]) -> Result<Adopted, NewProjectError> {
    if folder.join("theos.toml").exists() {
        return Ok(Adopted::AlreadyAProject);
    }
    check_name(name)?;
    let files = base_files(name, "content", parts)?;
    for (rel, text) in &files {
        let path = folder.join(rel);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
        }
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => file.write_all(text.as_bytes()).map_err(|e| io(&path, e))?,
            // A file that is there is never changed.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && rel != "theos.toml" => {}
            Err(e) => return Err(io(&path, e)),
        }
    }
    Ok(Adopted::Adopted)
}
