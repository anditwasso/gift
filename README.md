# Gift

**Deterministic, formally verified systems programming — built on a 21-word LL(1) intent language, a Full Anti-NIH Industrial Wheel compiler (Cranelift, Wasm32, E-Graph, Rust-0), and an air-gapped 0-dependency Wall 2 Trusted Computing Base.**

[![Version](https://img.shields.io/badge/version-v0.2.0-blue.svg)](./CHANGELOG.md)
[![Spec](https://img.shields.io/badge/spec-Star--11%20Clean%20Spec%20v1.0-informational.svg)](./spec/00_CONSTITUTION_AND_BOUNDARIES.md)
[![License](https://img.shields.io/badge/license-MPL--2.0%20%2F%20CC--BY--4.0-green.svg)](./REUSE.toml)
[![Unsafe](https://img.shields.io/badge/unsafe__code-forbid%20(27%2F27)-brightgreen.svg)](./TRUST_BOUNDARY.md)
[![Wall 2 TCB Deps](https://img.shields.io/badge/Wall%202%20TCB%20deps-0%20(air--gapped)-brightgreen.svg)](./docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md)
[![Lean 4](https://img.shields.io/badge/Lean%204.36.0-93%20modules%20%7C%201%2C790%20theorems%20%7C%200%20sorry%20%7C%200%20axioms-blueviolet.svg)](./proofs/lean4/)

Gift pairs a **21-word LL(1) surface language** with a **Wave 22 Full Anti-NIH Industrial Wheel Stack** enabled by default across its Tier-2 compiler and tooling crates—Bytecode Alliance **Cranelift** (`ISLE` + `regalloc2` host-arch `--target cranelift` by default for lean binary size; `--features cranelift-cross` enables `cranelift-aarch64` and `cranelift-riscv64`), Bytecode Alliance **Wasm32** (`wasm-encoder` + `wasmparser`, `163 B` verified on `02_fib_compute.gift`), UW PLSE **`egg`** E-Graph + **`blake3`**, **`lsp-types`/`serde_json`/`serde`/`toml`/`clap`/`miette`**, **Handcrafted Rust-0** ejection (`giftc eject`) with **21/21 effect-pruned Zone C industrial wheels**, and **4-language polyglot bindgen** (`rust`, `ts`, `python`, `wit`)—alongside a `--no-default-features` 0-dep Tier-1 bootstrap lane. Every compiled artifact and proof certificate is audited by an **air-gapped, strictly 0-dependency Wall 2 verifier** (`gift-tcb-core <= 2,000 SLOC` + 12 `#![no_std]` `tcb/gift-mk-*` microkernels + `302 KB` stripped / `132 KB` xz `gift-verifier`), backed by **93 Lean 4.36.0 proof modules** (`1,790` theorems: `1,745` public + `45` private, `0 sorry`, `0 axioms` — L1 Abstract Model).

---

## Star-11 Architecture & Wave 22 Anti-NIH Stack

Gift enforces a strict, mechanically checked acyclic DAG across **27 Rust 2024 crates** (`27/27` `#![forbid(unsafe_code)]`, `0` Layer-2 lateral edges). The untrusted **Wall 1** compiler and tooling crates use audited industrial wheels by default (with `--no-default-features` preserved for 0-dep bootstrap), while the independent **Wall 2 TCB** verification island remains strictly **0 external dependencies**, `#![no_std]`, `#![forbid(unsafe_code)]`, and completely air-gapped (`0` reachable paths from `giftc`).

```text
                       21-word .gift source (Clean Spec v1.0, LL(1), 0 conflicts)
                                                  │
                                                  ▼
                                        crates/gift-syntax
                                (lexer · CST · WillBreak fmt · lower)
                                                  │
                                                  ▼
                                          crates/gift-ir
         (128-bit UpqNode GPQ-SSA · 101 opcodes · 98 diagnostics · UW PLSE `egg` + `blake3`)
       [Unified PassManager: Cytron SSA -> SCCP/GVN/LICM -> SROA -> E-Graph -> LoopOpt ->
        Polyhedral/SLP -> Click GCM -> IPO Inliner -> JumpTable -> Liveness -> ReprSynth -> Structurizer]
                                                  │
             ┌────────────────────┬───────────────┴───────────────┬────────────────────┐
             ▼                    ▼                               ▼                    ▼
     crates/gift-typeck    crates/gift-mem                crates/gift-effect   crates/gift-verify
     (types & contracts)   (MVS-2A linear)                (capability rows)    (SolverPortfolio + GFC3)
             └────────────────────┴───────────────┬───────────────┴────────────────────┘
                                                  │
                       ┌──────────────────────────┴──────────────────────────┐
                       ▼                                                     ▼
     Tier 2A: Industrial Codegen (Default)                       Tier 2B: Ejectable & Polyglot Interop
       (crates/gift-codegen; --no-default-features = 0-dep)        (crates/gift-codegen)
     ┌───────────────────────────────────────────┐               ┌───────────────────────────────────────────┐
     │ • Cranelift (ISLE + regalloc2 + object):  │               │ • Handcrafted Rust-0 (2024) & 3-Zone      │
     │   --target cranelift (host-arch default;  │               │   Ejectable Workspace (`giftc eject`,     │
     │   --features cranelift-cross for a64/rv64)│               │   VerifiedRange, R01-R16 10,000 bps)      │
     │ • Wasm32 (`wasm-encoder` + `wasmparser`): │               │ • Zone C Ejected Runtime (21/21):         │
     │   163 B verified on `02_fib_compute.gift` │               │   effect-pruned Zone C industrial wheels  │
     │ • 0-dep Tier 1 bootstrap emitters:        │               │ • 4-Language Polyglot Bindgen             │
     │   elf64, pe64, aarch64-*, riscv64, spirv  │               │   (`rust` | `ts` | `python` | `wit`)      │
     └─────────────────────┬─────────────────────┘               └───────────────────────────────────────────┘
                           │ (untrusted artifact + GFC3-v1 certificate)
  ═════════════════════════╪═══════════════════ WALL 1 / WALL 2 BOUNDARY ════════════════════════════
                           ▼
     Tier 0: Air-Gapped Wall 2 TCB (bin/gift-verifier: 302 KB stripped / 132 KB xz, 0 external deps)
     ┌─────────────────────────────────────────────────────────────────────────────────────────┐
     │ Gate 1 (Core):     crates/gift-tcb-core (1,695 / 2,000 SLOC, #![no_std], 0 ext deps)    │
     │ Gate 2 (Src/Mem):  tcb/gift-mk-src-za · tcb/gift-mk-memir                               │
     │ Gate 3 (Mach/Sec): tcb/gift-mk-mach-{rv64,a64,x86,wasm} · gift-mk-mpk-x86 · crypto-ct   │
     │ Gate 4 (Domain):   tcb/gift-mk-epoch-lens · gpu-spirv · mmio-svd · rtic-srp             │
     │ Verdict Mux:       tcb/gift-verdict-mux (158 / 220 SLOC, #![no_std], fail-closed)       │
     └─────────────────────────────────────────────────────────────────────────────────────────┘
```

### Wave 22 Full Anti-NIH Industrial Wheel Stack (Enabled by Default)

Full architectural rationale, feature flags, and threat model are specified in [`docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](./docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md):

| Layer | Crates / Surface | Industrial Wheels Enabled by Default |
| :--- | :--- | :--- |
| **Native Multi-Arch Backend** | `crates/gift-codegen` (`cranelift-backend`; opt-in `cranelift-cross`) | Bytecode Alliance `cranelift-codegen`, `cranelift-frontend`, `cranelift-module`, `cranelift-object`, `target-lexicon`, `object` (`ISLE` + `regalloc2`; host-arch `--target cranelift` by default, `--features cranelift-cross` for `cranelift-aarch64` / `cranelift-riscv64`) |
| **Wasm32 Lane** | `crates/gift-codegen` (`wasm-wheels`) | Bytecode Alliance `wasm-encoder` + `wasmparser` (`163 B` verified on `02_fib_compute.gift`) |
| **Middle-End & Crypto** | `crates/gift-ir` (`industrial-wheels`) | UW PLSE `egg` E-Graph equality saturation + `blake3` |
| **LSP / Ops / CLI** | `gift-lsp`, `gift-ops-core`, `bin/giftc` | `lsp-types` + `serde_json` + `serde` + `toml` + `clap` + `miette` |
| **Zone C Ejected Runtime** | `giftc eject` (`sota_wheels_synth.rs`) | **21/21** effect-pruned Zone C industrial wheels (Zone A/B `core_domain` remains 0-dep) |
| **Wall 2 TCB (Air-Gapped)** | `gift-tcb-core` + 12 `tcb/gift-mk-*` + `gift-verdict-mux` + `gift-verifier` (`302 KB` stripped / `132 KB` xz) | Strictly **`0` external dependencies**, `#![no_std]`, `#![forbid(unsafe_code)]`, air-gapped |

### Honest Proof-Tier Boundaries (`L1` / `L2` / `L3`)

- **L1 — Abstract Model Proof (Established)**: 93 Lean 4.36.0 modules (**`1,790` theorems**: `1,745` public + `45` private, `0 sorry`, `0 axioms`) formalize core IR semantics and type/effect laws. Does **not** prove faithfulness of the Rust compiler, `egg`, Cranelift, or LLVM implementations.
- **L2 — Exported VC / Per-Build Verification (Established & Enforced)**: Per-artifact `GFC3` certificates, `VerifiedRange` `i128` proofs, `R01–R16` (`10,000 bps`) Rust-0 audits, `wasmparser` validation, and independent air-gapped Tier 0 Wall 2 micro-kernel checks (`302 KB` stripped / `132 KB` xz `gift-verifier`). Does **not** prove full semantic equivalence of arbitrary machine-code sequences.
- **L3 — Certified Refinement / Translation Validation (Not Yet Achieved)**: Machine-checked end-to-end semantic preservation from GPQ-SSA through `ISLE`/`regalloc2` or LLVM to machine code remains open; mitigated via Wall 2 checking and multi-lane `--verify-diff` differential verification.

---

## Gift at a Glance

Real, verbatim 21-word `.gift` source from [`examples/v1_showcase/01_payment_ledger.gift`](./examples/v1_showcase/01_payment_ledger.gift) — wire-tagged records (`#1`, `#2`, `#3`) paired with inline `always` / `never` / `keep` verification contracts:

```gift
//! Gift Core v1.0 Showcase 01 — Zone A Double-Entry Payment Ledger
//! Demonstrates wire-tagged records and inline always/keep/never verification contracts.

/// Wire-stable double-entry ledger state (Zone A, pure total arithmetic).
type Ledger {
  #1 from_bal: I64
  #2 to_bal: I64
  #3 total: I64
}

/// Transfers `amount` from `from_bal` to `to_bal` while conserving total value.
fn transfer(ledger: Ledger, amount: I64) -> Ledger {
  always positive_amount: amount >= 0
  always sufficient_funds: ledger.from_bal >= amount
  never negative_source: ledger.from_bal - amount < 0
  bind next = Ledger {
    from_bal: ledger.from_bal - amount,
    to_bal: ledger.to_bal + amount,
    total: ledger.total
  }
  keep conservation_of_money: next.from_bal + next.to_bal == next.total
  next
}

/// Entry point returning the verified recipient balance after a deterministic transfer.
fn main() -> I64 {
  bind initial = Ledger {
    from_bal: 1000,
    to_bal: 250,
    total: 1250
  }
  bind settled = transfer(initial, 150)
  settled.to_bal
}
```

And deterministic Zone B compute from [`examples/v1_showcase/02_fib_compute.gift`](./examples/v1_showcase/02_fib_compute.gift):

```gift
//! Gift Core v1.0 Showcase 02 — Zone B Deterministic Compute
//! Demonstrates pure helper composition, Fibonacci recurrence, and print_i64 output.

/// Adds two signed 64-bit integers.
fn add_pair(a: I64, b: I64) -> I64 {
  a + b
}

/// Computes the n-th Fibonacci number deterministically.
fn fib(n: I64) -> I64 {
  when n <= 1 {
    n
  } else {
    add_pair(fib(n - 1), fib(n - 2))
  }
}

/// Entry point computing 42 (fib(8) + fib(8) = 21 + 21) and printing it.
fn main() -> I64 {
  bind half = fib(8)
  bind answer = add_pair(half, half)
  print_i64(answer)
  answer
}
```

---

## 60-Second Quickstart

**Prerequisites:** Rust `1.100.0` (pinned in [`rust-toolchain.toml`](./rust-toolchain.toml)), Python `3.11+`, and [`just`](https://github.com/casey/just). Default builds enable the Wave 22 Anti-NIH industrial wheel stack in Wall 1; `gift-verifier` and all Wall 2 TCB crates fetch **0 external crates** (and `--no-default-features` preserves the 0-dep Tier-1 bootstrap build).

### 1. Build the 3 Workspace Binaries & Run Mechanical Gates

```bash
# Run the full Star-11 mechanical gate suite (check, clippy, test, DAG, TCB SLOC, Clean Spec, Lean 4)
just wave0-gate

# Build the three isolated workspace binaries (giftc, gift-verifier, gift-ops)
just release-bins
```

### 2. Compile, Inspect, Execute, Eject, and Audit

```bash
# Health check across all 9 linked compiler/runtime subsystems
./target/release/giftc doctor

# Frontend check + formal verification + GFC3-v1 proof certificate emission
./target/release/giftc check examples/v1_showcase/01_payment_ledger.gift --verify --emit-gfc3 target/ledger.gfc3

# Inspect compiler-synthesized representations (ReprSynth), VerifiedRange certs, and optimization passes
./target/release/giftc inspect examples/v1_showcase/02_fib_compute.gift

# Execute in the deterministic UpqVm with deny-by-default CapabilityGate
./target/release/giftc run examples/v1_showcase/02_fib_compute.gift

# Industrial Cranelift native build (ISLE + regalloc2; host-arch `--target cranelift` is enabled by default for lean binary size)
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target cranelift         -o target/fib.clif.o     --verify-diff

# Cross-arch Cranelift builds require opting in with `--features cranelift-cross`
cargo build --release -p giftc --features cranelift-cross
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target cranelift-aarch64 -o target/fib.clif.a64.o --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target cranelift-riscv64 -o target/fib.clif.rv64.o --verify-diff

# Direct-IR, Wasm32 (wasm-encoder + wasmparser), SPIR-V, and Handcrafted Rust-0 builds
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target elf64           -o target/fib.elf      --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target pe64            -o target/fib.exe      --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target aarch64-elf64   -o target/fib.a64.elf  --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target aarch64-macho64 -o target/fib.macho64  --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target riscv64-elf64   -o target/fib.rv64.elf --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target wasm32          -o target/fib.wasm     --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target spirv           -o target/fib.spv      --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target rust0           -o target/fib_rust0.rs --verify-diff

# Eject a 3-Zone acyclic Rust 2024 workspace (VerifiedRange proof erasure + 21/21 effect-pruned Zone C industrial wheels)
./target/release/giftc eject --lang rust examples/v1_showcase/01_payment_ledger.gift -o target/ejected_ledger

# Generate polyglot FFI bindings across all 4 supported languages (rust | ts | python | wit)
./target/release/giftc bindgen --lang rust   examples/v1_showcase/01_payment_ledger.gift -o target/ledger_interop.rs
./target/release/giftc bindgen --lang ts     examples/v1_showcase/01_payment_ledger.gift -o target/ledger_interop.d.ts
./target/release/giftc bindgen --lang python examples/v1_showcase/01_payment_ledger.gift -o target/ledger_interop.pyi
./target/release/giftc bindgen --lang wit    examples/v1_showcase/01_payment_ledger.gift -o target/ledger_interop.wit

# Independent Wall 2 4-Gate TCB audit (separate 302 KB stripped / 132 KB xz 0-dep binary, zero shared path with giftc)
./target/release/gift-verifier --gates
./target/release/gift-verifier --self-test
./target/release/gift-verifier --verify-gfc3 target/ledger.gfc3 --artifact examples/v1_showcase/01_payment_ledger.gift

# Supply-chain, reproducibility (6-lane DDC), SBOM, sysroot, and chaos ops
./target/release/gift-ops sbom
./target/release/gift-ops ddc
./target/release/gift-ops sysroot
./target/release/gift-ops chaos
```

---

## Verified Metrics & Engineering Invariants (`v0.2.0` / Wave 22)

Every metric below is mechanically enforced in CI via [`justfile`](./justfile) and verified against the current repository (full per-target footprints and SLOC tables in [`BENCHMARKS.md`](./BENCHMARKS.md)):

| Invariant | Verified Value (`v0.2.0` / Wave 22) | Mechanical Gate / Source |
| :--- | :--- | :--- |
| **Workspace Crates** | **27 crates** (`11` `crates/` · `13` `tcb/` · `3` `bin/`, `resolver = "3"`, Rust 2024, MSRV `1.100`) | [`Cargo.toml`](./Cargo.toml), `just dag` |
| **Wall 2 TCB External Deps** | Strictly **`0`** across `gift-tcb-core`, 12 `tcb/gift-mk-*`, `gift-verdict-mux`, and `bin/gift-verifier` (`302 KB` stripped / `132 KB` xz, `#![no_std]` core/kernels, air-gapped) | [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md), `just dag` |
| **Wall 1 Industrial Wheel Stack** | Enabled by default: host-arch Cranelift (`ISLE`+`regalloc2`+`object`; `--features cranelift-cross` for cross-arch), `wasm-encoder`+`wasmparser`, `egg`+`blake3`, `lsp-types`+`serde_json`+`serde`+`toml`+`clap`+`miette`, plus **21/21** Zone C industrial wheels (`--no-default-features` retains 0-dep bootstrap) | [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](./docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md) |
| **Memory-Safety Posture** | **`27 / 27`** `#![forbid(unsafe_code)]` (`0` exceptions) | [`scripts/check_star11_dag.py`](./scripts/check_star11_dag.py) |
| **Star-11 DAG Integrity** | **`0` cycles**, **`0` Layer-2 lateral edges**, **`0` Wall 1 → Wall 2 paths** | [`BOUNDARY_MANIFEST.json`](./BOUNDARY_MANIFEST.json), `just dag` |
| **Build Targets & Bindgen** | **Cranelift** (`cranelift` host-arch default; `--features cranelift-cross` for `cranelift-aarch64`, `cranelift-riscv64`) + **8 Direct-IR / Rust-0 targets** (`elf64`, `pe64`, `aarch64-elf64`, `aarch64-macho64`, `riscv64-elf64`, `wasm32`, `spirv`, `rust0`) · **4 bindgen languages** (`rust`, `ts`, `python`, `wit`) | [`BENCHMARKS.md`](./BENCHMARKS.md), `bin/giftc` |
| **Release Binary Sizes (L1–L4)** | `gift-verifier` **`302 KB`** stripped (`132 KB` xz) · `gift-ops` **`333 KB`** (`147 KB` xz) · `giftc` **`<= 3.1 MB`** (`<= 1.2 MB` xz) | [`BENCHMARKS.md`](./BENCHMARKS.md), [`scripts/build_min_size_release.sh`](./scripts/build_min_size_release.sh) |
| **Measured Footprints (`02_fib_compute.gift`)** | **Wasm32 `163 B`** (`wasm-encoder` + `wasmparser`) · **Linux ELF64 `4,369 B`** · **AArch64 ELF64 `4,484 B`** · **PE64 `2,048 B`** · **Mach-O64 `49,152 B`** · **RV64 ELF64 `4,700 B`** · **SPIR-V `876 B`** · **Handcrafted Rust-0 `2,843 B`** (`2` `VerifiedRange` certs) | [`BENCHMARKS.md`](./BENCHMARKS.md), `giftc build --verify-diff` |
| **Wall 2 TCB Core SLOC** | **`1,695 / 2,000 SLOC`** (`crates/gift-tcb-core`, `#![no_std]`, out-degree `0`) | [`scripts/check_tcb_sloc.py`](./scripts/check_tcb_sloc.py), `just sloc` |
| **Wall 2 Microkernels & Mux** | **12 `#![no_std]` microkernels** (each `<= 450 SLOC`), `gift-verdict-mux` (`158 / 220 SLOC`), `bin/gift-verifier` (`315 / 400 SLOC`, `302 KB` stripped / `132 KB` xz) | [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md), `just sloc` |
| **Formal Proofs (Lean 4.36.0)** | **93 modules**, **1,790 theorems** (`1,745` public + `45` private), **`0 sorry` / `0 admit` / `0 custom axiom`** (`L1` Abstract Model; `L2` per-build Wall 2; `L3` not yet achieved) | [`proofs/lean4/`](./proofs/lean4/), `just proofs` |
| **Clean Spec v1.0** | **21-word LL(1)** (`202` BNF rules, `0` conflicts), `128-bit` `UpqNode` (`101` opcodes), `17` wire structs, `98` diagnostics | [`spec/machine/check_clean_spec.py`](./spec/machine/check_clean_spec.py), `just spec-check` |
| **Red-Team Adversarial Suite** | **`64 / 64` vectors** verified | [`tests/redteam/manifest_check.rs`](./tests/redteam/manifest_check.rs), `just test` |
| **Standard Library & Bootstrap** | **`58` `std/*.gift`** modules · **`9` `compiler/zone_{a,b,c}/*.gift`** bootstrap files | [`std/`](./std/), [`compiler/`](./compiler/) |

Honest boundaries and remaining `v0.3 -> v1.0` work (including `L3` translation validation, live external Z3/cvc5 solver CI integration, and Stage-2 self-hosting bootstrap) are tracked transparently in [`OPEN_GAPS.md`](./OPEN_GAPS.md).

---

## Repository Map & Documentation

| Path | Description |
| :--- | :--- |
| [`spec/`](./spec/) | **Clean Spec v1.0 SSOT** — 10 normative specification chapters (`00`–`09`), 3 appendices (incl. [64 Red-Team Vectors & Benchmarks](./spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md)), and machine-checked manifests. |
| [`docs/INDEX.md`](./docs/INDEX.md) | **Master Documentation Hub** — unified index of Clean Spec v1.0, architectural specifications (`docs/architecture/`), ADRs (`docs/adr/`), Lean 4 proofs, and engineering guides. |
| [`docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](./docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md) | **Wave 22 Full Anti-NIH Industrial Backend Architecture** — default Tier-2 wheel stack (Cranelift, `wasm-encoder`/`wasmparser`, `egg`, `blake3`, LSP/Ops/CLI, 21/21 Zone C industrial wheels), air-gapped 0-dep Wall 2 TCB, and honest `L1`/`L2`/`L3` proof tiers. |
| [`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](./docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) | **Pure Intent vs. Representation Separation** — Selective Control Axiom, `ReprSynth` compiler representation synthesis, `VerifiedRange` proof erasure, and Observability Symmetry (`giftc inspect`). |
| [`docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md`](./docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md) | **Multi-Target Codegen Standard** — 12-pass optimization & synthesis spine across native, Wasm32, SPIR-V, and Handcrafted Rust-0 targets with Wall 2 TCB closure. |
| [`ARCHITECTURE.md`](./ARCHITECTURE.md) | Star-11 27-crate layered topology, trust boundaries, and domain ownership links. |
| [`BENCHMARKS.md`](./BENCHMARKS.md) | Reproducible multi-target binary footprints, 12-pass pipeline inventory, and Wall 2 TCB SLOC audit. |
| [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md) | `<10`-minute read-only security auditor runbook for Wall 1 / Wall 2 isolation, TCB SLOC caps, and Lean 4 axiom checks. |
| [`PROJECT_STATUS.md`](./PROJECT_STATUS.md) · [`OPEN_GAPS.md`](./OPEN_GAPS.md) | Live `v0.2.0` engineering snapshot and honest `v0.3 -> v1.0` gap tracker. |
| [`GOVERNANCE.md`](./GOVERNANCE.md) · [`CONTRIBUTING.md`](./CONTRIBUTING.md) | Project governance, Trunk-Based development workflow, and `just` verification gates. |
| [`SECURITY.md`](./SECURITY.md) · [`STABILITY.md`](./STABILITY.md) · [`CHANGELOG.md`](./CHANGELOG.md) | Vulnerability disclosure policy, compatibility guarantees, and release history. |
| [`crates/`](./crates/) · [`tcb/`](./tcb/) · [`bin/`](./bin/) | The 27 Rust 2024 crates (`11` core crates, `13` air-gapped 0-dep Wall 2 TCB crates, `3` CLI binaries). |
| [`proofs/lean4/`](./proofs/lean4/) | 93 Lean 4.36.0 proof modules (`1,790` theorems: `1,745` public + `45` private, `0 sorry`, `0 axioms` — L1 Abstract Model) and [`Audit/AxiomCheck.lean`](./proofs/lean4/Audit/AxiomCheck.lean). |
| [`std/`](./std/) · [`compiler/`](./compiler/) · [`examples/`](./examples/) | 58 `std.*` modules, 9 Stage-1 bootstrap compiler files, and runnable v1.0 showcase examples. |

---

## License & Citation

Source code is licensed under the **Mozilla Public License 2.0** ([`LICENSE`](./LICENSE)); documentation and specification prose are licensed under **CC-BY-4.0** (see [`REUSE.toml`](./REUSE.toml)). Attribution, trademark, and academic citation metadata are in [`NOTICE`](./NOTICE), [`TRADEMARK.md`](./TRADEMARK.md), and [`CITATION.cff`](./CITATION.cff).
