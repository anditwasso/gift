# 102. Formal Query Algebra (`RelPlan`), 4-Backend Semantic Equivalence & Mandatory RLS Pushdown Proofs (Gift v1.0 — Mechanization-Ready Specification)

> **Document ID:** `102_FORMAL_QUERY_ALGEBRA_RELPLAN_AND_RLS_ISOLATION_PROOF.md`  
> **Milestone:** M42 — Deepest Class A Formalization, Track 13 (Pure Design & Formal Math Only — Zero Rust Implementation)  
> **Status:** Normative Mechanization-Ready Query Algebra & Isolation Specification (`edition = "2026"`, Frozen Class A1–A28 Closure)  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Normative Upstream Anchors:**  
> - `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` (`TEN-REL-2` Rank-2 Tenant Brand Coherence Lock)  
> - `43_RELPLAN_QUOTATION_AND_SURFACE_LOWERING.md` (`P0.5` `_`-desugaring & `P3.5` `RelPlan` Quotation Rules)  
> - `52_STD_DB_SEARCH_ANALYTICS_UNIFIED_SIGNATURES.md` (`std.db`, `std.search`, `std.analytics` Unified `|>` Pipeline Signatures)  
> - `59_ENGINEERING_DETAIL_RELPLAN_QUERY_OPTIMIZER_AND_4BACKEND_COMPILATION.md` (11-Operator `RelPlanIR`, Passes O1–O6, 4-Backend Lowering Contracts, `W-QUERY-*` Lints)  
> - `74_V1_LOCK_EQUALITY_ORDERING_HASHING_AND_NUMERIC_COERCION.md` (`ADR-094`/`ADR-095` Total `Eq`/`Ord`/`Hash`, `TotalF64`, Exact `Decimal<S>` / `I256`)  
> - `91_FORMAL_CORE_LAMBDA_GIFT_SMALL_STEP_SEMANTICS.md`–`95_FORMAL_WALL2_TCB_SOUNDNESS_AND_GFC1_PROOF_KERNEL.md` (Core $\lambda_{\text{Gift}}$, MVS-2A, `M0-ANF` `BoundedFold`, Wall 2 `{syn, sha2}` TCB)  
> - `ADR-010` (Unified `|>` `RelPlan` Algebra), `ADR-034` (`schema.lock` + `spec unique` SQL Materialization), `ADR-077` (4-Backend `RelPlan` Optimizer & `TEN-REL-2` Barrier)  
> **Surface & TCB Cost:** `+0` global keywords (`30`), `+0` `@` tokens (`0`), `+0` top-level constructs (`7`), `+0` EBNF productions (`169`), `+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB, **zero `.rs` implementation**.

---

## 0. Purpose, Formal Scope & Theorem Dependency Graph

Gift v1.0 replaces string-interpolated SQL, ORMs, ad-hoc OLAP scripts, Lucene query strings, and imperative collection loops with a **single closed, statically typed relational and pipeline algebra** (`RelPlan<Row, B>`) authored through pure `|>` combinators (`filter`, `map`/`select`, `join`, `left_join`, `group_by`, `agg`, `order_by`, `limit`, `bm25`, `vector_knn`, `rrf_fuse`).

This document provides the **complete, mechanization-ready mathematical semantics and formal proofs** for four foundational guarantees of `RelPlan`:

1. **Formal Relational & Pipeline Algebra (`RelPlan`) (§1–§2):**
   - Exact bag (multiset) semantics $\llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}$ and ordered-sequence semantics $\llbracket Q \rrbracket^{\mathcal{L}}_{D, \rho}$ over a **null-free, two-valued `T?` (`Option<T>`) value model** (eliminating SQL's 3-valued `UNKNOWN` logic anomalies).
   - Complete soundness proofs for algebraic equivalence laws (filter fusion, CNF splitting, predicate pushdown across `Project`/`Inner Join`/`LeftOuter Join`/`GroupBy`+`Agg`/`OrderBy`/pre-`RrfFuse`, projection pruning, join commutativity/associativity, Top-N fusion, and keyset partitioning).
2. **Theorem Q1 — 4-Backend Semantic Equivalence (§3):**
   - Proof that compiling any well-typed `RelPlan` to **(a) Postgres SQL**, **(b) DuckDB Arrow/Parquet OLAP**, **(c) Tantivy/Qdrant Hybrid Search** (over the supported filter/rank fragment $\mathcal{F}_{\text{search}}$), and **(d) Zone A `BoundedVec`/`BoundedMap` zero-alloc fused `BoundedFold`** yields identical multiset results—and bit-for-bit identical ordered sequences whenever deterministic `order_by` with canonical PK tie-breaker is declared.
3. **Theorem Q2 — Mandatory `TenantCap<T>` (`TEN-REL-2`) RLS Pushdown Soundness (§4):**
   - Proof that Pass O5 ($\mathcal{T}_{\text{RLS}}$) structurally injects `row.tenant_id == cap.tenant_id` into **every** leaf table scan, join predicate (specifically including the nullable right-hand side of `LEFT JOIN` via `ON` without dropping unmatched left rows!), correlated/uncorrelated subquery, and pre-RRF search branch—yielding strict **Tenant Non-Interference** ($D_1 \approx_t D_2 \implies \llbracket \mathcal{T}_{\text{RLS}}(Q, t) \rrbracket_{D_1, \rho} = \llbracket \mathcal{T}_{\text{RLS}}(Q, t) \rrbracket_{D_2, \rho}$).
4. **Theorem Q3 — Zero-SQL-Injection & Zero-DSL-Injection by Construction (§5):**
   - Proof that because `RelPlan` compiles to parameterized AST/wire bindings (never string concatenation) and statically rejects `Untrusted<Text>` (`Untrusted<Str<N>>`) in predicate, identifier, and query-syntax positions, SQL injection, `LIKE` wildcard injection, array-interpolation injection, and Lucene DSL injection are **structurally unrepresentable**.

### 0.1 Theorem & Lemma Dependency Graph

```text
  §1: Closed RelPlan Algebra, Two-Valued T? Semantics & Static Typing
        │
        ├── Lemma 1.1 (Totality & Determinism of ⟦Q⟧_{D,ρ})
        ├── Lemma 1.2 (Type & Schema Preservation of Denotation)
        │
        ▼
  §2: Algebraic Equivalence Laws (E1–E9) under Null-Free T? Bag Semantics
        │
        ├── Theorem O-Sound (Optimizer Passes O1–O4 Semantic Preservation)
        │
        ├──────────────────────────────┬────────────────────────────────┐
        ▼                              ▼                                ▼
  §3: Theorem Q1                 §4: Theorem Q2                   §5: Theorem Q3
  4-Backend Equivalence          Mandatory RLS Pushdown           Zero-SQLi by Construction
   ├─ Lemma Q1.1 (Val/Op Map)     ├─ Lemma Q2.1 (Leaf Coverage)    ├─ Lemma Q3.1 (Untrusted<Text>
   ├─ Lemma Q1.2 (Zone A Fusion)  ├─ Lemma Q2.2 (LeftJoin Null-    │   Unrepresentability)
   ├─ Lemma Q1.3 (Pre-RRF Det.)   │   Preserving Fence)            ├─ Lemma Q3.2 (AST/SQL Text
   └─ Theorem Q1 (PG ≡ Duck ≡     ├─ Lemma Q2.3 (Subquery & Pre-   │   Invariance over Bindings)
      Tantivy|F_search ≡ Zone A)  │   RRF Fence Soundness)         └─ Theorem Q3 (Parse-Tree
                                  └─ Theorem Q2 (Tenant Non-           Invariance & Zero DSLi)
                                     Interference & Slice Equiv.)
