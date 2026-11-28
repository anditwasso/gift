//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Data types, constants, memory zones, and [`TypeReprPlan`] definitions for
//! P-1 physical type representation synthesis.

use crate::omega_bitwidth_synth::{OptimalRustInt, ValueInterval};
use serde::{Deserialize, Serialize};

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

pub(super) const I64_MIN_I128: i128 = i64::MIN as i128;
pub(super) const I64_MAX_I128: i128 = i64::MAX as i128;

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
