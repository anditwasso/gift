> **Language**: **English** | [简体中文](../../../docs/i18n/zh-CN/.agents/skills/gift-formal-proofs/SKILL.md)

---
name: gift-formal-proofs
description: Author, refactor, compress, or audit mechanized Lean 4 proofs in the Gift repository using GRH-grade proof engineering (statement immutability, flatten-simplify-refold, zero-cheat axiom discipline, and zero-contention multi-track verification).
---

# gift-formal-proofs

## 1. Authoritative Entry Points & Scope
1. Read [Lean project](../../../proofs/lean4/README.md), [theorem index](../../../proofs/THEOREM_INDEX.md), [verification & 16-cell proof matrix](../../../docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md), [module entry](../../../proofs/lean4/Gift.lean), and [axiom audit](../../../proofs/lean4/Audit/AxiomCheck.lean).
2. Keep proof-tier claims strictly honest: distinguish **L1 Abstract Model** and **L2 Wire/IR Refinement** (`Gift/Refinement/*`) from **L3 Mechanical Rust Extraction** (open research item).

## 2. Constitutional Zero-Cheat Floor (Non-Negotiable)
- **Zero `sorry`, zero `admit`, zero `unsafe`, zero `partial`, zero `native_decide`**, and **zero custom `axiom`**.
- `#print axioms` and `lake exe axiom-check` MUST remain strictly within `[propext, Classical.choice, Quot.sound]`.
- Keep `autoImplicit = false`, `relaxedAutoImplicit = false`, and `warningAsError = true`.
- **Never raise `maxHeartbeats`** to mask an inefficient proof; simplify or factor the proof instead.
- Always run kernel verification with `LEAN_ABORT_ON_PANIC=1`.
- **Zero Formatting-Cramping / Readable `<=100`-char Multi-Line Standard (Hard Rule)**: NEVER collapse multi-branch `cases`/`match` arms or Rust structs/`if-else` blocks onto single lines to game line counts. All Rust code MUST pass `cargo fmt --all -- --check`, and all Lean 4 proofs MUST use readable `<=100`-char indented multi-line formatting (aligning with the 300k-line readable GRH standard, not the 76k minified compact export).

## 3. GRH-Style Proof Optimization & Compression Principles
Derived from modern large-scale Lean 4 proof compression (`lsernau/grh-lean` 99.56% reduction & `alpoge-rh-replay` optimization discipline):
1. **Statement Immutability**: Never weaken, rename, or delete any public `theorem` or `lemma` signature when compressing or refactoring. Every public statement must remain definitionally identical to its frozen specification.
2. **Profile → Flatten → Simplify → Refold** (strictly within the `<=100`-char multi-line readability rule—compress via stronger tactics and shared lemmas, never by minifying multi-branch `cases`/`match` onto crammed single lines):
   - Prioritize the largest / slowest `.lean` modules first.
   - Flatten verbose multi-line `have` / `rw` / `cases` chains into concise `simp`, `simpa`, `omega`, `decide`, `rfl`, `grind`, and `<;>` tactic combinators.
   - Collapse repetitive `cases` / `split` branches sharing identical closers via `all_goals` or `<;>`.
   - Refold repeated sub-arguments into local `private` or shared helper lemmas.
3. **Dead Private Lemma & Redundant Import Pruning**: Remove unused `private` helpers and narrow `import` lists to the minimal dependency set required by each module.
4. **Watch Kernel Proof-Term Size & Memory**: Favor compact tactic terms (`rfl`, `omega`, `simp only [...]`) over uncontrolled `simp [*]` explosions that shrink source text while bloating elaborated proof terms.
5. **Preserve Registry & Axiom Alignment**: Keep public theorem counts consistent with `spec/machine/proof_registry_v1.json` (never drop registered public theorems; if new modules or theorems are added, update `Gift.lean`, `Audit/AxiomCheck.lean`, `spec/machine/proof_registry_v1.json`, and run `python3 scripts/extract_constitution_and_standards.py --write`).

## 4. Zero-Contention Parallel Refactoring Protocol (Low-Core Hosts)
When running N concurrent refactoring tracks (e.g., 10-way parallel waves) on low-core containers:
- **Subagents edit strictly disjoint `.lean` files ONLY** and **do NOT invoke `lake build` concurrently** (avoiding CPU thrashing and `.lake` lock contention).
- **Single Coordinator Verification**: After all tracks complete, the coordinator runs ONE unified verification pass:
  ```bash
  LEAN_ABORT_ON_PANIC=1 lake build
  LEAN_ABORT_ON_PANIC=1 lake exe axiom-check
  python3 -B spec/machine/check_clean_spec.py
  python3 scripts/extract_constitution_and_standards.py --check
  ```
- Report static registry checks and live Lean kernel verification separately.

## 5. Engineering Documentation & Commenting Rules
- **Google "Why, not What" (Timeless & Architectural)**: Explain invariants, design rationale, and non-obvious edge cases rather than narrating syntax or self-evident code. Keep comments timeless—never embed historical wave logs, milestone numbers, or changelog prose in source comments or docstrings.
- **Rust (RFC 1574)**: Use `//!` for crate/module headers and `///` for public items; document fallible or panicking APIs with `# Errors` / `# Panics`; justify every `unsafe` block with `// SAFETY:`; and enforce zero-warning compliance via `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --quiet`.
- **Lean 4 (Mathlib Convention)**: Use `/-! ... -/` for module overviews and section headers, and `/-- ... -/` for public `def`, `structure`, `inductive`, `theorem`, and `lemma` declarations stating semantic meaning, hypotheses, and invariants; reserve inline `--` comments for non-obvious proof-state reasons.

Use [gift-compiler-tcb](../gift-compiler-tcb/SKILL.md) for Rust or runtime claims; follow [proofs/lean4/README.md](../../../proofs/lean4/README.md) for module layout and axiom conventions.
