// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SCALE-PLANETARY-SHARDED-INDEX)

//! Wave Horizon Track 1: Planetary-Scale (10 LOC to 100M LOC) Sharded Symbol
//! Index & Streaming LRU CST Eviction Engine
//! (`@spec(SCALE-PLANETARY-SHARDED-INDEX)`).
//!
//! Provides a bounded-memory, O(log N) sharded symbol index and streaming
//! concrete-syntax-tree (CST) LRU cache capable of indexing single-file 10 LOC
//! scripts up to 100M LOC monorepos without ever holding all CSTs in resident
//! RAM.
//!
//! ## Architectural Invariants
//!
//!
//!   **Compact Module Interface Stubs (`CompactGfi1Stub`)**: Retains only the
//!    module identifier, 32-byte SHA-256 `interface_hash`, sorted exported
//!    symbol set, and sorted direct dependency module set (~128 B baseline per
//!    module).
//!
//!   **Deterministic Sharded Symbol Table (`ShardedSymbolIndex`)**: Partitions
//!    qualified symbols across deterministic shard buckets
//!    (`BTreeMap<u8, BTreeMap<String, SymbolLoc>>`) using a platform-invariant
//!    64-bit FNV-1a bucket assignment, supporting O(log N) lookup and
//!    order-invariant parallel shard construction.
//!
//!   **Strictly Bounded Streaming CST Cache (`BoundedCstCache`)**: Enforces
//!    both `max_resident_bytes` and `max_resident_modules` ceilings via a
//!    deterministic logical clock (`BTreeMap<u64, String>`), guaranteeing
//!    resident RAM stays strictly bounded regardless of total repository LOC.
//!
//!   **Exact Integer Memory Budgeting (`estimate_monorepo_memory_budget`)**:
//!    Computes exact stub RAM, bounded CST cache RAM, naive full-AST RAM, and
//!    integer-scaled compression metrics with zero floating-point arithmetic.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

/// Canonical baseline memory budget per `CompactGfi1Stub` in bytes (~128 B).
pub const COMPACT_GFI1_STUB_BYTES: usize = 128;

/// Conservative naive full-AST + span + trivia RAM footprint per line of code
/// when holding every parsed syntax tree in memory simultaneously (512 B/LOC).
pub const NAIVE_AST_BYTES_PER_LOC: usize = 512;

/// Default number of deterministic symbol index shards.
pub const DEFAULT_SHARD_COUNT: u8 = 64;

/// Default bounded resident CST cache ceiling in bytes (64 MiB).
pub const DEFAULT_CST_CACHE_MAX_BYTES: usize = 64 * 1024 * 1024;

/// Default bounded resident CST cache module count ceiling.
pub const DEFAULT_CST_CACHE_MAX_MODULES: usize = 256;

/// One GiB threshold in bytes used for `ScaleMemoryReport::fits_in_1gib`.
pub const ONE_GIB_BYTES: u64 = 1024 * 1024 * 1024;

/// Domain-separation prefix for `CompactGfi1Stub` SHA-256 interface hashes.
pub const GFI1_STUB_HASH_DOMAIN: &[u8] = b"gift.scale.gfi1_stub.v1\0";

/// Domain-separation prefix for `ShardedSymbolIndex` canonical digests.
pub const SHARDED_INDEX_DIGEST_DOMAIN: &[u8] = b"gift.scale.sharded_symbol_index.v1\0";

/// Domain-separation prefix for deterministic shard bucket assignment.
const SHARD_BUCKET_DOMAIN: &[u8] = b"gift.scale.shard_bucket.v1\0";

/// FNV-1a 64-bit offset basis for deterministic, platform-invariant sharding.
const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a 64-bit prime multiplier.
const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

/// Formats a 32-byte SHA-256 digest as a lowercase 64-character hex string.
pub fn digest_to_hex(digest: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Computes a deterministic shard bucket ID in `0..shard_count.max(1)` for a
/// qualified symbol key using domain-separated 64-bit FNV-1a hashing.
pub fn deterministic_shard_id(symbol_key: &str, shard_count: u8) -> u8 {
    let buckets = u64::from(shard_count.max(1));
    let mut hash = FNV1A_OFFSET_BASIS;
    for &byte in SHARD_BUCKET_DOMAIN {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    for &byte in symbol_key.as_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    (hash % buckets) as u8
}

/// Builds a canonical qualified symbol key (`"<module_id>::<symbol_name>"`).
pub fn qualified_symbol_key(module_id: &str, symbol_name: &str) -> String {
    let mut key = String::with_capacity(module_id.len() + 2 + symbol_name.len());
    key.push_str(module_id);
    key.push_str("::");
    key.push_str(symbol_name);
    key
}

/// Compact per-module GFI1 interface stub (~128 B baseline) retained in RAM
/// even after the module's full CST has been evicted.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CompactGfi1Stub {
    /// Canonical module identifier (e.g. `"core::ledger::balance"`).
    pub module_id: String,
    /// Canonical 32-byte SHA-256 interface fingerprint.
    pub interface_hash: [u8; 32],
    /// Sorted, deduplicated exported symbol names defined by this module.
    pub exported_symbols: BTreeSet<String>,
    /// Sorted, deduplicated direct dependency module identifiers.
    pub dep_modules: BTreeSet<String>,
}

impl CompactGfi1Stub {
    /// Constructs a `CompactGfi1Stub` with an explicit precomputed
    /// `interface_hash`.
    pub fn new(
        module_id: String,
        interface_hash: [u8; 32],
        exported_symbols: BTreeSet<String>,
        dep_modules: BTreeSet<String>,
    ) -> Self {
        Self {
            module_id,
            interface_hash,
            exported_symbols,
            dep_modules,
        }
    }

    /// Constructs a `CompactGfi1Stub` and computes its canonical SHA-256
    /// `interface_hash` deterministically over `module_id`, `exported_symbols`,
    /// and `dep_modules`.
    pub fn from_exports_and_deps(
        module_id: String,
        exported_symbols: BTreeSet<String>,
        dep_modules: BTreeSet<String>,
    ) -> Self {
        let interface_hash =
            Self::compute_interface_hash(&module_id, &exported_symbols, &dep_modules);
        Self {
            module_id,
            interface_hash,
            exported_symbols,
            dep_modules,
        }
    }

    /// Computes the canonical domain-separated SHA-256 interface hash for a
    /// module stub.
    pub fn compute_interface_hash(
        module_id: &str,
        exported_symbols: &BTreeSet<String>,
        dep_modules: &BTreeSet<String>,
    ) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(GFI1_STUB_HASH_DOMAIN);
        hasher.update((module_id.len() as u64).to_be_bytes());
        hasher.update(module_id.as_bytes());
        hasher.update((exported_symbols.len() as u64).to_be_bytes());
        for sym in exported_symbols {
            hasher.update((sym.len() as u64).to_be_bytes());
            hasher.update(sym.as_bytes());
        }
        hasher.update((dep_modules.len() as u64).to_be_bytes());
        for dep in dep_modules {
            hasher.update((dep.len() as u64).to_be_bytes());
            hasher.update(dep.as_bytes());
        }
        let digest = hasher.finalize();
        let mut out = [0u8; 32];
        out.copy_from_slice(&digest);
        out
    }

    /// Returns the lowercase hexadecimal representation of `interface_hash`.
    pub fn interface_hash_hex(&self) -> String {
        digest_to_hex(&self.interface_hash)
    }

    /// Returns `true` if `symbol` is exported by this module in O(log S).
    pub fn exports_symbol(&self, symbol: &str) -> bool {
        self.exported_symbols.contains(symbol)
    }

    /// Returns `true` if `module_id` is a direct dependency in O(log D).
    pub fn depends_on(&self, module_id: &str) -> bool {
        self.dep_modules.contains(module_id)
    }

    /// Estimates the in-memory footprint of this stub in bytes (fixed baseline
    /// plus dynamic string payload bytes).
    pub fn estimated_bytes(&self) -> usize {
        let exports_bytes: usize = self.exported_symbols.iter().map(String::len).sum();
        let deps_bytes: usize = self.dep_modules.iter().map(String::len).sum();
        COMPACT_GFI1_STUB_BYTES
            .saturating_add(self.module_id.len())
            .saturating_add(exports_bytes)
            .saturating_add(deps_bytes)
    }
}

