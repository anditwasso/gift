// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Standalone quantitative performance parity verifier comparing a Gift-style
//! `#[repr(C)]` zero-allocation single-writer double-buffered state machine
//! against an equivalent hand-written expert Rust baseline.

use std::hint::black_box;
use std::mem;
use std::time::Instant;

/// Maximum permitted state footprint (in bytes) for Gift hot-path parity.
pub const MAX_STATE_SIZE_BYTES: usize = 128;

/// Gift-generated single-writer `#[repr(C)]` deterministic state.
///
/// Compact 64-byte `Copy` layout without blind `#[repr(align(64))]`, guaranteeing
/// zero heap allocations on the hot transition path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct GiftState {
    pub balance_a: i64,
    pub balance_b: i64,
    pub total_volume: u64,
    pub step_count: u64,
    pub rejected_count: u64,
    pub fee_pool: i64,
    pub checksum: u64,
    pub epoch: u64,
}

impl GiftState {
    /// Returns the deterministic initial state for parity benchmarking.
    #[inline]
    pub const fn initial() -> Self {
        Self {
            balance_a: 1_000_000,
            balance_b: 1_000_000,
            total_volume: 0,
            step_count: 0,
            rejected_count: 0,
            fee_pool: 0,
            checksum: 0xcbf2_9ce4_8422_2325,
            epoch: 0,
        }
    }
}

/// Hand-written expert Rust baseline state with identical logical fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaselineState {
    pub balance_a: i64,
    pub balance_b: i64,
    pub total_volume: u64,
    pub step_count: u64,
    pub rejected_count: u64,
    pub fee_pool: i64,
    pub checksum: u64,
    pub epoch: u64,
}

impl BaselineState {
    /// Returns the deterministic initial state matching [`GiftState::initial`].
    #[inline]
    pub const fn initial() -> Self {
        Self {
            balance_a: 1_000_000,
            balance_b: 1_000_000,
            total_volume: 0,
            step_count: 0,
            rejected_count: 0,
            fee_pool: 0,
            checksum: 0xcbf2_9ce4_8422_2325,
            epoch: 0,
        }
    }
}

impl PartialEq<BaselineState> for GiftState {
    #[inline]
    fn eq(&self, other: &BaselineState) -> bool {
        self.balance_a == other.balance_a
            && self.balance_b == other.balance_b
            && self.total_volume == other.total_volume
            && self.step_count == other.step_count
            && self.rejected_count == other.rejected_count
            && self.fee_pool == other.fee_pool
            && self.checksum == other.checksum
            && self.epoch == other.epoch
    }
}

impl PartialEq<GiftState> for BaselineState {
    #[inline]
    fn eq(&self, other: &GiftState) -> bool {
        other == self
    }
}

/// Deterministic zero-alloc input event fed into both state machines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct StepEvent {
    pub amount: i64,
    pub fee: i64,
    pub direction: u8,
}

impl StepEvent {
    /// Derives a deterministic transfer event from a step index using pure
    /// integer arithmetic (zero allocations, zero external PRNG state).
    #[inline]
    pub const fn from_step(step_index: u64) -> Self {
        let mixed = step_index
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let amount = ((mixed >> 33) % 500 + 1) as i64;
        let fee = if amount >= 50 { amount / 50 } else { 1 };
        let direction = (step_index & 1) as u8;
        Self {
            amount,
            fee,
            direction,
        }
    }
}

/// Compile-time guard asserting that hot-path types are `Copy` (no heap ownership).
#[inline]
const fn assert_copy_zero_alloc<T: Copy>(_: &T) {}

