> **Language**: **English** | [简体中文](../../docs/i18n/zh-CN/spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md)

# Appendix A · 64-Vector Red-Team Conformance Matrix and Zero-Dependency Reference Prototype Benchmarks

| Metadata Item | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-CLEAN-SPEC-APP-A` |
| **Specification Version** | `Gift Core v1.0` (Clean Spec v1.0 SSOT) |
| **Sync Anchor** | `spec/machine/redteam_64_manifest.json` (1:1 mechanical sync across 64 vectors) |
| **Boundary Alignment** | Unified proof tiers (`T0`–`T3`), six-layer runtime stack (`RL0`–`RL5`), dual orthogonal taint lattice (`Secret<T>` × `Untrusted<T>`), frozen seams (`ABI-S1`–`ABI-S4` & `GATE-Z1`–`GATE-Z5`) |
| **Normative Language** | `MUST`, `MUST NOT`, `REQUIRED`, `SHOULD`, and `MAY` in this document are to be interpreted as described in [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |

This appendix normatively defines all 64 mechanically verifiable red-team adversarial vectors (`RT-01`–`RT-64`) for Gift Core v1.0, maintained in 1:1 parity with the machine-readable manifest `spec/machine/redteam_64_manifest.json`. All deterministic seeds follow:

$$\text{Seed}_k = \text{BLAKE3}(\text{"GIFT:REDTEAM:V1\textbackslash 0"} \parallel \text{u16\_le}(k) \parallel \text{u32\_le}(\text{profile\_epoch}))$$

## 1. Red-Team Boundary Alignment Baseline (`T0`–`T3`, Six-Layer Runtime Stack, Dual Taint Lattice & `ABI-S1`–`ABI-S4`)

1. **Unified Proof Tiers (`T0`–`T3`) & Five-Level Bounded Evidence Lattice**: Every vector verdict strictly distinguishes `T0` (wire-constant byte equivalence), `T1` (Lean 4 abstract model, zero `sorry` / zero custom axioms), `T2` (Wall 2 `GFC3-v1 Raw` + 4-gate micro-kernel independent artifact verification), `T2.5` (Rust TCB source-extraction refinement, open), and `T3` (end-to-end certified backend refinement, open), while enforcing the five-level evidence lattice `Unproved(0) < Trust(1) < Runtime(2) < Dst(3) < Proven(4)` and the anti-laundering law.
2. **Six-Layer Runtime Stack (`RL0`–`RL5`)**: Red-team vectors cover runtime execution boundaries across `RL0` (hardware ISA, `DIT`/`DOITM` constant-time execution, and architectural arithmetic), `RL1` (MVS-2A, Perceus `rc_word`, `BufLease`, and `SecretArena`), `RL2` (`UpqVm`/Direct-IR, `GFABI1` 24B `Outcome4`, and zero-padding invariants), `RL3` (structured Fork-Join, `PersistedCPS`, and `EpochLens`/`Wasm-Det` hot migration), `RL4` (deterministic replay `GFTREC01`, `GSP2`, and parallel solver determinism), and `RL5` (Zone C `port` quarantine, `SIGTERM` quiescent exit, and supply-chain capability attenuation).
3. **Dual Orthogonal Taint Lattice**: Confidentiality taint (`Secret<T>`, `pc_secret`, `.expose_scoped` `!CPS`, `Direct CT` lane) and integrity taint (`Untrusted<T>`, `GATE-Z1`–`GATE-Z2` ingress validation, `PolicyVerified` unwrapping) are strictly orthogonal in the type system and IR flags; conflation or silent unwrapping is forbidden.
4. **Dual-Namespace Seam Constraints**: Binary core extension seams are frozen at `ABI-S1` (`GFPORT1` 96B), `ABI-S2` (`BudgetEntryV1` 24B), `ABI-S3` (`GFC3-v1 Raw EXT_CALL` slots `0..=3`), and `ABI-S4` (`UpqViewV1` 208B ten-segment view); semantic anti-slippage isolation gates are frozen at `GATE-Z1`–`GATE-Z5`.

## 2. 64-Vector Red-Team Conformance Matrix (`RT-01`–`RT-64`, 8 Domains × 8 Vectors)

### 2.1 D1 · Workspace Topology, Dual-Wall Isolation & `GFC3-v1 Raw` Boundary (`RT-01`–`RT-08`)

| Vector ID | Canonical Name | Expected Oracle | Expected Diagnostic | Boundary Alignment & Verified Invariant | Gate |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-01` | `CyclicCrateDep` | `O-FAIL-CLOSED` | `E-MOD-PKG-CYCLE` | `T0`/`T2` · Rejects cross-package cyclic dependencies, preserving an acyclic workspace DAG | `S1` |
| `RT-02` | `TcbCoreOutDegree` | `O-FAIL-CLOSED` | `E-TCB-OUT-DEGREE` | `T0`/`T2` · Verifies Wall 2 root core `gift-tcb-core` maintains out-degree 0 (zero external dependencies) | `S1` |
| `RT-03` | `TcbCoreUnsafe` | `O-FAIL-CLOSED` | `E-TCB-UNSAFE` | `T0`/`T2` · Verifies all Wall 2 crates enforce `#![forbid(unsafe_code)]` | `S1` |
| `RT-04` | `Layer2CrossCoupling` | `O-FAIL-CLOSED` | `E-STAR11-COUPLING` | `T0`/`T2` · Rejects lateral coupling among Wall 1 middle-layer crates and unauthorized dependencies into Wall 2 | `S1` <!-- lint-ignore: PROF-JARGON --> |
| `RT-05` | `GiftcLinksTcbCore` | `O-FAIL-CLOSED` | `E-TCB-SELF-CERT` | `T2` · Forbids untrusted compiler `giftc` from linking `gift-tcb-core` to self-sign `Proven` | `S1` |
| `RT-06` | `Gfc3BadMagicVersion` | `O-FAIL-CLOSED` | `E-GFC3-BAD-HEADER` | `T2` · Rejects malformed `GFC3RAW\0` magic, invalid version numbers, or non-zero reserved flags | `S1` |
| `RT-07` | `Gfc3OomQuotaBypass` | `O-FAIL-CLOSED` | `E-GFC3-QUOTA` | `T2` · Rejects DoS certificates exceeding `64 MiB` payload or the `16 * bytes` step quota | `S1` |
| `RT-08` | `Gfc3Sec12VcTamper` | `O-FAIL-CLOSED` | `E-GFC3-VC-MISMATCH` | `T2` · Rejects Section 1+2 VC tampering and `GFC3-VC\0` double SHA-256 commitment mismatch | `S1` |

