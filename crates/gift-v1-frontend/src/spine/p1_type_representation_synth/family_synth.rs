//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Per-family physical representation synthesis rules (pure functions covering
//! all 8 Gift data type families).

use super::types::{
    BytesPhysicalRepr, BytesReprDecision, BytesUsage, CollectionKind, CollectionPhysicalRepr,
    CollectionReprDecision, DEFAULT_ZONE_A_COLLECTION_CAP, DecimalPhysicalRepr,
    DecimalReprDecision, ENUM_BOX_THRESHOLD_BYTES, EnumReprDecision, EnumVariantRepr,
    EnumVariantSpec, I64_MAX_I128, I64_MIN_I128, IntReprDecision, MemoryZone,
    SCALED_I64_MAX_SCALE, SMALL_COPY_STRUCT_MAX_BYTES, SMALL_FIXED_BYTES_MAX_CAP,
    SMALL_STACK_COLLECTION_MAX_CAP, SSO_TEXT_MAX_BYTES, StructReprDecision, SynthFieldLayout,
    TextPhysicalRepr, TextReprDecision, TextUsage, TimeKind, TimeReprDecision,
};
use crate::omega_bitwidth_synth::{OptimalRustInt, ValueInterval, synthesize_optimal_int};
use std::cmp::Reverse;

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
pub(super) const fn align_up(offset: usize, align: usize) -> usize {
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
