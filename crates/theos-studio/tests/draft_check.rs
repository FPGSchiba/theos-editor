//! `draft::check` on the synthetic `editor-codex` fixture (P12 §5.3, §5.6): every text is a
//! fixture record with one change, checked without being saved.

use std::path::Path;
use std::time::{Duration, Instant};

use tempfile::TempDir;
use theos_content::Severity;
use theos_studio::Workspace;
use theos_studio::draft::{Draft, DraftLink, FieldEditor, Range16, check};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const FLOOR: &str = "world/hearth/f04-choir-hall.md";
const SCRIPT: &str = "story/scripts/S-004.md";
const ILSE: &str = "people/hearth-folk/fates-cult/mother-ilse.md";

/// The fixture project.
fn fixture() -> &'static Path {
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/projects/editor-codex"
    ))
}

/// Copies `from` to `to`, except a `.theos/cache` a local run left in the fixture.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_name() == "cache" && from.ends_with(".theos") {
            continue;
        }
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// The fixture copied to a temporary folder and opened, so no cache lands in the repository.
fn workspace() -> Result<(TempDir, Workspace), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    copy_tree(fixture(), dir.path())?;
    let ws = Workspace::open(dir.path())?;
    Ok((dir, ws))
}

/// The text of the fixture record `path`.
fn text(dir: &TempDir, path: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(std::fs::read_to_string(dir.path().join(path))?)
}

/// `text` with the first `from` replaced by `to`; fails when `from` is not in it.
fn changed(text: &str, from: &str, to: &str) -> Result<String, Box<dyn std::error::Error>> {
    if !text.contains(from) {
        return Err(format!("{from:?} is not in the text").into());
    }
    Ok(text.replacen(from, to, 1))
}

/// The UTF-16 range of the first `needle` in `text`.
fn range_of(text: &str, needle: &str) -> Result<Range16, Box<dyn std::error::Error>> {
    let at = text.find(needle).ok_or("needle not in text")?;
    let from = u32::try_from(text[..at].encode_utf16().count())?;
    let to = from + u32::try_from(needle.encode_utf16().count())?;
    Ok(Range16 { from, to })
}

fn link<'d>(draft: &'d Draft, id: &str) -> Result<&'d DraftLink, Box<dyn std::error::Error>> {
    Ok(draft
        .links
        .iter()
        .find(|l| l.id == id)
        .ok_or(format!("no link to {id}"))?)
}

const NOWHERE_FROM: &str = "beside it the [[reed-marsh|marsh]].";
const NOWHERE_TO: &str = "beside it the [[reed-marsh|marsh]]. See [[nowhere]].";

// AC: CE-35.2
#[test]
fn a_dangling_link_in_unsaved_text_is_an_error() -> TestResult {
    let (dir, mut ws) = workspace()?;
    let draft_text = changed(&text(&dir, FLOOR)?, NOWHERE_FROM, NOWHERE_TO)?;
    let draft = check(&mut ws, FLOOR, &draft_text)?;
    let nowhere = link(&draft, "nowhere")?;
    assert!(nowhere.target.is_none());
    assert_eq!(nowhere.slot, "a mention");
    let written = range_of(&draft_text, "[[nowhere]]")?;
    assert_eq!(nowhere.range, written);
    let finding = draft
        .findings
        .iter()
        .find(|f| {
            f.rule == "link/dangling"
                && f.range
                    .is_some_and(|r| r.from <= written.from && written.to <= r.to)
        })
        .ok_or("no link/dangling finding at [[nowhere]]")?;
    assert_eq!(finding.severity, Severity::Error);
    // A resolved link has its target and its shown text.
    let marsh = link(&draft, "reed-marsh")?;
    assert_eq!(marsh.shown.as_deref(), Some("marsh"));
    assert!(marsh.target.is_some());
    // Errors first.
    let first_warning = draft
        .findings
        .iter()
        .position(|f| f.severity == Severity::Warning)
        .unwrap_or(draft.findings.len());
    assert!(
        draft.findings[first_warning..]
            .iter()
            .all(|f| f.severity == Severity::Warning)
    );
    Ok(())
}

// AC: CE-35.3
#[test]
fn a_developer_word_in_a_voice_block_is_flagged() -> TestResult {
    let (dir, mut ws) = workspace()?;
    let saved = check(&mut ws, FLOOR, &text(&dir, FLOOR)?)?;
    assert!(
        !saved
            .findings
            .iter()
            .any(|f| f.rule == "lore/inworld-vocab"),
        "{:?}",
        saved.findings
    );
    let draft_text = changed(
        &text(&dir, FLOOR)?,
        "> The Fates spin for those who climb.",
        "> The Fates spin for those who playtest.",
    )?;
    let draft = check(&mut ws, FLOOR, &draft_text)?;
    let vocab: Vec<_> = draft
        .findings
        .iter()
        .filter(|f| f.rule == "lore/inworld-vocab")
        .collect();
    assert_eq!(vocab.len(), 1, "{vocab:?}");
    assert_eq!(vocab[0].severity, Severity::Error);
    assert_eq!(vocab[0].range, Some(range_of(&draft_text, "playtest")?));
    Ok(())
}

