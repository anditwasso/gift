// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `async_sched` (part 3).

use super::tests_p1::{done_step, mk_sched, yield_step, yield_then_complete};
use super::*;

#[test]
fn bounded_queue_backpressure_rejection_and_reclamation() {
    let mut sched = mk_sched(2, 100, SchedulingMode::Fifo);
    let root = sched
        .open_nursery(None, "bounded", NurseryPolicy::FailFast, None)
        .unwrap();

    let t1 = sched
        .spawn_task(root, TaskSpec::new("t1"), |_| {
            done_step(TaskOutcome::Ok(1), 1, 1)
        })
        .unwrap();
    let _t2 = sched
        .spawn_task(root, TaskSpec::new("t2"), |_| {
            done_step(TaskOutcome::Ok(2), 1, 1)
        })
        .unwrap();

    // Third concurrent task must be rejected with QueueFull.
    let rejected = sched.spawn_task(root, TaskSpec::new("t3"), |_| {
        done_step(TaskOutcome::Ok(3), 1, 1)
    });
    assert_eq!(
        rejected,
        Err(SchedError::QueueFull {
            max_tasks: 2,
            active_tasks: 2
        })
    );

    // Complete one task; slot is reclaimed and spawning succeeds again.
    assert_eq!(sched.step(), Some(t1));
    assert_eq!(sched.active_task_count(), 1);

    let t3 = sched
        .spawn_task(root, TaskSpec::new("t3_retry"), |_| {
            done_step(TaskOutcome::Ok(3), 1, 1)
        })
        .unwrap();
    sched.join_nursery(root).unwrap();
    assert_eq!(sched.task_outcome(t3), Some(&TaskOutcome::Ok(3)));
    assert!(
        sched
            .trace()
            .iter()
            .any(|e| matches!(e.kind, SchedEventKind::SpawnRejected { max_tasks: 2, .. }))
    );
}

#[test]
fn deterministic_trace_replay_across_runs() {
    let run_scenario = |extra_elapsed: u64| {
        let mut sched = mk_sched(8, 50, SchedulingMode::PriorityFifo);
        let root = sched
            .open_nursery(None, "replay_root", NurseryPolicy::CollectAll, Some(200))
            .unwrap();
        let sub = sched
            .open_nursery(Some(root), "replay_sub", NurseryPolicy::FailFast, None)
            .unwrap();

        sched
            .spawn_task(root, TaskSpec::new("a").with_priority(5), move |ctx| {
                if ctx.step_index < 2 {
                    yield_step(10, 15 + extra_elapsed)
                } else {
                    done_step(TaskOutcome::Ok(100), 10, 10)
                }
            })
            .unwrap();
        sched
            .spawn_task(
                sub,
                TaskSpec::new("b").with_priority(10).with_fuel(25),
                |_| yield_step(15, 10),
            )
            .unwrap();
        sched
            .spawn_task(sub, TaskSpec::new("c").with_priority(3), |_| {
                done_step(TaskOutcome::Fail(9), 5, 5)
            })
            .unwrap();

        sched.join_nursery(root).unwrap();
        sched
    };

    let (r1, r2, r3) = (run_scenario(0), run_scenario(0), run_scenario(1));
    assert_eq!(r1.trace(), r2.trace());
    assert_eq!(r1.trace_digest(), r2.trace_digest());
    assert!(r2.verify_trace_parity(r1.trace()).is_ok());
    assert!(r3.verify_trace_parity(r1.trace()).is_err());
    assert_ne!(r1.trace_digest(), r3.trace_digest());
}

#[test]
fn nested_fail_fast_propagates_to_fail_fast_parent_but_stops_at_collect_all() {
    let mut sched = mk_sched(16, 100, SchedulingMode::Fifo);
    let grand = sched
        .open_nursery(None, "grand_collect", NurseryPolicy::CollectAll, None)
        .unwrap();
    let parent = sched
        .open_nursery(Some(grand), "parent_ff", NurseryPolicy::FailFast, None)
        .unwrap();
    let child = sched
        .open_nursery(Some(parent), "child_ff", NurseryPolicy::FailFast, None)
        .unwrap();

    let grand_survivor = sched
        .spawn_task(
            grand,
            TaskSpec::new("grand_survivor"),
            yield_then_complete(1, TaskOutcome::Ok(77), 5, 5),
        )
        .unwrap();
    let parent_sibling = sched
        .spawn_task(parent, TaskSpec::new("parent_sibling"), |_| {
            yield_step(5, 5)
        })
        .unwrap();
    let child_fail = sched
        .spawn_task(child, TaskSpec::new("child_fail"), |_| {
            done_step(TaskOutcome::Fail(55), 5, 5)
        })
        .unwrap();

    assert_eq!(sched.task_name(child_fail), Some("child_fail"));
    sched.join_nursery(grand).unwrap();
    assert_eq!(sched.task_outcome(child_fail), Some(&TaskOutcome::Fail(55)));
    assert_eq!(
        sched.task_outcome(parent_sibling),
        Some(&TaskOutcome::Cancel(CancelReason::SiblingFailed {
            nursery: child,
            source: child_fail
        }))
    );
    assert_eq!(
        sched.task_outcome(grand_survivor),
        Some(&TaskOutcome::Ok(77))
    );
    assert_eq!(sched.active_task_count(), 0);
}