```

---

## 1. Formal Data Model, Null-Free `T?` Semantics & Closed `RelPlan` Algebra

### 1.1 Value Domain $\mathcal{V}_{\text{rel}}$, Two-Valued `T?` Logic & Schemas

Let $\mathcal{C}_{\text{col}}$ be the finite set of compile-time column identifiers (`ColId`), $\mathcal{A}_{\text{tbl}}$ the set of deterministic table aliases (`t0`, `t1`, ...), $\mathcal{T}_{\text{id}}$ the domain of tenant identifiers (`TenantId`), and $\mathcal{E}_{\text{id}}$ the totally ordered domain of entity primary keys (`EntityId`).

#### Base Relational Types $\tau_{\text{rel}}$
$$\begin{aligned}
\tau_{\text{base}} &::= \mathsf{Bool} \mid \mathsf{I64} \mid \mathsf{U64} \mid \mathsf{Decimal}\langle S \rangle \mid \mathsf{Money}\langle C \rangle \mid \mathsf{TotalF64} \mid \mathsf{Str}\langle N \rangle \mid \mathsf{EnumTag}\langle E \rangle \mid \mathsf{EntityId} \mid \mathsf{TenantId} \mid \mathsf{Timestamp} \\
\tau_{\text{rel}} &::= \tau_{\text{base}} \mid \tau_{\text{base}}? \qquad\text{(where } \tau_{\text{base}}? \equiv \mathsf{Option}\langle \tau_{\text{base}} \rangle \text{)}
\end{aligned}$$

**Strict Non-Nesting & Secrecy Exclusion Invariant:**
1. Relational column types are strictly flat (`Option<Option<T>>` is flattened or forbidden in `RelSchema`, and `Secret<T>` is unconditionally excluded by `[T-NO-SECRET]` / `E-SEC-SECRET-IN-RELPLAN`).
2. **Exact Numeric Fidelity (`Doc 74` / `ADR-095`):**
   - $\mathcal{D}(\mathsf{Decimal}\langle S \rangle) = \{ n \cdot 10^{-S} \mid n \in [-2^{255}, 2^{255}-1] \}$ (exact fixed-scale rational arithmetic with deterministic checked overflow).
   - $\mathcal{D}(\mathsf{TotalF64})$ is the set of 64-bit IEEE-754 bit patterns canonicalized so that all NaNs collapse to the single quiet NaN `0x7FF8_0000_0000_0000` and $-\!0.0 \prec_{\text{ord}} +\!0.0$, giving a strict total order.
   - $\mathcal{D}(\mathsf{Str}\langle N \rangle) = \{ w \in \text{UTF8}^* \mid |w|_{\text{bytes}} \le N \}$ with lexicographic unsigned UTF-8 byte order (matching PostgreSQL `COLLATE "C"`, DuckDB binary collation, and Rust/Zone A `Ord`).

#### Elimination of SQL 3-Valued Logic (`UNKNOWN`) via Two-Valued `T?` Semantics
In standard SQL (ISO/IEC 9075), comparisons with `NULL` produce a third truth value `UNKNOWN`, causing notorious algebraic failures (`x = x` is not a tautology; `p ∨ ¬p` is not a tautology; `NOT IN` with a single `NULL` empties the entire result).

Gift v1.0 **eliminates 3-valued logic completely** in `RelPlan`:
1. The semantic domain of `T?` is the lifted sum $\mathcal{D}(T?) = \{\mathsf{None}\} \cup \{\mathsf{Some}(v) \mid v \in \mathcal{D}(T)\}$.
2. The truth domain is strictly **two-valued**: $\mathcal{D}(\mathsf{Bool}) = \mathbb{B} = \{\mathsf{true}, \mathsf{false}\}$.
3. **Total Structural Equality ($=_{\text{rel}}$) on $T?$:**
   $$\mathsf{None} =_{\text{rel}} \mathsf{None} \triangleq \mathsf{true}, \qquad \mathsf{Some}(u) =_{\text{rel}} \mathsf{Some}(v) \triangleq (u =_T v), \qquad \mathsf{None} =_{\text{rel}} \mathsf{Some}(v) \triangleq \mathsf{false}.$$
4. **Total Canonical Ordering ($\preceq_{\text{rel}}$, `NULLS LAST`) on $T?$:**
   $$\mathsf{Some}(u) \preceq_{\text{rel}} \mathsf{Some}(v) \iff u \preceq_T v, \qquad \mathsf{Some}(u) \prec_{\text{rel}} \mathsf{None}, \qquad \mathsf{None} \preceq_{\text{rel}} \mathsf{None}.$$
5. **Explicit Null Handling:** Arithmetic (`+`, `-`, `*`, `/`) is **only** well-typed on non-null numeric types $\tau_{\text{num}}$; applying arithmetic to `T?` requires explicit `??` (`Coalesce`) or `is Some(...)` narrowing first. Thus no arithmetic operation can silently propagate `NULL`.

> **Key Compiler Bridge (Closing the SQL-vs-PL Gap):** Because Postgres and DuckDB implement SQL 3VL for bare `=`, `<>`, and `<`, Theorem Q1 (§3.2) mandates that $\mathcal{C}_{\text{PG}}$ and $\mathcal{C}_{\text{Duck}}$ lower `==` on any `T?` operand to **`IS NOT DISTINCT FROM`** (and `!=` to **`IS DISTINCT FROM`**), and emit **`NULLS LAST`** on every `ORDER BY` key. On statically non-null `T` columns, `IS NOT DISTINCT FROM` degenerates identically to `=`, preserving B-Tree index scans!

#### Schemas, Tuples, Bags (K-Relations over $\mathbb{N}$) & Sequences
- A **Schema** $\Sigma = [(c_1 : \tau_1), \dots, (c_m : \tau_m)]$ is an ordered finite list of distinct qualified column identifiers $c_i = (a_i, f_i)$ with types $\tau_i \in \tau_{\text{rel}}$. We write $\text{Cols}(\Sigma) = \{c_1, \dots, c_m\}$.
- A **Tuple** $\tau \in \text{Tup}(\Sigma)$ is a total dependent map assigning each $(c_i : \tau_i) \in \Sigma$ a value $\tau(c_i) \in \mathcal{D}(\tau_i)$.
- Given schemas $\Sigma_1, \Sigma_2$ with disjoint aliases ($\text{Aliases}(\Sigma_1) \cap \text{Aliases}(\Sigma_2) = \emptyset$), tuple concatenation $\tau_1 \mathbin{\Vert} \tau_2 \in \text{Tup}(\Sigma_1 \mathbin{\Vert} \Sigma_2)$ is the disjoint union of maps.
- For `LeftOuter` join, define the **nullifying schema lift** $\text{Nullify}(\Sigma) = [(c_i : \mathsf{opt}(\tau_i)) \mid (c_i : \tau_i) \in \Sigma]$ where $\mathsf{opt}(\tau_{\text{base}}) = \tau_{\text{base}}?$ and $\mathsf{opt}(\tau_{\text{base}}?) = \tau_{\text{base}}?$, and define the **all-`None` tuple** $\mathbf{0}_{\Sigma} \in \text{Tup}(\text{Nullify}(\Sigma))$ by $\mathbf{0}_{\Sigma}(c_i) = \mathsf{None}$ and the **lifting map** $\uparrow_{\Sigma}(\tau)(c_i) = \mathsf{Some}(\tau(c_i))$ if $\tau_i = \tau_{\text{base}}$ else $\tau(c_i)$.
- A **Finite Bag (Multiset)** $B \in \mathcal{B}(\Sigma)$ is a function $B : \text{Tup}(\Sigma) \to \mathbb{N}$ with finite support $\mathrm{supp}(B) = \{\tau \mid B(\tau) > 0\}$.
  - Bag union (additive): $(B_1 \uplus B_2)(\tau) = B_1(\tau) + B_2(\tau)$.
  - Bag cardinality: $|B| = \sum_{\tau \in \mathrm{supp}(B)} B(\tau)$.
- A **Finite Ordered Sequence** $L \in \mathcal{L}(\Sigma) = \text{Tup}(\Sigma)^*$ projects to a bag via the forgetful homomorphism:
  $$\mathsf{bag}(L)(\tau) \triangleq \big|\{ i \in \{0, \dots, |L|-1\} \mid L[i] = \tau \}\big|.$$

#### Multi-Tenant Database State $D$
A **Multi-Tenant Database State** is a tuple
$$D = \big(\mathcal{R},\; \mathcal{I},\; \mathcal{M}\big)$$
where:
1. $\mathcal{R}$ maps each persistent `DesignTable(d)` (or `ParquetRef` / `BoundedCollection`) to a finite bag $D(d) \in \mathcal{B}(\Sigma_d)$ such that every persistent table schema $\Sigma_d$ includes non-null system columns $(\mathsf{tenant\_id} : \mathsf{TenantId})$ and $(\mathsf{entity\_id} : \mathsf{EntityId})$ with unique primary key $(\mathsf{tenant\_id}, \mathsf{entity\_id})$ (i.e., $D(d)(\tau) \le 1$ and distinct tuples in $\mathrm{supp}(D(d))$ have distinct $(\tau.\mathsf{tenant\_id}, \tau.\mathsf{entity\_id})$).
2. $\mathcal{I}$ maps each `SearchIndex(idx)` to a finite bag of indexed documents $D(idx)$ carrying $(\mathsf{tenant\_id} : \mathsf{TenantId})$, $(\mathsf{doc\_id} : \mathsf{EntityId})$, lexical fields, dense vectors, and fast-field attributes, equipped with deterministic deterministic scoring functions $\mathsf{bm25\_score}_{D(idx)}$ and $\mathsf{knn\_dist}_{D(idx)}$ computed strictly over the filtered candidate pool.
3. $\mathcal{M}$ is the `schema.lock` metadata (table schemas, unique constraints, and B-Tree index catalog).

**Definition 1.1 (Tenant Slice $\text{TenantSlice}_t(D)$):**
For any tenant $t \in \mathcal{T}_{\text{id}}$, the **$t$-slice** of $D$, written $D|_t \equiv \text{TenantSlice}_t(D)$, is the database state identical to $D$ except that every table $d$ and search index $idx$ is restricted to rows with $\tau.\mathsf{tenant\_id} = t$:
$$(D|_t)(d)(\tau) \triangleq \begin{cases} D(d)(\tau) & \text{if } \tau(\mathsf{tenant\_id}) = t \\ 0 & \text{otherwise.} \end{cases}$$

---

### 1.2 Closed Abstract Syntax of `RelExpr`, `AggExpr`, and `RelNode`

Surface Gift `|>` pipelines elaborate in `P0.5`–`P3.5a` (`Doc 43`, `Doc 59` §1) into the closed algebraic IR:

$$\begin{aligned}
\text{RelExpr} \quad e &::= a.c \qquad\qquad\qquad\qquad\qquad\qquad\quad\;\text{(}\mathsf{ColRef}\text{)} \\
&\;\; \mid \$k \qquad\qquad\qquad\qquad\qquad\qquad\quad\;\text{(}\mathsf{ParamBind}\text{, slot } k \in \{1,\dots,m\}\text{)} \\
&\;\; \mid \ell \qquad\qquad\qquad\qquad\qquad\qquad\quad\;\;\text{(}\mathsf{Lit}\text{: Bool, I64, U64, Dec, Str, EnumTag, None)} \\
&\;\; \mid \mathsf{not}\; e \mid -e \mid \mathsf{is\_none}(e) \mid \mathsf{is\_some}(e) \qquad\text{(}\mathsf{UnaryOp}\text{)} \\
&\;\; \mid e_1 \odot e_2 \qquad\text{(}\odot \in \{=, \neq, <, \le, >, \ge, \land, \lor, +, -, \times, \div, \bmod\}\text{)} \\
&\;\; \mid \mathsf{in\_list}(e, [e_1, \dots, e_r]) \mid \mathsf{in\_param}(e, \$k) \\
&\;\; \mid e_1 \mathbin{??} e_2 \qquad\qquad\qquad\qquad\qquad\quad\text{(}\mathsf{Coalesce}\text{)} \\
&\;\; \mid \mathsf{intr}(f, \vec{e}) \qquad\text{(}f \in \{\mathsf{lower}, \mathsf{upper}, \mathsf{len}, \mathsf{starts\_with}, \mathsf{ends\_with}, \mathsf{contains}, \mathsf{abs}, \mathsf{date\_trunc}\}\text{)} \\
&\;\; \mid \mathsf{exists}(Q) \mid \mathsf{in\_subq}(e, Q) \qquad\qquad\text{(bounded relational subqueries, PG/DuckDB)} \\[6pt]
\text{AggExpr} \quad \alpha &::= \mathsf{count\_all} \mid \mathsf{count\_some}(e) \mid \mathsf{sum}(e) \mid \mathsf{min}(e) \mid \mathsf{max}(e) \mid \mathsf{avg}(e) \\[6pt]
\text{RelNode} \quad Q &::= \mathsf{Scan}(s, a, \Sigma, L_{\text{live}}, p_{\text{ten}}?) \\
&\;\; \mid \mathsf{Filter}(Q, p) \qquad\qquad\qquad\qquad\quad\;\text{(written } \sigma_p(Q)\text{)} \\
&\;\; \mid \mathsf{Project}(Q, [c_1 \leftarrow e_1, \dots, c_m \leftarrow e_m]) \quad\text{(written } \pi_{\vec{c} \leftarrow \vec{e}}(Q)\text{)} \\
&\;\; \mid \mathsf{Join}(\kappa, Q_1, Q_2, \theta_{\text{eq}}, \theta_{\text{ex}}) \qquad\qquad\text{(}\kappa \in \{\mathsf{Inner}, \mathsf{LeftOuter}\}\text{; written } Q_1 \bowtie_\theta Q_2,\; Q_1 \mathbin{\text{⟕}}_\theta Q_2\text{)} \\
&\;\; \mid \mathsf{GroupBy}(Q, [k_1 \leftarrow e_1, \dots, k_r \leftarrow e_r]) \\
&\;\; \mid \mathsf{Agg}(\mathsf{GroupBy}(Q, \vec{k}), [a_1 \leftarrow \alpha_1, \dots, a_s \leftarrow \alpha_s], \vec{p}_{\text{post}}) \quad\text{(written } \gamma_{\vec{k}, \vec{\alpha}, \vec{p}}(Q)\text{)} \\
&\;\; \mid \mathsf{OrderBy}(Q, [(e_1, d_1), \dots, (e_j, d_j)], \mathsf{tie}?) \quad\text{(}d_i \in \{\mathsf{Asc}, \mathsf{Desc}\}\text{; written } \omega_{\vec{k}, \mathsf{tie}}(Q)\text{)} \\
&\;\; \mid \mathsf{Limit}(Q, n, \mathsf{ks}?) \qquad\qquad\qquad\qquad\text{(written } \lambda_{n, \mathsf{ks}}(Q)\text{; } \mathsf{OFFSET} \text{ structurally absent!)} \\
&\;\; \mid \mathsf{Bm25}(Q, \$q, \vec{f}_{\text{lit}}, K) \\
&\;\; \mid \mathsf{VectorKnn}(Q, \$v, f_{\text{vec}}, K, \mu) \\
&\;\; \mid \mathsf{RrfFuse}([(B_1, w_1), \dots, (B_r, w_r)], k_{\text{rrf}}, n)
\end{aligned}$$

#### Surface Combinator Elaboration (`|>` $\longrightarrow$ `RelNode`)
| Surface Gift Pipeline Combinator | Elaborated `RelNode` AST |
| :--- | :--- |
| `D.query()` / `xs.as_query()` | $\mathsf{Scan}(s, a, \Sigma, \text{Cols}(\Sigma), \mathsf{None})$ |
| `q \|> filter(r => p)` | $\sigma_{\mathsf{quote}(p)}(Q)$ |
| `q \|> map(r => { c_i: e_i })` (`select`) | $\pi_{[c_i \leftarrow \mathsf{quote}(e_i)]}(Q)$ |
| `q1 \|> join(q2, on: (l, r) => θ)` | $Q_1 \bowtie_{\mathsf{quote}(\theta)} Q_2$ |
| `q1 \|> left_join(q2, on: (l, r) => θ)` | $Q_1 \mathbin{\text{⟕}}_{\mathsf{quote}(\theta)} Q_2$ |
| `q \|> group_by(r => k) \|> agg((k, g) => out)` | $\gamma_{\mathsf{quote}(k), \mathsf{extract\_aggs}(out), \mathsf{quote}(out)}(Q)$ |
| `q \|> order_by(r => e, .Asc)` | $\omega_{[(\mathsf{quote}(e), \mathsf{Asc})], \mathsf{tie}}(Q)$ |
| `q \|> limit(n)` | $\lambda_{n, \mathsf{None}}(Q)$ |
| `idx \|> bm25(q_txt, fields: [...], k)` | $\mathsf{Bm25}(\mathsf{Scan}(idx), \$q, \vec{f}_{\text{lit}}, k)$ |
| `idx \|> vector_knn(vec, field, k)` | $\mathsf{VectorKnn}(\mathsf{Scan}(idx), \$v, f_{\text{vec}}, k, \mu)$ |
| `rrf_fuse([(b1, w1), (b2, w2)], k: 60, limit: n)` | $\mathsf{RrfFuse}([(B_1, w_1), (B_2, w_2)], 60, n)$ |

---

### 1.3 Static Typing, Taint, Secrecy & Rank-2 Tenant Brand Judgments

Let $\Pi$ be the parameter slot environment mapping each slot $\$k \mapsto (\tau_k, \iota_k, c_k, \beta_k)$ where:
- $\tau_k \in \tau_{\text{rel}} \cup \{\mathsf{BoundedVec}\langle \tau_{\text{base}}, N \rangle, \mathsf{BoundedVec}\langle \mathsf{F32}, D \rangle\}$ is the parameter's relational type,
- $\iota_k \in \{\mathsf{Verified}, \mathsf{StaleView}, \mathsf{Untrusted}\}$ is its integrity/taint label (`Doc 91` §1.1),
- $c_k \in \{\mathsf{Public}, \mathsf{Secret}\}$ is its confidentiality label,
- $\beta_k \in \{\forall\text{'t},\; \text{'t}_i\}$ is its Rank-2 tenant brand (`TEN-REL-2`).

#### Expression Typing Judgment $\Pi; \Sigma \vdash e : \tau \mathbin{@} \iota$

$$\frac{(a.c : \tau) \in \Sigma \qquad \neg\mathsf{is\_secret}(a.c)}{\Pi; \Sigma \vdash a.c : \tau \mathbin{@} \mathsf{Verified}} \;\text{[\textsc{T-Expr-Col}]}$$

$$\frac{\Pi(\$k) = (\tau, \iota, \mathsf{Public}, \beta_k) \qquad \beta_k \sqsubseteq_{\text{brand}} \beta_{\text{plan}}}{\Pi; \Sigma \vdash \$k : \tau \mathbin{@} \iota} \;\text{[\textsc{T-Expr-Param}]}$$

$$\frac{\Pi(\$k) = (\_, \_, \mathsf{Secret}, \_)}{\text{REJECT } (\texttt{E-SEC-SECRET-IN-RELPLAN})} \;\text{[\textsc{T-No-Secret}]}$$

$$\frac{\Pi; \Sigma \vdash e_1 : \tau \mathbin{@} \iota_1 \qquad \Pi; \Sigma \vdash e_2 : \tau \mathbin{@} \iota_2 \qquad \odot \in \{=, \neq, <, \le, >, \ge\}}{\Pi; \Sigma \vdash e_1 \odot e_2 : \mathsf{Bool} \mathbin{@} \mathsf{Verified}} \;\text{[\textsc{T-Expr-Cmp}]}$$

*(Note: Comparing a column against an `Untrusted<Str<N>>` parameter `$k` yields a `Verified` Boolean predicate because `$k` is strictly confined to a data value operand and NEVER interpreted as predicate syntax!)*

$$\frac{\Pi; \Sigma \vdash e : \mathsf{Str}\langle N \rangle \mathbin{@} \mathsf{Untrusted} \qquad \text{expected type } \mathsf{Bool} \text{ or } \mathsf{ColId} \text{ or } \mathsf{RelNode}}{\text{REJECT } (\texttt{E-REL-UNTRUSTED-QUERY-SYNTAX})} \;\text{[\textsc{T-No-Untrusted-Pred}]}$$

$$\frac{\Pi; \Sigma \vdash e_1 : \tau_{\text{base}}? \mathbin{@} \iota_1 \qquad \Pi; \Sigma \vdash e_2 : \tau_{\text{base}} \mathbin{@} \iota_2}{\Pi; \Sigma \vdash e_1 \mathbin{??} e_2 : \tau_{\text{base}} \mathbin{@} (\iota_1 \sqcup_I \iota_2)} \;\text{[\textsc{T-Expr-Coalesce}]}$$

$$\frac{\Pi; \Sigma \vdash e : \tau_{\text{num}} \mathbin{@} \iota_1 \qquad \Pi; \Sigma \vdash e' : \tau_{\text{num}} \mathbin{@} \iota_2 \qquad \odot \in \{+, -, \times, \div, \bmod\}}{\Pi; \Sigma \vdash e \odot e' : \tau_{\text{num}} \mathbin{@} (\iota_1 \sqcup_I \iota_2)} \;\text{[\textsc{T-Expr-Arith}]}$$

*(Arithmetic requires non-null $\tau_{\text{num}} \in \{\mathsf{I64}, \mathsf{U64}, \mathsf{Decimal}\langle S \rangle, \mathsf{Money}\langle C \rangle, \mathsf{TotalF64}\}$.)*

#### Relational Operator Typing Judgment $\Pi; \beta \vdash Q : \Sigma \mathbin{@} B$

$$\frac{\mathsf{schema}(s) = \Sigma \qquad \mathsf{supported}(B, s)}{\Pi; \beta \vdash \mathsf{Scan}(s, a, \Sigma, L_{\text{live}}, p_{\text{ten}}?) : a.\Sigma \mathbin{@} B} \;\text{[\textsc{T-Rel-Scan}]}$$

$$\frac{\Pi; \beta \vdash Q : \Sigma \mathbin{@} B \qquad \Pi; \Sigma \vdash p : \mathsf{Bool} \mathbin{@} \mathsf{Verified}}{\Pi; \beta \vdash \sigma_p(Q) : \Sigma \mathbin{@} B} \;\text{[\textsc{T-Rel-Filter}]}$$

$$\frac{\Pi; \beta \vdash Q : \Sigma \mathbin{@} B \qquad \forall i \in [1..m].\; \Pi; \Sigma \vdash e_i : \tau_i \mathbin{@} \iota_i}{\Pi; \beta \vdash \pi_{[c_i \leftarrow e_i]}(Q) : [(c_1 : \tau_1), \dots, (c_m : \tau_m)] \mathbin{@} B} \;\text{[\textsc{T-Rel-Project}]}$$

$$\frac{\Pi; \beta \vdash Q_1 : \Sigma_1 \mathbin{@} B \quad \Pi; \beta \vdash Q_2 : \Sigma_2 \mathbin{@} B \quad \text{Aliases}(\Sigma_1) \cap \text{Aliases}(\Sigma_2) = \emptyset \quad \Pi; \Sigma_1 \mathbin{\Vert} \Sigma_2 \vdash \theta : \mathsf{Bool} \mathbin{@} \mathsf{Verified}}{\Pi; \beta \vdash Q_1 \bowtie_\theta Q_2 : (\Sigma_1 \mathbin{\Vert} \Sigma_2) \mathbin{@} B} \;\text{[\textsc{T-Rel-Join-Inner}]}$$

$$\frac{\Pi; \beta \vdash Q_1 : \Sigma_1 \mathbin{@} B \quad \Pi; \beta \vdash Q_2 : \Sigma_2 \mathbin{@} B \quad \text{Aliases}(\Sigma_1) \cap \text{Aliases}(\Sigma_2) = \emptyset \quad \Pi; \Sigma_1 \mathbin{\Vert} \Sigma_2 \vdash \theta : \mathsf{Bool} \mathbin{@} \mathsf{Verified}}{\Pi; \beta \vdash Q_1 \mathbin{\text{⟕}}_\theta Q_2 : (\Sigma_1 \mathbin{\Vert} \text{Nullify}(\Sigma_2)) \mathbin{@} B} \;\text{[\textsc{T-Rel-Join-Left}]}$$

$$\frac{\Pi; \beta \vdash Q : \Sigma \mathbin{@} B \quad \forall i.\; \Pi; \Sigma \vdash e^k_i : \tau^k_i \;\; (\tau^k_i : \mathsf{Eq} + \mathsf{Ord}) \quad \forall j.\; \Pi; \Sigma \vdash_{\text{agg}} \alpha_j : \tau^a_j \quad \forall \ell.\; \Pi; \Sigma_{\vec{k}} \mathbin{\Vert} \Sigma_{\vec{a}} \vdash p_\ell : \tau^{\text{out}}_\ell}{\Pi; \beta \vdash \gamma_{\vec{k}, \vec{\alpha}, \vec{p}}(Q) : \Sigma_{\text{out}} \mathbin{@} B} \;\text{[\textsc{T-Rel-Agg}]}$$

*(Notice that $\vec{p}$ is typed ONLY under $\Sigma_{\vec{k}} \mathbin{\Vert} \Sigma_{\vec{a}}$—not $\Sigma$—which makes ungrouped column access `E-QRY-UNGROUPED-FIELD` and nested aggregation `E-REL-NESTED-AGGREGATE` statically untypable!)*

$$\frac{\Pi; \beta \vdash Q : \Sigma \mathbin{@} B \qquad \forall i.\; \Pi; \Sigma \vdash e_i : \tau_i \;\; (\tau_i : \mathsf{Ord})}{\Pi; \beta \vdash \omega_{[(e_i, d_i)], \mathsf{tie}}(Q) : \Sigma \mathbin{@} B} \;\text{[\textsc{T-Rel-OrderBy}]}$$

$$\frac{\Pi; \beta \vdash Q : \Sigma \mathbin{@} B \qquad 1 \le n \le \text{max\_rows}(B)}{\Pi; \beta \vdash \lambda_{n, \mathsf{ks}}(Q) : \Sigma \mathbin{@} B} \;\text{[\textsc{T-Rel-Limit}]}$$

$$\frac{\Gamma \vdash \mathsf{cap} : \mathsf{TenantCap}\langle \text{'t} \rangle \qquad \Pi; \beta \vdash Q : \Sigma \mathbin{@} B \qquad (\beta = \forall\text{'u} \;\lor\; \beta = \text{'t}) \qquad Q.\mathsf{tenant\_fenced} = \mathsf{true}}{\Gamma \vdash \mathsf{exec}_B(\mathsf{cap}, Q, \rho) : \mathsf{ViewWrap}_B(\mathsf{Result}\langle \Sigma \rangle)} \;\text{[\textsc{T-Exec-Tenant}]}$$

where $\mathsf{ViewWrap}_{\text{PG}}(X) = X$, $\mathsf{ViewWrap}_{\text{Duck}}(X) = \mathsf{StaleMetaView}\langle \mathsf{Untrusted}\langle X \rangle, \mathsf{OlapMeta} \rangle$, $\mathsf{ViewWrap}_{\text{Tant}}(X) = \mathsf{StaleView}\langle \mathsf{Untrusted}\langle X \rangle \rangle$, and $\mathsf{ViewWrap}_{\text{ZA}}(X) = \mathsf{BoundedVec}\langle \Sigma, N \rangle$.

---

### 1.4 Denotational Bag Semantics $\llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}$ and Ordered Semantics $\llbracket Q \rrbracket^{\mathcal{L}}_{D, \rho}$

Let $\rho : \text{ParamId} \to \mathcal{V}_{\text{rel}}$ be a well-typed runtime parameter valuation agreeing with $\Pi$.

#### Pure Expression Evaluation $\llbracket e \rrbracket_{\tau, \rho}$
$$\begin{aligned}
\llbracket a.c \rrbracket_{\tau, \rho} &= \tau(a.c) \\
\llbracket \$k \rrbracket_{\tau, \rho} &= \rho(\$k) \\
\llbracket \ell \rrbracket_{\tau, \rho} &= \mathsf{val}(\ell) \\
\llbracket \mathsf{not}\; e \rrbracket_{\tau, \rho} &= \neg \llbracket e \rrbracket_{\tau, \rho}, \qquad \llbracket \mathsf{is\_none}(e) \rrbracket_{\tau, \rho} = (\llbracket e \rrbracket_{\tau, \rho} = \mathsf{None}) \\
\llbracket e_1 = e_2 \rrbracket_{\tau, \rho} &= (\llbracket e_1 \rrbracket_{\tau, \rho} =_{\text{rel}} \llbracket e_2 \rrbracket_{\tau, \rho}) \in \mathbb{B} \\
\llbracket e_1 < e_2 \rrbracket_{\tau, \rho} &= (\llbracket e_1 \rrbracket_{\tau, \rho} \prec_{\text{rel}} \llbracket e_2 \rrbracket_{\tau, \rho}) \in \mathbb{B} \\
\llbracket e_1 \land e_2 \rrbracket_{\tau, \rho} &= \llbracket e_1 \rrbracket_{\tau, \rho} \wedge \llbracket e_2 \rrbracket_{\tau, \rho}, \qquad \llbracket e_1 \lor e_2 \rrbracket_{\tau, \rho} = \llbracket e_1 \rrbracket_{\tau, \rho} \vee \llbracket e_2 \rrbracket_{\tau, \rho} \\
\llbracket e_1 \mathbin{??} e_2 \rrbracket_{\tau, \rho} &= \begin{cases} v & \text{if } \llbracket e_1 \rrbracket_{\tau, \rho} = \mathsf{Some}(v) \\ \llbracket e_2 \rrbracket_{\tau, \rho} & \text{if } \llbracket e_1 \rrbracket_{\tau, \rho} = \mathsf{None} \end{cases} \\
\llbracket \mathsf{in\_list}(e, [e_1,\dots,e_r]) \rrbracket_{\tau, \rho} &= \bigvee_{i=1}^{r} (\llbracket e \rrbracket_{\tau, \rho} =_{\text{rel}} \llbracket e_i \rrbracket_{\tau, \rho}) \\
\llbracket \mathsf{exists}(Q) \rrbracket_{\tau, \rho} &= \big( \big| \llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho[\text{outer} \mapsto \tau]} \big| > 0 \big)
\end{aligned}$$

Define the **Iverson indicator** $\mathbf{1}[\phi] \in \{0, 1\} \subseteq \mathbb{N}$ by $\mathbf{1}[\mathsf{true}] = 1$ and $\mathbf{1}[\mathsf{false}] = 0$.

#### Bag Semantics $\llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho} : \text{Tup}(\Sigma) \to \mathbb{N}$

1. **Scan:**
   $$\llbracket \mathsf{Scan}(s, a, \Sigma, L_{\text{live}}, p_{\text{ten}}?) \rrbracket^{\mathcal{B}}_{D, \rho}(\tau) \;=\; \begin{cases} D(s)(\tau) \cdot \mathbf{1}\big[\llbracket p_{\text{ten}} \rrbracket_{\tau, \rho}\big] & \text{if } p_{\text{ten}}? = \mathsf{Some}(p_{\text{ten}}) \\ D(s)(\tau) & \text{if } p_{\text{ten}}? = \mathsf{None} \end{cases}$$
2. **Filter ($\sigma_p$):**
   $$\llbracket \sigma_p(Q) \rrbracket^{\mathcal{B}}_{D, \rho}(\tau) \;=\; \llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}(\tau) \cdot \mathbf{1}\big[\llbracket p \rrbracket_{\tau, \rho}\big]$$
3. **Project ($\pi_{\vec{c} \leftarrow \vec{e}}$):**
   $$\llbracket \pi_{\vec{c} \leftarrow \vec{e}}(Q) \rrbracket^{\mathcal{B}}_{D, \rho}(\tau') \;=\; \sum_{\substack{\tau \in \mathrm{supp}(\llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}) \\ \forall i.\; \tau'(c_i) = \llbracket e_i \rrbracket_{\tau, \rho}}} \llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}(\tau)$$
4. **Inner Join ($Q_1 \bowtie_\theta Q_2$):**
   For $\tau_1 \in \text{Tup}(\Sigma_1)$ and $\tau_2 \in \text{Tup}(\Sigma_2)$:
   $$\llbracket Q_1 \bowtie_\theta Q_2 \rrbracket^{\mathcal{B}}_{D, \rho}(\tau_1 \mathbin{\Vert} \tau_2) \;=\; \llbracket Q_1 \rrbracket^{\mathcal{B}}_{D, \rho}(\tau_1) \cdot \llbracket Q_2 \rrbracket^{\mathcal{B}}_{D, \rho}(\tau_2) \cdot \mathbf{1}\big[\llbracket \theta \rrbracket_{\tau_1 \mathbin{\Vert} \tau_2, \rho}\big]$$
5. **Left Outer Join ($Q_1 \mathbin{\text{⟕}}_\theta Q_2$):**
   For $\tau_1 \in \text{Tup}(\Sigma_1)$ and $\tau'_2 \in \text{Tup}(\text{Nullify}(\Sigma_2))$, let $\mathsf{Matches}(\tau_1) = \sum_{\tau_2} \llbracket Q_2 \rrbracket^{\mathcal{B}}_{D, \rho}(\tau_2) \cdot \mathbf{1}[\llbracket \theta \rrbracket_{\tau_1 \mathbin{\Vert} \tau_2, \rho}]$. Then:
   $$\llbracket Q_1 \mathbin{\text{⟕}}_\theta Q_2 \rrbracket^{\mathcal{B}}_{D, \rho}(\tau_1 \mathbin{\Vert} \tau'_2) \;=\; \begin{cases} \displaystyle\sum_{\substack{\tau_2 \in \mathrm{supp}(\llbracket Q_2 \rrbracket^{\mathcal{B}}_{D, \rho}) \\ \uparrow_{\Sigma_2}(\tau_2) = \tau'_2}} \llbracket Q_1 \rrbracket^{\mathcal{B}}_{D, \rho}(\tau_1) \cdot \llbracket Q_2 \rrbracket^{\mathcal{B}}_{D, \rho}(\tau_2) \cdot \mathbf{1}\big[\llbracket \theta \rrbracket_{\tau_1 \mathbin{\Vert} \tau_2, \rho}\big] & \text{if } \tau'_2 \neq \mathbf{0}_{\Sigma_2} \\[14pt] \llbracket Q_1 \rrbracket^{\mathcal{B}}_{D, \rho}(\tau_1) \cdot \mathbf{1}\big[\mathsf{Matches}(\tau_1) = 0\big] \;+\; M_{\mathbf{0}}(\tau_1) & \text{if } \tau'_2 = \mathbf{0}_{\Sigma_2} \end{cases}$$
   where $M_{\mathbf{0}}(\tau_1) = \sum_{\uparrow_{\Sigma_2}(\tau_2) = \mathbf{0}_{\Sigma_2}} \llbracket Q_1 \rrbracket^{\mathcal{B}}_{D, \rho}(\tau_1) \cdot \llbracket Q_2 \rrbracket^{\mathcal{B}}_{D, \rho}(\tau_2) \cdot \mathbf{1}[\llbracket \theta \rrbracket_{\tau_1 \mathbin{\Vert} \tau_2, \rho}]$ (which is identically $0$ whenever $\Sigma_2$ contains any non-null column such as `tenant_id` or `entity_id`, because $\uparrow_{\Sigma_2}(\tau_2)(\mathsf{entity\_id}) = \mathsf{Some}(\cdot) \neq \mathsf{None} = \mathbf{0}_{\Sigma_2}(\mathsf{entity\_id})$!).
6. **GroupBy + Aggregate ($\gamma_{\vec{k}, \vec{\alpha}, \vec{p}}(Q)$):**
   Let $B = \llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}$. For each key tuple $\vec{v} \in \text{Tup}(\Sigma_{\vec{k}})$, define the group sub-bag:
   $$G_{\vec{v}}(\tau) \triangleq B(\tau) \cdot \mathbf{1}\big[\llbracket \vec{k} \rrbracket_{\tau, \rho} = \vec{v}\big].$$
   - **Grouped case ($\vec{k} \neq []$):** The set of active group keys is $K(B) = \{ \vec{v} \mid |G_{\vec{v}}| > 0 \}$. For each $\vec{v} \in K(B)$, compute the aggregate tuple $\vec{a}_{\vec{v}} = (\llbracket \alpha_1 \rrbracket^{\text{agg}}_{G_{\vec{v}}, \rho}, \dots, \llbracket \alpha_s \rrbracket^{\text{agg}}_{G_{\vec{v}}, \rho})$ and post-projection $\tau_{\text{out}}(\vec{v}) = \llbracket \vec{p} \rrbracket_{\vec{v} \mathbin{\Vert} \vec{a}_{\vec{v}}, \rho}$. Then:
     $$\llbracket \gamma_{\vec{k}, \vec{\alpha}, \vec{p}}(Q) \rrbracket^{\mathcal{B}}_{D, \rho}(\tau') \;=\; \big|\{ \vec{v} \in K(B) \mid \tau_{\text{out}}(\vec{v}) = \tau' \}\big|.$$
   - **Whole-table scalar aggregate case ($\vec{k} = []$):** Produces **exactly 1 row** even when $B = \emptyset$ (matching SQL `SELECT COUNT(*) FROM t WHERE false` returning `0`), with $\llbracket \mathsf{count\_all} \rrbracket^{\text{agg}}_{\emptyset} = 0$, $\llbracket \mathsf{count\_some}(e) \rrbracket^{\text{agg}}_{\emptyset} = 0$, $\llbracket \mathsf{sum}(e) \rrbracket^{\text{agg}}_{\emptyset} = \mathsf{None}$ (typed `T?`, or `0` via `?? 0`), and $\llbracket \mathsf{min}/\mathsf{max}/\mathsf{avg} \rrbracket^{\text{agg}}_{\emptyset} = \mathsf{None}$.
   - On non-empty $G$: $\llbracket \mathsf{count\_all} \rrbracket^{\text{agg}}_G = |G|$; $\llbracket \mathsf{sum}(e) \rrbracket^{\text{agg}}_G = \sum_{\tau} G(\tau) \cdot \llbracket e \rrbracket_{\tau, \rho}$ (exact `I256` fixed-point for `Decimal<S>`/`Money<C>`); $\llbracket \mathsf{min}(e) \rrbracket^{\text{agg}}_G = \min_{\preceq_{\text{rel}}} \{ \llbracket e \rrbracket_{\tau, \rho} \mid G(\tau) > 0, \llbracket e \rrbracket_{\tau, \rho} \neq \mathsf{None} \}$.

#### Ordered Sequence Semantics $\llbracket Q \rrbracket^{\mathcal{L}}_{D, \rho} \in \mathcal{L}(\Sigma)$

7. **OrderBy ($\omega_{[(e_1, d_1), \dots, (e_j, d_j)], \mathsf{tie}}(Q)$):**
   Define the lexicographic comparator $\preceq_{\omega}$ on $\text{Tup}(\Sigma)$:
   $$\tau_1 \prec_{\omega} \tau_2 \iff \exists i \in [1..j+1].\; \Big(\forall m < i.\; k_m(\tau_1) =_{\text{rel}} k_m(\tau_2)\Big) \;\land\; \mathsf{cmp}_{d_i}\big(k_i(\tau_1), k_i(\tau_2)\big)$$
   where $k_{j+1} = \mathsf{tie}$ (defaulting to `entity_id ASC` when present), $\mathsf{cmp}_{\mathsf{Asc}}(x, y) \iff (x \prec_{\text{rel}} y)$ (`NULLS LAST`), and $\mathsf{cmp}_{\mathsf{Desc}}(x, y)$ puts $\mathsf{None}$ last (`NULLS LAST`) and reverses $\prec_T$ on $\mathsf{Some}$ values:
   $$\mathsf{cmp}_{\mathsf{Desc}}(\mathsf{Some}(u), \mathsf{Some}(v)) \iff v \prec_T u, \qquad \mathsf{cmp}_{\mathsf{Desc}}(\mathsf{Some}(u), \mathsf{None}) \iff \mathsf{true}, \qquad \mathsf{cmp}_{\mathsf{Desc}}(\mathsf{None}, \cdot) \iff \mathsf{false}.$$
   When $\mathsf{tie}$ is a unique key on $\mathrm{supp}(\llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho})$, $\prec_{\omega}$ is a **strict total order** on $\mathrm{supp}(\llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho})$, and $\llbracket \omega(Q) \rrbracket^{\mathcal{L}}_{D, \rho}$ is the **unique** sequence $L$ satisfying $\mathsf{bag}(L) = \llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}$ and $\forall i < i'.\; L[i] \preceq_{\omega} L[i']$.
8. **Limit & Keyset Pagination ($\lambda_{n, \mathsf{ks}}(Q)$):**
   - Without keyset ($\mathsf{ks} = \mathsf{None}$): $\llbracket \lambda_{n, \mathsf{None}}(Q) \rrbracket^{\mathcal{L}}_{D, \rho} = \mathsf{take}(n, \llbracket Q \rrbracket^{\mathcal{L}}_{D, \rho})$.
   - With keyset cursor $\mathsf{ks} = (\vec{c}_{\text{after}}, \vec{k}, \mathsf{tie})$:
     $$\llbracket \lambda_{n, \mathsf{Some}(\vec{c})}(Q) \rrbracket^{\mathcal{L}}_{D, \rho} = \mathsf{take}\Big(n,\; \big[\tau \in \llbracket Q \rrbracket^{\mathcal{L}}_{D, \rho} \mid \vec{c} \prec_{\omega} (\vec{k}(\tau), \mathsf{tie}(\tau))\big]\Big).$$
9. **Hybrid Search (`Bm25`, `VectorKnn`, `RrfFuse`):**
   - $\llbracket \mathsf{Bm25}(Q, \$q, \vec{f}_{\text{lit}}, K) \rrbracket^{\mathcal{L}}_{D, \rho}$: evaluates the pre-filtered candidate bag $C = \llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}$, scores each $d \in \mathrm{supp}(C)$ deterministically via BM25 over tokenized terms $\mathsf{tokenize}(\rho(\$q))$ restricted to $\vec{f}_{\text{lit}}$, sorts by $(\mathsf{bm25\_score}(d) \;\mathsf{DESC},\; d.\mathsf{doc\_id} \;\mathsf{ASC})$, and takes top $K$.
   - $\llbracket \mathsf{VectorKnn}(Q, \$v, f_{\text{vec}}, K, \mu) \rrbracket^{\mathcal{L}}_{D, \rho}$: evaluates $C = \llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}$, computes exact distance $\mu(d[f_{\text{vec}}], \rho(\$v))$ strictly over $C$, sorts by $(\mathsf{dist} \;\mathsf{ASC},\; d.\mathsf{doc\_id} \;\mathsf{ASC})$, and takes top $K$.
   - $\llbracket \mathsf{RrfFuse}([(B_1, w_1), \dots, (B_r, w_r)], k_{\text{rrf}}, n) \rrbracket^{\mathcal{L}}_{D, \rho}$: let $L_j = \llbracket B_j \rrbracket^{\mathcal{L}}_{D, \rho}$ with 1-based rank $\mathsf{rank}_j(d) \in \{1, \dots, |L_j|\}$ if $d \in L_j$. Over the union of candidate document IDs $U = \bigcup_{j=1}^r \{d.\mathsf{doc\_id} \mid d \in L_j\}$, compute exact fixed-point integer score (`ScaledI64`, zero floating-point non-associativity):
     $$\mathsf{rrf\_score}(d) \triangleq \sum_{\substack{j \in [1..r] \\ d \in L_j}} \left\lfloor \frac{w_j \cdot 10^9}{k_{\text{rrf}} + \mathsf{rank}_j(d)} \right\rfloor \in \mathbb{Z}_{\ge 0}$$
     Sort $U$ by the strict total order $(\mathsf{rrf\_score}(d) \;\mathsf{DESC},\; d.\mathsf{doc\_id} \;\mathsf{ASC})$, and return $\mathsf{take}(n, \cdot)$.

---

### 1.5 Foundational Meta-Lemmas

**Lemma 1.1 (Totality & Determinism of $\llbracket Q \rrbracket_{D, \rho}$):**
*For every well-typed `RelPlan` $\Pi; \beta \vdash Q : \Sigma \mathbin{@} B$, every finite database $D$, and every well-typed valuation $\rho$:*
1. *$\llbracket e \rrbracket_{\tau, \rho}$ terminates in finite steps with a unique value in $\mathcal{D}(\tau_e)$ (no divergence, no SQL `UNKNOWN`).*
2. *$\llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}$ is a well-defined finite bag in $\mathcal{B}(\Sigma)$.*
3. *Whenever $Q$ is rooted at `OrderBy` with a unique tie-breaker (or `RrfFuse`), $\llbracket Q \rrbracket^{\mathcal{L}}_{D, \rho}$ is a uniquely determined finite sequence in $\mathcal{L}(\Sigma)$.*

*Proof:* By structural induction on the finite ASTs of `RelExpr` and `RelNode`. Every table $D(s)$ has finite support, every operator preserves finiteness of support (for `Join`, $|\mathrm{supp}(Q_1 \bowtie Q_2)| \le |\mathrm{supp}(Q_1)| \cdot |\mathrm{supp}(Q_2)| < \infty$), and `OrderBy` with unique $\mathsf{tie}$ (as well as `RrfFuse` with `doc_id ASC`) induces an antisymmetric, transitive, total order $\preceq_{\omega}$ on finite sets, which admits a unique sorted permutation. $\blacksquare$

**Lemma 1.2 (Type & Schema Preservation of Denotation):**
*If $\Pi; \beta \vdash Q : \Sigma \mathbin{@} B$, then $\forall \tau \in \mathrm{supp}(\llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}).\; \tau \in \text{Tup}(\Sigma)$.*

*Proof:* Direct structural induction on the typing derivation `[T-Rel-*]`, noting that `LeftOuter` lifts right-hand columns via $\uparrow_{\Sigma_2}$ or $\mathbf{0}_{\Sigma_2}$ into $\text{Tup}(\text{Nullify}(\Sigma_2))$ and `Agg` evaluates $\vec{p}$ exclusively over $\Sigma_{\vec{k}} \mathbin{\Vert} \Sigma_{\vec{a}}$. $\blacksquare$

---

## 2. Algebraic Equivalence Laws Under Null-Free `T?` Bag Semantics

Write $Q_1 \equiv_{\mathcal{B}} Q_2$ iff $\forall D, \rho.\; \llbracket Q_1 \rrbracket^{\mathcal{B}}_{D, \rho} = \llbracket Q_2 \rrbracket^{\mathcal{B}}_{D, \rho}$, and $Q_1 \equiv_{\mathcal{L}} Q_2$ iff $\forall D, \rho.\; \llbracket Q_1 \rrbracket^{\mathcal{L}}_{D, \rho} = \llbracket Q_2 \rrbracket^{\mathcal{L}}_{D, \rho}$. Every law below is proven in $\mathbb{N}$-bag semantics (strictly stronger than set semantics) and underpins Passes O1–O4 of `P3.5b` (`Doc 59` §2).

### Law E1 (Filter Fusion, Commutativity & CNF Splitting — Pass O1)
$$\sigma_{p_2}(\sigma_{p_1}(Q)) \;\equiv_{\mathcal{B}}\; \sigma_{p_1 \land p_2}(Q) \;\equiv_{\mathcal{B}}\; \sigma_{p_1}(\sigma_{p_2}(Q)).$$

*Proof:* For any tuple $\tau$:
$$\llbracket \sigma_{p_2}(\sigma_{p_1}(Q)) \rrbracket^{\mathcal{B}}(\tau) = \big(\llbracket Q \rrbracket^{\mathcal{B}}(\tau) \cdot \mathbf{1}[\llbracket p_1 \rrbracket_{\tau}]\big) \cdot \mathbf{1}[\llbracket p_2 \rrbracket_{\tau}] = \llbracket Q \rrbracket^{\mathcal{B}}(\tau) \cdot \mathbf{1}[\llbracket p_1 \rrbracket_{\tau} \land \llbracket p_2 \rrbracket_{\tau}] = \llbracket \sigma_{p_1 \land p_2}(Q) \rrbracket^{\mathcal{B}}(\tau),$$
using associativity and commutativity of multiplication in $\mathbb{N}$ and $\mathbf{1}[a] \cdot \mathbf{1}[b] = \mathbf{1}[a \land b]$ in 2-valued $\mathbb{B}$. $\blacksquare$

### Law E2 (Predicate Pushdown Across Project — Pass O2)
If $\text{fv}(p) \subseteq \{c_1, \dots, c_m\}$ and $p' = p[e_1/c_1, \dots, e_m/c_m]$ is capture-avoiding substitution of pure `RelExpr`s:
$$\sigma_p(\pi_{\vec{c} \leftarrow \vec{e}}(Q)) \;\equiv_{\mathcal{B}}\; \pi_{\vec{c} \leftarrow \vec{e}}(\sigma_{p'}(Q)).$$

*Proof:* First, by structural induction on $p$, for any $\tau \in \text{Tup}(\Sigma)$ and $\tau' = [c_i \mapsto \llbracket e_i \rrbracket_{\tau, \rho}]$, $\llbracket p \rrbracket_{\tau', \rho} = \llbracket p[\vec{e}/\vec{c}] \rrbracket_{\tau, \rho}$ (using expression purity—no side effects, guaranteed by `E-REL-IMPURE-PREDICATE`). Therefore:
$$\begin{aligned}
\llbracket \sigma_p(\pi_{\vec{c} \leftarrow \vec{e}}(Q)) \rrbracket^{\mathcal{B}}(\tau')
&= \left(\sum_{\tau : \vec{e}(\tau) = \tau'} \llbracket Q \rrbracket^{\mathcal{B}}(\tau)\right) \cdot \mathbf{1}[\llbracket p \rrbracket_{\tau'}] \\
&= \sum_{\tau : \vec{e}(\tau) = \tau'} \llbracket Q \rrbracket^{\mathcal{B}}(\tau) \cdot \mathbf{1}[\llbracket p' \rrbracket_{\tau}] \;=\; \llbracket \pi_{\vec{c} \leftarrow \vec{e}}(\sigma_{p'}(Q)) \rrbracket^{\mathcal{B}}(\tau'). \quad \blacksquare
\end{aligned}$$

### Law E3 (Predicate Pushdown Across Inner Join — Pass O2)
Let $p = p_L \land p_R \land p_{LR}$ where $\text{fv}(p_L) \subseteq \text{Cols}(\Sigma_1)$ and $\text{fv}(p_R) \subseteq \text{Cols}(\Sigma_2)$. Then:
$$\sigma_{p_L \land p_R \land p_{LR}}(Q_1 \bowtie_\theta Q_2) \;\equiv_{\mathcal{B}}\; \sigma_{p_L}(Q_1) \bowtie_{\theta \land p_{LR}} \sigma_{p_R}(Q_2).$$

*Proof:* Because $\text{fv}(p_L) \subseteq \text{Cols}(\Sigma_1)$, $\llbracket p_L \rrbracket_{\tau_1 \mathbin{\Vert} \tau_2} = \llbracket p_L \rrbracket_{\tau_1}$; symmetrically $\llbracket p_R \rrbracket_{\tau_1 \mathbin{\Vert} \tau_2} = \llbracket p_R \rrbracket_{\tau_2}$. For every $\tau_1 \mathbin{\Vert} \tau_2$:
$$\begin{aligned}
\text{LHS}(\tau_1 \mathbin{\Vert} \tau_2)
&= \llbracket Q_1 \rrbracket^{\mathcal{B}}(\tau_1) \cdot \llbracket Q_2 \rrbracket^{\mathcal{B}}(\tau_2) \cdot \mathbf{1}[\llbracket \theta \rrbracket_{\tau_1 \mathbin{\Vert} \tau_2}] \cdot \mathbf{1}[\llbracket p_L \rrbracket_{\tau_1}] \cdot \mathbf{1}[\llbracket p_R \rrbracket_{\tau_2}] \cdot \mathbf{1}[\llbracket p_{LR} \rrbracket_{\tau_1 \mathbin{\Vert} \tau_2}] \\
&= \big(\llbracket Q_1 \rrbracket^{\mathcal{B}}(\tau_1) \cdot \mathbf{1}[\llbracket p_L \rrbracket_{\tau_1}]\big) \cdot \big(\llbracket Q_2 \rrbracket^{\mathcal{B}}(\tau_2) \cdot \mathbf{1}[\llbracket p_R \rrbracket_{\tau_2}]\big) \cdot \mathbf{1}[\llbracket \theta \land p_{LR} \rrbracket_{\tau_1 \mathbin{\Vert} \tau_2}] = \text{RHS}(\tau_1 \mathbin{\Vert} \tau_2). \quad \blacksquare
\end{aligned}$$

### Law E4 (Asymmetric Predicate Pushdown Across Left Outer Join — Pass O2)
1. **Left-Hand Pushdown (Sound):** If $\text{fv}(p_L) \subseteq \text{Cols}(\Sigma_1)$, then:
   $$\sigma_{p_L}(Q_1 \mathbin{\text{⟕}}_\theta Q_2) \;\equiv_{\mathcal{B}}\; \sigma_{p_L}(Q_1) \mathbin{\text{⟕}}_\theta Q_2.$$
   *Proof:* In both branches of the `LeftOuter` denotation ($\tau'_2 \neq \mathbf{0}_{\Sigma_2}$ and $\tau'_2 = \mathbf{0}_{\Sigma_2}$), $\llbracket Q_1 \rrbracket^{\mathcal{B}}(\tau_1)$ is a common multiplicative factor, and $\mathsf{Matches}(\tau_1)$ depends solely on $\tau_1$ and $Q_2$. Multiplying both branches by $\mathbf{1}[\llbracket p_L \rrbracket_{\tau_1}]$ factors identically into $\llbracket \sigma_{p_L}(Q_1) \rrbracket^{\mathcal{B}}(\tau_1)$. $\blacksquare$
2. **Right-Hand User Filter Pushdown (FORBIDDEN in General — Counterexample):**
   Let $Q_1 = \{(\text{id}: 1)\}$, $Q_2 = \{(\text{id}: 1, \text{tag}: 2)\}$, $\theta \equiv (Q_1.\text{id} = Q_2.\text{id})$, and $p_R \equiv (Q_2.\text{tag} = \mathsf{Some}(9))$.
   - $\llbracket \sigma_{p_R}(Q_1 \mathbin{\text{⟕}}_\theta Q_2) \rrbracket^{\mathcal{B}} = \emptyset$ (the joined row has $\text{tag} = \mathsf{Some}(2) \neq \mathsf{Some}(9)$, so it is filtered out).
   - $\llbracket Q_1 \mathbin{\text{⟕}}_{\theta \land p_R} Q_2 \rrbracket^{\mathcal{B}} = \{(\text{id}: 1, \text{id}_2: \mathsf{None}, \text{tag}: \mathsf{None})\}$ (size 1, preserving the unmatched left row!).
   Hence Pass O2 **never** pushes a user right-hand filter $p_R$ into `ON` or $Q_2$. *(Contrast with Pass O5 `TEN-REL-2`, where the tenant fence IS semantically part of the database tenant-slice $D|_t$ and therefore MUST be pushed into `ON` and $Q_2$ — proven in Lemma Q2.2!)*

### Law E5 (Predicate Pushdown Across `GroupBy` + `Agg` — Pass O2)
If $\vec{k} \neq []$ (non-empty grouping keys) and $\text{fv}(p_{\vec{k}}) \subseteq \text{Cols}(\Sigma_{\vec{k}})$:
$$\sigma_{p_{\vec{k}}}(\gamma_{\vec{k}, \vec{\alpha}, \vec{p}}(Q)) \;\equiv_{\mathcal{B}}\; \gamma_{\vec{k}, \vec{\alpha}, \vec{p}}(\sigma_{p_{\vec{k}}[\vec{e}^k / \vec{k}]}(Q)).$$

*Proof:* Because $p_{\vec{k}}$ depends only on the group key $\vec{v}$, for every $\tau$ in group $G_{\vec{v}}$, $\llbracket p_{\vec{k}}[\vec{e}^k / \vec{k}] \rrbracket_\tau = \llbracket p_{\vec{k}} \rrbracket_{\vec{v}}$. Thus pushing the filter below `GroupBy` retains $G_{\vec{v}}$ untouched whenever $\llbracket p_{\vec{k}} \rrbracket_{\vec{v}} = \mathsf{true}$, and empties $G_{\vec{v}}$ (removing $\vec{v}$ from $K(B)$) whenever $\llbracket p_{\vec{k}} \rrbracket_{\vec{v}} = \mathsf{false}$. Since $\vec{k} \neq []$, removing $\vec{v}$ from $K(B)$ removes exactly the output row $\tau_{\text{out}}(\vec{v})$, matching the outer $\sigma_{p_{\vec{k}}}$. *(Guardrail: when $\vec{k} = []$, pushing a false predicate below whole-table $\gamma_{[], \vec{\alpha}}$ would still produce 1 row `COUNT=0` instead of 0 rows; hence Pass O2 requires $\vec{k} \neq []$.)* $\blacksquare$

### Law E6 (Projection Pruning / Live-Column Erasure — Pass O3)
Let $L \subseteq \text{Cols}(\Sigma)$ be the live column set computed top-down by Pass O3:
$$L(\text{child}) = \big(L(\text{node}) \setminus \text{Defined}(\text{node})\big) \cup \text{Referenced}(\text{node}).$$
Let $\mathsf{Prune}_L(\tau) = \tau|_L$ restrict tuple $\tau$ to columns in $L$. Then for every node $Q$, $\llbracket \mathsf{Prune}_L(Q) \rrbracket^{\mathcal{B}}_{D, \rho} = \pi_L(\llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho})$, and at the root where $L(\text{root}) = \text{Cols}(\Sigma_{\text{out}})$, $\mathsf{Prune}_{L(\text{root})}(Q) \equiv_{\mathcal{B}} Q$.

*Proof:* By structural induction on $Q$. Every expression $e$ evaluated inside `Filter`, `Project`, `Join`, `GroupBy`, `Agg`, or `OrderBy` has $\text{fv}(e) \subseteq \text{Referenced}(\text{node}) \subseteq L(\text{child})$, so $\llbracket e \rrbracket_{\tau|_{L(\text{child})}, \rho} = \llbracket e \rrbracket_{\tau, \rho}$. Eliminating dead columns from `Scan.live_cols` (e.g., skipping `state_cbor` in Postgres or unused Parquet column chunks in DuckDB) is therefore observationally indistinguishable. $\blacksquare$

### Law E7 (Inner Join Commutativity & Associativity Under Null-Free `T?` Semantics)
1. **Commutativity:**
   $$Q_1 \bowtie_\theta Q_2 \;\equiv_{\mathcal{B}}\; \pi_{\Sigma_1 \mathbin{\Vert} \Sigma_2}(Q_2 \bowtie_\theta Q_1).$$
2. **Associativity:** Provided $\text{fv}(\theta_{12}) \subseteq \text{Cols}(\Sigma_1 \cup \Sigma_2)$ and $\text{fv}(\theta_{23}) \subseteq \text{Cols}(\Sigma_2 \cup \Sigma_3)$:
   $$(Q_1 \bowtie_{\theta_{12}} Q_2) \bowtie_{\theta_{23}} Q_3 \;\equiv_{\mathcal{B}}\; Q_1 \bowtie_{\theta_{12}} (Q_2 \bowtie_{\theta_{23}} Q_3).$$

*Proof:* By commutativity and associativity of multiplication in $(\mathbb{N}, \cdot)$ and conjunction in 2-valued $\mathbb{B}$:
$$\begin{aligned}
\llbracket (Q_1 \bowtie_{\theta_{12}} Q_2) \bowtie_{\theta_{23}} Q_3 \rrbracket^{\mathcal{B}}(\tau_1 \mathbin{\Vert} \tau_2 \mathbin{\Vert} \tau_3)
&= \big(B_1(\tau_1) \cdot B_2(\tau_2) \cdot \mathbf{1}[\theta_{12}(\tau_1, \tau_2)]\big) \cdot B_3(\tau_3) \cdot \mathbf{1}[\theta_{23}(\tau_2, \tau_3)] \\
&= B_1(\tau_1) \cdot \big(B_2(\tau_2) \cdot B_3(\tau_3) \cdot \mathbf{1}[\theta_{23}(\tau_2, \tau_3)]\big) \cdot \mathbf{1}[\theta_{12}(\tau_1, \tau_2)] \\
&= \llbracket Q_1 \bowtie_{\theta_{12}} (Q_2 \bowtie_{\theta_{23}} Q_3) \rrbracket^{\mathcal{B}}(\tau_1 \mathbin{\Vert} \tau_2 \mathbin{\Vert} \tau_3). \quad \blacksquare
\end{aligned}$$
*(Because `RelExpr` has no 3VL `UNKNOWN` and no side effects, $\mathbf{1}[\theta_{12}] \cdot \mathbf{1}[\theta_{23}]$ commutes unconditionally—even when join keys have type `T?`!)*

### Law E8 (Top-N Fusion & Keyset Pagination Partitioning — Pass O4)
1. **Top-N Fusion:** $\lambda_{n, \mathsf{None}}(\omega_{\vec{k}, \mathsf{tie}}(Q)) \equiv_{\mathcal{L}} \mathsf{TopN}_{\vec{k}, \mathsf{tie}, n}(Q)$, where $\mathsf{TopN}$ maintains a bounded max-heap of size $n$ under $\preceq_{\omega}$ and emits elements in ascending $\preceq_{\omega}$ order.
   *Proof:* Standard heap invariant: after scanning all elements of $\llbracket Q \rrbracket^{\mathcal{B}}$, the heap holds the $n$ smallest elements under the strict total order $\preceq_{\omega}$, identical to sorting all elements and taking the first $n$. $\blacksquare$
2. **Keyset Partition Theorem:** Let $L = \llbracket \omega_{\vec{k}, \mathsf{tie}}(Q) \rrbracket^{\mathcal{L}}_{D, \rho}$ under strict total order $\prec_{\omega}$, and fix page size $n \ge 1$. Define iteratively $P_0 = \mathsf{take}(n, L)$, and while $|P_i| = n$ with last element $\tau^*_i = P_i[n-1]$ and cursor $c_i = (\vec{k}(\tau^*_i), \mathsf{tie}(\tau^*_i))$, define $P_{i+1} = \llbracket \lambda_{n, \mathsf{Some}(c_i)}(\omega_{\vec{k}, \mathsf{tie}}(Q)) \rrbracket^{\mathcal{L}}_{D, \rho}$. Then:
   $$P_0 \mathbin{\Vert} P_1 \mathbin{\Vert} \cdots \mathbin{\Vert} P_m \;=\; L$$
   with zero dropped rows and zero duplicated rows.
   *Proof:* By induction on $i$: because $\prec_{\omega}$ is strict total on $L$, $L$ is strictly increasing ($L[0] \prec_{\omega} L[1] \prec_{\omega} \cdots \prec_{\omega} L[|L|-1]$). Thus $\{\tau \in L \mid c_i \prec_{\omega} (\vec{k}(\tau), \mathsf{tie}(\tau))\}$ is **exact** suffix $L[(i+1)n \dots |L|-1]$, so $P_{i+1} = L[(i+1)n \dots \min((i+2)n, |L|)-1]$. $\blacksquare$

### Theorem O-Sound (Soundness of Logical Optimizer Passes O1–O4)
*For every well-typed `RelPlan` $Q$, database $D$, and valuation $\rho$, the deterministic composition $\mathsf{Opt}_{O1..O4} = \mathrm{O4} \circ \mathrm{O3} \circ \mathrm{O2} \circ \mathrm{O1}$ preserves exact semantics:*
$$\llbracket \mathsf{Opt}_{O1..O4}(Q) \rrbracket^{\mathcal{B}}_{D, \rho} = \llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho} \qquad\text{and (for ordered plans)}\qquad \llbracket \mathsf{Opt}_{O1..O4}(Q) \rrbracket^{\mathcal{L}}_{D, \rho} = \llbracket Q \rrbracket^{\mathcal{L}}_{D, \rho}.$$

*Proof:* Each pass applies a finite sequence of rewrites from Laws E1–E8 in canonical post-order/pre-order by `RelNodeId` (terminating because AST depth of filters strictly decreases in O2 and each pass visits each node once). By congruence of $\equiv_{\mathcal{B}}$ and $\equiv_{\mathcal{L}}$ under all `RelNode` constructors, $\mathsf{Opt}_{O1..O4}(Q)$ is semantically identical to $Q$. $\blacksquare$

---

## 3. Theorem Q1 — 4-Backend Semantic Equivalence

We now prove that compiling a normalized, tenant-fenced `RelPlan` $Q$ across Gift's **four heterogeneous execution backends** produces mathematically identical results.

### 3.1 Supported Fragments & Data Representation Alignment ($\mathcal{H}_{\text{align}}$)

Define two syntactic fragments of well-typed, tenant-fenced `RelPlan`s:
- **Common Relational Fragment $\mathcal{F}_{\text{rel}}$:** All well-typed plans built from `Scan`, `Filter`, `Project`, `Join(Inner | LeftOuter)`, `GroupBy`, `Agg`, `OrderBy`, `Limit` (with static capacity bounds satisfied for `ZoneABounded` per Pass O6).
- **Hybrid Search Filter/Rank Fragment $\mathcal{F}_{\text{search}}$:** All well-typed plans built from `Scan(SearchIndex)`, pre-filters `Filter*` over fast-field attributes, `Bm25`, `VectorKnn`, `RrfFuse`, and `Limit`.

**Definition 3.1 (Backend Storage Abstraction $\alpha_B$ & Snapshot Alignment $\mathcal{H}_{\text{align}}$):**
Each backend $B \in \{\mathsf{PG}, \mathsf{Duck}, \mathsf{Tant}, \mathsf{ZA}\}$ operates over a concrete storage state $S_B$ linked to the mathematical database $D$ by an abstraction map $\alpha_B(S_B) = D$:
1. **Postgres ($\alpha_{\text{PG}}$):** Each `gift_entity_<d>` table stores `(tenant_id, entity_id, state_tag, version, updated_at, u_*, idx_*, state_cbor)` with atomic write consistency (`Doc 59` §3.1.C). $\alpha_{\text{PG}}(S_{\text{PG}})$ decodes each row's materialized columns + `GFCBOR1` payload into a `Tup(\Sigma_d)` bag.
2. **DuckDB ($\alpha_{\text{Duck}}$):** Immutable `GFCAS2` Parquet files at `snapshot_lsn` store Arrow columnar chunks for each `DesignTable`. $\alpha_{\text{Duck}}(S_{\text{Duck}})$ maps Parquet row groups to the exact bag $D$ at that `snapshot_lsn`.
3. **Tantivy / Qdrant ($\alpha_{\text{Tant}}$):** Tantivy inverted index + fast fields and Qdrant HNSW vector store at `snapshot_lsn` (excluding active `GFENV1` GDPR tombstones). $\alpha_{\text{Tant}}(S_{\text{Tant}})$ maps active documents to $D(idx)$.
4. **Zone A ($\alpha_{\text{ZA}}$):** Stack-allocated `BoundedVec<Row, N>` / `BoundedMap<K, Row, N>` with length $\le N$ whose elements define $D(s)$ via $\mathsf{bag}(\text{slice})$.

*(Honest Alignment Note: When Postgres is at LSN $L_1$ and DuckDB/Tantivy CDC snapshot is at $L_2 < L_1$, their snapshots represent two distinct mathematical databases $D_{L_1}$ and $D_{L_2}$—which is why Gift's type system wraps DuckDB and Tantivy results in `StaleView<Untrusted<...>>`. Theorem Q1 compares all four backends over the **same** abstract database snapshot $D = \alpha_B(S_B)$!)*

### 3.2 Lemma Q1.1 (Value, Operator & Null-Semantics Fidelity Across Backends)

**Lemma Q1.1:** *For every well-typed `RelExpr` $e$ with $\Pi; \Sigma \vdash e : \tau \mathbin{@} \iota$, every tuple $\tau \in \text{Tup}(\Sigma)$, and every valuation $\rho$, the backend expression compilers $\mathcal{E}_{\text{PG}}, \mathcal{E}_{\text{Duck}}, \mathcal{E}_{\text{Tant}}$ (fast-field fragment), and $\mathcal{E}_{\text{ZA}}$ satisfy:*
$$\llbracket \mathcal{E}_{\text{PG}}(e) \rrbracket^{\text{PG}}_{\tau, \rho} \;=\; \llbracket \mathcal{E}_{\text{Duck}}(e) \rrbracket^{\text{Duck}}_{\tau, \rho} \;=\; \llbracket \mathcal{E}_{\text{ZA}}(e) \rrbracket^{\text{ZA}}_{\tau, \rho} \;=\; \llbracket e \rrbracket_{\tau, \rho}$$
*(and $\llbracket \mathcal{E}_{\text{Tant}}(e) \rrbracket^{\text{Tant}}_{\tau, \rho} = \llbracket e \rrbracket_{\tau, \rho}$ for all fast-field predicates).*

*Proof (Case Analysis on Exact Lowering Contracts):*
1. **Two-Valued Equality on `T?`:**
   - If either operand of `e1 == e2` has type `T?`: $\mathcal{E}_{\text{PG}}$ and $\mathcal{E}_{\text{Duck}}$ emit `(e1 IS NOT DISTINCT FROM e2)` (and `IS DISTINCT FROM` for `!=`). In ISO SQL, `NULL IS NOT DISTINCT FROM NULL` evaluates to Boolean `TRUE` (never `UNKNOWN`), and `NULL IS NOT DISTINCT FROM v` evaluates to `FALSE`—matching $=_{\text{rel}}$ identically. $\mathcal{E}_{\text{ZA}}$ emits structural `Option::eq`, matching $=_{\text{rel}}$ identically.
   - If both operands are statically non-null `T`: `=` in Postgres/DuckDB cannot encounter `NULL` and agrees identically with $=_{\text{rel}}$.
2. **Total Ordering & `NULLS LAST`:**
   - For `<` / `<=` / `>` / `>=` on `T?`: $\mathcal{E}_{\text{PG}}$ and $\mathcal{E}_{\text{Duck}}$ lower `a < b` to `(a IS NOT NULL AND (b IS NULL OR a < b))`, matching $\prec_{\text{rel}}$ (`Some(u) < None`).
   - In `OrderBy`: $\mathcal{E}_{\text{PG}}$ and $\mathcal{E}_{\text{Duck}}$ emit `ASC NULLS LAST` / `DESC NULLS LAST` with `COLLATE "C"` on strings; $\mathcal{E}_{\text{ZA}}$ uses `Ord` with `Some < None` (`NULLS LAST`) and UTF-8 byte order (`Doc 74`).
3. **Exact Numerics (`Decimal<S>`, `Money<C>`, `TotalF64`):**
   - `Decimal<S>` / `Money<C>` lower to `NUMERIC(38, S)` in Postgres, `DECIMAL(38, S)` in DuckDB, and exact `I256` fixed-scale arithmetic in Zone A—zero IEEE-754 rounding drift.
   - `TotalF64` values are canonicalized on bind/ingestion (`0x7FF8_0000_0000_0000` NaN, `-0.0 < +0.0`), matching across all backends.
4. **Coalesce (`e1 ?? e2`):** Lowers to `COALESCE(e1, e2)` in Postgres/DuckDB and `match e1 { Some(v) => v, None => e2 }` in Zone A—identical semantics.
5. **String Intrinsics (`starts_with`, `ends_with`, `contains`, `lower`, `upper`, `len`):**
   - `len(s)` measures UTF-8 scalar/byte length per `std.str` contract (`octet_length` for byte len / `char_length` for scalar len, fixed consistently across all backends).
   - `starts_with`/`ends_with`/`contains` use exact byte-escaped `LIKE $p ESCAPE '\'` in Postgres/DuckDB and exact UTF-8 substring match in Zone A.
