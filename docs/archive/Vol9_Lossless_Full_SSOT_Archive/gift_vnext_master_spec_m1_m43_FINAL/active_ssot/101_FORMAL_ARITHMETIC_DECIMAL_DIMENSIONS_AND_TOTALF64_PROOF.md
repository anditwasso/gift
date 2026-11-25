# 101. Formal Proofs of Gift v1.0 Exact Financial Arithmetic, Dimensional Algebra, `TotalF64` Order Theory & Flow-SMT `IntervalCert` Soundness

> **Milestone:** M42 — Deepest Class A Formalization, Track 12 (Pure Design & Formal Math Only — Zero Rust Implementation)  
> **Status:** `v1.0.0-spec-lock` (Class A Irreversible Numeric, Dimensional & Verification Semantics)  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Cross-References:**  
> - `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (`std.num`, `std.money`, `Decimal<S>`, `Money<C>`, `RoundingMode`)  
> - `74_V1_LOCK_EQUALITY_ORDERING_HASHING_AND_NUMERIC_COERCION.md` (`ADR-094` Total `Eq`/`Ord`/`Hash` & `TotalF64`; `ADR-095` Zero-Implicit-Widening & Exact Numerics)  
> - `83_CLASS_A_COMPLETE_THEOREM_CATALOG_AND_MECHANIZATION_BLUEPRINT.md` (Master Theorems `T27`, `T28`)  
> - `91_FORMAL_CORE_LAMBDA_GIFT_SMALL_STEP_SEMANTICS.md` (§3.8 `TotalF64`, `FiniteF64`, Checked Arithmetic & `Decimal<S>`)  
> - `92_FORMAL_CORE_LAMBDA_GIFT_TYPING_AND_EFFECT_JUDGMENTS.md` (§3.2 `Decimal<S>`, `Qty<D, S>`, Abelian Dimension Unification)  
> - `95_FORMAL_WALL2_TCB_SOUNDNESS_AND_GFC1_PROOF_KERNEL.md` (§2.3.8 `0x0B IntervalCert`, `0x08 EuclidScale`)  
> - `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` (Canonical Unified Diagnostic Registry)  
> **TCB & Surface Cost:** **+0 Global Keywords** · **+0 `@` Attributes** · **0-Byte Runtime Dimensional Erasure** · **Zero Floating-Point Arithmetic in Wall 2**

---

## 0. Executive Architecture & Master Theorem Index

Financial ledgers, real-time telemetry, and safety-critical state machines share four recurring classes of catastrophic arithmetic failure in mainstream programming languages:

1. **Silent Double-Rounding & Binary Floating-Point Drift:** Computing monetary quantities in IEEE-754 binary64 (where $0.1_{10}$ is non-terminating) or rounding intermediate decimal products twice breaks exact conservation laws and introduces penny-level bias at scale.
2. **Dimensional & Currency Conflation:** Treating `Money<Usd>`, `Money<Eur>`, `Duration`, and `Rate<Usd, Sec>` as bare scalars permits silent unit confusion (Mars Climate Orbiter / FX cross-currency addition bugs), while carrying runtime unit tags violates `#![no_std]` zero-overhead constraints.
3. **`NaN` / `-0.0` Order-Theory Collapse:** Raw IEEE-754 `F64` violates reflexivity (`NaN != NaN`), antisymmetry, totality, and hash-equality consistency (`-0.0 == +0.0` yet distinct bit patterns), corrupting `BTreeMap`, `Set`, `Map`, and deterministic consensus hashes (`BLAKE3` / `GFCBOR1`).
4. **Unsound Static Range Proofs:** Relying on untrusted abstract-interpretation widening or IEEE-754 rounded interval arithmetic inside a verifier allows overflow-freedom proofs to pass when exact arithmetic overflows.

Gift v1.0 eliminates all four failure classes through four orthogonal, formally proven mathematical pillars established in this document.

### 0.1 Master Theorem Index

| Theorem | Domain | Formal Statement (Summary) | Proof Technique | Engineering Guarantee |
| :--- | :--- | :--- | :--- | :--- |
| **Theorem A1** (§1) | `Decimal<S>` & `Money<C>` | Every `I256`-widened `add`/`sub`/`mul`/`div`/`rescale` computes exact $\mathcal{R}_{\mathrm{HE}}(10^{S_{\text{out}}}(\llbracket a \rrbracket \mathbin{\mathrm{op}_{\mathbb{Q}}} \llbracket b \rrbracket))$ with zero double-rounding and returns `! NumErr.Overflow` iff the exact rounded integer exits $[-2^{127}, 2^{127}-1]$. | Exact $\mathbb{I}_{256}$ bit-width envelope bounds + Euclidean remainder equivalence to $\mathcal{R}_{\mathrm{HE}}$ on $\mathbb{Q}$ | Bit-exact financial parity with exact rational arithmetic $\mathbb{Q}$; zero silent wraparound; exact `@conservation` residual bounds |
| **Theorem A2** (§2) | `Qty<D, S>` & `Money<C>` | Dimensional unification over the free Abelian group $\mathbb{Z}^k$ via Smith Normal Form $UAV = S$ is sound, complete, principal (MGU), and decidable in polynomial time; dimensional parameters erase to $0$ runtime bytes. | Unimodular integer linear algebra ($\mathrm{GL}_m(\mathbb{Z}) \times \mathrm{GL}_p(\mathbb{Z})$), Kannan–Bachem polynomial SNF, erasure bisimulation | `Money<Usd> / Duration == Rate<Usd, Sec>` statically verified; `Usd + Eur` & non-integer roots statically rejected; 0-byte runtime overhead |
| **Theorem A3** (§3) | `TotalF64` | Quarantining all $2^{53}-2$ IEEE-754 `NaN` bit-patterns into `! FloatErr.NaN` and normalizing `-0.0` to `+0.0` yields a canonical domain $\mathbb{T}_{64}$ isomorphic in order to $(\overline{\mathbb{R}}, \le)$ satisfying all Total Order axioms and the `Eq-Ord-Hash` Consistency Law. | Strict injectivity of valuation $\nu : \mathbb{T}_{64} \hookrightarrow \overline{\mathbb{R}}$ + signed-64 order-key isomorphism $\kappa$ | Sound `Eq`/`Ord`/`Hash` for `Map`/`Set`/`BTreeMap`; cross-architecture deterministic wire encoding & `BLAKE3` hashing |
| **Theorem A4** (§4) | Wall 2 `0x0B IntervalCert` | Exact `BigRat` interval arithmetic for $+, -, *$ (and guarded `/`) is sound and sharp; Wall 1 widening ($\nabla$) and narrowing ($\Delta$) discover inductive post-fixpoints whose Wall 2 `0x0B IntervalCert` discharge guarantees $\llbracket e \rrbracket_\rho \in [L_e, U_e] \subseteq [L^*, U^*]$ for all satisfying valuations $\rho$. | Bilinear vertex-extremum theorem on compact rectangles + Galois connection / post-fixpoint induction + DAG structural induction | Zero floating-point soundness leaks in Wall 2; mathematically airtight discharge of nonlinear overflow & range VCs |

### 0.2 Architectural Integration Across Gift v1.0 Zones

```text
+---------------------------------------------------------------------------------+
|                         GIFT v1.0 STATIC TYPE SYSTEM                            |
|  Decimal<S> (0<=S<=18)  |  Money<C> (= opaque Decimal<C.SCALE>)  |  Qty<D, S>  |
|  [Theorem A2: Z^k Smith Normal Form Unification -> 0-Byte Runtime Erasure]      |
+---------------------------------------+-----------------------------------------+
                                        |
              +-------------------------+-------------------------+
              v                                                   v
+-------------------------------------------+   +---------------------------------+
|  EXACT FINANCIAL & FIXED-POINT ARITHMETIC |   |   TOTAL-ORDERED FLOATING POINT  |
|  Storage: I128 in [-2^127, 2^127 - 1]     |   |   F64 --from_f64--> TotalF64    |
|  Compute: Exact I256 Widening + Euclid    |   |   * NaN (2^53-2) -> ! FloatErr  |
|  Rounding: Single-step Banker's (R_HE)    |   |   * -0.0 -> +0.0 (canonical)    |
|  [Theorem A1: Zero Double-Rounding]       |   |   [Theorem A3: Eq-Ord-Hash Law] |
+---------------------+---------------------+   +---------------------------------+
                      |
                      v (Zone A M0-ANF Verification Conditions)
+---------------------------------------------------------------------------------+
|  WALL 1 (Untrusted Flow-SMT)            |  WALL 2 (Trusted GFC1 v2 Kernel)      |
|  Widening (nabla) + Narrowing (Delta)   |  0x0B IntervalCert (Exact BigRat Q)   |
|  Discovers inductive interval invariant |  Checks [L_e, U_e] subset [L*, U*]    |
|  ---- emits ground 0x0B certificate --->|  [Theorem A4: Zero FP Soundness Leak] |
+---------------------------------------------------------------------------------+
```

---

## 1. Theorem A1: Single-Rounding `I256` `Decimal<S>` & `Money<C>` Exactness

### 1.1 Formal Domain, Storage Invariant & Denotation Homomorphism

#### Definition 1.1 (Signed Fixed-Width Integer Domains)
For bit-width $w \in \{128, 256\}$, define the exact signed two's-complement integer interval:
$$\mathbb{I}_w \triangleq \big[-2^{w-1},\; 2^{w-1} - 1\big] \subset \mathbb{Z}$$
Specifically:
- $\mathsf{MIN}_{128} = -2^{127} = -170{,}141{,}183{,}460{,}469{,}231{,}731{,}687{,}303{,}715{,}884{,}105{,}728$
- $\mathsf{MAX}_{128} = 2^{127} - 1 = 170{,}141{,}183{,}460{,}469{,}231{,}731{,}687{,}303{,}715{,}884{,}105{,}727$
- $\mathsf{MIN}_{256} = -2^{255}, \qquad \mathsf{MAX}_{256} = 2^{255} - 1$.

Note the crucial asymmetry: $|\mathsf{MIN}_{128}| = 2^{127} = \mathsf{MAX}_{128} + 1$, whereas in $\mathbb{I}_{256}$ both $2^{127}$ and $2^{254}$ lie strictly inside $[\mathsf{MIN}_{256}, \mathsf{MAX}_{256}]$.

#### Definition 1.2 (`Decimal<S>` & `Money<C>` Representation)
Let $\mathcal{S}_{\text{dec}} \triangleq \{0, 1, \dots, 18\}$ be the frozen Gift v1.0 compile-time scale domain (`const S: U8` with static invariant $0 \le S \le 18$; all theorems below also note exact headroom up to $S \le 28$ where applicable).
1. A value of type `Decimal<S>` is a pair $(m, S)$ where $m \in \mathbb{I}_{128}$ is the unscaled minor-unit mantissa and $S \in \mathcal{S}_{\text{dec}}$ is erased at runtime (only $m$ occupies $16$ bytes).
2. The **exact rational denotation** $\llbracket \cdot \rrbracket_S : \mathsf{Decimal}\langle S \rangle \hookrightarrow \mathbb{Q}$ is the injective map:
   $$\llbracket \mathsf{dec}(m, S) \rrbracket_S \triangleq m \cdot 10^{-S} = \frac{m}{10^S} \in \mathbb{Q}.$$
3. For any currency type $C : \mathsf{Currency}$ with compile-time minor-unit exponent $C.\mathsf{SCALE} \in \mathcal{S}_{\text{dec}}$ (e.g., $\mathsf{Usd}.\mathsf{SCALE} = 2$, $\mathsf{Jpy}.\mathsf{SCALE} = 0$, $\mathsf{Bhd}.\mathsf{SCALE} = 3$, $\mathsf{Btc}.\mathsf{SCALE} = 8$), `Money<C>` is defined as `opaque Decimal<C.SCALE>` with strictly invariant phantom parameter $C$. Its denotation is $\llbracket \mathsf{money}_C(m) \rrbracket = (m \cdot 10^{-C.\mathsf{SCALE}},\, C)$.

#### Definition 1.3 (Exact Rational Banker's Rounding $\mathcal{R}_{\mathrm{HE}}$)
For any exact rational number $q \in \mathbb{Q}$, write $q = n + f$ uniquely where $n = \lfloor q \rfloor \in \mathbb{Z}$ and $f = q - n \in [0, 1)$. The **Banker's Rounding (Round-Half-to-Even)** operator $\mathcal{R}_{\mathrm{HE}} : \mathbb{Q} \to \mathbb{Z}$ is defined by:
$$\mathcal{R}_{\mathrm{HE}}(q) \triangleq \begin{cases} n & \text{if } f < \tfrac{1}{2} \\ n + 1 & \text{if } f > \tfrac{1}{2} \\ n & \text{if } f = \tfrac{1}{2} \land n \equiv 0 \pmod 2 \\ n + 1 & \text{if } f = \tfrac{1}{2} \land n \equiv 1 \pmod 2 \end{cases}$$

For completeness, Gift v1.0 also defines the three deterministic companion rounding operators on $\mathbb{Q}$:
$$\mathcal{R}_{\mathrm{Floor}}(q) \triangleq \lfloor q \rfloor, \qquad \mathcal{R}_{\mathrm{Ceil}}(q) \triangleq \lceil q \rceil, \qquad \mathcal{R}_{\mathrm{Trunc}}(q) \triangleq \mathrm{sgn}(q) \cdot \lfloor |q| \rfloor.$$

