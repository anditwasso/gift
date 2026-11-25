# Gift v1.0 Master Architecture Decision Record (ADR) Encyclopedia
## Part 7: M36 Grammar, Lexer Continuation, Semantic Rule & Formal Orchestrator Locks (ADR-053 – ADR-062)

**Document Status:** Architecture-Frozen, Adversarially Hardened Single Source of Truth (SSOT)  
**Spec Coverage:** Milestone 36 Grammar & Semantic Rule Reconciliation (closing all M33–M35 cross-document grammar, continuation, dataflow, placeholder, typestate, and verification-boundary drifts)  
**Scope:** Pure Design Documentation (Zero Rust Implementation) — Virtual Semicolon (`Semi`) & Multiline Continuation Rules, Unified Return-First Signature Ladder & Left-Aligned `opaque`, `NamedArg` Colon `:` Unification, `RecordMember` vs. `DesignField` MVS-2A Split, Canonical Sorted ACI Error-Union ABI Hashing & `catch` Disambiguation, Flow-Sensitive Path-Fact ($\Phi$) Gen/Kill Rules, Single-Parameter Repeated-Use 1-Level `_` Placeholders, `Design.reenter<S>` Linear `StaleView` Consumption & `Design<*>` Existential Wildcard, Universal `spec Name(params)` & Default `by smt` Elision, and the 6-Engine Untrusted Formal Verification Orchestrator Boundary  
**Companion Specifications:** `00_SUPREME_AUDIT_CONSTITUTION.md`, `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`, `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md`, `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `24_GOD_TIER_END_TO_END_MASTERPIECES_M33.md`, `29_PARETO_ZERO_BOILERPLATE_REFINEMENT_AND_ARITHMETIC.md`, `30_PARETO_BIDIRECTIONAL_INFERENCE_AND_ERROR_EFFECT_ELISION.md`, `33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md`, `35_PARETO_FORMAL_POWER_FRONTIER_NONLINEAR_LIVENESS_CONCURRENCY.md`, `36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md`, `APPENDIX_A_FROZEN_EBNF.ebnf`, `APPENDIX_B_GIFT_TOML_LIMITS.toml`, `ADR_PART1..PART6`

---

## Executive Index of Part 7 Decisions

| ADR ID | Decision Title | Core Locked Invariant | Primary Milestone Locks |
| :--- | :--- | :--- | :--- |
| **ADR-053** | Virtual Semicolon (`Semi`) & Multiline Continuation Rules | Two-sided token-boundary `Semi` insertion (`PrevToken` $\times$ `NextToken` across `\n`); leading `\|>`, `.`, `?`, `catch`, `else` always continue; leading unary-ambiguous `-`, `!`, `(`, `[` never glue across `\n`; same-line-or-delimited `return`/`break`/`continue` with `W-SYN-RETURN-NEWLINE` | M30, M32, M36 (`APPENDIX_A`) |
| **ADR-054** | Unified Return-First Signature Ladder (`-> T ! E with Eff`) & Left-Aligned `export type T = opaque U` | Single canonical order `Params -> T ! E [from S1 -> S2] [with Eff]` across `fn`, `effect`, `on`, and `fn` types (superseding M20/M30 pre-arrow `with`); left-aligned `TypeBody ::= "opaque" TypeRef` (`export type T = opaque U`); 100% LL(1) disjoint | M35 (`36_...md`), M36 (`APPENDIX_A`) |
| **ADR-055** | `NamedArg` Colon `:` Unification vs. `=` | Universal `Arg ::= (LowerIdent ":")? ("var" PlaceExpr \| Expr)` across calls, `Db.tx(idempotency:)`, `parallel(...)`, `simulate(...)`, and `by dst/trust(...)`; bans `=` named args (`E-SYN-NAMED-ARG-COLON`), closing `APPENDIX_A` vs. stdlib/Masterpiece drift | M33, M35, M36 (`APPENDIX_A`) |
| **ADR-056** | Structural Splitting of `RecordMember` (Pure `type`, No `var`) vs. `DesignField` (`var` Allowed in `design`) | Mutability of pure `type` records belongs strictly to the outer binding (`var r: R`) under MVS-2A (`E-SYN-VAR-IN-PURE-TYPE`); field-level `var` is exclusive to `design` where bare fields enforce Tony Hoare's Structural Frame Law (`f' == f`) | M32, M35 (`36_...md`), M36 |
| **ADR-057** | Canonical Sorted ABI Hashing & Disambiguation of Anonymous ACI Error Unions (`! E1 \| E2`) | Canonical `TypeId`-sorted `nf(E)` with `GFI1 v2` `TAG_ERR_UNION = 0x09` order-invariant SHA-256 (`type_effect_hash`); `P7` `#[repr(u8)] __GiftErrU_<blake3_12hex>`; `!Persist`/`!Codec` ban (`E-TYP-ERR-UNION-NON-WIRE`); `[T-CATCH-NARROW]` set-difference + `.Variant` disambiguation + `E-SYN-TRY-THEN-CATCH` | M35 (`30_...md`, `36_...md`), M36 |
| **ADR-058** | Flow-Sensitive Path-Fact ($\Phi$) Gen/Kill Rules Across `var` Mutation, Loops & `PersistedCps` Yields | SSA-versioned $\Phi$ equations: `var` mutation advances $x^{(v)} \to x^{(v+1)}$ (killing current alias, keeping history); loops havoc `Mod(L)` unless proven inductive (bounds/Spacer CHC); `PersistedCps` yields kill live persistent-DB state facts (`StaleView<D<S>>`) while keeping immutable snapshot facts | M35 (`29_...md`, `33_...md`), M36 |
| **ADR-059** | Single-Parameter Repeated-Use Semantics for 1-Level `_` Placeholders | Resolves Doc 33 vs. Doc 36 contradiction: all depth-1 transparent `_` occurrences in an `ArgScope` bind to one `__arg` (`_.a - _.b` legal); nested `foo(bar(_))` (`E-SYN-NESTED-PLACEHOLDER`), multi-param `_ + _` (`E-SYN-MULTI-PLACEHOLDER`), and control blocks (`E-SYN-PLACEHOLDER-CONTROL-BARRIER`) statically banned | M35 (`33_...md`, `36_...md`, `ADR-051`), M36 |
| **ADR-060** | `Design.reenter<S>(stale)` Linear `StaleView` Consumption & `Design<*>` Existential Wildcard (`*` vs. `_`) | `Design.reenter<S>(stale)` linearly consumes `StaleView<Design<*>>` inside `!CPS Db.tx` (verifying `CpsTenantHeader` MAC + `(state_tag, version)` under `FOR UPDATE`, eliminating ID-mismatch bugs); `Design<*>` exclusively denotes existential typestate (freeing `_` for holes/wildcards/tombstones/lambdas) | M33 (`ADR-044`), M35 (`36_...md`), M36 |
| **ADR-061** | Universal `spec Name(params)` Bindings & Default `by smt` Elision Without Evidence-Lattice Weakening | `SpecDecl ::= "spec" Ident ("(" ParamList? ")")? (("for" \| "on") Path)? "{" SpecClause* "}"` deletes dummy `fn -> Bool { true }` scope hacks; omitted `by ...` defaults strictly to `Evidence::Proven` (`by smt`); redundant bare `by smt` triggers `W-FMT-REDUNDANT-BY-SMT` with zero Law 13 weakening | M30, M35 (`36_...md`), M36 |
| **ADR-062** | 6-Engine Untrusted Formal Verification Orchestrator Boundary (Honest `Proven` vs. `Dst` Split) | Wall 1's 6 engines (Tier 1 `<5ms`, `cvc5`+`carcara`, `z3`+`Spacer`, `PolyCone`+`IntervalCert`, `2x–4x` Self-Comp, `WF1`) compile to closed `GFC1 v2` (`0x01..0x19`) checked by Wall 2 `{syn, sha2}` (`+0 LOC` TCB); Law 11's ~5% residual escalates via `MARCO` MUS $\to$ `by dst` (`Evidence::Dst`) $\to$ time-bombed `by trust` (`Evidence::Trust`) | M25–M26, M35 (`35_...md`), M36 |

---

## ADR-053: Virtual Semicolon (`Semi`) & Multiline Continuation Rules (Eliminating JS/Go ASI Footguns for `|>`, `?`, `catch`, `return`)

* **Status:** Locked (Milestone 36 Grammar & Lexer Continuation Closure; completes `APPENDIX_A_FROZEN_EBNF.ebnf` `Semi` definition)
* **Milestone Lineage:** M29–M30 (`{}` blocks + virtual semicolons, banning `do` — ADR-007) $\rightarrow$ M32 Track 8 (`gift fmt` canonical wrapping & Zero Column Alignment — ADR-011) $\rightarrow$ M36 (Formal two-sided `Semi` insertion automaton closing all JS/Go ASI footguns)
* **Primary Diagnostics:** `E-SYN-UNEXPECTED-TOKEN`, `W-SYN-RETURN-NEWLINE`, `W-SYN-REDUNDANT-SEMI`, `E-SYN-UNREACHABLE-AFTER-RETURN`
* **Wall-2 TCB Impact:** `+0 LOC` (pure `P0.0`/`P0.5` token-stream normalization before AST construction; Wall 2 never sees surface tokens)

### 1. Context
Since Milestone 30 (ADR-007), Gift v1.0 has omitted mandatory trailing semicolons (`;`) at the end of statements and declarations (`Semi` in `APPENDIX_A_FROZEN_EBNF.ebnf`) while keeping explicit `;` legal for single-line multi-statement expressions (e.g., `balances[from] = src - amt; balances[to] = dst + amt`). However, `APPENDIX_A` left the exact lexer/parser definition of `Semi` implicit.

Decades of production experience show that **underspecified or naive Automatic Semicolon Insertion (ASI)** creates notorious language footguns:
1. **Go's Forward-Blind ASI Trap:** Go inserts `;` based *strictly* on the token *before* `\n` (ignoring the token *after* `\n`). As a result, idiomatic multiline pipelines, chained method calls, and error handlers break completely:
   ```gift
   // FAILS under Go-style ASI (inserts `;` after `orders` and `load(id)`!):
   let ids = orders
     |> filter(_.total > 100.00)
     |> map(_.id)

   let order = Order.load(id)
     catch .NotFound => default_order
   ```
2. **JavaScript's Silent `return\n expr` & Leading `(`/`[`/`-` Gluing Traps:**
   * In JS, `return\n  compute_total()` silently inserts `;` after `return`, turning `compute_total()` into dead code while returning `undefined`.
   * Conversely, in JS, a newline followed by `(`, `[`, or `-` *fails* to insert `;`, silently gluing two unrelated statements:
     ```gift
     // CATASTROPHIC under JS-style continuation (parses as `log("done") - delta` or `flush()(x)`!):
     log("done")
     (a, b) = next_pair()
     ```
3. **Postfix `?` & Multiline Method Chaining:** In Gift, `?`, `.method()`, `|>`, `catch`, `else`, `when`, `with`, and `from` are core structural continuations that engineers and `gift fmt` naturally wrap across lines in 100-column codebases.

### 2. Considered Options
1. **Option A — Mandatory Semicolons Everywhere (Rust / C / Java Style):** Require explicit `;` on every statement and declaration, abandoning virtual semicolons.
2. **Option B — Go-Style Single-Token Lookbehind ASI (Inspect `PrevToken` Only):** Insert `Semi` after any `Ident`, `Literal`, `)`, `]`, `}`, `?`, `return`, `break`, `continue` before `\n`, forcing operators (`|>`, `.`, `catch`, `+`) to sit at the *end* of the preceding line.
3. **Option C — Indentation-Sensitive Off-Side Rule (Python / Haskell / Scala 3 Braceless Style):** Use column indentation deltas to decide statement continuation vs. termination.
4. **Option D — Two-Sided Token-Boundary `Semi` Automaton (`PrevToken` $\times$ `NextToken` across `\n`) with Asymmetric Unary Guard & Same-Line Jump Warning (Selected):** Decide virtual `Semi` deterministically in $O(1)$ using the pair `(PrevToken, NextToken)` across a newline outside grouping delimiters, permitting leading `|>`, `.`, `?`, `catch`, `else`, `when`, `from`, `with` while **never** gluing unary-ambiguous leading `-`, `!`, `(`, or `[`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Mandatory `;`) Was Rejected:**
  * *Visual Noise & LLM Punctuation Friction:* Adds hundreds of redundant `;` characters per 500-line file, directly degrading **D1 (Human Readability)** and **D2 (LOC Density)** without resolving a single genuine grammar ambiguity.
* **Why Option B (Go-Style Lookbehind-Only ASI) Was Rejected:**
  * *Destroys Gift's Signature `|>` & `catch` Ergonomics:* Forces ugly trailing-pipe (`orders |>\n filter(...)`) and trailing-dot (`user.\n profile().\n name`) formatting, breaking every Masterpiece (`24_...md`) and `gift fmt` rule (`F1`–`F10`).
* **Why Option C (Indentation-Sensitive Off-Side Rule) Was Rejected:**
  * *Violates Law 23 / D4 (Zero Whitespace Sensitivity & $O(1)$ Diff Locality):* Re-indenting a block during refactoring or LLM code generation silently alters parse trees; Gift's `{}` blocks + `TriviaMap` guarantee 100% whitespace-insensitive semantics.

### 4. Locked Decision

#### 4.1 Exact Delimiter-Suppression Rule
Inside grouping delimiters `( ... )`, `[ ... ]`, and type-argument brackets `< ... >`, newlines are pure trivia and **never** emit `Semi`. Virtual `Semi` insertion runs strictly inside `{ ... }` blocks, `TopItem` sequences, `DesignMember` lists, `SpecClause` lists, and `SourceFile` top level.

#### 4.2 Two-Sided `(PrevToken, NextToken)` Continuation Matrix
Whenever one or more `\n` tokens (ignoring comments/whitespace preserved in `TriviaMap`) separate `PrevToken` and `NextToken` outside `( )`, `[ ]`, `< >`:

1. **Always Suppress `Semi` (Line Continues) if `PrevToken` $\in \text{CONT\_AFTER}$:**
   `{ '+', '-', '*', '/', '%', '+?', '-?', '*?', '/?', '%?', '=', '==', '!=', '<', '<=', '>', '>=', '&&', '||', '??', '|>', '=>', '->', ':', ',', '.', '..', '..=', '!', 'with', 'from', 'when', 'else', 'is', 'as', 'fail', 'catch', '{', '(', '[' }`
2. **Always Suppress `Semi` (Line Continues) if `NextToken` $\in \text{CONT\_BEFORE}$ (and `PrevToken` $\notin \text{JUMP\_KW}$):**
   `{ '|>', '.', '?', 'catch', 'else', 'when', 'from', 'with', '->', '=>', '&&', '||', '??', 'as', 'is', '==', '!=', '<=', '>=', '+', '*', '/', '%', '+?', '-?', '*?', '/?', '%?', '}', EOF }`
   *(Note: `}` and `EOF` terminate the enclosing block/file directly, satisfying `Semi` without requiring an explicit `;`.)*
3. **Never Suppress `Semi` (Explicit Anti-Gluing Firewall) when `NextToken` $\in \text{STMT\_SAFE\_LEAD}$:**
   `{ '-', '!', '(', '[', '<' }`
   * If `PrevToken` can end an expression (`Ident`, `Literal`, `)`, `]`, `}`, `?`, `true`, `false`, `self`), a newline before `-`, `!`, `(`, `[`, or `<` **ALWAYS inserts `Semi`**.
   * Therefore:
     * `foo()\n(a, b) => ...` parses as two statements (never `foo()((a, b) => ...)`).
     * `foo()\n-bar()` parses as two statements (never `foo() - bar()`). To subtract across lines, put `-` at the end of line 1 (`a -\n  b`, where `-` $\in \text{CONT\_AFTER}$).
     * `foo()\n!flag` parses as two statements (never error-union `!`).
4. **Hard Jump-Keyword Rule (`JUMP_KW = { 'return', 'break', 'continue' }`):**
   * `return`, `break`, and `continue` **ALWAYS** emit `Semi` at `\n` (matching Go/Rust predictability so `return` at the end of a `Unit` branch never accidentally steals the next statement).
   * **Eliminating JS's Silent Dead-Code Bug:** If a non-`}` expression immediately follows `return\n` inside the same block, `P1.0` emits **`E-SYN-UNREACHABLE-AFTER-RETURN`** (in non-`Unit` functions where the following expression matches the function's return type, the diagnostic upgrades with **`W-SYN-RETURN-NEWLINE`** and a `MachineApplicable` quick-fix joining `return expr` on one line or parenthesizing `return (\n  expr\n)`).
   * Note that `fail` is **NOT** in `JUMP_KW` (it is in `CONT_AFTER`) because `fail` always requires an error payload (`fail\n  OrderErr.InsufficientFunds` continues cleanly).

