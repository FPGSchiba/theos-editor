//! The dependencies of the members with slow tests as the slow tests are built with them, read
//! with `cargo tree` and normalized ([`normalize`](super::normalize)) so that two checkouts of the
//! same dependencies give the same sets.
//!
//! The slow tests are built with `--workspace`, so cargo turns on in every shared dependency the
//! features any member asks for, also a member without slow tests. `cargo tree -p <member>`
//! resolves the features as if only that member were built, so it gives only which packages a
//! member depends on, its closure; the features come from one `cargo tree --workspace`. The set
//! compared for a member is every line of the workspace tree whose package is in its closure.

use std::collections::BTreeSet;
use std::path::Path;

use super::normalize::{self, FEATURES_SEPARATOR};
use crate::Result;
use crate::process::{CargoCommand, capture_cargo};

/// The `cargo tree` command for `selection` (`-p <package>` or `--workspace`) with the format
/// `format`: every dependency kind and target, one line per package without indentation.
fn command(selection: &[&str], format: &str) -> CargoCommand {
    let mut args = vec!["tree"];
    args.extend_from_slice(selection);
    args.extend_from_slice(&[
        "-e",
        "normal,build,dev",
        "--target",
        "all",
        "--prefix",
        "none",
        "--locked",
        "-f",
        format,
    ]);
    CargoCommand {
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        env: Vec::new(),
        env_remove: Vec::new(),
    }
}

/// The command that lists the packages `package` depends on, itself included: `{p}` per line.
#[must_use]
pub fn closure_command(package: &str) -> CargoCommand {
    command(&["-p", package], "{p}")
}

/// The command that lists every package of the workspace build with the features it is built
/// with: `{p};{f}` per line.
#[must_use]
pub fn workspace_command() -> CargoCommand {
    command(&["--workspace"], &format!("{{p}}{FEATURES_SEPARATOR}{{f}}"))
}

/// What `cargo tree` gives for the members with slow tests in one checkout.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Trees {
    /// The compared set of each member, in the order they were asked for.
    Read(Vec<BTreeSet<String>>),
    /// The `cargo tree` that failed, such as `cargo tree of theos-maps`.
    Failed(String),
}

/// The set compared for each of `packages` in the workspace at `root`: the lines of the
/// workspace tree (package and features) whose package is in the package's closure.
///
/// # Errors
///
/// Fails when cargo cannot be started; a `cargo tree` that fails is [`Trees::Failed`].
pub fn read(root: &Path, packages: &[&str]) -> Result<Trees> {
    let mut closures = Vec::new();
    for package in packages {
        match capture_cargo(root, &closure_command(package))? {
            Some(text) => closures.push(normalize::packages(&text, root)),
            None => return Ok(Trees::Failed(format!("cargo tree of {package}"))),
        }
    }
    let Some(text) = capture_cargo(root, &workspace_command())? else {
        return Ok(Trees::Failed("cargo tree of the workspace".to_owned()));
    };
    let unified = normalize::featured(&text, root);
    Ok(Trees::Read(
        closures
            .iter()
            .map(|closure| compared(closure, &unified))
            .collect(),
    ))
}

/// The lines of `unified` whose package is in `closure`, as `<package> <features>`.
#[must_use]
pub fn compared(
    closure: &BTreeSet<String>,
    unified: &BTreeSet<(String, String)>,
) -> BTreeSet<String> {
    unified
        .iter()
        .filter(|(package, _)| closure.contains(package))
        .map(|(package, features)| format!("{package} {features}").trim_end().to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [&str; 9] = [
        "-e",
        "normal,build,dev",
        "--target",
        "all",
        "--prefix",
        "none",
        "--locked",
        "-f",
        "",
    ];

    fn expected(selection: &[&str], format: &str) -> Vec<String> {
        let mut args = vec!["tree".to_owned()];
        args.extend(selection.iter().map(|arg| (*arg).to_owned()));
        args.extend(KINDS.iter().map(|arg| (*arg).to_owned()));
        if let Some(last) = args.last_mut() {
            *last = format.to_owned();
        }
        args
    }

    #[test]
    fn the_commands_read_every_kind_and_target_without_prefix() {
        assert_eq!(
            closure_command("theos-maps").args,
            expected(&["-p", "theos-maps"], "{p}")
        );
        assert_eq!(
            workspace_command().args,
            expected(&["--workspace"], "{p};{f}")
        );
    }

    #[test]
    fn the_compared_set_is_the_unified_lines_of_the_closure() {
        let closure: BTreeSet<String> = ["maps v0.1.0 (crates/maps)", "serde_json v1.0.0"]
            .map(str::to_owned)
            .into();
        let unified: BTreeSet<(String, String)> = [
            ("maps v0.1.0 (crates/maps)", ""),
            ("serde_json v1.0.0", "default,std"),
            ("serde_json v1.0.0", "default,raw_value,std"),
            ("tauri v2.0.0", "default"),
        ]
        .map(|(package, features)| (package.to_owned(), features.to_owned()))
        .into();
        let lines: Vec<String> = compared(&closure, &unified).into_iter().collect();
        assert_eq!(
            lines,
            [
                "maps v0.1.0 (crates/maps)",
                "serde_json v1.0.0 default,raw_value,std",
                "serde_json v1.0.0 default,std",
            ]
        );
    }

    #[test]
    fn the_trees_of_this_workspace_name_its_dependencies() -> crate::Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let Trees::Read(sets) = read(&root, &["xtask"])? else {
            return Err(crate::Error::Missing {
                what: "the trees of xtask".to_owned(),
            });
        };
        let lines = sets.first().cloned().unwrap_or_default();
        assert!(
            lines.iter().any(|line| line.starts_with("syn v2.")),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("xtask v0.0.0 (xtask)")),
            "the member's folder is relative: {lines:?}"
        );
        Ok(())
    }

    #[test]
    fn a_package_that_does_not_exist_has_no_tree() -> crate::Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        assert_eq!(
            read(&root, &["no-such-package-here"])?,
            Trees::Failed("cargo tree of no-such-package-here".to_owned())
        );
        Ok(())
    }
}
