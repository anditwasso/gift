# Gift v1.0 Master Specification — Architecture Decision Record Encyclopedia
## Part 1: Surface Syntax, Lexicon, Grammar, Naming & Type System (ADR-001 – ADR-011)

**Document ID:** `GIFT-SPEC-M33-ADR-PART1`  
**Specification Baseline:** Pure Unified Gift v1.0 (Milestones 1–32 Final Architecture-Frozen Lock)  
**Status:** Frozen Single Source of Truth (SSOT)  
**Scope:** Complete historical and formal Architecture Decision Record (ADR) encyclopedia preserving every language-surface, lexical, grammatical, naming, and type-system judgment, rejected alternative, concrete counterexample, and trade-off rationale from Milestone 1 through Milestone 32.  
**Evaluation Basis (5 Pareto Dimensions):** Every decision is evaluated across **HR** (Human Readability), **AI** (LLM `pass@1` & repairability), **PU** (Parser Unambiguity & LL(1)/$O(N)$ CST stability), **FS** (Formal Soundness & Wall-2 TCB minimality), and **RD** (Refactoring & Diff Locality).

---

## Master ADR Index (Part 1)

| ADR | Title | Milestone Lineage | Core Locked Invariant | Wall-2 TCB Impact |
| :--- | :--- | :--- | :--- | :--- |
| **ADR-001** | The Zero-`@` Revolution (`45 -> 9 -> 0`) | M15 -> M28 -> M29 -> M32 | `TokenKind::At` permanently deleted (`E-SYN-NO-AT-ATTRS`) | `+0 LOC` (pure surface collapse) |
| **ADR-002** | 7 Irreducible Top-Level Constructs & Deleting `module` | M15 -> M28 -> M29 -> M32 | `use, type, effect, fn, handle, spec, design`; file path = module | `+0 LOC` |
| **ADR-003** | Exact 30 Global Reserved Words & Contextual Demotions | M28 -> M29 -> M30 -> M32 | 28 syntax keywords + `true`/`false`; `loop` deleted; `decide` contextual | `+0 LOC` |
| **ADR-004** | Lexer-Enforced `UpperIdent` / `LowerIdent` Naming Constitution & Built-in Uniformity | M22 -> M28 -> M30 -> M32 | `[A-Z]` types/effects/designs/variants; `[a-z_]` values; no `nil`/`u64`/`KB`/`state {}` | `+0 LOC` |
| **ADR-005** | `<T>` Zero-Turbofish with Extended $O(N)$ `FOLLOW_TYPE_ARGS` | M21 -> M28 -> M30 -> M32 | Direct `f<T>(x)` via 1-bit `failed_lt` + extended binary/postfix `FOLLOW_TYPE_ARGS` | `+0 LOC` |
| **ADR-006** | `-> T ! E` + `fail`/`catch` + `T?`/`??` (Banning `?.`) + `\| ..SubErr` | M22 -> M29 -> M30 -> M32 | 0-shot `Fail<E>` row-effect, Single-Glyph Exit Invariant (`?`), no `?.` | `+0 LOC` |
| **ADR-007** | Pratt `x => expr` Lambdas & `{}` Blocks with Virtual Semicolons | M21 -> M28 -> M30 -> M32 | Zero `do`, zero `\|x\|`, zero offside whitespace; nominal `Path { ... }` records | `+0 LOC` |
| **ADR-008** | Call-Site Mandatory `var` + `+?`/`-?`/`*?` Checked-Propagate Arithmetic | M22 -> M29 -> M30 -> M32 | Explicit `f(var x)` MVS-2A exclusivity + infix `+?`/`-?`/`*?`/`/?`/`%?` | `+0 LOC` (checked ops bypass SMT) |
| **ADR-009** | First-Class Typestate `states { ... }` & `from A \| B -> C` inside `design` | M24 -> M29 -> M30 -> M32 | Contextual `states`/`from`, `Order<S>`, flat tagged union + PG `state_tag` | `+0 LOC` (`QF_LIA` on existing `GFC1 v2`) |
| **ADR-010** | Pure `\|>` Pipeline Unified Queries (`RelPlan<Row, B>`, `GroupedQuery`) | M25 -> M27 -> M30 -> M32 | Zero-keyword `\|>` combinators -> PG SQL / DuckDB / Tantivy / Zone A `BoundedFold` | `+0 LOC` |
| **ADR-011** | Zero Column Alignment Law & 10 Canonical `gift fmt` Rules (`F1`–`F10`) | M22 -> M28 -> M30 -> M32 | Zero vertical alignment (`=`, `:`, `=>`, `#N`) for $O(1)$ diff locality; rules `F1`–`F10` | `+0 LOC` |

---

## ADR-001: The Zero-`@` Revolution (`45 @attributes -> 9 CoreAttr -> 0`; Deleting `TokenKind::At`)

- **Status:** Locked (Milestone 29 Track 1; verified in M30 Crown-Jewel Benchmark & M32 Final Audit)
- **Milestone Lineage:** M15–M27 (organic proliferation to 45 `@` attributes) $\rightarrow$ M28 Track 2 (ruthless collapse to 9 `CoreAttr`) $\rightarrow$ M29 Track 1 (total elimination to 0; `TokenKind::At` deleted) $\rightarrow$ M32 Track 10 (Rich Hickey wire-hash decoupling)
- **Primary Diagnostics:** `E-SYN-NO-AT-ATTRS` (`MachineApplicable` auto-fix), `E-ZONE-EXTERN-FORBIDDEN`, `E-WIRE-SCHEMA-DRIFT`
- **Wall-2 TCB Impact:** `+0 LOC` (all lowered IR nodes—`M0-ANF`, `GFC1 v2`, `TaintGate`, `SchemaCompatHash`—remain identical)

### 1. Context
Across Milestones 15 through 27, as Gift absorbed formal verification (`@conservation`, `@policy_theorem`, `@decreases`, `@invariant`), wire evolution (`@wire`, `@schema_lens`), distributed storage (`@sharded`, `@slice`, `@inductive_agg`, `@materialized_view`), security/privacy (`@pii`, `@resource_guarded`, `@public_route`, `@redline`), memory control (`@mem`, `@in_place`, `@cap`), testing (`@test`, `@prop`, `@dst`), and compiler metadata (`@derive`, `@validate`, `@host`, `@allow`, `@deprecated`, `@cfg`), the surface grammar accumulated **45 distinct `@attribute` annotations**.

In Milestone 28 (Track 2), a forensic red-team audit recognized that `@attributes` had become a "Spring/Java annotation soup" that degraded both human comprehension and LLM `pass@1` code generation: models routinely hallucinated non-existent attributes (`@pure`, `@serializable`, `@no_alloc`, `@transactional`), misremembered key-value argument spelling inside `@(...)`, and duplicated domain semantics across `@validate` and `spec`. Milestone 28 compressed the registry from 45 attributes down to **9 `CoreAttr`**: `@derive`, `@wire`, `@validate`, `@mem`, `@host`, `@test`, `@allow`, `@deprecated`, and `@cfg`.

Milestone 29 (Track 1) then asked the first-principles question: *if 36 of 45 attributes were already better expressed by native language constructs, types, `spec`, or `gift.toml`, why keep `@` in the lexer at all?*

### 2. Considered Options
1. **Option A — Retain the Full 45-Attribute Registry (M15–M27 Status Quo):** Keep per-feature `@` decorators for every subsystem.
2. **Option B — Freeze at the 9 `CoreAttr` Registry (M28 Lock):** Cap `CoreAttr::COUNT <= 9` (`@derive`, `@wire`, `@validate`, `@mem`, `@host`, `@test`, `@allow`, `@deprecated`, `@cfg`).
3. **Option C — Total Zero-`@` Elimination (M29–M32 Lock):** Permanently delete `TokenKind::At` (`@`) from the lexer and assign every remaining concern to its exact native semantic home (value-first induction, `when` refinements, native wire syntax, Zone construction, `extern effect` / `handle ... by extern`, unified `spec`, `gift.toml`, and structured `///` doc trivia).

### 3. Rejected Alternatives & Exact Failure Modes
- **Option A (45 `@attributes`) — Rejected:**
  - *Hallucination & Schema Drift Failure:* LLMs trained on Rust (`#[...]`), Java (`@...`), Python (`@...`), and TypeScript decorators systematically confuse attribute names, placement, and argument syntax.
  - *Dual-Source-of-Truth Failure:* Having both `@validate(min=1)` on a field and `spec must amount > 0` created two parallel constraint languages that drifted out of sync between HTTP boundary validation, CBOR decoding, and Tier-1 SMT bounds.
  - *Syntactic Noise Counterexample (M27 Sharded Ledger):*
    ```gift
    // REJECTED M27 STYLE (6 @attributes before 1 line of business logic):
    @derive(Eq, Hash, Codec, Debug)
    @sharded(key = shard)
    @slice(max_keys = 16)
    @mem(no_alloc, core_err)
    @wire(id = "ledger.v1")
    design Ledger { ... }
    ```
- **Option B (9 `CoreAttr`) — Rejected:**
  - *Broken-Window Gravity:* Once `@` exists in the lexer, every future feature proposal faces relentless pressure to "just add one more `@attr`" instead of designing clean composable semantics.
  - *Profile-Macro Ambiguity:* Retaining `@` forced the M21/M28 parser to maintain a two-mode rule distinguishing single-segment `@ident` compiler attributes from dotted `@alias.template` profile sugar.
  - *Redundant Ceremony:* Even with only 9 attributes, almost every domain file still started with `@derive(Eq, Ord, Hash, Codec, Debug)` on every `type`, `@test` on every unit test, and `@validate` on every DTO.

### 4. Locked Decision
`TokenKind::At` (`@`) is **permanently deleted** from `gift-syntax` (`CoreAttr::COUNT == 0`). Any `@` character outside a string literal or comment emits `E-SYN-NO-AT-ATTRS` with a `MachineApplicable` fix hint routing the author to the native construct. `use @profile.Ident` is likewise replaced by `use profile.Ident`.

Every one of the 9 surviving M28 `CoreAttr`s collapses **losslessly** into its native home:

| Historical `@attr` (M28 9-CoreAttr) | Zero-`@` Native Replacement (M29–M32 Lock) | Formal / Compiler Mechanism |
| :--- | :--- | :--- |
| `@derive(...)` | **Value-First by Default** (`opaque type` opts out) | P1 structural induction auto-synthesizes `Eq, Ord, Hash, Codec, Debug, Display, Default` (if all fields have defaults), `Arbitrary` (under test/dst respecting `when`), `MetricLabels`, and unique-payload `From`. Types containing `Secret<T>` or `SealedPii<T, S, P>` automatically fail structural `Display`/`Codec`/`Eq` by induction. |
| `@validate(...)` | **Unified `when` Refinements** | `type PosCents = Decimal<2> when self > 0.00` and field-level `qty: Int when qty > 0`. One AST node feeds `PolicyVerified<T>`, `Codec` decode, Tier-1 SMT bounds, `Arbitrary`, and `gift bindgen`. |
| `@wire(...)` | **3-Tier Native Wire Identity + `schema.lock`** | Tier 1 (internal): zero tags. Tier 2 (persisted default): zero manual tags; `GFI1 v2` auto-assigns `BLAKE3("GIFT:FIELD:V2\0" \|\| wire_name)` pinned in `schema.lock` (M32 Track 10 Hickey lock), rename via `as "wire_name"`. Tier 3 (compact/interop): opt-in trailing `#N`, tombstones `_ #5..=6` / `_ as "old"`, open enums `\| ..`. |
| `@mem(...)` | **Zone A Construction + `gift.toml`** | Zone A `core_m0` is `no_alloc` + 24B `CoreErr` by construction. High-frequency `step_mode = "in_place"` / `max_diffs` live in `gift.toml [design.<Name>]`. |
| `@host(...)` | **Native `extern` Effect / Handler** | `extern "rust" effect PgDriver in IsolatedPool { ... }` or `handle E for T by extern "rust" "sym"` (Zone C only; `E-ZONE-EXTERN-FORBIDDEN` in Zone A/B). Isolation tier lives in `gift.toml [host.extern]` and hashes into `effect_budget_blake3`. |
| `@test` / `@prop` / `@dst` | **Unified 9-Clause `spec`** | `example`, `property`, and `simulate` clauses inside `spec` (alongside `when`, `must`, `forbid`, `conserves`, `eventually`, `unique` + `by smt\|induction\|rank\|dst\|trust`). Stripped in prod builds; guarded by `spec_immutable: true`. |
| `@allow(W-*, reason)` | **`gift.toml [[lints.allow]]`** | Auditable central waiver table with mandatory `reason`, `ticket`, and scope—never scattered inline to silence CI. |
| `@deprecated(since, note)` | **Structured `///` Doc Trivia** | `/// Deprecated(since = "1.2.0"): use transfer_v2` parsed from lossless `TriviaMap` into `GFI1 v2`. |
| `@cfg(target, profile)` | **`gift.toml [target.<t>.modules]`** | Module-level target routing eliminates conditional-compilation `#ifdef` syntax rot inside `.gift` files. |

### 5. Formal / Practical Consequences
- **Quantified Ergonomic Win:** Across the M29 Masterpiece Test and M30 Crown-Jewel Benchmarks (4 real production systems: Sharded Ledger, AI Refund Workflow, TZ Billing + 3-Way Recon + 13m Chaos, and HFT OrderBook), eliminating `@` and adopting the unified intent surface cut code LOC by **38.6% to 69.2%** vs. M28 and reduced `@` count from `16 -> 0` with **100% lossless lowering** onto the M1–M28 verification and runtime engine.
- **Security by Structural Induction:** Because `Display`/`Codec`/`Eq` are derived structurally rather than via opt-in `@derive`, an engineer cannot accidentally forget to omit `Secret<T>` from logging or wire serialization—wrapping a field in `Secret<T>` automatically blocks structural derivation everywhere that type appears.
- **Trade-off (Accepted):** Build-time operational knobs (`step_mode = "in_place"`, lint waivers, target module routing) live in `gift.toml` rather than inline above a declaration. This is strictly beneficial for 10-engineer code review and supply-chain auditing because operational/security waivers are centralized in one diffable manifest.

