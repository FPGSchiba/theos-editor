//! Tests of the `grid` stage: side kinds, circles, `void` and `fixed`.

use super::*;
use crate::stage::Stage;
use crate::stages::terrain::support::{run_stage, table, world};
use crate::world::World;

/// The cells of the mask `name` that are set, in row-major order.
fn set_cells(w: &World, name: &str, rows: usize, cols: usize) -> Vec<(usize, usize)> {
    let mask = w.mask(name).unwrap();
    (0..rows)
        .flat_map(|r| (0..cols).map(move |c| (r, c)))
        .filter(|&(r, c)| mask.get(r, c))
        .collect()
}

/// The `fixed` cells after `grid` with `toml` on `rows` x `cols`.
fn fixed_of(rows: usize, cols: usize, toml: &str) -> Vec<(usize, usize)> {
    let mut w = world(rows, cols);
    run_stage(&mut w, &GridStage, toml).unwrap();
    set_cells(&w, "fixed", rows, cols)
}

const WALLS: &str = "north = \"wall\", east = \"wall\", south = \"wall\", west = \"wall\"";

/// The void test of the spec in integers (cells of 100 m): outside the outline circle
/// `(ox, oy, or)` or inside the hole circle `(hx, hy, hr)`, all in metres.
fn expected_void(
    n: i64,
    outline: Option<(i64, i64, i64)>,
    hole: Option<(i64, i64, i64)>,
) -> Vec<Vec<bool>> {
    let d2 = |x: i64, y: i64, (cx, cy, _): (i64, i64, i64)| (x - cx).pow(2) + (y - cy).pow(2);
    (0..n)
        .map(|r| {
            (0..n)
                .map(|c| {
                    let (x, y) = (100 * c + 50, 100 * r + 50);
                    outline.is_some_and(|o| d2(x, y, o) > o.2 * o.2)
                        || hole.is_some_and(|h| d2(x, y, h) < h.2 * h.2)
                })
                .collect()
        })
        .collect()
}

fn assert_void_equals(toml: &str, expected: &[Vec<bool>]) -> World {
    let n = expected.len();
    let mut w = world(n, n);
    run_stage(&mut w, &GridStage, toml).unwrap();
    let void = w.mask("void").unwrap();
    for (r, row) in expected.iter().enumerate() {
        for (c, &want) in row.iter().enumerate() {
            assert_eq!(void.get(r, c), want, "cell ({r}, {c})");
        }
    }
    w
}

// AC: CE-81.2
#[test]
fn void_is_exactly_outside_the_outline_or_inside_the_hole() {
    let toml = format!(
        "sides = {{ {WALLS} }}\n\
         outline = {{ centre = [0.5, 0.5], radius_km = 0.7 }}\n\
         hole = {{ centre = [0.28125, 0.28125], radius_km = 0.5 }}"
    );
    let expected = expected_void(16, Some((800, 800, 700)), Some((450, 450, 500)));
    let w = assert_void_equals(&toml, &expected);
    // Cell (8, 7) has its centre at (750, 850), exactly on the hole circle: floor.
    assert!(!w.mask("void").unwrap().get(8, 7));
    assert!(expected.iter().flatten().any(|&v| v));
    assert!(expected.iter().flatten().any(|&v| !v));

    // An arc: the outline's centre lies outside the frame.
    let arc =
        format!("sides = {{ {WALLS} }}\noutline = {{ centre = [-1.0, 0.5], radius_km = 2.1 }}");
    let expected = expected_void(16, Some((-1600, 800, 2100)), None);
    assert_void_equals(&arc, &expected);
    assert!(expected.iter().flatten().any(|&v| !v));
}

// AC: CE-81.2
#[test]
fn side_kinds_set_drainage() {
    let mixed = "sides = { north = \"rim\", east = \"wall\", south = \"open\", west = \"wall\" }";
    let rows_0_and_5: Vec<_> = (0..8)
        .map(|c| (0, c))
        .chain((0..8).map(|c| (5, c)))
        .collect();
    assert_eq!(fixed_of(6, 8, mixed), rows_0_and_5);
    let mut w = world(6, 8);
    run_stage(&mut w, &GridStage, mixed).unwrap();
    let frame = w.value::<FrameValue>("frame").unwrap();
    assert_eq!(
        frame.drained,
        Edges {
            north: true,
            east: false,
            south: true,
            west: false
        }
    );

    assert_eq!(fixed_of(6, 8, &format!("sides = {{ {WALLS} }}")).len(), 0);

    let rim = fixed_of(
        5,
        6,
        "sides = { north = \"rim\", east = \"rim\", south = \"rim\", west = \"rim\" }",
    );
    assert_eq!(rim.len(), 5 * 6 - 3 * 4);
    assert!(
        rim.iter()
            .all(|&(r, c)| r == 0 || r == 4 || c == 0 || c == 5)
    );
}

// AC: CE-81.2
#[test]
fn fixed_holds_every_void_cell() {
    let toml = format!("sides = {{ {WALLS} }}\nhole = {{ centre = [0.5, 0.5], radius_km = 0.5 }}");
    let mut w = world(16, 16);
    run_stage(&mut w, &GridStage, &toml).unwrap();
    let void = set_cells(&w, "void", 16, 16);
    assert_ne!(void.len(), 0);
    assert_eq!(set_cells(&w, "fixed", 16, 16), void);
}

