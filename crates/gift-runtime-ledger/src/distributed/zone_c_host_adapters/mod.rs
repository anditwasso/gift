//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Gift v1.0 Zone C Host Adapter Runtime & Deterministic Simulation Parity Layer.
//!
//! Provides:
//! 1. Panic-isolation firewall (`std::panic::catch_unwind` -> `HostAdapterOutcome::{Ok, TypedErr, ContainedPanic}`)
//!    that strips dynamic panic payloads so `Secret<T>` cannot leak across the Zone C -> Zone B boundary.
//! 2. Mandatory ingress taint wrapper (`IngressTainted<T>`) and pure verification gate (`verify_ingress`)
//!    producing sealed `VerifiedIngress<T>` values.
//! 3. Strongly typed, lifetime-free host port traits for all 7 core standard-library ports:
//!    - `HttpHostPort` (`std.http` / `reqwest`)
//!    - `DbHostPort` (`std.db` / `sqlx`)
//!    - `EventBusHostPort` (`std.events` / `rdkafka`)
//!    - `MonotonicClockPort` (`std.time` / `jiff`)
//!    - `DecimalHostPort` (`std.decimal` / `rust_decimal`)
//!    - `CryptoHostPort` (`std.crypto` / `blake3`, `sha2`, `subtle`)
//!    - `AuthHostPort` (`std.auth` / `jsonwebtoken`, `rustls`)
//! 4. `ZoneCHostAdapterRegistry` unifying all 7 ports behind the panic firewall and quarantine tracker.
//! 5. `SimHostAdapter`: 100% deterministic in-memory simulation adapter using `SplitMix64` and
//!    exact integer arithmetic (zero floats, strictly `BTreeMap`/`BTreeSet`) with full DST parity
//!    aligned to `dst_1000_harness`.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};

const MAX_DECIMAL_SCALE: u32 = 28;
pub const MAX_HTTP_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

pub mod os_cli_adapters;
mod sim_adapter;
#[cfg(any(test, feature = "sota-wheels"))]
use sim_adapter::is_ssrf_blocked_url;
#[cfg(feature = "sota-wheels")]
use sim_adapter::pow10_i128;
pub use sim_adapter::{
    SimDstParityReport, SimFaultConfig, SimHostAdapter, SimSplitMix64, run_sim_dst_parity_session,
};

/// Production Zone C host adapters bound to SOTA Rust crates behind the
/// `sota-wheels` feature flag:
/// - `MonotonicClockPort` -> `jiff`
/// - `DecimalHostPort` -> `rust_decimal`
/// - `CryptoHostPort` -> `blake3` + `sha2` + `subtle`
/// - `HttpHostPort` -> `reqwest` (rustls-tls)
/// - `DbHostPort` -> `sqlx` (Postgres)
/// - `AuthHostPort` -> `jsonwebtoken` + `rustls`
///
/// Every production adapter entrypoint is protected by the unified
/// `catch_unwind` panic-isolation firewall (`catch_host_panic`) and wraps
/// untrusted external payloads in `IngressTainted<T>`. When `sota-wheels` is
/// disabled (the default build), this entire module is compiled out so the
/// crate retains zero external runtime wheel dependencies and 100%
/// deterministic `SimHostAdapter` parity.
#[cfg(feature = "sota-wheels")]
pub mod sota_production_adapters;

#[cfg(test)]
mod tests;

// ============================================================================
// 1. Panic Isolation Firewall & Host Adapter Outcome Contract
// ============================================================================

/// Identifies which of the 7 canonical Zone C standard-library host ports handled a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HostPortKind {
    Http,
    Db,
    EventBus,
    MonotonicClock,
    Decimal,
    Crypto,
    Auth,
}

impl fmt::Display for HostPortKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Http => "std.http",
            Self::Db => "std.db",
            Self::EventBus => "std.events",
            Self::MonotonicClock => "std.time",
            Self::Decimal => "std.decimal",
            Self::Crypto => "std.crypto",
            Self::Auth => "std.auth",
        };
        f.write_str(label)
    }
}

/// Static classification of a contained host panic.
///
/// Never carries arbitrary dynamic panic payload strings so secret material
/// cannot leak through panic formatting into Zone B diagnostics or logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PanicKind {
    ExplicitPanic,
    ArithmeticOverflow,
    IndexOutOfBounds,
    UnwrapFailure,
    WorkerAborted,
    UnknownPanic,
}

/// Sanitized metadata returned when the Zone C firewall contains a host panic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainedPanicInfo {
    pub port: HostPortKind,
    pub operation: String,
    pub panic_kind: PanicKind,
    pub quarantined: bool,
}

impl fmt::Display for ContainedPanicInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "contained panic on {}::{} (kind={:?}, quarantined={})",
            self.port, self.operation, self.panic_kind, self.quarantined
        )
    }
}

impl Error for ContainedPanicInfo {}

