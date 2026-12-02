> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md)

# Domain D02: Cloud Backend, SaaS, Distributed Microservices, Search, OLAP & CDC

> **Normative Domain Architecture Specification** — Defines the mutually exclusive, collectively exhaustive (MECE) architecture for multi-tenant cloud backends, distributed SaaS microservices, event-driven workflows, search, columnar analytics, and change data capture (CDC) in Gift Core v1.0. All capabilities in this domain are expressed strictly within the frozen **21-word LL(1) grammar** (`+0` global keywords) and add **`+0` SLOC** to the isolated Wall 2 Trusted Computing Base (`gift-tcb-core`, `gift-mk-*`, `gift-verdict-mux`, `gift-verifier`).

## 1. Domain Scope & MECE Sub-Domain Decomposition

This specification partitions cloud backend and distributed systems engineering into six non-overlapping sub-domains. Every runtime concern maps to exactly one primary sub-domain, an explicit Gift execution zone, and a concrete standard library module (existing in `std/MANIFEST.json` or specified below as an additive Zone B/C library extension).

| Sub-Domain | Operational Scope | Existing `std.*` Modules | Additive Triad Modules | Primary Zone & Capability |
| :--- | :--- | :--- | :--- | :--- |
| **2.1 Multi-Tenant SaaS APIs** | HTTP/1.1-2-3, gRPC over HTTP/2, WebSocket framing, TLS 1.3 termination, ingress resource caps, graceful SIGTERM drain | `std.http`, `std.tls`, `std.net`, `std.signal`, `std.json`, `std.cbor`, `std.observe` | None | Zone B orchestration + Zone C `port` (`AllowNet`, `AllowEnv`) |
| **2.2 AuthN, AuthZ & ReBAC** | Token validation, sealed `TenantCap`, RBAC/ABAC policy predicates, Zanzibar ReBAC with `ZedToken` causality, RLS defense-in-depth | `std.auth`, `std.crypto`, `std.secret`, `std.sql` | None | Zone A pure policy + Zone B/C `AuthPort` (`AllowNet`) |
| **2.3 Event-Driven Inbox/Outbox & Sagas (`R1`–`R8`)** | Transactional Outbox/Inbox, fenced single-writer dispatch, CloudEvents/`GFCBOR1` envelopes, LIFO Saga compensation, 3-way reconciliation | `std.events`, `std.outbox`, `std.tx`, `std.reconcile`, `std.outcome4` | None | Zone A transition kernel + Zone B/C `OutboxPort`/`EventsPort`/`TxPort` (`AllowNet`, `AllowFs`) |
| **2.4 Caching, Rate-Limiting & Feature Flags** | Bounded TTL/SWR caches with `StaleCache<T>` taint isolation, Token-Bucket/GCRA limiters, epoch-pinned feature flags & kill switches | `std.cache`, `std.ratelimit`, `std.flags` | None | Zone A admission/eval math + Zone B/C ports (`AllowNet`, `AllowClock`, `AllowEnv`) |
| **2.5 Civil Cron & Durable Workflows** | Timezone-aware civil recurrence on pinned IANA `TzDb`, DST disambiguation, effectively-once CAS firing, `PersistedCPS` (`GSP2`) checkpoints | `std.cron`, `std.tz`, `std.time`, `std.duration`, `std.uuid` | None | Zone A recurrence/step math + Zone B/C `CronPort` (`AllowClock`) |
| **2.6 Search, OLAP & CDC Triad** | Hybrid BM25 + Vector RRF search, Arrow/Parquet columnar OLAP over `GFCAS2`, dual-lane CDC with `GFENV1` GDPR crypto-shredding tombstones | `std.cbor`, `std.hash`, `std.secret`, `std.tx` | `std.search`, `std.analytics`, `std.cdc` | Zone A RRF/fence math + Zone B/C wheel-first adapters (`AllowNet`, `AllowFs`, `AllowClock`) |

### 1.1 Sub-Domain 2.1: Multi-Tenant SaaS APIs (HTTP, gRPC, WebSocket)

Multi-tenant SaaS ingress terminates TLS 1.3 (`std.tls`) and structured HTTP/1.1-2-3, gRPC (HTTP/2 framing with `GFCBOR1` or Protobuf payloads behind Zone C codecs), and WebSocket streams inside Zone C adapters (`std.http`, `std.net`).

1. **Bounded Ingress Envelopes**: Every inbound frame MUST pass `is_request_within_limits(req, lim)` (`std.http`) before entering Zone B business orchestration. Header counts (`max_headers`), payload lengths (`max_body_bytes`), and per-request deadlines (`timeout_ms`) are checked deterministically; oversized or malformed payloads are rejected at the Zone C perimeter without touching transactional database pools.
2. **Untrusted Ingress Wrapping**: All network-decoded payloads cross from Zone C into Zone B wrapped as `Untrusted<T>`. Zone A core state machines MUST NOT accept `Untrusted<T>` directly; Zone B validates structural and semantic constraints before constructing validated Zone A inputs.
3. **Graceful Drain (`std.signal`)**: Upon `SIGTERM`, the dedicated `control_plane_rt` marks `/readyz` unready, stops accepting new connections, and executes a bounded water-filling drain (`GIFT_SHUTDOWN_GRACE_MS = 25_000`) that shifts unused ingress drain time into active `E2` external-effect settlement so rolling deployments minimize unresolved dispatch states.

### 1.2 Sub-Domain 2.2: AuthN, AuthZ & ReBAC (`TenantCap`, Zanzibar / `ZedToken`)

Authorization separates **authentication** (verifying cryptographic tokens at the Zone C perimeter), **coarse tenant and role gating** (Zone A pure decision logic), and **fine-grained relationship-based access control (ReBAC)** (Zone C Zanzibar graph queries with causal freshness tokens).

