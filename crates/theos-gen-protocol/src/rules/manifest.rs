//! The manifest rules, each one function of [`super::MANIFEST_RULES`].

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;

use super::path::relative_inside;
use super::{RESULT_TEXT_MAX, Violation};
use crate::{Description, Manifest, Request};

/// `manifest.generator`: `name@version` of the description.
pub fn generator(m: &Manifest, d: &Description, _r: &Request, _o: &Path) -> Vec<Violation> {
    let want = format!("{}@{}", d.name, d.version);
    if m.generator == want {
        return Vec::new();
    }
    vec![Violation::new(
        "manifest.generator",
        format!("`generator` is `{}`, expected `{want}`", m.generator),
    )]
}

/// `manifest.echo`: recipe, seed and inputs repeat the request.
pub fn echo(m: &Manifest, _d: &Description, r: &Request, _o: &Path) -> Vec<Violation> {
    let mut found = Vec::new();
    if m.recipe != r.recipe {
        found.push(Violation::new(
            "manifest.echo",
            format!("`recipe` is `{}`, the request had `{}`", m.recipe, r.recipe),
        ));
    }
    if m.seed != r.seed {
        found.push(Violation::new(
            "manifest.echo",
            format!("`seed` is {}, the request had {}", m.seed, r.seed),
        ));
    }
    let same = m.inputs.len() == r.inputs.len()
        && r.inputs
            .iter()
            .all(|(k, v)| m.inputs.get(k).is_some_and(|w| same_value(v, w)));
    if !same {
        found.push(Violation::new(
            "manifest.echo",
            "`inputs` differ from the request's inputs",
        ));
    }
    found
}

/// JSON equality where `1` and `1.0` are the same number.
fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_value(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| same_value(v, w)))
        }
        _ => a == b,
    }
}

/// `manifest.output-path` and `manifest.output-missing`: every output is a relative path that
/// stays inside `out` and names an existing file.
pub fn output_paths(m: &Manifest, _d: &Description, _r: &Request, out: &Path) -> Vec<Violation> {
    let mut found = Vec::new();
    for (role, path) in &m.outputs {
        match relative_inside(path) {
            None => found.push(Violation::new(
                "manifest.output-path",
                format!(
                    "output `{role}` is `{path}`, not a relative path inside the output folder"
                ),
            )),
            Some(inside) if linked_component(out, &inside) => found.push(Violation::new(
                "manifest.output-path",
                format!("output `{role}` is `{path}`, which is a symbolic link"),
            )),
            Some(inside) if !out.join(&inside).is_file() => found.push(Violation::new(
                "manifest.output-missing",
                format!("output `{role}` names `{path}`, which is not a file in the output folder"),
            )),
            Some(_) => {}
        }
    }
    found
}

/// Whether the path, or a folder on its way, is a symbolic link: its target may lie outside `out`.
pub(crate) fn linked_component(out: &Path, inside: &str) -> bool {
    let mut current = out.to_path_buf();
    inside.split('/').any(|part| {
        current.push(part);
        std::fs::symlink_metadata(&current).is_ok_and(|m| m.file_type().is_symlink())
    })
}

/// `manifest.result-key`: `^[a-z][a-z0-9_]*$`.
pub fn result_keys(m: &Manifest, _d: &Description, _r: &Request, _o: &Path) -> Vec<Violation> {
    m.results
        .keys()
        .filter(|k| !is_result_key(k))
        .map(|k| {
            Violation::new(
                "manifest.result-key",
                format!("result key `{k}` does not match ^[a-z][a-z0-9_]*$"),
            )
        })
        .collect()
}

