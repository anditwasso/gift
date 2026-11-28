// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift v1.0 `Decimal<S>` Literals (`10.50d`), `Duration` SI Literals (`30s`, `5m`),
//! and Z^7 Dimensional Type Checking & Zero-Cost `i128` Erasure.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap` collections (zero `HashMap`/`HashSet`)
//!
//!   Exact fixed-point `Decimal<S>` literal parsing (`"10.50d"` -> `(1050, 2)`,
//!   `"-0.005d"` -> `(-5, 3)`) with `E-LIT-DECIMAL-INVALID` rejection
//!
//!   Exact SI `Duration` literal parsing to milliseconds (`ms`, `s`, `m`, `h`),
//!   explicitly rejecting civil-time day literals (`"1d"`) with `E-LIT-DURATION-NO-DAYS`
//!
//!   Abelian dimensional checking (`UnitDim` & full Z^7 `UnitDimZ7`) with
//!   `E-DIM-MISMATCH` on additive mismatch and `check_dim_div` for derived rates
//!   (e.g. `Usd / Sec -> Rate<Usd, Sec>`)
//!
//!   Zero-cost erasure of all `Decimal<S>`, `Duration`, and `Quantity<D>` values
//!   into unboxed `i128` arithmetic in Rust-0.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Error code for malformed `Decimal<S>` literals.
pub const ERR_LIT_DECIMAL_INVALID: &str = "E-LIT-DECIMAL-INVALID";

/// Error code rejecting civil-time day suffixes (e.g. `"1d"`) in SI `Duration` literals.
pub const ERR_LIT_DURATION_NO_DAYS: &str = "E-LIT-DURATION-NO-DAYS";

/// Error code for malformed SI `Duration` literals.
pub const ERR_LIT_DURATION_INVALID: &str = "E-LIT-DURATION-INVALID";

/// Error code for incompatible dimensional exponents in additive or equality operations.
pub const ERR_DIM_MISMATCH: &str = "E-DIM-MISMATCH";

/// Canonical error code for mismatched unit suffixes in additive, subtractive, remainder, or comparison operations.
pub const ERR_NUM_UNIT_MISMATCH: &str = "E-NUM-UNIT-MISMATCH";

/// Error code for mismatched `Decimal<S>` scales in unaligned additive operations.
pub const ERR_DECIMAL_SCALE_MISMATCH: &str = "E-DECIMAL-SCALE-MISMATCH";

/// Error code for referencing an undeclared variable in the dimensional environment.
pub const ERR_DIM_UNBOUND_VAR: &str = "E-DIM-UNBOUND-VAR";

/// Milliseconds per SI second.
pub const MS_PER_SEC: i128 = 1_000;
/// Milliseconds per SI minute (60s).
pub const MS_PER_MIN: i128 = 60_000;
/// Milliseconds per SI hour (3600s).
pub const MS_PER_HOUR: i128 = 3_600_000;

/// Core 4-axis dimensional vector for Gift v1.0 quantities (currency, time, length, data).
///
/// Forms an abelian group under multiplication (componentwise addition) and
/// division (componentwise subtraction), and embeds losslessly into the full
/// 7-axis [`UnitDimZ7`] lattice.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct UnitDim {
    pub currency: i8,
    pub sec: i8,
    pub meter: i8,
    pub bytes: i8,
}

impl UnitDim {
    /// Dimensionless scalar (`[0, 0, 0, 0]`).
    pub const DIMENSIONLESS: Self = Self {
        currency: 0,
        sec: 0,
        meter: 0,
        bytes: 0,
    };

    /// Currency base unit (`Usd` / `Currency^1`).
    pub const USD: Self = Self {
        currency: 1,
        sec: 0,
        meter: 0,
        bytes: 0,
    };

    /// SI time base unit (`Sec^1`).
    pub const SEC: Self = Self {
        currency: 0,
        sec: 1,
        meter: 0,
        bytes: 0,
    };

    /// SI length base unit (`Meter^1`).
    pub const METER: Self = Self {
        currency: 0,
        sec: 0,
        meter: 1,
        bytes: 0,
    };

    /// Information base unit (`Bytes^1`).
    pub const BYTES: Self = Self {
        currency: 0,
        sec: 0,
        meter: 0,
        bytes: 1,
    };

    /// Construct a custom `UnitDim`.
    pub const fn new(currency: i8, sec: i8, meter: i8, bytes: i8) -> Self {
        Self {
            currency,
            sec,
            meter,
            bytes,
        }
    }

    /// Returns `true` when all dimensional exponents are zero.
    pub const fn is_dimensionless(self) -> bool {
        self.currency == 0 && self.sec == 0 && self.meter == 0 && self.bytes == 0
    }

    /// Embed this 4-axis dimension into the full Z^7 dimensional vector.
    pub const fn to_z7(self) -> UnitDimZ7 {
        UnitDimZ7 {
            currency: self.currency,
            sec: self.sec,
            meter: self.meter,
            bytes: self.bytes,
            kg: 0,
            kelvin: 0,
            count: 0,
        }
    }

    /// Componentwise product (`a * b`).
    pub const fn mul(self, rhs: Self) -> Self {
        check_dim_mul(self, rhs)
    }

    /// Componentwise quotient (`a / b`, e.g. `Usd / Sec -> Rate<Usd, Sec>`).
    pub const fn div(self, rhs: Self) -> Self {
        check_dim_div(self, rhs)
    }
}

impl fmt::Display for UnitDim {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_dimensionless() {
            return write!(f, "1");
        }
        if *self == Self::USD {
            return write!(f, "Usd");
        }
        if *self == Self::SEC {
            return write!(f, "Sec");
        }
        if *self == Self::METER {
            return write!(f, "Meter");
        }
        if *self == Self::BYTES {
            return write!(f, "Bytes");
        }
        if self.currency == 1 && self.sec == -1 && self.meter == 0 && self.bytes == 0 {
            return write!(f, "Rate<Usd, Sec>");
        }
        if self.bytes == 1 && self.sec == -1 && self.currency == 0 && self.meter == 0 {
            return write!(f, "Rate<Bytes, Sec>");
        }
        if self.meter == 1 && self.sec == -1 && self.currency == 0 && self.bytes == 0 {
            return write!(f, "Rate<Meter, Sec>");
        }

