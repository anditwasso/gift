> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md)

---
id: ADR-057
status: frozen
cell: I1,I4->O1,O4/Safety+Pareto
discipline: PL/Lexing-Parsing
axis: Physical-Determinism
---

# ADR-057: `FE-02` Semicolon-Free Deterministic Three-Law Continuation & Anti-Mixing Rule

- **Status**: Accepted & Locked
- **Refined Spec**: [SPEC-M1](../archive/README.md#v01-corpus-disposition) · Machine-checked theorems in `proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`

## Context & Core Conflict

Multi-line expressions in semicolon-free languages routinely fall into two historical traps: Go-style line-ending automatic semicolon insertion (which silently terminates pipelines before a line-leading `|>`), or Python-style backslash `\` continuation (where an invisible trailing space breaks compilation).

## Decision

Lock exactly **three deterministic continuation laws** in the lexer (`unified_lexer.rs`):
1. **Delimiter Suppression Law**: Newlines inside `(...)` and `[...]` never emit statement terminators or indentation events.
2. **Operator Continuation Law**: Trailing infix binary operators, `|>`, `=>`, `=`, `,`, or a next-line leading `|>` automatically continue the same logical statement.
3. **Deterministic Termination & Anti-Mixing Law**: All other newlines deterministically terminate the statement. Mixing single-line `:` expressions with indented multi-line blocks on the same control header is forbidden (historically `E-SYN-MIXED-BLOCK-MODE`; unified under `E-SYN-BLOCK-BRACE-ONLY` after [`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) and [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) locked `{ ... }` as the sole block delimiter). Explicit `;` is permanently prohibited.

## Rejected Alternatives & Minimal Counterexamples

- **Rejected Alternative A (Go-style implicit ASI)**: Minimal counterexample `orders\n  |> filter(_.active)` — Go's rule inserts a semicolon after the line-ending identifier `orders`, causing a syntax error on the leading `|>`.
- **Rejected Alternative B (Backslash `\` line continuation)**: An invisible trailing space breaks compilation, violating physical determinism ($I_1$).

## Pareto Rationale & Honest Boundary

Supports clean multi-line `|>` pipelines with zero semicolon noise, zero invisible-whitespace traps, and Lean 4 stream-unambiguity proofs. Honest boundary: outside parentheses, placing `+` or `*` at the start of a new line does not auto-continue (place binary arithmetic operators at line end or wrap in parentheses; pipeline `|>` and the canonical continuation token set permit line-leading continuation).

## Knowledge Graph Edges

- `[refines]` -> [SPEC-M1](../archive/README.md#v01-corpus-disposition)
- `[proves]` -> `proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`

## MECE & Normative Cross-References

- **Normative Lexer & ASI Mealy Machine**: [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/machine/grammar_21word.ebnf`](../../spec/machine/grammar_21word.ebnf)
- **MECE Boundary Constitution**: [`RFC-005` §2.2 (ASI & Pratt Closure)](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
