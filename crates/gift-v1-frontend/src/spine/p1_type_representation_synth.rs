// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Unified P-1 Automatic Optimal Physical Type Representation Synthesis Engine
//! (`p1_type_representation_synth`).
//!
//! Synthesizes optimal, zero-cost Rust 2024 physical representations across all
//! 8 Gift data type families from a parsed [`crate::Program`]:
//!
//!
//!   **Integers & Dimensions**: Interval inference derives minimal exact bit width
//!    (`u8`/`u16`/`u32`/`u64`/`i8`/`i16`/`i32`/`i64`/`i128`) + `#[repr(transparent)]`;
//!    unbounded `Int` defaults to `i64` (preventing 2.1B overflow); financial dimensions
//!    default to `i128`.
//!
//!   **Fixed-Point `Decimal`**: Narrow interval / small precision auto-downgrades to
//!    8-byte `ScaledI64` (`scaled_i64_decimals`); wide ranges fall back to `i128` /
//!    `rust_decimal::Decimal`.
//!
//!   **Strings `Text`**: Compile-time constants -> `&'static str`; known short upper
//!    bound (`<= 24B`) -> stack-inlined `BoundedStr<N>` (SSO zero-heap,
//!    `sso_strings_inlined`); unbounded -> `String` or `Arc<str>`.
//!
//!   **Bytes `Bytes`**: Read-only -> `&[u8]`; fixed small upper bound (`<= 64B`) ->
//!    `[u8; N]`; large streams -> zero-copy chunked slice (`bytes::Bytes`).
//!
//!   **Enums / Sum Types**: Niche optimization + automatic `Box<LargeVariant>`
//!    unboxing when `size > 64B && size > 2 * median_size` in Zone B
//!    (`auto_boxed_enum_variants`).
//!
//!   **Structs / Records**: Alignment-descending zero-padding layout + automatic
//!    `#[derive(Copy, Clone)]` for all-`Copy` structs with `optimized_size <= 24B`.
//!
//!   **Collections (`Map`/`Set`/`Vec`)**: Bounded `N <= 16` `Map`/`Set` auto-downgrade
//!    to contiguous stack array `SmallLinearMap<K, V, N>` / `SmallLinearSet<T, N>`
//!    (`small_stack_maps`); `N > 16` uses `BoundedMap` in Zone A and `BTreeMap` in Zone B.
//!
//!   **Time**: Monotonic nanoseconds `u64` / `i128` + civil calendar `jiff`.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections only
//!
//!   Zero floating-point arithmetic

use crate::omega_bitwidth_synth::{OptimalRustInt, ValueInterval, synthesize_optimal_int};
use crate::{BinOp, Block, DesignDecl, EnumDecl, Expr, FnDecl, Program, RecordDecl, Stmt, Type};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// Constants & Memory Zones
// ============================================================================

/// Maximum byte length for stack-inlined SSO `BoundedStr<N>`.
pub const SSO_TEXT_MAX_BYTES: usize = 24;

/// Maximum byte size for automatic `#[derive(Copy, Clone)]` value structs.
pub const SMALL_COPY_STRUCT_MAX_BYTES: usize = 24;

/// Maximum element count for stack-allocated `SmallLinearMap<K, V, N>` / `SmallLinearSet<T, N>`.
pub const SMALL_STACK_COLLECTION_MAX_CAP: usize = 16;

/// Maximum byte length for fixed stack `[u8; N]` byte arrays.
pub const SMALL_FIXED_BYTES_MAX_CAP: usize = 64;

/// Minimum variant byte size before Zone B enum auto-boxing is considered.
pub const ENUM_BOX_THRESHOLD_BYTES: usize = 64;

/// Maximum decimal scale eligible for 8-byte `ScaledI64` downgrade when range fits `i64`.
pub const SCALED_I64_MAX_SCALE: u8 = 9;

/// Default Zone A bounded capacity when an unbounded collection is lowered in Zone A.
pub const DEFAULT_ZONE_A_COLLECTION_CAP: usize = 64;

const I64_MIN_I128: i128 = i64::MIN as i128;
const I64_MAX_I128: i128 = i64::MAX as i128;

/// Gift Selective Control memory execution zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum MemoryZone {
    /// Zero-allocation deterministic core (`no_std`, bounded stack/static).
    #[default]
    ZoneA,
    /// Managed heap orchestration (allows `Box`, `String`, `Arc<str>`, `BTreeMap`).
    ZoneB,
    /// Foreign FFI boundary.
    ZoneC,
}

// ============================================================================
// Family 1: Integers & Dimensions
// ============================================================================

/// Physical representation decision for an integer or dimensional quantity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntReprDecision {
    pub symbol: String,
    pub source_type: String,
    pub interval: Option<ValueInterval>,
    pub is_financial_dimension: bool,
    pub is_dimensional: bool,
    pub rust_int: OptimalRustInt,
    pub rust_type: String,
    pub repr_transparent: bool,
    pub byte_size: usize,
    pub align: usize,
}

// ============================================================================
// Family 2: Fixed-Point Decimal
// ============================================================================

/// Target physical representation for a fixed-point `Decimal` type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DecimalPhysicalRepr {
    /// Narrow-range / small-precision 8-byte fixed-point integer (`ScaledI64<S>`).
    ScaledI64,
    /// Wide-range 16-byte fixed-point integer (`i128`).
    ScaledI128,
    /// Arbitrary high-precision 16-byte `rust_decimal::Decimal`.
    RustDecimal,
}

/// Physical representation decision for a `Decimal` value or type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecimalReprDecision {
    pub symbol: String,
    pub source_type: String,
    pub scale: Option<u8>,
    pub mantissa_interval: Option<ValueInterval>,
    pub repr: DecimalPhysicalRepr,
    pub rust_type: String,
    pub byte_size: usize,
    pub align: usize,
}

// ============================================================================
// Family 3: Strings (`Text`)
// ============================================================================

/// Access/ownership classification for a `Text` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TextUsage {
    /// Compile-time string literal constant.
    CompileTimeConst,
    /// Owned string with known upper byte bound `max_bytes`.
    BoundedOwned { max_bytes: usize },
    /// Unbounded mutable/owned string.
    UnboundedOwned,
    /// Unbounded shared immutable string.
    UnboundedShared,
}

/// Target physical representation for a `Text` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TextPhysicalRepr {
    StaticStr,
    BoundedStrSso { cap: usize },
    OwnedString,
    ArcStr,
}

/// Physical representation decision for a `Text` value or field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextReprDecision {
    pub symbol: String,
    pub source_type: String,
    pub usage: TextUsage,
    pub repr: TextPhysicalRepr,
    pub rust_type: String,
    pub is_sso_inlined: bool,
    pub byte_size: usize,
    pub align: usize,
}

// ============================================================================
// Family 4: Bytes (`Bytes`)
// ============================================================================

/// Access/size classification for a `Bytes` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BytesUsage {
    /// Borrowed read-only byte view.
    ReadOnlySlice,
    /// Fixed small upper bound in bytes.
    FixedBounded { cap: usize },
    /// Large or unbounded streaming payload.
    LargeStream,
}

/// Target physical representation for a `Bytes` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BytesPhysicalRepr {
    BorrowedSlice,
    FixedArray { cap: usize },
    ZeroCopyChunk,
}

/// Physical representation decision for a `Bytes` value or field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BytesReprDecision {
    pub symbol: String,
    pub source_type: String,
    pub usage: BytesUsage,
    pub repr: BytesPhysicalRepr,
    pub rust_type: String,
    pub byte_size: usize,
    pub align: usize,
    pub is_copy: bool,
}

// ============================================================================
// Family 5: Enums / Sum Types
// ============================================================================

/// Input specification for a single enum variant when synthesizing sum-type layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumVariantSpec {
    pub name: String,
    pub payload_type: Option<String>,
    pub payload_size: usize,
    pub payload_align: usize,
    pub has_niche: bool,
}

/// Synthesized representation for a single enum variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumVariantRepr {
    pub name: String,
    pub payload_type: Option<String>,
    pub original_payload_size: usize,
    pub effective_payload_size: usize,
    pub effective_payload_align: usize,
    pub auto_boxed: bool,
    pub rust_payload_type: Option<String>,
}

/// Physical representation decision for an enum / sum type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumReprDecision {
    pub enum_name: String,
    pub zone: MemoryZone,
    pub variants: Vec<EnumVariantRepr>,
    pub median_variant_size: usize,
    pub tag_size: usize,
    pub niche_optimized: bool,
    pub original_enum_size: usize,
    pub optimized_enum_size: usize,
    pub enum_align: usize,
    pub boxed_variant_count: usize,
}

// ============================================================================
// Family 6: Structs / Records
// ============================================================================

/// Physical layout metadata for a single struct field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynthFieldLayout {
    pub name: String,
    pub source_type: String,
    pub rust_type: String,
    pub size: usize,
    pub align: usize,
    pub offset: usize,
    pub is_copy: bool,
}

/// Physical representation decision for a struct / record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructReprDecision {
    pub struct_name: String,
    pub original_fields: Vec<SynthFieldLayout>,
    pub optimized_fields: Vec<SynthFieldLayout>,
    pub struct_align: usize,
    pub original_size: usize,
    pub optimized_size: usize,
    pub padding_bytes_saved: usize,
    pub all_fields_copy: bool,
    pub auto_copy: bool,
    pub recommended_attrs: String,
}

// ============================================================================
// Family 7: Collections (`Map` / `Set` / `Vec`)
// ============================================================================

/// Kind of collection container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CollectionKind {
    Map,
    Set,
    Vec,
}

/// Target physical representation for a collection container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CollectionPhysicalRepr {
    /// Contiguous stack array `SmallLinearMap<K, V, N>` (`N <= 16`).
    SmallLinearMap { cap: usize },
    /// Contiguous stack array `SmallLinearSet<T, N>` (`N <= 16`).
    SmallLinearSet { cap: usize },
    /// Zero-alloc bounded map `BoundedMap<K, V, N>` (`N > 16` in Zone A).
    BoundedMap { cap: usize },
    /// Zero-alloc bounded set `BoundedSet<T, N>` (`N > 16` in Zone A).
    BoundedSet { cap: usize },
    /// Heap deterministic `std::collections::BTreeMap<K, V>` (`N > 16` or unbounded in Zone B).
    BTreeMap,
    /// Heap deterministic `std::collections::BTreeSet<T>` (`N > 16` or unbounded in Zone B).
    BTreeSet,
    /// Zero-alloc bounded vector `BoundedVec<T, N>`.
    BoundedVec { cap: usize },
    /// Heap contiguous vector `Vec<T>`.
    HeapVec,
}

/// Physical representation decision for a collection container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionReprDecision {
    pub symbol: String,
    pub source_type: String,
    pub kind: CollectionKind,
    pub zone: MemoryZone,
    pub capacity: Option<usize>,
    pub repr: CollectionPhysicalRepr,
    pub rust_type: String,
    pub is_small_stack_map: bool,
}

// ============================================================================
// Family 8: Time (Monotonic vs Civil Calendar)
// ============================================================================

