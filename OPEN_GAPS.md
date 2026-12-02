# Open Gaps & Honest `v0.3 -> v1.0` Acceptance Ledger

This document is the single authoritative ledger of **unfinished engineering and verification gaps** in `v0.2.0`, **recently closed architectural gaps**, and their mechanical closure criteria. For delivered subsystem status, see [`PROJECT_STATUS.md`](PROJECT_STATUS.md); for milestone cutlines, see [`ROADMAP.md`](ROADMAP.md); for static trust limits, see [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md).

## 1. Active Engineering & Verification Gaps (`v0.3` to `v1.0`)

<a id="1-active-engineering-gaps-v03---v10"></a>

| Gap ID | Severity | Owner RFC | Target | Current `v0.2.0` State | Concrete Acceptance Criteria to Close |
| :--- | :---: | :--- | :---: | :--- | :--- |
| **`GAP-V3-01`** `GFC3-v1` / Wall 2 / SMT portfolio, Aeneas `T2.5`/`T3` extraction & live `lake build` CI | **P0** | [RFC-002](docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) | `v0.3` | **Implemented in Rust/SMT/Wall 2**: `seal_gate_report_digest`, `gift-verifier --verify-zone-a <path>`, `verify_zone_a_raw_bytes`, `z3 4.8.12` + `cvc5 1.0.3` (`/usr/bin/cvc5`) live in the SMT portfolio, `vc_gen`/`gfc3_emit`/`e2e_bridge` hardened, `.get()`/`checked_*` across all 12 microkernels, and `TEST-SEP` clean (`wall2_tcb_violations: 0`, `wall1_inline_files: 0`, `whitebox_sloc_violations` cleared). **Remaining open**: `lean4` is not installed in this sandbox (not in Debian apt and GitHub binary downloads are disabled), so Lean 4 (`proofs/lean4/`, `0 sorry`, `0` custom `axiom`) remains statically verified via `verify_l25_tcb_equivalence.py` + `check_clean_spec.py` rather than live `lake build`; Charon/Aeneas **T2.5 (`L2.5`)** extraction, **T3** certified backend refinement, and live CI `lake build && lake exe axiom-check` remain open. | Complete Charon/Aeneas **T2.5** Rust-to-Lean TCB extraction and **T3** backend refinement; enforce live `lake build && lake exe axiom-check` across 100% of `.lean` files in a CI runner with Lean 4 installed. |
| **`GAP-V3-02`** Multi-width scalar/layout, backend consolidation & self-hosting bootstrap fixed point | **P1** | [RFC-001](docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) | `v0.3` | **Multi-width scalar/layout & `Rust-0` fixes implemented**: `U8..U128`, `I8..I128`, `F32`, `F64`, `.rodata`, `VmTypedValue`, `PanicIsolationMode`, and `ZoneC-Safe`/`ZoneC-UnsafeFFI` are implemented; `lld 14.0.6` (`/usr/bin/ld.lld`) is installed and live; all `10/10` `compiler/**/*.gift` modules pass `giftc check` with deterministic verdict `108`. **Remaining open**: Stage-1 compilation still runs on Rust `giftc`, and Stage-2 -> Stage-3 self-hosted fixed point via `gift-ops ddc` remains open. | Compile `compiler/**/*.gift` into a Stage-2 binary achieving bit-exact Stage-2 -> Stage-3 fixed point via `gift-ops ddc` and retire any remaining duplicate assembler codegen paths. |
| **`GAP-V3-04`** Live external Zone C providers for Domains `D01`–`D10` & production `gift-ops` collectors | **P1** | [RFC-004](docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) | `v0.4` | **Domain extensions implemented**: `DOMAIN_EXTENSION_CATALOG` implements the 7 RFC-004 shared abstractions (`Bitemporal<T>`, `HoldLease<Q>`, `Phi<T, Purpose>`, `Tensor<T, Shape>`, `Crdt<S>`, `PageLease<4096>`, and `std.search`/`std.analytics`/`std.cdc` surface). **Remaining open**: `gift-ops` (`ddc`, `pkg`, `publish`, `pitr`, `sbom`, `telemetry`) and `D01`–`D10` Zone C adapters are not yet wired to live external PostgreSQL, `io_uring`, TLS/PQC, FHIR/MMIO, `tantivy`/`duckdb`/`pgoutput`, or OTLP/Prometheus collectors. | Wire production Zone C runtime bindings for `D01`–`D10` and connect `gift-ops` to live persistent stores and OTLP/Prometheus collectors with end-to-end integration tests. |
| **`GAP-V1-01`** Native macOS ARM64, Windows x86-64, AArch64/RV64 & HIL execution runners | **P1** | [RFC-001](docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) · [RFC-002](docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) | `v1.0` | AArch64 ELF64, RISC-V 64 ELF64, Mach-O64 (with ad-hoc SHA-256 `LC_CODE_SIGNATURE`), and PE32+ codegen paths are verified structurally on Linux x86-64 hosts, not executed natively on macOS ARM64, Windows x86-64, or embedded HIL hardware. | Run continuous native end-to-end execution and Gate 3 machine-code microkernel verification (`gift-mk-mach-*`) on native macOS ARM64, native Windows x86-64, Linux AArch64/RISC-V 64, and embedded HIL targets prior to `v1.0.0`. |
| **`GAP-V1-02`** Hosted SLSA attestation & `v1.0` wire freeze | **P2** | [RFC-003](docs/rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) | `v1.0` | **DAP & docs implemented**: `giftc debug --dap` and `--self-test` are implemented, `RUSTDOC-API` is cleared, and [Release workflow](.github/workflows/release.yml) emits `SHA256SUMS` and CycloneDX SBOMs. **Remaining open**: hosted SLSA v1.0 DSSE provenance, `cargo-deny`/`cargo-audit` CI enforcement, and `v1.0` wire freeze. | Enable hosted SLSA v1.0 DSSE provenance and `cargo-deny`/`cargo-audit` CI enforcement, and freeze `GFC3-v1`, `GFI2`, `GFTSPAN1`, `GFABI1`, and CLI contracts under [`STABILITY.md`](STABILITY.md). |

