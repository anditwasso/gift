> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/how-to/embed_gift_in_rust_cargo.md)

# How-To: Embed a Gift Kernel in an Existing Rust Cargo Project

This guide shows how to adopt Gift incrementally inside an existing Rust application with **zero runtime lock-in**. You author a pure domain kernel in `.gift`, check contracts and resolve any `decide` holes, eject it to a `#![no_std]`, `#![forbid(unsafe_code)]`, zero-dependency Rust 2024 crate, and import that crate into your existing Cargo workspace like any normal library.

If your team ever stops using Gift, the ejected Rust crate remains plain, human-readable Rust 2024 source with zero dependency on `giftc`, `gift-runtime`, or any Gift crate.

## Prerequisites

- An existing Rust Cargo project (Rust 2024 edition / toolchain compatible with [`rust-toolchain.toml`](../../rust-toolchain.toml)).
- A built `giftc` binary (and `gift-verifier` for independent Wall 2 certificate checks).
- A `.gift` domain module (this guide uses `ledger.gift` from the [5-Minute Quickstart](../tutorials/01_five_minute_quickstart.md)).

## Step 1: Check Contracts, Resolve `decide` Holes, and Eject the Three-Zone Workspace

Before ejecting, run `giftc check --llm-compact` to verify types, effects, Dual Taint boundaries, and contracts in a compact, machine-parsable stream (see [`llms-spec.txt`](../../llms-spec.txt)):

```sh
giftc check ledger.gift --llm-compact
```

If `ledger.gift` contains unresolved `decide` holes, resolve them before building or ejecting (production `giftc build` and `giftc eject` fail closed on unresolved holes). When constraints conflict, `giftc check` reports MARCO Minimal Unsatisfiable Subsets (MUS) and Minimal Correction Subsets (MCS) mapped to exact `GFTSPAN1` source ranges (`M|mus=[...]|mcs=[...]`), while unique holes can be auto-filled with `giftc fix --fill-decide ledger.gift`.

Once checks pass, eject a self-contained three-crate Rust 2024 workspace:

```sh
giftc eject ledger.gift -o crates/ledger-kernel
```

`giftc eject` produces the following deterministic layout:

```text
crates/ledger-kernel/
├── Cargo.toml                 # Workspace root (resolver = "3", release LTO profile)
├── core_domain/               # Zone A: #![no_std], #![forbid(unsafe_code)], 0 dependencies
│   ├── Cargo.toml
│   └── src/lib.rs             # Pure domain structs, functions, and #[repr(u8)] DomainError
├── app_workflow/              # Zone B: #![forbid(unsafe_code)], depends only on core_domain
│   ├── Cargo.toml
│   └── src/lib.rs             # Outcome4<T, DomainError>, Outcome4Tag, and workflow entrypoints
└── host_runtime/              # Zone C (ZoneC-Safe): #![forbid(unsafe_code)], std host wrapper
    ├── Cargo.toml
    └── src/main.rs            # Untrusted<T> ingress validation and catch_unwind panic firewall
```

> **Single-file alternative:** If you only want a single `.rs` module to include via `mod`, run `giftc build ledger.gift --target rust0 -o src/generated/ledger_core.rs`. Use `giftc eject` when you want clean crate boundaries (`core_domain` + `app_workflow`) enforced by Cargo.

## Step 2: Add `core_domain` (and `app_workflow`) to Your Existing `Cargo.toml`

You do **not** need to adopt `host_runtime/src/main.rs`—your existing Rust service acts as Zone C. Keep the Zone C boundary partitioned cleanly into two sub-layers:

- **`ZoneC-Safe`**: Safe Rust (`#![forbid(unsafe_code)]`) HTTP/RPC handlers, serialization adapters, `Untrusted<T>` input validators, and `std::panic::catch_unwind` panic firewalls.
- **`ZoneC-UnsafeFFI`**: Any `unsafe` C library, OS syscall, or raw hardware FFI shim, isolated strictly behind typed `port` adapters (or out-of-process / RLBox / Wasm-Det sandboxes) so raw pointers never cross into `app_workflow` or `core_domain`.

Add `core_domain` (and optionally `app_workflow` for `Outcome4`) as path dependencies in your service's `Cargo.toml`:

```toml
[dependencies]
core_domain = { path = "crates/ledger-kernel/core_domain" }
app_workflow = { path = "crates/ledger-kernel/app_workflow" }
```

Because `core_domain/Cargo.toml` has an empty `[dependencies]` table and `#![no_std]`, it adds **zero** transitive crates to your `Cargo.lock` and works equally well in `no_std` embedded firmware, WebAssembly, or Tokio/Axum backend services.

## Step 3: Call the Kernel Across a Clean Host and Taint Boundary

Validate external inputs at your `ZoneC-Safe` boundary, enforce Dual Taint separation, invoke the pure kernel (Zone A/B), and match exhaustively on the canonical 0-indexed `Outcome4` semilattice (`Ok(0) < Fail(1) < Cancel(2) < Halt(3)`):

