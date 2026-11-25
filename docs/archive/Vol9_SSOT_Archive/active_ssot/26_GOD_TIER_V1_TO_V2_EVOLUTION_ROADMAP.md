# 26. God-Tier 10-Year Language & Platform Evolution Constitution (`v1.0 -> v1.5 -> v2.0`)

**Status:** Normative Master Specification (Gift v1.0 Constitutional Lock)  
**Horizon:** 10-Year Evolution (`2027` -> `2030` -> `2036`)  
**Scope:** Pure Language, IR, Verification & Platform Design (Zero Rust Implementation)  
**Constitutional Compliance:**
- **ZERO `@` attributes** (`TokenKind::At` remains permanently banned across all editions via `E-SYN-NO-AT-ATTRS`).
- **30-Global-Keyword Freeze Law:** The global reserved word budget is permanently frozen at **exactly 30 tokens** (`28` syntax keywords + `2` boolean literals) across `v1.0`, `v1.5`, `v2.0`, and all future editions.
- **7-Construct Irreducibility:** Every future capability lowers to or composes within the 7 core constructs (`use`, `type`, `effect`, `fn`, `handle`, `spec`, `design`).
- **Cryptographic Separation Law:** SHA-256 exclusively inside Wall 2 TCB & Offline Sysroot (`GFI1 v2`, `GFC1 v2/v3`, `sysroot_sha256`); BLAKE3 exclusively outside Wall 2 (`gift.lock v2`, `GFTSPAN2`, `GSP2`, `GFTREC01`, `GFTPC001`), with prefix-free domain tags `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`.
- **Canonical IR Continuity:** Cross-edition packages interoperate inside a single monorepo and single Rust-0 binary via `GFI1 v2` (extended strictly with forward-compatible TLV sections).

---

## 0. The Anti-Split Manifesto: Why Python 2→3 and Scala 2→3 Will Never Happen in Gift

Language ecosystem splits occur when **semantic evolution is coupled to ABI/IR incompatibility** and **migration requires manual human guesswork**. Gift eliminates both failure modes by constitutional law:

| Historical Failure Mode | Python 2 → 3 / Scala 2 → 3 Root Cause | Gift Constitutional Guarantee (`v1.0 → v2.0`) |
| :--- | :--- | :--- |
| **Big-Bang Flag Day** | Incompatible runtime semantics (`str`/`bytes`) or TASTy/macro AST breaks forced entire dependency graphs to upgrade simultaneously. | **Edition-Scoped Surface, Canonical `GFI1 v2` Core:** Every package declares `edition = "2027"` or `"2030"` in `gift.toml`. `P0–P3` desugar edition surface syntax into one shared `GFI1 v2` IR. Edition `"2027"` and `"2030"` packages link seamlessly in one binary. |
| **Macro & Metaprogramming Fracture** | Scala 2 `scala.reflect` macros could not cross-compile with Scala 3 `inline`/`quoted` macros, splitting every library. | **Zero Macros + `P3.75 const`:** Gift has zero syntactic/proc macros. `P3.75 const` + `std.reflect` operates on canonical `GFI1 v2` `TypeInfo` inside air-gapped `gift-vm` Role 4, invariant across editions. |
| **Keyword Collision Creep** | New features stole common variable names (`async`, `await`, `enum`, `match`), breaking existing codebases. | **30-Global-Keyword Freeze Law:** Global reserved words are permanently frozen at 30. All `v1.5`/`v2.0` features use contextual keywords, `std.*` modules, or existing constructs. |
| **Lossy / Incomplete Auto-Migrators** | `2to3` and `scalafix` broke comments, formatting, or required manual fixes for undecidable dynamic types. | **100% Lossless `TriviaMap` + `MachineApplicable` AST Upgrades:** `gift fix --edition <next>` transforms the lossless CST + `TriviaMap` using `gift.diag.v1` `MachineApplicable` edits, preserving every comment and `gift fmt` rule (`F1`–`F10`). |
| **Silent Behavioral Drift** | Subtle numeric, string, or equality changes caused silent production bugs post-upgrade. | **Wall 2 Proof & DST Equivalence:** Every `spec` (`by smt`, `by induction`, `by dst`) is re-verified against `GFC1` before and after `gift fix --edition`, proving behavioral preservation. |

