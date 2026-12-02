#![forbid(unsafe_code)]
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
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
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::Read;
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering, compiler_fence};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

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
/// Default maximum total accounted (key + value) bytes retained in [`BoundedCache`] (8 MiB).
pub const DEFAULT_CACHE_MAX_BYTES: usize = 8 * 1024 * 1024;
/// Default maximum number of distinct metric series tracked in [`ObserveMetrics`].
pub const DEFAULT_OBSERVE_MAX_SERIES: usize = 256;
/// Default maximum number of distinct tenants tracked in [`RateLimiter`].
pub const DEFAULT_RATELIMIT_MAX_TENANTS: usize = 4096;
/// Default maximum key byte length for tenant identifiers and metric series names.
pub const DEFAULT_MAX_KEY_BYTES: usize = 256;

/// Instance-scoped 256-bit secret sealing key automatically zeroized on drop.
pub struct EphemeralSealKey {
    bytes: [u8; 32],
}

impl EphemeralSealKey {
    /// Wraps an explicit caller-supplied 256-bit sealing key.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self { bytes }
    }

    /// Generates a fresh per-instance 256-bit key from OS entropy (`/dev/urandom`
    /// when available, mixed with OS-seeded [`RandomState`], clocks, PID, and a
    /// monotonic counter through SHA-256).
    #[must_use]
    pub fn generate() -> Self {
        static KEY_GEN_SEQ: AtomicU64 = AtomicU64::new(1);

        let mut hasher = Sha256::new();
        let mut os_entropy = [0u8; 32];
        if let Ok(mut urandom) = std::fs::File::open("/dev/urandom")
            && urandom.read_exact(&mut os_entropy).is_ok()
        {
            hasher.update(&os_entropy);
        }
        zeroize_bytes(&mut os_entropy);

        for round in 0u64..4 {
            let rs = RandomState::new();
            let mut h = rs.build_hasher();
            h.write_u64(round);
            hasher.update(&h.finish().to_le_bytes());
        }
        let seq = KEY_GEN_SEQ.fetch_add(1, Ordering::Relaxed);
        hasher.update(&seq.to_le_bytes());
        hasher.update(&std::process::id().to_le_bytes());
        if let Ok(dur) = SystemTime::now().duration_since(UNIX_EPOCH) {
            hasher.update(&dur.as_nanos().to_le_bytes());
        }
        let t0 = Instant::now();
        hasher.update(&t0.elapsed().as_nanos().to_le_bytes());

        Self {
            bytes: hasher.finalize(),
        }
    }

    /// Returns the raw 256-bit key slice for RFC 2104 HMAC-SHA256 sealing.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.bytes
    }
}

impl fmt::Debug for EphemeralSealKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("EphemeralSealKey([REDACTED])")
    }
}

