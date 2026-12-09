use std::path::Path;

use super::*;
use crate::test_support::TestResult;

const HEAD: &str = "---\nid: f01-test-terrain\nkind: map\ntitle: T\n---\n";

const WITH_NOTES: &str = "---\nid: f01-test-terrain\nkind: map\ntitle: T\n---\nIntro.\n\n## Notes\n\n\
> [!note] n1 · [[f01-test-terrain-v1]] · open\n> One.\n\n\
> [!note] n2 · dropped\n> Two.\n\n\
> [!note] n3 · resolved by [[f01-test-terrain-v1]]\n> Three.\n\n\
> [!note] n4 · open\n> Four.\n\n## After\n\nTail.\n";

// AC: CE-30.3
#[test]
fn a_note_goes_to_the_end_of_the_notes_section() -> TestResult {
    let (text, id) = add_note_text(
        WITH_NOTES,
        "Drier.\n\nMuch drier.",
        Some("f01-test-terrain-v2"),
    )?;
    assert_eq!(id, "n5");
    let expected = WITH_NOTES.replace(
        "> Four.\n\n## After",
        "> Four.\n\n> [!note] n5 · [[f01-test-terrain-v2]] · open\n> Drier.\n>\n> Much drier.\n\n## After",
    );
    assert_eq!(text, expected);
    Ok(())
}

// AC: CE-30.3
#[test]
fn a_body_without_notes_gets_the_section_at_its_end() -> TestResult {
    let input = format!("{HEAD}Intro.\n\nMore.\n");
    let (text, id) = add_note_text(&input, "Hello", None)?;
    assert_eq!(id, "n1");
    assert_eq!(
        text,
        format!("{HEAD}Intro.\n\nMore.\n\n## Notes\n\n> [!note] n1 · open\n> Hello\n")
    );
    let (empty, _) = add_note_text(HEAD, "Hello", None)?;
    assert_eq!(
        empty,
        format!("{HEAD}## Notes\n\n> [!note] n1 · open\n> Hello\n")
    );
    Ok(())
}

// AC: CE-30.3
#[test]
fn resolving_replaces_only_the_state() -> TestResult {
    let resolution = Resolution::ResolvedBy("f01-test-terrain-v1".into());
    let text = resolve_note_text(WITH_NOTES, "n4", &resolution)?;
    assert_eq!(
        text,
        WITH_NOTES.replace("n4 · open", "n4 · resolved by [[f01-test-terrain-v1]]")
    );
    Ok(())
}

// AC: CE-30.3
#[test]
fn dropping_a_note() -> TestResult {
    let text = resolve_note_text(WITH_NOTES, "n1", &Resolution::Dropped)?;
    assert_eq!(
        text,
        WITH_NOTES.replace(
            "n1 · [[f01-test-terrain-v1]] · open",
            "n1 · [[f01-test-terrain-v1]] · dropped"
        )
    );
    Ok(())
}

// AC: CE-30.3
#[test]
fn only_open_notes_can_be_resolved() {
    for note in ["n2", "n3"] {
        let result = resolve_note_text(WITH_NOTES, note, &Resolution::Dropped);
        assert!(
            matches!(result, Err(GenError::Refused(_))),
            "{note}: {result:?}"
        );
    }
    let missing = resolve_note_text(WITH_NOTES, "n9", &Resolution::Dropped);
    assert!(matches!(missing, Err(GenError::Refused(_))));
}

// AC: CE-30.3
#[test]
fn a_version_must_belong_to_the_record() {
    for version in [
        "other-v1",
        "f01-test-terrain-v",
        "f01-test-terrain-v1x",
        "f01-test-terrain",
    ] {
        let result = resolve_note_text(WITH_NOTES, "n4", &Resolution::ResolvedBy(version.into()));
        assert!(matches!(result, Err(GenError::Refused(_))), "{version}");
    }
}

// AC: CE-30.3
#[test]
fn crlf_records_keep_their_line_ends_untouched_elsewhere() -> TestResult {
    let crlf = WITH_NOTES.replace('\n', "\r\n");
    let (added, id) = add_note_text(&crlf, "A\nB", None)?;
    assert_eq!(id, "n5");
    let expected = WITH_NOTES
        .replace(
            "> Four.\n\n## After",
            "> Four.\n\n> [!note] n5 · open\n> A\n> B\n\n## After",
        )
        .replace('\n', "\r\n");
    assert_eq!(added, expected);

    let resolved = resolve_note_text(&crlf, "n4", &Resolution::Dropped)?;
    assert_eq!(
        resolved,
        WITH_NOTES
            .replace("n4 · open", "n4 · dropped")
            .replace('\n', "\r\n")
    );
    Ok(())
}

