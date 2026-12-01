//! The build graph of the members with slow tests, read from cargo's resolved graph
//! (`cargo metadata`), so that two checkouts of the same dependencies give the same sets.
//!
//! The slow tests are built with `-p` for the members that have them, but cargo resolves
//! features over the whole workspace, so it turns on in every shared dependency the
//! features any member asks for, also a member without slow tests (a superset of what the `-p`
//! build links), and an optional dependency such a feature turns on is linked too. `resolve` of
//! `cargo metadata` is that workspace resolution: the
//! features of each node are the ones the workspace unifies, and an optional dependency is an
//! edge only when a feature turned it on. The set compared for a member is every package reached
//! from it over those edges ([`closure`]).
//!
//! The limit: features are compared as cargo metadata reports them, one union per package over
//! host, build-dependencies and all targets, so a feature that moves between those units without
//! changing the union is not seen; and a path package outside the workspace is compared by name,
//! version and features only, its files are not watched. The slow tests on the push to `main`
//! catch both.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::Path;

use cargo_metadata::camino::Utf8Path;
use cargo_metadata::{Metadata, Node, Package, PackageId};

use crate::Result;
use crate::process::cargo_metadata;

/// One package of a member's build graph, as compared between the two sides.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Entry {
    /// The package's name.
    pub name: String,
    /// Its version.
    pub version: String,
    /// Where it comes from: the source cargo names for a registry or git package; for a path
    /// package its folder relative to the workspace root with `/`, or absolute outside the root.
    pub source: String,
    /// The features cargo turns on in it for the workspace build, sorted.
    pub features: Vec<String>,
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} v{} ({})", self.name, self.version, self.source)?;
        if !self.features.is_empty() {
            write!(f, " with features {}", self.features.join(","))?;
        }
        Ok(())
    }
}

/// The build graph of each package in `packages`, read once from `cargo metadata` at `root`:
/// `None` for a package the metadata does not have.
///
/// # Errors
///
/// Fails when cargo cannot be started ([`crate::Error::Command`]), fails or writes something
/// else than the metadata.
pub fn read(root: &Path, packages: &[&str]) -> Result<BTreeMap<String, Option<BTreeSet<Entry>>>> {
    let metadata = cargo_metadata(root, false, true, false)?;
    Ok(packages
        .iter()
        .map(|package| ((*package).to_owned(), closure(&metadata, package)))
        .collect())
}

/// Every package reached from the workspace member `package` over the resolved graph, itself
/// included; `None` when no member has that name or the metadata has no resolved graph.
#[must_use]
pub fn closure(metadata: &Metadata, package: &str) -> Option<BTreeSet<Entry>> {
    let resolve = metadata.resolve.as_ref()?;
    let packages: HashMap<&PackageId, &Package> =
        metadata.packages.iter().map(|pkg| (&pkg.id, pkg)).collect();
    let nodes: HashMap<&PackageId, &Node> =
        resolve.nodes.iter().map(|node| (&node.id, node)).collect();
    let start = metadata.workspace_members.iter().find(|id| {
        packages
            .get(id)
            .is_some_and(|pkg| pkg.name.as_ref() == package)
    })?;
    let mut seen = BTreeSet::new();
    let mut pending = vec![start];
    let mut entries = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        let node = nodes.get(id).copied();
        entries.insert(entry(
            id,
            packages.get(id).copied(),
            node,
            &metadata.workspace_root,
        ));
        pending.extend(
            node.into_iter()
                .flat_map(|node| node.deps.iter().map(|dep| &dep.pkg)),
        );
    }
    Some(entries)
}

/// The entry of the package `id`. Metadata that names a package without describing it gets the
/// opaque id as its name: it holds an absolute path for a path package, so it differs between the
/// two checkouts and the slow tests run (in doubt, they run).
fn entry(id: &PackageId, package: Option<&Package>, node: Option<&Node>, root: &Utf8Path) -> Entry {
    let mut features: Vec<String> = node
        .map(|node| node.features.iter().map(ToString::to_string).collect())
        .unwrap_or_default();
    features.sort();
    let Some(package) = package else {
        return Entry {
            name: id.repr.clone(),
            version: String::new(),
            source: String::new(),
            features,
        };
    };
    Entry {
        name: package.name.to_string(),
        version: package.version.to_string(),
        source: source(package, root),
        features,
    }
}

