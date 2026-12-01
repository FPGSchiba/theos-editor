//! Which workspace members have slow tests, and how the workspace is read to tell: the members
//! from `cargo metadata` and the slow tests by name, parsed with `syn`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::Visit;
use syn::{ItemFn, ItemMod, Macro};

use super::includes::includes_of;
use super::inside;
use crate::checks::ac_trace::rust_tags::is_test_attribute;
use crate::files::{extension, repo_files};
use crate::process::cargo_metadata;
use crate::repo_path::repo_relative;
use crate::{Error, Result};

/// The text that marks a member as one with slow tests: the start of a slow test's name segment.
pub const MARKER: &str = "slow_";

/// The package of the gate itself. It never counts as a member with slow tests: its sources hold
/// [`MARKER`] as text (this module, its tests) and it has no map-scale tests, so counting it
/// would run the slow tests on every change to the gate.
pub use crate::checks::cargo_cmds::GATE_PACKAGE;

/// A member of the workspace, as far as the slow tests are concerned.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Member {
    /// Its package name, by which the build graph is looked up.
    pub package: String,
    /// Its folder, relative to the root of the workspace with `/`; empty for a package at the
    /// root.
    pub dir: String,
    /// The folders of the members it depends on directly, of every kind: normal, dev and build.
    pub depends_on: Vec<String>,
    /// The files its `.rs` files include from anywhere in the workspace, by literal path
    /// (`includes_of`), relative to the root with `/`.
    pub includes: Vec<String>,
    /// Whether it has slow tests ([`has_slow_tests`]).
    pub has_slow_tests: bool,
}

/// The members of the workspace at `root`, from `cargo metadata --no-deps` and the `.rs` files of
/// each member.
///
/// # Errors
///
/// Fails when cargo cannot give the metadata, the files cannot be listed or a `.rs` file cannot
/// be read.
pub fn members(root: &Path) -> Result<Vec<Member>> {
    let metadata = cargo_metadata(root, true, true, false)?;
    let workspace = metadata.workspace_root.as_std_path();
    let packages = metadata.workspace_packages();
    let dir_of = |manifest: &Path| {
        let dir = manifest.parent().unwrap_or(manifest);
        repo_relative(workspace, &dir.to_string_lossy())
    };
    let dirs: BTreeSet<String> = packages
        .iter()
        .map(|package| dir_of(package.manifest_path.as_std_path()))
        .collect();
    let sources = rust_sources(workspace)?;
    packages
        .iter()
        .map(|package| {
            let dir = dir_of(package.manifest_path.as_std_path());
            let depends_on = package
                .dependencies
                .iter()
                .filter_map(|dependency| dependency.path.as_ref())
                .map(|path| repo_relative(workspace, path.as_str()))
                .filter(|path| dirs.contains(path))
                .collect();
            let has_slow_tests =
                package.name != GATE_PACKAGE && has_slow_tests(workspace, &dir, &sources)?;
            let includes = includes_in(workspace, &dir, &sources)?;
            Ok(Member {
                package: package.name.to_string(),
                dir,
                depends_on,
                includes,
                has_slow_tests,
            })
        })
        .collect()
}

/// The `.rs` files of the checkout at `root` (paths relative to it with `/`), as the checks that
/// read the sources of the members list them.
///
/// # Errors
///
/// Fails when the files cannot be listed.
pub fn rust_sources(root: &Path) -> Result<Vec<String>> {
    Ok(repo_files(root)?
        .into_iter()
        .filter(|path| extension(path) == Some("rs"))
        .collect())
}

/// The files that the `.rs` files of `sources` (paths relative to `root`) in `dir` include
/// ([`includes_of`]), without repeats.
///
/// # Errors
///
/// Fails when one of those files cannot be read.
fn includes_in(root: &Path, dir: &str, sources: &[String]) -> Result<Vec<String>> {
    let mut found = BTreeSet::new();
    for path in sources.iter().filter(|path| inside(path, dir)) {
        let full = root.join(path);
        let bytes = fs::read(&full).map_err(|source| Error::Io { path: full, source })?;
        found.extend(includes_of(path, &String::from_utf8_lossy(&bytes)));
    }
    Ok(found.into_iter().collect())
}

