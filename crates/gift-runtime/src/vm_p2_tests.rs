// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `vm` (part 2).

use super::tests_p1::{Tb, ext_node, one_bb_mod, sig};
use super::*;
use crate::std_registry::CapFlag;
use gift_ir::module::TY_I64;
use gift_ir::span::DebugSpan;

#[test]
fn executes_branching_and_icmp() {
    // if (7 < 12) then 100 else 200
    let mut t = Tb::new();
    let (entry, then_bb, else_bb) = (t.0.new_block(), t.0.new_block(), t.0.new_block());
    t.0.switch_to_block(entry);
    let (lhs, rhs) = (t.c(7), t.c(12));
    let cmp = t.bool(OpCode::ICmp, lhs.raw(), rhs.raw(), CmpPred::LtS.as_u32());
    t.unit(OpCode::Branch, cmp.raw(), then_bb.raw(), else_bb.raw());
    for (bb, val) in [(then_bb, 100), (else_bb, 200)] {
        t.0.switch_to_block(bb);
        let v = t.c(val);
        t.ret(v.raw());
        t.0.add_edge(entry, bb);
    }
    let res = UpqVm::new()
        .run_module(&t.single_mod("branch_test", true))
        .expect("branch run failed");
    assert_eq!(res.exit_value, 100);
}

