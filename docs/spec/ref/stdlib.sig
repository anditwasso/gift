// Gift ADR-071 Stratified Standard Library Signature Reference (`std.*`)
// Pure-value methods only (zero mutating receiver methods); Perceus in-place reuse on unique ownership.
// Stratification:
//   - v1.0 Core (7 modules): std.core, std.text, std.bytes, std.collections, std.bounded, std.decimal, std.time
//   - v1.1+ Domain & Zone-C Extensions (23 modules): explicitly tagged [v1.1+] and/or [Zone C]
// @spec(SPEC-M4)

// =============================================================================
// PART I: v1.0 CORE STANDARD LIBRARY (7 MODULES)
// =============================================================================

// 01. std.core [v1.0 Core]
// Fundamental types, unified 4-state Outcome lattice (NO Retryable), flat security
// product lattice Qual<T, C, I>, and concurrency snapshot vs OCC handle primitives.
type Bool = true | false
type Never
type Unit = ()
type Ordering = Less | Equal | Greater
type Option<T> = Some(T) | None
type Result<T, E> = Ok(T) | Err(E)

// Unified 4-state recovery/concurrency lattice: Ok ⊑ Fail ⊑ Cancel ⊑ Halt (NO Retryable).
// Join (⊔) is monotonic permission-shrinking: Perm(a ⊔ b) ⊆ Perm(a) ∩ Perm(b).
type Outcome<T, E> = Ok(T) | Fail(E) | Cancel | Halt

// Flat security product lattice (Confidentiality C × Integrity I).
type ConfLevel = Public | Internal | Secret
type IntegLevel = Untrusted | Verified
type Qual<T, C, I>
type Secret<T> = Qual<T, Secret, Verified>
type Untrusted<T> = Qual<T, Public, Untrusted>
type Verified<T> = Qual<T, Public, Verified>

// Post-suspend read-only entity view vs optimistic concurrency control write handle.
// Crossing a suspendable port degrades an active entity binding to StaleSnapshot<E>;
// mutation requires acquiring an OccHandle<E> via `with_lease` and validating version/commit.
type StaleSnapshot<E>
type OccHandle<E>

// 02. std.text [v1.0 Core]
// UTF-8 NFC-normalized immutable text; zero Bidi control characters; pure-value methods.
// Text: len, is_empty, slice(start, end), contains, starts_with, ends_with, split, trim, bytes, chars

// 03. std.bytes [v1.0 Core]
// Zero-copy immutable byte buffer and invariant-checked cursor.
// Bytes: len, is_empty, slice(start, end), read_u8/u16/u32/u64_le, read_u16/u32/u64_be, eq_ct
// ByteCursor: advance, remaining, slice_next

// 04. std.collections [v1.0 Core]
// Deterministic pure-value persistent collections (BTree-backed Map/Set for canonical iteration order).
// List<T>: len, is_empty, with(idx, val), pushed(val), indexed(), map, filter, fold, take, all, any
// Map<K, V>: len, is_empty, get(k), contains(k), set(k, v), remove(k), keys(), pairs(), all, any
// Set<T>: len, is_empty, contains(v), with(v), without(v), is_disjoint(other), to_list(), all, any

// 05. std.bounded [v1.0 Core · Zone A]
// Compile-time capacity-bounded containers for zero-allocation Zone A execution.
// BoundedVec<T, N>: len, cap, is_empty, pushed(val), get(idx), slice(start, end), all, any
// BoundedMap<K, V, N>: len, cap, get(k), set(k, v), remove(k), pairs(), all, any
// BoundedSet<T, N>: len, cap, contains(v), with(v), is_disjoint(other), all, any
// BoundedArena<T, N>: alloc(val), get(handle), len, cap

// 06. std.decimal [v1.0 Core]
// Nominal currency/unit-tagged fixed-scale exact decimal arithmetic (I256 intermediate, single rounding).
// Zero raw binary floating-point in Zone A/B.
type Decimal<C, S>
type RoundMode = HalfEven | Floor | Ceil | Trunc
// Decimal<C, S>: add, sub, mul_quantize(rhs, mode), div_quantize(rhs, mode), hamilton_split(weights), zero, abs, min, max

