// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift Ω Automatic Optimal Bit-Width & Machine Layout Synthesizer.
//!
//! Implements Algorithm 2 from `03_TOTAL_INFERENCE_AND_ZERO_CONTROL_ALGEBRA.md`
//! and `WidthSynth` from `05_NUMERICS_DIMENSIONS_BYTES_AND_TEXT_CALCULUS.md`:
//!
//!   Exact `i128` integer interval abstract domain (`ValueInterval`) with sound
//!   interval arithmetic, lattice join/meet, and division/remainder zero-safety checks.
//!
//!   Deterministic tightest machine integer synthesis (`OptimalRustInt`:
//!   `u8`, `u16`, `u32`, `u64`, `i8`, `i16`, `i32`, `i64`, `i128`).
//!
//!   Padding-optimal `#[repr(C)]` entity layout synthesis with descending alignment
//!   sorting, basis-point memory savings calculation, 64-byte cache-line accounting
//!   (explicit multi-core contention opt-in only—never blind `#[repr(align(64))]` on
//!   single-writer structs), and deterministic `W-OWN-LAYOUT-WIDENED` regression diagnostics.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Cache-line granularity in bytes (64B) for footprint accounting and explicit
/// multi-core contention opt-in (`#[repr(align(64))]` is NEVER applied blindly to
/// single-writer structs).
pub const CACHE_LINE_BYTES: usize = 64;

/// Inclusive integer interval `[lo, hi]` over exact `i128` bounds.
///
/// An interval is empty (`⊥`) whenever `lo > hi`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ValueInterval {
    pub lo: i128,
    pub hi: i128,
}

impl ValueInterval {
    /// Canonical empty interval (`⊥`).
    pub const EMPTY: Self = Self { lo: 1, hi: 0 };

    /// Constructs an inclusive interval `[lo, hi]`.
    pub const fn new(lo: i128, hi: i128) -> Self {
        Self { lo, hi }
    }

    /// Constructs an inclusive interval from a half-open range `lo..hi_exclusive`
    /// (`[lo, hi_exclusive - 1]`). Returns [`Self::EMPTY`] if `lo >= hi_exclusive`.
    pub const fn half_open(lo: i128, hi_exclusive: i128) -> Self {
        if lo >= hi_exclusive {
            Self::EMPTY
        } else {
            Self {
                lo,
                hi: hi_exclusive - 1,
            }
        }
    }

    /// Constructs a singleton point interval `[value, value]`.
    pub const fn point(value: i128) -> Self {
        Self {
            lo: value,
            hi: value,
        }
    }

    /// Returns `true` if this interval represents the empty set (`lo > hi`).
    pub const fn is_empty(self) -> bool {
        self.lo > self.hi
    }

    /// Returns `true` if `0` is contained in this interval.
    pub const fn contains_zero(self) -> bool {
        !self.is_empty() && self.lo <= 0 && self.hi >= 0
    }

    /// Returns `true` if `value` is contained in this interval.
    pub const fn contains(self, value: i128) -> bool {
        !self.is_empty() && self.lo <= value && value <= self.hi
    }

    /// Lattice meet (`self ⊓ other`): returns the exact intersection of two intervals,
    /// or [`Self::EMPTY`] if disjoint or either operand is empty.
    pub fn intersect(self, other: Self) -> Self {
        if self.is_empty() || other.is_empty() {
            return Self::EMPTY;
        }
        let lo = self.lo.max(other.lo);
        let hi = self.hi.min(other.hi);
        if lo > hi {
            Self::EMPTY
        } else {
            Self { lo, hi }
        }
    }

    /// Lattice join (`self ⊔ other`): returns the tightest interval enclosing both operands.
    pub fn join(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }

