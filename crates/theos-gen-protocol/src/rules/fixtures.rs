//! The protocol's examples as typed values, for the rule tests.

use std::path::Path;

use serde_json::json;

use crate::{Description, Manifest, Request};

/// The describe, request and manifest examples of `docs/generators.md` §3, with a frame.
pub fn example() -> (Description, Request, Manifest) {
    let d = serde_json::from_value(json!({
        "protocol": 1, "name": "theos-maps", "version": "1.0.0", "produces": ["map"],
        "accepts_notes": false,
        "recipes": [{"id": "hearth-valley", "title": "Hearth valley terrain",
                     "inputs": {}, "seeded": true}]
    }))
    .unwrap();
    let req = serde_json::from_value(json!({
        "protocol": 1, "recipe": "hearth-valley", "seed": 1, "inputs": {}, "from": null,
        "notes": []
    }))
    .unwrap();
    let m = serde_json::from_value(json!({
        "protocol": 1, "generator": "theos-maps@1.0.0", "recipe": "hearth-valley", "seed": 1,
        "inputs": {},
        "outputs": {"base": "s1-base.png", "truth": "s1-truth.png", "inworld": "s1-inworld.png",
                    "package": "s1.theosmap"},
        "results": {"relief_m": 1234, "lakes_pct": 2.99, "pass": true},
        "frame": {"size_m": [24000, 24000],
                  "levels": [{"id": "ground", "elevation_m": 0}, {"id": "gallery", "elevation_m": 6}]}
    }))
    .unwrap();
    (d, req, m)
}

/// Creates every file the manifest names under `out`.
pub fn write_outputs(m: &Manifest, out: &Path) {
    for path in m.outputs.values() {
        let file = out.join(path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(file, "x").unwrap();
    }
}
