//! The working rules (`CLAUDE.md`, `CONTRIBUTING.md`, the theos-phase skill, `docs/gate.md`) say
//! how a session watches a pull request. Read through `xtask::markdown`, so a change of layout
//! does not matter, only of content.

use std::error::Error;
use std::fs;
use std::path::Path;

use xtask::markdown;
use xtask::watch::state::STATE_WORDS;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const HEADING: &str = "CI and pull requests";

fn root() -> TestResult<&'static Path> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or_else(|| "xtask has no parent folder".into())
}

fn read(file: &str) -> TestResult<String> {
    Ok(fs::read_to_string(root()?.join(file))?)
}

fn claude_md_section(claude_md: &str) -> TestResult<&str> {
    markdown::sections(claude_md, 2)
        .into_iter()
        .find(|section| section.heading.text == HEADING)
        .map(|section| section.body)
        .ok_or_else(|| format!("CLAUDE.md has no section \"{HEADING}\"").into())
}

// AC: CE-08W.4
#[test]
fn claude_md_has_the_ci_and_pull_requests_section() -> TestResult {
    let claude_md = read("CLAUDE.md")?;
    let body = claude_md_section(&claude_md)?;
    assert!(
        markdown::sections(&claude_md, 2)
            .iter()
            .all(|section| section.heading.text != "CI minutes"),
        "the section \"CI minutes\" must be gone"
    );
    for needle in [
        "cargo xtask pr-watch",
        "Monitor",
        "origin/main",
        "GREEN",
        "WAITING FOR JANN",
        "MERGED",
    ] {
        assert!(
            body.contains(needle),
            "the section does not mention {needle}"
        );
    }
    Ok(())
}

// AC: CE-08W.4
#[test]
fn the_command_table_names_every_state() -> TestResult {
    let claude_md = read("CLAUDE.md")?;
    let tables = markdown::tables(claude_md_section(&claude_md)?);
    let table = tables
        .iter()
        .find(|table| table.header == ["When", "Command"])
        .ok_or("the section has no table with the header When | Command")?;
    let first_column: String = table
        .rows
        .iter()
        .filter_map(|row| row.first())
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" ");
    for word in STATE_WORDS.into_iter().filter(|w| *w != "CLOSED") {
        assert!(
            first_column.contains(word),
            "no row of the table names {word}; the first column is {first_column:?}"
        );
    }
    Ok(())
}

// AC: CE-08W.4
#[test]
fn no_document_says_minutes_are_paid() -> TestResult {
    for file in [
        "CLAUDE.md",
        "CONTRIBUTING.md",
        ".claude/skills/theos-phase/SKILL.md",
        "docs/gate.md",
    ] {
        let text = read(file)?;
        for banned in [
            "minutes are paid",
            "cost money",
            "$0.0",
            "next to merge",
            "next in line",
        ] {
            assert!(!text.contains(banned), "{file} still says \"{banned}\"");
        }
    }
    Ok(())
}

// AC: CE-08W.4
#[test]
fn contributing_and_the_skill_name_the_watch() -> TestResult {
    for file in ["CONTRIBUTING.md", ".claude/skills/theos-phase/SKILL.md"] {
        assert!(
            read(file)?.contains("pr-watch"),
            "{file} does not name pr-watch"
        );
    }
    Ok(())
}
