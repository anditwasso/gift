// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `riscv64` (part 6).

use super::p1_tests::*;
use super::*;
use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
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
fn rv64_leaf_frame_elision_skips_prologue_epilogue_for_zero_call_zero_spill() {
    use Rv64Reg as R;
    let mi = inl();

    // Case A: Leaf function `(a + b) * 4`.
    let mut cfg_leaf = CfgBuilder::new();
    let l_entry = cfg_leaf.new_block();
    cfg_leaf.switch_to_block(l_entry);
    let a = emit_n!(cfg_leaf, Param, mi, NodeFlags::EMPTY, 0, 0, 0, TY_I64);
    let b = emit_n!(cfg_leaf, Param, mi, NodeFlags::EMPTY, 1, 0, 0, TY_I64);
    let sum = emit_n!(
        cfg_leaf,
        IAdd,
        mi,
        NodeFlags::EMPTY,
        a.raw(),
        b.raw(),
        0,
        TY_I64
    );
    let four = emit_const(&mut cfg_leaf, 4, NodeFlags::EMPTY);
    let scaled = emit_n!(
        cfg_leaf,
        IMul,
        mi,
        NodeFlags::EMPTY,
        sum.raw(),
        four.raw(),
        0,
        TY_I64
    );
    emit_ret(&mut cfg_leaf, scaled);
    let leaf_arena = cfg_leaf.finish(2, 1);

    // Case B: Non-leaf caller `leaf(x, x)`.
    let mut cfg_caller = CfgBuilder::new();
    let c_entry = cfg_caller.new_block();
    cfg_caller.switch_to_block(c_entry);
    let x = emit_n!(cfg_caller, Param, mi, NodeFlags::EMPTY, 0, 0, 0, TY_I64);
    let call = emit_n!(
        cfg_caller,
        Call,
        mi,
        NodeFlags::EMPTY,
        2,
        x.raw(),
        x.raw(),
        TY_I64
    );
    emit_ret(&mut cfg_caller, call);
    let caller_arena = cfg_caller.finish(1, 1);

    // Case C: Leaf function with stack spills (>9 simultaneously live values).
    let mut cfg_spill = CfgBuilder::new();
    let s_entry = cfg_spill.new_block();
    cfg_spill.switch_to_block(s_entry);
    let consts: Vec<NodeId> = (0..10u64)
        .map(|i| emit_const(&mut cfg_spill, 10_000 + i, NodeFlags::EMPTY))
        .collect();
    let acc = consts[1..].iter().fold(consts[0], |a, &c| {
        emit_n!(
            cfg_spill,
            IAdd,
            mi,
            NodeFlags::EMPTY,
            a.raw(),
            c.raw(),
            0,
            TY_I64
        )
    });
    emit_ret(&mut cfg_spill, acc);
    let spill_arena = cfg_spill.finish(3, 1);

    let mut m = UpqModule::new("rv64_leaf_frame_elision_test");
    m.intern_default_types();
    push_fn(&mut m, 1, "main", 1, caller_arena.clone());
    push_fn(&mut m, 2, "leaf", 2, leaf_arena.clone());
    push_fn(&mut m, 3, "spilled_leaf", 0, spill_arena.clone());
    m.entry_fn_id = Some(1);

    let lower_one = |arena: &UpqFunctionArena, id: u64| -> Vec<u32> {
        let mut asm = Rv64Asm::new();
        let (l1, l2, l3, pl, tl) = (
            asm.new_label(),
            asm.new_label(),
            asm.new_label(),
            asm.new_label(),
            asm.new_label(),
        );
        let fls = BTreeMap::from([(1, l1), (2, l2), (3, l3)]);
        LowerCtx::new(&mut asm, &m, arena, &fls, pl, tl)
            .lower_function(fls[&id])
            .expect("RV64 lowering");
        for lbl in [l1, l2, l3, pl, tl] {
            if asm.labels[lbl.0 as usize].is_none() {
                asm.bind_label(lbl);
            }
        }
        decode_words(&asm.finish(0).expect("RV64 fixups").code)
    };

    let leaf_words = lower_one(&leaf_arena, 2);
    assert!(
        !leaf_words
            .iter()
            .any(|&w| matches!((w & 0x7F) as u8, OPCODE_STORE | OPCODE_LOAD))
    );
    assert!(
        !leaf_words
            .iter()
            .any(|&w| ((w >> 7) & 0x1F) == R::SP.enc() || ((w >> 7) & 0x1F) == R::S0.enc())
    );
    assert!(leaf_words.contains(&0x0000_8067));
    assert!(
        leaf_words
            .iter()
            .any(|&w| (w & 0x7F) == u32::from(OPCODE_OP_IMM)
                && ((w >> 12) & 0x7) == 0b001
                && ((w >> 20) & 0x3F) == 2)
    );

    let saves_ra_s0 = |ws: &[u32]| {
        [R::RA, R::S0].iter().all(|r| {
            ws.iter()
                .any(|&w| (w & 0x7F) == u32::from(OPCODE_STORE) && ((w >> 20) & 0x1F) == r.enc())
        })
    };
    assert!(
        saves_ra_s0(&lower_one(&caller_arena, 1)),
        "non-leaf caller must save ra/s0"
    );
    assert!(
        saves_ra_s0(&lower_one(&spill_arena, 3)),
        "spilled leaf must save ra/s0"
    );
}

