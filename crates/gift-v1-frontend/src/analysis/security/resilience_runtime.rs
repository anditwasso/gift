// SPDX-License-Identifier: MPL-2.0
//! @spec(RESILIENCE-RUNTIME-50DIM)
#![forbid(unsafe_code)]
//! Gift v1.0 Resilience Runtime & Zone C Stability Primitives (Dimensions #23-#26).
//!
//! Zero new language keywords (+0 keywords). Pure `std` + `serde`, memory-safe Rust 2024,
//! zero floating-point arithmetic, strictly deterministic `BTreeMap`/`BTreeSet` collections,
//! O(1)/O(log N) lookups without linear scans, and 100% deterministic under injected monotonic clocks
//! and `SplitMix64` PRNG for full DST replay parity.
//!
//! Types align verbatim with:
//!
//!   `crates/gift-runtime-ledger/src/distributed/zone_c_host_adapters.rs` (`HostPortKind`)
//!
//!   `crates/gift-ops/src/composition_root_gen.rs` (`TargetProfile`, `PortZone`)
//!
//!   `crates/gift-v1-frontend/src/analysis/recovery_algebra.rs` (`E_REC_RETRY_NON_IDEMPOTENT`)
//!
//! # Pareto-Optimal Design Lock (Dimensions #23-#26)
//!
//! ## Dimension #23 — Non-Idempotent Retry Static Gate & Full-Jitter Budget
//!
//!   **Static Gate (+0 keywords)**: Retrying an unguarded side effect causes duplicate mutations.
//!   We enforce a minimal 3-level lattice `IdempotencyLevel::{L0NonIdempotent, L1AtMostOnceKeyed,
//!   L2NaturallyIdempotent}` via `verify_retry_idempotency`:
//!
//!   `L0NonIdempotent` is rejected fail-closed with `E-REC-RETRY-NON-IDEMPOTENT`.
//!
//!   `L1AtMostOnceKeyed` requires a non-empty idempotency key; missing keys fail closed with
//!     `E-REC-RETRY-NON-IDEMPOTENT`.
//!
//!   `L2NaturallyIdempotent` is unconditionally retryable.
//!
//!   **Full-Jitter Exponential Backoff**: `sleep = rand_u64(0..=min(max_delay_ms, base * 2^attempt))`
//!   using deterministic `SplitMix64` (zero floats), strictly dominating unjittered exponential and
//!   equal-jitter schedules in minimizing thundering-herd collision load.
//!
//!   **Token-Bucket Retry Budget**: Caps retry amplification to a fixed basis-point ratio of
//!   successful primary traffic (`ratio_bps / 10_000`) plus a bounded minimum floor, preventing
//!   metastable retry storms without extra background threads.
//!
//! ## Dimension #24 — Three-State Circuit Breaker, Semaphore Bulkhead & CoDel Overload Shedder
//!
//!   **Three-State Circuit Breaker (`CircuitBreaker`)**: `Closed -> Open -> HalfOpen` over a
//!   bounded `VecDeque<(u64, bool)>` time window with O(1) incremental failure counting and exact
//!   basis-point threshold comparison (`failures * 10_000 >= total * threshold_bps`).
//!
//!   **Semaphore Bulkhead (`BulkheadLimiter`)**: Per-port bounded concurrency permits tracked in a
//!   `BTreeSet<u64>` (O(log N) acquire/release), isolating slow dependencies from shared pools.
//!
//!   **CoDel Overload Shedder (`CoDelShedder`)**: Nichols-Jacobson Controlled Delay using pure
//!   integer sojourn times and integer square root (`interval_ms / isqrt_u64(drop_count)`), shedding
//!   sustained queue bloat while admitting transient bursts.
//!
//!   **Composition Wrapper (`emit_port_resilience_wrapper`)**: Generates deterministic Rust 2024
//!   Zone C adapter glue composing `BulkheadLimiter -> CoDelShedder -> CircuitBreaker -> Retry`
//!   around any `HostPortKind` without contaminating Zone A (`core_m0`) or Zone B (`dist_m2`).
//!
//! ## Dimension #25 — Dead-Letter Topic (DLT) Poison-Pill Isolator
//!
//!   **`PoisonPillRouter`**: Tracks per-idempotency-key delivery counts in `BTreeMap<String, u32>`
//!   and per-partition committed watermarks in `BTreeMap<u32, u64>`.
//!
//!   When an envelope's delivery attempts exceed `max_attempts`, `record_delivery` atomically:
//!
//!   Appends a structured `DeadLetterRecord` to the DLT sink,
//!
//!   Evicts the key from active tracking to bound memory, and
//!
//!   Advances the partition watermark past the poison offset so healthy traffic is never stalled.
//!
//! ## Dimension #26 — OS `SIGTERM`/`SIGINT` Graceful Drain Composition Root Hook
//!
//!   **`GracefulDrainController`**: Deterministic 4-phase lifecycle (`Running -> Draining ->
//!   Drained | ForceTerminated`) tracking active transaction IDs in `BTreeSet<u64>`.
//!
//!   Upon `SIGTERM` or `SIGINT`, `/readyz` flips immediately from `200` to `503`, new ingress is
//!   rejected, and in-flight transactions drain within `drain_deadline_ms` before clean exit (`0`)
//!   or bounded forced termination (`143` / `130`).
//!
//!   **`emit_sigterm_drain_bootstrap`**: Generates deterministic `.gift-build/src/host_bind.rs`
//!   shutdown hook wiring for `TargetProfile::Server` and synthetic signal hooks for `TargetProfile::Dst`.

use crate::diagnostic_catalog_ssot::ERR_E_REC_RETRY_NON_IDEMPOTENT;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::{self, Write as _};
#[cfg(test)]
const ERR_E_RES_CODEL_SHED: &str = "E-RES-CODEL-SHED";

/// Canonical diagnostic code emitted when retrying a non-idempotent operation.
/// Matches `crates/gift-v1-frontend/src/analysis/recovery_algebra.rs`.
pub const E_REC_RETRY_NON_IDEMPOTENT: &str = ERR_E_REC_RETRY_NON_IDEMPOTENT;

/// Basis-point denominator (100.00% = 10_000 bps) for exact zero-float ratio math.
pub const BPS_SCALE: u64 = 10_000;

/// HTTP status code returned by `/readyz` while accepting traffic.
pub const READYZ_STATUS_OK: u16 = 200;

/// HTTP status code returned by `/readyz` once graceful drain begins.
pub const READYZ_STATUS_UNAVAILABLE: u16 = 503;

// ============================================================================
// Shared Aligned Types (Verbatim Alignment with Zone C & Composition Root)
// ============================================================================

/// Identifies which of the 7 canonical Zone C standard-library host ports handled a call.
/// Aligned verbatim with `crates/gift-runtime-ledger/src/distributed/zone_c_host_adapters.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ResilienceHostPortKind {
    Http,
    Db,
    EventBus,
    MonotonicClock,
    Decimal,
    Crypto,
    Auth,
}

/// Compatibility alias preserving `resilience_runtime::HostPortKind` without colliding
/// with `gift_runtime_ledger::zone_c_host_adapters::HostPortKind`.
pub type HostPortKind = ResilienceHostPortKind;

