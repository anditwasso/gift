# 95. Formal Specification & Soundness Proof of Wall 2 (TCB Kernel) and the `GFC1 v2` Proof-Carrying Certificate Calculus

> **Milestone:** M42 — Deepest Class A Formalization, Track 5 (Pure Design & Formal Math Only — Zero Rust Implementation)  
> **Status:** `v1.0.0-spec-lock` (Class A Irreversible Verification Kernel & Proof-Carrying Certificate Calculus)  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Cross-References:**  
> - `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` ($\lambda_{\text{Gift}}$ Core Calculus & Zone Isolation)  
> - `82_CLASS_A_PL_LINEAGE_ABSORPTION_SML_COMPCERT_CAKEML_LEAN4.md` (Translation Validation & Minimal Trusted Kernel Lineage)  
> - `83_CLASS_A_COMPLETE_THEOREM_CATALOG_AND_MECHANIZATION_BLUEPRINT.md` (Master Theorem Catalog `T1`–`T32`)  
> - Universe Closure #1 Canonical SSOT (`GFC1 v2` Opcode Registry `0x01..0x19 + 0xFF`, Unified Hash Registry `SHA-256` vs. `BLAKE3`, Zero-LOC-Cap Wall 2 Governance)  
> **TCB & Surface Cost:** **+0 Global Keywords** · **+0 `@` Attributes** · **Closed Wall 2 Dependency TCB `{syn, sha2}`** · **Zero Solver / Search / Recursion / I/O / Network / `unsafe`**

---

## 0. Executive Architecture & The Dual-Wall Trust Model

Gift v1.0 separates **proof discovery** from **proof verification** across a strict cryptographic and mathematical boundary known as the **Dual-Wall Architecture**:

1. **Wall 1 (Untrusted Proof Producer — $\mathcal{O}_{\text{adv}}$):** Comprises the entire verification search stack—Tier 1 in-process solver (`QF_IDL` + Intervals + EUF + 2-rule ADT + CDCL(T)), Tier 2/3 external SMT-LIB2 subprocesses (`Z3`, `cvc5`, `Spacer`), Alethe-to-`GFC1` proof translators, and AI-guided CEGIS invariant synthesizers. Wall 1 is treated mathematically as an **arbitrary, potentially buggy or Byzantine adversary** $\mathcal{O}_{\text{adv}} : \mathrm{VC} \to \{0,1\}^*$.
2. **Wall 2 (Minimal Trusted Verification Kernel — $\mathsf{Wall2}$):** A small, deterministic, total, non-recursive proof checker whose sole obligation is to re-extract the canonical verification condition $\mathrm{VC}$ from the emitted `M0-ANF` kernel, verify its cryptographic binding, and check a flat topological `GFC1 v2` proof-carrying certificate in a single linear pass.

$$\text{Untrusted } \mathcal{O}_{\text{adv}}(\mathrm{VC}) \;\xrightarrow{\;\text{cert } \in \{0,1\}^*\;}\; \mathsf{Wall2.verify}(\mathrm{vc}, \mathrm{cert}) \in \{\mathsf{Accept}, \mathsf{Reject}\}$$

### 0.1 Master Theorem Index

| Theorem | Formal Statement | Proof Method | Security / Engineering Guarantee |
| :--- | :--- | :--- | :--- |
| **Theorem W1** (§3) | $\mathsf{Wall2.verify}(\mathrm{vc}, \mathrm{cert}) = \mathsf{Accept} \implies \mathcal{M}_{\text{std}} \models \mathrm{VC}$ | Strong induction on topological DAG index $i \in \{0, \dots, |V_P|-1\}$ | Complete soundness independent of any bug or compromise in Wall 1 (`Z3`/`cvc5`/`Spacer`/AI CEGIS) |
| **Theorem W2** (§4) | Total termination in $O(|V| + |E|)$ time (core fragment), zero recursion, zero dynamic heap explosion, static call stack $\le 16\text{ KB}$ | Single-pass index monotonicity + information-theoretic pre-allocation + acyclic static call-graph frame bound | Immune to stack overflow, infinite loops, exponential blowup, and OOM certificate bombs |
| **Theorem W3** (§5) | $\mathsf{Adv}^{\text{bind}}_{\text{W3}}(\mathcal{A}) \le \mathsf{Adv}^{\text{CR}}_{\text{SHA256}}(\mathcal{B}_1) + \mathsf{Adv}^{\text{CR}}_{\text{BLAKE3}}(\mathcal{B}_2)$ | Prefix-free domain separation + injective framing $\mathcal{E}$ + reduction to $\mathsf{SHA256}$/$\mathsf{BLAKE3}$ collision resistance | Tamper-evident binding across `M0-ANF` VC, `GFC1 v2` proof certificate, and `gift.lock v2` dependency graph |

### 0.2 Explicit TCB Boundary (Law #4 Honesty)

