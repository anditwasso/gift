#![forbid(unsafe_code)]
//! Gift v1.0 Zero-`unsafe` Pure `BTree` Negative-Causality Incremental Engine.
//!
//! Aligned with Turn 21, Vol. 7, and Lean 4 `Gift18`:
//! - Strictly zero `unsafe` and zero `HashMap`/`HashSet` — deterministic `BTreeMap`/`BTreeSet` only.
//! - Monotonic global revision counter (`rev: u64`) with `Durability` (`Low` / `High`) fast-path.
//! - Irreversible monotonic `EntityLifecycle` (`Alive -> Tombstoned`) ledger separated from the
//!   reclaimable AST/SMT payload cache (`evict_tombstoned_payloads`).
//! - Dual dependency indices (`pos_deps` for positive reads, `neg_deps` for R4 Negative Causality /
//!   Absence Invalidation when a previously absent key is later inserted).
//! - Content-hash Early-Cutoff: semantically identical edits (e.g., whitespace/comment edits) leave
//!   `changed_at` unchanged so downstream queries reuse cached values without recomputing.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Canonical key identifying an input entity (e.g. source file or stdlib spec path).
pub type InputKey = String;

/// Canonical key identifying a memoized incremental query.
pub type QueryKey = String;

/// Durability class for inputs and derived queries (Salsa 2022 / Gift18).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Durability {
    /// Frequently edited user source files or queries with negative/low dependencies.
    Low,
    /// Stable stdlib modules, locked specifications, or queries depending solely on `High` inputs.
    High,
}

/// Irreversible monotonic entity lifecycle state (`Alive -> Tombstoned`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EntityLifecycle {
    Alive,
    Tombstoned,
}

/// Outcome of `IncrementalCausalGraph::eval_or_reuse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheHitKind {
    /// Cached value was verified clean (via durability fast-path, content-hash early-cutoff,
    /// or unchanged positive/negative dependencies) without invoking `compute_fn`.
    EarlyCutoff,
    /// Query was absent or invalidated and `compute_fn` was executed to produce the value.
    Recomputed,
}

/// Outcome of editing or inserting an input in `IncrementalCausalGraph::set_input`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputEditOutcome {
    /// Key was previously absent and is now `Alive`.
    Inserted {
        rev: u64,
        changed_at: u64,
        semantic_hash: String,
    },
    /// Key was `Alive` and the new text has the exact same canonical semantic hash;
    /// `changed_at` is intentionally preserved for downstream early-cutoff.
    EarlyCutoff {
        rev: u64,
        changed_at: u64,
        semantic_hash: String,
    },
    /// Key was `Alive` and its canonical semantic hash changed; `changed_at` advanced to `rev`.
    SemanticallyChanged {
        rev: u64,
        changed_at: u64,
        semantic_hash: String,
    },
}

/// Errors returned by monotonic lifecycle or payload operations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GraphError {
    /// Attempted to insert or modify an entity that has already been tombstoned.
    CannotResurrectTombstoned { key: InputKey },
    /// Attempted to operate on an entity that has never been registered.
    UnknownEntity { key: InputKey },
    /// Attempted to attach a reclaimable payload to a tombstoned entity.
    TombstonedEntity { key: InputKey },
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CannotResurrectTombstoned { key } => {
                write!(f, "cannot resurrect tombstoned entity '{key}'")
            }
            Self::UnknownEntity { key } => write!(f, "unknown entity '{key}'"),
            Self::TombstonedEntity { key } => {
                write!(f, "entity '{key}' is tombstoned and cannot accept payloads")
            }
        }
    }
}

impl std::error::Error for GraphError {}

/// Reclaimable AST/SMT payload stored separately from the irreversible tombstone ledger.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReclaimablePayload {
    pub ast_summary: String,
    pub smt_facts: Vec<String>,
    pub semantic_hash: String,
}

/// Metadata and current raw text for a registered input entity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputRecord {
    pub raw_text: String,
    pub semantic_hash: String,
    pub durability: Durability,
    pub created_at: u64,
    pub changed_at: u64,
    pub verified_at: u64,
    pub tombstoned_at: Option<u64>,
}

/// Memoized query output and revision metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryCacheEntry {
    pub value: String,
    pub value_hash: String,
    pub verified_at: u64,
    pub changed_at: u64,
    pub durability: Durability,
}

/// Computes a `sha256:<hex>` digest over arbitrary bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("sha256:{:x}", Sha256::digest(bytes))
}

