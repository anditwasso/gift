# Gift Monorepo Unified Task Runner

set shell := ["bash", "-euo", "pipefail", "-c"]
set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

# ==============================================================================
# Primary Human Entrypoints (the only two commands you need day-to-day)
# ==============================================================================

# Daily fast check (<1 min): core preflight + rustfmt + workspace fast tests
check *args:
    bash scripts/verify_all.sh --fast {{args}}

# Full pre-merge / release gate: core preflight + fmt/clippy + all tests + Wasm budget + SSOT + Lean 4
verify *args:
    bash scripts/verify_all.sh --full {{args}}

# ==============================================================================
# Fine-Grained Helpers (targeted checks, sync, build, and debugging)
# ==============================================================================

# Run zero-dependency Python preflight gates directly (pass --all or --serial as needed)
preflight *args:
    PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py {{args}}

# Run fast zero-dependency static SSOT & hygiene checks
ssot:
    python3 scripts/check_ssot.py

# Regenerate SSOT projections in place
sync:
    python3 scripts/gen_ssot_projections.py

# Alias for core preflight gates (non-mutating)
gates:
    PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py

# Run core preflight gates plus optional legacy completeness & Pareto audits
gates-all:
    PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py --all

# Refresh auto-generated projections under docs/generated and verify SSOT lock
docs-sync:
    cargo run --locked -p gift-cli --bin giftc -- docs-sync . --out docs/generated
    cargo run --locked -p gift-cli --bin giftc -- docs-sync --verify-ssot .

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

# Run serial Rust workspace tests (safe for constrained containers)
test-serial:
    CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 cargo test --workspace --locked --jobs 1 -- --test-threads=1

# Run full Rust workspace tests
test:
    cargo test --workspace --locked

# Tier 0 (<5s): pure in-memory unit tests (0 live rustc subprocesses)
test-t0 *args:
    python3 -B scripts/test_fast.py --tier 0 {{args}}

# Tier 1 (<15s): crate-scoped clippy + lib unit tests (pass --crate <name>)
test-t1 *args:
    python3 -B scripts/test_fast.py --tier 1 {{args}}

# Tier 2 (~30-45s): workspace lib + fast integration tests
test-t2 *args:
    python3 -B scripts/test_fast.py --tier 2 {{args}}

# Tier 3 (CI/pre-release): full workspace + --ignored differential & fuzz tests
test-t3 *args:
    python3 -B scripts/test_fast.py --tier 3 {{args}}

# SOTA Wheels parity: test ciborium, rust_decimal, subtle, and jsonwebtoken bridges
test-sota-wheels *args:
    python3 -B scripts/test_fast.py --sota-wheels {{args}}

# Run clippy & rustfmt checks
lint:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets --locked -- -D warnings

# Run supply-chain license, ban, source & advisory audit (cargo-deny)
audit:
    @if command -v cargo-deny >/dev/null 2>&1; then \
        cargo deny check; \
    else \
        echo "cargo-deny not installed; install with: cargo install --locked cargo-deny"; \
    fi

# Run Lean 4.36.0 zero-sorry check & Lake axiom audit
proofs:
    bash scripts/verify_lean_zero_sorry.sh
