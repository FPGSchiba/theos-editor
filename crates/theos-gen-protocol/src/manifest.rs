//! The manifest a run writes into its output directory.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The record of one run. Keys this version does not know are kept in `rest`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    /// Protocol version.
    pub protocol: u32,
    /// `name@version` of the generator.
    pub generator: String,
    /// Recipe id.
    pub recipe: String,
    /// Seed of the run.
    pub seed: u64,
    /// The inputs the run used.
    pub inputs: Map<String, Value>,
    /// Output role to path relative to the output directory.
    pub outputs: BTreeMap<String, String>,
    /// Result values (numbers, booleans, short strings).
    pub results: Map<String, Value>,
    /// The frame of a map, when the generator produces maps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
    /// Every other key of the manifest.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The frame of a map in metres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// Width and height in metres.
    pub size_m: [f64; 2],
    /// North-west corner in the parent's frame, for a child map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_m: Option<[f64; 2]>,
    /// Storeys of an indoor map, bottom to top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levels: Option<Vec<Level>>,
}

/// One storey of an indoor map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Level {
    /// Level id.
    pub id: String,
    /// Elevation in metres.
    pub elevation_m: f64,
}
