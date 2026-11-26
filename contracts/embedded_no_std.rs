#![no_std]
#![forbid(unsafe_code)]

//! Auto-emitted Gift v1.0 Embedded `#![no_std]` Module for `v1_0_spine_suite`.
//! Targets: ARM Cortex-M (`thumbv6m`/`thumbv7em`/`thumbv8m`), RISC-V (`riscv32imac`), Industrial PLC.
//! Zero heap allocator, zero `std`, `PTR=4` stack budget: 624/16384 bytes.

/// 32-bit pointer width used for stack-bound verification.
pub const PTR_BYTES: usize = 4;
/// Hard worst-case stack budget in bytes (`core_m0` / embedded).
pub const MAX_STACK_BYTES: usize = 16384;
/// Statically verified `PTR=4` stack usage in bytes.
pub const ESTIMATED_PTR4_STACK_BYTES: usize = 624;
/// Deterministic GFI1 schema fingerprint.
pub const SCHEMA_FINGERPRINT: u64 = 0x1cd93a19dc00aab7;
/// Fixed outbox capacity (zero heap allocation).
pub const OUTBOX_CAPACITY: usize = 16;

const _: () = assert!(ESTIMATED_PTR4_STACK_BYTES <= MAX_STACK_BYTES);

/// Deterministic execution context passed into `step_in_place`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepCtx {
    pub logical_mono_ns: u64,
    pub wall_clock_sec: u64,
    pub sequence_no: u64,
}

/// Fixed-size telemetry or actuator command emitted by a step.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutboxItem {
    pub tag: u32,
    pub payload: i64,
}

impl OutboxItem {
    pub const fn empty() -> Self {
        Self { tag: 0, payload: 0 }
    }
}

/// Static fixed-capacity outbox buffer (zero allocator).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedOutbox {
    items: [OutboxItem; OUTBOX_CAPACITY],
    len: usize,
}

impl FixedOutbox {
    pub const fn new() -> Self {
        Self {
            items: [OutboxItem::empty(); OUTBOX_CAPACITY],
            len: 0,
        }
    }

    pub fn push(&mut self, item: OutboxItem) -> Result<(), StepError> {
        if self.len >= OUTBOX_CAPACITY {
            return Err(StepError::OutboxFull);
        }
        self.items[self.len] = item;
        self.len += 1;
        Ok(())
    }

    pub fn as_slice(&self) -> &[OutboxItem] {
        &self.items[..self.len]
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }
}

/// Panic-free step rejection reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepError {
    GuardRejected,
    ArithmeticOverflow,
    InvariantViolation,
    OutboxFull,
}

/// Atomic outcome of `step_in_place`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepDecision {
    Applied { emitted: usize },
    Rejected(StepError),
}

/// Fixed-size `#[repr(C)]` embedded state struct suitable for static `.bss` placement.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EscrowVaultState {
    pub buyer_bal: i64,
    pub escrow_bal: i64,
    pub step_count: u64,
}

impl EscrowVaultState {
    pub const fn initial() -> Self {
        Self {
            buyer_bal: 10000,
            escrow_bal: 0,
            step_count: 0,
        }
    }

    /// Verifies state invariants prior to in-place commit.
    pub const fn check_invariants(&self) -> bool {
        self.buyer_bal >= 0
    }
}

/// Zero-heap static state holder for Cortex-M / RISC-V / PLC `.bss` storage.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticStateHolder {
    state: EscrowVaultState,
}

impl StaticStateHolder {
    pub const fn new() -> Self {
        Self {
            state: EscrowVaultState::initial(),
        }
    }

    pub const fn state(&self) -> &EscrowVaultState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut EscrowVaultState {
        &mut self.state
    }
}

/// Fixed-size command/event enum for `step_in_place`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscrowVaultEvent {
    Transfer { amt: i64 },
    Release { amt: i64 },
}

/// Atomic 2-phase `step_in_place` engine (zero heap, zero panics, 0 bytes mutated on reject).
pub fn step_in_place(
    state: &mut EscrowVaultState,
    event: &EscrowVaultEvent,
    ctx: &StepCtx,
    outbox: &mut FixedOutbox,
) -> StepDecision {
    let _ = ctx.logical_mono_ns;
    // Phase 1 (Read-Only): stage candidate state without mutating `state`.
    let mut candidate = *state;
    let Some(next_step_count) = candidate.step_count.checked_add(1) else {
        return StepDecision::Rejected(StepError::ArithmeticOverflow);
    };
    candidate.step_count = next_step_count;

    let (event_tag, event_payload): (u32, i64) = match *event {
        EscrowVaultEvent::Transfer { amt } => {
            if amt < 0 {
                return StepDecision::Rejected(StepError::GuardRejected);
            }
            let Some(updated) = candidate.buyer_bal.checked_add(amt) else {
                return StepDecision::Rejected(StepError::ArithmeticOverflow);
            };
            candidate.buyer_bal = updated;
            (1, amt)
        }
        EscrowVaultEvent::Release { amt } => {
            if amt < 0 {
                return StepDecision::Rejected(StepError::GuardRejected);
            }
            let Some(updated) = candidate.buyer_bal.checked_add(amt) else {
                return StepDecision::Rejected(StepError::ArithmeticOverflow);
            };
            candidate.buyer_bal = updated;
            (2, amt)
        }
    };

    if !candidate.check_invariants() {
        return StepDecision::Rejected(StepError::InvariantViolation);
    }

    // Phase 2 (Commit): write verified candidate state in-place.
    if let Err(err) = outbox.push(OutboxItem {
        tag: event_tag,
        payload: event_payload,
    }) {
        return StepDecision::Rejected(err);
    }
    *state = candidate;
    StepDecision::Applied { emitted: 1 }
}

/// Returns `true` when the verified `PTR=4` stack usage fits the 16 KiB limit.
pub const fn verify_ptr4_stack_budget() -> bool {
    ESTIMATED_PTR4_STACK_BYTES <= MAX_STACK_BYTES
}
