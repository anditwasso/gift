// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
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

use crate::{BelnapVoucherState, EffectTier, ProbeResult, VoucherLedger};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Mutex};

const FNV1A_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01B3;
const MAX_DECIMAL_SCALE: u32 = 28;
const MAX_EVENT_PAYLOAD_BYTES: usize = 1024 * 1024;
pub const MAX_HTTP_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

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

// ============================================================================
// 5. Deterministic SplitMix64 & Pure Crypto / Decimal Kernels
// ============================================================================

/// Bit-exact SplitMix64 PRNG matching `dst_1000_harness::SplitMix64`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimSplitMix64 {
    state: u64,
}

impl SimSplitMix64 {
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    pub fn next_range(&mut self, upper_exclusive: u64) -> u64 {
        if upper_exclusive <= 1 {
            return 0;
        }
        self.next_u64() % upper_exclusive
    }

    #[inline]
    pub fn chance_bps(&mut self, bps: u16) -> bool {
        if bps == 0 {
            return false;
        }
        if bps >= 10_000 {
            return true;
        }
        self.next_range(10_000) < u64::from(bps)
    }

    pub const fn state(&self) -> u64 {
        self.state
    }
}

#[inline]
fn fnv1a_mix_u64(mut acc: u64, word: u64) -> u64 {
    for b in word.to_le_bytes() {
        acc ^= u64::from(b);
        acc = acc.wrapping_mul(FNV1A_PRIME);
    }
    acc
}

#[inline]
fn fnv1a_mix_bytes(mut acc: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        acc ^= u64::from(b);
        acc = acc.wrapping_mul(FNV1A_PRIME);
    }
    acc
}

/// Pure safe FIPS 180-4 SHA-256 implementation (zero external crate deps, zero floats).
fn sha256_bytes(input: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    let mut state: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((input.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(input);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (word, &bytes) in w.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(bytes);
        }
        for i in 16..64 {
            let w15 = w.get(i - 15).copied().unwrap_or(0);
            let w2 = w.get(i - 2).copied().unwrap_or(0);
            let w16 = w.get(i - 16).copied().unwrap_or(0);
            let w7 = w.get(i - 7).copied().unwrap_or(0);
            let s0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
            let s1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
            if let Some(slot) = w.get_mut(i) {
                *slot = w16.wrapping_add(s0).wrapping_add(w7).wrapping_add(s1);
            }
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for (&k_i, &w_i) in K.iter().zip(w.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k_i)
                .wrapping_add(w_i);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        for (s, delta) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(delta);
        }
    }

    let mut out = [0u8; 32];
    for (slot, word) in out.chunks_exact_mut(4).zip(state.iter()) {
        slot.copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn pow10_i128(exp: u32) -> Result<i128, DecimalPortError> {
    let mut acc: i128 = 1;
    for _ in 0..exp {
        acc = acc.checked_mul(10).ok_or(DecimalPortError::Overflow)?;
    }
    Ok(acc)
}

fn pow10_u128(exp: u32) -> Result<u128, DecimalPortError> {
    let mut acc: u128 = 1;
    for _ in 0..exp {
        acc = acc.checked_mul(10).ok_or(DecimalPortError::Overflow)?;
    }
    Ok(acc)
}

fn align_decimals(
    lhs: FixedDecimal,
    rhs: FixedDecimal,
) -> Result<(i128, i128, u32), DecimalPortError> {
    if lhs.scale > MAX_DECIMAL_SCALE {
        return Err(DecimalPortError::ScaleOutOfRange(lhs.scale));
    }
    if rhs.scale > MAX_DECIMAL_SCALE {
        return Err(DecimalPortError::ScaleOutOfRange(rhs.scale));
    }
    if lhs.scale == rhs.scale {
        return Ok((lhs.mantissa, rhs.mantissa, lhs.scale));
    }
    if lhs.scale < rhs.scale {
        let factor = pow10_i128(rhs.scale - lhs.scale)?;
        let scaled = lhs
            .mantissa
            .checked_mul(factor)
            .ok_or(DecimalPortError::Overflow)?;
        Ok((scaled, rhs.mantissa, rhs.scale))
    } else {
        let factor = pow10_i128(lhs.scale - rhs.scale)?;
        let scaled = rhs
            .mantissa
            .checked_mul(factor)
            .ok_or(DecimalPortError::Overflow)?;
        Ok((lhs.mantissa, scaled, lhs.scale))
    }
}

fn u128_to_signed_i128(mag: u128, negative: bool) -> Result<i128, DecimalPortError> {
    let max_pos = i128::MAX as u128;
    if !negative {
        if mag <= max_pos {
            Ok(mag as i128)
        } else {
            Err(DecimalPortError::Overflow)
        }
    } else if mag == 0 {
        Ok(0)
    } else if mag <= max_pos {
        Ok(-(mag as i128))
    } else if mag == max_pos + 1 {
        Ok(i128::MIN)
    } else {
        Err(DecimalPortError::Overflow)
    }
}

// ============================================================================
// 6. SimHostAdapter (100% Deterministic DST Parity Implementation)
// ============================================================================

/// Fault injection schedule (in basis points `0..=10_000`) for `SimHostAdapter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimFaultConfig {
    pub http_timeout_bps: u16,
    pub db_conflict_bps: u16,
    pub event_drop_bps: u16,
    pub clock_skew_bps: u16,
    pub panic_fault_bps: u16,
    pub max_clock_skew_ms: i64,
}

impl Default for SimFaultConfig {
    fn default() -> Self {
        Self {
            http_timeout_bps: 0,
            db_conflict_bps: 0,
            event_drop_bps: 0,
            clock_skew_bps: 0,
            panic_fault_bps: 0,
            max_clock_skew_ms: 5_000,
        }
    }
}

impl SimFaultConfig {
    /// Chaos profile aligned with `dst_1000_harness::FaultSchedule::default()`.
    pub const fn dst_chaos() -> Self {
        Self {
            http_timeout_bps: 1_200,
            db_conflict_bps: 1_000,
            event_drop_bps: 1_500,
            clock_skew_bps: 1_800,
            panic_fault_bps: 600,
            max_clock_skew_ms: 5_000,
        }
    }
}

#[derive(Debug, Clone)]
struct SimTxState {
    staged_rows: BTreeMap<String, Vec<DbRow>>,
}

#[derive(Debug, Clone)]
struct SimHostState {
    rng: SimSplitMix64,
    faults: SimFaultConfig,
    monotonic_ns: u64,
    utc_ns: i128,
    http_routes: BTreeMap<HttpMethod, BTreeMap<String, HttpResponse>>,
    http_allow_plain_http: bool,
    db_tables: BTreeMap<String, Vec<DbRow>>,
    active_txs: BTreeMap<u64, SimTxState>,
    next_tx_id: u64,
    event_topics: BTreeMap<String, Vec<PolledEvent>>,
    event_read_cursors: BTreeMap<String, usize>,
    seen_event_keys: BTreeSet<String>,
    jwt_registry: BTreeMap<String, AuthClaims>,
    revoked_jtis: BTreeSet<String>,
    tls_peers: BTreeMap<Vec<u8>, TlsPeerIdentity>,
    op_count: u64,
    trace_digest: u64,
}

impl SimHostState {
    fn new(seed: u64, faults: SimFaultConfig) -> Self {
        Self {
            rng: SimSplitMix64::new(seed),
            faults,
            monotonic_ns: 1_000_000,
            utc_ns: 1_700_000_000_000_000_000,
            http_routes: BTreeMap::new(),
            http_allow_plain_http: false,
            db_tables: BTreeMap::new(),
            active_txs: BTreeMap::new(),
            next_tx_id: 1,
            event_topics: BTreeMap::new(),
            event_read_cursors: BTreeMap::new(),
            seen_event_keys: BTreeSet::new(),
            jwt_registry: BTreeMap::new(),
            revoked_jtis: BTreeSet::new(),
            tls_peers: BTreeMap::new(),
            op_count: 0,
            trace_digest: FNV1A_OFFSET_BASIS,
        }
    }

    fn record_trace(&mut self, tag: u64, detail: &[u8]) {
        self.op_count += 1;
        self.trace_digest = fnv1a_mix_u64(self.trace_digest, tag);
        self.trace_digest = fnv1a_mix_u64(self.trace_digest, self.monotonic_ns);
        self.trace_digest = fnv1a_mix_bytes(self.trace_digest, detail);
    }

    fn should_inject_panic(&mut self) -> bool {
        self.rng.chance_bps(self.faults.panic_fault_bps)
    }
}

/// 100% deterministic simulation adapter implementing all 7 Zone C host ports.
///
/// Cloning `SimHostAdapter` shares the same underlying deterministic simulation state,
/// allowing `ZoneCHostAdapterRegistry::from_sim(sim)` to coordinate clock, faults,
/// storage, and trace digests across all 7 ports with exact DST replay parity.
#[derive(Debug, Clone)]
pub struct SimHostAdapter {
    inner: Arc<Mutex<SimHostState>>,
}

impl SimHostAdapter {
    pub fn new(seed: u64, faults: SimFaultConfig) -> Self {
        Self {
            inner: Arc::new(Mutex::new(SimHostState::new(seed, faults))),
        }
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, SimHostState> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Registers a deterministic HTTP response for `(method, url)`.
    pub fn register_http_route(
        &self,
        method: HttpMethod,
        url: impl Into<String>,
        response: HttpResponse,
    ) {
        let mut st = self.lock_state();
        st.http_routes
            .entry(method)
            .or_default()
            .insert(url.into(), response);
    }

    /// Configures whether plain `http://` URLs are accepted in simulation (defaults to `false`).
    pub fn set_allow_plain_http(&self, allow: bool) {
        let mut st = self.lock_state();
        st.http_allow_plain_http = allow;
    }

    /// Seeds initial rows for a simulated database table.
    pub fn seed_db_table(&self, table: impl Into<String>, rows: Vec<DbRow>) {
        let mut st = self.lock_state();
        st.db_tables.insert(table.into(), rows);
    }

    /// Registers a valid JWT token string and its corresponding claims.
    pub fn register_jwt(&self, token: impl Into<String>, claims: AuthClaims) {
        let mut st = self.lock_state();
        st.jwt_registry.insert(token.into(), claims);
    }

    /// Revokes a JWT by its `jti`.
    pub fn revoke_jti(&self, jti: impl Into<String>) {
        let mut st = self.lock_state();
        st.revoked_jtis.insert(jti.into());
    }

    /// Registers a trusted TLS peer certificate (DER bytes -> identity).
    pub fn register_tls_peer(&self, cert_der: Vec<u8>, identity: TlsPeerIdentity) {
        let mut st = self.lock_state();
        st.tls_peers.insert(cert_der, identity);
    }

    /// Returns the number of active uncommitted database transactions.
    pub fn active_tx_count(&self) -> usize {
        self.lock_state().active_txs.len()
    }

    /// Returns the cumulative deterministic trace digest across all port operations.
    pub fn trace_digest(&self) -> u64 {
        self.lock_state().trace_digest
    }

    /// Returns the total simulated operations recorded on this adapter.
    pub fn op_count(&self) -> u64 {
        self.lock_state().op_count
    }

    /// Returns the current SplitMix64 internal state word.
    pub fn rng_state(&self) -> u64 {
        self.lock_state().rng.state()
    }
}

#[inline]
fn is_blocked_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let [o0, o1, ..] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || o0 == 0
        || (o0 == 100 && (o1 & 0b1100_0000) == 64)
}

#[inline]
fn is_blocked_ipv6(ip: std::net::Ipv6Addr) -> bool {
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return true;
    }
    let [seg0, seg1, seg2, seg3, seg4, seg5, ..] = ip.segments();
    // Unique local (fc00::/7), link-local (fe80::/10), deprecated site-local (fec0::/10)
    if (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80 || (seg0 & 0xffc0) == 0xfec0 {
        return true;
    }
    // NAT64 well-known prefix (64:ff9b::/96) and local-use prefix (64:ff9b:1::/48)
    if seg0 == 0x0064
        && seg1 == 0xff9b
        && ((seg2 == 0 && seg3 == 0 && seg4 == 0 && seg5 == 0) || seg2 == 0x0001)
    {
        return true;
    }
    // 6to4 (2002::/16) and Teredo (2001::/32)
    if seg0 == 0x2002 || (seg0 == 0x2001 && seg1 == 0x0000) {
        return true;
    }
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_blocked_ipv4(v4);
    }
    if let Some(v4) = ip.to_ipv4() {
        return is_blocked_ipv4(v4);
    }
    false
}

#[inline]
fn is_numeric_label(label: &str) -> bool {
    if label.is_empty() {
        return false;
    }
    if let Some(hex) = label
        .strip_prefix("0x")
        .or_else(|| label.strip_prefix("0X"))
    {
        !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit())
    } else {
        label.bytes().all(|b| b.is_ascii_digit())
    }
}

#[inline]
fn is_obfuscated_ip_host(host: &str) -> bool {
    // Any single-integer or multi-part all-numeric/octal/hex IPv4 literal
    // that failed strict decimal `Ipv4Addr` parsing (e.g. `2130706433`,
    // `0x7f000001`, `0177.0.0.1`, `017700000001`, `127.1`) is blocked.
    let mut count = 0usize;
    for part in host.split('.') {
        count += 1;
        if count > 4 || !is_numeric_label(part) {
            return false;
        }
    }
    count > 0
}

#[inline]
fn eq_or_subdomain_ignore_ascii_case(host: &str, domain: &str) -> bool {
    if host.len() == domain.len() {
        host.eq_ignore_ascii_case(domain)
    } else if host.len() > domain.len() {
        let split = host.len() - domain.len();
        host.as_bytes().get(split - 1).copied() == Some(b'.')
            && host
                .as_bytes()
                .get(split..)
                .is_some_and(|suffix| suffix.eq_ignore_ascii_case(domain.as_bytes()))
    } else {
        false
    }
}

