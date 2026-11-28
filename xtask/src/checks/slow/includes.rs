//! The files a member compiles in from elsewhere: the literal path of an `include_bytes!`,
//! `include_str!` or `include!` and the `#[path = "…"]` of a `mod` item, found with `syn`.
//!
//! A change to such a file changes the member's bytes without touching its folder (a crate that
//! embeds `../../design/fonts/a.woff2`), so rule 1 of [`super::needed_by`] watches each one. An
//! argument that is not one literal (`concat!(env!("OUT_DIR"), …)`) is ignored: its file is not
//! known before the macro expands.

use std::path::Path;

use syn::visit::Visit;
use syn::{Expr, ExprLit, ItemMod, Lit, LitStr, Macro, Meta};

/// The macros that read a file named by their literal argument.
const INCLUDE_MACROS: [&str; 3] = ["include_bytes", "include_str", "include"];

/// The files that the Rust file `path` with the source `text` includes by literal path, as paths
/// relative to the workspace root with `/`. `path` is relative to the root with `/` too.
///
/// A path resolves against the folder of the file that holds it, as rustc does, and is cleaned of
/// `.` and `..` without touching the file system. One that leaves the workspace root, or is
/// absolute, is left out, as is a file that does not parse.
#[must_use]
pub fn includes_of(path: &str, text: &str) -> Vec<String> {
    let Ok(file) = syn::parse_file(text) else {
        return Vec::new();
    };
    let mut finder = IncludeFinder { found: Vec::new() };
    finder.visit_file(&file);
    let dir = Path::new(path)
        .parent()
        .map(|dir| dir.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    finder
        .found
        .iter()
        .filter_map(|relative| resolve(&dir, relative))
        .collect()
}

/// `relative` against the folder `dir`, cleaned lexically; `None` when it is absolute or leaves
/// the root.
fn resolve(dir: &str, relative: &str) -> Option<String> {
    let relative = relative.replace('\\', "/");
    if relative.starts_with('/') || relative.contains(':') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in dir.split('/').chain(relative.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// Collects the literal paths of the include macros and of `#[path]` on `mod` items.
struct IncludeFinder {
    found: Vec<String>,
}

impl<'ast> Visit<'ast> for IncludeFinder {
    fn visit_macro(&mut self, invocation: &'ast Macro) {
        let is_include = invocation
            .path
            .segments
            .last()
            .is_some_and(|segment| INCLUDE_MACROS.iter().any(|name| segment.ident == name));
        if is_include && let Ok(literal) = syn::parse2::<LitStr>(invocation.tokens.clone()) {
            self.found.push(literal.value());
        }
        syn::visit::visit_macro(self, invocation);
    }

    fn visit_item_mod(&mut self, module: &'ast ItemMod) {
        if module.content.is_none() {
            for attribute in &module.attrs {
                if let Meta::NameValue(pair) = &attribute.meta
                    && pair.path.is_ident("path")
                    && let Expr::Lit(ExprLit {
                        lit: Lit::Str(literal),
                        ..
                    }) = &pair.value
                {
                    self.found.push(literal.value());
                }
            }
        }
        syn::visit::visit_item_mod(self, module);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_include_resolves_against_the_folder_of_its_file() {
        let text = "const F: &[u8] = include_bytes!(\"../../design/fonts/a.woff2\");\n";
        assert_eq!(
            includes_of("crates/m/src/render/fonts.rs", text),
            ["crates/m/design/fonts/a.woff2"]
        );
        let text = "const F: &[u8] = include_bytes!(\"../../../../design/fonts/a.woff2\");\n";
        assert_eq!(
            includes_of("crates/m/src/render/fonts.rs", text),
            ["design/fonts/a.woff2"]
        );
    }

    #[test]
    fn the_three_include_macros_count_also_in_a_nested_path() {
        let text = "fn f() { let _ = (std::include_str!(\"./a.txt\"), include!(\"b.rs\")); }\n";
        assert_eq!(includes_of("c/lib.rs", text), ["c/a.txt", "c/b.rs"]);
    }

    #[test]
    fn a_path_attribute_on_a_module_counts() {
        let text = "#[path = \"x/y.rs\"]\nmod z;\n";
        assert_eq!(
            includes_of("crates/m/src/lib.rs", text),
            ["crates/m/src/x/y.rs"]
        );
        let inline = includes_of("a.rs", "#[path = \"x.rs\"]\nmod z { }\n");
        assert!(
            inline.is_empty(),
            "an inline module has no file: {inline:?}"
        );
    }

    #[test]
    fn a_non_literal_an_absolute_path_or_one_outside_the_root_is_ignored() {
        for text in [
            "const F: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/a.rs\"));\n",
            "const F: &str = include_str!(\"/etc/a\");\n",
            "const F: &str = include_str!(\"../../../a\");\n",
            "const F: &str = other!(\"a.txt\");\n",
            "fn (\n",
        ] {
            assert!(includes_of("m/src/lib.rs", text).is_empty(), "{text}");
        }
    }
}
