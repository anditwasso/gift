> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)

# RFC-004: Ten-Domain Industrial Closure, Dual Taint Lattice, and Zero-Keyword Library Extensions

- **RFC ID**: RFC-004
- **Status**: Normative Architecture & Library Closure Specification
- **Target Trees**: `std/`, `docs/domains/`, `spec/00_CONSTITUTION_AND_BOUNDARIES.md`, `crates/gift-typeck/`, `crates/gift-runtime/`
- **Cross-RFC Dependencies**:
  - `RFC-001` (Full generic `TypeTable`, `I128`/`U128`/`F32`/`F64`/const-generic `[T; N]` layouts, monomorphization, and backend consolidation)
  - `RFC-002` (Typed contract lowering `TypedContractDef` and `VcExprArena` into Wall 2 `GFC3-v1 Raw`)
  - `RFC-003` (`extern "C"` runtime ABI firewall, `SecretArena` volatile zeroization, and bounded Wasm memory/checked arithmetic)
- **Normative Anchors**: [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`docs/domains/README.md`](../domains/README.md) · [`std/MANIFEST.json`](../../std/MANIFEST.json) · [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../OPEN_GAPS.md)
- **Visual Diagram**: [`G29: World 10-Industry Zero-Keyword Domain Closure`](../diagrams/mmd/G29_world_ten_industry_domains.mmd) · [`Diagram Catalog (L0–L2)`](../diagrams/DIAGRAM_CATALOG_L0_L2.md)
- **Normative Language**: The key words `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, and `OPTIONAL` in this document are to be interpreted as described in RFC 2119.

## 1. Executive Summary and Constitutional Guarantees

This RFC locks Gift Core v1.0's architectural closure across all ten mutually exclusive, collectively exhaustive (MECE) industrial software domains (`D01`–`D10`), formalizes the **Dual Taint Lattice** separating cryptographic secrecy (`CryptoSecret`) from regulated privacy (`PrivacyPhi`) and untrusted ingress (`Untrusted`), defines concrete zero-keyword library contracts for six cross-domain abstractions (`Bitemporal<T>`, `HoldLease<Q>`, `Tensor<T, Shape>`, `Crdt<S>`, `PageLease<4096>`, and `std.dist.{search, analytics, cdc}`), and establishes an explicit boundary between the **58 currently shipped `std.*` modules** and **proposed Tier-1 library extensions**.

Every requirement in this RFC obeys two permanent constitutional ceilings:
1. **Zero Surface Keyword Expansion (`+0` Keywords)**: All ten domains and all six library extensions MUST express their invariants strictly using Gift Core v1.0's frozen 21-word LL(1) grammar (`17` global, `2` contextual, `2` loop-only) with zero `@` attributes, zero `;` separators, zero `/* */` comments, and zero macros.
2. **Zero Wall 2 TCB Bloat (`+0` Crates, `+0` SLOC, `0` External Dependencies)**: No domain-specific verifier logic MAY be added to Wall 2 (`gift-tcb-core`, `gift-verdict-mux`, `gift-verifier`, and `12` domain microkernels enforcing Wall-2 hard security invariants: `0` external deps, `#![no_std]` across all 14 library crates, `#![forbid(unsafe_code)]`, and `0` inline tests; zero arbitrary LOC/SLOC caps). All domain invariants MUST reduce to existing Wall 2 primitives (`FARKAS_I256`, `RES_CONS`, `ANTI_TAUT`, `EQ_CHAIN`, `ADT_RULE`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-epoch-lens`, `gift-mk-crypto-ct`, `gift-mk-mmio-svd`, `gift-mk-rtic-srp`, `gift-mk-gpu-spirv`, `gift-mk-mpk-x86`, and `gift-mk-mach-*`).

## 2. MECE Ten-Industry Coverage Closure (`D01`–`D10`)

The ten domain architecture blueprints under [`docs/domains/README.md`](../domains/README.md) partition modern systems and application engineering into disjoint ownership zones with zero overlapping normative authority (visualized in [`G29_world_ten_industry_domains.mmd`](../diagrams/mmd/G29_world_ten_industry_domains.mmd)):