### 6. Cross-References
- **Related ADRs:** ADR-002 (7 Constructs), ADR-003 (30 Keywords), ADR-004 (Naming & Bare-Field `design`), ADR-011 (`gift fmt` F6/F7).
- **Master Spec Sources:** `01_SUPREME_INTENT_GRAMMAR_M29_M30.md` (§1–§2), `02_PARETO_DECISION_LEDGER_15.md` (D02, D12, D14), `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #4), `APPENDIX_B_GIFT_TOML_LIMITS.toml`.

---

## ADR-002: 7 Irreducible Top-Level Constructs (`use, type, effect, fn, handle, spec, design`) & Deleting `module`

- **Status:** Locked (Milestone 29 Track 2; hardened in M32 Track 10 #4)
- **Milestone Lineage:** M15–M28 (8 top-level constructs including `module`) $\rightarrow$ M29 Track 2 (7 irreducible constructs; `module` deleted) $\rightarrow$ M32 Track 10 (Rich Hickey `schema.lock` decoupling from file path)
- **Primary Diagnostics:** `E-SYN-PUB-USE-EXPORT`, `E-WIRE-SCHEMA-DRIFT`, `E-COH-ORPHAN`
- **Wall-2 TCB Impact:** `+0 LOC`

### 1. Context
Through Milestone 28, Gift's top-level grammar had **8 constructs**: `module`, `use`, `type`, `effect`, `fn`, `handle`, `spec`, and `design`. Because `module` had to appear as an optional line-1 header (`export module billing.ledger` or `export(workspace) module`), M28's LL(1) grammar required an awkward `LeadingItem` left-factoring hack to disambiguate `export module ...` from `export fn ...` / `export type ...`. Furthermore, every file duplicated its own filesystem path in line 1, creating routine merge conflicts and stale module headers during directory refactors.

At the same time, Milestone 29 Track 2 audited whether the top-level basis could be compressed even further—to 6 constructs (dropping `design`) or 5 constructs (dropping `handle` and `design`).

### 2. Considered Options
1. **Option A — 8 Constructs (M28 Status Quo):** Keep `module` as an explicit line-1 declaration alongside `use, type, effect, fn, handle, spec, design`.
2. **Option B — 5 Constructs (`use, type, effect, fn, spec`):** Eliminate `module`, `handle`, and `design`.
3. **Option C — 6 Constructs (`use, type, effect, fn, handle, spec`):** Eliminate `module` and `design`, encoding stateful aggregates as `effect` + `handle` or one-actor-per-file.
4. **Option D — 7 Irreducible Constructs (`use, type, effect, fn, handle, spec, design`) (M29–M32 Lock):** Delete `module` (file path = module path; `src/lib.gift` `export use` defines external package API) and preserve the 7 mathematically orthogonal intent atoms.

### 3. Rejected Alternatives & Exact Failure Modes
- **Option A (8 Constructs with `module`) — Rejected:**
  - *Grammar Hack:* Required a special `LeadingItem` production solely because `export` could precede either `module` (once at line 1) or any other `TopItem` (anywhere).
  - *Boilerplate & Drift:* `src/billing/ledger.gift` declaring `module billing.ledger` violates DRY; moving a file required editing the file's header *and* all import sites.
- **Option B (5 Constructs — dropping `handle` and `design`) — Rejected:**
  - *Loss of Global Coherence & Orphan Rule:* Without top-level `coherent handle` declarations, Gift cannot statically enforce RFC-2451 ordered covered-type orphan checking (`Eq`, `Ord`, `Hash`, `Into<DepErr, MyErr>`, `SchemaLens<V1, V2>`).
  - *Loss of Zone C FFI Boundary:* Eliminates ADR-001's zero-`@` `handle E for T by extern "rust" "..."` seam, forcing `@host` attributes back into the language.
- **Option C (6 Constructs — dropping `design`) — Rejected:**
  - *Coalgebra Overloading & Ceremony Doubling:* `handle` interprets an algebraic `effect` (stateless or host-bound handler), whereas `design` defines a **persisted Zone A coalgebraic state machine** (`core_m0::step` / `step_slice`, `Db` persistence, `states { ... }` typestate, and `spec` conservation targets). Merging `design` into `handle` forces every stateful entity to declare both an `effect` and a `handle` (doubling boilerplate) or forces 1-actor-per-file + `@sharded` attributes, directly contradicting ADR-001.

### 4. Locked Decision
Gift v1.0 freezes **exactly 7 irreducible top-level constructs**, each corresponding to one orthogonal mathematical role:

| # | Construct | Mathematical / Architectural Role |
| :--- | :--- | :--- |
| 1 | `use` | **Composition & Namespace Projection** (imports and `export use` re-exports) |
| 2 | `type` | **Ontology & Data** (records, sum types, nominal refinements `when`, `opaque type`) |
| 3 | `effect` | **Capabilities & Algebraic Signatures** (effect interfaces, bundles `= A + B`, `!CPS`, `extern "rust" effect`) |
| 4 | `fn` | **Stateless Morphisms** (pure Zone A functions and Zone B/C effectful workflows) |
| 5 | `handle` | **Boundaries & Algebras** (top-level interpreters, `coherent handle` typeclass impls, `SchemaLens`, `by extern`) |
| 6 | `design` | **Stateful Coalgebras** (Zone A `core_m0` state machines, typestate `states { ... }`, persistent `in Db` Auto-Slices) |
| 7 | `spec` | **Laws & Executable Verification** (9-clause SMT invariants, conservation, liveness, uniqueness, examples, properties, DST simulations) |

**Exact Frozen Top-Level EBNF (1-Line LL(1), Zero Backtracking):**
```ebnf
SourceFile ::= TopItem* EOF
TopItem    ::= Vis? ( UseDecl
                    | "opaque"? TypeDecl
                    | ( "extern" StrLit )? EffectDecl
                    | FnDecl
                    | "coherent"? HandleDecl
                    | SpecDecl
                    | DesignDecl )
Vis        ::= "export" ( "(" ( "pkg" | "workspace" ) ")" )?
```

**Module & Visibility Rules:**
- **File Path = Module Path:** `src/billing/ledger.gift` is automatically module `billing.ledger`. Intra-package module cycles are permitted; inter-package dependency graphs are strictly acyclic.
- **4-Tier Visibility Lattice (`pub` permanently banned via `E-SYN-PUB-USE-EXPORT`):** `private < export(pkg) < export(workspace) < export`. `src/lib.gift` is the sole external package API surface via `export use ...`.
- **M32 Track 10 Surgical Hardening (Rich Hickey's Module-Move Wire-Hash Fix):** Deleting `module` initially exposed a subtle hazard: if Tier 2 auto-hash wire tags hashed the file-derived `wire_schema_id` (`billing.ledger.Account`), refactoring `account.gift -> ledger/account.gift` would silently brick persisted Postgres `state_cbor` rows! Milestone 32 Track 10 sealed this permanently:
  1. Per-field Tier 2 auto-hash uses **local `wire_name` only**: `BLAKE3("GIFT:FIELD:V2\0" || wire_name)`.
  2. Top-level `wire_schema_id` is pinned in `schema.lock` (or explicitly via `design Account as "AccountV1"`), and `gift check --compat` hard-blocks silent renames/moves with `E-WIRE-SCHEMA-DRIFT`.

### 5. Formal / Practical Consequences
- **1-Line Top-Level Grammar:** Eliminating `module` completely removed M28's `LeadingItem` left-factoring complexity; `FIRST(TopItem)` is trivially LL(1).
- **Refactoring Safety:** Moving internal modules no longer breaks `pub(super)` relative visibility chains (because `export(pkg)` / `export(workspace)` are intent-oriented) and no longer bricks persisted wire bytes (thanks to `schema.lock` + local-name field hashing).
- **Trade-off (Accepted):** A single file cannot declare multiple inline sub-modules (`mod inner { ... }`). Large domains cleanly split into the 3-file slice convention (`types.gift`, `<entity>.gift`, `<entity>_sim.gift`, `handlers.gift`; see ADR-011).

### 6. Cross-References
- **Related ADRs:** ADR-001 (Zero-`@`), ADR-003 (30 Keywords), ADR-009 (Typestate inside `design`), ADR-011 (10-Section File Order & 3-File Slice).
- **Master Spec Sources:** `01_SUPREME_INTENT_GRAMMAR_M29_M30.md` (§1), `02_PARETO_DECISION_LEDGER_15.md` (D01, D11), `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #4), `APPENDIX_A_FROZEN_EBNF.ebnf`.

---

## ADR-003: Exact 30 Global Reserved Words & Contextual Keyword Demotions

- **Status:** Locked (Milestone 32 Track 2 Final Keyword & Operator Minimality Audit)
- **Milestone Lineage:** M28 (8 constructs + `do`/`on_err`/`pub`-banned/`where`-banned) $\rightarrow$ M29 (24 global keywords) $\rightarrow$ M30 (claimed 30, forensically contained 32 after adding `var`, `fail`, `catch`, `while`, `loop`, `break`, `continue`, `is`, `parallel`, `race` and deleting `do`, `on_err`) $\rightarrow$ M32 Track 2 (forensic correction to **exact 30**: deleted `loop`, demoted `decide` to contextual)
- **Primary Diagnostics:** `E-SYN-PUB-USE-EXPORT`, `E-SYN-LET-MUT`, `E-SYN-NO-AT-ATTRS`
- **Wall-2 TCB Impact:** `+0 LOC`

### 1. Context
Every global reserved word in a programming language imposes a permanent tax on the entire ecosystem: it forbids variable, field, function, and module names across every business domain (`type`, `match`, `in`, `loop`, `decide`, `state`, `from`, `by`, `where`). Conversely, making a genuinely structural token contextual can break LL(1) parsing, collide with newline-aware virtual semicolons, or produce catastrophic error-recovery cascades.

During the Milestone 32 Track 2 forensic audit, we discovered an arithmetic discrepancy in Milestone 30's keyword ledger: M30 had started from M29's 24 keywords, deleted 2 (`do`, `on_err`), and added 10 (`var`, `fail`, `catch`, `while`, `loop`, `break`, `continue`, `is`, `parallel`, `race`), yielding **32 tokens** while still citing "30". Milestone 32 performed a ruthless token-by-token LL(1) and semantic irreducibility audit to lock the **true irreducible global reserved word budget at exactly 30**.

### 2. Considered Options
1. **Option A — Keep All 32 M30 Tokens Globally Reserved:** Accept `loop` and `decide` as global keywords.
2. **Option B — Aggressive Contextualization (<25 Global Keywords):** Also demote `parallel`, `race`, `while`, or `when` to contextual keywords.
3. **Option C — Exact 30 Global Reserved Words (28 Syntax + 2 Bool Literals) + Strict Contextual Set (M32 Lock):** Delete `loop` (unified into `while true`), demote `decide` (alongside `const`, `states`, `from`, `by`, `opaque`, `coherent`, `extern`, etc.) to strictly contextual, and retain `parallel`, `race`, `while`, `for`, `when`, `with`, `fail`, `catch`, `is` as global reserved words.

### 3. Rejected Alternatives & Exact Failure Modes
- **Keeping `loop` (Deleted in M32) — Rejected:**
  - *Zone A Redundancy:* Unbounded loops are banned in Zone A (`core_m0` requires total `BoundedFold`). Spending a global reserved word on a Zone B/C-only shorthand for `while true { ... }` is unjustifiable.
  - *CFG Equivalence:* In `gift-ir` CFG lowering, `while true { ... }` trivially prunes the false-exit edge, assigning the exact same `Never` type (or unified `T` from `break val`) as `loop { ... }`, while freeing `loop` as a normal identifier (`let loop = ...`).
- **Keeping `decide` Globally Reserved (Demoted in M32) — Rejected:**
  - *Production Identifier Collision:* `decide` is a common business-domain verb (`fn decide(claim: Claim) -> Ruling`, `let decide = ...`), yet Gift's `decide "description"` decision hole is strictly a dev-time placeholder banned in `--release` builds.
  - *100% Disjoint Contextual Recognition:* Because Gift has neither juxtaposition function calls (`f "x"` is invalid; calls require `f("x")`) nor prefixed string literals (`f"..."` is banned), `Ident("decide") StrLit` in expression position and `Ident("decide")` at top-level item start are 100% LL(1)-disjoint from all valid Gift syntax.
- **Demoting `parallel` or `race` to Contextual — Rejected:**
  - *Virtual-Semicolon & LL(1) Failure Counterexample:* Consider:
    ```gift
    parallel(limit: 4)
    for item in items { process(item)? }
    ```
    If `parallel` were contextual, `parallel(limit: 4)` parses as an ordinary function call followed by a virtual semicolon before `for`, silently misparsing a bounded parallel loop into a call + sequential `for`! Retaining `parallel` and `race` as global keywords guarantees unambiguous structured concurrency (`!CPS` barrier, linear resource splitting, deterministic DST poll order).
- **Unifying `while` into `for` (Go-style `for cond { ... }`) — Rejected:**
  - *LL(1) Pat vs. Expr Collision:* `for Pat in Expr { ... }` begins with an arbitrary pattern (`for (k, v) in map` or `for { id, amt } in orders`), whereas `while Expr { ... }` begins with an arbitrary boolean expression. Merging them breaks LL(1) before `in` and blurs the critical Zone A distinction between terminating `for` (`BoundedFold`) and Zone B/C unbounded `while`.
