use super::*;
use crate::recipe::RecipeError;
use crate::recipe::test_stages::{recipe, registry, text};
use crate::recipe::{RecipeOrigin, parse};
use std::fmt::Write as _;

fn no_inputs() -> serde_json::Map<String, serde_json::Value> {
    serde_json::Map::new()
}

fn refusal(extra: &str, stages: &[&str]) -> RecipeError {
    plan(
        &recipe(extra, stages),
        &registry(),
        &no_inputs(),
        Planning::Standalone,
    )
    .unwrap_err()
}

fn fields(err: &RecipeError) -> (Option<&str>, Option<&str>, Option<&str>, &str) {
    match err {
        RecipeError::Invalid {
            stage,
            layer,
            parameter,
            message,
            ..
        } => (
            stage.as_deref(),
            layer.as_deref(),
            parameter.as_deref(),
            message,
        ),
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[test]
fn a_valid_recipe_plans_frame_stages_and_keys() {
    let loaded = recipe(
        "renders = [\"omega\"]\n[constraints]\nlake_pct = [1.0, 2.0]\n[render.base]\nk = 1\n",
        &["a", "b", "a", "c"],
    );
    let planned = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap();
    assert_eq!(planned.recipe_id, "t");
    assert_eq!((planned.frame.rows, planned.frame.cols), (4, 8));
    assert!((planned.frame.cell_m - 125.0).abs() < 1e-9);
    let keys: Vec<&str> = planned.stages.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["a#0", "b#0", "a#1", "c#0"]);
    assert_eq!(
        planned.stages[1].reads,
        vec![crate::stage::LayerSpec::f64("x")]
    );
    assert_eq!(
        planned.stages[1].writes,
        vec![crate::stage::LayerSpec::f64("y")]
    );
    assert_eq!(planned.stages[1].metric_names.len(), 0);
    assert_eq!(planned.constraints["lake_pct"], [1.0, 2.0]);
    assert_eq!(planned.renders, ["omega"]);
    assert!(planned.render_options.contains_key("base"));
}

#[test]
fn a_stage_before_its_input_fails_naming_stage_and_layer() {
    let err = refusal("", &["b", "a"]);
    let (stage, layer, _, message) = fields(&err);
    assert_eq!((stage, layer), (Some("b"), Some("x")));
    assert_eq!(
        message,
        "stage `b` reads `x`, which no earlier stage writes"
    );
}

#[test]
fn an_optional_write_does_not_satisfy_a_required_read() {
    let err = refusal("", &["o", "b"]);
    let (stage, layer, _, _) = fields(&err);
    assert_eq!((stage, layer), (Some("b"), Some("x")));
}

#[test]
fn an_optional_read_may_be_missing() {
    assert!(
        plan(
            &recipe("", &["c"]),
            &registry(),
            &no_inputs(),
            Planning::Standalone
        )
        .is_ok()
    );
}

#[test]
fn an_unknown_stage_fails_naming_it() {
    let err = refusal("", &["a", "nope"]);
    let (stage, _, _, message) = fields(&err);
    assert_eq!(stage, Some("nope"));
    assert!(message.contains("unknown stage"), "{message}");
}

#[test]
fn a_stage_without_an_id_fails() {
    let loaded = parse(
        &format!("{}\n[[stage]]\nn = 1\n", text("", &[])),
        RecipeOrigin::Builtin,
    )
    .unwrap();
    let err = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap_err();
    assert!(fields(&err).3.contains("no `id`"), "{err}");
}

#[test]
fn an_unknown_parameter_fails_naming_it() {
    let loaded = parse(
        &format!("{}\n[[stage]]\nid = \"a\"\nbogus = 1\n", text("", &[])),
        RecipeOrigin::Builtin,
    )
    .unwrap();
    let err = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap_err();
    let (stage, _, parameter, message) = fields(&err);
    assert_eq!((stage, parameter), (Some("a"), Some("bogus")));
    assert!(message.contains("unknown parameter"), "{message}");
}

#[test]
fn check_order_failures_name_the_stage_and_step() {
    let err = refusal("", &["ord"]);
    let (stage, _, parameter, message) = fields(&err);
    assert_eq!((stage, parameter), (Some("ord"), Some("process[0]")));
    assert!(message.contains("needs `x`"), "{message}");
    assert!(
        plan(
            &recipe("", &["a", "ord"]),
            &registry(),
            &no_inputs(),
            Planning::Standalone
        )
        .is_ok()
    );
}

#[test]
fn a_stage_of_another_kind_is_refused() {
    use crate::stage::{LayerSpec, MapKind, StageContext, StageError, StageReport, TypedStage};
    // A stage listing no kind applies to no map.
    struct Never;
    impl TypedStage for Never {
        type Params = crate::recipe::test_stages::Knob;
        const ID: &'static str = "never";
        const SUMMARY: &'static str = "Applies to nothing.";
        const KINDS: &'static [MapKind] = &[];
        fn reads(&self, _: &Self::Params) -> Vec<LayerSpec> {
            vec![]
        }
        fn writes(&self, _: &Self::Params) -> Vec<LayerSpec> {
            vec![]
        }
        fn run(
            &self,
            _: &mut StageContext<'_>,
            _: &Self::Params,
        ) -> Result<StageReport, StageError> {
            Ok(StageReport::default())
        }
    }
    let mut registry = registry();
    registry.add(Box::new(Never));
    let err = plan(
        &recipe("", &["never"]),
        &registry,
        &no_inputs(),
        Planning::Standalone,
    )
    .unwrap_err();
    assert!(fields(&err).3.contains("does not apply"), "{err}");
}

// AC: CE-28.3
#[test]
fn an_undeclared_input_is_refused_before_the_run() {
    let mut inputs = no_inputs();
    inputs.insert("floor".to_owned(), serde_json::json!(2));
    let err = plan(
        &recipe("", &["a"]),
        &registry(),
        &inputs,
        Planning::Standalone,
    )
    .unwrap_err();
    let (_, _, parameter, message) = fields(&err);
    assert_eq!(parameter, Some("floor"));
    assert_eq!(message, "unknown recipe input `floor`");
}

// AC: CE-28.3
#[test]
fn an_input_of_the_wrong_type_is_refused_before_the_run() {
    let loaded = recipe(
        "[inputs]
floor = { type = \"number\", min = 1, max = 10, integer = true }
",
        &["a"],
    );
    for bad in [
        serde_json::json!("two"),
        serde_json::json!(11),
        serde_json::json!(2.5),
    ] {
        let mut inputs = no_inputs();
        inputs.insert("floor".to_owned(), bad.clone());
        let err = plan(&loaded, &registry(), &inputs, Planning::Standalone).unwrap_err();
        assert_eq!(fields(&err).2, Some("floor"), "{bad}");
    }
    let mut inputs = no_inputs();
    inputs.insert("floor".to_owned(), serde_json::json!(3));
    assert!(plan(&loaded, &registry(), &inputs, Planning::Standalone).is_ok());
}

fn parse_refusal(text: &str) -> String {
    parse(text, RecipeOrigin::Builtin).unwrap_err().to_string()
}

#[test]
fn two_feature_inputs_are_refused() {
    let extra = "[inputs]
a = { type = \"feature\", parent_types = [\"town\"] }
                 b = { type = \"feature\", parent_types = [\"town\"] }
";
    assert!(parse_refusal(&text(extra, &[])).contains("only one `feature` input"));
}

#[test]
fn cameras_inputs_are_refused_as_unsupported() {
    let extra = "[inputs]
cams = { type = \"cameras\" }
";
    assert!(parse_refusal(&text(extra, &[])).contains("unsupported"));
}

fn settlement_text(frame: &str) -> String {
    format!(
        "id = \"s\"
title = \"S\"
kind = \"settlement\"
{frame}"
    )
}

#[test]
fn a_settlement_recipe_with_grid_is_refused() {
    let loaded = parse(
        &settlement_text(
            "grid = [4, 8]
",
        ),
        RecipeOrigin::Builtin,
    )
    .unwrap();
    let err = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap_err();
    assert_eq!(fields(&err).2, Some("grid"));
    let loaded = parse(
        &settlement_text(
            "size_km = [1.0, 1.0]
",
        ),
        RecipeOrigin::Builtin,
    )
    .unwrap();
    let err = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap_err();
    assert_eq!(fields(&err).2, Some("size_km"));
}

#[test]
fn a_terrain_recipe_without_grid_is_refused() {
    let without_grid = "id = \"t\"
title = \"T\"
kind = \"terrain\"
size_km = [1.0, 0.5]
";
    let loaded = parse(without_grid, RecipeOrigin::Builtin).unwrap();
    let err = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap_err();
    assert_eq!(fields(&err).2, Some("grid"));
    let without_size = "id = \"t\"
title = \"T\"
kind = \"terrain\"
grid = [4, 8]
";
    let loaded = parse(without_size, RecipeOrigin::Builtin).unwrap();
    let err = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap_err();
    assert_eq!(fields(&err).2, Some("size_km"));
}

#[test]
fn non_square_cells_are_refused() {
    let loaded = parse(
        &text("", &[]).replace("size_km = [1.0, 0.5]", "size_km = [1.0, 0.6]"),
        RecipeOrigin::Builtin,
    )
    .unwrap();
    let err = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap_err();
    assert!(fields(&err).3.contains("square"), "{err}");
}

#[test]
fn degenerate_frames_are_refused() {
    for (from, to, word) in [
        ("grid = [4, 8]", "grid = [1, 8]", "at least 2"),
        ("grid = [4, 8]", "grid = [4, 1]", "at least 2"),
        ("size_km = [1.0, 0.5]", "size_km = [0.0, 0.0]", "positive"),
        ("size_km = [1.0, 0.5]", "size_km = [-1.0, 0.5]", "positive"),
        (
            "size_km = [1.0, 0.5]",
            "size_km = [inf, 0.5]",
            "positive and finite",
        ),
        // finite in km, but the cell edge in metres is not
        (
            "size_km = [1.0, 0.5]",
            "size_km = [1e306, 5e305]",
            "positive and finite",
        ),
    ] {
        let loaded = parse(&text("", &[]).replace(from, to), RecipeOrigin::Builtin).unwrap();
        let err = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap_err();
        assert!(fields(&err).3.contains(word), "{err}");
    }
}

// Final review round 3, finding 1: `rows * cols` overflowed in `MapFrame::cells` (a panic in a
// debug build, 0 cells in a release build for [2^32, 2^32]) after `plan` had accepted the grid.
#[test]
fn a_grid_whose_cell_count_overflows_is_refused() {
    for (grid, size) in [
        ("[3000000000, 7000000000]", "[7000000.0, 3000000.0]"),
        ("[4294967296, 4294967296]", "[4294967296.0, 4294967296.0]"),
    ] {
        let edited = text("", &[])
            .replace("grid = [4, 8]", &format!("grid = {grid}"))
            .replace("size_km = [1.0, 0.5]", &format!("size_km = {size}"));
        let loaded = parse(&edited, RecipeOrigin::Builtin).unwrap();
        let err = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap_err();
        let (stage, layer, parameter, message) = fields(&err);
        assert_eq!(
            (stage, layer, parameter),
            (None, None, Some("grid")),
            "{err}"
        );
        assert!(message.contains("cell count"), "{message}");
    }
}

// Final review round 3, class B: a cell edge of 0 (the size underflows over 2048 columns, and
// the square check compares 0 with 0), of nanometres or of 1e160 m planned.
#[test]
fn a_cell_edge_out_of_range_is_refused() {
    for (grid, size) in [
        ("[2048, 2048]", "[5e-324, 5e-324]"),
        ("[4, 8]", "[8e-9, 4e-9]"),
        ("[4, 8]", "[8e160, 4e160]"),
        ("[4, 8]", "[0.00007, 0.000035]"),
        ("[4, 8]", "[808.0, 404.0]"),
    ] {
        let edited = text("", &[])
            .replace("grid = [4, 8]", &format!("grid = {grid}"))
            .replace("size_km = [1.0, 0.5]", &format!("size_km = {size}"));
        let loaded = parse(&edited, RecipeOrigin::Builtin).unwrap();
        let err = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap_err();
        let (_, _, parameter, message) = fields(&err);
        assert_eq!(parameter, Some("size_km"), "{err}");
        assert!(
            message.contains("the edge must be from 0.01 m to 100000 m"),
            "{message}"
        );
    }
    for size in ["[0.0000801, 0.00004005]", "[800.0, 400.0]"] {
        let edited = text("", &[]).replace("size_km = [1.0, 0.5]", &format!("size_km = {size}"));
        let loaded = parse(&edited, RecipeOrigin::Builtin).unwrap();
        let planned = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap();
        assert!((0.01..=100_000.0).contains(&planned.frame.cell_m), "{size}");
    }
}

#[test]
fn an_unknown_extra_render_is_refused() {
    let err = refusal("renders = [\"sparkle\"]\n", &["a"]);
    let (_, _, parameter, message) = fields(&err);
    assert_eq!(parameter, Some("renders"));
    assert!(message.contains("sparkle"), "{message}");
}

#[test]
fn render_options_may_name_a_standard_or_extra_render() {
    for id in ["inworld", "omega"] {
        let extra = format!(
            "[render.{id}]
k = 1
"
        );
        assert!(
            plan(
                &recipe(&extra, &["a"]),
                &registry(),
                &no_inputs(),
                Planning::Standalone
            )
            .is_ok()
        );
    }
}

#[test]
fn render_options_of_an_unknown_render_are_refused() {
    let err = refusal("[render.sparkle]\nk = 1\n", &["a"]);
    assert_eq!(fields(&err).2, Some("render.sparkle"));
}

#[test]
fn errors_display_what_they_name() {
    let err = refusal("", &["b"]);
    assert_eq!(
        err.to_string(),
        "recipe `t`, stage `b`, layer `x`: stage `b` reads `x`, which no earlier stage writes"
    );
}

#[test]
fn a_read_of_another_layer_kind_fails_naming_both_kinds() {
    let err = refusal("", &["u", "b"]);
    let (stage, layer, _, message) = fields(&err);
    assert_eq!((stage, layer), (Some("b"), Some("x")));
    assert!(
        message.contains("an f64 raster") && message.contains("a u8 raster"),
        "{message}"
    );
}

#[test]
fn the_later_write_decides_the_kind() {
    assert!(
        plan(
            &recipe("", &["u", "a", "b"]),
            &registry(),
            &no_inputs(),
            Planning::Standalone
        )
        .is_ok()
    );
    let err = refusal("", &["a", "u", "b"]);
    assert_eq!(fields(&err).0, Some("b"));
}

#[test]
fn recipe_ids_are_folder_safe() {
    for bad in ["", "-x", "A", "a b", "a_b", "a/b", "a.b"] {
        let loaded = parse(
            &text("", &[]).replace("id = \"t\"", &format!("id = \"{bad}\"")),
            RecipeOrigin::Builtin,
        )
        .unwrap();
        let err = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap_err();
        assert_eq!(fields(&err).2, Some("id"), "{bad:?}");
    }
    for good in ["t", "0a", "a-b-1"] {
        let loaded = parse(
            &text("", &[]).replace("id = \"t\"", &format!("id = \"{good}\"")),
            RecipeOrigin::Builtin,
        )
        .unwrap();
        assert!(
            plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).is_ok(),
            "{good}"
        );
    }
}

#[test]
fn constraint_bounds_must_be_finite_and_ordered() {
    for range in ["[2.0, 1.0]", "[nan, 1.0]", "[0.0, inf]"] {
        let extra = format!(
            "[constraints]
lake_pct = {range}
"
        );
        let err = refusal(&extra, &["a"]);
        assert_eq!(fields(&err).2, Some("lake_pct"), "{range}");
    }
}

#[test]
fn a_kind_is_printed_in_the_recipe_spelling() {
    assert_eq!(crate::stage::MapKind::Terrain.to_string(), "terrain");
}

mod levels {
    use super::*;
    use crate::recipe::test_stages::{interior_text, levels_text};

    const THREE: [(&str, &str); 3] = [("lower", "-6.0"), ("ground", "0.0"), ("upper", "6.0")];

    fn plan_text(text: &str) -> Result<Plan, RecipeError> {
        let loaded = parse(text, RecipeOrigin::Builtin).unwrap();
        plan(&loaded, &registry(), &no_inputs(), Planning::Standalone)
    }

    fn interior(levels: &[(&str, &str)], stages: &[&str]) -> Result<Plan, RecipeError> {
        plan_text(&interior_text(&levels_text(levels), stages))
    }

    fn message(result: Result<Plan, RecipeError>) -> String {
        let err = result.unwrap_err();
        fields(&err).3.to_owned()
    }

    // AC: CE-79.1
    #[test]
    fn colliding_picture_names_are_refused_at_plan_time() {
        let text = interior_text(
            &levels_text(&[("upper", "0.0"), ("ruin-upper", "6.0")]),
            &[],
        )
        .replacen(
            "kind = \"interior\"
",
            "kind = \"interior\"
renders = [\"blueprint-ruin\"]
",
            1,
        );
        let err = plan_text(&text).unwrap_err();
        let (_, _, parameter, message) = fields(&err);
        assert_eq!(parameter, Some("levels"), "{message}");
        assert!(message.contains("blueprint-ruin-upper"), "{message}");
    }

    // AC: CE-79.1
    #[test]
    fn a_repeated_extra_render_still_plans() {
        let text = interior_text(&levels_text(&[]), &[]).replacen(
            "kind = \"interior\"
",
            "kind = \"interior\"
renders = [\"blueprint-ruin\", \"blueprint-ruin\"]
",
            1,
        );
        assert!(text.contains("blueprint-ruin\", \"blueprint-ruin"));
        plan_text(&text).unwrap();
    }

    // AC: CE-79.1
    #[test]
    fn levels_parse_into_the_plan() {
        let planned = interior(&THREE, &[]).unwrap();
        let ids: Vec<&str> = planned.levels.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["lower", "ground", "upper"]);
        assert!((planned.levels[0].elevation_m + 6.0).abs() < 1e-12);
        assert_eq!(interior(&[], &[]).unwrap().levels.len(), 0);
    }

    #[test]
    fn levels_refused_for_terrain_and_settlement() {
        let terrain = text(&levels_text(&THREE), &[]);
        assert!(message(plan_text(&terrain)).contains("terrain"));
        let settlement = "id = \"t\"\ntitle = \"T\"\nkind = \"settlement\"\n".to_owned()
            + "size_km = [0.5, 0.5]\n"
            + &levels_text(&THREE);
        let msg = message(plan_text(&settlement));
        assert!(
            msg.contains("settlement") && msg.contains("levels"),
            "{msg}"
        );
    }

    #[test]
    fn levels_refuse_bad_ids() {
        for (levels, needle) in [
            (vec![("ground", "0.0"), ("Upper", "6.0")], "Upper"),
            (vec![("ground", "0.0"), ("a/b", "6.0")], "a/b"),
            (vec![("ground", "0.0"), ("ground", "6.0")], "ground"),
            (vec![("ground", "0.0")], "at least two"),
        ] {
            let msg = message(interior(&levels, &[]));
            assert!(msg.contains(needle), "{levels:?}: {msg}");
        }
    }

    #[test]
    fn levels_refuse_bad_elevations() {
        for levels in [
            vec![("a", "0.0"), ("b", "0.0")],
            vec![("a", "6.0"), ("b", "0.0")],
            vec![("a", "0.0"), ("b", "0.03")],
            vec![("a", "0.0"), ("b", "nan")],
        ] {
            let msg = message(interior(&levels, &[]));
            assert!(msg.contains("elevation"), "{levels:?}: {msg}");
        }
    }

    #[test]
    fn order_check_refuses_scope_mismatch() {
        let msg = message(interior(&THREE, &["lw", "mr"]));
        assert_eq!(
            msg,
            "stage `mr` reads `walkable` for the whole map, but an earlier stage writes it \
             per level"
        );
        assert!(interior(&THREE, &["lw", "lr"]).is_ok());
    }

    #[test]
    fn each_level_stage_may_not_write_a_map_layer() {
        let err = interior(&THREE, &["emw"]).unwrap_err();
        let (stage, layer, _, _) = fields(&err);
        assert_eq!((stage, layer), (Some("emw"), Some("m")));
    }

    #[test]
    fn per_level_summary_paths_are_known() {
        let known = |levels: &[(&str, &str)], path: &str| {
            let text = interior_text(
                &format!(
                    "{}[constraints]\n\"{path}\" = [0.0, 9.0]\n",
                    levels_text(levels)
                ),
                &["each"],
            );
            plan_text(&text).is_ok()
        };
        assert!(known(&THREE, "stages.each.upper.rooms"));
        assert!(!known(&THREE, "stages.each.rooms"));
        assert!(!known(&THREE, "stages.each.attic.rooms"));
        assert!(known(&[], "stages.each.rooms"));
        assert!(!known(&[], "stages.each.upper.rooms"));
    }
}

/// Plans stages `ids` with `constraints` as the lines of a `[constraints]` table (none when empty).
fn plan_with(ids: &[&str], constraints: &str) -> Result<Plan, RecipeError> {
    let extra = if constraints.is_empty() {
        String::new()
    } else {
        format!("[constraints]\n{constraints}\n")
    };
    plan(
        &recipe(&extra, ids),
        &registry(),
        &no_inputs(),
        Planning::Standalone,
    )
}

// AC: CE-81.3
#[test]
fn implied_and_recipe_ranges_intersect() {
    for (recipe, merged) in [
        ([0.0, 9.0], [1.0, 3.0]),
        ([2.0, 2.0], [2.0, 2.0]),
        ([2.0, 5.0], [2.0, 3.0]),
    ] {
        let p = plan_with(
            &["m", "i"],
            &format!("\"stages.m.hits\" = [{}, {}]", recipe[0], recipe[1]),
        )
        .unwrap();
        assert_eq!(p.constraints["stages.m.hits"], merged);
        assert_eq!(p.recipe.constraints["stages.m.hits"], recipe);
    }
    let p = plan_with(&["m", "i"], "").unwrap();
    assert_eq!(p.constraints["stages.m.hits"], [1.0, 3.0]);
}

// AC: CE-81.3
#[test]
fn disjoint_ranges_are_a_validation_error() {
    let err = plan_with(&["m", "i"], "\"stages.m.hits\" = [4, 5]").unwrap_err();
    let (stage, _, parameter, message) = fields(&err);
    assert_eq!((stage, parameter), (Some("i"), Some("stages.m.hits")));
    assert!(
        message.contains("[1, 3]") && message.contains("[4, 5]"),
        "{message}"
    );
    assert_eq!(
        message,
        "stage `i` implies `stages.m.hits` = [1, 3], which does not meet [4, 5]"
    );
}

// AC: CE-81.3
#[test]
fn two_stages_implying_one_path_intersect() {
    let two = |second_lo: u32| {
        let text = format!(
            "{}[[stage]]\nid = \"i\"\nlo = {second_lo}\n",
            text("", &["m", "i"])
        );
        let loaded = parse(&text, RecipeOrigin::Builtin).unwrap();
        plan(&loaded, &registry(), &no_inputs(), Planning::Standalone)
    };
    assert_eq!(two(2).unwrap().constraints["stages.m.hits"], [2.0, 3.0]);
    let err = two(4).unwrap_err();
    let (stage, _, parameter, _) = fields(&err);
    assert_eq!((stage, parameter), (Some("i"), Some("stages.m.hits")));
}

// AC: CE-81.3
#[test]
fn an_implied_path_must_be_known() {
    let err = plan_with(&["i"], "").unwrap_err();
    let (stage, _, parameter, message) = fields(&err);
    assert_eq!((stage, parameter), (Some("i"), Some("stages.m.hits")));
    assert_eq!(
        message,
        "constraint path `stages.m.hits` is not a known summary path of this recipe"
    );
}

// AC: CE-81.3
#[test]
fn typed_stages_forward_implied_constraints() {
    use crate::recipe::test_stages::I;
    use crate::stage::Stage;
    let p = plan_with(&["m", "i"], "").unwrap();
    let own = <I as Stage>::implied_constraints(&I, p.stages[1].params.as_ref());
    assert_eq!(own, vec![("stages.m.hits".to_owned(), [1.0, 3.0])]);
    assert_eq!(p.stages[1].implied, own);
    let foreign = <I as Stage>::implied_constraints(&I, p.stages[0].params.as_ref());
    assert_eq!(foreign.len(), 0, "{foreign:?}");
}

#[test]
fn an_implied_pair_must_be_finite_and_ordered() {
    let text = text("", &["m"]) + "[[stage]]\nid = \"i\"\nlo = 5\nhi = 1\n";
    let loaded = parse(&text, RecipeOrigin::Builtin).unwrap();
    let err = plan(&loaded, &registry(), &no_inputs(), Planning::Standalone).unwrap_err();
    let (stage, _, parameter, message) = fields(&err);
    assert_eq!((stage, parameter), (Some("i"), Some("stages.m.hits")));
    assert_eq!(
        message,
        "constraint `stages.m.hits` needs finite bounds with min <= max, got [5, 1]"
    );
}

/// A registry of the real `travel` and a stage that writes the layers it reads.
fn walk_registry() -> Registry {
    use crate::recipe::test_stages::Knob;
    use crate::stage::{LayerSpec, MapKind, StageContext, StageError, StageReport, TypedStage};
    struct Feed;
    impl TypedStage for Feed {
        type Params = Knob;
        const ID: &'static str = "feed";
        const SUMMARY: &'static str = "A test stage.";
        const KINDS: &'static [MapKind] = &[MapKind::Terrain];
        fn reads(&self, _: &Knob) -> Vec<LayerSpec> {
            Vec::new()
        }
        fn writes(&self, _: &Knob) -> Vec<LayerSpec> {
            vec![
                LayerSpec::f64("height"),
                LayerSpec::mask("river"),
                LayerSpec::mask("big_river"),
                LayerSpec::mask("lake"),
                LayerSpec::mask("void"),
            ]
        }
        fn run(&self, _: &mut StageContext<'_>, _: &Knob) -> Result<StageReport, StageError> {
            Ok(StageReport::default())
        }
    }
    let mut registry = Registry::empty();
    registry.add(Box::new(Feed));
    registry.add(Box::new(crate::stages::terrain::travel::Travel));
    registry
}

fn plan_travels(travels: &[&str]) -> Result<Plan, RecipeError> {
    let mut text = text("", &["feed"]);
    for params in travels {
        let _ = write!(text, "[[stage]]\nid = \"travel\"\n{params}\n");
    }
    let loaded = parse(&text, RecipeOrigin::Builtin).unwrap();
    plan(
        &loaded,
        &walk_registry(),
        &no_inputs(),
        Planning::Standalone,
    )
}

#[test]
fn the_plan_takes_the_walk_model_of_travel() {
    let p = plan_travels(&["off_path_factor = 0.9"]).unwrap();
    assert_eq!(p.walk_model.map(|m| m.off_path_factor), Some(0.9));
    assert_eq!(plan_travels(&[]).unwrap().walk_model, None);
    // The same model twice is one model.
    let same = plan_travels(&["off_path_factor = 0.9", "off_path_factor = 0.9"]).unwrap();
    assert_eq!(same.walk_model.map(|m| m.off_path_factor), Some(0.9));
}

#[test]
fn two_travel_stages_with_other_models_are_refused() {
    let err = plan_travels(&["off_path_factor = 0.9", "off_path_factor = 0.5"]).unwrap_err();
    let (stage, _, parameter, message) = fields(&err);
    assert_eq!(
        (stage, parameter),
        (Some("travel"), Some("off_path_factor"))
    );
    assert!(message.contains("travel#1"), "{message}");
    assert!(message.contains("off_path_factor"), "{message}");
    let err = plan_travels(&["road_speedup = 1.3", "road_speedup = 1.5"]).unwrap_err();
    let (stage, _, parameter, message) = fields(&err);
    assert_eq!((stage, parameter), (Some("travel"), Some("road_speedup")));
    assert!(message.contains("`road_speedup`"), "{message}");
}
