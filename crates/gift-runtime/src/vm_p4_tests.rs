// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `vm` (part 4).

use super::tests_p1::{Tb, one_bb_mod, sig, temp_sandbox_dir};
use super::*;
use crate::arena::ArenaError;
use crate::async_sched::{CancelReason, NurseryPolicy, SchedulingMode};
use crate::os_runtime::{AuditDecision, OsEffectKind};
use crate::std_registry::CapFlag;

#[test]
fn runtime_host_e2e_fuses_vm_arena_os_io_and_scheduler() {
    const FN_MAIN: u64 = 1;
    const FN_CLOCK: u64 = 2;
    const FN_PRINT: u64 = 3;

    let sandbox = temp_sandbox_dir("e2e");

    // Build a module that queries `std.time.monotonic_ns`, adds 42, prints, and returns it.
    let (mut clk_b, _) = Tb::entry();
    let now_ns = clk_b.call_ext(FN_CLOCK, &[], false);
    let c42 = clk_b.c(42);
    let sum = clk_b.i64(OpCode::IAdd, now_ns.raw(), c42.raw(), 0);
    clk_b.call_ext(FN_PRINT, &[sum.raw()], true);
    clk_b.ret(sum.raw());

    let mut clock_mod = UpqModule::new("clock_bridge");
    clock_mod.effect_names.push(String::from("std.time"));
    let mut main_sig = sig(FN_MAIN, "main", 0);
    main_sig.declared_effects.push(0);
    clock_mod.fn_sigs.extend([
        main_sig,
        sig(FN_CLOCK, "std.time.monotonic_ns", 0),
        sig(FN_PRINT, "print_i64", 1),
    ]);
    clock_mod.functions.push(clk_b.0.finish(FN_MAIN, 1));
    clock_mod.entry_fn_id = Some(FN_MAIN);

    // 1. Fail-closed by default: both VM clock effect and OS fs write are denied.
    let mut denied_host = RuntimeHost::new(&sandbox);
    assert!(matches!(
        denied_host.run_module(&clock_mod),
        Err(VmError::CapabilityDenied(_))
    ));
    let pure_mod = one_bb_mod("pure_val", |t, _| {
        let [a, b] = [19, 23].map(|v| t.c(v));
        let res = t.i64(OpCode::IMul, a.raw(), b.raw(), 0);
        t.ret(res.raw());
    });
    assert!(matches!(
        denied_host.run_module_and_persist(&pure_mod, "blocked.txt"),
        Err(VmError::CapabilityDenied(_))
    ));

    // 2. Grant synchronized capabilities across UpqVm and OsIoHost.
    let caps = OsCapabilities::deny_all()
        .with_fs_read(true)
        .with_fs_write(true)
        .with_clock_monotonic(true);
    let mut host = RuntimeHost::new(&sandbox)
        .with_arena_quota(4096)
        .with_capabilities(caps)
        .with_scheduler_config(SchedulerConfig {
            max_tasks: 16,
            default_fuel_budget: 500,
            scheduling_mode: SchedulingMode::PriorityFifo,
        });

    // 3. Execute UpqVm + OsIoHost bridge and verify audit trail + persisted file.
    let clk_res = host
        .run_module_and_persist(&clock_mod, "reports/clock_run.txt")
        .expect("host clock + persist run failed");
    assert!(clk_res.exit_value >= 42);
    assert_eq!(clk_res.stdout, format!("{}\n", clk_res.exit_value));
    let persisted = host
        .os
        .fs_read_file("reports/clock_run.txt")
        .expect("sandbox read failed");
    assert_eq!(persisted, clk_res.stdout.as_bytes());
    assert!(host.os.audit_log().iter().any(|e| {
        e.effect == OsEffectKind::ClockMonotonic && e.decision == AuditDecision::Allowed
    }));
    assert!(host.os.audit_log().iter().any(|e| {
        e.effect == OsEffectKind::FsWriteFileAtomic && e.decision == AuditDecision::Allowed
    }));

    // 4. Execute UpqVm into GenerationalArena (Secret slot), verify read + zeroize + UAF guard.
    let (arena_res, secret_handle) = host
        .run_module_into_arena(&pure_mod, AllocKind::Secret)
        .expect("run_module_into_arena failed");
    assert_eq!(arena_res.exit_value, 437);
    assert!(host.arena.is_live(secret_handle));
    assert_eq!(host.read_i64(secret_handle), Ok(437));
    host.arena
        .dealloc(secret_handle)
        .expect("secret dealloc failed");
    assert_eq!(host.arena.stats().secret_zeroizations, 1);
    assert_eq!(host.read_i64(secret_handle), Err(ArenaError::UseAfterFree));

    // 5. Execute multiple UpqVm modules inside StructuredScheduler nursery.
    let nursery = host
        .scheduler
        .open_nursery(
            None,
            "wave26_vm_nursery",
            NurseryPolicy::FailFast,
            Some(10_000),
        )
        .expect("open nursery");

    let shift_mod = one_bb_mod("shift_calc", |t, _| {
        let [a, b] = [7, 4].map(|v| t.c(v));
        let s = t.i64(OpCode::Shl, a.raw(), b.raw(), 0);
        t.ret(s.raw());
    });

    let t1 = host
        .spawn_vm_task(
            nursery,
            TaskSpec::new("vm_mul").with_priority(10).with_fuel(200),
            pure_mod,
            None,
            Vec::new(),
        )
        .expect("spawn t1");
    let t2 = host
        .spawn_vm_task(
            nursery,
            TaskSpec::new("vm_shift").with_priority(5).with_fuel(200),
            shift_mod,
            None,
            Vec::new(),
        )
        .expect("spawn t2");

    let nursery_outcome = host.scheduler.join_nursery(nursery).expect("join nursery");
    assert_eq!(nursery_outcome, TaskOutcome::Ok(437));
    assert_eq!(host.scheduler.task_outcome(t1), Some(&TaskOutcome::Ok(437)));
    assert_eq!(host.scheduler.task_outcome(t2), Some(&TaskOutcome::Ok(112)));
    assert_eq!(host.scheduler.active_task_count(), 0);
    assert_ne!(host.scheduler.trace_digest(), 0);

    let _ = std::fs::remove_dir_all(&sandbox);
}

