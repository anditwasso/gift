// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `sccp_gvn_licm` (part 3: algebraic identities and branch/phi pruning).

use super::p1_tests::{IrB, op_of};
use super::*;
use crate::module::TY_I64;

#[test]
fn sccp_and_gvn_fold_algebraic_identities_and_select() {
    let build = || {
        let mut b = IrB::new();
        let b0 = b.blk();
        b.switch(b0);
        let (x, y) = (b.param(0), b.param(1));
        let (c0, c1, ct, cf) = (b.ci(0), b.ci(1), b.cb(true), b.cb(false));
        let add0 = b.bin(OpCode::IAdd, x, c0);
        let sub0 = b.bin(OpCode::ISub, x, c0);
        let mul1 = b.bin(OpCode::IMul, x, c1);
        let mul0 = b.bin(OpCode::IMul, x, c0);
        let sub_self = b.bin(OpCode::ISub, x, x);
        let and0 = b.bin(OpCode::BitAnd, x, c0);
        let or0 = b.bin(OpCode::BitOr, x, c0);
        let xor_self = b.bin(OpCode::BitXor, x, x);
        let sel_t = b.sel(ct, x, y, TY_I64);
        let sel_f = b.sel(cf, x, y, TY_I64);
        let use_id = b.bin(OpCode::IAdd, add0, or0);
        let use_sel = b.bin(OpCode::ISub, sel_t, sel_f);
        b.ret(use_sel);
        (
            b.finish(12, 2),
            [
                x, y, add0, sub0, mul1, mul0, sub_self, and0, or0, xor_self, sel_t, sel_f, use_id,
                use_sel,
            ],
        )
    };

    let (mut sccp_arena, ids) = build();
    assert_eq!(run_sccp(&mut sccp_arena).folded_constants, 10);
    assert!(sccp_arena.validate());

    let (mut gvn_arena, _) = build();
    assert_eq!(run_gvn(&mut gvn_arena).eliminated_expressions, 10);
    assert!(gvn_arena.validate());

    let [
        x,
        y,
        add0,
        sub0,
        mul1,
        mul0,
        sub_self,
        and0,
        or0,
        xor_self,
        sel_t,
        sel_f,
        use_id,
        use_sel,
    ] = ids;
    for arena in [&sccp_arena, &gvn_arena] {
        for zeroed in [mul0, sub_self, and0, xor_self] {
            assert_eq!(arena.node(zeroed).and_then(const_int_value), Some(0));
        }
        for erased in [add0, sub0, mul1, or0, sel_t, sel_f] {
            assert_eq!(op_of(arena, erased), Some(OpCode::Nop));
        }
        assert_eq!(
            arena.node(use_id).map(|n| (n.a, n.b)),
            Some((x.raw(), x.raw()))
        );
        assert_eq!(
            arena.node(use_sel).map(|n| (n.a, n.b)),
            Some((x.raw(), y.raw()))
        );
    }
}

#[test]
fn sccp_prunes_constant_branches_from_icmp_and_select_and_folds_non_const_phi() {
    let mut b = IrB::new();
    let (b0, b1, b2, b3) = (b.blk(), b.blk(), b.blk(), b.blk());
    b.switch(b0);
    let (x, c0, c3, c10, cf) = (b.param(0), b.ci(0), b.ci(3), b.ci(10), b.cb(false));
    let cmp_const = b.icmp(CmpPred::LtS, c3, c10);
    let cmp_refl = b.icmp(CmpPred::Eq, x, x);
    let sel_cond = b.sel(cmp_const, cmp_refl, cf, TY_BOOL);
    let br = b.br(sel_cond, b1, b2);
    b.switch(b1);
    let v1 = b.bin(OpCode::IAdd, x, c0);
    b.jmp(b3);
    b.switch(b2);
    let v2 = b.bin(OpCode::IAdd, x, c10);
    b.jmp(b3);
    b.switch(b3);
    let phi = b.phi(&[(b1, v1), (b2, v2)]);
    let ret = b.ret(phi);
    b.edges(&[(b0, b1), (b0, b2), (b1, b3), (b2, b3)]);

    let mut arena = b.finish(13, 1);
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
    for n in [cmp_const, cmp_refl, sel_cond] {
        assert_eq!(arena.node(n).and_then(const_bool_value), Some(true));
    }
    let br_node = arena.node(br).expect("branch node");
    assert_eq!(
        (br_node.opcode(), br_node.a),
        (Some(OpCode::Jump), b1.raw())
    );
    assert_eq!(op_of(&arena, v1), Some(OpCode::Nop));
    assert_eq!(op_of(&arena, phi), Some(OpCode::Nop));
    assert_eq!(arena.node(ret).map(|n| n.a), Some(x.raw()));
}

#[test]
fn sccp_removes_dead_phi_incoming_edge_on_branch_simplification() {
    let mut b = IrB::new();
    let (b0, b1, b2, b3, b4) = (b.blk(), b.blk(), b.blk(), b.blk(), b.blk());
    b.switch(b0);
    let (cond, x, y, z) = (b.param(0), b.param(1), b.param(2), b.param(3));
    b.br(cond, b1, b2);

    // b1 has a constant-true branch: jumps to b4, never to b3 (untaken).
    b.switch(b1);
    let ct = b.cb(true);
    b.br(ct, b4, b3);

    // b2 and b4 both jump to b3 (live), so b3's Phi keeps 2 live edges.
    b.switch(b2);
    b.jmp(b3);
    b.switch(b4);
    b.jmp(b3);
    b.switch(b3);
    let phi = b.phi(&[(b1, x), (b2, y), (b4, z)]);
    b.ret(phi);
    b.edges(&[(b0, b1), (b0, b2), (b1, b4), (b1, b3), (b2, b3), (b4, b3)]);

    let mut arena = b.finish(14, 1);
    assert!(arena.validate());
    let stats = run_sccp(&mut arena);
    assert!(arena.validate());
    assert_eq!(stats.branches_simplified, 1);

    // b3's predecessor list must no longer contain b1.
    let b3_span = arena.block_spans[b3.index()];
    let preds = arena
        .ext_slice(b3_span.pred_start, b3_span.pred_len)
        .expect("b3 preds");
    assert!(!preds.contains(&b1.raw()));
    assert_eq!(preds.len(), 2);

    // b3's Phi must no longer contain the dead (b1, x) incoming pair.
    let phi_node = block_range(b3_span, arena.nodes.len())
        .map(|i| arena.nodes[i])
        .find(|node| node.opcode() == Some(OpCode::Phi))
        .expect("phi node in b3");
    let pairs = arena
        .ext_slice(phi_node.a, phi_node.b)
        .expect("phi ext slice");
    assert_eq!(pairs, &[b2.raw(), y.raw(), b4.raw(), z.raw()]);
}