| ID | Industry Domain | Authoritative Blueprint | Primary Gift Core Primitives | Reused Wall 2 Gates | Delta (`KW` / `W2`) |
| :---: | :--- | :--- | :--- | :--- | :---: |
| **`D01`** | Finance, Payments, Clearing, Treasury & Double-Entry Ledgers | [`D01_FINANCE_PAYMENTS_AND_CLEARING.md`](../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md) | `std.decimal`/`Dec128`, `unit`, `Outcome4`, `PersistedCPS`, `std.tx`, `std.outbox`, `std.reconcile`, CALM shards | `gift-tcb-core`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-crypto-ct` | `+0` / `+0` |
| **`D02`** | Cloud Backend, SaaS, Microservices, Search, OLAP & CDC | [`D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md`](../domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md) | `std.auth`, `std.outbox`, `std.cron`, `std.ratelimit`, `std.flags`, `PersistedCPS`, `std.dist.{search,analytics,cdc}` | `gift-tcb-core`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-epoch-lens` | `+0` / `+0` |
| **`D03`** | Cryptography, Security, LangSec, Post-Quantum & Privacy | [`D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md`](../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) | `std.crypto` (`.text.gift_ct`), `std.secret`, total parsers, `Untrusted<T>`, `SecretArena`, 6-way DDC | `gift-tcb-core`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-mpk-x86`, `gift-mk-crypto-ct` | `+0` / `+0` |
| **`D04`** | Embedded, Real-Time, Automotive, Aerospace & Robotics | [`D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md`](../domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md) | `std.unit` ($\mathbb{Z}^7$), `within` budgets, `std.mmio`, `std.ring`, `std.bounded`, RTIC/SRP | `gift-tcb-core`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-mach-{rv64,a64}`, `gift-mk-mmio-svd`, `gift-mk-rtic-srp` | `+0` / `+0` |
| **`D05`** | E-Commerce, Supply Chain, Logistics, Travel & Bitemporal ERP | [`D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md`](../domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md) | `HoldLease<Q>`, `Bitemporal<T>`, `std.decimal`, `PersistedCPS`, `std.cron`, `std.outbox`, CALM escrow | `gift-tcb-core`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-epoch-lens` | `+0` / `+0` |
| **`D06`** | Scientific Computing, AI/ML Tensor Systems & Streaming Data | [`D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md`](../domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md) | `CORE-MATH` `F64`, `Tensor<T, Shape>`, `std.ai` (`Untrusted<AgentProposal>`), `Disjoint Fork-Join`, SPIR-V | `gift-tcb-core`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-gpu-spirv` | `+0` / `+0` |
| **`D07`** | Game Engines, Real-Time Simulation, Spatial/CAD 3D & DSP | [`D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md`](../domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md) | `never: CowClone`, `FrozenTopologyArena`, `GSP2`/`GFTREC01` rollback, `BufLease`, `port Atomic`, SPIR-V/Wasm | `gift-tcb-core`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-gpu-spirv`, `gift-mk-mach-wasm` | `+0` / `+0` |
| **`D08`** | Healthcare, MedTech, Clinical Safety & Life Sciences | [`D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md`](../domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md) | `Phi<T, Purpose>`, `std.unit`, `std.decimal`, `GSP2`/`GFTREC01`, `std.mmio`, `ConsentPort`/`AuditPort` | `gift-tcb-core`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-mmio-svd`, `gift-mk-rtic-srp`, `gift-mk-crypto-ct` | `+0` / `+0` |
| **`D09`** | Telecom, 5G/NFV, High-Speed Networking, OS/eBPF & Storage | [`D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md`](../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md) | `PageLease<4096>`, `BufLease<S, N>`, `OrphanDmaTable`, `std.bytes`/`std.slice`, `CausalFrame` `PCT-d` | `gift-tcb-core`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-mpk-x86`, `gift-mk-mmio-svd`, `gift-mk-crypto-ct` | `+0` / `+0` |
| **`D10`** | Local-First Apps, Reactive UI/Wasm, Mobile/Edge, Media & DevTools | [`D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md`](../domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md) | `Crdt<S>`, `std.ui` (`< 16 KiB` Wasm-Det), `PersistedCPS`, `GFI2-GUA`, `BufLease`, MCP 2.0 | `gift-tcb-core`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-mach-wasm`, `gift-mk-epoch-lens` | `+0` / `+0` |

## 3. The Dual Taint Lattice (`Clean`, `Untrusted`, `PrivacyPhi`, `CryptoSecret`)

Conflating cryptographic key secrecy with regulated personal privacy (HIPAA PHI / GDPR PII) or external network taint causes severe architectural failure: forcing clinical records through `.text.gift_ct` constant-time compilation breaks expressiveness, while treating private keys as ordinary auditable privacy fields introduces timing side channels. Gift Core v1.0 therefore enforces a **four-element orthogonal sensitivity and taint lattice** built over two independent axes: **Integrity Taint** (`Clean` vs. `Untrusted`) and **Confidentiality / Privacy Class** (`Public`, `PrivacyPhi`, `CryptoSecret`).