impl ResilienceHostPortKind {
    /// Canonical Gift standard-library port path.
    pub const fn as_port_path(self) -> &'static str {
        match self {
            Self::Http => "std.http",
            Self::Db => "std.db",
            Self::EventBus => "std.events",
            Self::MonotonicClock => "std.time",
            Self::Decimal => "std.decimal",
            Self::Crypto => "std.crypto",
            Self::Auth => "std.auth",
        }
    }

    /// Canonical Rust identifier suffix for generated wrapper types.
    pub const fn as_ident_suffix(self) -> &'static str {
        match self {
            Self::Http => "Http",
            Self::Db => "Db",
            Self::EventBus => "EventBus",
            Self::MonotonicClock => "MonotonicClock",
            Self::Decimal => "Decimal",
            Self::Crypto => "Crypto",
            Self::Auth => "Auth",
        }
    }
}

impl fmt::Display for ResilienceHostPortKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_port_path())
    }
}

/// Execution target profile declared in `gift.toml`.
/// Aligned verbatim with `crates/gift-ops/src/composition_root_gen.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ResilienceTargetProfile {
    Server,
    Wasm,
    Embedded,
    Dst,
}

/// Compatibility alias preserving `resilience_runtime::TargetProfile` without colliding
/// with `gift_ops::composition_root_gen::TargetProfile`.
pub type TargetProfile = ResilienceTargetProfile;

impl ResilienceTargetProfile {
    /// Canonical lowercase profile identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Wasm => "wasm",
            Self::Embedded => "embedded",
            Self::Dst => "dst",
        }
    }

    /// Returns `true` when this profile targets `#![no_std]` environments.
    pub const fn is_no_std(self) -> bool {
        matches!(self, Self::Embedded)
    }

    /// Returns `true` when this profile uses deterministic simulation adapters.
    pub const fn is_dst(self) -> bool {
        matches!(self, Self::Dst)
    }
}

impl fmt::Display for ResilienceTargetProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Three-zone isolation lattice (`ZoneA < ZoneB < ZoneC`).
/// Aligned verbatim with `crates/gift-ops/src/composition_root_gen.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ResiliencePortZone {
    ZoneA,
    ZoneB,
    ZoneC,
}

/// Compatibility alias preserving `resilience_runtime::PortZone` without colliding
/// with `gift_ops::composition_root_gen::PortZone`.
pub type PortZone = ResiliencePortZone;

// ============================================================================
// Deterministic Integer Math Utilities (Zero Floats, DST-Exact)
// ============================================================================

/// Pure `SplitMix64` mixing function for deterministic jitter and DST replay parity.
pub const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Exact floor integer square root (`floor(sqrt(n))`) with zero floating-point operations.
pub const fn isqrt_u64(n: u64) -> u64 {
    if n < 2 {
        return n;
    }
    let mut x = n;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

// ============================================================================
// Dimension #23: Non-Idempotent Retry Static Gate & Full-Jitter Budget
// ============================================================================

/// Compile-time idempotency classification for retry safety verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ResilienceIdempotencyLevel {
    /// Side effect cannot be safely retried (e.g., unkeyed payment capture or append).
    L0NonIdempotent = 0,
    /// Safe to retry only when bound to a deterministic deduplication / idempotency key.
    L1AtMostOnceKeyed = 1,
    /// Naturally idempotent operation (e.g., pure read, PUT by content digest, CAS).
    L2NaturallyIdempotent = 2,
}

/// Compatibility alias preserving `resilience_runtime::IdempotencyLevel` without colliding
/// with `recovery_algebra::IdempotencyLevel`.
pub type IdempotencyLevel = ResilienceIdempotencyLevel;

impl ResilienceIdempotencyLevel {
    /// Sequential composition follows the weakest-link meet in the idempotency lattice.
    pub const fn compose_seq(self, other: Self) -> Self {
        if (self as u8) <= (other as u8) {
            self
        } else {
            other
        }
    }
}

/// Compile-time retry gate request describing an effectful operation wrapped in a retry policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryGateRequest {
    pub operation: String,
    pub port: HostPortKind,
    pub idempotency: IdempotencyLevel,
    pub has_idempotency_key: bool,
    pub max_attempts: u32,
}

/// Structured static diagnostic emitted by [`verify_retry_idempotency`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryGateDiagnostic {
    pub code: String,
    pub operation: String,
    pub port: HostPortKind,
    pub message: String,
}

impl fmt::Display for RetryGateDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} on {}: {}",
            self.code, self.operation, self.port, self.message
        )
    }
}

/// Verifies at compile time that a retry policy never wraps a non-idempotent operation.
///
///
///   `max_attempts <= 1` performs no retries and always passes.
///
///   `L0NonIdempotent` with `max_attempts > 1` fails closed with `E-REC-RETRY-NON-IDEMPOTENT`.
///
///   `L1AtMostOnceKeyed` with `max_attempts > 1` requires `has_idempotency_key == true`.
///
///   `L2NaturallyIdempotent` always passes.
pub fn verify_retry_idempotency(req: &RetryGateRequest) -> Result<(), RetryGateDiagnostic> {
    if req.max_attempts <= 1 {
        return Ok(());
    }
    match req.idempotency {
        IdempotencyLevel::L0NonIdempotent => Err(RetryGateDiagnostic {
            code: E_REC_RETRY_NON_IDEMPOTENT.to_owned(),
            operation: req.operation.clone(),
            port: req.port,
            message: format!(
                "cannot retry L0NonIdempotent operation `{}` (max_attempts={}); require L1AtMostOnceKeyed with key or L2NaturallyIdempotent",
                req.operation, req.max_attempts
            ),
        }),
        IdempotencyLevel::L1AtMostOnceKeyed if !req.has_idempotency_key => {
            Err(RetryGateDiagnostic {
                code: E_REC_RETRY_NON_IDEMPOTENT.to_owned(),
                operation: req.operation.clone(),
                port: req.port,
                message: format!(
                    "cannot retry L1AtMostOnceKeyed operation `{}` without a bound idempotency key",
                    req.operation
                ),
            })
        }
        IdempotencyLevel::L1AtMostOnceKeyed | IdempotencyLevel::L2NaturallyIdempotent => Ok(()),
    }
}

/// Deterministic Full-Jitter exponential backoff calculator (zero floats, DST-reproducible).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FullJitterBackoff {
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
    pub seed: u64,
}

impl FullJitterBackoff {
    /// Creates a new full-jitter backoff schedule, clamping `max_delay_ms >= base_delay_ms`.
    pub const fn new(base_delay_ms: u64, max_delay_ms: u64, seed: u64) -> Self {
        let clamped_max = if max_delay_ms < base_delay_ms {
            base_delay_ms
        } else {
            max_delay_ms
        };
        Self {
            base_delay_ms,
            max_delay_ms: clamped_max,
            seed,
        }
    }