fn is_ssrf_blocked_url(url: &str) -> bool {
    if url
        .bytes()
        .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return true;
    }
    let bytes = url.as_bytes();
    let after_scheme = if bytes
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"https://"))
    {
        url.get(8..).unwrap_or("")
    } else if bytes
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"http://"))
    {
        url.get(7..).unwrap_or("")
    } else {
        return true;
    };
    let authority = after_scheme
        .split(['/', '?', '#', '\\'])
        .next()
        .unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return true;
    }

    if authority.starts_with('[') {
        let Some(close_idx) = authority.find(']') else {
            return true;
        };
        let Some(ipv6_str) = authority.get(1..close_idx) else {
            return true;
        };
        let Some(rest) = authority.get(close_idx + 1..) else {
            return true;
        };
        if !rest.is_empty() {
            match rest.strip_prefix(':') {
                Some(port_str) if !port_str.is_empty() && port_str.parse::<u16>().is_ok() => {}
                _ => return true,
            }
        }
        if ipv6_str.is_empty() || ipv6_str.contains('%') {
            return true;
        }
        return match ipv6_str.parse::<std::net::Ipv6Addr>() {
            Ok(v6) => is_blocked_ipv6(v6),
            Err(_) => true,
        };
    }

    if authority.contains('[') || authority.contains(']') {
        return true;
    }

    let host = match authority.rsplit_once(':') {
        Some((h, port_str)) => {
            if h.contains(':') || port_str.is_empty() || port_str.parse::<u16>().is_err() {
                return true;
            }
            h
        }
        None => authority,
    };

    let host_clean = host.trim_end_matches('.');
    if host_clean.is_empty()
        || eq_or_subdomain_ignore_ascii_case(host_clean, "localhost")
        || host_clean.eq_ignore_ascii_case("localhost.localdomain")
        || eq_or_subdomain_ignore_ascii_case(host_clean, "metadata.google.internal")
        || eq_or_subdomain_ignore_ascii_case(host_clean, "metadata.goog")
        || eq_or_subdomain_ignore_ascii_case(host_clean, "instance-data")
    {
        return true;
    }

    if let Ok(v4) = host_clean.parse::<std::net::Ipv4Addr>() {
        return is_blocked_ipv4(v4);
    }

    is_obfuscated_ip_host(host_clean)
}

impl HttpHostPort for SimHostAdapter {
    fn execute(
        &mut self,
        request: HttpRequest,
    ) -> Result<IngressTainted<HttpResponse>, HttpPortError> {
        let (inject_panic, result) = {
            let mut st = self.lock_state();
            st.monotonic_ns = st.monotonic_ns.saturating_add(1_000);
            st.record_trace(0x01, request.url.as_bytes());
            let timeout_bps = st.faults.http_timeout_bps;
            let timeout_hit = st.rng.chance_bps(timeout_bps);
            if st.should_inject_panic() {
                (true, Err(HttpPortError::TransportFailure(String::new())))
            } else if !request.url.starts_with("https://")
                && !(st.http_allow_plain_http && request.url.starts_with("http://"))
            {
                (false, Err(HttpPortError::InvalidScheme(request.url)))
            } else if is_ssrf_blocked_url(&request.url) {
                (false, Err(HttpPortError::SsrfBlocked(request.url)))
            } else if timeout_hit {
                (
                    false,
                    Err(HttpPortError::Timeout {
                        timeout_ms: request.timeout_ms,
                    }),
                )
            } else if let Some(resp) = st
                .http_routes
                .get(&request.method)
                .and_then(|routes| routes.get(request.url.as_str()))
                .cloned()
            {
                let now_ns = st.utc_ns;
                (
                    false,
                    Ok(IngressTainted::new(
                        resp,
                        HostPortKind::Http,
                        request.url,
                        now_ns,
                    )),
                )
            } else {
                (false, Err(HttpPortError::RouteNotFound(request.url)))
            }
        };

        if inject_panic {
            #[cfg(test)]
            panic!("sim_http_injected_panic");
            #[cfg(not(test))]
            return Err(HttpPortError::TransportFailure(
                "sim_http_injected_fault".to_string(),
            ));
        }
        result
    }
}

impl DbHostPort for SimHostAdapter {
    fn begin_tx(&mut self) -> Result<DbTxToken, DbPortError> {
        let (inject_panic, token) = {
            let mut st = self.lock_state();
            st.monotonic_ns = st.monotonic_ns.saturating_add(500);
            let id = st.next_tx_id;
            st.next_tx_id = st.next_tx_id.wrapping_add(1);
            st.record_trace(0x0201, &id.to_le_bytes());
            if st.should_inject_panic() {
                (true, DbTxToken(0))
            } else {
                let staged_rows = st.db_tables.clone();
                st.active_txs.insert(id, SimTxState { staged_rows });
                (false, DbTxToken(id))
            }
        };
        if inject_panic {
            #[cfg(test)]
            panic!("sim_db_begin_tx_injected_panic");
            #[cfg(not(test))]
            return Err(DbPortError::ConnectionFailed(
                "sim_db_begin_tx_injected_fault".to_string(),
            ));
        }
        Ok(token)
    }

    fn query(&mut self, query: DbQuery) -> Result<IngressTainted<DbQueryResult>, DbPortError> {
        let (inject_panic, result) = {
            let mut st = self.lock_state();
            st.monotonic_ns = st.monotonic_ns.saturating_add(1_000);
            st.record_trace(0x0202, query.sql.as_bytes());
            let conflict_bps = st.faults.db_conflict_bps;
            let conflict_hit = st.rng.chance_bps(conflict_bps);
            if st.should_inject_panic() {
                (true, Err(DbPortError::SerializationConflict))
            } else if conflict_hit {
                (false, Err(DbPortError::SerializationConflict))
            } else {
                let trimmed = query.sql.trim();
                let mut parts = trimmed.split_whitespace();
                let (Some(verb_raw), Some(table)) = (parts.next(), parts.next()) else {
                    return Err(DbPortError::QueryRejected(
                        "expected '<SELECT|INSERT> <table>'".to_string(),
                    ));
                };
                let now_ns = st.utc_ns;

                if verb_raw.eq_ignore_ascii_case("SELECT") {
                    let rows_opt = match query.tx_id {
                        Some(DbTxToken(tx_id)) => st
                            .active_txs
                            .get(&tx_id)
                            .map(|tx| tx.staged_rows.get(table).cloned().unwrap_or_default()),
                        None => Some(st.db_tables.get(table).cloned().unwrap_or_default()),
                    };
                    match rows_opt {
                        Some(rows) => (
                            false,
                            Ok(IngressTainted::new(
                                DbQueryResult {
                                    rows,
                                    rows_affected: 0,
                                },
                                HostPortKind::Db,
                                format!("db:select:{table}"),
                                now_ns,
                            )),
                        ),
                        None => (
                            false,
                            Err(DbPortError::TxNotFound(query.tx_id.map_or(0, |t| t.0))),
                        ),
                    }
                } else if verb_raw.eq_ignore_ascii_case("INSERT") {
                    if query.read_only {
                        (
                            false,
                            Err(DbPortError::QueryRejected(
                                "INSERT forbidden on read_only query".to_string(),
                            )),
                        )
                    } else {
                        let mut columns = BTreeMap::new();
                        for (idx, val) in query.params.into_iter().enumerate() {
                            columns.insert(format!("p{idx}"), val);
                        }
                        let row = DbRow { columns };
                        match query.tx_id {
                            Some(DbTxToken(tx_id)) => {
                                if let Some(tx) = st.active_txs.get_mut(&tx_id) {
                                    if let Some(rows) = tx.staged_rows.get_mut(table) {
                                        rows.push(row);
                                    } else {
                                        tx.staged_rows.insert(table.to_string(), vec![row]);
                                    }
                                    (
                                        false,
                                        Ok(IngressTainted::new(
                                            DbQueryResult {
                                                rows: Vec::new(),
                                                rows_affected: 1,
                                            },
                                            HostPortKind::Db,
                                            format!("db:insert:{table}"),
                                            now_ns,
                                        )),
                                    )
                                } else {
                                    (false, Err(DbPortError::TxNotFound(tx_id)))
                                }
                            }
                            None => {
                                if let Some(rows) = st.db_tables.get_mut(table) {
                                    rows.push(row);
                                } else {
                                    st.db_tables.insert(table.to_string(), vec![row]);
                                }
                                (
                                    false,
                                    Ok(IngressTainted::new(
                                        DbQueryResult {
                                            rows: Vec::new(),
                                            rows_affected: 1,
                                        },
                                        HostPortKind::Db,
                                        format!("db:insert:{table}"),
                                        now_ns,
                                    )),
                                )
                            }
                        }
                    }
                } else {
                    (
                        false,
                        Err(DbPortError::QueryRejected(format!(
                            "unsupported SQL verb '{}'",
                            verb_raw.to_ascii_uppercase()
                        ))),
                    )
                }
            }
        };

        if inject_panic {
            #[cfg(test)]
            panic!("sim_db_query_injected_panic");
            #[cfg(not(test))]
            return Err(DbPortError::ConnectionFailed(
                "sim_db_query_injected_fault".to_string(),
            ));
        }
        result
    }

    fn commit_tx(&mut self, tx: DbTxToken) -> Result<(), DbPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st.monotonic_ns.saturating_add(500);
        st.record_trace(0x0203, &tx.0.to_le_bytes());
        let staged = st
            .active_txs
            .remove(&tx.0)
            .ok_or(DbPortError::TxNotFound(tx.0))?;
        st.db_tables = staged.staged_rows;
        Ok(())
    }

    fn rollback_tx(&mut self, tx: DbTxToken) -> Result<(), DbPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st.monotonic_ns.saturating_add(250);
        st.record_trace(0x0204, &tx.0.to_le_bytes());
        st.active_txs
            .remove(&tx.0)
            .ok_or(DbPortError::TxNotFound(tx.0))?;
        Ok(())
    }
}

impl EventBusHostPort for SimHostAdapter {
    fn publish(&mut self, event: EventEnvelope) -> Result<EventPublishReceipt, EventBusPortError> {
        let (inject_panic, result) = {
            let mut st = self.lock_state();
            st.monotonic_ns = st.monotonic_ns.saturating_add(500);
            st.record_trace(0x0301, event.topic.as_bytes());
            let drop_bps = st.faults.event_drop_bps;
            let drop_hit = st.rng.chance_bps(drop_bps);
            if st.should_inject_panic() {
                (
                    true,
                    Err(EventBusPortError::BrokerUnavailable(String::new())),
                )
            } else if event.topic.trim().is_empty() {
                (false, Err(EventBusPortError::InvalidTopic(event.topic)))
            } else if event.payload.len() > MAX_EVENT_PAYLOAD_BYTES {
                (
                    false,
                    Err(EventBusPortError::PayloadTooLarge {
                        actual: event.payload.len(),
                        max: MAX_EVENT_PAYLOAD_BYTES,
                    }),
                )
            } else if !event.idempotency_key.is_empty()
                && st.seen_event_keys.contains(&event.idempotency_key)
            {
                (
                    false,
                    Err(EventBusPortError::DuplicateIdempotencyKey(
                        event.idempotency_key,
                    )),
                )
            } else if drop_hit {
                (
                    false,
                    Err(EventBusPortError::BrokerUnavailable(
                        "deterministic_sim_drop".to_string(),
                    )),
                )
            } else {
                if !event.idempotency_key.is_empty() {
                    st.seen_event_keys.insert(event.idempotency_key);
                }
                let partition =
                    (fnv1a_mix_bytes(FNV1A_OFFSET_BASIS, event.partition_key.as_bytes()) % 8)
                        as u32;
                let offset = if let Some(queue) = st.event_topics.get_mut(event.topic.as_str()) {
                    let offset = queue.len() as u64;
                    queue.push(PolledEvent {
                        topic: event.topic.clone(),
                        partition,
                        offset,
                        partition_key: event.partition_key,
                        payload: event.payload,
                        headers: event.headers,
                    });
                    offset
                } else {
                    let queue = vec![PolledEvent {
                        topic: event.topic.clone(),
                        partition,
                        offset: 0,
                        partition_key: event.partition_key,
                        payload: event.payload,
                        headers: event.headers,
                    }];
                    st.event_topics.insert(event.topic.clone(), queue);
                    0
                };
                (
                    false,
                    Ok(EventPublishReceipt {
                        topic: event.topic,
                        partition,
                        offset,
                    }),
                )
            }
        };

        if inject_panic {
            #[cfg(test)]
            panic!("sim_events_publish_injected_panic");
            #[cfg(not(test))]
            return Err(EventBusPortError::BrokerUnavailable(
                "sim_events_publish_injected_fault".to_string(),
            ));
        }
        result
    }

    fn poll(
        &mut self,
        topic: &str,
        max_records: usize,
    ) -> Result<Vec<IngressTainted<PolledEvent>>, EventBusPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st.monotonic_ns.saturating_add(500);
        st.record_trace(0x0302, topic.as_bytes());
        if topic.trim().is_empty() {
            return Err(EventBusPortError::InvalidTopic(topic.to_string()));
        }
        let cursor = *st.event_read_cursors.get(topic).unwrap_or(&0);
        let now_ns = st.utc_ns;
        let tainted: Vec<IngressTainted<PolledEvent>> = if let Some(q) = st.event_topics.get(topic)
        {
            let available = q.len().saturating_sub(cursor);
            let take_count = available.min(max_records);
            let mut out = Vec::with_capacity(take_count);
            for ev in q.iter().skip(cursor).take(take_count) {
                let origin = format!("event:{}:{}", ev.topic, ev.offset);
                out.push(IngressTainted::new(
                    ev.clone(),
                    HostPortKind::EventBus,
                    origin,
                    now_ns,
                ));
            }
            out
        } else {
            Vec::new()
        };
        let next_cursor = cursor + tainted.len();
        if let Some(c) = st.event_read_cursors.get_mut(topic) {
            *c = next_cursor;
        } else {
            st.event_read_cursors.insert(topic.to_string(), next_cursor);
        }
        Ok(tainted)
    }
}

impl MonotonicClockPort for SimHostAdapter {
    fn now_monotonic_ns(&mut self) -> Result<MonotonicInstantNs, ClockPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st
            .monotonic_ns
            .checked_add(100)
            .ok_or(ClockPortError::Overflow)?;
        let now = st.monotonic_ns;
        st.record_trace(0x0401, &now.to_le_bytes());
        Ok(MonotonicInstantNs(now))
    }

    fn now_utc_ns(&mut self) -> Result<UtcTimestampNs, ClockPortError> {
        let mut st = self.lock_state();
        let mut skew_ns: i128 = 0;
        let clock_skew_bps = st.faults.clock_skew_bps;
        if st.rng.chance_bps(clock_skew_bps) {
            let bound = st.faults.max_clock_skew_ms.unsigned_abs().max(1);
            let mag_ms = (st.rng.next_range(bound) + 1) as i128;
            let signed_ms = if st.rng.next_range(2) == 0 {
                mag_ms
            } else {
                -mag_ms
            };
            skew_ns = signed_ms * 1_000_000;
        }
        let observed = st
            .utc_ns
            .checked_add(i128::from(st.monotonic_ns))
            .and_then(|v| v.checked_add(skew_ns))
            .ok_or(ClockPortError::Overflow)?;
        st.record_trace(0x0402, &observed.to_le_bytes());
        Ok(UtcTimestampNs(observed))
    }

    fn advance_ns(&mut self, delta_ns: u64) -> Result<MonotonicInstantNs, ClockPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st
            .monotonic_ns
            .checked_add(delta_ns)
            .ok_or(ClockPortError::Overflow)?;
        let now = st.monotonic_ns;
        st.record_trace(0x0403, &delta_ns.to_le_bytes());
        Ok(MonotonicInstantNs(now))
    }
}