// AC: CE-30.3
#[test]
fn an_empty_text_is_refused() {
    assert!(matches!(
        add_note_text(WITH_NOTES, " \n ", None),
        Err(GenError::Refused(_))
    ));
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

// AC: CE-30.3
#[test]
fn the_human_route_writes_the_record_and_refuses_unknown_versions() -> TestResult {
    let dir = tempfile::tempdir()?;
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/generate"),
        dir.path(),
    )?;
    let mut workspace = Workspace::open(dir.path())?;
    let id = add_note(&mut workspace, "f01-test-terrain", "Wetter.", None)?;
    assert_eq!(id, "n5");
    let file = dir.path().join("maps/f01-test-terrain.md");
    assert!(
        std::fs::read_to_string(&file)?
            .ends_with("> Make the whole floor drier.\n\n> [!note] n5 · open\n> Wetter.\n")
    );

    let unknown = Resolution::ResolvedBy("f01-test-terrain-v9".into());
    assert!(resolve_note(&mut workspace, "f01-test-terrain", "n4", &unknown).is_err());
    resolve_note(
        &mut workspace,
        "f01-test-terrain",
        "n4",
        &Resolution::ResolvedBy("f01-test-terrain-v1".into()),
    )?;
    assert!(std::fs::read_to_string(&file)?.contains("n4 · resolved by [[f01-test-terrain-v1]]"));
    Ok(())
}

// AC: CE-30.3
#[test]
fn the_next_id_is_above_the_highest_number() -> TestResult {
    let input = format!(
        "{HEAD}## Notes\n\n> [!note] n9 · open\n> Nine.\n\n> [!note] n10 · dropped\n> Ten.\n"
    );
    let (_, id) = add_note_text(&input, "Eleven", None)?;
    assert_eq!(id, "n11");
    Ok(())
}

// AC: CE-30.3
#[test]
fn about_must_be_a_clean_version_of_the_record() {
    for about in [
        "f01-test-terrain-v1]] x [[y",
        "f01-test-terrain-v1|x",
        "f01-test-terrain-v1\n",
        "other-v1",
        "f01-test-terrain",
    ] {
        let result = add_note_text(WITH_NOTES, "Hi", Some(about));
        assert!(matches!(result, Err(GenError::Refused(_))), "{about:?}");
    }
}

// AC: CE-30.3
/// Notes belong to concepts and maps only (data model §9.3); a concept takes one.
#[test]
fn only_concepts_and_maps_take_notes() -> TestResult {
    let concept = HEAD.replace("kind: map", "kind: concept");
    add_note_text(&concept, "Hi", None)?;
    for kind in ["floor", "map-version", "belief"] {
        let other = HEAD.replace("kind: map", &format!("kind: {kind}"));
        let result = add_note_text(&other, "Hi", None);
        assert!(matches!(result, Err(GenError::Refused(_))), "{kind}");
    }
    let untyped = HEAD.replace("kind: map\n", "");
    assert!(matches!(
        add_note_text(&untyped, "Hi", None),
        Err(GenError::Refused(_))
    ));
    Ok(())
}

// AC: CE-30.3
/// The human route refuses a note on a floor and leaves its file untouched.
#[test]
fn the_human_route_refuses_a_note_on_a_floor() -> TestResult {
    let dir = tempfile::tempdir()?;
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/generate"),
        dir.path(),
    )?;
    let file = dir.path().join("world/test-band/f01-test-floor.md");
    let before = std::fs::read(&file)?;
    let mut workspace = Workspace::open(dir.path())?;
    let result = add_note(&mut workspace, "f01-test-floor", "Wetter.", None);
    assert!(
        matches!(&result, Err(StudioError::Generate { message }) if message.contains("floor")),
        "{result:?}"
    );
    assert_eq!(std::fs::read(&file)?, before);
    Ok(())
}

// AC: CE-30.3
/// A `## Notes ##` heading (closing hashes, valid ATX) and a setext `Notes` heading are the notes
/// section: the note goes into it, no second `## Notes` is added.
#[test]
fn a_heading_with_closing_hashes_or_setext_is_the_notes_section() -> TestResult {
    for heading in ["## Notes ##", "## Notes   ###  ", "Notes\n-----"] {
        let input = format!("{HEAD}Intro.\n\n{heading}\n\n> [!note] n1 · open\n> One.\n");
        let (text, id) = add_note_text(&input, "Two", None)?;
        assert_eq!(id, "n2", "{heading}");
        assert_eq!(
            text,
            format!("{input}\n> [!note] n2 · open\n> Two\n"),
            "{heading}"
        );
    }
    Ok(())
}
