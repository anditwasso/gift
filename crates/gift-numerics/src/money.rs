//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Exact ISO 4217 [`Money`], IEEE 754-2019 [`RoundingMode`], and penny-conserving
//! deterministic allocation for `gift-numerics`.
//!
//! Guarantees:
//! - Zero floating-point arithmetic (pure `i128` minor-unit representation)
//! - Explicit currency safety (`checked_add` / `checked_sub` reject cross-currency mixing)
//! - Exact penny conservation (`sum(allocate(weights)) == total`) via deterministic
//!   largest-remainder distribution

use std::cmp::Ordering;
use std::fmt;

/// Canonical diagnostic code for cross-currency arithmetic mixing.
pub const ERR_E_NUM_CURRENCY_MISMATCH: &str = "E-NUM-CURRENCY-MISMATCH";

/// Canonical diagnostic code for division by zero in rounded scaling.
pub const ERR_E_NUM_DIV_ZERO: &str = "E-NUM-DIV-ZERO";

/// Canonical diagnostic code for signed 128-bit arithmetic overflow.
pub const ERR_E_NUM_OVERFLOW: &str = "E-NUM-OVERFLOW";

/// Canonical diagnostic code for empty or zero-sum allocation weights.
pub const ERR_E_NUM_INVALID_WEIGHTS: &str = "E-NUM-INVALID-WEIGHTS";

/// IEEE 754-2019 rounding modes for exact rational scaling and division.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RoundingMode {
    /// Round to nearest; ties round to the nearest even integer (banker's rounding).
    HalfEven,
    /// Round to nearest; ties round away from zero.
    HalfUp,
    /// Round to nearest; ties round toward zero.
    HalfDown,
    /// Round toward negative infinity.
    Floor,
    /// Round toward positive infinity.
    Ceiling,
    /// Truncate toward zero.
    TowardZero,
    /// Round away from zero whenever there is any non-zero remainder.
    AwayFromZero,
}

/// ISO 4217 currency codes with canonical minor-unit exponents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CurrencyCode {
    /// United States Dollar (minor unit exponent 2).
    Usd,
    /// Euro (minor unit exponent 2).
    Eur,
    /// British Pound Sterling (minor unit exponent 2).
    Gbp,
    /// Japanese Yen (minor unit exponent 0).
    Jpy,
    /// Chinese Yuan Renminbi (minor unit exponent 2).
    Cny,
    /// Swiss Franc (minor unit exponent 2).
    Chf,
    /// Singapore Dollar (minor unit exponent 2).
    Sgd,
    /// Hong Kong Dollar (minor unit exponent 2).
    Hkd,
    /// Canadian Dollar (minor unit exponent 2).
    Cad,
    /// Australian Dollar (minor unit exponent 2).
    Aud,
    /// Kuwaiti Dinar (minor unit exponent 3).
    Kwd,
    /// Bahraini Dinar (minor unit exponent 3).
    Bhd,
}

impl CurrencyCode {
    /// Returns the uppercase 3-letter ISO 4217 alphabetic code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Usd => "USD",
            Self::Eur => "EUR",
            Self::Gbp => "GBP",
            Self::Jpy => "JPY",
            Self::Cny => "CNY",
            Self::Chf => "CHF",
            Self::Sgd => "SGD",
            Self::Hkd => "HKD",
            Self::Cad => "CAD",
            Self::Aud => "AUD",
            Self::Kwd => "KWD",
            Self::Bhd => "BHD",
        }
    }

    /// Returns the ISO 4217 minor-unit decimal exponent (`0`, `2`, or `3`).
    #[must_use]
    pub const fn minor_unit_exponent(&self) -> u8 {
        match self {
            Self::Jpy => 0,
            Self::Usd
            | Self::Eur
            | Self::Gbp
            | Self::Cny
            | Self::Chf
            | Self::Sgd
            | Self::Hkd
            | Self::Cad
            | Self::Aud => 2,
            Self::Kwd | Self::Bhd => 3,
        }
    }
}

impl fmt::Display for CurrencyCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Errors returned by checked [`Money`] arithmetic, scaling, and allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MoneyError {
    /// Attempted to combine monetary amounts with distinct ISO 4217 currencies.
    CurrencyMismatch {
        lhs: CurrencyCode,
        rhs: CurrencyCode,
    },
    /// Attempted division or scaling by zero.
    DivisionByZero,
    /// Signed 128-bit arithmetic overflow.
    Overflow,
    /// Allocation weights slice was empty or summed to zero.
    InvalidWeights,
}

