# 78. Gift v1.0 Irreversible Lock A14: Pattern-Matching Completeness, Or-Pattern Bindings, Refined Range Exhaustiveness & Flow-Sensitive `is` Narrowing

> **Milestone:** 40 (v1.0 Irreversible Architectural Locks — Pure Design Only, Zero Rust Implementation)  
> **Problem Solved:** **v1.0 Irreversible Class A14** — Or-Pattern Binding Well-Formedness & Single-Execution `var` Linearity, Maranget + Tier-1 Discrete Interval-Union Exhaustiveness (`U8`, `Bool`, Refined `Int`, Open `..` Sums), Flow-Sensitive `is` Occurrence Typing Across `&&` / `||` / `!` / Diverging `Never` Branches, and the Irrefutable vs. Refutable `let` / `let ... else` Pattern Law  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Supersedes / Tightens:**  
> - `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Pattern Typing & Preservation)  
> - `33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md` (§2 `is` Flow Narrowing, §4.2 Or-Patterns, §4.3 SMT-Parametric Maranget)  
> - `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` (§1.3 Pattern & Control-Flow Typing Rules)  
> - `43_AUDIT_DATAFLOW_PATTERN_QUERY_AND_CHOREOGRAPHY_RULES.md` (§2 Complete SMT-Parametric Maranget Exhaustiveness)  
> - `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (§2.3 `E-TYP-*` / `W-TYP-*` Pattern Diagnostics)  
> - `69_V1_LOCK_VARIANCE_SUBTYPING_AND_EXISTENTIAL_SOUNDNESS.md` (`var` Invariance & `Design<*>` Opening)  
> **Surface & TCB Cost:** **+0 Global Keywords** (frozen at 30) · **+0 `@` Attributes** · **+0 LOC Wall 2 (`gift-verifier`) TCB** · **+0 `GFC1 v2` Opcodes**

---

## 0. Executive Verdict: Why Class A14 Is a v1.0 Irreversible Lock

Pattern matching, exhaustiveness checking, and flow-sensitive type narrowing define the **daily semantic contract** of every Gift v1.0 program. Any imprecision or laxity in v1.0 cannot be tightened after release without breaking existing codebases:

1. **Or-Pattern Binding & Linearity Contract:** Permitting asymmetric bindings, mismatched types/taint labels, or unsound multi-branch `var`/linear initialization inside `P1 | P2` causes either use-of-uninitialized-memory in Rust-0 codegen or breaking tightening in v1.1. Conversely, banning valid permutations like `.A(x, y) | .B(y, x)` or linear `var` bindings inside `PatOr` cripples real-world protocol and state-machine ergonomics.
2. **Closed Numeric Refinement & Open-Sum Exhaustiveness:** If v1.0 treats `0..10` / `0..=100` purely as opaque literals without a canonical Tier-1 interval-union solver, every refined integer `match` requires dead `_ => unreachable!()` arms; conversely, if open wire-evolving sums (`type E = | A #1 | B #2 | ..`) ever allow wildcard-free matches, rolling deployments (Law 21) suffer catastrophic deserialization panics in production.
3. **Flow-Sensitive `is` Occurrence Typing:** Real-world guards rely on `if x is .Paid && x.paid_at > cutoff`, `if !(x is .Paid) || x.paid_at > cutoff`, and early-return narrowing `if x is .Draft { return ... }; x.paid_at`. Without exact positive/negative environment propagation $(\Gamma^+, \Phi^+) \mid (\Gamma^-, \Phi^-)$, refutable sub-pattern non-subtraction, and SSA version invalidation on `var` writes, narrowing either becomes brittle (forcing redundant re-matching) or unsound (TypeScript/Kotlin mutable-aliasing bugs).
4. **Irrefutable `let` vs. Refutable `let ... else`:** Allowing refutable patterns in plain `let Pat = expr` silently introduces runtime panics (violating Zone A totality and Law 14); rejecting provably total patterns (such as `let [a, b] = fixed_pair` or `let (.A(x) | .B(x)) = ab`) degrades usability.

This specification locks the **complete, sound, decidable, and zero-overhead** static semantics, Maranget + Tier-1 interval-union algorithm, flow-sensitive occurrence typing rules, and irrefutability law for Gift v1.0.

---

## 1. Or-Pattern Binding Well-Formedness & Single-Execution Linearity

### 1.1 Surface Syntax & Binding Extraction

Per `APPENDIX_A_FROZEN_EBNF.ebnf` (§3), patterns are defined with zero `@` attributes and strict LL(2) disjointness:

```ebnf
Pat               ::= PatOr ( "as" LowerIdent )?
PatOr             ::= PatAtom ( "|" PatAtom )*
PatAtom           ::= "_"
                    | "var"? LowerIdent
                    | Literal ( ( ".." | "..=" ) Literal )?
                    | "." UpperIdent VariantPatPayload?
                    | Path VariantPatPayload?
                    | "(" PatList? ")"
                    | "{" RecordPatItems? "}"
                    | "[" SlicePatItems? "]"
```

*(Clarification on `var` in patterns: `var x` is permitted on a binding leaf inside `PatAtom` in `let`, `match`, `for`, and `if/while let` contexts, declaring the bound local `x` as mutable in the arm/block scope. `var` is strictly forbidden inside `is`-expression patterns that do not introduce a dedicated owning arm scope—see §3.5. `var` is already one of the 30 frozen global keywords: **+0 keyword cost**.)*

For any pattern $P$ checked against scrutinee type $\tau$ with Mode-3 security label $\text{sec} = (c, \iota)$ (confidentiality $c \in \{\text{Public}, \text{Secret}\}$, integrity $\iota \in \{\text{Verified}, \text{StaleView}, \text{Untrusted}\}$), define the **binding environment extractor** $\mathcal{B}(P, \tau, \text{sec}) : \text{LowerIdent} \rightharpoonup (\tau_x, \mu_x, \text{sec}_x)$ where $\mu_x \in \{\text{Let}, \text{Var}\}$ is the binding mutability mode.

#### Intra-Branch Linearity Law (`E-TYP-DUPLICATE-PAT-BINDING`)
Within any single conjunctive pattern (tuple `(x, x)`, record `{ a: x, b: x }`, variant `.Pair(x, x)`, slice `[x, ..x]`, or `P as x` where $x \in \text{dom}(\mathcal{B}(P))$), every bound `LowerIdent` MUST appear **at most once**:

$$\text{dom}(\mathcal{B}(P_1)) \cap \text{dom}(\mathcal{B}(P_2)) = \emptyset \qquad \text{(for conjunctive sub-patterns } P_1, P_2\text{)}$$

Violation emits **`E-TYP-DUPLICATE-PAT-BINDING`** (`P1.0`). Gift intentionally does **not** support Erlang/Prolog implicit equality via repeated pattern variables; use an explicit `when` guard (`.Pair(x, y) when x == y`) so equality semantics and `Eq` coherence remain 100% explicit.

### 1.2 Exact Or-Pattern Well-Formedness Rule (`E-TYP-OR-PAT-BINDING-MISMATCH`)

Consider an or-pattern $P = P_1 \mid P_2 \mid \dots \mid P_k$ ($k \ge 2$) checked against scrutinee type $\tau$ and security label $\text{sec}$. Let $B_i = \mathcal{B}(P_i, \tau, \text{sec})$ for each branch $i \in \{1, \dots, k\}$.

**Law OR-1 (Exact Set, Type, Mode & Security Symmetry):**
$P_1 \mid \dots \mid P_k$ is well-formed **if and only if** for all $i, j \in \{1, \dots, k\}$:

1. **Identical Binding Name Set:**
   $$\text{dom}(B_i) = \text{dom}(B_j)$$