### 3.1 Lattice Elements and Capability Constraints

| Lattice Class | Canonical Type Wrapper | Axis & Role | `Codec` / `Persisted` | `Debug` / `Observe` | Machine-Code CT (`.text.gift_ct`) | Mandatory Discharge / Unwrap Gate |
| :--- | :--- | :--- | :---: | :---: | :---: | :--- |
| **`Clean`** | Bare `T` | Validated integrity, non-sensitive public/domain value | Permitted (if `T by Codec`) | Permitted | Not required | None (normal Zone A/B/C value) |
| **`Untrusted`** | `Untrusted<T>` | External ingress integrity taint (`GATE-Z2`) | Permitted only as opaque untrusted payload | Permitted (redacted/tagged) | Not required | Explicit parser/validator (`SyntaxValidated -> PolicyVerified`); forbidden in Zone A policy or `std.sql` before validation |
| **`PrivacyPhi`** | `Phi<T, Purpose>` | Regulated personal/clinical privacy (HIPAA/GDPR/PCI attributes) | Raw `Codec` omitted (`E-CAP-NO-CODEC`); encrypted/tokenized persistence only via audited `port` | Raw `Debug` omitted; `std.observe` emits redacted token only | **Not required** (decoupled from `G_CT`) | Explicit `by ConsentPort, AuditPort` purpose check, minimum-necessary projection, or k-anonymity / crypto-shredding gate |
| **`CryptoSecret`** | `Secret<T>` (`std.secret`) | Cryptographic keys, MAC secrets, HSM seeds, PAN/CVV | **Forbidden** (`!Codec`, `!Persisted`, `E-CAP-NOT-PERSISTED`) | **Forbidden** (`!Observe`, redacted `Debug` only) | **Mandatory** (`Wall 2C v2` `G-CT-1..4` via `gift-mk-crypto-ct`) | Rank-2 `!CPS` `.expose_scoped(|plain| ...)` inside `SecretArena` with volatile zeroization (`E-ABI-SECRET-EXPORT` across FFI) |

### 3.2 Algebraic Join Rules and Non-Interference Laws

Let $\mathcal{L}_{\text{Taint}} = \{\text{Clean}, \text{Untrusted}, \text{PrivacyPhi}, \text{CryptoSecret}\}$ with partial order $\text{Clean} \sqsubset \text{Untrusted}$, $\text{Clean} \sqsubset \text{PrivacyPhi}$, $\text{Clean} \sqsubset \text{CryptoSecret}$, and pairwise incomparability among `Untrusted`, `PrivacyPhi`, and `CryptoSecret` (forming a diamond/crown product where combined values carry the intersection of permitted sinks):

1. **No Implicit Downcast**: No expression MAY strip `Untrusted<T>`, `Phi<T, Purpose>`, or `Secret<T>` by field projection outside its defining module (`E-VIS-PRIVATE-FIELD`).
2. **Strict Decoupling of `CryptoSecret` and `PrivacyPhi`**:
   - A `CryptoSecret` value MUST NOT be downgraded into `PrivacyPhi` (which would drop `.text.gift_ct` constant-time guarantees and `SecretArena` zeroization).
   - A `PrivacyPhi` value MUST NOT trigger `.text.gift_ct` compilation unless explicitly encrypted or hashed through `std.crypto`, preventing constant-time codegen restrictions on clinical/ERP control flow.
3. **Combined Ingress (`Untrusted<Phi<T, P>>` / `Untrusted<Secret<T>>`)**: External clinical payloads (HL7 FHIR) or wire credentials arrive as `Untrusted<Bytes>` from Zone C, MUST be validated for structural syntax first, and immediately sealed into `Phi<T, Purpose>` or `Secret<T>` at the boundary so raw plaintext never escapes into `Clean` scope.
4. **Zero Proof Laundering (`E-VER-LAUNDER`)**: Any function discharging `Untrusted<T>` via a Zone C external oracle or bypassing hardware `FEAT_DIT`/`DOITM`/`Zkt` checks caps its downstream `EvidenceLevel` via the evidence lattice meet $\sqcap$ (`Trust ⊑ Dst ⊑ Proven`).

## 4. Concrete Zero-Keyword Library-Layer Contracts

Every abstraction below is specified strictly in valid Gift Core v1.0 21-word syntax (`0` new keywords, `0` Wall 2 changes) as a Tier-1 library module layered over `RFC-001` generics and `RFC-002` contract lowering.

### 4.1 `Bitemporal<T>` (`std.bitemporal`, Zone A + Zone B)

