# 14. God-Tier Zero-Downtime Online Schema, Typestate & In-Flight CPS Migration Calculus

> **Status**: Gift v1.0 Master Specification (M33 Lock)
> **Scope**: Pure Design Specification — Zero-Downtime Rolling Schema Evolution, Typestate Graph Evolution, In-Flight `PersistedCps<S>` Frame Evolution, Automated 3-Phase Zero-Lock Postgres DDL, and Formal Compatibility Verification.
> **Invariants Enforced**: **0 `@` attributes** (`TokenKind::At` banned via `E-SYN-NO-AT-ATTRS`), **0 new global keywords** (frozen 30 global reserved words), **0 arbitrary magic-number limits** (all batch/throttle/drain/lock budgets configured in `gift.toml [limits.migration]`), **+0 LOC to Wall 2 TCB** (all lenses and compatibility proofs lower to standard `GFC1 v2` / `GFI1 v2` artifacts).

---

## 1. Executive Architecture: The Rolling Evolution Problem & Cluster Window Invariant

Production distributed systems cannot stop the world to upgrade database schemas, state machines, or suspended durable workflows. During a rolling Kubernetes or bare-metal deployment from release `N` to release `N+1`, pods running old code (`N`) and new code (`N+1`) simultaneously read and mutate the same persistent `design` rows in Postgres, publish/consume the same `GFCBOR1` wire payloads, and claim/resume the same `GSP2` `PersistedCps<S>` durable workflow checkpoints.

Naive schema evolution fails in four orthogonal ways:
1. **Wire-Tag Drift & Clobbering**: N-1 pods deserialize a row written by N+1, silently drop unknown fields on write-back, or crash when a module refactor alters field hashes.
2. **Typestate Graph Skew**: N+1 introduces a new state or splits `Processing` into `Capturing | Settling`, causing N-1 pods to crash on an unknown `state_tag SMALLINT` or violate `spec` invariants.
3. **In-Flight CPS Stranding**: A durable workflow parked in `Db`/`std.durable` for days or months wakes up under a binary whose `frame_schema_hash` or control-flow cuts no longer match its persisted `GSP2` snapshot, violating **Axiom A2** (crash-recovery equivalence).
4. **Postgres Lock-Queue Pileups**: Naive `ALTER TABLE ... ADD COLUMN NOT NULL`, `ALTER COLUMN TYPE`, or non-concurrent `CREATE INDEX` acquires `ACCESS EXCLUSIVE` / `SHARE` locks on 100M-row tables, freezing production traffic.

### 1.1 The Cluster Window Invariant & `gift_schema_control`
Gift v1.0 enforces a single mathematical foundation across all four planes:

$$\text{LiveEpochs}(\text{Cluster}) \subseteq \{N, N+1\} \quad \text{(at most 2 adjacent schema epochs live concurrently)}$$

Cluster epoch state is coordinated in a single lightweight Postgres control table per service:

```sql
CREATE TABLE gift_schema_control (
  service_name        TEXT PRIMARY KEY,
  min_live_pod_epoch  BIGINT NOT NULL, -- minimum epoch across all healthy heartbeating pods
  active_write_epoch  BIGINT NOT NULL, -- highest epoch permitted to write new-epoch-only constructs
  min_stored_epoch    BIGINT NOT NULL, -- minimum data_epoch remaining in any aggregate/CPS table
  migration_phase     TEXT   NOT NULL  -- 'STEADY' | 'EXPAND' | 'BACKFILL' | 'CONTRACT'
                      CHECK (migration_phase IN ('STEADY', 'EXPAND', 'BACKFILL', 'CONTRACT')),
  updated_at          TIMESTAMPTZ NOT NULL
);
```

- **Strict Adjacent-Epoch Guard**: On startup, a pod at epoch `E` verifies `E <= min_live_pod_epoch + 1`. If `E > min_live_pod_epoch + 1`, the pod refuses readiness (`E-RT-EPOCH-SKIP-FORBIDDEN`) so a cluster can never accidentally span `{N, N+2}` without completing intermediate contracts.
- **3-Phase Rolling Lifecycle**:
  1. **`EXPAND` (Deploy `N+1` alongside `N`)**: Additive wire tags, nullable SQL columns, `CREATE INDEX CONCURRENTLY`, bidirectional `SchemaLens` / `StateLens` dual-write, and `v_prev` CPS drain handlers. Instant, lossless canary rollback to `N` is guaranteed at every instant during `EXPAND`.
  2. **`BACKFILL` (Once `min_live_pod_epoch >= N+1`)**: All `N` pods have drained. Epoch-gated new states/precision activate atomically. Keyset `FOR UPDATE SKIP LOCKED` background workers migrate cold rows (`data_epoch < N+1`) and validate `NOT VALID` constraints.
  3. **`CONTRACT` (Once `min_stored_epoch >= N+1`)**: Zero rows remain at epoch `N`. Dual-writes cease, retired tags become `#N: _` tombstones, legacy columns/indexes drop concurrently, and `v_prev` CPS handlers are pruned.

---

## 2. `design` Field Evolution, Wire Identity & `schema.lock`

Gift v1.0 unifies data modeling and wire persistence across **3 opt-in wire-identity tiers**, preserving zero-ceremony ergonomics for internal code while guaranteeing cryptographic stability for persistent `design` aggregates and external contracts.

### 2.1 The 3-Tier Wire Tag Hierarchy (`GFCBOR1` RFC 8949 §4.2 CDE)

| Tier | Scope | Surface Syntax | Wire Key on `GFCBOR1` | Stability & Evolution Guarantee |
| :--- | :--- | :--- | :--- | :--- |
| **Tier 1** | Ephemeral / in-memory `type` | `amount: Money<Usd>` | None (never serialized to DB/wire) | Free refactor; compiler rejects persistence without Tier 2/3 (`E-WIRE-UNTAGGED-PERSIST`). |
| **Tier 2** | Default persistent `design` / wire `type` | `amount: Money<Usd>` or `total as "amount": Money<Usd>` | Deterministic 64-bit integer derived from local `wire_name` via `GIFT:FIELD:V2` | **File/module moves never break DB rows.** Field renames preserve wire identity via `as "old_wire_name"`. Locked in `schema.lock`. |
| **Tier 3** | Compact / explicit persistent `design` & external contracts | `amount: Money<Usd> #1` | Compact positive CBOR uint `1` (`1..=65535`) | Smallest wire footprint; explicit `#N` immunity to renames; immutable once committed to `schema.lock`. |

### 2.2 Local `wire_name` BLAKE3 Hash (`GIFT:FIELD:V2`)
Per the M32 Hostile Panel Lock (Rich Hickey), Tier 2 field tags MUST NEVER include file paths, module paths, or package names in their hash input. Moving `order.gift` from `src/billing/order.gift` to `src/commerce/order.gift` produces the **exact same wire tag**:

$$\text{wire\_tag}_{T2}(\text{field}) = \text{u64\_le}\!\left(\text{BLAKE3}\!\left(\texttt{"GIFT:FIELD:V2\textbackslash 0"} \parallel \text{utf8}(\text{wire\_name})\right)[0..8]\right) \mathbin{|} 2^{63}$$

- Setting the MSB (`| 2^63`) partitions Tier 2 auto-hash keys (`[2^63, 2^64 - 1]`) completely from Tier 3 explicit integer tags (`[1, 2^63 - 1]`), making cross-tier collisions mathematically impossible.
- **Collision Detection**: Within any single `design` or record `type`, `gift check` verifies that all Tier 2 and Tier 3 tags are pairwise distinct (`E-WIRE-TAG-COLLISION`).
- **Wire-Preserving Renames**: Writing `gross_amount as "amount": Money<Usd>` changes the Gift identifier to `gross_amount` while keeping `wire_name = "amount"`, yielding identical `wire_tag` bytes on disk and zero migration cost.

### 2.3 Tombstones (`#N: _` and `_ as "name"`)
When a field is retired during `CONTRACT`, its wire tag MUST be permanently reserved so a future release never reuses the slot with an incompatible type:

```gift
export design Order(id: OrderId) in Db {
  customer_id: CustomerId #1
  #2: _                        // Tier 3 single-tag tombstone (formerly legacy_discount)
  #3..=4: _                    // Tier 3 contiguous range tombstone
  _ as "legacy_promo_code"     // Tier 2 wire_name tombstone
  var total: Money<Usd> #5
}
```

- Reusing a tombstoned `#N` or `wire_name` fails compilation immediately with `E-COMPAT-TAG-REUSE`.
- Dropping a field directly without a prior `EXPAND`/`BACKFILL` cycle and without leaving a tombstone fails `gift check --compat` with `E-COMPAT-PREMATURE-DROP`.

### 2.4 Zone B `UnknownFieldsTail` (Lossless N-1 Read-Modify-Write)
In a mixed `{N, N+1}` cluster, an `N+1` pod may write a new optional field `#7: priority` to an `Order` row. Moments later, an `N` pod loads that same `Order`, executes an `on` transition, and writes it back.

To prevent `N` from silently clobbering `#7`:
1. **Strict Zone Isolation**: Zone A `core_m0` (`step`, `step_slice`, `step_in_place`) NEVER sees unknown fields—preserving zero-alloc, fixed-size `State` structs and +0 LOC to Wall 2.
2. **Zone B Host Envelope**: When `SqlxAdapter` decodes `state_cbor` (`GFCBOR1`), any CBOR map entries whose keys are unrecognized by the current binary's schema are captured verbatim in a canonical sorted `UnknownFieldsTail(Bytes)` attached to the Zone B `RowEnvelope` (outside `core_m0`).
3. **Lossless Re-Serialization**: On `StepDecision::Commit`, `SqlxAdapter` merges the updated Zone A `State` fields with `UnknownFieldsTail` (rejecting any key collision) and re-emits canonical RFC 8949 §4.2 CDE `GFCBOR1` bytes.
4. **Row Envelope & `writer_epoch` Disambiguation**:
   Every persistent `design` table stores:
   `(tenant_id, entity_id, data_epoch, writer_epoch, state_tag, version, state_cbor, updated_at)`.
   - `data_epoch`: Highest epoch for which all fields in `state_cbor` have been canonically populated.
   - `writer_epoch`: Epoch of the pod that executed the *most recent* write.
   - **Stale-Mirror Rule**: If an `N+1` pod reads a row where `writer_epoch == N` (meaning an `N` pod mutated legacy tags after `N+1` had previously written new tags), `N+1` **discards** the stale `N+1`-only tags and re-derives them via `SchemaLens.upcast` from the authoritative `N` tags before entering `core_m0`. Conversely, during `EXPAND`, `N+1` dual-writes both `New` tags and `SchemaLens.downcast(New)` legacy tags so `N` always reads consistent data and instant canary rollback is 100% lossless.

### 2.5 Bidirectional `SchemaLens<Old, New>` (Zero `@`, Zero New Keywords)
Complex field evolutions—splitting `full_name` into `(first_name, last_name)`, widening `Decimal<2>` to `Decimal<4>`, or changing a coupled invariant—cannot be solved by additive defaults alone. Gift v1.0 expresses lenses using the existing `handle` and `spec` constructs (`std.schema`):

```gift
use std.schema.SchemaLens

export coherent handle for SchemaLens<OrderV1, OrderV2> {
  fn upcast(old: OrderV1) -> OrderV2 { ... }
  fn downcast(new: OrderV2) -> OrderV1 { ... }
  // Optional: active while min_live_pod_epoch < N+1 for lossy transforms (e.g. Decimal<4> -> Decimal<2>)
  fn guard_while_rolling(new: OrderV2) -> Bool { true }
}

spec OrderLensLaws for SchemaLens<OrderV1, OrderV2> {
  must forall old: OrderV1. downcast(upcast(old)) == old by smt
  must forall new: OrderV2. guard_while_rolling(new) ==> upcast(downcast(new)) == new by smt
  must forall old: OrderV1. OrderV1.invariants(old) ==> OrderV2.invariants(upcast(old)) by smt
  must forall new: OrderV2. OrderV2.invariants(new) ==> OrderV1.invariants(downcast(new)) by smt
}
```

- **SMT Proof Obligations (`gift-verify`)**:
  1. **GetPut**: `downcast(upcast(old)) == old` (round-trip from `N` through `N+1` back to `N` is exact).
  2. **PutGet / Lossy Precision Guard**: Either `upcast(downcast(new)) == new` unconditionally, OR `guard_while_rolling(new)` restricts `N+1` writes while `min_live_pod_epoch < N+1` (e.g., disallowing sub-cent `Decimal<4>` values until all `N` pods drain, then activating sub-cent precision atomically at `BACKFILL`).
  3. **Invariant Preservation**: Both directions preserve all `spec` `must` / `conserves` laws of their target epoch.
- **Zone A Purity**: `upcast`, `downcast`, and `guard_while_rolling` must have `with []` (pure Zone A total functions), so they execute deterministically in `gift-verify`, `core_m0` tests, and `SqlxAdapter` without I/O.

