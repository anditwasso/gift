# 49. Gift v1.0 — Complete Deterministic Lowering Pipeline (`P3.5`–`P7`): Selective Monomorphization, Effect Evidence-Passing & `PersistedCps<S>`/`GSP2` Transform

> **Milestone 37 — Pure Design Specification Only (Zero Rust Implementation)**  
> **Document Role:** Normative Compiler Backend & Lowering Specification (`gift-check P3.5` $\to$ `gift-memir P4` $\to$ `gift-causal P5` $\to$ `gift-verify P6` $\to$ `gift-codegen-rust P7`)  
> **Target Audience:** Compiler engineers implementing `gift-check`, `gift-memir`, `gift-codegen-rust`, and `gift-runtime`; formal-methods auditors verifying zero-`unsafe` Rust-0 emission, Axiom A2 crash equivalence, and `+0 LOC` Wall 2 TCB preservation.  
> **Normative Upstream Dependencies:** Doc `14` (Schema Migration & `GSP2`), Doc `15` (Trait-Free Coherent Polymorphism), Doc `39` (Static Semantics & Typing), Doc `40` (`Qty<D, S>` & `Str<M + N>`), Doc `41` (MVS-2A, `PersistedCps`, `StaleView`, `CpsTenantHeader`, `!CPS`), Doc `43` (`RelPlan` Quotation), Doc `44` (Diagnostic Constitution v2).  
> **Core Invariants Preserved:**
> - **100% Deterministic Emission:** Zero `HashMap`/`HashSet` iteration order leaks; all symbol tables, worklists, and wire layouts use `BTreeMap`/`BTreeSet` and span-erased `BLAKE3` canonical hashes.
> - **Zero Dynamic Dispatch in `core_m0` / Zone A:** `size_of == 0` ZST `coherent handle` dictionaries, monomorphic `__GiftErrU_<hash>` error unions, and zero `dyn Trait` / zero `unsafe` (`#![forbid(unsafe_code)]`).
> - **`+0 LOC` Wall 2 (`gift-verifier`) TCB:** All monomorphization, effect evidence-passing, `RelPlan` quotation, and CPS state-machine splitting discharge strictly outside Wall 2; `M0-ANF` / `GFC1 v2` remains untouched.

---

## 0. End-to-End Deterministic Lowering Pipeline Architecture (`P3.5`–`P7`)

Before detailing each transformation, we lock the exact pass boundaries, IR transitions, determinism contracts, and failure diagnostics across `P3.5` through `P7`.

### 0.1 Pass Boundary & IR Contract Table

| Pass | Owning Crate | Input IR | Output IR | Core Responsibilities | Diagnostics Owned |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`P3.5`** | `gift-check` | Typed `HirModule` + `CoherenceIndex` + `EffRowMap` | `MonoCirProgram` (monomorphized, evidence-explicit, `RelPlan`-quoted SSA CIR) | 1. Pure-predicate `RelPlan<Row, B>` quotation + `TEN-REL-2` RLS injection<br>2. Selective monomorphization worklist (`MonoKey` canonicalization)<br>3. `coherent handle` ZST dictionary erasure (`size_of == 0`)<br>4. `Qty<D, S>` & `Str<M + N>` index erasure + const-generic inner-shell split<br>5. Scoped algebraic effect evidence-passing transform (`Fail`, Sync, Multi-Shot/CPS) | `W-CODEGEN-MONO-BLOAT`, `E-TYP-POLY-RECURSION` (enforced at `P1.5`, guarded by `MAX_MONO_DEPTH = 32` at `P3.5`), `E-QUERY-*` |
| **`P4`** | `gift-memir` | `MonoCirProgram` | `MemIrProgram` (MVS-2A annotated, layout-sized, CPS-split SSA IR) | 1. MVS-2A ownership, `split_at_mut`, `EndBorrow`, `PatBindMode`, recursive `Box<T>` feedback set<br>2. `on_err` / `try` labeled-block SSA lowering with `LiveLinearSet` trampolines<br>3. `PersistedCps<S>` SSA live-variable analysis, CFG state-machine splitting, and `decay(Γ)` $\to$ `StaleView<D<S>>`<br>4. `GSP2` `frame_schema_hash` & `MemIRContractHash` computation | `E-MVS-*`, `E-MEM-*`, `W-MEM-*`, `E-STATE-STALE-ACROSS-YIELD`, `E-STATE-STALE-CONSUMED` |
| **`P5`** | `gift-causal` | `MemIrProgram` | `CausalGraph` + `GFI1 v2` 4-Hash Summary | 1. Cross-module causal dependency tracking & Salsa 2022 early-cutoff firewall<br>2. `schema.lock` vs current workspace diff classification (`Identical` / `Tier I` / `Tier II` / `Tier III`) | `W-DOC-*`, `E-COMPAT-*` |
| **`P6`** | `gift-verify` | `MemIrProgram` (Zone A `M0-ANF` + `SchemaLens`/`CpsMigration` proofs) | `GFC1 v2` Proof Certificates + Evidence Lattice Tags | 1. Tier 1–3 SMT verification of `spec` clauses, `conserves`, `SchemaLens` round-trip laws, and `CpsMigration.upcast` / `cutover` `must` preservation<br>2. Wall 2 (`gift-verifier`) independent certificate replay | `E-VER-*`, `W-VER-*` |
| **`P7`** | `gift-codegen-rust` | Verified `MemIrProgram` + `GSP2` Frame Descriptors + `RelPlan` Templates | 3-Crate Rust-0 Workspace (`core_m0`, `dist_m2`, `app_host`) + `GFI1 v2` + `GFTSPAN2` | 1. Zero-`unsafe` Rust-0 emission for `core_m0` (`#![forbid(unsafe_code)]`, 5-arg ABI)<br>2. Flat `loop { match __state }` CPS trampolines, `CpsTenantHeader` MAC gate, `GSP2` `GFCBOR1` codecs, and `Gsp2ResumeDispatcher` in `dist_m2` / `app_host`<br>3. Parameterized SQL/Tantivy/Redis/InMem query bindings | `E-WIRE-*`, `W-CODEGEN-*` |

### 0.2 Pipeline-Wide Determinism Invariants

Every pass in `P3.5`–`P7` obeys four strict determinism laws so that two builds of semantically identical source code on different machines, OSes, or directory paths emit bit-for-bit identical Rust-0 source, `GSP2` `frame_schema_hash` digests, and `GFI1 v2` interfaces:

1. **Law D1 (Zero Unordered Iteration):** All symbol tables, instantiation worklists, error union member sets, live-variable sets, and struct field registries use ordered maps/sets (`BTreeMap`, `BTreeSet`) keyed by canonical `GlobalDefId` or lexicographic `CanonicalPath`.
2. **Law D2 (Span-Free Semantic Hashing):** Source file paths, line/column spans, and comments are **strictly excluded** from `MonoKey`, `__GiftErrU_<hash>`, `MemIRContractHash`, and `frame_schema_hash`. Spans are routed exclusively to the sidecar `GFTSPAN2` table (`target/gift_spans.bin`).
3. **Law D3 (Domain-Separated `BLAKE3`):** Every generated digest uses an explicit null-terminated ASCII domain prefix:
   - Monomorphized symbol hash: `"GIFT:MONO:V1\0"`
   - Monomorphic error union hash: `"GIFT:ERRU:V1\0"`
   - Evidence vector struct hash: `"GIFT:EV:V1\0"`
   - `GSP2` CPS frame schema hash: `"GIFT:CPS:FRAME:V2\0"`
   - `CpsTenantHeader` keyed MAC: `"GIFT:CPS:TENANT:V1\0"`
4. **Law D4 (Single-Pass Acyclic Lowering):** `P3.5` never invokes `P1`–`P3` type inference; every type variable, effect row variable, dimension exponent, and `coherent handle` dictionary is already uniquely resolved in `HirModule`.

---

## 1. Selective Monomorphization & Zero-Vtable Dictionary Erasure (`P3.5`)

Gift v1.0 provides trait-free polymorphism (`effect` + `coherent handle`), dimensional arithmetic (`Qty<D, S>`), length-indexed strings (`Str<M + N>`), and typed relational pipelines (`RelPlan<Row, B>`) with **zero runtime vtables** and **zero `unsafe` code** in generated Rust-0. Pass `P3.5` achieves this without combinatorial code bloat through **selective monomorphization** and **erasure-first canonicalization**.

### 1.1 Canonical `MonoKey` & Erasure-Before-Instantiation

Before instantiating any generic function, `design` method, `coherent handle` method, or lifted closure, `P3.5` computes a normalized, span-free `MonoKey`:

```text
struct MonoKey {
    def:            CanonicalPath,         // e.g., "std::collections::BoundedMap::insert"
    type_args:      Vec<ErasedMonoType>,   // after Qty/Str/Phantom/ZST erasure
    const_args:     Vec<ErasedConstVal>,   // erased if inner-shell split applies
    zone:           EffectiveZone,         // ZoneA | ZoneBC (ZoneB & ZoneC collapsed when IR-identical)
    cps_mode:       CpsMode,               // Sync | PersistedCps(WorkflowId) | MultiShotCps
    evidence_shape: EvidenceShapeHash,     // canonical hash of active non-ZST handler slots
    mem_contract:   MemContractTag,        // Default | InPlace | NoAlloc
}
```

#### Erasure Rules Applied to `MonoKey` Prior to Worklist Deduplication