```rust
use app_workflow::{Outcome4, run_domain_workflow};
use core_domain::DomainError;

/// Example ZoneC-Safe HTTP/RPC handler boundary in your existing Rust service.
pub fn handle_settlement_request() -> Result<i64, String> {
    match run_domain_workflow() {
        Outcome4::Ok(settled_balance) => Ok(settled_balance),
        Outcome4::Fail(err) => Err(map_domain_error(err)),
        Outcome4::Cancel(reason) => Err(format!("cancelled cleanly ({reason:?})")),
        Outcome4::Halt(fault) => Err(format!("contained deterministic halt ({fault:?})")),
    }
}

fn map_domain_error(err: DomainError) -> String {
    match err {
        DomainError::ArithmeticOverflow => "422 arithmetic overflow".to_string(),
        DomainError::DivisionByZero => "422 division by zero".to_string(),
        DomainError::InvalidInput => "400 invalid domain input".to_string(),
        DomainError::ContractViolation => "409 contract invariant violated".to_string(),
    }
}
```

### Boundary Guarantees and Dual Taint Discipline

- **Orthogonal `Outcome4` vs. `UnwindTier`**: `Outcome4` (`Ok`, `Fail`, `Cancel`, `Halt`) models runtime exit severity, whereas static unwind policy (`Strict`, `Iso`, `Adj`, `HostPanic`) is an orthogonal compile-time property of the frame and host panic firewall.
- **Dual Taint Lattice at Zone C**:
  - **Integrity (`Untrusted` vs. `Clean`)**: Treat all network, file, and FFI inputs as `Untrusted`; validate ranges, UTF-8, and wire tags at the `ZoneC-Safe` boundary before passing `Clean` values into `core_domain`.
  - **Confidentiality (`CryptoSecret` vs. `PrivacyPhi`)**: Keep cryptographic material (`CryptoSecret`) inside constant-time, zeroized `.expose_scoped` scopes with zero logging or persistence; handle regulated personal or health fields (`PrivacyPhi`) through explicit redaction and policy gates before telemetry or external export.
- **Zero unsafe and zero panics in `core_domain`**: `core_domain` enforces `#![forbid(unsafe_code)]`, returns `Result<T, DomainError>` with checked arithmetic, and emits compact `#[repr(u8)]` error enums implementing `core::fmt::Display` and `core::error::Error` without `std`.

## Step 4: Verify Zero Drift, Proof Tiers (`T0`–`T3`), and Causal Quadruples in CI

Add a CI step that checks zero ejection drift, runs Clippy, exports the `gift.causal_quadruple.v1` audit record ([`spec/causal_quadruple.schema.json`](../../spec/causal_quadruple.schema.json)), and validates the Wall 2 `GFC3-v1` certificate:

```sh
# 1. Compact static & contract check (fails closed on unresolved decide holes)
giftc check ledger.gift --llm-compact

# 2. Re-eject to a temporary directory and verify zero drift against checked-in Rust-0
giftc eject ledger.gift -o target/ci_eject_check
diff -ru crates/ledger-kernel/core_domain/src/lib.rs \
         target/ci_eject_check/core_domain/src/lib.rs

# 3. Enforce clean compilation and Clippy on the ejected kernel
cargo clippy --manifest-path crates/ledger-kernel/core_domain/Cargo.toml \
  --all-targets -- -D warnings

# 4. Export content-addressed causal quadruple (L0-L3 + GFTSPAN1 + MARCO MUS)
giftc inspect ledger.gift \
  --export-causal-quadruple target/ledger.causal.jsonl \
  --with-proofs --strict-span-audit

# 5. Verify the GFC3-v1 certificate with the isolated Wall 2 verifier
giftc verify ledger.gift --emit-gfc3 target/ledger.gfc3
gift-verifier --verify-gfc3 target/ledger.gfc3 --artifact ledger.gift
```

Track the assurance tier accurately in release manifests (see [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) and [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)):

| Proof Tier | Meaning for Your Embedded Crate |
| :--- | :--- |
| **`T0_UNPROVED`** | Unverified or trust-annotated code (e.g., `ZoneC-UnsafeFFI` adapters). |
| **`T1_RUNTIME_CHECKED`** | Exercised via unit/property/simulation tests and runtime assertions (`core_domain` checked arithmetic). |
| **`T2_WALL2_CERTIFIED`** | Independently attested by `gift-verifier` (`GFC3-v1` + Wall 2 micro-kernels) with hash-bound artifact receipts. |
| **`T3_LEAN4_EXTRACTED`** | Mechanized end-to-end Lean 4 extraction/refinement from source to emitted code (open work under [`GAP-V3-01`](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)). |

Because `giftc` orders symbols deterministically (`BTreeMap`/`BTreeSet`) and embeds no timestamps in generated Rust-0 files, `diff -ru` is byte-for-byte stable across machines.

## Step 5: Permanent Ejection (Exit Strategy)

To remove Gift completely from your repository at any point:

1. Delete `ledger.gift` and the `giftc` / `gift-verifier` CI steps.
2. Keep `crates/ledger-kernel/core_domain` (and `app_workflow` if used) as ordinary hand-maintained Rust crates in your workspace.

No shim crates, runtime libraries, or procedural macros remain to unwind.
