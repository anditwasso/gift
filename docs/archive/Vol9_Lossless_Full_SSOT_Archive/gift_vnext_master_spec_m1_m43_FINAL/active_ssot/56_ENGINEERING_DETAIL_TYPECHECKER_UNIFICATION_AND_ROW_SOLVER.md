# 56. Engineering Detail: `gift-check` Typechecker, Unification, Row/Error, Dimensional & SCC Inference Engines (`P1.0`–`P2.0`)

> **Document ID:** `56_ENGINEERING_DETAIL_TYPECHECKER_UNIFICATION_AND_ROW_SOLVER.md`  
> **Milestone:** Milestone 38 — Deep Compiler Engineering Detail (Pure Design Only, Zero Rust Implementation)  
> **Authoritative Upstream Locks:**  
> - `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` (Declarative/Bidirectional Typing, ACI Error Unions, SCC & Skolem Rules)  
> - `40_AUDIT_FLOW_SMT_ARITHMETIC_AND_DIMENSION_RULES.md` (Flow-SMT, Free Abelian Dimensions $\mathbb{Z}^{(\mathcal{B})}$, Presburger `QF_LIA` Stratification)  
> - `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (105-Code Diagnostic Constitution v2)  
> - `46_FULL_STACK_IR_ARCHITECTURE_HIR_CIR_MEMIR_M0ANF.md` (`L0-HIR` $\to$ `L1-CIR` Target-Independent Core IR)  
> - `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md` (Salsa 2022 Query DAG & `GFI1 v2` 4-Hash Early Cutoff)  
> **Constitutional Budget:** **`+0` global keywords** (frozen at 30) · **`+0` `@` tokens** · **`+0` top-level constructs** (frozen at 7) · **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB** · **Zero `.rs` implementation** (Law 2).

---

## 0. Architectural Position & Internal Pipeline of `gift-check` (`P1.0`–`P2.0`)

`gift-check` is the sole semantic authority that lowers a syntax-desugared module `L0-HIR` into the explicitly typed, canonical System-F + Effects + Dimensions Core IR **`L1-CIR`** and emits the deterministic **`GFI1 v2`** Section `0x0001 TYPE_EFFECT_TABLE` interface hash. By the Golden Architectural Law (`Doc 46`), **zero** downstream pass (`L1-MemIR`, `M0-ANF`, `GFIR1`, `Rust-0`, `LLVM`, `GFVM1`) is permitted to infer types, normalize error unions, select `coherent handle` dictionaries, or solve dimensional/length equations.

### 0.1 Sub-Phase Decomposition (`P1.0`–`P2.0`)

```text
  L0-HIR (Module M) + Imported GFI1 v2 Skeletons + Global CoherenceIndex Θ
         │
         ▼  P1.0 — Boundary Registration & Structural Pre-Checks
  ┌─────────────────────────────────────────────────────────────────────────┐
  │ 1. Fixed-point name resolution & visibility lattice (Doc 48 §1)         │
  │ 2. Register immutable `export*` signatures; enforce                     │
  │    `E-TYP-EXPORT-SIG-REQUIRED` & `E-VIS-PRIVATE-TYPE-IN-EXPORT`         │
  │ 3. Verify `G_embed` acyclicity via Tarjan SCC (`E-TYP-ERR-EMBED-CYCLE`) │
  │ 4. Build intra-module private call graph G_priv(M) & reverse-topo SCCs  │
  └─────────────────────────────────────────────────────────────────────────┘
         │
         ▼  P1.1–P1.3 — Per-SCC Coupled Type, Row, Error, Dim & Len Solver
  ┌─────────────────────────────────────────────────────────────────────────┐
  │ For each private SCC C_i (leaves -> roots), then each `export*` body:   │
  │  • P1.1: Bidirectional (`⇒`/`⇐`) constraint generation + provenance     │
  │  • P1.2: Coupled constraint solving:                                    │
  │          (a) Level-based HM union-find + single-pass occurs/skolem chk  │
  │          (b) Remy/Leijen scoped row unification + shared-tail cycle chk │
  │          (c) ACI error-union bitset worklist + Maranget `catch` diff    │
  │          (d) 3-Tier `?` atom lifting (Identity -> ..SubErr -> Into)     │
  │          (e) Z^k Abelian dimension Gaussian/Euclidean pivot solver      │
  │          (f) Affine length extraction (`Str<M+N>`, `BoundedVec<T,N>`)   │
  │  • P1.3: MVS-2A value-restricted generalization, non-HOF row closure,   │
  │          deferred `Coherent(E<τ>)` bound lifting & blame diagnostics    │
  └─────────────────────────────────────────────────────────────────────────┘
         │
         ▼  P1.5 — Coherence, Polymorphic Recursion & Tier 1 QF_IDL/QF_LIA
  ┌─────────────────────────────────────────────────────────────────────────┐
  │ 1. Ordered Covered-Type orphan (`E-TYP-ORPHAN`) & overlap checks        │
  │ 2. `G_param(C)` positive-cycle check (`E-TYP-POLY-RECURSION`)           │
  │ 3. Stage 0/1/2 discharge of `AffineLenExpr` & flow-SMT arithmetic       │
  │    (`QF_IDL` SPFA -> `QF_LIA` Simplex -> `0x06 Farkas` witnesses)       │
  └─────────────────────────────────────────────────────────────────────────┘
         │
         ▼  P2.0 — Scoped Effect-Row, Non-CPS & `!Persist` Firewall -> L1-CIR
  ┌─────────────────────────────────────────────────────────────────────────┐
  │ 1. Verify closed effect rows, `NonCps(ρ)` (`E-EFF-CPS-IN-NONCPS`),      │
  │    `Tenant` non-shadowing (`E-EFF-SHADOWED-TENANT`), role variance      │
  │ 2. Enforce `SKOLEM-PRIV-3` (`'t ∉ ftv(τ_out) ∪ ftv(E_out)`)             │
  │ 3. Enforce `CPS-ERR-UNION-1` (`E-CPS-ERR-UNION-LIVE-ACROSS-YIELD`)      │
  │ 4. Canonical α-renormalization -> emit L1-CIR + GFI1 v2 Section 0x0001  │
  └─────────────────────────────────────────────────────────────────────────┘
```

### 0.2 Unified Solver State Model (Target-Neutral Algebraic Data Model)

> **Notation (Law 2 — Pure Design Only):** All data structures and algorithms below use target-neutral algebraic notation (`record`, `data`, `|`, typed maps/vectors), independent of any concrete host language implementation.

```text
type TyId         = u32   -- Dense index into hash-consed TypeArena
type TyVarId      = u32   -- Deterministic per-SCC monotonic unification variable ID
type RowId        = u32   -- Dense index into hash-consed RowArena
type RowVarId     = u32   -- Deterministic per-SCC monotonic effect-row tail variable ID
type DimId        = u32   -- Dense index into canonical DimensionArena
type DimVarId     = u32   -- Deterministic per-SCC dimension unification variable ID
type LenId        = u32   -- Dense index into canonical AffineLenArena
type ErrAtomId    = u32   -- Dense per-module index of a canonicalized CanonTag
type ProvId       = u32   -- Dense index into append-only ProvenanceArena
type Level        = u32   -- Lexical binding depth; LEVEL_GENERIC = 0xFFFF_FFFF

record TypeCheckCtx {
  module_id:       ModuleId,
  current_level:   Level,                      -- Starts at 0 (top-level); 1 inside SCC; +1 per auth_scope / let-poly
  ty_arena:        HashConsArena<TyNode>,      -- Structural DAG sharing; never expanded to trees
  row_arena:       HashConsArena<RowNode>,
  dim_arena:       HashConsArena<DimExpr>,
  len_arena:       HashConsArena<AffineLen>,
  ty_vars:         Vec<TyVarSlot>,             -- Union-find table for value/brand/const metavars
  row_vars:        Vec<RowVarSlot>,            -- Union-find table for effect-row tails
  dim_vars:        Vec<DimVarSlot>,            -- Union-find table for Z^k dimension metavars
  err_atoms:       BiMap<CanonTagBytes, ErrAtomId>, -- Deterministic module-local error atom interner
  prov_arena:      Vec<ProvenanceNode>,        -- Blame-attribution DAG
  deferred_coh:    Vec<DeferredCoherence>,     -- Coherent(E<τ_args>, ProvId) obligations
  deferred_try:    Vec<DeferredTryLift>,       -- Deferred 3-tier `?` lifting obligations
  len_obligations: Vec<LenObligation>,         -- Extracted QF_IDL / QF_LIA constraints
  non_cps_rows:    Vec<(RowId, ProvId)>,       -- Rows constrained by `Db.tx` / `!CPS` barriers
  limits:          TypecheckLimits,            -- Loaded from `gift.toml [limits.typecheck]`
  diagnostics:     Vec<Diagnostic>
}
```

---

## 1. Level-Based Bidirectional HM Unification Engine (`P1.1`–`P1.3`)

### 1.1 Hash-Consed Type DAG & Deterministic Type-Variable ID Allocation

Every type in `gift-check` is stored as an immutable node in `ty_arena` (`HashConsArena<TyNode>`). Identical structural types share the same `TyId`, preventing exponential memory blowup on deeply nested generic instantiations.

```text
data TyNode =
  | Prim(PrimTy)                                  -- Bool, I8..I128, U8..U128, F64, Unit, Never, Char
  | Nominal(DefId, List<TyArg>)                   -- `type`, `design`, `opaque`, `Money<C>`, `Str<L>`, `BoundedVec<T, N>`
  | Qty(DimId, ScaleExpr)                         -- `Qty<D, S>` where ScaleExpr = ConstU8(0..38) | AssocScale(TyId) | Var(TyVarId)
  | Fn {
      params:  List<ParamTy>,                     -- Includes MVS-2A mutability bit (Let | Var)
      ret:     TyId,
      err:     ErrSetRef,                         -- Canonical ACI error union (or open SCC ErrVarId)
      eff:     RowId,                             -- Scoped Remy/Leijen effect row
      zone:    ZoneRef                            -- Z_A | Z_B | Z_C | ZoneVar(u32)
    }
  | Tuple(List<TyId>)
  | Array(TyId, LenId)                            -- Fixed-size `[T; N]` with linear LenId
  | ErrUnion(List<ErrAtomId>)                     -- Canonical CanonTagBytes-sorted nominal atom set (len >= 2)
  | Typestate(DefId, StateBitSet)                 -- `D<S>` where S ⊆ States(D), S != ∅
  | SecurityWrapped(TyId, ConfLevel, IntegLevel)  -- Mode 3 IFC: (Public|Secret) x (Verified|StaleView|Untrusted)
  | RigidParam(GenericParamId)                    -- Explicit `<T>` bound inside its own fn/type body
  | Skolem(SkolemId, Level, ProvId)               -- Rank-2 rigid tenant brand `'t_0` bound at exact lexical Level
  | GenVar(u32)                                   -- Generalized ∀-quantified binder index (0, 1, 2, ...) in PolyScheme
  | Var(TyVarId)                                  -- Unification metavariable (indirected through ty_vars union-find)

data TyArg =
  | TypeArg(TyId)
  | DimArg(DimId)
  | LenArg(LenId)
  | BrandArg(TyId)                                -- Rigid brand, Skolem, GenVar, or Var(Kind=Brand)
