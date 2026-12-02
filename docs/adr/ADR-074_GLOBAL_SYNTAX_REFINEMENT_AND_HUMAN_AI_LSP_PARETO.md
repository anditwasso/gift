> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)

---
id: ADR-074
status: accepted
date: 2026-11-27
generation: "Gen 6"
spec_domain: "Global-Syntax-Refinement/Human-AI-LSP-Pareto/Ecosystem-Migration-Boundaries"
cell: I1..I5->O1..O4/Global-Syntax-Refinement-And-Ecosystem-Locks
discipline: PL/Compiler-Frontend/Systems-Engineering/Ecosystem-Architecture
axis: LL1-Grammar-Audit-Tripartite-Pareto-Zero-Registry-Strangler-Outcome4
supersedes: []
superseded_by: []
depends_on:
  - ADR-056
  - ADR-057
  - ADR-063
  - ADR-065
  - ADR-067
  - ADR-072
  - ADR-073
---

# ADR-074: Global Syntax Refinement, Tripartite Human/AI/LSP Strict Pareto Simplifications, Rejected Pseudo-Elegance Traps & Ecosystem Migration Hard Boundaries

- **Status**: `Accepted`
- **Date**: 2026-11-27
- **Decision Scope**: [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition), [`docs/spec/M1_LEXER_PHYSICAL.md`](../archive/README.md#v01-corpus-disposition), [`docs/spec/M2_SYNTAX_CST_FMT.md`](../archive/README.md#v01-corpus-disposition), [`docs/spec/M3_SCOPE_MODULE_EDITION.md`](../archive/README.md#v01-corpus-disposition), [`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../archive/README.md#v01-corpus-disposition), [`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../archive/README.md#v01-corpus-disposition), [`docs/spec/ref/grammar.ebnf`](../archive/README.md#v01-corpus-disposition), [`docs/spec/ref/tokens.json`](../archive/README.md#v01-corpus-disposition), [`docs/spec/ref/stdlib.sig`](../archive/README.md#v01-corpus-disposition), [`docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../archive/README.md#v01-corpus-disposition), [`docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](../archive/README.md#v01-corpus-disposition)
- **Preceding Lineage**: Directly builds upon [`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) (lexicographic constrained multi-objective Pareto theory and dual-semicircle falsification closure), [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) (P-1 zero-overload 22-keyword `16 + 4 + 2` self-hosting knee), [`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) (syntax Pareto knee and `P-1`/`P-3` principles), [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) (Three-Zone Zone A/B/C isolation boundary), [`ADR-056`](ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md) (`FE-01` constructor-vs-block orthogonality law), and [`ADR-057`](ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md) (`FE-02` deterministic semicolon-free continuation law)

Following [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), which locked the P-1 zero-overload 22-keyword self-hosting knee, and [`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md), which established lexicographic constrained multi-objective Pareto theory ($\operatorname{lex-min}(V_1(L), \mathbf{J}_2(L))$) and dual-semicircle falsification closure, this decision formalizes four groups of architectural and syntactic locks for global grammar consistency, human-AI collaborative engineering efficiency, and large-scale ecosystem migration: (1) 3 grammar defect fixes identified by a 10-dimensional full-syntax audit; (2) 6 surface and standard-library simplifications achieving strict tripartite "Human + AI + Live LSP Completion" Pareto wins; (3) a permanent ledger of 7 explicitly rejected pseudo-elegance traps; and (4) hard boundaries for global ecosystem assembly, legacy codebase migration, and cross-boundary four-state `Outcome`.

## 1. Three Grammar Defect Fixes from the 10-Dimensional Full-Syntax Audit

While strictly preserving the `ADR-072` P-1 zero-overload `16 + 4 + 2 = 22` keyword budget and the zero-conflict LL(1) $k=1$ hard constraint (Priority-1, $V_1(L) = 0$), a 10-dimensional full-syntax audit was conducted over [`M1_LEXER_PHYSICAL.md`](../archive/README.md#v01-corpus-disposition), [`M2_SYNTAX_CST_FMT.md`](../archive/README.md#v01-corpus-disposition), [`tokens.json`](../archive/README.md#v01-corpus-disposition), and [`grammar.ebnf`](../archive/README.md#v01-corpus-disposition) (covering lexical terminal completeness, operator associativity and precedence, continuation-law coupling, invariant proof attachment, pattern and collection orthogonality, error-recovery boundaries, zero semantic overloading, MDL description length, formatter idempotence, and self-hosting closure). The audit identified and formally locked the following 3 grammar defect fixes.

### 1.1 Defect Fix G-FIX-1: Full-Chain Alignment of 7 Literal Classes

- **Audit Finding**: [`M1_LEXER_PHYSICAL.md`](../archive/README.md#v01-corpus-disposition) §4 already fully specified decimal and non-decimal integers (`0x`/`0b`/`0o`), exact decimals and scientific notation (`DecLit`/`SciLit`), juxtaposed dimensional literals (`UnitLit`/`UnitSuffix`), duration literals (`DurationLit`), standard/triple-quoted/interpolated/raw strings (`StrLit`/`r"..."`), byte literals (`b"..."`/`br"..."`), and boolean literals (`true`/`false`); however, a mapping gap existed between the `Literal` terminal production in [`grammar.ebnf`](../archive/README.md#v01-corpus-disposition) and the lexical classification, leaving `SciLit`, non-decimal integers, `RawStrLit`, and `BytesLit` without explicit alignment declarations at the grammar-terminal layer.
- **Decision**: Unify the physical lexical layer, machine-readable token table [`tokens.json`](../archive/README.md#v01-corpus-disposition), and closed grammar [`grammar.ebnf`](../archive/README.md#v01-corpus-disposition) under a **strict 7-class literal terminal system**, maintaining zero raw `FloatLit` in Zone A/B, zero `!is_dec` bypasses, strict disambiguation between `min` and SI meter `m`, and closing-delimiter-anchored dedent for triple-quoted strings:

| # | Canonical Literal Class | Grammar Terminal | Covered Lexical Forms & Physical Invariants |
| :---: | :--- | :--- | :--- |
| 1 | **Integer Literals** | `IntLit` | Decimal `[0-9][0-9_]*` and non-decimal `HexLit` (`0x`), `BinLit` (`0b`), `OctLit` (`0o`); non-decimal forms forbid decimal points and exponent suffixes. |
| 2 | **Exact Decimal Literals** | `DecLit` | Fractional decimals (`IntLit '.' [0-9]...`) and scientific notation `SciLit` (`[eE][+-]?[0-9][0-9_]*`); raw `FloatLit` is strictly forbidden in Zone A/B. |
| 3 | **Duration Literals** | `DurationLit` | Exclusive allowlisted suffixes `ns\|us\|ms\|s\|min\|h`; minutes are fixed as `min`, ambiguous `1d` is forbidden, sharing the same validation channel as `is_dec`. |
| 4 | **Physical Dimension & Currency Literals** | `UnitSuffix` | Numeric literal immediately followed (zero whitespace) by a `unit`-declared suffix (e.g., `100USD`, `10m`, `2.5km`); single-letter `m` is reserved exclusively for SI meters. |
| 5 | **String Literals** | `StrLit` | Standard double-quoted `"..."`, multiline triple-quoted `"""..."""` (closing-delimiter-anchored dedent), interpolated strings (`Normal ↔ Str ↔ Interp` stack), and raw strings `r"..."`/`r#"..."#`; all subject to NFC, Stream-Safe $K \le 30$, and zero-Bidi pre-checks. |
| 6 | **Byte Literals** | `BytesLit` | `b"..."` and raw byte strings `br"..."`/`br#"..."#`; restricted strictly to printable ASCII bytes and standard escapes, statically typed as `Bytes`, rejecting non-ASCII with `E-LEX-NON-ASCII-BYTE-LIT`. |
| 7 | **Boolean Literals** | `'true' \| 'false'` | The only two built-in boolean constants, belonging to the global keyword table. |

### 1.2 Defect Fix G-FIX-2: Raising `|>` Pipeline Precedence & Strict Non-Associativity of Comparisons

- **Audit Finding**:
  1. The prior [`grammar.ebnf`](../archive/README.md#v01-corpus-disposition) placed the pipeline production `Pipeline ::= LogicOr ('|>' LogicOr)*` at the lowest precedence (below `||`, `&&`, `==`/`!=`, and `<`/`<=`/`>`/`>=`). Consequently, `xs |> count > 0` parsed as `xs |> (count > 0)`, and `a |> f == b |> g` required redundant parentheses, contradicting the intuitive semantics of dataflow pipelines as value-transformation combinators.
  2. The prior productions `Equality ::= Comparison (('==' | '!=') Comparison)*` and `Comparison ::= Range (('<' | '<=' | '>' | '>=') Range)*` used `*` repetition, allowing `a < b < c` or `a == b == c` to parse as left-associative boolean comparisons `(a < b) < c`, conflicting with mathematical chained inequalities and producing misleading type errors.
- **Decision**:
  1. **Raise `|>` precedence above `Comparison` and below `Range` (preserving left-associativity)**:
     ```ebnf
     Expr       ::= LogicOr ;
     LogicOr    ::= LogicAnd ('||' LogicAnd)* ;
     LogicAnd   ::= Equality ('&&' Equality)* ;
     Equality   ::= Comparison (('==' | '!=') Comparison)? ;
     Comparison ::= Pipeline (('<' | '<=' | '>' | '>=') Pipeline)? ;
     Pipeline   ::= Range ('|>' Range)* ;
     ```
     Thus `xs |> len > 0 && ys |> is_empty` and `a |> f == b |> g` deterministically parse without parentheses as `((xs |> len) > 0) && (ys |> is_empty)` and `(a |> f) == (b |> g)`, while `x |> f |> g` remains a left-associative value pipeline;
  2. **Make comparison and equality operators strictly non-associative**: Tighten `Equality` and `Comparison` suffixes from `*` to at most once `?` (tightening `EqTail` / `CompTail` accordingly). Two-sided range constraints **MUST** be written explicitly as `0 <= i && i < n`; unparenthesized chained comparisons (such as `a < b < c` or `a == b == c`) are deterministically rejected during parsing, preserving 0 LL(1) conflicts and eliminating semantic illusions.

### 1.3 Defect Fix G-FIX-3: Explicit `by` Evidence Slot on `InvariantDecl` & Leading `|` Normalization for Sum Types

- **Audit Finding**:
  1. The prior `InvariantDecl ::= ('always' | 'keep' | 'never') Expr ;` lacked an optional proof/specification attachment slot, preventing entity invariants from directly declaring dependencies on standalone lemma paths or externally verified specifications at the declaration site, severing static traceability between source intent and the Wall-2 `GFC1` proof graph;
  2. Multi-line sum-type declarations `type Expr = ...` formatted with a leading `|` on the first variant (e.g., `| Lit(Int)` after a newline) had a coupling gap with the `FE-02` continuation law and newline tolerance after `'='` in `TypeRhs`, risking divergence between the canonical formatter and manual multi-line layout at the first `|`.
- **Decision**:
  1. **Add an optional `by Path` slot to `InvariantDecl`**:
     ```ebnf
     InvariantDecl ::= ('always' | 'keep' | 'never') Expr ('by' Path)? ;
     ```
     Reusing the existing contextual keyword `by` (zero new global keywords), `FIRST(Expr)` and `'by'` in `FOLLOW(Expr)` remain LL(1)-unambiguous. This slot directly binds entity invariants to named specification/lemma paths, feeding into the `GFI1` `proof_hash` and the Wall-2 verification dependency graph;
  2. **Normalize leading `|` productions and continuation rules for sum types**: Permit deterministic controlled newlines after `'='` and before each `'|'` in `TypeDeclBody` and `TypeRhs` (coordinated with `FE-02`), supporting both single-line forms without a leading `|` (`type State = Open | Closed`) and multi-line leading-`|` forms (each variant on its own line starting with `|`), guaranteeing $O(1)$ single-line VCS diffs when adding or removing any variant while preserving 0 LL(1) conflicts.

## 2. Six Tripartite "Human + AI + Live LSP Completion" Strict Pareto Simplifications

Under the lexicographic constraint framework of [`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) §2, while strictly satisfying Priority-1 hard constraints ($V_1(L) = 0$: zero new global keywords, 0 LL(1) conflicts, zero semantic overloading, zero static safety degradation), Priority-2 engineering cost is refined into a **tripartite collaborative vector**:

$$\mathbf{J}_{\text{tri}}(L) = \big( J_{\text{human}}(L),\ J_{\text{AI}}(L),\ J_{\text{LSP}}(L) \big)$$

measuring respectively human reading/writing cognitive load and boilerplate noise, AI/LLM corpus MDL code length and single-shot generation accuracy (`pass@1`), and live LSP local-prefix deterministic completion precision and latency. A syntactic or standard-library simplification is admitted only when, under $V_1 = 0$, all three parties are non-degrading and at least one strictly improves. This decision formally locks the following **6 tripartite strict Pareto simplifications**:

| ID | Simplification | Normative Form & Constraints | Human Ergonomics ($J_{\text{human}}$) | AI Generation & MDL ($J_{\text{AI}}$) | Live LSP Completion ($J_{\text{LSP}}$) |
| :---: | :--- | :--- | :--- | :--- | :--- |
| **S-1** | **Default Prelude** | Include the closed core set (`Int`/`Bool`/`Text`/`Bytes`/`Decimal`, `Option`/`Some`/`None`, `Result`/`Ok`/`Err`, `Outcome`, `List`/`Map`/`Set`, and standard rounding modes) in a read-only default Prelude; forbid wildcard imports and implicit user shadowing | Eliminates repetitive mechanical `bind` boilerplate at the top of every file, surfacing domain intent immediately | Consistently reduces fixed per-file prefix tokens and eliminates frequent "missing core import" compilation failures | Provides accurate core type/variant completions and hover signatures with zero import prefix and minimal candidate noise |
| **S-2** | **`check c else .Variant`** | Extend `CheckStmt` to support `check Expr 'else' '.' 'Ident' ('(' ArgList? ')')?` (coexisting with `check Expr 'else' Block`), desugaring via bidirectional type inference and `SH-8` unique-variant lifting into early error propagation (typed as `Never` $\bot$) | Compresses high-frequency precondition guards into flat single-line contracts, eliminating `{ Err(...) ? }` boilerplate shells | Significantly reduces brace-matching and omitted-`?` errors while shortening guard-statement MDL | Upon typing `else .`, LSP instantly enumerates all valid variants of the enclosing function's return error sum type with zero irrelevant candidates |
| **S-3** | **Trailing `..` in Patterns** | Uniformly support explicit trailing rest `..` in named record patterns `Vault(owner: a, ..)`, positional constructor patterns `Header(magic, ..)`, and slice patterns `[head, ..tail]` / `[first, ..]` | Focuses on fields relevant to the current branch, preventing unrelated field evolution from causing cascading boilerplate edits while requiring explicit `..` to prevent silent omissions | Eliminates full-field hallucination on wide records and reduces refactoring patch span | Incrementally suggests unbound fields from the target struct inside pattern parentheses and automatically offers `, ..)` closure |
| **S-4** | **Multi-Dimensional Indexing `m[i, j]`** | Extend `PostfixTail` and `LValue` indexing productions to `'[' Expr (',' Expr)* ']'` (0 new keywords) to uniformly support multi-dimensional matrix/grid/composite-key reads `m[i, j]` and writes `m[i, j] <- v` | Matches mathematical multi-index notation, removing intermediate slice proxies and nested `m[i][j]` bracket clutter | Reduces nested-bracket mismatch errors and simplifies multi-dimensional bounds guards and invariants | Provides per-axis parameter type hints inside `[` from the container's dimension signature and exact per-coordinate out-of-bounds diagnostic spans |
| **S-5** | **Specification `by Path`** | Uniformly reuse the contextual keyword `by` in `InvariantDecl` (`always`/`keep`/`never Expr by Path`) and well-founded specification clauses to reference verified lemmas or specification contracts by path | Separates proof dependencies from business logic, keeping entity declarations concise, readable, and statically auditable | Avoids inlining verbose proof scripts inside business functions, lowering context-window pressure | Upon typing `by `, LSP indexes workspace-verified lemma paths matching the target proposition type for precise completion and go-to-definition |
| **S-6** | **`.rev()` / `.step()` / `.indexed()`** | Freeze three zero-keyword iteration combinators on ranges and ordered sequences in [`stdlib.sig`](../archive/README.md#v01-corpus-disposition); `.step(n)` statically requires `n >= 1` to preserve Zone A bounded termination | Declaratively expresses reverse iteration, stride, and index destructuring (e.g., `for (i, x) in xs.rev().indexed()`) with zero manual decrement mental overhead | Eliminates classic `len - 1` off-by-one bugs and inverted stride signs | Typing `.` after a `Range`/`List` immediately surfaces the three combinators with exact tuple element types driving downstream pattern completion |

**Zero-Keyword-Expansion Verification**: Across all 6 simplifications, new global keywords = **`0`**, new contextual keywords = **`0`**, and new LL(1) conflicts = **`0`**, remaining strictly within the `ADR-072` `16 + 4 + 2 = 22` word boundary.

## 3. Ledger of 7 Explicitly Rejected Pseudo-Elegance Traps

During surface-language evolution review, several popular syntactic sugars from mainstream languages appeared superficially concise or familiar, yet failed dual-semicircle falsification by violating Priority-1 hard constraints (LL(1) ambiguity, P-1 semantic overloading, degradation of Selective Control, or implicit safety loss) or strictly degrading the tripartite Pareto vector. They are permanently recorded in this rejection ledger and **MUST NOT** be reintroduced in future evolution:

| ID | Rejected Pseudo-Elegance Trap | Superficial Appeal | Falsification Basis & Priority-1 / Tripartite Pareto Counterexample | Canonical Gift Alternative |
| :---: | :--- | :--- | :--- | :--- |
| **`TRAP-1`** | **`-> T ! E`** (overloading `! E` for value-level error returns) | Mimics compact error-return annotations from some systems languages | `!` in Gift is strictly reserved for Algebraic Effects rows (`EffectRow ::= '!' Path (',' Path)*`). Overloading it for value errors violates P-1 zero semantic overloading (`OverloadEntropy > 0`) and fractures first-class algebraic composability of `Result<T, E>` and four-state `Outcome<T, E>`. | Write return types explicitly as `-> Result<T, E>` or `-> Outcome<T, E>`; reserve `!` exclusively for effect rows. |
| **`TRAP-2`** | **`x := e`** (short variable declaration operator) | Omits the `bind` keyword for visual brevity | Introduces a synonymous dual spelling alongside `bind x = e`, increasing grammar and cognitive entropy; widens lookahead branching at statement-initial `Ident` and creates visual confusion across `=`, `:=`, and `<-`, weakening instant human/AI distinction between declarations and transitions. | Uniformly use `bind Pattern (: Type)? = Expr` for immutable bindings. |
| **`TRAP-3`** | **Merging `=` and `<-`** (removing `<-` and reusing `=` for mutable assignment) | Removes one operator token and matches C/Python convention | Destroys the orthogonal separation between mathematical equality / immutable binding (`=`) and controlled state transitions (`<-`), introducing high-risk semantic overloading so static audits and code reviews can no longer identify state mutations at the lexical level, violating Selective Control. | Permanently separate `=` (binding/equality/default) from `<-`/`+=`/`-=` (strict `LValue` state transitions). |
| **`TRAP-4`** | **`x => e` / `\|x\| e` closure syntax** | Familiar functional one-line anonymous function shorthand | `x => e` creates unresolvable LL(1) $k=1$ prefix conflicts with expressions and `match` arm `=>` (e.g., `(a, b) => ...` requires unbounded lookahead or backtracking); `\|x\| e` collides with sum-type/or-pattern `\|` and logical-or `\|\|`, while implicit environment capture hides uncontrolled escapes and lifetime taxes under Zone A's zero-heap / 16 KiB stack ceiling. | Use named helper functions `fn _helper(...)`, controlled standard-library combinators, and explicit dataflow passing. |
| **`TRAP-5`** | **`f<T>(x)` / `?.` / indentation blocks** | Traditional generic call syntax, optional chaining, and braceless indentation | (1) Expression-position `f<T>(x)` triggers classic LL(1) ambiguity with `<`/`>` (`f < a > (b)` cannot be disambiguated at $k=1$ without symbol-table feedback); (2) `?.` masks failure paths by silently propagating `None`, causing null cascades (banned as `E-SYN-FORBIDDEN-OPT-CHAIN`); (3) indentation blocks introduce fragile whitespace state machines that cause silent scope drift across copy-paste, diff merges, and AI generation. | Bidirectional type inference (assisted by binding annotations); explicit `?`, `check ... else`, or `match`; universal `{ ... }` block delimiters. |
| **`TRAP-6`** | **Silent default `round(x)`** (omitting the rounding-mode parameter) | Drops one argument to match scripting-language habits | In financial settlement, tax clearing, and physical-dimension calculations, rounding direction (`HalfEven`/`HalfUp`/`Floor`/`Ceiling`/`Trunc`) is high-risk domain intent rather than a mechanical detail. Silent default rounding introduces invisible drift in ledger conservation and compliance audits, violating Selective Control. | Require two-argument `round(expr, mode)` (`RoundExpr`) syntactically to lock deterministic rounding modes explicitly. |
| **`TRAP-7`** | **Dual-track `fn = Expr`** (single-expression function equals shorthand) | Saves ~2 characters on one-line pure functions | Creates a zero-semantic-gain dual spelling alongside `fn ... { Expr }`, violating canonical single-form expression; expanding a 1-line function to 2 lines forces manual rewriting of `=` to `{ ... }`, polluting `git diff`, while increasing `=` contextual overloading and AI/formatter branching entropy. | Uniformly use `{ ... }` tail-expression bodies, naturally written on one line as `fn f(x: Int) -> Int { x + 1 }`. |

## 4. Global Ecosystem & Migration Hard Boundaries

To ensure that Gift maintains a minimal Trusted Computing Base, Anti-NIH discipline, and mathematical honesty across real-world industrial ecosystems, large legacy migrations, and distributed cross-boundary collaboration, this decision locks three global ecosystem and migration hard boundaries.

### 4.1 Single Composition Root `gift.toml` + `crates.io` / Git+SHA256 Zero Self-Hosted Central Registry

Building upon [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../archive/README.md#v01-corpus-disposition) §1 and [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](../archive/README.md#v01-corpus-disposition) §2:

1. **Single Composition Root**: All workspace dependency constraints, abstract `port` adapter bindings (`[bind]`), inheritance of the 34 `One-Best-Default` wheels, build-time capability budgets (`BuildCapabilityBudget`), and target profiles converge exclusively in the root manifest `gift.toml` and offline lockfile `gift.lock` v2; any underlying `.gift-build/Cargo.toml` exists solely as a one-way compiler-generated read-only build artifact and must never be hand-maintained as a second manifest.
2. **Zero Self-Hosted Central Registry**: Gift **MUST NOT** build or operate an independent centralized public package registry server. External dependencies strictly follow a dual-source zero-central-registry topology:
   - **Zone C host and infrastructure wheels**: Reuse the mature Rust ecosystem on `crates.io` directly (pruned by static effect rows with `default-features = false` by default);
   - **Native Gift modules and controlled business packages**: Use decentralized **Git repositories + immutable commit hashes + cryptographic SHA-256 / BLAKE3 content pinning** (where `BLAKE3` belongs strictly to non-TCB tooling; the Wall-2 trusted verification kernel locks strictly to `{syn, sha2}` pure SHA-256), recorded directly in `gift.lock` v2.
3. **Supply-Chain Determinism & Zero-RCE Gate**: Retain `pubgrub` CDCL conflict-driven version resolution and major-version namespace isolation for diamond dependencies, permanently forbidding arbitrary build-time code execution (no `build.rs`, no implicit procedural macros, `ERR_PKG_RCE_FORBIDDEN`) to guarantee fully reproducible offline builds and a minimal supply-chain attack surface.

### 4.2 Legacy Migration Boundary: Strangler Fig + Skeleton Lifter + `decide` Holes (Rejecting Generic Black-Box Decompilation)

1. **Rejection of Generic Black-Box Auto-Decompilation / Full Auto-Transpilation**: Arbitrary legacy C/C++/Rust/Java/Go/Python codebases embed undeclared concurrency assumptions, implicit global state, non-deterministic side effects, and potential undefined behavior (UB). By Rice's theorem and the undecidability of reverse-inferring program intent, attempting to "one-click auto-transpile" legacy source via a generic black-box decompiler into formally proved Gift Zone A code inevitably triggers one of two engineering failures: (a) unreadable, unmaintainable mechanical output that forfeits Selective Control, or (b) vacuous or fabricated postconditions constituting proof laundering. Consequently, the Gift toolchain **MUST NOT** promise or build a generic black-box full-auto decompilation pipeline.
2. **Locked Three-Stage Incremental Migration Paradigm**: Migrating legacy systems to Gift follows one deterministic engineering path:
   - **Layer 1: Strangler Fig Boundary**: Encapsulate legacy systems behind explicit `port` interfaces and the Zone C FFI panic firewall to block legacy non-determinism and exceptions from leaking into the new core; implement high-risk core domains and new state machines natively in Gift Zone A/B, replacing legacy slices incrementally until retirement;
   - **Layer 2: Deterministic Skeleton Lifter**: Migration tooling deterministically extracts pure data `type` declarations, physical `unit` dimensions, and external `port` signatures solely from machine-readable external contracts (OpenAPI 3.1, Protobuf v3, Wasm WIT, SQL DDL schemas, and public C/Rust signatures), strictly forbidding hallucinated or inferred implicit business invariants;
   - **Layer 3: Explicit Typed Intent Holes `decide("reason")`**: Wherever core business rules, conservation laws, or safety preconditions cannot be mechanically derived from legacy contracts, the Lifter emits explicit typed holes `decide("...")`, integrating into code review and human-AI workflows where domain engineers incrementally discharge them into `always`/`keep`/`never` invariants and pure logic—governed by the Wall-2 zero-`TrustHole` release gate (modules with open `decide` holes may run local development checks but are strictly barred from production release signing).

### 4.3 Universality of Four-State `Outcome<T, E>` Across All External Boundaries

Grounded in distributed-systems CAP / FLP / Two-Generals impossibility lower bounds and [`M4_SEMANTICS_TYPES_PROOFS.md`](../archive/README.md#v01-corpus-disposition) / [`00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition) `N-05`:

1. **Incompleteness of Two-State `Result<T, E>` Across External Boundaries**: Within pure computation or in-process deterministic calls, `Result<T, E>` suffices to separate success (`Ok`) from definite failure (`Err`). However, once execution crosses an external `port` boundary (HTTP/gRPC networks, database transactions, message queues, filesystems, hardware peripherals, subprocesses, or `within Expr Block` timeout-budget domains), physical reality always admits a disconnection window where the remote commit outcome is unknown. Collapsing that state into two-state `Err` prevents callers from distinguishing statically between "definitely uncommitted (safe to retry)" and "outcome unknown (retrying risks double-spending or duplicate charges)".
2. **Universal Four-State Recovery Lattice Contract**: This decision locks the **four-state recovery lattice `Outcome<T, E>`** as the universal return contract across all external `port` boundaries and `within` budget domains:
   $$\text{Ok}(T) \sqsubseteq \text{Fail}(E) \sqsubseteq \text{Cancel} \sqsubseteq \text{Halt}$$
   - **`Ok(T)`**: The external operation definitely committed and returned a boundary-validated payload;
   - **`Fail(E)`**: The external operation definitely failed without commit side effects, permitting explicit handling or policy-governed retry;
   - **`Cancel`**: Cooperative cancellation definitely took effect, entering structured cleanup and deterministic linear-lease release;
   - **`Halt` (Belnap `UnknownDisconnect(⊥)`)**: Network disconnection, timeout truncation, or peer unreachability occurred; remote commit state is unknown.
3. **Unknown-Disconnect Safety Red Line**: Every caller receiving `Outcome<T, E>` **MUST** handle all four states via exhaustive `match` or explicit propagation; in the `Halt` branch, the protocol layer and runtime (`gift-runtime-ledger`) strictly forbid automatic reversal or blind replay, forcing convergence to read-only state probes and idempotent reconciliation state machines.

## 5. Honesty Boundaries & Implementation Status

1. **Distinction Between Formal Constraints and Empirical Metrics**: The 3 grammar defect fixes in §1, the "zero new global keywords / 0 LL(1) conflicts" properties of the 6 simplifications in §2, the syntactic/semantic counterexamples for the 7 pseudo-elegance traps in §3, and the CAP/FLP and Rice theoretical bounds in §4 are statically verifiable structural and formal decisions; conversely, actual human coding-speed improvements across large teams, commercial LLM `pass@1` gains, and live LSP completion hit rates for the 6 tripartite simplifications are empirical metrics that must be calibrated experimentally on `Gift-Eval-50` and interactive benchmarks rather than substituted by theoretical derivation.
2. **Synchronization Status & Downstream Closure**: This decision freezes the normative specification and index registration in Layer 1 (`docs/adr/`); Layer 0 machine-readable contracts ([`grammar.ebnf`](../archive/README.md#v01-corpus-disposition), [`tokens.json`](../archive/README.md#v01-corpus-disposition), [`stdlib.sig`](../archive/README.md#v01-corpus-disposition)), the compiler frontend (`P1CanonicalFrontend`), the LSP completion engine, and local `cargo`/`lake` verification close incrementally along the Single-Spine engineering plan.

## 6. Knowledge Graph Edges

- `[refines]` $\to$ [`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) (instantiates tripartite human/AI/LSP simplifications and global ecosystem hard boundaries under lexicographic constrained multi-objective Pareto theory)
- `[refines]` $\to$ [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) (closes 3 grammar defects and 6 tripartite simplifications strictly within the P-1 zero-overload `16 + 4 + 2 = 22` keyword budget)
- `[refines]` $\to$ [`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) (expands the permanent rejection ledger of 7 pseudo-elegance traps `TRAP-1`–`TRAP-7`)
- `[refines]` $\to$ [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) (locks zero self-hosted central registry, Strangler Fig migration boundary, and cross-`port` four-state `Outcome` universality)
- `[refines]` $\to$ [`ADR-056`](ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md) (reinforces exclusive `{ ... }` blocks and single-track `fn` / constructor orthogonality)
- `[refines]` $\to$ [`ADR-057`](ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md) (coordinates `FE-02` continuation rules with leading-`|` sum-type formatting)
- `[governs]` $\to$ [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/M1_LEXER_PHYSICAL.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/M2_SYNTAX_CST_FMT.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/ref/grammar.ebnf`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/ref/tokens.json`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/ref/stdlib.sig`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](../archive/README.md#v01-corpus-disposition)
- `[verified_by]` $\to$ [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py)
## 7. MECE Reconciliation Note (Current Clean Spec v1.0 Authority)

This historical decision record is preserved verbatim above for provenance. Under the current Gift Core v1.0 normative specifications, the following boundaries reconcile and supersede legacy v0.1 references:

- **Frozen 21-Word Surface & Literal/Operator Closure**: The historical 22-keyword (`16 + 4 + 2`) surface and archived `M1`–`M5` specifications are superseded by the frozen **21-word** LL(1) grammar (`17` global + `2` contextual `in`/`by` + `2` loop-only `break`/`continue`), 7-class literal closure, 18 Pratt precedence levels, and 10-token ASI continuation set in [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) and [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md).
- **Human/AI/LSP Tripartite Observability & Causal Quadruple**: Tripartite human/AI/LSP observability, dual-track visibility regulation, and `GFTSPAN1` bidirectional traceability are governed by [`spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md`](../../spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md).
- **Air-Gapped Wall 2 TCB & Wire Formats**: The historical `{syn, sha2}` Wall 2 reference and `GFC1`/`GFI1` names are superseded by the zero-external-dependency `#![no_std]` Wall 2 TCB (`gift-tcb-core`, 12 microkernels, `gift-verdict-mux`) and the frozen `GFC3-v1 Raw` / `GFI2-GUA` / `GFABI1` contracts in [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) and [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md).