// AC: CE-81.2
#[test]
fn a_thin_arc_of_floor_is_kept() {
    // The circle passes over the frame's west edge: only a sliver of floor remains.
    let toml =
        format!("sides = {{ {WALLS} }}\noutline = {{ centre = [-1.0, 0.5], radius_km = 1.7 }}");
    let expected = expected_void(16, Some((-1600, 800, 1700)), None);
    let w = assert_void_equals(&toml, &expected);
    let floor = 256 - set_cells(&w, "void", 16, 16).len();
    assert!(floor > 0 && floor < 64, "{floor}");
}

// AC: CE-81.2
#[test]
fn a_hole_touching_a_side_is_void_up_to_the_side() {
    let toml = format!("sides = {{ {WALLS} }}\nhole = {{ centre = [0.0, 0.5], radius_km = 0.5 }}");
    let expected = expected_void(16, None, Some((0, 800, 500)));
    let w = assert_void_equals(&toml, &expected);
    assert!(w.mask("void").unwrap().get(8, 0), "void reaches column 0");
    assert_eq!(
        set_cells(&w, "fixed", 16, 16),
        set_cells(&w, "void", 16, 16)
    );
}

// AC: CE-81.2
#[test]
fn a_frame_without_floor_fails_grid() {
    let mut w = world(8, 8);
    let toml =
        format!("sides = {{ {WALLS} }}\noutline = {{ centre = [0.0, 0.0], radius_km = 0.01 }}");
    let err = run_stage(&mut w, &GridStage, &toml).unwrap_err();
    assert!(
        matches!(&err, crate::stage::StageError::Failed { message, .. }
            if message.contains("no cell of the frame is floor")),
        "{err}"
    );
}

// AC: CE-81.2
#[test]
fn a_hole_covering_the_outline_fails_grid() {
    let mut w = world(8, 8);
    let toml = format!(
        "sides = {{ {WALLS} }}\n\
         outline = {{ centre = [0.5, 0.5], radius_km = 0.3 }}\n\
         hole = {{ centre = [0.5, 0.5], radius_km = 2.0 }}"
    );
    let err = run_stage(&mut w, &GridStage, &toml).unwrap_err();
    assert!(
        matches!(&err, crate::stage::StageError::Failed { message, .. }
            if message.contains("no cell of the frame is floor")),
        "{err}"
    );
}

// AC: CE-81.2
#[test]
fn sides_are_required_with_all_four_keys() {
    let err = GridStage.params(&table("")).unwrap_err();
    assert!(err.to_string().contains("sides"), "{err}");
    let err = GridStage
        .params(&table(
            "sides = { north = \"wall\", east = \"wall\", south = \"wall\" }",
        ))
        .unwrap_err();
    let text = err.to_string();
    assert!(text.contains("grid") && text.contains("west"), "{text}");
    let err = GridStage
        .params(&table(&format!(
            "sides = {{ {WALLS} }}\nedges = [\"south\"]"
        )))
        .unwrap_err();
    assert_eq!(err.parameter.as_deref(), Some("edges"));
    let err = GridStage
        .params(&table(
            "sides = { north = \"wall\", east = \"wall\", south = \"up\", west = \"wall\" }",
        ))
        .unwrap_err();
    assert!(err.to_string().contains("up"), "{err}");
}

// AC: CE-81.2
#[test]
fn circle_bounds_are_checked() {
    let params =
        |circle: &str| GridStage.params(&table(&format!("sides = {{ {WALLS} }}\n{circle}")));
    assert!(params("outline = { centre = [100.0, -100.0], radius_km = 1.0 }").is_ok());
    let err = params("outline = { centre = [101.0, 0.5], radius_km = 1.0 }")
        .err()
        .unwrap();
    assert_eq!(err.parameter.as_deref(), Some("outline.centre"));
    let err = params("hole = { centre = [0.5, 0.5], radius_km = 0.0 }")
        .err()
        .unwrap();
    assert_eq!(err.parameter.as_deref(), Some("hole.radius_km"));
}

// AC: CE-81.2
#[test]
fn the_frame_value_records_sides_and_circles_in_metres() {
    let mut w = world(4, 4);
    let toml = "sides = { north = \"rim\", east = \"wall\", south = \"open\", west = \"wall\" }\n\
                outline = { centre = [0.5, 0.5], radius_km = 0.3 }";
    run_stage(&mut w, &GridStage, toml).unwrap();
    let frame = w.value::<FrameValue>("frame").unwrap();
    assert_eq!(
        frame.canonical_json().unwrap(),
        serde_json::json!({
            "drained": {"north": true, "east": false, "south": true, "west": false},
            "sides": {"north": "rim", "east": "wall", "south": "open", "west": "wall"},
            "outline": {"centre_m": [200.0, 200.0], "radius_m": 300.0},
        })
    );
    assert_eq!(frame.type_name(), "frame");
    assert!(frame.hole.is_none());
}
