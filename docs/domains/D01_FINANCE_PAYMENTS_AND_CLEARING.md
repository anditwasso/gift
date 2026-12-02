> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md)

# Domain Architecture Specification: Finance, Payments, Clearing, Treasury, and Double-Entry Ledgers

| Metadata | Value |
| :--- | :--- |
| **Document ID** | `GIFT-DOM-D01` |
| **Domain** | Finance, Payments, Clearing, Treasury, and Double-Entry Ledgers |
| **Language Baseline** | Gift Core v1.0 (frozen 21-word strict LL(1) surface, 0 new global keywords) |
| **Trust Boundary Policy** | Zero Wall 2 TCB bloat (`+0` external deps, `+0` SLOC in `gift-tcb-core` / `gift-verdict-mux` / `tcb/gift-mk-*`) |
| **Normative Language** | `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHOULD`, `MAY` follow RFC 2119 |

## 1. Domain Scope and MECE Sub-Domain Decomposition

Financial infrastructure systems must simultaneously uphold exact arithmetic conservation, deterministic auditability, multi-party clearing finality, and fail-closed resilience against unreliable external networks and partner rails. This specification partitions the financial domain into six mutually exclusive, collectively exhaustive (MECE) sub-domains. Each sub-domain carries distinct consistency, latency, and verification obligations.

| Sub-Domain | Operational Scope | Primary Invariants | Consistency & Timing Regime |
| :--- | :--- | :--- | :--- |
| **1.1 Retail and Wholesale Payments** | Card authorization/capture/void/refund, P2P wallet transfers, marketplace split payouts, high-value RTGS/wire instructions, batch disbursements | Idempotent execution, strict authorization-to-capture bounds, non-negative spendable balance, zero double-debit | Strong local consistency (CP) for balance reservation; asynchronous saga for multi-rail capture |
| **1.2 Double-Entry Ledgers** | Chart of accounts (Assets, Liabilities, Equity, Revenue, Expense), append-only immutable journals, multi-leg postings, suspense and clearing accounts | Per-currency zero-sum conservation ($\sum \text{debits} = \sum \text{credits}$), trial-balance closure, strict immutability of committed postings | Strictly serializable (`Isolation = 3`) append-only log; zero in-place `UPDATE`/`DELETE` |
| **1.3 Multi-Currency FX and Treasury** | Spot/forward quotes, bid/ask spread application, point-in-time rate locking with epoch TTL, cross-currency triangulation, nostro/vostro liquidity sweeps | Dual-currency clearing conservation via explicit FX position accounts, quote-lock epoch validity, exact sub-cent remainder accounting | CP at quote lock and settlement commit; deterministic rounding per currency minor-unit rule |
| **1.4 Clearing and Settlement Rails** | ISO 20022 (`pacs.008`, `pacs.002`, `pacs.004`, `camt.053`, `camt.054`), SWIFT (`MT103`, `MT940`, gpi UETR), ACH/NACHA batch files and R-code returns, RTP / FedNow / SEPA Instant | Schema and wire-format validity, cut-off window and value-date adherence, monotonic settlement state machine, fenced outbox dispatch | External eventual finality (T+0 instant to T+3 batch/correspondent); 3-tier E2 side-effect policy |
| **1.5 Risk, Margin, and Escrow** | Pre-payment velocity and notional limits, collateral haircuts, initial and variation margin calls, conditional multi-party escrow release/refund, hot-account liquidity sharding | Exposure never exceeds approved credit/collateral ceiling, escrow release/refund mutual exclusion, global shard sum conservation | Monotone local quota checks (CALM coordination-free); fenced epoch barrier for shard rebalance |
| **1.6 Bitemporal Accounting and Reconciliation** | Dual-axis time (`valid_time` / `as_of` vs. `tx_time` / `as_at`), backdated adjustments and restatements, 3-way reconciliation (internal ledger vs. gateway vs. bank statement) | Historical `as_at` snapshots never change, retroactive adjustments post compensating deltas, every 3-way break is deterministically classified | Append-only bitemporal journal; streaming O(1)-RAM external sort-merge reconciliation saga |

## 2. Exact Mapping to Gift Core Primitives

Gift enforces a strict three-zone isolation hierarchy (`Zone A <: Zone B <: Zone C`) where Zone A holds pure, total, allocation-bounded financial decision kernels; Zone B orchestrates durable state machines, transactions, outbox fencing, and reconciliation sagas; and Zone C isolates all external databases, payment rails, and wire parsers behind capability-gated `port` interfaces and `Untrusted<T>` taint boundaries.

### 2.1 Zone A: Pure Total Financial Decision Core

Zone A modules are total, terminating, free of ambient I/O and wall-clock reads, and default to `never: CowClone` (`within CowClone(0)`). All financial calculations, conservation checks, rounding policies, and break classifications MUST live in Zone A so they remain independently verifiable and replay-deterministic.

1. **Exact Decimal and Currency Units (`std.decimal`, `unit`)**:
   - Floating-point types (`F32`, `F64`) MUST NOT represent monetary amounts, fee schedules, or exchange rates in Zone A ledgers.
   - Monetary values use `std.decimal.Decimal` (or wide-mantissa `Decimal128` defined in Section 3.1) paired with ISO 4217 numeric currency codes (`U16`, e.g., `840` USD, `978` EUR, `392` JPY, `702` SGD) or static `unit` declarations (`unit Usd = Decimal<2> by Eq, Ord, Codec`) to prevent cross-currency addition at compile time.
