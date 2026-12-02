> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md)

# Gift Core v1.0 — Formal Type and Effect System ($\lambda_{\text{GUA}}$)

| Field | Value |
| :--- | :--- |
| **Document ID** | `GIFT-SPEC-01-TYPES` |
| **Version** | `Gift Core v1.0` |
| **Status** | `Normative` |
| **Normative Language** | Key words `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, and `MAY` are interpreted per [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) and [RFC 8174](https://datatracker.ietf.org/doc/html/rfc8174). |

## 1. Scope and Foundational Architecture

This specification defines the static semantics of **Gift Core v1.0**. All surface syntax desugars deterministically into **$\lambda_{\text{GUA}}$ (Gift Unified Algebra)**, a graded dependent Call-by-Push-Value (CBPV) calculus (Levy, *Call-By-Push-Value*, 2003; Orchard, Liepelt & Eades, ICFP 2019; Atkey, LICS 2018) indexed over schema epochs, algebraic effect rows, and a dual confidentiality/privacy taint lattice.

### 1.1 The 4+1 Minimal Orthogonal Basis

Every static mechanism of Gift Core v1.0 MUST reduce to the following **4+1 irreducible orthogonal basis**:

$$\mathbf{Basis}(\lambda_{\text{GUA}}) \;=\; \mathcal{Q}_{\text{comonad}} \;\perp\; \mathcal{I}_{\text{Oct}} \;\perp\; \mathcal{E}_{(\le_k, \le_t)} \;\perp\; \mathcal{T}_{\text{epoch}} \;\oplus\; \mathbf{Ref}_{\mathcal{K}, \pi}$$

| Basis Axis | Variance / Role | Mathematical Structure | Core Responsibilities |
| :--- | :--- | :--- | :--- |
| **$\mathcal{Q}_{\text{comonad}}$** | Contravariant resource grading | Graded exponential comonad $\Box_q A$ over 4-element ordered semiring $\mathcal{Q}_4 = \{0, 1, \mathbf{a}, \omega\}$ | Unified cardinality, multiplicity ($0$ erased, $1$ strict linear, $\mathbf{a}$ affine $0..1$, $\omega$ unrestricted), uniqueness, and resource budgets (`within`). |
| **$\mathcal{I}_{\text{Oct}}$** | Covariant index refinement | Escalation lattice: `ClosedInterval` $\to$ Packed Octagon ($\pm x \pm y \le c$, $W_{\max}=16$; Miné, HOSC 2006) $\to$ $n \ge 3$ Karr Affine $\otimes$ Template Polyhedra + `QF_IDL` + 2-Rule ADT + unified unit group $\mathcal{U} = \mathbb{Z}^7 \times \mathbb{Z}^{(\mathcal{N})}$ | Refinement types $\{v : B \mid \phi\}$, container lengths, slice bounds ($0 \le i < \mathrm{len}(a)$), $N$-ary conservation narrowing, overflow erasure, and SI/currency dimensional analysis (`unit`). |
| **$\mathcal{E}_{(\le_k, \le_t)}$** | Covariant effect & truth bilattice | First-order effect/error rows $\varepsilon = (\rho_{\text{port}}, \rho_{\text{err}})$ over Belnap's four-valued bilattice $\mathcal{B}_4 = (\{\bot, \mathbf{f}, \mathbf{t}, \top\}, \le_k, \le_t)$ (Belnap, 1977) | Algebraic `port` effects, four-state `Outcome4` semilattice, structured concurrency, and explicit over-/under-constrained contract diagnostics. |
| **$\mathcal{T}_{\text{epoch}}$** | Epoch-indexed fibration base | Discrete monotonic poset $(\mathbb{N}, \le)$ indexing wire schemas and persisted state machines | Permanent wire field tags (`#N`), tombstones (`#k: _`), and epoch-indexed lenses (`EpochLens<V1, V2>`). |
| **$\mathbf{Ref}_{\mathcal{K}, \pi}$** | Meta-level refinement & projection | Proof-evidence lattice $\mathcal{K} = (\text{Trust} < \text{Dst} < \text{Proven})$, trust-zone partial order $Z_A <: Z_B <: Z_C$, dual taint lattice $\mathcal{L}_{\text{taint}} = \mathcal{L}_{\text{CT}} \times \mathcal{L}_{\text{PHI}}$, and deterministic source projection $\pi$ (`GFTSPAN1`) | Trust-zone isolation, anti-laundering evidence composition, Wall 2 certificate checking (`GFC3-v1 Raw`), constant-time & privacy taint isolation, and observability symmetry. |

### 1.2 Proof-Assurance Taxonomy (T0–T3)

To maintain strict terminology fidelity across specifications and mechanized artifacts, all formal claims in this specification adhere to a four-tier assurance taxonomy:

- **T0 (Constant / Schema Parity)**: Mechanical byte-level check of wire constants, tags, and bitmasks between specification and implementation.
- **T1 (Abstract Mechanized Model)**: Standalone mechanized proof (e.g., in Lean 4) over an abstract semantic model establishing design consistency. T1 proofs do **not** establish implementation refinement.
- **T2 (Independent Certificate Checking / Translation Validation)**: Per-compilation export of machine-checkable certificates (`GFC3-v1 Raw`) verified by an independent trusted checker (Wall 2; cf. Pnueli, Siegel & Singerman, TACAS 1998; Necula, PLDI 2000).
- **T3 (Certified Implementation Refinement)**: End-to-end mechanized semantic refinement linking executable compiler/verifier code or emitted machine code to source semantics (e.g., via Charon/Aeneas extraction; Ho & Protzenko, ICFP 2022, or CompCert-style verified compilation; Leroy, CACM 2009).

## 2. Core Syntax, Closed `GiftTy` Universe, and Algebraic Structures

### 2.1 Abstract Syntax of $\lambda_{\text{GUA}}$

Following CBPV, types are partitioned into **value types** $A, B$ and **computation types** $\underline{C}$, and terms into **values** $V$ and **computations** $M$:

```bnf
(* Grades & Resource Semiring Q_4 *)
q ::= 0 | 1 | a | ω | q1 + q2 | q1 · q2 | q1 ⊔ q2 | Φ(ι)

(* Index Terms I_Oct & Constraints φ *)
ι ::= n | x | ι1 + ι2 | ι1 - ι2 | c · ι | len(V)
φ ::= ⊤ | ⊥ | ±ι1 ± ι2 ≤ c | ι1 = ι2 | ι1 ≠ ι2 | φ1 ∧ φ2

(* Zones, Profiles, Epochs & Dual Taint *)
z ::= Z_A | Z_B | Z_C
t ::= n ∈ ℕ
τ_taint ::= (pc_ct ∈ 𝔹, π_phi ∈ {Public, Regulated})

(* Effects & Error Rows E *)
ε ::= ∅ | ⟨ℓ : A ⇝ B⟩ | ε1 ∪ ε2 | ρ

(* Value Types A, B *)
A, B ::= Unit | Never | LinearToken(id)
       | Bool | I_w | U_w | F_32 | F_64
       | Q26_6 | ScaledI64<S> | Decimal<P, S> | Q63_64 | Qty<B, u>
       | { v : B | φ }                        (* Octagonal refinement *)
       | □_q A                                (* Graded resource comonad *)
       | U_z C                                (* Suspended thunk in zone z *)
       | Σ(x :_q A). B                        (* Dependent pair *)
       | Array<A, ι> | Slice<A, ι> | StrUtf8  (* Indexed containers & UTF-8 *)
       | Tuple(A_1, ..., A_n)                 (* Structural product *)
       | Adt_t(c_1: A_1, ..., c_k: A_k)       (* Epoch-indexed Struct/Enum *)
       | Option<A> | Outcome4<A, E>           (* Optionality vs 4-way outcome *)
       | View<A> | FrozenView<A>              (* Scoped read-only views *)
       | BufLease<S, ι> | PortObj<P>          (* Linear I/O lease & port object *)
       | Secret<A> | PrivacyPhi<A>            (* Dual taint modalities *)
       | Untrusted<A> | PtrInt                (* Ingress taint & Zone C pointer *)

(* Computation Types C *)
C ::= F_{ε, t} A                              (* Returner producing A with effects ε at epoch t *)
    | Π(x :_q A). C                           (* Dependent function computation *)
    | C_1 & C_2                               (* Lazy product / port dispatch *)

(* Values V *)
V ::= x | () | lit | box_q(V) | thunk(M) | (V_1, V_2) | inj_i(V) | pack(ι, V)

(* Computations M *)
M ::= return V | force V | λ(x :_q A). M | M V
    | let x = M_1 in M_2 | let box_q(x) = V in M
    | match V { c_i(x_i) => M_i }
    | perform ℓ(V) | handle M with H
    | within B_res { M }                      (* Resource/cost budget scope *)
    | expose_scoped(V, λp. M)                 (* Built-in Rank-2 Secret scope *)
    | migrate_{t1 → t2}(L, V)                 (* EpochLens migration *)
```

