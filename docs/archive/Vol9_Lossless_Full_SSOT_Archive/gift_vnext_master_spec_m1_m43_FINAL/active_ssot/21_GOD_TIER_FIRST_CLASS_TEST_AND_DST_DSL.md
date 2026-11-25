# 21. God-Tier First-Class Testing, Property-Based, Mutation, Fault-Injection DST & Production Replay DSL (Gift v1.0)

**Status:** Normative Master Specification (Milestone 34 · Pure Design, Zero Rust Implementation)  
**Constitutional Compliance:**
- **ZERO `@` attributes** (`TokenKind::At` permanently banned via `E-SYN-NO-AT-ATTRS`; zero `@test`, `@prop`, `@dst`, `@pii`, or `@arbitrary`).
- **ZERO new global keywords** (strictly within the frozen 30 global reserved words of Gift v1.0; `example`, `property`, `simulate`, `expect`, `forall`, `cases`, `by`, `smt`, `dst`, `trust`, `induction`, `rank`, `old`, `sum`, `within`, `residual`, `unique`, `must`, `forbid`, `conserves`, `eventually`, `on`, `from`, `states`, `init`, `const`, `decide` are strictly contextual).
- **Cryptographic Separation Law (HC-03 / HC-09):** SHA-256 exclusively inside Wall 2 TCB (`GFC1 v2`, `GFI1 v2`, `sysroot_sha256`); BLAKE3 exclusively outside Wall 2 (`GFTREC01`, `GFTSPAN2`, `GSP2`, `GFENV1`, `GFTPC001`), using prefix-free domain tags `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`.
- **Wire Naming Separation Law (NC-04):** `GFTSPAN2` = debug/span symbol table exclusively; `GSP2` = `PersistedCps<S>` durable workflow checkpoints exclusively; `GFTREC01` (`*.gftr`) = production flight-recorder trace exclusively.
- **Zero Arbitrary Magic Limits:** All operational bounds are partitioned into Class 1 mathematical/physical invariants and Class 2 configurable `gift.toml` policies (`[limits.lsp]`, `[limits.vm]`, `[limits.dst]`, `[limits.verify]`).

---

## 1. Unified `spec` Verification Spectrum & Grammar

Gift v1.0 unifies unit tests, golden scenarios, property-based testing (PBT), Deterministic Simulation Testing (DST), and formal proofs inside a single zero-`@` `spec` construct. Every executable verification clause lives alongside the `must`, `forbid`, `conserves`, `eventually`, and `unique` laws it validates—and is **automatically stripped** from production release binaries (`gift build --release`) while remaining first-class in `gift-vm`, `gift test`, `gift sim`, and `gift-lsp`.

### 1.1 LL(1) Contextual Grammar (Zero New Global Keywords)

Inside a `spec [UpperIdent] { ... }` block (or inline `spec { ... }` at the tail of a `design` block), the three executable verification clauses have pairwise-disjoint contextual `FIRST` sets, preserving 100% LL(1) parsing:

```ebnf
SpecItem        := SpecLawClause
                 | SpecExampleClause
                 | SpecPropertyClause
                 | SpecSimulateClause
                 | SpecOnScope
                 | SpecGhostDecl ;

SpecExampleClause := "example" StrLit [ "expect" ExpectOutcome ] Block ;

SpecPropertyClause := "property" StrLit
                      [ "cases" IntLit ]
                      "forall" "(" ParamList ")"
                      [ "when" Expr ]
                      [ "expect" ExpectOutcome ]
                      Block ;

SpecSimulateClause := "simulate" StrLit
                      [ "(" SimArgList ")" ]
                      [ "with" HandlerExpr { "," HandlerExpr } ]
                      Block ;

SimArgList      := SimArg { "," SimArg } [ "," ] ;
SimArg          := LowerIdent ":" Expr ;        (* e.g. seed: 42, steps: 500, tenants: 4 *)

ExpectOutcome   := "Ok" "(" Pat ")"
                 | "Err" "(" Pat ")"
                 | "Halt"
                 | Expr ;
```

