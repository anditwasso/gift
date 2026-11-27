# `scripts/` — Verification, Preflight & Installation Scripts

`scripts/preflight.py` is the single unified Python preflight entrypoint for the Gift monorepo. All Python gates have zero third-party dependencies and run with `PYTHONDONTWRITEBYTECODE=1` to keep `scripts/` free of `__pycache__` debris.

## Quick Start

```bash
# Run the 5 Core Engineering Gates (default)
just gates
# or directly:
PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py

# Run Core Engineering Gates + optional Legacy Matrix Audits
just gates-all
# or directly:
PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py --all
```

Pass `-v` / `--verbose` to `scripts/preflight.py` to print full output from passing gates as well as failures.

## Unified Entrypoint

| Script | Role |
|---|---|
| `preflight.py` | Thin orchestrator that runs the 5 Core Engineering Gates in order (or all 8 checks with `--all`), enforces `PYTHONDONTWRITEBYTECODE=1` on child runs, and prints a single-screen `PASS`/`FAIL` + elapsed-ms summary table. |

## Core Engineering Gates

Executed in order by `python3 scripts/preflight.py` (`just gates`):

| Order | Script | Purpose |
|---:|---|---|
| 1 | `gen_ssot_projections.py --check` | Verifies zero drift between canonical SSOT sources and generated projections (run without `--check` or via `just sync` to regenerate). |
| 2 | `check_ll1_grammar.py` | Verifies the closed LL(1) grammar has 0 FIRST/FIRST and FIRST/FOLLOW conflicts. |
| 3 | `check_examples_p1.py` | Validates the 73 positive `.gift` example corpus plus Bidi/syntax safety guards. |
| 4 | `check_ssot.py` | Runs the 15/15 SSOT integrity, link, DAG, orphan, and public hygiene gate. |
| 5 | `check_rust0_codegen_quality.py` | Verifies the Rust-0 codegen quality and zero-residue contract. |

## Legacy Matrix Audits (`--all`)

Executed only when `--all` is passed (`just gates-all`):

| Script | Status | Notes |
|---|---|---|
| `check_pareto_16cell.py` | Optional legacy audit | Verifies the 16-cell Pareto frontier ledger. |
| `check_language_completeness_matrix.py` | **Deprecated legacy audit** | Slated for retirement into native `giftc` Rust checks in `0.2.0`. |
| `check_50dim_completeness_matrix.py` | **Deprecated legacy audit** | Slated for retirement into native `giftc` Rust checks in `0.2.0`. |

## Shell & Installer Scripts

| Script | Platform | Purpose |
|---|---|---|
| `install.sh` | Linux / macOS (POSIX `sh`) | One-line `giftc` release installer with `SHA256SUMS` verification (`~/.local/bin` by default). |
| `install.ps1` | Windows `x86_64` (PowerShell 5.1+) | One-line `giftc.exe` release installer with `Get-FileHash` SHA-256 verification (`%LOCALAPPDATA%\gift\bin` by default). |
| `verify_all.sh` | Linux / macOS (`bash`) | Full monorepo verification pipeline (`--serial`, `--fast`). |
| `verify_lean_zero_sorry.sh` | Linux / macOS (`bash`) | Lean 4 zero-`sorry` and Lake axiom audit (`--require-lean`, `--strict-version`). |
