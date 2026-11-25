# 94. Formal Proof of MVS-2A Ownership, Data-Race Freedom, Zone A Stack Bounds, Perceus `CowArc` Reuse Equivalence, and Guaranteed `rustc` NLL Acceptance

**Status:** Frozen v1.0 Class A Irreversible Formal Specification (Milestone 42 — Track 4)  
**Mode:** Pure Formal Mathematics & Design Specification Only (Zero Rust Implementation)  
**Scope:** Complete Formal Proofs of **Theorems M1–M5** covering Layer 3 of the Gift v1.0 Formal Verification Stack (`T11`–`T15` in Doc 83):
- **Theorem M1** (`T11`/`T12`): No Use-After-Move, No Aliasing Mutation, and Deterministic Reverse-LIFO Drop Soundness
- **Theorem M2** (`T11` DRF): Strict Data-Race Freedom Across `parallel` / `race` Structured Concurrency
- **Theorem M3** (`T13`): Zone A (`core_m0`) Zero-Heap Allocation and Static Finite Stack Bound ($\le \mathrm{StackBound}$)
- **Theorem M4** (`T14`): Perceus `CowArc` In-Place Reuse Observational Equivalence (Including Across `PersistedCps` Checkpoints)
- **Theorem M5** (`T15`): Guaranteed Polonius-Free `rustc` NLL Borrow-Checker Acceptance ($\mathcal{T}_a$–$\mathcal{T}_e$)

**Cross-References:** `00_SUPREME_AUDIT_CONSTITUTION.md` (Laws 2, 11–16), `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `60_ENGINEERING_DETAIL_MVS2A_BORROW_LOWERING_AND_RUST0_CODEGEN.md` (`P4.1`–`P4.5`, `P7`), `73_V1_LOCK_EVALUATION_ORDER_AND_SIDE_EFFECT_SEQUENCING.md`, `83_CLASS_A_COMPLETE_THEOREM_CATALOG_AND_MECHANIZATION_BLUEPRINT.md` (`T11`–`T15`), `86_CLASS_A_MEMORY_LAYOUT_ZST_NICHE_AND_ABI_CONTRACT.md`

---

## 0. Executive Summary & Formal Verification Architecture

Gift v1.0 delivers **Mutable Value Semantics with Second-Class Borrows (MVS-2A)** in `L1-MemIR`: programmers author value-oriented code with zero explicit lifetime annotations, zero garbage collection, and zero borrow-checker leakage, while the compiler lowers `L1-MemIR` to `#![forbid(unsafe_code)]` `Rust-0` that is accepted by standard Polonius-free `rustc` NLL on the first pass.

This document establishes the complete mathematical foundation of Layer 3 by proving five core theorems (**M1–M5**) over a single unified formal model:

| Theorem | Doc 83 Anchor | Formal Claim | Core Proof Method | Mechanization Target |
| :--- | :---: | :--- | :--- | :--- |
| **M1** | `T11`, `T12` | No use-after-move, no aliasing mutation (Aliasing XOR Mutability), and exact reverse-LIFO destruction | Preservation of MVS-2A Invariants **I1–I4** by structural & small-step induction over `L1-MemIR` | Iris/Rocq (`Ownership/MVS2A.v`) |
| **M2** | `T11` (DRF) | Strict Data-Race Freedom across `parallel` / `race` branches | Footprint disjointness ($\mathrm{WriteSet}_r \cap \mathrm{AccessSet}_s = \emptyset$) + closure-capture confinement | Iris/Rocq (`Ownership/DRF.v`) |
| **M3** | `T13` | Zone A executes with $0$ heap allocations, guaranteed termination, and peak stack $\le \mathrm{MaxStack}(f) \le \mathrm{StackBound}$ | Well-founded induction on acyclic $G_{\text{call}}$ + `BoundedFold` measure + static frame-size recurrence | Lean 4 (`GiftCompiler/StackBound.lean`) |
| **M4** | `T14` | Perceus `CowArc` in-place mutation ($\mathrm{rc} = 1$) & reuse tokens are observationally indistinguishable from pure value-copy semantics, including across `PersistedCps` checkpoints | Weak simulation / bisimulation relation $\mathcal{R}$ over $(\langle e, H_{\text{val}} \rangle, \langle e, H_{\text{rc}} \rangle)$ with `RCInv` | Iris/Rocq (`Ownership/Perceus.v`) |
| **M5** | `T15` | Every `L1-MemIR` program accepted by `gift-memir` lowers via $\mathcal{T}_a$–$\mathcal{T}_e$ to a `Rust-0` program accepted by Polonius-free `Mini-Rust-NLL` with zero `unsafe` blocks | Constructive region witness $\Theta$ + constraint-entailment simulation from $\Delta_\ell$ to NLL loan sets | Lean 4 (`GiftCompiler/MiniRustNLL.lean`) |

### Notation Conventions
- **Places:** $p, q \in \mathsf{Place}$; root variables $x, y, z \in \mathsf{Var}$; program points (CFG labels) $\ell, \ell' \in \mathsf{Loc}$.
- **Types & Zones:** $\tau \in \mathsf{Type}$; zone tags $Z \in \{Z_A, Z_B, Z_C\}$ with sub-zoning $Z_A <: Z_B <: Z_C$.
- **Heap Addresses:** $\alpha, \beta \in \mathsf{Addr}$; stack frames $\sigma \in \mathsf{Stack}$; stores/heaps $H \in \mathsf{Heap}$.
- **Partial Maps:** $f[k \mapsto v]$ denotes functional update; $f \setminus K$ denotes domain restriction; $\mathrm{dom}(f)$ denotes the domain of $f$.
- **Disjoint Union:** $A \uplus B$ denotes $A \cup B$ with the side condition $A \cap B = \emptyset$.

---

## 1. Formal Permission & Aliasing Model (`L1-MemIR`)

### 1.1 Syntax of Places, Projections, and `L1-MemIR`

A **place** $p \in \mathsf{Place}$ identifies a memory path rooted at a local binding $x \in \mathsf{Var}$ followed by a finite sequence of projections:

$$\begin{aligned}
p &::= x \mid p.\mathsf{f} \mid p.k \mid p\mathsf{@}C \mid p[i] \mid *p \\
\text{where } & \mathsf{f} \in \mathsf{FieldId},\;\; k \in \mathbb{N},\;\; C \in \mathsf{VariantId},\;\; i \in \mathsf{IndexExpr}
\end{aligned}$$

Let $\mathrm{root}(p) \in \mathsf{Var}$ denote the unique base variable of $p$, and let $\mathrm{proj}(p) = [\pi_1, \dots, \pi_m]$ denote its projection sequence. We write $p_1 \preceq p_2$ ($p_1$ is a **prefix** of $p_2$, i.e., $p_1$ is an ancestor of $p_2$ and $p_2$ is a descendant of $p_1$) iff $\mathrm{root}(p_1) = \mathrm{root}(p_2)$ and $\mathrm{proj}(p_1)$ is a prefix of $\mathrm{proj}(p_2)$. We write $p_1 \prec p_2$ iff $p_1 \preceq p_2 \land p_1 \neq p_2$.

#### Canonical Normalization (`normalize_place`)
Before any aliasing or permission query, every place $p$ is normalized to $\widehat{p}$ by collapsing redundant dereference-address pairs, canonicalizing field/tuple offsets, and replacing array index expressions $i$ with their SSA value identifier $\nu(i)$ in the current path-condition context $\Phi$ (a conjunction of linear integer equalities/inequalities in `QF_LIA` accumulated from dominating branch guards and `split_at_mut` witnesses).

#### Core `L1-MemIR` Grammar
An `L1-MemIR` function body is a control-flow graph $G = (V, E, \ell_{\text{entry}}, \ell_{\text{exit}})$ in Administrative Normal Form (ANF) with explicit memory and concurrency operations:

$$\begin{aligned}
\iota \in \mathsf{Instr} ::=\;& \mathsf{LetVal}(x, v) \mid \mathsf{Move}(x, p) \mid \mathsf{Copy}(x, p) \\
\mid\;& \mathsf{Borrow}(x, \omega, p) \qquad (\omega \in \{\mathsf{sh}, \mathsf{mut}\}) \\
\mid\;& \mathsf{Reborrow}(x, \omega, p) \mid \mathsf{EndBorrow}(x) \\
\mid\;& \mathsf{Assign}(p, x) \mid \mathsf{SplitMut}(x_1, x_2, p, i_1, i_2) \\
\mid\;& \mathsf{Call}(x, f, \bar{a}) \mid \mathsf{CallClosure}(x, c, \bar{a}) \\
\mid\;& \mathsf{MakeClosure}(x, \kappa, \lambda \bar{y}.\, b, \bar{c}) \qquad (\kappa \in \{\mathsf{Esc}, \mathsf{NonEsc}\}) \\
\mid\;& \mathsf{CowMakeMut}(x, p) \mid \mathsf{Dup}(x, p) \mid \mathsf{Drop}(p) \\
\mid\;& \mathsf{DropReuse}(r, p) \mid \mathsf{ReuseAlloc}(x, r, C(\bar{y})) \\
\mid\;& \mathsf{PinLease}(x, p) \mid \mathsf{UnpinLease}(x) \mid \mathsf{ConsumeLease}(x) \\
\mid\;& \mathsf{Yield}(x, v) \mid \mathsf{Checkpoint}(k) \\
\mid\;& \mathsf{Parallel}(x, [b_1, \dots, b_k]) \mid \mathsf{Race}(x, [b_1, \dots, b_k]) \\
\mid\;& \mathsf{BoundedFold}(x, n_{\max}, v_0, \lambda(acc, idx).\, b)
\end{aligned}$$

Every argument $a \in \bar{a}$ is annotated with its passing mode $\mu \in \{\mathsf{Val}, \mathsf{Shared}, \mathsf{Mut}, \mathsf{Move}\}$.

---

### 1.2 The Permission Lattice $\mathcal{P}$

At each program point $\ell$, every place $p$ carries a permission $\pi \in \mathcal{P}$:

$$\mathcal{P} \;=\; \{\; \mathsf{Owned},\;\; \mathsf{Shared}(\bar{p}),\;\; \mathsf{MutBorrow}(p_0),\;\; \mathsf{Moved} \;\}$$

where:
- $\mathsf{Owned}$: Exclusive full ownership of the place; permits reading, writing, moving, borrowing ($\mathsf{sh}$ or $\mathsf{mut}$), and dropping.
- $\mathsf{Shared}(\bar{p})$: Shared immutable access derived from the non-empty provenance set $\bar{p} \subseteq \mathsf{Place}$ of borrowed origin places; permits reading and copying (`Copy` types) or `CowArc` cloning, forbids mutation and moving.
- $\mathsf{MutBorrow}(p_0)$: Exclusive mutable borrow derived from unique origin place $p_0 \in \mathsf{Place}$; permits reading, writing, and re-borrowing, forbids moving out of $p_0$ without replacement and forbids dropping $p_0$'s allocation.
- $\mathsf{Moved}$: Inaccessible / uninitialized / consumed place; forbids all reads, writes, borrows, and drops (except overwrite-reinitialization if root is local `var`).

#### Lattice Partial Order $(\mathcal{P}, \sqsubseteq)$
We define the **capability/authority partial order** $\sqsubseteq$ on $\mathcal{P}$ (where $\pi_1 \sqsubseteq \pi_2$ means $\pi_1$ grants strictly fewer or equal operations than $\pi_2$, with top $\top = \mathsf{Owned}$ and bottom $\bot = \mathsf{Moved}$):

$$\mathsf{Moved} \;\sqsubset\; \mathsf{Shared}(\bar{p}) \;\sqsubset\; \mathsf{MutBorrow}(p_0) \;\sqsubset\; \mathsf{Owned}$$

with provenance refinement on shared borrows:
$$\mathsf{Shared}(\bar{p}_1) \sqsubseteq \mathsf{Shared}(\bar{p}_2) \iff \bar{p}_1 \supseteq \bar{p}_2$$
(a wider provenance set imposes strictly more alias constraints on the environment, hence strictly less freedom). At CFG join points $\ell = \mathrm{join}(\ell_1, \ell_2)$, permissions combine via the **greatest lower bound (meet)** $\sqcap$:

$$\pi_1 \sqcap \pi_2 = \begin{cases}
\mathsf{Owned} & \text{if } \pi_1 = \pi_2 = \mathsf{Owned} \\
\mathsf{MutBorrow}(p_0) & \text{if } \pi_1 = \pi_2 = \mathsf{MutBorrow}(p_0) \\
\mathsf{Shared}(\bar{p}_1 \cup \bar{p}_2) & \text{if } \pi_1 = \mathsf{Shared}(\bar{p}_1) \land \pi_2 = \mathsf{Shared}(\bar{p}_2) \\
\mathsf{Moved} & \text{otherwise (e.g., moved on one branch, owned on the other)}
\end{cases}$$

**Remark (Partial-Move Tree Lifting).** For composite places (structs, tuples, enums), ownership is tracked over the finite **Place Tree** $\Omega_\ell : \mathsf{Place} \rightharpoonup \mathcal{P}$ where moving a field $x.\mathsf{f}$ transitions $\Omega_\ell(x.\mathsf{f}) \mapsto \mathsf{Moved}$ and marks ancestor $x$ as $\mathsf{Partial}$ (syntactic shorthand for: $\exists \mathsf{f}_1, \mathsf{f}_2.\; \Omega_\ell(x.\mathsf{f}_1) = \mathsf{Owned} \land \Omega_\ell(x.\mathsf{f}_2) = \mathsf{Moved}$). Reading or moving $x$ as a whole requires $\forall q \succeq x.\; \Omega_\ell(q) \neq \mathsf{Moved}$; dropping a $\mathsf{Partial}$ $x$ drops only the maximal sub-places $q \succ x$ with $\Omega_\ell(q) = \mathsf{Owned}$.

---

### 1.3 Place-Disjointness Relation ($p_1 \perp_\Phi p_2$)

