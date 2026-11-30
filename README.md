# Gift

**Deterministic, formally verified systems programming — built on a 21-word LL(1) intent language, a zero-dependency 0-`rustc` native compiler, and an independent Wall 2 Trusted Computing Base.**

[![Version](https://img.shields.io/badge/version-v0.2.0-blue.svg)](./CHANGELOG.md)
[![Spec](https://img.shields.io/badge/spec-Star--11%20Clean%20Spec%20v1.0-informational.svg)](./spec/00_CONSTITUTION_AND_BOUNDARIES.md)
[![License](https://img.shields.io/badge/license-MPL--2.0%20%2F%20CC--BY--4.0-green.svg)](./REUSE.toml)
[![Unsafe](https://img.shields.io/badge/unsafe__code-forbid%20(27%2F27)-brightgreen.svg)](./TRUST_BOUNDARY.md)
[![External Crates](https://img.shields.io/badge/external%20crates-0-brightgreen.svg)](./Cargo.toml)
[![Lean 4](https://img.shields.io/badge/Lean%204.36.0-93%20modules%20%7C%201%2C736%20theorems%20%7C%200%20sorry-blueviolet.svg)](./proofs/lean4/)

Gift pairs a **21-word LL(1) surface language** with a **0-`rustc` 8-target Direct-IR compiler** (Linux x86-64 ELF64, Windows x86-64 PE64, Linux AArch64 ELF64, macOS ARM64 Mach-O64, Linux RISC-V 64 ELF64, Wasm32, SPIR-V, plus **Handcrafted Rust-0** and a **3-Zone ejectable Rust 2024 workspace** via `giftc eject`, alongside **4-language polyglot bindgen** for `rust`, `ts`, `python`, and `wit`). Every optimization and proof obligation is audited by an **independent, zero-dependency Wall 2 verifier** (`gift-tcb-core <= 2,000 SLOC` + 12 `#![no_std]` microkernels), backed by **93 Lean 4.36.0 proof modules** (`1,736` theorems, `0 sorry`).

---

## Star-11 Architecture

Gift enforces a strict, mechanically checked acyclic DAG across **27 Rust 2024 crates** (`0` external dependencies, `27/27` `#![forbid(unsafe_code)]`, `0` Layer-2 lateral edges). The untrusted compiler and tooling front-end (**Wall 1**) has **zero reachable dependency paths** to the independent **Wall 2 TCB** verification island.

```text
                       21-word .gift source (Clean Spec v1.0, LL(1), 0 conflicts)
                                                  │
                                                  ▼
                                        crates/gift-syntax
                                (lexer · CST · WillBreak fmt · lower)
                                                  │
                                                  ▼
                                          crates/gift-ir
                    (128-bit UpqNode GPQ-SSA · 101 opcodes · 98 diagnostics)
      [12-Pass Pipeline: IPO L1i Inliner -> SCCP/GVN/LICM -> E-Graph -> Click GCM ->
       Polyhedral GCD/Banerjee + SLP -> Pettis-Hansen -> Linear-Scan & George-Appel IRC ->
       ReprSynth -> VerifiedRange Proof Erasure -> Native AVX2/NEON + PersistedCps + Handcrafted Rust-0]
                                                  │
             ┌────────────────────┬───────────────┴───────────────┬────────────────────┐
             ▼                    ▼                               ▼                    ▼
     crates/gift-typeck    crates/gift-mem                crates/gift-effect   crates/gift-verify
     (types & contracts)   (MVS-2A linear)                (capability rows)    (SolverPortfolio + GFC3)
             └────────────────────┴───────────────┬───────────────┴────────────────────┘
                                                  │
                       ┌──────────────────────────┴──────────────────────────┐
                       ▼                                                     ▼
          Track A: 0-rustc Direct-IR (7 Binary Targets)       Track B: Ejectable & Polyglot Interop
            (crates/gift-codegen)                                      (crates/gift-codegen)
     ┌───────────────────────────────────┐                     ┌───────────────────────────────────┐
     │ • x86-64 Linux ELF64 / Win PE64   │                     │ • Handcrafted Rust-0 (2024) &     │
     │ • AArch64 Linux ELF64 / Mach-O64  │                     │   3-Zone Ejectable Workspace      │
     │ • RV64 Linux ELF64                │                     │   (`giftc eject`, VerifiedRange)  │
     │ • Wasm32 1.0 (Wasm-Det)           │                     │ • 4-Language Polyglot Bindgen     │
     │ • SPIR-V GPU Bytecode (.spv)      │                     │   (`rust` | `ts` | `python` | `wit`)│
     └─────────────────┬─────────────────┘                     └───────────────────────────────────┘
                       │
                       ▼ (untrusted artifact + GFC3-v1 certificate)
  ═════════════════════╪═════════════════════ WALL 1 / WALL 2 BOUNDARY ════════════════════════════
                       ▼
          Independent Wall 2 TCB (bin/gift-verifier, 315 / 400 SLOC, 0 paths from giftc)
     ┌─────────────────────────────────────────────────────────────────────────────────────────┐
     │ Gate 1 (Core):     crates/gift-tcb-core (1,695 / 2,000 SLOC, #![no_std], out-degree 0)  │
     │ Gate 2 (Src/Mem):  tcb/gift-mk-src-za · tcb/gift-mk-memir                               │
     │ Gate 3 (Mach/Sec): tcb/gift-mk-mach-{rv64,a64,x86,wasm} · gift-mk-mpk-x86 · crypto-ct   │
     │ Gate 4 (Domain):   tcb/gift-mk-epoch-lens · gpu-spirv · mmio-svd · rtic-srp             │
     │ Verdict Mux:       tcb/gift-verdict-mux (158 / 220 SLOC, #![no_std], fail-closed)       │
     └─────────────────────────────────────────────────────────────────────────────────────────┘
```

### Complete 12-Pass Optimization & Synthesis Pipeline

Every release build executes a deterministic, `BTreeMap`/`BTreeSet`-backed 12-pass pipeline with zero `HashMap`/`RandomState` nondeterminism (see [`MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md`](./docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md) and [`PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](./docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md)):

```text
IPO L1i Inliner -> SCCP/GVN/LICM -> E-Graph -> Click GCM -> Polyhedral GCD/Banerjee + SLP
  -> Pettis-Hansen -> Linear-Scan & George-Appel IRC -> ReprSynth
  -> VerifiedRange Proof Erasure -> Native AVX2/NEON + PersistedCps + Handcrafted Rust-0
```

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

**Prerequisites:** Rust `1.100.0` (pinned in [`rust-toolchain.toml`](./rust-toolchain.toml)), Python `3.11+`, and [`just`](https://github.com/casey/just). Zero external Cargo crates are fetched.

### 1. Build the 3 Zero-Dependency Binaries & Run Mechanical Gates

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

# 0-rustc builds across all 8 targets with differential UpqVm oracle verification (--verify-diff)
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target elf64           -o target/fib.elf      --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target pe64            -o target/fib.exe      --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target aarch64-elf64   -o target/fib.a64.elf  --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target aarch64-macho64 -o target/fib.macho64  --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target riscv64-elf64   -o target/fib.rv64.elf --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target wasm32          -o target/fib.wasm     --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target spirv           -o target/fib.spv      --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target rust0           -o target/fib_rust0.rs --verify-diff

# Eject a 3-Zone acyclic Rust 2024 workspace with Wall 2 VerifiedRange proof erasure
./target/release/giftc eject --lang rust examples/v1_showcase/01_payment_ledger.gift -o target/ejected_ledger

# Generate polyglot FFI bindings across all 4 supported languages (rust | ts | python | wit)
./target/release/giftc bindgen --lang rust   examples/v1_showcase/01_payment_ledger.gift -o target/ledger_interop.rs
./target/release/giftc bindgen --lang ts     examples/v1_showcase/01_payment_ledger.gift -o target/ledger_interop.d.ts
./target/release/giftc bindgen --lang python examples/v1_showcase/01_payment_ledger.gift -o target/ledger_interop.pyi
./target/release/giftc bindgen --lang wit    examples/v1_showcase/01_payment_ledger.gift -o target/ledger_interop.wit

# Independent Wall 2 4-Gate TCB audit (separate binary, zero shared path with giftc)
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

## Verified Metrics & Engineering Invariants (`v0.2.0`)

Every metric below is mechanically enforced in CI via [`justfile`](./justfile) and verified against the current repository (full per-target footprints and SLOC tables in [`BENCHMARKS.md`](./BENCHMARKS.md)):

| Invariant | Verified Value (`v0.2.0`) | Mechanical Gate / Source |
| :--- | :--- | :--- |
| **Workspace Crates** | **27 crates** (`11` `crates/` · `13` `tcb/` · `3` `bin/`) | [`Cargo.toml`](./Cargo.toml), `just dag` |
| **External Cargo Dependencies** | **`0`** across all 27 crates (`resolver = "3"`, Rust 2024, MSRV `1.100`) | [`Cargo.toml`](./Cargo.toml), `just dag` |
| **Memory-Safety Posture** | **`27 / 27`** `#![forbid(unsafe_code)]` (`0` exceptions) | [`scripts/check_star11_dag.py`](./scripts/check_star11_dag.py) |
| **Star-11 DAG Integrity** | **`0` cycles**, **`0` Layer-2 lateral edges**, **`0` Wall 1 → Wall 2 paths** | [`BOUNDARY_MANIFEST.json`](./BOUNDARY_MANIFEST.json), `just dag` |
| **Build Targets & Bindgen** | **8 build targets** (`elf64`, `pe64`, `aarch64-elf64`, `aarch64-macho64`, `riscv64-elf64`, `wasm`, `spirv`, `rust0`) · **4 bindgen languages** (`rust`, `ts`, `python`, `wit`) | [`BENCHMARKS.md`](./BENCHMARKS.md), `bin/giftc` |
| **Measured Footprints (`02_fib_compute.gift`)** | **ELF64 `4,513 B`** · **PE64 `2,048 B`** · **AArch64 ELF64 `4,608 B`** · **Mach-O64 `49,152 B`** · **RV64 ELF64 `4,700 B`** · **Wasm32 `252 B`** · **SPIR-V `876 B`** · **Handcrafted Rust-0 `2,843 B`** (`2` `VerifiedRange` certs, real parameter names) | [`BENCHMARKS.md`](./BENCHMARKS.md), `giftc build --verify-diff` |
| **Wall 2 TCB Core SLOC** | **`1,695 / 2,000 SLOC`** (`crates/gift-tcb-core`, `#![no_std]`, out-degree `0`) | [`scripts/check_tcb_sloc.py`](./scripts/check_tcb_sloc.py), `just sloc` |
| **Wall 2 Microkernels & Mux** | **12 `#![no_std]` microkernels** (each `<= 450 SLOC`), `gift-verdict-mux` (`158 / 220 SLOC`), `bin/gift-verifier` (`315 / 400 SLOC`) | [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md), `just sloc` |
| **Formal Proofs (Lean 4.36.0)** | **93 modules**, **1,736 public theorems**, **`0 sorry` / `0 admit` / `0 custom axiom`** | [`proofs/lean4/`](./proofs/lean4/), `just proofs` |
| **Clean Spec v1.0** | **21-word LL(1)** (`202` BNF rules, `0` conflicts), `128-bit` `UpqNode` (`101` opcodes), `17` wire structs, `98` diagnostics | [`spec/machine/check_clean_spec.py`](./spec/machine/check_clean_spec.py), `just spec-check` |
| **Red-Team Adversarial Suite** | **`64 / 64` vectors** verified | [`tests/redteam/manifest_check.rs`](./tests/redteam/manifest_check.rs), `just test` |
| **Standard Library & Bootstrap** | **`58` `std/*.gift`** modules · **`9` `compiler/zone_{a,b,c}/*.gift`** bootstrap files | [`std/`](./std/), [`compiler/`](./compiler/) |

Honest boundaries and remaining `v0.3 -> v1.0` work (such as live external Z3/cvc5 solver CI integration and Stage-2 self-hosting bootstrap) are tracked transparently in [`OPEN_GAPS.md`](./OPEN_GAPS.md).

---

## Repository Map & Documentation

| Path | Description |
| :--- | :--- |
| [`spec/`](./spec/) | **Clean Spec v1.0 SSOT** — 10 normative specification chapters (`00`–`09`), 3 appendices (incl. [64 Red-Team Vectors & Benchmarks](./spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md)), and machine-checked manifests. |
| [`docs/INDEX.md`](./docs/INDEX.md) | **Master Documentation Hub** — unified index of Clean Spec v1.0, all 15 preserved architectural research papers (`docs/architecture/`), all 21 ADRs (`docs/adr/`), Lean 4 proofs, and engineering guides. |
| [`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](./docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) | **Pure Intent vs. Representation Separation** — Selective Control Axiom, `ReprSynth` compiler representation synthesis, `VerifiedRange` proof erasure, and Observability Symmetry (`giftc inspect`). |
| [`docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md`](./docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md) | **Multi-Target Codegen Standard** — 12-pass optimization & synthesis spine across all 8 build targets (`x86-64`, `AArch64`, `RV64`, `Wasm32`, `SPIR-V`, `Handcrafted Rust-0`) with Wall 2 TCB closure. |
| [`ARCHITECTURE.md`](./ARCHITECTURE.md) | Star-11 27-crate layered topology, trust boundaries, and domain ownership links. |
| [`BENCHMARKS.md`](./BENCHMARKS.md) | Reproducible 8-target binary footprints, 12-pass pipeline inventory, and Wall 2 TCB SLOC audit. |
| [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md) | `<10`-minute read-only security auditor runbook for Wall 1 / Wall 2 isolation, TCB SLOC caps, and Lean 4 axiom checks. |
| [`PROJECT_STATUS.md`](./PROJECT_STATUS.md) · [`OPEN_GAPS.md`](./OPEN_GAPS.md) | Live `v0.2.0` engineering snapshot and honest `v0.3 -> v1.0` gap tracker. |
| [`GOVERNANCE.md`](./GOVERNANCE.md) · [`CONTRIBUTING.md`](./CONTRIBUTING.md) | Project governance, Trunk-Based development workflow, and `just` verification gates. |
| [`SECURITY.md`](./SECURITY.md) · [`STABILITY.md`](./STABILITY.md) · [`CHANGELOG.md`](./CHANGELOG.md) | Vulnerability disclosure policy, compatibility guarantees, and release history. |
| [`crates/`](./crates/) · [`tcb/`](./tcb/) · [`bin/`](./bin/) | The 27 zero-dependency Rust 2024 crates (`11` core crates, `13` Wall 2 TCB crates, `3` CLI binaries). |
| [`proofs/lean4/`](./proofs/lean4/) | 93 Lean 4.36.0 proof modules (`1,736` theorems, `0 sorry`) and [`Audit/AxiomCheck.lean`](./proofs/lean4/Audit/AxiomCheck.lean). |
| [`std/`](./std/) · [`compiler/`](./compiler/) · [`examples/`](./examples/) | 58 `std.*` modules, 9 Stage-1 bootstrap compiler files, and runnable v1.0 showcase examples. |

---

## License & Citation

Source code is licensed under the **Mozilla Public License 2.0** ([`LICENSE`](./LICENSE)); documentation and specification prose are licensed under **CC-BY-4.0** (see [`REUSE.toml`](./REUSE.toml)). Attribution, trademark, and academic citation metadata are in [`NOTICE`](./NOTICE), [`TRADEMARK.md`](./TRADEMARK.md), and [`CITATION.cff`](./CITATION.cff).
