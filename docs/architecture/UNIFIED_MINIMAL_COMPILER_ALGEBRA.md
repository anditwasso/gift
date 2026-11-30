# Unified Minimal Compiler Algebra: Grand Unification & Radical Subtraction Manifesto

**Document ID:** `GIFT-ARCH-UNIFIED-MINIMAL-ALGEBRA-2026`  
**Workspace Anchor:** Gift `v0.2.0` Star-11 27-Crate Monorepo (`Cargo.toml`, Rust 2024, `MSRV 1.100`, `#![forbid(unsafe_code)]`)  
**Upstream SSOT:** [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`](../../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) · [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](./COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md)  
**Status:** Normative Architecture Manifesto (Wave 14 Radical Subtractive Unification)

---

## 0. First-Principles Philosophical Constitution Anchor (`λ_GUA` 4+1 Mother Algebra)

Before collapsing implementation algorithms into 5 engineering kernels, Gift's entire compiler and verification architecture is anchored to a single, non-negotiable **First-Principles Mathematical Constitution** (forbidding "blacklist bans + ad-hoc patch stitching"):

1. **Single Mother Algebra (`λ_GUA` 4+1 Irreducible Orthogonal Basis):**
   $$
   \operatorname{Basis}(\lambda_{\mathrm{GUA}}) = Q_{\text{comonad}} \;\perp\; I_{\text{Oct}} \;\perp\; E_{(\le k, \le t)} \;\perp\; T_{\text{epoch}} \;\oplus\; \operatorname{Ref}_{(K,\pi)}
   $$
   - $Q_{\text{comonad}}$: Contravariant resource / linearity / multiplicity comonad (`{0, 1, ω}`, Perceus/MVS-2A).
   - $I_{\text{Oct}}$: Covariant index & numeric constraint domain (Intervals $\to$ Packed Octagons $\to$ Local Polyhedra).
   - $E_{(\le k, \le t)}$: Covariant effect & recovery bilattice (`Outcome4`, effect rows, timed affine MPST).
   - $T_{\text{epoch}}$: Epoch fibration (Axiom A2 zero-downtime schema / typestate / CPS migration).
   - $\operatorname{Ref}_{(K,\pi)}$: Meta-level refinement & projection (`GFC3-v1` proof certificates & `GFTSPAN1` observability).
   - **Exactly 3 Canonical Bridge Laws:** Potential bridge $\Phi : I \to Q$ (AARA cost semantics), modal distribution $\lambda_{q,e}$ (resource-effect interaction), and monotonic epoch ratchet $V_t$.

2. **5 Lower-Bound-Saturated Optimal Algorithms (Theoretical Asymptotic Targets):**
   - **SSA Chordal Exact Coloring:** SSA interference graphs are chordal $\implies$ $O(|V| + |E|)$ LexBFS-PEO exact coloring + single-block $O(n^3)$ max-weight matching + Zone A DSA ILP (with George-Appel IRC as the general-CFG workhorse).
   - **On-Demand Local CEGAR Abstract Domain Lifting:** Escalate precision strictly locally on proof failure: `Interval` $\to$ `Packed Octagon` $\to$ `Local Polyhedra` (never pay global polyhedra cost).
   - **Fixed-Degree $d$ AARA Binomial-Basis LP Cost Semantics:** Prove real resource/fuel cost semantics (not merely observational equivalence) via polynomial potential functions.
   - **CALM 3-Tier Automatic Synthesis:** Saturate information-theoretic RTT lower bounds (`0 RTT` monotone / `0 RTT` Escrow bounded / `>= 1 RTT` coordination barrier).
   - **Zero-Proof-Tax Principal Inference:** Unify Hindley-Milner + `{0, 1, ω}` multiplicity + Packed Octagon/Liquid + AARA LP so human authors declare pure intent without annotation tax.

3. **Proof-Tier Honesty Law (`L1` / `L2` / `L3`):**
   - **`L1` (Abstract Model):** Lean 4 / formal specification proofs over abstract IR/calculus models.
   - **`L2` (Checker / Differential Oracle):** Wall 2 `GFC3-v1` independent checkers + 3-way bit-exact `UpqVm` differential oracle + `ddmin`.
   - **`L3` (Certified Compiler End-to-End Bisimulation):** Machine-checked end-to-end equivalence from source AST to emitted machine bytes (CompCert/CakeML bar).
   - **Constitutional Rule:** NEVER package `L1` abstract models or `L2` differential checks as `L3` certified-compiler bisimulation.

---

## 1. First-Principles Thesis: Why 95 Algorithms Collapse Into 5 Irreducible Kernels

Across Waves 1–13, the Gift `v0.2.0` Star-11 workspace accumulated **95 named algorithms** spanning `121,597` source lines of Rust (`106,633` SLOC across the 7 core compiler crates `gift-ir`, `gift-codegen`, `gift-syntax`, `gift-verify`, `gift-typeck`, `gift-effect`, and `gift-mem`). While every algorithm in [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](./COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) is deterministic and `#![forbid(unsafe_code)]`, inspecting their underlying mathematical operators reveals massive **structural duplication**:

1. **Duplicate Worklists & Lattices:** Sparse Conditional Constant Propagation (`sccp_gvn_licm.rs`), ad-hoc constant folding (`opt.rs`), closed-interval LICM (`sccp_gvn_licm.rs`), `VerifiedRange` `i128` proof erasure (`range_cert.rs`), `ReprSynth` bit-width narrowing (`repr_synth.rs`), non-lexical lifetime loan propagation (`nll.rs`), and escape/taint/effect-row propagation (`alias_escape_sroa.rs`, `row_effects.rs`, `lattice.rs`) each re-implement monotone transfer functions and chaotic iteration worklists over the same 16-byte `UpqNode` arena.
2. **Duplicate Union-Find & Congruence Engines:** E-Graph equality saturation (`egraph.rs`), dominator-scoped GVN (`sccp_gvn_licm.rs`), EUF congruence closure (`congruence_euf_arith.rs`, `smtlib.rs`), Steensgaard points-to alias analysis (`alias_escape_sroa.rs`), Hindley-Milner unification (`jpi5.rs`), Pettis-Hansen basic-block chain merging (`liveness_layout.rs`), and PGO/BOLT C3 call-chain clustering (`pgo_bolt_layout.rs`) each re-implement path-compressed union-find and equivalence-class canonicalization.
3. **Duplicate CFG / Dominance Traversals:** `Hybrid-SemiNCA-BLT` (`dom.rs`), Cytron dominance frontier and minimal SSA construction (`cytron_ssa.rs`), Cliff Click Sea-of-Nodes GCM (`sea_of_nodes_gcm.rs`), natural-loop discovery / LICM / SCEV (`loop_opt.rs`), and hammock/loop CFG-to-AST structurization (`structurizer.rs`) each traverse or reconstruct overlapping dominator, post-dominator, and loop-nesting hierarchies.
4. **Duplicate Interference & DAG Schedulers:** Poletto-Sarkar linear-scan register allocation (`regalloc.rs`) is strictly subsumed by George-Appel Iterated Register Coalescing (`ssa_graph_color.rs`), while sparse backward liveness (`liveness_layout.rs`), live-across-yield CPS frame minimization (`persisted_cps_emit.rs`), Maximal-Munch instruction selection, critical-path latency list scheduling (`isel_sched.rs`), and SLP isomorphic pack discovery (`polyhedral_vec.rs`) all operate over a single data/interference DAG abstraction.
5. **Duplicate Backend & Emitter Shells:** `wasm_spirv.rs` duplicates `wasm_emit.rs` + `spirv_emit.rs`, and `rust0_masterpiece.rs` (`5,106` SLOC) duplicates interval narrowing, structurization, and identifier sanitization logic already owned by upstream kernels.

### The Irreducibility Principle

An algebraic kernel is **irreducible** if and only if its core mathematical operator cannot be expressed as an instance of another kernel without losing asymptotic complexity guarantees, termination determinism, or trust-boundary isolation. Applying this criterion to all 95 algorithms yields exactly **5 Irreducible Algebraic Kernels**, surrounded by thin, stateless **Syntactic / Wire / ISA Leaf Encoders** (the frozen 21-word LL(1) lexer/parser/formatter in `gift-syntax`, the 16-byte `UpqNode` SoA table and binary wire codecs in `gift-ir`, and the fixed byte-stream instruction encoders in `gift-codegen`):

| Kernel | Irreducible Mathematical Operator | Subsumed Algorithm Families (from 95-Algorithm Ledger) | Complexity Contract |
| :---: | :--- | :--- | :--- |
| **K1** | **Monotone Lattice Fixed-Point Engine** ($x = \bigsqcup F(x)$ with $\nabla / \Delta$) | SCCP, Closed-Interval AI, `VerifiedRange` `i128` Proof Erasure, `ReprSynth` Bit-Width Narrowing, Escape/Taint/Capability/Effect-Row/NLL Dataflow (`#012`, `#018–#019`, `#022`, `#025`, `#030`, `#051–#052`, `#061`) | $O((\|N\| + \|E\|) \cdot h)$ or $O(\|N\| \cdot W)$ with bounded widening $W$ |
| **K2** | **Congruence-Closure Union-Find Engine** ($\langle U, \text{find}, \text{union}, \text{canon}, \text{rebuild} \rangle$) | E-Graph Equality Saturation, GVN, EUF Congruence Closure, Steensgaard Points-To Alias, HM Unification, Pettis-Hansen Chain Merging, PGO/BOLT C3 Clustering (`#011`, `#027`, `#050`, `#052–#053`, `#058`, `#065`) | $O(N \cdot \alpha(N))$ base union-find; $O(N \log N)$ congruence rebuild |
| **K3** | **Dominator-Tree Structural Spine** ($\langle \text{idom}, \text{DF}, \text{LCA}, \text{LoopTree}, \text{ipdom} \rangle$) | `Hybrid-SemiNCA-BLT`, Cytron DF / Minimal SSA / Out-of-SSA, Click Sea-of-Nodes GCM, Natural Loops / LICM / SCEV / LSR / Unroll / TCO, Hammock/Loop CFG-to-AST Structurizer (`#048–#049`, `#054–#055`, `#060`) | $O((V + E)\alpha(E, V))$ build; $O(1)$–$O(\log V)$ queries |
| **K4** | **Interference & Dependency DAG Engine** ($\langle G_{\text{live}}, G_{\text{int}}, D_{\text{dep}} \rangle$) | Sparse Backward Liveness, Live-Across-Yield CPS Minimization, George-Appel IRC Graph Coloring (subsuming Linear-Scan), Maximal-Munch ISel, Critical-Path List Scheduling, SLP Isomorphic Pack Discovery (`#056`, `#058`, `#062–#064`, `#066`, `#078`) | $O(\|B\| \cdot \|V\|)$ liveness; $O(V + E)$ IRC round; $O(\|N\| \log \|N\|)$ list sched |
| **K5** | **Soundness, Differential Oracle & Anti-NIH Boundary** ($\text{Verify} \circ \text{Emit}$, $\text{Oracle}_3$, $\text{Prune}_{\text{eff}}$) | Wall 2 `GFC3-v1` + 12 Micro-Kernels + `VerdictMux`, Nelson-Oppen, MARCO MUS / QuickXplain, 3-Way Bit-Exact Differential Oracle (`ddmin`), Wing-Gong Linearizability + Jepsen Chaos, 4-Tier `sota-wheels` (21/21 effect-pruned crates) (`#027–#032`, `#033–#045`, `#081–#088`, `#091–#095`) | Linear $O(\|P\|)$ Wall 2 TCB check; deterministic `op_count` / `fuel` bounds |

> **Observability Symmetry Law:** Collapsing 95 passes into 5 algebraic kernels MUST NOT obscure compiler decisions from the human author or AI agent. Every fixed-point convergence (K1), equivalence-class extraction (K2), code-motion / loop transform (K3), coloring / spill / SLP pack decision (K4), and proof-erasure or wheel-pruning verdict (K5) MUST emit deterministic, `GFTSPAN1`-anchored projections inspectable via `giftc inspect`.

---

## 2. Kernel 1 — Monotone Lattice Fixed-Point Engine

### 2.1 Algebraic Specification

Every forward or backward static dataflow, range, bit-width, taint, capability, and effect analysis in Gift is an instance of a single **complete lattice** $(L, \sqsubseteq, \bot, \top, \sqcup, \sqcap)$ equipped with monotone transfer functions $F : L^n \to L^n$ and optional **Cousot-Cousot widening** ($\nabla$) and **narrowing** ($\Delta$) operators for infinite-height domains:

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
2. **Fuel-Bounded Convergence:** Infinite-height domains (`ClosedInterval<i128>`) MUST enforce a deterministic widening threshold $W_{\text{delay}}$ and hard iteration cap `max_iterations` (never wall-clock timers), falling back soundly to $\top$ on budget exhaustion.
3. **Zero-Float Arithmetic:** All numeric intervals use lossless signed `i128` arithmetic (`[lo, hi]`, with $\bot = \emptyset$ and $\top = [-\infty, +\infty]$), preventing 64-bit boundary wraparound during abstract interpretation.

### 2.3 Unified Trait Interface & Domain Instantiations

A single generic kernel `LatticeEngine<D: MonotoneDomain>` in `gift-ir` replaces seven separate worklist loops:

```rust
pub trait MonotoneDomain {
    type Elem: Clone + PartialEq + Eq;
    fn bottom() -> Self::Elem;
    fn top() -> Self::Elem;
    fn join(a: &Self::Elem, b: &Self::Elem) -> Self::Elem;
    fn widen(prev: &Self::Elem, next: &Self::Elem, step: u32) -> Self::Elem {
        let _ = step;
        Self::join(prev, next)
    }
    fn narrow(prev: &Self::Elem, next: &Self::Elem) -> Self::Elem {
        let _ = next;
        prev.clone()
    }
}
```

| Subsumed Pass | Lattice Carrier $L$ | Join $\sqcup$ | Widening $\nabla$ | Transfer & Output Projection |
| :--- | :--- | :--- | :--- | :--- |
| **Wegman-Zadeck SCCP** (`sccp_gvn_licm.rs`, replacing `opt.rs`) | Flat constant lattice $\bot < c < \top$ × executable-edge bit | Constant agreement; mismatch $\to \top$ | None (height $h = 2$) | Evaluates `Phi` strictly over executable edges; folds pure ops and prunes unreachable branches. |
| **Closed-Interval AI & LICM** (`sccp_gvn_licm.rs`) | $\mathcal{I}_{128} = \{\bot\} \cup \{[a,b] \mid a \le b \in \mathbb{Z}_{128}\}$ | Hull $[\min(a_1,a_2), \max(b_1,b_2)]$ | Threshold widening to $\{0, \pm 2^k - 1, \pm\infty\}$ | Proves loop-invariant expressions non-trapping (non-zero divisors, in-bounds indices) before hoisting. |
| **`VerifiedRange` `i128` Proof Erasure** (`range_cert.rs`) | $\mathcal{I}_{128}$ refined by branch guards & `@requires` | Hull + guard intersection $\sqcap$ | Bounded threshold widening + narrowing $\Delta$ | Emits signed `RangeCertBundle` (SHA-256 bound); sole legal gate for erasing `checked_*` overflow traps in Rust-0 and native lanes. |
| **`ReprSynth` Bit-Width Narrowing** (`repr_synth.rs`) | Minimal enclosing machine width $\{u8, i8, \dots, i128\}$ | Smallest enclosing signed/unsigned integer | None (height $h = 8$) | Narrows abstract `Int` intent types to optimal register/storage widths while preserving exact `i128` semantics. |
| **Escape / Taint / Capability / Effect-Row / NLL** (`alias_escape_sroa.rs`, `lattice.rs`, `row_effects.rs`, `nll.rs`) | $\text{Escape}(\text{None} < \text{Arg} < \text{Global})$, $\mathbb{B}^5$ `CapMask`, $\mathcal{P}_{\text{fin}}(\text{Eff})$, `LoanSet(u64)` | Lattice $\max$, bitwise `\|` / `&`, `BTreeSet::union` | None (finite height) | Drives SROA promotion, `Secret<T>` leak blocking, effect-row discharge, and non-lexical borrow conflict checks. |

### 2.4 Honest Decidability Boundary

By Rice's Theorem and the undecidability of `QF_NIA` (Hilbert's Tenth Problem), no finite-time widening operator can decide all nonlinear arithmetic bounds. When $\nabla$ over-approximates a nonlinear recurrence to $\top$, Kernel 1 MUST fail closed: `ReprSynth` retains the widest safe storage type, and `VerifiedRange` retains checked overflow guards rather than speculating.

