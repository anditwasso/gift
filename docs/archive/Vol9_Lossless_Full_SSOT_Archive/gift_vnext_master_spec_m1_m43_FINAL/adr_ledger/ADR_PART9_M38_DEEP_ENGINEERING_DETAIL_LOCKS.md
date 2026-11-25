# Gift v1.0 Master Architecture Decision Record (ADR) Encyclopedia
## Part 9: M38 Deep Engineering Detail Locks — Front-End Recovery, Unification, Proof DAGs, Multi-Entity Locks, Query & Memory Proofs, Tooling, Supply Chain & Constant-Time CI (ADR-073 – ADR-082)

**Document Status:** Architecture-Frozen, Adversarially Hardened Single Source of Truth (SSOT)  
**Spec Coverage:** Milestone 38 Deep Engineering Implementation-Detail Locks (Pure Design Only, Zero Rust Implementation — locking the exact algorithms, automata, algebraic solvers, binary DAG encodings, lock-ordering protocols, MAC constructions, static N+1 & borrow-acceptance proofs, shared arithmetic/DFA kernels, LSP/DAP/MCP concurrency models, transitive effect-budget supply-chain firewalls, and binary constant-time + 3-way DDC CI gates across all 10 deep engineering subsystems)  
**Scope:** Pure Design Documentation (Zero Rust Implementation) — 6-Bitset LL(2) Error-Recovery Automaton & Red-Green `TriviaMap`, Level-Based Bidirectional HM + Provenance Blame-Tracking + Smith Normal Form Dimensional Unification, Hash-Consed DAG `GFC1 v2` Binary Proof Format & Non-Recursive Linear-Time Wall 2 Checker, Canonical Multi-Entity `(tenant_id, type_hash, id)` `FOR UPDATE` Lock Ordering & `GSP2` BLAKE3-Keyed MAC, `RelPlan<Row, B>` Compile-Time Tenant Predicate Injection & Static `W-QUERY-N-PLUS-ONE` Detection, Perceus-Style Static `CowArc` Reuse + `T_a..T_e` Guaranteed `rustc` NLL Acceptance Proof, Shared Zero-`unsafe` `I256` Single-Rounding Kernels + Compile-Time `StaticDfa` Zero-ReDoS Guarantee, Salsa 2022 Snapshot-Isolated `gift-lsp` + `GFTSPAN2`/`GFTREC01` Reverse-Stepping DAP + AI MCP Compiler Server, `gift.lock` v2 Transitive Effect-Budget Firewall (`E-SEC-DEP-EFFECT-ESCALATION`) & Zero-RCE Dependency Graph, and Constant-Time `Secret<T>` End-to-End Pipeline (`subtle` + `zeroize` + `BINSEC/Rel`) & 3-Way DDC Reproducible CI  
**Companion Specifications:** `00_SUPREME_AUDIT_CONSTITUTION.md`, `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `05_GIFT_VM_GFVM1_SPEC.md`, `06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md`, `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md`, `09_DX_AI_AUTHORING_AND_SMT_RESCUE.md`, `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md`, `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md`, `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`, `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md`, `31_PARETO_DEPENDENT_DIMENSION_AND_UNITS_CALCULUS.md`, `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md`, `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md`, `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md`, `43_AUDIT_DATAFLOW_PATTERN_QUERY_AND_CHOREOGRAPHY_RULES.md`, `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md`, `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md`, `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md`, `ADR_PART1..PART8`

---

## Executive Index of Part 9 Decisions

| ADR ID | Decision Title | Core Locked Invariant | Primary Milestone Locks |
| :--- | :--- | :--- | :--- |
| **ADR-073** | 6-Bitset LL(2) Error-Recovery Automaton & Red-Green `TriviaMap` vs. Panic-Throw / AST-Embedded Comments | 6 disjoint `u128` recovery token bitsets (`SYNC_ITEM_START`..`SYNC_EOF`) guarantee $O(N)$ monotone forward recovery with zero panic/unwind and poisoned `ErrorNode` cascade suppression; sidecar `TriviaMap` decouples comments/whitespace from semantic AST so comment edits never invalidate Salsa `P1..P6` or `GFI1 v2` | M20, M23, M36 (`38_...md`), M38 |
| **ADR-074** | Level-Based Bidirectional HM + Provenance Blame-Tracking + Smith Normal Form Dimensional Unification | Remy/Kiselyov level-numbered `TyVar`s give $O(1)$ `let`-generalization; structured `ConstraintOrigin` blame pairs eliminate HM action-at-a-distance; integer Smith Normal Form ($UAV = D$ over $\mathbb{Z}$) provides complete, principal, zero-runtime-cost dimensional unification (`E-DIM-FRACTIONAL-EXP`, `E-DIM-MISMATCH`) | M35 (`30_...md`, `31_...md`), M36 (`39_...md`, `40_...md`), M38 |
| **ADR-075** | Hash-Consed DAG `GFC1 v2` Binary Proof Format & Non-Recursive Linear-Time Wall 2 Checker | Topologically ordered, hash-consed `TermId(u32)`/`StepId(u32)` DAG in `GFC1 v2` (80B header + trailing SHA-256) eliminates exponential proof-tree blowup; Wall 2 (`{syn, sha2}`) verifies in a single non-recursive iterative pass with `prealloc <= remaining / min_elem` and zero `unsafe`/indexing panics | M23, M27 (`04_...md`), M36 (`ADR-062`), M38 |
| **ADR-076** | Canonical Multi-Entity `(tenant_id, type_hash, id)` `FOR UPDATE` Lock Ordering & `GSP2` BLAKE3-Keyed MAC | Strict lexicographical total order on `(tenant_id, type_hash, entity_id)` prior to batched `SELECT ... FOR UPDATE` mathematically eliminates AB-BA deadlocks across multi-entity & cross-design transactions; `GSP2` `CpsTenantHeader` carries a constant-time BLAKE3-keyed MAC (`GIFT:GSP2:TENANT_HDR:V1\0`) verified before `GFCBOR1` decode | M24, M30, M33 (`18_...md`), M37 (`ADR-069`), M38 |
| **ADR-077** | `RelPlan<Row, B>` Compile-Time Tenant Predicate Injection & Static `W-QUERY-N-PLUS-ONE` Detection | `P3.5` quotation unconditionally injects `row.tenant_id = $ctx_tenant_id` into `RelPlan` AST across all 4 backends (Postgres/DuckDB/Tantivy/MemDb) + `'t` brand check (`E-EFF-TENANT-BRAND-MISMATCH`) + keyset bound (`E-DB-UNBOUNDED-QUERY`); `L1-CIR` loop-query dataflow statically flags `W-QUERY-N-PLUS-ONE` | M32, M33 (`TEN-REL-2`), M36 (`43_...md`), M38 |
| **ADR-078** | Perceus-Style Static `CowArc` Reuse + `T_a..T_e` Guaranteed `rustc` NLL Acceptance Proof | Liveness-driven static Perceus reuse lowers last-use Zone B `CowArc` mutations to $O(1)$ in-place updates (frozen by `SyncPinLease`); 5 lowering theorems (`T_a..T_e`) mathematically prove every well-typed `L1-MemIR`/`M0-ANF` emission passes `rustc` NLL borrowck (any failure is `E-ICE-RUST0-BORROWCK`) | M21, M23, M37 (`ADR-064`, `ADR-070`), M38 |
| **ADR-079** | Shared Zero-`unsafe` `I256` Single-Rounding Kernels + Compile-Time `StaticDfa` Zero-ReDoS Guarantee | `#![no_std] -F unsafe_code` `I256`/`U256` Knuth-D single-rounding arithmetic & Hamilton residual kernels live once in `gift-core-axioms::kernels` (shared 1:1 by AOT `core_m0`, `gift-vm`, and Wall 2 `Farkas`); `P3.75` dense `regex-automata` `StaticDfa` enforces $O(n)$ time / $O(1)$ space zero-ReDoS matching | M24, M26 (`ADR-037`), M27 (`ADR-026`), M37, M38 |
| **ADR-080** | Salsa 2022 Snapshot-Isolated `gift-lsp`, `GFTSPAN2`/`GFTREC01` Reverse-Stepping DAP & AI MCP Compiler Server | `ParallelDatabase::snapshot()` + per-path `ModuleSlot` + debounced `SmtWorkerPool` deliver `<=30ms` p95 LSP; `GFTSPAN2`+`GFTREC01` checkpointed replay delivers zero-leakage reverse-stepping DAP; read-only `gift mcp` JSON-RPC server exposes exact compiler/SMT/MUS truth to AI agents | M21, M28, M34 (`22_...md`), M37 (`ADR-067`, `ADR-071`), M38 |
| **ADR-081** | `gift.lock` v2 Transitive Effect-Budget Firewall (`E-SEC-DEP-EFFECT-ESCALATION`) & Zero-RCE Dependency Graph | Zero `build.rs`, zero proc-macros, zero install hooks guarantee zero-RCE builds; `P3.0` enforces monotonic transitive effect attenuation $E_{\text{trans}}(P) \subseteq B_{\text{allowed}}(P)$ (`E-SEC-DEP-EFFECT-ESCALATION`) pinned by BLAKE3 + `GFI1 v2` effect masks + `unicode_ver` in `gift.lock` v2 | M23, M26 (`ADR-039`), M33 (`16_...md`), M38 |
| **ADR-082** | Constant-Time `Secret<T>` End-to-End Pipeline (`subtle` + `zeroize` + `BINSEC/Rel`) & 3-Way DDC Reproducible CI | End-to-end `Secret<T>` pipeline (`!Branch` TINI $\to$ `subtle::Choice` + `zeroize::ZeroizeOnDrop` $\to$ `BINSEC/Rel` binary ELF proof + nightly `dudect-bencher` $|t| \le 4.5$); 3-way DDC CI (LLVM vs. Cranelift vs. `gift-vm`) + cross-OS `--verify-repro` + SLSA L3/L4 Cosign provenance | M26 (`08_...md`, `ADR-039`), M37 (`ADR-065`, `ADR-066`), M38 |

---

## ADR-073: 6-Bitset LL(2) Error-Recovery Automaton & Red-Green `TriviaMap` vs. Panic-Throw / AST-Embedded Comments

* **Status:** Locked (Milestone 38 Front-End Parser Recovery & Lossless Syntax Representation SSOT; operationalizes `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` and `ADR-053`)
* **Milestone Lineage:** M20 (Sidecar `TriviaMap` + lossless `gift fmt`) $\rightarrow$ M23 (LL(1)/LL(2) error recovery & cascade suppression) $\rightarrow$ M36 (`ADR-053` two-sided `Semi` + `38_...md` conflict-free LL(2) proof) $\rightarrow$ M38 (Exact 6-bitset recovery automaton & Red-Green `TriviaMap` Salsa isolation lock)
* **Primary Diagnostics:** `E-SYN-UNEXPECTED-TOKEN`, `E-SYN-UNCLOSED-DELIM`, `E-SYN-ERROR-CAP-REACHED`, `W-SYN-REDUNDANT-SEMI`
* **Wall-2 TCB Impact:** `+0 LOC` (pure `P0.0`/`P0.5` `gift-syntax` front-end; Wall 2 never parses surface Gift syntax)

### 1. Context
In an IDE-first and AI-assisted language (`<=30ms` p95 `gift-lsp` keystroke latency, `gift fmt` canonical formatting, and `gift doc` extraction), the parser operates on **incomplete, syntactically broken source files 90% of the time**. Simultaneously, Gift's incremental compiler (`ADR-067`) requires that editing whitespace or doc comments must *never* trigger downstream typechecking (`P1.5..P3`), SMT verification (`P4`), or codegen (`P7`).

Traditional compiler front-ends fail one or both requirements:
1. **Panic-Mode Throw/Unwind Parsers** abort on the first syntax error or unwind across recursive frames, discarding the rest of the file and blinding IDE autocomplete/hover for everything below the cursor.
2. **AST-Embedded Comment/Trivia Fields** attach `leading_comments: Vec<Comment>` directly to AST nodes, polluting every `P1..P6` compiler pass, bloating AST memory by 30–50%, and forcing Salsa to invalidate semantic hashes whenever a developer edits a comment or blank line.

### 2. Considered Options
1. **Option A — Panic-Mode Throw / `Result`-Abort Parser with AST-Embedded Comments:** Return `Err(ParseError)` on the first mismatch (or synchronize only on `;` / `}`) and store `Vec<Trivia>` inside every AST struct.
2. **Option B — Full `rowan`-Style Untyped Red-Green CST Re-Parsed into AST on Every Pass:** Build an immutable green tree with full trivia interleaved in every child slot, then allocate a second typed AST on every query.
3. **Option C — 6-Bitset LL(2) Error-Recovery Automaton + Poisoned `ErrorNode`s + Sidecar Red-Green `TriviaMap` (Selected):** Maintain a pure, trivia-free semantic AST with explicit poisoned `ErrorNode`s recovered via 6 orthogonal `u128` token bitsets, paired with a dense `TokenId`-indexed sidecar `TriviaMap` preserving 100% lossless byte round-tripping.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Panic-Throw + AST-Embedded Comments) Was Rejected:**
  * *IDE Blindness & Error Cascades:* Aborting on the first missing `)` breaks hover, go-to-definition, and completions for the entire remainder of the file; naive synchronization on `;` alone skips entire `fn`/`design` declarations because Gift uses virtual semicolons (`ADR-053`).
  * *Salsa Early-Cutoff Destruction:* Embedding comments in AST nodes changes the AST hash on every doc-comment edit, triggering unnecessary `P1..P3` re-typechecking across every importer.
