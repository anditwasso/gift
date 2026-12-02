// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `loop_opt` (part 1: helpers & Wu-Larus frequency estimation).

use super::*;
use crate::module::{TY_BOOL, TY_UNIT};
use crate::span::DebugSpan;
use crate::test_support::IrTestBuilder;
use crate::upq::{MultGrade, NodeMeta, UnwindTier, ZoneTag};

pub(super) struct TestIr(pub(super) IrTestBuilder);

impl TestIr {
    pub(super) fn new() -> Self {
        Self(IrTestBuilder::new())
    }
    pub(super) fn pure() -> NodeFlags {
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
    }
    pub(super) fn term() -> NodeFlags {
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
    }
    pub(super) fn blocks<const N: usize>(&mut self) -> [BlockId; N] {
        std::array::from_fn(|_| self.0.block())
    }
    pub(super) fn sw(&mut self, blk: BlockId) {
        self.0.switch(blk);
    }
    pub(super) fn op(
        &mut self,
        op: OpCode,
        flags: NodeFlags,
        a: u32,
        b: u32,
        c: u32,
        ty: TypeId,
    ) -> NodeId {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        self.0
            .inner_mut()
            .emit(UpqNode::new(op, meta, flags, a, b, c), ty, DebugSpan::DUMMY)
    }
    pub(super) fn const_i64(&mut self, val: i64) -> NodeId {
        self.0.const_i64(val)
    }
    pub(super) fn param(&mut self, idx: u32, ty: TypeId) -> NodeId {
        self.op(OpCode::Param, Self::pure(), idx, 0, 0, ty)
    }
    fn jmp(&mut self, from: BlockId, to: BlockId) {
        self.0.jump(to);
        self.0.edge(from, to);
    }
    pub(super) fn br(&mut self, from: BlockId, cond: NodeId, t: BlockId, f: BlockId) {
        self.0.branch(cond, t, f);
        self.0.edges(&[(from, t), (from, f)]);
    }
    pub(super) fn ret(&mut self, val: NodeId) -> NodeId {
        self.0.ret(val)
    }
    pub(super) fn finish(self, fn_id: u64) -> UpqFunctionArena {
        self.0.finish(fn_id, 1)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_counted_loop_ex(
    fn_id: u64,
    start: i64,
    step: i64,
    bound: i64,
    pred: CmpPred,
    scale: i64,
    step_op: OpCode,
    scale_lhs: bool,
) -> (UpqFunctionArena, BlockId, NodeId, NodeId) {
    let mut ir = TestIr::new();
    let [b0, b1, b2, b3] = ir.blocks();
    ir.sw(b0);
    let (c_start, c_step, c_bound, c_scale) = (
        ir.const_i64(start),
        ir.const_i64(step),
        ir.const_i64(bound),
        ir.const_i64(scale),
    );
    ir.jmp(b0, b1);
    ir.sw(b1);
    let iv = ir.0.phi(&[(b0, c_start), (b2, NodeId(0))]);
    let cond = ir.0.icmp(pred, iv, c_bound);
    ir.br(b1, cond, b2, b3);
    ir.sw(b2);
    let (ml, mr) = if scale_lhs {
        (c_scale, iv)
    } else {
        (iv, c_scale)
    };
    let mul = ir.0.bin(OpCode::IMul, ml, mr);
    let iv_next = ir.0.bin(step_op, iv, c_step);
    ir.jmp(b2, b1);
    ir.sw(b3);
    ir.ret(iv);
    let mut arena = ir.finish(fn_id);
    let phi_off = arena.nodes[iv.index()].a;
    arena.ext_operands[(phi_off + 3) as usize] = iv_next.raw();
    (arena, b1, iv, mul)
}

pub(super) fn build_counted_loop(
    start: i64,
    step: i64,
    bound: i64,
    pred: CmpPred,
    scale: i64,
) -> (UpqFunctionArena, BlockId, NodeId, NodeId) {
    build_counted_loop_ex(100, start, step, bound, pred, scale, OpCode::IAdd, false)
}

#[test]
fn wu_larus_heuristics_trap_return_and_equal_branches() {
    let mut ir = TestIr::new();
    let [entry, trap_blk, mid, early_ret, diamond, left, right, join] = ir.blocks();
    ir.sw(entry);
    let (p0, p1, p2, c0) = (
        ir.param(0, TY_BOOL),
        ir.param(1, TY_BOOL),
        ir.param(2, TY_BOOL),
        ir.const_i64(0),
    );
    ir.br(entry, p0, trap_blk, mid);
    ir.sw(trap_blk);
    ir.op(OpCode::Trap, TestIr::term(), 0, 0, 0, TY_UNIT);
    ir.sw(mid);
    ir.br(mid, p1, early_ret, diamond);
    ir.sw(early_ret);
    ir.ret(c0);
    ir.sw(diamond);
    ir.br(diamond, p2, left, right);
    ir.sw(left);
    ir.jmp(left, join);
    ir.sw(right);
    ir.jmp(right, join);
    ir.sw(join);
    ir.ret(c0);
    let profile = estimate_wu_larus_frequencies(&ir.finish(1));
    assert!(profile.converged);
    for (a, b, bps) in [
        (entry, trap_blk, 0),
        (entry, mid, 10_000),
        (mid, early_ret, 2_800),
        (mid, diamond, 7_200),
        (diamond, left, 5_000),
        (diamond, right, 5_000),
    ] {
        assert_eq!(profile.edge_prob_bps(a, b), bps);
    }
    for (blk, freq) in [
        (entry, 10_000),
        (trap_blk, 0),
        (mid, 10_000),
        (early_ret, 2_800),
        (diamond, 7_200),
        (left, 3_600),
        (right, 3_600),
        (join, 7_200),
    ] {
        assert_eq!(profile.block_freq(blk), freq);
    }
}

#[test]
fn wu_larus_loop_backedge_8800_bps_and_converged_frequency() {
    let (arena, header, _, _) = build_counted_loop(0, 1, 10, CmpPred::LtS, 4);
    let (entry, body, exit) = (BlockId(0), BlockId(2), BlockId(3));
    let profile = estimate_wu_larus_frequencies(&arena);
    assert!(profile.converged);
    assert_eq!(
        (
            profile.edge_prob_bps(header, body),
            profile.edge_prob_bps(header, exit),
            profile.edge_prob_bps(body, header)
        ),
        (8_800, 1_200, 10_000)
    );
    let (hf, bf, ef) = (
        profile.block_freq(header),
        profile.block_freq(body),
        profile.block_freq(exit),
    );
    assert_eq!(profile.block_freq(entry), ENTRY_BLOCK_FREQ);
    assert!(
        hf > 80_000 && hf <= 83_334 && bf > 70_000 && bf < hf && (9_900..=10_000).contains(&ef)
    );
    assert_eq!(profile, estimate_wu_larus_frequencies(&arena));
}

#[test]
fn wu_larus_unreachable_block_gets_zero_probability() {
    let mut ir = TestIr::new();
    let [b0, b_unreach, b_ok] = ir.blocks();
    ir.sw(b0);
    let (cond, val) = (ir.param(0, TY_BOOL), ir.const_i64(7));
    ir.br(b0, cond, b_ok, b_unreach);
    ir.sw(b_unreach);
    ir.op(OpCode::Unreachable, TestIr::term(), 0, 0, 0, TY_UNIT);
    ir.sw(b_ok);
    ir.ret(val);
    let p = estimate_wu_larus_frequencies(&ir.finish(2));
    assert_eq!(
        (
            p.edge_prob_bps(b0, b_unreach),
            p.edge_prob_bps(b0, b_ok),
            p.block_freq(b_unreach),
            p.block_freq(b_ok)
        ),
        (0, 10_000, 0, 10_000)
    );
}