#[test]
fn the_preview_writes_nothing() -> TestResult {
    let (dir, mut ws) = workspace()?;
    let before_bytes = std::fs::read(dir.path().join(FLOOR))?;
    let before_findings = ws.index().findings()?;
    let draft_text = changed(&text(&dir, FLOOR)?, NOWHERE_FROM, NOWHERE_TO)?;
    check(&mut ws, FLOOR, &draft_text)?;
    assert_eq!(std::fs::read(dir.path().join(FLOOR))?, before_bytes);
    assert_eq!(ws.index().findings()?, before_findings);
    Ok(())
}

// AC: CE-35.3
#[test]
fn regions_of_callouts_and_beats() -> TestResult {
    let (dir, mut ws) = workspace()?;
    let draft_text = changed(
        &text(&dir, SCRIPT)?,
        "## Beat 2",
        "> [!design]\n> Synthetic remark.\n\n## Beat 2",
    )?;
    let draft = check(&mut ws, SCRIPT, &draft_text)?;
    let voice = draft
        .callouts
        .iter()
        .find(|c| c.name == "voice")
        .ok_or("no voice region")?;
    let head = voice.voice.as_ref().ok_or("no voice head")?;
    assert_eq!(head.speaker.id, "mother-ilse");
    assert!(head.speaker.target.is_some());
    assert_eq!(
        head.beliefs
            .iter()
            .map(|b| b.id.as_str())
            .collect::<Vec<_>>(),
        ["B-016"]
    );
    assert_eq!(head.tier.as_deref(), Some("T1"));
    assert_eq!(
        voice.head,
        range_of(&draft_text, "> [!voice] [[mother-ilse]] · [[B-016]] · T1")?
    );
    let design = draft
        .callouts
        .iter()
        .find(|c| c.name == "design")
        .ok_or("no design region")?;
    assert_eq!(
        design.range,
        range_of(&draft_text, "> [!design]\n> Synthetic remark.")?
    );
    assert!(design.voice.is_none());
    assert_eq!(draft.beats.len(), 2);
    let first = &draft.beats[0];
    assert_eq!(first.heading, range_of(&draft_text, "## Beat 1 — Arrival")?);
    let at = first.lines.first().ok_or("no beat line")?;
    assert_eq!(at.key, "at");
    assert_eq!(at.range, range_of(&draft_text, "at:: [[f04-choir-hall]]")?);
    assert!(
        matches!(at.value.as_slice(), [theos_studio::codex_view::ViewInline::Link(l)] if l.id == "f04-choir-hall"),
        "{:?}",
        at.value
    );
    let keys: Vec<&str> = first.lines.iter().map(|l| l.key.as_str()).collect();
    assert_eq!(keys, ["at", "with", "says", "when"]);
    Ok(())
}

// AC: CE-35.3
#[test]
fn design_note_paragraphs_are_regions() -> TestResult {
    let (dir, mut ws) = workspace()?;
    let floor = text(&dir, FLOOR)?;
    let draft_text = format!("{floor}\nDesign note: a synthetic remark.");
    let draft = check(&mut ws, FLOOR, &draft_text)?;
    assert_eq!(
        draft.design_notes,
        [range_of(&draft_text, "Design note: a synthetic remark.")?]
    );
    // A `[!design]` callout is a callout region, not a design-note paragraph.
    assert!(draft.callouts.iter().any(|c| c.name == "design"));
    let plain = check(&mut ws, FLOOR, &floor)?;
    assert_eq!(plain.design_notes, []);
    Ok(())
}

