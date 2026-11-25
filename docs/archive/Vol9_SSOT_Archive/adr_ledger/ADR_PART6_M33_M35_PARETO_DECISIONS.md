# Gift v1.0 Master Architecture Decision Record (ADR) Encyclopedia
## Part 6: M33–M35 Pareto Decisions, Cross-Feature Coherence Locks, Ergonomic Type/Effect/Proof Automation & 10-Year Evolution Constitution (ADR-043 – ADR-052)

**Document Status:** Architecture-Frozen, Adversarially Hardened Single Source of Truth (SSOT)  
**Spec Coverage:** Milestones 33–35 Reconciliation (`gift_vnext_master_spec_m1_m34` & M35 Pareto Synthesis)  
**Scope:** Pure Design Documentation (Zero Rust Implementation) — Trait-Free Coherent Polymorphism, Typestate × CPS Soundness, Saga Idempotency Tombstones, Split $O(N)$ Grammar Disambiguation, Flow-Sensitive Arithmetic, Hybrid Row Inference & ACI Error Unions, Zero-Keyword Dimensional/Linear Types, Zero-Ceremony Proof Automation, 1-Level Placeholder Lambdas, and the 10-Year Edition Evolution Constitution  
**Companion Specifications:** `00_INDEX.md`, `01_SUPREME_INTENT_GRAMMAR_M29_M30.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md`, `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md`, `14_GOD_TIER_SCHEMA_MIGRATION_AND_ROLLING_EVOLUTION.md`, `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md`, `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`, `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md`, `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `22_GOD_TIER_HUMAN_AI_SYNERGY_AND_HALLUCINATION_IMMUNITY.md`, `26_GOD_TIER_V1_TO_V2_EVOLUTION_ROADMAP.md`, `27_GOD_TIER_THIRD_HOSTILE_AUDIT_FINAL_VERIFICATION.md`, `APPENDIX_A_FROZEN_EBNF.ebnf`, `ADR_PART1..PART5`

---

## Executive Index of Part 6 Decisions

| ADR ID | Decision Title | Core Locked Invariant | Primary Milestone Locks |
| :--- | :--- | :--- | :--- |
| **ADR-043** | Trait-Free Polymorphism via `effect` + `coherent handle` vs. Separate `trait`/`impl` | **Algebraic-Effect-as-Typeclass Unification**; 2 disjoint disciplines (`coherent handle` global/Pure/`!CPS`/0%-vtable vs. scoped `handle`/`with` DST-mockable); per-`PkgId` Ordered Covered-Type orphan rule; zero specialization; `P3.75 const` `derive` | M23, M32, M33 (`15_...md`) |
| **ADR-044** | Automatic `StaleView<D<S>>` Decay Across `PersistedCps` Yields (`TS-CPS-1..3`) | Persistent `D<S>` auto-decays to read-only `StaleView<D<S>>` across CPS suspension (`E-STATE-STALE-ACROSS-YIELD`); `on` mutations require `!CPS Db.tx` + `(state_tag, version)` check; pinned `SMALLINT` `state_tag` + `_ #tag` tombstones | M33 (`14_...md`, `18_...md` §1) |
| **ADR-045** | `gift_idempotency` Atomic `CommittedOk -> Compensated` Tombstone (`IDEMP-1..3`) | 4-state `gift_idempotency` lifecycle (`CommittedOk/CommittedFail/Compensated/Halted`); static ban on `compensate` inside `Db.tx` (`E-REC-COMPENSATE-IN-TX`); atomic `CommittedOk -> Compensated` tombstone closing the **Free-Money Exploit** | M33 (`18_...md` §4), M34 (`20_...md`) |
| **ADR-046** | Split $O(N)$ `FOLLOW_TYPE_ARGS` & `Arg`-Only Call-Site `var` (`G-LT-1`, `G-VAR-2`) | Partition `FOLLOW_TYPE_ARGS` into `STRICT_FOLLOW` (any arity) vs. arity-1-only `BINOP_FOLLOW` + 1-bit `failed_lt` bitset ($O(N)$ worst-case); restrict call-site `var` strictly to `Arg ::= (LowerIdent "=")? ("var" PlaceExpr \| Expr)`; LL(2) contextual proof | M33 (`18_...md` §5), M34 (`27_...md`) |
| **ADR-047** | Flow-Sensitive SMT-Discharged Arithmetic (`+` vs. `+?` vs. `Wrap`/`Sat`) | 3-tier unified arithmetic: bare `+`/`-`/`*` proven overflow-free by flow-sensitive $\Gamma_{\text{SMT}}$ (`0x0B IntervalCert`, 0 branch); `+?`/`-?`/`*?` fallible propagation (`! Overflow`, 0 SMT burden); explicit nominal `Wrap<U>`/`Sat<U>` | M29, M30, M32, M34 (`19_...md`) |
| **ADR-048** | Public-Explicit / Private-Inferred Effect & Error Rows + Anonymous ACI Error Unions | `export` boundaries require explicit `with` & `! E` (self-contained `GFI1 v2`); private `fn`/lambdas infer rows via Leijen/Remy polymorphism; structural ACI `! E1 \| E2` + `\| ..SubErr` + unique-wrapper `?` lifting | M30, M32, M33 (`16_...md`), M34 (`20_...md`) |
| **ADR-049** | Zero-Keyword Compile-Time Dimensional & Linear Length-Indexed Types | `QF_LIA` linear length indices (`Str<M + N>`, `BoundedVec<T, N>`) with `N`-erased Rust-0 codegen; sealed `opaque type Money<C: Currency>` (`FX-1`); verified `FxQuote`/`FxLeg` (`0x08 EuclidScale`, `FX-2`) & per-currency `conserves` (`FX-3`) | M32, M33 (`18_...md` §2, §7), M34 (`19_...md`) |
| **ADR-050** | Zero-Ceremony Proof Automation (Spacer CHC + AI CEGIS + Structural Frame Law) | Structural Frame Law (`var` vs. bare `design` fields); tiered Tier 1/2/3 (Z3 Spacer CHC -> 4 ground Hoare VCs); zero-trust AI CEGIS ghost-lemma loop (`spec_immutable: true`) -> Wall 2 `GFC1 v2` (`+0` Wall 2 TCB, zero manual proof scripts) | M25, M26, M32, M34 (`22_...md`) |
| **ADR-051** | 1-Level `_` Placeholder Lambdas Coexisting with Pratt `x => expr` | Zero-backtracking Pratt `x => expr` (Tier 19) + strictly 1-level `_` placeholder inside immediate call args (`filter(_.total > 0)`); nested/ambiguous `_` statically banned with `MachineApplicable` expansion to `x => ...` | M30, M32, M34 (`01_...md`, `27_...md`) |
| **ADR-052** | 10-Year `edition` Evolution Constitution & Permanent 30-Global-Keyword Freeze | Global reserved words frozen forever at **30** (`E-KW-RESERVED-FREEZE`); `edition` scoped strictly to `P0–P3`; edition-neutral `GFI1 v2` (TLV `0x0010+`) for mixed-edition monorepos; mandatory `MachineApplicable` `gift fix --edition` | M34 (`26_...md`, `27_...md`) |

---

## ADR-043: Trait-Free Polymorphism via `effect` + `coherent handle` (Algebraic-Effect-as-Typeclass) vs. Separate `trait`/`impl` Keywords

* **Status:** Locked (Milestone 23 Coherence Foundations $\rightarrow$ Milestone 32 Track 2 Keyword Freeze $\rightarrow$ Milestone 33 `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md`)
* **Milestone Lineage:** M23 Track 1 (Ordered Covered-Type orphan rule & polymorphic recursion ban) $\rightarrow$ M30 (7-construct ceiling) $\rightarrow$ M32 (30-keyword lock) $\rightarrow$ M33 (`effect` + `coherent handle` unification, `P3.75 const` structural `derive`, 3-layer Rust-0 erasure)
* **Primary Diagnostics:** `E-COH-ORPHAN`, `E-COH-OVERLAP`, `E-COH-IMPURE-HANDLER`, `E-COH-LOCAL-ONLY`, `E-COH-NO-LOCAL-SHADOW`, `E-TYP-POLY-RECURSION`, `E-EFF-SHADOWED-TENANT`, `E-EFF-TENANT-BRAND-MISMATCH`
* **Wall-2 TCB Impact:** `+0 LOC` (evidence passing and `coherent handle` monomorphization erase completely before `P6`/`P8` Wall-2 verification)

### 1. Context
Every modern statically typed language targeting high-assurance backends confronts a dual polymorphism problem:
1. **Static Algebraic Contracts (Typeclasses/Traits):** Operations uniquely determined by a data type (`Eq<T>`, `Ord<T>`, `Hash<T>`, `Codec<T>`, `Display<T>`, `Default<T>`, `ObsSafe<T>`, `Into<Src, Dst>`, `Currency`) that *must* be globally coherent so `BoundedMap<K: Ord, V, N>` and `Set<T: Hash>` never corrupt invariants across module boundaries, and *must* compile with 0% vtable overhead in Zone A (`core_m0`).
2. **Scoped Runtime Capabilities (Algebraic Effects):** Context-dependent services (`Db`, `Http`, `Clock`, `Rand`, `Auth`, `Session<out Role>`, `Tenant`, `Observe`, `Sim`) that *must* be lexically swappable per request or per Deterministic Simulation Test (`gift test --dst`) without global singleton coupling.

Traditional languages bifurcate these into two orthogonal, heavyweight subsystems (`trait`/`impl`/`where`/`dyn` + `async`/DI frameworks in Rust; `class`/`instance` + `ReaderT`/MTL monad transformers in Haskell; `trait`/`given`/`using` in Scala 3). Adding `trait`, `impl`, and `where` to Gift would violate both the **7-Construct Irreducibility Law** (ADR-002) and the **30-Global-Keyword Freeze** (ADR-003), while forcing every engineer and LLM to learn two overlapping dispatch models.

### 2. Considered Options
1. **Option A — Separate `trait` + `impl` + `where` Alongside `effect` + `handle`:** Mirror Rust's trait system for static polymorphism while keeping `effect`/`handle` strictly for I/O and capabilities.
2. **Option B — Pure Lexical Effects Only (Koka / Effekt / Scala 3 `given` Style, Zero Global Coherence):** Unify everything into `effect` + lexical `with` handlers, permitting local overrides of `Ord<T>` or `Hash<T>` anywhere.
3. **Option C — Algebraic-Effect-as-Typeclass Unification (`effect` + `coherent handle` vs. Scoped `handle`/`with`) (Selected):** Declare both algebraic contracts and runtime capabilities using the single `effect` construct, but partition implementations into two strictly enforced semantic disciplines: globally canonical, `Pure`, `!CPS` `coherent handle` (resolved by type, 100% monomorphized) vs. lexically scoped `handle`/`with` (exempt from orphan rules, 100% DST-mockable).

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Separate `trait`/`impl`/`where`) Was Rejected:**
  * *Construct & Keyword Inflation:* Adds 3–4 global keywords (`trait`, `impl`, `where`, `dyn`) and creates a permanent 8th/9th top-level construct, inflating grammar complexity and fragmenting standard library idioms.
  * *Artificial Split Over Associated Constants & Methods:* Capabilities like `Currency` (`const SCALE: U8`, `const ISO_CODE: Str<3>`) and `RoleSpec` sit directly on the boundary between type-level contracts and effect signatures; duplicating the signature mechanism forces awkward bridge boilerplate (`trait` wrapping `effect` and vice versa).
  * *Proc-Macro Creep:* Rust-style trait systems historically pull in proc-macros (`#[derive(...)]`) to avoid manual `impl` boilerplate, colliding directly with Gift's Zero-`@` Law (ADR-001) and Zero-RCE Supply-Chain Law (ADR-042).
* **Why Option B (Pure Lexical Effects Without Global Coherence) Was Rejected:**
  * *The HashMap/BTreeMap Soundness Catastrophe:* Passing a `BoundedMap<OrderId, Money<Usd>, 1024>` built under `with ReverseOrd { ... }` into a function running under default `Ord<OrderId>` silently corrupts binary-search ordering invariants, breaking both runtime lookups and Wall 2 `BoundedMap` ground axioms.
  * *Impure Comparison & CPS Suspension Inside `core_m0`:* If `Ord.cmp` could invoke an arbitrary lexical effect handler performing I/O or CPS suspension, Zone A (`core_m0`) totality, determinism, and stack-boundedness collapse.
  * *Implicit Priority Ambiguity (Scala 3 `given` / Haskell `OVERLAPPING` Pathology):* Allowing overlapping or prioritized instances breaks parametricity and makes SMT verification conditions sensitive to import order.