/// Canonicalizes Gift/Rust-like source text for semantic hashing:
/// - Strips `// ...` line comments and `/* ... */` block comments outside string literals.
/// - Preserves double-quoted string literals (including `\"` and `\\` escapes) verbatim.
/// - Collapses runs of whitespace outside string literals to a single ASCII space and trims ends.
pub fn canonicalize_source(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    let mut pending_space = false;

    while i < n {
        let c = chars[i];
        if c == '"' {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.push('"');
            i += 1;
            while i < n {
                let sc = chars[i];
                out.push(sc);
                i += 1;
                if sc == '\\' && i < n {
                    out.push(chars[i]);
                    i += 1;
                } else if sc == '"' {
                    break;
                }
            }
        } else if c == '/' && i + 1 < n && chars[i + 1] == '/' {
            i += 2;
            while i < n && chars[i] != '\n' {
                i += 1;
            }
            if !out.is_empty() {
                pending_space = true;
            }
        } else if c == '/' && i + 1 < n && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < n && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            if i + 1 < n {
                i += 2;
            } else {
                i = n;
            }
            if !out.is_empty() {
                pending_space = true;
            }
        } else if c.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
            i += 1;
        } else {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Computes the canonical semantic hash of source text using [`canonicalize_source`].
pub fn canonical_semantic_hash(raw: &str) -> String {
    let canonical = canonicalize_source(raw);
    sha256_hex(canonical.as_bytes())
}

/// Scoped read handle passed to `compute_fn` during query evaluation.
///
/// Automatically records every positive read (`Alive` key) into `pos_deps` and every
/// negative observation (absent or `Tombstoned` key) into `neg_deps` for R4 absence invalidation.
pub struct QueryReadCtx<'a> {
    inputs: &'a BTreeMap<InputKey, InputRecord>,
    entity_lifecycle: &'a BTreeMap<InputKey, EntityLifecycle>,
    payload_cache: &'a BTreeMap<InputKey, ReclaimablePayload>,
    recorded_pos: BTreeSet<InputKey>,
    recorded_neg: BTreeSet<InputKey>,
}

impl<'a> QueryReadCtx<'a> {
    /// Reads the raw text of an `Alive` input, recording a positive or negative dependency.
    pub fn get(&mut self, key: &str) -> Option<&'a str> {
        if self.entity_lifecycle.get(key) == Some(&EntityLifecycle::Alive) {
            if let Some(rec) = self.inputs.get(key) {
                self.recorded_pos.insert(key.to_owned());
                return Some(rec.raw_text.as_str());
            }
        }
        self.recorded_neg.insert(key.to_owned());
        None
    }

    /// Reads the canonicalized semantic text of an `Alive` input, recording a positive or
    /// negative dependency.
    pub fn get_canonical(&mut self, key: &str) -> Option<String> {
        self.get(key).map(canonicalize_source)
    }

    /// Checks whether an input key is currently `Alive`, recording a positive or negative dependency.
    pub fn contains(&mut self, key: &str) -> bool {
        if self.entity_lifecycle.get(key) == Some(&EntityLifecycle::Alive)
            && self.inputs.contains_key(key)
        {
            self.recorded_pos.insert(key.to_owned());
            true
        } else {
            self.recorded_neg.insert(key.to_owned());
            false
        }
    }

    /// Reads the canonical semantic hash of an `Alive` input, recording a positive or negative
    /// dependency.
    pub fn get_semantic_hash(&mut self, key: &str) -> Option<&'a str> {
        if self.entity_lifecycle.get(key) == Some(&EntityLifecycle::Alive) {
            if let Some(rec) = self.inputs.get(key) {
                self.recorded_pos.insert(key.to_owned());
                return Some(rec.semantic_hash.as_str());
            }
        }
        self.recorded_neg.insert(key.to_owned());
        None
    }

    /// Reads the reclaimable AST/SMT payload of an `Alive` input, recording a positive or
    /// negative dependency.
    pub fn get_payload(&mut self, key: &str) -> Option<&'a ReclaimablePayload> {
        if self.entity_lifecycle.get(key) == Some(&EntityLifecycle::Alive) {
            self.recorded_pos.insert(key.to_owned());
            return self.payload_cache.get(key);
        }
        self.recorded_neg.insert(key.to_owned());
        None
    }

    /// Positive input dependencies recorded so far in this query execution.
    pub fn recorded_pos(&self) -> &BTreeSet<InputKey> {
        &self.recorded_pos
    }

    /// Negative (absent) input dependencies recorded so far in this query execution.
    pub fn recorded_neg(&self) -> &BTreeSet<InputKey> {
        &self.recorded_neg
    }
}