* **Why Option B (Full Interleaved `rowan` CST Everywhere) Was Rejected:**
  * *Double-Tree Memory & Traversal Overhead:* Interleaving trivia tokens inside every grammar production complicates `LL(2)` lookahead (`FOLLOW_TYPE_ARGS` must skip arbitrary comments between `>` and `(`) and forces every semantic pass to filter trivia or maintain a redundant conversion layer.

### 4. Locked Decision

#### 4.1 The 6-Bitset LL(2) Error-Recovery Automaton
`gift-syntax` represents token sets as a 16-byte `Copy` bitmask `TokenSet(u128)` (covering all `<=128` terminal token kinds, checked at compile time via `const _: () = assert!(TokenKind::COUNT <= 128)`). Recovery is governed by **6 disjoint anchor bitsets** passed down as a dynamic `recovery_set: TokenSet` union (`caller_anchors | local_anchors`):

| Recovery Bitset | Anchor Tokens Included | Recovery Scope & Action |
| :--- | :--- | :--- |
| **1. `SYNC_ITEM_START`** | `export`, `import`, `type`, `design`, `fn`, `effect`, `spec`, `const`, `on`, `states`, `coherent`, `handle` | Top-level / module-body synchronization; closes poisoned item and resumes cleanly at next declaration |
| **2. `SYNC_STMT_START`** | `let`, `var`, `if`, `match`, `for`, `while`, `return`, `break`, `continue`, `must`, `ensures` | Block-body synchronization; emits `Stmt::Error(SpanId)` and resumes at next statement |
| **3. `SYNC_CLAUSE_DELIM`** | `Semi` (explicit or virtual), `RBrace`, `RParen`, `RBracket` | Delimiter-boundary synchronization; consumes matching closer or stops *before* outer closer so parent frame closes cleanly |
| **4. `SYNC_EXPR_DELIM`** | `Comma`, `PipeGt`, `Arrow`, `FatArrow`, `Catch`, `Else`, `Question` | Expression/argument/pipeline synchronization; emits `Expr::Error(SpanId)` without abandoning enclosing call or `\|>` chain |
| **5. `SYNC_TYPE_STOP`** | `Eq`, `LBrace`, `Comma`, `RParen`, `RBracket`, `Gt`, `Bang`, `With`, `From`, `Semi` | Type-expression & generic argument synchronization; integrates with `FOLLOW_TYPE_ARGS` to prevent `a < b > c` mis-recovery |
| **6. `SYNC_EOF`** | `Eof` | Absolute termination sentinel; guarantees no recovery loop can ever run past end-of-file |

**3 Formal Termination & Anti-Cascade Invariants:**
1. **Strict Monotone Progress:** Every `recover_until(sync: TokenSet)` call either (a) stops immediately if `peek(0) ∈ sync` *and* the caller advances by closing a missing token, or (b) consumes at least 1 token while respecting balanced delimiter depth (`{..}`, `(..)`, `[..]`). Worst-case parse time is strictly **$O(N)$** in token count, with zero recursion-driven stack overflow (`max_nesting_depth = 128` in `[limits.syntax]`) and zero `panic!`/unwind.
2. **Hard Error Cap (`[limits.syntax].max_errors_per_file = 64`):** Prevents pathological binary/corrupted inputs from emitting 10,000 diagnostics (`E-SYN-ERROR-CAP-REACHED`).
3. **Poisoned `ErrorNode` Cascade Firewall:** Recovered sites produce `Expr::Error(SpanId)` / `Type::Error(SpanId)` / `Pat::Error(SpanId)` / `Item::Error(SpanId)`. In `P1.5..P3`, `Ty::Error` unifies silently with any type and suppresses secondary `E-TYP-*` / `E-EFF-*` errors on expressions directly containing `Ty::Error`, ensuring 1 syntax typo produces 1 crisp `E-SYN-*` diagnostic rather than 40 downstream type errors.

#### 4.2 Red-Green Sidecar `TriviaMap` Architecture
The lexer (`P0.0`) strips whitespace, line comments (`//`), block comments (`/* .. */`), and doc comments (`///`) from the primary semantic token stream into a flat, arena-backed **`TriviaMap`**:
```rust
pub struct ParsedFile {
    pub tokens: Box<[Token]>,           // Pure semantic tokens (no whitespace/comments; includes virtual Semi)
    pub ast: AstModule,                 // Pure semantic AST (spans reference TokenId ranges)
    pub trivia: TriviaMap,              // Red-green sidecar: leading/trailing trivia ranges per TokenId
    pub syntax_hash: [u8; 32],          // BLAKE3("GIFT:SYN:AST:V1\0" || canonical_ast_bytes) -- TRIVIA-FREE
    pub diagnostics: Box<[Diagnostic]>,
}
```
* **Lossless Round-Trip Identity:** Reconstructing `for t in tokens { emit(trivia.leading(t)); emit(t.text); emit(trivia.trailing(t)); }` reproduces the **exact byte-for-byte original UTF-8 source** (`BLAKE3(reconstructed) == BLAKE3(input)`), guaranteeing `gift fmt` never drops or misplaces a single comment.
* **Salsa Early-Cutoff Immunity:** `P1.0` (`lower_hir`) depends strictly on `(ast, syntax_hash)` and **never reads `trivia`** (except structured `/// Deprecated(...)` metadata extracted into a dedicated `DeprecationMap` query). Editing comments, blank lines, or indentation mutates `trivia` only—leaving `syntax_hash` identical and cutting off 100% of `P1..P6` recompilation in `<0.5ms`.

### 5. Formal & Practical Consequences
* **Formal:** Guarantees $O(N)$ deterministic parse termination on arbitrary UTF-8 byte streams (verified by `bolero` fuzzing with zero panics) and establishes strict observational invariance of semantic compilation under arbitrary whitespace/comment edits.
* **Practical:** `gift-lsp` retains full type-aware completions inside half-typed functions, `gift fmt` achieves lossless Zero-Column-Alignment formatting, and comment edits never stall incremental builds.

### 6. Cross-References
* `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md` (Two-sided `Semi` insertion)
* `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` (LL(2) grammar & `FOLLOW_TYPE_ARGS`)
* **ADR-011** (`gift fmt` Zero Column Alignment), **ADR-053** (Virtual `Semi`), **ADR-067** (Salsa 2022 Early Cutoff), **ADR-080** (`gift-lsp`)

---

## ADR-074: Level-Based Bidirectional HM + Provenance Blame-Tracking + Smith Normal Form Dimensional Unification

* **Status:** Locked (Milestone 38 Static Type, Row & Dimensional Unification SSOT; formalizes the exact inference algorithms underlying `30_PARETO_BIDIRECTIONAL_INFERENCE_AND_ERROR_EFFECT_ELISION.md`, `31_PARETO_DEPENDENT_DIMENSION_AND_UNITS_CALCULUS.md`, `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md`, and `40_AUDIT_FLOW_SMT_ARITHMETIC_AND_DIMENSION_RULES.md`)
* **Milestone Lineage:** M32 (`Money<C>`, bidirectional lambda inference) $\rightarrow$ M35 (`30_...md` hybrid row/error inference + `31_...md` zero-keyword dimensional calculus) $\rightarrow$ M36 (`39_...md`/`40_...md` formal typing judgments) $\rightarrow$ M38 (Exact level-based HM, provenance blame pairs, and integer Smith Normal Form dimensional unification lock)
* **Primary Diagnostics:** `E-TYP-MISMATCH`, `E-TYP-OCCURS-CHECK`, `E-TYP-ESCAPE-SCOPE`, `E-DIM-MISMATCH`, `E-DIM-FRACTIONAL-EXP`, `E-EFF-ROW-MISMATCH`
* **Wall-2 TCB Impact:** `+0 LOC` (inference and dimensional unification erase completely before `L1-CIR` / `M0-ANF`; Wall 2 only sees monomorphic concrete types)

### 1. Context
Gift v1.0 combines four type-system features that historically clash when implemented naively:
1. **Zero-Boilerplate Local Type/Effect Inference:** Developers omit local variable types, lambda parameter types, and intermediate error-union annotations, while top-level `export fn` signatures remain explicitly typed (`ADR-008`).
2. **Rank-2 Skolem Tenant Brands (`'t`):** `with_tenant(|t: Tenant<'t>| ...)` forbids branded values from escaping their lexical scope (`E-TYP-ESCAPE-SCOPE`).
3. **Human-Readable Diagnostics:** Classic Hindley-Milner (HM) unification reports errors at the *last* place a unification variable was touched—often 40 lines away from the real mistake.
4. **Polymorphic Physical Units & Currencies (`Quantity<Dim>`, `Money<C>`):** Engineers write generic physics/financial formulas (`fn velocity<D, T>(dist: Qty<D>, dt: Qty<T>) -> Qty<D / T>`) where exponents form an abelian group ($\mathbb{Z}^k$), not free term trees.

### 2. Considered Options
1. **Option A — Classic Algorithm W (Full-Environment Free-Variable Scan) + Unstructured `TyError(expected, actual)` + Syntactic Unit Tags:** Scan $\Gamma$ on every `let`, emit single-span type errors, and treat `Meter * Second` as an opaque nominal type.
2. **Option B — Full Dependent Types / SMT-Backed Type Inference:** Delegate type and unit equality to Z3 during `P1.5` typechecking.
3. **Option C — Level-Based Bidirectional HM (Remy/Kiselyov) + Structured `ConstraintOrigin` Provenance Blame-Tracking + Integer Smith Normal Form (SNF) Dimensional Unification (Selected):** Use integer scope levels for $O(1)$ generalization and Rank-2 `'t` escape checking, attach origin provenance to every constraint, and solve dimensional equations exactly over $\mathbb{Z}$ via Smith Normal Form.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Algorithm W + Nominal Units) Was Rejected:**
  * *$O(N^2)$ Compilation & Cryptic Errors:* Scanning $\Gamma$ on every nested `let` degrades quadratically on large generated functions, while single-span errors leave developers guessing whether the mismatch came from a return annotation, a previous `if` arm, or a distant call site.
  * *Broken Unit Algebra:* Nominal unit types cannot prove `Meter * Second / Second == Meter` or infer principal types for generic dimensional functions without exponential user annotations.
* **Why Option B (SMT Inside Type Unification) Was Rejected:**
  * *Destroys `<30ms` LSP Latency & Principality:* Invoking an SMT solver during basic type unification introduces solver timeouts into IDE autocomplete and loses principal types and deterministic blame spans.

### 4. Locked Decision

#### 4.1 Level-Based Bidirectional Hindley-Milner (`P1.5`)
Every inference variable `TyVar` (covering `Type`, `EffectRow`, `ErrUnion`, and `DimVar`) is allocated in a union-find arena with an integer lexical scope level `level: u32`:
* **Entering a `let`-binding or Rank-2 `'t` scope** increments `current_level += 1`. Rank-2 tenant skolem `'t` is tagged with `skolem_level = current_level`.
* **Unification (`unify(a, b, origin)`):** When binding `v := ty`, an $O(|\text{ty}|)$ occurs-check simultaneously (a) rejects infinite types (`E-TYP-OCCURS-CHECK`), (b) **lowers** every free variable `u` in `ty` to `u.level = min(u.level, v.level)`, and (c) rejects binding any variable with `v.level < skolem.level` to a type containing `skolem` (**`E-TYP-ESCAPE-SCOPE`**)—giving mathematically sound Rank-2 `'t` tenant brand isolation in ~15 lines of code.
* **$O(1)$ Generalization:** Leaving a `let` scope generalizes strictly those variables with `v.level > current_level`, avoiding any $\Gamma$ traversal.
* **Bidirectional Mode Split:**
  * *Check Mode (`check(e, expected, origin)`):* Pushes expected parameter types into lambdas and 1-level `_` placeholders (`ADR-059`), expected numeric scales into literals (`10.50` $\Leftarrow$ `Money<USD>`), and expected error unions into `?`/`catch` arms.
  * *Synth Mode (`synth(e)`):* Infers bottom-up types for literals, variable references, field projections, and `|>` pipeline receivers, then switches to Check Mode for call arguments.

