// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `ipo_inliner` (part 1: helpers & basic call-site inlining).

use super::*;
use crate::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
use crate::span::DebugSpan;
use crate::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, ZoneTag};

pub(super) fn meta(grade: MultGrade, enc: OperandEnc) -> NodeMeta {
    NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, grade, enc)
}
pub(super) fn const_i64(val: i64) -> UpqNode {
    UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        val as u64,
        0,
    )
}
pub(super) fn pure_node(op: OpCode, a: u32, b: u32) -> UpqNode {
    UpqNode::new(
        op,
        meta(MultGrade::Unrestricted, OperandEnc::Inline3),
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
        a,
        b,
        0,
    )
}
fn call_node(enc: OperandEnc, callee_id: u32, b: u32, c: u32) -> UpqNode {
    UpqNode::new(
        OpCode::Call,
        meta(MultGrade::Unrestricted, enc),
        NodeFlags::EMPTY,
        callee_id,
        b,
        c,
    )
}
pub(super) fn call_inline(callee_id: u32, arg0: NodeId, arg1: NodeId) -> UpqNode {
    call_node(OperandEnc::Inline3, callee_id, arg0.raw(), arg1.raw())
}
pub(super) fn emit(b: &mut CfgBuilder, node: UpqNode) -> NodeId {
    b.emit(node, TY_I64, DebugSpan::DUMMY)
}
pub(super) fn new_module(name: &str) -> UpqModule {
    let mut m = UpqModule::new(name);
    m.intern_default_types();
    m.entry_fn_id = Some(1);
    m
}
pub(super) fn add_fn(
    module: &mut UpqModule,
    fn_def_id: u64,
    name: &str,
    param_count: u32,
    build: impl FnOnce(&mut CfgBuilder) -> NodeId,
) {
    let mut b = CfgBuilder::new();
    let entry = b.new_block();
    b.switch_to_block(entry);
    let ret_val = build(&mut b);
    let ret = UpqNode::new(
        OpCode::Return,
        meta(MultGrade::Zero, OperandEnc::Inline3),
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
        ret_val.raw(),
        0,
        0,
    );
    let _ = b.emit(ret, TY_UNIT, DebugSpan::DUMMY);
    module.fn_sigs.push(IrFnSig {
        fn_def_id,
        name: String::from(name),
        param_count,
        param_types: vec![TY_I64; param_count as usize],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: false,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.functions.push(b.finish(fn_def_id, 0));
}
pub(super) fn add_pair_fn(module: &mut UpqModule, id: u64, name: &str) {
    add_fn(module, id, name, 2, |b| {
        let (p0, p1) = (
            emit(b, pure_node(OpCode::Param, 0, 0)),
            emit(b, pure_node(OpCode::Param, 1, 0)),
        );
        emit(b, pure_node(OpCode::IAdd, p0.raw(), p1.raw()))
    });
}
pub(super) fn add_chain_fn(module: &mut UpqModule, id: u64, name: &str, ops: usize) {
    add_fn(module, id, name, 1, |b| {
        let mut acc = emit(b, pure_node(OpCode::Param, 0, 0));
        for _ in 0..ops {
            acc = emit(b, pure_node(OpCode::IAdd, acc.raw(), acc.raw()));
        }
        acc
    });
}
pub(super) fn count_calls(arena: &UpqFunctionArena) -> usize {
    arena
        .nodes
        .iter()
        .filter(|n| n.opcode() == Some(OpCode::Call))
        .count()
}

#[test]
fn inlines_small_add_pair_and_drops_call_count() {
    let mut module = new_module("ipo_add_pair");
    add_pair_fn(&mut module, 2, "add_pair");
    add_fn(&mut module, 3, "sum_triple", 3, |b| {
        let (p0, p1, p2) = (
            emit(b, pure_node(OpCode::Param, 0, 0)),
            emit(b, pure_node(OpCode::Param, 1, 0)),
            emit(b, pure_node(OpCode::Param, 2, 0)),
        );
        let s01 = emit(b, pure_node(OpCode::IAdd, p0.raw(), p1.raw()));
        emit(b, pure_node(OpCode::IAdd, s01.raw(), p2.raw()))
    });
    add_fn(&mut module, 1, "main", 0, |b| {
        let (c10, c32) = (emit(b, const_i64(10)), emit(b, const_i64(32)));
        let call_pair = emit(b, call_inline(2, c10, c32));
        let (c1, c2, c3) = (
            emit(b, const_i64(1)),
            emit(b, const_i64(2)),
            emit(b, const_i64(3)),
        );
        let (off, len) = b.push_ext_operands(&[c1.raw(), c2.raw(), c3.raw()]);
        let call_triple = emit(b, call_node(OperandEnc::ExtSlice, 3, off, len));
        emit(
            b,
            pure_node(OpCode::IAdd, call_pair.raw(), call_triple.raw()),
        )
    });

    assert_eq!(count_calls(module.find_fn_by_id(1).expect("main")), 2);
    let stats = inline_small_callees(
        &mut module,
        IpoConfig {
            max_callee_nodes: 16,
            l1i_budget_bytes: L1I_BUDGET_BYTES,
            eliminate_dead_fns: false,
        },
    );
    assert_eq!(
        (
            stats.inlined_calls,
            stats.skipped_recursive_calls,
            stats.skipped_budget_calls
        ),
        (2, 0, 0)
    );

    let main_fn = module.find_fn_by_id(1).expect("main preserved");
    assert!(main_fn.validate());
    assert_eq!(count_calls(main_fn), 0);
    let ret = main_fn.nodes.last().expect("return node");
    assert_eq!(ret.opcode(), Some(OpCode::Return));
    let total_node = main_fn.nodes[ret.a as usize];
    assert_eq!(total_node.opcode(), Some(OpCode::IAdd));
    let (lhs, rhs) = (
        main_fn.nodes[total_node.a as usize],
        main_fn.nodes[total_node.b as usize],
    );
    assert_eq!(
        (lhs.opcode(), rhs.opcode()),
        (Some(OpCode::IAdd), Some(OpCode::IAdd))
    );
    assert_eq!((lhs.a, lhs.b), (0, 1));
}