---

## 1. `gift.toml` Edition Epochs & The 30-Global-Keyword Freeze Law

### 1.1 Edition Epoch Semantics (`edition = "2027"`, `"2030"`, ...)

Every package declares its source language epoch in `gift.toml` (or inherits `[workspace.package].edition`):

```toml
[package]
name = "billing_core"
version = "1.4.0"
edition = "2027" # "2027" (v1.0) | "2030" (v2.0) | "2033" (v2.5)
```

1. **Edition Scope:** An `edition` governs **only** `P0`–`P3` frontend concerns:
   - Lexical/syntactic idioms (e.g., deprecating an older `v1.0` sugar in `"2030"`).
   - Default lint severity levels (e.g., promoting a `v1.0` `W-*` warning to an error in `"2030"`).
   - Standard library prelude alias bindings (`std.prelude.<edition>`), where older preludes remain permanently available in the offline sysroot.
2. **Invariance Across Editions:** Editions **never** alter:
   - `core_m0` Zone A memory layout, 5-arg `(&State, &mut StepScratch)` ABI, or `BoundedMap`/`BoundedSet` representation.
   - `GFI1 v2` canonical type/effect/wire-tag semantics or Tier 2 `BLAKE3("GIFT:FIELD:V2\0" || wire_name)` persistence hashes.
   - `PersistedCps<S>` `GSP2` frame encoding or `E2.Outbox` / `gift_idempotency` wire contracts.
   - Wall 2 `GFC1` proof obligations or the Evidence Lattice (`Proven ≻ Dst ≻ Trust`).
3. **10-Year Edition Support Window:** Every published edition epoch is guaranteed **minimum 10 years of Tier-1 compiler support** in `giftc` (e.g., `edition = "2027"` is first-class supported through at least `2037`).

---

### 1.2 Mixed-Edition Monorepo Interoperability via `GFI1 v2`

Inside a 1,000,000-LOC monorepo, teams upgrade independently without coordinating a flag-day migration:

```
monorepo/
├── gift.toml                     # [workspace] members = ["packages/*"]
├── packages/
│   ├── ledger_core/gift.toml     # edition = "2027" (v1.0, untouched legacy)
│   ├── settlement/gift.toml      # edition = "2030" (v2.0, uses Choreo + CALM)
│   └── api_gateway/gift.toml     # edition = "2027" (calls settlement directly)
```

#### Cross-Edition Compilation Pipeline
1. **Per-Package Frontend (`P0`–`P3`):** Salsa 2022 parameterizes `ParseQuery(FileId)` and `ResolveQuery(PkgId)` by `pkg.edition`. Package `ledger_core` (`"2027"`) and package `settlement` (`"2030"`) use their respective edition lexers/parsers/preludes.
2. **Canonical `GFI1 v2` Interface Boundary:** At `P3.5`, every package emits a `GFI1 v2` artifact. `GFI1 v2` is **edition-neutral**:
   - All types (`Decimal<S>`, `Money<C>`, `Order<Paid>`, `Str<N>`), row-effects (`! E`, `with Db + Net`), and `design` typestates serialize into identical `GFI1 v2` canonical records regardless of source edition.
   - New `v1.5`/`v2.0` metadata (e.g., `ChoreoProtocol` signatures, `CalmLattice` monotonicity certificates) are encoded in **forward-compatible TLV extension sections** (`0x0010+` range in `GFI1 v2`).
   - An `"2027"` package importing an `"2030"` package reads all standard types/functions/effects natively; if it attempts to invoke a `v2.0`-only surface construct without opting in, `P1` emits `E-ED-CROSS-BOUNDARY-FEATURE` with an actionable hint (`gift fix --edition 2030` or use the `std.*` wrapper).
