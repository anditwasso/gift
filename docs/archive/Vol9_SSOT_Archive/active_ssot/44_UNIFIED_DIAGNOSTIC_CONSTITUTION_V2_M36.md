# 44. Gift v1.0 — Unified Diagnostic, Linter & Canonical Formatter Constitution v2 (M36 SSOT)

> **Status**: Frozen Normative SSOT (Milestones 1–36 Unified — Pure Design Only, Zero Rust Implementation)  
> **Supersedes**: `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` (M34, 72 codes) & M32 Track 8 `F1`–`F10` draft  
> **Scope**: All **105 Active Canonical Diagnostics** (`90 E-*` static errors + `15 W-*` actionable warnings) across Compiler Passes `P0.0`–`P8`, **12 Canonical `gift fmt` Rules (`F1`–`F12`)**, and **100% Schema-Stable `gift.diag.v1` NDJSON Contract**  
> **Wall 2 TCB Impact**: **+0 LOC** (`gift-verifier` remains strictly `{syn, sha2}`; all diagnostic rendering, linting, and formatting reside outside Wall 2)

---

## 0. Constitutional Laws of Gift Diagnostics & Formatting (M36 Lock)

Every diagnostic emitted by `gift check`, `gift verify`, `gift build`, `gift doc`, `gift fmt`, and `gift lsp` obeys **seven inviolable constitutional laws**:

1. **Orthogonal Namespace Partition & Tombstone-Only Stability**: Every active diagnostic belongs to exactly one of **11 non-overlapping namespaces**:
   - `E-LEX-*` (`P0.0`), `E-SYN-*` (`P0.5`), `E-TYP-*` (`P1.0`/`P1.5`), `E-STATE-*` (`P2.5`), `E-EFF-*` (`P2.0`/`P3.0`), `E-MVS-*`/`E-MEM-*` (`P4`), `E-REC-*` (`P3.0`), `E-VER-*`/`E-SPEC-*` (`P6`/`P8`), `E-WIRE-*` (`P3.0`/`P7`), `E-SEC-*`/`E-IFC-*`/`E-REFLECT-*` (`P3.0`/`P3.75`), and `W-*` (`P0.5`–`P6`).
   - Once published, a code ID is **never reused or reassigned**. When M35/M36 reversed `with` clause order to Return-First (`-> T ! E with Eff`), legacy M34 `E-SYN-POST-ARROW-WITH` was **permanently tombstoned** (never recycled) and replaced by `E-SYN-PRE-ARROW-WITH`. All legacy/draft aliases are resolved transparently by `gift explain <CODE>` via Appendix A.
2. **Poison-Firewall & Zero-Cascade Recovery**: `gift-syntax` uses 6 LL(2) synchronization bitmasks with single-turn panic suppression; `gift-check` absorbs upstream failures into `Ty::Error`, `EffRow::Error`, and `ErrUnion::Error` so a single root error never cascades into spurious downstream diagnostics across `P1`–`P8`.
3. **Zero-Leakage Symbolication (`GFTSPAN2`)**: Every static diagnostic span and runtime `CoreErr { code, span: SpanId(u32), ctx }` maps strictly back to `.gift` source coordinates via `GFTSPAN2`. Generated Rust internals (`_sN`, `__bb`, `core_m0`, `.rs` paths) MUST NEVER leak into user diagnostics.
4. **AI-First Repair Contract (`gift.diag.v1`)**: Every diagnostic serializes deterministically to `gift.diag.v1` NDJSON (`gift check --json` / `gift verify --json`). Mechanical syntax, migration, arithmetic, and formatting fixes emit exact non-overlapping UTF-8 byte-span `fix_edits` tagged `"applicability": "MachineApplicable"`.
5. **Anti-Spec-Weakening Lock (`spec_immutable: true`)**: **100% of `E-VER-*` and `E-SPEC-*` diagnostics** — plus all security/IFC/Wall-2/wire-compat/safety-invariant violations — MUST set `"spec_immutable": true`. Autonomous AI repair loops and CI (`enforce_spec_immutable_ci = true`) reject any candidate patch that mutates, weakens, or deletes a `spec` block in response to a `spec_immutable: true` diagnostic.
6. **Zero-Config Warning Governance**: Warnings (`W-*`) are high-signal, actionable, and promoted to hard errors under `--deny-warnings` or release profiles. Waivers require an explicit, time-bombed `[[lints.allow]]` entry in `gift.toml` with `item`, `code`, `reason`, and ISO-8601 `expires` (zero `@allow` attributes).
7. **Zero Column Alignment & `O(1)` Diff Locality (`gift fmt` `F1`–`F12`)**: Formatting is zero-config, strictly idempotent (`fmt(fmt(x)) == fmt(x)`), and forbids vertical column alignment of `=`, `:`, `=>`, `#N`, or `//`, guaranteeing that editing 1 line touches at most $O(1)$ lines in version control diffs.

---

## 1. Compiler Pass Ownership Matrix (`P0.0`–`P8`, M36 Unified)

| Pass | Sub-Pass | Owning Crate | M36 Responsibilities | Diagnostic Namespaces |
| :--- | :---: | :--- | :--- | :--- |
| **P0** | `P0.0` | `gift-syntax` | Single-pass Lexer, Naming Constitution, SI/IEC Unit Literals, Banned Operators/Suffixes, Unicode Bidi Guard | `E-LEX-*` |
| **P0** | `P0.5` | `gift-syntax` | 100% LL(2) + 20-tier Pratt Parser, Return-First `-> T ! E with Eff`, 1-Level `_` Placeholder Scope, `RecordField` vs `DesignField`, `TriviaMap` | `E-SYN-*`, `W-STY-*` |
| **P1** | `P1.0` | `gift-check` | Bidirectional HM Inference, Private-Helper Signature Inference, ACI `! E1 \| E2` Unions, Currency/SI Dimensions, Linear-Length Bounds, Maranget Exhaustiveness, Flow-SMT Arithmetic | `E-TYP-*`, `W-SYN-*`, `W-TYP-*` |
| **P1** | `P1.5` | `gift-check` | Ordered Covered-Type Orphan Rule, Open-World Overlap, `G_param` Poly-Recursion, Value-First Induction | `E-TYP-*` |
| **P2** | `P2.0` | `gift-check` | Remy Effect Rows, Private-Helper Row Unification, Rank-2 Tenant Brands `'t`, Role Attenuation, `!CPS` Barriers | `E-EFF-*` |
| **P2** | `P2.5` | `gift-check` | Typestate Lifecycle DAG ($O(V+E)$ Reachability, Dead-Ends), `load_any` Match Narrowing, State-Indexed Field Projection, Linear `StaleView` / `reenter<S>` Consumption | `E-STATE-*`, `E-TYP-STATE-FIELD-UNAVAILABLE` |
| **P3** | `P3.0` | `gift-check` | 3-Zone Seams, Recovery/Retry/Saga Algebra, Mode 3 IFC/TINI, Supply-Chain Budgets, Wire Schema Lock (`GSP2`), Cron | `E-EFF-*`, `E-REC-*`, `E-WIRE-*`, `E-SEC-*`, `E-IFC-*`, `W-IDEMP-*`, `W-DEPRECATED` |
| **P3** | `P3.5` | `gift-check` | Pure-Predicate Query Quotation (`RelPlan<Row, B>`) & Monomorphization | `W-CODEGEN-*` |
| **P3** | `P3.75` | `gift-vm` (Role 4) | Air-Gapped Comptime `const` Evaluation & Read-Only `std.reflect` (`Secret<T>` layout firewall) | `E-REFLECT-*`, `E-IFC-*` |
| **P4** | `P4` | `gift-memir` | MVS-2A Borrow Preservation, Self-Alias & `split_at_mut`, Linear Leases, Zone A Bounds, Stack Upper Bounds | `E-MVS-*`, `E-MEM-*`, `W-MEM-*`, `W-EFF-*` |
| **P5** | `P5` | `gift-causal` | Causal Graph, `GFI1 v2` 4-Hash Early Cutoff, Intra-Doc Symbol Resolution | `W-DOC-*` |
| **P6** | `P6` | `gift-verify` | Evidence Lattice (`Proven > Dst > Trust`), Tier 1–3 SMT + Spacer CHC/CEGIS, `old()` Well-Formedness, `conserves`, `by rank`, MARCO MUS, `by trust` Expiry | `E-VER-*`, `E-SPEC-*`, `W-SPEC-*`, `W-STATE-*`, `W-VER-*`, `W-FMT-*` |
| **P7** | `P7` | `gift-codegen-rust` | Rust Workspace Emission (`core_m0`, `dist_m2`, `app_host`), `GFI1 v2`, `GFTSPAN2` | `E-WIRE-*`, `W-CODEGEN-*` |
| **P8** | `P8` | `gift-verifier` | Wall 2 TCB Audit (`{syn, sha2}` only), `GFC1 v2` Independent Proof Checking | `E-VER-WALL2-REJECT` |

