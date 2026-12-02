// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `test_support`.

use super::*;

#[test]
fn single_block_arith_and_call_validates() {
    let mut b = IrTestBuilder::new();
    let entry = b.block();
    b.switch(entry);
    let p0 = b.param(0);
    let p1 = b.param(1);
    let c7 = b.const_i64(7);
    let sum = b.bin(OpCode::IAdd, p0, p1);
    let called = b.call(2, sum, c7);
    let quot = b.bin(OpCode::IDivS, called, c7);
    b.ret(quot);

    let arena = b.finish(1, 2);
    assert!(arena.validate());
    assert_eq!(arena.fn_def_id, 1);
    assert_eq!(arena.spine_epoch, 2);
    assert_eq!(arena.block_count(), 1);
    assert_eq!(arena.node_count(), 7);
    assert_eq!(arena.node(c7).and_then(|n| n.imm64()), Some(7));
    assert_eq!(arena.node_type(c7), Some(TY_I64));
    assert_eq!(
        arena.node(called).and_then(|n| n.opcode()),
        Some(OpCode::Call)
    );
    assert_eq!(
        arena.node(called).map(|n| (n.a, n.b, n.c)),
        Some((2, sum.raw(), c7.raw()))
    );
    assert_eq!(
        arena
            .node(quot)
            .map(|n| (n.flags & NodeFlags::IS_PURE) != 0),
        Some(false)
    );
}

#[test]
fn diamond_cfg_branch_icmp_select_phi_validates() {
    let mut b = IrTestBuilder::new();
    let (b0, b1, b2, b3) = (b.block(), b.block(), b.block(), b.block());

    b.switch(b0);
    let x = b.param(0);
    let zero = b.const_i64(0);
    let flag = b.const_bool(true);
    let is_pos = b.icmp(CmpPred::GtS, x, zero);
    b.branch(is_pos, b1, b2);

    b.switch(b1);
    let one = b.const_i64(1);
    let inc = b.bin(OpCode::IAdd, x, one);
    let picked = b.select(flag, inc, zero);
    b.jump(b3);

    b.switch(b2);
    let neg_one = b.const_i64(-1);
    let dec = b.bin(OpCode::IAdd, x, neg_one);
    b.jump(b3);

    b.switch(b3);
    let merged = b.phi(&[(b1, picked), (b2, dec)]);
    b.ret(merged);

    b.edge(b0, b1).edge(b0, b2).edge(b1, b3).edge(b2, b3);

    let arena = b.finish(10, 1);
    assert!(arena.validate());
    assert_eq!(arena.block_count(), 4);

    let span0 = arena.block(b0).expect("entry block span");
    let succs0 = arena
        .ext_slice(span0.succ_start, span0.succ_len)
        .expect("entry succs");
    assert!(succs0.contains(&b1.raw()));
    assert!(succs0.contains(&b2.raw()));

    let span3 = arena.block(b3).expect("merge block span");
    let preds3 = arena
        .ext_slice(span3.pred_start, span3.pred_len)
        .expect("merge preds");
    assert!(preds3.contains(&b1.raw()));
    assert!(preds3.contains(&b2.raw()));

    assert_eq!(arena.node_type(flag), Some(TY_BOOL));
    assert_eq!(arena.node_type(is_pos), Some(TY_BOOL));
    assert_eq!(
        arena.node(is_pos).and_then(|n| CmpPred::from_u32(n.c)),
        Some(CmpPred::GtS)
    );
}

#[test]
fn module_helper_attaches_valid_arena_and_signature() {
    let mut module = make_test_module("test_support_demo");
    assert_eq!(module.types.len(), 6);

    let mut b = IrTestBuilder::new();
    let entry = b.block();
    b.switch(entry);
    let p0 = b.param(0);
    let c42 = b.const_i64(42);
    let out = b.bin(OpCode::IAdd, p0, c42);
    b.ret(out);

    let arena = b.finish_into_module(&mut module, 7, "add42", 1);
    assert!(arena.validate());
    assert_eq!(
        module.find_fn_by_id(7).map(UpqFunctionArena::node_count),
        Some(4)
    );
    let sig = module.find_sig_by_name("add42").expect("add42 signature");
    assert_eq!(sig.fn_def_id, 7);
    assert_eq!(sig.param_count, 1);
    assert_eq!(sig.param_types, vec![TY_I64]);
    assert_eq!(sig.ret_type, TY_I64);
}
