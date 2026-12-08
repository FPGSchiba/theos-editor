//! Rule of the output folder after a run.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use super::Violation;
use super::path::relative_inside;
use crate::Manifest;

/// Checks that nothing but the manifest and its outputs is in `out`. Paths are compared with
/// normalised separators; every other file, in any subfolder, is a leftover.
#[must_use]
pub fn out_dir(m: &Manifest, manifest_name: &str, out: &Path) -> Vec<Violation> {
    let mut allowed: BTreeSet<String> = m
        .outputs
        .values()
        .filter_map(|p| relative_inside(p))
        .collect();
    allowed.extend(relative_inside(manifest_name));
    let mut files = Vec::new();
    match list_files(out, "", &mut files) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            return vec![Violation::new(
                "out-dir.leftover",
                format!("the output folder could not be listed: {e}"),
            )];
        }
    }
    files.sort();
    files
        .into_iter()
        .filter(|f| !allowed.contains(f))
        .map(|f| {
            Violation::new(
                "out-dir.leftover",
                format!("`{f}` is in the output folder but the manifest does not name it"),
            )
        })
        .collect()
}

/// Every file under `dir`, as `/`-joined paths relative to the folder the walk started in.
fn list_files(dir: &Path, prefix: &str, files: &mut Vec<String>) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type()?.is_dir() {
            list_files(&entry.path(), &format!("{name}/"), files)?;
        } else {
            files.push(name);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::fixtures::example;

    #[test]
    // AC: CE-29.5
    fn a_file_the_manifest_does_not_name_is_a_leftover() {
        let dir = tempfile::tempdir().unwrap();
        let (_, _, mut m) = example();
        m.outputs.clear();
        m.outputs.insert("image".into(), "a.png".into());
        std::fs::write(dir.path().join("a.png"), "x").unwrap();
        std::fs::write(dir.path().join("b.png"), "x").unwrap();
        std::fs::write(dir.path().join("manifest.json"), "{}").unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub").join("c.png"), "x").unwrap();
        let found = out_dir(&m, "manifest.json", dir.path());
        assert!(found.iter().all(|v| v.rule == "out-dir.leftover"));
        let details: Vec<&str> = found.iter().map(|v| v.detail.as_str()).collect();
        assert_eq!(details.len(), 2);
        assert!(details[0].contains("b.png"));
        assert!(details[1].contains("sub/c.png"));
    }

    #[test]
    // AC: CE-29.5
    fn outputs_spelled_differently_still_count_as_named() {
        let dir = tempfile::tempdir().unwrap();
        let (_, _, mut m) = example();
        m.outputs.clear();
        m.outputs.insert("image".into(), "./sub\\a.png".into());
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub").join("a.png"), "x").unwrap();
        assert_eq!(out_dir(&m, "manifest.json", dir.path()), vec![]);
    }
}
