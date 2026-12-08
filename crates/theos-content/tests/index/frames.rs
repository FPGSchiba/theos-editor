//! The `frame` of map versions (data model §8): its shape and its parent version.

use theos_content::{Finding, Index, Project, parts};

use crate::common::TempProject;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const ZERO: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn indexed(project: &Project) -> Result<Index, Box<dyn std::error::Error>> {
    let mut index = Index::in_memory(project, &parts::builtin()?)?;
    index.sync()?;
    Ok(index)
}

/// A synthetic map version of `map` with the front-matter lines `frame`.
fn version(map: &str, id: &str, frame: &str) -> String {
    format!(
        "---\n# synthetic fixture (P09), not canon\nid: {id}\nkind: map-version\ntitle: {id}\n\
         map: {map}\ngenerator: synthetic@1.0\nrecipe: synthetic-recipe\noutputs:\n  \
         image: maps/{map}/{id}.png@sha256:{ZERO}\nrating: unrated\n{frame}---\nSynthetic version.\n"
    )
}

/// The findings of the version `id` of `map` written with `frame` into the versions fixture.
fn findings_of(
    map: &str,
    id: &str,
    frame: &str,
) -> Result<Vec<Finding>, Box<dyn std::error::Error>> {
    let temp = TempProject::copy_of("versions")?;
    let rel = format!("maps/{map}/{id}.md");
    temp.write(&rel, &version(map, id, frame))?;
    let index = indexed(&temp.project()?)?;
    Ok(index.findings_for(&rel)?)
}

/// `(rule, text under the span)` of each finding.
fn rules(findings: &[Finding], text: &str) -> Vec<(String, String)> {
    findings
        .iter()
        .map(|f| {
            let at = f
                .span
                .and_then(|span| span.get(text))
                .unwrap_or_default()
                .to_owned();
            (f.rule.clone(), at)
        })
        .collect()
}

// AC: CE-29.2
#[test]
fn a_frame_with_its_size_is_valid() -> TestResult {
    let frame = "frame:\n  size_m: [24000, 24000]\n";
    let findings = findings_of("synthetic-chart", "synthetic-chart-v3", frame)?;
    assert_eq!(findings, Vec::<Finding>::new());
    Ok(())
}

// AC: CE-29.2
#[test]
fn a_child_frame_names_its_parent_version_and_origin() -> TestResult {
    let frame = "frame:\n  size_m: [800, 600.5]\n  parent: synthetic-chart-v1\n  \
                 origin_m: [1200, -40]\n";
    let findings = findings_of("synthetic-plan", "synthetic-plan-v2", frame)?;
    assert_eq!(findings, Vec::<Finding>::new());
    Ok(())
}

// AC: CE-29.2
#[test]
fn a_frame_lists_its_levels() -> TestResult {
    let frame = "frame:\n  size_m: [40, 30]\n  levels: [ground, gallery]\n";
    let findings = findings_of("synthetic-chart", "synthetic-chart-v3", frame)?;
    assert_eq!(findings, Vec::<Finding>::new());
    Ok(())
}

// AC: CE-29.2
#[test]
fn a_malformed_frame_is_an_error() -> TestResult {
    let frame = "frame:\n  size_m: [800]\n  origin_m: [1, x]\n  levels: [Ground]\n";
    let text = version("synthetic-chart", "synthetic-chart-v3", frame);
    let findings = findings_of("synthetic-chart", "synthetic-chart-v3", frame)?;
    assert_eq!(
        rules(&findings, &text),
        [
            ("schema/frame".to_owned(), "[800]".to_owned()),
            ("schema/frame".to_owned(), "origin_m".to_owned()),
            ("schema/frame".to_owned(), "[1, x]".to_owned()),
            ("schema/frame".to_owned(), "Ground".to_owned()),
        ]
    );

    let no_size = "frame:\n  levels: [ground]\n";
    let text = version("synthetic-chart", "synthetic-chart-v3", no_size);
    let findings = findings_of("synthetic-chart", "synthetic-chart-v3", no_size)?;
    assert_eq!(
        rules(&findings, &text),
        [("schema/frame".to_owned(), "levels: [ground]\n".to_owned())]
    );
    Ok(())
}

// AC: CE-29.2
#[test]
fn the_parent_of_a_frame_is_a_map_version() -> TestResult {
    for (parent, message) in [
        ("synthetic-nothing", "names no record"),
        ("synthetic-alpha-v1", "is not a map version"),
    ] {
        let frame =
            format!("frame:\n  size_m: [800, 600]\n  parent: {parent}\n  origin_m: [0, 0]\n");
        let text = version("synthetic-plan", "synthetic-plan-v2", &frame);
        let findings = findings_of("synthetic-plan", "synthetic-plan-v2", &frame)?;
        assert_eq!(
            rules(&findings, &text),
            [("version/frame-parent".to_owned(), parent.to_owned())]
        );
        assert!(
            findings[0].message.contains(message),
            "{}",
            findings[0].message
        );
    }
    Ok(())
}