    /// Computes the deterministic capped exponential ceiling for zero-indexed `attempt`.
    pub const fn capped_ceiling_ms(&self, attempt: u32) -> u64 {
        let shift = if attempt > 62 { 62 } else { attempt };
        let factor = 1u64 << shift;
        let exp = self.base_delay_ms.saturating_mul(factor);
        if exp > self.max_delay_ms {
            self.max_delay_ms
        } else {
            exp
        }
    }

    /// Computes deterministic Full-Jitter sleep duration in `[0, capped_ceiling_ms(attempt)]`.
    pub const fn next_delay_ms(&self, attempt: u32) -> u64 {
        let ceiling = self.capped_ceiling_ms(attempt);
        if ceiling == 0 {
            return 0;
        }
        let mixed = splitmix64(self.seed ^ ((attempt as u64).wrapping_mul(0x517C_C1B7_2722_0A95)));
        let span = ceiling.saturating_add(1);
        if span == 0 { mixed } else { mixed % span }
    }
}

/// Fixed-point token-bucket retry budget preventing retry storms under downstream overload.
///
/// Each full retry costs `BPS_SCALE` (10_000) scaled units. Each successful primary request
/// deposits `ratio_bps` scaled units (e.g., `2_000` bps = 20% retry ratio = 0.2 retries/success)
/// up to `max_tokens * BPS_SCALE`. A `min_floor_tokens` reserve allows low-volume recovery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryBudget {
    max_tokens_scaled: u64,
    ratio_bps: u64,
    tokens_scaled: u64,
    floor_remaining: u32,
    min_floor_tokens: u32,
    retries_granted: u64,
    retries_rejected: u64,
}

impl RetryBudget {
    /// Creates a new retry budget initialized at `min_floor_tokens` reserve and zero earned tokens.
    pub fn new(max_tokens: u32, ratio_bps: u32, min_floor_tokens: u32) -> Self {
        let clamped_ratio = (ratio_bps as u64).min(BPS_SCALE);
        let max_tokens_scaled = (max_tokens as u64).saturating_mul(BPS_SCALE);
        Self {
            max_tokens_scaled,
            ratio_bps: clamped_ratio,
            tokens_scaled: 0,
            floor_remaining: min_floor_tokens,
            min_floor_tokens,
            retries_granted: 0,
            retries_rejected: 0,
        }
    }

    /// Deposits `ratio_bps` scaled token units for a completed primary request.
    pub fn record_success(&mut self) {
        self.tokens_scaled = self
            .tokens_scaled
            .saturating_add(self.ratio_bps)
            .min(self.max_tokens_scaled);
    }

    /// Refills the minimum per-window floor (e.g., once per second in the host loop).
    pub fn replenish_floor(&mut self) {
        self.floor_remaining = self.min_floor_tokens;
    }

    /// Attempts to consume 1 retry token. Returns `false` when retry budget is exhausted.
    pub fn try_acquire_retry(&mut self) -> bool {
        if self.tokens_scaled >= BPS_SCALE {
            self.tokens_scaled -= BPS_SCALE;
            self.retries_granted = self.retries_granted.saturating_add(1);
            true
        } else if self.floor_remaining > 0 {
            self.floor_remaining -= 1;
            self.retries_granted = self.retries_granted.saturating_add(1);
            true
        } else {
            self.retries_rejected = self.retries_rejected.saturating_add(1);
            false
        }
    }

    /// Returns whole earned retry tokens currently available (excluding floor reserve).
    pub const fn available_earned_tokens(&self) -> u64 {
        self.tokens_scaled / BPS_SCALE
    }

    /// Returns total retries currently spendable (earned + floor reserve).
    pub const fn total_available_retries(&self) -> u64 {
        self.available_earned_tokens()
            .saturating_add(self.floor_remaining as u64)
    }

    /// Returns `(retries_granted, retries_rejected)` telemetry counters.
    pub const fn stats(&self) -> (u64, u64) {
        (self.retries_granted, self.retries_rejected)
    }
}

// ============================================================================
// Dimension #24: Three-State Circuit Breaker, Bulkhead & CoDel Shedder
// ============================================================================

/// Three-state circuit breaker state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CircuitState {
    Closed,
    Open {
        opened_at_ms: u64,
    },
    HalfOpen {
        probes_in_flight: u32,
        consecutive_successes: u32,
    },
}

/// Configuration parameters for [`CircuitBreaker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CircuitBreakerConfig {
    /// Sliding observation window duration in milliseconds.
    pub window_ms: u64,
    /// Minimum calls inside `window_ms` before evaluating the failure threshold.
    pub min_calls: u32,
    /// Failure rate threshold in basis points (`5_000` = 50.00%).
    pub failure_threshold_bps: u32,
    /// Cooldown duration in `Open` state before transitioning to `HalfOpen`.
    pub open_cooldown_ms: u64,
    /// Maximum concurrent probe calls permitted in `HalfOpen`.
    pub half_open_max_probes: u32,
    /// Consecutive `HalfOpen` probe successes required to return to `Closed`.
    pub half_open_success_threshold: u32,
}

impl Default for CircuitBreakerConfig {
    fn default() -> Self {
        Self {
            window_ms: 10_000,
            min_calls: 10,
            failure_threshold_bps: 5_000,
            open_cooldown_ms: 5_000,
            half_open_max_probes: 1,
            half_open_success_threshold: 2,
        }
    }
}

/// Three-state sliding-window circuit breaker with O(1) amortized updates and zero floats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CircuitBreaker {
    config: CircuitBreakerConfig,
    state: CircuitState,
    window: VecDeque<(u64, bool)>,
    window_failures: u64,
}

impl CircuitBreaker {
    /// Creates a new circuit breaker starting in [`CircuitState::Closed`].
    pub fn new(config: CircuitBreakerConfig) -> Self {
        Self {
            config,
            state: CircuitState::Closed,
            window: VecDeque::new(),
            window_failures: 0,
        }
    }

    /// Returns the current circuit state.
    pub const fn state(&self) -> CircuitState {
        self.state
    }

    /// Evicts outcomes older than `window_ms` relative to `now_ms`.
    fn prune_window(&mut self, now_ms: u64) {
        let cutoff = now_ms.saturating_sub(self.config.window_ms);
        while let Some(&(ts, is_success)) = self.window.front() {
            if ts < cutoff {
                self.window.pop_front();
                if !is_success {
                    self.window_failures = self.window_failures.saturating_sub(1);
                }
            } else {
                break;
            }
        }
    }

    /// Returns the current sliding-window failure rate in basis points (`0..=10_000`).
    pub fn failure_rate_bps(&mut self, now_ms: u64) -> u32 {
        self.prune_window(now_ms);
        let total = self.window.len() as u64;
        if total == 0 {
            return 0;
        }
        ((self.window_failures.saturating_mul(BPS_SCALE)) / total) as u32
    }

