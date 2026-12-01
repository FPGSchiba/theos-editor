//! Whether the root `Cargo.toml` changed in a part that can change a slow test's outcome.
//!
//! Most edits of the root manifest cannot: a new member, a dependency version in
//! `[workspace.dependencies]`, a lint level or a version bump change what is built only through
//! the member manifests and `Cargo.lock`, which the slow-tests check watches on their own. The
//! rest (the resolver, the edition, profiles, patches, unknown tables) changes how every test is
//! built or run.
//!
//! The rule is a deny-list: the paths in [`IGNORED`] are removed from both sides and everything
//! else is compared, so a table nobody thought of counts. That is safe by default: a doubt runs
//! the slow tests, never skips them.

use toml::Table;
use toml::Value;

/// Dotted paths of the root manifest that cannot change a slow test's outcome.
pub const IGNORED: [&str; 15] = [
    "workspace.members",
    "workspace.exclude",
    "workspace.dependencies",
    "workspace.lints",
    "workspace.metadata",
    "workspace.package.version",
    "workspace.package.repository",
    "workspace.package.license",
    "workspace.package.description",
    "workspace.package.authors",
    "workspace.package.homepage",
    "workspace.package.readme",
    "workspace.package.keywords",
    "workspace.package.categories",
    "workspace.package.publish",
];

/// Whether the root manifest changed in a part that counts. `None` is a missing file. A side
/// that does not parse counts, and so does a file that exists on one side only.
#[must_use]
pub fn counts(base: Option<&str>, head: Option<&str>) -> bool {
    match (base, head) {
        (None, None) => false,
        (Some(base), Some(head)) => match (relevant(base), relevant(head)) {
            (Some(base), Some(head)) => base != head,
            _ => true,
        },
        _ => true,
    }
}

/// The manifest without the ignored paths ([`IGNORED`]), written out as TOML with the keys of
/// every table sorted, so that comments, layout and key order do not change it; `None` when it
/// does not parse. The workspace does not turn on `toml`'s `preserve_order`, so a
/// [`toml::Table`] is a sorted map and writing it sorts the keys at every level.
#[must_use]
pub fn canonical(text: &str) -> Option<String> {
    toml::to_string(&relevant(text)?).ok()
}

/// The manifest without the ignored paths, or `None` when it does not parse.
fn relevant(text: &str) -> Option<Table> {
    let mut table = text.parse::<Table>().ok()?;
    for path in IGNORED {
        remove(&mut table, &path.split('.').collect::<Vec<_>>());
    }
    Some(table)
}

/// Removes the key at `path` from `table`; a missing segment is fine. A table the removal leaves
/// empty goes too, so a table that held only ignored keys equals one that is not there.
fn remove(table: &mut Table, path: &[&str]) {
    match path {
        [] => {}
        [last] => {
            table.remove(*last);
        }
        [first, rest @ ..] => {
            if let Some(Value::Table(inner)) = table.get_mut(*first) {
                remove(inner, rest);
                if inner.is_empty() {
                    table.remove(*first);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = r#"
[workspace]
resolver = "3"
members = ["crates/a"]

[workspace.package]
version = "0.1.0"
edition = "2024"

[workspace.dependencies]
a = "1"

[workspace.lints.rust]
x = "deny"
"#;

    fn base_with(from: &str, to: &str) -> String {
        assert!(BASE.contains(from), "fixture lacks {from}");
        BASE.replace(from, to)
    }

    #[test]
    fn identical_text_does_not_count() {
        assert!(!counts(Some(BASE), Some(BASE)));
    }

    #[test]
    fn comments_whitespace_and_key_order_do_not_count() {
        let reordered = r#"
# a comment
[workspace.lints.rust]
x = "deny"

[workspace.dependencies]
a = "1"

[workspace.package]
edition = "2024"
version = "0.1.0"   # same

[workspace]
members = ["crates/a"]
resolver = "3"
"#;
        assert!(!counts(Some(BASE), Some(reordered)));
    }

    #[test]
    fn ignored_parts_do_not_count() {
        let changes = [
            base_with(
                r#"members = ["crates/a"]"#,
                r#"members = ["crates/a", "crates/b"]"#,
            ),
            base_with(r#"a = "1""#, "a = \"1\"\nb = \"2\""),
            base_with(r#"x = "deny""#, r#"x = "warn""#),
            base_with(r#"version = "0.1.0""#, r#"version = "0.2.0""#),
            format!("{BASE}\n[workspace.metadata.docs]\nk = 1\n"),
        ];
        for changed in changes {
            assert!(!counts(Some(BASE), Some(&changed)), "{changed}");
        }
    }

    #[test]
    fn every_ignored_path_is_removed() {
        for path in IGNORED {
            let mut table = Table::new();
            let mut cursor = &mut table;
            let segments: Vec<&str> = path.split('.').collect();
            for (index, segment) in segments.iter().enumerate() {
                if index + 1 == segments.len() {
                    cursor.insert((*segment).to_owned(), Value::Integer(1));
                } else {
                    cursor = match cursor
                        .entry((*segment).to_owned())
                        .or_insert_with(|| Value::Table(Table::new()))
                    {
                        Value::Table(inner) => inner,
                        _ => unreachable!("only tables are inserted"),
                    };
                }
            }
            let text = table.to_string();
            assert!(!counts(Some("[workspace]\n"), Some(&text)), "{path}");
        }
    }

    #[test]
    fn edition_and_resolver_count() {
        assert!(counts(Some(BASE), Some(&base_with("2024", "2021"))));
        assert!(counts(Some(BASE), Some(&base_with(r#""3""#, r#""2""#))));
    }

    #[test]
    fn profile_patch_and_unknown_tables_count() {
        for extra in [
            "[profile.test]\nopt-level = 3\n",
            "[patch.crates-io]\nfoo = { path = \"foo\" }\n",
            "[foo]\nbar = 1\n",
        ] {
            let changed = format!("{BASE}\n{extra}");
            assert!(counts(Some(BASE), Some(&changed)), "{extra}");
        }
    }

    #[test]
    fn unparsable_or_missing_sides_count() {
        assert!(counts(Some(BASE), Some("[workspace")));
        assert!(counts(Some("[workspace"), Some(BASE)));
        assert!(counts(None, Some(BASE)));
        assert!(counts(Some(BASE), None));
        assert!(!counts(None, None));
    }

    #[test]
    fn canonical_text_sorts_keys_and_drops_ignored_parts() {
        let reordered = r#"
[workspace.lints.rust]
x = "warn"

[workspace.package]
version = "9.9.9"
edition = "2024"

[workspace]
members = ["crates/b"]
resolver = "3"
"#;
        // Keys in another order and other ignored values give the same text.
        assert_eq!(canonical(BASE), canonical(reordered));
        assert_eq!(
            canonical(BASE).as_deref(),
            Some("[workspace]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"2024\"\n")
        );
    }

    #[test]
    fn canonical_text_changes_with_a_counted_part_and_fails_on_bad_toml() {
        assert_ne!(canonical(BASE), canonical(&base_with("2024", "2021")));
        assert_eq!(canonical("[workspace"), None);
    }
}
