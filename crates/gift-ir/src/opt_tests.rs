// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `opt`.

use super::*;
use crate::module::{CfgBuilder, TY_I64, TY_UNIT};
use crate::span::DebugSpan;
use crate::upq::ZoneTag;

fn entry_builder() -> CfgBuilder {
    let mut b = CfgBuilder::new();
    let entry = b.new_block();
    b.switch_to_block(entry);
    b
}

fn pure_const(val: i64) -> UpqNode {
    UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        val.cast_unsigned(),
        0,
    )
}

fn inline_node(op: OpCode, mult: MultGrade, flags: NodeFlags, a: u32, b: u32) -> UpqNode {
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        mult,
        OperandEnc::Inline3,
    );
    UpqNode::new(op, meta, flags, a, b, 0)
}

fn pure_binop(op: OpCode, lhs: NodeId, rhs: NodeId) -> UpqNode {
    inline_node(
        op,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        lhs.raw(),
        rhs.raw(),
    )
}

fn param_node(index: u32) -> UpqNode {
    inline_node(
        OpCode::Param,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        index,
        0,
    )
}

fn ret_node(val: NodeId) -> UpqNode {
    let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
    inline_node(OpCode::Return, MultGrade::Zero, flags, val.raw(), 0)
}

#[test]
fn folds_10_plus_32_and_eliminates_dead_pure_nodes() {
    let mut b = entry_builder();
    let c10 = b.emit(pure_const(10), TY_I64, DebugSpan::DUMMY);
    let c32 = b.emit(pure_const(32), TY_I64, DebugSpan::DUMMY);
    let sum = b.emit(pure_binop(OpCode::IAdd, c10, c32), TY_I64, DebugSpan::DUMMY);
    let d1 = b.emit(pure_const(99), TY_I64, DebugSpan::DUMMY);
    let d2 = b.emit(pure_const(101), TY_I64, DebugSpan::DUMMY);
    let d_mul = b.emit(pure_binop(OpCode::IMul, d1, d2), TY_I64, DebugSpan::DUMMY);
    b.emit(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);

    let mut arena = b.finish(1, 0);
    let stats = optimize_function(&mut arena);
    assert!(stats.folded_constants >= 1);
    assert!(stats.eliminated_dead_nodes >= 3);
    assert!(arena.validate());
    assert_eq!(arena.nodes[sum.index()].opcode(), Some(OpCode::ConstInt));
    assert_eq!(arena.nodes[sum.index()].imm64(), Some(42));
    for dead in [d1, d2, d_mul] {
        let n = arena.nodes[dead.index()];
        assert_eq!(n.opcode(), Some(OpCode::Nop));
        assert_ne!(n.flags & NodeFlags::IS_DEAD_OR_ERASED, 0);
    }
}

#[test]
fn simplifies_algebraic_identities_add_zero_and_mul_one() {
    let mut b = entry_builder();
    let x = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
    let zero = b.emit(pure_const(0), TY_I64, DebugSpan::DUMMY);
    let one = b.emit(pure_const(1), TY_I64, DebugSpan::DUMMY);
    let add0 = b.emit(pure_binop(OpCode::IAdd, x, zero), TY_I64, DebugSpan::DUMMY);
    let mul1 = b.emit(
        pure_binop(OpCode::IMul, add0, one),
        TY_I64,
        DebugSpan::DUMMY,
    );
    b.emit(ret_node(mul1), TY_UNIT, DebugSpan::DUMMY);

    let mut arena = b.finish(2, 1);
    let stats = optimize_function(&mut arena);
    assert!(stats.simplified_identities >= 2);
    assert!(arena.validate());
    let ret = arena
        .nodes
        .iter()
        .find(|n| n.opcode() == Some(OpCode::Return))
        .expect("return");
    assert_eq!(arena.nodes[ret.a as usize].opcode(), Some(OpCode::Param));
}

#[test]
fn optimize_module_aggregates_stats_across_functions() {
    let mut module = UpqModule::new("opt_unified");
    module.intern_default_types();

    let mut b1 = entry_builder();
    let c10 = b1.emit(pure_const(10), TY_I64, DebugSpan::DUMMY);
    let c32 = b1.emit(pure_const(32), TY_I64, DebugSpan::DUMMY);
    let sum = b1.emit(pure_binop(OpCode::IAdd, c10, c32), TY_I64, DebugSpan::DUMMY);
    b1.emit(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);
    module.functions.push(b1.finish(10, 0));

    let mut b2 = entry_builder();
    let x = b2.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
    let zero = b2.emit(pure_const(0), TY_I64, DebugSpan::DUMMY);
    let add0 = b2.emit(pure_binop(OpCode::IAdd, x, zero), TY_I64, DebugSpan::DUMMY);
    b2.emit(ret_node(add0), TY_UNIT, DebugSpan::DUMMY);
    module.functions.push(b2.finish(11, 1));

    let stats = optimize_module(&mut module);
    assert!(stats.folded_constants >= 1);
    assert!(stats.simplified_identities >= 1);
    assert!(stats.eliminated_dead_nodes >= 2);
    assert!(stats.total_changes() >= 4);
    assert!(module.functions.iter().all(UpqFunctionArena::validate));
}