#### 4.2 Provenance Blame-Tracking (`ConstraintOrigin`)
Every call to `unify(expected, actual, origin)` records a compact 16-byte `ConstraintOrigin`:
```rust
pub struct ConstraintOrigin {
    pub expected_span: SpanId,     // Where the expected type was established (e.g., fn return, 1st if-arm)
    pub actual_span: SpanId,       // Where the conflicting expression appeared
    pub reason: OriginReason,      // ReturnAnnotation | CallArg(SymbolId) | IfBranch | MatchArm | EffectBound | DimOp
}
```
When a union-find representative is first constrained to a concrete constructor `C(...)`, it stores the `OriginSpan` that fixed it. Upon any subsequent mismatch `C1 != C2`, `gift-check` emits a **dual-span blame diagnostic** (`E-TYP-MISMATCH`) pointing simultaneously to (1) the exact site that *established* `C1` ("expected `Money<USD>` because of return type here") and (2) the exact site that *produced* `C2` ("found `Money<EUR>` here"), completely eliminating HM action-at-a-distance.

#### 4.3 Smith Normal Form (SNF) Dimensional Unification over $\mathbb{Z}$
Physical dimensions and currencies (`Quantity<D>`, `Money<C>`) are represented as sparse integer exponent vectors over base dimensions $\mathcal{B} = \{\text{M}, \text{L}, \text{T}, \text{I}, \Theta, \text{N}, \text{J}, \text{Cur}_i, \dots\}$ plus polymorphic dimension variables $\delta_1, \dots, \delta_m$:
$$D = \prod_{b \in \mathcal{B}} b^{c_b} \cdot \prod_{j=1}^{m} \delta_j^{a_j} \quad (c_b, a_j \in \mathbb{Z})$$
Unifying a system of dimensional constraints $D_1 = D_1', \dots, D_p = D_p'$ reduces directly to solving a system of linear Diophantine equations over $\mathbb{Z}$:
$$A \mathbf{x} = \mathbf{b}, \quad A \in \mathbb{Z}^{p \times m}, \ \mathbf{b} \in \mathbb{Z}^{p \times |\mathcal{B}|}$$
1. **Integer Smith Normal Form:** Using unimodular integer row/column operations ($U \in GL_p(\mathbb{Z})$, $V \in GL_m(\mathbb{Z})$), compute $U A V = \operatorname{diag}(d_1, \dots, d_r, 0, \dots, 0)$ with $d_1 \mid d_2 \mid \dots \mid d_r > 0$.
2. **Exact Solvability & Principal Unifier:** Let $\mathbf{b}' = U \mathbf{b}$.
   * If any row $i > r$ has $\mathbf{b}'_i \neq \mathbf{0}$ $\implies$ inconsistent units (**`E-DIM-MISMATCH`** with dual-span provenance).
   * If any row $i \le r$ has $d_i \nmid \mathbf{b}'_i$ (e.g., $\delta^2 = \text{Meter}^1$) $\implies$ non-integer exponent required (**`E-DIM-FRACTIONAL-EXP`**).
   * Otherwise, $y_i = \mathbf{b}'_i / d_i$ ($i \le r$) and free fresh dimension variables $y_j = \delta'_j$ ($j > r$) yield the **unique principal unifier** $\mathbf{x} = V \mathbf{y}$ (Kennedy's Theorem).
3. **Zero Runtime Cost:** After `P1.5`, all dimension exponents are statically erased; `Quantity<Meter / Second>` lowers identically to `ScaledI64` / `i64` in `L1-CIR` (`0` bytes of runtime unit metadata).

### 5. Formal & Practical Consequences
* **Formal:** Guarantees decidable, terminating, principal type, row, and abelian-group dimensional inference in quasi-linear time (for typical small $m \le 8$ dimension variables per function), while enforcing Rank-2 `'t` soundness via level comparison.
* **Practical:** Engineers get zero-annotation ergonomics for local code and polymorphic unit/currency math, crisp dual-span error messages, and zero runtime overhead.

### 6. Cross-References
* `30_PARETO_BIDIRECTIONAL_INFERENCE_AND_ERROR_EFFECT_ELISION.md` (Bidirectional & row inference)
* `31_PARETO_DEPENDENT_DIMENSION_AND_UNITS_CALCULUS.md` (Zero-keyword units & dimensions)
* `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` (Formal typing rules)
* **ADR-008** (Explicit Export Signatures), **ADR-047** (Zero-Keyword Dimensions), **ADR-057** (ACI Error Unions)

---

## ADR-075: Hash-Consed DAG `GFC1 v2` Binary Proof Format & Non-Recursive Linear-Time Wall 2 Checker

* **Status:** Locked (Milestone 38 Dual-Wall Proof Wire Encoding & Independent Verifier Architecture SSOT; deepens `04_WALL2_WIRE_CRYPTO_REGISTRY.md` and `ADR-062`)
* **Milestone Lineage:** M21 (Wall 2 `gift-verifier` `{syn, sha2}`) $\rightarrow$ M23 (Byte-exact `GFC1` wire & `BoundedMap` ground axioms) $\rightarrow$ M27 (`04_...md` `GFC1 v2` unified opcode table `0x01..0x19` + `0xFF`) $\rightarrow$ M36 (`ADR-062` 6-engine Wall 1 boundary) $\rightarrow$ M38 (Hash-consed DAG encoding & non-recursive linear-time Wall 2 checker lock)
* **Primary Diagnostics:** `E-VER-WALL2-REJECT`, `E-WIRE-CORRUPT-CERT`, `E-VER-DEVHOLE-IN-RELEASE`
* **Wall-2 TCB Impact:** **Defines the core Wall 2 (`gift-verifier`) verification kernel** (strictly `{syn, sha2}`, `#![forbid(unsafe_code)]`, zero recursion, zero solver/search)

### 1. Context
Gift's Dual-Wall architecture (`ADR-013`, `ADR-062`) treats all 6 Wall 1 verification engines (Tier 1, `cvc5`+`carcara`, `z3`+`Spacer`, `PolyCone`+`IntervalCert`, `2x–4x` Self-Comp, `WF1`) as **100% untrusted**. Soundness rests entirely on Wall 2 (`gift-verifier`), a tiny `#![forbid(unsafe_code)]` Rust crate restricted to `{syn, sha2}` that independently checks `GFC1 v2` proof certificates against re-extracted `core_m0` Verification Conditions.

To survive both **massive real-world VCs** (50,000-line financial ledgers) and **hostile proof inputs** (crafted binary certificates attempting OOM allocation or stack-overflow DoS against CI/verifier pipelines), `GFC1 v2` and Wall 2 must satisfy two unforgiving engineering invariants:
1. **Zero Tree Blowup:** Unshared S-expression proof trees (like raw Alethe/LFSC text) blow up exponentially ($2^d$) on shared subformulas and chain-of-equalities proofs.
2. **Zero Recursion & Zero Unbounded Preallocation in Wall 2:** A recursive descent proof checker on a 200,000-step chain blows the thread stack; trusting an unvalidated `u32` length prefix in a binary header enables 4-byte OOM bombs.

### 2. Considered Options
1. **Option A — Textual SMT-LIB2 / Alethe S-Expression Certificates Parsed Recursively:** Ship raw Carcara/Alethe text proofs and parse them recursively in Wall 2.
2. **Option B — Re-Run Z3/cvc5 Inside Wall 2:** Skip binary proof certificates and run a second SMT solver in Wall 2.
3. **Option C — Topologically Ordered Hash-Consed DAG `GFC1 v2` Binary Format + Strictly Non-Recursive Linear-Time Iterative Wall 2 Checker (Selected):** Encode all terms, formulas, and proof steps as deduplicated `u32`-indexed DAG nodes in strict topological order (`child_id < node_id`), verified in a single flat forward loop with Class 1 preallocation bounds.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Text Alethe + Recursive Checker) Was Rejected:**
  * *10x–1000x Size & Stack-Overflow DoS:* Parsing text S-expressions requires string interning, lexer/parser complexity inside the TCB, and recursive term traversal vulnerable to stack exhaustion on deeply nested terms.
* **Why Option B (Second SMT Solver in Wall 2) Was Rejected:**
  * *500,000+ LOC TCB Explosion:* Putting a second C++ SMT solver inside Wall 2 violates Gift's `{syn, sha2}` TCB Constitution (Law 12) and breaks deterministic CI proof checking (solvers can time out or change heuristics across versions).

### 4. Locked Decision

#### 4.1 Exact `GFC1 v2` Hash-Consed DAG Binary Layout
Every `GFC1 v2` certificate is a deterministic little-endian binary frame:

```text
+-------------------------------------------------------------------------+
| Header (80 bytes, fixed LE)                                             |
|   [0..4]   magic:          [u8; 4] = *b"GFC1"                           |
|   [4..6]   version:        u16     = 2                                  |
|   [6..8]   flags:          u16     (bit 0: allow_devhole; 1..15: 0)     |
|   [8..40]  ast_fn_sha256:  [u8; 32] (SHA-256 of canonical core_m0 AST)  |
|   [40..72] vc_sha256:      [u8; 32] (SHA-256 of re-extracted VC root)   |
|   [72..76] term_count:     u32     (hash-consed DAG node count)         |
|   [76..80] step_count:     u32     (proof step count)                   |
+-------------------------------------------------------------------------+
| Section 1: Term DAG Table (term_count entries, id = 0..term_count-1)    |
|   Each entry: tag: u8 | payload (strictly referencing child_id < id)    |
+-------------------------------------------------------------------------+
| Section 2: Proof Step Table (step_count entries, id = 0..step_count-1)  |
|   Each entry: opcode: u8 (0x01..0x0B, 0x10..0x19, or dev-only 0xFF)     |
|               conclusion_term: TermId(u32) | premises: [StepId < id]    |
+-------------------------------------------------------------------------+
| Trailer (32 bytes)                                                      |
|   file_sha256 = SHA-256("GIFT:GFC1:FILE:V1\0" || len_u64 || body_bytes) |
+-------------------------------------------------------------------------+
```

* **Strict Topological Acyclicity by Construction:** Every `TermId` reference inside term `i` MUST satisfy `child < i`, and every `StepId` premise inside step `j` MUST satisfy `premise < j`. Wall 2 enforces this with a single `u32` comparison—making cyclic proofs and cyclic terms **impossible in $O(1)$ per edge without DFS or visited bitsets**.
* **Closed Opcode Registry (`04_WALL2_WIRE_CRYPTO_REGISTRY.md`):**
  * Core Logic & Arithmetic: `0x01 Input`, `0x02 Rup`, `0x03 EqChain`, `0x04 AdtInj`, `0x05 AdtDisj`, `0x06 Farkas` (`I256`), `0x07 SliceLen`, `0x08 EuclidScale`, `0x09 NonNegMul`.
  * Nonlinear & Real Enclosures: `0x0A PolyCone` (sparse Positivstellensatz/SOS over in-crate safe `BigInt`), `0x0B IntervalCert` (exact rational enclosure over in-crate safe `BigRat`).
  * Collection & Undo Ground Axioms: `0x10 OptExhaust`, `0x11 CollBounds`, `0x12 MapEmpty`, `0x13 MapRoW`, `0x14 MapDel`, `0x15 MapDelta`, `0x16 SetAx`, `0x17 VecPushPop`, `0x18 VecSet`, `0x19 SlabUndoInv`.
  * Dev Escape Hatch: `0xFF DevHole` (strictly rejected under `--strict`/`--release` with `E-VER-DEVHOLE-IN-RELEASE`). All other bytes (`0x00`, `0x0C..0x0F`, `0x1A..0xFE`) fail closed immediately.

#### 4.2 Non-Recursive Linear-Time Wall 2 Verification Algorithm
`gift_verifier::verify_bundle(core_m0_src: &[u8], cert: &[u8], mode: VerifyMode) -> Result<(), Wall2Error>` runs in **6 deterministic non-recursive gates**:
1. **G1 (Integrity & Preallocation Guard):** Verify `file_sha256` first; enforce Class 1 information-theoretic preallocation bound `term_count <= remaining_bytes / MIN_TERM_BYTES` and `step_count <= remaining_bytes / MIN_STEP_BYTES` before any `Vec::with_capacity` call.
2. **G2 (`syn` AST Quarantine & `ast_fn_sha256`):** Parse `core_m0_src` with `syn`; reject any `unsafe`, `macro_rules!`, `unwrap`/`expect`/`panic!`, raw pointers, loops, or non-allowlisted paths; verify `ast_fn_sha256` and static `-O0` stack bound (`<= target.thread_stack_bytes / 4`, `ADR-070`).
3. **G3 (Independent VC Re-Extraction):** Re-extract the exact Verification Condition `vc_root` directly from the `syn` `M0-ANF` AST and assert `SHA-256(vc_root) == header.vc_sha256` (defeating any buggy or compromised Wall 1 VC emitter).
4. **G4 (Iterative Term-DAG Decode):** Decode `0..term_count` in one flat `for id in 0..term_count` loop—zero recursion, checked `get()` indexing only (`#![deny(clippy::indexing_slicing, clippy::arithmetic_side_effects, clippy::unwrap_used, clippy::expect_used, clippy::panic)]`).
5. **G5 (Iterative Proof-Step Dispatch):** Check `0..step_count` in one flat forward `for step_id in 0..step_count` loop; each opcode validates its conclusion solely from already-verified `derived[premise]` entries.
6. **G6 (Refutation Closure):** Assert the final step derives `Term::False` from `Input` premises matching the negated `vc_root`.

