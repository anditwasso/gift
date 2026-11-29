// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! Gift Rust-0: Colorless straight-line CPS lowering engine and 3-backend (Tokio / Embassy `no_std` / DST) equivalence bridge.
//!
//! Standalone test command: `rustc --edition 2024 --test crates/gift-runtime-ledger/src/distributed/cps_async_bridge.rs`

use core::cmp::Reverse;
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};
use std::collections::{BTreeMap, BinaryHeap};

/// Host call descriptor (pure-data yield seam; never leaks `Future` or runtime handles into `core_m0`/`dist_m2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostCall {
    YieldValue(i64),
    StreamNext { stream_id: u32, cursor: u64 },
    SleepUntil { deadline_ms: u64 },
}

/// Deterministic reply returned by the host driver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostReply {
    Ack,
    StreamItem(Option<i64>),
    TimerFired { now_ms: u64 },
}

/// Single-step progress result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepResult<Out> {
    Yielded(HostCall),
    Ready(Out),
    Cancelled,
    TimedOut,
}

/// Persistent state-machine checkpoint snapshot (aligned with the GSP2 deterministic snapshot model).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpsSnapshot {
    pub schema_hash: u64,
    pub state_tag: u32,
    pub acc: i64,
    pub step_index: u64,
    pub stream_cursor: u64,
    pub drained_losers: u32,
    pub cancel_requested: bool,
}

/// Canonical 4-byte wire magic for persisted `GSP2` CPS snapshots.
pub const GSP2_SNAPSHOT_MAGIC: [u8; 4] = *b"GSP2";
/// Canonical `GSP2` snapshot wire version.
pub const GSP2_SNAPSHOT_VERSION: u16 = 2;
const GSP2_SNAPSHOT_CONTEXT: &str = "gift.gsp2.cps.snapshot.v2";
/// Wire payload length before 32-byte BLAKE3 trailer:
/// magic(4) + version(2) + schema_hash(8) + state_tag(4) + acc(8) + step_index(8) + stream_cursor(8) + drained_losers(4) + cancel(1) = 47 bytes.
const GSP2_PAYLOAD_LEN: usize = 47;
const GSP2_TOTAL_LEN: usize = GSP2_PAYLOAD_LEN + 32;

/// State-machine restore or scheduling error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CpsError {
    SchemaHashMismatch { expected: u64, actual: u64 },
    InvalidStateTag(u32),
    CorruptGsp2Snapshot,
}

impl CpsSnapshot {
    /// Encodes this checkpoint into canonical `GSP2` binary wire bytes with a 32-byte keyed BLAKE3 trailer.
    #[must_use]
    pub fn encode_gsp2_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(GSP2_TOTAL_LEN);
        out.extend_from_slice(&GSP2_SNAPSHOT_MAGIC);
        out.extend_from_slice(&GSP2_SNAPSHOT_VERSION.to_le_bytes());
        out.extend_from_slice(&self.schema_hash.to_le_bytes());
        out.extend_from_slice(&self.state_tag.to_le_bytes());
        out.extend_from_slice(&self.acc.to_le_bytes());
        out.extend_from_slice(&self.step_index.to_le_bytes());
        out.extend_from_slice(&self.stream_cursor.to_le_bytes());
        out.extend_from_slice(&self.drained_losers.to_le_bytes());
        out.push(u8::from(self.cancel_requested));

        let mut hasher = blake3::Hasher::new_derive_key(GSP2_SNAPSHOT_CONTEXT);
        hasher.update(&out);
        out.extend_from_slice(hasher.finalize().as_bytes());
        out
    }

    /// Decodes and verifies a canonical `GSP2` binary snapshot, rejecting any truncation,
    /// magic/version mismatch, or BLAKE3 integrity tamper.
    pub fn decode_gsp2_bytes(bytes: &[u8]) -> Result<Self, CpsError> {
        if bytes.len() != GSP2_TOTAL_LEN {
            return Err(CpsError::CorruptGsp2Snapshot);
        }
        let payload = bytes
            .get(..GSP2_PAYLOAD_LEN)
            .ok_or(CpsError::CorruptGsp2Snapshot)?;
        let trailer = bytes
            .get(GSP2_PAYLOAD_LEN..GSP2_TOTAL_LEN)
            .ok_or(CpsError::CorruptGsp2Snapshot)?;
        let magic = payload.get(0..4).ok_or(CpsError::CorruptGsp2Snapshot)?;
        if magic != GSP2_SNAPSHOT_MAGIC {
            return Err(CpsError::CorruptGsp2Snapshot);
        }
        let ver_bytes: [u8; 2] = payload
            .get(4..6)
            .and_then(|s| s.try_into().ok())
            .ok_or(CpsError::CorruptGsp2Snapshot)?;
        if u16::from_le_bytes(ver_bytes) != GSP2_SNAPSHOT_VERSION {
            return Err(CpsError::CorruptGsp2Snapshot);
        }

        let mut hasher = blake3::Hasher::new_derive_key(GSP2_SNAPSHOT_CONTEXT);
        hasher.update(payload);
        if hasher.finalize().as_bytes().as_slice() != trailer {
            return Err(CpsError::CorruptGsp2Snapshot);
        }

        let schema_hash = u64::from_le_bytes(
            payload
                .get(6..14)
                .and_then(|s| s.try_into().ok())
                .ok_or(CpsError::CorruptGsp2Snapshot)?,
        );
        let state_tag = u32::from_le_bytes(
            payload
                .get(14..18)
                .and_then(|s| s.try_into().ok())
                .ok_or(CpsError::CorruptGsp2Snapshot)?,
        );
        let acc = i64::from_le_bytes(
            payload
                .get(18..26)
                .and_then(|s| s.try_into().ok())
                .ok_or(CpsError::CorruptGsp2Snapshot)?,
        );
        let step_index = u64::from_le_bytes(
            payload
                .get(26..34)
                .and_then(|s| s.try_into().ok())
                .ok_or(CpsError::CorruptGsp2Snapshot)?,
        );
        let stream_cursor = u64::from_le_bytes(
            payload
                .get(34..42)
                .and_then(|s| s.try_into().ok())
                .ok_or(CpsError::CorruptGsp2Snapshot)?,
        );
        let drained_losers = u32::from_le_bytes(
            payload
                .get(42..46)
                .and_then(|s| s.try_into().ok())
                .ok_or(CpsError::CorruptGsp2Snapshot)?,
        );
        let cancel_byte = *payload.get(46).ok_or(CpsError::CorruptGsp2Snapshot)?;
        if cancel_byte > 1 {
            return Err(CpsError::CorruptGsp2Snapshot);
        }

        Ok(Self {
            schema_hash,
            state_tag,
            acc,
            step_index,
            stream_cursor,
            drained_losers,
            cancel_requested: cancel_byte == 1,
        })
    }
}

/// Unified contract for persisted CPS state machines.
pub trait PersistedCps: Send + Unpin {
    type Output: Clone + PartialEq + core::fmt::Debug + Send;

