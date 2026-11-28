// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use gift_runtime_ledger::Xorshift64;
use gift_runtime_ledger::det_collections::{
    BoundedSet, DetIndexMap, DoubleBufferedRunner, StepDecision, StepScratch,
};
use gift_runtime_ledger::slice_ref::{ByteArena, SliceError};

#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    bal: DetIndexMap<u32, i64, 64>,
    frozen: BoundedSet<u32, 32>,
    seq: u64,
    total: i64,
}

impl State {
    fn new() -> Self {
        Self {
            bal: DetIndexMap::new(),
            frozen: BoundedSet::new(),
            seq: 0,
            total: 0,
        }
    }
    fn digest(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for (&k, &v) in self.bal.iter() {
            h = (h ^ u64::from(k)).wrapping_mul(0x100000001b3);
            h = (h ^ (v as u64)).wrapping_mul(0x100000001b3);
        }
        h ^ self.seq ^ (self.total as u64)
    }
}

fn run_seed(seed: u64) -> (State, u64) {
    let mut rng = Xorshift64::new(seed ^ 0x9E37_79B9_7F4A_7C15);
    let mut runner: DoubleBufferedRunner<State, u64, 4> =
        DoubleBufferedRunner::new(State::new(), State::new());
    for _ in 0..48 {
        let acct = (rng.next_range(24) as u32) + 1;
        let amt = (rng.next_range(200) as i64) + 1;
        let _ = runner.execute_step(
            &(acct, amt),
            |cur, &(a, d), scratch: &mut StepScratch<State, u64, 4>| {
                if cur.frozen.contains(&a) {
                    return StepDecision::Reject { err: 1u8 };
                }
                scratch.sync_from(cur);
                let prev = cur.bal.get(&a).copied().unwrap_or(0);
                if scratch.next_state.bal.try_insert(a, prev + d).is_err() {
                    return StepDecision::Reject { err: 2u8 };
                }
                scratch.next_state.total += d;
                scratch.next_state.seq += 1;
                let _ = scratch.try_emit(scratch.next_state.seq);
                StepDecision::Commit {
                    outbox_len: scratch.outbox_len(),
                }
            },
        );
    }
    let st = runner.state().clone();
    let d = st.digest();
    (st, d)
}

#[test]
fn gate66_1000_seed_dst_zero_divergence() {
    for seed in 0..1000u64 {
        let (s1, h1) = run_seed(seed);
        let (s2, h2) = run_seed(seed);
        assert_eq!(s1, s2, "state divergence on seed {seed}");
        assert_eq!(h1, h2, "digest divergence on seed {seed}");
        let sum: i64 = s1.bal.iter().map(|(_, &v)| v).sum();
        assert_eq!(sum, s1.total);
    }
}

#[test]
fn gate66_slice_ref_10000_zero_copy_bounds_safety() {
    let mut arena: ByteArena<256> = ByteArena::new(7);
    let h = arena
        .alloc_str("gift-v28-zero-copy-deterministic-window")
        .expect("alloc");
    for i in 0..10_000usize {
        let start = i % 16;
        let end = start + (i % 12) + 1;
        let sub = h.subslice(start, end).expect("in-bounds subslice");
        assert_eq!(arena.resolve_str(sub).expect("resolve").len(), end - start);
    }
    assert!(matches!(
        h.subslice(10, 999),
        Err(SliceError::SubsliceOutOfBounds { .. })
    ));
}