    /// Exact interval addition `[a, b] + [c, d] = [a + c, b + d]` (saturating at `i128` extremes).
    pub fn add_interval(self, other: Self) -> Self {
        if self.is_empty() || other.is_empty() {
            return Self::EMPTY;
        }
        Self {
            lo: self.lo.saturating_add(other.lo),
            hi: self.hi.saturating_add(other.hi),
        }
    }

    /// Exact interval subtraction `[a, b] - [c, d] = [a - d, b - c]` (saturating at `i128` extremes).
    pub fn sub_interval(self, other: Self) -> Self {
        if self.is_empty() || other.is_empty() {
            return Self::EMPTY;
        }
        Self {
            lo: self.lo.saturating_sub(other.hi),
            hi: self.hi.saturating_sub(other.lo),
        }
    }

    /// Exact interval multiplication `[min(S), max(S)]` where `S = {ac, ad, bc, bd}`
    /// (saturating at `i128` extremes).
    pub fn mul_interval(self, other: Self) -> Self {
        if self.is_empty() || other.is_empty() {
            return Self::EMPTY;
        }
        let products = [
            self.lo.saturating_mul(other.lo),
            self.lo.saturating_mul(other.hi),
            self.hi.saturating_mul(other.lo),
            self.hi.saturating_mul(other.hi),
        ];
        let mut lo = products[0];
        let mut hi = products[0];
        for &p in &products[1..] {
            if p < lo {
                lo = p;
            }
            if p > hi {
                hi = p;
            }
        }
        Self { lo, hi }
    }

    /// Checked interval division `[a, b] / [c, d]`.
    ///
    /// Returns `None` if either operand is empty, if `other` contains zero
    /// (preventing division by zero), or if `i128::MIN / -1` overflows.
    pub fn div_checked(self, other: Self) -> Option<Self> {
        if self.is_empty() || other.is_empty() || other.contains_zero() {
            return None;
        }
        let quotients = [
            self.lo.checked_div(other.lo)?,
            self.lo.checked_div(other.hi)?,
            self.hi.checked_div(other.lo)?,
            self.hi.checked_div(other.hi)?,
        ];
        let mut lo = quotients[0];
        let mut hi = quotients[0];
        for &q in &quotients[1..] {
            if q < lo {
                lo = q;
            }
            if q > hi {
                hi = q;
            }
        }
        Some(Self { lo, hi })
    }

    /// Checked interval remainder `[a, b] % [c, d]`.
    ///
    /// Returns `None` if either operand is empty, if `other` contains zero
    /// (preventing remainder by zero), or if `i128::MIN % -1` overflows.
    pub fn rem_checked(self, other: Self) -> Option<Self> {
        if self.is_empty() || other.is_empty() || other.contains_zero() {
            return None;
        }
        if self.lo == self.hi && other.lo == other.hi {
            return self.lo.checked_rem(other.lo).map(Self::point);
        }
        // Check `i128::MIN % -1` hazard when `-1` is in the divisor interval.
        if self.lo == i128::MIN && other.contains(-1) {
            return None;
        }
        let max_abs_div = other.lo.unsigned_abs().max(other.hi.unsigned_abs());
        let max_rem_u128 = max_abs_div - 1;
        let max_rem = i128::try_from(max_rem_u128).ok()?;

        let (lo, hi) = if self.lo >= 0 {
            (0, max_rem.min(self.hi))
        } else if self.hi <= 0 {
            ((-max_rem).max(self.lo), 0)
        } else {
            ((-max_rem).max(self.lo), max_rem.min(self.hi))
        };
        Some(Self { lo, hi })
    }
}

impl std::ops::Add for ValueInterval {
    type Output = Self;
    fn add(self, rhs: Self) -> Self::Output {
        Self::add_interval(self, rhs)
    }
}

impl std::ops::Sub for ValueInterval {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self::Output {
        Self::sub_interval(self, rhs)
    }
}

impl std::ops::Mul for ValueInterval {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self::Output {
        Self::mul_interval(self, rhs)
    }
}