1. **Sealed Capability Witnesses (`std.auth`)**: `AuthPort.verify_token` produces an `AuthToken`, and `AuthPort.issue_tenant_cap` produces a `TenantCap { tenant_id, required_role_bit, min_issued_at_ms }`. `TenantCap` constructors are sealed to `std.auth` so application code cannot forge a tenant capability from raw integers.
2. **Compile-Time Authorization Gates**: The compiler enforces four static diagnostics on authenticated service surfaces:
   - `E-AUTH-UNCHECKED-ENDPOINT`: A handler accepting external `HttpPort` traffic omits an explicit `AuthPort` or `PublicEndpoint` capability boundary.
   - `E-AUTH-MISSING-TENANT-CAP`: A tenant-scoped `SqlPort`, `CachePort`, `SearchPort`, or `AnalyticsPort` call is invoked without a live `TenantCap` witness in scope.
   - `E-AUTH-CROSS-TENANT-MIX`: Two distinct `TenantCap` values (or records tagged with different tenant witnesses) are combined in a single `TxScope` without an explicit cross-tenant administrative capability.
   - `E-AUTH-MISSING-PROOF`: A privileged state transition is reached without an `AuthVerdict` witness proving `granted == true`.
3. **Zone A Pure Policy Evaluation**: `authorize_principal(tok, cap, now_ms) -> AuthVerdict` runs in Zone A with SMT-checked contracts (`valid_window`, `non_neg_mask`, `pos_role_bit`), yielding deterministic reason codes (`0 = Granted`, `1 = ExpiredOrRevoked`, `2 = TenantMismatch`, `3 = MissingRole`).
4. **Zanzibar ReBAC & `ZedToken` Causality**: Fine-grained document/resource ACLs delegate to Zone C Zanzibar engines (SpiceDB or OpenFGA over gRPC) behind `AuthPort`. Every permission mutation returns a monotonic `ZedToken` persisted alongside the resource version. Subsequent authorization checks pass `at_least_as_fresh(zed_token)` to defeat the **New Enemy Problem** (stale ACL reads granting access after revocation).
5. **Database Defense-in-Depth**: Even when Zone B holds a valid `TenantCap`, the Zone C `SqlPort` adapter binds `SET LOCAL app.tenant_id = $1` inside every `TxScope` against PostgreSQL tables protected by `FORCE ROW LEVEL SECURITY`.

### 1.3 Sub-Domain 2.3: Event-Driven Inbox/Outbox & Sagas (`R1`–`R8`)

Distributed state mutations never dual-write to a database and a message broker. All cross-service side effects and multi-step Sagas obey eight normative reliability invariants (`R1`–`R8`):

| Invariant | Name | Normative Rule & Mechanism |
| :--- | :--- | :--- |
| **`R1`** | **Atomic State + Outbox Commit** | Domain state updates and `OutboxPort.enqueue` execute inside the exact same linear `TxScope` (`std.tx`), guaranteeing zero lost events on crash. |
| **`R2`** | **Symmetric Transactional Inbox** | Consumers record `(source_id, event_id)` in `event_inbox` with `ON CONFLICT DO NOTHING` inside the same `TxScope` as the Zone A state transition, converting at-least-once delivery into effectively-once state mutation. |
| **`R3`** | **Monotonic Fenced Dispatch** | Relays transition outbox rows `Pending(0) -> Dispatching(1)` via `claim_record(rec, fence)` (`std.outbox`) requiring `fence.worker_epoch >= rec.fence_epoch`. Stale workers fail `complete_delivery` (`never stale_worker: rec.fence_epoch != worker_epoch`). |
| **`R4`** | **Contiguous Partition/Key Watermarks** | Ordered consumers validate `validate_delivery(ev, cursor, max_payload_bytes)` (`std.events`) and advance `EventCursor` strictly monotonically (`ev.sequence_no == cursor.last_sequence_no + 1`). Large payloads (> 4 KiB) use `GFCAS2` claim-check references instead of bloating broker frames. |
| **`R5`** | **Bounded Retries & Non-Blocking DLT** | Failed dispatches increment `attempt_count` via `fail_or_dead_letter`. Exceeding `max_attempts` (default `24`) or `MAX_OUTBOX_AGE_SECS` (`21_600` s / 6 h) transitions the record to `DeadLettered(3)` in cold storage (`e2_dlq`) without blocking unrelated keys. |
| **`R6`** | **Bounded LIFO Saga Compensation** | Multi-step durable workflows register compensating actions on a bounded LIFO stack (`MAX_COMPENSATE_FRAMES = 256`, checked before external dispatch). Upon `Outcome4.FAIL` or `Outcome4.CANCEL`, compensations execute in reverse order with idempotent keys. |
| **`R7`** | **Three-Way E2 Dispatch Classification** | Every external side effect (`E2`) is statically classified as `IdempotentE2` (safe to retry until `DLQ_RETRY_EXHAUSTED`), `ReconcilableE2` (routed to read-back status query `DLQ_RECONCILE_PENDING`), or `OpaqueNonIdempotentE2` (crash during `DISPATCHING` escalates immediately to `AMBIGUOUS_HALT`, never auto-retried). |
| **`R8`** | **Three-Way Ledger Reconciliation** | Periodic `std.reconcile` sagas stream internal ledger snapshots, outbox receipts, and external counterparty statements (CSV/MT940/ISO20022) in bounded RAM to detect silent oracle drift and emit auditable discrepancy tickets. |

### 1.4 Sub-Domain 2.4: Caching, Rate-Limiting & Feature Flags

