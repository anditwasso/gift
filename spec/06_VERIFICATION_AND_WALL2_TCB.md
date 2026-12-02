> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/06_VERIFICATION_AND_WALL2_TCB.md)

# 06 · Formal Verification Engine, Evidence Lattice & 4-Gate 12-Microkernel Wall-2 TCB Specification

| Metadata | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-CLEAN-SPEC-06` |
| **Specification Version** | `Gift Core v1.0` (Clean Spec v1.0 SSOT) |
| **Status** | `Normative` |
| **Scope** | Five-plane trust boundary, proof tiers (`T0..T3`), evidence lattice, dual-witness anti-vacuity, Wall 1 solvers & cost bridge, `GFC3-v1 Raw`, Wall-2 12+3 microkernels & `VerdictMux`, Lean 4 three-axiom boundary, and `Wall 2C v2` |
| **Normative Language** | The key words `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHOULD`, and `MAY` in this document are to be interpreted as described in [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |

## 1. Five-Plane Trust Boundary, Proof Tiers & Evidence Lattice Constitution

### 1.1 Five-Plane Trust Boundaries (Strictly Disjoint MECE Partition)

The entire Gift verification and execution ecosystem `MUST` be partitioned into five strictly disjoint trust planes; every component, file, and check belongs to exactly one plane:

| Plane | Trust Property | Dependency Direction & Permitted Duties | Absolute Prohibitions |
| :--- | :---: | :--- | :--- |
| **Plane 0 · Wall 0 (External AI / Human Proposal Layer)** | Untrusted (`Unproved`) | Proposes source code, contracts, lemmas, `decide` candidates, and human sign-offs exclusively via CLI/MCP | Strictly forbidden from entering the compiler, solvers, or Wall-2 TCB internals |
| **Plane 1 · Wall 1 (Untrusted Production Layer: `giftc`, `gift-verify`, Solvers, Optimizers)** | Untrusted (`0 TCB`) | May invoke `z3`/`cvc5`/`carcara`/`cranelift`/`egg` under whitelisted features; **zero dependency edges pointing into Wall 2** (`E-STAR11-COUPLING`) | `MUST NOT` self-certify `Proven` (`E-TCB-SELF-CERT`), forge `GateReport`, or substitute boolean summaries for Wall-2 raw-byte re-parsing <!-- lint-ignore: PROF-JARGON --> |
| **Plane 2 · Wall 2 (Physically Isolated Verification Root: 15 TCB Crates)** | Independent Trusted Verification Root | `#![no_std]` libraries, `#![forbid(unsafe_code)]`, literally **0 external dependencies**, **0 inline tests**, **zero arbitrary SLOC caps**, DAG depth `<= 2`, universal `deny(indexing_slicing, unwrap_used, expect_used, panic, unreachable)` | `MUST NOT` run SMT search, LP solving, backtracking, wall-clock timing (`E-VER-WALLCLOCK-BANNED`), read `.gift_cache`, or blindly trust Wall 1 summary structs |
| **Plane 3 · Lean 4 Formal Proof Plane (`proofs/lean4/`)** | Metatheory & Extraction Oracle | Permits only the three standard Lean 4 axioms (`propext`, `Classical.choice`, `Quot.sound`); `0 sorry`, `0` custom `axiom`, `0 unsafe`, `0 partial` | `MUST NOT` conflate `T0`/`T1` with `T2.5`/`T3`, or leave orphan `.lean` files uncovered by `AxiomCheck` |
| **Plane 4 · Runtime & Hardware Execution Plane (`gift-runtime`, Zone A/B/C, CPU/OS)** | Runtime / Simulation Safeguards | Enforces `Outcome4` traps, `checked_*`, `within` quotas, `SecretArena`, `DIT`/`DOITM`, and DST simulation | `MUST NOT` launder `Runtime`/`Dst`/`Trust` into `Proven` (`E-VER-EVIDENCE-LAUNDERING`, `E-VER-LAUNDER`) |

### 1.2 Unified Proof-Tier Ladder (`T0..T3` Strictly Bound to `L2.5`) & Orthogonal Namespaces

To permanently eliminate cross-axis `L0..L4` collisions, four orthogonal namespaces are strictly isolated: proof tiers use the **`T`** prefix (`T0 / T1 / T2 / T2.5 / T3`), Causal Quadruple pipeline layers use the **`CQ`** prefix (`CQ0..CQ3`), architectural layers use the **`ARCH`** prefix (`ARCH-0..ARCH-7`), and supply-chain provenance levels use the **`SLSA`** prefix (`SLSA-L1..SLSA-L4`).