        let axes = [
            ("Usd", self.currency),
            ("Sec", self.sec),
            ("Meter", self.meter),
            ("Bytes", self.bytes),
        ];
        let mut first = true;
        for (name, exp) in axes {
            if exp == 0 {
                continue;
            }
            if !first {
                write!(f, "*")?;
            }
            first = false;
            if exp == 1 {
                write!(f, "{name}")?;
            } else {
                write!(f, "{name}^{exp}")?;
            }
        }
        Ok(())
    }
}

/// Full Z^7 dimensional exponent vector for Gift v1.0 static dimensional analysis.
///
/// Axes: `(currency, sec, meter, bytes, kg, kelvin, count)`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct UnitDimZ7 {
    pub currency: i8,
    pub sec: i8,
    pub meter: i8,
    pub bytes: i8,
    pub kg: i8,
    pub kelvin: i8,
    pub count: i8,
}

impl UnitDimZ7 {
    /// Dimensionless Z^7 zero vector.
    pub const ZERO: Self = Self {
        currency: 0,
        sec: 0,
        meter: 0,
        bytes: 0,
        kg: 0,
        kelvin: 0,
        count: 0,
    };

    /// Additive compatibility check in Z^7.
    pub fn check_add(self, other: Self) -> Result<Self, String> {
        if self == other {
            Ok(self)
        } else {
            Err(format!(
                "{ERR_DIM_MISMATCH}: cannot add Z^7 dimensions {:?} and {:?}",
                self.as_array(),
                other.as_array()
            ))
        }
    }

    /// Multiplicative product in Z^7 (exponent addition).
    pub const fn mul(self, rhs: Self) -> Self {
        Self {
            currency: self.currency.saturating_add(rhs.currency),
            sec: self.sec.saturating_add(rhs.sec),
            meter: self.meter.saturating_add(rhs.meter),
            bytes: self.bytes.saturating_add(rhs.bytes),
            kg: self.kg.saturating_add(rhs.kg),
            kelvin: self.kelvin.saturating_add(rhs.kelvin),
            count: self.count.saturating_add(rhs.count),
        }
    }

    /// Quotient in Z^7 (exponent subtraction).
    pub const fn div(self, rhs: Self) -> Self {
        Self {
            currency: self.currency.saturating_sub(rhs.currency),
            sec: self.sec.saturating_sub(rhs.sec),
            meter: self.meter.saturating_sub(rhs.meter),
            bytes: self.bytes.saturating_sub(rhs.bytes),
            kg: self.kg.saturating_sub(rhs.kg),
            kelvin: self.kelvin.saturating_sub(rhs.kelvin),
            count: self.count.saturating_sub(rhs.count),
        }
    }

    /// Return the 7-tuple exponent array `[currency, sec, meter, bytes, kg, kelvin, count]`.
    pub const fn as_array(self) -> [i8; 7] {
        [
            self.currency,
            self.sec,
            self.meter,
            self.bytes,
            self.kg,
            self.kelvin,
            self.count,
        ]
    }
}

impl From<UnitDim> for UnitDimZ7 {
    fn from(dim: UnitDim) -> Self {
        dim.to_z7()
    }
}

/// Parse a Gift v1.0 `Decimal<S>` literal into `(unscaled_mantissa: i128, scale: u8)`.
///
/// Examples:
///
///   `"10.50d"` -> `Ok((1050, 2))`
///
///   `"-0.005d"` -> `Ok((-5, 3))`
///
///   `"42d"` -> `Ok((42, 0))`
///
///   `"1_000.25d"` -> `Ok((100_025, 2))`
///
/// Rejects malformed literals (missing `'d'` suffix, multiple dots, missing digits
/// around `'.'`, non-digits, or `i128`/scale overflow) with `E-LIT-DECIMAL-INVALID`.
pub fn parse_decimal_literal(lit: &str) -> Result<(i128, u8), String> {
    let body = lit.strip_suffix('d').ok_or_else(|| {
        format!("{ERR_LIT_DECIMAL_INVALID}: decimal literal `{lit}` must end with `d`")
    })?;

    if body.is_empty() {
        return Err(format!(
            "{ERR_LIT_DECIMAL_INVALID}: empty decimal literal `{lit}`"
        ));
    }

    let (is_neg, unsigned) = if let Some(rest) = body.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = body.strip_prefix('+') {
        (false, rest)
    } else {
        (false, body)
    };

    if unsigned.is_empty() {
        return Err(format!(
            "{ERR_LIT_DECIMAL_INVALID}: missing digits in decimal literal `{lit}`"
        ));
    }

    let mut parts = unsigned.split('.');
    let int_part = parts.next().unwrap_or("");
    let frac_part = parts.next();

    if parts.next().is_some() {
        return Err(format!(
            "{ERR_LIT_DECIMAL_INVALID}: multiple decimal points in `{lit}`"
        ));
    }

    if !is_valid_digit_segment(int_part) {
        return Err(format!(
            "{ERR_LIT_DECIMAL_INVALID}: invalid integer part in `{lit}`"
        ));
    }

    if let Some(frac) = frac_part
        && !is_valid_digit_segment(frac)
    {
        return Err(format!(
            "{ERR_LIT_DECIMAL_INVALID}: invalid fractional part in `{lit}`"
        ));
    }

    let mut mantissa: i128 = 0;
    for byte in int_part.bytes() {
        if byte == b'_' {
            continue;
        }
        let digit = i128::from(byte - b'0');
        mantissa = accumulate_decimal_digit(mantissa, digit, is_neg, lit)?;
    }

    let mut scale: usize = 0;
    if let Some(frac) = frac_part {
        for byte in frac.bytes() {
            if byte == b'_' {
                continue;
            }
            let digit = i128::from(byte - b'0');
            mantissa = accumulate_decimal_digit(mantissa, digit, is_neg, lit)?;
            scale += 1;
        }
    }

    let scale_u8 = u8::try_from(scale).map_err(|_| {
        format!("{ERR_LIT_DECIMAL_INVALID}: decimal scale {scale} exceeds u8::MAX in `{lit}`")
    })?;

    Ok((mantissa, scale_u8))
}