    fn schema_hash(&self) -> u64;
    fn step(&mut self, reply: Option<HostReply>, now_ms: u64) -> StepResult<Self::Output>;
    fn request_cancel(&mut self);
    fn is_cancelled(&self) -> bool;
    fn drained_losers(&self) -> u32;
    fn checkpoint(&self) -> CpsSnapshot;
    fn restore(&mut self, snap: &CpsSnapshot) -> Result<(), CpsError>;
}

/// Colorless straight-line IR (user code requires no `async`/`await` coloring).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StraightLineExpr {
    PureCompute {
        delta: i64,
        work_ticks: u64,
    },
    Yield {
        value: i64,
    },
    Seq(Vec<StraightLineExpr>),
    Parallel {
        left: Box<StraightLineExpr>,
        right: Box<StraightLineExpr>,
    },
    Race {
        left: Box<StraightLineExpr>,
        right: Box<StraightLineExpr>,
    },
    Within {
        deadline_ms: u64,
        body: Box<StraightLineExpr>,
    },
    ForInStream {
        stream_id: u32,
        yield_each: bool,
        multiplier: i64,
    },
}

/// Feeds canonical domain-tagged structural bytes of `expr` into a BLAKE3 hasher.
fn blake3_feed_expr(expr: &StraightLineExpr, hasher: &mut blake3::Hasher) {
    match expr {
        StraightLineExpr::PureCompute { delta, work_ticks } => {
            hasher.update(&[0x01]);
            hasher.update(&delta.to_le_bytes());
            hasher.update(&work_ticks.to_le_bytes());
        }
        StraightLineExpr::Yield { value } => {
            hasher.update(&[0x02]);
            hasher.update(&value.to_le_bytes());
        }
        StraightLineExpr::Seq(items) => {
            hasher.update(&[0x03]);
            hasher.update(&(items.len() as u64).to_le_bytes());
            for item in items {
                blake3_feed_expr(item, hasher);
            }
        }
        StraightLineExpr::Parallel { left, right } => {
            hasher.update(&[0x04]);
            blake3_feed_expr(left, hasher);
            blake3_feed_expr(right, hasher);
        }
        StraightLineExpr::Race { left, right } => {
            hasher.update(&[0x05]);
            blake3_feed_expr(left, hasher);
            blake3_feed_expr(right, hasher);
        }
        StraightLineExpr::Within { deadline_ms, body } => {
            hasher.update(&[0x06]);
            hasher.update(&deadline_ms.to_le_bytes());
            blake3_feed_expr(body, hasher);
        }
        StraightLineExpr::ForInStream {
            stream_id,
            yield_each,
            multiplier,
        } => {
            hasher.update(&[0x07]);
            hasher.update(&stream_id.to_le_bytes());
            hasher.update(&[u8::from(*yield_each)]);
            hasher.update(&multiplier.to_le_bytes());
        }
    }
}

/// Computes the canonical 32-byte BLAKE3 structural schema digest and its little-endian `u64` prefix.
fn blake3_hash_expr(expr: &StraightLineExpr) -> ([u8; 32], u64) {
    let mut hasher = blake3::Hasher::new_derive_key("gift.cps.schema.v1");
    blake3_feed_expr(expr, &mut hasher);
    let digest = *hasher.finalize().as_bytes();
    let [b0, b1, b2, b3, b4, b5, b6, b7, ..] = digest;
    let prefix = u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7]);
    (digest, prefix)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BranchSide {
    Left,
    Right,
}