impl DecimalHostPort for SimHostAdapter {
    fn parse(&self, raw: &str) -> Result<FixedDecimal, DecimalPortError> {
        let s = raw.trim();
        if s.is_empty() {
            return Err(DecimalPortError::InvalidFormat(raw.to_string()));
        }
        let (negative, unsigned_str) = if let Some(rest) = s.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = s.strip_prefix('+') {
            (false, rest)
        } else {
            (false, s)
        };
        if unsigned_str.is_empty() {
            return Err(DecimalPortError::InvalidFormat(raw.to_string()));
        }

        let mut parts = unsigned_str.split('.');
        let int_part = parts.next().unwrap_or("");
        let frac_part = parts.next();
        if parts.next().is_some() {
            return Err(DecimalPortError::InvalidFormat(raw.to_string()));
        }

        let frac_str = frac_part.unwrap_or("");
        if int_part.is_empty() && frac_str.is_empty() {
            return Err(DecimalPortError::InvalidFormat(raw.to_string()));
        }
        if !int_part.bytes().all(|b| b.is_ascii_digit())
            || !frac_str.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(DecimalPortError::InvalidFormat(raw.to_string()));
        }
        let scale = u32::try_from(frac_str.len()).map_err(|_| DecimalPortError::Overflow)?;
        if scale > MAX_DECIMAL_SCALE {
            return Err(DecimalPortError::ScaleOutOfRange(scale));
        }

        let mut mag: u128 = 0;
        for b in int_part.bytes().chain(frac_str.bytes()) {
            let d = u128::from(b - b'0');
            mag = mag
                .checked_mul(10)
                .and_then(|v| v.checked_add(d))
                .ok_or(DecimalPortError::Overflow)?;
        }
        let mantissa = u128_to_signed_i128(mag, negative)?;
        Ok(FixedDecimal { mantissa, scale })
    }

    fn add(&self, lhs: FixedDecimal, rhs: FixedDecimal) -> Result<FixedDecimal, DecimalPortError> {
        let (a, b, scale) = align_decimals(lhs, rhs)?;
        let mantissa = a.checked_add(b).ok_or(DecimalPortError::Overflow)?;
        Ok(FixedDecimal { mantissa, scale })
    }

    fn sub(&self, lhs: FixedDecimal, rhs: FixedDecimal) -> Result<FixedDecimal, DecimalPortError> {
        let (a, b, scale) = align_decimals(lhs, rhs)?;
        let mantissa = a.checked_sub(b).ok_or(DecimalPortError::Overflow)?;
        Ok(FixedDecimal { mantissa, scale })
    }

    fn mul(&self, lhs: FixedDecimal, rhs: FixedDecimal) -> Result<FixedDecimal, DecimalPortError> {
        let scale = lhs
            .scale
            .checked_add(rhs.scale)
            .ok_or(DecimalPortError::Overflow)?;
        if scale > MAX_DECIMAL_SCALE {
            return Err(DecimalPortError::ScaleOutOfRange(scale));
        }
        let mantissa = lhs
            .mantissa
            .checked_mul(rhs.mantissa)
            .ok_or(DecimalPortError::Overflow)?;
        Ok(FixedDecimal { mantissa, scale })
    }

    fn div(
        &self,
        lhs: FixedDecimal,
        rhs: FixedDecimal,
        target_scale: u32,
        mode: RoundingMode,
    ) -> Result<FixedDecimal, DecimalPortError> {
        if rhs.mantissa == 0 {
            return Err(DecimalPortError::DivisionByZero);
        }
        if target_scale > MAX_DECIMAL_SCALE {
            return Err(DecimalPortError::ScaleOutOfRange(target_scale));
        }
        let negative = (lhs.mantissa < 0) ^ (rhs.mantissa < 0);
        let mut num = lhs.mantissa.unsigned_abs();
        let mut den = rhs.mantissa.unsigned_abs();

        let target_plus_rhs = target_scale
            .checked_add(rhs.scale)
            .ok_or(DecimalPortError::Overflow)?;
        if target_plus_rhs >= lhs.scale {
            let factor = pow10_u128(target_plus_rhs - lhs.scale)?;
            num = num.checked_mul(factor).ok_or(DecimalPortError::Overflow)?;
        } else {
            let factor = pow10_u128(lhs.scale - target_plus_rhs)?;
            den = den.checked_mul(factor).ok_or(DecimalPortError::Overflow)?;
        }

        let q = num / den;
        let r = num % den;
        let rounded_mag = match mode {
            RoundingMode::Truncate => q,
            RoundingMode::Floor => {
                if negative && r != 0 {
                    q.checked_add(1).ok_or(DecimalPortError::Overflow)?
                } else {
                    q
                }
            }
            RoundingMode::Ceil => {
                if !negative && r != 0 {
                    q.checked_add(1).ok_or(DecimalPortError::Overflow)?
                } else {
                    q
                }
            }
            RoundingMode::HalfEven => {
                if r == 0 {
                    q
                } else {
                    match r.cmp(&(den - r)) {
                        std::cmp::Ordering::Greater => {
                            q.checked_add(1).ok_or(DecimalPortError::Overflow)?
                        }
                        std::cmp::Ordering::Equal => {
                            if q % 2 == 1 {
                                q.checked_add(1).ok_or(DecimalPortError::Overflow)?
                            } else {
                                q
                            }
                        }
                        std::cmp::Ordering::Less => q,
                    }
                }
            }
        };

        let mantissa = u128_to_signed_i128(rounded_mag, negative)?;
        Ok(FixedDecimal {
            mantissa,
            scale: target_scale,
        })
    }
}

impl CryptoHostPort for SimHostAdapter {
    fn hash(
        &self,
        algorithm: HashAlgorithm,
        domain: &str,
        data: &[u8],
    ) -> Result<CryptoDigest, CryptoPortError> {
        const MAX_DOMAIN: usize = 256;
        if domain.len() > MAX_DOMAIN {
            return Err(CryptoPortError::DomainTooLong {
                actual: domain.len(),
                max: MAX_DOMAIN,
            });
        }
        let bytes = match algorithm {
            HashAlgorithm::Sha256 => {
                if domain.is_empty() {
                    sha256_bytes(data)
                } else {
                    let mut buf = Vec::with_capacity(8 + domain.len() + data.len());
                    buf.extend_from_slice(&(domain.len() as u64).to_be_bytes());
                    buf.extend_from_slice(domain.as_bytes());
                    buf.extend_from_slice(data);
                    sha256_bytes(&buf)
                }
            }
            HashAlgorithm::Blake3 => {
                let mut hasher = if domain.is_empty() {
                    blake3::Hasher::new()
                } else {
                    blake3::Hasher::new_derive_key(domain)
                };
                hasher.update(data);
                *hasher.finalize().as_bytes()
            }
        };
        Ok(CryptoDigest { algorithm, bytes })
    }

    fn keyed_mac(
        &self,
        algorithm: HashAlgorithm,
        key: &[u8],
        data: &[u8],
    ) -> Result<CryptoDigest, CryptoPortError> {
        if key.is_empty() {
            return Err(CryptoPortError::EmptyKey);
        }
        let bytes = match algorithm {
            HashAlgorithm::Blake3 => {
                let key_32: [u8; 32] = if key.len() == 32 {
                    let mut exact = [0u8; 32];
                    exact.copy_from_slice(key);
                    exact
                } else {
                    *blake3::hash(key).as_bytes()
                };
                let mut hasher = blake3::Hasher::new_keyed(&key_32);
                hasher.update(data);
                *hasher.finalize().as_bytes()
            }
            HashAlgorithm::Sha256 => {
                let mut block_key = [0u8; 64];
                if key.len() > 64 {
                    let hashed = sha256_bytes(key);
                    if let Some(dst) = block_key.get_mut(..32) {
                        dst.copy_from_slice(&hashed);
                    }
                } else if let Some(dst) = block_key.get_mut(..key.len()) {
                    dst.copy_from_slice(key);
                }

                let mut ipad = [0x36u8; 64];
                let mut opad = [0x5cu8; 64];
                for ((ip, op), &bk) in ipad.iter_mut().zip(opad.iter_mut()).zip(block_key.iter()) {
                    *ip ^= bk;
                    *op ^= bk;
                }

                let mut inner_buf = Vec::with_capacity(64 + data.len());
                inner_buf.extend_from_slice(&ipad);
                inner_buf.extend_from_slice(data);
                let inner_digest = sha256_bytes(&inner_buf);

                let mut outer_buf = [0u8; 96];
                if let Some(dst) = outer_buf.get_mut(..64) {
                    dst.copy_from_slice(&opad);
                }
                if let Some(dst) = outer_buf.get_mut(64..) {
                    dst.copy_from_slice(&inner_digest);
                }
                sha256_bytes(&outer_buf)
            }
        };
        Ok(CryptoDigest { algorithm, bytes })
    }

    fn constant_time_eq(&self, lhs: &[u8], rhs: &[u8]) -> bool {
        if lhs.len() != rhs.len() {
            return false;
        }
        let mut diff: u8 = 0;
        for (&a, &b) in lhs.iter().zip(rhs.iter()) {
            diff |= core::hint::black_box(a) ^ core::hint::black_box(b);
        }
        core::hint::black_box(diff) == 0
    }
}

impl AuthHostPort for SimHostAdapter {
    fn verify_jwt(
        &mut self,
        token: &str,
        expected_audience: &str,
        now_s: i64,
    ) -> Result<IngressTainted<AuthClaims>, AuthPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st.monotonic_ns.saturating_add(500);
        st.record_trace(0x0701, expected_audience.as_bytes());

        if token.split('.').count() != 3 {
            return Err(AuthPortError::InvalidTokenFormat);
        }
        let claims = st
            .jwt_registry
            .get(token)
            .cloned()
            .ok_or(AuthPortError::SignatureMismatch)?;
        if st.revoked_jtis.contains(&claims.jti) {
            return Err(AuthPortError::RevokedToken(claims.jti));
        }
        if claims.audience != expected_audience {
            return Err(AuthPortError::AudienceMismatch {
                expected: expected_audience.to_string(),
                actual: claims.audience,
            });
        }
        if now_s >= claims.expires_at_s {
            return Err(AuthPortError::TokenExpired {
                expired_at_s: claims.expires_at_s,
                now_s,
            });
        }
        let now_ns = st.utc_ns;
        let origin = format!("jwt:{}", claims.issuer);
        Ok(IngressTainted::new(
            claims,
            HostPortKind::Auth,
            origin,
            now_ns,
        ))
    }

    fn verify_tls_peer(
        &mut self,
        cert_der: &[u8],
        expected_cn: &str,
    ) -> Result<IngressTainted<TlsPeerIdentity>, AuthPortError> {
        let mut st = self.lock_state();
        st.monotonic_ns = st.monotonic_ns.saturating_add(500);
        st.record_trace(0x0702, expected_cn.as_bytes());

        let peer = st
            .tls_peers
            .get(cert_der)
            .cloned()
            .ok_or_else(|| AuthPortError::UntrustedPeerCert(expected_cn.to_string()))?;
        if peer.common_name != expected_cn {
            return Err(AuthPortError::UntrustedPeerCert(peer.common_name));
        }
        let now_ns = st.utc_ns;
        let origin = format!("tls:{}", peer.common_name);
        Ok(IngressTainted::new(
            peer,
            HostPortKind::Auth,
            origin,
            now_ns,
        ))
    }
}

// ============================================================================
// 7. DST Parity Verification Driver (Aligned with `dst_1000_harness`)
// ============================================================================

/// Aggregated deterministic verification report across all 7 ports and `VoucherLedger`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimDstParityReport {
    pub seed: u64,
    pub steps_executed: usize,
    pub trace_digest: u64,
    pub telemetry: FirewallTelemetry,
    pub conservation_ok: bool,
    pub committed_vouchers: u64,
    pub aborted_vouchers: u64,
}

