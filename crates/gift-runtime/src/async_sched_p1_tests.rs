// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `async_sched`.

use super::*;

pub(super) fn mk_sched(max_tasks: usize, fuel: u64, mode: SchedulingMode) -> StructuredScheduler {
    StructuredScheduler::new(SchedulerConfig {
        max_tasks,
        default_fuel_budget: fuel,
        scheduling_mode: mode,
    })
}

pub(super) fn yield_step(fuel_used: u64, elapsed_ns: u64) -> StepResult {
    StepResult::Yield {
        fuel_used,
        elapsed_ns,
    }
}

pub(super) fn done_step(outcome: TaskOutcome, fuel_used: u64, elapsed_ns: u64) -> StepResult {
    StepResult::Complete {
        outcome,
        fuel_used,
        elapsed_ns,
    }
}

pub(super) fn yield_then_complete(
    yields: u64,
    outcome: TaskOutcome,
    fuel: u64,
    elapsed: u64,
) -> impl FnMut(&TaskContext) -> StepResult + 'static {
    move |ctx| {
        if ctx.step_index < yields {
            yield_step(fuel, elapsed)
        } else {
            done_step(outcome.clone(), fuel, elapsed)
        }
    }
}

pub(super) fn polled_ids(sched: &StructuredScheduler) -> Vec<TaskId> {
    sched
        .trace()
        .iter()
        .filter_map(|e| match e.kind {
            SchedEventKind::TaskPolled { task_id, .. } => Some(task_id),
            _ => None,
        })
        .collect()
}

#[test]
fn multi_task_cooperative_completion_fifo_and_priority() {
    // FIFO mode: tasks interleave strictly in spawn/re-enqueue order.
    let mut fifo = mk_sched(8, 100, SchedulingMode::Fifo);
    let root = fifo
        .open_nursery(None, "root", NurseryPolicy::FailFast, None)
        .unwrap();

    let t1 = fifo
        .spawn_task(
            root,
            TaskSpec::new("t1").with_priority(1),
            yield_then_complete(2, TaskOutcome::Ok(11), 10, 5),
        )
        .unwrap();
    let t2 = fifo
        .spawn_task(
            root,
            TaskSpec::new("t2").with_priority(10),
            yield_then_complete(1, TaskOutcome::Ok(22), 10, 5),
        )
        .unwrap();

    assert_eq!(fifo.join_nursery(root).unwrap(), TaskOutcome::Ok(22));
    assert_eq!(fifo.task_outcome(t1), Some(&TaskOutcome::Ok(11)));
    assert_eq!(fifo.task_outcome(t2), Some(&TaskOutcome::Ok(22)));
    assert_eq!(fifo.active_task_count(), 0);
    assert_eq!(polled_ids(&fifo), vec![t1, t2, t1, t2, t1]);

    // PriorityFifo mode: higher priority task completes before lower priority task runs.
    let mut prio = mk_sched(8, 100, SchedulingMode::PriorityFifo);
    let root_p = prio
        .open_nursery(None, "root_p", NurseryPolicy::FailFast, None)
        .unwrap();
    let low = prio
        .spawn_task(root_p, TaskSpec::new("low").with_priority(1), |_| {
            done_step(TaskOutcome::Ok(1), 5, 2)
        })
        .unwrap();
    let high = prio
        .spawn_task(
            root_p,
            TaskSpec::new("high").with_priority(20),
            yield_then_complete(1, TaskOutcome::Ok(2), 5, 2),
        )
        .unwrap();
    assert!(prio.join_nursery(root_p).unwrap().is_ok());
    assert_eq!(polled_ids(&prio), vec![high, high, low]);
}

#[test]
fn nested_nursery_cascading_cancellation_prevents_orphans() {
    let mut sched = StructuredScheduler::new(SchedulerConfig::default());
    let root = sched
        .open_nursery(None, "root", NurseryPolicy::FailFast, None)
        .unwrap();
    let child = sched
        .open_nursery(Some(root), "child", NurseryPolicy::FailFast, None)
        .unwrap();
    let grandchild = sched
        .open_nursery(Some(child), "grandchild", NurseryPolicy::FailFast, None)
        .unwrap();

    let t_root = sched
        .spawn_task(root, TaskSpec::new("root_worker"), |_| yield_step(1, 10))
        .unwrap();
    let t_child = sched
        .spawn_task(child, TaskSpec::new("child_worker"), |_| yield_step(1, 10))
        .unwrap();
    let t_grand = sched
        .spawn_task(grandchild, TaskSpec::new("grand_worker"), |_| {
            yield_step(1, 10)
        })
        .unwrap();

    // Step once, then close the root scope early.
    assert_eq!(sched.step(), Some(t_root));
    let expected = TaskOutcome::Cancel(CancelReason::NurseryCancelled(root));
    assert_eq!(sched.close_nursery(root).unwrap(), expected);
    assert_eq!(sched.active_task_count(), 0);
    assert!(!sched.has_active_descendants(root));

    for tid in [t_root, t_child, t_grand] {
        assert_eq!(sched.task_outcome(tid), Some(&expected));
    }
    for nid in [root, child, grandchild] {
        assert_eq!(sched.nursery(nid).unwrap().state, NurseryState::Closed);
    }

    // Spawning into any closed nursery is rejected.
    assert_eq!(
        sched.spawn_task(grandchild, TaskSpec::new("orphan"), |_| done_step(
            TaskOutcome::Ok(0),
            1,
            1
        )),
        Err(SchedError::NurseryClosed(grandchild))
    );
}

#[test]
fn outcome4_lattice_join_monotonicity() {
    let ok = TaskOutcome::Ok(1);
    let fail = TaskOutcome::Fail(2);
    let cancel = TaskOutcome::Cancel(CancelReason::Manual);
    let halt = TaskOutcome::Halt("boom".into());

    assert_eq!(ok.clone().join(fail.clone()), fail);
    assert_eq!(fail.clone().join(cancel.clone()), cancel);
    assert_eq!(cancel.clone().join(halt.clone()), halt);
    assert_eq!(halt.clone().join(ok), halt);
}
