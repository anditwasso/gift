// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `rust_bindgen`.

use gift_codegen::rust_bindgen::*;
use gift_ir::module::{
    ContractDef, IrFnSig, IrTypeInfo, TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64, TY_UNIT, UpqModule,
};
use gift_ir::upq::{TypeId, UnwindTier, ZoneTag};

fn mk_type(
    id: u32,
    name: &str,
    (is_copy, is_linear, is_secret): (bool, bool, bool),
    field_count: u32,
    size_bytes: u32,
    align_bytes: u32,
) -> IrTypeInfo {
    IrTypeInfo {
        id: TypeId(id),
        name: String::from(name),
        is_copy,
        is_linear,
        is_secret,
        field_count,
        size_bytes,
        align_bytes,
    }
}

#[allow(clippy::too_many_arguments)]
fn mk_fn(
    fn_def_id: u64,
    name: &str,
    params: &[TypeId],
    ret_type: TypeId,
    zone: ZoneTag,
    forbid_cow_clone: bool,
    effects: &[u32],
    unwind_tier: UnwindTier,
) -> IrFnSig {
    IrFnSig {
        fn_def_id,
        name: String::from(name),
        param_count: u32::try_from(params.len()).unwrap_or(0),
        param_types: params.to_vec(),
        ret_type,
        zone,
        forbid_cow_clone,
        declared_effects: effects.to_vec(),
        unwind_tier,
    }
}

fn sample_module() -> UpqModule {
    let mut m = UpqModule::new("ledger_transfer");
    m.intern_default_types();
    m.types.extend([
        mk_type(10, "AccountSnapshot", (true, false, false), 3, 20, 8),
        mk_type(11, "CapabilityToken", (false, true, false), 0, 0, 1),
        mk_type(12, "SessionKey", (false, true, true), 1, 32, 8),
    ]);
    m.effect_names
        .extend([String::from("LedgerWrite"), String::from("AuditLog")]);
    m.fn_sigs.extend([
        mk_fn(
            1,
            "__gift_print_i64",
            &[TY_I64],
            TY_UNIT,
            ZoneTag::ZoneB,
            false,
            &[],
            UnwindTier::NoUnwind,
        ),
        mk_fn(
            2,
            "compute_fee",
            &[TY_U64, TypeId(10)],
            TY_U64,
            ZoneTag::ZoneA,
            true,
            &[],
            UnwindTier::NoUnwind,
        ),
        mk_fn(
            3,
            "post_transfer",
            &[TY_STR, TypeId(10), TypeId(11)],
            TY_BOOL,
            ZoneTag::ZoneB,
            true,
            &[0, 1],
            UnwindTier::TypedErr,
        ),
        mk_fn(
            4,
            "seal_payload",
            &[TypeId(12)],
            TY_UNIT,
            ZoneTag::ZoneC,
            false,
            &[1],
            UnwindTier::HostPanic,
        ),
    ]);
    m.contracts.extend([
        ContractDef {
            kind: String::from("invariant"),
            name: None,
            expr_src: String::from("total_supply == sum(balances)"),
        },
        ContractDef {
            kind: String::from("requires"),
            name: Some(String::from("post_transfer")),
            expr_src: String::from("amount > 0"),
        },
    ]);
    m
}

#[test]
fn emits_forbid_unsafe_repr_c_outcome4_and_balanced_braces() {
    let emitted = emit_rust_2024_interop(&sample_module());
    for expected in [
        "#![forbid(unsafe_code)]",
        "GFABI1",
        "ZERO-PAD-INVARIANT",
        "#[repr(u8)]",
        "pub enum Outcome4Tag",
        "#[repr(C)]",
        "pub struct Outcome4Abi",
        "const _: () = assert!(core::mem::size_of::<Outcome4Abi>() == 24);",
        "pub struct AccountSnapshot",
        "size_of::<AccountSnapshot>() == 24",
        "pub struct CapabilityToken",
        "pub _zst_sentinel: u8,",
        "pub struct SessionKey",
        "Secret taint: `Debug`, `Eq`, `PartialEq`, and `Hash` are intentionally omitted.",
        "pub trait LedgerTransferHostAdapter",
        "fn compute_fee(&self, arg0: u64, arg1: AccountSnapshot) -> u64;",
        "-> Result<bool, Outcome4Abi>;",
        "-> Result<(), Outcome4Abi>;",
        "`LedgerWrite`, `AuditLog`",
        "total_supply == sum(balances)",
        "amount > 0",
    ] {
        assert!(
            emitted.contains(expected),
            "missing expected fragment: {expected}"
        );
    }
    assert!(!emitted.contains("fn gift_print_i64") && !emitted.contains("fn __gift_print_i64"));
    assert!(
        emitted.contains("fn post_transfer(") || emitted.contains("fn post_transfer(&mut self")
    );
    assert!(has_balanced_braces(&emitted));
}