/// Validate a non-empty ASCII decimal digit segment allowing internal `_` separators.
fn is_valid_digit_segment(seg: &str) -> bool {
    let bytes = seg.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    if bytes[0] == b'_' || bytes[bytes.len() - 1] == b'_' {
        return false;
    }
    let mut prev_underscore = false;
    for &b in bytes {
        if b == b'_' {
            if prev_underscore {
                return false;
            }
            prev_underscore = true;
        } else if b.is_ascii_digit() {
            prev_underscore = false;
        } else {
            return false;
        }
    }
    true
}

/// Checked base-10 digit accumulation preserving `i128::MIN` without overflow.
fn accumulate_decimal_digit(
    acc: i128,
    digit: i128,
    is_neg: bool,
    lit: &str,
) -> Result<i128, String> {
    let shifted = acc
        .checked_mul(10)
        .ok_or_else(|| format!("{ERR_LIT_DECIMAL_INVALID}: mantissa overflows i128 in `{lit}`"))?;
    if is_neg {
        shifted.checked_sub(digit).ok_or_else(|| {
            format!("{ERR_LIT_DECIMAL_INVALID}: mantissa underflows i128 in `{lit}`")
        })
    } else {
        shifted
            .checked_add(digit)
            .ok_or_else(|| format!("{ERR_LIT_DECIMAL_INVALID}: mantissa overflows i128 in `{lit}`"))
    }
}

/// Parse a Gift v1.0 SI `Duration` literal into unboxed milliseconds (`i128`).
///
/// Supported SI units:
///
///   `ms` -> milliseconds (`x * 1`)
///
///   `s`  -> seconds (`x * 1_000`)
///
///   `m`  -> minutes (`x * 60_000`)
///
///   `h`  -> hours (`x * 3_600_000`)
///
/// Gift Civil-Time Law:
///
///   Explicitly rejects day literals such as `"1d"` (as well as `"day"` / `"days"`)
///   with `E-LIT-DURATION-NO-DAYS`, because a calendar day is not a fixed SI
///   duration under DST and leap-second rules.
pub fn parse_duration_literal(lit: &str) -> Result<i128, String> {
    if lit.is_empty() {
        return Err(format!(
            "{ERR_LIT_DURATION_INVALID}: empty duration literal"
        ));
    }

    let (is_neg, unsigned) = if let Some(rest) = lit.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = lit.strip_prefix('+') {
        (false, rest)
    } else {
        (false, lit)
    };

    let split_idx = unsigned
        .find(|c: char| !c.is_ascii_digit() && c != '_')
        .ok_or_else(|| format!("{ERR_LIT_DURATION_INVALID}: missing SI unit suffix in `{lit}`"))?;

    let (num_str, unit) = unsigned.split_at(split_idx);

    if !is_valid_digit_segment(num_str) {
        return Err(format!(
            "{ERR_LIT_DURATION_INVALID}: invalid numeric magnitude in `{lit}`"
        ));
    }

    let multiplier: i128 = match unit {
        "ms" => 1,
        "s" => MS_PER_SEC,
        "m" => MS_PER_MIN,
        "h" => MS_PER_HOUR,
        "d" | "day" | "days" => {
            return Err(format!(
                "{ERR_LIT_DURATION_NO_DAYS}: civil-time day literal `{lit}` is forbidden in SI Duration; use explicit hours (`24h`) or a civil-time calendar API"
            ));
        }
        _ => {
            return Err(format!(
                "{ERR_LIT_DURATION_INVALID}: unsupported duration unit `{unit}` in `{lit}`"
            ));
        }
    };

    let mut magnitude: i128 = 0;
    for byte in num_str.bytes() {
        if byte == b'_' {
            continue;
        }
        let digit = i128::from(byte - b'0');
        let shifted = magnitude.checked_mul(10).ok_or_else(|| {
            format!("{ERR_LIT_DURATION_INVALID}: duration magnitude overflows i128 in `{lit}`")
        })?;
        magnitude = if is_neg {
            shifted.checked_sub(digit).ok_or_else(|| {
                format!("{ERR_LIT_DURATION_INVALID}: duration magnitude underflows i128 in `{lit}`")
            })?
        } else {
            shifted.checked_add(digit).ok_or_else(|| {
                format!("{ERR_LIT_DURATION_INVALID}: duration magnitude overflows i128 in `{lit}`")
            })?
        };
    }

    magnitude.checked_mul(multiplier).ok_or_else(|| {
        format!("{ERR_LIT_DURATION_INVALID}: duration in milliseconds overflows i128 in `{lit}`")
    })
}

/// Check dimensional compatibility for additive operations (`a + b` or `a - b`).
///
/// Succeeds with `Ok(a)` iff `a == b`; otherwise returns `Err` prefixed with
/// `E-DIM-MISMATCH`.
pub fn check_dim_add(a: UnitDim, b: UnitDim) -> Result<UnitDim, String> {
    if a == b {
        Ok(a)
    } else {
        Err(format!(
            "{ERR_DIM_MISMATCH}: incompatible dimensions `{a}` and `{b}`"
        ))
    }
}