2. **Exact Type Equality (Invariant — No Silent Coercion in `var`, Unified Principal Type in `let`):**
   - For every $x \in \text{dom}(B_1)$ with $\mu_1(x) = \text{Var}$:
     $$\tau_i(x) \equiv \tau_j(x) \quad \text{(strict syntactic/nominal invariance per Doc 69 Lock A6a)}$$
   - For every $x \in \text{dom}(B_1)$ with $\mu_1(x) = \text{Let}$:
     $$\tau_i(x) \equiv \tau_j(x)$$
     *(Why strict equality rather than implicit LUB join for `let` bindings in `PatOr`? Joining `Order<Draft>` and `Order<Paid>` or `DbErr` and `NetErr` silently inside a single `PatOr` binding hides representation layout differences in `M0-ANF` slot allocation and breaks `SVL-1` zero-cost slot reuse. If a user intentionally wants a widened union type, they bind the whole value or explicitly widen in the arm body; for typestate `design` scrutinees, `match order { .Paid | .Shipped => ... }` narrows `order` itself to `Order<Paid | Shipped>` without needing payload coercion.)*
3. **Identical Binding Mutability Mode:**
   $$\forall x \in \text{dom}(B_1):\quad \mu_i(x) = \mu_j(x)$$
   Mixing `var x` in branch 1 with immutable `let`-mode `x` in branch 2 is rejected.
4. **Identical Mode-3 Security & Taint Label:**
   $$\forall x \in \text{dom}(B_1):\quad \text{sec}_i(x) = \text{sec}_j(x)$$
   Preventing silent taint stripping (`Untrusted<T>` in branch 1 vs `Verified<T>` in branch 2) or `Secret<T>` leakage.

Any violation of (1)–(4) emits **`E-TYP-OR-PAT-BINDING-MISMATCH`** (`P1.0`) with primary spans on both branches and a structured diff showing the missing/extra name, mismatched type, mismatched `var` mode, or mismatched security label.

#### Formal Typing Rule `[T-PAT-OR]`

$$\frac{
\begin{array}{c}
\forall i \in \{1, \dots, k\}:\; \Delta; \Phi \vdash P_i : (\tau, \text{sec}) \dashv B_i \\
\forall i \in \{2, \dots, k\}:\; \text{dom}(B_i) = \text{dom}(B_1) \;\land\; \forall x \in \text{dom}(B_1).\; B_i(x) \equiv B_1(x)
\end{array}
}{\Delta; \Phi \vdash (P_1 \mid \dots \mid P_k) : (\tau, \text{sec}) \dashv B_1} \quad \text{[T-PAT-OR]}$$

### 1.3 Order-Independent Permutation Bindings (`.A(x, y) | .B(y, x)`)

Because Law OR-1 compares **unordered finite maps** $B_i : \text{LowerIdent} \to (\tau, \mu, \text{sec})$ rather than positional tuples, **permuted bindings across branches are 100% legal and first-class**:

```gift
type Edge =
  | Forward(U64, Money<Usd>)
  | Reverse(Money<Usd>, U64)

fn normalize_edge(e: Edge) -> (U64, Money<Usd>) {
  match e {
    // VALID: Branch 1 binds { id: U64, amt: Money<Usd> }
    //        Branch 2 binds { amt: Money<Usd>, id: U64 }
    // Identical name sets, identical types, identical modes!
    .Forward(id, amt) | .Reverse(amt, id) => (id, amt),
  }
}
```

And the exact canonical example from the lock charter:

```gift
// VALID iff .A's 1st field has the same type as .B's 2nd field (τ_x)
// AND .A's 2nd field has the same type as .B's 1st field (τ_y):
match msg {
  .A(x, y) | .B(y, x) => process(x, y),
}
```

#### Deterministic Lowering to `M0-ANF` (Zero Code Duplication, Zero Overhead)
At pass `P3.5` (Decision-Tree Compilation), the compiler assigns each bound name $x_1, \dots, x_m \in \text{dom}(B_1)$ in **canonical lexicographical order** a single stack slot `(slot_1: τ_1, ..., slot_m: τ_m)` in the arm's join block `bb_arm`:
- Branch `.A(x, y)` projects `(field_0 -> slot_x, field_1 -> slot_y)` and jumps to `bb_arm(slot_x, slot_y)`.
- Branch `.B(y, x)` projects `(field_1 -> slot_x, field_0 -> slot_y)` and jumps to `bb_arm(slot_x, slot_y)`.
- The arm body `process(x, y)` and optional `when` guard are emitted **exactly once** (preventing exponential code-size blowup on nested or-patterns!).

### 1.4 Strict Single-Execution Linearity for `var` & Linear Bindings Inside `PatOr`

**Theorem 1.1 (Single-Execution Linearity of `PatOr`).** *During any dynamic evaluation of a pattern match `match e { P1 | P2 => body }`, the scrutinee $e$ is evaluated **exactly once**, and the decision tree takes **at most one** branch $P_i$ into `bb_arm`.*

Consequently:
1. **`var` Bindings Inside `PatOr`:**
   ```gift
   match req {
     .Direct(var buf, tag) | .Proxied(tag, var buf) => {
       buf.push(tag)
       buf
     }
   }
   ```
   - `buf` is initialized along **either** the `.Direct` edge **or** the `.Proxied` edge—never both, never neither.
   - In MVS-2A (`P4` `gift-memir`), `slot_buf` has exact ownership state `Owned` and mutability `Var` upon entry to `bb_arm`, and zero double-drop or uninitialized-drop paths exist.
   - Strict `var` invariance (Doc 69 Lock A6a) is preserved: if `.Direct`'s `buf` has type `Vec<U8>` and `.Proxied`'s `buf` has a different type, `E-TYP-OR-PAT-BINDING-MISMATCH` rejects it statically.
2. **Affine / Linear Resource Moves Inside `PatOr`:**
   If a variant carries a linear/one-shot capability (e.g., `OneShotLease`, `TxToken`), moving it out in `.A(lease) | .B(lease)` consumes the scrutinee's linear payload **exactly once** along whichever branch matched, satisfying MVS-2A linearity without duplicating drops.
3. **Guard Purity & Fallthrough Safety (`E-GUARD-MOVES-LINEAR`):**
   If a `PatOr` arm has a `when g` guard (`.A(var x, y) | .B(y, var x) when x.len() > 0 => ...`):
   - The guard `g` is type-checked in `Z_A` pure mode with **read-only (`Borrow`/`CopyVal`)** access to all bound slots (`x`, `y`).
   - Mutating `var x` or moving a linear value inside `g` is statically rejected (`E-TYP-IMPURE-MATCH-GUARD` / `E-GUARD-MOVES-LINEAR`).
   - Therefore, if `g` evaluates to `false`, the scrutinee remains 100% intact and unconsumed, and control safely falls through to the next `match` arm!

### 1.5 Nested `PatOr` & `PatOr as whole` Interaction

- **Nested Or-Patterns:** `.Outer(.X(x) | .Y(x), y) | .Alt(y, x)` computes $\mathcal{B}$ bottom-up recursively. Both inner branches of `.X(x) | .Y(x)` bind `{x: τ_x}`, which combines conjunctively with `y: τ_y` to yield `{x: τ_x, y: τ_y}`, matching `.Alt(y, x)` identically.
- **`PatOr as whole`:** In `(.Paid(p) | .Settled(p)) as order`, `whole` (`order`) is bound to the entire scrutinee at the **narrowed union type** (`Order<Paid | Settled>`), while `p` is bound by Law OR-1 iff `.Paid` and `.Settled` carry identical payload types. If `whole` collides with any name in $\text{dom}(\mathcal{B}(\text{PatOr}))$, `E-TYP-DUPLICATE-PAT-BINDING` is emitted.

---

## 2. Refined Integer & Range Exhaustiveness (`0..10`, `0..=100`) & Open `..` Sums

### 2.1 Architecture: Maranget + Tier-1 Discrete Interval-Union Engine

Standard Maranget (2007) handles finite ADT constructors, while Tier-2 SMT (`Z3`/`CVC5`) handles arbitrary relational guards. Between them lies **discrete ordered domains** (`U8..U128`, `I8..I128`, `Bool`, `Char`, `Decimal<S>`, and closed refined integers `Int when lo <= self && self <= hi`), which occur pervasively in protocol parsers, HTTP/status codes, percentages, and Zone A state machines.

Gift v1.0 integrates a **deterministic, polynomial-time $O(K \log K)$ Tier-1 Discrete Interval-Union Solver ($\mathcal{I}_{\mathbb{Z}}$)** directly into Maranget's column specialization $\mathcal{S}(c, P)$ in `P1.0` (`gift-check`) — requiring **zero external SMT process invocation** for pure range/literal/refinement exhaustiveness and producing **exact minimal missing-range witnesses**!

