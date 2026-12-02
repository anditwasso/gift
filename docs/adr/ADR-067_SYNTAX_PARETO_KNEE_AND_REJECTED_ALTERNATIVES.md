> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)

---
id: ADR-067
status: frozen
cell: I1,I5->O1,O4/Pareto
discipline: Meta/Design-Tradeoff
axis: Rejected-Alternatives-Register
---

# ADR-067: Syntax Pareto Knees and Permanent Rejected-Alternatives Register

- **Status**: `Accepted (Historical Gen 6 design-tradeoff register; current 21-keyword normative grammar locked in Clean Spec v1.0)`
- **Date**: 2026-11-26
- **Scope**: All surface-syntax reduction proposals targeting the core grammar
- **Motivation**: Language specifications record *what was adopted* but not *what was rejected and why*. Without a permanent rejected-alternatives register, previously falsified minimalism proposals repeatedly resurface. This ADR locks ten Pareto tradeoff knees (`P-1`–`P-10`) and five rejected or risk-tracked syntax alternatives as mandatory entry gates for future syntax proposals.

## 1. Ten Orthogonal Pareto Knees (`P-1`–`P-10`)

| Knee | Tension (A vs. B) | Over-Compression Failure Mode | Locked Pareto Knee |
| :---: | :--- | :--- | :--- |
| **`P-1`** | Vocabulary Size vs. Semantic Overloading Entropy | Overloading `when` across branching, early exit, preconditions, and pattern guards, or overloading `port` across impure effects and pure type bounds (complecting orthogonal domains) | **One word, one meaning**: prefer 2–3 unambiguous keywords over overloading a single keyword across orthogonal semantic domains. |
| **`P-2`** | Write Conciseness vs. Review Self-Sufficiency | Fully implicit widths and four-way overloaded `=` save keystrokes while forcing human reviewers to simulate symbol tables during code review | **Explicit boundaries, zero internal noise**: keep `port`, export signatures, and state transitions immediately visible while keeping private inference noise-free. |
| **`P-3`** | Formal Minimality vs. Human Reading Fluency | Removing `never` forces De Morgan negation; replacing `true`/`false` with `True`/`False` collides visually with user constructors; omitting a dedicated guard keyword creates dangling-clause ambiguity | **Zero mental inversion**: preserve `true`, `false`, `never`, and dedicated flat guard syntax. |
| **`P-4`** | Local Self-Sufficiency vs. Refactoring Diff Blast Radius | Removing module aliases causes deep call paths and multi-hundred-line diffs when moving a file | **Explicit path aliases with zero wildcard imports (`*`)**: zero namespace pollution with $O(1)$ refactor diffs. |
| **`P-5`** | Mechanical LL(1) vs. Mathematical Naturalness | Prefix-only S-expressions are easy to parse but unnatural; C++ `<T>` with `{}` is ambiguous without backtracking | **Deterministic LL(1) + Pratt precedence + non-backtracking `<T>`** with zero lookahead ambiguity. |
| **`P-6`** | Punctuation Minimality vs. Error-Recovery Blast Radius | Indentation-sensitive blocks lose synchronization across an entire file mid-edit in LSP | **Single `{ ... }` block delimiters** with rigid synchronization anchors bounding error recovery to a single block. |
| **`P-7`** | Visual Column Alignment vs. $O(1)$ Git Diffs | Column alignment and banned trailing commas turn single-field renames into 20-line diffs | **Zero column alignment and strictly idempotent canonical formatting** keeping single-item edits to 1-line diffs. |
| **`P-8`** | Conceptual Unification vs. Pure/Stateful Mental Layering | Making pure data records visually indistinguishable from stateful transitions forces full-block reading to detect side effects | **Explicit separation** between pure value bindings/records and stateful or effectful boundaries. |
| **`P-9`** | Specification Expressiveness vs. Compile Predictability | Full dependent types invite solver timeouts and proof burden in everyday business logic | **Two-phase decoupling**: decidable Rank-1 structural inference (zero SMT) + bounded linear/Octagon/interval verification + explicit `QF_NIA` boundary (`decide` holes). |
| **`P-10`** | Grammar Freeze vs. Ten-Year Evolvability | Freezing indefinitely accumulates legacy debt; breaking upgrades fracture ecosystems | **Edition gates + lossless CST migration tooling** backed by IR semantic equivalence checks. |

