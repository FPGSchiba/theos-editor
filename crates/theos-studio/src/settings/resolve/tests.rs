use std::fs;
use std::path::Path;

use toml_edit::Value;

use super::{Layered, bool_of, get_bool, get_text, load, resolve};
use crate::settings::{DefaultValue, Layer, Layers, Setting, ValueType, setting};

const fn both(key: &'static str, default: DefaultValue) -> Setting {
    Setting {
        key,
        label: "Test",
        help: "",
        value: ValueType::Text,
        default,
        layers: Layers::Both,
    }
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn layered(user: &str, project: &str) -> (tempfile::TempDir, Layered) {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "user/settings.toml", user);
    write(dir.path(), "proj/.theos/settings.toml", project);
    let loaded = load(
        Some(&dir.path().join("user")),
        Some(&dir.path().join("proj")),
    )
    .unwrap();
    (dir, loaded)
}

fn text(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str)
}

// AC: CE-39.1
#[test]
fn value_from_default_user_and_project_shows_its_layer() {
    let (_dir, l) = layered("b = \"user\"\n", "c = \"project\"\n");
    let a = resolve(&l, &both("a", DefaultValue::Text("default")));
    let b = resolve(&l, &both("b", DefaultValue::None));
    let c = resolve(&l, &both("c", DefaultValue::None));
    assert_eq!(
        (a.layer, text(a.value.as_ref())),
        (Layer::Default, Some("default"))
    );
    assert_eq!(
        (b.layer, text(b.value.as_ref())),
        (Layer::User, Some("user"))
    );
    assert_eq!(
        (c.layer, text(c.value.as_ref())),
        (Layer::Project, Some("project"))
    );
}

// AC: CE-39.1
#[test]
fn project_beats_user_for_both() {
    let (_dir, l) = layered("k = \"user\"\n", "k = \"project\"\n");
    let r = resolve(&l, &both("k", DefaultValue::Text("default")));
    assert_eq!(
        (r.layer, text(r.value.as_ref())),
        (Layer::Project, Some("project"))
    );
    let layers: Vec<_> = r.per_layer.iter().map(|(l, _)| *l).collect();
    assert_eq!(layers, [Layer::Default, Layer::User, Layer::Project]);
    assert_eq!(r.problems, Vec::<String>::new());
}

// AC: CE-39.4
#[test]
fn user_only_key_in_project_file_is_a_problem_and_has_no_effect() {
    let (_dir, l) = layered("", "binaries_root = \"D:/x\"\n");
    let r = resolve(&l, setting("binaries_root").unwrap());
    assert_eq!((r.layer, r.value.is_none()), (Layer::Default, true));
    assert_eq!(
        r.problems,
        ["`binaries_root` in the project file has no effect: it is set per machine"]
    );
}

#[test]
fn broken_user_file_counts_as_absent_with_a_problem() {
    let (_dir, l) = layered("k = = 1\n", "");
    assert!(l.user.is_none());
    let problem = l.user_problem.as_deref().unwrap();
    assert!(problem.contains("settings.toml"), "{problem}");
    let r = resolve(&l, &both("k", DefaultValue::Text("default")));
    assert_eq!(r.layer, Layer::Default);
}

#[test]
fn missing_files_are_empty_layers_and_getters_read_them() {
    let dir = tempfile::tempdir().unwrap();
    let l = load(Some(dir.path()), Some(dir.path())).unwrap();
    assert!(l.user.is_none() && l.project.is_none() && l.user_problem.is_none());
    let none = load(None, None).unwrap();
    assert_eq!(
        get_text(&none, "appearance.theme").as_deref(),
        Some("system")
    );
    let (_d, l) = layered("binaries_root = \"D:/b\"\n", "");
    assert_eq!(get_text(&l, "binaries_root").as_deref(), Some("D:/b"));
    assert_eq!(get_bool(&l, "binaries_root"), None);
}

#[test]
fn project_only_key_in_user_file_is_a_problem() {
    let (_dir, l) = layered(
        "p = \"x\"
",
        "",
    );
    let project_only = Setting {
        layers: Layers::ProjectOnly,
        ..both("p", DefaultValue::None)
    };
    let r = resolve(&l, &project_only);
    assert!(r.value.is_none());
    assert_eq!(
        r.problems,
        ["`p` in the user file has no effect: it is set per project"]
    );
}

#[test]
fn get_bool_reads_a_bool() {
    let (_dir, l) = layered(
        "on = true
text = \"x\"
",
        "",
    );
    let bool_setting = |key| Setting {
        value: ValueType::Bool,
        ..both(key, DefaultValue::None)
    };
    assert_eq!(bool_of(&l, &bool_setting("on")), Some(true));
    assert_eq!(bool_of(&l, &bool_setting("text")), None);
    assert_eq!(bool_of(&l, &bool_setting("missing")), None);
}