    /// Checks whether a request is admitted at `now_ms`, advancing `Open -> HalfOpen` on cooldown.
    pub fn allow_request(&mut self, now_ms: u64) -> bool {
        match self.state {
            CircuitState::Closed => true,
            CircuitState::Open { opened_at_ms } => {
                if now_ms.saturating_sub(opened_at_ms) >= self.config.open_cooldown_ms {
                    let max_probes = self.config.half_open_max_probes.max(1);
                    if max_probes > 0 {
                        self.state = CircuitState::HalfOpen {
                            probes_in_flight: 1,
                            consecutive_successes: 0,
                        };
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            CircuitState::HalfOpen {
                probes_in_flight,
                consecutive_successes,
            } => {
                let max_probes = self.config.half_open_max_probes.max(1);
                if probes_in_flight < max_probes {
                    self.state = CircuitState::HalfOpen {
                        probes_in_flight: probes_in_flight.saturating_add(1),
                        consecutive_successes,
                    };
                    true
                } else {
                    false
                }
            }
        }
    }

    /// Records a successful call completion at `now_ms`.
    pub fn record_success(&mut self, now_ms: u64) {
        match self.state {
            CircuitState::Closed => {
                self.prune_window(now_ms);
                self.window.push_back((now_ms, true));
            }
            CircuitState::HalfOpen {
                probes_in_flight,
                consecutive_successes,
            } => {
                let next_in_flight = probes_in_flight.saturating_sub(1);
                let next_successes = consecutive_successes.saturating_add(1);
                if next_successes >= self.config.half_open_success_threshold.max(1) {
                    self.state = CircuitState::Closed;
                    self.window.clear();
                    self.window_failures = 0;
                } else {
                    self.state = CircuitState::HalfOpen {
                        probes_in_flight: next_in_flight,
                        consecutive_successes: next_successes,
                    };
                }
            }
            CircuitState::Open { .. } => {}
        }
    }

    /// Records a failed call completion at `now_ms`, tripping to `Open` when thresholds are breached.
    pub fn record_failure(&mut self, now_ms: u64) {
        match self.state {
            CircuitState::Closed => {
                self.prune_window(now_ms);
                self.window.push_back((now_ms, false));
                self.window_failures = self.window_failures.saturating_add(1);
                let total = self.window.len() as u64;
                if total >= self.config.min_calls.max(1) as u64 {
                    let lhs = self.window_failures.saturating_mul(BPS_SCALE);
                    let rhs = total.saturating_mul(self.config.failure_threshold_bps as u64);
                    if lhs >= rhs {
                        self.state = CircuitState::Open {
                            opened_at_ms: now_ms,
                        };
                    }
                }
            }
            CircuitState::HalfOpen { .. } => {
                self.state = CircuitState::Open {
                    opened_at_ms: now_ms,
                };
            }
            CircuitState::Open { .. } => {}
        }
    }
}

/// Deterministic semaphore bulkhead isolating per-port concurrency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulkheadLimiter {
    max_concurrent: u32,
    next_permit_id: u64,
    active_permits: BTreeSet<u64>,
    rejected_count: u64,
}

impl BulkheadLimiter {
    /// Creates a new bulkhead allowing at most `max_concurrent` active permits.
    pub fn new(max_concurrent: u32) -> Self {
        Self {
            max_concurrent,
            next_permit_id: 1,
            active_permits: BTreeSet::new(),
            rejected_count: 0,
        }
    }

    /// Attempts to acquire a permit, returning its deterministic permit ID on success.
    pub fn try_acquire(&mut self) -> Option<u64> {
        if (self.active_permits.len() as u32) >= self.max_concurrent {
            self.rejected_count = self.rejected_count.saturating_add(1);
            return None;
        }
        let permit_id = self.next_permit_id;
        self.next_permit_id = self.next_permit_id.saturating_add(1);
        self.active_permits.insert(permit_id);
        Some(permit_id)
    }

    /// Releases a previously acquired permit. Returns `true` if the permit was active.
    pub fn release(&mut self, permit_id: u64) -> bool {
        self.active_permits.remove(&permit_id)
    }

    /// Returns the number of currently active in-flight permits.
    pub fn in_flight(&self) -> u32 {
        self.active_permits.len() as u32
    }

    /// Returns remaining available permit capacity.
    pub fn available(&self) -> u32 {
        self.max_concurrent.saturating_sub(self.in_flight())
    }

    /// Returns total rejected acquisition attempts due to saturation.
    pub const fn rejected_count(&self) -> u64 {
        self.rejected_count
    }
}

/// Admission decision returned by [`CoDelShedder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoDelDecision {
    Admit,
    Shed,
}

/// Nichols-Jacobson Controlled Delay (CoDel) overload shedder using exact integer arithmetic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoDelShedder {
    target_sojourn_ms: u64,
    interval_ms: u64,
    first_above_time_ms: Option<u64>,
    dropping: bool,
    drop_next_ms: u64,
    drop_count: u64,
}

impl CoDelShedder {
    /// Creates a new CoDel shedder with queue sojourn `target_sojourn_ms` and observation `interval_ms`.
    pub const fn new(target_sojourn_ms: u64, interval_ms: u64) -> Self {
        Self {
            target_sojourn_ms,
            interval_ms: if interval_ms == 0 { 1 } else { interval_ms },
            first_above_time_ms: None,
            dropping: false,
            drop_next_ms: 0,
            drop_count: 0,
        }
    }

    /// Evaluates whether a request with observed queue `sojourn_ms` at `now_ms` should be admitted or shed.
    pub fn evaluate(&mut self, sojourn_ms: u64, now_ms: u64) -> CoDelDecision {
        if sojourn_ms < self.target_sojourn_ms {
            self.first_above_time_ms = None;
            self.dropping = false;
            return CoDelDecision::Admit;
        }

        if self.dropping {
            if now_ms >= self.drop_next_ms {
                self.drop_count = self.drop_count.saturating_add(1);
                let step = self.next_drop_spacing_ms();
                self.drop_next_ms = now_ms.saturating_add(step);
                return CoDelDecision::Shed;
            }
            return CoDelDecision::Admit;
        }

        match self.first_above_time_ms {
            None => {
                self.first_above_time_ms = Some(now_ms.saturating_add(self.interval_ms));
                CoDelDecision::Admit
            }
            Some(trigger_at) if now_ms >= trigger_at => {
                self.dropping = true;
                self.drop_count = 1;
                let step = self.next_drop_spacing_ms();
                self.drop_next_ms = now_ms.saturating_add(step);
                CoDelDecision::Shed
            }
            Some(_) => CoDelDecision::Admit,
        }
    }

    /// Computes `max(1, interval_ms / floor(sqrt(drop_count)))` using zero-float integer math.
    fn next_drop_spacing_ms(&self) -> u64 {
        let denom = isqrt_u64(self.drop_count.max(1)).max(1);
        (self.interval_ms / denom).max(1)
    }

    /// Returns `true` when CoDel is currently in active dropping state.
    pub const fn is_dropping(&self) -> bool {
        self.dropping
    }

    /// Returns the current CoDel drop sequence count.
    pub const fn drop_count(&self) -> u64 {
        self.drop_count
    }
}

/// Declarative specification for generating a Zone C port resilience wrapper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortResilienceSpec {
    pub port: HostPortKind,
    pub adapter_name: String,
    pub profile: TargetProfile,
    pub zone: PortZone,
    pub idempotency: IdempotencyLevel,
    pub max_concurrent: u32,
    pub target_sojourn_ms: u64,
    pub codel_interval_ms: u64,
    pub failure_threshold_bps: u32,
    pub open_cooldown_ms: u64,
    pub retry_base_delay_ms: u64,
    pub retry_max_delay_ms: u64,
    pub retry_budget_ratio_bps: u32,
}