| Source Dimension | Erasure Rule at `P3.5` | Rationale & Safety Guarantee |
| :--- | :--- | :--- |
| **`coherent handle` ZSTs** | Every resolved `coherent handle` dictionary whose captured state is empty (`size_of == 0`) is replaced by `ErasedMonoType::ZstUnit` in `evidence_shape` and statically bound at the call site via `CoherenceIndex`. | Eliminates vtable pointers and prevents duplicate instantiations that differ only in ZST marker order. |
| **`Qty<D, S>` & `Money<C>`** | Phantom dimension `D` and currency tag `C` are **completely erased** (`ErasedMonoType::QtyRawI128` or `ScaledI64Raw`). Const scale `S` is erased from the type argument and passed as a runtime `u8` parameter whenever the body invokes arithmetic/formatting helpers. | `Money<Usd>` (`Qty<DimCurrency<Usd>, 2>`) and `Money<Eur>` (`Qty<DimCurrency<Eur>, 2>`) share **one** physical machine representation (`#[repr(transparent)] struct __GiftQtyI128(i128)`) and **one** monomorphized body for all scale-parametric operations. |
| **`Str<M + N>` & `BoundedStr<N>`** | Const length expressions (`M + N`, `max(M, N)`) are statically evaluated to ground `usize` at `P1.5`. For functions whose body exceeds `INNER_SPLIT_THRESHOLD = 40` SSA ops and accepts `&Str<N>` / `&mut Str<N>` / `&BoundedMap<K, V, N>`, `N` is erased from the inner function's `MonoKey` (`ErasedConstVal::ErasedSlice`). | Prevents $O(K)$ binary explosion across `Str<16>`, `Str<32>`, `Str<64>`, `Str<128>` while keeping stack-allocated outer storage 100% safe (`-F unsafe_code`). |
| **`PhantomData<T>` / Rank-2 `'t`** | All phantom type parameters and Rank-2 tenant brands `'t` are erased to `ErasedMonoType::ErasedPhantom`. | Tenant isolation is statically proven in `P2.0` and cryptographically enforced at `GSP2`/`RLS` boundaries; `'t` has zero runtime footprint (`size_of == 0`). |
| **`!CPS` Functions** | Any function dominated by `!CPS` (or with an empty CPS effect row) forces `cps_mode = CpsMode::Sync`. | Prevents generating redundant CPS state-machine variants for functions called from both `Sync` and `PersistedCps` contexts when the callee itself never yields. |
| **Zone B vs Zone C** | If a callee's `HirBody` contains no Zone-differentiated overflow/seams and no `ZoneA` isolation boundary, `ZoneB` and `ZoneC` collapse to `EffectiveZone::ZoneBC`. `ZoneA` is **never** collapsed with `ZoneBC` (strict `core_m0` crate isolation). | Cuts duplicate instantiations across `dist_m2` and `app_host` while preserving the `core_m0` verification boundary. |

### 1.2 Exact Selective Monomorphization Worklist Algorithm (`P3.5`)

```text
ALGORITHM MonomorphizeProgram(hir: HirModuleSet, coh: CoherenceIndex) -> Result<MonoCirProgram, Diag>
  // Precondition: P1.5 PolyRecCheck(hir, coh) has ALREADY passed (no E-TYP-POLY-RECURSION).
  let worklist: VecDeque<(MonoKey, depth: u32)> = VecDeque::new()
  let visited:  BTreeMap<MonoKey, MonoSymbolId> = BTreeMap::new()
  let per_fn_counts: BTreeMap<CanonicalPath, u32> = BTreeMap::new()
  let symbol_hashes: BTreeMap<u64, MonoKey> = BTreeMap::new()  // collision detector
  let out_bodies: BTreeMap<MonoSymbolId, MonoCirBody> = BTreeMap::new()

  // Step 1: Seed roots in deterministic CanonicalPath order
  // Roots = exported `design` entrypoints, `on` transitions, `main`/RPC handlers,
  //         `spec` / `@dst` / `@test` harnesses, and retained `v_prev` CPS handlers.
  for root in sorted_roots(hir) {
      let key = canonicalize_mono_key(root, empty_subst(), root.zone, root.cps_mode)
      enqueue_if_new(key, depth = 0, worklist, visited, per_fn_counts, symbol_hashes)?
  }

  // Step 2: Fixed-point instantiation loop
  while let Some((key, depth)) = worklist.pop_front() {
      // Circuit breaker for non-cyclic exponential type-nesting chains (e.g., 2^33 tuple doubling)
      if depth > MAX_MONO_DEPTH /* 32 */ {
          return Err(Diag::E_POLYMORPHIC_RECURSION_DEPTH(key.def, depth))
      }

      let raw_body = hir.get_body(key.def)

      // Step 2a: RelPlan<Row, B> quotation (runs BEFORE closure lowering & body specialization)
      let quoted_body = quote_rel_plans(raw_body, key.type_args, key.zone)?

      // Step 2b: Apply type/const substitution + Qty<D,S> / Str<M+N> erasure
      let spec_body = substitute_and_erase_indices(quoted_body, key.type_args, key.const_args)

      // Step 2c: Resolve all `coherent handle` call sites statically via CoherenceIndex
      //          Replace dictionary params with ZST calls (size_of == 0, zero vtables).
      let resolved_body = resolve_coherent_handles(spec_body, coh)

      // Step 2d: Check const-generic Inner-Shell Split heuristic (> 40 SSA ops)
      let final_body = if should_inner_shell_split(resolved_body, key) {
          emit_thin_inline_shell_and_enqueue_erased_inner(
              resolved_body, key, depth, worklist, visited, per_fn_counts, symbol_hashes
          )?
      } else {
          resolved_body
      }

      // Step 2e: Lower lexical `with Handler` & `Fail<E1|E2>` evidence passing (Section 2)
      let ev_body = lower_effect_evidence(final_body, key.cps_mode, key.evidence_shape)?

      // Step 2f: Discover all concrete callees, closures, and lifted `coherent handle` methods
      for callee_site in ev_body.direct_call_sites_in_rpo() {
          let callee_key = canonicalize_mono_key(
              callee_site.def,
              callee_site.resolved_args,
              callee_site.target_zone,
              callee_site.target_cps_mode,
          )
          let sym = enqueue_if_new(
              callee_key, depth + 1, worklist, visited, per_fn_counts, symbol_hashes
          )?
          ev_body.rewrite_call_target(callee_site, sym)
      }

      out_bodies.insert(visited[&key], ev_body)
  }

  // Step 3: Post-monomorphization Dead Code Elimination (DCE) & Stateless Closure AST-Hash Dedup
  dedup_stateless_closures(&mut out_bodies)
  run_post_mono_dce(&mut out_bodies)

  Ok(MonoCirProgram { bodies: out_bodies, err_unions: ..., rel_plans: ... })
```

#### Deterministic Mangling & Bloat Controls

1. **Canonical Symbol Naming:**
   - Serialize `MonoKey` deterministically using canonical length-prefixed binary encoding (no pointers, no spans).
   - Compute $h = \text{BLAKE3}(\text{"GIFT:MONO:V1\textbackslash 0"} \,\|\, \text{encode}(\text{MonoKey}))$.
   - Emit symbol `__gift_fn_<sanitized_base>_<h[0..8] as 16_hex>`.
   - If `symbol_hashes` detects a 64-bit prefix collision with a distinct `MonoKey`, **automatically widen** both colliding symbols to 128-bit (`<h[0..16] as 32_hex>`).
2. **Bloat Guardrails:**
   - `MAX_MONO_DEPTH = 32` (hard circuit breaker; static cycles are already caught earlier at `P1.5` by `E-TYP-POLY-RECURSION`).
   - `MAX_MONO_INSTANCES_PER_FN = 256` (hard cap configurable in Class 2 `gift.toml [limits.codegen]`).
   - `W-CODEGEN-MONO-BLOAT` emitted when any single `CanonicalPath` exceeds **32** distinct monomorphized instances, suggesting either explicit `const`-slice helper extraction or Zone B/C erased `CowArc<dyn GiftFn>` when appropriate.

### 1.3 Zero-Vtable `coherent handle` Dictionary Erasure (`size_of == 0`)

In Gift v1.0, typeclasses are expressed via `effect` + `coherent handle` (Doc `15`). Because the **Ordered Covered-Type Orphan Rule** (`E-COH-ORPHAN`) and **Open-World Overlap Check** (`E-COH-OVERLAP`) guarantee that for every ground constraint `E<T1..Tn>` there exists **at most one** coherent implementation across the entire workspace, `P3.5` erases dictionaries completely:

1. **Resolution:** At every generic call site `f<T>(x)` where `f` requires `with E<T>`, `P3.5` queries `CoherenceIndex::resolve(E, [T_concrete])` (performing first-order Robinson unification against the merged `.gift_iface` table).
2. **ZST Proof:** A `coherent handle` declaration cannot capture local runtime variables (`E-COH-LOCAL-ONLY` bans local `coherent handle` inside `fn` blocks). Consequently, its evidence value is a pure zero-sized type (ZST):
   ```rust
   // Emitted at P7 (never allocated, never passed in a register, size_of == 0)
   #[derive(Copy, Clone)]
   struct __GiftCoh_Eq_OrderId; // core::mem::size_of::<Self>() == 0
   ```
3. **Static Direct-Call Rewriting:** Every `E.op(a, b)` inside the monomorphized body of `f<OrderId>` is rewritten directly to a static call `__gift_coh_Eq_OrderId_eq(a, b)`.
   - **Zero `dyn Trait` vtables:** No fat pointers, no indirect branch predictors, full LLVM/rustc inlining.
   - **Static Assertion in `P7`:** For every emitted coherent evidence struct, `P7` emits `const _: () = assert!(core::mem::size_of::<__GiftCoh_...>() == 0);`.

### 1.4 `Qty<D, S>` and `Str<M + N>` Index Erasure & Zero-`unsafe` Const-Generic Deduplication

