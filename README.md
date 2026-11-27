# Gift

[English](./README.md) | [中文](./README.zh-CN.md)

Gift (`v0.1.0`) is a deterministic, formally verifiable systems programming language and 11-crate Rust 2024 (`#![forbid(unsafe_code)]`) compiler toolchain designed for distributed consensus, protocol parsers, embedded controllers, storage allocators, and stateful backend services. Its zero-overload 22-keyword LL(1) surface (`P-1`) lowers through a 6-stage single-spine compiler to zero-`unsafe`, zero-implicit-heap Rust 2024 checked by an independent Wall 2 verifier (`gift-verifier`) and backed by 68 Lean 4.36.0 modules (1,923 theorems, `0 sorry`).

Repository: [`https://github.com/gift-lang/gift`](https://github.com/gift-lang/gift) · License: [`MPL-2.0`](./LICENSE)

## 30-Second Comparison: P-1 Embedded Flight Watchdog to Zero-Overhead Rust 2024

Below is a non-financial Gift P-1 flight-controller throttle watchdog using dimensional units (`unit PwmUs`), declarative invariants (`always`, `keep`, `never`), and deterministic fail-safe transitions (full controller in [`examples/systems/drone_pid_flight_controller.gift`](./examples/systems/drone_pid_flight_controller.gift)), followed by the Rust 2024 output emitted on the default hot path without hand-written lifetimes, manual `#[repr(...)]`, or redundant runtime bounds branches:

```gift
unit PwmUs

type FlightMode =
  | Disarmed
  | Stabilized
  | FailSafeLand

type FlightWatchdog {
  mode: FlightMode = .Disarmed
  missed_ticks: Int = 0
  throttle: PwmUs = 1000PwmUs

  always missed_ticks >= 0
  always throttle >= 1000PwmUs && throttle <= 1800PwmUs
  keep missed_ticks >= 0
  never mode == .Disarmed && throttle > 1000PwmUs

  fn step_throttle(cmd: PwmUs, sensor_age_ms: Int) -> Outcome<PwmUs, Text> {
    check cmd >= 1000PwmUs && cmd <= 1800PwmUs else .Fail("out_of_range")
    when sensor_age_ms > 20 {
      missed_ticks += 1
      mode <- .FailSafeLand
      throttle <- 1250PwmUs
      .Ok(throttle)
    } else {
      missed_ticks <- 0
      mode <- .Stabilized
      throttle <- cmd
      .Ok(throttle)
    }
  }
}
```

```rust
#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct PwmUs(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FlightMode {
    Disarmed = 0,
    Stabilized = 1,
    FailSafeLand = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C, align(64))]
pub struct FlightWatchdog {
    pub mode: FlightMode,
    pub missed_ticks: i64,
    pub throttle: PwmUs,
}

impl FlightWatchdog {
    #[must_use]
    #[inline(always)]
    pub fn step_throttle(&mut self, cmd: PwmUs, sensor_age_ms: i64) -> Outcome<PwmUs, &'static str> {
        if !(cmd.0 >= 1000 && cmd.0 <= 1800) {
            return Outcome::Fail("out_of_range");
        }
        if sensor_age_ms > 20 {
            // Wall 2 proof erasure: always/never invariants eliminate redundant range checks
            self.missed_ticks = match self.missed_ticks.checked_add(1) {
                Some(next) => next,
                None => return Outcome::Fail("missed_ticks_overflow"),
            };
            self.mode = FlightMode::FailSafeLand;
            self.throttle = PwmUs(1250);
        } else {
            self.missed_ticks = 0;
            self.mode = FlightMode::Stabilized;
            self.throttle = cmd;
        }
        Outcome::Ok(self.throttle)
    }
}
```

Default codegen enforces `#![forbid(unsafe_code)]`, zero implicit heap allocation, zero `.unwrap()`, cache-line-aligned `#[repr(C, align(64))]` structs, and proof-erased branchless arithmetic. Representative systems examples in [`examples/README.md`](./examples/README.md) include a Raft consensus core ([`examples/systems/raft_consensus_core.gift`](./examples/systems/raft_consensus_core.gift)), a zero-copy HTTP frame parser ([`examples/systems/http_frame_parser.gift`](./examples/systems/http_frame_parser.gift)), a drone PID controller ([`examples/systems/drone_pid_flight_controller.gift`](./examples/systems/drone_pid_flight_controller.gift)), and an LSM page allocator ([`examples/systems/lsm_page_allocator.gift`](./examples/systems/lsm_page_allocator.gift)). End-to-end Rust-0 comparisons are documented in [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./docs/guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md).

## Four-Stage Closed-Loop Engineering Workflow

```text
Stage 1: Intent Constraints (spec-trace) ──▶ Stage 2: Deterministic Guarantees (evidence-gate)
   ▲                                                                                     │
   │ Back to Stage 1                                                                     ▼
Stage 4: Feedback-to-Constraint (feedback-ingest) ◀── Stage 3: Zone-Isolated Impl (build)
```

- **Stage 1 → 2 (`spec-trace` → `evidence-gate`)**: Trace `@req(...)` intent and `always`/`keep`/`never` invariants into Wall 2 (`gift-verifier`) and DST evidence gates (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`).
- **Stage 3 → 4 → 1 (`build` → `feedback-ingest`)**: Emit Zone A/B proof-erased Rust-0 and Zone C `port` adapters, then ingest production replays (`GFTREC01`), shadow diffs, or rollbacks back into Stage 1 constraints and regression tests (see [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md) · [`CLOSED_LOOP_PLAYBOOK_EN.md`](./docs/guides/CLOSED_LOOP_PLAYBOOK_EN.md)).

## Entry Points & Native English Guides

| Audience | Recommended Entry | Purpose |
| :--- | :--- | :--- |
| **Developers & PL Researchers** | [`QUICKSTART_EN.md`](./docs/guides/QUICKSTART_EN.md) · [`OVERVIEW_EN.md`](./docs/spec/OVERVIEW_EN.md) · [`ARCHITECTURE.md`](./ARCHITECTURE.md) | Run a P-1 program in 5 minutes, review the English spec overview, and inspect the 6-stage compiler. |
| **Closed-Loop & Migration Teams** | [`CLOSED_LOOP_PLAYBOOK_EN.md`](./docs/guides/CLOSED_LOOP_PLAYBOOK_EN.md) · [`MIGRATION_EN.md`](./docs/guides/MIGRATION_EN.md) · [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./docs/guides/ROSETTA_STONE_MIGRATION_GUIDE.md) | Walk through the 4-stage `spec-trace` → `feedback-ingest` loop and incrementally lift Rust/Go/TS/Python/C repos. |
| **Formal Methods & Lean 4 Auditors** | [`proofs/README.md`](./proofs/README.md) · [`proofs/THEOREM_INDEX.md`](./proofs/THEOREM_INDEX.md) · [`00_CONSTITUTION_AND_NUMBERS.md`](./docs/spec/00_CONSTITUTION_AND_NUMBERS.md) | Review the 7-domain acyclic Lean 4.36.0 proof DAG, axiom whitelist audit, and frozen numerical invariants. |
| **AI Coding Agents** | [`llms.txt`](./llms.txt) · [`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./docs/guides/AI_AGENT_ZERO_SHOT_COOKBOOK.md) · `giftc ai-skeleton` | Load the compact P-1 grammar contract in one pass and iterate deterministically via `giftc check --json`. |

## Verified Baseline Metrics (`v0.1.0`)

All live metrics are mechanically projected in [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](./docs/generated/SSOT_METRICS_SNAPSHOT.md) from [`Cargo.toml`](./Cargo.toml), [`docs/spec/ref/`](./docs/spec/ref/tokens.json), and [`proofs/lean4/`](./proofs/README.md):

| Dimension | `v0.1.0` Baseline | Authoritative Source |
| :--- | :--- | :--- |
| **Rust 2024 Workspace & CLI** | **11** active crates (`#![forbid(unsafe_code)]`, `rust-version = "1.85"`), including Wall 2 verifier (`gift-verifier`), `< 16 KiB` `no_std` Wasm client (`gift-client-wasm`), and **53** `giftc` CLI subcommands | [`Cargo.toml`](./Cargo.toml) · [`CLI_REFERENCE.md`](./docs/reference/CLI_REFERENCE.md) |
| **P-1 LL(1) Surface & Examples** | **22** keywords (`16` global + `4` contextual + `2` loop-domain), **80** token definitions, **150** conflict-free LL(1) productions; hard-forbids `;`, `?.`, `@`, `/*`; **21** standalone examples + **1** multi-file workspace (**24** `.gift` files) | [`tokens.json`](./docs/spec/ref/tokens.json) · [`grammar.ebnf`](./docs/spec/ref/grammar.ebnf) · [`examples/README.md`](./examples/README.md) |
| **Standard Library & Agent Skills** | **34** `std.*` modules (`std/core.gift`..`std/units.gift`) and **6** executable in-repo Agent Skills under `.agents/skills/` | [`std/README.md`](./std/README.md) · [`AGENTS.md`](./AGENTS.md) |
| **Lean 4.36.0 Proofs** | **68** leaf modules (`Gift01`..`Gift68`) across 7 acyclic domains, **1,923** mechanized theorems, **0 `sorry`** / `0 admit` / `0 custom axiom` | [`proofs/THEOREM_INDEX.md`](./proofs/THEOREM_INDEX.md) · [`proofs/README.md`](./proofs/README.md) |
| **Completeness & Rust-0 Codegen** | 50-dimension engineering coverage (Gate 7 + Gate 8, `+0` added keywords); 9 Rust-0 refinement passes + 5 core optimization algorithms (e-graph saturation, SSA liveness borrow elimination, interval bounds hoisting, cache-line partitioning, Pettis-Hansen layout) | [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./docs/architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) · [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md) |
| **Static Verification Gates** | **8** zero-dependency Python 3.11+ CI gates (SSOT projection, LL(1) conflict check, 16-cell Pareto, 21 standalone examples + 1 multi-file workspace (24 .gift files) / full P-1 corpus, repo hygiene, Rust-0 quality, Gate 7, Gate 8) | [`LOCAL_VERIFICATION_CHECKLIST.md`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md) |

## Installation & Local Verification (`v0.1.0`)

On hosts with a Rust 2024 toolchain (`rust-version = "1.85"`, see [`rust-toolchain.toml`](./rust-toolchain.toml)), install `giftc` and run verification:

```bash
# 1. Install giftc (repository installer script or Cargo source install, equivalent to `just install`)
./scripts/install.sh
cargo install --path crates/gift-cli

# 2. Zero-dependency static gates (all 8 checks, no Rust/Lean required; equivalent to `just gates`)
PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py --all
# 3. Full local verification (static gates + 11-crate Rust test/clippy + Wasm size + Lean 4 audit)
just verify
```

Step-by-step environment requirements and serial constrained-container commands are documented in [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md).

## Scope Boundaries & Engineering Honesty

- **Zone Isolation & Epistemic Boundaries**: Gift targets formally reducible deterministic logic (Zone A) and controlled state orchestration (Zone B), strictly isolating OS, network, and external model I/O behind `port` and `Untrusted<T>` boundaries (Zone C). Edge boundaries `EB-1`, `EB-2`, and `EB-3` are locked in [`ADR-072`](./docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), [`ADR-073`](./docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md), and [`ADR-074`](./docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md); see [`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md).
- **Decidability Boundaries**: Proof erasure and Rust-0 optimization explicitly separate decidable static guarantees, bounded heuristics, and undecidable program properties; see [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./docs/architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md).
- **Implementation vs. Specification Status**: The repository distinguishes verified static assets (specs, 68 Lean 4 modules / 1,923 theorems with `0 sorry`, 21 standalone examples + 1 multi-file workspace (24 `.gift` files), 34 `std.*` modules, 53 `giftc` CLI subcommands, 6 in-repo Agent Skills, and 8 static gates) from host-executed Rust 2024 and Lean 4.36.0 test/axiom runs and open gaps (`GAP-01..03`). Live status and milestones are tracked in [`PROJECT_STATUS.md`](./PROJECT_STATUS.md), [`ROADMAP.md`](./ROADMAP.md), [`docs/MASTER_STATUS_TABLE.md`](./docs/MASTER_STATUS_TABLE.md), [`V01_VERTICAL_SPINE_CHECKLIST.md`](./docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md), and [`CHANGELOG.md`](./CHANGELOG.md).

## Documentation, Governance & Security

- **Native English Guides**: [`QUICKSTART_EN.md`](./docs/guides/QUICKSTART_EN.md) · [`OVERVIEW_EN.md`](./docs/spec/OVERVIEW_EN.md) · [`CLOSED_LOOP_PLAYBOOK_EN.md`](./docs/guides/CLOSED_LOOP_PLAYBOOK_EN.md) · [`MIGRATION_EN.md`](./docs/guides/MIGRATION_EN.md) (Chinese quickstart: [`QUICKSTART_HUMAN_5MIN.md`](./docs/guides/QUICKSTART_HUMAN_5MIN.md)).
- **Documentation & Reference**: Full Diátaxis index in [`docs/README.md`](./docs/README.md), architecture overview in [`ARCHITECTURE.md`](./ARCHITECTURE.md), CLI reference in [`docs/reference/CLI_REFERENCE.md`](./docs/reference/CLI_REFERENCE.md), and compliance matrix in [`docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](./docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md).
- **Governance, Stability & Security**: Governance in [`docs/GOVERNANCE.md`](./docs/GOVERNANCE.md), subsystem ownership in [`MAINTAINERS.md`](./MAINTAINERS.md), SemVer policy in [`STABILITY.md`](./STABILITY.md), contributor guide in [`CONTRIBUTING.md`](./CONTRIBUTING.md), agent protocol in [`AGENTS.md`](./AGENTS.md), security disclosures in [`.github/SECURITY.md`](./.github/SECURITY.md), and conduct in [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md).