#[test]
fn sanitizes_identifiers_and_rust_2024_keywords() {
    for (raw, want) in [
        ("ledger_transfer", "LedgerTransfer"),
        ("01-core.v2", "Gift01CoreV2"),
        ("", "GiftModule"),
        ("Self", "SelfTy"),
    ] {
        assert_eq!(sanitize_type_ident(raw), want);
    }
    for (raw, want) in [
        ("computeFee", "compute_fee"),
        ("gen", "gen_fn"),
        ("match", "match_fn"),
        ("async", "async_fn"),
        ("99-bottles", "fn_99_bottles"),
        ("", "gift_fn"),
    ] {
        assert_eq!(sanitize_fn_ident(raw), want);
    }
    for (ident, valid) in [
        ("Outcome4Abi", true),
        ("compute_fee", true),
        ("gen", false),
        ("123abc", false),
        ("_", false),
        ("", false),
    ] {
        assert_eq!(is_valid_rust_ident(ident), valid);
    }
}

#[test]
fn emitted_declarations_have_valid_unique_identifiers() {
    let mut module = sample_module();
    module.fn_sigs.extend([
        mk_fn(
            99,
            "gen",
            &[],
            TY_UNIT,
            ZoneTag::ZoneA,
            false,
            &[],
            UnwindTier::NoUnwind,
        ),
        mk_fn(
            100,
            "compute-fee",
            &[],
            TY_I64,
            ZoneTag::ZoneB,
            false,
            &[],
            UnwindTier::BoundedAbort,
        ),
    ]);
    let emitted = emit_rust_2024_interop(&module);
    assert!(has_balanced_braces(&emitted));

    let decl_idents: Vec<String> = emitted
        .lines()
        .filter_map(|l| {
            let t = l.trim();
            ["pub enum ", "pub struct ", "pub trait ", "fn "]
                .iter()
                .find_map(|p| t.strip_prefix(p))
                .and_then(|r| {
                    r.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                        .next()
                })
        })
        .map(|id| {
            assert!(
                is_valid_rust_ident(id),
                "invalid emitted Rust identifier: {id}"
            );
            id.to_string()
        })
        .collect();

    for expected in [
        "Outcome4Tag",
        "Outcome4Abi",
        "LedgerTransferHostAdapter",
        "gen_fn",
        "compute_fee_100",
    ] {
        assert!(decl_idents.contains(&String::from(expected)));
    }
}

#[test]
fn handles_empty_module_cleanly() {
    let emitted = emit_rust_2024_interop(&UpqModule::new(""));
    for expected in [
        "#![forbid(unsafe_code)]",
        "pub struct Outcome4Abi",
        "pub trait GiftModuleHostAdapter",
    ] {
        assert!(emitted.contains(expected));
    }
    assert!(has_balanced_braces(&emitted));
}

#[test]
fn secret_types_encapsulate_bytes_and_reject_secret_returns() {
    let mut module = sample_module();
    let emitted = emit_rust_2024_interop_checked(&module).expect("no secret return");
    assert!(emitted.contains("_redacted_raw_bytes: [u8; 32],"));
    assert!(!emitted.contains("pub raw_bytes: [u8; 32],"));

    module.fn_sigs.push(mk_fn(
        5,
        "leak_session_key",
        &[],
        TypeId(12),
        ZoneTag::ZoneB,
        false,
        &[],
        UnwindTier::NoUnwind,
    ));
    let err = emit_rust_2024_interop_checked(&module).expect_err("must reject secret return");
    assert!(err.contains("secret boundary violation"));
}

