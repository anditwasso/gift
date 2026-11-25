# 59. Engineering Detail: `RelPlan<Row, B>` Query Optimizer, 4-Backend Compilation Contracts & Static Query Lints

> **Status:** Normative Engineering Specification (Milestone 38 — Pure Design Only, Zero Rust Implementation)  
> **Constitutional Authority:** Audited against the Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`), `ADR-010` (Unified `|>` `RelPlan` Algebra), `ADR-034` (`schema.lock` + `spec unique` SQL Materialization), `Doc 14` (Online Schema Evolution), `Doc 18` (`TEN-REL-2` Coherence Lock), `Doc 43` (§3 `RelPlan` Quotation Rules), `Doc 46` (5-Tier `GFIR1` IR Stack), `Doc 50` (Zone A Stack Bounds & SoA `BoundedMap`), and `Doc 52` (`std.db`, `std.search`, `std.analytics` M36 Unified Signatures).  
> **Budget Impact:** **`+0` global keywords** (frozen at 30, Law 6) · **`+0` `@` tokens** (Law 4) · **`+0` top-level constructs** (frozen at 7, Law 5) · **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB** (Law 12) · **Zero `.rs` implementation** (Law 2).

---

## 0. Architectural Overview & Compilation Pipeline

Gift v1.0 compiles **one** zero-string, LL(2)-clean `|>` pipeline syntax (`Query<Row, B>` $\rightarrow$ `RelPlan<Row, B>`) across **four heterogeneous execution backends** without runtime SQL parsing, without an ORM, without dynamic query strings, and without leaking cross-tenant rows or scores:

```text
  Surface .gift Pipeline (|> filter / map / join / group_by / agg / order_by / limit / bm25 / vector_knn / rrf_fuse)
         │
         ▼  P0.5–P1 (L0-HIR): Desugar 1-level `_` -> `$0 => ...`, `|>` -> nested calls
  ┌─────────────────────────────────────────────────────────────────────────────────────────────────┐
  │ P2.0–P2.5 (Type, Effect & Rank-2 Tenant Brand Check):                                           │
  │   • Typecheck Query<Row, B> / GroupedQuery<Key, Row, B> / RelPlan<Row, B>                       │
  │   • Enforce Rank-2 tenant brand 't non-escape (TEN-REL-2, E-EFF-TENANT-BRAND-MISMATCH)          │
  │   • Reject Secret<T> capture/projection (E-SEC-SECRET-IN-RELPLAN)                               │
  └─────────────────────────────────────────────────────────────────────────────────────────────────┘
         │
         ▼  P3.5a (Pure-Predicate Quotation: L0-HIR -> RelPlan Algebraic IR)
  ┌─────────────────────────────────────────────────────────────────────────────────────────────────┐
  │ RelPlan<Row, B> Algebraic IR (Closed 11-Operator RelNode + Closed RelExpr)                      │
  │   • Rejects effectful calls, `var` mutation, unlifted UDFs, dynamic field names, nested aggs    │
  └─────────────────────────────────────────────────────────────────────────────────────────────────┘
         │
         ▼  P3.5b (6-Pass Deterministic Logical Optimizer & Mandatory TEN-REL-2 Barrier)
  ┌─────────────────────────────────────────────────────────────────────────────────────────────────┐
  │ O1: Filter Fusion & CNF Normalization         O4: OrderBy + Limit Top-N / Keyset Synthesis      │
  │ O2: Predicate Pushdown (incl. Pre-RRF)        O5: MANDATORY TEN-REL-2 Tenant Injection Barrier  │
  │ O3: Projection Pruning & Live-Col Masks       O6: Backend Capability & Static Capacity Check    │
  └─────────────────────────────────────────────────────────────────────────────────────────────────┘
         │
         ▼  P3.5c (Static Query Anti-Pattern Linter against CFG + schema.lock)
  ┌─────────────────────────────────────────────────────────────────────────────────────────────────┐
  │ W-QUERY-N-PLUS-ONE  |  W-QUERY-UNBOUNDED-SCAN  |  W-QUERY-MISSING-INDEX                         │
  └──────────────┬────────────────────────┬───────────────────────────┬─────────────────────────────┘
                 │                        │                           │
                 ▼                        ▼                           ▼                             ▼
     [Backend 1: Postgres]    [Backend 2: DuckDB]      [Backend 3: Tantivy/Qdrant]    [Backend 4: Zone A]
     sea-query + sqlx         Arrow/Parquet (GFCAS2)   BM25 + HNSW kNN + ScaledI64    Fused BoundedFold
     100% bound $1..$k        Partition pushdown       Pre-RRF BooleanQuery::Must     M0-ANF (0-alloc)
     RLS + WHERE tenant_id    OlapView<Vec<Row>>       StaleView<Untrusted<Vec<...>>> Stack-bound proven
     MemDb DST parity         SimAnalytics DST parity  SimSearch DST parity           Wall 2 GFC1 v2
```

**Core Design Invariants:**
1. **Target Independence (`Doc 46` Golden Law):** All quotation, logical optimization, `TEN-REL-2` tenant injection, capability checking, and anti-pattern linting complete in **`P3.5` (`L1-CIR` / `GFIR1`)** before any backend code generator runs.
2. **Zero Runtime Query Compilation:** No backend parses SQL, Lucene DSL, or expression strings at runtime. Postgres SQL templates, DuckDB columnar scan plans, Tantivy/Qdrant query builders, and Zone A `BoundedFold` loops are synthesized statically from the normalized `RelPlan` IR.
3. **Zero Wall-2 TCB Expansion:** Backends 1–3 live strictly in Zone B/C (`dist_m2` / `host_rt`). Backend 4 lowers to standard `M0-ANF` `BoundedFold` loops audited by the existing Wall 2 `{syn, sha2}` verifier with **`+0` LOC**.

---

## 1. Exact `RelPlan` Algebraic IR (`RelPlan<Row, B>` & `RelExpr`)

### 1.1 Closed Algebraic Operator Grammar (`RelNode`)

In `L1-CIR` and `GFIR1`, every quoted query pipeline is represented as an immutable, arena-allocated, typed DAG rooted at a `RelPlanId` whose canonical content hash is `ast_hash: U64 = truncate_u64(BLAKE3("GIFT:RELPLAN:V1\0" || canonical_gfcbor1(plan)))`.

```text
RelPlanIR := {
  plan_id:       RelPlanId,
  backend:       BackendTag,                 // Postgres | DuckDb | Tantivy | ZoneABounded
  output_schema: RelSchema,                  // Ordered [(ColId, WireName, TyId, Nullability)]
  tenant_brand:  Option<BrandId>,            // None => brand-polymorphic; Some('t) => bound to 't
  tenant_fenced: Bool,                       // MUST be `true` post-O5 before any lowering (ICE otherwise)
  param_slots:   Vec<ParamSlot>,             // Ordered [$1..$k]: (ParamId, TyId, TaintTag, LocalId)
  root:          RelNodeId,
  nodes:         Arena<RelNodeId, RelNode>,
}
```

The operator set is **strictly closed** to **11 core algebraic nodes** (plus explicit `TenantFence` metadata attached during Pass O5):

```text
RelNode :=
  | Scan {
      source:        ScanSource,             // DesignTable(DesignId, StateFilter) | ParquetRef(LocalId)
                                             // | SearchIndex(IndexNameLit) | BoundedCollection(LocalId, StaticCap)
      alias:         TableAliasId,           // Deterministic `t0`, `t1`, ...
      schema:        RelSchema,
      live_cols:     ColBitSet,              // Populated by Pass O3 (Projection Pruning)
      tenant_pred:   Option<RelExpr>,        // Populated by Pass O5 (TEN-REL-2)
    }
  | Filter {
      input:         RelNodeId,
      predicate:     RelExpr,                // Must have type Bool
      pushed_origin: FilterOrigin,           // UserPredicate | TenantFence | KeysetBound | StateTagNarrow
    }
  | Project {
      input:         RelNodeId,
      projections:   Vec<(ColId, RelExpr)>,  // Non-empty ordered output expressions
      output_schema: RelSchema,
    }
  | Join {
      kind:          JoinKind,               // Inner | LeftOuter
      left:          RelNodeId,
      right:         RelNodeId,
      on_eq:         Vec<(RelExpr, RelExpr)>,// Equi-join key pairs (left_expr == right_expr)
      on_extra:      Option<RelExpr>,        // Non-equi residual predicates (incl. RHS tenant fence on LeftOuter)
      output_schema: RelSchema,
    }
  | GroupBy {
      input:         RelNodeId,
      key_exprs:     Vec<(ColId, RelExpr)>,  // Every key type K: Eq + Ord
      key_schema:    RelSchema,
    }
  | Agg {
      input:         RelNodeId,              // MUST be GroupBy (or whole-table implicit GroupBy([]))
      aggs:          Vec<(ColId, AggExpr)>,  // count / sum / min / max / avg
      post_project:  Vec<(ColId, RelExpr)>,  // Expressions referencing ONLY key_cols ∪ agg_cols
      output_schema: RelSchema,
    }
  | OrderBy {
      input:         RelNodeId,
      keys:          Vec<SortKey>,           // (RelExpr, SortDir: Asc | Desc, NullsOrder: NullsLast)
      tie_breaker:   Option<ColId>,          // Deterministic PK tie-breaker (entity_id ASC) for keyset/DST
    }
  | Limit {
      input:         RelNodeId,
      count:         LimitSpec,              // Static(U32) | Param(ParamId, MaxCap: U32)
      keyset:        Option<KeysetSpec>,     // (CursorParamId, KeyCols, LookaheadPlusOne: Bool)
    }
  | Bm25 {
      input:         RelNodeId,              // Scan(SearchIndex) optionally wrapped by pre-filter Filter nodes
      query_param:   ParamId,                // Typed Untrusted<Str<512>> or Str<512>
      fields:        Vec<SchemaFieldId>,     // Compile-time literal field list verified against index schema
      top_k:         LimitSpec,              // Pre-fusion candidate cap (default: min(2*limit, [limits.search].max_k))
    }
  | VectorKnn {
      input:         RelNodeId,              // Scan(SearchIndex) optionally wrapped by pre-filter Filter nodes
      vector_param:  ParamId,                // Typed BoundedVec<F32, D>
      vector_field:  SchemaFieldId,          // Indexed dense vector column
      k:             U32,                    // Bounded by [limits.search].max_knn_k
      metric:        DistanceMetric,         // Cosine | DotProduct | L2 (from index schema)
    }
  | RrfFuse {
      branches:      Vec<(RelNodeId, U32)>,  // (Bm25 | VectorKnn branch, integer weight w_r >= 1)
      rrf_k:         U32,                    // Default 60 (must satisfy rrf_k >= 1)
      limit:         LimitSpec,
      tie_break:     CanonicalTieBreak,      // Fixed: (rrf_score DESC, doc_id ASC)
    }
