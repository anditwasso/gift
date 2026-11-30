//! Wing & Gong / Porcupine deterministic linearizability checker and Jepsen
//! asymmetric partition / clock-skew chaos schedule engine (`#46`).
//!
//! All state exploration, memoization, and fault injection rely exclusively on
//! `std` ordered collections (`BTreeSet`) and [`crate::det_collections::DetRng`]
//! for 100% bit-exact deterministic replay.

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
    /// Constructs a sequential specification from an initial state and pure transition function.
    pub fn new(initial_state: S, step: fn(&S, &I) -> (S, O)) -> Self {
        Self {
            initial_state,
            step,
        }
    }

    /// Evaluates one pure sequential transition.
    pub fn apply(&self, state: &S, input: &I) -> (S, O) {
        (self.step)(state, input)
    }
}

/// Outcome of deterministic Wing & Gong / Porcupine linearizability verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinearizabilityVerdict {
    /// History is linearizable; `witness_order` lists operation indices in valid linearization order.
    Linearizable { witness_order: Vec<usize> },
    /// Exhaustive memoized search proved no valid linearization exists.
    NonLinearizable { explored_states: usize },
    /// Search stopped cleanly after reaching the caller-specified `max_steps` state budget.
    BudgetExhausted,
}

/// Arbitrary-width deterministic bitset tracking which operations have been linearized.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct BitMask {
    words: Vec<u64>,
}

impl BitMask {
    fn new(num_bits: usize) -> Self {
        Self {
            words: vec![0u64; num_bits.div_ceil(64)],
        }
    }

    fn is_set(&self, idx: usize) -> bool {
        (self.words[idx / 64] & (1u64 << (idx % 64))) != 0
    }

    fn with_set(&self, idx: usize) -> Self {
        let mut next = self.clone();
        next.words[idx / 64] |= 1u64 << (idx % 64);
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

/// Computes the Wing & Gong / Porcupine minimal-return-time concurrent frontier:
/// every unlinearized operation whose `call_time <= min_return_time` among all
/// remaining unlinearized operations.
///
/// `order` must be pre-sorted by `(return_time, call_time, client_id, original_index)`.
fn eligible_candidates<I, O>(
    ops: &[HistoryOp<I, O>],
    order: &[usize],
    mask: &BitMask,
) -> Vec<usize> {
    let mut min_return_time: Option<u64> = None;
    let mut candidates = Vec::new();

    for &idx in order {
        if mask.is_set(idx) {
            continue;
        }
        let op = &ops[idx];
        let min_ret = match min_return_time {
            Some(t) => t,
            None => {
                min_return_time = Some(op.return_time);
                op.return_time
            }
        };
        if op.call_time <= min_ret {
            candidates.push(idx);
        }
    }

    candidates
}

/// Checks whether `ops` is linearizable with respect to `spec` using Wing & Gong /
/// Porcupine memoized DFS over minimal-return-time concurrent operations.
///
/// Exploration is strictly deterministic (using `BTreeSet` memoization and canonical
/// candidate ordering) and bounded by `max_steps` visited states.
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

    // Reject malformed operation intervals where return precedes invocation.
    if ops.iter().any(|op| op.call_time > op.return_time) {
        return LinearizabilityVerdict::NonLinearizable { explored_states: 0 };
    }

    if max_steps == 0 {
        return LinearizabilityVerdict::BudgetExhausted;
    }

    // Canonical order: earliest return time first (Porcupine heuristic), with
    // deterministic tie-breakers ending in original index.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&idx| {
        let op = &ops[idx];
        (op.return_time, op.call_time, op.client_id, idx)
    });

    let init_mask = BitMask::new(n);
    let init_state = spec.initial_state.clone();
    let init_candidates = eligible_candidates(ops, &order, &init_mask);

    let mut visited: BTreeSet<(BitMask, S)> = BTreeSet::new();
    visited.insert((init_mask.clone(), init_state.clone()));
    let mut explored_states: usize = 1;

    let mut witness: Vec<usize> = Vec::with_capacity(n);
    let mut stack: Vec<SearchFrame<S>> = vec![SearchFrame {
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

        let next_candidates = eligible_candidates(ops, &order, &next_mask);
        witness.push(op_idx);
        stack.push(SearchFrame {
            mask: next_mask,
            state: next_state,
            linearized_count: next_count,
            candidates: next_candidates,
            next_candidate_pos: 0,
        });
    }

    LinearizabilityVerdict::NonLinearizable { explored_states }
}