/// Optimal synthesized Rust primitive integer representation for a proven `ValueInterval`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum OptimalRustInt {
    U8,
    U16,
    U32,
    U64,
    I8,
    I16,
    I32,
    I64,
    I128,
}

impl OptimalRustInt {
    /// Returns the canonical Rust 2024 primitive type name.
    pub const fn rust_type_name(&self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::I8 => "i8",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::I128 => "i128",
        }
    }

    /// Returns the size in bytes of this machine integer representation.
    pub const fn byte_size(&self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
            Self::U32 | Self::I32 => 4,
            Self::U64 | Self::I64 => 8,
            Self::I128 => 16,
        }
    }

    /// Returns the natural alignment in bytes of this machine integer representation.
    pub const fn align(&self) -> usize {
        self.byte_size()
    }
}

/// Synthesizes the tightest lossless Rust primitive integer type for `interval`.
///
/// Priority order:
///
///   Non-negative (`lo >= 0`): `[0, 255]` -> `U8`, `[0, 65535]` -> `U16`,
///   `[0, u32::MAX]` -> `U32`, `[0, u64::MAX]` -> `U64`, else `I128`.
///
///   Signed (`lo < 0`): `[-128, 127]` -> `I8`, `[-32768, 32767]` -> `I16`,
///   `[i32::MIN, i32::MAX]` -> `I32`, `[i64::MIN, i64::MAX]` -> `I64`, else `I128`.
pub fn synthesize_optimal_int(interval: ValueInterval) -> OptimalRustInt {
    if interval.is_empty() {
        return OptimalRustInt::U8;
    }
    if interval.lo >= 0 {
        if interval.hi <= i128::from(u8::MAX) {
            OptimalRustInt::U8
        } else if interval.hi <= i128::from(u16::MAX) {
            OptimalRustInt::U16
        } else if interval.hi <= i128::from(u32::MAX) {
            OptimalRustInt::U32
        } else if interval.hi <= i128::from(u64::MAX) {
            OptimalRustInt::U64
        } else {
            OptimalRustInt::I128
        }
    } else if interval.lo >= i128::from(i8::MIN) && interval.hi <= i128::from(i8::MAX) {
        OptimalRustInt::I8
    } else if interval.lo >= i128::from(i16::MIN) && interval.hi <= i128::from(i16::MAX) {
        OptimalRustInt::I16
    } else if interval.lo >= i128::from(i32::MIN) && interval.hi <= i128::from(i32::MAX) {
        OptimalRustInt::I32
    } else if interval.lo >= i128::from(i64::MIN) && interval.hi <= i128::from(i64::MAX) {
        OptimalRustInt::I64
    } else {
        OptimalRustInt::I128
    }
}

/// Synthesized machine layout for a single entity field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldLayout {
    pub name: String,
    pub interval: ValueInterval,
    pub rust_ty: OptimalRustInt,
    pub byte_size: usize,
    pub align: usize,
}

/// Complete entity layout synthesis report comparing naive 64-bit `i64` storage
/// against padding-optimal bit-width-synthesized `#[repr(C)]` storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityLayoutReport {
    pub entity_name: String,
    pub fields: Vec<FieldLayout>,
    pub naive_i64_bytes: usize,
    pub optimal_packed_bytes: usize,
    pub memory_saved_bps: u32,
    pub cache_line_aligned_bytes: usize,
    pub layout_widening_warnings: Vec<String>,
}

