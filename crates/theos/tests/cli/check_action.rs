//! The GitHub Action `actions/theos-check`: its problem matcher read against real `theos check`
//! output, and its steps read from `action.yml`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::Value;
use yaml_rust2::{Yaml, YamlLoader};

use crate::common::{Error, Sandbox, TestResult, content_project, fixture, stderr, stdout};

/// The folder of the action.
fn action_folder() -> PathBuf {
    fixture("../actions/theos-check")
}

/// One matcher of `theos-check.json`: its owner, its compiled pattern and the group of each field.
struct Matcher {
    owner: String,
    regex: Regex,
    groups: Value,
}

/// The fields one matcher takes from a line, by the names of the matcher file.
#[derive(Debug, PartialEq, Eq)]
struct Fields {
    owner: String,
    file: String,
    line: Option<String>,
    column: Option<String>,
    severity: String,
    code: String,
    message: String,
}

fn matchers() -> Result<Vec<Matcher>, Error> {
    let text = std::fs::read_to_string(action_folder().join("theos-check.json"))?;
    let value: Value = serde_json::from_str(&text)?;
    let mut found = Vec::new();
    for matcher in value["problemMatcher"].as_array().ok_or("problemMatcher")? {
        let patterns = matcher["pattern"].as_array().ok_or("pattern")?;
        assert_eq!(patterns.len(), 1, "one line per finding: {matcher}");
        let pattern = &patterns[0];
        found.push(Matcher {
            owner: matcher["owner"].as_str().ok_or("owner")?.to_owned(),
            regex: Regex::new(pattern["regexp"].as_str().ok_or("regexp")?)?,
            groups: pattern.clone(),
        });
    }
    Ok(found)
}

/// The group `name` of the matcher in `captures`, when the matcher has that field.
fn group(
    matcher: &Matcher,
    captures: &regex::Captures<'_>,
    name: &str,
) -> Result<Option<String>, Error> {
    let Some(index) = matcher.groups.get(name) else {
        return Ok(None);
    };
    let index = usize::try_from(index.as_u64().ok_or(name.to_owned())?)?;
    let text = captures.get(index).ok_or(format!("group {name}"))?;
    Ok(Some(text.as_str().to_owned()))
}

/// The fields of every matcher that matches `line`.
fn matches(matchers: &[Matcher], line: &str) -> Result<Vec<Fields>, Error> {
    let mut found = Vec::new();
    for matcher in matchers {
        let Some(captures) = matcher.regex.captures(line) else {
            continue;
        };
        let required = |name: &str| -> Result<String, Error> {
            group(matcher, &captures, name)?.ok_or_else(|| format!("no {name}").into())
        };
        found.push(Fields {
            owner: matcher.owner.clone(),
            file: required("file")?,
            line: group(matcher, &captures, "line")?,
            column: group(matcher, &captures, "column")?,
            severity: required("severity")?,
            code: required("code")?,
            message: required("message")?,
        });
    }
    Ok(found)
}

/// The fields the matcher must give for one finding of `theos check --json`.
fn expected(finding: &Value) -> Result<(String, Option<String>, Option<String>), Error> {
    let text = |key: &str| finding[key].as_str().map(str::to_owned);
    let number = |key: &str| finding[key].as_u64().map(|n| n.to_string());
    Ok((
        text("path").ok_or("path")?,
        number("line"),
        number("column"),
    ))
}

/// Gives the project a file whose name is not UTF-8 (a `record/path` finding, the one finding
/// `theos check` prints without a position). Linux takes any bytes; Windows takes an unpaired
/// surrogate. macOS (APFS) refuses such names, so there the run has positioned lines only.
#[cfg(target_os = "linux")]
fn put_name_without_position(project: &Path) -> std::io::Result<bool> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::OsStr::from_bytes(b"synthetic-\xff.md");
    std::fs::write(project.join("things").join(name), "synthetic\n")?;
    Ok(true)
}

#[cfg(windows)]
fn put_name_without_position(project: &Path) -> std::io::Result<bool> {
    use std::os::windows::ffi::OsStringExt;
    let mut wide: Vec<u16> = "synthetic-".encode_utf16().collect();
    wide.push(0xD800);
    wide.extend(".md".encode_utf16());
    let name = std::ffi::OsString::from_wide(&wide);
    std::fs::write(project.join("things").join(name), "synthetic\n")?;
    Ok(true)
}