Given a path-condition formula $\Phi$ in `QF_LIA`, we define the symmetric **place-disjointness relation** $p_1 \perp_\Phi p_2$ inductively on canonicalized places $\widehat{p}_1, \widehat{p}_2$:

$$\begin{aligned}
\text{(D-Root)} &\quad \frac{\mathrm{root}(p_1) \neq \mathrm{root}(p_2)}{p_1 \perp_\Phi p_2} \\[6pt]
\text{(D-Field)} &\quad \frac{p_1 = q.\mathsf{f}_1 \quad p_2 = q.\mathsf{f}_2 \quad \mathsf{f}_1 \neq \mathsf{f}_2}{p_1 \perp_\Phi p_2} \\[6pt]
\text{(D-Tuple)} &\quad \frac{p_1 = q.k_1 \quad p_2 = q.k_2 \quad k_1 \neq k_2}{p_1 \perp_\Phi p_2} \\[6pt]
\text{(D-Variant)} &\quad \frac{p_1 = q\mathsf{@}C_1 \quad p_2 = q\mathsf{@}C_2 \quad C_1 \neq C_2}{p_1 \perp_\Phi p_2} \\[6pt]
\text{(D-Index)} &\quad \frac{p_1 = q[i_1] \quad p_2 = q[i_2] \quad \Phi \models_{\mathsf{QF\_LIA}} i_1 \neq i_2}{p_1 \perp_\Phi p_2} \\[6pt]
\text{(D-Ext)} &\quad \frac{q_1 \perp_\Phi q_2 \quad q_1 \preceq p_1 \quad q_2 \preceq p_2}{p_1 \perp_\Phi p_2}
\end{aligned}$$

We define **Overlap** as the negation of disjointness:
$$\mathrm{Overlap}_\Phi(p_1, p_2) \;\stackrel{\text{def}}{=}\; \neg(p_1 \perp_\Phi p_2)$$

#### Lemma 1.1 (Semantic Soundness of Place Disjointness)
For every well-typed heap/stack state $\langle H, S \rangle$ satisfying path condition $\Phi$, let $\mathrm{AddrSet}(H, S, p) \subseteq \mathsf{ByteAddr}$ denote the set of concrete memory byte addresses occupied by place $p$. Then:
$$p_1 \perp_\Phi p_2 \implies \mathrm{AddrSet}(H, S, p_1) \;\cap\; \mathrm{AddrSet}(H, S, p_2) \;=\; \emptyset$$

*Proof.* By structural induction on the derivation of $p_1 \perp_\Phi p_2$:
- **(D-Root):** Distinct local variables $x_1 \neq x_2$ occupy disjoint stack slots in $S$ (by frame layout disjointness, Doc 86 §2). If $x_1, x_2$ own distinct `Box<T>` allocations, their heap addresses are disjoint by uniqueness of owned `Box` pointers (maintained by **I1** below). Note: if $x_1, x_2$ hold shared `CowArc<T>` handles to the same heap node, dereferencing through `CowArc` is read-only unless `CowMakeMut` first guarantees $\mathrm{rc} = 1$ (Section 3), so mutable projections through `CowArc` are never aliased across distinct roots.
- **(D-Field) & (D-Tuple):** By the Gift v1.0 Memory Layout Contract (Doc 86 §3), distinct fields $\mathsf{f}_1 \neq \mathsf{f}_2$ (resp. tuple slots $k_1 \neq k_2$) of a product type have strictly non-overlapping byte intervals $[\mathrm{off}(\mathsf{f}_1), \mathrm{off}(\mathsf{f}_1) + \mathrm{size}(\mathsf{f}_1)) \cap [\mathrm{off}(\mathsf{f}_2), \mathrm{off}(\mathsf{f}_2) + \mathrm{size}(\mathsf{f}_2)) = \emptyset$ (zero-sized fields occupy $\emptyset$).
- **(D-Variant):** At any concrete state, an enum $q$ holds a single discriminant tag; two distinct variants $C_1 \neq C_2$ are mutually exclusive in reachable states, so at least one of $\mathrm{AddrSet}(H, S, q\mathsf{@}C_1)$ or $\mathrm{AddrSet}(H, S, q\mathsf{@}C_2)$ is $\emptyset$.
- **(D-Index):** Since $\langle H, S \rangle \models \Phi$ and $\Phi \models_{\mathsf{QF\_LIA}} i_1 \neq i_2$, evaluating $i_1$ and $i_2$ yields distinct integers $n_1 \neq n_2$. Contiguous array/slice elements of stride $s = \mathrm{stride}(T)$ occupy $[base + n_1 s, base + (n_1+1)s)$ and $[base + n_2 s, base + (n_2+1)s)$, which are disjoint whenever $n_1 \neq n_2$.
- **(D-Ext):** For any projection extension $q \preceq p$, $\mathrm{AddrSet}(H, S, p) \subseteq \mathrm{AddrSet}(H, S, q)$. Thus $\mathrm{AddrSet}(q_1) \cap \mathrm{AddrSet}(q_2) = \emptyset \implies \mathrm{AddrSet}(p_1) \cap \mathrm{AddrSet}(p_2) = \emptyset$. $\blacksquare$

---

### 1.4 Abstract Ownership State $\Delta_\ell$ and MVS-2A Invariants **I1–I4**

At every program point $\ell$, `gift-memir` maintains the abstract state:
$$\Delta_\ell \;=\; (\Gamma,\; \Omega_\ell,\; \Lambda_\ell,\; \mathcal{A}_\ell,\; \mathcal{D}_\ell,\; \Phi_\ell)$$
where:
1. $\Gamma : \mathsf{Var} \rightharpoonup \mathsf{Type}$ is the static type environment.
2. $\Omega_\ell : \mathsf{Place} \rightharpoonup \mathcal{P}$ maps live places to permissions in the lattice $\mathcal{P}$.
3. $\Lambda_\ell \subseteq \mathsf{Var} \times \{\mathsf{sh}, \mathsf{mut}, \mathsf{pin}\} \times \mathsf{Place}$ is the active **loan/lease set**, where $(x, \omega, p) \in \Lambda_\ell$ records that handle $x$ holds an active borrow ($\mathsf{sh}$ or $\mathsf{mut}$) or synchronous FFI pin lease ($\mathsf{pin}$, `SyncPinLease`) on place $p$.
4. $\mathcal{A}_\ell \subseteq \mathsf{Place} \times \mathsf{Place}$ is the certified disjointness cache populated by `split_at_mut` and `QF_LIA` discharges.
5. $\mathcal{D}_\ell = [x_1, x_2, \dots, x_m]$ is the ordered **LIFO drop stack** of owned bindings declared in enclosing lexical scopes.
6. $\Phi_\ell$ is the dominating `QF_LIA` path condition.

#### Definition 1.2 (Active Places and MVS-2A Invariants I1–I4)
A place $p$ is **mutably active** at $\ell$ ($\mathrm{MutActive}_\ell(p)$) iff $\exists x.\; (x, \mathsf{mut}, p) \in \Lambda_\ell$ or an instruction at $\ell$ directly mutates/moves $p$. A place $p$ is **immutably active** ($\mathrm{ReadActive}_\ell(p)$) iff $\exists x.\; (x, \mathsf{sh}, p) \in \Lambda_\ell$ or $(x, \mathsf{pin}, p) \in \Lambda_\ell$ or an instruction at $\ell$ reads $p$. Let $\mathrm{Active}_\ell(p) \iff \mathrm{MutActive}_\ell(p) \lor \mathrm{ReadActive}_\ell(p)$.

A state $\Delta_\ell$ is **well-formed** ($\vdash_{\text{wf}} \Delta_\ell$) iff all four MVS-2A invariants hold:

- **Invariant I1 (Aliasing XOR Mutability):**
  $$\forall (x_1, \omega_1, p_1), (x_2, \omega_2, p_2) \in \Lambda_\ell.\;\; \mathrm{Overlap}_{\Phi_\ell}(p_1, p_2) \land (\omega_1 = \mathsf{mut} \lor \omega_2 = \mathsf{mut}) \implies x_1 = x_2 \land p_1 = p_2$$
- **Invariant I2 (Ancestor/Descendant Freeze):**
  $$\forall (x, \omega, p) \in \Lambda_\ell,\;\forall q \in \mathsf{Place}.\;\; \mathrm{Overlap}_{\Phi_\ell}(p, q) \implies \begin{cases}
  \text{no write, move, drop, or }\mathsf{mut}\text{-borrow of } q \text{ while } (x, \omega, p) \in \Lambda_\ell & (\omega \in \{\mathsf{sh}, \mathsf{pin}\}) \\
  \text{no read, write, move, drop, or borrow of } q \text{ except via } x & (\omega = \mathsf{mut})
  \end{cases}$$
- **Invariant I3 (1-Shot Linear Lease & `!CPS` Pin Discipline):**
  1. Every linear capability/lease $k : \mathsf{OneShotLease}\langle C \rangle$ is consumed along every control-flow path from creation to function exit (including `on_err` / cancel paths) **exactly once**: $\Omega_{\ell_{\text{exit}}}(k) = \mathsf{Moved}$.
  2. At every CPS suspension point (`Yield`, `Checkpoint`, `timeout`, `race`, `await`), the active borrow and synchronous pin set is **strictly empty**:
     $$\ell \in \mathsf{YieldPoints}(G) \implies \Lambda_\ell = \emptyset$$
- **Invariant I4 (Deterministic Reverse-LIFO Drop & Explicit `EndBorrow`):**
  1. Every $(x, \omega, p) \in \Lambda_\ell$ is terminated by an explicit $\mathsf{EndBorrow}(x)$ (or $\mathsf{UnpinLease}(x)$) strictly before $\mathrm{root}(p)$ is dropped or moved.
  2. When exiting lexical scope $S$ whose bindings in $\mathcal{D}_\ell$ are $[y_1, \dots, y_r]$ (in declaration order), drops execute in exact reverse order $[y_r, \dots, y_1]$, dropping only places with $\Omega_\ell(y_j) = \mathsf{Owned}$ (or the maximal $\mathsf{Owned}$ leaves of $\mathsf{Partial}$ $y_j$) and immediately transitioning $\Omega(y_j) \mapsto \mathsf{Moved}$.

---

### 1.5 Operational Semantics & Typing Rules of `L1-MemIR`

A concrete machine configuration is $\langle H, S, \mathcal{K}, \ell \rangle$, where $H : \mathsf{Addr} \rightharpoonup \mathsf{Val}$ is the heap, $S : \mathsf{Var} \rightharpoonup \mathsf{Val} \cup \{\bot_{\text{uninit}}, \bot_{\text{moved}}\}$ is the local stack frame (with explicit poison sentinels $\bot_{\text{uninit}}, \bot_{\text{moved}}$), and $\mathcal{K}$ is the call/unwind continuation stack. Attempting to read, write, or drop a place whose concrete value is $\bot_{\text{uninit}}$ or $\bot_{\text{moved}}$, or mutating an address currently pinned or aliased by an active loan, transitions to the explicit error state $\mathsf{Stuck}_{\text{UB}}$.

