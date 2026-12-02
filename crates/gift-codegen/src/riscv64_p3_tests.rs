// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `riscv64` (part 3).

use super::p1_tests::*;
use super::*;
use gift_ir::module::{CfgBuilder, TY_BOOL, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{MultGrade, NodeFlags};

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
fn rv64_pettis_hansen_cold_block_sinking_and_fallthrough_elision() {
    let (tm, pf, tf) = (
        meta(MultGrade::Zero, OperandEnc::Inline3),
        pure_flags(),
        term_flags(),
    );
    let mut cfg = CfgBuilder::new();
    let (b0, b1_cold, b2_hot, b3_exit) = (
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
    );

    cfg.switch_to_block(b0);
    let cond = emit_const(&mut cfg, 1, pf);
    emit_n!(
        cfg,
        Branch,
        tm,
        tf,
        cond.raw(),
        b2_hot.raw(),
        b1_cold.raw(),
        TY_UNIT
    );
    for d in [b1_cold, b2_hot] {
        cfg.add_edge(b0, d);
    }

    cfg.switch_to_block(b1_cold);
    emit_n!(cfg, Trap, tm, tf, 0, 0, 0, TY_UNIT);

    cfg.switch_to_block(b2_hot);
    let val = emit_const(&mut cfg, 42, pf);
    emit_n!(cfg, Jump, tm, tf, b3_exit.raw(), 0, 0, TY_UNIT);
    cfg.add_edge(b2_hot, b3_exit);

    cfg.switch_to_block(b3_exit);
    emit_n!(cfg, Return, tm, tf, val.raw(), 0, 0, TY_UNIT);

    let ph_arena = cfg.finish(2, 1);
    let layout = plan_pettis_hansen_layout(&ph_arena);
    assert_eq!(layout.cold_blocks, vec![b1_cold.raw()]);
    assert_eq!(
        layout.ordered_blocks,
        vec![b0.raw(), b2_hot.raw(), b3_exit.raw(), b1_cold.raw()]
    );
    assert!(layout.fallthrough_edges >= 2);

    let mut ph_mod = UpqModule::new("rv64_pettis_hansen_demo");
    ph_mod.intern_default_types();
    push_fn(&mut ph_mod, 2, "main", 0, ph_arena.clone());
    ph_mod.entry_fn_id = Some(2);

    let mut ph_asm = Rv64Asm::new();
    let (ph_fn_lbl, ph_print_lbl, ph_trap_lbl) =
        (ph_asm.new_label(), ph_asm.new_label(), ph_asm.new_label());
    let ph_fn_labels = BTreeMap::from([(2, ph_fn_lbl)]);
    LowerCtx::new(
        &mut ph_asm,
        &ph_mod,
        &ph_arena,
        &ph_fn_labels,
        ph_print_lbl,
        ph_trap_lbl,
    )
    .lower_function(ph_fn_lbl)
    .expect("RV64 Pettis-Hansen lowering must succeed");

    let jal_count = ph_asm
        .fixups
        .iter()
        .filter(|f| f.kind == Rv64FixupKind::JumpJ)
        .count();
    assert_eq!((jal_count, ph_asm.fixups.len()), (1, 2));

    ph_asm.bind_label(ph_print_lbl);
    ph_asm.bind_label(ph_trap_lbl);
    let words = decode_words(&ph_asm.finish(0).expect("RV64 fixups").code);
    let hot_ret_pos = words
        .iter()
        .position(|&w| w == 0x0000_8067)
        .expect("hot RET");
    let cold_ebreak_pos = words
        .iter()
        .position(|&w| w == 0x0010_0073)
        .expect("cold EBREAK");
    assert!(cold_ebreak_pos > hot_ret_pos);
}

#[test]
fn rv64_fused_icmp_branch_emits_native_b_type_all_predicates() {
    use Rv64Reg as R;
    let mut raw = Rv64Asm::new();
    let lbl = raw.new_label();
    raw.bltu(R::A0, R::A1, lbl);
    raw.bgeu(R::A0, R::A1, lbl);
    raw.bind_label(lbl);
    raw.ret();
    let raw_words = decode_words(&raw.finish(0).expect("bltu/bgeu fixups").code);
    assert_eq!(&raw_words[..2], &[0x00B5_6463, 0x00B5_7263]);

    let cases: [(CmpPred, u32, bool); 10] = [
        (CmpPred::Eq, 0b001, false),
        (CmpPred::Ne, 0b000, false),
        (CmpPred::LtS, 0b101, false),
        (CmpPred::GeS, 0b100, false),
        (CmpPred::LeS, 0b100, true),
        (CmpPred::GtS, 0b101, true),
        (CmpPred::LtU, 0b111, false),
        (CmpPred::GeU, 0b110, false),
        (CmpPred::LeU, 0b110, true),
        (CmpPred::GtU, 0b111, true),
    ];

    let (mi, tf) = (inl(), term_flags());
    for (pred, expected_f3, expect_swapped) in cases {
        let mut cfg = CfgBuilder::new();
        let (b_entry, b_then, b_else) = (cfg.new_block(), cfg.new_block(), cfg.new_block());
        cfg.switch_to_block(b_entry);
        let p0 = emit_n!(cfg, Param, mi, NodeFlags::EMPTY, 0, 0, 0, TY_I64);
        let p1 = emit_n!(cfg, Param, mi, NodeFlags::EMPTY, 1, 0, 0, TY_I64);
        let cmp = emit_n!(
            cfg,
            ICmp,
            mi,
            NodeFlags::EMPTY,
            p0.raw(),
            p1.raw(),
            pred as u32,
            TY_BOOL
        );
        emit_n!(cfg, Branch, mi, tf, cmp.raw(), b_then.0, b_else.0, TY_UNIT);
        cfg.add_edge(b_entry, b_then);
        cfg.add_edge(b_entry, b_else);

        for (blk, v) in [(b_then, 1u64), (b_else, 0u64)] {
            cfg.switch_to_block(blk);
            let c = emit_const(&mut cfg, v, NodeFlags::EMPTY);
            emit_ret(&mut cfg, c);
        }

        let words = lower_single_fn("rv64_cmp_fusion_test", 2, cfg.finish(1, 1));
        assert!(
            !words.iter().any(|&w| (w & 0x7F) == u32::from(OPCODE_OP)),
            "unexpected R-type for fused {pred:?}"
        );
        assert!(
            !words.iter().any(|&w| (w & 0x7F) == u32::from(OPCODE_OP_IMM)
                && matches!((w >> 12) & 0x7, 0b011 | 0b100))
        );

        let branches: Vec<u32> = words
            .iter()
            .copied()
            .filter(|&w| (w & 0x7F) == u32::from(OPCODE_BRANCH))
            .collect();
        assert_eq!(
            branches.len(),
            1,
            "expected 1 fused B-type branch for {pred:?}"
        );
        let (f3, rs1, rs2) = (
            (branches[0] >> 12) & 0x7,
            (branches[0] >> 15) & 0x1F,
            (branches[0] >> 20) & 0x1F,
        );
        let dir = cmp_spec(pred);
        let (exp_rs1, exp_rs2) = if expect_swapped {
            (R::T1.enc(), R::T0.enc())
        } else {
            (R::T0.enc(), R::T1.enc())
        };
        let (dir_rs1, dir_rs2) = if dir.br_swap {
            (R::T1.enc(), R::T0.enc())
        } else {
            (R::T0.enc(), R::T1.enc())
        };
        assert!(
            (f3 == expected_f3 && rs1 == exp_rs1 && rs2 == exp_rs2)
                || (f3 == u32::from(dir.br_f3) && rs1 == dir_rs1 && rs2 == dir_rs2),
            "unexpected B-type encoding for {pred:?}: f3={f3:#05b}, rs1={rs1}, rs2={rs2}",
        );
    }
}
