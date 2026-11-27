---
name: gift-compiler-tcb
description: Develop, refactor, and statically audit the 11-crate Rust 2024 Gift compiler, Wall 2 independent verifier (gift-verifier), register VM, 9 binary wire protocols, CLI (giftc), and LSP server under strict TCB and security invariants.
compatibility: Requires Python 3.10+ (stdlib only) and a Gift repository checkout containing Cargo.toml and crates/. Do not invoke cargo, rustc, lean, or lake.
allowed-tools: Read Write Edit Glob Grep Bash(PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-compiler-tcb/scripts/audit_rust_tcb.py*)
---

# Gift Compiler & TCB Engineering Skill (`gift-compiler-tcb`)

Maintain the 11-crate Rust 2024 compiler workspace, Wall 2 independent verifier, `gift-vm`, 9 binary wire contracts, `giftc` CLI, and `gift-lsp` without violating TCB purity, determinism, or single-spine wiring.

## When to Use

- Modifying or extending any of the 11 crates under `crates/` (`gift-v1-frontend`, `gift-verifier`, `gift-kernel-checker`, `gift-vm`, `gift-codec`, `gift-security`, `gift-numerics`, `gift-runtime-ledger`, `gift-ops`, `gift-client-wasm`, `gift-cli`).
- Changing single-spine compiler stages (Stage 0–6), `SystemSpecIR`, or `gift-lsp` handlers.
- Updating binary wire codecs (`GFC1`, `GFI1`, `GFTSPAN1`, `GFCBOR1\0`, `GFTREC01`, `GFCP`, `GFTAGL01`, `GFVM1`, `GFCAS2`) or security/DoS caps.
- Auditing Rust production code for `unsafe`, panics, `#[allow(...)]`, nondeterministic maps, non-crypto hashes, duplicate types, or orphan modules.

## Do NOT Use When

- Writing `.gift` user programs, `std/*.gift` libraries, or `tests/ui/fail/` fixtures — use `gift-author` instead.
- Authoring or auditing Lean 4 proofs under `proofs/lean4/` — use `gift-formal-proofs` instead.

## Procedural Workflow

### Step 1: Locate Crate & Spine Ownership

1. Consult `references/crate-dag-and-spine.md` to confirm crate boundaries and ensure zero cyclic dependencies.
2. Verify `crates/gift-verifier` keeps its minimal 3-dependency TCB boundary (`syn`, `sha2`, `blake3`) and never depends on `gift-v1-frontend`.
3. Route every new compiler capability through `crates/gift-v1-frontend/src/spine/spine_driver.rs` and `system_spec_ir.rs` — never leave unwired unit-test islands.

### Step 2: Enforce TCB, Wire & Security Invariants

1. **Zero Unsafe & Zero Panics**: Every crate root (`lib.rs`/`main.rs`) must declare `#![forbid(unsafe_code)]`. Production code must never use `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `unimplemented!()`, or `#[allow(...)]`.
2. **Strict Determinism**: Ban `HashMap` and `HashSet` in production code; use `BTreeMap`/`BTreeSet` or bounded deterministic tables. Ban non-cryptographic FNV-1a64 in security/wire paths; use `blake3` or `sha2` per `references/wire-and-security-invariants.md`.
3. **Wire & DoS Bounds**: Consult `references/wire-and-security-invariants.md` before touching any codec. Enforce magic bytes, nesting/byte caps (`MAX_GFC1_BYTES = 16 MiB`, `MAX_PARSE_DEPTH = 128`, `CORE_M0_MAX_STACK_BYTES = 16 KiB`), constant-time comparisons (`subtle`), and `Untrusted<T>` validation at Zone C boundaries.
4. **CLI & Diagnostics**: Register every new diagnostic code in `docs/spec/ref/diagnostics.json`, use canonical CLI exit codes (`0`/`1`/`2`), and preserve `GiftCliJsonEnvelope`.

### Step 3: Run Static TCB Audit Loop (Mandatory)

After any edit under `crates/`, run the static TCB auditor:

```bash
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-compiler-tcb/scripts/audit_rust_tcb.py
```

Inspect the structured JSON report:
- Eliminate every `unsafe_code`, `fnv1a64`, `missing_forbid_unsafe`, and `orphan_module` finding immediately.
- Eliminate `unwrap`/`expect`/`panic!`/`todo!`/`#[allow(...)]`/`HashMap`/`HashSet` in any production file you touched.
- Resolve unintended duplicate public struct/enum definitions across crates by consolidating into the owning crate.
- Re-run `audit_rust_tcb.py` until your modified scope is clean.

## Gotchas

- **Test vs. Production Scope**: `audit_rust_tcb.py` separates `#[cfg(test)]` blocks and `*_tests.rs` files from production code, but never smuggle production helpers inside test-only modules.
- **Wall 2 Index Primitive**: Only `core_m0::verified_index` is permitted for proof-erased indexing in `rust0_ast_verifier.rs`.
- **Wasm Size Budget**: `gift-client-wasm` is `no_std` with a `< 16 KiB` artifact budget — never pull `std` or heavy crates into it.
- **No Cargo/Rustc Execution**: Never invoke `cargo`, `rustc`, `lean`, or `lake` from this skill; use pure-Python static audits and preflight checks.
