use std::fmt::Write as _;
use std::fs;

use proptest::prelude::*;
use toml_edit::Value;

use super::{LayerFile, write_user};
use crate::settings::SettingsError;

const USER: &str = include_str!("../../../tests/fixtures/settings/user-crlf-bom.toml");
const PROJECT: &str = include_str!("../../../tests/fixtures/settings/project-comments.toml");

fn int(file: &LayerFile, key: &str) -> Option<i64> {
    file.get(key).and_then(|v| v.as_integer())
}

/// The fixture with CRLF line ends whatever git did to it on checkout.
fn user_crlf() -> String {
    USER.replace("\r\n", "\n").replace('\n', "\r\n")
}

// AC: CE-39.1
#[test]
fn get_finds_all_three_spellings() {
    for text in ["a.b = 1\n", "[a]\nb = 1\n", "a = { b = 1 }\n"] {
        let file = LayerFile::parse(text).unwrap();
        assert_eq!(int(&file, "a.b"), Some(1), "{text}");
        assert_eq!(int(&file, "a.c"), None, "{text}");
        assert_eq!(file.keys(), vec!["a.b".to_string()], "{text}");
    }
}

#[test]
fn set_changes_only_that_key() {
    let mut file = LayerFile::parse(PROJECT).unwrap();
    file.set("validation.broken_link", Value::from("warning"))
        .unwrap();
    let out = file.render();
    let (a, b): (Vec<_>, Vec<_>) = (PROJECT.lines().collect(), out.lines().collect());
    assert_eq!(a.len(), b.len());
    let diff: Vec<_> = a.iter().zip(&b).filter(|(x, y)| x != y).collect();
    assert_eq!(diff.len(), 1);
    assert_eq!(*diff[0].1, "broken_link = \"warning\"   # trailing note");
}

#[test]
fn set_creates_a_normal_table_when_absent() {
    let mut file = LayerFile::parse("x = 1\n").unwrap();
    file.set("a.b", Value::from(2)).unwrap();
    assert_eq!(file.render(), "x = 1\n\n[a]\nb = 2\n");
}

#[test]
fn set_keeps_crlf_and_bom() {
    let mut file = LayerFile::parse(&user_crlf()).unwrap();
    file.set("appearance.theme", Value::from("light")).unwrap();
    let out = file.render();
    assert!(out.starts_with('\u{feff}'));
    assert!(!out.replace("\r\n", "").contains('\n'));
    assert!(out.contains("theme = \"light\" # keep\r\n"));
}

#[test]
fn render_without_crlf_or_bom_stays_lf() {
    let file = LayerFile::parse(PROJECT).unwrap();
    assert_eq!(file.render(), PROJECT);
}

#[test]
fn remove_drops_an_emptied_table() {
    let mut file = LayerFile::parse("[a]\nb = 1\n\n[c]\nd = 1\ne = 2\n").unwrap();
    assert!(file.remove("a.b"));
    assert!(!file.remove("a.b"));
    assert!(file.remove("c.d"));
    let out = file.render();
    assert!(!out.contains("[a]"));
    assert!(out.contains("[c]") && out.contains("e = 2"));
}

#[test]
fn set_inside_inline_table_stays_inline() {
    let mut file = LayerFile::parse("a = { b = 1, c = 2 }\n").unwrap();
    file.set("a.b", Value::from(5)).unwrap();
    assert_eq!(file.render(), "a = { b = 5, c = 2 }\n");
}

fn fixture_text(order: &[usize], comments: &[String]) -> String {
    let mut text = String::new();
    for (i, k) in order.iter().enumerate() {
        let comment = &comments[i % comments.len()];
        writeln!(text, "# {comment}\nk{k} = {k}").unwrap();
    }
    text
}

proptest! {
    #[test]
    fn untouched_lines_stay(
        order in Just((0..6usize).collect::<Vec<_>>()).prop_shuffle(),
        comments in proptest::collection::vec("[a-z ]{0,12}", 1..4),
    ) {
        let text = fixture_text(&order, &comments);
        let mut file = LayerFile::parse(&text).unwrap();
        file.set("k0", Value::from(99)).unwrap();
        let out = file.render();
        prop_assert_eq!(text.lines().count(), out.lines().count());
        for (a, b) in text.lines().zip(out.lines()) {
            if a.starts_with("k0 ") {
                prop_assert_eq!(b, "k0 = 99");
            } else {
                prop_assert_eq!(a, b);
            }
        }
    }
}

#[test]
fn write_user_is_atomic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub").join("settings.toml");
    write_user(&path, "a = 1\n").unwrap();
    write_user(&path, "a = 2\n").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "a = 2\n");
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn a_failing_rename_leaves_the_old_file() {
    let dir = tempfile::tempdir().unwrap();
    // A directory as the target makes `persist` fail.
    let target = dir.path().join("settings.toml");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("old.txt"), "old").unwrap();
    assert!(write_user(&target, "a = 1\n").is_err());
    assert_eq!(fs::read_to_string(target.join("old.txt")).unwrap(), "old");
    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        1,
        "no temp file left"
    );
}

#[test]
fn parse_reports_broken_toml() {
    assert!(LayerFile::parse("a = = 1").is_err());
}

#[test]
fn set_through_a_scalar_is_refused() {
    let mut file = LayerFile::parse("a = 1\n").unwrap();
    let err = file.set("a.b", Value::from(2)).unwrap_err();
    assert!(matches!(err, SettingsError::Type { ref key, .. } if key == "a.b"));
    assert_eq!(file.render(), "a = 1\n");
}

#[test]
fn set_three_levels_has_no_empty_header() {
    let mut file = LayerFile::parse("").unwrap();
    file.set("a.b.c", Value::from(1)).unwrap();
    assert_eq!(file.render(), "[a.b]\nc = 1\n");
}

#[test]
fn set_new_key_in_crlf_file_gets_crlf() {
    let mut file = LayerFile::parse(&user_crlf()).unwrap();
    file.set("editor.font", Value::from("mono")).unwrap();
    let out = file.render();
    assert!(out.contains("[editor]\r\nfont = \"mono\"\r\n"));
    assert!(!out.replace("\r\n", "").contains('\n'));
}

// AC: CE-39.3
#[test]
fn parse_error_never_quotes_the_source() {
    for text in ["llm.api_key = \"sk-abc", "[llm]\napi_key = \"sk-abc"] {
        let Err(SettingsError::Toml { message, .. }) = LayerFile::parse(text) else {
            panic!("{text} must not parse");
        };
        assert!(!message.contains("sk-abc"), "{message}");
        assert!(
            message.contains("line") && message.contains("column"),
            "{message}"
        );
    }
}