### 2.2 Domain Bounds Extraction ($\text{Dom}(\tau, \Phi)$)

For any scrutinee column $x : \tau$ under ambient path condition $\Phi$, `P1.0` extracts its **initial discrete domain** $\mathcal{D}(x) \subseteq \mathbb{Z}$ as a finite union of closed integer intervals $[a, b] = \{ z \in \mathbb{Z} \mid a \le z \le b \}$:

| Scrutinee Type $\tau$ | Initial Closed Domain $\mathcal{D}_0(\tau)$ | Notes & Boundary Laws |
| :--- | :--- | :--- |
| **`Bool`** | $\{0, 1\}$ (`false` $\mapsto 0$, `true` $\mapsto 1$) | Exact 2-element closed domain; `false \| true` is 100% exhaustive. |
| **`U8`, `U16`, `U32`, `U64`, `U128`** | $[0, 2^W - 1]$ | Exact closed interval (e.g. `U8` $\mapsto [0, 255]$). |
| **`I8`, `I16`, `I32`, `I64`, `I128`** | $[-2^{W-1}, 2^{W-1} - 1]$ | Exact closed interval (e.g. `I8` $\mapsto [-128, 127]$). |
| **`Char`** | $[0, \texttt{0xD7FF}] \cup [\texttt{0xE000}, \texttt{0x10FFFF}]$ | Unicode 16.0.0 scalar values (UTF-16 surrogate gap `0xD800..=0xDFFF` excluded!). |
| **`Decimal<const S>`** | $[-\text{MAX}_{I256}, +\text{MAX}_{I256}]$ (scaled by $10^S$) | Exact integer ticks at scale $S$; e.g. `0.00..=1.00` at $S=2$ maps to $[0, 100]$. |
| **Unrefined `Int`** | $(-\infty, +\infty)$ | Unbounded mathematical integer; requires `_` or `other` unless refined by `when` or $\Phi$. |
| **Refined `type T = Int when P(self)`** | $\mathcal{D}_0(\text{Int}) \cap \text{Interval}(\llbracket P(\text{self}) \rrbracket)$ | Tier-1 linear interval extraction over `self < c`, `self <= c`, `self > c`, `self >= c`, `self == c`, `self != c`, `&&`, `\|\|`. |
| **Ambient $\Phi$-Narrowed $x$** | $\mathcal{D}_0(\tau) \cap \text{Interval}(\Phi, x^{(v)})$ | E.g. after `when x >= 0 && x <= 100 else fail .OutOfRange`, $\mathcal{D}(x) = [0, 100]$! |

#### Exact Tier-1 Interval Extraction Rules (`Interval(φ, x)`)
Over any quantifier-free linear comparison against compile-time integer constant $c \in \mathbb{Z}$:
- $x \ge c \mapsto [c, +\infty)$, $\quad x > c \mapsto [c + 1, +\infty)$
- $x \le c \mapsto (-\infty, c]$, $\quad x < c \mapsto (-\infty, c - 1]$
- $x = c \mapsto [c, c]$, $\quad x \neq c \mapsto (-\infty, c - 1] \cup [c + 1, +\infty)$
- $\phi_1 \land \phi_2 \mapsto \text{Interval}(\phi_1) \cap \text{Interval}(\phi_2)$
- $\phi_1 \lor \phi_2 \mapsto \text{Interval}(\phi_1) \cup \text{Interval}(\phi_2)$
- Non-constant / nonlinear predicates (e.g. `x % 2 == 0` or `x * x <= 100`) soundly over-approximate to $(-\infty, +\infty)$ in Tier 1 and are preserved in $\Phi$ for Tier-2 SMT leaf checks.

### 2.3 Pattern-to-Interval Normalization & Range Well-Formedness

Every literal and range pattern in a numeric/`Char` column normalizes to a closed integer interval:
- Single literal $c$ $\mapsto [c, c]$
- Half-open range `a..b` $\mapsto [a, b - 1]$
- Closed range `a..=b` $\mapsto [a, b]$

**Range Pattern Static Checks (`P1.0`):**
1. **Empty Range Warning (`W-TYP-EMPTY-RANGE-PAT`):** If `a..b` has $a \ge b$ (e.g. `10..10` or `10..5`) or `a..=b` has $a > b$ (e.g. `10..=5`), the interval is $\emptyset$; `P1.0` emits `W-TYP-EMPTY-RANGE-PAT` (and `W-TYP-UNREACHABLE-ARM` if the whole arm is empty).
2. **Out-of-Bounds Literal/Range Error (`E-TYP-PAT-RANGE-OUT-OF-BOUNDS`):** If a literal or range endpoint falls outside the underlying machine type's representable range (e.g. `0..=300` on `U8`), `P1.0` emits **`E-TYP-PAT-RANGE-OUT-OF-BOUNDS`**. (By contrast, matching `101..=200` on `Pct = Int when 0 <= self && self <= 100` is representable in `Int` but disjoint from $\mathcal{D}(\text{Pct}) = [0, 100]$, so it emits `W-TYP-UNREACHABLE-ARM`!)
3. **No Open-Ended Range Patterns Without Bounds:** `APPENDIX_A_FROZEN_EBNF.ebnf` L178 locks `Literal ( ( ".." | "..=" ) Literal )?` — both endpoints are explicit literals, keeping `PatAtom` 100% LL(1) disjoint from slice `..rest` and record `..`. For open tails (`>= 100`), users write `n when n >= 100 => ...` (discharged by Tier-2 SMT) or `_ => ...`.

### 2.4 Elementary Interval Partitioning in Maranget Specialization

When Maranget's algorithm inspects column 0 of matrix $P$ over a discrete numeric/`Char` domain $\mathcal{D}(x) = \bigcup_r [L_r, R_r]$:

1. **Collect Cut Points:** Gather all endpoints of every interval pattern $[a_i, b_i]$ in column 0 intersected with $\mathcal{D}(x)$, plus the domain boundaries $L_r, R_r$:
   $$C = \text{sort\_dedup}\!\left( \{ L_r, R_r + 1 \mid [L_r, R_r] \in \mathcal{D}(x) \} \cup \{ a_i, b_i + 1 \mid [a_i, b_i] \text{ in col 0} \} \right)$$
   *(Using $+\infty$ / $-\infty$ sentinels when $\mathcal{D}(x)$ is unbounded on either side.)*
2. **Form Elementary Atomic Intervals:** Partition $\mathcal{D}(x)$ into $m \le 2K + 2|\mathcal{D}|$ pairwise-disjoint, contiguous atomic intervals:
   $$\Sigma_{\text{int}} = \{ I_1, I_2, \dots, I_m \} \quad \text{where } I_j = [c_j, c_{j+1} - 1] \subseteq \mathcal{D}(x)$$
3. **Exact Specialization $\mathcal{S}(I_j, P)$:**
   For each atomic interval $I_j \in \Sigma_{\text{int}}$, every row $i$ in column 0 either **completely contains** $I_j$ (if wildcard `_`, binding `n`, or range $[a_i, b_i] \supseteq I_j$) or is **completely disjoint** from $I_j$!
   - Include row $i$ in $\mathcal{S}(I_j, P)$ iff col 0 of row $i$ covers $I_j$, injecting $c_j \le x^{(v)} \le c_{j+1}-1$ into $\Phi_{\text{leaf}}$.
   - **Completeness Theorem:** Because $\biguplus_{j=1}^m I_j = \mathcal{D}(x)$ is an **exact partition**, $\mathcal{U}_{\text{SMT}}(P, \vec{q}; \Phi)$ is `true` iff $\exists I_j \in \Sigma_{\text{int}}$ such that $\mathcal{U}_{\text{SMT}}(\mathcal{S}(I_j, P), \vec{q}_{1..}; \Phi \land (x^{(v)} \in I_j))$ is `true`!
4. **Minimal Witness Coalescing:** Merge all uncovered atomic intervals $I_j$ that fail exhaustiveness into maximal contiguous ranges and report them verbatim in `E-TYP-NON-EXHAUSTIVE-MATCH` (e.g., `missing patterns: 10..=10, 51..=100`).