Wall 2 eliminates the entire compiler frontend, optimizer, and SMT solver stack from the mathematical soundness TCB for Zone A `M0-ANF` properties. The **residual TCB** remains explicitly bounded to:
1. The `Wall2` checker specification and its closed dependency set (`{syn, sha2}`, `#![forbid(unsafe_code)]`);
2. The target compiler/linker/CPU/OS execution substrate (mitigated externally by 3-way Diverse Double-Compiling and SLSA L3/L4 reproducibility, outside the logical scope of Wall 2);
3. Specification-to-intent fidelity (whether the user's `spec` clauses express the desired business policy).

---

## 1. Exact Logical Language of Wall 2 ($\mathcal{L}_{\text{W2}}$)

Wall 2 operates over a **quantifier-free, many-sorted first-order logic** $\mathcal{L}_{\text{W2}}$ with equality, exact integer arithmetic, fixed-scale decimal arithmetic, finite-map read-over-write axioms, and algebraic data types. Restricting Wall 2 to ground (quantifier-free) terms—with induction and framing handled by explicit structural proof rules—eliminates unification, Skolemization, and quantifier instantiation from the TCB.

### 1.1 Many-Sorted Signature $\Sigma_{\text{W2}} = (\mathcal{S}, \mathcal{F}, \mathcal{P})$

#### 1.1.1 Sorts $\mathcal{S}$

The sort universe $\mathcal{S}$ is inductively generated by:
$$\tau \in \mathcal{S} \;::=\; \mathsf{Bool} \;\mid\; \mathsf{Int} \;\mid\; \mathsf{Int}^s_w \;\mid\; \mathsf{Dec}_S \;\mid\; \mathsf{Map}\langle \tau_K, \tau_V, N \rangle \;\mid\; \mathsf{ADT}_T$$
where:
- $\mathsf{Bool}$ is the 2-element Boolean sort.
- $\mathsf{Int}$ is the unbounded mathematical integer sort $\mathbb{Z}$.
- $\mathsf{Int}^s_w$ ($s \in \{\mathsf{signed}, \mathsf{unsigned}\}$, $w \in \{8, 16, 32, 64, 128\}$) represents bounded machine integers, embedded into $\mathbb{Z}$ with explicit range bounds $[\mathsf{min}(s,w), \mathsf{max}(s,w)]$:
  $$\mathsf{min}(\mathsf{signed}, w) = -2^{w-1},\quad \mathsf{max}(\mathsf{signed}, w) = 2^{w-1}-1,\quad \mathsf{min}(\mathsf{unsigned}, w) = 0,\quad \mathsf{max}(\mathsf{unsigned}, w) = 2^w - 1.$$
  Because Gift enforces **uniform checked overflow** across Zones A, B, and C, every arithmetic operation on $\mathsf{Int}^s_w$ in `M0-ANF` emits an explicit range verification condition in $\mathbb{Z}$; Wall 2 therefore evaluates all integer arithmetic in exact $\mathbb{Z}$ with zero modular wraparound ambiguity.
- $\mathsf{Dec}_S$ ($S \in \{0, 1, \dots, 18\}$) is the fixed-scale decimal sort representing exact rational multiples of $10^{-S}$, represented canonically as an unscaled integer $z \in \mathbb{Z}$ (bounded in `i128` at runtime, $[-2^{127}, 2^{127}-1]$) denoting the exact rational value $z \cdot 10^{-S} \in \mathbb{Q}$.
- $\mathsf{Map}\langle \tau_K, \tau_V, N \rangle$ ($N \in \mathbb{N}_{>0}$) is the sort of finite partial maps modeling `BoundedMap<K, V, N>` with key sort $\tau_K$, value sort $\tau_V$, and compile-time capacity $N$.
- $\mathsf{ADT}_T$ ranges over finite, non-recursive or well-founded algebraic data types (including products/structs, tagged sums/enums, $\mathsf{Option}\langle \tau \rangle$, and $\mathsf{Outcome}\langle \tau_O, \tau_E \rangle$) declared in the `M0-ANF` module signature, each with a finite ordered list of constructors $\mathsf{Ctors}(T) = (C_0, C_1, \dots, C_{k-1})$ where constructor $C_j$ has arity $a_j \ge 0$ and parameter sorts $(\tau_{j,1}, \dots, \tau_{j,a_j})$.

#### 1.1.2 Function Symbols $\mathcal{F}$ and Predicate Symbols $\mathcal{P}$

| Theory Fragment | Symbol | Signature | Intended Mathematical Meaning |
| :--- | :--- | :--- | :--- |
| **Core / Equality** | $\top, \bot$ | $\to \mathsf{Bool}$ | Boolean truth and falsity |
| | $\neg$ | $\mathsf{Bool} \to \mathsf{Bool}$ | Logical negation |
| | $\land, \lor, \implies$ | $\mathsf{Bool} \times \mathsf{Bool} \to \mathsf{Bool}$ | Propositional connectives |
| | $\mathsf{ite}_\tau$ | $\mathsf{Bool} \times \tau \times \tau \to \tau$ | Deterministic branch selection |
| | $=_\tau$ | $\tau \times \tau \to \mathsf{Bool}$ | Mathematical equality on sort $\tau$ |
| **Integer Arithmetic ($\mathbb{Z}$)** | $c \in \mathbb{Z}$ | $\to \mathsf{Int}$ | Exact integer constants |
| | $+, -, \cdot$ | $\mathsf{Int} \times \mathsf{Int} \to \mathsf{Int}$ | Exact addition, subtraction, multiplication in $\mathbb{Z}$ |
| | $\le, <$ | $\mathsf{Int} \times \mathsf{Int} \to \mathsf{Bool}$ | Standard total order on $\mathbb{Z}$ |
| | $\mathsf{ediv}, \mathsf{erem}$ | $\mathsf{Int} \times \mathsf{Int} \to \mathsf{Int}$ | Euclidean division/remainder ($b > 0 \implies a = b \cdot q + r \land 0 \le r < b$) |
| **Fixed-Scale `Decimal<S>`** | $\mathsf{unscale}_S$ | $\mathsf{Dec}_S \to \mathsf{Int}$ | Bijection to underlying scaled integer $z \in \mathbb{Z}$ |
| | $\mathsf{dec}_S$ | $\mathsf{Int} \to \mathsf{Dec}_S$ | Inverse injection ($\mathsf{unscale}_S(\mathsf{dec}_S(z)) = z$) |
| | $\oplus_S, \ominus_S$ | $\mathsf{Dec}_S \times \mathsf{Dec}_S \to \mathsf{Dec}_S$ | Exact same-scale add/sub: $\mathsf{unscale}_S(x \oplus_S y) = \mathsf{unscale}_S(x) + \mathsf{unscale}_S(y)$ |
| | $\mathsf{qmul}_{S_1, S_2 \to S_3}^{\text{rm}}$ | $\mathsf{Dec}_{S_1} \times \mathsf{Dec}_{S_2} \to \mathsf{Dec}_{S_3}$ | Single-rounding quantized multiply via exact $\mathbb{Z}$ Euclidean/half-even bounds |
| | $\mathsf{qdiv}_{S_1, S_2 \to S_3}^{\text{rm}}$ | $\mathsf{Dec}_{S_1} \times \mathsf{Dec}_{S_2} \to \mathsf{Dec}_{S_3}$ | Single-rounding quantized divide ($y \neq 0$) via exact $\mathbb{Z}$ bounds |
| **Finite Maps (`BoundedMap`)** | $\mathsf{empty}_M$ | $\to \mathsf{Map}\langle \tau_K, \tau_V, N \rangle$ | Empty finite map |
| | $\mathsf{sel}$ | $\mathsf{Map}\langle \tau_K, \tau_V, N \rangle \times \tau_K \to \mathsf{Option}\langle \tau_V \rangle$ | Key lookup returning $\mathsf{Some}(v)$ or $\mathsf{None}$ |
| | $\mathsf{upd}$ | $\mathsf{Map}\langle \tau_K, \tau_V, N \rangle \times \tau_K \times \tau_V \to \mathsf{Map}\langle \tau_K, \tau_V, N \rangle$ | Pure functional key-value update (valid under capacity guard) |
| | $\mathsf{del}$ | $\mathsf{Map}\langle \tau_K, \tau_V, N \rangle \times \tau_K \to \mathsf{Map}\langle \tau_K, \tau_V, N \rangle$ | Pure functional key deletion |
| | $\mathsf{len}_M$ | $\mathsf{Map}\langle \tau_K, \tau_V, N \rangle \to \mathsf{Int}$ | Cardinality $|\mathsf{dom}(m)| \in [0, N]$ |
| **Algebraic Data Types** | $C_j$ | $\tau_{j,1} \times \dots \times \tau_{j,a_j} \to \mathsf{ADT}_T$ | Constructor injection |
| | $\pi_{j,r}$ | $\mathsf{ADT}_T \to \tau_{j,r}$ | Field projection for constructor $C_j$, field $r \in \{1..a_j\}$ |
| | $\mathsf{is}_{C_j}$ | $\mathsf{ADT}_T \to \mathsf{Bool}$ | Discriminant tester ($\mathsf{is}_{C_j}(x) \iff \exists \bar{y}.\, x = C_j(\bar{y})$) |
| **State / Frame Operators** | $\mathsf{apply}$ | $\tau_S \times \tau_\Delta \to \tau_S$ | Pure state transition application for `core_m0` |
| | $\mathsf{undo}$ | $\tau_S \times \tau_L \to \tau_S$ | `step_in_place` rollback operator (`SlabUndoInv`) |
| | $\mathsf{rank}$ | $\tau_S \to \mathsf{Int}$ | Well-founded nonnegative measure function for induction |

### 1.2 Standard Mathematical Interpretation $\mathcal{M}_{\text{std}}$

We fix the **standard mathematical structure** $\mathcal{M}_{\text{std}}$ interpreting $\Sigma_{\text{W2}}$:

1. **Sort Domains:**
   - $\llbracket \mathsf{Bool} \rrbracket = \{\mathbf{true}, \mathbf{false}\}$.
   - $\llbracket \mathsf{Int} \rrbracket = \mathbb{Z}$.
   - $\llbracket \mathsf{Int}^s_w \rrbracket = \mathbb{Z}$ (with well-typed `M0-ANF` values constrained by the explicit range predicate $\mathsf{min}(s,w) \le x \le \mathsf{max}(s,w)$ emitted into $\mathcal{A}_{\text{VC}}$).
   - $\llbracket \mathsf{Dec}_S \rrbracket = \mathbb{Z}$ via the isomorphism $\mathsf{unscale}_S(x) = x$, where $x \in \mathbb{Z}$ represents the exact rational $x / 10^S \in \mathbb{Q}$.
   - $\llbracket \mathsf{Map}\langle \tau_K, \tau_V, N \rangle \rrbracket = \{ f : \llbracket \tau_K \rrbracket \rightharpoonup \llbracket \tau_V \rrbracket \mid |\mathsf{dom}(f)| \le N \}$, i.e., partial functions with finite domain of size at most $N$.
   - $\llbracket \mathsf{ADT}_T \rrbracket$ is the **initial term algebra** (freely generated inductive data type) over $\mathsf{Ctors}(T)$:
     $$\llbracket \mathsf{ADT}_T \rrbracket = \bigsqcup_{j=0}^{k-1} \left( \{j\} \times \prod_{r=1}^{a_j} \llbracket \tau_{j,r} \rrbracket \right)$$
     which satisfies constructor injectivity and disjointness identically by set-theoretic tagged-union construction.

2. **Term Valuation and Satisfaction:**
   Given a well-sorted variable valuation $\rho : \mathsf{Var} \to \bigcup_{\tau \in \mathcal{S}} \llbracket \tau \rrbracket$ with $\rho(x) \in \llbracket \mathsf{sort}(x) \rrbracket$, the denotation $\llbracket t \rrbracket_\rho$ is defined by standard structural recursion on $t$.
   - A **literal** $\ell$ is either an atomic formula $A$ (a term of sort $\mathsf{Bool}$) or its negation $\neg A$. We write $\bar{\ell}$ for the complement of $\ell$ ($\bar{A} = \neg A$, $\overline{\neg A} = A$).
   - A **clause** $C = [\ell_1, \dots, \ell_k]$ ($k \ge 0$) denotes the disjunction $\bigvee_{r=1}^k \ell_r$; the empty clause $[]$ denotes $\bot$ (always $\mathbf{false}$).
   - Satisfaction $\mathcal{M}_{\text{std}}, \rho \models C$ holds iff $\exists r \in \{1, \dots, k\}$ such that $\llbracket \ell_r \rrbracket_\rho = \mathbf{true}$.
   - Semantic entailment $\Gamma \models \varphi$ holds iff for every well-sorted valuation $\rho$, $(\forall \psi \in \Gamma,\, \mathcal{M}_{\text{std}}, \rho \models \psi) \implies \mathcal{M}_{\text{std}}, \rho \models \varphi$.
   - Validity $\mathcal{M}_{\text{std}} \models \varphi$ holds iff $\emptyset \models \varphi$.

### 1.3 Hash-Consed DAG Representation $G = (V, E)$ & Byte-Offset Acyclicity

A `GFC1 v2` certificate encodes two flat, sequential, **hash-consed Directed Acyclic Graphs** in a single binary stream:
1. The **Term DAG** $G_T = (V_T, E_T)$ with vertex set $V_T = \{0, 1, \dots, |V_T|-1\}$.
2. The **Proof DAG** $G_P = (V_P, E_P)$ with vertex set $V_P = \{0, 1, \dots, |V_P|-1\}$.

#### Definition 1.1 (Canonical Hash-Consed Term Table)
Each term vertex $v \in V_T$ is a record $(\mathsf{op}_T(v), \mathsf{sort}(v), \mathsf{imm}(v), \mathsf{args}(v))$ where $\mathsf{args}(v) = (u_1, \dots, u_k) \in V_T^k$. During the single-pass decode of $G_T$, Wall 2 maintains a canonical structural index (or verifies strictly increasing canonical ordering / deduplication):
$$\forall v_1, v_2 \in V_T:\quad \big(\mathsf{op}_T(v_1) = \mathsf{op}_T(v_2) \land \mathsf{sort}(v_1) = \mathsf{sort}(v_2) \land \mathsf{imm}(v_1) = \mathsf{imm}(v_2) \land \mathsf{args}(v_1) = \mathsf{args}(v_2)\big) \implies v_1 = v_2.$$
Consequently, syntactic term equality $t_1 \equiv t_2$ is decided in **$O(1)$ time** by comparing 32-bit node indices ($\mathsf{id}(t_1) = \mathsf{id}(t_2)$), eliminating recursive structural tree comparisons from the TCB.

#### Definition 1.2 (Byte-Offset Topological Ordering Invariant)
Let $\mathsf{off}(v) \in \mathbb{N}$ denote the starting byte offset of node $v$ in the `GFC1 v2` stream. Because nodes are serialized strictly in index order $0, 1, \dots, n-1$ and each node occupies at least $b_{\min} \ge 2$ bytes:
$$u < v \iff \mathsf{off}(u) < \mathsf{off}(v).$$
The decoder enforces the **Strict Backward-Reference Invariant** on every edge $(u \to v)$:
- For every term edge $(u \to v) \in E_T$ (i.e., $u \in \mathsf{args}(v)$): **$u < v$** (equivalently $\mathsf{off}(u) < \mathsf{off}(v)$).
- For every proof premise edge $(u \to v) \in E_P$ (i.e., $u \in \mathsf{prem}(v)$): **$u < v$** (equivalently $\mathsf{off}(u) < \mathsf{off}(v)$).
- For every term reference $t$ appearing in proof step $v \in V_P$: **$0 \le t < |V_T|$**.

#### Lemma L1 (Strict Acyclicity by Byte Offset)
*If a decoded graph $G = (V, E)$ with $V = \{0, \dots, n-1\}$ satisfies $u < v$ for every directed edge $(u \to v) \in E$, then $G$ is strictly acyclic (a DAG) and $(0, 1, \dots, n-1)$ is a valid topological ordering of $G$. Verification of this property requires $O(1)$ time per edge and $O(1)$ auxiliary space (zero DFS, zero visited arrays, zero recursion).*

**Proof.** Suppose for contradiction that $G$ contains a directed cycle $v_0 \to v_1 \to \dots \to v_m = v_0$ with $m \ge 1$. By the invariant applied to each edge $(v_r \to v_{r+1}) \in E$, we obtain $v_0 < v_1 < \dots < v_m = v_0$. By transitivity and irreflexivity of $<$ on $\mathbb{N}$, $v_0 < v_0$, contradiction. Moreover, since every edge goes from a smaller index to a larger index, the identity sequence $(0, 1, \dots, n-1)$ is a topological sort. Checking $u < v$ on stream decode requires a single unsigned integer comparison per edge. $\square$

#### Lemma L2 (Single-Pass Well-Sortedness of $G_T$)
*Scanning $v = 0, 1, \dots, |V_T|-1$ in order and checking that the argument sorts $(\mathsf{sort}(u_1), \dots, \mathsf{sort}(u_k))$ match the signature of $\mathsf{op}_T(v)$ decides well-sortedness of the entire Term DAG in $O(|V_T| + |E_T|)$ time with zero recursion.*

**Proof.** By Lemma L1, when scanning node $v$, every child $u_r \in \mathsf{args}(v)$ satisfies $u_r < v$ and has already been validated and assigned its unique sort $\mathsf{sort}(u_r) \in \mathcal{S}$ in the flat array $S_T[0..|V_T|-1]$. Checking the signature of $\mathsf{op}_T(v)$ is a constant-time lookup per child. $\square$

---

## 2. Exact Operational Semantics of All `GFC1 v2` Proof Opcodes

### 2.1 Binary Envelope & Unified Wire-to-Calculus Opcode Registry

A `GFC1 v2` certificate consists of a fixed-size little-endian header followed by the flat Term DAG $G_T$ and the flat Proof DAG $G_P$:

| Offset | Field | Type | Semantics & Verification Rule |
| :--- | :--- | :--- | :--- |
| `0x00` | `magic` | `[u8; 4]` | Must equal ASCII `"GFC1"` (`0x47, 0x46, 0x43, 0x31`) |
| `0x04` | `version` | `u16` LE | Must equal `2` (`GFC1 v2`) |
| `0x06` | `flags` | `u16` LE | Bit 0: `FLAG_ALLOW_DEV_HOLES` (MUST be `0` under `--strict`/`--release`); Bits 1..15 MUST be `0` (fail-closed) |
| `0x08` | `ast_fn_sha256` | `[u8; 32]` | Domain-separated SHA-256 of canonical `M0-ANF` function AST (§5.2) |
| `0x28` | `vc_sha256` | `[u8; 32]` | Domain-separated SHA-256 of canonical extracted VC clauses $\mathcal{A}_{\text{VC}}$ (§5.2) |
| `0x48` | `term_count` | `u32` LE | $|V_T|$; must satisfy $|V_T| \cdot b_T \le |B| - H_{\text{hdr}}$ |
| `0x4C` | `step_count` | `u32` LE | $|V_P|$; must satisfy $|V_P| \ge 1$ and $|V_P| \cdot b_P \le |B| - H_{\text{hdr}}$ |
| `0x50` | `terms` | byte stream | $|V_T|$ hash-consed term nodes ($u < v$ enforced) |
| `...` | `steps` | byte stream | $|V_P|$ proof step nodes ($u < v$ enforced; final node $|V_P|-1$ is `QED`) |

#### Unified Wire-to-Calculus Opcode Correspondence (Universe Closure #1 SSOT)

Every byte in `0x00..0xFF` has a total, deterministic classification. Unknown or reserved opcodes unconditionally fail closed with `E-TCB-UNKNOWN-OPCODE`:

| Wire Byte | SSOT Opcode Name | Formal Calculus Rule(s) (§2.3) | Status in `--strict` |
| :--- | :--- | :--- | :--- |
| `0x01` | `Input` | `Assume` (negated-VC premise import) | Enabled |
| `0x02` | `Rup` | `Resolution` (binary resolution & RUP chain) | Enabled |
| `0x03` | `EqChain` | `Refl`, `Symm`, `Trans`, `Cong` (tagged sub-steps, zero union-find) | Enabled |
| `0x04` | `AdtInj` | `AdtInject` (constructor injectivity) | Enabled |
| `0x05` | `AdtDisj` | `AdtDisjoint` (constructor disjointness) | Enabled |
| `0x06` | `Farkas` | `Farkas` (checked `I256` linear $\mathbb{Z}$ / `Decimal<S>` conflict) | Enabled |
| `0x07` | `SliceLen` | Ground axiom $\mathsf{len}(s) \ge 0$ | Enabled |
| `0x08` | `EuclidScale` | Ground Euclidean division/decimal quantization axiom | Enabled |
| `0x09` | `NonNegMul` | Ground monotonicity axiom $a \ge 0 \land b \ge 0 \implies a \cdot b \ge 0$ | Enabled |
| `0x0A` | `PolyCone` | Exact `BigInt` polynomial cone combination (M25 nonlinear) | Enabled |
| `0x0B` | `IntervalCert` | `IntervalCert` (exact `BigRat` interval enclosure) | Enabled |
| `0x0C..0x0F` | `RESERVED_FAIL_CLOSED` | — | **Unconditional Reject** |
| `0x10` | `OptExhaust` | Ground `Option` exhaustiveness: $x = \mathsf{None} \lor x = \mathsf{Some}(\pi_{\mathsf{Some},1}(x))$ | Enabled |
| `0x11` | `CollBounds` | Ground collection capacity bound: $0 \le \mathsf{len}_M(m) \le N$ | Enabled |
| `0x12` | `MapEmpty` | Ground empty map: $\mathsf{sel}(\mathsf{empty}_M, k) = \mathsf{None} \land \mathsf{len}_M(\mathsf{empty}_M) = 0$ | Enabled |
| `0x13` | `MapRoW` | `MapSelectSame` & `MapSelectDiff` (McCarthy read-over-write) | Enabled |
| `0x14` | `MapDel` | Ground map deletion axioms (same-key $\mathsf{None}$, diff-key preserved) | Enabled |
| `0x15` | `MapDelta` | Ground map cardinality delta on $\mathsf{upd}$ / $\mathsf{del}$ | Enabled |
| `0x16..0x18` | `SetAx`, `VecPushPop`, `VecSet` | Ground `BoundedSet` / `BoundedVec` axioms | Enabled |
| `0x19` | `SlabUndoInv` | `FrameRule` (disjoint-footprint state framing & in-place undo) | Enabled |
| `0x1A..0x1F` | `RESERVED_FAIL_CLOSED` | — | **Unconditional Reject** |
| `0xFF` | `DevHole` | Unproven development hole (only with `FLAG_ALLOW_DEV_HOLES` in `--dev`) | **Unconditional Reject** |
| `0x00, 0x20..0xFE` | Unassigned | — | **Unconditional Reject** (`E-TCB-UNKNOWN-OPCODE`) |

*(Note: Structural/well-founded `InductionStep` and terminal `QED` are first-class proof-calculus judgments: `InductionStep` is encoded as a structured VC-obligation closure over base and inductive-step sub-proofs verified by the kernel's `InductionStep` rule, and `QED` is the mandatory terminal judgment at $v = |V_P|-1$ asserting $\Phi[u] = \bot$ and closing the verification envelope.)*

### 2.2 Checker State & Verification Judgment

Let $\mathcal{A}_{\text{VC}} = \{A_0, A_1, \dots, A_{p-1}\}$ be the finite, canonically ordered set of clauses obtained by Wall 2's deterministic CNF extraction of $\neg \mathrm{VC}$ from the `M0-ANF` function body and its `spec` clauses.

During the linear scan of $G_P$, Wall 2 maintains a flat table $\Phi[0..|V_P|-1]$ where each entry $\Phi[i]$ stores the **derived clause** (a finite sequence of literals over $V_T$) verified at node $i$.

For each proof node $v \in \{0, \dots, |V_P|-1\}$, the total transition function
$$\mathsf{check}(v) \;\in\; \mathsf{Clause}(V_T) \cup \{\mathsf{Reject}\}$$
evaluates strictly using $\mathcal{A}_{\text{VC}}$, the validated Term DAG $G_T$, and previously derived entries $\{\Phi[u] \mid u \in \mathsf{prem}(v),\; u < v\}$. If $\mathsf{check}(v) = \mathsf{Reject}$ for any $v$, $\mathsf{Wall2.verify}$ immediately halts and returns $\mathsf{Reject}$.

---

### 2.3 Formal Operational Semantics of Every Proof Opcode

Below we specify the exact **Premises**, **Decidable Precondition $\mathsf{Pre}(v)$**, **Derived Formula $\mathsf{check}(v)$**, and **Local Soundness Obligation** for every opcode in the calculus.

---

#### 1. `Assume` (Wire `0x01 Input`)
- **Parameters:** Hypothesis index $h \in \mathbb{N}$ (no DAG premises: $\mathsf{prem}(v) = \emptyset$).
- **Precondition $\mathsf{Pre}(v)$:** $0 \le h < |\mathcal{A}_{\text{VC}}|$.
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; A_h \in \mathcal{A}_{\text{VC}}$$
- **Inference Rule:**
  $$\frac{A_h \in \mathcal{A}_{\text{VC}}}{\vdash A_h}\;(\textsc{Assume})$$
- **Local Soundness:** Trivially $\mathcal{A}_{\text{VC}} \models A_h$ since $A_h \in \mathcal{A}_{\text{VC}}$.

---

#### 2. `Refl` (Wire `0x03 EqChain`, sub-tag `REFL`)
- **Parameters:** Term index $t \in V_T$ ($\mathsf{prem}(v) = \emptyset$).
- **Precondition $\mathsf{Pre}(v)$:** $0 \le t < |V_T|$ with $\mathsf{sort}(t) = \tau \in \mathcal{S}$.
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; [t =_\tau t]$$
- **Inference Rule:**
  $$\frac{t \in V_T \quad \mathsf{sort}(t) = \tau}{\vdash t =_\tau t}\;(\textsc{Refl})$$
- **Local Soundness:** For every valuation $\rho$, $\llbracket t \rrbracket_\rho = \llbracket t \rrbracket_\rho$ holds identically in $\mathcal{M}_{\text{std}}$.

---

#### 3. `Symm` (Wire `0x03 EqChain`, sub-tag `SYMM`)
- **Parameters:** Premise node $u \in V_P$.
- **Precondition $\mathsf{Pre}(v)$:** $u < v$ and $\Phi[u]$ is the unit equality clause $[t_1 =_\tau t_2]$.
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; [t_2 =_\tau t_1]$$
- **Inference Rule:**
  $$\frac{u : (t_1 =_\tau t_2) \quad u < v}{\vdash t_2 =_\tau t_1}\;(\textsc{Symm})$$
- **Local Soundness:** Equality in $\mathcal{M}_{\text{std}}$ is symmetric: $\llbracket t_1 \rrbracket_\rho = \llbracket t_2 \rrbracket_\rho \implies \llbracket t_2 \rrbracket_\rho = \llbracket t_1 \rrbracket_\rho$.

---

#### 4. `Trans` (Wire `0x03 EqChain`, sub-tag `TRANS`)
- **Parameters:** Premise nodes $u_1, u_2 \in V_P$.
- **Precondition $\mathsf{Pre}(v)$:** $u_1 < v$, $u_2 < v$, $\Phi[u_1] = [t_1 =_\tau t_2]$, $\Phi[u_2] = [t_2' =_\tau t_3]$, and $t_2 = t_2'$ (checked in $O(1)$ by hash-consed node ID equality).
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; [t_1 =_\tau t_3]$$
- **Inference Rule:**
  $$\frac{u_1 : (t_1 =_\tau t_2) \quad u_2 : (t_2 =_\tau t_3) \quad u_1, u_2 < v}{\vdash t_1 =_\tau t_3}\;(\textsc{Trans})$$
- **Local Soundness:** Equality in $\mathcal{M}_{\text{std}}$ is transitive.

---

#### 5. `Cong` (Wire `0x03 EqChain`, sub-tag `CONG`)
- **Parameters:** Target terms $s, t \in V_T$ and premise nodes $u_1, \dots, u_k \in V_P$.
- **Precondition $\mathsf{Pre}(v)$:**
  1. $s = f(a_1, \dots, a_k)$ and $t = f(b_1, \dots, b_k)$ share the exact same function or predicate symbol $f$ of arity $k$ and identical result sort $\tau$;
  2. For each $r \in \{1, \dots, k\}$, either $a_r = b_r$ (identical hash-consed ID, requiring no premise) or $u_r < v$ and $\Phi[u_r] = [a_r =_{\tau_r} b_r]$ (or $[b_r =_{\tau_r} a_r]$).
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; \begin{cases} [f(a_1, \dots, a_k) =_\tau f(b_1, \dots, b_k)] & \text{if } f \in \mathcal{F} \\ [\neg f(a_1, \dots, a_k),\; f(b_1, \dots, b_k)] & \text{if } f \in \mathcal{P} \text{ (predicate congruence)} \end{cases}$$
- **Inference Rule:**
  $$\frac{u_1 : (a_1 = b_1) \quad \cdots \quad u_k : (a_k = b_k) \quad u_1,\dots,u_k < v}{\vdash f(a_1, \dots, a_k) =_\tau f(b_1, \dots, b_k)}\;(\textsc{Cong})$$
- **Local Soundness:** Every function/predicate interpretation $\llbracket f \rrbracket$ in $\mathcal{M}_{\text{std}}$ is a well-defined mathematical function on $\prod \llbracket \tau_r \rrbracket$, so $\forall r.\, \llbracket a_r \rrbracket_\rho = \llbracket b_r \rrbracket_\rho \implies \llbracket f(\bar{a}) \rrbracket_\rho = \llbracket f(\bar{b}) \rrbracket_\rho$.
- **Wire Packing Note (`0x03 EqChain`):** On the wire, `EqChain` may chain a finite sequence of $m$ elementary `Refl`/`Symm`/`Trans`/`Cong` sub-steps deriving a clause $[\neg e_1, \dots, \neg e_q, s =_\tau t]$ (or $[\neg e_1, \dots, \neg e_q, \neg(s =_\tau t)]$ when paired with a disequality premise). Because each sub-step is verified strictly left-to-right against the explicit witness edges, **no union-find or congruence-closure data structure exists in Wall 2**.

---

#### 6. `Resolution` (Wire `0x02 Rup` — Binary Resolution & RUP Chain)
- **Parameters:** Target clause $C = [\ell_1, \dots, \ell_m]$ over $V_T$ and ordered hint list $H = (u_1, \dots, u_r)$ with $u_j \in V_P$.
- **Precondition $\mathsf{Pre}(v)$:**
  1. $\forall j \in \{1, \dots, r\},\; u_j < v$;
  2. **Deterministic Reverse Unit Propagation (RUP) Check:** Initialize the partial literal assignment $M_0 := \{\bar{\ell}_1, \dots, \bar{\ell}_m\}$ (falsifying every literal of $C$). For $j = 1, \dots, r$:
     - Inspect clause $\Phi[u_j]$ under $M_{j-1}$:
     - If $j < r$, $\Phi[u_j]$ MUST be **unit** under $M_{j-1}$: exactly one literal $p_j \in \Phi[u_j]$ is unassigned (neither $p_j \in M_{j-1}$ nor $\bar{p}_j \in M_{j-1}$), and every other literal $q \in \Phi[u_j] \setminus \{p_j\}$ satisfies $\bar{q} \in M_{j-1}$. Set $M_j := M_{j-1} \cup \{p_j\}$.
     - If $j = r$, $\Phi[u_r]$ MUST be **falsified** under $M_{r-1}$: every literal $q \in \Phi[u_r]$ satisfies $\bar{q} \in M_{r-1}$.
  *(Special Case — Binary Resolution:* For $r = 2$, $\Phi[u_1] = C_1 \lor p$, $\Phi[u_2] = C_2 \lor \bar{p}$, and $C = C_1 \lor C_2$: $M_0 = \overline{C_1} \cup \overline{C_2}$ makes $\Phi[u_1]$ unit on $p$, giving $M_1 = M_0 \cup \{p\}$, which falsifies $\Phi[u_2]$. Thus RUP strictly subsumes binary resolution in $O(\sum_{j=1}^r |\Phi[u_j]|)$ time.)*
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; C$$
- **Inference Rule:**
  $$\frac{u_1 : \Phi[u_1] \quad \cdots \quad u_r : \Phi[u_r] \quad \big(\bigwedge_{j=1}^r \Phi[u_j] \land \neg C \;\vdash_{\text{UP}}\; \bot\big) \quad u_j < v}{\vdash C}\;(\textsc{Resolution / RUP})$$
- **Local Soundness:** Let $\rho$ satisfy $\Phi[u_1], \dots, \Phi[u_r]$, and suppose for contradiction $\mathcal{M}_{\text{std}}, \rho \not\models C$. Then $\rho$ satisfies every literal in $M_0$. By induction on $j \in \{1, \dots, r-1\}$, since $\rho \models \Phi[u_j]$ and $\rho$ falsifies all literals in $\Phi[u_j] \setminus \{p_j\}$, $\rho$ must satisfy $p_j$; hence $\rho$ satisfies $M_j$. At $j = r$, $\rho$ satisfies $M_{r-1}$ which falsifies every literal in $\Phi[u_r]$, contradicting $\rho \models \Phi[u_r]$. Therefore $\mathcal{M}_{\text{std}}, \rho \models C$.

---

#### 7. `Farkas` (Wire `0x06 Farkas` — Checked `I256` Linear Arithmetic Certificate)
- **Parameters:** A finite list of $k \ge 1$ pairs $((u_1, c_1), \dots, (u_k, c_k))$ where each $u_i \in V_P$ (or a literal $\ell_i$ negated into the derived conflict clause) and each multiplier $c_i \in \mathbb{Z}_{\ge 0}$ is encoded as a non-negative signed 256-bit integer (`I256`).
- **Canonical Linear Normal Form:** Every linear inequality literal $\ell_i$ over $\mathsf{Int}$ or $\mathsf{Dec}_S$ (via $\mathsf{unscale}_S$, with mixed scales aligned by exact multiplication by $10^{\max S - S_i}$) is normalized deterministically into the exact integer form:
  $$\mathrm{ineq}_i \;:\; \sum_{x \in \mathcal{X}} a_{i,x} \cdot x + b_i \;\le\; 0 \qquad (a_{i,x}, b_i \in \mathbb{Z})$$
  using the exact $\mathbb{Z}$-equivalences:
  - $t_1 < t_2 \iff (t_1 - t_2) + 1 \le 0$ (integrality of $\mathbb{Z}$!),
  - $\neg(t_1 \le t_2) \iff (t_2 - t_1) + 1 \le 0$,
  - $\neg(t_1 < t_2) \iff t_2 - t_1 \le 0$,
  - $t_1 = t_2$ may be used in either direction ($t_1 - t_2 \le 0$ or $t_2 - t_1 \le 0$).
- **Precondition $\mathsf{Pre}(v)$:**
  1. For every $i \in \{1, \dots, k\}$: $c_i \ge 0$ (and if $u_i$ is a premise reference, $u_i < v$ and $\Phi[u_i] = [\mathrm{ineq}_i]$);
  2. Using **checked `I256` arithmetic** ($\mathsf{checked\_mul}, \mathsf{checked\_add}$ over $[-2^{255}, 2^{255}-1]$ with **zero overflow allowed**—any overflow immediately returns $\mathsf{Reject}$):
     - **Variable Cancellation:** For every variable/alien-term $x \in \mathcal{X}$,
       $$\sum_{i=1}^k c_i \cdot a_{i,x} \;=\; 0$$
     - **Strict Constant Contradiction:**
       $$B \;=\; \sum_{i=1}^k c_i \cdot b_i \;>\; 0 \quad (\text{deriving } 0 < B \le 0,\text{ i.e., } 0 < 0 \equiv \bot).$$
- **Derived Formula:**
  - **Unit-Premise Form:** $\mathsf{check}(v) = []$ (the empty clause $\bot$), when each $\mathrm{ineq}_i$ is supplied by premise node $u_i < v$.
  - **Conflict-Clause Form:** $\mathsf{check}(v) = [\neg \mathrm{ineq}_1, \dots, \neg \mathrm{ineq}_k]$ (tautological theory lemma, with $\mathsf{prem}(v) = \emptyset$).
- **Inference Rule:**
  $$\frac{u_1 : (\mathbf{a}_1 \cdot \mathbf{x} + b_1 \le 0) \;\cdots\; u_k : (\mathbf{a}_k \cdot \mathbf{x} + b_k \le 0) \quad \forall i.\, c_i \ge 0 \quad \sum c_i \mathbf{a}_i = \mathbf{0} \quad \sum c_i b_i > 0}{\vdash \bot \quad (\text{or } \vdash \bigvee_{i=1}^k \neg \mathrm{ineq}_i)}\;(\textsc{Farkas})$$

#### Lemma L3 ($\mathbb{Z}$-Homomorphism of Checked `I256` Arithmetic)
*Let $\mathsf{I256} = [-2^{255}, 2^{255}-1] \subset \mathbb{Z}$. For any finite sequence of checked operations $\mathsf{checked\_add}$, $\mathsf{checked\_sub}$, and $\mathsf{checked\_mul}$ on inputs in $\mathsf{I256}$, if no operation raises an overflow error, then the resulting machine value equals the exact unbounded mathematical value in $\mathbb{Z}$.*

**Proof.** By induction on the number of arithmetic operations: each checked primitive returns $\mathsf{Some}(z)$ iff the exact mathematical result $z \in \mathbb{Z}$ lies in $[-2^{255}, 2^{255}-1]$, and returns $\mathsf{None}$ (causing immediate $\mathsf{Reject}$) otherwise. Hence the inclusion $\iota : \mathsf{I256} \hookrightarrow \mathbb{Z}$ is an exact partial ring homomorphism on all accepted executions. $\square$

- **Local Soundness of `Farkas`:** Suppose $\rho$ satisfies every $\mathrm{ineq}_i$: $\mathbf{a}_i \cdot \rho(\mathbf{x}) + b_i \le 0$ in $\mathbb{Z}$. Since $c_i \in \mathbb{Z}_{\ge 0}$, multiplying each inequality by $c_i$ preserves $\le$, and summing in $\mathbb{Z}$ gives:
  $$\left(\sum_{i=1}^k c_i \mathbf{a}_i\right) \cdot \rho(\mathbf{x}) + \sum_{i=1}^k c_i b_i \;\le\; 0.$$
  By Lemma L3 and $\mathsf{Pre}(v)$, the left-hand side equals $\mathbf{0} \cdot \rho(\mathbf{x}) + B = B > 0$, yielding $0 < B \le 0$, contradiction. Thus no valuation $\rho$ satisfies $\bigwedge_{i=1}^k \mathrm{ineq}_i$. $\square$

---

#### 8. `IntervalCert` (Wire `0x0B IntervalCert` — Exact `BigRat` Interval Enclosure)
- **Parameters:** Target arithmetic term $e \in V_T$ (built from variables/subterms $x_1, \dots, x_m$ and operations $+, -, \cdot, /$), premise nodes $u_1, \dots, u_m \in V_P$ supplying rational/integer bounds $L_j \le x_j \le U_j$ ($L_j, U_j \in \mathbb{Q}$, $L_j \le U_j$), and target bound literal $\ell_{\text{goal}}$ of the form $L^* \le e \le U^*$ (or conflict $\neg(e < L^*)$ / $\neg(e > U^*)$).
- **Precondition $\mathsf{Pre}(v)$:**
  1. $\forall j \in \{1, \dots, m\},\; u_j < v$ and $\Phi[u_j]$ proves $L_j \le x_j \le U_j$ (as exact `BigRat` fractions $p/q$ with $q > 0$, $\gcd(|p|, q) = 1$);
  2. Wall 2 performs a single bottom-up pass over the sub-DAG of $e$ in $G_T$ using exact rational interval arithmetic (zero floating-point rounding!):
     - $[a,b] \oplus [c,d] = [a+c,\; b+d]$
     - $[a,b] \ominus [c,d] = [a-d,\; b-c]$
     - $[a,b] \otimes [c,d] = [\min(ac, ad, bc, bd),\; \max(ac, ad, bc, bd)]$
     - $[a,b] \oslash [c,d] = [a,b] \otimes [1/d,\; 1/c]$ **provided $0 \notin [c, d]$** (i.e., $d < 0$ or $c > 0$; otherwise immediate $\mathsf{Reject}$);
  3. Letting $[L_e, U_e]$ be the computed exact enclosure of $e$, verify $L^* \le L_e$ and $U_e \le U^*$ (in exact $\mathbb{Q}$).
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; [L^* \le e \land e \le U^*] \quad (\text{or unit bound } [L^* \le e] \text{ / } [e \le U^*])$$
- **Inference Rule:**
  $$\frac{u_1 : (L_1 \le x_1 \le U_1) \;\cdots\; u_m : (L_m \le x_m \le U_m) \quad \mathcal{I}_{\mathbb{Q}}(e, \overline{[L_j, U_j]}) = [L_e, U_e] \subseteq [L^*, U^*]}{\vdash L^* \le e \le U^*}\;(\textsc{IntervalCert})$$
- **Local Soundness:** By the Fundamental Theorem of Interval Arithmetic over the ordered field $\mathbb{Q}$ (and $\mathbb{Z} \subset \mathbb{Q}$), each exact rational interval operator $\diamond \in \{\oplus, \ominus, \otimes, \oslash\}$ satisfies the inclusion property: $x \in [a,b] \land y \in [c,d] \implies (x \mathbin{\mathrm{op}} y) \in [a,b] \diamond [c,d]$ (with $0 \notin [c,d]$ for division). By induction on the finite DAG height of $e$, $\llbracket e \rrbracket_\rho \in [L_e, U_e] \subseteq [L^*, U^*]$. $\square$

---

#### 9. `AdtInject` (Wire `0x04 AdtInj`) & `AdtDisjoint` (Wire `0x05 AdtDisj`)

##### 9a. `AdtInject` (`0x04 AdtInj`)
- **Parameters:** Premise node $u \in V_P$ and field index $r \in \mathbb{N}$.
- **Precondition $\mathsf{Pre}(v)$:** $u < v$, $\Phi[u] = [C_j(a_1, \dots, a_{a_j}) =_{\mathsf{ADT}_T} C_j(b_1, \dots, b_{a_j})]$ for the **same** constructor $C_j \in \mathsf{Ctors}(T)$, and $1 \le r \le a_j$.
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; [a_r =_{\tau_{j,r}} b_r]$$
- **Inference Rule:**
  $$\frac{u : \big(C_j(a_1, \dots, a_{a_j}) = C_j(b_1, \dots, b_{a_j})\big) \quad 1 \le r \le a_j \quad u < v}{\vdash a_r =_{\tau_{j,r}} b_r}\;(\textsc{AdtInject})$$
- **Local Soundness:** In the initial term algebra $\llbracket \mathsf{ADT}_T \rrbracket = \bigsqcup_j (\{j\} \times \prod_r \llbracket \tau_{j,r} \rrbracket)$, tuple equality $(j, \bar{a}) = (j, \bar{b})$ implies $a_r = b_r$ for every $r$.

##### 9b. `AdtDisjoint` (`0x05 AdtDisj`)
- **Parameters:** Two terms $t_1 = C_p(\bar{a})$ and $t_2 = C_q(\bar{b})$ in $V_T$ ($\mathsf{prem}(v) = \emptyset$).
- **Precondition $\mathsf{Pre}(v)$:** $t_1, t_2 \in V_T$ have the same sort $\mathsf{ADT}_T$ with distinct constructor tags $p \neq q$.
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; [\neg(C_p(\bar{a}) =_{\mathsf{ADT}_T} C_q(\bar{b}))]$$
- **Inference Rule:**
  $$\frac{C_p, C_q \in \mathsf{Ctors}(T) \quad p \neq q}{\vdash \neg(C_p(\bar{a}) =_{\mathsf{ADT}_T} C_q(\bar{b}))}\;(\textsc{AdtDisjoint})$$
- **Local Soundness:** In the disjoint union $\bigsqcup_j (\{j\} \times \prod_r \llbracket \tau_{j,r} \rrbracket)$, $(p, \bar{a}) \neq (q, \bar{b})$ whenever $p \neq q$.

---

#### 10. `MapSelectSame` & `MapSelectDiff` (Wire `0x13 MapRoW`)

##### 10a. `MapSelectSame` (`0x13 MapRoW`, sub-tag `SAME`)
- **Parameters:** Term $t = \mathsf{sel}(\mathsf{upd}(m, k, w), k') \in V_T$ ($\mathsf{prem}(v) = \emptyset$).
- **Precondition $\mathsf{Pre}(v)$:** $t \in V_T$ is well-sorted with $m : \mathsf{Map}\langle \tau_K, \tau_V, N \rangle$, $k, k' : \tau_K$, $w : \tau_V$, and **$k = k'$** (hash-consed ID equality).
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; [\mathsf{sel}(\mathsf{upd}(m, k, w), k) =_{\mathsf{Option}\langle \tau_V \rangle} \mathsf{Some}(w)]$$
- **Inference Rule:**
  $$\frac{\mathsf{sel}(\mathsf{upd}(m, k, w), k) \in V_T}{\vdash \mathsf{sel}(\mathsf{upd}(m, k, w), k) = \mathsf{Some}(w)}\;(\textsc{MapSelectSame})$$
- **Local Soundness:** Under the partial-function interpretation $\llbracket \mathsf{upd} \rrbracket(f, k, w) = f[k \mapsto w]$, evaluating $f[k \mapsto w]$ at $k$ yields $\mathsf{Some}(w)$ identically. *(Note: Capacity preservation $|\mathsf{dom}(f[k \mapsto w])| \le N$ is discharged separately by the `M0-ANF` capacity-guard VC using `0x11 CollBounds` and `0x15 MapDelta`.)*

##### 10b. `MapSelectDiff` (`0x13 MapRoW`, sub-tag `DIFF`)
- **Parameters:** Term $t = \mathsf{sel}(\mathsf{upd}(m, k_1, w), k_2) \in V_T$ ($\mathsf{prem}(v) = \emptyset$).
- **Precondition $\mathsf{Pre}(v)$:** $t \in V_T$ is well-sorted with $m : \mathsf{Map}\langle \tau_K, \tau_V, N \rangle$, $k_1, k_2 : \tau_K$, $w : \tau_V$.
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; [k_1 =_{\tau_K} k_2,\;\; \mathsf{sel}(\mathsf{upd}(m, k_1, w), k_2) =_{\mathsf{Option}\langle \tau_V \rangle} \mathsf{sel}(m, k_2)]$$
- **Inference Rule:**
  $$\frac{\mathsf{sel}(\mathsf{upd}(m, k_1, w), k_2) \in V_T}{\vdash (k_1 = k_2) \;\lor\; \big(\mathsf{sel}(\mathsf{upd}(m, k_1, w), k_2) = \mathsf{sel}(m, k_2)\big)}\;(\textsc{MapSelectDiff})$$
- **Local Soundness:** For any partial function $f$ and any keys $k_1, k_2$, either $\llbracket k_1 \rrbracket_\rho = \llbracket k_2 \rrbracket_\rho$ (first disjunct holds) or $\llbracket k_1 \rrbracket_\rho \neq \llbracket k_2 \rrbracket_\rho$, in which case $f[k_1 \mapsto w](k_2) = f(k_2)$ (second disjunct holds).

---

#### 11. `FrameRule` (Wire `0x19 SlabUndoInv` & Disjoint-Footprint State Framing)
- **Parameters:** State terms $s, s' \in V_T$ with $s' = \mathsf{apply}(s, \Delta)$, formula $P(s)$ over $V_T$, explicit syntactic modified footprint $\mathsf{Mod}(\Delta) \subseteq \mathsf{FieldPaths}$, and read footprint $\mathsf{Reads}(P) \subseteq \mathsf{FieldPaths}$ (or rollback pair $s_{\text{rb}} = \mathsf{undo}(\mathsf{apply}(s, \Delta), \log(\Delta))$).
- **Precondition $\mathsf{Pre}(v)$:**
  - **Disjoint-Footprint Mode:**
    1. Every field/key path accessed inside $P(s)$ belongs to $\mathsf{Reads}(P)$ (verified by single-pass scan over the sub-DAG of $P$);
    2. Every field/key path mutated by $\Delta$ in `M0-ANF` belongs to $\mathsf{Mod}(\Delta)$;
    3. Syntactic disjointness holds: $\mathsf{Reads}(P) \cap \mathsf{Mod}(\Delta) = \emptyset$ (for map keys $k_r \in \mathsf{Reads}(P), k_w \in \mathsf{Mod}(\Delta)$, accompanied by premise nodes $u_{r,w} < v$ proving $\neg(k_r = k_w)$).
  - **In-Place Undo Mode (`0x19 SlabUndoInv`):** For `step_in_place` rollback log $\log(\Delta) = [(p_1, v_1^{\text{old}}), \dots, (p_m, v_m^{\text{old}})]$ recording every pre-mutation value at each written slot $p_j \in \mathsf{Mod}(\Delta)$, verify LIFO inverse restoration $\mathsf{undo}(\mathsf{apply}(s, \Delta), \log(\Delta)) = s$.
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; \begin{cases} [\neg P(s),\; P(\mathsf{apply}(s, \Delta))] & \text{(Disjoint-Footprint Framing)} \\ [\mathsf{undo}(\mathsf{apply}(s, \Delta), \log(\Delta)) =_{\tau_S} s] & \text{(In-Place Undo Invariance)} \end{cases}$$
- **Inference Rule:**
  $$\frac{\mathsf{Reads}(P) \cap \mathsf{Mod}(\Delta) = \emptyset \quad \forall (k_r, k_w).\, u_{r,w} : (k_r \neq k_w)}{\vdash P(s) \implies P(\mathsf{apply}(s, \Delta))}\;(\textsc{FrameRule})$$
- **Local Soundness:** By definition of $\mathsf{apply}(s, \Delta)$ in `core_m0`, for every path $p \notin \mathsf{Mod}(\Delta)$, $\llbracket \mathsf{proj}_p(\mathsf{apply}(s, \Delta)) \rrbracket_\rho = \llbracket \mathsf{proj}_p(s) \rrbracket_\rho$. Since the truth value of $P(s)$ depends solely on $\{\mathsf{proj}_p(s) \mid p \in \mathsf{Reads}(P)\}$ and $\mathsf{Reads}(P) \cap \mathsf{Mod}(\Delta) = \emptyset$, $\mathcal{M}_{\text{std}}, \rho \models P(s) \iff \mathcal{M}_{\text{std}}, \rho \models P(\mathsf{apply}(s, \Delta))$. For `SlabUndoInv`, applying $\log(\Delta)$ in reverse order restores every mutated slot to its pre-state value while leaving all unmutated slots untouched, yielding exact state equality. $\square$

---

#### 12. `InductionStep` (Well-Founded Rank & State-Machine Induction Closure)
Wall 2 supports two mathematically equivalent forms of induction (`by induction` and `by rank`), both verified **without higher-order logic or quantifier instantiation** by checking two finite ground refutation obligations:

- **Parameters:** Induction kind $\kappa \in \{\mathsf{StateInv}, \mathsf{WellFoundedRank}\}$, invariant predicate $I(s)$ (with optional nonnegative integer rank term $r(s) : \mathsf{Int}$), base-case proof node $u_{\text{base}} \in V_P$, and inductive-step proof node $u_{\text{step}} \in V_P$ (plus descent proof node $u_{\text{desc}} \in V_P$ for `WellFoundedRank`).
- **Precondition $\mathsf{Pre}(v)$:**
  1. $u_{\text{base}} < v$ and $u_{\text{step}} < v$ (and $u_{\text{desc}} < v$ if $\kappa = \mathsf{WellFoundedRank}$);
  2. **For State-Machine Invariant Induction ($\kappa = \mathsf{StateInv}$):**
     - $u_{\text{base}}$ derives $\bot$ from $\mathcal{A}_{\text{init}} \cup \{\neg I(s_0)\}$ (proving $\mathsf{Init}(s_0) \implies I(s_0)$ for all initial states $s_0$);
     - $u_{\text{step}}$ derives $\bot$ from $\mathcal{A}_{\text{step}} \cup \{I(s), \neg I(s')\}$ where $s$ is a fresh skolemized arbitrary state symbol (appearing nowhere in $\mathcal{A}_{\text{init}}$) and $s' = \mathsf{step}(s, e)$ (proving $\forall s, e.\, I(s) \land \mathsf{Step}(s, e, s') \implies I(s')$).
  3. **For Well-Founded Rank Induction ($\kappa = \mathsf{WellFoundedRank}$):**
     - $u_{\text{desc}}$ proves nonnegativity $r(s) \ge 0$ for all domain elements $s$ and strict descent $r(s_{\text{sub}}) < r(s)$ on every recursive/sub-call edge (typically discharged by `Farkas`);
     - $u_{\text{base}}$ proves $r(s) = 0 \implies I(s)$;
     - $u_{\text{step}}$ proves $\big(r(s) > 0 \land \bigwedge_{c} (r(s_c) < r(s) \implies I(s_c))\big) \implies I(s)$ for a fresh skolemized arbitrary $s$.
- **Derived Formula:**
  $$\mathsf{check}(v) \;=\; [I(s_{\text{reach}})] \quad (\text{universally valid for all reachable states / well-founded domain elements})$$
- **Inference Rule:**
  $$\frac{u_{\text{base}} : (\mathsf{Init}(s_0) \implies I(s_0)) \quad u_{\text{step}} : \big(I(s) \land \mathsf{Step}(s, e, s') \implies I(s')\big) \quad s \text{ fresh}}{\vdash \forall n \in \mathbb{N}.\, I(s_n)}\;(\textsc{InductionStep})$$
- **Local Soundness:** By standard mathematical induction on trace length $n \in \mathbb{N}$ (for `StateInv`) or strong Noetherian induction on the well-founded order $(\mathbb{N}, <)$ via $r : \llbracket \tau_S \rrbracket \to \mathbb{N}$ (for `WellFoundedRank`). Freshness of the skolemized state symbol $s$ ensures universal generalization over all $\rho(s) \in \llbracket \tau_S \rrbracket$. $\square$

---

#### 13. `QED` (Terminal Refutation & Envelope Closure)
- **Parameters:** Final premise node $u \in V_P$.
- **Precondition $\mathsf{Pre}(v)$:**
  1. $v = |V_P| - 1$ (MUST be the exact final node in the `GFC1 v2` proof stream, with zero trailing unread bytes);
  2. $u < v$ and $\Phi[u] = []$ (the empty clause $\bot$);
  3. Under `--strict` / `--release`: zero `0xFF DevHole` nodes were encountered anywhere in $0..v-1$, and `flags & FLAG_ALLOW_DEV_HOLES == 0`;
  4. Header digests `ast_fn_sha256` and `vc_sha256` match Wall 2's independently recomputed digests from `M0-ANF` (§5.2).
- **Derived Formula & Return Value:**
  $$\mathsf{check}(v) \;=\; \bot \quad\Longrightarrow\quad \mathsf{Wall2.verify}(\mathrm{vc}, \mathrm{cert}) \;=\; \mathsf{Accept}.$$

---

#### 14. Companion Universe Closure #1 Ground Axioms (Compact Reference)

All remaining wire opcodes in `0x07..0x18` are 0-premise ($\mathsf{prem}(v) = \emptyset$) ground tautologies of $\mathcal{M}_{\text{std}}$:

| Wire | Opcode | Derived Ground Formula $\mathsf{check}(v)$ | Soundness Basis in $\mathcal{M}_{\text{std}}$ |
| :--- | :--- | :--- | :--- |
| `0x07` | `SliceLen` | $[\mathsf{len}(s) \ge 0]$ | Finite sequence length is in $\mathbb{N}$ |
| `0x08` | `EuclidScale` | $[b \le 0,\; (q \cdot b \le a \land a < (q+1) \cdot b)]$ for $q = \mathsf{ediv}(a, b)$ | Euclidean division theorem in $\mathbb{Z}$ |
| `0x09` | `NonNegMul` | $[a < 0,\; b < 0,\; a \cdot b \ge 0]$ | Ordered ring axiom on $\mathbb{Z}$ |
| `0x0A` | `PolyCone` | $[\neg p_1, \dots, \neg p_k]$ where $\sum q_i^2 p_i + \sum c_j p_j = -c_0 < 0$ (exact `BigInt`) | Positivstellensatz / sum-of-squares cone in $\mathbb{Z}[\mathbf{x}]$ |
| `0x10` | `OptExhaust` | $[x = \mathsf{None},\; x = \mathsf{Some}(\pi_{\mathsf{Some},1}(x))]$ | Exhaustiveness of $\mathsf{Option}$ initial algebra |
| `0x11` | `CollBounds` | $[0 \le \mathsf{len}_M(m) \land \mathsf{len}_M(m) \le N]$ | Domain cardinality invariant of `BoundedMap<K,V,N>` |
| `0x12` | `MapEmpty` | $[\mathsf{sel}(\mathsf{empty}_M, k) = \mathsf{None}]$ / $[\mathsf{len}_M(\mathsf{empty}_M) = 0]$ | Empty partial function $\emptyset$ |
| `0x14` | `MapDel` | $[\mathsf{sel}(\mathsf{del}(m, k), k) = \mathsf{None}]$ / $[k_1 = k_2,\; \mathsf{sel}(\mathsf{del}(m, k_1), k_2) = \mathsf{sel}(m, k_2)]$ | Domain restriction $f \setminus \{k\}$ |
| `0x15` | `MapDelta` | Cardinality $\Delta \in \{-1, 0, +1\}$ conditioned on $\mathsf{sel}(m, k) = \mathsf{None}$ | Finite set insertion/deletion cardinality |
| `0x16..0x18` | `SetAx`, `VecPushPop`, `VecSet` | Ground membership/index-update axioms for `BoundedSet`/`BoundedVec` | Finite set & array theory in $\mathcal{M}_{\text{std}}$ |

---

## 3. Theorem W1 — Wall 2 End-to-End Soundness Proof

### 3.1 Supporting Lemmas

#### Lemma L4 (Equisatisfiability of Deterministic `M0-ANF` VC Extraction)
*Let $\mathrm{VC}$ be a verification condition extracted by Wall 2 from a well-typed `M0-ANF` function (including all checked integer overflow guards, `Decimal<S>` scale bounds, `BoundedMap` capacity guards, `spec` preconditions/postconditions, and `@conservation` obligations), and let $\mathcal{A}_{\text{VC}} = \mathsf{extract\_cnf}(\neg \mathrm{VC})$ be the resulting finite set of Tseitin-normalized ground clauses over $V_T$. Then:*
$$\mathcal{M}_{\text{std}} \models \mathrm{VC} \;\iff\; \neg \exists \rho.\; \big(\mathcal{M}_{\text{std}}, \rho \models \mathcal{A}_{\text{VC}}\big).$$

**Proof.** `M0-ANF` is a strict loop-free, 5-shape pure DAG (no arbitrary recursion, no aliasing mutation, flat 1-level `match`, every branch terminating in `return`). Hence its symbolic execution produces a finite, exact quantifier-free formula $\mathrm{VC}$ whose satisfaction in $\mathcal{M}_{\text{std}}$ coincides with all runtime executions of `core_m0` (because every potential integer overflow or capacity violation is explicitly guarded as a proof obligation inside $\mathrm{VC}$). Tseitin CNF transformation of $\neg \mathrm{VC}$ introduces fresh definitional Boolean variables $z_\psi \leftrightarrow \psi$, which is a conservative extension preserving equisatisfiability: every model $\rho$ of $\neg \mathrm{VC}$ extends uniquely to a model $\rho'$ of $\mathcal{A}_{\text{VC}}$, and restricting any model of $\mathcal{A}_{\text{VC}}$ to the original variables yields a model of $\neg \mathrm{VC}$. Therefore $\mathcal{A}_{\text{VC}}$ is unsatisfiable in $\mathcal{M}_{\text{std}}$ iff $\neg \mathrm{VC}$ has no model in $\mathcal{M}_{\text{std}}$, iff $\mathcal{M}_{\text{std}} \models \mathrm{VC}$. $\square$

#### Lemma L5 (Local Rule Soundness)
*For every proof node $v \in V_P$ whose opcode is accepted under `--strict`/`--release` (excluding `0xFF DevHole`), if $\mathsf{check}(v) \neq \mathsf{Reject}$, then for every well-sorted valuation $\rho$:*
$$\Big(\mathcal{M}_{\text{std}}, \rho \models \mathcal{A}_{\text{VC}} \;\land\; \forall u \in \mathsf{prem}(v),\; \mathcal{M}_{\text{std}}, \rho \models \Phi[u]\Big) \;\implies\; \mathcal{M}_{\text{std}}, \rho \models \mathsf{check}(v).$$

**Proof.** Established exhaustively by case analysis over every enabled opcode in §2.3 (`Assume`, `Refl`, `Symm`, `Trans`, `Cong`, `Resolution`/`Rup`, `Farkas` via Lemma L3, `IntervalCert`, `AdtInject`, `AdtDisjoint`, `MapSelectSame`, `MapSelectDiff`, `FrameRule`, `InductionStep`, `QED`, and the companion ground axioms `0x07..0x18`). Every disabled, reserved, unknown, or `0xFF DevHole` opcode returns $\mathsf{Reject}$ unconditionally in `--strict`/`--release`, making the implication vacuously true. $\square$

---

### 3.2 Main Theorem

#### Theorem W1 (Wall 2 Soundness — Complete Immunity to Wall 1 Bugs & Adversaries)
*For every well-formed `M0-ANF` verification condition $\mathrm{VC}$ and **every** byte string $\mathrm{cert} \in \{0,1\}^*$—regardless of whether $\mathrm{cert}$ was produced by a buggy SMT solver (`Z3`, `cvc5`, `Spacer`), a hallucinating AI CEGIS synthesizer, or a Byzantine adversary $\mathcal{O}_{\text{adv}}$:*
$$\mathsf{Wall2.verify}(\mathrm{vc}, \mathrm{cert}) = \mathsf{Accept} \quad\Longrightarrow\quad \mathcal{M}_{\text{std}} \models \mathrm{VC}.$$

**Proof.** Assume $\mathsf{Wall2.verify}(\mathrm{vc}, \mathrm{cert}) = \mathsf{Accept}$ under `--strict`/`--release`.
By definition of $\mathsf{Wall2.verify}$:
1. Header validation succeeds: `magic == "GFC1"`, `ver == 2`, `flags == 0` (so `DevHole` is forbidden), `ast_fn_sha256` and `vc_sha256` match Wall 2's independently recomputed `M0-ANF` digests, and $|V_P| \ge 1$.
2. Term DAG $G_T = (V_T, E_T)$ decodes with every edge satisfying $u < v$ (strictly acyclic by **Lemma L1**) and passes single-pass sort checking (**Lemma L2**).
3. Proof DAG $G_P = (V_P, E_P)$ decodes with every premise edge $(u \to v) \in E_P$ satisfying $u < v$ (**Lemma L1**), every node $i \in \{0, \dots, |V_P|-1\}$ satisfies $\Phi[i] = \mathsf{check}(i) \neq \mathsf{Reject}$, and the final node $n - 1 = |V_P| - 1$ is a valid `QED` step asserting $\Phi[n-1] = [] = \bot$.

We prove the inductive invariant
$$P(i) \;:\; \forall \rho.\; \big(\mathcal{M}_{\text{std}}, \rho \models \mathcal{A}_{\text{VC}}\big) \implies \big(\mathcal{M}_{\text{std}}, \rho \models \Phi[i]\big)$$
for all $i \in \{0, 1, \dots, |V_P|-1\}$ by **strong induction on DAG node index $i$**:

- **Base Case ($i = 0$):**
  By the Byte-Offset Topological Ordering Invariant (Definition 1.2), every premise $u \in \mathsf{prem}(0)$ must satisfy $0 \le u < 0$, which is impossible. Hence $\mathsf{prem}(0) = \emptyset$. Therefore node $0$ can only be `Assume` (importing $A_h \in \mathcal{A}_{\text{VC}}$) or a 0-premise axiom (`Refl`, `AdtDisjoint`, `MapSelectSame`, `MapSelectDiff`, conflict-clause `Farkas`, or a ground axiom in `0x07..0x18`). By **Lemma L5** with $\mathsf{prem}(0) = \emptyset$, for every valuation $\rho$ with $\mathcal{M}_{\text{std}}, \rho \models \mathcal{A}_{\text{VC}}$, we have $\mathcal{M}_{\text{std}}, \rho \models \Phi[0]$. Thus $P(0)$ holds.

- **Inductive Step ($0 < i \le |V_P| - 1$):**
  Assume the strong inductive hypothesis: $P(j)$ holds for all $j \in \{0, 1, \dots, i-1\}$.
  Let $\rho$ be an arbitrary well-sorted valuation such that $\mathcal{M}_{\text{std}}, \rho \models \mathcal{A}_{\text{VC}}$.
  Consider any premise $u \in \mathsf{prem}(i)$. By **Lemma L1** (enforced during decode), $0 \le u < i$. Applying the strong inductive hypothesis $P(u)$ yields $\mathcal{M}_{\text{std}}, \rho \models \Phi[u]$ for every $u \in \mathsf{prem}(i)$.
  Because $\mathsf{Wall2.verify}$ accepted node $i$, $\Phi[i] = \mathsf{check}(i) \neq \mathsf{Reject}$. Applying **Lemma L5** to node $i$ gives $\mathcal{M}_{\text{std}}, \rho \models \Phi[i]$. Since $\rho$ was arbitrary, $P(i)$ holds.

- **Conclusion at `QED` ($i = |V_P| - 1$):**
  By strong induction, $P(|V_P| - 1)$ holds. Because node $|V_P| - 1$ is a validated `QED` step, $\Phi[|V_P| - 1] = [] = \bot$. Therefore:
  $$\forall \rho.\; \big(\mathcal{M}_{\text{std}}, \rho \models \mathcal{A}_{\text{VC}}\big) \implies \big(\mathcal{M}_{\text{std}}, \rho \models \bot\big).$$
  Since $\mathcal{M}_{\text{std}}, \rho \not\models \bot$ for every valuation $\rho$, no valuation $\rho$ satisfies $\mathcal{A}_{\text{VC}}$ in $\mathcal{M}_{\text{std}}$. By **Lemma L4**, $\mathcal{M}_{\text{std}} \models \mathrm{VC}$. $\blacksquare$

#### Corollary W1.1 (Adversarial Wall 1 Independence)
Nowhere in the proof of Theorem W1 is any assumption made about how $\mathrm{cert}$ was generated. Even if `Z3`, `cvc5`, `Spacer`, or an AI CEGIS model contains critical soundness bugs or is actively compromised, it can **never** cause $\mathsf{Wall2.verify}$ to accept a false $\mathrm{VC}$ (at worst, it can fail to produce a valid certificate, causing a fail-closed $\mathsf{Reject}$).

---

## 4. Theorem W2 — Non-Recursive $O(|V| + |E|)$ Termination & $\le 16\text{ KB}$ Stack Bound

A proof checker that can stack-overflow, diverge, or exhaust memory on maliciously crafted certificates violates deterministic CI/build guarantees and opens denial-of-service vectors against the TCB. Theorem W2 proves strict resource bounds for Wall 2.

### 4.1 Information-Theoretic Pre-Allocation & Flat Memory Model

Let $B \in \{0,1\}^{8N}$ be the input `GFC1 v2` byte slice of length $N$ bytes, with header size $H_{\text{hdr}} = 80$ bytes, minimum encoded term size $b_T \ge 4$ bytes, and minimum encoded proof step size $b_P \ge 3$ bytes.

#### Lemma L6 (Zero Dynamic Heap Explosion)
*Before allocating any table, Wall 2 verifies:*
$$|V_T| \cdot b_T + |V_P| \cdot b_P \;\le\; N - H_{\text{hdr}}.$$
*Consequently, the exact capacities $|V_T|$ and $|V_P|$ are bounded linearly by the input byte length $N$, and all arena buffers (term table $T[0..|V_T|-1]$, sort table $S_T[0..|V_T|-1]$, clause offset index, literal pool, and RUP mark array) are allocated **once** up front with total heap footprint $O(N)$ and zero per-step reallocation or exponential blowup.*

**Proof.** Every decoded node consumes at least $b_T$ (or $b_P$) bytes from the strictly advancing stream cursor $p \in [H_{\text{hdr}}, N]$. If a malicious header claims $|V_T| = 2^{31}$ on a 1 KB file, the pre-check $|V_T| \cdot b_T > N - H_{\text{hdr}}$ immediately rejects in $O(1)$ time before a single byte is allocated. During checking, each opcode writes at most one flat clause slice whose literal count is explicitly present in the input stream, bounding total literal storage by $O(N)$. $\square$

### 4.2 Theorem W2 (Termination, Linear Complexity, & $\le 16\text{ KB}$ Stack Bound)

#### Theorem W2
*Let $G_T = (V_T, E_T)$ and $G_P = (V_P, E_P)$ be the Term and Proof DAGs encoded in a `GFC1 v2` certificate of length $N$ bytes, with $|V| = |V_T| + |V_P|$ and $|E| = |E_T| + |E_P|$. Then:*
1. **Total Termination:** $\mathsf{Wall2.verify}$ always halts on every input $B \in \{0,1\}^{8N}$ with zero recursion and zero unbounded loops.
2. **Worst-Case Time Complexity:**
   - For the core verification fragment (all opcodes using fixed-width `I256` arithmetic: `Assume`, `Refl`, `Symm`, `Trans`, `Cong`/`EqChain`, `Resolution`/`Rup`, `Farkas`, `AdtInject`, `AdtDisjoint`, `MapSelectSame`, `MapSelectDiff`, `FrameRule`, `InductionStep`, `QED`, and ground axioms `0x07..0x09`, `0x10..0x19`), worst-case time is strictly:
     $$T_{\text{core}}(G_T, G_P) \;=\; O(|V| + |E| + N).$$
   - When optional arbitrary-precision nonlinear nodes (`0x0A PolyCone`, `0x0B IntervalCert`) are present, worst-case time is bounded polynomially by $O(|V| + |E| + \sum_{v \in V_{\text{Big}}} \mathsf{bitlen}(v)^2)$, where $\sum \mathsf{bitlen}(v) \le 8N$, strictly terminating in $O(N^2)$ worst-case time.
3. **Strict Call-Stack Bound:** Maximum runtime call-stack depth is bounded statically by $D_{\max} \le 6$ frames and total stack usage is strictly $\le 16\text{ KB}$ (target budget $\le 6.4\text{ KB}$), independent of $|V|$, $|E|$, and $N$.

**Proof.**

**Part 1 (Total Termination & Zero Recursion):**
$\mathsf{Wall2.verify}$ executes exactly three sequential bounded `for` loops:
- Loop 1: `for v in 0..|V_T|` decoding each term node and its $\deg^-(v)$ child edges (total iterations $|V_T|$, inner edge iterations $|E_T|$);
- Loop 2: `for v in 0..|V_P|` dispatching on `opcode(v)` and scanning its $\deg^-(v)$ premises/hints (total iterations $|V_P|$, inner iterations $|E_P|$);
- Loop 3 (inside `verify_vc_binding`): single linear pass over the `M0-ANF` AST (which is itself a strict loop-free DAG) and `SHA-256` compression over $N$ bytes.

Because every loop counter strictly increases toward a fixed finite bound verified by Lemma L6, and the call graph of Wall 2 is a **strictly acyclic static DAG** (zero direct recursion, zero mutual recursion, zero dynamic dispatch/closures), $\mathsf{Wall2.verify}$ terminates unconditionally on all inputs.

**Part 2 ($O(|V| + |E|)$ Linear Time Complexity):**
- **Term DAG pass:** Each vertex $v \in V_T$ is visited once; each child edge $(u \to v) \in E_T$ is range-checked ($u < v$) and sort-checked in $O(1)$. Total: $O(|V_T| + |E_T|)$.
- **Proof DAG pass:** Each vertex $v \in V_P$ is visited once:
  - `Assume`, `Refl`, `Symm`, `Trans`, `AdtInject`, `AdtDisjoint`, `MapSelectSame`, `MapSelectDiff`, `QED`, and ground axioms `0x07..0x18`: $O(1)$ time per node (thanks to $O(1)$ hash-consed ID equality from Definition 1.1).
  - `Cong` / `EqChain`: $O(\deg^-(v))$ time (one $O(1)$ ID check per argument/sub-step).
  - `Resolution` / `Rup`: Using a reusable flat generation-stamped mark array `mark[0..2|V_T|-1]` (incrementing a `u64` epoch counter per step instead of zeroing the array—an $O(1)$ reset!), marking $\neg C$ takes $O(|C|)$ and propagating each hint $u_j$ takes $O(|\Phi[u_j]|)$. Total per step is $O(|C| + \sum_{j=1}^r |\Phi[u_j]|)$, which is $O(\deg^-(v) + |\text{step bytes}|)$.
  - `Farkas`: Using a generation-stamped sparse accumulator table over $V_T$ for variable coefficients $\sum c_i a_{i,x}$ in fixed-width `I256` (`[u64; 4]`), each term in each premise inequality is accumulated in $O(1)$ time and checked for zero cancellation in $O(\text{nnz}(v))$ time. Total is linear in the number of nonzero linear terms in node $v$.
  - `FrameRule` / `InductionStep`: Single scan over explicit footprint sets and premise references, $O(\deg^-(v))$.
- Summing across all $v \in V_T \cup V_P$ yields $O(|V| + |E| + N)$ for the entire core fragment. (For optional `BigInt`/`BigRat` nodes `0x0A`/`0x0B`, schoolbook multiplication over operands of bit-length $L_v$ takes $O(L_v^2)$, bounded by $O(N^2)$ since all operands are encoded inside $B$.)

**Part 3 ($\le 16\text{ KB}$ Static Call-Stack Bound):**
Because Wall 2 contains **zero recursion** and **zero variable-length stack arrays (VLAs)**, every function $f$ in the Wall 2 call graph has a compile-time constant stack frame size $\mathsf{frame}(f)$. The worst-case stack consumption is the maximum weight path from the root entry point `verify_cert` to a leaf in the acyclic call graph:

| Call Depth | Function on Critical Path | Max Static Frame Size | Primary Stack Locals |
| :---: | :--- | :---: | :--- |
| 1 | `verify_cert` (root driver) | $1,536\text{ B}$ | Header struct ($80\text{ B}$), cursor, slice headers, arena handles |
| 2 | `verify_proof_dag` (linear scanner) | $1,024\text{ B}$ | Step index, epoch counter, decoded step header |
| 3 | `check_farkas` / `check_interval` (heaviest opcode) | $2,048\text{ B}$ | Fixed-size `I256` accumulators ($32\text{ B}$ each), local scratch registers |
| 4 | `normalize_linear_lit` / `bigrat_interval_op` | $1,024\text{ B}$ | Term descriptor, temporary `I256` / rational headers |
| 5 | `i256_checked_fma` / `sha256_compress` (leaf) | $768\text{ B}$ | 64-word SHA-256 message schedule ($256\text{ B}$) or 4-limb carry words |
| **Total** | **Worst-Case Critical Path ($D_{\max} = 5 \le 6$)** | **$\mathbf{6,400\text{ B} \approx 6.25\text{ KB}}$** | **$\mathbf{\le 16,384\text{ B}\;(16\text{ KB})}$ ($2.56\times$ safety margin)** |

Furthermore, $6.25\text{ KB} \le 16\text{ KB}$ satisfies Universe Closure #1's target-derived bound ($\le \text{thread\_stack} / 4$) even on minimal $64\text{ KB}$ embedded or WebAssembly worker stacks. $\blacksquare$

---

## 5. Theorem W3 — Zero-Trust Supply Chain Binding

Soundness of an individual certificate (Theorem W1) is insufficient if an attacker can substitute a valid certificate for a *different* function, a *weakened* verification condition, or a *tampered* transitive dependency in the build graph. Theorem W3 proves cryptographic end-to-end binding across the entire supply chain.

### 5.1 Cryptographic Primitive Partition & Injective Domain Separation

Consistent with the Universe Closure #1 Unified Hash Registry:
- **Wall 2 TCB (`gift-verifier`):** Uses **`SHA-256` ONLY** (zero `BLAKE3` inside Wall 2, preserving the minimal `{syn, sha2}` dependency set) for `M0-ANF` AST digests, VC digests, `GFC1 v2` certificate commitments, `GFI1 v2` interface hashes, and `seam_freeze`.
- **Non-TCB Toolchain & Supply Chain (`gift-cli`, `gift.lock v2`, `GFPLG1`, `GFCAS2`):** Uses **`BLAKE3` ONLY** to aggregate source trees, dependency graphs, and embedded `SHA-256` `GFC1 v2` proof digests into `gift.lock v2`.

#### Definition 5.1 (Injective Length-Prefixed Framing $\mathcal{E}$ & Domain Tag Grammar)
For any finite tuple of byte strings $(x_1, \dots, x_k) \in (\{0,1\}^*)^k$, define the length-prefixed framing function:
$$\mathcal{E}(x_1, \dots, x_k) \;=\; \mathsf{le64}(k) \;\|\; \mathsf{le64}(|x_1|) \;\|\; x_1 \;\|\; \dots \;\|\; \mathsf{le64}(|x_k|) \;\|\; x_k$$
where $\mathsf{le64}(n)$ is the canonical 8-byte little-endian encoding of $n \in [0, 2^{64}-1]$.

Every hash invocation prefixes a distinct NUL-terminated ASCII domain tag conforming to the Universe Closure #1 grammar `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`:

| Tag Symbol | Exact ASCII Domain Tag (NUL-terminated) | Hash Primitive | Bound Object |
| :--- | :--- | :---: | :--- |
| $\mathsf{tag}_{\text{fn}}$ | `"GIFT:WALL2:M0_ANF_FN:V2\0"` | `SHA-256` | Canonical span-erased `M0-ANF` function AST |
| $\mathsf{tag}_{\text{vc}}$ | `"GIFT:WALL2:VC_CLAUSES:V2\0"` | `SHA-256` | Canonical CNF clause set $\mathcal{A}_{\text{VC}}$ bound to $H_{\text{fn}}$ |
| $\mathsf{tag}_{\text{cert}}$ | `"GIFT:WALL2:GFC1_CERT:V2\0"` | `SHA-256` | Full `GFC1 v2` certificate (header + $G_T$ + $G_P$) |
| $\mathsf{tag}_{\text{gfi}}$ | `"GIFT:WALL2:GFI1_IFACE:V2\0"` | `SHA-256` | Module public interface + `seam_freeze` digest |
| $\mathsf{tag}_{\text{pkg}}$ | `"GIFT:SUPPLY:LOCK_PKG:V2\0"` | `BLAKE3` | Single package entry in `gift.lock v2` |
| $\mathsf{tag}_{\text{lock}}$ | `"GIFT:SUPPLY:LOCK_ROOT:V2\0"` | `BLAKE3` | Workspace root content hash of `gift.lock v2` |

#### Lemma L7 (Unconditional Injectivity & Cross-Domain Disjointness)
*For any two distinct domain tags $\mathsf{tag}_1 \neq \mathsf{tag}_2$ (each containing exactly one `\0` byte at its terminus) and any tuples $\mathbf{x}, \mathbf{y}$:*
1. $\mathsf{tag}_1 \| \mathcal{E}(\mathbf{x}) \neq \mathsf{tag}_2 \| \mathcal{E}(\mathbf{y})$ (zero cross-domain ambiguity);
2. $\mathsf{tag}_1 \| \mathcal{E}(\mathbf{x}) = \mathsf{tag}_1 \| \mathcal{E}(\mathbf{y}) \implies \mathbf{x} = \mathbf{y}$ (strict injectivity / zero length-extension or boundary-shift ambiguity).

**Proof.** (1) Reading bytes from index 0 up to the first `\0` byte uniquely recovers the domain tag; hence distinct tags yield distinct byte strings. (2) After stripping the identical prefix $\mathsf{tag}_1$, the first 8 bytes uniquely decode the tuple arity $k$, and each subsequent 8-byte length prefix uniquely delimits $x_r$, making $\mathcal{E}$ a deterministic bijection onto its image. $\square$

---

### 5.2 Three-Layer Cryptographic Binding Chain

1. **Layer 1 (`M0-ANF` Function $\longrightarrow$ Canonical VC Digest, inside Wall 2 via `SHA-256`):**
   $$H_{\text{fn}} \;=\; \mathsf{SHA256}\big(\mathsf{tag}_{\text{fn}} \,\|\, \mathcal{E}(\mathsf{canon}(\mathrm{AST}_{\text{M0}}))\big)$$
   $$H_{\text{vc}} \;=\; \mathsf{SHA256}\big(\mathsf{tag}_{\text{vc}} \,\|\, \mathcal{E}(H_{\text{fn}},\; \mathsf{canon}(\mathcal{A}_{\text{VC}}))\big)$$
2. **Layer 2 (VC Digest $\longrightarrow$ `GFC1 v2` Certificate Commitment, inside Wall 2 via `SHA-256`):**
   Wall 2 verifies that the certificate header fields satisfy `header.ast_fn_sha256 == H_fn` and `header.vc_sha256 == H_vc`, and defines the certificate digest:
   $$H_{\text{cert}} \;=\; \mathsf{SHA256}\big(\mathsf{tag}_{\text{cert}} \,\|\, \mathcal{E}(\mathsf{ver},\; \mathsf{flags},\; H_{\text{fn}},\; H_{\text{vc}},\; G_T,\; G_P)\big).$$
3. **Layer 3 (`GFC1 v2` & `GFI1 v2` $\longrightarrow$ `gift.lock v2` Merkle Root, in Toolchain via `BLAKE3`):**
   For each package $P$ in the acyclic dependency graph, let $\mathsf{Certs}(P) = \mathsf{sort}(\{H_{\text{cert}}^{(1)}, \dots, H_{\text{cert}}^{(m)}\})$ be the lexicographically sorted list of all `SHA-256` `GFC1 v2` certificate digests for $P$'s Zone A functions, and let $\mathsf{Deps}(P) = \mathsf{sort}(\{H_{\text{pkg}}^{(1)}, \dots, H_{\text{pkg}}^{(d)}\})$ be the sorted `BLAKE3` lock digests of its direct dependencies:
   $$H_{\text{pkg}}(P) \;=\; \mathsf{BLAKE3}\big(\mathsf{tag}_{\text{pkg}} \,\|\, \mathcal{E}(\mathsf{pkg\_id}(P),\; \mathsf{semver}(P),\; H_{\text{src}}(P),\; H_{\text{gfi}}(P),\; \mathsf{Certs}(P),\; \mathsf{Deps}(P))\big)$$
   $$H_{\text{lock}} \;=\; \mathsf{BLAKE3}\big(\mathsf{tag}_{\text{lock}} \,\|\, \mathcal{E}(\mathsf{lock\_ver},\; \mathsf{sort}(\{H_{\text{pkg}}(P) \mid P \in \mathsf{Workspace}\}))\big).$$

---

### 5.3 Main Theorem W3 (Zero-Trust Supply Chain Binding)

#### Theorem W3 (Cryptographic Binding Security)
*Define the Supply-Chain Forgery Game $\mathsf{Exp}^{\text{bind}}_{\text{W3}}(\mathcal{A})$ in which a probabilistic polynomial-time (PPT) adversary $\mathcal{A}$ outputs two build states $\mathcal{S} = (\mathrm{AST}_{\text{M0}}, \mathcal{A}_{\text{VC}}, \mathrm{cert}, \mathrm{lock})$ and $\mathcal{S}' = (\mathrm{AST}'_{\text{M0}}, \mathcal{A}'_{\text{VC}}, \mathrm{cert}', \mathrm{lock}')$ such that:*
1. *Both $\mathcal{S}$ and $\mathcal{S}'$ pass Wall 2 verification and `gift.lock v2` root verification;*
2. *They share the exact same root lockfile digest $H_{\text{lock}}(\mathcal{S}) = H_{\text{lock}}(\mathcal{S}')$;*
3. *Yet they differ in at least one canonical security-critical component: $\mathsf{canon}(\mathrm{AST}_{\text{M0}}) \neq \mathsf{canon}(\mathrm{AST}'_{\text{M0}})$, or $\mathsf{canon}(\mathcal{A}_{\text{VC}}) \neq \mathsf{canon}(\mathcal{A}'_{\text{VC}})$, or $\mathrm{cert} \neq \mathrm{cert}'$, or any transitive package source/interface digest differs.*

*Then there exist explicit PPT reduction adversaries $\mathcal{B}_1$ (against `SHA-256` collision resistance) and $\mathcal{B}_2$ (against `BLAKE3` collision resistance) running in essentially the same time as $\mathcal{A}$ such that:*
$$\mathsf{Adv}^{\text{bind}}_{\text{W3}}(\mathcal{A}) \;\le\; \mathsf{Adv}^{\text{CR}}_{\text{SHA256}}(\mathcal{B}_1) \;+\; \mathsf{Adv}^{\text{CR}}_{\text{BLAKE3}}(\mathcal{B}_2).$$
*In the Random Oracle Model (for an adversary making at most $q_1$ queries to `SHA-256` and $q_2$ queries to `BLAKE3`), this yields the concrete bound:*
$$\mathsf{Adv}^{\text{bind}}_{\text{W3}}(\mathcal{A}) \;\le\; \frac{q_1^2}{2^{256}} \;+\; \frac{q_2^2}{2^{256}}.$$

**Proof.** Suppose $\mathcal{A}$ wins $\mathsf{Exp}^{\text{bind}}_{\text{W3}}$ by producing $\mathcal{S} \neq \mathcal{S}'$ with $H_{\text{lock}}(\mathcal{S}) = H_{\text{lock}}(\mathcal{S}')$.
Traverse the finite Merkle commitment DAG top-down starting from the root $H_{\text{lock}}$:
1. At the root, $H_{\text{lock}}(\mathcal{S}) = H_{\text{lock}}(\mathcal{S}')$ while the sub-trees differ somewhere below. By **Lemma L7**, the preimage bytes $\mathsf{tag}_{\text{lock}} \| \mathcal{E}(\dots)$ are identical iff every sorted package hash $H_{\text{pkg}}(P)$ matches.
   - If the preimages differ at the root, $\mathcal{B}_2$ immediately outputs the distinct preimage pair $(M, M')$ with $\mathsf{BLAKE3}(M) = \mathsf{BLAKE3}(M')$.
   - Otherwise, all $H_{\text{pkg}}(P)$ are identical; descend along the finite acyclic dependency DAG to the deepest package $P^*$ where $H_{\text{pkg}}(P^*) = H_{\text{pkg}}'(P^*)$ yet at least one child input differs.
2. If the difference lies in $\mathsf{pkg\_id}, \mathsf{semver}, H_{\text{src}}, H_{\text{gfi}}$, $\mathsf{Certs}(P^*)$, or $\mathsf{Deps}(P^*)$ at $P^*$, then by **Lemma L7** the `BLAKE3` preimages at $P^*$ are distinct while their digests are equal, so $\mathcal{B}_2$ outputs a `BLAKE3` collision.
3. Otherwise, the sorted certificate lists match ($H_{\text{cert}} = H'_{\text{cert}}$) for the target function, yet $(\mathsf{ver}, \mathsf{flags}, H_{\text{fn}}, H_{\text{vc}}, G_T, G_P)$ or an underlying `M0-ANF` AST / VC clause set differs:
   - If the preimage of $H_{\text{cert}}$ differs, $\mathcal{B}_1$ outputs a `SHA-256` collision on $\mathsf{tag}_{\text{cert}}$.
   - Otherwise $H_{\text{vc}} = H'_{\text{vc}}$ and $H_{\text{fn}} = H'_{\text{fn}}$. By **Lemma L7**, any difference in $\mathsf{canon}(\mathcal{A}_{\text{VC}})$ yields a `SHA-256` collision on $\mathsf{tag}_{\text{vc}}$; any difference in $\mathsf{canon}(\mathrm{AST}_{\text{M0}})$ yields a `SHA-256` collision on $\mathsf{tag}_{\text{fn}}$. Both are extracted deterministically by $\mathcal{B}_1$.

Since the two events ("a `SHA-256` collision occurs" vs. "a `BLAKE3` collision occurs") exhaust all winning executions of $\mathcal{A}$, the union bound gives:
$$\Pr[\mathsf{Exp}^{\text{bind}}_{\text{W3}}(\mathcal{A}) = 1] \;\le\; \mathsf{Adv}^{\text{CR}}_{\text{SHA256}}(\mathcal{B}_1) + \mathsf{Adv}^{\text{CR}}_{\text{BLAKE3}}(\mathcal{B}_2). \qquad \blacksquare$$

#### Corollary W3.1 (Combined End-to-End Trust Guarantee: W1 + W2 + W3)
For any workspace pinned to a verified `gift.lock v2` root $H_{\text{lock}}$ and verified by Wall 2 under `--strict`:
1. Every Zone A `M0-ANF` verification condition holds mathematically in $\mathcal{M}_{\text{std}}$ (**Theorem W1**);
2. Verification terminates deterministically in linear time with $\le 16\text{ KB}$ stack (**Theorem W2**);
3. No untrusted compiler, cache, mirror, or Wall 1 solver can substitute a different function body, weaker VC, stale proof certificate, or tampered transitive dependency without breaking 256-bit collision resistance of `SHA-256` or `BLAKE3` (**Theorem W3**).

---

## 6. Adversarial Red-Team Rejection Matrix & Mechanization Mapping

### 6.1 Mandatory Red-Team Certificate Rejection Matrix

Every attack class below MUST be rejected deterministically in Wall 2's `bolero` zero-panic & red-team CI suite:

| # | Adversarial Attack Class | Violated Invariant / Rule | Rejection Time |
| :-: | :--- | :--- | :---: |
| 1 | **Cyclic proof graph** ($u \ge v$ edge or self-loop $v \to v$) | Lemma L1 (Byte-Offset Acyclicity) | $O(1)$ on decode |
| 2 | **Forward jump / out-of-bounds term ID** ($t \ge |V_T|$) | Definition 1.2 (Bounds Check) | $O(1)$ on decode |
| 3 | **Header count OOM bomb** (`term_count = 0xFFFF_FFFF` on 1 KB file) | Lemma L6 (Info-Theoretic Pre-Alloc) | $O(1)$ pre-alloc |
| 4 | **`Farkas` `I256` wraparound overflow** (crafting $c_i a_{i,x} \equiv 0 \pmod{2^{256}}$) | Lemma L3 (Checked `I256` $\mathbb{Z}$-Homomorphism) | $O(1)$ on overflow |
| 5 | **Negative `Farkas` multiplier** ($c_i < 0$ flipping inequality direction) | `Farkas` $\mathsf{Pre}(v)$ ($c_i \ge 0$) | $O(1)$ per coeff |
| 6 | **`IntervalCert` division by zero** ($0 \in [L_d, U_d]$) | `IntervalCert` $\mathsf{Pre}(v)$ ($0 \notin [c,d]$) | $O(1)$ on divisor |
| 7 | **Unsound `DevHole` (`0xFF`) smuggled into `--strict` / `--release`** | `QED` & `flags` check (Corollary W1.2) | $O(1)$ on decode |
| 8 | **Unknown / reserved opcode** (`0x00`, `0x0C..0x0F`, `0x1A..0xFE`) | Fail-closed opcode dispatch (`E-TCB-UNKNOWN-OPCODE`) | $O(1)$ on decode |
| 9 | **Sort confusion** (applying `AdtInject` to $\mathsf{Int}$ or `Farkas` to $\mathsf{Bool}$) | Lemma L2 (Single-Pass Well-Sortedness) | $O(1)$ on decode |
| 10 | **Frame-rule aliasing lie** (claiming $\mathsf{Reads}(P) \cap \mathsf{Mod}(\Delta) = \emptyset$ falsely) | `FrameRule` syntactic disjointness + $k_r \neq k_w$ premises | $O(|\mathsf{Reads}|)$ |
| 11 | **Proof replay / stale certificate** (valid proof for older function/VC) | Theorem W3 (`ast_fn_sha256` / `vc_sha256` mismatch) | $O(N)$ pre-check |
| 12 | **Cross-domain hash confusion** (feeding a `GFI1` digest as a `GFC1` digest) | Lemma L7 (`GIFT:<SUBSYSTEM>:<KIND>:V<N>\0` tags) | $O(1)$ (unconditional) |

### 6.2 Mechanization Mapping to Master Theorem Catalog (`Doc 83`)

| Wall 2 Result | Master Catalog ID (`Doc 83`) | Target Mechanization Prover | Mechanization Scope |
| :--- | :---: | :--- | :--- |
| **Theorem W1** + **Lemmas L1–L5** | `T11`, `T12` | **Lean 4** (executable kernel spec + soundness proof) | Full inductive soundness of $\mathsf{check}$ over $\mathcal{M}_{\text{std}}$ |
| **Theorem W2** + **Lemma L6** | `T13` | **Lean 4** (structural termination) + **Kani** (bounded CBMC stack/panic-freedom) | Zero-panic, zero-overflow, $\le 16\text{ KB}$ static stack verification |
| **Theorem W3** + **Lemma L7** | `T14` | **Lean 4** (injectivity of $\mathcal{E}$ & domain tags) + standard CR reduction | Exact framing injectivity and Merkle binding reduction |