1. **Taint-Isolated Caching (`std.cache`)**: Cache reads return `StaleCache<T>` (a sealed Zone B wrapper). The type system forbids passing `StaleCache<T>` into Zone A authoritative mutations (`E2` writes or balance checks) without re-reading authoritative state inside `TxScope`. `classify_entry(entry, now_ms)` deterministically classifies entries as `Fresh(1)`, `StaleUsable(2)`, or `Expired(3)` under strict `CacheQuota` bounds (`admit_quota`). Zone C adapters pair local bounded `moka` caches with distributed Redis/Valkey, singleflight request coalescing, and $O(1)$ tag-generation invalidation.
2. **Hybrid GCRA & Token-Bucket Rate Limiting (`std.ratelimit`)**: Both `refill_tokens`/`check_allow` and `gcra_allow`/`gcra_advance` are verified Zone A arithmetic kernels enforcing monotonic clocks (`never clock_regression`) and non-negative balances (`keep non_neg_remaining`). Zone C adapters combine local in-process limiters (`governor`) with atomic Valkey/Redis GCRA scripts and explicit failure modes (`FailClosed` for security/billing endpoints; `DegradeToLocal` for non-critical read APIs).
3. **Epoch-Pinned Feature Flags (`std.flags`)**: `evaluate_flag(rule, ctx)` computes deterministic basis-point buckets in `[0, 9999]` (`compute_bucket_bps`) with explicit `kill_switch` precedence (`reason_code = 1`) and minimum application version gating (`reason_code = 2`). For long-running durable workflows, `FlagsPort.pin_epoch(tenant_id)` captures the flag evaluation epoch into the workflow's `PersistedCPS` header so mid-flight replays never diverge when rollout percentages change.

### 1.5 Sub-Domain 2.5: Civil Cron & Durable Workflows

1. **Static UTC-Anchor Recurrence Ban (`E-CRON-UTC-RECURRENCE`)**: Adding fixed 86,400-second offsets to UTC timestamps breaks across Daylight Saving Time (DST) transitions. Gift rejects recurring civil schedules computed from raw UTC arithmetic and requires persisted `(CivilRecurrence, TzId, Disambiguation, OverlapPolicy, MisfirePolicy)` evaluated against a pinned IANA `TzDb` (`std.tz`, `std.cron`).
2. **Effectively-Once Occurrence Firing**: Each scheduled occurrence derives a deterministic BLAKE3 `occurrence_id = blake3("GIFT:CRON:OCC:V1\0" || tenant_id || job_id || civil_slot)` and claims execution via atomic `TxScope` compare-and-swap before invoking `advance_schedule`. Missed ticks are counted deterministically (`count_missed_ticks`) and handled per `MisfirePolicy` (`Skip`, `CoalesceOne`, `CatchUpBounded`).
3. **Durable Workflows (`PersistedCPS`)**: Long-running orchestrations suspend across `Net`, `Clock`, or human-approval boundaries by serializing live locals into canonical `GSP2` checkpoints. All live values across a suspension point MUST satisfy `Persisted(T) => Codec(T) && Send(T)` (`E-CAP-NOT-PERSISTED`).

### 1.6 Sub-Domain 2.6: The Missing `std.search` / `std.analytics` / `std.cdc` Triad

`std/MANIFEST.json` currently catalogs 58 modules and does not yet include `std.search`, `std.analytics`, or `std.cdc`. These three modules complete the cloud backend triad as pure library additions in Zone B/C with **zero new keywords** and **zero Wall 2 changes**, obeying one non-negotiable isolation law:

> **Zero OLTP / Zone A Pollution Invariant**: Zone A pure kernels and transactional OLTP databases (`TxScope`) MUST NEVER execute inverted full-text scans, columnar OLAP aggregations, or approximate nearest-neighbor (ANN) vector searches. Every record returned by `std.search` or `std.analytics` is double-wrapped as `StaleView<Untrusted<T>>` (sealed constructors). To mutate authoritative state from a search hit or analytics result, Zone B MUST extract the entity identifier, re-read the authoritative aggregate inside `TxScope` under a live `TenantCap`, and run the Zone A transition kernel.

1. **`std.search` (Full-Text & Hybrid BM25 + Vector RRF)**:
   - Exposes typed AST queries (`SearchQuery`, `HybridQuery`) with zero raw query-string interpolation (eliminating Lucene/DSL injection) and mandatory `TenantCap` filter pushdown.
   - Zone C adapters wrap wheel-first engines (`tantivy` for embedded single-node, `meilisearch-sdk` for typo-tolerant SaaS search, `opensearch` for multi-TB clusters, and `pgvector`/`qdrant-client` for ANN vectors) behind `SearchPort`.
   - **Deterministic Hybrid RRF Fusion (Zone A)**: Concurrent Zone B fan-out retrieves ranked BM25 and vector candidate lists, then invokes a Zone A pure fusion kernel using fixed-scale `I64` (`ScaledI64`, scale $10^9$) Reciprocal Rank Fusion:
     $$\text{RRF}(d) = \sum_{r \in \{\text{bm25}, \text{vec}\}} \left\lfloor \frac{w_r \cdot 10^9}{k + \text{rank}_r(d)} \right\rfloor, \quad k = 60$$
     Ties break canonically by `(rrf_score_desc, doc_id_asc)` so search rankings are bit-exact across architectures and replays.
   - Optional bounded read-your-writes freshness via `SearchPort.wait_watermark(tenant_cap, tx_lsn, deadline_ms) -> Outcome4<Bool, SearchErr>`.
2. **`std.analytics` (Columnar OLAP over `GFCAS2` Arrow/Parquet)**:
   - Exposes typed relational/Substrait-compatible `AnalyticsQuery` plans with mandatory `TenantCap` scoping and bounded memory/row budgets (`within MemBudget(...)`).
   - Zone C adapters wrap `duckdb` + `arrow` + `parquet` (streaming directly over content-addressed `GFCAS2` `CasStreamRef` objects in $O(1)$ host RAM) and `clickhouse` (`RowBinary`/`ArrowStream`, `ReplacingMergeTree(lsn)`), plus optional `dbsp` incremental streaming rollups.
   - Large exports return `StaleView<CasStreamRef>` rather than buffering result sets in Zone B heap memory.