/// Classification of a temporal type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TimeKind {
    /// Non-negative monotonic nanosecond instant or duration (`u64`).
    MonotonicUnsignedNs,
    /// Signed or wide-epoch nanosecond duration/timestamp (`i128`).
    MonotonicSignedNs,
    /// Civil calendar date (`jiff::civil::Date`).
    CivilDate,
    /// Civil calendar date-time (`jiff::civil::DateTime`).
    CivilDateTime,
    /// Timezone-aware zoned date-time (`jiff::Zoned`).
    CivilZoned,
}

/// Physical representation decision for a time value or field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeReprDecision {
    pub symbol: String,
    pub source_type: String,
    pub kind: TimeKind,
    pub rust_type: String,
    pub repr_transparent: bool,
    pub uses_jiff: bool,
    pub byte_size: usize,
    pub align: usize,
}

// ============================================================================
// Unified TypeReprPlan
// ============================================================================

/// Unified physical representation plan covering all 8 Gift data type families.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TypeReprPlan {
    pub default_zone: MemoryZone,
    pub int_reprs: Vec<IntReprDecision>,
    pub decimal_reprs: Vec<DecimalReprDecision>,
    pub text_reprs: Vec<TextReprDecision>,
    pub bytes_reprs: Vec<BytesReprDecision>,
    pub enum_reprs: Vec<EnumReprDecision>,
    pub struct_reprs: Vec<StructReprDecision>,
    pub collection_reprs: Vec<CollectionReprDecision>,
    pub time_reprs: Vec<TimeReprDecision>,

    // Summary counters across all 8 families
    pub narrowed_integers: usize,
    pub scaled_i64_decimals: usize,
    pub sso_strings_inlined: usize,
    pub zero_copy_bytes_count: usize,
    pub auto_boxed_enum_variants: usize,
    pub niche_optimized_enums: usize,
    pub struct_padding_bytes_saved: usize,
    pub auto_copy_structs: usize,
    pub small_stack_maps: usize,
    pub monotonic_ns_times: usize,
    pub civil_jiff_times: usize,
}

// ============================================================================
// Per-Family Synthesis Rules (Direct Pure Functions)
// ============================================================================

/// Returns `true` if `name` denotes a financial/currency dimension requiring `i128` safety.
#[must_use]
pub fn is_financial_dimension_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "usd"
            | "eur"
            | "gbp"
            | "cny"
            | "jpy"
            | "sgd"
            | "currency"
            | "money"
            | "cents"
            | "bps"
            | "basispoints"
            | "price"
            | "amount"
            | "balance"
            | "notional"
            | "fee"
            | "ledgeramount"
    ) || lower.contains("usd")
        || lower.contains("eur")
        || lower.contains("currency")
        || lower.contains("money")
        || lower.contains("finance")
        || lower.contains("notional")
}

/// Returns `true` if `name` denotes a dimensional / physical-unit wrapper type.
#[must_use]
pub fn is_dimensional_type_name(name: &str) -> bool {
    if is_financial_dimension_name(name) {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "quantity"
            | "meter"
            | "meters"
            | "kilogram"
            | "kelvin"
            | "second"
            | "seconds"
            | "bytecount"
            | "rate"
            | "percent"
            | "port"
    ) || lower.starts_with("quantity<")
        || lower.starts_with("unit<")
        || lower.starts_with("rate<")
}

/// Family 1: Synthesizes optimal integer / dimensional representation.
///
///
///   Proven `ValueInterval` -> tightest machine integer (`u8`..`i128`).
///
///   Unbounded financial dimension -> `i128` + `#[repr(transparent)]`.
///
///   Unbounded general `Int` -> `i64` (prevents 2.1B `i32` overflow).
///
///   Dimensional or bounded newtype wrappers receive `#[repr(transparent)]`.
#[must_use]
pub fn synthesize_int_repr(
    symbol: &str,
    source_type: &str,
    interval: Option<ValueInterval>,
    is_financial_dimension: bool,
    is_dimensional: bool,
) -> IntReprDecision {
    let rust_int = if let Some(iv) = interval {
        if iv.is_empty() {
            if is_financial_dimension {
                OptimalRustInt::I128
            } else {
                OptimalRustInt::I64
            }
        } else if is_financial_dimension && (iv.lo < I64_MIN_I128 || iv.hi > I64_MAX_I128) {
            OptimalRustInt::I128
        } else {
            synthesize_optimal_int(iv)
        }
    } else if is_financial_dimension {
        OptimalRustInt::I128
    } else {
        // Unbounded Int defaults to i64 to prevent 2.1B i32 overflow.
        OptimalRustInt::I64
    };

    let repr_transparent = is_dimensional || is_financial_dimension || interval.is_some();
    let rust_type = if is_dimensional || is_financial_dimension {
        format!(
            "#[repr(transparent)] pub struct {symbol}({})",
            rust_int.rust_type_name()
        )
    } else {
        rust_int.rust_type_name().to_string()
    };

    IntReprDecision {
        symbol: symbol.to_string(),
        source_type: source_type.to_string(),
        interval,
        is_financial_dimension,
        is_dimensional,
        rust_int,
        rust_type,
        repr_transparent,
        byte_size: rust_int.byte_size(),
        align: rust_int.align(),
    }
}

/// Family 2: Synthesizes optimal fixed-point `Decimal` representation.
///
///
///   Narrow interval (`mantissa in [i64::MIN, i64::MAX]`) and small precision
///   (`scale <= 9`), or explicit narrow `Decimal<S>` with `S <= 4` and no out-of-range
///   mantissa -> 8-byte `ScaledI64<S>`.
///
///   Larger range or higher precision -> `i128` (`ScaledI128`) or `rust_decimal::Decimal`.
#[must_use]
pub fn synthesize_decimal_repr(
    symbol: &str,
    source_type: &str,
    scale: Option<u8>,
    mantissa_interval: Option<ValueInterval>,
) -> DecimalReprDecision {
    let fits_i64_mantissa = match mantissa_interval {
        Some(iv) if !iv.is_empty() => iv.lo >= I64_MIN_I128 && iv.hi <= I64_MAX_I128,
        _ => false,
    };

    let narrow_scale_default = matches!(scale, Some(s) if s <= 4) && mantissa_interval.is_none();
    let scale_fits_i64 = scale.unwrap_or(2) <= SCALED_I64_MAX_SCALE;

    let (repr, rust_type, byte_size, align) =
        if (fits_i64_mantissa && scale_fits_i64) || narrow_scale_default {
            let s = scale.unwrap_or(2);
            (
                DecimalPhysicalRepr::ScaledI64,
                format!("ScaledI64<{s}>"),
                8,
                8,
            )
        } else if matches!(scale, Some(s) if s > 18)
            || source_type.eq_ignore_ascii_case("BigDecimal")
            || source_type.eq_ignore_ascii_case("RustDecimal")
        {
            (
                DecimalPhysicalRepr::RustDecimal,
                "rust_decimal::Decimal".to_string(),
                16,
                8,
            )
        } else {
            (DecimalPhysicalRepr::ScaledI128, "i128".to_string(), 16, 16)
        };

    DecimalReprDecision {
        symbol: symbol.to_string(),
        source_type: source_type.to_string(),
        scale,
        mantissa_interval,
        repr,
        rust_type,
        byte_size,
        align,
    }
}

/// Family 3: Synthesizes optimal `Text` string representation.
///
///
///   Compile-time constant -> `&'static str`.
///
///   Known short upper bound `<= 24B` -> stack-inlined `BoundedStr<N>` (SSO zero-heap).
///
///   Unbounded -> `String` (owned) or `Arc<str>` (shared).
#[must_use]
pub fn synthesize_text_repr(symbol: &str, source_type: &str, usage: TextUsage) -> TextReprDecision {
    let (repr, rust_type, is_sso_inlined, byte_size, align) = match usage {
        TextUsage::CompileTimeConst => (
            TextPhysicalRepr::StaticStr,
            "&'static str".to_string(),
            false,
            16,
            8,
        ),
        TextUsage::BoundedOwned { max_bytes } if max_bytes <= SSO_TEXT_MAX_BYTES => {
            // BoundedStr<N>: [u8; N] + u8 len (zero heap allocation, stack SSO).
            let cap = max_bytes.max(1);
            (
                TextPhysicalRepr::BoundedStrSso { cap },
                format!("BoundedStr<{cap}>"),
                true,
                cap.saturating_add(1),
                1,
            )
        }
        TextUsage::BoundedOwned { .. } | TextUsage::UnboundedOwned => (
            TextPhysicalRepr::OwnedString,
            "String".to_string(),
            false,
            24,
            8,
        ),
        TextUsage::UnboundedShared => (
            TextPhysicalRepr::ArcStr,
            "std::sync::Arc<str>".to_string(),
            false,
            16,
            8,
        ),
    };

    TextReprDecision {
        symbol: symbol.to_string(),
        source_type: source_type.to_string(),
        usage,
        repr,
        rust_type,
        is_sso_inlined,
        byte_size,
        align,
    }
}

/// Family 4: Synthesizes optimal `Bytes` representation.
///
///
///   Read-only -> `&[u8]`.
///
///   Fixed small upper bound (`<= 64B`) -> `[u8; N]` (`Copy`, stack).
///
///   Large stream -> zero-copy chunked slice (`bytes::Bytes`).
#[must_use]
pub fn synthesize_bytes_repr(
    symbol: &str,
    source_type: &str,
    usage: BytesUsage,
) -> BytesReprDecision {
    let (repr, rust_type, byte_size, align, is_copy) = match usage {
        BytesUsage::ReadOnlySlice => (
            BytesPhysicalRepr::BorrowedSlice,
            "&[u8]".to_string(),
            16,
            8,
            true,
        ),
        BytesUsage::FixedBounded { cap } if cap <= SMALL_FIXED_BYTES_MAX_CAP => (
            BytesPhysicalRepr::FixedArray { cap },
            format!("[u8; {cap}]"),
            cap,
            1,
            true,
        ),
        BytesUsage::FixedBounded { .. } | BytesUsage::LargeStream => (
            BytesPhysicalRepr::ZeroCopyChunk,
            "bytes::Bytes".to_string(),
            32,
            8,
            false,
        ),
    };

    BytesReprDecision {
        symbol: symbol.to_string(),
        source_type: source_type.to_string(),
        usage,
        repr,
        rust_type,
        byte_size,
        align,
        is_copy,
    }
}

/// Computes the deterministic integer median of a non-empty slice of byte sizes.
#[must_use]
fn compute_median_size(sizes: &[usize]) -> usize {
    if sizes.is_empty() {
        return 0;
    }
    let mut sorted = sizes.to_vec();
    sorted.sort_unstable();
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        (sorted[mid - 1].saturating_add(sorted[mid])) / 2
    }
}

/// Rounds `offset` up to the next multiple of `align` (assuming `align >= 1`).
#[must_use]
const fn align_up(offset: usize, align: usize) -> usize {
    if align <= 1 {
        return offset;
    }
    let rem = offset % align;
    if rem == 0 {
        offset
    } else {
        offset.saturating_add(align - rem)
    }
}