| Proof Tier | Canonical Enum ID | Historical Alias Boundary | Proof Subject | Mechanized Verification Artifact | Current Status |
| :---: | :--- | :--- | :--- | :--- | :--- |
| **`T0`** | `T0_ConstantParity` | *NEVER called `L2.5`* | Literal equality of wire constants, opcodes, bitmasks, and domain-separation tags between Rust TCB and Lean | Automated byte-level constant parity check + Lean wire-constants module | **Verified** (28 wire constants) |
| **`T1`** | `T1_AbstractModel` | `L1` | Internal consistency of language semantics, MVS-2a, distributed protocols, and abstract Wall-2 models | `proofs/lean4/Gift/**/*.lean` (`0 sorry`, `0` custom axioms) | **Verified** (abstract model layer) |
| **`T2`** | `T2_ArtifactCert` | `L2` | Per-artifact contract, IR, memory, and machine-code properties independently verified by physically isolated Wall 2 | `GFC3-v1 Raw` + 4-gate `VerdictMux` bundle verification | **Partially Ready** (Gate 1 ready; Gates 2–4 in progress) |
| **`T2.5`** | `T2_5_ExtractedTcb` | **`L2.5` (sole reserved alias)** | Functional refinement equivalence of real Rust Wall-2 implementations (`gift-tcb-core`, `gift-verdict-mux`) extracted via Charon/Aeneas | Charon LLBC + Aeneas Lean 4 extraction refinement theorems | **Open (0%)** |
| **`T3`** | `T3_CertifiedCodegen` | `L3` | End-to-end bisimulation or translation validation from `.gift` source semantics through optimized IR to target machine code | Concrete small-step backend bisimulation refinement proofs | **Open (0%)** |

### 1.3 Unified Bounded Evidence Lattice and Orthogonal Gate Polarity

All static, runtime, simulation, and Wall-2 verification verdicts `MUST` belong to the same bounded meet-semilattice $(\mathcal{E}_5, \sqcap, \bot, \top)$. Composite verdicts `MUST` compute the infimum `meet(a, b) = min(a, b)` over all required sub-items, empty-set aggregation `MUST` return bottom `Unproved` ($\bot$), and evidence laundering is strictly forbidden (`E-VER-EVIDENCE-LAUNDERING`, `E-VER-LAUNDER`):

$$\bot = \mathbf{Unproved}\;(0) \;\prec\; \mathbf{Trust}\;(1) \;\prec\; \mathbf{Runtime}\;(2) \;\prec\; \mathbf{Dst}\;(3) \;\prec\; \mathbf{Proven}\;(4) = \top$$

| Code | Canonical Level | Semantic Boundary & Alias Mapping | Sole Legal Producing Plane | Applicable Zone Baseline |
| :---: | :--- | :--- | :--- | :--- |
| `0` | **`Unproved`** ($\bot$) | Rejected, malformed, budget-exhausted, unchecked, or empty-aggregation result | Any failure or empty aggregation | Uniformly rejected in strict/prod mode |
| `1` | **`Trust`** (also explicit `Trusted` waiver) | Explicitly audited and signed external assumption (Zone C FFI, `allow_legacy_cpu_ct = true`, signed waiver) | Plane 0 / Plane 4 explicit waiver | Zone C or explicit waiver config only |
| `2` | **`Runtime`** | Enforced by deterministic runtime defenses (`checked_*`, `within` quotas, `Outcome4::HALT`) | Plane 4 runtime | Zone B/C (silent downgrade forbidden in strict Zone A) |
| `3` | **`Dst`** | Validated by seed-locked Deterministic Simulation Testing and fault injection (`GFTREC01`) | Plane 4 DST engine | Zone B (subject to coverage gates) |
| `4` | **`Proven`** ($\top$) | Verified fail-closed by physically isolated Wall-2 TCB (`GFC3-v1` + Gates 1–4) | **Plane 2 (Wall 2) exclusively** | Default target for strict Zone A/B/C |

**Strict Orthogonality of Gate Polarity and Evidence Strength**: The `VerdictMux` gate status `GateStatus ::= Passed (1) | Refuted (2) | Malformed (3) | Inconclusive (4)` expresses only four-state pass/refute/malformed/inconclusive polarity and `MUST NOT` overload `Proven` as a pass flag; any `Refuted`, `Malformed`, or `Inconclusive` gate `MUST` reject the final `OverallVerdict` and clamp aggregated evidence to `EvidenceLevel::Unproved` (`0`).

## 2. Hygienic Per-Obligation Dual-Witness Anti-Vacuity, Wall 1 Solvers & Cost Bridge

### 2.1 MECE Contract Classification Aligned with the 21-Keyword Lexical Constitution

