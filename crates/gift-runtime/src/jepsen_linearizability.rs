//! Wing & Gong / Porcupine deterministic linearizability checker and Jepsen
//! asymmetric partition / clock-skew chaos schedule engine (`#46`).
//!
//! Uses `BTreeSet` and [`crate::det_collections::DetRng`] for bit-exact replay.

use std::collections::BTreeSet;

use crate::det_collections::DetRng;

/// A single recorded client operation interval in a concurrent execution history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryOp<I, O> {
    pub client_id: u32,
    pub call_time: u64,
    pub return_time: u64,
    pub input: I,
    pub output: O,
}

/// Pure sequential specification of a linearizable data structure or service.
#[derive(Debug, Clone)]
pub struct SequentialSpec<S, I, O> {
    pub initial_state: S,
    pub step: fn(&S, &I) -> (S, O),
}

impl<S, I, O> SequentialSpec<S, I, O> {
    pub fn new(initial_state: S, step: fn(&S, &I) -> (S, O)) -> Self {
        Self {
            initial_state,
            step,
        }
    }
    pub fn apply(&self, state: &S, input: &I) -> (S, O) {
        (self.step)(state, input)
    }
}

/// Outcome of deterministic Wing & Gong / Porcupine linearizability verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinearizabilityVerdict {
    Linearizable { witness_order: Vec<usize> },
    NonLinearizable { explored_states: usize },
    BudgetExhausted,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct BitMask(Vec<u64>);

impl BitMask {
    fn new(bits: usize) -> Self {
        Self(vec![0u64; bits.div_ceil(64)])
    }
    fn is_set(&self, i: usize) -> bool {
        (self.0[i / 64] & (1u64 << (i % 64))) != 0
    }
    fn with_set(&self, i: usize) -> Self {
        let mut next = self.clone();
        next.0[i / 64] |= 1u64 << (i % 64);
        next
    }
}

struct SearchFrame<S> {
    mask: BitMask,
    state: S,
    linearized_count: usize,
    candidates: Vec<usize>,
    next_candidate_pos: usize,
}

fn eligible_candidates<I, O>(
    ops: &[HistoryOp<I, O>],
    order: &[usize],
    mask: &BitMask,
) -> Vec<usize> {
    let Some(&first) = order.iter().find(|&&i| !mask.is_set(i)) else {
        return Vec::new();
    };
    let min_ret = ops[first].return_time;
    order
        .iter()
        .copied()
        .filter(|&i| !mask.is_set(i) && ops[i].call_time <= min_ret)
        .collect()
}

/// Checks whether `ops` is linearizable with respect to `spec` using Wing & Gong /
/// Porcupine memoized DFS bounded by `max_steps` visited states.
pub fn check_linearizability<S, I, O>(
    ops: &[HistoryOp<I, O>],
    spec: &SequentialSpec<S, I, O>,
    max_steps: usize,
) -> LinearizabilityVerdict
where
    S: Clone + Ord,
    O: PartialEq,
{
    let n = ops.len();
    if n == 0 {
        return LinearizabilityVerdict::Linearizable {
            witness_order: Vec::new(),
        };
    }
    if ops.iter().any(|op| op.call_time > op.return_time) {
        return LinearizabilityVerdict::NonLinearizable { explored_states: 0 };
    }
    if max_steps == 0 {
        return LinearizabilityVerdict::BudgetExhausted;
    }

    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| (ops[i].return_time, ops[i].call_time, ops[i].client_id, i));

    let init_mask = BitMask::new(n);
    let init_state = spec.initial_state.clone();
    let init_candidates = eligible_candidates(ops, &order, &init_mask);
    let mut visited = BTreeSet::from([(init_mask.clone(), init_state.clone())]);
    let mut explored_states = 1usize;
    let mut witness = Vec::with_capacity(n);
    let mut stack = vec![SearchFrame {
        mask: init_mask,
        state: init_state,
        linearized_count: 0,
        candidates: init_candidates,
        next_candidate_pos: 0,
    }];

    while let Some(frame) = stack.last_mut() {
        if frame.next_candidate_pos >= frame.candidates.len() {
            stack.pop();
            witness.pop();
            continue;
        }
        let op_idx = frame.candidates[frame.next_candidate_pos];
        frame.next_candidate_pos += 1;

        let (next_state, expected_output) = spec.apply(&frame.state, &ops[op_idx].input);
        if expected_output != ops[op_idx].output {
            continue;
        }
        let next_count = frame.linearized_count + 1;
        if next_count == n {
            witness.push(op_idx);
            return LinearizabilityVerdict::Linearizable {
                witness_order: witness,
            };
        }
        let next_mask = frame.mask.with_set(op_idx);
        if !visited.insert((next_mask.clone(), next_state.clone())) {
            continue;
        }
        explored_states += 1;
        if explored_states > max_steps {
            return LinearizabilityVerdict::BudgetExhausted;
        }
        let candidates = eligible_candidates(ops, &order, &next_mask);
        witness.push(op_idx);
        stack.push(SearchFrame {
            mask: next_mask,
            state: next_state,
            linearized_count: next_count,
            candidates,
            next_candidate_pos: 0,
        });
    }
    LinearizabilityVerdict::NonLinearizable { explored_states }
}

