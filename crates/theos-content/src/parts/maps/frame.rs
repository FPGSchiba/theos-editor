//! `schema/frame`: the shape of a map version's `frame` (data model §8). The field's type is an
//! open map; this check gives its entries their types: `size_m` (required) and `origin_m` two
//! numbers, `parent` a text, `levels` a list of slugs. A child map has `parent` and `origin_m`
//! together. Whether `parent` names a map version is the lore rule `version/frame-parent`.

use crate::kinds::{CheckInput, KindCheck, Problem, ValueRef};
use crate::text::Span;
use crate::yaml::{Entry, EntryValue, Lexical, Map, Value};

/// The check of the `frame` field of a map version.
pub(crate) const FRAME: KindCheck = KindCheck {
    rule: "schema/frame",
    run: frame,
};

/// Judges a `frame` that is a map; any other shape is `schema/value`'s.
fn frame(input: &CheckInput<'_>) -> Vec<Problem> {
    let Some(Value::Map(map)) = input.front.get("frame").map(|field| &field.value) else {
        return Vec::new();
    };
    let mut problems = Vec::new();
    for entry in &map.entries {
        let ok = match entry.key.as_str() {
            "size_m" | "origin_m" => two_numbers(&entry.value),
            "parent" => text(&entry.value),
            "levels" => slugs(&entry.value, &mut problems),
            _ => true,
        };
        if !ok {
            problems.push(problem(value_span(&entry.value), entry, what(&entry.key)));
        }
    }
    let size = find(map, "size_m");
    if size.is_none() {
        problems.push(Problem {
            span: ValueRef::Map(map).span(),
            message: "`frame` must have `size_m`, the width and height in metres".to_owned(),
        });
    }
    match (find(map, "parent"), find(map, "origin_m")) {
        (Some(alone), None) | (None, Some(alone)) => problems.push(problem(
            alone.key_span,
            alone,
            "given together with the other of `parent` and `origin_m` (a child map has both)",
        )),
        _ => {}
    }
    problems.sort_by_key(|p| p.span.start);
    problems
}

fn find<'a>(map: &'a Map, key: &str) -> Option<&'a Entry> {
    map.entries.iter().find(|entry| entry.key == key)
}

fn problem(span: Span, entry: &Entry, what: &str) -> Problem {
    Problem {
        span,
        message: format!("`frame.{}` must be {what}", entry.key),
    }
}

fn what(key: &str) -> &'static str {
    match key {
        "parent" => "the id of the map version the map sits in",
        "levels" => "a list of level ids",
        _ => "two numbers in metres",
    }
}

fn value_span(value: &EntryValue) -> Span {
    ValueRef::of_entry(value).span()
}

fn is_number(lexical: Lexical) -> bool {
    matches!(lexical, Lexical::Integer | Lexical::Decimal)
}

fn two_numbers(value: &EntryValue) -> bool {
    match value {
        EntryValue::List(list) => {
            list.items.len() == 2 && list.items.iter().all(|i| is_number(i.scalar.lexical()))
        }
        EntryValue::Scalar(_) => false,
    }
}

fn text(value: &EntryValue) -> bool {
    matches!(value, EntryValue::Scalar(scalar) if !scalar.as_text().is_empty())
}

/// A list of slugs; one problem per bad item is pushed here, so the list itself is fine.
fn slugs(value: &EntryValue, problems: &mut Vec<Problem>) -> bool {
    let EntryValue::List(list) = value else {
        return false;
    };
    for item in &list.items {
        if !is_slug(item.scalar.as_text()) {
            problems.push(Problem {
                span: item.scalar.span,
                message: format!(
                    "`frame.levels` must be a list of level ids (slugs), not `{}`",
                    item.scalar.as_text()
                ),
            });
        }
    }
    true
}

fn is_slug(text: &str) -> bool {
    !text.is_empty()
        && text.split('-').all(|part| {
            !part.is_empty() && part.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9'))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::record;

    /// `(text under the span)` of each problem of `front`.
    fn run(front: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let record = record(front, "");
        let parsed = record.front_matter().map_err(ToString::to_string)?;
        let input = CheckInput {
            id: "m-v1",
            front: parsed,
            kind_span: Span::new(0, 0),
        };
        Ok((FRAME.run)(&input)
            .into_iter()
            .map(|p| p.span.get(record.text()).unwrap_or_default().to_owned())
            .collect())
    }

    // AC: CE-29.2
    #[test]
    fn frames_of_every_shape_the_data_model_names_pass() -> Result<(), Box<dyn std::error::Error>> {
        let none: Vec<String> = Vec::new();
        assert_eq!(run("frame:\n  size_m: [24000, 24000]\n")?, none);
        let child = "frame:\n  size_m: [800, 600.5]\n  parent: a-v1\n  origin_m: [-3, 4]\n";
        assert_eq!(run(child)?, none);
        assert_eq!(
            run("frame:\n  size_m: [4, 3]\n  levels: [ground, gallery-2]\n")?,
            none
        );
        assert_eq!(run("frame: x\n")?, none, "the shape is schema/value's");
        assert_eq!(run("title: x\n")?, none);
        Ok(())
    }

    // AC: CE-29.2
    #[test]
    fn malformed_frames_are_problems() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(run("frame:\n  size_m: 3\n")?, ["3"]);
        assert_eq!(run("frame:\n  size_m: [3, \"4\"]\n")?, ["[3, \"4\"]"]);
        assert_eq!(run("frame:\n  size_m: [1, 2, 3]\n")?, ["[1, 2, 3]"]);
        assert_eq!(
            run("frame:\n  size_m: [1, 2]\n  parent: a-v1\n")?,
            ["parent"]
        );
        assert_eq!(run("frame:\n  size_m: [1, 2]\n  levels: x\n")?, ["x"]);
        assert_eq!(
            run("frame:\n  size_m: [1, 2]\n  levels: [a, B_c]\n")?,
            ["B_c"]
        );
        assert_eq!(
            run("frame:\n  size_m: [1, 2]\n  parent: [a]\n  origin_m: [0, 0]\n")?,
            ["[a]"]
        );
        Ok(())
    }
}
