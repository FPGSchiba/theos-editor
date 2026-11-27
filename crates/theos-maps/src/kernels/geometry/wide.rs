//! A 128 x 128 bit product in 256 bits, for exact comparisons of products that overflow `i128`.

const LOW: u128 = (1 << 64) - 1;

/// `a * b` as `(high, low)` 128-bit halves; tuples compare like the 256-bit values.
pub(super) fn mul(a: u128, b: u128) -> (u128, u128) {
    let (a0, a1) = (a & LOW, a >> 64);
    let (b0, b1) = (b & LOW, b >> 64);
    let (p00, p01, p10, p11) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
    // At most three terms below 2^64 each: no overflow.
    let mid = (p00 >> 64) + (p01 & LOW) + (p10 & LOW);
    let low = (p00 & LOW) | ((mid & LOW) << 64);
    let high = p11 + (p01 >> 64) + (p10 >> 64) + (mid >> 64);
    (high, low)
}

/// A non-negative `i128` as `u128`. Callers exclude negative values (debug builds assert it);
/// release builds map one to 0.
pub(super) fn nonneg(x: i128) -> u128 {
    debug_assert!(x >= 0, "nonneg called with {x}");
    u128::try_from(x).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wide_product_is_exact() {
        assert_eq!(mul(3, 5), (0, 15));
        assert_eq!(mul(u128::MAX, 2), (1, u128::MAX - 1));
        assert_eq!(mul(u128::MAX, u128::MAX), (u128::MAX - 1, 1));
        assert_eq!(mul(1 << 64, 1 << 64), (1, 0));
    }
}