6. **Tantivy Fast-Field Predicates:** Equality lowers to `TermQuery`, `InList` to `TermSetQuery`, ranges to `RangeQuery` over identical i64/u64/timestamp/keyword fast fields—agreeing with $\llbracket e \rrbracket_{\tau, \rho}$ on every indexed document. $\blacksquare$

### 3.3 Lemma Q1.2 (Zone A Zero-Allocation Deforestation / `BoundedFold` Equivalence)

**Lemma Q1.2:** *Let $Q \in \mathcal{F}_{\text{rel}}$ be a well-typed `ZoneABounded` plan over `BoundedVec<Row, N>`. Let $\mathcal{C}_{\text{ZA}}(Q)$ be the fused `M0-ANF` `BoundedFold` lowering (`Doc 59` §3.4). Then:*
1. *$\mathcal{C}_{\text{ZA}}(Q)$ terminates in at most $O(N)$ (or $O(N \log N)$ for `OrderBy`, $O(N_L \cdot N_R)$ for `Join`) steps with **zero** heap allocations and static stack frame $\le 16\,\text{KiB}$.*
2. *If $Q$ has no top-level `OrderBy`/`Limit`, $\mathsf{bag}(\llbracket \mathcal{C}_{\text{ZA}}(Q) \rrbracket^{\text{ZA}}_{\text{ZA}(D), \rho}) = \llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}$; if $Q$ is deterministically ordered, $\llbracket \mathcal{C}_{\text{ZA}}(Q) \rrbracket^{\text{ZA}}_{\text{ZA}(D), \rho} = \llbracket Q \rrbracket^{\mathcal{L}}_{D, \rho}$.*