3. **Zero-Cost Monomorphization & Single Binary:** `P7` (`gift-codegen-rust`) consumes unified `GFI1 v2` + `MemIR` across all packages, producing one static Rust-0 binary with zero FFI shims, zero serialization overhead, and zero duplicate stdlib copies.

---

### 1.3 Automated `gift fix --edition <next>` (`MachineApplicable` 100% Lossless AST Upgrades)

Upgrading a package from `edition = "2027"` to `edition = "2030"` is a deterministic, zero-data-loss pipeline built on `gift.diag.v1` and `TriviaMap`:

```
  gift fix --edition 2030 --pkg billing_core
     │
     ├─► 1. Snapshot & Baseline Verify: Run `gift check --json` + `gift verify` on current edition
     │
     ├─► 2. Edition Migration Pass (P0..P3.5): Emit `gift.diag.v1` spans with Applicability::MachineApplicable
     │      (Zero heuristics; every rewrite rule is a total function on typed CST + TriviaMap)
     │
     ├─► 3. Apply & Format: Rewrite CST nodes in-place, preserve 100% of TriviaMap comments,
     │      run canonical `gift fmt` (Rules F1..F10, Zero Column Alignment)
     │
     ├─► 4. Bump `gift.toml`: Set `edition = "2030"`
     │
     └─► 5. Post-Upgrade Equivalence Check: Re-run `gift check` + Wall 2 `gift verify`
            (Assert identical `GFI1 v2` public API hashes & identical `GFC1` proof verdicts)
```

#### Constitutional Rules for Edition-Breaking Changes
1. **The `MachineApplicable` Gate:** No syntax or idiom deprecation may ever be scheduled for a future edition unless the compiler team ships a **100% deterministic, context-free/type-directed `MachineApplicable` rewrite rule** (`E-ED-NOT-AUTOMATABLE` forbids manual-only breaking changes in the language RFC process).
2. **Two-Phase Deprecation:** Any idiom slated for removal in `edition = "2030"` must first emit `W-ED-DEPRECATED-IDIOM` with a `MachineApplicable` quick-fix in a `v1.x` minor release under `edition = "2027"`, giving teams unlimited time to migrate incrementally before bumping `gift.toml`.
3. **Zero Diff Noise:** Because `gift fmt` enforces the **Zero Column Alignment Law** (no vertical alignment across sibling lines), `gift fix --edition` produces minimal $O(1)$-line diffs per changed construct.

---

### 1.4 The Strict 30-Global-Keyword Freeze Law

Gift v1.0 locks **exactly 30 global reserved words**:

```
use      type     effect   fn       handle   spec     design   export   as       let
var      if       else     match    in       for      while    break    continue return
with     when     fail     catch    is       parallel race     self     true     false
```

**Constitutional Law:** Adding a 31st global reserved word in `v1.5`, `v2.0`, or any subsequent edition is **permanently prohibited** (`E-KW-RESERVED-FREEZE`). Every new language capability MUST be expressed through one of three zero-keyword mechanisms:

| Mechanism | How It Works | `v1.5` / `v2.0` Examples |
| :--- | :--- | :--- |
| **1. Contextual Keywords** | Parsed as `LowerIdent` in the lexer; promoted to a structural keyword **only** in an unambiguous LL(2) position where a value expression or identifier cannot occur. | `consensus`, `quorum`, `roles`, `choreo`, `calm`, `monotone`, `prove`, `tactic`, `poly`, `interval` |
| **2. `std.*` Effect & Type Modules** | Standard library modules under reserved `PkgId(0)` (`std`) exporting `effect`, `type`, `fn`, and `handle` definitions. | `std.consensus.{Raft, Paxos, Wal, NetMesh}`, `std.choreo.{Channel, Role}`, `std.calm.{LWWMap, EscrowMesh}` |
| **3. Existing 7-Construct Composition** | Reusing `effect`, `handle`, `design`, `spec` (`by <tactic>`), `with`, and `\|>` pipelines. | `by poly_cone`, `by interval_cert`, `with Raft.elect(...)`, `spec ... by calm` |

