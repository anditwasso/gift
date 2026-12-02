// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `liveness_layout` (part 1: liveness & Pettis-Hansen basics).

use super::*;
use crate::module::{CfgBuilder, TY_BOOL, TY_I64, TY_UNIT};
use crate::span::DebugSpan;
use crate::upq::{MultGrade, NodeMeta, TypeId, UnwindTier, ZoneTag};

pub(super) struct TestCfg(CfgBuilder);

impl TestCfg {
    pub(super) fn new() -> Self {
        Self(CfgBuilder::new())
    }
    pub(super) fn blocks<const N: usize>(&mut self) -> [BlockId; N] {
        std::array::from_fn(|_| self.0.new_block())
    }
    pub(super) fn at(&mut self, b: BlockId) {
        self.0.switch_to_block(b);
    }
    pub(super) fn edges(&mut self, es: &[(BlockId, BlockId)]) {
        for &(s, d) in es {
            self.0.add_edge(s, d);
        }
    }
    pub(super) fn finish(self, id: u32) -> UpqFunctionArena {
        self.0.finish(u64::from(id), 1)
    }

    fn pure(&mut self, op: OpCode, a: u32, b: u32, ty: TypeId) -> NodeId {
        let m = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        self.0.emit(
            UpqNode::new(op, m, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), a, b, 0),
            ty,
            DebugSpan::DUMMY,
        )
    }

    pub(super) fn term(
        &mut self,
        op: OpCode,
        unwind: UnwindTier,
        a: u32,
        b: u32,
        c: u32,
    ) -> NodeId {
        let m = NodeMeta::pack(ZoneTag::ZoneA, unwind, MultGrade::Zero, OperandEnc::Inline3);
        let f = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        self.0
            .emit(UpqNode::new(op, m, f, a, b, c), TY_UNIT, DebugSpan::DUMMY)
    }

    pub(super) fn param(&mut self, idx: u32, ty: TypeId) -> NodeId {
        self.pure(OpCode::Param, idx, 0, ty)
    }
    pub(super) fn iadd(&mut self, a: NodeId, b: NodeId) -> NodeId {
        self.pure(OpCode::IAdd, a.raw(), b.raw(), TY_I64)
    }
    pub(super) fn ret(&mut self, val: NodeId) -> NodeId {
        self.term(OpCode::Return, UnwindTier::NoUnwind, val.raw(), 0, 0)
    }
    pub(super) fn jump(&mut self, target: BlockId) {
        self.term(OpCode::Jump, UnwindTier::NoUnwind, target.raw(), 0, 0);
    }
    pub(super) fn branch(&mut self, c: NodeId, t: BlockId, f: BlockId) -> NodeId {
        self.term(
            OpCode::Branch,
            UnwindTier::NoUnwind,
            c.raw(),
            t.raw(),
            f.raw(),
        )
    }
    pub(super) fn i64(&mut self, val: u64) -> NodeId {
        let node = UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val,
            0,
        );
        self.0.emit(node, TY_I64, DebugSpan::DUMMY)
    }
}

pub(super) fn field(
    name: &str,
    size_bytes: u32,
    align_bytes: u32,
    hot_weight: u32,
    cw: bool,
) -> FieldSpec {
    FieldSpec {
        name: String::from(name),
        size_bytes,
        align_bytes,
        hot_weight,
        concurrent_write: cw,
    }
}

#[test]
fn liveness_straight_line_identifies_exact_last_use_for_move() {
    let mut g = TestCfg::new();
    let [b0] = g.blocks();
    g.at(b0);
    let (p0, c1) = (g.param(0, TY_I64), g.i64(1));
    let u1 = g.iadd(p0, c1);
    let u2 = g.iadd(p0, u1);
    let ret = g.ret(u2);

    let res = compute_liveness_and_last_uses(&g.finish(1));
    assert!(res.converged && res.live_in[0].is_empty() && res.live_out[0].is_empty());
    assert!(res.loop_carried_values.is_empty());
    assert!(!res.can_move_at(p0.raw(), u1.raw()));
    assert!(res.can_move_at(p0.raw(), u2.raw()));
    assert_eq!(res.last_use_nodes.get(&p0.raw()).copied(), Some(u2.raw()));
    assert!(res.can_move_at(c1.raw(), u1.raw()));
    assert!(res.can_move_at(u1.raw(), u2.raw()));
    assert!(res.can_move_at(u2.raw(), ret.raw()));
}

