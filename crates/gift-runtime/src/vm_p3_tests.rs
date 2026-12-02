// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `vm` (part 3).

use super::tests_p1::{Tb, ext_node, one_bb_mod, sig};
use super::*;
use gift_ir::module::TY_I64;
use gift_ir::span::DebugSpan;

#[test]
fn executes_struct_tuple_aggregates_and_both_print_intrinsics() {
    const FN_MAIN: u64 = 1;
    const FN_TRANSFER: u64 = 2;
    const FN_PRINT_SHORT: u64 = 3;
    const FN_PRINT_CANON: u64 = 4;

    // transfer(ledger, amount) -> StructNew(ledger.0 - amount, ledger.1 + amount, ledger.2)
    let (mut tr, _) = Tb::entry();
    let p_ledger = tr.unit(OpCode::Param, 0, 0, 0);
    let p_amt = tr.i64(OpCode::Param, 1, 0, 0);
    let [f_from, f_to, f_tot] = [0, 1, 2].map(|i| tr.i64(OpCode::StructProj, p_ledger.raw(), i, 0));
    let next_from = tr.i64(OpCode::ISub, f_from.raw(), p_amt.raw(), 0);
    let next_to = tr.i64(OpCode::IAdd, f_to.raw(), p_amt.raw(), 0);
    let next_struct = tr.agg(
        OpCode::StructNew,
        &[next_from.raw(), next_to.raw(), f_tot.raw()],
    );
    tr.ret(next_struct.raw());

    // main(): initial = StructNew(1000, 250, 1250); settled = transfer(initial, 150);
    // pair = TupleNew(settled.0, settled.1); print_i64(pair.0); __gift_print_i64(pair.1); return pair.1
    let (mut m, _) = Tb::entry();
    let [c1000, c250, c1250, c150] = [1000, 250, 1250, 150].map(|v| m.c(v));
    let initial = m.agg(OpCode::StructNew, &[c1000.raw(), c250.raw(), c1250.raw()]);
    let settled = m.call_ext(FN_TRANSFER, &[initial.raw(), c150.raw()], true);
    let [s_from, s_to] = [0, 1].map(|i| m.i64(OpCode::StructProj, settled.raw(), i, 0));
    let pair = m.agg(OpCode::TupleNew, &[s_from.raw(), s_to.raw()]);
    let [p0, p1] = [0, 1].map(|i| m.i64(OpCode::TupleProj, pair.raw(), i, 0));
    m.call_ext(FN_PRINT_SHORT, &[p0.raw()], true);
    m.call_ext(FN_PRINT_CANON, &[p1.raw()], true);
    m.ret(p1.raw());

    let mut module = UpqModule::new("aggregates_and_print");
    module.fn_sigs.extend([
        sig(FN_MAIN, "main", 0),
        sig(FN_TRANSFER, "transfer", 2),
        sig(FN_PRINT_SHORT, "print_i64", 1),
        sig(FN_PRINT_CANON, "__gift_print_i64", 1),
    ]);
    module
        .functions
        .extend([m.0.finish(FN_MAIN, 1), tr.0.finish(FN_TRANSFER, 1)]);
    module.entry_fn_id = Some(FN_MAIN);

    let res = UpqVm::new()
        .run_module(&module)
        .expect("struct/tuple run failed");
    assert_eq!(res.exit_value, 400);
    assert_eq!(res.stdout, "850\n400\n");
}

#[test]
fn capability_gate_fails_closed_on_unrecognized_effects_and_allows_pure() {
    let vm_deny = UpqVm::new();
    let vm_allow = UpqVm::new().with_gate(CapabilityGate::allow_all());

    // Unrecognized non-empty effect fails closed under deny_all, allowed under allow_all.
    let mut m_unknown = one_bb_mod("unknown_eff", |t, _| {
        let v = t.c(7);
        t.ret(v.raw());
    });
    m_unknown
        .effect_names
        .push(String::from("CustomVaultEffect"));
    m_unknown.fn_sigs[0].declared_effects.push(0);
    assert!(matches!(
        vm_deny.run_module(&m_unknown),
        Err(VmError::CapabilityDenied(_))
    ));
    assert_eq!(vm_allow.run_module(&m_unknown).unwrap().exit_value, 7);

    // Pure and empty effect names are always allowed.
    for eff in ["", "pure", "Pure"] {
        let mut m_pure = one_bb_mod("pure_eff", |t, _| {
            let v = t.c(11);
            t.ret(v.raw());
        });
        m_pure.effect_names.push(String::from(eff));
        m_pure.fn_sigs[0].declared_effects.push(0);
        assert_eq!(vm_deny.run_module(&m_pure).unwrap().exit_value, 11);
    }
}