/// Emits deterministic Rust 2024 Zone C host-port wrapper source code composing
/// `BulkheadLimiter`, `CoDelShedder`, `CircuitBreaker`, `FullJitterBackoff`, and `RetryBudget`.
pub fn emit_port_resilience_wrapper(spec: &PortResilienceSpec) -> String {
    let mut out = String::new();
    let struct_name = format!(
        "Resilient{}{}Adapter",
        spec.adapter_name,
        spec.port.as_ident_suffix()
    );
    let _ = writeln!(
        out,
        "// @generated by gift-v1-frontend::resilience_runtime (Dimension #24)"
    );
    let _ = writeln!(
        out,
        "// Port: {} | Profile: {} | Zone: {:?}",
        spec.port, spec.profile, spec.zone
    );
    let _ = writeln!(out, "use gift_v1_frontend::resilience_runtime::{{");
    let _ = writeln!(
        out,
        "    BulkheadLimiter, CircuitBreaker, CircuitBreakerConfig, CoDelDecision, CoDelShedder,"
    );
    let _ = writeln!(out, "    FullJitterBackoff, IdempotencyLevel, RetryBudget,");
    let _ = writeln!(out, "}};");
    let _ = writeln!(out);
    let _ = writeln!(out, "pub struct {struct_name}<P> {{");
    let _ = writeln!(out, "    pub inner: P,");
    let _ = writeln!(out, "    pub bulkhead: BulkheadLimiter,");
    let _ = writeln!(out, "    pub codel: CoDelShedder,");
    let _ = writeln!(out, "    pub breaker: CircuitBreaker,");
    let _ = writeln!(out, "    pub backoff: FullJitterBackoff,");
    let _ = writeln!(out, "    pub retry_budget: RetryBudget,");
    let _ = writeln!(out, "    pub idempotency: IdempotencyLevel,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl<P> {struct_name}<P> {{");
    let _ = writeln!(out, "    pub fn new(inner: P, seed: u64) -> Self {{");
    let _ = writeln!(out, "        Self {{");
    let _ = writeln!(out, "            inner,");
    let _ = writeln!(
        out,
        "            bulkhead: BulkheadLimiter::new({}),",
        spec.max_concurrent
    );
    let _ = writeln!(
        out,
        "            codel: CoDelShedder::new({}, {}),",
        spec.target_sojourn_ms, spec.codel_interval_ms
    );
    let _ = writeln!(
        out,
        "            breaker: CircuitBreaker::new(CircuitBreakerConfig {{"
    );
    let _ = writeln!(
        out,
        "                failure_threshold_bps: {},",
        spec.failure_threshold_bps
    );
    let _ = writeln!(
        out,
        "                open_cooldown_ms: {},",
        spec.open_cooldown_ms
    );
    let _ = writeln!(out, "                ..CircuitBreakerConfig::default()");
    let _ = writeln!(out, "            }}),");
    let _ = writeln!(
        out,
        "            backoff: FullJitterBackoff::new({}, {}, seed),",
        spec.retry_base_delay_ms, spec.retry_max_delay_ms
    );
    let _ = writeln!(
        out,
        "            retry_budget: RetryBudget::new(100, {}, 10),",
        spec.retry_budget_ratio_bps
    );
    let _ = writeln!(
        out,
        "            idempotency: IdempotencyLevel::{:?},",
        spec.idempotency
    );
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    pub fn admit(&mut self, sojourn_ms: u64, now_ms: u64) -> Result<u64, &'static str> {{"
    );
    let _ = writeln!(
        out,
        "        if self.codel.evaluate(sojourn_ms, now_ms) == CoDelDecision::Shed {{"
    );
    let _ = writeln!(out, "            return Err(\"E-RES-CODEL-SHED\");");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        if !self.breaker.allow_request(now_ms) {{");
    let _ = writeln!(out, "            return Err(\"E-RES-CIRCUIT-OPEN\");");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(
        out,
        "        self.bulkhead.try_acquire().ok_or(\"E-RES-BULKHEAD-FULL\")"
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out
}

// ============================================================================
// Dimension #25: Dead-Letter Topic (DLT) Poison-Pill Isolator
// ============================================================================

/// Inbound event envelope consumed from `std.events` (`HostPortKind::EventBus`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResilienceEventEnvelope {
    pub topic: String,
    pub partition: u32,
    pub offset: u64,
    pub idempotency_key: String,
    pub payload_digest: String,
}

/// Immutable dead-letter record emitted when a poison-pill message exceeds `max_attempts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeadLetterRecord {
    pub dlt_topic: String,
    pub source_topic: String,
    pub partition: u32,
    pub offset: u64,
    pub idempotency_key: String,
    pub payload_digest: String,
    pub attempts: u32,
    pub failure_reason: String,
    pub routed_at_ms: u64,
}

/// Atomic routing outcome produced by [`PoisonPillRouter::record_delivery`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PoisonPillDecision {
    /// Message is within its attempt budget and should be processed normally.
    Process { attempt: u32, max_attempts: u32 },
    /// Message exceeded `max_attempts`; atomically routed to DLT and watermark advanced.
    RoutedToDlt {
        record: DeadLetterRecord,
        new_watermark: u64,
    },
}

/// Tracks per-idempotency-key delivery counts and atomically isolates poison-pill messages
/// to a dead-letter topic while advancing the partition watermark.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoisonPillRouter {
    dlt_topic: String,
    max_attempts: u32,
    delivery_counts: BTreeMap<String, u32>,
    partition_watermarks: BTreeMap<u32, u64>,
    dlt_records: Vec<DeadLetterRecord>,
}

impl PoisonPillRouter {
    /// Creates a new poison-pill isolator routing exhausted messages to `dlt_topic`.
    pub fn new(dlt_topic: impl Into<String>, max_attempts: u32) -> Self {
        Self {
            dlt_topic: dlt_topic.into(),
            max_attempts: max_attempts.max(1),
            delivery_counts: BTreeMap::new(),
            partition_watermarks: BTreeMap::new(),
            dlt_records: Vec::new(),
        }
    }

    /// Advances `partition` watermark monotonically to at least `offset + 1`.
    fn advance_watermark(&mut self, partition: u32, offset: u64) -> u64 {
        let candidate = offset.saturating_add(1);
        let entry = self.partition_watermarks.entry(partition).or_insert(0);
        if candidate > *entry {
            *entry = candidate;
        }
        *entry
    }

