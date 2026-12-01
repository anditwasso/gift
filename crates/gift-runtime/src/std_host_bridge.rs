#![forbid(unsafe_code)]
//! High-level `std.sys.*` and `std.dist.*` production host-driver bridge (`StdHostBridge`).
//!
//! Wires `std.sys.{fs,net,http,io,crypto,secret,async_io}` and
//! `std.dist.{tx,outbox,observe,ratelimit,cache}` directly onto [`OsIoHost`],
//! [`GenerationalArena`], and [`StructuredScheduler`], enforcing fail-closed
//! capability checks, deterministic `BTreeMap` storage, bounded cardinality,
//! and explicit secret zeroization.

use core::fmt;
use core::hint::black_box;
use std::collections::BTreeMap;
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};

use crate::arena::{AllocKind, ArenaError, GenerationalArena};
use crate::async_sched::{
    NurseryPolicy, SchedError, SchedulerConfig, StepResult, StructuredScheduler, TaskContext,
    TaskOutcome, TaskSpec,
};
use crate::os_runtime::{OsCapabilities, OsIoError, OsIoHost, OsIoLimits};
use crate::std_registry::CapabilityGate;

/// Default hard memory quota for the bridge's [`GenerationalArena`] (4 MiB).
pub const DEFAULT_ARENA_MAX_BYTES: usize = 4 * 1024 * 1024;
/// Default maximum number of entries retained in [`BoundedCache`].
pub const DEFAULT_CACHE_MAX_ENTRIES: usize = 1024;
/// Default maximum total payload bytes retained in [`BoundedCache`] (8 MiB).
pub const DEFAULT_CACHE_MAX_BYTES: usize = 8 * 1024 * 1024;
/// Default maximum number of distinct metric series tracked in [`ObserveMetrics`].
pub const DEFAULT_OBSERVE_MAX_SERIES: usize = 256;
/// Default maximum number of distinct tenants tracked in [`RateLimiter`].
pub const DEFAULT_RATELIMIT_MAX_TENANTS: usize = 4096;

const FNV64_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
const FNV64_PRIME: u64 = 0x0000_0100_0000_01B3;
const BRIDGE_SECRET_DOMAIN_KEY: &[u8] = b"gift.std.sys.secret.seal.v1";

/// Unified error type returned by [`StdHostBridge`] operations.
#[derive(Debug)]
pub enum BridgeError {
    /// Required `std.*` module capability was not granted (fail-closed).
    CapabilityDenied(String),
    /// Underlying OS I/O host adapter error.
    OsIo(OsIoError),
    /// Generational arena allocation, bounds, or UAF error.
    Arena(ArenaError),
    /// Structured cooperative scheduler error.
    Scheduler(SchedError),
    /// Attempted to start a transaction while one is already active.
    TxActive,
    /// Attempted a transactional operation without an active transaction.
    NoActiveTx,
    /// Transaction was aborted and rolled back cleanly.
    TxAborted(String),
    /// Invalid or non-parseable network socket address.
    InvalidAddress(String),
    /// Malformed HTTP request path or HTTP/1.1 response payload.
    HttpParse(String),
    /// Bounded cache entry or byte quota exceeded.
    CacheQuotaExceeded { limit: usize, actual: usize },
    /// Observability metric cardinality limit exceeded.
    CardinalityLimitExceeded { limit: usize },
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CapabilityDenied(msg) => write!(f, "bridge capability denied: {msg}"),
            Self::OsIo(err) => write!(f, "os host error: {err}"),
            Self::Arena(err) => write!(f, "arena error: {err}"),
            Self::Scheduler(err) => write!(f, "scheduler error: {err:?}"),
            Self::TxActive => write!(f, "transaction is already active"),
            Self::NoActiveTx => write!(f, "no active transaction"),
            Self::TxAborted(reason) => write!(f, "transaction aborted and rolled back: {reason}"),
            Self::InvalidAddress(addr) => write!(f, "invalid socket address: `{addr}`"),
            Self::HttpParse(msg) => write!(f, "http/1.1 parse error: {msg}"),
            Self::CacheQuotaExceeded { limit, actual } => {
                write!(
                    f,
                    "cache value size {actual} exceeds quota of {limit} bytes"
                )
            }
            Self::CardinalityLimitExceeded { limit } => {
                write!(
                    f,
                    "observability cardinality limit of {limit} series exceeded"
                )
            }
        }
    }
}

impl std::error::Error for BridgeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::OsIo(err) => Some(err),
            Self::Arena(err) => Some(err),
            _ => None,
        }
    }
}

impl From<OsIoError> for BridgeError {
    fn from(err: OsIoError) -> Self {
        Self::OsIo(err)
    }
}

impl From<ArenaError> for BridgeError {
    fn from(err: ArenaError) -> Self {
        Self::Arena(err)
    }
}

impl From<SchedError> for BridgeError {
    fn from(err: SchedError) -> Self {
        Self::Scheduler(err)
    }
}

/// Parsed HTTP/1.1 response returned by [`StdHostBridge::sys_net_http_loopback_get`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status_code: u16,
    pub reason: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

/// Result of sealing and zeroizing a secret payload in [`GenerationalArena`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SealedSecretDigest {
    /// 256-bit deterministic constant-time keyed digest.
    pub digest: [u8; 32],
    /// Primary 64-bit authentication tag derived from `digest[0..8]`.
    pub tag_u64: u64,
    /// Byte length of the sealed secret before zeroization.
    pub len: usize,
    /// Cumulative secret zeroization count recorded by [`GenerationalArena`].
    pub secret_zeroizations: u64,
}

/// Transactional outbox event persisted atomically with [`TxStore`] commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxEntry {
    pub seq: u64,
    pub topic: String,
    pub key: String,
    pub payload: Vec<u8>,
    pub dispatched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TxMutation {
    Put(Vec<u8>),
    Delete,
}

#[derive(Debug, Default)]
struct ActiveTx {
    writes: BTreeMap<String, TxMutation>,
    staged_outbox: Vec<(String, String, Vec<u8>)>,
}

/// Deterministic transactional key-value store with atomic transactional [`OutboxEntry`] log.
#[derive(Debug)]
pub struct TxStore {
    committed: BTreeMap<String, Vec<u8>>,
    outbox: Vec<OutboxEntry>,
    next_outbox_seq: u64,
    commit_count: u64,
    rollback_count: u64,
    active: Option<ActiveTx>,
}

impl Default for TxStore {
    fn default() -> Self {
        Self::new()
    }
}

impl TxStore {
    /// Creates an empty deterministic transactional store.
    #[must_use]
    pub fn new() -> Self {
        Self {
            committed: BTreeMap::new(),
            outbox: Vec::new(),
            next_outbox_seq: 1,
            commit_count: 0,
            rollback_count: 0,
            active: None,
        }
    }

    /// Returns `true` if a transaction is currently open.
    #[must_use]
    pub const fn is_in_tx(&self) -> bool {
        self.active.is_some()
    }

    /// Begins a new atomic transaction.
    pub fn begin(&mut self) -> Result<(), BridgeError> {
        if self.active.is_some() {
            return Err(BridgeError::TxActive);
        }
        self.active = Some(ActiveTx::default());
        Ok(())
    }

    /// Stages a key-value write inside the active transaction.
    pub fn put(&mut self, key: impl Into<String>, value: Vec<u8>) -> Result<(), BridgeError> {
        let tx = self.active.as_mut().ok_or(BridgeError::NoActiveTx)?;
        tx.writes.insert(key.into(), TxMutation::Put(value));
        Ok(())
    }