// 07. std.time [v1.0 Core]
// Deterministic monotonic/wall clock port and unambiguous duration literals (ns|us|ms|s|min|h).
port Clock {
  fn monotonic_ns() -> Int
  fn wall_utc_ms() -> Int
}
// Duration: from_ns, from_us, from_ms, from_s, from_min, from_h, as_ns, checked_add, checked_sub
// Instant: elapsed_since(earlier), checked_add(dur)

// =============================================================================
// PART II: v1.1+ DOMAIN & ZONE-C EXTENSION MODULES (23 MODULES)
// =============================================================================

// 08. std.units [v1.1+]
// Compile-time Z^k SI physical dimensions (s, ms, us, ns, min, h, m, kg, B, KiB) & ISO-4217 currencies (USD, EUR, CNY, SGD).

// 09. std.math [v1.1+]
// Exact integer and bounded rational helpers: abs, min, max, clamp, checked_pow, gcd, lcm.

// 10. std.float [v1.1+][Zone C]
// IEEE-754 totalOrder canonicalized floating-point isolated strictly to Zone C: TotalF64 (NaN-canonicalized, from_dec, to_bits).

// 11. std.security [v1.1+]
// Security lattice combinators over Qual<T, C, I>: verify_with, declassify_with_audit, ct_eq, zeroize.

// 12. std.crypto [v1.1+]
// Deterministic cryptographic primitives: blake3_hash, sha256_hash, hmac_sha256, ed25519_verify, aead_seal, aead_open.

// 13. std.codec [v1.1+]
// Canonical wire codecs: GFCBOR1 canonical encode/decode, Json canonical JCS, strict UTF-8 NFC codec.

// 14. std.task [v1.1+]
// Structured concurrency over unified Outcome<T, E>: parallel(a, b), race(a, b), within, CancellationToken.

// 15. std.stream [v1.1+]
// Pull-based fused Stream<T>, bounded_channel, backpressure_map (fused |> pipelines).

// 16. std.io [v1.1+][Zone C]
// External host I/O ports: port FileSystem, port Console (Zone B/C boundary only).

// 17. std.net [v1.1+][Zone C]
// Network boundary ports: port HttpClient, port HttpServer, port Tcp (Zone B/C boundary only).

// 18. std.db [v1.1+]
// Typed relational query port: port Db, RelPlan typed |> query pipeline, mandatory RLS TenantContext, OccHandle<E> commit.

// 19. std.cache [v1.1+]
// Read-through stale-safe caching: StaleSnapshot<T> backed cache, singleflight, GCRA rate_limit.

// 20. std.events [v1.1+]
// Transactional outbox & CDC: Outbox, EventEnvelope, idempotent_dispatch, CDC tombstone.

// 21. std.ledger [v1.1+]
// Distributed state & migration primitives: BelnapVoucher, EscrowCrdt, DbspZSet, EpochMigration4D.

// 22. std.governance [v1.1+]
// Lease & workspace verification governance: LeaseManager, WriteLease, OccHandle<E>, ImpactGraph, VerificationSession, RecoveryReceipt.

// 23. std.auth [v1.1+]
// Authorization & tenant context: Session<Role>, TenantId, Zanzibar ReBAC ZedToken.

// 24. std.flags [v1.1+]
// Deterministic feature flags: StepCtx-pinned feature flags, KillSwitch deterministic replay.

// 25. std.cron [v1.1+]
// Deterministic schedule evaluation: Timezone-aware deterministic CronSchedule.

// 26. std.search [v1.1+]
// Hybrid retrieval returning security-qualified stale views: BM25+Vector RRF -> StaleSnapshot<Qual<SearchHit, Public, Untrusted>>.

// 27. std.analytics [v1.1+][Zone C]
// Columnar OLAP aggregation: Arrow/Parquet GFCAS2 streaming aggregation (Zone C boundary).

// 28. std.obs [v1.1+]
// Cardinality-bounded observability: W3C TraceContext, ObsSafe metrics, automatic Qual<T, Secret, _> PII redaction.

// 29. std.test [v1.1+]
// Deterministic Simulation Testing (DST): SimClock, SimNet, SimDb, SplitMix64 DST seed runner.

// 30. std.ai [v1.1+][Zone C]
// External AI boundary isolation: Qual<AgentProposal, Public, Untrusted>, PolicyGate, SimLlm GFTREC01 deterministic replay.