impl Drop for EphemeralSealKey {
    fn drop(&mut self) {
        zeroize_bytes(&mut self.bytes);
    }
}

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
    /// Key length or total accounted key+value byte quota exceeded.
    KeyQuotaExceeded { limit: usize, actual: usize },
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
                    "cache entry size {actual} exceeds quota of {limit} bytes"
                )
            }
            Self::CardinalityLimitExceeded { limit } => {
                write!(
                    f,
                    "observability cardinality limit of {limit} series exceeded"
                )
            }
            Self::KeyQuotaExceeded { limit, actual } => {
                write!(
                    f,
                    "key or total accounted size {actual} exceeds quota of {limit} bytes"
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
    ///
    /// # Errors
    /// Returns [`BridgeError::TxActive`] if a transaction is already open.
    pub fn begin(&mut self) -> Result<(), BridgeError> {
        if self.active.is_some() {
            return Err(BridgeError::TxActive);
        }
        self.active = Some(ActiveTx::default());
        Ok(())
    }

    /// Stages a key-value write inside the active transaction.
    ///
    /// # Errors
    /// Returns [`BridgeError::NoActiveTx`] if no transaction is currently open.
    pub fn put(&mut self, key: impl Into<String>, value: Vec<u8>) -> Result<(), BridgeError> {
        let tx = self.active.as_mut().ok_or(BridgeError::NoActiveTx)?;
        tx.writes.insert(key.into(), TxMutation::Put(value));
        Ok(())
    }

    /// Stages a key deletion inside the active transaction.
    ///
    /// # Errors
    /// Returns [`BridgeError::NoActiveTx`] if no transaction is currently open.
    pub fn delete(&mut self, key: impl Into<String>) -> Result<(), BridgeError> {
        let tx = self.active.as_mut().ok_or(BridgeError::NoActiveTx)?;
        tx.writes.insert(key.into(), TxMutation::Delete);
        Ok(())
    }

    /// Stages an outbox event to be appended atomically upon [`Self::commit`].
    ///
    /// # Errors
    /// Returns [`BridgeError::NoActiveTx`] if no transaction is currently open.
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
    ///
    /// # Errors
    /// Returns [`BridgeError::NoActiveTx`] if no transaction is currently open.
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
    ///
    /// # Errors
    /// Returns [`BridgeError::NoActiveTx`] if no transaction is currently open.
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
    max_key_bytes: usize,
    max_bytes: usize,
    current_bytes: usize,
    total_allowed: u64,
    total_denied: u64,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new(DEFAULT_RATELIMIT_MAX_TENANTS)
    }
}

impl RateLimiter {
    const ENTRY_VALUE_BYTES: usize = core::mem::size_of::<TokenBucketState>();

    /// Creates a rate limiter bounded to `max_tenants` tracked tenants and bounded
    /// per-key and total key+state byte quotas.
    #[must_use]
    pub fn new(max_tenants: usize) -> Self {
        let per_entry_default = DEFAULT_MAX_KEY_BYTES.saturating_add(Self::ENTRY_VALUE_BYTES);
        Self {
            buckets: BTreeMap::new(),
            max_tenants,
            max_key_bytes: DEFAULT_MAX_KEY_BYTES,
            max_bytes: max_tenants.saturating_mul(per_entry_default),
            current_bytes: 0,
            total_allowed: 0,
            total_denied: 0,
        }
    }

    /// Configures a custom maximum single-tenant key length in bytes.
    #[must_use]
    pub const fn with_max_key_bytes(mut self, max_key_bytes: usize) -> Self {
        self.max_key_bytes = max_key_bytes;
        self
    }

    /// Configures a custom total accounted key+state byte quota.
    #[must_use]
    pub const fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    /// Returns total accounted key+state bytes currently tracked.
    #[must_use]
    pub const fn current_bytes(&self) -> usize {
        self.current_bytes
    }

