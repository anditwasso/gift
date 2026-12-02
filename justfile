# SPDX-License-Identifier: MPL-2.0
# Gift Core v0.2.0 (Gift Workspace) Mechanical Gate & Developer Command Runner

set shell := ["bash", "-euo", "pipefail", "-c"]
set windows-shell := ["powershell.exe", "-NoProfile", "-Command"]

python := if os() == "windows" { "python" } else { "python3" }
redteam_binary := if os() == "windows" { "./target/redteam/manifest_check.exe" } else { "./target/redteam/manifest_check" }
invoke := if os() == "windows" { "&" } else { "" }

# List available recipes
default:
    @{{invoke}} "{{just_executable()}}" --list

# Check Rust formatting across the entire workspace
fmt:
    cargo fmt --all -- --check

# Type-check all workspace crates and targets
check:
    cargo check --locked --workspace --all-targets

# Run Clippy with warnings denied across the entire workspace
clippy:
    cargo clippy --locked --workspace --all-targets -- -D warnings

# Run workspace unit/integration tests and the 64-vector red-team manifest check
test: workspace-test redteam

workspace-test:
    cargo test --locked --workspace

redteam:
    {{python}} -B -c "from pathlib import Path; Path('target/redteam').mkdir(parents=True, exist_ok=True)"
    rustc --edition 2021 -D warnings --test tests/redteam/manifest_check.rs -o {{redteam_binary}}
    {{redteam_binary}}

# Mechanical workspace DAG, TCB zero-out-degree/zero-ext-deps, and #![forbid(unsafe_code)]/#![no_std] gate
dag:
    {{python}} -B scripts/check_star11_dag.py

# Mechanical TCB SLOC hard budget gate (gift-tcb-core <= 2000, gift-verdict-mux <= 220, gift-verifier <= 400)
sloc:
    {{python}} -B scripts/check_tcb_sloc.py

# Verify Clean Spec v1.0 machine manifests + 64-vector red-team manifest consistency
spec-check: clean-spec redteam

clean-spec:
    {{python}} -B spec/machine/check_clean_spec.py

# Run all Gift Workspace Python mechanical gates (DAG, TCB SLOC, Clean Spec)
gates: dag sloc clean-spec

# Regenerate deterministic documentation snapshots (docs/generated/SYSTEM_SNAPSHOT.md, proofs/THEOREM_INDEX.md)
docs-sync:
    {{python}} -B scripts/sync_docs.py

# Check repository-local documentation links, registry, CLI parity, sync freshness, and navigation
docs-check:
    {{python}} -B scripts/test_check_documentation.py
    {{python}} -B scripts/check_documentation.py

# Build the 3 Core Release v0.2.0 binaries (giftc, gift-verifier, gift-ops)
release-bins:
    cargo build --locked --release -p giftc -p gift-verifier -p gift-ops

# Run the Lean kernel build and axiom audit using the proof directory's toolchain
[working-directory('proofs/lean4')]
proofs:
    lake build
    lake exe axiom-check

# Run all Gift Workspace mechanical gates end-to-end
preflight-gate: check clippy test dag sloc spec-check docs-check proofs