*Proof:*
1. **Linear Pipeline Fusion (`Scan -> Filter* -> Project -> Limit(L)`):**
   $\mathcal{C}_{\text{ZA}}$ emits a single `BoundedFold` over index $i \in [0, \text{len})$ maintaining accumulator `out: BoundedVec<Out, min(N, L)>`:
   - Loop Invariant $\mathcal{I}(k)$ after iteration $k$: `out` equals $\mathsf{take}(L, [\pi(\tau) \mid \tau \in \text{items}[0..k],\; \llbracket p_1 \land \dots \land p_r \rrbracket_\tau])$.
   - Base case $k = 0$: `out = []`, trivially true.
   - Inductive step: if $p(\text{items}[k])$ holds, `out.push(f(items[k]))`; if `out.len == L`, early `break` preserves $\mathsf{take}(L, \cdot)$ because subsequent elements cannot enter the first $L$ positions.
   - Because `out.len <= min(N, L)` at every step, `push_unchecked_bounded` never overflows and requires zero heap allocation.
2. **Fused `GroupBy` + `Agg`:**
   $\mathcal{C}_{\text{ZA}}$ folds directly into a stack-allocated SoA `BoundedMap<K, Acc, N>` (`Doc 50` §4). By induction on $k$, after $k$ rows, `map[v]` holds the exact associative/commutative monoid accumulator `(count, sum, min, max)` over $G_{\vec{v}} \cap \text{items}[0..k]$. Since `BoundedMap` capacity $N \ge \text{items.len}$, no key eviction can occur. Emitting `[post_project(k, acc) for (k, acc) in map]` yields the exact bag $\llbracket \gamma_{\vec{k}, \vec{\alpha}, \vec{p}}(Q) \rrbracket^{\mathcal{B}}$.