#### Proposition 1.1 (Fundamental Properties of $\mathcal{R}_{\mathrm{HE}}$)
For all $q, q_1, q_2 \in \mathbb{Q}$ and $k \in \mathbb{Z}$:
1. **Idempotence on $\mathbb{Z}$:** $\mathcal{R}_{\mathrm{HE}}(k) = k$.
2. **Monotonicity:** $q_1 \le q_2 \implies \mathcal{R}_{\mathrm{HE}}(q_1) \le \mathcal{R}_{\mathrm{HE}}(q_2)$.
3. **Odd Symmetry (Zero Sign Bias):** $\mathcal{R}_{\mathrm{HE}}(-q) = -\mathcal{R}_{\mathrm{HE}}(q)$.
4. **Nearest-Integer Optimality:** $|\mathcal{R}_{\mathrm{HE}}(q) - q| \le \tfrac{1}{2}$, with equality iff $q = k + \tfrac{1}{2}$ for some $k \in \mathbb{Z}$, in which case $\mathcal{R}_{\mathrm{HE}}(q)$ is the unique even integer in $\{k, k+1\}$.

**Proof.**
1. If $q = k \in \mathbb{Z}$, then $n = k$ and $f = 0 < \tfrac{1}{2}$, so $\mathcal{R}_{\mathrm{HE}}(k) = k$.
2. If $\lfloor q_1 \rfloor < \lfloor q_2 \rfloor$, then $\mathcal{R}_{\mathrm{HE}}(q_1) \le \lfloor q_1 \rfloor + 1 \le \lfloor q_2 \rfloor \le \mathcal{R}_{\mathrm{HE}}(q_2)$. If $\lfloor q_1 \rfloor = \lfloor q_2 \rfloor = n$, then $0 \le f_1 \le f_2 < 1$; since the branch predicate choosing $n+1$ over $n$ is monotone in $f$, $\mathcal{R}_{\mathrm{HE}}(q_1) \le \mathcal{R}_{\mathrm{HE}}(q_2)$.
3. If $q = k \in \mathbb{Z}$, $\mathcal{R}_{\mathrm{HE}}(-k) = -k = -\mathcal{R}_{\mathrm{HE}}(k)$. Otherwise $q = n + f$ with $f \in (0, 1)$, so $-q = (-n - 1) + (1 - f)$ with $\lfloor -q \rfloor = -n - 1$ and fractional part $f' = 1 - f \in (0, 1)$.
   - If $f < \tfrac{1}{2}$, then $f' > \tfrac{1}{2}$, so $\mathcal{R}_{\mathrm{HE}}(-q) = (-n - 1) + 1 = -n = -\mathcal{R}_{\mathrm{HE}}(q)$.
   - If $f > \tfrac{1}{2}$, then $f' < \tfrac{1}{2}$, so $\mathcal{R}_{\mathrm{HE}}(-q) = -n - 1 = -(n + 1) = -\mathcal{R}_{\mathrm{HE}}(q)$.
   - If $f = \tfrac{1}{2}$, then $f' = \tfrac{1}{2}$. Notice that $n$ and $-n - 1$ have **opposite parity** ($n + (-n - 1) = -1 \equiv 1 \pmod 2$). If $n$ is even, $-n - 1$ is odd, so $\mathcal{R}_{\mathrm{HE}}(-q) = (-n - 1) + 1 = -n = -\mathcal{R}_{\mathrm{HE}}(q)$. If $n$ is odd, $-n - 1$ is even, so $\mathcal{R}_{\mathrm{HE}}(-q) = -n - 1 = -(n + 1) = -\mathcal{R}_{\mathrm{HE}}(q)$.
4. Immediate from $f \in [0, 1)$ and the four cases of Definition 1.3. $\blacksquare$

---

### 1.2 Exact `I256` Arithmetic Specification & Euclidean Banker's Rounding

#### Definition 1.4 (Exact Euclidean Division-with-Remainder in $\mathbb{I}_{256}$)
For any numerator $N \in \mathbb{I}_{256}$ and strictly positive denominator $D \in \mathbb{I}_{256}$ with $D > 0$, define $(q, r) = \mathsf{edivrem}_{256}(N, D)$ as the unique pair $(q, r) \in \mathbb{Z}^2$ satisfying:
$$N = q \cdot D + r \qquad \text{and} \qquad 0 \le r < D.$$
Explicitly, $q = \lfloor N / D \rfloor \in \mathbb{I}_{256}$ and $r = N - q \cdot D \in [0, D - 1] \subset \mathbb{I}_{256}$.

#### Definition 1.5 (Integer Banker's Rounding Kernel $\mathsf{round\_he}_{256}$)
Given $N \in \mathbb{I}_{256}$ and $D \in \mathbb{I}_{256}$ with $0 < D < 2^{254}$, let $(q, r) = \mathsf{edivrem}_{256}(N, D)$. Define:
$$\mathsf{round\_he}_{256}(N, D) \triangleq \begin{cases} q & \text{if } 2r < D \\ q + 1 & \text{if } 2r > D \\ q & \text{if } 2r = D \land (q \bmod 2 = 0) \\ q + 1 & \text{if } 2r = D \land (q \bmod 2 = 1) \end{cases}$$
*(Since $r < D < 2^{254}$, $2r < 2D < 2^{255} - 1$, so the comparison $2r \lesseqgtr D$ executes entirely inside signed $\mathbb{I}_{256}$ with zero overflow.)*

#### Lemma L1.1 (Exact Equivalence of $\mathsf{round\_he}_{256}$ to $\mathcal{R}_{\mathrm{HE}}$ on $\mathbb{Q}$)
For every $N \in \mathbb{I}_{256}$ and every $D \in \mathbb{I}_{256}$ with $0 < D < 2^{254}$:
$$\mathsf{round\_he}_{256}(N, D) = \mathcal{R}_{\mathrm{HE}}\!\left(\frac{N}{D}\right).$$

**Proof.**
By Definition 1.4, $N = q D + r$ with $0 \le r < D$. Dividing by $D > 0$ in $\mathbb{Q}$ yields:
$$\frac{N}{D} = q + \frac{r}{D}, \qquad 0 \le \frac{r}{D} < 1.$$
Because $q \in \mathbb{Z}$ and $\frac{r}{D} \in [0, 1)$, by uniqueness of the floor decomposition on $\mathbb{Q}$ we have $\lfloor N / D \rfloor = q$ and fractional part $f = \frac{r}{D}$. Multiplying the inequalities $f < \tfrac{1}{2}$, $f > \tfrac{1}{2}$, and $f = \tfrac{1}{2}$ by the strictly positive integer $2D > 0$ preserves order and equality:
$$f < \frac{1}{2} \iff 2r < D, \qquad f > \frac{1}{2} \iff 2r > D, \qquad f = \frac{1}{2} \iff 2r = D.$$
Furthermore, $q \in \mathbb{Z}$ satisfies $q \equiv 0 \pmod 2 \iff (q \bmod 2 = 0)$ and $q \equiv 1 \pmod 2 \iff (q \bmod 2 = 1)$. Every branch of Definition 1.5 therefore matches the corresponding branch of Definition 1.3 identically. Finally, since $N \in [-2^{255}, 2^{255}-1]$ and $D \ge 1$, $|q| \le 2^{255}$, and when $D = 1$, $r = 0$ so $2r = 0 < 1$ and the result is $q = N \in \mathbb{I}_{256}$ (no $q + 1$ increment occurs when $q = 2^{255}-1$). When $D \ge 2$, $q \le \lfloor (2^{255}-1)/2 \rfloor = 2^{254}-1$, so $q + 1 \le 2^{254} < 2^{255}-1$. Thus $\mathsf{round\_he}_{256}(N, D)$ never overflows $\mathbb{I}_{256}$. $\blacksquare$

---

### 1.3 Exact `I256` Algorithms for All Five `Decimal<S>` Operations

Define the range-narrowing guard $\mathsf{narrow}_{128} : \mathbb{Z} \to \mathsf{Decimal}\langle S_{\text{out}} \rangle \;!\; \mathsf{NumErr}$:
$$\mathsf{narrow}_{128}(z, S_{\text{out}}) \triangleq \begin{cases} \mathsf{Ok}(\mathsf{dec}(z, S_{\text{out}})) & \text{if } \mathsf{MIN}_{128} \le z \le \mathsf{MAX}_{128} \\ \mathsf{Fail}(\mathsf{NumErr.Overflow}) & \text{otherwise.} \end{cases}$$

For inputs $a = \mathsf{dec}(m_1, S_1)$ and $b = \mathsf{dec}(m_2, S_2)$ with $m_1, m_2 \in \mathbb{I}_{128}$ and $S_1, S_2, S_{\text{out}} \in \mathcal{S}_{\text{dec}} = \{0, \dots, 18\}$:

1. **Same-Scale Addition (`dec_add<S>`):** Compute $z = m_1 + m_2$ in $\mathbb{I}_{256}$; return $\mathsf{narrow}_{128}(z, S)$.
2. **Same-Scale Subtraction (`dec_sub<S>`):** Compute $z = m_1 - m_2$ in $\mathbb{I}_{256}$; return $\mathsf{narrow}_{128}(z, S)$.
3. **Quantized Multiplication (`dec_mul<S1, S2, Sout>`):**
   Compute the exact product $P = m_1 \cdot m_2 \in \mathbb{I}_{256}$. Let $\Delta = S_1 + S_2 - S_{\text{out}} \in [-18, 36]$.
   - **Case $\Delta > 0$ (scale reduction):** Let $D = 10^\Delta \in \mathbb{I}_{256}$. Compute $z = \mathsf{round\_he}_{256}(P, D)$; return $\mathsf{narrow}_{128}(z, S_{\text{out}})$.
   - **Case $\Delta = 0$ (exact scale match):** Return $\mathsf{narrow}_{128}(P, S_{\text{out}})$.
   - **Case $\Delta < 0$ (scale expansion, $k = -\Delta \in [1, 18]$):** First check $|P| \le \lfloor 2^{127} / 10^k \rfloor$ in $\mathbb{I}_{256}$ (if false, return $\mathsf{Fail}(\mathsf{NumErr.Overflow})$ immediately without multiplying!). Otherwise compute $z = P \cdot 10^k \in \mathbb{I}_{256}$ and return $\mathsf{narrow}_{128}(z, S_{\text{out}})$.
4. **Quantized Division (`dec_div<S1, S2, Sout>`):**
   - If $m_2 = 0$, immediately return $\mathsf{Fail}(\mathsf{NumErr.DivByZero})$.
   - Let $\delta = S_{\text{out}} + S_2 - S_1 \in [-18, 36]$.
   - **Case $\delta \ge 0$:** Form $N_0 = m_1 \cdot 10^\delta \in \mathbb{I}_{256}$ and $D_0 = m_2 \in \mathbb{I}_{256}$.
   - **Case $\delta < 0$:** Form $N_0 = m_1 \in \mathbb{I}_{256}$ and $D_0 = m_2 \cdot 10^{-\delta} \in \mathbb{I}_{256}$.
   - **Sign Normalization (in $\mathbb{I}_{256}$):** Set $(N, D) = (-N_0, -D_0)$ if $D_0 < 0$, else $(N_0, D_0)$, ensuring $D > 0$.
   - Compute $z = \mathsf{round\_he}_{256}(N, D)$; return $\mathsf{narrow}_{128}(z, S_{\text{out}})$.
5. **Quantized Rescale (`dec_rescale<Sin, Sout>`):**
   Let $\Delta = S_{\text{in}} - S_{\text{out}} \in [-18, 18]$.
   - **Case $\Delta > 0$:** Compute $z = \mathsf{round\_he}_{256}(m_1, 10^\Delta)$; return $\mathsf{narrow}_{128}(z, S_{\text{out}})$.
   - **Case $\Delta = 0$:** Return $\mathsf{Ok}(\mathsf{dec}(m_1, S_{\text{out}}))$.
   - **Case $\Delta < 0$:** Compute $z = m_1 \cdot 10^{-\Delta} \in \mathbb{I}_{256}$; return $\mathsf{narrow}_{128}(z, S_{\text{out}})$.

---

#### Lemma L1.2 (Exact `I256` Headroom Envelope — Zero Intermediate Overflow)
For all $m_1, m_2 \in \mathbb{I}_{128}$ and all $S_1, S_2, S_{\text{out}} \in \{0, \dots, 18\}$, every intermediate integer $z, P, N_0, D_0, N, D, 2r$ computed in §1.3 lies strictly within $\mathbb{I}_{256} = [-2^{255}, 2^{255}-1]$, with $0 < D < 2^{254}$ whenever $\mathsf{round\_he}_{256}$ is invoked.

**Proof.**
We use the tight binary bound $10^3 = 1000 < 1024 = 2^{10}$, which gives $10^{18} < 2^{60}$ and $10^{36} < 2^{120}$ (exact values: $\log_2(10^{18}) \approx 59.7947 < 60$, $\log_2(10^{36}) \approx 119.5894 < 120$).