/// Whether one of the `.rs` files of `sources` (paths relative to `root`) that lies in `dir`
/// has a slow test by name ([`file_has_slow_tests`]).
///
/// # Errors
///
/// Fails when one of those files cannot be read.
pub fn has_slow_tests(root: &Path, dir: &str, sources: &[String]) -> Result<bool> {
    for path in sources.iter().filter(|path| inside(path, dir)) {
        let full = root.join(path);
        let bytes = fs::read(&full).map_err(|source| Error::Io { path: full, source })?;
        if file_has_slow_tests(path, &String::from_utf8_lossy(&bytes)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the Rust file `path` with the source `text` has a slow test by name: its file name
/// starts with [`MARKER`], or it holds a `mod` whose name does, or a function whose name does and
/// that carries a test attribute, or a macro invocation such as `proptest! { … }` whose tokens
/// hold a name that does, also in a nested group: what a macro makes of its tokens is not known
/// before it expands. A file that does not parse counts: the slow tests then run more often,
/// never less.
#[must_use]
pub fn file_has_slow_tests(path: &str, text: &str) -> bool {
    let stem = Path::new(path).file_stem().and_then(|stem| stem.to_str());
    if stem.is_some_and(|stem| stem.starts_with(MARKER)) {
        return true;
    }
    let Ok(file) = syn::parse_file(text) else {
        return true;
    };
    let mut finder = SlowFinder { found: false };
    finder.visit_file(&file);
    finder.found
}

/// Looks for a module, a test function or a macro invocation with a name that starts with
/// [`MARKER`].
struct SlowFinder {
    found: bool,
}

impl<'ast> Visit<'ast> for SlowFinder {
    fn visit_item_mod(&mut self, module: &'ast ItemMod) {
        if module.ident.to_string().starts_with(MARKER) {
            self.found = true;
        }
        syn::visit::visit_item_mod(self, module);
    }

    fn visit_item_fn(&mut self, function: &'ast ItemFn) {
        if function.sig.ident.to_string().starts_with(MARKER)
            && function.attrs.iter().any(is_test_attribute)
        {
            self.found = true;
        }
        syn::visit::visit_item_fn(self, function);
    }

    fn visit_macro(&mut self, invocation: &'ast Macro) {
        if tokens_name_slow(invocation.tokens.clone()) {
            self.found = true;
        }
        syn::visit::visit_macro(self, invocation);
    }
}

/// Whether `tokens`, or a group nested in them, hold a name (an identifier, not a literal) that
/// starts with [`MARKER`].
fn tokens_name_slow(tokens: TokenStream) -> bool {
    tokens.into_iter().any(|token| match token {
        TokenTree::Ident(ident) => ident.to_string().starts_with(MARKER),
        TokenTree::Group(group) => tokens_name_slow(group.stream()),
        TokenTree::Punct(_) | TokenTree::Literal(_) => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_a_module_or_a_file_named_slow_is_a_slow_test() {
        for (path, text) in [
            (
                "a.rs",
                "#[test]
fn slow_full_run() {}
",
            ),
            (
                "a.rs",
                "#[tokio::test]
async fn slow_x() {}
",
            ),
            (
                "a.rs",
                "mod slow_runs { #[test] fn a() {} }
",
            ),
            (
                "a.rs",
                "mod slow_runs;
",
            ),
            (
                "crates/m/tests/maps/slow_golden.rs",
                "//! x
",
            ),
            (
                "a.rs",
                "mod a { mod b { #[test] fn slow_c() {} } }
",
            ),
            (
                "a.rs",
                "proptest! { #[test] fn slow_x(a in 0..1u8) {} }
",
            ),
            (
                "a.rs",
                "mod t { fn f() { m!({ [slow_y] }); } }
",
            ),
        ] {
            assert!(file_has_slow_tests(path, text), "{path}: {text}");
        }
    }

    #[test]
    fn a_helper_a_comment_or_a_string_is_not_a_slow_test() {
        for text in [
            "fn slow_alias() -> u8 { 1 }
",
            "// slow_ in a comment
const S: &str = \"slow_\";
",
            "fn f() { println!(\"slow_\"); }
",
        ] {
            assert!(!file_has_slow_tests("a.rs", text), "{text}");
        }
    }

    #[test]
    fn a_file_that_does_not_parse_counts_as_having_slow_tests() {
        assert!(file_has_slow_tests(
            "a.rs", "fn (
"
        ));
    }

    #[test]
    fn the_marker_in_the_folder_of_a_member_marks_its_slow_tests() -> Result<()> {
        let dir = tempfile::tempdir().map_err(|source| Error::Io {
            path: "tempdir".into(),
            source,
        })?;
        let write = |path: &str, text: &str| -> Result<()> {
            let full = dir.path().join(path);
            let parent = full.parent().ok_or_else(|| Error::Missing {
                what: "a parent folder".to_owned(),
            })?;
            fs::create_dir_all(parent).map_err(|source| Error::Io {
                path: parent.to_path_buf(),
                source,
            })?;
            fs::write(&full, text).map_err(|source| Error::Io { path: full, source })
        };
        write(
            "crates/maps/tests/runs.rs",
            "#[test]\nfn slow_full_run() {}\n",
        )?;
        write("crates/maps-cli/src/lib.rs", "//! fast\n")?;
        write("crates/vcs/src/lib.rs", "//! fast\n")?;
        let sources = [
            "crates/maps/tests/runs.rs",
            "crates/maps-cli/src/lib.rs",
            "crates/vcs/src/lib.rs",
        ]
        .map(str::to_owned);
        assert!(has_slow_tests(dir.path(), "crates/maps", &sources)?);
        assert!(!has_slow_tests(dir.path(), "crates/vcs", &sources)?);
        assert!(
            !has_slow_tests(dir.path(), "crates/maps-cli", &sources)?,
            "the folder of a sibling is not the member's"
        );
        assert!(
            has_slow_tests(dir.path(), "", &sources)?,
            "the root has all"
        );
        Ok(())
    }

    #[test]
    fn an_unreadable_source_is_an_error() {
        let sources = ["crates/gone/src/lib.rs".to_owned()];
        let result = has_slow_tests(Path::new("no-such-root"), "crates/gone", &sources);
        assert!(matches!(result, Err(Error::Io { .. })), "{result:?}");
    }
}