Models dual-axis immutable history (`valid_time` / `as_of` business validity vs. `tx_time` / `as_at` immutable recording time) for `D01`, `D05`, and `D08`.

```gift
//! Dual-axis bitemporal record algebra (Zone A).
bind std.outcome4.{Outcome4, outcome_ok, outcome_fail}

/// Half-open bitemporal interval [valid_from, valid_to) x [tx_from, tx_to).
/// Open-ended upper bounds use I64_MAX sentinel (9223372036854775807).
type Bitemporal<T> {
  #1 valid_from_sec: I64
  #2 valid_to_sec: I64
  #3 tx_from_sec: I64
  #4 tx_to_sec: I64
  #5 payload: T
} by Eq, Codec

/// Retroactive 3-way split preserving historical tx_time immutability.
type BitemporalSplit<T> {
  #1 closed_prior: Bitemporal<T>
  #2 prefix_active: Bitemporal<T>
  #3 restated_segment: Bitemporal<T>
} by Eq, Codec

/// Constructs a valid non-empty bitemporal interval.
fn bitemporal_new<T>(
  valid_from: I64,
  valid_to: I64,
  tx_from: I64,
  tx_to: I64,
  payload: T
) -> Bitemporal<T> {
  always valid_ordered: valid_from < valid_to
  always tx_ordered: tx_from < tx_to
  never inverted_valid: valid_from >= valid_to
  never inverted_tx: tx_from >= tx_to
  bind rec = Bitemporal {
    valid_from_sec: valid_from,
    valid_to_sec: valid_to,
    tx_from_sec: tx_from,
    tx_to_sec: tx_to,
    payload: payload
  }
  keep valid_span_pos: rec.valid_to_sec > rec.valid_from_sec
  keep tx_span_pos: rec.tx_to_sec > rec.tx_from_sec
  rec
}

/// Evaluates whether a bitemporal record is visible at (as_of, as_at).
fn bitemporal_visible<T>(rec: Bitemporal<T>, as_of: I64, as_at: I64) -> Bool {
  always valid_rec: rec.valid_from_sec < rec.valid_to_sec && rec.tx_from_sec < rec.tx_to_sec
  as_of >= rec.valid_from_sec
    && as_of < rec.valid_to_sec
    && as_at >= rec.tx_from_sec
    && as_at < rec.tx_to_sec
}

/// Applies an append-only retroactive correction effective at `effective_from` recorded at `now_tx`.
fn bitemporal_restate<T>(
  prior: Bitemporal<T>,
  effective_from: I64,
  now_tx: I64,
  updated: T
) -> Outcome4<BitemporalSplit<T>, I64> {
  always monotone_tx: now_tx > prior.tx_from_sec
  always open_tx: now_tx < prior.tx_to_sec
  when effective_from <= prior.valid_from_sec || effective_from >= prior.valid_to_sec {
    outcome_fail(
      BitemporalSplit { closed_prior: prior, prefix_active: prior, restated_segment: prior },
      4101,
      4101
    )
  } else {
    bind closed = Bitemporal {
      valid_from_sec: prior.valid_from_sec,
      valid_to_sec: prior.valid_to_sec,
      tx_from_sec: prior.tx_from_sec,
      tx_to_sec: now_tx,
      payload: prior.payload
    }
    bind prefix = Bitemporal {
      valid_from_sec: prior.valid_from_sec,
      valid_to_sec: effective_from,
      tx_from_sec: now_tx,
      tx_to_sec: prior.tx_to_sec,
      payload: prior.payload
    }
    bind restated = Bitemporal {
      valid_from_sec: effective_from,
      valid_to_sec: prior.valid_to_sec,
      tx_from_sec: now_tx,
      tx_to_sec: prior.tx_to_sec,
      payload: updated
    }
    keep contiguous_valid: prefix.valid_to_sec == restated.valid_from_sec
    keep contiguous_tx: closed.tx_to_sec == prefix.tx_from_sec && closed.tx_to_sec == restated.tx_from_sec
    outcome_ok(
      BitemporalSplit { closed_prior: closed, prefix_active: prefix, restated_segment: restated },
      0
    )
  }
}
```

### 4.2 `HoldLease<Q>` (`std.hold`, Zone A Linear + Zone B `std.cron`)

Models exact-once linear scarcity reservations (payment authorization holds, inventory locks, seat reservations, bandwidth quotas) for `D01`, `D05`, and `D09`.