#### 4.3 Adversarial Verification Truth Table

| Source Input | `PrevToken` $\to$ `NextToken` | Virtual `Semi`? | Deterministic Parse |
| :--- | :--- | :---: | :--- |
| `orders\n  \|> filter(_.ok)\n  \|> map(_.id)` | `Ident` $\to$ `\|>` (`CONT_BEFORE`) | **No** | Single 3-stage pipeline |
| `Order.load(id)\n  ?\n  .ship(code)` | `)` $\to$ `?` $\to$ `.` (`CONT_BEFORE`) | **No** | `(Order.load(id)?).ship(code)` |
| `Order.load(id)\n  catch .NotFound => d` | `)` $\to$ `catch` (`CONT_BEFORE`) | **No** | Single `catch` expression |
| `if c { a }\nelse { b }` | `}` $\to$ `else` (`CONT_BEFORE`) | **No** | Single `if-else` expression |
| `let x = a -\n  b` | `-` (`CONT_AFTER`) $\to$ `Ident` | **No** | `let x = a - b` |
| `log("ok")\n-1` | `)` $\to$ `-` (`STMT_SAFE_LEAD`) | **Yes** | `log("ok"); -1` (no gluing!) |
| `log("ok")\n(x, y)` | `)` $\to$ `(` (`STMT_SAFE_LEAD`) | **Yes** | `log("ok"); (x, y)` (no JS IIFE trap!) |
| `return\n  compute()` | `return` (`JUMP_KW`) $\to$ `Ident` | **Yes** | `return; compute()` + **`W-SYN-RETURN-NEWLINE`** / `E-SYN-UNREACHABLE-AFTER-RETURN` |
| `return (\n  compute()\n)` | `(` suppresses `Semi` | **No** | `return (compute())` |

### 5. Formal & Practical Consequences
* **Formal:** Preserves 100% LL(2) + $O(N)$ parsing with zero whitespace/indentation sensitivity and zero backtracking; completely eliminates both Go's broken leading-`|>`/`catch`/`.` wrapping and JS's silent `(`/`[`/`-` gluing and silent `return\n expr` traps.
* **Practical:** Developers and `gift fmt` freely break long pipelines (`|>`), method chains (`.`), `catch` arms, and `when`/`with`/`from` clauses across lines with zero trailing-operator ugliness and zero `;` clutter.