### 5. Formal & Practical Consequences
* **Formal:** Reduces the entire soundness root-of-trust of Gift's 6-engine verification stack to a non-recursive, `#![forbid(unsafe_code)]`, `{syn, sha2}`-only forward loop with zero search, zero solver heuristics, and zero stack-overflow or OOM-bomb attack surface.
* **Practical:** Certificates compress 10x–100x over text Alethe, verify in `<1–5ms` per function in CI, and are continuously fuzzed via `bolero` with a 0-panic invariant.

### 6. Cross-References
* `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (Unified `GFC1 v2` opcode table & Wall 2 governance)
* `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md` (Evidence lattice & Wall 2 rules)
* **ADR-013** (Dual-Wall Architecture), **ADR-062** (6-Engine Wall 1 Boundary), **ADR-070** (Wall 2 Stack Bound)

---

## ADR-076: Canonical Multi-Entity `(tenant_id, type_hash, id)` `FOR UPDATE` Lock Ordering & `GSP2` BLAKE3-Keyed MAC

* **Status:** Locked (Milestone 38 Distributed Persistence Concurrency & Durable CPS Authentication SSOT; operationalizes `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` Lock `TEN-CPS-3` and `ADR-069`)
* **Milestone Lineage:** M24/M30 (`step_slice` ascending `ORDER BY entity_id ASC FOR UPDATE`) $\rightarrow$ M33 (`18_...md` `TEN-CPS-3` `CpsTenantHeader` authentication) $\rightarrow$ M37 (`ADR-069` `GSP2` wire frame layout) $\rightarrow$ M38 (Exact 3-tuple cross-design lock ordering & constant-time BLAKE3-keyed MAC lock)
* **Primary Diagnostics:** `E-DB-DUPLICATE-LOCK-KEY`, `E-CPS-MAC-INVALID`, `E-CPS-TENANT-MISMATCH`, `E-CPS-STALE-VERSION`
* **Wall-2 TCB Impact:** `+0 LOC` (Zone B `dist_m2` / `gift-host-rt` persistence & CPS runtime; outside Wall 2)

### 1. Context
Production multi-tenant financial and SaaS backends face two silent, catastrophic failure modes in distributed persistence:
1. **Cross-Entity & Cross-Design AB-BA Deadlocks:** Sorting `entity_id` within a single table (`Account`) prevents `transfer(A, B)` vs. `transfer(B, A)` deadlocks—but **fails** when a transaction locks entities across *multiple* `design` tables (e.g., `tx1` locks `Order(10)` then `Account(5)`, while `tx2` locks `Account(5)` then `Order(10)`), or across multi-tenant batch operations where `entity_id` types differ.
2. **`GSP2` Checkpoint Tampering & Cross-Tenant Frame Injection:** A `PersistedCps<S>` workflow yields to Postgres/queue storage as a `GSP2` binary frame and resumes hours or days later on another pod. If an attacker or misconfigured migration swaps a `GSP2` row between tenants, modifies `state_tag` to skip a `PendingApproval` gate, or alters `role_id` to escalate privileges before `Design.reenter<S>`, a plain unkeyed hash (like raw BLAKE3/CRC32C) cannot detect intentional tampering.

### 2. Considered Options
1. **Option A — Ad-Hoc User-Ordered `SELECT ... FOR UPDATE` + Unkeyed `BLAKE3` Checksum on `GSP2`:** Execute SQL locks in whatever order the user wrote `load()` calls and rely on Postgres deadlock retries + unkeyed integrity hashes.
2. **Option B — Global Serializable (`SSI`) Isolation Everywhere + Full AES-GCM Encryption of Every `GSP2` Frame:** Force `SERIALIZABLE` on all Postgres transactions (suffering high abort rates under contention) and encrypt every CPS frame with an external KMS round-trip per yield.
3. **Option C — Canonical 3-Tuple `(tenant_id, type_hash, entity_id)` `FOR UPDATE` Lock Ordering + `GSP2` BLAKE3-Keyed MAC (`CpsTenantHeader`) (Selected):** Compile multi-entity `Db.tx` entrypoints to lock all participating rows in one global lexicographical total order, and authenticate every `GSP2` frame with a fast, zero-KMS-round-trip BLAKE3-keyed MAC over `CpsTenantHeader || payload_blake3`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Ad-Hoc Lock Order + Unkeyed Hash) Was Rejected:**
  * *Deterministic Livelock Under Load:* Cross-design transactions deadlock under high QPS, wasting Postgres connection pool slots and causing tail-latency spikes (`p99 > 2s`).
  * *Zero Tamper Resistance:* Anyone with write access to the queue/DB table can forge a `GSP2` header with `role_id = Admin` and recompute a valid unkeyed BLAKE3 digest.
* **Why Option B (`SERIALIZABLE` + Per-Yield KMS) Was Rejected:**
  * *Throughput Collapse:* Postgres `SSI` false-positive serialization failures degrade hot-account ledger throughput by 5x–10x, and synchronous KMS calls per CPS yield cap workflow throughput at ~100–500 ops/sec.

### 4. Locked Decision

#### 4.1 Canonical Multi-Entity `(tenant_id, type_hash, entity_id)` `FOR UPDATE` Lock Ordering
For every multi-entity `on` handler or `Db.tx` block loading a static set of entities $\{e_1, \dots, e_k\}$, `gift-codegen-rust` emits a deterministic lock acquisition prologue:
1. **Canonical Lock Key Definition:** Each entity reference maps to a total-order key:
   $$\text{LockKey}(e) = \bigl(\underbrace{\text{tenant\_id}}_{\texttt{u128 BE}},\ \underbrace{\text{type\_hash}}_{\texttt{u64 BE}},\ \underbrace{\text{entity\_id}}_{\texttt{GFCBOR1 CDE bytes}}\bigr)$$
   where $\text{type\_hash} = \text{u64::from\_be\_bytes}(\text{BLAKE3}(\texttt{"GIFT:DESIGN:TYPE:V1\textbackslash 0"} \parallel \text{wire\_name})[0..8])$ is computed at compile time from `schema.lock`.
2. **Sort & Deduplicate Before Locking:**
   * Sort all participating keys ascending by `LockKey`.
   * Reject aliasing of the same mutable entity across distinct `var` parameters (`from.id == to.id` on `var from, var to` $\to$ **`E-DB-DUPLICATE-LOCK-KEY`** before touching Postgres, preserving MVS-2A exclusive mutability).
   * Group contiguous runs sharing `(tenant_id, type_hash)` into a single batched SQL statement:
     ```sql
     SELECT entity_id, version, state_tag, data_epoch, payload_cbor
       FROM gift_design_<wire_name>
      WHERE tenant_id = $1 AND entity_id = ANY($2)
      ORDER BY entity_id ASC
        FOR UPDATE;
     ```
   * Execute table batches strictly in ascending `type_hash` order.
3. **Deadlock-Freedom Theorem:** Because every transaction acquires row locks along a strict ascending path in the global total order $(\text{LockKey}, <)$, the waits-for graph $G_W$ is guaranteed to be a **DAG**—making AB-BA deadlocks across arbitrary multi-entity and cross-design transactions **mathematically impossible**.

#### 4.2 `GSP2` BLAKE3-Keyed MAC (`CpsTenantHeader` Authentication)
Every `GSP2` frame (`ADR-069`) includes a mandatory 96-byte authenticated `CpsTenantHeader` immediately following the 64-byte `GSP2` frame header:
```rust
#[repr(C)]
pub struct CpsTenantHeader {
    pub tenant_id: [u8; 16],       // Tenant UUIDv7 / u128
    pub role_hash: [u8; 8],        // BLAKE3("GIFT:ROLE:V1\0" || role_wire_name)[0..8]
    pub workflow_hash: [u8; 8],    // BLAKE3("GIFT:WF:V1\0" || wf_wire_name)[0..8]
    pub v_state: u32,              // Stable RPO CPS yield state ID
    pub state_tag: u16,            // Typestate discriminant (if bound to a design)
    pub key_epoch: u16,            // Rotating MAC key generation ID
    pub expires_at_ms: i64,        // Lease expiration timestamp (EpochMillis)
    pub lease_nonce: [u8; 16],     // Unique 128-bit workflow-step nonce
    pub header_mac: [u8; 32],      // BLAKE3 keyed MAC (see formula below)
}
```
* **Keyed MAC Construction:**
  $$\text{header\_mac} = \text{BLAKE3\_KEYED}\Bigl(K_{\text{mac}}[\text{key\_epoch}],\ \mathcal{E}\bigl(\texttt{"GIFT:GSP2:TENANT\_HDR:V1\textbackslash 0"},\ \text{hdr\_bytes}[0..64],\ \text{BLAKE3}(\text{payload\_gfcbor1})\bigr)\Bigr)$$
  where $K_{\text{mac}}[\text{key\_epoch}]$ is a 32-byte service-level secret key derived via HKDF from the enclave/KMS master key (`SecretSink`), supporting seamless N-1/N+1 key rotation via `key_epoch` with zero per-yield KMS round-trips.
* **Verify-Before-Decode Gate:** On workflow resume (`Design.reenter<S>` or `std.durable.resume`), the runtime MUST (1) verify `header_mac` in constant time (`subtle::ConstantTimeEq`), (2) assert `tenant_id == active_tenant_ctx` (`E-CPS-TENANT-MISMATCH`), and (3) check `now <= expires_at_ms`—all **before** passing a single byte to the `GFCBOR1` decoder (`E-CPS-MAC-INVALID`).

### 5. Formal & Practical Consequences
* **Formal:** Proves deadlock-freedom of all compiler-managed multi-entity transactions via a global total lock order, and provides EUF-CMA cryptographic authentication of tenant/role/state-tag bindings across arbitrary CPS suspension intervals.
* **Practical:** Eliminates 3 AM Postgres deadlock storms on hot financial ledgers while adding `<150ns` of BLAKE3-keyed MAC overhead per durable workflow checkpoint.

### 6. Cross-References
* `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` (Lock `TEN-CPS-3`)
* `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (`GSP2` & domain separation grammar)
* **ADR-034** (Sharded Aggregates & `step_slice`), **ADR-060** (`Design.reenter<S>`), **ADR-069** (`PersistedCps<S>` & `GSP2`)

---

## ADR-077: `RelPlan<Row, B>` Compile-Time Tenant Predicate Injection & Static `W-QUERY-N-PLUS-ONE` Detection

* **Status:** Locked (Milestone 38 Relational Query Safety & Static Performance Guard SSOT; deepens `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` Lock `TEN-REL-2` and `43_AUDIT_DATAFLOW_PATTERN_QUERY_AND_CHOREOGRAPHY_RULES.md`)
* **Milestone Lineage:** M32 (`P3.5` pure-predicate quotation `RelPlan<Row, B>`) $\rightarrow$ M33 (`TEN-REL-2` brand-polymorphic queries & 4-backend RLS) $\rightarrow$ M36 (`43_...md` `RelPlan` & `GroupedQuery` rules) $\rightarrow$ M38 (Compile-time tenant predicate injection IR pass & static `W-QUERY-N-PLUS-ONE` loop-query detector lock)
* **Primary Diagnostics:** `E-EFF-TENANT-BRAND-MISMATCH`, `E-DB-UNBOUNDED-QUERY`, `E-QUERY-IMPURE-PREDICATE`, `W-QUERY-N-PLUS-ONE`
* **Wall-2 TCB Impact:** `+0 LOC` (`P3.5` `gift-check` query quotation and `L1-CIR` lint pass; Zone B/C only)

### 1. Context
Two of the costliest bugs in production SaaS and fintech backends originate in the database query layer:
1. **Cross-Tenant Data Leaks (Missing `WHERE tenant_id = ?`):** Relying on Postgres `ROW LEVEL SECURITY` (RLS) alone fails whenever a query executes against an analytical store (DuckDB/Arrow), full-text index (Tantivy), in-memory test DB (`MemDb`), or a misconfigured superuser connection. Relying on developers to remember `.filter(_.tenant_id == ctx.tenant_id)` on every query inevitably leaks customer data.
2. **N+1 Query Storms:** A developer writes `for order in orders { let acct = Account.load(order.acct_id)? }` inside a request handler. It passes unit tests with 3 rows and brings down production Postgres when a tenant has 5,000 orders.

### 2. Considered Options
1. **Option A — Postgres-Only RLS + Runtime APM Profiling for N+1:** Rely solely on Postgres `FORCE ROW LEVEL SECURITY` and hope Datadog/OTel catches N+1 queries after deployment.
2. **Option B — Ban All Loops Containing `Db` Effects:** Forbid any `Db` call inside `for`/`while` loops unconditionally.
3. **Option C — Unconditional `P3.5` `RelPlan<Row, B>` Compile-Time Tenant Predicate Injection Across All 4 Backends + Static `L1-CIR` `W-QUERY-N-PLUS-ONE` Loop-Query Detector (Selected):** Inject the tenant predicate directly into the typed `RelPlan` IR before backend lowering, enforce Rank-2 `'t` brand binding, and statically warn (or fail under `--deny-warnings`) on loop-carried DB queries while permitting explicit batched keyset pagination.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Postgres-Only RLS + Post-Facto APM) Was Rejected:**
  * *Multi-Backend Tenant Leak:* DuckDB Parquet scans and Tantivy full-text queries have no Postgres RLS engine; forgetting a tenant filter silently exposes other tenants' analytics and search results.
  * *Late N+1 Discovery:* Catching N+1 storms in production APM means customers already suffered an outage.