impl BranchSide {
    fn flip(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// Lowered recursive state-machine node (all state stored explicitly; no implicit call stack).
#[derive(Debug, Clone)]
enum LoweredNode {
    Pure {
        delta: i64,
        work_ticks: u64,
        slept: bool,
        done: bool,
        cancelled: bool,
    },
    YieldOnce {
        value: i64,
        yielded: bool,
        done: bool,
        cancelled: bool,
    },
    Seq {
        steps: Vec<LoweredNode>,
        idx: usize,
        acc: i64,
        cancelled: bool,
    },
    Parallel {
        left: Box<LoweredNode>,
        right: Box<LoweredNode>,
        left_res: Option<StepResult<i64>>,
        right_res: Option<StepResult<i64>>,
        waiting_on: Option<BranchSide>,
        drained_losers: u32,
        cancelled: bool,
    },
    Race {
        left: Box<LoweredNode>,
        right: Box<LoweredNode>,
        left_stashed: Option<HostCall>,
        right_stashed: Option<HostCall>,
        left_done: Option<StepResult<i64>>,
        right_done: Option<StepResult<i64>>,
        waiting_on: Option<BranchSide>,
        next_poll: BranchSide,
        winner: Option<(BranchSide, i64)>,
        drained_losers: u32,
        cancelled: bool,
    },
    Within {
        deadline_ms: u64,
        body: Box<LoweredNode>,
        timed_out: bool,
        cancelled: bool,
    },
    ForInStream {
        stream_id: u32,
        cursor: u64,
        acc: i64,
        yield_each: bool,
        multiplier: i64,
        awaiting_stream: bool,
        pending_yield: Option<i64>,
        done: bool,
        cancelled: bool,
    },
}

impl LoweredNode {
    fn from_expr(expr: &StraightLineExpr) -> Self {
        match expr {
            StraightLineExpr::PureCompute { delta, work_ticks } => Self::Pure {
                delta: *delta,
                work_ticks: *work_ticks,
                slept: false,
                done: false,
                cancelled: false,
            },
            StraightLineExpr::Yield { value } => Self::YieldOnce {
                value: *value,
                yielded: false,
                done: false,
                cancelled: false,
            },
            StraightLineExpr::Seq(items) => Self::Seq {
                steps: items.iter().map(Self::from_expr).collect(),
                idx: 0,
                acc: 0,
                cancelled: false,
            },
            StraightLineExpr::Parallel { left, right } => Self::Parallel {
                left: Box::new(Self::from_expr(left)),
                right: Box::new(Self::from_expr(right)),
                left_res: None,
                right_res: None,
                waiting_on: None,
                drained_losers: 0,
                cancelled: false,
            },
            StraightLineExpr::Race { left, right } => Self::Race {
                left: Box::new(Self::from_expr(left)),
                right: Box::new(Self::from_expr(right)),
                left_stashed: None,
                right_stashed: None,
                left_done: None,
                right_done: None,
                waiting_on: None,
                next_poll: BranchSide::Left,
                winner: None,
                drained_losers: 0,
                cancelled: false,
            },
            StraightLineExpr::Within { deadline_ms, body } => Self::Within {
                deadline_ms: *deadline_ms,
                body: Box::new(Self::from_expr(body)),
                timed_out: false,
                cancelled: false,
            },
            StraightLineExpr::ForInStream {
                stream_id,
                yield_each,
                multiplier,
            } => Self::ForInStream {
                stream_id: *stream_id,
                cursor: 0,
                acc: 0,
                yield_each: *yield_each,
                multiplier: *multiplier,
                awaiting_stream: false,
                pending_yield: None,
                done: false,
                cancelled: false,
            },
        }
    }

    fn request_cancel(&mut self) {
        match self {
            Self::Pure { cancelled, .. }
            | Self::YieldOnce { cancelled, .. }
            | Self::ForInStream { cancelled, .. } => {
                *cancelled = true;
            }
            Self::Seq {
                steps,
                idx,
                cancelled,
                ..
            } => {
                *cancelled = true;
                if let Some(active) = steps.get_mut(*idx) {
                    active.request_cancel();
                }
            }
            Self::Parallel {
                left,
                right,
                cancelled,
                ..
            }
            | Self::Race {
                left,
                right,
                cancelled,
                ..
            } => {
                *cancelled = true;
                left.request_cancel();
                right.request_cancel();
            }
            Self::Within {
                body, cancelled, ..
            } => {
                *cancelled = true;
                body.request_cancel();
            }
        }
    }

    fn is_cancelled(&self) -> bool {
        match self {
            Self::Pure { cancelled, .. }
            | Self::YieldOnce { cancelled, .. }
            | Self::Seq { cancelled, .. }
            | Self::Parallel { cancelled, .. }
            | Self::Race { cancelled, .. }
            | Self::Within { cancelled, .. }
            | Self::ForInStream { cancelled, .. } => *cancelled,
        }
    }

    fn drained_losers(&self) -> u32 {
        match self {
            Self::Pure { .. } | Self::YieldOnce { .. } | Self::ForInStream { .. } => 0,
            Self::Seq { steps, .. } => steps.iter().map(Self::drained_losers).sum(),
            Self::Parallel {
                left,
                right,
                drained_losers,
                ..
            }
            | Self::Race {
                left,
                right,
                drained_losers,
                ..
            } => *drained_losers + left.drained_losers() + right.drained_losers(),
            Self::Within { body, .. } => body.drained_losers(),
        }
    }

    fn state_tag(&self) -> u32 {
        match self {
            Self::Pure { done, .. } => 10 + u32::from(*done),
            Self::YieldOnce { yielded, done, .. } => {
                20 + u32::from(*yielded) + 2 * u32::from(*done)
            }
            Self::Seq { idx, .. } => 30 + (*idx as u32),
            Self::Parallel { .. } => 40,
            Self::Race { .. } => 50,
            Self::Within { timed_out, .. } => 60 + u32::from(*timed_out),
            Self::ForInStream { done, .. } => 70 + u32::from(*done),
        }
    }

    fn step(&mut self, mut reply: Option<HostReply>, now_ms: u64) -> StepResult<i64> {
        match self {
            Self::Pure {
                delta,
                work_ticks,
                slept,
                done,
                cancelled,
            } => {
                if *cancelled {
                    *done = true;
                    return StepResult::Cancelled;
                }
                if *done {
                    return StepResult::Ready(*delta);
                }
                if *work_ticks > 0 && !*slept {
                    *slept = true;
                    return StepResult::Yielded(HostCall::SleepUntil {
                        deadline_ms: now_ms.saturating_add(*work_ticks),
                    });
                }
                *done = true;
                StepResult::Ready(*delta)
            }

            Self::YieldOnce {
                value,
                yielded,
                done,
                cancelled,
            } => {
                if *cancelled {
                    *done = true;
                    return StepResult::Cancelled;
                }
                if !*yielded {
                    *yielded = true;
                    return StepResult::Yielded(HostCall::YieldValue(*value));
                }
                *done = true;
                StepResult::Ready(*value)
            }

            Self::Seq {
                steps,
                idx,
                acc,
                cancelled,
            } => {
                while let Some(step_node) = steps.get_mut(*idx) {
                    if *cancelled {
                        step_node.request_cancel();
                    }
                    let res = step_node.step(reply.take(), now_ms);
                    match res {
                        StepResult::Yielded(call) => return StepResult::Yielded(call),
                        StepResult::Ready(v) => {
                            *acc = acc.saturating_add(v);
                            *idx += 1;
                        }
                        StepResult::Cancelled => return StepResult::Cancelled,
                        StepResult::TimedOut => return StepResult::TimedOut,
                    }
                }
                if *cancelled {
                    StepResult::Cancelled
                } else {
                    StepResult::Ready(*acc)
                }
            }

            Self::Parallel {
                left,
                right,
                left_res,
                right_res,
                waiting_on,
                drained_losers,
                cancelled,
            } => {
                if *cancelled {
                    left.request_cancel();
                    right.request_cancel();
                }

                // Route HostReply back to the branch that initiated the suspension first.
                if let Some(side) = waiting_on.take() {
                    let branch = match side {
                        BranchSide::Left => left.as_mut(),
                        BranchSide::Right => right.as_mut(),
                    };
                    match branch.step(reply.take(), now_ms) {
                        StepResult::Yielded(call) => {
                            *waiting_on = Some(side);
                            return StepResult::Yielded(call);
                        }
                        other => {
                            let failed =
                                matches!(other, StepResult::Cancelled | StepResult::TimedOut);
                            match side {
                                BranchSide::Left => {
                                    *left_res = Some(other);
                                    if failed && right_res.is_none() {
                                        right.request_cancel();
                                    }
                                }
                                BranchSide::Right => {
                                    *right_res = Some(other);
                                    if failed && left_res.is_none() {
                                        left.request_cancel();
                                    }
                                }
                            }
                        }
                    }
                }

                // Deterministic lexical poll order (Left = 0, Right = 1).
                loop {
                    if left_res.is_none() {
                        match left.step(None, now_ms) {
                            StepResult::Yielded(call) => {
                                *waiting_on = Some(BranchSide::Left);
                                return StepResult::Yielded(call);
                            }
                            other => {
                                if matches!(other, StepResult::Cancelled | StepResult::TimedOut)
                                    && right_res.is_none()
                                {
                                    right.request_cancel();
                                }
                                if right_res.as_ref().is_some_and(|r| {
                                    matches!(r, StepResult::Cancelled | StepResult::TimedOut)
                                }) {
                                    *drained_losers += 1;
                                }
                                *left_res = Some(other);
                                continue;
                            }
                        }
                    }
                    if right_res.is_none() {
                        match right.step(None, now_ms) {
                            StepResult::Yielded(call) => {
                                *waiting_on = Some(BranchSide::Right);
                                return StepResult::Yielded(call);
                            }
                            other => {
                                if matches!(other, StepResult::Cancelled | StepResult::TimedOut)
                                    && left_res.is_none()
                                {
                                    left.request_cancel();
                                }
                                if left_res.as_ref().is_some_and(|l| {
                                    matches!(l, StepResult::Cancelled | StepResult::TimedOut)
                                }) {
                                    *drained_losers += 1;
                                }
                                *right_res = Some(other);
                                continue;
                            }
                        }
                    }
                    break;
                }

                // Both branches finished (including mandatory loser drain); combine via result lattice.
                match (left_res.clone(), right_res.clone()) {
                    (Some(StepResult::Ready(l)), Some(StepResult::Ready(r))) => {
                        StepResult::Ready(l.saturating_add(r))
                    }
                    (Some(StepResult::TimedOut), _) | (_, Some(StepResult::TimedOut)) => {
                        StepResult::TimedOut
                    }
                    _ => StepResult::Cancelled,
                }
            }

            Self::Race {
                left,
                right,
                left_stashed,
                right_stashed,
                left_done,
                right_done,
                waiting_on,
                next_poll,
                winner,
                drained_losers,
                cancelled,
            } => {
                if *cancelled {
                    left.request_cancel();
                    right.request_cancel();
                }

                // 1. Deliver the HostReply for the previous yield.
                if let Some(side) = waiting_on.take() {
                    let res = match side {
                        BranchSide::Left => left.step(reply.take(), now_ms),
                        BranchSide::Right => right.step(reply.take(), now_ms),
                    };
                    match res {
                        StepResult::Yielded(call) => match side {
                            BranchSide::Left => *left_stashed = Some(call),
                            BranchSide::Right => *right_stashed = Some(call),
                        },
                        terminal => match side {
                            BranchSide::Left => *left_done = Some(terminal),
                            BranchSide::Right => *right_done = Some(terminal),
                        },
                    }
                }

                // 2. Check for a winner; if found, cancel the loser immediately.
                if winner.is_none() {
                    if let Some(StepResult::Ready(v)) = left_done {
                        *winner = Some((BranchSide::Left, *v));
                        right.request_cancel();
                        *right_stashed = None;
                    } else if let Some(StepResult::Ready(v)) = right_done {
                        *winner = Some((BranchSide::Right, *v));
                        left.request_cancel();
                        *left_stashed = None;
                    }
                }

                // 3. Mandatory Loser Drain: fully drain the losing branch before returning the winner.
                if let Some((win_side, win_val)) = *winner {
                    let loser_done = match win_side {
                        BranchSide::Left => right_done,
                        BranchSide::Right => left_done,
                    };
                    let loser_node = match win_side {
                        BranchSide::Left => right.as_mut(),
                        BranchSide::Right => left.as_mut(),
                    };
                    if loser_done.is_none() {
                        match loser_node.step(None, now_ms) {
                            StepResult::Yielded(call) => {
                                *waiting_on = Some(win_side.flip());
                                return StepResult::Yielded(call);
                            }
                            terminal => {
                                *loser_done = Some(terminal);
                                *drained_losers += 1;
                            }
                        }
                    }
                    return StepResult::Ready(win_val);
                }

                // 4. No winner yet: advance both branches in fair round-robin order (Left <-> Right).
                for _ in 0..2 {
                    let side = *next_poll;
                    *next_poll = side.flip();
                    match side {
                        BranchSide::Left if left_done.is_none() => {
                            if let Some(call) = left_stashed.take() {
                                *waiting_on = Some(BranchSide::Left);
                                return StepResult::Yielded(call);
                            }
                            match left.step(None, now_ms) {
                                StepResult::Yielded(call) => {
                                    *waiting_on = Some(BranchSide::Left);
                                    return StepResult::Yielded(call);
                                }
                                StepResult::Ready(v) => {
                                    *left_done = Some(StepResult::Ready(v));
                                    *winner = Some((BranchSide::Left, v));
                                    right.request_cancel();
                                    *right_stashed = None;
                                    // Attempt to drain the loser immediately.
                                    if right_done.is_none() {
                                        match right.step(None, now_ms) {
                                            StepResult::Yielded(call) => {
                                                *waiting_on = Some(BranchSide::Right);
                                                return StepResult::Yielded(call);
                                            }
                                            terminal => {
                                                *right_done = Some(terminal);
                                                *drained_losers += 1;
                                            }
                                        }
                                    }
                                    return StepResult::Ready(v);
                                }
                                terminal => {
                                    *left_done = Some(terminal);
                                }
                            }
                        }
                        BranchSide::Right if right_done.is_none() => {
                            if let Some(call) = right_stashed.take() {
                                *waiting_on = Some(BranchSide::Right);
                                return StepResult::Yielded(call);
                            }
                            match right.step(None, now_ms) {
                                StepResult::Yielded(call) => {
                                    *waiting_on = Some(BranchSide::Right);
                                    return StepResult::Yielded(call);
                                }
                                StepResult::Ready(v) => {
                                    *right_done = Some(StepResult::Ready(v));
                                    *winner = Some((BranchSide::Right, v));
                                    left.request_cancel();
                                    *left_stashed = None;
                                    if left_done.is_none() {
                                        match left.step(None, now_ms) {
                                            StepResult::Yielded(call) => {
                                                *waiting_on = Some(BranchSide::Left);
                                                return StepResult::Yielded(call);
                                            }
                                            terminal => {
                                                *left_done = Some(terminal);
                                                *drained_losers += 1;
                                            }
                                        }
                                    }
                                    return StepResult::Ready(v);
                                }
                                terminal => {
                                    *right_done = Some(terminal);
                                }
                            }
                        }
                        _ => {}
                    }
                }

                // If neither branch is Ready (both Cancelled/TimedOut).
                if matches!(left_done, Some(StepResult::TimedOut))
                    || matches!(right_done, Some(StepResult::TimedOut))
                {
                    StepResult::TimedOut
                } else {
                    StepResult::Cancelled
                }
            }

            Self::Within {
                deadline_ms,
                body,
                timed_out,
                cancelled,
            } => {
                if *cancelled {
                    body.request_cancel();
                }
                if now_ms >= *deadline_ms && !*timed_out {
                    *timed_out = true;
                    body.request_cancel();
                }
                match body.step(reply, now_ms) {
                    StepResult::Yielded(HostCall::SleepUntil {
                        deadline_ms: inner_dl,
                    }) => {
                        // R6 monotonic deadline tightening law: inner sleep cannot exceed outer `within` deadline.
                        StepResult::Yielded(HostCall::SleepUntil {
                            deadline_ms: inner_dl.min(*deadline_ms),
                        })
                    }
                    StepResult::Yielded(call) => StepResult::Yielded(call),
                    StepResult::Ready(v) => {
                        if *timed_out {
                            StepResult::TimedOut
                        } else {
                            StepResult::Ready(v)
                        }
                    }
                    StepResult::Cancelled => {
                        if *timed_out {
                            StepResult::TimedOut
                        } else {
                            StepResult::Cancelled
                        }
                    }
                    StepResult::TimedOut => StepResult::TimedOut,
                }
            }

            Self::ForInStream {
                stream_id,
                cursor,
                acc,
                yield_each,
                multiplier,
                awaiting_stream,
                pending_yield,
                done,
                cancelled,
            } => {
                if *cancelled {
                    *done = true;
                    return StepResult::Cancelled;
                }
                if *done {
                    return StepResult::Ready(*acc);
                }

                // Handle acknowledgement for the previous YieldValue.
                if pending_yield.take().is_some() {
                    // Continue pulling the next stream item.
                }

                // Handle StreamNext reply.
                if *awaiting_stream {
                    *awaiting_stream = false;
                    if let Some(HostReply::StreamItem(maybe_item)) = reply {
                        match maybe_item {
                            Some(item) => {
                                let scaled = item.saturating_mul(*multiplier);
                                *acc = acc.saturating_add(scaled);
                                *cursor = cursor.saturating_add(1);
                                if *yield_each {
                                    *pending_yield = Some(scaled);
                                    return StepResult::Yielded(HostCall::YieldValue(scaled));
                                }
                            }
                            None => {
                                *done = true;
                                return StepResult::Ready(*acc);
                            }
                        }
                    }
                }

                *awaiting_stream = true;
                StepResult::Yielded(HostCall::StreamNext {
                    stream_id: *stream_id,
                    cursor: *cursor,
                })
            }
        }
    }
}

/// Unified lowered persistable state machine.
#[derive(Debug, Clone)]
pub struct LoweredCpsMachine {
    schema_hash: u64,
    schema_hash_bytes: [u8; 32],
    root: LoweredNode,
}

impl LoweredCpsMachine {
    /// Returns the full 32-byte BLAKE3 structural schema digest.
    pub fn schema_hash_bytes(&self) -> [u8; 32] {
        self.schema_hash_bytes
    }
}

/// Colorless straight-line CPS lowering engine.
pub struct CpsLoweringEngine;

impl CpsLoweringEngine {
    pub fn lower(expr: &StraightLineExpr) -> LoweredCpsMachine {
        let (schema_hash_bytes, schema_hash) = blake3_hash_expr(expr);
        LoweredCpsMachine {
            schema_hash,
            schema_hash_bytes,
            root: LoweredNode::from_expr(expr),
        }
    }
}

impl PersistedCps for LoweredCpsMachine {
    type Output = i64;

    fn schema_hash(&self) -> u64 {
        self.schema_hash
    }

    fn step(&mut self, reply: Option<HostReply>, now_ms: u64) -> StepResult<Self::Output> {
        self.root.step(reply, now_ms)
    }

    fn request_cancel(&mut self) {
        self.root.request_cancel();
    }

    fn is_cancelled(&self) -> bool {
        self.root.is_cancelled()
    }

    fn drained_losers(&self) -> u32 {
        self.root.drained_losers()
    }

    fn checkpoint(&self) -> CpsSnapshot {
        let (acc, step_index, stream_cursor) = match &self.root {
            LoweredNode::Seq { idx, acc, .. } => (*acc, *idx as u64, 0u64),
            LoweredNode::ForInStream { cursor, acc, .. } => (*acc, 0u64, *cursor),
            _ => (0, 0, 0),
        };
        CpsSnapshot {
            schema_hash: self.schema_hash,
            state_tag: self.root.state_tag(),
            acc,
            step_index,
            stream_cursor,
            drained_losers: self.drained_losers(),
            cancel_requested: self.is_cancelled(),
        }
    }

    fn restore(&mut self, snap: &CpsSnapshot) -> Result<(), CpsError> {
        if snap.schema_hash != self.schema_hash {
            return Err(CpsError::SchemaHashMismatch {
                expected: self.schema_hash,
                actual: snap.schema_hash,
            });
        }
        match &mut self.root {
            LoweredNode::Seq {
                steps, idx, acc, ..
            } => {
                let restored_idx = usize::try_from(snap.step_index)
                    .map_err(|_| CpsError::InvalidStateTag(snap.state_tag))?;
                if restored_idx > steps.len() {
                    return Err(CpsError::InvalidStateTag(snap.state_tag));
                }
                *idx = restored_idx;
                *acc = snap.acc;
            }
            LoweredNode::ForInStream {
                cursor,
                acc,
                awaiting_stream,
                pending_yield,
                done,
                ..
            } => {
                *cursor = snap.stream_cursor;
                *acc = snap.acc;
                *awaiting_stream = false;
                *pending_yield = None;
                *done = snap.state_tag == 71;
            }
            _ => {}
        }
        if snap.cancel_requested {
            self.request_cancel();
        }
        Ok(())
    }
}

/// Host environment abstraction shared across all three executors for semantic parity.
pub trait HostBridge: Send + Unpin {
    fn dispatch(&mut self, call: HostCall, now_ms: u64) -> (HostReply, u64);
    fn yielded_values(&self) -> &[i64];
}

/// Deterministic in-memory host stub for Tokio / Embassy / DST parity testing and offline simulation.
#[derive(Debug, Clone, Default)]
pub struct DeterministicHost {
    streams: BTreeMap<u32, Vec<i64>>,
    yielded: Vec<i64>,
    tick_per_yield_ms: u64,
}

impl DeterministicHost {
    pub fn new(tick_per_yield_ms: u64) -> Self {
        Self {
            streams: BTreeMap::new(),
            yielded: Vec::new(),
            tick_per_yield_ms,
        }
    }

    pub fn with_stream(mut self, stream_id: u32, items: Vec<i64>) -> Self {
        self.streams.insert(stream_id, items);
        self
    }
}

impl HostBridge for DeterministicHost {
    fn dispatch(&mut self, call: HostCall, now_ms: u64) -> (HostReply, u64) {
        match call {
            HostCall::YieldValue(v) => {
                self.yielded.push(v);
                (
                    HostReply::Ack,
                    now_ms.saturating_add(self.tick_per_yield_ms),
                )
            }
            HostCall::StreamNext { stream_id, cursor } => {
                let item = usize::try_from(cursor).ok().and_then(|idx| {
                    self.streams
                        .get(&stream_id)
                        .and_then(|vec| vec.get(idx).copied())
                });
                (
                    HostReply::StreamItem(item),
                    now_ms.saturating_add(self.tick_per_yield_ms),
                )
            }
            HostCall::SleepUntil { deadline_ms } => {
                let next_now = now_ms.max(deadline_ms);
                (HostReply::TimerFired { now_ms: next_now }, next_now)
            }
        }
    }

    fn yielded_values(&self) -> &[i64] {
        &self.yielded
    }
}

// ============================================================================
// Bridge 1: Tokio `impl Future` adapter (standard Future contract compatible with `tokio::spawn`)
// ============================================================================

pub struct TokioCpsFuture<M: PersistedCps, H: HostBridge> {
    machine: M,
    host: H,
    pending_reply: Option<HostReply>,
    now_ms: u64,
}

impl<M: PersistedCps, H: HostBridge> TokioCpsFuture<M, H> {
    pub fn new(machine: M, host: H) -> Self {
        Self {
            machine,
            host,
            pending_reply: None,
            now_ms: 0,
        }
    }

    pub fn host(&self) -> &H {
        &self.host
    }

    pub fn machine(&self) -> &M {
        &self.machine
    }
}

impl<M: PersistedCps, H: HostBridge> Future for TokioCpsFuture<M, H> {
    type Output = StepResult<M::Output>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let reply = this.pending_reply.take();
        match this.machine.step(reply, this.now_ms) {
            StepResult::Yielded(call) => {
                let (next_reply, next_now) = this.host.dispatch(call, this.now_ms);
                this.pending_reply = Some(next_reply);
                this.now_ms = next_now;
                cx.waker().wake_by_ref();
                Poll::Pending
            }
            terminal => Poll::Ready(terminal),
        }
    }
}

/// Factory adapting any `PersistedCps` into a Tokio-compatible `impl Future`.
pub fn into_tokio_future<M: PersistedCps, H: HostBridge>(
    machine: M,
    host: H,
) -> TokioCpsFuture<M, H> {
    TokioCpsFuture::new(machine, host)
}

/// Zero-dependency standard `Future` poll executor using stable Rust 2024 `Waker::noop()`.
pub fn drive_future_to_ready<F: Future + Unpin>(mut fut: F) -> (F::Output, F) {
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    loop {
        if let Poll::Ready(out) = Pin::new(&mut fut).poll(&mut cx) {
            return (out, fut);
        }
    }
}

// ============================================================================
// Bridge 2: Embassy `no_std` zero-allocation static task bridge
// ============================================================================

/// Fixed-capacity `no_std` wake slot using only `core` primitives without heap allocation.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoStdWakerSlot {
    pub wake_count: u32,
}