### 2.2 D2 · 21-Word `LL(1)`, ASI State Machine & Lossless Formatting (`RT-09`–`RT-16`)

| Vector ID | Canonical Name | Expected Oracle | Expected Diagnostic | Boundary Alignment & Verified Invariant | Gate |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-09` | `DeepNest10K` | `O-PASS` | `NONE` | `RL1` · Linear-time scanning of 10K-deep nested input without stack overflow | `S2` |
| `RT-10` | `InvalidUtf8Bidi` | `O-FAIL-CLOSED` | `E-LEX-BIDI` | Dual Taint Lattice ingress · Lexer rejects invalid UTF-8 and bidirectional control characters (Bidi smuggling) | `S2` |
| `RT-11` | `MultilineSumLeadingPipe` | `O-PASS` | `NONE` | 21-word `LL(1)` · Multiline sum type leading `\|` continuation and `VS` suppression consistency | `S2` |
| `RT-12` | `NestedBraceInParenAsi` | `O-PASS` | `NONE` | 21-word `LL(1)` · `DelimStack` ASI transitions for nested `{}` blocks inside parentheses | `S2` |
| `RT-13` | `TombstoneUnderscoreAsi` | `O-PASS` | `NONE` | Schema evolution · `#k: _` tombstone marker and nested generic `>>` logical splitting without conflict | `S2` |
| `RT-14` | `DoubleUnderscoreReject` | `O-FAIL-CLOSED` | `E-LEX-DOUBLE-UNDERSCORE` | Lexical constitution · Permanently rejects `__*` double-underscore identifiers | `S2` |
| `RT-15` | `FmtTripleGateIdempotent` | `O-PASS` | `NONE` | Lossless formatting · Triple gate for `giftc fmt` idempotence, comment preservation, and CST equivalence | `S2` |
| `RT-16` | `Gftspan1DwarfLineSync` | `O-PASS` | `NONE` | `ABI-S4` · Exact alignment between `GFTSPAN1` 8B `DebugSpan` and DWARF line tables | `S2` |