#[test]
fn fields_carry_their_editors() -> TestResult {
    let (dir, mut ws) = workspace()?;
    let draft_text = changed(&text(&dir, ILSE)?, "role: keeper", "role: the keeper")?;
    let draft = check(&mut ws, ILSE, &draft_text)?;
    let field = |key: &str| draft.fields.iter().find(|f| f.key == key);
    let home = field("home").ok_or("no home")?;
    assert_eq!(
        home.editor,
        FieldEditor::Link {
            kinds: vec!["location".to_owned(), "floor".to_owned()]
        }
    );
    assert!(!home.required);
    assert_eq!(home.range, range_of(&draft_text, "home: fates-shrine")?);
    let id = field("id").ok_or("no id")?;
    assert_eq!(id.editor, FieldEditor::ReadOnly);
    assert!(id.required);
    let parent = field("parent").ok_or("no parent")?;
    assert!(parent.required);
    assert_eq!(field("lens").ok_or("no lens")?.editor, FieldEditor::Entries);
    let keys: Vec<&str> = draft.fields.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(
        keys,
        ["id", "kind", "title", "parent", "home", "role", "lens"]
    );
    // The kind's fields the record lacks, in the kind's order.
    let spec = ws.registry().kind("npc").ok_or("no npc")?;
    let expected: Vec<&str> = spec
        .fields
        .iter()
        .map(|f| f.key)
        .filter(|key| !keys.contains(key))
        .collect();
    let missing: Vec<&str> = draft.missing.iter().map(|m| m.key.as_str()).collect();
    assert_eq!(missing, expected);
    assert!(missing.contains(&"status"), "{missing:?}");
    assert!(
        missing
            .iter()
            .all(|key| spec.field(key).is_some_and(|f| !f.required))
    );
    let front = draft.front.ok_or("no front")?;
    assert_eq!(front.from, 0);
    assert_eq!(
        front.to as usize,
        draft_text.find("\n---\n").ok_or("no closing")? + 4
    );
    Ok(())
}

#[test]
fn utf16_ranges_after_non_ascii() -> TestResult {
    let (dir, mut ws) = workspace()?;
    let plain = changed(&text(&dir, FLOOR)?, NOWHERE_FROM, NOWHERE_TO)?;
    let umlaut = changed(&plain, "A half-buried", "Ä half-buried")?;
    assert_eq!(umlaut.len(), plain.len() + 1);
    let a = link(&check(&mut ws, FLOOR, &plain)?, "nowhere")?.range;
    let b = link(&check(&mut ws, FLOOR, &umlaut)?, "nowhere")?.range;
    assert_eq!(
        (b.from, b.to),
        (a.from, a.to),
        "a one-character swap keeps UTF-16 offsets"
    );
    let shifted = changed(&plain, "A half-buried", "Aä half-buried")?;
    let c = link(&check(&mut ws, FLOOR, &shifted)?, "nowhere")?.range;
    assert_eq!((c.from, c.to), (a.from + 1, a.to + 1));
    Ok(())
}

/// Checks per run: few enough for a debug build, so the test is an ordinary one (Ruling R52).
const SAMPLES: usize = 5;

/// The 95th percentile of `times`, nearest rank.
fn p95(mut times: Vec<Duration>) -> Duration {
    times.sort();
    let rank = (times.len() * 95).div_ceil(100).max(1);
    times[rank - 1]
}

#[test]
fn check_on_a_250_kb_record_is_fast() -> TestResult {
    let (dir, mut ws) = workspace()?;
    let script = text(&dir, SCRIPT)?;
    let at = script.find("## Beat 1").ok_or("no beats")?;
    let (head, beats) = script.split_at(at);
    let beat_two = beats.find("## Beat 2").ok_or("no second beat")?;
    let (one, two) = beats.split_at(beat_two);
    let mut big = head.to_owned();
    let mut number = 1;
    while big.len() < 250 * 1024 {
        big.push_str(&one.replacen("## Beat 1", &format!("## Beat {number}"), 1));
        big.push_str(&two.replacen("## Beat 2", &format!("## Beat {}", number + 1), 1));
        if !big.ends_with("\n\n") {
            big.push('\n');
        }
        number += 2;
    }
    let mut times = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        let draft = check(&mut ws, SCRIPT, &big)?;
        times.push(start.elapsed());
        assert_eq!(draft.beats.len(), usize::try_from(number - 1)?);
    }
    let p95 = p95(times);
    println!("check of {} bytes: p95 {p95:?}", big.len());
    // Two budgets. 300 ms (spec §7) is the shipped app's, an optimised build (173 ms measured).
    // CI's `test` and `coverage` jobs run this in the default profile (dev build, instrumented for
    // coverage), where the same check takes 1.1 to 1.4 s; there 5 s is a regression guard with
    // room for slower runners, not the product budget (Rulings R6, R52). Intel macOS, which runs
    // only for releases, is about 3.5 times slower than Apple silicon over the whole suite (P49:
    // release run 47352812863, p95 6.6 s); its guard is 15 s.
    let budget = if cfg!(all(
        debug_assertions,
        target_os = "macos",
        target_arch = "x86_64"
    )) {
        Duration::from_secs(15)
    } else if cfg!(debug_assertions) {
        Duration::from_secs(5)
    } else {
        Duration::from_millis(300)
    };
    assert!(p95 < budget, "p95 {p95:?}, budget {budget:?}");
    Ok(())
}