### 6. Cross-References
* `APPENDIX_A_FROZEN_EBNF.ebnf` (§1–§8 `Semi` occurrences)
* `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 8 `gift fmt` wrapping rules)
* **ADR-007** (`{}` Blocks & Virtual Semicolons), **ADR-011** (Zero Column Alignment `gift fmt`), **ADR-046** (`G-LT-1` / `G-CTX-4`)

---

## ADR-054: Unified Return-First Signature Ladder (`-> T ! E with Eff`) & Left-Aligned `export type T = opaque U`

* **Status:** Locked (Milestone 35 `36_...md` Drifts 1–2 $\rightarrow$ Milestone 36 SSOT Reconciliation; **formally supersedes** M20/M30 pre-arrow `with` and prefix `opaque type`)
* **Milestone Lineage:** M20/M30 (initial pre-arrow `fn f() with Db -> T ! E` + `export opaque type T = U`) $\rightarrow$ M33 (`24_...md` Masterpieces & `13_...md` Ref Card organically adopting Return-First `-> T ! E with Db` and `export type T = opaque U`) $\rightarrow$ M35 (`36_...md` Drifts 1–2, `APPENDIX_A` L29/46/49/72–74/94) $\rightarrow$ M36 (Formal superseding ADR & diagnostic tombstone)
* **Primary Diagnostics:** `E-SYN-PRE-ARROW-WITH` *(supersedes `E-SYN-POST-ARROW-WITH`)*, `E-SYN-PREFIX-OPAQUE`
* **Wall-2 TCB Impact:** `+0 LOC` (pure `P0.5` surface clause order; identical `L1-CIR` / `GFI1 v2` / `core_m0` representation)

### 1. Context
During Milestone 35's forensic SSOT audit (`36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md`), two major cross-document drifts were uncovered between M30's original `APPENDIX_A` and every real-world Gift v1.0 Masterpiece (`24_GOD_TIER_END_TO_END_MASTERPIECES_M33.md`, `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md`):

1. **Drift 1 (`with` vs. `->` Clause Order):**
   * M20/M30 `APPENDIX_A` (and M35 Doc 30) placed `with` *before* `->`: `export fn settle(id: EscrowId) with Db + Fx + Clock -> Receipt ! EscrowErr`.
   * All 5 M33 production Masterpieces and the 1-Page Reference Card naturally placed `->` *first*: `export fn settle(id: EscrowId) -> Receipt ! EscrowErr with Db + Fx + Clock`.
   * Even inside M30/M32 `APPENDIX_A`, `on` transitions had drifted into two conflicting productions (`OnDecl` L64 vs. L111–113).
2. **Drift 2 (`opaque` Placement):**
   * M30 `APPENDIX_A` L11 placed `opaque` as a prefix modifier (`export opaque type EscrowId = Str<32>`).
   * All 5 Masterpieces and the Reference Card placed `opaque` on the RHS (`export type EscrowId = opaque Str<32>`).

Leaving either drift unresolved violates **Law 25 (100% Zero-Drift SSOT)** and causes catastrophic LLM `pass@1` oscillation (half the training/spec corpus uses one order, half uses the other).

### 2. Considered Options
1. **Option A — Revert All Masterpieces & Reference Card to Pre-Arrow `with` & Prefix `opaque type`:** Enforce M20/M30's `fn f() with Eff -> T ! E` and `export opaque type T = U` everywhere.
2. **Option B — Permit Both Orders Interchangeably in the Parser:** Allow `with` either before or after `->`, and `opaque` either before `type` or after `=`.
3. **Option C — Lock Unified Return-First Signature Ladder (`Params -> T ! E [from S -> S'] [with Eff]`) & Left-Aligned `export type T = opaque U` Everywhere (Selected):** Standardize every signature construct (`fn`, `effect` member, `on` transition, and `fn(...)` function type) on Return-First order and `TypeBody ::= "opaque" TypeRef`, with `MachineApplicable` diagnostics rejecting the legacy orders.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Pre-Arrow `with` & Prefix `opaque type`) Was Rejected:**
  * *Cognitive Eye-Jump on Long Capability Lists:* In real backend services, `with Db + Fx + Outbox + Clock + Observe + Session<Admin>` is often 40–60 characters long. Putting `with` before `->` forces the reader to scan past 6 infrastructure capabilities just to discover the function's return type and domain error contract.
  * *Jagged Type-Declaration Scanning:* In a file declaring 10 types, mixing `export type Order = { ... }` with `export opaque type OrderId = Str<32>` shifts the type name column right by 7 spaces on opaque declarations, breaking left-aligned visual scanning (and tempting column alignment, violating ADR-011).
  * *Empirical Proof from Authoring:* Across 773 lines of production Masterpieces written by engineers optimizing for clarity, human intuition *unanimously* chose Return-First (`-> T ! E with Eff`) and RHS `= opaque U`.
* **Why Option B (Accept Both Orders) Was Rejected:**
  * *Violates Single Canonical Form & `gift fmt` Simplicity:* Allowing two surface orders doubles syntax surface for LLMs, splits codebases stylistically, and breaks LL(1) clarity in function types (`fn(A) with E -> B` vs. `fn(A) -> B with E`).

### 4. Locked Decision

#### 4.1 Unified Return-First Signature Ladder (All 4 Signature Sites)
Every callable signature in Gift v1.0 follows **one** immutable left-to-right ladder:

```text
Inputs          Outputs & Errors           Typestate Edge (on only)      Capabilities
(ParamList?) -> TypeRef (! ErrorUnion)?  [from S1 | S2 -> S3]          [with EffectRow]
```

* **`FnDecl`:** `"fn" LowerIdent TypeParams? "(" ParamList? ")" ReturnClause? WithClause? Block`
* **`EffectMember`:** `"fn" LowerIdent TypeParams? "(" ParamList? ")" ReturnClause? WithClause? ( Block | Semi )`
* **`OnDecl`:** `"on" LowerIdent "(" ParamList? ")" ReturnClause? ( "from" UpperIdent ( "|" UpperIdent )* "->" UpperIdent )? WithClause? WhenGuard* Block`
* **Function `PrimaryType`:** `"fn" "(" TypeRefList? ")" ReturnClause? WithClause?`

**LL(1) Disjointness Proof:**
* `FIRST(ReturnClause) = { '->', '!' }`
* `FIRST(FromClause) = { 'from' }` (valid only in `OnDecl`)
* `FIRST(WithClause) = { 'with' }`
* `FIRST(WhenGuard) = { 'when' }` (valid only in `OnDecl`)
* `FOLLOW(ErrorUnion) = { 'from', 'with', 'when', '{', ';', ',', ')', '>', '=' }` — strictly disjoint from `'|'`.
* All five optional tail clauses have pairwise disjoint `FIRST` sets and appear in one fixed monotone order $\implies$ **100% LL(1)** with zero ambiguity.

#### 4.2 Left-Aligned `export type T = opaque U`
`TypeBody` in `APPENDIX_A_FROZEN_EBNF.ebnf` is locked to:
```ebnf
TypeDecl ::= "type" Ident TypeParams? ( "as" StrLit )? "=" TypeBody ( "when" PureExpr )? Semi
TypeBody ::= "opaque" TypeRef
           | "{" RecordMember* "}"
           | "|" ( SumArm ( "|" SumArm )* )?
           | TypeRef
```
* **Visual Alignment:** Every type declaration in a module starts with `export type <Name> = ...` (or `type <Name> = ...`), making type names align vertically with zero column-padding spaces.
* **Uniformity with Refinements:** `export type EscrowId = opaque Str<32> when self.len() >= 8` reads directly as *"EscrowId is an opaque wrapper over `Str<32>` refined by `len >= 8`."*

#### 4.3 Diagnostic Supersession & Tombstone Rule
Per `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` §1 (Tombstone-Only Stability):
* Legacy `E-SYN-POST-ARROW-WITH` is permanently tombstoned (never reused) and superseded by **`E-SYN-PRE-ARROW-WITH`** (`P0.5`, `MachineApplicable`: automatically relocates `with Eff` after `-> T ! E [from ...]`).
* Legacy `export opaque type T = U` emits **`E-SYN-PREFIX-OPAQUE`** (`P0.5`, `MachineApplicable`: automatically rewrites to `export type T = opaque U`).

### 5. Formal & Practical Consequences
* **Formal:** Eliminates Drifts 1, 2, 3, and 5 from `36_...md` in one clean sweep, unifies all 4 callable signature forms into one LL(1) grammar, and reconciles `APPENDIX_A`, Doc 30, Ref Card, and all 5 Masterpieces to 100% zero-drift SSOT (Law 25).
* **Practical:** Readers immediately see *what* a function takes and returns (`-> Receipt ! EscrowErr`) before its required capabilities (`with Db + Fx`), and multiline signatures wrap cleanly onto one clause per line (`-> ...` / `from ...` / `with ...` / `when ...`).

### 6. Cross-References
* `36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md` (Executive Verdict Drifts 1–2, §1.2–§1.3, §1.6)
* `APPENDIX_A_FROZEN_EBNF.ebnf` (§2–§4, §6, §8)
* `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` (`E-SYN-PRE-ARROW-WITH`, `E-SYN-PREFIX-OPAQUE`)
* **ADR-006** (`-> T ! E`), **ADR-011** (Zero Column Alignment), **ADR-048** (Public-Explicit / Private-Inferred Signatures)

---

## ADR-055: `NamedArg` Colon `:` Unification vs. `=` (Eliminating `APPENDIX_A` vs. Stdlib/Masterpiece Drift & Assignment Confusion)

* **Status:** Locked (Milestone 36 Grammar & Lexer Consistency Closure; updates `ADR-046` `G-VAR-2` `Arg` production)
* **Milestone Lineage:** M29–M30 (`Db.tx(idempotency: key)` & `by trust(reason:, ticket:, expires:)` using `:`) $\rightarrow$ M33 (`G-VAR-2` in `18_...md` & `APPENDIX_A` L124 accidentally writing `LowerIdent "="`) $\rightarrow$ M35 (Doc 30 L357 / Doc 33 L326 echoing `=`, while Doc 35 & Masterpieces 1–5 use `:`) $\rightarrow$ M36 (Total unification on `:`, banning `=`)
* **Primary Diagnostics:** `E-SYN-NAMED-ARG-COLON`, `E-SYN-VAR-ARG-NOT-PLACE`, `E-SYN-DUPLICATE-NAMED-ARG`, `E-SYN-POSITIONAL-AFTER-NAMED`
* **Wall-2 TCB Impact:** `+0 LOC` (pure `P0.5` argument-list parsing; named arguments desugar to positional slots in `P1.0`)

### 1. Context
A forensic cross-check of the M33–M35 specification bundle exposed a subtle but pervasive syntactic drift in named arguments:
* **Colon `:` Usage (90%+ of corpus):** `with Db.tx(idempotency: cmd.key)`, `parallel(max_concurrency: 8)`, `by dst(seeds: 100_000, faults: FullNetMesh)`, `by trust(reason: "...", ticket: "FIN-4821", expires: "2027-03-01")`, and record literals `{ id: order_id, total: amt }` all use **colon `:`**.
* **Equals `=` Drift (3 isolated locations):** M33 `G-VAR-2` (`APPENDIX_A` L124) wrote `Arg ::= ( LowerIdent "=" )? ( "var" PlaceExpr | Expr )`, which was copied into Doc 30 L357 (`set_status(order, status = .Settled)`) and Doc 33 L326 (`f(pred = e)`).

Beyond violating **Law 25 (Zero-Drift SSOT)**, using `=` for named arguments collides cognitively and syntactically with assignment (`x = expr`) and equality (`x == expr`), creating a classic Python/C typo hazard (`f(x = 1)` vs. `f(x == 1)`).

### 2. Considered Options
1. **Option A — Standardize on `=` (Python / Kotlin / C# Style):** Rewrite all stdlib calls (`Db.tx(idempotency = k)`), `parallel(max_concurrency = 8)`, `by trust(reason = ...)`, and Masterpieces to use `=`.
2. **Option B — Allow Both `:` and `=` as Named-Argument Separators:** Let `:` work in `by trust(...)` / `Db.tx(...)` and `=` work in regular calls.
3. **Option C — Unify 100% of Named Arguments on Colon `:` (`Arg ::= ( LowerIdent ":" )? ( "var" PlaceExpr | Expr )`) and Ban `=` Named Args (Selected):** Use `:` universally for parameter declarations, record literals, record updates, and named call arguments across the entire language.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (`=` Everywhere) Was Rejected:**
  * *Assignment vs. Named-Arg Visual Collision:* In Gift, `x = expr` is a mutating `var` assignment statement, whereas `:` universally means *key/label-to-value or name-to-type binding* (`param: Type`, `{ field: value }`, `{ ..old, a.b: value }`). Using `=` in `transfer(from = var src, to = var dst)` visually misleads readers into thinking `from` is being mutated, and makes `f(flag = true)` one typo away from `f(flag == true)`.
  * *Massive Churn Across Frozen Stdlib & Masterpieces:* Over 90% of the M29–M35 specification (`19_*`, `21_*`, `24_*`, `35_*`, `36_*`) already uses `:`.
* **Why Option B (Accept Both `:` and `=`) Was Rejected:**
  * *Style Fragmentation & LLM Drift:* Violates Gift's single-canonical-syntax law; LLMs oscillate between `:` and `=` within the same file.

### 4. Locked Decision

#### 4.1 Canonical EBNF Production (Superseding `APPENDIX_A` L124)
```ebnf
ArgList      ::= Arg ( "," Arg )* ","?
Arg          ::= ( LowerIdent ":" )? ( "var" PlaceExpr | Expr )
NamedArgList ::= NamedArg ( "," NamedArg )* ","?
NamedArg     ::= LowerIdent ":" ( "var" PlaceExpr | Expr )
```
* **Universal Scope:** Applies identically to function calls (`transfer(from: var src, to: var dst)`), `with Db.tx(idempotency: key)`, `parallel(max_concurrency: 8)`, `simulate(seeds: 10_000)`, and `by smt/dst/trust(...)`.
* **Ordering & Uniqueness Laws:**
  1. Positional arguments may precede named arguments, never follow them (`E-SYN-POSITIONAL-AFTER-NAMED`).
  2. Duplicate named argument labels fail at `P0.5` (`E-SYN-DUPLICATE-NAMED-ARG`).
  3. Any `LowerIdent "=" Expr` at top level of an `Arg` slot is rejected immediately at `P0.5` with **`E-SYN-NAMED-ARG-COLON`** (`MachineApplicable` quick-fix replacing `=` with `:`). *(Note: assignment is a statement, never an expression in Gift, so `f(x = 1)` can never be valid expression syntax anyway!)*

#### 4.2 Formal LL(2) Disjointness Proof
At the start of `Arg`:
* Inspect `LA(1)` and `LA(2)`:
  * `LA(1) == LowerIdent && LA(2) == ":"` $\implies$ **Unambiguously Named Argument**.
  * *Proof of Zero Expression Collision:* Gift v1.0 has **no** inline type-ascription expression `x: Type` (conversions use `x as Type`; `:` only appears in `let`/`var` bindings, `Param`, `RecordMember`, record literals `{ k: v }`, and `NamedArg`). Therefore, `LowerIdent ":"` at `Arg` start can **never** begin a positional `Expr`.
  * `LA(1) == "var"` $\implies$ **Unambiguously Mutable Place Argument** (`"var" PlaceExpr`, preserving `G-VAR-2`).
  * Otherwise $\implies$ Positional `Expr`.

#### 4.3 Unified Colon-Symmetry Across Gift v1.0
```gift
// 1. Parameter declaration:
fn transfer(from: var Account, to: var Account, amt: Money<Usd>) -> Receipt ! LedgerErr
// 2. Call site (named + call-site var):
transfer(from: var src, to: var dst, amt: 50.00)
// 3. Record literal & deep update:
let rec = Receipt { from: src.id, to: dst.id, amt: 50.00 }
let rec2 = { ..rec, amt: 75.00 }
// 4. Evidence & runtime clauses:
with Db.tx(idempotency: cmd.key) { ... }
must invariant by dst(seeds: 100_000, faults: FullNetMesh)
```

### 5. Formal & Practical Consequences
* **Formal:** Closes the last `APPENDIX_A` vs. stdlib/Masterpiece punctuation drift; guarantees 100% LL(2) parsing with zero expression-assignment ambiguity (`E-SYN-NAMED-ARG-COLON`).
* **Practical:** Engineers and LLMs learn **one** binding separator (`:`) across parameters, records, updates, named args, and `spec` evidence clauses, while `=` is strictly reserved for definitions (`type`, `let`, `var`) and mutations (`x = v`).

### 6. Cross-References
* `APPENDIX_A_FROZEN_EBNF.ebnf` (§7 `NamedArgList`, §8 `Arg`)
* `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (`std.db`, `std.test`)
* **ADR-008** (Call-Site `var`), **ADR-046** (`G-VAR-2` `Arg`-Only Call-Site `var`)

---

## ADR-056: Structural Splitting of `RecordMember` (Pure `type`, No `var`) vs. `DesignField` (`var` Allowed in `design`) Under MVS-2A

* **Status:** Locked (Milestone 35 `36_...md` Drift 4 & §1.2 $\rightarrow$ Milestone 36 EBNF & Semantic Lock)
* **Milestone Lineage:** M15–M22 (MVS-2A Mutable Value Semantics — ADR-021) $\rightarrow$ M32 Track 10 #2 (Tony Hoare Structural Frame Law inside `design` — ADR-050) $\rightarrow$ M35 (`36_...md` Drift 4, `APPENDIX_A` L33–34 & L67–68) $\rightarrow$ M36 (Formal EBNF & MVS-2A split lock)
* **Primary Diagnostics:** `E-SYN-VAR-IN-PURE-TYPE`, `E-MVS-IMMUTABLE-ASSIGN`, `E-SYN-DESIGN-NO-STATE-BLOCK`
* **Wall-2 TCB Impact:** `+0 LOC` (enforced strictly at `P0.5` parser & `P4` MVS-2A lowering; `P5/P6` frame-equality generation reads `DesignField.is_var`)

### 1. Context
In Milestone 34's `APPENDIX_A_FROZEN_EBNF.ebnf`, both `type` record bodies and `design` state fields reused the single production `RecordMember`, which omitted `"var"?`. This caused a two-way contradiction exposed in Milestone 35 (`36_...md` Drift 4):
1. Every persistent `design` in Masterpieces 1–4 (`TreasuryBook`, `Escrow`, `Order`, `Subscription`) legitimately declared `var` on mutable aggregate fields (`var usd_nostro: Money<Usd> #1`) alongside bare immutable fields (`funded_usd: Money<Usd> #2`), yet `APPENDIX_A` had no `"var"?` on `DesignField`.
2. Conversely, Masterpiece 5 (`type OrderSlot = { price: PriceTicks, var qty: QtyLots, ... }`) placed `var` on a field of a **pure `type` record**.

Under Gift's **MVS-2A (Law 15)** and **Hoare Structural Frame Law (ADR-050)**, conflating pure `type` record fields with `design` state fields is not a cosmetic typo—it confuses two fundamentally different semantic concepts.

### 2. Considered Options
1. **Option A — Allow `"var"?` on Both `type` Records and `design` Fields (Swift/OCaml `mutable` Field Style):** Permit per-field `var` inside `type Foo = { id: Id, var count: Int }`.
2. **Option B — Ban `"var"` on Both `type` Records and `design` Fields:** Make all `design` fields implicitly mutable (forcing manual `modifies` clauses in `spec` to prove framing).
3. **Option C — Structurally Split `RecordMember` (Pure `type`, Zero `var`) vs. `DesignField` (`"var"?` Allowed Exclusively in `design`) (Selected):** Keep pure `type` records 100% value-semantic (mutability governed solely by the outer `let` vs. `var` binding), and reserve field-level `var` exclusively for `design` aggregates where bare vs. `var` drives automatic Hoare frame equalities.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Per-Field `var` on Pure `type` Records) Was Rejected:**
  * *Breaks Transitive Immutability of `let` (MVS-2A Violation):* In MVS-2A, `let slot: OrderSlot = ...` guarantees that the entire value tree rooted at `slot` is deeply immutable (`slot.qty = 0` MUST be rejected with `E-MVS-IMMUTABLE-ASSIGN`). Conversely, `var slot: OrderSlot = ...` owns a mutable value binding whose fields can be updated (`slot.qty = new_qty`, `slot.price = new_price`) with zero aliasing. Allowing `var` on a `type` field either introduces hidden interior mutability (destroying value semantics and SMT purity) or creates a confusing "half-mutable" record where `var slot` still cannot mutate non-`var` fields!
  * *Redundant with Functional Updates:* If a domain invariant requires `id` to stay constant across updates of a `type`, that invariant belongs either in an `opaque` wrapper or in a `design` aggregate—not ad-hoc field mutability flags on plain data records.
* **Why Option B (Ban `var` Inside `design`) Was Rejected:**
  * *Destroys the Hoare Structural Frame Law (ADR-050):* Inside a `design`, `self` is a long-lived stateful entity whose `on` transitions mutate *some* fields (`var released_usd`, `var balances`) while *never* changing identity or ledger-anchor fields (`id`, `currency`, `funded_usd`). Without field-level `var` on `design`, `P5/P6` loses its zero-ceremony automatic frame equalities (`f' == f`) and engineers lose instant visual auditability of which fields can change over an entity's lifetime.

### 4. Locked Decision

#### 4.1 Strict EBNF Partition (`APPENDIX_A_FROZEN_EBNF.ebnf` §2 & §6)
```ebnf
(* Pure value records inside `type`, `VariantPayload`, and `StateNode` payloads — NO `var` *)
RecordMember ::= "_" ( "#" IntLit ( "..=" IntLit )? | "as" StrLit )
               | Vis? LowerIdent ( "as" StrLit )? ":" TypeRef ( "when" PureExpr )? ( "=" Expr )? ( "#" IntLit )?

(* Stateful aggregate fields inside `design` ONLY — `"var"?` governs Hoare Frame Law *)
DesignField  ::= "_" ( "#" IntLit ( "..=" IntLit )? | "as" StrLit )
               | Vis? "var"? LowerIdent ( "as" StrLit )? ":" TypeRef ( "when" PureExpr )? ( "=" Expr )? ( "#" IntLit )?
```

#### 4.2 Exact Semantic Contract

| Construct | Field Declaration | Mutability Rule | Frame / SMT Semantics |
| :--- | :--- | :--- | :--- |
| **`type R = { f: T }`** | `RecordMember` (**no `var`**; `var f: T` $\to$ **`E-SYN-VAR-IN-PURE-TYPE`**) | Governed **100% by binding**: `let r: R` = deeply immutable; `var r: R` = all fields mutable via `r.f = v` or `fn(var r)` | Pure mathematical product type; `{ ..r, f: v }` lowers to zero-copy in-place write when `rc == 1` |
| **`design D { id: Id; var bal: Money<Usd> }`** | `DesignField` (**`"var"?` allowed**) | Bare field (`id`): writable **only** inside `init(...)`, frozen forever thereafter (`E-MVS-IMMUTABLE-ASSIGN` inside `on`). `var` field (`bal`): writable inside `on` / `fn(var self)`. | Bare fields unconditionally emit `id' == id` in `P5/P6`; `var` fields not lexically written in an `on` transition also auto-emit `bal' == bal`. |
| **`states { Paid { paid_at: WallTime } }`** | `RecordMember` (**no `var`**) | State-payload fields are immutable snapshots of the transition that entered `Paid`; changing them requires an explicit `on` transition. | Guarantees `StaleView<D<Paid>>` can safely read `order.paid_at` across `PersistedCps` yields (`ADR-044`). |

### 5. Formal & Practical Consequences
* **Formal:** Keeps pure algebraic data types (`type`) 100% pure value-semantic under MVS-2A (Law 15), preserves Hoare's Structural Frame Law inside `design` (ADR-050), and guarantees state-node payloads remain immutable historical snapshots across CPS yields (ADR-044).
* **Practical:** Eliminates `var` noise on plain data structs (e.g., MP5 `OrderSlot`) and catches misplaced `var` in `type` at `P0.5` with a 1-click `MachineApplicable` fix (`E-SYN-VAR-IN-PURE-TYPE`).

### 6. Cross-References
* `36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md` (Drift 4, §1.2)
* `APPENDIX_A_FROZEN_EBNF.ebnf` (§2 `RecordMember`, §6 `DesignField`)
* **ADR-021** (MVS-2A), **ADR-044** (`StaleView` Historical Payloads), **ADR-050** (Hoare Structural Frame Law)

---

## ADR-057: Canonical Sorted ABI Hashing & Disambiguation of Anonymous ACI Error Unions (`! E1 | E2`) in `GFI1 v2` & `catch`

* **Status:** Locked (Milestone 35 `30_...md` §3 & §5.2 $\rightarrow$ Milestone 36 ABI, Wire & `catch` Disambiguation Lock; deepens `ADR-048`)
* **Milestone Lineage:** M30 (`-> T ! E`, `| ..SubErr`, unique-wrapper `?` — ADR-006) $\rightarrow$ M33 (`GFI1 v2` 4-hash Salsa early cutoff — ADR-028) $\rightarrow$ M35 (`30_...md` §3 ACI join-semilattice & `TAG_ERR_UNION = 0x09`; `36_...md` Bug 6 `? catch`) $\rightarrow$ M36 (Formal ABI hashing, `!Persist` wire ban, and `catch` disambiguation lock)
* **Primary Diagnostics:** `E-TYP-ERR-UNION-NON-WIRE`, `E-TYP-AMBIGUOUS-VARIANT`, `W-TYP-UNREACHABLE-CATCH-ARM`, `E-SYN-TRY-THEN-CATCH`, `E-REC-CATCH-HALT`
* **Wall-2 TCB Impact:** `+0 LOC` (ACI canonicalization and deduplicated `#[repr(u8)]` enum synthesis occur in `P1.0`–`P7`; Wall 2 verifies standard monomorphic Rust enums)

### 1. Context
ADR-048 locked anonymous structural error unions (`! E1 | E2`) to eliminate Rust `thiserror`/`From` wrapper-enum boilerplate (`-100%` of the 17 `catch e => fail .Wrap(e)` adapter clauses across MP1–MP3). However, making anonymous unions production-grade across a 1,000,000-LOC monorepo with `GFI1 v2` incremental compilation, Zone A `#![no_std]` stack bounds, rolling wire upgrades, and expressive `catch` blocks requires locking **four subtle ABI and disambiguation rules**:
1. **Order-Invariant `GFI1 v2` Hashing:** If Package A writes `export fn f() -> T ! PayErr | DbErr` and refactors it to `export fn f() -> T ! DbErr | PayErr`, does that change `type_effect_hash` or the Rust-0 enum ABI and trigger a 500-package rebuild?
2. **Zone A Zero-Alloc Rust-0 Layout:** How do anonymous unions lower to zero-`unsafe`, zero-heap Rust-0 without `Box<dyn Error>` and with exact `P4` `<= 16 KiB` stack accounting?
3. **Rolling Wire-Evolution Hazard:** What happens if someone tries to persist a `Result<T, PayErr | DbErr>` or embed `PayErr | DbErr` inside a `design` field or `Codec` wire message, where tag numbers are synthesized from sorted type names rather than pinned `#N` wire tags?
4. **Variant Collision & Dead `? catch` Chains:** What happens when two members of `! PayErr | DbErr` both define a `.Timeout` variant (in `fail .Timeout` or `catch .Timeout => ...`), or when a developer accidentally writes `Order.load(id)? catch e => ...` (Bug 6 in M33 Masterpieces)?

### 2. Considered Options
1. **Option A — Order-Dependent Positional Unions (`A | B != B | A`):** Treat `A | B` as an ordered tuple-like sum `Either<A, B>` where declaration order determines discriminant tags and `GFI1 v2` hashes.
2. **Option B — Dynamic Type-Erased Error Trait Object (`Box<dyn AnyError>`):** Erase anonymous unions to a heap-allocated trait object with runtime `downcast` in `catch`.
3. **Option C — Canonical `TypeId`-Sorted ACI Normal Form + Order-Invariant `GFI1 v2` `TAG_ERR_UNION = 0x09` + Stack `#[repr(u8)] __GiftErrU_<blake3_12hex>` + Strict `!Persist` Wire Ban + Set-Difference `catch` Narrowing (Selected):** Canonicalize every union by lexicographically sorted `(PkgId, ItemPath, CanonicalTypeArgs)` prior to hashing and codegen, ban anonymous unions from persisted/wire schemas, and enforce exact Maranget set-difference narrowing in `catch`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Order-Dependent `A | B != B | A`) Was Rejected:**
  * *Spurious Monorepo Rebuilds & `?` Friction:* Calling a helper returning `! DbErr | PayErr` inside a function returning `! PayErr | DbErr` would fail or emit unnecessary tag-shuffling shims, and reordering two error types in a signature would invalidate `GFI1 v2` `type_effect_hash` across the entire dependency graph.