### 2.2 Closed `GiftTy` Algebraic Universe (7 Disjoint Strata)

Every static type in the compiler IR (`GiftTy`) and type checker MUST inhabit **exactly one** of the following seven mutually exclusive, collectively exhaustive strata, with a total canonical lowering morphism from monomorphic surface/inference types to `GiftTy`. Duplicate representations of the same semantic type (such as `GenericInst("Outcome4", [T, E])` alongside `Outcome4<T, E>`, or `GenericInst("Slice", [U8])` alongside `ByteSlice`) MUST be canonicalized prior to equality, hashing, or monomorphization.

| Stratum | Exact Variants (Mutually Exclusive) | Internal vs. `GFABI1` Layout & Zone Rule |
| :--- | :--- | :--- |
| **1. Zero-Sized & Bottom** | `Unit` (`ZstImmortal`), `Never` (`!`, uninhabited), `LinearToken(id)` (`ZstLinear`) | Internal: `0B`. `GFABI1`: `Unit` materializes as `1B 0x00` (`ScalarU8`, `0xF6` in `GFCBOR1`); `LinearToken` MUST be rejected across `GFABI1` (`E-ABI-LINEAR-ZST-FORBIDDEN`). |
| **2. Fixed-Width Primitives** | `Bool` (`1B`), `Int(Sign, Width)` (`I8..I128`, `U8..U128`), `Float(Width)` (`F32Total`, `F64Total`) | Power-of-2 size/align; `usize`/`isize`/`f16`/`f128` prohibited. Under default `profile-core`, `F32Total`/`F64Total` are forbidden in $Z_A$/$Z_B$ (`E-ZONE-BOUNDARY`); under `profile-compute`, permitted with IEEE 754-2019 RNE, canonical qNaN, and `CORE-MATH`. |
| **3. Exact Fixed-Point & Units** | `Q26_6` (`4B, align 4`), `ScaledI64<S>` (`8B, align 8`), `Decimal<P, S>` (`16B, align 8`), `Q63_64` (`16B, align 8`), `Qty<B, u>` | `Decimal<P, S>` (shorthand `Decimal<S> ≡ Decimal<38, S>`) MUST satisfy $1 \le P \le 38$ and $0 \le S \le \min(P, 18)$, with `GFABI1` representation `{ lo: u64, hi: i64 }` (`align 8`). `Qty<B, u>` is layout-transparent over `B` (`0B` unit overhead). |
| **4. Views & Fat Pointers** | `StrUtf8`, `Slice<A, ι>` (canonicalizing `ByteSlice ≡ Slice<U8>`), `View<A>`, `FrozenView<A>` | `StrUtf8` and `Slice`: `16B` `FatPtr2x64` `{ ptr, len }`. `View<A>`/`FrozenView<A>`: `8B` `Ptr64` when `A` is sized, `16B` `FatPtr2x64` when `A` is unsized (`StrUtf8`/`Slice`). Raw byte slicing on `StrUtf8` is forbidden (`E-STR-RAW-SLICE`). |
| **5. Algebraic Composites** | `FixedArray<A, ι>`, `Tuple`, nominal `Struct`, nominal tagged `Enum`, `Option<T>`, `Outcome4<T, E>` | `Option<T>` is a distinct 2-variant value-level enum (`None \| Some(T)`, niche-folded internally; `{ tag: U8, pad, payload }` under `GFABI1`). `Outcome4<T, E>` is a distinct 4-variant computation semilattice (`24B` under `GFABI1`). `Option<T>` lifts to `Outcome4<T, Unit>` explicitly via `.ok_or_unit()` or `?`, never via layout aliasing. |
| **6. Modality & Boundary** | `Secret<A>`, `PrivacyPhi<A>`, `Untrusted<A>`, `BufLease<S, ι>`, `PtrInt`, `PortObj<P>` | `Secret<A>`: CT-only, forbidden across `GFABI1` (`E-ABI-SECRET-EXPORT`). `PrivacyPhi<A>`: privacy-governed, orthogonal to `G_CT`. `PtrInt`: $Z_C$ only (`8B`, `E-ZONE-PTRINT-FORBIDDEN` outside $Z_C$). `PortObj<P>`: `16B` `{ data, vtable }`. |
| **7. Computations, Vars & Poison** | `Fn(A) ->_{ε} R`, `GenericParam(id)` (pre-mono only), `Ty::Error` (pre-lowering poison only) | `Fn`: `8B` function pointer (non-capturing) or closure environment struct. `GenericParam` carries three-valued Zone A legality `{Legal, Illegal, ConditionalOnParams}`. `Ty::Error` is absorbing during inference (`unify`/`subtype` succeed, `CapMask::TOP`, grade `1`) to prevent cascading errors and MUST be absent prior to IR/codegen emission. |

**Unified Free Abelian Unit Group ($\mathcal{U}$)**: Every unit tag $u$ in `Qty<B, u>` is an element $(d, \nu) \in \mathbb{Z}^7 \times \mathbb{Z}^{(\mathcal{N})}$, where $d \in [-128, 127]^7$ is the checked SI exponent vector and $\nu : \mathcal{N} \to \mathbb{Z} \setminus \{0\}$ is a canonical sparse map over nominal atoms (`Currency([u8; 3])` ISO-4217 codes and `Custom(u64)`). Addition/subtraction requires $(d_1, \nu_1) = (d_2, \nu_2)$; multiplication adds exponents componentwise (pruning zeros), division subtracts exponents, and exponentiation scales by $k$, enabling compound rates such as `USD / EUR`, `USD / s`, and `USD / kg`.

**MECE Fixed-Point Rounding Modes**: All fixed-point conversions (`Decimal<P, S>`, `ScaledI64<S>`, `Q26_6`, `Q63_64`) MUST distinguish six mutually exclusive rounding modes: `Trunc` (toward $0$), `Floor` (toward $-\infty$), `Ceil` (toward $+\infty$), `HalfEven` (ties to even), `HalfAwayFromZero` (ties away from $0$, e.g., $-1.5 \to -2$), and `HalfUp` (mathematical ties toward $+\infty$, e.g., $-1.5 \to -1$).

**ABI-Sound Monomorphization `ShapeKey`**: When deduplicating monomorphic instantiations, `ShapeKey` MUST distinguish register classes (`I64_GPR`, `U64_GPR`, `F64_FP` MUST NEVER merge), ZST classes (`ZST_IMMORTAL` vs. `ZST_NEVER` vs. `ZST_LINEAR`), pointer widths (`THIN_PTR_64` vs. `FAT_PTR_2X64`), and cryptographic taint (`CT(...)` MUST be preserved on `Secret<T>` and `View<Secret<T>>`).

### 2.3 Resource Grading Semiring $\mathcal{Q}_4 = \{0, 1, \mathbf{a}, \omega\}$

The resource multiplicity carrier is the **4-element partially ordered semiring** $\mathcal{Q}_4 = \{0, 1, \mathbf{a}, \omega\}$, extended with non-negative cost potentials $\mathbb{Q}_{\ge 0}$ when coupled with AARA (see `02_OPERATIONAL_AND_COST_SEMANTICS.md`). Implementations MUST NOT collapse $\mathcal{Q}_4$ into a 3-element total order $\{0 < 1 < \omega\}$:

- **Pure Usage Grades (`{0, 1, ω}`) vs. Affine Slot Grade (`a`)**:
  - `$0$` (Erased / Ghost): Zero runtime consumption; erased before execution.
  - `$1$` (Strict Linear): Consumed **exactly once** on every control-flow path.
  - `$\omega$` (Unrestricted): Consumed zero, one, or many times.
  - `$\mathbf{a}$` (Affine $0..1$): Consumed **at most once** (mutable or optional slot state). Crucially, $0$ and $1$ are **incomparable** ($0 \not\sqsubseteq 1$, $1 \not\sqsubseteq 0$), and their least upper bound across mutually exclusive control-flow branches is $\mathbf{a}$ ($0 \sqcup 1 = \mathbf{a}$).

| Partial Order $\sqsubseteq$ | $0$ | $1$ | $\mathbf{a}$ | $\omega$ | | Join $\sqcup$ (Branch) | $0$ | $1$ | $\mathbf{a}$ | $\omega$ | | Add $+$ (Sequential) | $0$ | $1$ | $\mathbf{a}$ | $\omega$ | | Mul $\cdot$ (Nested) | $0$ | $1$ | $\mathbf{a}$ | $\omega$ |
| :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **$0$** | `T` | `F` | `T` | `T` | | **$0$** | $0$ | $\mathbf{a}$ | $\mathbf{a}$ | $\omega$ | | **$0$** | $0$ | $1$ | $\mathbf{a}$ | $\omega$ | | **$0$** | $0$ | $0$ | $0$ | $0$ |
| **$1$** | `F` | `T` | `T` | `T` | | **$1$** | $\mathbf{a}$ | $1$ | $\mathbf{a}$ | $\omega$ | | **$1$** | $1$ | $\omega$ | $\omega$ | $\omega$ | | **$1$** | $0$ | $1$ | $\mathbf{a}$ | $\omega$ |
| **$\mathbf{a}$** | `F` | `F` | `T` | `T` | | **$\mathbf{a}$** | $\mathbf{a}$ | $\mathbf{a}$ | $\mathbf{a}$ | $\omega$ | | **$\mathbf{a}$** | $\mathbf{a}$ | $\omega$ | $\omega$ | $\omega$ | | **$\mathbf{a}$** | $0$ | $\mathbf{a}$ | $\mathbf{a}$ | $\omega$ |
| **$\omega$** | `F` | `F` | `F` | `T` | | **$\omega$** | $\omega$ | $\omega$ | $\omega$ | $\omega$ | | **$\omega$** | $\omega$ | $\omega$ | $\omega$ | $\omega$ | | **$\omega$** | $0$ | $\omega$ | $\omega$ | $\omega$ |

**Symmetric Branch-Merge & Linear Conservation Enforcement**:
1. When merging mutually exclusive branch contexts $\Gamma_{\text{then}}$ and $\Gamma_{\text{else}}$, any variable absent from one branch defaults to grade $0$ in that branch, yielding $q_{\text{merged}}(x) = q_{\text{then}}(x) \sqcup q_{\text{else}}(x)$.
2. For every strict linear binding (`Box_1` / `BufLease` / `ZstLinear`), whether a function parameter OR a local binding:
   - Merged grade `0` MUST be rejected with `E-MEM-LINEAR-EARLY-EXIT`.
   - Merged grade `a` (split-state drop on one branch) or `ω` (double use) MUST be rejected with `E-MEM-LINEAR-SPLIT-STATE`.
3. **Handler Frame Scaling**: On `handle M with H` where handler `H` invokes continuation `k` with multiplicity $m \in \{1, \mathbf{a}, \omega\}$, every variable $x :_q A$ live across the suspension point MUST satisfy $(m \cdot q_{\text{use}}) \sqsubseteq q$; capturing a $q = 1$ linear binding under $m \in \{\mathbf{a}, \omega\}$ MUST be rejected with `E-EFF-LINEAR-MULTISHOT`.

**Context Operations**: A typing context $\Gamma$ maps variables to graded assumptions $x :_q A$. Context addition $\Gamma_1 +_{\mathcal{Q}} \Gamma_2$ is defined pointwise on matching types with $q_1 + q_2$, and scalar multiplication $q \cdot \Gamma$ multiplies every grade in $\Gamma$ by $q$. Context sub-usage $\Gamma' \sqsubseteq \Gamma$ holds pointwise on grades.

**Comonad Laws**: $\Box_q$ MUST satisfy the graded comonad laws up to definitional equality:
1. Counit (extraction): $\varepsilon_A : \Box_1 A \to A$.
2. Comultiplication (splitting): $\delta_{q,r,A} : \Box_{q \cdot r} A \to \Box_q (\Box_r A)$.
3. Sub-grading (approximation): $q \sqsubseteq r \implies \mathrm{approx}_{q,r} : \Box_r A \to \Box_q A$.

### 2.4 Belnap Effect Bilattice $\mathcal{E}_{(\le_k, \le_t)}$ and `Outcome4`

Every verification predicate and effect-status observation inhabits Belnap's bilattice $\mathcal{B}_4 = \{\bot, \mathbf{f}, \mathbf{t}, \top\}$:

- **Knowledge order ($\le_k$)**: $\bot \le_k \mathbf{f} \le_k \top$ and $\bot \le_k \mathbf{t} \le_k \top$, with consensus $\otimes$ and gullibility $\oplus$.
  - $\bot$: unknown / budget-exhausted (`Unknown`, triggers fail-closed under `--strict`).
  - $\mathbf{t}$: verified satisfiable / proved.
  - $\mathbf{f}$: refuted with counterexample.
  - $\top$: over-constrained / vacuous contradiction (caught by `AntiTautologyWitness` and diagnosed via MARCO MUS).
- **Truth order ($\le_t$)**: $\mathbf{f} \le_t \bot \le_t \mathbf{t}$ and $\mathbf{f} \le_t \top \le_t \mathbf{t}$, with logical meet $\wedge$ and join $\vee$.

Runtime termination outcomes form a totally ordered four-state semilattice **`Outcome4`**:

$$\mathrm{OK}(0) \;\sqsubset\; \mathrm{FAIL}(1) \;\sqsubset\; \mathrm{CANCEL}(2) \;\sqsubset\; \mathrm{HALT}(3)$$

Recoverable errors (`T?` and `?`) MUST map to $\mathrm{FAIL}(1)$; unrecoverable deterministic traps (`ArithFault 0x0010..0x0015`) MUST map to $\mathrm{HALT}(3)$.

## 3. The Three Canonical Bridging Laws

All cross-axis interactions between $\mathcal{Q}_{\text{comonad}}$, $\mathcal{I}_{\text{Oct}}$, $\mathcal{E}_{(\le_k, \le_t)}$, and $\mathcal{T}_{\text{epoch}}$ MUST occur exclusively through the following **three canonical bridging laws**. Ad-hoc cross-axis coupling outside these laws is forbidden.

### 3.1 Bridge Law 1: Potential Bridge ($\Phi : \mathcal{I}_{\text{Oct}} \to \mathcal{Q}_{\text{comonad}}$)

The potential bridge maps covariant index refinements (such as container lengths or loop bounds $\iota \in \mathcal{I}_{\text{Oct}}$) into contravariant resource grades/potentials in $\mathcal{Q}_{\text{comonad}}$ (Hoffmann, Aehlig & Hofmann, TOPLAS 2012):

$$\Phi : \mathcal{I}_{\text{Oct}} \longrightarrow \mathcal{Q}_{\text{comonad}}, \qquad \Phi(\iota) = \sum_{k=0}^{d} c_k \binom{\iota}{k} \quad (c_k \in \mathbb{Q}_{\ge 0},\; d \le 2)$$