/// Independently verifies that `witness_order` is a valid linearization of `ops` under `spec`.
pub fn verify_linearization_witness<S, I, O>(
    ops: &[HistoryOp<I, O>],
    spec: &SequentialSpec<S, I, O>,
    witness_order: &[usize],
) -> bool
where
    S: Clone,
    O: PartialEq,
{
    let n = ops.len();
    if witness_order.len() != n {
        return false;
    }
    let mut seen = vec![false; n];
    let mut max_call = 0u64;
    let mut state = spec.initial_state.clone();
    for (pos, &idx) in witness_order.iter().enumerate() {
        if idx >= n || seen[idx] {
            return false;
        }
        seen[idx] = true;
        let op = &ops[idx];
        if op.call_time > op.return_time || (pos > 0 && op.return_time < max_call) {
            return false;
        }
        max_call = max_call.max(op.call_time);
        let (next_state, expected) = spec.apply(&state, &op.input);
        if expected != op.output {
            return false;
        }
        state = next_state;
    }
    true
}

/// Directed (asymmetric) reachability matrix between cluster nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartitionMatrix {
    node_count: usize,
    blocked: Vec<bool>,
}

impl PartitionMatrix {
    pub fn fully_connected(node_count: usize) -> Self {
        Self {
            node_count,
            blocked: vec![false; node_count.saturating_mul(node_count)],
        }
    }
    pub fn node_count(&self) -> usize {
        self.node_count
    }
    pub fn can_deliver(&self, from: usize, to: usize) -> bool {
        from < self.node_count && to < self.node_count && !self.blocked[from * self.node_count + to]
    }
    pub fn block_link(&mut self, from: usize, to: usize) {
        if from < self.node_count && to < self.node_count && from != to {
            self.blocked[from * self.node_count + to] = true;
        }
    }
    pub fn heal_link(&mut self, from: usize, to: usize) {
        if from < self.node_count && to < self.node_count {
            self.blocked[from * self.node_count + to] = false;
        }
    }
    pub fn isolate_symmetric(&mut self, group_a: &[usize], group_b: &[usize]) {
        for &a in group_a {
            for &b in group_b {
                self.block_link(a, b);
                self.block_link(b, a);
            }
        }
    }
    pub fn heal_all(&mut self) {
        self.blocked.fill(false);
    }
    pub fn is_asymmetric(&self) -> bool {
        (0..self.node_count).any(|i| {
            ((i + 1)..self.node_count).any(|j| self.can_deliver(i, j) != self.can_deliver(j, i))
        })
    }
}

/// Time-bounded network partition epoch with its active asymmetric [`PartitionMatrix`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartitionEpoch {
    pub start_time_ns: u64,
    pub end_time_ns: u64,
    pub matrix: PartitionMatrix,
}

/// Deterministic crash/restart fault window for a single node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrashWindow {
    pub node: usize,
    pub crash_time_ns: u64,
    pub restart_time_ns: u64,
}

/// Per-packet network fault decision produced by [`JepsenChaosSchedule::inject_message_fault`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageFault {
    Deliver { delay_ns: u64 },
    Drop,
    Reorder { extra_delay_ns: u64 },
    Duplicate { copies: u8, spacing_ns: u64 },
}

/// Scheduled packet delivery outcome under the chaos schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledPacket {
    pub from: usize,
    pub to: usize,
    pub send_time_ns: u64,
    pub fault: MessageFault,
    pub delivery_times_ns: Vec<u64>,
}