3. **`std.cdc` (Dual-Lane CDC & `GFENV1` GDPR Crypto-Shredding)**:
   - **Lane 1 (Transactional `e2_outbox` Relay, Default)**: Zone C relay tails `e2_outbox` (`LISTEN gift_cdc` + `FOR UPDATE SKIP LOCKED` keyset cursor) and streams canonical `GFCBOR1` `CdcRecord { tenant_id, schema_fp, lsn, op, subject_id, pii_envelope_ref }` to search/OLAP sinks or optional Kafka/Redpanda/NATS brokers.
   - **Lane 2 (Logical Replication, High-TPS)**: Zone C `pgoutput` replication consumer or Debezium Postgres connector streams WAL changes from a dedicated replication slot. Sinks apply updates idempotently keyed by monotonic `lsn` (`ReplacingMergeTree(lsn)` in ClickHouse; `version_type=external` in OpenSearch).
   - **GDPR Crypto-Shredding Tombstone Pipeline**:
     - Compile-time `@pii`-free static field classification (via `Secret<T>` / `PiiField<T>` wrapper types in `std.secret`, enforcing `E-CDC-PII-UNSHREDDABLE` if any PII-typed column is projected into a search or OLAP schema without a `subject_id` key or `Redact` projection).
     - Subject erasure destroys the `GFENV1` per-subject data encryption key (DEK) and atomically emits `CdcOp.ShredSubject { tenant_id, subject_id, shred_lsn }` to `e2_outbox`.
     - Downstream sinks physically expunge deleted segments (Tantivy segment merge, OpenSearch `_forcemerge?only_expunge_deletes=true`, ClickHouse `DELETE` + `OPTIMIZE TABLE FINAL`, `GFCAS2` Parquet row-group rewrite + Merkle GC) and return signed `ShredReceipt`s tracked by a durable Saga.
     - Every sink maintains a monotonic `shred_lsn` fence per `(tenant_id, subject_id)` and drops any delayed or replayed `CdcRecord` with `rec.lsn < shred_lsn`, preventing zombie PII resurrection.

## 2. Exact Mapping to Gift Core Primitives

Every architectural concern in Domain D02 lowers cleanly onto Gift's existing core primitives without adding language surface syntax.

### 2.1 Three-Zone Separation & Effect Rows

In Gift Core v1.0, Zone B functions declare their effect row via the contextual `by` clause (e.g., `by Db, Net, Auth, Clock`), which denotes the semantic effect row `! Db, Net, Auth, Clock` in the type-and-effect system (`JPI_5`).

| Layer | Zone | Effect Row (`by ...`) | Allowed Primitives | Forbidden Operations |
| :--- | :--- | :--- | :--- | :--- |
| **Pure Policy & State Machines** | **Zone A** | Empty (pure) | `always`, `keep`, `never`, `within`, `I64..I128`, `Decimal<S>`, `BoundedVec/Map`, `Outcome4`, `GFCBOR1` wire types | Any `port` I/O, `Clock`, `Net`, `Db`, `Auth`, `Untrusted<T>` unvalidated, `StaleCache<T>`, `StaleView<T>`, `CowClone` (default `never: CowClone`) |
| **Workflow & Service Orchestration** | **Zone B** | `by Db, Net, Auth, Clock` (subset per fn) | `port` calls, `TxScope`, `PersistedCPS` yields, structured concurrency, `std.events`/`outbox`/`cache`/`ratelimit`/`flags`/`cron`/`search`/`analytics`/`cdc` | Raw pointers (`PtrInt`), `unsafe`, ambient wall-clock without `Clock`, unguarded `Secret<T>` persistence |
| **Host & External Adapters** | **Zone C** | Capability-gated host `port` (`AllowNet`, `AllowFs`, `AllowClock`, `AllowEnv`) | Wheel-first Rust/FFI crates (`sqlx`, `tonic`, `rdkafka`, `tantivy`, `duckdb`, `jiff`, `moka`, `governor`) behind `gift_host_firewall` (`catch_unwind` + `QuarantineGuard` + `TenantQuota`) | Direct access to Wall 2 TCB; bypassing `Untrusted<T>` wrapping on ingress |

### 2.2 CALM 3-Tier Monotonicity Classification

Grounded in the CALM theorem (Consistency As Logical Monotonicity, formalized in `proofs/lean4/Gift/Distributed/Gift06_DistributedCalmMpstLocks.lean`), Gift classifies every distributed operation into three coordination tiers so the compiler and runtime insert consensus or transactional barriers only where non-monotonicity demands them:

| CALM Tier | Algebraic Property | Coordination Requirement | Domain D02 Examples |
| :--- | :--- | :--- | :--- |
| **Tier 0 (Monotonic)** | Inflationary join-semilattice ($x \sqsubseteq x \sqcup y$), order- and duplicate-insensitive | **Zero coordination** (0 RTT); safe for local execution, async fan-out, and parallel merge | `event_inbox` deduplication inserts, append-only audit logs, `shred_lsn` tombstone watermarks, `Outcome4` severity joins (`OK ⊑ FAIL ⊑ CANCEL ⊑ HALT`), monotonic metric counters |
| **Tier 1 (Causal / Bounded)** | Monotonic with respect to a causal frontier or read watermark | **Bounded causal token** (0–1 RTT); no global lock | Zanzibar ReBAC `at_least_as_fresh(zed_token)`, `SearchPort.wait_watermark(tx_lsn, deadline_ms)`, `FlagContext.pinned_epoch`, `EventCursor` per-partition contiguous watermark |
| **Tier 2 (Non-Monotonic)** | Reads negation/absence or enforces global conservation/exclusivity | **Mandatory coordination barrier** (`TxScope` Serializable / fenced CAS / Raft quorum) | Ledger debit (`l.from_bal >= amt`), `claim_record` `DISPATCHING` lease acquisition, `CronPort` occurrence CAS claim, `TenantQuota` hard cap check, `Privacy.shred_subject` DEK destruction |

### 2.3 `PersistedCPS` (`GSP2`) & 5-Axis Capability Lattice

Durable workflows compile into explicit state machines whose suspension frames serialize to canonical `GSP2` (`GFCBOR1` payload + schema fingerprint + pinned flag/auth epochs).

