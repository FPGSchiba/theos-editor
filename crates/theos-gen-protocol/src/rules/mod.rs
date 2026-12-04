//! The rules of the generator protocol as pure functions: what a `describe` answer, a request's
//! inputs, a manifest and an output folder must satisfy (`docs/generators.md` §3).
//!
//! A new manifest rule is one module function plus one line in [`MANIFEST_RULES`].

mod describe;
mod inputs;
mod manifest;
mod out_dir;
pub(crate) mod path;

#[cfg(test)]
mod fixtures;

use std::path::Path;

use crate::{Description, Manifest, Request};

pub use describe::describe;
pub use inputs::inputs;
pub(crate) use manifest::linked_component;
pub use out_dir::out_dir;

/// The longest string a result value may be, in characters.
pub const RESULT_TEXT_MAX: usize = 200;

/// One broken rule: its id and what exactly is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// The rule id, for example `manifest.result-key`.
    pub rule: &'static str,
    /// What is wrong, naming the key, path or value.
    pub detail: String,
}

impl Violation {
    pub(crate) fn new(rule: &'static str, detail: impl Into<String>) -> Self {
        Self {
            rule,
            detail: detail.into(),
        }
    }
}

/// A manifest rule: the manifest, the generator's description, the request and the output folder.
pub type ManifestRule = fn(&Manifest, &Description, &Request, &Path) -> Vec<Violation>;

/// Every manifest rule, in the order their violations are reported.
pub const MANIFEST_RULES: &[ManifestRule] = &[
    manifest::generator,
    manifest::echo,
    manifest::output_paths,
    manifest::result_keys,
    manifest::result_values,
    manifest::constraints,
    manifest::frame,
    manifest::levels,
];

/// Applies every manifest rule and collects the violations.
#[must_use]
pub fn manifest(m: &Manifest, d: &Description, req: &Request, out: &Path) -> Vec<Violation> {
    MANIFEST_RULES
        .iter()
        .flat_map(|rule| rule(m, d, req, out))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    #[test]
    // AC: CE-29.5
    fn the_protocol_examples_pass_every_rule() {
        let dir = tempfile::tempdir().unwrap();
        let (d, req, m) = example();
        write_outputs(&m, dir.path());
        assert_eq!(describe(&d), vec![]);
        assert_eq!(inputs(&d.recipes[0], &req.inputs).unwrap(), req.inputs);
        assert_eq!(manifest(&m, &d, &req, dir.path()), vec![]);
        std::fs::write(dir.path().join("manifest.json"), "{}").unwrap();
        assert_eq!(out_dir(&m, "manifest.json", dir.path()), vec![]);
    }
}
