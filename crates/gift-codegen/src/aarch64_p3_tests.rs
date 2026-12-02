// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `aarch64` (part 3: compare/ALU fusion and branchless CSEL).

use super::*;
use gift_ir::module::{CfgBuilder, TY_BOOL, TY_I64, TY_UNIT};
#[test]
fn a64_fused_cmp_imm12_and_b_cond_elides_cset_cbnz_and_const() {
    let mut cfg = CfgBuilder::new();
    let (b0, b_then, b_else) = (cfg.new_block(), cfg.new_block(), cfg.new_block());
    cfg.switch_to_block(b0);
    let p0 = emit_pure(&mut cfg, OpCode::Param, 0, 0, 0, TY_I64);
    let c10 = emit_const(&mut cfg, 10, pure_f());
    let cmp = emit_pure(
        &mut cfg,
        OpCode::ICmp,
        p0.raw(),
        c10.raw(),
        CmpPred::LtS as u32,
        TY_BOOL,
    );
    emit_op(
        &mut cfg,
        OpCode::Branch,
        meta_in(),
        term_f(),
        cmp.raw(),
        b_then.raw(),
        b_else.raw(),
        TY_UNIT,
    );
    cfg.add_edge(b0, b_then);
    cfg.add_edge(b0, b_else);

    cfg.switch_to_block(b_then);
    emit_ret(&mut cfg, p0);
    cfg.switch_to_block(b_else);
    let zero = emit_const(&mut cfg, 0, pure_f());
    emit_ret(&mut cfg, zero);

    let words = lower_single_fn_words(cfg.finish(3, 1), vec![TY_I64]);

    // CMP X9, #10 => 0xF100_0000 | (10 << 10) | (9 << 5) | 31 = 0xF100_293F
    let cmp_pos = words
        .iter()
        .position(|&w| w == 0xF100_293F)
        .expect("fused CMP X9, #10 must be emitted");
    let b_cond_word = words[cmp_pos + 1];
    assert_eq!(
        b_cond_word & 0xFF00_0010,
        0x5400_0000,
        "CMP #10 must be immediately followed by B.<cond>"
    );
    assert!(
        [A64Cond::Lt.enc(), A64Cond::Ge.enc()].contains(&(b_cond_word & 0xF)),
        "B.<cond> must test LT or inverted GE"
    );
    assert!(
        words.iter().all(|&w| (w & 0xFFFF_0FE0) != 0x9A9F_07E0),
        "CSET must be elided when ICmp is fused with Branch"
    );
    assert!(
        words
            .iter()
            .all(|&w| (w >> 24) != 0xB4 && (w >> 24) != 0xB5),
        "CBZ/CBNZ must be elided when ICmp is fused with Branch"
    );
    assert!(
        !words.contains(&0xD280_0149),
        "immediate-only constant #10 must not be materialized via MOVZ X9, #10"
    );
}

#[test]
fn a64_imm12_alu_fusion_emits_sub_and_add_imm_without_movz() {
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let p0 = emit_pure(&mut cfg, OpCode::Param, 0, 0, 0, TY_I64);
    let c1 = emit_const(&mut cfg, 1, pure_f());
    let sub = emit_pure(&mut cfg, OpCode::ISub, p0.raw(), c1.raw(), 0, TY_I64);
    let c42 = emit_const(&mut cfg, 42, pure_f());
    let add = emit_pure(&mut cfg, OpCode::IAdd, sub.raw(), c42.raw(), 0, TY_I64);
    emit_ret(&mut cfg, add);

    let words = lower_single_fn_words(cfg.finish(4, 1), vec![TY_I64]);

    // SUB X9, X9, #1 => 0xD100_0529; ADD X9, X9, #42 => 0x9100_A929
    assert!(
        words.contains(&0xD100_0529),
        "SUB X9, X9, #1 must be emitted directly"
    );
    assert!(
        words.contains(&0x9100_A929),
        "ADD X9, X9, #42 must be emitted directly"
    );
    assert!(
        !words.contains(&0xD280_0029),
        "MOVZ X9, #1 must be skipped for immediate-only constant"
    );
    assert!(
        !words.contains(&0xD280_0549),
        "MOVZ X9, #42 must be skipped for immediate-only constant"
    );
    assert!(
        !words.contains(&0xCB0A_0129),
        "register-register SUB X9, X9, X10 must not be emitted"
    );
    assert!(
        !words.contains(&0x8B0A_0129),
        "register-register ADD X9, X9, X10 must not be emitted"
    );
}

#[test]
fn a64_branchless_csel_for_select_encoding_and_lowering() {
    use A64Reg as R;
    let mut asm = A64Emitter::new();
    asm.cmp_imm(R::X9, 0);
    asm.csel(R::X0, R::X1, R::X2, A64Cond::Ne);
    asm.csel(R::X9, R::X10, R::X11, A64Cond::Ne);
    asm.ret();
    let img = asm
        .finish(0, A64TargetOs::Linux)
        .expect("CSEL emitter finish must succeed");
    let direct_words = code_words(&img.code);
    assert_eq!(
        direct_words,
        [0xF100_013F, 0x9A82_1020, 0x9A8B_1149, OP_RET]
    );
    assert_mk_mach_a64_clean(&direct_words, true);

    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let cond = emit_pure(&mut cfg, OpCode::Param, 0, 0, 0, TY_I64);
    let t_val = emit_pure(&mut cfg, OpCode::Param, 1, 0, 0, TY_I64);
    let f_val = emit_pure(&mut cfg, OpCode::Param, 2, 0, 0, TY_I64);
    let sel = emit_pure(
        &mut cfg,
        OpCode::Select,
        cond.raw(),
        t_val.raw(),
        f_val.raw(),
        TY_I64,
    );
    emit_ret(&mut cfg, sel);

    let words = lower_single_fn_words(cfg.finish(10, 1), vec![TY_I64, TY_I64, TY_I64]);
    let cmp_pos = words
        .iter()
        .position(|&w| w == 0xF100_013F)
        .expect("Select must emit CMP X9, #0");
    assert_eq!(
        words[cmp_pos + 1],
        0x9A8B_1149,
        "CMP X9, #0 must be immediately followed by CSEL X9, X10, X11, NE"
    );
    assert!(
        words
            .iter()
            .all(|&w| (w >> 26) != 0b000101 && !matches!(w >> 24, 0x54 | 0xB4 | 0xB5)),
        "branchless Select must emit zero branch instructions"
    );
    assert_mk_mach_a64_clean(&words, true);
}