#[test]
fn tail_call_tco_runs_deep_recursion_in_constant_stack() {
    const FN_MAIN: u64 = 1;
    const FN_SUM_TAIL: u64 = 2;

    // sum_tail(n, acc): if n <= 0 { acc } else { tailcall sum_tail(n - 1, acc + n) }
    let mut f = Tb::new();
    let (entry, base, rec) = (f.0.new_block(), f.0.new_block(), f.0.new_block());
    f.0.switch_to_block(entry);
    let n = f.i64(OpCode::Param, 0, 0, 0);
    let acc = f.i64(OpCode::Param, 1, 0, 0);
    let zero = f.c(0);
    let one = f.c(1);
    let cmp = f.bool(OpCode::ICmp, n.raw(), zero.raw(), CmpPred::LeS.as_u32());
    f.unit(OpCode::Branch, cmp.raw(), base.raw(), rec.raw());
    f.0.switch_to_block(base);
    f.ret(acc.raw());
    f.0.switch_to_block(rec);
    let n_next = f.i64(OpCode::ISub, n.raw(), one.raw(), 0);
    let acc_next = f.i64(OpCode::IAdd, acc.raw(), n.raw(), 0);
    let (off, len) = f.0.push_ext_operands(&[n_next.raw(), acc_next.raw()]);
    f.0.emit(
        ext_node(OpCode::TailCall, FN_SUM_TAIL as u32, off, len),
        TY_I64,
        DebugSpan::DUMMY,
    );

    // main(): sum_tail(2000, 0) -> 2000 * 2001 / 2 = 2_001_000 (depth > MAX_CALL_DEPTH = 1024)
    let (mut m, _) = Tb::entry();
    let c2000 = m.c(2000);
    let c0 = m.c(0);
    let r = m.call_ext(FN_SUM_TAIL, &[c2000.raw(), c0.raw()], false);
    m.ret(r.raw());

    let mut module = UpqModule::new("tco_deep");
    module
        .fn_sigs
        .extend([sig(FN_MAIN, "main", 0), sig(FN_SUM_TAIL, "sum_tail", 2)]);
    module
        .functions
        .extend([m.0.finish(FN_MAIN, 1), f.0.finish(FN_SUM_TAIL, 1)]);
    module.entry_fn_id = Some(FN_MAIN);

    let res = UpqVm::new()
        .run_module(&module)
        .expect("deep tail call failed");
    assert_eq!(res.exit_value, 2_001_000);
}

#[test]
fn ct_select_and_oob_projection_and_invalid_load_trap() {
    let vm = UpqVm::new();

    // Branchless CtSelect for true/false and extreme values.
    for (cond, t_v, f_v, expected) in [
        (1, i64::MIN, i64::MAX, i64::MIN),
        (0, i64::MIN, i64::MAX, i64::MAX),
        (-42, 123, 456, 123),
    ] {
        let m = one_bb_mod("ct_select", |t, _| {
            let c = t.c(cond);
            let tv = t.c(t_v);
            let fv = t.c(f_v);
            let out = t.i64(OpCode::CtSelect, c.raw(), tv.raw(), fv.raw());
            t.ret(out.raw());
        });
        assert_eq!(vm.run_module(&m).unwrap().exit_value, expected);
    }

    // OOB StructProj traps instead of silently returning 0.
    let m_oob_struct = one_bb_mod("oob_struct", |t, _| {
        let v1 = t.c(10);
        let s = t.agg(OpCode::StructNew, &[v1.raw()]);
        let bad = t.i64(OpCode::StructProj, s.raw(), 1, 0);
        t.ret(bad.raw());
    });
    assert_eq!(vm.run_module(&m_oob_struct), Err(VmError::Trap(u16::MAX)));

    // OOB TupleProj traps instead of silently returning 0.
    let m_oob_tuple = one_bb_mod("oob_tuple", |t, _| {
        let v1 = t.c(10);
        let tup = t.agg(OpCode::TupleNew, &[v1.raw()]);
        let bad = t.i64(OpCode::TupleProj, tup.raw(), 5, 0);
        t.ret(bad.raw());
    });
    assert_eq!(vm.run_module(&m_oob_tuple), Err(VmError::Trap(u16::MAX)));

    // Invalid Load on unallocated stack slot traps instead of returning 0.
    let m_bad_load = one_bb_mod("bad_load", |t, _| {
        let bogus_slot = t.c(999);
        let val = t.i64(OpCode::Load, bogus_slot.raw(), 0, 0);
        t.ret(val.raw());
    });
    assert_eq!(vm.run_module(&m_bad_load), Err(VmError::Trap(u16::MAX)));
}