* **Why Option B (`Box<dyn Error>` Erasure) Was Rejected:**
  * *Violates Zone A (`core_m0`) & Exhaustiveness:* Requires heap allocation (`E-MEM-ZONE-A-HEAP`), introduces dynamic vtables (violating D5), and destroys static Maranget exhaustiveness checking in `catch`.

### 4. Locked Decision

#### 4.1 Canonical ACI Normal Form $\text{nf}(E)$ & Order-Invariant `GFI1 v2` Hashing
Every error union $E$ denotes a finite set of nominal error atoms $\text{atoms}(E) \subseteq \mathcal{T}_{\text{nom}}$ under the ACI join-semilattice (`(A | B) | C == A | B | C`, `A | B == B | A`, `A | A == A`, `A | Never == A`):
1. **Canonical Sort Key:** Sort $\text{atoms}(E)$ lexicographically by canonical `TypeId = (PkgId, ItemPath, CanonicalTypeArgs)` and deduplicate to obtain $\text{nf}(E) = [A_0, A_1, \dots, A_{m-1}]$.
2. **`GFI1 v2` Binary Encoding (Section `0x0001 TYPE_EFFECT_TABLE`):**
   * `m == 0` (`Never`) $\to$ encoded as infallible (zero error tag).
   * `m == 1` (`[A_0]`) $\to$ encoded directly as `A_0`'s `TypeId` (zero wrapper).
   * `m >= 2` $\to$ encoded as **`TAG_ERR_UNION = 0x09`**, followed by `u16 count = m` and the `m` sorted `TypeId`s.
   * Hashed under `SHA-256("GIFT:IFACE:TYPE_EFFECT:V2\0" || ...)`: swapping `PayErr | DbErr` $\leftrightarrow$ `DbErr | PayErr` produces **bit-for-bit identical `type_effect_hash`** and triggers **0 downstream rebuilds**.

#### 4.2 Zero-Alloc `P7` Rust-0 ABI & `P4` Stack Accounting
* For every unique $\text{nf}(E)$ ($m \ge 2$), `gift-codegen-rust` (`P7`) synthesizes **one** deduplicated, stack-allocated enum:
  ```rust
  // Hash = first 12 hex chars of BLAKE3("GIFT:ERR_UNION:V1\0" || sorted canonical TypeIds)
  #[repr(u8)]
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum __GiftErrU_7a9f2c10e4b1 {
      V0(crate::db::DbErr),
      V1(crate::pay::PayErr),
  }
  ```
* `P4` (`gift-memir`) accounts for the exact compile-time size $\text{align\_up}(1 + \max_i \text{size\_of}(A_i), \max_i \text{align\_of}(A_i))$ in Zone A's `<= 16 KiB` stack-frame bound proof.
* Widening $E_1 <:_{\text{err}} E_2$ via `?` emits a zero-allocation `match` re-tagging `u8 -> u8` (folded by LLVM SROA into a single stack tag write).

#### 4.3 Strict `!Persist` / `!Codec` Wire-Stability Law (`E-TYP-ERR-UNION-NON-WIRE`)
* Anonymous error unions `A | B` are **ephemeral control-flow error types** (`!Persist`, `!Codec`).
* Attempting to store `A | B` in a `design` field, `GSP2` checkpoint payload, or `Codec`-derived wire message fails at `P1.0`/`P3.0` with **`E-TYP-ERR-UNION-NON-WIRE`** (`MachineApplicable` fix guiding the author to declare a nominal `export type ServiceErr = | ..A | ..B` with pinned `#N` wire tags, preserving Law 21 zero-downtime rolling evolution).