#### Concrete Worked Examples

**Example 2A — `U8` Exact Partition (Zero `_` Required):**
```gift
fn classify_byte(b: U8) -> ByteClass {
  match b {
    0..10     => .ControlLow,   // [0, 9]
    10..=31   => .ControlHigh,  // [10, 31]
    32..127   => .AsciiPrint,   // [32, 126]
    127       => .Del,          // [127, 127]
    128..=255 => .HighBit,      // [128, 255]
  }
  // Tier-1 Interval Union: [0,9] ∪ [10,31] ∪ [32,126] ∪ [127,127] ∪ [128,255] = [0,255] = D(U8)
  // Result: 100% EXHAUSTIVE in O(K log K), 0 SMT solver calls!
}
```

**Example 2B — Closed Refined `Int when 0 <= self && self <= 100` (Zero `_` Required):**
```gift
type Pct = Int when 0 <= self && self <= 100

fn grade(score: Pct) -> Grade {
  match score {
    0..60    => .Fail,   // [0, 59]
    60..70   => .D,      // [60, 69]
    70..80   => .C,      // [70, 79]
    80..90   => .B,      // [80, 89]
    90..=100 => .A,      // [90, 100]
  }
  // D(Pct) = [0, 100]. Union = [0, 100]. 100% EXHAUSTIVE!
  // If `90..=100` were mistakenly written `90..100` ([90, 99]), P1.0 immediately
  // reports `E-TYP-NON-EXHAUSTIVE-MATCH`: missing pattern `100`.
}
```

**Example 2C — Multi-Column Tuple of Refined Ranges + `Bool`:**
```gift
fn pricing_tier(pct: Pct, vip: Bool) -> Tier {
  match (pct, vip) {
    (0..50, _)      => .Standard,
    (50..=100, true)  => .Gold,
    (50..=100, false) => .Silver,
  }
  // Column 0 partitions [0,100] into {[0,49], [50,100]}.
  // On [0,49], col 1 has `_` -> covered.
  // On [50,100], col 1 has {true, false} = D(Bool) -> covered.
  // Result: 100% EXHAUSTIVE!
}
```

### 2.5 Open `..` Sum Types (`E-TYP-NON-EXHAUSTIVE-OPEN-SUM`)

Per `APPENDIX_A_FROZEN_EBNF.ebnf` L57 (`SumArm ::= ".." | ...`) and Law 21 (Zero-Downtime Rolling Evolution), an open sum type declares that wire peers running version $N+1$ may emit variant tags unknown to version $N$:

```gift
export type WebhookEvent =
  | PaymentSucceeded(PaymentId) #1
  | PaymentFailed(PaymentId)    #2
  | ..
```

**Hard Constitutional Law (`E-TYP-NON-EXHAUSTIVE-OPEN-SUM`):**
1. **Synthetic Unnameable Residual $\star_{\text{open}}$:** The Maranget constructor alphabet for an open sum $T$ is:
   $$\Sigma_T^{\text{open}} \;=\; \Sigma_T^{\text{live}} \;\cup\; \{ \star_{\text{open}} \}$$
   where $\Sigma_T^{\text{live}}$ excludes `_ #N` wire tombstones, and $\star_{\text{open}}$ can **only** be matched by an unguarded wildcard `_`, variable binding `other`, or `(_ | other) as whole`.
2. **Mandatory Fallback Arm:** Even if every declared variant in $\Sigma_T^{\text{live}}$ is covered, omitting an unguarded `_` or `other` arm emits **`E-TYP-NON-EXHAUSTIVE-OPEN-SUM`** (`P1.0`, `spec_immutable: true`) with a `MachineApplicable` fix inserting `_ => decide "handle future WebhookEvent variants"`.
3. **Anti-False-Warning Guarantee:** An unguarded `_ => ...` or `other => ...` arm on an open sum is **NEVER** flagged `W-TYP-UNREACHABLE-ARM`, because $\star_{\text{open}}$ remains inhabited.
4. **Ambient Narrowing Exemption (Exact Soundness):** If an enclosing `if`/`when` guard has *already* proven `ev is .PaymentSucceeded(_) | .PaymentFailed(_)` (so $\Phi_{\text{ambient}} \vdash \text{tag}(ev) \neq \star_{\text{open}}$), then $\star_{\text{open}}$ is pruned as UNSAT in $\Phi_{\text{leaf}}$, allowing a wildcard-free inner `match` without sacrificing rolling-upgrade safety.
5. **Nested Open Sums:** The law applies recursively inside tuples, records, and `Option<WebhookEvent>`: matching `Some(.PaymentSucceeded(_))`, `Some(.PaymentFailed(_))`, `None` still leaves `Some(★_open)` uncovered $\implies$ **`E-TYP-NON-EXHAUSTIVE-OPEN-SUM`**.

---

## 3. Flow-Sensitive `is` Smart-Narrowing Across Boolean Connectives

### 3.1 Dual-Environment Occurrence Typing Judgment

Every `Bool`-typed expression $e$ in a conditional or boolean connective is checked under a **dual-output occurrence-typing judgment** extending Core $\lambda_{\text{Gift}}$ v2:

$$\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z e : \text{Bool} \;!\; E \;\text{with}\; \varepsilon \;\leadsto\; (\Gamma^+, \Phi^+) \mid (\Gamma^-, \Phi^-)$$

where:
- **$(\Gamma^+, \Phi^+)$** is the **positive (true-branch) environment** guaranteed to hold whenever $e$ evaluates to `true`.
- **$(\Gamma^-, \Phi^-)$** is the **negative (false-branch) environment** guaranteed to hold whenever $e$ evaluates to `false`.
- Every entry in $\Gamma$ maps a **stable place** $p$ (a local `LowerIdent` or pure field projection path `x.a.b` rooted at a local, with no function calls or dynamic array indices) to $(T, \mu, \text{own}, \text{sec}, v)$ where $v \in \mathbb{N}$ is its current **SSA version**.
- **Bottom Environment $\bot$:** Represents unreachable control flow (produced by any expression of type `Never`, such as `return`, `fail`, `break`, `continue`, or a `Never`-returning call). $\bot$ is the identity element of environment join:
  $$\bot \sqcup (\Gamma, \Phi) = (\Gamma, \Phi), \qquad (\Gamma, \Phi) \sqcup \bot = (\Gamma, \Phi), \qquad \bot \sqcup \bot = \bot$$

### 3.2 Exact Positive & Negative Refinement Functions ($\text{narrow}^+, \text{narrow}^-$)

Given a place $p$ of type $T_p$ and a pattern $P$ tested in `p is P`:

1. **Positive Narrowing $\text{narrow}^+(T_p, P)$:**
   - **Typestate `design` $D\langle S \rangle$:** $\text{narrow}^+(D\langle S \rangle, P) = D\langle S \cap \text{states\_matched}(P) \rangle$.
     *(Example: `x : Order<*>` with `x is .Paid` $\implies$ `x : Order<Paid>`; `x : Order<*>` with `x is .Paid | .Shipped` $\implies$ `x : Order<Paid | Shipped>`.)*
   - **`StaleView<D<S>>` (Mode-3 Preservation):** $\text{narrow}^+(\text{StaleView}\langle D\langle S \rangle \rangle, P) = \text{StaleView}\langle D\langle S \cap \text{states\_matched}(P) \rangle \rangle$. Staleness is **never** stripped by `is`.
   - **`Option<T>` (`T?`):** `x is Some(_)` $\implies$ `x : Some<T>` (direct payload access / guaranteed unwrap); `x is None` $\implies$ `x : None`.
   - **Closed / Open Sum Types & ACI Error Unions:** Narrows the place's active variant set to $\Sigma_{\text{matched}}(P) \subseteq \Sigma_{T_p}$ (for open sums, matching concrete `.V1 | .V2` removes $\star_{\text{open}}$ from $\Gamma^+$!).
   - **Refined / Discrete Integers:** `x is 0..=100` intersects $\mathcal{D}(x)$ with $[0, 100]$ and asserts $0 \le x^{(v)} \le 100$ in $\Phi^+$.