#### A. `Qty<D, S>` & `Money<C>` Erasure

Recall from Doc `40` that `Money<C: Currency> = Qty<DimCurrency<C>, C.SCALE>` and every `Qty<D, S>` represents $m \cdot 10^{-S}$ with $m \in [-2^{127}, 2^{127}-1]$ ($0 \le S \le 38$, exact `I256` intermediate math for `mul_quantize` / `div_quantize`).

At `P3.5`:
1. **Type Representation Erasure:**
   - `Qty<D, S>` lowers to a single non-generic transparent wrapper `__GiftQtyI128(pub i128)` (or `__GiftScaledI64(pub i64)` for 64-bit compact ledger fields).
   - Both `D` (dimension exponent vector $\mathbb{Z}^k$) and `S` (decimal scale) are **100% erased from the runtime memory layout** (`size_of::<Qty<D, S>>() == 16` bytes, alignment 16).
2. **Operation Lowering:**
   - Same-scale `+` / `-` (already proven dimension- and scale-equal at `P1.5`/`P3.0`):
     - Plain `+`/`-` (Tier 1 SMT-discharged no-overflow): lowers to `a.0.wrapping_add(b.0)` inside Zone A only when Wall 2 `GFC1 v2` certificate proves bounds, or `a.0.checked_add(b.0).unwrap_or_else(|| unreachable!())` (default safe Rust-0 with `-F unsafe_code`).
     - Checked `+?`/`-?`: lowers to `a.0.checked_add(b.0).ok_or(__GiftErrU_::Overflow)?`.
   - Exact promotion `a * b` (`Qty<D1, S1> * Qty<D2, S2> -> Qty<D1*D2, S1+S2>`): lowers to `a.0.checked_mul(b.0)` (zero scale adjustment needed at runtime because $m_1 10^{-S_1} \cdot m_2 10^{-S_2} = (m_1 m_2) 10^{-(S_1+S_2)}$).
   - Quantized `mul_quantize` / `div_quantize` / `FxQuote` `0x08 EuclidScale` / `fmt`: delegates to **completely non-generic** `#[inline(never)]` runtime helpers in `gift-core-axioms`:
     ```rust
     // Single monomorphic function shared by ALL currencies, dimensions, and scales:
     pub fn gift_qty_mul_quantize(
         lhs: i128, lhs_scale: u8,
         rhs: i128, rhs_scale: u8,
         out_scale: u8,
         mode: RoundingMode,
     ) -> Result<i128, NumErr>
     ```
   - `S1`, `S2`, `S_out` are materialized as immediate `u8` constants at the call site—zero generic code duplication across scales `0..=38` or currencies.

#### B. `Str<M + N>` & `Bounded*<..., const N>` Index Erasure (3-Layer Zero-`unsafe` Split)

When user code concatenates `a: Str<M>` and `b: Str<N>` into `Str<M + N>` (or passes `&BoundedMap<K, V, N>`), `P1.5` verifies the const-generic capacity bound ($M + N \le \text{CAP}_{\max}$). At `P3.5`:

1. **Layer 1 (Stdlib `Bounded*<..., const N>`):** Thin `#[inline(always)]` wrappers coerce `[u8; N]` / `[Option<T>; N]` to `&[u8]` / `&mut [u8]` / `&[Option<T>]` via safe slice coercion (zero `unsafe`) and call a single `N`-erased `#[inline(never)]` inner helper (`str_concat_slice(&mut out_buf, a.as_bytes(), b.as_bytes())`, `map_binary_search(&slice, key)`).
2. **Layer 2 (User Functions $> 40$ SSA Ops — Automatic Inner-Shell Split):**
   If a generic user function `fn process<const N: Usize>(s: Str<N>, m: var BoundedMap<K, V, N>)` has $> 40$ SSA ops and takes bounded containers by value-ref (`&`) or `var` (`&mut`):
   - `P3.5` emits a **thin `#[inline(always)]` outer shell** parameterized by `const N: usize` that extracts `.as_slice_parts()` / `.as_slice_parts_mut()` and passes `N` as a plain `usize` if read in the body.
   - `P3.5` emits **one single `N`-erased `#[inline(never)]` inner function** operating on slices `&[u8]` / `&mut [Option<Entry<K, V>>]`.
3. **Result:** `Str<16>`, `Str<64>`, `Str<256>`, and `Str<M + N>` all compile down to **one** copy of the string/collection logic in the binary, with zero `unsafe transmute` and zero dynamic heap allocation.

### 1.5 `RelPlan<Row, B>` Pure-Predicate Query Quotation (`P3.5`)

In Gift v1.0, relational pipelines (`Order.query() |> filter(_.total > 100.00 && _.status == .Paid) |> order_by(_.created_at, .Desc) |> take(20)`) build a typed `RelPlan<Row, B>` (`B ∈ {Postgres, Sqlite, Tantivy, Redis, InMem}`). Rather than lowering query predicates to Rust closures (which cannot be pushed down to SQL/Tantivy), `P3.5` performs **compile-time AST quotation**:

#### Quotation Algorithm (`quote_rel_plans`)

1. **Pipeline Fusion & Desugaring:**
   - Desugar 1-level `_` placeholder lambdas (Doc `43` §1) into explicit single-parameter pure lambdas `($0: Row) => expr` (strictly immutable `$0`).
   - Fuse adjacent `|>` combinators (`filter` + `filter` $\to$ conjunction `And`; `map` + `filter` $\to$ predicate pushdown where projection-preserving) into a single canonical `RelPlanNode` DAG.
2. **Strict Quotation AST Boundary Check:**
   - Traverse every quoted lambda body. **Allowed constructs:** field projections `$0.field`, literals, bound outer `let` scalar captures (converted into parameterized bind slots `$param_k`), pure total operators (`==`, `!=`, `<`, `<=`, `>`, `>=`, `&&`, `||`, `!`, `+`, `-`, `*`), pure `Option` / `Str` / `Decimal` intrinsic predicates (`is_some`, `starts_with`, `contains`), and `match` on finite enums/states.
   - **Strictly Forbidden constructs** (rejected at `P3.5` with `E-QUERY-UNQUOTABLE-EXPR`): arbitrary user function calls (unless marked `const`), `var` mutations, loops, effects (`with`), `fail`/`?`, `Secret<T>` fields (`E-IFC-SECRET-QUERY`), or non-indexed JSON blobs where backend `B` lacks pushdown support.
3. **Mandatory `TEN-REL-2` Multi-Tenant RLS Injection:**
   - For every `RelPlan<Row, B>` whose `Row` is a tenant-scoped `design D in Db`, `P3.5` **unconditionally wraps** the root filter in a mandatory tenant predicate bound to the active Rank-2 `'t` `Tenant<'t>` evidence:
     - **Postgres / SQLite:** Appends `AND tenant_id = $tenant_0` AND emits `SET LOCAL app.tenant_id = $tenant_0` (`FORCE ROW LEVEL SECURITY`).
     - **Tantivy (Full-Text / Hybrid Search):** Injects `TermQuery(tenant_id == $tenant_0)` **pre-RRF** (strictly before Reciprocal Rank Fusion / Top-K scoring so cross-tenant documents never influence BM25 IDF or RRF rank).
     - **Redis:** Rewrites every key template with mandatory prefix `t:{$tenant_0}:...`.
     - **InMem (DST / Unit Tests):** Injects `$0.tenant_id == ev.tenant.id`.
4. **Backend Codegen Lowering (`P7`):**
   - `RelPlan<Row, Postgres>` lowers to a static compile-time constant SQL template string (`const SQL_<hash>: &str = "SELECT ... WHERE tenant_id = $1 AND ..."`) plus a typed bind tuple `(&ev.tenant_id, &param_1, ...)`—guaranteeing **zero SQL injection** and **zero runtime query-planner failures**.

### 1.6 Formal Proof of Finite Monomorphization Termination via `E-TYP-POLY-RECURSION`

Naive monomorphization of generic functions is undecidable in the presence of polymorphic recursion (e.g., `fn f<T>(x: T) { f<List<T>>([x]) }`). Gift v1.0 enforces static termination at **`P1.5`** (`gift-check/src/poly_rec.rs`) *before* `P3.5` ever runs, catching uncalled library bugs at compile time.

#### Construction of $G_{\text{mono}}$ and $G_{\text{param}}(C)$

1. **Monomorphization Call Graph $G_{\text{mono}} = (V, E)$:**
   - Vertices $V$: all generic `fn`s, `design` methods, `coherent handle` methods, and lifted closures in the module/workspace.
   - Directed edge $(f \to g, \vec{\tau})$: $f$ contains a call to $g$ instantiated with type/const arguments $\vec{\tau} = (\tau_1, \dots, \tau_m)$ expressed in terms of $f$'s parameters $(\alpha_1, \dots, \alpha_k)$.
   - Decompose $G_{\text{mono}}$ into deterministic Tarjan Strongly Connected Components (SCCs) in `CanonicalPath` order.
2. **Parameter Flow Graph $G_{\text{param}}(C)$ for Each Cyclic SCC $C$:**
   - Vertices: pairs $(f, i)$ for each $f \in C$ and each type/const parameter index $i \in \{1, \dots, \text{arity}(f)\}$.
   - For every call edge $(f \to g, (\tau_1, \dots, \tau_m))$ with $f, g \in C$, and every parameter $\alpha_i$ of $f$ occurring in $\tau_j$:
     - **Ground / closed $\tau_j$ (no $\alpha_i$):** No edge added (resets nesting depth to a constant $D_{\text{ast}}$).
     - **Identity flow ($\tau_j = \alpha_i$):** Edge $(f, i) \xrightarrow{0} (g, j)$ with weight **$0$**.
     - **Strictly constructive flow ($\alpha_i$ occurs strictly inside a type constructor $F(\dots \alpha_i \dots)$):** Edge $(f, i) \xrightarrow{+1} (g, j)$ with weight **$+1$**.
     - **Coherent structural decomposition (`coherent handle<T> E<C<T>>` dispatching to `E<T>`):** Edge $(f, i) \xrightarrow{-1} (g, j)$ with weight **$-1$**.
     - **Const-generic cyclic drift (`N + 1`, `N - 1`, `2 * N`):** Immediately rejected statically as **`E-TYP-POLY-RECURSION`** (only identity `N -> N` or ground constants are permitted on cyclic SCCs).
