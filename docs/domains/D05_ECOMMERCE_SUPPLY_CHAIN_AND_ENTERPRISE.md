> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md)

# Domain D05: E-Commerce, Supply Chain, Logistics, Travel/Booking, ERP & Bitemporal Enterprise

> **Normative Domain Architecture Specification** — Defines the mutually exclusive, collectively exhaustive (MECE) sub-domain decomposition, 3-Zone Gift Core v1.0 primitive mapping, zero-keyword formal stress-tests, idiomatic code blueprint, verification matrix, and honest residual risk boundaries for enterprise commerce, fulfillment, travel reservation, and bitemporal ERP systems. Reconciled against [Clean Spec v1.0](../../spec/README.md), [Architecture](../../ARCHITECTURE.md), [Trust Boundary](../../TRUST_BOUNDARY.md), [Standard Library Manifest](../../std/MANIFEST.json), and the [Verification & Proof Matrix](../concepts/VERIFICATION_AND_PROOF_MATRIX.md).

## 1. Domain Scope & MECE Sub-Domains

Enterprise commerce, logistics, travel booking, and ERP workloads share a unified structural challenge: they bind scarce physical or contractual capacity (warehouse SKUs, airline seats, hotel room-nights, freight volume) to exact monetary settlement and legal-accounting history across unreliable networks and shifting civil calendars. To eliminate overlap and blind spots, Domain D05 partitions into six MECE sub-domains:

| Sub-Domain | Core Responsibility | Canonical State & Conservation Laws | Primary Failure Modes Mitigated |
| :--- | :--- | :--- | :--- |
| **D05.1 Inventory, Seat & Quota Reservation** | Scarcity control for SKUs, airline/rail seats, hotel room-nights, and API/partner quotas under flash-sale concurrency with bounded TTL holds. | `available + held + committed == total_stock`; linear exact-once `HoldLease<Q>`; CALM shard sum `sum(escrow_i) + central == available`. | Overbooking, leaked zombie holds, double-commit, negative stock, cross-region split-brain oversell. |
| **D05.2 Bitemporal Enterprise Data** | Dual-axis historical truth (`valid_time` × `transaction_time`) for retroactive tax rates, payroll adjustments, contract pricing, billing restatements, and regulatory audit. | Append-only `tx_time` monotonicity; non-overlapping half-open `[valid_from, valid_to)` partition per entity at any `tx_at`; lossless correction lineage. | Destructive overwrites of audited history, retroactive restatement corruption, point-in-time query ambiguity. |
| **D05.3 Order-to-Cash & Multi-Warehouse Fulfillment Sagas** | End-to-end order lifecycle from checkout and payment authorization through split-shipment warehouse allocation, carrier tender, delivery confirmation, returns, and ledger settlement. | Durable `PersistedCPS` state transitions; monotonic `OutboxFence` dispatch; `Outcome4` recovery semilattice; 3-way book/gateway/bank or WMS/carrier reconciliation. | Double-charging, orphaned shipments after partial failure, stale worker duplicate dispatch, unclosed financial suspense. |
| **D05.4 Geo-Spatial Indexing & Logistics Routing** | Coordinate representation, spatial cell indexing (H3/S2), geofence entry/exit verification, warehouse-to-destination distance/ETA kinematics, and fleet capacity bounds. | Fixed-point WGS84 micro/nano-degrees; `U64` H3/S2 cell keys; `std.unit` SI `Z^7` dimensional algebra (`m`, `s`, `m*s^-1`, `kg`). | Unit-mismatch routing faults (km vs miles, lb vs kg), floating-point NaN/drift in geofence checks, illegal SLA promises. |
| **D05.5 Pricing, Tax & Promotion Rule Engines** | Deterministic calculation of unit prices, tiered discounts, coupon/promotion stacking, multi-jurisdiction VAT/GST/sales tax, and landed-cost duties. | Exact `std.decimal` fixed-scale `Decimal<S<=18>` arithmetic; explicit rounding (`HalfEven`/`Floor`/`Trunc`); `0 <= final_price <= base_price`; bounded $O(N)$ stratified evaluation. | Binary float penny drift, combinatorial $O(N!)$ coupon-stacking exploits, negative checkout totals, non-deterministic tax rounding. |
| **D05.6 Global i18n, l10n & CLDR** | Locale-aware string collation (UCA), non-Gregorian civil calendar projection, pluralization, address formatting, and ISO-4217 multi-currency display. | Strict separation of canonical Zone A keys/minor-units from Zone C ICU4X/CLDR presentation views; pinned `cldr_version` and `tzdb_epoch`. | Locale-dependent hash/sort divergence breaking consensus, currency scale confusion (JPY 0-decimal vs KWD 3-decimal vs USD 2-decimal), UTF-8 slicing corruption. |

## 2. Exact Mapping to Gift Core Primitives

All six sub-domains compile onto Gift's frozen **21-keyword** LL(1) surface (`17` global, `2` contextual, `2` loop-only) with **zero new global keywords** and **zero Wall 2 TCB bloat** (`+0` SLOC across `gift-tcb-core`, `gift-verdict-mux`, `gift-verifier`, and the 12 `tcb/gift-mk-*` microkernels). Complexity is partitioned strictly along Gift's unidirectional 3-Zone isolation lattice (`Zone C -> Zone B -> Zone A`):