---

## 3. Kernel 2 — Congruence-Closure Union-Find Engine

### 3.1 Algebraic Specification

Equivalence reasoning across optimization, typing, alias analysis, and binary code layout is governed by a single **congruence-closed equivalence relation** $\equiv$ over a finite set of dense integer IDs $U = \{0, \dots, n-1\}$:

1. **Equivalence Axioms:** Reflexivity ($a \equiv a$), symmetry ($a \equiv b \Rightarrow b \equiv a$), transitivity ($a \equiv b \land b \equiv c \Rightarrow a \equiv c$).
2. **Congruence Axiom:** For any $k$-ary operator $f$ and arguments $\vec{a}, \vec{b}$,
   $$
   (\forall i \in [1, k],\; a_i \equiv b_i) \implies f(a_1, \dots, a_k) \equiv f(b_1, \dots, b_k).
   $$
3. **Deterministic Canonicalization Law:** Path-compressed `find(x)` and union-by-rank/min-ID MUST break ties strictly by `min(Id)` (never memory address or hash order), guaranteeing identical canonical class representatives across all build hosts.

### 3.2 Unified Engine & Subsumed Passes

A single parameterized `CongruenceUnionFind<Payload>` engine replaces six standalone union-find implementations:

| Subsumed Pass | Universe $U$ | Equivalence Merge Rule | Congruence / Cost Payload |
| :--- | :--- | :--- | :--- |
| **E-Graph Equality Saturation** (`egraph.rs`) | `EClassId(u32)` over pure `UpqNode` e-nodes | Fuel-bounded algebraic rewrite rules ($x + 0 \equiv x$, $x \cdot 2 \equiv x \ll 1$, associativity/commutativity) | Hashcons table (`BTreeMap<ENode, EClassId>`) + worklist `rebuild()` restoring congruence + deterministic `CostModel` extraction. |
| **Dominator-Scoped GVN** (`sccp_gvn_licm.rs`) | Pure SSA `NodeId(u32)` | Canonicalized `(Opcode, canon(args...))` lookup in dominator preorder | Zero-rewrite specialization of congruence closure: merges identical pure computations along dominating paths in $O(\|N\| \log \|N\|)$. |
| **EUF Congruence Closure** (`congruence_euf_arith.rs`, `smtlib.rs`) | SMT `TermId(u32)` | Asserted equalities $t_1 = t_2$ + Nelson-Oppen interface equalities | Signature table + parent use-lists + disequality conflict check ($t_1 \neq t_2 \land \text{find}(t_1) = \text{find}(t_2) \Rightarrow \text{UNSAT}$) + proof-forest explanation for `GFC3-v1`. |
| **Steensgaard Points-To Alias** (`alias_escape_sroa.rs`) | Abstract memory locations `LocId(u32)` | Unification on pointer assignment/deref (`*p = q` merges $\text{pts}(p)$ with $q$) | Almost-linear $O(N \cdot \alpha(N))$ flow-insensitive points-to graph with `min(NodeId)` tie-breaking, feeding SROA and memory dependence edges. |
| **Hindley-Milner Type Unification** (`jpi5.rs`) | Type variables `TyVar(u32)` | Structural unification with occurs-check | Congruence over type constructors (`Fn`, `Tuple`, `Adt`, `Row`) with secret-taint and capability propagation. |
| **Pettis-Hansen Chain Merging & PGO/BOLT C3 Call-Chain Clustering** (`liveness_layout.rs`, `pgo_bolt_layout.rs`) | Basic-block chains / call-graph function clusters | Greedy edge-weight descending merge (`BTreeMap`-ordered) | Merges hot fall-through basic blocks (Pettis-Hansen) and hot caller-callee functions (C3) into contiguous I-cache chains while respecting page/size caps. |