/// Deterministic, zero-`unsafe`, pure-`BTree` incremental causal graph with R4 negative causality,
/// content-hash early-cutoff, durability fast-path, and monotonic tombstone lifecycle.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IncrementalCausalGraph {
    rev: u64,
    last_changed_low: u64,
    last_changed_high: u64,
    inputs: BTreeMap<InputKey, InputRecord>,
    /// Irreversible monotonic lifecycle ledger (`Alive -> Tombstoned`). Never pruned.
    entity_lifecycle: BTreeMap<InputKey, EntityLifecycle>,
    /// Reclaimable AST/SMT payload cache, evictable for tombstoned entities.
    payload_cache: BTreeMap<InputKey, ReclaimablePayload>,
    /// Positive dependency index: queries -> `Alive` inputs read during evaluation.
    pos_deps: BTreeMap<QueryKey, BTreeSet<InputKey>>,
    /// R4 Negative causality index: queries -> absent keys observed during evaluation.
    neg_deps: BTreeMap<QueryKey, BTreeSet<InputKey>>,
    /// Cached query values and verification/change revision stamps.
    query_cache: BTreeMap<QueryKey, QueryCacheEntry>,
}

impl IncrementalCausalGraph {
    /// Creates an empty incremental causal graph at revision `0`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Current monotonic global revision counter.
    pub fn rev(&self) -> u64 {
        self.rev
    }

    /// Highest revision at which any input relevant to `durability` semantically changed,
    /// was inserted, or was tombstoned.
    pub fn last_changed_rev(&self, durability: Durability) -> u64 {
        match durability {
            Durability::Low => self.last_changed_low,
            Durability::High => self.last_changed_high,
        }
    }

    fn bump_durability_change(&mut self, durability: Durability, now: u64) {
        self.last_changed_low = now;
        if durability == Durability::High {
            self.last_changed_high = now;
        }
    }

    /// Inserts a new input or updates an existing `Alive` input with content-hash early-cutoff.
    ///
    /// Fails with [`GraphError::CannotResurrectTombstoned`] if `key` was previously tombstoned.
    pub fn set_input(
        &mut self,
        key: impl Into<InputKey>,
        raw_text: impl Into<String>,
        durability: Durability,
    ) -> Result<InputEditOutcome, GraphError> {
        let key = key.into();
        let raw_text = raw_text.into();

        if self.entity_lifecycle.get(&key) == Some(&EntityLifecycle::Tombstoned) {
            return Err(GraphError::CannotResurrectTombstoned { key });
        }

        let semantic_hash = canonical_semantic_hash(&raw_text);
        self.rev += 1;
        let now = self.rev;

        if let Some(existing) = self.inputs.get_mut(&key) {
            let old_durability = existing.durability;
            if existing.semantic_hash == semantic_hash {
                existing.raw_text = raw_text;
                existing.durability = durability;
                existing.verified_at = now;
                let unchanged_at = existing.changed_at;
                // If an input's durability is downgraded from High to Low, bump `last_changed_high`
                // so any cached High-durability query cannot skip dependency checks on future Low edits.
                if old_durability == Durability::High && durability == Durability::Low {
                    self.bump_durability_change(Durability::High, now);
                }
                return Ok(InputEditOutcome::EarlyCutoff {
                    rev: now,
                    changed_at: unchanged_at,
                    semantic_hash,
                });
            }

            existing.raw_text = raw_text;
            existing.semantic_hash = semantic_hash.clone();
            existing.durability = durability;
            existing.changed_at = now;
            existing.verified_at = now;
            let effective_dur = if old_durability == Durability::High
                || durability == Durability::High
            {
                Durability::High
            } else {
                Durability::Low
            };
            self.bump_durability_change(effective_dur, now);
            return Ok(InputEditOutcome::SemanticallyChanged {
                rev: now,
                changed_at: now,
                semantic_hash,
            });
        }

        self.entity_lifecycle
            .insert(key.clone(), EntityLifecycle::Alive);
        self.inputs.insert(
            key,
            InputRecord {
                raw_text,
                semantic_hash: semantic_hash.clone(),
                durability,
                created_at: now,
                changed_at: now,
                verified_at: now,
                tombstoned_at: None,
            },
        );
        self.bump_durability_change(durability, now);

        Ok(InputEditOutcome::Inserted {
            rev: now,
            changed_at: now,
            semantic_hash,
        })
    }