```gift
//! Exact-once linear reservation algebra (Zone A).
bind std.outcome4.{Outcome4, outcome_ok, outcome_fail}

/// Conserved stock or balance pool tracking available, held, and committed units.
type ScarcityPool {
  #1 pool_id: I64
  #2 available: I64
  #3 held: I64
  #4 committed: I64
  #5 total: I64
} by Eq, Codec

/// Reservation token bound to a specific pool, quantity, and expiry deadline.
type HoldLease<Q> {
  #1 lease_id: I64
  #2 pool_id: I64
  #3 qty: I64
  #4 expires_at_sec: I64
  #5 tag: Q
} by Eq, Codec

/// Reserves `qty` units from `pool`, conserving `available + held + committed == total`.
fn acquire_hold<Q>(
  pool: ScarcityPool,
  lease_id: I64,
  qty: I64,
  expires_at_sec: I64,
  tag: Q
) -> Outcome4<(ScarcityPool, HoldLease<Q>), I64> {
  always conserved_in: pool.available + pool.held + pool.committed == pool.total
  always pos_qty: qty > 0
  always non_neg_pool: pool.available >= 0 && pool.held >= 0 && pool.committed >= 0
  when pool.available < qty {
    bind empty = HoldLease { lease_id: 0, pool_id: pool.pool_id, qty: 0, expires_at_sec: 0, tag: tag }
    outcome_fail((pool, empty), 4201, 4201)
  } else {
    bind next = ScarcityPool {
      pool_id: pool.pool_id,
      available: pool.available - qty,
      held: pool.held + qty,
      committed: pool.committed,
      total: pool.total
    }
    bind lease = HoldLease {
      lease_id: lease_id,
      pool_id: pool.pool_id,
      qty: qty,
      expires_at_sec: expires_at_sec,
      tag: tag
    }
    keep conserved_out: next.available + next.held + next.committed == next.total
    keep non_neg_avail: next.available >= 0
    outcome_ok((next, lease), 0)
  }
}

/// Consumes a live HoldLease before expiry, moving held units into committed.
fn commit_hold<Q>(pool: ScarcityPool, lease: HoldLease<Q>, now_sec: I64) -> Outcome4<ScarcityPool, I64> {
  always matching_pool: pool.pool_id == lease.pool_id
  always conserved_in: pool.available + pool.held + pool.committed == pool.total
  always sufficient_held: pool.held >= lease.qty
  always pos_lease: lease.qty > 0
  when now_sec > lease.expires_at_sec {
    outcome_fail(pool, 4202, 4202)
  } else {
    bind next = ScarcityPool {
      pool_id: pool.pool_id,
      available: pool.available,
      held: pool.held - lease.qty,
      committed: pool.committed + lease.qty,
      total: pool.total
    }
    keep conserved_commit: next.available + next.held + next.committed == next.total
    outcome_ok(next, 0)
  }
}

/// Releases or expires a HoldLease, returning held units back to available.
fn release_hold<Q>(pool: ScarcityPool, lease: HoldLease<Q>) -> ScarcityPool {
  always matching_pool: pool.pool_id == lease.pool_id
  always conserved_in: pool.available + pool.held + pool.committed == pool.total
  always sufficient_held: pool.held >= lease.qty
  always pos_lease: lease.qty > 0
  bind next = ScarcityPool {
    pool_id: pool.pool_id,
    available: pool.available + lease.qty,
    held: pool.held - lease.qty,
    committed: pool.committed,
    total: pool.total
  }
  keep conserved_release: next.available + next.held + next.committed == next.total
  next
}
```

### 4.3 `Tensor<T, Shape>` and `TensorView<T, R>` (`std.tensor`, Zone A + Zone B/C)

Models static-tile tensors and rank-parameterized strided views with Octagon bounds discharge for `D06`, `D04`, `D07`, and `D08`.

```gift
//! Shape-checked tensor metadata and Octagon-verifiable view indexing (Zone A).
bind std.outcome4.{Outcome4, outcome_ok, outcome_fail}

/// Static 2D tile descriptor parameterized by element type T and shape descriptor S.
type Tensor<T, Shape> {
  #1 rows: I64
  #2 cols: I64
  #3 row_stride: I64
  #4 len_elems: I64
  #5 shape_tag: Shape
  #6 zero_elem: T
} by Eq, Codec

/// Rank-indexed zero-copy strided tensor view header (Zone A, never: CowClone).
type TensorView<T, R> {
  #1 rank_tag: R
  #2 dim0: I64
  #3 dim1: I64
  #4 stride0: I64
  #5 stride1: I64
  #6 total_elems: I64
  #7 zero_elem: T
} by Eq, Codec

/// Computes a statically bounds-checked flat offset for 2D TensorView indexing.
fn tensor_offset_2d<T, R>(view: TensorView<T, R>, i: I64, j: I64) -> Outcome4<I64, I64> {
  always valid_dims: view.dim0 > 0 && view.dim1 > 0
  always valid_strides: view.stride0 >= view.dim1 && view.stride1 >= 1
  always valid_cap: view.total_elems >= view.dim0 * view.stride0
  when i < 0 || i >= view.dim0 || j < 0 || j >= view.dim1 {
    outcome_fail(0, 4301, 4301)
  } else {
    bind off = i * view.stride0 + j * view.stride1
    keep in_bounds_lo: off >= 0
    keep in_bounds_hi: off < view.total_elems
    outcome_ok(off, 0)
  }
}
```