2. **Negative Narrowing $\text{narrow}^-(T_p, P)$ — The Refutable Sub-Pattern Non-Subtraction Law:**
   A variant or state $V$ may be subtracted from $T_p$ in $\Gamma^-$ **if and only if** $P$'s sub-pattern for $V$ is **irrefutable** for $V$'s payload!

   $$\text{states\_exhausted}(P) \;=\; \{ V \in \Sigma_{T_p} \mid P \text{ covers } V \text{ with an irrefutable payload pattern under } \Phi \}$$
   $$\text{narrow}^-(D\langle S \rangle, P) \;=\; D\langle S \setminus \text{states\_exhausted}(P) \rangle$$

   - **Sound Subtraction:** `x is .Draft` or `x is .Draft(_)` or `x is .Draft(d)` has an irrefutable payload pattern $\implies \text{states\_exhausted}(P) = \{\text{Draft}\}$ $\implies \Gamma^-(x) = D\langle S \setminus \{\text{Draft}\} \rangle$.
   - **Sound Non-Subtraction:** `x is .Draft({ total: 0.00 })` has a *refutable* sub-pattern `total: 0.00` $\implies \text{states\_exhausted}(P) = \emptyset$ $\implies \Gamma^-(x) = D\langle S \rangle$ (still includes `Draft`!), while $\Phi^- = \Phi \land \neg(\text{state}(x^{(v)}) = \text{Draft} \land x^{(v)}.\text{total} = 0.00)$ preserves the exact SMT negation!

3. **Mode-3 `Secret<T>` Guard (`E-SEC-SECRET-BRANCH`):**
   Testing `p is P` when $c(\text{sec}(p)) = \text{Secret}$ is **statically forbidden** (`E-SEC-SECRET-BRANCH`, Law 14) to prevent timing side-channels.

### 3.3 Formal Boolean Connective Rules (`&&`, `||`, `!`)

#### Rule 1: Pattern Test `[T-IS-PLACE]`
$$\frac{
\Gamma(p) = (T_p, \mu, \text{Owned}, (\text{Public}, \iota), v) \qquad \Delta; \Phi \vdash P : (T_p, (\text{Public}, \iota)) \dashv B_P
}{
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z (p \text{ is } P) : \text{Bool} \;\leadsto\;
\big(\Gamma[p \mapsto \text{narrow}^+(T_p, P)] \cup B_P,\; \Phi \land \llbracket p^{(v)} \in P \rrbracket\big)
\;\big|\;
\big(\Gamma[p \mapsto \text{narrow}^-(T_p, P)],\; \Phi \land \neg \llbracket p^{(v)} \in P \rrbracket\big)
} \quad \text{[T-IS-PLACE]}$$

*(For non-place scrutinees `f() is P`, $p$ is bound to a fresh anonymous SSA temp $t^{(0)}$: bindings $B_P$ still propagate into $\Gamma^+$, while $\Gamma^-$ leaves user locals unchanged.)*

#### Rule 2: Short-Circuit Conjunction `[T-AND-FLOW]` (`e1 && e2`)
$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z e_1 : \text{Bool} \;\leadsto\; (\Gamma_1^+, \Phi_1^+) \mid (\Gamma_1^-, \Phi_1^-) \\
\Delta; \Gamma_1^+; \Phi_1^+; \Sigma; 't \vdash_Z e_2 : \text{Bool} \;\leadsto\; (\Gamma_2^+, \Phi_2^+) \mid (\Gamma_2^-, \Phi_2^-)
\end{array}
}{
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z (e_1 \mathbin{\&\&} e_2) : \text{Bool} \;\leadsto\;
(\Gamma_2^+,\; \Phi_2^+)
\;\big|\;
\big(\text{drop\_new\_bv}(\Gamma, \Gamma_1^- \sqcup \Gamma_2^-),\; \Phi \land (\Phi_1^- \lor \Phi_2^-)\big)
} \quad \text{[T-AND-FLOW]}$$

**Key Consequence (`if x is .Paid && x.paid_at > cutoff`):**
1. $e_1 = (\texttt{x is .Paid})$ produces $\Gamma_1^+(x) = \texttt{Order<Paid>}$ and $\Phi_1^+ = \Phi \land (\text{state}(x^{(v)}) = \text{Paid})$.
2. $e_2 = (\texttt{x.paid\_at > cutoff})$ is type-checked under $(\Gamma_1^+, \Phi_1^+)$, so **`x` already has type `Order<Paid>`** on the RHS of `&&`! Total field projection `x.paid_at` succeeds with zero unwrap, and $\Phi_2^+ = \Phi_1^+ \land (x^{(v)}.\text{paid\_at} > \text{cutoff})$.
3. Inside the `then` block: $\Gamma_{\text{then}} = \Gamma_2^+$ (`x: Order<Paid>`) and $\Phi_{\text{then}} = \Phi_2^+$.

#### Rule 3: Negation `[T-NOT-FLOW]` (`!e`)
$$\frac{
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z e : \text{Bool} \;\leadsto\; (\Gamma^+, \Phi^+) \mid (\Gamma^-, \Phi^-)
}{
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z (\mathord{!}e) : \text{Bool} \;\leadsto\;
\big(\text{drop\_new\_bv}(\Gamma, \Gamma^-),\; \Phi^-\big)
\;\big|\;
\big(\text{drop\_new\_bv}(\Gamma, \Gamma^+),\; \Phi^+\big)
} \quad \text{[T-NOT-FLOW]}$$

*Note:* `!` strictly **swaps** positive and negative environments and drops any fresh pattern bindings introduced inside $e$ (because if $e$ is false, its bindings do not exist; and if `!e` is false, bindings inside a negated sub-expression do not leak outward into `else` unless bound via `let ... else`).

#### Rule 4: Short-Circuit Disjunction `[T-OR-FLOW]` (`e1 || e2`)
$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z e_1 : \text{Bool} \;\leadsto\; (\Gamma_1^+, \Phi_1^+) \mid (\Gamma_1^-, \Phi_1^-) \\
\Delta; \Gamma_1^-; \Phi_1^-; \Sigma; 't \vdash_Z e_2 : \text{Bool} \;\leadsto\; (\Gamma_2^+, \Phi_2^+) \mid (\Gamma_2^-, \Phi_2^-)
\end{array}
}{
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z (e_1 \mathbin{||} e_2) : \text{Bool} \;\leadsto\;
\big(\Gamma_1^+ \sqcup_{\text{bv}} \Gamma_2^+,\; \Phi \land (\Phi_1^+ \lor \Phi_2^+)\big)
\;\big|\;
\big(\text{drop\_new\_bv}(\Gamma, \Gamma_2^-),\; \Phi_2^-\big)
} \quad \text{[T-OR-FLOW]}$$

**Key Consequence (`if !(x is .Paid) || x.paid_at > cutoff`):**
Trace the exact derivation step-by-step for `x : Order<Draft | Paid>`:
1. Inner `x is .Paid` $\leadsto (\Gamma_a^+, \Phi_a^+) \mid (\Gamma_a^-, \Phi_a^-)$ where:
   - $\Gamma_a^+(x) = \texttt{Order<Paid>}$, $\Phi_a^+ = \Phi \land (\text{state}(x^{(v)}) = \text{Paid})$.
   - $\Gamma_a^-(x) = \texttt{Order<Draft>}$, $\Phi_a^- = \Phi \land (\text{state}(x^{(v)}) \neq \text{Paid})$.
2. Apply `[T-NOT-FLOW]` to `!(x is .Paid)`:
   - $\Gamma_1^+ = \Gamma_a^-$ (`x : Order<Draft>`)
   - $\Gamma_1^- = \Gamma_a^+$ (**`x : Order<Paid>`**!)
3. Apply `[T-OR-FLOW]`: $e_2 = (\texttt{x.paid\_at > cutoff})$ is checked under $(\Gamma_1^-, \Phi_1^-)$!
   - Because $\Gamma_1^-(x) = \texttt{Order<Paid>}$, **`x.paid_at > cutoff` sees `x : Order<Paid>`** and type-checks cleanly!
   - $\Gamma_2^+(x) = \texttt{Order<Paid>}$, $\Phi_2^+ = \Phi_1^- \land (x^{(v)}.\text{paid\_at} > \text{cutoff})$.
   - $\Gamma_2^-(x) = \texttt{Order<Paid>}$, $\Phi_2^- = \Phi_1^- \land (x^{(v)}.\text{paid\_at} \le \text{cutoff})$.