/// The source of `package`: cargo's for a registry or git package, else the folder of its
/// manifest relative to `root` with `/`, or absolute when it lies outside `root`.
fn source(package: &Package, root: &Utf8Path) -> String {
    if let Some(source) = &package.source {
        return source.repr.clone();
    }
    let folder = package
        .manifest_path
        .parent()
        .unwrap_or(&package.manifest_path);
    match folder.strip_prefix(root) {
        Ok(relative) => relative
            .components()
            .map(|part| part.as_str())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => folder.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cargo_metadata::MetadataCommand;

    /// A minimal metadata of a workspace at `/ws`: the member `maps` depends on the member
    /// `format`, which depends on `serde_json` from crates.io and on `helper`, a path package
    /// outside the root that is an optional dependency a feature turned on. `tauri` is in the
    /// workspace but not reached from `maps`.
    const METADATA: &str = r#"{
      "packages": [
        {"name": "maps", "version": "0.1.0", "id": "path+file:///ws/crates/maps#0.1.0",
         "source": null, "dependencies": [], "targets": [], "features": {},
         "manifest_path": "/ws/crates/maps/Cargo.toml"},
        {"name": "format", "version": "0.1.0", "id": "path+file:///ws/crates/format#0.1.0",
         "source": null, "dependencies": [], "targets": [], "features": {},
         "manifest_path": "/ws/crates/format/Cargo.toml"},
        {"name": "helper", "version": "0.2.0", "id": "path+file:///vendor/helper#0.2.0",
         "source": null, "dependencies": [], "targets": [], "features": {},
         "manifest_path": "/vendor/helper/Cargo.toml"},
        {"name": "serde_json", "version": "1.0.0",
         "id": "registry+https://github.com/rust-lang/crates.io-index#serde_json@1.0.0",
         "source": "registry+https://github.com/rust-lang/crates.io-index",
         "dependencies": [], "targets": [], "features": {},
         "manifest_path": "/registry/serde_json-1.0.0/Cargo.toml"},
        {"name": "devtool", "version": "3.0.0", "id": "path+file:///ws/crates/devtool#3.0.0",
         "source": null, "dependencies": [], "targets": [], "features": {},
         "manifest_path": "/ws/crates/devtool/Cargo.toml"},
        {"name": "buildtool", "version": "3.1.0", "id": "path+file:///ws/crates/buildtool#3.1.0",
         "source": null, "dependencies": [], "targets": [], "features": {},
         "manifest_path": "/ws/crates/buildtool/Cargo.toml"},
        {"name": "wintool", "version": "3.2.0", "id": "path+file:///ws/crates/wintool#3.2.0",
         "source": null, "dependencies": [], "targets": [], "features": {},
         "manifest_path": "/ws/crates/wintool/Cargo.toml"},
        {"name": "tauri", "version": "2.0.0", "id": "path+file:///ws/crates/tauri#2.0.0",
         "source": null, "dependencies": [], "targets": [], "features": {},
         "manifest_path": "/ws/crates/tauri/Cargo.toml"}
      ],
      "workspace_members": [
        "path+file:///ws/crates/maps#0.1.0",
        "path+file:///ws/crates/format#0.1.0",
        "path+file:///ws/crates/tauri#2.0.0"
      ],
      "resolve": {
        "nodes": [
          {"id": "path+file:///ws/crates/maps#0.1.0",
           "dependencies": ["path+file:///ws/crates/format#0.1.0"],
           "deps": [
             {"name": "format", "pkg": "path+file:///ws/crates/format#0.1.0",
              "dep_kinds": [{"kind": null, "target": null}]},
             {"name": "devtool", "pkg": "path+file:///ws/crates/devtool#3.0.0",
              "dep_kinds": [{"kind": "dev", "target": null}]},
             {"name": "buildtool", "pkg": "path+file:///ws/crates/buildtool#3.1.0",
              "dep_kinds": [{"kind": "build", "target": null}]},
             {"name": "wintool", "pkg": "path+file:///ws/crates/wintool#3.2.0",
              "dep_kinds": [{"kind": null, "target": "cfg(windows)"}]}
           ],
           "features": []},
          {"id": "path+file:///ws/crates/devtool#3.0.0", "dependencies": [], "deps": [],
           "features": []},
          {"id": "path+file:///ws/crates/buildtool#3.1.0", "dependencies": [], "deps": [],
           "features": []},
          {"id": "path+file:///ws/crates/wintool#3.2.0", "dependencies": [], "deps": [],
           "features": []},
          {"id": "path+file:///ws/crates/format#0.1.0",
           "dependencies": [],
           "deps": [
             {"name": "serde_json",
              "pkg": "registry+https://github.com/rust-lang/crates.io-index#serde_json@1.0.0"},
             {"name": "helper", "pkg": "path+file:///vendor/helper#0.2.0"}
           ],
           "features": ["big"]},
          {"id": "path+file:///vendor/helper#0.2.0", "dependencies": [], "deps": [],
           "features": []},
          {"id": "registry+https://github.com/rust-lang/crates.io-index#serde_json@1.0.0",
           "dependencies": [], "deps": [], "features": ["std", "raw_value", "default"]},
          {"id": "path+file:///ws/crates/tauri#2.0.0", "dependencies": [],
           "deps": [{"name": "maps", "pkg": "path+file:///ws/crates/maps#0.1.0"}],
           "features": []}
        ],
        "root": null
      },
      "workspace_root": "/ws",
      "target_directory": "/ws/target",
      "version": 1
    }"#;

    fn metadata() -> Metadata {
        MetadataCommand::parse(METADATA).unwrap_or_else(|error| panic!("{error}"))
    }

    fn entries(package: &str) -> Vec<String> {
        closure(&metadata(), package)
            .unwrap_or_default()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn the_closure_reaches_every_dependency_and_nothing_else() {
        assert_eq!(
            entries("maps"),
            [
                "buildtool v3.1.0 (crates/buildtool)",
                "devtool v3.0.0 (crates/devtool)",
                "format v0.1.0 (crates/format) with features big",
                "helper v0.2.0 (/vendor/helper)",
                "maps v0.1.0 (crates/maps)",
                "serde_json v1.0.0 (registry+https://github.com/rust-lang/crates.io-index) \
                 with features default,raw_value,std",
                "wintool v3.2.0 (crates/wintool)",
            ],
            "the optional `helper` is an edge of `format`; dev, build and `cfg(windows)` edges              count too; `tauri` depends on `maps`, not back"
        );
    }

    #[test]
    fn a_path_package_inside_the_root_is_relative_and_outside_absolute() {
        let found = closure(&metadata(), "format").unwrap_or_default();
        let sources: Vec<&str> = found.iter().map(|entry| entry.source.as_str()).collect();
        assert!(sources.contains(&"crates/format"), "{sources:?}");
        assert!(sources.contains(&"/vendor/helper"), "{sources:?}");
    }

    #[test]
    fn the_features_are_sorted() {
        let found = closure(&metadata(), "format").unwrap_or_default();
        let serde = found.iter().find(|entry| entry.name == "serde_json");
        assert_eq!(
            serde.map(|entry| entry.features.clone()),
            Some(vec![
                "default".to_owned(),
                "raw_value".to_owned(),
                "std".to_owned()
            ])
        );
    }

    #[test]
    fn a_package_that_is_no_member_has_no_graph() {
        assert_eq!(closure(&metadata(), "no-such-package"), None);
        assert_eq!(closure(&metadata(), "serde_json"), None, "not a member");
    }

    #[test]
    fn a_reached_package_the_metadata_does_not_describe_keeps_its_id() {
        let text = METADATA.replace(
            r#"{"name": "helper", "version": "0.2.0", "id": "path+file:///vendor/helper#0.2.0",
         "source": null, "dependencies": [], "targets": [], "features": {},
         "manifest_path": "/vendor/helper/Cargo.toml"},"#,
            "",
        );
        assert_ne!(text, METADATA);
        let metadata = MetadataCommand::parse(text).unwrap_or_else(|error| panic!("{error}"));
        let found = closure(&metadata, "format").unwrap_or_default();
        assert!(
            found
                .iter()
                .any(|entry| entry.name == "path+file:///vendor/helper#0.2.0"),
            "{found:?}"
        );
    }

    #[test]
    fn the_graph_of_this_workspace_names_its_dependencies() -> crate::Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let graphs = read(&root, &["xtask", "no-such-package-here"])?;
        let xtask = graphs.get("xtask").cloned().flatten().unwrap_or_default();
        assert!(xtask.iter().any(|entry| entry.name == "syn"), "{xtask:?}");
        assert!(
            xtask
                .iter()
                .any(|entry| entry.name == "xtask" && entry.source == "xtask"),
            "the member's folder is relative: {xtask:?}"
        );
        assert_eq!(graphs.get("no-such-package-here"), Some(&None));
        Ok(())
    }
}