#### LL(2) Contextual Disambiguation Proof
All `v1.5` and `v2.0` contextual keywords obey the Gift LL(2) disjointness invariant established in M33 (`G-CTX-4`):
- **Top-level contextual items** (e.g., `choreo TransferFlow(...) { ... }`) are recognized only at module item position (`FIRST(Item)`), where the token immediately following the contextual keyword is an `UpperIdent` (`TransferFlow`) or `{`, whereas a normal expression cannot appear at top-level.
- **Inside `spec ... by <tactic>`**, the token after `by` is always in tactic position (`smt`, `induction`, `rank`, `dst`, `trust`, `poly_cone`, `interval_cert`, `calm`), never in expression position.
- **User variables** named `let quorum = 3`, `let roles = ...`, or `let calm = true` remain **100% valid** in every edition (`v1.0`, `v1.5`, `v2.0`).

---

## 2. `v1.5` Clean Extensions (Zero Breaking Changes)

All `v1.5` features ship under `edition = "2027"` (and `"2030"`) as purely additive `std.*` modules, contextual `spec` tactics, and `core_m0` / `gift-dst` capabilities.

### 2.1 Custom Raft / Paxos Consensus Primitives in `core_m0` + DST (`WAL` + `NetMesh`)

While Gift v1.0 provides single-cluster durable `design` persistence (`Db.tx`) and `PersistedCps<S>`, distributed systems teams building replicated state machines (distributed locks, metadata stores, custom consensus engines) need **deterministic, formally verified consensus state machines** that run inside Zone A (`core_m0`) with zero heap allocation and exhaustive DST fault injection.

#### Architecture: Zero-Alloc `core_m0` Consensus + `WAL` & `NetMesh` Effects
1. **Pure Zone A State Machine (`core_m0`):**
   - `std.consensus` provides `RaftNode<Cmd, N: UInt>` and `PaxosAcceptor<Val, N: UInt>` built strictly on `BoundedVec`, `BoundedMap`, and the 5-arg `core_m0` `(&State, &mut StepScratch) -> StepDecision` ABI.
   - Zero `async`/`await`, zero dynamic allocation, zero syscalls inside the consensus transition core.
2. **Explicit `Wal` and `NetMesh` Effects (`Zone B/C` Boundary):**
   - Consensus actions never perform I/O directly; they emit algebraic effect operations or `StepDecision` commands handled by `std.consensus.Wal` (append-only fsynced write-ahead log) and `std.consensus.NetMesh` (authenticated peer-to-peer message passing with `MonoTime` election/heartbeat timers).
3. **Deterministic Simulation Testing (`gift test --dst`):**
   - In DST mode, `Wal` and `NetMesh` bind to `gift-dst` simulated handlers supporting bit-exact **clock skew**, **asymmetric network partitions**, **packet reordering/duplication**, **crash-recovery with torn WAL tail truncation**, and **disk fsync stalls**.

