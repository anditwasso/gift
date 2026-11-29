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

/// ISO 4217 active currency codes with canonical minor-unit exponents and numeric codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CurrencyCode {
    /// United States Dollar (`USD`, ISO 4217 numeric `840`, minor-unit exponent `2`).
    Usd,
    /// Euro (`EUR`, ISO 4217 numeric `978`, minor-unit exponent `2`).
    Eur,
    /// British Pound Sterling (`GBP`, ISO 4217 numeric `826`, minor-unit exponent `2`).
    Gbp,
    /// Japanese Yen (`JPY`, ISO 4217 numeric `392`, minor-unit exponent `0`).
    Jpy,
    /// Chinese Yuan Renminbi (`CNY`, ISO 4217 numeric `156`, minor-unit exponent `2`).
    Cny,
    /// Swiss Franc (`CHF`, ISO 4217 numeric `756`, minor-unit exponent `2`).
    Chf,
    /// Canadian Dollar (`CAD`, ISO 4217 numeric `124`, minor-unit exponent `2`).
    Cad,
    /// Australian Dollar (`AUD`, ISO 4217 numeric `036`, minor-unit exponent `2`).
    Aud,
    /// New Zealand Dollar (`NZD`, ISO 4217 numeric `554`, minor-unit exponent `2`).
    Nzd,
    /// Hong Kong Dollar (`HKD`, ISO 4217 numeric `344`, minor-unit exponent `2`).
    Hkd,
    /// Singapore Dollar (`SGD`, ISO 4217 numeric `702`, minor-unit exponent `2`).
    Sgd,
    /// South Korean Won (`KRW`, ISO 4217 numeric `410`, minor-unit exponent `0`).
    Krw,
    /// Indian Rupee (`INR`, ISO 4217 numeric `356`, minor-unit exponent `2`).
    Inr,
    /// Brazilian Real (`BRL`, ISO 4217 numeric `986`, minor-unit exponent `2`).
    Brl,
    /// Mexican Peso (`MXN`, ISO 4217 numeric `484`, minor-unit exponent `2`).
    Mxn,
    /// South African Rand (`ZAR`, ISO 4217 numeric `710`, minor-unit exponent `2`).
    Zar,
    /// Swedish Krona (`SEK`, ISO 4217 numeric `752`, minor-unit exponent `2`).
    Sek,
    /// Norwegian Krone (`NOK`, ISO 4217 numeric `578`, minor-unit exponent `2`).
    Nok,
    /// Danish Krone (`DKK`, ISO 4217 numeric `208`, minor-unit exponent `2`).
    Dkk,
    /// Polish Zloty (`PLN`, ISO 4217 numeric `985`, minor-unit exponent `2`).
    Pln,
    /// Czech Koruna (`CZK`, ISO 4217 numeric `203`, minor-unit exponent `2`).
    Czk,
    /// Hungarian Forint (`HUF`, ISO 4217 numeric `348`, minor-unit exponent `2`).
    Huf,
    /// Turkish Lira (`TRY`, ISO 4217 numeric `949`, minor-unit exponent `2`).
    Try,
    /// Israeli New Shekel (`ILS`, ISO 4217 numeric `376`, minor-unit exponent `2`).
    Ils,
    /// United Arab Emirates Dirham (`AED`, ISO 4217 numeric `784`, minor-unit exponent `2`).
    Aed,
    /// Saudi Riyal (`SAR`, ISO 4217 numeric `682`, minor-unit exponent `2`).
    Sar,
    /// Qatari Riyal (`QAR`, ISO 4217 numeric `634`, minor-unit exponent `2`).
    Qar,
    /// Kuwaiti Dinar (`KWD`, ISO 4217 numeric `414`, minor-unit exponent `3`).
    Kwd,
    /// Bahraini Dinar (`BHD`, ISO 4217 numeric `048`, minor-unit exponent `3`).
    Bhd,
    /// Omani Rial (`OMR`, ISO 4217 numeric `512`, minor-unit exponent `3`).
    Omr,
    /// Jordanian Dinar (`JOD`, ISO 4217 numeric `400`, minor-unit exponent `3`).
    Jod,
    /// New Taiwan Dollar (`TWD`, ISO 4217 numeric `901`, minor-unit exponent `2`).
    Twd,
    /// Thai Baht (`THB`, ISO 4217 numeric `764`, minor-unit exponent `2`).
    Thb,
    /// Malaysian Ringgit (`MYR`, ISO 4217 numeric `458`, minor-unit exponent `2`).
    Myr,
    /// Indonesian Rupiah (`IDR`, ISO 4217 numeric `360`, minor-unit exponent `2`).
    Idr,
    /// Philippine Peso (`PHP`, ISO 4217 numeric `608`, minor-unit exponent `2`).
    Php,
    /// Vietnamese Dong (`VND`, ISO 4217 numeric `704`, minor-unit exponent `0`).
    Vnd,
    /// Chilean Peso (`CLP`, ISO 4217 numeric `152`, minor-unit exponent `0`).
    Clp,
    /// Colombian Peso (`COP`, ISO 4217 numeric `170`, minor-unit exponent `2`).
    Cop,
    /// Peruvian Sol (`PEN`, ISO 4217 numeric `604`, minor-unit exponent `2`).
    Pen,
    /// Argentine Peso (`ARS`, ISO 4217 numeric `032`, minor-unit exponent `2`).
    Ars,
    /// Nigerian Naira (`NGN`, ISO 4217 numeric `566`, minor-unit exponent `2`).
    Ngn,
    /// Egyptian Pound (`EGP`, ISO 4217 numeric `818`, minor-unit exponent `2`).
    Egp,
    /// Pakistani Rupee (`PKR`, ISO 4217 numeric `586`, minor-unit exponent `2`).
    Pkr,
    /// Bangladeshi Taka (`BDT`, ISO 4217 numeric `050`, minor-unit exponent `2`).
    Bdt,
}