```

#### Schema Propagation & Well-Formedness Invariants
Every `RelNode` satisfies static structural typing judgments checked in `P3.5`:

| Rule | Judgment | Invariant |
| :--- | :--- | :--- |
| **`[REL-WF-FILTER]`** | $\Gamma \vdash \text{Filter}(n, p) : \text{Schema}(n)$ | $\text{fv}(p) \subseteq \text{Cols}(\text{Schema}(n))$ and $\Gamma, \text{Schema}(n) \vdash p : \text{Bool}$ |
| **`[REL-WF-JOIN]`** | $\Gamma \vdash \text{Join}(k, l, r, \vec{e}) : \text{Schema}(l) \mathbin{\Vert} \text{Nullify}_k(\text{Schema}(r))$ | $\text{Aliases}(l) \cap \text{Aliases}(r) = \emptyset$; for `LeftOuter`, all right-hand columns become `Option<T>` |
| **`[REL-WF-AGG]`** | $\Gamma \vdash \text{Agg}(\text{GroupBy}(n, \vec{k}), \vec{a}, \vec{p}) : \text{Schema}(\vec{p})$ | $\text{fv}(\vec{p}) \subseteq \text{Cols}(\vec{k}) \cup \text{Cols}(\vec{a})$; no nested `AggExpr` inside `AggExpr` (`E-REL-NESTED-AGGREGATE`) |
| **`[REL-WF-RRF]`** | $\Gamma \vdash \text{RrfFuse}(\vec{b}, k, L) : \text{HybridHit}\langle\text{Id}\rangle$ | $|\vec{b}| \ge 2$, all branches share the same `SearchIndex`, `rrf_k >= 1`, and **every** branch leaf carries an identical `TenantFence($ambient_tenant)` |

---

### 1.2 Closed Expression Grammar (`RelExpr`) & `P3.5` Quotation Algorithm

Every lambda passed to `filter`, `map`, `join`, `group_by`, `agg`, or `order_by` is **quoted** by `quote_lambda(hir_fn, row_schema, env)` into the closed `RelExpr` AST:

```text
RelExpr :=
  | ColRef { alias: TableAliasId, col: ColId, ty: TyId }
  | ParamBind { slot: ParamId, ty: TyId, taint: TaintTag }       // Captured immutable outer scalar ($1..$k)
  | Lit { val: RelLit, ty: TyId }                                // Bool | I64 | U64 | Decimal(i128, scale) | Str | EnumTag(i16) | Null
  | UnaryOp { op: RelUnaryOp, expr: Box<RelExpr>, ty: TyId }     // Not | Neg | IsNull | IsNotNull
  | BinOp { op: RelBinOp, lhs: Box<RelExpr>, rhs: Box<RelExpr>, ty: TyId }
                                                                 // Eq | Ne | Lt | Le | Gt | Ge | And | Or | Add | Sub | Mul | Div | Rem
  | InList { expr: Box<RelExpr>, items: Vec<RelExpr> }           // Lowered from `is .A | .B` or `in $bounded_list`
  | Coalesce { expr: Box<RelExpr>, fallback: Box<RelExpr>, ty: TyId } // Lowered from `expr ?? fallback`
  | ScalarIntrinsic { op: RelIntrinsic, args: Vec<RelExpr>, ty: TyId }
                                                                 // Lower | Upper | Len | StartsWith | EndsWith | Contains | Abs | DateTrunc

AggExpr :=
  | CountAll
  | CountNonNull(RelExpr)
  | Sum(RelExpr)                                                 // Preserves Decimal<S> / Money<C> / Qty<D, S>
  | Min(RelExpr)
  | Max(RelExpr)
  | Avg(RelExpr)                                                 // Exact fixed-scale or F64 per std.analytics/std.db rules
```

#### `P3.5` Quotation Algorithm (`quote_lambda`)
1. **Desugared Entry:** By `P3.5`, 1-level `_` placeholders have already been desugared at `P0.5` (`Doc 43` §1.2) into explicit single-parameter lambdas `$0 => body`.
2. **Recursive Structural Translation:** `quote_lambda` walks `body` in `L0-HIR` with the lambda parameter bound to `TableAliasId`:
   - Field projection `param.f` $\rightarrow$ `ColRef(alias, col(f))` (checking `!is_secret(f)` $\rightarrow$ `E-SEC-SECRET-IN-RELPLAN`).
   - Outer immutable binding `x` $\rightarrow$ verifies `x: Codec + RelScalar`, `!is_secret(x)`, and brand-compatibility (`TEN-REL-2`); allocates deterministic `ParamBind($k)` in `param_slots` (deduplicating identical `LocalId`s to reuse the same `$k`).
   - Single-expression non-recursive pure helper `f(args)` annotated as pure (`with []`, no loops, no recursion, body expressible in `RelExpr`) $\rightarrow$ **hygienically inlined** into `RelExpr`; any non-inlinable UDF fails with **`E-REL-UNLIFTED-UDF`**.
   - Any effectful call (`Clock.now()`, `Db.*`, `fail`, `?`) $\rightarrow$ **`E-REL-IMPURE-PREDICATE`**.
   - Any `var` mutation $\rightarrow$ **`E-REL-MUTATION-FORBIDDEN`** (or **`E-SYN-VAR-IN-PLACEHOLDER`** at `P0.5`).
   - Any dynamic field name (non-literal in `bm25(..., fields: [...])`) $\rightarrow$ **`E-REL-DYNAMIC-FIELD-FORBIDDEN`**.
   - Any `Untrusted<T>` used outside a `ParamBind` value slot or `bm25` literal term text $\rightarrow$ **`E-REL-UNTRUSTED-QUERY-SYNTAX`**.

---

### 1.3 `GroupedQuery<Key, Row, B>` Type-Level `GROUP BY` Soundness

In SQL, selecting a non-aggregated, non-grouped column causes runtime database errors (Postgres `42803`) or silent nondeterminism (MySQL). Gift makes this class of bug **unrepresentable by construction**:

1. `group_by(q: Query<Row, B>, key_fn: fn(Row) -> Key)` returns `GroupedQuery<Key, Row, B>`.
2. `GroupedQuery<Key, Row, B>` has **no** `filter`, `map`, `order_by`, or `all` methods—its **sole** continuation is `agg(gq, (key, grp) => Out) -> Query<Out, B>`.
3. Inside `agg`, `key` has type `Key` (resolved to `GroupBy.key_exprs`), while `grp` is a zero-sized **capability token** (`GroupAggHandle<Row>`) exposing only `.count()`, `.sum(fn(Row) -> N)`, `.min(fn(Row) -> T)`, `.max(fn(Row) -> T)`, and `.avg(fn(Row) -> N)`.
4. Attempting to access a raw field of `Row` directly on `grp` or outside an aggregate combinator fails typechecking at `P2.0` / `P3.5` with **`E-QRY-UNGROUPED-FIELD`**.
5. Calling an aggregate combinator inside another aggregate's projection (`grp.sum(r => grp.count())`) fails at `P3.5` with **`E-REL-NESTED-AGGREGATE`**.

---

### 1.4 Rank-2 Tenant Brand `'t` & Brand-Polymorphic Fragments