/// Kind of exported symbol recorded in `ShardedSymbolIndex`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SymbolKind {
    /// Function or method definition.
    Function,
    /// Record, enum, or type alias definition.
    Type,
    /// Compile-time constant definition.
    Const,
    /// Algebraic effect signature.
    Effect,
    /// Nested module or namespace export.
    Module,
    /// Trait or capability contract.
    Trait,
}

impl SymbolKind {
    /// Stable single-byte discriminant for canonical hashing.
    pub const fn tag(self) -> u8 {
        match self {
            Self::Function => 1,
            Self::Type => 2,
            Self::Const => 3,
            Self::Effect => 4,
            Self::Module => 5,
            Self::Trait => 6,
        }
    }
}

/// Compact source location and provenance record for an indexed symbol.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SymbolLoc {
    /// Owning module identifier.
    pub module_id: String,
    /// Unqualified symbol name within the owning module.
    pub symbol_name: String,
    /// Syntactic kind of the exported symbol.
    pub kind: SymbolKind,
    /// Byte offset of the symbol definition inside the source file.
    pub byte_offset: u32,
    /// Byte length of the symbol definition span.
    pub byte_len: u32,
    /// Interface hash of the owning module stub at index time.
    pub interface_hash: [u8; 32],
}

/// Independent pre-built shard partition produced by a parallel shard worker
/// and merged deterministically into `ShardedSymbolIndex`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShardBuildChunk {
    /// Target shard bucket ID.
    pub shard_id: u8,
    /// Ordered symbol entries belonging exclusively to `shard_id`.
    pub entries: BTreeMap<String, SymbolLoc>,
}

/// Summary distribution metrics for `ShardedSymbolIndex`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShardStats {
    /// Configured number of shard buckets.
    pub shard_count: u8,
    /// Number of shard buckets containing at least one symbol.
    pub non_empty_shards: usize,
    /// Total indexed symbols across all shards.
    pub total_symbols: usize,
    /// Minimum symbol count across all non-empty shards (0 if empty).
    pub min_shard_symbols: usize,
    /// Maximum symbol count across all shards.
    pub max_shard_symbols: usize,
    /// Total compact module stubs registered in the index.
    pub total_stubs: usize,
}

/// Deterministic, O(log N) sharded symbol index partitioning symbols across
/// `BTreeMap<u8, BTreeMap<String, SymbolLoc>>` buckets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShardedSymbolIndex {
    shard_count: u8,
    shards: BTreeMap<u8, BTreeMap<String, SymbolLoc>>,
    stubs: BTreeMap<String, CompactGfi1Stub>,
}

impl ShardedSymbolIndex {
    /// Creates an empty sharded symbol index with `shard_count.max(1)` buckets.
    pub fn new(shard_count: u8) -> Self {
        Self {
            shard_count: shard_count.max(1),
            shards: BTreeMap::new(),
            stubs: BTreeMap::new(),
        }
    }

    /// Creates an empty sharded symbol index using `DEFAULT_SHARD_COUNT`.
    pub fn with_default_shards() -> Self {
        Self::new(DEFAULT_SHARD_COUNT)
    }

    /// Returns the configured number of shard buckets (`>= 1`).
    pub fn shard_count(&self) -> u8 {
        self.shard_count
    }

    /// Computes the deterministic shard bucket ID for `qualified_symbol`.
    pub fn shard_for(&self, qualified_symbol: &str) -> u8 {
        deterministic_shard_id(qualified_symbol, self.shard_count)
    }

    /// Returns a read-only view of all shard buckets.
    pub fn shards(&self) -> &BTreeMap<u8, BTreeMap<String, SymbolLoc>> {
        &self.shards
    }

    /// Returns a read-only view of all registered `CompactGfi1Stub` records.
    pub fn stubs(&self) -> &BTreeMap<String, CompactGfi1Stub> {
        &self.stubs
    }

    /// Looks up a qualified symbol (`"module::symbol"`) in O(log N).
    pub fn lookup(&self, qualified_symbol: &str) -> Option<&SymbolLoc> {
        let shard_id = self.shard_for(qualified_symbol);
        self.shards
            .get(&shard_id)
            .and_then(|bucket| bucket.get(qualified_symbol))
    }

    /// Looks up a registered `CompactGfi1Stub` by `module_id` in O(log M).
    pub fn get_stub(&self, module_id: &str) -> Option<&CompactGfi1Stub> {
        self.stubs.get(module_id)
    }

    /// Inserts or updates a single qualified symbol entry into its
    /// deterministic shard bucket.
    pub fn upsert_symbol(&mut self, qualified_symbol: String, loc: SymbolLoc) {
        let shard_id = self.shard_for(&qualified_symbol);
        self.shards
            .entry(shard_id)
            .or_default()
            .insert(qualified_symbol, loc);
    }

