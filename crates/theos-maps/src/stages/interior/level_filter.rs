//! The `level` parameter every mission rule shares (spec §5.8): a level id or a list of them,
//! parsed once here and resolved to level indices against the map's levels.

use serde::Deserialize;

use crate::rooms::Cell;
use crate::stages::interior::mission_core::{Match, MissionState};

/// The two spellings of the parameter.
#[derive(Deserialize)]
#[serde(untagged)]
enum Spelling {
    One(String),
    Many(Vec<String>),
}

impl From<Spelling> for LevelFilter {
    fn from(s: Spelling) -> Self {
        Self(Some(match s {
            Spelling::One(id) => vec![id],
            Spelling::Many(ids) => ids,
        }))
    }
}

/// Which levels a rule may act on: `level = "upper"` or `level = ["ground", "upper"]`. Absent
/// (the default) means every level.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "Spelling")]
pub struct LevelFilter(Option<Vec<String>>);

impl LevelFilter {
    /// The filter of a rule entry's parameter table, if it has a `level` key that parses.
    #[must_use]
    pub fn of_entry(table: &toml::Table) -> Option<Self> {
        table.get("level")?.clone().try_into().ok()
    }

    /// The ids named, or `None` for every level.
    #[must_use]
    pub fn names(&self) -> Option<&[String]> {
        self.0.as_deref()
    }

    /// Checks the filter against the map's level ids: it names a level the map has, and the map
    /// has more than one level (on one level a filter can only be a mistake).
    ///
    /// # Errors
    /// The message of the parameter error.
    pub fn check(&self, levels: &[String]) -> Result<(), String> {
        let Some(names) = self.names() else {
            return Ok(());
        };
        if levels.len() < 2 {
            return Err("the map has no levels to choose from".to_owned());
        }
        if names.is_empty() {
            return Err("names no level".to_owned());
        }
        match names.iter().find(|n| !levels.contains(n)) {
            Some(n) => Err(format!("unknown level `{n}`")),
            None => Ok(()),
        }
    }

    /// Whether `level` (an index into `levels`) is allowed.
    #[must_use]
    pub fn allows(&self, levels: &[String], level: u8) -> bool {
        self.names().is_none_or(|names| {
            levels
                .get(usize::from(level))
                .is_some_and(|id| names.contains(id))
        })
    }

    /// The lowest allowed level index; 0 for every level.
    #[must_use]
    pub fn lowest(&self, levels: &[String]) -> u8 {
        self.names()
            .and_then(|names| levels.iter().position(|id| names.contains(id)))
            .and_then(|i| u8::try_from(i).ok())
            .unwrap_or(0)
    }

    /// Whether every cell is on an allowed level.
    #[must_use]
    pub fn keeps(&self, s: &MissionState, cells: &[Cell]) -> bool {
        cells.iter().all(|c| self.allows(&s.levels, c.level))
    }

    /// The matches whose cells all lie on allowed levels, in their order.
    #[must_use]
    pub fn retain(&self, s: &MissionState, mut matches: Vec<Match>) -> Vec<Match> {
        matches.retain(|m| self.keeps(s, &m.cells));
        matches
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> Vec<String> {
        ["ground", "upper"].map(str::to_owned).to_vec()
    }

    fn parsed(text: &str) -> LevelFilter {
        LevelFilter::of_entry(&toml::from_str(text).unwrap()).unwrap()
    }

    #[test]
    fn one_id_and_a_list_parse_and_resolve() {
        let one = parsed("level = \"upper\"");
        let two = parsed("level = [\"ground\", \"upper\"]");
        assert_eq!(one.check(&ids()), Ok(()));
        assert_eq!(two.check(&ids()), Ok(()));
        assert!(!one.allows(&ids(), 0) && one.allows(&ids(), 1));
        assert!(two.allows(&ids(), 0) && two.allows(&ids(), 1));
        assert_eq!(
            (one.lowest(&ids()), LevelFilter::default().lowest(&ids())),
            (1, 0)
        );
        assert!(LevelFilter::default().allows(&[], 3));
    }

    #[test]
    fn a_filter_needs_levels_that_exist() {
        let f = parsed("level = \"attic\"");
        assert_eq!(f.check(&ids()), Err("unknown level `attic`".to_owned()));
        assert!(parsed("level = \"ground\"").check(&[]).is_err());
        assert!(parsed("level = \"ground\"").check(&ids()[..1]).is_err());
        assert!(parsed("level = []").check(&ids()).is_err());
        assert_eq!(LevelFilter::default().check(&[]), Ok(()));
    }
}