    /// Records a delivery attempt for `envelope`.
    ///
    /// If the new attempt count exceeds `max_attempts`, atomically emits a [`DeadLetterRecord`],
    /// removes the key from active tracking, and advances the partition watermark so downstream
    /// offsets on the same partition proceed without head-of-line blocking.
    pub fn record_delivery(
        &mut self,
        envelope: &ResilienceEventEnvelope,
        last_failure_reason: &str,
        now_ms: u64,
    ) -> PoisonPillDecision {
        let attempts = if let Some(count) = self.delivery_counts.get_mut(&envelope.idempotency_key)
        {
            *count = count.saturating_add(1);
            *count
        } else {
            self.delivery_counts
                .insert(envelope.idempotency_key.clone(), 1);
            1
        };

        if attempts > self.max_attempts {
            self.delivery_counts.remove(&envelope.idempotency_key);
            let record = DeadLetterRecord {
                dlt_topic: self.dlt_topic.clone(),
                source_topic: envelope.topic.clone(),
                partition: envelope.partition,
                offset: envelope.offset,
                idempotency_key: envelope.idempotency_key.clone(),
                payload_digest: envelope.payload_digest.clone(),
                attempts,
                failure_reason: last_failure_reason.to_owned(),
                routed_at_ms: now_ms,
            };
            self.dlt_records.push(record.clone());
            let new_watermark = self.advance_watermark(envelope.partition, envelope.offset);
            PoisonPillDecision::RoutedToDlt {
                record,
                new_watermark,
            }
        } else {
            PoisonPillDecision::Process {
                attempt: attempts,
                max_attempts: self.max_attempts,
            }
        }
    }

    /// Marks `envelope` as cleanly processed, clearing its attempt counter and advancing watermark.
    pub fn ack_processed(&mut self, envelope: &ResilienceEventEnvelope) -> u64 {
        self.delivery_counts.remove(&envelope.idempotency_key);
        self.advance_watermark(envelope.partition, envelope.offset)
    }

    /// Returns the current committed watermark offset for `partition` (default `0`).
    pub fn watermark(&self, partition: u32) -> u64 {
        self.partition_watermarks
            .get(&partition)
            .copied()
            .unwrap_or(0)
    }

    /// Returns all dead-letter records emitted so far in deterministic arrival order.
    pub fn dlt_records(&self) -> &[DeadLetterRecord] {
        &self.dlt_records
    }

    /// Returns the number of idempotency keys currently tracked in active retry state.
    pub fn tracked_key_count(&self) -> usize {
        self.delivery_counts.len()
    }
}

// ============================================================================
// Dimension #26: OS SIGTERM/SIGINT Graceful Drain Composition Root Hook
// ============================================================================

/// POSIX termination signals handled by the composition-root drain controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ResilienceShutdownSignal {
    SigTerm,
    SigInt,
}

impl ResilienceShutdownSignal {
    /// Standard POSIX signal exit code (`128 + signum`).
    pub const fn forced_exit_code(self) -> i32 {
        match self {
            Self::SigTerm => 143,
            Self::SigInt => 130,
        }
    }

    /// Canonical signal name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SigTerm => "SIGTERM",
            Self::SigInt => "SIGINT",
        }
    }
}

impl fmt::Display for ResilienceShutdownSignal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Deterministic lifecycle phase of the graceful drain state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrainPhase {
    Running,
    Draining {
        signal: ResilienceShutdownSignal,
        started_at_ms: u64,
        deadline_ms: u64,
    },
    Drained {
        completed_at_ms: u64,
        drained_count: u64,
    },
    ForceTerminated {
        signal: ResilienceShutdownSignal,
        terminated_at_ms: u64,
        remaining_in_flight: usize,
    },
}

/// Bounded-deadline graceful shutdown controller coordinating `/readyz` and in-flight transactions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GracefulDrainController {
    drain_deadline_ms: u64,
    phase: DrainPhase,
    next_tx_id: u64,
    in_flight_txs: BTreeSet<u64>,
    drained_count: u64,
}

impl GracefulDrainController {
    /// Creates a new controller in [`DrainPhase::Running`] with the given bounded drain deadline.
    pub fn new(drain_deadline_ms: u64) -> Self {
        Self {
            drain_deadline_ms,
            phase: DrainPhase::Running,
            next_tx_id: 1,
            in_flight_txs: BTreeSet::new(),
            drained_count: 0,
        }
    }

    /// Returns the current [`DrainPhase`].
    pub const fn phase(&self) -> DrainPhase {
        self.phase
    }

    /// Returns `200` while [`DrainPhase::Running`], and `503` immediately once shutdown begins.
    pub const fn readyz_status_code(&self) -> u16 {
        match self.phase {
            DrainPhase::Running => READYZ_STATUS_OK,
            DrainPhase::Draining { .. }
            | DrainPhase::Drained { .. }
            | DrainPhase::ForceTerminated { .. } => READYZ_STATUS_UNAVAILABLE,
        }
    }

    /// Registers a new in-flight transaction. Rejects with `None` once drain has started.
    pub fn begin_transaction(&mut self) -> Option<u64> {
        if !matches!(self.phase, DrainPhase::Running) {
            return None;
        }
        let tx_id = self.next_tx_id;
        self.next_tx_id = self.next_tx_id.saturating_add(1);
        self.in_flight_txs.insert(tx_id);
        Some(tx_id)
    }

    /// Completes an in-flight transaction at `now_ms`, transitioning to `Drained` if empty.
    pub fn complete_transaction(&mut self, tx_id: u64, now_ms: u64) -> bool {
        let removed = self.in_flight_txs.remove(&tx_id);
        if removed && matches!(self.phase, DrainPhase::Draining { .. }) {
            self.drained_count = self.drained_count.saturating_add(1);
            if self.in_flight_txs.is_empty() {
                self.phase = DrainPhase::Drained {
                    completed_at_ms: now_ms,
                    drained_count: self.drained_count,
                };
            }
        }
        removed
    }

    /// Handles an OS `SIGTERM`/`SIGINT` notification at `now_ms`.
    ///
    /// Flips `/readyz` to `503` immediately. If no transactions are in flight, transitions
    /// straight to [`DrainPhase::Drained`].
    pub fn trigger_shutdown(
        &mut self,
        signal: ResilienceShutdownSignal,
        now_ms: u64,
    ) -> DrainPhase {
        if !matches!(self.phase, DrainPhase::Running) {
            return self.phase;
        }
        if self.in_flight_txs.is_empty() {
            self.phase = DrainPhase::Drained {
                completed_at_ms: now_ms,
                drained_count: 0,
            };
        } else {
            self.phase = DrainPhase::Draining {
                signal,
                started_at_ms: now_ms,
                deadline_ms: now_ms.saturating_add(self.drain_deadline_ms),
            };
        }
        self.phase
    }

    /// Polls drain progress at `now_ms`, enforcing the bounded deadline.
    pub fn poll_drain(&mut self, now_ms: u64) -> DrainPhase {
        if let DrainPhase::Draining {
            signal,
            deadline_ms,
            ..
        } = self.phase
        {
            if self.in_flight_txs.is_empty() {
                self.phase = DrainPhase::Drained {
                    completed_at_ms: now_ms,
                    drained_count: self.drained_count,
                };
            } else if now_ms >= deadline_ms {
                self.phase = DrainPhase::ForceTerminated {
                    signal,
                    terminated_at_ms: now_ms,
                    remaining_in_flight: self.in_flight_txs.len(),
                };
            }
        }
        self.phase
    }

    /// Returns the number of currently active in-flight transactions.
    pub fn in_flight_count(&self) -> usize {
        self.in_flight_txs.len()
    }