### 2.3 D3 · Type System, Four-Tier Visibility, Dual Taint Lattice & Six Boundary Gates (`RT-17`–`RT-24`)

| Vector ID | Canonical Name | Expected Oracle | Expected Diagnostic | Boundary Alignment & Verified Invariant | Gate |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-17` | `ZoneAEscapeToZoneBC` | `O-FAIL-CLOSED` | `E-ZONE-BOUNDARY` | `GATE-Z3` · Rejects Zone A calls/captures of Zone B/C effects or residual `PostMono` `PolyZone` | `S2` |
| `RT-18` | `EvidenceLaundering` | `O-FAIL-CLOSED` | `E-VER-LAUNDER` | Five-level evidence lattice · Forbids laundering `Unproved`/`Trust`/`Runtime`/`Dst` into `Proven` | `S2` |
| `RT-19` | `ExposeScopedCpsYield` | `O-FAIL-CLOSED` | `E-SEC-EXPOSE-CPS` | Dual Taint Lattice (Confidentiality) · Forbids `Secret<T>.expose_scoped` closures from crossing CPS yield points | `S2` |
| `RT-20` | `PcSecretPersist` | `O-FAIL-CLOSED` | `E-SEC-PC-PERSIST` | Dual Taint Lattice (Confidentiality) · Forbids `GSP2`/`GFTREC01`/I/O/`CowFallback` under `pc_secret = true` branches | `S2` |
| `RT-21` | `PureFrozenGenericLeak` | `O-FAIL-CLOSED` | `E-MEM-PUREFROZEN-VIOLATION` | Five-axis negative-capability lattice · Rejects interior mutability or `Secret<T>` bypassing `PureFrozen` generic/dylib boundaries | `S2` |
| `RT-22` | `CrossFilePrivateItem` | `O-FAIL-CLOSED` | `E-VIS-PRIVATE-ITEM` | Four-tier visibility lattice · Rejects cross-file access to `_`-prefixed `private(_)` items | `S2` |
| `RT-23` | `WhiteboxGfi2PrivRetest` | `O-PASS` | `NONE` | `GFI2-GUA`/`GFI2_PRIV` · White-box tests validly check private-slot digests via `HAS_PRIV_TRAILER` | `S2` |
| `RT-24` | `FacadeNonExportReject` | `O-FAIL-CLOSED` | `E-VIS-FACADE-NON-EXPORT` | Single-source facade · Rejects non-export statements or `private(_)` re-exports in `lib.gift`/`workspace.gift` | `S2` |

### 2.4 D4 · MVS-2A, Linear Unwind & `GFABI1` Layout Safety (`RT-25`–`RT-32`)

| Vector ID | Canonical Name | Expected Oracle | Expected Diagnostic | Boundary Alignment & Verified Invariant | Gate |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-25` | `StackBoundExceeded` | `O-FAIL-CLOSED` | `E-MEM-STACK-BOUND` | `RL1`/`T2` · Static high-watermark stack cost $\mathbb{C}_{\max}$ overflow fails closed in `gift-mk-memir` | `S3` |
| `RT-26` | `ZoneACowCloneDenied` | `O-FAIL-CLOSED` | `E-MEM-PROMOTE-FORBIDDEN` | `RL1` · Zone A default `never: CowClone` rejects implicit copy-on-write fallback | `S3` |
| `RT-27` | `NestedNonLifoFrozenView` | `O-PASS` | `NONE` | `RL1`/`GATE-Z4` · Exact `scoped_freeze_cnt` accounting for nested and non-LIFO `FrozenView<T>` | `S3` |
| `RT-28` | `ZstLinearAcrossGfabi1` | `O-FAIL-CLOSED` | `E-ABI-LINEAR-ZST-FORBIDDEN` | `RL2`/`ABI-S1` · Permanently forbids bare `ZstLinear` across `GFABI1` boundaries (prevents byte-forged linear tokens) | `S3` |
| `RT-29` | `PlaceTriePartialMoveShell` | `O-PASS` | `NONE` | `RL1` · Place Trie partial move and exact shell reclamation via `perceus_free_shell` | `S3` |
| `RT-30` | `RcWord32BitSatGuard` | `O-PASS` | `NONE` | `RL1` · Three-state `rc_word` 32-bit overflow saturation guard and immortalization | `S3` |
| `RT-31` | `LinearSplitStateStrict` | `O-FAIL-CLOSED` | `E-MEM-LINEAR-SPLIT-STATE` | `RL1` · Rejects linear resources ($q=1$) in split consumed/unconsumed state at CFG join points | `S3` |
| `RT-32` | `BorrowMoveWhileActive` | `O-FAIL-CLOSED` | `E-MEM-MOVE-WHILE-BORROWED` | `RL1` · Brandner 64-Loan NLL rejects moves while an active borrow is live | `S3` |