fn is_result_key(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// `manifest.result-value`: numbers, booleans or strings of at most [`RESULT_TEXT_MAX`] characters.
pub fn result_values(m: &Manifest, _d: &Description, _r: &Request, _o: &Path) -> Vec<Violation> {
    let mut found = Vec::new();
    for (key, value) in &m.results {
        let problem = match value {
            Value::Number(_) | Value::Bool(_) => continue,
            Value::String(s) if s.chars().count() <= RESULT_TEXT_MAX => continue,
            Value::String(s) => format!(
                "is a string of {} characters, at most {RESULT_TEXT_MAX} are allowed",
                s.chars().count()
            ),
            _ => "is not a number, boolean or string".to_owned(),
        };
        found.push(Violation::new(
            "manifest.result-value",
            format!("result `{key}` {problem}"),
        ));
    }
    found
}

/// `manifest.constraint`: for every `<name>_ok` key, `<name>_ok` is a boolean, `<name>` is
/// present and `<name>_min` and `<name>_max`, when present, are numbers.
pub fn constraints(m: &Manifest, _d: &Description, _r: &Request, _o: &Path) -> Vec<Violation> {
    let mut found = Vec::new();
    for (key, ok) in &m.results {
        let Some(name) = key.strip_suffix("_ok") else {
            continue;
        };
        let mut bad = |detail: String| found.push(Violation::new("manifest.constraint", detail));
        if !ok.is_boolean() {
            bad(format!("`{key}` must be a boolean"));
        }
        if !m.results.contains_key(name) {
            bad(format!(
                "`{key}` is present but the value key `{name}` is not"
            ));
        }
        for bound in ["min", "max"] {
            let bound_key = format!("{name}_{bound}");
            if m.results.get(&bound_key).is_some_and(|v| !v.is_number()) {
                bad(format!("`{bound_key}` must be a number"));
            }
        }
    }
    found
}

/// `manifest.frame`: `size_m` is two positive, finite numbers.
pub fn frame(m: &Manifest, _d: &Description, _r: &Request, _o: &Path) -> Vec<Violation> {
    let Some(frame) = &m.frame else {
        return Vec::new();
    };
    if frame.size_m.iter().all(|n| n.is_finite() && *n > 0.0) {
        return Vec::new();
    }
    vec![Violation::new(
        "manifest.frame",
        format!(
            "`frame.size_m` {:?} must be two positive numbers",
            frame.size_m
        ),
    )]
}

/// `manifest.levels`: unique ids and strictly rising elevations.
pub fn levels(m: &Manifest, _d: &Description, _r: &Request, _o: &Path) -> Vec<Violation> {
    let Some(levels) = m.frame.as_ref().and_then(|f| f.levels.as_ref()) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut ids = BTreeSet::new();
    for level in levels {
        if !ids.insert(level.id.as_str()) {
            found.push(Violation::new(
                "manifest.levels",
                format!("level id `{}` appears more than once", level.id),
            ));
        }
    }
    for pair in levels.windows(2) {
        if pair[1].elevation_m.partial_cmp(&pair[0].elevation_m) != Some(Ordering::Greater) {
            found.push(Violation::new(
                "manifest.levels",
                format!(
                    "level `{}` ({} m) does not rise above `{}` ({} m)",
                    pair[1].id, pair[1].elevation_m, pair[0].id, pair[0].elevation_m
                ),
            ));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::rules::fixtures::{example, write_outputs};
    use crate::rules::{self, Violation};
    use crate::{Description, Manifest, Request};

    fn check(edit: impl FnOnce(&mut Manifest, &mut Description, &mut Request)) -> Vec<Violation> {
        let dir = tempfile::tempdir().unwrap();
        let (mut d, mut req, mut m) = example();
        write_outputs(&m, dir.path());
        edit(&mut m, &mut d, &mut req);
        rules::manifest(&m, &d, &req, dir.path())
    }

    fn ids(found: &[Violation]) -> Vec<&'static str> {
        found.iter().map(|v| v.rule).collect()
    }

    fn results(m: &mut Manifest, v: Value) {
        let Value::Object(map) = v else {
            panic!("not an object");
        };
        m.results = map;
    }

    // AC: CE-29.5
    #[test]
    fn the_generator_must_be_name_at_version() {
        let found = check(|m, _, _| m.generator = "theos-maps@2".into());
        assert_eq!(ids(&found), ["manifest.generator"]);
    }

    // AC: CE-29.5
    #[test]
    fn recipe_seed_and_inputs_must_echo_the_request() {
        let found = check(|m, _, r| {
            m.recipe = "other".into();
            m.seed = 2;
            r.inputs.insert("floor".into(), json!(1));
        });
        assert_eq!(ids(&found), ["manifest.echo"; 3]);
        let same = check(|m, _, r| {
            r.inputs.insert("floor".into(), json!(1));
            m.inputs.insert("floor".into(), json!(1.0));
        });
        assert_eq!(same, vec![]);
    }

    // AC: CE-29.5
    #[test]
    fn an_output_outside_out_is_a_violation() {
        let absolute = std::env::temp_dir().join("y.png").display().to_string();
        let found = check(|m, _, _| {
            m.outputs.insert("x".into(), "../x.png".into());
            m.outputs.insert("y".into(), absolute);
            m.outputs.insert("z".into(), "a/../../z.png".into());
        });
        assert_eq!(ids(&found), ["manifest.output-path"; 3]);
    }

    // AC: CE-29.5
    #[test]
    fn an_output_that_is_a_symbolic_link_is_a_violation() {
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.png"), "x").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (d, req, mut m) = example();
        m.outputs.clear();
        m.outputs.insert("a".into(), "link.png".into());
        m.outputs.insert("b".into(), "linked-dir/secret.png".into());
        let file_link = make_link(
            &outside.path().join("secret.png"),
            &dir.path().join("link.png"),
        );
        let dir_link = make_link(outside.path(), &dir.path().join("linked-dir"));
        if let Err(e) = file_link.and(dir_link) {
            eprintln!("symbolic links cannot be created here ({e}); skipping the assertion");
            return;
        }
        let found = rules::manifest(&m, &d, &req, dir.path());
        assert_eq!(ids(&found), ["manifest.output-path"; 2]);
        assert!(found.iter().all(|v| v.detail.contains("symbolic link")));
    }

    #[cfg(unix)]
    fn make_link(target: &std::path::Path, link: &std::path::Path) -> std::io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    #[cfg(windows)]
    fn make_link(target: &std::path::Path, link: &std::path::Path) -> std::io::Result<()> {
        if target.is_dir() {
            std::os::windows::fs::symlink_dir(target, link)
        } else {
            std::os::windows::fs::symlink_file(target, link)
        }
    }

    // AC: CE-29.5
    #[test]
    fn an_output_that_does_not_exist_is_a_violation() {
        let found = check(|m, _, _| {
            m.outputs.insert("x".into(), "gone.png".into());
        });
        assert_eq!(ids(&found), ["manifest.output-missing"]);
    }

    // AC: CE-29.5
    #[test]
    fn a_result_key_with_a_capital_is_a_violation() {
        let found = check(|m, _, _| results(m, json!({"Relief": 1, "ok_1": 2, "1a": 3, "": 4})));
        assert_eq!(ids(&found), ["manifest.result-key"; 3]);
    }

    // AC: CE-29.5
    #[test]
    fn result_values_are_numbers_booleans_or_short_strings() {
        let long = "x".repeat(201);
        let found = check(|m, _, _| results(m, json!({"a": long, "b": null, "c": [1], "d": "x"})));
        assert_eq!(ids(&found), ["manifest.result-value"; 3]);
        let edge = check(|m, _, _| results(m, json!({"a": "é".repeat(200)})));
        assert_eq!(edge, vec![]);
    }

    // AC: CE-29.5
    #[test]
    fn a_201_character_result_text_is_a_violation() {
        let found = check(|m, _, _| results(m, json!({"note": "x".repeat(201)})));
        assert_eq!(ids(&found), ["manifest.result-value"]);
    }

    // AC: CE-29.5
    #[test]
    fn an_ok_key_without_its_value_key_is_a_violation() {
        let found = check(|m, _, _| results(m, json!({"relief_ok": true})));
        assert_eq!(ids(&found), ["manifest.constraint"]);
        let found = check(|m, _, _| results(m, json!({"relief": 3, "relief_ok": "yes"})));
        assert_eq!(ids(&found), ["manifest.constraint"]);
        let found = check(|m, _, _| {
            results(
                m,
                json!({"relief": 3, "relief_ok": true, "relief_min": "a", "relief_max": 9}),
            );
        });
        assert_eq!(ids(&found), ["manifest.constraint"]);
        let fine = check(|m, _, _| {
            results(
                m,
                json!({"relief": 3, "relief_ok": true, "relief_min": 1, "relief_max": 9}),
            );
        });
        assert_eq!(fine, vec![]);
    }

    // AC: CE-29.5
    #[test]
    fn a_frame_needs_positive_sizes() {
        let found = check(|m, _, _| m.frame.as_mut().unwrap().size_m = [0.0, 5.0]);
        assert_eq!(ids(&found), ["manifest.frame"]);
        let found = check(|m, _, _| m.frame.as_mut().unwrap().size_m = [5.0, -1.0]);
        assert_eq!(ids(&found), ["manifest.frame"]);
        let found = check(|m, _, _| m.frame.as_mut().unwrap().size_m = [f64::NAN, 5.0]);
        assert_eq!(ids(&found), ["manifest.frame"]);
    }

    // AC: CE-29.5
    #[test]
    fn levels_must_rise() {
        let found = check(|m, _, _| {
            m.frame.as_mut().unwrap().levels = serde_json::from_value(
                json!([{"id": "ground", "elevation_m": 0}, {"id": "gallery", "elevation_m": 0}]),
            )
            .unwrap();
        });
        assert_eq!(ids(&found), ["manifest.levels"]);
    }

    // AC: CE-29.5
    #[test]
    fn level_ids_must_be_unique() {
        let found = check(|m, _, _| {
            m.frame.as_mut().unwrap().levels = serde_json::from_value(
                json!([{"id": "a", "elevation_m": 0}, {"id": "a", "elevation_m": 3}]),
            )
            .unwrap();
        });
        assert_eq!(ids(&found), ["manifest.levels"]);
    }
}