/// Unified Zone C -> Zone B outcome envelope enforced by the panic isolation firewall.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostAdapterOutcome<T, E> {
    Ok(T),
    TypedErr(E),
    ContainedPanic(ContainedPanicInfo),
}

impl<T, E> HostAdapterOutcome<T, E> {
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Ok(_))
    }

    pub fn is_typed_err(&self) -> bool {
        matches!(self, Self::TypedErr(_))
    }

    pub fn is_contained_panic(&self) -> bool {
        matches!(self, Self::ContainedPanic(_))
    }

    pub fn ok(self) -> Option<T> {
        match self {
            Self::Ok(v) => Some(v),
            _ => None,
        }
    }

    pub fn typed_err(self) -> Option<E> {
        match self {
            Self::TypedErr(e) => Some(e),
            _ => None,
        }
    }

    pub fn contained_panic(self) -> Option<ContainedPanicInfo> {
        match self {
            Self::ContainedPanic(info) => Some(info),
            _ => None,
        }
    }

    pub fn map<U, F: FnOnce(T) -> U>(self, f: F) -> HostAdapterOutcome<U, E> {
        match self {
            Self::Ok(v) => HostAdapterOutcome::Ok(f(v)),
            Self::TypedErr(e) => HostAdapterOutcome::TypedErr(e),
            Self::ContainedPanic(info) => HostAdapterOutcome::ContainedPanic(info),
        }
    }
}

/// Classifies a caught panic payload into a static `PanicKind` without copying dynamic bytes.
fn classify_panic_payload(payload: &(dyn std::any::Any + Send)) -> PanicKind {
    let text = if let Some(s) = payload.downcast_ref::<&str>() {
        *s
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.as_str()
    } else {
        return PanicKind::UnknownPanic;
    };

    if text.contains("overflow") || text.contains("divide by zero") {
        PanicKind::ArithmeticOverflow
    } else if text.contains("index out of bounds") || text.contains("range end index") {
        PanicKind::IndexOutOfBounds
    } else if text.contains("unwrap")
        || text.contains("called `Option::")
        || text.contains("called `Result::")
    {
        PanicKind::UnwrapFailure
    } else if text.contains("worker_aborted") || text.contains("aborted") {
        PanicKind::WorkerAborted
    } else {
        PanicKind::ExplicitPanic
    }
}

/// Executes a host adapter closure inside a deterministic `catch_unwind` panic firewall.
pub fn catch_host_panic<T, E, F>(
    port: HostPortKind,
    operation: &str,
    f: F,
) -> HostAdapterOutcome<T, E>
where
    F: FnOnce() -> Result<T, E>,
{
    match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(val)) => HostAdapterOutcome::Ok(val),
        Ok(Err(err)) => HostAdapterOutcome::TypedErr(err),
        Err(payload) => HostAdapterOutcome::ContainedPanic(ContainedPanicInfo {
            port,
            operation: operation.to_string(),
            panic_kind: classify_panic_payload(payload.as_ref()),
            quarantined: true,
        }),
    }
}

// ============================================================================
// 2. Mandatory Ingress Taint Wrapper & Pure Verification Gate
// ============================================================================

/// Mandatory taint wrapper for external data leaves entering Zone B from Zone C.
///
/// The inner `payload` field is private so callers cannot bypass `verify_ingress`.
/// Intentionally omits `Serialize` and uses a redacted `Debug` implementation so
/// untrusted/sensitive payloads cannot leak before passing `verify_ingress`.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct IngressTainted<T> {
    payload: T,
    source_port: HostPortKind,
    origin_tag: String,
    received_at_ns: i128,
}

impl<T> fmt::Debug for IngressTainted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IngressTainted")
            .field("payload", &"[REDACTED_TAINTED_PAYLOAD]")
            .field("source_port", &self.source_port)
            .field("origin_tag", &self.origin_tag)
            .field("received_at_ns", &self.received_at_ns)
            .finish()
    }
}

impl<T> IngressTainted<T> {
    /// Wraps an untrusted Zone C payload with provenance metadata.
    pub fn new(
        payload: T,
        source_port: HostPortKind,
        origin_tag: impl Into<String>,
        received_at_ns: i128,
    ) -> Self {
        Self {
            payload,
            source_port,
            origin_tag: origin_tag.into(),
            received_at_ns,
        }
    }

    pub fn source_port(&self) -> HostPortKind {
        self.source_port
    }

    pub fn origin_tag(&self) -> &str {
        &self.origin_tag
    }

    pub fn received_at_ns(&self) -> i128 {
        self.received_at_ns
    }
}

/// Sealed post-verification wrapper produced exclusively by `verify_ingress`.
/// Intentionally omits `Deserialize` so callers cannot forge verified ingress values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerifiedIngress<T> {
    value: T,
    policy_id: String,
    source_port: HostPortKind,
    origin_tag: String,
    verified_at_ns: i128,
}

