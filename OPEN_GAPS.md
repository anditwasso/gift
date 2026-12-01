# Open Gaps & Honest `v0.3 -> v1.0` Acceptance Ledger

This document is the single authoritative ledger of **unfinished engineering and verification gaps** in `v0.2.0` (after Wave 24–25 closures) and their mechanical closure criteria. For delivered subsystem status, see [`PROJECT_STATUS.md`](PROJECT_STATUS.md); for milestone cutlines, see [`ROADMAP.md`](ROADMAP.md); for static trust limits, see [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md).

## 1. Active Engineering Gaps (`v0.3` to `v1.0`)

<a id="1-active-engineering-gaps-v03---v10"></a>

| Gap ID | Owning Subsystem (`PROJECT_STATUS.md`) | Target | Current `v0.2.0` State (Post Wave 24–25) | Concrete Acceptance Criteria to Close |
| --- | --- | :---: | :--- | :--- |
| **`GAP-V3-01`** Source obligations, full Wall 2 discharge & L3 Rust extraction | Independent Verification (Wall 2) & Lean 4 Proofs | `v0.3` | Wall 2 TCB passes 15/15 SLOC budgets (`0` external deps), wires 12 real micro-kernels in `gift-verifier --self-test`, and passes GFC3 + `10,168/10,168` 1-bit tamper rejection across 6/6 showcase apps. Lean 4.36.0 proves **95** modules / **1,820** theorems (**1,771** public + **49** private, `27,337` decls, `0 sorry`, `0` custom `axiom`) at **L1 Abstract Model + L2 Wire/IR Refinement** (`Gfc3WireRefinement.lean`, `BackendBisimulation.lean`). | Lower arbitrary `.gift` `always`/`keep`/`never` contracts to full SMT + Gate 2–4 proof discharge on real compiler outputs, and complete **L3 mechanical Rust-to-Lean extraction** proving the Rust `gift-tcb-core` / `gift-verifier` implementation itself rather than L1/L2 Lean models. |
| **`GAP-V3-02`** Full compiler self-compilation replacing Rust `giftc` | Self-Hosting Bootstrap (`compiler/`) | `v0.3` | All **10/10** `compiler/**/*.gift` modules pass `giftc check`; `scripts/verify_bootstrap.py` compiles `compiler/bootstrap_driver.gift` across 4 targets with identical deterministic verdict `108` and bit-exact Pass 1 == Pass 2 SHA-256 across `elf64`, `wasm`, `gfc3`, and `rust0`. However, Stage-1 compilation still runs on Rust `giftc` rather than a self-compiled `.gift` compiler binary. | Compile the full multi-module Gift compiler pipeline in `compiler/**/*.gift` into a standalone Stage-2 compiler binary capable of compiling itself (Stage-2 -> Stage-3 bit-exact fixed point via `gift-ops ddc`) and replacing Rust `giftc`. |
| **`GAP-V3-03`** L3 backend extraction & non-Linux/non-x86_64 native execution | Multi-Target Codegen & Diff Oracle | `v0.3` | **6/6** `examples/v1_showcase/*.gift` pass **61/61** live checks (`scripts/verify_cross_target_live.py`): live Linux x86-64 ELF64, Node Wasm32, and `rustc -O3 -D warnings` Rust-0 execution, plus format/signature verification for Cranelift, AArch64, RISC-V 64, Mach-O64 ad-hoc SHA-256 `LC_CODE_SIGNATURE`, and PE32+, alongside L2 `BackendBisimulation.lean`. | Mechanically extract Rust emitter implementations to Lean (**L3**), execute emitted machine binaries natively on non-x86_64/non-Linux runners, and discharge Gate 3 machine-code microkernels (`gift-mk-mach-*`) against arbitrary emitted binaries. |
| **`GAP-V3-04`** Production `gift-ops` persistence & external collectors | Day-2 Operations CLI (`gift-ops`) | `v0.4` | Day-2 SRE `gift-ops` provides `GFTREC01` replay, `/metrics`, `/livez`/`/readyz` probes, and `doctor`, alongside `pkg`, `sysroot`, `ddc`, `publish`, `pitr`, `chaos`, `telemetry`, `sbom`, and `calibrate`; release artifacts and CycloneDX SBOMs are produced by `.github/workflows/release.yml`. | Connect `gift-ops ddc`, `pkg`, `publish`, `pitr`, `sbom`, and `telemetry` to external persistent stores, real multi-repo build trees, and live OTLP/Prometheus collectors with end-to-end integration tests. |
| **`GAP-V1-01`** Native macOS ARM64, Windows x86-64 & HIL execution runners | Multi-Target Codegen ([build targets](docs/reference/CLI_REFERENCE.md#build-targets)) | `v1.0` | AArch64 ELF64, RISC-V 64 ELF64, Mach-O64 (with ad-hoc SHA-256 `LC_CODE_SIGNATURE`), and PE32+ codegen paths are verified structurally on Linux x86-64 hosts, not executed natively on macOS ARM64 or Windows x86-64 hardware. | Run continuous native end-to-end execution verification on **native macOS ARM64**, **native Windows x86-64**, and **Linux AArch64 / RISC-V 64** hardware/runners prior to `v1.0.0`. |
| **`GAP-V1-02`** Hosted attestation & `v1.0` wire freeze | Day-2 Ops & Governance (`STABILITY.md`) | `v1.0` | [Release workflow](.github/workflows/release.yml) emits `SHA256SUMS` and SBOM under current private repo constraints ([hygiene record](docs/governance/REPOSITORY_HYGIENE.md)). | Establish hosted provenance where repository tier permits and freeze `GFC3-v1`, `GFI2`, `GFTSPAN1`, `GFABI1`, and CLI contracts under [STABILITY.md](STABILITY.md). |

## 2. Verification and Environment Boundaries

- **Lean 4 proof tier boundary (L1 + L2 verified; L3 open)**: `just proofs` runs `lake build` (**193** jobs across **95** modules, **1,820** theorems: **1,771** public + **49** private) and `lake exe axiom-check` (**27,337** declarations, `0 sorry`, `0` custom `axiom`) from `proofs/lean4/`. These proofs cover **L1 Abstract Model** and **L2 Wire/IR Refinement** (`Gfc3WireRefinement.lean`, `BackendBisimulation.lean`); **L3 mechanical Rust-to-Lean extraction** of the actual Rust compiler and verifier crates is not yet implemented. In static-only environments without `lake`, `python -B spec/machine/check_clean_spec.py` checks static syntax/registry consistency but is not a kernel replay ([CI proofs job](.github/workflows/ci.yml)).
- **Pre-`1.0.0` experimental surfaces**: Until `v1.0.0`, wire schemas (`GFC3-v1`, `GFI2`, `GFTREC01`), internal `UpqNode` opcodes, and CLI subcommands may evolve across minor `0.y.0` releases ([STABILITY.md](STABILITY.md)).
- **VS Code DAP stub mismatch**: `editors/vscode-gift/` (v1.0) delivers full **LSP 3.17** integration (`giftc lsp --stdio`) and declares DAP debugger metadata (`giftc debug --dap`), whereas `bin/giftc/src/main.rs` does not yet expose a `debug` subcommand (see [CLI_REFERENCE.md](docs/reference/CLI_REFERENCE.md)). Configure a custom DAP path or wait for `debug --dap` implementation.

## 3. Historical acceptance obligations

Each row gives the present review entry point and the evidence to check for a predecessor obligation. Original wording, original ownership and historical outcomes are preserved in the [pinned requirements matrix](docs/archive/README.md#1-immutable-git-object-retrieval--retired-trees). Use the full source row to establish applicability. A route is an assignment for review. Current closure requires evidence under the owning contract or an explicit superseding decision.

<a id="historical-obligation-routing"></a>

| Original ID | Current review entry point | Acceptance evidence or superseding route |
| --- | --- | --- |
| `H45-01` | [Workspace and dependency boundary](ARCHITECTURE.md) | Review current dependency closure and minimal public IR API before carrying forward any older physical split. |
| `H45-02` | [Clean Spec and compiler stages](spec/README.md) | Verify check/build/run through current entry points and account for references to the retired frontend. |
| `H45-03` | [Target execution gaps](#1-active-engineering-gaps-v03---v10) | Run positive, negative and boundary parity across source parsing, VM and emitted Rust. |
| `H45-04` | [Production operations gap](#1-active-engineering-gaps-v03---v10) | Verify real operations calls, exit status, persistent readback and migration of relevant TypeScript consumers. |
| `H45-05` | [Artifact verification](#1-active-engineering-gaps-v03---v10) | Keep earlier verifier retirement distinct from positive/negative certificate checks on the current entry point. |
| `H45-06` | [CLI and diagnostics](docs/guides/TESTING_AND_DIAGNOSTICS.md) | Exercise precise diagnostic code, source span and exit behavior on invalid source. |
| `H45-07` | [Artifact verification](#1-active-engineering-gaps-v03---v10) | Verify final artifacts independently across cross-file calls, symbol identity and accumulated resources. |
| `H45-08` | [Clean Spec and compiler stages](spec/README.md) | Verify that ownership reuse and index-check elimination preserve values, effects and memory behavior. |
| `H45-09` | [Planned downstream client](docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md#34-downstream-client--ui-boundary-v12-planned-design-contract) | Verify a pinned Wasm validator, host execution, boundary fixtures and ABI round trip. The client design owns its binary-size budget. |
| `H45-10` | [Proof evidence](proofs/README.md) | Tie grammar checking, Lean kernel replay and axiom audit to the same checked tree. |
| `H45-11` | [Current command dispatch](docs/reference/CLI_REFERENCE.md#giftc-commands) | Reconcile historical compact repair output with current diagnostics. Check code, span, repair data and exit status. |
| `H45-12` | [Migration workflow](docs/guides/POLYGLOT_MIGRATION.md) | Verify legacy translation preserves contracts, values and effects and refuses ambiguous cases. |
| `H45-13` | [Clean Spec and compiler stages](spec/README.md) | Exercise package aliases, visibility, diamonds and dependency cycle rejection. |
| `H45-14` | [Current command dispatch](docs/reference/CLI_REFERENCE.md#giftc-commands) | Separate current manifest hashing from reproducible dependency resolution, invalidation and runtime capability budgets. |
| `H45-15` | [Documentation registry](docs/ARCHITECTURE.toml) | Verify each grammar, symbol, diagnostic and wire consumer reads its owning source and detects drift. |
| `H45-16` | [Standard library](std/README.md) | Map the predecessor exports to the current library and compare value results or effect traces. |
| `H45-17` | [Runtime source](crates/gift-runtime/) | Read back durable commits across restart and commit-boundary faults and verify fsync behavior. |
| `H45-18` | [Production recovery](docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-production-recovery-and-shutdown-acceptance) | Exercise authenticated checkpoints, shutdown drain and committed-prefix recovery after cancellation through a real store. |
| `H45-19` | [Wire and bindings](contracts/README.md) | Exercise real cross-process language consumers, malformed input, timeouts and errors. |
| `H45-20` | [Editor acceptance](editors/vscode-gift/README.md) | Reproduce the predecessor threshold of under 50 ms on a 100K-LOC corpus or record its replacement with equivalent scope. Preserve cold/warm latency, p95, memory and cleanup on a pinned machine and corpus. |
| `H45-21` | [Target execution gaps](#1-active-engineering-gaps-v03---v10) | Run public compiler entry points over the corpus and compare executable Rust success and failure semantics. |
| `H45-22` | [Workspace and dependency boundary](ARCHITECTURE.md) | Use the current zero-external-dependency Wall 2 policy for the predecessor's superseded dependency assumption. |
| `H45-23` | [Documentation registry](docs/ARCHITECTURE.toml) | Compare generated projections against authoritative workspace metadata, including edges and drift response. |
| `H45-24` | [Git provenance](docs/archive/README.md) | Preserve exact original paths and bind each continued claim to a current decision or evidence. |
| `H45-25` | [Engineering evidence](scripts/README.md) | Check tracked and packaged paths and public artifact content against the current hygiene policy. |
| `H45-26` | [Artifact verification](#1-active-engineering-gaps-v03---v10) | Exercise bounded external solver processes and supported proof import, including rejection cases. |
| `H45-27` | [Release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure) | Verify independent bootstrap and reproducibility with remapped paths and input/output digests. |
| `H45-28` | [Security operations](docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) | Verify secret erasure in target output and measure timing on actual hardware with pinned parameters. |
| `H45-29` | [Target execution gaps](#1-active-engineering-gaps-v03---v10) | Determine current applicability of the predecessor plugin format, including rejection and resource exhaustion. |
| `H45-30` | [Standard library](std/README.md) | Verify solver integration, explanations, offline sysroot and lock replay where promised by the current package contract. |
| `H45-31` | [CLI and diagnostics](docs/guides/TESTING_AND_DIAGNOSTICS.md) | Exercise installation, grammar and actual editor protocol sessions, including the DAP gap. |
| `H45-32` | [Runtime source](crates/gift-runtime/) | Reproduce injected failure through a deterministic replay and preserve the same violation after reduction. |
| `H45-33` | [Target execution gaps](#1-active-engineering-gaps-v03---v10) | Obtain stack evidence and measured budgets on the named embedded targets. |
| `H45-34` | [Production operations gap](#1-active-engineering-gaps-v03---v10) | Verify parameterized provider calls, tenant isolation, rejected access and persisted state readback. |
| `H45-35` | [Release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure) | Verify current packaging and signatures. A real browser consumer requires separate executable acceptance. |
| `H45-36` | [Runtime source](crates/gift-runtime/) | Exercise production recording, redaction, replay and ordered observation of effects. |
| `H45-37` | [Clean Spec and compiler stages](spec/README.md) | Verify consistent depth, expansion and memory budget refusal at every public entry point. |
| `H45-38` | [Target execution gaps](#1-active-engineering-gaps-v03---v10) | Run locked builds and native execution on the historically named target environments. |
| `H45-39` | [Production operations gap](#1-active-engineering-gaps-v03---v10) | Exercise real runtime adapters, timeout and cancellation, resource cleanup and outcome propagation. |
| `H45-40` | [Production recovery](docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-production-recovery-and-shutdown-acceptance) | Verify that emitted persisted workflows authenticate actual stored snapshots, reject invalid state before decoding, and replay only their committed prefix across repeated restarts. |
| `H45-41` | [Security operations](docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) | Verify boundary refusal for host failures, malformed input and untrusted values. |
| `H45-42` | [Security operations](docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) | Verify readback after key destruction, provider authorization and audit on a real KMS or HSM. |
| `H45-43` | [CLI and diagnostics](docs/guides/TESTING_AND_DIAGNOSTICS.md) | Exercise cross-process cache reuse, invalidation, repair and concurrent writes. |
| `H45-44` | [Engineering evidence](scripts/README.md) | Run the fuzzing budget for the current consumers and preserve minimized regression cases. |
| `H45-45` | [Production recovery](docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-production-recovery-and-shutdown-acceptance) | Run a compiler-independent deterministic soak with recorded schedules, events and failures. Preserve the original 72-hour acceptance target unless explicitly superseded. |
| `W37-T1` | [Workspace and dependency boundary](ARCHITECTURE.md) | Review default, reduced and targeted feature closures and reproducibility of linker selection. |
| `W37-T2` | [Target execution gaps](#1-active-engineering-gaps-v03---v10) | Compare real single-crate and three-zone execution from a shared plan, preserving checked arithmetic and entry point semantics. |
| `W37-T3` | [Semantic outlining decision](docs/adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) | Verify emitted helpers and rewired calls, preservation of effects and early returns, and final whole-graph stack bounds. |
| `W37-T4` | [Proof evidence](proofs/README.md) | Verify the relevant current theorem, implementation correspondence and wire-level parity. Resolve historical module names by revision. |
| `W37-T5` | [Standard library](std/README.md) | Exercise normal provider entry points with pinned features and positive and negative configurations. |
| `W37-T6` | [Standard library](std/README.md) | Verify applicable standards with authoritative vectors and real consumers. |
| `W37-T7` | [Standard library](std/README.md) | Exercise supported Unicode, key derivation, HTTP signing, units and telemetry contracts at actual consumer entry points. |
| `W37-T8` | [Engineering evidence](scripts/README.md) | Run the construction and initialization cases through target builds, executable examples and library harnesses. |
| `W37-T9` | [CLI and diagnostics](docs/guides/TESTING_AND_DIAGNOSTICS.md) | Verify shared inference and real debugging, including reverse steps, redaction and failed-cell atomicity. |
| `W37-T10` | [Engineering evidence](scripts/README.md) | Preserve the per-workflow acceptance conditions and bind current results to exact inputs and artifacts. |
| `W38-T1` | [Clean Spec and compiler stages](spec/README.md) | Verify function, lambda, method, default and invariant syntax, including recovery and conflict rules. |
| `W38-T2` | [Clean Spec and compiler stages](spec/README.md) | Verify function types, receiver checks, capture rules, invariant obligations and call semantics. |
| `W38-T3` | [Artifact verification](#1-active-engineering-gaps-v03---v10) | Verify consistent lowering of function values and indirect calls using the current signature contract and final verifier. |
| `W38-T4` | [Runtime source](crates/gift-runtime/) | Verify function-frame and signature rejection, monotonic capability attenuation and bytecode-version boundaries. |
| `W38-T5` | [Standard library](std/README.md) | Verify per-symbol results and fuel for math, text, bytes, floats, paths, JSON and regex. |
| `W38-T6` | [Standard library](std/README.md) | Verify per-symbol results and fuel for cryptography, collections, CPS, memory, observability and recovery. |
| `W38-T7` | [Standard library](std/README.md) | Verify reduced and full provider configurations, result behavior and resolved dependency closures. |
| `W38-T8` | [Engineering evidence](scripts/README.md) | Verify canonical value serialization, effect traces and declared backend support across the library. |
| `W38-T9` | [CLI and diagnostics](docs/guides/TESTING_AND_DIAGNOSTICS.md) | Verify checkpoint bounds, precise frames and variables, reverse replay and redaction. |
| `W38-T10` | [Production operations gap](#1-active-engineering-gaps-v03---v10) | Verify real provider registration, call readback, deny-by-default behavior, timeout and cancellation. |
| `W39-S1` | [Workspace and dependency boundary](ARCHITECTURE.md) | Measure the minimal public read-only API and reverse dependents before deciding a split. |
| `W39-S2` | [Workspace and dependency boundary](ARCHITECTURE.md) | Prove graph API consumer migration and closure before deciding on a separate crate. |
| `W39-S3` | [Engineering evidence](scripts/README.md) | Verify corpus/test consumer closure, default build isolation and migration measurements. |
| `W39-S4` | [Wire and bindings](contracts/README.md) | Verify FFI, lifter and binding consumers over actual process boundaries before deciding a split. |
| `W39-S5` | [Workspace and dependency boundary](ARCHITECTURE.md) | Keep Cargo, boundary metadata, ownership, lockfile and affected gates consistent on one tree. |
| `W39-S6` | [Release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure) | Verify complete acceptance, artifact digests, signing and distributed artifact readback. |

## 4. Predecessor requirement routes

The forward table in the pinned requirements matrix has 25 grouped rows. The routes below expand combined keys into their 32 individual IDs. The original matrix and its reverse references preserve each predecessor statement with its original context and evidence. Current acceptance depends on the linked owner and the stated scope.

<a id="historical-requirement-routing"></a>

| Original requirement | Current authority or acceptance route | Scope to verify or explicit supersession |
| --- | --- | --- |
| `GIFT-REQ-LEX-01` | [Lexical contract](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | Apply the current token set and verify byte, normalization and control-character handling through the lexer. The former 22-keyword and Stream-Safe limits remain part of the historical wording. |
| `GIFT-REQ-SYN-01` | [Grammar and language surface](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | Check current productions, conflict evidence, block syntax and parser precedence against the machine grammar. |
| `GIFT-REQ-SYN-02` | [Formatter and test workflow](docs/guides/TESTING_AND_DIAGNOSTICS.md) | Check comment retention and exact second-pass output using valid, edge and recoverable inputs. |
| `GIFT-REQ-SYN-03` | [Modules and scope](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [Packages](spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) | Verify same-tree visibility and dependency cycle behavior. Any internal algorithm or complexity claim requires a current implementation and measurement or proof. |
| `GIFT-REQ-SYN-04` | [ADR-074 rationale](docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · [Current grammar](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | Keep the six changes and seven counterexamples in decision history. Current syntax and negative cases follow the current grammar. |
| `GIFT-REQ-TYP-01` | [Types and effects](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) | Verify inference and annotation behavior through real exported and host boundaries, including expected rejection. |
| `GIFT-REQ-TYP-02` | [Types and effects](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [IR](spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) | Check exhaustiveness and guard order through actual lowering and observable outcomes. |
| `GIFT-REQ-TYP-03` | [Types and effects](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [Target parity](#1-active-engineering-gaps-v03---v10) | Verify layout reuse, concrete instantiations and rejection of unsupported polymorphic recursion. |
| `GIFT-REQ-TYP-04` | [Types and effects](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [Numeric design](spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md) | Test dimensions, rounding and resource or determinism controls separately under the supported profile. |
| `GIFT-REQ-VER-01` | [Verification contract](spec/06_VERIFICATION_AND_WALL2_TCB.md) · [Rust-0 evidence](docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) | Distinguish Wall 1 range derivation and optimization from independent acceptance of the final artifact. See GAP-V3-01. |
| `GIFT-REQ-VER-02` | [Trust boundary](TRUST_BOUNDARY.md) | Use the current certificate format, gate and dependency contract. Earlier protocol, opcode and dependency choices describe the predecessor. |
| `GIFT-REQ-VER-03` | [Diagnostics guide](docs/guides/TESTING_AND_DIAGNOSTICS.md) · [Legacy lookup implementation](crates/gift-ir/src/diag.rs) | Verify emitted codes, redaction and current formats. Reconcile imported aliases against their emission predicates before treating a lookup as equivalent. Known mismatches include historical Bidi to chain assignment, capability budget to missing codec, and stack overflow to atomic-zone use. |
| `GIFT-REQ-MEM-01` | [Backend and ABI contract](spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) · [Trust boundary](TRUST_BOUNDARY.md) | Verify compiler transformation and evidence bound to the final artifact. See GAP-V3-01. |
| `GIFT-REQ-MEM-02` | [Memory and concurrency](spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) | Check aliasing, ownership transfer and observable behavior when storage is reused. |
| `GIFT-REQ-MEM-03` | [Rust-0 evidence](docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) | Require a named target, enforced stack policy and measured resource bounds across emitted calls. See H45-33. |
| `GIFT-REQ-BND-01` | [Three-zone architecture](docs/adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) · [Trust boundary](TRUST_BOUNDARY.md) | Verify isolation, confidentiality obligations and hostile-input rejection at the actual boundary. |
| `GIFT-REQ-BND-02` | [Wire and ABI](spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [Production recovery](docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-production-recovery-and-shutdown-acceptance) | Exercise committed-prefix replay, four-way outcome handling and authenticated persistence with actual readers. See H45-18 and H45-40. |
| `GIFT-REQ-BND-03` | [Client design](docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) · [Bindings](contracts/README.md) | Keep stale-handle and Wasm-size semantics at the identified client boundary. Require an actual host and pinned target measurement. See H45-09 and H45-35. |
| `GIFT-REQ-INC-01` | [Architecture](ARCHITECTURE.md) · [Editor](editors/vscode-gift/README.md) | Verify current interfaces, invalidation and stale-result handling; tie performance to the exact source identity and corpus. |
| `GIFT-REQ-INC-02` | [Wire and ABI](spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [Release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure) | Verify matching source-map and artifact readback plus independent reproducibility under current formats. See H45-27. |
| `GIFT-REQ-LSP-01` | [Editor](editors/vscode-gift/README.md) | Verify supported operations on incomplete files, stable diagnostics and bounded resources through a live client. See H45-20. |
| `GIFT-REQ-STD-01` | [Standard library](std/README.md) | Check the authoritative registrations and their actual checker, runtime and editor consumers. The old symbol name locates the predecessor. |
| `GIFT-REQ-OPS-01` | [Documentation architecture](docs/governance/DOCS_ARCHITECTURE.md) · [Architecture views](docs/architecture/README.md) | Require deterministic current projections and observe the current owner model. The 24 prior SVGs are retained in Git. |
| `GIFT-REQ-OPS-02` | [Lean proof evidence](proofs/README.md) | Use the current registration, kernel build and axiom audit with the exact theorem and assumptions. |
| `GIFT-REQ-OPS-03` | [Engineering gates](scripts/README.md) · [Release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure) | Use current documentation gates and establish independent build equality separately. See H45-27. |
| `GIFT-REQ-CMP-01` | [Composition ownership](ARCHITECTURE.md#assembly-identity-and-invalidation) | Verify unique, typed provider resolution and deny unapproved capabilities. Predecessor binding syntax, default-provider counts and generated manifest paths stay versioned. |
| `GIFT-REQ-CLS-01` | [Target and operations gaps](#1-active-engineering-gaps-v03---v10) | Require executable target and ABI parity, evidence for solver discharge and actual replay. See GAP-V3-01, GAP-V3-03 and GAP-V3-04. |
| `GIFT-REQ-EPI-01` | [Language-design rationale](docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [Proofs](proofs/README.md) | Preserve hard feasibility constraints and the scoped theorem premises; check empirical claims under pinned conditions. |
| `GIFT-REQ-EB-01` | [Language-design rationale](docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [Current grammar](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | Preserve orthogonal language design, and measure authoring costs in a named corpus before advancing the historical AI-learning hypothesis. |
| `GIFT-REQ-EB-02` | [Three-zone architecture](docs/adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) · [Bootstrap gap](#1-active-engineering-gaps-v03---v10) | Use current dependency and trust boundaries. Historical percentage targets require their own denominator and acceptance. See GAP-V3-02. |
| `GIFT-REQ-EB-03` | [Current roadmap](ROADMAP.md) · [Acceptance gaps](#1-active-engineering-gaps-v03---v10) | Retain the principle of monotonic regression evidence across phases. Earlier dates, version cutlines and fixed target mix remain historical. |
| `GIFT-REQ-CLO-01` | [Lean proof evidence](proofs/README.md) · [Trust boundary](TRUST_BOUNDARY.md) | Verify the named theorem's quantified scope and axiom closure, then verify any claimed correspondence to actual compiler stages independently. |