/// Family 5: Synthesizes optimal enum / sum-type representation.
///
///
///   Enables niche optimization when tag has spare bit patterns (`variants <= 255` or
///   `<= 65535`) or when a payload exposes a niche (e.g. `bool`, `NonZero`, `Box`, `&T`).
///
///   In `MemoryZone::ZoneB`, any variant with `size > 64B && size > 2 * median_size`
///   is automatically boxed as `Box<LargeVariant>`.
#[must_use]
pub fn synthesize_enum_repr(
    enum_name: &str,
    variants: &[EnumVariantSpec],
    zone: MemoryZone,
) -> EnumReprDecision {
    let raw_sizes: Vec<usize> = variants.iter().map(|v| v.payload_size).collect();
    let median_variant_size = compute_median_size(&raw_sizes);

    let all_unit = variants.iter().all(|v| v.payload_size == 0);
    let tag_size = if variants.len() <= 1 {
        0
    } else if variants.len() <= 256 {
        1
    } else {
        2
    };

    // Niche optimization:
    // - Unit enums with < 256 variants leave invalid bit patterns for Option<E> niche.
    // - Two-variant Option-like enums (1 unit + 1 payload with niche) elide tag completely.
    let single_payload_with_niche = variants.len() == 2
        && variants.iter().filter(|v| v.payload_size == 0).count() == 1
        && variants.iter().any(|v| v.payload_size > 0 && v.has_niche);
    let unit_niche_available = all_unit && !variants.is_empty() && variants.len() < 256;
    let niche_optimized = single_payload_with_niche || unit_niche_available;

    let mut orig_max_payload = 0usize;
    let mut orig_max_align = tag_size.max(1);
    for v in variants {
        orig_max_payload = orig_max_payload.max(v.payload_size);
        orig_max_align = orig_max_align.max(v.payload_align.max(1));
    }
    let original_enum_size = if all_unit {
        tag_size
    } else if single_payload_with_niche {
        align_up(orig_max_payload, orig_max_align)
    } else {
        align_up(
            align_up(tag_size, orig_max_align).saturating_add(orig_max_payload),
            orig_max_align,
        )
    };

    let mut out_variants = Vec::with_capacity(variants.len());
    let mut boxed_variant_count = 0usize;
    let mut opt_max_payload = 0usize;
    let mut opt_max_align = tag_size.max(1);

    for v in variants {
        let should_box = zone == MemoryZone::ZoneB
            && v.payload_size > ENUM_BOX_THRESHOLD_BYTES
            && v.payload_size > median_variant_size.saturating_mul(2);

        let (eff_size, eff_align, rust_payload_type) = if should_box {
            boxed_variant_count += 1;
            let inner = v.payload_type.as_deref().unwrap_or("LargeVariant");
            (8usize, 8usize, Some(format!("Box<{inner}>")))
        } else {
            (
                v.payload_size,
                v.payload_align.max(1),
                v.payload_type.clone(),
            )
        };

        opt_max_payload = opt_max_payload.max(eff_size);
        opt_max_align = opt_max_align.max(eff_align);

        out_variants.push(EnumVariantRepr {
            name: v.name.clone(),
            payload_type: v.payload_type.clone(),
            original_payload_size: v.payload_size,
            effective_payload_size: eff_size,
            effective_payload_align: eff_align,
            auto_boxed: should_box,
            rust_payload_type,
        });
    }

    let optimized_enum_size = if all_unit {
        tag_size
    } else if single_payload_with_niche {
        align_up(opt_max_payload, opt_max_align)
    } else {
        align_up(
            align_up(tag_size, opt_max_align).saturating_add(opt_max_payload),
            opt_max_align,
        )
    };

    EnumReprDecision {
        enum_name: enum_name.to_string(),
        zone,
        variants: out_variants,
        median_variant_size,
        tag_size,
        niche_optimized,
        original_enum_size,
        optimized_enum_size,
        enum_align: opt_max_align,
        boxed_variant_count,
    }
}

/// Family 6: Synthesizes alignment-descending zero-padding struct layout + `<= 24B` auto `Copy`.
#[must_use]
pub fn synthesize_struct_repr(
    struct_name: &str,
    fields: &[(String, String, String, usize, usize, bool)],
) -> StructReprDecision {
    let all_fields_copy = fields.iter().all(|(_, _, _, _, _, is_copy)| *is_copy);
    let (original_fields, original_size, _) = pack_synth_fields(fields);

    let mut reordered = fields.to_vec();
    reordered.sort_by(|a, b| {
        (Reverse(a.4), Reverse(a.3), a.0.as_str()).cmp(&(Reverse(b.4), Reverse(b.3), b.0.as_str()))
    });

    let (optimized_fields, optimized_size, struct_align) = pack_synth_fields(&reordered);
    let padding_bytes_saved = original_size.saturating_sub(optimized_size);
    let auto_copy = all_fields_copy && optimized_size <= SMALL_COPY_STRUCT_MAX_BYTES;
    let recommended_attrs = if auto_copy {
        "#[derive(Debug, Copy, Clone, PartialEq, Eq)]".to_string()
    } else {
        "#[derive(Debug, Clone, PartialEq, Eq)]".to_string()
    };

    StructReprDecision {
        struct_name: struct_name.to_string(),
        original_fields,
        optimized_fields,
        struct_align,
        original_size,
        optimized_size,
        padding_bytes_saved,
        all_fields_copy,
        auto_copy,
        recommended_attrs,
    }
}

fn pack_synth_fields(
    fields: &[(String, String, String, usize, usize, bool)],
) -> (Vec<SynthFieldLayout>, usize, usize) {
    let mut placed = Vec::with_capacity(fields.len());
    let mut offset = 0usize;
    let mut max_align = 1usize;

    for (name, source_type, rust_type, size, align, is_copy) in fields {
        let a = (*align).max(1);
        max_align = max_align.max(a);
        offset = align_up(offset, a);
        placed.push(SynthFieldLayout {
            name: name.clone(),
            source_type: source_type.clone(),
            rust_type: rust_type.clone(),
            size: *size,
            align: a,
            offset,
            is_copy: *is_copy,
        });
        offset = offset.saturating_add(*size);
    }

    let total_size = align_up(offset, max_align);
    (placed, total_size, max_align)
}

/// Family 7: Synthesizes optimal collection representation.
///
///
///   Bounded `Map`/`Set` with `N <= 16` -> contiguous stack `SmallLinearMap<K, V, N>` /
///   `SmallLinearSet<T, N>` (cache locality far exceeds `BTreeMap`).
///
///   `N > 16` or unbounded: Zone A -> `BoundedMap`/`BoundedSet`; Zone B -> `BTreeMap`/`BTreeSet`.
#[must_use]
pub fn synthesize_collection_repr(
    symbol: &str,
    source_type: &str,
    kind: CollectionKind,
    key_or_elem_rust: &str,
    val_rust: Option<&str>,
    capacity: Option<usize>,
    zone: MemoryZone,
) -> CollectionReprDecision {
    let val = val_rust.unwrap_or("()");
    let (repr, rust_type, is_small_stack_map) = match kind {
        CollectionKind::Map => match capacity {
            Some(cap) if cap <= SMALL_STACK_COLLECTION_MAX_CAP => (
                CollectionPhysicalRepr::SmallLinearMap { cap },
                format!("SmallLinearMap<{key_or_elem_rust}, {val}, {cap}>"),
                true,
            ),
            Some(cap) if zone == MemoryZone::ZoneA => (
                CollectionPhysicalRepr::BoundedMap { cap },
                format!("BoundedMap<{key_or_elem_rust}, {val}, {cap}>"),
                false,
            ),
            None if zone == MemoryZone::ZoneA => (
                CollectionPhysicalRepr::BoundedMap {
                    cap: DEFAULT_ZONE_A_COLLECTION_CAP,
                },
                format!("BoundedMap<{key_or_elem_rust}, {val}, {DEFAULT_ZONE_A_COLLECTION_CAP}>"),
                false,
            ),
            _ => (
                CollectionPhysicalRepr::BTreeMap,
                format!("std::collections::BTreeMap<{key_or_elem_rust}, {val}>"),
                false,
            ),
        },
        CollectionKind::Set => match capacity {
            Some(cap) if cap <= SMALL_STACK_COLLECTION_MAX_CAP => (
                CollectionPhysicalRepr::SmallLinearSet { cap },
                format!("SmallLinearSet<{key_or_elem_rust}, {cap}>"),
                true,
            ),
            Some(cap) if zone == MemoryZone::ZoneA => (
                CollectionPhysicalRepr::BoundedSet { cap },
                format!("BoundedSet<{key_or_elem_rust}, {cap}>"),
                false,
            ),
            None if zone == MemoryZone::ZoneA => (
                CollectionPhysicalRepr::BoundedSet {
                    cap: DEFAULT_ZONE_A_COLLECTION_CAP,
                },
                format!("BoundedSet<{key_or_elem_rust}, {DEFAULT_ZONE_A_COLLECTION_CAP}>"),
                false,
            ),
            _ => (
                CollectionPhysicalRepr::BTreeSet,
                format!("std::collections::BTreeSet<{key_or_elem_rust}>"),
                false,
            ),
        },
        CollectionKind::Vec => match capacity {
            Some(cap) => (
                CollectionPhysicalRepr::BoundedVec { cap },
                format!("BoundedVec<{key_or_elem_rust}, {cap}>"),
                false,
            ),
            None if zone == MemoryZone::ZoneA => (
                CollectionPhysicalRepr::BoundedVec {
                    cap: DEFAULT_ZONE_A_COLLECTION_CAP,
                },
                format!("BoundedVec<{key_or_elem_rust}, {DEFAULT_ZONE_A_COLLECTION_CAP}>"),
                false,
            ),
            None => (
                CollectionPhysicalRepr::HeapVec,
                format!("Vec<{key_or_elem_rust}>"),
                false,
            ),
        },
    };

    CollectionReprDecision {
        symbol: symbol.to_string(),
        source_type: source_type.to_string(),
        kind,
        zone,
        capacity,
        repr,
        rust_type,
        is_small_stack_map,
    }
}

/// Family 8: Synthesizes optimal temporal representation (monotonic ns `u64`/`i128` + `jiff`).
#[must_use]
pub fn synthesize_time_repr(symbol: &str, source_type: &str, kind: TimeKind) -> TimeReprDecision {
    let (rust_type, repr_transparent, uses_jiff, byte_size, align) = match kind {
        TimeKind::MonotonicUnsignedNs => ("u64".to_string(), true, false, 8, 8),
        TimeKind::MonotonicSignedNs => ("i128".to_string(), true, false, 16, 16),
        TimeKind::CivilDate => ("jiff::civil::Date".to_string(), false, true, 4, 2),
        TimeKind::CivilDateTime => ("jiff::civil::DateTime".to_string(), false, true, 12, 4),
        TimeKind::CivilZoned => ("jiff::Zoned".to_string(), false, true, 24, 8),
    };

    TimeReprDecision {
        symbol: symbol.to_string(),
        source_type: source_type.to_string(),
        kind,
        rust_type,
        repr_transparent,
        uses_jiff,
        byte_size,
        align,
    }
}

// ============================================================================
// Program-Level AST Analysis & Unified Entrypoint
// ============================================================================

