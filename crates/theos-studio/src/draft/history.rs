//! Save, undo and redo of a record. They wrap P06's commands and return the bases the editor
//! needs, computed from the bytes P06 wrote or restored, never read back from disk (spec
//! ruling 17).

use theos_content::text::normalize;
use theos_content::{Finding, decode};

use crate::command::{Side, project_path};
use crate::{Base, CommandError, Scope, Workspace, Write};

/// What a save did.
#[derive(Clone, Debug)]
pub struct Saved {
    /// The base of the bytes now on disk: the text with LF line ends. For an unchanged text,
    /// the base that was handed in.
    pub base: Base,
    /// Every finding of the saved record after the write, warnings included.
    pub findings: Vec<Finding>,
    /// The findings of `findings` that the save introduced.
    pub introduced: Vec<Finding>,
}

/// What an undo or redo did.
#[derive(Clone, Debug)]
pub struct Undone {
    /// The label of the entry that was taken back or applied again.
    pub label: String,
    /// The text of the file afterwards; `None` when the file is absent.
    pub text: Option<String>,
    /// The base of that text's bytes; `None` when the file is absent.
    pub base: Option<Base>,
}

/// Saves `text` as the content of the record `path`, which the caller saw with `base`. Untouched
/// bytes stay identical: the file is rewritten only when the text differs from it, and then with
/// LF line ends.
///
/// # Errors
/// As [`Workspace::run`] of a [`Write`]: [`CommandError::Stale`] when the file changed since
/// `base`, [`CommandError::Rejected`] when the text introduces a blocking finding.
pub fn save(
    ws: &mut Workspace,
    path: &str,
    base: &Base,
    text: &str,
) -> Result<Saved, CommandError> {
    let command = Write {
        path: path.to_owned(),
        base: base.clone(),
        text: text.to_owned(),
    };
    let outcome = ws.run(&command)?;
    let base = if outcome.changed.is_empty() {
        base.clone()
    } else {
        Base::of(normalize(text).0.as_bytes())
    };
    Ok(Saved {
        base,
        findings: outcome.findings,
        introduced: outcome.introduced,
    })
}

/// Takes back the newest command that changed the record `path`.
///
/// # Errors
/// As [`Workspace::undo`].
pub fn undo(ws: &mut Workspace, path: &str) -> Result<Undone, CommandError> {
    let path = project_path(path)?;
    let journal = &ws.commands.journal;
    let (id, applied) = journal
        .find_done(Scope::Record(path.clone()))
        .ok_or(CommandError::NothingToUndo)?;
    let label = applied.label.clone();
    let bytes = journal
        .bytes_of(id, &path, Side::Before)
        .and_then(Clone::clone);
    ws.undo(Scope::Record(path.clone()))?;
    undone(path, label, bytes)
}

/// Applies the command that was most recently undone for the record `path` again.
///
/// # Errors
/// As [`Workspace::redo`].
pub fn redo(ws: &mut Workspace, path: &str) -> Result<Undone, CommandError> {
    let path = project_path(path)?;
    let journal = &ws.commands.journal;
    let (id, applied) = journal
        .find_undone(Scope::Record(path.clone()))
        .ok_or(CommandError::NothingToRedo)?;
    let label = applied.label.clone();
    let bytes = journal
        .bytes_of(id, &path, Side::After)
        .and_then(Clone::clone);
    ws.redo(Scope::Record(path.clone()))?;
    undone(path, label, bytes)
}