/// Runs a deterministic multi-port simulation exercising `ZoneCHostAdapterRegistry`,
/// `IngressTainted`/`verify_ingress`, panic containment, and `VoucherLedger` conservation.
pub fn run_sim_dst_parity_session(
    seed: u64,
    steps: usize,
    faults: SimFaultConfig,
) -> SimDstParityReport {
    let sim = SimHostAdapter::new(seed, faults);
    sim.register_http_route(
        HttpMethod::Post,
        "https://ledger.example.internal/v1/settle",
        HttpResponse {
            status_code: 200,
            headers: BTreeMap::new(),
            body: b"SETTLED".to_vec(),
        },
    );

    let mut scopes = BTreeSet::new();
    scopes.insert("ledger:write".to_string());
    let token = "hdr.payload.sig";
    sim.register_jwt(
        token,
        AuthClaims {
            subject: "svc-ledger".to_string(),
            issuer: "gift-auth".to_string(),
            audience: "gift-ledger".to_string(),
            scopes,
            issued_at_s: 1_700_000_000,
            expires_at_s: 1_900_000_000,
            jti: "jti-dst-001".to_string(),
        },
    );

    let mut registry = ZoneCHostAdapterRegistry::from_sim(sim.clone());
    let Ok(mut ledger) = VoucherLedger::new(1_000_000) else {
        return SimDstParityReport {
            seed,
            steps_executed: 0,
            trace_digest: sim.trace_digest(),
            telemetry: registry.telemetry().clone(),
            conservation_ok: false,
            committed_vouchers: 0,
            aborted_vouchers: 0,
        };
    };
    let mut committed_vouchers: u64 = 0;
    let mut aborted_vouchers: u64 = 0;

    for step in 0..steps {
        let voucher_id = ((u128::from(seed) & 0xFFFF_FFFF) << 32) | (step as u128 + 1);
        let amount: i128 = 250;
        if ledger
            .reserve(voucher_id, EffectTier::IdempotentKeyed, amount)
            .is_err()
        {
            continue;
        }

        // 1. Auth + ingress verification
        let auth_out = registry.auth_verify_jwt(token, "gift-ledger", 1_700_000_100);
        let auth_ok = match auth_out {
            HostAdapterOutcome::Ok(tainted) => {
                verify_ingress(tainted, "policy:ledger-auth", |claims| {
                    if claims.scopes.contains("ledger:write") {
                        Ok(())
                    } else {
                        Err("missing ledger:write scope".to_string())
                    }
                })
                .is_ok()
            }
            _ => false,
        };
        if !auth_ok {
            let _ = ledger.attempt_auto_void(voucher_id);
            aborted_vouchers += 1;
            continue;
        }

        // 2. Clock + Decimal + Crypto deterministic receipt
        let _ = registry.clock_now_monotonic_ns();
        let _ = registry.clock_now_utc_ns();
        let _ = registry.decimal_add(FixedDecimal::new(25_000, 2), FixedDecimal::new(0, 2));
        let receipt_hex = match registry.crypto_hash(
            HashAlgorithm::Sha256,
            "gift.dst.receipt",
            &voucher_id.to_le_bytes(),
        ) {
            HostAdapterOutcome::Ok(d) => d.to_hex(),
            _ => format!("fallback-{voucher_id}"),
        };

        // 3. HTTP settlement call under panic firewall
        let http_out = registry.http_execute(HttpRequest {
            method: HttpMethod::Post,
            url: "https://ledger.example.internal/v1/settle".to_string(),
            headers: BTreeMap::new(),
            body: receipt_hex.as_bytes().to_vec(),
            timeout_ms: 2_500,
            idempotency_key: Some(format!("idem-{voucher_id}")),
        });

        match http_out {
            HostAdapterOutcome::Ok(tainted_resp) => {
                let verified = verify_ingress(tainted_resp, "policy:http-200", |resp| {
                    if resp.status_code == 200 && resp.body == b"SETTLED" {
                        Ok(())
                    } else {
                        Err("unexpected settlement response".to_string())
                    }
                });
                if verified.is_ok() {
                    let _ = ledger.commit(voucher_id, receipt_hex.clone());
                    committed_vouchers += 1;
                    let _ = registry.events_publish(EventEnvelope {
                        topic: "ledger.settled".to_string(),
                        partition_key: format!("v-{voucher_id}"),
                        payload: receipt_hex.into_bytes(),
                        headers: BTreeMap::new(),
                        idempotency_key: format!("ev-{voucher_id}"),
                    });
                } else {
                    let _ = ledger.attempt_auto_void(voucher_id);
                    aborted_vouchers += 1;
                }
            }
            HostAdapterOutcome::TypedErr(_) | HostAdapterOutcome::ContainedPanic(_) => {
                // Indeterminate wire failure or contained host panic -> Belnap UnknownDisconnect
                let _ = ledger.mark_disconnect_unknown(voucher_id);
                let _ = ledger.apply_readonly_probe(
                    voucher_id,
                    ProbeResult::ConfirmedNotExecuted {
                        reason: "sim_host_fault_or_panic".to_string(),
                    },
                );
                if matches!(
                    ledger.state(voucher_id),
                    Some(BelnapVoucherState::Aborted { .. })
                ) {
                    aborted_vouchers += 1;
                }
            }
        }
    }

    SimDstParityReport {
        seed,
        steps_executed: steps,
        trace_digest: sim.trace_digest(),
        telemetry: registry.telemetry().clone(),
        conservation_ok: ledger.verify_budget_conservation(),
        committed_vouchers,
        aborted_vouchers,
    }
}

// ============================================================================
// 7B. SOTA Production Wheel Host Adapters (`#[cfg(feature = "sota-wheels")]`)
// ============================================================================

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
pub mod sota_production_adapters {
    use super::{
        AuthClaims, AuthHostPort, AuthPortError, ClockPortError, CryptoDigest, CryptoHostPort,
        CryptoPortError, DbHostPort, DbPortError, DbQuery, DbQueryResult, DbRow, DbTxToken,
        DbValue, DecimalHostPort, DecimalPortError, EventBusHostPort, FixedDecimal, HashAlgorithm,
        HostAdapterOutcome, HostPortKind, HttpHostPort, HttpMethod, HttpPortError, HttpRequest,
        HttpResponse, IngressTainted, MAX_DECIMAL_SCALE, MAX_HTTP_RESPONSE_BYTES,
        MonotonicClockPort, MonotonicInstantNs, RoundingMode, TlsPeerIdentity, UtcTimestampNs,
        ZoneCHostAdapterRegistry, catch_host_panic, is_ssrf_blocked_url, pow10_i128,
    };
    use rust_decimal::{Decimal, RoundingStrategy};
    use serde::Deserialize;
    use sha2::{Digest as _, Sha256};
    use sqlx::{Column as _, Row as _, ValueRef as _};
    use std::collections::{BTreeMap, BTreeSet};
    use std::future::Future;
    use std::pin::Pin;
    use std::str::FromStr;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use subtle::ConstantTimeEq as _;

    /// Returns the current UTC wall-clock timestamp in nanoseconds via `jiff`.
    #[inline]
    pub fn now_jiff_utc_ns() -> i128 {
        jiff::Timestamp::now().as_nanosecond()
    }

    /// Executes a production adapter operation inside the unified `catch_unwind`
    /// panic-isolation firewall (`catch_host_panic`).
    pub fn run_firewalled<T, E, F>(
        port: HostPortKind,
        operation: &str,
        f: F,
    ) -> HostAdapterOutcome<T, E>
    where
        F: FnOnce() -> Result<T, E>,
    {
        catch_host_panic(port, operation, f)
    }

    /// Executes a production adapter operation inside the unified `catch_unwind`
    /// panic-isolation firewall and wraps any external payload in `IngressTainted<T>`
    /// stamped with the current `jiff` UTC timestamp.
    pub fn run_firewalled_tainted<T, E, F>(
        port: HostPortKind,
        operation: &str,
        origin_tag: impl Into<String>,
        f: F,
    ) -> HostAdapterOutcome<IngressTainted<T>, E>
    where
        F: FnOnce() -> Result<T, E>,
    {
        let origin = origin_tag.into();
        catch_host_panic(port, operation, || {
            let value = f()?;
            Ok(IngressTainted::new(value, port, origin, now_jiff_utc_ns()))
        })
    }

    /// Runtime-agnostic synchronous bridge allowing synchronous Zone C port traits
    /// (`HttpHostPort`, `DbHostPort`) to drive async `reqwest`/`sqlx` futures without
    /// coupling `gift-runtime-ledger` directly to a specific executor crate.
    pub trait AsyncRuntimeBridge: Send + Sync {
        fn block_on_boxed(&self, fut: Pin<Box<dyn Future<Output = ()> + Send + '_>>);
    }

    fn drive_with_bridge<R, Fut>(bridge: &dyn AsyncRuntimeBridge, fut: Fut) -> Option<R>
    where
        R: Send + 'static,
        Fut: Future<Output = R> + Send,
    {
        let slot: Arc<Mutex<Option<R>>> = Arc::new(Mutex::new(None));
        let slot_clone = Arc::clone(&slot);
        bridge.block_on_boxed(Box::pin(async move {
            let out = fut.await;
            let mut guard = slot_clone
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *guard = Some(out);
        }));
        let mut guard = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.take()
    }

    // ------------------------------------------------------------------------
    // 1. MonotonicClockPort -> `jiff`
    // ------------------------------------------------------------------------

    /// Production `MonotonicClockPort` backed by `std::time::Instant` (monotonic)
    /// and `jiff::Timestamp` (UTC wall clock with skew guardrails).
    #[derive(Debug, Clone)]
    pub struct JiffClockAdapter {
        origin: Instant,
        last_monotonic_ns: u64,
        synthetic_offset_ns: u64,
        last_utc_ns: Option<i128>,
        max_skew_ms: i64,
    }

    impl Default for JiffClockAdapter {
        fn default() -> Self {
            Self::new(5_000)
        }
    }

    impl JiffClockAdapter {
        pub fn new(max_skew_ms: i64) -> Self {
            Self {
                origin: Instant::now(),
                last_monotonic_ns: 0,
                synthetic_offset_ns: 0,
                last_utc_ns: None,
                max_skew_ms: max_skew_ms.max(0),
            }
        }

        /// Returns the current RFC 3339 UTC timestamp formatted by `jiff::Timestamp`.
        pub fn now_utc_rfc3339(&self) -> String {
            jiff::Timestamp::now().to_string()
        }

        /// Firewalled UTC timestamp read returning an `IngressTainted<UtcTimestampNs>`.
        pub fn now_utc_firewalled(
            &mut self,
        ) -> HostAdapterOutcome<IngressTainted<UtcTimestampNs>, ClockPortError> {
            run_firewalled_tainted(
                HostPortKind::MonotonicClock,
                "now_utc_ns",
                "jiff:system_utc",
                || self.now_utc_ns(),
            )
        }

        /// Firewalled monotonic clock read returning `HostAdapterOutcome`.
        pub fn now_monotonic_firewalled(
            &mut self,
        ) -> HostAdapterOutcome<MonotonicInstantNs, ClockPortError> {
            run_firewalled(HostPortKind::MonotonicClock, "now_monotonic_ns", || {
                self.now_monotonic_ns()
            })
        }
    }

    impl MonotonicClockPort for JiffClockAdapter {
        fn now_monotonic_ns(&mut self) -> Result<MonotonicInstantNs, ClockPortError> {
            let elapsed_ns = u64::try_from(self.origin.elapsed().as_nanos())
                .map_err(|_| ClockPortError::Overflow)?;
            let observed = elapsed_ns
                .checked_add(self.synthetic_offset_ns)
                .ok_or(ClockPortError::Overflow)?;
            if observed < self.last_monotonic_ns {
                return Err(ClockPortError::MonotonicRegression {
                    previous_ns: self.last_monotonic_ns,
                    observed_ns: observed,
                });
            }
            self.last_monotonic_ns = observed;
            Ok(MonotonicInstantNs(observed))
        }

        fn now_utc_ns(&mut self) -> Result<UtcTimestampNs, ClockPortError> {
            let now_ns = jiff::Timestamp::now().as_nanosecond();
            if let Some(prev_ns) = self.last_utc_ns {
                if now_ns < prev_ns {
                    let backward_ms = ((prev_ns - now_ns) / 1_000_000) as i64;
                    if backward_ms > self.max_skew_ms {
                        return Err(ClockPortError::SkewLimitExceeded {
                            skew_ms: -backward_ms,
                            limit_ms: self.max_skew_ms,
                        });
                    }
                }
            }
            self.last_utc_ns = Some(now_ns);
            Ok(UtcTimestampNs(now_ns))
        }

        fn advance_ns(&mut self, delta_ns: u64) -> Result<MonotonicInstantNs, ClockPortError> {
            self.synthetic_offset_ns = self
                .synthetic_offset_ns
                .checked_add(delta_ns)
                .ok_or(ClockPortError::Overflow)?;
            self.now_monotonic_ns()
        }
    }

    // ------------------------------------------------------------------------
    // 2. DecimalHostPort -> `rust_decimal`
    // ------------------------------------------------------------------------

    /// Production `DecimalHostPort` backed by `rust_decimal::Decimal` (exact
    /// base-10 fixed-point arithmetic, zero IEEE-754 floats).
    #[derive(Debug, Clone, Copy, Default)]
    pub struct RustDecimalAdapter;

    impl RustDecimalAdapter {
        pub const fn new() -> Self {
            Self
        }

        fn to_rust_decimal(d: FixedDecimal) -> Result<Decimal, DecimalPortError> {
            if d.scale > MAX_DECIMAL_SCALE {
                return Err(DecimalPortError::ScaleOutOfRange(d.scale));
            }
            Decimal::try_from_i128_with_scale(d.mantissa, d.scale)
                .map_err(|_| DecimalPortError::Overflow)
        }

        fn from_rust_decimal(d: Decimal) -> FixedDecimal {
            FixedDecimal {
                mantissa: d.mantissa(),
                scale: d.scale(),
            }
        }

        /// Firewalled parse of an external decimal literal wrapped in `IngressTainted`.
        pub fn parse_firewalled(
            &self,
            raw: &str,
            origin_tag: impl Into<String>,
        ) -> HostAdapterOutcome<IngressTainted<FixedDecimal>, DecimalPortError> {
            run_firewalled_tainted(HostPortKind::Decimal, "parse", origin_tag, || {
                self.parse(raw)
            })
        }

        /// Firewalled exact division returning `HostAdapterOutcome`.
        pub fn div_firewalled(
            &self,
            lhs: FixedDecimal,
            rhs: FixedDecimal,
            target_scale: u32,
            mode: RoundingMode,
        ) -> HostAdapterOutcome<FixedDecimal, DecimalPortError> {
            run_firewalled(HostPortKind::Decimal, "div", || {
                self.div(lhs, rhs, target_scale, mode)
            })
        }
    }

    impl DecimalHostPort for RustDecimalAdapter {
        fn parse(&self, raw: &str) -> Result<FixedDecimal, DecimalPortError> {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(DecimalPortError::InvalidFormat(raw.to_string()));
            }
            let dec = Decimal::from_str(trimmed)
                .map_err(|_| DecimalPortError::InvalidFormat(raw.to_string()))?;
            if dec.scale() > MAX_DECIMAL_SCALE {
                return Err(DecimalPortError::ScaleOutOfRange(dec.scale()));
            }
            Ok(Self::from_rust_decimal(dec))
        }

        fn add(
            &self,
            lhs: FixedDecimal,
            rhs: FixedDecimal,
        ) -> Result<FixedDecimal, DecimalPortError> {
            let a = Self::to_rust_decimal(lhs)?;
            let b = Self::to_rust_decimal(rhs)?;
            let sum = a.checked_add(b).ok_or(DecimalPortError::Overflow)?;
            Ok(Self::from_rust_decimal(sum))
        }

        fn sub(
            &self,
            lhs: FixedDecimal,
            rhs: FixedDecimal,
        ) -> Result<FixedDecimal, DecimalPortError> {
            let a = Self::to_rust_decimal(lhs)?;
            let b = Self::to_rust_decimal(rhs)?;
            let diff = a.checked_sub(b).ok_or(DecimalPortError::Overflow)?;
            Ok(Self::from_rust_decimal(diff))
        }

        fn mul(
            &self,
            lhs: FixedDecimal,
            rhs: FixedDecimal,
        ) -> Result<FixedDecimal, DecimalPortError> {
            let a = Self::to_rust_decimal(lhs)?;
            let b = Self::to_rust_decimal(rhs)?;
            let prod = a.checked_mul(b).ok_or(DecimalPortError::Overflow)?;
            if prod.scale() > MAX_DECIMAL_SCALE {
                return Err(DecimalPortError::ScaleOutOfRange(prod.scale()));
            }
            Ok(Self::from_rust_decimal(prod))
        }

