// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 2) for `driver`.

use super::*;
use gift_ir::module::{CfgBuilder, TY_BOOL, TY_I64, TY_UNIT};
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

#[test]
fn decimal_scale_visibility_leak_and_invalid_arena_emit_diagnostics() {
    let mut module = UpqModule::new("invariants_mod");
    module.intern_default_types();
    module
        .types
        .push(make_type(6, "Decimal(18, 19)", true, 0, 16));
    module.types.push(make_type(7, "_SecretState", false, 1, 8));
    module
        .fn_sigs
        .push(make_sig(1, "expose", Vec::new(), TypeId(7)));

    let mut bad_arena = make_const_return_arena(1, 7);
    bad_arena.types.pop();
    module.functions.push(bad_arena);

    let report = check_upq_module(&module);
    assert!(!report.is_ok());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("Decimal(18, 19)")),
        "expected Decimal scale diagnostic, got {:?}",
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::EVisLeak),
        "expected E-VIS-LEAK diagnostic, got {:?}",
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("failed structural validation")),
        "expected arena validation diagnostic, got {:?}",
        report.diagnostics
    );
}

#[test]
fn body_typeck_rejects_call_arg_result_unknown_callee_and_inline3_bypass() {
    let mut module = UpqModule::new("body_call_typeck");
    module.intern_default_types();
    module
        .fn_sigs
        .push(make_sig(1, "takes_bool", vec![TY_BOOL], TY_I64));
    module
        .fn_sigs
        .push(make_sig(2, "zero_arg", Vec::new(), TY_I64));
    module.fn_sigs.push(make_sig(3, "main", Vec::new(), TY_I64));
    module.functions.push(make_const_return_arena(1, 1));
    module.functions.push(make_const_return_arena(2, 2));

    let mut b = CfgBuilder::new();
    let entry = b.new_block();
    b.switch_to_block(entry);
    let i_val = emit_const(&mut b, 42);
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    let _bad_call = b.emit(
        UpqNode::new(
            OpCode::Call,
            meta,
            NodeFlags::EMPTY,
            1,
            i_val.raw(),
            NodeId::NONE.raw(),
        ),
        TY_BOOL,
        DebugSpan::DUMMY,
    );
    let _bypass = b.emit(
        UpqNode::new(
            OpCode::Call,
            meta,
            NodeFlags::EMPTY,
            2,
            i_val.raw(),
            i_val.raw(),
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let _unk = b.emit(
        UpqNode::new(
            OpCode::Call,
            meta,
            NodeFlags::EMPTY,
            999,
            NodeId::NONE.raw(),
            NodeId::NONE.raw(),
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    emit_ret(&mut b, i_val);
    module.functions.push(b.finish(3, 1));

    let report = check_upq_module(&module);
    assert!(!report.is_ok());
    assert!(
        report.diagnostics.iter().any(|d| d
            .message
            .contains("argument 0 expects TypeId(1), got TypeId(2)")),
        "got {:?}",
        report.diagnostics
    );
    assert!(
        report.diagnostics.iter().any(|d| d
            .message
            .contains("returns TypeId(2), but call node has TypeId(1)")),
        "got {:?}",
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("expects 0 argument(s), got 2")),
        "got {:?}",
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("unknown callee fn_def_id=999")),
        "got {:?}",
        report.diagnostics
    );
}