```

#### Deterministic `TyVarId` Allocation & Canonical $\alpha$-Renormalization for `GFI1 v2`

To guarantee **bit-for-bit reproducible `GFI1 v2` hashes** (`type_effect_hash`, SHA-256) across operating systems, compiler runs, and multi-threaded Salsa query workers:

1. **Isolated Per-SCC / Per-Item Reset:** Each SCC $C_i$ (and each `export*` item body) runs with a **fresh, zero-based** `TyVarId`, `RowVarId`, and `DimVarId` counter (`next_ty_var = 0`, `next_row_var = 0`, `next_dim_var = 0`). Parallel checking of independent `export*` bodies never shares mutable counter state.
2. **Deterministic Traversal Order:** Within an SCC $C_i$, functions are sorted strictly ascending by `(ModuleId, HirId)`. Within each function body, `L0-HIR` nodes are visited in deterministic left-to-right AST preorder. No `HashMap` iteration ever allocates a metavariable; all symbol tables use `BTreeMap` or `HirId`-indexed dense vectors.
3. **Canonical $\alpha$-Renormalization (`canonicalize_scheme`):** When generalizing a finished signature (or serializing any polymorphic `export*` signature into `GFI1 v2` Section `0x0001`), `gift-check` performs a single leftmost-occurrence preorder walk over `(params, ret, err, eff, bounds)` mapping each distinct generalized variable (`TyVarId`, `RowVarId`, `DimVarId`, `GenericParamId`) to contiguous dense indices `GenVar(0), GenVar(1), ...`:
   ```text
   fn canonicalize_scheme(scheme_raw: RawScheme) -> CanonScheme:
     remap_ty  = EmptyMap<TyVarId, u32>()
     remap_row = EmptyMap<RowVarId, u32>()
     remap_dim = EmptyMap<DimVarId, u32>()
     next_ty = 0; next_row = 0; next_dim = 0

     -- Walk strictly in Return-First canonical order:
     -- 1. param types left-to-right
     -- 2. return type
     -- 3. canonicalized ACI error union (already sorted by CanonTagBytes)
     -- 4. effect row (sorted by canonical EffectDefId for distinct heads; LIFO preserved for duplicates)
     -- 5. coherent bounds sorted by (EffectDefId, canonicalized arg indices)
     -- Every first encounter of a generalizable var assigns `next_*` and increments.
     return CanonScheme { ... }
   ```
   **Reproducibility Guarantee:** Two syntactically different private or exported generic parameter spellings (`fn id<A>(x: A) -> A` vs `fn id<T>(x: T) -> T`) produce **identical `CanonScheme` bytes** and identical SHA-256 `type_effect_hash` in `GFI1 v2`.

---

### 1.2 Union-Find with Path Compression, Level Tracking & Single-Pass Occurs-Check

Each entry in `ctx.ty_vars` stores its union-find state alongside its lexical binding level, kind, and originating blame provenance:

```text
data VarKind =
  | ValueTy                                       -- General value type
  | Brand                                         -- Tenant brand `'t`
  | Scale                                         -- Decimal scale `S ∈ 0..38`
  | IntLit                                        -- Unconstrained integer literal (defaults to I64 only if forced)
  | DecLit                                        -- Unconstrained decimal literal (requires explicit scale/Money<C>)

data TyVarSlot =
  | Unbound {
      level:  Level,
      kind:   VarKind,
      origin: ProvId                              -- Exact AST span & reason where metavar was minted
    }
  | Link {
      target:    TyId,                            -- Representative TyId (either concrete TyNode or another Var)
      link_prov: ProvId                           -- Exact constraint Provenance that performed this binding
    }
```

#### Iterative Path-Compressing Representative Lookup (`find_root`)

```text
fn find_root(ctx: &mut TypeCheckCtx, ty: TyId) -> TyId:
  -- Iterative path compression (zero recursion stack overflow on long var chains)
  cur = ty
  chain = EmptyVec<TyVarId>()
  while ctx.ty_arena[cur] is TyNode::Var(vid):
    match ctx.ty_vars[vid]:
      | TyVarSlot::Unbound { .. } => break
      | TyVarSlot::Link { target, .. } =>
          chain.push(vid)
          cur = target

  -- Path compression: point all intermediate vars directly to `cur`,
  -- while preserving the original `link_prov` in ProvenanceArena via a LinkEdge!
  for vid in chain:
    old_prov = ctx.ty_vars[vid].link_prov
    ctx.ty_vars[vid] = TyVarSlot::Link { target: cur, link_prov: old_prov }
  return cur
```
*(Note: When `find_root` compresses a chain `v1 -> v2 -> T`, the blame provenance graph in `prov_arena` retains the full un-compressed `ProvNode::UnifyLink(v1, v2, prov_12)` and `ProvNode::UnifyLink(v2, T, prov_2T)` edges so blame reconstruction NEVER loses intermediate causal steps due to path compression!)*

#### Single-Pass Occurs-Check, Remy/Kiselyov Level Adjustment & Skolem Escape Check

Rather than running three separate traversals (occurs-check, level-lowering, and Skolem non-escape), `gift-check` fuses all three invariants into a **single linear DAG traversal** (`occurs_and_adjust_level`) whenever binding `Unbound(vid, level = ℓ_v)` to `target: TyId`:

```text
fn occurs_and_adjust_level(
    ctx: &mut TypeCheckCtx,
    vid: TyVarId,
    target_level: Level,
    target: TyId,
    prov: ProvId
) -> Result<(), DiagError>:
  visited = EmptySet<TyId>()          -- DAG memoization: each reachable TyId visited at most ONCE
  stack   = [target]

  while let Some(node_id) = stack.pop():
    root = find_root(ctx, node_id)
    if !visited.insert(root):
      continue

    -- Hard DoS / pathological HM type-size guardrail (gift.toml [limits.typecheck])
    if visited.len() > ctx.limits.max_inferred_type_nodes:
      return Err(emit_type_size_limit(ctx, prov))

    match ctx.ty_arena[root]:
      | TyNode::Var(other_vid):
          if other_vid == vid:
            -- Direct or indirect cycle: α = F<α>
            return Err(emit_infinite_type(ctx, vid, target, prov))     -- E-TYP-INFINITE-TYPE
          -- Remy / Kiselyov Level Lowering:
          -- If `other_vid` was allocated at a deeper level than `vid`, hoist it
          -- to `target_level` so it cannot be prematurely generalized at an inner `let`!
          if ctx.ty_vars[other_vid].level > target_level:
            ctx.ty_vars[other_vid].level = target_level

      | TyNode::Skolem(sk_id, sk_level, sk_prov):
          -- SKOLEM-PRIV-2 (Doc 39 §3.4): Rigid Rank-2 tenant brand `'t` bound at `sk_level`
          -- MUST NOT escape into any metavariable bound at an outer level `target_level < sk_level`!
          if sk_level > target_level:
            return Err(emit_skolem_escape(ctx, sk_id, sk_prov, vid, prov)) -- E-EFF-TENANT-BRAND-MISMATCH

      | TyNode::Nominal(_, args):
          for arg in args:
            match arg:
              | TyArg::TypeArg(t) | TyArg::BrandArg(t) => stack.push(t)
              | TyArg::DimArg(d) => adjust_dim_levels(ctx, d, target_level)
              | TyArg::LenArg(_) => ()

      | TyNode::Fn { params, ret, err, eff, .. }:
          for p in params: stack.push(p.ty)
          stack.push(ret)
          check_err_skolem_escape(ctx, err, target_level, prov)?        -- SKOLEM-PRIV-3
          adjust_row_levels(ctx, eff, target_level, prov)?

      | TyNode::Tuple(elems) =>
          for e in elems: stack.push(e)

      | TyNode::Array(elem, _) | TyNode::SecurityWrapped(elem, _, _) =>
          stack.push(elem)

      | TyNode::ErrUnion(atoms) =>
          for atom_id in atoms:
            for arg in ctx.err_atom_type_args(atom_id):
              stack.push(arg)

      | TyNode::Prim(_) | TyNode::Qty(_, _) | TyNode::Typestate(_, _)
      | TyNode::RigidParam(_) | TyNode::GenVar(_) => ()

  return Ok(())
```

**Why Single-Pass DAG Traversal Is Essential:**
1. **O(1) Level-Based Generalization:** Because `occurs_and_adjust_level` eagerly lowers every nested metavariable's level to $\min(\ell_{\text{var}}, \ell_{\text{outer}})$ at unification time, generalizing a binding at level $\ell$ NEVER has to scan the entire typing environment $\Gamma$ (`ftv(Γ)`). A metavariable `?β` is free in $\Gamma$ **if and only if** `level(?β) < ℓ` (Remy 1992 / Kiselyov 2013)!
2. **Zero Exponential Blowup on Shared DAGs:** `visited: Set<TyId>` ensures that even if a type DAG has $2^{20}$ tree paths over $100$ distinct nodes, `occurs_and_adjust_level` visits at most $100$ nodes.

---

### 1.3 Remy / Kiselyov Level-Based Generalization & MVS-2A Value Restriction

In Gift v1.0, polymorphism is introduced at two sites: (a) local `let` bindings inside function bodies, and (b) private helper functions generalized at the end of a Tarjan SCC (Section 4). Both use the exact same level mechanism, governed by the **MVS-2A Value Restriction**:

```text
fn is_generalizable_mvs2a(
    ctx: &TypeCheckCtx,
    binding_mut: Mutability,     -- Let | Var
    rhs_hir: HirExprId,
    rhs_eff: RowId,
    rhs_err: ErrSetRef,
    rhs_zone: ZoneRef
) -> Bool:
  -- Law 1: Mutable `var` bindings are NEVER polymorphic under MVS-2A.
  -- Example: `var xs = Vec.new(); xs.push(1); xs.push("a")` MUST fail on push("a"),
  -- not instantiate `xs` independently at each use!
  if binding_mut == Mutability::Var:
    return false

  -- Law 2: Effectful, fallible, or non-Zone-A expressions are NOT generalizable.
  if !is_pure_empty_row(ctx, rhs_eff) || !is_never_err(ctx, rhs_err) || rhs_zone != Zone::Z_A:
    return false

  -- Law 3: Strict Syntactic Value check (non-expansive expressions)
  return is_syntactic_value(ctx, rhs_hir)

fn is_syntactic_value(ctx: &TypeCheckCtx, e: HirExprId) -> Bool:
  match ctx.hir[e]:
    | HirExpr::Literal(_)
    | HirExpr::VarRef(_)
    | HirExpr::Lambda { .. }
    | HirExpr::Unit => true
    | HirExpr::Tuple(elems) => elems.all(|x| is_syntactic_value(ctx, x))
    | HirExpr::RecordLit { fields, .. } => fields.all(|f| is_syntactic_value(ctx, f.expr))
    | HirExpr::VariantLit { args, .. } => args.all(|a| is_syntactic_value(ctx, a))
    | HirExpr::Call { .. } | HirExpr::If { .. } | HirExpr::Match { .. }
    | HirExpr::Block { .. } | HirExpr::Try { .. } | HirExpr::Catch { .. } => false
```

#### Exact `generalize(ctx, ty, gen_level)` & `instantiate(ctx, scheme, call_prov)`

```text
fn generalize(ctx: &mut TypeCheckCtx, ty: TyId, gen_level: Level) -> PolyScheme:
  -- Called immediately after exiting `gen_level` (current_level == gen_level - 1).
  -- Any Unbound metavar with `slot.level >= gen_level` does NOT appear in any outer Γ binding
  -- (by the Remy/Kiselyov level invariant) and is safe to generalize!
  quant_ty  = EmptyVec<TyVarId>()
  quant_row = EmptyVec<RowVarId>()
  quant_dim = EmptyVec<DimVarId>()
  visited   = EmptySet<TyId>()

  walk_ty_preorder(ctx, ty, &mut visited, |node| {
    match node:
      | TyNode::Var(vid):
          slot = ctx.ty_vars[vid]
          if slot is Unbound { level, kind, .. } and level >= gen_level:
            -- Do NOT generalize unconstrained IntLit/DecLit; keep at outer level or default
            if kind in { VarKind::ValueTy, VarKind::Brand, VarKind::Scale }:
              ctx.ty_vars[vid].level = LEVEL_GENERIC
              quant_ty.push(vid)
      | TyNode::Fn { eff, .. }:
          collect_gen_row_vars(ctx, eff, gen_level, &mut quant_row)
      | TyNode::Qty(dim_id, _):
          collect_gen_dim_vars(ctx, dim_id, gen_level, &mut quant_dim)
      | _ => ()
  })

  -- Attach any deferred `Coherent(E<τ_args>)` whose τ_args mention a generalized var
  qualified_bounds = extract_qualified_coherence_bounds(ctx, &quant_ty)
  return canonicalize_scheme(ctx, quant_ty, quant_row, quant_dim, qualified_bounds, ty)

fn instantiate(ctx: &mut TypeCheckCtx, scheme: &CanonScheme, call_prov: ProvId) -> (TyId, List<DeferredCoherence>):
  fresh_ty  = [alloc_ty_var(ctx, ctx.current_level, k, call_prov) for k in scheme.ty_kinds]
  fresh_row = [alloc_row_var(ctx, ctx.current_level, call_prov)   for _ in scheme.num_row_vars]
  fresh_dim = [alloc_dim_var(ctx, ctx.current_level, call_prov)   for _ in scheme.num_dim_vars]
  ty_inst   = subst_gen_vars(ctx, scheme.body, &fresh_ty, &fresh_row, &fresh_dim)
  bounds    = [subst_bound(ctx, b, &fresh_ty, call_prov) for b in scheme.bounds]
  return (ty_inst, bounds)