        fn div(
            &self,
            lhs: FixedDecimal,
            rhs: FixedDecimal,
            target_scale: u32,
            mode: RoundingMode,
        ) -> Result<FixedDecimal, DecimalPortError> {
            if rhs.mantissa == 0 {
                return Err(DecimalPortError::DivisionByZero);
            }
            if target_scale > MAX_DECIMAL_SCALE {
                return Err(DecimalPortError::ScaleOutOfRange(target_scale));
            }
            let a = Self::to_rust_decimal(lhs)?;
            let b = Self::to_rust_decimal(rhs)?;
            let quotient = a.checked_div(b).ok_or(DecimalPortError::Overflow)?;
            let strategy = match mode {
                RoundingMode::HalfEven => RoundingStrategy::MidpointNearestEven,
                RoundingMode::Truncate => RoundingStrategy::ToZero,
                RoundingMode::Floor => RoundingStrategy::ToNegativeInfinity,
                RoundingMode::Ceil => RoundingStrategy::ToPositiveInfinity,
            };
            let rounded = quotient.round_dp_with_strategy(target_scale, strategy);
            let raw_fd = Self::from_rust_decimal(rounded);
            if raw_fd.scale < target_scale {
                let factor = pow10_i128(target_scale - raw_fd.scale)?;
                let mantissa = raw_fd
                    .mantissa
                    .checked_mul(factor)
                    .ok_or(DecimalPortError::Overflow)?;
                Ok(FixedDecimal {
                    mantissa,
                    scale: target_scale,
                })
            } else {
                Ok(raw_fd)
            }
        }
    }

    // ------------------------------------------------------------------------
    // 3. CryptoHostPort -> `blake3` + `sha2` + `subtle`
    // ------------------------------------------------------------------------

    /// Production `CryptoHostPort` backed by `blake3`, `sha2::Sha256`, and
    /// `subtle::ConstantTimeEq`.
    #[derive(Debug, Clone, Copy, Default)]
    pub struct SotaCryptoAdapter;

    impl SotaCryptoAdapter {
        pub const fn new() -> Self {
            Self
        }

        /// Firewalled digest computation returning `HostAdapterOutcome`.
        pub fn hash_firewalled(
            &self,
            algorithm: HashAlgorithm,
            domain: &str,
            data: &[u8],
        ) -> HostAdapterOutcome<CryptoDigest, CryptoPortError> {
            run_firewalled(HostPortKind::Crypto, "hash", || {
                self.hash(algorithm, domain, data)
            })
        }

        /// Firewalled keyed MAC computation returning `HostAdapterOutcome`.
        pub fn keyed_mac_firewalled(
            &self,
            algorithm: HashAlgorithm,
            key: &[u8],
            data: &[u8],
        ) -> HostAdapterOutcome<CryptoDigest, CryptoPortError> {
            run_firewalled(HostPortKind::Crypto, "keyed_mac", || {
                self.keyed_mac(algorithm, key, data)
            })
        }
    }

    impl CryptoHostPort for SotaCryptoAdapter {
        fn hash(
            &self,
            algorithm: HashAlgorithm,
            domain: &str,
            data: &[u8],
        ) -> Result<CryptoDigest, CryptoPortError> {
            const MAX_DOMAIN: usize = 256;
            if domain.len() > MAX_DOMAIN {
                return Err(CryptoPortError::DomainTooLong {
                    actual: domain.len(),
                    max: MAX_DOMAIN,
                });
            }
            let bytes = match algorithm {
                HashAlgorithm::Blake3 => {
                    let mut hasher = if domain.is_empty() {
                        blake3::Hasher::new()
                    } else {
                        blake3::Hasher::new_derive_key(domain)
                    };
                    hasher.update(data);
                    *hasher.finalize().as_bytes()
                }
                HashAlgorithm::Sha256 => {
                    let mut hasher = Sha256::new();
                    if !domain.is_empty() {
                        hasher.update((domain.len() as u64).to_be_bytes());
                        hasher.update(domain.as_bytes());
                    }
                    hasher.update(data);
                    hasher.finalize().into()
                }
            };
            Ok(CryptoDigest { algorithm, bytes })
        }

        fn keyed_mac(
            &self,
            algorithm: HashAlgorithm,
            key: &[u8],
            data: &[u8],
        ) -> Result<CryptoDigest, CryptoPortError> {
            if key.is_empty() {
                return Err(CryptoPortError::EmptyKey);
            }
            let bytes = match algorithm {
                HashAlgorithm::Blake3 => {
                    let key_32: [u8; 32] = if key.len() == 32 {
                        let mut exact = [0u8; 32];
                        exact.copy_from_slice(key);
                        exact
                    } else {
                        *blake3::hash(key).as_bytes()
                    };
                    let mut hasher = blake3::Hasher::new_keyed(&key_32);
                    hasher.update(data);
                    *hasher.finalize().as_bytes()
                }
                HashAlgorithm::Sha256 => {
                    let mut block_key = [0u8; 64];
                    if key.len() > 64 {
                        let hashed: [u8; 32] = Sha256::digest(key).into();
                        if let Some(dst) = block_key.get_mut(..32) {
                            dst.copy_from_slice(&hashed);
                        }
                    } else if let Some(dst) = block_key.get_mut(..key.len()) {
                        dst.copy_from_slice(key);
                    }
                    let mut ipad = [0x36u8; 64];
                    let mut opad = [0x5cu8; 64];
                    for ((ip, op), &bk) in
                        ipad.iter_mut().zip(opad.iter_mut()).zip(block_key.iter())
                    {
                        *ip ^= bk;
                        *op ^= bk;
                    }
                    let mut inner = Sha256::new();
                    inner.update(ipad);
                    inner.update(data);
                    let inner_digest: [u8; 32] = inner.finalize().into();

                    let mut outer = Sha256::new();
                    outer.update(opad);
                    outer.update(inner_digest);
                    outer.finalize().into()
                }
            };
            Ok(CryptoDigest { algorithm, bytes })
        }

        fn constant_time_eq(&self, lhs: &[u8], rhs: &[u8]) -> bool {
            bool::from(lhs.ct_eq(rhs))
        }
    }

    // ------------------------------------------------------------------------
    // 4. HttpHostPort -> `reqwest` (rustls-tls)
    // ------------------------------------------------------------------------

    /// Production `HttpHostPort` backed by `reqwest::Client` with mandatory
    /// HTTPS/SSRF validation, `catch_unwind` panic containment, and `IngressTainted`
    /// response wrapping.
    pub struct ReqwestHttpAdapter {
        client: reqwest::Client,
        allow_plain_http: bool,
        bridge: Option<Arc<dyn AsyncRuntimeBridge>>,
    }

    impl ReqwestHttpAdapter {
        /// Builds a production `reqwest::Client` locked to `rustls-tls` with redirects disabled.
        pub fn new(allow_plain_http: bool) -> Result<Self, HttpPortError> {
            let client = reqwest::Client::builder()
                .use_rustls_tls()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| HttpPortError::TransportFailure(e.to_string()))?;
            Ok(Self {
                client,
                allow_plain_http,
                bridge: None,
            })
        }

        /// Wraps an existing `reqwest::Client` and optional synchronous runtime bridge.
        pub fn with_client(
            client: reqwest::Client,
            allow_plain_http: bool,
            bridge: Option<Arc<dyn AsyncRuntimeBridge>>,
        ) -> Self {
            Self {
                client,
                allow_plain_http,
                bridge,
            }
        }

        /// Attaches a runtime bridge so synchronous `HttpHostPort::execute` calls
        /// can drive the underlying `reqwest::Client` future.
        pub fn with_bridge(mut self, bridge: Arc<dyn AsyncRuntimeBridge>) -> Self {
            self.bridge = Some(bridge);
            self
        }

        fn validate_and_build_request(
            &self,
            request: &HttpRequest,
        ) -> Result<reqwest::Request, HttpPortError> {
            if !request.url.starts_with("https://")
                && !(self.allow_plain_http && request.url.starts_with("http://"))
            {
                return Err(HttpPortError::InvalidScheme(request.url.clone()));
            }
            if is_ssrf_blocked_url(&request.url) {
                return Err(HttpPortError::SsrfBlocked(request.url.clone()));
            }

            let method = match request.method {
                HttpMethod::Get => reqwest::Method::GET,
                HttpMethod::Post => reqwest::Method::POST,
                HttpMethod::Put => reqwest::Method::PUT,
                HttpMethod::Patch => reqwest::Method::PATCH,
                HttpMethod::Delete => reqwest::Method::DELETE,
                HttpMethod::Head => reqwest::Method::HEAD,
            };

            let mut header_map = reqwest::header::HeaderMap::with_capacity(
                request.headers.len() + usize::from(request.idempotency_key.is_some()),
            );
            for (k, v) in &request.headers {
                let name = reqwest::header::HeaderName::from_str(k).map_err(|e| {
                    HttpPortError::TransportFailure(format!("invalid header '{k}': {e}"))
                })?;
                let value = reqwest::header::HeaderValue::from_str(v).map_err(|e| {
                    HttpPortError::TransportFailure(format!("invalid header value: {e}"))
                })?;
                header_map.insert(name, value);
            }
            if let Some(ref idem_key) = request.idempotency_key {
                let name = reqwest::header::HeaderName::from_static("idempotency-key");
                let value = reqwest::header::HeaderValue::from_str(idem_key).map_err(|e| {
                    HttpPortError::TransportFailure(format!("invalid idempotency-key: {e}"))
                })?;
                header_map.insert(name, value);
            }

            self.client
                .request(method, &request.url)
                .headers(header_map)
                .timeout(Duration::from_millis(request.timeout_ms.max(1)))
                .body(request.body.clone())
                .build()
                .map_err(|e| HttpPortError::TransportFailure(e.to_string()))
        }

        /// Executes an HTTP request asynchronously via `reqwest::Client`, returning
        /// an `IngressTainted<HttpResponse>` stamped with `jiff` UTC nanoseconds.
        pub async fn execute_async(
            &self,
            request: HttpRequest,
        ) -> Result<IngressTainted<HttpResponse>, HttpPortError> {
            let origin_url = request.url.clone();
            let timeout_ms = request.timeout_ms;
            let req = match catch_host_panic(HostPortKind::Http, "build_request", || {
                self.validate_and_build_request(&request)
            }) {
                HostAdapterOutcome::Ok(r) => r,
                HostAdapterOutcome::TypedErr(e) => return Err(e),
                HostAdapterOutcome::ContainedPanic(info) => {
                    return Err(HttpPortError::TransportFailure(info.to_string()));
                }
            };

            let mut resp = self.client.execute(req).await.map_err(|err| {
                if err.is_timeout() {
                    HttpPortError::Timeout { timeout_ms }
                } else {
                    HttpPortError::TransportFailure(err.to_string())
                }
            })?;

            let status_code = resp.status().as_u16();
            let mut headers = BTreeMap::new();
            for (name, value) in resp.headers() {
                if let Ok(val_str) = value.to_str() {
                    headers.insert(name.as_str().to_string(), val_str.to_string());
                }
            }
            if let Some(content_len) = resp.content_length() {
                if content_len > MAX_HTTP_RESPONSE_BYTES as u64 {
                    return Err(HttpPortError::TransportFailure(format!(
                        "HTTP response Content-Length {content_len} exceeds MAX_HTTP_RESPONSE_BYTES ({MAX_HTTP_RESPONSE_BYTES})"
                    )));
                }
            }
            let initial_cap = resp
                .content_length()
                .and_then(|len| usize::try_from(len).ok())
                .map_or(0, |len| len.min(MAX_HTTP_RESPONSE_BYTES));
            let mut body = Vec::with_capacity(initial_cap);
            while let Some(chunk) = resp
                .chunk()
                .await
                .map_err(|e| HttpPortError::TransportFailure(e.to_string()))?
            {
                if body.len().saturating_add(chunk.len()) > MAX_HTTP_RESPONSE_BYTES {
                    return Err(HttpPortError::TransportFailure(format!(
                        "HTTP response body exceeds MAX_HTTP_RESPONSE_BYTES ({MAX_HTTP_RESPONSE_BYTES})"
                    )));
                }
                body.extend_from_slice(&chunk);
            }

            Ok(IngressTainted::new(
                HttpResponse {
                    status_code,
                    headers,
                    body,
                },
                HostPortKind::Http,
                origin_url,
                now_jiff_utc_ns(),
            ))
        }