/// Synthesizes a padding-optimal `#[repr(C)]` machine layout for `entity_name`.
///
///
///   Maps each field's `ValueInterval` to its tightest `OptimalRustInt`.
///
///   Sorts fields by descending alignment (tie-breaking by descending byte size,
///   then lexicographically by field name) to eliminate internal padding.
///
///   Computes `naive_i64_bytes`, `optimal_packed_bytes` (including `#[repr(C)]`
///   trailing alignment), `memory_saved_bps` (basis points saved, `0..=10_000`),
///   and `cache_line_aligned_bytes` (rounded up to a multiple of 64 bytes).
///
///   Compares against `previous_layout` (if provided) and emits deterministic
///   `W-OWN-LAYOUT-WIDENED` warnings whenever any field's synthesized byte width
///   increased.
pub fn synthesize_entity_layout(
    entity_name: &str,
    field_intervals: &[(String, ValueInterval)],
    previous_layout: Option<&EntityLayoutReport>,
) -> EntityLayoutReport {
    let mut fields: Vec<FieldLayout> = field_intervals
        .iter()
        .map(|(name, interval)| {
            let rust_ty = synthesize_optimal_int(*interval);
            let byte_size = rust_ty.byte_size();
            let align = rust_ty.align();
            FieldLayout {
                name: name.clone(),
                interval: *interval,
                rust_ty,
                byte_size,
                align,
            }
        })
        .collect();

    // Sort by descending alignment, then descending byte size, then ascending name
    // for zero internal padding and deterministic output.
    fields.sort_by(|a, b| {
        b.align
            .cmp(&a.align)
            .then_with(|| b.byte_size.cmp(&a.byte_size))
            .then_with(|| a.name.cmp(&b.name))
    });

    let naive_i64_bytes = field_intervals.len().saturating_mul(8);

    let optimal_packed_bytes = if fields.is_empty() {
        0
    } else {
        let mut offset: usize = 0;
        let mut max_align: usize = 1;
        for field in &fields {
            let align = field.align.max(1);
            if align > max_align {
                max_align = align;
            }
            let rem = offset % align;
            if rem != 0 {
                offset = offset.saturating_add(align - rem);
            }
            offset = offset.saturating_add(field.byte_size);
        }
        let trailing_rem = offset % max_align;
        if trailing_rem != 0 {
            offset.saturating_add(max_align - trailing_rem)
        } else {
            offset
        }
    };

    let memory_saved_bps = compute_memory_saved_bps(naive_i64_bytes, optimal_packed_bytes);
    let cache_line_aligned_bytes = round_up_cache_line(optimal_packed_bytes);

    let mut layout_widening_warnings = Vec::new();
    if let Some(prev) = previous_layout {
        let prev_by_name: BTreeMap<&str, &FieldLayout> =
            prev.fields.iter().map(|f| (f.name.as_str(), f)).collect();
        let curr_by_name: BTreeMap<&str, &FieldLayout> =
            fields.iter().map(|f| (f.name.as_str(), f)).collect();

        for (name, curr) in curr_by_name {
            if let Some(prev_field) = prev_by_name.get(name)
                && curr.byte_size > prev_field.byte_size
            {
                layout_widening_warnings.push(format!(
                        "W-OWN-LAYOUT-WIDENED: field `{}.{}` widened from `{}` ({}B, [{}..={}]) to `{}` ({}B, [{}..={}])",
                        entity_name,
                        name,
                        prev_field.rust_ty.rust_type_name(),
                        prev_field.byte_size,
                        prev_field.interval.lo,
                        prev_field.interval.hi,
                        curr.rust_ty.rust_type_name(),
                        curr.byte_size,
                        curr.interval.lo,
                        curr.interval.hi,
                    ));
            }
        }
    }

    EntityLayoutReport {
        entity_name: entity_name.to_string(),
        fields,
        naive_i64_bytes,
        optimal_packed_bytes,
        memory_saved_bps,
        cache_line_aligned_bytes,
        layout_widening_warnings,
    }
}

/// Computes basis points (`0..=10_000`) of memory saved relative to `naive_bytes`.
fn compute_memory_saved_bps(naive_bytes: usize, optimal_bytes: usize) -> u32 {
    if naive_bytes == 0 || optimal_bytes >= naive_bytes {
        return 0;
    }
    let saved = (naive_bytes - optimal_bytes) as u128;
    ((saved * 10_000) / (naive_bytes as u128)) as u32
}