### 2.6 `schema.lock`, `GFI1 v2` & `E-WIRE-SCHEMA-DRIFT`
Every workspace commits a canonical, human-diffable `schema.lock` (TOML) at the repository root alongside `gift.lock`. It mirrors `GFI1 v2` Section `0x0005` (`SCHEMA_WIRE_MANIFEST`) and binds:
- `schema_compat_hash`: SHA-256 (`[u8; 32]`, 64 hex chars) over the canonical sorted manifest (used by Wall 2 and `GFI1 v2`), and its truncated 64-bit prefix `schema_fp64` embedded in every 12B `GCB1` frame header.
- Every persistent `design`: `epoch`, `table_name`, `fields` (`ident`, `wire_name`, `wire_tag`, `type_sig`, `nullable`, `status: active | tombstoned`), `states` (`name`, `state_tag`, `payload_fields`, `outgoing_edges`, `status: active | retiring | archived | tombstoned`), `unique_constraints`, and `indexes`.
- Every durable `PersistedCps` workflow: `workflow_id`, `epoch`, `frame_schema_hash` (`BLAKE3("GIFT:CPS:FRAME:V2\0" || ...)`), `cut_points`, and `compensate_signatures`.

**`E-WIRE-SCHEMA-DRIFT`**: On every `gift build` and `gift check`, the compiler recomputes the live `SchemaWireManifest` from source ASTs and compares it against `schema.lock`. Any unacknowledged change (renamed field without `as "..."`, altered type, modified state tag, or unrecorded CPS frame change) immediately fails with `E-WIRE-SCHEMA-DRIFT`, directing the engineer to either fix the accidental drift or run `gift check --compat --against schema.lock` followed by `gift schema lock --update`.

---

## 3. Typestate `states { ... }` Graph Evolution Under N-1 / N+1 Rolling Deploys

First-class typestate graphs inside `design` (`states { ... }`) compile to a flat Zone A tagged union and a Postgres `state_tag SMALLINT NOT NULL` column (`1..=32767`; `0` reserved invalid). Evolving the state graph under live `{N, N+1}` traffic requires strict wire-identity and transition-graph laws.

### 3.1 State Wire Identity (`state_tag SMALLINT`)
- **Explicit Tier 3 State Tags**: `Draft #1 -> Paid | Cancelled` assigns `state_tag = 1` permanently.
- **Auto-Assigned Tier 2 State Tags**: Omitting `#N` assigns the next monotonically increasing `SMALLINT` recorded in `schema.lock` (and preserved across renames via `PendingAuth as "Draft"`). State names are never hashed into `SMALLINT` because 16-bit hashes collide too easily; `schema.lock` is the single source of truth for auto-assigned `state_tag`s.
- **Tombstoned State Tags**: `#N: _` inside `states { ... }` permanently retires `state_tag = N`.

### 3.2 Adding a New State or New Transition Edge