3. **Cycle Detection:**
   - If $G_{\text{param}}(C)$ has no $-1$ edges: run nested Tarjan SCC in $O(|V| + |E|)$; reject with `E-TYP-POLY-RECURSION` iff any edge of weight $+1$ lies inside a nontrivial SCC.
   - If $G_{\text{param}}(C)$ contains $-1$ coherent-decomposition edges: run Bellman-Ford (negating weights to detect negative cycles, i.e., strictly positive cycles in $G_{\text{param}}(C)$) in $O(|V| \cdot |E|)$; reject with `E-TYP-POLY-RECURSION` iff any strictly positive cycle exists.

#### Theorem 1.1 (Finite Termination of `P3.5` Selective Monomorphization)

*If `P1.5` accepts a program (no `E-TYP-POLY-RECURSION`), then the `P3.5` monomorphization worklist terminates in finite steps with every instantiated type argument having constructor nesting depth bounded by:*
$$D_{\max} \;\le\; D_{\text{root}} + |V_C| \cdot D_{\text{ast}}$$
*where $D_{\text{root}}$ is the maximum constructor depth of root entrypoints, $|V_C|$ is the number of generic parameter vertices in the largest SCC, and $D_{\text{ast}}$ is the maximum constructor depth of any syntactic type expression in the program.*

**Proof:**
1. **Acyclic condensation:** The SCC condensation DAG of $G_{\text{mono}}$ is finite and acyclic. It suffices to prove that any path within a single cyclic SCC $C$ generates only finitely many distinct `MonoKey` tuples.
2. **Depth bound on type arguments:** Suppose for contradiction that a path in $C$ produces a `MonoKey` with type argument constructor depth strictly greater than $D_{\text{root}} + |V_C| \cdot D_{\text{ast}}$. By the pigeonhole principle on the finite set of parameter vertices $V_C$ in $G_{\text{param}}(C)$, some vertex $(f, i)$ must be visited at least twice along a subsequence of edges whose net depth increase is strictly positive (since ground resets bound depth by $D_{\text{ast}}$). Because each single call step can increase depth by at most $D_{\text{ast}}$ (when weight $= +1$) and decreases depth by at least $1$ (when weight $= -1$), a net depth increase across a simple cycle in $G_{\text{param}}(C)$ requires a cycle of strictly positive weight in $G_{\text{param}}(C)$—contradicting the `P1.5` Bellman-Ford / Tarjan check.
3. **Finiteness of const arguments:** Cyclic const-generic edges are restricted to identity (`N -> N`) or ground constants from the finite AST, so the set of reachable const arguments in $C$ is finite.
4. **Finiteness of remaining `MonoKey` fields:** `CanonicalPath`, `EffectiveZone` ($\le 2$), `CpsMode` (bounded by finite workflow set), `EvidenceShapeHash` (bounded by finite lexical handler nesting), and `MemContractTag` ($\le 3$) are all finite.
5. **Conclusion:** Since the set of reachable `MonoKey` values is finite and `visited` prevents re-enqueuing any seen `MonoKey`, the `while` loop in `MonomorphizeProgram` strictly terminates in finite steps. *(The runtime `MAX_MONO_DEPTH = 32` guard remains solely as a compile-time DoS breaker against non-cyclic exponential DAGs such as 33 nested functions each passing `(T, T)`.)* $\blacksquare$

---

## 2. Scoped Algebraic Effect Evidence-Passing Transform

Gift v1.0 unifies errors, capabilities, dependency injection, transactions, and durable workflows under **Leijen-style scoped algebraic effects** (`with Handler { ... }`, `-> T ! E1 | E2`). Crucially, `P3.5` does **not** use a one-size-fits-all runtime effect handler stack; instead, it classifies every effect in the resolved row into **three zero-overhead lowering tiers** governed by `!CPS` barriers.

### 2.1 The 3-Tier Effect Classification Matrix (`P3.5`)

| Tier | Gift Effect Family | Resumption Semantics | Runtime Representation | Heap Alloc? | Allowed in Zone A (`core_m0`)? | Allowed inside `!CPS` (`Db.tx`)? |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Tier 0** | **Error Unions:** `Fail<E1 \| E2 \| ...>` (`-> T ! E`, `fail`, `?`, `catch`, `on_err`) | **0-shot** (never resumes; aborts to nearest lexical handler) | Monomorphic `Result<T, __GiftErrU_<16_hex>>` + labeled Rust blocks `'__gift_try_<id>` | **Zero** | **Yes** | **Yes** |
| **Tier 1** | **Tail-Resumptive / Sync Capabilities:** `coherent handle`, `Tenant<'t>`, `Db`, `Clock`, `Log`, `Rng`, `Session<Role>`, `Metrics` | **1-shot tail-resumptive** (returns immediately to call site without capturing continuation) | Static evidence struct `ev: &__GiftEv_<hash>` / `&mut __GiftEv_<hash>` (or ZST `size_of == 0` for `coherent handle` & `Tenant<'t>`) | **Zero** | Pure `coherent handle` only (`E-EFF-ZONE-A-VIOLATION` for I/O) | **Yes** (except nested `Tenant`: `E-EFF-SHADOWED-TENANT`) |
| **Tier 2A** | **1-Shot Durable / Structured Async:** `PersistedCps<S>`, `Retry`, `Timeout`, `Parallel`, `Race`, `Suspend` | **1-shot resumable** (suspends stack to state machine; affine `Cont`, `Abort(Cont)` on cancel) | `PersistedCps<S>` flat `loop { match __state }` state machine + `GSP2` frame (Section 3) | **Zero** in steady state (`Box` only on recursive SCC cycles) | **No** (`E-EFF-ZONE-A-VIOLATION`) | **No** (`E-EFF-CPS-IN-NONCPS`) |
| **Tier 2B** | **Multi-Shot / Backtracking Handlers:** User `effect` handlers calling `resume(v)` $> 1$ time (Zone B/C DST/search only) | **Multi-shot** (clones delimited continuation frame) | Explicit `Clone`-bounded delimited frame struct `CpsFrame<Clone>` | Heap clone per extra `resume` | **No** | **No** (`E-EFF-CPS-IN-NONCPS`) |

### 2.2 Tier 0: 0-Shot Error Union (`Fail<E1 | E2>`) $\to$ Monomorphic `Result<T, __GiftErrU_<hash>>`

#### A. Canonical Error Union Normalization & Enum Synthesis

Given any function signature `fn f(...) -> T ! E1 | E2 | ..SubErr`:
1. **Flatten & Expand:** Expand all `| ..SubErr` union liftings into their constituent nominal error types.
2. **Normalize (`nf`):** Deduplicate identical types and sort by `CanonicalPath` to produce an ordered set $U = [E_{(1)}, E_{(2)}, \dots, E_{(k)}]$.
   - If $k = 0$ (`! Never`): return type lowers directly to bare `T` (zero `Result` wrapper).
   - If $k = 1$ (`! E_1`): return type lowers directly to `Result<T, E_1>` (zero wrapper enum).
   - If $k \ge 2$: compute $h = \text{BLAKE3}(\text{"GIFT:ERRU:V1\textbackslash 0"} \,\|\, \text{encode}(U))$ and synthesize exactly one canonical monomorphic enum per unique set $U$:
     ```rust
     // Synthesized once at P7; zero Box<dyn Error>, zero vtables
     #[derive(Debug, Clone, PartialEq, Eq)]
     pub enum __GiftErrU_7a3f91c0b2e4d801 {
         DbErr(DbErr),
         StaleState(StaleState),
         ValidationErr(ValidationErr),
     }
     ```
3. **Zero-Cost Sub-Union Widening (`?` Propagation):**
   When a callee returns `Result<A, __GiftErrU_sub>` inside a caller returning `Result<B, __GiftErrU_sup>` where $U_{\text{sub}} \subseteq U_{\text{sup}}$ (or via a resolved `coherent handle Into<E_src, E_dst>`):
   - `P3.5` emits a direct, inline `match` widening function `__gift_widen_<sub_hash>_to_<sup_hash>(e)` mapping each variant tag directly to its target variant (zero trait-object boxing, zero `Any::downcast`).

#### B. Exact Lowering of `expr?`, `catch`, and `on_err |e| ...` (Linear-Safe Labeled Blocks)

Because Gift enforces MVS-2A linear tokens (`LiveLinearSet`, e.g., `StaleView<D<S>>` or `LinearLease`) and lexical `on_err` interceptors, **`P7` never emits raw Rust `?`** inside any function that has an active `on_err` scope or live linear tokens:

1. **CIR Lowering (`P3.5` / `P4`):**
   - Each lexical `catch` / `on_err` scope pushes a frame onto `err_handler_stack`.
   - Every `expr?` lowers to `CirTerminator::TryBranch { scrutinee, ok_bb, err_bb, span }` passing `(err_val, LiveLinearSet)` as explicit SSA block arguments to `err_bb`.
   - If a linear token is acquired between two `?` sites in the same block, `P4` splits an `ErrTrampoline` block that consumes/cleans up the token in strict LIFO order (or rejects with `E_ON_ERR_LEAKS_LINEAR` if the `on_err` handler fails to discharge it).