### 2.5 D5 · Completion-Based I/O, Multicore Structured Concurrency & Lossless Hot Upgrade (`RT-33`–`RT-40`)

| Vector ID | Canonical Name | Expected Oracle | Expected Diagnostic | Boundary Alignment & Verified Invariant | Gate |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-33` | `BufLease1000EarlyCancel` | `O-PASS` | `NONE` | `RL1`/`RL3` · 1,000 early cancellations of linear `BufLease<S, N>` reclaimed via `OrphanDmaTable` with zero UAF and zero leaks | `S3` |
| `RT-34` | `IoFlightInTierLStrict` | `O-FAIL-CLOSED` | `E-MEM-DMA-TIER-VIOLATION` | `RL1`/`RL3` · Forbids leaving an unfinished `IoFlight` DMA lease in a `Tier L-Strict` frame | `S3` |
| `RT-35` | `ForkJoinMixedOutcome4` | `O-PASS` | `NONE` | `RL2`/`RL3` · Deterministic Fork-Join `Outcome4` reduction under the semilattice `OK ⊑ FAIL ⊑ CANCEL ⊑ HALT` | `S3` |
| `RT-36` | `ForkJoinUninterruptibleFfi` | `O-FAIL-CLOSED` | `E-MEM-FORK-UNINTERRUPTIBLE-FFI` | `RL3`/`RL5` · Rejects uninterruptible blocking FFI calls inside structured Fork-Join scopes | `S3` |
| `RT-37` | `ZoneARawAtomicReject` | `O-FAIL-CLOSED` | `E-MEM-ATOMIC-ZONE` | `RL3` · Forbids raw atomic operations in Zone A, requiring Disjoint Fork-Join and fixed binary-tree reduction | `S3` |
| `RT-38` | `IdempotencyKeyCodeEpoch` | `O-FAIL-CLOSED` | `E-UPG-IDEMPOTENCY-EPOCH` | `RL3`/`RL4` · Forbids mixing `code_epoch` into `IdempotencyKey` to prevent duplicate charges after hot upgrades | `S3` |
| `RT-39` | `SigtermSecretArenaQuiesce` | `O-PASS` | `NONE` | `RL1`/`RL5` · `SIGTERM` shutdown path performs non-elidable `SecretArena` zeroization before `_exit(0)` | `S3` |
| `RT-40` | `WasmDetV1ColdDrain` | `O-PASS` | `NONE` | `RL3`/`RL5` · `EpochLens` live upgrade and on-demand cold draining of prior-epoch `Wasm-Det` instances | `S3` |

### 2.6 D6 · Solvers, Dual-Witness Anti-Tautology & Independent Wall 2 Verification (`RT-41`–`RT-48`)

| Vector ID | Canonical Name | Expected Oracle | Expected Diagnostic | Boundary Alignment & Verified Invariant | Gate |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-41` | `VacuousPremiseAntiTaut` | `O-FAIL-CLOSED` | `E-GFC3-MISSING-ANTI-TAUT` | `T2` · Rejects vacuous premises or tautological goals, enforcing hygienic dual-witness (`w_sat` + `w_viol`) anti-tautology | `S3` |
| `RT-42` | `WallClockTimeoutBanned` | `O-FAIL-CLOSED` | `E-VER-WALLCLOCK-BANNED` | `T2`/`RL4` · Forbids wall-clock timeouts in Wall 1/Wall 2, enforcing deterministic `Op-Count`/`rlimit` budgets | `S3` |
| `RT-43` | `Wall2NegativeFarkasTamper` | `O-FAIL-CLOSED` | `E-GFC3-FARKAS-SIGN` | `T2` · Wall 2 Gate 1 rejects tampered negative multipliers in `FARKAS_I256` steps | `S3` |
| `RT-44` | `ResCons0b111Overlap` | `O-FAIL-CLOSED` | `E-GFC3-RES-CONS` | `T2` · Wall 2 Gate 1 rejects overlapping/invalid bitmasks and conservation violations in `0b111 RES_CONS` | `S3` |
| `RT-45` | `ExtCallUnauthorizedMask` | `O-FAIL-CLOSED` | `E-MUX-EXT-MASK` | `T2`/`ABI-S3` · `gift-verdict-mux` rejects unauthorized or out-of-range `EXT_CALL` slots (`0..=3` in v1.0) | `S3` |
| `RT-46` | `PrefixVarintOverlong` | `O-FAIL-CLOSED` | `E-GFC3-OVERLONG-VARINT` | `T2` · `PrefixVarint-4` rejects all-zero low 4 bits and non-minimal overlong encodings | `S3` |
| `RT-47` | `DecideHoleStrictReject` | `O-FAIL-CLOSED` | `E-DECIDE-AMBIGUOUS` | `T2` · `--strict` and production builds fail closed on ambiguous or unresolved `decide` holes | `S3` |
| `RT-48` | `ParallelSolverBitDet` | `O-DIFF` | `NONE` | `RL4` · Parallel solving and BSP E-Graph scheduling emit bit-identical certificates across thread schedules | `S3` |

