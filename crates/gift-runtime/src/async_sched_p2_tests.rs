// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `async_sched` (part 2).

use super::tests_p1::{done_step, mk_sched, yield_step, yield_then_complete};
use super::*;

#[test]
fn fail_fast_sibling_abort_and_collect_all_isolation() {
    // FailFast: sibling Fail aborts sibling task immediately.
    let mut ff = mk_sched(16, 100, SchedulingMode::Fifo);
    let root = ff
        .open_nursery(None, "ff_root", NurseryPolicy::FailFast, None)
        .unwrap();
    let failing = ff
        .spawn_task(root, TaskSpec::new("failing"), |_| {
            done_step(TaskOutcome::Fail(404), 5, 10)
        })
        .unwrap();
    let sibling = ff
        .spawn_task(root, TaskSpec::new("sibling"), |_| yield_step(5, 10))
        .unwrap();

    // Outcome4 lattice: Cancel (2) > Fail (1).
    assert!(ff.join_nursery(root).unwrap().is_cancel());
    assert_eq!(ff.task_outcome(failing), Some(&TaskOutcome::Fail(404)));
    assert_eq!(
        ff.task_outcome(sibling),
        Some(&TaskOutcome::Cancel(CancelReason::SiblingFailed {
            nursery: root,
            source: failing
        }))
    );

    // Halt cascades even under CollectAll, while Fail does not.
    let mut ca = mk_sched(16, 100, SchedulingMode::Fifo);
    let ca_root = ca
        .open_nursery(None, "ca_root", NurseryPolicy::CollectAll, None)
        .unwrap();
    let ca_fail = ca
        .spawn_task(ca_root, TaskSpec::new("ca_fail"), |_| {
            done_step(TaskOutcome::Fail(7), 5, 10)
        })
        .unwrap();
    let ca_ok = ca
        .spawn_task(
            ca_root,
            TaskSpec::new("ca_ok"),
            yield_then_complete(1, TaskOutcome::Ok(99), 5, 10),
        )
        .unwrap();

    assert_eq!(ca.join_nursery(ca_root).unwrap(), TaskOutcome::Fail(7));
    assert_eq!(ca.task_outcome(ca_fail), Some(&TaskOutcome::Fail(7)));
    assert_eq!(ca.task_outcome(ca_ok), Some(&TaskOutcome::Ok(99)));

    // Halt always cascades cancellation to siblings and dominates Outcome4 lattice.
    let halt_nursery = ca
        .open_nursery(None, "halt_scope", NurseryPolicy::CollectAll, None)
        .unwrap();
    let halter = ca
        .spawn_task(halt_nursery, TaskSpec::new("halter"), |_| {
            done_step(TaskOutcome::Halt("invariant_violation".into()), 2, 1)
        })
        .unwrap();
    let bystander = ca
        .spawn_task(halt_nursery, TaskSpec::new("bystander"), |_| {
            yield_step(2, 1)
        })
        .unwrap();

    assert_eq!(
        ca.join_nursery(halt_nursery).unwrap(),
        TaskOutcome::Halt("invariant_violation".into())
    );
    assert_eq!(
        ca.task_outcome(bystander),
        Some(&TaskOutcome::Cancel(CancelReason::SiblingHalted {
            nursery: halt_nursery,
            source: halter
        }))
    );
}

#[test]
fn fuel_budget_preemption_enforced() {
    let mut sched = StructuredScheduler::new(SchedulerConfig::default());
    let root = sched
        .open_nursery(None, "fuel_root", NurseryPolicy::CollectAll, None)
        .unwrap();

    // Task 1 exhausts fuel incrementally across yields (budget=25, 10 per yield).
    let t_yield_exhaust = sched
        .spawn_task(root, TaskSpec::new("spin").with_fuel(25), |_| {
            yield_step(10, 1)
        })
        .unwrap();
    // Task 2 explicitly signals StepResult::FuelExhausted.
    let t_explicit = sched
        .spawn_task(root, TaskSpec::new("explicit_fuel").with_fuel(50), |_| {
            StepResult::FuelExhausted {
                fuel_used: 50,
                elapsed_ns: 2,
            }
        })
        .unwrap();
    // Task 3 completes within budget.
    let t_ok = sched
        .spawn_task(root, TaskSpec::new("within_budget").with_fuel(20), |_| {
            done_step(TaskOutcome::Ok(42), 20, 1)
        })
        .unwrap();

    sched.join_nursery(root).unwrap();
    assert_eq!(
        sched.task_outcome(t_yield_exhaust),
        Some(&TaskOutcome::Cancel(CancelReason::FuelExhausted {
            budget: 25
        }))
    );
    assert_eq!(
        sched.task_outcome(t_explicit),
        Some(&TaskOutcome::Cancel(CancelReason::FuelExhausted {
            budget: 50
        }))
    );
    assert_eq!(sched.task_outcome(t_ok), Some(&TaskOutcome::Ok(42)));

    let preempt_count = sched
        .trace()
        .iter()
        .filter(|e| matches!(e.kind, SchedEventKind::FuelPreempted { .. }))
        .count();
    assert_eq!(preempt_count, 2);
}

#[test]
fn logical_deadline_expiration_and_inheritance() {
    let mut sched = mk_sched(16, 1_000, SchedulingMode::Fifo);
    // Parent nursery enforces a 50ns deadline inherited by children.
    let parent = sched
        .open_nursery(None, "parent", NurseryPolicy::CollectAll, Some(50))
        .unwrap();
    let child = sched
        .open_nursery(Some(parent), "child", NurseryPolicy::CollectAll, Some(100))
        .unwrap();

    let fast = sched
        .spawn_task(child, TaskSpec::new("fast"), |_| {
            done_step(TaskOutcome::Ok(1), 5, 20)
        })
        .unwrap();
    let slow = sched
        .spawn_task(child, TaskSpec::new("slow"), |_| yield_step(5, 20))
        .unwrap();

    sched.join_nursery(parent).unwrap();
    assert_eq!(sched.task_outcome(fast), Some(&TaskOutcome::Ok(1)));
    assert!(matches!(
        sched.task_outcome(slow),
        Some(TaskOutcome::Cancel(CancelReason::DeadlineExceeded { deadline_ns: 50, now_ns }))
            if *now_ns >= 50
    ));
    assert!(sched.trace().iter().any(|e| {
        matches!(e.kind, SchedEventKind::DeadlineExpired { task_id, deadline_ns: 50, .. } if task_id == slow)
    }));
}
