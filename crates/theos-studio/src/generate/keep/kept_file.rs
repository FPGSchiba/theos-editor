//! `s<seed>/kept.json` (P09 §5.8): one entry per keep, appended and written whole and
//! atomically. The caller holds the project root's repo lock, so appends never interleave.

use std::io::Write as _;
use std::path::Path;

use crate::generate::GenError;
use crate::generate::run::{Kept, seed_folder};

/// The name of the keeps file in a seed folder.
const KEPT_FILE: &str = "kept.json";

/// Appends `kept` to `<run_dir>/s<seed>/kept.json`, which is made when missing. The file is
/// written to a temporary file in the seed folder and renamed into place; LF.
///
/// # Errors
/// [`GenError::Io`] when the file cannot be read or written; [`GenError::Failed`] when the file
/// there does not parse (it is left as it is, never replaced by a shorter list).
pub fn append_kept(run_dir: &Path, seed: u64, kept: &Kept) -> Result<(), GenError> {
    let seed_dir = run_dir.join(seed_folder(seed));
    let path = seed_dir.join(KEPT_FILE);
    let io = |source| GenError::Io {
        path: path.clone(),
        source,
    };
    let mut list: Vec<Kept> = match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| GenError::Failed(format!("{}: {e}", path.display())))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(source) => return Err(io(source)),
    };
    list.push(kept.clone());
    let mut text = serde_json::to_string_pretty(&list).map_err(|e| io(e.into()))?;
    text.push('\n');
    let mut temp = tempfile::NamedTempFile::new_in(&seed_dir).map_err(io)?;
    temp.write_all(text.as_bytes()).map_err(io)?;
    temp.persist(&path).map_err(|e| io(e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestResult;

    fn human(version: &str) -> Kept {
        Kept {
            version: version.into(),
            by: "human".into(),
            entry: None,
            review: None,
        }
    }

    // AC: CE-29.2
    #[test]
    fn keeps_are_appended_with_lf() -> TestResult {
        let dir = tempfile::tempdir()?;
        std::fs::create_dir(dir.path().join("s3"))?;
        append_kept(dir.path(), 3, &human("m-v2"))?;
        append_kept(dir.path(), 3, &human("m-v3"))?;
        let text = std::fs::read_to_string(dir.path().join("s3/kept.json"))?;
        assert!(!text.contains('\r') && text.ends_with('\n'));
        let list: Vec<Kept> = serde_json::from_str(&text)?;
        assert_eq!(list, [human("m-v2"), human("m-v3")]);
        assert!(text.contains("\"by\": \"human\"") && !text.contains("entry"));
        Ok(())
    }

    #[test]
    fn a_malformed_file_is_left_alone() -> TestResult {
        let dir = tempfile::tempdir()?;
        std::fs::create_dir(dir.path().join("s1"))?;
        std::fs::write(dir.path().join("s1/kept.json"), "nope")?;
        let result = append_kept(dir.path(), 1, &human("m-v2"));
        assert!(matches!(result, Err(GenError::Failed(_))), "{result:?}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("s1/kept.json"))?,
            "nope"
        );
        Ok(())
    }
}