The Wall 1 verification-condition generator `MUST` lower source contracts through a single typed frontend path, strictly forbidding non-constitution keywords outside the 21-keyword frozen lexicon (no `require`/`ensure`) and separating declarative contracts from control-flow guards:

| Keyword | Canonical Class | Formal Verification Obligation $(P, G)$ | Hygienic Premise Scope (No Self-Assumption) |
| :--- | :--- | :--- | :--- |
| **`always`** | Single-state type/module invariant $I(s)$ | Base $\text{Init}(s_0) \implies I(s_0)$; inductive step $I(s) \land \text{Trans}(s, s') \implies I(s')$ | Includes only pre-state and prior invariants; `MUST NOT` self-inject the target $I$ into its own premise $P$ |
| **`keep`** | Cross-transition relation / conservation law $R(s, s')$ | $I(s) \land \text{Trans}(s, s') \implies R(s, s')$ | Pre-state invariant $I(s)$ and transition relation $\text{Trans}(s, s')$ |
| **`never`** | Forbidden-state predicate $F(s)$ (dual of `always`) | $I(s) \land \text{Trans}(s, s') \implies \neg F(s')$ | Same as `always`, with proof goal $G = \neg F$ |
| **`check`** | Control-flow early-exit guard (non-declarative) | Runtime or static interval discharge (`Outcome4`) | Local control-flow path condition |

### 2.2 Per-Obligation Hygienic Dual-Witness Anti-Vacuity (`w_sat` + `w_viol`)

For any verification obligation $(P, G)$, the three satisfiability queries $(\text{SAT}(P),\; \text{SAT}(\neg G),\; \text{UNSAT}(P \land \neg G))$ partition all outcomes into five strictly mutually exclusive and collectively exhaustive verdict classes:

1. **`ValidNonVacuous`**: $\text{SAT}(P) \land \text{SAT}(\neg G) \land \text{UNSAT}(P \land \neg G)$ — the sole class permitted to issue a `Proven` certificate; must carry a premise-satisfiability witness **`w_sat`** ($w_{\text{sat}} \models P$), a goal non-tautology witness **`w_viol`** ($w_{\text{viol}} \models \neg G$), and a genuine `GFC3-v1 Raw` refutation proof of $P \land \neg G$ (forged complementary clause pairs bypassing solving are strictly forbidden).
2. **`VacuousPremise`**: $\text{UNSAT}(P)$ — contradictory premise causes vacuity; fail-closed reject (`E-GFC3-MISSING-ANTI-TAUT`).
3. **`TautologicalGoal`**: $\text{SAT}(P) \land \text{UNSAT}(\neg G)$ — trivially tautological goal degrades the contract; fail-closed reject (`E-GFC3-MISSING-ANTI-TAUT`).
4. **`Refuted`**: $\text{SAT}(P \land \neg G)$ — concrete counterexample model $w_{\text{cex}} \models P \land \neg G$ (simultaneously witnessing `w_sat` and `w_viol`); fail-closed reject with concrete counterexample projected via `GFTSPAN1`.
5. **`Inconclusive`**: Any of the three queries returns `Unknown` (budget exhaustion, incomplete theory, or infrastructure abort) — fail-closed uniformly; `Unknown` `MUST NOT` be conflated with `Unsat` or `VacuousPremise`.

### 2.3 Wall 1 Untrusted Solver Engine & Deterministic Budget Iron Law

1. **Strict Ban on Wall-Clock Timeouts**: The entire Wall 1 pipeline (Tier 1 in-process solver, Tier 2/3 persistent subprocess pool, and MUS diagnoser) `MUST NOT` use system wall-clock time as a termination or fallback criterion (`E-VER-WALLCLOCK-BANNED`). Tier 1 enforces deterministic `Op-Count` as its hard cap; Tier 2/3 external solvers (`z3`/`cvc5`) explicitly lock `rlimit` and `random_seed = 0` and read back actual `rlimit` usage; if the host supervisor sends `SIGKILL` to a deadlocked subprocess, it `MUST` immediately short-circuit with `InfraAbort`, never silently falling back to the built-in solver or writing to cache.
2. **Five-Way MECE `UnknownReason`**: Solver unknown reasons `MUST` partition into five mutually exclusive variants: `BudgetExhausted` (deterministic `Op-Count`/`rlimit` exhausted), `IncompleteTheory` (out-of-fragment such as `QF_NIA`/quantifiers), `BackendUnavailable` (external solver not installed), `ProofVerificationFailed` (external `unsat` lacks a valid `carcara`/`GFC3` certificate or external `sat` model fails concrete evaluation on the original unsimplified VC), and `InfraAbort` (host killed a wedged subprocess). Strict mode `MUST NOT` accept bare certificate-less external `unsat`.
3. **Default Scheduling & `decide` / MARCO Soundness**: The portfolio executes in `Tier1 -> External` order by default; `range_cert` belongs to Wall 1 (`0 TCB`), locks packed Octagon components at **$W_{\max} = 16$**, and `MUST` lower its interval-elimination conclusions to `GFC3-v1` `FARKAS_I256` steps verified by Wall 2. When `decide` phase 2 (uniqueness check `?h != M1`) returns `Unknown`, it `MUST` fail-closed with `E-DECIDE-FUEL-EXHAUSTED` (never promoting `Unknown` to `Unique`). The MARCO enumerator oracle `MUST` be three-valued (`Sat | Unsat | Unknown`), aborting immediately on `Unknown` rather than treating it as `Unsat`.

