# Gift Monorepo Unified Task Runner

set shell := ["bash", "-euo", "pipefail", "-c"]
set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

# Run fast zero-dependency static SSOT & hygiene checks
ssot:
    python3 scripts/check_ssot.py

# Regenerate SSOT projections in place
sync:
    python3 scripts/gen_ssot_projections.py

# Run the 5 core zero-dependency Python preflight gates (non-mutating)
gates:
    PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py

# Run core preflight gates plus optional legacy completeness & Pareto audits
gates-all:
    PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py --all

# Build full Rust 2024 workspace in release mode
build:
    cargo build --workspace --release --locked

# Install giftc CLI locally from workspace
install:
    cargo install --path crates/gift-cli --locked

# Run workspace benchmarks
bench:
    cargo bench --workspace --locked

# Configure repository git hooks (.githooks/pre-commit, pre-push)
setup-hooks:
    git config core.hooksPath .githooks
    chmod +x .githooks/pre-commit .githooks/pre-push

# Refresh auto-generated projections under docs/generated and verify SSOT lock
docs-sync:
    cargo run --locked -p gift-cli --bin giftc -- docs-sync . --out docs/generated
    cargo run --locked -p gift-cli --bin giftc -- docs-sync --verify-ssot .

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
    just gates
    bash scripts/verify_all.sh
