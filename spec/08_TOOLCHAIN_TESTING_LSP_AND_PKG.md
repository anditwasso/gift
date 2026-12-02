> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md)

# 08 · Engineering Toolchain, Runtime Stratification, Testing/Fuzzing, 1M-LOC LSP, and Package Security

| Metadata | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-CLEAN-SPEC-08` |
| **Specification Version** | `Gift Core v1.0` (Clean Spec v1.0 SSOT) |
| **Status** | `Normative` |
| **Normative Language** | `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHOULD`, and `MAY` in this document are to be interpreted as described in [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |

## 1. Core Toolchain Invariants and Orthogonal 3-Binary Partition

1. **Zero `@`, Zero `rustc` Main Path, Zero `test_*` String Magic**: Test discovery, derives, FFI isolation, build caching, and diagnostic suppression never use `@` attributes, never depend on `rustc` in the primary compilation path, and never rely on `test_*`/`bench_*` naming conventions.
2. **Zero Arbitrary Build-Time Code Execution**: `build.rs` scripts and procedural macros are permanently forbidden; external schema code generation runs exclusively through zero-capability `Wasm-Det` pure functions cached by `GFCAS2-Build`.
3. **Unified Output Formats & 3-Way Exit Code Contract**: All static analysis, verification, refactoring, and audit commands `MUST` support `--format <human|json|sarif|llm-compact>` (including OASIS SARIF 2.1.0 and `--llm-compact`). Exit codes are strictly three-way: `0` (zero errors), `1` (user source, contract, type, or verification failure), and `2` (invalid CLI arguments, I/O failure, or internal compiler invariant violation).
4. **Mutually Exclusive 3-Binary Responsibility Partition (Containing MECE)**: The toolchain is partitioned by trust wall and lifecycle into three standalone executables with zero overlapping subcommands or mixed trust claims:

| Binary | Trust Wall | Exclusive Lifecycle Domain | Exclusive Subcommands | Forbidden Responsibilities |
| :--- | :---: | :--- | :--- | :--- |
| **`giftc`** | Wall 1 | Authoring, frontend/IR/optimization/codegen, local execution & testing, IDE/AI protocols, local package manifests | `check`, `verify`, `build`, `run`, `test`, `fmt`, `lint`, `fix`, `doc`, `inspect`, `compat-check`, `bindgen`, `eject`, `lsp`, `mcp`, `doctor` (compiler subsystems only), `pkg` (`init/add/update/lock/check`, reusing `gift-ops-core` MVS and `GFCAS2-Pkg`) | MUST NOT claim independent Wall-2 final-approval endorsement; MUST NOT host cluster-level SRE probes, PITR shredding, or SBOM release signing |
| **`gift-verifier`** | Wall 2 (`0` external deps) | Independent zero-trust 4-Gate artifact and proof verification | `verify-gfc3` (Gate 1), `verify-gate2` (`src-za`/`memir`), `verify-gate3` (`rv64`/`a64`/`x86`/`wasm`/`mpk`/`ct`), `verify-gate4` (`epoch-lens`/`spirv`/`mmio`/`srp`), `gates`, `self-test` (retaining `--*` compatibility flags) | MUST NOT introduce third-party crates, network I/O, solver heuristics, or code generation |
| **`gift-ops`** | Wall 1 (Ops Control Plane) | Supply-chain attestation, reproducible builds, Day-2 SRE, and GDPR compliance | `sysroot`, `ddc`, `sbom`, `publish`, `pitr`, `chaos`, `probe` (`/startupz`, `/livez`, `/readyz`, `/metrics`), `telemetry` (OTLP push export only; never duplicating `probe /metrics`), `calibrate`, `replay` (production `GFTREC01` replay audit), `doctor` (ops control-plane health and `ops_hardening_posture` only) | MUST NOT compile `.gift` source; MUST NOT maintain an incompatible `pkg` lock format; MUST NOT conflate its posture with the Wall-2 TCB |

## 2. Zero-`@` Testing, Simulation, Property, Fuzzing, Benchmarking, and Test-Code Separation

### 2.1 Dual-Orthogonal Discovery (Compilation Domain × First-Class `port`)

A top-level function is an executable test/verification entrypoint if and only if it satisfies both:
1. **Compilation Domain**: Resides in `*_test.gift`, `tests/`, `fuzz/`, or `benches/`;
2. **First-Class `port`**: Its signature declares one of `port Test`, `port Sim`, `port Prop`, `port Fuzz`, or `port Bench`.

- All five test ports carry the mandatory type-system marker **`TestOnly !ZoneA`**. Test entrypoints accept either zero business arguments or a single framework-injected `port` test context, and production builds (`giftc build` across Zone A/B/C) `MUST NOT` compile, link, or reference any `TestOnly` symbol or test domain (**`E-TEST-DOMAIN-LEAK`**). White-box test files `<stem>_test.gift` MUST have zero in-degree (cannot be imported by any other module) and pair 1-to-1 by stem with `<stem>.gift` in the same directory (unpaired files fail with **`E-TEST-ORPHAN-WHITEBOX`**), receiving `private(_)` white-box visibility into `<stem>.gift` under `TestOnly`; `RevDepCSR` tracks `EdgeKind::WhiteBox` edges subscribing to `(GFI2-GUA, GFI2-PRIV)` (48B `GFI2_PRIV_header` frozen in `wire_protocols_v1.json`).

### 2.2 `by Arbitrary`, `ChoiceTape` Shortlex, `ddmin_dst`, `GFTREC01` Frame Table, and DST Fault Model

- Algebraic types synthesize cross-architecture deterministic generators via macro-free `by Arbitrary`, consuming a bounded byte stream `ChoiceTape`.
- `ChoiceTape` shrinking converges monotonically along well-founded **Shortlex order** (shorter length first, then smaller unsigned lexicographical order); deterministic bounded PRNG sampling `DetRng::next_range` `MUST` use unbiased rejection sampling (never raw `% upper`).
- When `port Sim` catches a failure, **`ddmin_dst`** delta-debugs irrelevant fault-injection events and idle clock ticks to emit a minimal causal trace. The `SimHost` fault injector `MUST` cover **4 axes × 12 orthogonal fault classes**: network (delay, drop, reorder, duplicate, bit-flip, partition), storage (timeout, torn write, crash-drop `fsync`, bit-flip, disk full), node (`ProcessPause`, `CrashRestart`), and clock (`StepJumpNs`, `RateDriftPpm`).
- The linearizability checker `HistoryOp` `MUST` model return timestamps and outputs as optional (supporting in-flight operations interrupted by crash/partition), and the differential oracle `MUST` compare both normal return and trap termination states (`Return` / `Trap`), step counts, and audit digests.
- **Unified Frozen `GFTREC01` `FrameKind` Table (`0x0001..0x000C`)**: The runtime flight recorder, `gift-ops replay`, and `tests/regressions/*.gftr` `MUST` share one `frame_kind` namespace (`0x0001 Step`, `0x0002 Effect`, `0x0003 Checkpoint`, `0x0004 AmbiguousHalt`, `0x0005 ShredTombstone`, `0x0006 SimNet`, `0x0007 SimClock`, `0x0008 SimFault`, `0x0009 SimRng`, `0x000A Reserved`, `0x000B ReproMeta`, `0x000C ChoiceTape`), with zero numbering divergence. Minimized failing counterexamples `MUST` persist to `tests/regressions/<sym16>_<fail16>.gftr` bound to the target symbol hash (orphan traces fail with **`E-REGR-ORPHAN`**) and replay deterministically on every `giftc test`.

### 2.3 `b.black_box` and Tier 2 `profile-superopt-fuzz`

- **`b.black_box`**: Defined strictly as a regular method on `port Bench` without expanding the L0 core primitive set; backends lower it to an opaque optimization barrier.
- **Tier 2 `profile-superopt-fuzz`**: Attaches **`GpqCovPass`** (edge-coverage bitmap + CMP-Log multi-byte splitting) after GPQ optimization and links commercially permissive [**`LibAFL`**](https://crates.io/crates/libafl) for multi-core fuzzing.

### 2.4 Wall-1 and Wall-2 Physical Test-Code Separation

- **Zero-Tolerance Wall-2 TCB Isolation**: Production `src/` trees of `crates/gift-tcb-core`, `tcb/gift-mk-*`, `tcb/gift-verdict-mux`, and `bin/gift-verifier` `MUST NOT` contain any inline `#[cfg(test)]` modules, test stubs, or demo assertions (`0` test lines); all Wall-2 unit tests, boundary vectors, and red-team regressions `MUST` live in standalone `tests/` integration directories.
- **Wall-1 Source/Test Boundary**: All black-box and integration tests with zero private-symbol dependencies `MUST` live in `<crate>/tests/` rather than `src/*_tests.rs`; restricted white-box test files inside Wall-1 crates are permitted only when accessing crate-private internals.

## 3. 1M-LOC Salsa 2022 Incremental Engine, Three-Tier `GFI2` Digests, and LSP 3.17 / MCP 2.0 Boundary

### 3.1 Three Orthogonal `GFI2` Digests and Early Cutoff

End-to-end incremental Early Cutoff `MUST` use full **256-bit `SHA-256`** digests computed from a single authoritative module (never 4-byte or 64-bit truncations), strictly partitioned into three mutually exclusive tiers:

| Digest Tier | Domain Separation Tag | Included Inputs | Excluded Inputs | Invalidation Scope |
| :--- | :--- | :--- | :--- | :--- |
| **`GFI2-GUA`** (256-bit) | `GFI2-GUA-MOD\0` | Exported `fn`/`type`/`port`/`unit` signatures, effect rows, zone tags, public `always`/`keep`/`never` contracts, public re-exports | Private items, private imports, function bodies, whitespace, and comments | Invalidates all `EdgeKind::PublicDep` and `EdgeKind::WhiteBox` dependents |
| **`GFI2-PRIV`** (256-bit) | `GFI2-PRIV\0` | Trivia-stripped normalized private items, private imports, function bodies, and local `check` clauses | Whitespace, line comments (`//`/`///`), raw byte offsets | Invalidates only current module IR/solver caches and same-stem `EdgeKind::WhiteBox` (`<stem>_test.gift`) |
| **`GFI2-SRC`** (256-bit) | `GFI2-SRC-V1\0` | Complete raw UTF-8 source bytes | None | Updates only `LineIndex`, `GFTSPAN1` byte offsets, and formatting projections |

- The dependency graph uses an incremental reverse compressed sparse row matrix (**`RevDepCSR`**) distinguishing `EdgeKind::PublicDep` from `EdgeKind::WhiteBox`; transient allocations use thread-local **`ScratchGuard`**, and cross-revision read-only slabs pack into **`Arc<PackedSlab>`**.

### 3.2 Two-Stage Reverse Reference Lookup

- **Stage 1**: Per-package immutable memory-mapped **`fst`** export shards + cache-line-aligned per-module **64B `IdentBloom`** filters (zero parsing and zero I/O on miss);
- **Stage 2**: On-demand Salsa semantic binding verification strictly for candidate hits.

### 3.3 Orthogonal LSP 3.17 / MCP 2.0 Surfaces and Four Mandatory Refactorings

`gift-lsp` projects one Salsa 2022 `WorkspaceIndex` with zero drift to both human editors (LSP 3.17, `giftc lsp --stdio`, `Content-Length` framing) and external AI agents (MCP 2.0, `giftc mcp --stdio`, newline-delimited JSON-RPC 2.0):

- **LSP 3.17 Exclusive Capabilities**: `didOpen`/`didChange`/`didClose`, `publishDiagnostics`, `completion` (covering all 58 `std.*` modules, never a hardcoded subset), `documentSymbol`, `signatureHelp`, `references`, `prepareRename`/`rename`, `codeAction`, `formatting`, and `semanticTokens/full`. All internal collection traversals `MUST` use deterministic ordered containers (`BTreeMap`/`BTreeSet`), never `HashMap`; quick-fixes MUST NOT emit vacuous `keep true` contracts and MUST insert an explicit `decide` hole for default postconditions.
- **MCP 2.0 Exclusive Capabilities**: Unified `McpTool::ALL` registry (`tools/list` MUST expose all registered tools completely, with zero hidden extensions), exclusively providing `gift.gfi2_summary` (full 64-hex `gfi2_gua_sha256`/`gfi2_priv_sha256`), `gift.solve_decide_hole` (MARCO MUS/MCS), `gift.export_causal_quadruple` (`gift.causal_quadruple.v1`), and `gift.apply_patch_preview` (in-memory dry run + `SpecImmutableGuard`). Shared queries (`hover`/`definition`/`inlayHint`) reuse the exact same underlying query functions as LSP.
- **Four Mandatory LSP 3.17 Refactorings & Fixed-Point `giftc fix`**:
  - **Cross-Package Semantic `Rename`**: Pre-flight collision checking + synchronized test-domain updates;
  - **`Extract Function`**: Automated free-variable slicing with row-polymorphic reduction deriving the **minimal sufficient `port` row**;
  - **Zone-Aware `Auto-Import`**: Strictly filters candidates by cursor Zone and compilation domain (Zone A hides Zone B/C and `TestOnly`);
  - **Fixed-Point `giftc fix` + `SpecImmutableGuard`**: Applies only `MachineApplicable` structured patches until convergence (max 16 rounds, supporting `--fill-decide`). Before writing to disk, `SpecImmutableGuard` `MUST` block any automated fix that modifies, weakens, or deletes `always`/`keep`/`never`/`check` contracts, refinement predicates, zone declarations, public `port` boundaries, or `trusted_native.lock` (explicit user-triggered semantic `LSP Rename` may rename identifiers inside contracts while preserving AST semantic equivalence).

## 4. Package Management, Diamond Dependencies, `GFCAS2-Pkg` Anti-Poisoning, and Supply-Chain Ops

### 4.1 MVS, `MajorCompat`, and Zero-Execution `GFCAS2-Pkg` Auditing

1. **Minimal Version Selection (MVS)**: Dependency resolution deterministically picks the minimum version satisfying all lower-bound constraints with no backtracking heuristic drift; cyclic package dependencies fail immediately (`E-MOD-PKG-CYCLE`).
2. **`PkgKey = (Name, MajorCompat, Hash64)` Diamond Isolation**: When `Major >= 1`, `MajorCompat = (Major, 0)`; when `Major == 0`, `MajorCompat = (0, Minor)` (respecting SemVer 0.x breaking changes; `0.1.0` and `0.2.0` MUST NOT be silently merged). Packages sharing `(Name, MajorCompat)` converge via MVS to share types and coherence, while distinct major lines remain completely isolated. `Hash64` is a short mangling tag only (collisions fail with `E-PKG-KEY-COLLISION`); full verification mandates 256-bit `BLAKE3`.
3. **`GFCAS2-Pkg` 4-Tuple `BLAKE3` & Zero-Execution Capability Audit**:
   - Binds the 256-bit `BLAKE3` quadruple `(h_src, h_manifest, h_effect, h_gen)`;
   - Installation performs **strictly zero code execution**, statically recomputing `EffectManifest` and verifying `h_effect` (mismatch: `E-PKG-EFFECT-MISMATCH`);
   - **Call-Edge Symbol-Level Monotonic Attenuation & Higher-Order Closure Closure (Diamond Security Closure)**: For every cross-package call edge $P \to C::f$, the checker enforces $\text{Eff}(f) \subseteq B_{\text{eff}}^{\text{path}}(P) \cap B_{P \to C}$ (violation: `E-PKG-CAP-EXCEEDED`). When passing a higher-order closure/port argument $\rho_{\text{arg}}$ into $C::\text{apply}(f)$, it enforces $\text{Eff}_{\text{own}}(C::f) \subseteq B_{P \to C}$, $\theta(\rho_{\text{arg}}) \subseteq B_{\text{eff}}^{\text{path}}(P)$, and `!Escape(C)` (forbidding cross-package escape or persistence; violation: **`E-PKG-CAP-ESCAPE`**). Sensitive ports are permanently forbidden in global static storage (`!GlobalStatic`), and package-level `init()` constructors are forbidden.
4. **Zero `build.rs` / Zero Proc-Macros**: External schema generators run strictly as zero-capability `Wasm-Det` pure functions cached by `GFCAS2-Build`.

### 4.2 6-Way DDC, GDPR PITR Shredding, Deterministic SBOM, and SRE Lifecycle FSM

1. **6-Way Heterogeneous DDC Orthogonal Verification**: `gift-ops ddc` `MUST` verify all 6 independent backend/execution engines (`DirectX86_64`, `DirectAArch64`, `DirectRiscv64`, `CraneliftX86_64`, `WasmDet`, `ReferenceVm`), failing closed with `E-DDC-HASH-MISMATCH` on any missing lane or 1-bit semantic/digest divergence.
2. **GDPR PITR Cryptographic Shredding Closure**: `gift-ops pitr` unifies `replay_pitr_scrub` and `verify_pitr_shred_tombstones`, verifying via `GFTREC01` `ShredTombstone` (`0x0005`) frames and Merkle erasure tombstones that snapshots and replay logs are unrecoverable after tenant key destruction.
3. **Deterministic SBOM & Permissive License Gate**: `gift-ops sbom` emits SPDX 2.3 (including deterministic `SOURCE_DATE_EPOCH`-derived `creationInfo.created`, `licenseDeclared`/`licenseConcluded`, and actual crate versions) and CycloneDX 1.5; any license outside the commercially permissive allowlist fails closed before packaging or publishing (`E-LIC-FORBIDDEN`).
4. **Illegal-State-Free SRE Lifecycle FSM**: `gift-ops probe` models health via the algebraic enum `LifecycleState = Booting(RecoveryGate) | Ready | Draining | Finalizing | Halted | Deadlocked`, eliminating invalid boolean combinations and projecting deterministically to `/startupz` (`!Booting`), `/livez` (`!Halted && !Deadlocked`), `/readyz` (`Ready`), and `/metrics` (error counters strictly keyed by registered diagnostic codes to prevent high-cardinality explosion).

## 5. Six-Layer Acyclic Runtime Stack, Unified Capability Projection, and Tiered Zone C FFI Isolation

### 5.1 Six-Layer Acyclic Runtime Stack (L0–L5)

To eliminate overlapping host facades, fragmented secret memory, and silent capability escalation, the runtime is organized into six strictly acyclic layers:

| Layer | Exclusive Responsibility (ME) | Mandatory Constraints & Prohibitions |
| :---: | :--- | :--- |
| **L0 Isolation Primitives** | Solely `gift-secret-mem` (`PROT_NONE` guard pages, `mlock`, `MADV_DONTDUMP`/`MADV_WIPEONFORK`, DSE-resistant volatile zeroization) and `gift-ffi-bridge` (`extern "C"` entrypoints, pointer/alignment checks, `catch_unwind`, sticky poison lock) | Only boundary permitted Miri-audited `unsafe`; zero policy logic, zero TCB verification |
| **L1 Core Resource Kernel** | Owns the sole physical instances of `GenerationalArena` (non-secret heap only), `SecretArena` (all secret bytes, wired to L0), `StructuredScheduler` (host-metered fuel), `SignalCoordinator` (`Ring_Biz` / `Ring_Wal` dual rings + `ForceRevoked` timeout), and `ChaCha12` `DetRng` | `#![forbid(unsafe_code)]`; zero OS syscalls, zero wire-protocol parsing |
| **L2 Unified Capabilities & OS Sandbox** | Owns the unified capability projection chain: `B^5` negative capability lattice -> 13-bit orthogonal `CapSet` (`FsRead`/`FsWrite`, `ClockMono`/`ClockWall`, `NetLoopback`/`NetExternal`, `Stdio`/`EnvRead`/`Signal`/`Subproc`/`Ffi`/`Ai`/`Entropy`) -> `CapabilityPolicy` -> 6-class IPv4/IPv6 SSRF partition + `cap-std` directory-handle sandbox + append-only SHA-256 hash-chained audit log | Zero round-trip privilege escalation; zero audit-log clearing APIs |
| **L3 `std.*` Host Service Bridge** | Implements stateful drivers (`http`, `tls`, `sql`, `tx`, `outbox`, `cache`, `ratelimit`, `observe`, `ai`) **delegating entirely** to L1/L2; classifies all 58 `std.*` modules into 3-state `DstClass` (`PureDet` / `SimMockedDet` / `NonDetExternal`) | MUST NOT duplicate `OsIoHost`/`Arena`/`Scheduler` instances; MUST NOT expose raw `&mut Arena` bypassing secret or audit gates |
| **L4 Execution & ABI Frontend** | `UpqVm` (incremental preemptive `VmStepper`, mapping `ArithFault 0x0010..0x0015` to non-retryable `HALT`) and `NativeHostRuntime` (`CapHandle` cascading-revocation CSpace + `GFABI1`/`Outcome4`/`GFPORT1`/`BudgetEntryV1`) sharing the same L1–L3 kernel | MUST NOT trust caller-supplied `cap_mask`; MUST NOT downgrade arithmetic traps to retryable `FAIL` |
| **L5 Verification & Chaos Surface** | `SimHost`, Jepsen linearizability checker, and 3-way differential oracle | Restricted to test compilation domains; MUST NOT link into production paths without `port Sim` |

### 5.2 Tiered Zero-Compromise Zone C FFI Isolation

| Tier | Isolation Backend | Mandatory Rules & Scope |
| :--- | :--- | :--- |
| **Level 0 (Mandatory Default)** | [**`RLBox`**](https://rlbox.dev/) / `Wasm-Det` (+ Segue / ColorGuard) | All Zone C native dependencies load inside a Software Fault Isolation (SFI) sandbox by default; all cross-boundary return values carry `Untrusted<T>` |
| **Level 1 (Tier 2 `profile-hw-isolation`)** | **`MPK + Seccomp`** (x86-64) / **`CHERI`** (capability hardware) | Available when `profile-hw-isolation` is explicitly enabled; `MPK` paths `MUST` pair with `gift-mk-mpk-x86` to forbid unauthorized `WRPKRU`/`XRSTOR`. **Using ARM MTE alone as a security isolation boundary is strictly forbidden** (4-bit tags provide only 1/16 probabilistic collision resistance and serve as debugging aids only) |
| **Escape Hatch (Explicit Audit)** | **`IsolatedPool`** (separate OS process pool) / **`trusted_native.lock`** | For rare unsandboxable native drivers/libraries: `IsolatedPool` isolates faults across OS process IPC; direct linking requires per-symbol SHA-256 pinning in `trusted_native.lock` and downgrades evidence to `Trust` |

## 6. Commercially Permissive Standard Library Dependencies (Anti-NIH)

All high-frequency standard-library building blocks use mature, 100% commercially permissive open-source crates (MIT / Apache-2.0 / Unicode-3.0 compatible), forbidding NIH reimplementation and GPL dependencies:

| Capability Area | Frozen Crate | Determinism & Security Contract |
| :--- | :--- | :--- |
| Vectorized UTF-8 Validation | `simdutf8` | Linear-time branchless UTF-8 validation |
| Unicode Segmentation & Normalization | `icu_segmenter` / `icu_normalizer` (ICU4X) | Zero host system ICU dependency; cross-platform identical output |
| Regular Expressions | `regex-automata` | Strict $O(M \cdot N)$ automaton engine preventing ReDoS backtracking |
| Date, Time & Timezones | `jiff` + `tzdb-bundle-always` | Embedded deterministic tzdb eliminating host `/usr/share/zoneinfo` drift |
| Deterministic PRNG | `rand_chacha` (locked to **`ChaCha12`**) | Sole implementation of `port DetRng`, bit-identical across all 6 backends |
| Cryptographic Randomness | `getrandom` | Exposed strictly via `port CryptoRng` in Zone B/C; forbidden in Zone A |

> **Historical Diagnostics & Toolchain Anchors**: `machine/repo_fused/repo_diagnostics_crosswalk.json` preserves historical import records from the prior baseline commit, including exact matches, import-time mappings, and retirement markers. Current diagnostic semantics are defined authoritatively by `machine/diagnostics_v1.json` and the emitting compiler stages. Original digests of `stdlib.sig` and `wire_formats.schema.json` are preserved in `machine/repo_fused/repo_extra_anchors.json`.
