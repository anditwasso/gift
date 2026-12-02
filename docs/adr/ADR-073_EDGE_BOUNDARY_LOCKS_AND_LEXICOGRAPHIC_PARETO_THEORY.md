> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)

---
id: ADR-073
status: accepted
date: 2026-11-27
generation: "Gen 6"
spec_domain: "Pareto-Theory/Edge-Boundaries/Self-Hosting/Roadmap"
cell: I1..I5->O1..O4/Lexicographic-Pareto-Edge-Locks
discipline: PL/Formal-Methods-Optimization/Systems-Engineering
axis: Lexicographic-Pareto-MDL-Dual-Semicircle-EB1-EB2-EB3
supersedes: []
superseded_by: []
depends_on:
  - ADR-062
  - ADR-063
  - ADR-064
  - ADR-065
  - ADR-067
  - ADR-072
---

# ADR-073: Unified Lexicographic Constrained Multi-Objective Pareto Theory, Dual-Semicircle Falsification Loop, and Three Edge Boundary Locks (EB-1 / EB-2 / EB-3)

- **Status**: `Accepted`
- **Date**: 2026-11-27
- **Governing Scope**: [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition), [`docs/spec/M1_LEXER_PHYSICAL.md`](../archive/README.md#v01-corpus-disposition), [`docs/spec/M2_SYNTAX_CST_FMT.md`](../archive/README.md#v01-corpus-disposition), [`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../archive/README.md#v01-corpus-disposition), [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../archive/README.md#v01-corpus-disposition), [`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](../archive/README.md#v01-corpus-disposition), [`docs/architecture/ARCHITECTURE_STANDARD.md`](../archive/README.md#v01-corpus-disposition), [`llms.txt`](../../llms.txt)
- **Predecessors**: Directly refines [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) (P-1 zero-overload 22-keyword Self-Hosting knee, 8-axis objective vector `O1`–`O8`, and universal infinite-space global Pareto framework), [`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) (syntax Pareto knee and `P-1`/`P-3` principles), [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) (Three-Zone Zone A/B/C boundaries), and [`ADR-064`](ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md) (Shannon intent-slot model)

## 1. Background and Open Edge Problems

[`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) locked Gift's first-principles core foundation: anchored on Selective Control (humans control only necessary intent), it established the P-1 zero-overload `16 + 4 + 2 = 22` keyword Self-Hosting knee, the 8-axis objective vector $\mathbf{O}(L) = (O_1, \dots, O_8)$, the Orthogonal 4-Layer Zero-Drift Information Architecture, and the universal infinite-space global Pareto optimality framework. However, once the core hard-constraint feasible set $F$ is fixed, compiler and ecosystem engineering still faces three recurring **Edge Boundary (EB) trade-offs** that, if left unlocked without a unified mathematical framework, readily induce objective drift or scope creep during implementation:

1. **Theoretical unification of hard constraints and edge Pareto trade-offs**: Without an explicit hierarchical coupling between formal impossibility constraints (such as LL(1) unambiguity, Halting/Rice boundary honesty, and minimal TCB) and continuous/discrete engineering trade-offs (such as LLM prior-adaptation cost, Self-Hosting coverage ratio, and phased delivery cutlines), teams oscillate between two failure modes: eroding hard invariants via engineering compromises, or blocking delivery with rigid dogma.
2. **EB-1 (Native Optimal Syntax vs. General LLM Pretraining Priors)**: General-purpose LLMs trained on massive historical corpora exhibit stronger zero-shot prior probabilities for legacy syntax such as `if`, `let`, `var`, `pub`, `use`, and `while`. Whether `ADR-072`'s 22-keyword P-1 zero-overload surface should be relaxed to accommodate existing pretraining distributions requires an asymptotic information-theoretic criterion.
3. **EB-2 (Hybrid Self-Hosting Three-Zone Split)**: To what boundary should Gift's own compiler self-host—is pure 100% Zone A Self-Hosting feasible, and if a Three-Zone hybrid Self-Hosting architecture is adopted, how should the Zone A / Zone B / Zone C responsibility ratios and interface cutlines be quantitatively locked?
4. **EB-3 (Phased Engineering Cutlines)**: Within the 6-stage Single-Spine compiler pipeline, non-negotiable delivery cutlines must be locked across `v0.1`, `v0.5`, and `v1.0` so that early verification milestones are not derailed by premature introduction of incremental query caches, full LSP servers, or multi-target ecosystems.

This decision introduces the **Unified Lexicographic Constrained Multi-Objective Pareto Theory** and the **Dual-Semicircle Falsification Loop**, and formally locks the three edge boundaries **EB-1, EB-2, and EB-3**.

## 2. Unified Theoretical Synthesis: Lexicographic Constrained Multi-Objective Optimization, Shannon Rate-Distortion / MDL, and the Dual-Semicircle Falsification Loop

### 2.1 Lexicographic Constrained Multi-Objective Optimization: Hard-Constraint Feasible Region $F$ as a Priority-1 Special Case

Let $\mathcal{U}$ denote the infinite space of all possible language and toolchain designs. Define the constraint-violation functional as a non-negative scalar $V_1 : \mathcal{U} \to \mathbb{R}_{\ge 0}$, where $V_1(L) = 0$ if and only if design $L$ strictly satisfies every Priority-1 mathematical and physical hard constraint (i.e., $L \in F$, encompassing zero unnecessary Selective Control tax, LL(1) $k=1$ zero conflicts, P-1 zero semantic overloading, Phase 1 decidable termination and `QF_NIA` honest boundaries, the four-state recovery lattice `Outcome4`, independent Wall 1 / Wall 2 TCB separation, and Zone A/B/C physical isolation). Let $\mathbf{J}_2(L) \in \mathbb{R}^m$ denote the Priority-2 edge engineering cost vector (to be minimized, capturing corpus structural description length, prior-adaptation cost, Self-Hosting complexity, and phased delivery risk).

Define the **two-level Lexicographic Constrained Multi-Objective Optimization problem**:

$$\operatorname{lex-min}_{L \in \mathcal{U}} \Big( V_1(L),\ \mathbf{J}_2(L) \Big)$$

where lexicographic dominance $L' \prec_{\text{lex}} L$ holds if and only if one of the following two conditions holds:

1. **Priority-1 Strict Dominance**: $V_1(L') < V_1(L)$ (regardless of $\mathbf{J}_2$, a design closer to or inside the hard-constraint feasible region $F$ strictly dominates any design violating hard constraints);
2. **Priority-2 Pareto Dominance**: $V_1(L') = V_1(L) = 0$ (i.e., $L', L \in F$), $J_{2,i}(L') \le J_{2,i}(L)$ for all edge objective dimensions $i \in \{1,\dots,m\}$, and $J_{2,k}(L') < J_{2,k}(L)$ for at least one dimension $k$.

**Proposition 2.1 (Hard-Constraint Foundation Special-Case Theorem)**: The hard-constraint feasible region $F = \{ L \in \mathcal{U} \mid V_1(L) = 0 \}$ is the exact Priority-1 special case of lexicographic multi-objective Pareto optimization. Any proposal that sacrifices $V_1(L) = 0$ (leaving $F$) to obtain a local improvement in $\mathbf{J}_2(L)$ is strictly dominated under $\prec_{\text{lex}}$ by every $L^* \in F$. Consequently, the hard-constraint foundation and edge Pareto optimization are not opposing paradigms, but continuous strata of a single lexicographic partial order: Priority-1 delineates the non-negotiable mathematical boundary $F$, while Priority-2 solves for non-dominated edge trade-offs on the boundary manifold of $F$.

### 2.2 Shannon Rate-Distortion Theory and Minimum Description Length (MDL) Unification

Model the source-program intent distribution as a random variable $X \sim P_{\text{intent}}$, encoded by language grammar $G$ into surface text $S = E_G(X)$ and decoded by a compiler or language model into semantic reconstruction $\hat{X} = D_G(S)$. Introducing the Shannon Rate-Distortion Function:

$$R(D) = \min_{p(\hat{x} \mid x) :\, \mathbb{E}[d(x, \hat{x})] \le D} I(X; \hat{X})$$

where distortion $d(x, \hat{x})$ measures deviation between declared intent and machine execution semantics (including ambiguous parses, implicit semantic overloading, undeclared effect leakage, and false verification). Combining [`ADR-064`](ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md) with the MDL criterion of [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md):

1. **Priority-1 corresponds to the zero-semantic-distortion constraint ($D_{\text{sem}} = 0$)**: Within $F$, language encoding must remain losslessly invertible with respect to declared intent (`OverloadEntropy(G) = 0`, unique LL(1) parse trees, and non-vacuous claimed evidence lattices), where the minimum required information rate is bounded below by the Shannon intent entropy $H(X)$.
2. **Priority-2 corresponds to minimizing total MDL + prior-divergence code length on the zero-distortion manifold**: On the $D_{\text{sem}} = 0$ constraint manifold $F$, given a long-horizon corpus $\mathcal{C}$ of $|\mathcal{C}|$ programs and an external general-model prior distribution $P_{\text{LLM}}$, total lifecycle encoding cost decomposes cleanly into two terms:

$$L_{\text{life}}(G, \mathcal{C}) = \underbrace{L(G) + L_{\text{adapter}}(G, P_{\text{LLM}})}_{\text{One-time / amortized } O(1) \text{ grammar \& prior-adaptation cost}} + \underbrace{\sum_{p \in \mathcal{C}} L(p \mid G)}_{\text{Permanent } O(|\mathcal{C}|) \text{ corpus structural coding cost}}$$

This decomposition provides a direct quantitative yardstick for edge decisions: any native design that incurs only a bounded $O(1)$ adaptation overhead while strictly reducing the permanent $O(|\mathcal{C}|)$ structural tax asymptotically dominates compromise designs that cater to external pretraining priors as corpus scale grows.

### 2.3 Dual-Semicircle Falsification Loop

To ensure every edge boundary lock is both rooted in first principles and stress-tested against reproducible counterexamples, this decision formalizes edge-boundary derivation as the **Dual-Semicircle Falsification Loop**:

```text
                [ Upper Semicircle: Forward Deduction ]
   Core Human Intent (Selective Control / Priority-1 Foundation F)
         |                                          ^
         | 1. Derive F from impossibility theorems  | 4. Verified counterexamples or
         v    and zero-distortion constraints       |    empirical telemetry feed back
   Edge Pareto Trade-Off Space (Priority-2: EB-1/2/3)    to Stage 1
         |                                          |
         | 2. Apply asymptotic MDL, 3-zone physics, |
         v    and counterexample falsification      |
   Precise Edge Boundary Locks (EB-1 / EB-2 / EB-3) +
                [ Lower Semicircle: Reverse Falsification ]
```

- **Upper Semicircle (Core Human Intent $\to$ Edge Pareto Trade-off)**: Starting from the Selective Control axiom and `O1`–`O8` hard constraints, first lock the Priority-1 feasible region $F$, then identify the Priority-2 engineering degrees of freedom on $F$ not uniquely pinned by hard constraints (forming the edge trade-off candidate set).
- **Lower Semicircle (Edge Pareto Trade-off $\to$ Precise Boundary)**: Subject the candidate set to four falsifiable stress tests—(a) asymptotic $O(1)$ vs. $O(|\mathcal{C}|)$ code-length dominance testing, (b) Three-Zone physical resource and recursive data-structure counterexamples, (c) minimal viable vertical-closure dependency topology analysis, and (d) Stage 4 empirical benchmark (`Gift-Eval-50`) telemetry. Any candidate falsified by counterexample or strictly dominated is immediately pruned; the surviving non-dominated frontier is locked as the precise edge boundary, and newly discovered boundary counterexamples flow back into the Four-Stage Closed-Loop Pipeline of [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) §4.

## 3. Edge Boundary Lock EB-1: Native Optimal Syntax vs. General LLM Pretraining Priors

### 3.1 Asymptotic Cost Analysis: Amortized $O(1)$ KL Prior Tax vs. Permanent $O(|\mathcal{C}|)$ Structural Tax

In LLM-assisted Gift code generation, the core trade-off lies between two information-theoretic costs of different asymptotic orders:

1. **Amortized $O(1)$ KL-Divergence Tax of Native Optimal Syntax**: Because general LLM pretraining distributions $P_{\text{LLM}}$ are skewed toward historical C/Rust/Python syntax, initial Gift generation incurs a prior shift $D_{\text{KL}}(P_{\text{Gift}} \| P_{\text{LLM}}) > 0$. However, this shift is amortized once at the session level by two fixed-length external mechanisms:
   - **Compact Context Protocol `llms.txt` (strictly $< 450$ tokens)**: Injects the 22-keyword table, core productions, and zero-overload invariants in a minimal structured specification, driving the conditional prior $P_{\text{LLM}}(\cdot \mid H_{\text{llms}})$ rapidly toward $P_{\text{Gift}}$;
   - **Deterministic 1-Step JSON Repair Loop**: Leveraging [`SPEC-M5`](../archive/README.md#v01-corpus-disposition)'s `giftc check --json` / `--llm-compact` machine-applicable patches (`MachineApplicable` span edits), the 0-conflict LL(1) grammar deterministically converges occasional lexical/syntactic prior drift within constant steps ($\le 1$ step).
   - **Asymptotic Complexity**: Because both $|H_{\text{llms}}| < 450$ tokens and 1-step repair patch size are independent of total repository scale $|\mathcal{C}|$, total corpus overhead is $O(1)$ (amortizing to $O(1 / |\mathcal{C}|) \to 0$ per file or function).
2. **Permanent $O(|\mathcal{C}|)$ Structural Tax of Catering to Pretraining Priors**: Introducing historical boilerplate (`if`/`let`/`var`/`pub`/`use`/`while`) or allowing cross-domain overloading of `type`/`unit`/`fn`/`decide` to reduce zero-shot prior shift forces every source file, declaration, and branch to pay permanent extra token length, disambiguation overhead, and cognitive overload entropy. This cost accumulates linearly with corpus scale at $\Omega(|\mathcal{C}|)$ and cannot be eliminated by tooling or post-training.

### 3.2 Formal EB-1 Decision

Under the Priority-1 zero-overload constraint and the asymptotic dominance above, this decision formally locks **EB-1**:

1. **Preserve `ADR-072`'s 22-Keyword P-1 Zero-Overload Surface (`16 + 4 + 2`)**: Never introduce Class B mechanical boilerplate or synonymous keywords (`let`, `var`, `mut`, `pub`, `use`, `entity`, `if`, `while`, `return`, `async`, `await`) to cater to legacy LLM pretraining priors.
2. **Preserve Strict Four-Way Zero Overloading of `type` / `unit` / `fn` / `decide`**: All four top-level declaration and hole primitives remain pairwise orthogonal at the LL(1) leading-token position, maintaining `OverloadEntropy(G) = 0`.
3. **Retain `when` and `bind` for Permanent $O(|\mathcal{C}|)$ Structural Gain**:
   - Retain `when` to unify conditional branches and `match` guards, eliminating synonymous fragmentation (`if` / `when` / `unless`) and keeping a single conditional semantic slot across the corpus;
   - Retain `bind` strictly for explicit, wildcard-free module import bindings, cleanly separated lexically and semantically from immutable local bindings `x = expr` and state transitions `<-`, avoiding implicit namespace pollution and dependency-graph ambiguity from `use`/`import`.
4. **Absorb Prior Adaptation Exclusively at the External $O(1)$ Boundary**: The repository root [`llms.txt`](../../llms.txt) must remain compact (normative ceiling `< 450` tokens; current file is 227 words, within budget), paired with the deterministic 1-step JSON diagnostic repair protocol to absorb all general-LLM prior tax.

| Dimension | Option A (Adopted): Native 22-Word P-1 Surface + `< 450`-Token `llms.txt` + 1-Step JSON Repair | Option B (Rejected): C/Rust-Style Expanded Surface Catering to LLM Priors |
| :--- | :--- | :--- |
| **Priority-1 Hard Constraint $V_1(L)$** | $V_1 = 0$ (zero overloading, 0 mechanical bloat, 0 LL(1) conflicts) | Violates zero mechanical bloat or introduces synonym/overload entropy |
| **LLM Prior-Adaptation Overhead** | Amortized $O(1)$ (`< 450`-token context prefix + 1-step JSON patch) | Slightly lower initially, yet still requires injecting domain semantics & invariants |
| **Lifecycle Corpus Structural Tax** | Minimal MDL (`when`/`bind` lock permanent structural net gain) | Permanent $\Omega(|\mathcal{C}|)$ boilerplate and semantic-overload tax |
| **Long-Term Post-Training Trajectory** | As Gift corpora and fine-tuned models grow, KL tax converges to $0$ | Structural tax is permanently baked into the language spec, irreversibly |

**$\mathcal{T}_{11}$ Empirical Honesty Statement**: The $O(1)$ vs. $O(|\mathcal{C}|)$ dominance relation above is an asymptotic information-theoretic theorem; actual zero-shot `pass@1` and 1-step JSON repair convergence rates of specific commercial LLMs on real tasks are empirical propositions that must be measured independently on the Stage 4 `Gift-Eval-50` benchmark and never substituted with theoretical derivation.

## 4. Edge Boundary Lock EB-2: Hybrid Self-Hosting Zone Split

### 4.1 Falsification of Extreme Designs

In designing Gift's compiler Self-Hosting architecture, both extremes are falsified by counterexamples in the lower semicircle:

- **Counterexample 1 (Falsifying "100% Zone A Pure-Core Self-Hosting")**: Zone A (`core_m0`) enforces zero heap allocation, target-derived static stack bounds (`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`), zero FFI, and bounded termination. A real compiler's lossless recursive CST/AST construction, Salsa-style incremental dependency graph (`memo` tables), arbitrary-scale multi-file error-recovery diagnostic rendering, and interaction with OS filesystems, LSP JSON-RPC streams, external SMT solvers (`z3`/`cvc5`), and LLVM/`rustc` subprocesses inherently require dynamic heap memory or unavoidable external I/O effects. Forcing them into Zone A would only compel artificial fixed-size array allocators, degrading clarity and creating illusory static safety.
- **Counterexample 2 (Falsifying "100% Zone C Host Implementation / Abandoning Self-Hosting")**: Leaving lexing, LL(1) parsing, static type/effect checking, and independent Wall-2 proof re-verification entirely inside an unconstrained external host language prevents applying Gift's own zero-`unsafe`, zero-raw-float, conservation-invariant, and deterministic-verification guarantees to the compiler's most critical deterministic decision procedures and trust roots, undermining language self-consistency in core systems verification.

### 4.2 Formal EB-2 Decision: 60% / 30% / 10% Hybrid Self-Hosting Topology

This decision formally locks Gift's **Hybrid Self-Hosting Zone Split**, partitioning compiler source code strictly by physical computation properties and trust boundaries into three orthogonal zones:

| Self-Hosting Partition | Three-Zone Mapping | Target Code Share (Scale Anchor) | Owned Compiler Subsystems | Physical & Formal Constraints |
| :--- | :--- | :---: | :--- | :--- |
| **Zone A (Pure-Core Self-Hosted Layer)** | `core_m0` | **~60%** | Lexer (`M1`), LL(1) parser kernel & canonical formatter kernel (`M2`), bidirectional type / effect-row / IFC / conservation static checker (`M3`/`M4`), independent Wall-2 `GFC1` proof-verification kernel | Pure deterministic functions, zero raw floats, zero FFI, zero `unsafe`, explicit bounded resources, and self-verified static invariants; forms the compiler's highest-assurance Self-Hosting core. |
| **Zone B (Managed Incremental Layer)** | `dist_m2` | **~30%** | Recursive CST/AST/HIR/MIR arenas and graph passes, Salsa-style incremental memoized query engine, error recovery and multi-file structured diagnostic rendering (including JSON repair-patch synthesis) | Permits managed heap allocation and controlled bounded recursion; forbids direct OS/FFI access; all external inputs enter as immutable snapshots, guaranteeing deterministic equivalence between incremental and from-scratch builds. |
| **Zone C (Thin Host Boundary Layer)** | `app_host` | **~10%** | OS filesystem & CLI argument I/O, LSP JSON-RPC transport, external SMT solver (`z3`/`cvc5`) process bridging, LLVM / `rustc` native codegen backend invocation | Strictly encapsulated behind explicit `port` external boundaries and the FFI panic firewall; all external return values carry `Untrusted<T>`, forbidding leakage of nondeterminism or unvalidated state into Zone A/B. |

**Boundary Invariants**:
1. Dependency direction must be strictly unidirectional: Zone C (`app_host`) drives Zone B (`dist_m2`) and injects explicit `port` handles; Zone B invokes the Zone A (`core_m0`) pure core. **Forbid** Zone A from back-depending on Zone B/C, and **forbid** Zone B from issuing undeclared OS, network, or subprocess system calls directly.
2. The `~60% / ~30% / ~10%` ratio is an architectural proportion anchor derived from subsystem responsibility boundaries (not an arbitrary rigid line-count quota). Its binding gate is **zero responsibility crossover**: all pure syntactic/semantic decision procedures and Wall-2 verification logic must live in Zone A, while all external process and OS interaction must remain isolated in the thin Zone C adapter layer.

## 5. Edge Boundary Lock EB-3: Phased Engineering Cutline

To prevent the Single-Spine compiler from stalling in early development due to horizontal feature creep blocking end-to-end vertical closure, this decision combines the 6-stage Single-Spine pipeline of [`SINGLE_SPINE_COMPILER_SPEC.md`](../archive/README.md#v01-corpus-disposition) with the Four-Stage Closed-Loop Pipeline of [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) §4 to lock the **EB-3 Three-Phase Engineering Cutline**:

| Milestone | Phase Role | Mandatory In-Scope Cutline | Explicitly Deferred | Mandatory Exit Gate |
| :--- | :--- | :--- | :--- | :--- |
| **`v0.1`** | **5-Target Vertical Spine** | 1. **Target 1 (Frontend Lexer/Parser)**: P-1 22-word lexer, 0-conflict LL(1) parser, and idempotent formatter;<br>2. **Target 2 (Static Semantics)**: HIR lowering and Phase 1 bidirectional type + effect-row checker;<br>3. **Target 3 (Intermediate Representation)**: Minimal MIR construction and ownership/liveness analysis;<br>4. **Target 4 (Verification & Native Emission)**: Live Wall-2 `GFC1` certificate re-verification + minimal `#![no_std]` zero-`unsafe` Rust-0 emission;<br>5. **Target 5 (Execution & AI Diagnostic Loop)**: Deterministic VM and `giftc check \| build \| run`, paired with `< 450`-token `llms.txt` and 1-step JSON diagnostic repair contract. | Defers Salsa incremental query caching, full LSP server, multi-engine SMT portfolio solving, multi-target WASM / polyglot SDKs, and compiler Self-Hosting. | All 5 vertical targets closed end-to-end; `check_ll1_grammar.py`, `check_ssot.py`, workspace unit tests, and Wall-2 zero-`TrustHole` verification pass. |
| **`v0.5`** | **Production Core** | 1. Complete Zone A/B/C Three-Zone isolation, `port` boundaries, and FFI panic firewall;<br>2. Phase 2 decidable interval/linear/conservation SMT verification and honest `HB-01` fallback on `QF_NIA`;<br>3. Zone B Salsa incremental query engine, error-recovering lossless CST, and core LSP (diagnostics, go-to-definition, inlay hints);<br>4. Bit-exact Deterministic Simulation Testing (DST) replay equivalence;<br>5. **First-wave Zone A (`core_m0`) core Self-Hosting** (lexer, LL(1) parser kernel, static checker kernel, and Wall-2 verifier kernel). | Defers full Zone B Self-Hosting, Pass-5 complete client UI ecosystem, cross-language polyglot SDKs, and permanent `1.0` wire-format freeze. | Production multi-file projects compile cleanly; three-way DST differential oracle is bit-exact; Stage 0 / Stage 1 Zone A Self-Hosting outputs are bit-for-bit identical. |
| **`v1.0`** | **Full Ecosystem** | 1. Complete **EB-2 Hybrid Self-Hosting Closure** (Zone A ~60% + Zone B ~30% + Zone C ~10%);<br>2. Full multi-target emission (`wasm32-wasip2` WIT, `#![no_std]` embedded, and polyglot binding SDKs);<br>3. Zero-downtime `edition` evolution and bidirectional schema-lens migrations;<br>4. Pass-5 causal UI boundary and full toolchain ecosystem;<br>5. Freeze stable `1.0` ABI and `GFC1`/`GFI1` wire protocols, and close the Stage 4 `Gift-Eval-50` empirical benchmark. | Zero core language/compiler debt; subsequent evolution proceeds strictly along controlled `edition` tracks. | All 16-cell proofs and `G-17`–`G-20` gates closed; `giftc docs-sync --verify-ssot` zero drift; `v1.0` compatibility and empirical benchmark reports archived. |

**Cutline Discipline**: Until all five targets of the `v0.1` vertical spine pass their mandatory exit gates, merging any `v0.5` or `v1.0` horizontal expansion code (such as incremental caching layers, full LSP transports, or external multi-target emitters) into the main spine is **forbidden**, ensuring full-chain correctness closes first at minimal complexity.

## 6. Rejected Alternatives, Trade-Offs, and Honest Boundaries

### 6.1 Summary of Rejected Alternatives

| ID | Rejected Alternative | Rejection Basis & Counterexample |
| :--- | :--- | :--- |
| **R-1** | Flat weighted scalarization (assigning fixed linear weights $w_i$ to sum hard constraints and engineering preferences) | Weight-sensitivity flaw: any finite weight can be outweighed by extreme engineering metrics, allowing infeasible designs that break LL(1) or Wall-2 soundness to win; superseded by lexicographic Priority-1 / Priority-2 stratification. |
| **R-2** | Restoring `if`/`let`/`var`/`pub`/`use` to boost general-LLM zero-shot `pass@1` | Violates `ADR-072` `P-1` zero mechanical bloat and imposes a permanent $\Omega(|\mathcal{C}|)$ structural tax; strictly dominated by the amortized $O(1)$ `< 450`-token `llms.txt` + 1-step JSON repair boundary. |
| **R-3** | 100% Zone A pure-core Self-Hosting (forcing recursive ASTs, incremental caches, and OS/SMT I/O into `core_m0`) | Violates Zone A's zero-heap / target-derived static stack / zero-FFI physical red lines, inducing over-complex manual fixed-buffer state machines unable to support modern incremental compilation and LSP interaction. |
| **R-4** | Developing full LSP, Salsa, multi-engine SMT, and multi-target WASM in parallel during `v0.1` | Violates vertical-closure-first discipline, amplifying cross-module coupling before core type checking and Wall-2 verification stabilize and sharply lengthening time to first end-to-end verification. |

### 6.2 Honest Boundaries and Current Synchronization Status

1. **Formal vs. Empirical Boundary**: Lexicographic constrained dominance, the $O(1)$ vs. $O(|\mathcal{C}|)$ asymptotic MDL decomposition, and the Three-Zone unidirectional dependency topology are formal architectural constraints; by contrast, actual LLM `pass@1` gains under `< 450`-token `llms.txt`, exact line-count variance around `60% / 30% / 10%`, and `v0.1`–`v1.0` engineering schedules are empirical metrics to be calibrated in subsequent phases.
2. **Current Repository Synchronization Status**: This decision completes theoretical unification and the EB-1/EB-2/EB-3 locks at the Layer 1 specification and ADR layer; concrete compiler implementation, Lean 4 lexicographic helper lemma extensions, and live acceptance of the `v0.1` 5-target vertical spine will close incrementally in controlled build phases (with local `cargo` and `lake` toolchains active).

## 7. Knowledge Graph Edges

- `[refines]` $\to$ [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) (unifies the universal infinite-space Pareto framework into lexicographic constrained multi-objective optimization and the Dual-Semicircle Falsification Loop, and locks EB-1/EB-2/EB-3)
- `[refines]` $\to$ [`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) (deepens the `P-1`/`P-3` syntax-knee argument via $O(1)$ KL tax vs. $O(|\mathcal{C}|)$ structural tax)
- `[refines]` $\to$ [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) (concretizes Zone A/B/C boundaries into the 60% / 30% / 10% Hybrid Self-Hosting Zone Split)
- `[refines]` $\to$ [`ADR-064`](ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md) (couples Shannon intent slots with Rate-Distortion / MDL code-length decomposition)
- `[governs]` $\to$ [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/architecture/ARCHITECTURE_STANDARD.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`llms.txt`](../../llms.txt)
- `[verified_by]` $\to$ [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py)

## 8. MECE Reconciliation Note (Gift Core v1.0 Alignment)

This historical decision record is preserved verbatim for provenance. Its lexicographic Pareto boundary locks (`EB-1` native zero-overload syntax, `EB-2` three-zone hybrid self-hosting, and `EB-3` phased cutlines) are reconciled with the current normative **Gift Core v1.0** baseline as follows:

- **Frozen 21-Word LL(1) Surface Grammar**: `EB-1`'s zero-mechanical-bloat lock converges on the active **21-word** frozen grammar (`17` global + `2` contextual `in`/`by` + `2` loop-only `break`/`continue`) specified in [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md), preserving the amortized $O(1)$ `llms.txt` + `llms-spec.txt` context boundary and zero-keyword-bloat discipline.
- **Ten-Industry Zero-Keyword Closure**: [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) and [`docs/domains/README.md`](../domains/README.md) confirm that the `14+3+2` / 21-word Pareto knee closes all ten modern computing industries (`D01`–`D10`) with **`+0` global keywords** and **`+0` Wall 2 TCB SLOC**, delegating domain abstractions (`Bitemporal<T>`, `HoldLease<Q>`, `Phi<T, Purpose>`, `Tensor<T, Shape>`, `Crdt<S>`, `PageLease<4096>`, `std.search`/`std.analytics`/`std.cdc`) to pure library layers.
- **Active Cutline & MECE Boundary Authority**: Live engineering cutlines and open verification gaps (`GAP-V3-01` through `GAP-V1-02`) are tracked in [`OPEN_GAPS.md`](../../OPEN_GAPS.md) under the Dual-Axis MECE Constitution in [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md).
