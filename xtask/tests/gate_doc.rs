//! `docs/gate.md` says what `gate/code-paths.toml` does: the subsections on pull requests that
//! change no code and on those that change only gate documents list the same globs and paths, in
//! the same order, and explain every check their rule skips. Read through `xtask::markdown`, so a
//! change of layout does not matter, only of content.

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::Path;

use xtask::code_paths::CodePaths;
use xtask::gate_doc_readers;
use xtask::markdown;
use xtask::scope::{self, Scope};
use xtask::verdict::{Check, GATE_ORDER};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// The heading of the subsection of §1 on non-code paths, with its lists and its table.
const HEADING: &str = "Pull requests that change no code";

/// The heading of the subsection of §1 on gate documents, with its list and its table.
const GATE_DOCS_HEADING: &str = "Pull requests that change only gate documents";

fn root() -> TestResult<&'static Path> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or_else(|| "xtask has no parent folder".into())
}

/// The body of the subsection of §1 called `heading`, as written in `docs/gate.md`.
fn subsection<'a>(gate_md: &'a str, heading: &str) -> TestResult<&'a str> {
    markdown::sections(gate_md, 3)
        .into_iter()
        .find(|section| section.heading.text == heading)
        .map(|section| section.body)
        .ok_or_else(|| format!("docs/gate.md has no subsection \"{heading}\"").into())
}

/// The check names of the first column of the one table of `body`, split at commas.
fn explained_checks(body: &str) -> TestResult<Vec<String>> {
    let tables = markdown::tables(body);
    let [table] = tables.as_slice() else {
        return Err(format!("expected one table, found {}", tables.len()).into());
    };
    for row in &table.rows {
        assert!(
            row.iter().all(|cell| !cell.is_empty()),
            "a row has an empty cell: {row:?}"
        );
    }
    Ok(table
        .rows
        .iter()
        .filter_map(|row| row.first())
        .flat_map(|cell| cell.split(','))
        .map(|name| name.trim().to_owned())
        .collect())
}

// AC: CE-08C.4
#[test]
fn gate_md_lists_the_code_paths_of_gate_toml() -> TestResult {
    let root = root()?;
    let gate_md = fs::read_to_string(root.join("docs/gate.md"))?;
    let listed: Vec<String> = markdown::list_items(subsection(&gate_md, HEADING)?)
        .into_iter()
        .map(|item| item.text)
        .collect();
    let paths = CodePaths::load(root)?;
    let expected: Vec<String> = paths
        .non_code()
        .iter()
        .chain(paths.always_code())
        .cloned()
        .collect();
    assert_eq!(
        listed, expected,
        "the list items of the subsection must be non_code, then always_code, as in the file"
    );
    Ok(())
}

// AC: CE-08C.4
#[test]
fn gate_md_explains_every_check_a_docs_change_skips() -> TestResult {
    let gate_md = fs::read_to_string(root()?.join("docs/gate.md"))?;
    let explained = explained_checks(subsection(&gate_md, HEADING)?)?;
    for check in GATE_ORDER.into_iter().filter(|c| *c != Check::CommitMsg) {
        assert!(
            explained.iter().any(|name| name == check.name()),
            "the table has no row for `{}`; it has {explained:?}",
            check.name()
        );
    }
    Ok(())
}

// AC: CE-08V.1
#[test]
fn gate_md_lists_the_gate_documents_of_gate_toml() -> TestResult {
    let root = root()?;
    let gate_md = fs::read_to_string(root.join("docs/gate.md"))?;
    let listed: Vec<String> = markdown::list_items(subsection(&gate_md, GATE_DOCS_HEADING)?)
        .into_iter()
        .map(|item| item.text)
        .collect();
    let paths = CodePaths::load(root)?;
    assert_eq!(
        listed,
        paths.gate_docs(),
        "the list items of the subsection must be gate_docs, as in the file"
    );
    Ok(())
}

// AC: CE-08V.1
#[test]
fn gate_md_explains_every_check_a_gate_document_change_skips() -> TestResult {
    let gate_md = fs::read_to_string(root()?.join("docs/gate.md"))?;
    let explained = explained_checks(subsection(&gate_md, GATE_DOCS_HEADING)?)?;
    let explained: BTreeSet<&str> = explained.iter().map(String::as_str).collect();
    let skipped: BTreeSet<&str> = GATE_ORDER
        .into_iter()
        .filter(|check| !scope::runs(&Scope::GateDocs, *check))
        .map(Check::name)
        .collect();
    assert_eq!(
        explained, skipped,
        "the table must have a row for every check the gate-document rule skips, and no other"
    );
    Ok(())
}

// AC: CE-08V.1
#[test]
fn no_member_but_xtask_reads_a_gate_document() -> TestResult {
    let root = root()?;
    let paths = CodePaths::load(root)?;
    let readers = gate_doc_readers::readers(root, &paths)?;
    let lines: Vec<String> = readers
        .iter()
        .map(|reader| format!("{} reads {}", reader.file, reader.doc))
        .collect();
    assert!(
        readers.is_empty(),
        "under the GateDocs scope only xtask's tests run, so only xtask may read a gate document: {lines:?}"
    );
    Ok(())
}

/// The paragraph of `body` (blocks split at blank lines) that starts with `marker`.
fn paragraph_starting<'a>(body: &'a str, marker: &str) -> TestResult<&'a str> {
    body.split("\n\n")
        .map(str::trim)
        .find(|block| block.starts_with(marker))
        .ok_or_else(|| format!("no paragraph starts with {marker}").into())
}

// AC: CE-08P.2
#[test]
fn g2_and_the_gate_say_windows_and_macos_run_on_every_pull_request_that_touches_code() -> TestResult
{
    let umbrella = fs::read_to_string(root()?.join("docs/specs/00-umbrella.md"))?;
    let gate_md = fs::read_to_string(root()?.join("docs/gate.md"))?;
    let g2 = markdown::list_items(&umbrella)
        .into_iter()
        .find(|item| item.text.starts_with("G2"))
        .ok_or("the umbrella has no list item G2")?
        .text;
    let section_one = markdown::sections(&gate_md, 2)
        .into_iter()
        .find(|section| section.heading.text.starts_with("1."))
        .ok_or("docs/gate.md has no section 1")?;
    let platforms = paragraph_starting(section_one.body, "**Windows and macOS**")?;
    for (name, text) in [("G2", g2.as_str()), ("gate.md §1", platforms)] {
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains("every pull request that touches code")
                || flat.contains("every PR that touches code"),
            "{name}: {flat}"
        );
        assert!(flat.contains("Apple silicon"), "{name}");
        assert!(
            flat.contains("not required") || flat.contains("only the Linux checks are required"),
            "{name}"
        );
        assert!(!flat.contains("until P54"), "{name}");
    }
    Ok(())
}

// AC: CE-08T.4
#[test]
fn gate_md_states_the_fifteen_minute_budget() -> TestResult {
    let gate_md = fs::read_to_string(root()?.join("docs/gate.md"))?;
    let section_one = markdown::sections(&gate_md, 2)
        .into_iter()
        .find(|section| section.heading.text.starts_with("1."))
        .ok_or("docs/gate.md has no section 1")?;
    let budget = paragraph_starting(section_one.body, "**Fifteen-minute budget.**")?;
    let flat = budget.split_whitespace().collect::<Vec<_>>().join(" ");
    for needle in ["15 minutes", "waiting for a runner", "`platforms`"] {
        assert!(
            flat.contains(needle),
            "the budget paragraph lacks {needle}: {flat}"
        );
    }
    Ok(())
}