### 4. Locked Decision

#### 4.1 Core $\lambda_{\text{Gift}}$ Unification (Zero New Global Keywords)
In Core $\lambda_{\text{Gift}}$, every `effect` is a typed signature of associated compile-time constants and operations:
$$
\text{effect } E\langle\vec{\alpha}\rangle : \vec{S} \;\triangleq\; \{ \overline{\text{const } C_i : \kappa_i};\; \overline{\text{fn } m_j : \forall\vec{\beta}.\, \vec{\sigma}_j \xrightarrow{\varepsilon_j} \rho_j} \}
$$
A typeclass dictionary is mathematically identical to a zero-shot, `Pure`, `!CPS` algebraic effect handler whose evidence record $\text{Ev}(E\langle\vec{T}\rangle)$ is globally unique per `(EffectId, GroundTypeArgs)`. Because it is globally canonical, `P3.5` monomorphization resolves and erases $\text{Ev}(E\langle\vec{T}\rangle)$ completely (`size_of(Ev) == 0`, 0% vtable overhead).

#### 4.2 Strict Two-Discipline Semantic Partition
| Dimension | Coherent Canonical Contracts (`coherent handle`) | Scoped Capability Effects (`handle` / `with`) |
| :--- | :--- | :--- |
| **Canonical Examples** | `Eq`, `Ord`, `Hash`, `Codec`, `Display`, `Default`, `ObsSafe`, `Into<Src, Dst>`, `Currency` | `Db`, `Http`, `Clock`, `Rand`, `Observe`, `Auth`, `Session<out Role>`, `Tenant`, `Sim`, `Fail<E>` |
| **Call-Site Resolution** | Type bounds `<T: Eq + Ord>`, `<C: Currency>` | Effect row `with Db + Session<Admin>` (lexical scope) |
| **Global Uniqueness** | Mandatory ($\le 1$ impl per ground type tuple) | Exempt (`PgDb`, `MemDb`, `FaultyDb` coexist freely) |
| **Orphan & Overlap Rules** | Enforced per `PkgId` (`E-COH-ORPHAN`, `E-COH-OVERLAP`) | Exempt |
| **Local `with` Shadowing** | Statically banned (`E-COH-LOCAL-ONLY`, `E-COH-NO-LOCAL-SHADOW`) | Primary DI / DST mocking mechanism |
| **Purity & CPS** | Strictly `Pure` (`with []`) + `!CPS` (`E-COH-IMPURE-HANDLER`; `Codec` permits 0-shot `! CodecErr`) | May perform I/O, yield (`PersistedCps`), or enforce `!CPS` barriers |
| **Specialization** | Permanently banned (guarantees parametricity & SMT stability) | N/A (explicit lexical handler selection) |

#### 4.3 Per-`PkgId` Ordered Covered-Type Orphan Rule & Open-World Overlap Check
* **Local Type Definition:** $\mathrm{is\_local}(P, \tau)$ holds iff $\tau$'s head (after alias expansion) is a nominal `type` owned by package $P$. Gift's `@fundamental` set is **strictly empty** (`Option`, `Vec`, `Result`, `BoundedVec` are never fundamental), and associated/opaque types count as uncovered.
* **Ordered Covered-Type Orphan Rule (`E-COH-ORPHAN`):** `coherent handle<α₁..αₘ> for E<T₁..Tₙ>` in package $P$ is legal iff $\mathrm{owner}(E) = P$ **or** $\exists k \in \{1..n\}$ such that $\mathrm{is\_local}(P, T_k)$ **and** $\forall j < k$, $T_j$ contains no uncovered type parameter.
  * *Single `Into<Src, Dst>` Elimination of `From`/`Into` Duality:* With `std.prim` providing one reflexive blanket `coherent handle<T> for Into<T, T>`, downstream package `billing` legally defines `coherent handle for Into<DepErr, BillingErr>` ($k=2$, $T_1 = \text{DepErr}$ covered), while `coherent handle<T> for Into<T, BillingErr>` is rejected (`E-COH-ORPHAN`).
* **Open-World Robinson Overlap Check (`E-COH-OVERLAP`):** `CoherenceIndex` merges all transitive `GFI1 v2` coherent impls (unconditionally exported) and runs first-order Robinson unification on normalized `(T₁..Tₙ)` ignoring all bounds; any unifiable pair is rejected.
* **Super-Effect Diamond Deduplication:** `<T: Ord + Hash>` deduplicates shared super-effect `Eq<T>` by canonical key `(EffectId, NormalizedTypeArgs)` in `L1-CIR`.
* **Termination & Codegen:** Static polymorphic recursion detection (`P1.5`, `E-TYP-POLY-RECURSION`) guarantees finite monomorphization; `derive(Eq, Ord, Hash, Codec, Display, Default, ObsSafe)` evaluates via air-gapped `P3.75 const` + `std.reflect` in `gift-vm` Role 4 (zero proc-macros, zero `@`); `P7` lowers to 3-layer zero-`unsafe` Rust-0 static generics.

### 5. Formal & Practical Consequences
* **Formal:** Preserves the 7-construct / 30-keyword surface constitution, guarantees collection-ordering and hash-table coherence across 1M-LOC monorepos, guarantees finite monomorphization, and adds `+0 LOC` to Wall 2 TCB.
* **Practical:** Developers and LLMs learn one mechanism (`effect` + `handle`) instead of two; custom orderings remain clean via zero-cost newtypes (`type Reverse<T> = { value: T }`) or explicit comparators (`sort_by(xs, cmp)`), while DST mocking works identically for every runtime capability.

### 6. Cross-References
* `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md` (§1–§6)
* `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` (`E-COH-*`, `E-TYP-POLY-RECURSION`)
* **ADR-002** (7 Constructs), **ADR-003** (30 Global Keywords), **ADR-020** (`P3.75 const` + `std.reflect`), **ADR-042** (Zero-RCE Supply Chain)

---

## ADR-044: Automatic `StaleView<D<S>>` Decay Across `PersistedCps` Yields (`TS-CPS-1..3`) vs. Optimistic-Only vs. Disallowing Persistent Handles Across Yields

* **Status:** Locked (Milestone 33 Second-Round Hostile Meta-Coherence Audit §1)
* **Milestone Lineage:** M22/M24 (`StaleView<T>` Mode 3 wrapper) $\rightarrow$ M29/M30 (`PersistedCps<S>` + Axiom A2 `GSP2`) $\rightarrow$ M32 Track 3 (Typestate `states {}` inside `design`) $\rightarrow$ M33 (`TS-CPS-1..3` surgical coherence lock)
* **Primary Diagnostics:** `E-STATE-STALE-ACROSS-YIELD`, `E-EFF-CPS-IN-NONCPS`, `E-WIRE-STATE-EVOLUTION-BREAK`, `E-STATE-DEAD-END`, `E-STATE-UNREACHABLE`
* **Wall-2 TCB Impact:** `+0 LOC` (enforced by `gift-check` CPS live-variable pass `P2.5`/`P3.0` and `std.db` adapter lowering)

### 1. Context
Milestone 32 introduced first-class typestate (`states { Draft, Paid { paid_at: WallTime }, Shipped, Refunded }` + `on ship() from Paid -> Shipped`) inside persistent `design Order in Db`, while Milestones 20–30 established durable workflows (`PersistedCps<S>`) that suspend execution across network calls and human approvals into `GSP2` checkpoints.

During Milestone 33's Second-Round Hostile Meta-Coherence Audit (`18_...md` §1), adversarial cross-feature testing uncovered **two critical soundness bugs** at the intersection of typestate and durable CPS:
1. **Attack 1A (Zombie Resurrection Across Durable Yield):**
   ```gift
   fn fulfill_order(id: OrderId, carrier: Carrier) with Db + Shipping + Durable -> TrackingId ! OrderErr {
     let order: Order<Paid> = Order.load<Paid>(id)?  // Snapshot at version = 3, state = Paid
     let label = Shipping.reserve_label(order.id)?   // <--- DURABLE CPS YIELD (GSP2 checkpoint!)
     // While suspended (2 minutes), support refunds the order in Postgres -> state_tag = Refunded, version = 4.
     // Workflow resumes. Local `order` STILL has static type `Order<Paid>`!
     order.ship(carrier, label)?                     // Illegally transitions Refunded -> Shipped!
   }
   ```
2. **Attack 1B (`states` Evolution Across Parked `GSP2` Frames):** A rolling deployment deletes or splits `Paid` into `Authorized -> Captured` while 10,000 workflows sit parked in `GSP2` holding serialized `Order<Paid>` locals, causing wire corruption or `P2.5` reachability violations on resume.

The root cause was semantic conflation: a persistent `Order<Paid>` handle simultaneously represented (a) an **immutable historical snapshot** (whose fields `paid_at`, `tx_id` were validly observed at `version = 3`) and (b) a **live exclusive transactional witness** authorized to mutate Postgres.

### 2. Considered Options
1. **Option A — Optimistic Runtime Check Only (No Static Type Change Across Yields):** Keep `order` typed as `Order<Paid>` across CPS suspension points and rely solely on a runtime SQL `WHERE state_tag = Paid AND version = $v` failure inside `order.ship(...)`.
2. **Option B — Completely Ban Persistent `design` Handles Live Across CPS Yields:** Reject any function where a `D<S>` local is live across a CPS suspension point (forcing manual extraction of every field into separate locals before every external call).
3. **Option C — Dual Transactional Witness + Automatic `StaleView<D<S>>` Decay (`TS-CPS-1..3`) (Selected):** Inside `!CPS Db.tx`, `D<S>` is a live locked witness (`FOR UPDATE` + optimistic predicate). Across any `PersistedCps` yield, `gift-check` automatically demotes live `D<S>` handles to existing Mode 3 `StaleView<D<S>>` (zero new keywords): reading historical fields remains legal, while mutating `on` transitions fail statically (`E-STATE-STALE-ACROSS-YIELD`) until explicitly reloaded/verified inside `Db.tx`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Optimistic-Only Runtime Checks) Was Rejected:**
  * *Silent Static-Type Lie:* The programmer and `P6` SMT verifier see a variable of type `Order<Paid>` after a 3-day suspension and legitimately assume the database row is *still* `Paid`. Relying only on runtime `StateConflict` errors breaks Gift's core promise that typestate errors are caught at compile time, causing late-stage production failures and missing conflict-handling paths.
  * *Missing Explicit Transaction Boundary:* Calling `order.ship(...)` directly after a yield hides the fact that a new ACID transaction (`with Db.tx`) must be opened to re-acquire row-level exclusivity.
* **Why Option B (Banning Persistent Handles Across Yields) Was Rejected:**
  * *Severe Ergonomic Boilerplate:* Workflows legitimately read immutable historical fields (`order.id`, `order.paid_at`, `order.customer_id`) across multiple yields for logging, idempotency key derivation, and outbound carrier APIs. Forcing manual pre-yield destructuring (`let id = order.id; let paid_at = order.paid_at; drop(order)`) adds pure ceremony without improving safety.

### 4. Locked Decision

#### 4.1 Lock `TS-CPS-1` (Transactional Witness vs. Detached Snapshot Split)
* Inside `with Db.tx(...)` (which is `!CPS`, banning suspension via `E-EFF-CPS-IN-NONCPS`), `Order.load<Paid>(id)?` emits `SELECT ... FOR UPDATE` constrained to `state_tag = Paid`, making `Order<Paid>` a linearly valid live witness for the duration of the transaction.
* Every state-mutating `on` transition on `design ... in Db` **must** execute inside `with Db.tx(...)` and lowers to a defense-in-depth SQL predicate:
  ```sql
  UPDATE orders
     SET state_tag = $next_tag, version = version + 1, state_cbor = $next_cbor, updated_at = $now
   WHERE tenant_id = $ambient_tenant AND id = $id
     AND state_tag = ANY($allowed_from_tags) AND version = $expected_version
  RETURNING version;
  ```
  If `0` rows update, the adapter reads back deterministically and returns `Fail(DbErr.StateConflict { expected_tags, actual_tag, expected_ver, actual_ver })` — never panicking or silently overwriting.