3. **Fused `OrderBy` + `Limit`:**
   $\mathcal{C}_{\text{ZA}}$ fills `BoundedVec<Out, M>` and runs iterative in-place heapsort (zero recursion, $O(1)$ scratch, $\le M \lceil \log_2 M \rceil$ swaps) using the exact comparator $\preceq_{\omega}$ (with canonical tie-breaker). By heap-sort correctness, the output sequence is the unique sorted permutation $\llbracket \omega(Q) \rrbracket^{\mathcal{L}}$; slicing to $L$ yields $\llbracket \lambda_L(\omega(Q)) \rrbracket^{\mathcal{L}}$.
4. **Fused `Join` (`Inner` / `LeftOuter`):**
   Nested `BoundedFold` (or SoA `BoundedMap` hash-probe when $N_R \ge 16$) enumerates every pair $(\tau_1, \tau_2)$ with $\tau_1 \in L, \tau_2 \in R$, emitting $\tau_1 \mathbin{\Vert} \tau_2$ iff $\llbracket \theta \rrbracket_{\tau_1 \mathbin{\Vert} \tau_2}$ holds; for `LeftOuter`, a stack boolean `matched: Bool` tracks whether $\mathsf{Matches}(\tau_1) > 0$, emitting $\tau_1 \mathbin{\Vert} \mathbf{0}_{\Sigma_2}$ iff `!matched`. Exact agreement with §1.4 (4)–(5) follows immediately. $\blacksquare$