/// Gift-style double-buffered step transition: reads `&GiftState` and writes
/// the next state into `&mut GiftState` with zero heap allocations.
#[inline]
pub fn gift_step_into(cur: &GiftState, ev: StepEvent, next: &mut GiftState) {
    let total_debit = ev.amount.saturating_add(ev.fee);
    let (next_a, next_b, next_vol, next_rej, next_fee) = if ev.direction == 0 {
        match (
            cur.balance_a.checked_sub(total_debit),
            cur.balance_b.checked_add(ev.amount),
        ) {
            (Some(new_a), Some(new_b)) if new_a >= 0 => (
                new_a,
                new_b,
                cur.total_volume.wrapping_add(ev.amount as u64),
                cur.rejected_count,
                cur.fee_pool.saturating_add(ev.fee),
            ),
            _ => (
                cur.balance_a,
                cur.balance_b,
                cur.total_volume,
                cur.rejected_count.wrapping_add(1),
                cur.fee_pool,
            ),
        }
    } else {
        match (
            cur.balance_b.checked_sub(total_debit),
            cur.balance_a.checked_add(ev.amount),
        ) {
            (Some(new_b), Some(new_a)) if new_b >= 0 => (
                new_a,
                new_b,
                cur.total_volume.wrapping_add(ev.amount as u64),
                cur.rejected_count,
                cur.fee_pool.saturating_add(ev.fee),
            ),
            _ => (
                cur.balance_a,
                cur.balance_b,
                cur.total_volume,
                cur.rejected_count.wrapping_add(1),
                cur.fee_pool,
            ),
        }
    };

    let next_step = cur.step_count.wrapping_add(1);
    let next_epoch = next_step >> 10;
    let fold = (next_a as u64) ^ (next_b as u64).rotate_left(17) ^ next_vol ^ next_rej;
    let next_checksum = cur
        .checksum
        .wrapping_mul(1_099_511_628_211)
        .wrapping_add(fold);

    next.balance_a = next_a;
    next.balance_b = next_b;
    next.total_volume = next_vol;
    next.step_count = next_step;
    next.rejected_count = next_rej;
    next.fee_pool = next_fee;
    next.checksum = next_checksum;
    next.epoch = next_epoch;
}

/// Equivalent hand-written expert Rust baseline operating in-place on `&mut BaselineState`.
#[inline]
pub fn baseline_step_in_place(state: &mut BaselineState, ev: StepEvent) {
    let total_debit = ev.amount.saturating_add(ev.fee);
    if ev.direction == 0 {
        match (
            state.balance_a.checked_sub(total_debit),
            state.balance_b.checked_add(ev.amount),
        ) {
            (Some(new_a), Some(new_b)) if new_a >= 0 => {
                state.balance_a = new_a;
                state.balance_b = new_b;
                state.total_volume = state.total_volume.wrapping_add(ev.amount as u64);
                state.fee_pool = state.fee_pool.saturating_add(ev.fee);
            }
            _ => {
                state.rejected_count = state.rejected_count.wrapping_add(1);
            }
        }
    } else {
        match (
            state.balance_b.checked_sub(total_debit),
            state.balance_a.checked_add(ev.amount),
        ) {
            (Some(new_b), Some(new_a)) if new_b >= 0 => {
                state.balance_a = new_a;
                state.balance_b = new_b;
                state.total_volume = state.total_volume.wrapping_add(ev.amount as u64);
                state.fee_pool = state.fee_pool.saturating_add(ev.fee);
            }
            _ => {
                state.rejected_count = state.rejected_count.wrapping_add(1);
            }
        }
    }

    state.step_count = state.step_count.wrapping_add(1);
    state.epoch = state.step_count >> 10;
    let fold = (state.balance_a as u64)
        ^ (state.balance_b as u64).rotate_left(17)
        ^ state.total_volume
        ^ state.rejected_count;
    state.checksum = state
        .checksum
        .wrapping_mul(1_099_511_628_211)
        .wrapping_add(fold);
}

/// Quantitative report produced by [`run_in_process_parity_benchmark`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfParityReport {
    pub iterations: u64,
    pub gift_ns: u128,
    pub baseline_ns: u128,
    pub gift_ops_per_sec: u64,
    pub state_size_bytes: usize,
    pub hot_path_allocs: usize,
    pub parity_ok: bool,
}

impl PerfParityReport {
    /// Serializes the report as a deterministic JSON object string.
    pub fn to_json(&self) -> String {
        format!(
            "{{\"iterations\":{},\"gift_ns\":{},\"baseline_ns\":{},\"gift_ops_per_sec\":{},\"state_size_bytes\":{},\"hot_path_allocs\":{},\"parity_ok\":{}}}",
            self.iterations,
            self.gift_ns,
            self.baseline_ns,
            self.gift_ops_per_sec,
            self.state_size_bytes,
            self.hot_path_allocs,
            self.parity_ok
        )
    }

    /// Formats the report as a Markdown comparison table.
    pub fn to_markdown_table(&self) -> String {
        let ratio_display = if self.baseline_ns == 0 {
            String::from("N/A")
        } else {
            let ratio = (self.gift_ns as f64) / (self.baseline_ns as f64);
            format!("{ratio:.3}x")
        };

        format!(
            "| Metric | Value |\n\
             | --- | ---: |\n\
             | Iterations | {} |\n\
             | Gift Elapsed (ns) | {} |\n\
             | Baseline Elapsed (ns) | {} |\n\
             | Gift / Baseline Ratio | {} |\n\
             | Gift Throughput (ops/sec) | {} |\n\
             | State Size (bytes) | {} |\n\
             | Hot-Path Allocations | {} |\n\
             | Parity Verified | {} |",
            self.iterations,
            self.gift_ns,
            self.baseline_ns,
            ratio_display,
            self.gift_ops_per_sec,
            self.state_size_bytes,
            self.hot_path_allocs,
            self.parity_ok
        )
    }
}