**Normative Invariants**:
1. **Monotonicity**: $\mathcal{I}_{\text{Oct}} \models \iota_1 \le \iota_2 \implies \Phi(\iota_1) \sqsubseteq_{\mathcal{Q}} \Phi(\iota_2)$.
2. **Shift Law (Pascal's Identity)**: For every inductive step $\iota' = \iota + 1$,
   $$\binom{\iota + 1}{k} = \binom{\iota}{k} + \binom{\iota}{k - 1}$$
   allowing the compiler to discharge linear and quadratic resource bounds via linear programming without nonlinear arithmetic (`QF_NIA`).
3. **Zero-Index Erasure**: $\mathcal{I}_{\text{Oct}} \models (\iota = 0) \implies \Phi(\iota) = c_0$ (constant base potential only).

### 3.2 Bridge Law 2: Modal Distributive Law ($\lambda_{q,e} : \Box_q \mathbb{T}_e \to \mathbb{T}_{q \cdot e} \Box_q$)

The modal distributive law governs how a graded resource modality $\Box_q$ commutes with an effectful computation monad $\mathbb{T}_\varepsilon$ (representing $U_z(F_{\varepsilon, t} -)$):

$$\lambda_{q,\varepsilon} : \Box_q \mathbb{T}_\varepsilon A \longrightarrow \mathbb{T}_{q \odot \varepsilon} (\Box_q A)$$

where the grade-effect scaling action $q \odot \varepsilon$ is defined by:

$$q \odot \varepsilon \;=\; \begin{cases} \emptyset & \text{if } q = 0 \quad \text{(Ghost Effect Erasure)} \\ \varepsilon & \text{if } q = 1 \quad \text{(Linear Effect Preservation)} \\ \varepsilon \cup \{\mathrm{MaySkip}\} & \text{if } q = \mathbf{a} \quad \text{(Affine Optionality)} \\ \varepsilon^{\star} & \text{if } q = \omega \land \mathrm{Reentrant}(\varepsilon) \quad \text{(Unrestricted Replay)} \end{cases}$$

**Normative Requirements**:
1. **Ghost Effect Erasure ($0 \odot \varepsilon = \emptyset$)**: Computations under grade $q = 0$ (specification/ghost terms) MUST be erased prior to runtime execution and MUST NOT emit observable side effects.
2. **Non-Reentrant Effect Rejection**: If $q = \omega$ and $\neg \mathrm{Reentrant}(\varepsilon)$ (e.g., a one-shot continuation or linear DMA `BufLease` submission), $\lambda_{\omega, \varepsilon}$ is undefined and the type checker MUST reject the program with `E-EFF-NON-REENTRANT` (or `E-EFF-LINEAR-MULTISHOT` for linear handler capture).
3. **Coherence**: $\lambda$ MUST satisfy the monad-comonad distributive compatibility diagrams with $\varepsilon_A$, $\delta_{q,r,A}$, and monadic `return`/`bind` (Power & Watanabe, TCS 2002).

### 3.3 Bridge Law 3: Monotonic Ratchet Bridge ($V_t : \mathcal{S} \to (\mathbb{N}, \ge)$)

The ratchet bridge unifies well-founded termination ranks in $Z_A$, monotonic schema epoch advancement in $\mathcal{T}_{\text{epoch}}$, and anti-laundering evidence composition in $\mathcal{K}$:

$$V_t : \mathcal{S}_{\text{state}} \longrightarrow (\mathbb{N}, >) \times (\mathcal{T}_{\text{epoch}}, \le) \times (\mathcal{K}, \ge)$$

For any recursive transition $(s_1, t_1, k_1) \to (s_2, t_2, k_2)$ inside a well-founded $Z_A$ computation:
1. **Termination Descent**: $\mathrm{rank}(s_2) < \mathrm{rank}(s_1)$ in $(\mathbb{N}, <)$ (or a finite lexicographic product $\mathbb{N}^m$).
2. **Epoch Monotonicity**: $t_1 \le t_2$ (persisted state epochs MUST NEVER regress).
3. **Evidence Infimum (Anti-Laundering)**: For any composition $A \circ B$,
   $$\mathrm{ev}(A \circ B) = \min_{\mathcal{K}}(\mathrm{ev}(A), \mathrm{ev}(B))$$
   Implementations MUST NOT promote `Trust` or `Dst` evidence to `Proven` across any wrapper, effect handler, or verdict multiplexer (`E-VER-EVIDENCE-LAUNDERING`).

## 4. Formal Typing Judgments and Natural Deduction Rules

### 4.1 Judgment Forms

The static semantics employs two mutually recursive judgment forms under graded context $\Gamma$, octagonal path constraint $\Phi \in \mathcal{I}_{\text{Oct}}$, active trust zone $z \in \{Z_A, Z_B, Z_C\}$, current epoch $t \in \mathcal{T}_{\text{epoch}}$, and dual taint state $\tau_{\text{taint}} = (pc_{\text{ct}}, \pi_{\text{phi}}) \in \mathcal{L}_{\text{CT}} \times \mathcal{L}_{\text{PHI}}$:

- **Value judgment**: $\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : A \;\mid\; \kappa$
- **Computation judgment**: $\Gamma;\; \Phi;\; z;\; t;\; (pc_{\text{ct}}, \pi_{\text{phi}}) \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa$

where $\kappa \in \mathcal{L}_{26} \subset \mathbb{B}^5$ is the normalized five-axis type capability vector (Section 5.1).

### 4.2 Structural, Variable, and Resource Rules

$$\frac{0 \cdot \Gamma_1 +_{\mathcal{Q}} (x :_1 A) +_{\mathcal{Q}} 0 \cdot \Gamma_2 \sqsubseteq \Gamma \qquad \Gamma;\; \Phi \vdash A \;\mathrm{wf}}{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} x : A \;\mid\; \kappa(A)} \;\textsc{(T-Var)}$$

$$\frac{\Gamma';\; \Phi;\; z;\; t \vdash_{\text{val}} V : A \;\mid\; \kappa \qquad \Gamma = q \cdot \Gamma'}{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} \mathrm{box}_q(V) : \Box_q A \;\mid\; \kappa(\Box_q A)} \;\textsc{(T-BoxIntro)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t \vdash_{\text{val}} V : \Box_q A \;\mid\; \kappa_1 \qquad \Gamma_2, x :_{q \cdot r} A;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa_2 \qquad \Gamma = r \cdot \Gamma_1 +_{\mathcal{Q}} \Gamma_2}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{let}\;\mathrm{box}_q(x) = V\;\mathrm{in}\;M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa_2} \;\textsc{(T-BoxElim)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa \qquad \Gamma \sqsubseteq \Gamma_1 \qquad \Phi \models \Phi_1 \qquad \varepsilon \subseteq \varepsilon'}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon';\; \phi;\; \kappa} \;\textsc{(T-Sub)}$$

### 4.3 CBPV Return, Sequencing, Thunk, and Application Rules

$$\frac{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : A \;\mid\; \kappa}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{return}\;V : F_{\emptyset, t} A \;\mid\; \emptyset;\; \Phi;\; \kappa} \;\textsc{(T-Return)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M_1 : F_{\varepsilon_1, t} A \;\mid\; \varepsilon_1;\; \Phi_1;\; \kappa_1 \qquad \Gamma_2, x :_1 A;\; \Phi_1;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M_2 : F_{\varepsilon_2, t} B \;\mid\; \varepsilon_2;\; \Phi_2;\; \kappa_2 \qquad \Gamma = \Gamma_1 +_{\mathcal{Q}} \Gamma_2}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{let}\;x = M_1\;\mathrm{in}\;M_2 : F_{\varepsilon_1 \cup \varepsilon_2, t} B \;\mid\; \varepsilon_1 \cup \varepsilon_2;\; \Phi_2;\; \kappa_2} \;\textsc{(T-Let)}$$

$$\frac{\Gamma;\; \Phi;\; z';\; t;\; (\mathrm{false}, \mathrm{Public}) \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa \qquad \forall y \in \mathrm{FV}(M).\; \mathrm{Zone}(\tau_y) \sqsubseteq z'}{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} \mathrm{thunk}(M) : U_{z'} \underline{C} \;\mid\; \kappa(U_{z'} \underline{C})} \;\textsc{(T-Thunk)}$$

$$\frac{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : U_{z'} \underline{C} \;\mid\; \kappa \qquad z' <: z}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{force}\;V : \underline{C} \;\mid\; \mathrm{eff}(\underline{C});\; \Phi;\; \kappa} \;\textsc{(T-Force)}$$