/// Compute the product dimension (`a * b`) by componentwise exponent addition.
pub const fn check_dim_mul(a: UnitDim, b: UnitDim) -> UnitDim {
    UnitDim {
        currency: a.currency.saturating_add(b.currency),
        sec: a.sec.saturating_add(b.sec),
        meter: a.meter.saturating_add(b.meter),
        bytes: a.bytes.saturating_add(b.bytes),
    }
}

/// Compute the quotient dimension (`a / b`) by componentwise exponent subtraction
/// (e.g. `UnitDim::USD / UnitDim::SEC -> Rate<Usd, Sec>`).
pub const fn check_dim_div(a: UnitDim, b: UnitDim) -> UnitDim {
    UnitDim {
        currency: a.currency.saturating_sub(b.currency),
        sec: a.sec.saturating_sub(b.sec),
        meter: a.meter.saturating_sub(b.meter),
        bytes: a.bytes.saturating_sub(b.bytes),
    }
}

/// Static quantity type combining a dimensional vector and fixed-point decimal scale.
///
/// Erases completely to unboxed `i128` at Rust-0 lowering time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct QuantityType {
    pub dim: UnitDim,
    pub scale: u8,
}

impl QuantityType {
    /// Construct a `QuantityType` with explicit dimension and decimal scale.
    pub const fn new(dim: UnitDim, scale: u8) -> Self {
        Self { dim, scale }
    }

    /// Construct an unscaled (`scale = 0`) SI `Duration` type (`Sec^1`).
    pub const fn duration_ms() -> Self {
        Self {
            dim: UnitDim::SEC,
            scale: 0,
        }
    }

    /// Construct a `Decimal<S>` currency quantity (`Usd^1`).
    pub const fn currency(scale: u8) -> Self {
        Self {
            dim: UnitDim::USD,
            scale,
        }
    }
}

/// Surface Gift v1.0 quantity expression prior to dimensional erasure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceQtyExpr {
    /// Fixed-point `Decimal<S>` literal (e.g. `"10.50d"`) tagged with its unit dimension.
    DecimalLit { lit: String, dim: UnitDim },
    /// SI `Duration` literal (e.g. `"30s"`, `"5m"`) lowered to milliseconds (`UnitDim::SEC`).
    DurationLit { lit: String },
    /// Bound variable reference resolved from the deterministic `BTreeMap` environment.
    Var(String),
    /// Dimension-checked addition (`lhs + rhs`).
    Add(Box<SurfaceQtyExpr>, Box<SurfaceQtyExpr>),
    /// Dimension-checked subtraction (`lhs - rhs`).
    Sub(Box<SurfaceQtyExpr>, Box<SurfaceQtyExpr>),
    /// Dimensional multiplication (`lhs * rhs`).
    Mul(Box<SurfaceQtyExpr>, Box<SurfaceQtyExpr>),
    /// Dimensional division (`lhs / rhs`, e.g. `Usd / Sec -> Rate<Usd, Sec>`).
    Div(Box<SurfaceQtyExpr>, Box<SurfaceQtyExpr>),
}

/// Erased Rust-0 expression operating strictly on unboxed `i128` values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErasedI128Expr {
    Lit(i128),
    Var(String),
    CheckedAdd(Box<ErasedI128Expr>, Box<ErasedI128Expr>),
    CheckedSub(Box<ErasedI128Expr>, Box<ErasedI128Expr>),
    CheckedMul(Box<ErasedI128Expr>, Box<ErasedI128Expr>),
    CheckedDiv(Box<ErasedI128Expr>, Box<ErasedI128Expr>),
}

impl ErasedI128Expr {
    /// Render the erased expression as zero-cost Rust-0 `i128` source code.
    pub fn emit_rust0(&self) -> String {
        match self {
            Self::Lit(v) => format!("{v}_i128"),
            Self::Var(name) => name.clone(),
            Self::CheckedAdd(a, b) => {
                format!("({}).checked_add({})", a.emit_rust0(), b.emit_rust0())
            }
            Self::CheckedSub(a, b) => {
                format!("({}).checked_sub({})", a.emit_rust0(), b.emit_rust0())
            }
            Self::CheckedMul(a, b) => {
                format!("({}).checked_mul({})", a.emit_rust0(), b.emit_rust0())
            }
            Self::CheckedDiv(a, b) => {
                format!("({}).checked_div({})", a.emit_rust0(), b.emit_rust0())
            }
        }
    }
}

/// Result of dimensional type-checking and zero-cost `i128` erasure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoweredQuantity {
    pub qty_type: QuantityType,
    pub erased_expr: ErasedI128Expr,
    pub rust0_type: String,
    pub rust0_code: String,
}

/// Deterministic dimensional type-checker and zero-cost `i128` lowering context.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DimLoweringEnv {
    /// Bound variables mapped deterministically via `BTreeMap` to their `QuantityType`.
    pub bindings: BTreeMap<String, QuantityType>,
}

impl DimLoweringEnv {
    /// Create an empty lowering environment.
    pub fn new() -> Self {
        Self {
            bindings: BTreeMap::new(),
        }
    }

    /// Bind a variable to a static `QuantityType`.
    pub fn bind(&mut self, name: impl Into<String>, qty_type: QuantityType) {
        self.bindings.insert(name.into(), qty_type);
    }

    /// Type-check a surface quantity expression and erase it to unboxed Rust-0 `i128`.
    pub fn lower_expr(&self, expr: &SurfaceQtyExpr) -> Result<LoweredQuantity, String> {
        let (qty_type, erased_expr) = self.check_and_erase(expr)?;
        let rust0_code = erased_expr.emit_rust0();
        Ok(LoweredQuantity {
            qty_type,
            erased_expr,
            rust0_type: "i128".to_string(),
            rust0_code,
        })
    }

