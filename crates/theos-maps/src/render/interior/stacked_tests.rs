//! Tests of the per-level interior renders on the three-level `stacked-works` run (CE-79.1).

use super::floor::Floor;
use super::links::caption;
use crate::CancelToken;
use crate::features::FeatureSet;
use crate::recipe::{Planning, RecipeOrigin, parse, plan};
use crate::render::RenderInput;
use crate::rooms::RoomGraph;
use crate::runner::{Execution, RunOptions, execute};
use crate::stage::Registry;
use crate::stages::interior::crossings::read_world;
use crate::stages::interior::links::level_of;

/// A run of the built-in `stacked-works` with `seed`.
fn stacked(seed: u64) -> Execution {
    let registry = Registry::builtin();
    let loaded = parse(
        include_str!("../../../recipes/stacked-works.toml"),
        RecipeOrigin::Builtin,
    )
    .unwrap();
    let planned = plan(
        &loaded,
        &registry,
        &serde_json::Map::new(),
        Planning::Standalone,
    )
    .unwrap();
    execute(
        &planned,
        seed,
        &registry,
        &RunOptions::default(),
        None,
        &mut |_| {},
        &CancelToken::new(),
    )
    .unwrap()
}

/// The render input of `level` over `done`'s world.
fn input<'a>(
    done: &'a Execution,
    level: &'a str,
    none: &'a FeatureSet,
    cancel: &'a CancelToken,
) -> RenderInput<'a> {
    RenderInput {
        world: &done.world,
        features: none,
        options: None,
        cancel,
        title: String::new(),
        level: Some(level),
    }
}

// AC: CE-79.1
#[test]
fn a_floor_shows_exactly_the_links_that_touch_it() {
    let (none, cancel) = (FeatureSet::default(), CancelToken::new());
    for seed in 1..=3 {
        let done = stacked(seed);
        let g = done.world.value::<RoomGraph>("room_graph").unwrap();
        let all = read_world(&done.world, g);
        let between = |a: u8, b: u8| {
            all.iter()
                .filter(|x| x.lower.0 == a && x.upper.0 == b)
                .count()
        };
        assert!(between(0, 1) > 0, "seed {seed}: no link lower to ground");
        assert!(between(1, 2) > 0, "seed {seed}: no link ground to upper");
        let upper = input(&done, "upper", &none, &cancel);
        let links = Floor::of(&upper).links(&upper, g);
        assert_eq!(links.len(), between(1, 2) + between(0, 2), "seed {seed}");
        for x in &links {
            assert!(x.room_on(2).is_some(), "seed {seed}");
            assert!(
                x.lower.0 != 0 || x.upper.0 != 1,
                "seed {seed}: lower-ground link on upper"
            );
            assert!(x.room_on(2).is_some_and(|r| level_of(g, r) == Some(2)));
        }
        let lower = input(&done, "lower", &none, &cancel);
        let below = Floor::of(&lower).links(&lower, g);
        assert_eq!(below.len(), between(0, 1) + between(0, 2), "seed {seed}");
    }
}

// AC: CE-79.1
#[test]
fn a_symbol_on_each_level_names_the_other_level() {
    let done = stacked(1);
    let g = done.world.value::<RoomGraph>("room_graph").unwrap();
    let levels = done.world.levels();
    let ids: Vec<&str> = levels.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["lower", "ground", "upper"]);
    let crossings = read_world(&done.world, g);
    assert!(crossings.len() > 4, "{} crossings", crossings.len());
    for x in &crossings {
        let kind = g.connections[x.connection].kind;
        let (below_up, on_lower) = caption(kind, x, x.lower.0, levels);
        let (above_up, on_upper) = caption(kind, x, x.upper.0, levels);
        assert!(!below_up && above_up);
        assert!(
            on_lower.ends_with(ids[usize::from(x.upper.0)]),
            "{on_lower}"
        );
        assert!(
            on_upper.ends_with(ids[usize::from(x.lower.0)]),
            "{on_upper}"
        );
    }
}

// AC: CE-79.2
#[test]
fn stacked_works_graph_is_playable_on_seeds_1_to_8() {
    use crate::rooms::solve::{fixed_point, unsafe_drops};
    use crate::stages::interior::playability_core::{Analysis, Code};
    for seed in 1..=8 {
        let done = stacked(seed);
        let g = done.world.value::<RoomGraph>("room_graph").unwrap();
        assert!(
            fixed_point(g, true).rooms.iter().all(|&r| r),
            "seed {seed}: unreached room"
        );
        assert_eq!(
            unsafe_drops(g),
            Vec::<usize>::new(),
            "seed {seed}: unsafe drop"
        );
        let a = done.world.value::<Analysis>("analysis").unwrap();
        assert_eq!(a.findings, [], "seed {seed}");
        assert!(a.findings.iter().all(|(c, _)| *c != Code::UpwardDrop));
    }
}
