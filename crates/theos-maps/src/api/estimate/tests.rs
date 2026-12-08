use super::*;
use crate::recipe::{self, Planning};
use crate::runner::RunOptions;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn request(recipe: &str) -> RunRequest {
    RunRequest {
        recipe: recipe.to_owned(),
        seed: 1,
        inputs: serde_json::Map::new(),
        from: None,
        notes: Vec::new(),
        options: RunOptions::default(),
    }
}

// AC: CE-29.4
#[test]
fn the_estimate_matches_the_runner() -> TestResult {
    let request = request("fixture-small");
    let got = estimate_request(&request, &[])?;
    let registry = Registry::builtin();
    let catalog = recipe::catalog(&[])?;
    let loaded = catalog.recipes.get("fixture-small").ok_or("no recipe")?;
    let plan = recipe::plan(loaded, &registry, &request.inputs, Planning::Standalone)?;
    assert_eq!(got, estimate(&plan));
    assert!(got.bytes > 0);
    Ok(())
}

// AC: CE-29.4
#[test]
fn an_unknown_recipe_is_refused_by_the_estimate() {
    let refused = estimate_request(&request("no-such-recipe"), &[]);
    assert!(matches!(refused, Err(RunError::Recipe(_))), "{refused:?}");
}