2. **Rust-0 Emission (`P7`):**
   ```rust
   // Lowering of:  let x = step1()?; on_err |e| log(e); let y = step2(x)?;
   '__gift_try_0: {
       let x = match __gift_fn_step1_a1b2(...) {
           Ok(__v) => __v,
           Err(__e) => break '__gift_try_0 Err(__gift_widen_sub_to_sup(__e)),
       };
       let y = match __gift_fn_step2_c3d4(x, ...) {
           Ok(__v) => __v,
           Err(__e) => {
               __gift_fn_log_e5f6(&__e);
               break '__gift_try_0 Err(__gift_widen_sub_to_sup(__e));
           }
       };
       Ok(y)
   }
   ```
   Every `break` carries a `GFTSPAN2` entry mapping back to the exact `?` token in Gift source.

### 2.3 Tier 1: Lexical `with Handler { ... }` Evidence-Passing Transform

For a function `fn f(x: A) -> B ! E with Db + Clock + Tenant<'t>`:

1. **Evidence Vector Construction (`__GiftEv_<hash>`):**
   - `P3.5` collects all active Tier 1 effects in the function's resolved effect row, sorted canonically by `EffectDefId`.
   - ZST effects (`coherent handle` dictionaries, phantom Rank-2 `'t` `Tenant<'t>` brand proofs) are **omitted** from struct fields (zero bytes).
   - Runtime-stateful capabilities (`DbHandle`, `ClockHandle`, `TenantRuntimeCtx { tenant_id, principal_id, role_tag }`) become concrete, monomorphic fields in a stack-allocated evidence struct:
     ```rust
     // Synthesized for a concrete call chain; zero dyn Trait, zero heap alloc
     pub struct __GiftEv_9c4e120a77b1f033<'ev> {
         pub clock:  &'ev MonotonicClockImpl,   // concrete handler type!
         pub db:     &'ev mut PgTxHandle,       // concrete handler type!
         pub tenant: &'ev TenantRuntimeCtx,     // concrete runtime tenant metadata
     }
     ```
2. **Lexical `with Handler { body }` Lowering:**
   - Installing a lexical handler `with MyClock { body }` constructs a new stack-allocated child evidence struct `__GiftEv_child` on the stack, copying references to unaffected outer handlers and binding `.clock = &my_clock_inst`, then calls the monomorphized body with `&mut child_ev`.
   - **Scoped Shadowing & Tenant Law:** Because Leijen rows allow ordered duplicate labels for normal effects, installing a second `Clock` shadows the outer `Clock` in `child_ev` while leaving outer callers unaffected. For `Tenant`, `P2.0` statically rejects shadowing (`E-EFF-SHADOWED-TENANT`) unless explicitly entering a non-escaping `impersonate` block.
3. **Zero-Cost Sub-Row Projection:**
   - When `f` (with `Db + Clock + Tenant<'t>`) calls helper `g` (requiring only `Clock`), `P3.5` passes `&ev.clock` directly (or constructs a zero-cost stack slice struct `&__GiftEv_sub { clock: ev.clock }` which LLVM scalar-replaces into registers).

### 2.4 Tier 2A & 2B: Multi-Shot / Resumable Effects vs `!CPS` Barriers

#### A. Multi-Shot / Resumable Handler Discrimination (`P2.0` + `P3.5`)

Every user-defined `handle` for an algebraic `effect` is statically analyzed for its usage of the continuation `resume`:

| Continuation Usage Pattern | Classification | Lowering Strategy at `P3.5` | Linear / `StaleView` Constraint |
| :--- | :--- | :--- | :--- |
| **`resume` never called** (abortive handler, e.g., `Fail`) | **0-Shot (Tier 0)** | Monomorphic `Result<T, __GiftErrU_<hash>>` + labeled block | Linear tokens unwound via `ErrTrampoline` |
| **`resume(v)` called exactly once in tail position** | **Tail-Resumptive (Tier 1)** | Direct synchronous function call via `ev: &__GiftEv_<hash>` (zero CPS transform!) | Full MVS-2A `var` / `&mut` allowed |
| **`resume(v)` called at most once, non-tail or stored (`PersistedCps`, `Retry`, `Timeout`, `Parallel`/`Race`)** | **1-Shot Resumable (Tier 2A)** | Flat SSA state-machine split (`PersistedCps<S>`, Section 3) with affine `Cont` & `Abort(Cont)` on drop/cancel | `D<S>` auto-demotes to `StaleView<D<S>>`; `var` borrows across yield banned (`E-MVS-VAR-ESCAPE`) |
| **`resume(v)` called $> 1$ time (or inside a loop/branch duplicating `resume`)** | **Multi-Shot (Tier 2B)** | Delimited frame struct requiring `Clone` on every live local across the yield point | **Strictly banned** if ANY linear resource, `D<S>`, `DurableLease`, or `!Clone` local is live across the yield (`E-MVS-LINEAR-MULTI-SHOT`); banned in Zone A & `!CPS` |

#### B. `!CPS` Barrier Enforcement & Zero-Overhead Fast-Path

A `!CPS` barrier is introduced by:
- Entering Zone A (`core_m0` pure functions and `design` `on` state transitions),
- Entering a synchronous database transaction (`with Db.tx(...) { ... }`, which pushes `DbTxFrame` onto $\Sigma$),
- `@in_place` / `@no_alloc` hot-path regions and synchronous FFI callbacks (`extern fn`).

**Lowering Rules for `!CPS` Barriers:**
1. **Static Gate (`P2.0`):** If any expression inside a `!CPS` region invokes a Tier 2A or Tier 2B effect (e.g., `PersistedCps` yield, `Retry`, `Timeout`, `Events.await_*`, `parallel`, `race`), compilation fails immediately with **`E-EFF-CPS-IN-NONCPS`**.
2. **Evidence-Vector Stripping (`P3.5`):** Entering a `!CPS` barrier strips all Tier 2 CPS scheduler/continuation slots from the callee's `MonoKey.evidence_shape` and locks `MonoKey.cps_mode = CpsMode::Sync`.
3. **Guaranteed Yield-Free Codegen (`P4`–`P7`):** Because the entire transitive call graph under `!CPS` has `CpsMode::Sync`, `P4` skips state-machine splitting entirely, permits zero-copy `&mut` / `var` borrows and `D.reenter<S>(stale)` mutations inside `Db.tx`, and emits straight-line Rust-0 with **zero trampoline overhead**.

#### C. `parallel` / `race` Zero-Coloring Lowering

Inside Zone B/C (outside `!CPS`), structured `parallel { a, b }` and `race { a, b }` lower at `P3.5`/`P4` into a single **Structured Join State** inside the enclosing CPS state machine:
- Each branch is lowered to an inline child state machine (`BranchFrame_0`, `BranchFrame_1`) sharing the parent's immutable Rank-2 `'t` `Tenant<'t>` evidence (`TEN-PAR-1`) and disjoint `var` sets (`E-MVS-PARALLEL-VAR-RACE`).
- On `race` winner completion or `parallel` branch `Fail`/`Cancel`, every still-active sibling frame receives `Abort(Cont)`, executing its LIFO `compensate_stack` cleanly before the parent resumes (preserving the 4-way Outcome Lattice: `Ok | Fail | Cancel | Halt`).

### 2.5 Theorem 2.1 (Evidence-Passing Semantic Preservation & Zero-Vtable Guarantee)

*For every well-typed Gift v1.0 program accepted by `P1`–`P3`:*
1. *The `P3.5` evidence-passing transform $\llbracket \cdot \rrbracket_{\text{ev}}$ preserves small-step operational semantics of $\lambda_{\text{Gift}}$ (Doc `20`) up to administrative ZST erasure.*
2. *Every emitted function in `core_m0` (Zone A) contains **zero** `dyn` trait objects, **zero** heap allocations for effect dispatch, and **zero** `unsafe` blocks.*

**Proof Sketch:**
1. *Tier 0 (`Fail`):* Labeled-block `break '__gift_try_i Err(widen(e))` transfers control directly to the dynamically nearest enclosing lexical `catch`/`on_err` frame—identical to Leijen's 0-shot abort rule—while `ErrTrampoline` executes the exact LIFO drop sequence of `LiveLinearSet`.
2. *Tier 1 (Tail-Resumptive):* Because `resume(v)` appears strictly once in tail position, the continuation $K$ is the identity frame; passing `&ev` directly and returning `v` is $\beta$-equivalent to capturing and immediately invoking $K(v)$.
3. *Zone A Zero-Vtable:* `P3.0` (`E-EFF-ZONE-A-VIOLATION`) restricts Zone A to Tier 0 (`Fail`) and pure `coherent handle` Tier 1 effects. Tier 0 lowers to monomorphic `__GiftErrU_<hash>` enums; `coherent handle` lowers to static ZST calls (`size_of == 0`). Hence zero `dyn` pointers exist in `core_m0`. $\blacksquare$

---

## 3. `PersistedCps<S>` State-Machine Splitting & `GSP2` Frame Transform (`P4`–`P7`)

Durable workflows in Gift v1.0 (`std.durable`) are authored in direct style and automatically compiled by `P4` (`gift-memir`) and `P7` (`gift-codegen-rust`) into crash-recoverable, rolling-upgrade-safe state machines serialized in the **`GSP2`** wire format.

### 3.1 Exact SSA Live-Variable Analysis & State-Machine Splitting (`P4`)

Given a `MonoCirBody` with `cps_mode == CpsMode::PersistedCps(wf_id)`:

#### Step 1: Identify Suspension Cut Points & Assign Position-Independent State Names
- Locate every Tier 2A suspension terminator $p \in P_{\text{yield}} = \{p_1, \dots, p_k\}$ (e.g., `Durable.sleep`, `Events.await_*`, `E2.dispatch`, `parallel`/`race` join, or call to another `PersistedCps` callee).
- Split each basic block containing $p$ immediately **after** $p$, creating:
  - Pre-yield block $b_{\text{pre}}(p)$ ending in `CpsSuspend { yield_expr, next_state, resume_bb }`, and
  - Resume entry block $b_{\text{res}}(p)$ beginning with SSA resume parameter $r_p : T_{\text{res}}(p)$.
- **Zero Positional Integer Wire Tags:** Assign each suspension point a deterministic, human-readable, position-independent `state_name: Str<64>`:
  - If the user wrote an explicit step label or `states {}` tag (e.g., `AwaitPayment`), use it verbatim.
  - Otherwise, derive a deterministic canonical name from `(fn_short_name, enclosing_match_arm_or_step_id, step_effect_name)` (e.g., `"checkout::step_2_await_approval"`), verified unique within the workflow and recorded in `schema.lock`. Reordering unrelated non-yielding code never shifts wire tags.

#### Step 2: Exact Backward SSA Liveness Fixed-Point Equations

Let $\text{CFG} = (B, E_{\text{cfg}})$ be the split SSA control-flow graph of the workflow body. For every basic block $b \in B$:
- $\text{use}(b)$: set of SSA values read in $b$ before being defined in $b$ (including values captured by active `compensate` closures reachable from $b$).
- $\text{def}(b)$: set of SSA values defined in $b$ (including block parameters).
- $\text{phi\_use}(b \to s)$: SSA arguments passed along edge $b \to s$ to block parameters of $s$.

Compute the least fixed point of the standard backward dataflow equations (iterating over blocks in deterministic postorder):
$$\text{live\_out}(b) \;=\; \bigcup_{s \in \text{succ}(b)} \Big( (\text{live\_in}(s) \setminus \text{params}(s)) \;\cup\; \text{phi\_use}(b \to s) \Big)$$
$$\text{live\_in}(b) \;=\; \text{use}(b) \;\cup\; \big( \text{live\_out}(b) \setminus \text{def}(b) \big)$$

Let $\text{live\_in}^*(b)$ be the converged fixed point. For every suspension point $p \in P_{\text{yield}}$ with resume block $b_{\text{res}}(p)$ and resume value $r_p$:
$$\text{frame\_locals}(p) \;=\; \text{live\_in}^*\!\big(b_{\text{res}}(p)\big) \setminus \{r_p\}$$

**Theorem 3.1 (Soundness & CFG-Minimality of $\text{frame\_locals}(p)$):**
1. *Soundness:* Every SSA value defined before $p$ and potentially used on any path after $b_{\text{res}}(p)$ (including on any `Fail`/`Cancel` `compensate` unwind path) is in $\text{frame\_locals}(p)$.
2. *CFG-Minimality:* Removing any $v \in \text{frame\_locals}(p)$ leaves at least one syntactically reachable CFG path from $b_{\text{res}}(p)$ with an undefined SSA use. $\blacksquare$

#### Step 3: Persistability & Borrow-Across-Yield Audit (`P4`)

For every $p \in P_{\text{yield}}$ and every $v \in \text{frame\_locals}(p)$ with type $\tau_v$:
1. **Borrows / `var` refs:** If $\tau_v$ is a borrow (`&T`, `&mut T`, `var` reference), reject with **`E-MVS-VAR-ESCAPE`**.
2. **Secrets (`!Persist`):** If `contains_secret(τ_v)` is true (Doc `18` `REF-SECRET-2`), reject with **`E-IFC-SECRET-PERSIST`** (secrets may never be written to `GSP2` durable storage).
3. **`!CPS` Barrier Check:** Verify `DbTxFrame ∉ Σ(p)` (already gated by `E-EFF-CPS-IN-NONCPS`).
4. **Codec Check:** Verify `CoherenceIndex::resolve(Codec, [τ_v_decayed])` succeeds so every persisted local serializes deterministically into `GFCBOR1`.
5. **Recursive Callee Frame Boxing:** Build the CPS callee containment graph across `PersistedCps` functions. Acyclic child callees are embedded **inline** in the parent frame enum (zero heap allocation). Only back-edges inside a Tarjan SCC of mutually recursive CPS workflows wrap the child frame in `Box<CalleeFrame>` (deterministic feedback set identical to `gift-memir/src/layout.rs`).
6. **Zero-Yield Fast Path:** Before allocating or persisting any `GSP2` frame, the generated entry stub runs the initial segment synchronously; if the workflow completes without hitting any $p \in P_{\text{yield}}$, zero `GSP2` I/O occurs.

### 3.2 Automatic `StaleView<D<S>>` Demotion Across Yield Boundaries

A persistent `design D(id: Id) in Db` handle $x : D\langle S \rangle$ represents a live, transactionally verified row snapshot. Across a `PersistedCps` suspension (which may last hours or days), another transaction may have mutated or transitioned that row. Therefore, `P4` applies the **Environment Decay Transform** $\text{decay}(\Gamma)$ at every $p \in P_{\text{yield}}$ (matching Doc `41` §2.2 `[TS-CPS-2]`):

$$\text{decay}\!\big(\Gamma(x) = (D\langle S \rangle,\, \text{mut},\, \text{Owned},\, \text{Verified})\big) \;\longmapsto\; \big(\text{StaleView}\langle D\langle S \rangle \rangle,\, \text{Let},\, \text{Owned},\, \text{StaleView}\big)$$

#### Exact Lowering of `StaleView<D<S>>` into `GSP2` & `D.reenter<Target>(stale)`

1. **Compact Wire Representation:**
   When `x: D<S>` is live in $\text{frame\_locals}(p)$, `P4` does **not** serialize a mutable shadow copy of the entire database row. Instead, `x` is demoted to:
   ```rust
   // Wire representation inside GSP2 locals_cbor (erased phantom `'t` brand)
   pub struct __GiftStaleViewWire<Id> {
       pub entity_id:  Id,
       pub state_tag:  u16,    // verified state_tag at yield time
       pub version:    i64,    // optimistic concurrency version at yield time
       pub snap_proj:  ...,    // ONLY read-only fields projected after yield or in `compensate`
   }
   ```
2. **Post-Yield Mutation Ban:** Any attempt to call an `on` transition or mutate `x` after $p$ is statically rejected with **`E-STATE-STALE-ACROSS-YIELD`**. Read-only projections of fields in $\text{Fields}(D, S)$ remain legal via `snap_proj` (`[T-STATE-PROJ]`).
3. **Linear Consumption via `D.reenter<Target>(stale)` (`E-STATE-STALE-CONSUMED`):**
   To mutate `D` after resuming, the workflow must enter a `!CPS` `with Db.tx(...)` block and consume `stale` linearly via `D.reenter<Target>(stale, mode)`:
   - **Static Linearity (`P2.5` / `P4`):** `stale` is moved by value (`Own`) into `reenter`; reusing `stale` later on the same path fails with **`E-STATE-STALE-CONSUMED`**. (Any enclosing `compensate` block receives its own immutable `x_comp` snapshot captured prior to `reenter`, as proven in Doc `41` §2.2.)
   - **Lowered SQL inside `Db.tx` (`P7`):**
     ```sql
     SELECT state_tag, version, payload_cbor
       FROM gift_<design>
      WHERE tenant_id = $1 AND entity_id = $2
        FOR UPDATE;
     ```
     Followed by runtime verification:
     - If `row.state_tag != Target.TAG` (or under `.StrictVersion`, `row.version != stale.version`): return `Err(__GiftErrU_::StaleState(StaleState { expected_ver, actual_ver, actual_state }))`.
     - Otherwise: return a freshly verified `D<Target>` handle confined strictly to the lexical `!CPS Db.tx` scope.

### 3.3 `CpsTenantHeader` Cryptographic MAC Binding & Resume Decode Gate

Because Rank-2 tenant brands `'t` are zero-sized compile-time phantoms erased on the wire, `P7` wraps every `GSP2` snapshot in a **`CpsTenantHeader`** authenticated with a keyed `BLAKE3` MAC (`TEN-CPS-3`, Doc `41` §2.3):

#### MAC Formula & Domain Separation

```text
CpsTenantHeader (Fixed 136-byte Binary Prefix + Variable Length-Prefixed IDs):
  magic:          [u8; 4]   = b"GSP2"           // 0x47 0x53 0x50 0x32
  wire_version:   u8        = 0x02              // GSP2 format version
  flags:          u8                            // bit 0: has_pinned_flags; bit 1..7: reserved (0)
  role_tag:       u16                           // Session<out Role> discriminant
  epoch:          u64       (little-endian)     // workflow schema epoch at checkpoint creation
  fence_token:    u64       (little-endian)     // monotonic storage FencingToken
  frame_hash:     [u8; 32]                      // BLAKE3("GIFT:CPS:FRAME:V2\0" || canonical_cfg_and_locals)
  tenant_id:      [u8; 16]                      // UUIDv7 / 128-bit TenantId t_0
  principal_id:   [u8; 16]                      // 128-bit PrincipalId p_0
  wf_id_len:      u16       (little-endian, <= 64)
  wf_id_bytes:    [u8; wf_id_len]               // UTF-8 workflow_id (Str<64>)
  tenant_mac:     [u8; 32]                      // Keyed BLAKE3 authentication tag
```

