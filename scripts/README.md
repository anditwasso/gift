# `scripts/` — Star-11 Verification Gates, Release Builder & Installers (`v0.2.0`)

This directory contains all **7** mechanical verification gates, release build scripts, and cross-platform installers for the **Gift `v0.2.0` Star-11** workspace (`giftc`, `gift-verifier`, and `gift-ops`). All Python gate scripts have zero third-party dependencies.

## Quick Start

```bash
# 1. Run the unified v0.2 world-standard preflight gate (hygiene + DAG + TCB SLOC + Clean Spec + asset counts)
PYTHONDONTWRITEBYTECODE=1 python3 scripts/verify_v02_world_standard.py

# 2. Verify Star-11 27-crate acyclic DAG, TCB isolation, #![forbid(unsafe_code)], and #![no_std]
PYTHONDONTWRITEBYTECODE=1 python3 scripts/check_star11_dag.py

# 3. Verify hard TCB SLOC budgets
PYTHONDONTWRITEBYTECODE=1 python3 scripts/check_tcb_sloc.py

# 4. Verify Lean 4.36.0 zero-sorry & axiom audit
bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version

# 5. Build size-optimized L1-L4 release binaries (giftc <= 3.1 MB, gift-ops 333 KB, gift-verifier 302 KB)
bash scripts/build_min_size_release.sh
# Optional: enable 3-arch cross Cranelift backend (x86_64 + aarch64 + riscv64)
GIFT_CRANELIFT_CROSS=1 bash scripts/build_min_size_release.sh
```

## Verification Gates (4 Scripts)

| Script | Runtime | Purpose |
|---|---|---|
| `verify_v02_world_standard.py` | Python 3.11+ | Unified v0.2 world-standard preflight gate: scans CI workflows, scripts, root Markdown docs, `BOUNDARY_MANIFEST.json`, and `llms.txt` for legacy v0.1 zombie strings; executes `check_star11_dag.py`, `check_tcb_sloc.py`, and `spec/machine/check_clean_spec.py`; and enforces exact asset counts (`4` showcase examples, `58` `std/*.gift`, `9` `compiler/*.gift`, `93` Lean 4 modules) and legacy path removal. |
| `check_star11_dag.py` | Python 3.11+ | Audits `cargo metadata` to enforce the Star-11 acyclic workspace DAG, zero external dependencies on `gift-tcb-core`, `tcb/*`, and `gift-verifier`, lateral isolation of `gift-mem`/`gift-effect`/`gift-verify`, zero non-TCB paths into `tcb_island`, `#![forbid(unsafe_code)]`, and `#![no_std]`. |
| `check_tcb_sloc.py` | Python 3.11+ | Enforces hard TCB SLOC ceilings: `gift-tcb-core <= 2000`, `gift-verdict-mux <= 220`, `gift-verifier <= 400`, and each of the 12 `tcb/gift-mk-*` micro-kernels `<= 450` SLOC. |
| `verify_lean_zero_sorry.sh` | `bash` | Scans `proofs/lean4` for zero `sorry` / forbidden axioms and runs the Lean 4.36.0 Lake build and axiom audit (`--require-lean`, `--strict-version`). |

## Release Builder (1 Script)

| Script | Runtime | Purpose |
|---|---|---|
| `build_min_size_release.sh` | `bash` | Builds stripped, size-optimized release binaries for `giftc` (`<= 3.1 MB`), `gift-ops` (`333 KB`), and `gift-verifier` (`302 KB`) using L1–L4 optimizations (`opt-level="z"`, fat LTO, `default-features = false` pruning across the 5 external-dep Tier-2 crates / 16 industrial wheels, host-arch Cranelift default, `--gc-sections`, and ELF section stripping). Supports `GIFT_CRANELIFT_CROSS=1`, `GIFT_NIGHTLY_BUILD_STD=1`, and `GIFT_USE_UPX=1`. |

## Release Installers (`v0.2.0`, 2 Scripts)

Both installers download the signed `gift-v0.2.0-<target>` release archive, verify `SHA256SUMS` (plus optional Cosign `.sigstore.json` bundles when `cosign` is on `PATH`), and install all three Star-11 binaries: **`giftc`**, **`gift-verifier`**, and **`gift-ops`**.

| Script | Platform | Default Install Directory |
|---|---|---|
| `install.sh` | Linux (`x86_64`, `aarch64`) / macOS (`arm64`) — POSIX `sh` | `$HOME/.local/bin` |
| `install.ps1` | Windows `x86_64` — PowerShell 5.1+ | `%LOCALAPPDATA%\gift\bin` |
