# Gift

Gift (`v0.1.0`) is a deterministic systems programming language that compiles to zero-`unsafe`, zero-implicit-heap Rust 2024, independently audited by a minimal `{syn, sha2}` Wall 2 verifier (`gift-verifier`).

Repository: [`https://github.com/gift-lang/gift`](https://github.com/gift-lang/gift) · License: [`MPL-2.0`](./LICENSE) · Toolchain: Rust 2024 (`1.100.0`) & Lean `4.36.0`

## Quickstart (`< 5 min`)

On a host with Rust `1.100.0` (see [`rust-toolchain.toml`](./rust-toolchain.toml)) and [`just`](https://github.com/casey/just), only two commands are needed day-to-day:

```bash
# 1. Daily fast check (< 1 min: core preflight + rustfmt + workspace fast tests)
just check

# 2. Full pre-merge / release gate (core preflight + clippy + fast/slow tests + Wasm budget + SSOT + Lean 4)
just verify

# 3. 4-tier fast test runner (Tier 1..4 selective verification)
python3 -B scripts/test_fast.py --tier 1

# 4. Install the giftc CLI locally (or run ./scripts/install.sh)
just install

# 5. Everyday developer loop: scaffold, watch, REPL, and time-travel DAP debugger
giftc new my_app --template cli
giftc watch check
giftc repl
giftc debug --dap
```

> **Debugging with file/line backtraces:** [`Cargo.toml`](./Cargo.toml) sets `debug = 0` and `strip = "debuginfo"` across `dev`/`test`/`release` profiles so DWARF debug sections do not bloat `target/` (previously ~28 GB) or slow down linking. When you need full source line numbers in a backtrace, override it for a single command without editing `Cargo.toml`:
>
> ```bash
> RUSTFLAGS="-C debuginfo=2" cargo test -p <crate> <test_name>
> ```

Step-by-step environment setup and constrained-container serial options (`just check --serial` / `just verify --serial`) are documented in [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md).

## Navigate by Role

| Role | Time | Direct Entry | What You Get |
| :--- | :---: | :--- | :--- |
| **External Contributors** | `< 5 min` | [`CONTRIBUTING.md`](./CONTRIBUTING.md) · [`QUICKSTART_HUMAN_5MIN.md`](./docs/guides/QUICKSTART_HUMAN_5MIN.md) | Two-command workflow (`just check` / `just verify`), hard repo invariants, and 5-minute hands-on setup. |
| **Security & Formal Auditors** | `< 10 min` | [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md) · [`proofs/README.md`](./proofs/README.md) · [`proofs/THEOREM_INDEX.md`](./proofs/THEOREM_INDEX.md) | Independent `{syn, sha2}` Wall 2 TCB boundary, `wasm32`-only `unsafe` exception, and 70 Lean 4.36.0 leaf proof modules (incl. `Gift68_TargetDerivedSyntaxQuotient.lean` and `Gift69_CapabilityAndTimeTravel.lean`, `0 sorry`, `0 custom axiom`). |
| **Status & Honest Scope** | `< 2 min` | [`OPEN_GAPS.md`](./OPEN_GAPS.md) · [`PROJECT_STATUS.md`](./PROJECT_STATUS.md) · [`ROADMAP.md`](./ROADMAP.md) | Closed historical gaps (`GAP-01..03`), honest pre-`1.0.0` boundaries (`HB-01..08`), verified vs. unverified boundaries, and release milestones. |
| **Spec & Domain Ownership** | `< 10 min` | [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml) · [`ARCHITECTURE_STANDARD.md`](./docs/architecture/ARCHITECTURE_STANDARD.md) (Sections 13–14) · [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`00_CONSTITUTION_AND_NUMBERS.md`](./docs/spec/00_CONSTITUTION_AND_NUMBERS.md) | Thin 3-View domain ownership registry, 10-Pillar engineering standard, 6-stage compiler architecture, and frozen language constitution. |
| **AI Coding Agents** | `< 2 min` | [`llms.txt`](./llms.txt) · [`AGENTS.md`](./AGENTS.md) · [`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./docs/guides/AI_AGENT_ZERO_SHOT_COOKBOOK.md) | Compact P-1 grammar contract and deterministic `giftc check --json` iteration loop. |

## 30-Second Example: Embedded Flight Watchdog to Zero-Overhead Rust 2024

Below is a Gift flight-controller throttle watchdog using dimensional units (`unit PwmUs`), declarative invariants (`always`, `keep`, `never`), and deterministic fail-safe transitions (full controller in [`examples/systems/drone_pid_flight_controller.gift`](./examples/systems/drone_pid_flight_controller.gift)), followed by the Rust 2024 emitted on the default hot path without hand-written lifetimes, manual `#[repr(...)]`, or redundant runtime bounds checks:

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

Default codegen enforces `#![forbid(unsafe_code)]`, zero implicit heap allocation, zero `.unwrap()`, cache-line-aligned `#[repr(C, align(64))]` structs, and proof-erased arithmetic. Additional systems examples in [`examples/README.md`](./examples/README.md) include a Raft consensus core ([`examples/systems/raft_consensus_core.gift`](./examples/systems/raft_consensus_core.gift)), a zero-copy HTTP frame parser ([`examples/systems/http_frame_parser.gift`](./examples/systems/http_frame_parser.gift)), a drone PID controller ([`examples/systems/drone_pid_flight_controller.gift`](./examples/systems/drone_pid_flight_controller.gift)), and an LSM page allocator ([`examples/systems/lsm_page_allocator.gift`](./examples/systems/lsm_page_allocator.gift)). End-to-end Rust-0 comparisons are documented in [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./docs/guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md).

## Four-Stage Closed-Loop Engineering Workflow

```text
Stage 1: Intent Constraints (spec-trace) ──▶ Stage 2: Deterministic Guarantees (evidence-gate)
   ▲                                                                                     │
   │ Back to Stage 1                                                                     ▼
Stage 4: Feedback-to-Constraint (feedback-ingest) ◀── Stage 3: Zone-Isolated Impl (build)
```

- **Stage 1 → 2 (`spec-trace` → `evidence-gate`)**: Trace `@req(...)` intent and `always`/`keep`/`never` invariants into Wall 2 (`gift-verifier`) and DST evidence gates (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`).
- **Stage 3 → 4 → 1 (`build` → `feedback-ingest`)**: Emit Zone A/B proof-erased Rust-0 and Zone C `port` adapters, then ingest production replays (`GFTREC01`), shadow diffs, or rollbacks back into Stage 1 constraints and regression tests (see [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)).

## Verified Baseline Metrics (`v0.1.0`)

All live metrics are mechanically projected in [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](./docs/generated/SSOT_METRICS_SNAPSHOT.md) from [`Cargo.toml`](./Cargo.toml), [`docs/spec/ref/`](./docs/spec/ref/tokens.json), and [`proofs/lean4/`](./proofs/README.md):

| Dimension | `v0.1.0` Baseline | Authoritative Source |
| :--- | :--- | :--- |
| **Rust 2024 Workspace & CLI** | **11** active crates (`rust-version = "1.100"`): `10/11` strictly `#![forbid(unsafe_code)]` plus narrow `wasm32`-only C-ABI exception in `gift-client-wasm`; **`11/11`** zero-panic crates; **`2,076+`** verified Rust tests (`0` failed across `11/11` crates), `sota-wheels` CI verification (`ciborium`, `rust_decimal`, `subtle`, `jsonwebtoken`, `rustls`, `jiff`), & `cargo clippy --workspace --all-targets -- -D warnings` clean; **`100%`** feature-gated `fuzzers`/`diagrams`/`experimental-passes`; **`WS-39 = 0/0`** naming hygiene; independent `{syn, sha2}` Wall 2 verifier (`gift-verifier`, pure SHA-256, zero LOC cap); **58** `giftc` CLI subcommands (2-tier `--help`/`--help-all`) incl. `new`/`init` (5 templates + `.vscode`), `watch` (Salsa `GFI1`), `repl` (live value output, real `:type`/`:ir`, `:save`/`:load` binding persistence, atomic rollback + 13 meta-commands), `debug --dap` (`gift-vm::debug::VmSession` bytecode stepping + `K=256` time-travel + Mode B native `lldb-dap`/`gdb -i=dap` `GFTSPAN1` proxy + VS Code `gift-dap`), runtime-enforced Deno-style `--allow-*` capability flags in `giftc run`, and 4-tier [`scripts/test_fast.py`](./scripts/test_fast.py) | [`Cargo.toml`](./Cargo.toml) · [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md) · [`ARCHITECTURE_STANDARD.md`](./docs/architecture/ARCHITECTURE_STANDARD.md) (Sections 13–14) · [`CLI_REFERENCE.md`](./docs/reference/CLI_REFERENCE.md) |
| **P-1 LL(1) Surface & Diagnostics** | **22** keywords (`16` global + `4` contextual + `2` loop-domain), **80** token definitions, **150** conflict-free LL(1) productions, first-class `Fn(A) -> B` `CstType`; hard-forbids `;`, `?.`, `@`, `/*`; single unified diagnostic registry (`diagnostics.json`: **224** implemented, **0** pending, Check 26); **27** core `.gift` examples (`examples/basics/`, `systems/`, `blueprints/`, `workspaces/vault_ledger`) + **4** 100%-Gift showcase apps (`examples/showcase/{01_logfmt_cli,02_ledger_api_service,03_wasm_form_validator,04_embedded_pid_controller}`) all verified through full `spine_p1_check_source` in `conformance_e2e.rs` | [`tokens.json`](./docs/spec/ref/tokens.json) · [`grammar.ebnf`](./docs/spec/ref/grammar.ebnf) · [`diagnostics.json`](./docs/spec/ref/diagnostics.json) · [`examples/README.md`](./examples/README.md) |
| **Standard Library & Agent Skills** | **58** built-in `std/*.gift` (`std.*`) modules with embedded `bind std.*` resolution/linking (`surface_checks.rs` + `program_lower.rs`), `VmOp::CallStdIntrinsic` VM dispatch, Rust-0 `std.*` emit + concrete `impl <Name>Effect` host adapters, and upgraded world standards (`RFC 3339` offsets, `ISO 8601` durations, `RFC 9557` IXDTF, 45+ `ISO 4217` currencies, `IEEE 1788` division/empty, `BigInt`, `RFC 6902` `Move`/`Copy`/`Test`, multiline `RFC 4180` CSV, strict `RFC 8259`/`7493` I-JSON, `SPDX`, `PURL`, `RFC 9839`); plus **6** executable in-repo Agent Skills under `.agents/skills/` | [`std/README.md`](./std/README.md) · [`AGENTS.md`](./AGENTS.md) |
| **Lean 4.36.0 Proofs** | **70** leaf modules (`Gift01`..`Gift69` + `SharedKernelIr.lean`, incl. `Gift68_TargetDerivedSyntaxQuotient.lean` and `Gift69_CapabilityAndTimeTravel.lean`) across 7 acyclic domains, **0 `sorry`** / `0 admit` / `0 custom axiom` | [`proofs/THEOREM_INDEX.md`](./proofs/THEOREM_INDEX.md) · [`proofs/README.md`](./proofs/README.md) |
| **Target Budgets & Rust-0 Codegen** | Target-derived stack bounds (`<= target.thread_stack_bytes / 4` + `gift.toml` `[limits.*]`, no global fixed-size hard redline); 9 Rust-0 refinement passes + 5 core optimization algorithms | [`BOUNDARY_MANIFEST.json`](./BOUNDARY_MANIFEST.json) · [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md) |
| **Static Verification Gates** | **`45/45`** mechanical SSOT engineering constitution gates (Checks 1–45, Zero-LOC-Cap compliant, 5-class zero-hardcoded-literal law: `raw_err=0`, `wire=0`, `cfg=0`, `crypto=0`, `buf=0`; including Check 26 diagnostic coverage, Check 27 Code Layout/Naming, Check 28 WS-43/Conformance & Check 29 Dependency Governance), zero-dependency Python 3.11+ preflight covering LL(1) conflict check, corpus hygiene, Wall 2 purity, and Rust-0 quality | [`scripts/check_ssot.py`](./scripts/check_ssot.py) · [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml) · [`LOCAL_VERIFICATION_CHECKLIST.md`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md) |

## Scope Boundaries & Engineering Honesty

- **Zone Isolation & Epistemic Boundaries**: Gift targets formally reducible deterministic logic (Zone A) and controlled state orchestration (Zone B), strictly isolating OS, network, and external model I/O behind `port` and `Untrusted<T>` boundaries (Zone C). Edge boundaries `EB-1`, `EB-2`, and `EB-3` are locked in [`ADR-072`](./docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), [`ADR-073`](./docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md), and [`ADR-074`](./docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md); see [`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md).
- **Decidability Boundaries**: Proof erasure and Rust-0 optimization explicitly separate decidable static guarantees, bounded heuristics, and undecidable program properties; see [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./docs/architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md).
- **Implementation vs. Specification Status**: Closed historical gaps (`GAP-01..03`), honest pre-`1.0.0` boundaries (`HB-01..08`, experimental wire encodings, external HSM/Sigstore hosting), and live milestone status are tracked transparently in [`OPEN_GAPS.md`](./OPEN_GAPS.md), [`PROJECT_STATUS.md`](./PROJECT_STATUS.md), [`ROADMAP.md`](./ROADMAP.md), [`docs/MASTER_STATUS_TABLE.md`](./docs/MASTER_STATUS_TABLE.md), [`V01_VERTICAL_SPINE_CHECKLIST.md`](./docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md), and [`CHANGELOG.md`](./CHANGELOG.md).

## Documentation, Governance & Security

- **Core Guides & Specifications**: [`QUICKSTART_HUMAN_5MIN.md`](./docs/guides/QUICKSTART_HUMAN_5MIN.md) · [`00_CONSTITUTION_AND_NUMBERS.md`](./docs/spec/00_CONSTITUTION_AND_NUMBERS.md) · [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md) · [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./docs/guides/ROSETTA_STONE_MIGRATION_GUIDE.md).
- **Documentation & Reference**: Full Diátaxis index in [`docs/README.md`](./docs/README.md), domain ownership registry in [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml), 10-Pillar engineering standard in [`docs/architecture/ARCHITECTURE_STANDARD.md`](./docs/architecture/ARCHITECTURE_STANDARD.md) (Sections 13–14), architecture overview in [`ARCHITECTURE.md`](./ARCHITECTURE.md), CLI reference in [`docs/reference/CLI_REFERENCE.md`](./docs/reference/CLI_REFERENCE.md), and compliance matrix in [`docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](./docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md).
- **Governance, Stability & Security**: Governance in [`GOVERNANCE.md`](./GOVERNANCE.md) and [`docs/GOVERNANCE.md`](./docs/GOVERNANCE.md), subsystem ownership in [`MAINTAINERS.md`](./MAINTAINERS.md), SemVer policy in [`STABILITY.md`](./STABILITY.md), contributor guide in [`CONTRIBUTING.md`](./CONTRIBUTING.md), agent protocol in [`AGENTS.md`](./AGENTS.md), security disclosures in [`.github/SECURITY.md`](./.github/SECURITY.md), and conduct in [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md).