## 2. Recently Resolved Gaps

<a id="2-recently-resolved-gaps"></a>

The following architectural, verification-tooling, hardening, and documentation gaps have been closed and verified against their owning specifications:

| Closed ID | Resolved Scope | Closure Evidence & Authoritative Anchor |
| :--- | :--- | :--- |
| **`CLOSED-01`** | **SMT Portfolio (`z3` + `cvc5`) Integration** | Persistent SMT-LIB2 solver portfolio (`z3 4.8.12` and `cvc5 1.0.3` at `/usr/bin/cvc5` live with deterministic `rlimit` and `random_seed = 0`) integrated in `crates/gift-verify/src/portfolio.rs` and `crates/gift-verify/src/smtlib.rs`, with `vc_gen`, `gfc3_emit`, and `e2e_bridge` hardened. |
| **`CLOSED-02`** | **Rustdoc Broken Intra-Doc Links & API Contract Hygiene (`RUSTDOC-API`)** | Broken intra-doc links and `RUSTDOC-API` findings cleared and enforced via `RUSTDOCFLAGS="-D warnings -D rustdoc::broken_intra_doc_links" cargo doc --workspace --no-deps` and normative RFC 1574 / `# Errors` / `# Panics` / `# Safety` standards in [`docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md`](docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md). |
| **`CLOSED-03`** | **Dual-Axis MECE Concept Boundary Constitution** | Ratified in [`RFC-005`](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) and applied across core specifications including [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](spec/06_VERIFICATION_AND_WALL2_TCB.md) (unifying `T0..T3` / `L2.5`, 5-level bounded `EvidenceLevel` decoupled from `GateStatus`, hygienic dual-witness anti-tautology, `GFC3-v1` 8-opcode `sub5` partition, 4-gate `VerdictMux` bitmap, and Lean 4 3-axiom boundary). |
| **`CLOSED-04`** | **Ten-Industry Zero-Keyword Domain Architecture (`D01`–`D10`)** | Completed across [`RFC-004`](docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) and [`docs/domains/README.md`](docs/domains/README.md) (`D01`–`D10`), demonstrating full industrial coverage with `+0` global keywords and `+0` Wall 2 TCB SLOC, formally separating `CryptoSecret` (`Secret<T>` / `G_CT`) from `PrivacyPhi` (`Phi<T, Purpose>`), and backed by `DOMAIN_EXTENSION_CATALOG` (7 RFC-004 abstractions). |
| **`CLOSED-05`** | **Diátaxis Five-Plane Documentation Structure & Physical Test-Separation Constitution (`TEST-SEP`)** | Established in [`docs/README.md`](docs/README.md), [`docs/ARCHITECTURE.toml`](docs/ARCHITECTURE.toml), and [`docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md`](docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md); `TEST-SEP` clean (`wall2_tcb_violations: 0`, `wall1_inline_files: 0`, `whitebox_sloc_violations` cleared). |
| **`CLOSED-06`** | **Runtime, C-ABI, OS, `SecretArena` & Microkernel Hardening (`GAP-V3-03`)** | Implemented under [`RFC-003`](docs/rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md): `verify_zone_a_raw_bytes`, `SecretArena` zeroize-on-drop + `compiler_fence`, `run_panic_firewall`, path traversal rejection + RFC 2104 `hmac_sha256`, fail-closed host bridge, and `.get()` / `checked_*` bounds-checked arithmetic across all **12** Wall 2 microkernels. |