4. Resulting `if` branches:
   - **`then` branch:** $\Gamma_{\text{then}}(x) = \Gamma_1^+(x) \sqcup \Gamma_2^+(x) = \texttt{Order<Draft>} \sqcup \texttt{Order<Paid>} = \texttt{Order<Draft | Paid>}$ (sound: `x` might have entered via `!(x is .Paid)`!).
   - **`else` branch:** $\Gamma_{\text{else}}(x) = \Gamma_2^-(x) = \texttt{Order<Paid>}$ with $\Phi_{\text{else}} \vdash \text{state}(x^{(v)}) = \text{Paid} \land x^{(v)}.\text{paid\_at} \le \text{cutoff}$!

*(Note on `Gamma_1^+ ⊔_bv Gamma_2^+`: if `e1` and `e2` introduce pattern bindings, a binding `b` survives into the `then`-branch of `e1 || e2` ONLY if both `e1` and `e2` bind `b` with identical type, mode, and security label—mirroring Law OR-1; otherwise referencing `b` in the `then`-branch emits **`E-PAT-IS-BINDING-SCOPE`**.)*

### 3.4 Post-Diverging-Branch Narrowing via `Never` (`[T-IF-FLOW]`)

#### Formal Typing Rule `[T-IF-FLOW]` (With `Never` Continuation Narrowing)

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z e_{\text{cond}} : \text{Bool} \;\leadsto\; (\Gamma^+, \Phi^+) \mid (\Gamma^-, \Phi^-) \\
\Delta; \Gamma^+; \Phi^+; \Sigma; 't \vdash_Z b_{\text{then}} : T_1 \;!\; E_1 \;\text{with}\; \varepsilon_1 \dashv \Omega_1 \\
\Delta; \Gamma^-; \Phi^-; \Sigma; 't \vdash_Z b_{\text{else}} : T_2 \;!\; E_2 \;\text{with}\; \varepsilon_2 \dashv \Omega_2 \\
\Omega_i = \bot \text{ iff } T_i \equiv \text{Never} \qquad \Omega_{\text{out}} = \Omega_1 \sqcup \Omega_2
\end{array}
}{
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z \text{if } e_{\text{cond}}\; b_{\text{then}} \text{ else } b_{\text{else}} : (T_1 \sqcup T_2) \;!\; (E_1 \mid E_2) \;\text{with}\; (\varepsilon_1 + \varepsilon_2) \dashv \Omega_{\text{out}}
} \quad \text{[T-IF-FLOW]}$$

*(An `if` without an explicit `else` has implicit `else { () }` of type `Unit` and output environment $\Omega_2 = (\Gamma^-, \Phi^-)$.)*

#### Exact Proof of Post-Diverging-Branch Narrowing (`if x is .Draft { return ... }; x.paid_at`)
Given `x : Order<Draft | Paid>`:
```gift
fn audit_paid(x: Order<Draft | Paid>) -> Timestamp ! AuditErr {
  if x is .Draft {
    return fail .NotYetPaid    // b_then : Never  ==>  Ω_1 = ⊥
  }
  // Implicit else: b_else = {} : Unit  ==>  Ω_2 = (Γ⁻, Φ⁻)
  // where Γ⁻(x) = Order<{Draft, Paid} \ {Draft}> = Order<Paid>!
  // Post-if environment: Ω_out = ⊥ ⊔ (Γ⁻, Φ⁻) = (Γ⁻, Φ⁻)!
  x.paid_at                    // VALID! x : Order<Paid> in remainder of block!
}
```

And symmetrically when the `else` branch diverges:
```gift
fn require_paid(x: Order<*>) -> Timestamp ! AuditErr {
  if x is .Paid {
    log_paid(x.paid_at)        // Ω_1 = (Γ⁺, Φ⁺) where x : Order<Paid>
  } else {
    fail .NotPaid              // b_else : Never  ==>  Ω_2 = ⊥
  }
  // Ω_out = (Γ⁺, Φ⁺) ⊔ ⊥ = (Γ⁺, Φ⁺)  ==>  x : Order<Paid>!
  x.paid_at
}
```

And when **both** branches diverge (`Ω_1 = ⊥` and `Ω_2 = ⊥`), `Ω_out = ⊥`, so any statement following the `if` is flagged as unreachable (`W-TYP-UNREACHABLE-CODE`).

### 3.5 Soundness Guardrails: SSA Invalidation, Loops & `is` Binding Scope

1. **SSA Version Invalidation on `var` Mutation:**
   Whenever a narrowed mutable place `var x` is reassigned (`x = new_val`) or passed to a `var` transition (`x.ship(tracking)`), its SSA version increments $x^{(v)} \to x^{(v+1)}$:
   - All prior `is`-narrowed types and $\Phi$ predicates bound to $x^{(v)}$ are **immediately detached** from $x^{(v+1)}$.
   - Any post-narrowing type for $x^{(v+1)}$ comes solely from the new RHS type or the transition's `from ... -> Target` typestate signature.
   - This makes TypeScript/Kotlin-style stale-narrowing bugs mathematically impossible.
2. **Loop-Head Widening (`while` / `for`):**
   Inside a `while cond { body }` loop, if `body` mutates `var x`, the loop-entry environment widens `x` to the join of its pre-loop type and back-edge type before re-checking `cond`, preventing a narrowing established before the loop from falsely holding on iteration 2 after `x` changed state.
3. **Strict `is` Binding Scope (`E-PAT-IS-BINDING-SCOPE`):**
   - Bindings introduced by `e is Pat` (e.g., `if opt is Some(v) && v > 0`) are live **only** on the positive path of `&&`, inside the `then` block of `if`, inside the body of `while`, and in the remainder of a block after `when cond else diverge`.
   - Bindings **never** escape negation (`!`), asymmetric disjunction (`||`), `else` blocks, or standalone boolean expressions (`let ok = x is Some(v); use(v)` $\implies$ **`E-PAT-IS-BINDING-SCOPE`**).
   - `var` bindings are forbidden inside `e is Pat` (use `let Pat = e else { ... }` or `match e { ... }`), preventing ambiguous partial-mutation scopes inside arbitrary boolean expressions.

---

## 4. Irrefutable vs. Refutable Pattern Law (`let` vs. `let ... else`)

### 4.1 Formal Inductive Definition of Irrefutability

A pattern $P$ is **irrefutable** for scrutinee type $\tau$ under ambient path condition $\Phi$ iff $P$ matches **every possible runtime value** of $\tau$ consistent with $\Phi$ — equivalently, iff the 1-row Maranget + Tier-1 interval-union matrix $[(P, \text{true})]$ is **100% exhaustive**:

$$\Phi; \Sigma \vdash \text{Irrefutable}(P : \tau) \;\iff\; \neg\,\mathcal{U}_{\text{SMT}}\big([(P, \text{true})],\; (\_);\; \Phi\big)$$

Because this definition reuses the **exact same** Maranget + Tier-1 interval-union engine from §2, there is zero divergence between `match` exhaustiveness and `let` irrefutability!

#### Complete Refutability Classification Table