| Tier | Component Engines | Deterministic Hard Bounds & Certificate Bridge |
| :--- | :--- | :--- |
| **Tier 1 (In-Process `<5ms`)** | Presolver + `QF_IDL` + Packed Octagon (**$W_{\max} = 16$**) + EUF + 2-Rule ADT + AARA $d \le 2$ LP | Immediately `Escalate`s on `QF_NIA`, quantifiers, or oversized components; `Sat` counterexamples `MUST` concretely verify on the original unsimplified VC; emits `GFC3-v1 Raw` directly on success |
| **Tier 2 (Persistent Subprocess Pool)** | `z3 -in -smt2` / `cvc5 --incremental --lang smt2` + **`carcara`** proof elaborator | Zero C++ FFI linkage; `cvc5` Alethe proofs are elaborated by `carcara` into `GFC3-v1 Raw`; bare `unsat` is forbidden in strict mode |
| **Tier 3 (Async CLI/CI)** | Z3 Spacer CHC inductive-invariant and liveness synthesis | Synthesized invariants `MUST` be re-injected as explicit VCs and exported as `GFC3-v1 Raw` before entering Wall 2 |
| **MUS Diagnoser** | `QuickXplain` (single MUS) + `MARCO` (multi-MUS/MCS) | Hard cap **`max_mus = 3`**, three-valued oracle, governed by independent deterministic `Op-Count`/`rlimit` budgets |

### 2.4 Five-Dimensional Cost Monoid Decomposition & Wall 1 → Wall 2 Cost Certificate Bridge

To preserve algebraic soundness of AARA potential conservation, the 5D cost monoid `MUST` decompose as the direct product of an additive submonoid and a high-watermark submonoid:

$$\mathbb{C} \;=\; \underbrace{(\mathbb{N}^4,\; \mathbf{0},\; +)}_{\mathbb{C}_{\text{add}} = (\kappa_{\text{steps}}, \kappa_{\text{alloc}}, \kappa_{\text{cow}}, \kappa_{\text{io}})} \;\times\; \underbrace{(\mathbb{N},\; 0,\; \max)}_{\mathbb{C}_{\max} = (\kappa_{\text{stack}})}$$

- **Additive Cost $\mathbb{C}_{\text{add}}$**: Wall 1 solves fixed-degree $d \le 2$ rational LPs and lowers dual Farkas witnesses into `FARKAS_I256` and single-bit `RES_CONS` steps inside `GFC3-v1 Raw` for linear-time Gate 1 verification (reporting `E-COST-BOUND-UNPROVABLE` if undischarged); $\kappa_{\text{cow}} = 0$ is concurrently audited by Gate 2 (`gift-mk-memir`).
- **High-Watermark Stack Cost $\mathbb{C}_{\max}$**: Never conflated into additive AARA potential; Gate 2 (`gift-mk-memir`) computes the longest path over the static call-graph DAG and strictly verifies `max_stack <= 16_384` (`E-MEM-STACK-OVERFLOW`).

## 3. Wall-2 12+3 Zero-Dependency Microkernel Topology & `GFC3-v1 Raw` Contract

### 3.1 Tier 0: `gift-tcb-core` and Frozen `GFC3-v1 Raw` Wire Protocol