/// The result for the file `path`, which now holds `bytes` (`None`: absent): its LF text, as
/// [`open`](super::open()) gives it, and the base of the raw bytes.
///
/// # Errors
/// [`CommandError::Read`] when the bytes are not UTF-8.
fn undone(path: String, label: String, bytes: Option<Vec<u8>>) -> Result<Undone, CommandError> {
    let Some(bytes) = bytes else {
        return Ok(Undone {
            label,
            text: None,
            base: None,
        });
    };
    let text = match decode(&bytes) {
        Ok(text) => normalize(text).0.into_owned(),
        Err(source) => return Err(CommandError::Read { path, source }),
    };
    Ok(Undone {
        label,
        text: Some(text),
        base: Some(Base::of(&bytes)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TestResult, editor_codex_workspace};

    const PATH: &str = "story/scripts/S-004.md";

    fn disk(dir: &tempfile::TempDir) -> std::io::Result<Vec<u8>> {
        std::fs::read(dir.path().join(PATH))
    }

    type Crlf = (tempfile::TempDir, Workspace, Vec<u8>);

    /// Makes the script CRLF on disk and reopens the workspace; returns the CRLF bytes.
    fn crlf_workspace() -> Result<Crlf, Box<dyn std::error::Error>> {
        let (dir, _) = editor_codex_workspace()?;
        let lf = String::from_utf8(disk(&dir)?)?.replace("\r\n", "\n");
        let crlf = lf.replace('\n', "\r\n");
        std::fs::write(dir.path().join(PATH), crlf.as_bytes())?;
        let ws = Workspace::open(dir.path())?;
        Ok((dir, ws, crlf.into_bytes()))
    }

    // AC: CE-34.3
    // AC: CE-34.1
    #[test]
    fn save_then_undo_restores_the_exact_bytes() -> TestResult {
        let (dir, mut ws, crlf) = crlf_workspace()?;
        let opened = crate::draft::open(&ws, PATH)?;
        let edited = opened.text.replace("The shrine hums", "The shrine sings");
        save(&mut ws, PATH, &opened.base, &edited)?;
        assert_ne!(disk(&dir)?, crlf);
        let undone = undo(&mut ws, PATH)?;
        assert_eq!(disk(&dir)?, crlf);
        assert_eq!(undone.base, Some(Base::of(&crlf)));
        assert_eq!(undone.text, Some(opened.text));
        Ok(())
    }

    // AC: CE-34.1
    #[test]
    fn save_base_is_the_written_bytes() -> TestResult {
        let (dir, mut ws) = editor_codex_workspace()?;
        let opened = crate::draft::open(&ws, PATH)?;
        let edited = opened.text.replace("The shrine hums", "The shrine sings");
        let saved = save(&mut ws, PATH, &opened.base, &edited)?;
        assert_eq!(saved.base, Base::of(&disk(&dir)?));
        let crlf = edited.replace("sings", "hums").replace('\n', "\r\n");
        let again = save(&mut ws, PATH, &saved.base, &crlf)?;
        assert_eq!(again.base, Base::of(&disk(&dir)?));
        assert!(!disk(&dir)?.contains(&b'\r'));
        Ok(())
    }

    // AC: CE-34.1
    #[test]
    fn save_unchanged_text_writes_nothing() -> TestResult {
        let (dir, mut ws, crlf) = crlf_workspace()?;
        let file = dir.path().join(PATH);
        let modified = std::fs::metadata(&file)?.modified()?;
        let opened = crate::draft::open(&ws, PATH)?;
        let saved = save(&mut ws, PATH, &opened.base, &opened.text)?;
        assert_eq!(saved.base, opened.base);
        assert_eq!(disk(&dir)?, crlf);
        assert_eq!(std::fs::metadata(&file)?.modified()?, modified);
        Ok(())
    }

    #[test]
    fn save_on_a_stale_base_is_stale() -> TestResult {
        let (_dir, mut ws) = editor_codex_workspace()?;
        let opened = crate::draft::open(&ws, PATH)?;
        let result = save(&mut ws, PATH, &Base::of(b"other"), &opened.text);
        assert!(
            matches!(result, Err(CommandError::Stale { .. })),
            "{result:?}"
        );
        Ok(())
    }

    #[test]
    fn save_adding_a_guardrail_error_is_rejected() -> TestResult {
        let (dir, mut ws) = editor_codex_workspace()?;
        let before = disk(&dir)?;
        let opened = crate::draft::open(&ws, PATH)?;
        let edited = opened.text.replace("Hum with me", "Do a playtest with me");
        let result = save(&mut ws, PATH, &opened.base, &edited);
        let Err(CommandError::Rejected { blocking, .. }) = result else {
            return Err(format!("expected Rejected, got {result:?}").into());
        };
        assert!(
            blocking
                .iter()
                .any(|f| f.rule == "lore/inworld-vocab" && f.span.is_some())
        );
        assert_eq!(disk(&dir)?, before);
        Ok(())
    }

    // AC: CE-34.3
    #[test]
    fn redo_gives_the_saved_bytes_again() -> TestResult {
        let (dir, mut ws) = editor_codex_workspace()?;
        let opened = crate::draft::open(&ws, PATH)?;
        let edited = opened.text.replace("The shrine hums", "The shrine sings");
        save(&mut ws, PATH, &opened.base, &edited)?;
        let saved_bytes = disk(&dir)?;
        undo(&mut ws, PATH)?;
        let redone = redo(&mut ws, PATH)?;
        assert_eq!(disk(&dir)?, saved_bytes);
        assert_eq!(redone.base, Some(Base::of(&saved_bytes)));
        assert_eq!(redone.text.as_deref(), Some(edited.as_str()));
        Ok(())
    }

    #[test]
    fn undo_with_nothing_is_nothing_to_undo() -> TestResult {
        let (_dir, mut ws) = editor_codex_workspace()?;
        let result = undo(&mut ws, PATH);
        assert!(
            matches!(result, Err(CommandError::NothingToUndo)),
            "{result:?}"
        );
        let result = redo(&mut ws, PATH);
        assert!(
            matches!(result, Err(CommandError::NothingToRedo)),
            "{result:?}"
        );
        Ok(())
    }
}
