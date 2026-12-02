> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/tutorials/01_five_minute_quickstart.md)

# 5-Minute Quickstart

By the end of this tutorial, you will build the Gift toolchain, complete a 60-second Time-to-First-Proof pass on the bundled showcase programs, write a verified `.gift` program from scratch using canonical 21-word syntax, verify a `GFC3-v1` certificate with the isolated Wall 2 verifier, and compile the program to native machine code, WebAssembly, and standalone Rust 2024 source.

## Prerequisites

- Git and the pinned Rust toolchain specified in [`rust-toolchain.toml`](../../rust-toolchain.toml) (`rustup show` installs it automatically inside the repository).

## Step 1: Build `giftc` and `gift-verifier`

Build the compiler (`giftc`) and the independent zero-dependency Wall 2 verifier (`gift-verifier`):

```sh
cargo build --locked -p giftc -p gift-verifier
./target/debug/giftc doctor
./target/debug/gift-verifier --self-test
```

`giftc doctor` runs in-memory smoke checks across all compiler and runtime subsystems. `gift-verifier --self-test` exercises the `#![no_std]` TCB certificate parser, all 12 micro-kernels, and the fail-closed verdict multiplexer.

> **Tip:** The commands below use `./target/debug/giftc` and `./target/debug/gift-verifier`. You can add `./target/debug` to your `PATH` or invoke them through `cargo run --locked -p giftc -- ...`.

## Step 2: 60-Second Time-to-First-Proof on Verified Showcases

Before writing your own file, run the four-command verification loop across the bundled showcase suite to confirm end-to-end health:

```sh
# Check canonical syntax, types, and contracts (standard + compact LLM-friendly output)
./target/debug/giftc check examples/v1_showcase/01_payment_ledger.gift
./target/debug/giftc check --llm-compact examples/v1_showcase/01_payment_ledger.gift

# Run three verified showcases deterministically (CapabilityGate::deny_all())
./target/debug/giftc run examples/v1_showcase/01_payment_ledger.gift       # exit=400
./target/debug/giftc run examples/v1_showcase/02_fib_compute.gift          # prints 42, exit=42
./target/debug/giftc run examples/v1_showcase/05_multifile_stdlib_app.gift # exit=57

# Emit and independently verify a GFC3-v1 certificate
./target/debug/giftc verify examples/v1_showcase/01_payment_ledger.gift \
  --emit-gfc3 target/showcase_ledger.gfc3
./target/debug/gift-verifier \
  --verify-gfc3 target/showcase_ledger.gfc3 \
  --artifact examples/v1_showcase/01_payment_ledger.gift
```

Notice what `05_multifile_stdlib_app.gift` demonstrates: `use std.core.math` and `use std.core.num` resolve real standard-library modules with reachability-based dead-function pruning, computing `gcd(84, 36) = 12`, `abs(-15) = 15`, `clamp(27, 10, 40) = 27`, `checked_div(120, 4) = 30`, and `saturating_add(27, 30, [0, 100]) = 57`.

## Step 3: Write Your First Gift Program

Create a file named `ledger.gift` using Gift's canonical **21-keyword** LL(1) syntax (no `@` attributes, no `;` semicolons, no `/* */` block comments):

```gift
//! Double-entry transfer kernel (Zone A: pure total arithmetic).

/// Wire-stable ledger record with explicit field tags.
type Ledger {
  #1 from_bal: I64
  #2 to_bal: I64
  #3 total: I64
}

/// Transfers `amount` from `from_bal` to `to_bal` while conserving `total`.
fn transfer(ledger: Ledger, amount: I64) -> Ledger {
  always positive_amount: amount >= 0
  always sufficient_funds: ledger.from_bal >= amount
  never negative_source: ledger.from_bal - amount < 0

  bind next = Ledger {
    from_bal: ledger.from_bal - amount,
    to_bal: ledger.to_bal + amount,
    total: ledger.total
  }

  keep conservation: next.from_bal + next.to_bal == next.total
  next
}

/// Entry point returning the settled recipient balance (400).
fn main() -> I64 {
  bind initial = Ledger {
    from_bal: 1000,
    to_bal: 250,
    total: 1250
  }
  bind settled = transfer(initial, 150)
  print_i64(settled.to_bal)
  settled.to_bal
}
```

### Line-by-Line Breakdown

