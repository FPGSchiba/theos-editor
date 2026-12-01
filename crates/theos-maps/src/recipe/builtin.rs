//! The recipes embedded in the crate: `(file name, text)` pairs, in the order of the catalog.

pub(crate) const BUILTIN: &[(&str, &str)] = &[
    (
        "choir-hall-ruin.toml",
        include_str!("../../recipes/choir-hall-ruin.toml"),
    ),
    (
        "fixture-small.toml",
        include_str!("../../recipes/fixture-small.toml"),
    ),
    (
        "hearth-valley.toml",
        include_str!("../../recipes/hearth-valley.toml"),
    ),
    (
        "hearth-valley-omega.toml",
        include_str!("../../recipes/hearth-valley-omega.toml"),
    ),
    // The synthetic whole floor around the Bore (spec P31 §5.10).
    (
        "ring-floor.toml",
        include_str!("../../recipes/ring-floor.toml"),
    ),
    // The settlement recipes (spec P29 §5.16).
    ("village.toml", include_str!("../../recipes/village.toml")),
    (
        "market-town.toml",
        include_str!("../../recipes/market-town.toml"),
    ),
    (
        "grid-town.toml",
        include_str!("../../recipes/grid-town.toml"),
    ),
    (
        "ruin-undercroft.toml",
        include_str!("../../recipes/ruin-undercroft.toml"),
    ),
    (
        "works-halls.toml",
        include_str!("../../recipes/works-halls.toml"),
    ),
    (
        "stacked-works.toml",
        include_str!("../../recipes/stacked-works.toml"),
    ),
];