/// Configuration parameters for generating a deterministic [`JepsenChaosSchedule`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JepsenChaosConfig {
    pub node_count: usize,
    pub duration_ns: u64,
    pub epoch_count: usize,
    pub asymmetric_link_drop_bps: u16,
    pub max_clock_skew_ns: i64,
    pub drop_bps: u16,
    pub reorder_bps: u16,
    pub duplicate_bps: u16,
    pub max_reorder_delay_ns: u64,
    pub max_crash_windows: usize,
    pub min_crash_duration_ns: u64,
    pub max_crash_duration_ns: u64,
}

impl Default for JepsenChaosConfig {
    fn default() -> Self {
        Self {
            node_count: 5,
            duration_ns: 10_000_000_000,
            epoch_count: 4,
            asymmetric_link_drop_bps: 2_500,
            max_clock_skew_ns: 50_000_000,
            drop_bps: 500,
            reorder_bps: 1_500,
            duplicate_bps: 500,
            max_reorder_delay_ns: 20_000_000,
            max_crash_windows: 3,
            min_crash_duration_ns: 500_000_000,
            max_crash_duration_ns: 2_000_000_000,
        }
    }
}

const DOMAIN_PARTITIONS: u64 = 0x5041_5254_4954_494F;
const DOMAIN_CLOCK_SKEW: u64 = 0x434C_4F43_4B53_4B57;
const DOMAIN_CRASH_WINS: u64 = 0x4352_4153_4857_494E;

/// Deterministic Jepsen chaos schedule combining asymmetric partitions,
/// bounded clock skew, packet faults, and crash/restart windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JepsenChaosSchedule {
    pub seed: u64,
    pub node_count: usize,
    pub duration_ns: u64,
    pub partition_epochs: Vec<PartitionEpoch>,
    pub clock_skew_ns: Vec<i64>,
    pub crash_windows: Vec<CrashWindow>,
    config: JepsenChaosConfig,
}

impl JepsenChaosSchedule {
    pub fn generate(seed: u64, config: JepsenChaosConfig) -> Self {
        let root = DetRng::from_seed(seed);
        Self {
            seed,
            node_count: config.node_count,
            duration_ns: config.duration_ns,
            partition_epochs: build_partition_epochs(&config, &mut root.fork(DOMAIN_PARTITIONS)),
            clock_skew_ns: build_clock_skews(&config, &mut root.fork(DOMAIN_CLOCK_SKEW)),
            crash_windows: build_crash_windows(&config, &mut root.fork(DOMAIN_CRASH_WINS)),
            config,
        }
    }

    pub fn partition_at(&self, time_ns: u64) -> Option<&PartitionMatrix> {
        self.partition_epochs
            .iter()
            .find(|e| (e.start_time_ns..e.end_time_ns).contains(&time_ns))
            .map(|e| &e.matrix)
    }

    pub fn has_asymmetric_partition(&self) -> bool {
        self.partition_epochs
            .iter()
            .any(|e| e.matrix.is_asymmetric())
    }

    pub fn node_clock_ns(&self, node: usize, true_time_ns: u64) -> u64 {
        true_time_ns.saturating_add_signed(self.clock_skew_ns.get(node).copied().unwrap_or(0))
    }

    pub fn is_node_crashed(&self, node: usize, time_ns: u64) -> bool {
        self.crash_windows
            .iter()
            .any(|w| w.node == node && (w.crash_time_ns..w.restart_time_ns).contains(&time_ns))
    }

    pub fn can_deliver(&self, from: usize, to: usize, time_ns: u64) -> bool {
        from < self.node_count
            && to < self.node_count
            && !self.is_node_crashed(from, time_ns)
            && !self.is_node_crashed(to, time_ns)
            && self
                .partition_at(time_ns)
                .is_none_or(|m| m.can_deliver(from, to))
    }