2. **Inline Conservation and Safety Contracts (`always`, `keep`, `never`, `check`, `within`)**:
   - `always` states entry preconditions (positive transfer amount, active FX quote lock, sufficient spendable balance, matching currency codes).
   - `keep` states postconditions and Noether-style conservation laws (double-entry sum of debits equals sum of credits; post-transfer total balance equals pre-transfer total balance; allocated legs plus dust remainder equal gross notional).
   - `never` states forbidden reachable conditions (negative non-credit account balance, arithmetic overflow, silent `CowClone`, writing to a closed transaction scope).
   - `within GasBudget(N)` bounds pure Zone A execution cost deterministically.
3. **Structured Four-Way Outcomes (`std.outcome4.Outcome4<T, E>`)**:
   - Financial kernels return `Outcome4<T, E>` along the monotone severity semilattice `Ok(0) <= Fail(1) <= Cancel(2) <= Halt(3)`:
     - `Ok(0)`: Validated state transition or posting batch ready for persistence.
     - `Fail(1)`: Recoverable business rejection (insufficient funds, expired FX quote, breached velocity limit, invalid ISO 20022 field). Safe for deterministic retry or caller handling via `?` / `??`.
     - `Cancel(2)`: Cooperative cancellation from structured concurrency or deadline expiry (`within`). MUST trigger LIFO compensation rather than blind retry.
     - `Halt(3)`: Deterministic trap on unrecoverable fault (`ArithFault` codes `0x0010` Overflow through `0x0015` BoundsFault, or broken internal conservation). MUST halt and quarantine; MUST NOT be swallowed as `Fail`.
4. **MVS-2A Linearity and Confidentiality (`std.secret`, `std.crypto`)**:
   - Linear capability tokens (`q = 1`) model single-use authorization holds and transaction commit obligations so a hold cannot be captured twice or silently dropped on an early-exit branch (`E-MEM-LINEAR-EARLY-EXIT`, `E-MEM-LINEAR-SPLIT-STATE`).
   - Primary account numbers (PANs), CVVs, HSM session keys, and SWIFT/ISO 20022 HMAC keys MUST be wrapped in `Secret<T>` (`!Codec`, `!Observe`, `!Persist`), inspected only inside Rank-2 `!CPS` `expose_scoped` closures, and processed by `.text.gift_ct` constant-time primitives in `std.crypto`.

### 2.2 Zone B: Durable Orchestration, Transactions, Outbox, and CALM Sharding

Zone B coordinates durable workflows across restarts, database commits, and external rail timeouts without weakening Zone A invariants.

1. **Persisted Continuations (`PersistedCPS` / `CausalFrame`)**:
   - Long-lived workflows (multi-day ACH settlement, SWIFT gpi tracking, escrow expiration timers, 3-way reconciliation runs) execute as `PersistedCPS` state machines advancing via deterministic `CausalFrame` steps backed by authenticated `GSP2` checkpoints and `GFTREC01` flight-recorder logs.
   - Every live local across a suspension point MUST satisfy the `Persisted` capability axis (`Persisted(T) => Codec(T) && Send(T)`), prohibiting unserializable handles or raw `Secret<T>` values from crossing yield boundaries (`E-CAP-NOT-PERSISTED`, `E-SEC-EXPOSE-CPS`).
2. **Transactional Ledger Scopes (`std.tx`)**:
   - Ledger postings and outbox enqueue writes MUST commit atomically inside a single `TxScope` at `isolation_level == 3` (`Serializable`) via `TxPort`.
   - `std.tx.commit_scope` and `std.tx.abort_scope` enforce open-state, deadline (`now_ms < tx.deadline_ms`), and non-double-commit invariants (`never double_commit: tx.state == 1`).
3. **Fenced Transactional Outbox (`std.outbox`)**:
   - Every outbound payment instruction (card capture, RTP credit transfer, SWIFT `pacs.008`, ACH batch) is written to `OutboxRecord` inside the same `TxScope` that debits the source ledger account and credits the `ClearingSuspense` account.
   - Worker dispatch uses `OutboxFence` (`worker_epoch`, `expected_sequence_no`) and `claim_record` to transition `Pending (0) -> Dispatching (1)` under a monotonically non-decreasing epoch, fencing out zombie workers before calling any external Zone C rail (`never stale_worker: rec.fence_epoch != worker_epoch`).
4. **CALM Escrow Sharding for Hot Accounts**:
   - High-throughput omnibus, merchant settlement, and fee-collection accounts suffer severe `Serializable` contention if mutated as a single row.
   - Under Gift's CALM discipline (Law 5), a hot account is partitioned into $K$ `EscrowShard` records, each holding a disjoint `local_quota_minor` reservation. Local debits within `local_quota_minor` are monotone quota consumptions requiring zero cross-shard coordination. Only when a shard exhausts its quota does a Zone B rebalance saga execute a fenced epoch barrier (`OutboxFence` + `TxScope` Serializable) to sweep surplus quota from sibling shards.
5. **Three-Way Reconciliation Sagas (`std.reconcile`) and Civil Time (`std.time`, `std.tz`)**:
   - Reconciliation runs as an idempotent `PersistedCPS` saga keyed by `recon_run_id = blake3(window_start, window_end, bank_file_sha256, ledger_lsn)`, using `ClockPort` (`std.time`) and pinned IANA timezone rules (`std.tz`) to compute exact clearing cut-off dates without ambient clock drift.

### 2.3 Zone C: External Storage and Payment Rail Adapters

Zone C hosts all third-party drivers, network sockets (`std.http`, `std.tls`), parameterized SQL (`std.sql`), and file parsers (`std.fs`, `std.csv`). Every Zone C adapter is untrusted (`Evidence = Trust`), isolated behind a `port` boundary and panic firewall, and MUST return `Untrusted<T>` on ingress.