1. **5-Axis Capability Enforcement**: Every live local crossing a suspension point MUST satisfy `Persisted(T)`, which implies `Codec(T) && Send(T)`. Non-serializable handles (`TxScope`, open sockets, `BufLease`) and `Secret<T>` plaintexts are statically rejected across yield points (`E-CAP-NOT-PERSISTED`, `E-SEC-PC-PERSIST`).
2. **Deterministic Resource Ceilings**:
   - `MAX_CPS_FRAME_BYTES = 262_144` (256 KiB; warning emitted at `65_536` bytes via `W-DUR-FRAME-LARGE`).
   - `MAX_CPS_RECURSION_DEPTH = 16` (ensures `16 * 3 = 48 < GFCBOR1 MAX_DECODE_DEPTH(64)` so persisted frames never fail to deserialize).
   - `MAX_COMPENSATE_FRAMES = 256` per workflow run.
   - `MAX_CPS_CHECKPOINTS = 10_000` per run (unbounded loops MUST call `continue_as_new` to avoid $O(N^2)$ WAL amplification).
   - **Tenant-Scoped `CasRef` Auto-Offload**: Payloads or compensation arguments exceeding `4_096` bytes offload automatically to `GFCAS2` keyed by `(tenant_id, blake3("GIFT:CAS:BLOB:V1\0" || tenant_id || cbor_bytes))`, preventing cross-tenant deduplication side-channels while keeping WAL rows compact (caps: `64` blobs/frame, `16 MiB`/blob, `64 MiB`/workflow).

### 2.4 `Outcome4` Four-Way Recovery Semilattice

All distributed calls return `Outcome4<T, E>` (`OK(0) ⊑ FAIL(1) ⊑ CANCEL(2) ⊑ HALT(3)`):

- **`OK(0)`**: Transition succeeded; advance cursor or checkpoint.
- **`FAIL(1)`**: Recoverable domain or transient transport error (`408`/`429`/`5xx`). Eligible for bounded retry, circuit-breaker accounting, or Saga compensation.
- **`CANCEL(2)`**: Structured-concurrency cancellation or shutdown deadline. MUST NOT auto-retry; unwinds registered LIFO Saga compensations cleanly.
- **`HALT(3)`**: Deterministic fault (arithmetic trap, contract violation, panic firewall trip, or `AMBIGUOUS_HALT` on an `OpaqueNonIdempotentE2` crash). MUST NOT auto-retry; freezes the workflow for fenced operator resolution (`resolve-halt --fence <tok>`) logged to an immutable audit trail.

### 2.5 Jepsen & Deterministic Simulation Testing (DST) Parity

Every Zone C `port` in Domain D02 has a deterministic in-memory twin executed on `UpqVm` with a seeded PRNG (`ChaCha8Rng`), discrete-event priority queue (`EventPQ`), and `GFTREC01` replay trace recording:

- `SimNet` + `SimDb`: Simulates asymmetric partitions, packet reorder/drop/duplication, crash-recovery with torn uncommitted state, and Wing-Gong linearizability checking (Jepsen-equivalent nemesis matrix).
- `SimAuthzGraph`: Simulates Zanzibar tuple propagation lag and verifies `ZedToken` prevents New Enemy violations.
- `SimEventBus` + `SimCdc`: Injects duplicate delivery, out-of-order lag, broker restarts, and mid-shred crashes to verify zero duplicate state mutations and zero zombie PII resurrection.
- `SimSearch` + `SimAnalytics`: Runs in-memory `tantivy::RamDirectory` + deterministic `ScaledI64` RRF and in-memory `duckdb` over `MemCasStream`, executing end-to-end search/OLAP/shred parity tests in under 5 ms with zero external infrastructure.
- `SimClock`: Advances a 13-month virtual civil calendar across spring-forward and fall-back DST boundaries in under 100 ms.

## 3. Stress-Test & Zero-Keyword Gap Closure

Each high-severity cloud failure mode below is closed using strictly the existing 21 keywords, Zone A/B/C isolation, and library-level `type`/`port` abstractions (`+0` keywords, `+0` Wall 2 SLOC).

### 3.1 Multi-Tenant IDOR Prevention

- **Threat**: An authenticated user of Tenant A guesses or replays an entity ID, cache key, search filter, or CAS blob hash belonging to Tenant B (Insecure Direct Object Reference).
- **Closure**:
  1. `AuthPort.issue_tenant_cap` is the sole constructor of `TenantCap`; Zone B cannot mint a `TenantCap` from an untrusted request parameter.
  2. Every data-access `port` (`SqlPort`, `CachePort`, `SearchPort`, `AnalyticsPort`, `OutboxPort`) takes `cap: TenantCap` as an explicit parameter, and `SqlQuery` rejects unparameterized raw string interpolation (`is_taint_clean(q)`).
  3. Zone A `authorize_principal` proves `tok.tenant_id == cap.tenant_id` (`reason_code = 2` on mismatch).
  4. Zone C enforces PostgreSQL `FORCE ROW LEVEL SECURITY` scoped to `cap.tenant_id`, unconditional `tenant_id` filter pushdown on Search/OLAP ASTs, and tenant-salted `CasKey` hashing.

### 3.2 Hot-Partition Backpressure & Noisy-Neighbor Isolation

- **Threat**: A single bursty tenant saturates ingress threads, Postgres connection pools, outbox relays, or search clusters, starving co-tenants.
- **Closure**:
  1. **Ingress Admission**: Per-tenant GCRA (`gcra_allow`) at the HTTP/gRPC edge sheds excess traffic with `429` + `Retry-After` before opening any `TxScope`.
  2. **Bulkhead Runtime Pools**: Physical thread isolation across `control_plane_rt` (health/metrics/drain), `ingress_io_rt` (`max_db_conns_per_tenant <= 0.25 * pool_size`, `statement_timeout = 5s`, `lock_timeout = 1s`), and `cpu_blocking_pool` (codec/FFI).
  3. **DRR Fair Claiming**: Outbox and workflow claimers use two-level Deficit Round-Robin scheduling capping any single tenant at `MAX_SINGLE_TENANT_WORKER_SHARE = 0.50` under contention while remaining work-conserving when idle.
  4. **Bounded Outbox & Two-Tier Circuit Breakers**: Hard admission caps (`5,000` pending per tenant-endpoint; `50,000` global) shed new ingress at `503` before WAL bloat. Global Endpoint Breakers trip only on transport failures, `5xx`, or firewall panics; Tenant-Endpoint Breakers trip on `401`/`403`/`429`; client `400`/`404`/`422` errors never trip breakers. `HalfOpen` probes (`max 3`) admit only `IdempotentE2` or read-only reconcile requests, never `OpaqueNonIdempotentE2`.
  5. **Cooperative Loop Fuel**: Zone B loops enforce bounded slice fuel (`100,000` ticks / `50 ms`) via `within` budgets so no tenant can starve the cooperative scheduler.