### 3.3 Why E-Graph + GVN Subsumes Ad-Hoc Peephole Passes

In `crates/gift-ir/src/opt.rs` (`1,396` LOC), algebraic identities (`x + 0`, `x * 1`, `x ^ x`, double negation) were implemented as sequential, phase-order-sensitive AST/IR rewrites. Under Kernel 2, every pure algebraic identity is a declarative rewrite rule in the fuel-bounded E-Graph (`egraph.rs`), eliminating phase-ordering pathologies while guaranteeing termination via explicit `fuel`, `node_limit`, and `iter_limit` counters.

---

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

A single cached `DomSpine` (computed once per CFG mutation and incrementally invalidated) feeds all five structural consumers:

| Subsumed Pass | `DomSpine` Primitive Consumed | Soundness Invariant |
| :--- | :--- | :--- |
| **`Hybrid-SemiNCA-BLT`** (`dom.rs`) | Computes `idom`, `dom_children`, `(tin, tout)`, `rpo` | Switches deterministically at $\|B\| = 4096$ between Georgiadis Semi-NCA (fast low-constant path) and Balanced Lengauer-Tarjan ($O((V+E)\alpha(E,V))$ worst-case protection against adversarial CFGs). |
| **Cytron Minimal SSA & Parallel-Copy Out-of-SSA** (`cytron_ssa.rs`) | Iterated `DF(b)` + `dom_children` preorder rename | Places minimal `Phi` nodes; Out-of-SSA breaks parallel-copy swap cycles with a single scratch temporary, eliminating lost-copy and swap hazards. |
| **Cliff Click Sea-of-Nodes GCM** (`sea_of_nodes_gcm.rs`) | `idom`, `dom_lca`, `loop_depth` | Schedule-Early places pure nodes at highest legal dominator; Schedule-Late places them at `dom_lca` of all uses; selects minimum `loop_depth` block along the dominator chain. Pinned nodes (traps, side effects, `Phi`, terminators) never float; post-pass verifies every def dominates every use. |
| **Natural Loops / LICM / SCEV / LSR / Bounded Unrolling / TCO** (`loop_opt.rs`) | `LoopTree`, back-edges, preheaders, Wu-Larus edge weights | Hoists pure non-trapping invariants to preheaders; reduces affine induction recurrences (`{base, +, step}`) via checked strength reduction; caps unrolling by L1i byte budget; lowers self-tail-calls only when linear cleanup obligations are empty. |
| **Hammock / Natural-Loop CFG-to-AST Structurizer** (`structurizer.rs`) | `idom` + dual `ipdom` + `LoopTree` | Recovers structured `if`/`else`, `while`/`loop`, `break`/`continue` ASTs directly from GPQ-SSA for idiomatic Rust-0 emission and SPIR-V structured merge headers; falls back deterministically to a verified state-machine loop for irreducible CFGs. |

