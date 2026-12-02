// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `sccp_gvn_licm` (part 1: IR builder and basic SCCP tests).

use super::*;
use crate::module::{CfgBuilder, TY_I64, TY_UNIT};
use crate::span::DebugSpan;
use crate::upq::ZoneTag;

pub(super) struct IrB(CfgBuilder);

impl IrB {
    pub(super) fn new() -> Self {
        Self(CfgBuilder::new())
    }
    pub(super) fn blk(&mut self) -> BlockId {
        self.0.new_block()
    }
    pub(super) fn switch(&mut self, b: BlockId) {
        self.0.switch_to_block(b);
    }
    pub(super) fn edges(&mut self, es: &[(BlockId, BlockId)]) {
        for &(u, v) in es {
            self.0.add_edge(u, v);
        }
    }
    pub(super) fn finish(self, id: u32, arity: u16) -> UpqFunctionArena {
        self.0.finish(u64::from(id), u64::from(arity))
    }
    pub(super) fn emit_pure(
        &mut self,
        op: OpCode,
        enc: OperandEnc,
        a: u32,
        b: u32,
        c: u32,
        ty: TypeId,
    ) -> NodeId {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            enc,
        );
        self.0.emit(
            UpqNode::new(op, meta, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), a, b, c),
            ty,
            DebugSpan::DUMMY,
        )
    }
    pub(super) fn emit_term(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        );
        let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        self.0.emit(
            UpqNode::new(op, meta, flags, a, b, c),
            TY_UNIT,
            DebugSpan::DUMMY,
        )
    }
    pub(super) fn ci(&mut self, v: i64) -> NodeId {
        let n = UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            v as u64,
            0,
        );
        self.0.emit(n, TY_I64, DebugSpan::DUMMY)
    }
    pub(super) fn cb(&mut self, v: bool) -> NodeId {
        self.emit_pure(
            OpCode::ConstBool,
            OperandEnc::Inline3,
            u32::from(v),
            0,
            0,
            TY_BOOL,
        )
    }
    pub(super) fn sel(&mut self, c: NodeId, t: NodeId, f: NodeId, ty: TypeId) -> NodeId {
        self.emit_pure(
            OpCode::Select,
            OperandEnc::Inline3,
            c.raw(),
            t.raw(),
            f.raw(),
            ty,
        )
    }
    pub(super) fn param(&mut self, idx: u32) -> NodeId {
        self.emit_pure(OpCode::Param, OperandEnc::Inline3, idx, 0, 0, TY_I64)
    }
    pub(super) fn bin(&mut self, op: OpCode, l: NodeId, r: NodeId) -> NodeId {
        self.emit_pure(op, OperandEnc::Inline3, l.raw(), r.raw(), 0, TY_I64)
    }
    pub(super) fn un(&mut self, op: OpCode, s: NodeId) -> NodeId {
        self.emit_pure(op, OperandEnc::Inline3, s.raw(), 0, 0, TY_I64)
    }
    pub(super) fn icmp(&mut self, p: CmpPred, l: NodeId, r: NodeId) -> NodeId {
        self.emit_pure(
            OpCode::ICmp,
            OperandEnc::Inline3,
            l.raw(),
            r.raw(),
            p.as_u32(),
            TY_BOOL,
        )
    }
    pub(super) fn br(&mut self, c: NodeId, t: BlockId, f: BlockId) -> NodeId {
        self.emit_term(OpCode::Branch, c.raw(), t.raw(), f.raw())
    }
    pub(super) fn jmp(&mut self, t: BlockId) -> NodeId {
        self.emit_term(OpCode::Jump, t.raw(), 0, 0)
    }
    pub(super) fn ret(&mut self, v: NodeId) -> NodeId {
        self.emit_term(OpCode::Return, v.raw(), 0, 0)
    }
    pub(super) fn phi(&mut self, pairs: &[(BlockId, NodeId)]) -> NodeId {
        let raw: Vec<u32> = pairs
            .iter()
            .flat_map(|&(b, n)| [b.raw(), n.raw()])
            .collect();
        let (off, len) = self.0.push_ext_operands(&raw);
        self.emit_pure(OpCode::Phi, OperandEnc::ExtSlice, off, len, 0, TY_I64)
    }
}

pub(super) fn op_of(arena: &UpqFunctionArena, id: NodeId) -> Option<OpCode> {
    arena.node(id).and_then(|n| n.opcode())
}

#[test]
fn sccp_eliminates_dead_branch_and_folds_phi_across_executable_edge() {
    let mut b = IrB::new();
    let (b0, b1, b2, b3) = (b.blk(), b.blk(), b.blk(), b.blk());
    b.switch(b0);
    let (c5_a, c5_b) = (b.ci(5), b.ci(5));
    let cond = b.icmp(CmpPred::Eq, c5_a, c5_b);
    let br = b.br(cond, b1, b2);
    b.switch(b1);
    let c10 = b.ci(10);
    let v1 = b.bin(OpCode::IAdd, c5_a, c10);
    b.jmp(b3);
    b.switch(b2);
    let v2 = b.ci(999);
    b.jmp(b3);
    b.switch(b3);
    let phi = b.phi(&[(b1, v1), (b2, v2)]);
    let c2 = b.ci(2);
    let mul = b.bin(OpCode::IMul, phi, c2);
    b.ret(mul);
    b.edges(&[(b0, b1), (b0, b2), (b1, b3), (b2, b3)]);

    let mut arena = b.finish(1, 1);
    assert!(arena.validate());
    let stats = run_sccp(&mut arena);
    assert!(arena.validate());
    assert_eq!(
        (
            stats.branches_simplified,
            stats.unreachable_blocks,
            stats.folded_phis
        ),
        (1, 1, 1)
    );
    assert!(stats.folded_constants >= 3);
    let br_node = arena.node(br).expect("branch node");
    assert_eq!(
        (br_node.opcode(), br_node.a),
        (Some(OpCode::Jump), b1.raw())
    );
    assert_eq!(
        const_int_value(arena.node(phi).expect("phi node")),
        Some(15)
    );
    assert_eq!(
        const_int_value(arena.node(mul).expect("mul node")),
        Some(30)
    );
}

#[test]
fn sccp_fail_closed_on_overflow_div_zero_and_bad_shift() {
    let mut b = IrB::new();
    let b0 = b.blk();
    b.switch(b0);
    let (max, min, one, zero, s64) = (b.ci(i64::MAX), b.ci(i64::MIN), b.ci(1), b.ci(0), b.ci(64));
    let ovf_add = b.bin(OpCode::IAdd, max, one);
    let ovf_neg = b.un(OpCode::INeg, min);
    let div_zero = b.bin(OpCode::IDivS, max, zero);
    let bad_shl = b.bin(OpCode::Shl, one, s64);
    let safe_add = b.bin(OpCode::IAdd, one, one);
    b.ret(safe_add);

    let mut arena = b.finish(2, 1);
    let stats = run_sccp(&mut arena);
    assert!(arena.validate());
    assert_eq!(stats.folded_constants, 1);
    for (id, expected) in [
        (ovf_add, OpCode::IAdd),
        (ovf_neg, OpCode::INeg),
        (div_zero, OpCode::IDivS),
        (bad_shl, OpCode::Shl),
    ] {
        assert_eq!(op_of(&arena, id), Some(expected));
    }
    assert_eq!(arena.node(safe_add).and_then(const_int_value), Some(2));
}