#[test]
fn rv64_parallel_phi_swap_and_struct_bss_emit_soft_float_elf() {
    let (mi, me, pf, tf) = (inl(), ext(), pure_flags(), term_flags());
    let mut cfg = CfgBuilder::new();
    let (b0, b1, b2) = (cfg.new_block(), cfg.new_block(), cfg.new_block());
    for (s, d) in [(b0, b1), (b1, b1), (b1, b2)] {
        cfg.add_edge(s, d);
    }

    cfg.switch_to_block(b0);
    let (c1, c2, c0) = (
        emit_const(&mut cfg, 10, pf),
        emit_const(&mut cfg, 20, pf),
        emit_const(&mut cfg, 0, pf),
    );
    let _slot = emit_n!(cfg, StackSlot, mi, NodeFlags::EMPTY, 8, 8, 0, TY_I64);
    emit_n!(cfg, Jump, mi, tf, b1.raw(), 0, 0, TY_UNIT);

    cfg.switch_to_block(b1);
    let (o1, l1) = cfg.push_ext_operands(&[b0.raw(), c1.raw(), b1.raw(), 6]);
    let phi_a = emit_n!(cfg, Phi, me, pf, o1, l1, 0, TY_I64);
    let (o2, l2) = cfg.push_ext_operands(&[b0.raw(), c2.raw(), b1.raw(), phi_a.raw()]);
    let phi_b = emit_n!(cfg, Phi, me, pf, o2, l2, 0, TY_I64);
    emit_n!(cfg, Branch, mi, tf, c0.raw(), b1.raw(), b2.raw(), TY_UNIT);

    cfg.switch_to_block(b2);
    let st = emit_struct(&mut cfg, &[phi_a, phi_b]);
    let p = emit_pure(&mut cfg, OpCode::StructProj, st.raw(), 1, 0, TY_I64);
    emit_ret(&mut cfg, p);

    let img = compile_module_riscv64(&single_fn_module("rv64_phi_struct", 0, cfg.finish(1, 1)))
        .expect("rv64 compile");
    assert_eq!(img.bss_fixups.len(), 1);
    let info = validate_elf64_riscv64(&emit_elf64_riscv64_from_image(&img)).expect("rv64 validate");
    assert_eq!((info.e_flags, info.phnum), (EF_RISCV_FLOAT_ABI_SOFT, 3));
}
