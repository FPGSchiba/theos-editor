//! The `feature` input: one feature of the `features` output of the `from` version.

use geojson::FeatureCollection;
use geojson::feature::Id;
use serde_json::Value;
use theos_gen_protocol::InputDecl;

use super::FillContext;
use crate::generate::GenError;

/// The role of the output that holds the features.
const FEATURES: &str = "features";

/// Refuses a feature id that the `from` version does not have, or whose `properties.type` the
/// input does not accept. An input the caller left out stays out. With a plain `from` file
/// (`theos gen run --from`) there is no version to check against: the id is accepted as written
/// and the generator validates it from the package itself.
pub(super) fn fill(
    ctx: &FillContext<'_>,
    name: &str,
    decl: &InputDecl,
    value: &mut Value,
) -> Result<(), GenError> {
    let Some(id) = value.as_str() else {
        return Ok(());
    };
    let InputDecl::Feature { parent_types } = decl else {
        return Ok(());
    };
    if ctx.from.is_none() && ctx.from_file {
        return Ok(());
    }
    let from = ctx.from.ok_or_else(|| {
        GenError::Refused(format!("input {name} names a feature and needs `from`"))
    })?;
    let bytes = from.read_output(FEATURES)?.ok_or_else(|| {
        GenError::Refused(format!(
            "version {} has no `{FEATURES}` output for input {name}",
            from.id()
        ))
    })?;
    let collection: FeatureCollection = serde_json::from_slice(&bytes).map_err(|e| {
        GenError::Refused(format!(
            "the `{FEATURES}` of version {} is not GeoJSON: {e}",
            from.id()
        ))
    })?;
    let feature = collection
        .features
        .iter()
        .find(|f| matches!(&f.id, Some(Id::String(s)) if s == id))
        .ok_or_else(|| {
            GenError::Refused(format!(
                "input {name}: version {} has no feature {id}",
                from.id()
            ))
        })?;
    let kind = feature
        .properties
        .as_ref()
        .and_then(|p| p.get("type"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !parent_types.is_empty() && !parent_types.iter().any(|t| t == kind) {
        return Err(GenError::Refused(format!(
            "input {name}: feature {id} is of type `{kind}`, expected one of {parent_types:?}"
        )));
    }
    Ok(())
}