---

## 5. Kernel 4 — Interference & Dependency DAG Engine

### 5.1 Algebraic Specification

Backend lowering, register allocation, instruction selection, scheduling, and SIMD packing all reduce to two dual graph views over SSA values and machine instructions:

1. **Sparse Liveness & Interference Graph $G_{\text{int}} = (V, E_{\text{int}}, E_{\text{move}})$:**
   - Exact backward CFG liveness computes $\text{LiveIn}(b)$ and $\text{LiveOut}(b)$ via bitset fixed-point over dense `NodeId` indices.
   - Two virtual registers $u \neq v$ interfere ($(u, v) \in E_{\text{int}}$) iff $u$ is live at the definition point of $v$ (or vice versa), excluding move-related pairs $(u, v) \in E_{\text{move}}$ when their live ranges do not otherwise overlap.
2. **Instruction Dependency DAG $D_{\text{dep}} = (I, E_{\text{data}} \cup E_{\text{mem}} \cup E_{\text{ctrl}})$:**
   - Directed acyclic graph per basic block / trace encoding true data dependencies, Steensgaard-filtered memory ordering edges, and effect/trap control barriers.

### 5.2 Subsuming Linear-Scan: Why George-Appel IRC Is Strictly Dominant

Prior to Wave 14, `gift-codegen` maintained **two** register allocators:
- `crates/gift-codegen/src/regalloc.rs` (`924` LOC): Poletto-Sarkar linear-scan over 9 x86-64 GPRs.
- `crates/gift-codegen/src/ssa_graph_color.rs` (`1,430` LOC): George-Appel Iterated Register Coalescing (IRC) with Briggs/George conservative coalescing and mechanical post-pass coloring verification (`verify_irc_coloring`).