    fn check_and_erase(
        &self,
        expr: &SurfaceQtyExpr,
    ) -> Result<(QuantityType, ErasedI128Expr), String> {
        match expr {
            SurfaceQtyExpr::DecimalLit { lit, dim } => {
                let (mantissa, scale) = parse_decimal_literal(lit)?;
                Ok((
                    QuantityType::new(*dim, scale),
                    ErasedI128Expr::Lit(mantissa),
                ))
            }
            SurfaceQtyExpr::DurationLit { lit } => {
                let ms = parse_duration_literal(lit)?;
                Ok((QuantityType::duration_ms(), ErasedI128Expr::Lit(ms)))
            }
            SurfaceQtyExpr::Var(name) => {
                let qty = self.bindings.get(name).copied().ok_or_else(|| {
                    format!("{ERR_DIM_UNBOUND_VAR}: unbound quantity variable `{name}`")
                })?;
                Ok((qty, ErasedI128Expr::Var(name.clone())))
            }
            SurfaceQtyExpr::Add(lhs, rhs) => {
                let (lt, le) = self.check_and_erase(lhs)?;
                let (rt, re) = self.check_and_erase(rhs)?;
                let dim = check_dim_add(lt.dim, rt.dim)?;
                if lt.scale != rt.scale {
                    return Err(format!(
                        "{ERR_DECIMAL_SCALE_MISMATCH}: cannot add Decimal<{}> and Decimal<{}> without explicit rescaling",
                        lt.scale, rt.scale
                    ));
                }
                Ok((
                    QuantityType::new(dim, lt.scale),
                    ErasedI128Expr::CheckedAdd(Box::new(le), Box::new(re)),
                ))
            }
            SurfaceQtyExpr::Sub(lhs, rhs) => {
                let (lt, le) = self.check_and_erase(lhs)?;
                let (rt, re) = self.check_and_erase(rhs)?;
                let dim = check_dim_add(lt.dim, rt.dim)?;
                if lt.scale != rt.scale {
                    return Err(format!(
                        "{ERR_DECIMAL_SCALE_MISMATCH}: cannot subtract Decimal<{}> and Decimal<{}> without explicit rescaling",
                        lt.scale, rt.scale
                    ));
                }
                Ok((
                    QuantityType::new(dim, lt.scale),
                    ErasedI128Expr::CheckedSub(Box::new(le), Box::new(re)),
                ))
            }
            SurfaceQtyExpr::Mul(lhs, rhs) => {
                let (lt, le) = self.check_and_erase(lhs)?;
                let (rt, re) = self.check_and_erase(rhs)?;
                let dim = check_dim_mul(lt.dim, rt.dim);
                let scale = lt.scale.saturating_add(rt.scale);
                Ok((
                    QuantityType::new(dim, scale),
                    ErasedI128Expr::CheckedMul(Box::new(le), Box::new(re)),
                ))
            }
            SurfaceQtyExpr::Div(lhs, rhs) => {
                let (lt, le) = self.check_and_erase(lhs)?;
                let (rt, re) = self.check_and_erase(rhs)?;
                let dim = check_dim_div(lt.dim, rt.dim);
                let scale = lt.scale.saturating_sub(rt.scale);
                Ok((
                    QuantityType::new(dim, scale),
                    ErasedI128Expr::CheckedDiv(Box::new(le), Box::new(re)),
                ))
            }
        }
    }

    /// Emit deterministic Rust-0 `let` bindings showing that every typed quantity
    /// erases to unboxed `i128`.
    pub fn emit_rust0_env_signatures(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for name in self.bindings.keys() {
            out.insert(name.clone(), "i128".to_string());
        }
        out
    }
}

/// Parsed unit-suffixed integer or fixed-point decimal literal (GAP-01).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedUnitLiteral {
    pub mantissa: i128,
    pub scale: u8,
    pub unit: String,
    pub dim: UnitDim,
}

/// Maps a unit suffix name to its canonical 4-axis `UnitDim` vector.
pub fn unit_dim_for_suffix(unit: &str) -> UnitDim {
    match unit {
        "USD" | "EUR" | "GBP" | "JPY" | "CNY" | "SGD" | "CHF" | "AUD" | "CAD" | "usd" | "eur"
        | "gbp" | "jpy" | "cny" | "sgd" => UnitDim::USD,
        "ns" | "us" | "ms" | "s" | "m" | "min" | "h" => UnitDim::SEC,
        "meter" | "meters" | "km" | "cm" | "mm" => UnitDim::METER,
        "B" | "KB" | "MB" | "GB" | "Bytes" => UnitDim::BYTES,
        _ => UnitDim::DIMENSIONLESS,
    }
}