```

---

### 1.4 Bidirectional Checking (`⇐`), Synthesis (`⇒`) & Exact Blame-Attribution Provenance

Naive Hindley–Milner typecheckers collect flat equality constraints `t1 == t2` and report mismatches at whichever expression happens to trigger the final unification failure—often dozens of lines away from the real root cause. `gift-check` eliminates distant blame by combining **bidirectional type propagation** (`⇐` checking mode pushes expected types down into lambdas, `.Variant` shorthands, numeric literals, and return expressions) with an **immutable Blame-Attribution Provenance DAG** (`ProvenanceArena`).

#### Algebraic Model of Blame Provenance

```text
data BlameAuthority =
  | ExplicitAnnotation   = 4   -- Highest authority: `export fn` sig, `let x: T`, `design` field type
  | CalleeSignature      = 3   -- Declared parameter/return type of called function or `effect` op
  | StructuralAnchor     = 2   -- First arm of `match`, `then` branch of `if`, first element of `[e1, e2]`
  | LocalInference       = 1   -- Inferred from a literal, variable use, or unannotated private helper

data ExpectReason =
  | FnReturnAnnotation(DefId, ByteSpan)
  | FnParamAnnotation(DefId, ParamIdx, ByteSpan)
  | LetTypeAnnotation(ByteSpan)
  | MatchArmCoherence { first_arm_span: ByteSpan, arm_idx: u32 }
  | IfBranchCoherence { then_span: ByteSpan }
  | CallArgExpected { callee: DefId, param_name: Symbol, param_span: ByteSpan }
  | AssignTargetType { lhs_span: ByteSpan }
  | RecordFieldExpected { record_def: DefId, field: Symbol, field_span: ByteSpan }
  | TryErrorCeiling { enclosing_fn: DefId, err_span: ByteSpan }
  | DesignStateInvariant { design_def: DefId, field: Symbol }

data InferReason =
  | LiteralExpr(ByteSpan)
  | BindingOrigin(Symbol, ByteSpan)
  | CallReturn(DefId, ByteSpan)
  | FieldProjection(Symbol, ByteSpan)
  | OperatorResult(BinOp, ByteSpan)
  | VariantConstructor(DefId, VariantIdx, ByteSpan)

data ProvenanceNode =
  | Expected { span: ByteSpan, authority: BlameAuthority, reason: ExpectReason, parent: Option<ProvId> }
  | Inferred { span: ByteSpan, authority: BlameAuthority, reason: InferReason,  parent: Option<ProvId> }
  | UnifyEdge {
      lhs: TyId, rhs: TyId,
      lhs_prov: ProvId, rhs_prov: ProvId,
      site_span: ByteSpan
    }
```

#### Exact Unification & Blame-Chain Reconstruction (`unify` + `reconstruct_blame`)

```text
fn unify(
    ctx: &mut TypeCheckCtx,
    expected: TyId,
    actual:   TyId,
    exp_prov: ProvId,
    act_prov: ProvId,
    site_span: ByteSpan
) -> Result<(), DiagError>:
  r_exp = find_root(ctx, expected)
  r_act = find_root(ctx, actual)
  if r_exp == r_act:
    return Ok(())

  match (ctx.ty_arena[r_exp], ctx.ty_arena[r_act]):
    -- Case 1: Left is Unbound metavar
    | (TyNode::Var(vid), _):
        lvl = ctx.ty_vars[vid].level
        occurs_and_adjust_level(ctx, vid, lvl, r_act, act_prov)?
        edge_prov = ctx.prov_arena.push(UnifyEdge {
          lhs: r_exp, rhs: r_act, lhs_prov: exp_prov, rhs_prov: act_prov, site_span
        })
        ctx.ty_vars[vid] = TyVarSlot::Link { target: r_act, link_prov: edge_prov }
        return Ok(())

    -- Case 2: Right is Unbound metavar
    | (_, TyNode::Var(vid)):
        lvl = ctx.ty_vars[vid].level
        occurs_and_adjust_level(ctx, vid, lvl, r_exp, exp_prov)?
        edge_prov = ctx.prov_arena.push(UnifyEdge {
          lhs: r_act, rhs: r_exp, lhs_prov: act_prov, rhs_prov: exp_prov, site_span
        })
        ctx.ty_vars[vid] = TyVarSlot::Link { target: r_exp, link_prov: edge_prov }
        return Ok(())

    -- Case 3: Never (bottom) subtype compatibility in checking mode
    | (_, TyNode::Prim(PrimTy::Never)):
        return Ok(())

    -- Case 4: Structural nominal constructors (with variance-aware arg checking)
    | (TyNode::Nominal(d1, args1), TyNode::Nominal(d2, args2)) if d1 == d2:
        for (i, (a1, a2)) in zip(args1, args2):
          unify_ty_arg(ctx, d1, i, a1, a2, exp_prov, act_prov, site_span)?
        return Ok(())

    -- Case 5: Dimensional Quantities Qty<D1, S1> ~ Qty<D2, S2>
    | (TyNode::Qty(dim1, s1), TyNode::Qty(dim2, s2)):
        unify_dim(ctx, dim1, dim2, exp_prov, act_prov, site_span)?      -- Section 3.1
        unify_scale(ctx, s1, s2, exp_prov, act_prov, site_span)?        -- E-DIM-SCALE-MISMATCH
        return Ok(())

    -- Case 6: Fixed-size Arrays [T1; N1] ~ [T2; N2]
    | (TyNode::Array(elem1, len1), TyNode::Array(elem2, len2)):
        unify(ctx, elem1, elem2, exp_prov, act_prov, site_span)?
        emit_len_eq(ctx, len1, len2, exp_prov, act_prov, site_span)     -- Section 3.2
        return Ok(())

    -- Case 7: Function types (contravariant params, covariant ret/err/eff/zone)
    | (TyNode::Fn(f1), TyNode::Fn(f2)) if f1.params.len() == f2.params.len():
        for (p1, p2) in zip(f1.params, f2.params):
          if p1.mutability != p2.mutability:
            return Err(emit_mutability_mismatch(ctx, p1, p2, site_span))
          unify(ctx, p2.ty, p1.ty, act_prov, exp_prov, site_span)?      -- Contravariant!
        unify(ctx, f1.ret, f2.ret, exp_prov, act_prov, site_span)?
        constrain_err_sub(ctx, f2.err, f1.err, exp_prov, act_prov, site_span)?
        unify_row(ctx, f1.eff, f2.eff, exp_prov, act_prov, site_span)?  -- Section 2.1
        constrain_zone_sub(ctx, f2.zone, f1.zone, site_span)?
        return Ok(())

    -- Case 8: Skolem mismatch
    | (TyNode::Skolem(s1, _, p1), TyNode::Skolem(s2, _, p2)) if s1 != s2:
        return Err(emit_tenant_brand_mismatch(ctx, s1, p1, s2, p2, site_span))

    -- Case 9: Structural mismatch -> Reconstruct root-cause blame!
    | _:
        return Err(reconstruct_blame_mismatch(ctx, r_exp, r_act, exp_prov, act_prov, site_span))