    /// Indexes or replaces a module's `CompactGfi1Stub` and all of its
    /// exported symbols. Any stale exported symbols from a prior version of
    /// the same module are removed before inserting the updated exports.
    ///
    /// Returns the number of exported symbols indexed for this module.
    pub fn upsert_stub(&mut self, stub: CompactGfi1Stub) -> usize {
        if let Some(previous) = self.stubs.remove(&stub.module_id) {
            self.remove_stub_symbols(&previous);
        }
        let count = stub.exported_symbols.len();
        for (idx, sym_name) in stub.exported_symbols.iter().enumerate() {
            let key = qualified_symbol_key(&stub.module_id, sym_name);
            let loc = SymbolLoc {
                module_id: stub.module_id.clone(),
                symbol_name: sym_name.clone(),
                kind: SymbolKind::Function,
                byte_offset: (idx as u32).saturating_mul(64),
                byte_len: sym_name.len() as u32,
                interface_hash: stub.interface_hash,
            };
            self.upsert_symbol(key, loc);
        }
        self.stubs.insert(stub.module_id.clone(), stub);
        count
    }

    /// Removes a module stub and all of its exported symbols from their
    /// respective shards. Returns `true` if the module was present.
    pub fn remove_module(&mut self, module_id: &str) -> bool {
        if let Some(stub) = self.stubs.remove(module_id) {
            self.remove_stub_symbols(&stub);
            true
        } else {
            false
        }
    }

    /// Builds an isolated `ShardBuildChunk` for `shard_id` from a slice of
    /// stubs. Independent workers can invoke this in parallel for disjoint
    /// `shard_id` values and merge the chunks in any order.
    pub fn build_shard_chunk(
        shard_id: u8,
        shard_count: u8,
        stubs: &[CompactGfi1Stub],
    ) -> ShardBuildChunk {
        let effective_shards = shard_count.max(1);
        let mut entries = BTreeMap::new();
        for stub in stubs {
            for (idx, sym_name) in stub.exported_symbols.iter().enumerate() {
                let key = qualified_symbol_key(&stub.module_id, sym_name);
                if deterministic_shard_id(&key, effective_shards) == shard_id {
                    let loc = SymbolLoc {
                        module_id: stub.module_id.clone(),
                        symbol_name: sym_name.clone(),
                        kind: SymbolKind::Function,
                        byte_offset: (idx as u32).saturating_mul(64),
                        byte_len: sym_name.len() as u32,
                        interface_hash: stub.interface_hash,
                    };
                    entries.insert(key, loc);
                }
            }
        }
        ShardBuildChunk { shard_id, entries }
    }

    /// Merges a pre-built `ShardBuildChunk` into this index. Merging disjoint
    /// chunks in any completion order produces the exact same canonical state.
    pub fn merge_shard_chunk(&mut self, chunk: ShardBuildChunk) {
        if chunk.entries.is_empty() {
            return;
        }
        let bucket = self.shards.entry(chunk.shard_id).or_default();
        for (key, loc) in chunk.entries {
            bucket.insert(key, loc);
        }
    }

    /// Registers a `CompactGfi1Stub` without re-scanning its symbols (used
    /// alongside parallel `merge_shard_chunk` builds).
    pub fn register_stub_only(&mut self, stub: CompactGfi1Stub) {
        self.stubs.insert(stub.module_id.clone(), stub);
    }

    /// Returns total indexed symbols across all shards.
    pub fn total_symbols(&self) -> usize {
        self.shards.values().map(BTreeMap::len).sum()
    }

    /// Returns total registered module stubs.
    pub fn total_modules(&self) -> usize {
        self.stubs.len()
    }

    /// Estimates total resident RAM consumed by all stored `CompactGfi1Stub`
    /// records in bytes.
    pub fn estimated_stub_ram_bytes(&self) -> usize {
        self.stubs
            .values()
            .map(CompactGfi1Stub::estimated_bytes)
            .sum()
    }

    /// Computes distribution statistics across all shard buckets.
    pub fn stats(&self) -> ShardStats {
        let mut non_empty_shards = 0usize;
        let mut total_symbols = 0usize;
        let mut min_shard_symbols = usize::MAX;
        let mut max_shard_symbols = 0usize;

        for bucket in self.shards.values() {
            let len = bucket.len();
            if len > 0 {
                non_empty_shards += 1;
                total_symbols = total_symbols.saturating_add(len);
                if len < min_shard_symbols {
                    min_shard_symbols = len;
                }
                if len > max_shard_symbols {
                    max_shard_symbols = len;
                }
            }
        }

        if non_empty_shards == 0 {
            min_shard_symbols = 0;
        }

        ShardStats {
            shard_count: self.shard_count,
            non_empty_shards,
            total_symbols,
            min_shard_symbols,
            max_shard_symbols,
            total_stubs: self.stubs.len(),
        }
    }

    /// Computes a canonical SHA-256 digest over the entire sharded symbol
    /// index, invariant to insertion or parallel chunk merge order.
    pub fn deterministic_digest(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(SHARDED_INDEX_DIGEST_DOMAIN);
        hasher.update([self.shard_count]);
        hasher.update((self.stubs.len() as u64).to_be_bytes());
        for (mod_id, stub) in &self.stubs {
            hasher.update((mod_id.len() as u64).to_be_bytes());
            hasher.update(mod_id.as_bytes());
            hasher.update(stub.interface_hash);
        }
        hasher.update((self.shards.len() as u64).to_be_bytes());
        for (&shard_id, bucket) in &self.shards {
            hasher.update([shard_id]);
            hasher.update((bucket.len() as u64).to_be_bytes());
            for (key, loc) in bucket {
                hasher.update((key.len() as u64).to_be_bytes());
                hasher.update(key.as_bytes());
                hasher.update((loc.module_id.len() as u64).to_be_bytes());
                hasher.update(loc.module_id.as_bytes());
                hasher.update((loc.symbol_name.len() as u64).to_be_bytes());
                hasher.update(loc.symbol_name.as_bytes());
                hasher.update([loc.kind.tag()]);
                hasher.update(loc.byte_offset.to_be_bytes());
                hasher.update(loc.byte_len.to_be_bytes());
                hasher.update(loc.interface_hash);
            }
        }
        let digest = hasher.finalize();
        let mut out = [0u8; 32];
        out.copy_from_slice(&digest);
        out
    }