| Layer / Zone | Gift Primitives & `std.*` Modules | Domain D05 Responsibilities | Hard Isolation & Budget Rules |
| :--- | :--- | :--- | :--- |
| **Zone A** (`core_m0` pure total kernels) | `type` with `#N` wire tags, `unit`, `fn`, `always` / `keep` / `never`, `within GasBudget(N)`, linear `q = 1` values, `std.decimal`, `std.unit`, `std.bounded`, `std.outcome4`, `std.str`, `std.cbor`, `std.hash` | `HoldLease<Q>` reservation transitions; `Bitemporal<T>` interval algebra and retroactive split math; stratified pricing/tax/promotion evaluation; WGS84 fixed-point bounding-box and SI `Quantity` ETA/weight checks; 4-class reconciliation break classification. | Total termination (well-founded rank, bounded `for` over `BoundedVec`), `never: CowClone` default, zero ambient clocks, zero `port` calls, zero raw floats, `--strict` fail-closed `Proven` evidence. |
| **Zone B** (`dist_m2` managed workflows) | `PersistedCPS` (requires `Persisted(T) => Codec(T) && Send(T)`), `std.cron`, `std.outbox`, `std.tx`, `std.reconcile`, `std.time`, `std.tz`, `std.events`, `std.observe`, `std.auth`, `std.map`, `std.vec`, CALM escrow counters | Order-to-Cash and multi-warehouse fulfillment sagas; TTL hold expiration sweepers driven by `std.cron` and monotonic `Instant`; transactional inbox/outbox dispatch with `OutboxFence`; serializable `TxScope` persistence; 3-way ledger/WMS reconciliation sagas; CALM local-escrow decrement and quorum rebalance; civil-time to UTC resolution via pinned `std.tz`. | Explicit effect rows (`by Eff`), `within` finite deadlines, `Outcome4` recovery (`Fail` retryable; `Cancel`/`Halt` never auto-retried), no ambient wall clock in deadlines (`E-TIME-WALL-IN-DEADLINE`), `Persisted` capability checked across every CPS yield (`E-CAP-NOT-PERSISTED`). |
| **Zone C** (`app_host` external & FFI ports) | `port` interfaces, `Untrusted<T>` ingress wrappers, `Secret<T>` sanitization, `std.http`, `std.sql`, `std.fs`, `std.csv`, `std.json`, `std.tls` | External ERP (SAP/NetSuite/Oracle), WMS, carrier EDI/AS2, airline GDS/NDC, payment gateway, tax-rate feed, H3/S2 spatial index/VRP solver, and ICU4X/CLDR formatting adapters. | All inbound data enters as `Untrusted<T>` and must pass schema and domain policy validation before crossing into Zone B/A; `Secret<T>` credentials never cross `GFABI1` or `std.observe`; evidence is strictly `Trust`. |

### Zero-Keyword & Zero-Wall-2-Bloat Compliance

Every enterprise abstraction in Domain D05 is constructed algebraically from existing Gift v1.0 primitives rather than language-level special cases:

1. **Temporal and Bitemporal Queries**: Implemented as pure Zone A record types (`Bitemporal<T>`, `CivilBoundary`) with `#N` wire tags and `always`/`keep`/`never` interval invariants. No `temporal`, `as_of`, or `valid_time` keywords are introduced.
2. **TTL Leases and Linear Holds**: Implemented using MVS-2A linear multiplicity (`q = 1`) for `HoldLease` tokens paired with Zone B `std.cron` expiration schedules and monotonic `OutboxFence` epochs. No `lease` or `expire` keywords are introduced.
3. **Sagas and Compensation**: Implemented using `PersistedCPS` state machines, `std.tx.TxScope`, `std.outbox.OutboxRecord`, and `std.reconcile.SagaStep`. No `saga`, `compensate`, or `async`/`await` keywords are introduced.
4. **Wall 2 TCB Neutrality**: All D05 obligations lower to linear integer arithmetic (`QF_LIA`), octagon refinements, SI exponent vectors (`Z^7`), and linear ownership checks already verified by existing Wall 2 gates (`gift-tcb-core`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-epoch-lens`). Zero domain-specific rules are added to Wall 2.

## 3. Stress-Test & Zero-Keyword Gap Closure

Four adversarial stress-tests validate that the hardest edge cases in e-commerce, supply chain, travel, and bitemporal ERP close cleanly within Gift's 21-keyword surface and decidable Zone A verification boundary.

### 3.1 `Bitemporal<T>` Record Algebra

Enterprise tax, payroll, insurance, and billing engines cannot mutate historical records in place: regulators require reproducing both what the system believed on a past filing date (`as_of(valid_at, tx_at)`) and what the corrected truth is today (`as_of(valid_at, now_tx)`).

**Canonical Half-Open Representation**:
Every bitemporal fact wraps a `Codec + Eq` payload `T` with two half-open integer intervals `[valid_from, valid_to)` and `[tx_from, tx_to)` plus an immutable `entity_id` and `superseding_tx_id`:

- **Interval Well-Formedness**: `valid_from < valid_to` and `tx_from < tx_to`, with open-ended intervals encoded by a sentinel `open_end = 9223372036854775807` (`I64` max) rather than nullable bounds, keeping all interval predicates inside linear integer arithmetic (`QF_LIA`).
- **Transaction-Time Append-Only Monotonicity**: A committed record's `valid_from`, `valid_to`, `tx_from`, and `payload` are strictly immutable. The sole permitted state transition on an existing record is closing its transaction window (`tx_to: open_end -> now_tx`) while atomically inserting replacement records with `tx_from == now_tx` inside a single `std.tx.TxScope`.
- **Point-in-Time Deterministic Lookup (`as_of`)**: For any `(valid_at, tx_at)`, a record matches iff `valid_from <= valid_at && valid_at < valid_to && tx_from <= tx_at && tx_at < tx_to`. Uniqueness is enforced by the non-overlap invariant: for any fixed `entity_id` and `tx_at`, active valid-time intervals are pairwise disjoint (`r1.valid_to <= r2.valid_from || r2.valid_to <= r1.valid_from`).
- **Retroactive Correction Algebra (3-Way Interval Split)**: Applying a retroactive correction `[corr_from, corr_to)` with new payload `P_new` at transaction instant `now_tx` against an active record `R` (`R.tx_to == open_end`) overlapping `[corr_from, corr_to)` closes `R` (`R.tx_to = now_tx`) and emits up to three new records at `tx_from = now_tx, tx_to = open_end`:
  1. **Left Prefix** (if `R.valid_from < corr_from`): `[R.valid_from, corr_from)` carrying `R.payload`.
  2. **Corrected Core**: `[max(R.valid_from, corr_from), min(R.valid_to, corr_to))` carrying `P_new`.
  3. **Right Suffix** (if `corr_to < R.valid_to`): `[corr_to, R.valid_to)` carrying `R.payload`.
- **Retroactive Financial Restatement Delta**: Because the old and new payloads coexist at `tx_at = now_tx - 1` vs `tx_at = now_tx`, payroll or tax restatement journals compute exact compensating delta postings (`delta = new_amount - old_amount`) deterministically without mutating closed accounting periods.

### 3.2 `HoldLease<Q>` Conservation & CALM Escrow Counters

High-contention reservation systems (concert ticketing, airline seat maps, flash-sale inventory) fail in two classic ways: overbooking under concurrency, or leaking stock permanently when a client abandons checkout after reserving a hold.

**Zone A Linear Conservation Algebra**:
An `InventoryBucket` tracks `#1 available: I64`, `#2 held: I64`, `#3 committed: I64`, and `#4 total_stock: I64` under the invariant:

```text
available >= 0 && held >= 0 && committed >= 0 && available + held + committed == total_stock
```

Every reservation mints a linear (`q = 1`) `HoldLease` value carrying `lease_id`, `sku_id`, `qty > 0`, `expires_at_secs`, and `fence_epoch`. MVS-2A linear multiplicity guarantees that a `HoldLease` cannot be silently dropped (`E-MEM-LINEAR-EARLY-EXIT`), duplicated, or consumed along two branches (`E-MEM-LINEAR-SPLIT-STATE`). Every execution path must discharge the lease through exactly one of three total Zone A transitions:

1. **`commit_hold(bucket, lease, now_secs)`**: Requires `now_secs < lease.expires_at_secs` and `bucket.held >= lease.qty`; transitions `held -= qty`, `committed += qty`; preserves `available + held + committed == total_stock`.
2. **`release_hold(bucket, lease)`**: Customer cancellation; transitions `held -= qty`, `available += qty`; preserves conservation.
3. **`expire_hold(bucket, lease, now_secs)`**: Requires `now_secs >= lease.expires_at_secs`; invoked by a Zone B `std.cron` sweeper or lazy read-repair; transitions `held -= qty`, `available += qty`; preserves conservation.

**Multi-Region CALM Escrow Sharding (Zero Overbooking Under Partition)**:
Global synchronous consensus on every "Add to Cart" request fails latency SLAs and halts under WAN partitions. Because bounded decrement within a pre-allocated local sub-quota is monotone with respect to a local zero floor, Gift applies **CALM escrow counters** across regional fulfillment shards:

- Central inventory partitions `available` into disjoint regional escrows plus an unallocated central reserve: `sum(escrow_i) + central_reserve == available`, with `escrow_i >= 0`.
- A regional node serves `reserve_hold` locally without cross-region coordination whenever `qty <= escrow_i` (CALM coordination-free path).
- When `qty > escrow_i`, the node escalates to a Zone B `PersistedCPS` quorum rebalance against `central_reserve` (or borrows from peer shards via fenced `OutboxRecord` transfers).
- Under a network partition, a shard can never oversell `escrow_i`: total global holds plus commits remain strictly `<= total_stock` (CP safety), trading only temporary false-negative stockouts on a partitioned shard once its local escrow hits zero.

### 3.3 Deterministic Promotion Stacking Without Combinatorial Explosion

Unrestricted e-commerce promotion engines often permit arbitrary subsets of $N$ coupons and rules to be applied in any order. Searching for the "best" permutation is $O(N!)$, causing CPU denial-of-service, non-deterministic checkout totals, and unintended negative prices when percentage and fixed discounts interact unpredictably.

**Stratified Algebraic Closure (`O(N)` Total Evaluation)**:
Gift eliminates combinatorial explosion in Zone A without adding rule-engine keywords by compiling promotions into a fixed 4-stratum pipeline over `BoundedVec<PromoRule, MAX_PROMOS>` guarded by `within GasBudget(N)`:

1. **Canonical Precedence Strata (Fixed Evaluation Order)**:
   - `Stratum 0`: Line-item markdowns (fixed minor-unit off or basis-point percentage off unit price).
   - `Stratum 1`: Order-subtotal threshold promotions (e.g., spend >= 100.00, save 15%).
   - `Stratum 2`: Shipping and fulfillment fee discounts.
   - `Stratum 3`: Tax-post-discount calculation (jurisdiction-specific tax base determined deterministically after Strata 0–2) and loyalty/tender vouchers.
2. **Intra-Stratum Conflict Resolution (`StackMode`)**:
   - Every `PromoRule` carries `#1 rule_id: I64`, `#2 stratum: I64`, `#3 stack_mode: I64` (`0 = ExclusiveBest`, `1 = AdditiveBounded`), `#4 priority: I64`, `#5 discount_bps: I64` (`0..=10000`), and `#6 discount_minor: I64` (`>= 0`).
   - Within each stratum, rules are evaluated in canonical total order `(priority, rule_id)`.
   - `ExclusiveBest` rules compete by taking `max(discount_minor)` in a single linear pass—never permuting pairs.
   - `AdditiveBounded` rules sum deterministically up to an explicit `stratum_cap_minor` (and `max_total_bps <= 10000`).
3. **Exact Rounding & Non-Negativity Invariants**:
   - Percentage discounts compute `(eligible_minor * discount_bps) / 10000` using integer minor units (or `std.decimal.Decimal` with explicit `HalfEven`/`Floor` rounding), eliminating float drift.
   - Every stratum transition enforces `keep non_neg_total: next_total >= 0` and `keep monotone_discount: next_total <= prev_total`.

### 3.4 Civil-Time vs UTC Bitemporal Boundaries

Enterprise ERP and travel systems frequently conflate *physical instants* (when a database transaction committed) with *civil calendar boundaries* (when a hotel stay starts, a tax rate takes effect, or a labor shift ends in a local jurisdiction). Flattening civil dates to UTC at ingestion breaks across Daylight Saving Time (DST) transitions and legislative timezone changes (e.g., a country cancelling DST after future hotel bookings or tax schedules were already persisted).

**Strict Dual-Clock Representation (Zero New Keywords)**:
Gift enforces a clean separation using `std.time` (`Timestamp`, `CivilDate`) and `std.tz` (`TzOffset`, `TzDatabasePort`):

- **`transaction_time` is ALWAYS UTC**: Every `tx_from` / `tx_to` uses monotonic UTC Unix seconds (`std.time.Timestamp`) fenced by database LSN/epoch. Transaction time never depends on local timezones or DST.
- **`valid_time` Distinguishes Instant vs. Civil Boundary**:
  - Instant-anchored facts (e.g., flash-sale TTL holds, FX spot quotes, carrier GPS pings) store UTC `unix_secs`.
  - Civil-anchored facts (e.g., "effective 2026-04-01 00:00:00 local tax year", "hotel check-in 2026-11-01 15:00 local") store a `CivilBoundary` record containing `CivilDate`, `local_sec_of_day` (`0..=86399`), `zone_id`, pinned `tzdb_epoch`, and an explicit `DstPolicy` (`0 = RejectAmbiguous`, `1 = FirstOffset`, `2 = SecondOffset`, `3 = ShiftForwardOnGap`).
- **Deterministic DST & Legislative Drift Closure**:
  - Zone B resolves `CivilBoundary` to a UTC instant strictly through `TzDatabasePort.resolve_offset(zone_id, ...)` pinned to `tzdb_epoch`, validating the offset with `std.tz.tz_offset_new` (`[-43200, +50400]`) and `std.tz.tz_local_to_utc` (`keep roundtrip_ok: utc + off.offset_secs == local_secs`).
  - During a spring-forward gap (e.g., `02:30` does not exist) or fall-back fold (e.g., `01:30` occurs twice), `DstPolicy` forces an explicit deterministic resolution rather than silent host-OS libc behavior.
  - When a new `tzdb_epoch` ships (legislative timezone change), historical `Bitemporal<T>` records keep their original `tzdb_epoch` intact for audit reproducibility, while a Zone B `std.cron` migration job re-projects future civil boundaries and appends new `tx_from = now_tx` versions.

## 4. Canonical Idiomatic Gift v1.0 Code Blueprint

The following blueprint adheres strictly to Gift Core v1.0 (`21` frozen keywords, `#N` wire tags, `always`/`keep`/`never`, `within`, `by`, zero `@`/`;`/`/* */`/`let`/`if`/`async`). It demonstrates Zone A conservation, bitemporal interval splitting, stratified promotion stacking, SI dimensional delivery SLA validation, and Zone B durable saga orchestration over Zone C ports.

```gift
//! Domain D05 Reference Blueprint: Inventory Hold Conservation, Bitemporal Tax Ledger,
//! Stratified Promotion Engine, SI Delivery SLA Check, and Durable Fulfillment Saga.
bind std.decimal.{Decimal}
bind std.outcome4.{Outcome4}
bind std.time.{CivilDate, Timestamp}
bind std.tz.{TzOffset, tz_local_to_utc}
bind std.unit.{Quantity, SiDim, dim_meter, dim_second, dim_div}
bind std.outbox.{OutboxFence, OutboxPort, OutboxRecord, claim_record}
bind std.cron.{CronPort}
bind std.reconcile.{LedgerTriplet, ReconcilePort, evaluate_triplet}

// ============================================================================
// ZONE A: Pure Total Domain Kernels (Proven Evidence, Zero Ambient I/O)
// ============================================================================

/// Open-ended sentinel for half-open bitemporal intervals [from, to).
bind open_end: I64 = 9223372036854775807

/// Conserved inventory bucket for a single SKU or seat class.
type InventoryBucket {
  #1 sku_id: I64
  #2 available: I64
  #3 held: I64
  #4 committed: I64
  #5 total_stock: I64
} by Eq, Codec

/// Linear hold lease token (multiplicity q = 1 enforced by MVS-2A).
type HoldLease {
  #1 lease_id: I64
  #2 sku_id: I64
  #3 qty: I64
  #4 expires_at_secs: I64
  #5 fence_epoch: I64
} by Eq, Codec

/// Result of reserving a bounded TTL hold without violating stock conservation.
type ReserveResult {
  #1 bucket: InventoryBucket
  #2 lease: HoldLease
} by Eq, Codec

/// Reserves `qty` units from `available` into `held`, minting a TTL-bounded HoldLease.
fn reserve_hold(
  b: InventoryBucket,
  lease_id: I64,
  qty: I64,
  now_secs: I64,
  ttl_secs: I64,
  fence_epoch: I64
) -> ReserveResult {
  always conserved_in: b.available + b.held + b.committed == b.total_stock
  always non_neg_stock: b.available >= 0 && b.held >= 0 && b.committed >= 0
  always pos_qty: qty > 0
  always has_stock: b.available >= qty
  always pos_ttl: ttl_secs > 0
  always pos_epoch: fence_epoch > 0
  never overbook: b.available - qty < 0

  bind next_bucket = InventoryBucket {
    sku_id: b.sku_id,
    available: b.available - qty,
    held: b.held + qty,
    committed: b.committed,
    total_stock: b.total_stock
  }
  bind lease = HoldLease {
    lease_id: lease_id,
    sku_id: b.sku_id,
    qty: qty,
    expires_at_secs: now_secs + ttl_secs,
    fence_epoch: fence_epoch
  }
  keep conserved_out:
    next_bucket.available + next_bucket.held + next_bucket.committed == next_bucket.total_stock
  keep strictly_future_expiry: lease.expires_at_secs > now_secs
  ReserveResult { bucket: next_bucket, lease: lease }
}

/// Consumes a valid, unexpired HoldLease and moves its quantity from `held` to `committed`.
fn commit_hold(b: InventoryBucket, lease: HoldLease, now_secs: I64) -> InventoryBucket {
  always conserved_in: b.available + b.held + b.committed == b.total_stock
  always matching_sku: b.sku_id == lease.sku_id
  always pos_qty: lease.qty > 0
  always held_covers_lease: b.held >= lease.qty
  always not_expired: now_secs < lease.expires_at_secs
  never negative_held: b.held - lease.qty < 0

  bind next = InventoryBucket {
    sku_id: b.sku_id,
    available: b.available,
    held: b.held - lease.qty,
    committed: b.committed + lease.qty,
    total_stock: b.total_stock
  }
  keep conserved_out: next.available + next.held + next.committed == next.total_stock
  next
}

/// Expires an overdue HoldLease, returning its quantity from `held` back to `available`.
fn expire_hold(b: InventoryBucket, lease: HoldLease, now_secs: I64) -> InventoryBucket {
  always conserved_in: b.available + b.held + b.committed == b.total_stock
  always matching_sku: b.sku_id == lease.sku_id
  always pos_qty: lease.qty > 0
  always held_covers_lease: b.held >= lease.qty
  always is_expired: now_secs >= lease.expires_at_secs
  never premature_expiry: now_secs < lease.expires_at_secs

  bind next = InventoryBucket {
    sku_id: b.sku_id,
    available: b.available + lease.qty,
    held: b.held - lease.qty,
    committed: b.committed,
    total_stock: b.total_stock
  }
  keep conserved_out: next.available + next.held + next.committed == next.total_stock
  next
}

/// Half-open bitemporal record [valid_from, valid_to) x [tx_from, tx_to) for audit-safe ERP data.
type Bitemporal<T> {
  #1 entity_id: I64
  #2 payload: T
  #3 valid_from: I64
  #4 valid_to: I64
  #5 tx_from: I64
  #6 tx_to: I64
  #7 superseding_tx_id: I64
} by Eq, Codec

/// Civil-time boundary pinned to an IANA timezone database epoch and DST policy.
/// dst_policy: 0 = RejectAmbiguous, 1 = FirstOffset, 2 = SecondOffset, 3 = ShiftForwardOnGap.
type CivilBoundary {
  #1 date: CivilDate
  #2 local_sec_of_day: I64
  #3 zone_id: I64
  #4 tzdb_epoch: I64
  #5 dst_policy: I64
} by Eq, Codec

/// Result of splitting an active bitemporal record under a retroactive correction window.
type BitemporalSplit<T> {
  #1 closed_original: Bitemporal<T>
  #2 left_prefix: Bitemporal<T>?
  #3 corrected_core: Bitemporal<T>
  #4 right_suffix: Bitemporal<T>?
} by Eq, Codec

/// Returns true iff `rec` is active at `(valid_at, tx_at)` under half-open semantics.
fn bitemporal_is_active<T>(rec: Bitemporal<T>, valid_at: I64, tx_at: I64) -> Bool {
  always valid_ordered: rec.valid_from < rec.valid_to
  always tx_ordered: rec.tx_from < rec.tx_to
  rec.valid_from <= valid_at
    && valid_at < rec.valid_to
    && rec.tx_from <= tx_at
    && tx_at < rec.tx_to
}

/// Applies a retroactive correction over [corr_from, corr_to) at transaction instant `now_tx`.
/// Preserves full audit history by closing `rec.tx_to = now_tx` and emitting up to 3 disjoint slices.
fn apply_retroactive_correction<T>(
  rec: Bitemporal<T>,
  corr_from: I64,
  corr_to: I64,
  new_payload: T,
  now_tx: I64,
  tx_id: I64
) -> BitemporalSplit<T> {
  always open_record: rec.tx_to == open_end
  always tx_monotonic: now_tx > rec.tx_from
  always valid_corr_window: corr_from < corr_to
  always overlaps_rec: corr_from < rec.valid_to && rec.valid_from < corr_to
  never mutate_closed_history: rec.tx_to != open_end

  bind closed = Bitemporal {
    entity_id: rec.entity_id,
    payload: rec.payload,
    valid_from: rec.valid_from,
    valid_to: rec.valid_to,
    tx_from: rec.tx_from,
    tx_to: now_tx,
    superseding_tx_id: tx_id
  }

  bind core_from = when corr_from > rec.valid_from { corr_from } else { rec.valid_from }
  bind core_to = when corr_to < rec.valid_to { corr_to } else { rec.valid_to }

  bind core = Bitemporal {
    entity_id: rec.entity_id,
    payload: new_payload,
    valid_from: core_from,
    valid_to: core_to,
    tx_from: now_tx,
    tx_to: open_end,
    superseding_tx_id: 0
  }

  bind left = when rec.valid_from < core_from {
    Some(Bitemporal {
      entity_id: rec.entity_id,
      payload: rec.payload,
      valid_from: rec.valid_from,
      valid_to: core_from,
      tx_from: now_tx,
      tx_to: open_end,
      superseding_tx_id: 0
    })
  } else {
    None
  }

  bind right = when core_to < rec.valid_to {
    Some(Bitemporal {
      entity_id: rec.entity_id,
      payload: rec.payload,
      valid_from: core_to,
      valid_to: rec.valid_to,
      tx_from: now_tx,
      tx_to: open_end,
      superseding_tx_id: 0
    })
  } else {
    None
  }

  keep closed_at_now: closed.tx_to == now_tx
  keep core_non_empty: core.valid_from < core.valid_to
  keep core_open: core.tx_to == open_end
  BitemporalSplit {
    closed_original: closed,
    left_prefix: left,
    corrected_core: core,
    right_suffix: right
  }
}

/// Deterministic stratified promotion rule (minor units + basis points, zero floats).
/// stack_mode: 0 = ExclusiveBest, 1 = AdditiveBounded.
type PromoRule {
  #1 rule_id: I64
  #2 stratum: I64
  #3 stack_mode: I64
  #4 discount_bps: I64
  #5 discount_minor: I64
} by Eq, Codec

/// Evaluates one promotion stratum in O(N) without combinatorial permutation search.
fn apply_promo_stratum(
  base_minor: I64,
  stratum_cap_minor: I64,
  rules: [PromoRule]
) -> I64 {
  always non_neg_base: base_minor >= 0
  always non_neg_cap: stratum_cap_minor >= 0
  always bounded_cap: stratum_cap_minor <= base_minor

  within GasBudget(256) {
    bind best_exclusive: I64 = 0
    bind sum_additive: I64 = 0
    for r in rules {
      always valid_bps: r.discount_bps >= 0 && r.discount_bps <= 10000
      always valid_flat: r.discount_minor >= 0
      bind pct_off = (base_minor * r.discount_bps) / 10000
      bind rule_off = pct_off + r.discount_minor
      when r.stack_mode == 0 {
        when rule_off > best_exclusive {
          best_exclusive = rule_off
        }
      } else {
        sum_additive = sum_additive + rule_off
      }
    }
    bind raw_off = when best_exclusive >= sum_additive { best_exclusive } else { sum_additive }
    bind capped_off = when raw_off > stratum_cap_minor { stratum_cap_minor } else { raw_off }
    bind final_minor = base_minor - capped_off
    keep non_neg_price: final_minor >= 0
    keep never_exceeds_base: final_minor <= base_minor
    final_minor
  }
}

/// Checks whether a delivery route satisfies maximum speed bounds using SI dimensional algebra.
fn is_route_speed_feasible(dist_m: Quantity, max_time_s: Quantity, max_speed_mps: I64) -> Bool {
  always is_distance: dist_m.dim == dim_meter()
  always is_duration: max_time_s.dim == dim_second()
  always non_neg_dist: dist_m.value >= 0
  always pos_time: max_time_s.value > 0
  always pos_limit: max_speed_mps > 0
  bind speed_dim: SiDim = dim_div(dist_m.dim, max_time_s.dim)
  keep velocity_dim_m: speed_dim.m == 1
  keep velocity_dim_s: speed_dim.s == 0 - 1
  dist_m.value <= max_speed_mps * max_time_s.value
}

// ============================================================================
// ZONE C BOUNDARY PORTS: External ERP, Carrier & Geo-Spatial Adapters
// ============================================================================

/// Untrusted external carrier dispatch acknowledgement entering from Zone C.
type CarrierAck {
  #1 tracking_id: I64
  #2 accepted_qty: I64
  #3 status_code: I64
} by Eq, Codec

port CarrierAdapterPort {
  fn tender_shipment(order_id: I64, idempotency_key: I64, qty: I64) -> Untrusted<CarrierAck>
}

// ============================================================================
// ZONE B: Durable Order-to-Cash Fulfillment Saga (PersistedCPS + Outbox + Cron)
// ============================================================================

type FulfillmentSagaState = {
  | #1 Reserved(I64)
  | #2 Dispatched(I64)
  | #3 Reconciled(I64)
  | #4 Compensated(I64)
} by Eq, Codec

/// Executes one fenced fulfillment dispatch step and validates the untrusted carrier response.
fn dispatch_fulfillment_step(
  order_id: I64,
  qty: I64,
  outbox_rec: OutboxRecord,
  fence: OutboxFence,
  outbox: OutboxPort,
  carrier: CarrierAdapterPort
) -> Outcome4 by OutboxPort, CarrierAdapterPort {
  always pos_order: order_id > 0
  always pos_qty: qty > 0

  bind claimed = claim_record(outbox_rec, fence)
  bind persisted = outbox.claim_dispatching(claimed.record_id, fence)
  when persisted.state != 1 {
    Outcome4.FAIL
  } else {
    within DurationMs(5000) {
      bind raw_ack = carrier.tender_shipment(order_id, persisted.idempotency_key, qty)
      match raw_ack.verify(|ack| ack.accepted_qty == qty && ack.status_code == 200) {
        Some(_) -> {
          bind delivered = outbox.mark_delivered(persisted.record_id, fence.worker_epoch)
          when delivered { Outcome4.OK } else { Outcome4.FAIL }
        }
        None -> Outcome4.FAIL
      }
    }
  }
}
```

## 5. Verification & Invariant Matrix

Gift separates **Level 1 / T1** abstract formal models (Lean 4), **Level 2 / T0** independent artifact verification and deterministic simulation (`gift-verifier` `GFC3-v1`, wire-constant parity, `UpqVm` differential oracle, DST fuzzing), and **Level 3 / T3** planned mechanical extraction. Domain D05 invariants map onto these tiers without overclaiming proof strength:

| Invariant ID | Sub-Domain | Formal Property | Gift Enforcement Construct | Target Evidence Level | Failure Mode / Diagnostic | Verification & DST Strategy |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `INV-D05-01` | D05.1 Reservation | `available + held + committed == total_stock` and all non-negative | Zone A `always` / `keep` / `never` (`QF_LIA`) | `L2` (`GFC3-v1` Gate 1 + VC lowering in progress) | `E-VER-CONTRACT-VIOLATION` (compile-time witness) | Boundary tests `[0, 1, qty - 1, qty, qty + 1]`; property fuzzing via `by Prop`. |
| `INV-D05-02` | D05.1 Reservation | Every `HoldLease` consumed exactly once (no leak, no double-commit) | MVS-2A linear multiplicity (`q = 1`) | `L2` (`gift-mem` + `gift-mk-memir`) | `E-MEM-LINEAR-EARLY-EXIT`, `E-MEM-LINEAR-SPLIT-STATE` | Compile-fail negative fixtures for early return and branch drop. |
| `INV-D05-03` | D05.1 Reservation | Multi-region escrow conservation `sum(escrow_i) + central == available` | Zone B CALM escrow + fenced rebalance | `L1` (`Gift06`/`Gift42`) + `L2` (`SimRuntime` DST) | Rebalance rejection -> `Outcome4.FAIL` | 1,000-seed partition/reorder DST (`by Sim`) with `ddmin_dst` shrinking. |
| `INV-D05-04` | D05.2 Bitemporal | Half-open well-formedness `valid_from < valid_to`, `tx_from < tx_to` | Zone A `always` / `keep` (`QF_LIA`) | `L2` (Gate 1 + `UpqVm` check) | `E-VER-CONTRACT-VIOLATION` | Adjacent boundary tests at `valid_from - 1`, `valid_from`, `valid_to - 1`, `valid_to`. |
| `INV-D05-05` | D05.2 Bitemporal | Append-only `tx_time` immutability; disjoint `valid_time` slices per `tx_at` | Zone A `apply_retroactive_correction` + `std.tx.TxScope` | `L2` (Zone A split contract + Zone B serializable tx) | `E-VER-CONTRACT-VIOLATION` on closed-history mutation | Property tests over random sequences of overlapping retroactive splits. |
| `INV-D05-06` | D05.3 Fulfillment | Monotonic outbox dispatch fencing (`fence.worker_epoch >= rec.fence_epoch`) | `std.outbox.claim_record` + `OutboxFence` | `L2` (Zone B contract + DST) | Stale worker rejected fail-closed (`Outcome4.FAIL`) | Zombie-worker delay injection and crash-recovery `PersistedCPS` replay. |
| `INV-D05-07` | D05.3 Fulfillment | Three-way settlement agreement within `tolerance_cents` or typed escalation | `std.reconcile.evaluate_triplet` + `SagaStep` | `L2` (Zone A break classifier + Zone B saga) | Unmatched break routes to `action_code in {1, 2, 3}` | Synthetic bank/gateway/WMS drift feeds (T+3 reversal, duplicate charge). |
| `INV-D05-08` | D05.4 Geo-Spatial | SI dimensional consistency (`m / s == m*s^-1`, never adding `m` + `kg`) | `std.unit.SiDim` / `Quantity` `always` guards | `L2` (`QF_LIA` exponent equality) | `E-VER-CONTRACT-VIOLATION` | Negative unit-mismatch tests (`km + s`, `kg + m`) and bounding-box edge cases. |
| `INV-D05-09` | D05.5 Pricing | `0 <= final_price <= base_price`; zero binary float drift; bounded `O(N)` gas | `std.decimal`, `within GasBudget(N)`, `keep` bounds | `L2` (Zone A linear arithmetic + gas budget) | `E-VER-CONTRACT-VIOLATION`, gas trap (`HALT`) | Extreme coupon-stacking fuzzing (`discount_bps = 10000`, `MAX_PROMOS`). |
| `INV-D05-10` | D05.6 Civil/CLDR | Valid IANA offset `[-43200, +50400]` and exact `local - utc == offset` | `std.tz.tz_offset_new`, `tz_utc_to_local`, `tz_local_to_utc` | `L2` (Zone A/B contract) | `E-VER-CONTRACT-VIOLATION`, `E-TIME-WALL-IN-DEADLINE` | DST spring-forward gap & fall-back fold fixtures; `tzdb_epoch` bump replay. |
| `INV-D05-11` | Zone C Boundary | All ERP/carrier/CLDR/geo responses enter as `Untrusted<T>` and pass `verify()` | `Untrusted<T>` taint gate + `port` isolation | `L1` (`Gift20`/`Gift21`) + `L2` (typeck + contract tests) | `E-ZONE-BOUNDARY`, `HostFailure::ContractDrift` | Chaos contract injection (unknown enums, currency scale flips, truncation). |
| `INV-D05-12` | Cross-Cutting | Zero proof laundering across Zone C -> Zone B -> Zone A (`Proven > Dst > Trust`) | Evidence meet lattice (`ev(A o B) = min(ev(A), ev(B))`) | `L1` (`Gift61`) + `L2` (`gift-tcb-core`) | `E-VER-LAUNDER`, `E-GFC3-MISSING-ANTI-TAUT` | Red-team tampered `GFC3-v1` and `decide` hole rejection in `--strict` build. |

## 6. Honest Residual Risk Boundary

Formal verification proves conformance between code and its mathematical model (`code |= spec`); it cannot override physics, external organizational boundaries, or computability limits. Domain D05 explicitly documents five irreducible residual risks grounded in Gift's Fundamental Laws (`Law 1`–`Law 5`) and Honest Boundaries (`HB-01`–`HB-08`):

1. **Physical Warehouse Shrinkage, Damage & Unscanned Movement (`Law 3` / `HB-02`)**:
   - *Irreducible Limit*: Proving `available + held + committed == total_stock` guarantees book-ledger conservation inside software, not that physical items were not stolen, broken, mis-picked, or moved off-scanner in a warehouse.
   - *Engineering Mitigation*: Physical cycle counts and barcode/RFID scans enter through Zone C as `Untrusted<CycleCount>` and post explicit, audited `ShrinkageAdjustment` records into `Bitemporal<InventoryBucket>` rather than mutating `total_stock` silently. Periodic `std.reconcile` sagas reconcile book inventory against WMS and carrier manifests; safety-stock buffers absorb short-window physical variance.
   - *Residual Risk*: Unobserved physical-to-digital divergence persists between cycle-count reconciliation windows and can still trigger a physical backorder even when digital book stock is positive.
2. **External ERP, Carrier, GDS & Payment Oracle Drift (`Law 3` / `HB-02`)**:
   - *Irreducible Limit*: Gift cannot verify the internal state of third-party airlines, payment processors, customs brokers, or legacy ERPs. External APIs can drift semantically (e.g., changing minor-unit scaling) or issue retroactive T+3 chargebacks and silent cancellations.
   - *Engineering Mitigation*: Pinned OpenAPI/JSON-Schema contract canaries on Zone C adapters, `Untrusted<T>` fail-closed ingress gates, 3-tier E2 outbox classification (`IdempotentE2` and `ReconcilableE2` query-before-retry; `OpaqueNonIdempotentE2` escalates to `AMBIGUOUS_HALT`), `GFTREC01` shadow-replay against staging sandboxes, and 3-way `std.reconcile` sagas.
   - *Residual Risk*: A syntactically valid but semantically wrong external response (or an opaque non-idempotent call timing out in flight) requires operator or reconciliation intervention.
3. **CAP, FLP & Two-Generals Trade-Offs in Multi-Region Reservations (`Law 5` / `HB-07`)**:
   - *Irreducible Limit*: Under an asynchronous network partition between warehouses or booking regions, no system can simultaneously guarantee zero overbooking (linearizable consistency) and 100% write availability.
   - *Engineering Mitigation*: CALM escrow counters preserve zero-overbooking locally up to each shard's pre-allocated escrow floor and fail closed (refusing new holds rather than overselling) once local escrow is exhausted during a partition.
   - *Residual Risk*: Temporary false-negative stockouts on a partitioned region even when spare inventory exists in an unreachable region.
4. **Civil-Time Legislative & CLDR Rule Drift (`Law 3` / `HB-07`)**:
   - *Irreducible Limit*: Governments alter DST rules, fiscal-year boundaries, and tax brackets with little advance notice; Unicode CLDR updates collation and currency formatting tables over time.
   - *Engineering Mitigation*: Every civil-anchored `Bitemporal<T>` record pins its `tzdb_epoch` and `DstPolicy`, and presentation layers pin `cldr_version` strictly in Zone C without affecting Zone A canonical keys or minor-unit arithmetic.
   - *Residual Risk*: Future-dated bookings or tax schedules created prior to a legislative change require an explicit epoch-migration sweep to generate updated `tx_time` projections; stale `tzdb` bundles delay accurate local-to-UTC projection until updated.
5. **NP-Hard Routing & Global Pricing Optimization (`Law 1` / `HB-01`)**:
   - *Irreducible Limit*: Vehicle Routing Problems (VRP) with time windows and unrestricted multi-coupon integer optimization are NP-hard (`QF_NIA` / combinatorial), outside Zone A's decidable `QF_LIA` and total-time guarantees.
   - *Engineering Mitigation*: Heuristic or MILP solvers execute in Zone C/B behind bounded `within` timeouts, emitting candidate plans as `Untrusted<RoutePlan>` or `Untrusted<PromoSelection>` that Zone A deterministically checks for feasibility (SI speed/capacity bounds, non-negative prices, exact conservation).
   - *Residual Risk*: Zone A certifies *feasibility and safety* of a candidate route or promotion plan, not global mathematical optimality of the heuristic solver.

## 7. Normative Cross-References

- **Domain Atlas Index**: [`docs/domains/README.md`](README.md)
- **Ten-Domain Industrial Closure**: [`RFC-004: Ten-Domain Industrial Closure`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **Dual-Axis MECE Constitution**: [`RFC-005: Dual-Axis MECE Concept Boundary Constitution`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Visual Architecture Map**: [`G29: Ten-Industry Domain Closure`](../diagrams/mmd/G29_world_ten_industry_domains.mmd)
- **Core Normative Specs & Trust Boundary**: [`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`](../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) · [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md)
