//! `cargo xtask release plan`: what a release run does, decided from the tag and the workspace.

use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;

use cargo_metadata::semver::Version;
use serde_json::json;

use crate::github_output::{append_output, not_set};
use crate::platforms;
use crate::process::cargo_metadata;
use crate::{Error, Result};

/// The package that is not part of a release: the tooling.
const TOOLING_PACKAGE: &str = "xtask";

/// What a release run does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The version every crate carries and the release gets.
    pub version: Version,
    /// Whether the release is a GitHub pre-release (`-rc.N`).
    pub prerelease: bool,
    /// Whether the run publishes a release (false on a dry run).
    pub publish: bool,
}

fn parse_error(what: &str, message: String) -> Error {
    Error::Parse {
        what: what.to_owned(),
        message,
    }
}

/// Whether `pre` is `rc.N` with N a positive integer.
fn is_release_candidate(pre: &str) -> bool {
    pre.strip_prefix("rc.").is_some_and(|n| {
        n.bytes().all(|b| b.is_ascii_digit()) && n.parse::<u64>().is_ok_and(|n| n > 0)
    })
}

/// The pre-release flag of `version`: set exactly when it has a pre-release part, which must be
/// `rc.N`.
fn prerelease_of(what: &str, version: &Version) -> Result<bool> {
    let prerelease = !version.pre.is_empty();
    if prerelease && !is_release_candidate(version.pre.as_str()) {
        return Err(parse_error(
            what,
            format!(
                "the pre-release part `{}` must be `rc.N` with N a positive integer",
                version.pre
            ),
        ));
    }
    Ok(prerelease)
}

/// The plan for `tag` (or a dry run without one) over the `(name, version)` of every package.
///
/// # Errors
///
/// Fails when the tag is not `v` plus a `SemVer` version whose pre-release part, if any, is
/// `rc.N`; when a package has another version than the tag; and on a dry run when the packages
/// disagree.
pub fn plan(tag: Option<&str>, workspace: &[(String, Version)]) -> Result<Plan> {
    let Some(tag) = tag else {
        let (first_name, first) = workspace.first().ok_or_else(|| Error::Missing {
            what: "a package in the workspace".to_owned(),
        })?;
        if let Some((name, other)) = workspace.iter().find(|(_, version)| version != first) {
            return Err(parse_error(
                "the workspace versions",
                format!("`{name}` is {other}, but `{first_name}` is {first}"),
            ));
        }
        return Ok(Plan {
            version: first.clone(),
            prerelease: prerelease_of("the workspace version", first)?,
            publish: false,
        });
    };
    let what = format!("tag `{tag}`");
    let text = tag
        .strip_prefix('v')
        .ok_or_else(|| parse_error(&what, "it must start with `v`".to_owned()))?;
    let version = Version::parse(text).map_err(|error| parse_error(&what, error.to_string()))?;
    let prerelease = prerelease_of(&what, &version)?;
    if let Some((name, other)) = workspace.iter().find(|(_, v)| *v != version) {
        return Err(parse_error(
            &what,
            format!("package `{name}` is {other}, but the tag says {version}"),
        ));
    }
    Ok(Plan {
        version,
        prerelease,
        publish: true,
    })
}

/// The release tag of a GitHub Actions run: only a `push` of a tag releases.
#[must_use]
pub fn tag_from_env(event: &str, ref_type: &str, ref_name: &str) -> Option<String> {
    (event == "push" && ref_type == "tag").then(|| ref_name.to_owned())
}

/// The name and version of every package of the workspace at `root` except `xtask`, read with
/// `cargo metadata`.
///
/// # Errors
///
/// Fails when `cargo metadata` does.
pub fn workspace_versions(root: &Path) -> Result<Vec<(String, Version)>> {
    let metadata = cargo_metadata(root, true, true, false)?;
    Ok(metadata
        .workspace_packages()
        .into_iter()
        .filter(|package| package.name.as_str() != TOOLING_PACKAGE)
        .map(|package| (package.name.to_string(), package.version.clone()))
        .collect())
}