#[test]
fn executes_counted_loop_sum_1_to_10() {
    // Sum 1..=10 == 55 using entry -> header -> body -> header, header -> exit.
    let mut t = Tb::new();
    let (entry, header, body, exit) = (
        t.0.new_block(),
        t.0.new_block(),
        t.0.new_block(),
        t.0.new_block(),
    );
    t.0.switch_to_block(entry);
    let [i0, acc0, limit, one] = [1, 0, 10, 1].map(|v| t.c(v));
    t.unit(OpCode::Jump, header.raw(), 0, 0);

    // Pre-computed sequential node IDs: entry (0..5), header (5..9), body (9..12).
    let (acc_next_id, i_next_id) = (NodeId(9), NodeId(10));
    let (pi_off, pi_len) =
        t.0.push_ext_operands(&[entry.raw(), i0.raw(), body.raw(), i_next_id.raw()]);
    let (pa_off, pa_len) =
        t.0.push_ext_operands(&[entry.raw(), acc0.raw(), body.raw(), acc_next_id.raw()]);

    t.0.switch_to_block(header);
    let i_phi = t.0.emit(
        ext_node(OpCode::Phi, pi_off, pi_len, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let acc_phi = t.0.emit(
        ext_node(OpCode::Phi, pa_off, pa_len, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let cond = t.bool(
        OpCode::ICmp,
        i_phi.raw(),
        limit.raw(),
        CmpPred::LeS.as_u32(),
    );
    t.unit(OpCode::Branch, cond.raw(), body.raw(), exit.raw());

    t.0.switch_to_block(body);
    let acc_next = t.i64(OpCode::IAdd, acc_phi.raw(), i_phi.raw(), 0);
    let i_next = t.i64(OpCode::IAdd, i_phi.raw(), one.raw(), 0);
    assert_eq!(acc_next, acc_next_id);
    assert_eq!(i_next, i_next_id);
    t.unit(OpCode::Jump, header.raw(), 0, 0);

    t.0.switch_to_block(exit);
    t.ret(acc_phi.raw());
    for (from, to) in [
        (entry, header),
        (header, body),
        (header, exit),
        (body, header),
    ] {
        t.0.add_edge(from, to);
    }

    let res = UpqVm::new()
        .run_module(&t.single_mod("loop_sum", true))
        .expect("loop run failed");
    assert_eq!(res.exit_value, 55);
    assert!(res.steps > 50);
}

#[test]
fn executes_recursive_factorial_and_captures_print_i64() {
    const FN_MAIN: u64 = 1;
    const FN_FACT: u64 = 2;
    const FN_PRINT: u64 = 3;

    // fact(n): if n <= 1 { 1 } else { n * fact(n - 1) }
    let mut f = Tb::new();
    let (f_entry, f_base, f_rec) = (f.0.new_block(), f.0.new_block(), f.0.new_block());
    f.0.switch_to_block(f_entry);
    let n = f.i64(OpCode::Param, 0, 0, 0);
    let one = f.c(1);
    let cmp = f.bool(OpCode::ICmp, n.raw(), one.raw(), CmpPred::LeS.as_u32());
    f.unit(OpCode::Branch, cmp.raw(), f_base.raw(), f_rec.raw());
    f.0.switch_to_block(f_base);
    f.ret(one.raw());
    f.0.switch_to_block(f_rec);
    let n_minus_1 = f.i64(OpCode::ISub, n.raw(), one.raw(), 0);
    let sub_res = f.i64(
        OpCode::Call,
        FN_FACT as u32,
        n_minus_1.raw(),
        NodeId::NONE.raw(),
    );
    let prod = f.i64(OpCode::IMul, n.raw(), sub_res.raw(), 0);
    f.ret(prod.raw());

    // main(): r = fact(6); print_i64(r); return r
    let (mut m, _) = Tb::entry();
    let c6 = m.c(6);
    let fact6 = m.call_ext(FN_FACT, &[c6.raw()], false);
    m.call_ext(FN_PRINT, &[fact6.raw()], true);
    m.ret(fact6.raw());

    let mut module = UpqModule::new("recursive_fact");
    module.fn_sigs.extend([
        sig(FN_MAIN, "main", 0),
        sig(FN_FACT, "fact", 1),
        sig(FN_PRINT, "print_i64", 1),
    ]);
    module
        .functions
        .extend([m.0.finish(FN_MAIN, 1), f.0.finish(FN_FACT, 1)]);
    // Deliberately leave entry_fn_id = None to test fallback to "main".
    let res = UpqVm::new()
        .run_module(&module)
        .expect("recursive run failed");
    assert_eq!(res.exit_value, 720);
    assert_eq!(res.stdout, "720\n");
    assert!(res.steps > 20);
}

#[test]
fn enforces_assert_trap_step_limit_and_capability_gate() {
    let vm = UpqVm::new();
    assert_eq!(
        vm.run_module(&one_bb_mod("assert_fail", |t, _| {
            let fls = t.bool(OpCode::ConstBool, 0, 0, 0);
            t.unit(OpCode::Assert, fls.raw(), 7, 0);
            t.ret(NodeId::NONE.raw());
        })),
        Err(VmError::Trap(7))
    );
    assert_eq!(
        vm.run_module(&one_bb_mod("trap42", |t, _| {
            t.unit(OpCode::Trap, 42, 0, 0);
        })),
        Err(VmError::Trap(42))
    );
    assert_eq!(
        UpqVm::new()
            .with_max_steps(32)
            .run_module(&one_bb_mod("inf_loop", |t, bb| {
                t.unit(OpCode::Jump, bb.raw(), 0, 0);
            })),
        Err(VmError::StepLimitExceeded)
    );
    assert_eq!(
        vm.run_module(&UpqModule::new("empty")),
        Err(VmError::EntryNotFound)
    );

    let mut m5 = one_bb_mod("net_gated", |t, _| {
        let v = t.c(9);
        t.ret(v.raw());
    });
    m5.effect_names.push(String::from("std.net"));
    m5.fn_sigs[0].declared_effects.push(0);
    assert!(matches!(
        vm.run_module(&m5),
        Err(VmError::CapabilityDenied(_))
    ));
    let mut gate = CapabilityGate::deny_all();
    gate.grant(CapFlag::AllowNet);
    assert_eq!(
        UpqVm::new()
            .with_gate(gate)
            .run_module(&m5)
            .expect("granted net run failed")
            .exit_value,
        9
    );

    assert_eq!(
        vm.run_module(&one_bb_mod("unsupported", |t, _| {
            t.i64(OpCode::Fence, 0, 0, 0);
        })),
        Err(VmError::UnsupportedOp(OpCode::Fence.as_u8()))
    );
}
