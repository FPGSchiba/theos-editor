//! The constraints stages imply from their parameters, merged with the recipe's (spec §5.6).

use std::collections::BTreeMap;

use super::{PlannedStage, Spot, invalid};
use crate::constraints::is_known_path;
use crate::kernels::num::{max, min};
use crate::recipe::{LoadedRecipe, RecipeError};

/// The recipe's constraints intersected with every stage's implied ranges, in stage order. The
/// recipe itself is not changed. Implied constraints are map-scoped.
///
/// # Errors
/// [`RecipeError::Invalid`] naming the stage and the path when an implied pair is not finite and
/// ordered, names an unknown path, or does not meet the range already held.
pub(super) fn merge(
    recipe: &LoadedRecipe,
    stages: &[PlannedStage],
) -> Result<BTreeMap<String, [f64; 2]>, RecipeError> {
    let mut merged = recipe.recipe.constraints.clone();
    for stage in stages {
        for (path, [lo, hi]) in &stage.implied {
            let spot = Spot {
                stage: Some(stage.id),
                layer: None,
                parameter: Some(path),
            };
            if !(lo.is_finite() && hi.is_finite() && lo <= hi) {
                return Err(invalid(
                    recipe,
                    &spot,
                    format!(
                        "constraint `{path}` needs finite bounds with min <= max, got [{lo}, {hi}]"
                    ),
                ));
            }
            if !is_known_path(path, recipe.recipe.kind, stages) {
                return Err(invalid(
                    recipe,
                    &spot,
                    format!("constraint path `{path}` is not a known summary path of this recipe"),
                ));
            }
            let held = merged.entry(path.clone()).or_insert([*lo, *hi]);
            let (from, to) = (max(held[0], *lo), min(held[1], *hi));
            if from > to {
                return Err(invalid(
                    recipe,
                    &spot,
                    format!(
                        "stage `{}` implies `{path}` = [{lo}, {hi}], which does not meet [{}, {}]",
                        stage.id, held[0], held[1]
                    ),
                ));
            }
            *held = [from, to];
        }
    }
    Ok(merged)
}