| Operation | Intermediate Quantity | Worst-Case Magnitude Bound | Margin vs. $\mathsf{MAX}_{256} = 2^{255}-1$ |
| :--- | :--- | :--- | :--- |
| `dec_add`, `dec_sub` | $|m_1 \pm m_2|$ | $2^{127} + 2^{127} = 2^{128}$ | $127$ bits spare |
| `dec_mul` (all cases) | $|P| = |m_1 \cdot m_2|$ | $2^{127} \cdot 2^{127} = 2^{254}$ | $2^{254} \le 2^{255} - 1$ ($1$ bit spare!) |
| `dec_mul` ($\Delta > 0$) | $D = 10^\Delta$ ($\Delta \le 36$) | $10^{36} < 2^{120}$ | $D < 2^{120} \ll 2^{254}$ ($134$ bits spare) |
| `dec_mul` ($\Delta < 0$, guarded) | $|P| \cdot 10^k$ after $|P| \le \lfloor 2^{127}/10^k \rfloor$ | $2^{127}$ | $128$ bits spare |
| `dec_div` ($\delta \ge 0$) | $|N| = |m_1| \cdot 10^\delta$ ($\delta \le 36$) | $2^{127} \cdot 10^{36} < 2^{127} \cdot 2^{120} = 2^{247}$ | $8$ bits spare |
| `dec_div` ($\delta \ge 0$) | $D = |m_2|$ | $2^{127}$ | $D \le 2^{127} \ll 2^{254}$ ($127$ bits spare) |
| `dec_div` ($\delta < 0$) | $|N| = |m_1|$ | $2^{127}$ | $128$ bits spare |
| `dec_div` ($\delta < 0$) | $D = |m_2| \cdot 10^{-\delta}$ ($-\delta \le 18$) | $2^{127} \cdot 10^{18} < 2^{127} \cdot 2^{60} = 2^{187}$ | $D < 2^{187} \ll 2^{254}$ ($67$ bits spare) |
| `dec_rescale` ($\Delta > 0$) | $D = 10^\Delta$ ($\Delta \le 18$) | $10^{18} < 2^{60}$ | $D < 2^{60} \ll 2^{254}$ ($194$ bits spare) |
| `dec_rescale` ($\Delta < 0$) | $|m_1| \cdot 10^{-\Delta}$ ($-\Delta \le 18$) | $2^{127} \cdot 10^{18} < 2^{187}$ | $68$ bits spare |

Notice especially the extreme corner case $m_1 = m_2 = \mathsf{MIN}_{128} = -2^{127}$:
- In `dec_mul`, $P = (-2^{127})(-2^{127}) = +2^{254} < 2^{255} - 1 = \mathsf{MAX}_{256}$.
- In `dec_div` sign normalization when $m_2 = -2^{127}$, $-D_0 = +2^{127} \cdot 10^{\max(0, -\delta)} < 2^{187} \ll 2^{255} - 1$ (avoiding the classic `MIN` negation overflow of `I128`).
- In `dec_mul` ($\Delta < 0$), the guard $|P| \le \lfloor 2^{127} / 10^k \rfloor$ ensures $|P| \cdot 10^k \le 2^{127}$, and conversely if $|P| > \lfloor 2^{127} / 10^k \rfloor$, then $|P| \ge \lfloor 2^{127} / 10^k \rfloor + 1 > 2^{127} / 10^k$, so $|P| \cdot 10^k > 2^{127} > \mathsf{MAX}_{128}$ and $-|P| \cdot 10^k < -2^{127} = \mathsf{MIN}_{128}$, meaning the exact product strictly overflows $\mathbb{I}_{128}$ regardless of sign!

Hence zero intermediate overflow occurs in any branch, and $0 < D < 2^{254}$ holds universally. $\blacksquare$

*(Remark on Extended Scale $S \le 28$: If a future edition ever extended $S_{\max}$ to $28$, `dec_mul` still satisfies $|P| \le 2^{254}$ and $D \le 10^{56} < 2^{187} < 2^{254}$, whereas `dec_div` with $\delta = 56$ would require `I320` or pre-reduction since $2^{127} \cdot 10^{56} \approx 2^{313} > 2^{255}$. Locking $\mathcal{S}_{\text{dec}} = \{0, \dots, 18\}$ in Gift v1.0 guarantees that **fixed-size `I256` suffices unconditionally** for all operations without dynamic heap allocation.)*

---

### 1.4 Main Proof of Theorem A1

#### Theorem A1 (Single-Rounding `I256` `Decimal<S>` & `Money<C>` Exactness)
Let $a = \mathsf{dec}(m_1, S_1)$ and $b = \mathsf{dec}(m_2, S_2)$ be arbitrary values of `Decimal<S1>` and `Decimal<S2>` ($S_1, S_2, S_{\text{out}} \in \{0, \dots, 18\}$). For every operation $\mathrm{op} \in \{\mathsf{add}, \mathsf{sub}, \mathsf{mul}, \mathsf{div}, \mathsf{rescale}\}$, let $q_{\text{exact}} \in \mathbb{Q}$ denote the exact rational result (assuming $m_2 \neq 0$ for $\mathsf{div}$), and define the exact target integer mantissa:
$$m^* \triangleq \mathcal{R}_{\mathrm{HE}}\!\left(10^{S_{\text{out}}} \cdot q_{\text{exact}}\right) \in \mathbb{Z}.$$
Then:
1. **(Exact Rational Equivalence & Zero Double-Rounding):**
   $$m^* \in \mathbb{I}_{128} \;\iff\; \mathrm{op}(a, b) = \mathsf{Ok}\big(\mathsf{dec}(m^*, S_{\text{out}})\big).$$
2. **(Complete Overflow & Division-by-Zero Detection — Zero Silent Wraparound):**
   - For $\mathrm{op} = \mathsf{div}$ and $m_2 = 0$: $\mathsf{dec\_div}(a, b) = \mathsf{Fail}(\mathsf{NumErr.DivByZero})$.
   - For all other cases:
     $$m^* \notin \mathbb{I}_{128} \;\iff\; \mathrm{op}(a, b) = \mathsf{Fail}(\mathsf{NumErr.Overflow}).$$
3. **(`Money<C>` Lifting):** Because `Money<C>` is `opaque Decimal<C.SCALE>`, all three guarantees lift identically to `Money<C>` (with `! MoneyErr.Overflow` / `! MoneyErr.DivByZero`).

**Proof.**
By Lemma L1.2, every intermediate arithmetic operation in §1.3 executes without wraparound in $\mathbb{I}_{256}$ and is therefore **homomorphic to exact $\mathbb{Z}$**. We verify $10^{S_{\text{out}}} \cdot q_{\text{exact}} = N / D$ (or exact integer $z$) in every case:

- **Case 1 (`dec_add` / `dec_sub`, $S_1 = S_2 = S_{\text{out}} = S$):**
  $$10^S \cdot q_{\text{exact}} = 10^S \cdot \left(\frac{m_1}{10^S} \pm \frac{m_2}{10^S}\right) = m_1 \pm m_2 \in \mathbb{Z}.$$
  By Proposition 1.1(1), $m^* = \mathcal{R}_{\mathrm{HE}}(m_1 \pm m_2) = m_1 \pm m_2 = z$. $\mathsf{narrow}_{128}(z, S)$ returns $\mathsf{Ok}(\mathsf{dec}(m^*, S))$ iff $m^* \in \mathbb{I}_{128}$ and $\mathsf{Fail}(\mathsf{NumErr.Overflow})$ otherwise.

- **Case 2 (`dec_mul`):**
  $$10^{S_{\text{out}}} \cdot q_{\text{exact}} = 10^{S_{\text{out}}} \cdot \frac{m_1}{10^{S_1}} \cdot \frac{m_2}{10^{S_2}} = m_1 m_2 \cdot 10^{S_{\text{out}} - S_1 - S_2} = P \cdot 10^{-\Delta}.$$
  - If $\Delta > 0$: $10^{S_{\text{out}}} \cdot q_{\text{exact}} = P / 10^\Delta$. By Lemma L1.1 and L1.2, $z = \mathsf{round\_he}_{256}(P, 10^\Delta) = \mathcal{R}_{\mathrm{HE}}(P / 10^\Delta) = m^*$.
  - If $\Delta = 0$: $10^{S_{\text{out}}} \cdot q_{\text{exact}} = P \in \mathbb{Z}$, so $m^* = P$.
  - If $\Delta < 0$ ($k = -\Delta > 0$): $10^{S_{\text{out}}} \cdot q_{\text{exact}} = P \cdot 10^k \in \mathbb{Z}$, so $m^* = P \cdot 10^k$. As shown in Lemma L1.2, the pre-check $|P| \le \lfloor 2^{127}/10^k \rfloor$ rejects iff $|m^*| > 2^{127}$ (which implies $m^* \notin \mathbb{I}_{128}$); when it passes, $z = P \cdot 10^k = m^*$, and $\mathsf{narrow}_{128}$ handles the sole boundary $m^* = +2^{127} \notin \mathbb{I}_{128}$ vs. $m^* = -2^{127} \in \mathbb{I}_{128}$ exactly.

- **Case 3 (`dec_div`, $m_2 \neq 0$):**
  $$10^{S_{\text{out}}} \cdot q_{\text{exact}} = 10^{S_{\text{out}}} \cdot \frac{m_1 / 10^{S_1}}{m_2 / 10^{S_2}} = \frac{m_1 \cdot 10^{S_{\text{out}} + S_2 - S_1}}{m_2} = \frac{m_1 \cdot 10^\delta}{m_2}.$$
  - If $\delta \ge 0$: $N_0 / D_0 = (m_1 \cdot 10^\delta) / m_2$.
  - If $\delta < 0$: $N_0 / D_0 = m_1 / (m_2 \cdot 10^{-\delta})$.
  Sign normalization $(N, D) = (\pm N_0, \pm D_0)$ preserves $N / D = N_0 / D_0 = 10^{S_{\text{out}}} \cdot q_{\text{exact}}$ with $D > 0$. By Lemma L1.1 and L1.2, $z = \mathsf{round\_he}_{256}(N, D) = \mathcal{R}_{\mathrm{HE}}(N / D) = m^*$.

- **Case 4 (`dec_rescale`):**
  $$10^{S_{\text{out}}} \cdot q_{\text{exact}} = 10^{S_{\text{out}}} \cdot \frac{m_1}{10^{S_{\text{in}}}} = m_1 \cdot 10^{-\Delta}.$$
  Identical to Case 2 with $P = m_1$: for $\Delta > 0$, $z = \mathsf{round\_he}_{256}(m_1, 10^\Delta) = m^*$; for $\Delta \le 0$, $z = m_1 \cdot 10^{-\Delta} = m^*$.

In every case, **no intermediate rounding, truncation, or modular reduction occurs** between the exact rational expression $10^{S_{\text{out}}} \cdot q_{\text{exact}}$ and the single application of $\mathcal{R}_{\mathrm{HE}}$. Therefore double-rounding is mathematically impossible, and $\mathsf{narrow}_{128}(m^*, S_{\text{out}})$ decides $m^* \in \mathbb{I}_{128}$ with both soundness and completeness. $\blacksquare$

---

#### Remark 1.1 (Concrete Double-Rounding Counterexample Eliminated by Theorem A1)
Consider multiplying $a = 1.2500001 \in \mathsf{Decimal}\langle 7 \rangle$ by $b = 1.00 \in \mathsf{Decimal}\langle 2 \rangle$ into $\mathsf{Decimal}\langle 1 \rangle$:
- **Double-rounded computation** (e.g., rounding intermediate product to $\mathsf{Decimal}\langle 2 \rangle$ first, then to $\mathsf{Decimal}\langle 1 \rangle$):
  $1.2500001 \xrightarrow{\mathcal{R}_{\mathrm{HE}}(\cdot, 2)} 1.25 \xrightarrow{\mathcal{R}_{\mathrm{HE}}(\cdot, 1)} \mathbf{1.2}$ (**WRONG!**).
- **Gift v1.0 single-rounding `I256` (`dec_mul<7, 2, 1>`):**
  $P = 12{,}500{,}001 \cdot 100 = 1{,}250{,}000{,}100$, $D = 10^{7+2-1} = 10^8$.
  $q = 12$, $r = 50{,}000{,}100$. Since $2r = 100{,}000{,}200 > 100{,}000{,}000 = D$, $\mathsf{round\_he}_{256}$ yields $q + 1 = 13 \implies \mathbf{1.3}$ (**EXACT**).

#### Corollary C1.1 (`Money<C>` Conservation Residual Bounds & Hamilton Largest-Remainder)
When splitting a monetary amount $T = \mathsf{money}_C(m_T)$ across $n \ge 1$ weighted shares $(w_1, \dots, w_n) \in \mathbb{Z}_{>0}^n$ with $W = \sum_{i=1}^n w_i$:
1. Individual rounded shares $a_i = \mathcal{R}_{\mathrm{rm}}(m_T \cdot w_i / W)$ satisfy exact residual $\rho \triangleq m_T - \sum_{i=1}^n a_i$:
   - For $\mathrm{rm} = \mathsf{Floor}$ (or $\mathsf{Trunc}$ with $m_T \ge 0$): $0 \le \rho \le n - 1$.
   - For $\mathrm{rm} = \mathsf{HalfEven}$: $|\rho| \le \lfloor n / 2 \rfloor$.
2. Under **Hamilton Largest-Remainder Allocation** (`std.money.allocate`), computing exact `I256` remainders $r_i = (m_T \cdot w_i) \bmod W$ and distributing the $\rho = m_T - \sum_{i=1}^n \lfloor m_T w_i / W \rfloor \in [0, n-1]$ unit pennies to the $\rho$ shares with largest $(r_i, -i)$ (deterministic index tie-break) satisfies **exact conservation** $\sum_{i=1}^n a_i = m_T$ with zero penny creation or destruction, directly dischargeable via Wall 2 opcode `0x08 EuclidScale`.