/// Parse a unit-suffixed integer or decimal literal (e.g. `"100USD"`, `"10.50USD"`, `"10.50d"`,
/// `"2000bps"`, `"45Bps"`, `"500ms"`).
pub fn parse_unit_literal(raw: &str) -> Result<ParsedUnitLiteral, String> {
    if raw.is_empty() {
        return Err(format!(
            "{ERR_LIT_DECIMAL_INVALID}: empty unit literal"
        ));
    }

    let (is_neg, unsigned) = if let Some(rest) = raw.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = raw.strip_prefix('+') {
        (false, rest)
    } else {
        (false, raw)
    };

    let split_idx = unsigned
        .find(|c: char| !c.is_ascii_digit() && c != '_' && c != '.')
        .ok_or_else(|| {
            format!("{ERR_LIT_DECIMAL_INVALID}: missing unit suffix in `{raw}`")
        })?;

    let (num_part, unit_part) = unsigned.split_at(split_idx);
    if unit_part.is_empty()
        || !unit_part
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic())
        || !unit_part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(format!(
            "{ERR_LIT_DECIMAL_INVALID}: invalid unit suffix `{unit_part}` in `{raw}`"
        ));
    }

    let mut parts = num_part.split('.');
    let int_part = parts.next().unwrap_or("");
    let frac_part = parts.next();
    if parts.next().is_some() {
        return Err(format!(
            "{ERR_LIT_DECIMAL_INVALID}: multiple decimal points in `{raw}`"
        ));
    }
    if !is_valid_digit_segment(int_part) {
        return Err(format!(
            "{ERR_LIT_DECIMAL_INVALID}: invalid integer part in `{raw}`"
        ));
    }
    if let Some(frac) = frac_part
        && !is_valid_digit_segment(frac)
    {
        return Err(format!(
            "{ERR_LIT_DECIMAL_INVALID}: invalid fractional part in `{raw}`"
        ));
    }

    let mut mantissa: i128 = 0;
    for byte in int_part.bytes() {
        if byte == b'_' {
            continue;
        }
        let digit = i128::from(byte - b'0');
        mantissa = accumulate_decimal_digit(mantissa, digit, is_neg, raw)?;
    }

    let mut scale: usize = 0;
    if let Some(frac) = frac_part {
        for byte in frac.bytes() {
            if byte == b'_' {
                continue;
            }
            let digit = i128::from(byte - b'0');
            mantissa = accumulate_decimal_digit(mantissa, digit, is_neg, raw)?;
            scale += 1;
        }
    }

    let scale_u8 = u8::try_from(scale).map_err(|_| {
        format!("{ERR_LIT_DECIMAL_INVALID}: decimal scale {scale} exceeds u8::MAX in `{raw}`")
    })?;

    Ok(ParsedUnitLiteral {
        mantissa,
        scale: scale_u8,
        unit: unit_part.to_string(),
        dim: unit_dim_for_suffix(unit_part),
    })
}

/// Checked power of 10 in `i128` (`10^exp`), returning `None` on overflow.
pub fn checked_pow10_i128(exp: u8) -> Option<i128> {
    10_i128.checked_pow(u32::from(exp))
}

/// Aligns two fixed-point `(mantissa, scale)` operands to their common maximum scale using
/// checked `i128` multiplication.
pub fn align_scales_i128(
    lhs_mantissa: i128,
    lhs_scale: u8,
    rhs_mantissa: i128,
    rhs_scale: u8,
) -> Result<(i128, i128, u8), String> {
    if lhs_scale == rhs_scale {
        return Ok((lhs_mantissa, rhs_mantissa, lhs_scale));
    }
    if lhs_scale < rhs_scale {
        let diff = rhs_scale - lhs_scale;
        let factor = checked_pow10_i128(diff).ok_or_else(|| {
            format!("E-VM-OVERFLOW: decimal scale alignment 10^{diff} overflows i128")
        })?;
        let scaled_lhs = lhs_mantissa.checked_mul(factor).ok_or_else(|| {
            format!("E-VM-OVERFLOW: decimal scale alignment overflows i128")
        })?;
        Ok((scaled_lhs, rhs_mantissa, rhs_scale))
    } else {
        let diff = lhs_scale - rhs_scale;
        let factor = checked_pow10_i128(diff).ok_or_else(|| {
            format!("E-VM-OVERFLOW: decimal scale alignment 10^{diff} overflows i128")
        })?;
        let scaled_rhs = rhs_mantissa.checked_mul(factor).ok_or_else(|| {
            format!("E-VM-OVERFLOW: decimal scale alignment overflows i128")
        })?;
        Ok((lhs_mantissa, scaled_rhs, lhs_scale))
    }
}

/// Enforces unit equality for additive, subtractive, remainder, and comparison operations,
/// emitting `"E-NUM-UNIT-MISMATCH"` on incompatible units.
pub fn check_same_unit(lhs_unit: &str, rhs_unit: &str) -> Result<(), String> {
    if lhs_unit == rhs_unit {
        Ok(())
    } else {
        Err(format!(
            "E-NUM-UNIT-MISMATCH: incompatible units `{lhs_unit}` and `{rhs_unit}`"
        ))
    }
}

fn is_dimensionless_unit(unit: &str) -> bool {
    unit.is_empty() || unit == "d"
}

/// Computes the combined unit tag for multiplication (`lhs_unit * rhs_unit`).
pub fn combine_units_mul(lhs_unit: &str, rhs_unit: &str) -> String {
    if is_dimensionless_unit(lhs_unit) {
        rhs_unit.to_string()
    } else if is_dimensionless_unit(rhs_unit) {
        lhs_unit.to_string()
    } else {
        format!("{lhs_unit}*{rhs_unit}")
    }
}

/// Computes the quotient unit tag for division (`lhs_unit / rhs_unit`), canceling matching
/// right-hand factors (e.g. `(USD*Bps) / Bps -> USD`, `USD / USD -> d`).
pub fn combine_units_div(lhs_unit: &str, rhs_unit: &str) -> String {
    if is_dimensionless_unit(rhs_unit) {
        lhs_unit.to_string()
    } else if lhs_unit == rhs_unit {
        "d".to_string()
    } else if let Some(prefix) = lhs_unit
        .strip_suffix(rhs_unit)
        .and_then(|s| s.strip_suffix('*'))
    {
        prefix.to_string()
    } else if let Some(suffix) = lhs_unit
        .strip_prefix(rhs_unit)
        .and_then(|s| s.strip_prefix('*'))
    {
        suffix.to_string()
    } else if is_dimensionless_unit(lhs_unit) {
        format!("1/{rhs_unit}")
    } else {
        format!("{lhs_unit}/{rhs_unit}")
    }
}

/// Scale-aligned checked `i128` addition with strict same-unit enforcement (`E-NUM-UNIT-MISMATCH`).
pub fn checked_unit_add(
    lhs: (i128, u8, &str),
    rhs: (i128, u8, &str),
) -> Result<(i128, u8, String), String> {
    check_same_unit(lhs.2, rhs.2)?;
    let (al, ar, scale) = align_scales_i128(lhs.0, lhs.1, rhs.0, rhs.1)?;
    let sum = al
        .checked_add(ar)
        .ok_or_else(|| "E-VM-OVERFLOW: checked decimal addition overflow".to_string())?;
    Ok((sum, scale, lhs.2.to_string()))
}