The 32-byte `tenant_mac` is computed under the cluster's rotated CPS HMAC/BLAKE3 key $k_{\text{cps}}$ (key-ID tracked via envelope KMS metadata):
$$\text{tenant\_mac} \;=\; \text{BLAKE3\_KEYED}\!\Big(k_{\text{cps}},\; \text{"GIFT:CPS:TENANT:V1\textbackslash 0"} \,\|\, \text{wf\_id} \,\|\, t_0 \,\|\, p_0 \,\|\, \text{le16}(R) \,\|\, \text{le64}(\text{epoch}) \,\|\, \text{frame\_hash}\Big)$$

*(Note: Binding `wf_id`, `t_0`, `p_0`, `R` satisfies Doc `41` `TEN-CPS-3`; extending the authenticated transcript with `epoch` and `frame_hash` additionally prevents cross-epoch frame splicing attacks.)*

#### Mandatory 3-Step Resume Decode Gate (Executes **Before** Any User `locals_cbor` Decode)

When a worker claims a parked `GSP2` blob, `gift-runtime` executes the following non-bypassable gate:
1. **Constant-Time MAC & Tenant-Routing Check:**
   - Recompute `expected_mac` and compare against `header.tenant_mac` using constant-time equality (`ct_eq`).
   - Verify `worker_claimed_tenant == header.tenant_id`.
   - **On any mismatch:** Immediately abort **before** parsing `locals_cbor`, emit a `GFAUDIT1` security alert, and return **`Halt(TenantIsolationViolation)`**.
2. **Capability & Lease Re-Verification:**
   - Invoke `DurableLease<Role, Tenant>.reverify(header.tenant_id, header.principal_id, header.role_tag)`.
   - **If principal/lease was revoked while parked:** Do **not** resume forward user code. Transition immediately to **`Cancel(wf_id, .LeaseRevoked)`** and unwind `compensate_stack` in LIFO order under the narrowly scoped **`SystemCompensateCap<t_0>`** (which binds `SET LOCAL app.tenant_id = t_0`, forbids forward steps, and forbids `impersonate`).
3. **Fresh Rank-2 Brand Injection:**
   - Open a fresh existential tenant brand $\exists 't_2$ in the resume dispatcher, bind `TenantRuntimeCtx { tenant_id: t_0, principal_id: p_0, role_tag: R }`, and only then decode `locals_cbor` and re-brand restored `StaleView<D<S>>` handles to `'t_2`.

### 3.4 Complete Deterministic `GSP2` Wire Frame Layout

Immediately following `CpsTenantHeader`, the `GSP2` payload is encoded in **RFC 8949 Deterministic CBOR (`GFCBOR1`)** (canonical map-key ordering by shortest-then-lexicographic byte order, minimal integer lengths, zero indefinite-length arrays/maps, zero floating-point NaN payloads):

```text
GSP2 Envelope (Complete Wire Format):
┌──────────────────────────────────────────────────────────────────────┐
│ 1. CpsTenantHeader (magic="GSP2", ver=2, flags, role_tag, epoch,     │
│    fence_token, frame_schema_hash[32], tenant_id[16],                │
│    principal_id[16], wf_id, tenant_mac[32])                          │
├──────────────────────────────────────────────────────────────────────┤
│ 2. Payload Length (u32 LE) + Payload Integrity Digest (BLAKE3[32]    │
│    over bytes of Section 3 below, keyed by k_cps)                    │
├──────────────────────────────────────────────────────────────────────┤
│ 3. GFCBOR1 Canonical Map (integer keys 1..=4 in strictly asc order): │
│    1 => state_name:       tstr (<= 64 bytes, position-independent)   │
│    2 => pinned_flags:     bstr (Zone B std.flags eval_pinned snap)   │
│    3 => compensate_stack: array of CompensateFrame:                  │
│          { 1: epoch (u64),                                           │
│            2: action_id (tstr <= 64 bytes),                          │
│            3: args_cbor (bstr, GFCBOR1 self-contained args) }        │
│    4 => locals_cbor:      bstr (GFCBOR1 map of live frame locals:    │
│          { field_wire_name_or_tag => canonical_value, ... })         │
└──────────────────────────────────────────────────────────────────────┘
```

#### Exact `frame_schema_hash` Construction (Span-Free, SCC-Stratified)

`frame_schema_hash` is computed at `P4` as:
$$\text{frame\_schema\_hash} \;=\; \text{BLAKE3}\!\Big(\text{"GIFT:CPS:FRAME:V2\textbackslash 0"} \,\|\, \text{encode}\big(\text{CanonicalFrameSchema}\big)\Big)$$
where `CanonicalFrameSchema` is a `BTreeMap`-ordered record containing:
1. Workflow `CanonicalPath` and `epoch`.
2. Sorted list of all suspension points `(state_name, yield_effect_sig, T_res_canonical_type, sorted_live_local_wire_specs)`.
3. Canonical CFG adjacency list over `state_name` cut points (edges between yield states).
4. Sorted list of `compensate` action signatures `(action_id, args_canonical_type)`.
5. Hashes of all Zone A `must` invariants active at each cut point.
6. Transitive `frame_schema_hash` digests of all inline/boxed child `PersistedCps` frames (computed bottom-up on the SCC condensation DAG; for cyclic SCCs, sorted strongly-connected component canonical fingerprint).

**Key Property:** Renaming local helper variables, reformatting whitespace, adding comments, or moving functions across files **never** changes `frame_schema_hash`—preventing spurious Tier III migrations on refactors.

### 3.5 Flat Trampoline Lowering in Rust-0 (`P7`)

`P7` lowers every `PersistedCps<S>` workflow into a self-contained enum `__GiftCpsFrame_<wf>` and a flat `loop { match __frame }` trampoline that satisfies `rustc`'s standard NLL borrow checker with **`#![forbid(unsafe_code)]`**:

```rust
// Generated in dist_m2 (illustrative structure of P7 output; zero unsafe)
pub enum __GiftCpsFrame_Checkout {
    Start { req: CheckoutReq },
    AwaitPayment {
        order_stale: __GiftStaleViewWire<OrderId>,
        amount: __GiftQtyI128,
        // Option<T> slots allow .take() without partial-move NLL errors
    },
    AwaitCapture {
        order_stale: __GiftStaleViewWire<OrderId>,
        payment_ref: Str64,
    },
    Done,
}

pub fn __gift_cps_step_Checkout(
    frame: &mut __GiftCpsFrame_Checkout,
    resume_input: CpsResumeInput,
    ev: &mut __GiftEv_Checkout<'_>,
) -> CpsStepOutcome<CheckoutResult, __GiftErrU_Checkout> {
    loop {
        match core::mem::replace(frame, __GiftCpsFrame_Checkout::Done) {
            __GiftCpsFrame_Checkout::Start { req } => {
                // Synchronous segment (zero-yield fast path if no suspend reached)
                // ...
                *frame = __GiftCpsFrame_Checkout::AwaitPayment { order_stale, amount };
                return CpsStepOutcome::Suspend(SuspendCmd::AwaitEvent("payment_settled"));
            }
            __GiftCpsFrame_Checkout::AwaitPayment { order_stale, amount } => {
                let evt: PaymentEvt = resume_input.expect_event()?;
                // Inside !CPS Db.tx: linear consumption of order_stale via D.reenter
                // ...
            }
            // ...
            __GiftCpsFrame_Checkout::Done => unreachable!("polled completed CPS frame"),
        }
    }
}
```

Using `core::mem::replace(frame, Done)` moves the current state's owned locals out cleanly by value, eliminating borrow-checker conflicts across `loop` iterations without `Option::unwrap()` panics or `unsafe`.

### 3.6 Axiom A2 Rolling-Upgrade Compatibility & `SchemaLens` / `CpsMigration` Upcasting

During a rolling deploy from epoch $N$ to epoch $N+1$ (where both $N$ and $N+1$ pods run concurrently against the same Postgres database), `P5` (`gift-causal`) diffs the current workflow against `schema.lock` and emits a deterministic **`Gsp2ResumeDispatcher`** in `P7` implementing the 4-tier compatibility lattice (Doc `14` §4.2):

| Compatibility Tier | Trigger Condition (`P5` Diff) | Generated `P7` Dispatch Code | Verification Gate (`P6`) |
| :--- | :--- | :--- | :--- |
| **Tier 0: `Identical`** | `header.frame_schema_hash == CURRENT_HASH` | Direct decode into `__GiftCpsFrame_Current` | None needed |
| **Tier I: `AutoUpcast`** | Identical yield CFG, identical `compensate` signatures, unchanged `must` invariants; only trailing optional/defaulted locals or unreachable new yield points added | Auto-generated pure `fn upcast_vN_to_vN1(old: Frame_N) -> Frame_N1` filling defaulted/optional fields | Automatically sound by structural induction |
| **Tier II: `SchemaLens` / `CpsMigration` Upcast** | Identical yield CFG, but live locals renamed, split, merged, or type-widened | Calls user-supplied `coherent handle for CpsMigration<W_N, W_N1>::upcast` (or field-level `SchemaLens<Old, New>::upcast`) | `P6` (`gift-verify`) proves `upcast` is total, pure (zero `E2` effects), and preserves all Zone A `must` invariants of $W_{N+1}$ |
| **Tier III: `DrainCutover`** | Added/removed/reordered `E2` step, altered `compensate` block, or strengthened Zone A `must` invariant | 1. While `now < drain_deadline`: routes `epoch == N` to retained `v_prev` step function embedded in `N+1` binary (`N` workers never claim `epoch > N`).<br>2. After `drain_deadline`: invokes verified `CpsMigration::cutover(old)` returning `.Upcast(new_frame)` \| `.CompensateAndRestart` \| `.Quarantine(reason)`. | `P6` proves `.Upcast` target satisfies $W_{N+1}$ `must` invariants; `P5` rejects long-lived Tier III workflows lacking `cutover` (`E-COMPAT-CPS-LONGLIVED-NO-CUTOVER`) |