---

## 2. Complete Orthogonal Master Registry (M1–M36: 105 Active Codes)

### Registry Audit Summary
- **M34 Baseline**: 72 codes (`63 E-* + 9 W-*`).
- **M35/M36 Tombstoned**: **1 code** (`E-SYN-POST-ARROW-WITH` — superseded by `E-SYN-PRE-ARROW-WITH` under Return-First `-> T ! E with Eff`).
- **M35/M36 New Canonical Codes**: **34 codes** (`28 E-* + 6 W-*`).
- **M36 Active Total**: **105 canonical codes** (`90 E-* + 15 W-*`) — **0 duplicates**, **100% orthogonal**, **100% `spec_immutable: true` on all `E-VER-*` (8/8) and `E-SPEC-*` (2/2)**.

> **Legend**: `Orig` = Milestone introduced (`M33`, `M34`, `M35`, `M36`); `MA` = `MachineApplicable`, `MI` = `MaybeIncorrect`, `HP` = `HasPlaceholders`, `Man` = `Manual`; `SI` = `spec_immutable` (`true` / `false`).

### 2.1 Namespace 1: `E-LEX-*` — Lexer & Naming Constitution (`P0.0`, 7 Codes)

| # | Code ID | Sev | Pass | Patch | `SI` | Orig | Summary Trigger |
| :-: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| 1 | `E-LEX-NO-AT` | `E` | `P0.0` | `MA` | `false` | M33 | `@` attribute token encountered (permanently deleted in v1.0) |
| 2 | `E-LEX-NO-NIL` | `E` | `P0.0` | `MA` | `false` | M33 | `nil` or `null` literal used instead of `None` |
| 3 | `E-LEX-CASE-VIOLATION` | `E` | `P0.0` | `MA` | `false` | M33 | `UpperIdent` / `LowerIdent` namespace casing violated |
| 4 | `E-LEX-BAD-UNIT` | `E` | `P0.0` | `MA` | `false` | M33 | Civil duration (`d/w/mo/y`) or non-IEC byte (`KB/MB/GB`) suffix |
| 5 | `E-LEX-BANNED-OPERATOR` | `E` | `P0.0` | `MA` | `false` | M33 | Banned operator (`?.`, `::`, `~`, `$`, `?:`, `++`, `--`, `+%`, `+\|`, `+?=`) |
| 6 | `E-LEX-UNICODE-BIDI` | `E` | `P0.0` | `MA` | `true` | M33 | Unescaped Unicode Bidi override/isolate character in source (UTS #39) |
| 7 | `E-LEX-NO-TYPE-SUFFIX` | `E` | `P0.0` | `MA` | `false` | M35 | Legacy numeric type suffix (`0.00d`, `10u64`, `5i32`); literals are contextually typed |

### 2.2 Namespace 2: `E-SYN-*` — LL(2) Parser, Placeholders & Grammar (`P0.5`, 15 Active + 1 Tombstone)

| # | Code ID | Sev | Pass | Patch | `SI` | Orig | Summary Trigger |
| :-: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| 8 | `E-SYN-DESIGN-NO-STATE-BLOCK` | `E` | `P0.5` | `MA` | `false` | M33 | Legacy `state { ... }` block inside `design` (use bare fields + `states {}`) |
| 9 | `E-SYN-CALLSITE-VAR-REQUIRED` | `E` | `P0.5` | `MA` | `false` | M33 | Mutable argument passed without mandatory call-site `var` marker |
| 10 | `E-SYN-MAX-DEPTH` | `E` | `P0.5` | `Man` | `false` | M33 | AST nesting exceeds `MAX_PARSE_DEPTH` (256) |
| 11 | `E-SYN-NO-TURBOFISH` | `E` | `P0.5` | `MA` | `false` | M33 | `::<T>` or `.<T>` turbofish used instead of zero-turbofish `f<T>(x)` |
| 12 | `E-SYN-NO-PIPE-CLOSURE` | `E` | `P0.5` | `MA` | `false` | M33 | `\|x\| expr` closure syntax used instead of Pratt `x => expr` |
| 13 | `E-SYN-DELETED-KEYWORD` | `E` | `P0.5` | `MA` | `false` | M33 | Deleted keyword (`loop`, `do`, `pub`, `mut`, `where`, `module`, `on_err`, `async`, `await`) |
| 14 | `E-SYN-PRE-ARROW-WITH` | `E` | `P0.5` | `MA` | `false` | M36 | Legacy pre-arrow `with Eff -> T ! E`; M35/M36 locks Return-First `-> T ! E with Eff` *(replaces tombstoned `E-SYN-POST-ARROW-WITH`)* |
| 15 | `E-SYN-VAR-ARG-NOT-PLACE` | `E` | `P0.5` | `MA` | `false` | M34 | Call-site `var` applied to a non-place rvalue expression (e.g., `f(var (a + 1))`) |
| 16 | `E-SYN-NESTED-PLACEHOLDER` | `E` | `P0.5` | `MA` | `false` | M35 | 1-level `_` placeholder lambda nested inside another `_` placeholder expression |
| 17 | `E-SYN-VAR-IN-PLACEHOLDER` | `E` | `P0.5` | `MA` | `false` | M36 | Mutable `var _` or assignment to `_` inside a 1-level placeholder lambda |
| 18 | `E-SYN-VAR-ON-PURE-RECORD` | `E` | `P0.5` | `MA` | `false` | M36 | Field-level `var` declared inside a pure value `type` record (`var` fields belong strictly to `design`) |
| 19 | `E-SYN-MULTI-PLACEHOLDER` | `E` | `P0.5` | `MA` | `false` | M35 | Multiple free `_` tokens inside a single 1-level placeholder lambda (e.g., `_ + _`; use `(a, b) => a + b`) |
| 20 | `E-SYN-PLACEHOLDER-CONTROL-BARRIER` | `E` | `P0.5` | `Man` | `false` | M35 | Free `_` placeholder crosses a control/block barrier (`{ ... }`, `=>`, `if`, `match`, `while`, `for`) |
| 21 | `E-SYN-MULTIPLE-SLICE-REST` | `E` | `P0.5` | `Man` | `false` | M35 | More than one `..rest` subslice pattern in a single sequence/slice pattern |
| 22 | `E-SYN-IS-BINDING-DISJUNCT` | `E` | `P0.5` | `Man` | `false` | M35 | Typestate/variant `x is .A \| .B` binds incompatible payload fields across disjunction arms |

> **Tombstoned M34 Code (Not Counted in Active 105)**: `E-SYN-POST-ARROW-WITH` (permanently tombstoned in M36 per Law 1; see Appendix A).

### 2.3 Namespace 3: `E-TYP-*` — Type System, Coherence, Dimensions, Unions & Flow-SMT Arithmetic (`P1.0` / `P1.5`, 20 Codes)

| # | Code ID | Sev | Pass | Patch | `SI` | Orig | Summary Trigger |
| :-: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| 23 | `E-TYP-POLY-RECURSION` | `E` | `P1.5` | `Man` | `false` | M33 | Positive cycle or const-generic drift in `G_param(C)` preventing finite monomorphization |
| 24 | `E-TYP-ORPHAN` | `E` | `P1.5` | `Man` | `false` | M33 | `coherent handle` violates Ordered Covered-Type orphan rule |
| 25 | `E-TYP-OVERLAP` | `E` | `P1.5` | `Man` | `false` | M33 | Two `coherent handle` impls unify under open-world Robinson check |
| 26 | `E-TYP-CURRENCY-MISMATCH` | `E` | `P1.0` | `Man` | `false` | M33 | Arithmetic or ordering comparison between distinct `Money<C1>` and `Money<C2>` |
| 27 | `E-TYP-DRV-SUPER-MISMATCH` | `E` | `P1.5` | `Man` | `false` | M33 | Derived `Ord`/`Hash` paired with manual `Eq` without `opaque` |
| 28 | `E-TYP-DERIVABLE-BLANKET` | `E` | `P1.5` | `Man` | `true` | M33 | Blanket `coherent handle<T>` for a derivable Value-First effect in `std` |
| 29 | `E-TYP-EXHAUSTIVENESS` | `E` | `P1.0` | `HP` | `false` | M33 | Non-exhaustive `match` or `catch` expression missing pattern arms |
| 30 | `E-TYP-UNCHECKED-OVERFLOW` | `E` | `P1.0` | `MI` | `false` | M33 | Raw wrapping/overflowing arithmetic forbidden in Zone A without `+?`/`Wrap`/`Sat` or proof |
| 31 | `E-TYP-BREAK-VAL-IN-COND-WHILE` | `E` | `P1.0` | `MA` | `false` | M34 | Valued `break expr` used inside conditional `while cond` (only `while true` produces a value) |
| 32 | `E-TYP-ARITH-UNPROVEN-OVERFLOW` | `E` | `P1.0` | `MA` | `false` | M35 | Plain `+`/`-`/`*` cannot be discharged as in-bounds by flow-sensitive SMT in path context $\Gamma$ |
| 33 | `E-TYP-EXPORT-SIG-REQUIRED` | `E` | `P1.0` | `MA` | `false` | M35 | `export` `fn`, `on`, or `effect` omits explicit return type, `! E`, or `with Eff` signature |
| 34 | `E-TYP-AMBIGUOUS-ERR-LIFT` | `E` | `P1.0` | `Man` | `false` | M35 | Error value `e` lifts ambiguously into multiple arms of `! E1 \| E2` via `Into` |
| 35 | `E-TYP-STATE-FIELD-UNAVAILABLE` | `E` | `P2.5` | `Man` | `false` | M35 | Direct state-field projection `d.field` accessed when `field` is absent from current state(s) of `D<S>` |
| 36 | `E-TYP-AMBIGUOUS-VARIANT` | `E` | `P1.0` | `Man` | `false` | M35 | Dot-shorthand `.Variant` lacks contextual expected type to resolve nominal sum type |
| 37 | `E-TYP-CHECKED-OP-OUTSIDE-RESULT` | `E` | `P1.0` | `MA` | `false` | M35 | Checked operator `+?`/`-?`/`*?` used without `! Overflow` in enclosing signature or local `catch` |
| 38 | `E-TYP-ERR-UNION-NON-WIRE` | `E` | `P1.0` | `Man` | `false` | M35 | Non-`Codec` or non-error type placed inside structural error union `! E1 \| E2` |
| 39 | `E-TYP-DIM-MISMATCH` | `E` | `P1.0` | `Man` | `false` | M35 | Incompatible SI physical/dimensional exponents or illegal affine-point addition (`WallTime + WallTime`) |
| 40 | `E-TYP-IDX-BOUNDS-UNPROVEN` | `E` | `P1.0` | `MI` | `false` | M35 | Static dependent/linear-length index or slice bound `xs[i]` unproven in `QF_LIA` |
| 41 | `E-TYP-IMPURE-MATCH-GUARD` | `E` | `P1.0` | `Man` | `false` | M35 | `match` arm `when` guard invokes an effectful or mutating operation |
| 42 | `E-TYP-WHEN-ELSE-NON-DIVERGING` | `E` | `P1.0` | `Man` | `false` | M35 | Refutable `let pat = expr else { ... }` fallback block does not diverge (`Never`) |

### 2.4 Namespace 4: `E-STATE-*` — First-Class Typestate & `StaleView` Lifecycle (`P2.5`, 6 Codes)

| # | Code ID | Sev | Pass | Patch | `SI` | Orig | Summary Trigger |
| :-: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| 43 | `E-STATE-INVALID-CALL` | `E` | `P2.5` | `Man` | `false` | M33 | `on` transition called on incompatible static typestate `D<S>` |
| 44 | `E-STATE-UNREACHABLE` | `E` | `P2.5` | `Man` | `false` | M33 | Declared `states` node unreachable from `init` in $O(V+E)$ DAG check |
| 45 | `E-STATE-DEAD-END` | `E` | `P2.5` | `Man` | `false` | M33 | Non-terminal `states` node has zero outgoing `on` transitions |
| 46 | `E-STATE-PAYLOAD-MISMATCH` | `E` | `P2.5` | `Man` | `false` | M33 | State transition payload fields missing, mistyped, or outside multi-source intersection |
| 47 | `E-STATE-STALE-ACROSS-YIELD` | `E` | `P2.5` | `Man` | `false` | M34 | Calling `on` transition or mutating `StaleView<D<S>>` after a `PersistedCps` yield |
| 48 | `E-STATE-STALE-CONSUMED` | `E` | `P2.5` | `Man` | `false` | M36 | Reusing a `StaleView<D<S>>` after linear consumption by `D.reenter<Target>(stale)` |

### 2.5 Namespace 5: `E-EFF-*` — Algebraic Effects, Tenant Brands & 3-Zone Seams (`P2.0` / `P3.0`, 8 Codes)

| # | Code ID | Sev | Pass | Patch | `SI` | Orig | Summary Trigger |
| :-: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| 49 | `E-EFF-SHADOWED-TENANT` | `E` | `P2.0` | `Man` | `true` | M33 | Nested `Tenant` handler installed when `Tenant ∈ Δ` |
| 50 | `E-EFF-TENANT-BRAND-MISMATCH` | `E` | `P2.0` | `Man` | `true` | M33 | Rank-2 tenant brand `'t` escapes lexical scope or crosses tenant boundaries |
| 51 | `E-EFF-ROLE-ESCALATION` | `E` | `P2.0` | `Man` | `true` | M33 | Covariant `Session<out Role>` widened to higher privilege |
| 52 | `E-EFF-CPS-IN-NONCPS` | `E` | `P2.0` | `Man` | `false` | M33 | Resumable/CPS effect (`Retry`, `timeout`, yield) inside `!CPS` (`Db.tx`) |
| 53 | `E-EFF-UNHANDLED` | `E` | `P2.0` | `MI` | `false` | M33 | Effect invoked without `with` declaration or enclosing handler |
| 54 | `E-EFF-ZONE-A-VIOLATION` | `E` | `P3.0` | `Man` | `true` | M33 | Zone B/C effect or non-determinism used inside Zone A `core_m0` |
| 55 | `E-EFF-CRON-UTC-RECURRENCE` | `E` | `P3.0` | `MI` | `false` | M33 | `std.cron` recurrence anchored to `WallTime`/UTC instead of `(CivilRecurrence, TzId)` |
| 56 | `E-EFF-RECURSIVE-ROW` | `E` | `P2.0` | `Man` | `false` | M35 | Cyclic/infinite effect row equation during private-helper row inference |

### 2.6 Namespace 6: `E-MVS-*` & `E-MEM-*` — MVS-2A Ownership, Leases & Zone A Memory (`P4`, 7 Codes)

| # | Code ID | Sev | Pass | Patch | `SI` | Orig | Summary Trigger |
| :-: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| 57 | `E-MVS-ALIAS-INDEX` | `E` | `P4` | `Man` | `false` | M33 | Unproven disjoint mutable indexing `f(var xs[i], var xs[j])` |
| 58 | `E-MVS-VAR-ESCAPE` | `E` | `P4` | `Man` | `false` | M33 | Mutable `var` reference or capture escapes lexical scope or crosses CPS yield |
| 59 | `E-MVS-PARALLEL-VAR-RACE` | `E` | `P4` | `Man` | `true` | M33 | Conflicting `var` access across `parallel` branches |
| 60 | `E-MVS-SELF-ALIAS` | `E` | `P4` | `Man` | `false` | M36 | Same `var` binding aliased as both method receiver and explicit `var` argument (e.g., `book.apply(var book, x)`) |
| 61 | `E-MEM-LINEAR-SPLIT` | `E` | `P4` | `Man` | `true` | M33 | `OneShotLease` or `DurableLease` duplicated, dropped, or unevenly consumed |
| 62 | `E-MEM-ZONE-A-HEAP` | `E` | `P4` | `MI` | `false` | M33 | Unbounded heap collection (`Vec`/`Map`/`Text`) in Zone A `core_m0` |
| 63 | `E-MEM-STACK-BOUND` | `E` | `P4` | `Man` | `true` | M33 | Static Zone A `step` stack exceeds `max_step_stack_bytes` / `thread_stack / 4` |

### 2.7 Namespace 7: `E-REC-*` — Failure, Recovery, Retry & Saga Algebra (`P3.0`, 5 Codes)

| # | Code ID | Sev | Pass | Patch | `SI` | Orig | Summary Trigger |
| :-: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| 64 | `E-REC-RETRY-NON-IDEMPOTENT` | `E` | `P3.0` | `Man` | `true` | M33 | `Retry` wraps an `OpaqueNonIdem` / `OpaqueNonIdempotentE2` effect |
| 65 | `E-REC-COMPENSATE-NON-IDEMPOTENT` | `E` | `P3.0` | `Man` | `true` | M33 | `compensate` block invokes an `OpaqueNonIdem` effect |
| 66 | `E-REC-COMPENSATE-EXCEEDS-BUDGET` | `E` | `P3.0` | `Man` | `false` | M33 | Static saga compensation depth exceeds `max_compensate_frames` or loops unboundedly |
| 67 | `E-REC-CATCH-HALT` | `E` | `P3.0` | `Man` | `true` | M33 | `catch` attempts to intercept or suppress a fatal `Halt(h)` outcome |
| 68 | `E-REC-COMPENSATE-IN-TX` | `E` | `P3.0` | `Man` | `true` | M34 | Registering `compensate` lexically inside `with Db.tx(...)` (`IDEMP-2` breach) |

### 2.8 Namespace 8: `E-VER-*` & `E-SPEC-*` — Formal Verification, `spec` Laws & Wall 2 (`P6` / `P8`, 10 Codes — 100% `spec_immutable: true`)

| # | Code ID | Sev | Pass | Patch | `SI` | Orig | Summary Trigger |
| :-: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| 69 | `E-VER-ASSUMPTION-WEAKER-THAN-PROOF` | `E` | `P6` | `Man` | `true` | M33 | `by smt`/`by induction` imports a `by dst` or `by trust` lemma (Evidence Lattice breach) |
| 70 | `E-VER-WALL2-REJECT` | `E` | `P8` | `Man` | `true` | M33 | Wall 2 (`gift-verifier`, `{syn, sha2}`) rejects `GFC1 v2` certificate or `core_m0` bundle |
| 71 | `E-VER-TRUST-EXPIRED` | `E` | `P6` | `Man` | `true` | M33 | `by trust(..., expires)` date has elapsed in CI/release build |
| 72 | `E-VER-SPEC-FALSIFIED` | `E` | `P6` | `Man` | `true` | M33 | SMT solver refutes `spec` clause with concrete MARCO MUS counterexample |
| 73 | `E-VER-TIMEOUT-UNRESCUED` | `E` | `P6` | `Man` | `true` | M33 | SMT solver times out without discharging VC or rescue strategy |
| 74 | `E-VER-CONSERVATION-VIOLATED` | `E` | `P6` | `Man` | `true` | M35 | `conserves` ledger/resource law violated across transition with MARCO MUS witness |
| 75 | `E-VER-LIVENESS-RANK-STALL` | `E` | `P6` | `Man` | `true` | M35 | `by rank(expr)` fails strict well-founded decrease on loop/transition |
| 76 | `E-VER-SYNTHESIS-EXHAUSTED` | `E` | `P6` | `Man` | `true` | M35 | Spacer CHC / CEGIS invariant synthesis exhausted budget without inductive invariant |
| 77 | `E-SPEC-INVALID-OLD` | `E` | `P6` | `Man` | `true` | M36 | `old(expr)` used outside `on` transition postcondition, nested `old(old(...))`, or applied to effectful expression |
| 78 | `E-SPEC-TRUST-INCOMPLETE` | `E` | `P6` | `Man` | `true` | M35 | `by trust(...)` omits mandatory `reason`, `owner`, or ISO-8601 `expires` field |

### 2.9 Namespace 9: `E-WIRE-*` — Wire Tags, `schema.lock` & Rolling Evolution (`P3.0` / `P7`, 4 Codes)

| # | Code ID | Sev | Pass | Patch | `SI` | Orig | Summary Trigger |
| :-: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| 79 | `E-WIRE-SCHEMA-DRIFT` | `E` | `P3.0` | `Man` | `true` | M33 | Persisted `type`/`design` breaks compatibility with `schema.lock` / `GFI1 v2` |
| 80 | `E-WIRE-TAG-COLLISION` | `E` | `P3.0` | `Man` | `true` | M33 | Duplicate `#N` tag or Tier-2 `BLAKE3` `wire_name` hash in same record/sum |
| 81 | `E-WIRE-TOMBSTONE-REUSE` | `E` | `P3.0` | `Man` | `true` | M33 | New field or variant reuses a tombstoned `#N` tag or `wire_name` |
| 82 | `E-WIRE-STATE-EVOLUTION-BREAK` | `E` | `P3.0` | `Man` | `true` | M34 | Removing or narrowing a `states` node held by live `GSP2` checkpoints without `SchemaLens` |

### 2.10 Namespace 10: `E-SEC-*`, `E-IFC-*` & `E-REFLECT-*` — Security, Mode 3 IFC & Comptime Reflection (`P3.0` / `P3.75`, 8 Codes)

| # | Code ID | Sev | Pass | Patch | `SI` | Orig | Summary Trigger |
| :-: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| 83 | `E-SEC-DEP-EFFECT-ESCALATION` | `E` | `P3.0` | `Man` | `true` | M33 | Dependency requests effect outside `gift.toml` supply-chain effect budget |
| 84 | `E-SEC-SECRET-BRANCH` | `E` | `P3.0` | `Man` | `true` | M33 | Control-flow branch, index, or variable-time op on `Secret<T>` |
| 85 | `E-IFC-SECRET-LEAK` | `E` | `P3.0` | `Man` | `true` | M33 | `Secret<T>` or `SealedPii` flows into public sink (`Display`/`Codec`/`ObsSafe`/`reflect`) |
| 86 | `E-IFC-SECRET-SIZE-LEAK` | `E` | `P3.75` | `Man` | `true` | M34 | Querying `size_of`/`layout_of` on `Secret<T>` outside `std.crypto` |
| 87 | `E-SEC-UNTRUSTED-SINK` | `E` | `P3.0` | `Man` | `true` | M33 | `Untrusted<T>` or `StaleView<T>` crosses into Zone A/SQL without `TaintGate` |
| 88 | `E-REFLECT-OPAQUE-TYPE` | `E` | `P3.75` | `Man` | `true` | M33 | `std.reflect` inspects fields/variants of an `opaque` type across module boundary |
| 89 | `E-REFLECT-RUNTIME-ESCAPE` | `E` | `P3.75` | `Man` | `false` | M33 | `std.reflect` called outside `const` or `TypeInfo` escapes to runtime |
| 90 | `E-REFLECT-CONST-FUEL-EXCEEDED` | `E` | `P3.75` | `Man` | `false` | M33 | `P3.75` `const` evaluation exceeds `gift-vm` Role 4 fuel/arena budget or purity |

### 2.11 Namespace 11: `W-*` — First-Class Actionable Warnings (`P0.5`–`P6`, 15 Codes)

| # | Code ID | Sev | Pass | Patch | `SI` | Orig | Summary Trigger |
| :-: | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| 91 | `W-MEM-COW-QUADRATIC` | `W` | `P4` | `MI` | `false` | M33 | Shared `CowArc` mutated inside loop causing $O(N^2)$ cloning |
| 92 | `W-IDEMP-MISSING` | `W` | `P3.0` | `HP` | `false` | M33 | `with Db.tx` in durable/API workflow omits `idempotency: key` |
| 93 | `W-SPEC-TRUST-EXPIRING-SOON` | `W` | `P6` | `Man` | `true` | M33 | `by trust(..., expires)` expires within 14 days |
| 94 | `W-MEM-STEP-STACK-HIGH` | `W` | `P4` | `Man` | `false` | M33 | Zone A `step` static stack exceeds `warn_step_stack_ratio` (75%) |
| 95 | `W-EFF-CPS-FRAME-LARGE` | `W` | `P4` | `Man` | `false` | M33 | `PersistedCps<S>` checkpoint frame exceeds `warn_cps_frame_bytes` (64 KiB) |
| 96 | `W-CODEGEN-MONO-BLOAT` | `W` | `P3.5` | `Man` | `false` | M33 | Generic function exceeds 32 monomorphized instances |
| 97 | `W-DEPRECATED` | `W` | `P3.0` | `Man` | `false` | M33 | Reference to item annotated with `/// Deprecated(since = "...")` |
| 98 | `W-DOC-BROKEN-LINK` | `W` | `P5` | `Man` | `false` | M33 | Broken intra-doc link or undocumented `export` item in `gift doc` |
| 99 | `W-STATE-VACUOUS-TRANSITION` | `W` | `P6` | `Man` | `false` | M34 | `P6` proves `UNSAT(state_inv(S1) && guard)` on an `on` transition edge |
| 100 | `W-FMT-REDUNDANT-BY-SMT` | `W` | `P6` | `MA` | `false` | M35 | Explicit `by smt` suffix written on a `spec` clause where `by smt` is the default (`F6`) |
| 101 | `W-SYN-UNUSED-IMPORT` | `W` | `P1.0` | `MA` | `false` | M35 | Imported symbol in `use` declaration is never referenced in the module |
| 102 | `W-SPEC-REDUNDANT-CHECKED-OP` | `W` | `P6` | `MA` | `false` | M35 | Checked `+?`/`-?`/`*?` used where flow-SMT already proves bounds safety in $\Gamma$ |
| 103 | `W-TYP-UNREACHABLE-ARM` | `W` | `P1.0` | `MA` | `false` | M35 | Redundant or shadowed arm in `match` or `catch` expression |
| 104 | `W-VER-HINT-CACHE-MISS` | `W` | `P6` | `Man` | `false` | M35 | `GFC1` / Spacer proof hint cache miss triggering cold invariant re-synthesis |
| 105 | `W-STY-FILE-ORDER` | `W` | `P0.5` | `Man` | `false` | M36 | Top-level items deviate from advisory 7-section Museum File Order (`F10`) |

---

## 3. Normative Specifications for M34 Closure (#66–#72) & All Key M35/M36 Codes

> Every M33 code (#1–#65 minus tombstoned `E-SYN-POST-ARROW-WITH`) retains its full normative body from `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` unchanged. Below are the complete normative specifications for the 7 M34 closure codes plus the headline M35/M36 codes.

### 3.1 `E-SYN-PRE-ARROW-WITH` *(replaces tombstoned `E-SYN-POST-ARROW-WITH`)*
- **Pass**: `P0.5` | **Patch**: `MachineApplicable` | **`spec_immutable`**: `false`
- **Trigger**: Placing `with EffectRow` *before* `-> ReturnType` in `fn`, `on`, or `effect` signatures. M35/M36 locked Return-First order: `Params -> ReturnType (! ErrorUnion)? [from S1 -> S2] [with EffectRow]`.
- **Failing**: `fn charge(amt: Int) with Payments -> TxId ! PayErr { ... }`
- **Auto-Fix**: Relocate `with Payments` immediately after `-> TxId ! PayErr`: `fn charge(amt: Int) -> TxId ! PayErr with Payments { ... }`.

### 3.2 `E-SYN-NESTED-PLACEHOLDER` & `E-SYN-VAR-IN-PLACEHOLDER`
- **Pass**: `P0.5` | **Patch**: `MachineApplicable` | **`spec_immutable`**: `false`
- **Trigger**:
  - `E-SYN-NESTED-PLACEHOLDER`: A 1-level `_` placeholder appears inside an inner call that itself defines a `_` placeholder (e.g., `rows |> map(_.items |> filter(_.qty > 0))`).
  - `E-SYN-VAR-IN-PLACEHOLDER`: `var _` or mutable assignment `_.x = 1` inside a placeholder lambda (placeholders are strictly read-only expressions).
- **Auto-Fix**: Expand the outer (or mutating) placeholder to an explicit Pratt lambda (`r => r.items |> filter(_.qty > 0)`).

### 3.3 `E-SYN-VAR-ON-PURE-RECORD`
- **Pass**: `P0.5` | **Patch**: `MachineApplicable` | **`spec_immutable`**: `false`
- **Trigger**: Declaring `var` on a field inside a pure value `type` record (`type OrderSlot = { var qty: U64 }`). Under MVS-2A, mutability of value records is a property of the *binding* (`var slot: OrderSlot`), never the field; field-level `var` is exclusive to `design` aggregates (`RecordField` vs `DesignField`).
- **Auto-Fix**: Strip `var ` from the `type` record field (`qty: U64`).

### 3.4 `E-TYP-ARITH-UNPROVEN-OVERFLOW`
- **Pass**: `P1.0` (with `P6` flow-SMT discharge) | **Patch**: `MachineApplicable` | **`spec_immutable`**: `false`
- **Trigger**: Plain `+`, `-`, or `*` cannot be discharged as in-bounds ($\Gamma \models \text{InBounds}(\text{op}(a, b))$) in `QF_LIA`/`QF_BV` from dominating `if`/`when`/`must` guards.
- **Auto-Fix**: Offer two mechanical patches: (a) replace operator with checked `+?`/`-?`/`*?` (adding `! Overflow` if absent), or (b) wrap operands in explicit `Wrap(...)` / `Sat(...)`.

### 3.5 `E-TYP-EXPORT-SIG-REQUIRED`
- **Pass**: `P1.0` | **Patch**: `MachineApplicable` | **`spec_immutable`**: `false`
- **Trigger**: An `export fn`, `export design` `on` transition, or `effect` operation omits its return type, `! E`, or `with Eff`. Private-helper inference is strictly restricted to non-`export` `fn` items to preserve modular `GFI1 v2` interface hashing.
- **Auto-Fix**: Materialize the compiler-inferred principal signature directly onto the `export` declaration.

### 3.6 `E-TYP-AMBIGUOUS-ERR-LIFT`
- **Pass**: `P1.0` | **Patch**: `Manual` | **`spec_immutable`**: `false`
- **Trigger**: Propagating an error `e: E0` via `?` into `! E1 | E2` when both `Into<E0, E1>` and `Into<E0, E2>` exist in scope without a direct identity match ($E_0 \notin \{E_1, E_2\}$).
- **Remediation**: Disambiguate with `catch e => fail E1.from(e)` or add `E0` directly to the ACI error union `! E0 | E1 | E2`.

### 3.7 `E-TYP-STATE-FIELD-UNAVAILABLE`
- **Pass**: `P2.5` | **Patch**: `Manual` | **`spec_immutable`**: `false`
- **Trigger**: Direct state-indexed field projection `d.paid_at` on `d: Order<S>` where `paid_at` is not present in every state of the state set `S` (e.g., `S = Paid | Refunded` or existential `Order<*>`).
- **Remediation**: Narrow `d` via `match d { o is .Paid => o.paid_at, ... }` before projecting state-specific fields.

### 3.8 `E-MVS-SELF-ALIAS`
- **Pass**: `P4` | **Patch**: `Manual` | **`spec_immutable`**: `false`
- **Trigger**: Passing the same mutable `var` binding simultaneously as a mutating method receiver (`var self`) and an explicit `var` argument (e.g., `book.apply_fx_leg(var book, leg)`), violating MVS-2A exclusive mutable access.
- **Remediation**: Use either receiver syntax `book.apply_fx_leg(leg)` or UFCS `TreasuryBook.apply_fx_leg(var book, leg)` — never both.

### 3.9 `E-STATE-STALE-CONSUMED` & `E-STATE-STALE-ACROSS-YIELD`
- **Pass**: `P2.5` | **Patch**: `Manual` | **`spec_immutable`**: `false`
- **Trigger**:
  - `E-STATE-STALE-ACROSS-YIELD` (M34 #66): Calling `on` transition on `order` after a `PersistedCps` suspension point where `order` decayed to `StaleView<Order<S>>`.
  - `E-STATE-STALE-CONSUMED` (M36): Reusing `order: StaleView<Order<S>>` after it was linearly consumed by `Order.reenter<S>(order)`.
- **Remediation**: Call `var fresh = Order.reenter<S>(order)?` exactly once after each CPS suspension and invoke subsequent transitions on `fresh`.

### 3.10 `E-SPEC-INVALID-OLD`
- **Pass**: `P6` | **Patch**: `Manual` | **`spec_immutable`**: `true`
- **Trigger**: Using `old(expr)` (a) outside an `on` transition postcondition / `conserves` / `ensures` context, (b) nested inside another `old(...)`, or (c) wrapping an effectful or non-state expression.
- **Remediation**: Restrict `old(...)` to pure pre-state `design` field expressions inside transition-scoped `spec` clauses.

### 3.11 Remaining M34 Closure Codes (`#67`–`#72`)
- **`E-WIRE-STATE-EVOLUTION-BREAK`** (`P3.0`, `Manual`, `spec_immutable: true`): Removing or narrowing a `states` node still referenced by live `GSP2` checkpoints without a registered `coherent handle for SchemaLens<Old, New>`.
- **`E-IFC-SECRET-SIZE-LEAK`** (`P3.75`, `Manual`, `spec_immutable: true`): Calling `std.reflect.size_of<Secret<T>>()` or `layout_of` outside `std.crypto`, preventing side-channel length oracle leaks.
- **`E-REC-COMPENSATE-IN-TX`** (`P3.0`, `Manual`, `spec_immutable: true`): Registering `compensate { ... }` lexically inside `with Db.tx(...)` (`IDEMP-2`: compensations must wrap *outside* local ACID transactions).
- **`E-SYN-VAR-ARG-NOT-PLACE`** (`P0.5`, `MachineApplicable`, `spec_immutable: false`): Call-site `var` applied to a temporary/rvalue (`f(var (a + 1))`); auto-fix binds a `var tmp = ...` or strips `var` if parameter is immutable.
- **`E-TYP-BREAK-VAL-IN-COND-WHILE`** (`P1.0`, `MachineApplicable`, `spec_immutable: false`): `break expr` inside `while cond { ... }` where loop may exit normally without producing a value; auto-fix rewrites to `while true { if !cond { break None }; ... }`.
- **`W-STATE-VACUOUS-TRANSITION`** (`P6`, `Manual`, `spec_immutable: false`): `P6` proves `UNSAT(state_inv(S1) && when_guard)` on an `on` transition, indicating dead business logic.

### 3.12 `W-FMT-REDUNDANT-BY-SMT` & `W-SYN-UNUSED-IMPORT`
- **`W-FMT-REDUNDANT-BY-SMT`** (`P6` / `gift fmt`, `MachineApplicable`, `spec_immutable: false`): Flags explicit `by smt` on any `spec` clause where `by smt` is the default evidence; auto-fix deletes ` by smt` while keeping full `Proven` `GFC1` verification mandatory.
- **`W-SYN-UNUSED-IMPORT`** (`P1.0`, `MachineApplicable`, `spec_immutable: false`): Flags unused symbols in `use` declarations; auto-fix deletes the unused item (and the entire `use` line if empty).

---

## 4. Canonical Formatter Constitution (`gift fmt` Rules `F1`–`F12`)

> **Global Defaults (`gift.toml [fmt]`)**: `max_width = 100` (Class 2 configurable default, never a hardcoded compiler ceiling), `indent_spaces = 2`, `line_ending = "lf"`, `trailing_newline = true`.  
> **Determinism & Idempotence**: For every syntactically valid `.gift` file $x$, `gift fmt` obeys $\text{fmt}(\text{fmt}(x)) = \text{fmt}(x)$ and preserves 100% of comments via lossless `TriviaMap`.

### Master Law: Zero Column Alignment & $O(1)$ Diff Locality
`gift fmt` **NEVER** inserts extra spaces to vertically align `=`, `:`, `=>`, `#N`, `{`, or trailing `//` across sibling lines. Adding a longer field name, enum variant, or type name touches **exactly 1 line** in `git diff` ($O(1)$ diff locality), eliminating merge conflicts in multi-engineer reviews.

| Rule | Scope | Canonical Normative Lock (M36) |
| :-: | :--- | :--- |
| **`F1` (`F1.b`)** | `use` Imports & Grouping | 4 blank-line-separated lexicographically sorted groups (`std.*` -> external -> workspace -> local; optional 5th `export use` group). **M35/M36 `F1.b` Relaxation**: Keep `use path.{A, B, C, ...}` on **1 single line** as long as line width `<= 100` chars (replacing M32's `>= 4` item explosion); explode to 1 item/line (+2 indent, trailing comma, sorted) ONLY when line width `> 100` chars. |
| **`F2`** | `fn` / `on` / `effect` Return-First Signature Ladder | Canonical clause order is **Return-First**: `Params -> T ! E [from S1 -> S2] [with Eff]`. When `> 100` cols, apply 4-stage ladder: (1) 1 param/line (+2, trailing `,`), `)` at base indent; (2) `-> T ! E` on its own `+2` line (break before `!` at `+4` if `> 100`); (3) `from S1 -> S2` on its own `+2` line; (4) `with Eff1 + Eff2` on its own `+2` line (sorted alphabetically, row var `..e` last; break before `+` at `+4` if `> 100`). |
| **`F3`** | Inline `with` Capability Blocks | Explode `with h1, h2, h3 {` to 1 handler/line (+2, trailing `,`) when `>= 3` handlers OR width `> 100` cols. |
| **`F4`** | `match` & `catch` Arms | Single space around `=>` (never vertically aligned). Break before `when` at `+2` if `pattern + guard > 100` cols. Multi-line expression arms always take trailing `,`; `{ ... }` block arms omit trailing `,`. |
| **`F5`** | `\|>`, `??`, `catch` Pipelines | All-or-nothing vertical break for `>= 3` `\|>` stages OR width `> 100` cols (each `\|>` on a new line at `+2`). Break before `??` or `catch` at `+2` when overflowing. |
| **`F6`** | `spec` Clauses & `by` Evidence | Multi-line clauses keep `"label":` on line 1, indent body `+2`, and place `residual`, `within`, and `by <evidence>` on their own `+2` line. `by trust(...)` ALWAYS breaks to its own `+2` line regardless of width. **Default `by smt` is elided** (`W-FMT-REDUNDANT-BY-SMT`). Break before `==>` / `<==>`. |
| **`F7`** | Records, Sums, `opaque` & `#N` Tags | Any `type` record with `#N` tags OR `>= 3` fields expands vertically (1/line, trailing `,`). `#N` sits immediately after the type and before `= default` with 1 space, never aligned. `opaque` sits on the RHS (`export type Id = opaque Str<32>`). |
| **`F8`** | `parallel` / `race` & `"""..."""` | `race` arms mirror `F4` (`match`); dedented multi-line `"""..."""` string interiors are byte-opaque to `gift fmt`. |
| **`F9`** | Vertical Rhythm | Exactly 1 blank line between top-level items and `on` transitions; 0 blank lines permitted between related 1-line `type` aliases or `spec` laws; collapse 2+ consecutive blank lines to 1. |
| **`F10`** | 7-Section Museum File Order | Advisory order (never auto-reordered by `gift fmt`; flagged by `W-STY-FILE-ORDER`): `//!` doc -> `use`/`export use` -> `type` -> `effect` -> `design` -> `fn`/`handle` -> `spec`. Inside `design`: bare fields & `#N: _` tombstones -> `states` -> `init` -> `fn` -> `on` -> inline `spec`. |
| **`F11`** | Unit States, Typestate Narrowing & Universal `spec` | Payloadless states omit empty braces: `state = .Released` (never `state = .Released {}`). `spec Name(params)` universal headers follow `F2` param wrapping when `> 100` cols. Existential typestate uses `D<*>` (never `D<_>`). |
| **`F12`** | ACI Error Unions & 1-Level `_` Lambdas | Structural error unions `! E1 \| E2 \| E3` preserve author domain ordering on single lines, or break before `\|` at `+4` when `> 100` cols (never column-aligned). Single-space around `\|`. 1-level `_` lambdas stay inline with their enclosing call (`filter(_.qty > 0)`); zero extra parens around single-expression `_`. |

### Exact Before / After Canonical `gift fmt` Verification Suite

#### `F1.b` (100-Char Single-Line Import Wrap)
```gift
// BEFORE (M32 11-line vertical explosion + unsorted):
use std.money.{
  Usd,
  Eur,
  Money,
  FxQuote,
  FxLeg,
  FxErr,
  QuoteId,
}

// AFTER (M36 F1.b — 1 line, 65 chars <= 100, lexicographically sorted):
use std.money.{Eur, FxErr, FxLeg, FxQuote, Money, QuoteId, Usd}
```

#### `F2` (Return-First Signature Ladder — Zero Column Alignment)
```gift
// BEFORE (overflows 100 cols + legacy pre-arrow `with` rejected by E-SYN-PRE-ARROW-WITH):
export fn execute_fx_settlement(escrow_id: EscrowId, book_id: Str<16>, raw_quote: Untrusted<RawFxQuote>, key: IdempotencyKey) -> SettlementReceipt ! FxErr | DbErr | EscrowDomainErr | Overflow with Clock + Db {

// AFTER (M36 F2 — Return-First 4-stage ladder, sorted effects):
export fn execute_fx_settlement(
  escrow_id: EscrowId,
  book_id: Str<16>,
  raw_quote: Untrusted<RawFxQuote>,
  key: IdempotencyKey,
)
  -> SettlementReceipt ! FxErr | DbErr | EscrowDomainErr | Overflow
  with Clock + Db {
```

#### `F4` + `F7` (Zero Column Alignment — $O(1)$ Diff Locality)
```gift
// BEFORE (column-aligned `:` and `=>` — violates Zero Column Alignment Law):
export type Receipt = {
  id:         ReceiptId #1,
  settled_at: WallTime  #2,
}
match status {
  .Paid    => handle_paid(order),
  .Pending => handle_pending(order),
}

// AFTER (M36 F4 + F7 — single space, O(1) diff locality):
export type Receipt = {
  id: ReceiptId #1,
  settled_at: WallTime #2,
}
match status {
  .Paid => handle_paid(order),
  .Pending => handle_pending(order),
}
```

#### `F6` + `F11` (Default `by smt` Elision, `by trust` Line Break, Unit State `.Released`)
```gift
// BEFORE (redundant `by smt`, inline `by trust`, empty `.Released {}` braces):
state = .Released {}
spec EscrowLaws {
  must funded_usd > Money.zero<Usd>() by smt
  must external_oracle_monotonic() by trust(reason: "Vendor SLA", owner: "treasury", expires: "2027-06-01")
}

// AFTER (M36 F6 + F11):
state = .Released
spec EscrowLaws {
  must funded_usd > Money.zero<Usd>()
  must external_oracle_monotonic()
    by trust(reason: "Vendor SLA", owner: "treasury", expires: "2027-06-01")
}
```

#### `F5` + `F12` (Pipeline Vertical Break + 1-Level `_` Lambdas + Error Union Wrapping)
```gift
// BEFORE (inline 4-stage pipeline > 100 cols):
let rows = recent_open_tickets<Postgres>(cutoff, floor) |> filter(_.status != "Closed") |> order_by(_.created_at, .Desc) |> limit(50) |> all()?

// AFTER (M36 F5 + F12):
let rows = recent_open_tickets<Postgres>(cutoff, floor)
  |> filter(_.status != "Closed")
  |> order_by(_.created_at, .Desc)
  |> limit(50)
  |> all()?
```

---

## 5. LLM / AI `gift.diag.v1` NDJSON Contract Verification

### 5.1 100% Schema Stability Guarantee (M33 -> M36)
All **105 active codes** (and all tombstoned/aliased legacy codes resolved via `gift explain`) emit strictly conforming `gift.diag.v1` NDJSON objects with **zero breaking schema changes** from M33/M34:

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://gift-lang.org/schemas/gift.diag.v1.json",
  "title": "Gift Diagnostic Wire Contract v1",
  "type": "object",
  "required": [
    "schema", "code", "severity", "pass", "title", "message",
    "primary_span", "secondary_spans", "spec_immutable",
    "applicability", "fix_edits", "counterexample", "help", "docs_url"
  ],
  "additionalProperties": false,
  "properties": {
    "schema": { "const": "gift.diag.v1" },
    "code": { "type": "string", "pattern": "^([EW]-[A-Z]{2,8}-[A-Z0-9-]+|W-DEPRECATED)$" },
    "severity": { "enum": ["error", "warning"] },
    "pass": { "enum": ["P0.0", "P0.5", "P1.0", "P1.5", "P2.0", "P2.5", "P3.0", "P3.5", "P3.75", "P4", "P5", "P6", "P7", "P8"] },
    "title": { "type": "string", "maxLength": 80 },
    "message": { "type": "string", "minLength": 1 },
    "primary_span": { "$ref": "#/$defs/Span" },
    "secondary_spans": { "type": "array", "items": { "$ref": "#/$defs/Span" } },
    "spec_immutable": { "type": "boolean" },
    "applicability": { "enum": ["MachineApplicable", "MaybeIncorrect", "HasPlaceholders", "Manual"] },
    "fix_edits": { "type": "array", "items": { "$ref": "#/$defs/TextEdit" } },
    "counterexample": { "type": ["object", "null"] },
    "help": { "type": "string", "minLength": 1 },
    "docs_url": { "type": "string", "format": "uri" }
  },
  "$defs": {
    "Span": {
      "type": "object",
      "required": ["file", "start_byte", "end_byte", "line", "col", "label"],
      "additionalProperties": false,
      "properties": {
        "file": { "type": "string" },
        "start_byte": { "type": "integer", "minimum": 0 },
        "end_byte": { "type": "integer", "minimum": 0 },
        "line": { "type": "integer", "minimum": 1 },
        "col": { "type": "integer", "minimum": 1 },
        "label": { "type": "string" }
      }
    },
    "TextEdit": {
      "type": "object",
      "required": ["file", "start_byte", "end_byte", "replacement"],
      "additionalProperties": false,
      "properties": {
        "file": { "type": "string" },
        "start_byte": { "type": "integer", "minimum": 0 },
        "end_byte": { "type": "integer", "minimum": 0 },
        "replacement": { "type": "string" }
      }
    }
  }
}
```

### 5.2 Normative AI-Harness Invariants Verified Across All 105 Codes
1. **100% `spec_immutable: true` on Verification & Spec Codes**: Every `E-VER-*` (8/8) and `E-SPEC-*` (2/2) code sets `"spec_immutable": true`, preventing LLM reward-hacking by weakening `spec` invariants.
2. **Non-Overlapping Atomic `fix_edits`**: Whenever `"applicability": "MachineApplicable"`, `fix_edits` is non-empty, sorted by `(file, start_byte)`, strictly non-overlapping, and guaranteed not to mutate any `spec` span when `"spec_immutable": true`.
3. **Zero Rust Leakage**: `primary_span.file` and `secondary_spans[*].file` always reference `.gift` paths resolved via `GFTSPAN2` (never generated `.rs` paths).

### 5.3 Representative M35/M36 `gift.diag.v1` Payloads

#### `E-TYP-ARITH-UNPROVEN-OVERFLOW` (`MachineApplicable`, `spec_immutable: false`)
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-ARITH-UNPROVEN-OVERFLOW",
  "severity": "error",
  "pass": "P1.0",
  "title": "Arithmetic overflow not discharged by flow-sensitive SMT",
  "message": "Expression `usd_nostro + leg.sold` could exceed `Money<Usd>` bounds under current path context.",
  "primary_span": { "file": "src/escrow.gift", "start_byte": 612, "end_byte": 633, "line": 24, "col": 18, "label": "overflow unproven in QF_LIA" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/escrow.gift", "start_byte": 623, "end_byte": 624, "replacement": "+?" }
  ],
  "counterexample": { "usd_nostro": "Money<Usd>.MAX", "leg.sold": "Money<Usd>.from_minor(1)" },
  "help": "Use checked `+?` (propagating `! Overflow`) or add a dominating bounds guard before `+`.",
  "docs_url": "https://gift-lang.org/errors/E-TYP-ARITH-UNPROVEN-OVERFLOW"
}
```

#### `E-SPEC-INVALID-OLD` (`Manual`, `spec_immutable: true`)
```json
{
  "schema": "gift.diag.v1",
  "code": "E-SPEC-INVALID-OLD",
  "severity": "error",
  "pass": "P6",
  "title": "Invalid use of `old(...)` in `spec` clause",
  "message": "`old(balance)` is only valid inside an `on` transition postcondition or `conserves` clause.",
  "primary_span": { "file": "src/vault.gift", "start_byte": 410, "end_byte": 422, "line": 19, "col": 10, "label": "`old(...)` not permitted in state invariant" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Express state invariants over current fields only, or move the relational check into an `on` transition `spec`.",
  "docs_url": "https://gift-lang.org/errors/E-SPEC-INVALID-OLD"
}
```

#### `W-FMT-REDUNDANT-BY-SMT` (`MachineApplicable`, `spec_immutable: false`)
```json
{
  "schema": "gift.diag.v1",
  "code": "W-FMT-REDUNDANT-BY-SMT",
  "severity": "warning",
  "pass": "P6",
  "title": "Redundant default `by smt` evidence tag",
  "message": "`by smt` is the default verification engine for `spec` clauses and should be omitted per `gift fmt` F6.",
  "primary_span": { "file": "src/escrow.gift", "start_byte": 982, "end_byte": 989, "line": 41, "col": 44, "label": "omit default `by smt`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/escrow.gift", "start_byte": 982, "end_byte": 989, "replacement": "" }
  ],
  "counterexample": null,
  "help": "Remove `by smt`; full `Proven` SMT verification remains active by default.",
  "docs_url": "https://gift-lang.org/errors/W-FMT-REDUNDANT-BY-SMT"
}
```

---

## Appendix A: M1–M36 Tombstone & Legacy/Draft Alias Ledger

Every superseded pre-v1.0 code and ad-hoc M35 draft alias is permanently mapped below so `gift explain <LEGACY_CODE>` resolves transparently with zero silent breakage.

| Legacy / Draft Code | Origin | Canonical M36 Code ID | Disposition |
| :--- | :---: | :--- | :--- |
| `E-SYN-POST-ARROW-WITH` | M33–M34 | `E-SYN-PRE-ARROW-WITH` | **Tombstoned** (M35/M36 locked Return-First `-> T ! E with Eff`; old ID never reused) |
| `E-SYN-NO-AT-ATTRS` | M29–M30 | `E-LEX-NO-AT` | Consolidated into `E-LEX-*` (`P0.0`) |
| `E-SYN-NO-PIPE-LAMBDA` | M30 | `E-SYN-NO-PIPE-CLOSURE` | Consolidated into `E-SYN-*` (`P0.5`) |
| `E-MVS-MISSING-CALLSITE-VAR` | M32 | `E-SYN-CALLSITE-VAR-REQUIRED` | Consolidated into `E-SYN-*` (`P0.5`) |
| `E-COH-ORPHAN` | M23/M35 | `E-TYP-ORPHAN` | Consolidated into `E-TYP-*` (`P1.5`) |
| `E-COH-OVERLAP` | M23/M35 | `E-TYP-OVERLAP` | Consolidated into `E-TYP-*` (`P1.5`) |
| `E-DRV-SUPER-MISMATCH` | M23 | `E-TYP-DRV-SUPER-MISMATCH` | Consolidated into `E-TYP-*` (`P1.5`) |
| `E-STD-DERIVABLE-BLANKET` | M23 | `E-TYP-DERIVABLE-BLANKET` | Consolidated into `E-TYP-*` (`P1.5`) |
| `E-CRON-UTC-RECURRENCE` | M26 | `E-EFF-CRON-UTC-RECURRENCE` | Consolidated into `E-EFF-*` (`P3.0`) |
| `W-MEM-001` | M20–M21 | `W-MEM-COW-QUADRATIC` | Renamed to semantic ID (`P4`) |
| `W-DOC-001` / `W-DOC-002` | M20 | `W-DOC-BROKEN-LINK` | Unified into single semantic warning (`P5`) |
| `E-SYN-MISSING-EXPORT-SIG` | M35 draft | `E-TYP-EXPORT-SIG-REQUIRED` | Consolidated into `E-TYP-*` (`P1.0`) |
| `E-SYN-AMBIGUOUS-PLACEHOLDER` | M35 draft | `E-SYN-NESTED-PLACEHOLDER` | Consolidated into `E-SYN-*` (`P0.5`) |
| `E-TYP-FIELD-NOT-IN-STATE` | M35 (Doc 33) | `E-TYP-STATE-FIELD-UNAVAILABLE` | Consolidated into `E-TYP-*` (`P2.5`) |
| `E-TYP-NON-EXHAUSTIVE-MATCH` | M35 (Doc 33) | `E-TYP-EXHAUSTIVENESS` | Consolidated into `E-TYP-*` (`P1.0`) |
| `E-DIM-MISMATCH` / `E-DIM-AFFINE-ADD` | M35 (Doc 31) | `E-TYP-DIM-MISMATCH` | Consolidated into `E-TYP-*` (`P1.0`) |
| `E-IDX-BOUNDS-UNPROVEN` / `E-TYP-LENGTH-BOUND-UNPROVEN` | M35 (Doc 31) | `E-TYP-IDX-BOUNDS-UNPROVEN` | Consolidated into `E-TYP-*` (`P1.0`) |
| `E-STATE-STALE-MUTATION` | M35 (Doc 33) | `E-STATE-STALE-ACROSS-YIELD` | Consolidated into `E-STATE-*` (`P2.5`) |
| `E-EFF-TENANT-ESCAPE` | M35 (Doc 30) | `E-EFF-TENANT-BRAND-MISMATCH` | Consolidated into `E-EFF-*` (`P2.0`) |
| `E-EFF-ZONE-VIOLATION` | M35 (Doc 30) | `E-EFF-ZONE-A-VIOLATION` | Consolidated into `E-EFF-*` (`P3.0`) |
| `E-SPEC-TRUST-EXPIRED` | M35 (Doc 32) | `E-VER-TRUST-EXPIRED` | Consolidated into `E-VER-*` (`P6`) |
| `E-VER-SPEC-VIOLATION` | M35 draft | `E-VER-SPEC-FALSIFIED` | Consolidated into `E-VER-*` (`P6`) |
| `E-VER-TIMEOUT` / `E-VER-TIMEOUT-UNPROVEN` | M35 draft | `E-VER-TIMEOUT-UNRESCUED` | Consolidated into `E-VER-*` (`P6`) |
| `E-TCB-UNPROVEN-ARITH` / `E-TCB-UNKNOWN-OPCODE` | M35 (Doc 29/35) | `E-VER-WALL2-REJECT` | Consolidated into `E-VER-*` (`P8` Wall 2) |
| `W-TYP-UNREACHABLE-CATCH-ARM` | M35 (Doc 30) | `W-TYP-UNREACHABLE-ARM` | Consolidated into `W-TYP-*` (`P1.0`) |
| `E-ZON-ALLOC-IN-ZONE-A` | M35 draft | `E-MEM-ZONE-A-HEAP` | Consolidated into `E-MEM-*` (`P4`) |
