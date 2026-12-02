// SPDX-License-Identifier: MPL-2.0
//! Integration tests for polymorphic print intrinsic resolution and UpqModule string pool.

use gift_ir::module::{BuiltinIntrinsic, TY_I64, TY_STR, TY_UNIT, UpqModule};

#[test]
fn builtin_intrinsic_print_name_and_ty_resolution() {
    assert_eq!(
        BuiltinIntrinsic::from_name("print"),
        Some(BuiltinIntrinsic::PrintI64)
    );
    assert_eq!(
        BuiltinIntrinsic::from_name("print_i64"),
        Some(BuiltinIntrinsic::PrintI64)
    );
    assert_eq!(
        BuiltinIntrinsic::from_name("__gift_print_i64"),
        Some(BuiltinIntrinsic::PrintI64)
    );
    assert_eq!(
        BuiltinIntrinsic::resolve_print_for_ty(TY_STR.raw()),
        BuiltinIntrinsic::WriteStdout
    );
    assert_eq!(
        BuiltinIntrinsic::resolve_print_for_ty(TY_I64.raw()),
        BuiltinIntrinsic::PrintI64
    );
    assert_eq!(
        BuiltinIntrinsic::resolve_print_for_ty(TY_UNIT.raw()),
        BuiltinIntrinsic::PrintI64
    );
}

#[test]
fn upq_module_str_lit_intern_dedup_and_resolve() {
    let mut module = UpqModule::new("str_pool_demo");
    assert_eq!(module.resolve_str_lit(0), None);

    let id_empty = module.intern_str_lit("");
    let id_hello = module.intern_str_lit("hello");
    let id_utf8 = module.intern_str_lit("你好, Gift!");
    let id_hello_dup = module.intern_str_lit("hello");

    assert_eq!(id_empty, 0);
    assert_eq!(id_hello, 1);
    assert_eq!(id_utf8, 2);
    assert_eq!(id_hello_dup, id_hello);

    assert_eq!(module.resolve_str_lit(id_empty), Some(""));
    assert_eq!(module.resolve_str_lit(id_hello), Some("hello"));
    assert_eq!(module.resolve_str_lit(id_utf8), Some("你好, Gift!"));
    assert_eq!(module.resolve_str_lit(999), None);

    // Ensure string pool does not collide with local_name lookups.
    assert_eq!(module.local_name(u64::MAX, id_hello), None);
    module
        .fn_local_names
        .entry(7)
        .or_default()
        .insert(0, String::from("x"));
    assert_eq!(module.local_name(7, 0), Some("x"));
}