    pub fn inject_message_fault(
        &self,
        from: usize,
        to: usize,
        send_time_ns: u64,
        base_latency_ns: u64,
        rng: &mut DetRng,
    ) -> ScheduledPacket {
        let base_arrive = send_time_ns.saturating_add(base_latency_ns);
        let (fault, delivery_times_ns) = if !self.can_deliver(from, to, send_time_ns) {
            (MessageFault::Drop, Vec::new())
        } else {
            let roll = rng.next_range(10_000);
            let drop_end = u64::from(self.config.drop_bps);
            let reorder_end = drop_end.saturating_add(u64::from(self.config.reorder_bps));
            let dup_end = reorder_end.saturating_add(u64::from(self.config.duplicate_bps));
            if roll < drop_end {
                (MessageFault::Drop, Vec::new())
            } else if roll < reorder_end {
                let extra_delay_ns = if self.config.max_reorder_delay_ns == 0 {
                    0
                } else {
                    1 + rng.next_range(self.config.max_reorder_delay_ns)
                };
                (
                    MessageFault::Reorder { extra_delay_ns },
                    vec![base_arrive.saturating_add(extra_delay_ns)],
                )
            } else if roll < dup_end {
                let copies = 2 + (rng.next_range(2) as u8);
                let spacing_ns = 1 + rng.next_range(self.config.max_reorder_delay_ns.max(1));
                let times = (0..u64::from(copies))
                    .map(|k| base_arrive.saturating_add(spacing_ns.saturating_mul(k)))
                    .collect();
                (MessageFault::Duplicate { copies, spacing_ns }, times)
            } else {
                (
                    MessageFault::Deliver {
                        delay_ns: base_latency_ns,
                    },
                    vec![base_arrive],
                )
            }
        };
        ScheduledPacket {
            from,
            to,
            send_time_ns,
            fault,
            delivery_times_ns,
        }
    }
}

fn build_partition_epochs(cfg: &JepsenChaosConfig, rng: &mut DetRng) -> Vec<PartitionEpoch> {
    if cfg.epoch_count == 0 || cfg.duration_ns == 0 {
        return Vec::new();
    }
    let (count, thresh) = (
        cfg.epoch_count as u64,
        u64::from(cfg.asymmetric_link_drop_bps),
    );
    (0..cfg.epoch_count)
        .map(|idx| {
            let start_time_ns = cfg.duration_ns.saturating_mul(idx as u64) / count;
            let end_time_ns = if idx + 1 == cfg.epoch_count {
                cfg.duration_ns
            } else {
                cfg.duration_ns.saturating_mul((idx + 1) as u64) / count
            };
            let mut matrix = PartitionMatrix::fully_connected(cfg.node_count);
            for from in 0..cfg.node_count {
                for to in 0..cfg.node_count {
                    if from != to && rng.next_range(10_000) < thresh {
                        matrix.block_link(from, to);
                    }
                }
            }
            PartitionEpoch {
                start_time_ns,
                end_time_ns,
                matrix,
            }
        })
        .collect()
}

fn build_clock_skews(cfg: &JepsenChaosConfig, rng: &mut DetRng) -> Vec<i64> {
    let max_skew = cfg.max_clock_skew_ns.unsigned_abs();
    let span = max_skew.saturating_mul(2).saturating_add(1);
    (0..cfg.node_count)
        .map(|_| {
            if max_skew == 0 {
                return 0;
            }
            let raw = rng.next_range(span);
            if raw >= max_skew {
                i64::try_from(raw - max_skew).unwrap_or(i64::MAX)
            } else {
                -i64::try_from(max_skew - raw).unwrap_or(i64::MAX)
            }
        })
        .collect()
}

fn build_crash_windows(cfg: &JepsenChaosConfig, rng: &mut DetRng) -> Vec<CrashWindow> {
    if cfg.node_count == 0 || cfg.duration_ns == 0 || cfg.max_crash_windows == 0 {
        return Vec::new();
    }
    let min_d = cfg.min_crash_duration_ns.min(cfg.max_crash_duration_ns);
    let span = cfg
        .min_crash_duration_ns
        .max(cfg.max_crash_duration_ns)
        .saturating_sub(min_d)
        .saturating_add(1);
    let mut windows: Vec<CrashWindow> = (0..cfg.max_crash_windows)
        .map(|_| {
            let node = rng.next_range(cfg.node_count as u64) as usize;
            let crash_time_ns = rng.next_range(cfg.duration_ns);
            let restart_time_ns = crash_time_ns
                .saturating_add(min_d.saturating_add(rng.next_range(span)))
                .min(cfg.duration_ns);
            CrashWindow {
                node,
                crash_time_ns,
                restart_time_ns,
            }
        })
        .collect();
    windows.sort_by_key(|w| (w.crash_time_ns, w.node, w.restart_time_ns));
    windows
}

#[cfg(test)]
mod tests {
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
}