- **Deleted Historical Keywords (`do`, `pub`, `mut`, `where`, `on_err`, `async`, `await`, `module`) — Rejected:**
  - `do`: Eliminated in M30 Track 4 once record literals became strictly nominal `Path { ... }` (ADR-007).
  - `pub`: Replaced in M28 by intent-oriented `export` / `export(pkg)` / `export(workspace)` (`E-SYN-PUB-USE-EXPORT`).
  - `mut`: Replaced in M30 by 3-char `var` (`E-SYN-LET-MUT` auto-fixes `let mut x` $\rightarrow$ `var x`; ADR-008).
  - `where`: Purged globally in M28; type bounds are inline `<T: B1 + B2>` and all predicates/guards/refinements unify under `when`.
  - `on_err`: Replaced in M30 by unified `catch` (ADR-006).
  - `async`/`await`: Eliminated by design via zero-coloring algebraic effects compiling identically to `PersistedCps<S>`, Tokio, Embassy, and Tier-2 DST.

### 4. Locked Decision
Gift v1.0 freezes **EXACTLY 30 global reserved words** (`28` syntax keywords + `2` boolean literal keywords):

| Category | Count | Exact Reserved Words |
| :--- | :---: | :--- |
| **Top-Level Constructs** | 7 | `use`, `type`, `effect`, `fn`, `handle`, `spec`, `design` |
| **Visibility & Alias** | 2 | `export`, `as` |
| **Bindings & Mutability** | 2 | `let`, `var` |
| **Control Flow** | 9 | `if`, `else`, `match`, `in`, `for`, `while`, `break`, `continue`, `return` |
| **Effects, Guards, Errors & Narrowing** | 5 | `with`, `when`, `fail`, `catch`, `is` |
| **Structured Concurrency** | 2 | `parallel`, `race` |
| **Receiver & Boolean Literals** | 3 | `self`, `true`, `false` |
| **TOTAL** | **30** | **Zero additions permitted in v1.x** |

**Strictly Contextual Keywords (Never Globally Reserved — 100% Free as Variable/Field/Fn Identifiers):**
- **Top-Level / Item Modifiers:** `pkg`, `workspace` (inside `export(...)`), `opaque` (before `type`), `coherent` (before `handle`), `extern` (before `effect` or after `by` in `handle`), `const` (`const fn`, `const let`, `const if`, `const for` at P3.75), `decide` (`decide "..."` hole).
- **`design` Members & Clauses:** `states`, `from`, `init`, `on` (note: `state` is NOT even a block keyword anymore after M32 Track 1 banned `state { ... }`—it is an ordinary field identifier!).
- **Workflow / Recovery Clauses:** `timeout` (inside `race`), `compensate` (after `let Pat = Expr`).
- **`spec` Clauses & Quantifiers:** `by`, `must`, `forbid`, `conserves`, `eventually`, `unique`, `within`, `residual`, `example`, `property`, `simulate`, `expect`, `cases`, `forall`, `exists`, `sum`, `old`.

**Permanently Banned Operators & Sigils:**
`@`, `?.`, `::`, `~`, `$`, `?:`, `++`, `--`, `+%`, `+|`, `+?=`, and `|pat| expr` closures.

### 5. Formal / Practical Consequences
- **Minimal Cognitive & LLM Footprint:** 30 global keywords is smaller than Rust (38+ strict/reserved), TypeScript/JS (45+), Java (53+), and C++ (90+), while retaining every structural boundary needed for 100% LL(1) parsing and zero-ambiguity panic recovery.
- **Zero Domain-Name Friction:** Business identifiers like `state`, `from`, `const`, `decide`, `loop`, `by`, `on`, `timeout`, `unique`, and `sum` never require raw-identifier escaping (no Rust `r#type`/`r#match` ugliness).
- **Clean 19-Tier Operator Precedence:** Banning `?.`, `::`, `?:`, `+%`, `+?=`, and `|pat|` guarantees zero lexer or Pratt precedence clashes across all surviving operators (`->`, `=>`, `==>`, `<==>`, `|>`, `??`, `+?`/`-?`/`*?`/`/?`/`%?`, `!`, `?`, `#`, `..`, `..=`).

### 6. Cross-References
- **Related ADRs:** ADR-001 (Zero-`@`), ADR-002 (7 Constructs), ADR-004 (`state` freed), ADR-006 (`fail`/`catch`), ADR-007 (`do` deleted), ADR-008 (`var` & `+?`), ADR-009 (`states`/`from`).
- **Master Spec Sources:** `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 2), `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` (§2, §4), `APPENDIX_A_FROZEN_EBNF.ebnf`.

---

## ADR-004: Lexer-Enforced `UpperIdent` vs `LowerIdent` Naming Constitution & Built-in Uniformity

- **Status:** Locked (Milestone 32 Track 1; reinforced in M32 Track 10 #3)
- **Milestone Lineage:** M22 Track 10 (initial lexical stratification) $\rightarrow$ M24 Track 2 (time clock separation) $\rightarrow$ M28 Track 5 (`10.50d` decimals & `BoundedStr<N>`) $\rightarrow$ M30 Track 1 (`UpperIdent` load-bearing for zero-turbofish) $\rightarrow$ M32 Track 1 (absolute constitution: `UInt`, `Str<N>`, `WallTime`, `MonoTime`, contextual `10.50`, banning `nil`/`u64`/`bool`/`Instant`/`KB` and `state {}` in `design`)
- **Primary Diagnostics:** `E-LEX-UPPER-TYPE`, `E-TYP-CANONICAL-NAME`, `E-LEX-NO-NIL`, `E-TYP-AMBIGUOUS-INSTANT`, `E-LEX-NO-TYPE-SUFFIX`, `E-LEX-CIVIL-DURATION`, `E-LEX-AMBIGUOUS-BYTESIZE`, `E-SYN-DESIGN-NO-STATE-BLOCK`
- **Wall-2 TCB Impact:** `+0 LOC`

### 1. Context
Historical systems languages inherit decades of inconsistent naming: Rust mixes lowercase primitives (`u64`, `bool`, `usize`, `str`) with PascalCase standard types (`String`, `Option`, `Vec`); Go uses `nil` alongside zero values; Java/TS mix `int`/`Integer` or `number`/`BigInt`; and early Gift milestones (M15–M30) had accumulated subtle drifts (`BoundedStr<N>` alongside `Text`, `Instant` vs. `LogicalUtc` vs. `WallTime`, `10.50d` literal suffixes, and `design` bodies allowing both `state { ... }` blocks and bare fields).

Moreover, Gift's zero-turbofish `<T>` parser (ADR-005) depends structurally on being able to distinguish type identifiers from value identifiers **at the lexer/CST layer without consulting a symbol table**. Any lowercase built-in type (`u64`, `bool`, `usize`) would immediately shatter that invariant.

### 2. Considered Options
1. **Option A — Rust/C-Style Mixed Casing + Optional `state {}` Block:** Allow `u64`, `bool`, `usize`, `BoundedStr<N>`, `Instant`, `10.50d`, `KB`, and both `state { ... }` and bare fields inside `design`.
2. **Option B — Lint-Only Convention (Non-Enforced):** Warn on lowercase types (`W-STY-UPPER-TYPE`) but accept them in the parser.
3. **Option C — Lexer-Enforced Naming Constitution & Built-in Uniformity (M32 Track 1 Lock):** Enforce `UpperIdent` vs. `LowerIdent` as a **hard lexical partition**, standardize every built-in name and unit suffix with zero arity overloading, ban `nil`/`null` and type suffixes on literals, and lock bare fields as the sole `design` layout.

### 3. Rejected Alternatives & Exact Failure Modes
- **Lowercase Primitive Types (`u64`, `bool`, `usize`, `i32`) — Rejected (`E-LEX-UPPER-TYPE`):**
  - *Zero-Turbofish Parser Failure Counterexample:* In `f<u64>(x)` vs. `a < b`, if lowercase identifiers could be types, the parser could no longer reject `a < b && c > d` in $O(1)$ at token `b` via `UpperIdent` stratification (ADR-005).
- **Lint-Only Enforcement — Rejected:**
  - *CST Instability:* If the parser must accept lowercase types, `gift-syntax` loses the `UpperIdent` guarantee entirely, breaking standalone CST formatting and widening the ambiguous-comparison attack surface.
- **`nil` / `null` / `undefined` — Rejected (`E-LEX-NO-NIL`):**
  - *Billion-Dollar Mistake & Sum Uniformity:* Gift represents absence exclusively via `Option<T>` (`T?`) with `Some(v)` / `None` (no implicit `T -> T?` coercion). Banning `nil`/`null` eliminates a second nullability vocabulary and gives instant `MachineApplicable` fixes for Go/TS/Python migrants.
- **`Instant` / `Timestamp` / `DateTime` — Rejected (`E-TYP-AMBIGUOUS-INSTANT`):**
  - *Distributed Systems Bug Counterexample (M24 Track 2):* Conflating wall-clock UTC time (subject to NTP backward jumps, serializable across restarts) with monotonic clock ticks (immune to NTP jumps, meaningless after reboot) is a classic source of production lease-expiry and timeout corruption. Splitting into `WallTime` (serializable UTC ns) and `MonoTime` (non-serializable monotonic ns, backed by `CLOCK_BOOTTIME`) makes clock confusion a compile-time type error.
- **Civil Time Suffixes (`1d`, `1w`, `1mo`, `1y`) on `Duration` — Rejected (`E-LEX-CIVIL-DURATION`):**
  - *DST & Leap-Year Bug Counterexample:* A civil "day" across a DST transition is 23h or 25h; a "month" is 28–31 days. Allowing `1d` as a fixed `Duration` silently corrupts billing and cron schedules (`std.cron`). Use `24h` for exact physical spans or `date.add_days(1)` / `CalendarSpan` for civil calendar arithmetic.
- **Decimal Byte Suffixes (`KB`, `MB`, `GB`) — Rejected (`E-LEX-AMBIGUOUS-BYTESIZE`):**
  - *1000 vs. 1024 Ambiguity:* Only unambiguous IEC binary suffixes `B`, `KiB`, `MiB`, `GiB`, `TiB` are permitted.
- **Literal Type Suffixes (`42u64`, `10_usize`, `10.50d`) — Rejected (`E-LEX-NO-TYPE-SUFFIX`):**
  - *Visual Noise & Redundancy:* Bidirectional typing already infers `Decimal<S>` or `F64` from context (`let price: Decimal<2> = 10.50`), with exact scale checking; explicit conversions use constructor calls (`U64(42)`).
- **`state { ... }` Block Inside `design` — Rejected (`E-SYN-DESIGN-NO-STATE-BLOCK`):**
  - *Keyword Collision & Wasted Indentation:* Wrapping fields in `state { ... }` wasted 2 lines and 1 indent level on every `design` and stole the identifier `state` just when M32 Track 3 (ADR-009) needed `state = .Shipped { ... }` for typestate transitions!

### 4. Locked Decision
1. **Absolute Lexical Namespace Partition (Zero Exceptions):**
   - `UpperIdent` (`[A-Z][A-Za-z0-9]*`, strict PascalCase, **no underscores**): 100% of Types (primitives, built-ins, user types, type/const parameters), Effects (`Db`, `Clock`, `Yield<T>`), Designs (`Account`, `Order`), and Sum Constructors/Variants (`Some`, `None`, `.Paid`).
   - `LowerIdent` (`[a-z_][a-z0-9_]*`, `snake_case`): 100% of values, `let`/`var` bindings, parameters, fields, functions, `on` transitions, and module paths.
2. **Canonical Built-In Type Registry (Fixed Arity, Zero Overloading):**
   - **Unit & Bottom:** `Unit` (value `()`), `Never` (bottom type; `!` is solely the error-channel operator).
   - **Primitives:** `Bool`, `Char`, `I8..I128`, `Int`, `U8..U128`, `UInt` (replaces `usize`/`uint`), `F32`, `F64`, `Decimal<S>`, `Wrap<U>`, `Sat<U>`.
   - **Text & Bytes:** `Text` (heap UTF-8), `Str<N>` (replaces `BoundedStr<N>`, inline UTF-8 `<= N`), `Bytes`, `BoundedBytes<N>`, `[U8; N]`.
   - **Time (`std.time`):** `WallTime` (replaces `Instant`), `MonoTime`, `Duration`, `Date`, `TimeZone`, `ZonedTime`.
   - **Optionals, Results & Collections:** `Option<T>` (`T?`), `Result<T, E>`, `Vec<T>` / `BoundedVec<T, N>` / `[T; N]` / `Slice<T>`, `Map<K, V>` / `BoundedMap<K, V, N>`, `Set<T>` / `BoundedSet<T, N>`, `Deque<T>`, `Stream<T>`.
   - **Security & Finance:** `Secret<T>`, `Pii<T, S, P>`, `SealedPii<T, S, P>`, `Untrusted<T>`, `Verified<T>`, `StaleView<T, M>`, `Money<C: Currency>`.
3. **Canonical Literals & Units:**
   - Contextual decimals (`12_500.75`, scale-checked); SI time suffixes `ns/us/ms/s/m/h` only; IEC byte suffixes `B/KiB/MiB/GiB/TiB` only.
4. **Canonical `design` Layout (Bare Fields Only):**
   - Bare fields directly inside `design Name(...) { ... }` (identical to `type` record syntax), with canonical order: (1) bare fields & `#N` tombstones $\rightarrow$ (2) `states` $\rightarrow$ (3) `init` $\rightarrow$ (4) read-only `fn` helpers $\rightarrow$ (5) `on` transitions $\rightarrow$ (6) inline `spec`.
   - `state { ... }` triggers `E-SYN-DESIGN-NO-STATE-BLOCK` with a `MachineApplicable` fix unwrapping the braces.