#### 4.2 Lock `TS-CPS-2` (Automatic `StaleView<D<S>>` Decay Across CPS Yields)
* Reusing Mode 3's existing `StaleView<T>` wrapper (**+0 global keywords**), `gift-check`'s CPS live-variable pass automatically demotes any persistent `D<S>` live across a suspension point to **`StaleView<D<S>>`**.
* **Permitted on `StaleView<Order<Paid>>`:** Reading immutable historical fields (`order.id`, `order.paid_at`, `order.tx_id`) for telemetry, idempotency keys, and external API calls.
* **Forbidden on `StaleView<Order<Paid>>`:** Calling any mutating `on` transition fails statically with **`E-STATE-STALE-ACROSS-YIELD`**.
* **Canonical Zero-Boilerplate Recovery:** Inside a post-yield `with Db.tx(...)`, call either:
  1. `let live = Order.reload<Paid>(order.id)?` (re-locks row and narrows `state_tag == Paid`, returning `Fail(.StateChanged(actual))` if concurrently refunded), or
  2. `let live = Order.verify_version(order)?` (asserts `version == order.version && state_tag == Paid` under `FOR UPDATE`).

#### 4.3 Lock `TS-CPS-3` (`states` Evolution × Axiom A2 `GSP2` Wire Contract)
* Every node in `states { ... }` receives a permanent `SMALLINT` `state_tag` pinned in `schema.lock`. Deleting a state requires an explicit tombstone (`_ #tag` inside `states`), preventing tag reuse forever.
* Adding a new state or outgoing edge is **Axiom A2 Tier I** (backward-compatible for parked `GSP2` frames).
* Removing a state `S` or narrowing `S`'s payload fields while any workflow keeps `Order<S>` live across a yield fails `gift check --compat` with **`E-WIRE-STATE-EVOLUTION-BREAK`**, requiring an Axiom A2 Tier II `handle SchemaLens` upcaster or workflow drain.
* `P2.5` reachability excludes tombstoned tags from `E-STATE-DEAD-END` and verifies zero live `on` transitions target a tombstoned tag.

### 5. Formal & Practical Consequences
* **Formal:** Closes Zombie Resurrection statically at compile time while preserving defense-in-depth optimistic locking in Postgres; unifies typestate soundness with Mode 3's existing `StaleView<T>` lattice and Axiom A2 rolling evolution.
* **Practical:** Workflows stay concise (historical reads across yields just work) while forcing explicit, reviewable state re-verification whenever a durable workflow re-enters Postgres to commit a transition.

### 6. Cross-References
* `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` (§1)
* `14_GOD_TIER_SCHEMA_MIGRATION_AND_ROLLING_EVOLUTION.md` (§2–§4)
* `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (§4 Typestate & `StaleView`)
* **ADR-009** (First-Class Typestate), **ADR-023** (Mode 3 `StaleView`), **ADR-029** (`PersistedCps` & Axiom A2)

---

## ADR-045: `gift_idempotency` Atomic `CommittedOk -> Compensated` Tombstone (`IDEMP-1..3`) vs. Permanently Replayable `CommittedOk` (Closing the Free-Money Exploit)

* **Status:** Locked (Milestone 33 Second-Round Hostile Meta-Coherence Audit §4)
* **Milestone Lineage:** M24 (`E2.Outbox` + `gift_idempotency`) $\rightarrow$ M32 Track 6 (4-Way Outcome Lattice + 8 Recovery Laws R1–R8 + `with Db.tx(idempotency:)`) $\rightarrow$ M33 (`IDEMP-1..3` atomic compensation tombstone & `E-REC-COMPENSATE-IN-TX`)
* **Primary Diagnostics:** `E-REC-COMPENSATE-IN-TX`, `E-REC-COMPENSATE-NON-IDEMPOTENT`, `E-EFF-CPS-IN-NONCPS`
* **Wall-2 TCB Impact:** `+0 LOC` (enforced by `gift-check` `P3.0` lexical nesting rule and `std.db` / Saga runtime protocol)

### 1. Context
Milestone 32 combined two powerful backend primitives:
1. `with Db.tx(idempotency: cmd.key) { ... }`, which atomically records `(tenant_id, key, req_blake3, resp_cbor)` in `gift_idempotency` inside the same ACID Postgres transaction as the domain write.
2. Saga compensation (`let x = ... compensate { ... }`), which unwinds committed steps in LIFO order when a downstream step returns `Fail` or `Cancel`.

In Milestone 33 (`18_...md` §4), adversarial composition exposed two severe bugs:
1. **Attack 4A — The Free-Money Exploit:**
   ```gift
   fn checkout(cmd: CheckoutCmd) with Db + Shipping + Outbox -> OrderId ! CheckoutErr {
     let debit = with Db.tx(idempotency: cmd.key) {
       Account.debit(cmd.account_id, cmd.amount)?
     } compensate {
       with Db.tx(idempotency: cmd.key.derive("refund")) {
         Account.credit(cmd.account_id, cmd.amount)?
       }
     }
     Shipping.book(debit)?
   }
   ```
   Trace the failure sequence if `CommittedOk` in `gift_idempotency` is permanently replayable:
   * Step 1: `Db.tx` commits `debit`; `gift_idempotency` caches `(cmd.key, req_hash, CommittedOk(debit))`.
   * Step 2: `Shipping.book(debit)` fails; `compensate` runs and **refunds the customer**.
   * Step 3: Client retries `checkout(cmd)` with the **exact same `cmd.key`**.
   * Step 4: `Db.tx(idempotency: cmd.key)` sees cached `CommittedOk(debit)`, **skips debiting the customer**, and proceeds to `Shipping.book(debit)` — which now succeeds. The customer receives **free merchandise**!
2. **Attack 4B — Double-Undo Collision Inside `Db.tx`:** Registering `compensate { ... }` lexically inside `with Db.tx` causes a `fail e` to trigger *both* Postgres ACID `ROLLBACK` and Affine `Cont`'s LIFO `Abort(Cont)` compensation unwind.

### 2. Considered Options
1. **Option A — Permanently Replayable `CommittedOk` (M32 Initial Draft):** Never mutate a `gift_idempotency` row after initial commit; require application engineers to manually invalidate or rotate keys on compensation.
2. **Option B — Delete the `gift_idempotency` Row on Compensation:** Execute `DELETE FROM gift_idempotency WHERE key = $k` during `compensate` so retries re-run the debit from scratch.
3. **Option C — 4-State `gift_idempotency` Lifecycle + Atomic `CommittedOk -> Compensated` Tombstone + Static `E-REC-COMPENSATE-IN-TX` Ban (`IDEMP-1..3`) (Selected):** Align `gift_idempotency` to the 4-way Outcome Lattice, forbid `compensate` inside `Db.tx` statically, and atomically transition `(tenant_id, k)` from `CommittedOk -> Compensated` inside the compensation transaction so retries fail deterministically (`IdempotencyCompensated`).

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Permanently Replayable `CommittedOk`) Was Rejected:**
  * *Catastrophic Financial Loss (Free-Money Exploit):* Any transient downstream failure followed by a standard client retry with the same idempotency key bypasses payment capture while fulfilling the order. Asking engineers to remember manual key invalidation in every Saga guarantees silent production exploits.
* **Why Option B (Deleting the `gift_idempotency` Row on Compensation) Was Rejected:**
  * *Stale Delayed-Packet Double-Spend & Audit Loss:* If a delayed network duplicate of the original request arrives *after* compensation completes, deleting the row lets the stale packet silently re-debit a customer who already received an error/cancellation response. Deleting the row also destroys the cryptographic audit trail linking original `k` to compensation `k_comp` (`GFAUDIT1`).

### 4. Locked Decision

#### 4.1 Lock `IDEMP-1` (4-State `gift_idempotency` Lifecycle Aligned to the 4-Way Outcome Lattice)
Every row in `gift_idempotency` stores `(tenant_id, key, req_blake3, status, resp_cbor, created_at, expires_at)` with `status ∈ { CommittedOk, CommittedFail, Compensated, Halted }`:
* **`Ok(v)` inside `Db.tx`:** Atomically inserts `status = CommittedOk, resp_cbor = GFCBOR1(v)` inside the same ACID transaction. Matching `(key, req_blake3)` retries return cached `Ok(v)`; mismatched `req_blake3` returns `Fail(DbErr.IdempotencyPayloadMismatch)` (`HTTP 409`).
* **`Fail(e)` inside `Db.tx`:** Full SQL `ROLLBACK` (zero row written by default) so outer `Retry` (Law R2) safely retries transient serialization conflicts. Only explicit `Db.tx(idempotency: key, cache_err: true)` writes an autonomous `CommittedFail` reject record.
* **`Cancel(tid, r)` inside `Db.tx`:** Synchronous SQL `ROLLBACK` (zero row written); `Abort(Cont)` unwinds non-DB `ScopeLease`s (`Observe.span`) in LIFO order.
* **`Halt(h)`:** Before Postgres `COMMIT` -> SQL rolls back; after Postgres `COMMIT` (lost commit-ack) -> `CommittedOk` is durably persisted so retry recovers exact `Ok(v)`; downstream `OpaqueNonIdempotentE2` `AMBIGUOUS_HALT` -> Law R8 freezes remaining `compensate` frames and transitions the workflow to `Halted` for operator reconciliation.

#### 4.2 Lock `IDEMP-2` (Compile-Time Ban Inside `Db.tx` + Atomic Compensation Tombstone)
* **Static Compile-Time Ban (`E-REC-COMPENSATE-IN-TX`):** Attaching `compensate { ... }` to any `let` binding lexically inside `with Db.tx { ... }` is a hard `P3.0` compile error. Inside `Db.tx`, ACID `ROLLBACK` is the sole undo mechanism; `compensate` wraps the *outer* committed `Db.tx` step.
* **Atomic `CommittedOk -> Compensated` Tombstone:** When `let x = with Db.tx(idempotency: k) { ... } compensate { ... }` unwinds on downstream `Fail`/`Cancel`, the runtime automatically:
  1. Derives the compensation key `k_comp = BLAKE3("GIFT:IDEMP:COMP:V1\0" || k)` for the compensation transaction, **and**
  2. Atomically transitions `(tenant_id, k)` from **`CommittedOk -> Compensated`** inside the compensation transaction.
* Any subsequent retry with original key `k` observes `status == Compensated` and returns **`Fail(DbErr.IdempotencyCompensated(k))`** (`HTTP 409/410`), forcing a fresh idempotency key for any new purchase attempt and permanently closing the Free-Money Exploit.

#### 4.3 Lock `IDEMP-3` (Affine `Cont` × `Db.tx` Deterministic LIFO Unwind)
Under Core $\lambda_{\text{Gift}}$, `! E` is 0-shot `Fail<E>` and `Cont` is affine-with-mandatory-cancel-finalizer. When `fail e` fires inside `Db.tx`, `Abort(Cont)` executes synchronously in strict LIFO order: (1) close inner non-DB `ScopeLease`s, (2) execute Postgres `ROLLBACK`, (3) propagate `Fail(e)` to enclosing `catch` or outer `compensate` frames (unmasking expired forward timeouts under `[limits.saga]` budget per Law R7).

### 5. Formal & Practical Consequences
* **Formal:** Eliminates both the Free-Money Exploit (replay after refund) and delayed-packet resurrection (delete-on-compensate), while preserving a complete immutable audit trail in `gift_idempotency` and deterministic LIFO finalization in Core $\lambda_{\text{Gift}}$.
* **Practical:** Engineers write clean, declarative Saga steps with zero manual idempotency-invalidation glue; client SDKs generated by `gift bindgen` handle `409/410 IdempotencyCompensated` uniformly.

### 6. Cross-References
* `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` (§4)
* `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` (`E-REC-COMPENSATE-IN-TX`)
* `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (§5 4-Way Outcome & Idempotency Lattice)
* **ADR-030** (Affine `Cont` `Abort`), **ADR-031** (4-Way Outcome Lattice & 8 Recovery Laws), **ADR-033** (`Db.tx(idempotency:)` & `E2.Outbox`)

---

## ADR-046: Split $O(N)$ `FOLLOW_TYPE_ARGS` (`STRICT_FOLLOW` vs. Arity-1 `BINOP_FOLLOW`) & `Arg`-Only Call-Site `var` (`G-LT-1`, `G-VAR-2`)