    fn remove_stub_symbols(&mut self, stub: &CompactGfi1Stub) {
        for sym_name in &stub.exported_symbols {
            let key = qualified_symbol_key(&stub.module_id, sym_name);
            let shard_id = self.shard_for(&key);
            let should_prune_bucket = if let Some(bucket) = self.shards.get_mut(&shard_id) {
                bucket.remove(&key);
                bucket.is_empty()
            } else {
                false
            };
            if should_prune_bucket {
                self.shards.remove(&shard_id);
            }
        }
    }
}

/// Resident CST entry stored inside `BoundedCstCache`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedCstEntry {
    /// Owning module identifier.
    pub module_id: String,
    /// 32-byte source content fingerprint.
    pub source_hash: [u8; 32],
    /// Accounted resident byte footprint of this CST (`>= payload.len()`).
    pub cst_bytes: usize,
    /// Number of syntax nodes in the CST.
    pub node_count: u32,
    /// Opaque serialized or compact CST payload bytes.
    pub payload: Vec<u8>,
    /// Deterministic logical clock tick of the most recent access.
    pub last_access_tick: u64,
}

/// Audit record emitted whenever `BoundedCstCache` evicts an LRU module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheEvictionRecord {
    /// Evicted module identifier.
    pub module_id: String,
    /// Resident bytes reclaimed by evicting this module.
    pub freed_bytes: usize,
    /// Logical clock tick at which eviction occurred.
    pub evicted_at_tick: u64,
}

/// Result of attempting to insert or update a CST in `BoundedCstCache`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CstInsertOutcome {
    /// New module CST inserted within strict bounds.
    Inserted {
        resident_bytes: usize,
        resident_modules: usize,
        evicted: Vec<CacheEvictionRecord>,
    },
    /// Existing module CST replaced within strict bounds.
    Updated {
        resident_bytes: usize,
        resident_modules: usize,
        evicted: Vec<CacheEvictionRecord>,
    },
    /// Module CST exceeded `max_resident_bytes` or `max_resident_modules == 0`
    /// and was rejected to preserve the hard memory ceiling.
    RejectedOversized {
        module_id: String,
        cst_bytes: usize,
        max_resident_bytes: usize,
    },
}

/// Telemetry snapshot for `BoundedCstCache`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CstCacheStats {
    pub max_resident_bytes: usize,
    pub max_resident_modules: usize,
    pub resident_bytes: usize,
    pub resident_modules: usize,
    pub peak_resident_bytes: usize,
    pub peak_resident_modules: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    pub rejections: u64,
    pub logical_clock: u64,
}

/// Strictly bounded streaming CST cache with deterministic logical-clock LRU
/// eviction (`BTreeMap<u64, String>`).
///
/// Guarantees that at every point in time:
///
///   `resident_bytes <= max_resident_bytes`
///
///   `resident_modules <= max_resident_modules`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedCstCache {
    max_resident_bytes: usize,
    max_resident_modules: usize,
    resident_bytes: usize,
    peak_resident_bytes: usize,
    peak_resident_modules: usize,
    logical_clock: u64,
    entries: BTreeMap<String, CachedCstEntry>,
    lru_clock: BTreeMap<u64, String>,
    hits: u64,
    misses: u64,
    evictions: u64,
    rejections: u64,
}

impl BoundedCstCache {
    /// Creates an empty `BoundedCstCache` with strict byte and module caps.
    pub fn new(max_resident_bytes: usize, max_resident_modules: usize) -> Self {
        Self {
            max_resident_bytes,
            max_resident_modules,
            resident_bytes: 0,
            peak_resident_bytes: 0,
            peak_resident_modules: 0,
            logical_clock: 0,
            entries: BTreeMap::new(),
            lru_clock: BTreeMap::new(),
            hits: 0,
            misses: 0,
            evictions: 0,
            rejections: 0,
        }
    }

    /// Creates a cache configured with `DEFAULT_CST_CACHE_MAX_BYTES` (64 MiB)
    /// and `DEFAULT_CST_CACHE_MAX_MODULES` (256 modules).
    pub fn with_defaults() -> Self {
        Self::new(DEFAULT_CST_CACHE_MAX_BYTES, DEFAULT_CST_CACHE_MAX_MODULES)
    }

    /// Returns the hard resident byte ceiling.
    pub fn max_resident_bytes(&self) -> usize {
        self.max_resident_bytes
    }

    /// Returns the hard resident module count ceiling.
    pub fn max_resident_modules(&self) -> usize {
        self.max_resident_modules
    }

    /// Returns currently resident CST bytes.
    pub fn resident_bytes(&self) -> usize {
        self.resident_bytes
    }

    /// Returns currently resident CST module count.
    pub fn resident_modules(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if `module_id` is currently resident in the cache.
    pub fn contains(&self, module_id: &str) -> bool {
        self.entries.contains_key(module_id)
    }

    /// Read-only inspection of a cached CST entry without updating LRU order
    /// or hit/miss counters.
    pub fn peek(&self, module_id: &str) -> Option<&CachedCstEntry> {
        self.entries.get(module_id)
    }

    /// Returns a read-only view of the deterministic logical-clock LRU index.
    pub fn lru_clock(&self) -> &BTreeMap<u64, String> {
        &self.lru_clock
    }

    /// Fetches a resident CST entry and refreshes its LRU recency via the
    /// deterministic logical clock.
    pub fn get(&mut self, module_id: &str) -> Option<&CachedCstEntry> {
        if !self.entries.contains_key(module_id) {
            self.misses = self.misses.saturating_add(1);
            return None;
        }
        self.hits = self.hits.saturating_add(1);
        let new_tick = self.advance_clock();
        if let Some(entry) = self.entries.get_mut(module_id) {
            let old_tick = entry.last_access_tick;
            self.lru_clock.remove(&old_tick);
            entry.last_access_tick = new_tick;
            self.lru_clock.insert(new_tick, module_id.to_owned());
        }
        self.entries.get(module_id)
    }

    /// Inserts or updates a module's CST, evicting least-recently-used modules
    /// in deterministic logical-clock order until both `max_resident_bytes`
    /// and `max_resident_modules` are strictly satisfied.
    pub fn insert(
        &mut self,
        module_id: String,
        source_hash: [u8; 32],
        cst_bytes: usize,
        node_count: u32,
        payload: Vec<u8>,
    ) -> CstInsertOutcome {
        let effective_bytes = cst_bytes.max(payload.len());
        if self.max_resident_modules == 0 || effective_bytes > self.max_resident_bytes {
            self.rejections = self.rejections.saturating_add(1);
            return CstInsertOutcome::RejectedOversized {
                module_id,
                cst_bytes: effective_bytes,
                max_resident_bytes: self.max_resident_bytes,
            };
        }

        let was_update = self.remove(&module_id).is_some();
        let mut evicted = Vec::new();

        while self.entries.len() >= self.max_resident_modules
            || self.resident_bytes.saturating_add(effective_bytes) > self.max_resident_bytes
        {
            let Some((_oldest_tick, oldest_module_id)) = self.lru_clock.pop_first() else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest_module_id) {
                self.resident_bytes = self.resident_bytes.saturating_sub(removed.cst_bytes);
                self.evictions = self.evictions.saturating_add(1);
                let evict_tick = self.advance_clock();
                evicted.push(CacheEvictionRecord {
                    module_id: removed.module_id,
                    freed_bytes: removed.cst_bytes,
                    evicted_at_tick: evict_tick,
                });
            }
        }

        let insert_tick = self.advance_clock();
        let entry = CachedCstEntry {
            module_id: module_id.clone(),
            source_hash,
            cst_bytes: effective_bytes,
            node_count,
            payload,
            last_access_tick: insert_tick,
        };
        self.entries.insert(module_id.clone(), entry);
        self.lru_clock.insert(insert_tick, module_id);
        self.resident_bytes = self.resident_bytes.saturating_add(effective_bytes);

        if self.resident_bytes > self.peak_resident_bytes {
            self.peak_resident_bytes = self.resident_bytes;
        }
        if self.entries.len() > self.peak_resident_modules {
            self.peak_resident_modules = self.entries.len();
        }

        if was_update {
            CstInsertOutcome::Updated {
                resident_bytes: self.resident_bytes,
                resident_modules: self.entries.len(),
                evicted,
            }
        } else {
            CstInsertOutcome::Inserted {
                resident_bytes: self.resident_bytes,
                resident_modules: self.entries.len(),
                evicted,
            }
        }
    }

