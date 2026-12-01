//! The table of settlement maps; settlement features are numbered per type, like terrain's.

use super::{FrameRule, IdScheme, KindTable, OwnSeed, no_metrics, no_recipe_types};
use crate::child::values::CLASS_FRAME;
use crate::child::{ClassSource, ParentContext, class_frame_of};
use crate::error::RunError;
use crate::features::settlement;
use crate::package::SETTLEMENT_LAYERS;
use crate::recipe::{Plan, RecipeError};
use crate::render::SETTLEMENT_RENDERS;
use crate::stage::{LayerSpec, MapKind};
use crate::stages::settlement::metrics;
use crate::world::Layer;
use serde_json::Value;

/// The settlement entry.
pub(super) const TABLE: KindTable = KindTable {
    kind: MapKind::Settlement,
    layers: SETTLEMENT_LAYERS,
    capabilities: &[],
    optional_layers: &[],
    level_layers: &[],
    renders: SETTLEMENT_RENDERS,
    types: settlement::TYPES,
    level_types: &[],
    recipe_types: no_recipe_types,
    ids: IdScheme::ByType,
    summary_paths: &metrics::PATHS,
    metrics: no_metrics,
    features: settlement::build,
    title,
    frame: FrameRule::SettlementClass,
    own_seeds: &[OwnSeed {
        spec: LayerSpec::value(CLASS_FRAME, "class_frame"),
        build: class_frame,
    }],
    levels: false,
    check_frame: None,
    check_plan: None,
};

/// The class table entry of the map (`class_frame`): the class of the parent feature, or of the
/// `site_terrain` stage of a map without a parent.
fn class_frame(plan: &Plan, parent: Option<&ParentContext>) -> Result<Layer, RunError> {
    let source = match parent {
        Some(parent) => ClassSource::Parent(&parent.feature.ty),
        None => ClassSource::Site,
    };
    let value = class_frame_of(MapKind::Settlement, &plan.recipe, source)?.ok_or_else(|| {
        RecipeError::Invalid {
            recipe: plan.recipe_id.clone(),
            stage: None,
            layer: Some(CLASS_FRAME.to_owned()),
            parameter: None,
            message: "this kind of map has no class table".to_owned(),
        }
    })?;
    Ok(Layer::Value(Box::new(value)))
}

/// `<recipe> · seed <n> · <buildings> buildings · population <population_est>`: the numbers are
/// the metrics of `settlement_metrics`, which the run hands to the title under their summary
/// paths (`stages.settlement_metrics.<name>`); a part whose metric is absent is left out.
fn title(recipe: &str, seed: u64, metrics: &Value) -> String {
    let number = |path: &str| metrics.get(path).and_then(Value::as_f64);
    let mut parts = vec![recipe.to_owned(), format!("seed {seed}")];
    if let Some(buildings) = number(metrics::BUILDINGS_PATH) {
        parts.push(format!("{buildings} buildings"));
    }
    if let Some(population) = number(metrics::POPULATION_PATH) {
        parts.push(format!("population {population}"));
    }
    parts.join(" \u{b7} ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_title_names_buildings_and_population() {
        let flat = json!({
            "stages.settlement_metrics.buildings": 523.0,
            "stages.settlement_metrics.population_est": 2615.0,
        });
        assert_eq!(
            title("market-town", 4, &flat),
            "market-town \u{b7} seed 4 \u{b7} 523 buildings \u{b7} population 2615"
        );
        assert_eq!(title("r", 1, &json!({})), "r \u{b7} seed 1");
    }
}