Per `Doc 18` Lock `TEN-REL-2`:
- A query fragment `fn active_orders<B: RelationalBackend>() -> Query<Order, B>` captures no `'t`-branded values; its `tenant_brand` is `None` (**brand-polymorphic**) and can be reused across any tenant scope.
- If a query captures a `'t1`-branded entity ID or value (e.g., `Order.query() |> filter(_.parent_id == my_order.id)` where `my_order: Branded<'t1, Order>`), its type is inferred as `Query<'t1, Order, B>` (`tenant_brand = Some('t1)`).
- Executing `plan` inside a `with Auth.authenticate(...)` or `with Tenant.impersonate(...)` block carrying ambient brand `'t2` requires unification `'t1 == 't2` (or `tenant_brand == None`, which binds to `'t2`). Any mismatch fails statically at `P2.0` with **`E-EFF-TENANT-BRAND-MISMATCH`**.

---

## 2. Deterministic Logical Optimization Passes & Mandatory `TEN-REL-2` Injection

Pass `P3.5b` executes **six deterministic, terminating passes** in strict canonical order over `RelPlanIR`. Because Gift's incremental compiler (`GFI1 v2`, `Doc 48`) requires bit-for-bit reproducible output, every pass traverses nodes in canonical post-order / pre-order by `RelNodeId` with zero hash-map iteration nondeterminism.

### 2.1 Pass O1 — Filter Fusion & CNF Normalization

1. **Adjacent Filter Fusion:**
   $$\sigma_{p_2}(\sigma_{p_1}(R)) \;\longrightarrow\; \sigma_{p_1 \land p_2}(R)$$
2. **Conjunctive Normal Form (CNF) Splitting:** Top-level `&&` conjunctions are flattened into a canonical list of conjuncts `[c_1, c_2, ..., c_m]` (deduplicated by structural `RelExpr` equality, ordered by `(origin, ast_hash)`).
3. **Constant & Enum-Tag Folding:**
   - `x && true -> x`, `x && false -> false`, `!(!x) -> x`.
   - Typestate / sum-type disjunctions `r.state is .Paid | .Shipped` rewrite to `InList(ColRef(state_tag), [Lit(tag_Paid), Lit(tag_Shipped)])`, enabling B-Tree index scans in Postgres and fast-field term sets in Tantivy.
   - `D.load<Paid>` or `Order<Paid>.query()` injects a `StateTagNarrow` filter `state_tag == Lit(tag_Paid)` directly above the `Scan`.

### 2.2 Pass O2 — Predicate Pushdown (Including Pre-RRF Pushdown)

Each CNF conjunct $c$ is pushed as close to the leaf `Scan` as semantically valid:

| Operator Boundary | Pushdown Rewrite Rule | Soundness Side-Condition |
| :--- | :--- | :--- |
| **`Filter` over `Project`** | $\sigma_c(\pi_{\vec{e}}(R)) \to \pi_{\vec{e}}(\sigma_{c[\vec{e}/\vec{a}]}(R))$ | All columns referenced in $c$ map to pure `RelExpr`s in $\vec{e}$ (never across non-invertible `Agg` outputs). |
| **`Filter` over `Inner Join`** | $\sigma_c(L \bowtie_\theta R) \to \sigma_{c_L}(L) \bowtie_{\theta \land c_{LR}} \sigma_{c_R}(R)$ | $c_L$ references only $\text{Cols}(L)$; $c_R$ references only $\text{Cols}(R)$; $c_{LR}$ references both and folds into `on_eq`/`on_extra`. |
| **`Filter` over `LeftOuter Join`** | $\sigma_c(L \mathbin{\text{⟕}}_\theta R) \to \sigma_{c_L}(L) \mathbin{\text{⟕}}_\theta R$ (with $c_R, c_{LR}$ kept **above** join) | Only $c_L$ (referencing $\text{Cols}(L)$) pushes to $L$. Pushing a user filter $c_R$ into `ON` or below $R$ would change NULL-preservation semantics! *(Contrast with `TEN-REL-2` below.)* |
| **`Filter` over `GroupBy`+`Agg`** | $\sigma_c(\text{Agg}(\text{GroupBy}_{\vec{k}}(R))) \to \text{Agg}(\text{GroupBy}_{\vec{k}}(\sigma_{c_{\vec{k}}}(R)))$ | $c_{\vec{k}}$ references **only** grouping keys $\vec{k}$ (non-key aggregate filters remain as SQL `HAVING` above `Agg`). |
| **`Filter` over `OrderBy` / `Limit`** | Push through `OrderBy`; **NEVER** push through `Limit` | Pushing $\sigma_c$ below `Limit(n)` would alter which $n$ rows are selected. |
| **`Filter` over `RrfFuse` (`Bm25`, `VectorKnn`)** | $\sigma_c(\text{RrfFuse}(B_1, B_2)) \to \text{RrfFuse}(\sigma_c(B_1), \sigma_c(B_2))$ | **Mandatory Pre-RRF Pushdown:** Any filter on fast-field/payload attributes (e.g., `status == .Open`, `created_at >= $cutoff`) is cloned into **both** the `Bm25` and `VectorKnn` branches *before* top-$K$ candidate collection and RRF scoring. |

### 2.3 Pass O3 — Projection Pruning & Live-Column Bitset Propagation

Pass O3 runs a top-down liveness pass computing `LiveCols(n)` for every node:
1. Root `Project` (or terminal output schema) seeds `LiveCols(root)`.
2. Each node propagates `LiveCols(child) = (LiveCols(node) \ DefinedBy(node)) ∪ ReferencedBy(node)`.
3. **Materialized-Column Fast Path (Postgres):** For a `design` table `gift_entity_<d>`, if every column in `Scan.live_cols` is a materialized SQL column (`entity_id`, `tenant_id`, `state_tag`, `version`, `updated_at`, `u_*`, `idx_*`), Pass O3 sets `decode_state_cbor = false` on the `Scan` node—completely eliminating `state_cbor` disk fetch and CBOR deserialization!
4. **Columnar Read Mask (DuckDB / Parquet):** `Scan.live_cols` maps 1:1 to the Parquet column-chunk projection list passed to `CasStreamReader::open_at`, reading only required column chunks from `GFCAS2` over the network/disk.
5. **Zone A Deforestation:** Unused fields in `BoundedVec<Row, N>` are never copied into intermediate registers.

### 2.4 Pass O4 — `OrderBy` + `Limit` Top-N Fusion & Keyset Synthesis

1. **Top-N Fusion:** `Limit(OrderBy(R, keys), n)` is annotated as `TopN(keys, n)`:
   - Postgres emits `ORDER BY ... LIMIT $n` (enabling heap-bounded Top-N sort).
   - Tantivy lowers directly to `TopDocs::with_limit(n)`.
   - Zone A `BoundedVec` lowers to an $O(N \log k)$ bounded partial-selection / min-heap insertion when $k \ll N$, avoiding full sort.
2. **Deterministic Tie-Breaker Injection:** Whenever `OrderBy` is paired with `KeysetCursor<K>` (or compiled under DST `MemDb`), Pass O4 checks whether `keys` already ends with a unique column (`entity_id` or a `spec unique` column). If not, it appends `(entity_id, Asc)` as `tie_breaker`, guaranteeing strict total order across equal sort keys and zero skipped/duplicated rows across keyset pages.