    /// Stages a key deletion inside the active transaction.
    pub fn delete(&mut self, key: impl Into<String>) -> Result<(), BridgeError> {
        let tx = self.active.as_mut().ok_or(BridgeError::NoActiveTx)?;
        tx.writes.insert(key.into(), TxMutation::Delete);
        Ok(())
    }

    /// Stages an outbox event to be appended atomically upon [`Self::commit`].
    pub fn stage_outbox(
        &mut self,
        topic: impl Into<String>,
        key: impl Into<String>,
        payload: Vec<u8>,
    ) -> Result<(), BridgeError> {
        let tx = self.active.as_mut().ok_or(BridgeError::NoActiveTx)?;
        tx.staged_outbox.push((topic.into(), key.into(), payload));
        Ok(())
    }

    /// Reads the current value for `key`, reflecting uncommitted writes if a transaction is active.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&[u8]> {
        if let Some(tx) = &self.active
            && let Some(mutation) = tx.writes.get(key)
        {
            return match mutation {
                TxMutation::Put(val) => Some(val.as_slice()),
                TxMutation::Delete => None,
            };
        }
        self.committed.get(key).map(Vec::as_slice)
    }

    /// Reads only the committed value for `key`, ignoring any uncommitted transaction staging.
    #[must_use]
    pub fn get_committed(&self, key: &str) -> Option<&[u8]> {
        self.committed.get(key).map(Vec::as_slice)
    }

    /// Atomically commits all staged state mutations and outbox entries.
    pub fn commit(&mut self) -> Result<Vec<OutboxEntry>, BridgeError> {
        let tx = self.active.take().ok_or(BridgeError::NoActiveTx)?;
        for (k, mutation) in tx.writes {
            match mutation {
                TxMutation::Put(val) => {
                    self.committed.insert(k, val);
                }
                TxMutation::Delete => {
                    self.committed.remove(&k);
                }
            }
        }
        let mut newly_committed = Vec::with_capacity(tx.staged_outbox.len());
        for (topic, key, payload) in tx.staged_outbox {
            let entry = OutboxEntry {
                seq: self.next_outbox_seq,
                topic,
                key,
                payload,
                dispatched: false,
            };
            self.next_outbox_seq = self.next_outbox_seq.saturating_add(1);
            self.outbox.push(entry.clone());
            newly_committed.push(entry);
        }
        self.commit_count = self.commit_count.saturating_add(1);
        Ok(newly_committed)
    }

    /// Aborts the active transaction, discarding all staged writes and outbox entries.
    pub fn rollback(&mut self) -> Result<(), BridgeError> {
        if self.active.take().is_none() {
            return Err(BridgeError::NoActiveTx);
        }
        self.rollback_count = self.rollback_count.saturating_add(1);
        Ok(())
    }

    /// Returns all committed outbox entries in monotonic sequence order.
    #[must_use]
    pub fn outbox_entries(&self) -> &[OutboxEntry] {
        &self.outbox
    }

    /// Marks the committed outbox entry with sequence number `seq` as dispatched.
    pub fn mark_outbox_dispatched(&mut self, seq: u64) -> bool {
        if let Some(entry) = self.outbox.iter_mut().find(|e| e.seq == seq) {
            entry.dispatched = true;
            return true;
        }
        false
    }

    /// Returns the number of committed key-value entries.
    #[must_use]
    pub fn committed_len(&self) -> usize {
        self.committed.len()
    }

    /// Returns total committed transactions.
    #[must_use]
    pub const fn commit_count(&self) -> u64 {
        self.commit_count
    }

    /// Returns total rolled-back transactions.
    #[must_use]
    pub const fn rollback_count(&self) -> u64 {
        self.rollback_count
    }
}

/// Deterministic decision returned by [`RateLimiter::check`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitDecision {
    pub allowed: bool,
    pub remaining_tokens: u64,
    pub retry_after_ns: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TokenBucketState {
    available_scaled: u128,
    last_refill_ns: u64,
    last_limit: u64,
    last_window_ns: u64,
}

/// Deterministic integer-scaled token-bucket rate limiter keyed by tenant.
///
/// Uses `u128` fixed-point scaling (1 token = `window_ns` scaled units) so token
/// accrual is exact and 100% free of floating-point drift.
#[derive(Debug)]
pub struct RateLimiter {
    buckets: BTreeMap<String, TokenBucketState>,
    max_tenants: usize,
    total_allowed: u64,
    total_denied: u64,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new(DEFAULT_RATELIMIT_MAX_TENANTS)
    }
}

impl RateLimiter {
    /// Creates a rate limiter bounded to `max_tenants` tracked tenants.
    #[must_use]
    pub fn new(max_tenants: usize) -> Self {
        Self {
            buckets: BTreeMap::new(),
            max_tenants,
            total_allowed: 0,
            total_denied: 0,
        }
    }

    /// Evaluates whether `tenant` may consume 1 token at `now_ns` under `(limit, window_ns)`.
    pub fn check(
        &mut self,
        tenant: &str,
        now_ns: u64,
        limit: u64,
        window_ns: u64,
    ) -> RateLimitDecision {
        if limit == 0 {
            self.total_denied = self.total_denied.saturating_add(1);
            return RateLimitDecision {
                allowed: false,
                remaining_tokens: 0,
                retry_after_ns: window_ns,
            };
        }
        if window_ns == 0 {
            self.total_allowed = self.total_allowed.saturating_add(1);
            return RateLimitDecision {
                allowed: true,
                remaining_tokens: limit.saturating_sub(1),
                retry_after_ns: 0,
            };
        }

        let token_unit = u128::from(window_ns);
        let capacity = u128::from(limit).saturating_mul(token_unit);

        if !self.buckets.contains_key(tenant) && self.buckets.len() >= self.max_tenants {
            if let Some(oldest_key) = self
                .buckets
                .iter()
                .min_by_key(|(_, state)| state.last_refill_ns)
                .map(|(k, _)| k.clone())
            {
                self.buckets.remove(&oldest_key);
            } else {
                self.total_denied = self.total_denied.saturating_add(1);
                return RateLimitDecision {
                    allowed: false,
                    remaining_tokens: 0,
                    retry_after_ns: window_ns,
                };
            }
        }

        let state = self
            .buckets
            .entry(tenant.to_owned())
            .or_insert(TokenBucketState {
                available_scaled: capacity,
                last_refill_ns: now_ns,
                last_limit: limit,
                last_window_ns: window_ns,
            });

        if state.last_limit != limit || state.last_window_ns != window_ns {
            state.available_scaled = state.available_scaled.min(capacity);
            state.last_limit = limit;
            state.last_window_ns = window_ns;
        }

        let elapsed_ns = now_ns.saturating_sub(state.last_refill_ns);
        if elapsed_ns > 0 {
            let refill = u128::from(elapsed_ns).saturating_mul(u128::from(limit));
            state.available_scaled = state.available_scaled.saturating_add(refill).min(capacity);
            state.last_refill_ns = now_ns;
        }

        if state.available_scaled >= token_unit {
            state.available_scaled -= token_unit;
            let remaining = u64::try_from(state.available_scaled / token_unit).unwrap_or(u64::MAX);
            self.total_allowed = self.total_allowed.saturating_add(1);
            RateLimitDecision {
                allowed: true,
                remaining_tokens: remaining,
                retry_after_ns: 0,
            }
        } else {
            let deficit = token_unit - state.available_scaled;
            let retry_u128 = deficit.div_ceil(u128::from(limit));
            let retry_after_ns = u64::try_from(retry_u128).unwrap_or(u64::MAX);
            self.total_denied = self.total_denied.saturating_add(1);
            RateLimitDecision {
                allowed: false,
                remaining_tokens: 0,
                retry_after_ns,
            }
        }
    }