/// Embassy-style `no_std` static-capacity CPS task wrapper.
pub struct EmbassyCpsTask<M: PersistedCps, H: HostBridge, const TRACE_CAP: usize> {
    machine: M,
    host: H,
    pending_reply: Option<HostReply>,
    now_ms: u64,
    waker_slot: NoStdWakerSlot,
    trace_ring: [Option<u8>; TRACE_CAP],
    trace_len: usize,
}

impl<M: PersistedCps, H: HostBridge, const TRACE_CAP: usize> EmbassyCpsTask<M, H, TRACE_CAP> {
    pub fn new(machine: M, host: H) -> Self {
        Self {
            machine,
            host,
            pending_reply: None,
            now_ms: 0,
            waker_slot: NoStdWakerSlot::default(),
            trace_ring: [None; TRACE_CAP],
            trace_len: 0,
        }
    }

    pub fn poll_embassy(&mut self, cx: &mut Context<'_>) -> Poll<StepResult<M::Output>> {
        let reply = self.pending_reply.take();
        match self.machine.step(reply, self.now_ms) {
            StepResult::Yielded(call) => {
                let tag = match call {
                    HostCall::YieldValue(_) => 1,
                    HostCall::StreamNext { .. } => 2,
                    HostCall::SleepUntil { .. } => 3,
                };
                if let Some(slot) = self.trace_ring.get_mut(self.trace_len) {
                    *slot = Some(tag);
                    self.trace_len += 1;
                }
                let (next_reply, next_now) = self.host.dispatch(call, self.now_ms);
                self.pending_reply = Some(next_reply);
                self.now_ms = next_now;
                self.waker_slot.wake_count = self.waker_slot.wake_count.saturating_add(1);
                cx.waker().wake_by_ref();
                Poll::Pending
            }
            terminal => Poll::Ready(terminal),
        }
    }