### 2.5 Pass O5 — Mandatory Compile-Time Tenant-Isolation Injection (`TEN-REL-2`)

Pass O5 is a **non-bypassable security barrier** that executes **after** O1–O4 so no algebraic rewrite can ever hoist, elide, or weaken a tenant predicate.

#### Formal Barrier Invariant (`TEN-REL-2-INV`)
Let $\mathcal{L}(P)$ be the set of all leaf `Scan` nodes in `RelPlanIR` $P$, and let `$ambient_tenant` be the runtime `TenantId` bound to the ambient Rank-2 brand `'t` from `with Tenant` at the execution terminal. Pass O5 transforms $P$ into $P'$ such that:
1. **Universal Leaf Coverage:** Every leaf $s \in \mathcal{L}(P')$ satisfies `s.tenant_pred == Some(ColRef(s.alias, tenant_id) == ParamBind($ambient_tenant))`.
2. **Left-Outer Join Preservation:** For every `Join(LeftOuter, L, R, on_eq, on_extra)`:
   - $L$'s leaf carries `L.tenant_id == $ambient_tenant` in `WHERE`.
   - $R$'s tenant predicate `R.tenant_id == $ambient_tenant` is injected directly into `on_extra` (the `LEFT JOIN ... ON` clause) **and** on $R$'s scan leaf when $R$ is a subquery/Parquet scan. This guarantees both (a) zero cross-tenant rows from $R$ can ever join, and (b) unmatched left-hand rows for `$ambient_tenant` are preserved as `NULL` rather than dropped!
3. **Hybrid Search Pre-RRF Enforcement:** For every `RrfFuse(B_1, B_2, ...)`, Pass O5 walks into **every** branch (`Bm25` and `VectorKnn`) and attaches `TenantFence($ambient_tenant)` to each branch's `Scan` leaf, verifying structurally that no `RrfFuse`, `GroupBy`, `Agg`, or `Limit` sits below a `TenantFence`.
4. **Compiler-Internal Guard (`tenant_fenced` Bit):** Pass O5 sets `plan.tenant_fenced = true`. Every backend lowerer asserts `plan.tenant_fenced == true` as its first precondition; a missing fence is an unrecoverable compiler invariant trap (never silently emits an unfenced query).

#### Exact 4-Backend `TEN-REL-2` Enforcement Summary

| Backend | Layer 1 (Engine-Native Isolation) | Layer 2 (Compiled Query Predicate) | Defense-in-Depth Property |
| :--- | :--- | :--- | :--- |
| **1. Postgres (`std.db`)** | `SET LOCAL gift.tenant_id = $ambient_tenant` enforcing `FORCE ROW LEVEL SECURITY` on `gift_entity_*` | Explicit `WHERE t0.tenant_id = $ambient_tenant` on every `FROM` table + `AND t1.tenant_id = $ambient_tenant` in every `JOIN ... ON` | Dual enforcement: even a misconfigured DB role with `BYPASSRLS` cannot bypass Layer 2; even a planner bug cannot bypass Layer 1. |
| **2. DuckDB (`std.analytics`)** | Tenant-scoped `GFCAS2` CAS manifest prefix (`cas://<cluster>/tenants/<tenant_id>/...`) + Hive partition pruning (`tenant_id=$t`) | Explicit leaf filter `WHERE tenant_id = $ambient_tenant` pushed into Parquet row-group statistics | Zero cross-tenant Parquet files opened; row-group min/max pruning skips non-matching stripes in $O(1)$. |
| **3. Tantivy / Qdrant (`std.search`)** | Tantivy: `BooleanQuery::Must(TermQuery(tenant_id == $t))` pushed into BM25 inverted index; Qdrant: HNSW `Filter::must(tenant_id == $t)` pre-filter | Identical `TenantFence` on **all** `RrfFuse` branches *before* top-$K$ scoring and RRF fusion | Eliminates cross-tenant document leaks, top-$K$ truncation attacks, and rank/score interference. |
| **4. Zone A (`BoundedVec`/`BoundedMap`)** | Compile-time Rank-2 `'t` brand on caller's `WorkingSet` / stack slice | Zero runtime overhead (`WorkingSet` already populated inside `'t`-fenced `Db.tx`) | Pure in-memory `#![no_std]` execution; zero external I/O. |

### 2.6 Pass O6 — Backend Capability & Static Capacity Verification

Pass O6 validates every surviving `RelNode` against the concrete or trait-bounded backend `B`:
- Unsupported operator for `B` (e.g., `Bm25` on `Postgres`, `Join` on `Tantivy`) $\rightarrow$ **`E-REL-UNSUPPORTED-BACKEND-OP`**.
- On `ZoneABounded`, verifies that every `Scan`, `Join` ($N_L \cdot N_R \le N_{\text{out}}$), `GroupBy` (`BoundedMap<K, Acc, N>`), and `OrderBy` has a statically known capacity `N` within the Zone A 16 KiB stack budget (`Doc 50` §6).

---

## 3. 4-Backend Exact Compilation Contracts

### 3.1 Backend 1: Postgres (`sqlx` / `sea-query`)

#### A. Operator-to-`sea-query` Lowering Table

Every Postgres `RelPlan` lowers deterministically into a static `sea_query::SelectStatement` (built at `P3.5` / emitted as static Rust-0 `sea-query` AST constructors with `PostgresQueryBuilder`) paired with a typed `sqlx::Arguments` bind vector:

| `RelNode` | Postgres / `sea-query` Lowering | Notes |
| :--- | :--- | :--- |
| `Scan(DesignTable(D))` | `FROM gift_entity_<d> AS t0` | Adds `AND t0.state_tag = $tag` if narrowed (`Order<Paid>`). Selects only `live_cols` (omitting `state_cbor` when all live fields are materialized). |
| `Filter(p)` | `WHERE <lower_expr(p)>` | Always conjoined with `t0.tenant_id = $ambient_tenant` (`TEN-REL-2`). |
| `Project(cols)` | `SELECT <expr_1> AS c0, ...` | Materialized columns (`u_*`, `idx_*`, `state_tag`, `entity_id`, `version`, `updated_at`) read natively; non-materialized fields decoded via `GFCBOR1` in Zone B after fetch (only when `decode_state_cbor == true`). |
| `Join(Inner \| LeftOuter)` | `INNER JOIN` / `LEFT JOIN gift_entity_<r> AS t1 ON <eq> AND t1.tenant_id = $ambient_tenant` | `TEN-REL-2` right-hand fence placed in `ON` clause for `LeftOuter`. |
| `GroupBy(keys)` + `Agg(aggs)` | `GROUP BY <keys>` + `COUNT(*)`, `SUM(...)`, `MIN(...)`, `MAX(...)`, `AVG(...)` | `Decimal<S>` / `Money<C>` columns use `NUMERIC(38, S)` (or scaled `BIGINT`) preserving exact fixed-point arithmetic without IEEE-754 float drift. |
| `OrderBy(keys, tie)` | `ORDER BY <k1> ASC/DESC NULLS LAST, ..., t0.entity_id ASC` | Deterministic `NULLS LAST` + PK tie-breaker matches `MemDb` DST order bit-for-bit. |
| `Limit(n)` | `LIMIT $n` | `OFFSET` is **structurally absent** from `RelNode` and `sea-query` lowering (`E-DB-UNBOUNDED-QUERY`). |

#### B. 100% Bound-Parameter SQL Generation & Mathematical Proof of Zero SQL Injection

**Theorem 3.1 (Structural Immunity to SQL Injection in Postgres Lowering):**
*Let $P$ be any well-typed `RelPlan<Row, Postgres>` containing arbitrary runtime values $\vec{v} = (v_1, \dots, v_k)$, including adversarial `Untrusted<Str<N>>` strings (e.g., `"' OR 1=1; DROP TABLE gift_entity_order; --"`). Then the generated PostgreSQL wire execution $(\text{SQL}(P), \text{Bind}(\vec{v}))$ cannot alter the parse tree of $\text{SQL}(P)$ for any choice of $\vec{v}$.*

**Proof (by Structural Induction on `RelNode` and `RelExpr`):**
1. **Disjoint Alphabets:** Partition the SQL generator's output tokens into:
   - $\Sigma_{\text{kw}}$: fixed SQL keywords emitted solely by the closed `sea-query` AST variants (`SELECT`, `FROM`, `WHERE`, `AND`, `INNER JOIN`, `GROUP BY`, `ORDER BY`, `LIMIT`, etc.).
   - $\Sigma_{\text{id}}$: double-quoted SQL identifiers (`"gift_entity_order"`, `"t0"`, `"idx_status"`) derived **exclusively** from the compile-time `SchemaWireManifest` (`DesignId`, `TableAliasId`, `ColId`), validated at `P0`/`P3.0` to match `[a-z0-9_]+` and escaped by `sea-query`'s `PostgresQueryBuilder`. By `E-REL-DYNAMIC-FIELD-FORBIDDEN`, $\Sigma_{\text{id}}$ has zero functional dependence on runtime inputs $\vec{v}$.
   - $\Sigma_{\text{lit}}$: compile-time constant literals from `RelExpr::Lit` (integers, booleans, enum `SMALLINT` tags) embedded only when statically constant in source code.
   - $\Sigma_{\text{ph}}$: positional placeholders `$1, $2, ..., $k` emitted for every `RelExpr::ParamBind(slot)`.
2. **Base Cases (`RelExpr`):**
   - `ColRef` emits only tokens in $\Sigma_{\text{id}}$.
   - `Lit` emits only compile-time constants in $\Sigma_{\text{lit}}$ (independent of $\vec{v}$).
   - `ParamBind(slot)` emits **only** the placeholder `$slot` $\in \Sigma_{\text{ph}}$ into $\text{SQL}(P)$ and pushes the typed binary value $v_{\text{slot}}$ into the separate PostgreSQL Extended Query Protocol `Bind` message (`sqlx::PgArguments`).
3. **Inductive Steps (`UnaryOp`, `BinOp`, `InList`, `Coalesce`, `ScalarIntrinsic`, `RelNode`):**
   - Every compound node combines sub-expressions solely using fixed grammar productions from $\Sigma_{\text{kw}}$.
   - String matching intrinsics (`starts_with(col, $p)`, `ends_with(col, $p)`, `contains(col, $p)`) escape SQL `LIKE` wildcards (`\`, `%`, `_`) inside the bound parameter value in Zone B (`escape_like_pattern($p)`) and emit `col LIKE $p ESCAPE '\'`—never concatenating `$p` into SQL text.
   - `InList` with a runtime `BoundedVec<T, N>` binds a single typed Postgres array parameter `col = ANY($p)` rather than interpolating N values.
4. **Conclusion:** $\text{SQL}(P)$ is a **pure function of the compile-time AST** (`ast_hash`), completely invariant over all runtime values $\vec{v}$. PostgreSQL parses and plans $\text{SQL}(P)$ during the `Parse` phase before `Bind` values are ever inspected; therefore runtime data can never enter the SQL grammar. $\blacksquare$

#### C. `spec unique` & `[storage.<D>.indexes]` $\rightarrow$ `CREATE UNIQUE INDEX` DDL Synthesis

Per `ADR-034` and `Doc 14` §4, persistent `design` tables store canonical `state_cbor BYTEA` alongside **compiler-materialized native SQL columns** for every `spec unique` clause and every `gift.toml [storage.<D>.indexes]` entry:

1. **Column Materialization Rules:**
   - A `spec unique` declaration inside `design D` (e.g., `spec { unique(email) }` or composite `spec { unique(external_ref, currency) }`) materializes typed columns `u_<wire_name>` (`NOT NULL` unless `Option<T>`).
   - A `[storage.<D>.indexes]` entry materializes `idx_<wire_name>` (reusing `u_<wire_name>` if already materialized by `spec unique`, or native `entity_id` / `state_tag` / `updated_at` if built-in).
   - Every `INSERT` and `UPDATE` generated by `SqlxAdapter` (`step` / `step_slice`) atomically writes both `state_cbor` and all materialized `u_*` / `idx_*` columns in the **same SQL statement**, eliminating cache/index staleness.
2. **Exact `CREATE UNIQUE INDEX` DDL Synthesis (`gift migrate plan`):**
   - Every unique index is **automatically tenant-scoped** by prepending `tenant_id` (`TEN-REL-2`), preventing Tenant A's unique key (e.g., `invoice_number = "INV-001"`) from colliding with Tenant B's:
     ```sql
     -- Synthesized from: design Invoice { spec { unique(invoice_number) } }
     CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS
       idx_u_invoice_invoice_number
       ON gift_entity_invoice (tenant_id, u_invoice_number);

     -- Synthesized for Option<T> unique field (partial unique index, NULLs non-colliding):
     CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS
       idx_u_customer_external_id
       ON gift_entity_customer (tenant_id, u_external_id)
       WHERE u_external_id IS NOT NULL;
     ```
   - Every synthesized index is recorded in `schema.lock` under `[design.<D>.indexes]` with its exact column list, uniqueness flag, and partial predicate, enabling `P3.5c` `W-QUERY-MISSING-INDEX` verification.
   - A Postgres `23505` (`unique_violation`) at runtime maps deterministically to `DbErr.UniqueViolation(constraint_name)`.

#### D. Keyset-Pagination Lowering (`KeysetCursor<K>` $\rightarrow$ `KeysetPage<Row>`)

OFFSET pagination degrades to $O(\text{offset} + \text{limit})$ full scans and skips/duplicates rows under concurrent writes. Gift's `std.db` bans `OFFSET` and lowers `Db.exec_keyset(plan, cursor)` directly to **index-only keyset seeking**:

1. **Precondition:** `plan` MUST end with `OrderBy([(k_1, dir_1), ..., (k_m, dir_m)], tie_breaker: entity_id ASC)`.
2. **Cursor Verification (Zone B):** `cursor.after_key` is a base64url token wrapping `GFCBOR1(plan_ast_hash, k_1..k_m, entity_id)` authenticated with `BLAKE3_KEYED(k_cursor, "GIFT:KEYSET:V1\0" || tenant_id || payload)`. Tampered, cross-tenant, or cross-query cursors are rejected before touching Postgres (`DbErr.RowLevelSecurityViolation` / invalid cursor).
3. **Tuple-Comparison Lowering (Uniform Direction):**
   - For `ORDER BY k1 ASC, entity_id ASC`:
     ```sql
     AND (t0.idx_k1, t0.entity_id) > ($cursor_k1, $cursor_entity_id)
     ORDER BY t0.idx_k1 ASC NULLS LAST, t0.entity_id ASC
     LIMIT ($limit + 1)
     ```
   - For mixed directions (e.g., `k1 DESC, entity_id ASC`), `P3.5` lowers to the lexicographic disjunction that Postgres B-Tree indexes can still seek cleanly:
     ```sql
     AND (t0.idx_k1 < $cursor_k1 OR (t0.idx_k1 = $cursor_k1 AND t0.entity_id > $cursor_entity_id))
     ORDER BY t0.idx_k1 DESC NULLS LAST, t0.entity_id ASC
     LIMIT ($limit + 1)
     ```
4. **Lookahead & `has_more` Synthesis:** Fetching `limit + 1` rows determines `has_more = (rows.len() > limit)` in a single round-trip without a second `COUNT(*)` query; if `has_more`, the `(limit + 1)`-th row is popped and the `limit`-th row's `(k_1..k_m, entity_id)` is signed into `next_cursor: Some(...)`.
5. **Tier 2 DST Parity (`MemDb`):** `MemDb` executes the exact same `RelPlanIR` using deterministic `BTreeMap` key ordering, identical `NULLS LAST` comparison, and identical `limit + 1` keyset slicing in `< 1 ms`.

---

### 3.2 Backend 2: DuckDB (OLAP / Arrow / Parquet over `GFCAS2`)

#### A. Vectorized Columnar Scan & Rollup Lowering

DuckDB executes analytical `RelPlan<Row, DuckDb>` queries inside Zone C `gift-host-rt` (behind `gift_host_firewall`: `catch_unwind` + `QuarantineGuard` + `TenantQuota`) directly over immutable `GFCAS2` Parquet snapshots without loading OLTP Postgres:

1. **Tenant-Scoped `GFCAS2` Partition & Column Pruning:**
   - Pass O5 binds `$ambient_tenant` to resolve the tenant's immutable Parquet manifest path (`cas://tenants/$t/<dataset>/<snapshot_lsn>/*.parquet`) via `CasStreamReader::open_at` in $O(1)$ host RAM (streaming byte ranges on demand).
   - Pass O3's `Scan.live_cols` emits a strict columnar `SELECT` projection so DuckDB reads **only** the Parquet column chunks needed by `Filter`, `GroupBy`, `Agg`, and `Project`.
   - Pass O2's pushed predicates (`WHERE tenant_id = $t AND created_at >= $cutoff AND status_tag IN (1, 2)`) lower into DuckDB's Parquet row-group min/max & bloom-filter skip list, skipping non-matching row groups without decompression.
2. **Vectorized Execution & Bound-Parameter Safety:**
   - Every `ParamBind($k)` binds as a typed `duckdb::types::Value` via DuckDB prepared statements (same zero-injection proof as Theorem 3.1).
   - `GroupBy` + `Agg` lowers to DuckDB's vectorized hash-aggregation pipeline over Arrow `RecordBatch`es (2048-row vectors), preserving exact fixed-point `DECIMAL(38, S)` for `Decimal<S>` / `Money<C>` columns.
   - Resource safety: DuckDB's per-query memory limit (`SET memory_limit = ...`) and thread cap are configured from `gift.toml [limits.analytics]`; exceeding the budget aborts cleanly with `AnalyticsErr.MemoryBudgetExceeded(ByteSize)`.

#### B. Mandatory `StaleView<Untrusted<...>>` (`OlapView<Vec<Row>>`) Return Wrapping

Because OLAP Parquet snapshots lag behind live Postgres `Db.Tx` commits via dual-lane CDC (`std.cdc`), **every** DuckDB terminal returns:
```gift
type OlapView<T> = StaleMetaView<Untrusted<T>, OlapMeta>
// where OlapMeta = { snapshot_lsn: U64, scanned_bytes: ByteSize }
```
- **Sealed Construction:** `StaleMetaView` and `Untrusted` have `pub(crate)` constructors sealed inside `gift-core-axioms` (audited by Wall 2 `taint_gate`).
- **Mutation Firewall:** An `OlapView<Vec<Row>>` can be rendered to dashboards, exported to CSV/Parquet, or fed into `std.ai` prompts after explicit sanitization, but **cannot** authorize a Zone A `E2` mutation (`on` transition). To act on an OLAP finding, the caller must extract the `EntityId` and re-read the authoritative aggregate inside `with Db.tx(...)` via `D.load<S>(id)?` or `D.reenter<S>(stale)?`.
- **Tier 2 DST Parity (`SimAnalytics`):** Runs an in-memory DuckDB instance over deterministic `MemCasStream` Parquet buffers populated by `SimCdc`, verifying identical rollup math, `snapshot_lsn` monotonicity, and tenant isolation in `< 5 ms`.

---

### 3.3 Backend 3: Tantivy / Qdrant (Hybrid Search: BM25 + Vector KNN + RRF)

#### A. Exact 3-Stage Hybrid Search Lowering (`Bm25` + `VectorKnn` + `RrfFuse`)

A hybrid search `RelPlan<Row, Tantivy>` lowers into a deterministic 3-stage concurrent pipeline inside Zone C `gift-host-rt`:

```text
                       ┌─────────────────────── Filter(user_fast_fields) ───────────────────────┐
                       │                       + TenantFence($ambient_tenant)                   │
                       ▼                                                                        ▼
        [Branch 1: Tantivy BM25]                                               [Branch 2: Qdrant / HNSW VectorKnn]
        BooleanQuery::Must([                                                   qdrant::SearchPoints {
          TermQuery(tenant_id == $t),        ◄── MANDATORY PRE-RRF               filter: Filter::must([
          ...FastFieldRange/TermFilters,                                           match_keyword("tenant_id", $t),
          TokenizedLiteralBm25(text, fields) ◄── NO LUCENE DSL PARSER!             ...FastFieldConditions
        ])                                                                       ]),
        TopDocs::with_limit(k_bm25)                                              vector: $embedding, limit: k_vec
                       │                                                       }
                       └───────────────────────► Conc.join (parallel) ◄─────────────────────────┘
                                                       │
                                                       ▼
                                    [Stage 3: Deterministic ScaledI64 RrfFuse]
                                    score(d) = Σ_r floor((w_r * 1_000_000_000) / (rrf_k + rank_r(d)))
                                    Sort by: (score DESC, doc_id ASC) -> Truncate to limit
                                                       │
                                                       ▼
                                    StaleView<Untrusted<Vec<HybridHit<Id>>>>
```

1. **Stage 1 — Tantivy BM25 Branch (Zero Lucene Injection):**
   - `Bm25(query_param, fields)` **never** invokes Tantivy's `QueryParser::parse_query` (which interprets `+`, `-`, `:`, `AND`, `OR`, `*`, `~` and allows query-syntax DoS or field-escape attacks).
   - Instead, `query_param: Untrusted<Str<512>>` is tokenized through the index's configured `TextAnalyzer` into plain lexical terms, constructing a `BooleanQuery::Should` of `TermQuery`s restricted strictly to the compile-time literal `fields: [SchemaFieldId]`.
   - `TenantFence($ambient_tenant)` and all Pass O2 pushed filters are wrapped in an outer `BooleanQuery::Must([...])`, guaranteeing the BM25 `TopDocs` collector scores **only** documents belonging to `$ambient_tenant`.
2. **Stage 2 — Qdrant / HNSW `VectorKnn` Branch (Mandatory Pre-Filtering):**
   - `VectorKnn(embedding, k)` lowers to a pre-filtered HNSW search (`qdrant-client` `SearchPoints` with `Filter::must` containing `tenant_id == $t` and all pushed fast-field filters).
   - **Pre-Filtering Guarantee:** Candidate distance evaluation and HNSW graph traversal filter on `tenant_id == $t` **inside** the ANN index (using Qdrant's tenant-aware payload index / per-tenant HNSW subgraph), never post-filtering a global top-$K$ list.
   - `k` is statically and dynamically clamped by `[limits.search].max_knn_k` (default `200`).
3. **Stage 3 — Deterministic `ScaledI64` RRF Fusion:**
   - Both branches execute concurrently under structured concurrency (`Conc.join`) with a shared deadline from `[limits.search].query_timeout`.
   - Each branch returns an ordered list of `(doc_id, rank)` where `rank` is 1-indexed (`1, 2, ..., k`).
   - Fusion computes exact integer fixed-point scores (`ScaledI64`, scale $10^9$, zero IEEE-754 non-associativity):
     $$\text{rrf\_score}(d) = \sum_{r \in \text{branches}(d)} \left\lfloor \frac{w_r \cdot 10^9}{\text{rrf\_k} + \text{rank}_r(d)} \right\rfloor \quad (\text{default } w_r = 1,\; \text{rrf\_k} = 60)$$
   - Final ordering applies the canonical total order **`(rrf_score DESC, doc_id ASC)`** so ties resolve identically across x86_64, ARM64, and `SimSearch` DST.
   - Any document whose `subject_id` is fenced by an active `GFENV1` GDPR tombstone (`event.lsn < shred_lsn`, `std.cdc`) is excluded before returning `StaleView<Untrusted<Vec<HybridHit<Id>>>>`.

#### B. Proof of Zero Cross-Tenant Top-K & Score Leakage

If `tenant_id == $t` were applied *after* top-$K$ or *after* RRF fusion:
- **Truncation Leak:** Tenant B's 100 matching documents could occupy all $K$ slots of the global HNSW/BM25 top-$K$, returning 0 results for Tenant A even when Tenant A has matching documents (and revealing Tenant B's document density).
- **Rank Distortion Leak:** Tenant B's documents interleaved at ranks $1..5$ would shift Tenant A's document from rank 1 to rank 6, leaking Tenant B's existence via `HybridHit.score`.

Because Pass O5 injects `TenantFence($ambient_tenant)` **below** both `Bm25` and `VectorKnn` (and Pass O6 rejects any plan where a `TenantFence` sits above `RrfFuse`), both candidate lists contain **exclusively** `$ambient_tenant`'s documents before rank assignment. Thus `rank_r(d)` and `rrf_score(d)` are mathematically invariant to the insertion, modification, or deletion of any document belonging to $t' \neq t$. $\blacksquare$

---

### 3.4 Backend 4: Zone A `BoundedVec<T, N>` / `BoundedMap<K, V, N>` (Fused `BoundedFold`)

#### A. Zero-Allocation Deforestation / Stream-Fusion Lowering

In Zone A (`core_m0`, `#![no_std]`, zero heap allocation, `<= 64 KB` binary, `<= 16 KiB` static stack), a `RelPlan<Row, ZoneABounded>` over `BoundedVec<Row, N>` or `BoundedMap<K, Row, N>` is **never** executed by materializing intermediate collections between pipeline stages. Instead, `P3.5` lowers the entire pipeline into a **single fused `BoundedFold` loop** in `M0-ANF`:

```text
Input Pipeline:
  items |> filter(p1) |> filter(p2) |> map(f) |> limit(L)

Fused M0-ANF Lowering (0 intermediate allocations, 1 pass over items[0..items.len]):
  var out: BoundedVec<Out, min(N, L)> = BoundedVec.new()
  BoundedFold(i in 0..items.len, cap_bound: N) {
    let row = &items[i]
    if p1(row) && p2(row) {                    // Fused O1 predicate
      let projected = f(row)                   // Fused Project (inlined, 0 copy)
      out.push_unchecked_bounded(projected)    // Bounds proven by min(N, L)
      if out.len == L { break }                // Fused Limit early-exit
    }
  }
  return out
```

#### B. Operator Lowering & Exact Static Stack-Frame Accounting

Every Zone A `RelNode` has an exact, compile-time-computable stack footprint checked against `Doc 50` §6 (`MAX_ZONE_A_STACK = 16_384` bytes):

| `RelNode` / Composition | Zone A `M0-ANF` Lowering | Heap Alloc | Auxiliary Stack Bytes | Termination Bound |
| :--- | :--- | :---: | :---: | :--- |
| `Scan -> Filter* -> Project -> Limit(L)` | Single fused `BoundedFold` with early `break` at `L` | **0 B** | `sizeof(BoundedVec<Out, min(N, L)>)` | $\le N$ iterations |
| `... -> GroupBy(k) -> Agg(a)` | Single fused `BoundedFold` inserting/updating SoA `BoundedMap<K, Acc, N>` (`Doc 50` §4) | **0 B** | `sizeof(BoundedMap<K, Acc, N>)` | $\le N$ iterations |
| `... -> OrderBy(k, dir)` | Fused fill into `BoundedVec<Out, M>` + in-place deterministic heapsort (zero recursion, $O(1)$ scratch) | **0 B** | `sizeof(BoundedVec<Out, M>) + sizeof(Out)` | $\le M \cdot \lceil \log_2 M \rceil$ swaps |
| `Join(L: N_L, R: N_R)` | Nested `BoundedFold` (or SoA `BoundedMap` probe when $N_R \ge 16$); requires static output bound `M` via `limit(M)` or `N_L * N_R <= M` | **0 B** | `sizeof(BoundedVec<(L, R), M>)` (+ optional probe map) | $\le N_L \cdot N_R$ steps |

- **Total Termination & Wall-2 Verification:** Because every loop lowers to `M0-ANF`'s `BoundedFold` with a static `cap_bound`, Zone A `RelPlan`s are **provably total**, emit **zero `unsafe`**, and verify under existing Wall 2 `GFC1 v2` (`+0` LOC to Wall 2 `{syn, sha2}` TCB).
- **Exact Semantic Equivalence:** `Decimal<S>` checked arithmetic, `NULLS LAST` ordering, and canonical `Ord` tie-breaking in Zone A match Postgres (`MemDb`) and DuckDB bit-for-bit.

---

## 4. Static Query Anti-Pattern Lints (`P3.5c`)

Pass `P3.5c` runs three static analyses over the `L1-CIR` CFG, `RelPlanIR`, and committed `schema.lock`, emitting `gift.diag.v1`-compliant warnings (promotable to hard errors via `gift check --deny warnings` or `[lints.query]` in `gift.toml`).

### 4.1 `W-QUERY-N-PLUS-ONE` — DB / Search Query Inside a Loop Over Query Results

#### Exact Static Detection Algorithm
Let $G = (V, E)$ be the intraprocedural `L1-CIR` CFG of function $f$, augmented with a 1-hop intra-package call-graph summary `CallsQueryTerminal(callee) -> Option<(BackendTag, Span)>` (computed bottom-up over the acyclic/SCC call graph in `P3.5c`):

1. **Seed Query-Result Taint (`QRes`):** Mark every `LocalId` assigned from a query terminal (`Db.exec_plan`, `Db.exec_keyset`, `|> all()`, `Analytics.query_olap`, `Search.hybrid`, `search_all`) as tainted with `QRes(origin_span)`. Propagate `QRes` forward through field projections (e.g., `page.items`), slices, and iterator bindings (`for item in rows` $\implies$ `item` carries `QRes(origin_span)`).
2. **Natural Loop Detection:** Compute back-edges $(u \to h)$ via dominator tree (`h dom u`) and natural loop bodies $\text{Loop}(h)$ for every `for` and `while` loop.
3. **Trigger Condition:** Emit **`W-QUERY-N-PLUS-ONE`** whenever a statement $s \in \text{Loop}(h)$:
   - Invokes a remote query or entity load terminal (`Db.exec_plan`, `Db.exec_keyset`, `D.load`, `D.load_any`, `Search.hybrid`, `Analytics.query_olap`, or a helper `callee` where `CallsQueryTerminal(callee)` is `Some`), **AND**
   - **Either** (a) the loop header $h$ iterates over a `QRes`-tainted collection (classic $1 + N$ query pattern), **OR** (b) any argument/parameter captured by $s$'s `RelPlan` is data-dependent on the loop induction variable of a `QRes`-tainted loop.
4. **Precision & Zero Noise:**
   - Zone A `BoundedFold` (`ZoneABounded`) never triggers `W-QUERY-N-PLUS-ONE` (zero I/O).
   - A `with Db.tx(...)` Auto-Slice `W <= 16` batched call outside a `QRes` loop never triggers.
   - Explicit retry loops (`Retry.with(...)`) wrapping a single query are excluded because the loop variable is an attempt counter, not a `QRes`-tainted row.
5. **Actionable Remediation:** Diagnostic points to both the outer query (`origin_span`) and the inner query (`inner_span`), suggesting:
   - `lhs |> join(rhs, on_lhs: ..., on_rhs: ...)` for relational joins, OR
   - Single batched lookup `Child.query() |> filter(_.parent_id in parent_ids) |> limit(...)` before the loop.

---

### 4.2 `W-QUERY-UNBOUNDED-SCAN` — Unbounded `all()` Without `limit()` or `KeysetCursor`

#### Exact Static Detection Algorithm
For every `RelPlanIR` $P$ targeting `Postgres` or `DuckDb`:
1. Inspect the root chain of $P$ (skipping top-level `Project` wrappers).
2. Check whether $P$ is bounded by **at least one** of:
   - A `Limit { count: Static(n) }` node with $1 \le n \le \text{[limits.db].max\_query\_rows}$ (or `[limits.analytics].max_query_rows` for DuckDB),
   - A `Limit { count: Param(_, max_cap) }` node with statically proven `max_cap <= max_query_rows`,
   - A `Limit { keyset: Some(_) }` (`Db.exec_keyset`),
   - A **single-row** aggregation (`Agg` over empty `GroupBy([])`, e.g., `|> count()`), OR
   - A point-lookup `Filter` constraining **all** columns of `PK(tenant_id, entity_id)` or a `spec unique` key by equality (`==`).
3. **Trigger Condition:**
   - If none of the above holds on a `|> all()` terminal:
     - Emit **`W-QUERY-UNBOUNDED-SCAN`** (severity `Warning` in `dev` profile; **`Error` / `E-DB-UNBOUNDED-QUERY`** in `--release` / `production` profile or when `limit(n)` exceeds `[limits.db].max_query_rows`).
   - **MachineApplicable Quick-Fix:** Inserts `|> order_by(_.id, .Asc) |> limit(100)` or suggests switching to `Db.exec_keyset(plan, cursor)`.

---

### 4.3 `W-QUERY-MISSING-INDEX` — Missing Index on `filter` / `order_by` Columns Against `schema.lock`

#### Exact Static Detection Algorithm (Leftmost-Prefix B-Tree Matcher)
For every `RelPlanIR` $P$ targeting `Postgres`, `P3.5c` loads the committed `schema.lock` index catalog for each scanned `design D`. Every table `gift_entity_<d>` automatically has:
- `PK`: `(tenant_id, entity_id)`
- Built-in typestate index (when `states {}` is declared): `(tenant_id, state_tag, updated_at)`
- Every `spec unique(...)` index: `(tenant_id, u_c1, ..., u_ck)`
- Every `[storage.<D>.indexes]` entry: `(tenant_id, idx_c1, ..., idx_cm)`

For each `Scan(DesignTable(D))` node $s$ in $P$ (after Pass O2 pushdown and Pass O5 `TEN-REL-2` injection):
1. **Extract Predicate Columns:** Partition all pushed CNF conjuncts on $s$ into:
   - $E(s)$: columns constrained by equality (`==`) or small `InList` (`is .A | .B`) — **always includes `tenant_id`** from Pass O5!
   - $R(s)$: columns constrained by B-Tree-indexable ranges (`<`, `<=`, `>`, `>=`, prefix `starts_with` without leading wildcard).
   - $O(s)$: ordered list of `OrderBy` key columns `(o_1, ..., o_j)` if `OrderBy` directly consumes $s$ (modulo `Filter`/`Project`).
2. **Leftmost-Prefix B-Tree Coverage Test:** An index $I = (c_0, c_1, \dots, c_{m-1})$ in `schema.lock` **covers** $(E(s), R(s), O(s))$ iff:
   - $c_0 = \text{tenant\_id}$ (satisfied by all Gift indexes), AND
   - Let $p \ge 1$ be the longest prefix $(c_0, \dots, c_{p-1})$ such that $\forall i < p,\; c_i \in E(s)$.
   - **Filter Coverage:** Either $E(s) \setminus \{\text{tenant\_id}\} \subseteq \{c_1, \dots, c_{p-1}\}$ (all user equality filters hit the prefix), OR $p < m$ and $c_p \in R(s)$ (the next index column serves a range predicate).
   - **Sort Coverage (if $O(s) \neq \emptyset$):** The remaining index suffix starting at $c_p$ (or $c_{p+1}$ if $c_p \in R(s)$ matches $o_1$) matches a prefix of $O(s)$ with compatible sort direction (all uniform or matching index `ASC`/`DESC`).
3. **Trigger Condition:**
   - If **no** index $I \in \text{schema.lock}[D].\text{indexes}$ covers $s$'s non-trivial `Filter` ($|E(s) \setminus \{\text{tenant\_id}\}| + |R(s)| > 0$) or `OrderBy` ($O(s) \neq \emptyset$), emit **`W-QUERY-MISSING-INDEX`**.
   - **Severity Escalation:** If a `Filter` or `OrderBy` references a **non-materialized** `state_cbor`-only field on a `Postgres` `Scan`, the diagnostic additionally warns that the query cannot use a SQL index without materializing the column in `gift.toml`.
4. **Actionable Remediation (`gift.diag.v1`):**
   - Emits the exact minimal composite index recommendation following the **Equality $\to$ Sort $\to$ Range (ESR)** rule:
     ```toml
     # Suggested addition to gift.toml (then run `gift migrate plan`):
     [storage.Order.indexes]
     idx_status_created = ["state_tag", "created_at"]
     ```

---

## 5. `GFIR1` Container Integration, Salsa Incremental Caching & Diagnostic Registry

### 5.1 `GFIR1` Encoding & `GFI1 v2` 4-Hash Early Cutoff
- **Canonical Storage:** Every optimized, tenant-fenced `RelPlanIR` is serialized in `GFIR1` (`Doc 46`) inside section `0x0007 RELPLAN_TABLE` using deterministic `GFCBOR1`, keyed by `ast_hash: U64`.
- **Salsa Incremental Invalidation (`Doc 48`):**
  - `quote_relplan(fn_id)` depends on `hir_body(fn_id)` (`Durability::LOW`) and `schema_wire_manifest(design_id)` (`Durability::MEDIUM`).
  - `lint_relplan_indexes(fn_id)` depends on `relplan_ir(fn_id)` and `schema_lock_indexes` (`Durability::MEDIUM`).
  - Editing an unrelated function body or formatting whitespace (`TriviaMap`) triggers **zero** re-optimization or index re-checking (`GFI1 v2` early cutoff).

### 5.2 Consolidated `RelPlan` Diagnostic Registry (`gift.diag.v1`)

| Code | Severity | Pass | Fix Mode | Trigger Summary |
| :--- | :---: | :---: | :---: | :--- |
| **`E-QRY-UNGROUPED-FIELD`** | Error | `P2.0`/`P3.5` | Manual | Raw field access on `GroupedQuery` outside grouping key or `agg` combinator |
| **`E-EFF-TENANT-BRAND-MISMATCH`** | Error | `P2.0` | Manual | Executing `'t1`-branded `RelPlan` inside `'t2` scope or escaping `'t` into brand-polymorphic `Query<Row, B>` (`TEN-REL-2`) |
| **`E-SEC-SECRET-IN-RELPLAN`** | Error | `P2.5`/`P3.5` | Manual | Capturing, filtering, indexing, or projecting `Secret<T>` inside a `RelPlan` |
| **`E-REL-IMPURE-PREDICATE`** | Error | `P3.5` | Manual | Effectful call (`Clock.now()`, I/O, `fail`, `?`) inside a quoted `RelPlan` lambda |
| **`E-REL-MUTATION-FORBIDDEN`** | Error | `P3.5` | Manual | `var` mutation inside a quoted `RelPlan` lambda |
| **`E-REL-UNLIFTED-UDF`** | Error | `P3.5` | Manual | Recursive or non-inlinable user-defined function inside a `RelPlan` lambda |
| **`E-REL-DYNAMIC-FIELD-FORBIDDEN`** | Error | `P3.5` | Manual | Non-literal field name in `bm25(..., fields: [...])` or dynamic column identifier |
| **`E-REL-UNTRUSTED-QUERY-SYNTAX`** | Error | `P3.5` | Manual | Using `Untrusted<T>` in a query-syntax or identifier position rather than a `$k` bind / tokenized term |
| **`E-REL-NESTED-AGGREGATE`** | Error | `P3.5` | Manual | Nesting an `AggExpr` inside another `AggExpr` |
| **`E-REL-UNSUPPORTED-BACKEND-OP`** | Error | `P3.5` | Manual | Using an operator unsupported by target backend `B` (e.g., `bm25` on `Postgres`, `join` on `Tantivy`) |
| **`E-DB-UNBOUNDED-QUERY`** | Error | `P3.5` | `MachineApplicable` | `OFFSET` pagination, `limit(n)` exceeding `[limits.db].max_query_rows`, or unbounded `all()` in release profile |
| **`W-QUERY-N-PLUS-ONE`** | **Warning (M38)** | `P3.5c` | Manual | Remote query/load terminal inside a loop iterating over (or data-dependent on) an outer query result |
| **`W-QUERY-UNBOUNDED-SCAN`** | **Warning (M38)** | `P3.5c` | `MachineApplicable` | Unbounded `|> all()` on `Postgres`/`DuckDb` without `limit(n)`, `KeysetCursor`, single-row agg, or PK/unique point lookup |
| **`W-QUERY-MISSING-INDEX`** | **Warning (M38)** | `P3.5c` | `MachineApplicable` | `Postgres` `filter` or `order_by` columns fail Leftmost-Prefix B-Tree match against committed `schema.lock` indexes |

---

## 6. 25-Point Supreme Audit Constitution Sign-Off

- **Zero Syntax/Keyword Bloat (Laws 4, 5, 6):** `+0` global keywords (30), `+0` `@` tokens, `+0` top-level constructs (7); 100% pure `|>` combinators.
- **Zero Rust Implementation (Law 2):** Pure normative engineering specification; zero `.rs` files modified or created.
- **Wall 2 TCB Purity (Law 12):** `+0` LOC / `+0` crates to Wall 2 `{syn, sha2}`; Zone A `BoundedFold` uses existing `M0-ANF` total-loop verification.
- **Security & Multi-Tenancy (Laws 15, 19):** Non-bypassable `TEN-REL-2` Pass O5 barrier across all 4 backends, inductive proof of zero SQL/Lucene injection, pre-RRF tenant isolation, and `StaleView<Untrusted<...>>` mutation firewall on DuckDB & Tantivy.
- **Tier 2 DST Parity (Law 16):** Bit-exact determinism across `MemDb`, `SimAnalytics`, `SimSearch` (`ScaledI64` RRF + canonical tie-breaks), and Zone A `BoundedFold`.