impl<T> VerifiedIngress<T> {
    pub fn value(&self) -> &T {
        &self.value
    }

    pub fn into_value(self) -> T {
        self.value
    }

    pub fn policy_id(&self) -> &str {
        &self.policy_id
    }

    pub fn source_port(&self) -> HostPortKind {
        self.source_port
    }

    pub fn origin_tag(&self) -> &str {
        &self.origin_tag
    }

    pub fn verified_at_ns(&self) -> i128 {
        self.verified_at_ns
    }
}

/// Typed validation error returned when `verify_ingress` rejects tainted data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum IngressPolicyError {
    EmptyPolicyId,
    DisallowedSourcePort {
        policy_id: String,
        port: HostPortKind,
    },
    PolicyRejected {
        policy_id: String,
        port: HostPortKind,
        reason: String,
    },
}

impl fmt::Display for IngressPolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPolicyId => f.write_str("ingress verification policy_id must be non-empty"),
            Self::DisallowedSourcePort { policy_id, port } => {
                write!(f, "policy '{policy_id}' forbids ingress from port {port}")
            }
            Self::PolicyRejected {
                policy_id,
                port,
                reason,
            } => write!(
                f,
                "policy '{policy_id}' rejected ingress from {port}: {reason}"
            ),
        }
    }
}

impl Error for IngressPolicyError {}

/// Pure validation gate that inspects `IngressTainted<T>` and unwraps it into `VerifiedIngress<T>`.
///
/// The validator closure receives only `&T` and must be a pure deterministic predicate.
pub fn verify_ingress<T, F>(
    tainted: IngressTainted<T>,
    policy_id: &str,
    validator: F,
) -> Result<VerifiedIngress<T>, IngressPolicyError>
where
    F: FnOnce(&T) -> Result<(), String>,
{
    if policy_id.trim().is_empty() {
        return Err(IngressPolicyError::EmptyPolicyId);
    }
    validator(&tainted.payload).map_err(|reason| IngressPolicyError::PolicyRejected {
        policy_id: policy_id.to_string(),
        port: tainted.source_port,
        reason,
    })?;
    Ok(VerifiedIngress {
        value: tainted.payload,
        policy_id: policy_id.to_string(),
        source_port: tainted.source_port,
        origin_tag: tainted.origin_tag,
        verified_at_ns: tainted.received_at_ns,
    })
}

/// Pure validation and transformation gate converting `IngressTainted<T>` into `VerifiedIngress<U>`.
pub fn verify_ingress_map<T, U, F>(
    tainted: IngressTainted<T>,
    policy_id: &str,
    allowed_port: Option<HostPortKind>,
    transformer: F,
) -> Result<VerifiedIngress<U>, IngressPolicyError>
where
    F: FnOnce(T) -> Result<U, String>,
{
    if policy_id.trim().is_empty() {
        return Err(IngressPolicyError::EmptyPolicyId);
    }
    if let Some(expected_port) = allowed_port
        && tainted.source_port != expected_port
    {
        return Err(IngressPolicyError::DisallowedSourcePort {
            policy_id: policy_id.to_string(),
            port: tainted.source_port,
        });
    }
    let source_port = tainted.source_port;
    let origin_tag = tainted.origin_tag;
    let verified_at_ns = tainted.received_at_ns;
    let value =
        transformer(tainted.payload).map_err(|reason| IngressPolicyError::PolicyRejected {
            policy_id: policy_id.to_string(),
            port: source_port,
            reason,
        })?;
    Ok(VerifiedIngress {
        value,
        policy_id: policy_id.to_string(),
        source_port,
        origin_tag,
        verified_at_ns,
    })
}

// ============================================================================
// 3. Seven Core Standard Library Host Port Contracts
// ============================================================================

// --- 3.1 HttpHostPort (`std.http` / `reqwest`) ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
    pub timeout_ms: u64,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpResponse {
    pub status_code: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HttpPortError {
    InvalidScheme(String),
    SsrfBlocked(String),
    Timeout { timeout_ms: u64 },
    TransportFailure(String),
    RouteNotFound(String),
}

impl fmt::Display for HttpPortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidScheme(u) => write!(f, "disallowed HTTP scheme in url '{u}'"),
            Self::SsrfBlocked(u) => write!(f, "SSRF gate blocked destination '{u}'"),
            Self::Timeout { timeout_ms } => {
                write!(f, "HTTP request timed out after {timeout_ms}ms")
            }
            Self::TransportFailure(msg) => write!(f, "HTTP transport failure: {msg}"),
            Self::RouteNotFound(u) => write!(f, "HTTP route not found: '{u}'"),
        }
    }
}

impl Error for HttpPortError {}

