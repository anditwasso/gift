// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `structurizer` (part 1: helpers, if/else, and phi lowering).

use super::{StructuredExpr as E, StructuredResult as R, StructuredStmt as S, *};
use crate::module::{TY_I64, TY_UNIT};
use crate::span::DebugSpan;
use crate::test_support::IrTestBuilder;
use crate::upq::{MultGrade, NodeMeta, UnwindTier, ZoneTag};

pub(super) struct TestCfg(pub(super) IrTestBuilder);

impl TestCfg {
    pub(super) fn new() -> Self {
        Self(IrTestBuilder::new())
    }
    pub(super) fn blks<const N: usize>(&mut self) -> [BlockId; N] {
        std::array::from_fn(|_| self.0.block())
    }
    pub(super) fn sw(&mut self, b: BlockId) {
        self.0.switch(b);
    }
    pub(super) fn jmp(&mut self, from: BlockId, to: BlockId) {
        self.0.jump(to);
        self.0.edge(from, to);
    }
    pub(super) fn br(&mut self, from: BlockId, cond: NodeId, t: BlockId, f: BlockId) {
        self.0.branch(cond, t, f);
        self.0.edges(&[(from, t), (from, f)]);
    }
    pub(super) fn ineg(&mut self, x: NodeId) -> NodeId {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let n = UpqNode::new(
            OpCode::INeg,
            meta,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            x.raw(),
            0,
            0,
        );
        self.0.inner_mut().emit(n, TY_I64, DebugSpan::DUMMY)
    }
    pub(super) fn trap(&mut self) {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::BoundedAbort,
            MultGrade::Zero,
            OperandEnc::Inline3,
        );
        let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        self.0.inner_mut().emit(
            UpqNode::new(OpCode::Trap, meta, flags, 0, 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
    }
    pub(super) fn check(self, fn_id: u32, expected: R) {
        let arena = self.0.finish(u64::from(fn_id), 1);
        assert!(arena.validate());
        assert_eq!(structurize_function(&arena), expected);
    }
}

pub(super) fn s_let(id: NodeId, expr: E) -> S {
    v_let(id, expr)
}
pub(super) fn s_assign(id: NodeId, expr: E) -> S {
    S::Assign {
        target_id: id.raw(),
        expr,
    }
}
pub(super) fn s_bin(op: OpCode, lhs: E, rhs: E) -> E {
    E::Binary {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
    }
}
pub(super) fn s_cmp(pred: CmpPred, lhs: E, rhs: E) -> E {
    E::Cmp {
        pred: pred.as_u32(),
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
    }
}

#[test]
fn fib_base_case_if_else_and_single_use_inlining() {
    let mut g = TestCfg::new();
    let [entry, then_blk, else_blk] = g.blks();
    g.sw(entry);
    let (n, c1) = (g.0.param(0), g.0.const_i64(1));
    let cmp = g.0.icmp(CmpPred::LeS, n, c1);
    g.br(entry, cmp, then_blk, else_blk);
    g.sw(then_blk);
    g.0.ret(n);
    g.sw(else_blk);
    let c1e = g.0.const_i64(1);
    let nm1 = g.0.bin(OpCode::ISub, n, c1e);
    let call1 = g.0.call(7, nm1, NodeId::NONE);
    let c2 = g.0.const_i64(2);
    let nm2 = g.0.bin(OpCode::ISub, n, c2);
    let call2 = g.0.call(7, nm2, NodeId::NONE);
    let sum = g.0.bin(OpCode::IAdd, call1, call2);
    g.0.ret(sum);
    g.check(
        7,
        R::Structured(vec![S::IfElse {
            cond: s_cmp(CmpPred::LeS, E::Param(0), E::ConstInt(1)),
            then_body: vec![S::Return(E::Param(0))],
            else_body: vec![
                s_let(
                    call1,
                    E::Call {
                        callee_id: 7,
                        args: vec![s_bin(OpCode::ISub, E::Param(0), E::ConstInt(1))],
                    },
                ),
                s_let(
                    call2,
                    E::Call {
                        callee_id: 7,
                        args: vec![s_bin(OpCode::ISub, E::Param(0), E::ConstInt(2))],
                    },
                ),
                S::Return(s_bin(
                    OpCode::IAdd,
                    E::Var(call1.raw()),
                    E::Var(call2.raw()),
                )),
            ],
        }]),
    );
}

#[test]
fn diamond_if_else_direct_return_and_phi_lowering() {
    // Case A: merge block has only `p = phi(t, f); return p` -> direct if-else return.
    let mut g = TestCfg::new();
    let [entry, then_blk, else_blk, merge] = g.blks();
    g.sw(entry);
    let (x, c0) = (g.0.param(0), g.0.const_i64(0));
    let cond = g.0.icmp(CmpPred::GtS, x, c0);
    g.br(entry, cond, then_blk, else_blk);
    g.sw(then_blk);
    let c1t = g.0.const_i64(1);
    let t_val = g.0.bin(OpCode::IAdd, x, c1t);
    g.jmp(then_blk, merge);
    g.sw(else_blk);
    let c1f = g.0.const_i64(1);
    let f_val = g.0.bin(OpCode::ISub, x, c1f);
    g.jmp(else_blk, merge);
    g.sw(merge);
    let phi = g.0.phi(&[(then_blk, t_val), (else_blk, f_val)]);
    g.0.ret(phi);
    g.check(
        10,
        R::Structured(vec![S::IfElse {
            cond: s_cmp(CmpPred::GtS, E::Param(0), E::ConstInt(0)),
            then_body: vec![S::Return(s_bin(OpCode::IAdd, E::Param(0), E::ConstInt(1)))],
            else_body: vec![S::Return(s_bin(OpCode::ISub, E::Param(0), E::ConstInt(1)))],
        }]),
    );

    // Case B: merge block continues after Phi (`return p * 2`) -> Let + per-arm Assign.
    let mut g2 = TestCfg::new();
    let [entry2, then2, else2, merge2] = g2.blks();
    g2.sw(entry2);
    let (x2, flag) = (g2.0.param(0), g2.0.const_bool(true));
    g2.br(entry2, flag, then2, else2);
    g2.sw(then2);
    let ten = g2.0.const_i64(10);
    let t2 = g2.0.bin(OpCode::IAdd, x2, ten);
    g2.jmp(then2, merge2);
    g2.sw(else2);
    let twenty = g2.0.const_i64(20);
    let f2 = g2.0.bin(OpCode::ISub, x2, twenty);
    g2.jmp(else2, merge2);
    g2.sw(merge2);
    let phi2 = g2.0.phi(&[(then2, t2), (else2, f2)]);
    let two = g2.0.const_i64(2);
    let doubled = g2.0.bin(OpCode::IMul, phi2, two);
    g2.0.ret(doubled);
    g2.check(
        11,
        R::Structured(vec![
            s_let(phi2, E::ConstInt(0)),
            S::IfElse {
                cond: E::ConstBool(true),
                then_body: vec![s_assign(
                    phi2,
                    s_bin(OpCode::IAdd, E::Param(0), E::ConstInt(10)),
                )],
                else_body: vec![s_assign(
                    phi2,
                    s_bin(OpCode::ISub, E::Param(0), E::ConstInt(20)),
                )],
            },
            S::Return(s_bin(OpCode::IMul, E::Var(phi2.raw()), E::ConstInt(2))),
        ]),
    );
}