/// Synthesizes a complete [`TypeReprPlan`] covering all 8 data type families for `program`.
#[must_use]
pub fn synthesize_p1_type_representations(program: &Program) -> TypeReprPlan {
    let default_zone = infer_program_zone(program);
    let mut plan = TypeReprPlan {
        default_zone,
        ..TypeReprPlan::default()
    };

    let mut records_by_name: BTreeMap<String, &RecordDecl> = BTreeMap::new();
    for rec in &program.records {
        records_by_name.insert(rec.name.clone(), rec);
    }

    let mut enums_by_name: BTreeMap<String, &EnumDecl> = BTreeMap::new();
    for en in &program.enums {
        enums_by_name.insert(en.name.clone(), en);
    }

    // 1. Gather expression-level facts (intervals, decimals, string literals, duration literals)
    let mut inferred_intervals: BTreeMap<String, ValueInterval> = BTreeMap::new();
    let mut seen_symbols: BTreeSet<String> = BTreeSet::new();

    for design in &program.designs {
        analyze_design(
            design,
            &mut inferred_intervals,
            &mut plan,
            &mut seen_symbols,
        );
    }

    for func in &program.functions {
        let fn_zone = infer_fn_zone(func, default_zone);
        analyze_function(
            func,
            fn_zone,
            &mut inferred_intervals,
            &mut plan,
            &mut seen_symbols,
        );
    }

    // 2. Synthesize record fields (all 8 families) and compute zero-padding struct layouts
    let mut struct_size_cache: BTreeMap<String, (usize, usize, bool)> = BTreeMap::new();
    for rec in &program.records {
        let mut field_specs: Vec<(String, String, String, usize, usize, bool)> =
            Vec::with_capacity(rec.fields.len());

        for field in &rec.fields {
            let sym = format!("{}.{}", rec.name, field.name);
            let iv = inferred_intervals.get(&sym).copied();
            let resolved = classify_and_record_type(
                &sym,
                &field.ty,
                iv,
                default_zone,
                &records_by_name,
                &enums_by_name,
                &struct_size_cache,
                &mut plan,
                &mut seen_symbols,
            );
            field_specs.push((
                field.name.clone(),
                field.ty.to_gift_string(),
                resolved.rust_type,
                resolved.size,
                resolved.align,
                resolved.is_copy,
            ));
        }

        let decision = synthesize_struct_repr(&rec.name, &field_specs);
        struct_size_cache.insert(
            rec.name.clone(),
            (
                decision.optimized_size,
                decision.struct_align,
                decision.all_fields_copy,
            ),
        );
        plan.struct_reprs.push(decision);
    }

    // 3. Synthesize enum representations (niche optimization + Zone B large-variant boxing)
    for en in &program.enums {
        let variant_specs: Vec<EnumVariantSpec> = en
            .variants
            .iter()
            .map(|raw_var| parse_enum_variant_spec(raw_var, &records_by_name, &struct_size_cache))
            .collect();
        let decision = synthesize_enum_repr(&en.name, &variant_specs, default_zone);
        plan.enum_reprs.push(decision);
    }

    // 4. Recompute deterministic summary counters
    recompute_plan_counters(&mut plan);
    plan
}

fn recompute_plan_counters(plan: &mut TypeReprPlan) {
    plan.narrowed_integers = plan
        .int_reprs
        .iter()
        .filter(|d| d.byte_size < 8 || d.repr_transparent)
        .count();

    plan.scaled_i64_decimals = plan
        .decimal_reprs
        .iter()
        .filter(|d| d.repr == DecimalPhysicalRepr::ScaledI64)
        .count();

    plan.sso_strings_inlined = plan.text_reprs.iter().filter(|d| d.is_sso_inlined).count();

    plan.zero_copy_bytes_count = plan
        .bytes_reprs
        .iter()
        .filter(|d| {
            matches!(
                d.repr,
                BytesPhysicalRepr::BorrowedSlice
                    | BytesPhysicalRepr::FixedArray { .. }
                    | BytesPhysicalRepr::ZeroCopyChunk
            )
        })
        .count();

    plan.auto_boxed_enum_variants = plan.enum_reprs.iter().map(|e| e.boxed_variant_count).sum();

    plan.niche_optimized_enums = plan.enum_reprs.iter().filter(|e| e.niche_optimized).count();

    plan.struct_padding_bytes_saved = plan
        .struct_reprs
        .iter()
        .map(|s| s.padding_bytes_saved)
        .sum();

    plan.auto_copy_structs = plan.struct_reprs.iter().filter(|s| s.auto_copy).count();

    plan.small_stack_maps = plan
        .collection_reprs
        .iter()
        .filter(|c| c.is_small_stack_map)
        .count();

    plan.monotonic_ns_times = plan.time_reprs.iter().filter(|t| !t.uses_jiff).count();

    plan.civil_jiff_times = plan.time_reprs.iter().filter(|t| t.uses_jiff).count();
}

/// Infers the primary execution zone of `program`.
fn infer_program_zone(program: &Program) -> MemoryZone {
    for u in &program.uses {
        if u.path.iter().any(|seg| seg.eq_ignore_ascii_case("ffi")) {
            return MemoryZone::ZoneC;
        }
    }
    for eff in &program.effects {
        if eff.name.eq_ignore_ascii_case("Ffi") || eff.name.eq_ignore_ascii_case("Extern") {
            return MemoryZone::ZoneC;
        }
    }
    if !program.effects.is_empty() || program.functions.iter().any(|f| !f.effects.is_empty()) {
        return MemoryZone::ZoneB;
    }
    MemoryZone::ZoneA
}

/// Infers the execution zone of an individual function.
fn infer_fn_zone(func: &FnDecl, default_zone: MemoryZone) -> MemoryZone {
    if func
        .effects
        .iter()
        .any(|e| e.eq_ignore_ascii_case("Ffi") || e.eq_ignore_ascii_case("Extern"))
    {
        MemoryZone::ZoneC
    } else if !func.effects.is_empty() {
        MemoryZone::ZoneB
    } else {
        default_zone
    }
}

/// Parses an enum variant string (supporting both `"Unit"` and `"Large(BigPayload)"`).
fn parse_enum_variant_spec(
    raw: &str,
    records: &BTreeMap<String, &RecordDecl>,
    struct_size_cache: &BTreeMap<String, (usize, usize, bool)>,
) -> EnumVariantSpec {
    if let (Some(open), Some(close)) = (raw.find('('), raw.rfind(')'))
        && open < close
    {
        let var_name = raw[..open].trim().to_string();
        let payload_str = raw[open + 1..close].trim();
        if !payload_str.is_empty() {
            let (size, align, has_niche) =
                estimate_named_payload_layout(payload_str, records, struct_size_cache);
            return EnumVariantSpec {
                name: var_name,
                payload_type: Some(payload_str.to_string()),
                payload_size: size,
                payload_align: align,
                has_niche,
            };
        }
    }

    EnumVariantSpec {
        name: raw.trim().to_string(),
        payload_type: None,
        payload_size: 0,
        payload_align: 1,
        has_niche: false,
    }
}

fn estimate_named_payload_layout(
    payload_str: &str,
    records: &BTreeMap<String, &RecordDecl>,
    struct_size_cache: &BTreeMap<String, (usize, usize, bool)>,
) -> (usize, usize, bool) {
    if let Some((size, align, _)) = struct_size_cache.get(payload_str) {
        return (*size, *align, false);
    }
    if let Some(rec) = records.get(payload_str) {
        let approx = rec.fields.len().saturating_mul(8);
        return (approx.max(8), 8, false);
    }
    // Check explicit fixed array payload like `[u8; 128]`
    if let Some(inner) = payload_str
        .strip_prefix("[u8;")
        .and_then(|s| s.strip_suffix(']'))
        && let Ok(n) = inner.trim().parse::<usize>()
    {
        return (n, 1, false);
    }
    match payload_str {
        "Bool" | "bool" => (1, 1, true),
        "U8" | "u8" | "I8" | "i8" => (1, 1, false),
        "U16" | "u16" | "I16" | "i16" => (2, 2, false),
        "U32" | "u32" | "I32" | "i32" => (4, 4, false),
        "U64" | "u64" | "I64" | "i64" | "Int" => (8, 8, false),
        "U128" | "u128" | "I128" | "i128" => (16, 16, false),
        "String" | "Text" | "Vec" => (24, 8, true),
        _ => (8, 8, false),
    }
}

struct ResolvedTypeInfo {
    rust_type: String,
    size: usize,
    align: usize,
    is_copy: bool,
}

fn classify_and_record_type(
    symbol: &str,
    ty: &Type,
    interval: Option<ValueInterval>,
    zone: MemoryZone,
    records: &BTreeMap<String, &RecordDecl>,
    enums: &BTreeMap<String, &EnumDecl>,
    struct_size_cache: &BTreeMap<String, (usize, usize, bool)>,
    plan: &mut TypeReprPlan,
    seen_symbols: &mut BTreeSet<String>,
) -> ResolvedTypeInfo {
    let gift_str = ty.to_gift_string();

    match ty {
        Type::Bool => ResolvedTypeInfo {
            rust_type: "bool".to_string(),
            size: 1,
            align: 1,
            is_copy: true,
        },
        Type::Int => {
            let is_fin = is_financial_dimension_name(symbol);
            let dec = synthesize_int_repr(symbol, &gift_str, interval, is_fin, is_fin);
            let info = ResolvedTypeInfo {
                rust_type: dec.rust_int.rust_type_name().to_string(),
                size: dec.byte_size,
                align: dec.align,
                is_copy: true,
            };
            if seen_symbols.insert(format!("int:{symbol}")) {
                plan.int_reprs.push(dec);
            }
            info
        }
        Type::Named(name) => classify_named_type(
            symbol,
            name,
            interval,
            zone,
            records,
            enums,
            struct_size_cache,
            plan,
            seen_symbols,
        ),
        Type::Generic { name, args } => classify_generic_type(
            symbol,
            name,
            args,
            interval,
            zone,
            records,
            enums,
            struct_size_cache,
            plan,
            seen_symbols,
        ),
    }
}