/// Zone C host port for `std.http` (production: `reqwest`).
pub trait HttpHostPort: Send {
    fn execute(
        &mut self,
        request: HttpRequest,
    ) -> Result<IngressTainted<HttpResponse>, HttpPortError>;
}

// --- 3.2 DbHostPort (`std.db` / `sqlx`) ---

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DbValue {
    Null,
    Bool(bool),
    Int64(i64),
    Text(String),
    Bytes(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbQuery {
    pub sql: String,
    pub params: Vec<DbValue>,
    pub tx_id: Option<DbTxToken>,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbRow {
    pub columns: BTreeMap<String, DbValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbQueryResult {
    pub rows: Vec<DbRow>,
    pub rows_affected: u64,
}

/// Opaque handle token for a lexical database transaction (`Db.Tx`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DbTxToken(pub u64);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DbPortError {
    ConnectionFailed(String),
    TxNotFound(u64),
    ConstraintViolation(String),
    SerializationConflict,
    QueryRejected(String),
}

impl fmt::Display for DbPortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConnectionFailed(msg) => write!(f, "database connection failed: {msg}"),
            Self::TxNotFound(id) => write!(f, "database transaction {id} not found"),
            Self::ConstraintViolation(msg) => write!(f, "database constraint violation: {msg}"),
            Self::SerializationConflict => f.write_str("database serialization conflict"),
            Self::QueryRejected(msg) => write!(f, "database query rejected: {msg}"),
        }
    }
}

impl Error for DbPortError {}

/// Zone C host port for `std.db` (production: `sqlx`).
pub trait DbHostPort: Send {
    fn begin_tx(&mut self) -> Result<DbTxToken, DbPortError>;
    fn query(&mut self, query: DbQuery) -> Result<IngressTainted<DbQueryResult>, DbPortError>;
    fn commit_tx(&mut self, tx: DbTxToken) -> Result<(), DbPortError>;
    fn rollback_tx(&mut self, tx: DbTxToken) -> Result<(), DbPortError>;
}

// --- 3.3 EventBusHostPort (`std.events` / `rdkafka`) ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub topic: String,
    pub partition_key: String,
    pub payload: Vec<u8>,
    pub headers: BTreeMap<String, String>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventPublishReceipt {
    pub topic: String,
    pub partition: u32,
    pub offset: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolledEvent {
    pub topic: String,
    pub partition: u32,
    pub offset: u64,
    pub partition_key: String,
    pub payload: Vec<u8>,
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventBusPortError {
    InvalidTopic(String),
    BrokerUnavailable(String),
    PayloadTooLarge { actual: usize, max: usize },
    DuplicateIdempotencyKey(String),
}

impl fmt::Display for EventBusPortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTopic(t) => write!(f, "invalid event bus topic '{t}'"),
            Self::BrokerUnavailable(msg) => write!(f, "event bus broker unavailable: {msg}"),
            Self::PayloadTooLarge { actual, max } => {
                write!(f, "event payload {actual} bytes exceeds max {max} bytes")
            }
            Self::DuplicateIdempotencyKey(k) => {
                write!(f, "duplicate event idempotency key '{k}'")
            }
        }
    }
}

impl Error for EventBusPortError {}

/// Zone C host port for `std.events` (production: `rdkafka`).
pub trait EventBusHostPort: Send {
    fn publish(&mut self, event: EventEnvelope) -> Result<EventPublishReceipt, EventBusPortError>;
    fn poll(
        &mut self,
        topic: &str,
        max_records: usize,
    ) -> Result<Vec<IngressTainted<PolledEvent>>, EventBusPortError>;
}

// --- 3.4 MonotonicClockPort (`std.time` / `jiff`) ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct MonotonicInstantNs(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct UtcTimestampNs(pub i128);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClockPortError {
    MonotonicRegression { previous_ns: u64, observed_ns: u64 },
    SkewLimitExceeded { skew_ms: i64, limit_ms: i64 },
    Overflow,
}

impl fmt::Display for ClockPortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MonotonicRegression {
                previous_ns,
                observed_ns,
            } => write!(
                f,
                "monotonic clock regressed from {previous_ns}ns to {observed_ns}ns"
            ),
            Self::SkewLimitExceeded { skew_ms, limit_ms } => {
                write!(f, "clock skew {skew_ms}ms exceeds limit {limit_ms}ms")
            }
            Self::Overflow => f.write_str("clock timestamp arithmetic overflow"),
        }
    }
}

impl Error for ClockPortError {}

/// Zone C host port for `std.time` (production: `jiff`).
pub trait MonotonicClockPort: Send {
    fn now_monotonic_ns(&mut self) -> Result<MonotonicInstantNs, ClockPortError>;
    fn now_utc_ns(&mut self) -> Result<UtcTimestampNs, ClockPortError>;
    fn advance_ns(&mut self, delta_ns: u64) -> Result<MonotonicInstantNs, ClockPortError>;
}