| # | Pattern Form $P$ | Scrutinee Type $\tau$ | Irrefutable? | Exact Condition & Rationale |
| :-: | :--- | :--- | :---: | :--- |
| 1 | `_` or `x` or `var x` | Any $\tau$ | **Always Yes** | Matches every value unconditionally. |
| 2 | `(P₁, ..., Pₙ)` | `(τ₁, ..., τₙ)` | **Iff all $P_i$ irrefutable** | Componentwise irrefutability. |
| 3 | `R { f₁: P₁, .. }` or `{ f₁: P₁, .. }` | Record `R` | **Iff all $P_i$ irrefutable** | Single-constructor product type. |
| 4 | `.Only(P)` | Closed 1-variant sum `type T = \| Only(A)` | **Iff $P$ irrefutable** | $\Sigma_T = \{\text{Only}\}$ (ignoring `_ #N` tombstones). |
| 5 | `.V(P)` | Multi-variant closed sum `\| V(A) \| W(B)` | **No** *(unless $\Phi$ prunes all other variants)* | Refutable unless ambient $\Phi$ already proved `x is .V(_)`. |
| 6 | `.Only(P)` | **Open** 1-variant sum `type T = \| Only(A) \| ..` | **NEVER** *(unless $\Phi$ excludes $\star_{\text{open}}$)* | $\Sigma_T^{\text{open}} = \{\text{Only}, \star_{\text{open}}\}$ has $\ge 2$ constructors! |
| 7 | `P₁ \| P₂` | Closed sum / `Bool` / refined int | **Iff union covers $\mathcal{D}(\tau, \Phi)$** | E.g. `let (.A(x) \| .B(x)) = ab` is **irrefutable** on `type AB = \| A(U64) \| B(U64)`! |
| 8 | `a..=b` / `a..b` / `Lit` | `U8` / refined `Int` / `Bool` | **Iff interval $= \mathcal{D}(\tau, \Phi)$** | E.g. `let 0..=255 = byte` or `let 0..=100 = pct` is irrefutable; `let 0..10 = byte` is **refutable**. |
| 9 | `[P₁, ..., Pₙ]` | Fixed array `[T; N]` or SMT-proven `len == N` | **Iff $n = N$ and all $P_i$ irrefutable** | On dynamic `Slice<T>`/`Vec<T>` without $\Phi \vdash \text{len} = n$, refutable (except `[..rest]`). |
| 10 | `P as id` | Any $\tau$ | **Iff $P$ irrefutable** | Whole-value alias does not restrict matching. |

### 4.2 Typing Rules: `let Pat = expr` vs. `let Pat = expr else { ... }`

#### Rule `[T-LET-IRREFUTABLE]` (`E-TYP-REFUTABLE-LET`)
$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z e : \tau \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma_1; \Phi_1 \\
\Phi_1; \Sigma \vdash \text{Irrefutable}(P : \tau) \qquad \Delta; \Phi_1 \vdash P : (\tau, \text{sec}) \dashv B_P
\end{array}
}{
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z \text{let } P = e : \text{Unit} \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma_1 \cup B_P;\; \Phi_1 \land \llbracket e \in P \rrbracket
} \quad \text{[T-LET-IRREFUTABLE]}$$

- If $\neg \text{Irrefutable}(P : \tau)$, `P1.0` rejects the binding with **`E-TYP-REFUTABLE-LET`**, displaying the exact uncovered witness from Maranget / Tier-1 interval-union and offering two `MachineApplicable` fixes:
  1. Attach `else { fail ... }` / `else { return ... }` (converting to `let ... else`), or
  2. Convert to `match expr { ... }`.

#### Rule `[T-LET-ELSE-REFUTABLE]` (`E-TYP-LET-ELSE-NON-DIVERGING`)
$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z e : \tau \;!\; E_1 \;\text{with}\; \varepsilon_1 \dashv \Gamma_1; \Phi_1 \\
\Delta; \Phi_1 \vdash P : (\tau, \text{sec}) \dashv B_P \qquad c(\text{sec}) = \text{Public} \\
\Delta; \Gamma_1^-; \Phi_1^-; \Sigma; 't \vdash_Z b_{\text{else}} : \text{Never} \;!\; E_2 \;\text{with}\; \varepsilon_2 \\
\Delta; \Gamma_1^+ \cup B_P; \Phi_1^+; \Sigma; 't \vdash_Z s_{\text{rest}} : T \;!\; E_3 \;\text{with}\; \varepsilon_3 \dashv \Gamma'; \Phi'
\end{array}
}{
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z \text{let } P = e \text{ else } b_{\text{else}};\; s_{\text{rest}} : T \;!\; (E_1 \mid E_2 \mid E_3) \;\text{with}\; (\varepsilon_1 + \varepsilon_2 + \varepsilon_3) \dashv \Gamma'; \Phi'
} \quad \text{[T-LET-ELSE-REFUTABLE]}$$

**Exact Constraints on `let Pat = expr else { ... }`:**
1. **Mandatory Divergence (`E-TYP-LET-ELSE-NON-DIVERGING`):** $b_{\text{else}}$ MUST have type `Never` (via `return`, `fail`, `break`, `continue`, or a `Never`-returning call). Falling off the end of `else { ... }` with `Unit` or a value is a hard compile error.
2. **Negative Narrowing Inside `else`:** When $e$ is a place $p$, $b_{\text{else}}$ is checked under $(\Gamma_1^-, \Phi_1^-)$ — so `let .Paid(p) = order else { log_non_paid(order); fail .NotPaid }` knows `order` is not `.Paid` inside `else`, and narrows `order` to `Order<Paid>` in `s_rest`!
3. **Dead `else` Warning (`W-TYP-IRREFUTABLE-LET-ELSE`):** If $\Phi_1; \Sigma \vdash \text{Irrefutable}(P : \tau)$ already holds, the `else` block is provably dead and `P1.0` emits **`W-TYP-IRREFUTABLE-LET-ELSE`** with a `MachineApplicable` fix removing the dead `else` clause.
4. **Other Irrefutable-Only Positions:** `const let Pat = ...`, `for Pat in iter`, `parallel (...) for Pat in iter`, and `let Pat = expr compensate { ... }` ALL enforce `E-TYP-REFUTABLE-LET` (none of these positions accept an `else` divergence clause; use `for x in iter { let Pat = x else { continue }; ... }` for filtering loops).

---

## 5. Lowering to Core $\lambda_{\text{Gift}}$ v2, `M0-ANF` & Wall 2 (`GFC1 v2`) — Zero TCB Bloat

Every construct in Lock A14 compiles cleanly in Wall 1 (`P1.0`–`P4`) with **+0 new Wall 2 opcodes** and **zero `unsafe` Rust-0**:

1. **Or-Patterns (`P1 | P2`):** Lowered in `P3.5` to a shared join block `bb_arm(slot_1, ..., slot_m)` in `M0-ANF` with per-branch field projections. Identical Rust-0 codegen uses standard `match` with canonical bindings; zero runtime branching overhead and zero arm-body duplication.
2. **Tier-1 Interval-Union Exhaustiveness:** Lowered to integer range switches (`0..=9 => ...`) in `M0-ANF` and Rust-0. Because `P1.0` proves $\biguplus I_j = \mathcal{D}(\tau, \Phi)$, any closed refined `Int` `match` emits a single verified `GFC1 v2` `Alethe` / `LIA` range-cover certificate for Wall 2 (`gift-verifier`), allowing Rust-0 codegen to omit panic branches in Zone A (`#![no_std]`, zero `unreachable!()` panic paths in verified `core_m0`!).
3. **Flow-Sensitive `is` Narrowing & `Never` Continuation:** Lowered in `P3.5` to explicit tagged-enum / typestate discriminant switches in `M0-ANF`, where narrowed field projections (`x.paid_at`) become direct typed payload reads on the matched variant arm — zero `Option::unwrap()`, zero runtime re-checking, zero `unsafe` transmutes.
4. **`let Pat = expr else { ... }`:** Desugars 100% compositionally into `match expr { Pat => { <s_rest> }, _ => <b_else> }` in Core $\lambda_{\text{Gift}}$ v2 (preserving `M0-ANF` linearity and `PersistedCps` suspension points across `s_rest`).

---

## 6. Unified Diagnostic Registry Delta (`gift.diag.v1`)

