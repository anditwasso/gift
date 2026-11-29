---
name: gift-formal-proofs
description: Author, refactor, and audit Lean 4.36.0 mechanized proofs under proofs/lean4/ with zero sorry/sorryAx/admit/native_decide/opaque/custom axioms, strict 7-domain acyclic DAG compliance, non-vacuous theorem rigor, Audit/AxiomCheck.lean and Audit/GoldenVectors.lean synchronization, honest alignment with TRUST_BOUNDARY.md, OPEN_GAPS.md, docs/DOMAIN_OWNERSHIP.toml, ADR-072/ADR-074, and full WS-01..WS-43 engineering compliance.
compatibility: Requires Python 3.10+ (stdlib only) and a Gift repository checkout containing proofs/lean4/. Do not invoke cargo, rustc, lean, or lake.
allowed-tools: Read Write Edit Glob Grep Bash(PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-formal-proofs/scripts/audit_lean_quality.py*)
---

# Gift Formal Proofs Skill (`gift-formal-proofs`)

Author and audit mechanized Lean 4.36.0 theorems under `proofs/lean4/Gift/` while preserving `0 sorry`, `0 sorryAx`, `0 admit`, `0 native_decide`, `0 custom axiom`, `0 opaque`, `0 unsafe`, a strict 7-domain acyclic DAG, honest boundaries aligned with `TRUST_BOUNDARY.md`, `OPEN_GAPS.md`, `docs/DOMAIN_OWNERSHIP.toml` (Thin 3-View 12-domain sovereignty), `ADR-072`/`ADR-074`, all **43 World Standards (`WS-01..WS-43`)**, and the finalized **10-Pillar World-Optimal Standard** (**1,434 substantive theorems** after `-35.6%` streamlining across **68 leaf modules**, `0 sorry`; [`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../docs/architecture/ARCHITECTURE_STANDARD.md) Sections 13–14 & `scripts/check_ssot.py` `28/28`, incl. `Check 14 / 20 / 23 / 27–28`).

## When to Use

- Adding or extending Lean 4.36.0 proof modules under `proofs/lean4/Gift/<Domain>/`.
- Auditing existing `.lean` files for `sorry`, `sorryAx`, `admit`, `native_decide`, `axiom` (including attributed), `partial` (including attributed), `opaque`, `unsafe`, `@[extern]`, `@[implemented_by]`, `#print axioms` pollution, trivial-theorem inflation, cross-domain import cycles, or `WS-39..WS-43` violations.
- Maintaining the audit harnesses `proofs/lean4/Audit/AxiomCheck.lean` and `proofs/lean4/Audit/GoldenVectors.lean`.
- Reviewing proof statements for vacuousness (contradictory hypotheses, tautological `rfl` wrappers) or overstated Rust-equivalence claims against `TRUST_BOUNDARY.md` and `OPEN_GAPS.md`.

## Do NOT Use When

- Writing `.gift` source modules or `tests/ui/fail/` fixtures — use `gift-author` instead.
- Editing Rust compiler crates, Wall 2 AST verifier code (`{syn, sha2}` pure SHA-256), or binary codecs (`GFC1 v2`, `GFTSPAN2`) — use `gift-compiler-tcb` instead.
- Lifting external polyglot repositories or triaging `LIFT-HOLE`/`INCIDENT` markers — use `gift-polyglot-migration` instead.
- Editing `docs/spec/`, `docs/adr/`, or synchronizing Thin 3-View SSOT projections (`docs/DOMAIN_OWNERSHIP.toml`) — use `gift-ssot-docs` instead.
- Running release preflight, SPDX/Actions SHA audits, or reproducible ZIP packaging — use `gift-release-audit` instead.

## Procedural Workflow

### Step 1: Select the Correct Domain & Template

1. Read `references/lean-domain-dag.md`, `docs/DOMAIN_OWNERSHIP.toml`, `TRUST_BOUNDARY.md`, and `OPEN_GAPS.md` to place the module in the right Lean domain (`Core`, `Frontend`, `Semantics`, `Distributed`, `Security`, `Wall2`, or `Integration`) without introducing any cycle.
2. Start new proof modules from `assets/TheoremModule.lean.tmpl`.
3. Register the new module in its domain barrel (`proofs/lean4/Gift/<Domain>.lean`) so `proofs/lean4/Gift.lean`, `proofs/lean4/Audit/AxiomCheck.lean`, and `proofs/lean4/Audit/GoldenVectors.lean` remain synchronized.

### Step 2: Author Non-Vacuous, Honestly Scoped & `WS-01..WS-43` Compliant Proofs

1. **Zero Escape Hatches**: Never introduce `sorry`, `sorryAx`, `admit`, `native_decide`, `axiom` (plain or attributed), `partial` (plain or attributed), `opaque`, `unsafe`, `@[extern]`, or `@[implemented_by]`. Only the 3 standard Lean 4 kernel axioms (`propext`, `Classical.choice`, `Quot.sound`) are permitted.
2. **De-Vacuousness Review (`WS-43`)**:
   - Every main theorem must have a reachable witness (or explicit constructive example) showing its hypotheses are satisfiable — never prove `False -> P`, degenerate empty-model claims, or unexecuted placeholder proofs.
   - Avoid padding module theorem counts with `<= 3`-line trivial `rfl`/`simp` aliases; keep helper lemmas subordinate to substantive preservation, progress, bisimulation, or security theorems.
3. **Honest Boundary & Current-Spec Alignment**:
   - State explicitly in the module header docstring whether the file formalizes **abstract metatheory**, a **mechanized pass model**, or **certified compilation** (aligned with `TRUST_BOUNDARY.md` and `OPEN_GAPS.md`, without claiming end-to-end Rust binary extraction unless proven).
   - Keep formalized models aligned with live architectural locks: `ADR-072`/`ADR-074` (P-1 `22 keywords`, `TRAP-1..7`), Wall 2 `{syn, sha2}` pure SHA-256, `GFC1 v2` 22 proof opcodes, `GFTSPAN2`, target-derived stack bound (`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`, no hardcoded global stack ceiling or arbitrary LOC caps), and sole diagnostic registry `docs/spec/ref/diagnostics.json`.
4. **Audit Harnesses (`Audit/AxiomCheck.lean` & `Audit/GoldenVectors.lean`)**:
   - Keep `#print axioms` confined to `proofs/lean4/Audit/AxiomCheck.lean` (never pollute library modules under `proofs/lean4/Gift/`).
   - Keep cross-checking golden vectors in `proofs/lean4/Audit/GoldenVectors.lean` aligned whenever executable Lean models (e.g., `GFC1 v2` / `GFTSPAN2` codecs, bitwidth/numerics, or Wall 2 checks) evolve.
5. **World-Standard Engineering Hard Lines (`WS-39..WS-43`, part of `WS-01..WS-43`)**:
   - **`WS-39` (Naming Hygiene Ratchet)**: Never introduce `v27_`, `v28_`, `p1_`, `gate\d+`, `omega`, or legacy/versioned prefixes in new Lean module filenames, theorem names, or golden vector identifiers.
   - **`WS-40` (Tiered Testing SLA)**: Keep static proof/DAG checks (`audit_lean_quality.py` and `just check`) sub-second; keep heavy host `lake build && lake exe axiom-check` and `rustc`/fuzzer bridge suites (`#[ignore = "slow: ..."]`) in dedicated host/CI tiers (`just verify`).
   - **`WS-41` (Workspace MSRV & Zero Warnings)**: Any Rust-side golden vector bridge (`tests/conformance/lean_rust_golden_vectors.json` consumers) modeled alongside `Audit/GoldenVectors.lean` must use the workspace MSRV from root `Cargo.toml`, with the exact toolchain kept in sync by Check 35, and compile with zero warnings (`-D warnings`).
   - **`WS-42` (Container & CI Low-Resource Build Budget)**: In offline agent sandboxes never invoke `lean`, `lake`, `cargo`, or `rustc`, and always prefix Python checks with `PYTHONDONTWRITEBYTECODE=1`. On constrained host/CI runners, isolate `CARGO_TARGET_DIR`, keep `debug = 0` and `CARGO_INCREMENTAL=0`, run full verification via `just verify` (`CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1`), and run `bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version` in the dedicated Lean CI job.
   - **`WS-43` (Zero Junk Tests, Zero Performative Gates & Zero Placeholder Proofs)**: Reject empty assertions, rubber-stamp gates, and vacuous/placeholder proofs; every theorem and golden vector must verify a concrete, falsifiable semantic property.

### Step 3: Run Static Proof Quality & DAG Audit (Mandatory)

Run the pure-Python proof auditor after every edit under `proofs/lean4/`:

```bash
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-formal-proofs/scripts/audit_lean_quality.py
```

- Confirm `status == "PASS"` (`0` forbidden constructs, `0` `#print axioms` leaks, `0` module/domain DAG cycles).
- Confirm `theorem_metrics.total_theorems_and_lemmas` matches the live SSOT projection baseline (**1,434 substantive theorems** after `-35.6%` streamlining, **68 leaf modules**, `0 sorry`) and inspect `top_trivial_hotspots` to ensure new modules maintain substantive proof depth.
- Fix any violation and re-run until clean.

## Gotchas

- **Barrel Import Drop**: Removing a module from `Gift/<Domain>.lean` silently excludes it from `Audit/AxiomCheck.lean` (guarded by `minCheckedDeclarations := 1700` total declarations covering `1,434` substantive theorems + definitions across `68` leaf modules). Always keep barrel files synchronized.
- **Golden Vector Drift**: Updating executable definitions in `Gift/` without updating `proofs/lean4/Audit/GoldenVectors.lean` causes cross-model regression drift; always inspect `Audit/GoldenVectors.lean` alongside `Audit/AxiomCheck.lean`.
- **Attributed Escape Hatches**: Attributes like `@[simp] axiom` or `@[inline] partial def` still violate kernel hygiene and are caught by `audit_lean_quality.py`.
- **Comments vs. Code**: Never leave commented-out `sorry` or `#print axioms` stubs that confuse reviewers; delete dead drafts cleanly.
- **Naming Hygiene & Anti-Placeholder (`WS-39` / `WS-43`)**: Never prefix new modules or theorems with `v27_`/`v28_`/`p1_`/`gate\d+`/`omega`, and never pad theorem counts with vacuous or placeholder lemmas.
- **Cross-Domain Direction**: `Core` is the foundational sink; `Frontend`, `Semantics`, `Distributed`, `Security`, and `Wall2` may import `Core` (and lower layers only acyclically); `Integration` sits at the top and is never imported by any other domain.
- **No Lean/Lake Execution (`WS-42`)**: Never run `lean`, `lake`, `cargo`, or `rustc` from this skill; rely on `audit_lean_quality.py` (with `PYTHONDONTWRITEBYTECODE=1`) and static review. Host/CI verification uses `just check` and `just verify`.
