//! The fine relief added to the resampled parent height (spec P29 §5.5).

use crate::grid::Grid;
use crate::kernels::noise::spectral_noise;
use crate::rng::StageRng;

/// Spectral noise of exponent `beta` with zero mean and a deviation of `relief_m`, holding the
/// waves down to a wavelength of `length_m`: the band tops out at `size_m / length_m` cycles
/// per map. One draw from `rng`.
pub(crate) fn relief(
    rows: usize,
    cols: usize,
    size_m: f64,
    rng: &mut StageRng,
    relief_m: f64,
    length_m: f64,
    beta: f64,
) -> Grid<f64> {
    let noise = spectral_noise(rows, cols, rng, beta, 0.0, Some(size_m / length_m));
    noise.map(|v| v * relief_m)
}