$$\frac{\Gamma, x :_q A;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \lambda(x :_q A).\,M : \Pi(x :_q A).\,\underline{C} \;\mid\; \emptyset;\; \Phi;\; \kappa} \;\textsc{(T-Abs)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : \Pi(x :_q A).\,\underline{C} \;\mid\; \varepsilon_1;\; \Phi_1;\; \kappa_1 \qquad \Gamma_2;\; \Phi_1;\; z;\; t \vdash_{\text{val}} V : A \;\mid\; \kappa_2 \qquad \Gamma = \Gamma_1 +_{\mathcal{Q}} q \cdot \Gamma_2}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M\;V : \underline{C}[V/x] \;\mid\; \varepsilon_1 \cup \mathrm{eff}(\underline{C}[V/x]);\; \Phi_1;\; \kappa(\underline{C}[V/x])} \;\textsc{(T-App)}$$

**Cross-Zone Callback Monotone Capture**: In `T-Thunk` and closure formation, every captured variable $y : \tau_y$ inside a callback in zone $\zeta_{\text{fn}}$ passed to a callee in zone $\zeta_{\text{callee}}$ MUST satisfy $\mathrm{Zone}(\tau_y) \sqsubseteq \zeta_{\text{fn}} \sqsubseteq \zeta_{\text{callee}}$; violations MUST fail closed with `E-ZONE-CAPTURE-VIOLATION`.

### 4.4 Indexed Refinement ($\mathcal{I}_{\text{Oct}}$) and Potential Bridge Rules

$$\frac{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : B \;\mid\; \kappa \qquad \Phi \models_{\mathcal{I}_{\text{Oct}}} \phi[V/v]}{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : \{v : B \mid \phi\} \;\mid\; \kappa} \;\textsc{(T-RefineIntro)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t \vdash_{\text{val}} V : \mathrm{Slice}\langle A, \iota_n \rangle \;\mid\; \kappa_1 \qquad \Gamma_2;\; \Phi;\; z;\; t \vdash_{\text{val}} I : \{v : U_{64} \mid 0 \le v \land v < \iota_n\} \;\mid\; \kappa_2 \qquad \Gamma = \Gamma_1 +_{\mathcal{Q}} \Gamma_2}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{get}(V, I) : F_{\emptyset, t} A \;\mid\; \emptyset;\; \Phi;\; \kappa(A)} \;\textsc{(T-IndexErased)}$$

$$\frac{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : F_{\varepsilon, t} A \;\mid\; \varepsilon;\; \phi;\; \kappa \qquad \mathrm{Cost}(M) \le \Phi(\vec{\iota}) \le B_{\text{res}}}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{within}\;B_{\text{res}}\;\{ M \} : F_{\varepsilon, t} A \;\mid\; \varepsilon;\; \phi;\; \kappa} \;\textsc{(T-Within)}$$

**Exact Bound Arithmetic**: Refinement satisfiability checks over fixed-width integers MUST compute lower/upper bounds in exact `i128` arithmetic (forbidding saturating `i64::MAX + 1` or `i64::MIN - 1` wraparound) and maintain an explicit exclusion set for `!=` predicates so contradictions such as `x > i64::MAX` or `x == c ∧ x != c` are deterministically refuted.

### 4.5 Algebraic Effects, Modal Distribution, Secret Scoping, and Epoch Migration

Every effect $\ell \in \varepsilon$ MUST belong to exactly one of four disjoint **`EffectClass`** partitions:
1. `PureLocal`: Local deterministic computation permitted under $pc_{\text{ct}} = \mathrm{true}$ and inside `expose_scoped`.
2. `ObservableIo`: External I/O, networking, logging, `GFTREC01` tracing, and `CowFallback` allocation — forbidden when $pc_{\text{ct}} = \mathrm{true}$ (`E-OBS-SECRET-LEAK`).
3. `PersistOrCps`: `Cps`, `Yield`, `Persist`, and `GSP2` snapshots — forbidden inside `expose_scoped` (`E-SEC-EXPOSE-CPS`) and whenever $pc_{\text{ct}} = \mathrm{true}$ (`E-SEC-PC-PERSIST`).
4. `NonReentrantLinear`: One-shot DMA/lease submission — forbidden under $q = \omega$ (`E-EFF-LINEAR-MULTISHOT` / `E-EFF-NON-REENTRANT`).

$$\frac{\langle \ell : A \leadsto B \rangle \in \varepsilon \qquad \Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : A \;\mid\; \kappa \qquad (pc_{\text{ct}} = \mathrm{true} \implies \mathrm{class}(\ell) \notin \{\mathrm{ObservableIo}, \mathrm{PersistOrCps}\})}{\Gamma;\; \Phi;\; z;\; t;\; (pc_{\text{ct}}, \pi_{\text{phi}}) \vdash_{\text{comp}} \mathrm{perform}\;\ell(V) : F_{\varepsilon, t} B \;\mid\; \{\ell\};\; \Phi;\; \kappa(B)} \;\textsc{(T-Perform)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : F_{\varepsilon \cup \{\ell\}, t} A \;\mid\; \varepsilon \cup \{\ell\};\; \Phi_1;\; \kappa_1 \qquad \Gamma_2;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{hdl}} H : (\ell, A) \Rightarrow F_{\varepsilon, t} B \qquad \Gamma = \Gamma_1 +_{\mathcal{Q}} \Gamma_2}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{handle}\;M\;\mathrm{with}\;H : F_{\varepsilon, t} B \;\mid\; \varepsilon;\; \Phi_1;\; \kappa(B)} \;\textsc{(T-Handle)}$$

$$\frac{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : \Box_q (U_z F_{\varepsilon, t} A) \;\mid\; \kappa \qquad (q = \omega \implies \mathrm{Reentrant}(\varepsilon))}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{dist}_{q,\varepsilon}(V) : F_{q \odot \varepsilon, t} (\Box_q A) \;\mid\; q \odot \varepsilon;\; \Phi;\; \kappa(\Box_q A)} \;\textsc{(T-DistModal)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t \vdash_{\text{val}} V : \mathrm{Secret}\langle A \rangle \;\mid\; \kappa_1 \qquad \forall \alpha.\; (\Gamma_2, p :_{\mathbf{a}} \mathrm{View}_{\alpha}\langle A \rangle;\; \Phi;\; z;\; t;\; (\mathrm{true}, \pi_{\text{phi}}) \vdash_{\text{comp}} M : F_{\varepsilon, t} B \;\mid\; \varepsilon;\; \Phi_2;\; \kappa_2) \qquad \alpha \notin \mathrm{FTV}(B) \qquad \mathrm{PersistOrCps} \cap \varepsilon = \emptyset}{\Gamma_1 +_{\mathcal{Q}} \Gamma_2;\; \Phi;\; z;\; t;\; (pc_{\text{ct}}, \pi_{\text{phi}}) \vdash_{\text{comp}} \mathrm{expose\_scoped}(V, \lambda p.\,M) : F_{\varepsilon, t} B \;\mid\; \varepsilon;\; \Phi_2;\; \kappa_2} \;\textsc{(T-ExposeScoped)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t_1 \vdash_{\text{val}} V : \mathrm{Adt}_{t_1} \;\mid\; \kappa_1 \qquad \Gamma_2;\; \Phi;\; z;\; t_2 \vdash_{\text{val}} L : \mathrm{EpochLens}\langle \mathrm{Adt}_{t_1}, \mathrm{Adt}_{t_2} \rangle \;\mid\; \kappa_2 \qquad t_1 \le t_2}{\Gamma_1 +_{\mathcal{Q}} \Gamma_2;\; \Phi;\; z;\; t_2;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{migrate}_{t_1 \to t_2}(L, V) : F_{\emptyset, t_2} \mathrm{Adt}_{t_2} \;\mid\; \emptyset;\; \Phi;\; \kappa(\mathrm{Adt}_{t_2})} \;\textsc{(T-EpochMigrate)}$$

In `T-ExposeScoped`, the rigid Rank-2 skolem $\alpha$ MUST NOT appear anywhere inside $B$ (including inside tuples, structs, enums, or closures), preventing structural plaintext exfiltration (`E-OBS-SECRET-LEAK`).

## 5. Principal Inference ($\mathbf{JPI}_5$), Capabilities, Dual Taint, Variance, and Determinism

### 5.1 Five-Axis Type Capability Lattice (`TypeCap5` $\mathcal{L}_{26}$) vs. Execution Authority (`ExecAuth5`)

Gift strictly separates two orthogonal five-bit lattices so type properties and zone authority never collide:

1. **`TypeCap5` ($\kappa(\tau) \in \mathcal{L}_{26} \subset \mathbb{B}^5$)**: Structural capabilities of **value types** $\tau$, derived by conjunction over all fields:
   $$\kappa(\tau) = (\mathrm{Copy},\; \mathrm{Send},\; \mathrm{Codec},\; \mathrm{Persisted},\; \mathrm{PureFrozen}) \in \mathcal{L}_{26}$$
2. **`ExecAuth5` ($\alpha(M) \in \mathbb{B}^5$)**: Ambient execution authority of **computations / zones** $M$:
   $$\alpha(M) = (\mathrm{IO},\; \mathrm{Alloc},\; \mathrm{Panic},\; \mathrm{NonDet},\; \mathrm{ZoneC})$$
   where $Z_A = \texttt{00000}$, $Z_B = \mathrm{IO} \mid \mathrm{Alloc} \mid \mathrm{NonDet}$ (only via explicit `by Eff`), and $Z_C = \texttt{11111}$.

**$\mathcal{L}_{26}$ Sublattice Law & Closure**: Of $2^5 = 32$ bitmasks, 6 states violate the Persistence Implication Law ($\mathrm{Persisted}(\tau) \implies \mathrm{Codec}(\tau) \land \mathrm{Send}(\tau)$). The valid carrier $\mathcal{L}_{26} = \{m \in \mathbb{B}^5 \mid m.\mathrm{Persisted} \implies m.\mathrm{Codec} \land m.\mathrm{Send}\}$ is a **26-element bounded distributive lattice** ($\bot = \emptyset$, $\top = \mathrm{ALL}$) closed under pointwise meet $\land$ and join $\lor$:
- $\forall a, b \in \mathcal{L}_{26}: (a \land b).\mathrm{Persisted} = 1 \implies a.\mathrm{Persisted} = 1 \land b.\mathrm{Persisted} = 1 \implies (a \land b).\mathrm{Codec} = 1 \land (a \land b).\mathrm{Send} = 1$.
- $\forall a, b \in \mathcal{L}_{26}: (a \lor b).\mathrm{Persisted} = 1 \implies a.\mathrm{Persisted} = 1 \lor b.\mathrm{Persisted} = 1 \implies (a \lor b).\mathrm{Codec} = 1 \land (a \lor b).\mathrm{Send} = 1$.

All `TypeCap5` constructors and mutators MUST normalize into $\mathcal{L}_{26}$ (clearing `Persisted` whenever `Codec` or `Send` is absent).

**PureFrozen Closure**:
$$\mathrm{PureFrozen}(\tau) \iff \mathrm{Send}(\tau) \land \neg\mathrm{HasLinear}(\tau) \land \neg\mathrm{HasArena}(\tau) \land \neg\mathrm{HasInteriorMut}(\tau) \land \neg\mathrm{HasFinalizer}(\tau) \land \neg\mathrm{IsSecret}(\tau) \land \neg\mathrm{IsPtrInt}(\tau) \land \neg\mathrm{IsFrozenView}(\tau)$$

**Complete Structural Modifier Stripping Table** (paired with orthogonal `DetHash` and `ZoneA` predicates):

| Structural Modifier | Bits Stripped from $\kappa(\tau) \in \mathcal{L}_{26}$ | `DetHash` | `ZoneA` |
| :--- | :--- | :---: | :---: |
| `non_copy` | `Copy` | unchanged | unchanged |
| `non_send` | `Send \| Persisted \| PureFrozen` | unchanged | unchanged |
| `has_linear` | `Copy \| Codec \| Persisted \| PureFrozen` | `false` | unchanged |
| `has_arena` | `Send \| Codec \| Persisted \| PureFrozen` | `false` | `false` |
| `has_interior_mut` | `Copy \| Persisted \| PureFrozen` | `false` | `false` |
| `has_finalizer` | `Copy \| PureFrozen` | unchanged | unchanged |
| `is_secret` (`CryptoSecret`) | `Copy \| Codec \| Persisted \| PureFrozen` | `false` | unchanged (CT-only) |
| `is_privacy_phi` (`PrivacyPhi`) | `Codec \| Persisted` (unless envelope-wrapped) | unchanged | unchanged (non-CT) |
| `is_ptr_int` | `Codec \| Persisted \| PureFrozen` | `false` | `false` |
| `is_frozen_view` | `Codec \| Persisted \| PureFrozen` | unchanged | unchanged |

### 5.2 Dual Taint Lattice (`CryptoSecret` vs. `PrivacyPhi`)

To prevent false-positive constant-time rejections on regulated business/healthcare data while preserving strict cryptographic side-channel isolation, Gift partitions confidentiality into a **two-axis product lattice** $\mathcal{L}_{\text{taint}} = \mathcal{L}_{\text{CT}} \times \mathcal{L}_{\text{PHI}}$:

| Taint Axis | Surface Modality | Enforcement Mechanism | Branching & Indexing | Logging / Unwrapped Export | Diagnostic Boundary |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`CryptoSecret`** ($\mathcal{L}_{\text{CT}}$) | `Secret<T>` | Sets $pc_{\text{ct}} = \mathrm{true}$; routes enclosing function to `.text.gift_ct` audited by Wall 2 `gift-mk-crypto-ct` (`G-CT-1..4`) | **Forbidden** in $Z_A$ (CT-TSNI: `E-OBS-SECRET-LEAK`); bounded loops in $Z_B$ emit `W-SEC-TERMINATION-CHANNEL` (TINI); indirect calls banned (`E-CT-INDIRECT-CALL`) | Unconditionally forbidden (`!Observe`, `!Persist`, `!Codec`, `!GFABI1`) | `E-SEC-EXPOSE-CPS`, `E-SEC-PC-PERSIST`, `E-SEC-FORBIDDEN-IMPL`, `E-OBS-SECRET-LEAK`, `E-ABI-SECRET-EXPORT` |
| **`PrivacyPhi`** ($\mathcal{L}_{\text{PHI}}$) | `PrivacyPhi<T>` | Sets $\pi_{\text{phi}} = \mathrm{Regulated}$ without setting $pc_{\text{ct}}$; enforces consent/purpose scoping, redaction, and per-subject DEK crypto-shredding | **Permitted** (standard `when`/`match`, UTF-8 checks, and string operations never trigger false `G_CT` rejection) | Raw plaintext forbidden in logs/telemetry (`E-OBS-SECRET-LEAK`) and raw wire export (`E-CAP-NO-CODEC` / `E-ABI-SECRET-EXPORT`); permitted only after authorized redaction or authenticated per-subject DEK envelope wrapping | `E-OBS-SECRET-LEAK`, `E-CAP-NO-CODEC`, `E-ABI-SECRET-EXPORT` |

**Orthogonality Law**: `CryptoSecret` and `PrivacyPhi` compose independently without conflation: $\mathrm{PrivacyPhi}\langle T \rangle \not\le \mathrm{Secret}\langle T \rangle$ and $\mathrm{Secret}\langle T \rangle$ MUST NOT be downgraded to $\mathrm{PrivacyPhi}\langle T \rangle$.

### 5.3 Six Static Execution Boundary Gates

Implementations MUST enforce the following six fail-closed static gates:

| Gate | Boundary | Required Static Condition | Diagnostic |
| :---: | :--- | :--- | :--- |
| **G1** | Persisted CPS Yield | $\forall v \in V_{\text{live\_across\_yield}}.\; \mathrm{Persisted}(\tau_v)$ | `E-CAP-NOT-PERSISTED` |
| **G2** | Fork-Join / Thread Spawn | Captured environment satisfies $\mathrm{Send}$; shared read-only values satisfy $\mathrm{PureFrozen}(T)$ or parent-held `FrozenView<T>` with $\mathrm{Send}(T) \land \neg\mathrm{HasInteriorMut}(T)$ | `E-CAP-NOT-SEND` / `E-MEM-PUREFROZEN-VIOLATION` |
| **G3** | `Secret<T>::expose_scoped` | Built-in Rank-2 non-escaping scope ($\alpha \notin \mathrm{FTV}(B)$); body satisfies $\mathrm{PersistOrCps} \cap \varepsilon = \emptyset$; enclosing function marked CT-tainted and routed exclusively to `.text.gift_ct` | `E-SEC-EXPOSE-CPS` / `E-CT-INDIRECT-CALL` |
| **G4** | $pc_{\text{ct}} = \mathrm{true}$ Context | Scope MUST NOT invoke `PersistOrCps` (`GSP2` snapshot) or `ObservableIo` (`GFTREC01` trace, external I/O, `CowFallback` allocation) | `E-SEC-PC-PERSIST` / `E-OBS-SECRET-LEAK` |
| **G5** | Wire Codec, Hash & Privacy Export | Values passed to `GFCBOR1`/JSON MUST satisfy $\mathrm{Codec}$; deterministic hash inputs MUST satisfy $\mathrm{DetHash}$; `PrivacyPhi<T>` requires redaction or encrypted envelope | `E-CAP-NO-CODEC` / `E-OBS-SECRET-LEAK` |
| **G6** | Zone & `TestOnly` Boundary | $Z_A$ MUST reject all `!ZoneA` types/ports (`PtrInt`, `Atomic`, `Mutex`, `Cell`, `BufLease`, `Arena`, `TestOnly`); all $Z_C$ return values MUST be wrapped in `Untrusted<T>` | `E-ZONE-BOUNDARY` / `E-TEST-DOMAIN-LEAK` |

### 5.4 Variance Lattice $\mathcal{V}$, Directional Subtyping, and Port Object Safety

Variance forms the four-element lattice $(\mathcal{V}, \sqsubseteq, \sqcup, \circ)$ over $\{\mathbf{*}, \mathbf{+}, \mathbf{-}, \mathbf{=}\}$ with $\mathbf{*} \sqsubseteq \mathbf{+} \sqsubseteq \mathbf{=}$, $\mathbf{*} \sqsubseteq \mathbf{-} \sqsubseteq \mathbf{=}$, $\mathbf{+} \sqcup \mathbf{-} = \mathbf{=}$, and composition `outer ∘ inner` (`xform`):

| `outer \ inner` | `*` (Bivariant) | `+` (Covariant) | `-` (Contravariant) | `=` (Invariant) |
| :---: | :---: | :---: | :---: | :---: |
| **`*`** | `*` | `*` | `*` | `*` |
| **`+`** | `*` | `+` | `-` | `=` |
| **`-`** | `*` | `-` | `+` | `=` |
| **`=`** | `*` | `=` | `=` | `=` |

**Normative Built-In Constructor Variances**:
- `Secret<T>`, `PrivacyPhi<T>`, `Untrusted<T>`, `Option<T>`, `Slice<T>`, `Vec<T>`: covariant (`+`) in `T`.
- `View<T>`, `FrozenView<T>`: covariant (`+`) in `T` when $\neg\mathrm{HasInteriorMut}(T)$; invariant (`=`) when `T` is an unconstrained type parameter or has interior mutability (`E-MEM-FROZENVIEW-INTERIORMUT`).
- `Outcome4<T, E>`: covariant (`+, +`) in both `T` and `E`.
- `FixedArray<T, N>`, `Qty<B, u>`: covariant (`+`) in element/base, invariant (`=`) in length/unit.
- `Box_q<A>`: contravariant (`-`) in grade $q$, covariant (`+`) in `A`.
- `EpochLens<V1, V2>`: contravariant (`-`) in `V1`, covariant (`+`) in `V2`.
- `Cell<T>`, `Atomic<T>`, `Mutex<T>`, `Phantom<T>`, `port P<T>`, `BufLease<S, N>`: strictly invariant (`=`).
- Function types $(A) \xrightarrow{\varepsilon} R$: contravariant (`-`) in $A$; covariant (`+`) in $R$ and effect row $\varepsilon$ ($\varepsilon_1 \subseteq \varepsilon_2$).

**Directional Subtyping (`Never` Soundness)**: `Never <: T` holds for every type `T`, whereas `T <: Never` holds **only** when `T == Never` (or `T` is an unbound inference variable unified to `Never`); symmetric unification of `Never` with arbitrary concrete types is forbidden.

Dynamic dispatch via `port P<T>` MUST reject (`E-PORT-NOT-OBJ-SAFE`) any port whose methods take or return bare `Self` by value in non-receiver position, declare method-level type parameters, require `Self: Copy`, or leave `by Eff` open.

### 5.5 Rank-1 Principal Inference ($\mathbf{JPI}_5$) vs. Mandatory Annotation Boundary

1. **MECE Zero-Tax vs. Mandatory Annotation Partition**:

| Category | Exact Language Sites (Mutually Exclusive, Collectively Exhaustive) | Static Rule |
| :--- | :--- | :--- |
| **Zero-Tax Principal Inference** | Local `bind` bindings, non-escaping closures, monomorphic or Rank-1 internal functions, multiplicity grades $q \in \mathcal{Q}_4$, capability vectors $\kappa \in \mathcal{L}_{26}$, octagonal bounds $\phi \in \mathcal{I}_{\text{Oct}}$, monomorphic call-site type arguments | Inferred principally by $\mathbf{JPI}_5$ minimal under $\sqsubseteq$ within `type_ops <= BUDGET` (no user annotations required). |
| **Mandatory Explicit Annotation** | (1) `lib.gift` / `workspace.gift` exported `fn` and `port` signatures (`GFI2-GUA` depth-1 early cutoff), (2) polymorphic recursion (`E-TYP-POLY-RECURSION`), (3) unresolved overloaded `by` port dispatch (`E-TYP-AMBIGUOUS`), (4) non-default `Decimal<P, S>` target scale in `mul`/`div`, (5) `TestOnly` or explicit Zone boundary overrides | Compiler MUST fail closed with the exact registered diagnostic if omitted. |

2. **Principality & Deterministic Complexity Budget**: Except for the single built-in Rank-2 entry point `Secret<T>::expose_scoped`, user code MUST be Rank-1 polymorphic. Because Rank-1 Hindley-Milner `let`-polymorphism unification is **DEXPTIME-complete** in the worst case under nested `let` bindings (Mairson, POPL 1990; Kfoury, Tiuryn & Urzyczyn, POPL 1990), implementations MUST bound unification operations using a deterministic `type_ops` counter and fail closed with `E-TYP-BUDGET-EXCEEDED` (wall-clock timeouts MUST NOT be used).
3. **Static Polymorphic Recursion Check**: Polymorphic recursion MUST be detected statically via Tarjan SCC + negated-edge Bellman-Ford ($O(|V| \cdot |E|)$) over structural type-depth deltas on the generic call graph (`E-TYP-POLY-RECURSION`), backed by a secondary monomorphization depth/count cap (`E-MONO-LIMIT-EXCEEDED`).
4. **Maranget Pattern Exhaustiveness**: Pattern checking MUST treat guarded arms as reachability-checked only (never coverage-contributing), represent integer ranges in `i128` (covering `U64`/`I128`), verify constructor arities before marking variants present, forbid floating-point literal patterns, and enforce a deterministic `pat_ops` step budget (`E-TYP-BUDGET-EXCEEDED`).
5. **RFC 2451 Coherence & Zero Specialization**: An implementation of protocol `P` for ordered type sequence $[T_0, P_1, \dots, P_n]$ is valid iff `P` is local or there exists a local $T_k$ such that no bare uncovered type parameter precedes $T_k$ (`E-COH-ORPHAN`). Overlapping instances (`E-COH-OVERLAP`) and user specialization are prohibited.
6. **Seven Orthogonal Module Subgraphs**: `G_pkg`, `G_layout`, `G_const`, `G_coh`, and `G_abi` (depth-1 nominal cut via `GFI2-GUA`) MUST be strictly acyclic (`E-MOD-PKG-CYCLE`, `E-LAY-INF-SIZE`, `E-CONST-CYCLE`, `E-COH-CYCLE`); `G_mod` permits intra-package cycles; `G_eff` MUST be well-founded in $Z_A$ (`E-EFF-NONTERM`). Wildcard imports (`*`) are prohibited (`E-SYN-WILDCARD-IMPORT`).
7. **Four-Tier Visibility Lattice**: Top-level items inhabit the strict total order $\mathrm{private(\_)} \sqsubset \mathrm{pkg} \sqsubset \mathrm{workspace} \sqsubset \mathrm{public}$, with `lib.gift` (`public`) and `workspace.gift` (`workspace`, never promoted to `public`) as sole export manifests (`E-VIS-LEAK`).
8. **ZST Orthogonal Dichotomy**:
   - **`ZstImmortal`** ($q = \omega$, no destructor side effects): erased to 0B internally; materialized as a 1B `0x00` sentinel (`size=1, align=1`) across `GFABI1` and as 1B `0xF6` in `GFCBOR1`.
   - **`ZstLinear`** ($q = 1$, $\Box_1$): **Late Erasure** — MUST preserve full SSA def-use and linear consumption verification through NLL, Place Trie, and Wall 2 Gate 2, and is erased only at internal backend lowering. Bare `ZstLinear` MUST NOT cross `GFABI1` (`E-ABI-LINEAR-ZST-FORBIDDEN`).