* **Why Option B (Blanket Ban on `Db` Inside Loops) Was Rejected:**
  * *Breaks Legitimate Batching:* Keyset backfill loops (`WHERE (tenant_id, id) > ($last) LIMIT 500`) and streaming cursor consumers legitimately issue bounded `Db` calls inside loops.

### 4. Locked Decision

#### 4.1 Unconditional `P3.5` Tenant Predicate Injection (`TEN-REL-2`)
During `P3.5` pure-predicate quotation, every `|>` query pipeline over a `design` entity compiles into a target-independent `RelPlan<Row, B>`:
```text
  Source |> filter(p) |> sort(k) |> take(N)
     │
     ▼  P3.5 Quotation & Tenant-Injection Rewrite (MANDATORY before backend lowering)
  RelPlan::Limit(N,
    RelPlan::Sort(k,
      RelPlan::Filter(
        And(Eq(Col("tenant_id"), Param::CtxTenantBrand('t)), p),   <-- INJECTED UNCONDITIONALLY
        RelPlan::Scan(DesignTable)
      )
    )
  )
```
* **4-Backend Defense-in-Depth:** Every backend lowers the *post-injection* `RelPlan` AST:
  1. **PostgreSQL (`sea-query`/`sqlx`):** Emits `WHERE tenant_id = $1 AND (...)` *plus* `SET LOCAL app.tenant_id = $1` under `FORCE ROW LEVEL SECURITY` (double barrier).
  2. **DuckDB / Arrow / Parquet:** Pushes `tenant_id = $1` directly into Parquet row-group / partition pruning.
  3. **Tantivy Full-Text:** Wraps the user query in a mandatory `BooleanQuery::Must(TermQuery(tenant_id))`.
  4. **`MemDb` (Dev/DST) & Zone A `BoundedFold`:** Filters strictly on `row.tenant_id == ctx.tenant_id`, guaranteeing 100% DST parity.
* **Static Brand & Bound Gates:**
  * Capturing a `'t1`-branded identifier inside a `RelPlan` binds its type to `Query<'t1, Row, B>`; executing it in a `'t2` tenant scope fails at `P1.5` with **`E-EFF-TENANT-BRAND-MISMATCH`**.
  * Executing any `RelPlan` without a static `.take(N)` / `.first()` / keyset cursor bound or scalar aggregate (`count`/`sum`) fails at `P3.5` with **`E-DB-UNBOUNDED-QUERY`**.

#### 4.2 Static `W-QUERY-N-PLUS-ONE` Loop-Query Detector (`L1-CIR`)
An $O(|V| + |E|)$ intraprocedural + 2-hop interprocedural pass over `L1-CIR` flags N+1 query patterns with zero runtime overhead:
1. **Trigger Rule:** For every loop $L$ (`for x in coll` or `while cond`) or collection combinator (`iter.map`/`for_each`), inspect the transitive call graph up to depth 2 (within the same module or via `GFI1 v2` `has_db_read` summary bit).
2. **Exact Classification:**
   * If a `Db` read (`RelPlan::exec`, `Design.load`, `Db.query`) occurs inside $L$ **and** any query parameter is data-dependent on the loop induction variable `x` (or a projection of `x`), **and** the query is NOT a bounded keyset cursor advance (`after(cursor)` with `limit(B)` where `B >= 2`): emit **`W-QUERY-N-PLUS-ONE`**.
3. **Actionable Remediation:** The diagnostic attaches the exact loop span + query span and suggests hoisting the lookup into a single batched `RelPlan` join / `where(_.id in ids)` or multi-entity `step_slice`, with an explicit opt-out `// gift:allow(W-QUERY-N-PLUS-ONE, reason = "...")` only for bounded small-N cases.

### 5. Formal & Practical Consequences
* **Formal:** Establishes compile-time tenant isolation across all 4 query backends (independent of DB-engine RLS support) and statically eliminates unbounded scans and accidental N+1 loops before code reaches staging.
* **Practical:** Teams gain ORM-level ergonomics with SQL-level performance and zero risk of forgotten `WHERE tenant_id = ?` clauses or silent N+1 regressions.

### 6. Cross-References
* `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` (Lock `TEN-REL-2`)
* `43_AUDIT_DATAFLOW_PATTERN_QUERY_AND_CHOREOGRAPHY_RULES.md` (`RelPlan` & `GroupedQuery`)
* **ADR-034** (Sharded Aggregates & `RelPlan`), **ADR-055** (`NamedArg`), **ADR-076** (`FOR UPDATE` Lock Ordering)

---

## ADR-078: Perceus-Style Static `CowArc` Reuse + `T_a..T_e` Guaranteed `rustc` NLL Acceptance Proof

* **Status:** Locked (Milestone 38 Memory Ownership, Reuse Optimization & Borrow-Checker Soundness SSOT; formalizes `ADR-022` MVS-2A and `ADR-064` `Rust-0` NLL immunity)
* **Milestone Lineage:** M21 (5 `rustc` borrow-checker trap fixes & MVS-2A NLL preservation theory) $\rightarrow$ M23 (`SyncPinLease` reuse-freeze invariant I3) $\rightarrow$ M37 (`ADR-063` `L1-MemIR`, `ADR-064` `Rust-0` 5 immunity lowerings, `ADR-070` `LARGE_VAL_THRESHOLD = 128B`) $\rightarrow$ M38 (Perceus-style static `CowArc` drop-reuse + formal `T_a..T_e` `rustc` NLL acceptance proof lock)
* **Primary Diagnostics:** `E-MEM-MOVE-AFTER-USE`, `E-MEM-ALIAS-MUT-RECEIVER`, `E-MEM-FN-ONCE-IN-LOOP`, `E-ICE-RUST0-BORROWCK`
* **Wall-2 TCB Impact:** `+0 LOC` (`gift-memir` Zone B lowering + `Rust-0` codegen; Zone A `core_m0` uses zero heap/no `CowArc`)

### 1. Context
Gift's Mutable Value Semantics (`MVS-2A`, `ADR-022`) promises developers the **best of both worlds**: pure value semantics with zero explicit lifetime annotations (`'a`, `'b`) in surface `.gift` code, combined with Rust-grade zero-GC, in-place mutation performance when compiling to `Rust-0 -> rustc -> LLVM` (`ADR-064`).

Two deep engineering hazards threaten this promise:
1. **Unnecessary Deep Cloning Under Copy-on-Write:** If Zone B `CowArc<T>` values (`Text`, `List<T>`, `Map<K, V>`, records `> 128B`) are cloned before every functional update or passed by `Arc::clone` even at their *last use*, reference counts stay `>= 2` and `CowArc::make_mut` degrades into $O(N)$ deep copies.
2. **`rustc` Borrow-Checker Leakage (`E0382`/`E0499`/`E0502`/`E0506`):** If *any* legal, well-typed Gift program emits `Rust-0` code that `rustc`'s Non-Lexical Lifetimes (NLL) borrow checker rejects, Gift's abstraction leaks catastrophically—forcing Gift developers to debug generated Rust lifetimes.

### 2. Considered Options
1. **Option A — Naive `Clone`-Everywhere `Rust-0` Emission:** Always emit `.clone()` on non-`Copy` arguments and receivers so `rustc` never complains.
2. **Option B — Expose Rust Lifetimes (`'a`, `&mut`) in Surface Gift Syntax:** Force users to annotate borrows and lifetimes manually.
3. **Option C — Perceus-Style Static Last-Use `CowArc` Reuse Analysis in `gift-memir` + Formal `T_a..T_e` `rustc` NLL Acceptance Proof (Selected):** Perform backward liveness + drop-reuse analysis in `L1-MemIR` to transfer ownership (`Move`) at last use (enabling $O(1)$ in-place `CowArc::make_mut` when `strong_count == 1`), and constrain `Rust-0` emission to 5 formally proven NLL-safe lowering shapes (`T_a..T_e`).

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Naive `.clone()` Everywhere) Was Rejected:**
  * *5x–50x Allocation & Cache Penalty:* Cloning `Arc`s on every call bumps atomic refcounts (`lock xadd`), keeps `strong_count >= 2` across functional updates, and forces unnecessary heap copies of `List`/`Map`/large records.
* **Why Option B (Surface Lifetimes) Was Rejected:**
  * *Violates Gift's Core MVS-2A Constitution (`ADR-022`):* Destroys Gift's ergonomic advantage for backend/domain engineers and breaks AI-authoring simplicity.

### 4. Locked Decision

#### 4.1 Perceus-Style Static `CowArc` Reuse (`gift-memir`)
For every Zone B heap-backed value `v: CowArc<T>` (`size_of::<T>() > LARGE_VAL_THRESHOLD = 128B` or dynamic `Text`/`List`/`Map`), `gift-memir` runs a single backward dataflow liveness pass over `L1-CIR` CFG blocks:
1. **Last-Use Move Promotion (Dup/Drop Elision):**
   * If `v` is **live** after a read use `u` $\implies$ emit `Dup(v)` (`CowArc::clone`, atomic inc).
   * If `v` is **dead** after `u` (its final use along the path) $\implies$ emit `Move(v)` (zero atomic refcount traffic; preserves `strong_count == 1`).
2. **In-Place Functional Update Reuse (`ReuseToken`):**
   * When a functional record update `{ ..old, field: new_val }` or collection transform (`xs |> push(x)`) consumes `old` at its **last use** (and `old` is NOT frozen by an active `SyncPinLease` — `ADR-022` Invariant I3), `gift-memir` emits `CowArc::make_mut(&mut old)` directly in place.
   * When `strong_count == 1` (the common linear/single-owner case), mutation executes in **$O(1)$ with zero heap allocation**; when dynamically shared (`strong_count > 1`), `CowArc::make_mut` safely clones on write, preserving pure value semantics identically.
3. **Deterministic Early Drop:** Immediately after the last use of any `CowArc` dead on a branch, `gift-memir` inserts explicit `drop(_sN)` so refcounts drop to `1` *before* downstream mutations on surviving aliases.

#### 4.2 The `T_a..T_e` Guaranteed `rustc` NLL Acceptance Proof
Every well-typed `L1-MemIR` / `M0-ANF` module emitted by `gift-codegen-rust` satisfies **5 structural lowering theorems (`T_a`–`T_e`)** that together prove **100% acceptance by `rustc` NLL borrowck**:

| Theorem | Lowering Rule in `gift-memir` $\to$ `Rust-0` | Eliminated `rustc` Failure Class | Formal NLL Invariant |
| :--- | :--- | :--- | :--- |
| **`T_a`** | **Value-First ANF Argument Hoisting** | `E0499`/`E0502` two-phase borrow failures (e.g., `xs.push(xs.len())`) | Every argument expression is evaluated and bound to a fresh `_sN` SSA local *before* `&mut receiver` is formed; argument borrows end prior to the mutable borrow start |
| **`T_b`** | **Two-Phase Maranget `DecisionTree`** | `E0382`/`E0507` partial-move-during-guard errors in `match` | All discriminant tests and `when` guards inspect strictly via shared `&T` references; ownership moves/field destructures occur atomically inside `Leaf` blocks after all guards succeed |
| **`T_c`** | **Tight Lexical `CowArc::make_mut` & Polonius-Guard Scopes** | Pre-Polonius conditional-return borrow rejection (`NLL Problem Case #3`) | Every `CowArc::make_mut(&mut _s)` and `match`-returned borrow is confined inside a minimal `{ ... }` block producing an owned value or index, never returning a `&mut` across a conditional early-exit branch |
| **`T_d`** | **Explicit Reborrow (`&mut *_sN`), Deterministic `drop(_sN)` & `FnOnce`-Loop Ban** | `E0382` moved `&mut` / `FnOnce` captured-env reuse in loops | Mutable refs passed to calls are always explicitly reborrowed (`&mut *_sN`); `P1.5` statically rejects `FnOnce` closures inside loops (`E-MEM-FN-ONCE-IN-LOOP`) and lowers HOFs to `&mut E` (`FnMut`) |
| **`T_e`** | **Disjoint Mutable Path Partition (`E-MEM-ALIAS-MUT-RECEIVER`) & `split_at_mut`** | `E0499` simultaneous `&mut` to overlapping paths / array elements | `P1.5` statically proves all `var` parameters at a call site have disjoint base roots (or distinct literal indices lowered via `slice::split_at_mut`), guaranteeing non-overlapping `rustc` loans |

**Corollary (Zero-Leakage Firewall):** Because `T_a..T_e` cover every borrow/move construct expressible in `Rust-0`, any `rustc` borrow-checker rejection on emitted `Rust-0` is mathematically proven to be a **compiler bug**, intercepted by `gift` and surfaced strictly as **`E-ICE-RUST0-BORROWCK`** mapped via `GFTSPAN2`.