5. **Uniform Stdlib Naming:**
   - Singular `UpperIdent` effects (`Db`, `Http`, `Clock`); `<Impl><Effect>` handlers (`PgDb`, `MemDb`, `SimClock`); `<Domain>Err` errors (`DbErr`, `OverflowErr`, never `Error`); uniform methods (`.len() -> UInt`, `.is_empty() -> Bool`, `.get(k) -> V?`, `.push(x)` without `try_` prefix).

### 5. Formal / Practical Consequences
- **Structural Foundation for ADR-005 & ADR-009:** `UpperIdent` stratification is the load-bearing invariant that makes zero-turbofish `<T>` $O(N)$ without symbol-table feedback, and banning `state { ... }` frees `state` cleanly for typestate transitions (`state = .Shipped { ... }`).
- **Zero Migration Friction:** Every banned alias (`u64`, `bool`, `usize`, `BoundedStr`, `nil`, `Instant`, `10.50d`, `1d`, `KB`, `state {}`) carries a dedicated diagnostic code with a single-span `MachineApplicable` auto-fix in `gift check --json` and `gift lsp`.

### 6. Cross-References
- **Related ADRs:** ADR-003 (30 Keywords), ADR-005 (Zero-Turbofish `UpperIdent` Stratification), ADR-006 (`T?`/`None`), ADR-009 (Typestate `state = .Target`), ADR-011 (`gift fmt`).
- **Master Spec Sources:** `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 1), `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` (§2), `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (HC-02).

---

## ADR-005: `<T>` Zero-Turbofish with Extended $O(N)$ `FOLLOW_TYPE_ARGS` vs `.<T>` vs `::<T>`