// --- 3.5 DecimalHostPort (`std.decimal` / `rust_decimal`) ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RoundingMode {
    HalfEven,
    Truncate,
    Floor,
    Ceil,
}

/// Exact scaled integer decimal (`value = mantissa * 10^(-scale)`), zero floating-point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FixedDecimal {
    pub mantissa: i128,
    pub scale: u32,
}

impl FixedDecimal {
    pub const fn new(mantissa: i128, scale: u32) -> Self {
        Self { mantissa, scale }
    }

    /// Formats the decimal canonically with exact scale digits.
    pub fn format_canonical(&self) -> String {
        let neg = self.mantissa < 0;
        let abs = self.mantissa.unsigned_abs();
        let sign = if neg && abs != 0 { "-" } else { "" };
        if self.scale == 0 {
            return format!("{sign}{abs}");
        }
        let digits = abs.to_string();
        let scale_usize = self.scale as usize;
        if digits.len() <= scale_usize {
            let zeros = "0".repeat(scale_usize - digits.len());
            format!("{sign}0.{zeros}{digits}")
        } else {
            let split = digits.len().saturating_sub(scale_usize);
            let int_part = digits.get(..split).unwrap_or("");
            let frac_part = digits.get(split..).unwrap_or("");
            format!("{sign}{int_part}.{frac_part}")
        }
    }
}

impl fmt::Display for FixedDecimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format_canonical())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecimalPortError {
    InvalidFormat(String),
    ScaleOutOfRange(u32),
    Overflow,
    DivisionByZero,
}

impl fmt::Display for DecimalPortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFormat(raw) => write!(f, "invalid decimal literal '{raw}'"),
            Self::ScaleOutOfRange(s) => {
                write!(f, "decimal scale {s} exceeds maximum {MAX_DECIMAL_SCALE}")
            }
            Self::Overflow => f.write_str("exact decimal arithmetic overflow"),
            Self::DivisionByZero => f.write_str("decimal division by zero"),
        }
    }
}

impl Error for DecimalPortError {}

/// Zone C host port for `std.decimal` (production: `rust_decimal`).
pub trait DecimalHostPort: Send {
    fn parse(&self, raw: &str) -> Result<FixedDecimal, DecimalPortError>;
    fn add(&self, lhs: FixedDecimal, rhs: FixedDecimal) -> Result<FixedDecimal, DecimalPortError>;
    fn sub(&self, lhs: FixedDecimal, rhs: FixedDecimal) -> Result<FixedDecimal, DecimalPortError>;
    fn mul(&self, lhs: FixedDecimal, rhs: FixedDecimal) -> Result<FixedDecimal, DecimalPortError>;
    fn div(
        &self,
        lhs: FixedDecimal,
        rhs: FixedDecimal,
        target_scale: u32,
        mode: RoundingMode,
    ) -> Result<FixedDecimal, DecimalPortError>;
}

// --- 3.6 CryptoHostPort (`std.crypto` / `blake3`, `sha2`, `subtle`) ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HashAlgorithm {
    Blake3,
    Sha256,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CryptoDigest {
    pub algorithm: HashAlgorithm,
    pub bytes: [u8; 32],
}

impl CryptoDigest {
    #[inline]
    pub fn to_hex(&self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(64);
        for b in self.bytes {
            if let Some(&hi) = HEX.get(usize::from(b >> 4)) {
                out.push(char::from(hi));
            }
            if let Some(&lo) = HEX.get(usize::from(b & 0x0f)) {
                out.push(char::from(lo));
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CryptoPortError {
    EmptyKey,
    DomainTooLong { actual: usize, max: usize },
}

impl fmt::Display for CryptoPortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyKey => f.write_str("keyed MAC requires a non-empty key"),
            Self::DomainTooLong { actual, max } => {
                write!(
                    f,
                    "crypto domain tag {actual} bytes exceeds max {max} bytes"
                )
            }
        }
    }
}

impl Error for CryptoPortError {}

/// Zone C host port for `std.crypto` (production: `blake3`, `sha2`, `subtle`).
pub trait CryptoHostPort: Send {
    fn hash(
        &self,
        algorithm: HashAlgorithm,
        domain: &str,
        data: &[u8],
    ) -> Result<CryptoDigest, CryptoPortError>;
    fn keyed_mac(
        &self,
        algorithm: HashAlgorithm,
        key: &[u8],
        data: &[u8],
    ) -> Result<CryptoDigest, CryptoPortError>;
    fn constant_time_eq(&self, lhs: &[u8], rhs: &[u8]) -> bool;
}

// --- 3.7 AuthHostPort (`std.auth` / `jsonwebtoken`, `rustls`) ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthClaims {
    pub subject: String,
    pub issuer: String,
    pub audience: String,
    pub scopes: BTreeSet<String>,
    pub issued_at_s: i64,
    pub expires_at_s: i64,
    pub jti: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlsPeerIdentity {
    pub common_name: String,
    pub spiffe_id: Option<String>,
    pub cert_fingerprint_hex: String,
    pub protocol_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthPortError {
    InvalidTokenFormat,
    SignatureMismatch,
    AudienceMismatch { expected: String, actual: String },
    TokenExpired { expired_at_s: i64, now_s: i64 },
    RevokedToken(String),
    UntrustedPeerCert(String),
}

impl fmt::Display for AuthPortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTokenFormat => f.write_str("invalid JWT token format"),
            Self::SignatureMismatch => f.write_str("JWT signature verification failed"),
            Self::AudienceMismatch { expected, actual } => {
                write!(
                    f,
                    "JWT audience mismatch: expected '{expected}', got '{actual}'"
                )
            }
            Self::TokenExpired {
                expired_at_s,
                now_s,
            } => write!(f, "JWT expired at {expired_at_s}s (now={now_s}s)"),
            Self::RevokedToken(jti) => write!(f, "JWT jti '{jti}' has been revoked"),
            Self::UntrustedPeerCert(cn) => write!(f, "untrusted TLS peer certificate for '{cn}'"),
        }
    }
}

