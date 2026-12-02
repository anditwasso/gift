> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md)

---
id: ADR-056
status: frozen
cell: I1->O1,O4/Safety+Pareto
discipline: PL/Grammar-CST
axis: Orthogonal-Syntax
---

# ADR-056: `FE-01` Parenthesized Entity Construction vs. `{ ... }` Block Orthogonality

- **Status**: Accepted & Locked
- **Refined Spec**: [SPEC-M2](../archive/README.md#v01-corpus-disposition) · Machine-checked theorems in `proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`

## Context & Core Conflict

In C-family languages and Rust, `{ ... }` is overloaded for both code blocks and named struct literals (`UpperIdent { field: val }`), creating classic LL(1)/LR shift-reduce conflicts in control-flow conditions (such as `when x { ... }`). Languages then have to mandate parentheses around conditions (`if (cond)`) or rely on fragile parser backtracking heuristics.

## Decision

1. **Parenthesized Named Entity / Record Construction**: Named entity/record construction (e.g., `Vault(buyer: 100, seller: 0)`) and sum-variant construction (`Transfer(amount: 10)`) use `( ... )`.
2. **Exclusive `{ ... }` Code-Block Semantics**: Following `when`, `else`, `match`, `port`, `bind`, `UpperIdent`, or `LowerIdent(...)`, `{ ... }` is unconditionally parsed as a code block (record updates in expression position use explicit `..base` leading syntax `{ ..base, f: v }`).
3. **Direct CST-to-AST Lowering**: Replace multi-pass string splicing with single-pass lossless CST lowering (`unified_cst.rs` and `unified_direct_lower.rs`) directly into the `Program` AST.

## Rejected Alternatives & Minimal Counterexamples

- **Rejected Alternative A (Reusing `UpperIdent { ... }` construction)**: Minimal counterexample `when Flag { buyer: 1 }` — an LL(1) parser seeing `UpperIdent` followed by `{` cannot distinguish a constructed condition value from the `when` body with `k = 1` lookahead unless it degrades to LL(k) or mandates `when (Flag { buyer: 1 }) { ... }`.
- **Rejected Alternative B (Introducing a `new Vault(...)` prefix keyword)**: Expands the frozen global keyword budget without resolving the underlying grammar orthogonality.

## Pareto Rationale & Honest Boundary

Achieves strict zero-conflict LL(1) parsing (`ll1ConflictCount = 0`), zero new keywords, and parenthesis-free control-flow conditions. Honest trade-off: code migrated from Rust brace-literal syntax follows `MachineApplicable` diagnostics to rewrite `Vault { ... }` as `Vault(...)` (or uses the Clean Spec v1.0 `ExprNoStruct` rule where applicable).

## Knowledge Graph Edges

- `[refines]` -> [SPEC-M2](../archive/README.md#v01-corpus-disposition)
- `[proves]` -> `proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`

## MECE & Normative Cross-References

- **Normative Grammar & Parser**: [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/machine/grammar_21word.ebnf`](../../spec/machine/grammar_21word.ebnf)
- **MECE Boundary Constitution**: [`RFC-005` §2 (Surface Syntax, 21-Word Keyword Partition & Namespace Disjointness)](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