Key `L1-MemIR` static checking judgments $\Delta_\ell \vdash \iota \dashv \Delta_{\ell'}$:

$$\begin{aligned}
\text{(T-Move)} &\quad \frac{\Omega_\ell(p) = \mathsf{Owned} \quad \forall (y, \omega, q) \in \Lambda_\ell.\; p \perp_{\Phi_\ell} q}{\Delta_\ell \vdash \mathsf{Move}(x, p) \dashv \Delta_\ell[\Omega(p) \mapsto \mathsf{Moved},\; \Omega(x) \mapsto \mathsf{Owned},\; \mathcal{D} \mapsto \mathcal{D} \cdot x]} \\[8pt]
\text{(T-Copy)} &\quad \frac{\Omega_\ell(p) \in \{\mathsf{Owned}, \mathsf{Shared}(\_), \mathsf{MutBorrow}(\_)\} \quad \mathsf{Copy}(\Gamma(p)) \quad \forall (y, \mathsf{mut}, q) \in \Lambda_\ell.\; (p \perp_{\Phi_\ell} q \lor \mathrm{root}(p) = y)}{\Delta_\ell \vdash \mathsf{Copy}(x, p) \dashv \Delta_\ell[\Omega(x) \mapsto \mathsf{Owned},\; \mathcal{D} \mapsto \mathcal{D} \cdot x]} \\[8pt]
\text{(T-BorrowMut)} &\quad \frac{\Omega_\ell(p) \in \{\mathsf{Owned}, \mathsf{MutBorrow}(\_)\} \quad \forall (y, \omega, q) \in \Lambda_\ell.\; (p \perp_{\Phi_\ell} q \lor (\omega = \mathsf{mut} \land \mathrm{root}(p) = y))}{\Delta_\ell \vdash \mathsf{Borrow}(x, \mathsf{mut}, p) \dashv \Delta_\ell[\Omega(x) \mapsto \mathsf{MutBorrow}(p),\; \Lambda \mapsto \Lambda \cup \{(x, \mathsf{mut}, p)\}]} \\[8pt]
\text{(T-BorrowSh)} &\quad \frac{\Omega_\ell(p) \neq \mathsf{Moved} \quad \forall (y, \mathsf{mut}, q) \in \Lambda_\ell.\; (p \perp_{\Phi_\ell} q \lor \mathrm{root}(p) = y)}{\Delta_\ell \vdash \mathsf{Borrow}(x, \mathsf{sh}, p) \dashv \Delta_\ell[\Omega(x) \mapsto \mathsf{Shared}(\{p\}),\; \Lambda \mapsto \Lambda \cup \{(x, \mathsf{sh}, p)\}]} \\[8pt]
\text{(T-Assign)} &\quad \frac{\Omega_\ell(p) \in \{\mathsf{Owned}, \mathsf{MutBorrow}(\_)\} \quad \Omega_\ell(x) = \mathsf{Owned} \quad \forall (y, \omega, q) \in \Lambda_\ell.\; (p \perp_{\Phi_\ell} q \lor (\omega = \mathsf{mut} \land \mathrm{root}(p) = y))}{\Delta_\ell \vdash \mathsf{Assign}(p, x) \dashv \Delta_\ell[\Omega(x) \mapsto \mathsf{Moved},\; \Omega(p) \mapsto \Omega_\ell(p)]} \\[8pt]
\text{(T-EndBorrow)} &\quad \frac{(x, \omega, p) \in \Lambda_\ell \quad \forall (z, \omega', q) \in \Lambda_\ell.\; \mathrm{root}(q) \neq x}{\Delta_\ell \vdash \mathsf{EndBorrow}(x) \dashv \Delta_\ell[\Lambda \mapsto \Lambda \setminus \{(x, \omega, p)\},\; \Omega(x) \mapsto \mathsf{Moved}]} \\[8pt]
\text{(T-Yield)} &\quad \frac{\Lambda_\ell = \emptyset \quad \Omega_\ell(v) = \mathsf{Owned}}{\Delta_\ell \vdash \mathsf{Yield}(x, v) \dashv \Delta_\ell[\Omega(v) \mapsto \mathsf{Moved},\; \Omega(x) \mapsto \mathsf{Owned}]}
\end{aligned}$$

*(Rule `(T-Call)` enforces `E-MVS-SELF-ALIAS`: for any two arguments $(a_i, \mu_i)$ and $(a_j, \mu_j)$ with $i \neq j$ and $\mu_i \in \{\mathsf{Mut}, \mathsf{Move}\}$, it requires $a_i \perp_{\Phi_\ell} a_j$.)*

---

### 1.6 Theorem M1 (No Use-After-Move, No Aliasing Mutation & Reverse-LIFO Drop Soundness)

#### State-Consistency Relation ($\langle H, S \rangle \models \Delta_\ell$)
A concrete state $\langle H, S \rangle$ is **consistent** with $\Delta_\ell$ iff:
1. **Liveness:** $\forall p \in \mathsf{Place}.\; \Omega_\ell(p) \neq \mathsf{Moved} \implies \mathrm{eval}(H, S, p) \notin \{\bot_{\text{uninit}}, \bot_{\text{moved}}\}$ and all pointers reachable from $p$ refer to allocated addresses in $\mathrm{dom}(H)$.
2. **Disjoint Ownership:** For any two distinct owned places $p_1, p_2$ with $p_1 \perp_{\Phi_\ell} p_2$, their owned mutable address sets are disjoint.
3. **Loan Validity:** For every $(x, \omega, p) \in \Lambda_\ell$, $S(x)$ points to $\mathrm{Addr}(H, S, p) \subseteq \mathrm{dom}(H)$ and $\Omega_\ell(p) \neq \mathsf{Moved}$.
4. **Path Validity:** $\langle H, S \rangle \models \Phi_\ell$.

#### Statement of Theorem M1
Let $P$ be any `L1-MemIR` program accepted by `gift-memir` ($\vdash_{\text{MVS-2A}} P$). Then for every reachable configuration $\langle H, S, \mathcal{K}, \ell \rangle$ along any execution trace from $\ell_{\text{entry}}$:
1. **No Use-After-Move:** No instruction ever reads, writes, borrows, or drops a place $p$ whose concrete state is $\bot_{\text{uninit}}$ or $\bot_{\text{moved}}$ ($\langle H, S, \mathcal{K}, \ell \rangle \not\longrightarrow \mathsf{Stuck}_{\text{UB}}$).
2. **No Aliasing Mutation (Aliasing XOR Mutability):** At every step, for any two simultaneously active places $p_1, p_2$ where $p_1$ is mutated or mutably borrowed:
   $$\mathrm{AddrSet}(H, S, p_1) \cap \mathrm{AddrSet}(H, S, p_2) \neq \emptyset \implies p_1 = p_2$$
3. **No Dangling Borrows or Leases:** Every dereference of a borrow or `SyncPinLease` $x$ accesses a live, initialized allocation in $\mathrm{dom}(H)$.
4. **Exact Reverse-LIFO Drop:** Every owned non-`Copy` value is dropped **at most once**, and on every normal, error (`on_err`), or cancellation unwind path it is dropped **exactly once** in strict reverse declaration order.

#### Proof of Theorem M1
We prove by induction on the step count $n \ge 0$ of the execution trace that:
**(IH)** $\vdash_{\text{wf}} \Delta_\ell$ (Invariants **I1–I4**) and $\langle H, S \rangle \models \Delta_\ell$.

- **Base Case ($n = 0$):** At $\ell_{\text{entry}}$, all function parameters are initialized in $S$ with $\Omega_{\ell_{\text{entry}}}(p_i) \in \{\mathsf{Owned}, \mathsf{Shared}(\_), \mathsf{MutBorrow}(\_)\}$ obeying caller-side `(T-Call)` disjointness (`E-MVS-SELF-ALIAS`), $\Lambda_{\ell_{\text{entry}}} = \emptyset$, and $\mathcal{D}_{\ell_{\text{entry}}}$ lists owned parameters in declaration order. Hence **I1–I4** and $\langle H, S \rangle \models \Delta_{\ell_{\text{entry}}}$ hold trivially.
- **Inductive Step ($n \to n+1$):** Assume (IH) holds at $\ell$ and $\Delta_\ell \vdash \iota \dashv \Delta_{\ell'}$. We proceed by case analysis on $\iota$:
  - **Case $\mathsf{Move}(x, p)$:** By `(T-Move)`, $\Omega_\ell(p) = \mathsf{Owned}$ and $\forall (y, \omega, q) \in \Lambda_\ell.\; p \perp_{\Phi_\ell} q$. By (IH.1), $\mathrm{eval}(H, S, p)$ is initialized and not $\bot_{\text{moved}}$, so the move cannot trigger use-after-move. By Lemma 1.1, $\mathrm{AddrSet}(p) \cap \mathrm{AddrSet}(q) = \emptyset$ for all active loans $(y, \omega, q) \in \Lambda_\ell$, so invalidating $p$ ($\mapsto \bot_{\text{moved}}$) cannot dangle any active borrow (**I2**, IH.3 preserved). Setting $\Omega_{\ell'}(p) = \mathsf{Moved}$ and $\Omega_{\ell'}(x) = \mathsf{Owned}$ transfers unique ownership from $p$ to $x$, preserving **I1** and ensuring $p$ will not be dropped later (preventing double-drop).
  - **Case $\mathsf{Borrow}(x, \mathsf{mut}, p)$:** By `(T-BorrowMut)`, $\Omega_\ell(p) \in \{\mathsf{Owned}, \mathsf{MutBorrow}(\_)\}$ (hence initialized by IH.1) and every existing loan $(y, \omega, q) \in \Lambda_\ell$ satisfies either $p \perp_{\Phi_\ell} q$ (disjoint addresses by Lemma 1.1) or $\omega = \mathsf{mut} \land \mathrm{root}(p) = y$ (a re-borrow from $y$, which freezes $y$ under **I2** until $\mathsf{EndBorrow}(x)$). Thus adding $(x, \mathsf{mut}, p)$ to $\Lambda_{\ell'}$ preserves **I1** and **I2** and creates no overlapping active mutable alias.
  - **Case $\mathsf{Assign}(p, x)$:** By `(T-Assign)`, $\Omega_\ell(p) \in \{\mathsf{Owned}, \mathsf{MutBorrow}(\_)\}$ and $\Omega_\ell(x) = \mathsf{Owned}$, so neither is moved. Every active loan $(y, \omega, q)$ is either disjoint from $p$ (Lemma 1.1 $\implies$ disjoint addresses) or is the unique mutable handle $y = \mathrm{root}(p)$ performing the write itself. Hence no aliased address is mutated (Claim 2). The old value at $p$ is dropped before overwriting, and $x$ transitions to $\mathsf{Moved}$, preserving exact-once destruction (Claim 4).
  - **Case $\mathsf{SplitMut}(x_1, x_2, p, i_1, i_2)$:** Requires $\Phi_\ell \models_{\mathsf{QF\_LIA}} i_1 \neq i_2$ (or runtime `get_disjoint_mut` guard which adds $i_1 \neq i_2$ to $\Phi_{\ell'}$). By `(D-Index)` and Lemma 1.1, $p[i_1] \perp_{\Phi_{\ell'}} p[i_2]$ guarantees disjoint concrete byte ranges, preserving **I1**.
  - **Case $\mathsf{EndBorrow}(x)$:** By `(T-EndBorrow)`, no re-borrow $z$ derived from $x$ remains in $\Lambda_\ell$. Removing $(x, \omega, p)$ and marking $\Omega_{\ell'}(x) = \mathsf{Moved}$ preserves **I1–I4** and guarantees $x$ is never dereferenced after its loan ends.
  - **Case $\mathsf{Yield}(x, v)$ / $\mathsf{Checkpoint}(k)$:** By `(T-Yield)` and **I3.2**, $\Lambda_\ell = \emptyset$. Therefore no borrow or `SyncPinLease` can cross a suspension boundary, preventing dangling pointers if the continuation frame moves or resumes on another stack.
  - **Case CFG Join $\ell' = \mathrm{join}(\ell_1, \ell_2)$:** Since $\Omega_{\ell'} = \Omega_{\ell_1} \sqcap \Omega_{\ell_2}$, any place moved on *either* incoming branch has $\Omega_{\ell'}(p) = \mathsf{Moved}$, statically forbidding any subsequent read/write/drop without re-initialization.
  - **Case Scope Exit / Unwind (`Drop`):** By **I4.1**, all loans into scope $S$'s locals have already executed $\mathsf{EndBorrow}$. By **I4.2**, locals $[y_r, \dots, y_1]$ are popped in reverse-LIFO order; each $y_j$ with $\Omega(y_j) = \mathsf{Owned}$ is dropped once and set to $\mathsf{Moved}$, and each $y_j$ with $\Omega(y_j) = \mathsf{Moved}$ is skipped (static drop-flag elision or dynamic drop-flag bit when $\Omega_{\ell_1}(y_j) \neq \Omega_{\ell_2}(y_j)$ at a join). Since $\mathcal{D}_\ell$ contains every owned allocation exactly once upon creation and transfers on `Move`, every owned value is dropped at most once and exactly once on termination/unwind.

By induction, Claims 1–4 hold for all reachable configurations. $\blacksquare$

---

### 1.7 Theorem M2 (Data-Race Freedom Across `parallel` / `race`)

#### Formal Concurrency Model & Data-Race Definition
Let $\mathsf{parallel}\{b_1 \parallel \dots \parallel b_k\}$ and $\mathsf{race}\{b_1 \parallel \dots \parallel b_k\}$ execute $k$ concurrent branches over a shared heap $H$ with interleaving small-step semantics:
$$\langle H, [C_1, \dots, C_i, \dots, C_k] \rangle \longrightarrow_{\text{conc}} \langle H', [C_1, \dots, C'_i, \dots, C_k] \rangle$$
(For `race`, the first branch to reach a terminal value emits a structured cancellation signal to all sibling branches and awaits their synchronous LIFO unwind before returning — Doc 88.)

At any concurrent configuration $\langle H, [C_1, \dots, C_k] \rangle$, let $\mathrm{ReadLocs}(C_r) \subseteq \mathsf{ByteAddr}$ and $\mathrm{WriteLocs}(C_r) \subseteq \mathsf{ByteAddr}$ denote the sets of concrete memory byte addresses that branch $C_r$ is immediately enabled to read or write in its next step.

**Definition 1.3 (Data Race).** A concurrent configuration exhibits a **data race** iff there exist distinct branches $r \neq s$ and an address $a \in \mathsf{ByteAddr}$ such that:
$$a \in \mathrm{WriteLocs}(C_r) \;\cap\; \big(\mathrm{ReadLocs}(C_s) \cup \mathrm{WriteLocs}(C_s)\big)$$

#### L1-MemIR Concurrency & Closure-Capture Typing Rules (`P4.1`)
For every $\mathsf{Parallel}(x, [b_1, \dots, b_k])$ and $\mathsf{Race}(x, [b_1, \dots, b_k])$, `gift-memir` enforces two static rules:
1. **Closure-Capture Confinement (`E-MVS-ESCAPING-VAR-CAPTURE`):** Every branch $b_r$ is lowered as an **escaping** closure ($\kappa = \mathsf{Esc}$). Escaping closures are forbidden from capturing any $\mathsf{MutBorrow}(p)$ or `SyncPinLease` (`!Send`). They may capture a variable $y$ from the enclosing scope *only* by:
   - **MVS-2A Move** ($\Omega(y) = \mathsf{Owned} \to \mathsf{Moved}$ into branch $r$), or
   - **Copy** ($\mathsf{Copy}(\Gamma(y))$), or
   - **Immutable `CowArc` Share** ($\mathsf{Dup}$ incrementing atomic $\mathrm{rc} \ge 2$, exposing only shared immutable reads until an independent copy-on-write clone is made).
2. **Branch Access-Summary Matrix (`E-MVS-PARALLEL-VAR-RACE`):** Let $(R_r, W_r, M_r)$ denote the statically computed sets of places read, mutated, and moved by branch $b_r$ ($1 \le r \le k$). `gift-memir` checks for every pair $1 \le r < s \le k$:
   $$\forall p_1 \in (W_r \cup M_r),\;\forall p_2 \in (R_s \cup W_s \cup M_s).\quad p_1 \perp_{\Phi_\ell} p_2$$
   and symmetrically for $(W_s \cup M_s)$ vs $(R_r \cup W_r \cup M_r)$. Non-escaping `var` closures ($\kappa = \mathsf{NonEsc}$) are statically typed with the non-`Send` marker and rejected if passed across `parallel`/`race` spawn boundaries.

#### Statement of Theorem M2 (Data-Race Freedom)
Every well-checked `L1-MemIR` program ($\vdash_{\text{MVS-2A}} P$) is **strictly data-race free**: no reachable concurrent configuration of any `parallel` or `race` block exhibits a data race.

#### Proof of Theorem M2
Consider any reachable concurrent configuration $\langle H, [C_1, \dots, C_k] \rangle$ inside a `parallel` or `race` block spawned at program point $\ell$. We partition the concrete byte addresses accessible to each branch $C_r$ into three disjoint categories:
1. **Branch-Private Stack & Freshly Allocated Heap Addresses** ($\mathrm{Priv}_r$): Local stack frames $S_r$ and fresh `Box`/`Vec`/`CowArc` allocations created inside $b_r$. Because allocator addresses are globally fresh and stack frames are per-task, $\mathrm{Priv}_r \cap \mathrm{Priv}_s = \emptyset$ for all $r \neq s$.
2. **Moved-In Owned Places** ($\mathrm{Own}_r$): Places $p \in M_r$ moved from the parent scope into $b_r$. By the Cross-Branch Race Matrix (`E-MVS-PARALLEL-VAR-RACE`), for any $r \neq s$, $p_1 \in M_r$ and $p_2 \in (R_s \cup W_s \cup M_s)$ satisfy $p_1 \perp_{\Phi_\ell} p_2$. By Lemma 1.1, $\mathrm{AddrSet}(p_1) \cap \mathrm{AddrSet}(p_2) = \emptyset$. Thus $\mathrm{Own}_r$ is completely disjoint from all addresses accessible to any sibling $s \neq r$.
3. **Shared Immutable `CowArc` Nodes** ($\mathrm{Sh}_r$): Heap nodes $\alpha$ captured via `Dup` into two or more branches. Note that for any node $\alpha \in \mathrm{Sh}_r \cap \mathrm{Sh}_s$ ($r \neq s$), each branch holds at least one live handle to $\alpha$, so its atomic reference count satisfies $\mathrm{rc}(\alpha) \ge 2$ (by `RCInv`, formalized in Section 3.2).
   - Can branch $C_r$ write to the payload of $\alpha$ while $\alpha \in \mathrm{Sh}_s$? No: `L1-MemIR` permits payload mutation of a `CowArc` **only** via `CowMakeMut`, which executes an atomic acquire/release check on $\mathrm{rc}(\alpha)$. Since $\mathrm{rc}(\alpha) \ge 2$, `CowMakeMut` **must** allocate a fresh private copy $\alpha' \in \mathrm{Priv}_r$ (with $\alpha' \notin \mathrm{Sh}_s$), decrement $\mathrm{rc}(\alpha)$ atomically, and mutate $\alpha'$. The shared payload at $\alpha$ is strictly read-only while $\mathrm{rc}(\alpha) \ge 2$.
   - The reference-count header word itself is accessed solely via atomic read-modify-write operations (`fetch_add`/`fetch_sub` with `Release`/`Acquire` fence on drop-to-zero), which by the C11/Rust memory model are synchronized atomic operations, not data races.
4. **Non-Escaping `var` Borrows:** By Closure-Capture Confinement, no $\mathsf{MutBorrow}(p)$ from the parent scope can enter any $b_r$.

Combining (1)–(4):
$$\mathrm{WriteLocs}(C_r) \subseteq \mathrm{Priv}_r \cup \mathrm{Own}_r$$
and for all $s \neq r$:
$$(\mathrm{Priv}_r \cup \mathrm{Own}_r) \;\cap\; (\mathrm{Priv}_s \cup \mathrm{Own}_s \cup \mathrm{Sh}_s) \;=\; \emptyset$$
Therefore $\mathrm{WriteLocs}(C_r) \cap (\mathrm{ReadLocs}(C_s) \cup \mathrm{WriteLocs}(C_s)) = \emptyset$ for every pair $r \neq s$. No data race is reachable. $\blacksquare$

---

## 2. Zone A Zero-Heap & Finite Stack Bound Proof (Theorem M3)

Zone A (`core_m0`) is Gift v1.0's deterministic, `#![no_std]`, zero-`alloc` verification kernel. Every Zone A state machine compiles against the double-buffered host-heap `step()` ABI:
$$\mathsf{step} : (\& \mathsf{State},\; \& \mathsf{Event},\; \mathsf{OneShotLease}\langle\mathsf{StepCap}\rangle,\; \&\mathsf{mut}\;\mathsf{StepScratch}\langle\mathsf{State}, N_{\text{out}}\rangle) \to \mathsf{StepDecision}$$
where `State` and `StepScratch` reside in pre-allocated host memory and `StepDecision` is a fixed-size ($\le 64\text{ B}$) stack-returned enum.

### 2.1 Static Structural Preconditions of Zone A

A function $f$ is accepted into Zone A (`core_m0`) iff `gift-check` and `gift-memir` verify all five static invariants:

1. **Colorless Monomorphized `@no_alloc` Closure (No `HeapAlloc` Ops):**
   Let $G_{\text{call}}(f) = (V_f, E_f)$ be the monomorphized static call graph rooted at $f$ (all generic type parameters instantiated to concrete monomorphic types; dynamic dispatch `dyn Trait` and unannotated function pointers are forbidden in Zone A). Every instruction $\iota$ in every $g \in V_f$ satisfies:
   $$\iota \notin \{\mathsf{HeapAlloc},\; \mathsf{BoxNew},\; \mathsf{VecGrow},\; \mathsf{CowMakeMut},\; \mathsf{PerceusMallocFallback}\}$$
   In particular, Zone A lowers `List`/`Map`/`Set`/`Text` to inline fixed-capacity types `BoundedVec<T, N>`, `BoundedMap<K, V, N>`, `BoundedSet<T, N>`, `BoundedStr<N>`, and `BoundedArena<T, N>` (requiring explicit `@cap(N)` on all `State`/`Event`/`Outbox` fields; omitting `@cap(N)` emits `E-ZON-UNBOUNDED-CAP`).
2. **Acyclic Call Graph ($G_{\text{call}}(f)$ is a DAG):**
   `gift-check` runs Tarjan's SCC algorithm over $G_{\text{call}}(f)$ and rejects any strongly connected component with $|C| > 1$ or a self-loop $(g, g) \in E_f$ (`E-DESIGN-CYCLE` / `E-ZON-RECURSION`). Consequently, there exists a topological rank $\mathrm{rank} : V_f \to \mathbb{N}$ such that $(g, h) \in E_f \implies \mathrm{rank}(g) > \mathrm{rank}(h)$.
3. **Acyclic Inline Type-Layout Graph ($G_{\text{layout}}$ is a DAG):**
   In Zone A, container types `BoundedVec<T, N>`, `BoundedMap<K, V, N>`, `BoundedSet<T, N>`, and `BoundedArena<T, N>` store elements **inline** (no heap indirection), so they induce direct containment edges $C \to T$ in $G_{\text{layout}}$. Rejecting cycles in $G_{\text{layout}}$ (`E-RECURSIVE-TYPE-REQUIRES-ALLOC`) guarantees every Zone A type $\tau$ has a finite, statically known byte size $\mathrm{sizeof}(\tau) < \infty$ and alignment $\mathrm{alignof}(\tau)$ (Doc 86 §2).
4. **Total Bounded Iteration (`BoundedFold`):**
   Unbounded `while`/`loop` constructs are banned in Zone A. Every loop lowers to $\mathsf{BoundedFold}(x, n_{\max}, v_0, \lambda(acc, idx).\, b)$ where $n_{\max} \in \mathbb{N}$ is a compile-time constant capacity bound (derived from `@cap(N)` or an explicit integer literal). The fold body $b$ is lowered as an inline basic-block loop reusing a single stack frame (zero recursive stack growth per iteration).
5. **Large-Value By-Reference Lowering & Sparse In-Place `clone_from`:**
   For any internal Zone A helper parameter with $\mathrm{sizeof}(\tau) > \mathsf{LARGE\_VAL\_THRESHOLD}$ ($128\text{ B}$), `gift-memir` lowers passing to `&T` / `&mut T`, and `Bounded*` updates use sparse in-place `clone_from(&mut dst, &src)` directly into `out.next_state` without materializing stack temporaries of size $\mathrm{sizeof}(\mathsf{State})$.

### 2.2 Static Frame-Size & Stack-Bound Recurrence

For a target ABI $\mathcal{T}$ (word size $W$, call-frame overhead $O_{\text{abi}}$ covering saved return address, frame pointer, callee-saved registers, and maximum stack alignment padding $A_{\text{max}} \le 16\text{ B}$), define the static frame size of a monomorphized Zone A function $g \in V_f$ as:

$$\mathrm{FrameSize}_{\mathcal{T}}(g) \;=\; \mathrm{align}_{A_{\max}}\!\left( O_{\text{abi}} \;+\; \sum_{x \in \mathrm{Locals}(g) \cup \mathrm{Temps}(g)} \mathrm{aligned\_size}_{\mathcal{T}}(\Gamma(x)) \;+\; \mathrm{MaxArgArea}_{\mathcal{T}}(g) \right)$$

Note that `BoundedFold` allocates its accumulator $acc$ and index $idx$ *once* in $\mathrm{Locals}(g)$, contributing $O(1)$ stack space independent of $n_{\max}$, and `BoundedArena<T, N>` allocates its backing storage `[Option<T>; N]` either inside host-heap `State`/`StepScratch` or as a single fixed-size local slot of $\mathrm{sizeof}(\mathsf{BoundedArena}\langle T, N\rangle) = N \cdot \mathrm{stride}(\mathsf{Option}\langle T\rangle) + O(1)$ bytes already included in $\mathrm{Locals}(g)$.

Since $G_{\text{call}}(f)$ is a finite DAG, we define the **static worst-case stack recurrence** $\mathrm{MaxStack}_{\mathcal{T}} : V_f \to \mathbb{N}$ by well-founded recursion on $\mathrm{rank}(g)$:

$$\mathrm{MaxStack}_{\mathcal{T}}(g) \;=\; \mathrm{FrameSize}_{\mathcal{T}}(g) \;+\; \begin{cases}
0 & \text{if } \mathrm{callees}(g) = \emptyset \\
\max\limits_{h \in \mathrm{callees}(g)} \mathrm{MaxStack}_{\mathcal{T}}(h) & \text{if } \mathrm{callees}(g) \neq \emptyset
\end{cases}$$

Equivalently, letting $\Pi(f)$ be the finite set of all directed paths $\rho = (g_0, g_1, \dots, g_d)$ in $G_{\text{call}}(f)$ starting at $g_0 = f$:

$$\mathrm{MaxStack}_{\mathcal{T}}(f) \;=\; \max_{\rho \in \Pi(f)} \sum_{g \in \rho} \mathrm{FrameSize}_{\mathcal{T}}(g)$$

The compiler checks the static budget gate:
$$\mathrm{MaxStack}_{\mathcal{T}}(f) \;\le\; \mathrm{StackBound}$$
(e.g., $\mathrm{StackBound} = 16\,384\text{ B}$ for embedded Cortex-M/RISC-V profiles, or configured `[limits.zone_a.stack_bound]`), emitting `E-MEM-STACK-BOUND-EXCEEDED` with the exact witness call chain $\rho^*$ if violated.

---

### 2.3 Theorem M3 (Zone A Zero-Heap, Termination & Static Finite Stack Bound)

#### Statement of Theorem M3
Let $f$ be any monomorphized Zone A (`core_m0`) entry point accepted by `gift-check` and `gift-memir` under target ABI $\mathcal{T}$ with static gate $\mathrm{MaxStack}_{\mathcal{T}}(f) \le \mathrm{StackBound}$. Then for every valid input $(s, e, \ell_0, \text{out})$ and every execution trace $\pi$ of $f$:
1. **Strict Zero Heap Allocation:**
   $$\mathrm{HeapAllocCount}(\pi) \;=\; 0$$
2. **Guaranteed Finite Termination:**
   $|\pi| < \infty$ (every Zone A execution terminates in a bounded number of steps).
3. **Static Finite Stack Bound:**
   At every step $t \in [0, |\pi|]$, letting $\mathrm{StackBytes}(\pi_t)$ be the total live call-stack byte depth at step $t$:
   $$\mathrm{PeakStackBytes}(\pi) \;=\; \max_{0 \le t \le |\pi|} \mathrm{StackBytes}(\pi_t) \;\le\; \sum_{g \in \rho^*} \mathrm{FrameSize}_{\mathcal{T}}(g) \;=\; \mathrm{MaxStack}_{\mathcal{T}}(f) \;\le\; \mathrm{StackBound}$$

#### Proof of Theorem M3

**Part 1 (Zero Heap Allocation).**
In the operational semantics of `L1-MemIR`, the heap allocation counter $\mathrm{HeapAllocCount}$ is incremented *only* by instructions in $\mathcal{H} = \{\mathsf{HeapAlloc}, \mathsf{BoxNew}, \mathsf{VecGrow}, \mathsf{CowMakeMut}(\text{when } \mathrm{rc}>1), \mathsf{PerceusMallocFallback}\}$. By Precondition 1 (Colorless `@no_alloc` closure), no function $g \in V_f$ reachable in $G_{\text{call}}(f)$ contains any instruction in $\mathcal{H}$, and no indirect/dynamic call can leave $V_f$ (since `dyn Trait` and unannotated fn pointers are disallowed in Zone A). Furthermore, `BoundedVec`/`BoundedMap`/`BoundedSet`/`BoundedStr`/`BoundedArena<T, N>` operations return `Result<_, CapacityError>` upon saturation rather than allocating, and `clone_from` mutates `out.next_state` in place. By trivial induction on trace length $t$, $\mathrm{HeapAllocCount}(\pi_t) = 0$ for all $t$.

**Part 2 (Finite Termination).**
Define the lexicographic well-founded measure $\mu(g, \bar{c}) \in \mathbb{N} \times \mathbb{N}^*$ ordered by $(\mathrm{rank}(g), \text{remaining } \mathsf{BoundedFold}\text{ iterations}, \text{remaining CFG DAG instructions})$.
- Every intra-procedural step inside a `BoundedFold` either advances forward in the acyclic loop-body CFG or strictly decrements the remaining iteration counter $n \in [0, n_{\max}]$.
- Every function call $(g, h) \in E_f$ strictly decreases $\mathrm{rank}(h) < \mathrm{rank}(g)$ (Precondition 2).
Since $\mathbb{N}$ is well-founded and the maximum loop nesting depth is finite, no infinite descending chain exists; hence $|\pi| < \infty$.

**Part 3 (Finite Stack Bound).**
We prove by well-founded induction on $\mathrm{rank}(g)$ that for every $g \in V_f$ and every execution $\pi_g$ of $g$ (starting from stack depth $0$ relative to $g$'s entry),
$$\mathrm{PeakStackBytes}(\pi_g) \;\le\; \mathrm{MaxStack}_{\mathcal{T}}(g)$$

- **Base Case ($\mathrm{callees}(g) = \emptyset$, leaf function):**
  $g$ makes no function calls. By Precondition 3, every local and temporary in $\mathrm{Locals}(g) \cup \mathrm{Temps}(g)$ (including any local `BoundedArena<T, N>`) has a finite static size $\mathrm{aligned\_size}_{\mathcal{T}}(\Gamma(x))$. By Precondition 4, every `BoundedFold` executes in-place within $g$'s fixed frame without pushing stack frames or dynamic `alloca`. Therefore, throughout $\pi_g$,
  $$\mathrm{StackBytes}(\pi_{g,t}) \;\le\; \mathrm{FrameSize}_{\mathcal{T}}(g) \;=\; \mathrm{MaxStack}_{\mathcal{T}}(g)$$
- **Inductive Step ($\mathrm{callees}(g) \neq \emptyset$):**
  Assume for all $h \in \mathrm{callees}(g)$ (which satisfy $\mathrm{rank}(h) < \mathrm{rank}(g)$) that $\mathrm{PeakStackBytes}(\pi_h) \le \mathrm{MaxStack}_{\mathcal{T}}(h)$.
  During any execution $\pi_g$ of $g$:
  1. When control is directly inside $g$'s own instructions (including inside any `BoundedFold`), only $g$'s frame is active: $\mathrm{StackBytes} \le \mathrm{FrameSize}_{\mathcal{T}}(g) \le \mathrm{MaxStack}_{\mathcal{T}}(g)$.
  2. When $g$ invokes a callee $h \in \mathrm{callees}(g)$, $g$'s frame of size $\le \mathrm{FrameSize}_{\mathcal{T}}(g)$ remains on the stack while $h$ executes. Because calls are sequential (Zone A forbids `parallel`/`race` and async `Yield`), at most one callee $h$ is active at any instant. By the inductive hypothesis, $h$'s execution consumes at most $\mathrm{MaxStack}_{\mathcal{T}}(h)$ additional stack bytes. Hence at every step $t$ inside the call to $h$:
     $$\mathrm{StackBytes}(\pi_{g,t}) \;\le\; \mathrm{FrameSize}_{\mathcal{T}}(g) + \mathrm{PeakStackBytes}(\pi_h) \;\le\; \mathrm{FrameSize}_{\mathcal{T}}(g) + \mathrm{MaxStack}_{\mathcal{T}}(h) \;\le\; \mathrm{FrameSize}_{\mathcal{T}}(g) + \max_{h' \in \mathrm{callees}(g)} \mathrm{MaxStack}_{\mathcal{T}}(h') \;=\; \mathrm{MaxStack}_{\mathcal{T}}(g)$$
  3. Upon $h$'s return, $h$'s frame is popped (LIFO), restoring stack depth to $\mathrm{FrameSize}_{\mathcal{T}}(g)$ before any subsequent call or next `BoundedFold` iteration.

Instantiating at $g = f$ and combining with the static compiler gate $\mathrm{MaxStack}_{\mathcal{T}}(f) \le \mathrm{StackBound}$ yields:
$$\mathrm{PeakStackBytes}(\pi) \;\le\; \mathrm{MaxStack}_{\mathcal{T}}(f) \;=\; \max_{\rho \in \Pi(f)} \sum_{g \in \rho} \mathrm{FrameSize}_{\mathcal{T}}(g) \;\le\; \mathrm{StackBound} \qquad \blacksquare$$

---

## 3. Perceus `CowArc` In-Place Reuse Observational Equivalence (Theorem M4)

In Zone B/C (and outside `@no_alloc`), Gift's MVS-2A lowering (`P4.3`–`P4.4`) compiles logically immutable/value-copied heap structures (`CowArc<T>`, `Box<T>` trees, paged `Arena<T>` chunks) using **Perceus-style reference counting with in-place mutation (`CowMakeMut` when $\mathrm{rc} = 1$) and exact-layout reuse tokens (`DropReuse` / `ReuseAlloc`)**. We prove that this optimization is **100% observationally indistinguishable** from pure Mutable Value Semantics (deep logical copy on every update), **including across `PersistedCps` checkpoints**.

### 3.1 Dual Operational Semantics: Pure Value ($\longrightarrow_{\text{val}}$) vs. Reference-Counted (`CowArc`/Perceus, $\longrightarrow_{\text{rc}}$)

#### Values, Heaps, and Checkpoints
Let $\mathsf{Prim}$ be primitive scalar values (`Int`, `Bool`, `Decimal<S>`, etc.).
- **Pure Value Domain ($\mathsf{Val}_{\text{val}}$):** Inductive algebraic trees with **no sharing and no heap pointers**:
  $$V \in \mathsf{Val}_{\text{val}} ::= c \in \mathsf{Prim} \mid C(V_1, \dots, V_m) \mid \mathsf{Clos}(b, \overline{x \mapsto V}) \mid \mathsf{Ckpt}_{\text{val}}(k, F_{\text{val}})$$
  A pure value configuration is $\langle e, \sigma_{\text{val}}, \mathcal{C}_{\text{val}} \rangle$ where $\sigma_{\text{val}} : \mathsf{Var} \rightharpoonup \mathsf{Val}_{\text{val}}$ is the local environment and $\mathcal{C}_{\text{val}} : \mathsf{CkptId} \rightharpoonup \mathsf{Frame}_{\text{val}}$ is the persisted checkpoint store. (We write $H_{\text{val}} = (\sigma_{\text{val}}, \mathcal{C}_{\text{val}})$.)
- **Reference-Counted Heap Domain ($\mathsf{Val}_{\text{rc}}, H_{\text{rc}}$):**
  $$\begin{aligned}
  v \in \mathsf{Val}_{\text{rc}} &::= c \in \mathsf{Prim} \mid \alpha \in \mathsf{Addr} \mid \mathsf{ReuseTok}(\alpha) \mid \mathsf{NullTok} \\
  \text{Heap } H_{\text{rc}} &: \mathsf{Addr} \rightharpoonup (\mathbb{N}^+ \times \mathsf{HeapObj}) \\
  \mathsf{HeapObj} &::= C(v_1, \dots, v_m) \mid \mathsf{Clos}(b, \overline{x \mapsto v})
  \end{aligned}$$
  Each allocated heap cell $\alpha \in \mathrm{dom}(H_{\text{rc}})$ stores a pair $(n, o)$ where $n = \mathrm{rc}(\alpha) \ge 1$ is its reference count and $o$ is its payload. A configuration is $\langle e, \sigma_{\text{rc}}, H_{\text{rc}}, \mathcal{C}_{\text{rc}} \rangle$, where $\mathcal{C}_{\text{rc}} : \mathsf{CkptId} \rightharpoonup \mathsf{Frame}_{\text{rc}}$ models live `PersistedCps` checkpoints (each checkpoint either holds serialized pure value bytes $\mathsf{Ser}(V)$ or an in-memory root map $\mathsf{MemRoot}(\overline{y \mapsto v})$ pinned by the runtime).

#### Key Reduction Rules of $\longrightarrow_{\text{val}}$ (Pure Value Semantics)
- **Field Update:** $\langle \mathsf{Update}(x, j, y), (\sigma_{\text{val}}, \mathcal{C}_{\text{val}}) \rangle \longrightarrow_{\text{val}} \langle \mathsf{skip}, (\sigma_{\text{val}}[x \mapsto C(V_1, \dots, \sigma_{\text{val}}(y), \dots, V_m)], \mathcal{C}_{\text{val}}) \rangle$ whenever $\sigma_{\text{val}}(x) = C(V_1, \dots, V_m)$.
- **Copy/Share (`Dup`):** $\langle \mathsf{Dup}(z, x), (\sigma_{\text{val}}, \mathcal{C}_{\text{val}}) \rangle \longrightarrow_{\text{val}} \langle \mathsf{skip}, (\sigma_{\text{val}}[z \mapsto \sigma_{\text{val}}(x)], \mathcal{C}_{\text{val}}) \rangle$ (logical deep copy).
- **Checkpoint (`PersistedCps`):** $\langle \mathsf{Checkpoint}(k), (\sigma_{\text{val}}, \mathcal{C}_{\text{val}}) \rangle \longrightarrow_{\text{val}} \langle \mathsf{skip}, (\sigma_{\text{val}}, \mathcal{C}_{\text{val}}[k \mapsto \mathrm{live\_frame}(\sigma_{\text{val}})]) \rangle$.
- **Resume / Crash-Restore from Checkpoint $k$:** Restores $\sigma_{\text{val}} := \mathcal{C}_{\text{val}}(k)$.

#### Key Reduction Rules of $\longrightarrow_{\text{rc}}$ (Perceus `CowArc` Semantics)
1. **$\mathsf{Dup}(z, x)$ (Share):**
   If $\sigma_{\text{rc}}(x) = \alpha$ and $H_{\text{rc}}(\alpha) = (n, o)$, then:
   $$H'_{\text{rc}} = H_{\text{rc}}[\alpha \mapsto (n + 1, o)], \qquad \sigma'_{\text{rc}} = \sigma_{\text{rc}}[z \mapsto \alpha]$$
2. **$\mathsf{Drop}(x)$ (Decrement / Free):**
   If $\sigma_{\text{rc}}(x) = \alpha$ and $H_{\text{rc}}(\alpha) = (n, C(v_1, \dots, v_m))$:
   - If $n > 1$: $H'_{\text{rc}} = H_{\text{rc}}[\alpha \mapsto (n - 1, C(v_1, \dots, v_m))]$, $\sigma'_{\text{rc}} = \sigma_{\text{rc}} \setminus \{x\}$.
   - If $n = 1$: deallocate $\alpha$ ($H'_{\text{rc}} = \mathrm{drop\_children}(H_{\text{rc}} \setminus \{\alpha\}, [v_1, \dots, v_m])$), recursively decrementing children's reference counts.
3. **$\mathsf{CowMakeMut}(x, j, y)$ (In-Place Mutation vs. Clone-on-Write):**
   Let $\sigma_{\text{rc}}(x) = \alpha$, $H_{\text{rc}}(\alpha) = (n, C(v_1, \dots, v_m))$, and $v_{\text{new}} = \sigma_{\text{rc}}(y)$ (moved into slot $j$):
   - **Fast Path ($n = 1$, In-Place Mutation):**
     Drop old child $v_j$ (decrementing its rc if it is an address), and overwrite $\alpha$ **in place**:
     $$H'_{\text{rc}} = \mathrm{dec}(H_{\text{rc}}, v_j)[\alpha \mapsto (1,\; C(v_1, \dots, v_{\text{new}}, \dots, v_m))]$$
     $\sigma'_{\text{rc}} = \sigma_{\text{rc}} \setminus \{y\}$ (so $x$ still points to $\alpha$!).
   - **Slow Path ($n > 1$, Clone-on-Write):**
     Allocate fresh $\alpha' \notin \mathrm{dom}(H_{\text{rc}})$, increment $\mathrm{rc}$ of all retained sibling children $v_i$ ($i \neq j$), decrement $\mathrm{rc}(\alpha)$ to $n - 1$, and rebind $x \mapsto \alpha'$:
     $$H'_{\text{rc}} = \mathrm{inc\_all}(H_{\text{rc}}[\alpha \mapsto (n-1, C(\bar{v}))], \{v_i\}_{i \neq j})[\alpha' \mapsto (1,\; C(v_1, \dots, v_{\text{new}}, \dots, v_m))]$$
     $\sigma'_{\text{rc}} = (\sigma_{\text{rc}} \setminus \{y\})[x \mapsto \alpha']$.
4. **Perceus Exact-Layout Reuse (`DropReuse` + `ReuseAlloc`, Pass `P4.4`):**
   - $\mathsf{DropReuse}(r, x)$ with $\sigma_{\text{rc}}(x) = \alpha$, $H_{\text{rc}}(\alpha) = (n, C(v_1, \dots, v_m))$:
     - If $n = 1$: decrement children $v_1, \dots, v_m$, remove $\alpha$ from active heap into the **exclusive reuse token** $r \mapsto \mathsf{ReuseTok}(\alpha)$ (noting $\alpha \notin \mathrm{dom}(H'_{\text{rc}})$ and no other pointer references $\alpha$).
     - If $n > 1$: $H'_{\text{rc}} = H_{\text{rc}}[\alpha \mapsto (n - 1, C(\bar{v}))]$, bind $r \mapsto \mathsf{NullTok}$.
   - $\mathsf{ReuseAlloc}(z, r, C'(w_1, \dots, w_k))$ (where $\mathrm{layout}(C') = \mathrm{layout}(C)$):
     - If $\sigma_{\text{rc}}(r) = \mathsf{ReuseTok}(\alpha)$: install $H'_{\text{rc}} = H_{\text{rc}}[\alpha \mapsto (1, C'(w_1, \dots, w_k))]$, bind $z \mapsto \alpha$, consume $r$.
     - If $\sigma_{\text{rc}}(r) = \mathsf{NullTok}$: allocate fresh $\alpha' \notin \mathrm{dom}(H_{\text{rc}})$, install $H'_{\text{rc}} = H_{\text{rc}}[\alpha' \mapsto (1, C'(w_1, \dots, w_k))]$, bind $z \mapsto \alpha'$, consume $r$.
5. **`PersistedCps` Checkpoint & Crash-Resume:**
   - **Mode A (Serialized Durable Checkpoint — `GSP2` / CBOR):**
     $\mathsf{Checkpoint}(k)$ computes the deep value snapshot $\mathcal{C}'_{\text{rc}} = \mathcal{C}_{\text{rc}}[k \mapsto \mathsf{Ser}(\mathrm{unroll}(H_{\text{rc}}, \mathrm{live\_frame}(\sigma_{\text{rc}})))]$ (reading $H_{\text{rc}}$ immutably without altering any reference counts). On $\mathsf{Resume}(k)$, deserialization allocates fresh heap nodes with $\mathrm{rc} = 1$ whose unrolling equals the stored value.
   - **Mode B (In-Memory Pinned Checkpoint / Snapshot Handle):**
     $\mathsf{Checkpoint}(k)$ retains live pointers $\mathrm{live\_frame}(\sigma_{\text{rc}})$ in $\mathcal{C}'_{\text{rc}}(k) = \mathsf{MemRoot}(\dots)$ and executes $\mathsf{inc\_all}$ on every captured address $\alpha$, incrementing $\mathrm{rc}(\alpha)$ by $+1$ for each captured root reference! On $\mathsf{Resume}(k)$, the live frame is restored by `Dup`-ing the pinned roots from $\mathcal{C}_{\text{rc}}(k)$ (leaving $\mathcal{C}_{\text{rc}}(k)$ intact for potential repeated crash-replays until checkpoint $k$ is explicitly pruned/dropped).

---

### 3.2 Unrolling Function, Reference-Count Invariant (`RCInv`), and Simulation Relation $\mathcal{R}$

Because `L1-MemIR` heap objects (`CowArc`, `Box`) form an **acyclic DAG** (cyclic graphs use explicit generational `Arena<T>`/`Key<T>`, whose paged chunks themselves form a depth-2 acyclic tree `Arena -> CowArc<Chunk<T, 64>>`), the **value unrolling function** $\mathrm{unroll}_{H_{\text{rc}}} : \mathsf{Val}_{\text{rc}} \to \mathsf{Val}_{\text{val}}$ is well-defined and total by induction on heap DAG depth:

$$\begin{aligned}
\mathrm{unroll}_{H}(c) &= c \\
\mathrm{unroll}_{H}(\alpha) &= \begin{cases}
C(\mathrm{unroll}_H(v_1), \dots, \mathrm{unroll}_H(v_m)) & \text{if } H(\alpha) = (\_, C(v_1, \dots, v_m)) \\
\mathsf{Clos}(b, \overline{x \mapsto \mathrm{unroll}_H(v)}) & \text{if } H(\alpha) = (\_, \mathsf{Clos}(b, \overline{x \mapsto v}))
\end{cases}
\end{aligned}$$

#### Definition 3.1 (Exact Reference-Count Invariant `RCInv`)
For any address $\alpha \in \mathrm{dom}(H_{\text{rc}})$, define its **total live incoming reference count** $\mathrm{in\_refs}(\alpha; \sigma_{\text{rc}}, H_{\text{rc}}, \mathcal{C}_{\text{rc}})$ as the exact multiset multiplicity of $\alpha$ across:
1. All live local bindings in $\sigma_{\text{rc}}$ (and active call-stack frames),
2. All payload fields of all live heap objects $\beta \in \mathrm{dom}(H_{\text{rc}})$, and
3. All in-memory pinned `PersistedCps` checkpoints $\mathsf{MemRoot}(F) \in \mathrm{ran}(\mathcal{C}_{\text{rc}})$.

A configuration $\langle e, \sigma_{\text{rc}}, H_{\text{rc}}, \mathcal{C}_{\text{rc}} \rangle$ satisfies **`RCInv`** iff:
1. **(Exact Count):** $\forall \alpha \in \mathrm{dom}(H_{\text{rc}}).\;\; \mathrm{rc}_{H_{\text{rc}}}(\alpha) = \mathrm{in\_refs}(\alpha; \sigma_{\text{rc}}, H_{\text{rc}}, \mathcal{C}_{\text{rc}}) \ge 1$.
2. **(Acyclicity):** The points-to graph of $H_{\text{rc}}$ is a finite DAG.
3. **(Reuse-Token Exclusivity):** For every live reuse token $\mathsf{ReuseTok}(\alpha)$ in $\sigma_{\text{rc}}$, $\alpha \notin \mathrm{dom}(H_{\text{rc}})$ and $\mathrm{in\_refs}(\alpha; \sigma_{\text{rc}} \setminus \{\text{tok}\}, H_{\text{rc}}, \mathcal{C}_{\text{rc}}) = 0$, and no two live reuse tokens hold the same $\alpha$.

#### Definition 3.2 (The Simulation Relation $\mathcal{R}$)
Two configurations $\langle e_{\text{val}}, \sigma_{\text{val}}, \mathcal{C}_{\text{val}} \rangle$ and $\langle e_{\text{rc}}, \sigma_{\text{rc}}, H_{\text{rc}}, \mathcal{C}_{\text{rc}} \rangle$ are related by $\mathcal{R}$ (written $\langle e_{\text{val}}, H_{\text{val}} \rangle \mathrel{\mathcal{R}} \langle e_{\text{rc}}, H_{\text{rc}} \rangle$) iff:
1. $e_{\text{val}} = \mathrm{erase\_rc}(e_{\text{rc}})$ (where $\mathrm{erase\_rc}$ erases administrative `Drop` instructions and maps `CowMakeMut` $\mapsto$ `Update`, `DropReuse`+`ReuseAlloc` $\mapsto$ `Alloc`, leaving all program logic and observables identical);
2. $\mathrm{RCInv}(\sigma_{\text{rc}}, H_{\text{rc}}, \mathcal{C}_{\text{rc}})$ holds;
3. **Environment Agreement:** $\mathrm{dom}(\sigma_{\text{val}}) = \mathrm{dom}(\sigma_{\text{rc}}) \setminus \mathsf{ReuseTokVars}$ and $\forall x \in \mathrm{dom}(\sigma_{\text{val}}).\; \sigma_{\text{val}}(x) = \mathrm{unroll}_{H_{\text{rc}}}(\sigma_{\text{rc}}(x))$;
4. **Checkpoint Agreement:** $\mathrm{dom}(\mathcal{C}_{\text{val}}) = \mathrm{dom}(\mathcal{C}_{\text{rc}})$ and $\forall k \in \mathrm{dom}(\mathcal{C}_{\text{val}})$:
   - if $\mathcal{C}_{\text{rc}}(k) = \mathsf{Ser}(F)$, then $\mathcal{C}_{\text{val}}(k) = F$;
   - if $\mathcal{C}_{\text{rc}}(k) = \mathsf{MemRoot}(F_{\text{rc}})$, then $\mathcal{C}_{\text{val}}(k) = \mathrm{unroll}_{H_{\text{rc}}}(F_{\text{rc}})$.

#### Lemma 3.3 (Zero-Alias Uniqueness Lemma)
If $\mathrm{RCInv}(\sigma_{\text{rc}}, H_{\text{rc}}, \mathcal{C}_{\text{rc}})$ holds, $\sigma_{\text{rc}}(x) = \alpha$, and $\mathrm{rc}_{H_{\text{rc}}}(\alpha) = 1$, then:
1. For every variable $z \neq x$ in $\sigma_{\text{rc}}$ (and every enclosing stack frame), $\alpha$ is **not reachable** in $H_{\text{rc}}$ from $\sigma_{\text{rc}}(z)$.
2. For every in-memory checkpoint $k \in \mathrm{dom}(\mathcal{C}_{\text{rc}})$ with $\mathcal{C}_{\text{rc}}(k) = \mathsf{MemRoot}(F_{\text{rc}})$, $\alpha$ is **not reachable** in $H_{\text{rc}}$ from $F_{\text{rc}}$.

*Proof.* Suppose for contradiction that $\alpha$ were reachable from some other root $r \neq x$ (another variable, stack frame, or `MemRoot` checkpoint). Let $\beta_0 \to \beta_1 \to \dots \to \beta_d = \alpha$ be a shortest path from $r$ to $\alpha$.
- If $d = 0$, then $r$ points directly to $\alpha$. Since $x$ also points to $\alpha$ and $r \neq x$, $\mathrm{in\_refs}(\alpha) \ge 2$, contradicting $\mathrm{rc}(\alpha) = 1$ by `RCInv.1`.
- If $d \ge 1$, then $\beta_{d-1} \in \mathrm{dom}(H_{\text{rc}})$ has a field pointing to $\alpha$. Since $x$ is a stack root pointing to $\alpha$ and $\beta_{d-1}$ is a heap object pointing to $\alpha$, $\alpha$ has at least one stack reference (from $x$) and at least one heap reference (from $\beta_{d-1}$), so $\mathrm{in\_refs}(\alpha) \ge 2$, again contradicting $\mathrm{rc}(\alpha) = 1$. $\blacksquare$

---

### 3.3 Theorem M4 (Perceus `CowArc` Observational Equivalence — Including `PersistedCps`)

#### Statement of Theorem M4
Let $\mathcal{P}_{\text{val}}(e)$ denote the pure value-copy semantics and $\mathcal{P}_{\text{cow}}(e)$ denote the Perceus `CowArc` reference-counted semantics (including `P4.3` pre-loop `CowMakeMut` hoisting, `P4.4` exact-layout reuse tokens, and `PersistedCps` checkpoints/crash-resumes). For every well-checked `L1-MemIR` program $e$:
1. **(Simulation Preservation):** Whenever $\langle e_{\text{val}}, H_{\text{val}} \rangle \mathrel{\mathcal{R}} \langle e_{\text{rc}}, H_{\text{rc}} \rangle$ and $\langle e_{\text{rc}}, H_{\text{rc}} \rangle \longrightarrow_{\text{rc}}^{\tau} \langle e'_{\text{rc}}, H'_{\text{rc}} \rangle$ (producing observable event $\tau \in \mathsf{Obs} \cup \{\epsilon\}$), there exists $\langle e'_{\text{val}}, H'_{\text{val}} \rangle$ such that $\langle e_{\text{val}}, H_{\text{val}} \rangle \longrightarrow_{\text{val}}^{\tau*} \langle e'_{\text{val}}, H'_{\text{val}} \rangle$ (zero steps if $\tau = \epsilon$ is an administrative `Drop`/`DropReuse`, one step otherwise) and $\langle e'_{\text{val}}, H'_{\text{val}} \rangle \mathrel{\mathcal{R}} \langle e'_{\text{rc}}, H'_{\text{rc}} \rangle$.
2. **(Contextual Observational Equivalence):** Because Gift v1.0 forbids raw pointer-address inspection in safe code (no pointer-to-integer casts or pointer-identity `==` on `CowArc`), for every closing program context $\mathcal{C}[\cdot]$:
   $$\mathcal{P}_{\text{cow}}(\mathcal{C}[e]) \;\simeq_{\text{ctx}}\; \mathcal{P}_{\text{val}}(\mathcal{C}[e])$$

#### Proof of Theorem M4
We verify preservation of $\mathcal{R}$ (and exact observable trace matching) across all critical transitions of $\longrightarrow_{\text{rc}}$:

- **Case 1: $\mathsf{CowMakeMut}(x, j, y)$ when $\mathrm{rc}(\alpha) = 1$ (In-Place Mutation).**
  Let $\sigma_{\text{rc}}(x) = \alpha$ with $H_{\text{rc}}(\alpha) = (1, C(v_1, \dots, v_m))$, and let $v_{\text{new}} = \sigma_{\text{rc}}(y)$.
  - *`RCInv` Preservation:* Overwriting slot $j$ of $\alpha$ removes one heap reference to $v_j$ (matched by $\mathrm{dec}(H_{\text{rc}}, v_j)$) and moves the stack reference $y$ into slot $j$ of $\alpha$ (net change $0$ to $\mathrm{in\_refs}(v_{\text{new}})$). No cycle can be introduced because by Lemma 3.3, $\alpha$ is not reachable from $y$ ($y \neq x$; if $y = x$, `T-Call`/`T-Assign` self-alias rules forbid moving $x$ into itself without prior `Dup`, which would have raised $\mathrm{rc}(\alpha) \ge 2$). Thus `RCInv` holds in $H'_{\text{rc}}$.
  - *Environment & Checkpoint Agreement:*
    - For $x$: $\mathrm{unroll}_{H'_{\text{rc}}}(\alpha) = C(\mathrm{unroll}_{H'_{\text{rc}}}(v_1), \dots, \mathrm{unroll}_{H'_{\text{rc}}}(v_{\text{new}}), \dots, \mathrm{unroll}_{H'_{\text{rc}}}(v_m))$. Because $\alpha$ is unreachable from $v_i$ ($i \neq j$) and $v_{\text{new}}$ (acyclicity), their unrollings are unchanged in $H'_{\text{rc}}$. Hence $\mathrm{unroll}_{H'_{\text{rc}}}(\alpha) = C(V_1, \dots, V_{\text{new}}, \dots, V_m) = \sigma'_{\text{val}}(x)$!
    - For every *other* variable $z \neq x$ and every *live `PersistedCps` checkpoint* $k \in \mathrm{dom}(\mathcal{C}_{\text{rc}})$: By **Lemma 3.3**, $\alpha$ is **strictly unreachable** from $\sigma_{\text{rc}}(z)$ and from any $\mathsf{MemRoot}(F_{\text{rc}}) = \mathcal{C}_{\text{rc}}(k)$. (And if $\mathcal{C}_{\text{rc}}(k) = \mathsf{Ser}(F)$, it does not reference $H_{\text{rc}}$ at all.) Therefore, mutating $\alpha$ in place leaves $\mathrm{unroll}_{H'_{\text{rc}}}(\sigma_{\text{rc}}(z)) = \mathrm{unroll}_{H_{\text{rc}}}(\sigma_{\text{rc}}(z)) = \sigma_{\text{val}}(z)$ and $\mathrm{unroll}_{H'_{\text{rc}}}(F_{\text{rc}}) = \mathcal{C}_{\text{val}}(k)$ completely invariant!
  - Thus $\langle e'_{\text{val}}, H'_{\text{val}} \rangle \mathrel{\mathcal{R}} \langle e'_{\text{rc}}, H'_{\text{rc}} \rangle$.