fn classify_named_type(
    symbol: &str,
    name: &str,
    interval: Option<ValueInterval>,
    zone: MemoryZone,
    records: &BTreeMap<String, &RecordDecl>,
    enums: &BTreeMap<String, &EnumDecl>,
    struct_size_cache: &BTreeMap<String, (usize, usize, bool)>,
    plan: &mut TypeReprPlan,
    seen_symbols: &mut BTreeSet<String>,
) -> ResolvedTypeInfo {
    // Family 8: Time (Monotonic vs Civil Calendar)
    if let Some(time_kind) = match_named_time_kind(name) {
        let dec = synthesize_time_repr(symbol, name, time_kind);
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_type.clone(),
            size: dec.byte_size,
            align: dec.align,
            is_copy: !dec.uses_jiff
                || matches!(time_kind, TimeKind::CivilDate | TimeKind::CivilDateTime),
        };
        if seen_symbols.insert(format!("time:{symbol}")) {
            plan.time_reprs.push(dec);
        }
        return info;
    }

    // Family 2: Decimal
    if matches!(name, "Decimal" | "BigDecimal" | "RustDecimal") {
        let scale = if name == "BigDecimal" { Some(20) } else { None };
        let dec = synthesize_decimal_repr(symbol, name, scale, interval);
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_type.clone(),
            size: dec.byte_size,
            align: dec.align,
            is_copy: true,
        };
        if seen_symbols.insert(format!("dec:{symbol}")) {
            plan.decimal_reprs.push(dec);
        }
        return info;
    }

    // Family 3: Text / String
    if matches!(
        name,
        "Text" | "String" | "StaticStr" | "ConstText" | "SharedText"
    ) {
        let usage = match name {
            "StaticStr" | "ConstText" => TextUsage::CompileTimeConst,
            "SharedText" => TextUsage::UnboundedShared,
            _ => TextUsage::UnboundedOwned,
        };
        let dec = synthesize_text_repr(symbol, name, usage);
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_type.clone(),
            size: dec.byte_size,
            align: dec.align,
            is_copy: matches!(
                dec.repr,
                TextPhysicalRepr::StaticStr | TextPhysicalRepr::BoundedStrSso { .. }
            ),
        };
        if seen_symbols.insert(format!("text:{symbol}")) {
            plan.text_reprs.push(dec);
        }
        return info;
    }

    // Family 4: Bytes
    if matches!(
        name,
        "Bytes" | "BytesView" | "ByteSlice" | "ReadOnlyBytes" | "ByteStream" | "Hash32" | "Uuid16"
    ) {
        let usage = match name {
            "BytesView" | "ByteSlice" | "ReadOnlyBytes" => BytesUsage::ReadOnlySlice,
            "Hash32" => BytesUsage::FixedBounded { cap: 32 },
            "Uuid16" => BytesUsage::FixedBounded { cap: 16 },
            _ => BytesUsage::LargeStream,
        };
        let dec = synthesize_bytes_repr(symbol, name, usage);
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_type.clone(),
            size: dec.byte_size,
            align: dec.align,
            is_copy: dec.is_copy,
        };
        if seen_symbols.insert(format!("bytes:{symbol}")) {
            plan.bytes_reprs.push(dec);
        }
        return info;
    }

    // Family 1: Explicit machine integers or dimensional/financial types
    if let Some(explicit_iv) = explicit_int_interval(name) {
        let effective_iv = interval.unwrap_or(explicit_iv);
        let dec = synthesize_int_repr(symbol, name, Some(effective_iv), false, false);
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_int.rust_type_name().to_string(),
            size: dec.byte_size,
            align: dec.align,
            is_copy: true,
        };
        if seen_symbols.insert(format!("int:{symbol}")) {
            plan.int_reprs.push(dec);
        }
        return info;
    }

    if is_dimensional_type_name(name) {
        let is_fin = is_financial_dimension_name(name);
        let dec = synthesize_int_repr(symbol, name, interval, is_fin, true);
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_int.rust_type_name().to_string(),
            size: dec.byte_size,
            align: dec.align,
            is_copy: true,
        };
        if seen_symbols.insert(format!("int:{symbol}")) {
            plan.int_reprs.push(dec);
        }
        return info;
    }

    // Named primitives / structs / enums
    if matches!(name, "Bool" | "bool") {
        return ResolvedTypeInfo {
            rust_type: "bool".to_string(),
            size: 1,
            align: 1,
            is_copy: true,
        };
    }
    if matches!(name, "Unit" | "()") {
        return ResolvedTypeInfo {
            rust_type: "()".to_string(),
            size: 0,
            align: 1,
            is_copy: true,
        };
    }
    if let Some((size, align, is_copy)) = struct_size_cache.get(name) {
        return ResolvedTypeInfo {
            rust_type: name.to_string(),
            size: *size,
            align: *align,
            is_copy: *is_copy,
        };
    }
    if let Some(en) = enums.get(name) {
        let tag = if en.variants.len() <= 256 { 1 } else { 2 };
        return ResolvedTypeInfo {
            rust_type: name.to_string(),
            size: tag,
            align: tag,
            is_copy: true,
        };
    }
    if let Some(rec) = records.get(name) {
        let approx = rec.fields.len().saturating_mul(8).max(8);
        return ResolvedTypeInfo {
            rust_type: name.to_string(),
            size: approx,
            align: 8,
            is_copy: false,
        };
    }

    // Fallback: respect zone for unknown collection names
    if matches!(name, "Map" | "BTreeMap") {
        let dec = synthesize_collection_repr(
            symbol,
            name,
            CollectionKind::Map,
            "i64",
            Some("i64"),
            None,
            zone,
        );
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_type.clone(),
            size: 24,
            align: 8,
            is_copy: false,
        };
        if seen_symbols.insert(format!("col:{symbol}")) {
            plan.collection_reprs.push(dec);
        }
        return info;
    }

    ResolvedTypeInfo {
        rust_type: name.to_string(),
        size: 8,
        align: 8,
        is_copy: false,
    }
}

fn classify_generic_type(
    symbol: &str,
    name: &str,
    args: &[Type],
    interval: Option<ValueInterval>,
    zone: MemoryZone,
    records: &BTreeMap<String, &RecordDecl>,
    enums: &BTreeMap<String, &EnumDecl>,
    struct_size_cache: &BTreeMap<String, (usize, usize, bool)>,
    plan: &mut TypeReprPlan,
    seen_symbols: &mut BTreeSet<String>,
) -> ResolvedTypeInfo {
    let gift_str = Type::Generic {
        name: name.to_string(),
        args: args.to_vec(),
    }
    .to_gift_string();

    // Family 1: Quantity<Dim> / Int<Lo, Hi>
    if matches!(name, "Quantity" | "Unit") {
        let dim_name = args.first().map(Type::as_str).unwrap_or("Unit");
        let is_fin = is_financial_dimension_name(dim_name);
        let dec = synthesize_int_repr(symbol, &gift_str, interval, is_fin, true);
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_int.rust_type_name().to_string(),
            size: dec.byte_size,
            align: dec.align,
            is_copy: true,
        };
        if seen_symbols.insert(format!("int:{symbol}")) {
            plan.int_reprs.push(dec);
        }
        return info;
    }

    // Family 2: Decimal<S>
    if name == "Decimal" {
        let scale = args.first().and_then(parse_const_u8_type_arg);
        let dec = synthesize_decimal_repr(symbol, &gift_str, scale, interval);
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_type.clone(),
            size: dec.byte_size,
            align: dec.align,
            is_copy: true,
        };
        if seen_symbols.insert(format!("dec:{symbol}")) {
            plan.decimal_reprs.push(dec);
        }
        return info;
    }

    // Family 3: BoundedStr<N> / Text<N> / Str<N>
    if matches!(name, "BoundedStr" | "Text" | "Str") {
        let cap = args.first().and_then(parse_const_usize_type_arg);
        let usage = match cap {
            Some(n) => TextUsage::BoundedOwned { max_bytes: n },
            None => TextUsage::UnboundedOwned,
        };
        let dec = synthesize_text_repr(symbol, &gift_str, usage);
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_type.clone(),
            size: dec.byte_size,
            align: dec.align,
            is_copy: dec.is_sso_inlined,
        };
        if seen_symbols.insert(format!("text:{symbol}")) {
            plan.text_reprs.push(dec);
        }
        return info;
    }

    // Family 4: Bytes<N> / FixedBytes<N>
    if matches!(name, "Bytes" | "FixedBytes") {
        let cap = args.first().and_then(parse_const_usize_type_arg);
        let usage = match cap {
            Some(n) => BytesUsage::FixedBounded { cap: n },
            None => BytesUsage::LargeStream,
        };
        let dec = synthesize_bytes_repr(symbol, &gift_str, usage);
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_type.clone(),
            size: dec.byte_size,
            align: dec.align,
            is_copy: dec.is_copy,
        };
        if seen_symbols.insert(format!("bytes:{symbol}")) {
            plan.bytes_reprs.push(dec);
        }
        return info;
    }

    // Family 7: Collections (Map / BoundedMap / BTreeMap / Set / BoundedSet / BTreeSet / Vec / BoundedVec)
    if matches!(name, "Map" | "BoundedMap" | "BTreeMap") {
        let k = args
            .first()
            .map(Type::to_rust_string)
            .unwrap_or_else(|| "i64".to_string());
        let v = args
            .get(1)
            .map(Type::to_rust_string)
            .unwrap_or_else(|| "i64".to_string());
        let cap = args.get(2).and_then(parse_const_usize_type_arg);
        let dec = synthesize_collection_repr(
            symbol,
            &gift_str,
            CollectionKind::Map,
            &k,
            Some(&v),
            cap,
            zone,
        );
        let size = match dec.repr {
            CollectionPhysicalRepr::SmallLinearMap { cap: c } => {
                c.saturating_mul(16).saturating_add(8)
            }
            CollectionPhysicalRepr::BoundedMap { cap: c } => c.saturating_mul(16).saturating_add(8),
            _ => 24,
        };
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_type.clone(),
            size,
            align: 8,
            is_copy: false,
        };
        if seen_symbols.insert(format!("col:{symbol}")) {
            plan.collection_reprs.push(dec);
        }
        return info;
    }

    if matches!(name, "Set" | "BoundedSet" | "BTreeSet") {
        let elem = args
            .first()
            .map(Type::to_rust_string)
            .unwrap_or_else(|| "i64".to_string());
        let cap = args.get(1).and_then(parse_const_usize_type_arg);
        let dec = synthesize_collection_repr(
            symbol,
            &gift_str,
            CollectionKind::Set,
            &elem,
            None,
            cap,
            zone,
        );
        let size = match dec.repr {
            CollectionPhysicalRepr::SmallLinearSet { cap: c } => {
                c.saturating_mul(8).saturating_add(8)
            }
            CollectionPhysicalRepr::BoundedSet { cap: c } => c.saturating_mul(8).saturating_add(8),
            _ => 24,
        };
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_type.clone(),
            size,
            align: 8,
            is_copy: false,
        };
        if seen_symbols.insert(format!("col:{symbol}")) {
            plan.collection_reprs.push(dec);
        }
        return info;
    }

    if matches!(name, "Vec" | "BoundedVec") {
        let elem = args
            .first()
            .map(Type::to_rust_string)
            .unwrap_or_else(|| "i64".to_string());
        let cap = args.get(1).and_then(parse_const_usize_type_arg);
        let dec = synthesize_collection_repr(
            symbol,
            &gift_str,
            CollectionKind::Vec,
            &elem,
            None,
            cap,
            zone,
        );
        let info = ResolvedTypeInfo {
            rust_type: dec.rust_type.clone(),
            size: 24,
            align: 8,
            is_copy: false,
        };
        if seen_symbols.insert(format!("col:{symbol}")) {
            plan.collection_reprs.push(dec);
        }
        return info;
    }

    // Option<T> / Result<T, E> niche-aware layout
    if name == "Option"
        && let Some(inner) = args.first()
    {
        let inner_info = classify_and_record_type(
            &format!("{symbol}.some"),
            inner,
            interval,
            zone,
            records,
            enums,
            struct_size_cache,
            plan,
            seen_symbols,
        );
        let has_niche = matches!(inner, Type::Bool)
            || inner_info.rust_type == "bool"
            || inner_info.rust_type == "String"
            || inner_info.rust_type.starts_with("Box<")
            || inner_info.rust_type.starts_with('&');
        let size = if has_niche {
            inner_info.size
        } else {
            align_up(
                align_up(1, inner_info.align).saturating_add(inner_info.size),
                inner_info.align,
            )
        };
        return ResolvedTypeInfo {
            rust_type: format!("Option<{}>", inner_info.rust_type),
            size,
            align: inner_info.align,
            is_copy: inner_info.is_copy,
        };
    }

    ResolvedTypeInfo {
        rust_type: gift_str,
        size: 24,
        align: 8,
        is_copy: false,
    }
}

