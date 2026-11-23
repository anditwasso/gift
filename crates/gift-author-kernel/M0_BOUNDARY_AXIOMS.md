# M0 Minimal Abstract Machine & Exclusion Boundary Axioms (`gift-author-kernel` + `world_kernel_engine`)

## 1. Core Architectural Law (Control-Structure Closure vs. Domain-Content Openness)
- **Exclusion creates closure; closure precedes evolution** (Lampson, Hoare, Gabriel, Simon, Ousterhout, Hickey; C -> Rust, SQL, LLVM, Git, SQLite vs. Algol 68, Cyc, Semantic Web).
- Close strictly on **Control Structure** (universal across human intent business logic and AI cognitive control); keep **Domain Content** completely open outside the kernel.
- Collapse $O(K^2)$ dimension interaction tables into $O(K)$ **Shared Carriers** so arbitrary higher-order interactions derive algebraically from carrier overlap rather than hand-maintained tables.

## 2. Locked M0 Machine & 5 Irreducible Control Primitives
$$\mathcal{M}_0 = (\mathcal{E},\; \mathcal{F},\; \mathcal{C},\; \mathcal{G},\; \mathcal{V},\; B)$$
1. **State & Invariant**: Mutable/structured state carriers (`unit`, `bool`, `i64`, `String`, `Option`, `Result`, `Vec`, immutable `Record`) plus non-compensable hard invariants.
2. **Transition & Effect Boundary**: Legal state transitions plus explicit, certified effect boundaries (`effect_analysis::Driver` -> `callable_analysis::freeze` -> `emit_m0_crate`).
3. **Conflict Preservation & Blame**: Belnap–Dunn 4-valued bilattice (`EvidenceBit`), Minimal Unsatisfiable Subsets (**MUS**), and Maximal Satisfiable Subsets (**MCS**).
4. **Causal Dependency & Transitive Invalidation**: Positive (`reads`) and negative (`neg_reads`) transitive dependency closure with monotonic generation clocks, tombstones (`retract_fact`), and no-op write suppression.
5. **Honest Halting & Sovereignty Escalation**: Closed 5-way `Verdict` (`Support`, `Refute`, `Conflict`, `UnresolvedHole`, `ResourceLimit`) and 5-bucket public compiler refusal boundary (`M0BoundaryCategory`: `UninterpretedDialect`, `OutsideM0Carrier`, `UnresolvedInput`, `SemanticRejection`, `ResourceLimit`).

## 3. Explicit Exclusion Boundary Axioms ($\mathcal{A}_{\text{out}}$)
- **$\mathcal{A}_1$ No Continuous / Stochastic Dynamics**: No ODEs, floating-point tolerances, or probabilistic beliefs inside $\mathcal{M}_0$ (strictly discrete finite-domain + exact integers).
- **$\mathcal{A}_2$ No In-Step Open-World Ontology Mutation**: `precedent_open_texture` (novel concept/type invention) occurs only externally between versioned epochs.
- **$\mathcal{A}_3$ No Open Pragmatics or Multi-Agent Game Equilibria**: Ambiguous value trade-offs halt cleanly with `UnresolvedHole` for human/sovereign resolution.
- **$\mathcal{A}_4$ No Self-Verification or Self-Authorization**: `model_permit` can never mint `host_grant`.
- **$\mathcal{A}_5$ No Illusory Lossless Cross-Layer Inverse Functor**: Conflict lifting is explicitly bounded to audited finite `MUS` ID blame maps.

## 4. Six Irreducible Rules (R1–R6)
- **R1 Non-Collapse**: `BOTH` never collapses to `SUPPORT` or `REFUTE`.
- **R2 Non-Amplification on Partiality**: On `coverage = partial`, `forall` never returns `SUPPORT` and `exists` never returns `REFUTE`.
- **R3 Lexicographic Hard-First Dominance**: Hard invariants are strictly non-compensable; hard `UNSAT` emits `Conflict(mus, mcs)` without soft trade-offs.
- **R4 Transitive Pos/Neg Invalidation**: Fact mutation or tombstoning invalidates all transitively reachable derivations and monotonically bumps generation $g$.
- **R5 Modality & Authority Orthogonality**: Normative prohibitions cannot lower as behavioral `maintain`; `permit` never implies `host_grant`.
- **R6 Honest Budget Exhaustion**: Exceeding budget $B$ in any solver/MUS/MCS/compiler pass aborts immediately with `ResourceLimit`.

## 5. Five-Gate $\mathcal{M}_0 \to \mathcal{M}_1$ Expansion Protocol
No new primitive or field enters the kernel unless all 5 gates pass:
1. **Felleisen Non-Eliminability**: Cannot be locally desugared into existing $\mathcal{M}_0$ carriers.
2. **Decidability & Budget Bound**: Verified termination class with `ResourceLimit` exit path.
3. **Orthogonality & Live Consumption**: Strictly orthogonal and consumed by live execution/validation (zero dead fields/classes).
4. **External Adversarial Property Verification**: Independent adversarial tests (zero self-mocking lambdas).
5. **Bit-Identical $\mathcal{M}_0$ Non-Regression**: Existing $\mathcal{M}_0$ outputs remain bit-identical when $\mathcal{M}_1$ features are unused.

## 6. Target Evolution Policy: Rust-Only M1+ & Frozen JS M0 Compatibility
- **M1+ Single Primary Target (`Rust-Only`)**: All M1+ evolution (`.gift` Human Surface, external Domain Sugar Profiles, `OriginSpan`-preserving desugaring, zero-jargon Blame/Conflict Lifting, and new M1 carriers) targets **Rust (`lib.rs`) exclusively** via `--compile-gift` and `--emit-m0-rust-only`.
- **JS Compatibility Freeze (`FROZEN_COMPAT_ONLY`)**: Existing M0 dual-target `index.mjs` emission (`--emit-m0`) is preserved bit-identically for M0 non-regression (Gate 5), but **M1+ JS expansion is explicitly forbidden** until the Rust M1 surface and core-surface bidirectional architecture stabilize.
- **Permanent Kernel Closure vs. Finite Surface Ergonomics**: Like C (closed by Böhm–Jacopini + Church–Turing over discrete computation), the Gift M0/M1 **kernel** is permanently closed by mathematical theorems (Böhm–Jacopini + ADT, Alpern–Schneider Safety/Liveness decomposition, Deontic/Capability orthogonality, Belnap–Dunn bilattice + MUS/MCS, Assume–Guarantee composition, and explicit `UnresolvedHole`). Finite business scenarios evaluate **surface syntax ergonomics** (Green & Blackwell Cognitive Dimensions), never kernel closure.

## 7. Zero-AI-Inside-Compiler Iron Law (`EXTERNAL_USER_ONLY`)
- **Zero AI Inside the Toolchain**: Zero LLM, neural network, probabilistic synthesis, or stochastic heuristics may operate inside any layer of the Gift compiler (`L0 -> L1 -> L2 -> L3`). Every pass — parsing, sugar expansion, semantic checking, deterministic `ArchitectureGraph` + Mermaid projection (`BTreeMap`/`BTreeSet` only), lowering, Rust emission, and `extern capability` trait generation — must be 100% pure deterministic software.
- **Humans and AI Are Strictly External Users**: Both human architects/CTOs and external AI agents (including `ai_repo` or frontier LLMs) sit strictly outside the compiler boundary as **external users** who author `.gift` intent, inspect deterministic `ArchitectureGraph` projections and `BusinessDiagnostic` MUS reports, resolve `decide`/`hole` slots, and implement low-level Rust traits behind audited `extern capability` escape hatches.
