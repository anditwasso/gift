//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Unit tests covering all 8 Gift data type families for
//! [`super::synthesize_p1_type_representations`].

use super::*;
use crate::bitwidth_synth::{OptimalRustInt, ValueInterval};
use crate::{
    Block, EffectDecl, EnumDecl, Expr, FnDecl, Param, Program, RecordDecl, RecordField, Span, Stmt,
    Type,
};
use std::collections::BTreeSet;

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

    let hash = synthesize_bytes_repr("sha256", "Bytes<32>", BytesUsage::FixedBounded { cap: 32 });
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
                default: None,
                span: Span::zero(),
            },
            RecordField {
                name: "seq".to_string(),
                ty: Type::Named("U64".to_string()),
                default: None,
                span: Span::zero(),
            },
            RecordField {
                name: "ver".to_string(),
                ty: Type::Named("U8".to_string()),
                default: None,
                span: Span::zero(),
            },
        ],
        methods: Vec::new(),
        invariants: Vec::new(),
        is_unit: false,
        span: Span::zero(),
    });

    prog.records.push(RecordDecl {
        name: "OrderEnvelope".to_string(),
        fields: vec![
            RecordField {
                name: "amount_usd".to_string(),
                ty: Type::Named("Usd".to_string()),
                default: None,
                span: Span::zero(),
            },
            RecordField {
                name: "unit_price".to_string(),
                ty: Type::Generic {
                    name: "Decimal".to_string(),
                    args: vec![Type::Named("2".to_string())],
                },
                default: None,
                span: Span::zero(),
            },
            RecordField {
                name: "ticker".to_string(),
                ty: Type::Generic {
                    name: "BoundedStr".to_string(),
                    args: vec![Type::Named("12".to_string())],
                },
                default: None,
                span: Span::zero(),
            },
            RecordField {
                name: "digest".to_string(),
                ty: Type::Generic {
                    name: "Bytes".to_string(),
                    args: vec![Type::Named("32".to_string())],
                },
                default: None,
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
                default: None,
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
                default: None,
                span: Span::zero(),
            },
            RecordField {
                name: "ttl".to_string(),
                ty: Type::Named("Duration".to_string()),
                default: None,
                span: Span::zero(),
            },
            RecordField {
                name: "settle_date".to_string(),
                ty: Type::Named("CivilDate".to_string()),
                default: None,
                span: Span::zero(),
            },
        ],
        methods: Vec::new(),
        invariants: Vec::new(),
        is_unit: false,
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
        variant_payloads: Vec::new(),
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