    /// Convenience boolean wrapper around [`Self::check`].
    pub fn allow(&mut self, tenant: &str, now_ns: u64, limit: u64, window_ns: u64) -> bool {
        self.check(tenant, now_ns, limit, window_ns).allowed
    }

    /// Returns cumulative allowed request count.
    #[must_use]
    pub const fn total_allowed(&self) -> u64 {
        self.total_allowed
    }

    /// Returns cumulative denied request count.
    #[must_use]
    pub const fn total_denied(&self) -> u64 {
        self.total_denied
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CacheEntry {
    value: Vec<u8>,
    last_access_tick: u64,
}

/// Deterministic bounded LRU cache using `BTreeMap` ordering.
#[derive(Debug)]
pub struct BoundedCache {
    max_entries: usize,
    max_bytes: usize,
    current_bytes: usize,
    tick: u64,
    entries: BTreeMap<String, CacheEntry>,
    lru_order: BTreeMap<u64, String>,
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl Default for BoundedCache {
    fn default() -> Self {
        Self::new(DEFAULT_CACHE_MAX_ENTRIES, DEFAULT_CACHE_MAX_BYTES)
    }
}

impl BoundedCache {
    /// Creates a bounded LRU cache enforcing both entry-count and byte quotas.
    #[must_use]
    pub fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            max_entries,
            max_bytes,
            current_bytes: 0,
            tick: 0,
            entries: BTreeMap::new(),
            lru_order: BTreeMap::new(),
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    /// Inserts or updates `key`, evicting least-recently-used entries as needed.
    pub fn put(&mut self, key: impl Into<String>, value: Vec<u8>) -> Result<(), BridgeError> {
        let key = key.into();
        if self.max_entries == 0 || value.len() > self.max_bytes {
            return Err(BridgeError::CacheQuotaExceeded {
                limit: self.max_bytes,
                actual: value.len(),
            });
        }

        if let Some(old) = self.entries.remove(&key) {
            self.current_bytes = self.current_bytes.saturating_sub(old.value.len());
            self.lru_order.remove(&old.last_access_tick);
        }

        while self.entries.len() >= self.max_entries
            || self.current_bytes.saturating_add(value.len()) > self.max_bytes
        {
            let Some((_, evict_key)) = self.lru_order.pop_first() else {
                break;
            };
            if let Some(evicted) = self.entries.remove(&evict_key) {
                self.current_bytes = self.current_bytes.saturating_sub(evicted.value.len());
                self.evictions = self.evictions.saturating_add(1);
            }
        }

        self.tick = self.tick.saturating_add(1);
        let access_tick = self.tick;
        self.current_bytes = self.current_bytes.saturating_add(value.len());
        self.lru_order.insert(access_tick, key.clone());
        self.entries.insert(
            key,
            CacheEntry {
                value,
                last_access_tick: access_tick,
            },
        );
        Ok(())
    }

    /// Looks up `key` and refreshes its LRU recency position on hit.
    pub fn get(&mut self, key: &str) -> Option<&[u8]> {
        if let Some(entry) = self.entries.get_mut(key) {
            let old_tick = entry.last_access_tick;
            self.lru_order.remove(&old_tick);
            self.tick = self.tick.saturating_add(1);
            entry.last_access_tick = self.tick;
            self.lru_order.insert(self.tick, key.to_owned());
            self.hits = self.hits.saturating_add(1);
            Some(entry.value.as_slice())
        } else {
            self.misses = self.misses.saturating_add(1);
            None
        }
    }

    /// Removes `key` from the cache if present.
    pub fn remove(&mut self, key: &str) -> Option<Vec<u8>> {
        let removed = self.entries.remove(key)?;
        self.current_bytes = self.current_bytes.saturating_sub(removed.value.len());
        self.lru_order.remove(&removed.last_access_tick);
        Some(removed.value)
    }

    /// Returns the number of cached entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when the cache contains no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns total cached payload bytes.
    #[must_use]
    pub const fn current_bytes(&self) -> usize {
        self.current_bytes
    }

    /// Returns cumulative cache hits.
    #[must_use]
    pub const fn hits(&self) -> u64 {
        self.hits
    }

    /// Returns cumulative cache misses.
    #[must_use]
    pub const fn misses(&self) -> u64 {
        self.misses
    }

    /// Returns cumulative LRU evictions.
    #[must_use]
    pub const fn evictions(&self) -> u64 {
        self.evictions
    }
}

/// Summary statistics for a recorded metric histogram series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetricSummary {
    pub count: u64,
    pub sum: u64,
    pub min: u64,
    pub max: u64,
}

/// Bounded-cardinality observability metrics registry for `std.dist.observe`.
#[derive(Debug)]
pub struct ObserveMetrics {
    max_series: usize,
    counters: BTreeMap<String, u64>,
    gauges: BTreeMap<String, i64>,
    histograms: BTreeMap<String, MetricSummary>,
    dropped_series: u64,
}

impl Default for ObserveMetrics {
    fn default() -> Self {
        Self::new(DEFAULT_OBSERVE_MAX_SERIES)
    }
}

impl ObserveMetrics {
    /// Creates an observability registry capped at `max_series` distinct series.
    #[must_use]
    pub fn new(max_series: usize) -> Self {
        Self {
            max_series,
            counters: BTreeMap::new(),
            gauges: BTreeMap::new(),
            histograms: BTreeMap::new(),
            dropped_series: 0,
        }
    }

    /// Returns total registered series across counters, gauges, and histograms.
    #[must_use]
    pub fn total_series(&self) -> usize {
        self.counters.len() + self.gauges.len() + self.histograms.len()
    }

    /// Returns the configured hard cardinality cap.
    #[must_use]
    pub const fn max_series(&self) -> usize {
        self.max_series
    }

    /// Returns the number of metric updates rejected due to cardinality overflow.
    #[must_use]
    pub const fn dropped_series(&self) -> u64 {
        self.dropped_series
    }

    fn ensure_capacity(&mut self, already_present: bool) -> Result<(), BridgeError> {
        if already_present || self.total_series() < self.max_series {
            Ok(())
        } else {
            self.dropped_series = self.dropped_series.saturating_add(1);
            Err(BridgeError::CardinalityLimitExceeded {
                limit: self.max_series,
            })
        }
    }

    /// Increments a monotonic counter series by `delta`.
    pub fn inc_counter(&mut self, name: &str, delta: u64) -> Result<u64, BridgeError> {
        self.ensure_capacity(self.counters.contains_key(name))?;
        let entry = self.counters.entry(name.to_owned()).or_insert(0);
        *entry = entry.saturating_add(delta);
        Ok(*entry)
    }

    /// Sets a gauge series to `value`.
    pub fn set_gauge(&mut self, name: &str, value: i64) -> Result<(), BridgeError> {
        self.ensure_capacity(self.gauges.contains_key(name))?;
        self.gauges.insert(name.to_owned(), value);
        Ok(())
    }

    /// Records a sample observation into a bounded summary/histogram series.
    pub fn record_sample(&mut self, name: &str, sample: u64) -> Result<MetricSummary, BridgeError> {
        self.ensure_capacity(self.histograms.contains_key(name))?;
        let summary = self
            .histograms
            .entry(name.to_owned())
            .and_modify(|s| {
                s.count = s.count.saturating_add(1);
                s.sum = s.sum.saturating_add(sample);
                if sample < s.min {
                    s.min = sample;
                }
                if sample > s.max {
                    s.max = sample;
                }
            })
            .or_insert(MetricSummary {
                count: 1,
                sum: sample,
                min: sample,
                max: sample,
            });
        Ok(*summary)
    }

    /// Returns the current value of counter `name`, if registered.
    #[must_use]
    pub fn counter(&self, name: &str) -> Option<u64> {
        self.counters.get(name).copied()
    }

    /// Returns the current value of gauge `name`, if registered.
    #[must_use]
    pub fn gauge(&self, name: &str) -> Option<i64> {
        self.gauges.get(name).copied()
    }

    /// Returns the current summary of histogram `name`, if registered.
    #[must_use]
    pub fn histogram(&self, name: &str) -> Option<MetricSummary> {
        self.histograms.get(name).copied()
    }
}

/// Production host-driver bridge wiring `std.sys.*` and `std.dist.*` onto
/// [`OsIoHost`], [`GenerationalArena`], [`StructuredScheduler`], and deterministic
/// distributed primitives (`TxStore` + `Outbox`, `RateLimiter`, `BoundedCache`, `ObserveMetrics`).
pub struct StdHostBridge {
    os_host: OsIoHost,
    arena: GenerationalArena,
    scheduler: StructuredScheduler,
    capability_gate: CapabilityGate,
    tx_store: TxStore,
    ratelimiter: RateLimiter,
    cache: BoundedCache,
    observe: ObserveMetrics,
}

impl StdHostBridge {
    /// Creates a new fail-closed [`StdHostBridge`] scoped to `sandbox_root`.
    #[must_use]
    pub fn new(sandbox_root: impl Into<PathBuf>) -> Self {
        Self {
            os_host: OsIoHost::new(sandbox_root),
            arena: GenerationalArena::new(DEFAULT_ARENA_MAX_BYTES),
            scheduler: StructuredScheduler::new(SchedulerConfig::default()),
            capability_gate: CapabilityGate::deny_all(),
            tx_store: TxStore::new(),
            ratelimiter: RateLimiter::default(),
            cache: BoundedCache::default(),
            observe: ObserveMetrics::default(),
        }
    }

    /// Configures [`OsCapabilities`] and synchronizes the bridge's [`CapabilityGate`].
    #[must_use]
    pub fn with_capabilities(mut self, capabilities: OsCapabilities) -> Self {
        self.os_host = self.os_host.with_capabilities(capabilities);
        self.capability_gate = capabilities.to_capability_gate();
        self
    }

    /// Configures a custom [`CapabilityGate`] and derives matching [`OsCapabilities`].
    #[must_use]
    pub fn with_capability_gate(mut self, gate: CapabilityGate) -> Self {
        self.os_host = self.os_host.with_capability_gate(&gate);
        self.capability_gate = gate;
        self
    }

    /// Configures custom [`OsIoLimits`] on the underlying [`OsIoHost`].
    #[must_use]
    pub fn with_os_limits(mut self, limits: OsIoLimits) -> Self {
        self.os_host = self.os_host.with_limits(limits);
        self
    }

    /// Configures a custom [`GenerationalArena`] byte quota.
    #[must_use]
    pub fn with_arena_quota(mut self, max_bytes: usize) -> Self {
        self.arena = GenerationalArena::new(max_bytes);
        self
    }

    /// Configures a custom [`SchedulerConfig`] for [`StructuredScheduler`].
    #[must_use]
    pub fn with_scheduler_config(mut self, config: SchedulerConfig) -> Self {
        self.scheduler = StructuredScheduler::new(config);
        self
    }

    /// Configures custom bounds for [`BoundedCache`].
    #[must_use]
    pub fn with_cache_limits(mut self, max_entries: usize, max_bytes: usize) -> Self {
        self.cache = BoundedCache::new(max_entries, max_bytes);
        self
    }

    /// Configures a custom maximum metric series cardinality for [`ObserveMetrics`].
    #[must_use]
    pub fn with_observe_max_series(mut self, max_series: usize) -> Self {
        self.observe = ObserveMetrics::new(max_series);
        self
    }

    /// Returns a read-only reference to the underlying [`OsIoHost`].
    #[must_use]
    pub const fn os_host(&self) -> &OsIoHost {
        &self.os_host
    }

    /// Returns a mutable reference to the underlying [`OsIoHost`].
    pub const fn os_host_mut(&mut self) -> &mut OsIoHost {
        &mut self.os_host
    }

    /// Returns a read-only reference to the underlying [`GenerationalArena`].
    #[must_use]
    pub const fn arena(&self) -> &GenerationalArena {
        &self.arena
    }

    /// Returns a mutable reference to the underlying [`GenerationalArena`].
    pub const fn arena_mut(&mut self) -> &mut GenerationalArena {
        &mut self.arena
    }

    /// Returns a read-only reference to the underlying [`StructuredScheduler`].
    #[must_use]
    pub const fn scheduler(&self) -> &StructuredScheduler {
        &self.scheduler
    }

    /// Returns a mutable reference to the underlying [`StructuredScheduler`].
    pub const fn scheduler_mut(&mut self) -> &mut StructuredScheduler {
        &mut self.scheduler
    }

    /// Returns a read-only reference to the active [`CapabilityGate`].
    #[must_use]
    pub const fn capability_gate(&self) -> &CapabilityGate {
        &self.capability_gate
    }

    /// Returns a read-only reference to the transactional [`TxStore`].
    #[must_use]
    pub const fn tx_store(&self) -> &TxStore {
        &self.tx_store
    }

    /// Returns a mutable reference to the transactional [`TxStore`].
    pub const fn tx_store_mut(&mut self) -> &mut TxStore {
        &mut self.tx_store
    }

    /// Returns a read-only reference to [`RateLimiter`].
    #[must_use]
    pub const fn ratelimiter(&self) -> &RateLimiter {
        &self.ratelimiter
    }

    /// Returns a read-only reference to [`BoundedCache`].
    #[must_use]
    pub const fn cache(&self) -> &BoundedCache {
        &self.cache
    }

    /// Returns a read-only reference to [`ObserveMetrics`].
    #[must_use]
    pub const fn observe(&self) -> &ObserveMetrics {
        &self.observe
    }

    fn require_module(&self, module_name: &str) -> Result<(), BridgeError> {
        self.capability_gate
            .check_module_access(module_name)
            .map(|_| ())
            .map_err(BridgeError::CapabilityDenied)
    }

    // -------------------------------------------------------------------------
    // std.sys.{fs, io}
    // -------------------------------------------------------------------------

    /// `std.sys.fs`: atomically writes `data` to `rel_path` inside the sandbox and reads it back.
    pub fn sys_fs_write_read(
        &mut self,
        rel_path: impl AsRef<Path>,
        data: &[u8],
    ) -> Result<Vec<u8>, BridgeError> {
        self.require_module("std.fs")?;
        let path = rel_path.as_ref();
        let written = self.os_host.fs_write_file_atomic(path, data)?;
        let read_back = self.os_host.fs_read_file(path)?;
        let _ = self.observe.inc_counter("sys.fs.write_read.ops", 1);
        let _ = self
            .observe
            .record_sample("sys.fs.write_read.bytes", written as u64);
        Ok(read_back)
    }

    /// `std.sys.io`: writes `data` atomically to a sandboxed stream target path.
    pub fn sys_io_write(
        &mut self,
        rel_path: impl AsRef<Path>,
        data: &[u8],
    ) -> Result<usize, BridgeError> {
        self.require_module("std.io")?;
        let written = self.os_host.fs_write_file_atomic(rel_path, data)?;
        let _ = self.observe.inc_counter("sys.io.write.ops", 1);
        Ok(written)
    }

    /// `std.sys.io`: reads bytes from a sandboxed stream target path.
    pub fn sys_io_read(&mut self, rel_path: impl AsRef<Path>) -> Result<Vec<u8>, BridgeError> {
        self.require_module("std.io")?;
        let bytes = self.os_host.fs_read_file(rel_path)?;
        let _ = self.observe.inc_counter("sys.io.read.ops", 1);
        Ok(bytes)
    }

    // -------------------------------------------------------------------------
    // std.sys.{net, http}
    // -------------------------------------------------------------------------

    /// `std.sys.net`: binds a real loopback TCP listener on `127.0.0.1:<port>`.
    pub fn sys_net_tcp_bind_loopback(&mut self, port: u16) -> Result<TcpListener, BridgeError> {
        self.require_module("std.net")?;
        let listener = self.os_host.tcp_bind_loopback(port)?;
        let _ = self.observe.inc_counter("sys.net.bind.ops", 1);
        Ok(listener)
    }

    /// `std.sys.net`: executes a raw bounded TCP request/response exchange on loopback.
    pub fn sys_net_tcp_exchange(
        &mut self,
        addr: SocketAddr,
        request: &[u8],
    ) -> Result<Vec<u8>, BridgeError> {
        self.require_module("std.net")?;
        let response = self.os_host.tcp_exchange(addr, request)?;
        let _ = self.observe.inc_counter("sys.net.exchange.ops", 1);
        Ok(response)
    }

    /// `std.sys.http`: executes a real HTTP/1.1 `GET` over [`OsIoHost::tcp_exchange`] on loopback.
    pub fn sys_net_http_loopback_get(
        &mut self,
        host_port: &str,
        path: &str,
    ) -> Result<HttpResponse, BridgeError> {
        self.require_module("std.http")?;
        validate_http_path(path)?;
        let addr = parse_socket_addr(host_port)?;

        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\nUser-Agent: gift-std-host-bridge/0.2\r\n\r\n"
        );
        let raw_response = self.os_host.tcp_exchange(addr, request.as_bytes())?;
        let parsed = parse_http_response(&raw_response)?;

        let _ = self.observe.inc_counter("sys.http.get.ops", 1);
        let _ = self
            .observe
            .record_sample("sys.http.get.response_bytes", raw_response.len() as u64);
        Ok(parsed)
    }

    // -------------------------------------------------------------------------
    // std.sys.{crypto, secret}
    // -------------------------------------------------------------------------

    /// `std.sys.crypto`: computes a deterministic 256-bit constant-time keyed HMAC-FNV digest.
    #[must_use]
    pub fn sys_crypto_hmac_digest(key: &[u8], msg: &[u8]) -> [u8; 32] {
        hmac_fnv256(key, msg)
    }

    /// `std.sys.crypto`: constant-time byte-slice equality comparison.
    #[must_use]
    pub fn sys_crypto_ct_eq(a: &[u8], b: &[u8]) -> bool {
        constant_time_eq(a, b)
    }

    /// `std.sys.secret`: allocates `secret_bytes` in [`GenerationalArena`] with
    /// [`AllocKind::Secret`], computes a constant-time HMAC-FNV digest over the arena
    /// buffer, and unconditionally deallocates and zeroizes the slot before returning.
    pub fn sys_secret_seal_and_zeroize(
        &mut self,
        secret_bytes: &[u8],
    ) -> Result<SealedSecretDigest, BridgeError> {
        self.require_module("std.secret")?;
        let handle = self.arena.alloc_bytes(secret_bytes, AllocKind::Secret)?;
        let digest_res = self
            .arena
            .read_slice(handle, 0, secret_bytes.len())
            .map(|slice| hmac_fnv256(BRIDGE_SECRET_DOMAIN_KEY, slice));
        let dealloc_res = self.arena.dealloc(handle);

        let digest = digest_res?;
        dealloc_res?;

        let mut tag_bytes = [0u8; 8];
        tag_bytes.copy_from_slice(&digest[..8]);
        let tag_u64 = u64::from_le_bytes(tag_bytes);
        let secret_zeroizations = self.arena.stats().secret_zeroizations;
        let _ = self.observe.inc_counter("sys.secret.seal.ops", 1);

        Ok(SealedSecretDigest {
            digest,
            tag_u64,
            len: secret_bytes.len(),
            secret_zeroizations,
        })
    }

    // -------------------------------------------------------------------------
    // std.sys.async_io
    // -------------------------------------------------------------------------

    /// `std.sys.async_io`: opens a structured nursery on [`StructuredScheduler`],
    /// spawns `task_spec` with `step_fn`, and joins the nursery to completion.
    pub fn sys_async_io_run_task<F>(
        &mut self,
        nursery_name: impl Into<String>,
        policy: NurseryPolicy,
        deadline_ns: Option<u64>,
        task_spec: TaskSpec,
        step_fn: F,
    ) -> Result<TaskOutcome, BridgeError>
    where
        F: FnMut(&TaskContext) -> StepResult + 'static,
    {
        self.require_module("std.async_io")?;
        let nursery = self
            .scheduler
            .open_nursery(None, nursery_name, policy, deadline_ns)?;
        let _task_id = self.scheduler.spawn_task(nursery, task_spec, step_fn)?;
        let outcome = self.scheduler.join_nursery(nursery)?;
        let _ = self.observe.inc_counter("sys.async_io.tasks.completed", 1);
        Ok(outcome)
    }

    // -------------------------------------------------------------------------
    // std.dist.{tx, outbox}
    // -------------------------------------------------------------------------

    /// `std.dist.tx` + `std.dist.outbox`: atomically updates `key -> val` and appends
    /// a transactional outbox entry for `event_topic`, rolling back on any failure.
    pub fn dist_tx_with_outbox(
        &mut self,
        key: impl Into<String>,
        val: Vec<u8>,
        event_topic: impl Into<String>,
    ) -> Result<OutboxEntry, BridgeError> {
        self.dist_tx_with_outbox_guarded(key, val, event_topic, |_, _| Ok(()))
    }

    /// Executes an atomic `TxStore` write + outbox append guarded by `pre_commit_check`.
    /// If `pre_commit_check` returns `Err(reason)`, the entire transaction (state write
    /// and outbox entry) is rolled back cleanly.
    pub fn dist_tx_with_outbox_guarded<F>(
        &mut self,
        key: impl Into<String>,
        val: Vec<u8>,
        event_topic: impl Into<String>,
        pre_commit_check: F,
    ) -> Result<OutboxEntry, BridgeError>
    where
        F: FnOnce(&str, &[u8]) -> Result<(), String>,
    {
        self.require_module("std.tx")?;
        self.require_module("std.outbox")?;

        let key_str = key.into();
        let topic_str = event_topic.into();
        if topic_str.trim().is_empty() {
            return Err(BridgeError::TxAborted(String::from(
                "outbox event topic must not be empty",
            )));
        }

        self.tx_store.begin()?;
        let tx_result = (|| -> Result<OutboxEntry, BridgeError> {
            self.tx_store.put(key_str.clone(), val.clone())?;
            self.tx_store
                .stage_outbox(topic_str, key_str.clone(), val.clone())?;
            if let Err(reason) = pre_commit_check(&key_str, &val) {
                return Err(BridgeError::TxAborted(reason));
            }
            let mut committed = self.tx_store.commit()?;
            committed.pop().ok_or_else(|| {
                BridgeError::TxAborted(String::from("missing committed outbox entry"))
            })
        })();

        match tx_result {
            Ok(entry) => {
                let _ = self.observe.inc_counter("dist.tx.commits", 1);
                Ok(entry)
            }
            Err(err) => {
                if self.tx_store.is_in_tx() {
                    let _ = self.tx_store.rollback();
                }
                let _ = self.observe.inc_counter("dist.tx.rollbacks", 1);
                Err(err)
            }
        }
    }

    // -------------------------------------------------------------------------
    // std.dist.ratelimit
    // -------------------------------------------------------------------------

    /// `std.dist.ratelimit`: deterministic token-bucket rate limiter returning `true`
    /// if `tenant` is allowed at `now_ns` under `(limit, window_ns)`.
    ///
    /// Fails closed (`false`) if `std.ratelimit` (`AllowClock`) capability is denied.
    pub fn dist_ratelimit_allow(
        &mut self,
        tenant: &str,
        now_ns: u64,
        limit: u64,
        window_ns: u64,
    ) -> bool {
        if self.require_module("std.ratelimit").is_err() {
            let _ = self.observe.inc_counter("dist.ratelimit.cap_denied", 1);
            return false;
        }
        let allowed = self.ratelimiter.allow(tenant, now_ns, limit, window_ns);
        let metric = if allowed {
            "dist.ratelimit.allowed"
        } else {
            "dist.ratelimit.denied"
        };
        let _ = self.observe.inc_counter(metric, 1);
        allowed
    }

    /// `std.dist.ratelimit`: detailed decision including remaining tokens and `retry_after_ns`.
    pub fn dist_ratelimit_check(
        &mut self,
        tenant: &str,
        now_ns: u64,
        limit: u64,
        window_ns: u64,
    ) -> Result<RateLimitDecision, BridgeError> {
        self.require_module("std.ratelimit")?;
        let decision = self.ratelimiter.check(tenant, now_ns, limit, window_ns);
        let metric = if decision.allowed {
            "dist.ratelimit.allowed"
        } else {
            "dist.ratelimit.denied"
        };
        let _ = self.observe.inc_counter(metric, 1);
        Ok(decision)
    }

    // -------------------------------------------------------------------------
    // std.dist.cache
    // -------------------------------------------------------------------------

    /// `std.dist.cache`: inserts `key -> value` into the bounded LRU cache.
    pub fn dist_cache_put(
        &mut self,
        key: impl Into<String>,
        value: Vec<u8>,
    ) -> Result<(), BridgeError> {
        self.require_module("std.cache")?;
        self.cache.put(key, value)?;
        let _ = self.observe.inc_counter("dist.cache.puts", 1);
        Ok(())
    }

    /// `std.dist.cache`: looks up `key` in the bounded LRU cache.
    pub fn dist_cache_get(&mut self, key: &str) -> Result<Option<Vec<u8>>, BridgeError> {
        self.require_module("std.cache")?;
        let found = self.cache.get(key).map(<[u8]>::to_vec);
        let metric = if found.is_some() {
            "dist.cache.hits"
        } else {
            "dist.cache.misses"
        };
        let _ = self.observe.inc_counter(metric, 1);
        Ok(found)
    }

    // -------------------------------------------------------------------------
    // std.dist.observe
    // -------------------------------------------------------------------------

    /// `std.dist.observe`: increments a bounded-cardinality counter series.
    pub fn dist_observe_inc_counter(&mut self, name: &str, delta: u64) -> Result<u64, BridgeError> {
        self.require_module("std.observe")?;
        self.observe.inc_counter(name, delta)
    }

    /// `std.dist.observe`: sets a bounded-cardinality gauge series.
    pub fn dist_observe_set_gauge(&mut self, name: &str, value: i64) -> Result<(), BridgeError> {
        self.require_module("std.observe")?;
        self.observe.set_gauge(name, value)
    }

    /// `std.dist.observe`: records a sample into a bounded-cardinality histogram series.
    pub fn dist_observe_record_sample(
        &mut self,
        name: &str,
        sample: u64,
    ) -> Result<MetricSummary, BridgeError> {
        self.require_module("std.observe")?;
        self.observe.record_sample(name, sample)
    }
}

fn validate_http_path(path: &str) -> Result<(), BridgeError> {
    if !path.starts_with('/') {
        return Err(BridgeError::HttpParse(format!(
            "HTTP path must start with `/`, got `{path}`"
        )));
    }
    if path
        .bytes()
        .any(|b| matches!(b, b'\r' | b'\n' | b'\0' | b' '))
    {
        return Err(BridgeError::HttpParse(String::from(
            "HTTP path contains forbidden control or whitespace characters",
        )));
    }
    Ok(())
}

fn parse_socket_addr(host_port: &str) -> Result<SocketAddr, BridgeError> {
    if let Ok(addr) = host_port.parse::<SocketAddr>() {
        return Ok(addr);
    }
    if let Some(port) = host_port.strip_prefix("localhost:") {
        let normalized = format!("127.0.0.1:{port}");
        if let Ok(addr) = normalized.parse::<SocketAddr>() {
            return Ok(addr);
        }
    }
    Err(BridgeError::InvalidAddress(host_port.to_owned()))
}

fn parse_http_response(raw: &[u8]) -> Result<HttpResponse, BridgeError> {
    let (head_bytes, body_bytes) = if let Some(pos) = find_subsequence(raw, b"\r\n\r\n") {
        (&raw[..pos], &raw[pos + 4..])
    } else if let Some(pos) = find_subsequence(raw, b"\n\n") {
        (&raw[..pos], &raw[pos + 2..])
    } else {
        return Err(BridgeError::HttpParse(String::from(
            "missing HTTP header/body terminator",
        )));
    };

    let head_str = std::str::from_utf8(head_bytes)
        .map_err(|_| BridgeError::HttpParse(String::from("non-UTF-8 HTTP response headers")))?;
    let mut lines = head_str.lines();
    let status_line = lines
        .next()
        .ok_or_else(|| BridgeError::HttpParse(String::from("empty HTTP status line")))?;

    let mut parts = status_line.splitn(3, ' ');
    let version = parts
        .next()
        .ok_or_else(|| BridgeError::HttpParse(String::from("missing HTTP version")))?;
    if !version.starts_with("HTTP/1.") {
        return Err(BridgeError::HttpParse(format!(
            "unsupported HTTP version `{version}`"
        )));
    }
    let code_str = parts
        .next()
        .ok_or_else(|| BridgeError::HttpParse(String::from("missing HTTP status code")))?;
    let status_code = code_str
        .parse::<u16>()
        .map_err(|_| BridgeError::HttpParse(format!("invalid HTTP status code `{code_str}`")))?;
    let reason = parts.next().unwrap_or("").trim().to_owned();

    let mut headers = BTreeMap::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (name, value) = trimmed.split_once(':').ok_or_else(|| {
            BridgeError::HttpParse(format!("malformed HTTP header line `{trimmed}`"))
        })?;
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
    }