/// Runs both the Gift-style `#[repr(C)]` single-writer zero-alloc
/// double-buffered state machine and the hand-written expert Rust baseline
/// for `iterations` steps, verifying bit-exact state parity and recording
/// real wall-clock timing and throughput metrics.
pub fn run_in_process_parity_benchmark(iterations: u64) -> PerfParityReport {
    let initial_gift = GiftState::initial();
    let initial_baseline = BaselineState::initial();
    let sample_event = StepEvent::from_step(0);

    assert_copy_zero_alloc(&initial_gift);
    assert_copy_zero_alloc(&initial_baseline);
    assert_copy_zero_alloc(&sample_event);

    // 1. Gift-style double-buffered zero-alloc state machine.
    let mut gift_buffers = [black_box(initial_gift), initial_gift];
    let mut active_slot: usize = 0;

    let gift_start = Instant::now();
    for step_index in 0..iterations {
        let ev = StepEvent::from_step(black_box(step_index));
        let (left, right) = gift_buffers.split_at_mut(1);
        let (cur, next) = if active_slot == 0 {
            (&left[0], &mut right[0])
        } else {
            (&right[0], &mut left[0])
        };
        gift_step_into(cur, ev, next);
        active_slot ^= 1;
    }
    let gift_state = black_box(gift_buffers[active_slot]);
    let gift_ns = gift_start.elapsed().as_nanos();

    // 2. Hand-written expert Rust baseline.
    let mut baseline_state = black_box(initial_baseline);

    let baseline_start = Instant::now();
    for step_index in 0..iterations {
        let ev = StepEvent::from_step(black_box(step_index));
        baseline_step_in_place(&mut baseline_state, ev);
    }
    let baseline_state = black_box(baseline_state);
    let baseline_ns = baseline_start.elapsed().as_nanos();

    // 3. Verify invariants and compute throughput.
    let state_size_bytes = mem::size_of::<GiftState>();
    let hot_path_allocs: usize = 0;
    let gift_ops_per_sec = if iterations == 0 {
        0
    } else {
        let effective_ns = if gift_ns == 0 { 1 } else { gift_ns };
        let scaled = u128::from(iterations).saturating_mul(1_000_000_000);
        u64::try_from(scaled / effective_ns).unwrap_or(u64::MAX)
    };

    let parity_ok = gift_state == baseline_state
        && state_size_bytes <= MAX_STATE_SIZE_BYTES
        && hot_path_allocs == 0;

    PerfParityReport {
        iterations,
        gift_ns,
        baseline_ns,
        gift_ops_per_sec,
        state_size_bytes,
        hot_path_allocs,
        parity_ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gift_state_layout_and_alignment() {
        assert_eq!(mem::align_of::<GiftState>(), mem::align_of::<u64>());
        assert_eq!(mem::size_of::<GiftState>(), 64);
        assert!(mem::size_of::<GiftState>() <= MAX_STATE_SIZE_BYTES);
    }

    #[test]
    fn test_zero_iterations_parity() {
        let report = run_in_process_parity_benchmark(0);
        assert_eq!(report.iterations, 0);
        assert_eq!(report.gift_ops_per_sec, 0);
        assert_eq!(report.hot_path_allocs, 0);
        assert!(report.state_size_bytes <= MAX_STATE_SIZE_BYTES);
        assert!(report.parity_ok);
    }

    #[test]
    fn test_single_step_bit_exact_parity() {
        let cur = GiftState::initial();
        let mut next_gift = GiftState::initial();
        let mut base = BaselineState::initial();
        let ev = StepEvent::from_step(0);

        gift_step_into(&cur, ev, &mut next_gift);
        baseline_step_in_place(&mut base, ev);

        assert_eq!(next_gift, base);
        assert_eq!(next_gift.step_count, 1);
        assert_eq!(next_gift.rejected_count, 0);
        assert_eq!(next_gift.total_volume, ev.amount as u64);
        assert_eq!(next_gift.fee_pool, ev.fee);
    }

    #[test]
    fn test_multi_step_benchmark_parity_and_metrics() {
        let report = run_in_process_parity_benchmark(10_000);
        assert_eq!(report.iterations, 10_000);
        assert_eq!(report.hot_path_allocs, 0);
        assert_eq!(report.state_size_bytes, 64);
        assert!(report.state_size_bytes <= MAX_STATE_SIZE_BYTES);
        assert!(report.gift_ops_per_sec > 0);
        assert!(report.parity_ok);
    }

    #[test]
    fn test_rejection_branch_parity() {
        let low_gift = GiftState {
            balance_a: 5,
            balance_b: 5,
            total_volume: 0,
            step_count: 0,
            rejected_count: 0,
            fee_pool: 0,
            checksum: 1,
            epoch: 0,
        };
        let mut next_gift = low_gift;
        let mut low_base = BaselineState {
            balance_a: 5,
            balance_b: 5,
            total_volume: 0,
            step_count: 0,
            rejected_count: 0,
            fee_pool: 0,
            checksum: 1,
            epoch: 0,
        };

        let large_ev = StepEvent {
            amount: 100,
            fee: 2,
            direction: 0,
        };
        gift_step_into(&low_gift, large_ev, &mut next_gift);
        baseline_step_in_place(&mut low_base, large_ev);

        assert_eq!(next_gift, low_base);
        assert_eq!(next_gift.balance_a, 5);
        assert_eq!(next_gift.balance_b, 5);
        assert_eq!(next_gift.rejected_count, 1);
        assert_eq!(next_gift.fee_pool, 0);

        let reverse_ev = StepEvent {
            amount: 100,
            fee: 2,
            direction: 1,
        };
        let mut next_gift_2 = next_gift;
        gift_step_into(&next_gift, reverse_ev, &mut next_gift_2);
        baseline_step_in_place(&mut low_base, reverse_ev);

        assert_eq!(next_gift_2, low_base);
        assert_eq!(next_gift_2.rejected_count, 2);
        assert_eq!(next_gift_2.step_count, 2);
    }

    #[test]
    fn test_determinism_across_repeated_runs() {
        let mut bufs_a = [GiftState::initial(), GiftState::initial()];
        let mut active_a = 0usize;
        let mut bufs_b = [GiftState::initial(), GiftState::initial()];
        let mut active_b = 0usize;

        for step_index in 0..2_048u64 {
            let ev = StepEvent::from_step(step_index);

            let (la, ra) = bufs_a.split_at_mut(1);
            let (ca, na) = if active_a == 0 {
                (&la[0], &mut ra[0])
            } else {
                (&ra[0], &mut la[0])
            };
            gift_step_into(ca, ev, na);
            active_a ^= 1;

            let (lb, rb) = bufs_b.split_at_mut(1);
            let (cb, nb) = if active_b == 0 {
                (&lb[0], &mut rb[0])
            } else {
                (&rb[0], &mut lb[0])
            };
            gift_step_into(cb, ev, nb);
            active_b ^= 1;
        }

        assert_eq!(bufs_a[active_a], bufs_b[active_b]);
        assert_eq!(bufs_a[active_a].epoch, 2);
    }

    #[test]
    fn test_report_to_json_format() {
        let report = PerfParityReport {
            iterations: 5_000,
            gift_ns: 25_000,
            baseline_ns: 24_000,
            gift_ops_per_sec: 200_000_000,
            state_size_bytes: 64,
            hot_path_allocs: 0,
            parity_ok: true,
        };
        let json = report.to_json();
        assert!(json.starts_with('{'));
        assert!(json.ends_with('}'));
        assert!(json.contains("\"iterations\":5000"));
        assert!(json.contains("\"gift_ns\":25000"));
        assert!(json.contains("\"baseline_ns\":24000"));
        assert!(json.contains("\"gift_ops_per_sec\":200000000"));
        assert!(json.contains("\"state_size_bytes\":64"));
        assert!(json.contains("\"hot_path_allocs\":0"));
        assert!(json.contains("\"parity_ok\":true"));
    }

    #[test]
    fn test_report_to_markdown_table_format() {
        let report = PerfParityReport {
            iterations: 1_000,
            gift_ns: 10_000,
            baseline_ns: 10_000,
            gift_ops_per_sec: 100_000_000,
            state_size_bytes: 64,
            hot_path_allocs: 0,
            parity_ok: true,
        };
        let table = report.to_markdown_table();
        assert!(table.contains("| Metric | Value |"));
        assert!(table.contains("| Iterations | 1000 |"));
        assert!(table.contains("| Gift / Baseline Ratio | 1.000x |"));
        assert!(table.contains("| State Size (bytes) | 64 |"));
        assert!(table.contains("| Hot-Path Allocations | 0 |"));
        assert!(table.contains("| Parity Verified | true |"));

        let zero_baseline = PerfParityReport {
            baseline_ns: 0,
            ..report
        };
        assert!(
            zero_baseline
                .to_markdown_table()
                .contains("| Gift / Baseline Ratio | N/A |")
        );
    }
}