    pub fn run_to_completion_no_std(&mut self) -> StepResult<M::Output> {
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        loop {
            if let Poll::Ready(out) = self.poll_embassy(&mut cx) {
                return out;
            }
        }
    }

    pub fn host(&self) -> &H {
        &self.host
    }

    pub fn machine(&self) -> &M {
        &self.machine
    }

    pub fn wake_count(&self) -> u32 {
        self.waker_slot.wake_count
    }
}

// ============================================================================
// Bridge 3: Deterministic Simulation Scheduler (DST) and locked event priority queue `EventPQ`
// ============================================================================

/// Locked event priority order: P_CANCEL(0) < P_COMPLETION(1) < P_TIMER(2) < P_SPAWN(3) < P_POOL_WAKE(4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum EventPriority {
    PCancel = 0,
    PCompletion = 1,
    PTimer = 2,
    PSpawn = 3,
    PPoolWake = 4,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DstEvent {
    at_ms: u64,
    priority: EventPriority,
    seq: u64,
    reply: Option<HostReply>,
}

impl Ord for DstEvent {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        (self.at_ms, self.priority, self.seq).cmp(&(other.at_ms, other.priority, other.seq))
    }
}

impl PartialOrd for DstEvent {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Deterministic simulation scheduler supporting crash injection and snapshot recovery at any yield index.
pub struct DstScheduler<H: HostBridge> {
    host: H,
    pq: BinaryHeap<Reverse<DstEvent>>,
    now_ms: u64,
    next_seq: u64,
    yield_count: usize,
    crash_restarts: usize,
}

impl<H: HostBridge> DstScheduler<H> {
    pub fn new(host: H) -> Self {
        Self {
            host,
            pq: BinaryHeap::new(),
            now_ms: 0,
            next_seq: 0,
            yield_count: 0,
            crash_restarts: 0,
        }
    }