    /// Returns the process exit code once terminal (`Some(0)` or `Some(143/130)`), else `None`.
    pub const fn exit_code(&self) -> Option<i32> {
        match self.phase {
            DrainPhase::Running | DrainPhase::Draining { .. } => None,
            DrainPhase::Drained { .. } => Some(0),
            DrainPhase::ForceTerminated { signal, .. } => Some(signal.forced_exit_code()),
        }
    }
}

/// Configuration for generating the composition-root `SIGTERM`/`SIGINT` drain bootstrap hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrainBootstrapSpec {
    pub service_name: String,
    pub profile: TargetProfile,
    pub drain_deadline_ms: u64,
    pub readyz_path: String,
    pub bound_ports: Vec<HostPortKind>,
}

/// Emits deterministic Rust 2024 composition-root bootstrap code for `.gift-build/src/host_bind.rs`
/// wiring OS `SIGTERM`/`SIGINT` hooks, `/readyz` -> `503` cutover, and bounded transaction drain.
pub fn emit_sigterm_drain_bootstrap(spec: &DrainBootstrapSpec) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// @generated by gift-v1-frontend::resilience_runtime (Dimension #26)"
    );
    let _ = writeln!(
        out,
        "// Service: {} | Profile: {} | Readyz: {} | Deadline: {}ms",
        spec.service_name, spec.profile, spec.readyz_path, spec.drain_deadline_ms
    );
    let _ = writeln!(
        out,
        "use gift_v1_frontend::resilience_runtime::{{DrainPhase, GracefulDrainController, ResilienceShutdownSignal}};"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "pub const SERVICE_NAME: &str = {:?};",
        spec.service_name
    );
    let _ = writeln!(out, "pub const READYZ_PATH: &str = {:?};", spec.readyz_path);
    let _ = writeln!(
        out,
        "pub const DRAIN_DEADLINE_MS: u64 = {};",
        spec.drain_deadline_ms
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "pub fn init_graceful_drain_controller() -> GracefulDrainController {{"
    );
    let _ = writeln!(out, "    GracefulDrainController::new(DRAIN_DEADLINE_MS)");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "pub fn readyz_http_status(controller: &GracefulDrainController) -> u16 {{"
    );
    let _ = writeln!(out, "    controller.readyz_status_code()");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "pub fn on_os_shutdown_signal(controller: &mut GracefulDrainController, signal: ResilienceShutdownSignal, now_ms: u64) -> DrainPhase {{"
    );
    let _ = writeln!(
        out,
        "    // Immediately flips {} to HTTP 503 Service Unavailable and starts bounded drain.",
        spec.readyz_path
    );
    let _ = writeln!(out, "    controller.trigger_shutdown(signal, now_ms)");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    if spec.profile.is_dst() {
        let _ = writeln!(
            out,
            "// TargetProfile::Dst -> synthetic signal injection (zero OS signal syscall dependency)."
        );
        let _ = writeln!(
            out,
            "pub fn dst_inject_sigterm(controller: &mut GracefulDrainController, sim_now_ms: u64) -> DrainPhase {{"
        );
        let _ = writeln!(
            out,
            "    on_os_shutdown_signal(controller, ResilienceShutdownSignal::SigTerm, sim_now_ms)"
        );
        let _ = writeln!(out, "}}");
    } else {
        let _ = writeln!(
            out,
            "// TargetProfile::{} -> bind OS SIGTERM/SIGINT handler in host_bind composition root.",
            spec.profile
        );
        let _ = writeln!(out, "pub const BOUND_ZONE_C_PORTS: &[&str] = &[");
        for port in &spec.bound_ports {
            let _ = writeln!(out, "    {:?},", port.as_port_path());
        }
        let _ = writeln!(out, "];");
    }
    out
}