    Ok(HttpResponse {
        status_code,
        reason,
        headers,
        body: body_bytes.to_vec(),
    })
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// 4-lane domain-separated HMAC-FNV-256 computed without secret-dependent branches.
fn hmac_fnv256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    const LANE_SALTS: [u64; 4] = [
        0x243F_6A88_85A3_08D3,
        0x1319_8A2E_0370_7344,
        0xA409_3822_299F_31D0,
        0x082E_FA98_EC4E_6C89,
    ];

    let mut key_block = [0u8; 64];
    if key.len() <= 64 {
        key_block[..key.len()].copy_from_slice(key);
    } else {
        for (lane, &salt) in LANE_SALTS.iter().enumerate() {
            let h = fnv64_update(FNV64_OFFSET_BASIS ^ salt, key);
            key_block[lane * 8..(lane + 1) * 8].copy_from_slice(&h.to_le_bytes());
        }
    }

    let mut ipad = [0u8; 64];
    let mut opad = [0u8; 64];
    for i in 0..64 {
        ipad[i] = key_block[i] ^ 0x36;
        opad[i] = key_block[i] ^ 0x5c;
    }

    let mut inner_digest = [0u8; 32];
    for (lane, &salt) in LANE_SALTS.iter().enumerate() {
        let mut acc = FNV64_OFFSET_BASIS ^ salt;
        acc = fnv64_update(acc, &ipad);
        acc = fnv64_update(acc, msg);
        acc = fnv64_update(acc, &(msg.len() as u64).to_le_bytes());
        inner_digest[lane * 8..(lane + 1) * 8].copy_from_slice(&acc.to_le_bytes());
    }

