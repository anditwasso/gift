# Gift

**Gift (`v0.2.0`)** is a deterministic, formally verified systems programming language built on the **21-word Clean Spec v1.0**, a **27-crate Star-11 zero-external-dependency workspace**, **0-`rustc` native code generation** (Linux ELF64, Windows PE32+ `.exe`, and Wasm-Det), and an independent **Wall 2 Trusted Computing Base (`gift-tcb-core <= 2000 SLOC` + 12 `#![no_std]` microkernels)**.

Repository: [`https://github.com/gift-lang/gift`](https://github.com/gift-lang/gift) · License: [`MPL-2.0`](./LICENSE) · Toolchain: Rust 2024 (`1.100.0`, MSRV `1.100`, 0 external crates) & Lean `4.36.0`

---

## Key Highlights (`v0.2.0`)

- **21-Word Clean Spec v1.0**: Compact, unambiguous LL(1) surface grammar (`202` expanded BNF rules, `0` LL(1) conflicts), `128-bit` `UpqNode` IR (`101` opcodes), `17` byte-exact wire structs, `98` diagnostics, and `64/64` Red-Team adversarial vectors verified by [`spec/machine/check_clean_spec.py`](./spec/machine/check_clean_spec.py).
- **27-Crate Star-11 Acyclic Workspace (0 External Dependencies)**: Strictly layered into 11 core compiler/runtime/LSP/ops crates (`crates/`), 13 Wall 2 TCB crates (`tcb/`), and 3 CLI binaries (`bin/`) with `0` cycles, `0` Layer-2 lateral edges, and `0` third-party crates across the entire workspace.
- **0-`rustc` Native & WebAssembly Codegen**: Direct machine-code emission from `UpqModule` in [`crates/gift-codegen`](./crates/gift-codegen) targeting **Linux x86-64 ELF64**, **Windows x86-64 PE32+ (`.exe`)**, and **Deterministic WebAssembly (`Wasm-Det`)**, paired with the deterministic `UpqVm` + `CapabilityGate` runtime in [`crates/gift-runtime`](./crates/gift-runtime).
- **Independent Wall 2 TCB (`<= 2000 SLOC`) & 12 `#![no_std]` Microkernels**:
  - `crates/gift-tcb-core` (`1,695 / 2,000 SLOC`, `#![no_std]`, `#![forbid(unsafe_code)]`, out-degree `0`): `GFC3-v1` proof-certificate verifier and pure SHA-256 commitment kernel.
  - `tcb/gift-mk-*` (12 `#![no_std]`, `#![forbid(unsafe_code)]` microkernels) + `tcb/gift-verdict-mux` (`192 / 220 SLOC`) + `bin/gift-verifier` (`258 / 400 SLOC`): 4-gate independent verifier completely unreachable from `giftc` and `gift-ops`.
- **93 Lean 4.36.0 Formal Proofs**: `1,736` public theorems across `93` Lean 4.36.0 modules (`0 sorry`, `0 admit`, `0 custom axiom`), mechanically checked under [`proofs/lean4/`](./proofs/lean4/).
- **58 `std.*` Modules & 9 Bootstrap Compiler Files**: Embedded standard library under [`std/`](./std/) (`58` `.gift` modules) and 3-zone self-hosting bootstrap compiler sources under [`compiler/`](./compiler/) (`zone_a`, `zone_b`, `zone_c`).

---

## Quickstart (`< 5 min`)

Requires Rust `1.100.0` (see [`rust-toolchain.toml`](./rust-toolchain.toml)), Python `3.11+`, and [`just`](https://github.com/casey/just). Zero external Cargo crates are downloaded.

### 1. Verify the Workspace & Mechanical Gates

```bash
# Run the full mechanical gate suite (check, clippy, test, Star-11 DAG, TCB SLOC, Clean Spec, Lean 4 proofs)
just wave0-gate

# Or run individual gates:
just check        # cargo check --workspace --all-targets
just test         # cargo test --workspace + 64-vector red-team manifest check
just dag          # Star-11 DAG, TCB isolation, 0-ext-dep, #![forbid(unsafe_code)]/#![no_std]
just sloc         # TCB hard SLOC ceilings (gift-tcb-core <= 2000, verdict-mux <= 220, gift-verifier <= 400)
just spec-check   # Clean Spec v1.0 + 64-vector Red-Team consistency
just proofs       # 93 Lean 4.36.0 modules (0 sorry/admit + lake build when installed)
```

### 2. Use the `giftc`, `gift-verifier`, and `gift-ops` CLIs

Build the three workspace binaries once (`cargo build --release --bins`), or invoke them via `cargo run -p <bin> --`:

```bash
# giftc: compiler, deterministic VM runner, verifier, formatter, and LSP/MCP host
giftc doctor
giftc check examples/basics/01_ledger_transfer.gift --verify --emit-gfc3 target/ledger.gfc3
giftc run examples/basics/01_ledger_transfer.gift
giftc run examples/basics/00_hello_console.gift --allow-clock --allow-env

# 0-rustc native & Wasm-Det builds (Linux ELF64, Windows PE32+ .exe, Wasm-Det)
giftc build examples/basics/01_ledger_transfer.gift --target elf64 -o target/ledger.elf
giftc build examples/basics/01_ledger_transfer.gift --target pe64  -o target/ledger.exe
giftc build examples/basics/01_ledger_transfer.gift --target wasm  -o target/ledger.wasm

# gift-verifier: independent Wall 2 4-Gate TCB auditor
gift-verifier --gates
gift-verifier --self-test
gift-verifier --verify-gfc3 target/ledger.gfc3 --artifact-sha256 <64-hex-sha256>

# gift-ops: supply-chain, reproducibility, chaos, and telemetry CLI
gift-ops sbom
gift-ops ddc
gift-ops chaos
gift-ops sysroot
```

---

## Star-11 27-Crate Architecture

```text
Layer 0 (TCB Root, out-degree = 0, #![no_std], <= 2000 SLOC)
  └─ crates/gift-tcb-core

Layer 1 (IR Hub)
  └─ crates/gift-ir  ──▶ gift-tcb-core

Layer 2 (9 Orthogonal Compiler / Runtime / Tooling Crates — 0 lateral edges)
  ├─ crates/gift-syntax     ├─ crates/gift-typeck     ├─ crates/gift-mem
  ├─ crates/gift-effect     ├─ crates/gift-verify     ├─ crates/gift-codegen
  ├─ crates/gift-runtime    ├─ crates/gift-lsp        └─ crates/gift-ops-core

Wall 2 TCB Microkernels (12 #![no_std] crates + Verdict Mux — 0 external deps)
  ├─ Gate 2 (Src/Mem):  tcb/gift-mk-src-za, tcb/gift-mk-memir
  ├─ Gate 3 (Mach/Sec): tcb/gift-mk-mach-rv64, tcb/gift-mk-mach-a64, tcb/gift-mk-mach-x86,
  │                     tcb/gift-mk-mach-wasm, tcb/gift-mk-mpk-x86, tcb/gift-mk-crypto-ct
  ├─ Gate 4 (Domain):   tcb/gift-mk-epoch-lens, tcb/gift-mk-gpu-spirv,
  │                     tcb/gift-mk-mmio-svd, tcb/gift-mk-rtic-srp
  └─ Mux:               tcb/gift-verdict-mux (<= 220 SLOC)

CLI Binaries (3 — strict separation: giftc & gift-ops cannot reach TCB microkernels)
  ├─ bin/giftc          (compiler, UpqVm, 0-rustc codegen, fmt/lint/doc/lsp/mcp)
  ├─ bin/gift-verifier  (independent Wall 2 4-Gate verifier, <= 400 SLOC)
  └─ bin/gift-ops       (pkg, sysroot, ddc, publish, pitr, chaos, telemetry, sbom, calibrate)
```

---

## Repository Map & Navigation

| Audience | Entry Points | What You Get |
| :--- | :--- | :--- |
| **Contributors** | [`CONTRIBUTING.md`](./CONTRIBUTING.md) · [`justfile`](./justfile) · [`GOVERNANCE.md`](./GOVERNANCE.md) | Trunk-Based workflow, `just` recipes, Star-11 DAG & TCB SLOC rules. |
| **Security & Formal Auditors** | [`SECURITY.md`](./SECURITY.md) · [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md) · [`proofs/lean4/`](./proofs/lean4/) | Wall 2 TCB boundary, `#![forbid(unsafe_code)]`, 93 Lean 4.36.0 proofs (`1,736` theorems, `0 sorry`). |
| **Status & Roadmap** | [`PROJECT_STATUS.md`](./PROJECT_STATUS.md) · [`OPEN_GAPS.md`](./OPEN_GAPS.md) · [`CHANGELOG.md`](./CHANGELOG.md) | Live `v0.2.0` engineering status and honest `v0.3 -> v1.0` open gaps. |
| **Language & Wire Specs** | [`spec/`](./spec/) · [`std/`](./std/) · [`compiler/`](./compiler/) · [`tests/redteam/`](./tests/redteam/) | 21-word Clean Spec v1.0, 58 `std.*` modules, 9 bootstrap files, 64 Red-Team vectors. |

---

## License

Gift is dual-governed by the **Mozilla Public License 2.0** ([`LICENSE`](./LICENSE)). See [`NOTICE`](./NOTICE) and [`TRADEMARK.md`](./TRADEMARK.md) for attribution and trademark terms.