#### 4.4 `catch` Set-Difference Narrowing, `.Variant` Disambiguation & Dead `? catch` Ban
1. **Set-Difference Narrowing (`[T-CATCH-NARROW]`):** For `e catch { p_1 => h_1, ... }`, let $E_{\text{cov}} \subseteq \text{atoms}(E_1)$ be the subset of union members **exhaustively** covered by the `catch` arms (checked per member by Maranget's matrix). The residual error union is strictly:
   $$E_{\text{res}} = \text{nf}\!\left((\text{atoms}(E_1) \setminus E_{\text{cov}}) \;\cup\; \bigcup_{i=1}^k \text{atoms}(E_{h,i})\right)$$
   Partially matching one variant of `PayErr` intercepts that variant while keeping `PayErr` in $E_{\text{res}}$ (zero `_ => fail e` boilerplate). Catching a type not in $\text{atoms}(E_1)$ emits **`W-TYP-UNREACHABLE-CATCH-ARM`**.
2. **Variant Disambiguation (`E-TYP-AMBIGUOUS-VARIANT`):** Inside `fail .K` or `catch .K => ...` against $A_1 \mid \dots \mid A_m$, `.K` resolves iff **exactly one** $A_i$ defines constructor `K`. If both `PayErr` and `DbErr` define `Timeout`, `P1.0` rejects `.Timeout` with **`E-TYP-AMBIGUOUS-VARIANT`** offering `MachineApplicable` fixes `PayErr.Timeout` / `DbErr.Timeout`.
3. **Compile-Time Ban on Dead `? catch` Chaining (`E-SYN-TRY-THEN-CATCH`):** Writing `expr? catch ...` (Bug 6 in M33 Masterpieces) is rejected immediately because `?` already unwraps `T ! E` to `T` and returns on error; the diagnostic offers a `MachineApplicable` fix removing the erroneous `?` before `catch`.

### 5. Formal & Practical Consequences
* **Formal:** Guarantees confluent, order-invariant `GFI1 v2` ABI hashing, zero-heap Zone A lowering, Law 21 wire-tag stability (`E-TYP-ERR-UNION-NON-WIRE`), and sound Maranget set-difference narrowing in `catch`.
* **Practical:** Eliminates 100% of wrapper-enum and `.map_err` ceremony while catching variant collisions and `? catch` bugs with 1-click `MachineApplicable` fixes.

### 6. Cross-References
* `30_PARETO_BIDIRECTIONAL_INFERENCE_AND_ERROR_EFFECT_ELISION.md` (§3, §4.2, §5.2)
* `36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md` (Bug 6, §1.2, §1.4, §2.3)
* **ADR-006** (`-> T ! E` & `| ..SubErr`), **ADR-028** (`GFI1 v2` 4-Hash Salsa), **ADR-048** (Public-Explicit / Private-Inferred Rows)

---

## ADR-058: Flow-Sensitive Path-Fact ($\Phi$) Gen/Kill Rules Across `var` Mutation, Loops & `PersistedCps` Yields

* **Status:** Locked (Milestone 35 `29_...md` §3 & `33_...md` §2 $\rightarrow$ Milestone 36 Formal Soundness & Gen/Kill Dataflow Lock)
* **Milestone Lineage:** M29–M34 (checked arithmetic `+?` & typestate `D<S>`) $\rightarrow$ M35 (`29_...md` 9 automatic $\Phi$ sources for flow-SMT arithmetic; `33_...md` SSA-versioned $\Phi$ occurrence typing) $\rightarrow$ M36 (Explicit Gen/Kill dataflow equations across `var` mutation, loops, and `PersistedCps` yields)
* **Primary Diagnostics:** `E-TYP-UNCHECKED-OVERFLOW`, `E-STATE-STALE-ACROSS-YIELD`, `E-VER-INDEX-BOUNDS`, `W-REDUNDANT-CHECKED-OP`
* **Wall-2 TCB Impact:** `+0 LOC` (SSA path-fact extraction runs in `P1.0`/`P1.5`/`P6`; Wall 2 independently verifies the emitted ground `GFC1 v2` `0x06 Farkas` / `0x08 EuclidScale` / `0x0B IntervalCert` certificates over `M0-ANF`)

### 1. Context
Flow-sensitive refinement (`if a >= b { a - b }`, `if order is .Paid { order.ship(...) }`) is one of Gift v1.0's highest-leverage ergonomic breakthroughs (eliminating redundant `-?` and `catch` noise while proving bounds statically). However, **unsound flow-fact retention** is the #1 bug class in flow-typed languages:
1. **Mutable `var` Aliasing & Stale Narrowing (The TypeScript/Kotlin Bug):** If `var bal = 100.00; if bal >= amt { debit(var bal, fee); bal - amt }`, retaining the pre-mutation fact `bal >= amt` across `debit(var bal, fee)` silently proves an *unsound* subtraction that underflows at runtime! Similarly, mutating `arr[i] = new_val` must invalidate prior facts about `arr[j]` unless $\Phi \models i \neq j$.
2. **Loop Back-Edge Havoc (The Naive-Flow Bug):** If `var x = 10` enters `while cond { x = x - 1 }`, carrying entry fact `x == 10` around the loop back-edge without widening/killing `Mod(L)` would falsely "prove" `x - 1 >= 0` on every iteration!
3. **Durable `PersistedCps` Suspension Cliff:** If `let order: Order<Paid> = Order.load<Paid>(id)?` checks `order.funded_usd >= payout`, and then suspends across `Events.await_approval(...)` (a 3-day `GSP2` checkpoint), local immutable snapshot facts (`order_0.funded_usd >= payout`) remain mathematically true of the historical snapshot, **whereas live-database state facts** (`db_state(order.id) == Paid`, `db_version(order.id) == 3`) are invalidated by concurrent transactions during suspension!

### 2. Considered Options
1. **Option A — Restrict Flow Facts Strictly to `let` Bindings & Loop-Free Blocks (Zero `var` Tracking):** Ban flow-sensitive arithmetic and narrowing on any `var` binding or inside loops.
2. **Option B — Unversioned Predicate Store with Ad-Hoc Invalidation (TypeScript/Kotlin Style):** Store predicates directly on variable names (`bal >= amt`) and heuristically delete predicates mentioning `bal` on reassignment (failing on compound paths `a.b`, `arr[i]`, or transitive equalities `let c = bal; bal = 0`).
3. **Option C — Formal SSA-Versioned $\Phi$ with Exact Gen/Kill Equations Across `var` Mutation, Loop $\phi$-Havoc, and `PersistedCps` Yields (Selected):** Thread an SSA-versioned path-condition conjunction $\Phi$ alongside place map $\Gamma(p) = (T, \text{mut}, \text{own}, \text{sec}, v)$ and apply exact, sound Gen/Kill equations at every mutation, loop header, and CPS yield boundary.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Ban `var` & Loops from $\Phi$) Was Rejected:**
  * *Collapses Real-World Usability:* `design` fields (`var eur_nostro`, `var released_usd`) and `for i in 0..n` loop accumulators are *precisely* where flow-SMT arithmetic eliminates the most boilerplate (MP1 `eur_nostro - leg.bought`, Zone A `BoundedFold` indexing).
* **Why Option B (Unversioned Name-Keyed Store) Was Rejected:**
  * *Transitive-Equality Unsoundness & Frame Loss:* Deleting facts mentioning `bal` either loses historical `old(bal)` relations needed for `conserves` proofs (`bal_1 + dst_1 == bal_0 + dst_0`) or misses transitive aliasing through `let snap = bal` or indexed places `arr[i]`.

### 4. Locked Decision

Every typing judgment in Core $\lambda_{\text{Gift}}$ v2 carries $(\Gamma, \Phi)$ where $\Gamma(p)$ tracks the current SSA version $v \in \mathbb{N}$ of every live place $p$, and $\Phi$ is a monotone conjunction of quantifier-free predicates over **immutable SSA-versioned symbols $p^{(v)}$**. Because old symbols $p^{(v)}$ are never overwritten, historical facts remain 100% sound forever while `Kill` simply advances the active version in $\Gamma$:

#### 4.1 Exact Gen/Kill Dataflow Table

| Program Construct / Event | $\Gamma$ Transition (**Kill** of Active Binding) | $\Phi$ Transition (**Gen** of New Facts) | Soundness Guarantee |
| :--- | :--- | :--- | :--- |
| **1. `var` Assignment (`x = rhs`)** | Advance version $\Gamma' = \Gamma[x \mapsto v+1]$ (old $x^{(v)}$ facts no longer apply to current `x`) | $\Phi' = \Phi \land (x^{(v+1)} = \llbracket \text{rhs} \rrbracket)$ + base range / type refinement of `T` | Historical `old(x)` ($x^{(v)}$) stays intact for `conserves`; stale guards on $x^{(v)}$ can never prove bounds on $x^{(v+1)}$. |
| **2. Call-Site `var` (`f(var x)` / `x.on_op(...)`)** | Advance version $\Gamma' = \Gamma[x \mapsto v+1]$ (and any modified `design` `var` fields) | $\Phi' = \Phi \land \text{Post}_f(x^{(v)}, x^{(v+1)}) \land \text{Frame}_{\text{Hoare}}(\text{untouched fields})$ | Untouched bare/`var` fields get automatic `f^{(v+1)} == f^{(v)}`; modified fields get only `f`'s proven `spec` postconditions. |
| **3. Indexed Place Write (`arr[i] = val`)** | Advance array version $\Gamma' = \Gamma[\text{arr} \mapsto v+1]$ | $\Phi' = \Phi \land (\text{len}(\text{arr}^{(v+1)}) = \text{len}(\text{arr}^{(v)})) \land \text{VecSet}(\text{arr}^{(v+1)}, \text{arr}^{(v)}, i, \text{val})$ | Facts about `arr[j]` survive iff $\Phi \models j \neq i$ (via `0x18 VecSet` / `0x13 MapRoW`), never unsoundly across aliasing indices. |
| **4. Branch & Diverging Guard (`if c { fail ... }`)** | True branch: $\Gamma^+$; False/post-diverge: $\Gamma^-$ | True: $\Phi \land \llbracket c \rrbracket$; Post-diverge: $\Phi \land \neg\llbracket c \rrbracket$ | `if src < amt { fail ... }` injects $src^{(v)} \ge amt^{(v)}$ for all subsequent lines. |
| **5. Loop Header (`for` / `while c`)** | **Loop-Carried Havoc:** $\forall x \in \text{Mod}(L)$, assign fresh $\phi$-version $x^{(\phi)}$ (kills entry equality $x = x_{\text{pre}}$) | **Gen Inductive Facts Only:** (a) unmodified `let`/`var` facts survive; (b) `for i in lo..hi` injects $lo \le i < hi$; (c) `design` `spec` invariants & Engine 3 (`Spacer` CHC) invariants re-verified by 4 Hoare VCs; (d) `while c` injects $\llbracket c \rrbracket$ in body and $\neg\llbracket c \rrbracket$ on exit. | Zero unsound carry-over from iteration 0 to iteration $k$; `i + 1 <= hi` discharges in `<0.1ms` in Tier 1. |
| **6. `PersistedCps` Yield (`Yield<_> \in \varepsilon`)** | **Persistent Decay (`TS-CPS-2`):** Every live persistent `d: D<S>` is demoted in $\Gamma$ to `StaleView<D<S>>` (preserving snapshot version $d^{(v)}$) | **Kill Live-DB Predicates / Keep Snapshot Facts:** Pure value facts on `let` locals and immutable snapshot fields (`d^{(v)}.paid_at`, `d^{(v)}.funded_usd`) remain in $\Phi$; live-DB-state & mutability witness predicates are **killed** until `Design.reenter<S>(d)` generates fresh post-reload version $d^{(v+1)}$ inside `!CPS Db.tx`. | Prevents both Zombie Resurrection (ADR-044) and stale post-yield arithmetic/typestate assumptions. |

#### 4.2 Why MVS-2A Makes SSA Gen/Kill 100% Exact (Zero Pointer Aliasing)
Because Gift v1.0 enforces **MVS-2A (Law 15)**—zero `&mut` aliasing references, zero raw pointers in Zone A/B, and disjoint call-site `var` arguments (`E-MVS-ALIAS-INDEX`, `E-MVS-PARALLEL-VAR-RACE`)—the modified-variable set $\text{Mod}(s)$ of every statement, call, and loop is **100% syntactically exact**. There is zero hidden heap aliasing that can silently invalidate a fact in $\Phi$.

### 5. Formal & Practical Consequences
* **Formal:** Eliminates all three classic flow-typing soundness cliffs (`var` mutation, loop back-edges, and durable CPS yields) while preserving complete historical SSA relations for `conserves` and `old(...)` verification, with `+0 LOC` Wall 2 TCB expansion.
* **Practical:** Developers write natural guarded math (`if eur_nostro < leg.bought { fail ... }; eur_nostro = eur_nostro - leg.bought`) and bounded loops (`for i in 0..n { ... i + 1 ... }`) with zero false positives and zero runtime overflow panics.

### 6. Cross-References
* `29_PARETO_ZERO_BOILERPLATE_REFINEMENT_AND_ARITHMETIC.md` (§3.1–§3.2)
* `33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md` (§2.1–§2.3)
* **ADR-021** (MVS-2A), **ADR-044** (`StaleView` Decay), **ADR-047** (Flow-Sensitive Arithmetic), **ADR-060** (`Design.reenter<S>`)

---

## ADR-059: Single-Parameter Repeated-Use Semantics for 1-Level `_` Placeholders (`_.a - _.b` Legal; Nested `foo(bar(_))` & Multi-Param `_ + _` Banned)

* **Status:** Locked (Milestone 36 SSOT Conflict Resolution; **explicitly supersedes** M35 Doc 33 §3.3 positional multi-arg draft and aligns 100% with Doc 36 §2.4 & `ADR-051`)
* **Milestone Lineage:** M30 Track 4 (Pratt `x => expr` + 1-level `_`) $\rightarrow$ M35 Conflict: Doc 33 §3.3 drafted Scala-style positional multi-arg (`_ + _` $\to$ `(__p0, __p1) => __p0 + __p1`, rejecting `_.a && _.b`), while Doc 36 §2.4 & `ADR-051` locked single-param repeated-use (`_.funded_usd - _.refunded_usd` & `_.status == .Paid && _.total > 100.00`) $\rightarrow$ M36 (Permanent SSOT reconciliation)
* **Primary Diagnostics:** `E-SYN-NESTED-PLACEHOLDER`, `E-SYN-MULTI-PLACEHOLDER`, `E-SYN-PLACEHOLDER-CONTROL-BARRIER`, `E-SYN-NO-PIPE-CLOSURE`
* **Wall-2 TCB Impact:** `+0 LOC` (pure `P0.5` syntactic desugaring to standard Pratt `__arg => expr` before `P1.0` type inference)

### 1. Context
A ruthless cross-document audit between M35 Doc 33 (`33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md` §3.3) and M35 Doc 36 (`36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md` §2.4 & MP1 L161) / `ADR-051` revealed a **direct semantic contradiction** on how multiple `_` tokens inside a single 1-level placeholder expression bind:
* **Doc 33 §3.3 (Positional Multi-Arg Draft):** Bound each `_` to a *distinct* positional parameter (`_ + _` $\to$ `(__p0, __p1) => __p0 + __p1`), which made `orders |> filter(_.status == .Paid && _.total > 100.00)` and `sum(escrows, _.funded_usd - _.refunded_usd)` **compile errors** (`E-TYP-PLACEHOLDER-ARITY`)!
* **Doc 36 §2.4 & `ADR-051` (Single-Param Repeated-Use):** Bound all depth-1 `_` tokens to the **same** single parameter `__arg`, making `_.funded_usd - _.refunded_usd` and `_.status == .Paid && _.total > 100.00` valid while banning 2-arg `_ + _`.

Because Gift enforces **Law 25 (100% Zero-Drift SSOT)**, this contradiction must be formally adjudicated and locked once and for all.

