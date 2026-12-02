> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md)

# Unified Minimal Compiler Algebra: Five-Kernel Consolidation Architecture

This page describes algebraic design views over the [current compiler paths](README.md), the [algorithm catalog](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md), and the [10-industry zero-keyword domain atlas](../domains/README.md). [Clean Spec](../../spec/README.md) owns normative contracts, and the source determines which operators a path currently invokes.

## 0. First-Principles Algebraic Constitution (`λ_GUA` 4+1 Mother Algebra)

The following model separates resources, numerical constraints, effects, epochs, and refinement. The named operators are useful design references. Their coverage of concrete compiler paths needs implementation evidence.

1. **Single Mother Algebra (`λ_GUA` 4+1 Irreducible Orthogonal Basis):**
   $$
   \operatorname{Basis}(\lambda_{\mathrm{GUA}}) = Q_{\text{comonad}} \;\perp\; I_{\text{Oct}} \;\perp\; E_{(\le k, \le t)} \;\perp\; T_{\text{epoch}} \;\oplus\; \operatorname{Ref}_{(K,\pi)}
   $$
   - $Q_{\text{comonad}}$: Contravariant resource / linearity / multiplicity comonad (`{0, 1, ω}`, Perceus/MVS-2A).
   - $I_{\text{Oct}}$: Covariant index & numeric constraint domain (Intervals $\to$ Packed Octagons $\to$ Local Polyhedra).
   - $E_{(\le k, \le t)}$: Covariant effect & recovery bilattice (`Outcome4`, effect rows, timed affine MPST).
   - $T_{\text{epoch}}$: Epoch fibration (Axiom A2 zero-downtime schema / typestate / CPS migration).
   - $\operatorname{Ref}_{(K,\pi)}$: Meta-level refinement & projection (`GFC3-v1` proof certificates & `GFTSPAN1`/`GFTDEC01` observability).
   - **Exactly 3 Canonical Bridge Laws:** Potential bridge $\Phi : I \to Q$ (AARA cost semantics), modal distribution $\lambda_{q,e}$ (resource-effect interaction), and monotonic epoch ratchet $V_t$.

2. **Five illustrative algorithm families with library implementations.** Their statements depend on the stated models and applicable inputs. End-to-end use and hardware performance require separate evidence.
   1. **SSA Chordal $O(|V| + |E|)$ LexBFS-PEO Exact Coloring — LIVE (`crates/gift-codegen/src/ssa_graph_color.rs`):** Implements `lex_bfs_peo`, `is_perfect_elimination_order`, and `color_chordal_ssa_peo` for linear-time exact coloring on chordal SSA interference graphs, paired with George-Appel Iterated Register Coalescing (`allocate_registers_irc`, `verify_irc_coloring`) as the general-CFG workhorse.
   2. **On-Demand Local CEGAR Packed-Octagon (`±x ± y <= c`) Domain Lifting — LIVE (`crates/gift-verify/src/range_cert.rs`):** Implements `OctagonZone` (`DEFAULT_OCTAGON_FUEL`) and `lift_cegar_octagon_refinement`, escalating precision strictly locally on interval proof failure (`ClosedInterval` $\to$ `Packed Octagon`) without paying global relational-domain overhead.
   3. **Fixed-Degree $d$ AARA Binomial-Basis LP Cost Semantics — LIVE (`crates/gift-verify/src/smtlib.rs`):** Implements `AaraBinomialPotential`, `AaraCostConstraint`, `AaraCostCertificate`, and `verify_aara_binomial_cost_bound` to verify polynomial resource/fuel cost bounds via binomial-basis LP potential functions.
   4. **CALM 3-Tier Automatic RTT Lower-Bound Synthesis — LIVE (`crates/gift-effect/src/persisted_cps.rs`):** Implements `CalmRttTier`, `classify_effect_label_tier`, `CalmSynthesisVerdict`, and `synthesize_calm_rtt_tier`, saturating information-theoretic RTT lower bounds (`0 RTT` monotone / `0 RTT` Escrow bounded / `>= 1 RTT` coordination barrier).
   5. **Zero-Proof-Tax Principal Inference — LIVE (`crates/gift-typeck/src/jpi5.rs`):** Implements `Multiplicity::{Zero, One, Omega}`, `PrincipalJudgment`, and `infer_zero_tax_principal`, unifying Hindley-Milner + `{0, 1, ω}` multiplicity + Packed Octagon/Liquid refinement + AARA LP so human authors declare pure intent without annotation tax.