        /// Synchronous firewalled execution wrapper around `HttpHostPort::execute`.
        pub fn execute_firewalled(
            &mut self,
            request: HttpRequest,
        ) -> HostAdapterOutcome<IngressTainted<HttpResponse>, HttpPortError> {
            run_firewalled(HostPortKind::Http, "execute", || self.execute(request))
        }
    }

    impl HttpHostPort for ReqwestHttpAdapter {
        fn execute(
            &mut self,
            request: HttpRequest,
        ) -> Result<IngressTainted<HttpResponse>, HttpPortError> {
            // Always enforce scheme + SSRF validation synchronously before touching any bridge.
            let _ = self.validate_and_build_request(&request)?;
            let Some(bridge) = self.bridge.clone() else {
                return Err(HttpPortError::TransportFailure(
                    "async runtime bridge not configured; call execute_async or install an AsyncRuntimeBridge"
                        .to_string(),
                ));
            };
            let client = self.client.clone();
            let allow_plain_http = self.allow_plain_http;
            let adapter_view = ReqwestHttpAdapter {
                client,
                allow_plain_http,
                bridge: None,
            };
            drive_with_bridge(bridge.as_ref(), async move {
                adapter_view.execute_async(request).await
            })
            .ok_or_else(|| {
                HttpPortError::TransportFailure(
                    "async runtime bridge dropped HTTP future".to_string(),
                )
            })?
        }
    }

    // ------------------------------------------------------------------------
    // 5. DbHostPort -> `sqlx` (Postgres)
    // ------------------------------------------------------------------------

    /// Production `DbHostPort` backed by `sqlx::PgPool` and lexical
    /// `sqlx::Transaction<'static, sqlx::Postgres>` handles, wrapped in the
    /// panic-isolation firewall and `IngressTainted<DbQueryResult>`.
    pub struct SqlxDbAdapter {
        pool: sqlx::PgPool,
        active_txs: BTreeMap<u64, sqlx::Transaction<'static, sqlx::Postgres>>,
        next_tx_id: u64,
        bridge: Option<Arc<dyn AsyncRuntimeBridge>>,
    }

    impl SqlxDbAdapter {
        pub fn new(pool: sqlx::PgPool) -> Self {
            Self {
                pool,
                active_txs: BTreeMap::new(),
                next_tx_id: 1,
                bridge: None,
            }
        }

        pub fn with_bridge(mut self, bridge: Arc<dyn AsyncRuntimeBridge>) -> Self {
            self.bridge = Some(bridge);
            self
        }

        pub fn active_tx_count(&self) -> usize {
            self.active_txs.len()
        }

        fn map_sqlx_error(err: sqlx::Error) -> DbPortError {
            match err {
                sqlx::Error::Database(db_err) => {
                    if db_err.code().as_deref() == Some("40001") {
                        DbPortError::SerializationConflict
                    } else if db_err.is_unique_violation()
                        || db_err.is_foreign_key_violation()
                        || db_err.is_check_violation()
                    {
                        DbPortError::ConstraintViolation(db_err.message().to_string())
                    } else {
                        DbPortError::QueryRejected(db_err.message().to_string())
                    }
                }
                sqlx::Error::PoolTimedOut
                | sqlx::Error::PoolClosed
                | sqlx::Error::Io(_)
                | sqlx::Error::Tls(_) => DbPortError::ConnectionFailed(err.to_string()),
                other => DbPortError::QueryRejected(other.to_string()),
            }
        }

        fn decode_pg_row(row: &sqlx::postgres::PgRow) -> DbRow {
            let mut columns = BTreeMap::new();
            for (idx, col) in row.columns().iter().enumerate() {
                let name = col.name().to_string();
                let is_null = row.try_get_raw(idx).map(|v| v.is_null()).unwrap_or(true);
                let val = if is_null {
                    DbValue::Null
                } else if let Ok(v) = row.try_get::<bool, _>(idx) {
                    DbValue::Bool(v)
                } else if let Ok(v) = row.try_get::<i64, _>(idx) {
                    DbValue::Int64(v)
                } else if let Ok(v) = row.try_get::<i32, _>(idx) {
                    DbValue::Int64(i64::from(v))
                } else if let Ok(v) = row.try_get::<String, _>(idx) {
                    DbValue::Text(v)
                } else if let Ok(v) = row.try_get::<Vec<u8>, _>(idx) {
                    DbValue::Bytes(v)
                } else {
                    DbValue::Null
                };
                columns.insert(name, val);
            }
            DbRow { columns }
        }

        #[inline]
        fn starts_with_ignore_ascii_case(s: &str, prefix: &str) -> bool {
            s.as_bytes()
                .get(..prefix.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(prefix.as_bytes()))
        }

        #[inline]
        fn is_read_statement(sql: &str) -> bool {
            let trimmed = sql.trim_start();
            Self::starts_with_ignore_ascii_case(trimmed, "SELECT")
                || Self::starts_with_ignore_ascii_case(trimmed, "WITH")
                || Self::starts_with_ignore_ascii_case(trimmed, "EXPLAIN")
                || Self::starts_with_ignore_ascii_case(trimmed, "SHOW")
        }

        #[inline]
        fn has_returning_clause(sql: &str) -> bool {
            sql.as_bytes()
                .windows(11)
                .any(|w| w.eq_ignore_ascii_case(b" RETURNING "))
        }

        fn bind_params<'q>(
            sql: &'q str,
            params: &'q [DbValue],
        ) -> sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments> {
            let mut q = sqlx::query::<sqlx::Postgres>(sql);
            for param in params {
                q = match param {
                    DbValue::Null => q.bind(Option::<String>::None),
                    DbValue::Bool(b) => q.bind(*b),
                    DbValue::Int64(n) => q.bind(*n),
                    DbValue::Text(s) => q.bind(s.as_str()),
                    DbValue::Bytes(bytes) => q.bind(bytes.as_slice()),
                };
            }
            q
        }

        /// Opens a real Postgres transaction on `sqlx::PgPool` and returns its `DbTxToken`.
        pub async fn begin_tx_async(&mut self) -> Result<DbTxToken, DbPortError> {
            let tx = self.pool.begin().await.map_err(Self::map_sqlx_error)?;
            let id = self.next_tx_id;
            self.next_tx_id = self.next_tx_id.wrapping_add(1);
            self.active_txs.insert(id, tx);
            Ok(DbTxToken(id))
        }

        /// Executes a parameterized SQL query via `sqlx`, wrapping the result in
        /// `IngressTainted<DbQueryResult>` stamped with `jiff` UTC nanoseconds.
        pub async fn query_async(
            &mut self,
            query: DbQuery,
        ) -> Result<IngressTainted<DbQueryResult>, DbPortError> {
            let trimmed = query.sql.trim();
            if trimmed.is_empty() {
                return Err(DbPortError::QueryRejected(
                    "SQL query must not be empty".to_string(),
                ));
            }
            let is_read = Self::is_read_statement(trimmed);
            if query.read_only && !is_read {
                return Err(DbPortError::QueryRejected(
                    "mutating SQL forbidden on read_only query".to_string(),
                ));
            }
            let returns_rows = is_read || Self::has_returning_clause(trimmed);
            let origin = if is_read {
                "sqlx:postgres:read".to_string()
            } else {
                "sqlx:postgres:write".to_string()
            };

            let result = match query.tx_id {
                Some(DbTxToken(tx_id)) => {
                    let tx = self
                        .active_txs
                        .get_mut(&tx_id)
                        .ok_or(DbPortError::TxNotFound(tx_id))?;
                    let q = Self::bind_params(trimmed, &query.params);
                    if returns_rows {
                        let pg_rows = q.fetch_all(&mut **tx).await.map_err(Self::map_sqlx_error)?;
                        let rows: Vec<DbRow> = pg_rows.iter().map(Self::decode_pg_row).collect();
                        let rows_affected = if is_read { 0 } else { rows.len() as u64 };
                        DbQueryResult {
                            rows,
                            rows_affected,
                        }
                    } else {
                        let done = q.execute(&mut **tx).await.map_err(Self::map_sqlx_error)?;
                        DbQueryResult {
                            rows: Vec::new(),
                            rows_affected: done.rows_affected(),
                        }
                    }
                }
                None => {
                    let q = Self::bind_params(trimmed, &query.params);
                    if returns_rows {
                        let pg_rows = q
                            .fetch_all(&self.pool)
                            .await
                            .map_err(Self::map_sqlx_error)?;
                        let rows: Vec<DbRow> = pg_rows.iter().map(Self::decode_pg_row).collect();
                        let rows_affected = if is_read { 0 } else { rows.len() as u64 };
                        DbQueryResult {
                            rows,
                            rows_affected,
                        }
                    } else {
                        let done = q.execute(&self.pool).await.map_err(Self::map_sqlx_error)?;
                        DbQueryResult {
                            rows: Vec::new(),
                            rows_affected: done.rows_affected(),
                        }
                    }
                }
            };

            Ok(IngressTainted::new(
                result,
                HostPortKind::Db,
                origin,
                now_jiff_utc_ns(),
            ))
        }

        /// Commits an active `sqlx` transaction identified by `DbTxToken`.
        pub async fn commit_tx_async(&mut self, tx: DbTxToken) -> Result<(), DbPortError> {
            let handle = self
                .active_txs
                .remove(&tx.0)
                .ok_or(DbPortError::TxNotFound(tx.0))?;
            handle.commit().await.map_err(Self::map_sqlx_error)
        }

        /// Rolls back an active `sqlx` transaction identified by `DbTxToken`.
        pub async fn rollback_tx_async(&mut self, tx: DbTxToken) -> Result<(), DbPortError> {
            let handle = self
                .active_txs
                .remove(&tx.0)
                .ok_or(DbPortError::TxNotFound(tx.0))?;
            handle.rollback().await.map_err(Self::map_sqlx_error)
        }

        /// Synchronous firewalled query wrapper around `DbHostPort::query`.
        pub fn query_firewalled(
            &mut self,
            query: DbQuery,
        ) -> HostAdapterOutcome<IngressTainted<DbQueryResult>, DbPortError> {
            run_firewalled(HostPortKind::Db, "query", || self.query(query))
        }
    }

    impl DbHostPort for SqlxDbAdapter {
        fn begin_tx(&mut self) -> Result<DbTxToken, DbPortError> {
            let Some(bridge) = self.bridge.clone() else {
                return Err(DbPortError::ConnectionFailed(
                    "async runtime bridge not configured; call begin_tx_async or install an AsyncRuntimeBridge"
                        .to_string(),
                ));
            };
            drive_with_bridge(bridge.as_ref(), self.begin_tx_async()).ok_or_else(|| {
                DbPortError::ConnectionFailed(
                    "async runtime bridge dropped begin_tx future".to_string(),
                )
            })?
        }

        fn query(&mut self, query: DbQuery) -> Result<IngressTainted<DbQueryResult>, DbPortError> {
            let Some(bridge) = self.bridge.clone() else {
                return Err(DbPortError::ConnectionFailed(
                    "async runtime bridge not configured; call query_async or install an AsyncRuntimeBridge"
                        .to_string(),
                ));
            };
            drive_with_bridge(bridge.as_ref(), self.query_async(query)).ok_or_else(|| {
                DbPortError::ConnectionFailed(
                    "async runtime bridge dropped query future".to_string(),
                )
            })?
        }

        fn commit_tx(&mut self, tx: DbTxToken) -> Result<(), DbPortError> {
            let Some(bridge) = self.bridge.clone() else {
                return Err(DbPortError::ConnectionFailed(
                    "async runtime bridge not configured; call commit_tx_async or install an AsyncRuntimeBridge"
                        .to_string(),
                ));
            };
            drive_with_bridge(bridge.as_ref(), self.commit_tx_async(tx)).ok_or_else(|| {
                DbPortError::ConnectionFailed(
                    "async runtime bridge dropped commit_tx future".to_string(),
                )
            })?
        }

        fn rollback_tx(&mut self, tx: DbTxToken) -> Result<(), DbPortError> {
            let Some(bridge) = self.bridge.clone() else {
                return Err(DbPortError::ConnectionFailed(
                    "async runtime bridge not configured; call rollback_tx_async or install an AsyncRuntimeBridge"
                        .to_string(),
                ));
            };
            drive_with_bridge(bridge.as_ref(), self.rollback_tx_async(tx)).ok_or_else(|| {
                DbPortError::ConnectionFailed(
                    "async runtime bridge dropped rollback_tx future".to_string(),
                )
            })?
        }
    }

    // ------------------------------------------------------------------------
    // 6. AuthHostPort -> `jsonwebtoken` + `rustls`
    // ------------------------------------------------------------------------

    #[derive(Debug, Clone, Deserialize)]
    #[serde(untagged)]
    enum JwtAudienceWire {
        Single(String),
        Multiple(Vec<String>),
    }

    #[derive(Debug, Clone, Deserialize)]
    struct JwtWireClaims {
        sub: String,
        #[serde(default)]
        iss: String,
        aud: JwtAudienceWire,
        #[serde(default)]
        scope: Option<String>,
        #[serde(default)]
        scopes: Option<Vec<String>>,
        #[serde(default)]
        iat: i64,
        exp: i64,
        #[serde(default)]
        jti: String,
    }

    /// Production `AuthHostPort` backed by `jsonwebtoken` (JWT signature & claim
    /// verification) and `rustls` (`RootCertStore` + `CertificateDer` peer identity
    /// pinning with constant-time SHA-256 fingerprint checks).
    pub struct SotaAuthAdapter {
        decoding_key: jsonwebtoken::DecodingKey,
        algorithm: jsonwebtoken::Algorithm,
        expected_issuer: Option<String>,
        revoked_jtis: BTreeSet<String>,
        root_store: rustls::RootCertStore,
        pinned_tls_peers: BTreeMap<[u8; 32], TlsPeerIdentity>,
        min_tls_version: rustls::ProtocolVersion,
    }

    impl SotaAuthAdapter {
        /// Creates a new `SotaAuthAdapter` with a `jsonwebtoken::DecodingKey` and
        /// pinned algorithm (default minimum TLS protocol: TLS 1.3).
        pub fn new(
            decoding_key: jsonwebtoken::DecodingKey,
            algorithm: jsonwebtoken::Algorithm,
            expected_issuer: Option<String>,
        ) -> Self {
            Self {
                decoding_key,
                algorithm,
                expected_issuer,
                revoked_jtis: BTreeSet::new(),
                root_store: rustls::RootCertStore::empty(),
                pinned_tls_peers: BTreeMap::new(),
                min_tls_version: rustls::ProtocolVersion::TLSv1_3,
            }
        }

        /// Convenience constructor for HMAC-SHA256 symmetric JWT verification.
        pub fn from_hs256_secret(secret: &[u8], expected_issuer: Option<String>) -> Self {
            Self::new(
                jsonwebtoken::DecodingKey::from_secret(secret),
                jsonwebtoken::Algorithm::HS256,
                expected_issuer,
            )
        }

        /// Revokes a JWT by its `jti` identifier.
        pub fn revoke_jti(&mut self, jti: impl Into<String>) {
            self.revoked_jtis.insert(jti.into());
        }

        /// Adds a trusted root CA DER certificate into the `rustls::RootCertStore`.
        pub fn add_root_ca_der(&mut self, ca_der: Vec<u8>) -> Result<(), AuthPortError> {
            let cert = rustls::pki_types::CertificateDer::from(ca_der);
            self.root_store
                .add(cert)
                .map_err(|e| AuthPortError::UntrustedPeerCert(format!("root CA rejected: {e}")))
        }

        /// Pins a trusted mTLS peer leaf certificate (DER bytes) to its verified
        /// `TlsPeerIdentity`, keyed by its SHA-256 digest.
        pub fn register_tls_peer_der(&mut self, cert_der: &[u8], mut identity: TlsPeerIdentity) {
            let fp: [u8; 32] = Sha256::digest(cert_der).into();
            if identity.cert_fingerprint_hex.is_empty() {
                identity.cert_fingerprint_hex = CryptoDigest {
                    algorithm: HashAlgorithm::Sha256,
                    bytes: fp,
                }
                .to_hex();
            }
            if identity.protocol_version.is_empty() {
                identity.protocol_version = format!("{:?}", self.min_tls_version);
            }
            self.pinned_tls_peers.insert(fp, identity);
        }

        /// Returns the number of trusted root CAs currently loaded in `rustls::RootCertStore`.
        pub fn root_ca_count(&self) -> usize {
            self.root_store.len()
        }

        /// Firewalled JWT verification returning `HostAdapterOutcome<IngressTainted<AuthClaims>, _>`.
        pub fn verify_jwt_firewalled(
            &mut self,
            token: &str,
            expected_audience: &str,
            now_s: i64,
        ) -> HostAdapterOutcome<IngressTainted<AuthClaims>, AuthPortError> {
            run_firewalled(HostPortKind::Auth, "verify_jwt", || {
                self.verify_jwt(token, expected_audience, now_s)
            })
        }

        /// Firewalled mTLS peer verification returning `HostAdapterOutcome<IngressTainted<TlsPeerIdentity>, _>`.
        pub fn verify_tls_peer_firewalled(
            &mut self,
            cert_der: &[u8],
            expected_cn: &str,
        ) -> HostAdapterOutcome<IngressTainted<TlsPeerIdentity>, AuthPortError> {
            run_firewalled(HostPortKind::Auth, "verify_tls_peer", || {
                self.verify_tls_peer(cert_der, expected_cn)
            })
        }
    }

    impl AuthHostPort for SotaAuthAdapter {
        fn verify_jwt(
            &mut self,
            token: &str,
            expected_audience: &str,
            now_s: i64,
        ) -> Result<IngressTainted<AuthClaims>, AuthPortError> {
            if token.split('.').count() != 3 {
                return Err(AuthPortError::InvalidTokenFormat);
            }

            let mut validation = jsonwebtoken::Validation::new(self.algorithm);
            validation.validate_exp = false;
            validation.validate_aud = false;
            if let Some(ref iss) = self.expected_issuer {
                validation.set_issuer(&[iss]);
            }

            let decoded =
                jsonwebtoken::decode::<JwtWireClaims>(token, &self.decoding_key, &validation)
                    .map_err(|err| match err.kind() {
                        jsonwebtoken::errors::ErrorKind::InvalidToken
                        | jsonwebtoken::errors::ErrorKind::Base64(_)
                        | jsonwebtoken::errors::ErrorKind::Json(_)
                        | jsonwebtoken::errors::ErrorKind::Utf8(_) => {
                            AuthPortError::InvalidTokenFormat
                        }
                        jsonwebtoken::errors::ErrorKind::ExpiredSignature => {
                            AuthPortError::TokenExpired {
                                expired_at_s: 0,
                                now_s,
                            }
                        }
                        _ => AuthPortError::SignatureMismatch,
                    })?;

            let wire = decoded.claims;
            if !wire.jti.is_empty() && self.revoked_jtis.contains(&wire.jti) {
                return Err(AuthPortError::RevokedToken(wire.jti));
            }

            let aud_matches = match &wire.aud {
                JwtAudienceWire::Single(a) => a == expected_audience,
                JwtAudienceWire::Multiple(list) => list.iter().any(|a| a == expected_audience),
            };
            if !aud_matches {
                let actual_aud = match &wire.aud {
                    JwtAudienceWire::Single(a) => a.clone(),
                    JwtAudienceWire::Multiple(list) => list.first().cloned().unwrap_or_default(),
                };
                return Err(AuthPortError::AudienceMismatch {
                    expected: expected_audience.to_string(),
                    actual: actual_aud,
                });
            }
            if now_s >= wire.exp {
                return Err(AuthPortError::TokenExpired {
                    expired_at_s: wire.exp,
                    now_s,
                });
            }

            let mut scopes = BTreeSet::new();
            if let Some(scope_str) = wire.scope {
                for s in scope_str.split_whitespace() {
                    if !s.is_empty() {
                        scopes.insert(s.to_string());
                    }
                }
            }
            if let Some(scope_list) = wire.scopes {
                for s in scope_list {
                    if !s.is_empty() {
                        scopes.insert(s);
                    }
                }
            }

            let origin = format!("jwt:{}", wire.iss);
            let claims = AuthClaims {
                subject: wire.sub,
                issuer: wire.iss,
                audience: expected_audience.to_string(),
                scopes,
                issued_at_s: wire.iat,
                expires_at_s: wire.exp,
                jti: wire.jti,
            };

            Ok(IngressTainted::new(
                claims,
                HostPortKind::Auth,
                origin,
                now_jiff_utc_ns(),
            ))
        }

        fn verify_tls_peer(
            &mut self,
            cert_der: &[u8],
            expected_cn: &str,
        ) -> Result<IngressTainted<TlsPeerIdentity>, AuthPortError> {
            if cert_der.is_empty() || expected_cn.trim().is_empty() {
                return Err(AuthPortError::UntrustedPeerCert(expected_cn.to_string()));
            }
            let observed_fp: [u8; 32] = Sha256::digest(cert_der).into();

            let peer = self
                .pinned_tls_peers
                .iter()
                .find(|(pinned_fp, _)| bool::from(pinned_fp.ct_eq(&observed_fp)))
                .map(|(_, identity)| identity.clone())
                .ok_or_else(|| AuthPortError::UntrustedPeerCert(expected_cn.to_string()))?;

            if !bool::from(peer.common_name.as_bytes().ct_eq(expected_cn.as_bytes())) {
                return Err(AuthPortError::UntrustedPeerCert(peer.common_name));
            }

            let origin = format!("tls:{}", peer.common_name);
            Ok(IngressTainted::new(
                peer,
                HostPortKind::Auth,
                origin,
                now_jiff_utc_ns(),
            ))
        }
    }

    // ------------------------------------------------------------------------
    // 7. Unified SOTA Registry Constructor
    // ------------------------------------------------------------------------

    /// Constructs a `ZoneCHostAdapterRegistry` wired with all 6 SOTA production
    /// wheel adapters (`reqwest`, `sqlx`, `jiff`, `rust_decimal`,
    /// `blake3`/`sha2`/`subtle`, `jsonwebtoken`/`rustls`) plus a caller-supplied
    /// `EventBusHostPort`.
    pub fn build_sota_registry(
        http: ReqwestHttpAdapter,
        db: SqlxDbAdapter,
        events: Box<dyn EventBusHostPort>,
        clock: JiffClockAdapter,
        auth: SotaAuthAdapter,
    ) -> ZoneCHostAdapterRegistry {
        ZoneCHostAdapterRegistry::new(
            Box::new(http),
            Box::new(db),
            events,
            Box::new(clock),
            Box::new(RustDecimalAdapter::new()),
            Box::new(SotaCryptoAdapter::new()),
            Box::new(auth),
        )
    }

    #[cfg(test)]
    mod sota_tests {
        use super::super::verify_ingress;
        use super::*;

        #[test]
        fn test_jiff_clock_and_firewall_taint() {
            let mut clock = JiffClockAdapter::default();
            let m1 = clock.now_monotonic_firewalled().ok().expect("m1");
            let m2 = clock.advance_ns(1_000).expect("advance");
            assert!(m2 >= m1);
            let utc = clock.now_utc_firewalled().ok().expect("utc");
            assert_eq!(utc.source_port(), HostPortKind::MonotonicClock);
            let verified = verify_ingress(utc, "policy:jiff-utc", |ts| {
                if ts.0 > 0 {
                    Ok(())
                } else {
                    Err("non-positive timestamp".to_string())
                }
            })
            .expect("verified utc");
            assert!(verified.value().0 > 0);
        }

        #[test]
        fn test_rust_decimal_adapter_parity() {
            let dec = RustDecimalAdapter::new();
            let a = dec.parse("10.00").expect("parse a");
            let b = dec.parse("4").expect("parse b");
            let q = dec
                .div_firewalled(a, b, 2, RoundingMode::HalfEven)
                .ok()
                .expect("div");
            assert_eq!(q.format_canonical(), "2.50");

            let half_even = dec
                .div(
                    FixedDecimal::new(5, 0),
                    FixedDecimal::new(2, 0),
                    0,
                    RoundingMode::HalfEven,
                )
                .expect("half_even");
            assert_eq!(half_even, FixedDecimal::new(2, 0));
            assert_eq!(
                dec.div(a, FixedDecimal::new(0, 0), 2, RoundingMode::Truncate),
                Err(DecimalPortError::DivisionByZero)
            );
        }

        #[test]
        fn test_sota_crypto_adapter_vectors() {
            let crypto = SotaCryptoAdapter::new();
            let sha = crypto
                .hash_firewalled(HashAlgorithm::Sha256, "", b"abc")
                .ok()
                .expect("sha256");
            assert_eq!(
                sha.to_hex(),
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            );
            let b3 = crypto
                .hash_firewalled(HashAlgorithm::Blake3, "gift.v1", b"abc")
                .ok()
                .expect("blake3");
            assert_ne!(sha.bytes, b3.bytes);

            let mac = crypto
                .keyed_mac_firewalled(HashAlgorithm::Blake3, b"k", b"payload")
                .ok()
                .expect("mac");
            assert!(crypto.constant_time_eq(&mac.bytes, &mac.bytes));
            assert!(!crypto.constant_time_eq(&mac.bytes, &sha.bytes));
        }

        #[test]
        fn test_sota_auth_jwt_and_tls_peer() {
            #[derive(serde::Serialize)]
            struct TestClaims<'a> {
                sub: &'a str,
                iss: &'a str,
                aud: &'a str,
                scope: &'a str,
                iat: i64,
                exp: i64,
                jti: &'a str,
            }

            let secret = b"sota-test-hs256-secret";
            let token = jsonwebtoken::encode(
                &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256),
                &TestClaims {
                    sub: "svc-ledger",
                    iss: "gift-auth",
                    aud: "gift-ledger",
                    scope: "ledger:write ledger:read",
                    iat: 1_700_000_000,
                    exp: 1_900_000_000,
                    jti: "jti-sota-1",
                },
                &jsonwebtoken::EncodingKey::from_secret(secret),
            )
            .expect("encode jwt");

            let mut auth =
                SotaAuthAdapter::from_hs256_secret(secret, Some("gift-auth".to_string()));
            let tainted = auth
                .verify_jwt_firewalled(&token, "gift-ledger", 1_700_000_100)
                .ok()
                .expect("verify jwt");
            let verified = verify_ingress(tainted, "policy:sota-jwt", |c| {
                if c.scopes.contains("ledger:write") {
                    Ok(())
                } else {
                    Err("missing scope".to_string())
                }
            })
            .expect("verified jwt");
            assert_eq!(verified.value().subject, "svc-ledger");

            auth.revoke_jti("jti-sota-1");
            assert!(matches!(
                auth.verify_jwt_firewalled(&token, "gift-ledger", 1_700_000_100),
                HostAdapterOutcome::TypedErr(AuthPortError::RevokedToken(_))
            ));

            auth.register_tls_peer_der(
                b"SYNTHETIC-DER-CERT",
                TlsPeerIdentity {
                    common_name: "node-prod.gift.internal".to_string(),
                    spiffe_id: Some("spiffe://gift.internal/node-prod".to_string()),
                    cert_fingerprint_hex: String::new(),
                    protocol_version: String::new(),
                },
            );
            let tls_ok = auth
                .verify_tls_peer_firewalled(b"SYNTHETIC-DER-CERT", "node-prod.gift.internal")
                .ok()
                .expect("tls peer verified");
            assert_eq!(tls_ok.source_port(), HostPortKind::Auth);
        }

        #[test]
        fn test_reqwest_http_ssrf_and_scheme_firewall() {
            let mut http = ReqwestHttpAdapter::new(false).expect("reqwest client");
            let ssrf = http.execute_firewalled(HttpRequest {
                method: HttpMethod::Get,
                url: "https://169.254.169.254/latest/meta-data".to_string(),
                headers: BTreeMap::new(),
                body: Vec::new(),
                timeout_ms: 500,
                idempotency_key: None,
            });
            assert!(matches!(
                ssrf,
                HostAdapterOutcome::TypedErr(HttpPortError::SsrfBlocked(_))
            ));

            let bad_scheme = http.execute_firewalled(HttpRequest {
                method: HttpMethod::Get,
                url: "http://example.com/insecure".to_string(),
                headers: BTreeMap::new(),
                body: Vec::new(),
                timeout_ms: 500,
                idempotency_key: None,
            });
            assert!(matches!(
                bad_scheme,
                HostAdapterOutcome::TypedErr(HttpPortError::InvalidScheme(_))
            ));
        }
    }
}