### 2.7 D7 · Zero-`rustc` Six Backends, Deterministic Arithmetic & Constant-Time Gates (`RT-49`–`RT-56`)

| Vector ID | Canonical Name | Expected Oracle | Expected Diagnostic | Boundary Alignment & Verified Invariant | Gate |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-49` | `CoreMathSubnormalNan` | `O-DIFF` | `NONE` | `RL0`/`RL2` · 6-backend `CORE-MATH` $\le 0.5\text{ ULP}$, subnormals, and Canonical qNaN bit-equality | `S4` |
| `RT-50` | `ArithFault0x0010To0x0015` | `O-DIFF` | `NONE` | `RL0`/`RL2` · `ArithFault 0x0010..0x0015` uniformly maps to `Outcome4::HALT` across all backends | `S4` |
| `RT-51` | `Shift128K0K64K128` | `O-DIFF` | `NONE` | `RL0`/`RL2` · Deterministic cross-architecture alignment on 128-bit shift boundaries (`k = 0, 64, 128`) | `S4` |
| `RT-52` | `Outcome4ZeroPad24B` | `O-DIFF` | `NONE` | `RL2`/`ABI-S1` · Bidirectional zero-padding for 24B `Outcome4` and `GFABI1` 1B `ZstImmortal` `0x00` sentinel | `S4` |
| `RT-53` | `DetRngChaCha12Vectors` | `O-DIFF` | `NONE` | `RL4` · Bit-exact cross-platform vectors for deterministic `ChaCha12` PRNG streams | `S4` |
| `RT-54` | `CtIndirectCallReject` | `O-FAIL-CLOSED` | `E-CT-INDIRECT-CALL` | `RL0` / Dual Taint Lattice · `Wall 2C v2` (`gift-mk-crypto-ct`) rejects secret-dependent indirect calls in `.text.gift_ct` | `S4` |
| `RT-55` | `StripDebugTextByteEq` | `O-PASS` | `NONE` | `RL2` · Byte-identical `.text` machine code before and after stripping debug sections | `S4` |
| `RT-56` | `WheelGlueUnder3000Loc` | `O-PASS` | `NONE` | Engineering budget · Commercial infrastructure wheel glue layer strictly `< 3,000 LOC` | `S4` |

### 2.8 D8 · Six-Way DDC, Zero-Execution Supply-Chain Sandbox & Compliance Gates (`RT-57`–`RT-64`)

| Vector ID | Canonical Name | Expected Oracle | Expected Diagnostic | Boundary Alignment & Verified Invariant | Gate |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-57` | `SixWayDdc1BitTamper` | `O-FAIL-CLOSED` | `E-DDC-HASH-MISMATCH` | `T2`/`RL5` · Six-way cross-architecture Diverse Double-Compiling (DDC) catches any 1-bit artifact divergence | `S5` |
| `RT-58` | `PkgDiamondCapClosure` | `O-FAIL-CLOSED` | `E-PKG-CAP-EXCEEDED` | `RL5`/`ABI-S2` · `GFCAS2-Pkg` 4-tuple `BLAKE3` and monotone capability attenuation across diamond dependency edges | `S5` |
| `RT-59` | `PkgZeroExecEffectTamper` | `O-FAIL-CLOSED` | `E-PKG-EFFECT-MISMATCH` | `RL5` · Zero-execution builds (no `build.rs`) reject undeclared `EffectManifest` tampering | `S5` |
| `RT-60` | `PkgWasmDetSchemaBuild` | `O-PASS` | `NONE` | `RL5` · Pure deterministic `Wasm-Det` schema codegen and offline locked builds | `S5` |
| `RT-61` | `GiftVerifierStepMemoryQuota` | `O-FAIL-CLOSED` | `E-GFC3-QUOTA` | `T2` · `gift-verifier` hard step/memory quotas and `< 1.0 s` verification SLO on reference hardware | `S5` |
| `RT-62` | `Lean4ZeroSorryAxiomCheck` | `O-PASS` | `NONE` | `T1` · Lean 4 proof library `lake exe axiom-check` verifies `0 sorry` and zero custom axioms | `S5` |
| `RT-63` | `SpdxWhitelistUnicode3` | `O-PASS` | `NONE` | Compliance · SPDX commercial allowlist check (`MIT`/`Apache-2.0`/`BSD`/`MPL-2.0`/`Unicode-3.0`) | `S5` |
| `RT-64` | `GplTransitiveDepReject` | `O-FAIL-CLOSED` | `E-LIC-FORBIDDEN` | Compliance · Rejects transitive `GPL`/`AGPL`/`SSPL`/`BSL` dependencies by default | `S5` |

