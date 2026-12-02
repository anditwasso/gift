// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `riscv64` (part 4).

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
fn rv64_addi_immediate_fusion_and_const_elision() {
    use Rv64Reg as R;
    let mi = inl();

    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let p0 = emit_n!(cfg, Param, mi, NodeFlags::EMPTY, 0, 0, 0, TY_I64);
    let c_hi = emit_const(&mut cfg, 2047, NodeFlags::EMPTY);
    let c_lo = emit_const(&mut cfg, (-2048i64) as u64, NodeFlags::EMPTY);
    let c_sub_hi = emit_const(&mut cfg, 2048, NodeFlags::EMPTY);
    let c_sub_lo = emit_const(&mut cfg, (-2047i64) as u64, NodeFlags::EMPTY);
    let s1 = emit_n!(
        cfg,
        IAdd,
        mi,
        NodeFlags::EMPTY,
        p0.raw(),
        c_hi.raw(),
        0,
        TY_I64
    );
    let s2 = emit_n!(
        cfg,
        IAdd,
        mi,
        NodeFlags::EMPTY,
        c_lo.raw(),
        s1.raw(),
        0,
        TY_I64
    );
    let s3 = emit_n!(
        cfg,
        ISub,
        mi,
        NodeFlags::EMPTY,
        s2.raw(),
        c_sub_hi.raw(),
        0,
        TY_I64
    );
    let s4 = emit_n!(
        cfg,
        ISub,
        mi,
        NodeFlags::EMPTY,
        s3.raw(),
        c_sub_lo.raw(),
        0,
        TY_I64
    );
    emit_ret(&mut cfg, s4);

    let words = lower_single_fn("rv64_addi_fusion_test", 1, cfg.finish(1, 1));
    assert!(
        !words
            .iter()
            .any(|&w| matches!((w & 0x7F) as u8, OPCODE_OP | OPCODE_LUI))
    );
    assert!(!words.iter().any(|&w| {
        (w & 0x7F) == u32::from(OPCODE_OP_IMM)
            && ((w >> 12) & 0x7) == 0
            && ((w >> 7) & 0x1F) == R::T0.enc()
            && ((w >> 15) & 0x1F) == R::ZERO.enc()
    }));
    let addi_imms: Vec<i32> = words
        .iter()
        .filter_map(|&w| {
            ((w & 0x7F) == u32::from(OPCODE_OP_IMM)
                && ((w >> 12) & 0x7) == 0
                && ((w >> 7) & 0x1F) == R::T0.enc()
                && ((w >> 15) & 0x1F) == R::T0.enc())
            .then_some((w as i32) >> 20)
        })
        .collect();
    assert_eq!(addi_imms, vec![2047, -2048, -2048, 2047]);

    // Out-of-range boundaries (`IAdd(p0, 2048)` and `ISub(p0, -2048)`) must still emit R-type ADD/SUB.
    let mut cfg_oob = CfgBuilder::new();
    let b0 = cfg_oob.new_block();
    cfg_oob.switch_to_block(b0);
    let q0 = emit_n!(cfg_oob, Param, mi, NodeFlags::EMPTY, 0, 0, 0, TY_I64);
    let c_p2048 = emit_const(&mut cfg_oob, 2048, NodeFlags::EMPTY);
    let c_m2048 = emit_const(&mut cfg_oob, (-2048i64) as u64, NodeFlags::EMPTY);
    let o1 = emit_n!(
        cfg_oob,
        IAdd,
        mi,
        NodeFlags::EMPTY,
        q0.raw(),
        c_p2048.raw(),
        0,
        TY_I64
    );
    let o2 = emit_n!(
        cfg_oob,
        ISub,
        mi,
        NodeFlags::EMPTY,
        o1.raw(),
        c_m2048.raw(),
        0,
        TY_I64
    );
    emit_ret(&mut cfg_oob, o2);

    let oob_words = lower_single_fn("rv64_addi_oob_test", 1, cfg_oob.finish(1, 1));
    assert_eq!(
        oob_words
            .iter()
            .filter(|&&w| (w & 0x7F) == u32::from(OPCODE_OP))
            .count(),
        2
    );
}

#[test]
fn rv64_peephole_elides_self_mv_and_fallthrough_jal() {
    use Rv64Reg as R;
    let mut asm = Rv64Asm::new();
    let (next, call_target, far) = (asm.new_label(), asm.new_label(), asm.new_label());

    asm.mv(R::T0, R::T0); // elided self-move
    asm.addi(R::T1, R::T1, 0); // elided ADDI rd, rd, 0
    asm.jal(R::ZERO, next); // elided fall-through JAL x0, +4
    asm.bind_label(next);
    asm.jal(R::RA, call_target); // kept: rd = RA != x0
    asm.bind_label(call_target);
    asm.jal(R::ZERO, far); // kept: jumps over 1 instruction (+8)
    asm.mv(R::A0, R::T0); // kept: rd != rs
    asm.bind_label(far);
    asm.ret();

    assert_eq!(
        decode_words(&asm.finish(0).expect("RV64 peephole fixups").code),
        vec![0x0040_00EF, 0x0080_006F, 0x0002_8513, 0x0000_8067],
    );
}