/// macOS refuses the name, so nothing is added; the folder the other OSes write into must still be
/// there, so a fixture change shows here too.
#[cfg(not(any(target_os = "linux", windows)))]
fn put_name_without_position(project: &Path) -> std::io::Result<bool> {
    std::fs::metadata(project.join("things")).map(|_| false)
}

// AC: CE-17.3
#[test]
fn every_finding_line_matches_one_matcher_with_its_fields() -> TestResult {
    let matchers = matchers()?;
    let sandbox = Sandbox::new()?;
    // `search` has an error and a warning with positions and records without findings.
    let project = sandbox.copy_project(&content_project("search"), "search")?;
    let unnamed = put_name_without_position(&project)?;
    let lines = sandbox.run(&["check"], &project)?;
    assert_eq!(lines.status.code(), Some(1), "{lines:?}");
    let json = sandbox.run(&["check", "--json"], &project)?;
    let value: Value = serde_json::from_str(&stdout(&json))?;
    let findings = value["findings"].as_array().ok_or("findings")?;
    let out = stdout(&lines);
    let printed: Vec<&str> = out.lines().collect();
    assert_eq!(printed.len(), findings.len(), "{out}");
    let mut owners = BTreeSet::new();
    let mut severities = BTreeSet::new();
    for (line, finding) in printed.iter().zip(findings) {
        let found = matches(&matchers, line)?;
        assert_eq!(found.len(), 1, "exactly one matcher: {line}");
        let fields = &found[0];
        let (path, at_line, at_column) = expected(finding)?;
        assert_eq!(fields.file, path, "{line}");
        assert_eq!(fields.line, at_line, "{line}");
        assert_eq!(fields.column, at_column, "{line}");
        assert_eq!(Some(fields.severity.as_str()), finding["severity"].as_str());
        assert_eq!(Some(fields.code.as_str()), finding["rule"].as_str());
        assert_eq!(Some(fields.message.as_str()), finding["message"].as_str());
        owners.insert(fields.owner.clone());
        severities.insert(fields.severity.clone());
    }
    assert!(owners.contains("theos-check-position"), "{out}");
    assert_eq!(owners.contains("theos-check"), unnamed, "{out}");
    assert!(
        severities.contains("error") && severities.contains("warning"),
        "{out}"
    );
    let err = stderr(&lines);
    assert!(!err.trim().is_empty(), "the summary is on stderr");
    for line in err.lines() {
        assert!(
            matches(&matchers, line)?.is_empty(),
            "stderr matched: {line}"
        );
    }
    Ok(())
}

// AC: CE-17.3
#[test]
fn a_colon_in_the_message_stays_in_the_message() -> TestResult {
    let found = matches(&matchers()?, "a b/c.md:3:7: warning rule-x: see: this")?;
    assert_eq!(
        found,
        vec![Fields {
            owner: "theos-check-position".to_owned(),
            file: "a b/c.md".to_owned(),
            line: Some("3".to_owned()),
            column: Some("7".to_owned()),
            severity: "warning".to_owned(),
            code: "rule-x".to_owned(),
            message: "see: this".to_owned(),
        }]
    );
    let found = matches(&matchers()?, "a b/c.md: error rule-y: see: that")?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].owner, "theos-check");
    assert_eq!(found[0].message, "see: that");
    Ok(())
}

// AC: CE-17.3
#[test]
fn the_matchers_are_the_ones_of_the_spec() -> TestResult {
    let matchers = matchers()?;
    let pinned: Vec<(&str, &str)> = matchers
        .iter()
        .map(|m| (m.owner.as_str(), m.regex.as_str()))
        .collect();
    assert_eq!(
        pinned,
        vec![
            (
                "theos-check-position",
                r"^([^:]+):(\d+):(\d+): (error|warning) ([^:\s]+): (.*)$"
            ),
            ("theos-check", r"^([^:]+): (error|warning) ([^:\s]+): (.*)$"),
        ]
    );
    // The file group excludes `:`: a path with a colon is never read as another file.
    assert_eq!(matches(&matchers, "C:/x.md:1:2: error r: m")?, Vec::new());
    assert_eq!(matches(&matchers, "a:b.md: warning r: m")?, Vec::new());
    Ok(())
}