```

#### Root-Cause Blame Selection Rule (`reconstruct_blame_mismatch`)

When `r_exp` and `r_act` fail to unify at `site_span`:
1. Walk `exp_prov` backward along `parent` / `UnifyEdge` links to locate the **highest-authority `Expected` root** $P_{\text{exp}}^*$ (ties broken by earliest source span).
2. Walk `act_prov` backward along `parent` / `UnifyEdge` links to locate the **originating `Inferred` root** $P_{\text{act}}^*$.
3. Emit a single structured `E-TYP-MISMATCH` (`gift.diag.v1`) with **3 labeled spans**:
   - **Primary Error Span:** `site_span` — `"type mismatch: expected {r_exp}, found {r_act}"`
   - **Secondary Label 1 (Expected Root):** `$P_{\text{exp}}^*.\text{span}$` — `"expected {r_exp} because of {reason}"` (e.g., `"return type declared here"` or `"first match arm returns Money<Usd> here"`)
   - **Secondary Label 2 (Inferred Root):** `$P_{\text{act}}^*.\text{span}$` — `"inferred as {r_act} here"` (omitted only if identical to `site_span`).

**Worked Blame-Attribution Contrast:**
```gift
fn settle(flag: Bool, usd: Money<Usd>, eur: Money<Eur>) -> Money<Usd> {
  var acc = usd          // Line 2: ?α linked to Money<Usd> via Inferred(BindingOrigin(usd, L2))
  if flag {
    acc = eur            // Line 4: unify(expected=?α -> Money<Usd>, actual=Money<Eur>)
  }
  acc                    // Line 6: unify(expected=Money<Usd> [FnReturnAnnotation L1], actual=?α)
}
```
- **Naive HM:** Might unify `acc` with `eur` first and blame Line 6 (`acc`) against Line 1.
- **`gift-check` Provenance Engine:** At Line 4, `acc` (`?α`) already carries `Link { target: Money<Usd>, link_prov: L2 }`. `reconstruct_blame_mismatch` pinpoints **Line 4** (`eur`) as the primary site, **Line 2** (`var acc = usd`) as the expected-from anchor (`AssignTargetType`), and **Line 1** (`eur: Money<Eur>`) as the inferred-from origin — emitting `E-TYP-CURRENCY-MISMATCH` directly at the bug!

---

## 2. Scoped Algebraic Effect-Row & ACI Error-Union Constraint Solvers (`P1.2` & `P2.0`)

### 2.1 Remy / Leijen Scoped Effect-Row Unification with Tail-Variable Cycle Detection

Ordinary effect labels $L \neq \text{Fail}\langle\_\rangle$ form **scoped Leijen/Remy rows** supporting ordered LIFO duplicate handlers (`<Log | <Log | ρ>>`) and commuting distinct labels (`<Db | <Http | ρ>> ≡ <Http | <Db | ρ>>`).

#### Algebraic Representation of Effect Rows

```text
record EffectLabel {
  effect_def: DefId,             -- Canonical EffectId (never Fail<_>, which lives in ACI ErrSetRef)
  args:       List<TyArg>        -- e.g., [Brand('t)] for Tenant<'t>, [Role(OrgAdmin)] for Session<OrgAdmin>
}

data RowNode =
  | Empty                        -- Closed pure row `<>`
  | Cons {
      head: EffectLabel,
      tail: RowId
    }
  | Var(RowVarId)                -- Open row tail `..ρ`

data RowVarSlot =
  | Unbound { level: Level, origin: ProvId }
  | Link    { target: RowId, link_prov: ProvId }
```

#### Exact Remy/Leijen Row Unification (`unify_row`) & Shared-Tail Cycle Detection

The classic hazard in Remy/Leijen row unification is an infinite rewrite loop when unifying two rows that share the **same open tail variable** $\rho$ under distinct heads—for example, `⟨Db | ρ⟩ ~ ⟨Http | ρ⟩`! Naive `[U-ROW-SWAP]` binds `ρ := ⟨Db | ρ'⟩`, turning the equation into `⟨Db | ⟨Db | ρ'⟩⟩ ~ ⟨Http | ⟨Db | ρ'⟩⟩`, looping forever.

`gift-check` prevents this **deterministically and completely** by implementing Leijen's (2005) **Shared-Tail Side-Condition** combined with row-variable occurs-checking:

```text
fn row_tail_var(ctx: &mut TypeCheckCtx, r: RowId) -> Option<RowVarId>:
  cur = find_row_root(ctx, r)
  while ctx.row_arena[cur] is RowNode::Cons { tail, .. }:
    cur = find_row_root(ctx, tail)
  match ctx.row_arena[cur]:
    | RowNode::Var(rv) => Some(rv)
    | RowNode::Empty   => None

fn unify_row(
    ctx: &mut TypeCheckCtx,
    r1: RowId,
    r2: RowId,
    exp_prov: ProvId,
    act_prov: ProvId,
    site_span: ByteSpan
) -> Result<(), DiagError>:
  r1 = find_row_root(ctx, r1)
  r2 = find_row_root(ctx, r2)
  if r1 == r2:
    return Ok(())

  match (ctx.row_arena[r1], ctx.row_arena[r2]):
    -- [U-ROW-EMPTY]
    | (RowNode::Empty, RowNode::Empty):
        return Ok(())

    -- [U-ROW-VAR] Left
    | (RowNode::Var(rv), _):
        if occurs_row_var(ctx, rv, r2):
          return Err(emit_recursive_row(ctx, rv, r2, site_span))       -- E-EFF-RECURSIVE-ROW
        adjust_row_levels(ctx, r2, ctx.row_vars[rv].level, site_span)?
        ctx.row_vars[rv] = RowVarSlot::Link { target: r2, link_prov: exp_prov }
        return Ok(())

    -- [U-ROW-VAR] Right
    | (_, RowNode::Var(rv)):
        if occurs_row_var(ctx, rv, r1):
          return Err(emit_recursive_row(ctx, rv, r1, site_span))       -- E-EFF-RECURSIVE-ROW
        adjust_row_levels(ctx, r1, ctx.row_vars[rv].level, site_span)?
        ctx.row_vars[rv] = RowVarSlot::Link { target: r1, link_prov: act_prov }
        return Ok(())

    -- [U-ROW-HEAD] / [U-ROW-SWAP]
    | (RowNode::Cons { head: l1, tail: t1 }, RowNode::Cons { .. }):
        -- Capture original tail var of `t1` BEFORE rewriting `r2` (Leijen Side-Condition!)
        t1_tail_var = row_tail_var(ctx, t1)

        -- Rewrite `r2` so that a matching `l1.effect_def` is brought to the front,
        -- returning the remaining tail `t2_rest`.
        t2_rest = rewrite_row(ctx, r2, l1, t1_tail_var, exp_prov, act_prov, site_span)?

        -- Check that `rewrite_row` did NOT instantiate `t1_tail_var` (shared-tail cycle!)
        if let Some(rv1) = t1_tail_var:
          if ctx.row_vars[rv1] is RowVarSlot::Link { .. }:
            return Err(emit_recursive_row(ctx, rv1, r2, site_span))    -- E-EFF-RECURSIVE-ROW

        return unify_row(ctx, t1, t2_rest, exp_prov, act_prov, site_span)

    -- Closed vs Non-empty mismatch -> E-EFF-UNHANDLED
    | (RowNode::Empty, RowNode::Cons { head, .. })
    | (RowNode::Cons { head, .. }, RowNode::Empty):
        return Err(emit_unhandled_effect(ctx, head, exp_prov, act_prov, site_span)) -- E-EFF-UNHANDLED
```

#### Exact `rewrite_row` Sub-Algorithm (LIFO Head Priority + Cycle Guard)

```text
fn rewrite_row(
    ctx: &mut TypeCheckCtx,
    row: RowId,
    target_label: EffectLabel,
    forbidden_tail: Option<RowVarId>,
    exp_prov: ProvId,
    act_prov: ProvId,
    site_span: ByteSpan
) -> Result<RowId, DiagError>:
  r = find_row_root(ctx, row)
  match ctx.row_arena[r]:
    | RowNode::Empty:
        return Err(emit_unhandled_effect(ctx, target_label, exp_prov, act_prov, site_span))

    | RowNode::Cons { head: l2, tail: t2 }:
        if l2.effect_def == target_label.effect_def:
          -- [U-ROW-HEAD]: Match the OUTERMOST occurrence first (preserving LIFO duplicate order!)
          unify_effect_args(ctx, target_label, l2, exp_prov, act_prov, site_span)?
          return Ok(t2)
        else:
          -- [U-ROW-SWAP]: Distinct effect labels commute; search recursively in `t2`
          t2_without_target = rewrite_row(ctx, t2, target_label, forbidden_tail, exp_prov, act_prov, site_span)?
          return Ok(ctx.row_arena.intern(RowNode::Cons { head: l2, tail: t2_without_target }))

    | RowNode::Var(rv2):
        -- SHARED-TAIL CYCLE GUARD:
        -- If `rv2` is the exact tail variable of the LHS row, binding `rv2 := <target_label | ρ_fresh>`
        -- would create a non-terminating infinite row!
        if forbidden_tail == Some(rv2) || occurs_row_var_in_label(ctx, rv2, target_label):
          return Err(emit_recursive_row(ctx, rv2, r, site_span))       -- E-EFF-RECURSIVE-ROW

        lvl = ctx.row_vars[rv2].level
        rho_fresh = alloc_row_var(ctx, lvl, act_prov)
        cons_node = ctx.row_arena.intern(RowNode::Cons { head: target_label, tail: rho_fresh })
        ctx.row_vars[rv2] = RowVarSlot::Link { target: cons_node, link_prov: exp_prov }
        return Ok(rho_fresh)
```

#### Capability-Subtyping & `P2.0` Effect-Row Verification Locks

1. **Covariant Capability Matching (`unify_effect_args`):** For `Session<out Role>`, `Session<OrgAdmin> <:_{cap} Session<Member>` succeeds using the finite hierarchy `SystemAdmin <: OrgAdmin <: Member <: Viewer`; widening `Session<Member>` to `Session<OrgAdmin>` immediately fails with **`E-EFF-ROLE-ESCALATION`**.
2. **`Tenant` Non-Shadowing (`P2.0`):** Entering `with Tenant.handle(...)` when `Tenant<_>` is already present in the ambient row fails with **`E-EFF-SHADOWED-TENANT`**.
3. **Non-CPS Barrier (`P2.0`):** Every `with Db.tx(...)` records `(body_row, tx_prov)` in `ctx.non_cps_rows`. After solving, `P2.0` scans every resolved row in `ctx.non_cps_rows`; if `Yield<_>`, `Retry`, or `timeout` appears anywhere in the row, `P2.0` emits **`E-EFF-CPS-IN-NONCPS`**.
4. **Idempotent Self-Recursion Absorption in Private SCCs:** When a private helper `fn r() { Db.query(...); r() }` calls itself recursively within an SCC, the call-site constraint is *subset inclusion* (`labels(r) ⊆ labels(r)`), NOT a fresh row-tail equation `⟨Db | ρ_r⟩ ~ ρ_r`. Thus `r` cleanly infers `with Db` without falsely triggering `E-EFF-RECURSIVE-ROW` (which fires strictly on genuine structural row cycles such as `fn bad<..e>(f: fn() with Db + ..e) { bad(f) }` if forced into `⟨Db | ρ⟩ ~ ρ`).

---

### 2.2 Deterministic Normalization of ACI Error Unions (`! E1 | E2 | ..SubErr`)

Unlike scoped effects, Gift's error channel `! E` obeys **Associativity, Commutativity, and Idempotence (ACI)** with identity `Never` ($\emptyset$).

#### Step 1: Acyclic `..SubErr` Embedding DAG Verification (`P1.0`)

Before any error normalization runs, `P1.0` constructs the directed graph $G_{\text{embed}} = (\mathcal{T}_{\text{nom}}, E_{\text{embed}})$ where $(A \to B) \in E_{\text{embed}}$ iff nominal sum type $B$ declares an embedding arm `| ..A`. Running Tarjan's SCC over $G_{\text{embed}}$:
- Any SCC with $|C| \ge 2$ or a self-loop $(A \to A)$ immediately fails with **`E-TYP-ERR-EMBED-CYCLE`**, reporting the exact minimal cycle `A -> B -> ... -> A`.
- Once verified acyclic, `G_embed` is a finite DAG, guaranteeing termination of $\text{atoms}_{\Phi}(\cdot)$ and `all_simple_paths`.

#### Step 2: Canonical Nominal Tag (`CanonTagBytes`) & Deterministic Normalization

Every nominal error atom $A$ (after expanding `type` aliases and evaluating associated constants like `Usd.SCALE -> 2u8`) is encoded into its unique, alias-invariant, phantom-preserving byte key `CanonTagBytes`:

```text
CanonTagBytes(A) ::=
  0x10                                                -- TAG_NOMINAL_ATOM
  | u32_le(len(pkg_canon))  | utf8(pkg_canon)         -- e.g., "std@1" or "acme.pay@2"
  | u32_le(len(mod_path))   | utf8(mod_path)          -- e.g., "std.db"
  | u32_le(len(item_name))  | utf8(item_name)         -- e.g., "Timeout"
  | u16_le(num_type_args)   | CanonTagBytes(arg_i)*   -- Preserves phantom args (`Err<Usd>` != `Err<Eur>`)
  | u16_le(num_const_args)  | ConstAtomBytes(c_j)*    -- Exact typed const encodings (u8/i64/utf8)
```

```text
fn normalize_err_union(ctx: &mut TypeCheckCtx, raw: ErrExpr, Φ: &NominalTable) -> CanonErrSet:
  -- 1. Recursively extract nominal atoms, expanding `..SubErr` over acyclic G_embed
  atom_map = BTreeMap<CanonTagBytes, ErrAtomId>()     -- Strictly sorted by unsigned byte-lexicographic order!

  fn collect(e: ErrExpr):
    match e:
      | ErrExpr::Never => ()
      | ErrExpr::Union(e1, e2) => { collect(e1); collect(e2) }
      | ErrExpr::Embed(sub)    => collect(sub)
      | ErrExpr::Nominal(def_id, args):
          -- Check non-wire / error validity (`E-TYP-ERR-UNION-NON-WIRE` if non-Codec in wire context)
          tag_bytes = encode_canon_tag(def_id, args, Φ)
          atom_id   = ctx.err_atoms.intern(tag_bytes)
          atom_map.insert(tag_bytes, atom_id)         -- Automatic deduplication (Idempotence)

  collect(raw)

  -- 2. Return canonical normal form:
  --    len == 0 -> Never (`TAG_NEVER = 0x00`)
  --    len == 1 -> Singleton nominal atom (no union wrapper)
  --    len >= 2 -> CanonErrSet([atom_0, atom_1, ..., atom_{m-1}]) in exact sorted CanonTagBytes order
  return CanonErrSet::from_sorted_values(atom_map.values())
```

#### Step 3: Dual-Domain Hashing (`GFI1 v2` vs `P7`) & `!Persist` Liveness Firewall (`P2.0`)

| Consumer | Hash | Domain Separator | Canonical Input | Invariant |
| :--- | :---: | :--- | :--- | :--- |
| **`GFI1 v2` Section `0x0001`** | **SHA-256** | `"GIFT:IFACE:TYPE_EFFECT:V2\0"` | `0x09 \| u16_le(m) \| b_1 \| ... \| b_m` | Order-invariant `type_effect_hash` $\implies$ **0** Salsa recompilation on `E1 \| E2` $\leftrightarrow$ `E2 \| E1`. |
| **`P7` `__GiftErrU_<16hex>`** | **BLAKE3** | `"GIFT:ERR_UNION:V1\0"` | `0x09 \| u16_le(m) \| b_1 \| ... \| b_m` | Deterministic `#[repr(u8)]` enum variants `V0..V_{m-1}` across crates. |

- **Coherent Target Ban (`P1.0`):** Any `coherent handle` whose target type contains an anonymous `ErrUnion` fails with **`E-COH-ERR-UNION-TARGET`**.
- **CPS Frame Liveness Firewall (`P2.0`, `CPS-ERR-UNION-1`):** At every `PersistedCps` `yield` point $p$, `P2.0` verifies $\forall x \in \text{frame\_locals}(p).\; \neg\text{contains\_err\_union}(\Gamma(x))$; violations fail with **`E-CPS-ERR-UNION-LIVE-ACROSS-YIELD`**.

---

### 2.3 Exact `catch` Set-Difference Narrowing Algorithm (`[T-CATCH-NARROW]`)

Given `e1 catch { p_1 [when g_1] => h_1, ..., p_k [when g_k] => h_k }` where `e1 : τ ! E_1 | ε_1`:

```text
fn check_catch_narrowing(
    ctx: &mut TypeCheckCtx,
    e1_err: CanonErrSet,
    arms: List<CatchArm>,
    expected_ty: Option<TyId>
) -> (TyId, CanonErrSet, RowId):
  input_atoms = e1_err.atoms()                         -- Sorted set of ErrAtomId
  atom_matrix = Map<ErrAtomId, List<PatternRow>>()     -- Per-atom Maranget pattern matrix
  covered     = EmptySet<ErrAtomId>()
  handler_errs = EmptySet<ErrAtomId>()

  for (i, arm) in enumerate(arms):
    -- Step 1: Reject catching fatal Halt (`E-REC-CATCH-HALT`)
    if pattern_targets_halt(arm.pat):
      emit_diag(ctx, E-REC-CATCH-HALT, arm.pat.span)
      continue

    -- Step 2: 4-Case Pattern Disambiguation against `input_atoms` (Doc 39 §2.2)
    matched_atoms = disambiguate_catch_pattern(ctx, arm.pat, &input_atoms)?
    --   Case A: Wildcard `_` or untyped `e` -> matches ALL `input_atoms`
    --   Case B: Typed binding `e: TypeRef`  -> exact `CanonTag(TypeRef)` in `input_atoms`
    --   Case C: `Path<Args>.Variant(...)`   -> exact `CanonTag(Path<Args>)` in `input_atoms`
    --   Case D: `Path.Variant(...)` / `.Variant(...)` -> MUST match EXACTLY 1 atom
    --           (0 matches -> `W-TYP-UNREACHABLE-ARM` / `E-TYP-UNKNOWN-VARIANT`;
    --           >=2 matches -> `E-TYP-AMBIGUOUS-VARIANT` listing all colliding CanonTags)

    if matched_atoms.is_empty():
      emit_diag(ctx, W-TYP-UNREACHABLE-ARM, arm.pat.span)
      continue

    -- Step 3: Check arm reachability against prior unguarded patterns via Maranget U(P, q)
    arm_is_useful = false
    for atom_id in matched_atoms:
      sub_pat = project_pattern_for_atom(arm.pat, atom_id)
      if maranget_is_useful(ctx, &atom_matrix[atom_id], sub_pat):
        arm_is_useful = true
        -- Guarded arms (`when g`) MUST NOT contribute to coverage matrix (sound over-approximation;
        -- `g` must also be pure: `E-TYP-IMPURE-MATCH-GUARD`).
        if arm.guard.is_none():
          atom_matrix[atom_id].push(sub_pat)

    if !arm_is_useful:
      emit_diag(ctx, W-TYP-UNREACHABLE-ARM, arm.pat.span)

    -- Step 4: Typecheck guard (if present, pure Bool) & handler body `h_i`
    (h_ty, h_err, h_eff) = check_catch_arm_body(ctx, arm, matched_atoms, expected_ty)
    handler_errs.union_with(h_err.atoms())

  -- Step 5: Compute exact covered set E_cov via Maranget exhaustiveness per atom
  for atom_id in input_atoms:
    if !maranget_is_useful(ctx, &atom_matrix[atom_id], Pattern::Wildcard):
      covered.insert(atom_id)                          -- Zero uncovered witnesses => atom fully eliminated!

  -- Step 6: Exact Set-Difference + Handler Union + Canonical Normalization
  residual_atoms = (input_atoms \ covered) ∪ handler_errs
  return (unified_ty, CanonErrSet::from_sorted_atoms(residual_atoms), joined_eff)
```

**Soundness Property:** Because guarded arms (`when g`) never enter `atom_matrix`, an atom $a$ is removed from `input_atoms` **if and only if** the unguarded patterns in `catch` form an exhaustive Maranget cover of $a$. If `catch` covers every atom ($E_1 \setminus E_{\text{cov}} = \emptyset$) and all handlers are infallible ($E_{h,i} = \emptyset$), the residual error union collapses cleanly to `Never`!

---

### 2.4 Exact Unique-Wrapper `Into<Src, Dst>` Lifting Search (`resolve_try_atom`)

When checking `e?` where `e : τ ! E_src` inside an enclosing function or `catch` expecting error ceiling `E_dst`:

- **Case A (Open SCC Error Metavariable):** If `E_dst` is an open error variable `?ε_f` belonging to an active private helper SCC (Section 4), `e?` does **not** run Tier 2/3 lifting—it simply inserts a monotone bitset-inclusion constraint `atoms_Φ(E_src) ⊆ ?ε_f`, preserving principality and order-independence.
- **Case B (Closed / Annotated Error Ceiling `E_dst`):** `gift-check` resolves **each atom $a \in \text{atoms}_{\Phi}(\mathcal{E}_{\text{src}})$ independently** via the deterministic **3-Tier Priority Cascade**:

```text
data TryCoercion =
  | DirectTagMap { src_atom: ErrAtomId, dst_atom: ErrAtomId }
  | EmbedLift    { src_atom: ErrAtomId, path: List<EmbedStep> }        -- Exact chain of `..SubErr` wrappers
  | IntoCall     { src_atom: ErrAtomId, dst_atom: ErrAtomId, impl_id: CoherentImplId }

fn resolve_try_atom(
    ctx: &mut TypeCheckCtx,
    a: ErrAtomId,
    e_dst: &CanonErrSet,
    Φ: &NominalTable,
    Θ: &CoherenceIndex,
    try_span: ByteSpan,
    ceiling_prov: ProvId
) -> Result<TryCoercion, DiagError>:
  dst_atoms = e_dst.atoms()

  -- ═══════════════════════════════════════════════════════════════════════════
  -- TIER 1: Direct ACI Structural Identity (Zero-Cost Discriminant Remap)
  -- Shields against `Into` shadowing: if `a` is already in `E_dst`, ALWAYS pick Tier 1!
  -- ═══════════════════════════════════════════════════════════════════════════
  if dst_atoms.contains(a):
    return Ok(TryCoercion::DirectTagMap { src_atom: a, dst_atom: a })

  -- ═══════════════════════════════════════════════════════════════════════════
  -- TIER 2: Unique Nominal `..SubErr` Embedding Path in Acyclic G_embed
  -- ═══════════════════════════════════════════════════════════════════════════
  embed_candidates = EmptyVec<(ErrAtomId, List<EmbedStep>)>()
  for b in dst_atoms:
    paths = find_all_embed_paths(Φ.g_embed, a, b)      -- Finite & terminating (G_embed is acyclic)
    for p in paths:
      embed_candidates.push((b, p))

  if embed_candidates.len() == 1:
    let (_, path) = embed_candidates[0]
    return Ok(TryCoercion::EmbedLift { src_atom: a, path })
  if embed_candidates.len() >= 2:
    -- Rejects both multi-target (a -> b1, a -> b2) AND diamond paths (a -> X -> b, a -> Y -> b)
    return Err(emit_ambiguous_err_lift_embed(ctx, a, embed_candidates, try_span, ceiling_prov))
    -- Diagnostic: E-TYP-AMBIGUOUS-ERR-LIFT

  -- ═══════════════════════════════════════════════════════════════════════════
  -- TIER 3: Unique Non-Reflexive 1-Hop `coherent handle for Into<a, b>`
  -- Strictly 1-hop: NO transitive chaining `Into<a, x> + Into<x, b>`!
  -- ═══════════════════════════════════════════════════════════════════════════
  into_candidates = EmptyVec<(ErrAtomId, CoherentImplId)>()
  for b in dst_atoms:
    if b == a: continue                                -- Non-reflexive (Tier 1 already handled a == b)
    if let Some(impl_id) = Θ.lookup_unique_impl(EFFECT_INTO, [atom_to_ty(a), atom_to_ty(b)]):
      into_candidates.push((b, impl_id))

  if into_candidates.len() == 1:
    let (b, impl_id) = into_candidates[0]
    return Ok(TryCoercion::IntoCall { src_atom: a, dst_atom: b, impl_id })
  if into_candidates.len() >= 2:
    -- Ambiguous wrapper search: e.g., both `Into<DbErr, BillingErr>` and `Into<DbErr, GatewayErr>` exist!
    return Err(emit_ambiguous_err_lift_into(ctx, a, into_candidates, try_span, ceiling_prov))
    -- Diagnostic: E-TYP-AMBIGUOUS-ERR-LIFT (with explicit `catch e: A => fail B.from(e)` suggestion)

  -- ═══════════════════════════════════════════════════════════════════════════
  -- NO MATCH: Emit blame-attributed unhandled error mismatch
  -- ═══════════════════════════════════════════════════════════════════════════
  return Err(emit_unhandled_try_atom(ctx, a, e_dst, try_span, ceiling_prov)) -- E-TYP-MISMATCH
```

**Determinism & Anti-Ambiguity Proof:**
- `Θ.lookup_unique_impl` is guaranteed unique per `(a, b)` pair by global coherence (`E-TYP-OVERLAP`, `E-TYP-ORPHAN`).
- Scanning all $b \in \text{atoms}_{\Phi}(\mathcal{E}_{\text{dst}})$ in canonical `CanonTagBytes` order guarantees that if $\ge 2$ wrappers exist, **`E-TYP-AMBIGUOUS-ERR-LIFT`** is emitted deterministically with the exact sorted list of colliding destinations and `coherent handle` spans—never silently picking the first match!

---

## 3. Dimensional ($\mathbb{Z}^k$) & Linear-Length (`QF_LIA`) Constraint Solver (`P1.2` & `P1.5`)

### 3.1 Free Abelian Group ($\mathcal{D} = \mathbb{Z}^{(\mathcal{B})}$) & Zero-Backtracking Gaussian/Euclidean Unification

Every physical or financial dimension in Gift (including `Time`, `Length`, `Mass`, `Bytes`, and nominal `DimCurrency<C>` for `Money<C> ≡ Qty<DimCurrency<C>, C.SCALE>`) is a generator $b \in \mathcal{B}$ of the free abelian group $\mathcal{D} = \mathbb{Z}^{(\mathcal{B})}$.

#### Canonical Sparse Exponent-Vector Representation

```text
record DimExpr {
  -- Finitely supported integer exponents over base dimensions (DefId-sorted; zero entries pruned)
  bases: SortedMap<DefId, i32>,
  -- Finitely supported integer exponents over dimension metavariables (DimVarId-sorted; zero pruned)
  vars:  SortedMap<DimVarId, i32>
}

data DimVarSlot =
  | Unbound { level: Level, origin: ProvId }
  | Link    { target: DimId, link_prov: ProvId }
```

All exponent arithmetic (`add`, `sub`, `mul_scalar`) uses **checked `i32` operations**; any overflow immediately fails with **`E-DIM-EXPONENT-OVERFLOW`**.

#### Exact Abelian-Group Unification Algorithm Over $\mathbb{Z}^k$ (Kennedy 1994 / Extended-Euclidean Pivot — Zero Backtracking)

Any dimension equality $D_1 = D_2$ is algebraically equivalent to the homogeneous linear Diophantine equation over $\mathbb{Z}$:
$$D_{\Delta} \;\triangleq\; D_1 \cdot D_2^{-1} \;=\; \prod_{b \in \mathcal{B}} b^{c_b} \cdot \prod_{j=1}^{m} \delta_j^{k_j} \;=\; \mathbf{1}$$
(written additively in $\mathbb{Z}^k$: $\sum_{j=1}^{m} k_j \delta_j + \vec{c} = \vec{0}$).

```text
fn norm_dim(ctx: &mut TypeCheckCtx, d: DimId) -> DimExpr:
  -- Substitutes all linked DimVars iteratively (with path compression), merges exponents,
  -- checks i32 overflow (`E-DIM-EXPONENT-OVERFLOW`), and prunes all zero entries.
  ...

fn unify_dim(
    ctx: &mut TypeCheckCtx,
    d1: DimId,
    d2: DimId,
    exp_prov: ProvId,
    act_prov: ProvId,
    site_span: ByteSpan
) -> Result<(), DiagError>:
  loop:
    -- Step 1: Compute canonical difference vector diff = norm(d1) - norm(d2)
    diff = dim_sub_checked(norm_dim(ctx, d1), norm_dim(ctx, d2))?      -- E-DIM-EXPONENT-OVERFLOW

    -- Step 2: Base case — no free dimension variables remain
    if diff.vars.is_empty():
      if diff.bases.is_empty():
        return Ok(())                                                  -- Exact identity 1 == 1!
      -- Distinct base dimensions -> emit E-TYP-CURRENCY-MISMATCH (if currency-only) or E-DIM-MISMATCH
      return Err(emit_dim_mismatch(ctx, d1, d2, diff.bases, exp_prov, act_prov, site_span))

    -- Step 3: Select pivot variable δ_p with MINIMUM nonzero |k_p| (tie-break by smallest DimVarId)
    (delta_p, k_p) = argmin_{(δ, k) ∈ diff.vars} (|k|, δ)

    -- Step 4: Fast Path (99.9% of all programs) — Unit Coefficient |k_p| == 1
    -- Direct Gaussian elimination: δ_p = -sgn(k_p) * (diff \ {δ_p})
    if |k_p| == 1:
      sign   = -sgn(k_p)                                               -- +1 if k_p == -1, -1 if k_p == +1
      rhs    = dim_scale(dim_without_var(diff, delta_p), sign)?
      -- Level adjustment for Remy/Kiselyov generalization
      adjust_dim_expr_levels(ctx, &rhs, ctx.dim_vars[delta_p].level)
      rhs_id = ctx.dim_arena.intern(rhs)
      ctx.dim_vars[delta_p] = DimVarSlot::Link { target: rhs_id, link_prov: exp_prov }
      return Ok(())

    -- Step 5: General Integer Case (|k_p| >= 2, e.g., `δ1^2 * δ2^3 = Meter^4`)
    -- 5a. Divisibility Necessary & Sufficient Condition:
    --     g = gcd(|k_1|, ..., |k_m|) MUST divide every base exponent c_b!
    g = gcd_all(diff.vars.values().map(|k| |k|))
    for (base_id, c_b) in diff.bases:
      if c_b % g != 0:
        -- Impossible in Z^k (e.g., δ^2 = Meter^1 has no integer-exponent solution!)
        return Err(emit_dim_divisibility_mismatch(ctx, d1, d2, base_id, c_b, g, site_span))
        -- Diagnostic: E-DIM-MISMATCH

    -- 5b. Divide entire equation by g (exact integer division)
    if g > 1:
      diff = dim_div_exact(diff, g)
      k_p  = k_p / g
      if |k_p| == 1:
        -- Now unit coefficient: solve immediately on next loop iteration!
        d1 = ctx.dim_arena.intern(diff); d2 = DIM_ONE
        continue

    -- 5c. Euclidean Variable Substitution (Strictly decreases min |k_j|!):
    --     Mint fresh δ_fresh at min level of all vars in `diff.vars`, and set:
    --     δ_p := δ_fresh - Σ_{j != p} floor_div(k_j, k_p) * δ_j - Σ_b floor_div(c_b, k_p) * b
    min_lvl   = min_{δ ∈ diff.vars} ctx.dim_vars[δ].level
    delta_new = alloc_dim_var(ctx, min_lvl, exp_prov)
    subst_rhs = DimExpr {
      bases: { (b, -div_euclid(c_b, k_p)) for (b, c_b) in diff.bases if div_euclid(c_b, k_p) != 0 },
      vars:  { (delta_new, 1) } ∪ { (δ, -div_euclid(k_j, k_p)) for (δ, k_j) in diff.vars if δ != delta_p }
    }
    subst_id = ctx.dim_arena.intern(subst_rhs)
    ctx.dim_vars[delta_p] = DimVarSlot::Link { target: subst_id, link_prov: exp_prov }
    -- Loop repeats with `d1, d2`: after substitution, the remainder coefficients are
    -- `k_j mod k_p` with `0 <= |r_j| < |k_p|`, strictly reducing the minimum coefficient!
```

**Theorem (Termination, Zero Backtracking & Principal MGU over $\mathbb{Z}^{(\mathcal{B})}$):**
1. **Strict Termination:** In Step 5c, every remaining coefficient $r_j = k_j \bmod k_p$ satisfies $0 \le r_j < |k_p|$. Since $\gcd(k_1, \dots, k_m) = 1$ after Step 5b, at least one $r_j$ is strictly positive and strictly smaller than $|k_p|$. By the Euclidean algorithm bound, Step 5c executes at most $O(\log_2(\max_j |k_j|))$ iterations before hitting $|k_p| = 1$ (Step 4).
2. **Zero Backtracking & Exact MGU:** Every substitution in Steps 4 and 5c is a **unimodular change of basis** ($\det = \pm 1$) over $\mathbb{Z}^m$, preserving the exact solution set of the linear Diophantine system. Therefore `unify_dim` computes the unique Most General Unifier with **zero search and zero backtracking**. $\blacksquare$

#### Scale & Affine Torsor Integration (`P1.1`–`P1.2`)

- **Same-Scale `+/-` (`Law S1`):** `Qty<D1, S1> ± Qty<D2, S2>` runs `unify_dim(D1, D2)` and `unify_scale(S1, S2)` (`E-DIM-SCALE-MISMATCH` with `MachineApplicable` `.widen_scale<max(S1, S2)>()`).
- **Exact `I256` `*` (`Law S2`):** `Qty<D1, S1> * Qty<D2, S2>` produces `Qty<D1 * D2, S1 + S2>` iff $S_1 + S_2 \le 38$ and target scale equals $S_1 + S_2$; otherwise emits **`E-DIM-SILENT-PRECISION-LOSS`** (directing to `qty_mul(..., mode)`).
- **No Inexact `/` (`Law S3`):** Plain `/` or `/?` on `Qty<D, S>` / `Decimal<S>` unconditionally emits **`E-DIM-EXACT-DIV-IMPOSSIBLE`**.
- **Affine Torsors (`Law S4`):** `AffinePoint<O, D> + AffinePoint<O, D>` unconditionally emits **`E-DIM-AFFINE-ADD`**.

---

### 3.2 Exact Linear-Length Constraint Extraction (`Str<M + N>`, `BoundedVec<T, N>`) into Tier 1 `QF_IDL` / `QF_LIA`

Type-level lengths (`Str<M + N>`, `BoundedVec<T, N>`, `[T; N - K]`) are strictly stratified into **decidable Presburger arithmetic (`QF_LIA`)**.

#### Canonical Affine Normal Form (`AffineLen`)

```text
data LenVar =
  | ConstParam(GenericParamId)          -- `const N: UInt` (implicitly N >= 0)
  | SsaIntVal(SsaValId)                 -- Path-tracked runtime integer / `.len()` SSA value
  | LenMetaVar(u32)                     -- Unification length variable inside private SCC

record AffineLen {
  constant: i128,                       -- Exact constant term c_0
  terms:    SortedMap<LenVar, i128>     -- Sorted nonzero linear coefficients c_i (c_i != 0)
}
```

#### Syntactic Stratification & Constraint Extraction (`P1.0`–`P1.2`)

1. **Fail-Closed `QF_NIA` Rejection (`P1.0`):** While lowering any `IdxExpr` into `AffineLen`:
   - `e1 + e2` $\to$ `affine_add(e1, e2)`
   - `e1 - e2` $\to$ `affine_sub(e1, e2)` **plus** emit well-formedness obligation `LenObligation::NonNeg(e1 - e2, E-IDX-UNDERFLOW)`
   - `c * e` (where `c` is a compile-time integer literal) $\to$ `affine_scale(e, c)`
   - `e1 * e2` (where **both** `e1.terms` and `e2.terms` are non-empty) $\to$ immediately reject with **`E-IDX-NONLINEAR`**! (Multi-axis shapes like `Matrix<M, K>` use two separate `AffineLen` axes—never `M * K`.)
2. **Exact Constraint Extraction Sites:**
   - **Type Equality (`Str<L1> ~ Str<L2>`, `BoundedVec<T, L1> ~ BoundedVec<T, L2>`):** Emit `L1 == L2` (as `L1 - L2 <= 0 ∧ L2 - L1 <= 0`).
   - **Function `when` Preconditions:** At call `f<..., L_1, ...>(args)` where `f` declares `when P(const_params)`, substitute `L_i` into `P` and emit `LenObligation::Entails(Φ_path, P[L_i], E-IDX-CONSTRAINT-UNPROVEN)`.
   - **Static Indexing (`xs[i]`):** On `xs: [T; N]` or `xs: BoundedVec<T, CAP>`, emit `LenObligation::Entails(Φ_path, 0 <= i ∧ i < len(xs), E-IDX-BOUNDS-UNPROVEN)`.
   - **Dominator Path Facts ($\Phi_{\text{path}}$):** Collect linear guards from dominating `if`, `when`, `match`, `for` loop bounds, `design` `must` invariants, and SSA re-versioning (`R-FLOW-01..05`, killing mutated `var`s and post-`yield` `self_e` fields).

#### 3-Stage Stratified Discharge Engine (`P1.5`)

```text
fn discharge_len_obligation(ctx: &mut TypeCheckCtx, ob: &LenObligation) -> DischargeResult:
  -- ═══════════════════════════════════════════════════════════════════════════
  -- STAGE 0: O(k log k) Structural Affine Normal-Form Equivalence (< 10 µs)
  -- Discharges `Str<M + N> == Str<N + M>`, `[T; (N - K) + K] == [T; N]`,
  -- and tautological inequalities `c_0 >= 0` with zero solver calls!
  -- ═══════════════════════════════════════════════════════════════════════════
  if ob.is_syntactic_tautology():
    return DischargeResult::Proven(Cert::Trivial)

  -- ═══════════════════════════════════════════════════════════════════════════
  -- STAGE 1: Exact QF_IDL (Integer Difference Logic) via SPFA Potential Graph (< 500 µs)
  -- Every constraint of the form `x - y <= c` (or `x <= c` / `-y <= c` via virtual ZERO node v_0)
  -- becomes a directed weighted edge `y --(c)--> x`.
  -- ═══════════════════════════════════════════════════════════════════════════
  if ob.fits_qf_idl():
    G = build_diff_graph(ob.path_facts)                -- Includes `v_0 --(0)--> N` (N >= 0 for all UInt)
    -- Negate target inequality `a - b <= c`  ==>  `b - a <= -(c + 1)` (exact integer negation!)
    neg_edge = (a --(-(c + 1))--> b)
    G.add_edge(neg_edge)

    match spfa_find_negative_cycle(G):
      | Some(cycle_edges):
          -- UNSAT! The sum of weights around `cycle_edges` is W < 0, which directly
          -- constructs a minimal Wall 2 `0x06 Farkas` certificate with all-1 multipliers!
          return DischargeResult::Proven(Cert::Farkas0x06(cycle_edges, multipliers = [1, ..., 1]))
      | None:
          -- SAT! Shortest-path distances `dist[v]` give a concrete integer counterexample!
          model = { v: dist[v] - dist[v_0] for v in G.vertices }
          return DischargeResult::Refuted(Counterexample(model))

  -- ═══════════════════════════════════════════════════════════════════════════
  -- STAGE 2: Full QF_LIA (Presburger Simplex + Gomory Cuts)
  -- Triggered ONLY for >= 3-variable linear forms (e.g. `2*M + N <= CAP`).
  -- Strictly bounded by `gift.toml [limits.arith_discharge].tier1_budget_ms`.
  -- ═══════════════════════════════════════════════════════════════════════════
  match run_qf_lia_simplex(ob.path_facts, ob.negated_goal, ctx.limits.tier1_budget_ms):
    | Unsat(farkas_weights) => return DischargeResult::Proven(Cert::Farkas0x06(farkas_weights))
    | Sat(model)            => return DischargeResult::Refuted(Counterexample(model))
    | Timeout               => return DischargeResult::Unknown   -- Fail-Closed!
```

**Fail-Closed Rule:** `Refuted(model)` and `Unknown` **never** fall back to runtime bounds checks silently; they deterministically emit **`E-IDX-BOUNDS-UNPROVEN`** / **`E-IDX-CONSTRAINT-UNPROVEN`** / **`E-IDX-UNDERFLOW`** with the concrete counterexample assignment (e.g., `counterexample: M = 3, K = 5 violates K <= M`).

---

## 4. Tarjan SCC Private-Helper Signature Inference (`P1.0`–`P1.5`)

### 4.1 Intra-Module Private Call Graph & Iterative Tarjan SCC Ordering

Private helper inference is strictly **intra-module**. Every `export`, `export(workspace)`, and `export(pkg)` item acts as a **hard boundary firewall** whose signature is fixed in `P1.0` Phase A.

1. **Private Call Graph $G_{\text{priv}}(M) = (V_{\text{priv}}, E_{\text{priv}})$:**
   - $V_{\text{priv}}$: All non-`export` top-level `fn` declarations in module $M$, ordered strictly by canonical `HirId`.
   - $E_{\text{priv}}$: Directed edge $(u \to v)$ iff $u$'s `L0-HIR` body contains any resolved `HirExpr::FnRef(v)` (including calls, `|>` pipeline stages, and first-class function values passed to HOFs).
2. **Iterative Tarjan SCC (`compute_sccs_reverse_topo`):**
   - Uses an explicit workstack (zero host recursion-stack overflow even on 10,000-function generated modules).
   - Emits strongly connected components $[C_1, C_2, \dots, C_k]$ directly in **reverse topological order** (leaves/callees first, callers last).
   - Within each $C_i$, functions are sorted ascending by `HirId` so metavariable allocation is 100% independent of graph traversal tie-breaking.

### 4.2 Exact 4-Phase Per-SCC Solver Algorithm

```text
fn infer_module_private_sccs(
    ctx: &mut TypeCheckCtx,
    M: &HirModule,
    Φ: &NominalTable,
    Θ: &CoherenceIndex
) -> Result<(), DiagError>:
  -- PHASE A: Immutable Export Boundary Registration & Firewall
  enforce_export_signature_firewall(ctx, M, Φ)?        -- E-TYP-EXPORT-SIG-REQUIRED, E-VIS-PRIVATE-TYPE-IN-EXPORT
  verify_embed_dag_acyclic(ctx, Φ)?                    -- E-TYP-ERR-EMBED-CYCLE

  -- PHASE B: Iterative Tarjan SCC (Reverse Topological Order)
  sccs = compute_sccs_reverse_topo(build_priv_call_graph(M))

  -- PHASE C: Solve Each SCC C_i Independently
  for C_i in sccs:
    reset_scc_var_counters(ctx)                        -- Deterministic TyVarId/RowVarId/DimVarId = 0..
    ctx.current_level = 1                              -- ℓ_scc = 1

    -- Step 1: Seed Monomorphic Signatures for Every f ∈ C_i
    scc_sigs = Map<DefId, SccFnSeed>()
    for f in C_i.sorted_by_hir_id():
      -- Bind explicit `<T_1..T_m>` as RigidParam within f's body
      rigid_params = bind_explicit_generics(ctx, f)
      param_tys    = [p.annotated_ty ?? alloc_ty_var(ctx, 1, ValueTy, p.span) for p in f.params]
      ret_ty       = f.annotated_ret ?? alloc_ty_var(ctx, 1, ValueTy, f.span)
      err_var      = alloc_scc_err_bitset(ctx, f.annotated_err)        -- Starts at ∅ (closed if annotated)
      eff_row      = f.annotated_eff ?? alloc_row_var(ctx, 1, f.span)  -- Exactly ONE tail var ρ_f per f!
      zone_var     = Zone::Z_A                                         -- Least element of Z_A <: Z_B <: Z_C
      scc_sigs[f]  = SccFnSeed { rigid_params, param_tys, ret_ty, err_var, eff_row, zone_var }

    -- Step 2: Simultaneous Bidirectional Constraint Generation Over All f ∈ C_i
    err_edges  = EmptyVec<ErrFlowEdge>()               -- (src_err -> dst_err, optional catch_mask)
    zone_edges = EmptyVec<(DefId, DefId)>()
    for f in C_i.sorted_by_hir_id():
      -- Recursive call `f -> g` (g ∈ C_i):
      --   * If g has NO explicit generics: unify MONOMORPHICALLY against `scc_sigs[g]`!
      --   * If g HAS explicit `<T>`: instantiate g's explicit generics, unify err/eff/zone
      --     monomorphically, and record parameter-flow edges in `G_param(C_i)`.
      -- Upstream call `f -> h` (h ∈ C_j, j < i, or `export*`):
      --   * Instantiate `h`'s finalized `CanonScheme` at `ctx.current_level`.
      generate_body_constraints(ctx, f, &scc_sigs, &mut err_edges, &mut zone_edges)?

    -- Step 3: Coupled Fixed-Point Solving
    -- (3a) HM types & Z^k dimensions are unified eagerly during Step 2 (union-find + occurs/skolem check).
    -- (3b) Remy effect rows are unified eagerly during Step 2 (with shared-tail cycle check).
    -- (3c) ACI Error-Union Bitset Worklist Fixed Point (64-bit word-parallel OR):
    worklist = Queue::from(C_i)
    while let Some(u) = worklist.pop_front():
      for edge in err_edges.outgoing(u):
        -- Apply `[T-CATCH-NARROW]` set-difference mask if call is inside `catch`
        propagated = edge.src_bits & !edge.catch_covered_mask
        if (scc_sigs[edge.dst].err_bits | propagated) != scc_sigs[edge.dst].err_bits:
          scc_sigs[edge.dst].err_bits |= propagated
          worklist.push_back(edge.dst)

    -- (3d) Zone Chain Fixed Point (height 2: Z_A <: Z_B <: Z_C):
    repeat at most 2 times:
      for (u, v) in zone_edges:
        scc_sigs[u].zone = max(scc_sigs[u].zone, scc_sigs[v].zone)

    -- (3e) Resolve any deferred 3-tier `?` lifts whose ceilings are now closed
    discharge_deferred_try_lifts(ctx, Φ, Θ)?

    -- PHASE D: Generalization, Row Closure, Coherent Discharge & Poly-Rec Check
    for f in C_i.sorted_by_hir_id():
      -- Close unused non-HOF open row tail `ρ_f := <>` (HOF callback row tails stay polymorphic!)
      close_non_hof_row_tail(ctx, &scc_sigs[f])
      -- Generalize free metavars at level >= 1 (respecting MVS-2A value restriction & Skolem rigidity)
      scheme = generalize_fn_scc(ctx, f, &scc_sigs[f], Θ)?
      -- Reject unconstrained non-generalizable metavars (`E-TYP-AMBIGUOUS-INFER`)
      reject_ambiguous_unconstrained_vars(ctx, f, &scheme)?
      commit_finalized_scheme(ctx, f, scheme)

    -- P1.5 Polymorphic Recursion Check on G_param(C_i) if C_i has explicit generics & cycles
    if C_i.has_cycle() && C_i.has_explicit_generics():
      check_poly_recursion_g_param(ctx, C_i)?          -- E-TYP-POLY-RECURSION
```

### 4.3 Formal Proof of Polynomial Convergence & Complexity

**Theorem (Polynomial Termination & Convergence of `infer_module_private_sccs`):**  
Let $N$ be the `L0-HIR` node count of module $M$, $|\mathcal{A}_M| \le N$ the number of distinct nominal error atoms in $M$, and $L_i$ the number of effect-label occurrences in SCC $C_i$. Then `infer_module_private_sccs` converges to the unique principal least fixed point in strictly polynomial time:
$$T(M) = O\!\left(N \cdot \alpha(N) + \sum_{i=1}^{k} L_i^2 + |E_{\text{priv}}| \cdot \frac{|\mathcal{A}_M|^2}{64} + |V_{G_{\text{param}}}| \cdot |E_{G_{\text{param}}}|\right)$$

*Proof:*
1. **Tarjan SCC:** Iterative DFS visits each vertex and edge once: $O(|V_{\text{priv}}| + |E_{\text{priv}}|)$.
2. **HM Union-Find & $\mathbb{Z}^k$ Dimensions:** Path-compressed union-find over hash-consed DAG nodes processes $O(N)$ equations in $O(N \cdot \alpha(N))$ time. Each `occurs_and_adjust_level` is bounded by `max_inferred_type_nodes`. Each `unify_dim` terminates in $O(|\text{supp}| \log(\max |k_j|))$ with zero backtracking.
3. **Remy Effect-Row Unification:** Each $f \in C_i$ allocates at most **one** row tail variable $\rho_f$, and recursive calls inside $C_i$ unify monomorphically against $\rho_g$ (no fresh row instantiation inside cycles). Every `[U-ROW-SWAP]` strictly decreases the multiset of unmatched head labels, and Leijen's shared-tail guard aborts any cycle immediately (`E-EFF-RECURSIVE-ROW`). Total swaps in $C_i$ are strictly bounded by $O(L_i^2)$.
4. **Error-Union Fixed Point (Knaster–Tarski):** The transfer function $F_v(\vec{x}) = E_{\text{local}}(v) \cup \bigcup_{(v \to u)} (x_u \setminus M_{v,u})$ is monotone over the finite join-semilattice $(\mathcal{P}(\mathcal{A}_M), \subseteq, \cup, \emptyset)$ of height $|\mathcal{A}_M|$. Each function's bitset can gain a `1`-bit at most $|\mathcal{A}_M|$ times; each bitset OR takes $\lceil |\mathcal{A}_M|/64 \rceil$ word operations, bounding total worklist time by $O(|E_{\text{priv}}| \cdot |\mathcal{A}_M|^2 / 64)$.
5. **Zone Chain:** The 3-element chain $Z_A <: Z_B <: Z_C$ has height 2, reaching its least fixed point in $\le 2$ passes ($O(|E_{\text{priv}}|)$).
6. **Polymorphic Recursion (`P1.5`):** Bellman–Ford / positive-cycle detection on $G_{\text{param}}(C_i)$ takes $O(|V_{G_{\text{param}}}| \cdot |E_{G_{\text{param}}}|)$.

Every phase terminates in strictly polynomial time with zero exponential blowup. $\blacksquare$

---

### 4.4 Rank-2 `'t` Skolem Escape Rejection (`SKOLEM-PRIV-1..3`)

Multi-tenant isolation in Gift is enforced at zero runtime cost using **Rank-2 Skolemized tenant brands `'t`**. Whenever execution enters `auth_scope(token) { body }` or `impersonate(actor) { body }`:

```text
fn check_auth_scope(ctx: &mut TypeCheckCtx, token_expr: HirExprId, body: HirExprId, span: ByteSpan):
  -- 1. Increment lexical level and mint a rigid Skolem brand `'t_0` at the NEW level
  ctx.current_level += 1
  sk_level = ctx.current_level
  sk_id    = alloc_skolem_id(ctx)
  sk_ty    = ctx.ty_arena.intern(TyNode::Skolem(sk_id, sk_level, span))

  -- 2. Push `Tenant<'t_0>` capability into ambient scope Σ and typecheck `body`
  (out_ty, out_err, out_eff) = check_with_ambient_tenant(ctx, sk_ty, body)?

  -- 3. Exit lexical level
  ctx.current_level -= 1

  -- 4. SKOLEM-PRIV-3 (Exit Firewall — Value AND Error Union):
  --    Verify `'t_0` does NOT appear free in `out_ty` OR `out_err`!
  if contains_skolem(ctx, out_ty, sk_id):
    emit_diag(ctx, E-EFF-TENANT-BRAND-MISMATCH, body.span, "tenant brand escapes auth_scope return value")
  if contains_skolem_in_err(ctx, out_err, sk_id):
    emit_diag(ctx, E-EFF-TENANT-BRAND-MISMATCH, body.span, "tenant-branded error escapes auth_scope; handle in catch")
```

**How All Three Escape Vectors Are Closed:**
- **`SKOLEM-PRIV-1` (Top-Level Private Helper Polymorphism):** A top-level private helper `fn load_user(id) { Db.query(id) }` at $\ell = 1$ has no rigid Skolem in scope; Phase D generalizes its ambient brand to $\forall 't : \text{Brand}.\; \dots \text{ with } \text{Tenant}\langle 't \rangle$. Calling `load_user` inside `auth_scope` at $\ell = 2$ instantiates `'t := 't_0` cleanly.
- **`SKOLEM-PRIV-2` (Outer `var` / Closure / Metavar Escape):** If an outer `var leaked = None` (allocated at $\ell = 1$, so `?α @ 1`) attempts `leaked = Some(query)` inside `auth_scope` ($\ell = 2$, where `query : Query<'t_0, Row, B>`), `occurs_and_adjust_level` immediately detects `sk_level (2) > target_level (1)` and rejects with **`E-EFF-TENANT-BRAND-MISMATCH`** before the block even finishes!
- **`SKOLEM-PRIV-3` (Branded Error-Union Escape):** If an inferred private helper fails with `TenantErr<'t>`, propagating `?` out of `auth_scope` puts `TenantErr<'t_0>` into `out_err`; Step 4 catches `'t_0 ∈ ftv(out_err)` and rejects with **`E-EFF-TENANT-BRAND-MISMATCH`**.

---

### 4.5 `E-TYP-EXPORT-SIG-REQUIRED` & Visibility Containment Boundary Firewall

In `P1.0` Phase A, every declaration with visibility $\text{vis}(f) \in \{\text{export(pkg)}, \text{export(workspace)}, \text{export}\}$ (`fn`, `design` `on` transition, or `effect` op) passes through the **Export Boundary Firewall**:

```text
fn enforce_export_signature_firewall(ctx: &mut TypeCheckCtx, M: &HirModule, Φ: &NominalTable):
  for item in M.exported_callables():
    -- 1. Mandatory Explicit Parameters, Non-Unit Return, Non-Never Error, Non-Pure Effect Row
    missing = check_omitted_export_clauses(item)
    if !missing.is_empty():
      -- Run bounded local inference on item.body to synthesize the exact Return-First Quick-Fix:
      -- `-> T ! E with R` (Doc 39 §0 Drift #7 / Doc 44 §3.5)
      inferred_sig = infer_single_item_for_quickfix(ctx, item)
      emit_diag(ctx, E-TYP-EXPORT-SIG-REQUIRED, item.sig_span, MachineApplicable(inferred_sig))

    -- 2. Visibility Containment Check (`E-VIS-PRIVATE-TYPE-IN-EXPORT`)
    for nom_def in nominal_types_in_signature(item.sig):
      if Φ.visibility(nom_def) < item.visibility:
        emit_diag(ctx, E-VIS-PRIVATE-TYPE-IN-EXPORT, item.sig_span, nom_def)
```

**Why This Firewall Guarantees 100% Salsa `GFI1 v2` Early Cutoff:**
Because every `export*` signature is syntactically complete and immutable before Phase B begins, editing the body of any `private fn` (even changing its inferred types, error union, or effect row across an entire private SCC) **cannot** alter any `export*` signature unless it violates an `export*` body's checking constraint. Consequently, `GFI1 v2` Section `0x0001` (`type_effect_hash`) remains bit-for-bit unchanged across private refactors, triggering **zero** downstream module or package recompilation.

---

## 5. End-to-End Trace, Diagnostic Matrix, `gift.toml` Limits & Constitutional Audit

### 5.1 Worked End-to-End Multi-Solver Trace

Consider a module combining private SCC inference, Remy row unification, ACI error narrowing + 3-tier `?` lift, $\mathbb{Z}^k$ dimensional cancellation, `Str<M + N>` `QF_IDL` discharge, and Rank-2 `'t` brand polymorphism:

```gift
// Private helper (unannotated) — inferred in SCC C_1
fn build_memo(prefix, suffix, sold, quote) {
  let tag = concat(prefix, suffix)                  // Str<M> + Str<N> -> Str<M + N> (Stage 0 AffineLen)
  let leg = fx_convert(sold, quote)?                // Qty<DimCurrency<Dst>, S> ! FxErr; Z^k cancels DimCurrency<Src>
  let row = Db.insert_audit(tag, leg)?              // with Tenant<'t> + Db; ! DbErr
  row.id
}

export fn execute_fx<const M: UInt, const N: UInt>(
  prefix: Str<M>,
  suffix: Str<N>,
  sold: Money<Usd>,
  quote: FxQuote<Usd, Eur>,
  token: AuthToken
) -> AuditId ! BillingErr | FxErr with Db + Auth
when M + N <= 64 {
  auth_scope(token) {                               // ℓ: 1 -> 2, mints rigid Skolem 't_0 @ 2
    let id = build_memo(prefix, suffix, sold, quote) catch {
      e: DbErr => fail BillingErr.DbFailure(e)      // [T-CATCH-NARROW]: {DbErr, FxErr} \ {DbErr} ∪ {BillingErr}
    }?                                              // Tier 1 ACI identity: {BillingErr, FxErr} ⊆ {BillingErr, FxErr}
    id                                              // SKOLEM-PRIV-3: 't_0 ∉ ftv(AuditId) ∪ ftv(BillingErr | FxErr) -> OK!
  }
}
```

**Trace Through `gift-check` (`P1.0`–`P2.0`):**
1. **`P1.0`:** `execute_fx` passes `E-TYP-EXPORT-SIG-REQUIRED` (all params, return, `! BillingErr | FxErr`, `with Db + Auth` explicit). `G_priv` contains singleton SCC `C_1 = [build_memo]`.
2. **`P1.1`–`P1.2` (`C_1`):**
   - `build_memo` seeds `α_0..α_3, β, ε_bits = ∅, ρ_0 @ 1, ζ = Z_A`.
   - `concat` unifies `α_0 = Str<L_0>`, `α_1 = Str<L_1>`, yielding `tag : Str<L_0 + L_1>`.
   - `fx_convert` unifies `α_2 = Qty<DimCurrency<δ_src>, S_src>`, `α_3 = FxQuote<δ_src, δ_dst>`; `unify_dim` cancels `DimCurrency<δ_src>^1 * DimCurrency<δ_src>^-1 = 1` in $O(1)$ with zero backtracking, and inserts `FxErr` into `ε_bits`.
   - `Db.insert_audit` unifies `ρ_0 := <Tenant<?t> | <Db | ρ_1>>` and inserts `DbErr` into `ε_bits`.
3. **`P1.3` (`C_1` Generalization):** Closes `ρ_1 := <>`, canonicalizes `ε_bits -> DbErr | FxErr`, generalizes `build_memo` to $\forall M, N, C_1, C_2, 't.\; (\text{Str}\langle M\rangle, \text{Str}\langle N\rangle, \text{Money}\langle C_1\rangle, \text{FxQuote}\langle C_1, C_2\rangle) \to \text{AuditId} \;!\; \text{DbErr} \mid \text{FxErr} \text{ with } \text{Tenant}\langle 't\rangle + \text{Db}$.
4. **`P1.2`–`P2.0` (`execute_fx`):**
   - `auth_scope` enters $\ell = 2$, instantiates `'t := 't_0 @ 2`, discharges `M + N <= 64` via Stage 0/1 `QF_IDL` from `when M + N <= 64`.
   - `catch` eliminates `DbErr` via Maranget cover and adds `BillingErr`, narrowing to `BillingErr | FxErr`.
   - `?` resolves both atoms in Tier 1 (zero-cost discriminant identity).
   - `SKOLEM-PRIV-3` verifies `'t_0` does not appear in `AuditId` or `BillingErr | FxErr`.
   - `GFI1 v2` Section `0x0001` hashes the canonicalized `execute_fx` signature via SHA-256 (`"GIFT:IFACE:TYPE_EFFECT:V2\0"`).

---

### 5.2 Complete `gift-check` (`P1.0`–`P2.0`) Diagnostic & Blame Matrix

| Diagnostic Code | Pass | Trigger Condition | Primary & Blame-Provenance Spans |
| :--- | :---: | :--- | :--- |
| **`E-TYP-MISMATCH`** | `P1.2` | Structural type unification failure or unmatched `?` error atom | Primary: site; Labels: highest-authority `Expected` root + `Inferred` root |
| **`E-TYP-INFINITE-TYPE`** | `P1.2` | Occurs-check $\alpha \in \text{ftv}(\tau)$ in `occurs_and_adjust_level` | Primary: unifying site; Label: metavar creation span |
| **`E-TYP-EXPORT-SIG-REQUIRED`** | `P1.0` | `export*` fn/on/effect omits param type, return, `! E`, or `with Eff` | Primary: declaration header (`MachineApplicable` Return-First fix) |
| **`E-VIS-PRIVATE-TYPE-IN-EXPORT`** | `P1.0` | `export*` signature exposes lower-visibility nominal type | Primary: signature span; Label: private `type` definition |
| **`E-TYP-AMBIGUOUS-INFER`** | `P1.3` | Unconstrained non-generalizable metavar (e.g., unused `Vec.new()`, `{dec}`) | Primary: originating expression span |
| **`E-TYP-POLY-RECURSION`** | `P1.5` | Positive cycle or const-generic drift in $G_{\text{param}}(C_i)$ | Primary: recursive call edge + cycle witness |
| **`E-TYP-ERR-EMBED-CYCLE`** | `P1.0` | Cyclic `..SubErr` embedding in $G_{\text{embed}}$ | Primary: embedding arm + minimal cycle path |
| **`E-TYP-AMBIGUOUS-ERR-LIFT`** | `P1.2` | $\ge 2$ Tier-2 `..SubErr` paths (incl. diamond) or $\ge 2$ Tier-3 `Into` impls | Primary: `e?` span; Labels: all colliding wrapper paths / `coherent handle` spans |
| **`E-TYP-AMBIGUOUS-VARIANT`** | `P1.2` | Unqualified `.Variant` or `Path.Variant` matches $\ge 2$ error atoms | Primary: pattern span; Labels: colliding `CanonTag` atoms |
| **`E-COH-ERR-UNION-TARGET`** | `P1.0` | `coherent handle` targets anonymous error union `A \| B` | Primary: `handle` target span |
| **`E-EFF-RECURSIVE-ROW`** | `P1.2` | Row occurs-check or Leijen shared-tail cycle in `unify_row` | Primary: unifying call/site; Label: conflicting row tail origin |
| **`E-EFF-UNHANDLED`** | `P1.2`/`P2.0` | Unhandled effect label against closed row `<>` | Primary: effect invocation; Label: enclosing `with` signature |
| **`E-EFF-TENANT-BRAND-MISMATCH`** | `P1.2`/`P2.0` | `SKOLEM-PRIV-2` (`sk_level > target_level`) or `SKOLEM-PRIV-3` exit escape | Primary: escape site; Label: `auth_scope` Skolem binding span |
| **`E-EFF-SHADOWED-TENANT`** | `P2.0` | Nested `Tenant` handler when `Tenant<_>` already in row | Primary: inner handler; Label: outer `Tenant` scope |
| **`E-EFF-ROLE-ESCALATION`** | `P2.0` | `Session<Member>` widened to `Session<OrgAdmin>` | Primary: call/coercion site; Label: required role bound |
| **`E-EFF-CPS-IN-NONCPS`** | `P2.0` | `Yield`/`Retry`/`timeout` in `ctx.non_cps_rows` (`Db.tx`) | Primary: CPS effect call; Label: enclosing `!CPS` barrier |
| **`E-CPS-ERR-UNION-LIVE-ACROSS-YIELD`** | `P2.0` | `contains_err_union(Γ(x))` for $x \in \text{frame\_locals}(p)$ across `yield` | Primary: `yield` span; Label: live local binding span |
| **`E-DIM-MISMATCH`** / **`E-TYP-CURRENCY-MISMATCH`** | `P1.2` | Nonzero $\mathbb{Z}^k$ exponent delta or gcd divisibility failure | Primary: operator/call site; Exact signed exponent diff vector |
| **`E-DIM-EXPONENT-OVERFLOW`** | `P1.2` | Checked `i32` overflow in $\mathbb{Z}^k$ dimension arithmetic | Primary: type/dimension expression span |
| **`E-DIM-SCALE-MISMATCH`** / **`E-DIM-SILENT-PRECISION-LOSS`** / **`E-DIM-EXACT-DIV-IMPOSSIBLE`** / **`E-DIM-AFFINE-ADD`** | `P1.2` | Violation of Scale Laws `S1`–`S4` | Primary: operator span (+ `MachineApplicable` `.widen_scale<>()` for `S1`) |
| **`E-IDX-NONLINEAR`** | `P1.0` | Symbolic × symbolic product in `IdxExpr` (`QF_NIA` ban) | Primary: index expression span |
| **`E-IDX-UNDERFLOW`** / **`E-IDX-BOUNDS-UNPROVEN`** / **`E-IDX-CONSTRAINT-UNPROVEN`** | `P1.5` | `QF_IDL`/`QF_LIA` refutation or budget timeout (fail-closed) | Primary: index/call site + concrete integer counterexample model |

---

### 5.3 Configurable Bounds (`gift.toml` — Zero Magic Numbers, Law 9)

All solver limits are Class 2 configurable defaults in `gift.toml` (never hardcoded compiler ceilings):

```toml
[limits.typecheck]
max_inferred_type_nodes = 4096      # Guard against pathological nested let-polymorphism DAGs
max_row_swap_steps      = 1024      # Per-equation Remy row rewrite budget
max_embed_path_depth    = 32        # Acyclic G_embed traversal depth limit
max_scc_size            = 512       # Advisory guardrail for monolithic mutual-recursion SCCs

[limits.arith_discharge]
tier1_budget_ms         = 25        # Stage 1 QF_IDL + Stage 2 QF_LIA inline typecheck budget
max_interval_splits     = 64        # Bounded Box-IntervalCert splitting for P6 discharge
```

---

### 5.4 25-Point Supreme Audit Constitution Compliance

| Constitutional Law | Compliance Proof |
| :--- | :--- |
| **Law 1 (Zero-Fear-of-Backend-Complexity)** | Full Remy/Kiselyov level unification, Leijen shared-tail cycle detection, 3-tier `?` lifting, Kennedy $\mathbb{Z}^k$ Abelian pivoting, `QF_IDL`/`QF_LIA` SPFA/Simplex, and Tarjan SCC inference live cleanly in Wall 1 `gift-check` while keeping user syntax effortless. |
| **Law 2 (Pure Design Only)** | 100% target-neutral algebraic data models, exact algorithms, and proofs; zero `.rs` implementation. |
| **Laws 4–8 (`0 @`, `7` Constructs, `30` Keywords, Return-First)** | Zero new syntax, zero new keywords; `E-TYP-EXPORT-SIG-REQUIRED` emits canonical Return-First `-> T ! E with R`. |
| **Law 9 (Zero Magic Numbers)** | Every solver bound (`max_inferred_type_nodes`, `max_row_swap_steps`, `tier1_budget_ms`) lives in `gift.toml`. |
| **Law 11 & 12 (Honest Impossibilities & `+0` Wall 2 TCB)** | `QF_NIA` is syntactically excluded (`E-IDX-NONLINEAR`); `Qty<D, S>`, rows, and `coherent handle` erase completely before `M0-ANF`; `QF_IDL` SPFA directly emits existing Wall 2 `0x06 Farkas` certificates (**+0 LOC Wall 2 `{syn, sha2}` TCB**). |
| **Law 18 & 21 (Rank-2 Tenant Isolation & Axiom A2)** | `SKOLEM-PRIV-1..3` closes value + error-union brand escape; `CPS-ERR-UNION-1` blocks unstable error-union discriminants from `GSP2` checkpoints. |
| **Law 23 & 25 (Diagnostics, Reproducible `GFI1 v2` & Zero-Drift SSOT)** | Deterministic per-SCC var IDs + canonical $\alpha$-renormalization + `CanonTagBytes` sorting guarantee bit-exact SHA-256 `GFI1 v2` hashes; 100% aligned with Docs 39, 40, 44, 46, and 48. |