### 2. Considered Options
1. **Option A — Scala-Style Positional Multi-Arg (`_ + _` Valid, `_.a - _.b` Banned):** Follow Doc 33 §3.3; each `_` creates a fresh parameter `__p0, __p1, ...`.
2. **Option B — Type-Directed Hybrid (1-Arg Repeated-Use if Expected Arity is 1, Positional Multi-Arg if Expected Arity is $\ge 2$):** Infer whether `_` repeats or increments based on the callee's expected function arity.
3. **Option C — Strictly Single-Parameter Repeated-Use (`_.a - _.b` Legal; Nested `foo(bar(_))` & Multi-Param `_ + _` Statically Banned) (Selected):** Every 1-level `_` `ArgScope` desugars type-independently to a **1-argument** Pratt lambda `__arg => expr[_ := __arg]`. Multi-argument lambdas (`fold(0, (acc, x) => acc +? x)`) MUST always use explicit Pratt syntax.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Positional Multi-Arg `_ + _`) Was Rejected:**
  * *Optimizes the Wrong 1% While Breaking the Dominant 99%:* In real-world stateful backend and `RelPlan` query code (MP1–MP5), compound single-record predicates and projections (`filter(_.status == .Paid && _.total > 100.00)`, `sum(escrows, _.funded_usd - _.refunded_usd)`, `filter(_.created_at >= lo && _.created_at < hi)`) are **10x more frequent** than 2-argument binary folds (`fold(0, _ + _)`). Breaking `_.a - _.b` is Scala's single most notorious placeholder annoyance.
  * *Hidden Evaluation-Order & Non-Commutative Traps:* In `fold(init, _ - _)` or `sort_by(_ < _)`, positional `_` hides which argument is the accumulator vs. current element (causing reversed-subtraction bugs), whereas `(acc, x) => acc - x` is self-documenting.
* **Why Option B (Type-Directed Hybrid) Was Rejected:**
  * *Breaks Type-Independent `P0.5` Parsing & Human Readability:* A human reader (or LLM) looking at `f(_.a, _.b)` or `g(_ + _)` cannot tell whether two `_`s refer to the *same* value (`x + x`) or *two different* values (`a + b`) without chasing `g`'s type signature across modules. That violates **D1 (Readability)** and **D4 (LLM `pass@1`)**.

### 4. Locked Decision

#### 4.1 Exact `P0.5` Single-Parameter Desugaring Rule $\mathcal{D}_{\_}(e)$
1. **Placeholder Scope Root (`ArgScope`):** A direct call/method/pipeline argument `f(..., e, ...)` or `x |> f(..., e, ...)`, or the immediate RHS of a `let`/`var` with an explicit 1-arg function type `let p: fn(T) -> U = e`.
2. **Transparent vs. Barrier Nodes (Preserved from Doc 33 §3.2):**
   * *Transparent:* `.field`, `.0`, `[idx]`, unary/binary ops (`+`, `-`, `*`, `&&`, `||`, `==`, `is`, `as`, `??`), postfix `?`, grouping `(e)`, and method-call **receiver** position (`_.tags.contains("vip")`).
   * *Hard Barriers:* Any inner call argument `g(..., arg, ...)` (starts a *new* `ArgScope`), any explicit `x => body`, and any control block (`{ ... }`, `if`, `match`, `for`, `while`, `with`, `parallel`, `race`).
3. **Single-Parameter Repeated-Use Desugaring:**
   If an `ArgScope` root $e$ contains $k \ge 1$ transparent `_` leaves (and zero nested `ArgScope`s containing `_`), `P0.5` rewrites $e$ **deterministically and type-independently** in $O(N)$ to:
   $$\mathcal{D}_{\_}(e) \;=\; \texttt{\_\_arg} \;\Rightarrow\; e\big[\_ \mapsto \texttt{\_\_arg}\big]$$
4. **Three Hard Static Bans (All with `MachineApplicable` Quick-Fixes):**
   * **Nested `_` Ban (`E-SYN-NESTED-PLACEHOLDER`):** `foo(bar(_))` (when `bar` is not expecting a 1-arg lambda, or any outer `_` enclosing an inner `ArgScope` with `_` like `filter(_.items |> any(_.qty > 5))`) fails with a `MachineApplicable` fix expanding the outer expression to explicit `x => ...`.
   * **Multi-Parameter Ban (`E-SYN-MULTI-PLACEHOLDER`):** Passing a `_`-desugared 1-arg lambda to a parameter expecting arity $m \ge 2$ (e.g., `nums |> fold(0, _ + _)`) fails deterministically at `P1.0` with a `MachineApplicable` fix rewriting to `(acc, x) => acc + x`.
   * **Control-Barrier Ban (`E-SYN-PLACEHOLDER-CONTROL-BARRIER`):** Using `_` inside `{ ... }`, `if`, `match`, `for`, `while`, or `with` fails at `P0.5`, requiring explicit `x => { ... }`.

#### 4.2 Authoritative M36 Truth Table (Superseding Doc 33 §3.4)

| Gift v1.0 Expression | Valid? | Exact Desugaring / Diagnostic |
| :--- | :---: | :--- |
| `orders \|> filter(_.status == .Paid && _.total > 100.00)` | **Yes** | `filter(orders, __arg => __arg.status == .Paid && __arg.total > 100.00)` |
| `sum(escrows, _.funded_usd - _.refunded_usd)` | **Yes** | `sum(escrows, __arg => __arg.funded_usd - __arg.refunded_usd)` |
| `orders \|> filter(_.tags.contains("vip"))` | **Yes** | `filter(orders, __arg => __arg.tags.contains("vip"))` |
| `nums \|> fold(0, (acc, x) => acc +? x)` | **Yes** | Explicit 2-arg Pratt lambda (crystal-clear accumulator order) |
| `orders \|> map(o => o.items \|> filter(_.qty > 5))` | **Yes** | Outer explicit `o =>`, inner 1-level `_` (zero nested `_`) |
| `nums \|> fold(0, _ + _)` | **No** | **`E-SYN-MULTI-PLACEHOLDER`** (1-arg `_` passed to 2-arg `fold`) $\to$ fix: `(a, b) => a + b` |
| `orders \|> filter(_.items \|> any(_.qty > 5))` | **No** | **`E-SYN-NESTED-PLACEHOLDER`** $\to$ fix: `o => o.items \|> any(_.qty > 5)` |
| `orders \|> map(format_id(_))` | **No** | **`E-SYN-NESTED-PLACEHOLDER`** / scope error $\to$ fix: `orders \|> map(format_id)` or `o => format_id(o)` |
| `orders \|> filter({ let t = _.total; t > 0 })` | **No** | **`E-SYN-PLACEHOLDER-CONTROL-BARRIER`** $\to$ fix: `o => { ... }` |

### 5. Formal & Practical Consequences
* **Formal:** Permanently resolves the M35 Doc 33 vs. Doc 36 contradiction; keeps placeholder elaboration 100% type-independent and $O(N)$ in `P0.5` with zero Wall 2 impact.
* **Practical:** Every single-entity query predicate (`_.a == .X && _.b > 0`) and projection (`_.funded - _.refunded`) is effortless, while multi-arg reductions (`(acc, x) => ...`) stay explicit and bug-free.

### 6. Cross-References
* `36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md` (§1.4, §2.4, MP1–MP3)
* `33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md` (§3 — §3.3/§3.4 superseded by this ADR)
* **ADR-007** (Pratt `x => expr`), **ADR-051** (1-Level `_` Placeholder Lambdas)

---

## ADR-060: `Design.reenter<S>(stale)` Linear `StaleView` Consumption & `Design<*>` Existential Typestate Wildcard (`*` vs. `_`)

* **Status:** Locked (Milestone 35 `36_...md` §1.6–§1.7 & §2.5–§2.6 $\rightarrow$ Milestone 36 Typestate × CPS Ergonomics & Syntax Disambiguation Lock; extends `ADR-044`)
* **Milestone Lineage:** M32 Track 3 (First-class `states {}` typestate) $\rightarrow$ M33 (`ADR-044` `TS-CPS-1..3` automatic `StaleView<D<S>>` decay across CPS yields) $\rightarrow$ M35 (`36_...md` `Order.reenter<S>(stale)`, `load_any(id)` + typestate `match`, and `Design<*>` replacing `Design<_>`) $\rightarrow$ M36 (Linear consumption & `*` vs. `_` lock)
* **Primary Diagnostics:** `E-STATE-STALE-ACROSS-YIELD`, `E-MEM-LINEAR-SPLIT`, `E-EFF-CPS-IN-NONCPS`, `E-TYP-STATE-FIELD-UNAVAILABLE`, `E-SYN-EXISTENTIAL-STAR-REQUIRED`
* **Wall-2 TCB Impact:** `+0 LOC` (linear consumption checked by `P4` MVS-2A; `reenter` lowers to standard `std.db` `SELECT ... FOR UPDATE` + `CpsTenantHeader` MAC verification; `Design<*>` erases to the tagged state enum)

### 1. Context
Milestone 33 (`ADR-044`) closed the **Zombie Resurrection** attack by automatically decaying live `Order<Paid>` handles into read-only `StaleView<Order<Paid>>` across `PersistedCps` yields (`TS-CPS-2`). However, auditing the resulting M33 Masterpieces (`24_...md` MP1 & MP2) exposed **three sharp ergonomic and safety leaks**:
1. **Broken Identity Lineage on Post-Yield Reload (MP2 L300, L334):** After `order` decayed to `StaleView<Order<RefundPending>>` across `Events.await_approval(...)`, M33 forced the engineer to write `let live = Order.load<RefundPending>(proposal.order_id)?`. Because `Order.load` took a raw `OrderId` instead of consuming `order`, a developer could accidentally pass the *wrong* `OrderId`, bypass optimistic version verification (`version == order.version`), or leave the old `StaleView` handle live alongside the refreshed handle.
2. **Rigid Single-State Loading & `state_payload()` Ceremony:** `Escrow.load<Funded>(id)?` conflated storage failures (`DbErr`) with business state mismatches (`AlreadySettled`), while `order.state_payload().paid_at` added useless method ceremony to read a state-specific field.
3. **Visual & Grammatical Overload of `_` in `Vec<Escrow<_>>` (MP1 L162):** Using `_` inside `Escrow<_>` to mean *existential "any state"* collided with Gift's existing meanings of `_` (type-inference hole `Vec<_>`, pattern wildcard, wire tombstone `_ #N`, and 1-level placeholder lambda `_.funded_usd`). In particular, `spec MultiCurrencyConservation(escrows: Vec<Escrow<_>>)` looked like an illegal uninferred type hole in an `export` signature!

### 2. Considered Options
1. **Option A — Keep Manual `Design.load<S>(id)` & Keep `Design<_>` for Both Inference Holes and Existential States:** Retain M33's post-yield reload API and overload `_` contextually inside `Design<...>`.
2. **Option B — Auto-Reload `StaleView<D<S>>` Implicitly on Any `on` Call:** Hide the `SELECT ... FOR UPDATE` and `StaleState` failure behind implicit compiler-inserted DB round-trips whenever a user calls `stale.ship(...)`.
3. **Option C — Linear `Design.reenter<S>(stale)` Consumption + `Design.load_any(id)` Typestate `match` + Dedicated `Design<*>` Existential Wildcard (`*` vs. `_`) (Selected):** Make post-yield re-entry consume `StaleView` linearly inside `!CPS Db.tx`, separate storage errors from state checks via `load_any(id) -> Design<*>`, and reserve `*` exclusively for existential typestate quantification.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Manual `load<S>(id)` + Overloaded `Design<_>`) Was Rejected:**
  * *Silent ID-Swap & Lost Optimistic-Version Check:* `Order.load<S>(some_other_id)` drops both the `expected_version` and `CpsTenantHeader` lineage carried by `StaleView<Order<Prev>>`.
  * *Ambiguity Between Inference Hole and Existential Type:* In `fn f(e: Escrow<_>)`, `_` in a signature violates `E-TYP-EXPORT-SIG-REQUIRED` (type holes are banned in `export` signatures!). Giving existential typestate its own unambiguous symbol `*` makes `export fn audit(e: Escrow<*>)` immediately legal and crystal-clear.
* **Why Option B (Implicit Auto-Reload on `StaleView`) Was Rejected:**
  * *Hidden Network I/O & Hidden Transaction Boundaries:* Silently opening a Postgres transaction and re-fetching a row behind `stale.ship(...)` violates Gift's explicit capability (`with Db`) and explicit failure (`! StaleState`) principles, hiding latency spikes and concurrency conflicts from code review.

### 4. Locked Decision

#### 4.1 Linear `Design.reenter<TargetState>(stale)` Protocol
For every persistent `design D in Db`, the compiler synthesizes a canonical zero-boilerplate re-entry operation:
```gift
D.reenter<S>(stale: StaleView<D<*>>) -> D<S> ! DbErr | StaleState with Db
```
1. **Linear Consumption (`P4` MVS-2A):** `stale` is consumed linearly (affine-exact). Attempting to call `D.reenter` twice on the same `stale` handle or use `stale` after re-entry fails statically with **`E-MEM-LINEAR-SPLIT`**.
2. **`!CPS Db.tx` Barrier:** Must execute inside `with Db.tx(...)` (`!CPS` enforced by `P2.0`, `E-EFF-CPS-IN-NONCPS`).
3. **Cryptographic & Optimistic Lineage Check:** Automatically extracts `(stale.id, stale.version, stale.tenant_brand)` from the consumed handle, verifies the `CpsTenantHeader` MAC (Law 18), executes `SELECT ... FOR UPDATE WHERE tenant_id = $t AND id = $id`, and asserts `state_tag == S && version == stale.version`:
   * If concurrent modification occurred $\to$ returns `Fail(StaleState { expected_state: S, actual_state, expected_ver, actual_ver })`.
   * If valid $\to$ returns a fresh, live transactional witness `D<S>`.