### 4.4 `Crdt<S>` (`std.crdt`, Zone A Semilattice + Zone B Anti-Entropy)

Models CALM coordination-free convergent replicated data types (LWW-Register, RGA, Merkle-CRDT) with deterministic Hybrid Logical Clock (HLC) total ordering for `D10`, `D02`, `D05`, and `D09`.

```gift
//! Convergent join-semilattice CRDT algebra (Zone A, CALM coordination-free).

/// Deterministic Hybrid Logical Clock with replica tie-breaker.
type HlcStamp {
  #1 wall_ms: I64
  #2 logical: I64
  #3 replica_id: I64
} by Eq, Ord, Codec

/// Generic CRDT envelope carrying state payload `S` and causal digest.
type Crdt<S> {
  #1 stamp: HlcStamp
  #2 state: S
  #3 merkle_digest: I64
} by Eq, Codec

/// Total strict comparison on HlcStamp (reflexive-free strict order).
fn hlc_gt(a: HlcStamp, b: HlcStamp) -> Bool {
  when a.wall_ms != b.wall_ms {
    a.wall_ms > b.wall_ms
  } else when a.logical != b.logical {
    a.logical > b.logical
  } else {
    a.replica_id > b.replica_id
  }
}

/// Associative, commutative, idempotent LWW join over Crdt<S>.
fn crdt_lww_join<S>(left: Crdt<S>, right: Crdt<S>) -> Crdt<S> {
  always valid_left: left.stamp.wall_ms >= 0 && left.stamp.logical >= 0
  always valid_right: right.stamp.wall_ms >= 0 && right.stamp.logical >= 0
  bind winner = when hlc_gt(right.stamp, left.stamp) { right } else { left }
  keep monotonic_wall: winner.stamp.wall_ms >= left.stamp.wall_ms && winner.stamp.wall_ms >= right.stamp.wall_ms
  winner
}
```

### 4.5 `PageLease<4096>` (`std.storage.page_lease`, Zone B Linear + Zone C `O_DIRECT`)

Specializes `BufLease<S, 4096>` (`Tier L-Adj`) for 4096-byte page-aligned DMA storage engines, B+Trees, WALs, and zero-copy networking in `D09`, `D06`, `D07`, and `D10`.

```gift
//! Page-aligned 4096-byte linear DMA lease for O_DIRECT / io_uring (Zone B).

/// Lifecycle states: 0 = Idle, 1 = Submitted, 2 = Completed, 3 = Orphaned.
type PageLease4096 {
  #1 lease_id: I64
  #2 page_lba: I64
  #3 byte_len: I64
  #4 align_bytes: I64
  #5 state: I64
  #6 checksum_blake3: I64
} by Eq, Codec

/// Zone C completion I/O port backing O_DIRECT / io_uring / IOCP page transfers.
port PageIoPort {
  fn submit_read(lease: PageLease4096) -> PageLease4096
  fn submit_write(lease: PageLease4096) -> PageLease4096
  fn reap_completion(lease_id: I64) -> PageLease4096
  fn orphan_cancel(lease: PageLease4096) -> Bool
}

/// Transitions an Idle 4096-byte aligned page lease to Submitted before kernel handoff.
fn prepare_page_submit(lease: PageLease4096) -> PageLease4096 {
  always must_be_idle: lease.state == 0
  always exact_page_len: lease.byte_len == 4096
  always exact_page_align: lease.align_bytes == 4096
  always non_neg_lba: lease.page_lba >= 0
  never double_submit: lease.state != 0
  bind next = PageLease4096 {
    lease_id: lease.lease_id,
    page_lba: lease.page_lba,
    byte_len: 4096,
    align_bytes: 4096,
    state: 1,
    checksum_blake3: lease.checksum_blake3
  }
  keep is_submitted: next.state == 1
  next
}
```