9. **Deterministic Arithmetic**: `usize`/`isize` are prohibited. Unproven arithmetic overflow, division/remainder by zero, signed `MIN / -1`, shift $k \ge W$, and out-of-bounds indexing MUST deterministically trap with `ArithFault` (`0x0010`–`0x0015`, mapped to `Outcome4::HALT`). Floating-point operations (when enabled under `profile-compute`) follow IEEE 754-2019 RNE with canonical quiet NaNs and `CORE-MATH` ($\le 0.5\text{ ULP}$) transcendentals.

## 6. Metatheory: Progress and Preservation

Let $\langle M, \sigma, \kappa_{\text{cost}} \rangle \xrightarrow{\alpha} \langle M', \sigma', \kappa'_{\text{cost}} \rangle$ denote the small-step operational semantics defined in `02_OPERATIONAL_AND_COST_SEMANTICS.md`, where $\sigma$ is the runtime heap/store (tracking Perceus reference counts and `BufLease` states) and $\kappa_{\text{cost}}$ is the cost accumulator.

**Theorem 6.1 (Progress — Normative Specification Target)** `[Target Assurance: T1 Mechanized Model; T3 Open]`.
*If $\emptyset;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : F_{\varepsilon, t} A \;\mid\; \varepsilon;\; \phi;\; \kappa$, $\sigma$ is well-typed under store typing $\Sigma$ ($\Sigma \vdash \sigma$), and $\Phi$ is satisfiable, then exactly one of the following holds:*
1. *$M = \mathrm{return}\;V$ for some value $V$ with $\Sigma \vdash_{\text{val}} V : A$;*
2. *$M$ is a deterministic runtime outcome $M \in \{\mathrm{FAIL}(c), \mathrm{CANCEL}(c), \mathrm{HALT}(c)\}$ (including `ArithFault 0x0010..0x0015`);*
3. *$M = E[\mathrm{perform}\;\ell(V)]$ for an evaluation context $E$ and unhandled effect $\ell \in \varepsilon$; or*
4. *There exist $M', \sigma', \alpha, \kappa'_{\text{cost}}$ such that $\langle M, \sigma, \kappa_{\text{cost}} \rangle \xrightarrow{\alpha} \langle M', \sigma', \kappa'_{\text{cost}} \rangle$.*

**Theorem 6.2 (Preservation & Resource Accounting — Normative Specification Target)** `[Target Assurance: T1 Mechanized Model; T3 Open]`.
*If $\Gamma;\; \Phi;\; z;\; t;\; (pc_{\text{ct}}, \pi_{\text{phi}}) \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa$, $\Sigma \vdash \sigma$, and $\langle M, \sigma, \kappa_{\text{cost}} \rangle \xrightarrow{\alpha} \langle M', \sigma', \kappa'_{\text{cost}} \rangle$, then there exist $\Sigma' \supseteq \Sigma$, $\Phi'$, and $\varepsilon' \subseteq \varepsilon$ such that:*
1. *$\Gamma';\; \Phi';\; z;\; t';\; (pc_{\text{ct}}, \pi_{\text{phi}}) \vdash_{\text{comp}} M' : \underline{C} \;\mid\; \varepsilon';\; \phi;\; \kappa$ with $t \le t'$ (Epoch Monotonicity);*
2. *$\Sigma' \vdash \sigma'$ preserves strict linear ($\Box_1$) conservation — no live $q=1$ heap cell or `BufLease` is duplicated or leaked;*
3. *If $z = Z_A$ and `never: CowClone` holds, then $\kappa'_{\text{cost}}.\mathrm{cow\_bytes} = \kappa_{\text{cost}}.\mathrm{cow\_bytes}$ (Zero Silent Copy);*
4. *If $pc_{\text{ct}} = \mathrm{true}$, then $\alpha$ contains no `ObservableIo` or `PersistOrCps` event (CT-TSNI in $Z_A$; TINI with `W-SEC-TERMINATION-CHANNEL` in $Z_B$);*
5. *If $\pi_{\text{phi}} = \mathrm{Regulated}$ and $pc_{\text{ct}} = \mathrm{false}$, then $\alpha$ emits no unredacted/unencrypted regulated plaintext while permitting non-CT control flow.*

**Theorem 6.3 (Zone A Strong Normalization)** `[Target Assurance: T1 Mechanized Model]`.
*Every well-typed closed $Z_A$ computation with $\varepsilon = \emptyset$ and valid Bridge Law 3 termination rank $V_t$ terminates in a finite number of steps bounded by $\Phi(\vec{\iota})$.*

## 7. Failure Modes, Threat Model, and Non-Goals

Implementations and auditors MUST account for the following explicit boundaries:

1. **Incomplete-by-Design Refinement Decidability (Rice / `QF_NIA`)**: Octagonal constraints (`±x ± y ≤ c`) and `QF_IDL` are decidable in polynomial time ($O(k^3)$ full closure, $O(k^2)$ incremental closure per Chawdhary, Robbins & King, VMCAI 2019), but nonlinear integer arithmetic (`QF_NIA`) and arbitrary universally quantified invariants are undecidable. When `rlimit` or `type_ops` is exhausted, the solver returns Belnap $\bot$ (`Unknown`), which MUST fail closed in $Z_A$ and `--strict` mode.
2. **Model-Code Drift (T1 vs. T3)**: Proving Theorems 6.1–6.3 over an abstract Lean 4 calculus (T1) does **not** prove that a Rust implementation of $\mathbf{JPI}_5$ or `gift-typeck` is bug-free. Until T3 mechanical extraction or per-compilation translation validation covers the type checker and code generator, per-build soundness relies on Wall 2 certificate checking (T2).
3. **Side-Channel Scope of Gate 3 & Gate 4**: The $pc_{\text{ct}}$ judgment enforces program-counter and allocation non-interference at the IR/semantic level. It does **not** defend against speculative/transient microarchitectural attacks (Spectre/Meltdown), physical power/EM side channels (DPA), or CPUs that lack data-independent instruction timing (`DIT`/`DOITM`).

## 8. Normative References

- **Atkey, R.** (2018). *Syntax and Semantics of Quantitative Type Theory*. LICS 2018.
- **Belnap, N. D.** (1977). *A Useful Four-Valued Logic*. In *Modern Uses of Multiple-Valued Logic*, Reidel.
- **Chawdhary, A., Robbins, E., & King, A.** (2019). *Incrementally Closing Octagons*. VMCAI 2019.
- **Hoffmann, J., Aehlig, K., & Hofmann, M.** (2012). *Multivariate Amortized Resource Analysis*. ACM TOPLAS 34(3).
- **Kfoury, A. J., Tiuryn, J., & Urzyczyn, P.** (1990). *ML Typability is DEXPTIME-Complete*. CAAP / POPL 1990.
- **Levy, P. B.** (2003). *Call-By-Push-Value: A Functional/Imperative Synthesis*. Springer.
- **Mairson, H. G.** (1990). *Deciding ML Typability is Complete for Deterministic Exponential Time*. POPL 1990.
- **Miné, A.** (2006). *The Octagon Abstract Domain*. Higher-Order and Symbolic Computation 19(1).
- **Orchard, D., Liepelt, V.-B., & Eades, H.** (2019). *Quantitative Program Reasoning with Graded Modal Types* (Granule). ICFP 2019.
- **Power, J., & Watanabe, H.** (2002). *Combining a Monad and a Comonad*. Theoretical Computer Science 280(1–2).