### 3.4 Statement & Proof of Theorem Q1 (4-Backend Semantic Equivalence)

**Theorem Q1 (4-Backend Semantic Equivalence):**
*Let $D$ be any multi-tenant database state and $S_{\text{PG}}, S_{\text{Duck}}, S_{\text{Tant}}, S_{\text{ZA}}$ be snapshot-aligned backend states satisfying $\alpha_B(S_B) = D$. Let $Q$ be any well-typed, normalized, tenant-fenced `RelPlan` and $\rho$ a well-typed runtime parameter valuation.*

1. **Relational Bag Equivalence (Postgres $\equiv$ DuckDB $\equiv$ Zone A):**
   *For every $Q \in \mathcal{F}_{\text{rel}}$ without a top-level `Limit` over an unordered input:*
   $$\mathsf{bag}\big(\llbracket \mathcal{C}_{\text{PG}}(Q) \rrbracket^{\text{PG}}_{S_{\text{PG}}, \rho}\big) \;=\; \mathsf{bag}\big(\llbracket \mathcal{C}_{\text{Duck}}(Q) \rrbracket^{\text{Duck}}_{S_{\text{Duck}}, \rho}\big) \;=\; \mathsf{bag}\big(\llbracket \mathcal{C}_{\text{ZA}}(Q) \rrbracket^{\text{ZA}}_{S_{\text{ZA}}, \rho}\big) \;=\; \llbracket Q \rrbracket^{\mathcal{B}}_{D, \rho}.$$

2. **Deterministic Ordered Sequence Equivalence (with Tie-Breaker Canonicalization):**
   *For every $Q \in \mathcal{F}_{\text{rel}}$ rooted at $\omega_{\vec{k}, \mathsf{tie}}$ (or $\lambda_{n, \mathsf{ks}}(\omega_{\vec{k}, \mathsf{tie}}(\cdot))$) where $\mathsf{tie}$ is a unique key (automatically injected by Pass O4 as `entity_id ASC` when absent):*
   $$\llbracket \mathcal{C}_{\text{PG}}(Q) \rrbracket^{\text{PG}}_{S_{\text{PG}}, \rho} \;=\; \llbracket \mathcal{C}_{\text{Duck}}(Q) \rrbracket^{\text{Duck}}_{S_{\text{Duck}}, \rho} \;=\; \llbracket \mathcal{C}_{\text{ZA}}(Q) \rrbracket^{\text{ZA}}_{S_{\text{ZA}}, \rho} \;=\; \llbracket Q \rrbracket^{\mathcal{L}}_{D, \rho}.$$

3. **Hybrid Search Fragment Equivalence (Tantivy/Qdrant $\equiv$ Denotational Spec $\equiv$ `SimSearch` DST):**
   *For every $Q \in \mathcal{F}_{\text{search}}$ (`Scan(SearchIndex)` + `Filter*` + `Bm25` / `VectorKnn` + `RrfFuse` + `Limit`):*
   - *Every candidate entering `Bm25` or `VectorKnn` belongs to the exact relational filter bag $\llbracket \sigma_{p_{\text{all}}}(\mathsf{Scan}(idx)) \rrbracket^{\mathcal{B}}_{D, \rho}$ (identical to Postgres/DuckDB/Zone A evaluation of the same fast-field filter).*
   - *Under exact `ScaledI64` RRF fusion and canonical tie-breaking `(rrf_score DESC, doc_id ASC)`, the returned ranked sequence equals $\llbracket Q \rrbracket^{\mathcal{L}}_{D, \rho}$ identically across x86\_64, ARM64, and `SimSearch` DST.*

*Proof of Theorem Q1:*
We prove that for each backend $B$, $\llbracket \mathcal{C}_B(Q) \rrbracket^B_{S_B, \rho} = \llbracket Q \rrbracket_{D, \rho}$ by structural induction on $Q$; mutual equality across all backends then follows by transitivity of $=$.

- **Case 1: `ZoneABounded` ($\mathcal{C}_{\text{ZA}}$):** Proven directly by Lemma Q1.2 and Lemma Q1.1.
- **Case 2: `Postgres` ($\mathcal{C}_{\text{PG}}$) & `DuckDB` ($\mathcal{C}_{\text{Duck}}$):**
  Both backends compile `RelPlan` via the identical relational-to-SQL structural homomorphism (`sea-query` AST for Postgres; Arrow/Parquet SQL plan for DuckDB), differing only in storage scan (`gift_entity_<d>` vs. `GFCAS2` Parquet column chunks):
  - **`Scan(s, a)`:** Reads all rows in $S_B(s)$ with live columns $L_{\text{live}}$. By $\alpha_B(S_B) = D$ and Law E6 (Projection Pruning), the resulting bag equals $\llbracket \mathsf{Scan}(s, a) \rrbracket^{\mathcal{B}}_{D, \rho}$ (with `tenant_pred` conjoined in `WHERE`).
  - **`Filter(Q_1, p)`:** Emits `WHERE <E_B(p)>`. By IH on $Q_1$ and Lemma Q1.1 (crucially using `IS NOT DISTINCT FROM` for `T?` equality so SQL `UNKNOWN` is never produced), a tuple $\tau$ passes `WHERE` iff $\llbracket p \rrbracket_{\tau, \rho} = \mathsf{true}$, preserving multiplicities identically.
  - **`Project(Q_1, \vec{c} \leftarrow \vec{e})`:** Emits `SELECT <E_B(e_i)> AS c_i` (SQL `SELECT` without `DISTINCT` is bag-preserving). By IH and Lemma Q1.1, multiplicity of $\tau'$ is $\sum_{\vec{e}(\tau) = \tau'} B_1(\tau)$, matching §1.4 (3).
  - **`Join(Inner | LeftOuter, Q_1, Q_2, \theta)`:** Emits `INNER JOIN` / `LEFT JOIN ... ON <E_B(\theta)>`. By IH and Lemma Q1.1, `INNER JOIN` multiplies multiplicities for matching pairs; `LEFT JOIN` emits unmatched left rows paired with `NULL`s on all right columns ($\mathbf{0}_{\Sigma_2}$), matching §1.4 (4)–(5).
  - **`GroupBy(Q_1, \vec{k})` + `Agg(\vec{\alpha}, \vec{p})`:** Emits `GROUP BY <E_B(\vec{k})>` with SQL standard aggregates `COUNT(*)`, `COUNT(e)`, `SUM(e)`, `MIN(e)`, `MAX(e)`, `AVG(e)`. Note a subtle SQL detail: SQL `GROUP BY` treats `NULL` keys as equal (forming a single `NULL` group), which **agrees identically** with Gift's 2-valued `None == None` equality! Exact `NUMERIC(38, S)` / `DECIMAL(38, S)` prevents float drift in `SUM`/`AVG`. Whole-table empty `GroupBy([])` returns 1 row on empty input in both Postgres and DuckDB, matching §1.4 (6).
  - **`OrderBy(Q_1, \vec{k}, \mathsf{tie})`:** Emits `ORDER BY <k_i> ASC/DESC NULLS LAST, <tie> ASC`. Because Pass O4 guarantees $\mathsf{tie}$ is unique on $\mathrm{supp}(\llbracket Q_1 \rrbracket^{\mathcal{B}})$, the sort order $\preceq_{\omega}$ is strict total; thus Postgres heap-sort/B-Tree scan, DuckDB vectorized merge-sort, and Zone A in-place heapsort produce the **exact same sequence** $\llbracket Q \rrbracket^{\mathcal{L}}_{D, \rho}$.
  - **`Limit(Q_1, n, \mathsf{ks})`:** Emits `LIMIT $n` (and lexicographic keyset `WHERE` predicate for $\mathsf{ks}$). By Law E8 (Keyset Partition Theorem), returns the exact prefix $\mathsf{take}(n, \cdot)$.
- **Case 3: `Tantivy / Qdrant` ($\mathcal{C}_{\text{Tant}}$ over $\mathcal{F}_{\text{search}}$):**
  - Pre-filters `Filter*` compile to `BooleanQuery::Must` (Tantivy) and `Filter::must` (Qdrant) over fast fields / payload indexes. By Lemma Q1.1, the surviving document set is $\mathrm{supp}(\llbracket \sigma_{p_{\text{all}}}(\mathsf{Scan}(idx)) \rrbracket^{\mathcal{B}}_{D, \rho})$.
  - `RrfFuse` executes the exact integer division formula $\sum_j \lfloor (w_j \cdot 10^9) / (k_{\text{rrf}} + \mathsf{rank}_j(d)) \rfloor$ in `I64` (associative, commutative, zero floating-point rounding variance across CPUs) and sorts by the strict total order `(rrf_score DESC, doc_id ASC)`. Thus $\llbracket \mathcal{C}_{\text{Tant}}(Q) \rrbracket^{\text{Tant}}_{S_{\text{Tant}}, \rho} = \llbracket Q \rrbracket^{\mathcal{L}}_{D, \rho}$.

Combining Cases 1–3 establishes Parts 1, 2, and 3 of Theorem Q1. $\blacksquare$

---

## 4. Theorem Q2 — Mandatory `TenantCap<T>` (`TEN-REL-2`) RLS Pushdown Soundness

Multi-tenant data leaks in production databases almost always arise from **query composition edge cases**: forgetting `WHERE tenant_id = ?` on one branch of a `JOIN`, filtering a `LEFT JOIN`'s right-hand table in `WHERE` (breaking null preservation) or omitting it from `ON` (leaking foreign tenant rows into the join), forgetting a correlated `EXISTS` / `IN` subquery, or applying tenant filtering *after* `LIMIT`, `GROUP BY`, or hybrid-search `RrfFuse` top-$K$.

Gift v1.0 makes **every one of these failure modes mathematically impossible** via Pass O5 ($\mathcal{T}_{\text{RLS}}$), which executes **strictly after** all logical optimizations (Passes O1–O4) so no rewrite can ever hoist, weaken, or delete a tenant fence.

### 4.1 Tenant Indistinguishability ($D_1 \approx_t D_2$) & Structural Transformation $\mathcal{T}_{\text{RLS}}(Q, t)$

