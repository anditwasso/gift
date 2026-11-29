//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Deterministic bridge between `gift-numerics` [`Decimal<SCALE>`] and
//! `rust_decimal::Decimal` under the `sota-wheels` feature gate.
//!
//! Guarantees:
//! - Checked 96-bit mantissa range enforcement (`|mantissa| <= 2^96 - 1`)
//! - Checked base-10 scale validation (`0..=28` for `rust_decimal`, `0..=38` for `Decimal<SCALE>`)
//! - Exact lossless rescaling when converting from `rust_decimal::Decimal`
//!   (trailing fractional zeros rescale cleanly; non-zero precision loss is rejected)
//! - Zero panics, zero indexing, and zero floating-point arithmetic

use crate::{Decimal, MAX_SCALE, NumericError, pow10_u128};

/// Maximum base-10 fractional scale supported by `rust_decimal::Decimal`.
pub const RUST_DECIMAL_MAX_SCALE: u8 = 28;

/// Maximum signed mantissa magnitude (`2^96 - 1`) representable by `rust_decimal::Decimal`.
pub const RUST_DECIMAL_MAX_MANTISSA: i128 = 79_228_162_514_264_337_593_543_950_335;

/// Converts a `gift-numerics` [`Decimal<SCALE>`] into a `rust_decimal::Decimal`.
///
/// # Errors
/// - Returns [`NumericError::ScaleOutOfBounds`] if `SCALE > RUST_DECIMAL_MAX_SCALE` (`28`).
/// - Returns [`NumericError::Overflow`] if `|value.mantissa()| > 2^96 - 1`.
#[inline]
pub fn to_rust_decimal<const SCALE: u8>(
    value: Decimal<SCALE>,
) -> Result<rust_decimal::Decimal, NumericError> {
    if SCALE > RUST_DECIMAL_MAX_SCALE {
        return Err(NumericError::ScaleOutOfBounds {
            scale: SCALE,
            max_scale: RUST_DECIMAL_MAX_SCALE,
        });
    }
    let mantissa = value.mantissa();
    if mantissa.unsigned_abs() > (RUST_DECIMAL_MAX_MANTISSA as u128) {
        return Err(NumericError::Overflow);
    }
    rust_decimal::Decimal::try_from_i128_with_scale(mantissa, u32::from(SCALE))
        .map_err(|_| NumericError::Overflow)
}

/// Deterministically converts a `rust_decimal::Decimal` into an exact
/// `gift-numerics` [`Decimal<SCALE>`] without silent precision loss.
///
/// - If `value.scale() < SCALE`, the mantissa is checked-multiplied by `10^(SCALE - value.scale())`.
/// - If `value.scale() > SCALE`, trailing fractional zeros are divided out exactly; any non-zero
///   excess fractional digits return [`NumericError::ScaleOutOfBounds`].
///
/// # Errors
/// - Returns [`NumericError::ScaleOutOfBounds`] if `SCALE > MAX_SCALE` (`38`) or if `value`
///   contains non-zero fractional digits beyond `SCALE`.
/// - Returns [`NumericError::Overflow`] if upscaling overflows `i128`.
#[inline]
pub fn from_rust_decimal<const SCALE: u8>(
    value: rust_decimal::Decimal,
) -> Result<Decimal<SCALE>, NumericError> {
    if SCALE > MAX_SCALE {
        return Err(NumericError::ScaleOutOfBounds {
            scale: SCALE,
            max_scale: MAX_SCALE,
        });
    }
    let Ok(src_scale) = u8::try_from(value.scale()) else {
        return Err(NumericError::ScaleOutOfBounds {
            scale: u8::MAX,
            max_scale: MAX_SCALE,
        });
    };
    let mantissa = value.mantissa();
    if src_scale == SCALE {
        return Decimal::<SCALE>::try_from_mantissa(mantissa);
    }
    if src_scale < SCALE {
        let diff = SCALE.saturating_sub(src_scale);
        let factor_u128 = pow10_u128(diff)?;
        let factor = i128::try_from(factor_u128).map_err(|_| NumericError::Overflow)?;
        let scaled = mantissa.checked_mul(factor).ok_or(NumericError::Overflow)?;
        return Decimal::<SCALE>::try_from_mantissa(scaled);
    }
    let diff = src_scale.saturating_sub(SCALE);
    let factor_u128 = pow10_u128(diff)?;
    let factor = i128::try_from(factor_u128).map_err(|_| NumericError::Overflow)?;
    let rem = mantissa.checked_rem(factor).ok_or(NumericError::Overflow)?;
    if rem != 0 {
        return Err(NumericError::ScaleOutOfBounds {
            scale: src_scale,
            max_scale: SCALE,
        });
    }
    let scaled = mantissa.checked_div(factor).ok_or(NumericError::Overflow)?;
    Decimal::<SCALE>::try_from_mantissa(scaled)
}

