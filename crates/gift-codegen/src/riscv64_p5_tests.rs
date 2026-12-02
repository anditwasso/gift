// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `riscv64` (part 5).

use super::p1_tests::*;
use super::*;
use gift_ir::module::{CfgBuilder, TY_I64};
use gift_ir::span::DebugSpan;
use gift_ir::upq::NodeFlags;

macro_rules! emit_n {
    ($cfg:expr, $op:ident, $m:expr, $f:expr, $a:expr, $b:expr, $c:expr, $ty:expr) => {
        $cfg.emit(
            UpqNode::new(OpCode::$op, $m, $f, $a, $b, $c),
            $ty,
            DebugSpan::DUMMY,
        )
    };
}

#[test]
fn rv64_pow2_imul_strength_reduces_to_slli() {
    use Rv64Reg as R;
    let mi = inl();
    let is_mul = |w: u32| {
        (w & 0x7F) == u32::from(OPCODE_OP) && ((w >> 25) & 0x7F) == 0x01 && ((w >> 12) & 0x7) == 0
    };

    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let p0 = emit_n!(cfg, Param, mi, NodeFlags::EMPTY, 0, 0, 0, TY_I64);
    let (c2, c8, c62) = (
        emit_const(&mut cfg, 2, NodeFlags::EMPTY),
        emit_const(&mut cfg, 8, NodeFlags::EMPTY),
        emit_const(&mut cfg, 1u64 << 62, NodeFlags::EMPTY),
    );
    let s1 = emit_n!(
        cfg,
        IMul,
        mi,
        NodeFlags::EMPTY,
        p0.raw(),
        c2.raw(),
        0,
        TY_I64
    );
    let s2 = emit_n!(
        cfg,
        IMul,
        mi,
        NodeFlags::EMPTY,
        c8.raw(),
        s1.raw(),
        0,
        TY_I64
    );
    let s3 = emit_n!(
        cfg,
        IMul,
        mi,
        NodeFlags::EMPTY,
        s2.raw(),
        c62.raw(),
        0,
        TY_I64
    );
    emit_ret(&mut cfg, s3);

    let words = lower_single_fn("rv64_slli_strength_reduction_test", 1, cfg.finish(1, 1));
    assert!(
        !words.iter().any(|&w| is_mul(w)),
        "expected zero MUL for power-of-two constants"
    );
    assert!(
        !words.iter().any(|&w| (w & 0x7F) == u32::from(OPCODE_LUI)),
        "expected dead constants elided"
    );
    assert!(!words.iter().any(|&w| {
        (w & 0x7F) == u32::from(OPCODE_OP_IMM)
            && ((w >> 12) & 0x7) == 0
            && ((w >> 7) & 0x1F) == R::T0.enc()
            && ((w >> 15) & 0x1F) == R::ZERO.enc()
    }));
    let shamts: Vec<u32> = words
        .iter()
        .filter_map(|&w| {
            ((w & 0x7F) == u32::from(OPCODE_OP_IMM) && ((w >> 12) & 0x7) == 0b001)
                .then_some((w >> 20) & 0x3F)
        })
        .collect();
    assert_eq!(shamts, vec![1, 3, 62]);

    // Non-power-of-two / out-of-range (3, 1, -8) must still emit R-type MUL.
    let mut cfg_mul = CfgBuilder::new();
    let b0 = cfg_mul.new_block();
    cfg_mul.switch_to_block(b0);
    let mut acc = emit_n!(cfg_mul, Param, mi, NodeFlags::EMPTY, 0, 0, 0, TY_I64);
    for v in [3u64, 1, (-8i64) as u64] {
        let c = emit_const(&mut cfg_mul, v, NodeFlags::EMPTY);
        acc = emit_n!(
            cfg_mul,
            IMul,
            mi,
            NodeFlags::EMPTY,
            acc.raw(),
            c.raw(),
            0,
            TY_I64
        );
    }
    emit_ret(&mut cfg_mul, acc);

    let mul_words = lower_single_fn("rv64_mul_fallback_test", 1, cfg_mul.finish(1, 1));
    assert_eq!(mul_words.iter().filter(|&&w| is_mul(w)).count(), 3);
    assert!(
        !mul_words
            .iter()
            .any(|&w| (w & 0x7F) == u32::from(OPCODE_OP_IMM) && ((w >> 12) & 0x7) == 0b001)
    );
}

