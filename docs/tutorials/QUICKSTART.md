> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/tutorials/QUICKSTART.md)

# 60-Second Time-to-First-Proof Quickstart

This quickstart takes you from a clean checkout to your first independently verified `GFC3-v1` certificate in 60 seconds. You will build the compiler (`giftc`) and isolated Wall 2 verifier (`gift-verifier`), run the real showcase suite (`01_payment_ledger.gift`, `02_fib_compute.gift`, and `05_multifile_stdlib_app.gift`), inspect compact machine-readable diagnostics (`--llm-compact`), and verify cryptographic certificate binding fail-closed.

## 1. Build the Toolchain

From the repository root (using the pinned toolchain in [`rust-toolchain.toml`](../../rust-toolchain.toml)):

```sh
cargo build --locked -p giftc -p gift-verifier
./target/debug/giftc doctor
./target/debug/gift-verifier --self-test
```

`giftc doctor` runs in-memory checks across all compiler, verification, codegen, runtime, and LSP subsystems. `gift-verifier --self-test` exercises the zero-dependency `#![no_std]` Wall 2 verifier, all 12 micro-kernels, and the fail-closed verdict multiplexer.

## 2. 60-Second Time-to-First-Proof Flow

Run static checking, compact diagnostic output, deterministic VM execution, and independent Wall 2 certificate verification across three canonical [Clean Spec v1.0](../../spec/README.md) showcase programs:

```sh
# 1. Static type, zone, and contract check on the Zone A payment ledger
./target/debug/giftc check examples/v1_showcase/01_payment_ledger.gift

# 2. Emit compact, token-efficient diagnostics for CI or AI-assisted workflows
./target/debug/giftc check --llm-compact examples/v1_showcase/01_payment_ledger.gift

# 3. Execute deterministically with CapabilityGate::deny_all()
./target/debug/giftc run examples/v1_showcase/01_payment_ledger.gift
./target/debug/giftc run examples/v1_showcase/02_fib_compute.gift
./target/debug/giftc run examples/v1_showcase/05_multifile_stdlib_app.gift

# 4. Emit a GFC3-v1 certificate (Wall 1) and verify it independently (Wall 2)
./target/debug/giftc verify examples/v1_showcase/01_payment_ledger.gift \
  --emit-gfc3 target/ledger.gfc3
./target/debug/gift-verifier \
  --verify-gfc3 target/ledger.gfc3 \
  --artifact examples/v1_showcase/01_payment_ledger.gift
```

### Verified Showcase Outputs

| Showcase Program | Demonstrated Capability | Deterministic VM Output |
| :--- | :--- | :--- |
| [`01_payment_ledger.gift`](../../examples/v1_showcase/01_payment_ledger.gift) | Zone A double-entry ledger with `#1`..`#3` wire tags and `always`/`never`/`keep` contracts | `exit=400` (`settled.to_bal`) |
| [`02_fib_compute.gift`](../../examples/v1_showcase/02_fib_compute.gift) | Zone B deterministic compute (`fib(8) + fib(8)`) with `print_i64` output | prints `42`, `exit=42` |
| [`05_multifile_stdlib_app.gift`](../../examples/v1_showcase/05_multifile_stdlib_app.gift) | Multi-file `use std.core.math` and `use std.core.num` linking with dead-function pruning | `exit=57` |

Every showcase uses Gift's frozen **21-keyword** LL(1) syntax: zero `@` attributes, zero `;` semicolons, and zero `/* */` block comments.

## 3. Inspect IR, Emit Targets, and Run Differential Checks

Inspect the lowered 16-byte `UpqNode` SSA IR and optimizer summary:

```sh
./target/debug/giftc inspect examples/v1_showcase/02_fib_compute.gift
```

Compile the same source to WebAssembly (with pre-/post-optimization VM differential checking) or standalone `#![no_std]` Rust 2024:

```sh
./target/debug/giftc build examples/v1_showcase/02_fib_compute.gift \
  --target wasm -o target/fib.wasm --verify-diff
./target/debug/giftc build examples/v1_showcase/02_fib_compute.gift \
  --target rust0 -o target/fib_rust0.rs
```

> **Verification Scope Note:** In `v0.2.0`, `giftc verify` emits a `GFC3-v1` certificate bound to `sha256(source)` and exercises Gate 1 in `gift-verifier`. Full arbitrary-contract obligation lowering across Wall 2 Gates 2–4 is tracked in [`OPEN_GAPS.md`](../../OPEN_GAPS.md).

## 4. Next Steps

- Author a verified program from scratch in [Tutorial 01: 5-Minute Quickstart](01_five_minute_quickstart.md).
- Build a panic-free `Outcome4` state machine and catch an injected conservation bug in [Tutorial 02: Your First Verified State Machine](02_your_first_verified_state_machine.md).
- Embed Gift's `#![no_std]` Rust-0 kernel inside an existing Cargo workspace in [How-To: Embed Gift in an Existing Rust Cargo Project](../how-to/embed_gift_in_rust_cargo.md).
- Explore production architectures across all 10 computing industries (`D01`–`D10`) in the [Domain Architecture Atlas](../domains/README.md).
- Browse all CLI subcommands, flags, and 12 build targets in the [CLI Reference](../reference/CLI_REFERENCE.md) and [Toolchain Reference](../reference/TOOLCHAIN.md).
