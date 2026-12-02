// SPDX-License-Identifier: MPL-2.0
//! Integration tests for genuine `#[repr(i64)] pub enum` emission in Rust-0 codegen.

#![forbid(unsafe_code)]

use gift_codegen::rust0::{audit_rust0_masterpiece, emit_single_crate_rust0};
use gift_ir::module::{IrFnSig, IrTypeInfo, TY_I64, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier, UpqFunctionArena,
    UpqNode, ZoneTag,
};

fn build_locale_enum_module() -> UpqModule {
    let mut module = UpqModule::new("locale_enum_test");
    module.intern_default_types();

    let locale_ty = TypeId(6);
    module.types.push(IrTypeInfo {
        id: locale_ty,
        name: String::from("Locale"),
        is_copy: true,
        is_linear: false,
        is_secret: false,
        field_count: 0,
        size_bytes: 8,
        align_bytes: 8,
    });
    module.register_enum_variants(
        locale_ty,
        vec![String::from("En"), String::from("Zh"), String::from("Ja")],
    );

    let fn_id = 1u64;
    module.fn_sigs.push(IrFnSig {
        fn_def_id: fn_id,
        name: String::from("locale_tag"),
        param_count: 1,
        param_types: vec![locale_ty],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });

    let mut arena = UpqFunctionArena::new(fn_id, 1);
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    let p0 = arena.push_node(
        UpqNode::new(OpCode::Param, meta, NodeFlags::EMPTY, 0, 0, 0),
        locale_ty,
        DebugSpan::DUMMY,
    );
    let _ret = arena.push_node(
        UpqNode::new(OpCode::Return, meta, NodeFlags::EMPTY, p0.raw(), 0, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    module.functions.push(arena);
    module.entry_fn_id = Some(fn_id);
    module
}

#[test]
fn emits_native_repr_i64_enum_with_discriminant_helpers_and_passes_audit() {
    let module = build_locale_enum_module();
    let rust_src = emit_single_crate_rust0(&module, &[]);

    assert!(rust_src.contains("#[repr(i64)]"), "missing #[repr(i64)]");
    assert!(
        rust_src.contains("pub enum Locale {"),
        "missing pub enum Locale"
    );
    assert!(rust_src.contains("En = 0,"), "missing En = 0");
    assert!(rust_src.contains("Zh = 1,"), "missing Zh = 1");
    assert!(rust_src.contains("Ja = 2,"), "missing Ja = 2");
    assert!(
        rust_src.contains("pub const fn from_discriminant(tag: i64) -> Option<Self>"),
        "missing from_discriminant"
    );
    assert!(
        rust_src.contains("pub const fn new() -> Self"),
        "missing pub const fn new()"
    );
    assert!(
        rust_src.contains("Self::En"),
        "new() should construct first variant Self::En"
    );
    assert!(
        rust_src.contains("impl Default for Locale"),
        "missing impl Default for Locale"
    );
    assert!(
        rust_src.contains("pub const fn as_i64(self) -> i64"),
        "missing as_i64"
    );
    assert!(
        !rust_src.contains("pub type Locale = i64;"),
        "should emit genuine enum instead of type alias when variants are registered"
    );

    let report = audit_rust0_masterpiece(&rust_src);
    assert_eq!(report.score_bps, 10_000);
    assert!(
        report.is_masterpiece(),
        "audit_rust0_masterpiece failed: {:?}",
        report.violations
    );
}

#[test]
fn falls_back_to_type_alias_when_enum_has_no_registered_variants() {
    let mut module = UpqModule::new("unregistered_enum_test");
    module.intern_default_types();

    let status_ty = TypeId(6);
    module.types.push(IrTypeInfo {
        id: status_ty,
        name: String::from("OpaqueStatus"),
        is_copy: true,
        is_linear: false,
        is_secret: false,
        field_count: 0,
        size_bytes: 16,
        align_bytes: 8,
    });

    let fn_id = 1u64;
    module.fn_sigs.push(IrFnSig {
        fn_def_id: fn_id,
        name: String::from("status_id"),
        param_count: 1,
        param_types: vec![status_ty],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });

    let mut arena = UpqFunctionArena::new(fn_id, 1);
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    let p0 = arena.push_node(
        UpqNode::new(OpCode::Param, meta, NodeFlags::EMPTY, 0, 0, 0),
        status_ty,
        DebugSpan::DUMMY,
    );
    let _ret = arena.push_node(
        UpqNode::new(OpCode::Return, meta, NodeFlags::EMPTY, p0.raw(), 0, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    module.functions.push(arena);
    module.entry_fn_id = Some(fn_id);

    let rust_src = emit_single_crate_rust0(&module, &[]);
    assert!(
        rust_src.contains("pub type OpaqueStatus = i64;"),
        "expected fallback type alias when no enum variants are registered"
    );
    let report = audit_rust0_masterpiece(&rust_src);
    assert!(
        report.is_masterpiece(),
        "audit_rust0_masterpiece failed: {:?}",
        report.violations
    );
}
