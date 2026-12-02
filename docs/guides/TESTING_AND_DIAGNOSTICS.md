> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/guides/TESTING_AND_DIAGNOSTICS.md)

# Testing, Diagnostics, Simulation & IDE Workflow Guide

This guide covers developer validation workflows, Clean Spec v1.0 diagnostic family repairs (`98` codes across `spec/machine/diagnostics_v1.json`), deterministic `GFTREC01` simulation replay, `giftc inspect` analysis, and editor/agent integration (`lsp` / `mcp`).

## 1. Repository Gates by Change Scope

All repository-wide mechanical gates (`just docs-sync`, `just docs-check`, `verify_v02_world_standard.py`, `just dag`, `just sloc`, `just spec-check`, `just gates`, `just proofs`) are indexed cleanly in one authoritative trigger matrix: [**`scripts/README.md`**](../../scripts/README.md#verification-commands).

> On ARM64 hosts, pass `--features gift-codegen/cranelift-cross` when running `cargo test --workspace` ([`ci.yml`](../../.github/workflows/ci.yml)).

---

## 2. Clean Spec v1.0 Diagnostic Family & Minimal Repair Playbook

With the default `industrial-cli` feature enabled, `giftc` renders source spans with `miette`. Always resolve codes against [`spec/machine/diagnostics_v1.json`](../../spec/machine/diagnostics_v1.json) (`95` errors + `3` warnings) or, for emitter-specific rules outside the Clean Spec registry, the emitting crate (e.g., [Rust-0 audit rules](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-audit-rules)).

| Diagnostic Prefix Family | Emitting Subsystem(s) | Typical Root Cause | Minimal Authoritative Repair |
| :--- | :--- | :--- | :--- |
| **`E-LEX-*`** (`BIDI`, `CR`, `DOUBLE_UNDERSCORE`, `NO_AT`, `NO_SEMI`, `NO_BLOCK_COMMENT`, `NO_OPT_CHAIN`) | `gift-syntax` (lexer) | Invisible Unicode Bidi control chars (`U+061C`, `U+200E..F`, `U+202A..E`, `U+2066..9`), bare `\r`, `__*` names, `@`, `;`, `/* */`, or `?.`. | Normalize to LF, strip Bidi codepoints, rename `__*` to single `_` private names, replace `;`/`?.`/`/* */` with newline ASI, `?`/`??`/`match`, and `//`. |
| **`E-SYN-*`** (`LOOP_CTRL_OUTSIDE`, `WILDCARD_IMPORT`, `NO_UNSAFE`, `NO_MACRO`, `CHAIN_ASSIGN`, `UNMATCHED_DELIM`) | `gift-syntax` (parser / ASI) | `break`/`continue` outside `for` loop, `bind a.*`, `unsafe`, macro syntax, `a = b = c`, or nesting `> 256`. | Keep loop control inside `for`, use explicit `bind` item lists, route host FFI via `port`, expand chained comparisons/assignments. |
| **`E-TYP-*` / `E-VIS-*` / `E-COH-*` / `E-ABI-*` / `E-LAY-*`** | `gift-typeck` | Unannotated ambiguous expression, polymorphic recursion (`HB-04`), private type leaked in public signature, orphan `give`, `Secret<T>` or ZST linear across `GFABI1`. | Add explicit signature contracts at module/`port` boundaries, avoid private types in public exports, keep `Secret<T>` inside Zone A/B boundaries. |
| **`E-MEM-*`** (`MOVE_WHILE_BORROWED`, `DISJOINT_FAIL`, `LINEAR_EARLY_EXIT`, `LOOP_BORROW_CONFLICT`, `VIEW_ESCAPE`) | `gift-mem` (`PlaceTrie`, NLL, Perceus) | Moving/mutating a value under active borrow, unconsumed `BufLease` on `?`/`break`, or returning a `FrozenView` past scope. | Consume linear handles along every early-exit branch, split projection fields, or return owned values instead of scoped views. |
| **`E-EFF-*` / `E-ZONE-*` / `E-CAP-*` / `E-PORT-*` / `E-TIME-*`** | `gift-effect`, `gift-typeck`, `gift-runtime` | Ambient wall-clock in `within`, illegal `Zone A <-> Zone C` call, `ptr2int` outside Zone C, missing `--allow-*` capability, or CPS suspend inside non-CPS frame. | Pass explicit `port` capabilities into Zone B/C, grant `--allow-{net,fs,clock,env,ai}` on `giftc run`, keep Zone A pure and bounded. |
| **`E-DECIDE-*` / `E-VER-*` / `E-GFC3-*` / `E-TCB-*` / `E-MUX-*`** | `gift-verify`, `gift-tcb-core`, `gift-verdict-mux` | Solver budget exhaustion (`QF_NIA` / nonlinear bounds), malformed/overlong varint or VC hash mismatch in `GFC3-v1`, or attempted proof laundering. | Tighten linear/interval guards (`always`/`check`), re-bind `--emit-gfc3` to exact source/artifact digest, or use explicit `decide("reason")` (downgrades to `Trust`). |
| **`W-DECIDE-*` / `W-MEM-*` / `W-SEC-*`** | `gift-verify`, `gift-mem`, `gift-effect` | Ambiguous non-strict `decide`, adjacent mutable fields risking false sharing, or secret-dependent termination channel. | Narrow domain bounds, separate mutable fields across cache lines, and keep secret loops constant-bound. |

### Historical Diagnostic Crosswalk Discipline

For legacy bug reports or predecessor-workspace migration tickets, look up the imported association in [`spec/machine/repo_fused/repo_diagnostics_crosswalk.json`](../../spec/machine/repo_fused/repo_diagnostics_crosswalk.json), then verify the actual emitting predicate and source span in the current crate before acting. Known predicate shifts (such as historical Bidi vs chain assignment, capability budget vs missing codec, and stack overflow vs atomic-zone ordering) are tracked in [`OPEN_GAPS.md`](../../OPEN_GAPS.md#historical-requirement-routing).

---

## 3. Local Self-Checks, Simulation & Inspection Workflows

Run these `giftc` subcommands directly against any `.gift` module (exact flag reference in [CLI_REFERENCE.md](../reference/CLI_REFERENCE.md#giftc-commands)):

```sh
# 1. Verify all 9 linked subsystems + UpqNode (16B) + embedded std (58 modules)
cargo run --locked -p giftc -- doctor

# 2. Verify Tier-2 DST deterministic trace replay (GFTREC01, dual SimRuntime seed=2026)
cargo run --locked -p giftc -- test

# 3. Inspect IR Spine, 12-pass Optimizer, George-Appel IRC, Pettis-Hansen, Wall 1 ranges, and PersistedCps
cargo run --locked -p giftc -- inspect examples/v1_showcase/02_fib_compute.gift

# 4. Canonical formatting check, static lint (SARIF 2.1.0 model), and dry-run/in-place fix
cargo run --locked -p giftc -- fmt examples/v1_showcase/01_payment_ledger.gift --check
cargo run --locked -p giftc -- lint examples/v1_showcase/01_payment_ledger.gift
cargo run --locked -p giftc -- fix examples/v1_showcase/01_payment_ledger.gift
```

- **Evidence boundary on `giftc inspect`**: `inspect` reports Wall 1 IR/optimizer counters, IRC register hit rate, Pettis-Hansen block layout, Wall 1 `VerifiedRange` count, and `PersistedCps` frame analysis. Independent cryptographic/semantic verification runs separately via [`gift-verifier`](../../TRUST_BOUNDARY.md#4-gate-verification-pipeline-bitmasks--gfc3-v1-certificate-binding).

---

## 4. Writing Sound Regressions & Triage Loop

Place regression tests in the **emitting crate** (`crates/gift-{syntax,typeck,mem,effect,verify,codegen,runtime}`) or in CLI integration tests when process exit behavior is part of the contract:

1. **Pair positive + minimized negative fixtures**: Retain an accepted control input and a minimized failing input; verify that mutating the diagnostic code, span, or severity—or accepting the invalid input—fails the test.
2. **Record deterministic replay seeds**: For randomized or chaos/DST regressions, pin the seed, `SimFault` schedule, environment/feature flags, and exact rerun command.
3. **Repair at the rejecting stage**: Validate indices before access, constrain domain inputs before relying on static bounds, and route host side effects through explicit `port` seams—then re-run both the failing fixture and accepted control.

---

## 5. LSP (`3.17`) & AI-Native MCP Integration

- **VS Code extension**: See [`editors/vscode-gift/README.md`](../../editors/vscode-gift/README.md) for local extension installation (`syntaxes/gift.tmLanguage.json`, `giftc` / `giftc-multiline` problem matchers, stdio LSP).
- **Direct stdio servers & one-shot agent queries**:
  - `giftc lsp` (or `giftc lsp --stdio`) — starts the `Content-Length`-framed JSON-RPC 3.17 language server (`crates/gift-lsp`).
  - `giftc mcp --stdio` — starts the line-delimited JSON-RPC MCP server.
  - `giftc mcp <file.gift> [symbol]` — returns one-shot document check or symbol hover JSON without spawning a daemon.
- **AI-agent context budgeting**: Keep the fixed grammar prefix minimal ([`llms.txt`](../../llms.txt)), fetch symbol contracts on demand via `giftc mcp <file.gift> [symbol]` before reading full implementation bodies, and account for fixed-prefix, retrieval-slice, and repair-loop token budgets separately.
