# Gift Monorepo Unified Task Runner

set shell := ["bash", "-euo", "pipefail", "-c"]

# Run fast zero-dependency static SSOT & hygiene checks
ssot:
    python3 scripts/check_ssot.py

# Run serial Rust workspace tests (safe for constrained containers)
test-serial:
    CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 cargo test --workspace --locked --jobs 1 -- --test-threads=1

# Run full Rust workspace tests
test:
    cargo test --workspace --locked

# Run clippy & rustfmt checks
lint:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets --locked -- -D warnings

# Run Lean 4.36.0 zero-sorry check & Lake axiom audit
proofs:
    bash scripts/verify_lean_zero_sorry.sh

# Run full repository verification pipeline
verify:
    bash scripts/verify_all.sh