#[test]
fn liveness_diamond_cfg_propagates_live_in_out_and_last_use() {
    let mut g = TestCfg::new();
    let [b0, b1, b2, b3] = g.blocks();
    g.at(b0);
    let (p0, cond) = (g.param(0, TY_I64), g.param(1, TY_BOOL));
    let br = g.branch(cond, b1, b2);
    g.at(b1);
    let c1 = g.i64(10);
    let x1 = g.iadd(p0, c1);
    g.jump(b3);
    g.at(b2);
    g.i64(20);
    g.jump(b3);
    g.at(b3);
    let c3 = g.i64(30);
    let y = g.iadd(p0, c3);
    g.ret(y);
    g.edges(&[(b0, b1), (b0, b2), (b1, b3), (b2, b3)]);

    let res = compute_liveness_and_last_uses(&g.finish(2));
    assert!(res.converged);
    for set in [
        &res.live_out[b0.index()],
        &res.live_in[b1.index()],
        &res.live_out[b1.index()],
        &res.live_in[b2.index()],
        &res.live_out[b2.index()],
        &res.live_in[b3.index()],
    ] {
        assert!(set.contains(&p0.raw()));
    }
    assert!(res.can_move_at(cond.raw(), br.raw()));
    assert!(!res.can_move_at(p0.raw(), x1.raw()));
    assert!(res.can_move_at(p0.raw(), y.raw()));
    assert_eq!(res.last_use_nodes.get(&p0.raw()).copied(), Some(y.raw()));
}

#[test]
fn liveness_blocks_move_for_value_live_across_loop_back_edge() {
    let mut g = TestCfg::new();
    let [b0, b1, b2] = g.blocks();
    g.at(b0);
    let (p0, cond) = (g.param(0, TY_I64), g.param(1, TY_BOOL));
    g.jump(b1);
    g.at(b1);
    let local_c = g.i64(7);
    let tmp = g.iadd(p0, local_c);
    let loop_br = g.branch(cond, b1, b2);
    g.at(b2);
    let ret = g.ret(tmp);
    g.edges(&[(b0, b1), (b1, b1), (b1, b2)]);

    let res = compute_liveness_and_last_uses(&g.finish(3));
    assert!(res.converged);
    assert!(res.loop_carried_values.contains(&p0.raw()));
    assert!(res.loop_carried_values.contains(&cond.raw()));
    assert!(!res.loop_carried_values.contains(&local_c.raw()));
    assert!(!res.can_move_at(p0.raw(), tmp.raw()));
    assert!(!res.can_move_at(cond.raw(), loop_br.raw()));
    assert!(!res.last_use_nodes.contains_key(&p0.raw()));
    assert!(res.can_move_at(local_c.raw(), tmp.raw()));
    assert!(res.can_move_at(tmp.raw(), ret.raw()));
}

#[test]
fn pettis_hansen_sinks_cold_trap_blocks_and_chains_hot_fallthroughs() {
    let mut g = TestCfg::new();
    let [b0, b1, b2, b3] = g.blocks();
    g.at(b0);
    let cond = g.param(0, TY_BOOL);
    g.branch(cond, b1, b2);
    g.at(b1);
    g.term(OpCode::Trap, UnwindTier::BoundedAbort, 0, 0, 0);
    g.at(b2);
    let v = g.i64(42);
    g.jump(b3);
    g.at(b3);
    g.ret(v);
    g.edges(&[(b0, b1), (b0, b2), (b2, b3)]);

    let plan = plan_pettis_hansen_layout(&g.finish(10));
    assert_eq!(plan.ordered_blocks, vec![0, 2, 3, 1]);
    assert_eq!(plan.cold_blocks, vec![1]);
    assert_eq!(plan.fallthrough_edges, 2);
}