    /// Explicitly removes a module CST from the cache, reclaiming its bytes.
    pub fn remove(&mut self, module_id: &str) -> Option<CachedCstEntry> {
        let removed = self.entries.remove(module_id)?;
        self.lru_clock.remove(&removed.last_access_tick);
        self.resident_bytes = self.resident_bytes.saturating_sub(removed.cst_bytes);
        Some(removed)
    }

    /// Clears all resident CST entries while preserving historical telemetry
    /// counters (`hits`, `misses`, `evictions`, `peak_*`).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.lru_clock.clear();
        self.resident_bytes = 0;
    }

    /// Returns a snapshot of cache telemetry and peak memory watermarks.
    pub fn stats(&self) -> CstCacheStats {
        CstCacheStats {
            max_resident_bytes: self.max_resident_bytes,
            max_resident_modules: self.max_resident_modules,
            resident_bytes: self.resident_bytes,
            resident_modules: self.entries.len(),
            peak_resident_bytes: self.peak_resident_bytes,
            peak_resident_modules: self.peak_resident_modules,
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
            rejections: self.rejections,
            logical_clock: self.logical_clock,
        }
    }

    /// Verifies all structural and bound invariants of the LRU cache:
    /// 1. `entries.len() == lru_clock.len()`
    /// 2. `resident_bytes <= max_resident_bytes`
    /// 3. `entries.len() <= max_resident_modules`
    /// 4. Sum of all resident `entry.cst_bytes` equals `resident_bytes`
    /// 5. Bijection between `entries[id].last_access_tick` and `lru_clock[tick]`
    pub fn verify_invariants(&self) -> bool {
        if self.entries.len() != self.lru_clock.len() {
            return false;
        }
        if self.resident_bytes > self.max_resident_bytes {
            return false;
        }
        if self.entries.len() > self.max_resident_modules {
            return false;
        }
        let mut accounted_bytes = 0usize;
        for (mod_id, entry) in &self.entries {
            accounted_bytes = accounted_bytes.saturating_add(entry.cst_bytes);
            match self.lru_clock.get(&entry.last_access_tick) {
                Some(clock_mod_id) if clock_mod_id == mod_id => {}
                _ => return false,
            }
        }
        accounted_bytes == self.resident_bytes
    }

    fn advance_clock(&mut self) -> u64 {
        self.logical_clock = self.logical_clock.saturating_add(1);
        self.logical_clock
    }
}

/// Repository scale tier classified by total lines of code (10 LOC to 100M+ LOC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ScaleTier {
    /// Single-file or micro script (`<= 1_000` LOC).
    MicroScript,
    /// Small package or library (`1_001..=100_000` LOC).
    SmallPackage,
    /// Medium multi-crate workspace (`100_001..=1_000_000` LOC).
    MediumWorkspace,
    /// Large enterprise monorepo (`1_000_001..=10_000_000` LOC).
    LargeMonorepo,
    /// Planetary-scale monorepo (`> 10_000_000` LOC, including 100M LOC).
    PlanetaryMonorepo,
}

impl ScaleTier {
    /// Classifies a repository by total LOC.
    pub const fn from_total_loc(total_loc: u64) -> Self {
        if total_loc <= 1_000 {
            Self::MicroScript
        } else if total_loc <= 100_000 {
            Self::SmallPackage
        } else if total_loc <= 1_000_000 {
            Self::MediumWorkspace
        } else if total_loc <= 10_000_000 {
            Self::LargeMonorepo
        } else {
            Self::PlanetaryMonorepo
        }
    }
}

impl fmt::Display for ScaleTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::MicroScript => "MicroScript (<=1K LOC)",
            Self::SmallPackage => "SmallPackage (1K-100K LOC)",
            Self::MediumWorkspace => "MediumWorkspace (100K-1M LOC)",
            Self::LargeMonorepo => "LargeMonorepo (1M-10M LOC)",
            Self::PlanetaryMonorepo => "PlanetaryMonorepo (>10M LOC)",
        };
        f.write_str(label)
    }
}

