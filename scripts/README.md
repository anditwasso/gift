# `scripts/` — Star-11 Verification Gates & Release Installers (`v0.2.0`)

This directory contains the mechanical verification gates and cross-platform release installers for the **Gift `v0.2.0` Star-11** workspace (`giftc`, `gift-verifier`, and `gift-ops`). All Python gate scripts have zero third-party dependencies.

## Quick Start

```bash
# 1. Verify Star-11 27-crate acyclic DAG, TCB isolation, #![forbid(unsafe_code)], and #![no_std]
PYTHONDONTWRITEBYTECODE=1 python3 scripts/check_star11_dag.py

# 2. Verify hard TCB SLOC budgets
PYTHONDONTWRITEBYTECODE=1 python3 scripts/check_tcb_sloc.py

# 3. Verify Lean 4.36.0 zero-sorry & axiom audit
bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version
```

## Verification Gates

| Script | Runtime | Purpose |
|---|---|---|
| `check_star11_dag.py` | Python 3.11+ | Audits `cargo metadata` to enforce the Star-11 acyclic workspace DAG, zero external dependencies on `gift-tcb-core`, `tcb/*`, and `gift-verifier`, lateral isolation of `gift-mem`/`gift-effect`/`gift-verify`, zero non-TCB paths into `tcb_island`, `#![forbid(unsafe_code)]`, and `#![no_std]`. |
| `check_tcb_sloc.py` | Python 3.11+ | Enforces hard TCB SLOC ceilings: `gift-tcb-core <= 2000`, `gift-verdict-mux <= 220`, `gift-verifier <= 400`, and each of the 12 `tcb/gift-mk-*` micro-kernels `<= 450` SLOC. |
| `verify_lean_zero_sorry.sh` | `bash` | Scans `proofs/lean4` for zero `sorry` / forbidden axioms and runs the Lean 4.36.0 Lake build and axiom audit (`--require-lean`, `--strict-version`). |

## Release Installers (`v0.2.0`)

Both installers download the signed `gift-v0.2.0-<target>` release archive, verify `SHA256SUMS` (plus optional Cosign `.sigstore.json` bundles when `cosign` is on `PATH`), and install all three Star-11 binaries: **`giftc`**, **`gift-verifier`**, and **`gift-ops`**.

| Script | Platform | Default Install Directory |
|---|---|---|
| `install.sh` | Linux (`x86_64`, `aarch64`) / macOS (`arm64`) — POSIX `sh` | `$HOME/.local/bin` |
| `install.ps1` | Windows `x86_64` — PowerShell 5.1+ | `%LOCALAPPDATA%\gift\bin` |
