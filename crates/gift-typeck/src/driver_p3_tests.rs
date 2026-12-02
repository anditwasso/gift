// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 3) for `driver`.

use super::*;
use gift_ir::module::{CfgBuilder, TY_BOOL, TY_F64, TY_I64, TY_UNIT};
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

fn emit_const_bool(b: &mut CfgBuilder, val: bool) -> NodeId {
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    b.emit(
        UpqNode::new(
            OpCode::ConstBool,
            meta,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            u32::from(val),
            0,
            0,
        ),
        TY_BOOL,
        DebugSpan::DUMMY,
    )
}

fn emit_const_f64(b: &mut CfgBuilder, val: f64) -> NodeId {
    let node = UpqNode::with_imm64(
        OpCode::ConstFloat,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        val.to_bits(),
        0,
    );
    b.emit(node, TY_F64, DebugSpan::DUMMY)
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

#[test]
fn body_typeck_rejects_bad_return_branch_and_arith_operands() {
    let mut module = UpqModule::new("body_ops_typeck");
    module.intern_default_types();
    module
        .fn_sigs
        .push(make_sig(1, "bad_ops", Vec::new(), TY_I64));

    let mut b = CfgBuilder::new();
    let entry = b.new_block();
    let then_b = b.new_block();
    let else_b = b.new_block();
    b.switch_to_block(entry);
    let i_val = emit_const(&mut b, 10);
    let f_val = emit_const_f64(&mut b, 2.5);
    let b_val = emit_const_bool(&mut b, true);
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    let _bad_iadd = b.emit(
        UpqNode::new(
            OpCode::IAdd,
            meta,
            NodeFlags::EMPTY,
            i_val.raw(),
            f_val.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let _bad_fadd = b.emit(
        UpqNode::new(
            OpCode::FAdd,
            meta,
            NodeFlags::EMPTY,
            i_val.raw(),
            f_val.raw(),
            0,
        ),
        TY_F64,
        DebugSpan::DUMMY,
    );
    let term_meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Zero,
        OperandEnc::Inline3,
    );
    let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
    b.emit(
        UpqNode::new(
            OpCode::Branch,
            term_meta,
            term_flags,
            i_val.raw(),
            then_b.raw(),
            else_b.raw(),
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    b.add_edge(entry, then_b);
    b.add_edge(entry, else_b);
    b.switch_to_block(then_b);
    emit_ret(&mut b, b_val);
    b.switch_to_block(else_b);
    emit_ret(&mut b, i_val);
    module.functions.push(b.finish(1, 1));

    let report = check_upq_module(&module);
    assert!(!report.is_ok());
    assert!(
        report.diagnostics.iter().any(|d| d
            .message
            .contains("integer op `IAdd` requires matching integer operands")),
        "got {:?}",
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("float op `FAdd` requires F64 operands")),
        "got {:?}",
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("branch condition") && d.message.contains("must be Bool")),
        "got {:?}",
        report.diagnostics
    );
    assert!(
        report.diagnostics.iter().any(|d| d
            .message
            .contains("return in `bad_ops` expects TypeId(2), got TypeId(1)")),
        "got {:?}",
        report.diagnostics
    );
}
