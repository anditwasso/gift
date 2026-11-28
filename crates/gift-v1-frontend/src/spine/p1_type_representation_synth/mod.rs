//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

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

mod ast_analysis;
mod body_analysis;
mod family_synth;
mod types;

#[cfg(test)]
mod tests;

pub use ast_analysis::synthesize_p1_type_representations;
pub use family_synth::{
    is_dimensional_type_name, is_financial_dimension_name, synthesize_bytes_repr,
    synthesize_collection_repr, synthesize_decimal_repr, synthesize_enum_repr, synthesize_int_repr,
    synthesize_struct_repr, synthesize_text_repr, synthesize_time_repr,
};
pub use types::{
    BytesPhysicalRepr, BytesReprDecision, BytesUsage, CollectionKind, CollectionPhysicalRepr,
    CollectionReprDecision, DEFAULT_ZONE_A_COLLECTION_CAP, DecimalPhysicalRepr,
    DecimalReprDecision, ENUM_BOX_THRESHOLD_BYTES, EnumReprDecision, EnumVariantRepr,
    EnumVariantSpec, IntReprDecision, MemoryZone, SCALED_I64_MAX_SCALE,
    SMALL_COPY_STRUCT_MAX_BYTES, SMALL_FIXED_BYTES_MAX_CAP, SMALL_STACK_COLLECTION_MAX_CAP,
    SSO_TEXT_MAX_BYTES, StructReprDecision, SynthFieldLayout, TextPhysicalRepr, TextReprDecision,
    TextUsage, TimeKind, TimeReprDecision, TypeReprPlan,
};