**Lexical & Grammar Guarantees:**
1. **Strict Contextual Recognition:** `example`, `property`, `simulate`, `forall`, `cases`, and `expect` are lexed as `LowerIdent` tokens and recognized only at statement-start or header positions inside `spec { ... }`. They remain valid variable, field, and function names everywhere else in Gift.
2. **Trailing `expect` or Block-Internal `expect`:**
   - An `example` may declare a concise trailing outcome (`example "rejects negative" expect Err(.NegativeAmount) { ... }`) **or** use inline `expect <expr>` / `expect <expr> == <expected>` assertions inside the block body (`example "computes fee" { let f = fee(100); expect f == 3 }`).
3. **Anti-Reward-Hacking (`spec_immutable: true`):** All `spec` blocks emit `"spec_immutable": true` in `gift.diag.v1` JSON diagnostics, preventing autonomous coding agents from weakening or deleting failing `example`/`property`/`simulate` clauses to pass CI.

### 1.2 The 5-Tier Verification & Evidence Spectrum

| Tier | Construct / Command | Engine | Latency Target | Evidence Lattice Rank | Primary Failure Mode Caught |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **T0: Unit & Golden** | `spec example "..." { ... expect ... }` | `gift-vm` (`GFVM1`) | `<= 50 ms` p50 | Executable Witness | Regressions, concrete edge cases, PM sign-off scenarios |
| **T1: Property / Fuzz** | `spec property "..." forall(...) { ... }` | `gift-vm` / `bolero` + SMT boundary seeder | `100 ms – 2 s` | `Evidence::Dst` (if `by dst`) | Arithmetic edge cases, parser/codec round-trips, algebraic laws |
| **T2: Chaos DST** | `spec simulate "..." with Chaos { ... }` | `SimRuntime` (`EventPQ`, `ChaCha8Rng`, `MemDb`) | `50 ms – 10 s` | `Evidence::Dst` | Race conditions, split-brain, commit-ack drops, Saga leaks, liveness stalls |
| **T3: Symbolic Mutation** | `gift verify --mutate-spec` | `cvc5` + `MARCO` MUS | `1 s – 15 s` | Spec Completeness Audit | Under-specified `spec` clauses, missing `when` guards, vacuous transitions |
| **T4: Formal Proof** | `must` / `forbid` / `conserves` / `unique` | Tier 1 (`<5 ms`) -> `cvc5` -> Wall 2 (`GFC1 v2`) | `< 5 ms` / `<= 5 s` | `Evidence::Proven` | Exhaustive mathematical invariants across all inputs |

**Evidence Lattice Law (`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`):**  
`Evidence::Proven` (`by smt`, `by induction`, `by rank`) $\sqsupset$ `Evidence::Dst` (`by dst`) $\sqsupset$ `Evidence::Trust` (`by trust`). A `by smt` proof may **never** import or rely on a lemma established only `by dst(...)` or `by trust(...)`. `example`, `property`, and `simulate` automatically assert all enclosing `spec` laws (`must`, `forbid`, `conserves`, `unique`) at runtime, acting as fast falsifiers before or alongside SMT proving.

---

## 2. Tier 0: `example "..." { ... expect ... }` on `gift-vm`

### 2.1 Execution Semantics & Enclosing Law Auto-Checking

When an `example` block executes:
1. **Isolated Ephemeral Environment:** Each `example` runs in a fresh `SafeBumpSlab` arena and an empty synchronous `MemDb.fresh()` + `SimClock.at(WallTime.epoch())`, with zero shared mutable state across examples.
2. **Automatic Enclosing-Law Verification:** If the `example` is nested inside a `design D { ... spec { ... } }` or `spec` module block, every `on` transition and `fn` call inside the `example` automatically evaluates all enclosing `when`, `must`, `forbid`, `conserves`, and `unique` invariants at step boundaries.
3. **Structured `expect` Evaluation:**
   - `expect cond`: fails with `E-VER-EXAMPLE-FAILED` if `cond == false`, capturing the exact source span and evaluated operands.
   - `expect lhs == rhs`: renders a structural Gift-native diff (`Money<Usd>.from_cents(900) != Money<Usd>.from_cents(901)`) without exposing internal Rust representations.
   - Trailing `expect Ok(pat)` / `expect Err(pat)`: binds the block's final `Result<T, E>` value against `pat` (e.g., `expect Err(.InsufficientFunds)`).