For SSA-form IR, interference graphs are **chordal** before coalescing (colorable in polynomial time with chromatic number equal to max live pressure). George-Appel IRC preserves near-linear performance on chordal SSA graphs while delivering strictly superior register utilization, zero-cost move/Phi coalescing, target-parametric register banks (`x86-64`, `AArch64`, `RV64`), and a mechanical $O(V + E)$ verifier guaranteeing zero adjacent color collisions. Maintaining a separate linear-scan allocator (`regalloc.rs`) adds `924` LOC of duplicate ABI/spill logic with strictly inferior allocation quality and zero compilation-speed advantage at Gift's IR scale. Therefore, **Wave 14 deletes `regalloc.rs` and routes all native lanes through Kernel 4 IRC**.

### 5.3 Unified Engine & Subsumed Passes

| Subsumed Pass | Graph View | Deterministic Algorithm & Soundness Guard |
| :--- | :--- | :--- |
| **Sparse Backward Liveness & Last-Use `.clone() -> move`** (`liveness_layout.rs`) | $G_{\text{live}}$ | Identifies exact last-use sites to downgrade `.clone()` to move; excludes values live across loop back-edges. |
| **Live-Across-Yield CPS Frame Minimization** (`persisted_cps_emit.rs`) | $G_{\text{live}}$ restricted to `EffPerform` / `EpochBarrier` | Minimizes serialized `GFCPS1` checkpoint state strictly to variables live across suspension points (Axiom A2). |
| **George-Appel IRC Graph Coloring** (`ssa_graph_color.rs`, replacing `regalloc.rs`) | $G_{\text{int}} = (V, E_{\text{int}}, E_{\text{move}})$ | Simplify / Coalesce (Briggs & George criteria) / Freeze / Potential-Spill / Select loop; deterministic `NodeId` tie-breaking; mechanical `verify_irc_coloring` post-check. |
| **Maximal-Munch ISel** (`isel_sched.rs`) | $D_{\text{dep}}$ (expression DAG) | Bottom-up longest-tile matching fuses x86-64 scaled-index `LEA` and AArch64 `MADD`/`MSUB` while preserving checked overflow-trap semantics (`R-01..R-03`). |
| **Critical-Path Latency List Scheduling** (`isel_sched.rs`) | $D_{\text{dep}}$ (block DAG) | Ready-queue priority by longest latency path to sink, tie-broken by `NodeId`; strictly respects memory and trap barrier edges. |
| **SLP Isomorphic Pack Discovery & Native SIMD Bridge** (`polyhedral_vec.rs`, `simd_native.rs`) | $D_{\text{dep}}$ + `i128` GCD/Banerjee dependence test | Groups isomorphic independent scalar chains into `128b`/`256b` `SlpPack`s only when `SlpCostDelta > 0`, lowering directly to AVX2 VEX and AArch64 NEON. |

---

## 6. Kernel 5 — Soundness, Differential Oracle & Anti-NIH Boundary

### 6.1 Architectural Role: Zero Circular Trust & Zero NIH Reinvention

Kernels 1–4 optimize and lower programs inside **Wall 1 (Untrusted Compiler)**. Kernel 5 enforces the **Wall 1 / Wall 2 Air-Gap**, **differential semantic equivalence**, **distributed linearizability**, and **Anti-NIH dependency quarantine**:

1. **Wall 2 `GFC3-v1` Proof-Checking Core (`gift-tcb-core` + 12 `tcb/gift-mk-*` + `tcb/gift-verdict-mux`):**
   - `gift-tcb-core` (`1,894` SLOC, zero external crates, `#![forbid(unsafe_code)]`) independently checks RUP propositional steps and exact 256-bit signed (`I256`) Farkas linear arithmetic combinations bound by FIPS 180-4 SHA-256 digests (`vc_sha256`, `target_sha256`).
   - 12 independent `#![no_std]`-disciplined micro-kernels verify Zone A source purity, L1-MemIR linearity, machine-code safety (RV64, AArch64 BTI, x86-64 CET, Wasm-Det), epoch-lens conservation, SPIR-V barrier uniformity, SVD MMIO locks, RTIC/SRP ceilings, Intel MPK gadgets, and constant-time `.text.gift_ct` invariants.
   - `tcb/gift-verdict-mux` (`176` SLOC) fails closed to `OverallVerdict::Reject` if any required receipt is missing or tampered.
   - **Proof-Tier Honesty:** Wall 2 provides **Level 2 (Exported VC / Per-Build Mechanical Verification)**; standalone Lean 4 modules (`proofs/lean4/`, 93 modules, 1,736 theorems, `0 sorry`) provide **Level 1 (Abstract Model Proof)**; 6-lane DDC (`ddc_audit.rs`) and the 3-way differential oracle provide **empirical translation-validation parity** bridging toward Level 3.