| External System | Gift Zone C Port & Modules | Taint & Boundary Enforcement |
| :--- | :--- | :--- |
| **PostgreSQL** | `std.sql.SqlPort`, `std.tx.TxPort` | Zero string interpolation (`always clean_query: q.has_raw_taint == 0`); strict parameter binding (`bound_params == param_count`); append-only `ledger_postings` + `e2_outbox` committed in one `SERIALIZABLE` transaction; `REPEATABLE READ` keyset snapshots for reconciliation. |
| **TigerBeetle** | Domain `port TigerBeetlePort` over `std.net` / `std.bytes` | Fixed-size 128-byte binary transfer batches; native `U128` minor-unit amounts; two-phase `PENDING` / `POST_PENDING` / `VOID_PENDING` flags mapped to linear Zone A hold tokens; deterministic 128-bit transfer IDs derived from `idempotency_key`. |
| **ISO 20022 / SWIFT** | Domain `port Iso20022Port` over `std.http`, `std.tls`, `std.fs` | Ingress `pacs.002` / `camt.053` / `camt.054` XML and SWIFT `MT940` files enter as `Untrusted<Bytes>` via streaming StAX pull-parsing (O(1) RAM for 50 GB+ statements), validated against pinned XSD/JSON schemas before crossing into Zone B/A (`FailClosed` on contract drift). |
| **ACH / NACHA & RTP / FedNow** | Domain `port RailDispatchPort` over `std.http`, `std.tls`, `std.outbox` | Outbound instructions carry deterministic `EndToEndId` / `UETR` / `Idempotency-Key` bound to `OutboxRecord.idempotency_key`; ingress return files (ACH R01–R29, RTP `pacs.002` RJCT) route through `Untrusted<T>` validation into compensating Zone A reversal journals. |

## 3. Stress-Test Analysis and Zero-Keyword Gap Closure

Inspecting Gift's current standard library (`std/core/decimal.gift`, `std/dist/tx.gift`, `std/dist/outbox.gift`, `std/dist/reconcile.gift`) against institutional financial workloads exposes seven concrete capability gaps. Every gap below is closed strictly through pure library types, `port` contracts, and inline `always`/`keep`/`never` specifications using only Gift's frozen 21-word grammar (`+0` global keywords, `+0` Wall 2 TCB SLOC).

### 3.1 Gap 1: `I64` Mantissa Overflow and Missing Regulatory Rounding Modes