### 2.2 Sub-50ms `gift-vm` (`GFVM1`) Pipeline & IDE Gutter

- **Zero-`rustc` Compilation:** `gift-lsp` lowers `P0..P4` `CirBody` directly into `GFVM1` 16-byte register bytecode using shared `gift-core-axioms::kernels` (guaranteeing bit-exact parity with Path A compiled Rust).
- **Fuel & Memory Safety:** Execution is bounded by `[limits.lsp].inline_eval_timeout_ms` (`50 ms` default), `inline_eval_fuel`, and `[limits.vm].max_arena_bytes`. Non-terminating loops inside `example` trap deterministically with `Trap::OutOfFuel` (`E-DST-FUEL-EXHAUSTED`) rather than hanging the IDE.
- **Gutter & CodeLens:** Every `example` renders an inline gutter badge (`✓ 1.4ms`, `✗ Failed`, `▶ Run`) and hover cards displaying evaluated `expect` values and virtual-clock timestamps.

---

## 3. Tier 1: `property "..." forall(...) { ... }`

### 3.1 Syntax & `when`-Guided `Arbitrary` Generation

```gift
spec {
  property "discount preserves non-negative bounded total"
    cases 500
    forall(price: Money<Usd>, bps: U16)
    when price.cents() >= 0 && price.cents() <= 1_000_000_00 && bps <= 10_000
  {
    let discounted = apply_discount(price, DiscountBps.from_u16(bps)?)
    expect discounted.cents() >= 0
    expect discounted.cents() <= price.cents()
  }
}
```

1. **Zero-`@` `Arbitrary` Synthesis (`P3.75`):** Types used in `forall(...)` automatically derive structural generators at compile time via `P3.75` `std.reflect` (respecting the `opaque type` firewall `E-REFLECT-OPAQUE-TYPE` and `Secret<T>` non-leakage `E-IFC-SECRET-LEAK`). Custom generators are expressed as standard functions returning `Gen<T>` (no `@arbitrary` attributes).
2. **Precondition-Guided Sampling (`when Expr`):** Instead of naive rejection sampling that stalls on narrow predicates (e.g., `bps <= 10_000` out of `U16`), `gift-verify` extracts linear/interval bounds from `when Expr` at `P6` to clamp generator domains directly (falling back to bounded rejection up to `[limits.dst].max_filter_rejects_per_case`, default `64`, emitting `W-DST-FILTER-STARVED` if exceeded).

### 3.2 Hybrid SMT-Guided Boundary Seeding + `proptest`/`bolero` Shrinking

Every `property` run executes in **two deterministic phases** seeded by `ChaCha8Rng` (recorded on failure as `seed: 0x...`):

1. **Phase A — SMT-Guided Boundary Seeding (First ~15% of `cases`):**
   - `gift-verify` queries the `when` constraints, `design` invariants, and branch conditions inside the property body to extract extreme boundary tuples: integer endpoints (`0`, `-1`, `1`, `I64.MIN`, `I64.MAX`, `Decimal<S>` scale boundaries), empty/full `BoundedVec<T, N>` (`len == 0`, `len == N`), and enum variant boundaries.
   - These SMT-derived boundary vectors execute **first** in `gift-vm`, catching off-by-one and overflow bugs in `< 5 ms` without waiting for random luck.
2. **Phase B — Coverage-Guided Fuzzing & Structural Shrinking (`proptest` / `bolero`):**
   - Remaining cases run `proptest`-style structured shrinking (in `gift-vm`) or `bolero` coverage-guided fuzzing (in `gift test --fuzz`).
   - On failure, the shrinker minimizes the failing input tuple while **preserving the `when` predicate** (never shrinking into an invalid input that violates `when`) and emits a copy-pasteable `spec example "..."` regression snippet.

---

## 4. Tier 2: `simulate "..." with Chaos { ... }` (DST)

`simulate` executes unmodified production `design` state machines, `PersistedCps<S>` workflows, and `Db.tx` / `E2.Outbox` sagas inside `SimRuntime` (Tier 2 `rt-sim`) with **100% bit-exact determinism**.

### 4.1 Deterministic Simulation Kernel (`SimRuntime`)