/// Scale-aligned checked `i128` subtraction with strict same-unit enforcement (`E-NUM-UNIT-MISMATCH`).
pub fn checked_unit_sub(
    lhs: (i128, u8, &str),
    rhs: (i128, u8, &str),
) -> Result<(i128, u8, String), String> {
    check_same_unit(lhs.2, rhs.2)?;
    let (al, ar, scale) = align_scales_i128(lhs.0, lhs.1, rhs.0, rhs.1)?;
    let diff = al
        .checked_sub(ar)
        .ok_or_else(|| "E-VM-OVERFLOW: checked decimal subtraction overflow".to_string())?;
    Ok((diff, scale, lhs.2.to_string()))
}

/// Scale-aligned comparison with strict same-unit enforcement (`E-NUM-UNIT-MISMATCH`).
pub fn checked_unit_cmp(
    lhs: (i128, u8, &str),
    rhs: (i128, u8, &str),
) -> Result<std::cmp::Ordering, String> {
    check_same_unit(lhs.2, rhs.2)?;
    let (al, ar, _) = align_scales_i128(lhs.0, lhs.1, rhs.0, rhs.1)?;
    Ok(al.cmp(&ar))
}

/// Checked `i128` multiplication of unit-annotated decimals.
pub fn checked_unit_mul(
    lhs: (i128, u8, &str),
    rhs: (i128, u8, &str),
) -> Result<(i128, u8, String), String> {
    let prod = lhs
        .0
        .checked_mul(rhs.0)
        .ok_or_else(|| "E-VM-OVERFLOW: checked decimal multiplication overflow".to_string())?;
    let scale = lhs
        .1
        .checked_add(rhs.1)
        .ok_or_else(|| "E-VM-OVERFLOW: decimal scale overflow in multiplication".to_string())?;
    Ok((prod, scale, combine_units_mul(lhs.2, rhs.2)))
}

/// Checked `i128` division of unit-annotated decimals with unit cancellation.
pub fn checked_unit_div(
    lhs: (i128, u8, &str),
    rhs: (i128, u8, &str),
) -> Result<(i128, u8, String), String> {
    if rhs.0 == 0 {
        return Err("E-VM-DIV-BY-ZERO: decimal division by zero".to_string());
    }
    let (al, ar, result_scale) = if lhs.1 < rhs.1 {
        let diff = rhs.1 - lhs.1;
        let factor = checked_pow10_i128(diff).ok_or_else(|| {
            format!("E-VM-OVERFLOW: decimal division scale alignment 10^{diff} overflows i128")
        })?;
        let scaled = lhs
            .0
            .checked_mul(factor)
            .ok_or_else(|| "E-VM-OVERFLOW: decimal division numerator overflow".to_string())?;
        (scaled, rhs.0, 0)
    } else {
        (lhs.0, rhs.0, lhs.1 - rhs.1)
    };
    let quot = al
        .checked_div(ar)
        .ok_or_else(|| "E-VM-OVERFLOW: checked decimal division overflow".to_string())?;
    Ok((quot, result_scale, combine_units_div(lhs.2, rhs.2)))
}

/// Scale-aligned checked `i128` remainder with strict same-unit enforcement (`E-NUM-UNIT-MISMATCH`).
pub fn checked_unit_rem(
    lhs: (i128, u8, &str),
    rhs: (i128, u8, &str),
) -> Result<(i128, u8, String), String> {
    check_same_unit(lhs.2, rhs.2)?;
    let (al, ar, scale) = align_scales_i128(lhs.0, lhs.1, rhs.0, rhs.1)?;
    if ar == 0 {
        return Err("E-VM-DIV-BY-ZERO: decimal remainder by zero".to_string());
    }
    let rem = al
        .checked_rem(ar)
        .ok_or_else(|| "E-VM-OVERFLOW: checked decimal remainder overflow".to_string())?;
    Ok((rem, scale, lhs.2.to_string()))
}