impl Error for AuthPortError {}

/// Zone C host port for `std.auth` (production: `jsonwebtoken`, `rustls`).
pub trait AuthHostPort: Send {
    fn verify_jwt(
        &mut self,
        token: &str,
        expected_audience: &str,
        now_s: i64,
    ) -> Result<IngressTainted<AuthClaims>, AuthPortError>;
    fn verify_tls_peer(
        &mut self,
        cert_der: &[u8],
        expected_cn: &str,
    ) -> Result<IngressTainted<TlsPeerIdentity>, AuthPortError>;
}

// ============================================================================
// 4. ZoneCHostAdapterRegistry (Unified 7-Port Firewall & Quarantine Runtime)
// ============================================================================

/// Deterministic audit counters for the Zone C panic firewall.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirewallTelemetry {
    pub total_calls: u64,
    pub ok_calls: u64,
    pub typed_err_calls: u64,
    pub contained_panics: u64,
    pub auto_rollbacks_on_panic: u64,
    pub panic_counts_by_port: BTreeMap<HostPortKind, u64>,
    pub quarantined_ports: BTreeSet<HostPortKind>,
}

/// Unified Zone C host adapter registry wrapping all 7 standard-library ports
/// behind a deterministic `catch_unwind` panic-isolation firewall.
pub struct ZoneCHostAdapterRegistry {
    http: Box<dyn HttpHostPort>,
    db: Box<dyn DbHostPort>,
    events: Box<dyn EventBusHostPort>,
    clock: Box<dyn MonotonicClockPort>,
    decimal: Box<dyn DecimalHostPort>,
    crypto: Box<dyn CryptoHostPort>,
    auth: Box<dyn AuthHostPort>,
    telemetry: FirewallTelemetry,
}

impl ZoneCHostAdapterRegistry {
    /// Constructs a registry from explicit implementations of all 7 Zone C host ports.
    pub fn new(
        http: Box<dyn HttpHostPort>,
        db: Box<dyn DbHostPort>,
        events: Box<dyn EventBusHostPort>,
        clock: Box<dyn MonotonicClockPort>,
        decimal: Box<dyn DecimalHostPort>,
        crypto: Box<dyn CryptoHostPort>,
        auth: Box<dyn AuthHostPort>,
    ) -> Self {
        Self {
            http,
            db,
            events,
            clock,
            decimal,
            crypto,
            auth,
            telemetry: FirewallTelemetry::default(),
        }
    }

    /// Constructs a registry where all 7 ports share a single deterministic `SimHostAdapter`.
    pub fn from_sim(sim: SimHostAdapter) -> Self {
        Self::new(
            Box::new(sim.clone()),
            Box::new(sim.clone()),
            Box::new(sim.clone()),
            Box::new(sim.clone()),
            Box::new(sim.clone()),
            Box::new(sim.clone()),
            Box::new(sim),
        )
    }

    pub fn telemetry(&self) -> &FirewallTelemetry {
        &self.telemetry
    }

    pub fn is_port_quarantined(&self, port: HostPortKind) -> bool {
        self.telemetry.quarantined_ports.contains(&port)
    }

    pub fn clear_port_quarantine(&mut self, port: HostPortKind) {
        self.telemetry.quarantined_ports.remove(&port);
    }

    fn record_outcome<T, E>(&mut self, port: HostPortKind, outcome: &HostAdapterOutcome<T, E>) {
        self.telemetry.total_calls += 1;
        match outcome {
            HostAdapterOutcome::Ok(_) => self.telemetry.ok_calls += 1,
            HostAdapterOutcome::TypedErr(_) => self.telemetry.typed_err_calls += 1,
            HostAdapterOutcome::ContainedPanic(_) => {
                self.telemetry.contained_panics += 1;
                *self.telemetry.panic_counts_by_port.entry(port).or_insert(0) += 1;
                self.telemetry.quarantined_ports.insert(port);
            }
        }
    }

