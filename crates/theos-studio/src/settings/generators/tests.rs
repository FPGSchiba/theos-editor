// Synthetic fixtures: generator tables written for these tests only.
use super::*;
use crate::settings::layers::LayerFile;

fn layered(project: &str) -> Layered {
    Layered {
        project: Some(LayerFile::parse(project).unwrap()),
        ..Layered::default()
    }
}

fn parts(p: &[&str]) -> Vec<String> {
    p.iter().map(ToString::to_string).collect()
}

fn one(project: &str, root: Option<&Path>) -> GeneratorRow {
    let mut r = rows(&layered(project), &[], root);
    assert_eq!(r.len(), 1);
    r.remove(0)
}

// AC: CE-39.4
#[test]
fn maps_default_listed_when_maps_enabled() {
    let l = Layered::default();
    let r = rows(&l, &parts(&["maps"]), None);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].id, "maps");
    assert_eq!(r[0].layer, Layer::Default);
    assert_eq!(r[0].status, GeneratorStatus::BuiltIn);
    assert_eq!(r[0].produces, vec!["map"]);
    assert_eq!(rows(&l, &parts(&["codex"]), None).len(), 0);
}

// AC: CE-39.4
#[test]
fn project_entry_replaces_default() {
    let l = layered("[generators.maps]\nadapter = \"process\"\ncommand = [\"cargo\"]\n");
    let r = rows(&l, &parts(&["maps"]), None);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].layer, Layer::Project);
    assert_eq!(r[0].adapter, "process");
    // J5: the keys the project does not name stay from the default.
    assert_eq!(r[0].produces, vec!["map"]);
}

// AC: CE-39.4
#[test]
fn builtin_known_and_unknown() {
    let known = one(
        "[generators.a]\nadapter = \"builtin\"\ngenerator = \"theos-maps\"\n",
        None,
    );
    assert_eq!(known.status, GeneratorStatus::BuiltIn);
    let unknown = one(
        "[generators.a]\nadapter = \"builtin\"\ngenerator = \"nope\"\n",
        None,
    );
    assert_eq!(unknown.status, GeneratorStatus::UnknownBuiltin);
}

// AC: CE-39.4
#[test]
fn process_command_found() {
    let r = one(
        "[generators.a]\nadapter = \"process\"\ncommand = [\"cargo\"]\n",
        None,
    );
    assert_eq!(r.status, GeneratorStatus::Ready);
}

// AC: CE-39.4
#[test]
fn process_command_not_found() {
    let r = one(
        "[generators.a]\nadapter = \"process\"\ncommand = [\"no-such-theos-tool\"]\n",
        None,
    );
    assert_eq!(
        r.status,
        GeneratorStatus::CommandNotFound("no-such-theos-tool".into())
    );
}

// AC: CE-39.4
#[test]
fn relative_command_under_root() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("tools")).unwrap();
    std::fs::write(dir.path().join("tools/run.cmd"), "").unwrap();
    let text = "[generators.a]\nadapter = \"process\"\ncommand = [\"tools/run.cmd\"]\n";
    assert_eq!(one(text, Some(dir.path())).status, GeneratorStatus::Ready);
    assert!(matches!(
        one(text, None).status,
        GeneratorStatus::CommandNotFound(_)
    ));
}

// AC: CE-39.4
#[test]
fn comfyui_is_configured_without_a_request() {
    let ok = one(
        "[generators.c]\nadapter = \"comfyui\"\nurl = \"http://127.0.0.1:1\"\n",
        None,
    );
    assert_eq!(ok.status, GeneratorStatus::Configured);
    let bad = one(
        "[generators.c]\nadapter = \"comfyui\"\nurl = \"not a url\"\n",
        None,
    );
    assert!(matches!(bad.status, GeneratorStatus::Invalid(_)));
}

// AC: CE-39.4
#[test]
fn missing_adapter_or_empty_command_is_invalid() {
    for text in [
        "[generators.a]\nproduces = [\"map\"]\n",
        "[generators.a]\nadapter = \"process\"\ncommand = []\n",
        "[generators.a]\nadapter = \"process\"\n",
        "[generators.a]\nadapter = \"builtin\"\n",
        "[generators.a]\nadapter = \"ftp\"\n",
    ] {
        assert!(
            matches!(one(text, None).status, GeneratorStatus::Invalid(_)),
            "{text}"
        );
    }
}