* **Status:** Locked (Milestone 33 Second-Round Hostile Meta-Coherence Audit §5 + Milestone 34 `APPENDIX_A` Fold)
* **Milestone Lineage:** M29 (`f<T>(x)` zero-turbofish + 1-bit `failed_lt`) $\rightarrow$ M32 Track 10 (Chris Lattner: call-site `var` + extended `FOLLOW_TYPE_ARGS` for `size_of<Header> + 16`) $\rightarrow$ M33 (`G-LT-1`, `G-VAR-2`, `G-WHILE-3`, `G-CTX-4` surgical grammar locks) $\rightarrow$ M34 (`27_...md` §6A EBNF sync)
* **Primary Diagnostics:** `E-SYN-VAR-ARG-NOT-PLACE`, `E-TYP-BREAK-VAL-IN-COND-WHILE`, `E-SYN-CALLSITE-VAR-REQUIRED`, `E-LEX-NO-TURBOFISH`
* **Wall-2 TCB Impact:** `+0 LOC` (strictly `P0.5` `gift-syntax` parser disambiguation)

### 1. Context
Gift v1.0 enforces two high-value surface syntax decisions:
1. **Zero-Turbofish `<T>` (`f<T>(x)` and `size_of<Header> + 16`):** Eliminates Rust's ugly `::<T>` turbofish using `UpperIdent`/`LowerIdent` casing separation + speculative `<...>` parsing with 1-bit `failed_lt` memoization.
2. **Mandatory Call-Site `var` (`push(var buf, x)`):** Makes every in-place mutation visually auditable without `&mut` or `'a` lifetimes (ADR-008).

During Milestone 33's adversarial parser stress test (`18_...md` §5), **two real grammar bugs** were discovered in M32's draft grammar:
1. **Attack 5A (Extended `FOLLOW_TYPE_ARGS` Comma-List Collision):** M32 Track 10 added binary operators (`+`, `-`, `*`, `==`, `&&`, ...) uniformly to `FOLLOW_TYPE_ARGS` to allow `size_of<Header> + 16`. Feeding `bar(a < Mode.Fast, Mode.Slow > -1)` caused the speculative `<...>` parser to parse `Mode.Fast, Mode.Slow` as a 2-arg `TypeArgs`, see `-` in `FOLLOW_TYPE_ARGS`, and **misparse** two boolean comparisons as `bar((a<Mode.Fast, Mode.Slow>) - 1)`!
2. **Attack 5B (Call-Site `var` at Unary Precedence):** Listing `var` at Precedence Tier 2 alongside unary `-` and `!` allowed nonsensical expressions like `let y = var x + 1` or `push(var (a + b), 1)` to parse as valid expressions and collide semantically with `VarStmt`.

### 2. Considered Options
1. **Option A — Reintroduce Rust Turbofish `::<T>` / Zig `.<T>`:** Abandon bare `f<T>(x)` to eliminate all `<` vs. less-than ambiguity.
2. **Option B — Revert `FOLLOW_TYPE_ARGS` to Strict Postfix Only (Breaking `size_of<Header> + 16`) & Keep `var` as Unary Expression:** Force parentheses `(size_of<Header>) + 16` and reject `var (a + b)` only later in the typechecker.
3. **Option C — Split $O(N)$ `FOLLOW_TYPE_ARGS` (`STRICT_FOLLOW` vs. Arity-1 `BINOP_FOLLOW`) + `Arg`-Only `var PlaceExpr` + LL(2) Contextual Disjointness (`G-LT-1`, `G-VAR-2`, `G-WHILE-3`, `G-CTX-4`) (Selected):** Partition `FOLLOW_TYPE_ARGS` by arity (binary operators permitted *only* when arity `== 1`, zero commas inside `<...>`) and move call-site `var` out of expression precedence strictly into the `Arg` grammar production.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Turbofish `::<T>`) Was Rejected:**
  * *Surface Regressions:* Reintroduces one of Rust's most widely mocked syntactic warts (`parse::<Int>()`, `size_of::<Header>()`) and destroys LLM `pass@1` fluency when `UpperIdent` casing + arity-split `FOLLOW_TYPE_ARGS` already solves the problem deterministically in $O(N)$.
* **Why Option B (Reverting `BINOP_FOLLOW` & Keeping Unary `var`) Was Rejected:**
  * *Ergonomic Friction on `const` Expressions:* `size_of<Header> + 16` and `align_of<Slot> * 2` are idiomatic Zone A `P3.75 const` expressions; rejecting them forces awkward parentheses.
  * *Leaky Grammar for `var`:* Keeping `var` as a unary expression operator muddies `gift fmt`, complicates error recovery on `let y = var x + 1`, and creates parser ambiguity with `VarStmt` (`var x = ...`).

### 4. Locked Decision

#### 4.1 Lock `G-LT-1` (Arity-Split `FOLLOW_TYPE_ARGS` — 100% Unambiguous, Strictly $O(N)$)
Partition `FOLLOW_TYPE_ARGS` into two disjoint sets based on whether the speculative `<...>` contains any comma (arity `>= 2`) or is single-argument (arity `== 1`):
* **`STRICT_FOLLOW`** (valid after **any** arity `<T>` or `<K, V>`):
  `{ '(', '{', '.', '[', '?', 'as', 'is', '|>', ',', ')', ']', ';', '}', EOF }`
* **`BINOP_FOLLOW`** (valid **ONLY when arity `== 1`**, i.e., zero `,` inside `<...>`):
  `{ '+', '-', '*', '/', '%', '+?', '-?', '*?', '/?', '%?', '==', '!=', '&&', '||', '??', '==>' }`

| Adversarial Input | Speculative `<...>` Trace | Decision Point | Deterministic Parse | Cost |
| :--- | :--- | :--- | :--- | :---: |
| `a < b && c > d` | `b` is `LowerIdent` (not `TypeRef`) | Fails immediately at `b` | `(a < b) && (c > d)` | $O(1)$ |
| `a < Mode.Fast && b > Mode.Slow` | `Mode.Fast` valid; next is `&&` (not `,`/`>`) | Fails immediately at `&&` | `(a < Mode.Fast) && (b > Mode.Slow)` | $O(1)$ |
| `bar(a < Mode.Fast, Mode.Slow > -1)` | 2 args (has `,`); `-` $\notin$ `STRICT_FOLLOW` | Fails at `-` | `bar((a < Mode.Fast), (Mode.Slow > -1))` | $O(1)$ |
| `f<T>(x) + 1` | 1 arg; `(` $\in$ `STRICT_FOLLOW` | Succeeds at `(` | `(f<T>(x)) + 1` | $O(1)$ |
| `Map<Str<32>, Int>.new()` | 2 args; `.` $\in$ `STRICT_FOLLOW` | Succeeds at `.` | `(Map<Str<32>, Int>).new()` | $O(1)$ |
| `size_of<Header> + 16` | 1 arg; `+` $\in$ `BINOP_FOLLOW` | Succeeds at `+` | `(size_of<Header>) + 16` | $O(1)$ |

Combined with the 1-bit `failed_lt` bitset indexed by token offset, no `<` token is ever speculatively re-scanned on backtrack, preserving strict **$O(N)$ worst-case parse time** even on adversarial nested `< < < ...` inputs.

#### 4.2 Lock `G-VAR-2` (`Arg`-Only Call-Site `var PlaceExpr`)
`var` is removed from unary expression precedence and locked strictly inside the `Arg` production (`APPENDIX_A_FROZEN_EBNF.ebnf` §8):
```ebnf
Arg       ::= ( LowerIdent "=" )? ( "var" PlaceExpr | Expr )
PlaceExpr ::= LowerIdent ( "." LowerIdent | "[" Expr "]" )*
```
* `push(var buf, item)`, `swap(var xs[i], var xs[j])`, and `transfer(from = var src, to = var dst)` parse in pure LL(1).
* `f(var (a + b))` and `let y = var x + 1` fail immediately at `P0.5` with **`E-SYN-VAR-ARG-NOT-PLACE`** (`MachineApplicable` quick-fix). Zero collision with `VarStmt` (`"var" LowerIdent ... "="`).

#### 4.3 Companion Locks `G-WHILE-3` & `G-CTX-4` (Bounded LL(2) Disjointness)
* **`G-WHILE-3`:** Only literal `while true { ... }` (`Expr::BoolLit(true)`) prunes the CFG false-edge so the loop has type `join(break_exprs)` (or `Never`); any other condition (`while flag`, including `const let FLAG = true`) has type `Unit` and rejects valued `break expr` (`E-TYP-BREAK-VAL-IN-COND-WHILE`).
* **`G-CTX-4`:** All 4 primary contextual keywords (`const`, `states`, `from`, `decide`) are proven 100% **LL(2) disjoint** from ordinary `LowerIdent` expressions (e.g., `LA(1) == "const" ∧ LA(2) ∈ {fn, let, if, for}` on same line; `LA(1) == "states" ∧ LA(2) == "{"` inside `DesignMember`; `LA(1) == "from" ∧ LA(2) == UpperIdent` after `OnDecl` params; `LA(1) == "decide" ∧ LA(2) == StrLit`).

### 5. Formal & Practical Consequences
* **Formal:** Closes the last known parser ambiguity in Gift v1.0 while keeping the full grammar 100% LL(2) + Pratt with strict $O(N)$ worst-case complexity and zero global keyword additions.
* **Practical:** `size_of<Header> + 16`, `bar(a < Mode.Fast, Mode.Slow > -1)`, and `swap(var xs[i], var xs[j])` all parse exactly as humans and LLMs expect, with immediate `MachineApplicable` diagnostics on misuse.

### 6. Cross-References
* `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` (§5)
* `27_GOD_TIER_THIRD_HOSTILE_AUDIT_FINAL_VERIFICATION.md` (§6A, §6B)
* `APPENDIX_A_FROZEN_EBNF.ebnf` (§6, §8)
* **ADR-005** (Zero-Turbofish `<T>`), **ADR-008** (Call-Site `var`), **ADR-052** (30-Global-Keyword Freeze & LL(2) Contextual Rules)

---

## ADR-047: Flow-Sensitive SMT-Discharged Arithmetic (`+`/`-`/`*` Proven Safe vs. `+?` Fallible vs. `Wrap`/`Sat`) vs. Mandatory `+?` Everywhere

* **Status:** Locked (Milestone 29 Track 6 $\rightarrow$ Milestone 32 Track 10 $\rightarrow$ Milestone 34 `19_...md` & `27_...md`)
* **Milestone Lineage:** M29 Track 6 (2-tier `+` vs. `+?` arithmetic) $\rightarrow$ M30 Track 4 (`Wrap<U>` / `Sat<U>` nominal wrappers, banning `+%`/`+|`/`+?=`) $\rightarrow$ M32–M34 (flow-sensitive $\Gamma_{\text{SMT}}$ path-refinement discharge + `W-REDUNDANT-CHECKED-OP` + `E-TYP-UNCHECKED-OVERFLOW`)
* **Primary Diagnostics:** `E-TYP-UNCHECKED-OVERFLOW`, `E-TYP-CHECKED-OP-OUTSIDE-RESULT`, `W-REDUNDANT-CHECKED-OP`, `E-LEX-NO-TYPE-SUFFIX`
* **Wall-2 TCB Impact:** `+0 LOC` (bare ops emit standard `GFC1 v2` `0x0B IntervalCert` / `QF_LIA` VCs; `+?` lowers in `P5 M0-ANF` to panic-free `checked_*` + early `Err`, carrying zero Wall-2 SMT obligation)

### 1. Context
Integer and fixed-point (`Decimal<S>`) overflow is one of the highest-impact defect classes in financial ledgers, risk engines, and consensus protocols. Yet every mainstream language picks an unsatisfactory extreme:
* **C / Go / Rust `--release`:** Silent two's-complement wraparound turns an account credit overflow into catastrophic financial corruption.
* **Rust `--debug` / Swift:** Implicit runtime panics crash deterministic Zone A (`core_m0`) state machines or violate `!CPS` transaction isolation.
* **Purely Checked Libraries (`.checked_add(b)?`):** Destroys mathematical infix readability (`a.checked_mul(b)?.checked_add(c)?`).
* **Mandatory `+?` Everywhere:** Forces every loop counter increment (`i + 1` inside `for i in 0..n`), bounded length addition (`len + 1` after `when len < 100`), and proven-safe formula to write `+?` and pollute pure functions with `! Overflow` error channels.

Gift needed an arithmetic model that is **100% panic-free and silent-wrap-free**, stays mathematically readable in both pure functions and fallible financial workflows, and never traps engineers in SMT timeouts on unconstrained external inputs.