/// Formats a fixed-point `(mantissa, scale, unit)` value canonically (e.g. `(1050, 2, "USD")` -> `"10.50USD"`).
pub fn format_decimal_value(mantissa: i128, scale: u8, unit: &str) -> String {
    if scale == 0 {
        return format!("{mantissa}{unit}");
    }
    let sign = if mantissa < 0 { "-" } else { "" };
    let abs_str = mantissa.unsigned_abs().to_string();
    let scale_usize = usize::from(scale);
    if abs_str.len() <= scale_usize {
        let zeros = "0".repeat(scale_usize - abs_str.len());
        format!("{sign}0.{zeros}{abs_str}{unit}")
    } else {
        let split = abs_str.len() - scale_usize;
        format!("{sign}{}.{}{unit}", &abs_str[..split], &abs_str[split..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_decimal_literals() {
        assert_eq!(parse_decimal_literal("10.50d"), Ok((1050, 2)));
        assert_eq!(parse_decimal_literal("-0.005d"), Ok((-5, 3)));
        assert_eq!(parse_decimal_literal("42d"), Ok((42, 0)));
        assert_eq!(parse_decimal_literal("-0.00d"), Ok((0, 2)));
        assert_eq!(parse_decimal_literal("+1_000.25d"), Ok((100_025, 2)));
    }

    #[test]
    fn rejects_malformed_decimal_literals() {
        for bad in [
            "10.50", "d", "-d", ".5d", "5.d", "1.2.3d", "1e5d", "1__0d", "",
        ] {
            let err = parse_decimal_literal(bad).unwrap_err();
            assert!(
                err.contains(ERR_LIT_DECIMAL_INVALID),
                "expected {ERR_LIT_DECIMAL_INVALID} for `{bad}`, got `{err}`"
            );
        }
    }

    #[test]
    fn parses_valid_si_duration_literals() {
        assert_eq!(parse_duration_literal("500ms"), Ok(500));
        assert_eq!(parse_duration_literal("30s"), Ok(30_000));
        assert_eq!(parse_duration_literal("5m"), Ok(300_000));
        assert_eq!(parse_duration_literal("2h"), Ok(7_200_000));
        assert_eq!(parse_duration_literal("1_000ms"), Ok(1_000));
    }

    #[test]
    fn rejects_civil_time_day_duration_literals() {
        for bad in ["1d", "7d", "1day", "2days", "-1d"] {
            let err = parse_duration_literal(bad).unwrap_err();
            assert!(
                err.contains(ERR_LIT_DURATION_NO_DAYS),
                "expected {ERR_LIT_DURATION_NO_DAYS} for `{bad}`, got `{err}`"
            );
        }
    }

    #[test]
    fn rejects_malformed_duration_literals() {
        for bad in ["", "30", "30ns", "1.5s", "ms", "1__0s"] {
            let err = parse_duration_literal(bad).unwrap_err();
            assert!(
                err.contains(ERR_LIT_DURATION_INVALID),
                "expected {ERR_LIT_DURATION_INVALID} for `{bad}`, got `{err}`"
            );
        }
    }

    #[test]
    fn checks_dimensional_addition_and_division() {
        assert_eq!(check_dim_add(UnitDim::USD, UnitDim::USD), Ok(UnitDim::USD));

        let err = check_dim_add(UnitDim::USD, UnitDim::SEC).unwrap_err();
        assert!(err.contains(ERR_DIM_MISMATCH));

        let rate = check_dim_div(UnitDim::USD, UnitDim::SEC);
        assert_eq!(rate, UnitDim::new(1, -1, 0, 0));
        assert_eq!(rate.to_string(), "Rate<Usd, Sec>");

        let z7_rate = UnitDim::USD.to_z7().div(UnitDim::SEC.to_z7());
        assert_eq!(z7_rate.as_array(), [1, -1, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn lowers_and_erases_quantities_to_unboxed_i128() {
        let mut env = DimLoweringEnv::new();
        env.bind("elapsed", QuantityType::duration_ms());

        let expr = SurfaceQtyExpr::Div(
            Box::new(SurfaceQtyExpr::DecimalLit {
                lit: "10.50d".to_string(),
                dim: UnitDim::USD,
            }),
            Box::new(SurfaceQtyExpr::DurationLit {
                lit: "30s".to_string(),
            }),
        );

        let lowered = env.lower_expr(&expr).expect("rate lowering should succeed");
        assert_eq!(lowered.qty_type.dim, UnitDim::new(1, -1, 0, 0));
        assert_eq!(lowered.qty_type.scale, 2);
        assert_eq!(lowered.rust0_type, "i128");
        assert_eq!(lowered.rust0_code, "(1050_i128).checked_div(30000_i128)");

        let mismatch_expr = SurfaceQtyExpr::Add(
            Box::new(SurfaceQtyExpr::DecimalLit {
                lit: "10.50d".to_string(),
                dim: UnitDim::USD,
            }),
            Box::new(SurfaceQtyExpr::Var("elapsed".to_string())),
        );
        let err = env.lower_expr(&mismatch_expr).unwrap_err();
        assert!(err.contains(ERR_DIM_MISMATCH));
    }

    #[test]
    fn parses_unit_suffixed_literals_and_runs_scale_aligned_i128_arithmetic() {
        let usd_int = parse_unit_literal("100USD").expect("100USD");
        assert_eq!(usd_int.mantissa, 100);
        assert_eq!(usd_int.scale, 0);
        assert_eq!(usd_int.unit, "USD");
        assert_eq!(usd_int.dim, UnitDim::USD);

        let usd_dec = parse_unit_literal("10.50USD").expect("10.50USD");
        assert_eq!(usd_dec.mantissa, 1050);
        assert_eq!(usd_dec.scale, 2);
        assert_eq!(usd_dec.unit, "USD");

        let plain_dec = parse_unit_literal("10.50d").expect("10.50d");
        assert_eq!(plain_dec.mantissa, 1050);
        assert_eq!(plain_dec.scale, 2);
        assert_eq!(plain_dec.unit, "d");

        let bps = parse_unit_literal("2000bps").expect("2000bps");
        assert_eq!(bps.mantissa, 2000);
        assert_eq!(bps.scale, 0);
        assert_eq!(bps.unit, "bps");

        let sum = checked_unit_add((100, 0, "USD"), (1050, 2, "USD")).expect("scale-aligned add");
        assert_eq!(sum, (11_050, 2, "USD".to_string()));
        assert_eq!(format_decimal_value(sum.0, sum.1, &sum.2), "110.50USD");

        let diff = checked_unit_sub((11_050, 2, "USD"), (100, 0, "USD")).expect("scale-aligned sub");
        assert_eq!(diff, (1050, 2, "USD".to_string()));

        assert_eq!(
            checked_unit_cmp((100, 0, "USD"), (10_000, 2, "USD")),
            Ok(std::cmp::Ordering::Equal)
        );

        let prod = checked_unit_mul((8000, 0, "USD"), (20, 0, "Bps")).expect("mul");
        assert_eq!(prod, (160_000, 0, "USD*Bps".to_string()));
        let fee = checked_unit_div((prod.0, prod.1, &prod.2), (10_000, 0, "Bps")).expect("div");
        assert_eq!(fee, (16, 0, "USD".to_string()));

        let mismatch = checked_unit_add((100, 0, "USD"), (100, 0, "EUR")).unwrap_err();
        assert!(mismatch.contains(ERR_NUM_UNIT_MISMATCH));
        let cmp_mismatch = checked_unit_cmp((100, 0, "USD"), (2000, 0, "bps")).unwrap_err();
        assert!(cmp_mismatch.contains(ERR_NUM_UNIT_MISMATCH));
    }
}