### 5. Formal & Practical Consequences
* **Formal:** Combines Perceus linear drop-reuse soundness with a constructive 5-theorem proof of `rustc` NLL borrow-checker acceptance—making `rustc` an independent zero-cost verification layer without ever exposing Rust's borrow checker to Gift users.
* **Practical:** Delivers near-C++/Rust in-place mutation throughput on Zone B `CowArc` collections while maintaining 100% value-semantic simplicity.

### 6. Cross-References
* `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md` (MVS-2A receiver alias ban)
* `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md` (`LARGE_VAL_THRESHOLD = 128B`)
* **ADR-022** (MVS-2A Ownership), **ADR-063** (`L1-MemIR`), **ADR-064** (`Rust-0` Backend)

---

## ADR-079: Shared Zero-`unsafe` `I256` Single-Rounding Kernels + Compile-Time `StaticDfa` Zero-ReDoS Guarantee

* **Status:** Locked (Milestone 38 Exact Financial Arithmetic & Linear-Time Regex Kernel SSOT; operationalizes `ADR-026`, `ADR-037`, and `05_GIFT_VM_GFVM1_SPEC.md`)
* **Milestone Lineage:** M24 (Zero-ReDoS `StaticDfa` & `Decimal<S>` single-rounding) $\rightarrow$ M26 (`ADR-037` `regex-automata` Anti-NIH) $\rightarrow$ M27 (`ADR-026` `gift-core-axioms::kernels` AOT/VM sharing) $\rightarrow$ M38 (Exact zero-`unsafe` `I256` Knuth-D single-rounding kernel & `P3.75` dense `StaticDfa` guarantee lock)
* **Primary Diagnostics:** `E-ARITH-OVERFLOW`, `E-ARITH-DIV-ZERO`, `E-TEXT-DFA-BLOWUP`, `E-TEXT-UNSUPPORTED-REGEX-FEATURE`
* **Wall-2 TCB Impact:** `+0 LOC` (Wall 2 uses the exact same `I256` kernel rules for `0x06 Farkas`; `StaticDfa` is compiled at `P3.75` outside Wall 2)

### 1. Context
Financial ledgers, FX conversion engines, and untrusted-input validators (`TaintGate`) suffer from two classic, catastrophic classes of bugs:
1. **Double-Rounding & Intermediate Overflow in Fixed-Point Math:** Computing `(amount * fx_rate) / scale_factor` in `i64`/`i128` either overflows silently on intermediate products (`10^18 * 10^18 > i128::MAX`) or performs two sequential roundings that cause systematic 1-cent drift across millions of settlements—and any discrepancy between AOT `core_m0`, `gift-vm`, and Wall 2 `Farkas` breaks Path C DDC (`ADR-065`).
2. **Catastrophic Regex Backtracking (ReDoS):** Backtracking regex engines (PCRE, JS `RegExp`, Python `re`, Java `Pattern`) allow a 30-byte malicious email/header string to hang a production CPU core for hours (`O(2^n)`), creating trivial remote DoS vectors on every HTTP ingress `TaintGate`.

### 2. Considered Options
1. **Option A — IEEE-754 `f64` or `i128`-Only Arithmetic + Runtime Backtracking Regex:** Use `f64` / naive `i128` mul-div and compile regexes at runtime with backtracking support.
2. **Option B — Separate Arithmetic Implementations in `core_m0`, `gift-vm`, and Wall 2 + Runtime Thompson NFA:** Maintain 3 separate `Decimal` implementations and run an NFA simulation per request.
3. **Option C — Single Shared `#![no_std] -F unsafe_code` `I256` Single-Rounding Kernel in `gift-core-axioms::kernels` + Compile-Time `P3.75` `regex-automata` Dense `StaticDfa` (Selected):** Centralize exact 256-bit single-rounding math in one const-generic-free kernel shared across AOT, `gift-vm`, and Wall 2, and compile all Zone A/B regexes at compile time into anchored dense DFAs.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (`f64`/`i128`-Only + Backtracking Regex) Was Rejected:**
  * *Financial Drift & Remote CPU Hang:* Binary floats cannot represent `$0.10`, naive `i128` overflows on `Decimal<18> * Decimal<18>`, and backtracking regexes turn every public API endpoint into a ReDoS target.
* **Why Option B (Duplicated Kernels + Runtime NFA) Was Rejected:**
  * *DDC Drift & Heap Allocation in Zone A:* Separate implementations diverge on negative-quotient half-to-even rounding edge cases, and runtime NFA compilation allocates on the heap (illegal in `#![no_std]` Zone A `core_m0`).

### 4. Locked Decision

#### 4.1 Shared Zero-`unsafe` `I256` Single-Rounding Kernels (`gift-core-axioms::kernels::scaled`)
All fixed-point operations (`Decimal<S>`, `Money<C>`, `ScaledI64`) delegate to a single `#![no_std]`, `#![forbid(unsafe_code)]`, `#![deny(clippy::arithmetic_side_effects, clippy::indexing_slicing)]` module in `gift-core-axioms::kernels`:
* **Exact `U256` / `I256` Representation:** Four `u64` limbs in little-endian order (`[u64; 4]`) with checked schoolbook `128 x 128 -> 256` widening multiplication and **Knuth Algorithm D** normalized `256 / 128 -> (quot: U256, rem: U128)` division.
* **Single-Rounding Contract (`mul_div_round`):** For any `a: i128`, `b: i128`, `denom: i128 > 0`, and `mode: RoundMode` (`HalfEven` default, `HalfUp`, `Floor`, `Ceil`, `Trunc`):
  1. Compute the exact infinite-precision sign + magnitude product $|a| \cdot |b| \in [0, 2^{254})$ in `U256`.
  2. Divide once by `denom` yielding exact `(q, r)` with $0 \le r < \text{denom}$.
  3. Apply `mode` exactly **once** using the exact remainder comparison `2 * r <=> denom` (in `U256`, zero overflow), then range-check `q` into the target `i64`/`i128` (`E-ARITH-OVERFLOW` on out-of-range).
* **Hamilton Largest-Remainder Allocation (`allocate_exact`):** Splits `total: Money<C>` across weights `[w_1, ..., w_k]` using `I256` floor shares plus deterministic largest-remainder tie-breaking (highest remainder, then lowest index), mathematically guaranteeing $\sum_i \text{share}_i \equiv \text{total}$ with zero cent creation/destruction.
* **1:1 Triple Sharing:** Invoked identically by AOT `core_m0`, `gift-vm` `IntrinsicCall`, and Wall 2 `0x06 Farkas` (`I256` linear combination verification)—eliminating cross-engine rounding drift by construction.

#### 4.2 Compile-Time `StaticDfa` Zero-ReDoS Guarantee (`std.text`)
* **Compile-Time Construction (`P3.75 const`):** `std.text.compile_dfa(pattern: Str<128>)` invokes `regex-automata::dfa::dense::Builder` (Anti-NIH, `ADR-037`) **strictly at compile time** with:
  * Full-match anchoring (`\A(?:pattern)\z`), Unicode 16.0.0 character classes, and **hard rejection** of backreferences and lookarounds (`E-TEXT-UNSUPPORTED-REGEX-FEATURE`).
  * Hard state-table cap from `[limits.text].max_dfa_states = 4096` / `max_dfa_bytes = 65536` (`E-TEXT-DFA-BLOWUP` on exponential NFA-to-DFA patterns like `a.{1000}b`).
* **Runtime Execution (`StaticDfaView::is_match`):** Emitted as a read-only `static` byte-equivalence-class table + flat `u32` transition array (`StaticDfa { table_id: u32 }`). At runtime (identical in AOT `core_m0` and `gift-vm`), matching is a 10-line `#![no_std] -F unsafe_code` loop:
  ```rust
  let mut state = dfa.start_state;
  for &byte in input.as_bytes() {
      let class = dfa.byte_classes[byte as usize] as usize;
      state = dfa.next_state(state, class);
      if dfa.is_dead(state) { return false; }
  }
  dfa.is_match_state(state)
  ```
* **Mathematical Zero-ReDoS Bound:** Guaranteed **strict $O(|input|)$ time** (1 table lookup per input byte), **$O(1)$ stack space** (single `u32` state register), **zero heap allocation**, and **zero backtracking**—making ReDoS mathematically impossible.

### 5. Formal & Practical Consequences
* **Formal:** Eliminates double-rounding drift, intermediate overflow, AOT/VM/Wall-2 arithmetic divergence, and exponential regex backtracking across the entire language and runtime.
* **Practical:** Payment engines execute multi-currency FX and split settlements with exact penny conservation, and HTTP `TaintGate` validators process adversarial inputs at wire speed (`~2–4 ns/byte`) with zero CPU-exhaustion risk.