    /// Irreversibly transitions an `Alive` entity to `Tombstoned`.
    ///
    /// Returns `Ok(true)` if the entity transitioned from `Alive` to `Tombstoned`,
    /// `Ok(false)` if it was already `Tombstoned`, or `Err(GraphError::UnknownEntity)` if unknown.
    pub fn tombstone_input(&mut self, key: &str) -> Result<bool, GraphError> {
        match self.entity_lifecycle.get(key) {
            Some(EntityLifecycle::Tombstoned) => Ok(false),
            Some(EntityLifecycle::Alive) => {
                self.rev += 1;
                let now = self.rev;
                self.entity_lifecycle
                    .insert(key.to_owned(), EntityLifecycle::Tombstoned);
                let durability = if let Some(rec) = self.inputs.get_mut(key) {
                    rec.changed_at = now;
                    rec.verified_at = now;
                    rec.tombstoned_at = Some(now);
                    rec.durability
                } else {
                    Durability::Low
                };
                self.bump_durability_change(durability, now);
                Ok(true)
            }
            None => Err(GraphError::UnknownEntity {
                key: key.to_owned(),
            }),
        }
    }

    /// Attaches or updates a reclaimable AST/SMT payload for an `Alive` entity.
    pub fn set_payload(
        &mut self,
        key: &str,
        payload: ReclaimablePayload,
    ) -> Result<(), GraphError> {
        match self.entity_lifecycle.get(key) {
            Some(EntityLifecycle::Alive) => {
                self.payload_cache.insert(key.to_owned(), payload);
                Ok(())
            }
            Some(EntityLifecycle::Tombstoned) => Err(GraphError::TombstonedEntity {
                key: key.to_owned(),
            }),
            None => Err(GraphError::UnknownEntity {
                key: key.to_owned(),
            }),
        }
    }

    /// Returns the reclaimable AST/SMT payload for `key`, if cached.
    pub fn get_payload(&self, key: &str) -> Option<&ReclaimablePayload> {
        self.payload_cache.get(key)
    }

    /// Current number of cached reclaimable payloads.
    pub fn payload_cache_len(&self) -> usize {
        self.payload_cache.len()
    }

    /// Evicts reclaimable AST/SMT payloads (and clears raw text buffers) for all `Tombstoned`
    /// entities while strictly preserving their `EntityLifecycle::Tombstoned` ledger entries.
    ///
    /// Returns the number of payload cache entries evicted.
    pub fn evict_tombstoned_payloads(&mut self) -> usize {
        let tombstoned_keys: Vec<InputKey> = self
            .entity_lifecycle
            .iter()
            .filter_map(|(k, &state)| {
                if state == EntityLifecycle::Tombstoned {
                    Some(k.clone())
                } else {
                    None
                }
            })
            .collect();

        let mut evicted = 0usize;
        for key in tombstoned_keys {
            if self.payload_cache.remove(&key).is_some() {
                evicted += 1;
            }
            if let Some(rec) = self.inputs.get_mut(&key) {
                rec.raw_text.clear();
                rec.raw_text.shrink_to_fit();
            }
        }
        evicted
    }

    /// Returns the lifecycle state of `key` in the monotonic tombstone ledger.
    pub fn lifecycle(&self, key: &str) -> Option<EntityLifecycle> {
        self.entity_lifecycle.get(key).copied()
    }

    /// Read-only view of the full monotonic entity lifecycle ledger.
    pub fn entity_lifecycle(&self) -> &BTreeMap<InputKey, EntityLifecycle> {
        &self.entity_lifecycle
    }

    /// Read-only view of an input record.
    pub fn input_record(&self, key: &str) -> Option<&InputRecord> {
        self.inputs.get(key)
    }

    /// Read-only view of the positive dependency index.
    pub fn pos_deps(&self) -> &BTreeMap<QueryKey, BTreeSet<InputKey>> {
        &self.pos_deps
    }

    /// Read-only view of the R4 negative causality (absence) dependency index.
    pub fn neg_deps(&self) -> &BTreeMap<QueryKey, BTreeSet<InputKey>> {
        &self.neg_deps
    }

    /// Read-only view of a cached query entry.
    pub fn query_entry(&self, query: &str) -> Option<&QueryCacheEntry> {
        self.query_cache.get(query)
    }

    /// Returns `true` iff `query` is cached and provably clean at the current revision `self.rev`.
    pub fn is_query_clean(&self, query: &str) -> bool {
        let Some(entry) = self.query_cache.get(query) else {
            return false;
        };
        if entry.verified_at == self.rev {
            return true;
        }
        let has_neg_deps = self.neg_deps.get(query).is_some_and(|s| !s.is_empty());
        if !has_neg_deps && self.last_changed_rev(entry.durability) <= entry.verified_at {
            return true;
        }
        if let Some(pos) = self.pos_deps.get(query) {
            for key in pos {
                if self.entity_lifecycle.get(key) != Some(&EntityLifecycle::Alive) {
                    return false;
                }
                let Some(record) = self.inputs.get(key) else {
                    return false;
                };
                if record.changed_at > entry.verified_at {
                    return false;
                }
            }
        }
        if let Some(neg) = self.neg_deps.get(query) {
            for key in neg {
                if self.entity_lifecycle.get(key) == Some(&EntityLifecycle::Alive) {
                    return false;
                }
            }
        }
        true
    }