impl MoneyError {
    /// Returns the canonical diagnostic code for this error.
    #[must_use]
    pub const fn error_code(&self) -> &'static str {
        match self {
            Self::CurrencyMismatch { .. } => ERR_E_NUM_CURRENCY_MISMATCH,
            Self::DivisionByZero => ERR_E_NUM_DIV_ZERO,
            Self::Overflow => ERR_E_NUM_OVERFLOW,
            Self::InvalidWeights => ERR_E_NUM_INVALID_WEIGHTS,
        }
    }
}

impl fmt::Display for MoneyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CurrencyMismatch { lhs, rhs } => write!(
                f,
                "{ERR_E_NUM_CURRENCY_MISMATCH}: cannot combine {} and {}",
                lhs.code(),
                rhs.code()
            ),
            Self::DivisionByZero => write!(f, "{ERR_E_NUM_DIV_ZERO}: division by zero"),
            Self::Overflow => write!(f, "{ERR_E_NUM_OVERFLOW}: i128 monetary overflow"),
            Self::InvalidWeights => {
                write!(
                    f,
                    "{ERR_E_NUM_INVALID_WEIGHTS}: allocation weights must be non-empty with positive sum"
                )
            }
        }
    }
}

impl std::error::Error for MoneyError {}

/// Exact integer division `num / den` under IEEE 754-2019 [`RoundingMode`].
///
/// Uses pure integer arithmetic (`i128` + `u128` remainder comparison) with zero
/// floating-point operations and zero panics.
pub fn round_div_i128(num: i128, den: i128, mode: RoundingMode) -> Result<i128, MoneyError> {
    if den == 0 {
        return Err(MoneyError::DivisionByZero);
    }
    let q = num.checked_div(den).ok_or(MoneyError::Overflow)?;
    let r = num.checked_rem(den).ok_or(MoneyError::Overflow)?;
    if r == 0 {
        return Ok(q);
    }

    let is_positive = (num < 0) == (den < 0);
    let abs_r = r.unsigned_abs();
    let abs_d = den.unsigned_abs();
    let cmp_half = match abs_r.checked_mul(2) {
        Some(twice_r) => twice_r.cmp(&abs_d),
        None => Ordering::Greater,
    };

    let round_away = match mode {
        RoundingMode::TowardZero => false,
        RoundingMode::AwayFromZero => true,
        RoundingMode::Ceiling => is_positive,
        RoundingMode::Floor => !is_positive,
        RoundingMode::HalfUp => cmp_half != Ordering::Less,
        RoundingMode::HalfDown => cmp_half == Ordering::Greater,
        RoundingMode::HalfEven => {
            cmp_half == Ordering::Greater || (cmp_half == Ordering::Equal && (q & 1) != 0)
        }
    };

    if round_away {
        if is_positive {
            q.checked_add(1).ok_or(MoneyError::Overflow)
        } else {
            q.checked_sub(1).ok_or(MoneyError::Overflow)
        }
    } else {
        Ok(q)
    }
}

/// Exact monetary amount stored in integer minor units paired with an ISO 4217 [`CurrencyCode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Money {
    /// Signed amount in minor units (e.g., cents for USD, yen for JPY, fils for KWD).
    pub amount_minor: i128,
    /// ISO 4217 currency tag.
    pub currency: CurrencyCode,
}

impl Money {
    /// Constructs a [`Money`] value from minor units and currency code.
    #[must_use]
    pub const fn new(amount_minor: i128, currency: CurrencyCode) -> Self {
        Self {
            amount_minor,
            currency,
        }
    }

    /// Returns a zero monetary amount in `currency`.
    #[must_use]
    pub const fn zero(currency: CurrencyCode) -> Self {
        Self {
            amount_minor: 0,
            currency,
        }
    }

    /// Checked addition rejecting cross-currency mixing (`ERR_E_NUM_CURRENCY_MISMATCH`).
    pub fn checked_add(self, rhs: Self) -> Result<Self, MoneyError> {
        if self.currency != rhs.currency {
            return Err(MoneyError::CurrencyMismatch {
                lhs: self.currency,
                rhs: rhs.currency,
            });
        }
        let sum = self
            .amount_minor
            .checked_add(rhs.amount_minor)
            .ok_or(MoneyError::Overflow)?;
        Ok(Self {
            amount_minor: sum,
            currency: self.currency,
        })
    }

    /// Checked subtraction rejecting cross-currency mixing (`ERR_E_NUM_CURRENCY_MISMATCH`).
    pub fn checked_sub(self, rhs: Self) -> Result<Self, MoneyError> {
        if self.currency != rhs.currency {
            return Err(MoneyError::CurrencyMismatch {
                lhs: self.currency,
                rhs: rhs.currency,
            });
        }
        let diff = self
            .amount_minor
            .checked_sub(rhs.amount_minor)
            .ok_or(MoneyError::Overflow)?;
        Ok(Self {
            amount_minor: diff,
            currency: self.currency,
        })
    }