### 3.3 Poison-Pill Dead-Letter Isolation

- **Threat**: A malformed, schema-incompatible, or persistently failing event blocks a Kafka/NATS partition or causes infinite retry loops across consumers.
- **Closure**:
  1. **Ingress `SchemaGate`**: Every polled `EventEnvelope` is checked via `validate_delivery(ev, cursor, max_payload_bytes)` before opening `TxScope`. Invalid envelopes (`error_code = 1`) route directly to `EventsPort.dead_letter` without advancing or stalling unrelated keys.
  2. **Bounded Retry Exhaustion**: `OutboxRecord` tracks `attempt_count` against `max_attempts` and `MAX_OUTBOX_AGE_SECS = 21_600`. `fail_or_dead_letter` deterministically moves exhausted records to `DeadLettered(3)` (`e2_dlq`, capped at `10,000` rows/tenant) while advancing the healthy queue.
  3. **Controlled Recovery**: Operators inspect and drain `e2_dlq` via rate-limited replay (`gift dlq replay --endpoint <id> --rate-limit <rps>`) rather than re-injecting an unthrottled storm.

### 3.4 Zero-Downtime N-1 / N+1 Schema Evolution & Rolling Upgrades

- **Threat**: During rolling deploys, N-1 and N+1 instances concurrently read/write shared Postgres tables, `GFCBOR1` event envelopes, `GSP2` `PersistedCPS` checkpoints, and search/OLAP indexes.
- **Closure**:
  1. **Permanent Wire Tags & Tombstones**: Every persisted/wire record uses explicit `#N` tags (`#1`, `#2`, ...), and retired fields/variants MUST leave permanent `#k: _` tombstones so tag numbers are never reused.
  2. **Additive Expand-Contract Compatibility**: New fields carry explicit defaults or `T?` optionality; `GFCBOR1` decoders ignore unknown higher tags on N-1 readers and supply defaults on N+1 readers. Wire compatibility is recorded in `GFI1` `SCHEMA_WIRE_MANIFEST` and checked in CI before rollout.
  3. **Versioned `PersistedCPS` & Blue/Green Index Swaps**: `GSP2` frames embed `schema_fp`; N+1 workers run pure Zone A lens upgrades when resuming N-1 checkpoints. Search and OLAP schemas use `schema_fp`-keyed blue/green alias swaps fed by dual-lane CDC backfills.
  4. **Deploy-Safe Drain**: `ShutdownAborted` outcomes during `SIGTERM` drain are excluded from circuit-breaker failure counters, preventing rolling upgrades from triggering false fleet-wide breaker trips.

### 3.5 Modular Triad Boundaries with Zero New Keywords

The `std.search`, `std.analytics`, and `std.cdc` triad requires zero parser, lexer, IR, or Wall 2 modifications:
- **Types & Wire Tags**: Declared with `type` + `#N` wire tags + `by Eq, Codec`.
- **Taint & Staleness Wrappers**: Ordinary sealed generic records (`StaleView<T>`, `Untrusted<T>`) whose constructors are module-private (`_`-prefixed) so only `std.search`/`std.analytics`/`std.cdc` can construct them.
- **External Engines**: Declared with `port` (`SearchPort`, `AnalyticsPort`, `CdcPort`) and wired to Zone C adapters via effect clauses (`by SearchPort, CdcPort`).
- **Invariants & Budgets**: Expressed with `always`, `keep`, `never`, and `within` (e.g., `within QueryBudget(500)`).

## 4. Canonical Idiomatic Gift v1.0 Code Blueprint

The blueprint below demonstrates a complete, syntactically valid Gift Core v1.0 multi-tenant SaaS pipeline combining Zone A pure policy/RRF/fence kernels, Zone B orchestration (`by AuthPort, RateLimitPort, TxPort, OutboxPort, SearchPort, CdcPort`), and Zone C `port` boundaries for the `std.search`, `std.analytics`, and `std.cdc` triad. It uses strictly the frozen 21-word grammar (zero `@`, zero `;`, zero `/* */`, zero `if`, zero `let`, zero `async`/`await`).

