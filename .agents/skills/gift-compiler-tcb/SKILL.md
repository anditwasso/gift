---
name: gift-compiler-tcb
description: Develop, refactor, and statically audit the 11-crate Rust 2024 Gift compiler, Wall 2 independent verifier (gift-verifier), register VM, 9 binary wire protocols, CLI (giftc, incl. giftc evidence-gate), LSP server, and Lean-Rust golden vector bridge (tests/conformance/lean_rust_golden_vectors.json) under strict TCB, security, and WS-01..WS-43 engineering invariants.
compatibility: Requires Python 3.10+ (stdlib only) and a Gift repository checkout containing Cargo.toml and crates/. Do not invoke cargo, rustc, lean, or lake.
allowed-tools: Read Write Edit Glob Grep Bash(PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-compiler-tcb/scripts/audit_rust_tcb.py*)
---

# Gift Compiler & TCB Engineering Skill (`gift-compiler-tcb`)

Maintain the 11-crate Rust 2024 compiler workspace, Wall 2 independent verifier, `gift-vm`, 9 binary wire contracts, `giftc` CLI (including `giftc evidence-gate`), `gift-lsp`, and `tests/conformance/lean_rust_golden_vectors.json` bridge verification without violating TCB purity, determinism, single-spine wiring, or `WS-01..WS-43` engineering standards.

## When to Use

- Modifying or extending any of the 11 crates under `crates/` (`gift-v1-frontend`, `gift-verifier`, `gift-kernel-checker`, `gift-vm`, `gift-codec`, `gift-security`, `gift-numerics`, `gift-runtime-ledger`, `gift-ops`, `gift-client-wasm`, `gift-cli`).
- Changing single-spine compiler stages (Stage 0–6), `SystemSpecIR`, `giftc evidence-gate` (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`), or `gift-lsp` handlers.
- Updating binary wire codecs (`GFC1`, `GFI1`, `GFTSPAN1`, `GFCBOR1\0`, `GFTREC01`, `GFCP`, `GFTAGL01`, `GFVM1`, `GFCAS2`), `tests/conformance/lean_rust_golden_vectors.json` bridge checks, or security/DoS caps.
- Auditing Rust production code for `unsafe`, panics, `#[allow(...)]`, nondeterministic maps, non-crypto hashes, duplicate types, orphan modules, or `WS-39..WS-43` compliance.

## Do NOT Use When

- Writing `.gift` user programs, `std/*.gift` libraries, or `tests/ui/fail/` fixtures — use `gift-author` instead.
- Authoring or auditing Lean 4 proofs under `proofs/lean4/` — use `gift-formal-proofs` instead.

## Procedural Workflow

### Step 1: Locate Crate & Spine Ownership

1. Consult `references/crate-dag-and-spine.md` to confirm crate boundaries and ensure zero cyclic dependencies.
2. Verify `crates/gift-verifier` keeps its minimal 3-dependency TCB boundary (`syn`, `sha2`, `blake3`) and never depends on `gift-v1-frontend`.
3. Route every new compiler capability through `crates/gift-v1-frontend/src/spine/spine_driver.rs` and `system_spec_ir.rs` — never leave unwired unit-test islands.

### Step 2: Enforce TCB, Wire, Evidence-Gate & `WS-01..WS-43` Invariants

1. **Zero Unsafe & Zero Panics**: Every crate root (`lib.rs`/`main.rs`) must declare `#![forbid(unsafe_code)]`. Production code must never use `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `unimplemented!()`, or `#[allow(...)]`.
2. **Strict Determinism**: Ban `HashMap` and `HashSet` in production code; use `BTreeMap`/`BTreeSet` or bounded deterministic tables. Ban non-cryptographic FNV-1a64 in security/wire paths; use `blake3` or `sha2` per `references/wire-and-security-invariants.md`.
3. **Wire & DoS Bounds**: Consult `references/wire-and-security-invariants.md` before touching any codec. Enforce magic bytes, nesting/byte caps (`MAX_GFC1_BYTES = 16 MiB`, `MAX_PARSE_DEPTH = 128`, `CORE_M0_MAX_STACK_BYTES = 16 KiB`), constant-time comparisons (`subtle`), and `Untrusted<T>` validation at Zone C boundaries.
4. **CLI, Diagnostics & Closed-Loop Evidence Gate**: Register every new diagnostic code in `docs/spec/ref/diagnostics.json`, use canonical CLI exit codes (`0`/`1`/`2`), preserve `GiftCliJsonEnvelope`, enforce the four-level evidence lattice (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`, anti-laundering `E-VER-PROOF-LAUNDERING`) via `giftc evidence-gate`, and keep Lean-Rust semantics synced with `tests/conformance/lean_rust_golden_vectors.json` on host CI.
5. **Engineering Hygiene & Build Standards (`WS-39..WS-43`, part of `WS-01..WS-43`)**:
   - **`WS-39` (Naming Hygiene Ratchet)**: Never reintroduce version-suffixed modules (`_v24`, `_v27`, `_V29`), chronological wave/gate filenames (`wave_*_cmds.rs`, `gate[0-9]+_*.rs`), or legacy repository identifiers; naming hygiene is a strict one-way ratchet.
   - **`WS-40` (Tiered Testing SLA)**: Respect tiered verification budgets — pure-Python Core Hard Gates (`scripts/preflight.py`) must stay fast (`< 1.2s` wall time), fast unit/invariant checks run per edit on host CI, and heavy integration/fuzz/DST suites remain isolated from default fast preflight paths.
   - **`WS-41` (MSRV 1.85 Compatibility — Ban `&& let`)**: Strictly maintain Rust 2024 / MSRV `1.85` syntax compatibility; never use `if let ... && let ...` let-chains (stabilized only in Rust 1.88+) or other post-1.85 syntax features in `crates/`.
   - **`WS-42` (Container Single-Thread & Low-Resource Build Standard)**: In constrained containers or low-CPU/low-memory environments, bound host Rust builds/tests to single-threaded / low-resource profiles (`CARGO_BUILD_JOBS=1`, `--test-threads=1`) to prevent OOM or scheduler thrash; inside offline agent sandboxes, never invoke `cargo`, `rustc`, `lean`, or `lake` and always run pure-Python checks with `PYTHONDONTWRITEBYTECODE=1`.
   - **`WS-43` (Zero Junk Tests & Zero Performative Gates)**: Never retain or add performative gates or junk tests (such as blind `.is_err()`, bare `.contains()`, or tautological checks that assert file existence without semantic verification). Every gate and test must be falsifiable and assert a real invariant; deprecated legacy audits must stay isolated behind `--all`.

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
- **Wall 2 Index Primitive & Lean-Rust Bridge**: Only `core_m0::verified_index` is permitted in `rust0_ast_verifier.rs`; any IR, Wall 2, or VM semantic change must preserve `tests/conformance/lean_rust_golden_vectors.json` parity and pass `giftc evidence-gate` on host CI.
- **Wasm Size Budget**: `gift-client-wasm` is `no_std` with a `< 16 KiB` artifact budget — never pull `std` or heavy crates into it.
- **MSRV 1.85 Let-Chain Trap (`WS-41`)**: Even under `edition = "2024"`, `if let Some(a) = x && let Some(b) = y` fails on Rust `1.85`; use nested `if let` or `match (x, y)` instead.
- **No Cargo/Rustc Execution (`WS-42`)**: Never invoke `cargo`, `rustc`, `lean`, or `lake` from this skill; use pure-Python static audits and preflight checks with `PYTHONDONTWRITEBYTECODE=1`.