### 2. Considered Options
1. **Option A — Mandatory `+?`/`-?`/`*?` Everywhere (Ban Bare `+`/`-`/`*` on Fixed-Width Integers & `Decimal<S>`):** Require every arithmetic operation to explicitly propagate `! Overflow` unless wrapped in `Wrap<U>`/`Sat<U>`.
2. **Option B — Bare `+`/`-`/`*` Always SMT-Proven (No `+?` Fallible Operators):** Require engineers to write manual `when` bounds checks before every single addition/multiplication in the entire codebase.
3. **Option C — Zig-Style Operator Sigils (`+%`, `+|`, `+!`, `+?=`) Everywhere:** Encode wrapping, saturating, and checked modes as distinct operator tokens.
4. **Option D — 3-Tier Flow-Sensitive SMT-Discharged Arithmetic (`+`/`-`/`*` Proven Safe vs. `+?`/`-?`/`*?` Fallible vs. Nominal `Wrap<U>`/`Sat<U>`) (Selected):** Bare `+`/`-`/`*`/`/`/`%` are infallible and discharged automatically by flow-sensitive $\Gamma_{\text{SMT}}$ (`if`, `when`, `for 0..n`, refined types); `+?`/`-?`/`*?`/`/?`/`%?` perform checked propagation on `! E` at identical infix precedence with zero SMT obligation; `Wrap<U>`/`Sat<U>` provide opt-in modular/clamping arithmetic via transparent nominal types.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Mandatory `+?` Everywhere) Was Rejected:**
  * *Error-Channel Pollution of Pure Code:* Even trivial bounded computations (`for i in 0..100 { total = total + 1 }`, `if x <= 1_000_000 { x + 1 }`) would be forced to return `-> Int ! Overflow` and scatter `+?` noise everywhere.
  * *Dead Error Branches:* Callers must handle or propagate `Overflow` errors that are mathematically impossible, encouraging careless `catch _ => ...` suppression that masks real bugs.
* **Why Option B (Bare `+` Only, Always Requiring SMT Proof) Was Rejected:**
  * *User-Input Ergonomic Wall:* When adding two unconstrained external `Money<Usd>` deposits (`dst + amt`), overflow *is* a genuine runtime domain failure (`Overflow`). Forcing a manual pre-check `when dst <= MAX - amt else fail .Overflow; dst + amt` duplicates the exact check `checked_add` performs in 1 CPU instruction (`jo`).
* **Why Option C (Operator Sigil Explosion `+%`/`+|`/`+?=`) Was Rejected:**
  * *Token & Precedence Pollution:* Multiplies lexer tokens and confuses both human reviewers and LLMs; wrapping/saturating semantics belong to the **domain type** (e.g., `Wrap<U64>` hash accumulator, `Sat<U32>` rate-limiter counter) so every operation on that value consistently wraps or saturates without accidentally dropping a `%` sigil on line 42.

### 4. Locked Decision

| Tier | Surface Syntax | Semantic Contract | Verification & Codegen Behavior | Primary Use Case |
| :--- | :--- | :--- | :--- | :--- |
| **Tier 1: Flow-Sensitive Proven-Safe** | `a + b`, `a - b`, `a * b`, `a / b`, `a % b` | **100% Infallible** (no `! Overflow` required) | Flow-sensitive $\Gamma_{\text{SMT}}$ gathers path predicates from `if`, `when`, `let ... else`, `for 0..n`, and refined types; Tier 1 `<5ms` IDL/interval solver discharges non-overflow / non-zero-divisor (`GFC1 v2` `0x0B IntervalCert`); compiles to branchless native ALU ops. Fails with `E-TYP-UNCHECKED-OVERFLOW` if unproven. | Loop indices, bounded counters, guarded ledger invariants (`when balance >= amt`, `balance - amt`) |
| **Tier 2: Checked-Propagate** | `a +? b`, `a -? b`, `a *? b`, `a /? b`, `a %? b` | **Fallible** (`+?`/`-?`/`*?` $\to$ `! Overflow`; `/?`/`%?` $\to$ `! ArithErr`) | Zero-trivia binary tokens at **identical infix precedence** to `+`/`*`; lowers in `P5 M0-ANF` to panic-free `checked_*` + early `Err` return (**zero Wall-2 SMT obligation**). Rejects outside `! E` (`E-TYP-CHECKED-OP-OUTSIDE-RESULT`); warns via `W-REDUNDANT-CHECKED-OP` if SMT already proves safety. | Unconstrained external monetary amounts (`total +? fee`, `qty *? price`) |
| **Tier 3: Nominal Wrapping / Saturating** | `Wrap<U>` / `Sat<U>` (`std.num`) | **100% Total** (never fails, never panics) | Transparent `opaque` wrappers (`#[repr(transparent)]`) implementing `+`, `-`, `*`, bitwise ops (`Wrap<U>`). Zero runtime overhead; explicit `.into_inner()` boundary. | Checksums, hashes, sequence-number wraparound (`Wrap<U64>`), clamped quotas/counters (`Sat<U32>`) |

### 5. Formal & Practical Consequences
* **Formal:** Guarantees zero silent integer overflow and zero arithmetic panics across 100% of Zone A/B/C code while keeping Tier 1 SMT verification fast (`<5ms` in-process interval/IDL discharge) and Wall 2 proof size minimal.
* **Practical:** Pure bounded logic reads like natural mathematics (`a + b`, zero `! Overflow` noise), unconstrained financial arithmetic stays crisp at full infix precedence (`qty *? unit_price +? tax`), and `W-REDUNDANT-CHECKED-OP` gently guides developers toward simpler infallible code when guards already suffice.

### 6. Cross-References
* `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` (`E-TYP-UNCHECKED-OVERFLOW`, `E-TYP-CHECKED-OP-OUTSIDE-RESULT`, `W-REDUNDANT-CHECKED-OP`)
* `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (`std.num`: `Wrap<U>`, `Sat<U>`, `Overflow`, `ArithErr`)
* **ADR-006** (`-> T ! E` & Single-Glyph Exit), **ADR-008** (Checked-Propagate Operators), **ADR-025** (`Decimal<S>` & `I256` Single Rounding)

---

## ADR-048: Public-Explicit / Private-Inferred Effect & Error Rows + Anonymous ACI Error Unions (`! E1 | E2`) vs. Global Inference vs. Mandatory Annotations Everywhere

* **Status:** Locked (Milestone 30 Track 2 $\rightarrow$ Milestone 32 Track 10 $\rightarrow$ Milestone 33 `16_...md` `GFI1 v2` $\rightarrow$ Milestone 34 `20_...md` Core $\lambda_{\text{Gift}}$ v2)
* **Milestone Lineage:** M20 (Salsa 2022 + `GFI1` early cutoff) $\rightarrow$ M30 (`-> T ! E`, `| ..SubErr`, unique-wrapper `?`) $\rightarrow$ M33 (`GFI1 v2` 1M-LOC monorepo contracts) $\rightarrow$ M34 (Core $\lambda_{\text{Gift}}$ v2 `Fail<E>` row + ACI error unions)
* **Primary Diagnostics:** `E-TYP-AMBIGUOUS-ERR-LIFT`, `E-EFF-MISSING-CAPABILITY`, `E-EFF-UNHANDLED-EFFECT`, `E-SYN-MISSING-EXPORT-SIG`
* **Wall-2 TCB Impact:** `+0 LOC` (row polymorphism and ACI union canonicalization erase to closed tagged sums in `P3.5`/`P5` before Wall 2)

### 1. Context
Effect systems (Koka, OCaml 5, Eff) and checked error systems (Java, Zig, Swift, Rust `thiserror`) historically stumble over the exact same ergonomic cliff:
* **If every function and closure must explicitly annotate its full effect row and error set**, developers drown in Java-style `throws A, B, C, D` boilerplate on 5-line private helpers and `|>` pipeline lambdas.
* **If the compiler performs global whole-program Hindley-Milner row inference across module/package boundaries**, a 1-line edit inside a leaf helper silently changes the inferred effect or error signature of an exported API, triggering catastrophic recompilation cascades in a 1M-LOC monorepo, breaking `GFI1 v2` early cutoff, and making error messages point 6 call frames away from the actual bug.
* **If every function combining two error types (`DbErr` and `HttpErr`) must define a bespoke nominal wrapper enum (`type SyncErr = Db(DbErr) | Http(HttpErr)` + `From` impls)**, service orchestration layers become 40% error-plumbing boilerplate.

### 2. Considered Options
1. **Option A — Global Whole-Program Effect & Error Inference Everywhere (Koka / Haskell Style):** Omit `with` and `! E` annotations even on `export fn`, inferring full polymorphic rows across package boundaries.
2. **Option B — Mandatory Explicit `with` and `! E` Annotations Everywhere + Nominal-Only Error Types (Java / Rust `thiserror` Style):** Require explicit annotations on every private helper and closure, and require a named nominal `type` for every error combination.
3. **Option C — Public-Explicit / Private-Inferred Discipline + Anonymous ACI Structural Error Unions (`! E1 | E2`) & `| ..SubErr` Composition (Selected):** Require explicit parameter, return, `with`, and `! E` signatures on all `export` declarations (and `effect` / `design` public contracts), infer effect and error rows automatically on module-private `fn`s and lambdas via Leijen/Remy ordered row polymorphism, and allow anonymous ACI (Associative, Commutative, Idempotent) error unions (`! DbErr | HttpErr`) alongside nominal `| ..SubErr` sums.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Global Inference Across `export` Boundaries) Was Rejected:**
  * *Monorepo Recompilation Cascade & `GFI1 v2` Failure:* Salsa 2022's 4-hash `GFI1 v2` early cutoff (ADR-028) depends on computing a package's public interface **without typechecking private function bodies**. Global inference forces downstream packages to re-check whenever any upstream private body changes.
  * *Accidental Capability Leakage:* Adding a temporary `Http.get(...)` call inside a private helper could silently add `Http` to an exported Zone A/B function's inferred effect row, violating security boundaries and breaking SemVer without a compile error at the boundary.
  * *AI Context Bloat:* Agents consuming compact `GFI1 v2` stubs (~80% token reduction, `22_...md`) rely on `export` signatures being 100% self-documenting.
* **Why Option B (Mandatory Annotations Everywhere + Nominal-Only Errors) Was Rejected:**
  * *Pipeline & Refactoring Friction:* Writing `orders |> filter((o: Order) with [] -> Bool => o.total > 0)` or updating 12 private helpers when a single leaf adds `Observe` destroys developer flow.
  * *Wrapper Enum Proliferation:* Forcing bespoke `type HelperErr = Db(DbErr) | Parse(ParseErr)` declarations for every intermediate orchestration function adds hundreds of lines of noise per microservice.

### 4. Locked Decision

#### 4.1 The Public-Explicit / Private-Inferred Boundary Law
| Declaration Kind | Parameter & Return Types | `with` Effect Row | `! E` Error Channel | Rationale |
| :--- | :---: | :---: | :---: | :--- |
| **`export fn` / `export effect` / `export design` `on`** | **Explicit Required** | **Explicit Required** (omitted = pure `with []`) | **Explicit Required** (omitted = infallible) | 100% self-contained `GFI1 v2`, Salsa early cutoff, SemVer & security boundary enforcement, AI stub fidelity |
| **Module-private `fn`** | Explicit params/return (body inferred) | **Inferred** if omitted (explicit allowed to seal) | **Inferred** if omitted (explicit allowed to seal) | Zero ceremony during local decomposition; compiler checks inferred row against enclosing `export` callers |
| **Local Lambdas (`x => expr`, `_`)** | **Inferred** (bidirectional) | **Inferred** (polymorphic row `ε`) | **Inferred** (polymorphic `Fail<E>`) | Crisp `|>` pipelines & higher-order combinators (`map`, `filter`, `fold`) |

#### 4.2 Anonymous ACI Structural Error Unions (`! E1 | E2`) & Zero-Glue Lifting
1. **ACI Canonicalization:** Anonymous error unions in `! E1 | E2` obey **Associativity** (`(A | B) | C == A | B | C`), **Commutativity** (`A | B == B | A`), and **Idempotence** (`A | A == A`). At `P1`/`P3.5`, the compiler normalizes every union by canonical `TypeId` sort order into a closed tagged sum, guaranteeing identical layout and deterministic Maranget exhaustiveness checking in `catch`.
2. **Subtyping Widening via `?`:** Inside a function returning `-> T ! DbErr | HttpErr | AuthErr`, invoking a callee returning `-> U ! DbErr` or `-> U ! DbErr | HttpErr` with postfix `?` widens automatically (**zero wrapper glue**, zero `Into` impls required).
3. **Seamless Bridge to Nominal Public Error Types:**
   * Public APIs may expose either clean anonymous unions (`export fn sync() with Db + Http -> Unit ! DbErr | HttpErr`) or flattened nominal sum types using variant spread (`export type BillingErr = | ..DbErr | ..PayErr | QuotaExceeded`), plus unique-wrapper `?` lifting (`E-TYP-AMBIGUOUS-ERR-LIFT` on multi-variant collision).
   * Exhaustive `catch` narrows remaining error rows cleanly: handling `DbErr` inside `catch` reduces `! DbErr | HttpErr` to `! HttpErr`.

### 5. Formal & Practical Consequences
* **Formal:** Preserves decidable Leijen/Remy ordered row-polymorphic inference inside modules while keeping cross-package `GFI1 v2` interfaces 100% explicit, modular, and early-cutoff-friendly. ACI canonicalization ensures error-set order never causes spurious type mismatches or non-deterministic wire/IR hashes.
* **Practical:** Eliminates both Rust's `thiserror`/`From` wrapper boilerplate and Java's checked-exception fatigue, while giving teams and AI agents crystal-clear exported contracts at every module boundary.

### 6. Cross-References
* `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` (§2 `GFI1 v2` & Salsa 2022)
* `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (§2 Effect Rows & `Fail<E>`)
* `22_GOD_TIER_HUMAN_AI_SYNERGY_AND_HALLUCINATION_IMMUNITY.md` (§2 `GFI1 v2` Context Compression)
* **ADR-006** (`-> T ! E`, `fail`/`catch`, `| ..SubErr`), **ADR-028** (Salsa 2022 + 4-Hash `GFI1 v2`)

