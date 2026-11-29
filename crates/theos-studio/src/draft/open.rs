//! Opens a record file as the editor shows it: LF text, the base of the bytes on disk.

use std::path::PathBuf;

use theos_content::text::normalize;
use theos_content::{Record, Span, decode};

use super::offsets::{Range16, range16, without_line_break};
use crate::{Base, StudioError, Workspace};

/// A record file as the editor opens it.
#[derive(Clone, Debug)]
pub struct Opened {
    /// The LF text of the file.
    pub text: String,
    /// The base of the bytes on disk, to hand back with the save.
    pub base: Base,
    /// Whether the file had CRLF line endings that the text no longer has.
    pub was_crlf: bool,
    /// From the start of the text to the end of the closing `---` line; `None` when the text
    /// is not a record.
    pub front: Option<Range16>,
}

/// Opens the file `path`. A text that does not parse as a record is still returned, so Source
/// mode can show it.
///
/// # Errors
/// [`StudioError::UnknownRecord`] when the file is absent, [`StudioError::Read`] when it is not
/// UTF-8, and the error of [`Workspace::read`] otherwise.
pub fn open(ws: &Workspace, path: &str) -> Result<Opened, StudioError> {
    let (bytes, base) = ws.read(path)?.ok_or_else(|| StudioError::UnknownRecord {
        what: path.to_owned(),
    })?;
    let decoded = decode(&bytes).map_err(|source| StudioError::Read {
        path: PathBuf::from(path),
        source,
    })?;
    let Ok(record) = Record::parse(decoded) else {
        let (text, was_crlf) = normalize(decoded);
        return Ok(Opened {
            text: text.into_owned(),
            base,
            was_crlf,
            front: None,
        });
    };
    Ok(Opened {
        text: record.text().to_owned(),
        base,
        was_crlf: record.was_normalized(),
        front: Some(front_range(&record)),
    })
}

/// From the start of `record`'s text to the end of its closing `---` line, the line break
/// excluded: the front matter's lines with both `---`.
#[must_use]
pub(crate) fn front_range(record: &Record) -> Range16 {
    let front = Span::new(0, record.body_span().start);
    range16(record.index(), without_line_break(record.text(), front))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Fixture, TestResult, editor_codex_workspace};

    const CHOIR: &str = "world/hearth/f04-choir-hall.md";

    #[test]
    fn open_normalises_crlf() -> TestResult {
        // AC: CE-34.1
        let (_dir, ws) = editor_codex_workspace()?;
        let lf = String::from_utf8(ws.read(CHOIR)?.ok_or("missing")?.0)?;
        let crlf = lf.replace('\n', "\r\n");
        let fixture = Fixture::new(&[(CHOIR, crlf.as_bytes())])?;
        let opened = open(fixture.workspace(), CHOIR)?;
        assert_eq!(opened.text, lf);
        assert!(opened.was_crlf);
        assert_eq!(opened.base, Base::of(crlf.as_bytes()));
        let front = opened.front.ok_or("no front")?;
        assert_eq!(front.from, 0);
        let closing = lf.find("\n---\n").ok_or("no closing")? + 4;
        assert_eq!(front.to as usize, closing);
        Ok(())
    }

    #[test]
    fn open_keeps_a_broken_record_as_text() -> TestResult {
        let broken = "---\nid: x\nkind: npc\r\nno closing line\n";
        let fixture = Fixture::new(&[("codex/x.md", broken.as_bytes())])?;
        let opened = open(fixture.workspace(), "codex/x.md")?;
        assert_eq!(opened.text, "---\nid: x\nkind: npc\nno closing line\n");
        assert!(opened.was_crlf);
        assert!(opened.front.is_none());
        Ok(())
    }

    #[test]
    fn open_of_a_missing_file_is_an_unknown_record() -> TestResult {
        let (_dir, ws) = editor_codex_workspace()?;
        assert!(matches!(
            open(&ws, "codex/none.md"),
            Err(StudioError::UnknownRecord { .. })
        ));
        Ok(())
    }
}