/// Exact integer-only memory budget report comparing compact GFI1 stubs plus
/// bounded CST cache against naive full-AST residency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaleMemoryReport {
    /// Number of modules in the repository.
    pub module_count: usize,
    /// Average lines of code per module.
    pub avg_loc_per_module: usize,
    /// Total lines of code (`module_count * avg_loc_per_module`).
    pub total_loc: u64,
    /// Classified repository scale tier.
    pub scale_tier: ScaleTier,
    /// Exact RAM for all `CompactGfi1Stub` records (`module_count * 128 B`).
    pub stub_ram_bytes: u64,
    /// Bounded resident CST cache ceiling (`min(naive_full_ast_ram_bytes, 64 MiB)`).
    pub bounded_cst_cache_bytes: u64,
    /// Total bounded working-set RAM (`stub_ram_bytes + bounded_cst_cache_bytes`).
    pub total_bounded_ram_bytes: u64,
    /// Naive full-AST RAM if every module's syntax tree were kept resident.
    pub naive_full_ast_ram_bytes: u64,
    /// RAM saved by streaming CST eviction (`naive_full_ast_ram_bytes - total_bounded_ram_bytes`).
    pub memory_saved_bytes: u64,
    /// Integer fixed-point stub compression ratio scaled by 100
    /// (`naive_full_ast_ram_bytes * 100 / stub_ram_bytes`; e.g. `200_000` = `2000.00x`).
    pub compression_ratio_x100: u64,
    /// Total RAM savings in basis points (`0..=10_000`, where `10_000` = 100%).
    pub total_savings_bps: u64,
    /// Whether `total_bounded_ram_bytes <= 1 GiB`.
    pub fits_in_1gib: bool,
}

/// Computes the exact stub RAM vs naive full-AST RAM memory budget for a
/// repository with `module_count` modules averaging `avg_loc_per_module` LOC.
pub fn estimate_monorepo_memory_budget(
    module_count: usize,
    avg_loc_per_module: usize,
) -> ScaleMemoryReport {
    let mod_u64 = module_count as u64;
    let loc_u64 = avg_loc_per_module as u64;
    let total_loc = mod_u64.saturating_mul(loc_u64);
    let scale_tier = ScaleTier::from_total_loc(total_loc);

    let stub_ram_bytes = mod_u64.saturating_mul(COMPACT_GFI1_STUB_BYTES as u64);
    let naive_full_ast_ram_bytes = total_loc.saturating_mul(NAIVE_AST_BYTES_PER_LOC as u64);
    let cache_cap = DEFAULT_CST_CACHE_MAX_BYTES as u64;
    let bounded_cst_cache_bytes = naive_full_ast_ram_bytes.min(cache_cap);
    let total_bounded_ram_bytes = stub_ram_bytes.saturating_add(bounded_cst_cache_bytes);
    let memory_saved_bytes = naive_full_ast_ram_bytes.saturating_sub(total_bounded_ram_bytes);

    let compression_ratio_x100 = if stub_ram_bytes == 0 {
        0
    } else {
        let num = u128::from(naive_full_ast_ram_bytes).saturating_mul(100);
        let den = u128::from(stub_ram_bytes);
        (num / den).min(u128::from(u64::MAX)) as u64
    };

    let total_savings_bps = if naive_full_ast_ram_bytes == 0 {
        0
    } else {
        let num = u128::from(memory_saved_bytes).saturating_mul(10_000);
        let den = u128::from(naive_full_ast_ram_bytes);
        (num / den).min(10_000) as u64
    };

    ScaleMemoryReport {
        module_count,
        avg_loc_per_module,
        total_loc,
        scale_tier,
        stub_ram_bytes,
        bounded_cst_cache_bytes,
        total_bounded_ram_bytes,
        naive_full_ast_ram_bytes,
        memory_saved_bytes,
        compression_ratio_x100,
        total_savings_bps,
        fits_in_1gib: total_bounded_ram_bytes <= ONE_GIB_BYTES,
    }
}

/// Integrated planetary-scale workspace engine combining `ShardedSymbolIndex`
/// for permanent O(log N) symbol resolution and `BoundedCstCache` for
/// bounded-RAM streaming CST eviction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanetaryScaleWorkspaceIndex {
    pub symbol_index: ShardedSymbolIndex,
    pub cst_cache: BoundedCstCache,
}

impl PlanetaryScaleWorkspaceIndex {
    /// Creates an integrated workspace index with explicit shard count and
    /// strict resident CST memory bounds.
    pub fn new(shard_count: u8, max_resident_bytes: usize, max_resident_modules: usize) -> Self {
        Self {
            symbol_index: ShardedSymbolIndex::new(shard_count),
            cst_cache: BoundedCstCache::new(max_resident_bytes, max_resident_modules),
        }
    }

    /// Creates an integrated workspace index with default shard count (64)
    /// and default CST cache bounds (64 MiB / 256 modules).
    pub fn with_defaults() -> Self {
        Self::new(
            DEFAULT_SHARD_COUNT,
            DEFAULT_CST_CACHE_MAX_BYTES,
            DEFAULT_CST_CACHE_MAX_MODULES,
        )
    }

    /// Streams a parsed module through the engine:
    /// 1. Permanently indexes its `CompactGfi1Stub` and exported symbols in
    ///    `symbol_index`.
    /// 2. Inserts its CST into `cst_cache`, evicting LRU modules whenever
    ///    resident RAM or module count would exceed strict bounds.
    pub fn ingest_streaming_module(
        &mut self,
        stub: CompactGfi1Stub,
        cst_bytes: usize,
        node_count: u32,
        payload: Vec<u8>,
    ) -> CstInsertOutcome {
        let mod_id = stub.module_id.clone();
        let source_hash = stub.interface_hash;
        self.symbol_index.upsert_stub(stub);
        self.cst_cache
            .insert(mod_id, source_hash, cst_bytes, node_count, payload)
    }

    /// Resolves a qualified symbol in O(log N) and reports whether its owning
    /// module's CST is currently resident in `cst_cache`.
    pub fn resolve_symbol(&self, qualified_symbol: &str) -> Option<(&SymbolLoc, bool)> {
        let loc = self.symbol_index.lookup(qualified_symbol)?;
        let cst_resident = self.cst_cache.contains(&loc.module_id);
        Some((loc, cst_resident))
    }

    /// Touches a module's CST in `cst_cache`, refreshing its LRU recency.
    pub fn touch_module_cst(&mut self, module_id: &str) -> Option<&CachedCstEntry> {
        self.cst_cache.get(module_id)
    }