## 3. Verification and Environment Boundaries

- **Lean 4 proof-tier boundary (`T0` + `T1` static; `T2.5` / `T3` & live `lake build` open)**: `proofs/lean4/` formalizes **T1** abstract language, memory, distributed, and Wall 2 models under the strict 3-axiom whitelist (`propext`, `Classical.choice`, `Quot.sound`; `0 sorry`, `0` custom `axiom`). **`lean4` is not installed in this sandbox** (not in Debian apt and GitHub binary downloads are disabled), so Lean 4 remains statically verified via `verify_l25_tcb_equivalence.py` and `check_clean_spec.py` rather than live `lake build`. **T2.5 (`L2.5`)** mechanical Charon/Aeneas Rust-to-Lean extraction of `gift-tcb-core` and **T3** certified compilation bisimulation remain open (`GAP-V3-01`).
- **Live toolchain binaries**: `lld 14.0.6` (`/usr/bin/ld.lld`), `z3 4.8.12`, and `cvc5 1.0.3` (`/usr/bin/cvc5`) are installed and live.
- **Pre-`1.0.0` experimental surfaces**: Until `v1.0.0`, wire schemas (`GFC3-v1`, `GFI2`, `GFTREC01`), internal `UpqNode` opcodes, and CLI subcommands may evolve across minor `0.y.0` releases ([`STABILITY.md`](STABILITY.md)).
- **Editor & debug protocol status**: `editors/vscode-gift/` integrates with **LSP 3.17** (`giftc lsp --stdio`) and DAP (`giftc debug --dap` + `--self-test`, implemented in `bin/giftc`).

## 4. Historical Acceptance Obligations