/// Rounds `bytes` up to the nearest multiple of [`CACHE_LINE_BYTES`] (64 bytes).
fn round_up_cache_line(bytes: usize) -> usize {
    if bytes == 0 {
        return 0;
    }
    let rem = bytes % CACHE_LINE_BYTES;
    if rem == 0 {
        bytes
    } else {
        bytes.saturating_add(CACHE_LINE_BYTES - rem)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_synthesize_unsigned_ranges() {
        assert_eq!(
            synthesize_optimal_int(ValueInterval::half_open(0, 256)),
            OptimalRustInt::U8
        );
        assert_eq!(OptimalRustInt::U8.rust_type_name(), "u8");
        assert_eq!(OptimalRustInt::U8.byte_size(), 1);
        assert_eq!(OptimalRustInt::U8.align(), 1);

        assert_eq!(
            synthesize_optimal_int(ValueInterval::half_open(0, 65_536)),
            OptimalRustInt::U16
        );
        assert_eq!(OptimalRustInt::U16.rust_type_name(), "u16");
        assert_eq!(OptimalRustInt::U16.byte_size(), 2);
        assert_eq!(OptimalRustInt::U16.align(), 2);

        assert_eq!(
            synthesize_optimal_int(ValueInterval::new(0, i128::from(u32::MAX))),
            OptimalRustInt::U32
        );
        assert_eq!(OptimalRustInt::U32.rust_type_name(), "u32");
        assert_eq!(OptimalRustInt::U32.byte_size(), 4);

        assert_eq!(
            synthesize_optimal_int(ValueInterval::new(0, i128::from(u64::MAX))),
            OptimalRustInt::U64
        );
        assert_eq!(OptimalRustInt::U64.rust_type_name(), "u64");
        assert_eq!(OptimalRustInt::U64.byte_size(), 8);

        assert_eq!(
            synthesize_optimal_int(ValueInterval::new(0, i128::from(u64::MAX) + 1)),
            OptimalRustInt::I128
        );
        assert_eq!(OptimalRustInt::I128.rust_type_name(), "i128");
        assert_eq!(OptimalRustInt::I128.byte_size(), 16);
        assert_eq!(OptimalRustInt::I128.align(), 16);
    }

    #[test]
    fn test_synthesize_signed_ranges() {
        assert_eq!(
            synthesize_optimal_int(ValueInterval::new(-128, 127)),
            OptimalRustInt::I8
        );
        assert_eq!(OptimalRustInt::I8.rust_type_name(), "i8");
        assert_eq!(OptimalRustInt::I8.byte_size(), 1);

        // -1..=200 exceeds i8::MAX (127) and cannot be unsigned -> widens to i16.
        assert_eq!(
            synthesize_optimal_int(ValueInterval::new(-1, 200)),
            OptimalRustInt::I16
        );
        assert_eq!(
            synthesize_optimal_int(ValueInterval::new(-32_768, 32_767)),
            OptimalRustInt::I16
        );
        assert_eq!(OptimalRustInt::I16.rust_type_name(), "i16");
        assert_eq!(OptimalRustInt::I16.byte_size(), 2);

        assert_eq!(
            synthesize_optimal_int(ValueInterval::new(
                i128::from(i32::MIN),
                i128::from(i32::MAX)
            )),
            OptimalRustInt::I32
        );
        assert_eq!(OptimalRustInt::I32.rust_type_name(), "i32");

        assert_eq!(
            synthesize_optimal_int(ValueInterval::new(
                i128::from(i64::MIN),
                i128::from(i64::MAX)
            )),
            OptimalRustInt::I64
        );
        assert_eq!(OptimalRustInt::I64.rust_type_name(), "i64");

        assert_eq!(
            synthesize_optimal_int(ValueInterval::new(i128::from(i64::MIN) - 1, 0)),
            OptimalRustInt::I128
        );
    }

    #[test]
    fn test_half_open_and_empty_intervals() {
        let byte_range = ValueInterval::half_open(0, 256);
        assert_eq!(byte_range, ValueInterval::new(0, 255));
        assert!(!byte_range.is_empty());
        assert!(byte_range.contains_zero());
        assert!(byte_range.contains(255));
        assert!(!byte_range.contains(256));

        let empty_half = ValueInterval::half_open(10, 10);
        assert!(empty_half.is_empty());
        assert!(!empty_half.contains_zero());
        assert!(!empty_half.contains(10));

        let empty_inverted = ValueInterval::new(5, -5);
        assert!(empty_inverted.is_empty());
        assert!(!empty_inverted.contains_zero());
    }

    #[test]
    fn test_interval_add_sub_mul() {
        let a = ValueInterval::new(0, 150);
        let b = ValueInterval::new(0, 65_535);
        let sum = a.add_interval(b);
        assert_eq!(sum, ValueInterval::new(0, 65_685));
        assert_eq!(synthesize_optimal_int(sum), OptimalRustInt::U32);

        let diff = ValueInterval::new(10, 20).sub_interval(ValueInterval::new(5, 15));
        assert_eq!(diff, ValueInterval::new(-5, 15));
        assert_eq!(synthesize_optimal_int(diff), OptimalRustInt::I8);

        let prod = ValueInterval::new(-3, 4).mul_interval(ValueInterval::new(-5, 2));
        assert_eq!(prod, ValueInterval::new(-20, 15));
        assert_eq!(synthesize_optimal_int(prod), OptimalRustInt::I8);

        assert!(a.add_interval(ValueInterval::EMPTY).is_empty());
        assert!(a.sub_interval(ValueInterval::EMPTY).is_empty());
        assert!(a.mul_interval(ValueInterval::EMPTY).is_empty());
    }

    #[test]
    fn test_interval_div_checked_and_zero_safety() {
        let pos_div = ValueInterval::new(10, 100).div_checked(ValueInterval::new(2, 5));
        assert_eq!(pos_div, Some(ValueInterval::new(2, 50)));

        let neg_div = ValueInterval::new(-100, 100).div_checked(ValueInterval::new(-5, -2));
        assert_eq!(neg_div, Some(ValueInterval::new(-50, 50)));

        // Any divisor interval containing zero must be rejected.
        assert_eq!(
            ValueInterval::new(10, 20).div_checked(ValueInterval::new(-1, 1)),
            None
        );
        assert_eq!(
            ValueInterval::new(10, 20).div_checked(ValueInterval::new(0, 10)),
            None
        );
        assert_eq!(
            ValueInterval::new(10, 20).div_checked(ValueInterval::point(0)),
            None
        );

        // Signed minimum divided by -1 overflows i128 and must be rejected.
        assert_eq!(
            ValueInterval::point(i128::MIN).div_checked(ValueInterval::point(-1)),
            None
        );
    }

    #[test]
    fn test_interval_rem_checked_and_zero_safety() {
        let non_neg_rem = ValueInterval::new(0, 255).rem_checked(ValueInterval::point(10));
        assert_eq!(non_neg_rem, Some(ValueInterval::new(0, 9)));

        let small_dividend_rem = ValueInterval::new(0, 4).rem_checked(ValueInterval::point(10));
        assert_eq!(small_dividend_rem, Some(ValueInterval::new(0, 4)));

        let mixed_rem = ValueInterval::new(-50, 50).rem_checked(ValueInterval::point(10));
        assert_eq!(mixed_rem, Some(ValueInterval::new(-9, 9)));

        let point_rem = ValueInterval::point(17).rem_checked(ValueInterval::point(5));
        assert_eq!(point_rem, Some(ValueInterval::point(2)));

        assert_eq!(
            ValueInterval::new(0, 100).rem_checked(ValueInterval::new(-3, 3)),
            None
        );
        assert_eq!(
            ValueInterval::new(i128::MIN, 0).rem_checked(ValueInterval::new(-2, -1)),
            None
        );
    }

    #[test]
    fn test_interval_lattice_intersect_and_join() {
        let a = ValueInterval::new(0, 100);
        let b = ValueInterval::new(50, 200);
        assert_eq!(a.intersect(b), ValueInterval::new(50, 100));
        assert_eq!(a.join(b), ValueInterval::new(0, 200));

        let disjoint = ValueInterval::new(0, 10).intersect(ValueInterval::new(20, 30));
        assert!(disjoint.is_empty());

        assert_eq!(ValueInterval::EMPTY.join(a), a);
        assert_eq!(a.join(ValueInterval::EMPTY), a);
        assert!(ValueInterval::EMPTY.intersect(a).is_empty());
    }

    #[test]
    fn test_vec_byte_8x_memory_savings_8750_bps() {
        // Vec<0..256> element representation: 1 byte vs 8-byte naive i64 -> 8x savings (8750 bps).
        let single_elem = synthesize_entity_layout(
            "VecByteElem",
            &[("pixel".to_string(), ValueInterval::half_open(0, 256))],
            None,
        );
        assert_eq!(single_elem.fields.len(), 1);
        assert_eq!(single_elem.fields[0].rust_ty, OptimalRustInt::U8);
        assert_eq!(single_elem.naive_i64_bytes, 8);
        assert_eq!(single_elem.optimal_packed_bytes, 1);
        assert_eq!(single_elem.memory_saved_bps, 8750);
        assert_eq!(single_elem.cache_line_aligned_bytes, 64);
        assert!(single_elem.layout_widening_warnings.is_empty());

        // 64 contiguous byte elements pack into exactly 1 cache line (64B vs 512B naive).
        let fields_64: Vec<(String, ValueInterval)> = (0..64)
            .map(|i| (format!("b{i:02}"), ValueInterval::half_open(0, 256)))
            .collect();
        let block = synthesize_entity_layout("ByteBlock64", &fields_64, None);
        assert_eq!(block.naive_i64_bytes, 512);
        assert_eq!(block.optimal_packed_bytes, 64);
        assert_eq!(block.memory_saved_bps, 8750);
        assert_eq!(block.cache_line_aligned_bytes, 64);
    }

    #[test]
    fn test_padding_optimal_field_sorting_zero_internal_padding() {
        let report = synthesize_entity_layout(
            "FrameHeader",
            &[
                ("version".to_string(), ValueInterval::half_open(0, 16)),
                (
                    "seq_no".to_string(),
                    ValueInterval::half_open(0, 4_294_967_296),
                ),
                ("port".to_string(), ValueInterval::half_open(0, 65_536)),
                ("delta".to_string(), ValueInterval::new(-128, 127)),
            ],
            None,
        );

        let ordered_names: Vec<&str> = report.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(ordered_names, vec!["seq_no", "port", "delta", "version"]);

        let ordered_types: Vec<OptimalRustInt> = report.fields.iter().map(|f| f.rust_ty).collect();
        assert_eq!(
            ordered_types,
            vec![
                OptimalRustInt::U32,
                OptimalRustInt::U16,
                OptimalRustInt::I8,
                OptimalRustInt::U8,
            ]
        );

        // 4 + 2 + 1 + 1 = 8 bytes packed vs 4 * 8 = 32 bytes naive (7500 bps saved).
        assert_eq!(report.naive_i64_bytes, 32);
        assert_eq!(report.optimal_packed_bytes, 8);
        assert_eq!(report.memory_saved_bps, 7500);
        assert_eq!(report.cache_line_aligned_bytes, 64);
    }

    #[test]
    fn test_cache_line_alignment_boundaries() {
        let empty = synthesize_entity_layout("Empty", &[], None);
        assert_eq!(empty.naive_i64_bytes, 0);
        assert_eq!(empty.optimal_packed_bytes, 0);
        assert_eq!(empty.memory_saved_bps, 0);
        assert_eq!(empty.cache_line_aligned_bytes, 0);

        // 8 u64 fields = 64 bytes -> stays 64 bytes.
        let exact_line_fields: Vec<(String, ValueInterval)> = (0..8)
            .map(|i| (format!("w{i}"), ValueInterval::new(0, i128::from(u64::MAX))))
            .collect();
        let exact_line = synthesize_entity_layout("ExactCacheLine", &exact_line_fields, None);
        assert_eq!(exact_line.optimal_packed_bytes, 64);
        assert_eq!(exact_line.cache_line_aligned_bytes, 64);

        // Adding 1 u8 field pushes #[repr(C)] size to 72 bytes -> rounds to 128 bytes.
        let mut spilled_fields = exact_line_fields;
        spilled_fields.push(("flag".to_string(), ValueInterval::new(0, 1)));
        let spilled = synthesize_entity_layout("SpilledCacheLine", &spilled_fields, None);
        assert_eq!(spilled.optimal_packed_bytes, 72);
        assert_eq!(spilled.cache_line_aligned_bytes, 128);
    }

    #[test]
    fn test_layout_widening_warning_emission() {
        let v1 = synthesize_entity_layout(
            "SessionState",
            &[
                ("retries".to_string(), ValueInterval::new(0, 200)),
                ("port".to_string(), ValueInterval::half_open(0, 65_536)),
                ("shard".to_string(), ValueInterval::new(0, 1_000_000)),
            ],
            None,
        );
        assert!(v1.layout_widening_warnings.is_empty());

        let v2 = synthesize_entity_layout(
            "SessionState",
            &[
                ("retries".to_string(), ValueInterval::new(0, 300)),
                ("port".to_string(), ValueInterval::half_open(0, 65_536)),
                (
                    "shard".to_string(),
                    ValueInterval::new(0, i128::from(u32::MAX) + 1),
                ),
            ],
            Some(&v1),
        );

        assert_eq!(v2.layout_widening_warnings.len(), 2);
        assert!(v2.layout_widening_warnings[0].contains("W-OWN-LAYOUT-WIDENED"));
        assert!(v2.layout_widening_warnings[0].contains("SessionState.retries"));
        assert!(v2.layout_widening_warnings[0].contains("`u8`"));
        assert!(v2.layout_widening_warnings[0].contains("`u16`"));

        assert!(v2.layout_widening_warnings[1].contains("W-OWN-LAYOUT-WIDENED"));
        assert!(v2.layout_widening_warnings[1].contains("SessionState.shard"));
        assert!(v2.layout_widening_warnings[1].contains("`u32`"));
        assert!(v2.layout_widening_warnings[1].contains("`u64`"));
    }

    #[test]
    fn test_layout_narrowing_and_i128_zero_savings() {
        let wide = synthesize_entity_layout(
            "Counter",
            &[("n".to_string(), ValueInterval::half_open(0, 65_536))],
            None,
        );
        let narrow = synthesize_entity_layout(
            "Counter",
            &[("n".to_string(), ValueInterval::half_open(0, 256))],
            Some(&wide),
        );
        assert!(narrow.layout_widening_warnings.is_empty());

        // An i128 field (16B) is larger than naive i64 (8B); memory_saved_bps saturates at 0.
        let huge = synthesize_entity_layout(
            "BigId",
            &[("id".to_string(), ValueInterval::new(i128::MIN, i128::MAX))],
            None,
        );
        assert_eq!(huge.fields[0].rust_ty, OptimalRustInt::I128);
        assert_eq!(huge.naive_i64_bytes, 8);
        assert_eq!(huge.optimal_packed_bytes, 16);
        assert_eq!(huge.memory_saved_bps, 0);
        assert_eq!(huge.cache_line_aligned_bytes, 64);
    }
}