fn match_named_time_kind(name: &str) -> Option<TimeKind> {
    match name {
        "Duration" | "Instant" | "MonotonicTime" | "MonotonicNs" | "Elapsed" | "TimestampNs" => {
            Some(TimeKind::MonotonicUnsignedNs)
        }
        "SignedDuration" | "EpochNs" | "Timestamp" | "TimestampI128" => {
            Some(TimeKind::MonotonicSignedNs)
        }
        "CivilDate" | "CalendarDate" | "Date" | "LocalDate" => Some(TimeKind::CivilDate),
        "CivilDateTime" | "DateTime" | "LocalDateTime" => Some(TimeKind::CivilDateTime),
        "ZonedDateTime" | "Zoned" | "JiffZoned" => Some(TimeKind::CivilZoned),
        _ => None,
    }
}

fn explicit_int_interval(name: &str) -> Option<ValueInterval> {
    match name {
        "U8" | "u8" => Some(ValueInterval::new(0, i128::from(u8::MAX))),
        "U16" | "u16" => Some(ValueInterval::new(0, i128::from(u16::MAX))),
        "U32" | "u32" => Some(ValueInterval::new(0, i128::from(u32::MAX))),
        "U64" | "u64" => Some(ValueInterval::new(0, i128::from(u64::MAX))),
        "I8" | "i8" => Some(ValueInterval::new(i128::from(i8::MIN), i128::from(i8::MAX))),
        "I16" | "i16" => Some(ValueInterval::new(
            i128::from(i16::MIN),
            i128::from(i16::MAX),
        )),
        "I32" | "i32" => Some(ValueInterval::new(
            i128::from(i32::MIN),
            i128::from(i32::MAX),
        )),
        "I64" | "i64" => Some(ValueInterval::new(I64_MIN_I128, I64_MAX_I128)),
        "I128" | "i128" => Some(ValueInterval::new(i128::MIN, i128::MAX)),
        _ => None,
    }
}

fn parse_const_usize_type_arg(ty: &Type) -> Option<usize> {
    match ty {
        Type::Named(s) => s.trim().parse::<usize>().ok(),
        _ => None,
    }
}

fn parse_const_u8_type_arg(ty: &Type) -> Option<u8> {
    match ty {
        Type::Named(s) => s.trim().parse::<u8>().ok(),
        _ => None,
    }
}

// ============================================================================
// Design & Function Body Analysis
// ============================================================================

fn analyze_design(
    design: &DesignDecl,
    intervals: &mut BTreeMap<String, ValueInterval>,
    plan: &mut TypeReprPlan,
    seen_symbols: &mut BTreeSet<String>,
) {
    let empty_records = BTreeMap::new();
    let empty_enums = BTreeMap::new();
    let empty_cache = BTreeMap::new();

    for st in &design.states {
        let sym = format!("{}.{}", design.name, st.name);
        let iv = ValueInterval::point(st.init);
        intervals.insert(sym.clone(), iv);
        let _ = classify_and_record_type(
            &sym,
            &st.ty,
            Some(iv),
            MemoryZone::ZoneA,
            &empty_records,
            &empty_enums,
            &empty_cache,
            plan,
            seen_symbols,
        );
    }

    for tr in &design.transitions {
        let mut guard_bounds: BTreeMap<String, ValueInterval> = BTreeMap::new();
        if let Some(guard) = &tr.guard {
            extract_guard_intervals(guard, &mut guard_bounds);
            scan_expr_literals(
                &format!("{}.{}", design.name, tr.cmd_name),
                guard,
                plan,
                seen_symbols,
            );
        }
        let param_sym = format!("{}.{}.{}", design.name, tr.cmd_name, tr.param_name);
        let iv = guard_bounds.get(&tr.param_name).copied();
        if let Some(bound) = iv {
            intervals.insert(param_sym.clone(), bound);
        }
        let _ = classify_and_record_type(
            &param_sym,
            &tr.param_ty,
            iv,
            MemoryZone::ZoneA,
            &empty_records,
            &empty_enums,
            &empty_cache,
            plan,
            seen_symbols,
        );
        for (field, expr) in &tr.updates {
            scan_expr_literals(
                &format!("{}.{}.{}", design.name, tr.cmd_name, field),
                expr,
                plan,
                seen_symbols,
            );
        }
    }
}

fn analyze_function(
    func: &FnDecl,
    zone: MemoryZone,
    intervals: &mut BTreeMap<String, ValueInterval>,
    plan: &mut TypeReprPlan,
    seen_symbols: &mut BTreeSet<String>,
) {
    let empty_records = BTreeMap::new();
    let empty_enums = BTreeMap::new();
    let empty_cache = BTreeMap::new();

    let mut local_bounds: BTreeMap<String, ValueInterval> = BTreeMap::new();
    collect_block_guard_intervals(&func.body, &mut local_bounds);

    for param in &func.params {
        let sym = format!("{}.{}", func.name, param.name);
        let iv = local_bounds.get(&param.name).copied();
        if let Some(bound) = iv {
            intervals.insert(sym.clone(), bound);
        }
        let _ = classify_and_record_type(
            &sym,
            &param.ty,
            iv,
            zone,
            &empty_records,
            &empty_enums,
            &empty_cache,
            plan,
            seen_symbols,
        );
    }

    let ret_sym = format!("{}.return", func.name);
    let _ = classify_and_record_type(
        &ret_sym,
        &func.ret_ty,
        None,
        zone,
        &empty_records,
        &empty_enums,
        &empty_cache,
        plan,
        seen_symbols,
    );

    scan_block(&func.name, &func.body, zone, intervals, plan, seen_symbols);
}

fn scan_block(
    owner: &str,
    block: &Block,
    zone: MemoryZone,
    intervals: &mut BTreeMap<String, ValueInterval>,
    plan: &mut TypeReprPlan,
    seen_symbols: &mut BTreeSet<String>,
) {
    let empty_records = BTreeMap::new();
    let empty_enums = BTreeMap::new();
    let empty_cache = BTreeMap::new();

    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            } => {
                let sym = format!("{owner}.{name}");
                match value {
                    Expr::IntLit(v) => {
                        let iv = ValueInterval::point(*v);
                        intervals.insert(sym.clone(), iv);
                        let t = ty.as_ref().unwrap_or(&Type::Int);
                        let _ = classify_and_record_type(
                            &sym,
                            t,
                            Some(iv),
                            zone,
                            &empty_records,
                            &empty_enums,
                            &empty_cache,
                            plan,
                            seen_symbols,
                        );
                    }
                    Expr::DecimalLit {
                        raw,
                        mantissa,
                        scale,
                    } => {
                        let dec = synthesize_decimal_repr(
                            &sym,
                            raw,
                            Some(*scale),
                            Some(ValueInterval::point(*mantissa)),
                        );
                        if seen_symbols.insert(format!("dec:{sym}")) {
                            plan.decimal_reprs.push(dec);
                        }
                    }
                    Expr::StrLit(s) => {
                        // Immutable `let` string literal -> &'static str unless bounded type annotation requested.
                        let usage = if let Some(Type::Generic { name: tn, args }) = ty {
                            if matches!(tn.as_str(), "BoundedStr" | "Text" | "Str") {
                                let cap = args
                                    .first()
                                    .and_then(parse_const_usize_type_arg)
                                    .unwrap_or(s.len());
                                TextUsage::BoundedOwned { max_bytes: cap }
                            } else {
                                TextUsage::CompileTimeConst
                            }
                        } else {
                            TextUsage::CompileTimeConst
                        };
                        let dec = synthesize_text_repr(&sym, "Text", usage);
                        if seen_symbols.insert(format!("text:{sym}")) {
                            plan.text_reprs.push(dec);
                        }
                    }
                    Expr::DurationLit { raw, millis } => {
                        let kind = if *millis >= 0 {
                            TimeKind::MonotonicUnsignedNs
                        } else {
                            TimeKind::MonotonicSignedNs
                        };
                        let dec = synthesize_time_repr(&sym, raw, kind);
                        if seen_symbols.insert(format!("time:{sym}")) {
                            plan.time_reprs.push(dec);
                        }
                    }
                    other => {
                        if let Some(annotated_ty) = ty {
                            let _ = classify_and_record_type(
                                &sym,
                                annotated_ty,
                                None,
                                zone,
                                &empty_records,
                                &empty_enums,
                                &empty_cache,
                                plan,
                                seen_symbols,
                            );
                        }
                        scan_expr_literals(&sym, other, plan, seen_symbols);
                    }
                }
            }
            Stmt::Var {
                name, ty, value, ..
            } => {
                let sym = format!("{owner}.{name}");
                match value {
                    Expr::StrLit(s) => {
                        let cap = ty
                            .as_ref()
                            .and_then(|t| match t {
                                Type::Generic { args, .. } => {
                                    args.first().and_then(parse_const_usize_type_arg)
                                }
                                _ => None,
                            })
                            .unwrap_or(s.len());
                        let dec = synthesize_text_repr(
                            &sym,
                            "Text",
                            TextUsage::BoundedOwned { max_bytes: cap },
                        );
                        if seen_symbols.insert(format!("text:{sym}")) {
                            plan.text_reprs.push(dec);
                        }
                    }
                    other => {
                        if let Some(annotated_ty) = ty {
                            let _ = classify_and_record_type(
                                &sym,
                                annotated_ty,
                                None,
                                zone,
                                &empty_records,
                                &empty_enums,
                                &empty_cache,
                                plan,
                                seen_symbols,
                            );
                        }
                        scan_expr_literals(&sym, other, plan, seen_symbols);
                    }
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let sym = format!("{owner}.{var}");
                if let (Expr::IntLit(lo), Expr::IntLit(hi_excl)) = (start, end) {
                    let iv = ValueInterval::half_open(*lo, *hi_excl);
                    intervals.insert(sym.clone(), iv);
                    let dec = synthesize_int_repr(&sym, "Int", Some(iv), false, false);
                    if seen_symbols.insert(format!("int:{sym}")) {
                        plan.int_reprs.push(dec);
                    }
                }
                scan_block(owner, body, zone, intervals, plan, seen_symbols);
            }
            Stmt::Assign { value, .. } | Stmt::Return { value, .. } => {
                scan_expr_literals(owner, value, plan, seen_symbols);
            }
            Stmt::Expr { expr, .. } => {
                scan_expr_literals(owner, expr, plan, seen_symbols);
            }
        }
    }

    if let Some(tail) = &block.tail {
        scan_expr_literals(owner, tail, plan, seen_symbols);
    }
}

