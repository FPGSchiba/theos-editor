//! One path a proposal touches, as the texts before and after, and the front matter read from
//! such a text.

use std::collections::BTreeMap;

use theos_content::Record;
use theos_content::yaml::Value;

/// One path a proposal touches: the record's text before and after the change. `before` is
/// `None` for a created file, `after` is `None` for a deleted one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Touch {
    /// The project-relative path, with `/`.
    pub path: String,
    /// The text before the change.
    pub before: Option<String>,
    /// The text after the change.
    pub after: Option<String>,
}

/// The top-level front-matter fields of a record text: a scalar as its text, a list as its
/// items joined with `,`. A text without valid front matter has no fields.
#[derive(Debug, Default)]
pub(crate) struct Fields(BTreeMap<String, String>);

impl Fields {
    /// Reads the fields of `text`.
    pub(crate) fn of(text: &str) -> Fields {
        let Ok(record) = Record::parse(text) else {
            return Fields::default();
        };
        let Ok(front) = record.front_matter() else {
            return Fields::default();
        };
        let mut fields = BTreeMap::new();
        for field in &front.fields {
            let text = match &field.value {
                Value::Scalar(scalar) => scalar.as_text().to_owned(),
                Value::List(list) => list
                    .items
                    .iter()
                    .map(|item| item.scalar.as_text())
                    .collect::<Vec<_>>()
                    .join(","),
                Value::Map(_) => continue,
            };
            fields.insert(field.key.clone(), text);
        }
        Fields(fields)
    }

    /// The text of `key`.
    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    /// Whether `key` is `value`.
    pub(crate) fn is(&self, key: &str, value: &str) -> bool {
        self.get(key) == Some(value)
    }
}
