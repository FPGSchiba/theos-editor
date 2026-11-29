//! The walk model of a plan: the terms of the `travel` stage, which every stage's context sees.

use super::{PlannedStage, Spot, invalid};
use crate::kernels::walk::WalkModel;
use crate::recipe::{LoadedRecipe, RecipeError};

/// The stage whose parameters are the walk model.
const TRAVEL: &str = "travel";

/// The model of the plan's `travel` stages, `None` without one.
///
/// # Errors
/// [`RecipeError::Invalid`] naming the later `travel` stage and `off_path_factor` when two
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
                return Err(invalid(
                    recipe,
                    &Spot {
                        stage: Some(TRAVEL),
                        layer: None,
                        parameter: Some("off_path_factor"),
                    },
                    format!(
                        "stage `{}` walks with other terms than an earlier `{TRAVEL}`: a plan has one walk model",
                        stage.key
                    ),
                ));
            }
            _ => found = Some(*own),
        }
    }
    Ok(found)
}
