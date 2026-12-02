// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `sea_of_nodes_gcm` (part 1: builder, loop helpers, and hoisting).

use super::*;
use crate::span::DebugSpan;
use crate::upq::{MultGrade, NodeMeta, TypeId, UnwindTier, ZoneTag};

pub(super) const TY_I64: TypeId = TypeId(1);
pub(super) const TY_BOOL: TypeId = TypeId(2);
pub(super) const TY_UNIT: TypeId = TypeId::UNIT;
pub(super) const B0: BlockId = BlockId(0);
pub(super) const B1: BlockId = BlockId(1);
pub(super) const B2: BlockId = BlockId(2);
pub(super) const B3: BlockId = BlockId(3);

pub(super) struct TestBuilder {
    pub(super) arena: UpqFunctionArena,
}

impl TestBuilder {
    pub(super) fn new(fn_id: u32) -> Self {
        Self {
            arena: UpqFunctionArena::new(u64::from(fn_id), 1),
        }
    }

    pub(super) fn push_op(
        &mut self,
        op: OpCode,
        mult: MultGrade,
        enc: OperandEnc,
        flags: u16,
        a: u32,
        b: u32,
        c: u32,
        ty: TypeId,
    ) -> NodeId {
        let meta = NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, mult, enc);
        self.arena.push_node(
            UpqNode::new(op, meta, NodeFlags::EMPTY.with(flags), a, b, c),
            ty,
            DebugSpan::DUMMY,
        )
    }

    pub(super) fn op(&mut self, op: OpCode, flags: u16, a: u32, b: u32, ty: TypeId) -> NodeId {
        self.push_op(
            op,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
            flags,
            a,
            b,
            0,
            ty,
        )
    }

    pub(super) fn param(&mut self, idx: u32, ty: TypeId) -> NodeId {
        self.op(OpCode::Param, NodeFlags::IS_PURE, idx, 0, ty)
    }

    pub(super) fn const_i64(&mut self, val: u64) -> NodeId {
        let n = UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val,
            0,
        );
        self.arena.push_node(n, TY_I64, DebugSpan::DUMMY)
    }

    pub(super) fn bin_flags(&mut self, op: OpCode, a: NodeId, b: NodeId, flags: u16) -> NodeId {
        self.op(op, flags, a.raw(), b.raw(), TY_I64)
    }
    pub(super) fn bin(&mut self, op: OpCode, a: NodeId, b: NodeId) -> NodeId {
        self.bin_flags(op, a, b, NodeFlags::IS_PURE)
    }
    pub(super) fn load(&mut self, addr: NodeId) -> NodeId {
        self.op(OpCode::Load, 0, addr.raw(), 0, TY_I64)
    }
    pub(super) fn store(&mut self, addr: NodeId, val: NodeId) -> NodeId {
        self.op(OpCode::Store, 0, addr.raw(), val.raw(), TY_UNIT)
    }

    pub(super) fn term(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
        self.push_op(
            op,
            MultGrade::Zero,
            OperandEnc::Inline3,
            NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED,
            a,
            b,
            c,
            TY_UNIT,
        )
    }

    pub(super) fn phi(&mut self, incoming: &[(BlockId, NodeId)], ty: TypeId) -> NodeId {
        let flat: Vec<u32> = incoming
            .iter()
            .flat_map(|&(p, v)| [p.raw(), v.raw()])
            .collect();
        let (off, len) = self.arena.push_ext_operands(&flat);
        self.push_op(
            OpCode::Phi,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
            NodeFlags::IS_PURE,
            off,
            len,
            0,
            ty,
        )
    }

    pub(super) fn block<R>(
        &mut self,
        succs: &[BlockId],
        preds: &[BlockId],
        body: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let node_start = self.arena.node_count();
        let res = body(self);
        let node_len = self.arena.node_count() - node_start;
        let push = |arena: &mut UpqFunctionArena, blks: &[BlockId]| {
            if blks.is_empty() {
                (0, 0)
            } else {
                let raw: Vec<u32> = blks.iter().map(|b| b.raw()).collect();
                arena.push_ext_operands(&raw)
            }
        };
        let (succ_start, succ_len) = push(&mut self.arena, succs);
        let (pred_start, pred_len) = push(&mut self.arena, preds);
        let mut span = BlockSpan::new(node_start as u32, node_len as u32);
        (
            span.succ_start,
            span.succ_len,
            span.pred_start,
            span.pred_len,
        ) = (succ_start, succ_len, pred_start, pred_len);
        self.arena.push_block(span);
        res
    }
}

pub(super) fn verified_plan(arena: &UpqFunctionArena) -> GcmPlan {
    let plan = run_gcm(arena);
    assert!(verify_gcm_dominance_soundness(arena, &plan));
    plan
}

pub(super) fn build_loop_fn<R>(
    fn_id: u32,
    body_fn: impl FnOnce(&mut TestBuilder, NodeId, NodeId, NodeId) -> R,
) -> (UpqFunctionArena, R) {
    let mut b = TestBuilder::new(fn_id);
    let (p0, p1, cond) = b.block(&[B1], &[], |b| {
        let (p0, p1, c) = (b.param(0, TY_I64), b.param(1, TY_I64), b.param(2, TY_BOOL));
        b.term(OpCode::Jump, B1.raw(), 0, 0);
        (p0, p1, c)
    });
    b.block(&[B2, B3], &[B0, B2], |b| {
        b.term(OpCode::Branch, cond.raw(), B2.raw(), B3.raw());
    });
    let res = b.block(&[B1], &[B1], |b| {
        let r = body_fn(b, p0, p1, cond);
        b.term(OpCode::Jump, B1.raw(), 0, 0);
        r
    });
    b.block(&[], &[B1], |b| {
        b.term(OpCode::Return, p0.raw(), 0, 0);
    });
    (b.arena, res)
}

pub(super) fn build_hoist_loop_fn(fn_id: u32) -> (UpqFunctionArena, (NodeId, NodeId, NodeId)) {
    build_loop_fn(fn_id, |b, p0, p1, _| {
        let inv1 = b.bin(OpCode::IAdd, p0, p1);
        let inv2 = b.bin(OpCode::IMul, inv1, p0);
        (inv1, inv2, b.store(p1, inv2))
    })
}

#[test]
fn gcm_hoists_loop_invariant_pure_chain_out_of_loop() {
    let (arena, (inv1, inv2, st)) = build_hoist_loop_fn(1);
    let cfg = build_cfg_from_arena(&arena);
    assert_eq!(
        compute_natural_loop_depths(&cfg, &DomTree::compute(&cfg)),
        vec![0, 1, 1, 0]
    );
    let plan = verified_plan(&arena);
    assert_eq!(
        (
            plan.placement[inv1.index()],
            plan.placement[inv2.index()],
            plan.placement[st.index()]
        ),
        (B0.raw(), B0.raw(), B2.raw())
    );
    assert_eq!(
        (
            plan.hoisted_out_of_loops,
            plan.sunk_into_branches,
            plan.floating_nodes
        ),
        (2, 0, 2)
    );
}
