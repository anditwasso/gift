// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `pe64` (part 3).

use super::p1_tests::*;
use super::p2_tests::assert_win64_code_and_fixups;
use super::*;
use gift_ir::module::{CfgBuilder, CmpPred, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{OpCode, UpqNode};

/// Showcase 01: Double-entry payment ledger (`StructNew`, `StructProj`, helper call `transfer`).
pub(super) fn build_showcase_01_payment_ledger() -> UpqModule {
    let mut module = UpqModule::new("showcase_01_payment_ledger");
    module.intern_default_types();
    module.fn_sigs.push(make_sig(1, "transfer", 2));
    module.fn_sigs.push(make_sig(2, "main", 0));
    module.entry_fn_id = Some(2);

    // fn transfer(ledger, amount) -> Ledger { Ledger(from - amount, to + amount, total) }
    let mut tcfg = CfgBuilder::new();
    let tb = tcfg.new_block();
    tcfg.switch_to_block(tb);
    let p_ledger = emit_param(&mut tcfg, 0);
    let p_amount = emit_param(&mut tcfg, 1);
    let from_bal = emit_struct_proj(&mut tcfg, p_ledger, 0);
    let to_bal = emit_struct_proj(&mut tcfg, p_ledger, 1);
    let total = emit_struct_proj(&mut tcfg, p_ledger, 2);
    let new_from = emit_bin(&mut tcfg, OpCode::ISub, from_bal, p_amount);
    let new_to = emit_bin(&mut tcfg, OpCode::IAdd, to_bal, p_amount);
    let next_ledger = emit_struct_new(&mut tcfg, &[new_from, new_to, total]);
    emit_ret(&mut tcfg, next_ledger);
    module.functions.push(tcfg.finish(1, 2));

    // fn main() -> I64 { transfer(Ledger(1000, 250, 1250), 150).to_bal }
    let mut mcfg = CfgBuilder::new();
    let mb = mcfg.new_block();
    mcfg.switch_to_block(mb);
    let c1000 = emit_const(&mut mcfg, 1000);
    let c250 = emit_const(&mut mcfg, 250);
    let c1250 = emit_const(&mut mcfg, 1250);
    let c150 = emit_const(&mut mcfg, 150);
    let init_ledger = emit_struct_new(&mut mcfg, &[c1000, c250, c1250]);
    let settled = emit_call_2(&mut mcfg, 1, init_ledger, c150);
    let res = emit_struct_proj(&mut mcfg, settled, 1);
    emit_ret(&mut mcfg, res);
    module.functions.push(mcfg.finish(2, 1));
    module
}

/// Showcase 02: Fibonacci compute (loop with `Phi`/`ICmp`/`Branch`/`Jump` + helper `add_pair`).
pub(super) fn build_showcase_02_fib_compute() -> UpqModule {
    let mut module = UpqModule::new("showcase_02_fib_compute");
    module.intern_default_types();
    module.fn_sigs.push(make_sig(1, "add_pair", 2));
    module.fn_sigs.push(make_sig(2, "main", 0));
    module.entry_fn_id = Some(2);

    let mut acfg = CfgBuilder::new();
    let ab = acfg.new_block();
    acfg.switch_to_block(ab);
    let pa = emit_param(&mut acfg, 0);
    let pb = emit_param(&mut acfg, 1);
    let sum = emit_bin(&mut acfg, OpCode::IAdd, pa, pb);
    emit_ret(&mut acfg, sum);
    module.functions.push(acfg.finish(1, 2));

    // Iterative fib(8) loop + add_pair(half, half) => 42
    let mut mcfg = CfgBuilder::new();
    let b_entry = mcfg.new_block();
    let b_loop = mcfg.new_block();
    let b_body = mcfg.new_block();
    let b_exit = mcfg.new_block();

    mcfg.switch_to_block(b_entry);
    let c0 = emit_const(&mut mcfg, 0);
    let c1 = emit_const(&mut mcfg, 1);
    let c8 = emit_const(&mut mcfg, 8);
    mcfg.emit(
        UpqNode::new(OpCode::Jump, term_meta(), term_flags(), b_loop.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    mcfg.add_edge(b_entry, b_loop);

    mcfg.switch_to_block(b_loop);
    let (phi_i_off, phi_i_len) =
        mcfg.push_ext_operands(&[b_entry.raw(), c0.raw(), b_body.raw(), 0]);
    let phi_i = mcfg.emit(
        UpqNode::new(
            OpCode::Phi,
            ext_meta(),
            pure_flags(),
            phi_i_off,
            phi_i_len,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let (phi_a_off, phi_a_len) =
        mcfg.push_ext_operands(&[b_entry.raw(), c0.raw(), b_body.raw(), 0]);
    let phi_a = mcfg.emit(
        UpqNode::new(
            OpCode::Phi,
            ext_meta(),
            pure_flags(),
            phi_a_off,
            phi_a_len,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let (phi_b_off, phi_b_len) =
        mcfg.push_ext_operands(&[b_entry.raw(), c1.raw(), b_body.raw(), 0]);
    let phi_b = mcfg.emit(
        UpqNode::new(
            OpCode::Phi,
            ext_meta(),
            pure_flags(),
            phi_b_off,
            phi_b_len,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let cmp = mcfg.emit(
        UpqNode::new(
            OpCode::ICmp,
            pure_meta(),
            pure_flags(),
            phi_i.raw(),
            c8.raw(),
            CmpPred::LtS as u32,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    mcfg.emit(
        UpqNode::new(
            OpCode::Branch,
            term_meta(),
            term_flags(),
            cmp.raw(),
            b_body.raw(),
            b_exit.raw(),
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    mcfg.add_edge(b_loop, b_body);
    mcfg.add_edge(b_loop, b_exit);

    mcfg.switch_to_block(b_body);
    let next_b = emit_call_2(&mut mcfg, 1, phi_a, phi_b);
    let next_i = emit_bin(&mut mcfg, OpCode::IAdd, phi_i, c1);
    mcfg.emit(
        UpqNode::new(OpCode::Jump, term_meta(), term_flags(), b_loop.raw(), 0, 0),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    mcfg.add_edge(b_body, b_loop);

    mcfg.switch_to_block(b_exit);
    let ans = emit_call_2(&mut mcfg, 1, phi_a, phi_a);
    emit_ret(&mut mcfg, ans);

    let (mut arena, node_map) = mcfg.finish_with_node_map(2, 1);
    arena.ext_operands[phi_i_off as usize + 3] = node_map[next_i.index()].raw();
    arena.ext_operands[phi_a_off as usize + 3] = node_map[phi_b.index()].raw();
    arena.ext_operands[phi_b_off as usize + 3] = node_map[next_b.index()].raw();
    module.functions.push(arena);
    module
}

#[test]
fn showcase_01_payment_ledger_pe64_struct_bss_and_headers() {
    let module = build_showcase_01_payment_ledger();
    let pe = compile_upq_to_windows_pe64(&module).expect("showcase 01 PE64 compile");
    let info = validate_pe64(&pe).expect("showcase 01 PE64 validation");
    assert_eq!(info.image_base, PE64_IMAGE_BASE);
    assert_eq!(info.subsystem, IMAGE_SUBSYSTEM_WINDOWS_CUI);
    assert_eq!(info.dll_characteristics, PE64_DLL_CHARACTERISTICS);
    assert_eq!(info.imports[0].dll_name, "kernel32.dll");
    assert_win64_code_and_fixups(&pe, &info, true);
}

#[test]
fn showcase_02_fib_compute_pe64_loop_branches_and_iat() {
    let module = build_showcase_02_fib_compute();
    let pe = compile_upq_to_windows_pe64(&module).expect("showcase 02 PE64 compile");
    let info = validate_pe64(&pe).expect("showcase 02 PE64 validation");
    assert_eq!(info.sections.len(), 2);
    assert_eq!(
        info.imports[0].symbols,
        vec!["ExitProcess", "GetStdHandle", "WriteFile"]
    );
    assert_win64_code_and_fixups(&pe, &info, false);
}