/// Independently verifies that `witness_order` is a valid linearization of `ops`
/// under `spec`: a permutation of `0..ops.len()`, respecting real-time precedence,
/// and matching every recorded output under sequential execution.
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
    for &idx in witness_order {
        if idx >= n || seen[idx] {
            return false;
        }
        seen[idx] = true;
    }

    // Real-time precedence: no earlier witness op may start strictly after a later op returns.
    let mut max_call_so_far: u64 = 0;
    let mut state = spec.initial_state.clone();
    for (pos, &idx) in witness_order.iter().enumerate() {
        let op = &ops[idx];
        if op.call_time > op.return_time {
            return false;
        }
        if pos > 0 && op.return_time < max_call_so_far {
            return false;
        }
        if op.call_time > max_call_so_far {
            max_call_so_far = op.call_time;
        }

        let (next_state, expected_output) = spec.apply(&state, &op.input);
        if expected_output != op.output {
            return false;
        }
        state = next_state;
    }

    true
}

/// Directed (asymmetric) reachability matrix between cluster nodes.
///
/// A blocked entry at `(from, to)` drops packets sent from `from` to `to` while
/// allowing the reverse direction `(to, from)` to remain open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartitionMatrix {
    node_count: usize,
    blocked: Vec<bool>,
}

impl PartitionMatrix {
    /// Creates a fully connected matrix where all nodes can reach one another.
    pub fn fully_connected(node_count: usize) -> Self {
        Self {
            node_count,
            blocked: vec![false; node_count.saturating_mul(node_count)],
        }
    }

    /// Returns the number of nodes in the partition matrix.
    pub fn node_count(&self) -> usize {
        self.node_count
    }

    /// Returns `true` if packets from `from` to `to` are permitted by this matrix.
    pub fn can_deliver(&self, from: usize, to: usize) -> bool {
        if from >= self.node_count || to >= self.node_count {
            return false;
        }
        !self.blocked[from * self.node_count + to]
    }

    /// Blocks directed delivery from `from` to `to` (self-links remain deliverable).
    pub fn block_link(&mut self, from: usize, to: usize) {
        if from < self.node_count && to < self.node_count && from != to {
            self.blocked[from * self.node_count + to] = true;
        }
    }

    /// Restores directed delivery from `from` to `to`.
    pub fn heal_link(&mut self, from: usize, to: usize) {
        if from < self.node_count && to < self.node_count {
            self.blocked[from * self.node_count + to] = false;
        }
    }

    /// Symmetrically isolates every node in `group_a` from every node in `group_b`.
    pub fn isolate_symmetric(&mut self, group_a: &[usize], group_b: &[usize]) {
        for &a in group_a {
            for &b in group_b {
                self.block_link(a, b);
                self.block_link(b, a);
            }
        }
    }

    /// Heals all blocked links in the matrix.
    pub fn heal_all(&mut self) {
        self.blocked.fill(false);
    }

