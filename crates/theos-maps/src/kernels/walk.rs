//! The terms of a walk over terrain (Tobler 1993), shared by every stage that measures one.

use serde::{Deserialize, Serialize};

use super::num::max;

/// Tobler's speed on flat ground at the peak, km/h.
const PEAK_KMH: f64 = 6.0;
/// The steepness of the fall-off, per unit of slope.
const FALL_OFF: f64 = 3.5;
/// The slope of the peak: a downhill of 5 %.
const PEAK_SLOPE: f64 = -0.05;
/// Kilometres per hour in one metre per second.
const KMH_PER_MS: f64 = 3.6;

/// Off-road and road terms of a walk (Tobler 1993), the parameters of `travel` (ruling L3); the
/// defaults are 0.3.0's, but the off-path factor (spec §5.9).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct WalkModel {
    /// Seconds for each stream or big-river cell a step passes.
    pub ford_penalty_s: f64,
    /// Seconds for each step that passes or ends in a lake cell.
    pub lake_penalty_s: f64,
    /// The factor on the speed on a road.
    pub road_speedup: f64,
    /// The factor on the speed off roads.
    pub off_path_factor: f64,
    /// The least speed before the road speed-up, m/s.
    pub road_min_speed_ms: f64,
}

impl Default for WalkModel {
    fn default() -> Self {
        Self {
            ford_penalty_s: 120.0,
            lake_penalty_s: 900.0,
            road_speedup: 1.3,
            off_path_factor: 0.6,
            road_min_speed_ms: 1.2,
        }
    }
}

/// Which way a walk is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// From the sources to every cell (`travel`'s `reach_min`).
    FromSources,
    /// From every cell to the targets: the cost of a step b → a stands on the edge a → b.
    ToTargets,
}

/// Tobler's hiking speed in m/s on a step of signed slope `slope` (rise over run).
#[must_use]
pub fn tobler_ms(slope: f64) -> f64 {
    PEAK_KMH * libm::exp(-FALL_OFF * (slope - PEAK_SLOPE).abs()) / KMH_PER_MS
}

impl WalkModel {
    /// The speed of a step of Tobler speed `tobler` off roads or on one, m/s: on a road at least
    /// `road_min_speed_ms`, times `road_speedup`; off roads times `off_path_factor`.
    #[must_use]
    pub fn speed_ms(&self, tobler: f64, on_road: bool) -> f64 {
        if on_road {
            max(tobler, self.road_min_speed_ms) * self.road_speedup
        } else {
            tobler * self.off_path_factor
        }
    }
}