| Subsystem | Production (`rt-prod`) | Simulation (`rt-sim` via `with Chaos`) | Determinism Guarantee |
| :--- | :--- | :--- | :--- |
| **Scheduler** | OS threads / Tokio | Single-threaded `EventPQ` | Lexical key: `(virtual_time_ns, priority, node_id, seq_no)` |
| **PRNG** | `OsRng` | `ChaCha8Rng` | Single root seed (`seed: u64`); hierarchical stream split per node/fault |
| **Clocks** | Kernel `CLOCK_MONOTONIC` / `UTC` | Virtual `MonoTime` + `WallTime` | Advances only on `EventPQ` pop or explicit `Chaos.skew_clock(...)` |
| **Database** | Postgres (`sqlx` + `FOR UPDATE`) | Synchronous `MemDb` + `MemWal` | Enforces identical `ORDER BY entity_id ASC`, `REPEATABLE READ`, and RLS `Tenant` checks |
| **Network / RPC** | `reqwest` / TCP | `SimNet` virtual channels | Message-level delay, reorder, drop, duplicate, and partition matrix |
| **Trace IDs** | `OsRng` W3C `TraceCtx` | `ChaCha8Rng`-minted `TraceCtx` | Bit-exact `trace_id` / `span_id` across `gift replay` |

### 4.2 The 8-Operator `Chaos` Fault Algebra

`Chaos` is a first-class `std.sim` composite effect handler configured via fluent builder methods or block-scoped `Chaos.*` directives:

1. **Network Partitions (`Chaos.partition(nodes, duration)` / `sim_net.isolate(a, b)`):** Drops or blackholes RPCs between partition groups and heals deterministically at `virtual_time + duration`.
2. **Packet Drop, Reorder & Duplication (`drop_rate`, `duplicate_rate`, `jitter`):** Tests `Idempotent` and `Reconcilable` `E2` endpoints under at-least-once delivery.
3. **Postgres `commit-ack` Drop (`db_commit_ack_drop_rate`):** Commits the transaction in `MemDb` **but returns `DbErr.ConnectionLost` to the caller**, simulating the classic distributed systems split where a client cannot tell whether a `Db.tx` committed before the network died. Verifies that `with Db.tx(idempotency: cmd.key)` prevents double-execution on retry.
4. **Crash / `Halt` Injection (`halt_probability`, `Chaos.halt_node(id)`):** Injects `Outcome::Halt` at arbitrary `PersistedCps<S>` yield points or Saga `compensate` steps, verifies `Halt` dominance over `race` joins and LIFO `ScopeLease` freeze, then restarts the node from `MemWal` + `GSP2` checkpoints.
5. **Virtual Clock Skew & WallTime Jumps (`clock_skew_max`, `Chaos.jump_wall_clock(delta)`):** Advances or rewinds `WallTime` independently across nodes (testing `WallTime` lease expiry and `DurableLease.reverify()`) while preserving `MonoTime` monotonicity.
6. **Outbox & CPS Resume Delay (`outbox_delay`, `cps_resume_jitter`):** Delays `E2.Outbox` workers and `PersistedCps<S>` resumptions to expose `StaleView<D<S>>` races and expired-timeout `compensate` paths.
7. **Byzantine / Untrusted Ingress (`fuzz_untrusted`):** Injects malformed `Untrusted<T>` payloads and adversarial `SimLlm` proposals against Zone A `TaintGate` airlocks.
8. **Resource & Quorum Degradation (`disk_full_rate`, `lock_contention_delay`):** Exercises `MemWal` backpressure and `FOR UPDATE` contention across concurrent tenants.

### 4.3 Continuous Safety & Quiescence Liveness Checking

During a `simulate` run:
- **After every single `step()` (`EventPQ` dispatch):** `SimRuntime` evaluates all active `spec` safety laws (`must`, `forbid`, `conserves`, `unique`) across all simulated entities and tenants. A violation halts simulation immediately at exact `(seed, step_seq)`.
- **At Quiescence (after `Chaos.heal_all()` + drain):** `SimRuntime` drains remaining `E2.Outbox` and `PersistedCps<S>` queues up to `[limits.dst].quiescence_timeout` and checks all `eventually ... within Duration` liveness laws.

