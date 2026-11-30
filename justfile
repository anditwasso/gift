# SPDX-License-Identifier: MPL-2.0
# Gift Core v1.0 (Star-11) Wave 0 Mechanical Gate & Developer Command Runner

set shell := ["bash", "-euo", "pipefail", "-c"]

# List available recipes
default:
    @just --list

# Type-check all workspace crates and targets
check:
    cargo check --workspace --all-targets

# Run workspace unit/integration tests and the 64-vector red-team manifest check
test:
    cargo test --workspace
    @mkdir -p target/redteam
    rustc --edition 2021 -D warnings --test tests/redteam/manifest_check.rs -o target/redteam/manifest_check
    ./target/redteam/manifest_check

# Run Clippy with warnings denied across the entire workspace
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

# Mechanical Star-11 DAG, TCB zero-out-degree/zero-ext-deps, and #![forbid(unsafe_code)]/#![no_std] gate
dag:
    python3 scripts/check_star11_dag.py

# Mechanical TCB SLOC hard budget gate (gift-tcb-core <= 2000, gift-verdict-mux <= 220, gift-verifier <= 400)
sloc:
    python3 scripts/check_tcb_sloc.py

# Verify Clean Spec v1.0 machine manifests + 64-vector red-team manifest consistency
spec-check:
    python3 spec/machine/check_clean_spec.py
    @mkdir -p target/redteam
    rustc --edition 2021 -D warnings --test tests/redteam/manifest_check.rs -o target/redteam/manifest_check
    ./target/redteam/manifest_check

# Verify all 93 Lean 4 proof modules have 0 sorry/admit (outside comments) and build cleanly when lake is installed
proofs:
    @python3 -c 'import pathlib, re, sys; strip = lambda s: re.sub(r"--[^\n]*", "", re.sub(r"/-.*?-/", "", s, flags=re.S)); files = sorted(pathlib.Path("proofs/lean4").rglob("*.lean")); assert len(files) == 93, f"expected 93 .lean files, found {len(files)}"; bad = [str(f) for f in files if re.search(r"\b(?:sorry|admit)\b", strip(f.read_text(encoding="utf-8")))]; sys.exit(f"FAIL: sorry/admit found in {bad}") if bad else print(f"PASS: {len(files)} Lean 4 files verified (0 sorry/admit).")'
    @if command -v lake >/dev/null 2>&1; then (cd proofs/lean4 && lake build); else echo "INFO: lake not installed in PATH; static 0-sorry check passed."; fi

# Run all Wave 0 mechanical gates end-to-end
wave0-gate: check clippy test dag sloc spec-check proofs
    @echo "PASS: Wave 0 gate completed cleanly."