Each row gives the present review entry point and the evidence to check for a predecessor obligation. Original wording, original ownership and historical outcomes are preserved in the [pinned requirements matrix](docs/archive/README.md#1-immutable-git-object-retrieval--retired-trees). Use the full source row to establish applicability. A route is an assignment for review. Current closure requires evidence under the owning contract or an explicit superseding decision.

<a id="historical-obligation-routing"></a>

| Original ID | Current review entry point | Acceptance evidence or superseding route |
| :--- | :--- | :--- |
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

## 5. Predecessor Requirement Routes

The forward table in the pinned requirements matrix has 25 grouped rows. The routes below expand combined keys into their 32 individual IDs. The original matrix and its reverse references preserve each predecessor statement with its original context and evidence. Current acceptance depends on the linked owner and the stated scope.

<a id="historical-requirement-routing"></a>

| Original requirement | Current authority or acceptance route | Scope to verify or explicit supersession |
| :--- | :--- | :--- |
| `GIFT-REQ-LEX-01` | [Lexical contract](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | Apply the current token set and verify byte, normalization and control-character handling through the lexer. The former 22-keyword and Stream-Safe limits remain part of the historical wording. |
| `GIFT-REQ-SYN-01` | [Grammar and language surface](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | Check current productions, conflict evidence, block syntax and parser precedence against the machine grammar. |
| `GIFT-REQ-SYN-02` | [Formatter and test workflow](docs/guides/TESTING_AND_DIAGNOSTICS.md) | Check comment retention and exact second-pass output using valid, edge and recoverable inputs. |
| `GIFT-REQ-SYN-03` | [Modules and scope](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [Packages](spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) | Verify same-tree visibility and dependency cycle behavior. Any internal algorithm or complexity claim requires a current implementation and measurement or proof. |
| `GIFT-REQ-SYN-04` | [ADR-074 rationale](docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · [Current grammar](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | Keep the six changes and seven counterexamples in decision history. Current syntax and negative cases follow the current grammar. |
| `GIFT-REQ-TYP-01` | [Types and effects](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) | Verify inference and annotation behavior through real exported and host boundaries, including expected rejection. |
| `GIFT-REQ-TYP-02` | [Types and effects](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [IR](spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) | Check exhaustiveness and guard order through actual lowering and observable outcomes. |
| `GIFT-REQ-TYP-03` | [Types and effects](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [Target parity](#1-active-engineering-gaps-v03---v10) | Verify layout reuse, concrete instantiations and rejection of unsupported polymorphic recursion. |
| `GIFT-REQ-TYP-04` | [Types and effects](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [Numeric design](spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md) | Test dimensions, rounding and resource or determinism controls separately under the supported profile. |
| `GIFT-REQ-VER-01` | [Verification contract](spec/06_VERIFICATION_AND_WALL2_TCB.md) · [Rust-0 codegen architecture](docs/architecture/README.md) | Distinguish Wall 1 range derivation and optimization from independent acceptance of the final artifact. See `GAP-V3-01`. |
| `GIFT-REQ-VER-02` | [Trust boundary](TRUST_BOUNDARY.md) | Use the current certificate format, gate and dependency contract. Earlier protocol, opcode and dependency choices describe the predecessor. |
| `GIFT-REQ-VER-03` | [Diagnostics guide](docs/guides/TESTING_AND_DIAGNOSTICS.md) · [Legacy lookup implementation](crates/gift-ir/src/diag.rs) | Verify emitted codes, redaction and current formats. Reconcile imported aliases against their emission predicates before treating a lookup as equivalent. Known mismatches include historical Bidi to chain assignment, capability budget to missing codec, and stack overflow to atomic-zone use. |
| `GIFT-REQ-MEM-01` | [Backend and ABI contract](spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) · [Trust boundary](TRUST_BOUNDARY.md) | Verify compiler transformation and evidence bound to the final artifact. See `GAP-V3-01`. |
| `GIFT-REQ-MEM-02` | [Memory and concurrency](spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) | Check aliasing, ownership transfer and observable behavior when storage is reused. |
| `GIFT-REQ-MEM-03` | [Rust-0 codegen architecture](docs/architecture/README.md) | Require a named target, enforced stack policy and measured resource bounds across emitted calls. See `H45-33`. |
| `GIFT-REQ-BND-01` | [Three-zone architecture](docs/adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) · [Trust boundary](TRUST_BOUNDARY.md) | Verify isolation, confidentiality obligations and hostile-input rejection at the actual boundary. |
| `GIFT-REQ-BND-02` | [Wire and ABI](spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [Production recovery](docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-production-recovery-and-shutdown-acceptance) | Exercise committed-prefix replay, four-way outcome handling and authenticated persistence with actual readers. See `H45-18` and `H45-40`. |
| `GIFT-REQ-BND-03` | [Client design](docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) · [Bindings](contracts/README.md) | Keep stale-handle and Wasm-size semantics at the identified client boundary. Require an actual host and pinned target measurement. See `H45-09` and `H45-35`. |
| `GIFT-REQ-INC-01` | [Architecture](ARCHITECTURE.md) · [Editor](editors/vscode-gift/README.md) | Verify current interfaces, invalidation and stale-result handling; tie performance to the exact source identity and corpus. |
| `GIFT-REQ-INC-02` | [Wire and ABI](spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [Release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure) | Verify matching source-map and artifact readback plus independent reproducibility under current formats. See `H45-27`. |
| `GIFT-REQ-LSP-01` | [Editor](editors/vscode-gift/README.md) | Verify supported operations on incomplete files, stable diagnostics and bounded resources through a live client. See `H45-20`. |
| `GIFT-REQ-STD-01` | [Standard library](std/README.md) | Check the authoritative registrations and their actual checker, runtime and editor consumers. The old symbol name locates the predecessor. |
| `GIFT-REQ-OPS-01` | [Documentation architecture](docs/governance/DOCS_ARCHITECTURE.md) · [Architecture views](docs/architecture/README.md) | Require deterministic current projections and observe the current owner model. The 24 prior SVGs are retained in Git. |
| `GIFT-REQ-OPS-02` | [Lean proof evidence](proofs/README.md) | Use the current registration, kernel build and axiom audit with the exact theorem and assumptions. |
| `GIFT-REQ-OPS-03` | [Engineering gates](scripts/README.md) · [Release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure) | Use current documentation gates and establish independent build equality separately. See `H45-27`. |
| `GIFT-REQ-CMP-01` | [Composition ownership](ARCHITECTURE.md#assembly-identity-and-invalidation) | Verify unique, typed provider resolution and deny unapproved capabilities. Predecessor binding syntax, default-provider counts and generated manifest paths stay versioned. |
| `GIFT-REQ-CLS-01` | [Target and operations gaps](#1-active-engineering-gaps-v03---v10) | Require executable target and ABI parity, evidence for solver discharge and actual replay. See `GAP-V3-01`, `GAP-V3-02`, `CLOSED-06` (`GAP-V3-03`), and `GAP-V3-04`. |
| `GIFT-REQ-EPI-01` | [Language-design rationale](docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [Proofs](proofs/README.md) | Preserve hard feasibility constraints and the scoped theorem premises; check empirical claims under pinned conditions. |
| `GIFT-REQ-EB-01` | [Language-design rationale](docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [Current grammar](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | Preserve orthogonal language design, and measure authoring costs in a named corpus before advancing the historical AI-learning hypothesis. |
| `GIFT-REQ-EB-02` | [Three-zone architecture](docs/adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) · [Bootstrap gap](#1-active-engineering-gaps-v03---v10) | Use current dependency and trust boundaries. Historical percentage targets require their own denominator and acceptance. See `GAP-V3-02`. |
| `GIFT-REQ-EB-03` | [Current roadmap](ROADMAP.md) · [Acceptance gaps](#1-active-engineering-gaps-v03---v10) | Retain the principle of monotonic regression evidence across phases. Earlier dates, version cutlines and fixed target mix remain historical. |
| `GIFT-REQ-CLO-01` | [Lean proof evidence](proofs/README.md) · [Trust boundary](TRUST_BOUNDARY.md) | Verify the named theorem's quantified scope and axiom closure, then verify any claimed correspondence to actual compiler stages independently. |