### 4.4 `ddmin_dst` 1-Minimal Trace Shrinking

When `simulate` fails at `(seed, N_steps)` under a multi-fault `Chaos` schedule, raw traces may contain hundreds of irrelevant background ticks. `SimRuntime` runs **delta-debugging (`ddmin_dst`)**:

1. **Trace Representation:** A simulation run is parameterized by a finite fault-event tape $T = [(t_1, \text{op}_1), \dots, (t_k, \text{op}_k)]$ (injected drops, `commit-ack` drops, `Halt`s, skews, and client commands) plus deterministic `ChaCha8Rng` sub-seeds.
2. **Binary Chunk Removal (`ddmin`):** `ddmin_dst` partitions $T$ into $m$ chunks (starting at $m = 2$, doubling on failure to isolate) and re-runs `SimRuntime` deterministically on $T \setminus C_i$:
   - Commands belonging to unrelated tenants or non-failing entities are pruned first (tenant-aware coarse pass).
   - Fault injections that do not alter the failure outcome are removed.
   - Finally, single-event removal continues until **no single event can be removed** while still reproducing the same `SpecViolation` (`1`-minimal trace).
3. **Output:** Prints the exact 1-minimal `simulate` reproduction block, minimal `(seed, step_seq)` coordinates, and exports a `.gftr` trace or `example` regression test on demand.

---

## 5. 3-Stage Symbolic Mutation Testing (`gift verify --mutate-spec`)

High test pass rates can mask weak specifications (e.g., forgetting `when amount.cents() > 0` or writing `balance >= 0` when `balance > 0` was intended). `gift verify --mutate-spec` audits **specification strength** in 3 stages:

| Stage | Operation | Engine | Output |
| :--- | :--- | :--- | :--- |
| **Stage 1: Mutant Generation** | Applies semantic mutation operators to `spec` laws (`when`, `must`, `forbid`, `conserves`) and `on` guard conditions: relational flips (`<` ↔ `<=`, `>` ↔ `>=`, `==` ↔ `!=`), arithmetic flips (`+` ↔ `-`, `*` ↔ `/`), boolean weakening (`&&` → `||`, dropped conjunct), and boundary off-by-one shifts (`x` → `x + 1`). | `P4` CIR Mutator | Set of candidate mutants $\mathcal{M} = \{M_1, \dots, M_k\}$ |
| **Stage 2: Symbolic Equivalence Elimination** | Queries `cvc5` with $\neg(\text{Orig} \iff M_i)$ under the enclosing `design` invariants and `when` domain constraints. If `UNSAT`, $M_i$ is **provably equivalent** to the original spec and eliminated automatically (solving the classic equivalent-mutant problem). | `SmtWorkerPool` (`cvc5`) | Non-equivalent surviving mutants $\mathcal{M}_{\text{live}}$ |
| **Stage 3: Witnessing & Classification** | For each $M_i \in \mathcal{M}_{\text{live}}$, `gift-verify` runs existing `example`/`property`/`simulate` tests and `cvc5` model extraction (`SAT` witness for $\text{Orig} \oplus M_i$):<br>• **Killed:** An existing `example`/`property`/`simulate` fails under $M_i$.<br>• **Survived (`W-MUT-SURVIVED` / `E-MUT-WEAK-SPEC` in `--strict`):** No test distinguishes $M_i$ from `Orig`. `gift-verify` emits the exact SMT-synthesized input witnessing $\text{Orig} \oplus M_i$ as a ready-to-paste `spec example`. | `gift-vm` + `cvc5` | Mutation score `%`, surviving mutant list, and auto-generated `example` witnesses |

---

## 6. SMT-Synthesized Executable Examples (`gift spec examples`)

To close the **Spec-to-Intent Gap** (where formal `must`/`conserves` laws are mathematically sound yet subtly misaligned with business intent), `gift spec examples` translates formal `spec` clauses into concrete, human-readable business scenarios for Product Manager (PM) sign-off:

```bash
gift spec examples packages/orders/src/order.gift --target Order.refund
```