impl CurrencyCode {
    /// Canonical slice of all 45 active ISO 4217 currencies in this table.
    pub const ALL: &'static [Self] = &[
        Self::Usd,
        Self::Eur,
        Self::Gbp,
        Self::Jpy,
        Self::Cny,
        Self::Chf,
        Self::Cad,
        Self::Aud,
        Self::Nzd,
        Self::Hkd,
        Self::Sgd,
        Self::Krw,
        Self::Inr,
        Self::Brl,
        Self::Mxn,
        Self::Zar,
        Self::Sek,
        Self::Nok,
        Self::Dkk,
        Self::Pln,
        Self::Czk,
        Self::Huf,
        Self::Try,
        Self::Ils,
        Self::Aed,
        Self::Sar,
        Self::Qar,
        Self::Kwd,
        Self::Bhd,
        Self::Omr,
        Self::Jod,
        Self::Twd,
        Self::Thb,
        Self::Myr,
        Self::Idr,
        Self::Php,
        Self::Vnd,
        Self::Clp,
        Self::Cop,
        Self::Pen,
        Self::Ars,
        Self::Ngn,
        Self::Egp,
        Self::Pkr,
        Self::Bdt,
    ];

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
            Self::Cad => "CAD",
            Self::Aud => "AUD",
            Self::Nzd => "NZD",
            Self::Hkd => "HKD",
            Self::Sgd => "SGD",
            Self::Krw => "KRW",
            Self::Inr => "INR",
            Self::Brl => "BRL",
            Self::Mxn => "MXN",
            Self::Zar => "ZAR",
            Self::Sek => "SEK",
            Self::Nok => "NOK",
            Self::Dkk => "DKK",
            Self::Pln => "PLN",
            Self::Czk => "CZK",
            Self::Huf => "HUF",
            Self::Try => "TRY",
            Self::Ils => "ILS",
            Self::Aed => "AED",
            Self::Sar => "SAR",
            Self::Qar => "QAR",
            Self::Kwd => "KWD",
            Self::Bhd => "BHD",
            Self::Omr => "OMR",
            Self::Jod => "JOD",
            Self::Twd => "TWD",
            Self::Thb => "THB",
            Self::Myr => "MYR",
            Self::Idr => "IDR",
            Self::Php => "PHP",
            Self::Vnd => "VND",
            Self::Clp => "CLP",
            Self::Cop => "COP",
            Self::Pen => "PEN",
            Self::Ars => "ARS",
            Self::Ngn => "NGN",
            Self::Egp => "EGP",
            Self::Pkr => "PKR",
            Self::Bdt => "BDT",
        }
    }

    /// Returns the ISO 4217 3-digit numeric currency code.
    #[must_use]
    pub const fn numeric_code(&self) -> u16 {
        match self {
            Self::Usd => 840,
            Self::Eur => 978,
            Self::Gbp => 826,
            Self::Jpy => 392,
            Self::Cny => 156,
            Self::Chf => 756,
            Self::Cad => 124,
            Self::Aud => 36,
            Self::Nzd => 554,
            Self::Hkd => 344,
            Self::Sgd => 702,
            Self::Krw => 410,
            Self::Inr => 356,
            Self::Brl => 986,
            Self::Mxn => 484,
            Self::Zar => 710,
            Self::Sek => 752,
            Self::Nok => 578,
            Self::Dkk => 208,
            Self::Pln => 985,
            Self::Czk => 203,
            Self::Huf => 348,
            Self::Try => 949,
            Self::Ils => 376,
            Self::Aed => 784,
            Self::Sar => 682,
            Self::Qar => 634,
            Self::Kwd => 414,
            Self::Bhd => 48,
            Self::Omr => 512,
            Self::Jod => 400,
            Self::Twd => 901,
            Self::Thb => 764,
            Self::Myr => 458,
            Self::Idr => 360,
            Self::Php => 608,
            Self::Vnd => 704,
            Self::Clp => 152,
            Self::Cop => 170,
            Self::Pen => 604,
            Self::Ars => 32,
            Self::Ngn => 566,
            Self::Egp => 818,
            Self::Pkr => 586,
            Self::Bdt => 50,
        }
    }

    /// Returns the ISO 4217 minor-unit decimal exponent (`0`, `2`, or `3`).
    #[must_use]
    pub const fn minor_unit_exponent(&self) -> u8 {
        match self {
            Self::Jpy | Self::Krw | Self::Vnd | Self::Clp => 0,
            Self::Kwd | Self::Bhd | Self::Omr | Self::Jod => 3,
            Self::Usd
            | Self::Eur
            | Self::Gbp
            | Self::Cny
            | Self::Chf
            | Self::Cad
            | Self::Aud
            | Self::Nzd
            | Self::Hkd
            | Self::Sgd
            | Self::Inr
            | Self::Brl
            | Self::Mxn
            | Self::Zar
            | Self::Sek
            | Self::Nok
            | Self::Dkk
            | Self::Pln
            | Self::Czk
            | Self::Huf
            | Self::Try
            | Self::Ils
            | Self::Aed
            | Self::Sar
            | Self::Qar
            | Self::Twd
            | Self::Thb
            | Self::Myr
            | Self::Idr
            | Self::Php
            | Self::Cop
            | Self::Pen
            | Self::Ars
            | Self::Ngn
            | Self::Egp
            | Self::Pkr
            | Self::Bdt => 2,
        }
    }

    /// Parses an uppercase 3-letter ISO 4217 alphabetic code.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "USD" => Some(Self::Usd),
            "EUR" => Some(Self::Eur),
            "GBP" => Some(Self::Gbp),
            "JPY" => Some(Self::Jpy),
            "CNY" => Some(Self::Cny),
            "CHF" => Some(Self::Chf),
            "CAD" => Some(Self::Cad),
            "AUD" => Some(Self::Aud),
            "NZD" => Some(Self::Nzd),
            "HKD" => Some(Self::Hkd),
            "SGD" => Some(Self::Sgd),
            "KRW" => Some(Self::Krw),
            "INR" => Some(Self::Inr),
            "BRL" => Some(Self::Brl),
            "MXN" => Some(Self::Mxn),
            "ZAR" => Some(Self::Zar),
            "SEK" => Some(Self::Sek),
            "NOK" => Some(Self::Nok),
            "DKK" => Some(Self::Dkk),
            "PLN" => Some(Self::Pln),
            "CZK" => Some(Self::Czk),
            "HUF" => Some(Self::Huf),
            "TRY" => Some(Self::Try),
            "ILS" => Some(Self::Ils),
            "AED" => Some(Self::Aed),
            "SAR" => Some(Self::Sar),
            "QAR" => Some(Self::Qar),
            "KWD" => Some(Self::Kwd),
            "BHD" => Some(Self::Bhd),
            "OMR" => Some(Self::Omr),
            "JOD" => Some(Self::Jod),
            "TWD" => Some(Self::Twd),
            "THB" => Some(Self::Thb),
            "MYR" => Some(Self::Myr),
            "IDR" => Some(Self::Idr),
            "PHP" => Some(Self::Php),
            "VND" => Some(Self::Vnd),
            "CLP" => Some(Self::Clp),
            "COP" => Some(Self::Cop),
            "PEN" => Some(Self::Pen),
            "ARS" => Some(Self::Ars),
            "NGN" => Some(Self::Ngn),
            "EGP" => Some(Self::Egp),
            "PKR" => Some(Self::Pkr),
            "BDT" => Some(Self::Bdt),
            _ => None,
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

    #[test]
    fn iso_4217_45_currency_table_codes_numeric_codes_and_exponents() {
        use std::collections::BTreeSet;

        assert_eq!(CurrencyCode::ALL.len(), 45);
        let mut alpha_seen = BTreeSet::new();
        let mut numeric_seen = BTreeSet::new();
        for &cur in CurrencyCode::ALL {
            let alpha = cur.code();
            let num = cur.numeric_code();
            let exp = cur.minor_unit_exponent();
            assert_eq!(alpha.len(), 3);
            assert!(alpha.bytes().all(|b| b.is_ascii_uppercase()));
            assert!(num > 0 && num < 1000);
            assert!(matches!(exp, 0 | 2 | 3));
            assert!(alpha_seen.insert(alpha), "duplicate alpha code {alpha}");
            assert!(numeric_seen.insert(num), "duplicate numeric code {num}");
            assert_eq!(CurrencyCode::from_code(alpha), Some(cur));
        }
        assert_eq!(CurrencyCode::from_code("XXX"), None);

        // Spot-check 0-, 2-, and 3-decimal currencies and ISO 4217 numeric codes.
        assert_eq!(CurrencyCode::Usd.numeric_code(), 840);
        assert_eq!(CurrencyCode::Usd.minor_unit_exponent(), 2);
        assert_eq!(CurrencyCode::Eur.numeric_code(), 978);
        assert_eq!(CurrencyCode::Gbp.numeric_code(), 826);
        assert_eq!(CurrencyCode::Jpy.numeric_code(), 392);
        assert_eq!(CurrencyCode::Jpy.minor_unit_exponent(), 0);
        assert_eq!(CurrencyCode::Krw.numeric_code(), 410);
        assert_eq!(CurrencyCode::Krw.minor_unit_exponent(), 0);
        assert_eq!(CurrencyCode::Vnd.numeric_code(), 704);
        assert_eq!(CurrencyCode::Vnd.minor_unit_exponent(), 0);
        assert_eq!(CurrencyCode::Clp.numeric_code(), 152);
        assert_eq!(CurrencyCode::Clp.minor_unit_exponent(), 0);
        assert_eq!(CurrencyCode::Kwd.numeric_code(), 414);
        assert_eq!(CurrencyCode::Kwd.minor_unit_exponent(), 3);
        assert_eq!(CurrencyCode::Bhd.numeric_code(), 48);
        assert_eq!(CurrencyCode::Bhd.minor_unit_exponent(), 3);
        assert_eq!(CurrencyCode::Omr.numeric_code(), 512);
        assert_eq!(CurrencyCode::Omr.minor_unit_exponent(), 3);
        assert_eq!(CurrencyCode::Jod.numeric_code(), 400);
        assert_eq!(CurrencyCode::Jod.minor_unit_exponent(), 3);
    }
}