```gift
use std.consensus.{RaftState, RaftMsg, Wal, NetMesh, Term, NodeId}

export design ConsensusLog<Cmd, const N: UInt>(id: NodeId) {
    raft: RaftState<Cmd, N>

    spec quorum_intersection:
        must forall t: Term, a: Set<NodeId>, b: Set<NodeId>.
            (a.len() > N / 2 && b.len() > N / 2) ==> !a.intersect(b).is_empty()
        by smt

    spec single_leader_per_term:
        must forall n1: NodeId, n2: NodeId, t: Term.
            (is_leader(n1, t) && is_leader(n2, t)) ==> n1 == n2
        by induction(step)

    spec log_matching_and_liveness:
        eventually committed_index >= proposed_index within 5s
        by dst(seed: 0x9F12_A001, faults: .PartitionAndCrash, runs: 10000)

    on step(msg: RaftMsg<Cmd>) -> Unit ! ConsensusErr
        with Wal + NetMesh
    {
        let decision = self.raft.on_message(msg, MonoTime.now())?
        if let Some(entry) = decision.wal_append {
            Wal.append_sync(entry)?
        }
        for out in decision.outbound {
            NetMesh.send(out.target, out.payload)?
        }
    }
}
```

- **Zero Breaking Changes:** Uses only existing `design`, `spec`, `on`, `with`, `effect`, `BoundedVec`, and `by smt` / `by induction` / `by dst`.

---

### 2.2 Expanded `PolyCone` / `IntervalCert` Automated Tactics for DeFi / AMM Invariants

Gift v1.0's Wall 2 `Tier 1` (`~1,450 LOC` QF_LIA + `carcara` Alethe) handles linear integer/fixed-point arithmetic (`Decimal<S>`, `Money<C>`, `0x08 EuclidScale`). However, DeFi Automated Market Makers (AMMs), bonding curves, and lending liquidation engines rely on **non-linear polynomial & rational invariants** ($x \cdot y \ge k$, constant-sum/constant-product hybrids, compound interest bounds, slippage curves) that fall into undecidable `QF_NIA` for raw SMT solvers.

`v1.5` introduces two **certificate-producing** automated tactics (`by poly_cone` and `by interval_cert`) that keep Wall 2's TCB minimal while automating non-linear proofs:

| Tactic | Mathematical Engine (Wall 1 Untrusted Search) | Wall 2 Checker (Trusted TCB Addition) | Target Domain |
| :--- | :--- | :--- | :--- |
| **`by poly_cone`** | Positivstellensatz / Sum-of-Squares (SOS) & Handelman polyhedral cone witness synthesis over `Decimal<S>` bounds. | Verifies algebraic polynomial identity $P(x) - \sum c_i \cdot Q_i(x) \equiv 0$ with $c_i \ge 0$ via exact rational polynomial normalization (`~280 LOC` in `gift-verifier`). | Constant-product AMMs ($x \cdot y \ge k$), fee-adjusted invariant monotonicity, multi-asset StableSwap bounds. |
| **`by interval_cert`** | Branch-and-bound affine/interval arithmetic (`IA`) + Taylor model enclosure over bounded `Decimal<S>` / `U128` domains. | Replays a flat DAG of interval/affine enclosure steps using exact rounded `I128`/`Decimal` bounds (`~220 LOC` in `gift-verifier`). | Slippage bounds, liquidation health-factor thresholds, compound interest & fee-rounding error bounds. |

#### Example: Constant-Product AMM Swap Invariant
```gift
use std.decimal.{Decimal}

export fn swap_x_for_y(
    x: Decimal<6>,
    y: Decimal<6>,
    dx: Decimal<6>,
    fee_bps: U16,
) -> Decimal<6> ! AmmErr {
    when x > 0.0 && y > 0.0 && dx > 0.0 && fee_bps <= 100
    let dx_net = dx * (10000 - fee_bps) / 10000
    let dy = (y * dx_net) / (x + dx_net)
    return dy
}

spec amm_k_non_decreasing(x: Decimal<6>, y: Decimal<6>, dx: Decimal<6>, fee_bps: U16):
    when x > 0.0 && y > 0.0 && dx > 0.0 && fee_bps <= 100
    let dy = swap_x_for_y(x, y, dx, fee_bps)?
    must (x + dx) * (y - dy) >= x * y
    by poly_cone
```