1. **3 Positive Scenarios:** `cvc5` solves for 3 distinct, non-trivial `SAT` models satisfying `when` + `must` + `conserves` (partitioned across distinct `states {}` branches or boundary regimes: nominal case, exact zero/threshold case, multi-currency or max-cap case).
2. **3 Boundary-Negative Scenarios:** `cvc5` + `MARCO` MUS negates each `when` / `forbid` gate one-by-one while minimizing distance to the valid boundary (`|x - boundary| == 1` in minor units), producing 3 minimal failing scenarios (e.g., `Money<Usd>.from_cents(10_001)` against a `$100.00` cap).
3. **Native Gift Decoding & `gift doc` Badges:**
   - Bitvectors and scaled integers are decoded back into native Gift constructors (`Money<Usd>.from_cents(10_000)`, `Order<Paid>`, `Duration.from_s(30)`).
   - Running `gift spec examples --write` appends them as `spec example "..."` blocks tagged for PM review; `gift doc` renders each verified `example` with a live **`✓ Verified (gift-vm)`** badge directly in generated documentation.

---

## 7. Production Flight Recorder (`GFTREC01`) -> `gift replay`

Production incidents in Gift v1.0 are captured into an append-only, zero-PII binary flight recorder (`*.gftr`) and reproduced bit-for-bit locally inside `gift-lsp` with **one command**.

### 7.1 `GFTREC01` Wire Format & 4 Monotonic-Tick Streams

- **Container:** Canonical Little-Endian + RFC 8949 Canonical CBOR (`GFCBOR1`), BLAKE3-checksummed per frame (`GIFT:REC:TRACE:V1\0`).
- **96-Byte Header:** `magic("GFTREC01")`, `version(1)`, `flags`, `build_hash([u8; 32])`, `epoch_id(u64)`, `unicode_ver` (`"16.0.0"`), `design_id_hash([u8; 32])`, `initial_state_hash([u8; 32])`, `config_digest([u8; 32])`, and scrubbed `SimConfig`.
- **4 Interleaved Monotonic-Tick Streams:**
  1. `InitialSnapshot`: Pre-window `State` CBOR + active `PersistedCps<S>` `GSP2` frames + `GFCAS2` blob hashes.
  2. `event_stream`: `(seq, logical_tick, trace_ctx, event_cbor, state_hash_before, decision_tag, state_hash_after)`.
  3. `host_outcomes`: Every Zone C `HostCall` boundary: `(call_id, adapter_id, op_id, request_digest, Ok(cbor) | Err(HostFailure) | Panic(HostPanicErr), sim_clock_ns, rng_draw)`.
  4. `fault_markers`: `AmbiguousHalt`, `StepRejectAnomaly`, `SagaCompensateStart/Fail`, `SigtermInjected`, `LeaseExpired`, `HostPanic`.
- **Non-Blocking Capture:** Emitted via wait-free SPSC ring buffer (`rtrb`), flushed per-entity on fault trigger or `SIGTERM` Shutdown Phase 5; zero blocking in Zone A `core_m0` or `Db.tx`.

### 7.2 Zero-PII Pseudonymization (`Secret<T>` & `SealedPii<T>`)

Production `.gftr` files are safe to download to developer laptops without production KMS decryption keys:
1. **`Secret<T>` Structural Absence (`E-SEC-001` / `E-OBS-SECRET-LEAK`):** `Secret<T>` is forbidden inside `State`, `Event`, and `PersistedCps<S>`. At Zone C `HostCall` boundaries, `Secret<T>` payloads are **never** written to `GFTREC01`; only their `request_digest` (BLAKE3) is recorded.
2. **`SealedPii<T>` Pseudonymization (`GFENV1`):** Fields typed `SealedPii<T>` (or configured under `[privacy.scrub]` in `gift.toml` with `Hash | Mask | Drop`—zero `@pii` attributes) are scrubbed before leaving production:
   - `Hash`: Per-incident keyed BLAKE3 (`GIFT:REC:PII:V1\0`) preserving **equality** (`a == b` in production remains `hash(a) == hash(b)` in replay) and `Str<N>` byte-length bounds.
   - `Mask` / `Drop`: Recorded as an opaque `GFENV1` ciphertext envelope + structural tag/length metadata.
   - Local `gift replay` executes deterministic state transitions without decryption keys and renders `<Redacted:SealedPii>` in the IDE watch panel.