#[test]
fn status_serializes_adjacently_tagged() {
    let json = serde_json::to_value(GeneratorStatus::CommandNotFound("x".into())).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"kind": "command_not_found", "detail": "x"})
    );
}

// AC: CE-39.4
#[test]
fn empty_program_is_invalid() {
    let r = one(
        "[generators.a]
adapter = \"process\"
command = [\"\"]
",
        None,
    );
    assert_eq!(r.status, GeneratorStatus::Invalid("empty command".into()));
}

// AC: CE-39.4
#[test]
fn bare_name_in_root_is_not_found_unless_on_path() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("no-such-theos-tool"), "").unwrap();
    let r = one(
        "[generators.a]
adapter = \"process\"
command = [\"no-such-theos-tool\"]
",
        Some(dir.path()),
    );
    assert_eq!(
        r.status,
        GeneratorStatus::CommandNotFound("no-such-theos-tool".into())
    );
}

// AC: CE-39.4
#[test]
fn relative_path_to_a_directory_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("tools/run.cmd")).unwrap();
    let r = one(
        "[generators.a]
adapter = \"process\"
command = [\"tools/run.cmd\"]
",
        Some(dir.path()),
    );
    assert!(matches!(r.status, GeneratorStatus::CommandNotFound(_)));
}

// AC: CE-39.4
#[test]
fn absolute_command_without_root_is_ready() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("run.cmd");
    std::fs::write(&file, "").unwrap();
    let mut text = toml_edit::DocumentMut::new();
    text["generators"]["a"]["adapter"] = toml_edit::value("process");
    let mut command = toml_edit::Array::new();
    command.push(file.to_str().unwrap());
    text["generators"]["a"]["command"] = toml_edit::value(command);
    let r = one(&text.to_string(), None);
    assert_eq!(r.status, GeneratorStatus::Ready);
}

fn layers(user: &str, project: &str) -> Layered {
    Layered {
        user: Some(LayerFile::parse(user).unwrap()),
        project: Some(LayerFile::parse(project).unwrap()),
        ..Layered::default()
    }
}

fn strings(t: &toml_edit::Table, key: &str) -> Vec<String> {
    t[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}

// AC: CE-29.1
#[test]
fn a_project_can_override_only_recipes() {
    let l = layered(
        "[generators.maps]
recipes = \"maps/recipes\"
",
    );
    let p = parts(&["maps"]);
    let r = rows(&l, &p, None);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].id, "maps");
    assert_eq!(r[0].adapter, "builtin");
    assert_eq!(r[0].status, GeneratorStatus::BuiltIn);
    assert_eq!(r[0].layer, Layer::Project);
    let m = merged(&l, &p);
    assert_eq!(m[0].table["recipes"].as_str(), Some("maps/recipes"));
    assert_eq!(m[0].table["generator"].as_str(), Some("theos-maps"));
}

// AC: CE-29.1
#[test]
fn the_user_file_registers_a_generator() {
    let l = layers(
        "[generators.blockout]
adapter = \"process\"
",
        "",
    );
    let r = rows(&l, &[], None);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].id, "blockout");
    assert_eq!(r[0].layer, Layer::User);
}

// AC: CE-29.1
#[test]
fn project_beats_user_beats_default_key_by_key() {
    let l = layers(
        "[generators.maps]
produces = [\"concept\"]
",
        "[generators.maps]
recipes = \"r\"
",
    );
    let m = merged(&l, &parts(&["maps"]));
    assert_eq!(strings(&m[0].table, "produces"), vec!["concept"]);
    assert_eq!(m[0].table["recipes"].as_str(), Some("r"));
    assert_eq!(m[0].table["adapter"].as_str(), Some("builtin"));
}

// AC: CE-29.1
#[test]
fn arrays_are_replaced_not_joined() {
    let l = layers(
        "[generators.a]
command = [\"a\"]
",
        "[generators.a]
command = [\"b\", \"c\"]
",
    );
    let m = merged(&l, &[]);
    assert_eq!(strings(&m[0].table, "command"), vec!["b", "c"]);
}

// AC: CE-29.1
#[test]
fn a_non_table_entry_is_reported_not_a_table() {
    let r = rows(
        &layered(
            "[generators]
a = 1
",
        ),
        &[],
        None,
    );
    assert_eq!(r[0].status, GeneratorStatus::Invalid("not a table".into()));
}