---

## ADR-049: Zero-Keyword Compile-Time Dimensional & Linear Length-Indexed Types (`Str<M + N>`, `Money<C>`, `FxQuote`) vs. Full Dependent Types (Idris/Lean)

* **Status:** Locked (Milestone 32 Track 1 & 7 $\rightarrow$ Milestone 33 `18_...md` §2 & §7 `REF-OPAQUE-1`, `FX-1..3` $\rightarrow$ Milestone 34 `19_...md`)
* **Milestone Lineage:** M22/M25 (`Decimal<S>`, `BoundedVec<T, N>`, `BoundedStr<N>`) $\rightarrow$ M32 (`Str<N>`, `Money<C: Currency>`) $\rightarrow$ M33 (`REF-OPAQUE-1`, `FX-1..3` `FxQuote`/`FxLeg` + `0x08 EuclidScale`, 3-layer Rust-0 erasure)
* **Primary Diagnostics:** `E-TYP-CURRENCY-MISMATCH`, `E-REFLECT-OPAQUE-TYPE`, `E-TYP-LENGTH-BOUND-UNPROVEN`, `E-ZON-ALLOC-IN-ZONE-A`
* **Wall-2 TCB Impact:** `+0 LOC` (linear length indices resolve in `P1`/`P3.5` `QF_LIA` and erase to Rust slices; FX rounding reuses existing `GFC1 v2` opcode `0x08 EuclidScale`)

### 1. Context
Production stateful backends suffer from two chronic classes of type-level bugs that standard Hindley-Milner or Rust generics fail to prevent ergonomically:
1. **Fixed-Buffer & String Truncation in Zero-Alloc Cores:** Concatenating `Str<16>` and `Str<32>` into a Zone A `core_m0` buffer requires tracking exact capacity bounds (`Str<48>`) without heap allocation or silent truncation.
2. **Dimensional & Multi-Currency Mixing:** `Money<Usd>` and `Money<Eur>` both wrap `Decimal<2>` (while `Money<Jpy>` wraps `Decimal<0>` and `Money<Kwd>` wraps `Decimal<3>`). Raw `Decimal<S>` allows silently adding USD to EUR or mis-scaling minor units by $1000\times$. Worse, cross-currency FX conversions (`100.01 USD * 0.9137 = 91.379137 EUR -> 91.38 EUR` with `-0.000863 EUR` dust) break naive cross-currency `conserves` laws unless the rounding residual is accounted for explicitly.

The classic academic answer is **full dependent types** ($\Pi$/$\Sigma$ types, type-level arbitrary computation, definitional equality via normalization-by-evaluation as in Idris 2, Agda, or Lean 4). The question for Gift v1.0 was whether to pay the massive complexity tax of full dependent types or achieve 99% of backend dimensional/length safety with **zero new keywords** and **100% decidable** linear arithmetic.

### 2. Considered Options
1. **Option A — Full Dependent Types (Idris 2 / Lean 4 Style $\Pi$/$\Sigma$ Types):** Allow arbitrary runtime values inside types, dependent pattern matching, and proof terms (`Refl`, `rewrite`) embedded in typechecking.
2. **Option B — Untyped Runtime `String` / `Decimal` / `BigDecimal` + Runtime Currency Tags (`struct Money { amt: Decimal, ccy: String }`):** Defer all length and currency checks to runtime `Result` errors.
3. **Option C — Zero-Keyword Linear Length-Indexed Const Generics (`Str<M + N>`) + Sealed Phantom Dimensional Types (`Money<C: Currency>`) + Verified `FxQuote`/`FxLeg` (`FX-1..3`) (Selected):** Restrict type-level arithmetic strictly to decidable linear Presburger expressions (`QF_LIA`: `N`, `M + N`, `N + 1`, `C.SCALE`), seal currency/unit tags behind `opaque type` + `coherent handle for Currency<C>`, and enforce cross-currency conservation via `FxQuote`/`FxLeg` (`0x08 EuclidScale`).

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Full Dependent Types) Was Rejected:**
  * *Undecidable Typechecking & Proof-Term Ceremony:* In Idris/Lean, proving `Vect (m + n) a` equals `Vect (n + m) a` requires manual `plusCommutative` rewrites in application code. Mainstream backend engineers and LLMs hit an immediate productivity wall.
  * *Codegen & Monomorphization Bloat:* Arbitrary dependent types resist clean erasure to boring, zero-`unsafe` Rust-0 code (`core_m0`) and complicate `GFI1 v2` cross-package interfaces.
* **Why Option B (Runtime Currency Tags & Heap Strings) Was Rejected:**
  * *Zone A Disqualification:* Unbounded heap `String` violates `#![no_std]` zero-`alloc` `core_m0`.
  * *Late Production Failure:* Runtime `if a.ccy != b.ccy { return Err(CurrencyMismatch) }` pushes a 100% static domain invariant into runtime error paths, polluting every ledger function with impossible currency-mismatch error branches and allowing `Money<Jpy>`/`Money<Kwd>` minor-unit scaling bugs.

### 4. Locked Decision

#### 4.1 Decidable Linear Length-Indexed Types (`QF_LIA` Const Expressions)
* Type-level natural expressions are strictly restricted to **linear Presburger arithmetic** (`N`, `M + N`, `M - N` guarded by `M >= N`, `k * N` for constant `k`, and associated `const`s like `C.SCALE`).
* `Str<M>.concat(other: Str<N>) -> Str<M + N>` and `BoundedVec<T, M>.extend(other: BoundedVec<T, N>) -> BoundedVec<T, M + N>` typecheck automatically using Gift's Tier 1 `<5ms` `QF_LIA` solver — **zero `plusCommutative` proof terms**, because `M + N == N + M` is decided natively by `QF_LIA`.
* **Zero Monomorphization Bloat (Layer 1 Rust-0 Erasure):** `Str<N>` and `BoundedVec<T, N>` emit thin `#[inline(always)]` wrappers that coerce `[U8; N]` / `[Option<T>; N]` to slices and delegate to `N`-erased `#[inline(never)]` kernels (100% `-F unsafe_code`).

#### 4.2 Sealed Dimensional `Money<C: Currency>` (`FX-1` & `REF-OPAQUE-1`)
```gift
export effect Currency: !CPS {
  const ISO_CODE: Str<3>
  const SCALE: U8
}
export opaque type Money<C: Currency> = Decimal<C.SCALE>
```
* **Compile-Time Isolation (`FX-1`):** `+`, `-`, `+?`, `-?`, `<`, `<=`, `==`, `!=` are strictly homogeneous (`Money<C> × Money<C>`). `Money<Usd> + Money<Eur>` fails statically with **`E-TYP-CURRENCY-MISMATCH`**. Zero implicit coercion to raw `Decimal<S>`.
* **`P3.75 const` Interop (`REF-OPAQUE-1`):** `opaque type` blocks structural reflection (`fields_of`/`layout_of` $\to$ `E-REFLECT-OPAQUE-TYPE`) while permitting exported associated `const`s (`Usd.SCALE`, `Usd.ISO_CODE`), enabling compile-time formatting buffers without piercing encapsulation.
* The exact same zero-keyword pattern generalizes cleanly to physical dimensions in user libraries (`opaque type Quantity<U: Unit> = Decimal<U.SCALE>`).

#### 4.3 Verified `FxQuote<Src, Dst>` & Per-Currency Double-Entry `conserves` (`FX-2`, `FX-3`)
* `opaque type FxQuote<Src: Currency, Dst: Currency>` is constructible **only** via `FxQuote.verify(raw: Untrusted<RawFxQuote>, now: WallTime) -> FxQuote<Src, Dst> ! FxErr`, proving `rate > 0`, `now <= expires_at`, and `Src != Dst`.
* `std.money.convert` returns a self-balancing `FxLeg<Src, Dst> { sold: Money<Src>, bought: Money<Dst>, rounding_residual: Decimal<8>, quote_id: QuoteId }` discharged via existing `GFC1 v2` opcode **`0x08 EuclidScale`** (`sold.as_dec8() * quote.rate == bought.as_dec8() + rounding_residual` with `|rounding_residual| <= half_ulp(Dst.SCALE)`).
* Multi-currency ledgers express conservation **per currency** against an explicit `fx_treasury` (house nostro) book + explicit `rounding_dust` account, keeping 100% of VCs inside decidable linear/Euclidean arithmetic.

### 5. Formal & Practical Consequences
* **Formal:** Delivers compile-time buffer-length safety, zero-cost currency/unit isolation, and mathematically exact FX rounding conservation with **+0 global keywords**, **+0 Wall 2 LOC**, and **100% decidable** typechecking.
* **Practical:** Engineers get the safety wins of dependent types (`Str<M + N>`, `Money<Usd>`) with zero proof-term syntax and zero runtime currency-tag overhead.