// ============================================================================
// 8. Comprehensive Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    struct PanickingHttpPort;

    impl HttpHostPort for PanickingHttpPort {
        fn execute(
            &mut self,
            _request: HttpRequest,
        ) -> Result<IngressTainted<HttpResponse>, HttpPortError> {
            panic!("SECRET_API_TOKEN_99999 overflow in upstream driver");
        }
    }

    struct PanickingDbPort {
        rolled_back: Arc<Mutex<Vec<u64>>>,
    }

    impl DbHostPort for PanickingDbPort {
        fn begin_tx(&mut self) -> Result<DbTxToken, DbPortError> {
            Ok(DbTxToken(77))
        }

        fn query(&mut self, _query: DbQuery) -> Result<IngressTainted<DbQueryResult>, DbPortError> {
            panic!("index out of bounds in sqlx row decoder");
        }

        fn commit_tx(&mut self, _tx: DbTxToken) -> Result<(), DbPortError> {
            Ok(())
        }

        fn rollback_tx(&mut self, tx: DbTxToken) -> Result<(), DbPortError> {
            self.rolled_back
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(tx.0);
            Ok(())
        }
    }

    #[test]
    fn test_panic_firewall_contains_panic_and_strips_secret_payload() {
        let sim = SimHostAdapter::new(42, SimFaultConfig::default());
        let mut reg = ZoneCHostAdapterRegistry::new(
            Box::new(PanickingHttpPort),
            Box::new(sim.clone()),
            Box::new(sim.clone()),
            Box::new(sim.clone()),
            Box::new(sim.clone()),
            Box::new(sim.clone()),
            Box::new(sim),
        );

        let out = reg.http_execute(HttpRequest {
            method: HttpMethod::Get,
            url: "https://api.example.com/health".to_string(),
            headers: BTreeMap::new(),
            body: Vec::new(),
            timeout_ms: 1_000,
            idempotency_key: None,
        });

        let info = out.contained_panic().expect("panic must be contained");
        assert_eq!(info.port, HostPortKind::Http);
        assert_eq!(info.operation, "execute");
        assert_eq!(info.panic_kind, PanicKind::ArithmeticOverflow);
        assert!(info.quarantined);
        assert!(!info.to_string().contains("SECRET_API_TOKEN_99999"));
        assert!(reg.is_port_quarantined(HostPortKind::Http));
        assert_eq!(reg.telemetry().contained_panics, 1);

        reg.clear_port_quarantine(HostPortKind::Http);
        assert!(!reg.is_port_quarantined(HostPortKind::Http));
    }

    #[test]
    fn test_db_query_panic_triggers_automatic_quarantine_rollback() {
        let rolled_back = Arc::new(Mutex::new(Vec::new()));
        let sim = SimHostAdapter::new(99, SimFaultConfig::default());
        let mut reg = ZoneCHostAdapterRegistry::new(
            Box::new(sim.clone()),
            Box::new(PanickingDbPort {
                rolled_back: Arc::clone(&rolled_back),
            }),
            Box::new(sim.clone()),
            Box::new(sim.clone()),
            Box::new(sim.clone()),
            Box::new(sim.clone()),
            Box::new(sim),
        );

        let tx = reg.db_begin_tx().ok().expect("begin_tx must succeed");
        let out = reg.db_query(DbQuery {
            sql: "SELECT accounts".to_string(),
            params: Vec::new(),
            tx_id: Some(tx),
            read_only: true,
        });

        let info = out.contained_panic().expect("db panic must be contained");
        assert_eq!(info.panic_kind, PanicKind::IndexOutOfBounds);
        assert_eq!(reg.telemetry().auto_rollbacks_on_panic, 1);
        assert_eq!(
            *rolled_back.lock().unwrap_or_else(|e| e.into_inner()),
            vec![77]
        );
    }

    #[test]
    fn test_ingress_taint_and_verify_ingress_gate() {
        let tainted = IngressTainted::new(
            "amount=100".to_string(),
            HostPortKind::Http,
            "https://pay.example.com/hook",
            1_700_000_000_000_000_000,
        );
        assert_eq!(tainted.source_port(), HostPortKind::Http);
        assert_eq!(tainted.origin_tag(), "https://pay.example.com/hook");

        let rejected = verify_ingress(tainted.clone(), "policy:strict", |s| {
            if s.starts_with("verified:") {
                Ok(())
            } else {
                Err("missing verified prefix".to_string())
            }
        });
        assert!(matches!(
            rejected,
            Err(IngressPolicyError::PolicyRejected { .. })
        ));

        let empty_policy = verify_ingress(tainted.clone(), "   ", |_| Ok(()));
        assert_eq!(empty_policy, Err(IngressPolicyError::EmptyPolicyId));

        let verified = verify_ingress_map(
            tainted,
            "policy:parse-amount",
            Some(HostPortKind::Http),
            |raw| {
                raw.strip_prefix("amount=")
                    .ok_or_else(|| "bad prefix".to_string())?
                    .parse::<u64>()
                    .map_err(|e| e.to_string())
            },
        )
        .expect("valid ingress must unwrap");
        assert_eq!(*verified.value(), 100);
        assert_eq!(verified.policy_id(), "policy:parse-amount");
        assert_eq!(verified.into_value(), 100);
    }

    #[test]
    fn test_all_seven_ports_via_sim_registry() {
        let sim = SimHostAdapter::new(2026, SimFaultConfig::default());
        sim.register_http_route(
            HttpMethod::Get,
            "https://api.gift.dev/ping",
            HttpResponse {
                status_code: 200,
                headers: BTreeMap::new(),
                body: b"pong".to_vec(),
            },
        );
        let mut scopes = BTreeSet::new();
        scopes.insert("read".to_string());
        sim.register_jwt(
            "a.b.c",
            AuthClaims {
                subject: "alice".to_string(),
                issuer: "issuer".to_string(),
                audience: "aud".to_string(),
                scopes,
                issued_at_s: 100,
                expires_at_s: 500,
                jti: "jti-1".to_string(),
            },
        );
        sim.register_tls_peer(
            b"DER-CERT-01".to_vec(),
            TlsPeerIdentity {
                common_name: "node-1.gift.internal".to_string(),
                spiffe_id: Some("spiffe://gift.internal/node-1".to_string()),
                cert_fingerprint_hex: "deadbeef".to_string(),
                protocol_version: "TLSv1.3".to_string(),
            },
        );

        let mut reg = ZoneCHostAdapterRegistry::from_sim(sim.clone());

        // 1. HTTP + SSRF gate
        let ssrf = reg.http_execute(HttpRequest {
            method: HttpMethod::Get,
            url: "https://169.254.169.254/latest/meta-data".to_string(),
            headers: BTreeMap::new(),
            body: Vec::new(),
            timeout_ms: 500,
            idempotency_key: None,
        });
        assert!(matches!(
            ssrf,
            HostAdapterOutcome::TypedErr(HttpPortError::SsrfBlocked(_))
        ));

        let http_ok = reg
            .http_execute(HttpRequest {
                method: HttpMethod::Get,
                url: "https://api.gift.dev/ping".to_string(),
                headers: BTreeMap::new(),
                body: Vec::new(),
                timeout_ms: 500,
                idempotency_key: None,
            })
            .ok()
            .expect("registered route must succeed");
        let verified_http = verify_ingress(http_ok, "policy:http", |r| {
            if r.status_code == 200 {
                Ok(())
            } else {
                Err("non-200".to_string())
            }
        })
        .expect("http response verified");
        assert_eq!(verified_http.value().body, b"pong");

        // 2. DB transactional commit & rollback isolation
        let tx_rb = reg.db_begin_tx().ok().expect("tx_rb");
        let _ = reg.db_query(DbQuery {
            sql: "INSERT ledger".to_string(),
            params: vec![DbValue::Int64(999)],
            tx_id: Some(tx_rb),
            read_only: false,
        });
        assert!(reg.db_rollback_tx(tx_rb).is_ok());

        let tx_ok = reg.db_begin_tx().ok().expect("tx_ok");
        let _ = reg.db_query(DbQuery {
            sql: "INSERT ledger".to_string(),
            params: vec![DbValue::Int64(42)],
            tx_id: Some(tx_ok),
            read_only: false,
        });
        assert!(reg.db_commit_tx(tx_ok).is_ok());
        assert_eq!(sim.active_tx_count(), 0);

        let sel = reg
            .db_query(DbQuery {
                sql: "SELECT ledger".to_string(),
                params: Vec::new(),
                tx_id: None,
                read_only: true,
            })
            .ok()
            .expect("select must succeed");
        let verified_rows = verify_ingress(sel, "policy:db-read", |_| Ok(())).expect("verified");
        assert_eq!(verified_rows.value().rows.len(), 1);

        // 3. EventBus publish, idempotency dedup, and poll
        let receipt = reg
            .events_publish(EventEnvelope {
                topic: "orders".to_string(),
                partition_key: "acct-1".to_string(),
                payload: b"created".to_vec(),
                headers: BTreeMap::new(),
                idempotency_key: "k-1".to_string(),
            })
            .ok()
            .expect("publish ok");
        assert_eq!(receipt.offset, 0);

        let dup = reg.events_publish(EventEnvelope {
            topic: "orders".to_string(),
            partition_key: "acct-1".to_string(),
            payload: b"created".to_vec(),
            headers: BTreeMap::new(),
            idempotency_key: "k-1".to_string(),
        });
        assert!(matches!(
            dup,
            HostAdapterOutcome::TypedErr(EventBusPortError::DuplicateIdempotencyKey(_))
        ));

        let polled = reg.events_poll("orders", 10).ok().expect("poll ok");
        assert_eq!(polled.len(), 1);

        // 4. MonotonicClock strictly increasing
        let t1 = reg.clock_now_monotonic_ns().ok().expect("t1");
        let t2 = reg.clock_advance_ns(5_000).ok().expect("t2");
        let t3 = reg.clock_now_monotonic_ns().ok().expect("t3");
        assert!(t1 < t2 && t2 < t3);

        // 5. Decimal exact arithmetic & banker's rounding
        let a = reg.decimal_parse("10.00").ok().expect("parse a");
        let b = reg.decimal_parse("4").ok().expect("parse b");
        let q = reg
            .decimal_div(a, b, 2, RoundingMode::HalfEven)
            .ok()
            .expect("div");
        assert_eq!(q.format_canonical(), "2.50");

        let half_even = reg
            .decimal_div(
                FixedDecimal::new(5, 0),
                FixedDecimal::new(2, 0),
                0,
                RoundingMode::HalfEven,
            )
            .ok()
            .expect("half even");
        assert_eq!(half_even, FixedDecimal::new(2, 0));

        // 6. Crypto NIST SHA-256 vector, BLAKE3 separation, keyed MAC, constant-time eq
        let sha_abc = reg
            .crypto_hash(HashAlgorithm::Sha256, "", b"abc")
            .ok()
            .expect("sha256");
        assert_eq!(
            sha_abc.to_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let blake_abc = reg
            .crypto_hash(HashAlgorithm::Blake3, "", b"abc")
            .ok()
            .expect("blake3");
        assert_ne!(sha_abc.bytes, blake_abc.bytes);

        let mac1 = reg
            .crypto_keyed_mac(HashAlgorithm::Sha256, b"secret-key", b"msg")
            .ok()
            .expect("mac1");
        let mac2 = reg
            .crypto_keyed_mac(HashAlgorithm::Sha256, b"secret-key", b"msg")
            .ok()
            .expect("mac2");
        assert_eq!(
            reg.crypto_constant_time_eq(&mac1.bytes, &mac2.bytes).ok(),
            Some(true)
        );
        assert_eq!(
            reg.crypto_constant_time_eq(&mac1.bytes, &blake_abc.bytes)
                .ok(),
            Some(false)
        );

        // 7. Auth JWT + TLS peer + revocation
        let jwt_ok = reg
            .auth_verify_jwt("a.b.c", "aud", 200)
            .ok()
            .expect("jwt ok");
        let verified_claims = verify_ingress(jwt_ok, "policy:jwt", |c| {
            if c.subject == "alice" {
                Ok(())
            } else {
                Err("wrong subject".to_string())
            }
        })
        .expect("claims verified");
        assert_eq!(verified_claims.value().subject, "alice");

        let jwt_exp = reg.auth_verify_jwt("a.b.c", "aud", 500);
        assert!(matches!(
            jwt_exp,
            HostAdapterOutcome::TypedErr(AuthPortError::TokenExpired { .. })
        ));

        sim.revoke_jti("jti-1");
        let jwt_rev = reg.auth_verify_jwt("a.b.c", "aud", 200);
        assert!(matches!(
            jwt_rev,
            HostAdapterOutcome::TypedErr(AuthPortError::RevokedToken(_))
        ));

        let tls_ok = reg
            .auth_verify_tls_peer(b"DER-CERT-01", "node-1.gift.internal")
            .ok()
            .expect("tls ok");
        assert_eq!(tls_ok.source_port(), HostPortKind::Auth);
    }

    #[test]
    fn test_sim_host_adapter_dst_replay_determinism_and_conservation() {
        let report_a =
            run_sim_dst_parity_session(0xCAFE_BABE_0001, 128, SimFaultConfig::dst_chaos());
        let report_b =
            run_sim_dst_parity_session(0xCAFE_BABE_0001, 128, SimFaultConfig::dst_chaos());

        assert_eq!(
            report_a, report_b,
            "identical seed must yield bit-exact DST replay"
        );
        assert!(report_a.conservation_ok);
        assert_eq!(report_a.committed_vouchers + report_a.aborted_vouchers, 128);
        assert!(report_a.telemetry.contained_panics > 0);
        assert!(report_a.telemetry.typed_err_calls > 0);
    }

    #[test]
    fn test_ingress_tainted_debug_redacts_raw_payload() {
        let tainted = IngressTainted::new(
            "TOP_SECRET_BEARER_TOKEN_XYZ".to_string(),
            HostPortKind::Auth,
            "jwt:issuer",
            12345,
        );
        let dbg_out = format!("{tainted:?}");
        assert!(dbg_out.contains("[REDACTED_TAINTED_PAYLOAD]"));
        assert!(!dbg_out.contains("TOP_SECRET_BEARER_TOKEN_XYZ"));
    }

    #[test]
    fn test_ssrf_filter_blocks_ipv6_mapped_private_userinfo_and_obfuscated_ips() {
        for blocked in [
            "https://[::1]/admin",
            "https://[::1]:8443/admin",
            "https://[::ffff:127.0.0.1]/admin",
            "https://[::ffff:7f00:1]:8080/admin",
            "https://127.0.0.2/internal",
            "https://10.0.0.1/internal",
            "https://172.16.0.1/internal",
            "https://172.31.255.254/internal",
            "https://192.168.1.1/internal",
            "https://169.254.169.254/latest/meta-data",
            "https://user@api.example.com/hook",
            "https://2130706433/",
            "https://0177.0.0.1/",
            "https://0x7f000001/",
            "https://127.1/",
            "https://metadata.google.internal/computeMetadata/v1/",
            "https://metadata.goog/computeMetadata/v1/",
            "https://instance-data/latest/meta-data",
            "https://[64:ff9b::169.254.169.254]/latest/meta-data",
            "https://[64:ff9b:1::10.0.0.1]/internal",
            "https://[2002:7f00:0001::1]/admin",
            "https://[2001:0:4136:e378:8000:63bf:3fff:fdd2]/admin",
            "https://[fec0::1]/admin",
        ] {
            assert!(
                is_ssrf_blocked_url(blocked),
                "expected SSRF filter to block '{blocked}'"
            );
        }

        for allowed in [
            "https://api.gift.dev/ping",
            "https://api.gift.dev:443/ping",
            "https://93.184.216.34/resource",
            "https://172.32.0.1/public",
        ] {
            assert!(
                !is_ssrf_blocked_url(allowed),
                "expected SSRF filter to allow '{allowed}'"
            );
        }
    }

    #[test]
    fn test_sim_crypto_blake3_matches_real_blake3_crate() {
        let sim = SimHostAdapter::new(1, SimFaultConfig::default());
        let plain = sim.hash(HashAlgorithm::Blake3, "", b"abc").expect("blake3");
        assert_eq!(plain.bytes, *blake3::hash(b"abc").as_bytes());

        let derived = sim
            .hash(HashAlgorithm::Blake3, "gift.v1", b"abc")
            .expect("blake3 derive");
        let mut expected_der = blake3::Hasher::new_derive_key("gift.v1");
        expected_der.update(b"abc");
        assert_eq!(derived.bytes, *expected_der.finalize().as_bytes());

        let mac = sim
            .keyed_mac(HashAlgorithm::Blake3, b"k", b"payload")
            .expect("blake3 mac");
        let key_32 = *blake3::hash(b"k").as_bytes();
        let mut expected_mac = blake3::Hasher::new_keyed(&key_32);
        expected_mac.update(b"payload");
        assert_eq!(mac.bytes, *expected_mac.finalize().as_bytes());
    }
}