| Diagnostic Code | Pass | Severity | `MachineApplicable` | Trigger Condition & Remediation |
| :--- | :---: | :---: | :---: | :--- |
| **`E-TYP-OR-PAT-BINDING-MISMATCH`** | `P1.0` | `error` | `false` | Branches of `P1 \| P2` differ in bound `LowerIdent` set, exact type, `var`/`let` mutability mode, or Mode-3 security label (`Public`/`Secret`/`Verified`/`StaleView`/`Untrusted`). |
| **`E-TYP-DUPLICATE-PAT-BINDING`** | `P1.0` | `error` | `false` | Same `LowerIdent` bound more than once in a single conjunctive pattern (e.g., `.Pair(x, x)` or `Some(x) as x`). Fix: bind distinct names + `when x == y`. |
| **`E-TYP-NON-EXHAUSTIVE-OPEN-SUM`** | `P1.0` | `error` | `true` | `match` on an open `..` sum type lacks an unguarded `_` or `other` arm covering $\star_{\text{open}}$ (and $\Phi$ does not exclude $\star_{\text{open}}$). Fix: append `_ => decide "..."`. |
| **`E-TYP-PAT-RANGE-OUT-OF-BOUNDS`** | `P1.0` | `error` | `false` | Range/literal pattern endpoint exceeds underlying fixed-width integer or `Char` bounds (e.g., `0..=300` on `U8`). |
| **`E-TYP-REFUTABLE-LET`** | `P1.0` | `error` | `true` | Refutable pattern used in `let Pat = expr`, `const let`, `for`, or `let ... compensate` without `else`. Fix: attach `else { fail ... }` or rewrite as `match`. |
| **`E-TYP-LET-ELSE-NON-DIVERGING`** | `P1.0` | `error` | `false` | `else { ... }` block of `let Pat = expr else { ... }` has non-`Never` type. Fix: terminate with `return`, `fail`, `break`, or `continue`. |
| **`E-PAT-IS-BINDING-SCOPE`** | `P1.0` | `error` | `false` | Pattern binding from `e is Pat` referenced outside its valid positive flow scope (across `!`, asymmetric `||`, `else`, or detached boolean local), or `var` used inside `is Pat`. |
| **`W-TYP-EMPTY-RANGE-PAT`** | `P1.0` | `warning` | `true` | Range pattern `a..b` ($a \ge b$) or `a..=b` ($a > b$) denotes the empty interval $\emptyset$. |
| **`W-TYP-IRREFUTABLE-LET-ELSE`** | `P1.0` | `warning` | `true` | `let Pat = expr else { ... }` where `Pat` is already provably irrefutable; `else` block is dead code. Fix: remove `else { ... }`. |

*(Existing codes referenced and unchanged: `E-TYP-NON-EXHAUSTIVE-MATCH`, `W-TYP-UNREACHABLE-ARM`, `W-TYP-UNREACHABLE-CODE`, `E-TYP-IMPURE-MATCH-GUARD`, `E-GUARD-MOVES-LINEAR`, `E-SEC-SECRET-BRANCH`, `W-VER-GUARD-SMT-INCOMPLETE`.)*

---

## 7. Hostile Edge-Case & Regression Verification Matrix

| # | Hostile Test Case | Expected Static Verdict | Governing Law / Rule |
| :-: | :--- | :--- | :--- |
| 1 | `match e { .A(x, y) \| .B(y, x) => (x, y) }` (matching types) | **ACCEPT** (`bb_arm(slot_x, slot_y)`) | §1.3 Law OR-1 (order-independent map equality) |
| 2 | `match e { .A(var x, y) \| .B(y, x) => ... }` | **REJECT** `E-TYP-OR-PAT-BINDING-MISMATCH` | §1.2 Law OR-1 (mutability mode mismatch: `Var` vs `Let`) |
| 3 | `match e { .A(var b, t) \| .B(t, var b) => { b.push(t); b } }` | **ACCEPT** (single-execution linear `Owned` slot) | §1.4 Theorem 1.1 |
| 4 | `match e { .A(x) \| .B(x) => ... }` (`x: Untrusted<U64>` vs `Verified<U64>`) | **REJECT** `E-TYP-OR-PAT-BINDING-MISMATCH` | §1.2 Law OR-1 (Mode-3 taint label mismatch) |
| 5 | `match b { 0..10 => ..., 10..=255 => ... }` (`b: U8`) | **ACCEPT** (Tier-1 `[0,9] ∪ [10,255] = [0,255]`) | §2.4 Interval-Union Exhaustiveness |
| 6 | `match pct { 0..50 => ..., 50..100 => ... }` (`Pct = Int when 0 <= self && self <= 100`) | **REJECT** `E-TYP-NON-EXHAUSTIVE-MATCH` (witness: `100`) | §2.2–2.4 Half-open `50..100` misses `100` |
| 7 | `match ev { .Created(_) => ..., .Updated(_) => ... }` (`ev` is open `..` sum) | **REJECT** `E-TYP-NON-EXHAUSTIVE-OPEN-SUM` | §2.5 Synthetic $\star_{\text{open}}$ law |
| 8 | `if x is .Paid && x.paid_at > cutoff { ... }` (`x: Order<*>`) | **ACCEPT** (`x: Order<Paid>` on RHS of `&&` and in `then`) | §3.3 `[T-IS-PLACE]` + `[T-AND-FLOW]` |
| 9 | `if !(x is .Paid) \|\| x.paid_at > cutoff { ... } else { x.paid_at }` | **ACCEPT** (`x: Order<Paid>` on RHS of `\|\|` AND in `else`) | §3.3 `[T-NOT-FLOW]` + `[T-OR-FLOW]` |
| 10 | `if x is .Draft { return 0 }; x.paid_at` (`x: Order<Draft \| Paid>`) | **ACCEPT** (`⊥ ⊔ Γ⁻` narrows `x` to `Order<Paid>`) | §3.4 `[T-IF-FLOW]` (`Never` continuation) |
| 11 | `if x is .Draft({ total: 0.00 }) { return 0 }; x.paid_at` | **REJECT** `E-TYP-STATE-FIELD-UNAVAILABLE` | §3.2 Refutable sub-pattern non-subtraction |
| 12 | `if var_x is .Paid { var_x = make_draft(); var_x.paid_at }` | **REJECT** `E-TYP-STATE-FIELD-UNAVAILABLE` | §3.5 SSA version invalidation ($x^{(0)} \to x^{(1)}$) |
| 13 | `let Some(v) = opt` | **REJECT** `E-TYP-REFUTABLE-LET` | §4.2 `[T-LET-IRREFUTABLE]` |
| 14 | `let Some(v) = opt else { fail .Missing }; v` | **ACCEPT** (`v` bound in rest; `else: Never`) | §4.2 `[T-LET-ELSE-REFUTABLE]` |
| 15 | `let (.A(x) \| .B(x)) = ab` (`type AB = \| A(U64) \| B(U64)`) | **ACCEPT** (1-row Maranget exhaustive $\implies$ irrefutable) | §4.1 Irrefutability Table #7 |
| 16 | `let .Only(x) = open_one` (`type OpenOne = \| Only(U64) \| ..`) | **REJECT** `E-TYP-REFUTABLE-LET` ($\star_{\text{open}}$ uncovered) | §4.1 Irrefutability Table #6 |

---

## 8. 25-Point Supreme Audit Constitution Compliance Summary

- **Laws 1, 2, 3 (Zero-Fear-of-Backend-Complexity, Pure Design Only, Full Rationale):** Pushes interval-union partitioning, dual-environment occurrence typing, and canonical `PatOr` slot lowering into Wall 1 (`P1.0`/`P3.5`), keeping user syntax minimal with zero Rust implementation code.
- **Laws 4, 5, 6, 7, 8 (Zero `@`, 7 Constructs, 30 Frozen Keywords, Lexer Naming, Clean Ops):** `+0` global keywords, `0` `@` attributes, `Pat as LowerIdent` disjoint from `Expr as UpperType`.
- **Laws 9, 11, 12, 13 (Zero Magic Limits, 5 Impossibilities, Dual-Wall Hygiene, Evidence Lattice):** Tier-1 interval-union is exact $O(K \log K)$ with zero arbitrary caps; Tier-2 SMT uses `gift.toml [limits.smt.guard_timeout_ms]` with sound conservative fallback; `+0` Wall 2 opcodes.
- **Laws 14, 15, 16, 20, 21, 23, 25 (3-Zone/Mode-3, MVS-2A, Typestate, Financial `Decimal<S>`, Rolling Evolution, Diagnostics, SSOT):** `Secret<T>` branching blocked, `StaleView<D<S>>` preserved, `var` single-execution linearity & invariance preserved, `Decimal<S>` exact ticks supported, open `..` sums protected by `E-TYP-NON-EXHAUSTIVE-OPEN-SUM`, and 9 orthogonal `gift.diag.v1` codes locked with `MachineApplicable` patches.