1. **Hard Security Invariants & Cryptography**: `gift-tcb-core` enforces the Wall-2 hard security invariants: `#![no_std]`, `#![forbid(unsafe_code)]`, literally **0 external dependencies**, **0 inline tests**, **zero arbitrary SLOC caps**, and inlined pure-Rust FIPS 180-4 SHA-256 (`bin/gift-verifier` enforces the same zero-external-dependency, `#![forbid(unsafe_code)]`, 0 inline tests, and zero arbitrary SLOC caps invariants).
2. **48-Byte Fixed Little-Endian Header & Anti-Tamper Digest Binding**:
   - `0x00..0x08` `magic = "GFC3RAW\0"`; `0x08..0x0A` `version = 1`; `0x0A..0x0C` `flags` (Bit 0 `REQ_ANTI_TAUT = 0x0001` requires `w_sat`, Bit 1 `REQ_DUAL_WITNESS = 0x0002` requires both `w_sat` and `w_viol`, Bits 2..15 reserved all-`0` i.e. mask `0xFFFC`, non-zero reports `E-GFC3-BAD-HEADER`); `0x0C..0x10` `payload_len` (hard cap `64 MiB`); `0x10..0x30` `cert_sha256` (32B).
   - **Full Header + VC + Proof-Stream Anti-Malleability Commitment**: `vc_sha256 = SHA-256("GFC3-VC\0" || u64_le(|sec1|) || sec1 || u64_le(|sec2|) || sec2)`; header `cert_sha256` `MUST` match `SHA-256("GFC3-CERT-v1\0" || artifact_sha256 || header[0..16] || vc_sha256 || u64_le(|sec3|) || sec3)` (preventing both `flags` and section-3 malleability; mismatch reports `E-GFC3-VC-MISMATCH`).
3. **Three-Section Gapless Payload & Caller-Supplied Workspace**:
   - **Section 1** (`term_count: PrefixVarint-4` + topologically ordered Term DAG, `child_id < node_id`, cap `262_144`);
   - **Section 2** (`input_clause_count: PrefixVarint-4` + `[clause_flags:u8][lit_count:PV4][lit:PV4; lit_count]`, cap `131_072`): `clause_flags` is strictly MECE three-valued `{0x00 = negated goal !G, 0x01 = IS_PREMISE (P), 0x02 = IS_GOAL (G)}` (setting both bits `0x03` or any high bit `0xFC` is rejected with `E-GFC3-BAD-HEADER`);
   - **Section 3** (8-opcode linear proof-step stream, cap `524_288`, terminating with `remaining == 0 && derived_empty_clause == true`).
   - **Deterministic `u64` Quota & `#![no_std]` Workspace**: Total step quota `16u64 * (48u64 + payload_len as u64)`, charging every `FARKAS_I256` multiply-add, every `EQ_CHAIN` hop, and every `S3 EXT_CALL` internal step (overflow reports `E-GFC3-QUOTA`); to cover full normative capacity without heap allocation, `gift-tcb-core` `SHOULD` execute over a caller-provided `#![no_std]` slice workspace `Gfc3Workspace<'w>`.
4. **Strict MECE 8-Opcode × `sub5` Partition (Eliminating `RES_CONS` Bitmask Laundering)**:

| Opcode (`tag[7:5]`) | Name | Legal `sub5` (Strictly Disjoint) | Illegal/Reserved `sub5` Handling | Emits Clause | May Derive `[]` |
| :---: | :--- | :--- | :--- | :---: | :---: |
| `0b000` | `RUP_ADD` | `0` (Hinted-RUP LRAT) | `1..=31` rejected (`E-GFC3-BAD-HEADER`) | Yes | When `lit_count == 0` |
| `0b001` | `EQ_CHAIN` | `0` (transitivity `TRANS`), `1` (congruence `CONG`) | `2..=31` rejected (`E-GFC3-BAD-HEADER`) | Yes | No |
| `0b010` | `ADT_RULE` | `0` (`ADT_DISJOINT`), `1` (`ADT_INJECT`) | `2..=31` rejected (`E-GFC3-BAD-HEADER`) | Yes | No |
| `0b011` | `FARKAS_I256` | `0` (derives `[]`), `1` (derives `Le`) | `2..=31` rejected (`E-GFC3-FARKAS-SIGN` / `E-GFC3-BAD-HEADER`) | Yes | When `sub5 == 0` |
| `0b100` | `ANTI_TAUT` | `0` (`w_sat` verifies all `IS_PREMISE` true), `1` (`w_viol` verifies at least one `IS_GOAL` false, including `ADT_PROJ` evaluation) | `2..=31` rejected (`E-GFC3-MISSING-ANTI-TAUT`) | No | No |
| `0b101` | `DEL` | `0` (explicitly releases clause slot) | `1..=31` rejected (`E-GFC3-BAD-HEADER`) | No | No |
| `0b110` | `EXT_CALL` | `0..=3` (strictly aligned with 4-slot `invoked_ext_mask` `0x000F`: `0=ext-interval-pade`, `1=ext-polycone-sos`, `2=ext-lyapunov-cbf`, `3=ext-aara-log`) | `4..=31` rejected (`E-MUX-EXT-MASK`) | Yes | When `out_lit_count == 0` |
| `0b111` | `RES_CONS` | **Strict single-bit mutually exclusive selector**: `0x01` (non-negative lower bound), `0x02` (transition linear conservation), `0x04` (budget closure) | `0x00`, composite bitmasks (`0x03`/`0x05`/`0x06`/`0x07`), and `8..=31` rejected (`E-GFC3-RES-CONS`) | Yes | No |