2. **Decision Procedures & Minimal Unsatisfiable Cores (`gift-verify`):**
   - **Nelson-Oppen Combiner (`smtlib.rs`):** Combines Kernel 2 EUF congruence closure with Bellman-Ford `QF_IDL` and fuel-bounded Fourier-Motzkin `LIA` over shared interface equalities. Never trusts uncertified external solver `UNSAT` verdicts without proof replay into `GFC3-v1`.
   - **MARCO MUS / QuickXplain (`marco_mus.rs`):** Enumerates minimal unsatisfiable subsets over deterministic `ConstraintId(u32)` orderings so verification failures pinpoint exact conflicting source clauses.
3. **3-Way Bit-Exact Differential Oracle & `ddmin` (`gift-runtime::diff_oracle`):**
   - Mechanically compares `exit_code` and `stdout` bit-for-bit across (a) unoptimized `UpqVm`, (b) Kernel 1–4 optimized `UpqVm`, and (c) emitted native/Wasm32/Rust-0 lanes. Any divergence is automatically shrunk by bounded deterministic `ddmin` into a 1-minimal counterexample.
4. **Wing-Gong / Porcupine Linearizability & Jepsen Chaos (`gift-runtime::linearizability_chaos`, `dst_runtime.rs`):**
   - Verifies concurrent and distributed execution histories under seeded virtual-time fault schedules (asymmetric partitions, packet drop/reorder, negative clock jumps) with reproducible `GFTREC01` replay traces.

### 6.2 4-Tier Anti-NIH `sota-wheels` Constitution (21/21 Effect-Pruned External Crates)

Radical subtraction applies equally to the **runtime ecosystem boundary**. Gift enforces a strict **4-Tier Anti-NIH Quarantine** (`crates/gift-codegen/src/sota_wheels_synth.rs`) so that:

- **Tier 0 (Wall 2 TCB)** and **Tier 1 (Zone A `#![no_std]` core / `< 16 KiB` Wasm)** MUST remain strictly **zero external dependencies** (except optional audited Tier 1 host bridges `blake3` and `subtle` when explicitly requested by `Crypto`/`Secret` effects).
- **Tier 2 (Compiler/CLI/LSP/Ops Tooling)** and **Tier 3 (Zone C `host_runtime`)** MUST NEVER hand-roll networking, TLS, SQL drivers, gRPC, JWT validation, IANA timezone calendars, or production CBOR codecs. Instead, `plan_zone_c_wheels(module)` prunes the **21/21 audited `sota-wheels` catalog** strictly from the module's statically checked **Kernel 1 effect rows**, wrapping every Tier 3 call behind `catch_unwind` and `Untrusted<T>::validate` firewalls:

| Tier | Crate Count | Audited `sota-wheels` Crates (`sota_wheels_synth.rs`) | Triggering Static Effect Rows | Quarantine Boundary |
| :--- | :---: | :--- | :--- | :--- |
| **Tier 0: Wall 2 TCB** | `0` | *(Strictly zero external crates — self-contained `gift-tcb-core` + 12 `gift-mk-*`)* | Always active | Air-gapped `bin/gift-verifier`; `#![forbid(unsafe_code)]` |
| **Tier 1: Core / Bridge** | `2` | `blake3` (`1.5`), `subtle` (`2.6`, `default-features = false`) | `Crypto`, `Hash`, `Audit`, `Secret`, `Auth` | Optional `#![no_std]`-compatible host bridge; Zone A pure core remains 0-dep |
| **Tier 2: Tooling** | `9` | `logos` (`0.14`), `rowan` (`0.15`), `salsa` (`0.18`), `lsp-server` (`0.7`), `lsp-types` (`0.97`), `miette` (`7`), `clap` (`4`), `toml` (`0.8`), `pubgrub` (`0.2`) | `CompilerFrontend`, `Lsp`, `Cli`, `Pkg`, `Config` | Isolated to CLI/LSP/package-manager surfaces; never enters emitted Zone A/B code |
| **Tier 3: Zone C Host** | `9` | `ciborium` (`0.2`), `rust_decimal` (`1.36`), `jiff` (`0.1`), `tokio` (`1`), `reqwest` (`0.12`, `rustls-tls`), `tonic` (`0.12`), `sqlx` (`0.8`, `postgres`), `rustls` (`0.23`), `jsonwebtoken` (`9`) | `Codec`/`Wire`, `Ledger`/`Decimal`, `Clock`/`Time`, `Async`/`Io`, `Http`/`Net`, `Grpc`, `Db`/`Sql`, `Tls`, `Auth`/`Jwt` | Injected ONLY into ejected Zone C `host_runtime` when declared in effect rows; wrapped in `catch_unwind` + `Untrusted<T>::validate` |
| **Dev / Test** | `1` | `proptest` (`1.5`) | `Test` | `[dev-dependencies]` only; zero production binary footprint |
| **Total** | **`21 / 21`** | **Complete audited `sota-wheels` registry** | **100% static effect-row pruned** | **Zero hand-rolled Zone C TLS/SQL/HTTP/gRPC/JWT/TZ code** |

---

## 7. Complete 95-Algorithm Projection onto the 5 Kernels + Leaf Shells

Every algorithm `#001`–`#095` in [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](./COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) maps without remainder onto either one of the **5 Irreducible Kernels** or the thin **Stateless Leaf Shells**:

| Layer / Kernel | Ledger IDs | Role & Subtraction Opportunity |
| :--- | :--- | :--- |
| **Leaf Shell A: Frontend & Wire** | `#001–#010`, `#013–#017`, `#046–#047`, `#059`, `#074` | Frozen 21-word LL(1) lexer/parser/formatter, `Decimal<S>`/`unit`, Maranget matrix, `UpqNode` SoA arena, `GFTSPAN1`/wire codecs, `GFABI1` layout. Consolidate duplicated wire framing and diagnostic tables. |
| **Kernel 1: Monotone Lattice Fixed-Point** | `#012`, `#018–#026`, `#030`, `#051–#052`, `#061` | Single `LatticeEngine<D>` unifies SCCP, closed-interval AI, `VerifiedRange`, `ReprSynth`, NLL, `PlaceTrie`, `CapMask`, and effect/recovery lattices. Deletes `opt.rs`. |
| **Kernel 2: Congruence-Closure Union-Find** | `#011`, `#027` (EUF), `#050`, `#052` (GVN), `#053`, `#058` (PH), `#065` (C3) | Single `CongruenceUnionFind<P>` unifies E-Graph, GVN, EUF, Steensgaard alias, HM unification, Pettis-Hansen, and C3 clustering. |
| **Kernel 3: Dominator-Tree Structural Spine** | `#048–#049`, `#054–#055`, `#057`, `#060` | Single cached `DomSpine` unifies `Hybrid-SemiNCA-BLT`, Cytron SSA/Out-of-SSA, Click GCM, natural loops/LICM/SCEV/LSR/unroll/TCO, call-graph SCC/IPO, and CFG-to-AST structurization. |
| **Kernel 4: Interference & Dependency DAG** | `#056`, `#058` (liveness), `#062–#064`, `#066`, `#078` | Single `LiveInterferenceDag` unifies sparse liveness, CPS live-across-yield, George-Appel IRC, Maximal-Munch ISel, critical-path scheduling, and SLP packing. Deletes `regalloc.rs`. |
| **Leaf Shell B: Target ISA & Polyglot Emitters** | `#067–#073`, `#075–#077`, `#079–#080` | Thin target encoders (x86-64/ELF64/PE64, AArch64/Mach-O64, RV64, Wasm32, SPIR-V), `.text.gift_ct` closure, deduplicated Rust-0, and TS/Py/WIT bindgen. Deletes `wasm_spirv.rs` and deduplicates `rust0_masterpiece.rs`. |
| **Kernel 5: Soundness, Oracle & Anti-NIH** | `#027–#029`, `#031–#045`, `#081–#095` | Wall 2 `GFC3-v1` + 12 micro-kernels + `VerdictMux`, Nelson-Oppen, MARCO MUS, `UpqVm` + 3-way `ddmin` oracle, Wing-Gong linearizability + DST, 6-lane DDC, MVS/SBOM/PITR, and 21/21 `sota-wheels`. |

---

## 8. Concrete Subtraction Ledger & `< 25k LOC` Consolidation Roadmap

### 8.1 Baseline Workspace Footprint (Pre-Wave 14 Ground Truth)

Measured across all 27 Star-11 workspace crates (`*/src/*.rs`):

| Crate Group | Current `src/` SLOC | Share | Target Post-Consolidation Role |
| :--- | ---: | ---: | :--- |
| `crates/gift-ir` | `32,644` | `26.8%` | Houses Kernels 1, 2, 3 + `UpqNode` SoA spine + wire codecs |
| `crates/gift-codegen` | `32,060` | `26.4%` | Houses Kernel 4 + thin ISA/Wasm/SPIR-V/Rust-0/Bindgen leaf encoders + `sota_wheels_synth` |
| `crates/gift-syntax` | `14,787` | `12.2%` | Frozen 21-word lexer/parser/formatter/lowerer leaf shell |
| `crates/gift-verify` | `8,964` | `7.4%` | Kernel 5 Tier-1 Nelson-Oppen + MARCO MUS + `GFC3-v1` emitter |
| `crates/gift-typeck` | `7,650` | `6.3%` | Kernel 1/2 instantiations for types, `Decimal<S>`, Maranget, visibility |
| `crates/gift-effect` | `5,568` | `4.6%` | Kernel 1 effect-row / recovery lattices + `Outcome4` / `BufLease` / `PersistedCps` |
| `crates/gift-mem` | `4,960` | `4.1%` | Kernel 1 `PlaceTrie` / NLL + `Perceus` + `BoundedVec`/`Map`/`Set` |
| `crates/gift-runtime` + `gift-lsp` + `gift-ops-core` | `6,459` | `5.3%` | Kernel 5 `UpqVm`, 3-way `ddmin` oracle, linearizability, LSP/MCP, MVS/DDC/SRE |
| Wall 2 TCB (`gift-tcb-core` + 12 `tcb/gift-mk-*` + `verdict-mux`) | `6,270` | `5.2%` | **Protected Air-Gapped TCB** (`gift-tcb-core` `1,894` SLOC <= `2,000` SLOC budget) |
| CLI Binaries (`giftc`, `gift-verifier`, `gift-ops`) | `2,335` | `1.9%` | Thin privilege-separated drivers |
| **Total 27-Crate Workspace (`src/`)** | **`121,597`** | **`100.0%`** | **Core Compiler Target (`gift-ir` + `gift-codegen` + `gift-syntax` + Layer 2): `< 25,000` SLOC** |

### 8.2 Wave 14 Concrete Subtraction Ledger (Immediate Deletions & Deduplications)

| # | Target File | Pre-Wave 14 SLOC | Wave 14 Action | Subsuming Kernel / Module | Est. Net SLOC Saved | Invariant Preserved |
| :---: | :--- | ---: | :--- | :--- | ---: | :--- |
| **S1** | `crates/gift-ir/src/opt.rs` | `1,396` | **DELETE** | Kernel 1 (`sccp_gvn_licm.rs`) + Kernel 2 (`egraph.rs`) | `-1,396` | Checked constant folding & algebraic identities preserved with zero phase-ordering regressions; verified by 3-way `UpqVm` oracle. |
| **S2** | `crates/gift-codegen/src/regalloc.rs` | `924` | **DELETE** | Kernel 4 (`ssa_graph_color.rs`, George-Appel IRC) | `-924` | All native targets (`x86_64`, `aarch64`, `riscv64`) allocate via verified IRC coloring (`verify_irc_coloring`), eliminating duplicate spill/ABI logic. |
| **S3** | `crates/gift-codegen/src/wasm_spirv.rs` | `610` | **DELETE** | Leaf Shell B (`wasm_emit.rs` `2,117` SLOC + `spirv_emit.rs` `2,309` SLOC) | `-610` | Dedicated Wasm32 (`< 16 KiB`) and SPIR-V 1.6 emitters already pass `gift-mk-mach-wasm` and `gift-mk-gpu-spirv`; removes legacy prototype duplication. |
| **S4** | `crates/gift-codegen/src/rust0_masterpiece.rs` | `5,106` | **DEDUPLICATE** | Kernel 1 (`repr_synth.rs` + `range_cert.rs`) + Kernel 3 (`structurizer.rs`) + shared identifier/audit helpers | `~ -2,500` | Retains 100% of 9-pass Rust-0 emission, `R01–R16` (`10,000 bps`) static quality audit, and 3-Zone acyclic checks while removing duplicated interval, structurization, and formatting boilerplate. |
| **Total Wave 14** | **4 Primary Targets** | **`8,036`** | **3 Deletes + 1 Deduplication** | **Kernels 1, 2, 3, 4 + Dedicated Leaf Emitters** | **`~ -5,430`** | **Zero capability loss; 100% Wall 2 & 3-way differential parity.** |