**Stress-Test Finding**: `std/core/decimal.gift` currently defines `Decimal { #1 mantissa: I64, #2 scale: I64 }` with `scale <= 18`. Multiplying a `$10,000,000.00` institutional wire (`10^9` minor units) by an 8-decimal FX rate (`1.08452315 * 10^8`) produces `1.08452315 * 10^17`, and multiplying two 12-scale treasury yields or large JPY/IDR/VND notionals immediately overflows signed `I64` (`9.22 * 10^18`). Furthermore, `std/core/decimal.gift` omits rounding modes: US GAAP and IEEE financial aggregation require `HalfEven` (banker's rounding), EU VAT and retail invoicing often mandate `HalfUp` or `HalfAwayFromZero`, while regulatory capital ratios and withholding taxes frequently require `Floor` or `Ceiling`.

**Zero-Keyword Closure**: Introduce a Zone A library module `std.finance.dec128` using Gift's existing `I128` primitive and closed wire-tagged sum type `RoundingMode`:
- `type Dec128 { #1 mantissa: I128, #2 scale: U8 } by Eq, Ord, Codec` with `always valid_scale: d.scale <= 18`.
- `type RoundingMode = { | #1 HalfEven | #2 HalfUp | #3 HalfAwayFromZero | #4 Floor | #5 Ceiling | #6 Trunc } by Eq, Debug, Codec`.
- `fn div_round_128(num: I128, den: I128, mode: RoundingMode) -> Outcome4<RoundedQuot, I64>` computes exact Euclidean quotient and signed remainder `(q, r)` with `always pos_den: den > 0`, applies the explicit `RoundingMode` rule, and proves `keep exact_decomp: q * den + r == num` before rounding.

### 3.2 Gap 2: Sub-Cent Remainder Leakage in Splits, Fees, and FX Conversions

**Stress-Test Finding**: Splitting `$100.00` equally across 3 payees yields `$33.33` each, losing `$0.01`. Applying a `2.9%` marketplace fee or converting `USD -> EUR` at a 6-decimal rate produces fractional minor units. If each leg rounds independently, the double-entry sum `debit - sum(credits)` drifts by $\pm 1$ minor unit per leg, causing `keep conserved` to fail or silently leaking money.

**Zero-Keyword Closure**: Enforce **Remainder-Explicit Arithmetic** in Zone A:
- Every rounding operation returns `RoundedSplit { #1 rounded_minor: I128, #2 dust_num: I128, #3 dust_den: I128 }` where `dust_num` tracks the exact signed fractional remainder.
- Multi-leg splits use a pure Zone A **Largest-Remainder (Hamilton) Allocator** over a bounded array or deterministic residual leg routed to a dedicated `RoundingDust` ledger account.
- The posting invariant becomes linear (`QF_LIA`, directly dischargeable by `FARKAS_I256` and `RES_CONS`):
  `keep split_conserved: leg_a + leg_b + leg_c + dust_minor == gross_minor`.

### 3.3 Gap 3: FX Rate-Lock Epoch Binding and Cross-Currency Conservation

**Stress-Test Finding**: A single-currency conservation law (`from_bal + to_bal == total`) cannot be summed across USD and EUR without introducing unit-mismatch errors. Moreover, if an FX quote expires between checkout and settlement commit, executing at a stale rate exposes the treasury to unbounded arbitrage loss.

**Zero-Keyword Closure**:
- Represent every locked FX quote as an immutable, wire-tagged `FxQuoteLock` record containing `#1 quote_id: U64`, `#2 base_ccy: U16`, `#3 quote_ccy: U16`, `#4 rate_scaled: I128` (fixed scale `8`, i.e., `10^-8`), `#5 issued_epoch: I64`, `#6 valid_until_epoch: I64`, and `#7 commitment_hash: U64`.
- Bind execution to the monotonic or consensus epoch passed explicitly from Zone B (`ClockPort` / ledger epoch): `always quote_not_expired: now_epoch <= lock.valid_until_epoch` and `always quote_active: now_epoch >= lock.issued_epoch`.
- Enforce **Per-Currency Dual-Leg Conservation** through an explicit `FxClearing` position account:
  - Base currency ledger leg: `debit(customer_base, base_amt)` and `credit(fx_clearing_base, base_amt)` (`keep base_conserved: base_debit == base_credit`).
  - Quote currency ledger leg: `debit(fx_clearing_quote, quote_amt)` and `credit(recipient_quote, quote_amt)` (`keep quote_conserved: quote_debit == quote_credit`).
  - Treasury P&L and mark-to-market revaluation operate strictly on `fx_clearing_base` and `fx_clearing_quote` without ever violating single-currency zero-sum conservation.

### 3.4 Gap 4: Bitemporal Retroactive Accounting and Immutable Restatements

**Stress-Test Finding**: Financial regulations (SOX, IFRS, Basel) forbid mutating historical ledger rows, yet real-world events routinely arrive late (e.g., an interchange fee adjustment posted on December 3 that applies to a November 28 value date). Standard monotemporal ledgers either corrupt historical November 30 closing reports or misattribute the fee to December.

**Zero-Keyword Closure**: Model every ledger posting as an immutable `BitemporalPosting` record with two explicit orthogonal timestamps:
- `#1 posting_id: I64`, `#2 journal_id: I64`, `#3 account_id: I64`, `#4 currency_iso: U16`, `#5 debit_minor: I128`, `#6 credit_minor: I128`, `#7 valid_at_sec: I64` (business effective time / value date), `#8 recorded_at_sec: I64` (immutable ledger transaction time), `#9 supersedes_journal_id: I64` (`0` if original, otherwise prior journal ID).
- Retroactive corrections NEVER mutate existing rows; Zone A constructs a compensating delta journal with `recorded_at_sec = now_sec` and `valid_at_sec = historical_value_date`.
- Point-in-time balance queries filter deterministically by `valid_at_sec <= as_of_sec && recorded_at_sec <= as_at_sec`, guaranteeing that re-running a November 30 financial close `as_at = Nov 30` always reproduces bit-identical balances while `as_at = Dec 3` reflects the retroactive adjustment.

### 3.5 Gap 5: 3-Way External Bank Statement Reconciliation at Scale

**Stress-Test Finding**: `std/dist/reconcile.gift` currently models only a single scalar `LedgerTriplet { internal_cents, gateway_cents, bank_cents, tolerance_cents }`. Production clearing requires reconciling millions of daily transactions across 50 GB+ ISO 20022 `camt.053`/`camt.054`, SWIFT `MT940`, and CSV settlement files with T+1..T+3 timing lags, silent chargebacks, and duplicate gateway captures.

**Zero-Keyword Closure**: Layer a streaming Zone B/C pipeline over a pure Zone A 4-class break classifier:
- **Zone C Streaming Ingestion**: Stream internal ledger snapshots (`REPEATABLE READ` keyset pagination), gateway cursors (checkpointed in `PersistedCPS`), and bank files (`quick-xml` StAX for `camt.053`, streaming `:20:`/`:61:`/`:86:` framer for `MT940`) into canonical `ReconEntry { #1 currency_iso: U16, #2 ref_hash: U64, #3 amount_minor: I128, #4 value_date_day: I64 }`.
- **Zone B External Sort-Merge Join**: Partition into bounded fixed-RAM sorted runs on NVMe and perform a single-pass 3-way k-way merge-join on `(currency_iso, ref_hash, amount_minor)` plus a bounded secondary window pass (`value_date_day +/- settlement_sla_days`).
- **Zone A 4-Class Break Classifier**:
  - `ReconBreak.TimingInTransit`: Internal and gateway match, bank absent, `age_days <= settlement_sla_days`. Carry forward in `open_in_transit`; escalate past SLA.
  - `ReconBreak.DuplicateCharge`: Gateway settled twice for one internal order. If `amount_minor <= auto_refund_cap` and rail is `IdempotentKey`, enqueue an idempotent refund saga keyed by `recon:<run_id>:refund:<ref_hash>`; otherwise escalate.
  - `ReconBreak.SilentReversal`: Bank reports a reversal/chargeback absent from internal ledger. Emit a balanced Zone A `LedgerReversal` posting (`debit(chargeback_loss)` / `credit(clearing_suspense)`) and freeze fulfillment via `std.outbox`.
  - `ReconBreak.UnexplainedDrift`: Fail closed on automatic balance mutation; post to `SuspenseQuarantine`, attach `origin_trace_id` and `GFTREC01` slice, and open a P1 operator ticket.

### 3.6 Gap 6: CALM Escrow Sharding for Contended Omnibus Accounts

**Stress-Test Finding**: A single ledger row for a platform's settlement or fee omnibus account serializes all concurrent payments to one lock, capping throughput. Naive multi-row sharding breaks global non-overdraft guarantees.

**Zero-Keyword Closure**: Partition hot accounts into `EscrowShard { #1 account_id: I64, #2 shard_id: U16, #3 epoch: I64, #4 local_quota_minor: I128 }`.
- Local debits check `always shard_quota: shard.local_quota_minor >= amount_minor` and decrement only their assigned shard (monotone quota consumption under CALM, zero cross-shard lock).
- Global overdraft is impossible because $\sum_{i=0}^{K-1} \text{shard}_i.\text{local\_quota} \le \text{account\_committed\_balance}$ is maintained as an invariant across every fenced epoch rebalance (`TxScope` Serializable + `OutboxFence`).

### 3.7 Gap 7: External Rail Non-Idempotency and Ambiguous In-Flight Timeouts

**Stress-Test Finding**: `std/dist/outbox.gift` supports retry on failed dispatch (`fail_or_dead_letter`), which is safe for idempotent APIs (Stripe `Idempotency-Key`, RTP `EndToEndId`) but catastrophic for legacy non-idempotent bank endpoints where a socket timeout leaves delivery state unknown (Two Generals Problem).

**Zero-Keyword Closure**: Attach an explicit 3-tier `RailIdempotencyTier` sum type to every outbound rail configuration:
- `#1 IdempotentKey`: Automatic fenced retry allowed on `Outcome4.Fail` using deterministic `OutboxRecord.idempotency_key`.
- `#2 ReconcilableQuery`: Before retrying after timeout, Zone B MUST execute a read-only status inquiry (`pacs.028` / SWIFT gpi tracker) keyed by `UETR` / `EndToEndId`.
- `#3 OpaqueFailClosed`: Timeout transitions the record directly to `DeadLettered (3)` / `AmbiguousHalt` quarantine; automatic retry is statically forbidden (`never blind_retry_opaque`).

## 4. Canonical Idiomatic Gift v1.0 Code Blueprint

The blueprint below demonstrates a complete Zone A double-entry FX transfer, sub-cent dust conservation, bitemporal posting construction, 4-class reconciliation break classification, and Zone B fenced outbox orchestration in strictly valid Gift Core v1.0 21-word syntax.

```gift
//! Finance, FX settlement, bitemporal posting, and reconciliation core.
//! Pure Gift Core v1.0 (frozen 21-word grammar, zero new keywords).

bind std.outcome4.{Outcome4, outcome_ok, outcome_fail, outcome_halt}
bind std.outbox.{OutboxRecord, OutboxFence, OutboxPort, claim_record}
bind std.tx.{TxScope, TxOutcome, TxPort, commit_scope}

/// Regulatory rounding policy for FX and fee arithmetic (Zone A).
type RoundingMode = {
  | #1 HalfEven
  | #2 HalfUp
  | #3 Floor
  | #4 Trunc
} by Eq, Debug, Codec

/// Three-tier external rail idempotency contract (Zone A/B).
type RailIdempotencyTier = {
  | #1 IdempotentKey
  | #2 ReconcilableQuery
  | #3 OpaqueFailClosed
} by Eq, Debug, Codec

/// Four-class break taxonomy for 3-way reconciliation (Zone A).
type ReconBreak = {
  | #1 Matched
  | #2 TimingInTransit
  | #3 DuplicateCharge
  | #4 SilentReversal
  | #5 UnexplainedDrift
} by Eq, Debug, Codec

/// Point-in-time locked FX quote with explicit epoch validity window.
type FxQuoteLock {
  #1 quote_id: I64
  #2 base_ccy_iso: I64
  #3 quote_ccy_iso: I64
  #4 rate_scaled_1e8: I128
  #5 issued_epoch: I64
  #6 valid_until_epoch: I64
  #7: _
} by Eq, Codec

/// Immutable bitemporal double-entry posting leg (minor units in I128).
type BitemporalLeg {
  #1 journal_id: I64
  #2 account_id: I64
  #3 currency_iso: I64
  #4 debit_minor: I128
  #5 credit_minor: I128
  #6 valid_at_sec: I64
  #7 recorded_at_sec: I64
  #8 supersedes_journal_id: I64
} by Eq, Codec

/// Dual-currency FX settlement bundle preserving per-currency zero-sum conservation.
type FxSettlementBatch {
  #1 base_customer_debit: BitemporalLeg
  #2 base_clearing_credit: BitemporalLeg
  #3 quote_clearing_debit: BitemporalLeg
  #4 quote_recipient_credit: BitemporalLeg
  #5 quote_dust_leg: BitemporalLeg
  #6 converted_minor: I128
  #7 dust_remainder_num: I128
} by Eq, Codec

/// Hot-account CALM escrow shard holding a disjoint local spendable quota.
type EscrowShard {
  #1 account_id: I64
  #2 shard_id: I64
  #3 epoch: I64
  #4 local_quota_minor: I128
} by Eq, Codec

/// Zone C storage port for atomic bitemporal journal persistence.
port JournalPort {
  fn append_fx_batch(tx: TxScope, batch: FxSettlementBatch) -> Outcome4<I64, I64>
}

/// Applies deterministic integer division with explicit regulatory rounding mode.
/// Denominator is fixed at 100_000_000 (10^8 FX scale) and returns rounded minor units.
fn round_fx_scaled(
  product: I128,
  mode: RoundingMode
) -> I128 {
  always non_neg_product: product >= 0
  bind scale: I128 = 100000000
  bind half: I128 = 50000000
  bind q = product / scale
  bind r = product % scale
  bind rounded = match mode {
    RoundingMode.Trunc -> q
    RoundingMode.Floor -> q
    RoundingMode.HalfUp -> when r >= half { q + 1 } else { q }
    RoundingMode.HalfEven -> when r > half {
      q + 1
    } else when r == half {
      when q % 2 == 0 { q } else { q + 1 }
    } else {
      q
    }
  }
  keep non_neg_rounded: rounded >= 0
  rounded
}

/// Decrements a hot-account CALM escrow shard without cross-shard coordination.
fn reserve_from_shard(
  shard: EscrowShard,
  amount_minor: I128
) -> Outcome4<EscrowShard, I64> {
  always positive_amount: amount_minor > 0
  always non_neg_quota: shard.local_quota_minor >= 0
  never negative_quota: shard.local_quota_minor < 0
  when shard.local_quota_minor < amount_minor {
    outcome_fail(shard, 4001, 4001)
  } else {
    bind next = EscrowShard {
      account_id: shard.account_id,
      shard_id: shard.shard_id,
      epoch: shard.epoch,
      local_quota_minor: shard.local_quota_minor - amount_minor
    }
    keep quota_conserved: next.local_quota_minor + amount_minor == shard.local_quota_minor
    keep non_neg_next: next.local_quota_minor >= 0
    outcome_ok(next, 0)
  }
}

/// Builds a verified dual-currency FX double-entry batch under an active rate lock.
fn build_fx_settlement(
  journal_id: I64,
  src_acct: I64,
  fx_base_acct: I64,
  fx_quote_acct: I64,
  dst_acct: I64,
  dust_acct: I64,
  base_amount_minor: I128,
  lock: FxQuoteLock,
  now_epoch: I64,
  valid_at_sec: I64,
  recorded_at_sec: I64,
  mode: RoundingMode
) -> Outcome4<FxSettlementBatch, I64> {
  always pos_base: base_amount_minor > 0
  always pos_rate: lock.rate_scaled_1e8 > 0
  always distinct_ccy: lock.base_ccy_iso != lock.quote_ccy_iso
  always lock_active: now_epoch >= lock.issued_epoch
  always lock_not_expired: now_epoch <= lock.valid_until_epoch
  never negative_base: base_amount_minor <= 0

  within GasBudget(2000) {
    bind scale: I128 = 100000000
    bind gross_scaled = base_amount_minor * lock.rate_scaled_1e8
    bind quote_minor = round_fx_scaled(gross_scaled, mode)
    bind dust_num = gross_scaled - quote_minor * scale

    bind leg1 = BitemporalLeg {
      journal_id: journal_id,
      account_id: src_acct,
      currency_iso: lock.base_ccy_iso,
      debit_minor: base_amount_minor,
      credit_minor: 0,
      valid_at_sec: valid_at_sec,
      recorded_at_sec: recorded_at_sec,
      supersedes_journal_id: 0
    }
    bind leg2 = BitemporalLeg {
      journal_id: journal_id,
      account_id: fx_base_acct,
      currency_iso: lock.base_ccy_iso,
      debit_minor: 0,
      credit_minor: base_amount_minor,
      valid_at_sec: valid_at_sec,
      recorded_at_sec: recorded_at_sec,
      supersedes_journal_id: 0
    }
    bind leg3 = BitemporalLeg {
      journal_id: journal_id,
      account_id: fx_quote_acct,
      currency_iso: lock.quote_ccy_iso,
      debit_minor: quote_minor,
      credit_minor: 0,
      valid_at_sec: valid_at_sec,
      recorded_at_sec: recorded_at_sec,
      supersedes_journal_id: 0
    }
    bind leg4 = BitemporalLeg {
      journal_id: journal_id,
      account_id: dst_acct,
      currency_iso: lock.quote_ccy_iso,
      debit_minor: 0,
      credit_minor: quote_minor,
      valid_at_sec: valid_at_sec,
      recorded_at_sec: recorded_at_sec,
      supersedes_journal_id: 0
    }
    bind leg5 = BitemporalLeg {
      journal_id: journal_id,
      account_id: dust_acct,
      currency_iso: lock.quote_ccy_iso,
      debit_minor: 0,
      credit_minor: 0,
      valid_at_sec: valid_at_sec,
      recorded_at_sec: recorded_at_sec,
      supersedes_journal_id: 0
    }

    keep base_zero_sum: leg1.debit_minor + leg2.debit_minor == leg1.credit_minor + leg2.credit_minor
    keep quote_zero_sum: leg3.debit_minor + leg4.debit_minor == leg3.credit_minor + leg4.credit_minor
    keep exact_dust_accounting: quote_minor * scale + dust_num == gross_scaled

    bind batch = FxSettlementBatch {
      base_customer_debit: leg1,
      base_clearing_credit: leg2,
      quote_clearing_debit: leg3,
      quote_recipient_credit: leg4,
      quote_dust_leg: leg5,
      converted_minor: quote_minor,
      dust_remainder_num: dust_num
    }
    outcome_ok(batch, 0)
  }
}

/// Pure Zone A 4-class break classifier for 3-way reconciliation.
fn classify_recon_break(
  internal_minor: I128,
  gateway_minor: I128,
  bank_minor: I128,
  age_days: I64,
  sla_days: I64
) -> ReconBreak {
  always non_neg_age: age_days >= 0
  always pos_sla: sla_days > 0
  when internal_minor == gateway_minor && gateway_minor == bank_minor {
    ReconBreak.Matched
  } else when internal_minor == gateway_minor && bank_minor == 0 {
    when age_days <= sla_days {
      ReconBreak.TimingInTransit
    } else {
      ReconBreak.UnexplainedDrift
    }
  } else when gateway_minor == internal_minor * 2 && bank_minor == gateway_minor {
    ReconBreak.DuplicateCharge
  } else when internal_minor > 0 && bank_minor < 0 {
    ReconBreak.SilentReversal
  } else {
    ReconBreak.UnexplainedDrift
  }
}

/// Zone B atomic ledger commit and fenced outbox enqueue under Serializable isolation.
fn commit_and_dispatch_fx(
  tx_port: TxPort,
  journal_port: JournalPort,
  outbox_port: OutboxPort,
  batch: FxSettlementBatch,
  rec: OutboxRecord,
  fence: OutboxFence,
  tier: RailIdempotencyTier,
  now_ms: I64,
  deadline_ms: I64
) -> Outcome4<TxOutcome, I64> by TxPort, JournalPort, OutboxPort {
  always valid_deadline: now_ms < deadline_ms
  always positive_epoch: fence.worker_epoch > 0

  bind tx = tx_port.begin_tx(3, deadline_ms)
  bind appended = journal_port.append_fx_batch(tx, batch)
  when appended.tag != 0 {
    bind aborted = tx_port.abort_tx(tx)
    outcome_fail(aborted, appended.code, appended.code)
  } else {
    bind enqueued = outbox_port.enqueue(rec)
    when !enqueued {
      bind aborted = tx_port.abort_tx(tx)
      outcome_fail(aborted, 5002, 5002)
    } else {
      bind committed = commit_scope(tx, now_ms)
      bind _ = match tier {
        RailIdempotencyTier.OpaqueFailClosed -> outbox_port.mark_dead_letter(rec.record_id)
        _ -> {
          bind claimed = claim_record(rec, fence)
          bind _ = outbox_port.claim_dispatching(claimed.record_id, fence)
          true
        }
      }
      outcome_ok(committed, 0)
    }
  }
}
```

## 5. Verification Strategy and Wall 2 Proof-Tier Matrix

Gift maintains strict separation between Wall 1 (untrusted compiler and deterministic solvers) and Wall 2 (isolated verifier across `gift-tcb-core`, `gift-verdict-mux`, `gift-verifier`, and `12` domain microkernels enforcing Wall-2 hard security invariants: `0` external deps, `#![no_std]` across all 14 library crates, `#![forbid(unsafe_code)]`, and `0` inline tests; zero arbitrary LOC/SLOC caps). All financial invariants in this specification reduce to existing Wall 2 mathematical primitives (`0b011 FARKAS_I256`, `0b111 RES_CONS`, `0b100 ANTI_TAUT`, `0b001 EQ_CHAIN`, `0b010 ADT_RULE`) with **zero** new Wall 2 crates or SLOC additions.

| Financial Property | Zone | Wall 1 Solver Tier | Wall 2 Microkernel / Primitive | Recorded `v0.2.0` Assurance | Target `v1.0` Assurance |
| :--- | :---: | :--- | :--- | :--- | :--- |
| **Double-entry zero-sum conservation** (`base_zero_sum`, `quote_zero_sum`) | Zone A | Tier 1 in-process (`QF_IDL` / Octagon $W_{\max}=16$) | `gift-tcb-core` (`FARKAS_I256`, `RES_CONS`, `ANTI_TAUT`) + `gift-mk-src-za` | **Level 1 / T1** Lean abstract model + **Gate 1** `GFC3-v1` commitment check (`GAP-V3-01` tracks full VC lowering) | **Level 2** full SMT-to-`GFC3-v1` discharge (`Proven`) + **Level 3 / T3** extracted verifier |
| **Non-negative balance & CALM shard quota conservation** | Zone A | Tier 1 in-process (`QF_IDL` / Octagon) | `gift-tcb-core` (`FARKAS_I256`, `RES_CONS`) + `gift-mk-memir` (zero `CowClone`) | **Level 1 / T1** Lean model + `UpqVm` differential check | **Level 2** (`Proven`) across Gates 0–3 |
| **FX quote-lock epoch validity & rounding decomposition** | Zone A | Tier 1 (`QF_IDL` linear epoch checks); Tier 2 (Z3/cvc5 + `carcara` for scaled integer division) | `gift-tcb-core` (`FARKAS_I256`, `EQ_CHAIN`, `ANTI_TAUT`) | **Level 1 / T1** abstract model + deterministic unit/property tests | **Level 2** (`Proven` for linear bounds; `Dst` / ghost-assisted `Proven` for nonlinear cross-rates) |
| **Linear hold/authorization single-use consumption** | Zone A/B | `gift-mem` (Brandner 64-Loan NLL + Place Trie) | `gift-mk-memir` (Gate 2 linear $\Box_1$ closure) | **Level 1 / T1** MVS-2A Lean proof + `gift-mk-memir` unit fixtures | **Level 2** (`Proven` wired end-to-end in Gate 2) |
| **Bitemporal schema evolution & wire compatibility** (`#N` tags, `#k: _` tombstones) | Zone A/B | `gift-typeck` + `GFCBOR1` canonical codec | `gift-mk-epoch-lens` (bidirectional lens conservation) | **Level 1 / T1** + **T0** wire-constant parity | **Level 2** (`Proven` via Gate 2 `epoch-lens`) |
| **PAN / HMAC key confidentiality & constant-time MAC** | Zone A | `gift-effect` taint analysis (`Secret<T>` non-interference) | `gift-mk-crypto-ct` (`Wall 2C v2` `G-CT-1..4` on `.text.gift_ct`) | **Level 1 / T1** IFC/TINI Lean model + `gift-mk-crypto-ct` fixtures | **Level 2** (`Proven` on hardware with `FEAT_DIT` / `DOITM` / `Zkt`; `Trust` on legacy CPUs) |
| **Outbox fence monotonicity & saga compensation** | Zone B | `gift-runtime` `PCT-d` deterministic concurrency (`d = 3`) + chaos injection | `gift-verdict-mux` (evidence lattice meet $\sqcap$, zero proof laundering) | **Level 1 / T1** CALM/MPST Lean model + `Dst` simulation | **Dst** (seeded `PCT-d` + `ddmin_dst` regressions; never laundered to `Proven`) |
| **PostgreSQL / TigerBeetle / ISO 20022 / SWIFT adapters** | Zone C | Schema canary (`Untrusted<T>` -> `verify()`) + `GFTREC01` shadow replay | Panic firewall + Wasm-Det / `gift-mk-mpk-x86` isolation | **Trust** (always bounded to `Trust` by evidence lattice) | **Trust** (permanently `Trust`; mitigated via 3-way reconciliation & contract tests) |

## 6. Honest Residual Risk Boundary

Formal verification proves that code satisfies its declared specification within a bounded mathematical and physical model; it cannot abolish fundamental computability, network, or physical-world limits. In accordance with Gift's Five Fundamental Laws (`Law 1`–`Law 5`) and Honest Boundaries (`HB-01`–`HB-08`), operators deploying D01 financial systems MUST account for five residual risk boundaries:

1. **Nonlinear Arithmetic and Complex Financial Models (`Law 1` / `HB-01`)**:
   - Double-entry conservation, fixed-scale rounding checks, and epoch bounds lie in decidable linear integer arithmetic (`QF_IDL` / `QF_LIA`). By contrast, multi-leg FX triangulation products, compound-interest curves, Black-Scholes/VaR risk models, and dynamic collateral haircuts can enter undecidable `QF_NIA`. Under deterministic `Op-Count`/`rlimit` budgets, Wall 1 fails closed (`Unknown` / `E-VER-NONLINEAR-UNPROVED`) rather than assuming `True`; such formulas require explicit scaled-integer reformulation, piecewise bounds, or `Dst` property testing without proof laundering.
2. **Specification-to-Regulation and Oracle Drift (`Law 3` / `HB-02`)**:
   - A verified ledger cannot detect a misstated business rule (for example, coding `HalfEven` where a jurisdiction mandates `HalfUp` for VAT) or silent external semantic drift (a correspondent bank altering ISO 20022 `camt.053` remittance semantics, a T+3 card chargeback, or off-ledger physical fraud). Gift mitigates this through `AntiTautologyWitness` (eliminating vacuous specs), `Untrusted<T>` ingress schema canaries, `GFTREC01` shadow replay, and automated 3-way streaming reconciliation (`std.reconcile`). Residual financial exposure remains bounded by the length of the reconciliation window and unmodeled off-ledger actors.
3. **Distributed Impossibilities: CAP, FLP, and Two Generals (`Law 5` / `HB-07`)**:
   - Under network partitions, strongly consistent (`Serializable`) ledger commits and cross-shard escrow rebalances sacrifice availability to preserve conservation (CAP). Conversely, CALM local shard reservations stay available during partitions only up to each shard's pre-allocated `local_quota_minor`. For external payment rails classified as `OpaqueFailClosed`, an in-flight network timeout cannot be resolved by software alone (Two Generals Problem) and MUST halt into `AmbiguousHalt` quarantine until bank statement reconciliation or operator confirmation resolves delivery status.
4. **Hardware, Storage Engine, and Supply-Chain TCB (`Law 4` / `HB-03`, `HB-06`, `HB-08`)**:
   - Wall 2 guarantees do not extend to DRAM bit flips, silent storage corruption inside PostgreSQL or TigerBeetle, compromised HSM firmware, OS kernel bugs, or microarchitectural transient-execution side channels (e.g., Spectre) beyond the `.text.gift_ct` program-counter model. Production deployments MUST combine Gift's `GFCBOR1` checksums and reproducible builds with ECC memory, authenticated database replication, hardware security modules (HSMs), and CPU data-independent timing (`FEAT_DIT` / `DOITM` / `Zkt`).
5. **Implementation Boundaries in the `v0.2.0` Baseline**:
   - As tracked in `OPEN_GAPS.md`, full source-contract VC lowering across Gates 2–4 (`GAP-V3-01`), live persistent backends for `gift-ops` (`GAP-V3-04`), and mechanical Level 3 / T3 Rust-to-Lean extraction of the executable compiler and verifier crates are active engineering milestones rather than completed `v0.2.0` guarantees. Production financial deployments on `v0.2.0` MUST treat Wall 2 Gate 1 checks as commitment verification paired with `UpqVm` differential testing and `Dst` simulation until `GAP-V3-01` closes. The [current trust boundary](../../TRUST_BOUNDARY.md) and [open engineering gaps](../../OPEN_GAPS.md) describe the scope of the current checkout.

## Cross-References and Architectural Anchors

- **Domain Architecture Atlas (`D01`–`D10`)**: [Domain Architecture Atlas](README.md)
- **Zero-Keyword Ten-Domain Closure Contract**: [RFC-004: World Industry Ten-Domain Closure](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **MECE Concept Boundary Constitution**: [RFC-005: MECE Concept Boundary Constitution](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Ten-Domain Visual Architecture Diagram**: [G29: World Ten-Industry Domains](../diagrams/mmd/G29_world_ten_industry_domains.mmd)
- **Normative Core & Verification Boundaries**: [Clean Spec v1.0](../../spec/README.md) · [Trust Boundary](../../TRUST_BOUNDARY.md) · [Open Gaps](../../OPEN_GAPS.md)