#[cfg(test)]
mod tests {
    use super::{
        RUST_DECIMAL_MAX_MANTISSA, RUST_DECIMAL_MAX_SCALE, from_rust_decimal, to_rust_decimal,
    };
    use crate::{Decimal, MAX_SCALE, NumericError};

    #[test]
    fn roundtrip_positive_negative_and_zero() {
        let cases_s2 = [0i128, 1, -1, 123_456, -987_654_321];
        for m in cases_s2 {
            let g = Decimal::<2>::from_mantissa(m);
            let rd = to_rust_decimal(g);
            assert!(rd.is_ok());
            if let Ok(rd_val) = rd {
                assert_eq!(rd_val.to_string(), g.to_string());
                let back = from_rust_decimal::<2>(rd_val);
                assert_eq!(back, Ok(g));
            }
        }

        let g0 = Decimal::<0>::from_mantissa(-42);
        let rd0 = to_rust_decimal(g0);
        assert_eq!(rd0, Ok(rust_decimal::Decimal::new(-42, 0)));
        if let Ok(rd_val) = rd0 {
            assert_eq!(from_rust_decimal::<0>(rd_val), Ok(g0));
        }

        let g8 = Decimal::<8>::from_mantissa(100_000_001);
        let rd8 = to_rust_decimal(g8);
        assert!(rd8.is_ok());
        if let Ok(rd_val) = rd8 {
            assert_eq!(rd_val.to_string(), g8.to_string());
            assert_eq!(from_rust_decimal::<8>(rd_val), Ok(g8));
        }
    }

    #[test]
    fn to_rust_decimal_rejects_scale_over_28() {
        let g = Decimal::<29>::from_mantissa(1);
        assert_eq!(
            to_rust_decimal(g),
            Err(NumericError::ScaleOutOfBounds {
                scale: 29,
                max_scale: RUST_DECIMAL_MAX_SCALE,
            })
        );
    }

    #[test]
    fn to_rust_decimal_enforces_96_bit_mantissa_bounds() {
        let max_pos = Decimal::<2>::from_mantissa(RUST_DECIMAL_MAX_MANTISSA);
        let max_neg = Decimal::<2>::from_mantissa(-RUST_DECIMAL_MAX_MANTISSA);
        let rd_pos = to_rust_decimal(max_pos);
        let rd_neg = to_rust_decimal(max_neg);
        assert!(rd_pos.is_ok());
        assert!(rd_neg.is_ok());
        if let Ok(v) = rd_pos {
            assert_eq!(from_rust_decimal::<2>(v), Ok(max_pos));
        }
        if let Ok(v) = rd_neg {
            assert_eq!(from_rust_decimal::<2>(v), Ok(max_neg));
        }

        let over_pos = Decimal::<2>::from_mantissa(RUST_DECIMAL_MAX_MANTISSA + 1);
        let over_neg = Decimal::<2>::from_mantissa(-(RUST_DECIMAL_MAX_MANTISSA + 1));
        let min_i128 = Decimal::<2>::from_mantissa(i128::MIN);
        assert_eq!(to_rust_decimal(over_pos), Err(NumericError::Overflow));
        assert_eq!(to_rust_decimal(over_neg), Err(NumericError::Overflow));
        assert_eq!(to_rust_decimal(min_i128), Err(NumericError::Overflow));
    }

    #[test]
    fn from_rust_decimal_upscales_and_downscales_exact_trailing_zeros() {
        let rd_one_dp = rust_decimal::Decimal::new(125, 1);
        assert_eq!(
            from_rust_decimal::<4>(rd_one_dp),
            Ok(Decimal::<4>::from_mantissa(125_000))
        );

        let rd_trailing_zeros = rust_decimal::Decimal::new(125_000, 4);
        assert_eq!(
            from_rust_decimal::<2>(rd_trailing_zeros),
            Ok(Decimal::<2>::from_mantissa(1_250))
        );

        let rd_neg_trailing = rust_decimal::Decimal::new(-425_000, 4);
        assert_eq!(
            from_rust_decimal::<2>(rd_neg_trailing),
            Ok(Decimal::<2>::from_mantissa(-4_250))
        );
    }

    #[test]
    fn from_rust_decimal_rejects_precision_loss_overflow_and_invalid_scale() {
        let rd_lossy = rust_decimal::Decimal::new(12_345, 3);
        assert_eq!(
            from_rust_decimal::<2>(rd_lossy),
            Err(NumericError::ScaleOutOfBounds {
                scale: 3,
                max_scale: 2,
            })
        );

        assert_eq!(
            from_rust_decimal::<20>(rust_decimal::Decimal::MAX),
            Err(NumericError::Overflow)
        );

        let rd_zero = rust_decimal::Decimal::new(0, 0);
        assert_eq!(
            from_rust_decimal::<39>(rd_zero),
            Err(NumericError::ScaleOutOfBounds {
                scale: 39,
                max_scale: MAX_SCALE,
            })
        );
    }
}
