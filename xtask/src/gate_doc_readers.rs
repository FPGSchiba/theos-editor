//! Who reads a gate document. Under the `GateDocs` scope a change to `docs/gate.md` or the umbrella
//! spec runs only the tests of the gate package, which is safe only while no other workspace member
//! reads those documents. This module finds the members that do, so a test can fail when one
//! starts to.
//!
//! A `.rs` file reads a gate document when an include macro resolves to it ([`includes_of`]) or
//! when a string literal ends with its path (`root.join("docs/gate.md")`) or is its file name,
//! alone or after a `/` (`root.join("docs").join("gate.md")`), read with `syn`. Comments are not
//! literals and never count; the value of a doc attribute is one, which only fails safe.

use std::fs;
use std::path::Path;

use syn::LitStr;
use syn::visit::Visit;

use crate::checks::cargo_cmds::GATE_PACKAGE;
use crate::checks::slow::includes::includes_of;
use crate::checks::slow::{inside, members, rust_sources};
use crate::code_paths::CodePaths;
use crate::{Error, Result};

/// A `.rs` file of a member that reads a gate document.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reader {
    /// The file, relative to the workspace root with `/`.
    pub file: String,
    /// The gate document it reads, as listed in `gate/code-paths.toml`.
    pub doc: String,
}

/// The gate documents the Rust file `path` with the source `text` reads. A file that does not
/// parse reads none.
#[must_use]
pub fn readers_in(path: &str, text: &str, gate_docs: &CodePaths) -> Vec<String> {
    let Ok(file) = syn::parse_file(text) else {
        return Vec::new();
    };
    let mut finder = LiteralFinder { found: Vec::new() };
    finder.visit_file(&file);
    let included = includes_of(path, text);
    let mut docs: Vec<String> = Vec::new();
    for doc in gate_docs.gate_docs() {
        let by_literal = finder.found.iter().any(|value| names_doc(value, doc));
        if (by_literal || included.contains(doc)) && !docs.contains(doc) {
            docs.push(doc.clone());
        }
    }
    docs
}

/// Whether `value`, with `\` read as `/`, is `doc` or its file name, or ends with either after a
/// `/`.
fn names_doc(value: &str, doc: &str) -> bool {
    let value = value.replace('\\', "/");
    let name = doc.rsplit('/').next().unwrap_or(doc);
    [doc, name].into_iter().any(|tail| {
        value == tail
            || value
                .strip_suffix(tail)
                .is_some_and(|rest| rest.ends_with('/'))
    })
}

/// Collects the values of the string literals of a file.
struct LiteralFinder {
    found: Vec<String>,
}

impl<'ast> Visit<'ast> for LiteralFinder {
    fn visit_lit_str(&mut self, literal: &'ast LitStr) {
        self.found.push(literal.value());
    }

    fn visit_macro(&mut self, invocation: &'ast syn::Macro) {
        // Literals inside a macro call (`include_str!`, `join` in `format!`) are tokens, not nodes.
        collect_tokens(invocation.tokens.clone(), &mut self.found);
        syn::visit::visit_macro(self, invocation);
    }
}

/// The values of the string literals among `tokens`, also in nested groups.
fn collect_tokens(tokens: proc_macro2::TokenStream, found: &mut Vec<String>) {
    for token in tokens {
        match token {
            proc_macro2::TokenTree::Group(group) => collect_tokens(group.stream(), found),
            proc_macro2::TokenTree::Literal(literal) => {
                if let Ok(value) = syn::parse_str::<LitStr>(&literal.to_string()) {
                    found.push(value.value());
                }
            }
            proc_macro2::TokenTree::Ident(_) | proc_macro2::TokenTree::Punct(_) => {}
        }
    }
}