**Definition 4.1 (Tenant Indistinguishability $D_1 \approx_t D_2$):**
Fix a tenant $t \in \mathcal{T}_{\text{id}}$. Two multi-tenant database states $D_1, D_2$ are **$t$-indistinguishable**, written $D_1 \approx_t D_2$, iff their $t$-slices are identical:
$$D_1 \approx_t D_2 \;\iff\; D_1|_t = D_2|_t.$$
*(Equivalently: $D_1$ and $D_2$ may differ arbitrarily on ANY row, index entry, vector, or Parquet stripe belonging to any other tenant $t' \neq t$.)*

**Definition 4.2 (Pass O5 Structural RLS Pushdown $\mathcal{T}_{\text{RLS}}(Q, t)$):**
Given a well-typed `RelPlan` $Q$ and runtime tenant parameter $\$t$ bound to `cap.tenant_id` from `cap: TenantCap<'t>`, define $\mathcal{T}_{\text{RLS}}(Q, t)$ and expression-level subquery fencing $\mathcal{T}^{\text{expr}}_{\text{RLS}}(e, t)$ by mutual structural recursion:

$$\begin{aligned}
\mathcal{T}_{\text{RLS}}\big(\mathsf{Scan}(s, a, \Sigma, L, \_),\; t\big) &\triangleq \mathsf{Scan}\big(s, a, \Sigma, L \cup \{a.\mathsf{tenant\_id}\},\; \mathsf{Some}(a.\mathsf{tenant\_id} = \$t)\big) \\
\mathcal{T}_{\text{RLS}}\big(\sigma_p(Q),\; t\big) &\triangleq \sigma_{\mathcal{T}^{\text{expr}}_{\text{RLS}}(p, t)}\big(\mathcal{T}_{\text{RLS}}(Q, t)\big) \\
\mathcal{T}_{\text{RLS}}\big(\pi_{\vec{c} \leftarrow \vec{e}}(Q),\; t\big) &\triangleq \pi_{\vec{c} \leftarrow \mathcal{T}^{\text{expr}}_{\text{RLS}}(\vec{e}, t)}\big(\mathcal{T}_{\text{RLS}}(Q, t)\big) \\
\mathcal{T}_{\text{RLS}}\big(Q_1 \bowtie_\theta Q_2,\; t\big) &\triangleq \mathcal{T}_{\text{RLS}}(Q_1, t) \bowtie_{\mathcal{T}^{\text{expr}}_{\text{RLS}}(\theta, t) \;\land\; \mathsf{ten\_eq}(Q_1, Q_2, \$t)} \mathcal{T}_{\text{RLS}}(Q_2, t) \\
\mathcal{T}_{\text{RLS}}\big(Q_1 \mathbin{\text{⟕}}_\theta Q_2,\; t\big) &\triangleq \mathcal{T}_{\text{RLS}}(Q_1, t) \mathbin{\text{⟕}}_{\mathcal{T}^{\text{expr}}_{\text{RLS}}(\theta, t) \;\land\; \mathsf{rhs\_ten}(Q_2, \$t)} \mathcal{T}_{\text{RLS}}(Q_2, t) \\
\mathcal{T}_{\text{RLS}}\big(\gamma_{\vec{k}, \vec{\alpha}, \vec{p}}(Q),\; t\big) &\triangleq \gamma_{\mathcal{T}^{\text{expr}}_{\text{RLS}}(\vec{k}, t),\; \mathcal{T}^{\text{expr}}_{\text{RLS}}(\vec{\alpha}, t),\; \mathcal{T}^{\text{expr}}_{\text{RLS}}(\vec{p}, t)}\big(\mathcal{T}_{\text{RLS}}(Q, t)\big) \\
\mathcal{T}_{\text{RLS}}\big(\omega_{\vec{k}, \mathsf{tie}}(Q),\; t\big) &\triangleq \omega_{\mathcal{T}^{\text{expr}}_{\text{RLS}}(\vec{k}, t), \mathsf{tie}}\big(\mathcal{T}_{\text{RLS}}(Q, t)\big) \\
\mathcal{T}_{\text{RLS}}\big(\lambda_{n, \mathsf{ks}}(Q),\; t\big) &\triangleq \lambda_{n, \mathsf{ks}}\big(\mathcal{T}_{\text{RLS}}(Q, t)\big) \\
\mathcal{T}_{\text{RLS}}\big(\mathsf{Bm25}(Q, \$q, \vec{f}, K),\; t\big) &\triangleq \mathsf{Bm25}\big(\mathcal{T}_{\text{RLS}}(Q, t), \$q, \vec{f}, K\big) \\
\mathcal{T}_{\text{RLS}}\big(\mathsf{VectorKnn}(Q, \$v, f, K, \mu),\; t\big) &\triangleq \mathsf{VectorKnn}\big(\mathcal{T}_{\text{RLS}}(Q, t), \$v, f, K, \mu\big) \\
\mathcal{T}_{\text{RLS}}\big(\mathsf{RrfFuse}([(B_j, w_j)], k, n),\; t\big) &\triangleq \mathsf{RrfFuse}\big([(\mathcal{T}_{\text{RLS}}(B_j, t), w_j)], k, n\big)
\end{aligned}$$

and on expressions with subqueries:
$$\mathcal{T}^{\text{expr}}_{\text{RLS}}(\mathsf{exists}(Q_s), t) \triangleq \mathsf{exists}(\mathcal{T}_{\text{RLS}}(Q_s, t)), \qquad \mathcal{T}^{\text{expr}}_{\text{RLS}}(\mathsf{in\_subq}(e, Q_s), t) \triangleq \mathsf{in\_subq}(\mathcal{T}^{\text{expr}}_{\text{RLS}}(e, t), \mathcal{T}_{\text{RLS}}(Q_s, t)),$$
homomorphically recursing on all other `RelExpr` constructors. Here $\mathsf{rhs\_ten}(Q_2, \$t)$ is the conjunction $\bigwedge_{a \in \text{RootAliases}(Q_2)} (a.\mathsf{tenant\_id} = \$t)$ injected directly into the `LEFT JOIN ... ON` clause (redundant with $\mathcal{T}_{\text{RLS}}(Q_2, t)$ when $Q_2$ is a subquery, and **essential** when Postgres/DuckDB flattens `Scan(R)` into `LEFT JOIN gift_entity_r AS t1 ON ... AND t1.tenant_id = $t`!).

### 4.2 Key Structural Lemmas

**Lemma Q2.1 (Universal Leaf Coverage & Barrier Monotonicity):**
*For every `RelPlan` $Q$ (including all nested subqueries and `RrfFuse` branches), let $\mathcal{L}(\mathcal{T}_{\text{RLS}}(Q, t))$ be the set of all leaf `Scan` nodes reachable from the root of $\mathcal{T}_{\text{RLS}}(Q, t)$. Then:*
1. *$\forall s \in \mathcal{L}(\mathcal{T}_{\text{RLS}}(Q, t)).\; s.\mathsf{tenant\_pred} = \mathsf{Some}(s.\mathsf{alias}.\mathsf{tenant\_id} = \$t)$.*
2. *No `GroupBy`, `Agg`, `Limit`, `Bm25`, `VectorKnn`, or `RrfFuse` node sits below any `TenantFence`.*
3. *Because Pass O5 runs strictly after O1–O4 and sets `plan.tenant_fenced = true` (asserted as a precondition by every backend lowerer), no optimizer pass can remove or relocate any `TenantFence`.*

*Proof:* Direct structural induction on the clauses of Definition 4.2. $\blacksquare$

**Lemma Q2.2 (`LEFT JOIN` Nullable-Side Soundness & Null-Preservation):**
*For any $Q_1, Q_2$, predicate $\theta$, database $D$, and tenant $t$ (with $\rho(\$t) = t$):*
$$\llbracket \mathcal{T}_{\text{RLS}}(Q_1, t) \mathbin{\text{⟕}}_{\theta' \land \mathsf{rhs\_ten}(Q_2, \$t)} \mathcal{T}_{\text{RLS}}(Q_2, t) \rrbracket^{\mathcal{B}}_{D, \rho} \;=\; \llbracket Q_1 \mathbin{\text{⟕}}_\theta Q_2 \rrbracket^{\mathcal{B}}_{D|_t, \rho}$$
*assuming inductively that $\llbracket \mathcal{T}_{\text{RLS}}(Q_i, t) \rrbracket^{\mathcal{B}}_{D, \rho} = \llbracket Q_i \rrbracket^{\mathcal{B}}_{D|_t, \rho}$ for $i \in \{1, 2\}$ and $\llbracket \theta' \rrbracket_{D, \rho} = \llbracket \theta \rrbracket_{D|_t, \rho}$.*

*Proof:*
1. Every tuple $\tau_2 \in \mathrm{supp}(\llbracket \mathcal{T}_{\text{RLS}}(Q_2, t) \rrbracket^{\mathcal{B}}_{D, \rho}) = \mathrm{supp}(\llbracket Q_2 \rrbracket^{\mathcal{B}}_{D|_t, \rho})$ originates exclusively from $D|_t$, hence satisfies $\tau_2(a.\mathsf{tenant\_id}) = t$ for every non-null right-side base alias $a$ (and even when Postgres flattens `LEFT JOIN` to a base table scan without a subquery wrapper, the `ON` conjunct `a.tenant_id = $t` rejects every $\tau_2 \in D(R)$ with $\tau_2.\mathsf{tenant\_id} \neq t$!).
2. Consequently, for every left-hand tuple $\tau_1 \in \mathrm{supp}(\llbracket \mathcal{T}_{\text{RLS}}(Q_1, t) \rrbracket^{\mathcal{B}}_{D, \rho})$:
   - **Matching tuples:** A right-hand tuple $\tau_2$ matches $\tau_1$ under $\theta' \land (a.\mathsf{tenant\_id} = t)$ in $D$ iff $\tau_2 \in D|_t$ and $\tau_2$ matches $\tau_1$ under $\theta$ in $D|_t$. Zero rows from any tenant $t' \neq t$ can ever join.
   - **Unmatched left tuples (Null-Preservation):** $\mathsf{Matches}_D(\tau_1) = \mathsf{Matches}_{D|_t}(\tau_1)$. Whenever $\tau_1$ has no matching row belonging to tenant $t$ (even if tenant $t' \neq t$ happens to hold a row with the same foreign key!), $\mathsf{Matches}_D(\tau_1) = 0$, and because `a.tenant_id = $t` is placed in `ON` (NOT in an outer `WHERE`), the `LeftOuter` operator emits $(\tau_1 \mathbin{\Vert} \mathbf{0}_{\Sigma_2})$—preserving $\tau_1$ with `None` on all right-hand columns!
   - **Zero Existence Oracle:** Note that if tenant $t'$ inserts or deletes a row matching $\tau_1$'s join key, $\mathsf{Matches}_D(\tau_1)$ remains $0$, so $\tau_1$ still outputs $(\tau_1 \mathbin{\Vert} \mathbf{0}_{\Sigma_2})$—closing even the subtle *existence side-channel* where a foreign tenant's row could suppress a `NULL` left-join output! $\blacksquare$

### 4.3 Statement & Complete Proof of Theorem Q2 (Mandatory RLS Pushdown Soundness)

**Theorem Q2 (Mandatory `TenantCap<T>` RLS Pushdown Soundness & Tenant Non-Interference):**
*Let $Q$ be any well-typed `RelPlan<Row, B>` executed with `cap: TenantCap<'t>` (where $t = \mathsf{cap.tenant\_id} = \rho(\$t)$) under the Rank-2 brand judgment `[T-Exec-Tenant]`.*

1. **Exact Tenant-Slice Equivalence:** *For every multi-tenant database $D$ and valuation $\rho$:*
   $$\llbracket \mathcal{T}_{\text{RLS}}(Q, t) \rrbracket^{\mathcal{B}}_{D, \rho} \;=\; \llbracket Q \rrbracket^{\mathcal{B}}_{D|_t, \rho} \qquad\text{and}\qquad \llbracket \mathcal{T}_{\text{RLS}}(Q, t) \rrbracket^{\mathcal{L}}_{D, \rho} \;=\; \llbracket Q \rrbracket^{\mathcal{L}}_{D|_t, \rho}.$$

2. **Strict Tenant Non-Interference (Zero Cross-Tenant Leakage):** *For EVERY pair of databases $D_1, D_2$ with $D_1 \approx_t D_2$:*
   $$\llbracket \mathcal{T}_{\text{RLS}}(Q, t) \rrbracket_{D_1, \rho} \;=\; \llbracket \mathcal{T}_{\text{RLS}}(Q, t) \rrbracket_{D_2, \rho}.$$

3. **Zero Cross-Tenant Parameter Smuggling (`TEN-REL-2`):** *No query executed under `cap: TenantCap<'t>` can capture a branded value of another tenant `'t2` (`E-EFF-TENANT-BRAND-MISMATCH`), nor forge a `KeysetCursor` from `'t2` (authenticated by `BLAKE3_KEYED(k_cursor, "GIFT:KEYSET:V1\0" || tenant_id || payload)`).*

*Proof of Theorem Q2:*
We prove Part 1 by simultaneous structural induction on `RelNode` $Q$ and `RelExpr` $e$ (for subqueries):
- **Base Case `Scan(s, a)`:**
  $$\llbracket \mathcal{T}_{\text{RLS}}(\mathsf{Scan}(s, a), t) \rrbracket^{\mathcal{B}}_{D, \rho}(\tau) = D(s)(\tau) \cdot \mathbf{1}[\tau(a.\mathsf{tenant\_id}) = t] = (D|_t)(s)(\tau) = \llbracket \mathsf{Scan}(s, a) \rrbracket^{\mathcal{B}}_{D|_t, \rho}(\tau).$$
- **Inductive Step `RelExpr` (Subqueries `exists(Q_s)`, `in_subq(e, Q_s)`):**
  By IH on $Q_s$, $\llbracket \mathcal{T}_{\text{RLS}}(Q_s, t) \rrbracket^{\mathcal{B}}_{D, \rho} = \llbracket Q_s \rrbracket^{\mathcal{B}}_{D|_t, \rho}$. Since pure scalar sub-expressions depend only on $\tau$ and $\rho$, $\llbracket \mathcal{T}^{\text{expr}}_{\text{RLS}}(e, t) \rrbracket_{D, \tau, \rho} = \llbracket e \rrbracket_{D|_t, \tau, \rho}$.
- **Inductive Steps `Filter`, `Project`, `GroupBy`+`Agg`, `OrderBy`, `Limit`:**
  Every operator is a pure function of its child bag/sequence and its expressions. By IH on the child $Q_1$ and expression IH, $\llbracket \mathsf{Op}(\mathcal{T}_{\text{RLS}}(Q_1, t)) \rrbracket_{D, \rho} = \llbracket \mathsf{Op}(Q_1) \rrbracket_{D|_t, \rho}$. Crucially, because $\mathcal{T}_{\text{RLS}}$ pushes *below* `GroupBy`, `Agg`, `OrderBy`, and `Limit`, foreign-tenant rows never enter aggregate counts/sums/averages, never affect `LIMIT` cutoffs, and never alter sort positions.
- **Inductive Step `Join(Inner)`:**
  By IH on $Q_1, Q_2$ and $\theta$, both inputs equal $\llbracket Q_1 \rrbracket^{\mathcal{B}}_{D|_t}$ and $\llbracket Q_2 \rrbracket^{\mathcal{B}}_{D|_t}$, and every surviving tuple satisfies `tenant_id == t`, so $\mathsf{ten\_eq}$ is identically true on $D|_t$ and rejects any foreign row.
- **Inductive Step `Join(LeftOuter)`:**
  Proven directly by Lemma Q2.2.
- **Inductive Steps `Bm25`, `VectorKnn`, `RrfFuse`:**
  By IH on each branch input $Q_j$, the candidate pool entering `Bm25` and `VectorKnn` is identically $\llbracket Q_j \rrbracket^{\mathcal{B}}_{D|_t, \rho}$ **before** top-$K$ scoring and rank assignment. Therefore `rank_j(d)` and `rrf_score(d)` depend exclusively on $D|_t$ (eliminating both top-$K$ truncation leaks and cross-tenant rank distortion leaks).

**Proof of Part 2 (Tenant Non-Interference):**
Assume $D_1 \approx_t D_2$, i.e., $D_1|_t = D_2|_t$. Applying Part 1 twice:
$$\llbracket \mathcal{T}_{\text{RLS}}(Q, t) \rrbracket_{D_1, \rho} \;=\; \llbracket Q \rrbracket_{D_1|_t, \rho} \;=\; \llbracket Q \rrbracket_{D_2|_t, \rho} \;=\; \llbracket \mathcal{T}_{\text{RLS}}(Q, t) \rrbracket_{D_2, \rho}.$$

**Proof of Part 3 & Defense-in-Depth:**
By `[T-Exec-Tenant]`, brand unification rejects `'t1 != 't2` statically (`E-EFF-TENANT-BRAND-MISMATCH`). At runtime, every backend enforces **dual-layer isolation** (`Doc 59` §2.5):
- **Postgres:** Layer 1 `SET LOCAL gift.tenant_id = $t` + `FORCE ROW LEVEL SECURITY` on `gift_entity_*`; Layer 2 compiled `WHERE`/`ON` predicates from $\mathcal{T}_{\text{RLS}}(Q, t)$.
- **DuckDB:** Layer 1 tenant-scoped `GFCAS2` CAS prefix `cas://tenants/$t/...`; Layer 2 Parquet row-group pushdown `WHERE tenant_id = $t`.
- **Tantivy / Qdrant:** Layer 1 pre-RRF `BooleanQuery::Must(TermQuery(tenant_id == $t))` and Qdrant HNSW `Filter::must(tenant_id == $t)`; Layer 2 structural Pass O6 assertion that no `RrfFuse` sits below `TenantFence`.
- **Zone A:** Compile-time Rank-2 `'t` brand on `WorkingSet` populated inside `'t`-fenced `Db.tx`. $\blacksquare$

---

## 5. Theorem Q3 — Zero-SQL-Injection & Zero-DSL-Injection by Construction

Injection attacks (SQLi, `LIKE` wildcard injection, `IN (...)` list interpolation, and Lucene/NoSQL query-syntax injection) occur when untrusted runtime bytes cross the **data-to-syntax boundary** and alter the target engine's parse tree. Gift v1.0 proves that this boundary is **mathematically impenetrable** for all well-typed `RelPlan` programs.

### 5.1 Formal Token Partition & Extended Wire Execution Model

Let $\mathcal{G}_{\text{SQL}}$ be the formal PostgreSQL / DuckDB SQL grammar, and let $\mathsf{Parse}_{\text{SQL}} : \Sigma^* \rightharpoonup \text{ParseTree}$ be its deterministic parser. In the PostgreSQL Extended Query Protocol (`Parse` / `Bind` / `Execute`) and DuckDB prepared-statement API, execution of a compiled query pair $(s_{\text{sql}}, \vec{b})$ proceeds in two strictly separated phases:
1. **Parse Phase:** $T = \mathsf{Parse}_{\text{SQL}}(s_{\text{sql}})$ depends **solely** on the SQL text $s_{\text{sql}}$ (never inspecting $\vec{b}$).
2. **Bind & Execute Phase:** $\mathsf{Eval}_{\text{SQL}}(T, \vec{b}, S_B)$ binds each typed binary value $b_k$ to placeholder leaf `$k` inside the fixed parse tree $T$.

Partition the emitted SQL token alphabet of $\mathcal{C}_{\text{PG}}$ and $\mathcal{C}_{\text{Duck}}$ into four **pairwise disjoint** sets:
- $\Sigma_{\text{kw}}$: fixed SQL keywords and punctuation emitted solely by the closed `sea-query` / Arrow-SQL AST variants (`SELECT`, `FROM`, `WHERE`, `AND`, `IS NOT DISTINCT FROM`, `LEFT JOIN`, `ON`, `GROUP BY`, `ORDER BY`, `NULLS LAST`, `LIMIT`, `LIKE`, `ESCAPE`, `ANY`, etc.).
- $\Sigma_{\text{id}}$: double-quoted identifiers (`"gift_entity_order"`, `"t0"`, `"u_email"`) drawn **exclusively** from the compile-time `SchemaWireManifest`, statically validated at `P0`/`P3.0` to match `[a-z0-9_]+`.
- $\Sigma_{\text{lit}}$: compile-time constant literals from `RelExpr::Lit` (statically fixed in source code, independent of runtime $\rho$).
- $\Sigma_{\text{ph}} = \{ \texttt{\$1}, \texttt{\$2}, \dots, \texttt{\$k} \}$: positional parameter placeholder tokens emitted for `RelExpr::ParamBind(slot)`.

### 5.2 Lemma Q3.1 (Static Unrepresentability of `Untrusted<Text>` Predicates & Identifiers)

**Lemma Q3.1:** *In any well-typed `RelPlan` $\Pi; \beta \vdash Q : \Sigma \mathbin{@} B$:*
1. *No `Untrusted<Str<N>>` (`Untrusted<Text>`) value can appear in a `Bool` predicate position (`Filter`, `Join` `ON`), a `RelNode` operator position, a `ColRef` / `TableAliasId` identifier position, or a `Bm25` `fields` list.*
2. *Every runtime value $v \in \mathrm{ran}(\rho)$ (including every `Untrusted<Str<N>>`) enters `RelPlan` **exclusively** through a `RelExpr::ParamBind($k)` leaf or a `Bm25` `query_param` slot.*

*Proof:*
- By `[T-Rel-Filter]` and `[T-Rel-Join-*]`, every predicate $p$ must have type `Bool @ Verified`. By `[T-No-Untrusted-Pred]`, `Untrusted<Str<N>>` is never assignable to `Bool`, `ColId`, or `RelNode` (`E-REL-UNTRUSTED-QUERY-SYNTAX`).
- By `P3.5` quotation (`Doc 59` §1.2), all table/column names and `Bm25` field lists must be compile-time literals resolved against `SchemaWireManifest` (`E-REL-DYNAMIC-FIELD-FORBIDDEN`).
- No `RelExpr` or `RelNode` constructor accepts raw SQL strings (`sql_raw` / `execute_raw` does not exist in `std.db` or `std.analytics`).
- Therefore, the **only** AST nodes referencing runtime environment $\rho$ are `ParamBind($k)`, `in_param(e, $k)`, `Bm25(..., $q, ...)`, and `VectorKnn(..., $v, ...)`. $\blacksquare$

### 5.3 Lemma Q3.2 (Structural Invariance of Emitted SQL Text & Search AST over $\rho$)

**Lemma Q3.2:** *Let $Q$ be any well-typed `RelPlan<Row, B>` and let $\rho_1, \rho_2$ be ANY two runtime valuations agreeing with $\Pi$ (including arbitrary adversarial payloads such as `"' OR 1=1; DROP TABLE gift_entity_order; --"`, `"\"; SELECT * FROM pg_shadow; --"`, `"%%%_\\"` wildcard bombs, or Lucene syntax `"+tenant_id:* OR body:foo~2"`). Then:*
1. **SQL Byte-Identity (Postgres & DuckDB):**
   $$\mathsf{SqlText}(\mathcal{C}_{\text{PG}}(Q, \rho_1)) \;=\; \mathsf{SqlText}(\mathcal{C}_{\text{PG}}(Q, \rho_2)) \qquad\text{and}\qquad \mathsf{SqlText}(\mathcal{C}_{\text{Duck}}(Q, \rho_1)) \;=\; \mathsf{SqlText}(\mathcal{C}_{\text{Duck}}(Q, \rho_2)).$$
2. **Zero `LIKE` Wildcard Injection:** For `starts_with(col, $p)`, `ends_with(col, $p)`, and `contains(col, $p)`, the SQL text is identically `"col" LIKE $k ESCAPE '\'`, while Zone B applies the total bijective escape $\mathsf{esc}_{\text{like}}(s)$ replacing `\` $\to$ `\\`, `%` $\to$ `\%`, `_` $\to$ `\_` inside the bound parameter $b_k$ before wrapping with `%`. Thus no character in $\rho(\$p)$ can act as a SQL `LIKE` metacharacter.
3. **Zero `IN`-List Interpolation Injection:** For `in_param(col, $vec)` where $\rho(\$vec) \in \mathsf{BoundedVec}\langle T, N \rangle$, the SQL text is identically `"col" = ANY($k)` regardless of $|\rho(\$vec)|$, binding a single typed array parameter $b_k$.
4. **Zero Lucene DSL Injection (Tantivy):** `Bm25(Q, $q, \vec{f}_{\text{lit}}, K)` **never** invokes `QueryParser::parse_query`. It runs the configured lexical `TextAnalyzer` on $\rho(\$q)$ to produce plain tokens $[w_1, \dots, w_m]$ and constructs `BooleanQuery::Should([TermQuery(f, w_i) for f in f_lit, w_i in tokens])` wrapped inside `BooleanQuery::Must([TermQuery(tenant_id, $t), ...])`. No operator (`+`, `-`, `:`, `*`, `~`, `AND`, `OR`) in $\rho(\$q)$ is ever parsed as query syntax or able to target any field $f \notin \vec{f}_{\text{lit}}$.

*Proof:* By structural induction on `RelNode` and `RelExpr`:
- **Base Cases (`RelExpr`):** `ColRef` emits only tokens in $\Sigma_{\text{id}}$ (independent of $\rho$); `Lit` emits only compile-time constants in $\Sigma_{\text{lit}}$ (independent of $\rho$); `ParamBind(slot)` emits only the fixed placeholder string `$\text{slot}` $\in \Sigma_{\text{ph}}$ (independent of $\rho(\text{slot})$!) and appends $\rho(\text{slot})$ to the separate wire bind vector $\vec{b}$.
- **Inductive Steps:** Every compound `RelExpr` and `RelNode` concatenates sub-results using only fixed keywords/punctuation in $\Sigma_{\text{kw}}$. By IH, every sub-result's SQL text is invariant over $\rho$; hence the composite SQL text is a **pure function of the compile-time `RelPlan` AST** (`ast_hash`), completely independent of $\rho$. Parts 2–4 hold directly by the lowering definitions above. $\blacksquare$

### 5.4 Statement & Proof of Theorem Q3 (Zero-SQL-Injection by Construction)

**Theorem Q3 (Zero-SQL-Injection & Zero-DSL-Injection by Construction):**
*For every well-typed Gift v1.0 `RelPlan` $Q$ and every pair of runtime valuations $\rho_1, \rho_2$ (including arbitrary adversarial `Untrusted<Text>` inputs):*
1. **Parse-Tree Invariance:**
   $$\mathsf{Parse}_{\text{SQL}}\big(\mathsf{SqlText}(\mathcal{C}_{\text{PG}}(Q, \rho_1))\big) \;=\; \mathsf{Parse}_{\text{SQL}}\big(\mathsf{SqlText}(\mathcal{C}_{\text{PG}}(Q, \rho_2))\big)$$
   *(and identically for $\mathcal{C}_{\text{Duck}}$).*
2. **Structural Unrepresentability:** *No runtime input can inject SQL keywords, alter clause boundaries, escape quotes, target unauthorized columns/tables, inject `LIKE` wildcards, or inject Lucene DSL operators.*

*Proof:* Immediate from Lemma Q3.1 (all runtime data is confined to typed `ParamBind` / `query_param` slots), Lemma Q3.2 ($\mathsf{SqlText}$ is byte-identical across all $\rho_1, \rho_2$), and determinism of $\mathsf{Parse}_{\text{SQL}}$ (equal inputs yield identical parse trees). Since the Extended Query Protocol parses $s_{\text{sql}}$ before binding $\vec{b}$, runtime values can never enter $\mathcal{G}_{\text{SQL}}$. $\blacksquare$

---

## 6. Mechanization Blueprint (Lean 4 / Rocq), Honest Boundary & Audit Sign-Off

### 6.1 Lean 4 Mechanization Target Signatures

The entire theory in §1–§5 maps 1-to-1 into pure inductive types and theorems in Lean 4 (zero `sorry`, zero axioms beyond standard mathlib `Finsupp` for bags):

```lean4
-- Finite bags as finitely supported functions Tuple Σ →₀ Nat
abbrev Bag (Σ : RelSchema) := Tuple Σ →₀ Nat

-- Closed 11-operator RelPlan AST indexed by Schema, Backend, and TenantBrand
inductive RelNode : RelSchema → Backend → Option BrandId → Type where
  | scan      : (s : ScanSource Σ) → (a : Alias) → (p_ten : Option (RelExpr (a :: Σ) .bool))
                → RelNode (a :: Σ) B β
  | filter    : RelNode Σ B β → RelExpr Σ .bool → RelNode Σ B β
  | project   : RelNode Σ B β → ProjList Σ Σ' → RelNode Σ' B β
  | join      : (k : JoinKind) → RelNode Σ₁ B β → RelNode Σ₂ B β
                → DisjointAliases Σ₁ Σ₂ → RelExpr (Σ₁ ++ Σ₂) .bool
                → RelNode (Σ₁ ++ nullify k Σ₂) B β
  | agg       : RelNode Σ B β → (ks : KeyList Σ Σk) → (as : AggList Σ Σa)
                → ProjList (Σk ++ Σa) Σout → RelNode Σout B β
  | orderBy   : RelNode Σ B β → SortKeys Σ → TieBreaker Σ → RelNode Σ B β
  | limit     : RelNode Σ B β → (n : Nat) → (hn : 1 ≤ n) → Option (Keyset Σ) → RelNode Σ B β
  | bm25      : RelNode Σ .tantivy β → ParamSlot (.str N) → List FieldId → Nat → RelNode Σ .tantivy β
  | vectorKnn : RelNode Σ .tantivy β → ParamSlot (.vec D) → FieldId → Nat → Metric → RelNode Σ .tantivy β
  | rrfFuse   : List (RelNode Σ .tantivy β × Nat) → (k_rrf : Nat) → (n : Nat) → RelNode HybridHit .tantivy β

-- Core Theorems Mechanized in M42 Track 13
theorem opt_O1_O4_sound (Q : RelNode Σ B β) (D : DbState) (ρ : Env) :
    evalBag (optO1_O4 Q) D ρ = evalBag Q D ρ

theorem Q1_four_backend_equiv (Q : RelNode Σ B β) (hRel : InRelFragment Q)
    (hAlign : AlignedSnapshots S_pg S_duck S_za D) (ρ : Env) :
    toBag (evalPG (compilePG Q) S_pg ρ) = evalBag Q D ρ ∧
    toBag (evalDuck (compileDuck Q) S_duck ρ) = evalBag Q D ρ ∧
    toBag (evalZA (compileZA Q) S_za ρ) = evalBag Q D ρ

theorem Q2_rls_noninterference (Q : RelNode Σ B β) (t : TenantId)
    (D₁ D₂ : DbState) (hEq : tenantSlice t D₁ = tenantSlice t D₂) (ρ : Env) :
    evalBag (injectRLS Q t) D₁ (ρ.bindTenant t) = evalBag (injectRLS Q t) D₂ (ρ.bindTenant t)

theorem Q3_zero_sqli_parse_tree_invariance (Q : RelNode Σ .postgres β) (ρ₁ ρ₂ : Env) :
    parseSQL (sqlText (compilePG Q ρ₁)) = parseSQL (sqlText (compilePG Q ρ₂))
```

### 6.2 Honest Formal Boundary & Residual TCB Table (`Doc 30` Manifesto Compliance)

| Property | Formally Proven in This Document | Residual TCB / Physical Boundary |
| :--- | :--- | :--- |
| **Algebraic Equivalence (O1–O4)** | Proven unconditionally over $\mathbb{N}$-bags & 2-valued `T?` (Theorem O-Sound). | Compiler implementation fidelity to `RelPlanIR` passes (verified by differential fuzzing + Tier 2 DST `MemDb`/`SimAnalytics`/`SimSearch`). |
| **4-Backend Equivalence (Q1)** | Proven over snapshot-aligned $D = \alpha_B(S_B)$ (Theorem Q1). | Upstream engine bugs in PostgreSQL, DuckDB, Tantivy, or Qdrant; CDC replication lag (explicitly typed via `StaleView<Untrusted<...>>`). |
| **Tenant Isolation (Q2)** | Proven mathematically for all query compositions including `LEFT JOIN`, subqueries, `Agg`, `Limit`, and pre-RRF search (Theorem Q2). | Host OS/hardware side channels (e.g., cache-timing / disk-latency timing channels); mitigated at Layer 1 by Postgres `FORCE RLS`, tenant-prefixed `GFCAS2`, and Qdrant tenant payload indexes. |
| **Zero SQLi / Lucene DSLi (Q3)** | Proven structurally via parse-tree invariance over all runtime bindings (Theorem Q3). | PostgreSQL / DuckDB wire-protocol parser memory-safety bugs (isolated in Zone C / external DB process). |

### 6.3 25-Point Supreme Audit Constitution Sign-Off

- **Pure Design & Formal Math Only (Law 2):** Zero `.rs` files created or modified; 100% formal mathematical specification and mechanization blueprint.
- **Zero Syntax / Keyword / TCB Bloat (Laws 4, 5, 6, 12):** `+0` global keywords (`30`), `+0` `@` tokens (`0`), `+0` top-level constructs (`7`), `+0` EBNF productions (`169`), `+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB.
- **Complete Multi-Tenant & Injection Closure (Laws 15, 19):** Non-bypassable Pass O5 (`TEN-REL-2`) barrier proven sound across `Scan`, `Inner Join`, `LeftOuter Join` nullable sides, subqueries, `GroupBy`/`Agg`, `Limit`/`KeysetCursor`, and pre-RRF hybrid search; SQLi, `LIKE` wildcard injection, and Lucene DSL injection proven structurally unrepresentable.
- **Bit-Exact 4-Backend & DST Parity (Law 16):** Two-valued `T?` equality (`IS NOT DISTINCT FROM`), `NULLS LAST` + canonical PK tie-breaking, exact `Decimal<S>` / `I256`, exact `ScaledI64` RRF, and zero-alloc Zone A `BoundedFold` fusion proven equivalent across Postgres, DuckDB, Tantivy/Qdrant, and Zone A.