    /// Produces a `ScaleMemoryReport` for the currently indexed module count.
    pub fn memory_report(&self, avg_loc_per_module: usize) -> ScaleMemoryReport {
        estimate_monorepo_memory_budget(self.symbol_index.total_modules(), avg_loc_per_module)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_stub(module_id: &str, exports: &[&str], deps: &[&str]) -> CompactGfi1Stub {
        let exported_symbols: BTreeSet<String> = exports.iter().map(|s| (*s).to_owned()).collect();
        let dep_modules: BTreeSet<String> = deps.iter().map(|s| (*s).to_owned()).collect();
        CompactGfi1Stub::from_exports_and_deps(module_id.to_owned(), exported_symbols, dep_modules)
    }

    #[test]
    fn test_compact_gfi1_stub_determinism_and_footprint() {
        let stub_a = make_stub(
            "core::ledger",
            &["credit", "debit", "balance"],
            &["std::money", "core::audit"],
        );
        let stub_b = make_stub(
            "core::ledger",
            &["balance", "credit", "debit"],
            &["core::audit", "std::money"],
        );
        assert_eq!(stub_a.interface_hash, stub_b.interface_hash);
        assert_eq!(stub_a.interface_hash_hex().len(), 64);
        assert!(stub_a.exports_symbol("credit"));
        assert!(!stub_a.exports_symbol("withdraw"));
        assert!(stub_a.depends_on("core::audit"));
        assert!(!stub_a.depends_on("host::net"));
        assert!(stub_a.estimated_bytes() >= COMPACT_GFI1_STUB_BYTES);
    }

    #[test]
    fn test_sharded_symbol_index_crud_and_stale_symbol_cleanup() {
        let mut index = ShardedSymbolIndex::new(16);
        let v1 = make_stub("app::orders", &["create", "cancel", "legacy_fn"], &[]);
        assert_eq!(index.upsert_stub(v1), 3);
        assert_eq!(index.total_modules(), 1);
        assert_eq!(index.total_symbols(), 3);
        assert!(index.lookup("app::orders::legacy_fn").is_some());

        // Replace with v2 removing `legacy_fn` and adding `settle`.
        let v2 = make_stub(
            "app::orders",
            &["create", "cancel", "settle"],
            &["core::ledger"],
        );
        assert_eq!(index.upsert_stub(v2), 3);
        assert_eq!(index.total_modules(), 1);
        assert_eq!(index.total_symbols(), 3);
        assert!(index.lookup("app::orders::legacy_fn").is_none());
        let settled = index.lookup("app::orders::settle").expect("settle indexed");
        assert_eq!(settled.module_id, "app::orders");
        assert_eq!(settled.symbol_name, "settle");

        // Remove entire module and verify shards are pruned cleanly.
        assert!(index.remove_module("app::orders"));
        assert!(!index.remove_module("app::orders"));
        assert_eq!(index.total_modules(), 0);
        assert_eq!(index.total_symbols(), 0);
        assert!(index.shards().is_empty());
    }

    #[test]
    fn test_parallel_shard_build_order_invariance() {
        let shard_count = 16u8;
        let stubs: Vec<CompactGfi1Stub> = (0..120)
            .map(|i| {
                let mod_id = format!("pkg_{:02}::mod_{:04}", i % 5, i);
                let sym1 = format!("fn_{i}_a");
                let sym2 = format!("fn_{i}_b");
                let mut exports = BTreeSet::new();
                exports.insert(sym1);
                exports.insert(sym2);
                CompactGfi1Stub::from_exports_and_deps(mod_id, exports, BTreeSet::new())
            })
            .collect();

        // Simulate parallel workers producing independent shard chunks.
        let chunks: Vec<ShardBuildChunk> = (0..shard_count)
            .map(|sid| ShardedSymbolIndex::build_shard_chunk(sid, shard_count, &stubs))
            .collect();

        let mut asc = ShardedSymbolIndex::new(shard_count);
        for chunk in &chunks {
            asc.merge_shard_chunk(chunk.clone());
        }
        for stub in &stubs {
            asc.register_stub_only(stub.clone());
        }

        let mut desc = ShardedSymbolIndex::new(shard_count);
        for chunk in chunks.iter().rev() {
            desc.merge_shard_chunk(chunk.clone());
        }
        for stub in stubs.iter().rev() {
            desc.register_stub_only(stub.clone());
        }

        assert_eq!(asc.total_symbols(), 240);
        assert_eq!(asc.deterministic_digest(), desc.deterministic_digest());
        assert_eq!(asc.stats(), desc.stats());
    }

    #[test]
    fn test_bounded_cst_cache_strict_lru_order_and_refresh() {
        let mut cache = BoundedCstCache::new(1024, 3);
        let h = [7u8; 32];

        cache.insert("m1".to_owned(), h, 256, 10, Vec::new());
        cache.insert("m2".to_owned(), h, 256, 10, Vec::new());
        cache.insert("m3".to_owned(), h, 256, 10, Vec::new());
        assert!(cache.verify_invariants());
        assert_eq!(cache.resident_modules(), 3);

        // Refresh m1 so m2 becomes the least-recently-used module.
        assert!(cache.get("m1").is_some());
        assert!(cache.get("missing").is_none());

        let outcome = cache.insert("m4".to_owned(), h, 256, 10, Vec::new());
        match outcome {
            CstInsertOutcome::Inserted {
                resident_bytes,
                resident_modules,
                evicted,
            } => {
                assert_eq!(resident_bytes, 768);
                assert_eq!(resident_modules, 3);
                assert_eq!(evicted.len(), 1);
                assert_eq!(evicted[0].module_id, "m2");
            }
            other => panic!("expected Inserted outcome, got {other:?}"),
        }

        assert!(cache.contains("m1"));
        assert!(!cache.contains("m2"));
        assert!(cache.contains("m3"));
        assert!(cache.contains("m4"));
        assert!(cache.verify_invariants());
        assert_eq!(cache.stats().hits, 1);
        assert_eq!(cache.stats().misses, 1);
        assert_eq!(cache.stats().evictions, 1);
    }

    #[test]
    fn test_bounded_cst_cache_byte_limit_and_oversized_rejection() {
        let mut cache = BoundedCstCache::new(1000, 10);
        let h = [3u8; 32];

        cache.insert("a".to_owned(), h, 400, 20, Vec::new());
        cache.insert("b".to_owned(), h, 400, 20, Vec::new());
        assert_eq!(cache.resident_bytes(), 800);

        // Inserting 500 bytes requires evicting "a" (400B) so 400 + 500 = 900 <= 1000.
        let outcome = cache.insert("c".to_owned(), h, 500, 25, Vec::new());
        match outcome {
            CstInsertOutcome::Inserted {
                resident_bytes,
                evicted,
                ..
            } => {
                assert_eq!(resident_bytes, 900);
                assert_eq!(evicted.len(), 1);
                assert_eq!(evicted[0].module_id, "a");
            }
            other => panic!("expected Inserted, got {other:?}"),
        }

        // Oversized single module (> max_resident_bytes) must be rejected.
        let rejected = cache.insert("giant".to_owned(), h, 1001, 500, Vec::new());
        assert!(matches!(
            rejected,
            CstInsertOutcome::RejectedOversized {
                cst_bytes: 1001,
                max_resident_bytes: 1000,
                ..
            }
        ));
        assert_eq!(cache.stats().rejections, 1);
        assert!(cache.verify_invariants());
    }

    #[test]
    fn test_ten_thousand_module_simulated_index_and_lru_bound_proof() {
        const TOTAL_MODULES: usize = 10_000;
        const SIMULATED_CST_BYTES: usize = 64 * 1024; // 64 KiB per module (~640 MiB total)
        const MAX_RESIDENT_BYTES: usize = 2 * 1024 * 1024; // 2 MiB hard RAM ceiling
        const MAX_RESIDENT_MODULES: usize = 64;

        let mut engine = PlanetaryScaleWorkspaceIndex::new(
            DEFAULT_SHARD_COUNT,
            MAX_RESIDENT_BYTES,
            MAX_RESIDENT_MODULES,
        );

        for idx in 0..TOTAL_MODULES {
            let mod_id = format!("repo::pkg_{:02}::m_{:05}", idx % 32, idx);
            let mut exports = BTreeSet::new();
            exports.insert(format!("init_{idx}"));
            exports.insert(format!("run_{idx}"));
            exports.insert(format!("Type_{idx}"));
            exports.insert(format!("CONST_{idx}"));

            let mut deps = BTreeSet::new();
            if idx > 0 {
                deps.insert(format!("repo::pkg_{:02}::m_{:05}", (idx - 1) % 32, idx - 1));
            }

            let stub = CompactGfi1Stub::from_exports_and_deps(mod_id, exports, deps);
            let outcome =
                engine.ingest_streaming_module(stub, SIMULATED_CST_BYTES, 1_200, Vec::new());
            assert!(matches!(outcome, CstInsertOutcome::Inserted { .. }));

            // Strict bound proof at every streaming step:
            assert!(engine.cst_cache.resident_bytes() <= MAX_RESIDENT_BYTES);
            assert!(engine.cst_cache.resident_modules() <= MAX_RESIDENT_MODULES);
        }

        // All 10,000 modules x 4 exports = 40,000 symbols remain indexed.
        assert_eq!(engine.symbol_index.total_modules(), TOTAL_MODULES);
        assert_eq!(engine.symbol_index.total_symbols(), TOTAL_MODULES * 4);

        let shard_stats = engine.symbol_index.stats();
        assert_eq!(shard_stats.shard_count, DEFAULT_SHARD_COUNT);
        assert_eq!(
            shard_stats.non_empty_shards,
            usize::from(DEFAULT_SHARD_COUNT)
        );
        assert!(shard_stats.min_shard_symbols > 0);

        // Verify O(log N) resolution of earliest (evicted CST) and latest (resident CST) symbols.
        let (first_loc, first_resident) = engine
            .resolve_symbol("repo::pkg_00::m_00000::run_0")
            .expect("first module symbol must remain indexed");
        assert_eq!(first_loc.module_id, "repo::pkg_00::m_00000");
        assert!(!first_resident);

        let last_idx = TOTAL_MODULES - 1;
        let last_key = format!(
            "repo::pkg_{:02}::m_{:05}::run_{last_idx}",
            last_idx % 32,
            last_idx
        );
        let (last_loc, last_resident) = engine
            .resolve_symbol(&last_key)
            .expect("last module symbol must remain indexed");
        assert_eq!(last_loc.symbol_name, format!("run_{last_idx}"));
        assert!(last_resident);

        // Peak RAM never breached the 2 MiB ceiling (32 modules * 64 KiB = 2 MiB).
        let cache_stats = engine.cst_cache.stats();
        assert_eq!(cache_stats.peak_resident_bytes, MAX_RESIDENT_BYTES);
        assert_eq!(cache_stats.resident_modules, 32);
        assert_eq!(cache_stats.evictions, (TOTAL_MODULES - 32) as u64);
        assert!(engine.cst_cache.verify_invariants());
    }

    #[test]
    fn test_estimate_monorepo_memory_budget_10_loc_to_100m_loc() {
        // 10 LOC micro script
        let micro = estimate_monorepo_memory_budget(1, 10);
        assert_eq!(micro.total_loc, 10);
        assert_eq!(micro.scale_tier, ScaleTier::MicroScript);
        assert_eq!(micro.stub_ram_bytes, 128);
        assert_eq!(micro.naive_full_ast_ram_bytes, 5_120);
        assert!(micro.fits_in_1gib);

        // 100M LOC planetary monorepo (200,000 modules x 500 LOC)
        let planetary = estimate_monorepo_memory_budget(200_000, 500);
        assert_eq!(planetary.total_loc, 100_000_000);
        assert_eq!(planetary.scale_tier, ScaleTier::PlanetaryMonorepo);
        assert_eq!(planetary.stub_ram_bytes, 25_600_000);
        assert_eq!(
            planetary.bounded_cst_cache_bytes,
            DEFAULT_CST_CACHE_MAX_BYTES as u64
        );
        assert_eq!(planetary.naive_full_ast_ram_bytes, 51_200_000_000);
        assert_eq!(planetary.compression_ratio_x100, 200_000);
        assert!(planetary.total_savings_bps >= 9_980);
        assert!(planetary.fits_in_1gib);

        // Zero-module edge case
        let empty = estimate_monorepo_memory_budget(0, 0);
        assert_eq!(empty.total_loc, 0);
        assert_eq!(empty.stub_ram_bytes, 0);
        assert_eq!(empty.compression_ratio_x100, 0);
        assert_eq!(empty.total_savings_bps, 0);
        assert!(empty.fits_in_1gib);
    }

    #[test]
    fn test_serde_roundtrip_and_scale_tier_display() {
        let report = estimate_monorepo_memory_budget(10_000, 250);
        assert_eq!(report.scale_tier, ScaleTier::LargeMonorepo);
        assert_eq!(
            format!("{}", report.scale_tier),
            "LargeMonorepo (1M-10M LOC)"
        );

        let json = serde_json::to_string(&report).expect("serialize ScaleMemoryReport");
        let decoded: ScaleMemoryReport =
            serde_json::from_str(&json).expect("deserialize ScaleMemoryReport");
        assert_eq!(report, decoded);

        let stub = make_stub("std::collections", &["BTreeMap", "BTreeSet"], &[]);
        let stub_json = serde_json::to_string(&stub).expect("serialize CompactGfi1Stub");
        let stub_decoded: CompactGfi1Stub =
            serde_json::from_str(&stub_json).expect("deserialize CompactGfi1Stub");
        assert_eq!(stub, stub_decoded);
    }
}