    // --- Port 1: std.http ---

    pub fn http_execute(
        &mut self,
        request: HttpRequest,
    ) -> HostAdapterOutcome<IngressTainted<HttpResponse>, HttpPortError> {
        let http = &mut self.http;
        let outcome = catch_host_panic(HostPortKind::Http, "execute", || http.execute(request));
        self.record_outcome(HostPortKind::Http, &outcome);
        outcome
    }

    // --- Port 2: std.db ---

    pub fn db_begin_tx(&mut self) -> HostAdapterOutcome<DbTxToken, DbPortError> {
        let db = &mut self.db;
        let outcome = catch_host_panic(HostPortKind::Db, "begin_tx", || db.begin_tx());
        self.record_outcome(HostPortKind::Db, &outcome);
        outcome
    }

    /// Executes a database query under the panic firewall.
    ///
    /// If the query panics while bound to an active `DbTxToken`, the firewall
    /// automatically invokes a quarantined rollback on that transaction token.
    pub fn db_query(
        &mut self,
        query: DbQuery,
    ) -> HostAdapterOutcome<IngressTainted<DbQueryResult>, DbPortError> {
        let tx_token = query.tx_id;
        let outcome = {
            let db = &mut self.db;
            catch_host_panic(HostPortKind::Db, "query", || db.query(query))
        };
        if outcome.is_contained_panic()
            && let Some(tx) = tx_token
        {
            let db = &mut self.db;
            let _ = catch_host_panic(HostPortKind::Db, "quarantine_rollback", || {
                db.rollback_tx(tx)
            });
            self.telemetry.auto_rollbacks_on_panic += 1;
        }
        self.record_outcome(HostPortKind::Db, &outcome);
        outcome
    }

    pub fn db_commit_tx(&mut self, tx: DbTxToken) -> HostAdapterOutcome<(), DbPortError> {
        let db = &mut self.db;
        let outcome = catch_host_panic(HostPortKind::Db, "commit_tx", || db.commit_tx(tx));
        self.record_outcome(HostPortKind::Db, &outcome);
        outcome
    }

    pub fn db_rollback_tx(&mut self, tx: DbTxToken) -> HostAdapterOutcome<(), DbPortError> {
        let db = &mut self.db;
        let outcome = catch_host_panic(HostPortKind::Db, "rollback_tx", || db.rollback_tx(tx));
        self.record_outcome(HostPortKind::Db, &outcome);
        outcome
    }

    // --- Port 3: std.events ---

    pub fn events_publish(
        &mut self,
        event: EventEnvelope,
    ) -> HostAdapterOutcome<EventPublishReceipt, EventBusPortError> {
        let events = &mut self.events;
        let outcome = catch_host_panic(HostPortKind::EventBus, "publish", || events.publish(event));
        self.record_outcome(HostPortKind::EventBus, &outcome);
        outcome
    }

    pub fn events_poll(
        &mut self,
        topic: &str,
        max_records: usize,
    ) -> HostAdapterOutcome<Vec<IngressTainted<PolledEvent>>, EventBusPortError> {
        let events = &mut self.events;
        let outcome = catch_host_panic(HostPortKind::EventBus, "poll", || {
            events.poll(topic, max_records)
        });
        self.record_outcome(HostPortKind::EventBus, &outcome);
        outcome
    }

    // --- Port 4: std.time ---

    pub fn clock_now_monotonic_ns(
        &mut self,
    ) -> HostAdapterOutcome<MonotonicInstantNs, ClockPortError> {
        let clock = &mut self.clock;
        let outcome = catch_host_panic(HostPortKind::MonotonicClock, "now_monotonic_ns", || {
            clock.now_monotonic_ns()
        });
        self.record_outcome(HostPortKind::MonotonicClock, &outcome);
        outcome
    }

    pub fn clock_now_utc_ns(&mut self) -> HostAdapterOutcome<UtcTimestampNs, ClockPortError> {
        let clock = &mut self.clock;
        let outcome = catch_host_panic(HostPortKind::MonotonicClock, "now_utc_ns", || {
            clock.now_utc_ns()
        });
        self.record_outcome(HostPortKind::MonotonicClock, &outcome);
        outcome
    }

    pub fn clock_advance_ns(
        &mut self,
        delta_ns: u64,
    ) -> HostAdapterOutcome<MonotonicInstantNs, ClockPortError> {
        let clock = &mut self.clock;
        let outcome = catch_host_panic(HostPortKind::MonotonicClock, "advance_ns", || {
            clock.advance_ns(delta_ns)
        });
        self.record_outcome(HostPortKind::MonotonicClock, &outcome);
        outcome
    }