### 4.6 `std.dist.{search, analytics, cdc}` (Zone A Pure Scoring/Fencing + Zone B/C Airlocked Wheels)

Provides hybrid lexical/vector search (Reciprocal Rank Fusion), streaming OLAP (Arrow/Parquet), and dual-lane CDC with GDPR crypto-shredding tombstones for `D02`, `D01`, `D05`, `D06`, and `D08`, enforcing `StaleView<Untrusted<T>>` isolation so stale read replicas never bypass OLTP Zone A invariants.

```gift
//! Search RRF scoring, OLAP snapshot bounds, and CDC GDPR shred fence (Zone A/B).

/// Explicit stale/untrusted read-plane wrapper preventing direct OLTP state mutation.
type StaleView<T> {
  #1 snapshot_lsn: I64
  #2 max_staleness_ms: I64
  #3 payload: T
} by Eq, Codec

/// CDC replication event envelope carrying monotonic LSN and optional GDPR shred watermark.
type CdcEnvelope {
  #1 stream_id: I64
  #2 lsn: I64
  #3 shred_lsn: I64
  #4 schema_epoch: I64
  #5 payload_hash: I64
} by Eq, Codec

port SearchPort {
  fn query_hybrid(tenant_id: I64, limit: I64) -> StaleView<I64>
}

port AnalyticsPort {
  fn scan_parquet_batch(snapshot_lsn: I64, max_rows: I64) -> StaleView<I64>
}

port CdcPort {
  fn pull_next(stream_id: I64, after_lsn: I64) -> CdcEnvelope
  fn emit_shred_tombstone(tenant_id: I64, shred_lsn: I64) -> Bool
}

/// Deterministic scaled-integer Reciprocal Rank Fusion score (scale = 1_000_000, k = 60).
fn rrf_score_scaled(lex_rank: I64, vec_rank: I64) -> I64 {
  always pos_lex: lex_rank >= 1
  always pos_vec: vec_rank >= 1
  bind scale = 1000000
  bind k = 60
  bind score = scale / (k + lex_rank) + scale / (k + vec_rank)
  keep non_neg_score: score >= 0
  score
}

/// Returns true iff a CDC envelope is suppressed by an active GDPR crypto-shredding watermark.
fn is_cdc_shredded(env: CdcEnvelope) -> Bool {
  always non_neg_lsn: env.lsn >= 0
  always non_neg_shred: env.shred_lsn >= 0
  env.shred_lsn > 0 && env.lsn <= env.shred_lsn
}
```

## 5. Shipped `std.*` Baseline (58 Modules) vs. Proposed Library Extensions

To maintain strict honesty between implemented repository truth (`std/MANIFEST.json`) and planned ecosystem growth, this RFC partitions the standard library into the **58 currently shipped modules** and the **10 proposed Tier-1 extensions**.

### 5.1 Currently Shipped `std.*` Baseline (58 Modules in `std/MANIFEST.json`)

| Package Group | Count | Shipped Modules (Authoritative `std/MANIFEST.json`) | Zone Span |
| :--- | :---: | :--- | :--- |
| **`std/core/*`** | **15** | `std.core`, `std.option`, `std.result`, `std.outcome4`, `std.num`, `std.math`, `std.decimal`, `std.unit`, `std.str`, `std.bytes`, `std.cmp`, `std.hash`, `std.fmt`, `std.slice`, `std.iter` | `ZoneA` (all 15) |
| **`std/data/*`** | **14** | `std.vec`, `std.map`, `std.set`, `std.bounded`, `std.queue`, `std.ring`, `std.json`, `std.cbor`, `std.csv`, `std.uuid`, `std.time`, `std.duration`, `std.tz`, `std.semver` | `ZoneA` (`bounded`, `ring`, `cbor`, `duration`, `semver`) · `ZoneB` (9 modules) |
| **`std/sys/*`** | **15** | `std.io`, `std.fs`, `std.path`, `std.env`, `std.net`, `std.http`, `std.tls`, `std.crypto`, `std.secret`, `std.sync`, `std.async_io`, `std.signal`, `std.process`, `std.wasm`, `std.mmio` | `ZoneA` (`crypto`, `secret`) · `ZoneB` (`io`, `path`, `sync`, `async_io`, `wasm`) · `ZoneC` (8 modules) |
| **`std/dist/*`** | **14** | `std.sql`, `std.tx`, `std.events`, `std.outbox`, `std.auth`, `std.cron`, `std.cache`, `std.ratelimit`, `std.flags`, `std.observe`, `std.reconcile`, `std.ai`, `std.ui`, `std.test` | `ZoneB` (12 modules) · `ZoneC` (`sql`, `ai`) |

