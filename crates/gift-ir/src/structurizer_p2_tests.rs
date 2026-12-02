// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `structurizer` (part 2: inlining, loops, fallback, select/trap).

use super::p1_tests::{TestCfg, s_assign, s_bin, s_cmp, s_let};
use super::{StructuredExpr as E, StructuredResult as R, StructuredStmt as S, *};

#[test]
fn single_use_constant_inlining_preserves_multi_use_binding() {
    let mut g = TestCfg::new();
    let [entry] = g.blks();
    g.sw(entry);
    let (v0, c1) = (g.0.param(0), g.0.const_i64(1));
    let diff = g.0.bin(OpCode::ISub, v0, c1);
    let sq = g.0.bin(OpCode::IMul, diff, diff);
    g.0.ret(sq);
    g.check(
        12,
        R::Structured(vec![
            s_let(diff, s_bin(OpCode::ISub, E::Param(0), E::ConstInt(1))),
            S::Return(s_bin(OpCode::IMul, E::Var(diff.raw()), E::Var(diff.raw()))),
        ]),
    );
}

#[test]
fn natural_while_loop_reconstruction() {
    let mut g = TestCfg::new();
    let [preheader, header, body, exit] = g.blks();
    g.sw(preheader);
    let (n, zero) = (g.0.param(0), g.0.const_i64(0));
    g.jmp(preheader, header);
    g.sw(header);
    let (acc_next_id, i_next_id) = (NodeId(7), NodeId(9));
    let acc = g.0.phi(&[(preheader, zero), (body, acc_next_id)]);
    let i = g.0.phi(&[(preheader, zero), (body, i_next_id)]);
    let cond = g.0.icmp(CmpPred::LtS, i, n);
    g.br(header, cond, body, exit);
    g.sw(body);
    assert_eq!(g.0.bin(OpCode::IAdd, acc, i), acc_next_id);
    let one = g.0.const_i64(1);
    assert_eq!(g.0.bin(OpCode::IAdd, i, one), i_next_id);
    g.jmp(body, header);
    g.sw(exit);
    g.0.ret(acc);
    g.check(
        13,
        R::Structured(vec![
            s_let(acc, E::ConstInt(0)),
            s_let(i, E::ConstInt(0)),
            S::WhileLoop {
                cond: s_cmp(CmpPred::LtS, E::Var(i.raw()), E::Param(0)),
                body: vec![
                    s_assign(acc, s_bin(OpCode::IAdd, E::Var(acc.raw()), E::Var(i.raw()))),
                    s_assign(i, s_bin(OpCode::IAdd, E::Var(i.raw()), E::ConstInt(1))),
                ],
            },
            S::Return(E::Var(acc.raw())),
        ]),
    );
}

#[test]
fn natural_while_loop_inverts_exit_on_true_branch() {
    let mut g = TestCfg::new();
    let [preheader, header, body, exit] = g.blks();
    g.sw(preheader);
    let (n, zero) = (g.0.param(0), g.0.const_i64(0));
    g.jmp(preheader, header);
    g.sw(header);
    let i_next_id = NodeId(7);
    let i = g.0.phi(&[(preheader, zero), (body, i_next_id)]);
    let done = g.0.icmp(CmpPred::GeS, i, n);
    g.br(header, done, exit, body);
    g.sw(body);
    let one = g.0.const_i64(1);
    assert_eq!(g.0.bin(OpCode::IAdd, i, one), i_next_id);
    g.jmp(body, header);
    g.sw(exit);
    g.0.ret(i);
    g.check(
        14,
        R::Structured(vec![
            s_let(i, E::ConstInt(0)),
            S::WhileLoop {
                cond: s_cmp(CmpPred::LtS, E::Var(i.raw()), E::Param(0)),
                body: vec![s_assign(
                    i,
                    s_bin(OpCode::IAdd, E::Var(i.raw()), E::ConstInt(1)),
                )],
            },
            S::Return(E::Var(i.raw())),
        ]),
    );
}

#[test]
fn irreducible_two_entry_loop_returns_fallback() {
    let mut g = TestCfg::new();
    let [b0, b1, b2, b3] = g.blks();
    g.sw(b0);
    let c = g.0.const_bool(true);
    g.br(b0, c, b1, b2);
    g.sw(b1);
    g.br(b1, c, b2, b3);
    g.sw(b2);
    g.br(b2, c, b1, b3);
    g.sw(b3);
    let z = g.0.const_i64(0);
    g.0.ret(z);
    g.check(15, R::IrreducibleFallback);
}

#[test]
fn unary_select_and_trap_lowering() {
    let mut g = TestCfg::new();
    let [entry, ok_blk, trap_blk] = g.blks();
    g.sw(entry);
    let (x, zero) = (g.0.param(0), g.0.const_i64(0));
    let cond = g.0.icmp(CmpPred::GeS, x, zero);
    g.br(entry, cond, ok_blk, trap_blk);
    g.sw(ok_blk);
    let neg_x = g.ineg(x);
    let is_pos = g.0.icmp(CmpPred::GtS, x, zero);
    let sel = g.0.select(is_pos, x, neg_x);
    g.0.ret(sel);
    g.sw(trap_blk);
    g.trap();
    g.check(
        16,
        R::Structured(vec![S::IfElse {
            cond: s_cmp(CmpPred::GeS, E::Param(0), E::ConstInt(0)),
            then_body: vec![S::Return(E::Select {
                cond: Box::new(s_cmp(CmpPred::GtS, E::Param(0), E::ConstInt(0))),
                t: Box::new(E::Param(0)),
                f: Box::new(E::Unary {
                    op: OpCode::INeg,
                    val: Box::new(E::Param(0)),
                }),
            })],
            else_body: vec![S::Trap],
        }]),
    );
}