#### 4.2 `Design.load_any(id)` + Typestate `match` Narrowing + Direct Field Projection
* `D.load_any(id: D.Id) -> D<*> ! DbErr with Db` loads an aggregate in *any* valid state, cleanly separating storage failures (`DbErr`) from domain state checks:
  ```gift
  match Escrow.load_any(escrow_id)? {
    var funded is .Funded => funded.settle(quote, key)?
    .Settled | .Refunded  => fail EscrowDomainErr.AlreadySettled
  }
  ```
* Once narrowed to `D<Paid>`, state-payload fields (`order.paid_at`, `order.tx_ref`) project directly as total field reads (retiring `order.state_payload()`); reading another state's field fails statically with **`E-TYP-STATE-FIELD-UNAVAILABLE`**.
* Unit states with zero payload fields omit empty braces (`state = .Released`, enforced by `gift fmt`).

#### 4.3 `Design<*>` Existential Typestate Wildcard (`*` vs. `_`)
```ebnf
TypeArg ::= "*" | TypeRef | ConstExpr   (* "*" valid ONLY for typestate parameter of a `design` *)
```
* **`*` (Existential Typestate Quantification):** Means *"exists some valid state $S \in \mathcal{S}_D$"* (`Vec<Escrow<*>>`, `Order.load_any(id) -> Order<*>`, `StaleView<Order<*>>`). Valid in `export` signatures and `spec` parameters.
* **`_` (Strictly Reserved for 4 Orthogonal Uses):** (1) Local type-inference hole (`let xs: Vec<_> = ...`), (2) `match`/`let` wildcard pattern, (3) wire tombstone (`_ #4`), and (4) 1-level placeholder lambda (`_.total > 0`).
* **LL(1) Disjointness:** Inside `TypeArgs ::= "<" ... ">"`, `*` is never a valid prefix of `TypeRef` or `ConstExpr`, so `LA(1) == "*"` is 100% LL(1) unambiguous and never collides with binary multiplication `*` (which requires a preceding operand).
* Using `Design<_>` in an `export` signature or `spec` parameter emits **`E-SYN-EXISTENTIAL-STAR-REQUIRED`** (`MachineApplicable` fix replacing `_` with `*`).

### 5. Formal & Practical Consequences
* **Formal:** Strengthens `TS-CPS-1..3` with linear consumption of `StaleView`, eliminates post-yield ID-swap bugs, separates existential typestate `*` cleanly from inference holes `_`, and preserves `+0 LOC` Wall 2 TCB.
* **Practical:** Durable Saga workflows (MP2) become both shorter and safer (`let live = Order.reenter<RefundPending>(order)?`), and `match Escrow.load_any(id)?` makes state-machine dispatch read like idiomatic algebraic pattern matching.

### 6. Cross-References
* `36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md` (§1.6–§1.7, §2.5–§2.6, MP1–MP2)
* `APPENDIX_A_FROZEN_EBNF.ebnf` (§6, §8)
* **ADR-009** (First-Class Typestate), **ADR-044** (`StaleView<D<S>>` Decay), **ADR-058** ($\Phi$ Gen/Kill Across CPS Yields)

---

## ADR-061: Universal `spec Name(params)` Bindings & Default `by smt` Elision Without Evidence-Lattice Weakening

* **Status:** Locked (Milestone 35 `36_...md` Bug 7 & §1.7 $\rightarrow$ Milestone 36 `spec` Ergonomics & Law 13 Lock)
* **Milestone Lineage:** M29 Track 4 (Unified zero-`@` `spec` construct) $\rightarrow$ M30 Track 8 (9-clause natural reading flow & `by smt` default — ADR-014) $\rightarrow$ M33 (`24_...md` MP1 L161 dummy `fn -> Bool { true }` scope hack & 10x redundant `by smt` noise) $\rightarrow$ M35 (`36_...md` Bug 7, `APPENDIX_A` L78) $\rightarrow$ M36 (Universal `spec Name(params)` & strict Law 13 preservation lock)
* **Primary Diagnostics:** `W-FMT-REDUNDANT-BY-SMT`, `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`, `E-VER-SPEC-FALSIFIED`, `E-VER-TRUST-EXPIRED`
* **Wall-2 TCB Impact:** `+0 LOC` (`spec Name(params)` lowers to standard universally quantified $\forall \vec{p}: \vec{T}$ VCs in `P5/P6`; default `by smt` emits identical `Evidence::Proven` `GFC1 v2` bundles)

### 1. Context
Milestone 35's ruthless audit (`36_...md` Bug 7 & §1.7) uncovered two defects in how `spec` blocks were authored in M33 Masterpieces:
1. **The Dummy `fn -> Bool { true }` Scope Hack (MP1 L161–166):** Because M34 `SpecDecl` only supported `spec Name (for | on Path)? { ... }`, cross-entity invariants spanning multiple independent aggregates (such as `MultiCurrencyConservation` over `escrows: Vec<Escrow<*>>` and `book: TreasuryBook`) had **no way to bind universally quantified parameters**. MP1 resorted to declaring a vacuous `fn settlement_conserves(escrows: Vec<Escrow<_>>, book: TreasuryBook) -> Bool { true }` whose parameters weren't even lexically in scope for the `conserves` clauses beneath it!
2. **10x Redundant `by smt` Ceremony:** Even though M30 Track 8 had established `by smt` as the default evidence tier, MP1–MP3 repeated `by smt` 10 times (13 times including MP4), adding pure visual clutter and raising a governance question: *does eliding `by smt` risk accidentally weakening the Evidence Lattice (`Proven ≻ Dst ≻ Trust`, Law 13)?*

### 2. Considered Options
1. **Option A — Require Explicit `forall (x: T)` Quantifier Prefix on Every Clause & Mandatory Explicit `by smt` Everywhere:** Force `conserves forall (escrows: Vec<Escrow<*>>, book: TreasuryBook) ... by smt` on every single clause.
2. **Option B — Allow Omitted `by ...` to Auto-Fallback from `Proven` to `Dst` on Timeout:** Silently downgrade unprovable omitted-evidence clauses to `by dst` so builds never fail.
3. **Option C — Universal `spec Name(params)` Parameter List + Default `by smt` Elision Strictly Locked to `Evidence::Proven` + `W-FMT-REDUNDANT-BY-SMT` Lint (Selected):** Bind universally quantified parameters once in the `spec` header, keep omitted `by ...` strictly equivalent to `Evidence::Proven` (`by smt`) with **zero silent downgrade**, and lint redundant bare `by smt`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Per-Clause `forall` + Mandatory `by smt`) Was Rejected:**
  * *Ceremony & Keyword Bloat:* Adding `forall` would either violate the 30-Global-Keyword Freeze (Law 6) or repeat the exact same parameter list across 3–5 `conserves`/`must` clauses inside one `spec` block, while forcing `by smt` on every clause adds 100% redundant noise (`-100%` eliminated in M35).
* **Why Option B (Silent Fallback to `by dst` on Timeout) Was Rejected:**
  * *Catastrophic Violation of Law 13 (Evidence Lattice) & Law 11 (Honesty):* Silently downgrading a `must` invariant from mathematical proof (`Evidence::Proven`) to simulation (`Evidence::Dst`) hides proof regressions in CI and enables silent proof laundering. In Gift, downgrading from `Proven` to `Dst` or `Trust` MUST ALWAYS be an explicit, code-reviewed `by dst(...)` or `by trust(...)` opt-in.

### 4. Locked Decision

#### 4.1 Universal `spec Name(params)` Grammar & Semantics
`APPENDIX_A_FROZEN_EBNF.ebnf` §7 locks:
```ebnf
SpecDecl ::= "spec" Ident ( "(" ParamList? ")" )? ( ( "for" | "on" ) Path )? "{" SpecClause* "}"
```
* **100% LL(2) Disjointness:** Immediately after `"spec" Ident`, `LA(1) == "("` unambiguously starts universal parameter bindings; `LA(1) ∈ { "for", "on" }` starts target binding; `LA(1) == "{"` starts the body. Zero conflict with any other top-level or `design`-nested construct.
* **Universal Scope Semantics:** Every parameter `(p_1: T_1, ..., p_k: T_k)` is bound in read-only scope across **all** `when`, `must`, `forbid`, `conserves`, `unique`, and `eventually` clauses inside the `spec` block, lowering to $\forall p_1: T_1, \dots, p_k: T_k$ in `P5/P6` VC extraction:
  ```gift
  export spec MultiCurrencyConservation(escrows: Vec<Escrow<*>>, book: TreasuryBook) {
    conserves sum(escrows, _.funded_usd - _.refunded_usd) + book.usd_nostro
    conserves sum(escrows, _.settled_eur) + book.eur_nostro + book.rounding_dust_eur
  }
  ```
* **Composition with `for` / `on`:** `spec TransferConservation(amt: PosCents) on Ledger.transfer { ... }` binds both the transition's implicit context (`self`, `old(self)`, `result`) and any auxiliary quantified variables cleanly.

#### 4.2 Default `by smt` Elision & Law 13 Evidence-Lattice Invariance
| Surface `spec` Clause | Effective Evidence Tier | Wall 2 Requirement (`--strict`/`--release`) | Linter / Formatter Rule |
| :--- | :---: | :--- | :--- |
| `must P` *(no `by` clause)* | **`Evidence::Proven`** (6-engine Wall 1 $\to$ `GFC1 v2`) | **Mandatory valid `GFC1 v2` (`0x01..0x19`)** | **Canonical default** (shortest syntax = strongest proof!) |
| `must P by smt` *(bare, no args)* | `Evidence::Proven` | Mandatory valid `GFC1 v2` | **`W-FMT-REDUNDANT-BY-SMT`** (`MachineApplicable` fix removes bare `by smt`) |
| `must P by smt(timeout: 500ms)` | `Evidence::Proven` | Mandatory valid `GFC1 v2` | Allowed (explicit non-default option) |
| `must P by induction(n)` / `by rank(r)` / `by poly_cone` / `by interval_cert` | **`Evidence::Proven`** | Mandatory valid `GFC1 v2` | Allowed (explicit engine/tactic hint) |
| `must P by dst(seeds: 100_000)` | **`Evidence::Dst`** | Full CI DST run; **cannot feed `Proven`** | Explicit downgrade (code-reviewable) |
| `must P by trust(reason:, ticket:, expires:)` | **`Evidence::Trust`** | Runtime `CoreErr` guard + unexpired ISO-8601 date | Explicit time-bombed escape hatch (`E-VER-TRUST-EXPIRED`) |

**Invariance Theorem:** Eliding `by smt` makes **the most concise syntax (`must P`) strictly equal to the strongest Evidence Lattice tier (`Evidence::Proven`)**. Weakening an obligation to `Dst` or `Trust` always requires *more* explicit, auditable tokens (`by dst(...)`, `by trust(...)`), never fewer.

### 5. Formal & Practical Consequences
* **Formal:** Eliminates MP1's broken dummy-function scope hack, preserves 100% LL(2) grammar and Law 13 (`Proven ≻ Dst ≻ Trust`) non-weakening, and adds `+0` global keywords and `+0 LOC` Wall 2 TCB.
* **Practical:** Multi-entity conservation theorems read like pure mathematics (`export spec MultiCurrencyConservation(escrows: Vec<Escrow<*>>, book: TreasuryBook)`), and `W-FMT-REDUNDANT-BY-SMT` strips 100% of repetitive `by smt` tags automatically.

### 6. Cross-References
* `36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md` (Bug 7, §1.7, MP1)
* `APPENDIX_A_FROZEN_EBNF.ebnf` (§7 `SpecDecl`, `Evidence`)
* **ADR-014** (Unified `spec` & `by` Evidence), **ADR-060** (`Design<*>` Existential Wildcard), **ADR-062** (6-Engine Orchestrator & Honest Law 11 Boundary)

---

## ADR-062: 6-Engine Untrusted Formal Verification Orchestrator Boundary (Honest `Proven` vs. `Dst` Split Under Law 11 & `{syn, sha2}` Wall 2)

