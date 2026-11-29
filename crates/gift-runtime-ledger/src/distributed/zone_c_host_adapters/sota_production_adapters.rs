//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! SOTA Production Wheel Host Adapters (`#[cfg(feature = "sota-wheels")]`).

use super::{
    AuthClaims, AuthHostPort, AuthPortError, ClockPortError, CryptoDigest, CryptoHostPort,
    CryptoPortError, DbHostPort, DbPortError, DbQuery, DbQueryResult, DbRow, DbTxToken, DbValue,
    DecimalHostPort, DecimalPortError, EventBusHostPort, FixedDecimal, HashAlgorithm,
    HostAdapterOutcome, HostPortKind, HttpHostPort, HttpMethod, HttpPortError, HttpRequest,
    HttpResponse, IngressTainted, MAX_DECIMAL_SCALE, MAX_HTTP_RESPONSE_BYTES, MonotonicClockPort,
    MonotonicInstantNs, RoundingMode, TlsPeerIdentity, UtcTimestampNs, ZoneCHostAdapterRegistry,
    catch_host_panic, is_ssrf_blocked_url, pow10_i128,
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

    fn add(&self, lhs: FixedDecimal, rhs: FixedDecimal) -> Result<FixedDecimal, DecimalPortError> {
        let a = Self::to_rust_decimal(lhs)?;
        let b = Self::to_rust_decimal(rhs)?;
        let sum = a.checked_add(b).ok_or(DecimalPortError::Overflow)?;
        Ok(Self::from_rust_decimal(sum))
    }

    fn sub(&self, lhs: FixedDecimal, rhs: FixedDecimal) -> Result<FixedDecimal, DecimalPortError> {
        let a = Self::to_rust_decimal(lhs)?;
        let b = Self::to_rust_decimal(rhs)?;
        let diff = a.checked_sub(b).ok_or(DecimalPortError::Overflow)?;
        Ok(Self::from_rust_decimal(diff))
    }

    fn mul(&self, lhs: FixedDecimal, rhs: FixedDecimal) -> Result<FixedDecimal, DecimalPortError> {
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
                for ((ip, op), &bk) in ipad.iter_mut().zip(opad.iter_mut()).zip(block_key.iter()) {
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
            HttpPortError::TransportFailure("async runtime bridge dropped HTTP future".to_string())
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
        let mut q = sqlx::query::<sqlx::Postgres>(sqlx::AssertSqlSafe(sql));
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
            DbPortError::ConnectionFailed("async runtime bridge dropped query future".to_string())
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

struct GiftHs256Signer {
    secret: Vec<u8>,
}

impl jsonwebtoken::signature::Signer<Vec<u8>> for GiftHs256Signer {
    fn try_sign(&self, msg: &[u8]) -> Result<Vec<u8>, jsonwebtoken::signature::Error> {
        let digest = SotaCryptoAdapter::new()
            .keyed_mac(HashAlgorithm::Sha256, &self.secret, msg)
            .map_err(|_| jsonwebtoken::signature::Error::new())?;
        Ok(digest.bytes.to_vec())
    }
}

impl jsonwebtoken::crypto::JwtSigner for GiftHs256Signer {
    fn algorithm(&self) -> jsonwebtoken::Algorithm {
        jsonwebtoken::Algorithm::HS256
    }
}

struct GiftHs256Verifier {
    secret: Vec<u8>,
}

impl jsonwebtoken::signature::Verifier<Vec<u8>> for GiftHs256Verifier {
    fn verify(
        &self,
        msg: &[u8],
        signature: &Vec<u8>,
    ) -> Result<(), jsonwebtoken::signature::Error> {
        let expected = SotaCryptoAdapter::new()
            .keyed_mac(HashAlgorithm::Sha256, &self.secret, msg)
            .map_err(|_| jsonwebtoken::signature::Error::new())?;
        if signature.len() == expected.bytes.len()
            && bool::from(signature.as_slice().ct_eq(&expected.bytes))
        {
            Ok(())
        } else {
            Err(jsonwebtoken::signature::Error::new())
        }
    }
}

impl jsonwebtoken::crypto::JwtVerifier for GiftHs256Verifier {
    fn algorithm(&self) -> jsonwebtoken::Algorithm {
        jsonwebtoken::Algorithm::HS256
    }
}

fn gift_hs256_signer_factory(
    alg: &jsonwebtoken::Algorithm,
    key: &jsonwebtoken::EncodingKey,
) -> jsonwebtoken::errors::Result<Box<dyn jsonwebtoken::crypto::JwtSigner>> {
    if *alg != jsonwebtoken::Algorithm::HS256 {
        return Err(jsonwebtoken::errors::new_error(
            jsonwebtoken::errors::ErrorKind::InvalidAlgorithm,
        ));
    }
    Ok(Box::new(GiftHs256Signer {
        secret: key.as_bytes().to_vec(),
    }))
}

fn gift_hs256_verifier_factory(
    alg: &jsonwebtoken::Algorithm,
    key: &jsonwebtoken::DecodingKey,
) -> jsonwebtoken::errors::Result<Box<dyn jsonwebtoken::crypto::JwtVerifier>> {
    if *alg != jsonwebtoken::Algorithm::HS256 {
        return Err(jsonwebtoken::errors::new_error(
            jsonwebtoken::errors::ErrorKind::InvalidAlgorithm,
        ));
    }
    match key.kind() {
        jsonwebtoken::DecodingKeyKind::SecretOrDer(secret) => Ok(Box::new(GiftHs256Verifier {
            secret: secret.clone(),
        })),
        jsonwebtoken::DecodingKeyKind::RsaModulusExponent { .. } => Err(
            jsonwebtoken::errors::new_error(jsonwebtoken::errors::ErrorKind::InvalidKeyFormat),
        ),
    }
}

static GIFT_HS256_CRYPTO_PROVIDER: jsonwebtoken::crypto::CryptoProvider =
    jsonwebtoken::crypto::CryptoProvider {
        signer_factory: gift_hs256_signer_factory,
        verifier_factory: gift_hs256_verifier_factory,
        key_utils: jsonwebtoken::crypto::KeyUtils::new_unimplemented(),
    };

fn ensure_jwt_crypto_provider(alg: jsonwebtoken::Algorithm) -> Result<(), AuthPortError> {
    if jsonwebtoken::crypto::CryptoProvider::try_get_default().is_some() {
        return Ok(());
    }
    if alg == jsonwebtoken::Algorithm::HS256 {
        let _ = GIFT_HS256_CRYPTO_PROVIDER.install_default();
        if jsonwebtoken::crypto::CryptoProvider::try_get_default().is_some() {
            return Ok(());
        }
    }
    Err(AuthPortError::SignatureMismatch)
}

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
    pub fn from_hs256_secret(
        secret: &[u8],
        expected_issuer: Option<String>,
    ) -> Result<Self, AuthPortError> {
        let key = jsonwebtoken::DecodingKey::from_secret(secret)
            .map_err(|_| AuthPortError::InvalidTokenFormat)?;
        Ok(Self::new(
            key,
            jsonwebtoken::Algorithm::HS256,
            expected_issuer,
        ))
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
        ensure_jwt_crypto_provider(self.algorithm)?;

        let mut validation = jsonwebtoken::Validation::new(self.algorithm);
        validation.validate_exp = false;
        validation.validate_aud = false;
        if let Some(ref iss) = self.expected_issuer {
            validation.set_issuer(&[iss]);
        }

        let decoded = jsonwebtoken::decode::<JwtWireClaims>(token, &self.decoding_key, &validation)
            .map_err(|err| match err.kind() {
                jsonwebtoken::errors::ErrorKind::InvalidToken
                | jsonwebtoken::errors::ErrorKind::Base64(_)
                | jsonwebtoken::errors::ErrorKind::Json(_)
                | jsonwebtoken::errors::ErrorKind::Utf8(_) => AuthPortError::InvalidTokenFormat,
                jsonwebtoken::errors::ErrorKind::ExpiredSignature => AuthPortError::TokenExpired {
                    expired_at_s: 0,
                    now_s,
                },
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
// 7. `tonic` gRPC Endpoint, Metadata & Status Adapter
// ------------------------------------------------------------------------

/// Production `tonic` gRPC endpoint, metadata, and status adapter enforcing
/// SSRF/HTTPS validation, bounded timeouts, and `IngressTainted` wrapping.
#[derive(Debug, Clone)]
pub struct TonicGrpcEndpointAdapter {
    endpoint: tonic::transport::Endpoint,
    endpoint_uri: String,
    default_metadata: tonic::metadata::MetadataMap,
    connect_timeout_ms: u64,
    request_timeout_ms: u64,
}

impl TonicGrpcEndpointAdapter {
    /// Constructs a validated `tonic::transport::Endpoint` rejecting non-HTTPS
    /// schemes (unless `allow_plain_http` is set) and SSRF-blocked destinations.
    pub fn new(uri: &str, allow_plain_http: bool) -> Result<Self, HttpPortError> {
        if !uri.starts_with("https://") && !(allow_plain_http && uri.starts_with("http://")) {
            return Err(HttpPortError::InvalidScheme(uri.to_string()));
        }
        if is_ssrf_blocked_url(uri) {
            return Err(HttpPortError::SsrfBlocked(uri.to_string()));
        }
        let connect_timeout_ms = 5_000;
        let request_timeout_ms = 30_000;
        let endpoint = tonic::transport::Endpoint::from_shared(uri.to_string())
            .map_err(|e| HttpPortError::TransportFailure(format!("invalid gRPC endpoint: {e}")))?
            .connect_timeout(Duration::from_millis(connect_timeout_ms))
            .timeout(Duration::from_millis(request_timeout_ms))
            .tcp_nodelay(true);
        Ok(Self {
            endpoint,
            endpoint_uri: uri.to_string(),
            default_metadata: tonic::metadata::MetadataMap::new(),
            connect_timeout_ms,
            request_timeout_ms,
        })
    }

    /// Configures bounded connection and request timeouts on the underlying `tonic::transport::Endpoint`.
    pub fn with_timeouts(mut self, connect_timeout_ms: u64, request_timeout_ms: u64) -> Self {
        let conn = connect_timeout_ms.max(1);
        let req = request_timeout_ms.max(1);
        self.connect_timeout_ms = conn;
        self.request_timeout_ms = req;
        self.endpoint = self
            .endpoint
            .connect_timeout(Duration::from_millis(conn))
            .timeout(Duration::from_millis(req));
        self
    }

    /// Inserts an ASCII header entry into `tonic::metadata::MetadataMap`.
    pub fn insert_metadata(&mut self, key: &str, value: &str) -> Result<(), HttpPortError> {
        let meta_key = tonic::metadata::MetadataKey::from_bytes(key.as_bytes()).map_err(|e| {
            HttpPortError::TransportFailure(format!("invalid gRPC metadata key `{key}`: {e}"))
        })?;
        let meta_val = tonic::metadata::MetadataValue::try_from(value).map_err(|e| {
            HttpPortError::TransportFailure(format!("invalid gRPC metadata value: {e}"))
        })?;
        self.default_metadata.insert(meta_key, meta_val);
        Ok(())
    }

    /// Returns a reference to the configured `tonic::transport::Endpoint`.
    pub fn endpoint(&self) -> &tonic::transport::Endpoint {
        &self.endpoint
    }

    /// Returns the configured canonical endpoint URI string.
    pub fn endpoint_uri(&self) -> &str {
        &self.endpoint_uri
    }

    /// Returns the configured `tonic::metadata::MetadataMap`.
    pub fn metadata(&self) -> &tonic::metadata::MetadataMap {
        &self.default_metadata
    }

    /// Maps a `tonic::Status` into the unified Zone C `HttpPortError`.
    pub fn map_status_to_port_error(&self, status: &tonic::Status) -> HttpPortError {
        match status.code() {
            tonic::Code::DeadlineExceeded => HttpPortError::Timeout {
                timeout_ms: self.request_timeout_ms,
            },
            _ => HttpPortError::TransportFailure(format!(
                "gRPC {:?}: {}",
                status.code(),
                status.message()
            )),
        }
    }

    /// Converts a Zone C `HttpPortError` into a canonical `tonic::Status`.
    pub fn status_from_port_error(err: &HttpPortError) -> tonic::Status {
        match err {
            HttpPortError::InvalidScheme(msg) => {
                tonic::Status::new(tonic::Code::InvalidArgument, msg.clone())
            }
            HttpPortError::SsrfBlocked(msg) => {
                tonic::Status::new(tonic::Code::PermissionDenied, msg.clone())
            }
            HttpPortError::Timeout { timeout_ms } => tonic::Status::new(
                tonic::Code::DeadlineExceeded,
                format!("gRPC deadline exceeded after {timeout_ms}ms"),
            ),
            HttpPortError::TransportFailure(msg) => {
                tonic::Status::new(tonic::Code::Unavailable, msg.clone())
            }
        }
    }

    /// Wraps a `tonic::Status` and its metadata in `IngressTainted` stamped with `jiff` UTC nanoseconds.
    pub fn taint_status_summary(
        &self,
        status: &tonic::Status,
    ) -> IngressTainted<BTreeMap<String, String>> {
        let mut summary = BTreeMap::new();
        summary.insert("grpc-code".to_string(), format!("{:?}", status.code()));
        summary.insert("grpc-message".to_string(), status.message().to_string());
        for entry in status.metadata().iter() {
            if let tonic::metadata::KeyAndValueRef::Ascii(k, v) = entry
                && let Ok(val_str) = v.to_str()
            {
                summary.insert(k.as_str().to_string(), val_str.to_string());
            }
        }
        IngressTainted::new(
            summary,
            HostPortKind::Http,
            format!("grpc:{}", self.endpoint.uri()),
            now_jiff_utc_ns(),
        )
    }
}

// ------------------------------------------------------------------------
// 8. Unified SOTA Registry Constructor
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
        ensure_jwt_crypto_provider(jsonwebtoken::Algorithm::HS256).expect("install hs256 provider");
        let encoding_key =
            jsonwebtoken::EncodingKey::from_secret(secret).expect("valid hs256 encoding key");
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
            &encoding_key,
        )
        .expect("encode jwt");

        let mut auth = SotaAuthAdapter::from_hs256_secret(secret, Some("gift-auth".to_string()))
            .expect("hs256 auth adapter");
        assert!(SotaAuthAdapter::from_hs256_secret(b"", None).is_err());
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

    #[test]
    fn test_tonic_grpc_endpoint_adapter_and_sqlx_safe_bind() {
        let blocked = TonicGrpcEndpointAdapter::new("https://169.254.169.254:443", false);
        assert!(matches!(blocked, Err(HttpPortError::SsrfBlocked(_))));

        let bad_scheme = TonicGrpcEndpointAdapter::new("http://grpc.example.com:80", false);
        assert!(matches!(bad_scheme, Err(HttpPortError::InvalidScheme(_))));

        let mut adapter = TonicGrpcEndpointAdapter::new("https://grpc.example.com:443", false)
            .expect("valid tonic endpoint")
            .with_timeouts(1_500, 4_500);
        adapter
            .insert_metadata("x-gift-tenant", "prod-eu")
            .expect("valid metadata");
        assert_eq!(adapter.endpoint_uri(), "https://grpc.example.com:443");
        assert!(adapter.metadata().get("x-gift-tenant").is_some());

        let deadline = tonic::Status::new(tonic::Code::DeadlineExceeded, "timed out");
        assert_eq!(
            adapter.map_status_to_port_error(&deadline),
            HttpPortError::Timeout { timeout_ms: 4_500 }
        );
        let roundtrip_status = TonicGrpcEndpointAdapter::status_from_port_error(
            &HttpPortError::SsrfBlocked("blocked".to_string()),
        );
        assert_eq!(roundtrip_status.code(), tonic::Code::PermissionDenied);

        let tainted = adapter.taint_status_summary(&deadline);
        let verified = verify_ingress(tainted, "policy:tonic-status", |m| {
            if m.contains_key("grpc-code") {
                Ok(())
            } else {
                Err("missing grpc-code".to_string())
            }
        })
        .expect("verified status summary");
        assert_eq!(
            verified.value().get("grpc-message").map(String::as_str),
            Some("timed out")
        );

        let params = [DbValue::Int64(42), DbValue::Text("ok".to_string())];
        let _query = SqlxDbAdapter::bind_params("SELECT $1, $2", &params);
    }
}