fn scan_expr_literals(
    owner: &str,
    expr: &Expr,
    plan: &mut TypeReprPlan,
    seen_symbols: &mut BTreeSet<String>,
) {
    match expr {
        Expr::DecimalLit {
            raw,
            mantissa,
            scale,
        } => {
            let sym = format!("{owner}.dec_{raw}");
            if seen_symbols.insert(format!("dec:{sym}")) {
                plan.decimal_reprs.push(synthesize_decimal_repr(
                    &sym,
                    raw,
                    Some(*scale),
                    Some(ValueInterval::point(*mantissa)),
                ));
            }
        }
        Expr::DurationLit { raw, millis } => {
            let sym = format!("{owner}.dur_{raw}");
            let kind = if *millis >= 0 {
                TimeKind::MonotonicUnsignedNs
            } else {
                TimeKind::MonotonicSignedNs
            };
            if seen_symbols.insert(format!("time:{sym}")) {
                plan.time_reprs.push(synthesize_time_repr(&sym, raw, kind));
            }
        }
        Expr::StrLit(s) => {
            let sym = format!("{owner}.str_{}", s.len());
            if seen_symbols.insert(format!("text:{sym}")) {
                plan.text_reprs.push(synthesize_text_repr(
                    &sym,
                    "Text",
                    TextUsage::CompileTimeConst,
                ));
            }
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            scan_expr_literals(owner, inner, plan, seen_symbols);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            scan_expr_literals(owner, lhs, plan, seen_symbols);
            scan_expr_literals(owner, rhs, plan, seen_symbols);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            scan_expr_literals(owner, cond, plan, seen_symbols);
            scan_expr_literals(owner, then_expr, plan, seen_symbols);
            scan_expr_literals(owner, else_expr, plan, seen_symbols);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                scan_expr_literals(owner, arg, plan, seen_symbols);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, v) in fields {
                scan_expr_literals(owner, v, plan, seen_symbols);
            }
        }
        Expr::FieldAccess { target, .. } => {
            scan_expr_literals(owner, target, plan, seen_symbols);
        }
        Expr::Match { scrutinee, arms } => {
            scan_expr_literals(owner, scrutinee, plan, seen_symbols);
            for arm in arms {
                scan_expr_literals(owner, &arm.body, plan, seen_symbols);
            }
        }
        Expr::Block(b) => {
            for s in &b.stmts {
                match s {
                    Stmt::Let { value, .. }
                    | Stmt::Var { value, .. }
                    | Stmt::Assign { value, .. }
                    | Stmt::Return { value, .. } => {
                        scan_expr_literals(owner, value, plan, seen_symbols);
                    }
                    Stmt::Expr { expr: e, .. } => {
                        scan_expr_literals(owner, e, plan, seen_symbols);
                    }
                    Stmt::For {
                        start, end, body, ..
                    } => {
                        scan_expr_literals(owner, start, plan, seen_symbols);
                        scan_expr_literals(owner, end, plan, seen_symbols);
                        if let Some(t) = &body.tail {
                            scan_expr_literals(owner, t, plan, seen_symbols);
                        }
                    }
                }
            }
            if let Some(t) = &b.tail {
                scan_expr_literals(owner, t, plan, seen_symbols);
            }
        }
        Expr::IntLit(_) | Expr::BoolLit(_) | Expr::Var(_) | Expr::EnumVariant { .. } => {}
    }
}

fn collect_block_guard_intervals(block: &Block, out: &mut BTreeMap<String, ValueInterval>) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Expr {
                expr: Expr::If { cond, .. },
                ..
            }
            | Stmt::Return {
                value: Expr::If { cond, .. },
                ..
            } => extract_guard_intervals(cond, out),
            _ => {}
        }
    }
    if let Some(tail) = &block.tail
        && let Expr::If { cond, .. } = tail.as_ref()
    {
        extract_guard_intervals(cond, out);
    }
}

/// Extracts simple linear bounds (`x >= lo`, `x > lo`, `x <= hi`, `x < hi`) from guard expressions.
fn extract_guard_intervals(expr: &Expr, out: &mut BTreeMap<String, ValueInterval>) {
    match expr {
        Expr::BinOp {
            op: BinOp::And,
            lhs,
            rhs,
        } => {
            extract_guard_intervals(lhs, out);
            extract_guard_intervals(rhs, out);
        }
        Expr::BinOp { op, lhs, rhs } => {
            if let (Expr::Var(var), Expr::IntLit(k)) = (lhs.as_ref(), rhs.as_ref()) {
                let bound = match op {
                    BinOp::Ge => Some(ValueInterval::new(*k, i128::MAX)),
                    BinOp::Gt => Some(ValueInterval::new(k.saturating_add(1), i128::MAX)),
                    BinOp::Le => Some(ValueInterval::new(i128::MIN, *k)),
                    BinOp::Lt => Some(ValueInterval::new(i128::MIN, k.saturating_sub(1))),
                    BinOp::Eq => Some(ValueInterval::point(*k)),
                    _ => None,
                };
                if let Some(iv) = bound {
                    merge_guard_bound(out, var, iv);
                }
            } else if let (Expr::IntLit(k), Expr::Var(var)) = (lhs.as_ref(), rhs.as_ref()) {
                let bound = match op {
                    BinOp::Le => Some(ValueInterval::new(*k, i128::MAX)),
                    BinOp::Lt => Some(ValueInterval::new(k.saturating_add(1), i128::MAX)),
                    BinOp::Ge => Some(ValueInterval::new(i128::MIN, *k)),
                    BinOp::Gt => Some(ValueInterval::new(i128::MIN, k.saturating_sub(1))),
                    BinOp::Eq => Some(ValueInterval::point(*k)),
                    _ => None,
                };
                if let Some(iv) = bound {
                    merge_guard_bound(out, var, iv);
                }
            }
        }
        _ => {}
    }
}

fn merge_guard_bound(
    out: &mut BTreeMap<String, ValueInterval>,
    var: &str,
    incoming: ValueInterval,
) {
    if let Some(existing) = out.get(var).copied() {
        let merged = existing.intersect(incoming);
        if !merged.is_empty() {
            out.insert(var.to_string(), merged);
        }
    } else {
        out.insert(var.to_string(), incoming);
    }
}