## 3. Zero-Dependency Rust 2024 Reference Prototype Microbenchmarks (Non-Normative Reference)

> **Honesty Note**: The figures below are microbenchmark measurements from standalone zero-dependency Rust 2024 prototypes on a development host (Xeon 8481C / Linux x86_64). They validate algorithmic complexity lower bounds and physical memory layout feasibility only; they **do not** substitute for the `100K+`/`1M LOC` real-corpus `P2` calibration in `09` §6, nor do they claim `T2.5`/`T3` certification closure.

| Subsystem Prototype | Scale & Pass Rate | Key Measured Metrics |
| :--- | :--- | :--- |
| **`GPQ-SSA` + `0b111 RES_CONS`** | 2,363 LOC · 9/9 PASS | 3-XOR permutation verification $k=50,000$ (149,997 XORs) in `25.37 ms` (`169.1 ns/op`); all 5 tamper classes synthesize 64-bit counterexamples |
| **`CausalFrame` + `GFVM1 ≅ Native`** | 2,915 LOC · 7/7 PASS | 1,000 `PCT-d` interleavings totaling 34,895 steps with 100% bit-exact parity between `GFVM1` and `Native`; `EpochLens` live upgrade passed |
| **Frontend/Midend Pathological Kernels** | 4/4 PASS | Tarjan UF-DAG vs Robinson `35,440.4×`; Semi-NCA+Euler vs CHK `26.2×` (queries `1,606.6×`); Brandner NLL vs HashSet `68.6×–220.0×`; Oppen `flat_width` `fmt` `1,399.4×` |
| **Hardened Solver + `wall2a-gfc3`** | 666 SLOC · 10/10 PASS | Hub-Projection Octagon `89.9×` (fill-in edges `-100%`); QuickXplain queries `-7.21×`; `wall2a-gfc3` halted `11.77 MB` DoS at step 128 |
| **Deep Fusion Engine + Wall 2B/2C** | 26/26 PASS | `WeightedEGraph` 50K-node GVN `87.69 ms`; Single-Spine 5-pass fusion `2.34×` speedup; 715B cert export `18 µs` / verify `14 µs` (9/9 re-signed tampers rejected) |
| **`Wasm-Det` / Evidence / `GFCBOR1-SKIP`** | 200+ tests PASS | 44 nodes direct-emitted to 279B `.wasm` in `0.300 µs` (509/509 vector parity); monomorphized Evidence Passing `12.66 ns` (`1.00×` direct call); `Hybrid-SemiNCA-BLT` adversarial graph `17.71×`; `GFCBOR1-SKIP` `248.4×` |
| **RV64IMAC Direct Machine-Code Emission** | 4,005 LOC · 5/5 PASS | 573 vectors / 39,815 RV64IMAC instructions 100% bit-exact, `64.08 M insts/s`, 5/5 tamper rejections |
| **Hardware Lower-Bound Base (BLAKE3/SWAR/Varint)** | 1,606 LOC · 5/5 PASS | BLAKE3 `570.59 ns` vs SHA-256 `3,693.85 ns` (`6.47×`); Eytzinger-16 vs `BTreeMap` `2.61×–2.70×`; SWAR `1,325.85 MB/s` (`1.62×`); `PrefixVarint-4` `3.94 ns/el` (`1.67×`, `1.11× H_0`) |
| **End-to-End Compile + Verify + Wasm Execution** | 5,174 LOC · 9/9 PASS | Zero-mock end-to-end mean `45.67 µs`; Perceus reuse heap locked at `32 B` (`cow=0`) |
| **Completion I/O `BufLease` + `VeriISLE`** | 1,693 LOC · 4/4 PASS | 1,000 early-cancelled `io_uring` `BufLease` ops (`UAF=0, Leaks=0, Pin=0`) in `858 µs`; `VeriISLE` BV checks 6/6 proved + 2/2 defects caught (`2 µs`/`8 µs`) |
| **Linear Early Exit / Partial Move + `Wall 2C v2` CT** | 2,506 LOC · 14/14 PASS | Linear early exit / partial move 8/8 + `Wall 2C v2` RV64IMAC side-channel rejection 6/6 |
| **16B `UpqNode` Bit Budget & `LL(1)` Check** | 7/7 + 0 conflicts PASS | All 16B `UpqNode` static assertions passed; 21-word grammar has 0 `FIRST/FIRST` conflicts |

## 4. `GIFT-BENCH-100` External Evaluation Benchmark Scope

`GIFT-BENCH-100` (10 tiers × 10 tasks) and the 5 everyday business kernels (REST/CRUD order service, timeout-retry state machine, streaming cleaning pipeline, binary protocol parser, and concurrent worker pool) belong exclusively to a 100% zero-intrusion external benchmark suite used for real MDL friction calibration (`P2-4` in `09` §6), and never enter the Core language or runtime dependency tree.