## 2. Rejected-Alternatives Register (Entry Gate for Re-Proposals)

### 2.1 Rejected A: 9-Global-Keyword Hyper-Minimalism (Four Over-Compressions)

A 9-global-keyword variant was evaluated and rejected because four cuts degraded reading clarity solely to reduce keyword count (later converged through [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md), and frozen at 21 keywords in [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md)):

| Over-Compressed Item | Rejected Approach | Restored Decision | Governing Knee |
| :--- | :--- | :--- | :--- |
| Boolean literals | Remove `true`/`false` in favor of `True`/`False` | **Keep `true` / `false`** | `P-3`: avoids Shift friction and visual collision with domain sum constructors |
| Prohibition contracts | Remove `never`, forcing `always !(shipped && !paid)` | **Keep `never`** | `P-3`: avoids forced De Morgan inversion |
| Flat guard / check | Reuse `when ... else` as a flat guard | **Keep `check` distinct from `when`** | `P-1`: prevents visual and semantic overloading |
| Pure capability bounds | Overload `port` for pure type constraints | **Restrict `port` strictly to external effect boundaries** | `P-1`: keeps pure algebra separate from impure effects |

**Re-proposal Precondition**: Any future proposal to reduce the global keyword count MUST present empirical total description length $\Delta L_{\text{total}} = \Delta L(G) + \Delta\sum_p L(p\mid G)$ and address every knee `P-1`–`P-10`; arguments based solely on shrinking $L(G)$ are rejected.

### 2.2 Rejected B: Dual-Mode `:` Indentation Blocks

- **Claimed Benefit**: Fewer braces via significant indentation.
- **Rejection Rationale**: Coexisting with `{ ... }` violates `P-1` (dual block semantics), makes mixed single-line `:` vs. multi-line indentation undecidable, breaks `P-6` LSP error-recovery isolation mid-edit, and increases total description length ($\Delta L_{\text{total}} > 0$).
- **Replacement**: Exclusive `{ ... }` block delimiters.

### 2.3 Rejected C: Trailing Closures (`foo(a) { ... }`)

- **Claimed Benefit**: Concise DSL aesthetics.
- **Rejection Rationale**: Collides with the orthogonality of `()` (calls/construction) vs. `{}` (blocks), introducing 1-token lookahead ambiguity (`P-5`) and implicit last-argument closure semantics (`P-8`).
- **Replacement**: Pass closures explicitly as arguments.

### 2.4 Rejected D: Unconstrained Ad-Hoc Bitwidths Without Representation Synthesis

- **Claimed Benefit**: Manual control over bitwidths at every local binding.
- **Rejection Rationale**: Historical rationale noted that unconstrained manual bitwidth clutter raises `P-2` review friction when internal representations can be synthesized from proven value intervals (`FE-05`), while Clean Spec v1.0 subsequently standardized explicit fixed-width types (`I8..I128`, `U8..U128`) at ABI/wire boundaries alongside `repr_synth` narrowing and permanent prohibition of `usize`/`isize` (`spec/02` §4.1).

### 2.5 Retained With Documented Risk: `if` -> `when` Pretraining Prior Tax

- **Observation**: `if` and `when` both encode as 1 BPE token, yielding zero token savings while incurring a pretraining distribution shift for LLM authoring.
- **Retention Rationale**: `when` unifies conditional branching and pattern guards under a single LL(1) keyword without introducing synonymous `if`/`when` duplication (`P-1`). The shift is absorbed via LL(1) grammar guidance and `--llm-compact` diagnostics.

## 3. Consequences

1. Any proposed change to the frozen 21-word surface grammar MUST check against this five-item register and amend this ADR before altering normative specifications.
2. Newly rejected alternatives are appended starting at §2.6 while preserving historical entries in [`ADR_LINEAGE_MASTER.md`](ADR_LINEAGE_MASTER.md).
3. Retired diagnostic codes from pre-v1.0 compatibility layers MUST NOT be reused in the active 21-keyword frontend.

## MECE & Normative Cross-References

- **Ten-Domain Industrial Closure**: [`RFC-004: Ten-Domain Industrial Closure`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **Dual-Axis MECE Constitution**: [`RFC-005: Dual-Axis MECE Concept Boundary Constitution`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Normative Core Specifications**: [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [`spec/README.md`](../../spec/README.md)
