//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Program-level AST analysis, type classification, and unified
//! [`synthesize_p1_type_representations`] entrypoint.

use super::body_analysis::{analyze_design, analyze_function};
use super::family_synth::{
    align_up, is_dimensional_type_name, is_financial_dimension_name, synthesize_bytes_repr,
    synthesize_collection_repr, synthesize_decimal_repr, synthesize_enum_repr, synthesize_int_repr,
    synthesize_struct_repr, synthesize_text_repr, synthesize_time_repr,
};
use super::types::{
    BytesPhysicalRepr, BytesUsage, CollectionKind, CollectionPhysicalRepr, DecimalPhysicalRepr,
    EnumVariantSpec, I64_MAX_I128, I64_MIN_I128, MemoryZone, TextPhysicalRepr, TextUsage, TimeKind,
    TypeReprPlan,
};
use crate::bitwidth_synth::ValueInterval;
use crate::{EnumDecl, FnDecl, Program, RecordDecl, Type};
use std::collections::{BTreeMap, BTreeSet};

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

pub(super) struct ResolvedTypeInfo {
    rust_type: String,
    size: usize,
    align: usize,
    is_copy: bool,
}

pub(super) fn classify_and_record_type(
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
        Type::Fn { .. } => ResolvedTypeInfo {
            rust_type: ty.to_rust_string(),
            size: 8,
            align: 8,
            is_copy: true,
        },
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

pub(super) fn parse_const_usize_type_arg(ty: &Type) -> Option<usize> {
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
