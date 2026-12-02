> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-082_PROOF_TIER_HONESTY_AND_EPISTEMIC_BOUNDARIES.md)

# ADR-082: Proof-Tier Honesty and Epistemic Boundaries Constitution

- **Status**: `accepted` (`v0.3.0` constitutional baseline)
- **Date**: `2026-12-03`
- **Builds On**: [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md), [`ADR-077`](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md), [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Authoritative Anchors**: [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../OPEN_GAPS.md) · [`VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [`WHEN_NOT_TO_USE_GIFT.md`](../concepts/WHEN_NOT_TO_USE_GIFT.md) · [`PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md`](../contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md)

## 1. Context and Constitutional Motivation

Formal-methods toolchains lose engineering credibility in two predictable ways: first, by blurring the line between abstract pen-and-paper or mechanized models and mechanically extracted proofs of executable production binaries; second, by implying that static verification overcomes mathematical undecidability, distributed-systems impossibility theorems, or hardware faults.

Gift's Dual-Wall architecture (`Wall 1 ⊥ Wall 2`) and Selective Control model are valuable precisely because their assurance claims are narrow, falsifiable, and mechanically auditable. This ADR elevates **Proof-Tier Honesty** and **Epistemic Boundaries** from style guidelines into binding constitutional law across all specifications, proofs, scripts, documentation, and pull requests.

The key words **MUST**, **MUST NOT**, **REQUIRED**, **SHALL**, **SHOULD**, and **MAY** in this document are to be interpreted as described in RFC 2119 and RFC 8174.

## 2. Strict Proof-Tier Ladder (`T0 < L1 < L2 < L2.5 < L3`)

Every formal-assurance claim in the Gift repository **MUST** be classified into exactly one of the five ordered, mutually exclusive tiers below. Lower tiers **MUST NOT** be promoted to higher tiers by rhetorical framing or partial readiness scripts.

| Tier | Canonical Name | Required Admission Evidence | Explicit Non-Goal (What It Does NOT Prove) |
| :--- | :--- | :--- | :--- |
| **`T0`** | **Constant & Wire Parity** | Automated cross-language check (`scripts/verify_tcb_constant_parity.py`) verifying byte-exact equality of wire constants, opcodes, bitmasks, and domain-separation tags between Rust sources and Lean/JSON specs. | Does **not** prove semantic refinement, memory safety, or behavioral correctness of executable Rust verifier logic. |
| **`L1`** | **Abstract Mechanized Model (`T1`)** | Machine-checked Lean 4 theorems over abstract language, IR, memory, or protocol models compiled cleanly under `lake exe axiom-check` with `0 sorry`, `0` custom axioms, `0 unsafe`, `0 partial`, and `0 native_decide`. | Establishes mathematical consistency of the *abstract model* only; does **not** prove that the Rust compiler or verifier implementation refines that model. |
| **`L2`** | **Independent Artifact Certification (`T2`)** | Per-compilation export of `GFC3-v1` proof certificates and domain microkernel receipts independently checked by the air-gapped, zero-dependency Wall 2 `gift-verifier`, complemented by differential oracles (`UpqVm` vs. backends) and deterministic simulation testing (`DST`). | Soundness holds up to the Wall 2 Rust implementation, host toolchain, and explicit threat-model assumptions. |
| **`L2.5`** | **Mechanically Extracted TCB Refinement (`T2.5`)** | Mechanical Rust-to-Lean extraction (e.g., via Charon/Aeneas) of executable Wall 2 TCB crates (`gift-tcb-core`, `gift-verdict-mux`, `tcb/gift-mk-*`) paired with machine-checked functional refinement proofs compiling cleanly in CI. | Covers only the extracted Wall 2 verifier kernel; does **not** certify Wall 1 compiler optimizations or native machine-code emission. |
| **`L3`** | **Certified End-to-End Codegen (`T3`)** | Machine-checked end-to-end refinement or translation validation (e.g., Aeneas-extracted or CompCert-style concrete backend bisimulation) linking `.gift` source operational semantics through `GPQ-SSA` IR to emitted machine/Rust-0 code in CI. | Still subject to hardware/OS root of trust, external oracle drift, and the spec-to-intent boundary (§3). |

### 2.1 Prohibition on Proof-Tier Laundering and Misclassification

1. **No Model-to-Binary Laundering**: Hand-written abstract Lean 4 models (`L1`), constant-parity scripts (`T0`), differential test suites (`L2`), or static Charon/Aeneas readiness checks **MUST NOT** be labeled `L2.5` or `L3`. Claims of `L2.5` or `L3` closure **MUST NOT** be made until mechanical extraction and concrete refinement proofs compile with zero `sorry` and zero custom axioms in CI.
2. **Evidence Meet Lattice (`ev(A ∘ B) = min(ev(A), ev(B))`)**: Composing a `Proven` Zone A kernel with a `Dst` or `Trust` Zone B/C component yields the meet of their evidence levels (`E-VER-LAUNDER` rejects upward laundering).
3. **Simulation vs. Bisimulation Precision**: A unidirectional simulation proof **MUST** be named `ForwardSimulation` or `BackwardSimulation`. The term `Bisimulation` **MUST NOT** be used unless a symmetric bidirectional step relation (or concrete source-to-target semantic equivalence) is mechanically proved.

### 2.2 Prohibition on Vacuous and Tautological Theorems

1. **No Self-Assuming Conclusions**: Neither Lean 4 theorems nor `.gift` `always`/`keep`/`never` verification conditions **MAY** assume the target conclusion (or an equivalent encoded hypothesis) as a premise. Any theorem of the form `∀ x, P x → P x` or equivalent vacuous implication **MUST** be rejected as a proof-integrity defect.
2. **Dual Anti-Tautology Witnesses**: Contract and `verify()` gates **MUST** require satisfiability and counterexample witnesses (`w_sat` and `w_viol`) where applicable so that unsatisfiable preconditions or vacuous predicates cannot pass silently.
3. **Zero Kernel Escape Hatches**: Core `lean_lib Gift` modules **MUST** maintain `0 sorry`, `0 admit`, `0` custom `axiom`, `0 unsafe`, `0 partial`, and `0 native_decide`, verified mechanically by `Audit.AxiomCheck`.

## 3. Five Irreducible Mathematical and Physical Boundaries

Formal verification establishes `code |= spec`; it cannot abolish computability theory, distributed-systems impossibility theorems, or hardware physics. Every Gift specification, domain architecture (`D01`–`D10`), and deployment guide **MUST** respect and disclose these five irreducible boundaries:

| Boundary | Mathematical / Physical Law | Gift Engineering Mitigation Ceiling | Irreducible Residual Risk |
| :--- | :--- | :--- | :--- |
| **1. Undecidability** | Halting Problem, Rice's Theorem, and undecidability of general nonlinear integer/real arithmetic (`QF_NIA` / `QF_NRA`). | Zone A restricts automatic proofs to decidable `QF_LIA`, Octagon ($\mathcal{I}_{\text{Oct}}$), and EUF fragments; Wall 1 solvers enforce deterministic `rlimit` budgets and fail closed on `Unknown`; `within GasBudget(N)` bounds iteration; Zone B/C uses `DST` and residual checks. | Arbitrary nonlinear or transcendental invariants cannot be decided automatically; developers must supply linear/interval enclosures, ghost lemmas, or accept `Dst`/`Trust` evidence. |
| **2. Spec-to-Intent Gap** | Proving `code |= spec` never proves `spec |= human_intent`; an incomplete or wrong specification verifies cleanly. | Anti-tautology witnesses (`w_sat` + `w_viol`) block vacuous contracts; the frozen 21-keyword surface keeps contracts concise for domain-expert audit; `DST` and `GFTREC01` shadow replay test specifications against real scenarios. | Omitted business rules, incorrect physical assumptions, or misinterpreted legal requirements remain a human specification risk. |
| **3. External Oracle & Environment Drift** | Software cannot verify the internal state of external banks, ERPs, LLMs, sensors, or physical warehouses. | Sticky `Untrusted<T>` ingress taint gates; pinned schema contract canaries; 3-tier E2 `std.outbox` idempotency; 3-way `std.reconcile` sagas; `SimLlm` cassette regression suites. | Syntactically valid but semantically wrong external responses—and physical-to-digital divergence (e.g., unrecorded inventory loss)—still require operational reconciliation. |
| **4. Hardware, OS & Compiler Root of Trust** | Software proofs cannot prevent DRAM bit flips, cosmic-ray upsets, microarchitectural side channels (e.g., Spectre), or a compromised host OS/toolchain. | Air-gapped Wall 2 `gift-verifier` (`#![no_std]`, `#![forbid(unsafe_code)]`, `0` external deps); 3-way differential compilation (`UpqVm` / Cranelift / Rust-0); reproducible builds (`--locked`, `SOURCE_DATE_EPOCH=0`); `L2.5`/`L3` extraction roadmap. | High-assurance deployments remain reliant on ECC memory, hardware attestation, OS hardening, and closing open `L2.5`/`L3` extraction gaps. |
| **5. Distributed Impossibilities** | CAP theorem, FLP asynchronous consensus impossibility, and the Two Generals problem. | CALM coordination-free monotone shards and escrow counters; monotonic `OutboxFence` leases; `Outcome4` explicit `Halt`/ambiguity escalation; Jepsen-style `SimRuntime` partition/reorder DST. | Under network partitions, systems must choose between temporary unavailability (CP fail-closed) and bounded divergence (AP); in-flight timeouts on opaque non-idempotent external calls require operator or reconciliation closure. |

## 4. Review and CI Enforcement Clauses (P0 Merge Blockers)

The following enforcement rules are binding on all contributors, automated agents, and release processes:

1. **P0 Classification for Proof-Tier Inflation**: Any documentation page, ADR, RFC, benchmark table, script output, or pull request that claims an unachieved proof tier (such as labeling `T0`/`L1`/`L2` checks as `L2.5` or `L3`), omits mandatory `Scope and Non-Goals` sections, or hides irreducible residual risk **SHALL** be classified as a **P0 constitutional defect** and **MUST** block merge.
2. **P0 Classification for Vacuous Proofs**: Any Lean 4 theorem or contract check that assumes its conclusion, introduces `sorry`/`admit`/custom `axiom`/`native_decide`, or bypasses anti-tautology checks **SHALL** block merge as a **P0 defect**.
3. **Mandatory Automated Gates**: Every PR touching specifications, proofs, or documentation **MUST** pass:
   - `scripts/check_professionalism_and_hygiene.py` (`PROF-JARGON`, `HYGIENE-PATH`, `SSOT-LOCK`, `TEST-SEP`, `RUSTDOC-API`), blocking promotional superlatives and development-diary tokens;
   - `lake exe axiom-check` (confirming `0 sorry`, `0` custom axioms across `lean_lib Gift`);
   - `scripts/check_i18n_sync.py` (confirming zero-drift EN/zh-CN parity so epistemic disclaimers cannot drift across languages);
   - Mandatory MECE Boundary Review (`docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md` §2) verifying monotone proof-tier honesty.

## 5. Consequences and Compliance Verification

- **Positive**: External auditors, formal-methods researchers, and regulated-industry evaluators can inspect any Gift claim and verify its exact evidence tier (`T0`–`L3`) and non-goals in minutes, without unearthing hidden caveats or overstated proofs.
- **Trade-Off**: Contributors cannot use shortcut claims or placeholder lemmas to inflate verification metrics; every jump on the `T0 < L1 < L2 < L2.5 < L3` ladder requires concrete, CI-compiled evidence recorded in [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) and [`OPEN_GAPS.md`](../../OPEN_GAPS.md).
