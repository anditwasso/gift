// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `jepsen_linearizability`.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
enum RegisterInput {
    Write(u64),
    Read,
}
#[derive(Debug, Clone, PartialEq, Eq)]
enum RegisterOutput {
    Ack,
    Value(u64),
}

fn register_step(state: &u64, input: &RegisterInput) -> (u64, RegisterOutput) {
    match *input {
        RegisterInput::Write(v) => (v, RegisterOutput::Ack),
        RegisterInput::Read => (*state, RegisterOutput::Value(*state)),
    }
}

fn write_op(cid: u32, call: u64, ret: u64, v: u64) -> HistoryOp<RegisterInput, RegisterOutput> {
    HistoryOp {
        client_id: cid,
        call_time: call,
        return_time: ret,
        input: RegisterInput::Write(v),
        output: RegisterOutput::Ack,
    }
}
fn read_op(cid: u32, call: u64, ret: u64, v: u64) -> HistoryOp<RegisterInput, RegisterOutput> {
    HistoryOp {
        client_id: cid,
        call_time: call,
        return_time: ret,
        input: RegisterInput::Read,
        output: RegisterOutput::Value(v),
    }
}

#[test]
fn concurrent_register_history_is_linearizable_with_valid_witness() {
    let spec = SequentialSpec::new(0u64, register_step);
    let history = vec![
        write_op(1, 0, 10, 10),
        write_op(2, 2, 12, 20),
        read_op(3, 3, 9, 20),
        read_op(4, 11, 15, 10),
    ];
    match check_linearizability(&history, &spec, 1_000) {
        LinearizabilityVerdict::Linearizable { witness_order } => {
            assert_eq!(witness_order, vec![1, 2, 0, 3]);
            assert!(verify_linearization_witness(
                &history,
                &spec,
                &witness_order
            ));
        }
        other => panic!("expected Linearizable verdict, got {other:?}"),
    }
}

#[test]
fn stale_read_history_is_caught_as_non_linearizable() {
    let spec = SequentialSpec::new(0u64, register_step);
    let history = vec![
        write_op(1, 0, 5, 1),
        write_op(2, 6, 10, 2),
        read_op(3, 11, 15, 1),
    ];
    match check_linearizability(&history, &spec, 1_000) {
        LinearizabilityVerdict::NonLinearizable { explored_states } => {
            assert!(explored_states >= 1)
        }
        other => panic!("expected NonLinearizable verdict, got {other:?}"),
    }
}

#[test]
fn linearizability_checker_respects_step_budget_and_empty_history() {
    let spec = SequentialSpec::new(0u64, register_step);
    assert_eq!(
        check_linearizability(&[], &spec, 0),
        LinearizabilityVerdict::Linearizable {
            witness_order: Vec::new()
        }
    );
    let history = vec![
        write_op(1, 0, 10, 1),
        write_op(2, 0, 10, 2),
        read_op(3, 11, 15, 99),
    ];
    assert_eq!(
        check_linearizability(&history, &spec, 1),
        LinearizabilityVerdict::BudgetExhausted
    );
}

#[test]
fn jepsen_asymmetric_partition_schedule_is_deterministic_across_identical_seeds() {
    let config = JepsenChaosConfig {
        node_count: 5,
        duration_ns: 12_000_000_000,
        epoch_count: 6,
        asymmetric_link_drop_bps: 3_500,
        max_clock_skew_ns: 25_000_000,
        drop_bps: 1_000,
        reorder_bps: 2_000,
        duplicate_bps: 1_000,
        max_reorder_delay_ns: 15_000_000,
        max_crash_windows: 4,
        min_crash_duration_ns: 250_000_000,
        max_crash_duration_ns: 1_000_000_000,
    };
    let seed = 0xCAFE_BABE_1234_5678;
    let sched_a = JepsenChaosSchedule::generate(seed, config.clone());
    let sched_b = JepsenChaosSchedule::generate(seed, config.clone());
    assert_eq!(sched_a, sched_b);
    assert_ne!(
        sched_a,
        JepsenChaosSchedule::generate(seed.wrapping_add(1), config.clone())
    );
    assert!(sched_a.has_asymmetric_partition());
    assert_eq!(sched_a.clock_skew_ns.len(), config.node_count);
    for &skew in &sched_a.clock_skew_ns {
        assert!(skew.unsigned_abs() <= config.max_clock_skew_ns.unsigned_abs());
    }
    let sample = |sched: &JepsenChaosSchedule| -> Vec<ScheduledPacket> {
        let mut rng = DetRng::from_seed(seed ^ 0x55AA_55AA);
        (0..25u64)
            .map(|s| {
                let from = (s as usize) % config.node_count;
                sched.inject_message_fault(
                    from,
                    (from + 1) % config.node_count,
                    s.saturating_mul(400_000_000),
                    5_000_000,
                    &mut rng,
                )
            })
            .collect()
    };
    assert_eq!(sample(&sched_a), sample(&sched_b));
}