/// The gate documents read by the `.rs` files of every workspace member except [`GATE_PACKAGE`].
///
/// # Errors
///
/// Fails when the members or files cannot be listed or one cannot be read.
pub fn readers(root: &Path, paths: &CodePaths) -> Result<Vec<Reader>> {
    let members = members(root)?;
    let dirs: Vec<&str> = members
        .iter()
        .filter(|member| member.package != GATE_PACKAGE)
        .map(|member| member.dir.as_str())
        .collect();
    let mut found = Vec::new();
    for path in rust_sources(root)?
        .into_iter()
        .filter(|path| dirs.iter().any(|dir| inside(path, dir)))
    {
        let full = root.join(&path);
        let bytes = fs::read(&full).map_err(|source| Error::Io { path: full, source })?;
        for doc in readers_in(&path, &String::from_utf8_lossy(&bytes), paths) {
            found.push(Reader {
                file: path.clone(),
                doc,
            });
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> Result<CodePaths> {
        CodePaths::parse(
            "non_code = []\nalways_code = []\ngate_docs = [\"docs/specs/00-umbrella.md\", \"docs/gate.md\"]\n",
        )
    }

    #[test]
    fn an_include_of_a_gate_document_is_a_read() -> Result<()> {
        let text = "const G: &str = include_str!(\"../../../docs/gate.md\");\n";
        assert_eq!(
            readers_in("crates/a/src/lib.rs", text, &paths()?),
            ["docs/gate.md"]
        );
        Ok(())
    }

    #[test]
    fn a_literal_that_ends_with_a_gate_document_path_is_a_read() -> Result<()> {
        let text = "fn f(root: &Path) { let _ = std::fs::read_to_string(root.join(\"docs/specs/00-umbrella.md\")); }\n";
        assert_eq!(
            readers_in("crates/a/src/lib.rs", text, &paths()?),
            ["docs/specs/00-umbrella.md"]
        );
        let text = "const P: &str = \"..\\\\docs\\\\gate.md\";\n";
        assert_eq!(readers_in("a.rs", text, &paths()?), ["docs/gate.md"]);
        Ok(())
    }

    #[test]
    fn a_literal_that_is_a_gate_document_file_name_is_a_read() -> Result<()> {
        for (text, doc) in [
            ("const P: &str = \"gate.md\";\n", "docs/gate.md"),
            (
                "fn f(r: &Path) { let _ = r.join(\"docs\").join(\"gate.md\"); }\n",
                "docs/gate.md",
            ),
            (
                "fn f(r: &Path) { let _ = r.join(\"docs/specs\").join(\"00-umbrella.md\"); }\n",
                "docs/specs/00-umbrella.md",
            ),
            (
                "const P: &str = \"specs\\\\00-umbrella.md\";\n",
                "docs/specs/00-umbrella.md",
            ),
        ] {
            assert_eq!(readers_in("a.rs", text, &paths()?), [doc], "{text}");
        }
        Ok(())
    }

    #[test]
    fn a_literal_inside_macro_tokens_is_a_read() -> Result<()> {
        for text in [
            "const G: &str = concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../docs/gate.md\");
",
            "fn f() { let _ = format!(\"{}\", g(\"docs/gate.md\")); }
",
        ] {
            assert_eq!(
                readers_in("a.rs", text, &paths()?),
                ["docs/gate.md"],
                "{text}"
            );
        }
        Ok(())
    }

    #[test]
    fn an_include_is_found_by_resolving_it_against_its_file() -> Result<()> {
        let text = "const G: &str = include_str!(\"gate.md\");
";
        assert_eq!(readers_in("docs/x.rs", text, &paths()?), ["docs/gate.md"]);
        // The literal alone is a read now, so the resolution is checked on its own.
        assert!(includes_of("docs/x.rs", text).contains(&"docs/gate.md".to_string()));
        let other = includes_of("other/x.rs", text);
        assert!(!other.contains(&"docs/gate.md".to_string()), "{other:?}");
        Ok(())
    }

    #[test]
    fn other_documents_comments_and_unparsable_files_are_no_read() -> Result<()> {
        let paths = paths()?;
        for text in [
            "const P: &str = \"docs/status.md\";\n",
            "const P: &str = \"agate.md\";\n",
            "const P: &str = \"gate.mdx\";\n",
            "// docs/gate.md\nfn f() {}\n",
            "fn (\"docs/gate.md\"\n",
        ] {
            assert!(readers_in("a.rs", text, &paths).is_empty(), "{text}");
        }
        Ok(())
    }
}