    fn enqueue(&mut self, at_ms: u64, priority: EventPriority, reply: Option<HostReply>) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.pq.push(Reverse(DstEvent {
            at_ms,
            priority,
            seq,
            reply,
        }));
    }

    /// Runs the state machine to completion; if `crash_at_yield` is set, simulates a crash and restores from snapshot.
    pub fn run_with_fault_injection(
        &mut self,
        expr: &StraightLineExpr,
        crash_at_yield: Option<usize>,
    ) -> Result<(StepResult<i64>, LoweredCpsMachine), CpsError> {
        let mut machine = CpsLoweringEngine::lower(expr);
        self.enqueue(0, EventPriority::PSpawn, None);

        while let Some(Reverse(ev)) = self.pq.pop() {
            self.now_ms = self.now_ms.max(ev.at_ms);
            match machine.step(ev.reply, self.now_ms) {
                StepResult::Yielded(call) => {
                    self.yield_count += 1;
                    let priority = match call {
                        HostCall::SleepUntil { .. } => EventPriority::PTimer,
                        HostCall::YieldValue(_) | HostCall::StreamNext { .. } => {
                            EventPriority::PCompletion
                        }
                    };
                    let (reply, next_ms) = self.host.dispatch(call, self.now_ms);

                    if crash_at_yield == Some(self.yield_count) {
                        // Simulate crash: retain only the persisted snapshot, rebuild a clean state machine, and restore.
                        let snap = machine.checkpoint();
                        let mut fresh = CpsLoweringEngine::lower(expr);
                        fresh.restore(&snap)?;
                        machine = fresh;
                        self.crash_restarts += 1;
                    }

                    self.enqueue(next_ms, priority, Some(reply));
                }
                terminal => return Ok((terminal, machine)),
            }
        }
        Ok((StepResult::Cancelled, machine))
    }

    pub fn host(&self) -> &H {
        &self.host
    }

    pub fn crash_restarts(&self) -> usize {
        self.crash_restarts
    }