- **Terminal Dual-Witness Gate**: At the end of Section 3, if `REQ_ANTI_TAUT` is set without observing a valid `sub5 = 0` (`w_sat`), or if `REQ_DUAL_WITNESS` is set without observing both a valid `sub5 = 0` (`w_sat`) and a valid `sub5 = 1` (`w_viol`), verification `MUST` immediately reject with `E-GFC3-MISSING-ANTI-TAUT`.

### 3.2 4-Gate 12-Microkernel Normative Partition (`mk_mask` Bits `0..12` + Reserved Bits `13..15`)

Wall 2 comprises **15** zero-external-dependency crates: `gift-tcb-core` (Bit 0), 12 domain microkernels with zero horizontal dependencies between them (Bits 1..12), `gift-verdict-mux`, and `bin/gift-verifier` — all governed by the Wall-2 hard security invariants (**0 external dependencies**, `#![no_std]` libraries, `#![forbid(unsafe_code)]`, **0 inline tests**, and **zero arbitrary SLOC caps**). Every microkernel `MUST` independently re-parse and verify raw artifact bytes, never exporting placeholder `verify_stub` functions or trusting Wall 1 summary booleans.

The four top-level gates form a **100% mutually exclusive and collectively exhaustive partition** of `MK_VALID_MASK = 0x1FFF` (Bits `0..12`: pairwise bitwise AND is always `0`, four-gate bitwise OR equals `0x1FFF`; Bits `13..15` i.e. `0xE000` are permanently reserved all-`0`):

| Top-Level Gate | `GateId` Bit | Exclusive `allowed_mk_mask` | Owned Microkernels (`mk_mask` Bit) | Core Raw-Byte Audit Responsibilities |
| :--- | :---: | :---: | :--- | :--- |
| **Gate 1 (`Gate1Gfc3`)** | `0x01` | `0x0001` | `gift-tcb-core` (Bit `0`) | Verifies `GFC3-v1 Raw` proof streams, dual-witness anti-vacuity, single-bit `RES_CONS`, and `S3` extension calls (the sole gate permitted a non-zero `invoked_ext_mask`) |
| **Gate 2 (`Gate2SrcMem`)** | `0x02` | `0x0006` | `gift-mk-src-za` (Bit `1`), `gift-mk-memir` (Bit `2`) | Physically independently parses raw Zone A UTF-8 source bytes from disk; decodes raw `MEMIR1` to audit linear $\Box_1$ consumption closure, zero `CowFallback`, and DAG max stack `<= 16_384` |
| **Gate 3 (`Gate3MachSec`)** | `0x04` | `0x1878` | `gift-mk-mach-rv64` (Bit `3`), `gift-mk-mach-a64` (Bit `4`), `gift-mk-mach-x86` (Bit `5`), `gift-mk-mach-wasm` (Bit `6`), `gift-mk-mpk-x86` (Bit `11`), `gift-mk-crypto-ct` (Bit `12`) | Audits RV64/AArch64/x86-64/Wasm deterministic machine-code instruction whitelists and stack-frame integrity; scans executable sections to ban unauthorized `WRPKRU`/`XRSTOR`; audits `.text.gift_ct` raw machine code against `G-CT-1..4` |
| **Gate 4 (`Gate4Domain`)** | `0x08` | `0x0780` | `gift-mk-epoch-lens` (Bit `7`), `gift-mk-gpu-spirv` (Bit `8`), `gift-mk-mmio-svd` (Bit `9`), `gift-mk-rtic-srp` (Bit `10`) | Audits bidirectional epoch-migration conservation, SPIR-V structured CFG and barrier consistency, `gift.lock`-anchored SVD MMIO register permissions, and SRP priority ceilings with single-stack deadlock freedom |
| **Reserved Bit Check** | `0xF0 = 0` | `0xE000 = 0` | Bits `13..15` permanently reserved `0` | Any non-zero reserved bit fails closed (`E-MUX-EXT-MASK` / `E-GFC3-BAD-HEADER`) |

### 3.3 Tier 2: `gift-verdict-mux` Stateless 4-Gate Verdict Aggregator