    /// Scales this monetary amount by the exact rational `num / den` using `mode`.
    pub fn scale_round(self, num: i128, den: i128, mode: RoundingMode) -> Result<Self, MoneyError> {
        if den == 0 {
            return Err(MoneyError::DivisionByZero);
        }
        let scaled_num = self
            .amount_minor
            .checked_mul(num)
            .ok_or(MoneyError::Overflow)?;
        let rounded = round_div_i128(scaled_num, den, mode)?;
        Ok(Self {
            amount_minor: rounded,
            currency: self.currency,
        })
    }

    /// Allocates `self` across `weights` using deterministic largest-remainder distribution,
    /// guaranteeing exact penny conservation (`sum(parts) == self`).
    ///
    /// Ties in remainder magnitude are broken deterministically by lowest weight index.
    pub fn allocate(self, weights: &[u64]) -> Result<Vec<Self>, MoneyError> {
        if weights.is_empty() {
            return Err(MoneyError::InvalidWeights);
        }
        let mut total_weight: i128 = 0;
        for &w in weights {
            total_weight = total_weight
                .checked_add(i128::from(w))
                .ok_or(MoneyError::Overflow)?;
        }
        if total_weight == 0 {
            return Err(MoneyError::InvalidWeights);
        }

        let mut parts: Vec<Self> = Vec::with_capacity(weights.len());
        let mut remainders: Vec<(u128, usize)> = Vec::with_capacity(weights.len());
        let mut sum_base: i128 = 0;

        for (idx, &w) in weights.iter().enumerate() {
            let prod = self
                .amount_minor
                .checked_mul(i128::from(w))
                .ok_or(MoneyError::Overflow)?;
            let base = prod.checked_div(total_weight).ok_or(MoneyError::Overflow)?;
            let rem = prod.checked_rem(total_weight).ok_or(MoneyError::Overflow)?;
            sum_base = sum_base.checked_add(base).ok_or(MoneyError::Overflow)?;
            parts.push(Self::new(base, self.currency));
            remainders.push((rem.unsigned_abs(), idx));
        }

        let residual = self
            .amount_minor
            .checked_sub(sum_base)
            .ok_or(MoneyError::Overflow)?;
        let step: i128 = if residual >= 0 { 1 } else { -1 };
        let extra_count =
            usize::try_from(residual.unsigned_abs()).map_err(|_| MoneyError::Overflow)?;

        remainders.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        for &(_, target_idx) in remainders.iter().take(extra_count) {
            if let Some(slot) = parts.get_mut(target_idx) {
                slot.amount_minor = slot
                    .amount_minor
                    .checked_add(step)
                    .ok_or(MoneyError::Overflow)?;
            }
        }

        Ok(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn currency_codes_and_minor_unit_exponents_match_iso_4217() {
        assert_eq!(CurrencyCode::Jpy.code(), "JPY");
        assert_eq!(CurrencyCode::Jpy.minor_unit_exponent(), 0);

        for (ccy, expected_code) in [
            (CurrencyCode::Usd, "USD"),
            (CurrencyCode::Eur, "EUR"),
            (CurrencyCode::Gbp, "GBP"),
            (CurrencyCode::Cny, "CNY"),
            (CurrencyCode::Chf, "CHF"),
            (CurrencyCode::Sgd, "SGD"),
            (CurrencyCode::Hkd, "HKD"),
            (CurrencyCode::Cad, "CAD"),
            (CurrencyCode::Aud, "AUD"),
        ] {
            assert_eq!(ccy.code(), expected_code);
            assert_eq!(ccy.minor_unit_exponent(), 2);
        }

        assert_eq!(CurrencyCode::Kwd.code(), "KWD");
        assert_eq!(CurrencyCode::Kwd.minor_unit_exponent(), 3);
        assert_eq!(CurrencyCode::Bhd.code(), "BHD");
        assert_eq!(CurrencyCode::Bhd.minor_unit_exponent(), 3);
    }

    #[test]
    fn round_div_i128_bankers_rounding_and_all_ieee_modes() {
        // HalfEven (banker's rounding): 2.5 -> 2, 3.5 -> 4, -2.5 -> -2, -3.5 -> -4.
        assert_eq!(round_div_i128(5, 2, RoundingMode::HalfEven), Ok(2));
        assert_eq!(round_div_i128(7, 2, RoundingMode::HalfEven), Ok(4));
        assert_eq!(round_div_i128(-5, 2, RoundingMode::HalfEven), Ok(-2));
        assert_eq!(round_div_i128(-7, 2, RoundingMode::HalfEven), Ok(-4));

        // HalfUp vs HalfDown.
        assert_eq!(round_div_i128(5, 2, RoundingMode::HalfUp), Ok(3));
        assert_eq!(round_div_i128(-5, 2, RoundingMode::HalfUp), Ok(-3));
        assert_eq!(round_div_i128(5, 2, RoundingMode::HalfDown), Ok(2));
        assert_eq!(round_div_i128(-5, 2, RoundingMode::HalfDown), Ok(-2));

        // Floor, Ceiling, TowardZero, AwayFromZero.
        assert_eq!(round_div_i128(5, 2, RoundingMode::Floor), Ok(2));
        assert_eq!(round_div_i128(-5, 2, RoundingMode::Floor), Ok(-3));
        assert_eq!(round_div_i128(5, 2, RoundingMode::Ceiling), Ok(3));
        assert_eq!(round_div_i128(-5, 2, RoundingMode::Ceiling), Ok(-2));
        assert_eq!(round_div_i128(5, 2, RoundingMode::TowardZero), Ok(2));
        assert_eq!(round_div_i128(-5, 2, RoundingMode::TowardZero), Ok(-2));
        assert_eq!(round_div_i128(1, 4, RoundingMode::AwayFromZero), Ok(1));
        assert_eq!(round_div_i128(-1, 4, RoundingMode::AwayFromZero), Ok(-1));

        // Division by zero rejected.
        assert_eq!(
            round_div_i128(10, 0, RoundingMode::HalfEven),
            Err(MoneyError::DivisionByZero)
        );
    }

    #[test]
    fn checked_add_and_sub_reject_cross_currency_mixing() {
        let usd = Money::new(10_000, CurrencyCode::Usd);
        let eur = Money::new(5_000, CurrencyCode::Eur);

        let add_err = usd.checked_add(eur);
        assert_eq!(
            add_err,
            Err(MoneyError::CurrencyMismatch {
                lhs: CurrencyCode::Usd,
                rhs: CurrencyCode::Eur,
            })
        );
        if let Err(err) = add_err {
            assert_eq!(err.error_code(), ERR_E_NUM_CURRENCY_MISMATCH);
            assert!(err.to_string().contains(ERR_E_NUM_CURRENCY_MISMATCH));
        }

        let sub_err = usd.checked_sub(eur);
        assert_eq!(
            sub_err,
            Err(MoneyError::CurrencyMismatch {
                lhs: CurrencyCode::Usd,
                rhs: CurrencyCode::Eur,
            })
        );

        assert_eq!(
            usd.checked_add(Money::new(2_500, CurrencyCode::Usd)),
            Ok(Money::new(12_500, CurrencyCode::Usd))
        );
        assert_eq!(
            usd.checked_sub(Money::new(2_500, CurrencyCode::Usd)),
            Ok(Money::new(7_500, CurrencyCode::Usd))
        );
    }

    #[test]
    fn allocate_conserves_every_penny_deterministically() {
        // $100.00 split [1, 1, 1] -> [33.34, 33.33, 33.33], sum == $100.00.
        let total = Money::new(10_000, CurrencyCode::Usd);
        let parts = total.allocate(&[1, 1, 1]).unwrap_or_default();
        assert_eq!(
            parts,
            vec![
                Money::new(3_334, CurrencyCode::Usd),
                Money::new(3_333, CurrencyCode::Usd),
                Money::new(3_333, CurrencyCode::Usd),
            ]
        );
        let sum: i128 = parts.iter().map(|m| m.amount_minor).sum();
        assert_eq!(sum, total.amount_minor);

        // Negative refund -$100.00 split [1, 1, 1] -> [-33.34, -33.33, -33.33].
        let refund = Money::new(-10_000, CurrencyCode::Usd);
        let neg_parts = refund.allocate(&[1, 1, 1]).unwrap_or_default();
        assert_eq!(
            neg_parts,
            vec![
                Money::new(-3_334, CurrencyCode::Usd),
                Money::new(-3_333, CurrencyCode::Usd),
                Money::new(-3_333, CurrencyCode::Usd),
            ]
        );
        let neg_sum: i128 = neg_parts.iter().map(|m| m.amount_minor).sum();
        assert_eq!(neg_sum, refund.amount_minor);

        // Empty or all-zero weights rejected.
        assert_eq!(total.allocate(&[]), Err(MoneyError::InvalidWeights));
        assert_eq!(total.allocate(&[0, 0]), Err(MoneyError::InvalidWeights));
    }

    #[test]
    fn scale_round_applies_mode_and_preserves_currency() {
        let base = Money::new(5, CurrencyCode::Sgd);
        assert_eq!(
            base.scale_round(1, 2, RoundingMode::HalfEven),
            Ok(Money::new(2, CurrencyCode::Sgd))
        );
        assert_eq!(
            Money::new(7, CurrencyCode::Sgd).scale_round(1, 2, RoundingMode::HalfEven),
            Ok(Money::new(4, CurrencyCode::Sgd))
        );
    }
}