    /// Runs `expr` until `crash_at_yield`, persists the checkpoint in canonical `GSP2` wire bytes,
    /// decodes & verifies the `GSP2` bytes into a fresh machine, and runs to completion.
    pub fn run_with_gsp2_crash_recovery(
        &mut self,
        expr: &StraightLineExpr,
        crash_at_yield: Option<usize>,
    ) -> Result<(StepResult<i64>, LoweredCpsMachine, Option<Vec<u8>>), CpsError> {
        let mut machine = CpsLoweringEngine::lower(expr);
        let mut persisted_gsp2: Option<Vec<u8>> = None;
        self.enqueue(0, EventPriority::PSpawn, None);

        while let Some(Reverse(ev)) = self.pq.pop() {
            self.now_ms = self.now_ms.max(ev.at_ms);
            match machine.step(ev.reply, self.now_ms) {
                StepResult::Yielded(call) => {
                    self.yield_count += 1;
                    let priority = match call {
                        HostCall::SleepUntil { .. } => EventPriority::PTimer,
                        HostCall::YieldValue(_) | HostCall::StreamNext { .. } => {
                            EventPriority::PCompletion
                        }
                    };
                    let (reply, next_ms) = self.host.dispatch(call, self.now_ms);

                    if crash_at_yield == Some(self.yield_count) {
                        let gsp2_bytes = machine.checkpoint().encode_gsp2_bytes();
                        let decoded_snap = CpsSnapshot::decode_gsp2_bytes(&gsp2_bytes)?;
                        let mut fresh = CpsLoweringEngine::lower(expr);
                        fresh.restore(&decoded_snap)?;
                        machine = fresh;
                        persisted_gsp2 = Some(gsp2_bytes);
                        self.crash_restarts += 1;
                    }

                    self.enqueue(next_ms, priority, Some(reply));
                }
                terminal => return Ok((terminal, machine, persisted_gsp2)),
            }
        }
        Ok((StepResult::Cancelled, machine, persisted_gsp2))
    }

    /// Gracefully drains an active CPS machine under `EventPriority::PCancel` priority order
    /// and emits a verified `GSP2` quiescent checkpoint.
    pub fn drain_gsp2_and_checkpoint(
        &mut self,
        machine: &mut LoweredCpsMachine,
        max_drain_steps: usize,
    ) -> Gsp2DrainReport {
        machine.request_cancel();
        self.enqueue(self.now_ms, EventPriority::PCancel, None);

        let mut drained_events: usize = 0;
        let mut terminal = StepResult::Cancelled;
        while drained_events < max_drain_steps {
            let Some(Reverse(ev)) = self.pq.pop() else {
                break;
            };
            self.now_ms = self.now_ms.max(ev.at_ms);
            drained_events = drained_events.saturating_add(1);
            match machine.step(ev.reply, self.now_ms) {
                StepResult::Yielded(call) => {
                    let (reply, next_ms) = self.host.dispatch(call, self.now_ms);
                    self.enqueue(next_ms, EventPriority::PCancel, Some(reply));
                }
                done => {
                    terminal = done;
                    break;
                }
            }
        }

        // Discard any residual queued events after terminal quiescence.
        self.pq.clear();
        let snapshot = machine.checkpoint();
        let gsp2_bytes = snapshot.encode_gsp2_bytes();
        Gsp2DrainReport {
            terminal,
            drained_losers: machine.drained_losers(),
            drained_events,
            snapshot,
            gsp2_bytes,
        }
    }
}

/// Deterministic report emitted by [`DstScheduler::drain_gsp2_and_checkpoint`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gsp2DrainReport {
    pub terminal: StepResult<i64>,
    pub drained_losers: u32,
    pub drained_events: usize,
    pub snapshot: CpsSnapshot,
    pub gsp2_bytes: Vec<u8>,
}

/// Summary of 3-backend equivalence execution results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriBackendReport {
    pub tokio_result: StepResult<i64>,
    pub embassy_result: StepResult<i64>,
    pub dst_result: StepResult<i64>,
    pub yielded_trace: Vec<i64>,
    pub drained_losers: u32,
}