`gift-verdict-mux` (0 external dependencies, `#![no_std]`, `#![forbid(unsafe_code)]`, 0 inline tests, zero arbitrary SLOC caps) `MUST` enforce the following five non-bypassable aggregation invariants:

1. **Gate-Ownership Anti-Forgery**: Every `GateReport` `MUST` satisfy `r.mk_mask != 0 && (r.mk_mask & !r.gate.allowed_mk_mask()) == 0`, preventing lower-privilege gates from forging another gate's bitmask.
2. **Extension-Mask Isolation**: Only `Gate1Gfc3` may carry a non-zero `invoked_ext_mask`; any non-Gate-1 report with `invoked_ext_mask != 0`, or any report setting reserved bits `0xFFF0` or exceeding the active Profile's allowed subset, fails with `E-MUX-EXT-MASK`.
3. **`domain_tag` Whitelist Validation**: `VerdictMux::record` `MUST` verify that `report.domain_tag` strictly matches its owning `GateId` or a legal microkernel tag under that gate, rather than merely checking non-emptiness.
4. **Sealed Receipt Construction**: `GateReport` fields `MUST` remain private, constructible exclusively via the sealed `CoreReceipt` constructor `GateReport::from_receipt(...)`, preventing untrusted callers from forging `Proven` reports (`E-TCB-SELF-CERT`).
5. **Full-Field Attestation Digest**: `attestation_sha256` `MUST` deterministically cover all security-relevant fields `(gate, status, evidence, mk_mask, invoked_ext_mask, domain_tag_len, domain_tag, witness_digest)`, preventing distinct `EvidenceLevel` or `mk_mask` values from colliding onto the same digest.

## 4. Zero-Circular-Trust Chain Proof & Six Covert Cycle-Breaking Iron Laws

The Wall-2 trust dependency graph $G_{\text{TCB}}$ strictly satisfies the tiered partial order $E_{\text{TCB}} \subseteq (V_2 \times V_1) \cup (V_2 \times V_0) \cup (V_1 \times V_0)$, with **zero cycles and maximum path depth strictly equal to 2** (violations report `E-TCB-OUT-DEGREE`); Plane 1 (Wall 1) has zero incoming trust edges from $V_{\text{TCB}}$.

| ID | Covert Cycle Risk | Mandatory Cycle-Breaking Iron Law |
| :--- | :--- | :--- |
| **AC-1** | Hardware SVD description drift cycle | SVD file SHA-256 `MUST` be statically anchored in `gift.lock`; runtime-synthesized inputs are rejected |
| **AC-2** | Frontend parser collusion cycle | `gift-mk-src-za` (Gate 2) physically independently reads raw UTF-8 bytes from disk with zero shared Wall 1 frontend |
| **AC-3** | Bootstrap Trusting-Trust cycle | Wall-2 release binaries `MUST` pass 3-way heterogeneous bootstrap DDC (integrated into cross-architecture DDC CI; mismatch reports `E-DDC-HASH-MISMATCH`) |
| **AC-4** | Shared algebra library between solver and checker | Wall 1 and Wall 2 share zero crates and communicate strictly via raw `GFC3-v1 Raw` byte streams |
| **AC-5** | Proof-cache replay / poisoning cycle | Wall 2 is completely stateless and never reads `.gift_cache`; all inputs recompute SHA-256 directly from raw artifacts |
| **AC-6** | Evidence-lattice self-laundering cycle | `gift-verdict-mux` synthesizes `ProfileVerdict` via the 5-level bounded lattice infimum; no `Unproved`/`Trust`/`Runtime`/`Dst` gate can ever be overridden to `Proven` (`E-VER-EVIDENCE-LAUNDERING`) |

## 5. Lean 4 Formal Proof Plane & Three-Axiom Boundary

`proofs/lean4/` hosts Plane 3's formal metatheory and mechanized extraction verification; its trusted base and coverage boundaries `MUST` obey four iron laws:

1. **Three-Axiom Hard Whitelist**: `lake exe axiom-check` (`proofs/lean4/Audit/AxiomCheck.lean`) `MUST` permit only the three standard Lean 4 kernel axioms — **`propext`**, **`Classical.choice`**, and **`Quot.sound`**. Any declaration or transitive dependency introducing `sorryAx`, custom `axiom`, `unsafe`, `partial`, or `native_decide` (`Lean.ofReduceBool` / `Lean.trustCompiler`) immediately fails audit (`E-TCB-UNSAFE`).
2. **100% Disk-to-Import Coverage**: CI `MUST` enumerate every `.lean` source file under `proofs/lean4/Gift/` and verify 100% membership in the transitive import closure of `Gift.lean` and the audit scope of `AxiomCheck` (eliminating orphan disk files bypassing axiom checks).
3. **Mandatory Proof-Tier & Non-Goals Declarations**: Every Lean proof module `MUST` declare its exact evidence tag (`T0_ConstantParity`, `T1_AbstractModel`, `T2_5_ExtractedTcb`, or `T3_CertifiedCodegen`) and explicit `Non-Goals` boundaries. Wire-constant parity modules belong strictly to **`T0`** and abstract language/algorithm/Wall-2 models belong strictly to **`T1`**; neither may be claimed as `T2.5` (`L2.5`) or `T3`.
4. **Module Classification Baseline (Full 96 `.lean` File Coverage)**: `1` `T0` wire-constant parity module, `93` `T1` abstract formal models, and `2` audit suites (`AxiomCheck.lean`, `GoldenVectors.lean`), totaling `96` `.lean` files; `T2.5` (Charon/Aeneas extraction of real Rust TCB) and `T3` (end-to-end backend bisimulation) currently stand at `0` modules and remain publicly marked open.

## 6. Tier 2 `profile-crypto-ct`: `Wall 2C v2` Constant-Time Specification

For cryptographic machine code placed into the isolated `.text.gift_ct` section by `Direct x86_64-CT` / `AArch64-CT` / `RV64-CT`, `profile-crypto-ct` activates the four **`Wall 2C v2`** gates (`G-CT-1..4`), where `gift-mk-crypto-ct` (Gate 3, Bit `12`) reuses the exact instruction-boundary decode digest from `gift-mk-mach-*` and verifies strict equality with `ct_abi_taint_sha256` passed from Gate 2 (preventing decode-boundary misalignment bypasses between CT and regular code):

| Gate | Mandatory Machine-Code Audit Rule |
| :--- | :--- |
| **`G-CT-1`** | **No Secret-Dependent Addresses, Control Flow, or Indirect Calls**: No value originating from a `Secret<T>`-tainted register `MUST` flow into conditional-branch flags, indirect jump targets, or any memory-access base/index offset (violations report `E-OBS-SECRET-LEAK`); opaque indirect calls inside `.text.gift_ct` are strictly forbidden (`E-CT-INDIRECT-CALL`) |
| **`G-CT-2`** | **Whitelisted Constant-Latency ALU Instruction Set**: Secret-tainted registers may participate only in target-approved constant-latency integer/bitwise instructions and branchless conditional moves (`cmov`/`csel`/RV64 `Zicond` or masked select); variable-cycle division (`div`/`idiv`) and non-constant-latency multiply variants are forbidden |
| **`G-CT-3`** | **No Red Zone & Strict Wipe-Before-Pop Epilogue Order**: `Direct x86_64-CT` forcibly disables the Red Zone (`-mno-red-zone`); CT epilogues `MUST` execute in strict order: first zero touched vector/SIMD registers via `vpxor`/`eor` (including x86-64 `vzeroupper`, AArch64 `V0..V7/V16..V31`, and upper 64 bits of `V8..V15`), caller-saved GPRs, and condition flags (`RFLAGS`/`nzcv`); next overwrite stack-frame local slots with zeros; finally restore callee-saved registers, overwrite their spill slots, and pop/return (`ret`) |
| **`G-CT-4`** | **Per-Architecture Hardware Constant-Time Gating**: ARM64 [`FEAT_DIT`](https://support.arm.com/documentation/ddi0601/2026-09/AArch64-Registers/DIT--Data-Independent-Timing) performs Save-Enable on entry and Restore of prior `PSTATE.DIT` on exit; x86-64 checks Intel [`USER_DOITM`](https://www.intel.com/content/www/us/en/content-details/932747/user-doitm-and-sup-doitm-extensions-architecture-specification.html)/kernel `DOITM` or the approved AMD constant-latency microarchitecture whitelist at startup; RISC-V [`Zkt`](https://docs.riscv.org/reference/isa/v20260120/unpriv/scalar-crypto.html) is statically verified at startup via `riscv_hwprobe`. When hardware support is absent, strict mode fails closed (`E-CT-NO-HW-DIT`), while explicit `allow_legacy_cpu_ct = true` downgrades gate evidence to `Trust` (`GateStatus::Passed`, `EvidenceLevel::Trust`) |

- **Defense-in-Depth Secondary Review**: In the offline CI defense-in-depth layer, cryptographic kernel instruction-selection rules `SHOULD` undergo secondary independent review combining [`VeriISLE`](https://cfallin.org/pubs/oopsla2025_arrival.pdf) equivalence verification and [`BINSEC/Rel`](https://github.com/binsec/rel) relational symbolic execution (both belonging to Plane 1/CI, excluded from the Wall-2 TCB).