* **Status:** Locked (Milestone 35 `35_PARETO_FORMAL_POWER_FRONTIER_NONLINEAR_LIVENESS_CONCURRENCY.md` $\rightarrow$ Milestone 36 Formal Verification Architecture Boundary Lock; extends `ADR-012`, `ADR-015`, `ADR-039`, `ADR-050`)
* **Milestone Lineage:** M15–M22 (Dual-Wall `gift-verifier` `{syn, sha2}` & `GFC1 v2` — ADR-012) $\rightarrow$ M25–M26 (Law #1 Portfolio: `0x0A PolyCone`, `0x0B IntervalCert`, `Spacer` CHC, `MARCO` MUS — ADR-015, ADR-039) $\rightarrow$ M27 (Universe Closure #1 opcode map `0x01..0x19`) $\rightarrow$ M35 (`35_...md` 6-Engine Parallel Portfolio Orchestrator + Honest ~95% / ~5% Frontier) $\rightarrow$ M36 (Final Orchestrator Boundary & Law 11 Honesty Lock)
* **Primary Diagnostics:** `E-VER-WALL2-REJECT`, `E-TCB-UNKNOWN-OPCODE`, `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`, `E-VER-TRUST-EXPIRED`, `E-SOLVER-001`, `W-VERIFY-UNKNOWN`
* **Wall-2 TCB Impact:** **`+0 LOC` / `+0 crates`** (`gift-verifier` remains strictly `{syn, sha2}`, `#![forbid(unsafe_code)]`, zero solver, zero search, zero float, zero I/O; closed opcode set `0x01..0x19`)

### 1. Context
Production high-assurance systems (payment gateways, DeFi AMMs, multi-region escrows, consensus protocols) span **six distinct mathematical verification fragments**: (1) fast bounds/typestate/ledger conservation, (2) multi-variable `QF_LIA`/ADTs/bitvectors/strings, (3) inductive loops & multi-step state machines, (4) nonlinear polynomials ($x \cdot y \ge k$) & $\le 1\text{ ULP}$ rational/float enclosures, (5) relational $k$-safety hyperproperties (CALM ACI, idempotency, Mode 3 TINI `Secret<T>` non-interference), and (6) timed liveness & deadlock freedom (`eventually ... within D`).

At the same time, **Constitutional Law 11 (Fundamental Impossibility #1: Halting / Rice's Theorem / Matiyasevich `QF_NIA`)** and **Law 12 (Dual-Wall `{syn, sha2}` Hygiene)** impose two non-negotiable constraints:
1. Adding 6 sophisticated search/solver engines MUST NEVER expand Wall 2's Trusted Computing Base (`gift-verifier`) or introduce C++ FFI / solver bugs into the trusted kernel.
2. Gift MUST NEVER pretend to achieve "100% automatic completeness" or blur the boundary between a mathematically checked certificate (`Evidence::Proven`) and simulation/fuzzing (`Evidence::Dst`) or a time-bombed assumption (`Evidence::Trust`).

### 2. Considered Options
1. **Option A — Linear-Only Single-Engine SMT Verifier (`QF_LIA` Only, ~40–60% Coverage):** Refuse to support nonlinear AMMs, $k$-safety hyperproperties, or liveness proofs, pushing all of them into `by dst` or `by trust`.
2. **Option B — Trusted Multi-Solver Kernel (Trust `z3`/`cvc5`/`Spacer`/SDP Directly Without Proof Certificates):** Run all 6 engines inside the trusted compiler and accept `unsat` verdicts directly without Wall 2 re-checking.
3. **Option C — Untrusted 6-Engine Parallel Portfolio Orchestrator (Wall 1) Reducing Strictly to Closed `GFC1 v2` (`0x01..0x19`) Checked by `{syn, sha2}` Wall 2 + Honest Law 11 `Proven` vs. `Dst` vs. `Trust` Boundary (Selected):** Absorb all 6 engines (including structural reducers for CHC, $k$-safety, and `WF1` liveness) behind untrusted Wall 1, compile every `Proven` proof down to the closed 19-opcode `GFC1 v2` format checked in deterministic polynomial time by Wall 2, and escalate the mathematically undecidable ~5% frontier transparently via `MARCO` MUS $\to$ `by dst` $\to$ `by trust`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Linear-Only Verifier) Was Rejected:**
  * *Fails Real Fintech/DeFi & Distributed Requirements:* Leaves constant-product AMM invariants ($x \cdot y \ge k$), CALM commutativity/associativity, Mode 3 TINI non-interference, and `eventually Settled within 30s` completely unprovable—violating **Law 1 (Zero-Fear-of-Backend-Complexity)**.
* **Why Option B (Trusted Multi-Solver Kernel) Was Rejected:**
  * *Catastrophic TCB Explosion (~2,000,000+ LOC of C++):* `z3`, `cvc5`, SDP optimizers, and AI CEGIS loops have known soundness bugs, non-deterministic timeouts, and huge C++ attack surfaces. Trusting them directly violates **Law 12 (Dual-Wall Hygiene)** and **Law 11 #4 (TCB / Trusting Trust)**.

### 4. Locked Decision

#### 4.1 The 6 Untrusted Wall 1 Engines & Structural Reduction Architecture
All 6 engines execute strictly inside untrusted Wall 1 (`gift-verify`), fronted by an untrusted `GFTPC001` BLAKE3 proof cache (re-checked by Wall 2 in `--strict`/`--release`), with staged racing (**Phase A**: Engine 1 alone `<5ms`; **Phase B**: parallel fan-out, first valid `GFC1 v2` wins, sibling workers cancelled):

| Engine | Role & Fragment | Untrusted Wall 1 Mechanism | Reduction to Closed `GFC1 v2` (`0x01..0x19`) |
| :--- | :--- | :--- | :--- |
| **E1: Tier 1 In-Process (`<5ms`)** | ~78–82% of VCs: bounds, typestate, `conserves`, `BoundedMap` | Pure-Rust `i128` simplifier, capped CDCL(T), proof-forest EUF/ADT, `QF_IDL` SPFA, ground axioms | Emits `0x02 Rup`, `0x03..0x05` EUF/ADT, `0x06 Farkas` ($\lambda_i = 1$), `0x07..0x09`, `0x10..0x19` directly |
| **E2: `cvc5` + `carcara`** | ~6–8%: multi-var `QF_LIA`, `QF_DT`, `QF_BV`, bounded `QF_S` | Persistent warm `cvc5` subprocess pool (zero C++ FFI) + Rust `carcara` Alethe elaborator | Lowers Alethe to `0x02..0x08`, `0x11`, `0x17..0x18`; **fail-closed** on Alethe `hole`/`trust` in `--strict` |
| **E3: `z3` + `Spacer` CHC** | ~3–4%: loop (`BoundedFold`) & multi-step `design` invariants | Untrusted `(set-logic HORN)` invariant oracle; discards PDR trace | Instantiates **3/4 ground Floyd-Hoare VCs** (Base, Step, Safety, Termination) $\to$ certified by E1/E2/E4 |
| **E4: `PolyCone` + `IntervalCert`** | ~3–4%: nonlinear AMMs ($x \cdot y \ge k$), bonding curves, $\le 1\text{ ULP}$ | SDP/McCormick Positivstellensatz search + branch-and-bound Taylor-model boxes | Emits **`0x0A PolyCone`** (exact sparse `BigInt` polynomial identity) & **`0x0B IntervalCert`** (exact `BigRat` box cover) |
| **E5: `2x–4x` Self-Composition** | ~2–3%: Idempotency, CALM (Monotone/Comm/Assoc/Diamond), Mode 3 TINI | Lockstep $k$-copy product $\text{SelfComp}_k(f)$ mirrored deterministically by Wall 2 `ExtractVC` | Reduces $k$-safety to single-trace 1-safety VC $\to$ certified by E1/E2/E4 (`+0` new opcodes) |
| **E6: `WF1` Liveness Engine** | ~1–2%: `eventually P within D by rank(r)`, Timed MPST deadlock freedom | Lamport `WF1` weak-fairness decomposition into 5 ground single-step VCs (`VC-L1..L5`) | Each sub-VC certified by E1/E2/E4 (`+0` new opcodes) |

#### 4.2 Wall 2 (`gift-verifier`) Closed-TCB Invariant
* **Dependencies:** Strictly `{syn, sha2}` (`#![forbid(unsafe_code)]`, zero solver, zero search, zero IEEE-754 floats, zero I/O, zero network, `prealloc <= remaining / min_elem`).
* **Closed Opcode Set:** `0x01..0x0B` and `0x10..0x19` ONLY. Opcodes `0x00`, `0x0C..0x0F`, `0x1A..0xFE` fail closed (`E-TCB-UNKNOWN-OPCODE`); `0xFF DevHole` is a hard error in `--strict`/`--release` (`E-VER-WALL2-REJECT`).
* **Non-Vacuity & Binding:** Re-parses `core_m0` AST with `syn`, verifies `ast_fn_sha256` & `vc_sha256` (including canonical $k$-copy & `WF1` VCs), checks `0x0005 WITNESS` (`AntiTautologyWitness`: `SAT(spec) && SAT(!spec)`), and verifies trailing `SHA-256("GIFT:GFC1:FILE:V1\0" || ...)`.

#### 4.3 The Honest Law 11 Boundary (~95%+ `Proven` vs. ~5% Residual Frontier)
By Law 11 (Halting / Rice / Matiyasevich `QF_NIA`), high-degree Diophantine conjectures, unbounded global transcendentals, unbounded alternating quantifiers, cryptographic hardness assumptions, and asynchronous distributed consensus liveness sit outside automatic `Proven` completeness. When all 6 engines exhaust their configurable `gift.toml [limits.verify.*]` budgets:
1. **Stage 1 (`MARCO` MUS/MCS + Bounded CEGIS):** Pinpoints the exact 2–3 conflicting source clauses in plain Gift spans (plus at most `max_cegis_iters = 5` untrusted ghost hints re-checked by Wall 2).
2. **Stage 2 (`by dst` $\to$ `Evidence::Dst`):** Explicitly opts into Gift's bit-exact single-threaded DST VM (`ChaCha8Rng`, `BTreeMap`, `bolero` coverage fuzzing, `ddmin_dst` causal shrinking). Tagged **`Evidence::Dst`** in `GFI1 v2`/`GFC1 v2`; **cannot** be imported by any `Proven` proof (`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`).
3. **Stage 3 (`by trust(reason:, ticket:, expires:)` $\to$ `Evidence::Trust`):** Time-bombed escape hatch lowering to a checked `CoreErr` runtime guard; past `expires`, `--strict`/`--release` fails closed (`E-VER-TRUST-EXPIRED`), waivable only via audited `--emergency-hotfix` (`GFAUDIT1`, never forging `Proven`).

### 5. Formal & Practical Consequences
* **Formal:** Pushes automatic `Evidence::Proven` coverage to ~95%+ across linear, inductive, nonlinear, hyperproperty, and liveness domains while keeping Wall 2 mathematically unbreakable (`{syn, sha2}`, `+0 LOC`, polynomial-time checking) and honoring Law 11 & Law 13 with zero proof laundering.
* **Practical:** ~80% of VCs discharge in `<0.5ms` inside `gift-lsp` (Engine 1), advanced DeFi/CALM/liveness invariants discharge automatically in CI (Engines 2–6), and the residual ~5% fails fast with exact `MARCO` MUS spans and honest `by dst` / `by trust` escalation.

### 6. Cross-References
* `35_PARETO_FORMAL_POWER_FRONTIER_NONLINEAR_LIVENESS_CONCURRENCY.md` (§1–§6)
* `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (`GFC1 v2` Opcode Map & Wire Header)
* `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #1 & Law #4)
* **ADR-012** (Dual-Wall Verification), **ADR-015** (Tier 1/2/3 Portfolio), **ADR-039** (Law #1 Mitigation), **ADR-050** (Spacer CHC & AI CEGIS), **ADR-061** (Default `by smt` & Law 13)

---

## Appendix: Part 7 Constitutional Compliance & Zero-Drift Verification Matrix

| ADR ID | Global Keywords Added | `@` Attributes Added | Wall-2 (`gift-verifier`) LOC Added | Zone A/B `unsafe` Added | Grammar Class | Primary Coherence / Spec Lock |
| :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **ADR-053** | `+0` (frozen at 30) | `+0` (0) | `+0` (`{syn, sha2}` only) | `0` | 100% LL(2) + $O(1)$ `Semi` | Two-sided `Semi`, `W-SYN-RETURN-NEWLINE`, anti-gluing firewall |
| **ADR-054** | `+0` | `+0` | `+0` | `0` | 100% LL(1) | Return-First `-> T ! E with Eff`, `export type T = opaque U`, `E-SYN-PRE-ARROW-WITH` |
| **ADR-055** | `+0` | `+0` | `+0` | `0` | 100% LL(2) | Universal `NamedArg` colon `:`, `E-SYN-NAMED-ARG-COLON` |
| **ADR-056** | `+0` | `+0` | `+0` | `0` | 100% LL(1) | `RecordMember` (no `var`) vs. `DesignField` (`"var"?`), `E-SYN-VAR-IN-PURE-TYPE` |
| **ADR-057** | `+0` | `+0` | `+0` | `0` | 100% LL(1) | `GFI1 v2` `TAG_ERR_UNION = 0x09`, `E-TYP-ERR-UNION-NON-WIRE`, `[T-CATCH-NARROW]`, `E-SYN-TRY-THEN-CATCH` |
| **ADR-058** | `+0` | `+0` | `+0` | `0` | N/A (Dataflow) | SSA-versioned $\Phi$ Gen/Kill across `var`, loops, `PersistedCps` yields |
| **ADR-059** | `+0` | `+0` | `+0` | `0` | 100% LL(2) + $O(N)$ `P0.5` | Single-param repeated `_` (`_.a - _.b`), `E-SYN-NESTED-PLACEHOLDER`, `E-SYN-MULTI-PLACEHOLDER` |
| **ADR-060** | `+0` | `+0` | `+0` | `0` | 100% LL(1) | Linear `Design.reenter<S>(stale)`, `Design<*>` vs. `_`, `E-SYN-EXISTENTIAL-STAR-REQUIRED` |
| **ADR-061** | `+0` | `+0` | `+0` | `0` | 100% LL(2) | `spec Name(params)`, default `by smt` = `Proven`, `W-FMT-REDUNDANT-BY-SMT` |
| **ADR-062** | `+0` | `+0` | `+0` (`0x01..0x19` closed) | `0` | N/A (Wall 1 / Wall 2) | 6-Engine Wall 1 Orchestrator, `{syn, sha2}` Wall 2, Honest Law 11 `Proven` vs. `Dst` vs. `Trust` |

*End of Part 7 (`ADR-053` – `ADR-062`). Combined with Parts 1–6 (`ADR-001` – `ADR-052`), the Gift v1.0 Master Architecture Decision Record Encyclopedia now preserves all **62 locked architectural judgments** across Milestones 1–36 as permanent institutional knowledge.*