    /// Evaluates whether `tenant` may consume 1 token at `now_ns` under `(limit, window_ns)`.
    pub fn check(
        &mut self,
        tenant: &str,
        now_ns: u64,
        limit: u64,
        window_ns: u64,
    ) -> RateLimitDecision {
        if limit == 0 || tenant.len() > self.max_key_bytes {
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
        let entry_bytes = tenant.len().saturating_add(Self::ENTRY_VALUE_BYTES);
        let is_new = !self.buckets.contains_key(tenant);

        if is_new {
            if self.max_tenants == 0 || entry_bytes > self.max_bytes {
                self.total_denied = self.total_denied.saturating_add(1);
                return RateLimitDecision {
                    allowed: false,
                    remaining_tokens: 0,
                    retry_after_ns: window_ns,
                };
            }
            while self.buckets.len() >= self.max_tenants
                || self.current_bytes.saturating_add(entry_bytes) > self.max_bytes
            {
                let Some(oldest_key) = self
                    .buckets
                    .iter()
                    .min_by_key(|(_, state)| state.last_refill_ns)
                    .map(|(k, _)| k.clone())
                else {
                    self.total_denied = self.total_denied.saturating_add(1);
                    return RateLimitDecision {
                        allowed: false,
                        remaining_tokens: 0,
                        retry_after_ns: window_ns,
                    };
                };
                if self.buckets.remove(&oldest_key).is_some() {
                    let evicted_bytes = oldest_key.len().saturating_add(Self::ENTRY_VALUE_BYTES);
                    self.current_bytes = self.current_bytes.saturating_sub(evicted_bytes);
                }
            }
            self.current_bytes = self.current_bytes.saturating_add(entry_bytes);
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
    accounted_bytes: usize,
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

    /// Inserts or updates `key`, charging `key.len() + value.len()` against `max_bytes`
    /// and evicting least-recently-used entries as needed.
    ///
    /// # Errors
    /// Returns [`BridgeError::CacheQuotaExceeded`] if `max_entries == 0` or
    /// `key.len() + value.len()` exceeds `max_bytes`.
    pub fn put(&mut self, key: impl Into<String>, value: Vec<u8>) -> Result<(), BridgeError> {
        let key = key.into();
        let entry_bytes = key.len().saturating_add(value.len());
        if self.max_entries == 0 || entry_bytes > self.max_bytes {
            return Err(BridgeError::CacheQuotaExceeded {
                limit: self.max_bytes,
                actual: entry_bytes,
            });
        }

        if let Some(old) = self.entries.remove(&key) {
            self.current_bytes = self.current_bytes.saturating_sub(old.accounted_bytes);
            self.lru_order.remove(&old.last_access_tick);
        }

        while self.entries.len() >= self.max_entries
            || self.current_bytes.saturating_add(entry_bytes) > self.max_bytes
        {
            let Some((_, evict_key)) = self.lru_order.pop_first() else {
                break;
            };
            if let Some(evicted) = self.entries.remove(&evict_key) {
                self.current_bytes = self.current_bytes.saturating_sub(evicted.accounted_bytes);
                self.evictions = self.evictions.saturating_add(1);
            }
        }

        self.tick = self.tick.saturating_add(1);
        let access_tick = self.tick;
        self.current_bytes = self.current_bytes.saturating_add(entry_bytes);
        self.lru_order.insert(access_tick, key.clone());
        self.entries.insert(
            key,
            CacheEntry {
                value,
                last_access_tick: access_tick,
                accounted_bytes: entry_bytes,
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
        self.current_bytes = self.current_bytes.saturating_sub(removed.accounted_bytes);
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
    max_name_bytes: usize,
    max_bytes: usize,
    current_bytes: usize,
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
    /// Creates an observability registry capped at `max_series` distinct series and bounded
    /// per-name and total key+value byte quotas.
    #[must_use]
    pub fn new(max_series: usize) -> Self {
        let per_series_default =
            DEFAULT_MAX_KEY_BYTES.saturating_add(core::mem::size_of::<MetricSummary>());
        Self {
            max_series,
            max_name_bytes: DEFAULT_MAX_KEY_BYTES,
            max_bytes: max_series.saturating_mul(per_series_default),
            current_bytes: 0,
            counters: BTreeMap::new(),
            gauges: BTreeMap::new(),
            histograms: BTreeMap::new(),
            dropped_series: 0,
        }
    }

    /// Configures a custom maximum metric series name length in bytes.
    #[must_use]
    pub const fn with_max_name_bytes(mut self, max_name_bytes: usize) -> Self {
        self.max_name_bytes = max_name_bytes;
        self
    }

    /// Configures a custom total accounted key+value byte quota.
    #[must_use]
    pub const fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    /// Returns total accounted key+value bytes currently retained across all metric series.
    #[must_use]
    pub const fn current_bytes(&self) -> usize {
        self.current_bytes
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

    /// Returns the number of metric updates rejected due to cardinality or byte quota overflow.
    #[must_use]
    pub const fn dropped_series(&self) -> u64 {
        self.dropped_series
    }

    fn ensure_capacity(
        &mut self,
        already_present: bool,
        name_len: usize,
        value_bytes: usize,
    ) -> Result<(), BridgeError> {
        if already_present {
            return Ok(());
        }
        if name_len > self.max_name_bytes {
            self.dropped_series = self.dropped_series.saturating_add(1);
            return Err(BridgeError::KeyQuotaExceeded {
                limit: self.max_name_bytes,
                actual: name_len,
            });
        }
        if self.total_series() >= self.max_series {
            self.dropped_series = self.dropped_series.saturating_add(1);
            return Err(BridgeError::CardinalityLimitExceeded {
                limit: self.max_series,
            });
        }
        let entry_bytes = name_len.saturating_add(value_bytes);
        let projected = self.current_bytes.saturating_add(entry_bytes);
        if projected > self.max_bytes {
            self.dropped_series = self.dropped_series.saturating_add(1);
            return Err(BridgeError::KeyQuotaExceeded {
                limit: self.max_bytes,
                actual: projected,
            });
        }
        Ok(())
    }

    /// Increments a monotonic counter series by `delta`.
    ///
    /// # Errors
    /// Returns [`BridgeError::KeyQuotaExceeded`] if `name` or total accounted bytes exceed quota,
    /// or [`BridgeError::CardinalityLimitExceeded`] if inserting a new series exceeds `max_series`.
    pub fn inc_counter(&mut self, name: &str, delta: u64) -> Result<u64, BridgeError> {
        let present = self.counters.contains_key(name);
        let value_bytes = core::mem::size_of::<u64>();
        self.ensure_capacity(present, name.len(), value_bytes)?;
        if !present {
            self.current_bytes = self
                .current_bytes
                .saturating_add(name.len().saturating_add(value_bytes));
        }
        let entry = self.counters.entry(name.to_owned()).or_insert(0);
        *entry = entry.saturating_add(delta);
        Ok(*entry)
    }

    /// Sets a gauge series to `value`.
    ///
    /// # Errors
    /// Returns [`BridgeError::KeyQuotaExceeded`] if `name` or total accounted bytes exceed quota,
    /// or [`BridgeError::CardinalityLimitExceeded`] if inserting a new series exceeds `max_series`.
    pub fn set_gauge(&mut self, name: &str, value: i64) -> Result<(), BridgeError> {
        let present = self.gauges.contains_key(name);
        let value_bytes = core::mem::size_of::<i64>();
        self.ensure_capacity(present, name.len(), value_bytes)?;
        if !present {
            self.current_bytes = self
                .current_bytes
                .saturating_add(name.len().saturating_add(value_bytes));
        }
        self.gauges.insert(name.to_owned(), value);
        Ok(())
    }

    /// Records a sample observation into a bounded summary/histogram series.
    ///
    /// # Errors
    /// Returns [`BridgeError::KeyQuotaExceeded`] if `name` or total accounted bytes exceed quota,
    /// or [`BridgeError::CardinalityLimitExceeded`] if inserting a new series exceeds `max_series`.
    pub fn record_sample(&mut self, name: &str, sample: u64) -> Result<MetricSummary, BridgeError> {
        let present = self.histograms.contains_key(name);
        let value_bytes = core::mem::size_of::<MetricSummary>();
        self.ensure_capacity(present, name.len(), value_bytes)?;
        if !present {
            self.current_bytes = self
                .current_bytes
                .saturating_add(name.len().saturating_add(value_bytes));
        }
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
    seal_key: EphemeralSealKey,
}

impl StdHostBridge {
    /// Creates a new fail-closed [`StdHostBridge`] scoped to `sandbox_root` with a
    /// freshly generated per-instance [`EphemeralSealKey`].
    #[must_use]
    pub fn new(sandbox_root: impl Into<PathBuf>) -> Self {
        Self::new_with_seal_key(sandbox_root, EphemeralSealKey::generate())
    }

    /// Creates a new fail-closed [`StdHostBridge`] scoped to `sandbox_root` with an
    /// explicit caller-supplied [`EphemeralSealKey`].
    #[must_use]
    pub fn new_with_seal_key(sandbox_root: impl Into<PathBuf>, seal_key: EphemeralSealKey) -> Self {
        Self {
            os_host: OsIoHost::new(sandbox_root),
            arena: GenerationalArena::new(DEFAULT_ARENA_MAX_BYTES),
            scheduler: StructuredScheduler::new(SchedulerConfig::default()),
            capability_gate: CapabilityGate::deny_all(),
            tx_store: TxStore::new(),
            ratelimiter: RateLimiter::default(),
            cache: BoundedCache::default(),
            observe: ObserveMetrics::default(),
            seal_key,
        }
    }

    /// Replaces the instance's [`EphemeralSealKey`] with an explicit caller-supplied key.
    #[must_use]
    pub fn with_seal_key(mut self, seal_key: EphemeralSealKey) -> Self {
        self.seal_key = seal_key;
        self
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
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.fs` is ungranted, or
    /// [`BridgeError::OsIo`] on path-traversal, permission, payload-cap, or OS I/O failure.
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
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.io` is ungranted, or
    /// [`BridgeError::OsIo`] on path-traversal, permission, payload-cap, or OS I/O failure.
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
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.io` is ungranted, or
    /// [`BridgeError::OsIo`] on path-traversal, permission, payload-cap, or OS I/O failure.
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
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.net` is ungranted, or
    /// [`BridgeError::OsIo`] if loopback binding fails.
    pub fn sys_net_tcp_bind_loopback(&mut self, port: u16) -> Result<TcpListener, BridgeError> {
        self.require_module("std.net")?;
        let listener = self.os_host.tcp_bind_loopback(port)?;
        let _ = self.observe.inc_counter("sys.net.bind.ops", 1);
        Ok(listener)
    }

    /// `std.sys.net`: executes a raw bounded TCP request/response exchange on loopback.
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.net` is ungranted, or
    /// [`BridgeError::OsIo`] on non-loopback/SSRF rejection, payload overflow, or TCP I/O failure.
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
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.http` is ungranted,
    /// [`BridgeError::HttpParse`] on invalid request paths or malformed HTTP/1.1 responses,
    /// [`BridgeError::InvalidAddress`] if `host_port` is not a valid socket address, or
    /// [`BridgeError::OsIo`] on TCP/SSRF failure.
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

    /// `std.sys.crypto`: computes a standards-compliant RFC 2104 HMAC-SHA256 digest.
    #[must_use]
    pub fn sys_crypto_hmac_digest(key: &[u8], msg: &[u8]) -> [u8; 32] {
        hmac_sha256(key, msg)
    }

    /// `std.sys.crypto`: constant-time byte-slice equality comparison.
    #[must_use]
    pub fn sys_crypto_ct_eq(a: &[u8], b: &[u8]) -> bool {
        constant_time_eq(a, b)
    }

    /// `std.sys.secret`: allocates `secret_bytes` in [`GenerationalArena`] with
    /// [`AllocKind::Secret`], computes an RFC 2104 HMAC-SHA256 digest keyed by this
    /// bridge instance's [`EphemeralSealKey`], and unconditionally deallocates and
    /// zeroizes the slot before returning.
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.secret` is ungranted, or
    /// [`BridgeError::Arena`] if arena allocation, read, or deallocation fails.
    pub fn sys_secret_seal_and_zeroize(
        &mut self,
        secret_bytes: &[u8],
    ) -> Result<SealedSecretDigest, BridgeError> {
        self.require_module("std.secret")?;
        let handle = self.arena.alloc_bytes(secret_bytes, AllocKind::Secret)?;
        let seal_key = self.seal_key.as_bytes();
        let digest_res = self
            .arena
            .read_slice(handle, 0, secret_bytes.len())
            .map(|slice| hmac_sha256(seal_key, slice));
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
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.async_io` is ungranted, or
    /// [`BridgeError::Scheduler`] if nursery creation, task spawn, or join fails.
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
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.tx` or `std.outbox` is ungranted,
    /// [`BridgeError::TxAborted`] if `event_topic` is empty, or [`BridgeError::TxActive`]
    /// if a transaction is already active.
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
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.tx` or `std.outbox` is ungranted,
    /// [`BridgeError::TxActive`] if a transaction is already open, or
    /// [`BridgeError::TxAborted`] if `event_topic` is empty or `pre_commit_check` rejects.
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
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.ratelimit` is ungranted.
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
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.cache` is ungranted, or
    /// [`BridgeError::CacheQuotaExceeded`] if the entry exceeds cache byte limits.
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
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.cache` is ungranted.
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
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.observe` is ungranted, or
    /// [`BridgeError::KeyQuotaExceeded`] / [`BridgeError::CardinalityLimitExceeded`] on quota breach.
    pub fn dist_observe_inc_counter(&mut self, name: &str, delta: u64) -> Result<u64, BridgeError> {
        self.require_module("std.observe")?;
        self.observe.inc_counter(name, delta)
    }

    /// `std.dist.observe`: sets a bounded-cardinality gauge series.
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.observe` is ungranted, or
    /// [`BridgeError::KeyQuotaExceeded`] / [`BridgeError::CardinalityLimitExceeded`] on quota breach.
    pub fn dist_observe_set_gauge(&mut self, name: &str, value: i64) -> Result<(), BridgeError> {
        self.require_module("std.observe")?;
        self.observe.set_gauge(name, value)
    }

    /// `std.dist.observe`: records a sample into a bounded-cardinality histogram series.
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `std.observe` is ungranted, or
    /// [`BridgeError::KeyQuotaExceeded`] / [`BridgeError::CardinalityLimitExceeded`] on quota breach.
    pub fn dist_observe_record_sample(
        &mut self,
        name: &str,
        sample: u64,
    ) -> Result<MetricSummary, BridgeError> {
        self.require_module("std.observe")?;
        self.observe.record_sample(name, sample)
    }

    /// Checks whether `module_name` is registered and authorized by this bridge's
    /// [`CapabilityGate`], failing closed on unknown modules or ungranted capabilities.
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] if `module_name` is unknown or its
    /// required capability bit is not granted.
    pub fn check_module_capability(&self, module_name: &str) -> Result<(), BridgeError> {
        self.require_module(module_name)
    }

    /// Fail-closed dynamic host-call dispatcher for `(module_name, symbol_name)`.
    ///
    /// Rejects unknown modules, ungranted capabilities, unknown symbols, and invalid
    /// argument arity with `Err(BridgeError::CapabilityDenied(_))`; never panics and
    /// never silently returns `Ok(0)`.
    ///
    /// # Errors
    /// Returns [`BridgeError::CapabilityDenied`] on unknown modules/symbols, ungranted
    /// capabilities, or invalid argument arity/sign, or [`BridgeError::CardinalityLimitExceeded`] /
    /// [`BridgeError::KeyQuotaExceeded`] on observability quota breach.
    pub fn dispatch_host_call(
        &mut self,
        module_name: &str,
        symbol_name: &str,
        args: &[i64],
    ) -> Result<i64, BridgeError> {
        self.require_module(module_name)?;
        match (module_name, symbol_name) {
            ("std.observe", "inc_counter_id") => {
                let Some(&series_id) = args.first() else {
                    return Err(BridgeError::CapabilityDenied(String::from(
                        "std.observe::inc_counter_id requires (series_id, delta)",
                    )));
                };
                let Some(&delta) = args.get(1) else {
                    return Err(BridgeError::CapabilityDenied(String::from(
                        "std.observe::inc_counter_id requires (series_id, delta)",
                    )));
                };
                let delta_u64 = u64::try_from(delta).map_err(|_| {
                    BridgeError::CapabilityDenied(String::from(
                        "std.observe::inc_counter_id delta must be non-negative",
                    ))
                })?;
                let name = format!("id.{series_id}");
                let next = self.observe.inc_counter(&name, delta_u64)?;
                Ok(i64::try_from(next).unwrap_or(i64::MAX))
            }
            ("std.observe", "set_gauge_id") => {
                let Some(&series_id) = args.first() else {
                    return Err(BridgeError::CapabilityDenied(String::from(
                        "std.observe::set_gauge_id requires (series_id, value)",
                    )));
                };
                let Some(&value) = args.get(1) else {
                    return Err(BridgeError::CapabilityDenied(String::from(
                        "std.observe::set_gauge_id requires (series_id, value)",
                    )));
                };
                let name = format!("id.{series_id}");
                self.observe.set_gauge(&name, value)?;
                Ok(value)
            }
            _ => Err(BridgeError::CapabilityDenied(format!(
                "unknown or unsupported host call `{module_name}::{symbol_name}` (fail-closed)"
            ))),
        }
    }
}

fn validate_http_path(path: &str) -> Result<(), BridgeError> {
    if !path.starts_with('/') {
        return Err(BridgeError::HttpParse(format!(
            "HTTP path must start with `/`, got `{path}`"
        )));
    }
    if path.bytes().any(|b| b <= 0x20 || b == 0x7f) {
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
    let Some(pos) = find_subsequence(raw, b"\r\n\r\n") else {
        return Err(BridgeError::HttpParse(String::from(
            "missing strict CRLFCRLF HTTP header/body terminator",
        )));
    };
    let (head_bytes, body_bytes) = (&raw[..pos], &raw[pos + 4..]);

    let head_str = std::str::from_utf8(head_bytes)
        .map_err(|_| BridgeError::HttpParse(String::from("non-UTF-8 HTTP response headers")))?;
    let mut lines = head_str.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| BridgeError::HttpParse(String::from("empty HTTP status line")))?;
    if status_line.contains('\r') || status_line.contains('\n') {
        return Err(BridgeError::HttpParse(String::from(
            "bare CR/LF in HTTP status line",
        )));
    }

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
    let mut content_length: Option<usize> = None;
    let mut has_transfer_encoding = false;
    for line in lines {
        if line.contains('\r') || line.contains('\n') {
            return Err(BridgeError::HttpParse(String::from(
                "bare CR/LF in HTTP header line",
            )));
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (raw_name, raw_value) = trimmed.split_once(':').ok_or_else(|| {
            BridgeError::HttpParse(format!("malformed HTTP header line `{trimmed}`"))
        })?;
        let name = raw_name.trim().to_ascii_lowercase();
        if name.is_empty() {
            return Err(BridgeError::HttpParse(String::from(
                "empty HTTP header name",
            )));
        }
        let value = raw_value.trim().to_owned();
        if name == "content-length" {
            if content_length.is_some() {
                return Err(BridgeError::HttpParse(String::from(
                    "duplicate Content-Length header",
                )));
            }
            let parsed_len = value
                .parse::<usize>()
                .map_err(|_| BridgeError::HttpParse(format!("invalid Content-Length `{value}`")))?;
            content_length = Some(parsed_len);
        } else if name == "transfer-encoding" {
            has_transfer_encoding = true;
        }
        headers.insert(name, value);
    }

    if content_length.is_some() && has_transfer_encoding {
        return Err(BridgeError::HttpParse(String::from(
            "conflicting Content-Length and Transfer-Encoding headers",
        )));
    }
    if let Some(expected_len) = content_length
        && body_bytes.len() != expected_len
    {
        return Err(BridgeError::HttpParse(format!(
            "HTTP body length {} does not match Content-Length {expected_len}",
            body_bytes.len()
        )));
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

const SHA256_IV: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

const SHA256_K: [u32; 64] = [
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

/// Best-effort safe-Rust buffer zeroization with `black_box` and `SeqCst` compiler fence.
#[inline(never)]
fn zeroize_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        *b = black_box(0u8);
    }
    black_box(buf);
    compiler_fence(Ordering::SeqCst);
}

#[inline(never)]
fn zeroize_u32s(buf: &mut [u32]) {
    for w in buf.iter_mut() {
        *w = black_box(0u32);
    }
    black_box(buf);
    compiler_fence(Ordering::SeqCst);
}

/// Pure safe-Rust FIPS 180-4 SHA-256 streaming hasher whose internal state is
/// zeroized on drop.
struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bytes: u64,
}

impl Sha256 {
    const fn new() -> Self {
        Self {
            state: SHA256_IV,
            buf: [0u8; 64],
            buf_len: 0,
            total_bytes: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_bytes = self.total_bytes.wrapping_add(data.len() as u64);

        if self.buf_len > 0 {
            let need = 64 - self.buf_len;
            if data.len() < need {
                self.buf[self.buf_len..self.buf_len + data.len()].copy_from_slice(data);
                self.buf_len += data.len();
                return;
            }
            self.buf[self.buf_len..64].copy_from_slice(&data[..need]);
            let block = self.buf;
            Self::compress_block(&mut self.state, &block);
            self.buf_len = 0;
            data = &data[need..];
        }

        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress_block(&mut self.state, &block);
            zeroize_bytes(&mut block);
            data = &data[64..];
        }

        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let total_bits = self.total_bytes.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;

        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            let block = self.buf;
            Self::compress_block(&mut self.state, &block);
            self.buf_len = 0;
        }

        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&total_bits.to_be_bytes());
        let block = self.buf;
        Self::compress_block(&mut self.state, &block);

        let mut out = [0u8; 32];
        for (i, &word) in self.state.iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn compress_block(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (slot, &chunk) in w.iter_mut().take(16).zip(block.as_chunks::<4>().0.iter()) {
            *slot = u32::from_be_bytes(chunk);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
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

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);

        zeroize_u32s(&mut w);
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        zeroize_u32s(&mut self.state);
        zeroize_bytes(&mut self.buf);
    }
}

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize()
}

/// Standards-compliant RFC 2104 HMAC-SHA256 with explicit stack-buffer zeroization.
fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut key_block = [0u8; 64];
    if key.len() <= 64 {
        key_block[..key.len()].copy_from_slice(key);
    } else {
        let mut hashed_key = sha256(key);
        key_block[..32].copy_from_slice(&hashed_key);
        zeroize_bytes(&mut hashed_key);
    }

    let mut ipad = [0u8; 64];
    let mut opad = [0u8; 64];
    for i in 0..64 {
        ipad[i] = key_block[i] ^ 0x36;
        opad[i] = key_block[i] ^ 0x5c;
    }

    let mut inner = Sha256::new();
    inner.update(&ipad);
    inner.update(msg);
    let mut inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(&opad);
    outer.update(&inner_digest);
    let out = outer.finalize();

    zeroize_bytes(&mut key_block);
    zeroize_bytes(&mut ipad);
    zeroize_bytes(&mut opad);
    zeroize_bytes(&mut inner_digest);
    out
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
#[path = "std_host_bridge_p1_tests.rs"]
mod tests_p1;
#[cfg(test)]
#[path = "std_host_bridge_p2_tests.rs"]
mod tests_p2;
#[cfg(test)]
#[path = "std_host_bridge_p3_tests.rs"]
mod tests_p3;
#[cfg(test)]
#[path = "std_host_bridge_p4_tests.rs"]
mod tests_p4;