### 7.3 1-Command Local DST Reproduction in `gift-lsp`

```bash
gift replay incident_2026_11_24.gftr --ide
# Headless CI / CLI flags:
gift replay incident_2026_11_24.gftr --verify-hashes --shrink --to-dst-test packages/orders/src/order_sim.gift
```

**Execution Flow Inside `gift-lsp`:**
1. **Build & Symbol Alignment:** Checks `build_hash` in `incident.gftr` against the local or OCI-fetched `GFTSPAN2` symbol table (`E-RPL-BUILD-MISMATCH` if mismatched, offering `--checkout-commit` hint).
2. **Deterministic Hydration:** Hydrates `SimRuntime` (`EventPQ`, `MemDb`, `ReplayHostDriver`) from `InitialSnapshot` (`GSP2` + `GFCBOR1`) and replays `event_stream` + `host_outcomes` tick-by-tick.
3. **Hash-Chain Verification:** Asserts `computed_state_hash == state_hash_after` at every single step (`E-RPL-DIVERGENCE` on any mismatch).
4. **Native DAP Time-Travel:** Developers scrub `Step Forward`, `Step Back` (`reverseContinue`), or `Jump to Step(seq)` directly in `.gift` source with zero generated Rust (`_sN`, `.rs`) leakage.
5. **1-Click `spec simulate` Export:** Clicking **"Export as `spec simulate`"** runs `ddmin_dst` over the captured trace and writes a minimal, self-contained `spec simulate` regression block ready to commit.

---

## 8. Complete Worked Examples (100% Valid M33 Syntax)

### 8.1 Multi-Tenant Saga Fault-Injection `simulate` Block

```gift
// packages/orders/src/order_sim.gift
use std.money.{Money, Usd}
use std.sim.{Chaos, SimNet, SimDb, SimClock}
use orders.order.{Order, OrderId, OrderErr, IdempotencyKey}
use ledger.account.{Account, AccountId}

spec MultiTenantSagaChaos {
  conserves "total USD across tenant escrow and merchant accounts":
    sum a in accounts => a.balance.cents()

  eventually "every paid order either ships or fully refunds"
    all_orders_settled() within 30s
    by dst(seeds: 1000, steps: 800, faults: [.Partition, .CommitAckDrop, .Halt, .ClockSkew])

  simulate "multi-tenant saga survives partition, commit-ack drops, halt, and clock skew"
    (seed: 42, steps: 600, tenants: 3)
    with Chaos {
      // 1. Network partition between order service and ledger for 5s
      SimNet.partition([.OrderSvc], [.LedgerSvc], duration: 5s)
      // 2. Postgres commits Db.tx but drops commit-ack 20% of the time
      SimDb.set_commit_ack_drop_rate(0.20)
      // 3. Inject Halt mid-Saga and restart from GSP2 checkpoint
      SimNet.set_halt_rate(0.05)
      // 4. Skew WallTime across nodes by +/- 12s while MonoTime stays monotonic
      SimClock.set_wall_skew_bound(12s)

      let t1 = SimDb.create_tenant("tenant_alpha")
      let t2 = SimDb.create_tenant("tenant_beta")

      parallel {
        with t1 {
          let key = IdempotencyKey("ord_alpha_001")
          let res = run_checkout_saga(key, amount: Money<Usd>.from_cents(12_500))
          expect res is Ok(_) || res is Err(.Compensated)
        }
        with t2 {
          let key = IdempotencyKey("ord_beta_001")
          let res = run_checkout_saga(key, amount: Money<Usd>.from_cents(8_900))
          expect res is Ok(_) || res is Err(.Compensated)
        }
      }

      // Heal all faults and drain E2.Outbox + PersistedCps<S> to quiescence
      Chaos.heal_all()
      SimNet.drain(within: 30s)

      // Retry with identical idempotency keys must never double-charge
      with t1 {
        let retry = run_checkout_saga(IdempotencyKey("ord_alpha_001"), amount: Money<Usd>.from_cents(12_500))
        expect retry is Ok(_) || retry is Err(.Compensated)
      }
      expect all_orders_settled()
    }
}
```

### 8.2 SMT-Guided `property` Test with `when` Guard & Conservation