1. **`//!` and `///` doc comments**: Module and item documentation are first-class syntax extracted by `giftc doc`. Block comments (`/* ... */`) are disallowed (`E-LEX-NO-BLOCK-COMMENT`).
2. **`type Ledger { #1 from_bal: I64 ... }`**: Every struct field carries an explicit numeric wire tag (`#1`, `#2`, `#3`). Wire layout is fixed at declaration time rather than tied to field names, and statements never use trailing semicolons (`E-LEX-NO-SEMI`).
3. **`always`, `never`, and `keep`**: Inline specification clauses are part of the frozen 21-keyword grammar:
   - `always <label>: <expr>` declares a precondition that callers must satisfy.
   - `never <label>: <expr>` declares a forbidden state that must be unreachable.
   - `keep <label>: <expr>` declares a postcondition or conservation invariant that must hold after the transition.
4. **`bind next = ...`**: Immutable value bindings use `bind` (there is no `let`, `mut`, or `null`). Value semantics ensure `ledger` is never silently aliased or mutated in place.
5. **Implicit return (`next` / `settled.to_bal`)**: The final expression in a function body is its return value.

## Step 4: Check, Format, and Run Deterministically

Run the static frontend (lexer, LL(1) parser, IR lowering, type checker, memory/effect checks) in both human-readable and compact machine-readable modes:

```sh
./target/debug/giftc check ledger.gift
./target/debug/giftc check --llm-compact ledger.gift
./target/debug/giftc fmt ledger.gift --check
./target/debug/giftc run ledger.gift
```

Expected VM output:

```text
400
exit=400
steps=<deterministic step count>
```

`giftc run` starts with `CapabilityGate::deny_all()`. Because `ledger.gift` is pure Zone A computation, it requires zero `--allow-*` flags and produces the exact same `exit` value and `steps` count on every machine.

## Step 5: Emit and Independently Verify a `GFC3-v1` Certificate

Gift splits compilation (**Wall 1**, untrusted) from verification (**Wall 2**, isolated TCB). Emit a `GFC3-v1` certificate bound to the SHA-256 digest of `ledger.gift` and verify it with `gift-verifier`:

```sh
./target/debug/giftc verify ledger.gift --emit-gfc3 target/ledger.gfc3
./target/debug/gift-verifier \
  --verify-gfc3 target/ledger.gfc3 \
  --artifact ledger.gift
```

To confirm fail-closed behavior, flip one byte in `ledger.gift` (or `target/ledger.gfc3`) and re-run `gift-verifier`: it rejects the mismatch immediately with a non-zero exit code.

> **Verification Scope Note:** In `v0.2.0`, `giftc verify` emits a valid `GFC3-v1` certificate bound to `sha256(src)` and exercises Gate 1 in `gift-verifier`. Full lowering of arbitrary `always`/`never`/`keep` obligations across Wall 2 Gates 2–4 is tracked in [`OPEN_GAPS.md`](../../OPEN_GAPS.md).

## Step 6: Compile to Native, WebAssembly, or Standalone Rust-0

From the same `.gift` source, emit any supported target and inspect the lowered SSA IR:

```sh
# Native executable via Cranelift AOT
./target/debug/giftc build ledger.gift --target cranelift-exe -o target/ledger_bin
./target/debug/ledger_bin

# WebAssembly (Wasm32 1.0) with differential VM verification
./target/debug/giftc build ledger.gift --target wasm -o target/ledger.wasm --verify-diff

# Standalone #![no_std] Rust 2024 source
./target/debug/giftc build ledger.gift --target rust0 -o target/ledger_rust0.rs

# Inspect lowered UpqNode IR and optimizer summary
./target/debug/giftc inspect ledger.gift
```

## Next Steps

- Build a panic-free state machine with `Outcome4` and catch an injected conservation bug in [Tutorial 02: Your First Verified State Machine](02_your_first_verified_state_machine.md).
- Embed Gift's `#![no_std]` Rust-0 output into an existing Cargo service with zero lock-in in [How-To: Embed Gift in an Existing Rust Cargo Project](../how-to/embed_gift_in_rust_cargo.md).
- Explore domain blueprints across all 10 computing industries (`D01`–`D10`) in the [Domain Architecture Atlas](../domains/README.md).
- Browse all CLI flags and 12 build targets in the [CLI Reference](../reference/CLI_REFERENCE.md).