```gift
//! Domain D02 Reference Blueprint: Multi-Tenant SaaS Order, Hybrid Search & GDPR CDC.
bind std.auth.{AuthToken, TenantCap, AuthVerdict, AuthPort, authorize_principal}
bind std.outbox.{OutboxRecord, OutboxFence, OutboxPort, claim_record}
bind std.ratelimit.{GcraState, RateLimitPort, gcra_allow, gcra_advance}
bind std.tx.{TxScope, TxOutcome, TxPort, record_write, commit_scope}
bind std.outcome4.{Outcome4, outcome_ok, outcome_fail, outcome_halt}

/// Sealed staleness and untrusted boundary wrappers (Zone B/C isolation).
type Untrusted<T> {
  #1 _inner: T
  #2 _source_tag: I64
} by Eq, Codec

type StaleView<T> {
  #1 _value: T
  #2 _watermark_lsn: I64
} by Eq, Codec

/// Search, Analytics, and CDC domain records (additive triad, +0 keywords).
type SearchQuery {
  #1 tenant_id: I64
  #2 query_hash: I64
  #3 top_k: I64
  #4 min_lsn: I64
  #5: _
} by Eq, Codec

type RankedHit {
  #1 doc_id: I64
  #2 bm25_rank: I64
  #3 vec_rank: I64
  #4 rrf_score: I64
} by Eq, Codec

type AnalyticsQuery {
  #1 tenant_id: I64
  #2 plan_hash: I64
  #3 max_rows: I64
  #4 snapshot_lsn: I64
} by Eq, Codec

type CasStreamRef {
  #1 tenant_id: I64
  #2 blob_hash: I64
  #3 byte_len: I64
} by Eq, Codec

/// CdcOp tags: 1 = Upsert, 2 = Delete, 3 = ShredSubject (GFENV1 GDPR tombstone).
type CdcRecord {
  #1 tenant_id: I64
  #2 schema_fp: I64
  #3 lsn: I64
  #4 op: I64
  #5 subject_id: I64
  #6 pii_envelope_ref: I64
} by Eq, Codec

type ShredFence {
  #1 tenant_id: I64
  #2 subject_id: I64
  #3 shred_lsn: I64
} by Eq, Codec

/// Zone C capability-gated triad ports (wheel-first adapters behind Panic Firewall).
port SearchPort {
  fn hybrid_search(cap: TenantCap, q: SearchQuery) -> StaleView<Untrusted<RankedHit>>
  fn wait_watermark(cap: TenantCap, tx_lsn: I64, deadline_ms: I64) -> Bool
}

port AnalyticsPort {
  fn export_parquet(cap: TenantCap, q: AnalyticsQuery) -> StaleView<CasStreamRef>
}

port CdcPort {
  fn emit_tombstone(cap: TenantCap, rec: CdcRecord) -> Bool
  fn record_shred_fence(cap: TenantCap, fence: ShredFence) -> Bool
}

/// Zone A: Deterministic ScaledI64 Reciprocal Rank Fusion (k = 60, scale = 1_000_000_000).
fn fuse_rrf_score(bm25_rank: I64, vec_rank: I64, w_bm25: I64, w_vec: I64) -> I64 {
  always pos_bm25_rank: bm25_rank > 0
  always pos_vec_rank: vec_rank > 0
  always non_neg_w_bm25: w_bm25 >= 0
  always non_neg_w_vec: w_vec >= 0
  never zero_rank: bm25_rank == 0
  bind k = 60
  bind scale = 1000000000
  bind bm25_term = (w_bm25 * scale) / (k + bm25_rank)
  bind vec_term = (w_vec * scale) / (k + vec_rank)
  bind score = bm25_term + vec_term
  keep non_neg_score: score >= 0
  score
}

/// Zone A: Anti-resurrection GDPR fence — drops delayed CDC events older than `shred_lsn`.
fn should_apply_cdc(rec: CdcRecord, fence: ShredFence) -> Bool {
  always same_tenant: rec.tenant_id == fence.tenant_id
  always same_subject: rec.subject_id == fence.subject_id
  always pos_lsn: rec.lsn > 0
  always non_neg_shred: fence.shred_lsn >= 0
  when rec.op == 3 {
    true
  } else {
    rec.lsn >= fence.shred_lsn
  }
}

/// Zone B: Authorized, rate-limited, transactional order dispatch with Outbox R1/R3 fence.
fn admit_and_enqueue_order(
  tok: AuthToken,
  cap: TenantCap,
  gcra: GcraState,
  rec: OutboxRecord,
  fence: OutboxFence,
  now_ms: I64,
  tx_port: TxPort,
  outbox_port: OutboxPort
) -> Outcome4<TxOutcome, I64> by TxPort, OutboxPort {
  bind zero_out = TxOutcome { tx_id: 0, final_state: 2, writes_applied: 0 }
  bind verdict = authorize_principal(tok, cap, now_ms)
  when !verdict.granted {
    outcome_fail(zero_out, verdict.reason_code, 403)
  } else when !gcra_allow(gcra, now_ms) {
    outcome_fail(zero_out, 429, 429)
  } else {
    bind _next_gcra = gcra_advance(gcra, now_ms)
    bind tx0 = tx_port.begin_tx(3, now_ms + 5000)
    bind claimed = claim_record(rec, fence)
    bind ok_enq = outbox_port.enqueue(claimed)
    when ok_enq {
      bind tx1 = record_write(tx0, now_ms)
      bind committed = commit_scope(tx1, now_ms)
      outcome_ok(committed, 0)
    } else {
      outcome_halt(zero_out, 500, 500)
    }
  }
}

/// Zone B: Tenant-scoped GDPR subject erasure propagating GFENV1 tombstone + LSN fence.
fn shred_tenant_subject(
  tok: AuthToken,
  cap: TenantCap,
  subject_id: I64,
  shred_lsn: I64,
  schema_fp: I64,
  now_ms: I64,
  cdc: CdcPort
) -> Outcome4<Bool, I64> by CdcPort {
  always pos_subject: subject_id > 0
  always pos_lsn: shred_lsn > 0
  bind verdict = authorize_principal(tok, cap, now_ms)
  when !verdict.granted {
    outcome_fail(false, verdict.reason_code, 403)
  } else {
    bind tombstone = CdcRecord {
      tenant_id: cap.tenant_id,
      schema_fp: schema_fp,
      lsn: shred_lsn,
      op: 3,
      subject_id: subject_id,
      pii_envelope_ref: 0
    }
    bind fence = ShredFence {
      tenant_id: cap.tenant_id,
      subject_id: subject_id,
      shred_lsn: shred_lsn
    }
    bind emitted = cdc.emit_tombstone(cap, tombstone)
    bind fenced = cdc.record_shred_fence(cap, fence)
    when emitted && fenced {
      outcome_ok(true, 0)
    } else {
      outcome_halt(false, 503, 503)
    }
  }
}
```

## 5. Verification & DST Proof-Tier Table

Gift maintains strict proof-tier honesty across abstract formal models (**L1 / T1**), independent artifact and static compiler checks (**L2 / T0**), deterministic simulation testing (**Tier 2 DST**), and planned certified compilation (**L3 / T3**, explicitly not claimed today).