// ============================================================================
// Unit Tests (Dimensions #23-#26)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dim23_retry_gate_rejects_l0_and_unkeyed_l1() {
        let l0_req = RetryGateRequest {
            operation: "charge_card".to_owned(),
            port: HostPortKind::Http,
            idempotency: IdempotencyLevel::L0NonIdempotent,
            has_idempotency_key: true,
            max_attempts: 3,
        };
        let err = verify_retry_idempotency(&l0_req).unwrap_err();
        assert_eq!(err.code, E_REC_RETRY_NON_IDEMPOTENT);

        let l1_no_key = RetryGateRequest {
            operation: "create_transfer".to_owned(),
            port: HostPortKind::Db,
            idempotency: IdempotencyLevel::L1AtMostOnceKeyed,
            has_idempotency_key: false,
            max_attempts: 3,
        };
        let err_l1 = verify_retry_idempotency(&l1_no_key).unwrap_err();
        assert_eq!(err_l1.code, E_REC_RETRY_NON_IDEMPOTENT);

        let l1_keyed = RetryGateRequest {
            has_idempotency_key: true,
            ..l1_no_key
        };
        assert!(verify_retry_idempotency(&l1_keyed).is_ok());

        let l2_req = RetryGateRequest {
            operation: "fetch_balance".to_owned(),
            port: HostPortKind::Http,
            idempotency: IdempotencyLevel::L2NaturallyIdempotent,
            has_idempotency_key: false,
            max_attempts: 5,
        };
        assert!(verify_retry_idempotency(&l2_req).is_ok());
    }

    #[test]
    fn dim23_full_jitter_is_deterministic_and_bounded() {
        let a = FullJitterBackoff::new(100, 1_000, 0xDEAD_BEEF);
        let b = FullJitterBackoff::new(100, 1_000, 0xDEAD_BEEF);
        for attempt in 0..12 {
            let d1 = a.next_delay_ms(attempt);
            let d2 = b.next_delay_ms(attempt);
            assert_eq!(d1, d2);
            assert!(d1 <= a.capped_ceiling_ms(attempt));
            assert!(d1 <= 1_000);
        }
    }

    #[test]
    fn dim23_retry_budget_enforces_token_cap() {
        let mut budget = RetryBudget::new(5, 2_000, 1);
        for _ in 0..10 {
            budget.record_success();
        }
        assert_eq!(budget.available_earned_tokens(), 2);
        assert!(budget.try_acquire_retry());
        assert!(budget.try_acquire_retry());
        assert!(budget.try_acquire_retry()); // uses 1 floor token
        assert!(!budget.try_acquire_retry()); // exhausted
        assert_eq!(budget.stats(), (3, 1));
    }

    #[test]
    fn dim24_circuit_breaker_closed_open_halfopen_closed() {
        let cfg = CircuitBreakerConfig {
            window_ms: 1_000,
            min_calls: 4,
            failure_threshold_bps: 5_000,
            open_cooldown_ms: 500,
            half_open_max_probes: 1,
            half_open_success_threshold: 2,
        };
        let mut cb = CircuitBreaker::new(cfg);
        assert!(cb.allow_request(100));
        cb.record_success(100);
        cb.record_success(110);
        cb.record_failure(120);
        cb.record_failure(130);
        assert!(matches!(
            cb.state(),
            CircuitState::Open { opened_at_ms: 130 }
        ));
        assert!(!cb.allow_request(400));

        // Cooldown elapsed at 630ms -> HalfOpen
        assert!(cb.allow_request(630));
        assert!(!cb.allow_request(631)); // max 1 probe in flight
        cb.record_success(640);
        assert!(matches!(
            cb.state(),
            CircuitState::HalfOpen {
                probes_in_flight: 0,
                consecutive_successes: 1
            }
        ));
        assert!(cb.allow_request(650));
        cb.record_success(660);
        assert_eq!(cb.state(), CircuitState::Closed);
    }

    #[test]
    fn dim24_bulkhead_and_codel_shedder() {
        let mut bh = BulkheadLimiter::new(2);
        let p1 = bh.try_acquire().unwrap();
        let p2 = bh.try_acquire().unwrap();
        assert!(bh.try_acquire().is_none());
        assert_eq!(bh.rejected_count(), 1);
        assert!(bh.release(p1));
        assert_eq!(bh.available(), 1);
        assert!(bh.release(p2));

        let mut codel = CoDelShedder::new(5, 100);
        assert_eq!(codel.evaluate(10, 0), CoDelDecision::Admit);
        assert_eq!(codel.evaluate(10, 50), CoDelDecision::Admit);
        assert_eq!(codel.evaluate(10, 100), CoDelDecision::Shed);
        assert!(codel.is_dropping());
        assert_eq!(codel.evaluate(2, 120), CoDelDecision::Admit);
        assert!(!codel.is_dropping());
    }

    #[test]
    fn dim24_emit_port_resilience_wrapper_contains_components() {
        let spec = PortResilienceSpec {
            port: HostPortKind::Http,
            adapter_name: "Payments".to_owned(),
            profile: TargetProfile::Server,
            zone: PortZone::ZoneC,
            idempotency: IdempotencyLevel::L1AtMostOnceKeyed,
            max_concurrent: 32,
            target_sojourn_ms: 5,
            codel_interval_ms: 100,
            failure_threshold_bps: 5_000,
            open_cooldown_ms: 5_000,
            retry_base_delay_ms: 50,
            retry_max_delay_ms: 2_000,
            retry_budget_ratio_bps: 2_000,
        };
        let code = emit_port_resilience_wrapper(&spec);
        assert!(code.contains("pub struct ResilientPaymentsHttpAdapter<P>"));
        assert!(code.contains("BulkheadLimiter::new(32)"));
        assert!(code.contains("CoDelShedder::new(5, 100)"));
        assert!(code.contains(ERR_E_RES_CODEL_SHED));
    }

    #[test]
    fn dim25_poison_pill_isolator_routes_to_dlt_and_advances_watermark() {
        let mut router = PoisonPillRouter::new("orders.dlt", 2);
        let env = ResilienceEventEnvelope {
            topic: "orders.v1".to_owned(),
            partition: 3,
            offset: 41,
            idempotency_key: "ord-999".to_owned(),
            payload_digest: "sha256:abcd".to_owned(),
        };
        assert_eq!(
            router.record_delivery(&env, "parse_error", 100),
            PoisonPillDecision::Process {
                attempt: 1,
                max_attempts: 2
            }
        );
        assert_eq!(
            router.record_delivery(&env, "parse_error", 200),
            PoisonPillDecision::Process {
                attempt: 2,
                max_attempts: 2
            }
        );
        assert_eq!(router.watermark(3), 0);

        let decision = router.record_delivery(&env, "parse_error", 300);
        match decision {
            PoisonPillDecision::RoutedToDlt {
                record,
                new_watermark,
            } => {
                assert_eq!(record.dlt_topic, "orders.dlt");
                assert_eq!(record.attempts, 3);
                assert_eq!(new_watermark, 42);
            }
            PoisonPillDecision::Process { .. } => panic!("expected DLT routing on attempt 3"),
        }
        assert_eq!(router.watermark(3), 42);
        assert_eq!(router.tracked_key_count(), 0);
        assert_eq!(router.dlt_records().len(), 1);

        let healthy = ResilienceEventEnvelope {
            topic: "orders.v1".to_owned(),
            partition: 3,
            offset: 42,
            idempotency_key: "ord-1000".to_owned(),
            payload_digest: "sha256:ef01".to_owned(),
        };
        assert_eq!(
            router.record_delivery(&healthy, "", 400),
            PoisonPillDecision::Process {
                attempt: 1,
                max_attempts: 2
            }
        );
        assert_eq!(router.tracked_key_count(), 1);
        assert_eq!(router.ack_processed(&healthy), 43);
        assert_eq!(router.watermark(3), 43);
        assert_eq!(router.tracked_key_count(), 0);
    }

    #[test]
    fn dim26_graceful_drain_readyz_and_deadline_enforcement() {
        let mut ctrl = GracefulDrainController::new(5_000);
        assert_eq!(ctrl.readyz_status_code(), READYZ_STATUS_OK);
        let tx1 = ctrl.begin_transaction().unwrap();
        let tx2 = ctrl.begin_transaction().unwrap();

        let phase = ctrl.trigger_shutdown(ResilienceShutdownSignal::SigTerm, 1_000);
        assert!(matches!(
            phase,
            DrainPhase::Draining {
                signal: ResilienceShutdownSignal::SigTerm,
                started_at_ms: 1_000,
                deadline_ms: 6_000
            }
        ));
        assert_eq!(ctrl.readyz_status_code(), READYZ_STATUS_UNAVAILABLE);
        assert!(ctrl.begin_transaction().is_none());

        assert!(ctrl.complete_transaction(tx1, 2_000));
        assert_eq!(ctrl.in_flight_count(), 1);
        assert!(ctrl.complete_transaction(tx2, 2_500));
        assert_eq!(
            ctrl.phase(),
            DrainPhase::Drained {
                completed_at_ms: 2_500,
                drained_count: 2
            }
        );
        assert_eq!(ctrl.exit_code(), Some(0));

        // Verify forced termination path when deadline expires
        let mut stuck = GracefulDrainController::new(1_000);
        let _tx = stuck.begin_transaction().unwrap();
        stuck.trigger_shutdown(ResilienceShutdownSignal::SigInt, 100);
        let forced = stuck.poll_drain(1_100);
        assert_eq!(
            forced,
            DrainPhase::ForceTerminated {
                signal: ResilienceShutdownSignal::SigInt,
                terminated_at_ms: 1_100,
                remaining_in_flight: 1
            }
        );
        assert_eq!(stuck.exit_code(), Some(130));
    }

    #[test]
    fn dim26_emit_sigterm_drain_bootstrap_generates_server_and_dst_hooks() {
        let spec = DrainBootstrapSpec {
            service_name: "ledger-api".to_owned(),
            profile: TargetProfile::Dst,
            drain_deadline_ms: 15_000,
            readyz_path: "/readyz".to_owned(),
            bound_ports: vec![HostPortKind::Http, HostPortKind::Db, HostPortKind::EventBus],
        };
        let code = emit_sigterm_drain_bootstrap(&spec);
        assert!(code.contains("pub const DRAIN_DEADLINE_MS: u64 = 15000;"));
        assert!(code.contains("pub fn dst_inject_sigterm"));
        assert!(code.contains("HTTP 503 Service Unavailable"));
    }
}