#[test]
fn runtime_host_scheduler_fail_fast_cascades_on_vm_trap() {
    let sandbox = temp_sandbox_dir("fail_fast");
    let mut gate = CapabilityGate::deny_all();
    gate.grant(CapFlag::AllowFs);
    let mut host = RuntimeHost::new(&sandbox).with_capability_gate(gate);
    assert!(host.os.capabilities().fs_read);
    assert!(host.os.capabilities().fs_write);
    assert!(!host.os.capabilities().net_loopback);

    let nursery = host
        .scheduler
        .open_nursery(None, "fail_fast_vm", NurseryPolicy::FailFast, None)
        .expect("open nursery");

    let trap_mod = one_bb_mod("trap_worker", |t, _| {
        t.unit(OpCode::Trap, 99, 0, 0);
    });
    let ok_mod = one_bb_mod("ok_worker", |t, _| {
        let v = t.c(123);
        t.ret(v.raw());
    });

    let t_fail = host
        .spawn_vm_task(
            nursery,
            TaskSpec::new("high_prio_trap").with_priority(20),
            trap_mod,
            None,
            Vec::new(),
        )
        .expect("spawn trap task");
    let t_sibling = host
        .spawn_vm_task(
            nursery,
            TaskSpec::new("low_prio_sibling").with_priority(1),
            ok_mod,
            None,
            Vec::new(),
        )
        .expect("spawn sibling task");

    let outcome = host.scheduler.join_nursery(nursery).expect("join nursery");
    assert_eq!(
        host.scheduler.task_outcome(t_fail),
        Some(&TaskOutcome::Fail(99))
    );
    assert_eq!(
        host.scheduler.task_outcome(t_sibling),
        Some(&TaskOutcome::Cancel(CancelReason::SiblingFailed {
            nursery,
            source: t_fail,
        }))
    );
    assert!(outcome.is_cancel());

    let _ = std::fs::remove_dir_all(&sandbox);
}