#[test]
fn rv64_tail_call_emits_frame_restore_and_jal_x0() {
    use Rv64Reg as R;
    let (mi, tf) = (inl(), term_flags());

    let mut cfg_callee = CfgBuilder::new();
    let c_entry = cfg_callee.new_block();
    cfg_callee.switch_to_block(c_entry);
    let cx = emit_n!(cfg_callee, Param, mi, NodeFlags::EMPTY, 0, 0, 0, TY_I64);
    let one = emit_const(&mut cfg_callee, 1, NodeFlags::EMPTY);
    let inc = emit_n!(
        cfg_callee,
        IAdd,
        mi,
        NodeFlags::EMPTY,
        cx.raw(),
        one.raw(),
        0,
        TY_I64
    );
    emit_ret(&mut cfg_callee, inc);
    let callee_arena = cfg_callee.finish(2, 1);

    let mut cfg_tramp = CfgBuilder::new();
    let t_entry = cfg_tramp.new_block();
    cfg_tramp.switch_to_block(t_entry);
    let tx = emit_n!(cfg_tramp, Param, mi, NodeFlags::EMPTY, 0, 0, 0, TY_I64);
    emit_n!(
        cfg_tramp,
        TailCall,
        mi,
        tf,
        2,
        tx.raw(),
        NodeId::NONE.raw(),
        TY_I64
    );
    let tramp_arena = cfg_tramp.finish(1, 1);

    let mut m = UpqModule::new("rv64_tail_call_test");
    m.intern_default_types();
    push_fn(&mut m, 1, "main", 1, tramp_arena.clone());
    push_fn(&mut m, 2, "callee", 1, callee_arena.clone());
    m.entry_fn_id = Some(1);

    let mut asm = Rv64Asm::new();
    let (tramp_lbl, callee_lbl, print_lbl, trap_lbl) = (
        asm.new_label(),
        asm.new_label(),
        asm.new_label(),
        asm.new_label(),
    );
    let fn_labels = BTreeMap::from([(1, tramp_lbl), (2, callee_lbl)]);
    LowerCtx::new(&mut asm, &m, &tramp_arena, &fn_labels, print_lbl, trap_lbl)
        .lower_function(tramp_lbl)
        .expect("trampoline");
    let callee_offset = asm.offset();
    LowerCtx::new(&mut asm, &m, &callee_arena, &fn_labels, print_lbl, trap_lbl)
        .lower_function(callee_lbl)
        .expect("callee");
    asm.bind_label(print_lbl);
    asm.bind_label(trap_lbl);

    let img = asm.finish(0).expect("RV64 tail-call fixups");
    let tramp_words = decode_words(&img.code[..callee_offset]);
    assert!(
        !tramp_words
            .iter()
            .any(|&w| (w & 0x7F) == u32::from(OPCODE_JAL) && ((w >> 7) & 0x1F) == R::RA.enc())
    );
    let jal_x0: Vec<usize> = tramp_words
        .iter()
        .enumerate()
        .filter_map(|(i, &w)| {
            ((w & 0x7F) == u32::from(OPCODE_JAL) && ((w >> 7) & 0x1F) == R::ZERO.enc()).then_some(i)
        })
        .collect();
    assert_eq!(jal_x0.len(), 1);
    let jal_idx = jal_x0[0];
    assert!(jal_idx >= 4);
    assert_eq!(
        &tramp_words[jal_idx - 4..jal_idx],
        &[
            Rv64Asm::encode_i(OPCODE_OP_IMM, R::SP, 0b000, R::S0, -16),
            Rv64Asm::encode_i(OPCODE_LOAD, R::RA, 0b011, R::SP, 8),
            Rv64Asm::encode_i(OPCODE_LOAD, R::S0, 0b011, R::SP, 0),
            Rv64Asm::encode_i(OPCODE_OP_IMM, R::SP, 0b000, R::SP, 16),
        ]
    );

    let w = tramp_words[jal_idx];
    let j_imm = (((w >> 31) & 1) << 20)
        | (((w >> 12) & 0xFF) << 12)
        | (((w >> 20) & 1) << 11)
        | (((w >> 21) & 0x3FF) << 1);
    assert_eq!(
        (jal_idx * 4) as isize + ((((j_imm as i32) << 11) >> 11) as isize),
        callee_offset as isize
    );

    let info = validate_elf64_riscv64(&emit_elf64_riscv64(&m).expect("RV64 ELF64"))
        .expect("RV64 validate");
    assert_eq!(info.e_machine, EM_RISCV);
}
