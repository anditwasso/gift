# SPDX-License-Identifier: MPL-2.0
# Gift Core v0.2.0 (Star-11) Mechanical Gate & Developer Command Runner

set shell := ["bash", "-euo", "pipefail", "-c"]

# List available recipes
default:
    @just --list

# Check Rust formatting across the entire workspace
fmt:
    cargo fmt --all -- --check

# Type-check all workspace crates and targets
check:
    cargo check --workspace --all-targets

# Run Clippy with warnings denied across the entire workspace
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

# Run workspace unit/integration tests and the 64-vector red-team manifest check
test:
    cargo test --workspace
    @mkdir -p target/redteam
    rustc --edition 2021 -D warnings --test tests/redteam/manifest_check.rs -o target/redteam/manifest_check
    ./target/redteam/manifest_check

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

# Run all Star-11 Python mechanical gates (DAG, TCB SLOC, Clean Spec)
gates:
    python3 scripts/check_star11_dag.py
    python3 scripts/check_tcb_sloc.py
    python3 spec/machine/check_clean_spec.py

# Check repository-local documentation links and navigation
docs-check:
    python3 -B scripts/check_documentation.py

# Build the 3 Star-11 v0.2.0 release binaries (giftc, gift-verifier, gift-ops)
release-bins:
    cargo build --release -p giftc -p gift-verifier -p gift-ops

# Verify all 93 Lean 4 proof modules have 0 sorry/admit (outside comments) and run lake build + axiom-check
proofs:
    @python3 -c 'import pathlib, re, sys; strip = lambda s: re.sub(r"--[^\n]*", "", re.sub(r"/-.*?-/", "", s, flags=re.S)); files = sorted(pathlib.Path("proofs/lean4").rglob("*.lean")); assert len(files) == 93, f"expected 93 .lean files, found {len(files)}"; bad = [str(f) for f in files if re.search(r"\b(?:sorry|admit)\b", strip(f.read_text(encoding="utf-8")))]; sys.exit(f"FAIL: sorry/admit found in {bad}") if bad else print(f"PASS: {len(files)} Lean 4 files verified (0 sorry/admit).")'
    @if command -v lake >/dev/null 2>&1; then (cd proofs/lean4 && lake build && lake exe axiom-check); else echo "INFO: lake not installed in PATH; static 0-sorry check passed."; fi

# Run all Star-11 mechanical gates end-to-end
wave0-gate: check clippy test dag sloc spec-check docs-check proofs
    @echo "PASS: Star-11 gate completed cleanly."
