//! `cargo xtask release notes`: the text of a GitHub Release.

use std::io::Write;
use std::path::Path;

use cargo_metadata::semver::Version;

use crate::markdown::sections;
use crate::{Error, Result};

/// The first-start steps for macOS builds, the same as in `docs/release.md` section 7.
pub const MACOS_STEPS: &str = "### macOS: first start

- App: right-click **Theos Editor** › **Open** once, or allow it under System Settings › Privacy & Security.
- CLI: `xattr -d com.apple.quarantine theos theos-mcp` after unpacking.";

/// Whether a heading text names `version` as a whole token: `[0.1.0]`, `0.1.0` or `v0.1.0`,
/// with an optional link and ` - <date>` after it.
fn names_version(heading: &str, version: &str) -> bool {
    heading.split_whitespace().any(|token| {
        let token = token.trim_matches(|c| matches!(c, '[' | ']' | '(' | ')'));
        token.strip_prefix('v').unwrap_or(token) == version
    })
}

/// The release notes of `version`: the body of its changelog section, the macOS steps and a
/// link to the run and the commit that built the release.
///
/// The repository URL is the part of `run_url` before `/actions/`.
///
/// # Errors
///
/// Fails when the changelog has no level-2 section for `version`.
pub fn notes(changelog: &str, version: &Version, run_url: &str, commit: &str) -> Result<String> {
    let wanted = version.to_string();
    let section = sections(changelog, 2)
        .into_iter()
        .find(|section| names_version(&section.heading.text, &wanted))
        .ok_or_else(|| Error::Missing {
            what: format!("a section for version {wanted} in the changelog"),
        })?;
    let body = section.body.trim().replace("\r\n", "\n");
    let repo = run_url.split("/actions/").next().unwrap_or(run_url);
    let run_id = run_url.rsplit('/').next().unwrap_or(run_url);
    Ok(format!(
        "{body}\n\n{MACOS_STEPS}\n\nBuilt by [run {run_id}]({run_url}) from commit \
         [`{commit}`]({repo}/commit/{commit}).\n"
    ))
}

/// Reads `changelog` (relative to `root`) and writes the notes of `version` to `out`.
///
/// # Errors
///
/// Fails when the file cannot be read or has no section for `version`.
pub fn run(
    version: &Version,
    run_url: &str,
    commit: &str,
    changelog: &Path,
    root: &Path,
    out: &mut dyn Write,
) -> Result<()> {
    let path = root.join(changelog);
    let text = std::fs::read_to_string(&path).map_err(|source| Error::Io {
        path: path.clone(),
        source,
    })?;
    let notes = notes(&text, version, run_url, commit)?;
    out.write_all(notes.as_bytes())
        .map_err(|source| Error::Io { path, source })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN: &str = "https://github.com/o/r/actions/runs/42";
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    const CHANGELOG: &str = "# Changelog\n\n## [Unreleased]\n\n### Features\n\n- pending\n\n\
## [0.1.0-rc.1](https://x/compare/v0.0.9...v0.1.0-rc.1) - 2026-12-01\n\n### Features\n\n\
- rc feature\n\n### Fixes\n\n- rc fix\n\n## [0.0.9]\n\n### Features\n\n- old feature\n";

    fn version(text: &str) -> Version {
        Version::parse(text).expect("valid version")
    }

    // AC: CE-08R.3
    #[test]
    fn the_notes_hold_the_section_the_macos_steps_and_the_run() {
        let got = notes(CHANGELOG, &version("0.1.0-rc.1"), RUN, COMMIT).expect("notes");
        assert!(got.contains("### Features\n\n- rc feature"), "{got}");
        assert!(got.contains("### Fixes\n\n- rc fix"), "{got}");
        assert!(
            !got.contains("old feature") && !got.contains("pending"),
            "{got}"
        );
        assert!(got.contains(MACOS_STEPS), "{got}");
        assert!(got.contains(RUN), "{got}");
        assert!(got.contains(&format!(
            "[`{COMMIT}`](https://github.com/o/r/commit/{COMMIT})"
        )));
        assert!(!got.contains("## [0.1.0-rc.1]"), "{got}");
    }

    #[test]
    fn a_version_is_not_a_prefix_of_another() {
        assert!(notes(CHANGELOG, &version("0.1.0"), RUN, COMMIT).is_err());
    }

    #[test]
    fn a_missing_section_fails() {
        let error = notes(CHANGELOG, &version("9.9.9"), RUN, COMMIT).expect_err("missing");
        assert!(error.to_string().contains("9.9.9"), "{error}");
    }

    #[test]
    fn plain_and_v_prefixed_headings_match() {
        let text = "## v1.2.3 - 2026-01-01\n\nbody\n";
        assert!(notes(text, &version("1.2.3"), RUN, COMMIT).is_ok());
        assert!(notes("## 1.2.3\n\nbody\n", &version("1.2.3"), RUN, COMMIT).is_ok());
    }

    // AC: CE-08R.3
    #[test]
    fn the_macos_steps_are_those_of_release_md() {
        let doc = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/release.md"),
        )
        .expect("docs/release.md");
        let doc = doc.split_whitespace().collect::<Vec<_>>().join(" ");
        for bullet in MACOS_STEPS.lines().filter(|line| line.starts_with("- ")) {
            let bullet = bullet.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(doc.contains(&bullet), "missing: {bullet}");
        }
    }
}