// ============================================================================
// Unit Tests Covering All 8 Data Type Families
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EffectDecl, Param, RecordField, Span};

    fn empty_program() -> Program {
        Program {
            module: None,
            uses: Vec::new(),
            records: Vec::new(),
            enums: Vec::new(),
            specs: Vec::new(),
            effects: Vec::new(),
            designs: Vec::new(),
            functions: Vec::new(),
        }
    }

    #[test]
    fn family1_integers_and_dimensions_optimal_width_and_defaults() {
        // Narrow interval -> u8 / u16 / i32 / u64 / i64 / i128
        let pct = synthesize_int_repr(
            "Percent",
            "Int",
            Some(ValueInterval::new(0, 100)),
            false,
            true,
        );
        assert_eq!(pct.rust_int, OptimalRustInt::U8);
        assert!(pct.repr_transparent);
        assert!(pct.rust_type.contains("#[repr(transparent)]"));
        assert!(pct.rust_type.contains("(u8)"));

        let port = synthesize_int_repr(
            "Port",
            "Int",
            Some(ValueInterval::new(0, 65535)),
            false,
            true,
        );
        assert_eq!(port.rust_int, OptimalRustInt::U16);
        assert_eq!(port.byte_size, 2);

        let delta = synthesize_int_repr(
            "Delta",
            "Int",
            Some(ValueInterval::new(-50_000, 50_000)),
            false,
            false,
        );
        assert_eq!(delta.rust_int, OptimalRustInt::I32);

        let big_u = synthesize_int_repr(
            "Counter",
            "Int",
            Some(ValueInterval::new(0, 10_000_000_000)),
            false,
            false,
        );
        assert_eq!(big_u.rust_int, OptimalRustInt::U64);

        // Unbounded Int defaults to i64 (prevents 2.1B i32 overflow)
        let unbounded = synthesize_int_repr("general_count", "Int", None, false, false);
        assert_eq!(unbounded.rust_int, OptimalRustInt::I64);
        assert_eq!(unbounded.rust_type, "i64");

        // Financial dimension defaults to i128 + #[repr(transparent)]
        let usd = synthesize_int_repr("Usd", "Quantity<Usd>", None, true, true);
        assert_eq!(usd.rust_int, OptimalRustInt::I128);
        assert!(usd.repr_transparent);
        assert_eq!(usd.byte_size, 16);
    }

    #[test]
    fn family2_decimal_scaled_i64_downgrade_and_wide_fallback() {
        // Narrow interval + small precision -> 8-byte ScaledI64
        let narrow = synthesize_decimal_repr(
            "price",
            "Decimal<2>",
            Some(2),
            Some(ValueInterval::new(0, 1_000_000)),
        );
        assert_eq!(narrow.repr, DecimalPhysicalRepr::ScaledI64);
        assert_eq!(narrow.rust_type, "ScaledI64<2>");
        assert_eq!(narrow.byte_size, 8);

        // Large range beyond i64 -> 16-byte i128
        let wide = synthesize_decimal_repr(
            "national_debt",
            "Decimal<4>",
            Some(4),
            Some(ValueInterval::new(0, i128::from(i64::MAX) * 10)),
        );
        assert_eq!(wide.repr, DecimalPhysicalRepr::ScaledI128);
        assert_eq!(wide.rust_type, "i128");
        assert_eq!(wide.byte_size, 16);

        // Very high precision -> rust_decimal::Decimal
        let ultra = synthesize_decimal_repr("fx_rate", "BigDecimal", Some(20), None);
        assert_eq!(ultra.repr, DecimalPhysicalRepr::RustDecimal);
        assert_eq!(ultra.rust_type, "rust_decimal::Decimal");
    }

    #[test]
    fn family3_text_static_sso_and_heap_selection() {
        let constant = synthesize_text_repr("GREETING", "Text", TextUsage::CompileTimeConst);
        assert_eq!(constant.repr, TextPhysicalRepr::StaticStr);
        assert_eq!(constant.rust_type, "&'static str");
        assert!(!constant.is_sso_inlined);

        let sso = synthesize_text_repr(
            "currency_code",
            "BoundedStr<16>",
            TextUsage::BoundedOwned { max_bytes: 16 },
        );
        assert_eq!(sso.repr, TextPhysicalRepr::BoundedStrSso { cap: 16 });
        assert_eq!(sso.rust_type, "BoundedStr<16>");
        assert!(sso.is_sso_inlined);

        let over_sso = synthesize_text_repr(
            "memo",
            "BoundedStr<64>",
            TextUsage::BoundedOwned { max_bytes: 64 },
        );
        assert_eq!(over_sso.repr, TextPhysicalRepr::OwnedString);
        assert_eq!(over_sso.rust_type, "String");
        assert!(!over_sso.is_sso_inlined);

        let shared = synthesize_text_repr("tenant_id", "SharedText", TextUsage::UnboundedShared);
        assert_eq!(shared.repr, TextPhysicalRepr::ArcStr);
        assert_eq!(shared.rust_type, "std::sync::Arc<str>");
    }

    #[test]
    fn family4_bytes_slice_fixed_array_and_zero_copy_stream() {
        let ro = synthesize_bytes_repr("header", "BytesView", BytesUsage::ReadOnlySlice);
        assert_eq!(ro.repr, BytesPhysicalRepr::BorrowedSlice);
        assert_eq!(ro.rust_type, "&[u8]");
        assert!(ro.is_copy);

        let hash =
            synthesize_bytes_repr("sha256", "Bytes<32>", BytesUsage::FixedBounded { cap: 32 });
        assert_eq!(hash.repr, BytesPhysicalRepr::FixedArray { cap: 32 });
        assert_eq!(hash.rust_type, "[u8; 32]");
        assert_eq!(hash.byte_size, 32);
        assert!(hash.is_copy);

        let stream = synthesize_bytes_repr("video_chunk", "Bytes", BytesUsage::LargeStream);
        assert_eq!(stream.repr, BytesPhysicalRepr::ZeroCopyChunk);
        assert_eq!(stream.rust_type, "bytes::Bytes");
        assert!(!stream.is_copy);
    }

    #[test]
    fn family5_enum_niche_and_zone_b_auto_boxing() {
        // Unit enum -> niche optimized
        let status = synthesize_enum_repr(
            "Status",
            &[
                EnumVariantSpec {
                    name: "Pending".to_string(),
                    payload_type: None,
                    payload_size: 0,
                    payload_align: 1,
                    has_niche: false,
                },
                EnumVariantSpec {
                    name: "Settled".to_string(),
                    payload_type: None,
                    payload_size: 0,
                    payload_align: 1,
                    has_niche: false,
                },
            ],
            MemoryZone::ZoneA,
        );
        assert!(status.niche_optimized);
        assert_eq!(status.optimized_enum_size, 1);
        assert_eq!(status.boxed_variant_count, 0);

        // Large outlier variant (> 64B && > 2 * median_size) in Zone B -> auto Box<LargeVariant>
        let variants = vec![
            EnumVariantSpec {
                name: "Ping".to_string(),
                payload_type: Some("u64".to_string()),
                payload_size: 8,
                payload_align: 8,
                has_niche: false,
            },
            EnumVariantSpec {
                name: "Ack".to_string(),
                payload_type: Some("u64".to_string()),
                payload_size: 8,
                payload_align: 8,
                has_niche: false,
            },
            EnumVariantSpec {
                name: "FullSnapshot".to_string(),
                payload_type: Some("SnapshotPayload".to_string()),
                payload_size: 256,
                payload_align: 8,
                has_niche: false,
            },
        ];

        let zone_b = synthesize_enum_repr("RpcMsg", &variants, MemoryZone::ZoneB);
        assert_eq!(zone_b.median_variant_size, 8);
        assert_eq!(zone_b.boxed_variant_count, 1);
        assert!(zone_b.variants[2].auto_boxed);
        assert_eq!(
            zone_b.variants[2].rust_payload_type.as_deref(),
            Some("Box<SnapshotPayload>")
        );
        assert!(zone_b.optimized_enum_size < zone_b.original_enum_size);

        // Same enum in Zone A MUST NOT box (zero-alloc invariant)
        let zone_a = synthesize_enum_repr("RpcMsg", &variants, MemoryZone::ZoneA);
        assert_eq!(zone_a.boxed_variant_count, 0);
        assert!(!zone_a.variants[2].auto_boxed);
    }

    #[test]
    fn family6_struct_zero_padding_and_small_auto_copy() {
        // Naive order: u8 (1) + [7 pad] + u64 (8) + u8 (1) + [7 pad] = 24B
        // Optimal order: u64 (8) + u8 (1) + u8 (1) + [6 pad] = 16B (8B saved, <=24B auto Copy)
        let fields = vec![
            (
                "flag_a".to_string(),
                "Bool".to_string(),
                "bool".to_string(),
                1,
                1,
                true,
            ),
            (
                "ts".to_string(),
                "U64".to_string(),
                "u64".to_string(),
                8,
                8,
                true,
            ),
            (
                "flag_b".to_string(),
                "Bool".to_string(),
                "bool".to_string(),
                1,
                1,
                true,
            ),
        ];
        let plan = synthesize_struct_repr("CompactEvent", &fields);
        assert_eq!(plan.original_size, 24);
        assert_eq!(plan.optimized_size, 16);
        assert_eq!(plan.padding_bytes_saved, 8);
        assert!(plan.auto_copy);
        assert!(plan.recommended_attrs.contains("Copy"));
        assert_eq!(plan.optimized_fields[0].name, "ts");
    }

    #[test]
    fn family7_collections_small_stack_map_vs_bounded_vs_btree() {
        // Bounded N <= 16 -> SmallLinearMap<K, V, N>
        let small = synthesize_collection_repr(
            "headers",
            "Map<BoundedStr<16>, Int, 8>",
            CollectionKind::Map,
            "BoundedStr<16>",
            Some("i64"),
            Some(8),
            MemoryZone::ZoneB,
        );
        assert_eq!(
            small.repr,
            CollectionPhysicalRepr::SmallLinearMap { cap: 8 }
        );
        assert_eq!(small.rust_type, "SmallLinearMap<BoundedStr<16>, i64, 8>");
        assert!(small.is_small_stack_map);

        // N > 16 in Zone A -> BoundedMap
        let zone_a_big = synthesize_collection_repr(
            "routing",
            "Map<U64, U64, 64>",
            CollectionKind::Map,
            "u64",
            Some("u64"),
            Some(64),
            MemoryZone::ZoneA,
        );
        assert_eq!(
            zone_a_big.repr,
            CollectionPhysicalRepr::BoundedMap { cap: 64 }
        );
        assert!(!zone_a_big.is_small_stack_map);

        // N > 16 in Zone B -> BTreeMap
        let zone_b_big = synthesize_collection_repr(
            "sessions",
            "Map<U64, String, 128>",
            CollectionKind::Map,
            "u64",
            Some("String"),
            Some(128),
            MemoryZone::ZoneB,
        );
        assert_eq!(zone_b_big.repr, CollectionPhysicalRepr::BTreeMap);
        assert_eq!(
            zone_b_big.rust_type,
            "std::collections::BTreeMap<u64, String>"
        );
    }

    #[test]
    fn family8_time_monotonic_ns_and_civil_jiff() {
        let mono_u = synthesize_time_repr("elapsed", "Duration", TimeKind::MonotonicUnsignedNs);
        assert_eq!(mono_u.rust_type, "u64");
        assert!(mono_u.repr_transparent);
        assert!(!mono_u.uses_jiff);

        let mono_i = synthesize_time_repr("epoch_ns", "EpochNs", TimeKind::MonotonicSignedNs);
        assert_eq!(mono_i.rust_type, "i128");
        assert!(!mono_i.uses_jiff);

        let civil_d = synthesize_time_repr("birthday", "CivilDate", TimeKind::CivilDate);
        assert_eq!(civil_d.rust_type, "jiff::civil::Date");
        assert!(civil_d.uses_jiff);

        let zoned = synthesize_time_repr("meeting", "ZonedDateTime", TimeKind::CivilZoned);
        assert_eq!(zoned.rust_type, "jiff::Zoned");
        assert!(zoned.uses_jiff);
    }

    #[test]
    fn end_to_end_program_synthesizes_all_8_families_and_counters() {
        let mut prog = empty_program();
        // Add an effect so program runs in Zone B (enabling enum auto-boxing & BTreeMap)
        prog.effects.push(EffectDecl {
            name: "Audit".to_string(),
            ops: Vec::new(),
            span: Span::zero(),
        });

        // Record covering: padded struct <=24B Copy, financial Usd, Decimal<2>, SSO Text,
        // fixed Bytes<32>, small Map<=16, large Map>16, monotonic Duration, civil ZonedDateTime.
        prog.records.push(RecordDecl {
            name: "TinyHeader".to_string(),
            fields: vec![
                RecordField {
                    name: "ok".to_string(),
                    ty: Type::Bool,
                    span: Span::zero(),
                },
                RecordField {
                    name: "seq".to_string(),
                    ty: Type::Named("U64".to_string()),
                    span: Span::zero(),
                },
                RecordField {
                    name: "ver".to_string(),
                    ty: Type::Named("U8".to_string()),
                    span: Span::zero(),
                },
            ],
            span: Span::zero(),
        });

        prog.records.push(RecordDecl {
            name: "OrderEnvelope".to_string(),
            fields: vec![
                RecordField {
                    name: "amount_usd".to_string(),
                    ty: Type::Named("Usd".to_string()),
                    span: Span::zero(),
                },
                RecordField {
                    name: "unit_price".to_string(),
                    ty: Type::Generic {
                        name: "Decimal".to_string(),
                        args: vec![Type::Named("2".to_string())],
                    },
                    span: Span::zero(),
                },
                RecordField {
                    name: "ticker".to_string(),
                    ty: Type::Generic {
                        name: "BoundedStr".to_string(),
                        args: vec![Type::Named("12".to_string())],
                    },
                    span: Span::zero(),
                },
                RecordField {
                    name: "digest".to_string(),
                    ty: Type::Generic {
                        name: "Bytes".to_string(),
                        args: vec![Type::Named("32".to_string())],
                    },
                    span: Span::zero(),
                },
                RecordField {
                    name: "tags".to_string(),
                    ty: Type::Generic {
                        name: "Map".to_string(),
                        args: vec![
                            Type::Named("U64".to_string()),
                            Type::Named("U64".to_string()),
                            Type::Named("8".to_string()),
                        ],
                    },
                    span: Span::zero(),
                },
                RecordField {
                    name: "ledger".to_string(),
                    ty: Type::Generic {
                        name: "Map".to_string(),
                        args: vec![
                            Type::Named("U64".to_string()),
                            Type::Named("U64".to_string()),
                            Type::Named("64".to_string()),
                        ],
                    },
                    span: Span::zero(),
                },
                RecordField {
                    name: "ttl".to_string(),
                    ty: Type::Named("Duration".to_string()),
                    span: Span::zero(),
                },
                RecordField {
                    name: "settle_date".to_string(),
                    ty: Type::Named("CivilDate".to_string()),
                    span: Span::zero(),
                },
            ],
            span: Span::zero(),
        });

        // Enum with large outlier payload in Zone B -> auto-boxed
        prog.enums.push(EnumDecl {
            name: "WireFrame".to_string(),
            variants: vec![
                "Empty".to_string(),
                "Heartbeat(U64)".to_string(),
                "Bulk([u8; 128])".to_string(),
            ],
            span: Span::zero(),
        });

        // Function with loop interval, DecimalLit, StrLit constant, and DurationLit
        prog.functions.push(FnDecl {
            name: "process".to_string(),
            type_params: Vec::new(),
            params: vec![Param {
                name: "count".to_string(),
                ty: Type::Int,
                span: Span::zero(),
            }],
            ret_ty: Type::Int,
            effects: BTreeSet::from(["Audit".to_string()]),
            body: Block {
                stmts: vec![
                    Stmt::Let {
                        name: "banner".to_string(),
                        ty: None,
                        value: Expr::StrLit("GIFT-V1".to_string()),
                        span: Span::zero(),
                    },
                    Stmt::Let {
                        name: "fee".to_string(),
                        ty: None,
                        value: Expr::DecimalLit {
                            raw: "12.50d".to_string(),
                            mantissa: 1250,
                            scale: 2,
                        },
                        span: Span::zero(),
                    },
                    Stmt::For {
                        var: "i".to_string(),
                        start: Expr::IntLit(0),
                        end: Expr::IntLit(100),
                        body: Block {
                            stmts: Vec::new(),
                            tail: None,
                            span: Span::zero(),
                        },
                        span: Span::zero(),
                    },
                ],
                tail: Some(Box::new(Expr::DurationLit {
                    raw: "500ms".to_string(),
                    millis: 500,
                })),
                span: Span::zero(),
            },
            span: Span::zero(),
        });

        let plan = synthesize_p1_type_representations(&prog);
        assert_eq!(plan.default_zone, MemoryZone::ZoneB);
        assert!(plan.narrowed_integers >= 2);
        assert_eq!(plan.scaled_i64_decimals, 2);
        assert_eq!(plan.sso_strings_inlined, 1);
        assert_eq!(plan.zero_copy_bytes_count, 1);
        assert_eq!(plan.auto_boxed_enum_variants, 1);
        assert_eq!(plan.struct_padding_bytes_saved, 8);
        assert_eq!(plan.auto_copy_structs, 1);
        assert_eq!(plan.small_stack_maps, 1);
        assert_eq!(plan.monotonic_ns_times, 2);
        assert_eq!(plan.civil_jiff_times, 1);
    }
}