### 5.2 Proposed Tier-1 Library Extensions (Not Yet Shipped in `std/MANIFEST.json`)

| Phase | Proposed Module | Consuming Domains | Prerequisite RFC / Gap | Zone & Wall 2 Impact |
| :---: | :--- | :--- | :--- | :--- |
| **Phase A** | `std.finance.dec128` (`Dec128`, `RoundingMode`, remainder-explicit splits) | `D01`, `D05`, `D08` | `RFC-001` (`I128`) | `ZoneA` (`+0` Wall 2 SLOC) |
| **Phase A** | `std.bitemporal` (`Bitemporal<T>`, `BitemporalSplit<T>`) | `D01`, `D05`, `D08` | `RFC-001` (generics) | `ZoneA` + `ZoneB` (`+0` Wall 2 SLOC) |
| **Phase A** | `std.hold` (`HoldLease<Q>`, `ScarcityPool`) | `D01`, `D05`, `D09` | `RFC-001` (generics + linear `q=1`) | `ZoneA` + `ZoneB` (`+0` Wall 2 SLOC) |
| **Phase A** | `std.privacy` (`Phi<T, Purpose>`, `ConsentPort`, `AuditPort`) | `D08`, `D02`, `D03`, `D05` | `RFC-001` + Dual Taint Lattice (§3) | `ZoneA` + `ZoneB` (`+0` Wall 2 SLOC) |
| **Phase A** | `std.tensor` (`Tensor<T, Shape>`, `TensorView<T, R>`) | `D06`, `D04`, `D07`, `D08` | `RFC-001` (const generics + `F64`) | `ZoneA` + `ZoneB/C` (`+0` Wall 2 SLOC) |
| **Phase A** | `std.crdt` (`Crdt<S>`, `HlcStamp`, LWW/RGA/Merkle-CRDT) | `D10`, `D02`, `D05`, `D09` | `RFC-001` (generics) | `ZoneA` + `ZoneB` (`+0` Wall 2 SLOC) |
| **Phase B** | `std.storage.page_lease` (`PageLease4096`, `PageIoPort`) | `D09`, `D06`, `D07`, `D10` | `RFC-001` + `RFC-003` | `ZoneB` + `ZoneC` (`+0` Wall 2 SLOC) |
| **Phase B** | `std.dist.search` (`StaleView<T>`, `SearchPort`, RRF) | `D02`, `D05`, `D06` | `RFC-001` + `RFC-003` | `ZoneA` math + `ZoneB/C` wheels (`+0` Wall 2) |
| **Phase B** | `std.dist.analytics` (`AnalyticsPort`, Arrow/Parquet over `GFCAS2`) | `D02`, `D01`, `D06`, `D08` | `RFC-001` + `RFC-003` | `ZoneB/C` wheels (`+0` Wall 2) |
| **Phase B** | `std.dist.cdc` (`CdcEnvelope`, `CdcPort`, `shred_lsn` tombstones) | `D02`, `D01`, `D03`, `D08` | `RFC-001` + `RFC-003` | `ZoneA` fence + `ZoneB/C` wheels (`+0` Wall 2) |

## 6. Acceptance Criteria and Honest Boundary Disclosure

1. **Zero-Keyword & Zero-Wall-2 Gate**: Every Phase A and Phase B extension MUST parse cleanly under `spec/machine/grammar_21word.ebnf` (`check_clean_spec.py`), MUST NOT add any dependency or source line to Wall 2 (`just dag && just sloc`), and MUST use only registered diagnostic codes in `spec/machine/diagnostics_v1.json`.
2. **Dual Taint Non-Interference Gate**: Negative compiler tests MUST prove that `Secret<T>` cannot cross into `Phi<T, Purpose>` or `std.observe`, `Phi<T, Purpose>` cannot serialize via raw `Codec` (`E-CAP-NO-CODEC`) or leak private fields (`E-VIS-PRIVATE-FIELD`), and `Untrusted<T>` cannot enter Zone A policy logic without explicit validation.
3. **Proof-Tier Honesty**: Until `GAP-V3-01` (full arbitrary-contract VC lowering across Wall 2 Gates 2–4) and Level 3 / T3 mechanical Rust-to-Lean extraction close, domain libraries ship with **Level 1 / T1** Lean models, **Gate 1** `GFC3-v1` commitment checks, `UpqVm` differential testing, and seeded `PCT-d` `Dst` suites—never claiming Level 3 end-to-end compiler certification prematurely.