    // --- Port 5: std.decimal ---

    pub fn decimal_parse(
        &mut self,
        raw: &str,
    ) -> HostAdapterOutcome<FixedDecimal, DecimalPortError> {
        let decimal = &self.decimal;
        let outcome = catch_host_panic(HostPortKind::Decimal, "parse", || decimal.parse(raw));
        self.record_outcome(HostPortKind::Decimal, &outcome);
        outcome
    }

    pub fn decimal_add(
        &mut self,
        lhs: FixedDecimal,
        rhs: FixedDecimal,
    ) -> HostAdapterOutcome<FixedDecimal, DecimalPortError> {
        let decimal = &self.decimal;
        let outcome = catch_host_panic(HostPortKind::Decimal, "add", || decimal.add(lhs, rhs));
        self.record_outcome(HostPortKind::Decimal, &outcome);
        outcome
    }

    pub fn decimal_sub(
        &mut self,
        lhs: FixedDecimal,
        rhs: FixedDecimal,
    ) -> HostAdapterOutcome<FixedDecimal, DecimalPortError> {
        let decimal = &self.decimal;
        let outcome = catch_host_panic(HostPortKind::Decimal, "sub", || decimal.sub(lhs, rhs));
        self.record_outcome(HostPortKind::Decimal, &outcome);
        outcome
    }

    pub fn decimal_mul(
        &mut self,
        lhs: FixedDecimal,
        rhs: FixedDecimal,
    ) -> HostAdapterOutcome<FixedDecimal, DecimalPortError> {
        let decimal = &self.decimal;
        let outcome = catch_host_panic(HostPortKind::Decimal, "mul", || decimal.mul(lhs, rhs));
        self.record_outcome(HostPortKind::Decimal, &outcome);
        outcome
    }

    pub fn decimal_div(
        &mut self,
        lhs: FixedDecimal,
        rhs: FixedDecimal,
        target_scale: u32,
        mode: RoundingMode,
    ) -> HostAdapterOutcome<FixedDecimal, DecimalPortError> {
        let decimal = &self.decimal;
        let outcome = catch_host_panic(HostPortKind::Decimal, "div", || {
            decimal.div(lhs, rhs, target_scale, mode)
        });
        self.record_outcome(HostPortKind::Decimal, &outcome);
        outcome
    }

    // --- Port 6: std.crypto ---

    pub fn crypto_hash(
        &mut self,
        algorithm: HashAlgorithm,
        domain: &str,
        data: &[u8],
    ) -> HostAdapterOutcome<CryptoDigest, CryptoPortError> {
        let crypto = &self.crypto;
        let outcome = catch_host_panic(HostPortKind::Crypto, "hash", || {
            crypto.hash(algorithm, domain, data)
        });
        self.record_outcome(HostPortKind::Crypto, &outcome);
        outcome
    }

    pub fn crypto_keyed_mac(
        &mut self,
        algorithm: HashAlgorithm,
        key: &[u8],
        data: &[u8],
    ) -> HostAdapterOutcome<CryptoDigest, CryptoPortError> {
        let crypto = &self.crypto;
        let outcome = catch_host_panic(HostPortKind::Crypto, "keyed_mac", || {
            crypto.keyed_mac(algorithm, key, data)
        });
        self.record_outcome(HostPortKind::Crypto, &outcome);
        outcome
    }

    pub fn crypto_constant_time_eq(
        &mut self,
        lhs: &[u8],
        rhs: &[u8],
    ) -> HostAdapterOutcome<bool, CryptoPortError> {
        let crypto = &self.crypto;
        let outcome = catch_host_panic(HostPortKind::Crypto, "constant_time_eq", || {
            Ok(crypto.constant_time_eq(lhs, rhs))
        });
        self.record_outcome(HostPortKind::Crypto, &outcome);
        outcome
    }

    // --- Port 7: std.auth ---

    pub fn auth_verify_jwt(
        &mut self,
        token: &str,
        expected_audience: &str,
        now_s: i64,
    ) -> HostAdapterOutcome<IngressTainted<AuthClaims>, AuthPortError> {
        let auth = &mut self.auth;
        let outcome = catch_host_panic(HostPortKind::Auth, "verify_jwt", || {
            auth.verify_jwt(token, expected_audience, now_s)
        });
        self.record_outcome(HostPortKind::Auth, &outcome);
        outcome
    }

    pub fn auth_verify_tls_peer(
        &mut self,
        cert_der: &[u8],
        expected_cn: &str,
    ) -> HostAdapterOutcome<IngressTainted<TlsPeerIdentity>, AuthPortError> {
        let auth = &mut self.auth;
        let outcome = catch_host_panic(HostPortKind::Auth, "verify_tls_peer", || {
            auth.verify_tls_peer(cert_der, expected_cn)
        });
        self.record_outcome(HostPortKind::Auth, &outcome);
        outcome
    }
}
