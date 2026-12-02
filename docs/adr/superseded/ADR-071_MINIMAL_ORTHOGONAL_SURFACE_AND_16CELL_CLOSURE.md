> **Language**: **English** | [简体中文](../../i18n/zh-CN/docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md)

---
id: ADR-071
status: partially-superseded
superseded_by: ADR-072, ADR-074 (Class B keyword expansion only; all 8 Class A LL(1)/soundness fixes retained)
cell: I1..I5->O1..O4/LL1-Closure
discipline: PL/Surface-Grammar-Orthogonality
axis: Minimal-Orthogonal-Surface-16Cell-Closure
---

# ADR-071: Minimal Orthogonal Surface Grammar, Zero-Overload Contract & 16-Cell Proof Closure Lock

> **Status Revision Note (2026-11-27)**: [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) and [`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) have formally **superseded the Class B lexical-expansion portion of this decision** (the 28 global reserved keywords and 6 top-level keyword expansion), consolidating the surface vocabulary to the surgical self-hosting `16+4+2=22` surface aligned 100% with the live Rust frontend; simultaneously, they **fully retain all 8 Class A LL(1) closure and soundness fixes** (zero `;` / zero `/*` with `FE-02` 4-law continuation, strict ASCII identifiers and single-leading-`_` privacy, 100% exclusive `{ ... }` blocks and `Type(..base, f: v)` updates, strict syntactic `LValue` restriction, zero-conflict closed LL(1) grammar, `DecLit`/`SciLit`/`min` vs. SI `m` and closing-delimiter-anchored dedent, `Outcome<T, E>` with evidence-lattice meet $\sqcap$, and `SH-1`–`SH-20` self-hosting soundness closure).

- **Status**: `Partially Superseded by ADR-072 / ADR-074 (all 8 Class A LL(1)/soundness fixes retained; Class B 28-keyword expansion superseded)`
- **Date**: 2026-11-27
- **Decision Scope**: [`docs/spec/ref/grammar.ebnf`](../../archive/README.md#v01-corpus-disposition), [`scripts/check_ll1_grammar.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ll1_grammar.py), [`docs/spec/M2_SYNTAX_CST_FMT.md`](../../archive/README.md#v01-corpus-disposition), [`docs/spec/M3_SCOPE_MODULE_EDITION.md`](../../archive/README.md#v01-corpus-disposition), [`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../../archive/README.md#v01-corpus-disposition), [`proofs/lean4/Gift.lean`](../../../proofs/lean4/Gift.lean)
- **Preceding Lineage**: [`ADR-056`](../ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md), [`ADR-057`](../ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md), [`ADR-058`](../ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md), [`ADR-063`](../ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md), [`ADR-067`](../ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md), [`ADR-068`](ADR-068_SINGLE_SURFACE_NO_LEGACY.md), [`ADR-070`](../ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)
- **Superseded By**: [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), [`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)

## 1. Context & Problem Statement

In historical implementation grammars, surface productions suffered from three structural defects that obstructed mechanical consistency across the frontend syntax tree, type checker, and 16-cell proof matrix (`G-01..G-20`):

1. **Keyword & Delimiter Semantic Overloading**: `decide` served simultaneously as a top-level function declaration and an unresolved typed hole; `when` handled both conditional branching and pattern-match guards; local bindings did not distinguish immutable bindings from mutable slots, and transition operators `<-`, `+=`, and `-=` were permitted grammatically on arbitrary left-hand expressions rather than restricted syntactically to l-values (`LValue`).
2. **Missing Algebraic Data Type & Scoping Constructs**: Earlier grammars lacked sum types (`|`), generic parameters `<T>`, record field defaults, tuples `(A, B)`, qualified path expressions `Path ::= Ident ('.' Ident)*`, postfix `?` propagation, explicit termination-measure `while ... decreases ...` loops, and linear-lease scopes `with_lease`.
3. **Unclosed Grammar & LL(1) Conflict Hazards**: Early EBNF contained undefined non-terminals (such as `ListTail`, `MapTail`), redundant optional semicolons `';'?`, and naive trailing-comma rules `(Item (',' Item)* ','?)?` that introduced `FIRST/FOLLOW` conflicts, failing mechanical LL(1) closure verification.

To fulfill the single-surface principle established by `ADR-063` and `ADR-068`, this decision converges Gift's surface grammar to a minimal, strictly orthogonal, mechanically verified closed LL(1) grammar with **0 undefined non-terminals, 0 unreachable rules, and 0 LL(1) conflicts**.

## 2. Top-Level Six Orthogonal Primitives (Top-Level Orthogonal Basis)

> Note: The Class B top-level keyword expansion in this section was superseded by [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) §1–§2 and [`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) and narrowed to the surgical `16+4+2=22` surface; the table below is preserved as a historical decision record.

Every top-level declaration accepts an optional leading `pub` export modifier, and the core declaration space converges to the following **6 orthogonal keywords** (with pairwise-disjoint `FIRST` sets):

| Top-Level Keyword | Syntactic Production | Core Responsibility & Orthogonal Boundary |
| :--- | :--- | :--- |
| `type` | `TypeDecl` | Defines named records (`type Vault<T>(balance: Int = 0)`), sum types (`type Result<T, E> = Ok(T) \| Err(E)`), generic parameters `<T>`, and field defaults; uses parenthesized payloads to keep `{}` strictly for code blocks. |
| `entity` | `EntityDecl` | Defines stateful domain containers encapsulating state fields (parenthesized parameters or inner `var` declarations), `always`/`keep` invariant blocks, `_private` private helpers, and public/private methods. |
| `fn` | `FnDecl` | Defines pure functions and effectful functions carrying effect rows (`! Eff1, Eff2`), generic parameters `<T>`, return types `-> Type`, and `within Expr` latency/budget bounds. |
| `port` | `PortDecl` | Declares external effect or FFI interface boundaries (supporting multi-method `{ fn ... }` interface blocks and single-signature forms), serving as the syntactic anchor for cross-zone contract firewalls. |
| `unit` | `UnitDecl` | Declares physical dimensions or currency units (base dimensions `unit USD` and derived dimensions `unit Velocity = Meter / Second`). |
| `use` | `UseDecl` | Declares explicit, wildcard-free (`*` forbidden) module imports and `pub use` re-exports, supporting single-path aliases (`as`) and explicit brace-grouped imports. |

## 3. Zero Semantic Overloading & LL(1) Syntactic Contract

This decision establishes the following syntactic orthogonality and Class A closure constraints (with the Class B keyword-expansion portion superseded by [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), while all 8 Class A LL(1) and soundness fixes remain in force):

1. **Zero Overloading in Control Flow & Expressions**:
   - `decide("reason")` serves **solely** as an expression-level unresolved typed hole (`DecideHole`), permanently retired from top-level declaration position.
   - `if` / `else` is dedicated to conditional branching: value-level `IfExpr` requires an `else` branch (ensuring total expression evaluation and eliminating `'else'` `FIRST/FOLLOW` conflicts with `check ... else`), while statement-level `IfStmt` permits omitting `else`.
   - `when` serves **solely** as a `match` arm guard (`Pattern ('when' Expr)? '=>' (Block | Expr)`), no longer acting as `if`.
   - `check cond else { ... }` is dedicated to flat early-exit guards (`CheckStmt`).
2. **Bindings, Mutability & Syntactic `LValue` Restriction**:
   - `let Pattern (':' Type)? '=' Expr` declares immutable local bindings; `var Ident (':' Type)? '=' Expr` declares mutable local slots, both accepting optional type annotations `':' Type`.
   - State-transition operators `<-`, `+=`, and `-=` are restricted strictly to l-value paths (`Ident ('.' Ident | '[' Expr ']')*`) at the context-free grammar level via left-factored rules `LValueOrCallTail` / `LValueOrExprTail`, rejecting calls, postfix `?`, and arithmetic expressions as assignment targets during parsing.
3. **Strict Delimiter Orthogonality & Record Updates**:
   - `{ ... }` is reserved 100% for blocks (plus `use` groups and `entity`/`port`/`match` bodies); functional record updates uniformly use `Vault(..base, f: v)` (`Arg ::= '..' Expr | Expr (':' Expr)?`), while list and map literals uniformly use `[...]` and `[:]`.
4. **Linear Leases, Bounded Iteration & Budget Domains**:
   - `with_lease Ident '=' Expr Block` carries lexically scoped exact-once linear-lease semantics.
   - `while Expr 'decreases' Expr Block` mandates an explicit termination-decreasing measure; `for Pattern 'in' Expr Block` supports full pattern destructuring over iterables.
   - `within Expr Block` defines an explicit bounded-budget / latency scope expression.
5. **Types, Patterns & Statement Terminators**:
   - Supports postfix `?` error propagation, `|` sum types and or-patterns, tuples `(A, B)` (consistent across types, patterns, and expressions), and qualified paths `Path ::= Ident ('.' Ident)*` (consistent across types and patterns).
   - **Completely forbids `;` statement terminators**, separating statements and top-level items via explicit `'Newline'`; all comma-separated lists use right-factored rules (`List -> Item ListTail`, `ListTail -> (',' ListMore)?`, `ListMore -> List?`), permitting optional trailing commas with strictly 0 LL(1) conflicts.

## 4. Mechanical Verification & 16-Cell Closure Alignment

1. **Mechanical LL(1) Verification Gate**: Introduces the pure-Python, zero-external-dependency analyzer [`scripts/check_ll1_grammar.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ll1_grammar.py), which parses [`docs/spec/ref/grammar.ebnf`](../../archive/README.md#v01-corpus-disposition) directly, computes `NULLABLE`, `FIRST`, and `FOLLOW` sets across all productions and subexpressions via fixed-point iteration, and asserts:
   - Undefined non-terminals = `0`;
   - Unreachable rules from start symbol `Program` = `0`;
   - Occurrences of forbidden terminal `';'` = `0`;
   - LL(1) `FIRST/FIRST` and `FIRST/FOLLOW` conflicts = `0`.
2. **16-Cell Proof Closure Mapping**:
   - **Uniqueness**: Zero-conflict LL(1) productions and the single `Newline` separator guarantee unique deterministic parsing from token stream to CST.
   - **Fidelity**: Syntactic `LValue` restrictions and linear-lease contracts anchor ownership and state transitions directly on CST nodes, eliminating downstream lowering ambiguity.
   - **Completeness**: Product/sum types, tuples, bounded loops, and `decide("reason")` cover all expressive requirements of the self-hosting verifier and domain contracts.
   - **Optimality**: Eliminates dual-mode rules and keyword overloading from legacy grammars, with its Class A results folded by [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) into the surgical `14+3+2` strict MDL frontier.

## 5. Pareto Frontier & 16-Cell Full-Chain Formal Proof Mapping (`Gift59`–`Gift64`)

To unify the Pareto trade-off knees (`P-1`–`P-10`) from [`ADR-067`](../ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) with the 4-hop × 4-axiom proof matrix (`G-01`–`G-20`) defined in [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../../archive/README.md#v01-corpus-disposition) under a mechanized baseline, the Lean 4 formal proof suite expanded to **64 modules (`Gift01`–`Gift64`)**. Modules `Gift59`–`Gift64` form the dedicated Pareto-optimality and 16-cell full-chain closure chapter, later upgraded by [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) §4 from finite-sample comparative checks to universal infinite-space impossibility lower bounds over the 8 axes `O1..O8`:

| Lean 4 Module | Proof Domain & Core Propositions | Covered 16-Cell / Meta-Goals | Aligned Spec & Pareto Knees |
| :--- | :--- | :--- | :--- |
| **`Gift59_ParetoOptimalityFoundations`** | **Multi-Objective Pareto Dominance Foundations & Global Frontier Optimality**: Formalizes multi-objective dominance partial orders, non-dominated frontier criteria, and finite-sample comparative non-dominance checks interfacing with `ADR-072`'s 8-axis `O1..O8` universal frontier. | `G-04`, `G-20` | [`ADR-067`](../ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) `P-1`–`P-10`, [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), `SPEC-CONST-00` |
| **`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain`** | **Hop 1 Surface-Syntax Pareto Optimality & Full-Chain Meaning Preservation**: Formalizes zero-conflict LL(1) unique parsing, expansion fidelity, and orthogonal-basis irreducibility, proving the 4-axiom closure of Hop 1 ($I \to S$). | `G-01`, `G-02`, `G-03`, `G-04` | `ADR-071` §3, `ADR-072` §2, `SPEC-M1`/`SPEC-M2`, `P-1`/`P-5` |
| **`Gift61_Hop2_StaticSemanticsParetoAndFullChain`** | **Hop 2 Static-Semantics (Types, Effects & Ownership) Pareto Optimality & Full-Chain Preservation**: Proves decidable termination of two-phase static inference, anti-vacuity of evidence-lattice meet $\sqcap$, and honest `QF_NIA` rejection boundaries for Hop 2 ($S \to T$). | `G-05`, `G-06`, `G-07`, `G-08` | `SPEC-M3`/`SPEC-M4`, `ADR-060`, `P-9` |
| **`Gift62_Hop3_LoweringDistributedParetoAndFullChain`** | **Hop 3 Lowering & Distributed-Semantics Pareto Optimality & Full-Chain Preservation**: Formalizes canonical wire injectivity, `Outcome4` retry safety, crash-checkpoint bisimulation, and exact-once lease cleanup for Hop 3 ($T \to C$). | `G-09`, `G-10`, `G-11`, `G-12` | `SPEC-M4`/`SPEC-M6`, `P-10` |
| **`Gift63_Hop4_MachineWall2ParetoAndFullChain`** | **Hop 4 Machine Execution & Wall-2 Proof-Kernel Pareto Optimality & Full-Chain Preservation**: Formalizes bit-exact DST, zero-`unsafe` memory safety, the 16 KiB static stack ceiling, and unified Wall-2 independent re-verification soundness for Hop 4 ($C \to M$). | `G-13`, `G-14`, `G-15`, `G-16`, `G-19` | `SPEC-M6`/`SPEC-M7`/`SPEC-M8`, `SPEC-CONST-00` §1.4 |
| **`Gift64_Grand16CellAndParetoMasterTheorem`** | **Grand 16-Cell Four-Hop Full-Chain Fusion & Global Pareto Frontier Master Theorem (`grand_16cell_full_chain_and_pareto_master`)**: Composes `Gift59`–`Gift63` into the end-to-end 16-cell and Pareto master theorem, completing the 64-module formal closure. | `G-17`, `G-18`, `G-19`, `G-20` | `SPEC-CONST-00`, `SPEC-M8` |

**Honest Verification Boundary**: `Gift01`–`Gift64` are governed uniformly by the `proofs/lean4/` Lake configuration (`autoImplicit = false`, `warningAsError = true`) and the `0 sorry / 0 custom axiom` gate; during static documentation updates without live compiler invocation, kernel type-checking and per-module theorem counts remain authoritative solely from local execution of `lake build` and [`scripts/verify_lean_zero_sorry.sh`](../../../scripts/verify_lean_zero_sorry.sh).

## 6. Knowledge Graph Edges

- `[superseded_in_part_by]` $\to$ [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), [`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) (supersedes the Class B 28-keyword expansion and narrows to `16+4+2=22`; retains all 8 Class A LL(1) and soundness fixes)
- `[supersedes]` $\to$ [`ADR-063`](../ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md) (surface-grammar productions, inheriting its 16-cell closure axioms)
- `[refines]` $\to$ [`ADR-067`](../ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) (maps Pareto knees `P-1`–`P-10` into the `Gift59`–`Gift64` formal closure)
- `[refines]` $\to$ [`docs/spec/M2_SYNTAX_CST_FMT.md`](../../archive/README.md#v01-corpus-disposition)
- `[refines]` $\to$ [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/ref/grammar.ebnf`](../../archive/README.md#v01-corpus-disposition)
- `[verified_by]` $\to$ [`scripts/check_ll1_grammar.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ll1_grammar.py)
- `[verified_by]` $\to$ [`proofs/lean4/Gift.lean`](../../../proofs/lean4/Gift.lean)
