# 11-Crate Dependency DAG, Single-Spine Stages 0–6 & 53 CLI Commands

Grounded in root `Cargo.toml`, `BOUNDARY_MANIFEST.json`, `crates/gift-v1-frontend/src/spine/spine_driver.rs`, and `crates/gift-cli/src/main.rs`.

## 1. Active 11-Crate Acyclic Dependency DAG

All 11 crates use Rust 2024 Edition (`rust-version = "1.85"`), `version.workspace = true` (`0.1.0`), `#![forbid(unsafe_code)]`, and deterministic collections (`BTreeMap`/`BTreeSet`).

| Layer | Crate | Workspace Dependencies | Primary Responsibility |
|---|---|---|---|
| **Leaf TCB / Core** | `gift-verifier` | `[]` (strict 3 external deps: `syn`, `sha2`, `blake3`) | Independent Wall 2 proof & Rust-0 AST verifier (`GFC1`, `rust0_ast_verifier.rs`) |
| **Leaf TCB / Core** | `gift-kernel-checker` | `[]` | Core closure lock, wire codecs, kernel invariant checks |
| **Leaf TCB / Core** | `gift-vm` | `[]` | 16-byte register bytecode VM (`GFVM1`) with static `WCF_upper` fuel bound |
| **Leaf TCB / Core** | `gift-numerics` | `[]` | Exact `Decimal`, dimensional units, Zone C `TotalF64` |
| **Leaf TCB / Core** | `gift-codec` | `[]` | RFC 8949 canonical `GFCBOR1\0` with DoS depth/length bounds |
| **Leaf TCB / Core** | `gift-security` | `[]` | IFC/TINI constant-time guard, Merkle/SLSA binding, Zone C `Untrusted<T>` firewall |
| **Leaf Runtime / Ops** | `gift-runtime-ledger` | `[]` | DBSP Z-Set, Escrow CRDT, PersistedCps, `GFTREC01` DST replay, schema lenses |
| **Leaf Runtime / Ops** | `gift-ops` | `[]` | Control plane runtime, composition root, PubGrub resolver, repro cache, PITR/GDPR |
| **Leaf Edge Target** | `gift-client-wasm` | `[]` (`no_std`, `< 16 KiB` artifact budget) | Wasm client validator & stale-view ABI |
| **Compiler Spine** | `gift-v1-frontend` | `gift-kernel-checker`, `gift-vm` | P-1 lexer/CST, Salsa incremental engine, Stages 1–6 single spine, `SystemSpecIR`, codegen |
| **Top-Level Driver** | `gift-cli` | All 9 non-wasm crates (`gift-v1-frontend`, `gift-vm`, `gift-kernel-checker`, `gift-codec`, `gift-security`, `gift-numerics`, `gift-runtime-ledger`, `gift-ops`, `gift-verifier`) | `giftc` CLI (**53** subcommands), `gift-lsp` (`src/lsp/server.rs`), SSOT sync, docs publisher |

**Hard DAG Invariant**: `gift-verifier` MUST remain a leaf crate with zero dependency on `gift-v1-frontend` so Wall 2 stays an independent trust boundary.

## 2. Single-Spine Stage 0–6 Entrypoints

Every compiler command (`giftc check`, `giftc build`, `giftc run`, `giftc verify`, `gift-lsp`) drives the unified pipeline through `crates/gift-v1-frontend/src/spine/spine_driver.rs` and `system_spec_ir.rs`:

| Stage | Module Entrypoint | Role |
|---|---|---|
| **Stage 0** | `workspace/workspace_manifest.rs`, `workspace/std_prelude_registry.rs`, `spine/system_spec_ir.rs` | Workspace manifest loading, `std/*.gift` prelude registration, single-source `SystemSpecIR` control plane |
| **Stage 1–2** | `spine/spine_stage1_cst_hir.rs` (`lower_sources_to_resolved`) | P-1 LL(1) lexing (Bidi/forbidden lexeme rejection, `MAX_PARSE_DEPTH = 128`, 16 MiB cap), error-recovering CST, name resolution & HIR |
| **Stage 3** | `spine/spine_stage3_thir.rs` (`check_program_to_thir`) | Bidirectional type inference, Maranget exhaustiveness, effect row & capability checking, IFC/Zone A purity |
| **Stage 4** | `spine/spine_stage4_mir.rs` (`lower_and_optimize_mir`) | MIR lowering, SSA dominance/liveness, MVS-2A ownership/Perceus reuse, stack bound estimation |
| **Stage 5** | `spine/spine_stage5_verify.rs` (`verify_program_spine`) | VC generation, invariant/conservation checking, Wall 2 `GFC1` certificate emission & `gift-verifier` check |
| **Stage 6A** | `spine/spine_stage6_rust0.rs` (`emit_program_rust0`) | Proof-erased Rust-0 codegen (`core_m0::verified_index`), `GFTSPAN1` bidirectional source maps |
| **Stage 6B** | `spine/spine_stage6_vm.rs` (`run_program_on_vm`) | `GFVM1` bytecode emission and deterministic fuel-bounded execution on `gift-vm` |

## 3. `giftc` CLI Surface (53 Subcommands & 3 Closed-Loop Commands)

`crates/gift-cli/src/main.rs` dispatches **53** top-level subcommands (excluding `-h`/`--help`/`help` and `-V`/`--version`/`version`), grouped by domain:

- **Core Compiler & Workspace (16)**: `check`, `run`, `build`, `verify`, `doctor`, `fmt`, `doc`, `test`, `workspace`, `repro`, `project`, `bindgen`, `docs-sync`, `spine`, `lsp`, `migrate`
- **Verification, Quality, Targets & Benchmarks (17)**: `fuzz`, `audit`, `multitarget`, `dst`, `hygiene`, `self-host`, `perf`, `nostd-check`, `cross-crate`, `bitwidth`, `pareto`, `smt-verify`, `pkg-resolve`, `dst-1000`, `eval-50`, `p1-canonical`, `explain`
- **Projection, Replay & Ecosystem Ops (11)**: `compose-root`, `emit-targets`, `replay`, `p1-atlas`, `lift`, `dev-fast`, `test-doc`, `fix-edition`, `ai-skeleton`, `mutation-gate`, `eject-workspace`
- **Polyglot Interop & Semantic Lifter (6)**: `lift-repo`, `compare-repo`, `remap-trace`, `smt-check`, `holes-triage`, `sync-upstream`
- **Four-Stage Closed-Loop Engineering Commands (3)** (`crates/gift-cli/src/cmd/feedback_loop_cmds.rs`, governed by `docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`):
  1. `giftc spec-trace <file.gift> [--json]` — Stage 1 bidirectional `RequirementId -> ConstraintId -> decide(...)` traceability matrix & orphan check.
  2. `giftc evidence-gate <file.gift> [--zone-a-min <draft|guarded|dst|proven>] [--json]` — Stage 2 sole merge/release evidence lattice gate (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`: Zone A `Proven`, Zone B `Dst`, Zone C `Guarded`, zero open holes).
  3. `giftc feedback-ingest <event.json> [--out-dir <dir>] [--json]` — Stage 4 runtime failure ingestion into minimal `.gift` regression, candidate `always`/`never` constraint patch, and human-approval `decide("INCIDENT-...")` hole.