---

## 2. Theorem A2: Dimensional Unification via $\mathbb{Z}^k$ Smith Normal Form

### 2.1 The Free Abelian Group of Dimensions $\mathbb{Z}^k$

#### Definition 2.1 (Dimensional Syntax & Free Abelian Semantics)
Let $\mathcal{B} = \{B_1, B_2, \dots, B_k\}$ be the finite set of primitive orthogonal base dimensions declared in a Gift v1.0 program $P$ (for example, ISO currencies $\mathsf{Usd}, \mathsf{Eur}, \mathsf{Jpy}$, physical/operational units $\mathsf{Sec}, \mathsf{Bytes}, \mathsf{Bps}, \mathsf{Meter}, \mathsf{Count}$). Let $\mathcal{V}_{\text{dim}} = \{\alpha_1, \dots, \alpha_p\}$ be dimension variables.

The syntax of dimension expressions $\mathcal{D}$ is:
$$D \in \mathcal{D} \;::=\; \mathbf{1} \;\mid\; B_i \;\mid\; \alpha_j \;\mid\; D_1 \cdot D_2 \;\mid\; D_1 / D_2 \;\mid\; D^n \qquad (n \in \mathbb{Z}).$$

Dimension equality $=_{\text{Dim}}$ is the congruence generated by the **Abelian Group axioms** over $(\mathcal{D}, \cdot, \mathbf{1}, (\cdot)^{-1})$:
$$\begin{aligned}
(D_1 \cdot D_2) \cdot D_3 &=_{\text{Dim}} D_1 \cdot (D_2 \cdot D_3) & D_1 \cdot D_2 &=_{\text{Dim}} D_2 \cdot D_1 \\
D \cdot \mathbf{1} &=_{\text{Dim}} D & D \cdot D^{-1} &=_{\text{Dim}} \mathbf{1} \\
D_1 / D_2 &=_{\text{Dim}} D_1 \cdot D_2^{-1} & D^0 &=_{\text{Dim}} \mathbf{1}, \quad D^{n+m} =_{\text{Dim}} D^n \cdot D^m.
\end{aligned}$$

For closed (variable-free) dimension expressions $\mathcal{D}_{\text{closed}}$, the canonical map $\varphi : \mathcal{D}_{\text{closed}} \to \mathbb{Z}^k$ defined by:
$$\varphi(\mathbf{1}) = \mathbf{0}, \quad \varphi(B_i) = \mathbf{e}_i, \quad \varphi(D_1 \cdot D_2) = \varphi(D_1) + \varphi(D_2), \quad \varphi(D_1 / D_2) = \varphi(D_1) - \varphi(D_2), \quad \varphi(D^n) = n \cdot \varphi(D)$$
induces a **group isomorphism** $\mathcal{D}_{\text{closed}} / {=_{\text{Dim}}} \xrightarrow{\;\sim\;} (\mathbb{Z}^k, +, \mathbf{0}, -)$.

#### Example 2.1 (Gift v1.0 Financial & Systems Dimensional Types in $\mathbb{Z}^k$)
Fix basis ordering $(\mathsf{Usd}, \mathsf{Eur}, \mathsf{Sec}, \mathsf{Bytes}, \mathsf{Bps})$ ($k = 5$):

| Gift v1.0 Type | Dimension Expression $D$ | Vector $\varphi(D) \in \mathbb{Z}^5$ |
| :--- | :--- | :--- |
| `Money<Usd>` (`Qty<Usd, 2>`) | $\mathsf{Usd}$ | $(1, 0, 0, 0, 0)$ |
| `Money<Eur>` (`Qty<Eur, 2>`) | $\mathsf{Eur}$ | $(0, 1, 0, 0, 0)$ |
| `Duration` (`Qty<Sec, 9>`) | $\mathsf{Sec}$ | $(0, 0, 1, 0, 0)$ |
| `Rate<Usd, Sec>` | $\mathsf{Usd} / \mathsf{Sec}$ | $(1, 0, -1, 0, 0)$ |
| `Throughput` | $\mathsf{Bytes} / \mathsf{Sec}$ | $(0, 0, -1, 1, 0)$ |
| `FxRate<Usd, Eur>` | $\mathsf{Eur} / \mathsf{Usd}$ | $(-1, 1, 0, 0, 0)$ |
| `Money<Usd> / Duration` | $\mathsf{Usd} \cdot \mathsf{Sec}^{-1}$ | $(1, 0, -1, 0, 0) = \varphi(\mathsf{Rate}\langle\mathsf{Usd}, \mathsf{Sec}\rangle)$ |
| `Money<Usd> * FxRate<Usd, Eur>` | $\mathsf{Usd} \cdot (\mathsf{Eur}/\mathsf{Usd})$ | $(0, 1, 0, 0, 0) = \varphi(\mathsf{Money}\langle\mathsf{Eur}\rangle)$ |

---

### 2.2 Reduction of Dimensional Unification to Linear Diophantine Systems

Any open dimension expression $D$ over variables $\alpha_1, \dots, \alpha_p$ and basis $B_1, \dots, B_k$ normalizes uniquely in $O(|D|)$ time to:
$$D =_{\text{Dim}} \left(\prod_{j=1}^p \alpha_j^{a_j}\right) \cdot \left(\prod_{i=1}^k B_i^{c_i}\right), \qquad a_j, c_i \in \mathbb{Z}.$$

