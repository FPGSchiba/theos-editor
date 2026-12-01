//! The pages, in the order the settings list shows them. A new page is one file and one line in
//! [`PAGES`].

mod about;
mod appearance;
mod generators;
mod llm;
mod storage;
mod validation;

use super::{Page, Setting, Source};

/// Every page, in display order.
pub static PAGES: &[&Page] = &[
    &appearance::PAGE,
    &validation::PAGE,
    &storage::PAGE,
    &generators::PAGE,
    &llm::PAGE,
    &about::PAGE,
];

/// The definition of `key`, looked up on every [`Source::Static`] page.
#[must_use]
pub fn setting(key: &str) -> Option<&'static Setting> {
    PAGES
        .iter()
        .filter_map(|page| match page.source {
            Source::Static(settings) => Some(settings),
            _ => None,
        })
        .flat_map(|settings| settings.iter())
        .find(|setting| setting.key == key)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::settings::{DefaultValue, Layers, ValueType};

    fn all() -> impl Iterator<Item = &'static Setting> {
        PAGES.iter().flat_map(|page| match page.source {
            Source::Static(settings) => settings.iter(),
            _ => [].iter(),
        })
    }

    #[test]
    fn keys_are_unique() {
        let mut seen = HashSet::new();
        for setting in all() {
            assert!(seen.insert(setting.key), "duplicate key {}", setting.key);
        }
        let mut ids = HashSet::new();
        for page in PAGES {
            assert!(ids.insert(page.id), "duplicate page {}", page.id);
        }
        assert_eq!(PAGES.len(), 6);
    }

    #[test]
    fn defaults_match_their_type() {
        for setting in all() {
            match (setting.value, setting.default) {
                (_, DefaultValue::None)
                | (ValueType::Bool, DefaultValue::Bool(_))
                | (ValueType::Text | ValueType::Folder, DefaultValue::Text(_)) => {}
                (ValueType::Choice(choices), DefaultValue::Text(value)) => {
                    assert!(choices.iter().any(|c| c.value == value), "{}", setting.key);
                }
                (value, default) => panic!("{}: {value:?} with {default:?}", setting.key),
            }
        }
    }

    #[test]
    fn secrets_are_user_only() {
        let mut count = 0;
        for setting in all().filter(|s| s.value == ValueType::Secret) {
            count += 1;
            assert_eq!(setting.layers, Layers::UserOnly, "{}", setting.key);
            assert_eq!(setting.default, DefaultValue::None, "{}", setting.key);
        }
        assert_eq!(count, 1);
    }

    // AC: CE-39.4
    #[test]
    fn binaries_root_is_user_only() {
        let setting = setting("binaries_root").expect("defined");
        assert_eq!(setting.value, ValueType::Folder);
        assert_eq!(setting.layers, Layers::UserOnly);
    }

    // AC: CE-39.5
    #[test]
    fn theme_is_a_user_choice_of_three() {
        let setting = setting("appearance.theme").expect("defined");
        let ValueType::Choice(choices) = setting.value else {
            panic!("theme is not a choice");
        };
        let values: Vec<_> = choices.iter().map(|c| c.value).collect();
        assert_eq!(values, ["grid-noir", "grid-light", "system"]);
        assert_eq!(setting.layers, Layers::UserOnly);
    }
}
