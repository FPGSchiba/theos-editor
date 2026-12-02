//! Where a layer lives (once for the map, or once per level) and how often a stage runs (once,
//! or once per level).

/// Whether a layer exists once for the whole map or once per level (spec §5.2 item 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// One layer for the whole map, keyed without a level.
    Map,
    /// One layer per level, each keyed by its level.
    Level,
}

/// How often a stage runs in a map with levels (spec §5.2 item 8): once for the whole map, or
/// once per level, each run bound to its level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelRuns {
    /// One run for the whole map.
    Once,
    /// One run per level of the map.
    EachLevel,
}