#### Atomic Upcast + Outbox Commit Protocol (Preserving Axiom A2)

Every `Gsp2ResumeDispatcher` transition executes inside a **single ACID Postgres transaction**:
```sql
-- Guarded by monotonic storage fence_token (prevents zombie worker split-brain)
UPDATE gift_cps_workflows
   SET epoch = $new_epoch,
       fence_token = fence_token + 1,
       gsp2_blob = $new_gsp2_bytes
 WHERE tenant_id = $t_0
   AND workflow_id = $wf_id
   AND fence_token = $expected_fence;
-- Enqueue E2.Outbox (PENDING) or update gift_idempotency in the EXACT SAME TX!
```
If a workflow upcasts from epoch $N$ to $N+1$ and later fails, its `compensate_stack` entries still carry `{ epoch: N, action_id, args_cbor }`. The runtime dispatches each entry against the immutable **L4 `CompensateRegistry`** keyed by `(epoch, action_id)`, guaranteeing epoch-$N$ compensation arguments are **never** misinterpreted by epoch-$(N+1)$ logic.

#### Theorem 3.2 (Cross-Epoch Axiom A2 Crash-Equivalence Preservation)

*Let $\mathcal{T}_{\text{cps}}$ be the `P4`–`P7` state-machine splitting and `GSP2` transform. For any durable workflow $W$ executing across rolling epochs $\{N, N+1\}$ under arbitrary process crashes, lease expirations, and `Tier I`/`II`/`III` upcasts:*
1. *(Weak Bisimulation)* Every observable external `E2` effect trace and committed `Db` state produced by the split `GSP2` trampoline is weakly bisimilar ($\approx$, modulo internal idempotent retry stuttering) to a crash-free direct-style execution of $W$.
2. *(Tenant & Linear Safety)* No `GSP2` resume ever decodes cross-tenant locals (`CpsTenantHeader` MAC gate) or mutates a stale entity without passing through linear `D.reenter<S>` optimistic `(state_tag, version)` verification.
3. *(Invariant Preservation)* Every `Tier I` auto-upcast, `Tier II` `SchemaLens`/`CpsMigration` upcast, and `Tier III` `.Upcast` cutover preserves all Zone A `must` invariants of epoch $N+1$ (discharged at `P6`), while `.CompensateAndRestart` restores pre-workflow conservation via epoch-pinned `CompensateRegistry` unwinding. $\blacksquare$

---

## 4. End-to-End Worked Lowering Trace (Gift $\to$ `P3.5` $\to$ `P4` $\to$ `P7`)

To verify zero ambiguity across all three pillars simultaneously, consider a compact Gift v1.0 durable refund workflow combining `Money<C>` (`Qty<D, S>`), `Str<M + N>`, `RelPlan<Row, Postgres>`, `coherent handle`, `Fail<E1 | E2>`, `!CPS Db.tx`, `PersistedCps<S>`, `StaleView<D<S>>`, and `CpsTenantHeader`:

```gift
fn approve_refund<C: Currency>(
    order_id: OrderId,
    prefix: Str<8>,
    note: Str<32>,
) -> Money<C> ! DbErr | StaleState | AuthErr
  with Db + Events + Tenant<'t> + Durable
{
    let full_note: Str<40> = prefix + note                          // Str<8 + 32>
    let paid_orders = Order.query()
        |> filter(_.id == order_id && _.status == .Paid)            // RelPlan<Order, Postgres>
        |> take(1)

    let order: Order<Paid> = with Db.tx(idempotency: order_id) {    // !CPS barrier
        Order.load<Paid>(order_id)?                                 // Fail<DbErr | StaleState>
    }
    let refund_amt: Money<C> = order.total_in<C>()                  // Qty<DimCurrency<C>, C.SCALE>

    // --- PersistedCps Suspension Point ("approve_refund::await_mgr") ---
    // `order` auto-decays: Order<Paid> -> StaleView<Order<Paid>>!
    let approval = Events.await_approval(order.id, full_note)

    with Db.tx(idempotency: approval.id) {                          // !CPS barrier
        let live: Order<Paid> = Order.reenter<Paid>(order)?         // linear consumption of StaleView
        live.mark_refunded(approval.id, refund_amt)?
    }
    refund_amt
}
```

### Pass-by-Pass Lowering Trace

| Pass | Transformation Applied | Exact Output Artifact |
| :--- | :--- | :--- |
| **`P1.5`** | Polymorphic recursion check on `approve_refund<C>` | Non-cyclic SCC; zero positive cycles $\implies$ passes `E-TYP-POLY-RECURSION`. |
| **`P2.0` / `P2.5`** | Effect row & typestate check | Verifies `Events.await_approval` is **outside** both `!CPS Db.tx` blocks; `order` decays to `StaleView<Order<Paid>>` after yield; `Order.reenter<Paid>(order)` consumes `order` linearly (`E-STATE-STALE-CONSUMED` checked). |
| **`P3.5` (Quotation)** | `RelPlan<Order, Postgres>` quotation | Quotes `_.id == order_id && _.status == .Paid`, injects mandatory `TEN-REL-2` `tenant_id = $1`, emits static SQL template `SELECT ... FROM gift_order WHERE tenant_id = $1 AND id = $2 AND status = 2 LIMIT 1`. |
| **`P3.5` (Mono & Erasure)** | `MonoKey` canonicalization for `C = Usd` and `C = Eur` | Both `Money<Usd>` and `Money<Eur>` erase to `__GiftQtyI128(i128)` with `C.SCALE` passed as runtime `u8`; `Str<8> + Str<32> -> Str<40>` lowers to non-generic `str_concat_slice`; `coherent handle` for `Currency` erases to ZST (`size_of == 0`); error union `DbErr \| StaleState \| AuthErr` normalizes to single monomorphic enum `__GiftErrU_<16_hex>`. |
| **`P3.5` (Evidence)** | Evidence-passing transform | Synthesizes stack evidence struct `__GiftEv_<hash> { db: &mut PgHandle, events: &EventsHandle, tenant: &TenantRuntimeCtx }` (zero `dyn`, zero heap alloc). Strips CPS slots inside both `!CPS Db.tx` blocks. |
| **`P4` (CPS Split)** | Backward SSA liveness at `approve_refund::await_mgr` | Computes $\text{frame\_locals} = \{\text{order\_stale}: \text{StaleView}\langle\text{Order}\langle\text{Paid}\rangle\rangle,\; \text{refund\_amt}: \text{QtyI128}\}$. Drops `prefix`, `note`, `full_note`, `paid_orders` (dead after yield!). Computes span-free `frame_schema_hash`. |
| **`P7` (Rust-0)** | Codegen in `dist_m2` | Emits `__GiftCpsFrame_ApproveRefund` enum, flat `loop { match core::mem::replace(...) }` trampoline, `CpsTenantHeader` keyed-`BLAKE3` MAC gate, `GFCBOR1` codec, and `Gsp2ResumeDispatcher` (`Identical` / `Tier I` / `Tier II` / `Tier III`). Zero `unsafe`, zero vtables. |

---

## 5. Cross-Document Consistency & Zero-Drift Verification Matrix

| Spec Invariant | Upstream Source | Enforcement in This Spec (`49_`) | Status |
| :--- | :--- | :--- | :--- |
| **`E-TYP-POLY-RECURSION`** static check (`P1.5`) + `MAX_MONO_DEPTH = 32` (`P3.5`) | Doc `15`, Doc `44` #23 | §1.2, §1.6 Theorem 1.1 | **Locked** |
| **`coherent handle` ZST (`size_of == 0`)** & zero `dyn` in `core_m0` | Doc `15`, `ADR-025` | §1.3, §2.5 Theorem 2.1 | **Locked** |
| **`Qty<D, S>` & `Str<M + N>`** zero-`unsafe` index erasure & >40 SSA inner split | Doc `40`, `ADR-026` | §1.1, §1.4 | **Locked** |
| **`RelPlan<Row, B>`** pure quotation + `TEN-REL-2` pre-RRF RLS injection | Doc `43` §3, Doc `18` | §1.5 | **Locked** |
| **`Fail<E1 \| E2>`** monomorphic `Result<T, __GiftErrU_<hash>>` + labeled blocks | Doc `39`, `gift-memir` | §2.2 | **Locked** |
| **`!CPS` barriers** (`Db.tx`, Zone A) $\to$ `E-EFF-CPS-IN-NONCPS` + `Sync` fast path | Doc `41`, Doc `44` #52 | §2.4.B | **Locked** |
| **`StaleView<D<S>>` auto-demotion** + linear `D.reenter<S>` (`E-STATE-STALE-CONSUMED`) | Doc `41` §2.2, Doc `44` #47–48 | §3.2 | **Locked** |
| **`CpsTenantHeader` keyed-`BLAKE3` MAC** (`"GIFT:CPS:TENANT:V1\0"`) + 3-step Resume Gate | Doc `41` §2.3, Doc `18` `TEN-CPS-3` | §3.3 | **Locked** |
| **`GSP2` wire layout** (`GFCBOR1`, position-independent `state_name`, `frame_schema_hash`) | Doc `14` §4.1, `ADR-029` | §3.4 | **Locked** |
| **Axiom A2 rolling upgrade** (`Tier I` / `Tier II` `SchemaLens` / `Tier III` drain+cutover) | Doc `14` §4.2–4.4 | §3.6 Theorem 3.2 | **Locked** |
| **`+0 LOC` Wall 2 (`gift-verifier`) TCB** | `ADR-013`, Doc `42` | §0.1, all transforms discharge outside Wall 2 | **Locked** |