- **Case 2: $\mathsf{CowMakeMut}(x, j, y)$ when $\mathrm{rc}(\alpha) > 1$ (Clone-on-Write).**
  Let $\alpha' \notin \mathrm{dom}(H_{\text{rc}})$ be fresh.
  - *`RCInv` Preservation:* $\alpha$ loses $x$'s reference ($\mathrm{rc}(\alpha) \mapsto n - 1 \ge 1$), $\alpha'$ gains $x$'s reference ($\mathrm{rc}(\alpha') = 1$), each sibling $v_i$ ($i \neq j$) gains one reference from $\alpha'$ (matched by $\mathrm{inc\_all}$), and $v_{\text{new}}$ transfers from $y$ to $\alpha'$ (net $0$). Thus `RCInv` is preserved.
  - *Environment & Checkpoint Agreement:* The old cell $\alpha$ is **not modified** (only its rc decreases from $n$ to $n-1 \ge 1$), so every other variable $z \neq x$ and every `PersistedCps` checkpoint $k$ unrolls identically. Meanwhile $\sigma'_{\text{rc}}(x) = \alpha'$ unrolls to $C(V_1, \dots, V_{\text{new}}, \dots, V_m) = \sigma'_{\text{val}}(x)$.

- **Case 3: Perceus Reuse Pair ($\mathsf{DropReuse}(r, x)$ followed by $\mathsf{ReuseAlloc}(z, r, C'(\bar{w}))$).**
  - On $\mathsf{DropReuse}(r, x)$ with $\mathrm{rc}(\alpha) = 1$: By Lemma 3.3, $\alpha$ is unreachable from all other variables, heap cells, and checkpoints. Decrementing $\alpha$'s children and removing $\alpha$ from $\mathrm{dom}(H_{\text{rc}})$ into $\mathsf{ReuseTok}(\alpha)$ preserves `RCInv.1`–`RCInv.3` and leaves all remaining unrollings unchanged (matched by $0$ steps in $\longrightarrow_{\text{val}}$).
  - On $\mathsf{ReuseAlloc}(z, r, C'(\bar{w}))$ with $r = \mathsf{ReuseTok}(\alpha)$: Since $\alpha \notin \mathrm{dom}(H_{\text{rc}})$ and $\mathrm{in\_refs}(\alpha) = 0$ (`RCInv.3`), reinstalling $\alpha \mapsto (1, C'(\bar{w}))$ is observationally identical to allocating a fresh address $\alpha'$! Thus $\mathrm{unroll}_{H'_{\text{rc}}}(\alpha) = C'(\mathrm{unroll}(\bar{w})) = \sigma'_{\text{val}}(z)$, matching the pure allocation step in $\longrightarrow_{\text{val}}$.
  - When $\mathrm{rc}(\alpha) > 1$, `DropReuse` decrements $\mathrm{rc}(\alpha)$ and yields $\mathsf{NullTok}$, and `ReuseAlloc` allocates fresh $\alpha'$; both preserve `RCInv` and $\mathcal{R}$ identically.

- **Case 4: `PersistedCps` $\mathsf{Checkpoint}(k)$ and Crash-$\mathsf{Resume}(k)$.**
  - *Mode A (Serialized `GSP2`):* $\mathcal{C}'_{\text{rc}}(k) = \mathsf{Ser}(\mathrm{unroll}_{H_{\text{rc}}}(\mathrm{live\_frame}(\sigma_{\text{rc}}))) = \mathsf{Ser}(\mathrm{live\_frame}(\sigma_{\text{val}}))$, establishing Checkpoint Agreement immediately. On crash-resume, deserialization constructs a fresh tree with $\mathrm{rc} = 1$ whose unrolling equals $\mathcal{C}_{\text{val}}(k)$.
  - *Mode B (In-Memory Pinned Checkpoint):* $\mathsf{Checkpoint}(k)$ increments $\mathrm{rc}(\alpha)$ by $+1$ for every root in $\mathrm{live\_frame}(\sigma_{\text{rc}})$, preserving `RCInv.1`. Crucially, if the forward execution after the checkpoint subsequently mutates any variable $x$ pointing to a checkpointed node $\alpha$, then because the checkpoint holds a live reference, $\mathrm{rc}(\alpha) \ge 2$! Therefore Case 2 (Clone-on-Write) is **forced**, guaranteeing the checkpointed frame $\mathcal{C}_{\text{rc}}(k)$ is never mutated in place! On crash-resume from $k$, `Dup`-ing the pinned roots restores $\sigma'_{\text{rc}}$ with $\mathrm{unroll}_{H'_{\text{rc}}}(\sigma'_{\text{rc}}) = \mathcal{C}_{\text{val}}(k)$ and preserves `RCInv`.

- **Case 5: Pre-Loop `CowMakeMut` Hoisting (`P4.3`).**
  Hoisting `CowMakeMut` on a loop-carried variable $x$ from the loop body to the pre-header (when $x$ is unconditionally mutated on every loop iteration and not re-aliased inside the loop) executes at most one $\mathrm{rc} > 1$ clone before iteration $0$, establishing $\mathrm{rc}(x) = 1$ on entry to every iteration. Because $\mathcal{R}$ is preserved by both a no-op `CowMakeMut` (if $\mathrm{rc} = 1$) and an eager clone (if $\mathrm{rc} > 1$), the hoisted program simulates the unhoisted program in lockstep.

**Contextual Equivalence:** Because $\longrightarrow_{\text{val}}$ and $\longrightarrow_{\text{rc}}$ are deterministic (modulo fresh address choice $\alpha'$, which is unobservable in safe Gift) and $\mathcal{R}$ preserves all primitive values, constructor tags, and observable I/O/effect traces $\tau$, forward simulation implies backward simulation (weak bisimulation $\approx$). For any closing context $\mathcal{C}[\cdot]$, $\mathcal{P}_{\text{cow}}(\mathcal{C}[e])$ and $\mathcal{P}_{\text{val}}(\mathcal{C}[e])$ produce identical observable traces and termination outcomes. $\blacksquare$

---

## 4. Guaranteed `rustc` NLL Acceptance Proof ($\mathcal{T}_a$–$\mathcal{T}_e$, Theorem M5)

A core architectural invariant of Gift v1.0 (`L1-MemIR` Contract §1) is **Zero `rustc` Borrow-Checker Leakage**: `rustc` must never reject compiler-generated `Rust-0` with `E0382`, `E0499`, `E0502`, `E0505`, `E0507`, `E0509`, `E0515`, or `E0597`, and must accept it under **standard stable NLL** (without requiring Polonius) and with `#![forbid(unsafe_code)]`.

### 4.1 Formal Model of Polonius-Free `Mini-Rust-NLL`

We formalize stable `rustc` NLL (RFC 2094, without Polonius location-sensitive origin sensitivity) over a `Rust-0` MIR control-flow graph $G_{\text{MIR}} = (P_{\text{CFG}}, E_{\text{CFG}})$:

1. **Regions & Loans:** Every borrow expression `&_ρ p` or `&mut_ρ p` at point $q \in P_{\text{CFG}}$ introduces a region variable $\rho \in \mathsf{RegVar}$ and a loan $L = (q, \omega, p, \rho)$ where $\omega \in \{\mathsf{sh}, \mathsf{mut}\}$.
2. **NLL Region Constraints:** A region assignment $\Theta : \mathsf{RegVar} \to 2^{P_{\text{CFG}} \cup \mathsf{FreeReg}}$ maps each region variable $\rho$ to a set of CFG points (and named free lifetime parameters `'a`). $\Theta$ is **NLL-valid** iff it satisfies all three constraint families:
   - **(NLL-Liveness):** If variable $x$ of type containing $\rho$ is live at point $q$ (i.e., there exists a path from $q$ to a use of $x$ or a `Drop` of $x$ that reads $\rho$ via dropck without overwriting $x$), then $q \in \Theta(\rho)$.
   - **(NLL-Outlives):** For every subtyping / re-borrow / return constraint $\rho_1 : \rho_2 @ q$ generated at point $q$, for every $q' \in \Theta(\rho_2)$ reachable from $q$ along a path contained in $\Theta(\rho_2)$, we have $q' \in \Theta(\rho_1)$.
   - **(NLL-Free):** If $\rho$ flows into a returned reference of free lifetime `'a`, then `'a` $\in \Theta(\rho)$, which under **Polonius-free NLL** forces $\Theta(\rho)$ to contain **all points reachable from the borrow site to any function exit** (this is the exact mechanism behind NLL Problem Case #3!).
3. **Loan Liveness & Conflict Check:** Loan $L = (q_0, \omega, p, \rho)$ is **in scope** at point $q$ iff $q \in \Theta(\rho)$ and $p$ has not been reassigned along the path from $q_0$ to $q$. `Mini-Rust-NLL` accepts $G_{\text{MIR}}$ ($\vdash_{\text{Mini-Rust-NLL}} G_{\text{MIR}}$) iff there exists an NLL-valid assignment $\Theta$ such that at every point $q \in P_{\text{CFG}}$:
   - **(C1 — Move Safety, no `E0382`/`E0505`/`E0507`/`E0509`):** Every read/move accesses an initialized place; no move occurs from a borrowed place or a `Drop`-implementing struct field.
   - **(C2 — Loan Exclusivity, no `E0499`/`E0502`):** No access at $q$ to place $p'$ overlaps an in-scope loan $L = (q_0, \omega, p, \rho)$ with either $\omega = \mathsf{mut}$ or the access being mutable (except through $L$'s own handle).
   - **(C3 — No Escaping Local Borrow, no `E0515`/`E0597`):** No loan $L$ rooted at a local stack variable $x$ has a free lifetime `'a` $\in \Theta(\rho)$ or remains in scope at `StorageDead(x)` / `Drop(x)`.

---

### 4.2 The Five Lowering Transforms $\mathcal{T}_a$–$\mathcal{T}_e$ (`P4.5` $\to$ `P7`)

The deterministic lowering homomorphism $\mathcal{R} = \mathcal{T}_e \circ \mathcal{T}_d \circ \mathcal{T}_c \circ \mathcal{T}_b \circ \mathcal{T}_a : \text{L1-MemIR} \to \text{Rust-0}$ eliminates every known `rustc` NLL borrow-checker trap by construction:

| Transform | Formal Operation on `L1-MemIR` $\to$ `Rust-0` | Eliminated `rustc` Traps |
| :--- | :--- | :--- |
| **$\mathcal{T}_a$ (Value-First ANF Hoisting & Zero Scrutinee Extension)** | Hoists all non-`MutBorrow` argument sub-expressions and nested mutating calls into fresh owned/copied ANF locals (`_s_arg`) *before* taking any `&mut` or `CowArc::make_mut` on a conflicting place. Binds every `match`/`if let` scrutinee to an explicit ANF local before branching so temporaries never extend across match arms. | `E0502`, `E0499`, `E0597` (two-phase borrow failures on explicit calls & scrutinee temporary extension) |
| **$\mathcal{T}_b$ (Two-Phase `DecisionTree` & Mandatory Explicit Re-Borrow)** | Phase 1: All non-leaf `DecisionTree` nodes (`SwitchTag`, `SwitchInt`, `DerefBox`, `Guard`) inspect the scrutinee strictly via shared `&T` (zero moves before guards pass). Phase 2: Ownership extraction executes atomically in `Leaf` after all Phase-1 borrows end (user Gift `type` structs never emit custom `Drop` impls, eliminating `E0509`). Every non-last-use call/generic argument of type `&mut T` (resp. `&T`) is explicitly re-borrowed as `&mut *_sN` (resp. `&*_sN`). | `E0382`, `E0505`, `E0507`, `E0509` (partial moves in guarded matches & accidental move of `&mut T` into generic `U`) |
| **$\mathcal{T}_c$ (Scoped `make_mut`, Polonius-Free NLL Case #3 Guard & Zero-`unsafe` `split_at_mut`)** | 1. **End-Borrow-Before-Move:** Wraps `CowArc::make_mut(&mut x)` in an inner lexical block producing owned/copied `_s_val` before moving `x` into a tuple/return.<br>2. **Polonius-Free Case #3 Guard:** Never emits conditional early-return of `&'a mut` followed by sibling mutation of the same param; lowers lookup-or-insert to `Entry` API or key-check + terminal borrow (rejecting unlowerable Case #3 at `L1` via `E-CONDITIONAL-BORROW-RETURN`).<br>3. **Zero-`unsafe` `split_at_mut`:** Lowers certified disjoint array/slice indices $p[i_1] \perp_\Phi p[i_2]$ to safe `slice::split_at_mut` (2-way) or sorted-index nested `split_at_mut` ($k$-way), with zero `unsafe`. | `E0499`, `E0502`, `E0505`, `E0515`, NLL Case #3 (Polonius-only patterns) |
| **$\mathcal{T}_d$ (`FnMut` `&mut E`, Materialize-at-Use & 1-Shot Linear Lease Consumption)** | Monomorphized HOFs pass `env: &mut E` for `FnMut`, `&E` for `Fn`, and by-value `E` only for `FnOnce` (`E-FN-ONCE-IN-LOOP` rejected at `L1`). Materializes `MutBorrow`-capturing `CirClosureEnv` directly at each call site (never hoisted across conflicting outer uses). Lowers 1-shot linear leases (`OneShotLease<C>`) to non-`Copy` move-only tokens consumed by value on every exit and `on_err` trampoline. | `E0382`, `E0495`, `E0502` (closure env moved in loop or holding stale `&mut` across outer access) |
| **$\mathcal{T}_e$ (SSA Non-Shadowing, Explicit `drop`/`EndBorrow` & Reverse-LIFO Dropck Defeat)** | Assigns globally unique SSA identifiers (`_s0, _s1, ...`) with zero variable shadowing. Eagerly materializes `Copy` projections to shrink borrow intervals. Emits `core::mem::drop(_sN)` immediately at every `MemOp::EndBorrow` for any `Drop`-bearing borrowed handle (defeating Rust's dropck scope-exit liveness extension). Emits explicit reverse-LIFO drops matching $\mathcal{D}_\ell$. | `E0382`, `E0499`, `E0502`, `E0597` (dropck liveness extension past last use & shadowing conflicts) |

---

### 4.3 Theorem M5 (Guaranteed Polonius-Free `rustc` NLL Acceptance)

#### Statement of Theorem M5
For every `L1-MemIR` program $P$ accepted by `gift-memir` ($\vdash_{\text{MVS-2A}} P$), its lowered `Rust-0` output $\mathcal{R}(P) = (\mathcal{T}_e \circ \mathcal{T}_d \circ \mathcal{T}_c \circ \mathcal{T}_b \circ \mathcal{T}_a)(P)$ satisfies:
$$\vdash_{\text{MVS-2A}} P \;\implies\; \vdash_{\text{Mini-Rust-NLL}} \mathcal{R}(P) \quad \land \quad \mathrm{UnsafeBlocks}(\mathcal{R}(P)) = \emptyset$$

#### Proof of Theorem M5
Let $P$ be any `L1-MemIR` program with $\vdash_{\text{MVS-2A}} P$, and let $G_{\text{MIR}}$ be the CFG of $\mathcal{R}(P)$.

**Step 1 (Zero `unsafe` Structural Guarantee).**
By inspection of the output grammar of $\mathcal{T}_a$–$\mathcal{T}_e$: every construct lowers strictly to safe `Rust-0` expressions (specifically, $\mathcal{T}_c$ lowers all disjoint index splits to safe `core::slice::split_at_mut`, `Arena::disjoint_mut`, or `Copy` fast paths; $\mathcal{T}_e$ uses safe `core::mem::drop`). No `unsafe` block or `unsafe fn` is ever emitted by `gift-codegen-rust`, so $\mathrm{UnsafeBlocks}(\mathcal{R}(P)) = \emptyset$.

**Step 2 (Constructive Region Assignment Witness $\Theta$).**
For every borrow variable `_s_k` introduced by $\mathsf{Borrow}(\_s\_k, \omega, p)$ or $\mathsf{Reborrow}(\_s\_k, \omega, p)$ at CFG point $q_{\text{def}}$ with region variable $\rho_k$, define its **MVS-2A active point set**:
$$\mathcal{L}(k) \;=\; \{\; q \in P_{\text{CFG}} \;\mid\; (\_s\_k, \omega, p) \in \Lambda_q \;\}$$
Define the candidate NLL region assignment $\Theta(\rho_k)$ as follows:
- **Case A (Local / Non-Returning Borrow):** If `_s_k` does not flow into a function return value of free lifetime `'a`, set:
  $$\Theta(\rho_k) \;=\; \mathcal{L}(k)$$
- **Case B (Returning Borrow of Parameter `'a`):** If `_s_k` flows into a returned `view[T]` / `&'a (mut) T` derived from borrowed parameter $p_0 : \&\text{'a (mut)}\; T_0$, set:
  $$\Theta(\rho_k) \;=\; \mathrm{Reach}(q_{\text{def}}) \cup \{\text{'a}\}$$
  where $\mathrm{Reach}(q_{\text{def}})$ is the set of all CFG points reachable from $q_{\text{def}}$.

**Step 3 (Proof that $\Theta$ Satisfies All NLL Region Constraints).**
1. **(NLL-Liveness):**
   - For Case A, by **I4.1** and $\mathcal{T}_e$, `_s_k` is used only at points $q \in \mathcal{L}(k)$, never shadowed, and if its type implements `Drop` (e.g., a borrow-bearing guard), $\mathcal{T}_e$ inserts `core::mem::drop(_s_k)` at the exact `EndBorrow(_s_k)` boundary. Thus `_s_k` is **dead** (both value-dead and dropck-dead) at every point $q \notin \mathcal{L}(k)$. Therefore $\mathrm{live}(\rho_k, q) \implies q \in \mathcal{L}(k) = \Theta(\rho_k)$.
   - For Case B, $\mathrm{live}(\rho_k, q) \implies q \in \mathrm{Reach}(q_{\text{def}}) \subseteq \Theta(\rho_k)$ trivially.
2. **(NLL-Outlives):**
   - Suppose `_s_j` is a re-borrow of `_s_k` ($\rho_k : \rho_j @ q$). By `(T-EndBorrow)`, `_s_j` must execute `EndBorrow(_s_j)` strictly before `EndBorrow(_s_k)`, so $\mathcal{L}(j) \subseteq \mathcal{L}(k)$. If `_s_j` is Case B (returning), then `_s_k` is also derived from the same parameter `'a` and is Case B with $\mathrm{Reach}(q_{\text{def}, j}) \subseteq \mathrm{Reach}(q_{\text{def}, k})$. In both cases $\Theta(\rho_j) \subseteq \Theta(\rho_k)$, satisfying NLL-Outlives everywhere.
3. **(NLL-Free):**
   - By $\mathcal{T}_c$ (Rule 3A, `E-BORROW-ESCAPES-LOCAL`), only borrows rooted in a borrowed parameter of lifetime `'a` can flow into a return value, and Case B explicitly includes $\mathrm{Reach}(q_{\text{def}}) \cup \{\text{'a}\}$ in $\Theta(\rho_k)$.

**Step 4 (Discharge of All Three NLL Check Obligations C1–C3).**
- **Obligation C1 (No Use-After-Move / Partial-Move Errors: `E0382`, `E0505`, `E0507`, `E0509`):**
  - By Theorem M1 (Claim 1), no place with $\Omega_q(p) = \mathsf{Moved}$ is ever read, written, or moved.
  - By $\mathcal{T}_b$ (Two-Phase `DecisionTree`), Phase 1 uses only `&T` (zero moves before guards succeed), Phase 2 extracts fields atomically in `Leaf` after Phase-1 borrows end, and user `type` structs carry no custom `Drop` impls (eliminating `E0509`).
  - By $\mathcal{T}_b$ (Mandatory Explicit Re-Borrow), `&mut T` locals are re-borrowed as `&mut *_s_k` at non-last-use calls, so they are never accidentally moved into generic parameters (`E0382`).
  - By $\mathcal{T}_d$, `FnMut` closures pass `&mut env` in loops and `FnOnce` in loops is rejected at `L1` (`E-FN-ONCE-IN-LOOP`), eliminating `E0382` on closure environments.
- **Obligation C2 (No Conflicting Loans: `E0499`, `E0502`):**
  Consider any point $q \in P_{\text{CFG}}$ where loan $L = (q_{\text{def}}, \omega, p, \rho_k)$ is in scope ($q \in \Theta(\rho_k)$) and an instruction at $q$ accesses place $p'$ with $\mathrm{Overlap}(p, p')$ and ($\omega = \mathsf{mut}$ or the access is mutable):
  - If $L$ is **Case A** ($\Theta(\rho_k) = \mathcal{L}(k)$): Then $(\_s\_k, \omega, p) \in \Lambda_q$. By **I1** and **I2** (preserved by Theorem M1), no conflicting access to any overlapping $p'$ can occur at $q$ except through `_s_k` itself! Furthermore, $\mathcal{T}_a$ (Value-First ANF Hoisting) ensures all conflicting argument sub-expressions finish before `q_def`, $\mathcal{T}_c$ (Scoped `make_mut`) ensures `CowArc::make_mut` loans end before moving the root, and $\mathcal{T}_d$ (Materialize-at-Use) ensures closure `&mut` captures do not overlap outer accesses.
  - If $L$ is **Case B** ($\Theta(\rho_k) = \mathrm{Reach}(q_{\text{def}}) \cup \{\text{'a}\}$): Could a sibling branch reachable from $q_{\text{def}}$ (after a conditional return fails, i.e., **NLL Problem Case #3**) access $p'$? **No!** By $\mathcal{T}_c$ (Polonius-Free NLL Case #3 Guard, `E-CONDITIONAL-BORROW-RETURN`), any returning borrow $L$ is created *only* on a **terminal return path** (after any fallback/mutation branch has already diverged, or via `Entry` API). Therefore, **zero** accesses to any overlapping $p'$ exist anywhere in $\mathrm{Reach}(q_{\text{def}})$ after $q_{\text{def}}$!
  Hence C2 holds at every point $q \in P_{\text{CFG}}$ under Polonius-free NLL.
- **Obligation C3 (No Local Borrow Escape: `E0515`, `E0597`):**
  For every loan $L$ rooted at a local stack variable $x$:
  - By $\mathcal{T}_c$ Rule 3A (`E-BORROW-ESCAPES-LOCAL`), $L$ is strictly Case A, so `'a` $\notin \Theta(\rho_k)$.
  - By **I4.1**, `EndBorrow(_s_k)` executes strictly before `Drop(x)` / `StorageDead(x)`, so $\mathrm{Drop}(x) \notin \mathcal{L}(k) = \Theta(\rho_k)$.
  - By $\mathcal{T}_a$, match scrutinees are bound to ANF locals before branching, preventing temporary lifetime extension bugs (`E0597`).

Since $\Theta$ is NLL-valid and discharges C1, C2, and C3, we conclude $\vdash_{\text{Mini-Rust-NLL}} \mathcal{R}(P)$ with $\mathrm{UnsafeBlocks}(\mathcal{R}(P)) = \emptyset$. $\blacksquare$

---

## 5. Complete `rustc` Error-Code Discharge Matrix & Residual Boundary

### 5.1 Exhaustive Mapping of `rustc` Borrow-Checker Errors

| `rustc` Code | Borrow-Checker Failure Mode | Discharging MVS-2A Invariant / Transform | Gift-Native `L1` Diagnostic (If User Code Violates) |
| :--- | :--- | :--- | :--- |
| **`E0382`** | Use of moved value (or moved `&mut` / `FnOnce` env in loop) | **Theorem M1**, $\mathcal{T}_b$ (re-borrow), $\mathcal{T}_d$ (`&mut E`), $\mathcal{T}_e$ (SSA) | `E-MVS-USE-AFTER-MOVE`, `E-FN-ONCE-IN-LOOP` |
| **`E0495`** | Closure lifetime inference mismatch | $\mathcal{T}_d$ (explicit monomorphized `CirClosureEnv` + materialize-at-use) | `E-FN-MUT-ESCAPES-CAPTURE-BORROW` |
| **`E0499`** | Simultaneous mutable borrows of same place | **I1**, `E-MVS-SELF-ALIAS`, $\mathcal{T}_a$, $\mathcal{T}_c$ (`split_at_mut` + Case #3 Guard) | `E-MVS-SELF-ALIAS`, `E-ALIASING-MUT-BORROW`, `E-CONDITIONAL-BORROW-RETURN` |
| **`E0502`** | Simultaneous mutable and immutable borrow | **I1–I2**, $\mathcal{T}_a$ (Value-First ANF Hoisting), $\mathcal{T}_c$, $\mathcal{T}_e$ (explicit `drop`) | `E-ALIASING-MUT-BORROW`, `E-BORROW-OVERLAP` |
| **`E0505`** | Move out of borrowed value | **I2**, $\mathcal{T}_b$ (Two-Phase `DecisionTree`), $\mathcal{T}_c$ (End-Borrow-Before-Move) | `E-MOVE-WHILE-BORROWED` |
| **`E0507`** | Move out of shared reference / behind `&T` | $\mathcal{T}_b$ (`Copy` / `CowArc::clone` in `Leaf`, never move from `&T`) | `E-PARTIAL-MOVE-CONFLICT` |
| **`E0509`** | Partial move out of `Drop`-implementing struct | $\mathcal{T}_b$ (user Gift `type` structs never emit custom `Drop`; opaque handles only) | Structural impossibility in `Rust-0` |
| **`E0515`** | Returning reference to local variable | $\mathcal{T}_c$ Rule 3A (`view[T]` derived solely from borrowed param `'a`) | `E-BORROW-ESCAPES-LOCAL` |
| **`E0597`** | Borrowed value does not live long enough | **I4.1**, $\mathcal{T}_a$ (ANF scrutinee binding), $\mathcal{T}_e$ (dropck defeat via `drop`) | `E-BORROW-OUTLIVES-OWNER` |

### 5.2 Explicit Residual Trust Boundary (Constitution Law 11 & Law 13)
In strict adherence to **Zero Proof Laundering (Law 13)**:
1. **Theorem M3 Target Frame Sizes:** The stack-bound recurrence $\mathrm{MaxStack}_{\mathcal{T}}(f) \le \mathrm{StackBound}$ is mechanized forever in Lean 4; the concrete per-function byte values $\mathrm{FrameSize}_{\mathcal{T}}(g)$ depend on the LLVM/target code generator's register spilling and stack-slot packing, and are therefore validated per compilation against target ABI stack-usage metadata (`-Z emit-stack-sizes` / `.stack_sizes` ELF section) as a per-compile translation validation check.
2. **Theorem M5 `rustc` Oracle:** While **Theorem M5** proves acceptance against the formal `Mini-Rust-NLL` model, the production `rustc` compiler remains an independent per-compile translation validator enforcing `#![forbid(unsafe_code)]` and exact NLL borrow checking on every emitted `Rust-0` crate.
3. **Host Hardware & OS Stack Guard:** Theorem M3 guarantees Zone A stack usage stays within $\mathrm{StackBound}$ assuming the host runtime supplies at least $\mathrm{StackBound}$ bytes of usable stack (and handles interrupt/signal stacks separately on bare-metal targets).
