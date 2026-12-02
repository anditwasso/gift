// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 1) for `driver`.

use super::*;
use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, UpqNode, ZoneTag};

fn make_sig(fn_def_id: u64, name: &str, param_types: Vec<TypeId>, ret_type: TypeId) -> IrFnSig {
    IrFnSig {
        fn_def_id,
        name: String::from(name),
        param_count: param_types.len() as u32,
        param_types,
        ret_type,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    }
}

fn make_type(id: u32, name: &str, is_copy: bool, field_count: u32, size_bytes: u32) -> IrTypeInfo {
    IrTypeInfo {
        id: TypeId(id),
        name: String::from(name),
        is_copy,
        is_linear: false,
        is_secret: false,
        field_count,
        size_bytes,
        align_bytes: size_bytes,
    }
}

fn emit_const(b: &mut CfgBuilder, val: u64) -> NodeId {
    let node = UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        val,
        0,
    );
    b.emit(node, TY_I64, DebugSpan::DUMMY)
}

fn emit_ret(b: &mut CfgBuilder, val: NodeId) {
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Zero,
        OperandEnc::Inline3,
    );
    let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
    b.emit(
        UpqNode::new(OpCode::Return, meta, flags, val.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
}

fn make_const_return_arena(fn_def_id: u64, value: u64) -> UpqFunctionArena {
    let mut b = CfgBuilder::new();
    let entry = b.new_block();
    b.switch_to_block(entry);
    let c0 = emit_const(&mut b, value);
    emit_ret(&mut b, c0);
    b.finish(fn_def_id, 1)
}

fn make_caller_arena(caller_id: u64, callee_id: u32, arg_count: usize) -> UpqFunctionArena {
    let mut b = CfgBuilder::new();
    let entry = b.new_block();
    b.switch_to_block(entry);
    let arg_ids: Vec<u32> = (0..arg_count)
        .map(|i| emit_const(&mut b, i as u64 + 1).raw())
        .collect();
    let (ext_off, ext_len) = b.push_ext_operands(&arg_ids);
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::ExtSlice,
    );
    let call = b.emit(
        UpqNode::new(
            OpCode::Call,
            meta,
            NodeFlags::EMPTY,
            callee_id,
            ext_off,
            ext_len,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    emit_ret(&mut b, call);
    b.finish(caller_id, 1)
}

#[test]
fn valid_upq_module_passes_cleanly() {
    let mut module = UpqModule::new("ledger_demo");
    module.intern_default_types();
    module
        .types
        .push(make_type(6, "Decimal(18, 2)", true, 0, 16));
    module
        .fn_sigs
        .push(make_sig(1, "add", vec![TY_I64, TY_I64], TY_I64));
    module.fn_sigs.push(make_sig(2, "main", Vec::new(), TY_I64));
    module.functions.push(make_const_return_arena(1, 3));
    module.functions.push(make_caller_arena(2, 1, 2));
    module.entry_fn_id = Some(2);

    let report = check_upq_module(&module);
    assert!(
        report.is_ok(),
        "unexpected diagnostics: {:?}",
        report.diagnostics
    );
    assert!(report.diagnostics.is_empty());
    assert_eq!(report.checked_types, 7);
    assert_eq!(report.checked_functions, 2);
}

#[test]
fn duplicate_function_name_emits_diagnostic() {
    let mut module = UpqModule::new("dup_fn_mod");
    module.intern_default_types();
    module
        .fn_sigs
        .push(make_sig(1, "compute", vec![TY_I64, TY_I64], TY_I64));
    module
        .fn_sigs
        .push(make_sig(2, "compute", vec![TY_I64, TY_I64], TY_I64));
    module.functions.push(make_const_return_arena(1, 10));
    module.functions.push(make_const_return_arena(2, 20));

    let report = check_upq_module(&module);
    assert!(!report.is_ok());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EVisExportCollision
                && d.message.contains("duplicate function name `compute`")),
        "expected duplicate function diagnostic, got {:?}",
        report.diagnostics
    );
}

#[test]
fn bad_call_arity_emits_diagnostic() {
    let mut module = UpqModule::new("bad_arity_mod");
    module.intern_default_types();
    module
        .fn_sigs
        .push(make_sig(1, "add", vec![TY_I64, TY_I64], TY_I64));
    module.fn_sigs.push(make_sig(2, "main", Vec::new(), TY_I64));
    module.functions.push(make_const_return_arena(1, 0));
    module.functions.push(make_caller_arena(2, 1, 1));
    module.entry_fn_id = Some(2);

    let report = check_upq_module(&module);
    assert!(!report.is_ok());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::ETypAmbiguous
                && d.message.contains("expects 2 argument(s), got 1")),
        "expected arity mismatch diagnostic, got {:?}",
        report.diagnostics
    );
}