### 6. Cross-References
* `05_GIFT_VM_GFVM1_SPEC.md` (`gift-core-axioms::kernels` sharing)
* `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (`std.text.StaticDfa`, `std.money`)
* **ADR-026** (`gift-vm`), **ADR-037** (Anti-NIH `regex-automata`), **ADR-072** (`GFVM1` Kernel Parity)

---

## ADR-080: Salsa 2022 Snapshot-Isolated `gift-lsp`, `GFTSPAN2`/`GFTREC01` Reverse-Stepping DAP & AI MCP Compiler Server

* **Status:** Locked (Milestone 38 IDE, Time-Travel Debugging & AI Co-Authoring Server Architecture SSOT; unifies `09_DX_AI_AUTHORING_AND_SMT_RESCUE.md`, `22_GOD_TIER_HUMAN_AI_SYNERGY_AND_HALLUCINATION_IMMUNITY.md`, `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md`, and `ADR-067`/`ADR-071`)
* **Milestone Lineage:** M21 (Audited Salsa 2022 `gift-lsp` architecture + `SmtWorkerPool`) $\rightarrow$ M28 (`<=30ms` LSP + `GFTSPAN2` zero-leakage DAP) $\rightarrow$ M34 (`22_...md` `GFI1 v2` LLM stubs & hallucination immunity) $\rightarrow$ M37 (`ADR-067` Salsa 4-hash cutoff + `ADR-071` `GFTREC01`) $\rightarrow$ M38 (Unified snapshot-isolated LSP + reverse-stepping DAP + read-only AI MCP server lock)
* **Primary Diagnostics:** `E-LSP-CANCELLED`, `E-DAP-TRACE-VERSION-MISMATCH`, `E-MCP-READONLY-VIOLATION`
* **Wall-2 TCB Impact:** `+0 LOC` (developer tooling layer strictly outside `core_m0` and Wall 2)

### 1. Context
Modern backend engineering is simultaneously **human-interactive** (IDEs, debuggers) and **AI-collaborative** (coding agents authoring and repairing code). Three tooling failure modes plague language ecosystems:
1. **Stuttering IDEs:** Running SMT solvers or full builds on the LSP main thread freezes typing completions for 2–10 seconds, while naive async caches race on stale document revisions.
2. **Broken Production Debugging:** Compiled-to-Rust or transpiled languages leak generated `_sN`/`__bb`/`.rs` internals in stack traces and force engineers to reproduce distributed race conditions blindly without reverse-stepping.
3. **LLM Hallucination Loops:** AI coding agents guess module signatures, invent non-existent stdlib methods, and flail blindly against SMT failures because they only see raw terminal text instead of structured compiler truth.

### 2. Considered Options
1. **Option A — Separate Front-Ends for CLI, LSP, and AI Tools + Raw `lldb`/`gdb` Debugging:** Re-parse files per LSP request, debug generated Rust via `lldb`, and let AI agents scrape stdout text.
2. **Option B — Synchronous SMT Blocking in LSP + Unsandboxed AI Code Execution:** Run Z3 inline on every keystroke and give AI agents shell execution inside an MCP server.
3. **Option C — Single Salsa 2022 `ParallelDatabase::snapshot()` Engine Powering `gift-lsp`, Checkpoint-Based `GFTSPAN2`/`GFTREC01` Reverse-Stepping DAP & Read-Only `gift mcp` Compiler Server (Selected):** Share one incremental Salsa 2022 compiler database across LSP and MCP with lock-free snapshot isolation, decouple SMT into a debounced `SmtWorkerPool`, and build native reverse-stepping DAP over `GFTREC01` + `GFTSPAN2`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Fragmented Tooling + Raw `lldb`) Was Rejected:**
  * *Semantic Drift & Abstraction Leakage:* Raw `lldb` exposes `_s14`, `__bb_3`, and `core_m0/src/lib.rs`, breaking Gift's zero-leakage promise (`17_...md`), and scraping unstructured CLI text wastes 80% of LLM context windows on noise.
* **Why Option B (Blocking SMT + Unsandboxed MCP) Was Rejected:**
  * *Unusable Editor Latency & Security Risk:* Blocking keystrokes on Z3 timeouts destroys typing responsiveness (`>500ms`), and an MCP server that executes arbitrary build scripts opens a prompt-injection RCE vector.

### 4. Locked Decision

#### 4.1 Salsa 2022 Snapshot-Isolated `gift-lsp` (`<=30ms` p95)
* **Single-Writer / Multi-Reader Snapshot Concurrency:**
  * The LSP main loop owns the sole mutable `RootDatabase` and processes `textDocument/didChange` edits by updating a UTF-16 $\leftrightarrow$ UTF-8 `LineIndex` + `Rope` and mutating only the target file's `ModuleSlot` (`ADR-067`, `Durability::LOW`).
  * Every read request (`hover`, `completion`, `gotoDefinition`, `semanticTokens`, `inlayHint`) spawns onto a bounded worker pool holding an immutable `db.snapshot()`. When a new keystroke arrives, Salsa atomically bumps the global revision, cleanly unwinding in-flight stale snapshots via `salsa::Cancelled` (`E-LSP-CANCELLED` internal, never surfaced as an editor error).
* **Debounced `SmtWorkerPool` Bulkhead:**
  * Syntax (`P0`), typing/effects (`P1.5..P3`), and Tier-1 `<5ms` SMT run synchronously on the snapshot (`<=30ms` p95).
  * Tier-2/3 `cvc5`/`z3` proof obligations are debounced (`250ms` after last edit) onto a dedicated `SmtWorkerPool` with OS process-group isolation (`setpgid` / Job Objects so stale solver processes are killed instantaneously) and an LRU `GFTPC001` BLAKE3 proof cache.

#### 4.2 `GFTSPAN2` / `GFTREC01` Reverse-Stepping DAP (`gift debug --replay`)
* **Deterministic Checkpointed Replay:** `gift debug --replay incident.gftr` loads the recorded `GFTREC01` flight-recorder event stream (`ADR-071`) and executes it inside `SimRuntime` / `gift-vm`, taking cheap `SafeBumpSlab` + `MemDb` state checkpoints every $K$ steps (default `K = 256` in `[limits.debug]`).
* **True Reverse-Stepping (`stepBack`, `reverseContinue`):** Stepping backward from step $T$ to $T - 1$ restores the nearest checkpoint $C \le T - 1$ and deterministically fast-forwards $(T - 1 - C)$ steps in `<1ms`—providing exact time-travel inspection of variables, `Design<S>` typestate transitions, `Outbox` queues, and virtual clock ticks.
* **Zero-Leakage `GFTSPAN2` Translation:** Every stack frame, local variable name, and source coordinate is resolved strictly through `GFTSPAN2` (even for stripped production binaries whose `GFTREC01` was captured in prod and symbolicated offline via the `GFTSPAN2` symbol server, `ADR-066`)—guaranteeing **zero** `_sN`, `__bb`, or `.rs` leakage.

#### 4.3 Read-Only AI MCP Compiler Server (`gift mcp`)
`gift mcp` speaks standard JSON-RPC 2.0 Model Context Protocol over `stdio` backed by the **exact same** Salsa 2022 `RootDatabase` snapshot—strictly **read-only** (mutating source files remains under the user's editor/agent approval loop; write attempts fail with `E-MCP-READONLY-VIOLATION`):

| MCP Tool Endpoint | Underlying Compiler Engine | Exact Structured Output & AI Benefit |
| :--- | :--- | :--- |
| `gift/check` | Salsa `P0..P3` + Tier 1 SMT | `gift.diag.v1` JSON diagnostics with dual-span blame (`ADR-074`) and `MachineApplicable` patches |
| `gift/gfi_stub` | `GFI1 v2` Interface Reader | Token-compact (~90% smaller than raw source) exact module signatures, effects, `states` graphs, and `spec` contracts—eliminating hallucinated APIs |
| `gift/prove_hole` | Wall 1 + `MARCO` MUS | For a `decide` hole, returns the exact expected type, live flow-facts $\Phi$, in-scope capabilities, and minimal unsatisfiable core (`MARCO` MUS) if a candidate fails |
| `gift/replay_trace` | `SimRuntime` + `GFTREC01` | Runs a minimal `ddmin_dst`-shrunk counterexample trace and returns structured step-by-step `.gift` state diffs via `GFTSPAN2` |
| `gift/schema_compat` | `GFI1 v2` `SCHEMA_WIRE_MANIFEST` | Checks N-1/N+1 rolling wire compatibility against `schema.lock` before a PR is opened |

### 5. Formal & Practical Consequences
* **Formal:** Guarantees snapshot isolation and from-scratch equivalence (`ADR-067`) across CLI, LSP, and MCP, while preserving bit-exact `GFTREC01` deterministic replay across forward and reverse debugger steps.
* **Practical:** Developers get `<30ms` IDE responsiveness and time-travel production incident debugging; AI agents get grounded, zero-hallucination compiler/SMT truth in a fraction of the token budget.

### 6. Cross-References
* `09_DX_AI_AUTHORING_AND_SMT_RESCUE.md` (`gift-lsp`, `SmtWorkerPool`, `MARCO` MUS)
* `22_GOD_TIER_HUMAN_AI_SYNERGY_AND_HALLUCINATION_IMMUNITY.md` (`GFI1 v2` LLM stubs & `decide` holes)
* **ADR-066** (Offline `GFTSPAN2`), **ADR-067** (Salsa 2022 `ModuleSlot`), **ADR-071** (`SimRuntime` & `GFTREC01`)

---

## ADR-081: `gift.lock` v2 Transitive Effect-Budget Firewall (`E-SEC-DEP-EFFECT-ESCALATION`) & Zero-RCE Dependency Graph

* **Status:** Locked (Milestone 38 Supply-Chain Security, Package Resolution & Capability Attenuation SSOT; deepens `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` and `ADR-039`)
* **Milestone Lineage:** M23 (Zero-RCE supply-chain effect-budget sandbox) $\rightarrow$ M26 (`ADR-039` SLSA L3/L4 + `cargo-vet`/`cargo-deny`) $\rightarrow$ M33 (`16_...md` MVS + PubGrub + static monotonic capability attenuation) $\rightarrow$ M38 (Exact `gift.lock` v2 schema, transitive effect-closure firewall & zero-RCE build graph lock)
* **Primary Diagnostics:** `E-SEC-DEP-EFFECT-ESCALATION`, `E-SEC-ZONE-A-EFFECT-VIOLATION`, `E-PKG-LOCK-DRIFT`, `E-PKG-VERSION-CONFLICT`
* **Wall-2 TCB Impact:** `+0 LOC` (enforced at `P3.0` + `gift pkg` resolver; Zone A packages default to `allow_zone_a = false` unless explicitly audited and Wall-2 checked)

### 1. Context
Modern software supply-chain attacks (npm `event-stream`/`ua-parser-js`, PyPI `setup.py` RCE, typosquatted Cargo `build.rs` / proc-macro exfiltrators) exploit two structural weaknesses in mainstream package managers:
1. **Build-Time Arbitrary Code Execution (RCE):** Running `npm install`, `pip install`, or `cargo check` executes untrusted package scripts (`postinstall`, `build.rs`, proc-macros) with full developer/CI credentials (`~/.ssh`, `AWS_SECRET_ACCESS_KEY`) before a single line of user code runs.
2. **Ambient Runtime Authority:** A transitive string-formatting or JSON helper buried 4 levels deep in the dependency tree has identical authority to open sockets (`Net`), read `/etc/passwd` (`Fs`), or spawn shells (`Proc`) as the top-level application—so a malicious patch bump (`1.2.3 -> 1.2.4`) silently exfiltrates secrets.

### 2. Considered Options
1. **Option A — Standard Cargo/npm Model (`build.rs` + Proc-Macros + Ambient Effects):** Allow arbitrary build scripts and rely on post-hoc CVE scanners (`dependabot`/`audit`).
2. **Option B — OS-Level Container Sandboxing Per Dependency at Runtime:** Run every library inside a separate OS process or Wasm sandbox with IPC serialization overhead.
3. **Option C — Zero-RCE Dependency Graph (Zero `build.rs`/Proc-Macros/Install Hooks) + `gift.lock` v2 Static Transitive Effect-Budget Firewall (`E-SEC-DEP-EFFECT-ESCALATION`) (Selected):** Eliminate build-time RCE by language/toolchain design, and use Gift's algebraic effect system (`GFI1 v2`) to enforce static, zero-runtime-cost transitive capability budgets at `P3.0`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Build Scripts + Ambient Effects) Was Rejected:**
  * *Unpatchable Zero-Day Window:* Post-hoc CVE databases react hours or days *after* a compromised patch version has already stolen CI tokens during `build` or exfiltrated customer PII in production.
* **Why Option B (Per-Library Runtime Sandboxing) Was Rejected:**
  * *Severe Latency & Ergonomics Tax:* Marshaling every library call across IPC or Wasm linear memory destroys Zone A/B performance while adding operational complexity.

### 4. Locked Decision

#### 4.1 Zero-RCE Build & Dependency Graph Constitution
Gift's package format and build system enforce **three absolute build-time security invariants**:
1. **Zero `build.rs`, Zero Proc-Macros, Zero Install Hooks:** Gift packages contain pure `.gift` source, `gift.toml`, and pre-verified `GFI1 v2`/`GFC1 v2` metadata. Running `gift fetch`, `gift check`, or `gift build` **never** executes untrusted native binaries or shell scripts.
2. **Air-Gapped `P3.75 const` Only:** Any compile-time computation inside a third-party package runs strictly inside `gift-vm` Role 2 (`ADR-072`) with zero filesystem, zero network, zero env-var, and bounded deterministic fuel (`E-CONST-IMPURE-EFFECT`).
3. **Pinned Boring-12 Host Runtime Audit:** The underlying Rust host runtime crates (`tokio`, `sqlx-core`, `aws-lc-rs`, etc.) are centrally pinned in Gift's signed sysroot and continuously gated by `cargo-vet` + `cargo-deny`—third-party Gift packages **cannot** inject arbitrary Cargo crates or raw C FFI unless the root workspace explicitly grants `allow_ffi = true` (which defaults to `false`).

#### 4.2 Static Transitive Effect-Budget Firewall (`gift.toml` + `P3.0`)
In the root `gift.toml`, every dependency defaults to **zero host capabilities**:
```toml
[dependencies]
fast_csv = { version = "1.4", allow_effects = [] }                     # Pure only (default)
stripe_sdk = { version = "2.1", allow_effects = ["Net.Http", "Clock"] } # Explicit ceiling
```
* **Transitive Closure Calculation (`P3.0`):** From every package's verified `GFI1 v2` summary, `gift-check` computes the exact transitive effect set—including *unreachable/dead functions* inside the package so hidden dormant backdoors cannot bypass review:
  $$E_{\text{trans}}(P) = E_{\text{direct}}(P) \cup \bigcup_{Q \in \text{deps}(P)} E_{\text{trans}}(Q)$$
* **Monotonic Attenuation Gate:** For every edge $A \to B$ in the dependency graph, the compiler enforces:
  1. $E_{\text{trans}}(B) \subseteq B_{\text{allowed}}(A \to B)$ (parent's declared ceiling).
  2. $E_{\text{trans}}(B) \subseteq B_{\text{root\_ceiling}}(B)$ (root workspace's global ceiling).
  3. Any violation—such as `fast_csv 1.4.1` suddenly referencing `std.net` or `std.fs`—fails compilation immediately with **`E-SEC-DEP-EFFECT-ESCALATION`** (or **`E-SEC-ZONE-A-EFFECT-VIOLATION`** if a `allow_zone_a = true` package touches any host effect), naming the exact offending transitive dependency path and function symbol.

#### 4.3 `gift.lock` v2 Deterministic Resolution & Content Pinning
* **MVS + PubGrub Diagnostics:** Dependency version selection uses Go-style **Minimal Version Selection (MVS)** (100% deterministic, zero SAT-solver nondeterminism across upgrades) paired with **PubGrub** incompatibility derivation solely for human-readable conflict explanations (`E-PKG-VERSION-CONFLICT`).
* **`gift.lock` v2 Record Format:** Every locked package pins:
  * `pkg_blake3 = BLAKE3("GIFT:LOCK:PKG:V2\0" || canonical_tar_tree)` (content-addressed source integrity).
  * `gfi1_effect_mask` (exact bitmask of `E_trans(P)` approved at lock time—making effect escalations visible directly in `git diff gift.lock`!).
  * `unicode_ver = "16.0.0"` (`HC-07` — guarantees uniform UTS #39/NFKC behavior across all builds) and Cosign/SLSA L3 provenance bundle digest.
  * CI/release builds enforce `--locked` (`E-PKG-LOCK-DRIFT` on any unapproved lockfile mutation).

### 5. Formal & Practical Consequences
* **Formal:** Reduces supply-chain privilege escalation from an undecidable runtime monitoring problem to a static, monotone lattice check $E_{\text{trans}}(P) \subseteq B_{\text{allowed}}(P)$ with zero runtime overhead and zero build-time RCE surface.
* **Practical:** Teams can safely adopt pure third-party Gift libraries (parsers, codecs, financial math) with a mathematical guarantee that no patch update can silently touch the network, filesystem, or environment variables.

### 6. Cross-References
* `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` (MVS, PubGrub, effect-budget sandbox)
* `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (SLSA L3/L4, `cargo-vet`, `cargo-deny`)
* **ADR-020** (`P3.75 const` Air-Gapped Sandbox), **ADR-039** (Law #4 Supply-Chain), **ADR-072** (`gift-vm`)

---

## ADR-082: Constant-Time `Secret<T>` End-to-End Pipeline (`subtle` + `zeroize` + `BINSEC/Rel`) & 3-Way DDC Reproducible CI

* **Status:** Locked (Milestone 38 Cryptographic Side-Channel Defense & Fundamental Law #4 Reproducible CI SSOT; operationalizes `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md`, `ADR-039`, and `ADR-065`/`ADR-066`)
* **Milestone Lineage:** M20 (Mode 3 IFC `Secret<T>` + reproducible builds) $\rightarrow$ M26 (`08_...md` & `ADR-039` Law #4 3-way DDC + `BINSEC/Rel` + `dudect-bencher` + TEE `SecretSink`) $\rightarrow$ M37 (`ADR-065` multi-backend DDC + `ADR-066` release stripping) $\rightarrow$ M38 (End-to-end `Secret<T>` binary CT pipeline & 3-way DDC reproducible CI gate lock)
* **Primary Diagnostics:** `E-SEC-SECRET-BRANCH`, `E-SEC-SECRET-LEAK`, `E-SEC-CT-VIOLATION`, `E-DIFF-MISMATCH`, `E-REPRO-HASH-MISMATCH`
* **Wall-2 TCB Impact:** `+0 LOC` (source IFC enforced in `gift-check`; binary CT auditing and 3-way DDC run as independent CI verification gates outside Wall 2)

### 1. Context
Source-level security guarantees can be silently undermined below the language boundary by **two real-world classes of low-level threats**:
1. **Compiler-Introduced Timing Side Channels & Lingering Secrets:** Even when a developer writes branchless source code over secret keys or MACs, LLVM's backend optimization passes (`SimplifyCFG`, `SelectOptimize`) routinely convert branchless arithmetic into secret-dependent conditional jumps (`jcc`) or optimize away final `memset(0)` buffer wipes as "dead stores"—leaking cryptographic keys over network timing or crash dumps.
2. **Ken Thompson's *Trusting Trust* & Compiler Miscompilation (Fundamental Law #4):** Even with a formally verified Wall 2 `core_m0` proof, a bug or supply-chain backdoor inside `rustc` or LLVM could silently miscompile the final x86_64/ARM64 machine code while leaving all source-level proofs green.

### 2. Considered Options
1. **Option A — Source-Level `Secret<T>` Type Wrapper Only + Single-Backend LLVM CI:** Rely solely on Gift's typechecker and trust LLVM `-O3` to preserve constant-time execution and correct codegen.
2. **Option B — Disable All LLVM Optimizations (`-O0`) Globally:** Ship unoptimized binaries to try to prevent `SimplifyCFG` from introducing branches.
3. **Option C — End-to-End `Secret<T>` Pipeline (`P2` TINI $\to$ `subtle` + `zeroize` $\to$ `BINSEC/Rel` Binary ELF Proof + `dudect-bencher`) + 3-Way Diverse Double-Compiling (DDC) Reproducible CI (Selected):** Combine compile-time IFC, constant-time/zeroize primitives, post-compilation binary relational verification, and 3-way independent execution/compilation parity.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Source-Only + Single-Backend CI) Was Rejected:**
  * *LLVM Silent Side-Channel Reintroduction:* Well-documented LLVM regressions have turned `subtle`-free XOR comparisons and `memset` wipes into timing-leaky branches and dead-store-eliminated secrets; single-backend CI offers zero defense against LLVM miscompilation.
* **Why Option B (Global `-O0`) Was Rejected:**
  * *10x–30x Performance Collapse & Still Unsound:* `-O0` destroys HFT/payment throughput and does *not* formally prove constant-time machine code on target ISAs.

### 4. Locked Decision

#### 4.1 End-to-End Constant-Time `Secret<T>` Pipeline (4 Defense Layers)
Every secret value (`Secret<T>`, including `K_mac`, API keys, HMAC tags, and PII decryption keys) passes through **4 enforced layers** from `.gift` source down to stripped ELF machine code:

| Layer | Mechanism | Exact Guarantee & Enforcement |
| :--- | :--- | :--- |
| **Layer 1: Source Mode 3 IFC (`P2`)** | `Secret<T>` forbids `Display`, `Debug`, `Codec`, `Persist`, `ObsSafe`, and secret-dependent control flow (`pc_secret`) | Branching (`if`/`match`) or array-indexing on a `Secret<T>` fails at compile time with **`E-SEC-SECRET-BRANCH`**; logging/serializing fails with **`E-SEC-SECRET-LEAK`** |
| **Layer 2: `Rust-0` Lowering (`subtle` + `zeroize`)** | Comparisons lower strictly to `subtle::ConstantTimeEq` / `subtle::Choice` (`CtChoice`) + `subtle::ConditionallySelectable`; drops emit `zeroize::ZeroizeOnDrop` | Uses LLVM `black_box` / volatile write barriers so dead-store elimination cannot elide stack/heap secret erasure; outbound use requires audited `SecretSink` (HSM/KMS/Nitro `PCR0`/TDX/SEV-SNP) |
| **Layer 3: Binary ELF Proof (`BINSEC/Rel` / `cargo-checkct`)** | CI runs relational symbolic execution (`BINSEC/Rel`) directly on compiled **release ELFs** (both LLVM and Cranelift outputs) for all `#[ct_audit]` / `Secret<T>` entrypoints | Proves at the x86_64/ARM64 **machine-instruction level** that neither control flow (`PC`) nor memory access addresses depend on secret inputs (**`E-SEC-CT-VIOLATION`** on any LLVM `cmov -> jcc` regression) |
| **Layer 4: Bare-Metal Statistical Audit (`dudect-bencher`)** | Nightly bare-metal CI executes Welch's $t$-test over fixed-vs-random secret inputs across $10^6+$ samples | Catches microarchitectural leaks (variable-latency multipliers/dividers); any $|t| > 4.5$ fails nightly release promotion (**`E-SEC-CT-VIOLATION`**) |

#### 4.2 3-Way Diverse Double-Compiling (DDC) & Cross-OS Reproducible CI
Every release candidate executes Gift's **Fundamental Law #4 CI Matrix**:
1. **3-Way Differential Execution (`gift test --diff-backends`):**
   * **Path A (Production):** `L1-MemIR`/`M0-ANF` $\to$ `Rust-0` $\to$ `rustc` (pinned `1.90.0`) $\to$ **LLVM**.
   * **Path B (Independent Codegen):** `L1-MemIR`/`M0-ANF` $\to$ `Rust-0` $\to$ **`rustc_codegen_cranelift`** (zero LLVM).
   * **Path C (Zero-`rustc` Oracle):** `L1-CIR` $\to$ **`gift-vm` (`GFVM1`)** (zero `rustc`, zero LLVM; joined post-v1.0 by freestanding `C23` compiled with GCC/CompCert, `ADR-065`).
   * **Equivalence Gate:** Across the entire `@dst` simulation corpus and fuzz seeds:
     $$\text{BLAKE3}(\text{GFCBOR1}(\text{Decision}_A, \text{State}'_A)) \equiv \text{BLAKE3}(\text{GFCBOR1}(\text{Decision}_B, \text{State}'_B)) \equiv \text{BLAKE3}(\text{GFCBOR1}(\text{Decision}_C, \text{State}'_C))$$
     Any single-bit divergence halts release immediately with **`E-DIFF-MISMATCH`** and exports the `ddmin_dst`-minimized `GFTREC01` trace.
2. **Bit-Exact Reproducible Builds (`--verify-repro`):**
   * Enforces `BTreeMap`-only compiler collections, `CARGO_INCREMENTAL=0`, `SOURCE_DATE_EPOCH=0`, `codegen-units = 1`, `--locked`, `--remap-path-prefix`, and `-C strip=symbols -C debuginfo=0 -C panic=abort` (`ADR-066`).
   * Independent CI builders (Linux x86_64 musl + clean-room builder) MUST produce identical `SHA-256` output binary digests (**`E-REPRO-HASH-MISMATCH`** on any non-determinism).
3. **SLSA L3/L4 Signed Provenance:** Release binaries, detached `GFTSPAN2` symbol tables, and CycloneDX SBOMs are published as Cosign-signed OCI 1.1 referrers in distroless static containers (`gcr.io/distroless/static-debian12:nonroot`).

### 5. Formal & Practical Consequences
* **Formal:** Closes the last gap between source-level TINI non-interference (`Secret<T>`) and physical x86_64/ARM64 binary execution via `BINSEC/Rel` + `dudect-bencher`, while defeating single-compiler *Trusting Trust* and LLVM miscompilation via 3-way DDC.
* **Practical:** Enterprises deploying Gift for payment switches, custody vaults, and regulated fintech infrastructure receive machine-checkable binary constant-time proofs, reproducible bit-exact builds, and SLSA L3/L4 attestations out of the box.

### 6. Cross-References
* `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #4 DDC, `BINSEC/Rel`, `dudect-bencher`, TEE `SecretSink`)
* `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md` (Distroless musl & reproducible builds)
* **ADR-023** (Mode 3 IFC `Secret<T>`), **ADR-039** (Law #4 Mitigations), **ADR-065** (Pluggable Backends), **ADR-066** (Release Stripping & `GFTSPAN2`), **ADR-072** (`gift-vm` Path C Oracle)

---

## Appendix: Part 9 Constitutional Compliance & Zero-Drift Verification Matrix

| ADR ID | Global Keywords Added | `@` Attributes Added | Wall-2 (`gift-verifier`) LOC Added | Zone A/B `unsafe` Added | Subsystem / Pipeline Scope | Primary M38 Deep Engineering Detail Lock |
| :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **ADR-073** | `+0` (frozen at 30) | `+0` (0) | `+0` (`{syn, sha2}` only) | `0` | Front-End (`P0.0`/`P0.5`) | 6-bitset `u128` LL(2) $O(N)$ recovery automaton, poisoned `ErrorNode`s, trivia-free `syntax_hash` + sidecar `TriviaMap` |
| **ADR-074** | `+0` | `+0` | `+0` | `0` | Typechecker (`P1.5`) | Remy/Kiselyov level-based HM + Rank-2 `'t` level escape check, dual-span `ConstraintOrigin` blame, integer SNF dimensional unification |
| **ADR-075** | `+0` | `+0` | `0` (locks core kernel) | `0` | Dual-Wall (`P8`) | Topologically ordered hash-consed DAG `GFC1 v2` (`80B` hdr + trailing SHA-256), strictly non-recursive linear-time Wall 2 checker |
| **ADR-076** | `+0` | `+0` | `+0` | `0` | Persistence / CPS (`Zone B`) | Canonical 3-tuple `(tenant_id, type_hash, entity_id)` `FOR UPDATE` lock order + `GSP2` `CpsTenantHeader` BLAKE3-keyed MAC |
| **ADR-077** | `+0` | `+0` | `+0` | `0` | Query Compiler (`P3.5`/`L1-CIR`) | Unconditional `RelPlan<Row, B>` 4-backend tenant predicate injection + static loop-query `W-QUERY-N-PLUS-ONE` detector |
| **ADR-078** | `+0` | `+0` | `+0` | `0` | Memory / Codegen (`L1-MemIR`) | Perceus-style last-use `CowArc` in-place reuse + formal `T_a..T_e` guaranteed `rustc` NLL borrow-checker acceptance proof |
| **ADR-079** | `+0` | `+0` | `+0` (shared `I256` rules) | `0` | Core Kernels (`Zone A/VM`) | Shared `#![no_std] -F unsafe_code` `I256` Knuth-D single-rounding + Hamilton kernels; `P3.75` dense `StaticDfa` $O(n)$ zero-ReDoS |
| **ADR-080** | `+0` | `+0` | `+0` | `0` | DX / IDE / AI Tooling | Salsa 2022 `ParallelDatabase::snapshot()` `gift-lsp`, checkpointed `GFTSPAN2`/`GFTREC01` reverse-stepping DAP, read-only `gift mcp` |
| **ADR-081** | `+0` | `+0` | `+0` | `0` | Package / Supply Chain (`P3.0`) | Zero `build.rs`/proc-macro RCE graph + `gift.lock` v2 BLAKE3/effect-mask pinning + transitive `E-SEC-DEP-EFFECT-ESCALATION` firewall |
| **ADR-082** | `+0` | `+0` | `+0` | `0` | Security & Release CI | End-to-end `Secret<T>` (`subtle` + `zeroize` + `BINSEC/Rel` + `dudect-bencher`) + 3-way DDC CI (LLVM/Cranelift/`gift-vm`) & `--verify-repro` |

*End of Part 9 (`ADR-073` – `ADR-082`). Combined with Parts 1–8 (`ADR-001` – `ADR-072`), the Gift v1.0 Master Architecture Decision Record Encyclopedia now preserves all **82 locked architectural judgments** across Milestones 1–38 as permanent institutional knowledge.*
