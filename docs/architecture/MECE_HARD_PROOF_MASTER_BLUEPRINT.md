# Proof-Grade 6-Stratum Minimal Orthogonal MECE Architecture Blueprint

- **Status**: Mechanically verified by [`scripts/check_mece_blueprint.py`](../../scripts/check_mece_blueprint.py) and [`scripts/check_star11_dag.py`](../../scripts/check_star11_dag.py).
- **Constitutional Principle**: Architectural partitioning is derived strictly from trust boundaries, artifact kinds, and acyclic dependency strata — **never** from parallel worker counts or arbitrary line-count caps.

## 1. Formal Quotient Proof ($\mathcal{U} = \bigsqcup_{i=1}^{6} S_i$)

Let $\mathcal{U}$ be the finite set of all tracked repository files (`872` files). We define six order-independent, whole-crate prefix predicates $P_1, \dots, P_6$ partitioning $\mathcal{U}$ into six minimal orthogonal strata:

| Stratum | Files | Whole-Crate / Path Basis | Architectural & Trust Role |
| :--- | ---: | :--- | :--- |
| **`S1`** | `119` | `crates/gift-syntax/`, `crates/gift-typeck/`, `crates/gift-ir/` | Language frontend, type system, layout synthesis, and canonical UPQ-SSA IR |
| **`S2`** | `189` | `crates/gift-verify/`, `crates/gift-tcb-core/`, `tcb/`, `bin/gift-verifier/`, `proofs/lean4/`, `tests/` | Formal verification (Wall 1 SMT portfolio), air-gapped Wall-2 TCB (`0` external deps, `#![no_std]`, `#![forbid(unsafe_code)]`), and Lean 4 metatheory |
| **`S3`** | `188` | `crates/gift-mem/`, `crates/gift-effect/`, `crates/gift-codegen/`, `crates/gift-runtime/`, `crates/gift-ops-core/`, `bin/gift-ops/` | Ownership/effect analysis, multi-target codegen (`x86_64`, `aarch64`, `riscv64`, `wasm32`, `cranelift`, `rust0`, `spirv`), VM/C-ABI runtime, and ops CLI |
| **`S4`** | `82` | `std/`, `examples/` | Gift-authored standard library (`58` modules) and executable showcase corpus (`7` `v1_showcase` + `10` `product_showcase` + `1` `langsec_http1_framer`) |
| **`S5`** | `54` | `bin/giftc/`, `crates/gift-lsp/`, `crates/gift-wasm-client/`, `playground/`, `editors/`, `compiler/` | Interactive developer tooling (CLI/LSP/DAP/Wasm32 Playground), editor integrations, and self-hosted Gift bootstrap compiler |
| **`S6`** | `240` | Root files, `docs/`, `spec/`, `scripts/`, `rfcs/`, `benchmarks/`, `contracts/`, `LICENSES/`, `.github/`, `.agents/`, `.cargo/`, `.devcontainer/`, `proofs/{README,THEOREM_INDEX}.md` | SSOT specifications, diagnostic/wire registries, architecture diagrams (`G01`–`G30`), Diataxis docs, and CI verification gates |

### Proof Obligations (Mechanically Discharged)
1. **Pairwise Disjointness ($\forall i \neq j,\ S_i \cap S_j = \emptyset$)**: Every predicate $P_i$ is evaluated independently without short-circuiting; `scripts/check_mece_blueprint.py` asserts $|\{i \mid P_i(f)\}| = 1$ for every $f \in \mathcal{U}$ (`0` overlaps).
2. **Collective Exhaustiveness ($\bigcup_{i=1}^{6} S_i = \mathcal{U}$)**: `scripts/check_mece_blueprint.py` asserts `0` unowned files (`872 / 872` covered).
3. **Whole-Crate Atomicity**: Zero intra-crate file carving — every Cargo package belongs wholly to a single stratum (`S1`, `S2`, `S3`, or `S5`).
4. **Minimality (Irreducibility)**: Merging any two strata collapses an irreducible architectural boundary:
   - `S1` vs `S2`: separates untrusted syntax/IR construction from formal verification and the air-gapped Wall-2 TCB.
   - `S2` vs `S3`: separates proof generation/checking from lowering, codegen, and execution runtime.
   - `S3` vs `S4`: separates Rust compiler/runtime implementation from Gift-authored libraries and verification programs.
   - `S4` vs `S5`: separates passive Gift corpora from interactive developer tooling and the self-hosting bootstrap compiler.
   - `S5` vs `S6`: separates executable tooling from passive SSOT specifications, diagrams, and CI governance.
5. **Acyclic Stratum DAG**: `S1 -> {S2, S3} -> S5 -> S4`, governed orthogonally by `S6`, with Wall-2 TCB isolation (`0` Wall-1 $\to$ Wall-2 edges, `0` external deps) co-verified by `scripts/check_star11_dag.py` and `scripts/check_tcb_sloc.py` (with zero arbitrary SLOC caps).

## 2. Locked Corpus Counts

| Corpus | Path | Locked Count |
| :--- | :--- | ---: |
| Standard Library | `std/**/*.gift` | `58` |
| Core Showcase Apps | `examples/v1_showcase/*.gift` | `7` |
| Product Business Domains | `examples/product_showcase/*.gift` | `10` |
| LangSec Target | `examples/langsec_http1_framer/*.gift` | `1` |
| Self-Hosting Compiler | `compiler/**/*.gift` | `10` |
| Lean 4 Metatheory | `proofs/lean4/**/*.lean` | `96` |
| Architecture Diagrams | `docs/diagrams/mmd/*.mmd` | `30` |