- **Status:** Locked (Milestone 30 Track 1; extended by Chris Lattner's M32 Track 10 #3 surgical lock)
- **Milestone Lineage:** M21 Track 4 & Track 7 (locked `.<T>` dot-turbofish for strict LL(1)) $\rightarrow$ M28 Track 1 (kept `.<T>`, banned `::<T>`) $\rightarrow$ M30 Track 1 (eliminated `.<T>` in favor of direct `<T>` via 1-bit `failed_lt` + `FOLLOW_TYPE_ARGS`) $\rightarrow$ M32 Track 10 #3 (extended `FOLLOW_TYPE_ARGS` with binary/postfix operators fixing `size_of<Header> + 16`)
- **Primary Diagnostics:** `E-SYN-NO-TURBOFISH` (`MachineApplicable` auto-fix stripping `.<` and `::<`), `E-SYN-AMBIGUOUS-LT`
- **Wall-2 TCB Impact:** `+0 LOC`

### 1. Context
Explicit type application in expression position (`Json.decode<Order>(raw)?`, `size_of<Header> + 16`, `Order.load<Paid>(id)?`) is notoriously tricky in angle-bracket languages because `<` is also the less-than binary operator.

During Milestone 21 (Track 7), Gift initially solved this with Rust-inspired dot-turbofish `.<T>` (`Json.decode.<Order>(raw)?`) to preserve strict 1-token LL(1) parsing. However, Milestone 28–30 AI `pass@1` and human-readability audits revealed that `.<T>` was the single largest source of syntax errors for both engineers and LLMs—neither Rust developers (`::<T>`) nor TypeScript/Swift/C#/Java/Kotlin developers (`<T>`) naturally write `.<T>`.

### 2. Considered Options
1. **Option A — Rust Turbofish `::<T>`:** Use `Json.decode::<Order>(raw)?`.
2. **Option B — M21–M29 Dot-Turbofish `.<T>`:** Use `Json.decode.<Order>(raw)?` (strict LL(1) after `Dot`).
3. **Option C — Square-Bracket Generics `[T]` (Go / Scala / Python style):** Use `List[T]` and `Json.decode[Order](raw)?`.
4. **Option D — `<T>` Zero-Turbofish with 1-Bit `failed_lt` Memoization & Extended $O(N)$ `FOLLOW_TYPE_ARGS` (M30–M32 Lock):** Use `List<T>` and direct `Json.decode<Order>(raw)?` with single-`Gt` lexer fusion and type-independent $O(N)$ bounded speculative lookahead.

### 3. Rejected Alternatives & Exact Failure Modes
- **Option A (`::<T>`) — Rejected (`E-SYN-NO-TURBOFISH`):**
  - *Redundant Path Separator:* Gift uses `.` universally for module, type, and member paths (banning `::` globally; ADR-003). Introducing `::` solely for turbofish creates a 1-use sigil universally disliked as visual noise.
- **Option B (`<T>` in types + `.<T>` in expressions) — Rejected (`E-SYN-NO-TURBOFISH`):**
  - *Split-Brain Tax & LLM `pass@1` Penalty:* Forces authors to write `Order<Paid>` in types but `Order.<Paid>.load(id)` in expressions. LLMs trained on billions of lines of TypeScript/Java/C#/Swift/Rust almost never emit `.<T>` on the first try.
- **Option C (`[T]` Square-Bracket Generics) — Rejected:**
  - *Irreducible Syntactic Ambiguity Counterexample:* In a language with first-class functions and `xs[i]` indexing, the expression:
    ```gift
    handlers[X](req)
    ```
    is **syntactically indistinguishable** from calling a generic function `f[X](req)` without consulting the type checker! Even with `UpperIdent` stratification, `map[Status.Paid](req)` or `table[MAX](x)` collides identically. This shatters Gift's requirement for a **100% type-independent standalone CST** (needed by `gift fmt`, `gift-lsp` syntax highlighting, and Salsa early-cutoff). It also destroys 1-to-1 delimiter orthogonality (`[]` overloaded across list literals, indexing, slicing, arrays `[T; N]`, and generics).
- **M30 Track 1 Original `FOLLOW_TYPE_ARGS` (Before M32 Track 10 #3) — Superseded Bug:**
  - *Chris Lattner's Counterexample:* M30 Track 1's initial `FOLLOW_TYPE_ARGS = { '(', '.', '{', ')', ',', ';', ']', '}', '|>' }` omitted binary and postfix operators! As a result:
    ```gift
    let bytes = size_of<Header> + 16
    let ok = align_of<Account> == 8
    ```
    failed to commit as `TypeApp` because `+` and `==` were not in `FOLLOW_TYPE_ARGS`, causing the parser to misparse `size_of < Header` as a comparison!

### 4. Locked Decision
Gift v1.0 locks **angle-bracket generics `<T>` with direct zero-turbofish expression application `f<T>(x)`**, achieving **1-to-1 delimiter orthogonality** (`<...>` = types/const-generics, `[...]` = lists/arrays/indexing/slicing, `(...)` = calls/tuples, `{...}` = blocks/records) via five cooperating mechanical rules:

1. **`UpperIdent` Lexical Stratification (ADR-004):** Every `TypeIdent` starts with `[A-Z]` and every local/value identifier starts with `[a-z_]`. Thus `a < b && c > d` and `foo(a < b, c > (d + 1))` reject `TypeApp` in **$O(1)$ at the very first token `b`** without scanning ahead.
2. **Non-Chaining Relational Operators:** `<` and `>` are strictly non-associative (`a < b > c` is a syntax error), making every 1-type-argument expression (`f<T>(x)`, `Decimal<2>.zero()`, `size_of<Header> + 16`) 100% syntactically unambiguous.
3. **Atomic Single-`Gt` Lexer + Binary Operator Fusion:** The lexer **never** emits `>>`, `>=`, or `>>=`; it emits atomic `Gt` (`>`). `parse_type_arg_list` consumes one `Gt` per nesting level (`Map<K, Vec<Option<V>>>`, `let x: Vec<Int>=[1]`), while `parse_binary_op` fuses adjacent zero-trivia `Gt+Gt -> Shr`, `Gt+Eq -> Ge`, and `Gt+Gt+Eq -> ShrEq`.
4. **Bounded Speculative Lookahead + Extended `FOLLOW_TYPE_ARGS` (M32 Track 10 #3 Lock):**
   Triggered **only** when `lhs` is a path/field/ident followed by `<`. The parser speculatively parses `< TypeArgList >` and commits to `Expr::TypeApp` **iff** the immediately following token is in:
   ```text
   FOLLOW_TYPE_ARGS = {
     '(', '.', '{', ')', ',', ';', ']', '}', '|>',
     '+', '-', '*', '/', '%', '+?', '-?', '*?', '/?', '%?',
     '==', '!=', '&&', '||', '??', '?', 'as', 'is', '==>'
   }
   ```
   (`{` is excluded inside `allow_record_lit = false` heads like `if`/`when`). Because `<` and `>` never chain and `TypeIdent` is `[A-Z]`-stratified, extending `FOLLOW_TYPE_ARGS` with binary/postfix continuations preserves exact determinism while fixing `size_of<Header> + 16`, `align_of<Account> == 8`, and `default_val<Order>?`.
5. **Guaranteed $O(N)$ Linear-Time Parse (`failed_lt` Bitset):**
   The parser maintains a 1-bit per-token `failed_lt` memoization bitset. If speculative `< TypeArgList >` fails at token index `i`, bit `i` is set so `<` at `i` is never speculatively re-parsed (eliminating C++/TypeScript exponential backtracking DoS on pathological `a < B < C < D ...` inputs).
6. **1-in-a-Million Corner Case (`foo(x < MAX, MIN > (y + 1))`):** Deterministically parses as `TypeApp` in `gift-syntax` (preserving standalone CST & `gift fmt`); if `x` is non-generic, `gift-check` emits a `MachineApplicable` diagnostic suggesting `(x < MAX), (MIN > (y + 1))`.

### 5. Formal / Practical Consequences
- **>95% LLM `pass@1` & Zero Turbofish Friction:** Developers and AI agents write `Json.decode<Order>(raw)?`, `Order.load<Paid>(id)?`, and `size_of<Header> + 16` naturally on the first try.
- **Standalone $O(N)$ CST Preserved:** `gift-syntax` requires zero symbol-table or type-checker feedback, keeping `gift fmt` and `gift-lsp` syntax trees fast, incremental, and immune to adversarial nesting attacks.
- **Auto-Migration:** Legacy `.<T>` and Rust `::<T>` emit `E-SYN-NO-TURBOFISH` with a single-span `MachineApplicable` fix stripping the prefix.

### 6. Cross-References
- **Related ADRs:** ADR-004 (`UpperIdent` Stratification), ADR-009 (`Order.load<Paid>(id)?`).
- **Master Spec Sources:** `01_SUPREME_INTENT_GRAMMAR_M29_M30.md` (§3.1), `02_PARETO_DECISION_LEDGER_15.md` (D06), `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #3), `APPENDIX_A_FROZEN_EBNF.ebnf` (Delta #5).

---

## ADR-006: `-> T ! E` + `fail`/`catch` + `T?`/`??` (Banning `?.`) + `| ..SubErr` Lifting

- **Status:** Locked (Milestone 29 Track 6 + Milestone 30 Track 2 + Philip Wadler's M32 Track 10 #1 Lock)
- **Milestone Lineage:** M21–M28 (`Result<T, E>` + `?` + `on_err |pat|` $\rightarrow$ `on_err Pat =>`) $\rightarrow$ M29 Track 6 (`| ..SubErr` sum inclusion + unique-wrapper `?` lifting) $\rightarrow$ M30 Track 2 (`-> T ! E`, `fail`, `catch`, `T?`, `??`, banning `?.`) $\rightarrow$ M32 Track 10 #1 (formalizing `! E` as 0-shot `Fail<E>` row-effect + affine `Cont` cancel finalizer + implicit HOF row/error polymorphism)
- **Primary Diagnostics:** `E-TYP-UNHANDLED-FAIL`, `E-TYP-AMBIGUOUS-ERR-INCLUDE`, `E-TYP-AMBIGUOUS-ERR-LIFT`, `E-ZON-NON-CORE-ERR-INCLUDE`, `E-SYN-NO-OPT-CHAIN`
- **Wall-2 TCB Impact:** `+0 LOC` (lowers to direct-style `Result<T, E>` / 24B `CoreErr` in `M0-ANF`)

### 1. Context
Production backend systems are dominated by error handling, optional lookups, transaction rollbacks, and Saga compensations. Early Gift milestones (M21–M28) used Rust's `Result<T, E>` return types with `Ok(...)`/`Err(...)` wrapping and `on_err` clauses, which suffered from three compounding defects:
1. **`Ok(...)` Ceremony & `try`-Block Coherence Bugs:** Every fallible function ended in `Ok(val)`, and returning a first-class `Result<U, E1>` from a fallible function (`Result<Result<U, E1>, E2>`) created Rust's infamous `Ok`-wrapping ambiguity.
2. **Error Conversion Boilerplate:** Converting `LedgerErr` into `TransferErr` required manual `handle From` / `@derive(From)` glue or verbose `.map_err(...)` chains.
3. **Optional-to-Error Friction vs. `?.` Ambiguity:** Turning `Option<T>` into a typed failure required `.ok_or(Err)?`, while requests to add TypeScript/Swift `?.` optional chaining threatened a catastrophic syntactic and semantic collision with postfix `?` error propagation.

Additionally, in Milestone 32 Track 10, Philip Wadler identified a deep type-theoretic risk in separating `! E` from `with R`: without unifying them in the core calculus $\lambda_{\text{Gift}}$, higher-order functions like `map` would suffer a double-polymorphism tax (`<E, ..e>`), and a handler executing `fail e` before calling `resume` could leak a 1-shot linear continuation `Cont` without unwinding inner `ScopeLease`/`CompensateFrame`s.

### 2. Considered Options
1. **Option A — Rust-Style `Result<T, E>` + `Ok`/`Err` + `on_err` (M21–M28):** Keep errors as ordinary return values.
2. **Option B — Unchecked Exceptions (`try`/`throw`, Java/Python/TS style) or Implicit Auto-Propagation (Zig/Swift implicit `try`):** Hide propagation sites from the call syntax.
3. **Option C — Native `-> T ! E` + `fail`/`catch` + Explicit `?` + `T?`/`??` + `?.` Optional Chaining:** Add `?.` alongside `?`.
4. **Option D — Native `-> T ! E` + `fail`/`catch` + Explicit `?` + `T?`/`??` (Banning `?.`) + `| ..SubErr` & Unique-Wrapper Lifting (M30–M32 Lock):** Separate the exit channel `! E` in surface syntax, unify it as 0-shot `Fail<E>` in core $\lambda_{\text{Gift}}$, keep `?` explicit, add `T?`/`??`, and permanently ban `?.`.

### 3. Rejected Alternatives & Exact Failure Modes
- **Option A (`Result<T, E>` + `Ok(...)` everywhere) — Rejected:**
  - *Visual Noise & Coherence Bug:* Forces `Ok(receipt)` on every happy path and conflates data-level `Result<Row, ParseErr>` inside a `Vec` with control-flow failure.
- **Option B (Unchecked Exceptions / Implicit Auto-Propagation) — Rejected:**
  - *Violates the Single-Glyph Exit Invariant (Critical Financial/Saga Safety Failure):* In Gift, an early error exit inside `with Db.tx(cap) { ... }` triggers `tx.rollback()`, and inside `PersistedCps<S>` unwinds LIFO `compensate` Sagas. If a call could silently abort without a visible `?` or `fail`, a reviewer auditing a 50-line payment workflow could not tell which lines can roll back a transaction!
  - *Zone A Determinism & Zero-Unwind Violation:* Unchecked exceptions require stack-unwinding tables (`.eh_frame`), violating `#![no_std]` zero-alloc `core_m0` determinism and Wall-2 static analyzability.
- **Option C (`?.` Optional Chaining) — Rejected (`E-SYN-NO-OPT-CHAIN`):**
  - *Hard Lexical & Semantic Collision Counterexample:* Consider the extremely common Zone B/C line:
    ```gift
    let bal = Db.load(id)?.balance
    ```
    In Gift, `Db.load(id)` returns `Account ! DbErr`, so `?.` is **postfix `?` (propagate `DbErr`) followed by `.balance` (field access)**! If `?.` were lexed as a single optional-chaining token, `Db.load(id)?.balance` would either become a syntax error or silently change meaning—and for `fn find(id) -> User? ! DbErr`, `find(id)?.name` is **irreducibly ambiguous** between propagating `DbErr` vs. short-circuiting `None`! Banning `?.` completely eliminates both collisions.

### 4. Locked Decision
1. **Native Typed Throw Channel (`-> T ! E`) & Core $\lambda_{\text{Gift}}$ Unification (M30 Track 2 + M32 Track 10 #1):**
   - Surface syntax: `fn f(...) with Eff -> T ! E`. Happy path returns `T` directly (zero `Ok(...)`). Failure uses diverging `fail e` (type `Never`). Infallible functions have `E = Never` (`fn(A) -> B` $\equiv$ `fn(A) -> B ! Never`).
   - **Wadler Core Calculus Lock:** In core $\lambda_{\text{Gift}}$, `! E` desugars to a distinguished 0-shot (`!Resume`, non-resumable, zero-alloc) row-effect `Fail<E>` inside the unified effect row:
     $$A \to B \;!\; E \;\text{with}\; R \;\equiv\; A \to B \;\text{with}\; [\text{Fail}\langle E \rangle \mid R]$$
   - **Affine `Cont` with Mandatory Cancel Finalizer:** If a handler executes `fail e` instead of calling `resume`, `Abort(Cont)` unwinds inner `ScopeLease` and `CompensateFrame`s in strict LIFO order before `fail e` propagates.
   - **Implicit HOF Row & Error Polymorphism:** Higher-order functions (`map`, `filter`, `fold`) default `E = Never, ..e = {}` via `@inline_anf` row-and-error polymorphism, unifying `map` and `try_map` into a single combinator with zero `<E, ..e>` noise.
2. **Explicit Postfix `?` & Unified `catch` (Retiring `on_err`):**
   - Every fallible call (`E != Never`) must be discharged by `?`, `catch`, or `Result.capture(() => ...)` (`E-TYP-UNHANDLED-FAIL`), preserving the **Single-Glyph Exit Invariant**.
   - `expr catch Pat => expr` (single arm) and `expr catch { Pat => expr, ... }` (multi-arm) replace `on_err` cleanly.
   - First-class `Result<T, E>` remains in `std.core` for data storage (`Vec<Result<Row, ParseErr>>`); `?` and `catch` work uniformly on both `! E` calls and `Result<T, E>` values.
3. **Optional Sugar (`T?` + `??`, Banning `?.`):**
   - `T?` is surface sugar for `Option<T>` (`TypeRef ::= PrimaryType "?"?`; `T??` is banned to prevent accidental double-wrapping). Composes cleanly with `! E`: `-> User? ! DbErr`.
   - `a ?? b` is right-associative short-circuiting coalescing (precedence below `||`; RHS allows `fail`/`return`), turning `accounts.get(id) ?? fail .NotFound` into idiomatic 1-line code. `a???b` emits a targeted `E-SYN` fix to `a? ?? b`.
   - `?.` is permanently banned; use `T?`, `??`, `let Some(x) = opt else { ... }`, or `opt.map(x => x.field)`.
4. **Zero-Boilerplate Error Lifting (`| ..SubErr` & Unique-Wrapper `?`):**
   - **Sum-Type Inclusion:** `type TransferErr = | ..LedgerErr | Auth(AuthErr) | Db(DbErr)` registers canonical transitive widening `LedgerErr <: TransferErr` (100% LL(1)), preserves 24B `CoreErr` in Zone A (`E-ZON-NON-CORE-ERR-INCLUDE` if including a heap error in Zone A), and rejects ambiguous diamonds (`E-TYP-AMBIGUOUS-ERR-INCLUDE`).
   - **Unique-Wrapper `?` Lifting:** If `E_out` has a unique single-payload variant `V(E_in)`, `?` lifts `E_in -> E_out.V(e)` automatically with zero `handle From` glue; multi-variant ambiguity emits `E-TYP-AMBIGUOUS-ERR-LIFT` suggesting `catch e => fail .Variant(e)`.

### 5. Formal / Practical Consequences
- **Zero `Ok(...)` Noise + Zero `From` Glue:** Business logic reads straight top-to-bottom while remaining 100% statically typed and exhaustively checked.
- **Exact Zero-Cost Lowering:** In P5 `M0-ANF`, `-> T ! E` lowers to direct-style `Result<T, E>` (`E = Never` erases to `T`); Zone A `on` transitions require `E: CoreErr` (`<= 24B`, `Copy`, `no_alloc`) and lower to 5-arg `core_m0::step -> StepOutcome<T, E>`. Inside `with Db.tx(...)`, `fail`/`?` jump directly to the `Region` Abort trampoline (`tx.rollback()`).

### 6. Cross-References
- **Related ADRs:** ADR-003 (30 Keywords: `fail`, `catch`, retiring `on_err`), ADR-004 (`None`, banning `nil`), ADR-008 (`+?`/`-?`/`*?` checked-propagate ops).
- **Master Spec Sources:** `01_SUPREME_INTENT_GRAMMAR_M29_M30.md` (§3.2), `02_PARETO_DECISION_LEDGER_15.md` (D05), `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #1), `APPENDIX_A_FROZEN_EBNF.ebnf`.

---

## ADR-007: Pratt `x => expr` Lambdas vs `|x| expr` & `{}` Blocks vs Indentation / `do ... end`

- **Status:** Locked (Milestone 30 Track 4; reinforced in M32 Track 2)
- **Milestone Lineage:** M21 Track 4 (`do { ... }` blocks, bare `{ ... }` records, `fn(x) => expr` lambdas, `on_err |pat|`) $\rightarrow$ M28 Track 1 (`if cond { ... }` with `allow_record_lit = false`, retired `|pat|` in `on_err`) $\rightarrow$ M30 Track 4 (deleted `do` permanently via nominal `Path { ... }` records; locked Pratt `x => expr` lambdas + 1-level `_` placeholder; banned `|pat| expr` closures)
- **Primary Diagnostics:** `E-SYN-NO-PIPE-LAMBDA`, `E-SYN-NO-DO-BLOCK`
- **Wall-2 TCB Impact:** `+0 LOC`

### 1. Context
Two foundational visual choices define the "feel" of every line in a language: **block delimiting** and **lambda syntax**.
- Through Milestone 29, Gift allowed anonymous bare `{ x: 1, y: 2 }` record literals in expression position, which forced every multi-statement expression block to carry a `do` prefix (`do { let a = 1; a + 1 }`) to avoid LL(1) ambiguity between `{ x }` (punning record) and `{ x }` (single-expression block).
- Meanwhile, across Milestone 30 tracks, two lambda syntaxes competed: Rust-style `|x| expr` (briefly considered in M30 Track 6 for pipeline ergonomics) vs. TypeScript/C#/Scala-style arrow lambdas `x => expr` (M30 Track 4 & Track 5).

### 2. Considered Options
**Block Delimiting:**
1. **Option B1 — Offside Indentation (Python / Haskell / F# style):** Significant whitespace defines blocks.
2. **Option B2 — `do ... end` (Ruby / Elixir / Lua style) or M21–M29 `do { ... }`:** Explicit keyword prefix/suffix on blocks.
3. **Option B3 — Brace Blocks `{ ... }` with Virtual Semicolons + Nominal `Path { ... }` Records (M30–M32 Lock):** Delete `do`; bare `{ ... }` in expression position is always `BlockExpr`.

**Lambda Syntax:**
1. **Option L1 — Rust-Style `|x| expr` / `|| expr` Closures:** Vertical-bar parameter lists.
2. **Option L2 — Verbose `fn(x) => expr` Only (M21–M28):** Require the `fn` keyword on every closure.
3. **Option L3 — Pratt `x => expr` / `(a, b) => expr` / `() => expr` + 1-Level `_` Placeholder (M30–M32 Lock):** Single universal arrow form parsed cleanly in Pratt precedence, banning `|pat| expr`.

### 3. Rejected Alternatives & Exact Failure Modes
- **Option B1 (Significant Indentation) — Rejected:**
  - *LLM Diff & Copy-Paste Fragility:* Re-indenting a 40-line `with Db.tx` block during a merge or LLM patch routinely introduces silent scope-escape bugs (e.g., moving `Outbox.emit(...)` one tab left executes it *outside* the database transaction!).
  - *Stateful Lexer Bloat:* Requires `INDENT`/`DEDENT` token synthesis in `gift-syntax`, complicating panic-mode recovery and lossless `TriviaMap` formatting.
- **Option B2 (`do ... end` or `do { ... }`) — Rejected:**
  - *Keyword & Visual Tax:* `do { ... }` forced an extra keyword on every `match` arm block, `let` block, and `handle` body solely to preserve anonymous bare `{ k: v }` records—which Gift's nominal type system (`Order { id, amount }` or named tuples `(k: v)`) doesn't even need!
- **Option L1 (`|x| expr` Closures) — Rejected (`E-SYN-NO-PIPE-LAMBDA`):**
  - *Picket-Fence Visual & Lexical Clash Counterexample:* Gift uses `|>` for pipelines (ADR-010), `|` for sum types and or-patterns, and `||` for logical OR. Writing:
    ```gift
    // REJECTED PICKET-FENCE CLASH:
    orders |> filter(|o| o.total > 0) |> map(|o| o.id)
    let thunk = || compute()   // collides lexically with logical OR `||`!
    ```
    forces special lexer/parser hacks for zero-arg `||` vs. `PipePipe` and creates dense vertical-bar clutter inside `|>` pipelines.
- **Option L2 (`fn(x) => expr` Only) — Rejected:**
  - *Pipeline Verbosity:* `items |> filter(fn(x) => x > 0) |> map(fn(x) => x.amt)` adds 33% token overhead to every query and iterator chain.

### 4. Locked Decision
1. **Brace Blocks `{ ... }` with Virtual Semicolons (Zero `do`):**
   - `do` is permanently deleted from the grammar (ADR-003).
   - Bare `{ ... }` in expression position is **unambiguously `BlockExpr`** (100% LL(1)) because record construction is strictly nominal (`TypePath { field: val }` or spread-first `{ ..old, a.b: v }` where `..` immediately follows `{`—1-token LL(1) disjoint from every statement starter!).
   - **Virtual Semicolons (`leading_newline: bool`):** The lexer sets `leading_newline = true` if any `\n`/`\r\n` occurred in preceding trivia. Inside statement containers (`{ ... }`, `match { ... }`, `design { ... }`, file root), `leading_newline` terminates the Pratt infix/postfix loop unless the line ended with a continuation operator or the next line begins with `LINE_START_CONTINUATIONS = { |>, ., &&, ||, ? }` (or `else`/`catch` consumed by their parent construct). Postfix `(` and `[` **always** require `!tok.leading_newline` everywhere, so `let y = f \n (a)` cleanly breaks into two statements.
2. **Pratt `x => expr` Lambdas + 1-Level `_` Placeholder:**
   - Single universal arrow syntax: `x => x + 1`, `(a, b) => a + b`, `() => 42`, `x => { ... }`.
   - Parsed with **zero backtracking** via Pratt right-associative lowest-precedence infix `=>` (Tier 19): the parser parses the LHS as an ordinary expression/tuple (`Ident`, `()`, `(a, b)`), and upon seeing `=>` reinterprets the LHS AST node as a parameter list (`E-SYN-INVALID-LAMBDA-PARAM` if non-bindable).
   - **1-Level `_` Placeholder:** Inside immediate call arguments (e.g., `orders |> filter(_.total > 0) |> map(_.id)`), `_` desugars locally to `__arg => __arg.total > 0` (strictly 1 level—nested `_` is rejected to prevent scope confusion).
   - `|pat| expr` closures are permanently banned (`E-SYN-NO-PIPE-LAMBDA` with `MachineApplicable` fix to `pat => expr`).

### 5. Formal / Practical Consequences
- **Crisp Pipelines & Queries:** `orders |> filter(o => o.total > 0) |> map(o => o.id)` (or `orders |> filter(_.total > 0) |> map(_.id)`) reads cleanly without vertical-bar collision.
- **Zero Whitespace Fragility:** Copy-pasting or LLM-editing blocks inside `with Db.tx` can never silently alter transaction scope; `gift fmt` recovers deterministically from brace boundaries.

### 6. Cross-References
- **Related ADRs:** ADR-003 (30 Keywords, deleting `do`), ADR-010 (`|>` Unified Queries), ADR-011 (`gift fmt` F4/F5).
- **Master Spec Sources:** `01_SUPREME_INTENT_GRAMMAR_M29_M30.md` (§3.5), `02_PARETO_DECISION_LEDGER_15.md` (D03), `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 2), `APPENDIX_A_FROZEN_EBNF.ebnf`.

---

## ADR-008: Call-Site Mandatory `var` + `+?`/`-?`/`*?` Checked-Propagate Arithmetic

- **Status:** Locked (Milestone 29 Track 6 + Milestone 30 Track 4 + Milestone 32 Track 10 #3 Lattner & #5 Matsakis Locks)
- **Milestone Lineage:** M22 Track 2 (MVS-2A value-first ownership & Rust NLL lowering) $\rightarrow$ M29 Track 6 (`+?`/`-?`/`*?`/`/?`/`%?` checked-propagate ops) $\rightarrow$ M30 Track 4 (`let` vs. `var` local mutability & `var` param mode) $\rightarrow$ M32 Track 10 #3 (Chris Lattner: mandatory call-site `var`) & #5 (Niko Matsakis: `split_at_mut`, `W-MEM-COW-QUADRATIC`, `E-MVS-VAR-ESCAPE`, `E-MVS-PARALLEL-VAR-RACE`)
- **Primary Diagnostics:** `E-SYN-LET-MUT`, `E-MUT-IMMUTABLE-LET`, `E-MVS-MISSING-CALLSITE-VAR`, `E-MVS-ALIAS`, `E-MVS-ALIAS-INDEX`, `E-MVS-VAR-ESCAPE`, `E-MVS-PARALLEL-VAR-RACE`, `W-MEM-COW-QUADRATIC`, `E-TYP-CHECKED-OP-OUTSIDE-RESULT`, `W-REDUNDANT-CHECKED-OP`
- **Wall-2 TCB Impact:** `+0 LOC` (checked ops lower to panic-free `checked_*` + early `Err`, bypassing SMT; MVS-2A lowers to zero-`unsafe` Rust NLL)

### 1. Context
Two recurring hazards plague both systems languages and financial backends:
1. **Invisible Aliasing & Mutation (`&mut` Lifetime Hell vs. Silent Mutation):** Rust's `&'a mut T` gives strong aliasing safety at the cost of pervasive lifetime annotations (`'a`, `'b: 'a`) that wreck LLM `pass@1` and domain-engineer productivity. Conversely, C++/Java/Python/Go allow invisible reference mutation (`push(buf, item)` mutates `buf` without any call-site indicator), making local reasoning and code review treacherous.
2. **Silent Integer Overflow / Clamping vs. `.checked_add()?` Unreadability:** Financial arithmetic (`src - amt`, `qty * unit_price + tax`) cannot silently wrap (C/Go/release-Rust) or silently saturate (losing cents). Yet Rust's `src.checked_sub(amt).ok_or(Overflow)?` destroys mathematical readability and infix operator precedence, while forcing SMT to prove *every* runtime addition overflow-free would overwhelm solvers on unconstrained external inputs.

### 2. Considered Options
**Mutability & Call-Site Visibility:**
1. **Option M1 — Rust `let mut` + `&'a mut T` Borrow Checker Surface:** Expose explicit references and lifetimes.
2. **Option M2 — Parameter-Only `var` (No Call-Site `var`, M30 Track 4 Draft):** Declare `fn push(var buf: Vec<T>, item: T)` and call `push(buf, item)`.
3. **Option M3 — MVS-2A `let`/`var` + Mandatory Call-Site `var` (M32 Track 10 #3 & #5 Lock):** Declare `fn push(var buf: Vec<T>, item: T)` and **require** `push(var buf, item)` at every call site (zero `&mut`, zero `'a` lifetimes).

**Checked Arithmetic:**
1. **Option A1 — Silent Wrapping or Panicking `+` / `-` / `*`:** Standard C/Rust behavior.
2. **Option A2 — Method Chains (`.checked_add(b)?`) or Wrapping Sigils (`+%`, `+|`):** Verbose methods or Zig-style sigils.
3. **Option A3 — 2-Tier Unified Flow: SMT-Discharged Bare `+`/`-`/`*` + Checked-Propagate `+?`/`-?`/`*?`/`/?`/`%?` (M29–M32 Lock):** Bare operators are statically proven overflow-free by P6 SMT; `?`-suffixed operators perform checked arithmetic and propagate `Overflow`/`DivByZero` on the `! E` channel at identical infix precedence.

### 3. Rejected Alternatives & Exact Failure Modes
- **Option M1 (`let mut` + `&'a mut T`) — Rejected (`E-SYN-LET-MUT`):**
  - *Lifetime Tax:* Domain services do not need manual `'a` lifetime graphs; MVS-2A (Mutable Value Semantics) achieves identical zero-`unsafe` Rust NLL safety without exposing reference types in the surface language.
- **Option M2 (Optional / Omitted Call-Site `var`) — Rejected (Chris Lattner, M32 Track 10 #3):**
  - *Invisible Mutation Counterexample:* Reading `rebalance(portfolio, fee)` in a 10-engineer PR gives zero visual indication whether `portfolio` is read-only or mutated in place! Requiring `rebalance(var portfolio, fee)` makes every in-place mutation locally auditable at the call site without introducing `&mut` pointers or lifetimes.
- **Option A1 (Silent Wrap / Panic) & Option A2 (`+%` / `+|` / `+?=`) — Rejected:**
  - *Financial Corruption:* Silent wrap or silent saturation turns a `Decimal<2>` overflow into forged money. Wrapping/saturating arithmetic is strictly opt-in via transparent nominal wrappers `Wrap<U>` and `Sat<U>` (ADR-004), banning `+%`, `+|`, and compound `+?=`.
  - *Method-Chain Precedence Loss:* `a.checked_mul(b)?.checked_add(c)?` obscures `a *? b +? c`.

### 4. Locked Decision
1. **MVS-2A `let` / `var` + Mandatory Call-Site `var` (`Arg ::= "var"? Expr`):**
   - `let x = expr`: strictly immutable (`E-MUT-IMMUTABLE-LET` auto-fixes to `var`). `let mut` emits `E-SYN-LET-MUT` auto-fixing to `var`.
   - `var x = expr`: locally mutable value under MVS-2A (3-char column alignment with `let`, zero `&mut`, zero `'a`).
   - **Mandatory Call-Site `var`:** Calling `fn push(var buf: BoundedVec<T, N>, item: T)` **requires** `push(var buf, item)` (`E-MVS-MISSING-CALLSITE-VAR` with `MachineApplicable` fix).
   - **M32 Track 10 #5 Matsakis MVS-2A Soundness Locks:**
     - *Disjoint Projections:* `swap(var s.a, var s.b)` lowers directly to `&mut s.a, &mut s.b`.
     - *Disjoint Dynamic Slice Indices:* `swap(var xs[i], var xs[j])` with SMT- or guard-proven `i != j` lowers safely via `core::slice::split_at_mut` (`disjoint_pair_mut`, **zero `unsafe`** in `core_m0`), or copy-in/copy-out for `<= 64B` `Copy` elements; unguarded aliasing fails statically (`E-MVS-ALIAS-INDEX`).
     - *Quadratic `CowArc` Guard:* `W-MEM-COW-QUADRATIC` (hard error in `--strict` and Zone A) catches loops that both share and mutate the same `CowArc` (`history.push(acc); acc.push(x)`).
     - *Escape & Concurrency Seals:* Escaping lambdas cannot capture `var` (`E-MVS-VAR-ESCAPE`); `parallel` branches enforce disjoint mutable environments $\Gamma_1 \bowtie \Gamma_2$ (`E-MVS-PARALLEL-VAR-RACE`).
   - **Hoare Structural Frame Law (M32 Track 10 #2):** Inside `design`, bare fields are immutable by default (`id`, `owner_id`, `currency`) while mutable fields carry `var` (`var released: Money<Usd>`), letting SMT prove unchanged identity fields automatically without manual frame annotations.
2. **2-Tier Arithmetic & Checked-Propagate Operators (`+?`, `-?`, `*?`, `/?`, `%?`):**
   - **Tier 1 — Bare Ops (`+`, `-`, `*`, `/`, `%`):** Infallible; P6 SMT discharges non-overflow / non-zero-divisor (`GFC1 v2` `0x0B IntervalCert`, zero runtime branch). Flow-sensitive guards (`if`, `when`, `let ... else`) feed $\Gamma_{\text{SMT}}$.
   - **Tier 2 — Checked-Propagate Ops (`+?`, `-?`, `*?`, `/?`, `%?`):** Zero-trivia binary tokens at **identical precedence** to `+`, `-`, `*`, `/`, `%` (Tier 4 & Tier 5; 100% LL(1), zero lexer clash because `?` is never prefix).
     - `+?`, `-?`, `*?` fail with `std.num.Overflow` (widens to `ArithErr.Overflow`).
     - `/?`, `%?` fail with `std.num.ArithErr` (`| Overflow | DivByZero`).
     - Lower in P5 `M0-ANF` to panic-free `checked_*` + early `Err(...)` return (**zero Wall-2 SMT obligation**), preserving the Single-Glyph Exit Invariant (ADR-006).
     - Diagnostics: `E-TYP-CHECKED-OP-OUTSIDE-RESULT` if used outside a fallible `! E` context; `W-REDUNDANT-CHECKED-OP` if SMT already proves the operation cannot overflow.

### 5. Formal / Practical Consequences
- **Local Auditability Without Lifetime Hell:** Reviewers immediately see every mutated argument (`push(var buf, x)`) and every fallible arithmetic site (`dst +? amt`) at a glance, while `gift-memir` compiles MVS-2A to 100% `-F unsafe_code` Rust NLL without Polonius.
- **SMT Ergonomics:** Engineers never fight SMT timeout walls on unconstrained user arithmetic—write `a +? b` when runtime overflow is a valid domain error, and bare `a + b` when domain invariants guarantee safety.

### 6. Cross-References
- **Related ADRs:** ADR-003 (30 Keywords: `var`, banning `mut`/`+%`/`+?=`), ADR-006 (`-> T ! E`, Single-Glyph Exit Invariant), ADR-009 (`design` `var` fields & Frame Law).
- **Master Spec Sources:** `01_SUPREME_INTENT_GRAMMAR_M29_M30.md` (§3.2, §3.5), `02_PARETO_DECISION_LEDGER_15.md` (D04, D13), `03_FORMAL_THEORY_3ZONE_MVS2A.md` (§2.2), `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #2, #3, #5).

---

## ADR-009: First-Class Typestate `states { ... }` + `from A | B -> C` Inside `design` vs `Option<T>` State Soup

- **Status:** Locked (Milestone 32 Track 3; harmonized with Track 1 banning `state {}` & Track 10 #2 Frame Law)
- **Milestone Lineage:** M24 Track 3 (`design` aggregates) $\rightarrow$ M29 Track 3 (`on`/`when`/`else` transitions) $\rightarrow$ M30 Track 3 (persistent `design ... in Db` & Auto-Slices) $\rightarrow$ M32 Track 1 (banned `state { ... }`, freeing `state`) $\rightarrow$ M32 Track 3 (first-class contextual `states { ... }` + `from A | B -> C` + `Order<S>` typestate)
- **Primary Diagnostics:** `E-STATE-INVALID-CALL`, `E-STATE-FIELD-INVALID`, `E-STATE-MISSING-TRANSITION`, `E-STATE-DOUBLE-TRANSITION`, `E-STATE-WRONG-TARGET`, `E-STATE-UNREACHABLE`, `E-STATE-DEAD-END`, `E-STATE-ILLEGAL-EDGE`, `W-STATE-UNUSED-EDGE`
- **Wall-2 TCB Impact:** `+0 LOC` (lowers to flat `core_m0` tagged enum + `QF_LIA` tag predicates on existing `GFC1 v2` opcodes `0x06`/`0x0A`/`0x0B`)

### 1. Context
Nearly every mission-critical backend aggregate—orders, payments, escrows, KYC verifications, loan underwriting, refunds—is a finite-state lifecycle where specific fields only exist in specific phases (`paid_at` and `tx_id` exist only after payment; `tracking_id` exists only after shipping) and specific transitions are legal only from specific states (`ship` is illegal from `Draft` or `Cancelled`).

Without native typestate, engineers fall into **"Option<T> State Soup"**: a flat struct with `status: OrderStatus`, `paid_at: WallTime?`, `tx_id: TxId?`, `tracking_id: TrackingId?`, and `refund_id: RefundId?`, coupled with defensive runtime `if self.status != .Paid { fail .InvalidState }` checks and `self.tx_id ?? fail .Impossible` unwraps scattered across every method.

### 2. Considered Options
1. **Option A — `Option<T>` State Soup (Status Enum + Nullable Fields):** Standard ORM/Go/Java pattern.
2. **Option B — Manual Rust Phantom-Type Typestate (`Order<Paid>`, `struct Paid;`) Across Separate Structs:** Hand-rolled phantom wrappers and manual DB serialization.
3. **Option C — First-Class Contextual `states { ... }` + `from A | B -> C` Inside `design` (M32 Track 3 Lock):** Declare the lifecycle graph and state-scoped payloads declaratively inside `design` with zero new global keywords, zero `@` attributes, 100% LL(1) grammar, compile-time `Order<S>` checking, and automatic Postgres `state_tag` indexing.

### 3. Rejected Alternatives & Exact Failure Modes
- **Option A (`Option<T>` State Soup) — Rejected:**
  - *Illegal States Representable Counterexample:* A row with `status = .Draft, paid_at = Some(t), tracking_id = Some(k)` is representable in memory and in Postgres, forcing manual `spec must` clauses for every field-status pair and `?? fail .Impossible` unwraps in every transition.
  - *Silent Dead States & Broken Graphs:* Adding a new enum variant `Disputed` does not statically verify reachability or whether `Disputed` is a non-terminal dead end with no outgoing transitions.
- **Option B (Manual Phantom Types Across Separate Structs) — Rejected:**
  - *Multi-Source Transition Explosion:* Expressing a transition valid from *either* `Paid` or `Shipped` (`refund`) requires trait/effect boilerplate and manual duplication of the shared field intersection (`tx_id`).
  - *Persistence Mismatch:* Manual phantom structs do not auto-generate an indexed Postgres `state_tag SMALLINT` column or defense-in-depth `WHERE version = $v AND state_tag = $expected` optimistic locks.

### 4. Locked Decision
Gift v1.0 embeds **first-class typestate and lifecycle graphs directly inside `design`** using strictly contextual keywords (`states`, `from`; zero new global keywords, zero `@` attributes):

**Exact Frozen EBNF (100% LL(1), Pairwise-Disjoint `FIRST` Sets):**
```ebnf
StatesDecl ::= "states" "{" StateNode+ "}"
StateNode  ::= UpperIdent ( "{" FieldDecl* "}" )? ( "->" StateSet )?
StateSet   ::= UpperIdent ( "|" UpperIdent )* | "_"
OnDecl     ::= "on" LowerIdent "(" ParamList? ")"
               ( "->" TypeRef ( "!" TypeRef )? | "!" TypeRef )?
               ( "from" StateSet ( "->" StateSet )? )?
               ( "with" EffectRow )?
               WhenGuard* Block
```
*(After `)` in `OnDecl`, `FIRST` sets are strictly disjoint: `{"->", "!"}` ReturnClause, `{"from"}` StateClause, `{"with"}` WithClause, `{"when"}` WhenGuard, `{"{"}` Block — 100% backwards-compatible with stateless `design`.)*

**Core Semantic & Type-System Rules:**
1. **Graph & Payloads:** The first state (in-degree 0) is the canonical initial state; states without `-> ...` are terminal (absorbing).
   ```gift
   export design Order(id: OrderId) in Db {
     total: Money<Usd> #1
     states {
       Draft -> Paid | Cancelled
       Paid { paid_at: WallTime, tx_id: TxId } -> Shipped | Refunded
       Shipped { tx_id: TxId, tracking: TrackingId } -> Delivered | Refunded
       Delivered {}
       Cancelled {}
       Refunded { refund_id: RefundId }
     }
     on refund(reason: Str<128>) -> RefundId ! OrderErr from Paid | Shipped -> Refunded {
       // `tx_id: TxId` is automatically projected as non-optional (intersection of Paid & Shipped)!
       state = .Refunded { refund_id: make_refund(tx_id, reason)? }
     }
   }
   ```
2. **Multi-Source Intersection Projection:** `from Paid | Shipped -> Refunded` automatically projects the **field intersection** of `Paid` and `Shipped` (`tx_id: TxId`) as non-optional locals. Omitting `-> Target` (`from Paid`) denotes an in-state mutation.
3. **Definite-Assignment & Linearity on `state = .Target { ... }`:** Every non-`fail` path must execute **exactly one** valid target transition (`E-STATE-MISSING-TRANSITION`, `E-STATE-DOUBLE-TRANSITION`, `E-STATE-WRONG-TARGET`), and pre-transition state-scoped fields are statically consumed after `state = ...`.
4. **State-Indexed Handles & Checked `Db` Dispatch:**
   - Types: `Order<Draft>`, `Order<Paid>`, `Order<Paid | Shipped>`, and existential `Order` ($\equiv$ `Order<_>`).
   - Calling `order.ship(c)` on `Order<Draft>` or accessing a `Shipped` field in `Paid` fails at compile time (`E-STATE-INVALID-CALL`, `E-STATE-FIELD-INVALID`).
   - `Order.load<Paid>(id)?` narrows at DB decode (failing with `DbErr.WrongState` on mismatch); `Order.load(id)?` returns existential `Order`, narrowed via exhaustive `match order { is Paid => ... }` or `if order is Paid`.
5. **P2.5 Static Graph Audit ($O(V + E)$):** Statically checks reachability from initial state (`E-STATE-UNREACHABLE`), deadlock-freedom for non-terminal states (`E-STATE-DEAD-END`), and transition edge fidelity (`E-STATE-ILLEGAL-EDGE`, `W-STATE-UNUSED-EDGE`).
6. **Lossless Lowering (Zero Wall-2 TCB Growth):**
   - **Zone A `core_m0`:** Flat tagged union `struct OrderState { shared..., state: OrderPhase }` (`size = 1B tag + max(variant)`, `no_alloc`, `GFCBOR1`); `Order<S>` is a zero-cost `#[repr(transparent)]` phantom wrapper.
   - **Postgres `in Db`:** Automatically materializes `state_tag SMALLINT NOT NULL CHECK (state_tag BETWEEN 0 AND N-1)` alongside `state_cbor` with composite index `(tenant_id, state_tag, updated_at)` and defense-in-depth `WHERE ... AND version = $v AND state_tag = $expected`.
   - **`spec` Proofs:** `self is Paid ==> ...` and `eventually ... within ... by rank(...)` lower to `QF_LIA` tag predicates + `WF1` ranking on existing `GFC1 v2` opcodes.

### 5. Formal / Practical Consequences
- **Makes Illegal Lifecycle States Unrepresentable:** Eliminates 100% of `Option<T>` state soup and defensive `InvalidState` boilerplate in both memory and Postgres.
- **Zero Keyword & TCB Tax:** Reuses contextual `states`/`from`, `.Variant` shorthand, and existing `GFC1 v2` opcodes (`+0 LOC` Wall-2 TCB).

### 6. Cross-References
- **Related ADRs:** ADR-002 (`design` Construct), ADR-003 (Contextual `states`/`from`), ADR-004 (Banning `state { ... }`), ADR-005 (`Order.load<Paid>(id)?`).
- **Master Spec Sources:** `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 3), `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` (§6), `APPENDIX_A_FROZEN_EBNF.ebnf` (Delta #3).

---

## ADR-010: Pure `|>` Pipeline Unified Queries (`RelPlan<Row, B>`, `GroupedQuery`) vs SQL-DSL / LINQ / String SQL

- **Status:** Locked (Milestone 32 Track 4; building on M25 Track 5 & M27 Track 7)
- **Milestone Lineage:** M25 Track 5 (type-safe `std.db.query` `RelPlan` + DST `MemDb` isomorphism) $\rightarrow$ M27 Track 7 (`std.search` Tantivy/Hybrid RRF + `std.analytics` DuckDB Arrow/Parquet over `GFCAS2`) $\rightarrow$ M30 Track 4 (`|>` pipelines & Pratt `x => expr` lambdas) $\rightarrow$ M32 Track 4 (unified zero-string `|>` query algebra across all 4 backends + `GroupedQuery<Key, Row, B>`)
- **Primary Diagnostics:** `E-QRY-IMPURE-PREDICATE`, `E-QRY-UNGROUPED-FIELD`, `E-ZON-STALE-IN-TX`
- **Wall-2 TCB Impact:** `+0 LOC` (Zone A queries lower to total `BoundedFold`; Zone B/C queries lower via P3.5 `RelPlan` to `sea-query`/`sqlx`/DuckDB/Tantivy)

### 1. Context
Production backends query data across four distinct execution engines: (1) transactional OLTP Postgres (with mandatory multi-tenant RLS), (2) analytical OLAP DuckDB/Arrow/Parquet over `GFCAS2`, (3) full-text & hybrid BM25+Vector search (Tantivy / Qdrant), and (4) in-memory Zone A `BoundedVec`/`BoundedMap` collections.

Historically, teams either concatenate raw SQL strings (inviting SQL injection, runtime column typos, broken `GROUP BY` clauses, and untestable queries in DST), embed a dedicated SQL-like DSL (`from x in db where ... select ...` like C# LINQ, bloating the keyword budget and breaking composability), or maintain four completely incompatible query APIs across OLTP, OLAP, Search, and in-memory code.

### 2. Considered Options
1. **Option A — Raw String SQL / Template Strings (`sql"SELECT * FROM ..."`) :** Classic SQLx/JDBC approach.
2. **Option B — Dedicated LINQ / SQL-Keyword Query DSL (`from ... where ... group by ... select ...`):** First-class grammar productions for queries.
3. **Option C — Pure `|>` Pipeline Unified Query Algebra (`RelPlan<Row, B>`, `GroupedQuery<Key, Row, B>`) (M32 Track 4 Lock):** Zero new keywords, zero new grammar productions; compose ordinary `|>` pipelines and Pratt lambdas that P3.5 quotes into typed `RelPlan<Row, B>` across all 4 backends.

### 3. Rejected Alternatives & Exact Failure Modes
- **Option A (Raw String SQL) — Rejected:**
  - *SQL Injection, Schema Drift & DST Blindness:* String SQL cannot be type-checked against `design` schemas without a live Postgres connection at compile time, cannot compose dynamic filter fragments safely (`Query<Row, B> -> Query<Row, B>`), and cannot execute deterministically against `MemDb` in Tier-2 DST!
  - *Silent `GROUP BY` Runtime Crashes:* Selecting a non-aggregated, non-grouped column crashes only at runtime in Postgres.
- **Option B (Dedicated LINQ / SQL-DSL Grammar) — Rejected:**
  - *Keyword Explosion:* Requires reserving `select`, `group`, `order`, `join`, `having`, `limit`, `offset`, violating Gift's exact 30-keyword budget (ADR-003).
  - *Poor Composability:* Monolithic `from ... where ... select` blocks cannot easily be factored into reusable helper functions (`fn active_for_region(q: Query<Order, B>) -> Query<Order, B>`).

### 4. Locked Decision
Gift v1.0 locks **zero-string unified `|>` pipeline queries** adding **+0 keywords** and **+0 grammar productions** (100% LL(1)):

1. **Composable `Query<Row, B>` Pipeline Algebra:**
   Every query is an ordinary `|>` chain using Pratt lambdas (`x => expr`) or 1-level `_` placeholders, allowing arbitrary reusable query fragments (`Query<Row, B> -> Query<Row, B>`):
   ```gift
   fn high_value<B>(q: Query<OrderRow, B>) -> Query<OrderRow, B> {
     q |> filter(o => o.status == .Paid && o.total >= Money.usd(100.00))
       |> sort_desc(o => o.created_at)
   }
   ```
2. **`GroupedQuery<Key, Row, B>` Makes SQL `GROUP BY` Errors Unrepresentable:**
   Calling `|> group_by(o => o.currency)` transitions the type from `Query<Row, B>` to `GroupedQuery<Key, Row, B>`. Its projection combinator `aggregate((key, grp) => ...)` exposes **only** the grouping `key` and typed aggregate methods (`grp.count()`, `grp.sum(o => o.total)`, `grp.min(...)`, `grp.max(...)`)—referencing an ungrouped raw field is a compile-time type error (`E-QRY-UNGROUPED-FIELD`).
3. **P3.5 Pure-Predicate Quotation (`RelPlan<Row, B>`) Across 4 Backends:**
   Pass P3.5 inspects the pure lambda AST inside `filter`/`map`/`join`/`group_by` (rejecting side-effectful closures with `E-QRY-IMPURE-PREDICATE`) and compiles **one unified syntax** to four backends:
   - **Backend 1 — Postgres OLTP (`std.db`):** Compiles to parameterized SQL via `sea-query` + `sqlx`, automatically injecting mandatory `TenantCap` RLS predicates and keyset pagination (banning unbounded `OFFSET`), with 100% isomorphic `MemDb` execution in Tier-2 DST.
   - **Backend 2 — DuckDB OLAP (`std.analytics`):** Compiles to vectorized Arrow/Parquet plans over `GFCAS2`, automatically wrapping results in `StaleView<Untrusted<T>>` so analytical snapshots can never leak into Zone A mutations or `Db.tx` writes (`E-ZON-STALE-IN-TX`).
   - **Backend 3 — Hybrid Search (`std.search`):** Compiles to Tantivy / BM25 + Vector deterministic `ScaledI64` RRF fusion, returning `StaleView<Untrusted<SearchHit>>`.
   - **Backend 4 — Zone A In-Memory (`core_m0`):** Compiles directly to zero-alloc, total, SMT-verifiable `BoundedFold` over `BoundedVec`/`BoundedMap`.

### 5. Formal / Practical Consequences
- **Zero SQL Injection & 100% DST Parity:** Because every query is a typed `RelPlan<Row, B>`, the exact same query logic runs deterministically in `<100ms` local `MemDb` DST simulations and in production Postgres/DuckDB/Tantivy.
- **Zero Grammar Bloat:** Reuses ADR-007's `|>` and `x => expr` verbatim (`+0` keywords, `+0` parser productions, `+0 LOC` Wall-2 TCB).

### 6. Cross-References
- **Related ADRs:** ADR-003 (30 Keywords), ADR-007 (`|>` Pipelines & Pratt `x => expr`), ADR-009 (`Order.in_state<Paid>()` Postgres `state_tag` queries), ADR-011 (`gift fmt` F5 `|>` chains).
- **Master Spec Sources:** `06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 4).

---

## ADR-011: Zero Column Alignment Law & 10 Canonical `gift fmt` Rules (`F1`–`F10`)

- **Status:** Locked (Milestone 32 Track 8; building on M22 Track 10 lossless Wadler-Lindig formatter)
- **Milestone Lineage:** M22 Track 10 (Wadler-Lindig `gift fmt` 3 formal theorems: 100% comment preservation via `TriviaMap`, AST equivalence, idempotency) $\rightarrow$ M28 Track 6 (canonical `gift fmt` for LLM diff determinism) $\rightarrow$ M32 Track 8 (500-line file & 10-engineer PR stress test: Zero Column Alignment Law, 300-LOC 3-file domain slice, canonical rules `F1`–`F10`)
- **Primary Diagnostics:** `W-STY-FILE-ORDER` (advisory only; `gift fmt` never reorders declarations)
- **Wall-2 TCB Impact:** `+0 LOC`

### 1. Context
Syntax elegance on 30-line toy examples often collapses in 500-line enterprise files edited concurrently by 10 engineers and AI coding agents. Milestone 32 Track 8 stress-tested Gift v1.0 under realistic multi-engineer PR pressure and identified three chronic sources of merge-conflict churn and review friction in other languages:
1. **Vertical Column Alignment Cascades:** Aligning `=`, `:`, `=>`, `#N`, or `//` across sibling lines turns a 1-line field addition into a 15-line whitespace diff, causing constant merge conflicts and polluting `git blame`.
2. **Bikeshedding Over Wrapping & Config Knobs:** Configurable formatters (`max_width`, `align_fields`, `trailing_comma`) fracture teams and degrade LLM `pass@1` consistency.
3. **Monolithic Aggregate Files:** Mixing wire DTOs, core transitions, 300-line DST chaos suites, and HTTP handlers in a single file triggers unnecessary Salsa recomputation and reviewer contention.

### 2. Considered Options
1. **Option A — Configurable Formatter (`giftfmt.toml`) with Optional Column Alignment:** Rustfmt/Prettier-style user knobs.
2. **Option B — Auto-Reordering Formatter:** Let `gift fmt` automatically sort functions, types, and `on` transitions.
3. **Option C — Zero-Config Canonical `gift fmt` Enforcing the Zero Column Alignment Law & 10 Rules (`F1`–`F10`) (M32 Track 8 Lock):** Fixed `100` columns, `2`-space indent, LF line endings, 100% idempotent, zero vertical alignment, and advisory-only file ordering.

### 3. Rejected Alternatives & Exact Failure Modes
- **Option A (Vertical Column Alignment & Config Knobs) — Rejected:**
  - *O(N) Diff Cascade Counterexample:* Adding `refund_reason: Str<128> #7` to an aligned record re-pads lines `#1` through `#6`, touching 7 lines in `git diff` for a 1-line semantic edit and colliding with any teammate editing `#2`.
- **Option B (Auto-Reordering Declarations) — Rejected:**
  - *Semantic & Review Disruption:* Reordering `fn` or `on` transitions silently breaks logical narrative flow in code review and invalidates line-anchored review comments. `gift fmt` sorts only `use` imports (`F1`) and `with` effect lists (`F2`), leaving declaration order (`F10`) strictly advisory (`W-STY-FILE-ORDER`).

### 4. Locked Decision
`gift fmt` is **zero-config** (`100` columns, `2`-space indent, LF, lossless `TriviaMap`, formally guaranteed idempotent: $\text{fmt}(\text{fmt}(s)) = \text{fmt}(s)$) and governed by the **Zero Column Alignment Law** and **10 Canonical Rules (`F1`–`F10`)**:

- **Zero Column Alignment Law:** `gift fmt` **never** vertically aligns `=`, `:`, `=>`, `#N`, or `//` across sibling lines, guaranteeing **$O(1)$ diff locality** for every 1-line edit.
- **Enterprise File-Scaling Convention:**
  - `<= 300 LOC` (leaf/single-owner entity): co-locate `type` + `design` + core `spec` laws in one file.
  - `> 300 LOC` or `>= 3` concurrent owners (**3-File Domain Slice**): split cleanly via file-path modules (`export(pkg)` default, intra-package cycles allowed) and additive top-level `spec Target` blocks into `types.gift`, `<entity>.gift`, `<entity>_sim.gift`, and `handlers.gift`.

| Rule | Scope | Canonical Formatting Contract |
| :--- | :--- | :--- |
| **F1** | `use` Grouping | 4 blank-line-separated lexicographically sorted groups (`std.*` $\rightarrow$ external $\rightarrow$ workspace $\rightarrow$ local; optional 5th `export use` block). Explode `use path.{ ... }` to 1 item/line with trailing `,` when `len >= 4` OR width `> 100`. |
| **F2** | `fn`/`on` Signature Ladder | When `> 100` cols, deterministic 3-stage vertical ladder: (1) 1 param/line (`+2`, trailing `,`), `)` at base indent; (2) `with` on its own line (`+2`, sorted effects, `..e` last; break before `+` at `+4` if `> 100`); (3) `-> T ! E {` on its own line (`+2`; break before `!` at `+4` if `> 100`). |
| **F3** | Inline `with` Blocks | Explode to 1 handler/line (`+2`, trailing `,`) when `>= 3` handlers or `> 100` cols. Prefer guard-clause early exits + combined `with` to stay `<= 4` nesting levels. |
| **F4** | `match` Arms | Never align `=>`. Break before `when` (`+2`) if pattern+guard `> 100` cols. Multi-line expression arms always take trailing `,`; `{ ... }` block arms omit trailing `,`. |
| **F5** | `\|>`, `??`, `catch` Chains | All-or-nothing vertical break for `>= 3` `\|>` stages or `> 100` cols (each `\|>` on new line at `+2`). Break before `??` or `catch` at `+2` when overflowing. |
| **F6** | `spec` Clauses & `by` Evidence | Multi-line clauses keep `"label":` on line 1, indent body `+2`, and place `residual`, `within`, and `by <evidence>` on their own `+2` line. **`by trust(...)` ALWAYS breaks to its own line** regardless of column width (high review visibility). Default `by smt` is normalized away. Break before `==>` / `<==>`. |
| **F7** | Records, Enums & `#N` Tags | Any type with `#N` tags or `>= 3` fields expands vertically (1/line, trailing `,`). `#N` sits immediately after the type and before `= default` with 1 space, never column-aligned. |
| **F8** | `parallel`/`race` & `"""..."""` | `race` arms mirror `match` (`F4`); dedented `"""..."""` string interiors are completely opaque to `gift fmt`. |
| **F9** | Vertical Rhythm | 1 blank line between top-level items and `on` transitions; 0 blank lines allowed between related 1-line `type` aliases or `spec` laws; collapse 2+ blank lines to 1. |
| **F10** | 7-Section Museum File Order | Advisory `W-STY-FILE-ORDER` (never auto-reordered): `//!` doc $\rightarrow$ `use`/`export use` $\rightarrow$ `type` $\rightarrow$ `effect` $\rightarrow$ `design` $\rightarrow$ `fn`/`handle` $\rightarrow$ `spec`. |

### 5. Formal / Practical Consequences
- **Guaranteed $O(1)$ Diffs & Zero Bikeshedding:** Adding a field, effect, or `by trust(...)` waiver touches only the edited line(s); `by trust(...)` always stands out on its own line in PR diffs for security reviewers.
- **LLM & KV-Cache Determinism:** Because there is exactly one canonical rendering for every CST, AI-generated patches produce minimal diffs and never trigger cascading reformat noise.

### 6. Cross-References
- **Related ADRs:** ADR-001 (Zero-`@` `#N` wire tags & `spec` evidence), ADR-002 (File-path modules & 3-file slice), ADR-007 (`{}` blocks & `|>` pipelines).
- **Master Spec Sources:** `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 8), `09_DX_AI_AUTHORING_AND_SMT_RESCUE.md`.

---

## Appendix: Master Diagnostic & Cross-Reference Matrix (Part 1)

| Diagnostic Code | Governing ADR | Category / Auto-Fix | Summary Trigger |
| :--- | :---: | :--- | :--- |
| `E-SYN-NO-AT-ATTRS` | ADR-001 | Lexer (`MachineApplicable`) | Any `@` token outside string/comment |
| `E-ZONE-EXTERN-FORBIDDEN` | ADR-001 | Zone Boundary | `extern` effect/handler in Zone A or B |
| `E-WIRE-SCHEMA-DRIFT` | ADR-001, ADR-002 | Wire Compat | Unpinned `wire_schema_id` rename/module move vs. `schema.lock` |
| `E-SYN-PUB-USE-EXPORT` | ADR-002, ADR-003 | Parser (`MachineApplicable`) | Legacy `pub` keyword instead of `export` |
| `E-SYN-LET-MUT` | ADR-003, ADR-008 | Parser (`MachineApplicable`) | Rust `let mut x` instead of `var x` |
| `E-LEX-UPPER-TYPE` | ADR-004 | Lexer (`MachineApplicable`) | Lowercase primitive/type (`u64`, `bool`, `usize`, etc.) |
| `E-TYP-CANONICAL-NAME` | ADR-004 | Type (`MachineApplicable`) | `String`/`str` (`-> Text`) or `BoundedStr<N>` (`-> Str<N>`) |
| `E-LEX-NO-NIL` | ADR-004 | Lexer (`MachineApplicable`) | `nil` / `null` / `undefined` (`-> None`) |
| `E-TYP-AMBIGUOUS-INSTANT` | ADR-004 | Type (`MachineApplicable`) | `Instant`/`Timestamp`/`DateTime` (`-> WallTime` / `MonoTime`) |
| `E-LEX-NO-TYPE-SUFFIX` | ADR-004 | Lexer (`MachineApplicable`) | `42u64`, `10_usize`, `10.50d` literal suffixes |
| `E-LEX-CIVIL-DURATION` | ADR-004 | Lexer (`MachineApplicable`) | Civil suffixes `d`/`w`/`mo`/`y` on `Duration` |
| `E-LEX-AMBIGUOUS-BYTESIZE` | ADR-004 | Lexer (`MachineApplicable`) | Ambiguous `KB`/`MB`/`GB` instead of `KiB`/`MiB`/`GiB` |
| `E-SYN-DESIGN-NO-STATE-BLOCK` | ADR-004, ADR-009 | Parser (`MachineApplicable`) | Legacy `state { ... }` wrapper inside `design` |
| `E-SYN-NO-TURBOFISH` | ADR-005 | Parser (`MachineApplicable`) | Legacy `.<T>` or Rust `::<T>` (`-> <T>`) |
| `E-TYP-UNHANDLED-FAIL` | ADR-006 | Type | Fallible `! E` call not discharged by `?`, `catch`, or `Result.capture` |
| `E-SYN-NO-OPT-CHAIN` | ADR-006 | Lexer/Parser | Banned `?.` optional chaining operator |
| `E-TYP-AMBIGUOUS-ERR-INCLUDE` | ADR-006 | Type | Diamond inclusion in `\| ..SubErr` |
| `E-TYP-AMBIGUOUS-ERR-LIFT` | ADR-006 | Type (`MachineApplicable`) | Multiple single-payload variants match `?` lifting |
| `E-SYN-NO-PIPE-LAMBDA` | ADR-007 | Parser (`MachineApplicable`) | Banned `\|x\| expr` closure (`-> x => expr`) |
| `E-MVS-MISSING-CALLSITE-VAR` | ADR-008 | MVS-2A (`MachineApplicable`) | Calling `var` param without call-site `var` |
| `E-MVS-ALIAS-INDEX` | ADR-008 | MVS-2A | Unproven `i != j` on `f(var xs[i], var xs[j])` |
| `E-MVS-VAR-ESCAPE` | ADR-008 | MVS-2A | Escaping lambda capturing `var` binding |
| `E-MVS-PARALLEL-VAR-RACE` | ADR-008 | MVS-2A | Shared `var` mutation across `parallel` branches |
| `W-MEM-COW-QUADRATIC` | ADR-008 | MVS-2A Lint | Sharing & mutating same `CowArc` inside loop |
| `E-STATE-INVALID-CALL` | ADR-009 | Typestate | Calling `on` transition on wrong `Order<S>` state |
| `E-STATE-UNREACHABLE` / `DEAD-END` | ADR-009 | P2.5 Graph | Unreachable state or non-terminal absorbing state |
| `E-QRY-UNGROUPED-FIELD` | ADR-010 | Query Type | Accessing non-grouped raw field on `GroupedQuery` |
| `W-STY-FILE-ORDER` | ADR-011 | Advisory Lint | Deviation from 7-section Museum File Order (`F10`) |