    /// Evaluates `query` or reuses its cached value via Early-Cutoff / dependency verification.
    ///
    /// - Returns `(cached_value, CacheHitKind::EarlyCutoff)` if all positive dependencies are
    ///   still `Alive` with unchanged `changed_at` and all negative dependencies remain absent.
    /// - Otherwise runs `compute_fn(&mut ctx)`, updates `pos_deps` and `neg_deps`, preserves
    ///   `changed_at` if the recomputed output is identical (output early-cutoff), and returns
    ///   `(new_value, CacheHitKind::Recomputed)`.
    pub fn eval_or_reuse<F>(
        &mut self,
        query: impl Into<QueryKey>,
        compute_fn: F,
    ) -> (String, CacheHitKind)
    where
        F: FnOnce(&mut QueryReadCtx<'_>) -> String,
    {
        let query_key = query.into();
        if self.is_query_clean(&query_key) {
            // Refresh effective durability from current pos_deps/neg_deps so a prior High->Low
            // EarlyCutoff downgrade on a dependency never leaves `entry.durability == High` stale.
            let has_neg = self.neg_deps.get(&query_key).is_some_and(|s| !s.is_empty());
            let refreshed_dur = if !has_neg
                && self.pos_deps.get(&query_key).is_some_and(|pos| {
                    !pos.is_empty()
                        && pos.iter().all(|k| {
                            self.inputs
                                .get(k)
                                .map(|r| r.durability == Durability::High)
                                .unwrap_or(false)
                        })
                }) {
                Durability::High
            } else {
                Durability::Low
            };
            let entry = self
                .query_cache
                .get_mut(&query_key)
                .expect("clean query must exist in cache");
            entry.verified_at = self.rev;
            entry.durability = refreshed_dur;
            return (entry.value.clone(), CacheHitKind::EarlyCutoff);
        }

        let (value, recorded_pos, recorded_neg) = {
            let mut ctx = QueryReadCtx {
                inputs: &self.inputs,
                entity_lifecycle: &self.entity_lifecycle,
                payload_cache: &self.payload_cache,
                recorded_pos: BTreeSet::new(),
                recorded_neg: BTreeSet::new(),
            };
            let val = compute_fn(&mut ctx);
            (val, ctx.recorded_pos, ctx.recorded_neg)
        };

        let value_hash = sha256_hex(value.as_bytes());
        // Any query with non-empty negative dependencies MUST be Low durability so that a
        // subsequent Low-durability insertion of an absent key cannot bypass R4 invalidation.
        let durability = if recorded_neg.is_empty()
            && !recorded_pos.is_empty()
            && recorded_pos.iter().all(|k| {
                self.inputs
                    .get(k)
                    .map(|r| r.durability == Durability::High)
                    .unwrap_or(false)
            }) {
            Durability::High
        } else {
            Durability::Low
        };

        let changed_at = match self.query_cache.get(&query_key) {
            Some(prev) if prev.value_hash == value_hash && prev.value == value => prev.changed_at,
            _ => self.rev,
        };

        self.pos_deps.insert(query_key.clone(), recorded_pos);
        self.neg_deps.insert(query_key.clone(), recorded_neg);
        self.query_cache.insert(
            query_key,
            QueryCacheEntry {
                value: value.clone(),
                value_hash,
                verified_at: self.rev,
                changed_at,
                durability,
            },
        );

        (value, CacheHitKind::Recomputed)
    }

    /// Builds a clean from-scratch graph containing only the currently `Alive` inputs and their
    /// cached payloads, with zero prior query cache history.
    ///
    /// Used to verify 100% bit-exact equivalence between incremental evaluation and clean rebuilds.
    pub fn rebuild_from_scratch_snapshot(&self) -> Self {
        let mut fresh = Self::new();
        for (key, &state) in &self.entity_lifecycle {
            if state == EntityLifecycle::Alive {
                if let Some(rec) = self.inputs.get(key) {
                    let _ = fresh.set_input(key.clone(), rec.raw_text.clone(), rec.durability);
                    if let Some(payload) = self.payload_cache.get(key) {
                        let _ = fresh.set_payload(key, payload.clone());
                    }
                }
            }
        }
        fresh
    }
}