### 8.3 Next-Phase Consolidation Roadmap Toward `< 25k LOC` Ultra-Dense Compiler Core

Wave 14 removes the `~5.4k` SLOC of direct file-level duplication. Reaching a **`< 25,000` SLOC ultra-dense compiler core** (excluding unit tests, Wall 2 TCB micro-kernels, and CLI/ops shells) proceeds through four falsifiable, oracle-gated phases:

| Phase | Algebraic Consolidation Action | Target Modules Collapsed | Est. Reduction | Mechanical Gate |
| :--- | :--- | :--- | ---: | :--- |
| **Phase A (Wave 15): Kernel 1 Extraction** | Factor generic `LatticeEngine<D>` into `gift-ir::kernel_lattice`; rewrite SCCP, Closed-Interval LICM, `VerifiedRange`, `ReprSynth`, `PlaceTrie`/NLL, and `EffectRow` as thin `MonotoneDomain` impls. | `sccp_gvn_licm.rs`, `range_cert.rs`, `repr_synth.rs`, `nll.rs`, `alias_escape_sroa.rs`, `row_effects.rs` | `~ -14,000` SLOC | Zero diff on 3-way `UpqVm` oracle + `range_cert` soundness re-checker + all 64 Red-Team vectors. |
| **Phase B (Wave 16): Kernel 2 & 3 Extraction** | Factor `CongruenceUnionFind<P>` (`gift-ir::kernel_uf`) and cached `DomSpine` (`gift-ir::kernel_dom`); collapse duplicate UF/dominator/loop traversals across E-Graph, GVN, EUF, Steensgaard, Pettis-Hansen, C3, Cytron SSA, GCM, `loop_opt`, and `structurizer`. | `egraph.rs`, `congruence_euf_arith.rs`, `dom.rs`, `cytron_ssa.rs`, `sea_of_nodes_gcm.rs`, `loop_opt.rs`, `structurizer.rs`, `pgo_bolt_layout.rs` | `~ -18,000` SLOC | `verify_gcm_dominance_soundness` + `GFC3-v1` golden proof replay + 6-lane DDC bit-exact parity. |
| **Phase C (Wave 17): Kernel 4 & Table-Driven ISA Encoders** | Factor `LiveInterferenceDag` (`gift-codegen::kernel_dag`); unify `liveness_layout`, `ssa_graph_color`, `isel_sched`, `polyhedral_vec`, and `persisted_cps_emit`; replace verbose repetitive encoder methods in `x86_64.rs`, `aarch64.rs`, `riscv64.rs`, `wasm_emit.rs`, `spirv_emit.rs`, and `wire.rs` with compact declarative opcode/encoding tables. | `liveness_layout.rs`, `isel_sched.rs`, `x86_64.rs`, `aarch64.rs`, `riscv64.rs`, `wasm_emit.rs`, `spirv_emit.rs`, `wire.rs` | `~ -28,000` SLOC | `verify_irc_coloring` + all 4 Gate 3 binary micro-kernels (`gift-mk-mach-*`) + SPIR-V micro-kernel. |
| **Phase D (Wave 18): Table-Driven Frontend & Bindgen** | Consolidate `parser.rs`, `fmt.rs`, `lower.rs`, `polyglot_bindgen.rs`, and `arch_synth.rs` onto declarative grammar/template tables driven by `spec/machine/grammar_21word.ebnf` and `spec/machine/upq_spine_v1.json`. | `parser.rs`, `fmt.rs`, `lower.rs`, `polyglot_bindgen.rs`, `arch_synth.rs` | `~ -18,000` SLOC | `fmt` Triple-Gate + `spec/machine/check_clean_spec.py` + `R01–R16` `10,000 bps` audit. |
| **Steady-State Target** | **5 Irreducible Kernels + Table-Driven Leaf Shells** | **7 Core Compiler Crates (excluding tests & TCB)** | **`106.6k` $\to$ `< 25k` SLOC** | **Full Star-11 CI matrix + Wall 2 `VerdictMux::Accept` + 21/21 `sota-wheels` pruning.** |

---

## 9. Constitutional Non-Negotiables During Subtraction

Radical subtraction MUST NEVER weaken any constitutional guarantee in [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md):

1. **Wall 2 TCB Air-Gap Is Untouchable:** `gift-tcb-core` (`<= 2,000` SLOC), the 12 `tcb/gift-mk-*` micro-kernels, and `tcb/gift-verdict-mux` MUST NEVER depend on Kernels 1–4 or share mutable optimizer code with Wall 1.
2. **Zero External Dependencies on the Core Spine:** Kernels 1–4 and Wall 2 remain strictly zero-external-dependency, `#![forbid(unsafe_code)]`, Rust 2024 crates; external `sota-wheels` crates are strictly confined to their Tier 1–3 quarantine boundaries via `sota_wheels_synth.rs`.
3. **Zero Silent Behavioral Drift:** Every subtraction commit MUST pass the 3-way bit-exact differential oracle (`UpqVm` unopt vs. opt vs. target lane), the `R01–R16` Rust-0 auditor, and the 64-vector Red-Team suite before merging.
4. **Zero Regressions in Observability Symmetry:** Consolidating passes into Kernels 1–4 MUST preserve `GFTSPAN1` provenance and `giftc inspect` visibility for every range proof, bit-width synthesis, register spill, and effect-row wheel-pruning decision.
