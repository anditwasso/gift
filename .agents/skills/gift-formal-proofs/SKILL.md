---
name: gift-formal-proofs
description: Author, refactor, and audit Lean 4.36.0 mechanized proofs under proofs/lean4/ with zero sorry/sorryAx/admit/native_decide/opaque/custom axioms, strict 7-domain acyclic DAG compliance, non-vacuous theorem rigor, Audit/AxiomCheck.lean and Audit/GoldenVectors.lean synchronization, and honest alignment with Rust compiler semantics.
compatibility: Requires Python 3.10+ (stdlib only) and a Gift repository checkout containing proofs/lean4/. Do not invoke cargo, rustc, lean, or lake.
allowed-tools: Read Write Edit Glob Grep Bash(PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-formal-proofs/scripts/audit_lean_quality.py*)
---

# Gift Formal Proofs Skill (`gift-formal-proofs`)

Author and audit mechanized Lean 4.36.0 theorems under `proofs/lean4/Gift/` while preserving `0 sorry`, `0 sorryAx`, `0 admit`, `0 native_decide`, `0 custom axiom`, `0 opaque`, `0 unsafe`, a strict 7-domain acyclic DAG, and honest claims aligned with the Rust compiler.

## When to Use

- Adding or extending Lean 4.36.0 proof modules under `proofs/lean4/Gift/<Domain>/`.
- Auditing existing `.lean` files for `sorry`, `sorryAx`, `admit`, `native_decide`, `axiom` (including attributed), `partial` (including attributed), `opaque`, `unsafe`, `@[extern]`, `@[implemented_by]`, `#print axioms` pollution, trivial-theorem inflation, or cross-domain import cycles.
- Maintaining the audit harnesses `proofs/lean4/Audit/AxiomCheck.lean` and `proofs/lean4/Audit/GoldenVectors.lean`.
- Reviewing proof statements for vacuousness (contradictory hypotheses, tautological `rfl` wrappers) or overstated Rust-equivalence claims.

## Do NOT Use When

- Writing `.gift` source modules or `tests/ui/fail/` fixtures — use `gift-author` instead.
- Editing Rust compiler crates, Wall 2 AST verifier code, or binary codecs — use `gift-compiler-tcb` instead.
- Lifting external polyglot repositories or triaging `LIFT-HOLE`/`INCIDENT` markers — use `gift-polyglot-migration` instead.
- Editing `docs/spec/`, `docs/adr/`, or synchronizing SSOT projections/bilingual docs — use `gift-ssot-docs` instead.
- Running release preflight, SPDX/Actions SHA audits, or reproducible ZIP packaging — use `gift-release-audit` instead.

## Procedural Workflow

### Step 1: Select the Correct Domain & Template

1. Read `references/lean-domain-dag.md` to place the module in the right domain (`Core`, `Frontend`, `Semantics`, `Distributed`, `Security`, `Wall2`, or `Integration`) without introducing any cycle.
2. Start new proof modules from `assets/TheoremModule.lean.tmpl`.
3. Register the new module in its domain barrel (`proofs/lean4/Gift/<Domain>.lean`) so `proofs/lean4/Gift.lean`, `proofs/lean4/Audit/AxiomCheck.lean`, and `proofs/lean4/Audit/GoldenVectors.lean` remain synchronized.

### Step 2: Author Non-Vacuous, Honestly Scoped Proofs

1. **Zero Escape Hatches**: Never introduce `sorry`, `sorryAx`, `admit`, `native_decide`, `axiom` (plain or attributed), `partial` (plain or attributed), `opaque`, `unsafe`, `@[extern]`, or `@[implemented_by]`. Only the 3 standard Lean 4 kernel axioms (`propext`, `Classical.choice`, `Quot.sound`) are permitted.
2. **De-Vacuousness Review**:
   - Every main theorem must have a reachable witness (or explicit constructive example) showing its hypotheses are satisfiable — never prove `False -> P` or degenerate empty-model claims.
   - Avoid padding module theorem counts with `<= 3`-line trivial `rfl`/`simp` aliases; keep helper lemmas subordinate to substantive preservation, progress, bisimulation, or security theorems.
3. **Honest Boundary Declaration**:
   - State explicitly in the module header docstring whether the file formalizes **abstract metatheory**, a **mechanized pass model**, or **certified compilation** (and note the exact Rust module it models without claiming end-to-end Rust binary extraction unless proven).
4. **Audit Harnesses (`Audit/AxiomCheck.lean` & `Audit/GoldenVectors.lean`)**:
   - Keep `#print axioms` confined to `proofs/lean4/Audit/AxiomCheck.lean` (never pollute library modules under `proofs/lean4/Gift/`).
   - Keep cross-checking golden vectors in `proofs/lean4/Audit/GoldenVectors.lean` aligned whenever executable Lean models (e.g., codecs, bitwidth/numerics, or Wall 2 checks) evolve.

### Step 3: Run Static Proof Quality & DAG Audit (Mandatory)

Run the pure-Python proof auditor after every edit under `proofs/lean4/`:

```bash
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-formal-proofs/scripts/audit_lean_quality.py
```

- Confirm `status == "PASS"` (`0` forbidden constructs, `0` `#print axioms` leaks, `0` module/domain DAG cycles).
- Confirm `theorem_metrics.total_theorems_and_lemmas` matches `scripts/gen_ssot_projections.py` (`1,824` baseline across the 7 domain leaf modules) and inspect `top_trivial_hotspots` to ensure new modules maintain substantive proof depth.
- Fix any violation and re-run until clean.

## Gotchas

- **Barrel Import Drop**: Removing a module from `Gift/<Domain>.lean` silently excludes it from `Audit/AxiomCheck.lean` (guarded by `minCheckedDeclarations := 1700`). Always keep barrel files synchronized.
- **Golden Vector Drift**: Updating executable definitions in `Gift/` without updating `proofs/lean4/Audit/GoldenVectors.lean` causes cross-model regression drift; always inspect `Audit/GoldenVectors.lean` alongside `Audit/AxiomCheck.lean`.
- **Attributed Escape Hatches**: Attributes like `@[simp] axiom` or `@[inline] partial def` still violate kernel hygiene and are caught by `audit_lean_quality.py`.
- **Comments vs. Code**: Never leave commented-out `sorry` or `#print axioms` stubs that confuse reviewers; delete dead drafts cleanly.
- **Cross-Domain Direction**: `Core` is the foundational sink; `Frontend`, `Semantics`, `Distributed`, `Security`, and `Wall2` may import `Core` (and lower layers only acyclically); `Integration` sits at the top and is never imported by any other domain.
- **No Lean/Lake Execution**: Never run `lean`, `lake`, `cargo`, or `rustc` from this skill; rely on `audit_lean_quality.py` and static review.