### 6. Cross-References
* `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` (§2 `REF-OPAQUE-1`, §7 `FX-1..3`)
* `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md` (§5 3-Layer Erasure)
* `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (`std.money`, `std.text`)
* **ADR-025** (`Decimal<S>` & `I256`), **ADR-043** (`coherent handle for Currency<C>`)

---

## ADR-050: Zero-Ceremony Proof Automation (Spacer CHC + AI CEGIS + Structural Frame Law -> Wall 2 `GFC1 v2`) vs. Manual Dafny/Coq Proof Scripts

* **Status:** Locked (Milestone 25–26 Law #1 Portfolio $\rightarrow$ Milestone 32 Track 10 #2 Hoare Frame Law $\rightarrow$ Milestone 34 `22_...md` & `25_...md`)
* **Milestone Lineage:** M20/M22 (Dual-Wall `GFC1 v2` + Tier 1/2 solvers) $\rightarrow$ M25/M26 (Tier 3 Z3 Spacer CHC + AI CEGIS ghost-lemma synthesis) $\rightarrow$ M32 Track 10 #2 (Tony Hoare Structural Frame Law inside `design`) $\rightarrow$ M34 (`22_...md` Human-AI verification synergy)
* **Primary Diagnostics:** `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`, `E-VER-SPEC-VIOLATION`, `E-VER-TIMEOUT-UNPROVEN`, `W-STATE-VACUOUS-TRANSITION`
* **Wall-2 TCB Impact:** `+0 LOC` (Spacer CHC, AI CEGIS, and Frame Law synthesis live 100% in untrusted Wall 1; Wall 2 checks only ground `GFC1 v2` certificates using `{syn, sha2}`)

### 1. Context
Formal verification tools (Coq/Rocq, Lean 4, Isabelle/HOL, Dafny, Verus) deliver extraordinary mathematical assurance but remain confined to small specialist teams because of **proof ceremony**:
1. **Manual Frame Annotations:** In Dafny/Verus, proving that a state transition preserves untouched fields requires repetitive `modifies` / `ensures this.id == old(this.id)` boilerplate on every method.
2. **Manual Loop Invariants & Ghost Lemmas:** Non-trivial loops and inductive conservation proofs demand 3x–10x lines of interactive `invariant`, `calc { ... }`, and `lemma` proof scripts per line of executable code.
3. **Brittleness Under Refactoring:** Small code changes shatter tactic scripts (`Ltac`, `simp`), destroying production velocity and causing LLMs to hallucinate broken proof scripts.

Gift's **Zero-Fear-of-Backend-Complexity Law** demands the opposite trade-off: keep the user surface declarative (`spec` with 9 natural clauses: `must`, `forbid`, `conserves`, `always`, `eventually`, `unique`, `example`, `property`, `simulate`) and push 100% of proof discovery into an untrusted, multi-engine Wall 1 automation stack verified independently by Wall 2 `gift-verifier`.

### 2. Considered Options
1. **Option A — Interactive Tactic / Proof-Script Language Inside Gift (Coq / Lean 4 / Dafny Style):** Add `lemma`, `proof`, `calc`, `assert`, `modifies`, and tactic blocks to Gift's surface grammar.
2. **Option B — Fully Automatic One-Shot SMT Only (No Loop-Invariant Synthesis, No CEGIS):** Rely solely on single-query `z3`/`cvc5` without CHC synthesis or AI hint discovery, rejecting any loop or nonlinear invariant that times out.
3. **Option C — Zero-Ceremony 3-Pillar Wall 1 Proof Automation (Structural Frame Law + Tier 1/2/3 Z3 Spacer CHC + Zero-Trust AI CEGIS) Verified by Wall 2 `GFC1 v2` (Selected):** Eliminate manual frame annotations via `design` `var` immutability, automate loop invariants via Tier 3 Z3 Spacer (`HORN`) re-verified as 4 ground Floyd-Hoare VCs, and handle the hard 5% tail via a zero-trust, `spec_immutable: true` AI CEGIS loop — all compiling down to standalone offline `GFC1 v2` certificates checked by Wall 2.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Manual Coq/Dafny Proof Scripts) Was Rejected:**
  * *3x–10x Maintenance Tax & Keyword Bloat:* Embedding a tactic language doubles the language surface, requires PhD-level proof engineering for routine business-logic edits, and makes every schema refactoring break dozens of brittle proof scripts.
  * *Wall 2 TCB Risk:* Expanding the surface proof language risks creeping tactic complexity into the trusted checker.
* **Why Option B (One-Shot SMT Only) Was Rejected:**
  * *Loop & Nonlinear Cliff:* Single-query `QF_LIA` SMT cannot synthesize inductive loop invariants over `BoundedVec`/`BoundedMap` folds or discover algebraic cuts for `QF_NIA` fee/interest curves, forcing developers prematurely into `by trust` escape hatches.

### 4. Locked Decision

#### 4.1 Pillar 1 — Hoare Structural Frame Law (Zero Manual `modifies` Clauses)
Inside `design`, bare fields (`id: Str<32>`, `owner_id: AccountId`, `currency: Usd`) are **structurally immutable**, while mutable state fields carry `var` (`var released: Money<Usd>`). `P5/P6` automatically emits frame equalities `f' == f` for every bare field and every `var` field not lexically written in an `on` transition — eliminating ~70% of traditional Dafny/Verus frame annotations with zero surface syntax.

#### 4.2 Pillar 2 — 3-Tier Automated Solver Portfolio + Spacer CHC Re-Verification
1. **Tier 1 (`<5ms`, In-Process):** Decides ~80% of VCs (IDL/EUF/ADT/interval bounds) live in `gift-lsp` on every keystroke.
2. **Tier 2 (`50ms–500ms`, Warm `z3`/`cvc5` Subprocess Pool + `carcara`):** Discharges `QF_LIA`, `BoundedMap` ground axioms, `0x08 EuclidScale`, `0x0A PolyCone`, and `0x0B IntervalCert`; `carcara` elaborates Alethe proofs into `GFC1 v2`.
3. **Tier 3 (`5s–30s`, Async CLI/CI Z3 Spacer `HORN` CHC Oracle):** Synthesizes loop invariants and `eventually` ranking functions automatically. Crucially, **Spacer itself is untrusted**: every candidate invariant $I$ is immediately re-verified via **4 ground Floyd-Hoare VCs** (initiation, consecution, safety, termination) through Tier 1/2 + `carcara` $\to$ `GFC1 v2` $\to$ Wall 2.

