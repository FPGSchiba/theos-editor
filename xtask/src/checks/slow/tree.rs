//! The dependency tree of one workspace member, read with `cargo tree` and normalized so that two
//! checkouts of the same dependencies give the same set of lines.

use std::collections::BTreeSet;
use std::path::Path;

use crate::Result;
use crate::process::{CargoCommand, capture_cargo};

/// The `cargo tree` command for `package`: every dependency kind and target, one line per
/// package without indentation, in the format `{p} {f}` (package, then features).
#[must_use]
pub fn command(package: &str) -> CargoCommand {
    let args = [
        "tree",
        "-p",
        package,
        "-e",
        "normal,build,dev",
        "--target",
        "all",
        "--prefix",
        "none",
        "--locked",
        "-f",
        "{p} {f}",
    ];
    CargoCommand {
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        env: Vec::new(),
        env_remove: Vec::new(),
    }
}

/// Normalizes the output of [`command`] into a set of lines.
///
/// Dropped from every line: the `(*)` marker of a package listed before, and the parenthesized
/// absolute path of a path dependency, which differs between two checkouts. Whitespace is
/// collapsed, blank lines are dropped. `(proc-macro)` and git sources stay.
#[must_use]
pub fn normalize(output: &str) -> BTreeSet<String> {
    output
        .lines()
        .map(normalize_line)
        .filter(|line| !line.is_empty())
        .collect()
}

fn normalize_line(line: &str) -> String {
    let mut kept = String::new();
    let mut rest = line;
    while let Some((before, after_open)) = rest.split_once('(') {
        kept.push_str(before);
        let Some((inner, after)) = after_open.split_once(')') else {
            kept.push('(');
            rest = after_open;
            continue;
        };
        if inner != "*" && !Path::new(inner).is_absolute() {
            kept.push('(');
            kept.push_str(inner);
            kept.push(')');
        }
        rest = after;
    }
    kept.push_str(rest);
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reads the tree of `package` in the workspace at `root`; `None` when cargo fails.
///
/// # Errors
///
/// Fails when cargo cannot be started.
pub fn tree(root: &Path, package: &str) -> Result<Option<BTreeSet<String>>> {
    Ok(capture_cargo(root, &command(package))?.map(|text| normalize(&text)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(lines: &[&str]) -> BTreeSet<String> {
        lines.iter().map(|line| (*line).to_owned()).collect()
    }

    #[test]
    fn the_command_reads_every_kind_and_target_without_prefix() {
        assert_eq!(
            command("theos-maps").args,
            [
                "tree",
                "-p",
                "theos-maps",
                "-e",
                "normal,build,dev",
                "--target",
                "all",
                "--prefix",
                "none",
                "--locked",
                "-f",
                "{p} {f}"
            ]
        );
    }

    #[test]
    fn the_duplicate_marker_is_dropped() {
        assert_eq!(
            normalize("a v1.0.0 x (*)\na v1.0.0 x\n"),
            set(&["a v1.0.0 x"])
        );
    }

    #[test]
    fn an_absolute_local_path_is_dropped() {
        let path = std::env::temp_dir().join("w").join("crates").join("f");
        let line = format!("theos-map-format v0.0.0 ({}) ", path.display());
        assert_eq!(normalize(&line), set(&["theos-map-format v0.0.0"]));
        let with_features = format!("theos-map-format v0.0.0 ({}) a,b (*)", path.display());
        assert_eq!(
            normalize(&with_features),
            set(&["theos-map-format v0.0.0 a,b"])
        );
    }

    #[test]
    fn proc_macro_and_git_sources_are_kept() {
        assert_eq!(
            normalize("bytemuck_derive v1.12.1 (proc-macro) \n"),
            set(&["bytemuck_derive v1.12.1 (proc-macro)"])
        );
        assert_eq!(
            normalize("y v0.1.0 (https://github.com/x/y#abc123) f\n"),
            set(&["y v0.1.0 (https://github.com/x/y#abc123) f"])
        );
    }

    #[test]
    fn lines_are_trimmed_blank_ones_dropped_and_sorted() {
        let lines: Vec<_> = normalize("b v1.0.0  \n\n   \na v1.0.0  (*)\n")
            .into_iter()
            .collect();
        assert_eq!(lines, ["a v1.0.0", "b v1.0.0"]);
    }

    #[test]
    fn tree_of_this_workspace_names_its_dependencies() -> crate::Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let lines = tree(&root, "xtask")?.unwrap_or_default();
        assert!(
            lines.iter().any(|line| line.starts_with("syn v2.")),
            "{lines:?}"
        );
        Ok(())
    }

    #[test]
    fn a_package_that_does_not_exist_has_no_tree() -> crate::Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        assert_eq!(tree(&root, "no-such-package-here")?, None);
        Ok(())
    }
}