    /// Returns `true` if at least one node pair `(i, j)` has asymmetric connectivity.
    pub fn is_asymmetric(&self) -> bool {
        for i in 0..self.node_count {
            for j in (i + 1)..self.node_count {
                if self.can_deliver(i, j) != self.can_deliver(j, i) {
                    return true;
                }
            }
        }
        false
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
    /// Normal delivery with base latency.
    Deliver { delay_ns: u64 },
    /// Packet dropped due to partition, node crash, or random loss.
    Drop,
    /// Packet delayed by additional jitter, causing out-of-order arrival.
    Reorder { extra_delay_ns: u64 },
    /// Packet duplicated into `copies` deliveries spaced by `spacing_ns`.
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
    /// Probability (in basis points, `0..=10_000`) that each directed link is blocked in an epoch.
    pub asymmetric_link_drop_bps: u16,
    /// Maximum absolute per-node clock skew in nanoseconds (`[-max, +max]`).
    pub max_clock_skew_ns: i64,
    /// Packet drop probability in basis points (`0..=10_000`).
    pub drop_bps: u16,
    /// Packet reordering probability in basis points (`0..=10_000`).
    pub reorder_bps: u16,
    /// Packet duplication probability in basis points (`0..=10_000`).
    pub duplicate_bps: u16,
    /// Upper bound on additional reordering delay in nanoseconds.
    pub max_reorder_delay_ns: u64,
    /// Maximum number of node crash/restart windows to schedule.
    pub max_crash_windows: usize,
    /// Minimum crash duration in nanoseconds.
    pub min_crash_duration_ns: u64,
    /// Maximum crash duration in nanoseconds.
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

/// 100% deterministic Jepsen chaos schedule combining asymmetric network partitions,
/// bounded per-node clock skew, message drops/reordering/duplication, and crash/restart windows.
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
    /// Deterministically generates a full chaos schedule from `seed` and `config`
    /// using [`DetRng`] domain-separated streams.
    pub fn generate(seed: u64, config: JepsenChaosConfig) -> Self {
        let root_rng = DetRng::from_seed(seed);

        let partition_epochs = build_partition_epochs(&config, &mut root_rng.fork(DOMAIN_PARTITIONS));
        let clock_skew_ns = build_clock_skews(&config, &mut root_rng.fork(DOMAIN_CLOCK_SKEW));
        let crash_windows = build_crash_windows(&config, &mut root_rng.fork(DOMAIN_CRASH_WINS));

        Self {
            seed,
            node_count: config.node_count,
            duration_ns: config.duration_ns,
            partition_epochs,
            clock_skew_ns,
            crash_windows,
            config,
        }
    }

    /// Returns the active [`PartitionMatrix`] at `time_ns`, if `time_ns` falls within an epoch.
    pub fn partition_at(&self, time_ns: u64) -> Option<&PartitionMatrix> {
        self.partition_epochs
            .iter()
            .find(|epoch| (epoch.start_time_ns..epoch.end_time_ns).contains(&time_ns))
            .map(|epoch| &epoch.matrix)
    }

    /// Returns `true` if any generated partition epoch exhibits asymmetric reachability.
    pub fn has_asymmetric_partition(&self) -> bool {
        self.partition_epochs
            .iter()
            .any(|epoch| epoch.matrix.is_asymmetric())
    }

    /// Returns the skewed local clock reading (in nanoseconds) for `node` at `true_time_ns`.
    pub fn node_clock_ns(&self, node: usize, true_time_ns: u64) -> u64 {
        let skew = self.clock_skew_ns.get(node).copied().unwrap_or(0);
        true_time_ns.saturating_add_signed(skew)
    }

    /// Returns `true` if `node` is inside a crash window at `time_ns`.
    pub fn is_node_crashed(&self, node: usize, time_ns: u64) -> bool {
        self.crash_windows.iter().any(|w| {
            w.node == node && (w.crash_time_ns..w.restart_time_ns).contains(&time_ns)
        })
    }

    /// Returns `true` if `from` can deliver a packet to `to` at `time_ns` under both
    /// crash windows and the active asymmetric partition matrix.
    pub fn can_deliver(&self, from: usize, to: usize, time_ns: u64) -> bool {
        if from >= self.node_count || to >= self.node_count {
            return false;
        }
        if self.is_node_crashed(from, time_ns) || self.is_node_crashed(to, time_ns) {
            return false;
        }
        match self.partition_at(time_ns) {
            Some(matrix) => matrix.can_deliver(from, to),
            None => true,
        }
    }

    /// Deterministically applies partition, crash, drop, reorder, or duplication faults
    /// to a single packet sent from `from` to `to` at `send_time_ns`.
    pub fn inject_message_fault(
        &self,
        from: usize,
        to: usize,
        send_time_ns: u64,
        base_latency_ns: u64,
        rng: &mut DetRng,
    ) -> ScheduledPacket {
        if !self.can_deliver(from, to, send_time_ns) {
            return ScheduledPacket {
                from,
                to,
                send_time_ns,
                fault: MessageFault::Drop,
                delivery_times_ns: Vec::new(),
            };
        }

        let roll = rng.next_range(10_000);
        let drop_end = u64::from(self.config.drop_bps);
        let reorder_end = drop_end.saturating_add(u64::from(self.config.reorder_bps));
        let dup_end = reorder_end.saturating_add(u64::from(self.config.duplicate_bps));

        if roll < drop_end {
            ScheduledPacket {
                from,
                to,
                send_time_ns,
                fault: MessageFault::Drop,
                delivery_times_ns: Vec::new(),
            }
        } else if roll < reorder_end {
            let extra_delay_ns = if self.config.max_reorder_delay_ns == 0 {
                0
            } else {
                1 + rng.next_range(self.config.max_reorder_delay_ns)
            };
            let arrive = send_time_ns
                .saturating_add(base_latency_ns)
                .saturating_add(extra_delay_ns);
            ScheduledPacket {
                from,
                to,
                send_time_ns,
                fault: MessageFault::Reorder { extra_delay_ns },
                delivery_times_ns: vec![arrive],
            }
        } else if roll < dup_end {
            let copies = 2 + (rng.next_range(2) as u8);
            let spacing_ns = 1 + rng.next_range(self.config.max_reorder_delay_ns.max(1));
            let base_arrive = send_time_ns.saturating_add(base_latency_ns);
            let mut delivery_times_ns = Vec::with_capacity(usize::from(copies));
            for copy_idx in 0..u64::from(copies) {
                delivery_times_ns
                    .push(base_arrive.saturating_add(spacing_ns.saturating_mul(copy_idx)));
            }
            ScheduledPacket {
                from,
                to,
                send_time_ns,
                fault: MessageFault::Duplicate { copies, spacing_ns },
                delivery_times_ns,
            }
        } else {
            ScheduledPacket {
                from,
                to,
                send_time_ns,
                fault: MessageFault::Deliver {
                    delay_ns: base_latency_ns,
                },
                delivery_times_ns: vec![send_time_ns.saturating_add(base_latency_ns)],
            }
        }
    }
}

fn build_partition_epochs(config: &JepsenChaosConfig, rng: &mut DetRng) -> Vec<PartitionEpoch> {
    if config.epoch_count == 0 || config.duration_ns == 0 {
        return Vec::new();
    }

    let mut epochs = Vec::with_capacity(config.epoch_count);
    let epoch_count_u64 = config.epoch_count as u64;
    let drop_threshold = u64::from(config.asymmetric_link_drop_bps);

    for epoch_idx in 0..config.epoch_count {
        let start_time_ns =
            config.duration_ns.saturating_mul(epoch_idx as u64) / epoch_count_u64;
        let end_time_ns = if epoch_idx + 1 == config.epoch_count {
            config.duration_ns
        } else {
            config.duration_ns.saturating_mul((epoch_idx + 1) as u64) / epoch_count_u64
        };

        let mut matrix = PartitionMatrix::fully_connected(config.node_count);
        for from in 0..config.node_count {
            for to in 0..config.node_count {
                if from != to && rng.next_range(10_000) < drop_threshold {
                    matrix.block_link(from, to);
                }
            }
        }

        epochs.push(PartitionEpoch {
            start_time_ns,
            end_time_ns,
            matrix,
        });
    }

    epochs
}

fn build_clock_skews(config: &JepsenChaosConfig, rng: &mut DetRng) -> Vec<i64> {
    let max_skew = config.max_clock_skew_ns.unsigned_abs();
    let mut skews = Vec::with_capacity(config.node_count);

    for _ in 0..config.node_count {
        if max_skew == 0 {
            skews.push(0);
            continue;
        }
        let span = max_skew.saturating_mul(2).saturating_add(1);
        let raw = rng.next_range(span);
        let skew = if raw >= max_skew {
            i64::try_from(raw - max_skew).unwrap_or(i64::MAX)
        } else {
            -i64::try_from(max_skew - raw).unwrap_or(i64::MAX)
        };
        skews.push(skew);
    }

    skews
}

fn build_crash_windows(config: &JepsenChaosConfig, rng: &mut DetRng) -> Vec<CrashWindow> {
    if config.node_count == 0 || config.duration_ns == 0 || config.max_crash_windows == 0 {
        return Vec::new();
    }

    let min_dur = config.min_crash_duration_ns.min(config.max_crash_duration_ns);
    let max_dur = config.min_crash_duration_ns.max(config.max_crash_duration_ns);
    let dur_span = max_dur.saturating_sub(min_dur).saturating_add(1);

    let mut windows = Vec::with_capacity(config.max_crash_windows);
    for _ in 0..config.max_crash_windows {
        let node = rng.next_range(config.node_count as u64) as usize;
        let crash_time_ns = rng.next_range(config.duration_ns);
        let dur = min_dur.saturating_add(rng.next_range(dur_span));
        let restart_time_ns = crash_time_ns.saturating_add(dur).min(config.duration_ns);
        windows.push(CrashWindow {
            node,
            crash_time_ns,
            restart_time_ns,
        });
    }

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

    #[test]
    fn concurrent_register_history_is_linearizable_with_valid_witness() {
        let spec = SequentialSpec::new(0u64, register_step);

        // Concurrent writes (10 and 20) with overlapping reads:
        // Valid linearization must place Write(20) -> Read(20) -> Write(10) -> Read(10).
        let history = vec![
            HistoryOp {
                client_id: 1,
                call_time: 0,
                return_time: 10,
                input: RegisterInput::Write(10),
                output: RegisterOutput::Ack,
            },
            HistoryOp {
                client_id: 2,
                call_time: 2,
                return_time: 12,
                input: RegisterInput::Write(20),
                output: RegisterOutput::Ack,
            },
            HistoryOp {
                client_id: 3,
                call_time: 3,
                return_time: 9,
                input: RegisterInput::Read,
                output: RegisterOutput::Value(20),
            },
            HistoryOp {
                client_id: 4,
                call_time: 11,
                return_time: 15,
                input: RegisterInput::Read,
                output: RegisterOutput::Value(10),
            },
        ];

        let verdict = check_linearizability(&history, &spec, 1_000);
        match verdict {
            LinearizabilityVerdict::Linearizable { witness_order } => {
                assert_eq!(witness_order, vec![1, 2, 0, 3]);
                assert!(verify_linearization_witness(&history, &spec, &witness_order));
            }
            other => panic!("expected Linearizable verdict, got {other:?}"),
        }
    }

    #[test]
    fn stale_read_history_is_caught_as_non_linearizable() {
        let spec = SequentialSpec::new(0u64, register_step);

        // Write(1) completes before Write(2) starts; Read starts after Write(2)
        // completes yet observes stale value 1.
        let history = vec![
            HistoryOp {
                client_id: 1,
                call_time: 0,
                return_time: 5,
                input: RegisterInput::Write(1),
                output: RegisterOutput::Ack,
            },
            HistoryOp {
                client_id: 2,
                call_time: 6,
                return_time: 10,
                input: RegisterInput::Write(2),
                output: RegisterOutput::Ack,
            },
            HistoryOp {
                client_id: 3,
                call_time: 11,
                return_time: 15,
                input: RegisterInput::Read,
                output: RegisterOutput::Value(1),
            },
        ];

        let verdict = check_linearizability(&history, &spec, 1_000);
        match verdict {
            LinearizabilityVerdict::NonLinearizable { explored_states } => {
                assert!(explored_states >= 1);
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
                witness_order: Vec::new(),
            }
        );

        let history = vec![
            HistoryOp {
                client_id: 1,
                call_time: 0,
                return_time: 10,
                input: RegisterInput::Write(1),
                output: RegisterOutput::Ack,
            },
            HistoryOp {
                client_id: 2,
                call_time: 0,
                return_time: 10,
                input: RegisterInput::Write(2),
                output: RegisterOutput::Ack,
            },
            HistoryOp {
                client_id: 3,
                call_time: 11,
                return_time: 15,
                input: RegisterInput::Read,
                output: RegisterOutput::Value(99),
            },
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
        let sched_other = JepsenChaosSchedule::generate(seed.wrapping_add(1), config.clone());

        assert_eq!(sched_a, sched_b);
        assert_ne!(sched_a, sched_other);
        assert!(sched_a.has_asymmetric_partition());
        assert_eq!(sched_a.clock_skew_ns.len(), config.node_count);
        for &skew in &sched_a.clock_skew_ns {
            assert!(skew.unsigned_abs() <= config.max_clock_skew_ns.unsigned_abs());
        }

        let mut rng_a = DetRng::from_seed(seed ^ 0x55AA_55AA);
        let mut rng_b = DetRng::from_seed(seed ^ 0x55AA_55AA);
        let mut packets_a = Vec::new();
        let mut packets_b = Vec::new();
        for step in 0..25u64 {
            let from = (step as usize) % config.node_count;
            let to = ((step as usize) + 1) % config.node_count;
            let send_time = step.saturating_mul(400_000_000);
            packets_a.push(sched_a.inject_message_fault(
                from,
                to,
                send_time,
                5_000_000,
                &mut rng_a,
            ));
            packets_b.push(sched_b.inject_message_fault(
                from,
                to,
                send_time,
                5_000_000,
                &mut rng_b,
            ));
        }
        assert_eq!(packets_a, packets_b);
    }
}