#### 4.3 Pillar 3 — Zero-Trust AI CEGIS Ghost-Lemma Synthesis Loop
When Tier 1–3 returns `unknown` and the 500ms `bolero`/DST falsifier finds no counterexample:
* An untrusted LLM receives **only** the minimal `M0-ANF` VC slice and `MARCO` MUS hypotheses (bounded `MAX_ITERS = 5`, cached in `.gift_cache/cegis_hints.bin` by `BLAKE3(vc_ast_hash)`).
* **Strict `spec_immutable: true` Firewall:** Output grammar is restricted to ghost annotations (algebraic cuts, candidate loop invariants, rank expressions); any edit to executable code or `spec` assertions is syntactically rejected.
* **Offline CI Determinism:** Accepted hints must pass Tier 1/2 + `carcara` $\to$ `GFC1 v2` $\to$ Wall 2, and are persisted back via `gift fix --apply-hints` so CI builds remain **100% offline, deterministic, and zero-LLM-at-build-time**.
* **Honest Escape Hatch (Law #1):** Truly undecidable residual obligations escalate cleanly to `by dst` or time-bombed, ticketed `by trust(owner, expires, ticket)` (strictly isolated by Evidence Lattice `EV-1..3`, never tainting `Proven` certificates).

### 5. Formal & Practical Consequences
* **Formal:** Achieves Dafny/Verus-grade mathematical soundness (every `Proven` obligation is independently re-checked by Wall 2 `gift-verifier` with `{syn, sha2}` only) while keeping Wall 2 TCB expansion at **`+0 LOC`**.
* **Practical:** Reduces proof-to-code ratio from 3x–10x (Coq/Dafny) down to ~0.1x–0.3x declarative `spec` blocks; engineers write *what* must hold (`conserves`, `must`, `forbid`), while Wall 1 discovers *why* it holds.

### 6. Cross-References
* `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #2 Hoare Frame Law)
* `22_GOD_TIER_HUMAN_AI_SYNERGY_AND_HALLUCINATION_IMMUNITY.md` (§4 CEGIS & `MARCO` MUS)
* `25_GOD_TIER_COMPARATIVE_SUPREMACY_MATRIX.md` (Gift vs. Dafny / Idris 2 / Lean 4)
* **ADR-012** (Dual-Wall Verification), **ADR-015** (Tier 1/2/3 Portfolio), **ADR-019** (SMT Rescue & AI CEGIS), **ADR-039** (Law #1 Mitigation)

---

## ADR-051: 1-Level `_` Placeholder Lambdas Coexisting with Pratt `x => expr` (Banning Nested `_`) vs. Explicit-Only Lambdas

* **Status:** Locked (Milestone 30 Track 4 $\rightarrow$ Milestone 32 Track 8 `gift fmt` $\rightarrow$ Milestone 34 `01_...md` & `24_...md`)
* **Milestone Lineage:** M21 (`fn(x) => expr` + `|pat|`) $\rightarrow$ M30 Track 4 (Pratt `x => expr`, banning `|pat|`, adding 1-level `_` placeholder) $\rightarrow$ M32–M34 (unified `|>` `RelPlan` pipelines & `gift fmt` canonicalization)
* **Primary Diagnostics:** `E-SYN-NO-PIPE-CLOSURE`, `E-SYN-INVALID-LAMBDA-PARAM`, `E-SYN-NESTED-PLACEHOLDER`, `E-SYN-AMBIGUOUS-PLACEHOLDER`
* **Wall-2 TCB Impact:** `+0 LOC` (desugars purely in `P0.5`/`P1` AST lowering to standard `x => expr` lambdas)

### 1. Context
Gift v1.0 makes `|>` pipelines the universal idiom for both in-memory collection transforms (`Zone A/B`) and unified multi-backend `RelPlan` queries (`Postgres`, `DuckDB`, `Tantivy`, `BoundedFold` — ADR-010):
```gift
let high_value = orders
  |> filter(_.status == .Paid && _.total > 100.00)
  |> map(_.id)
```
Without placeholder syntax, short single-field projections and predicates repeat dummy parameter names (`o => o.status == .Paid`, `o => o.id`) across every pipeline stage. Conversely, Scala's unrestricted `_` placeholder lambdas are infamous for **nested scoping traps** (`xs.map(f(_, g(_)))`, where `_` binds to the innermost enclosing expression in ways that baffle both humans and LLMs) and **positional multi-`_` arity confusion** (`_ + _` creating a 2-arg function vs. `_.a + _.b` expecting 1 arg).

### 2. Considered Options
1. **Option A — Explicit Pratt `x => expr` Lambdas Only (No `_` Placeholder):** Require `o => o.id` and `o => o.total > 0` everywhere.
2. **Option B — Unrestricted Scala-Style `_` Placeholders (Nested & Multi-Arity):** Allow `_` at arbitrary nesting depth and bind each distinct `_` to a fresh positional parameter (`_ + _` $\to$ `(a, b) => a + b`).
3. **Option C — Pratt `x => expr` Coexisting with Strictly 1-Level Single-Arg `_` Placeholder (Banning Nested `_`) (Selected):** Keep right-associative Pratt `x => expr` (Tier 19, zero-backtracking) as the universal lambda syntax; permit `_` **strictly as a 1-level single-parameter sugar inside immediate call arguments** (binding all `_` occurrences at that single level to the same implicit `__arg`), and statically ban nested `_` across inner calls/closures.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Explicit-Only Lambdas) Was Rejected:**
  * *Pipeline Noise:* In `RelPlan` queries and data pipelines (`orders |> filter(_.active) |> sort_by(_.created_at) |> map(_.id)`), repeating `o => o.` four times adds visual clutter without adding semantic clarity.
* **Why Option B (Unrestricted Scala-Style `_`) Was Rejected:**
  * *Nested Scope Ambiguity:* In `xs |> map(format(_, normalize(_)))`, readers cannot tell whether `_` binds to `map`'s lambda or `normalize`'s argument — a notorious source of Scala bugs and LLM syntax errors.
  * *The `_.a + _.b` vs. `_ + _` Arity Trap:* In Scala, `_.total > 0 && _.paid` fails unexpectedly because two `_`s create a **2-argument** function `(x, y) => x.total > 0 && y.paid` instead of a 1-argument predicate!

### 4. Locked Decision
1. **Universal Pratt `x => expr` (Tier 19, Zero Backtracking):**
   * `x => expr`, `(a, b) => expr`, `() => expr`, `x => { ... }` parse with zero backtracking by parsing the LHS as an ordinary expression/tuple and reinterpreting it as a parameter list upon encountering `=>` (`E-SYN-INVALID-LAMBDA-PARAM` if non-bindable).
   * Pipe closures (`|x| expr`) remain permanently banned (`E-SYN-NO-PIPE-CLOSURE`), eliminating picket-fence collision with `|>` and `||`.
2. **Strictly 1-Level Single-Arg `_` Placeholder:**
   * Permitted **only** inside an immediate call argument `f(..., expr_with_placeholder, ...)` where the expected parameter type is a 1-argument function `fn(T) -> U`.
   * **Single-Parameter Binding (Solving Scala's Trap):** All `_` occurrences at that immediate level refer to the **same** single parameter `__arg`, so `orders |> filter(_.status == .Paid && _.total > 100.00)` desugars cleanly to `orders |> filter(__arg => __arg.status == .Paid && __arg.total > 100.00)`.
   * **Hard Ban on Nested `_` (`E-SYN-NESTED-PLACEHOLDER`):** Any `_` appearing inside an inner function call's lambda argument, nested block, or nested `=>` lambda is rejected at `P0.5`/`P1` with a `MachineApplicable` quick-fix expanding the outer expression to explicit `x => ...`.
   * **Multi-Argument Lambdas Must Be Explicit:** `fold(0, (acc, x) => acc +? x)` always uses explicit `(acc, x) => ...` (rejecting multi-arg `_` with `E-SYN-AMBIGUOUS-PLACEHOLDER`), eliminating 100% of positional arity ambiguity.

### 5. Formal & Practical Consequences
* **Formal:** Desugars deterministically in a single pass before typechecking/effect-inference (`+0 LOC` Wall 2 TCB, 100% LL(2) compatible, zero interaction with `_` wildcard patterns in `match` or `let _ = ...`).
* **Practical:** Pipelines read with maximum clarity (`orders |> filter(_.total > 0 && _.paid) |> map(_.id)`) while multi-arg reductions (`(acc, x) => ...`) and complex nested logic remain crystal clear and self-documenting.

### 6. Cross-References
* `01_SUPREME_INTENT_GRAMMAR_M29_M30.md` (§3.5)
* `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` (`E-SYN-NO-PIPE-CLOSURE`, `E-SYN-INVALID-LAMBDA-PARAM`)
* **ADR-007** (`{}` Blocks & Pratt `x => expr` Lambdas), **ADR-010** (`|>` Unified `RelPlan` Queries)

---

## ADR-052: 10-Year `edition` Evolution Constitution & Permanent 30-Global-Keyword Freeze vs. Unbounded Keyword Growth

* **Status:** Locked (Milestone 34 `26_GOD_TIER_V1_TO_V2_EVOLUTION_ROADMAP.md` & `27_...md`)
* **Milestone Lineage:** M30 (30-keyword lock) $\rightarrow$ M32 Track 2 (deleting `loop`, demoting `decide` to contextual) $\rightarrow$ M33 (`G-CTX-4` LL(2) contextual proof) $\rightarrow$ M34 (10-year `edition` constitution `2027 -> 2030 -> 2036`, `GFI1 v2` TLV `0x0010+`, `MachineApplicable` gate)
* **Primary Diagnostics:** `E-KW-RESERVED-FREEZE`, `E-ED-CROSS-BOUNDARY-FEATURE`, `E-ED-NOT-AUTOMATABLE`, `W-ED-DEPRECATED-IDIOM`, `E-LEX-NO-AT`
* **Wall-2 TCB Impact:** `+0 LOC` (`edition` affects strictly `P0`–`P3` frontend syntax/lints/preludes; Wall 2 `GFC1` and `core_m0` ABI remain invariant across all editions)

### 1. Context
Long-lived programming languages historically die or fracture along two failure modes:
1. **Ecosystem-Splitting Flag Days (Python 2 $\to$ 3, Scala 2 $\to$ 3):** Coupling surface syntax evolution to incompatible IR/ABI/macro changes forced entire dependency graphs to migrate simultaneously, stranding production codebases for a decade.
2. **Unbounded Keyword Creep (C++, Java, Rust):** Every major release steals common domain identifiers (`async`, `await`, `yield`, `record`, `sealed`, `try`, `gen`), accumulating 60–100+ reserved words, bloating parser complexity, and breaking older codebases.

Gift v1.0 is designed for **10+ year mission-critical stateful backends** (ledgers, clearinghouses, regulated workflows). Teams must be able to upgrade a 1,000,000-LOC monorepo incrementally from `v1.0 (2027)` through `v1.5` and `v2.0 (2030)` (adding custom Raft/Paxos `std.consensus`, MPST choreographies, and CALM lattice verification) with **zero flag days**, **zero macro splits**, and **zero keyword growth**.

### 2. Considered Options
1. **Option A — Unbounded Keyword Growth + Big-Bang Major Versions (Python 3 / Scala 3 Model):** Reserve new global keywords in every major release and allow IR/ABI breaks between v1 and v2.
2. **Option B — Permanent Language Freeze (Go 1.0–1.17 Model, Zero Syntax Evolution):** Never introduce editions or new language capabilities even when distributed verification advances (`v1.5`/`v2.0`).
3. **Option C — 10-Year `edition` Evolution Constitution + Permanent 30-Global-Keyword Freeze + Edition-Neutral `GFI1 v2` (Selected):** Freeze global reserved words permanently at **exactly 30** (`E-KW-RESERVED-FREEZE`), scope `edition = "2027" | "2030"` strictly to `P0–P3` frontends, link mixed-edition packages into one binary via edition-neutral `GFI1 v2` (extended via TLV `0x0010+`), and gate every edition change on a 100% deterministic `MachineApplicable` `gift fix --edition` migrator.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Unbounded Keyword Growth + Major-Version Splits) Was Rejected:**
  * *Dependency-Graph Deadlock:* If `ledger_core` (`v1.0`) cannot link directly with `settlement` (`v2.0`) inside one Rust-0 binary, enterprises refuse to upgrade for 5–8 years, splitting the package ecosystem in half.
  * *Identifier Theft:* Stealing `quorum`, `roles`, `choreo`, `calm`, or `tactic` as global keywords breaks existing financial/workflow variable names (`let quorum = 3`, `let roles = ...`) across customer codebases.
* **Why Option B (Total Freeze Without Editions) Was Rejected:**
  * *Accumulated Historical Baggage:* Without editions, minor warts (e.g., promoting a `v1.0` `W-*` warning to an error or retiring a deprecated prelude alias) can never be cleaned up cleanly over a 10-year horizon.

### 4. Locked Decision

#### 4.1 Permanent 30-Global-Keyword Freeze Law (`E-KW-RESERVED-FREEZE`)
The global reserved word set is **permanently frozen at 30 tokens** (`28` syntax + `true`/`false`) across `v1.0`, `v1.5`, `v2.0`, and all future editions:
```text
use      type     effect   fn       handle   spec     design   export   as       let
var      if       else     match    in       for      while    break    continue return
with     when     fail     catch    is       parallel race     self     true     false
```
Adding a 31st global keyword is constitutionally prohibited. Every future capability MUST use one of three zero-keyword mechanisms:
1. **LL(2)-Disjoint Contextual Keywords (`G-CTX-4`):** Parsed as `LowerIdent` in the lexer; promoted only in unambiguous positions (e.g., `consensus`, `quorum`, `roles`, `choreo`, `calm`, `monotone`, `poly_cone`, `interval_cert` in `FIRST(Item)` or `spec ... by <tactic>`). User variables `let quorum = 3` and `let calm = true` remain 100% valid forever.
2. **`std.*` Reserved `PkgId(0)` Modules:** `std.consensus.{Raft, Paxos, Wal, NetMesh}`, `std.choreo.{Channel, Role}`, `std.calm.{LWWMap, EscrowMesh}`.
3. **Existing 7-Construct Composition:** `effect`, `handle`, `design`, `spec ... by <tactic>`, `with`, and `|>` pipelines.

#### 4.2 Edition-Scoped Frontends (`P0–P3`) & Mixed-Edition `GFI1 v2` Interoperability
* Each package declares `edition = "2027"` (v1.0) or `"2030"` (v2.0) in `gift.toml` with a **minimum 10-year Tier-1 compiler support guarantee** (`"2027"` supported through at least `2037`).
* An `edition` governs **strictly `P0–P3`** (surface idioms, default lint severity, `std.prelude.<edition>`). Editions **never** alter `core_m0` 5-arg ABI, `BoundedMap` layout, `GFI1 v2` canonical semantics, `GSP2` CPS frames, `gift_idempotency` wire contracts, or Wall 2 `GFC1` soundness.
* `GFI1 v2` is **edition-neutral** (with forward-compatible `0x0010+` TLV sections for `v1.5`/`v2.0` metadata like `ChoreoProtocol` or `CalmLattice`). A `"2027"` package and `"2030"` package link seamlessly into **one static Rust-0 binary** inside the same monorepo with zero FFI shims (`E-ED-CROSS-BOUNDARY-FEATURE` emitted only if a `"2027"` package attempts to invoke a `v2.0`-only surface construct directly).

#### 4.3 The `MachineApplicable` Migration Gate & Wall 2 Equivalence Verification
1. **Constitutional Gate (`E-ED-NOT-AUTOMATABLE`):** No syntax or idiom deprecation may enter a future edition without a 100% deterministic, type-directed `MachineApplicable` CST + `TriviaMap` rewrite rule.
2. **Two-Phase Deprecation:** Every slated change first ships as `W-ED-DEPRECATED-IDIOM` with a `MachineApplicable` quick-fix in a `v1.x` release under `edition = "2027"`.
3. **Lossless, Proof-Checked Upgrade (`gift fix --edition <next>`):** Preserves 100% of comments via `TriviaMap`, formats with Zero Column Alignment ($O(1)$ diffs), bumps `gift.toml`, and asserts **identical `GFI1 v2` public API hashes and Wall 2 `GFC1` proof verdicts** before and after upgrade.

### 5. Formal & Practical Consequences
* **Formal:** Mathematically prevents Python 2 $\to$ 3 / Scala 2 $\to$ 3 ecosystem splits by decoupling surface edition evolution from canonical `GFI1 v2` IR, `core_m0` ABI, and Wall 2 `GFC1` semantics; guarantees bounded grammar complexity forever (30 global keywords, 0 `@`, 7 constructs).
* **Practical:** Enterprises adopt Gift v1.0 with a binding 10-year stability guarantee; individual teams in a 1M-LOC monorepo upgrade editions at their own pace with 1-command lossless, proof-verified automation.

### 6. Cross-References
* `26_GOD_TIER_V1_TO_V2_EVOLUTION_ROADMAP.md` (§0–§5)
* `27_GOD_TIER_THIRD_HOSTILE_AUDIT_FINAL_VERIFICATION.md` (§2, §6)
* `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` (`GFI1 v2`, `gift.diag.v1`)
* **ADR-001** (Zero `@`), **ADR-002** (7 Constructs), **ADR-003** (30 Global Keywords), **ADR-011** (Zero Column Alignment `gift fmt`), **ADR-046** (`G-CTX-4` LL(2) Contextual Disjointness)

---

## Appendix: Part 6 Constitutional Compliance & Zero-Drift Verification Matrix

| ADR ID | Global Keywords Added | `@` Attributes Added | Wall-2 (`gift-verifier`) LOC Added | Zone A/B `unsafe` Added | Grammar Class | Primary Coherence / Spec Lock |
| :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **ADR-043** | `+0` (frozen at 30) | `+0` (0) | `+0` (`{syn, sha2}` only) | `0` | 100% LL(2) | `15_...md`, `E-COH-*`, `E-TYP-POLY-RECURSION` |
| **ADR-044** | `+0` | `+0` | `+0` | `0` | 100% LL(2) | `TS-CPS-1..3`, `E-STATE-STALE-ACROSS-YIELD` |
| **ADR-045** | `+0` | `+0` | `+0` | `0` | 100% LL(2) | `IDEMP-1..3`, `E-REC-COMPENSATE-IN-TX` |
| **ADR-046** | `+0` | `+0` | `+0` | `0` | 100% LL(2) + $O(N)$ Pratt | `G-LT-1`, `G-VAR-2`, `G-WHILE-3`, `G-CTX-4` |
| **ADR-047** | `+0` | `+0` | `+0` (`0x0B` existing) | `0` | 100% LL(2) | `E-TYP-UNCHECKED-OVERFLOW`, `W-REDUNDANT-CHECKED-OP` |
| **ADR-048** | `+0` | `+0` | `+0` | `0` | 100% LL(2) | `GFI1 v2`, ACI `! E1 \| E2`, `\| ..SubErr` |
| **ADR-049** | `+0` | `+0` | `+0` (`0x08` existing) | `0` | 100% LL(2) | `REF-OPAQUE-1`, `FX-1..3`, `E-TYP-CURRENCY-MISMATCH` |
| **ADR-050** | `+0` | `+0` | `+0` | `0` | 100% LL(2) | Hoare Frame Law, Spacer CHC, AI CEGIS (`spec_immutable`) |
| **ADR-051** | `+0` | `+0` | `+0` | `0` | 100% LL(2) + Pratt | 1-Level `_`, `E-SYN-NESTED-PLACEHOLDER` |
| **ADR-052** | `+0` (permanent freeze) | `+0` | `+0` | `0` | 100% LL(2) | `E-KW-RESERVED-FREEZE`, `E-ED-NOT-AUTOMATABLE` |

*End of Part 6 (`ADR-043` – `ADR-052`). Combined with Parts 1–5 (`ADR-001` – `ADR-042`), the Gift v1.0 Master Architecture Decision Record Encyclopedia now preserves all **52 locked architectural judgments** across Milestones 1–35 as permanent institutional knowledge.*