#[test]
fn float_profile_core_rejects_raw_f32_and_f64() {
    assert!(map_float_type(FloatProfile::ProfileCore, true).is_err());
    assert!(map_float_type(FloatProfile::ProfileCore, false).is_err());
    assert_eq!(
        map_float_type(FloatProfile::ProfileCompute, true).expect("compute f32"),
        "DetF32"
    );
    assert_eq!(
        map_float_type(FloatProfile::ProfileCompute, false).expect("compute f64"),
        "DetF64"
    );

    let mut m_f64 = UpqModule::new("sensor_f64");
    m_f64.intern_default_types();
    m_f64.fn_sigs.push(mk_fn(
        10,
        "read_temp",
        &[TY_F64],
        TY_F64,
        ZoneTag::ZoneA,
        true,
        &[],
        UnwindTier::NoUnwind,
    ));
    let err64 = emit_rust_2024_interop_with_profile(&m_f64, FloatProfile::ProfileCore)
        .expect_err("ProfileCore must reject raw f64");
    assert!(err64.contains("ProfileCore") && err64.contains("f64"));

    let mut m_f32 = UpqModule::new("sensor_f32");
    m_f32.intern_default_types();
    m_f32
        .types
        .push(mk_type(20, "F32", (true, false, false), 0, 4, 4));
    m_f32.fn_sigs.push(mk_fn(
        11,
        "read_gain",
        &[TypeId(20)],
        TY_UNIT,
        ZoneTag::ZoneA,
        true,
        &[],
        UnwindTier::NoUnwind,
    ));
    let err32 = emit_rust_2024_interop_with_profile(&m_f32, FloatProfile::ProfileCore)
        .expect_err("ProfileCore must reject raw f32");
    assert!(err32.contains("ProfileCore") && err32.contains("f32"));
}

#[test]
fn float_profile_compute_emits_det_f32_and_det_f64() {
    let mut m = UpqModule::new("dsp_kernel");
    m.intern_default_types();
    m.types
        .push(mk_type(20, "F32", (true, false, false), 0, 4, 4));
    m.fn_sigs.push(mk_fn(
        12,
        "biquad_step",
        &[TypeId(20), TY_F64],
        TY_F64,
        ZoneTag::ZoneA,
        true,
        &[],
        UnwindTier::NoUnwind,
    ));
    let emitted = emit_rust_2024_interop_with_profile(&m, FloatProfile::ProfileCompute)
        .expect("ProfileCompute must accept deterministic floats");
    for expected in [
        "pub struct DetF32(pub u32);",
        "pub struct DetF64(pub u64);",
        "fn biquad_step(&self, arg0: DetF32, arg1: DetF64) -> DetF64;",
    ] {
        assert!(
            emitted.contains(expected),
            "missing expected fragment: {expected}"
        );
    }
    assert!(!emitted.contains("pub struct F32"));
    assert!(has_balanced_braces(&emitted));
}

#[test]
fn emits_all_fixed_width_integer_types_cleanly() {
    let mut m = UpqModule::new("wire_codec");
    m.intern_default_types();
    let specs = [
        (30, "U8", "u8", 1),
        (31, "U16", "u16", 2),
        (32, "U32", "u32", 4),
        (33, "U64", "u64", 8),
        (34, "U128", "u128", 16),
        (35, "I8", "i8", 1),
        (36, "I16", "i16", 2),
        (37, "I32", "i32", 4),
        (38, "I64", "i64", 8),
        (39, "I128", "i128", 16),
    ];
    for &(id, gift_name, rust_name, bytes) in &specs {
        assert_eq!(fixed_width_int_rust_type(gift_name), Some(rust_name));
        assert_eq!(fixed_width_int_rust_type(rust_name), Some(rust_name));
        m.types.push(mk_type(
            id,
            gift_name,
            (true, false, false),
            0,
            bytes,
            bytes,
        ));
    }
    m.fn_sigs.extend([
        mk_fn(
            20,
            "pack_unsigned",
            &[TypeId(30), TypeId(31), TypeId(32), TypeId(33)],
            TypeId(34),
            ZoneTag::ZoneA,
            true,
            &[],
            UnwindTier::NoUnwind,
        ),
        mk_fn(
            21,
            "pack_signed",
            &[TypeId(35), TypeId(36), TypeId(37), TypeId(38)],
            TypeId(39),
            ZoneTag::ZoneA,
            true,
            &[],
            UnwindTier::NoUnwind,
        ),
    ]);

    let emitted = emit_rust_2024_interop_with_profile(&m, FloatProfile::ProfileCore)
        .expect("fixed-width integer module must pass ProfileCore");
    for expected in [
        "fn pack_unsigned(&self, arg0: u8, arg1: u16, arg2: u32, arg3: u64) -> u128;",
        "fn pack_signed(&self, arg0: i8, arg1: i16, arg2: i32, arg3: i64) -> i128;",
    ] {
        assert!(
            emitted.contains(expected),
            "missing expected fragment: {expected}"
        );
    }
    for &(_, gift_name, _, _) in &specs {
        assert!(
            !emitted.contains(&format!("pub struct {gift_name}")),
            "unexpected wrapper struct for fixed-width int {gift_name}"
        );
    }
    assert!(has_balanced_braces(&emitted));
}