| Graph Change | Compatibility Class | N-1 / N+1 Rolling Rules |
| :--- | :--- | :--- |
| **Add edge `A -> B`** (both `A`, `B` exist in `N`, unchanged payload & `must` laws) | `SAFE_ROLLING` | Safe in 1 release. `N` pods already decode `B` and validate `B`'s invariants; `N+1` pods simply gain a new transition into `B`. |
| **Add edge `A -> B`** (strengthens or alters `B`'s `must` invariants) | `REQUIRES_EPOCH_GATE` | `N+1` must gate the new transition behind `min_live_pod_epoch >= N+1` (or prove via SMT that `B_N1` implies `B_N`). |
| **Add new state `S_new #k`** | `REQUIRES_EPOCH_GATE` (or `REQUIRES_BIDIR_LENS`) | **Rule**: An `N` pod will fail to decode `state_tag = k` (`E-RT-UNKNOWN-STATE-TAG`). Therefore, during `EXPAND` (`min_live_pod_epoch < N+1`), `N+1` pods MUST EITHER: **(a) Epoch-Gate Entry** (all `on ... -> S_new` transitions are gated by the runtime epoch fence until `min_live_pod_epoch >= N+1`, returning a typed retryable error or remaining on the `N` path), OR **(b) Provide a `StateLens` Downcast** projecting `S_new` onto an existing `N` state while persisting `S_new`'s extra discriminant in `UnknownFieldsTail`. |

### 3.3 Splitting One State into Two (`Processing -> Capturing | Settling`) & Merging Two States into One

#### Case A: State Split (`Processing #2` -> `Capturing #5` | `Settling #6`)
Splitting a single state into two finer-grained states is a **3-release Expand-Backfill-Contract** operation:

1. **Release `N+1` (`EXPAND`)**:
   - Declare `Capturing #5` and `Settling #6` alongside `Processing #2` (which remains in `states` during `EXPAND` as a rolling-compat bridge) and declare a `coherent handle for StateLens<OrderV1, OrderV2>` mapping:
     - `upcast(Processing { p })`: deterministic predicate partitions into `.Capturing { ... }` or `.Settling { ... }`.
     - `downcast(.Capturing { c })` / `downcast(.Settling { s })`: projects back to `.Processing { ... }` plus a hidden sub-state tag in `UnknownFieldsTail` (`#65500: 5 | 6`).
   - **Dual-Write Wire Behavior during `EXPAND`**: While `min_live_pod_epoch < N+1`, `N+1` writes `state_tag = 2` (`Processing`) to Postgres alongside the `StateLens` sub-tag in `state_cbor`. Thus `N` pods continue reading `state_tag = 2` without error, and `N+1` pods reconstruct `Capturing` vs `Settling` losslessly.
   - If an `N` pod mutates the row (`writer_epoch == N`), `N+1` sees `writer_epoch == N`, ignores the stale sub-tag, and re-runs `StateLens.upcast`.
2. **Release `N+1` -> `BACKFILL` (once `min_live_pod_epoch >= N+1`)**:
   - `active_write_epoch` advances to `N+1`. New writes emit native `state_tag = 5` (`Capturing`) or `state_tag = 6` (`Settling`).
   - Background `SKIP LOCKED` backfill scans `WHERE state_tag = 2` (using the partial index) and rewrites every row to `state_tag IN (5, 6)` with `data_epoch = N+1`.
3. **Release `N+2` (`CONTRACT`, once `min_stored_epoch >= N+1` and `COUNT(*) WHERE state_tag = 2 == 0`)**:
   - Remove `Processing`, replace with `#2: _` tombstone inside `states { ... }`, and delete `StateLens<OrderV1, OrderV2>`.

#### Case B: State Merge (`Capturing #5 | Settling #6` -> `Processing #7`)
Merging two states is the exact dual of splitting:
- **Release `N+1` (`EXPAND`)**: Introduce `Processing #7` with `StateLens` (`upcast` maps both `#5` and `#6` to `#7`, recording `origin_substate: U8` in `UnknownFieldsTail` or a temporary optional field so `downcast` can restore `#5` or `#6` for `N` pods). While `min_live_pod_epoch < N+1`, `N+1` writes `state_tag = 5 | 6` per `downcast`.
- **`BACKFILL`**: Once `min_live_pod_epoch >= N+1`, write native `state_tag = 7` and backfill `WHERE state_tag IN (5, 6)`.
- **Release `N+2` (`CONTRACT`)**: Tombstone `#5: _` and `#6: _`.

#### `P2.5` Static Graph Verification Across Epochs
During `EXPAND`, `P2.5` $O(V+E)$ reachability (`E-STATE-UNREACHABLE`) and deadlock-freedom (`E-STATE-DEAD-END`) verify both the active `N+1` graph and the `StateLens`-projected `N` graph, ensuring neither epoch introduces unreachable cycles or unintended dead ends.

### 3.4 Retiring / Archiving a State Without Breaking Historical Rows or Active Queries
Production tables retain historical rows (for compliance, audits, or analytics) for years. Gift v1.0 distinguishes **Archiving (Read-Only Retention)** from **Hard Tombstoning (Deletion)**:

1. **Archiving a State (Historical Rows Exist)**:
   - Remove all incoming transition edges to the retired state (`LegacyManualReview #4`), leaving it as a terminal node with an explicit empty edge set (`LegacyManualReview #4 {}`) and zero `on ... -> LegacyManualReview` handlers.
   - `P2.5` permits a zero-in-degree terminal state **iff** `schema.lock` confirms it existed in epoch `<= N` (marking it `status = "archived"` in `schema.lock`).
   - **Query & Typestate Safety**:
     - Active operational loads like `Order.load<Paid>(id)?` filter `WHERE state_tag = 2` at Postgres decode—archived rows (`state_tag = 4`) are cleanly excluded at zero cost.
     - Existential loads (`Order.load(id)?` returning `Order<_>`) and analytical `RelPlan` / DuckDB queries still decode `LegacyManualReview #4` safely, and exhaustive `match order.state` forces callers to handle (or explicitly ignore) archived rows rather than crashing at runtime.
2. **Hard Tombstoning (`#4: _`)**:
   - Permitted ONLY during `CONTRACT` when `gift migrate verify-empty --design Order --state-tag 4` proves `COUNT(*) WHERE state_tag = 4 == 0` (e.g., all rows were migrated via `StateLens` or purged past retention). Otherwise `gift migrate apply --phase contract` refuses with `E-COMPAT-STATE-RETIRE-NONEMPTY`.

### 3.5 Changing Payload Fields on a State
State payloads (e.g., `Paid { paid_at: WallTime #1, tx_id: TxId #2 }`) obey the exact same 3-tier wire-tag and lens calculus as top-level `design` fields:
- **Adding an optional/defaulted field** (`receipt_url: Str<256>? = None #3`): `SAFE_ROLLING` in 1 release; `N` pods preserve `#3` in `UnknownFieldsTail`.
- **Adding a required field** (`settled_at: WallTime #3`): `REQUIRES_BIDIR_LENS` (`SchemaLens` derives default on `upcast` from `N` rows, drops on `downcast` during `EXPAND`, backfills during `BACKFILL`).
- **Renaming a payload field** (`payment_tx_id as "tx_id": TxId #2`): `SAFE_ROLLING` (zero wire change).
- **Multi-Source Transition Field Intersection**: For `on refund(...) from Paid | Shipped -> Refunded`, the compiler computes the field intersection across `Paid` and `Shipped` in the *target* epoch (`N+1`). If a field is renamed on `Paid` without renaming on `Shipped`, the intersection shrinks statically at compile time (`E-STATE-PAYLOAD-FIELD-MISSING`)—never at runtime.

---

## 4. In-Flight `PersistedCps<S>` Frame Evolution (`GSP2`)

Durable workflows (`std.durable`) suspend across hours, days, or months as `PersistedCps<S>` snapshots in `GSP2` format. Changing workflow code across rolling deploys must never corrupt suspended frames or violate **Axiom A2** (crash-recovery bisimulation).

### 4.1 `PersistedCps<S>` Wire Envelope (`GSP2`)
Every persisted continuation snapshot carries a self-describing, position-independent envelope:

```text
PersistedCps<S> (GSP2):
  epoch:             U64        -- workflow schema epoch at checkpoint creation
  frame_schema_hash: [U8; 32]   -- BLAKE3("GIFT:CPS:FRAME:V2\0" || canonical_cfg_and_locals)
  fence_token:       U64        -- monotonic storage FencingToken (BIGSERIAL / Raft term+index)
  workflow_id:       Str<64>
  tenant_id:         TenantId
  pinned_flags:      Bytes      -- Zone B CpsFrameHeader.pinned_flags (std.flags eval_pinned)
  compensate_stack:  Vec<CompensateFrame { epoch: U64, action_id: Str<64>, args_cbor: Bytes }>
  state_name:        Str<64>    -- string/tag discriminant (ZERO positional integer enum tags)
  locals_cbor:       Bytes      -- GFCBOR1 map of live locals at the yield point
```

### 4.2 3-Tier Compile-Time CPS Classifier (`gift-check` L1)
Comparing a durable workflow's compiled CPS state machine against `schema.lock` classifies every change into exactly one of three tiers:

| Tier | Structural Condition | Runtime Mechanism | User Authoring Required |
| :--- | :--- | :--- | :--- |
| **Tier I: Additive Frame Data** | Identical yield/control-cut CFG, identical `compensate` structure, unchanged `must` invariants; only trailing optional/defaulted locals or unreachable new yield points added. | Automatic zero-ceremony upcast (`From<Frame_N> for Frame_N1`) on resume. | **None** (100% automatic). |
| **Tier II: Breaking Frame Data (Same Control Cut)** | Identical yield/control-cut CFG, but live locals at a yield point were renamed (without `as`), split, merged, or type-widened. | Pure, total `coherent handle for CpsMigration<W_N, W_N1>` (`fn upcast`), verified by `gift-verify` to perform zero `E2` effects and preserve Zone A `must` invariants. | `handle for CpsMigration<...>` + `spec` invariant proof. |
| **Tier III: Control-Cut, Compensation, or Invariant Change** | Added/removed/reordered `E2` step, altered `compensate` block, or strengthened Zone A `must` invariant. | **Bounded Version-Pinned Drain**: `N+1` binary embeds retained `v_prev` handler for epoch `N` until `drain_ttl` expires; workers advertise `supported_epochs` in lease claims (`N` workers never claim `epoch > N`). | `v_prev` retention (automatic via `schema.lock` snapshot) + `cutover` handler if workflow can exceed `drain_ttl`. |

### 4.3 Long-Lived Workflow Drain Deadlock Prevention (`CpsMigration` Cutover)
If a Tier III workflow contains a `sleep`, `timeout`, or human-in-the-loop `await` whose upper bound can exceed `drain_ttl` (configured in `gift.toml [limits.migration]`), waiting forever for epoch `N` instances to drain would deadlock future deploys (`{N, N+1}` window ceiling).

`gift check --compat` statically detects any durable workflow with unbounded waits or `timeout > drain_ttl` (or configured `long_lived = true` in `[limits.migration.workflows.<Name>]`) and **rejects** a Tier III deploy (`E-COMPAT-CPS-LONGLIVED-NO-CUTOVER`) unless a `coherent handle for CpsMigration<W_N, W_N1>` provides a total `cutover` function:

```gift
use std.durable.{CpsMigration, MigrateOutcome}

export coherent handle for CpsMigration<CheckoutV1, CheckoutV2> {
  fn cutover(old: CheckoutV1) -> MigrateOutcome<CheckoutV2> {
    match old {
      .AwaitPayment { order_id, amount } => .Upcast(CheckoutV2.AwaitCapture {
        order_id: order_id,
        amount: amount,
        capture_attempt: 0,
      })
      .LegacyManualHold { .. } => .CompensateAndRestart
      _ => .Quarantine("unsupported_v1_state")
    }
  }
}
```

`MigrateOutcome<W_N1>` has strictly 3 sound outcomes:
1. **`.Upcast(new_frame)`**: Allowed **iff** `gift-verify` proves `new_frame` satisfies all Zone A `must` invariants of `W_N1` at the target cut point.
2. **`.CompensateAndRestart`**: Unwinds the workflow's self-contained `compensate_stack` in LIFO order using the retained L4 `CompensateRegistry` (under `[limits.saga]` budget), then restarts the workflow cleanly at epoch `N+1`.
3. **`.Quarantine(reason)`**: Parks the workflow in a typed operator-visible DLQ (`gift_cps_quarantine`) with full `GFAUDIT1` trace—never silently corrupting state or violating `must`.

Once `drain_ttl` expires, any remaining epoch `N` snapshots execute `cutover` atomically under their `fence_token`, allowing `min_stored_epoch` to advance to `N+1` and `v_prev` handlers to be retired.

### 4.4 Preserving Axiom A2 Crash-Equivalence Across Epochs
**Theorem (Cross-Epoch Axiom A2 Preservation)**: Let $\mathcal{E}$ be any execution of workflow $W$ spanning epochs $\{N, N+1\}$ with arbitrary process crashes, lease expirations, and `EXPAND -> BACKFILL -> CONTRACT` transitions. Then $\mathcal{E}$ is observationally bisimilar (up to internal retry stuttering) to a crash-free execution of $W$ under the following 4 runtime invariants:
1. **Atomic Frame + Outbox Commit**: Every `upcast`, `cutover`, or step commit updates `PersistedCps<S>` and enqueues `E2.Outbox` (`PENDING`) in a **single ACID Postgres transaction** guarded by `WHERE workflow_id = $1 AND fence_token = $2`.
2. **Immutable Compensation Registry**: Completed epoch `N` steps push self-contained `CompensateFrame { epoch, action_id, args_cbor }` entries. Even if a workflow upcasts to `N+1` and subsequently fails, LIFO unwinding invokes the exact epoch-`N` compensation handler from the retained L4 `CompensateRegistry`—never misinterpreting `N` args with `N+1` logic.
3. **Fenced `DISPATCHING` Recovery**: If a crash occurs mid-E2 dispatch during a rolling deploy, recovery respects the 3-way E2 classification (`IdempotentE2` retries with `<workflow_id>:<epoch>:<step_seq>`, `ReconcilableE2` calls `reconcile(client_ref)` first, `OpaqueNonIdempotentE2` halts into `AmbiguousHalt`).
4. **Capability Re-Validation on Resume**: On every resume (whether `v_prev` or upcasted `N+1`), `DurableLease<Role, Tenant>` is re-validated against the active `Tenant` brand `'t` and `Session<Role>` policy before executing user code.

---

## 5. Automated 3-Phase Zero-Lock Postgres DDL & Materialized Index Evolution

`gift migrate plan` deterministically compiles the diff between `schema.lock` (epoch `N`) and the current workspace (epoch `N+1`) into a verified 3-phase Postgres DDL & backfill plan.

### 5.1 Canonical Persistent `design` Table Layout
Every `design D(id: Id) in Db` maps to a canonical Postgres table with mandatory RLS and materialized query columns:

```sql
CREATE TABLE gift_order (
  tenant_id     UUID        NOT NULL,
  entity_id     TEXT        NOT NULL,
  data_epoch    BIGINT      NOT NULL,
  writer_epoch  BIGINT      NOT NULL,
  state_tag     SMALLINT    NOT NULL,
  version       BIGINT      NOT NULL,
  state_cbor    BYTEA       NOT NULL,
  updated_at    TIMESTAMPTZ NOT NULL,
  -- Auto-materialized columns from `spec unique` and `[storage.Order.indexes]`:
  u_idempotency_key TEXT,
  idx_customer_id   TEXT,
  PRIMARY KEY (tenant_id, entity_id)
);
ALTER TABLE gift_order ENABLE ROW LEVEL SECURITY;
ALTER TABLE gift_order FORCE ROW LEVEL SECURITY;
```

- **Explicit Column Lists Only**: Generated `SqlxAdapter` queries NEVER emit `SELECT *`; every query enumerates exact columns for its epoch so adding or dropping columns in `EXPAND`/`CONTRACT` never breaks prepared statements or binary row decoders.
- **Materialized `spec unique` & `[storage.<D>.indexes]`**: Per M32 Track 10 (Rich Hickey), `spec unique` clauses and `[storage.<D>.indexes]` entries in `gift.toml` automatically materialize typed SQL columns (`u_*` / `idx_*`) alongside `state_cbor`, updated atomically inside the same `UPDATE`/`INSERT` statement.

### 5.2 The 3-Phase Zero-Lock DDL State Machine

#### Phase 1: `EXPAND` (Safe While `N` and `N+1` Coexist)
Executed via `gift migrate apply --phase expand` **before** rolling out `N+1` pods:
1. **Lock-Timeout Wrapper**: Every metadata DDL statement runs inside a retry loop configured by `gift.toml [limits.migration]` (`lock_timeout_ms`, `lock_retry_max`, `lock_retry_backoff_ms`). If a lock cannot be acquired within `lock_timeout_ms`, Postgres aborts the DDL cleanly without blocking queued queries, and `gift migrate` backs off and retries.
2. **Additive Columns**: `ALTER TABLE gift_order ADD COLUMN idx_priority SMALLINT NULL;` (instant metadata-only operation in Postgres 11+; never `NOT NULL` in Phase 1).
3. **Concurrent Indexes**: Executed strictly outside explicit `BEGIN`/`COMMIT` transaction blocks:
   - `CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_order_priority ON gift_order (tenant_id, idx_priority, updated_at);`
   - `CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS uq_order_ext_ref ON gift_order (tenant_id, u_ext_ref) WHERE u_ext_ref IS NOT NULL;`
   - **Backfill Partial Index**: `CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_order_backfill_e2 ON gift_order (tenant_id, entity_id) WHERE data_epoch < 2;` (keeps backfill scans $O(\text{remaining})$ instead of full-table sequential scans).
4. **Deploy `N+1` Pods**: `N+1` dual-writes both legacy and new `state_cbor` tags, `state_tag`, and materialized `u_*`/`idx_*` columns.

#### Phase 2: `BACKFILL` (Safe Once `min_live_pod_epoch >= N+1`)
Executed via `gift migrate apply --phase backfill` after all `N` pods terminate:
1. **Pre-Condition Check**: Verifies `gift_schema_control.min_live_pod_epoch >= N+1`. Advances `active_write_epoch = N+1` and `migration_phase = 'BACKFILL'`.
2. **Keyset `FOR UPDATE SKIP LOCKED` Chunked Backfill**:
   - Workers claim batches of `backfill_batch_size` rows using the partial index (`WHERE data_epoch < N+1 AND (tenant_id, entity_id) > ($last_t, $last_id) ORDER BY tenant_id, entity_id LIMIT $batch FOR UPDATE SKIP LOCKED`).
   - **RLS Compliance**: Background workers escalate per-row strictly via `SystemCap<BackfillJob>.scope_tenant(row.tenant_id)` (HC-06), preserving `FORCE ROW LEVEL SECURITY` with zero superuser bypass.
   - **Adaptive Throttling**: Before each batch, the worker checks `pg_stat_replication` lag (`<= max_replica_lag_ms`) and `pg_stat_user_tables.n_dead_tup / n_live_tup` (`<= max_dead_tuple_ratio`, pausing for autovacuum if exceeded). Progress checkpoints to `gift_backfill_jobs (job_id, table_name, target_epoch, last_tenant_id, last_entity_id, rows_migrated, status)`.
   - **Lazy On-Read Synergy**: Any hot row touched by live traffic is upgraded inline on write (`data_epoch = N+1`), automatically dropping out of the partial backfill index and reducing background I/O.
3. **Zero-Lock `NOT NULL` Promotion (Postgres 12+ Scan-Free Protocol)**:
   - Step 2a: `ALTER TABLE gift_order ADD CONSTRAINT chk_priority_nn CHECK (idx_priority IS NOT NULL) NOT VALID;` (brief `SHARE UPDATE EXCLUSIVE`, zero read/write block).
   - Step 2b: `ALTER TABLE gift_order VALIDATE CONSTRAINT chk_priority_nn;` (`SHARE UPDATE EXCLUSIVE` only; concurrent reads and writes proceed unimpeded).
   - Step 2c: `ALTER TABLE gift_order ALTER COLUMN idx_priority SET NOT NULL;` (instant metadata-only because Postgres 12+ verifies the valid `CHECK` constraint without a table scan).
   - Step 2d: `ALTER TABLE gift_order DROP CONSTRAINT chk_priority_nn;`.
4. **Completion**: Once `SELECT 1 FROM gift_order WHERE data_epoch < N+1 LIMIT 1` returns 0 rows, `gift_schema_control.min_stored_epoch` advances to `N+1`.

#### Phase 3: `CONTRACT` (Safe Once `min_stored_epoch >= N+1`)
Executed via `gift migrate apply --phase contract` alongside Release `N+2`:
1. **Pre-Condition Check**: Verifies `min_stored_epoch >= N+1`, all `gift_backfill_jobs` are `COMPLETED`, and zero rows hold any state tag being hard-tombstoned (`E-COMPAT-STATE-RETIRE-NONEMPTY`).
2. **Concurrent Index Drop**: `DROP INDEX CONCURRENTLY IF EXISTS idx_order_backfill_e2;` and any retired legacy indexes.
3. **Legacy Column Drop**: `ALTER TABLE gift_order DROP COLUMN IF EXISTS idx_legacy_discount;` wrapped in `lock_timeout_ms` retry loop.
4. **Reset Phase**: `gift_schema_control.migration_phase` returns to `'STEADY'`.

### 5.3 Statically Banned DDL Operations (`E-DDL-LOCK-UNSAFE`)
`gift check --compat` and `gift migrate plan` statically reject any migration requiring:
- Non-concurrent `CREATE INDEX` or `DROP INDEX`
- `ALTER TABLE ... ALTER COLUMN ... TYPE ...` (must use `EXPAND` new column + backfill + `CONTRACT` drop)
- `ALTER TABLE ... ADD COLUMN ... NOT NULL` without safe constant default / two-step `NOT VALID` validation
- `TRUNCATE`, `CLUSTER`, `VACUUM FULL`, or `LOCK TABLE`

---

## 6. Formal Compatibility Lattice, `gift.toml [limits.migration]` & CLI/CI Gates

### 6.1 The Formal Compatibility Lattice $(\mathcal{C}, \sqsubseteq)$
Every atomic schema change $\delta$ is mapped to an element of a 6-level total-order lattice. The compatibility class of a composite release $\Delta = \{\delta_1, \dots, \delta_k\}$ is the exact lattice join $\bigsqcup_{i=1}^k \text{class}(\delta_i)$:

$$\texttt{IDENTICAL} \sqsubset \texttt{SAFE\_ROLLING} \sqsubset \texttt{REQUIRES\_EPOCH\_GATE} \sqsubset \texttt{REQUIRES\_BIDIR\_LENS} \sqsubset \texttt{REQUIRES\_PINNED\_DRAIN} \sqsubset \texttt{BREAKING\_REJECTED}$$

| Lattice Level | Permitted Changes | Required Proof / Artifact | Deploy Strategy |
| :--- | :--- | :--- | :--- |
| **`IDENTICAL`** | Whitespace, comments, pure internal refactor, field rename with `as "old_wire_name"`, file/module move. | `SchemaCompatHash` unchanged. | Standard 1-step deploy. |
| **`SAFE_ROLLING`** | Additive optional/defaulted Tier 2/3 field; new transition edge `A -> B` (existing states, unchanged invariants); Tier I additive CPS local; additive nullable `idx_*` column + `CONCURRENTLY` index; archiving state (zero incoming edges, retained in `states`). | `gift check --compat` passes; `UnknownFieldsTail` active in `N`. | 1-step rolling deploy (`EXPAND` DDL auto-applied first). |
| **`REQUIRES_EPOCH_GATE`** | Adding a brand-new state `S_new #k` without `StateLens`; activating precision beyond `guard_while_rolling`; strengthening a transition edge's postcondition. | Runtime epoch gate (`min_live_pod_epoch >= N+1`) verified on all entry paths. | 2-phase rolling deploy (`EXPAND` -> `BACKFILL`/activate). |
| **`REQUIRES_BIDIR_LENS`** | Splitting/merging states; adding required field; widening/transforming field type via new `#N` tag; Tier II CPS frame data transform. | `coherent handle for SchemaLens` / `StateLens` / `CpsMigration` + SMT-proven `GetPut`, `PutGet`/`guard_while_rolling`, and Invariant Preservation (`gift-verify`). | 3-phase `EXPAND -> BACKFILL -> CONTRACT`. |
| **`REQUIRES_PINNED_DRAIN`** | Tier III CPS control-cut, `compensate`, or `must` invariant change. | Retained `v_prev` handler + `drain_ttl` in `gift.toml` + `cutover` handler if `long_lived` / unbounded wait. | 3-phase with bounded `v_prev` drain + cutover. |
| **`BREAKING_REJECTED`** | Tag reuse; in-place wire type change; dropping live field/state without prior `BACKFILL` + tombstone; ungated new state; failed SMT lens law; missing `cutover` on long-lived Tier III CPS; lock-unsafe DDL. | **Hard CI / Compiler Error (Exit Code 1)**. | **Blocked** — cannot build release artifact. |

### 6.2 Complete Diagnostic Error & Warning Taxonomy

| Code | Severity | Trigger Condition |
| :--- | :--- | :--- |
| `E-WIRE-SCHEMA-DRIFT` | Error | Live `SchemaWireManifest` differs from committed `schema.lock` without updated lock. |
| `E-WIRE-TAG-COLLISION` | Error | Two fields/states in the same `design` or `type` resolve to identical wire tags. |
| `E-WIRE-UNTAGGED-PERSIST` | Error | Attempting to persist a Tier 1 ephemeral type without Tier 2/3 wire identity. |
| `E-COMPAT-TAG-REUSE` | Error | Reusing a tombstoned `#N: _` or `_ as "name"` wire tag. |
| `E-COMPAT-WIRE-TYPE-CHANGE` | Error | Changing wire type or `Decimal<S>` scale on an existing `#N` or `wire_name` in place. |
| `E-COMPAT-PREMATURE-DROP` | Error | Removing a field/state directly without a prior `EXPAND`/`BACKFILL` cycle and tombstone. |
| `E-COMPAT-UNGATED-STATE` | Error | Adding a new state `S_new` without either a `min_live_pod_epoch >= N+1` gate or `StateLens`. |
| `E-COMPAT-STATE-SPLIT-NO-LENS` | Error | Splitting or merging `states` without a verified bidirectional `StateLens`. |
| `E-COMPAT-STATE-RETIRE-NONEMPTY` | Error | Hard-tombstoning `#N: _` during `CONTRACT` while Postgres still holds rows with `state_tag = N`. |
| `E-COMPAT-LENS-LAW-FAIL` | Error | `gift-verify` counterexample violates `GetPut`, `PutGet`, or Invariant Preservation on a lens. |
| `E-COMPAT-CPS-LONGLIVED-NO-CUTOVER` | Error | Tier III CPS change on a workflow whose wait bound exceeds `drain_ttl` without `cutover`. |
| `E-DDL-LOCK-UNSAFE` | Error | Migration plan contains a lock-unsafe Postgres DDL operation. |
| `E-RT-EPOCH-SKIP-FORBIDDEN` | Runtime | Pod starts at epoch `> min_live_pod_epoch + 1` (violating 2-epoch window invariant). |
| `W-COMPAT-LOSSY-LENS-GUARDED` | Warning | Lossy `SchemaLens` accepted because `guard_while_rolling` is active during `EXPAND`. |

### 6.3 Zero Magic Numbers: `gift.toml [limits.migration]`
Every timeout, batch size, throttle threshold, and drain budget lives explicitly in `gift.toml` (never hardcoded in compiler or runtime):

```toml
[limits.migration]
lock_timeout_ms = 2_000              # Postgres SET LOCAL lock_timeout per metadata DDL
lock_retry_max = 15                  # Retries on lock_timeout before failing migrate apply
lock_retry_backoff_ms = 1_500        # Exponential/jittered base backoff between DDL retries
statement_timeout_ms = 30_000        # Per-batch backfill statement timeout
backfill_batch_size = 500            # Rows per FOR UPDATE SKIP LOCKED chunk
max_concurrent_workers = 4           # Max parallel backfill workers per table
max_replica_lag_ms = 500             # Pause backfill when streaming replica lag exceeds this
max_dead_tuple_ratio = 0.15          # Pause backfill for autovacuum when dead/live > ratio
cps_default_drain_ttl_secs = 86_400  # 24h default Tier III v_prev drain window
cps_cutover_batch_size = 200         # Expired Tier III snapshots cut over per tick

[limits.migration.workflows.Checkout]
long_lived = true                    # Forces mandatory CpsMigration.cutover on Tier III changes
drain_ttl_secs = 172_800             # 48h custom drain window for Checkout

[storage.Order.indexes]
by_customer = ["customer_id", "updated_at"]
by_priority = ["priority", "updated_at"]
```

### 6.4 Exact CLI & CI Gate Workflow
1. **PR Gate (Static + SMT Verification)**:
   ```bash
   gift check --compat --against schema.lock --emit-report compat_report.json
   ```
   - Computes the exact lattice join, runs `gift-verify` on all `SchemaLens` / `StateLens` / `CpsMigration` SMT obligations, and verifies zero `E-DDL-LOCK-UNSAFE` statements. Exits `0` on `<= REQUIRES_PINNED_DRAIN`, `1` on `BREAKING_REJECTED`.
2. **Tier 2 Rolling-Skew DST Gate**:
   ```bash
   gift test --dst --rolling-skew --epochs prev,curr --seeds 1000
   ```
   - Simulates a mixed `{N, N+1}` pod cluster on `MemDb` with interleaved reads/writes, concurrent `SKIP LOCKED` backfill, random pod crashes mid-`DISPATCHING`, and a forced canary rollback from `N+1` to `N`—proving bit-exact determinism and zero invariant violations.
3. **Lockfile & Plan Generation**:
   ```bash
   gift schema lock --update
   gift migrate plan --against schema.lock --out migrations/epoch_002/
   ```
4. **Production Phased Execution**:
   ```bash
   gift migrate apply --phase expand   --dir migrations/epoch_002/
   # (Roll out N+1 pods; verify canary; complete 100% rollout)
   gift migrate apply --phase backfill --dir migrations/epoch_002/
   gift migrate status                 # Confirms min_stored_epoch == N+1
   # (Roll out N+2 pods removing lenses and tombstoning retired tags)
   gift migrate apply --phase contract --dir migrations/epoch_002/
   ```

---

## 7. End-to-End Multi-Release Rolling Migration Example

Below is a complete, idiomatic Gift v1.0 multi-release evolution of an `Order` aggregate and `Checkout` durable workflow across **Epoch 1 (v1.0) -> Epoch 2 (v1.1 `EXPAND` + `BACKFILL`) -> Epoch 3 (v1.2 `CONTRACT`)**, demonstrating field addition, wire-preserving rename, state splitting (`Processing -> Capturing | Settling`), state payload evolution, state archiving, and Tier III `PersistedCps` migration.

### 7.1 Epoch 1 (Release v1.0 — Baseline)

```gift
use std.money.{Money, Usd}
use std.db.Db

export design Order(id: OrderId) in Db {
  customer_id: CustomerId #1
  legacy_discount: Money<Usd> #2
  var total: Money<Usd> #3

  states {
    Draft #1 -> Processing | LegacyCancelled
    Processing #2 { auth_code: Str<32> #1 } -> Paid | LegacyCancelled
    Paid #3 { paid_at: WallTime #1, tx_id: TxId #2 } {}
    LegacyCancelled #4 {}
  }

  on begin_process(code: Str<32>) -> Unit ! OrderErr from Draft -> Processing {
    state = .Processing { auth_code: code }
  }

  spec OrderLaws {
    must total >= Money.zero() by smt
    unique id by smt
  }
}
```

### 7.2 Epoch 2 (Release v1.1 — `EXPAND`, Bidirectional Lenses & `BACKFILL`)
Changes in v1.1:
1. Rename `customer_id` -> `buyer_id as "customer_id" #1` (`IDENTICAL` wire tag).
2. Add optional `priority: U8? = None #4` (`SAFE_ROLLING`).
3. Split `Processing #2` into `Capturing #5` and `Settling #6` (`REQUIRES_BIDIR_LENS`).
4. Add optional `receipt_url: Str<256>? = None #3` to `Paid #3` payload (`SAFE_ROLLING`).
5. Archive `LegacyCancelled #4` (remove incoming edges; historical rows remain readable).
6. Evolve durable `Checkout` workflow (Tier III control cut) with `CpsMigration.cutover`.

```gift
use std.money.{Money, Usd}
use std.schema.{SchemaLens, StateLens}
use std.durable.{CpsMigration, MigrateOutcome}

export design Order(id: OrderId) in Db {
  buyer_id as "customer_id": CustomerId #1
  legacy_discount: Money<Usd> #2          // Retained for N-1 dual-write during EXPAND
  var total: Money<Usd> #3
  var priority: U8? = None #4             // Additive Tier 3 field

  states {
    Draft #1 -> Capturing
    Processing #2 { auth_code: Str<32> #1 } -> Paid
    Paid #3 { paid_at: WallTime #1, tx_id: TxId #2, receipt_url: Str<256>? = None #3 } {}
    LegacyCancelled #4 {}                 // Archived: 0 incoming edges, historical rows preserved
    Capturing #5 { auth_code: Str<32> #1 } -> Settling
    Settling #6 { auth_code: Str<32> #1, capture_id: Str<64> #2 } -> Paid
  }

  on begin_capture(code: Str<32>) -> Unit ! OrderErr from Draft -> Capturing {
    state = .Capturing { auth_code: code }
  }

  on finish_capture(cap_id: Str<64>) -> Unit ! OrderErr from Capturing -> Settling {
    state = .Settling { auth_code: state.auth_code, capture_id: cap_id }
  }

  spec OrderLaws {
    must total >= Money.zero() by smt
    unique id by smt
  }
}

export coherent handle for StateLens<OrderV1, OrderV2> {
  fn upcast(old: OrderV1) -> OrderV2 {
    match old.state {
      .Processing { auth_code } => .Capturing { auth_code: auth_code }
      .Draft => .Draft
      .Paid { paid_at, tx_id } => .Paid { paid_at: paid_at, tx_id: tx_id, receipt_url: None }
      .LegacyCancelled => .LegacyCancelled
    }
  }

  fn downcast(new: OrderV2) -> OrderV1 {
    match new.state {
      .Capturing { auth_code } => .Processing { auth_code: auth_code }
      .Settling { auth_code, .. } => .Processing { auth_code: auth_code }
      .Draft => .Draft
      .Paid { paid_at, tx_id, .. } => .Paid { paid_at: paid_at, tx_id: tx_id }
      .LegacyCancelled => .LegacyCancelled
    }
  }
}

export coherent handle for CpsMigration<CheckoutV1, CheckoutV2> {
  fn cutover(old: CheckoutV1) -> MigrateOutcome<CheckoutV2> {
    match old {
      .AwaitProcessing { order_id } => .Upcast(CheckoutV2.AwaitCapture { order_id: order_id })
      _ => .CompensateAndRestart
    }
  }
}
```

**Automated DDL Generated by `gift migrate plan` for Epoch 2**:
- **`expand.sql`**:
  - `SET LOCAL lock_timeout = '2000ms'; ALTER TABLE gift_order ADD COLUMN IF NOT EXISTS idx_priority SMALLINT NULL;`
  - `CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_order_priority ON gift_order (tenant_id, idx_priority, updated_at);`
  - `CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_order_backfill_e2 ON gift_order (tenant_id, entity_id) WHERE data_epoch < 2;`
- **`backfill.plan`** (runs once `min_live_pod_epoch >= 2`):
  - Batched `FOR UPDATE SKIP LOCKED` (`batch = 500`, `max_replica_lag_ms = 500`, `max_dead_tuple_ratio = 0.15`) rewriting `state_tag = 2` -> `5` and `data_epoch = 1` -> `2`, plus draining/cutting over Epoch 1 `Checkout` CPS snapshots past `drain_ttl_secs = 172_800`.

### 7.3 Epoch 3 (Release v1.2 — `CONTRACT`)
Once `gift migrate status` reports `min_stored_epoch == 2` and `COUNT(*) WHERE state_tag = 2 == 0`:

```gift
export design Order(id: OrderId) in Db {
  buyer_id as "customer_id": CustomerId #1
  #2: _                                   // Permanently tombstoned legacy_discount
  var total: Money<Usd> #3
  var priority: U8? = None #4

  states {
    Draft #1 -> Capturing
    #2: _                                 // Permanently tombstoned Processing
    Paid #3 { paid_at: WallTime #1, tx_id: TxId #2, receipt_url: Str<256>? = None #3 } {}
    LegacyCancelled #4 {}                 // Still archived for historical audit rows
    Capturing #5 { auth_code: Str<32> #1 } -> Settling
    Settling #6 { auth_code: Str<32> #1, capture_id: Str<64> #2 } -> Paid
  }

  spec OrderLaws {
    must total >= Money.zero() by smt
    unique id by smt
  }
}
```

- `StateLens<OrderV1, OrderV2>` and `CpsMigration<CheckoutV1, CheckoutV2>` are deleted cleanly.
- `gift migrate apply --phase contract` executes `DROP INDEX CONCURRENTLY idx_order_backfill_e2` and returns `gift_schema_control.migration_phase` to `'STEADY'`.
- Result: **Zero downtime, zero lock-queue pileups, zero clobbered N-1/N+1 writes, zero stranded durable workflows, and 100% SMT + DST verified safety.**