/// Runs the step: reads the tag and the workspace, writes the plan as step outputs and as JSON.
///
/// # Errors
///
/// Fails when the plan does, when GitHub Actions gave no output file, or on a write error.
pub fn run(
    tag: Option<&str>,
    root: &Path,
    output_file: Option<&OsStr>,
    out: &mut dyn Write,
) -> Result<()> {
    if std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true") && output_file.is_none() {
        return Err(not_set());
    }
    let env_tag = match (
        std::env::var("GITHUB_EVENT_NAME"),
        std::env::var("GITHUB_REF_TYPE"),
        std::env::var("GITHUB_REF_NAME"),
    ) {
        (Ok(event), Ok(ref_type), Ok(name)) => tag_from_env(&event, &ref_type, &name),
        _ => None,
    };
    let tag = tag.map(str::to_owned).or(env_tag);
    let plan = plan(tag.as_deref(), &workspace_versions(root)?)?;
    let matrix = platforms::all();
    let matrix_json = serde_json::to_string(&matrix)
        .map_err(|error| parse_error("the platform matrix", error.to_string()))?;
    let version = plan.version.to_string();
    if let Some(file) = output_file {
        let file = Path::new(file);
        append_output(file, &format!("version={version}"))?;
        append_output(file, &format!("prerelease={}", plan.prerelease))?;
        append_output(file, &format!("publish={}", plan.publish))?;
        append_output(file, &format!("matrix={matrix_json}"))?;
    }
    let summary = json!({
        "version": version,
        "prerelease": plan.prerelease,
        "publish": plan.publish,
        "matrix": matrix,
    });
    writeln!(out, "{summary}").map_err(|source| Error::Io {
        path: "stdout".into(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws(version: &str) -> Vec<(String, Version)> {
        let v = Version::parse(version).expect("test version");
        vec![("theos".to_owned(), v.clone()), ("theos-mcp".to_owned(), v)]
    }

    // AC: CE-08R.4
    #[test]
    fn an_rc_tag_is_a_prerelease() {
        for (tag, version, pre) in [
            ("v0.1.0-rc.1", "0.1.0-rc.1", true),
            ("v0.1.0", "0.1.0", false),
            ("v1.2.3", "1.2.3", false),
        ] {
            let got = plan(Some(tag), &ws(version)).expect(tag);
            assert_eq!(got.prerelease, pre, "{tag}");
            assert!(got.publish, "{tag}");
            assert_eq!(got.version.to_string(), version);
        }
    }

    // AC: CE-08R.4
    #[test]
    fn a_dry_run_of_an_rc_workspace_is_a_prerelease() {
        let got = plan(None, &ws("0.1.0-rc.1")).expect("dry run");
        assert!(got.prerelease);
        assert!(!got.publish);
    }

    // AC: CE-08R.4
    #[test]
    fn a_dry_run_of_another_prerelease_fails() {
        let error = plan(None, &ws("0.1.0-beta.1")).expect_err("beta");
        assert!(error.to_string().contains("rc.N"), "{error}");
    }

    // AC: CE-08R.4
    #[test]
    fn other_prerelease_parts_fail() {
        for tag in ["v0.1.0-beta.1", "v0.1.0-rc", "v0.1.0-rc.0", "v0.1.0-rc.1.2"] {
            let version = tag.trim_start_matches('v');
            let error = plan(Some(tag), &ws(version)).expect_err(tag);
            assert!(error.to_string().contains(tag), "{error}");
        }
    }

    // AC: CE-08R.2
    #[test]
    fn a_tag_must_match_every_crate() {
        let error = plan(Some("v0.1.1"), &ws("0.1.0")).expect_err("mismatch");
        let text = error.to_string();
        assert!(text.contains("theos") && text.contains("0.1.0"), "{text}");
        assert!(plan(Some("v1.0"), &ws("1.0.0")).is_err());
        assert!(plan(Some("0.1.0"), &ws("0.1.0")).is_err());
    }

    // AC: CE-08R.2
    #[test]
    fn the_real_workspace_shares_one_version() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("repo root");
        let packages = workspace_versions(root).expect("metadata");
        assert!(packages.iter().all(|(name, _)| name != "xtask"));
        let crates = std::fs::read_dir(root.join("crates"))
            .expect("crates")
            .filter_map(std::result::Result::ok)
            .filter(|entry| entry.path().join("Cargo.toml").is_file())
            .count();
        assert!(crates > 0);
        assert_eq!(packages.len(), crates);
        plan(None, &packages).expect("one version");
    }

    #[test]
    fn a_dry_run_publishes_nothing() {
        let got = plan(None, &ws("0.1.0")).expect("plan");
        assert!(!got.publish);
        assert_eq!(got.version.to_string(), "0.1.0");
        let mut mixed = ws("0.1.0");
        mixed[1].1 = Version::new(0, 2, 0);
        assert!(plan(None, &mixed).is_err());
    }

    #[test]
    fn the_event_decides_the_tag() {
        assert_eq!(
            tag_from_env("push", "tag", "v1.0.0").as_deref(),
            Some("v1.0.0")
        );
        assert_eq!(tag_from_env("workflow_dispatch", "tag", "v1.0.0"), None);
        assert_eq!(tag_from_env("pull_request", "branch", "x"), None);
        assert_eq!(tag_from_env("push", "branch", "main"), None);
    }
}
