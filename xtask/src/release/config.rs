//! The release configuration of the repository: the pins of the release tools in
//! `gate/tools.toml [release]`, and the tests that read the real `release-plz.toml`, `cliff.toml`,
//! the crate manifests and the workflows that install the tools (P49 spec §5.2, §5.3, §5.6).

use std::collections::BTreeMap;
use std::path::Path;

use crate::Result;
use crate::tools::{ToolPin, config_error, is_version, read_tools_file};

/// The release tools, in the order the table lists them: every one must be pinned, and no other
/// may be.
pub const RELEASE_TOOLS: [&str; 2] = ["git-cliff", "release-plz"];

/// The pins of `gate/tools.toml [release]`: the name of each release tool and its version.
///
/// # Errors
///
/// Fails when the file cannot be read or is not the expected TOML, when a release tool has no
/// pin, when the table pins another tool, or when a version is not one.
pub fn release_pins(root: &Path) -> Result<BTreeMap<String, String>> {
    let pins = read_tools_file(root)?.release;
    if let Some(unknown) = pins
        .keys()
        .find(|name| !RELEASE_TOOLS.contains(&name.as_str()))
    {
        return Err(config_error(format!(
            "`{unknown}` is not a release tool; [release] pins {}",
            RELEASE_TOOLS.join(", ")
        )));
    }
    for name in RELEASE_TOOLS {
        let version = pins
            .get(name)
            .ok_or_else(|| config_error(format!("no version for `{name}` under [release]")))?;
        if !is_version(version) {
            return Err(config_error(format!(
                "`{version}` is not a version of `{name}`"
            )));
        }
    }
    Ok(pins)
}