Therefore, a finite system of $m$ dimensional equality constraints $\mathcal{C} = \{ D_\ell =_{\text{Dim}} D'_\ell \}_{\ell=1}^m$ generated during type inference (from `[T-QTY-ADD]`, `[T-QTY-MUL]`, `[T-QTY-DIV]`, `[T-QTY-SQRT]`, and function applications) reduces identically to the single matrix Diophantine equation over $\mathbb{Z}$:
$$A \mathbf{X} = \mathbf{B}$$
where:
- $A \in \mathbb{Z}^{m \times p}$ has entry $A_{\ell, j}$ equal to the net integer exponent of variable $\alpha_j$ in $D_\ell / D'_\ell$;
- $\mathbf{B} \in \mathbb{Z}^{m \times k}$ has entry $B_{\ell, i}$ equal to the net integer exponent of base dimension $B_i$ in $D'_\ell / D_\ell$;
- $\mathbf{X} \in \mathbb{Z}^{p \times k}$ is the unknown assignment matrix whose $j$-th row $\mathbf{x}_j \in \mathbb{Z}^k$ encodes the ground exponent vector of $\alpha_j$.

**Crucial Structural Observation:** All $k$ basis columns $\mathbf{b}^{(1)}, \dots, \mathbf{b}^{(k)} \in \mathbb{Z}^m$ share the **exact same** coefficient matrix $A \in \mathbb{Z}^{m \times p}$. Consequently, we decompose $A$ **once** via Smith Normal Form, independent of the number of base currencies/units $k$.

---

### 2.3 Smith Normal Form (SNF) Unification Algorithm

#### Theorem 2.1 (Existence of Smith Normal Form over the PID $\mathbb{Z}$)
For every integer matrix $A \in \mathbb{Z}^{m \times p}$, there exist unimodular integer matrices $U \in \mathrm{GL}_m(\mathbb{Z})$ ($\det U = \pm 1$) and $V \in \mathrm{GL}_p(\mathbb{Z})$ ($\det V = \pm 1$) and a unique sequence of positive integers $d_1, \dots, d_r \in \mathbb{Z}_{>0}$ ($r = \mathrm{rank}(A) \le \min(m, p)$) with $d_1 \mid d_2 \mid \cdots \mid d_r$ such that:
$$U A V = S = \begin{pmatrix} \mathrm{diag}(d_1, \dots, d_r) & \mathbf{0}_{r \times (p-r)} \\ \mathbf{0}_{(m-r) \times r} & \mathbf{0}_{(m-r) \times (p-r)} \end{pmatrix}.$$

#### Algorithm 2.1 (`UnifyDimSNF(A, B)`)
1. Compute unimodular $U \in \mathrm{GL}_m(\mathbb{Z})$, $V \in \mathrm{GL}_p(\mathbb{Z})$, and $S = U A V = \mathrm{diag}(d_1, \dots, d_r, 0, \dots, 0)$ via Kannan–Bachem / Storjohann polynomial-time SNF.
2. Compute $\mathbf{C} = U \mathbf{B} \in \mathbb{Z}^{m \times k}$.
3. **Consistency Check (Exact Solvability):**
   - For every row $t \in \{r+1, \dots, m\}$ and every basis $i \in \{1, \dots, k\}$: if $C_{t, i} \neq 0$, return **UNSAT** (`E-TYP-DIM-MISMATCH`).
   - For every row $t \in \{1, \dots, r\}$ and every basis $i \in \{1, \dots, k\}$: if $d_t \nmid C_{t, i}$, return **UNSAT** (`E-TYP-DIM-NON-INTEGER-ROOT`).
4. **Principal MGU Construction:**
   Introduce $p - r$ fresh unconstrained dimension variables $\beta_1, \dots, \beta_{p-r}$. Define the symbolic $p$-vector of dimension expressions $\mathbf{Y}$ by:
   - For $1 \le t \le r$: $Y_t \triangleq \prod_{i=1}^k B_i^{C_{t,i} / d_t}$ (exact closed dimension, since $d_t \mid C_{t,i}$).
   - For $r < t \le p$: $Y_t \triangleq \beta_{t-r}$.
   Return the substitution $\theta$ defined for each $j \in \{1, \dots, p\}$ by:
   $$\theta(\alpha_j) \triangleq \prod_{t=1}^p Y_t^{V_{j, t}} = \left(\prod_{t=r+1}^p \beta_{t-r}^{V_{j,t}}\right) \cdot \left(\prod_{i=1}^k B_i^{\sum_{t=1}^r V_{j,t} (C_{t,i} / d_t)}\right).$$

---

### 2.4 Main Proof of Theorem A2

#### Theorem A2 (Soundness, Completeness, Principality & Polynomial-Time Decidability)
Let $\mathcal{C} = \{ D_\ell =_{\text{Dim}} D'_\ell \}_{\ell=1}^m$ be any finite set of dimensional constraints over $p$ variables and $k$ base dimensions, with matrix form $A \mathbf{X} = \mathbf{B}$.
1. **(Soundness):** If `UnifyDimSNF(A, B)` returns $\theta$, then for every ground instantiation $\tau : \{\beta_1, \dots, \beta_{p-r}\} \to \mathbb{Z}^k$, the composed substitution $\sigma = \tau \circ \theta$ satisfies $A \sigma(\mathbf{X}) = \mathbf{B}$, i.e., $\sigma(D_\ell) =_{\text{Dim}} \sigma(D'_\ell)$ for all $1 \le \ell \le m$.
2. **(Completeness & Principality / MGU):** If there exists *any* integer solution $\mathbf{X}^* \in \mathbb{Z}^{p \times k}$ to $A \mathbf{X}^* = \mathbf{B}$, then `UnifyDimSNF(A, B)` succeeds with $\theta$, and there exists a *unique* specialization $\tau : \{\beta_1, \dots, \beta_{p-r}\} \to \mathbb{Z}^k$ such that $\mathbf{X}^* = \tau \circ \theta$.
3. **(Static Unprovability of Cross-Currency / Non-Integer-Root Violations):**
   - `Money<Usd> + Money<Eur>` generates $0 \cdot \mathbf{X} = \mathbf{e}_{\text{Usd}} - \mathbf{e}_{\text{Eur}} \neq \mathbf{0}$ ($r = 0$, $C_{1,\text{Usd}} = 1 \neq 0$), which is **statically unprovable** (`E-TYP-DIM-MISMATCH`).
   - `sqrt(x: Qty<Meter, 2>)` generates $2 \alpha = \mathbf{e}_{\text{Meter}}$ ($r = 1$, $d_1 = 2$, $C_{1,\text{Meter}} = 1$, $2 \nmid 1$), which is **statically unprovable** (`E-TYP-DIM-NON-INTEGER-ROOT`).
   - `Money<Usd> / Duration == Rate<Usd, Sec>` generates $\mathbf{0} = (\mathbf{e}_{\text{Usd}} - \mathbf{e}_{\text{Sec}}) - (\mathbf{e}_{\text{Usd}} - \mathbf{e}_{\text{Sec}}) = \mathbf{0}$, which is **statically provable** in $O(1)$.
4. **(Polynomial-Time Decidability):** `UnifyDimSNF(A, B)` always terminates in worst-case polynomial time:
   $$T(m, p, k, \|A\|_\infty) = O\!\left(m p \min(m, p) \cdot \mathrm{poly}(\log \|A\|_\infty) + m^2 k + p^2 k\right).$$

**Proof.**
Because $U \in \mathrm{GL}_m(\mathbb{Z})$ and $V \in \mathrm{GL}_p(\mathbb{Z})$ are invertible over $\mathbb{Z}$ ($U^{-1} \in \mathbb{Z}^{m \times m}$, $V^{-1} \in \mathbb{Z}^{p \times p}$), the change of variables $\mathbf{Y} = V^{-1} \mathbf{X} \iff \mathbf{X} = V \mathbf{Y}$ is a **bijection** on $\mathbb{Z}^{p \times k}$. Multiplying $A \mathbf{X} = \mathbf{B}$ on the left by $U$ yields an equivalent system:
$$A \mathbf{X} = \mathbf{B} \;\iff\; U A V (V^{-1} \mathbf{X}) = U \mathbf{B} \;\iff\; S \mathbf{Y} = \mathbf{C}.$$
Writing $S \mathbf{Y} = \mathbf{C}$ row-by-row for each column $i \in \{1, \dots, k\}$:
$$\begin{cases} d_t \cdot Y_{t, i} = C_{t, i} & \text{for } 1 \le t \le r, \\ 0 = C_{t, i} & \text{for } r < t \le m, \\ Y_{t, i} \in \mathbb{Z} \text{ unconstrained} & \text{for } r < t \le p. \end{cases}$$

- **Soundness (1):** If Step 3 succeeds, then $C_{t,i} = 0$ for $t > r$ and $Y_{t,i} = C_{t,i}/d_t \in \mathbb{Z}$ for $1 \le t \le r$. For any assignment $\tau(\beta_{t-r}) = \mathbf{y}_t \in \mathbb{Z}^k$ ($r < t \le p$), the resulting matrix $\mathbf{Y}$ satisfies $S \mathbf{Y} = \mathbf{C}$. Setting $\mathbf{X} = V \mathbf{Y}$ gives $A \mathbf{X} = U^{-1} (U A V) \mathbf{Y} = U^{-1} S \mathbf{Y} = U^{-1} \mathbf{C} = \mathbf{B}$.
- **Completeness & Principality (2):** Conversely, if $A \mathbf{X}^* = \mathbf{B}$ for some $\mathbf{X}^* \in \mathbb{Z}^{p \times k}$, set $\mathbf{Y}^* = V^{-1} \mathbf{X}^* \in \mathbb{Z}^{p \times k}$. Then $S \mathbf{Y}^* = \mathbf{C}$, which forces $C_{t,i} = 0$ for all $t > r$ and $d_t \mid C_{t,i}$ with $Y^*_{t,i} = C_{t,i}/d_t$ for all $1 \le t \le r$. Thus Step 3 necessarily succeeds. Defining $\tau(\beta_{t-r}) \triangleq (\mathbf{Y}^*)_t$ for $r < t \le p$ recovers $\mathbf{X}^* = V \mathbf{Y}^* = \tau \circ \theta$. Uniqueness of $\tau$ follows immediately from the injectivity of $V \in \mathrm{GL}_p(\mathbb{Z})$: if $V \mathbf{Y}_1 = V \mathbf{Y}_2$, then $\mathbf{Y}_1 = \mathbf{Y}_2$, so their free rows $t > r$ are identical.
- **Unprovability (3):** Immediate from the contrapositive of Completeness (2) applied to the three matrices.
- **Polynomial-Time Decidability (4):** Naive Euclidean row/column elimination can cause exponential intermediate coefficient growth, but Kannan & Bachem (1979) and Storjohann (1996) proved that computing the Hermite Normal Form followed by modulo-determinant SNF bounds all intermediate bit-lengths by $O(r \log(r \|A\|_\infty))$ and executes in polynomial time $O(m p \min(m, p) \cdot \mathrm{poly}(\log \|A\|_\infty))$. Computing $\mathbf{C} = U \mathbf{B}$ takes $O(m^2 k)$ integer operations, Step 3 takes $O(m k)$ divisibility checks, and forming $\theta$ takes $O(p r k) \le O(p^2 k)$. Thus dimensional unification is unconditionally decidable in polynomial time. $\blacksquare$

---

### 2.5 Theorem A2': 0-Byte Runtime Erasure Theorem

#### Definition 2.2 (Dimensional Type-Erasure Translation $\mathsf{erase}$)
Define the homomorphic erasure map $\mathsf{erase}(\cdot)$ on types, values, and expressions of Core $\lambda_{\text{Gift}}$:
$$\begin{aligned}
\mathsf{erase}(\mathsf{Qty}\langle D, S \rangle) &= \mathsf{Decimal}\langle S \rangle, & \mathsf{erase}(\mathsf{Money}\langle C \rangle) &= \mathsf{Decimal}\langle C.\mathsf{SCALE} \rangle, \\
\mathsf{erase}(\mathsf{qty}_{D,S}(m)) &= \mathsf{dec}(m, S), & \mathsf{erase}(\mathsf{money}_C(m)) &= \mathsf{dec}(m, C.\mathsf{SCALE}),
\end{aligned}$$
and structurally homomorphic on all other terms, stores $\sigma$, and evaluation contexts $E$, dropping all dimension type arguments $\langle D \rangle$ and currency arguments $\langle C \rangle$ at call sites.

#### Theorem A2' (0-Byte Runtime Erasure & Lockstep Simulation)
1. **(Lockstep Operational Equivalence):** For every well-typed closed expression $\emptyset \vdash e : \tau \;!\; \varepsilon \mid \rho$ and well-typed store $\sigma$:
   $$\langle e, \sigma \rangle \xrightarrow{\alpha} \langle e', \sigma' \rangle \;\iff\; \langle \mathsf{erase}(e), \mathsf{erase}(\sigma) \rangle \xrightarrow{\alpha} \langle \mathsf{erase}(e'), \mathsf{erase}(\sigma') \rangle.$$
2. **(Zero Runtime Memory & Compute Overhead):**
   $$\mathrm{sizeof}\big(\mathsf{Qty}\langle D, S \rangle\big) = \mathrm{sizeof}\big(\mathsf{Money}\langle C \rangle\big) = \mathrm{sizeof}\big(\mathsf{Decimal}\langle S \rangle\big) = \mathrm{sizeof}(\mathsf{I128}) = 16\text{ bytes},$$
   with **0 bytes** of runtime unit/currency tags and **0 runtime branches** for dimensional checking.

**Proof.**
1. By induction on the small-step derivation $\langle e, \sigma \rangle \xrightarrow{\alpha} \langle e', \sigma' \rangle$ in Doc 91. Every primitive arithmetic reduction (`[E-Dec-Rescale]`, `dec_add`, `dec_sub`, `dec_mul`, `dec_div`) depends exclusively on the runtime mantissas $m_1, m_2 \in \mathbb{I}_{128}$ and the compile-time specialized scales $S_1, S_2, S_{\text{out}}$ (which determine the constant power-of-10 shift $10^\Delta$), and **never inspects** the dimension vector $D$ or currency phantom $C$. Because `Qty<D, S>` and `Money<C>` are strictly invariant (`Inv`) and never participate in runtime dynamic dispatch (`dyn` / reflection tags), no reduction rule branches on $D$ or $C$. Thus $\mathsf{erase}$ commutes with every small-step transition in exact 1-to-1 lockstep.
2. Since $\mathsf{erase}(\mathsf{Qty}\langle D, S \rangle) = \mathsf{erase}(\mathsf{Money}\langle C \rangle) = \mathsf{Decimal}\langle S \rangle$, whose sole runtime field is the unscaled mantissa $m \in \mathbb{I}_{128}$, its ABI layout is identically a single 16-byte signed 128-bit integer with zero tag bytes. $\blacksquare$

---

## 3. Theorem A3: `TotalF64` Total Order, Equivalence & Canonical Wire Hashing

### 3.1 IEEE-754 Binary64 Bit-Level Taxonomy & Failure Modes of Raw `F64`

Every 64-bit IEEE-754 binary64 word $b \in \{0, 1\}^{64}$ is uniquely partitioned into sign bit $s = b[63] \in \{0, 1\}$, biased exponent $e = b[62:52] \in \{0, \dots, 2047\}$, and significand fraction $m = b[51:0] \in \{0, \dots, 2^{52}-1\}$:

| Class | Sign $s$ | Exponent $e$ | Fraction $m$ | Bit-Pattern Count | Mathematical Value $\nu(b) \in \overline{\mathbb{R}}$ |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Positive Zero (`+0.0`)** | $0$ | $0$ | $0$ | $1$ (`0x0000_0000_0000_0000`) | $0$ |
| **Negative Zero (`-0.0`)** | $1$ | $0$ | $0$ | $1$ (`0x8000_0000_0000_0000`) | $0$ (duplicate!) |
| **Subnormals** | $0$ or $1$ | $0$ | $1 \le m \le 2^{52}-1$ | $2(2^{52} - 1)$ | $(-1)^s \cdot m \cdot 2^{-1074}$ |
| **Normals** | $0$ or $1$ | $1 \le e \le 2046$ | $0 \le m \le 2^{52}-1$ | $2 \cdot 2046 \cdot 2^{52}$ | $(-1)^s \cdot (1 + m \cdot 2^{-52}) \cdot 2^{e - 1023}$ |
| **Infinities ($\pm\infty$)** | $0$ or $1$ | $2047$ | $0$ | $2$ (`0x7FF0...`, `0xFFF0...`) | $(-1)^s \cdot \infty$ |
| **NaNs (qNaN & sNaN)** | $0$ or $1$ | $2047$ | $1 \le m \le 2^{52}-1$ | $2^{53} - 2$ | **Undefined** ($\notin \overline{\mathbb{R}}$) |

Raw IEEE-754 `F64` violates three foundational algebraic laws required by hash maps, ordered trees, and deterministic consensus:
1. **Reflexivity Failure (`Eq`):** $\mathsf{NaN} =_{\text{IEEE}} \mathsf{NaN}$ is $\mathbf{false}$.
2. **Totality Failure (`Ord`):** $\mathsf{NaN} \le_{\text{IEEE}} x$ and $x \le_{\text{IEEE}} \mathsf{NaN}$ are both $\mathbf{false}$.
3. **`Eq-Hash` Law Failure:** $-0.0 =_{\text{IEEE}} +0.0$ is $\mathbf{true}$, yet raw bit-hashing produces $H(\texttt{0x8000\_0000\_0000\_0000}) \neq H(\texttt{0x0000\_0000\_0000\_0000})$; moreover, $2^{53} - 2$ distinct `NaN` payloads serialize non-canonically across CPUs (x86_64 vs. aarch64 vs. wasm32).

For this reason, Gift v1.0 statically rejects `Eq`, `Ord`, and `Hash` on raw `F64`/`F32` (`E-TYP-FLOAT-NOT-EQ`) and provides `TotalF64`.

---

### 3.2 Canonical Construction, Representation Invariant & Order Key

#### Definition 3.1 (`TotalF64` Quarantined Construction & Canonical Domain $\mathbb{T}_{64}$)
Define the `NaN` predicate $\mathsf{is\_nan64}(b) \iff (b[62:52] = \texttt{0x7FF}) \land (b[51:0] \neq 0)$. The sole constructor of `TotalF64` is:
$$\mathsf{TotalF64.from\_f64}(b) \triangleq \begin{cases} \mathsf{Fail}(\mathsf{FloatErr.NaN}) & \text{if } \mathsf{is\_nan64}(b) \\ \mathsf{Ok}\big(\mathsf{TotalF64}(\texttt{0x0000\_0000\_0000\_0000})\big) & \text{if } b = \texttt{0x8000\_0000\_0000\_0000} \\ \mathsf{Ok}\big(\mathsf{TotalF64}(b)\big) & \text{otherwise.} \end{cases}$$

The **canonical `TotalF64` bit-domain** is therefore:
$$\mathbb{T}_{64} \triangleq \big\{ b \in \{0,1\}^{64} \;\big|\; \neg \mathsf{is\_nan64}(b) \;\land\; b \neq \texttt{0x8000\_0000\_0000\_0000} \big\},$$
with exact cardinality $|\mathbb{T}_{64}| = 2^{64} - (2^{53} - 2) - 1 = 2^{64} - 2^{53} + 1$.

Every arithmetic operation $\oplus \in \{+, -, *, /\}$ on `TotalF64` executes IEEE-754 binary64 round-to-nearest-even and passes the resulting bit-pattern through $\mathsf{TotalF64.from\_f64}$ (so undefined operations such as $+\infty - (+\infty)$, $0.0 / 0.0$, or $\infty \cdot 0.0$ deterministically yield $\mathsf{Fail}(\mathsf{FloatErr.NaN})$, and any $-0.0$ result normalizes to $+0.0$). By induction on expression construction, **every value of type `TotalF64` satisfies $b \in \mathbb{T}_{64}$**.

#### Definition 3.2 (`TotalF64` Signed Order Key $\kappa$, `Eq`, `Ord`, and Canonical Wire `Hash`)
For $b \in \mathbb{T}_{64}$ with sign bit $s = b[63]$ and lower 63-bit unsigned magnitude $u = \mathrm{uint63}(b[62:0]) \in [0, \texttt{0x7FF0\_0000\_0000\_0000}]$:
1. **Order Key $\kappa : \mathbb{T}_{64} \to \mathbb{I}_{64}$:**
   $$\kappa(b) \triangleq \mathrm{to\_i64}\!\left(b \oplus \begin{cases} \texttt{0x0000\_0000\_0000\_0000} & \text{if } b[63] = 0 \\ \texttt{0x7FFF\_FFFF\_FFFF\_FFFF} & \text{if } b[63] = 1 \end{cases}\right).$$
2. **Equality:** $a =_{\mathbb{T}} b \;\triangleq\; (a =_{\text{bv64}} b)$.
3. **Ordering:** $a \le_{\mathbb{T}} b \;\triangleq\; (\kappa(a) \le_{\mathbb{Z}} \kappa(b))$, and $\mathrm{cmp}(a, b) \;\triangleq\; \mathrm{cmp}_{\mathbb{Z}}(\kappa(a), \kappa(b)) \in \{\mathsf{Lt}, \mathsf{Eq}, \mathsf{Gt}\}$.
4. **Canonical Wire Encoding & Hashing:**
   $$\mathsf{enc}_{\text{wire}}(b) \triangleq \mathsf{to\_le\_bytes}_8(b) \in \{0, \dots, 255\}^8, \qquad \mathrm{hash}(b) \triangleq H\big(\mathsf{enc}_{\text{wire}}(b)\big),$$
   where $H$ is any deterministic cryptographic or keyed hash function (`BLAKE3` for content-addressed wire/DST hashes, `SipHash` for in-memory hash tables).

---

#### Lemma L3.1 (Closed-Form Value & Strict Monotonicity of $\kappa$ vs. $\nu$)
For every $b = (s, u) \in \mathbb{T}_{64}$:
1. **Exact Closed Form of $\kappa$:**
   $$\kappa(b) = \begin{cases} u & \text{if } s = 0 \quad (\text{range } [0,\; 2^{63} - 2^{52}]) \\ -1 - u & \text{if } s = 1 \quad (\text{range } [-2^{63} + 2^{52} - 1,\; -2]). \end{cases}$$
2. **Strict Order-Isomorphism with Extended Reals $(\overline{\mathbb{R}}, <)$:**
   For all $a, b \in \mathbb{T}_{64}$:
   $$\nu(a) <_{\overline{\mathbb{R}}} \nu(b) \;\iff\; \kappa(a) <_{\mathbb{Z}} \kappa(b), \qquad \text{and} \qquad \nu(a) =_{\overline{\mathbb{R}}} \nu(b) \;\iff\; \kappa(a) =_{\mathbb{Z}} \kappa(b) \;\iff\; a =_{\text{bv64}} b.$$

**Proof.**
1. **Closed form:**
   - If $s = 0$, $b \oplus 0 = b$ has sign bit $0$ and lower 63 bits $u$, so its signed 64-bit two's-complement integer value is $+u$. Since $b \in \mathbb{T}_{64}$ excludes NaNs, $0 \le u \le \texttt{0x7FF0\_0000\_0000\_0000} = 2^{63} - 2^{52}$.
   - If $s = 1$, $b \oplus \texttt{0x7FFF\_FFFF\_FFFF\_FFFF}$ preserves sign bit $1$ and replaces the lower 63 bits $u$ with their bitwise complement $\tilde{u} = (2^{63} - 1) - u$. By definition of 64-bit two's complement, a word with sign bit $1$ and lower 63 bits $\tilde{u}$ represents the signed integer:
     $$-2^{63} + \tilde{u} = -2^{63} + (2^{63} - 1 - u) = -1 - u.$$
     Because $-0.0$ ($s = 1, u = 0$) is **excluded** from $\mathbb{T}_{64}$, every $b \in \mathbb{T}_{64}$ with $s = 1$ satisfies $1 \le u \le 2^{63} - 2^{52}$, hence $-2^{63} + 2^{52} - 1 \le \kappa(b) \le -2$.

2. **Strict Order-Isomorphism:**
   First, for non-negative values ($s = 0$), IEEE-754 binary64 assigns unsigned magnitude $u = e \cdot 2^{52} + m$ so that $u \mapsto \nu(0, u)$ is **strictly increasing** from $u = 0 \mapsto 0$, through subnormals ($e = 0, m \in [1, 2^{52}-1]$ mapping strictly into $(0, 2^{-1022})$), through normals ($e \in [1, 2046]$ where $(1 + m \cdot 2^{-52}) 2^{e-1023} \in [2^{e-1023}, 2^{e-1022})$ is strictly increasing in $(e, m)$ lexicographically), up to $u = 2^{63} - 2^{52} \mapsto +\infty$.
   Second, for strictly negative values ($s = 1, u \ge 1$), $\nu(1, u) = -\nu(0, u) < 0$. Therefore:
   $$\nu(1, u_1) < \nu(1, u_2) \;\iff\; \nu(0, u_1) > \nu(0, u_2) \;\iff\; u_1 > u_2 \;\iff\; -1 - u_1 < -1 - u_2 \;\iff\; \kappa(1, u_1) < \kappa(1, u_2).$$
   Third, for cross-sign pairs ($s_a = 1, s_b = 0$): $\nu(a) < 0 \le \nu(b)$, and simultaneously $\kappa(a) \le -2 < 0 \le \kappa(b)$ (with a clean strict gap at $-1$, which was occupied by the quarantined `-0.0`).
   Combining all three cases proves $\nu(a) <_{\overline{\mathbb{R}}} \nu(b) \iff \kappa(a) <_{\mathbb{Z}} \kappa(b)$.
   Finally, by trichotomy of $<_{\overline{\mathbb{R}}}$ and $<_{\mathbb{Z}}$, $\nu(a) = \nu(b) \iff \kappa(a) = \kappa(b)$, and since $\kappa$ is injective on $\mathbb{T}_{64}$ (disjoint ranges $[-2^{63}+2^{52}-1, -2]$ for $s=1$ and $[0, 2^{63}-2^{52}]$ for $s=0$, each affine-injective in $u$), $\kappa(a) = \kappa(b) \iff a =_{\text{bv64}} b$. $\blacksquare$

---

### 3.3 Main Proof of Theorem A3

#### Theorem A3 (`TotalF64` Total Order, Equivalence & Canonical Wire Hashing)
On the domain $\mathbb{T}_{64}$ of `TotalF64` values:
1. **(Total Order Axioms):** $(\mathbb{T}_{64}, \le_{\mathbb{T}})$ is a strict **Total Order** (linear order):
   - **Reflexivity:** $\forall a \in \mathbb{T}_{64}.\; a \le_{\mathbb{T}} a$.
   - **Antisymmetry:** $\forall a, b \in \mathbb{T}_{64}.\; (a \le_{\mathbb{T}} b \land b \le_{\mathbb{T}} a) \implies a =_{\mathbb{T}} b$.
   - **Transitivity:** $\forall a, b, c \in \mathbb{T}_{64}.\; (a \le_{\mathbb{T}} b \land b \le_{\mathbb{T}} c) \implies a \le_{\mathbb{T}} c$.
   - **Totality (Connexity):** $\forall a, b \in \mathbb{T}_{64}.\; a \le_{\mathbb{T}} b \lor b \le_{\mathbb{T}} a$.
   Moreover, its order matches the exact mathematical extended real line:
   $$-\infty <_{\mathbb{T}} -\text{fin} <_{\mathbb{T}} +0.0 <_{\mathbb{T}} +\text{fin} <_{\mathbb{T}} +\infty.$$
2. **(Equivalence Relation):** $=_{\mathbb{T}}$ is reflexive, symmetric, and transitive on $\mathbb{T}_{64}$, and agrees identically with mathematical equality $\nu(a) =_{\overline{\mathbb{R}}} \nu(b)$.
3. **(`Eq-Ord-Hash` Consistency Law):** For all $a, b \in \mathbb{T}_{64}$:
   $$a =_{\mathbb{T}} b \;\iff\; \mathrm{cmp}(a, b) = \mathsf{Eq} \qquad \text{and} \qquad a =_{\mathbb{T}} b \;\implies\; \mathrm{hash}(a) = \mathrm{hash}(b).$$
4. **(Canonical Cross-Architecture Wire Determinism):** For any two raw `F64` inputs $x, y$ with $\neg\mathsf{is\_nan64}(x), \neg\mathsf{is\_nan64}(y)$ and $\nu(x) = \nu(y)$ (including $x = -0.0, y = +0.0$), their constructed `TotalF64` values $a, b$ satisfy $\mathsf{enc}_{\text{wire}}(a) = \mathsf{enc}_{\text{wire}}(b)$ bit-for-bit across all target architectures (x86_64, aarch64, riscv64, wasm32).

**Proof.**
1. **Total Order:** By Definition 3.2, $a \le_{\mathbb{T}} b \iff \kappa(a) \le_{\mathbb{Z}} \kappa(b)$. Since $(\mathbb{Z}, \le_{\mathbb{Z}})$ is a total order:
   - *Reflexivity:* $\kappa(a) \le_{\mathbb{Z}} \kappa(a) \implies a \le_{\mathbb{T}} a$.
   - *Antisymmetry:* $a \le_{\mathbb{T}} b \land b \le_{\mathbb{T}} a \implies \kappa(a) \le_{\mathbb{Z}} \kappa(b) \land \kappa(b) \le_{\mathbb{Z}} \kappa(a) \implies \kappa(a) = \kappa(b)$. By Lemma L3.1(2), $\kappa$ is injective on $\mathbb{T}_{64}$, so $a =_{\text{bv64}} b$, i.e., $a =_{\mathbb{T}} b$.
   - *Transitivity:* $\kappa(a) \le_{\mathbb{Z}} \kappa(b) \land \kappa(b) \le_{\mathbb{Z}} \kappa(c) \implies \kappa(a) \le_{\mathbb{Z}} \kappa(c) \implies a \le_{\mathbb{T}} c$.
   - *Totality:* For any $a, b \in \mathbb{T}_{64}$, $\kappa(a), \kappa(b) \in \mathbb{Z}$, so $\kappa(a) \le_{\mathbb{Z}} \kappa(b) \lor \kappa(b) \le_{\mathbb{Z}} \kappa(a)$, yielding $a \le_{\mathbb{T}} b \lor b \le_{\mathbb{T}} a$.
   Agreement with $-\infty < -\text{fin} < +0.0 < +\text{fin} < +\infty$ is immediate from Lemma L3.1(2).
2. **Equivalence:** $=_{\mathbb{T}}$ is bit-vector identity $=_{\text{bv64}}$, which is trivially an equivalence relation; agreement with $\nu(a) =_{\overline{\mathbb{R}}} \nu(b)$ is Lemma L3.1(2).
3. **`Eq-Ord-Hash` Consistency:**
   - $\mathrm{cmp}(a, b) = \mathsf{Eq} \iff \kappa(a) =_{\mathbb{Z}} \kappa(b) \iff a =_{\text{bv64}} b \iff a =_{\mathbb{T}} b$ (by Lemma L3.1(2)).
   - $a =_{\mathbb{T}} b \implies a =_{\text{bv64}} b \implies \mathsf{to\_le\_bytes}_8(a) = \mathsf{to\_le\_bytes}_8(b) \implies H(\mathsf{enc}_{\text{wire}}(a)) = H(\mathsf{enc}_{\text{wire}}(b))$ by referential transparency (determinism) of $H$.
4. **Canonical Wire Determinism:** Because $\mathsf{TotalF64.from\_f64}$ maps both `0x8000_0000_0000_0000` (`-0.0`) and `0x0000_0000_0000_0000` (`+0.0`) to `0x0000_0000_0000_0000`, and $\nu$ is strictly injective on $\mathbb{T}_{64}$ (Lemma L3.1(2)), $\nu(x) = \nu(y) \implies a =_{\text{bv64}} b \implies \mathsf{to\_le\_bytes}_8(a) = \mathsf{to\_le\_bytes}_8(b)$ regardless of host endianness or CPU floating-point NaN payload conventions. $\blacksquare$

#### Remark 3.1 (Companion `FiniteF64` Sub-Domain & Bit-Preserving `IEEE754TotalOrder`)
1. **`FiniteF64` Refinement:** `FiniteF64` is the strict subset $\mathbb{F}_{64}^{\text{fin}} = \mathbb{T}_{64} \setminus \{-\infty, +\infty\}$ obtained by additionally quarantining $\pm\infty$ into `! FloatErr.NonFinite`. Because $\mathbb{F}_{64}^{\text{fin}} \subset \mathbb{T}_{64}$, Theorem A3 holds verbatim for `FiniteF64` as a restricted sub-order isomorphic to $(\nu(\mathbb{F}_{64}^{\text{fin}}), \le_{\mathbb{R}})$.
2. **Comparison with IEEE-754-2019 `totalOrder`:** Where raw wire-level archival inspection needs to distinguish `-0.0 < +0.0` or preserve a canonicalized quiet NaN (`0x7FF8_0000_0000_0000`) above $+\infty$ (Doc 91 §3.8.1), the same order-key function $\kappa$ extends directly to $\mathbb{T}_{64} \cup \{\texttt{0x8000\_0000\_0000\_0000}, \texttt{0x7FF8\_0000\_0000\_0000}\}$ by mapping `-0.0` to $-1$ and canonical `qNaN` to $2^{63} - 2^{51}$. For standard Gift v1.0 application and Zone A/B collections (`Map`, `Set`, `BTreeMap`, `GFCBOR1`), `TotalF64` uses the Theorem A3 quarantined domain $\mathbb{T}_{64}$ so `NaN` can never silently enter a data structure and `-0.0` never creates duplicate keys.

---

## 4. Theorem A4: Flow-SMT `IntervalCert` (`0x0B`) Soundness

### 4.1 Exact Rational Interval Lattice $(\mathcal{I}_{\overline{\mathbb{Q}}}, \sqsubseteq)$

#### Definition 4.1 (Exact Rational Intervals & Concretization)
Let $\overline{\mathbb{Q}} \triangleq \mathbb{Q} \cup \{-\infty, +\infty\}$ with $-\infty < q < +\infty$ for all $q \in \mathbb{Q}$. Define the **interval abstract domain**:
$$\mathcal{I}_{\overline{\mathbb{Q}}} \triangleq \{\bot\} \;\cup\; \big\{ [a, b] \;\big|\; a \in \mathbb{Q} \cup \{-\infty\},\; b \in \mathbb{Q} \cup \{+\infty\},\; a \le b \big\},$$
and its **finite (bounded) sub-domain** $\mathcal{I}_{\mathbb{Q}} \triangleq \{ [a, b] \in \mathcal{I}_{\overline{\mathbb{Q}}} \mid a, b \in \mathbb{Q} \} \cup \{\bot\}$ (used in Wall 2 `0x0B IntervalCert`, where every endpoint is stored as a canonical normalized `BigRat` fraction $p/q$ with $q \in \mathbb{Z}_{>0}, \gcd(|p|, q) = 1$).

The **concretization function** $\gamma : \mathcal{I}_{\overline{\mathbb{Q}}} \to \mathcal{P}(\mathbb{Q})$ and **abstraction function** $\alpha : \mathcal{P}(\mathbb{Q}) \to \mathcal{I}_{\overline{\mathbb{Q}}}$ form a Galois connection $(\mathcal{P}(\mathbb{Q}), \subseteq) \underset{\alpha}{\overset{\gamma}{\leftrightarrows}} (\mathcal{I}_{\overline{\mathbb{Q}}}, \sqsubseteq)$:
$$\gamma(\bot) \triangleq \emptyset, \qquad \gamma([a, b]) \triangleq \{ x \in \mathbb{Q} \mid a \le x \le b \},$$
$$I_1 \sqsubseteq I_2 \;\iff\; \gamma(I_1) \subseteq \gamma(I_2) \;\iff\; (I_1 = \bot) \;\lor\; \big(I_1 = [a, b],\; I_2 = [c, d],\; c \le a \land b \le d\big).$$
Join ($\sqcup$) and meet ($\sqcap$) on non-$\bot$ intervals are:
$$[a, b] \sqcup [c, d] \triangleq [\min(a, c),\; \max(b, d)], \qquad [a, b] \sqcap [c, d] \triangleq \begin{cases} [\max(a, c),\; \min(b, d)] & \text{if } \max(a, c) \le \min(b, d) \\ \bot & \text{otherwise.} \end{cases}$$

---

### 4.2 Exact Interval Transfer Functions for `+`, `-`, `*` (and Guarded `/`)

#### Definition 4.2 (Exact Rational Interval Operators)
For $I_1 = [a, b], I_2 = [c, d] \in \mathcal{I}_{\mathbb{Q}}$ (with $\bot$ absorbing: $\bot \diamond I = I \diamond \bot = \bot$):
$$\begin{aligned}
[a, b] \oplus [c, d] &\triangleq [a + c,\; b + d] \\
[a, b] \ominus [c, d] &\triangleq [a - d,\; b - c] \\
[a, b] \otimes [c, d] &\triangleq \big[\min(ac, ad, bc, bd),\; \max(ac, ad, bc, bd)\big] \\
[a, b] \oslash [c, d] &\triangleq [a, b] \otimes \big[\tfrac{1}{d},\; \tfrac{1}{c}\big] \qquad \text{(defined iff } 0 \notin [c, d], \text{ i.e., } d < 0 \lor c > 0\text{).}
\end{aligned}$$

#### Lemma L4.1 (Exactness, Inclusion & Monotonicity of $\oplus, \ominus, \otimes, \oslash$)
For every $\mathrm{op} \in \{+, -, *, /\}$ with corresponding interval operator $\diamond \in \{\oplus, \ominus, \otimes, \oslash\}$ (assuming $0 \notin [c, d]$ for $\oslash$):
1. **(Sound Inclusion):** For all $x \in \gamma(I_1)$ and $y \in \gamma(I_2)$, $(x \mathbin{\mathrm{op}} y) \in \gamma(I_1 \diamond I_2)$.
2. **(Sharpness / Exactness for $+, -, *$):** The endpoints of $I_1 \diamond I_2$ are attained by actual points in $\gamma(I_1) \times \gamma(I_2)$, so $I_1 \diamond I_2 = \alpha(\{x \mathbin{\mathrm{op}} y \mid x \in \gamma(I_1), y \in \gamma(I_2)\})$.
3. **(Inclusion Monotonicity):** If $I_1 \sqsubseteq I'_1$ and $I_2 \sqsubseteq I'_2$ (with $0 \notin I'_2$ for $\oslash$), then $I_1 \diamond I_2 \sqsubseteq I'_1 \diamond I'_2$.

**Proof.**
Let $I_1 = [a, b]$ and $I_2 = [c, d]$ with $a \le x \le b$ and $c \le y \le d$.
- **Addition ($\oplus$):** $a + c \le x + y \le b + d$ by ordered-field monotonicity of $+$ on $\mathbb{Q}$. Endpoints are attained at $(a, c)$ and $(b, d)$.
- **Subtraction ($\ominus$):** $c \le y \le d \implies -d \le -y \le -c$, so $a - d \le x - y \le b - c$. Endpoints are attained at $(a, d)$ and $(b, c)$.
- **Multiplication ($\otimes$):** Write $x$ and $y$ as convex combinations of their interval endpoints:
  $$x = (1 - \lambda) a + \lambda b, \qquad y = (1 - \mu) c + \mu d, \qquad \lambda, \mu \in [0, 1] \cap \mathbb{Q}.$$
  Expanding the bilinear product $x \cdot y$ yields a convex combination of the four corner products:
  $$x \cdot y = (1-\lambda)(1-\mu)(ac) + (1-\lambda)\mu(ad) + \lambda(1-\mu)(bc) + \lambda\mu(bd).$$
  Let $w_1 = (1-\lambda)(1-\mu)$, $w_2 = (1-\lambda)\mu$, $w_3 = \lambda(1-\mu)$, $w_4 = \lambda\mu$. Since $\lambda, \mu \in [0, 1]$, each $w_i \ge 0$ and $\sum_{i=1}^4 w_i = (1-\lambda+\lambda)(1-\mu+\mu) = 1$. Therefore:
  $$\min(ac, ad, bc, bd) = \sum_{i=1}^4 w_i \min(ac, ad, bc, bd) \le x \cdot y \le \sum_{i=1}^4 w_i \max(ac, ad, bc, bd) = \max(ac, ad, bc, bd).$$
  The minimum and maximum are attained at the corresponding corner in $\{a, b\} \times \{c, d\}$.
- **Division ($\oslash$):** If $0 < c \le y \le d$ or $c \le y \le d < 0$, the reciprocal map $y \mapsto 1/y$ is strictly decreasing on $[c, d]$, so $1/d \le 1/y \le 1/c$. Applying the multiplication result to $x \in [a, b]$ and $1/y \in [1/d, 1/c]$ proves $x / y \in [a, b] \otimes [1/d, 1/c]$.
- **Inclusion Monotonicity (3):** Follows directly from Sharpness (2) and Soundness (1): since $\gamma(I_1) \subseteq \gamma(I'_1)$ and $\gamma(I_2) \subseteq \gamma(I'_2)$, every point $x \mathbin{\mathrm{op}} y$ with $(x, y) \in \gamma(I_1) \times \gamma(I_2)$ lies in $\gamma(I'_1 \diamond I'_2)$, hence $\alpha(\{x \mathbin{\mathrm{op}} y\}) = I_1 \diamond I_2 \sqsubseteq I'_1 \diamond I'_2$. $\blacksquare$

---

### 4.3 Flow-SMT Widening ($\nabla$), Narrowing ($\Delta$) & Zero-Gap Partitioning

In Wall 1 (Flow-SMT), loops and nonlinear arithmetic expressions cannot be evaluated by finite Kleene iteration alone because $(\mathcal{I}_{\overline{\mathbb{Q}}}, \sqsubseteq)$ has infinite ascending chains (e.g., $[0, 0] \sqsubset [0, 1] \sqsubset [0, 2] \sqsubset \cdots$). Wall 1 uses Cousot–Cousot **widening** $\nabla$ and **narrowing** $\Delta$ to discover inductive invariants, then certifies the resulting invariant in Wall 2 via `0x0B IntervalCert`.

#### Definition 4.3 (Threshold Widening $\nabla_T$ and Narrowing $\Delta$)
Fix a finite sorted set of rational thresholds $T = \{t_1 < t_2 < \cdots < t_K\} \subset \mathbb{Q}$ extracted from program literals, loop bounds, and type ranges (e.g., $\pm 2^{127}, 0, 1, 10^S$). Define $\mathrm{prev}_T(c) \triangleq \max(\{-\infty\} \cup \{t \in T \mid t \le c\})$ and $\mathrm{next}_T(d) \triangleq \min(\{+\infty\} \cup \{t \in T \mid t \ge d\})$.

1. **Threshold Widening $\nabla_T : \mathcal{I}_{\overline{\mathbb{Q}}} \times \mathcal{I}_{\overline{\mathbb{Q}}} \to \mathcal{I}_{\overline{\mathbb{Q}}}$** (with $\bot \nabla_T I = I$, $I \nabla_T \bot = I$):
   $$[a, b] \nabla_T [c, d] \triangleq \Big[ (\text{if } c < a \text{ then } \mathrm{prev}_T(c) \text{ else } a),\;\; (\text{if } d > b \text{ then } \mathrm{next}_T(d) \text{ else } b) \Big].$$
   *(Standard widening $\nabla$ is the special case $T = \emptyset$, where $\mathrm{prev}_\emptyset(c) = -\infty$ and $\mathrm{next}_\emptyset(d) = +\infty$.)*
2. **Narrowing $\Delta : \mathcal{I}_{\overline{\mathbb{Q}}} \times \mathcal{I}_{\overline{\mathbb{Q}}} \to \mathcal{I}_{\overline{\mathbb{Q}}}$** (with $\bot \Delta I = \bot$, $I \Delta \bot = \bot$):
   $$[a, b] \Delta [c, d] \triangleq \Big[ (\text{if } a = -\infty \text{ then } c \text{ else } a),\;\; (\text{if } b = +\infty \text{ then } d \text{ else } b) \Big].$$

#### Lemma L4.2 (Soundness & Finite Termination of Widening $\nabla_T$)
1. **Upper-Bound Soundness:** For all $I_1, I_2 \in \mathcal{I}_{\overline{\mathbb{Q}}}$, $I_1 \sqcup I_2 \sqsubseteq I_1 \nabla_T I_2$.
2. **Finite Chain Stabilization:** For any monotone abstract transformer $F : \mathcal{I}_{\overline{\mathbb{Q}}}^n \to \mathcal{I}_{\overline{\mathbb{Q}}}^n$, the widened iteration $X_0 = \bot$, $X_{k+1} = X_k \nabla_T F(X_k)$ terminates in at most $n \cdot (2|T| + 4)$ steps at a sound post-fixpoint $X^\sharp$ satisfying $F(X^\sharp) \sqsubseteq X^\sharp$ and $\mathrm{lfp}(F) \sqsubseteq X^\sharp$.

**Proof.**
1. If $I_1 = \bot$ or $I_2 = \bot$, $I_1 \sqcup I_2 = I_1 \nabla_T I_2$. Otherwise let $I_1 = [a, b], I_2 = [c, d]$ and $[a', b'] = I_1 \nabla_T I_2$. If $c < a$, then $a' = \mathrm{prev}_T(c) \le c = \min(a, c)$; if $c \ge a$, then $a' = a = \min(a, c)$. Symmetrically, $b' \ge \max(b, d)$. Hence $I_1 \sqcup I_2 \sqsubseteq [a', b']$.
2. For each component $j \in \{1, \dots, n\}$, once $X_k[j]$ leaves $\bot$, its lower bound can strictly decrease only by jumping into $T \cup \{-\infty\}$ (at most $|T| + 1$ times) and its upper bound can strictly increase only by jumping into $T \cup \{+\infty\}$ (at most $|T| + 1$ times). Thus the sequence stabilizes in at most $n \cdot (2|T| + 4)$ steps at $X^\sharp$ with $X^\sharp = X^\sharp \nabla_T F(X^\sharp)$. By (1), $F(X^\sharp) \sqsubseteq X^\sharp \sqcup F(X^\sharp) \sqsubseteq X^\sharp \nabla_T F(X^\sharp) = X^\sharp$. By Tarski's Fixed-Point Theorem, $\mathrm{lfp}(F) = \sqcap \{ X \mid F(X) \sqsubseteq X \} \sqsubseteq X^\sharp$. $\blacksquare$

#### Lemma L4.3 (Soundness of Narrowing $\Delta$ on Post-Fixpoints)
Let $F : \mathcal{I}_{\overline{\mathbb{Q}}}^n \to \mathcal{I}_{\overline{\mathbb{Q}}}^n$ be monotone and let $X_0 = X^\sharp$ be any sound post-fixpoint ($F(X_0) \sqsubseteq X_0$). Define the narrowed descending sequence $X_{k+1} = X_k \Delta F(X_k)$. Then for every $k \ge 0$:
$$\mathrm{lfp}(F) \;\sqsubseteq\; F(X_k) \;\sqsubseteq\; X_{k+1} \;\sqsubseteq\; X_k, \qquad \text{and} \qquad F(X_{k+1}) \;\sqsubseteq\; X_{k+1}.$$

**Proof.**
First observe that for any $I_1, I_2 \in \mathcal{I}_{\overline{\mathbb{Q}}}$ with $I_2 \sqsubseteq I_1$, we have $I_2 \sqsubseteq I_1 \Delta I_2 \sqsubseteq I_1$: if $I_1 = [a, b], I_2 = [c, d]$ with $a \le c \le d \le b$, then the lower bound of $I_1 \Delta I_2$ is either $c$ (when $a = -\infty \le c$) or $a \le c$, so $a \le \mathrm{lo}(I_1 \Delta I_2) \le c$; symmetrically $d \le \mathrm{hi}(I_1 \Delta I_2) \le b$.

We proceed by induction on $k$:
- **Base ($k = 0$):** $F(X_0) \sqsubseteq X_0$ by hypothesis, so $\mathrm{lfp}(F) \sqsubseteq X_0$, hence $\mathrm{lfp}(F) = F(\mathrm{lfp}(F)) \sqsubseteq F(X_0)$ by monotonicity of $F$. Applying the observation to $I_2 = F(X_0) \sqsubseteq X_0 = I_1$ yields $\mathrm{lfp}(F) \sqsubseteq F(X_0) \sqsubseteq X_1 \sqsubseteq X_0$.
- **Step ($k \to k+1$):** From $X_{k+1} \sqsubseteq X_k$ and monotonicity of $F$, we obtain $F(X_{k+1}) \sqsubseteq F(X_k)$. Since $F(X_k) \sqsubseteq X_{k+1}$, transitivity gives $F(X_{k+1}) \sqsubseteq X_{k+1}$, confirming that $X_{k+1}$ remains a sound post-fixpoint! Repeating the base argument on $X_{k+1}$ gives $\mathrm{lfp}(F) \sqsubseteq F(X_{k+1}) \sqsubseteq X_{k+2} \sqsubseteq X_{k+1}$. $\blacksquare$

#### Lemma L4.4 (Zero-Gap Sub-Paving Completeness — `E-VER-TCB-INTERVAL-GAP`)
To overcome the dependency problem of interval arithmetic (e.g., proving $x - x^2 \le \tfrac{1}{4}$ on $x \in [0, 1]$, where direct evaluation gives $[0,1] \ominus [0,1] = [-1, 1]$), Wall 1 may split an input box $[L, U]$ into $s \ge 1$ sub-intervals $[L_1, U_1], \dots, [L_s, U_s]$ and emit one `0x0B IntervalCert` per sub-box. The combined proof is sound iff:
$$L_1 \le L, \qquad U_s \ge U, \qquad \text{and} \qquad \forall i \in \{1, \dots, s-1\}.\; L_{i+1} \le U_i \quad (\text{zero gap}).$$
If any $L_{i+1} > U_i$, Wall 2 rejects the certificate immediately with **`E-VER-TCB-INTERVAL-GAP`**. When zero-gap holds, $\bigcup_{i=1}^s [L_i, U_i] \supseteq [L, U]$, so for every $x \in [L, U]$ there exists $i$ with $x \in [L_i, U_i]$, hence $\llbracket e \rrbracket_\rho \in [L_{e,i}, U_{e,i}] \subseteq [L^*, U^*]$. $\blacksquare$

---

### 4.4 Main Proof of Theorem A4 (Wall 2 `0x0B IntervalCert` Soundness)

#### Theorem A4 (End-to-End Soundness of Wall 2 `0x0B IntervalCert` Discharge)
Let $v \in V_P$ be a `0x0B IntervalCert` node in a `GFC1 v2` certificate targeting a ground arithmetic term $e \in V_T$ over operations $\{+, -, *, /\}$ and leaf subterms $x_1, \dots, x_m$, with premise proof nodes $u_1, \dots, u_m < v$ proving rational bounds $L_j \le x_j \le U_j$ ($L_j, U_j \in \mathbb{Q}$, $L_j \le U_j$) and target bound $L^* \le e \le U^*$.

Suppose Wall 2 accepts node $v$ (i.e., Wall 2 executes a single bottom-up pass over the sub-DAG of $e$ in exact normalized `BigRat` interval arithmetic $\mathcal{I}_{\mathbb{Q}}$, verifies $0 \notin [c, d]$ at every `/` node, obtains $[L_e, U_e]$, and confirms $L^* \le L_e$ and $U_e \le U^*$ in exact $\mathbb{Q}$). Then:
1. **(Ground Term Enclosure Soundness):** For every standard valuation $\rho$ satisfying $\forall j \in \{1, \dots, m\}.\; \mathcal{M}_{\text{std}}, \rho \models (L_j \le x_j \le U_j)$:
   $$\mathcal{M}_{\text{std}}, \rho \models \big(L^* \le e \le U^*\big),$$
   and no division-by-zero occurs anywhere in the evaluation of $e$ under $\rho$.
2. **(Inductive Loop-Invariant Discharge Soundness):** If Wall 1 discovers a candidate invariant interval $I_{\text{inv}} \in \mathcal{I}_{\mathbb{Q}}^n$ via widening ($\nabla_T$) and narrowing ($\Delta$), and emits `0x0B IntervalCert` nodes accepted by Wall 2 establishing $I_{\text{init}} \sqsubseteq I_{\text{inv}}$, $\mathcal{I}_{\mathbb{Q}}(e_{\text{step}}, I_{\text{inv}}) \sqsubseteq I_{\text{inv}}$, and $\mathcal{I}_{\mathbb{Q}}(e_{\text{goal}}, I_{\text{inv}}) \sqsubseteq [L^*, U^*]$, then every reachable concrete state of the loop satisfies $L^* \le e_{\text{goal}} \le U^*$ — **completely independent of any bug in Wall 1's widening or narrowing heuristics**.
3. **(Zero Floating-Point Soundness Leak):** Because Wall 2 represents every endpoint as an exact reduced fraction $p/q \in \mathbb{Q}$ ($p \in \mathbb{Z}, q \in \mathbb{Z}_{>0}, \gcd(|p|, q) = 1$) and performs exact integer arithmetic on $(p, q)$, soundness of `0x0B IntervalCert` is strictly invariant to host CPU floating-point rounding modes (`MXCSR`/`FPCR`), subnormal flush-to-zero (`FTZ`/`DAZ`), and FMA contraction.

**Proof.**
1. **Structural Induction on DAG Height $h(t)$ of subterms $t$ of $e$:**
   - *Base Case ($h(t) = 0$):* Either $t$ is a rational/integer constant $c \in \mathbb{Q}$, for which $\mathcal{I}_{\mathbb{Q}}(c) = [c, c]$ and $\llbracket c \rrbracket_\rho = c \in [c, c]$; or $t = x_j$ for some premise $u_j$, for which $\mathcal{I}_{\mathbb{Q}}(x_j) = [L_j, U_j]$ and $\llbracket x_j \rrbracket_\rho \in [L_j, U_j]$ by hypothesis on $\rho$.
   - *Inductive Step ($h(t) > 0$):* $t = t_1 \mathbin{\mathrm{op}} t_2$ with $\mathrm{op} \in \{+, -, *, /\}$ and $h(t_1), h(t_2) < h(t)$. By the induction hypothesis, $\llbracket t_1 \rrbracket_\rho \in [a, b] = \mathcal{I}_{\mathbb{Q}}(t_1)$ and $\llbracket t_2 \rrbracket_\rho \in [c, d] = \mathcal{I}_{\mathbb{Q}}(t_2)$. If $\mathrm{op} = /$, Wall 2 explicitly verified $0 \notin [c, d]$, so $\llbracket t_2 \rrbracket_\rho \neq 0$ (no division by zero). By Lemma L4.1(1), $\llbracket t_1 \mathbin{\mathrm{op}} t_2 \rrbracket_\rho = \llbracket t_1 \rrbracket_\rho \mathbin{\mathrm{op}} \llbracket t_2 \rrbracket_\rho \in [a, b] \diamond [c, d] = \mathcal{I}_{\mathbb{Q}}(t)$.
   At the root $t = e$, we obtain $\llbracket e \rrbracket_\rho \in [L_e, U_e]$. Since Wall 2 verified $L^* \le L_e$ and $U_e \le U^*$ in exact $\mathbb{Q}$, transitivity of $\le_{\mathbb{Q}}$ gives $L^* \le \llbracket e \rrbracket_\rho \le U^*$.
2. **Inductive Loop-Invariant Discharge:** By mathematical induction on loop iteration count $k \ge 0$. For $k = 0$, the initial state satisfies $\rho_0 \in \gamma(I_{\text{init}}) \subseteq \gamma(I_{\text{inv}})$. Assuming $\rho_k \in \gamma(I_{\text{inv}})$, Part (1) applied to the step certificate yields $\rho_{k+1} = \llbracket e_{\text{step}} \rrbracket_{\rho_k} \in \gamma(\mathcal{I}_{\mathbb{Q}}(e_{\text{step}}, I_{\text{inv}})) \subseteq \gamma(I_{\text{inv}})$. Applying Part (1) to the goal certificate at any $k \ge 0$ gives $\llbracket e_{\text{goal}} \rrbracket_{\rho_k} \in [L^*, U^*]$. Note that Wall 1's widening/narrowing is **never executed** by Wall 2 — it only proposes $I_{\text{inv}}$, which Wall 2 independently verifies.
3. **Zero FP Soundness Leak:** Immediate from the exact integer representation of `BigRat` endpoints $(p, q)$: no IEEE-754 instruction is invoked during `0x0B IntervalCert` checking. $\blacksquare$

---

## 5. Unified Diagnostic Mapping, Mechanization Blueprint & Audit Verification

### 5.1 Complete Static & Runtime Diagnostic Mapping

| Failure Condition | Layer | Canonical Gift v1.0 Code / Error | Governing Theorem |
| :--- | :--- | :--- | :--- |
| Decimal literal exceeds target scale or `I128` range (e.g., `let d: Decimal<2> = 19.995`) | Compile-time | `E-TYP-LITERAL-OUT-OF-RANGE` | Theorem A1 |
| Scale-reducing `Decimal<S>`/`Money<C>` div or rescale omits explicit `RoundingMode` | Compile-time | `E-TYP-ROUNDING-MODE-REQUIRED` | Theorem A1 |
| Exact rounded `Decimal<S>`/`Money<C>` mantissa exits $[-2^{127}, 2^{127}-1]$ | Runtime / Zone A VC | `! NumErr.Overflow` / `! MoneyErr.Overflow` | Theorem A1 |
| Division by zero in `Decimal<S>`/`Money<C>` | Runtime / Zone A VC | `! NumErr.DivByZero` / `! MoneyErr.DivByZero` | Theorem A1 |
| Incompatible dimensions or currencies (`Money<Usd> + Money<Eur>`) | Compile-time | `E-TYP-DIM-MISMATCH` | Theorem A2 |
| Non-integer dimensional root (`sqrt(Qty<Meter, 2>)`, $d_t \nmid C_{t,i}$) | Compile-time | `E-TYP-DIM-NON-INTEGER-ROOT` | Theorem A2 |
| Using raw `F64`/`F32` where `Eq`, `Ord`, or `Hash` is required | Compile-time | `E-TYP-FLOAT-NOT-EQ` | Theorem A3 |
| Constructing `TotalF64` from any IEEE-754 `NaN` bit-pattern | Runtime | `! FloatErr.NaN` | Theorem A3 |
| Constructing `FiniteF64` from `NaN` or $\pm\infty$ | Runtime | `! FloatErr.NonFinite` | Theorem A3 (Rem. 3.1) |
| `0x0B IntervalCert` sub-paving leaves a gap ($L_{i+1} > U_i$) | Wall 2 (`GFC1 v2`) | `E-VER-TCB-INTERVAL-GAP` | Theorem A4 (L4.4) |
| `0x0B IntervalCert` divisor interval contains $0$ ($0 \in [c, d]$) | Wall 2 (`GFC1 v2`) | `Reject` (soundness guard) | Theorem A4 |

### 5.2 Mechanization Blueprint (Lean 4 / Coq — Pure Math Roadmap)

Consistent with `83_CLASS_A_COMPLETE_THEOREM_CATALOG_AND_MECHANIZATION_BLUEPRINT.md` (`T27`, `T28`), all four theorems mechanize cleanly without external axioms:
- **Theorem A1 (`T27`):** Direct encoding over Lean 4 `Int` and `Rat` (`Mathlib.Data.Rat.Floor`); `omega` + `nlinarith` discharge all power-of-10 headroom bounds in Lemma L1.2 and the Euclidean remainder equivalence in Lemma L1.1.
- **Theorem A2:** Formalize over `Mathlib.LinearAlgebra.Matrix.SmithNormalForm` (PID structure of $\mathbb{Z}$) to extract $U, V \in \mathrm{GL}(\mathbb{Z})$ and prove Soundness, Completeness, and MGU Principality.
- **Theorem A3 (`T28`):** Encode IEEE-754 binary64 as `BitVec 64`; discharge Lemma L3.1's bitwise complement identity `-2^63 + ((2^63 - 1) - u) = -1 - u` and order-isomorphism via `bv_decide` (Bitwuzla) + `omega`.
- **Theorem A4:** Formalize `BigRat` intervals over `Rat` with convex-combination proof of bilinear multiplication (Lemma L4.1) and structural induction on `GFC1` term DAGs (Theorem A4).

### 5.3 Supreme Audit Constitution Compliance Check

- **Zero Rust Implementation:** Pure mathematical specification and formal proofs only.
- **Zero Surface Bloat:** +0 global keywords, +0 `@` attributes.
- **Zero Floating-Point TCB Leak:** Wall 2 `0x0B IntervalCert` operates strictly in exact normalized `BigRat` ($\mathbb{Q}$).
- **Zero Silent Overflow / Double-Rounding / Unit Confusion / `NaN` Corruption:** Closed mathematically by Theorems A1–A4.
