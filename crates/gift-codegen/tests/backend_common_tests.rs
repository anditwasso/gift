// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `gift_codegen::backend_common`.

use gift_codegen::backend_common::*;
use gift_codegen::regalloc::{ALLOCATABLE_REGS, CALLEE_SAVED_REGS, Location};
use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqFunctionArena,
    UpqNode, ZoneTag,
};

fn meta(grade: MultGrade) -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        grade,
        OperandEnc::Inline3,
    )
}

fn const_i64(val: i64, flags: NodeFlags) -> UpqNode {
    UpqNode::with_imm64(
        OpCode::ConstInt,
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        flags,
        val.cast_unsigned(),
        0,
    )
}

#[test]
fn analyze_immediate_constants_respects_target_ranges_and_use_sites() {
    let empty = UpqFunctionArena::new(1, 1);
    let empty_summary = analyze_immediate_constants(&empty, -2048, 2047);
    assert!(empty_summary.imm_only_consts.is_empty());
    assert!(empty_summary.use_counts.is_empty());

    let pure = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    let term = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
    let dead = NodeFlags::EMPTY.with(NodeFlags::IS_DEAD_OR_ERASED);

    let mut cfg = CfgBuilder::new();
    let b0 = cfg.new_block();
    cfg.switch_to_block(b0);

    let p0 = cfg.emit(
        UpqNode::new(OpCode::Param, meta(MultGrade::Unrestricted), pure, 0, 0, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let c_small_pos = cfg.emit(const_i64(42, pure), TY_I64, DebugSpan::DUMMY);
    let c_neg = cfg.emit(const_i64(-100, pure), TY_I64, DebugSpan::DUMMY);
    let c_u12_only = cfg.emit(const_i64(3000, pure), TY_I64, DebugSpan::DUMMY);
    let c_lhs_sub = cfg.emit(const_i64(7, pure), TY_I64, DebugSpan::DUMMY);
    let c_ret_used = cfg.emit(const_i64(9, pure), TY_I64, DebugSpan::DUMMY);
    let c_unused = cfg.emit(const_i64(5, pure), TY_I64, DebugSpan::DUMMY);

    // Immediate-only uses: IAdd(p0, 42), IAdd(t0, -100), ISub(t1, 3000)
    let t0 = cfg.emit(
        UpqNode::new(
            OpCode::IAdd,
            meta(MultGrade::Unrestricted),
            pure,
            p0.raw(),
            c_small_pos.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let t1 = cfg.emit(
        UpqNode::new(
            OpCode::IAdd,
            meta(MultGrade::Unrestricted),
            pure,
            t0.raw(),
            c_neg.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let t2 = cfg.emit(
        UpqNode::new(
            OpCode::ISub,
            meta(MultGrade::Unrestricted),
            pure,
            t1.raw(),
            c_u12_only.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    // Non-immediate LHS of ISub: ISub(7, t2)
    let t3 = cfg.emit(
        UpqNode::new(
            OpCode::ISub,
            meta(MultGrade::Unrestricted),
            pure,
            c_lhs_sub.raw(),
            t2.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    // Dead consumer must not count as a use or disqualify c_small_pos.
    let _dead_ret = cfg.emit(
        UpqNode::new(
            OpCode::Return,
            meta(MultGrade::Zero),
            dead,
            c_small_pos.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    // Live Return uses c_ret_used (mixed with an IAdd use) -> not immediate-only.
    let _t4 = cfg.emit(
        UpqNode::new(
            OpCode::IAdd,
            meta(MultGrade::Unrestricted),
            pure,
            t3.raw(),
            c_ret_used.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let _ret = cfg.emit(
        UpqNode::new(
            OpCode::Return,
            meta(MultGrade::Zero),
            term,
            c_ret_used.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    let arena = cfg.finish(2, 1);

    // RV64 i12: [-2048, 2047]
    let rv64 = analyze_immediate_constants(&arena, -2048, 2047);
    assert_eq!(rv64.use_count(c_small_pos), 1);
    assert_eq!(rv64.use_count(c_ret_used), 2);
    assert_eq!(rv64.use_count(c_unused), 0);
    assert!(rv64.is_imm_only(c_small_pos));
    assert!(rv64.is_imm_only(c_neg));
    assert!(!rv64.is_imm_only(c_u12_only));
    assert!(!rv64.is_imm_only(c_lhs_sub));
    assert!(!rv64.is_imm_only(c_ret_used));
    assert!(!rv64.is_imm_only(c_unused));

    // AArch64 u12: [0, 4095]
    let a64 = analyze_immediate_constants(&arena, 0, 4095);
    assert!(a64.is_imm_only(c_small_pos));
    assert!(!a64.is_imm_only(c_neg));
    assert!(a64.is_imm_only(c_u12_only));

    // x86-64 i32: [i32::MIN, i32::MAX]
    let x64 = analyze_immediate_constants(&arena, i64::from(i32::MIN), i64::from(i32::MAX));
    assert!(x64.is_imm_only(c_small_pos));
    assert!(x64.is_imm_only(c_neg));
    assert!(x64.is_imm_only(c_u12_only));
    assert!(!x64.is_imm_only(NodeId::NONE));
}

#[test]
fn is_leaf_function_detects_calls_indirect_calls_and_effects() {
    let pure = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    let term = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
    let dead = NodeFlags::EMPTY.with(NodeFlags::IS_DEAD_OR_ERASED);

    // Empty arena is a leaf.
    assert!(is_leaf_function(&UpqFunctionArena::new(1, 1)));

    // Pure arithmetic + Return + dead Call is still a leaf.
    let mut leaf_cfg = CfgBuilder::new();
    let b0 = leaf_cfg.new_block();
    leaf_cfg.switch_to_block(b0);
    let c = leaf_cfg.emit(const_i64(10, pure), TY_I64, DebugSpan::DUMMY);
    let _dead_call = leaf_cfg.emit(
        UpqNode::new(
            OpCode::Call,
            meta(MultGrade::Unrestricted),
            dead,
            1,
            NodeId::NONE.raw(),
            NodeId::NONE.raw(),
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    leaf_cfg.emit(
        UpqNode::new(OpCode::Return, meta(MultGrade::Zero), term, c.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    assert!(is_leaf_function(&leaf_cfg.finish(2, 1)));

    // Live Call, CallIndirect, and EffPerform each mark the function non-leaf.
    for op in [OpCode::Call, OpCode::CallIndirect, OpCode::EffPerform] {
        let mut cfg = CfgBuilder::new();
        let blk = cfg.new_block();
        cfg.switch_to_block(blk);
        let res = cfg.emit(
            UpqNode::new(
                op,
                meta(MultGrade::Unrestricted),
                NodeFlags::EMPTY,
                1,
                NodeId::NONE.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(OpCode::Return, meta(MultGrade::Zero), term, res.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        assert!(
            !is_leaf_function(&cfg.finish(3, 1)),
            "expected {op:?} to be non-leaf"
        );
    }
}

#[test]
fn is_power_of_two_shift_covers_boundaries_and_non_powers() {
    for non_pow in [
        i64::MIN,
        -16,
        -2,
        -1,
        0,
        1,
        3,
        5,
        6,
        12,
        (1_i64 << 62) + 1,
        i64::MAX,
    ] {
        assert_eq!(
            is_power_of_two_shift(non_pow),
            None,
            "unexpected shift for {non_pow}"
        );
    }
    for k in 1u8..63 {
        let val = 1_i64 << k;
        assert_eq!(
            is_power_of_two_shift(val),
            Some(k),
            "expected 2^{k} -> Some({k})"
        );
    }
}

#[test]
fn regalloc_helpers_and_metrics_default_behave_deterministically() {
    assert!(is_allocatable_reg(ALLOCATABLE_REGS[0]));
    assert!(is_callee_saved_reg(CALLEE_SAVED_REGS[0]));
    assert!(!is_callee_saved_reg(8));

    let locs = [
        Some(Location::Reg(15)),
        Some(Location::SpillSlot(0)),
        Some(Location::Reg(8)),
        Some(Location::Reg(3)),
        Some(Location::Reg(15)),
        None,
    ];
    assert_eq!(collect_used_callee_saved(&locs), vec![3, 15]);
    assert_eq!(NativeCodegenMetrics::default().code_bytes, 0);
}

#[test]
fn sha256_digest_matches_fips_180_4_test_vectors() {
    // FIPS 180-4 / NIST empty string ""
    let expected_empty: [u8; 32] = [
        0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f, 0xb9,
        0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b, 0x78, 0x52,
        0xb8, 0x55,
    ];
    assert_eq!(sha256_digest(b""), expected_empty);

    // FIPS 180-4 single-block vector "abc"
    let expected_abc: [u8; 32] = [
        0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22,
        0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00,
        0x15, 0xad,
    ];
    assert_eq!(sha256_digest(b"abc"), expected_abc);

    // FIPS 180-4 two-block boundary vector (56 bytes -> triggers extra padding block)
    let expected_56: [u8; 32] = [
        0x24, 0x8d, 0x6a, 0x61, 0xd2, 0x06, 0x38, 0xb8, 0xe5, 0xc0, 0x26, 0x93, 0x0c, 0x3e, 0x60,
        0x39, 0xa3, 0x3c, 0xe4, 0x59, 0x64, 0xff, 0x21, 0x67, 0xf6, 0xec, 0xed, 0xd4, 0x19, 0xdb,
        0x06, 0xc1,
    ];
    assert_eq!(
        sha256_digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        expected_56
    );
}

#[test]
fn alignment_and_struct_layout_helpers_handle_boundaries() {
    assert_eq!(align_up_u64(0, 16), 0);
    assert_eq!(align_up_u64(1, 16), 16);
    assert_eq!(align_up_u64(16, 16), 16);
    assert_eq!(align_up_u64(17, 16), 32);
    assert_eq!(align_up_u64(4097, 4096), 8192);
    assert_eq!(align_up_u64(13, 0), 13);
    assert_eq!(align_up_u64(13, 1), 13);
    assert_eq!(align_up_u64(10, 6), 12);
    assert_eq!(align_up_u64(u64::MAX, 16), u64::MAX);

    assert_eq!(align_up_usize(0, 8), 0);
    assert_eq!(align_up_usize(5, 8), 8);
    assert_eq!(align_up_usize(8, 8), 8);
    assert_eq!(align_up_usize(4097, 4096), 8192);
    assert_eq!(align_up_usize(7, 0), 7);
    assert_eq!(align_up_usize(7, 1), 7);
    assert_eq!(align_up_usize(usize::MAX, 8), usize::MAX);

    assert_eq!(struct_field_byte_offset(0), 0);
    assert_eq!(struct_field_byte_offset(1), 8);
    assert_eq!(struct_field_byte_offset(5), 40);
    assert_eq!(struct_total_byte_size(0), 0);
    assert_eq!(struct_total_byte_size(1), 8);
    assert_eq!(struct_total_byte_size(4), 32);
}

fn simulate_moves(initial: &[u32; 8], moves: &[(u32, u32)]) -> [u32; 8] {
    let mut regs = *initial;
    for &(dst, src) in moves {
        regs[dst as usize] = regs[src as usize];
    }
    regs
}

#[test]
fn resolve_parallel_copies_handles_self_moves_chains_and_cycles() {
    const SCRATCH: u32 = 7;
    let initial = [10, 20, 30, 40, 50, 60, 70, 0];

    // Self-move elision.
    assert!(resolve_parallel_copies(&[(1, 1), (2, 2)], SCRATCH).is_empty());

    // Chain: (1 <- 2, 2 <- 3), tested in both input orders.
    for chain in [&[(1, 2), (2, 3)][..], &[(2, 3), (1, 2)][..]] {
        let seq = resolve_parallel_copies(chain, SCRATCH);
        assert_eq!(seq, vec![(1, 2), (2, 3)]);
        let after = simulate_moves(&initial, &seq);
        assert_eq!(after[1], initial[2]);
        assert_eq!(after[2], initial[3]);
        assert_eq!(after[3], initial[3]);
    }

    // Swap cycle: (1 <- 2, 2 <- 1).
    let swap_seq = resolve_parallel_copies(&[(1, 2), (2, 1)], SCRATCH);
    assert_eq!(swap_seq, vec![(SCRATCH, 1), (1, 2), (2, SCRATCH)]);
    let after_swap = simulate_moves(&initial, &swap_seq);
    assert_eq!(after_swap[1], initial[2]);
    assert_eq!(after_swap[2], initial[1]);

    // 3-cycle + independent chain + self-move in one batch.
    let mixed = [(1, 2), (2, 3), (3, 1), (4, 5), (5, 5), (0, 1)];
    let mixed_seq = resolve_parallel_copies(&mixed, SCRATCH);
    let after_mixed = simulate_moves(&initial, &mixed_seq);
    assert_eq!(after_mixed[0], initial[1]);
    assert_eq!(after_mixed[1], initial[2]);
    assert_eq!(after_mixed[2], initial[3]);
    assert_eq!(after_mixed[3], initial[1]);
    assert_eq!(after_mixed[4], initial[5]);
    assert_eq!(after_mixed[5], initial[5]);
}
