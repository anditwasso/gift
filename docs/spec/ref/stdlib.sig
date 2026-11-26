// Gift v2.4 Canonical 30-Module Standard Library Signature Reference (`std.*`)
// Pure-value methods only (zero mutating receiver methods); Perceus in-place reuse on unique ownership.
// @spec(SPEC-M4)

// 01. std.core: Bool, Never, Ordering, Option<T>, Result<T, E>, Unit
// 02. std.text: NFC Text, slice, len, contains, split, trim, bytes
// 03. std.bytes: Zero-copy Bytes, ByteCursor, slice(start, end), read_u8/u16/u32/u64_le
// 04. std.collections: List<T> (with/pushed/indexed/map/filter/fold/take), Map<K,V> (set/get/remove/pairs), Set<T> (with/is_disjoint/to_list)
// 05. std.bounded: Zone A BoundedVec<T, N>, BoundedMap<K, V, N>, BoundedSet<T, N>, BoundedArena<T, N>
// 06. std.decimal: Decimal<S>, RoundMode { HalfEven | Floor | Ceil | Trunc }, mul_quantize, div_quantize, hamilton_split
// 07. std.units: SI physical units (s, ms, us, ns, m, kg, B, KiB) & ISO-4217 currency units (USD, EUR, CNY, SGD)
// 08. std.math: abs, min, max, clamp, checked_pow, gcd, lcm
// 09. std.float: Zone C TotalF64 (IEEE-754 totalOrder, NaN-canonicalized)
// 10. std.security: Secret<T>, Untrusted<T>, Verified<T>, StaleView<T>, verify_with, ct_eq, zeroize
// 11. std.crypto: blake3_hash, sha256_hash, hmac_sha256, ed25519_verify, aead_seal, aead_open
// 12. std.codec: GFCBOR1 canonical encode/decode, Json canonical JCS, UTF-8 strict codec
// 13. std.time: port Clock (monotonic_ns, wall_utc_ms), Duration, Instant
// 14. std.task: parallel(a, b), race(a, b), within, CancellationToken, RecoveryOutcome { Ok | DomainErr | Retryable | FatalUnknown }
// 15. std.stream: Pull-based fused Stream<T>, bounded_channel, backpressure_map
// 16. std.io: port FileSystem, port Console (Zone B/C only)
// 17. std.net: port HttpClient, port HttpServer, port Tcp (Zone B/C only)
// 18. std.db: port Db, RelPlan typed |> query pipeline, mandatory RLS TenantContext
// 19. std.cache: StaleCache<T>, singleflight, GCRA rate_limit
// 20. std.events: Outbox, EventEnvelope, idempotent_dispatch, CDC tombstone
// 21. std.ledger: BelnapVoucher, EscrowCrdt, DbspZSet, EpochMigration4D
// 22. std.governance: LeaseManager, WriteLease, ImpactGraph, VerificationSession, RecoveryReceipt
// 23. std.auth: Session<Role>, TenantId, Zanzibar ReBAC ZedToken
// 24. std.flags: StepCtx-pinned feature flags, KillSwitch deterministic replay
// 25. std.cron: Timezone-aware deterministic CronSchedule
// 26. std.search: Hybrid BM25+Vector RRF returning StaleView<Untrusted<SearchHit>>
// 27. std.analytics: Arrow/Parquet GFCAS2 OLAP aggregation
// 28. std.obs: W3C TraceContext, ObsSafe cardinality-bounded metrics, PII redaction
// 29. std.test: SimClock, SimNet, SimDb, SplitMix64 DST seed runner
// 30. std.ai: Untrusted<AgentProposal>, PolicyGate, SimLlm GFTREC01 deterministic replay