3. **Unified Proof-Tier Honesty Law (`T0`–`T3`):**
   - **`T0` (Wire-Constant Parity):** Automated byte-for-byte Rust-to-Lean cross-check of wire constants, opcodes, bitmasks, and domain tags.
   - **`T1` (Abstract Model):** Mechanized Lean 4 proofs over abstract IR/calculus models (live counts and `0 sorry` status in [`THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)).
   - **`T2` (Checker / Differential Oracle):** Independent Wall 2 certificate checking and `--verify-diff` verification; scope and current evidence are tracked at the [trust boundary](../../TRUST_BOUNDARY.md).
   - **`T2.5` (Cross-Extracted TCB Equivalence):** Mechanical Lean-to-Rust TCB constant and predicate correspondence (`TcbRustEquivalence.lean`).
   - **`T3` (Certified Compiler End-to-End Bisimulation):** Machine-checked end-to-end equivalence from source AST to emitted machine bytes (CompCert/CakeML bar) — **open in the current assurance model**. [Open engineering gaps](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10).
   - **Constitutional Rule:** NEVER package `T1` abstract models or `T2` differential checks as `T3` certified-compiler bisimulation.

## 1. Algebraic views of the implementation

Five recurring views organize the design. A pass can use several views, or remain outside the shared helpers in a syntactic, wire or target encoder. [Shared operators](../../crates/gift-ir/src/unified_kernel.rs)

- **`UnionFind`**: Deterministic path-compressed union-find with `min(Id)` representative tie-breaking.
- **`MonotoneLattice`** (`Lattice` trait + `solve_monotone_fixed_point` / `FixedPointOutcome`): Fuel-capped Jacobi-style monotone fixed-point solver with explicit widening.
- **`ClosedInterval`**: Lossless `i128` closed-interval domain with hull join, intersection, and bounded threshold widening.
- **`node_operand_ids`**: Canonical zero-duplication `UpqNode` operand extraction helper (used across middle-end & codegen modules including `egraph`, `sccp_gvn_licm`, `alias_escape_sroa`, `liveness_layout`, `structurizer`, `sea_of_nodes_gcm`, `loop_opt`, `ipo_inliner`, `polyhedral_vec`, `persisted_cps_emit`, `jpi5`, `congruence_euf_arith`, `isel_sched`, and `range_cert`).

### Operator roles and applicable claims

The table relates operator families to selected catalog entries. Read bounds under each operator's own assumptions. The view membership describes composition and can overlap.

| View | Mathematical operator | Related catalog entries | Model cost |
| :---: | :--- | :--- | :--- |
| **K1** | **Monotone Lattice Fixed-Point Engine** ($x = \bigsqcup F(x)$ with $\nabla / \Delta$) | SCCP, Closed-Interval AI, `VerifiedRange` `i128` + On-Demand CEGAR Packed-Octagon (`±x ± y <= c`), `ReprSynth` Bit-Width Narrowing, Escape/Taint/Capability/Effect-Row/NLL Dataflow (`#012`, `#018–#019`, `#022`, `#025`, `#030`, `#051–#052`, `#061`) | $O((\|N\| + \|E\|) \cdot h)$ or $O(\|N\| \cdot W)$ with bounded widening $W$ |
| **K2** | **Congruence-Closure Union-Find Engine** ($\langle U, \text{find}, \text{union}, \text{canon}, \text{rebuild} \rangle$) | E-Graph Equality Saturation, GVN, EUF Congruence Closure, Steensgaard Points-To Alias, HM + Zero-Proof-Tax Principal Inference (`jpi5.rs`), Pettis-Hansen Chain Merging, PGO/BOLT C3 Clustering (`#011`, `#027`, `#050`, `#052–#053`, `#058`, `#065`) | $O(N \cdot \alpha(N))$ base union-find; $O(N \log N)$ congruence rebuild |
| **K3** | **Dominator-Tree Structural Spine** ($\langle \text{idom}, \text{DF}, \text{LCA}, \text{LoopTree}, \text{ipdom} \rangle$) | `Hybrid-SemiNCA-BLT`, Cytron DF / Minimal SSA / Out-of-SSA, Click Sea-of-Nodes GCM, Natural Loops / LICM / SCEV / LSR / Unroll / TCO, Hammock/Loop CFG-to-AST Structurizer (`#048–#049`, `#054–#055`, `#060`) | $O((V + E)\alpha(E, V))$ build; $O(1)$–$O(\log V)$ queries |
| **K4** | **Interference & Dependency DAG Engine** ($\langle G_{\text{live}}, G_{\text{int}}, D_{\text{dep}} \rangle$) | Sparse Backward Liveness, Live-Across-Yield CPS Minimization + CALM 3-Tier RTT Synthesis, SSA Chordal $O(\|V\|+\|E\|)$ LexBFS-PEO + George-Appel IRC Graph Coloring (subsuming Linear-Scan), Maximal-Munch ISel, Critical-Path List Scheduling, SLP Isomorphic Pack Discovery (`#026`, `#056`, `#058`, `#062–#064`, `#066`, `#078`) | $O(\|B\| \cdot \|V\|)$ liveness; $O(\|V\|+\|E\|)$ LexBFS-PEO / IRC round; $O(\|N\| \log \|N\|)$ list sched |
| **K5** | **Soundness, Differential Oracle & 4-Tier Wheel Boundary** ($\text{Verify} \circ \text{Emit}$, $\text{Oracle}_3$, $\text{Prune}_{\text{eff}}$) | Wall 2 `GFC3-v1` + 12 Micro-Kernels + `VerdictMux`, Nelson-Oppen + Fixed-Degree $d$ AARA Binomial-Basis LP (`smtlib.rs`), MARCO MUS / QuickXplain, 6-Layer Runtime Stack & 3-Way Bit-Exact Differential Oracle (`ddmin`), Wing-Gong Linearizability + Jepsen Chaos, 4-Tier Wheel Quarantine (21/21 Zone C effect-pruned crates) (`#027–#032`, `#033–#045`, `#081–#088`, `#091–#095`) | Linear $O(\|P\|)$ Wall 2 TCB check; deterministic `op_count` / `fuel` bounds |

The [Clean Spec observability contract](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) asks derived choices to remain traceable via `GFTSPAN1` and `GFTDEC01`. Current `giftc inspect` reports aggregate counters. Keep precise source-to-artifact reporting distinct from those aggregates.

## 2. Kernel 1 — Monotone Lattice Fixed-Point Engine

### 2.1 Algebraic Specification

The lattice model applies where a dataflow problem has monotone transfer functions and suitable joins. Concrete solvers choose finite budgets or widening according to their domains.

$$
x^{(0)} = \bot, \qquad
x^{(k+1)} = \begin{cases}
x^{(k)} \sqcup F(x^{(k)}) & \text{if } h(L) < \infty \text{ or } k < W_{\text{delay}}, \\
x^{(k)} \nabla F(x^{(k)}) & \text{if } h(L) = \infty \text{ and } k \ge W_{\text{delay}},
\end{cases}
\qquad
x^* = \operatorname{lfp}(F) \text{ satisfies } x^* = \bigsqcup F(x^*).
$$

After reaching a post-fixpoint $x^{\text{post}} \sqsupseteq F(x^{\text{post}})$ under widening, at most $N_{\text{narrow}}$ narrowing iterations $y^{(k+1)} = y^{(k)} \Delta F(y^{(k)})$ recover branch-guard precision without ever sacrificing soundness ($x^* \sqsubseteq y^{(k)} \sqsubseteq x^{\text{post}}$).

### 2.2 Determinism & Termination Invariants

1. **Deterministic Worklist Ordering:** The engine MUST use a dense `BlockId` / `NodeId` bitset-backed priority worklist ordered by Reverse Post-Order (RPO) for forward passes and Post-Order (PO) for backward passes. Hash-randomized worklists are forbidden.
2. **Fuel-Bounded Convergence:** Infinite-height domains (`ClosedInterval`) MUST enforce a deterministic widening threshold $W_{\text{delay}}$ and hard iteration cap `max_iters` (never wall-clock timers), falling back soundly to $\top$ on budget exhaustion.
3. **Zero-Float Arithmetic:** All numeric intervals and packed octagons (`±x ± y <= c`) use lossless signed `i128` arithmetic (`[lo, hi]`, with $\bot = \emptyset$ and $\top = [-\infty, +\infty]$), preventing 64-bit boundary wraparound during abstract interpretation.

### 2.3 Unified Trait Interface & Domain Instantiations

The live `gift-ir::unified_kernel` module (`crates/gift-ir/src/unified_kernel.rs`) provides the shared `MonotoneLattice` contract (`Lattice` trait + `solve_monotone_fixed_point` + `ClosedInterval`):

```rust
pub trait Lattice: Clone + Eq {
    fn bottom() -> Self;
    fn join(&self, other: &Self) -> Self;
    fn widen(&self, next: &Self, iter: usize) -> Self;
}
```

| Subsumed Pass | Lattice Carrier $L$ | Join $\sqcup$ | Widening $\nabla$ | Transfer & Output Projection |
| :--- | :--- | :--- | :--- | :--- |
| **Wegman-Zadeck SCCP** (`sccp_gvn_licm.rs`, subsuming `opt.rs`) | Flat constant lattice $\bot < c < \top$ × executable-edge bit | Constant agreement; mismatch $\to \top$ | None (height $h = 2$) | Evaluates `Phi` strictly over executable edges; folds pure ops and prunes unreachable branches. |
| **Closed-Interval AI & LICM** (`sccp_gvn_licm.rs`) | `unified_kernel::ClosedInterval` ($\mathcal{I}_{128}$) | Hull $[\min(a_1,a_2), \max(b_1,b_2)]$ | Threshold widening to $\{0, \pm 2^k - 1, \pm\infty\}$ | Proves loop-invariant expressions non-trapping (non-zero divisors, in-bounds indices) before hoisting. |
| **`VerifiedRange` `i128` + On-Demand CEGAR Packed-Octagon** (`range_cert.rs`) | `ClosedInterval` $\to$ local `OctagonZone` (`±x ± y <= c`) on proof failure | Hull + guard intersection $\sqcap$ + local DBM closure | Bounded threshold widening + fuel-capped `DEFAULT_OCTAGON_FUEL` | Emits signed `RangeCertBundle` (SHA-256 bound); `lift_cegar_octagon_refinement` recovers relational bounds locally before erasing `checked_*` overflow traps. |
| **`ReprSynth` Bit-Width Narrowing** (`repr_synth.rs`) | Minimal enclosing machine width $\{u8, i8, \dots, i128\}$ | Smallest enclosing signed/unsigned integer | None (height $h = 8$) | Narrows abstract `Int` intent types to optimal register/storage widths while preserving exact `i128` semantics. |
| **Escape / Taint / Capability / Effect-Row / NLL** (`alias_escape_sroa.rs`, `lattice.rs`, `row_effects.rs`, `nll.rs`) | $\text{Escape}(\text{None} < \text{Arg} < \text{Global})$, $\mathbb{B}^5$ `CapMask`, $\mathcal{P}_{\text{fin}}(\text{Eff})$, `LoanSet(u64)` | Lattice $\max$, bitwise `\|` / `&`, `BTreeSet::union` | None (finite height) | Drives SROA promotion, `Secret<T>` leak blocking, effect-row discharge, and non-lexical borrow conflict checks. |

### 2.4 Honest Decidability Boundary

By Rice's Theorem and the undecidability of `QF_NIA` (Hilbert's Tenth Problem), no finite-time widening or local CEGAR operator can decide all nonlinear arithmetic bounds. When $\nabla$ or `OctagonZone` fuel exhaustion over-approximates a nonlinear recurrence to $\top$, Kernel 1 MUST fail closed: `ReprSynth` retains the widest safe storage type, and `VerifiedRange` retains checked overflow guards rather than speculating.

## 3. Kernel 2 — Congruence-Closure Union-Find Engine

### 3.1 Algebraic Specification

Equivalence reasoning across optimization, typing, alias analysis, and binary code layout is governed by a single **congruence-closed equivalence relation** $\equiv$ over a finite set of dense integer IDs $U = \{0, \dots, n-1\}$:

1. **Equivalence Axioms:** Reflexivity ($a \equiv a$), symmetry ($a \equiv b \Rightarrow b \equiv a$), transitivity ($a \equiv b \land b \equiv c \Rightarrow a \equiv c$).
2. **Congruence Axiom:** For any $k$-ary operator $f$ and arguments $\vec{a}, \vec{b}$,
   $$
   (\forall i \in [1, k],\; a_i \equiv b_i) \implies f(a_1, \dots, a_k) \equiv f(b_1, \dots, b_k).
   $$
3. **Deterministic Canonicalization Law:** Path-compressed `find(x)` and union-by-min-ID MUST break ties strictly by `min(Id)` (never memory address or hash order), guaranteeing identical canonical class representatives across all build hosts.

### 3.2 Unified Engine & Subsumed Passes

The shared `gift-ir::unified_kernel::UnionFind` replaces standalone union-find implementations across six core domains:

| Subsumed Pass | Universe $U$ | Equivalence Merge Rule | Congruence / Cost Payload |
| :--- | :--- | :--- | :--- |
| **E-Graph Equality Saturation** (`egraph.rs`) | `EClassId(u32)` over pure `UpqNode` e-nodes | Fuel-bounded algebraic rewrite rules ($x + 0 \equiv x$, $x \cdot 2 \equiv x \ll 1$, associativity/commutativity) | Hashcons table (`BTreeMap<ENode, EClassId>`) + worklist `rebuild()` restoring congruence + deterministic `CostModel` extraction. |
| **Dominator-Scoped GVN** (`sccp_gvn_licm.rs`) | Pure SSA `NodeId(u32)` | Canonicalized `(Opcode, canon(args...))` lookup in dominator preorder | Zero-rewrite specialization of congruence closure: merges identical pure computations along dominating paths in $O(\|N\| \log \|N\|)$. |
| **EUF Congruence Closure** (`congruence_euf_arith.rs`, `smtlib.rs`) | SMT `TermId(u32)` | Asserted equalities $t_1 = t_2$ + Nelson-Oppen interface equalities | Signature table + parent use-lists + disequality conflict check ($t_1 \neq t_2 \land \text{find}(t_1) = \text{find}(t_2) \Rightarrow \text{UNSAT}$) + proof-forest explanation for `GFC3-v1`. |
| **Steensgaard Points-To Alias** (`alias_escape_sroa.rs`) | Abstract memory locations `LocId(u32)` | Unification on pointer assignment/deref (`*p = q` merges $\text{pts}(p)$ with $q$) | Almost-linear $O(N \cdot \alpha(N))$ flow-insensitive points-to graph with `min(NodeId)` tie-breaking, feeding SROA and memory dependence edges. |
| **Zero-Proof-Tax Principal Inference & HM Unification** (`jpi5.rs`) | Type variables `TyVar(u32)` | Structural unification with occurs-check + `{0, 1, ω}` multiplicity + refinement/AARA coupling | `infer_zero_tax_principal` yields `PrincipalJudgment` unifying HM types, `Multiplicity`, Packed Octagon/Liquid refinements, and AARA cost constraints with `unified_kernel::UnionFind`. |
| **Pettis-Hansen Chain Merging & PGO/BOLT C3 Call-Chain Clustering** (`liveness_layout.rs`, `pgo_bolt_layout.rs`) | Basic-block chains / call-graph function clusters | Greedy edge-weight descending merge (`BTreeMap`-ordered) | Merges hot fall-through basic blocks (Pettis-Hansen) and hot caller-callee functions (C3) into contiguous I-cache chains while respecting page/size caps. |

### 3.3 Why E-Graph + GVN Subsumes Ad-Hoc Peephole Passes

In `crates/gift-ir/src/opt.rs` (originally `1,396` SLOC, now compressed to `344` LOC), algebraic identities (`x + 0`, `x * 1`, `x ^ x`, double negation) were originally implemented as sequential, phase-order-sensitive AST/IR rewrites. Under Kernel 2, pure algebraic identities live in the fuel-bounded E-Graph (`egraph.rs`) and `sccp_gvn_licm.rs`, while `opt.rs` remains a thin compatibility facade with deterministic termination via explicit `fuel`, `node_limit`, and `iter_limit` counters.

## 4. Kernel 3 — Dominator-Tree Structural Spine

### 4.1 Algebraic Specification

Control-flow structure across SSA construction, global code motion, loop optimization, and structured source recovery is completely determined by the **dominator lattice** $(B, \text{dom})$ and its dual **post-dominator lattice** $(B, \text{pdom})$ over a control-flow graph $G = (B, E, b_{\text{entry}}, b_{\text{exit}})$:

- **Immediate Dominator (`idom`):** Unique strict dominator closest to $b$, forming a rooted tree $T_{\text{dom}}$ with Euler-tour / DFS-interval timestamps $(\text{tin}[b], \text{tout}[b])$ enabling $O(1)$ dominance queries:
  $$
  a \;\text{dom}\; b \iff \text{tin}[a] \le \text{tin}[b] \le \text{tout}[b].
  $$
- **Dominance Frontier (`DF`):** $\text{DF}(b) = \{ y \in B \mid (\exists p \in \text{pred}(y),\; b \;\text{dom}\; p) \land \neg(b \;\text{sdom}\; y) \}$.
- **Lowest Common Ancestor (`dom_lca`):** Deepest common dominator of all uses of a value, bounding legal late placement.
- **Natural Loop Nesting (`LoopTree`):** Every back-edge $(u \to h)$ with $h \;\text{dom}\; u$ defines a unique natural loop $L(h, u) = \{b \mid b \text{ reaches } u \text{ without passing } h\} \cup \{h\}$ with header $h$ and nesting depth $\text{depth}(b)$.

### 4.2 Unified Structural Spine & Subsumed Passes

A single cached `DomTree` spine plus shared `unified_kernel::node_operand_ids` feeds all five structural consumers:

| Subsumed Pass | `DomSpine` Primitive Consumed | Soundness Invariant |
| :--- | :--- | :--- |
| **`Hybrid-SemiNCA-BLT`** (`dom.rs`) | Computes `idom`, `dom_children`, `(tin, tout)`, `rpo` | Switches deterministically at $\|B\| = 4096$ between Georgiadis Semi-NCA (fast low-constant path) and Balanced Lengauer-Tarjan ($O((V+E)\alpha(E,V))$ worst-case protection against adversarial CFGs). |
| **Cytron Minimal SSA & Parallel-Copy Out-of-SSA** (`cytron_ssa.rs`) | Iterated `DF(b)` + `dom_children` preorder rename | Places minimal `Phi` nodes; Out-of-SSA breaks parallel-copy swap cycles with a single scratch temporary, eliminating lost-copy and swap hazards. |
| **Cliff Click Sea-of-Nodes GCM** (`sea_of_nodes_gcm.rs`) | `idom`, `dom_lca`, `loop_depth`, `node_operand_ids` | Schedule-Early places pure nodes at highest legal dominator; Schedule-Late places them at `dom_lca` of all uses; selects minimum `loop_depth` block along the dominator chain. Pinned nodes (traps, side effects, `Phi`, terminators) never float; post-pass verifies every def dominates every use. |
| **Natural Loops / LICM / SCEV / LSR / Bounded Unrolling / TCO** (`loop_opt.rs`) | `LoopTree`, back-edges, preheaders, Wu-Larus edge weights, `node_operand_ids` | Hoists pure non-trapping invariants to preheaders; reduces affine induction recurrences (`{base, +, step}`) via checked strength reduction; caps unrolling by L1i byte budget; lowers self-tail-calls only when linear cleanup obligations are empty. |
| **Hammock / Natural-Loop CFG-to-AST Structurizer** (`structurizer.rs`) | `idom` + dual `ipdom` + `LoopTree`, `node_operand_ids` | Recovers structured `if`/`else`, `while`/`loop`, `break`/`continue` ASTs directly from GPQ-SSA for idiomatic Rust-0 emission and SPIR-V structured merge headers; falls back deterministically to a verified state-machine loop for irreducible CFGs. |

## 5. Kernel 4 — Interference & Dependency DAG Engine

### 5.1 Algebraic Specification

Backend lowering, register allocation, instruction selection, scheduling, and SIMD packing all reduce to two dual graph views over SSA values and machine instructions:

1. **Sparse Liveness & Interference Graph $G_{\text{int}} = (V, E_{\text{int}}, E_{\text{move}})$:**
   - Exact backward CFG liveness computes $\text{LiveIn}(b)$ and $\text{LiveOut}(b)$ via bitset fixed-point over dense `NodeId` indices.
   - Two virtual registers $u \neq v$ interfere ($(u, v) \in E_{\text{int}}$) iff $u$ is live at the definition point of $v$ (or vice versa), excluding move-related pairs $(u, v) \in E_{\text{move}}$ when their live ranges do not otherwise overlap.
2. **Instruction Dependency DAG $D_{\text{dep}} = (I, E_{\text{data}} \cup E_{\text{mem}} \cup E_{\text{ctrl}})$:**
   - Directed acyclic graph per basic block / trace encoding true data dependencies, Steensgaard-filtered memory ordering edges, and effect/trap control barriers.

### 5.2 Subsuming Linear-Scan: SSA Chordal LexBFS-PEO + George-Appel IRC

Prior to consolidation, `gift-codegen` maintained two full register allocators (`regalloc.rs` at `924` LOC and `ssa_graph_color.rs` at `1,430` LOC). For SSA-form IR, interference graphs are **chordal** before coalescing, admitting exact $O(|V| + |E|)$ coloring via Lexicographic Breadth-First Search Perfect Elimination Ordering (`lex_bfs_peo`, `is_perfect_elimination_order`, `color_chordal_ssa_peo`), with George-Appel Iterated Register Coalescing (`allocate_registers_irc`, `verify_irc_coloring`) providing move/Phi coalescing and general-CFG fallback.

**`crates/gift-codegen/src/ssa_graph_color.rs`** provides the live $O(|V| + |E|)$ LexBFS-PEO exact coloring engine alongside George-Appel IRC, and **`crates/gift-codegen/src/regalloc.rs`** serves as a `249` LOC thin compatibility facade delegating to the unified coloring spine.

### 5.3 Unified Engine & Subsumed Passes

| Subsumed Pass | Graph View | Deterministic Algorithm & Soundness Guard |
| :--- | :--- | :--- |
| **Sparse Backward Liveness & Last-Use `.clone() -> move`** (`liveness_layout.rs`) | $G_{\text{live}}$ (`node_operand_ids`) | Identifies exact last-use sites to downgrade `.clone()` to move; excludes values live across loop back-edges. |
| **Live-Across-Yield CPS Minimization & CALM 3-Tier RTT** (`persisted_cps_emit.rs`, `persisted_cps.rs`) | $G_{\text{live}}$ restricted to `EffPerform` / `EpochBarrier` | Minimizes serialized `GFCPS1` checkpoint state to live-across-yield variables (Axiom A2); `synthesize_calm_rtt_tier` classifies distributed operations into `0 RTT` monotone, `0 RTT` Escrow bounded, or `>= 1 RTT` coordination barriers. |
| **SSA Chordal $O(\|V\|+\|E\|)$ LexBFS-PEO & George-Appel IRC** (`ssa_graph_color.rs`, delegating `regalloc.rs`) | $G_{\text{int}} = (V, E_{\text{int}}, E_{\text{move}})$ | Exact $O(\|V\|+\|E\|)$ LexBFS-PEO chordal coloring + Simplify / Coalesce (Briggs & George) / Freeze / Potential-Spill / Select IRC; deterministic `NodeId` tie-breaking; mechanical `verify_irc_coloring` post-check. |
| **Maximal-Munch ISel** (`isel_sched.rs`) | $D_{\text{dep}}$ (`node_operand_ids`) | Bottom-up longest-tile matching fuses x86-64 scaled-index `LEA` and AArch64 `MADD`/`MSUB` while preserving checked overflow-trap semantics (`R-01..R-03`). |
| **Critical-Path Latency List Scheduling** (`isel_sched.rs`) | $D_{\text{dep}}$ (block DAG) | Ready-queue priority by longest latency path to sink, tie-broken by `NodeId`; strictly respects memory and trap barrier edges. |
| **SLP Isomorphic Pack Discovery & Native SIMD Bridge** (`polyhedral_vec.rs`, `simd_native.rs`) | $D_{\text{dep}}$ + `i128` GCD/Banerjee dependence test | Groups isomorphic independent scalar chains into `128b`/`256b` `SlpPack`s only when `SlpCostDelta > 0`, lowering directly to AVX2 VEX and AArch64 NEON. |

## 6. Kernel 5 — Soundness, Differential Oracle, 6-Layer Runtime & 4-Tier Wheel Boundary

This view relates the algorithm being checked, its producer and its independent or comparative evidence across the 3-binary split (`giftc`, `gift-verifier`, `gift-ops`). The boundaries are distinct.

- **Independent checkers (`gift-verifier`, Wall 2).** The [trust boundary](../../TRUST_BOUNDARY.md) owns verifier modes, receipts, dependencies and scope. Current SLOC is in the [workspace snapshot](../generated/SYSTEM_SNAPSHOT.md#workspace-topology).
- **Compiler-side reasoning (`giftc`, Wall 1).** [The range analysis and solver library](../../crates/gift-verify/) runs inside Wall 1. The [Rust-0 evidence boundary](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) records the path that consumes the derived intervals.
- **6-Layer runtime stack & differential checks (`gift-runtime`).** The [security reference](../reference/SECURITY_AND_THREAT_MODEL.md) owns the L0–L5 acyclic runtime stack. The [current CLI](../reference/CLI_REFERENCE.md#giftc-commands) compares two VM runs with `--verify-diff`. [Open gaps](../../OPEN_GAPS.md) own native parity and production integration evidence.

### 6.2 4-Tier Anti-NIH Wheel Quarantine Boundary (`21/21` Effect-Pruned Catalog)

See the [4-tier wheel quarantine and Zone C catalog](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md). Workspace build profiles and selected features are described by the [toolchain reference](../reference/TOOLCHAIN.md).

## 7. Reading the catalog through these views

Keep the entry ID in the [catalog](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md). Tags in the views can overlap because they answer different questions. For example, range analysis (`#030`) uses a lattice and carries evidence, while value numbering (`#052`) combines propagation with equality. These relations explain how to read the design. A claim about a specific entry requires its own source and executable evidence.

## 8. Constitutional Non-Negotiables During Algebraic Unification

Consolidation MUST NEVER weaken any constitutional guarantee in [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) (live measured SLOC and hard budgets reside in [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology)):

1. **Wall 2 TCB Air-Gap Is Untouchable:** `gift-tcb-core`, the `12` `tcb/gift-mk-*` micro-kernels, and `tcb/gift-verdict-mux` MUST stay strictly within their constitutional SLOC ceilings (`TRUST_BOUNDARY.md`), contain `0` inline `#[cfg(test)]` code in `src/`, and MUST NEVER depend on Kernels 1–4 or share mutable optimizer code with Wall 1.
2. **Dependency boundaries.** Strict zero external dependencies apply to Wall 2. Wall 1 features and optional ejected Tier 3 dependencies have separate owners. [Toolchain](../reference/TOOLCHAIN.md) · [Zone C](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)
3. **Behavior evidence.** Run the [engineering gates](../../scripts/README.md) and the applicable [actual Rust-0 checks](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary). Claims involving target execution require a target run in addition to VM differential evidence.
4. **Zero Regressions in Observability Symmetry:** Consolidating passes into Kernels 1–4 MUST preserve `GFTSPAN1` / `GFTDEC01` provenance and `giftc inspect` visibility for every range proof, bit-width synthesis, register spill, and effect-row wheel-pruning decision.
