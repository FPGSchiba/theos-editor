//! The lines of `cargo tree` made comparable between two checkouts of the same workspace.
//!
//! `cargo tree` writes a package as `{p}`: its name and version, then `(proc-macro)` for a
//! procedural macro and its source in parentheses for a package that does not come from
//! crates.io: a git URL, or the absolute folder of a path package. The folder of a path package
//! inside the workspace is written relative to the workspace root, with `/`, so the same member
//! compares equal at two checkout roots while a path copy of a crates.io package does not compare
//! equal to the package. A folder outside the root stays absolute: it then differs, which runs the
//! slow tests.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// The marker `cargo tree` puts after a package it listed before.
const REPEATED: &str = "(*)";

/// The separator of the package and its features in the format `{p};{f}`: no feature name holds
/// it, so the last one on a line starts the features.
pub const FEATURES_SEPARATOR: char = ';';

/// The packages of `output`, written by `cargo tree -f "{p}"` in the workspace at `root`, one
/// [`package`] per line; blank lines are dropped.
#[must_use]
pub fn packages(output: &str, root: &Path) -> BTreeSet<String> {
    output
        .lines()
        .map(|line| package(line, root))
        .filter(|line| !line.is_empty())
        .collect()
}

/// The packages of `output`, written by `cargo tree -f "{p};{f}"` in the workspace at `root`,
/// with their features: one [`package`] and its feature list per line; blank lines are dropped.
/// A package that is built with two sets of features, such as for the host and for the target,
/// has two entries.
#[must_use]
pub fn featured(output: &str, root: &Path) -> BTreeSet<(String, String)> {
    output
        .lines()
        .filter_map(|line| {
            let line = without_repeated(line);
            let (package_part, features) =
                line.rsplit_once(FEATURES_SEPARATOR).unwrap_or((line, ""));
            let normalized = package(package_part, root);
            (!normalized.is_empty()).then(|| (normalized, features.trim().to_owned()))
        })
        .collect()
}

/// One package as `cargo tree` writes it in `{p}`, normalized: the [`REPEATED`] marker dropped,
/// the folder of a path package relative to `root` ([`source`]), whitespace collapsed.
#[must_use]
pub fn package(text: &str, root: &Path) -> String {
    let mut kept = String::new();
    let mut rest = without_repeated(text);
    while let Some((before, after_open)) = rest.split_once('(') {
        kept.push_str(before);
        let Some((inner, after)) = after_open.split_once(')') else {
            kept.push('(');
            rest = after_open;
            continue;
        };
        kept.push('(');
        kept.push_str(&source(inner, root));
        kept.push(')');
        rest = after;
    }
    kept.push_str(rest);
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn without_repeated(line: &str) -> &str {
    let line = line.trim_end();
    line.strip_suffix(REPEATED).unwrap_or(line)
}

/// The text in parentheses after a package: an absolute folder inside `root` relative to it with
/// `/` (`.` for the root itself), anything else as it is.
fn source(inner: &str, root: &Path) -> String {
    let path = Path::new(inner);
    if !path.is_absolute() {
        return inner.to_owned();
    }
    let relative = path
        .strip_prefix(root)
        .ok()
        .map(Path::to_path_buf)
        .or_else(|| {
            // Cargo may write the folder in another spelling of the same place than `root` has,
            // such as a resolved link or a long name for a short one.
            let canonical = fs::canonicalize(path).ok()?;
            let canonical_root = fs::canonicalize(root).ok()?;
            canonical
                .strip_prefix(canonical_root)
                .ok()
                .map(Path::to_path_buf)
        });
    let Some(relative) = relative else {
        return inner.to_owned();
    };
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn set(lines: &[&str]) -> BTreeSet<String> {
        lines.iter().map(|line| (*line).to_owned()).collect()
    }

    /// A workspace root that need not exist, absolute on every OS.
    fn root(name: &str) -> PathBuf {
        std::env::temp_dir().join(name)
    }

    fn folder(root: &Path, parts: &[&str]) -> String {
        parts
            .iter()
            .fold(root.to_path_buf(), |dir, part| dir.join(part))
            .display()
            .to_string()
    }

    #[test]
    fn the_repeated_marker_is_dropped() {
        let root = root("w");
        assert_eq!(
            packages("a v1.0.0 (*)\na v1.0.0\n", &root),
            set(&["a v1.0.0"])
        );
        assert_eq!(
            featured("a v1.0.0;x,y (*)\n", &root),
            BTreeSet::from([("a v1.0.0".to_owned(), "x,y".to_owned())])
        );
    }

    #[test]
    fn a_folder_in_the_workspace_is_relative_to_its_root() {
        let root = root("w");
        let line = format!(
            "theos-map-format v0.0.0 ({}) ",
            folder(&root, &["crates", "f"])
        );
        assert_eq!(
            packages(&line, &root),
            set(&["theos-map-format v0.0.0 (crates/f)"])
        );
        let at_root = format!("top v0.1.0 ({})", root.display());
        assert_eq!(packages(&at_root, &root), set(&["top v0.1.0 (.)"]));
    }

    #[test]
    fn the_same_member_at_two_roots_compares_equal() {
        let head = root("head");
        let base = root("head").join("target").join("base");
        let line = |root: &Path| format!("f v0.1.0 ({});big (*)", folder(root, &["crates", "f"]));
        assert_eq!(featured(&line(&head), &head), featured(&line(&base), &base));
    }

    #[test]
    fn a_path_copy_differs_from_the_crates_io_package() {
        let root = root("w");
        let copy = format!("foo v1.2.3 ({})", folder(&root, &["vendor", "foo"]));
        assert_eq!(package(&copy, &root), "foo v1.2.3 (vendor/foo)");
        assert_ne!(package(&copy, &root), package("foo v1.2.3", &root));
    }

    #[test]
    fn a_folder_outside_the_root_stays_absolute() {
        let root = root("w");
        let outside = folder(&std::env::temp_dir(), &["elsewhere", "foo"]);
        assert_eq!(
            package(&format!("foo v1.0.0 ({outside})"), &root),
            format!("foo v1.0.0 ({outside})")
        );
    }

    #[test]
    fn proc_macro_and_git_sources_are_kept() {
        let root = root("w");
        assert_eq!(
            packages("bytemuck_derive v1.12.1 (proc-macro) \n", &root),
            set(&["bytemuck_derive v1.12.1 (proc-macro)"])
        );
        assert_eq!(
            featured("y v0.1.0 (https://github.com/x/y#abc123);f\n", &root),
            BTreeSet::from([(
                "y v0.1.0 (https://github.com/x/y#abc123)".to_owned(),
                "f".to_owned()
            )])
        );
    }

    #[test]
    fn lines_are_trimmed_blank_ones_dropped_and_sorted() {
        let lines: Vec<_> = packages("b v1.0.0  \n\n   \na v1.0.0  (*)\n", &root("w"))
            .into_iter()
            .collect();
        assert_eq!(lines, ["a v1.0.0", "b v1.0.0"]);
    }

    #[test]
    fn a_package_without_features_has_an_empty_list() {
        assert_eq!(
            featured("a v1.0.0;\n", &root("w")),
            BTreeSet::from([("a v1.0.0".to_owned(), String::new())])
        );
    }
}