/// The `run` text of every step of `action.yml`, in order.
fn steps() -> Result<(Yaml, Vec<String>), Error> {
    let text = std::fs::read_to_string(action_folder().join("action.yml"))?;
    let mut docs = YamlLoader::load_from_str(&text)?;
    let doc = docs.pop().ok_or("one document")?;
    let steps = doc["runs"]["steps"].as_vec().ok_or("runs.steps")?;
    let mut runs = Vec::new();
    for step in steps {
        assert_eq!(step["shell"].as_str(), Some("bash"), "{step:?}");
        let run = step["run"].as_str().ok_or("every step runs bash")?;
        assert!(
            !run.contains("${{"),
            "values reach `run` through `env`: {run}"
        );
        runs.push(run.to_owned());
    }
    Ok((doc, runs))
}

/// The step and the byte offset of the first match of `pattern` in `runs`.
fn place(runs: &[String], pattern: &str) -> Result<(usize, usize), Error> {
    let regex = Regex::new(pattern)?;
    runs.iter()
        .enumerate()
        .find_map(|(step, run)| regex.find(run).map(|m| (step, m.start())))
        .ok_or_else(|| format!("no step has {pattern}").into())
}

// AC: CE-17.3
#[test]
fn the_action_reads_its_tag_from_its_own_path_first() -> TestResult {
    let (_, runs) = steps()?;
    let first = runs.first().ok_or("a first step")?;
    let path = first.find("_actions/").ok_or("the path of the action")?;
    let context = first.find("$ACTION_REF").ok_or("github.action_ref")?;
    assert!(
        path < context,
        "the path comes before the contexts: {first}"
    );
    let between = &first[path..context];
    assert!(
        between.contains("else"),
        "the contexts only without `_actions/`"
    );
    // The bash pattern uses only constructs that bash's ERE and the `regex` crate read alike.
    let shape = Regex::new(r"release='([^']+)'")?;
    let release = Regex::new(&shape.captures(first).ok_or("release='…'")?[1])?;
    for tag in ["v0.1.0-rc.1", "v1.2.3", "v10.20.30-rc.12"] {
        assert!(release.is_match(tag), "{tag}");
    }
    for tag in [
        "main",
        "vnext",
        "v1",
        "v1.2",
        "v1.2.3-beta",
        "1.2.3",
        "v1.2.3-rc.",
    ] {
        assert!(!release.is_match(tag), "{tag}");
    }
    Ok(())
}

// AC: CE-17.3
#[test]
fn the_action_downloads_the_released_archive_and_checks_it() -> TestResult {
    let (doc, runs) = steps()?;
    assert_eq!(doc["runs"]["using"].as_str(), Some("composite"));
    assert_eq!(doc["inputs"]["token"]["required"].as_bool(), Some(false));
    assert_eq!(doc["inputs"]["project"]["default"].as_str(), Some("."));
    let release = std::fs::read_to_string(fixture("../docs/release.md"))?;
    let names = Regex::new(r"`theos-<version>-([A-Za-z0-9_.-]+)`")?;
    let documented: BTreeSet<String> = names
        .captures_iter(&release)
        .map(|c| format!("theos-${{version}}-{}", &c[1]))
        .collect();
    assert_eq!(documented.len(), 3, "{documented:?}");
    let picked = Regex::new(r"theos-\$\{version\}-[A-Za-z0-9_.-]+")?;
    let all = runs.join("\n");
    let chosen: BTreeSet<String> = picked
        .find_iter(&all)
        .map(|m| m.as_str().trim_end_matches('.').to_owned())
        .collect();
    assert_eq!(chosen, documented);
    assert!(
        all.contains(r#"version="${TAG#v}""#),
        "the version is the tag without v"
    );
    let download = place(&runs, r"gh release download ")?;
    let check = place(&runs, r#""\$theos" check "#)?;
    assert!(download < check, "download before check");
    let sha256sum = place(&runs, r"sha256sum -c -")?;
    let shasum = place(&runs, r"shasum -a 256 -c -")?;
    let unpack = place(&runs, r"unzip |tar -xzf ")?;
    assert!(
        download < sha256sum && download < shasum,
        "download before the checksum"
    );
    assert!(
        sha256sum < unpack && shasum < unpack,
        "checksum before unpacking"
    );
    let matcher = Regex::new(r"::add-matcher::\$GITHUB_ACTION_PATH/([A-Za-z0-9_.-]+)")?;
    let file = matcher.captures(&all).ok_or("add-matcher")?;
    assert!(action_folder().join(&file[1]).is_file(), "{}", &file[1]);
    for owner in ["theos-check-position", "theos-check"] {
        assert!(
            all.contains(&format!("::remove-matcher owner={owner}::")),
            "{owner}"
        );
    }
    Ok(())
}