/// The pins of the release tools as [`ToolPin`]s, only `tool` when it is given.
///
/// # Errors
///
/// As [`release_pins`], and when `tool` is not a release tool.
pub fn release_tool_pins(root: &Path, tool: Option<&str>) -> Result<Vec<ToolPin>> {
    let pins: Vec<ToolPin> = release_pins(root)?
        .into_iter()
        .filter(|(name, _)| tool.is_none_or(|tool| tool == name))
        .map(|(name, version)| ToolPin { name, version })
        .collect();
    match tool {
        Some(tool) if pins.is_empty() => Err(config_error(format!(
            "`{tool}` is not a release tool; [release] pins {}",
            RELEASE_TOOLS.join(", ")
        ))),
        _ => Ok(pins),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use crate::branch::parse_branch;
    use crate::checks::commit_msg::problems;
    use crate::checks::pr_body::check_body;

    type TestResult<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    fn read(relative: &str) -> TestResult<String> {
        Ok(std::fs::read_to_string(repo_root().join(relative))?)
    }

    fn toml_of(relative: &str) -> TestResult<toml::Table> {
        Ok(toml::from_str(&read(relative)?)?)
    }

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    // AC: CE-08R.1
    // AC: CE-08R.2
    #[test]
    fn release_plz_toml_is_git_only_and_tags_once() -> TestResult {
        let config = toml_of("release-plz.toml")?;
        let workspace = config
            .get("workspace")
            .and_then(toml::Value::as_table)
            .ok_or("release-plz.toml has no [workspace]")?;
        let flag = |key: &str| workspace.get(key).and_then(toml::Value::as_bool);
        let text = |key: &str| workspace.get(key).and_then(toml::Value::as_str);
        // Versions from the `v*` tags, nothing to a registry; a release only from a release PR.
        assert_eq!(flag("git_only"), Some(true));
        assert_eq!(flag("release_always"), Some(false));
        // git-cliff writes CHANGELOG.md and release.yml the GitHub Release.
        assert_eq!(flag("changelog_update"), Some(false));
        assert_eq!(flag("git_release_enable"), Some(false));
        assert_eq!(flag("git_tag_enable"), Some(false));
        assert_eq!(text("git_tag_name"), Some("v{{ version }}"));
        // A `feat` raises the minor below 1.0 too (CONTRIBUTING.md §5).
        assert_eq!(flag("features_always_increment_minor"), Some(true));
        assert_eq!(text("pr_name"), Some("chore(release): v{{ version }}"));
        assert_eq!(text("pr_branch_prefix"), Some("release-plz-"));

        let packages = config
            .get("package")
            .and_then(toml::Value::as_array)
            .ok_or("release-plz.toml has no [[package]]")?;
        let name_of = |package: &toml::Value| {
            package
                .get("name")
                .and_then(toml::Value::as_str)
                .map(str::to_owned)
        };
        let tagging: Vec<_> = packages
            .iter()
            .filter(|package| {
                package.get("git_tag_enable").and_then(toml::Value::as_bool) == Some(true)
            })
            .map(name_of)
            .collect();
        assert_eq!(tagging, [Some("theos-editor".to_owned())]);
        // release-plz writes a section for theos-editor only, so that it has a change to open the
        // first release PR with (before the first tag the version does not change); git-cliff
        // replaces that section on the PR's branch.
        let changelogs: Vec<_> = packages
            .iter()
            .filter(|package| {
                package
                    .get("changelog_update")
                    .and_then(toml::Value::as_bool)
                    == Some(true)
            })
            .map(name_of)
            .collect();
        assert_eq!(changelogs, [Some("theos-editor".to_owned())]);
        let editor = packages
            .iter()
            .find(|package| name_of(package).as_deref() == Some("theos-editor"))
            .ok_or("release-plz.toml has no package theos-editor")?;
        assert_eq!(
            editor.get("changelog_path").and_then(toml::Value::as_str),
            Some("./CHANGELOG.md")
        );
        assert_eq!(text("changelog_config"), Some("cliff.toml"));
        let xtask = packages
            .iter()
            .find(|package| name_of(package).as_deref() == Some("xtask"))
            .ok_or("release-plz.toml has no package xtask")?;
        assert_eq!(
            xtask.get("release").and_then(toml::Value::as_bool),
            Some(false)
        );
        Ok(())
    }

    // AC: CE-08R.2
    #[test]
    fn every_crate_inherits_the_one_version_and_publishes_nothing() -> TestResult {
        let mut crates = 0;
        for entry in std::fs::read_dir(repo_root().join("crates"))? {
            let manifest = entry?.path().join("Cargo.toml");
            if !manifest.is_file() {
                continue;
            }
            crates += 1;
            let table: toml::Table = toml::from_str(&std::fs::read_to_string(&manifest)?)?;
            let version = table
                .get("package")
                .and_then(|package| package.get("version"))
                .and_then(|version| version.get("workspace"))
                .and_then(toml::Value::as_bool);
            assert_eq!(
                version,
                Some(true),
                "{}: the version is not `version.workspace = true`",
                manifest.display()
            );
        }
        assert!(crates > 0, "no crate under crates/");
        let root = toml_of("Cargo.toml")?;
        let publish = root
            .get("workspace")
            .and_then(|workspace| workspace.get("package"))
            .and_then(|package| package.get("publish"))
            .and_then(toml::Value::as_bool);
        assert_eq!(publish, Some(false), "[workspace.package] publish");
        Ok(())
    }

    /// The commit types of `cliff.toml`'s parsers: those with a group and those it skips.
    fn cliff_types() -> TestResult<(BTreeSet<String>, BTreeSet<String>)> {
        let config = toml_of("cliff.toml")?;
        let parsers = config
            .get("git")
            .and_then(|git| git.get("commit_parsers"))
            .and_then(toml::Value::as_array)
            .ok_or("cliff.toml has no [git] commit_parsers")?;
        let mut grouped = BTreeSet::new();
        let mut skipped = BTreeSet::new();
        for parser in parsers {
            // The breaking-change parsers match any type; the others name one: `^<type>`.
            let Some(kind) = parser
                .get("message")
                .and_then(toml::Value::as_str)
                .and_then(|message| message.strip_prefix('^'))
                .filter(|kind| kind.chars().all(|c| c.is_ascii_lowercase()))
            else {
                continue;
            };
            if parser.get("skip").and_then(toml::Value::as_bool) == Some(true) {
                skipped.insert(kind.to_owned());
            } else if parser.get("group").is_some() {
                grouped.insert(kind.to_owned());
            }
        }
        Ok((grouped, skipped))
    }

    // AC: CE-08R.1
    #[test]
    fn cliff_keeps_the_changelog_types() -> TestResult {
        let (grouped, skipped) = cliff_types()?;
        assert_eq!(grouped, set(&["feat", "fix", "perf", "docs", "revert"]));
        assert_eq!(skipped, set(&["refactor", "test", "build", "ci", "chore"]));

        let config = toml_of("cliff.toml")?;
        let git = config.get("git").ok_or("cliff.toml has no [git]")?;
        let flag = |key: &str| git.get(key).and_then(toml::Value::as_bool);
        assert_eq!(flag("conventional_commits"), Some(true));
        assert_eq!(flag("filter_unconventional"), Some(true));
        let pattern = git
            .get("tag_pattern")
            .and_then(toml::Value::as_str)
            .ok_or("cliff.toml has no tag_pattern")?;
        let tag = regex::Regex::new(&format!("^(?:{pattern})$"))?;
        assert!(tag.is_match("v0.1.0-rc.1"));
        assert!(tag.is_match("v1.2.3"));
        assert!(!tag.is_match("0.1.0"));

        // A breaking change goes first, before the parser of its type.
        let parsers = git
            .get("commit_parsers")
            .and_then(toml::Value::as_array)
            .ok_or("no commit_parsers")?;
        let breaking = parsers
            .iter()
            .take_while(|parser| {
                parser
                    .get("group")
                    .and_then(toml::Value::as_str)
                    .is_some_and(|group| group.ends_with("Breaking changes"))
            })
            .count();
        assert_eq!(breaking, 2, "the two breaking-change parsers come first");
        Ok(())
    }

    /// Every file under `dir`, recursively.
    fn files_under(dir: &Path) -> TestResult<Vec<PathBuf>> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                found.extend(files_under(&path)?);
            } else {
                found.push(path);
            }
        }
        Ok(found)
    }

    /// Every step of a workflow or of a composite action.
    fn steps_of(document: &yaml_rust2::Yaml) -> Vec<yaml_rust2::Yaml> {
        let mut steps = document["runs"]["steps"]
            .as_vec()
            .cloned()
            .unwrap_or_default();
        if let Some(jobs) = document["jobs"].as_hash() {
            for job in jobs.values() {
                steps.extend(job["steps"].as_vec().cloned().unwrap_or_default());
            }
        }
        steps
    }

    #[test]
    fn the_release_pins_are_used_everywhere() -> TestResult {
        let pins = release_pins(&repo_root())?;
        assert_eq!(
            pins.keys().map(String::as_str).collect::<Vec<_>>(),
            RELEASE_TOOLS
        );
        let spelled = regex::Regex::new(r"\b(git-cliff|release-plz)@([0-9][0-9A-Za-z.+-]*)")?;
        let mut release_plz_steps = 0;
        let mut cliff_installs = 0;
        for path in files_under(&repo_root().join(".github"))? {
            let is_yaml = path
                .extension()
                .is_some_and(|extension| extension == "yml" || extension == "yaml");
            if !is_yaml {
                continue;
            }
            let text = std::fs::read_to_string(&path)?;
            // A version written as `<tool>@<version>` anywhere is the pin.
            for found in spelled.captures_iter(&text) {
                assert_eq!(
                    pins.get(&found[1]).map(String::as_str),
                    Some(&found[2]),
                    "{}: {}",
                    path.display(),
                    &found[0]
                );
            }
            for document in yaml_rust2::YamlLoader::load_from_str(&text)? {
                for step in steps_of(&document) {
                    let uses = step["uses"].as_str().unwrap_or_default();
                    if uses.starts_with("release-plz/action@") {
                        release_plz_steps += 1;
                        assert_eq!(
                            step["with"]["version"].as_str(),
                            pins.get("release-plz").map(String::as_str),
                            "{}: a release-plz step without the pinned version",
                            path.display()
                        );
                    }
                    let run = step["run"].as_str().unwrap_or_default();
                    if run.contains("--print-install-spec --table release --tool git-cliff") {
                        cliff_installs += 1;
                    }
                }
            }
        }
        assert_eq!(
            release_plz_steps, 2,
            "the release and the release-pr steps of release-plz.yml"
        );
        assert_eq!(
            cliff_installs, 1,
            "the changelog action installs git-cliff from the pin"
        );
        Ok(())
    }

    /// The `pr_body` of `release-plz.toml` with its Tera tags taken out: the text every release
    /// PR's description has.
    fn rendered_pr_body() -> TestResult<String> {
        let config = toml_of("release-plz.toml")?;
        let body = config
            .get("workspace")
            .and_then(|workspace| workspace.get("pr_body"))
            .and_then(toml::Value::as_str)
            .ok_or("release-plz.toml has no pr_body")?;
        let tags = regex::Regex::new(r"(?s)\{%.*?%\}|\{\{.*?\}\}")?;
        Ok(tags.replace_all(body, "").into_owned())
    }

    #[test]
    fn the_release_pr_body_passes_pr_body() -> TestResult {
        let template = read(".github/pull_request_template.md")?;
        let body = rendered_pr_body()?;
        let verdict = check_body(&template, Some(&body));
        assert!(verdict.passed(), "{:?}\n{body}", verdict.findings);
        assert!(body.contains("`CHANGELOG.md`"), "{body}");
        Ok(())
    }

    #[test]
    fn release_commits_pass_commit_msg() {
        let branch = parse_branch("release-plz-2026-12-01");
        for message in [
            "chore(release): v0.1.0-rc.1",
            "chore(release): changelog of v0.1.0-rc.1",
        ] {
            assert_eq!(
                problems(message, &branch, &BTreeSet::new()),
                Vec::<String>::new(),
                "{message}"
            );
        }
    }

    #[test]
    fn the_release_table_pins_exactly_the_release_tools() -> TestResult {
        let root = tempfile::tempdir()?;
        std::fs::create_dir(root.path().join("gate"))?;
        let tools = "[tools]\ncargo-nextest = \"0.9.150\"\ncargo-deny = \"0.20.2\"\n\
                     cargo-llvm-cov = \"0.9.1\"\n";
        let cases = [
            ("[release]\ngit-cliff = \"2.14.2\"\n", "release-plz"),
            (
                "[release]\ngit-cliff = \"2.14.2\"\nrelease-plz = \"0.4.3\"\ncargo-dist = \"1.0.0\"\n",
                "cargo-dist",
            ),
            (
                "[release]\ngit-cliff = \"--git\"\nrelease-plz = \"0.4.3\"\n",
                "--git",
            ),
        ];
        for (release, mentions) in cases {
            std::fs::write(
                root.path().join("gate").join("tools.toml"),
                format!("{tools}\n{release}"),
            )?;
            let result = release_pins(root.path());
            assert!(
                matches!(&result, Err(crate::Error::Config { file, message })
                    if file == "gate/tools.toml" && message.contains(mentions)),
                "{release:?}: {result:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn one_release_tool_can_be_asked_for() -> TestResult {
        let root = repo_root();
        let cliff = release_tool_pins(&root, Some("git-cliff"))?;
        assert_eq!(
            cliff
                .iter()
                .map(|pin| pin.name.as_str())
                .collect::<Vec<_>>(),
            ["git-cliff"]
        );
        assert_eq!(release_tool_pins(&root, None)?.len(), RELEASE_TOOLS.len());
        let unknown = release_tool_pins(&root, Some("cargo-dist"));
        assert!(
            matches!(&unknown, Err(crate::Error::Config { message, .. }) if message.contains("cargo-dist")),
            "{unknown:?}"
        );
        Ok(())
    }
}