- **Wall 2 TCB Discipline:** Wall 1 performs the expensive SOS/interval search and emits a compact `GFC1` certificate (`0x0A PolyConeCert`, `0x0B IntervalCert`). Wall 2 **never** runs an optimizer or SMT solver for non-linear arithmetic—it only checks the finite algebraic certificate in $O(N)$ deterministic time.
- **Evidence Lattice Integration:** Both `by poly_cone` and `by interval_cert` produce **Tier `Proven`** evidence in the Evidence Lattice (`Proven ≻ Dst ≻ Trust`), seamlessly composable with `by smt` theorems.

---

## 3. `v2.0` Clean Extensions (Zero Breaking Changes)

All `v2.0` features ship under `edition = "2030"` (and remain callable from `"2027"` packages via `GFI1 v2` interfaces) using **0 new global keywords** and **0 `@` attributes**.

### 3.1 Full Choreographic Timed Affine MPST Across Distributed Services

Gift v1.0 provides single-service `Session<out Role>` capabilities, `PersistedCps<S>`, and `Outcome` lattice (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`). `v2.0` elevates this to **global choreographic programming** with **Timed Affine Multiparty Session Types (MPST)**—write one global multi-service protocol, and the compiler projects deadlock-free, timeout-bounded, affine-safe local endpoints for every participating service.

#### Syntax & 30-Keyword Compliance
Uses strictly contextual `choreo` and `roles` at item position + existing `with`, `parallel`, `race`, `fail`, `Duration`:

```gift
use std.choreo.{Channel, Deadline}

export choreo CrossServiceTransfer(
    roles Buyer, Ledger, Warehouse,
    amount: Money<Usd>,
    sla: Duration,
) -> Receipt ! TransferErr {
    // Global choreography: single source of truth for distributed protocol
    let reserve_ok = Buyer -> Ledger : ReserveReq(amount) within 500ms
    match reserve_ok {
        .Reserved(hold_id) => {
            // Parallel scatter-gather with automatic affine cancellation on failure
            parallel {
                Ledger -> Warehouse : AllocateStock(hold_id) within sla
                Warehouse -> Buyer : ShippingQuote within sla
            }
            Buyer -> Ledger : Commit(hold_id) within 500ms
            return Ledger -> Buyer : Receipt
        }
        .InsufficientFunds => {
            fail .InsufficientFunds
        }
    }
}
```

#### Formal Guarantees Projected by `P3.5` + Wall 2
1. **Endpoint Projection (EPP):** From one `choreo` definition, `P3.5` automatically generates typed local `fn` projections (`CrossServiceTransfer.as_Buyer`, `CrossServiceTransfer.as_Ledger`, `CrossServiceTransfer.as_Warehouse`) backed by `PersistedCps<S>` and `E2.Outbox`.
2. **Global Deadlock-Freedom & Liveness (`E-CHOREO-DEADLOCK`):** Because all message exchanges are derived from a single global choreography tree (with affine `Cont` cancellation on `fail`/`timeout`), communication deadlocks and mismatched send/recv pairs are **unrepresentable**.
3. **Timed SLA Soundness (`within <Duration>`):** Every arrow `A -> B : Msg within d` enforces `MonoTime` deadline propagation across services and binds into the `Outcome` lattice (`Cancel(tid, .Timeout)`), triggering LIFO `CompensateFrame` unwinds across all participating roles if any leg expires.
4. **Wire Compatibility:** Messages serialize with standard Gift Tier 2 `BLAKE3("GIFT:FIELD:V2\0" || wire_name)` CBOR tags, enabling N-1 / N+1 rolling upgrades across services.

---

### 3.2 Full CALM-Certified Geo-Replicated Active-Active CRDT / Escrow Meshes

For multi-region active-active deployments where cross-region synchronous consensus (`Raft`/`Paxos`) incurs unacceptable WAN latency, `v2.0` introduces **CALM (Consistency As Logical Monotonicity)** certified geo-replicated meshes via `std.calm` and contextual `by calm` proofs.

#### Core Principle
By the **CALM Theorem** (Hellerstein et al.), a distributed program has a **coordination-free, eventually consistent** implementation if and only if it is **logically monotone** with respect to set/lattice inclusion.

1. **Lattice & Escrow Primitives (`std.calm`):**
   - Built-in verified join-semilattices (`LWWMap<K, V>`, `ORSet<T>`, `GCounter`, `PNCounter`, `BoundedEscrow<C, N>`).
   - `BoundedEscrow<C, N>` generalizes Gift v1.0's `EscrowQuota` into a geo-replicated quota-splitting mesh: each region holds a local non-negative budget slice and can approve debits **coordination-free in 0 RTT**, rebalancing slices asynchronously when a region runs low.
2. **Static Monotonicity Checker (`by calm` / `E-CALM-NON-MONOTONE`):**
   - `P6` / Wall 2 verifies that every `on` handler inside a `calm` replicated `design` is **inflationary** ($s \sqsubseteq f(s, m)$) and **commutative/associative** under concurrent region merges ($f(f(s, m_1), m_2) = f(f(s, m_2), m_1)$).
   - Any non-monotone read-modify-write or negation-before-sync inside a coordination-free block is rejected statically with `E-CALM-NON-MONOTONE`, guiding the developer either to use `BoundedEscrow` or to elevate the operation to `std.consensus.RaftNode`.

```gift
use std.calm.{RegionId, BoundedEscrow, Mergeable}

export design GeoWallet(id: AccountId, region: RegionId) in Db {
    balance_escrow: BoundedEscrow<Money<Usd>, 8>

    spec coordination_free_safety:
        must forall r1: RegionId, r2: RegionId.
            total_allocated(balance_escrow) <= global_deposited(id)
        by calm

    on debit_local(amt: Money<Usd>) -> Unit ! WalletErr {
        // 0-RTT local approval if region's escrow slice >= amt
        self.balance_escrow.spend_local(self.region, amt)?
    }
}
```

---

### 3.3 Optional Interactive Proof Assistant Mode (`gift prove --interactive`) → Lean 4 / `GFC1 v3`

For deep algorithmic invariants, cryptographic protocols, or custom data-structure proofs that exceed automated `by smt`, `by induction`, `by poly_cone`, and `by calm`, `v2.0` adds an **optional** interactive proof assistant workflow—without ever turning Gift into a theorem-proving-first language for everyday engineers.

#### Workflow & Zero-Bloat Architecture
1. **CLI & LSP Integration:**
   - Engineers write normal Gift code and `spec` clauses. If an automated tactic times out or returns `CounterexampleFound`, they can optionally invoke `gift prove --interactive <spec_name>` (or click the `gift-lsp` CodeAction `"Open Interactive Proof"`).
   - `gift prove --interactive` launches a sidecar proof session (outside `giftc`'s fast path and outside Wall 2) that exports the exact `spec` goal + `core_m0` / `GFI1 v2` definitions to **Lean 4** (`.lean` sidecar file under `proofs/<pkg>/<spec>.lean`).
2. **Proof Certificate Export to `GFC1 v3`:**
   - Once the engineer completes the proof in Lean 4, `gift prove --export` compiles the Lean 4 kernel proof term into a compact, self-contained **`GFC1 v3` Dependent-Type / Lambek-Calculus Certificate** (`0x0C LeanKernelCert`), hashed with SHA-256 and pinned in `proofs.lock`.
3. **Wall 2 TCB Integrity:**
   - Wall 2 (`gift-verifier`) does **not** embed Lean 4! It checks `GFC1 v3` certificates using a tiny, standalone, deterministic proof-term checker (`~450 LOC` in `gift-verifier`), preserving Gift's minimal Wall 2 Trusted Computing Base and sub-50ms LSP responsiveness for everyone else.
4. **Evidence Lattice Promotion:**
   - Verified `GFC1 v3` proofs carry **Tier `Proven`** status, indistinguishable to downstream `spec` consumers from `by smt` or `by poly_cone`.

---

## 4. Diagnostic Error Codes & `gift.diag.v1` Integration

All evolution, edition, and `v1.5`/`v2.0` features integrate cleanly into Gift's 65+-code orthogonal diagnostic constitution (`17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`):

| Code | Pass | Trigger Condition | `gift.diag.v1` Action |
| :--- | :--- | :--- | :--- |
| **`E-ED-UNSUPPORTED`** | `P0` | `gift.toml` declares an unknown or retired `edition`. | Suggests valid supported editions (`"2027"`, `"2030"`). |
| **`E-ED-CROSS-BOUNDARY-FEATURE`** | `P1` | An `"2027"` package attempts to use a `v2.0` surface syntax construct. | Offers `MachineApplicable` `gift fix --edition 2030` or `std.*` fallback. |
| **`E-KW-RESERVED-FREEZE`** | `P0` | Internal compiler/RFC gate blocking any 31st global keyword. | Constitutional hard stop. |
| **`W-ED-DEPRECATED-IDIOM`** | `P1` | Usage of an idiom deprecated for the next edition epoch. | Carries `Applicability::MachineApplicable` CST rewrite span. |
| **`E-VER-POLYCONE-UNSOUND`** | `P6/W2` | `GFC1` `PolyConeCert` / `IntervalCert` failed Wall 2 algebraic check. | Reports exact polynomial/interval residual mismatch. |
| **`E-CHOREO-DEADLOCK`** | `P3.5` | Cyclic dependency or unguarded branch mismatch in `choreo` projection. | Highlights conflicting `Role -> Role` edges. |
| **`E-CALM-NON-MONOTONE`** | `P6` | Non-inflationary or non-commutative state mutation in `by calm` `design`. | Suggests `BoundedEscrow` or `std.consensus.RaftNode`. |

---

## 5. 10-Year Evolution & Compatibility Matrix (`2027`–`2036`)

| Release | Edition Epoch | Key Additions | Breaking Changes | Cross-Edition Interop | Wall 2 TCB Format |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`v1.0` (2027)** | `edition = "2027"` | 7 constructs, 30 keywords, 3-Zone (`core_m0`/`dist_m2`/`host_rt`), `PersistedCps<S>`, `by smt`/`induction`/`rank`/`dst`/`trust`. | Baseline Lock | `GFI1 v2` | `GFC1 v2` |
| **`v1.5` (2028/2029)** | `edition = "2027"` | `std.consensus` (Raft/Paxos in `core_m0` + `Wal`/`NetMesh` DST), `by poly_cone` & `by interval_cert` DeFi tactics. | **0** | 100% same edition | `GFC1 v2` (`0x0A`, `0x0B` TLVs) |
| **`v2.0` (2030)** | `edition = "2030"` | Choreographic Timed Affine MPST (`choreo`), CALM geo-replicated CRDT/Escrow meshes (`std.calm`, `by calm`), `gift prove --interactive` (Lean 4 → `GFC1 v3`). | **0** for `"2027"` pkgs; 100% `MachineApplicable` `gift fix --edition 2030` | `"2027"` ↔ `"2030"` seamless via `GFI1 v2` | `GFC1 v3` (backward-compatible with `v2`) |
| **`v2.5` (2033)** | `edition = "2033"` | Hardware enclave / TEE `core_m0` attestation targets, expanded `std.*` domain libraries. | **0** | `"2027"` ↔ `"2030"` ↔ `"2033"` | `GFC1 v3` |
| **`v3.0` (2036)** | `edition = "2036"` | 10-year milestone; `"2027"` remains Tier-1 supported through at least `2037`. | **0** without `MachineApplicable` `gift fix` | Full monorepo `GFI1 v2+` | `GFC1 v3+` |
