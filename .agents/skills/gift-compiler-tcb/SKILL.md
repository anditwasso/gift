---
name: gift-compiler-tcb
description: Develop, refactor, and statically audit the 11-crate Rust 2024 Gift compiler, Wall 2 independent verifier (gift-verifier with {syn, sha2} pure SHA-256), register VM, binary wire protocols (GFC1 v2 22 opcodes, GFTSPAN2, etc.), CLI (giftc, incl. giftc evidence-gate), LSP server, and Lean-Rust golden vector bridge (tests/conformance/lean_rust_golden_vectors.json) under TRUST_BOUNDARY.md, OPEN_GAPS.md, docs/DOMAIN_OWNERSHIP.toml, ADR-072/ADR-074, and WS-01..WS-43 invariants.
compatibility: Requires Python 3.10+ (stdlib only) and a Gift repository checkout containing Cargo.toml and crates/. Do not invoke cargo, rustc, lean, or lake.
allowed-tools: Read Write Edit Glob Grep Bash(PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-compiler-tcb/scripts/audit_rust_tcb.py*)
---

# Gift Compiler & TCB Engineering Skill (`gift-compiler-tcb`)

Maintain the 11-crate Rust 2024 compiler workspace, Wall 2 independent verifier (`{syn, sha2}` pure SHA-256), `gift-vm`, binary wire contracts (`GFC1 v2` 22 opcodes, `GFTSPAN2`, etc.), `giftc` CLI (including `giftc evidence-gate`), `gift-lsp`, and `tests/conformance/lean_rust_golden_vectors.json` bridge verification without violating `TRUST_BOUNDARY.md`, `OPEN_GAPS.md`, `docs/DOMAIN_OWNERSHIP.toml` (Thin 3-View 12-domain sovereignty), `ADR-072`/`ADR-074`, single-spine wiring, `WS-01..WS-43` engineering standards, or the finalized **10-Pillar World-Optimal Standard** ([`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../docs/architecture/ARCHITECTURE_STANDARD.md) Sections 13–14: `L1`–`L7` Code Layout & Timeless Naming + 10-Pillar Constitution; `scripts/check_ssot.py` `28/28`, incl. `Check 25` and `Check 27–28`).

## When to Use

- Modifying or extending any of the 11 crates under `crates/` (`gift-v1-frontend`, `gift-verifier`, `gift-kernel-checker`, `gift-vm`, `gift-codec`, `gift-security`, `gift-numerics`, `gift-runtime-ledger`, `gift-ops`, `gift-client-wasm`, `gift-cli`).
- Changing single-spine compiler stages (Stage 0–6), `SystemSpecIR`, `ADR-072`/`ADR-074` frontend rules (P-1 `22 keywords`, `TRAP-1..7`), `giftc evidence-gate` (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`), or `gift-lsp` handlers.
- Updating binary wire codecs (`GFC1 v2` 22 opcodes, `GFI1`, `GFTSPAN2`, `GFCBOR1\0`, `GFTREC01`, `GFCP`, `GFTAGL01`, `GFVM1`, `GFCAS2`, `GSP2`), `tests/conformance/lean_rust_golden_vectors.json` bridge checks, or security/DoS caps.
- Auditing Rust production code for `unsafe`, panics, `#[allow(...)]`, nondeterministic maps, non-crypto hashes, duplicate types, orphan modules, or `WS-39..WS-43` compliance.

## Do NOT Use When

- Writing `.gift` user programs, `std/*.gift` libraries, or `tests/ui/fail/` fixtures — use `gift-author` instead.
- Authoring or auditing Lean 4 proofs under `proofs/lean4/` — use `gift-formal-proofs` instead.

## Procedural Workflow

### Step 1: Locate Crate & Spine Ownership

1. Consult `docs/DOMAIN_OWNERSHIP.toml`, `TRUST_BOUNDARY.md`, `OPEN_GAPS.md`, and `references/crate-dag-and-spine.md` to confirm domain/crate boundaries and ensure zero cyclic dependencies.
2. Verify `crates/gift-verifier` keeps its minimal 2-dependency Wall 2 TCB boundary (`{syn, sha2}`, pure SHA-256 — never add `blake3`, `serde`, `toml`, `num-bigint`, `tokio`, `clap`, or `gift-v1-frontend`). Do not impose arbitrary LOC caps on Wall 2 or compiler crates; enforce semantic TCB minimality per `TRUST_BOUNDARY.md`.
3. Route every new compiler capability through `crates/gift-v1-frontend/src/spine/stages/spine_driver/mod.rs` and `crates/gift-v1-frontend/src/spine/ir/system_spec_ir.rs` (and pass directories such as `spine/passes/rust0_pass/mod.rs`) — never leave unwired unit-test islands.
4. Follow `L1`–`L7` code layout & timeless naming ([`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../docs/architecture/ARCHITECTURE_STANDARD.md) Sections 13–14, enforced by `scripts/check_ssot.py` `Check 27–28`): split only along orthogonal change axes (`L1`, zero LOC caps), keep core domains isolated from optional `fuzzers/`/`diagrams/` (`L2`), isolate tests from prod dirs (`L3`), bound flat dir fan-out `<= 16` (`L4`), keep `mod.rs` thin routers with 100% path closure (`L5`), and ban `p1_`/`v27_`/`v1_` prefixes (`L7`).

### Step 2: Enforce TCB, Wire, Evidence-Gate & `WS-01..WS-43` Invariants

1. **Zero Unsafe & 11/11 Zero-Panic Crates**: All **11/11** workspace crates must declare `#![forbid(unsafe_code)]` and workspace zero-panic lints (`Check 25` in `scripts/check_ssot.py` `28/28`). Production code must never use `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `unimplemented!()`, or `#[allow(...)]`.
2. **Strict Determinism & Pure SHA-256 in Wall 2**: Ban `HashMap` and `HashSet` in production code; use `BTreeMap`/`BTreeSet` or bounded deterministic tables. Ban non-cryptographic FNV-1a64 in security/wire paths; use pure SHA-256 (`sha2`) in Wall 2 (`{syn, sha2}`) and canonical domain-separated SHA-256 wire/integrity paths per `TRUST_BOUNDARY.md` and `docs/spec/ref/wire_formats.schema.json`.
3. **Wire, Stack & DoS Bounds**: Consult `docs/spec/ref/wire_formats.schema.json` and `references/wire-and-security-invariants.md` before touching any codec. Enforce `GFC1 v2` (80B LE header, 22 proof opcodes, trailing domain-separated SHA-256, `MAX_GFC1_BYTES = 16 MiB`), `GFTSPAN2` (8-byte magic + domain-separated SHA-256), `MAX_PARSE_DEPTH = 128`, target-derived stack bound (`<= target.thread_stack_bytes / 4` configured via `gift.toml [limits.core_m0]`, never a hardcoded global stack redline), constant-time comparisons (`subtle`), and `Untrusted<T>` validation at Zone C boundaries.
4. **CLI, Sole Diagnostics Registry & Closed-Loop Evidence Gate**: Register every new diagnostic code solely in `docs/spec/ref/diagnostics.json` (never reference deleted legacy split diagnostic JSONs), enforce `ADR-072`/`ADR-074` (P-1 `22 keywords`, `TRAP-1..7`), use canonical CLI exit codes (`0`/`1`/`2`), preserve `GiftCliJsonEnvelope`, enforce the four-level evidence lattice (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`, anti-laundering `E-VER-PROOF-LAUNDERING`) via `giftc evidence-gate`, and keep Lean-Rust semantics synced with `tests/conformance/lean_rust_golden_vectors.json` on host CI.
5. **Engineering Hygiene & Build Standards (`WS-39..WS-43`, part of `WS-01..WS-43`)**:
   - **`WS-39` & `L7` (Timeless Naming Hygiene Ratchet)**: Never reintroduce `p1_`, `v1_`, `v27_`, `omega_` prefixes, version-suffixed modules (`_v24`, `_v27`, `_V29`), chronological wave/gate filenames (`wave_*_cmds.rs`, `gate[0-9]+_*.rs`), or legacy repository identifiers (`Check 16` & `Check 27–28` in `scripts/check_ssot.py` `28/28`).
   - **`WS-40` (Tiered Testing SLA)**: Respect tiered verification budgets — fast static checks (`just check`) must stay sub-second to `< 1.2s` wall time, while full workspace build/test/proof verification runs under `just verify` with heavy integration/fuzz/DST suites isolated from default fast paths.
   - **`WS-41` (Workspace MSRV Parity)**: Use the minimum Rust version declared by root `Cargo.toml`; keep `rust-toolchain.toml`, Clippy, Dev Container, CI and Rust-0 generated crate metadata aligned through `scripts/check_ssot.py` Check 35.
   - **`WS-42` (Container Single-Thread & Low-Resource Build Standard)**: In constrained containers or low-CPU/low-memory environments, bound host Rust builds/tests to single-threaded / low-resource profiles (`CARGO_BUILD_JOBS=1`, `--test-threads=1` under `just verify`) to prevent OOM or scheduler thrash; inside offline agent sandboxes, never invoke `cargo`, `rustc`, `lean`, or `lake` and always run pure-Python checks with `PYTHONDONTWRITEBYTECODE=1`.
   - **`WS-43` (Zero Junk Tests & Zero Performative Gates)**: Never retain or add performative gates or junk tests (such as blind `.is_err()`, bare `.contains()`, or tautological checks that assert file existence without semantic verification). Every gate and test must be falsifiable and assert a real invariant.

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
- **Wall 2 Index Primitive & Lean-Rust Bridge**: Only `core_m0::verified_index` is permitted in `rust0_ast_verifier.rs`; any IR, Wall 2 (`{syn, sha2}` pure SHA-256, `GFC1 v2` 22 opcodes), or VM semantic change must preserve `tests/conformance/lean_rust_golden_vectors.json` parity, update `OPEN_GAPS.md` if any gap remains, and pass `giftc evidence-gate` on host CI.
- **Wasm `no_std` Footprint**: `gift-client-wasm` is strictly `no_std` with a minimal footprint — never pull `std` or heavy crates into it.
- **MSRV Drift (`WS-41`)**: Do not copy a Rust version into compiler output or developer setup. Derive the Rust-0 emitter value from Cargo package metadata and keep exact toolchain pins aligned with root `rust-toolchain.toml` through Check 35.
- **No Cargo/Rustc Execution (`WS-42`)**: Never invoke `cargo`, `rustc`, `lean`, or `lake` from this skill; use pure-Python static audits with `PYTHONDONTWRITEBYTECODE=1`. Host/CI verification uses `just check` and `just verify`.
