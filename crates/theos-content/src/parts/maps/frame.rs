//! `schema/frame`: what the entry types of a map version's `frame` (data model §8) cannot say.
//! The field's type, [`FieldType::Frame`](crate::kinds::FieldType::Frame), types each entry
//! (`schema/value`) and makes `parent` a link to a map version (`link/dangling`, `link/kind`);
//! this check adds that `size_m` is required, that a child map has `parent` and `origin_m`
//! together, and that `levels` are level ids (slugs).

use crate::kinds::{CheckInput, KindCheck, Problem, ValueRef};
use crate::yaml::{Entry, EntryValue, Map, Value};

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
    if find(map, "size_m").is_none() {
        problems.push(Problem {
            span: ValueRef::Map(map).span(),
            message: "`frame` must have `size_m`, the width and height in metres".to_owned(),
        });
    }
    match (find(map, "parent"), find(map, "origin_m")) {
        (Some(alone), None) | (None, Some(alone)) => problems.push(Problem {
            span: alone.key_span,
            message: format!(
                "`frame.{}` must be given together with the other of `parent` and `origin_m` \
                 (a child map has both)",
                alone.key
            ),
        }),
        _ => {}
    }
    if let Some(Entry {
        value: EntryValue::List(list),
        ..
    }) = find(map, "levels")
    {
        problems.extend(
            list.items
                .iter()
                .filter(|item| {
                    let text = item.scalar.as_text();
                    !text.is_empty() && !is_slug(text)
                })
                .map(|item| Problem {
                    span: item.scalar.span,
                    message: format!(
                        "`frame.levels` must be a list of level ids (slugs), not `{}`",
                        item.scalar.as_text()
                    ),
                }),
        );
    }
    problems.sort_by_key(|p| p.span.start);
    problems
}

fn find<'a>(map: &'a Map, key: &str) -> Option<&'a Entry> {
    map.entries.iter().find(|entry| entry.key == key)
}

fn is_slug(text: &str) -> bool {
    text.split('-').all(|part| {
        !part.is_empty() && part.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::record;
    use crate::text::Span;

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
    fn what_the_entry_types_cannot_say_is_a_problem() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(run("frame:\n  levels: [a]\n")?, ["levels: [a]\n"]);
        assert_eq!(
            run("frame:\n  size_m: [1, 2]\n  parent: a-v1\n")?,
            ["parent"]
        );
        assert_eq!(
            run("frame:\n  size_m: [1, 2]\n  origin_m: [0, 0]\n")?,
            ["origin_m"]
        );
        assert_eq!(
            run("frame:\n  size_m: [1, 2]\n  levels: [a, B_c, x-]\n")?,
            ["B_c", "x-"]
        );
        Ok(())
    }
}