    let mut out = [0u8; 32];
    for (lane, &salt) in LANE_SALTS.iter().enumerate() {
        let mut acc = FNV64_OFFSET_BASIS ^ salt.rotate_left(17);
        acc = fnv64_update(acc, &opad);
        acc = fnv64_update(acc, &inner_digest);
        out[lane * 8..(lane + 1) * 8].copy_from_slice(&acc.to_le_bytes());
    }
    out
}

#[inline]
fn fnv64_update(mut acc: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        acc ^= u64::from(b);
        acc = acc.wrapping_mul(FNV64_PRIME);
    }
    acc
}

/// Constant-time byte-slice equality using `black_box` to deter branch short-circuiting.
#[inline(never)]
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    black_box(diff) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;

    use crate::os_runtime::{AuditDecision, OsEffectKind};

    static SANDBOX_SEQ: AtomicU64 = AtomicU64::new(1);

    struct TempSandbox {
        dir: PathBuf,
    }

    impl TempSandbox {
        fn new(label: &str) -> Self {
            let seq = SANDBOX_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "gift_std_host_bridge_{label}_{}_{seq}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("create temp sandbox dir");
            Self { dir }
        }

        fn path(&self) -> &Path {
            &self.dir
        }
    }

    impl Drop for TempSandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn live_http_loopback_get_server_and_client() {
        let sandbox = TempSandbox::new("http_loopback");
        let mut bridge =
            StdHostBridge::new(sandbox.path()).with_capabilities(OsCapabilities::allow_all());

        let listener = bridge
            .sys_net_tcp_bind_loopback(0)
            .expect("bind loopback HTTP server");
        let bound_addr = listener.local_addr().expect("local_addr");

        let server = thread::spawn(move || {
            let (mut stream, _peer) = listener.accept().expect("accept HTTP client");
            let mut req_buf = Vec::new();
            stream.read_to_end(&mut req_buf).expect("read HTTP request");
            let req_text = String::from_utf8(req_buf).expect("UTF-8 HTTP request");
            assert!(
                req_text.starts_with("GET /v1/health HTTP/1.1\r\n"),
                "unexpected request line: {req_text}"
            );
            let response = concat!(
                "HTTP/1.1 200 OK\r\n",
                "Content-Type: application/json\r\n",
                "X-Gift-Bridge: wave31\r\n",
                "Connection: close\r\n",
                "\r\n",
                "{\"ok\":true,\"service\":\"gift-runtime\"}"
            );
            stream
                .write_all(response.as_bytes())
                .expect("write HTTP response");
            stream.flush().expect("flush HTTP response");
        });

        let host_port = bound_addr.to_string();
        let resp = bridge
            .sys_net_http_loopback_get(&host_port, "/v1/health")
            .expect("live HTTP/1.1 loopback GET");
        server.join().expect("server thread join");

        assert_eq!(resp.status_code, 200);
        assert_eq!(resp.reason, "OK");
        assert_eq!(
            resp.headers.get("content-type").map(String::as_str),
            Some("application/json")
        );
        assert_eq!(
            resp.headers.get("x-gift-bridge").map(String::as_str),
            Some("wave31")
        );
        assert_eq!(resp.body, br#"{"ok":true,"service":"gift-runtime"}"#);
        assert_eq!(bridge.observe().counter("sys.http.get.ops"), Some(1));

        // Verify OsIoHost audit log recorded both bind and exchange as Allowed.
        let audit = bridge.os_host().audit_log();
        assert!(
            audit
                .iter()
                .any(|e| e.effect == OsEffectKind::NetBindLoopback
                    && e.decision == AuditDecision::Allowed)
        );
        assert!(
            audit
                .iter()
                .any(|e| e.effect == OsEffectKind::NetExchange
                    && e.decision == AuditDecision::Allowed)
        );

        // Non-loopback address and CRLF injection paths are rejected.
        let non_loopback = bridge.sys_net_http_loopback_get("192.0.2.1:80", "/");
        assert!(matches!(
            non_loopback,
            Err(BridgeError::OsIo(OsIoError::NonLoopbackAddress(_)))
        ));
        let crlf_inject = bridge.sys_net_http_loopback_get(&host_port, "/ok\r\nEvil: 1");
        assert!(matches!(crlf_inject, Err(BridgeError::HttpParse(_))));
    }

    #[test]
    fn sandboxed_fs_roundtrip_and_fail_closed_enforcement() {
        let sandbox = TempSandbox::new("fs_roundtrip");

        // Fail-closed by default.
        let mut denied_bridge = StdHostBridge::new(sandbox.path());
        assert!(matches!(
            denied_bridge.sys_fs_write_read("data/a.txt", b"blocked"),
            Err(BridgeError::CapabilityDenied(_))
        ));

        // Granted FS capabilities allow atomic write + read round-trip.
        let mut bridge =
            StdHostBridge::new(sandbox.path()).with_capabilities(OsCapabilities::allow_all());
        let payload = b"gift-atomic-sandbox-payload-v1";
        let read_back = bridge
            .sys_fs_write_read("nested/dir/state.bin", payload)
            .expect("sandboxed atomic FS round-trip");
        assert_eq!(read_back, payload);
        assert_eq!(bridge.observe().counter("sys.fs.write_read.ops"), Some(1));

        // Direct std.sys.io helpers also work inside the sandbox.
        let written = bridge
            .sys_io_write("io_stream.log", b"line-1\n")
            .expect("sys_io_write");
        assert_eq!(written, 7);
        assert_eq!(
            bridge.sys_io_read("io_stream.log").expect("sys_io_read"),
            b"line-1\n"
        );

        // Parent directory traversal is rejected by OsIoHost.
        let escape = bridge.sys_fs_write_read("../outside.txt", b"nope");
        assert!(matches!(
            escape,
            Err(BridgeError::OsIo(OsIoError::PathTraversal(_)))
        ));
    }

    #[test]
    fn secret_arena_allocation_seal_and_zeroization() {
        let sandbox = TempSandbox::new("secret_zeroize");
        // std.secret requires CapFlag::None, so even a fail-closed bridge permits it.
        let mut bridge = StdHostBridge::new(sandbox.path()).with_arena_quota(4096);

        let sealed_a1 = bridge
            .sys_secret_seal_and_zeroize(b"sk_live_gift_9876543210")
            .expect("seal secret a1");
        let sealed_a2 = bridge
            .sys_secret_seal_and_zeroize(b"sk_live_gift_9876543210")
            .expect("seal secret a2");
        let sealed_b = bridge
            .sys_secret_seal_and_zeroize(b"sk_live_gift_0000000000")
            .expect("seal secret b");

        assert!(StdHostBridge::sys_crypto_ct_eq(
            &sealed_a1.digest,
            &sealed_a2.digest
        ));
        assert!(!StdHostBridge::sys_crypto_ct_eq(
            &sealed_a1.digest,
            &sealed_b.digest
        ));
        assert_eq!(sealed_a1.tag_u64, sealed_a2.tag_u64);
        assert_ne!(sealed_a1.tag_u64, sealed_b.tag_u64);
        assert_eq!(sealed_a1.len, 23);
        assert_eq!(sealed_b.secret_zeroizations, 3);

        // Arena must have zero live slots and zero allocated bytes after zeroization.
        let stats = bridge.arena().stats();
        assert_eq!(stats.live_slots, 0);
        assert_eq!(stats.allocated_bytes, 0);
        assert_eq!(stats.secret_zeroizations, 3);
        assert_eq!(stats.total_allocs, 3);
        assert_eq!(stats.total_frees, 3);
    }

    #[test]
    fn transactional_outbox_commit_and_atomic_rollback() {
        let sandbox = TempSandbox::new("tx_outbox");
        let mut bridge =
            StdHostBridge::new(sandbox.path()).with_capabilities(OsCapabilities::allow_all());

        // 1. Atomic commit updates both KV store and outbox.
        let entry = bridge
            .dist_tx_with_outbox("order:1001", b"paid:4200".to_vec(), "orders.paid")
            .expect("commit tx with outbox");
        assert_eq!(entry.seq, 1);
        assert_eq!(entry.topic, "orders.paid");
        assert_eq!(entry.key, "order:1001");
        assert_eq!(entry.payload, b"paid:4200");
        assert!(!entry.dispatched);
        assert_eq!(
            bridge.tx_store().get_committed("order:1001"),
            Some(b"paid:4200".as_slice())
        );
        assert_eq!(bridge.tx_store().outbox_entries().len(), 1);
        assert_eq!(bridge.tx_store().commit_count(), 1);
        assert_eq!(bridge.tx_store().rollback_count(), 0);

        // 2. Mid-transaction failure rolls back BOTH state and outbox atomically.
        let failed = bridge.dist_tx_with_outbox_guarded(
            "order:1001",
            b"corrupted".to_vec(),
            "orders.corrupted",
            |_k, _v| Err(String::from("invariant check failed")),
        );
        assert!(matches!(failed, Err(BridgeError::TxAborted(_))));
        assert!(!bridge.tx_store().is_in_tx());
        assert_eq!(
            bridge.tx_store().get_committed("order:1001"),
            Some(b"paid:4200".as_slice())
        );
        assert_eq!(bridge.tx_store().outbox_entries().len(), 1);
        assert_eq!(bridge.tx_store().commit_count(), 1);
        assert_eq!(bridge.tx_store().rollback_count(), 1);

        // 3. Explicit manual begin/put/stage_outbox/rollback leaves state untouched.
        bridge.tx_store_mut().begin().expect("begin manual tx");
        bridge
            .tx_store_mut()
            .put("order:1002", b"pending".to_vec())
            .expect("stage put");
        bridge
            .tx_store_mut()
            .stage_outbox("orders.pending", "order:1002", b"pending".to_vec())
            .expect("stage outbox");
        assert_eq!(
            bridge.tx_store().get("order:1002"),
            Some(b"pending".as_slice())
        );
        assert_eq!(bridge.tx_store().get_committed("order:1002"), None);
        bridge
            .tx_store_mut()
            .rollback()
            .expect("rollback manual tx");
        assert_eq!(bridge.tx_store().get("order:1002"), None);
        assert_eq!(bridge.tx_store().outbox_entries().len(), 1);
        assert_eq!(bridge.tx_store().rollback_count(), 2);
    }

    #[test]
    fn rate_limiter_deterministic_enforcement_and_refill() {
        let sandbox = TempSandbox::new("ratelimit");
        let mut bridge =
            StdHostBridge::new(sandbox.path()).with_capabilities(OsCapabilities::allow_all());

        let window_ns = 1_000_000_000u64; // 1 second
        let limit = 3u64;

        // Burst of 3 requests at t = 0 succeeds; 4th is denied.
        assert!(bridge.dist_ratelimit_allow("tenant-alpha", 0, limit, window_ns));
        assert!(bridge.dist_ratelimit_allow("tenant-alpha", 0, limit, window_ns));
        assert!(bridge.dist_ratelimit_allow("tenant-alpha", 0, limit, window_ns));
        assert!(!bridge.dist_ratelimit_allow("tenant-alpha", 0, limit, window_ns));

        // Another tenant has an independent bucket.
        assert!(bridge.dist_ratelimit_allow("tenant-beta", 0, limit, window_ns));

        // Before 1/3 second elapses, tenant-alpha is still denied with exact retry_after_ns.
        let too_soon = bridge
            .dist_ratelimit_check("tenant-alpha", 200_000_000, limit, window_ns)
            .expect("ratelimit check");
        assert!(!too_soon.allowed);
        assert!(too_soon.retry_after_ns > 0);

        // After >= 1/3 second (333_333_334 ns), 1 token has refilled.
        assert!(bridge.dist_ratelimit_allow("tenant-alpha", 340_000_000, limit, window_ns));
        assert!(!bridge.dist_ratelimit_allow("tenant-alpha", 340_000_000, limit, window_ns));

        // Fail-closed bridge denies rate-limit calls.
        let mut denied_bridge = StdHostBridge::new(sandbox.path());
        assert!(!denied_bridge.dist_ratelimit_allow("tenant-alpha", 0, limit, window_ns));
    }

    #[test]
    fn bounded_cache_lru_observe_cardinality_and_async_scheduler() {
        let sandbox = TempSandbox::new("cache_observe_sched");
        let mut bridge = StdHostBridge::new(sandbox.path())
            .with_capabilities(OsCapabilities::allow_all())
            .with_cache_limits(2, 64)
            .with_observe_max_series(6);

        // Bounded LRU cache eviction order: insert a, b; touch a; insert c -> b evicted.
        bridge
            .dist_cache_put("k1", b"val-1".to_vec())
            .expect("put k1");
        bridge
            .dist_cache_put("k2", b"val-2".to_vec())
            .expect("put k2");
        assert_eq!(
            bridge.dist_cache_get("k1").expect("get k1"),
            Some(b"val-1".to_vec())
        );
        bridge
            .dist_cache_put("k3", b"val-3".to_vec())
            .expect("put k3");
        assert_eq!(bridge.dist_cache_get("k2").expect("get k2"), None);
        assert_eq!(
            bridge.dist_cache_get("k1").expect("get k1 again"),
            Some(b"val-1".to_vec())
        );
        assert_eq!(bridge.cache().evictions(), 1);

        // Structured scheduler integration via std.sys.async_io.
        let outcome = bridge
            .sys_async_io_run_task(
                "bridge-io-nursery",
                NurseryPolicy::FailFast,
                Some(10_000),
                TaskSpec::new("worker-1").with_fuel(50),
                |ctx| {
                    if ctx.step_index == 0 {
                        StepResult::Yield {
                            fuel_used: 5,
                            elapsed_ns: 100,
                        }
                    } else {
                        StepResult::Complete {
                            outcome: TaskOutcome::Ok(42),
                            fuel_used: 5,
                            elapsed_ns: 100,
                        }
                    }
                },
            )
            .expect("run async_io task");
        assert_eq!(outcome, TaskOutcome::Ok(42));

        // Bounded-cardinality metrics reject series beyond max_series.
        let mut obs = ObserveMetrics::new(2);
        assert_eq!(obs.inc_counter("m1", 1).expect("m1"), 1);
        obs.set_gauge("m2", -7).expect("m2");
        assert!(matches!(
            obs.record_sample("m3", 99),
            Err(BridgeError::CardinalityLimitExceeded { limit: 2 })
        ));
        assert_eq!(obs.dropped_series(), 1);
    }
}