| Property / Subsystem | L1 / T1 (Abstract Lean 4 Model) | L2 / T0 (Static Checks & Wall 2 TCB) | Tier 2 DST (Jepsen / `UpqVm` Parity) | L3 / T3 (Certified Refinement) |
| :--- | :--- | :--- | :--- | :--- |
| **Zone A Policy, Rate-Limit, Cron & RRF Math** | Modeled in `Gift61` / `Gift62` (refinement & overflow soundness, `0 sorry`) | `giftc verify` contract checking + Wall 2 Gate 1 `GFC3-v1` commitment (`gift-verifier`); full VC lowering tracked in `OPEN_GAPS.md` | Property & fuzz suites over `UpqVm` (`--verify-diff`) | Planned (mechanical Rust-to-Lean extraction not yet claimed) |
| **3-Zone Isolation & Taint (`Untrusted<T>`, `StaleView<T>`, `StaleCache<T>`)** | Modeled in `Gift20_ZoneCFfiPanicFirewall.lean` & `Gift21_AiAgentUntrustedPolicyGate.lean` | Static zone boundary & sealed-constructor enforcement (`E-ZONE-BOUNDARY`, `E-AUTH-MISSING-TENANT-CAP`) | Negative compile-fail & firewall panic-injection tests | Planned |
| **CALM 3-Tier Monotonicity & Structured Cancellation** | Modeled in `Gift06_DistributedCalmMpstLocks.lean` & `Gift17_StructuredConcurrencyCancelDst.lean` | Effect-row & `Outcome4` semilattice typechecking; `E-CAP-NOT-PERSISTED` across `PersistedCPS` yields | `SimNet` + `SimDb` nemesis suite (partitions, kills, Wing-Gong linearizability) | Planned |
| **Outbox/Inbox (`R1`–`R8`) & `DISPATCHING` Fence** | `Gift42_CapTheoremAndBft3fPlus1Law5.lean` & `Gift62` recovery simulation | Static `E2` classification + `GFCBOR1` wire-constant T0 byte parity | `SimEventBus` duplicate/reorder/crash-mid-dispatch + `GFTREC01` replay | Planned |
| **GDPR Crypto-Shredding & Anti-Resurrection Fence** | Noninterference modeled in `Gift07_SecurityIfcTiniConstantTime.lean` | Compile-time `E-CDC-PII-UNSHREDDABLE` + `E-SEC-PC-PERSIST` | `SimCdc` + `SimSearch` + `SimAnalytics` mid-shred crash & delayed-event replay (`< 5 ms`) | Planned |
| **Civil Cron DST Safety** | Bounded recurrence & monotonicity predicates | Static `E-CRON-UTC-RECURRENCE` ban + pinned `TzDb` digest | `SimClock` 13-month virtual calendar across spring/fall DST (`< 100 ms`) | Planned |

## 6. Honest Residual Risk Boundary (CAP, FLP, Two Generals & Oracle Drift)

No programming language, type system, or formal proof can abolish physical or mathematical impossibility laws (`Law 3` and `Law 5`, `HB-02` and `HB-07`). Gift makes these boundaries explicit and fail-closed rather than papering over them:

1. **CAP Theorem Under Asynchronous Partitions (`Law 5`, `HB-07`)**: During a network partition, a Tier 2 non-monotonic operation (`TxScope` debit, `OutboxFence` claim, or Zanzibar write) MUST choose between availability and linearizability. Gift defaults to **CP (fail-closed consistency)** for Tier 2 operations and surfaces partition-induced unavailability explicitly as `Outcome4.FAIL` or `Outcome4.CANCEL`, while allowing explicitly typed Tier 0/1 reads (`StaleView<Untrusted<T>>`, `StaleCache<T>`) to remain available with bounded staleness.
2. **FLP Impossibility**: In an asynchronous network with even one unannounced crash failure, no deterministic consensus protocol guarantees termination. Gift bounds waiting via explicit `within` / `deadline_ms` budgets and transitions stalled operations to `Outcome4.CANCEL` or `Outcome4.FAIL` rather than hanging indefinitely.
3. **Two Generals Problem (`OpaqueNonIdempotentE2`)**: When a worker crashes after transmitting a non-idempotent external HTTP/gRPC request and before receiving the response, it is physically impossible to know whether the remote side executed it. Gift refuses to guess or silently retry: `R7` freezes the workflow in `AMBIGUOUS_HALT` (`Outcome4.HALT`), bounds blast radius via pre-dispatch circuit breakers, and requires fenced operator or `R8` reconciliation resolution.
4. **Oracle Drift & Zone C Adapter Fidelity (`Law 3`, `HB-02`)**: External engines (`PostgreSQL`, `SpiceDB`, `Tantivy`, `DuckDB`, `ClickHouse`, `Kafka`, third-party payment or identity APIs) execute outside Gift's Wall 2 TCB and carry `Trust` evidence. Schema drift, subtle engine bugs, or external policy changes cannot be prevented by Zone A proofs alone; they are mitigated operationally through `Untrusted<T>` ingress validation, `gift_host_firewall` panic containment, `std.reconcile` three-way ledgers, and continuous `GFTREC01` shadow-replay testing.
5. **Wall-Clock Skew & Timezone Database Updates**: Physical host clocks drift and governments modify DST rules. Gift bans ambient wall clocks in Zone A, pins IANA `TzDb` versions explicitly, and requires monotonic clock guards (`always monotonic_clock`) in rate-limit and TTL kernels; however, physical NTP step-backs at the OS layer remain an external operational risk surfaced as typed clock-fault errors rather than silent corruption.

## Cross-References and Architectural Anchors

- **Domain Architecture Atlas (`D01`–`D10`)**: [Domain Architecture Atlas](README.md)
- **Zero-Keyword Ten-Domain Closure Contract**: [RFC-004: World Industry Ten-Domain Closure](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **MECE Concept Boundary Constitution**: [RFC-005: MECE Concept Boundary Constitution](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Ten-Domain Visual Architecture Diagram**: [G29: World Ten-Industry Domains](../diagrams/mmd/G29_world_ten_industry_domains.mmd)
- **Normative Core & Verification Boundaries**: [Clean Spec v1.0](../../spec/README.md) · [Trust Boundary](../../TRUST_BOUNDARY.md) · [Open Gaps](../../OPEN_GAPS.md)