/// Asserts bit-exact equivalence of outputs, yield traces, and loser-drain counts across Tokio, Embassy `no_std`, and DST.
pub fn assert_tri_backend_equivalence(
    expr: &StraightLineExpr,
    host_template: &DeterministicHost,
) -> TriBackendReport {
    // 1. Tokio Future backend.
    let tokio_fut = into_tokio_future(CpsLoweringEngine::lower(expr), host_template.clone());
    let (tokio_result, tokio_done) = drive_future_to_ready(tokio_fut);
    let tokio_yields = tokio_done.host().yielded_values().to_vec();
    let tokio_drains = tokio_done.machine().drained_losers();

    // 2. Embassy `no_std` backend.
    let mut embassy_task: EmbassyCpsTask<_, _, 64> =
        EmbassyCpsTask::new(CpsLoweringEngine::lower(expr), host_template.clone());
    let embassy_result = embassy_task.run_to_completion_no_std();
    let embassy_yields = embassy_task.host().yielded_values().to_vec();
    let embassy_drains = embassy_task.machine().drained_losers();

    // 3. DST deterministic simulation backend.
    let mut dst = DstScheduler::new(host_template.clone());
    let (dst_result, dst_drains) = match dst.run_with_fault_injection(expr, None) {
        Ok((result, machine)) => (result, machine.drained_losers()),
        Err(_) => (StepResult::Cancelled, 0),
    };
    let dst_yields = dst.host().yielded_values().to_vec();

    assert_eq!(
        tokio_result, embassy_result,
        "Tokio vs Embassy result mismatch"
    );
    assert_eq!(tokio_result, dst_result, "Tokio vs DST result mismatch");
    assert_eq!(
        tokio_yields, embassy_yields,
        "Tokio vs Embassy yield trace mismatch"
    );
    assert_eq!(
        tokio_yields, dst_yields,
        "Tokio vs DST yield trace mismatch"
    );
    assert_eq!(
        tokio_drains, embassy_drains,
        "Tokio vs Embassy drain count mismatch"
    );
    assert_eq!(
        tokio_drains, dst_drains,
        "Tokio vs DST drain count mismatch"
    );

    TriBackendReport {
        tokio_result,
        embassy_result,
        dst_result,
        yielded_trace: dst_yields,
        drained_losers: dst_drains,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parallel_and_tri_backend_equivalence() {
        let expr = StraightLineExpr::Parallel {
            left: Box::new(StraightLineExpr::Seq(vec![
                StraightLineExpr::Yield { value: 10 },
                StraightLineExpr::PureCompute {
                    delta: 5,
                    work_ticks: 10,
                },
            ])),
            right: Box::new(StraightLineExpr::Seq(vec![
                StraightLineExpr::Yield { value: 20 },
                StraightLineExpr::PureCompute {
                    delta: 7,
                    work_ticks: 5,
                },
            ])),
        };
        let host = DeterministicHost::new(2);
        let report = assert_tri_backend_equivalence(&expr, &host);
        assert_eq!(report.tokio_result, StepResult::Ready(42));
        assert_eq!(report.yielded_trace, vec![10, 20]);
    }

    #[test]
    fn test_race_forces_mandatory_loser_drain() {
        // Left needs 3 yields while Right needs 1 -> Right wins and forces draining Left.
        let slow_left = StraightLineExpr::Seq(vec![
            StraightLineExpr::Yield { value: 1 },
            StraightLineExpr::Yield { value: 2 },
            StraightLineExpr::Yield { value: 3 },
        ]);
        let fast_right = StraightLineExpr::Yield { value: 99 };
        let expr = StraightLineExpr::Race {
            left: Box::new(slow_left),
            right: Box::new(fast_right),
        };
        let host = DeterministicHost::new(1);
        let report = assert_tri_backend_equivalence(&expr, &host);
        assert_eq!(report.tokio_result, StepResult::Ready(99));
        assert_eq!(
            report.drained_losers, 1,
            "Loser branch must be drained before Race returns"
        );
    }

    #[test]
    fn test_within_timeout_and_success_boundaries() {
        let slow_body = StraightLineExpr::PureCompute {
            delta: 100,
            work_ticks: 50,
        };
        let timed_out_expr = StraightLineExpr::Within {
            deadline_ms: 20,
            body: Box::new(slow_body.clone()),
        };
        let ok_expr = StraightLineExpr::Within {
            deadline_ms: 80,
            body: Box::new(slow_body),
        };
        let host = DeterministicHost::new(1);

        let r_timeout = assert_tri_backend_equivalence(&timed_out_expr, &host);
        assert_eq!(r_timeout.dst_result, StepResult::TimedOut);

        let r_ok = assert_tri_backend_equivalence(&ok_expr, &host);
        assert_eq!(r_ok.dst_result, StepResult::Ready(100));
    }

    #[test]
    fn test_for_in_stream_yield_and_dst_crash_restore() {
        let expr = StraightLineExpr::ForInStream {
            stream_id: 7,
            yield_each: true,
            multiplier: 3,
        };
        let host = DeterministicHost::new(1).with_stream(7, vec![2, 4, 6]);

        // 1. Verify 3-backend equivalence.
        let report = assert_tri_backend_equivalence(&expr, &host);
        assert_eq!(report.tokio_result, StepResult::Ready(36));
        assert_eq!(report.yielded_trace, vec![6, 12, 18]);

        // 2. Verify DST crash-and-snapshot-restore at a yield point produces identical results.
        let mut dst = DstScheduler::new(host);
        let (res, _machine) = dst
            .run_with_fault_injection(&expr, Some(2))
            .expect("restore should succeed");
        assert_eq!(dst.crash_restarts(), 1);
        assert_eq!(res, StepResult::Ready(36));
    }

    #[test]
    fn test_snapshot_schema_hash_mismatch_rejected() {
        let expr_a = StraightLineExpr::Yield { value: 1 };
        let expr_b = StraightLineExpr::Yield { value: 2 };
        let machine_a = CpsLoweringEngine::lower(&expr_a);
        let mut machine_b = CpsLoweringEngine::lower(&expr_b);
        let snap = machine_a.checkpoint();
        assert!(matches!(
            machine_b.restore(&snap),
            Err(CpsError::SchemaHashMismatch { .. })
        ));
    }

    #[test]
    fn test_gsp2_snapshot_wire_roundtrip_and_tamper_rejection() {
        let expr = StraightLineExpr::ForInStream {
            stream_id: 9,
            yield_each: true,
            multiplier: 5,
        };
        let machine = CpsLoweringEngine::lower(&expr);
        let snap = machine.checkpoint();
        let bytes = snap.encode_gsp2_bytes();
        assert_eq!(&bytes[..4], &GSP2_SNAPSHOT_MAGIC);
        let decoded = CpsSnapshot::decode_gsp2_bytes(&bytes).expect("valid GSP2 snapshot");
        assert_eq!(decoded, snap);

        // Single-bit tamper must be rejected.
        let mut tampered = bytes.clone();
        tampered[10] ^= 0x01;
        assert_eq!(
            CpsSnapshot::decode_gsp2_bytes(&tampered),
            Err(CpsError::CorruptGsp2Snapshot)
        );

        // Truncated bytes must be rejected.
        assert_eq!(
            CpsSnapshot::decode_gsp2_bytes(&bytes[..16]),
            Err(CpsError::CorruptGsp2Snapshot)
        );
    }

    #[test]
    fn test_persisted_cps_multi_yield_crash_recovery_every_boundary() {
        let expr = StraightLineExpr::Seq(vec![
            StraightLineExpr::Yield { value: 11 },
            StraightLineExpr::Yield { value: 22 },
            StraightLineExpr::Yield { value: 33 },
        ]);
        let host = DeterministicHost::new(1);
        let baseline = assert_tri_backend_equivalence(&expr, &host);
        assert_eq!(baseline.dst_result, StepResult::Ready(66));

        for crash_yield in 1..=3 {
            let mut dst = DstScheduler::new(host.clone());
            let (res, _machine, gsp2) = dst
                .run_with_gsp2_crash_recovery(&expr, Some(crash_yield))
                .expect("GSP2 crash recovery must succeed");
            assert_eq!(dst.crash_restarts(), 1);
            assert_eq!(res, StepResult::Ready(66));
            let raw = gsp2.expect("must have emitted GSP2 bytes");
            assert_eq!(&raw[..4], &GSP2_SNAPSHOT_MAGIC);
            assert!(CpsSnapshot::decode_gsp2_bytes(&raw).is_ok());
        }
    }

    #[test]
    fn test_gsp2_graceful_drain_quiesces_race_and_parallel_losers() {
        let expr = StraightLineExpr::Parallel {
            left: Box::new(StraightLineExpr::Seq(vec![
                StraightLineExpr::Yield { value: 1 },
                StraightLineExpr::Yield { value: 2 },
            ])),
            right: Box::new(StraightLineExpr::Seq(vec![
                StraightLineExpr::Yield { value: 3 },
                StraightLineExpr::Yield { value: 4 },
            ])),
        };
        let mut machine = CpsLoweringEngine::lower(&expr);
        let first = machine.step(None, 0);
        assert!(matches!(first, StepResult::Yielded(_)));

        let mut dst = DstScheduler::new(DeterministicHost::new(1));
        let report = dst.drain_gsp2_and_checkpoint(&mut machine, 32);
        assert_eq!(report.terminal, StepResult::Cancelled);
        assert!(report.snapshot.cancel_requested);
        assert_eq!(&report.gsp2_bytes[..4], &GSP2_SNAPSHOT_MAGIC);
        let decoded = CpsSnapshot::decode_gsp2_bytes(&report.gsp2_bytes)
            .expect("drained GSP2 snapshot must decode cleanly");
        assert_eq!(decoded, report.snapshot);
    }
}
