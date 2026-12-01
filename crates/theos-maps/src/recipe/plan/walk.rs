//! The walk model of a plan: the terms of the `travel` stage, which every stage's context sees.

use super::{PlannedStage, Spot, invalid};
use crate::kernels::walk::WalkModel;
use crate::recipe::{LoadedRecipe, RecipeError};

/// The stage whose parameters are the walk model.
const TRAVEL: &str = "travel";

/// The model of the plan's `travel` stages, `None` without one.
///
/// # Errors
/// [`RecipeError::Invalid`] naming the later `travel` stage and the first term (in the model's field order) when two
/// `travel` stages hold different models: a plan has one.
pub(super) fn model(
    recipe: &LoadedRecipe,
    stages: &[PlannedStage],
) -> Result<Option<WalkModel>, RecipeError> {
    let mut found: Option<WalkModel> = None;
    for stage in stages.iter().filter(|s| s.id == TRAVEL) {
        let Some(own) = stage.params.as_any().downcast_ref::<WalkModel>() else {
            continue;
        };
        match found {
            Some(first) if first != *own => {
                let term = differing_term(&first, own);
                return Err(invalid(
                    recipe,
                    &Spot {
                        stage: Some(TRAVEL),
                        layer: None,
                        parameter: Some(term),
                    },
                    format!(
                        "stage `{}` walks with another `{term}` than an earlier `{TRAVEL}`: a plan has one walk model",
                        stage.key
                    ),
                ));
            }
            _ => found = Some(*own),
        }
    }
    Ok(found)
}

/// The first field of the models, in the struct's order, that differs: the model `a` with that
/// one field taken from `b` is no longer `a`.
fn differing_term(a: &WalkModel, b: &WalkModel) -> &'static str {
    let terms = [
        (
            "ford_penalty_s",
            WalkModel {
                ford_penalty_s: b.ford_penalty_s,
                ..*a
            },
        ),
        (
            "lake_penalty_s",
            WalkModel {
                lake_penalty_s: b.lake_penalty_s,
                ..*a
            },
        ),
        (
            "road_speedup",
            WalkModel {
                road_speedup: b.road_speedup,
                ..*a
            },
        ),
        (
            "off_path_factor",
            WalkModel {
                off_path_factor: b.off_path_factor,
                ..*a
            },
        ),
        (
            "road_min_speed_ms",
            WalkModel {
                road_min_speed_ms: b.road_min_speed_ms,
                ..*a
            },
        ),
    ];
    terms
        .into_iter()
        .find_map(|(name, with)| (with != *a).then_some(name))
        .unwrap_or("off_path_factor")
}