```gift
// packages/orders/src/pricing_spec.gift
use std.money.{Money, Usd}
use orders.pricing.{DiscountBps, apply_split_discount}

spec PricingLaws {
  property "split discount conserves total cents and never underflows"
    cases 1000
    forall(subtotal_cents: I64, fee_cents: I64, bps: U16)
    when subtotal_cents >= 0
      && subtotal_cents <= 10_000_000
      && fee_cents >= 0
      && fee_cents <= 500_000
      && bps <= 10_000
  {
    let subtotal = Money<Usd>.from_cents(subtotal_cents)
    let fee = Money<Usd>.from_cents(fee_cents)
    let rate = DiscountBps.from_u16(bps)?

    let split = apply_split_discount(subtotal, fee, rate)

    expect split.discounted.cents() >= 0
    expect split.saved.cents() >= 0
    expect split.discounted.cents() + split.saved.cents() == subtotal.cents() + fee.cents()
  }
}
```

---

## 9. Diagnostic, Limit & SLO Reference

### 9.1 Diagnostic Codes (`P6` / `P7` / `L5`)

| Code | Severity | Pass | Trigger Condition |
| :--- | :--- | :--- | :--- |
| `E-VER-EXAMPLE-FAILED` | Error | `gift-vm` | `spec example` `expect` assertion failed. |
| `E-VER-SPEC-FALSIFIED` | Error | `P6` | `cvc5` or `property` falsifies `spec` law with concrete counterexample. |
| `E-VER-ASSUMPTION-WEAKER-THAN-PROOF` | Error | `P6` | `by smt`/`by induction` depends on `by dst` or `by trust` lemma. |
| `E-VER-TRUST-EXPIRED` | Error | `P6` | `by trust(..., expires)` date elapsed in CI/release build. |
| `E-DST-FAULT-INVARIANT` | Error | `rt-sim` | `spec simulate` violated `must`/`forbid`/`conserves`/`unique` at `(seed, step_seq)`. |
| `E-DST-LIVENESS-TIMEOUT` | Error | `rt-sim` | `eventually ... within` failed to hold at `SimRuntime` quiescence. |
| `E-DST-FUEL-EXHAUSTED` | Error | `gift-vm` | `example`/`property` exceeded `[limits.lsp].inline_eval_fuel`. |
| `W-DST-FILTER-STARVED` | Warning | `gift-vm` | `property` `when` predicate rejected `> max_filter_rejects_per_case` samples. |
| `E-MUT-WEAK-SPEC` | Error | `P6` | `gift verify --mutate-spec --strict` found surviving non-equivalent mutant. |
| `W-MUT-SURVIVED` | Warning | `P6` | Non-equivalent mutant survived `example`/`property`/`simulate` suite. |
| `E-RPL-BUILD-MISMATCH` | Error | `L5` | `GFTREC01` `build_hash` mismatches local/OCI `GFTSPAN2` symbol table. |
| `E-RPL-DIVERGENCE` | Error | `L5` | `gift replay` computed `state_hash_after` diverged from `GFTREC01` log. |

### 9.2 Class 2 `gift.toml` Policies & Performance SLOs

```toml
[limits.dst]
default_property_cases = 500
max_filter_rejects_per_case = 64
default_sim_steps = 1000
quiescence_timeout_ms = 30000
ddmin_max_iterations = 256

[limits.verify]
mutate_max_mutants_per_fn = 64
mutate_smt_equiv_timeout_ms = 500
```

| Operation | SLO Target | Execution Engine |
| :--- | :--- | :--- |
| `spec example` inline gutter run | `<= 50 ms` p50 | `gift-vm` (`GFVM1`) + `MemDb.fresh()` |
| `spec property` (500 cases + SMT seeds) | `<= 500 ms` p50 | `gift-vm` + Tier 1 / `cvc5` boundary seeder |
| `spec simulate` (600 steps + `ddmin_dst`) | `<= 2.0 s` p50 | `SimRuntime` (`EventPQ`, `ChaCha8Rng`, `MemDb`) |
| `gift replay incident.gftr --ide` jump | `<= 150 ms` | `GSP2` checkpoint restore + `GFTREC01` fast-forward + `GFTSPAN2` |
