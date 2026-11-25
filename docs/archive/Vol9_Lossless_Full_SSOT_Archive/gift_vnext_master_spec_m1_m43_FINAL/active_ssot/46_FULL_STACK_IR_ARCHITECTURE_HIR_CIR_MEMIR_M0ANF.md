# 46. Full-Stack Target-Independent IR Architecture (`CST/AST` -> `L0-HIR` -> `L1-CIR` -> `L1-MemIR` -> `M0-ANF` + `GFVM1`) & Canonical Binary IR (`GFIR1`)

> **Status:** Normative Architecture Lock (Milestone 37 — Pure Design Only, Zero Rust Implementation)  
> **Constitutional Authority:** Audited against the Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`) and Milestone 36 Locks (`Docs 37–45`, `ADR-053..ADR-062`).  
> **Mandate:** Directly resolves the CTO's foundational compiler-architecture question:  
> *"全层文法、语法与形式化规则...还有什么一切其他的？都必须找到极致最优！是直接生成rust还是llvm的ir？否则以后要弄别的语言要从我的ir出发做别的语言的生成器？"*  
> **Budget Impact:** **`+0` global keywords** (frozen at 30, Law 6) · **`+0` `@` tokens** (Law 4) · **`+0` top-level constructs** (frozen at 7, Law 5) · **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB** (Law 12) · **Zero `.rs` implementation** (Law 2).

---

## Executive Verdict: Neither a Rust Transpiler Nor an LLVM Frontend

Gift v1.0 is **NOT** a Rust transpiler, and it is **NOT** an LLVM frontend. Both **Rust-0** (`gift-codegen-rust`) and **LLVM IR** (`gift-codegen-llvm`) are **replaceable, stateless downstream backends** plugged into Gift's **Pareto-Optimal 5-Tier Target-Independent IR Stack**, decoupled behind the canonical binary IR container **`GFIR1`**.

### Why "Rust-Only" and "LLVM-Only" Are Both Suboptimal — And Why `GFIR1` Is the Unique Pareto Optimum

| Strategy | Day-1 Velocity & Safety | Wall 2 `{syn, sha2}` Auditability | Zero-`rustc` Dev / Plugin Speed | Future LLVM / Cranelift / C23 / Wasm32 / Polyglot SDKs | Verdict |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **A. Direct Rust Transpiler Only** (`AST -> Rust`) | High | High | Poor (`rustc` on every edit) | **Broken** — semantics leak into Rust syntax/NLL; future backends must reverse-engineer generated Rust | **REJECTED** |
| **B. Direct LLVM IR Only** (`AST -> LLVM IR`) | Low (must rebuild ABI, DWARF, runtime, safety checks on Day 1) | **Broken** — Wall 2 cannot audit `core_m0` via `syn`; LLVM IR is untyped-pointer unsafe | Poor (LLVM middle-end overhead) | Medium — LLVM IR erases high-level ownership, typestate, ACI errors, and `RelPlan` | **REJECTED** |
| **C. Gift 5-Tier Target-Independent IR + `GFIR1`** (`CST/AST -> L0-HIR -> L1-CIR -> L1-MemIR -> M0-ANF + GFVM1`) | **Optimal** (Day-1 zero-`unsafe` Rust-0 AOT + `<50ms` `gift-vm` dev/DST) | **Optimal** (`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}`) | **Optimal** (`<50ms` `GFVM1` + Path C DDC oracle) | **Optimal** — every future backend (LLVM, Cranelift, C23, Wasm32, Go/TS/Python/Swift SDKs) consumes `.gfir` (`GFIR1`) directly with **zero frontend coupling** | **LOCKED (PARETO OPTIMAL)** |

**The Golden Architectural Law (Target Independence):**
> Every semantic decision in Gift — syntax desugaring, name resolution, bidirectional typing, ACI error canonicalization, row-effect evidence, `coherent handle` dictionary selection, dimensional/linear-length checking, flow-SMT refinement, Maranget pattern compilation, MVS-2A ownership & borrow-conflict resolution, `PersistedCps` state-machine framing, `StaleView` decay, 4-way recovery, Zone A/B/C seams, and `M0-ANF` kernel extraction — is **100% resolved before `GFIR1`**.  
> **No backend is ever permitted to infer types, select dictionaries, infer ownership, resolve borrow conflicts, or choose overflow semantics.**

---

## 1. The 5-Tier Target-Independent IR Pipeline (`P0`–`P8`)

```text
  .gift UTF-8 Source
         │
         ▼  P0.0–P0.5 (gift-syntax: LL(2) + 20-Tier Pratt + ASI + TriviaMap)
  ┌─────────────────────────────────────────────────────────────────────────┐
  │ TIER 1: Surface CST / AST  (100% lossless round-trip for gift fmt/LSP)  │
  └─────────────────────────────────────────────────────────────────────────┘
         │
         ▼  P1 (gift-hir: Macro-local syntactic desugaring; span-erased HirId)
  ┌─────────────────────────────────────────────────────────────────────────┐
  │ TIER 2: L0-HIR  (Desugared High-Level IR — zero surface sugar)          │
  │  Eliminates: 1-level `_`, `|>`, `|>`+`?`, virtual `;`, `??`, `T?`,      │
  │  `is`, `if let`, string interp, duration/byte literals, `compensate`    │
  └─────────────────────────────────────────────────────────────────────────┘
         │
         ▼  P2–P3.75 (gift-check: Resolve + BiDir Type + Flow-SMT + Maranget + P3.75 const)
  ┌─────────────────────────────────────────────────────────────────────────┐
  │ TIER 3: L1-CIR  (Canonical Typed Core IR — System-F + Effects + Dims)   │
  │  Eliminates: lexical names, `.Variant`, metavars, ACI `! E1 | E2` order,│
  │  effect rows, `coherent handle` lookup, DimVector/LenExpr, match syntax,│
  │  `P3.75 const` (via gift-vm Role 4), `RelPlan` normalization, Zones A/B/C│
  └─────────────────────────────────────────────────────────────────────────┘
         │
         ▼  P4.1–P4.5 (gift-memir: MVS-2A + 5 NLL Locks + PersistedCps + Seams)
  ┌─────────────────────────────────────────────────────────────────────────┐
  │ TIER 4: L1-MemIR  (Target-Independent Ownership, Borrow & CPS CFG IR)   │
  │  Encodes: explicit CopyVal/Borrow/MutBorrow/Own, LastUseMove, CowMakeMut│
  │  (loop-hoisted), PerceusReuse, EndBorrow/Drop, SplitAtMut, StaleView,   │
  │  PersistedCps __bb frames, 4-way Recovery/Saga, SyncPin/AsyncDma seams  │
  └───────────────┬─────────────────────────────────────────┬───────────────┘
                  │                                         │
                  │ Zone A (`core_m0`)                      │ All Zones (A/B/C)
                  ▼  P5 (M0-ANF Extraction)                 │
  ┌─────────────────────────────────────────┐               │
  │ TIER 5A: M0-ANF  (Pure, Total, Zero-    │               │
  │  Alloc 5-Shape Acyclic DAG Kernel IR)   │               │
  │  -> P6 Wall 1 SMT/6-Engine -> GFC1 v2   │               │
  │  -> Wall 2 gift-verifier {syn, sha2}    │               │
  └───────────────┬─────────────────────────┘               │
                  │                                         │
                  └────────────────────┬────────────────────┘
                                       ▼
          ╔═══════════════════════════════════════════════════════════╗
          ║   CANONICAL BINARY IR CONTAINER:  GFIR1  (.gfir)          ║
          ║   (Target-ABI-Neutral, BLAKE3-Verified, Span-Separable)   ║
          ╚═══╤═════════╤═════════╤═════════╤═════════╤═════════╤═════╝
              │         │         │         │         │         │
     ┌────────┘   ┌─────┘     ┌───┘     ┌───┘     ┌───┘         └──────────┐
     ▼            ▼           ▼         ▼         ▼                        ▼
 ┌────────┐  ┌─────────┐  ┌────────┐ ┌──────┐ ┌────────┐            ┌─────────────┐
 │ Rust-0 │  │  GFVM1  │  │ LLVM   │ │CLIF /│ │  C23 / │            │ Polyglot    │
 │ (Day-1 │  │(TIER 5B)│  │  IR    │ │Crane-│ │ Wasm32 │            │ SDK/Bindgen │
 │ AOT +  │  │Dev/Plug/│  │(Future │ │ lift │ │(Future │            │ (Go/TS/Py/  │
 │ Wall 2)│  │DDC/Const│  │Native) │ │(JIT) │ │Embed/  │            │ Swift/Java) │
 └────────┘  └─────────┘  └────────┘ └──────┘ │ Edge)  │            └─────────────┘
                                              └────────┘
```

### Summary of the 5 Canonical IR Tiers (+ `GFVM1` Side-Branch)

| Tier | IR Name | Phase | Primary Consumers | Complexity Permanently Eliminated | Key Formal Invariant |
| :---: | :--- | :---: | :--- | :--- | :--- |
| **1** | `Surface CST/AST` | `P0.0–P0.5` | `gift fmt`, `gift-lsp`, `gift-hir` | Raw UTF-8 bytes, whitespace/comments (`TriviaMap`), ASI virtual `;`, 20-tier Pratt precedence, `<T>` vs `<`, glued `>>`/`>=` | Lossless round-trip (`print(parse(s)) == s`) |
| **2** | `L0-HIR` | `P1` | `gift-check`, Salsa early-cutoff | 1-level `_`, `|>`, `|>`+`?`, `??`, `T?`, `is`, `if let`, `.Variant` shorthand, string interp, duration/byte literals, `compensate`, `states {}` sugar | Zero surface sugar; span-erased structural hashing |
| **3** | `L1-CIR` | `P2–P3.75` | `gift-memir`, `gift-vm`, `GFI1 v2` | Lexical names/imports, type inference metavars, ACI `! E1 \| E2` ordering, row-effect polymorphism, `coherent handle` dispatch, `DimVector`/`LenExpr`, `match` syntax (`DecisionTree`), `P3.75 const`, `RelPlan` | Explicitly typed System-F + closed effect evidence + proved exhaustiveness |
| **4** | `L1-MemIR` | `P4.1–P4.5` | `GFIR1`, `gift-codegen-*`, `gift-memir/verify` | Implicit MVS-2A ownership, all 5 `rustc` NLL traps, loop-carried `CowArc` aliasing, disjoint indexing, `PersistedCps` yields, `StaleView` decay, 4-way Recovery/Saga, Zone B/C & FFI seams | Aliasing-XOR-Mutability; zero borrows across CPS; Polonius-free NLL-safe |
| **5A** | `M0-ANF` | `P5–P6` | Wall 1 SMT, `GFC1 v2`, Wall 2 `{syn, sha2}`, `GFIR1` | Heap allocation, panics, recursion, loops (replaced by `BoundedFold`), mutable aliasing, side effects | Pure, total, acyclic 5-shape DAG; zero-`alloc`, zero-`unsafe`; bounded stack |
| **5B** | `GFVM1` | `P7-VM` | `gift-vm` (Dev, Plugin, DDC Oracle, `P3.75 const`) | High-level structured control flow & nested expressions -> flat 16B register bytecode + static `WCF_upper` fuel | Zero-drift `gift-core-axioms::kernels` sharing; `#![forbid(unsafe_code)]` |

---

## 2. Exact Algebraic Data Models, Invariants & Complexity Elimination

> **Notation Convention (Law 2 — Pure Design Only):** All algebraic data types (ADTs) below are specified in target-neutral mathematical / pseudotype notation (`data`, `record`, `|`), independent of Rust's concrete memory representation.

---

### 2.1 Tier 1: `Surface CST/AST` (`P0.0`–`P0.5`)

#### Algebraic Data Model
```text
record Token {
  kind:            TokenKind,       -- 30 frozen global keywords, UpperIdent, LowerIdent, literals, punct
  span:            ByteSpan,        -- [start_byte, end_byte) in UTF-8 source
  leading_newline: Bool,            -- Drives ASI virtual `;` (ADR-053)
  glued_to_prev:   Bool             -- Drives atomic `>` fusion to `>>`/`>=` only in infix expr (LEX-05)
}

record TriviaMap {
  leading:  Map<TokenIdx, List<Trivia>>,   -- Comments (`//`, `///`, `////`), blank lines
  trailing: Map<TokenIdx, List<Trivia>>,
  eof:      List<Trivia>
}

data TopItem =
  | UseItem(UseDecl)
  | TypeItem(TypeDecl)              -- RecordMember: NO `var` fields (ADR-056)
  | EffectItem(EffectDecl)
  | FnItem(FnDecl)                  -- Return-first ladder: `-> T ! E with Eff` (ADR-054)
  | HandleItem(HandleDecl)          -- Includes `coherent handle`
  | SpecItem(SpecDecl)              -- Universal `spec Name(params)` (ADR-061)
  | DesignItem(DesignDecl)          -- Bare fields + `var` + `states {}` + `on` transitions (ADR-056)

record AstFile {
  items:  List<TopItem>,
  trivia: TriviaMap
}
```

#### Complexity Eliminated
- **Lexical & Whitespace Noise:** Comments and blank lines live strictly in `TriviaMap` (100% lossless for `gift fmt`, zero noise in parser).
- **ASI & Precedence:** Virtual semicolons (`EXPR_LINE_START_CONTINUATIONS` and `CLAUSE_LINE_START_CONTINUATIONS`, `ADR-053`) and the 20-tier Pratt table (Doc 37) are completely resolved.
- **Zero-Turbofish Disambiguation:** `f<T>(x)` vs `a < b` is resolved in $O(N)$ via `FOLLOW_TYPE_ARGS` (Law 8).
- **Zero-`@` Surface Enforcement:** Any `@` token is rejected in `P0.0` (`E-LEX-NO-AT`, Law 4).

#### Invariants (`AST-I1..I3`)
- **`AST-I1` (Lossless Round-Trip):** `format_cst(parse_cst(src))` preserves 100% of comments and AST semantics (`fmt(fmt(s)) == fmt(s)`).
- **`AST-I2` (Exact 7-Construct Closure):** No top-level construct outside `{use, type, effect, fn, handle, spec, design}` exists.
- **`AST-I3` (Explicit Named-Arg Colon):** All named call arguments use `name: expr` (`ADR-055`), never `name = expr`.

---

### 2.2 Tier 2: `L0-HIR` (Desugared High-Level IR, `P1`)

`L0-HIR` is the **syntax-independent semantic tree**. Every syntactic convenience added for human/AI ergonomics is eliminated here in a single, purely local, type-unaware pass so that `L1-CIR` (`gift-check`) has a tiny, uniform surface area.

#### Algebraic Data Model
```text
type HirId = (ModuleId, u32)        -- Stable per-module dense ID; spans stored in sidecar `HirSpanMap`

record HirModule {
  id:       ModuleId,
  imports:  List<HirUse>,
  items:    List<HirItem>,
  span_map: Sidecar<Map<HirId, ByteSpan>>   -- Excluded from Salsa semantic hash
}

data HirExpr =
  | Lit(HirLit)                             -- Int, Decimal, Bool, Str, Unit (NO Duration/ByteSize sugar)
  | Path(List<Ident>, List<HirTypeArg>)     -- Unresolved path (resolved in L1-CIR)
  | ContextualCtor(UpperIdent, List<HirArg>)-- Desugared `.Variant(args)` (resolved in L1-CIR)
  | Block(List<HirStmt>, Option<HirExpr>)   -- Explicit statement list + tail expression (NO virtual `;`)
  | Call(HirExpr, List<HirArg>)             -- Positional + labeled `HirArg` (NO `|>`, NO `|>`+`?`)
  | Field(HirExpr, LowerIdent | u32)        -- Field or tuple index (`.0.1` already split)
  | Unary(UnaryOp, HirExpr)
  | Binary(BinaryOp, HirExpr, HirExpr)      -- Logical/comparison/arithmetic/range
  | Lambda(List<HirParam>, HirExpr)         -- Explicit lambda (1-level `_` eliminated)
  | Match(HirExpr, List<HirArm>)            -- Canonical branching (absorbs `if`, `if let`, `is`, `??`)
  | Loop(Option<Label>, HirExpr)            -- Canonical loop (absorbs `while`, `while let`, `for`)
  | Break(Option<Label>, Option<HirExpr>)
  | Continue(Option<Label>)
  | Return(Option<HirExpr>)
  | Try(HirExpr)                            -- Explicit `?` propagation
  | Catch(HirExpr, List<HirArm>)            -- Explicit error catch
  | Fail(HirExpr)                           -- Explicit typed error raise
  | Assign(HirExpr, HirExpr)                -- Only legal on `var` locals / `design` fields
  | WithScope(HirWithKind, HirExpr)         -- `with Handle`, `with Db.tx(...)`, `compensate`
  | RelPipe(HirExpr, List<HirRelOp>)        -- Typed query pipeline stages (`filter`, `map`, `join`, ...)
  | DecideHole(String, Option<HirType>)     -- First-class typed hole `decide "..."`
```

#### Exact 12-Item Complexity Elimination Table (`P0.5 -> P1`)

| # | Surface Construct (AST) | Eliminated Into (`L0-HIR`) | Constitutional Lock |
| :---: | :--- | :--- | :--- |
| 1 | 1-level `_` placeholder (`_.a - _.b`) | `Lambda([_p0], Binary(Sub, Field(_p0, a), Field(_p0, b)))` (single-param repeated-use; nested `foo(bar(_))` & multi-param `_ + _` rejected with `E-SYN-PLACEHOLDER-NESTED` / `E-SYN-PLACEHOLDER-MULTI`) | `ADR-059` |
| 2 | Pipeline `a \|> f(b)` & `a \|> f(b)?` | `Call(f, [a, b])` and `Try(Call(f, [a, b]))` (or `RelPipe` for query combinators) | `PREC-02` |
| 3 | Virtual semicolons (`Semi`) | Explicit `HirExpr::Block(stmts, tail)` | `ADR-053` |
| 4 | Leading-dot `.Variant(x)` | `HirExpr::ContextualCtor(Variant, [x])` (uniform ctor node; resolved bidirectionally in `L1-CIR`) | Law 7, Doc 38 |
| 5 | Nullable sugar `T?` & `a ?? b` | `Option<T>` & `Match(a, [Some(v) => v, None => b])` | Law 8 |
| 6 | `expr is Pat`, `if let`, `while let` | `Match(expr, [Pat => true, _ => false])` / `Match` inside `Loop` | Doc 33 |
| 7 | String interpolation `"hi {x}"` | `Call(std.fmt.template, [Lit("hi "), x])` | `LEX-03` |
| 8 | `5s`, `64KiB` unit literals | `Call(std.time.Duration.from_ns, [5_000_000_000])`, `Call(std.mem.ByteSize.from_bytes, [65536])` | `LEX-02` |
| 9 | `compensate { cleanup }` | `WithScope(Compensate(cleanup), body)` | Law 19 |
| 10 | `states { A, B }` & `from A \| B -> C` | Structured `HirDesignStates` + `HirTransitionDecl` | Law 16 |
| 11 | `derive(Eq, Hash, Codec)` | Macro-free synthetic `HirItem` signatures (zero proc-macros, deterministic structural induction) | Law 22 |
| 12 | `spec Name(p) { ... }` (elided `by smt`) | Explicit `HirSpec { prover: DefaultSmt, ... }` | `ADR-061` |

#### Invariants (`HIR-I1..I4`)
- **`HIR-I1` (Zero Surface Sugar):** No `_` placeholder, `|>`, `??`, `T?`, `is`, `if let`, or virtual `;` exists in `L0-HIR`.
- **`HIR-I2` (Span-Erased Identity):** Formatting/comment/whitespace edits produce a **byte-identical** `HirModule` (modulo `span_map`), guaranteeing Salsa 2022 early-cutoff.
- **`HIR-I3` (Purely Local):** `P1` requires zero cross-module information and zero type information; it runs in $O(|AST|)$ per file in parallel.
- **`HIR-I4` (Complete Span Back-Mapping):** Every `HirId` maps to a valid `ByteSpan` in `span_map` for exact `gift.diag.v1` diagnostics.

---

### 2.3 Tier 3: `L1-CIR` (Canonical Typed Core IR, `P2`–`P3.75`)

`L1-CIR` is Gift's **explicitly typed, System-F + row-polymorphic effect + dependent-dimension core calculus** ($\lambda_{\text{Gift}}$ v2). After `L1-CIR`, every type, effect, error union, dictionary, dimension, length, pattern decision tree, and compile-time constant is **100% concrete and verified**.

#### Algebraic Data Model
```text
type DefId      = (PkgId, u32)      -- Globally unique definition ID
type LocalId    = u32               -- Function-local unique SSA/mutable binding ID
type TypeHash   = [u8; 32]          -- Canonical BLAKE3("GIFT:TYPE:V1\0" || structural_type)
type WireHash   = [u8; 32]          -- Local wire_name BLAKE3("GIFT:FIELD:V2\0" || ...) (Law 21)

data ZoneTag = ZoneA | ZoneB | ZoneC     -- Strict subtyping: ZoneA <: ZoneB <: ZoneC

data SecLabel = {
  conf: Confidentiality,            -- Public <: Secret
  integ: Integrity                  -- Verified <: Untrusted (contravariant in flow lattice)
}

-- Canonical Abelian Group for Dimensions (M35 Doc 31)
-- e.g. Velocity = [(Length, +1), (Time, -1)]; sorted by BaseDimId, zero exponents omitted
type DimVector = SortedMap<BaseDimId, i16>

-- Affine Linear Length Expression (M35 Doc 31 / Doc 40)
-- c0 + sum(ci * len_var_i)
record LenExpr {
  const_term: i64,
  coeffs:     SortedMap<LenVarId, i64>
}

-- Canonical ACI Error Union (ADR-057)
-- Flattened, deduplicated, strictly sorted by TypeHash:
--   !(E1 | E2) == !(E2 | E1),  !(E | E) == !E,  !((E1 | E2) | E3) == !(E1 | E2 | E3)
record ErrorUnion {
  members: SortedUniqueList<(TypeHash, CirType)>
}

-- Leijen Scoped Effect Row (closed after monomorphization / evidence elaboration)
record EffectRow {
  effects: List<(EffectDefId, List<CirType>)>,  -- Ordered for scoped duplicate labels
  tail:    Option<RowVarId>                     -- None in all closed / monomorphized bodies
}

data CirType =
  | Unit | Bool | I64 | U64 | I128 | U128
  | Decimal(scale: u8)                          -- 0 <= scale <= 18, exact I256 single-rounding
  | Money(currency: CurrencyDefId)              -- Exact currency-indexed Decimal
  | Quantity(base: CirType, dim: DimVector)     -- Zero-runtime-cost dimensional wrapper
  | BoundedStr(max_bytes: u32) | BoundedVec(elem: CirType, cap: LenExpr)
  | BoundedMap(k: CirType, v: CirType, cap: u32) | BoundedSet(k: CirType, cap: u32)
  | Vec(elem: CirType, len: Option<LenExpr>)
  | Tuple(List<CirType>)
  | Adt(DefId, List<CirType>, Option<StateId>)  -- Struct/Enum/Design<State> (or Design<*> existential)
  | StaleView(DefId, StateId)                   -- Automatic decay across PersistedCps yields (ADR-060)
  | SecWrap(SecLabel, CirType)                  -- Secret<T> / Untrusted<T> / Verified<T>
  | FnPtr(params: List<CirType>, ret: CirType, err: ErrorUnion, eff: EffectRow, zone: ZoneTag)
  | Dict(EffectDefId, List<CirType>)            -- Explicit coherent handle dictionary type
  | TyVar(TyVarId)                              -- Present only in polymorphic templates; 0 in monomorphized

data CirExpr =
  | Const(CirConst, CirType)                    -- Includes P3.75 const-evaluated values & StaticDfa
  | Local(LocalId, CirType)
  | Call(CirCallee, List<CirType>, List<DictRef>, List<EvRef>, List<CirExpr>, CirType)
  | MakeStruct(DefId, List<CirExpr>, CirType)
  | MakeEnum(DefId, VariantIdx, List<CirExpr>, CirType)
  | Field(CirExpr, FieldIdx, CirType)
  | Switch(DecisionTree, CirType)               -- P3.5 Maranget compiled tree (exhaustiveness proven)
  | Closure(FnDefId, List<CaptureSpec>, CirType)
  | Perform(EffectDefId, OpIdx, EvRef, List<CirExpr>, CirType)
  | Handle(DictRef, CirExpr, List<HandlerArm>, CirType)
  | Raise(ErrorUnion, VariantIdx, CirExpr)      -- Canonical ACI error injection
  | Catch(CirExpr, DecisionTree, CirType)       -- Exhaustive error dispatch
  | RelQuery(RelPlan, CirType)                  -- Normalized Postgres(RLS)/DuckDB/Tantivy/ZoneA plan
  | Loop(LabelId, CirExpr, CirType)
  | Break(LabelId, CirExpr) | Continue(LabelId) | Return(CirExpr)
  | Reenter(CirExpr, StateId, CirType)          -- Design.reenter<S>(stale) linear consumption (ADR-060)
```

#### Complexity Eliminated (`P1 -> P3.75`)
1. **Names & `.Variant` Resolution:** All lexical identifiers, module imports, named arguments (`name: val`), and contextual `.Variant` constructors become dense `DefId` / `LocalId` / `FieldIdx` / `VariantIdx`.
2. **Bidirectional Type Inference:** Zero metavariables or unresolved `<T>` arguments survive `P2`.
3. **ACI Error Unions (`! E1 | E2`):** Normalized into a unique sorted `ErrorUnion` (`ADR-057`) so `E1 | E2` and `E2 | E1` have identical ABI hashes in `GFI1 v2` and `GFIR1`.
4. **Effect Rows & `coherent handle` Dictionaries:** Leijen row polymorphism is elaborated into explicit evidence indices (`EvRef`); `coherent handle` instances are statically resolved under the Ordered Covered-Type Orphan Rule into explicit `DictRef` arguments (zero dynamic vtable search).
5. **Dependent Dimensions & Linear Lengths:** `DimVector` (abelian group) and `LenExpr` (affine integers) are normalized and discharged by Flow-SMT (`P3`, `ADR-058`), carrying zero runtime tag overhead.
6. **Pattern Matching (`P3.5`):** Maranget's algorithm compiles all nested/or/guard patterns into a minimal `DecisionTree` with proven exhaustiveness and usefulness.
7. **Air-Gapped Comptime (`P3.75`):** Pure `const` expressions are evaluated deterministically inside `gift-vm` Role 4 (`#![forbid(unsafe_code)]`, zero network/FS/clock, zero `build.rs` or proc-macros) into concrete `CirConst` literals.
8. **Relational Querying (`RelPlan`):** `|>` pipelines over Postgres/DuckDB/Tantivy/Zone A are lowered to normalized, tenant-scoped `RelPlan` nodes with mandatory RLS / pre-RRF tenant predicates (Law 17).

#### Invariants (`CIR-I1..I7`)
- **`CIR-I1` (Explicitly Typed):** Every `CirExpr` carries its exact resolved `CirType`; zero inference metavariables remain.
- **`CIR-I2` (ACI Canonicality):** Every `ErrorUnion.members` list is strictly sorted by `TypeHash` and duplicate-free.
- **`CIR-I3` (Coherence):** For any `(EffectDefId, CoveredType)`, at most one `coherent handle` dictionary exists across the entire crate graph.
- **`CIR-I4` (Zone Monotonicity):** A `ZoneA` function never directly references a `ZoneB`/`ZoneC` callee except via an explicit Seam (`Untrusted<T>` / `TaintGate`).
- **`CIR-I5` (Flow-SMT Discharged):** All refinement predicates, non-zero divisors, bounds checks, and `LenExpr` constraints carry either a `Proven` VC ID or an explicit checked-runtime trap guard (Zone B/C only).
- **`CIR-I6` (Mode 3 Security Lattice):** `Secret<T>` cannot flow into `Display`/`Codec`/`Persist` without audited `declassify`; `Untrusted<T>` cannot reach a trusted sink without a `TaintGate` witness.
- **`CIR-I7` (Zero `decide` Holes in Release):** `CirExpr::DecideHole` is rejected in `--release` / `--strict` builds (`E-VER-UNRESOLVED-DECIDE`).

---

### 2.4 Tier 4: `L1-MemIR` (Ownership, Borrow, CPS & Seam CFG IR, `P4.1`–`P4.5`)

`L1-MemIR` is the **heart of Gift's target independence**. It replaces Gift's ergonomic, lifetime-free Mutable Value Semantics (MVS-2A) and direct-style durable workflows with an **explicit, CFG-based, target-independent ownership, borrow, and state-machine IR**.

Crucially, `L1-MemIR` does **not** use Rust syntax, Rust lifetimes (`'a`), or LLVM pointers (`ptr`). Instead, it uses a **mathematical `Place` tree + `OwnershipMode` + `EndBorrow` + `CpsFrameLayout` model** that lowers cleanly and deterministically to Rust-0, LLVM IR, Cranelift, C23, Wasm32, and `GFVM1`.

#### Algebraic Data Model
```text
type BlockId = u32
type SsaId   = u32                  -- Strictly non-shadowing unique SSA locals (_s0, _s1, ...)

data OwnershipMode = CopyVal | Borrow | MutBorrow | Own     -- Total order: CopyVal < Borrow < MutBorrow < Own

data PlaceProj = Field(FieldIdx) | Index(SsaId) | DerefBox | Downcast(VariantIdx) | ArenaSlot(SsaId)
record Place {
  root:  SsaId,
  projs: List<PlaceProj>
}

record MemFn {
  def_id:        DefId,
  zone:          ZoneTag,
  no_alloc:      Bool,              -- Proven transitively over monomorphized call graph
  in_place:      Bool,              -- Forbids CowArc fallback
  params:        List<(SsaId, CirType, OwnershipMode)>,
  ret_ty:        CirType,
  err_ty:        ErrorUnion,
  locals:        List<(SsaId, CirType, Mutability)>,
  cps_layout:    Option<CpsFrameLayout>,    -- Present iff function yields across PersistedCps
  blocks:        List<BasicBlock>
}

record CpsFrameLayout {
  schema_hash:    [u8; 32],         -- Span-free SCC-stratified BLAKE3 hash (Axiom A2)
  tenant_mac:     Bool,             -- Mandatory CpsTenantHeader MAC for multi-tenant workflows (Law 18)
  states:         List<CpsState>,   -- Each state stores minimal `frame_locals(p) = live_in*[b_res] \ {r}`
  child_frames:   List<ChildFrame>  -- Inline if acyclic; Box<CalleeFrame> strictly on Tarjan SCC cycles
}

data MemStmt =
  | Assign(SsaId, MemRvalue)
  | LastUseMove(dst: SsaId, src: Place)     -- Pass 4.3: zero-copy move on last use
  | BorrowPlace(dst: SsaId, src: Place, mut_flag: Bool)
  | Reborrow(dst: SsaId, src: SsaId, mut_flag: Bool)    -- Rule 5C: explicit re-borrow on non-last-use
  | EndBorrow(SsaId)                        -- Rule 5B: explicit borrow termination (before move/drop)
  | CowMakeMut(dst: SsaId, src: Place, loop_hoisted: Bool)
  | PerceusReuse(dst: SsaId, token: SsaId, ctor: VariantIdx, fields: List<SsaId>)
  | SplitAtMut(left: SsaId, right: SsaId, arr: Place, idx: SsaId, proof: DisjointProof)
  | DecayToStaleView(dst: SsaId, src: SsaId, design: DefId, state: StateId)  -- TS-CPS-1..3
  | ReenterVerify(dst: SsaId, stale: SsaId, lease: SsaId)                    -- DurableLease.reverify()
  | PinSyncLease(dst: SsaId, src: Place)    -- Affine RAII; !CPS enforced (no Yield while live)
  | TransferAsyncDma(dst: SsaId, src: Place)-- Owned buffer handoff to L4; zero UAF on timeout/cancel
  | HeapAlloc(dst: SsaId, ty: CirType)      -- Hidden op forbidden transitively under `no_alloc`
  | OutboxTransition(tx: SsaId, from: OutboxState, to: OutboxState) -- CommittedOk -> Compensated
  | Drop(SsaId)                             -- Deterministic LIFO destruction

data MemTerminator =
  | Goto(BlockId)
  | SwitchTag(scrut_ref: SsaId, targets: List<(VariantIdx, BlockId)>, default: Option<BlockId>)
  | SwitchInt(scrut: SsaId, targets: List<(i128, BlockId)>, default: BlockId)
  | Call { callee, args, dst, normal: BlockId, on_err: Option<BlockId>, on_cancel: Option<BlockId> }
  | CpsYield { state_idx: u32, effect_op: OpIdx, payload: SsaId, resume_bb: BlockId, cancel_bb: BlockId }
  | SeamCall { seam: SeamKind, args: List<SsaId>, dst: SsaId, next: BlockId }
  | Return(SsaId)
  | RaiseErr(SsaId)
  | CancelUnwind(SagaStepIdx)               -- 4-way recovery: Ok ⊑ Fail ⊑ Cancel ⊑ Halt
  | Halt(HaltReason)
```

#### Complexity Eliminated (`P3.75 -> P4.5`)
1. **Implicit MVS-2A Ownership (`Pass 4.1`–`4.4`):** Computes minimal ownership mode (`CopyVal < Borrow < MutBorrow < Own`), inserts `LastUseMove`, hoists `CowMakeMut` outside loops (emitting `W-MEM-COW-QUADRATIC` / hard error on in-loop re-aliasing), and applies dominator-scoped `PerceusReuse`.
2. **All 5 `rustc` NLL Borrow-Checker Traps Eliminated by Construction:**
   - *Trap 1 (Two-Phase / Simultaneous Borrows):* Value-First ANF Hoisting evaluates all non-`MutBorrow` args before taking `&mut`/`CowMakeMut`.
   - *Trap 2 (Partial Moves in `DecisionTree`):* All `SwitchTag`/`Guard` nodes read strictly via shared `Borrow`; ownership extraction happens atomically in `Leaf` after `EndBorrow`.
   - *Trap 3 (Returning Values from Local `&mut`/`CowMakeMut`):* `EndBorrow`-before-move lexical scoping + Polonius-free `Entry` lowering (`E_CONDITIONAL_BORROW_RETURN` rejected at `L1`).
   - *Trap 4 (`CirClosureEnv` `&mut` Captures in Loops):* Materialize-at-use `&mut E` for `FnMut`, banning `FnOnce` in loops (`E_FN_ONCE_IN_LOOP`).
   - *Trap 5 (Shadowing & Dropck Extension):* Unique non-shadowing `SsaId`, interval disjointness, explicit `EndBorrow` + `Drop`, and explicit `Reborrow` on every non-last-use call.
3. **`PersistedCps` State-Machine Lowering:** Direct-style durable Zone B functions become flat `__bb` state machines with mathematically minimal live frames (`frame_locals(p) = live_in*[b_res] \ {r}`), Tarjan SCC cycle-only heap boxing, and automatic `DecayToStaleView` across every `CpsYield`.
4. **Colorless `no_alloc` Verification:** Checks the transitive closure of the monomorphized call graph for zero `HeapAlloc` statements — without coloring generic/stdlib signatures.
5. **Zone B/C & Split FFI Seams:** Enforces `SyncPinLease` (`!CPS` — zero yields while pinned) vs `AsyncDmaLease<T>` (owned transfer to L4) and `TaintGate` Mode 3 boundaries.

#### Invariants (`MEM-I1..I8`) — Checked by `gift-memir/verify` Before Emission
- **`MEM-I1` (Aliasing XOR Mutability):** At every program point $\ell$, no `Place` has both an active `MutBorrow` and any other active `Borrow`/`MutBorrow` on an ancestor, self, or descendant `Place`.
- **`MEM-I2` (Zero Escaping Borrows):** No `Borrow`/`MutBorrow` outlives its root `Place` or crosses a `CpsYield` terminator.
- **`MEM-I3` (Linear Lease Conservation):** Every `PinSyncLease`, `AsyncDmaLease`, `OneShotCont`, and `StaleView` is consumed/dropped **exactly once** on every path (`Ok`, `Fail`, `Cancel`).
- **`MEM-I4` (Zero `HeapAlloc` Under `no_alloc` / `ZoneA`):** Transitive call graph contains zero `HeapAlloc` and zero `CowMakeMut` fallbacks.
- **`MEM-I5` (Deterministic LIFO Drop & Saga Unwind):** Drops and `compensate` edges execute in strict reverse-acquisition order across `Return`, `RaiseErr`, and `CancelUnwind`.
- **`MEM-I6` (Polonius-Free NLL Acceptance):** Every `L1-MemIR` CFG accepted by `verify` is guaranteed to pass standard stable `rustc` NLL with zero borrow errors (`E0382`/`E0499`/`E0502`/`E0505`/`E0507`/`E0509`/`E0515`/`E0597`).
- **`MEM-I7` (StaleView Axiom A2):** Every `Design<S>` handle live across a `CpsYield` is decayed to `StaleView<D<S>>` and cannot invoke state transitions until `ReenterVerify` succeeds.
- **`MEM-I8` (Target-ABI Neutrality):** Zero target pointer widths, struct padding offsets, calling conventions, or Rust/LLVM-specific intrinsics appear in `L1-MemIR`.

---

### 2.5 Tier 5A: `M0-ANF` (Pure, Total, Zero-Alloc Verified Kernel IR, `P5`)

`M0-ANF` is the **irreducible formal verification kernel** for Zone A (`core_m0`). It strips `L1-MemIR`'s CFG, mutable borrows, heap operations, CPS frames, and arbitrary loops down to a **strict 5-shape pure acyclic A-Normal Form DAG** that maps **1-to-1** to both Wall 1 SMT solvers (`GFC1 v2`) and Wall 2 `gift-verifier` (`{syn, sha2}`).

#### Algebraic Data Model (Strict 5-Shape Pure DAG)
```text
data M0Atom =
  | Const(M0ScalarConst)            -- Bool, I64, U64, I128, U128, Decimal<S>, StaticStr, StaticDfa, Unit
  | Var(SsaId)

data M0PrimOp =
  | CheckedAdd | CheckedSub | CheckedMul | DivEuclid | RemEuclid
  | DecMulQuantize(RoundMode) | DecDivQuantize(RoundMode)   -- Exact I256 single-rounding
  | Cmp(CmpOp) | Logic(LogicOp) | Bit(BitOp)
  | MakeStruct(DefId) | GetField(FieldIdx) | MakeEnum(DefId, VariantIdx) | UnwrapEnum(VariantIdx)
  | BoundedMapGet | BoundedMapInsert | BoundedMapRemove | BoundedVecPush | BoundedSliceLen
  | BoundedFold(cap_bound: u32, step_fn: M0FnId)            -- Canonical Ord/index bounded fold
  | StaticDfaMatch

-- STRICT 5-SHAPE M0-ANF EXPRESSION GRAMMAR
data M0Expr =
  | Atom(M0Atom)                                            -- Shape 1: Atomic value / return
  | Let(SsaId, M0PrimOp, List<M0Atom>, M0Expr)              -- Shape 2: Pure checked primitive binding
  | If(M0Atom, M0Expr, M0Expr)                              -- Shape 3: Pure conditional branch
  | SwitchTag(M0Atom, List<(VariantIdx, M0Expr)>)           -- Shape 4: Exhaustive ADT tag dispatch
  | Call(M0FnId, List<M0Atom>, SsaId, M0Expr)               -- Shape 5: Strictly rank-decreasing call

record M0Fn {
  id:           M0FnId,
  rank:         u32,                -- Strict DAG rank: callee.rank < caller.rank (total termination)
  params:       List<(SsaId, M0Type)>,
  ret_ty:       M0Type,
  body:         M0Expr,
  wcf_upper:    u64,                -- Static O(|V|+|E|) worst-case fuel upper bound
  stack_bytes:  u32,                -- Static worst-case stack frame bound (no recursion)
  seam_freeze:  [u8; 32]            -- Canonical BLAKE3 digest of Zone A boundary contract
}
```

#### Complexity Eliminated (`P4 -> P5`)
- **Control-Flow Graphs & Back-Edges:** Eliminated; all iteration is strictly `BoundedFold` with static `cap_bound`.
- **Mutable Aliasing & Heap Allocation:** Eliminated; Zone A `core_m0` uses the double-buffered `&State` / `&mut StepScratch` ABI over `BoundedMap`/`BoundedSet`/`BoundedVec`.
- **Uncertain Overflow / Rounding:** Every integer op is checked; every `Decimal<S>` op uses exact `I256` single-rounding (`Trunc`/`Floor`/`Ceil`/`HalfEven`) matching Wall 2 `0x08 EuclidScale` bit-for-bit.

#### Invariants (`M0-I1..I6`)
- **`M0-I1` (Strict 5-Shape Purity):** Zero side effects, zero I/O, zero `HeapAlloc`, zero `unsafe`.
- **`M0-I2` (Total Termination):** Call graph is a strict DAG (`callee.rank < caller.rank`); lexicographic induction on `(rank(F), |B|)` guarantees total termination.
- **`M0-I3` (Bit-Exact Cross-Engine Parity):** `M0-ANF` semantics are identical across Rust-0 AOT, `GFVM1` (`gift-vm`), Wall 1 SMT-LIB2, and Wall 2 `GFC1 v2` `AntiTautologyWitness`.
- **`M0-I4` (Bounded Stack & Fuel):** `stack_bytes` and `wcf_upper` are statically computable in $O(|V|+|E|)$ topological DP.
- **`M0-I5` (1-to-1 Wall 2 Isomorphism):** When emitted to Rust-0 `core_m0`, each of the 5 `M0Expr` shapes maps bijectively to a tiny `syn` AST subset verified by Wall 2.
- **`M0-I6` (Zero-Overhead Proof Attachment):** Every `spec` / `conserves` / `invariant` over `M0Fn` compiles to a pure `Term` DAG checked by Wall 2's 3-primitive kernel (`0x02 RUP`, `EqChain + 2-rule ADT`, `0x06 I256 Farkas + 3 ground axioms`).

---

### 2.6 Tier 5B: `GFVM1` (Target-Independent Register Bytecode Side-Branch, `gift-vm`)

`GFVM1` is the **compiled register-based bytecode side-branch** lowered directly from `L1-MemIR` + `M0-ANF` (via `GFIR1`). It provides **4 unified roles** with `#![forbid(unsafe_code)]` and zero `rustc` dependency:
1. **Role 1 (`<50ms` Dev & `dst`):** Instant `gift run --dev`, `gift test`, and deterministic simulation testing.
2. **Role 2 (`std.plugin`):** Multi-tenant hot-reloadable sandbox (`GFPLG1` container, `arc-swap` at step boundaries, `YieldHostCall` capability trampoline).
3. **Role 3 (Path C DDC Differential Oracle):** Zero-`rustc` reference oracle comparing `GFCBOR1` outputs and `BLAKE3("GIFT:VM:TRACE:V1\0")` host-call traces bit-for-bit against Rust-0, LLVM, Cranelift, C23, and Wasm32 backends.
4. **Role 4 (`P3.75` Air-Gapped Comptime):** Deterministic compile-time `const` evaluation with zero RCE risk (Law 22).

#### Exact Architecture Lock (Aligned with `gift-vm` ISA Lock)
- **Instruction Format:** Fixed 16-byte `#[repr(C)]` register instruction: `Instr { op: Opcode(u8), flags: u8, aux: u16, dst: u32, a: u32, b: u32 }`.
- **Register Model:** Flat `u32` register windows (`reg_base: u32` into `Vec<ValueSlot>`) — zero 256/65535 register cap (Law 9).
- **Zero-Drift Kernel Sharing:** Both AOT backends and `GFVM1` `IntrinsicCall` invoke identical const-generic-free kernels (`gift-core-axioms::kernels`: `scaled`, `str`, `vec`, SoA `map`, `StaticDfaView::is_match`).
- **Fuel & Memory:** Block-entry `ChargeFuel` + pre-execution proportional intrinsic fuel (`budget >= WCF_upper(entry)` guarantees zero mid-step `OutOfFuel`) + `SafeBumpSlab` O(1) `.clear()` reset (~3ns).

---

## 3. Canonical Binary IR Serialization (`GFIR1`) & Multi-Backend Decoupling

To guarantee that **future language generators and native backends** (Direct LLVM IR, Cranelift, C23, Wasm32, Go/TypeScript/Python/Swift/Java SDKs) can be built cleanly by third parties or future Gift teams **without ever linking or duplicating Gift's frontend**, `L1-MemIR` and `M0-ANF` freeze into the canonical binary wire format **`GFIR1`** (`.gfir`).

### 3.1 `GFIR1` Byte-Level Container Specification

Consistent with Gift's wire-format family (`GFC1 v2`, `GFI1 v2`, `GFPLG1`, `GFCBOR1`, `GFTSPAN1`), `GFIR1` uses little-endian fixed headers, 64-bit section offsets, `u32` dense table indices (Class 1 Hard Laws; zero arbitrary magic limits per Law 9, with Class 2 operational limits in `gift.toml [limits.ir]`), and domain-separated `BLAKE3` integrity digests.

```text
+-----------------------------------------------------------------------+
| 1. FIXED HEADER (64 bytes, Little-Endian)                             |
+-----------------------------------------------------------------------+
| [0..8]   magic:              b"GFIR1\0\0\0"  (8B)                     |
| [8..10]  format_version:     u16 = 1         (2B)                     |
| [10..12] profile_flags:      u16 bitmask     (2B)                     |
|            bit 0: FULL_MEMIR      (includes Zone A/B/C L1-MemIR)      |
|            bit 1: M0_ANF_ONLY     (Zone A verified kernel only)       |
|            bit 2: WITH_DEBUG_SPANS(includes optional SPANS section)   |
|            bit 3: WITH_GFC1_PROOF (includes PROOFS section)           |
| [12..16] section_count:      u32             (4B)                     |
| [16..20] target_abi_neutral: u32 = 1         (4B; MUST be 1)          |
| [20..24] gift_edition:       u32             (4B; e.g. 2026)          |
| [24..56] semantic_hash:      [u8; 32]        (32B; BLAKE3 over        |
|            "GIFT:GFIR1:SEM:V1\0" || META..PROOFS, EXCLUDING SPANS)    |
| [56..64] reserved:           [u8; 8] = 0     (8B)                     |
+-----------------------------------------------------------------------+
| 2. SORTED SECTION DIRECTORY (section_count * 56 bytes, sorted by tag) |
+-----------------------------------------------------------------------+
| Each SectionEntry (56 bytes):                                         |
|   [0..8]   tag:         [u8; 8]   (ASCII right-padded with \0)        |
|   [8..16]  offset:      u64       (8-byte aligned file offset)        |
|   [16..24] length:      u64       (byte length of payload)            |
|   [24..56] blake3_hash: [u8; 32]  (BLAKE3("GIFT:GFIR1:SEC:V1\0"||tag  |
|                                    || payload))                       |
+-----------------------------------------------------------------------+
| 3. SECTION PAYLOADS (8-byte aligned, canonical LEB128/fixed encoding) |
+-----------------------------------------------------------------------+
| 4. TRAILING FILE INTEGRITY DIGEST (32 bytes)                          |
|    BLAKE3("GIFT:GFIR1:FILE:V1\0" || header || directory || payloads)  |
+-----------------------------------------------------------------------+
```

### 3.2 Canonical `GFIR1` Sections (11 Orthogonal Sections)

| Section Tag | Required? | Exact Contents | Primary Consumers |
| :--- | :---: | :--- | :--- |
| `META\0\0\0\0` | Always | `PkgId`, edition, zone manifest, `schema.lock` hash, `limits` policy digest, entrypoints | All backends & SDKs |
| `STRINGS\0` | Always | Deduplicated UTF-8 string interner table (`u32` IDs) | All backends & SDKs |
| `TYPES\0\0\0` | Always | `CirType` DAG, `TypeHash`, `DimVector`, ACI-sorted `ErrorUnion`, `EffectRow`, `wire_name` `GIFT:FIELD:V2` hashes, `#N` field tags & `#N: _` tombstones | All backends & SDKs |
| `CONSTS\0\0` | Always | `GFCBOR1` (RFC 8949 CDE) constant pool, `P3.75` evaluated constants, `StaticDfa` transition tables | All backends & SDKs |
| `DICTS\0\0\0` | `FULL_MEMIR` | Coherent handle dictionary vtables & static witness bindings | Rust-0, LLVM, CLIF, C23, Wasm32, `GFVM1` |
| `SEAMS\0\0\0` | Always | Zone A/B/C seam descriptors, FFI `SyncPinLease`/`AsyncDmaLease`, `TaintGate` witnesses, `CpsTenantHeader` MAC schemas | All backends & SDKs |
| `MEMIR\0\0\0` | `FULL_MEMIR` | Complete `L1-MemIR` CFGs (`MemFn`, `BasicBlock`, `Place`, `OwnershipMode`, `EndBorrow`, `CowMakeMut`, `SplitAtMut`, `CpsFrameLayout`, 4-way recovery/Saga edges) | Rust-0, LLVM, CLIF, C23, Wasm32, `GFVM1` |
| `M0ANF\0\0\0` | Always (if Zone A) | Strict 5-shape pure-DAG `M0-ANF` kernels, `rank`, `wcf_upper`, `stack_bytes`, `seam_freeze` digest | Rust-0, LLVM, C23, `GFVM1`, Wall 1/2 |
| `RELPLAN\0` | Optional | Normalized `RelPlan` typed query ASTs (Postgres RLS / DuckDB / Tantivy / Zone A `BoundedFold`) | Rust-0, LLVM, `GFVM1`, DB drivers |
| `PROOFS\0\0` | `WITH_GFC1_PROOF` | Embedded `GFC1 v2` certificate references + `EvidenceTier` (`Proven` / `Dst` / `Trust`) | Verifier, audit logs, CI |
| `SPANS\0\0\0` | `WITH_DEBUG_SPANS` | Optional `GFTSPAN1` source-span & DWARF/source-map sidecar (**excluded from `semantic_hash`**) | Debuginfo, stack traces, LSP |

### 3.3 Multi-Backend Consumption Matrix (Zero Frontend Coupling)

Every backend below is a **standalone consumer of `.gfir` (`GFIR1`)** that requires **zero** access to `.gift` source files, `gift-syntax`, `gift-hir`, `gift-check`, `gift-memir`, or `gift-verify`:

| Backend | Horizon | `GFIR1` Sections Read | How `L1-MemIR` / `M0-ANF` Maps to Target | Key Target Benefit |
| :--- | :---: | :--- | :--- | :--- |
| **1. `gift-codegen-rust` (Rust-0)** | **Day-1 Primary AOT** | `META`, `STRINGS`, `TYPES`, `CONSTS`, `DICTS`, `SEAMS`, `MEMIR`, `M0ANF`, `RELPLAN`, `SPANS` | `Own`/`MutBorrow`/`Borrow` -> Rust ownership + `&mut`/`&`; `EndBorrow` -> `drop()`; `CpsFrameLayout` -> flat `enum __CpsState` trampoline; `M0ANF` -> `#![forbid(unsafe_code)]` `core_m0` | Zero-`unsafe` `core_m0`, direct Wall 2 `syn` verification, instant Rust/LLVM optimization & ecosystem |
| **2. `gift-vm-compile` (`GFVM1`)** | **Day-1 Dev / Plugin / DDC / Const** | `META`, `STRINGS`, `TYPES`, `CONSTS`, `DICTS`, `SEAMS`, `MEMIR`, `M0ANF` | `SsaId` -> flat `u32` register slots; `BasicBlock` -> 16B `Instr` + `ChargeFuel`; `M0ANF` -> verified acyclic `WCF_upper` kernel | `<50ms` edit-run-test, hot-reloadable `GFPLG1` plugins, Path C zero-`rustc` DDC oracle |
| **3. `gift-codegen-llvm` (Direct LLVM IR)** | **Future Native AOT** | `META`, `STRINGS`, `TYPES`, `CONSTS`, `DICTS`, `SEAMS`, `MEMIR`, `M0ANF`, `SPANS` | `Own`/`MutBorrow` -> LLVM `noalias` + `dereferenceable` + `noundef`; `CheckedAdd` -> `llvm.sadd.with.overflow`; `CowMakeMut` -> atomic refcount runtime intrinsic; `CpsFrameLayout` -> explicit state struct (no unstable LLVM coroutines!); `M0ANF` -> `readonly`/`willreturn` pure LLVM functions | **100% `rustc`-free** native compilation; custom Gift-specific LLVM alias/devirtualization passes |
| **4. `gift-codegen-cranelift` (CLIF)** | **Future Fast Native JIT/AOT** | `META`, `STRINGS`, `TYPES`, `CONSTS`, `DICTS`, `SEAMS`, `MEMIR`, `M0ANF` | `BasicBlock` + `SsaId` -> direct CLIF SSA blocks with explicit trap-on-overflow branches & `StackSlot` frames | Sub-second native x86_64/AArch64 dev builds without LLVM compile-time latency |
| **5. `gift-codegen-c23` (Strict C23)** | **Future Embedded / Safety-Cert** | `META`, `STRINGS`, `TYPES`, `CONSTS`, `SEAMS`, `M0ANF`, `no_alloc` `MEMIR` | `M0ANF` -> pure MISRA-friendly C23 (`_BitInt(128)` / `i256` struct, explicit `Drop`, static `&State`/`&mut StepScratch`, zero `malloc`) | Bare-metal MCUs, avionics/automotive certification toolchains (CompCert / certified C compilers) |
| **6. `gift-codegen-wasm` (Wasm32 + WIT)** | **Future Edge / Browser / Sandbox** | `META`, `STRINGS`, `TYPES`, `CONSTS`, `DICTS`, `SEAMS`, `MEMIR`, `M0ANF` | `MEMIR` -> Wasm32 linear-memory bump arena + structured control flow; `TYPES` + `SEAMS` -> Wasm Component Model WIT + `GFCBOR1` boundary | Portable edge workers, browser execution, polyglot Wasm components |
| **7. `gift-bindgen` (Go / TS / Python / Swift / Java SDKs)** | **Day-1 / Ongoing Polyglot Interop** | **`META`, `STRINGS`, `TYPES`, `CONSTS`, `SEAMS` ONLY** | `TYPES` (`wire_name` `GIFT:FIELD:V2`, `#N` tags, ACI `ErrorUnion`, `states {}`) -> idiomatic typed DTOs, `GFCBOR1` codecs, typestate client wrappers, and FFI/RPC stubs | **Zero `.gift` parsing**; 100% wire-evolution-safe polyglot clients generated directly from `.gfir` |

### 3.4 Mechanical Cross-Backend Equivalence (The `GFIR1` Backend Conformance Contract)

Any new backend $B$ (e.g., Direct LLVM IR, Cranelift, C23, Wasm32) is certified against Gift v1.0 semantics via **Path C Differential Deterministic Checking (DDC)**:
1. Compile the canonical conformance suite (plus property-fuzzed Zone A/B programs) to `.gfir` (`GFIR1`).
2. Execute the `.gfir` module on `gift-vm` (`GFVM1`) and on target backend $B$.
3. Assert **bit-for-bit equality** of:
   - Final `GFCBOR1` serialized state and return/error values (`Ok` / `Fail` / `Cancel` / `Halt`),
   - Exact `Decimal<S>` `I256` rounding outputs and checked-overflow trap locations,
   - `BLAKE3("GIFT:VM:TRACE:V1\0")` host-call & effect interaction traces.
4. Any divergence is a **soundness bug in backend $B$**, never an ambiguity in Gift's semantics.

---

## 4. Pass-by-Pass Soundness & Zero-TCB-Bloat Proof

### 4.1 Semantic Preservation Across All 5 Tiers

Let $\mathcal{O}(\cdot)$ denote the observable execution trace of a Gift program (sequence of effect/seam interactions + terminal outcome in `{Ok(v), Fail(e), Cancel, Halt}` encoded in `GFCBOR1`). We establish end-to-end semantic preservation by composing five pass-level theorems:

#### Theorem 1 (`P0.5 -> P1`: `AST -> L0-HIR` Syntactic Desugaring Soundness)
**Statement:** For every well-formed AST expression $e$ and runtime store $\sigma$,
$$\langle e, \sigma \rangle \Downarrow_{\text{AST}} \mathcal{O} \iff \langle \mathcal{D}_1(e), \sigma \rangle \Downarrow_{\text{HIR}} \mathcal{O}.$$
**Proof Sketch:** By structural induction on $e$. Every transformation in §2.2 (1-level `_`, `|>`, `|>`+`?`, `??`, `T?`, `is`, `if let`, string interpolation, unit literals, `compensate`, `states {}`) is a **hygienic, macro-local syntactic expansion** using fresh compiler-generated binders (`_p0`, `_t0`, ...) disjoint from user `LowerIdent` bindings. In particular, `ADR-059` guarantees single-parameter repeated-use `_` evaluates the argument exactly once by binding `_p0` at lambda entry, preventing duplicate side-effect evaluation. $\square$

#### Theorem 2 (`P1 -> P3.75`: `L0-HIR -> L1-CIR` Elaboration, Coherence & Comptime Soundness)
**Statement:** If $\Gamma \vdash_{\text{HIR}} e : \tau \;!\; \varepsilon \;\text{with}\; \rho \leadsto e_{\text{CIR}}$, then:
1. *(Subject Reduction & Progress)* $e_{\text{CIR}}$ is well-typed in $\lambda_{\text{Gift}}$ v2 with closed effect evidence and cannot get stuck.
2. *(ACI Quotient Preservation)* Replacing any error union $E_1 \mid E_2$ by its `TypeHash`-sorted canonical form `ErrorUnion` preserves `catch` dispatch semantics up to a unique permutation bijection $\pi$ on `VariantIdx`.
3. *(Coherent Dictionary Uniqueness)* By the Ordered Covered-Type Orphan Rule (`CIR-I3`), every `(EffectDefId, CoveredType)` resolves to a unique canonical `DictRef`, ensuring elaboration is **coherent** (independent of type-inference derivation order).
4. *(Maranget & `P3.75 const` Soundness)* `DecisionTree` evaluates every scrutinee path at most once in deterministic left-to-right order, preserving source arm priority; `P3.75 const` executes strictly pure, fuel-bounded `GFVM1` code (Church-Rosser determinism).
5. *(Dimensional Erasure)* `DimVector` and `LenExpr` are phantom type-level indices proven statically via Flow-SMT (`ADR-058`); erasing them after `L1-CIR` preserves all runtime values. $\square$

#### Theorem 3 (`P3.75 -> P4.5`: `L1-CIR -> L1-MemIR` MVS-2A Ownership, Borrow & `PersistedCps` Bisimulation)
**Statement:** For every well-typed `L1-CIR` program $P$ accepted by `gift-memir/verify` producing $P_{\text{MemIR}}$:
1. *(MVS-2A Value Equivalence)* Under `MEM-I1` (Aliasing XOR Mutability), every `LastUseMove`, `CowMakeMut` (copy-on-write when `refcount > 1`, in-place when `refcount == 1`), and dominator-scoped `PerceusReuse` produces a store bisimilar to pure call-by-value semantics with zero aliasing UB.
2. *(`PersistedCps` Crash-Transparent Weak Bisimulation)* Let $\approx$ be weak bisimulation over observable effect/outbox events. The flat `__bb` trampoline with live frame `frame_locals(p) = live_in*[b_res] \ {r}` satisfies $P_{\text{direct}} \approx P_{\text{MemIR}}$ across arbitrary crash/restart sequences at `CpsYield` points, provided Axiom A2 (`DecayToStaleView` + `ReenterVerify` + `CpsTenantHeader` MAC) holds.
3. *(Polonius-Free NLL Guarantee)* Transforms $\mathcal{T}_a$–$\mathcal{T}_e$ (Value-First ANF Hoisting, Two-Phase `DecisionTree`, Scoped `make_mut` + `Entry`, `FnMut` `&mut E` materialize-at-use, non-shadowing `SsaId` + explicit `EndBorrow`/`Reborrow`) guarantee that lowering $P_{\text{MemIR}}$ to Rust-0 passes stable `rustc` NLL with zero borrow-checker errors. $\square$

#### Theorem 4 (`P4 -> P5`: `L1-MemIR -> M0-ANF` Zone A Kernel Soundness)
**Statement:** Every `ZoneA` (`core_m0`) function in `L1-MemIR` lowers to a valid 5-shape `M0-ANF` DAG $M$ such that:
1. *(Total Termination)* By lexicographic induction on `(rank(F), |B|)` (since `M0Fn` call graphs are acyclic and all iteration is `BoundedFold` with finite `cap_bound`), every evaluation of $M$ terminates in $\le \mathrm{WCF}_{\text{upper}}(M)$ fuel steps and $\le \mathrm{stack\_bytes}(M)$ stack bytes.
2. *(Exact Arithmetic & Proof Parity)* Checked integer ops and `Decimal<S>` `I256` single-rounding ops in `M0-ANF` are mathematically identical to the Wall 1 SMT encoding and Wall 2 `GFC1 v2` `AntiTautologyWitness` evaluator. $\square$

#### Theorem 5 (`GFIR1` Serialization Bijection & Backend Preservation)
**Statement:** For any verified `(L1-MemIR, M0-ANF)` module $M$:
1. *(Lossless Canonical Round-Trip)* $\mathrm{decode}_{\text{GFIR1}}(\mathrm{encode}_{\text{GFIR1}}(M)) \equiv_{\text{sem}} M$ (exact structural equality modulo optional `SPANS`), with `BLAKE3` tamper detection on header, per-section payloads, and file trailer.
2. *(Cross-Backend Soundness)* Any backend $B$ implementing the `L1-MemIR`/`M0-ANF` operational rules preserves $\mathcal{O}(M)$ bit-for-bit, independently auditable against `gift-vm` (`GFVM1`) via Path C DDC. $\square$

---

### 4.2 Zero-TCB-Bloat Proof (Wall 2 `{syn, sha2}` Invariance Theorem)

A critical requirement of Gift's **Supreme Audit Constitution (Law 12)** is that **expanding frontend richness, adding IR tiers (`L0-HIR`, `L1-CIR`, `L1-MemIR`), serializing `GFIR1`, or adding future backends (LLVM, Cranelift, C23, Wasm32, polyglot SDKs) MUST add exactly `+0 LOC` and `+0 crates` to Wall 2 (`gift-verifier`)**.

#### Theorem 6 (Wall 2 `{syn, sha2}` TCB Invariance)
**Statement:** The Trusted Computing Base of Wall 2 (`gift-verifier`) depends **solely** on `{syn, sha2}` and is **100% invariant** to:
- All surface syntax sugar and `L0-HIR` desugarings,
- All type inference, ACI error sorting, row-effect elaboration, `coherent handle` dictionaries, and `P3.75 const` evaluation in `L1-CIR`,
- All MVS-2A ownership, `CowArc`, `PersistedCps`, and seam lowerings in `L1-MemIR`,
- All `GFIR1` binary encoding/decoding and `gift-vm` (`GFVM1`) bytecode execution,
- All untrusted Tier 1 / Tier 2 / Tier 3 / 6-engine formal verification solvers (`gift-verify`, Z3, cvc5, Spacer, etc.),
- All future codegen backends (`gift-codegen-llvm`, `gift-codegen-cranelift`, `gift-codegen-c23`, `gift-codegen-wasm`, `gift-bindgen`).

#### Architectural Proof of TCB Isolation

| Architectural Component | Wall Classification | External Crate Deps | Role in Verification | Impact on Wall 2 TCB |
| :--- | :---: | :--- | :--- | :---: |
| `gift-syntax` (`CST/AST`) | **Untrusted (Wall 1)** | Lexer/Parser | Produces AST | **`+0 LOC` / `+0 crates`** |
| `gift-hir` (`L0-HIR`) | **Untrusted (Wall 1)** | None (internal) | Eliminates surface sugar | **`+0 LOC` / `+0 crates`** |
| `gift-check` (`L1-CIR`) | **Untrusted (Wall 1)** | Internal + `gift-vm` (Role 4) | Types, effects, dims, `DecisionTree` | **`+0 LOC` / `+0 crates`** |
| `gift-memir` (`L1-MemIR` + `M0-ANF`) | **Untrusted (Wall 1)** | Internal | Ownership, CPS, Zone A extraction | **`+0 LOC` / `+0 crates`** |
| `gift-verify` (6-Engine Orchestrator) | **Untrusted (Wall 1)** | Z3, cvc5, Tier-1 solver | Searches for proofs, emits `GFC1 v2` | **`+0 LOC` / `+0 crates`** |
| `gift-ir-codec` (`GFIR1`) | **Untrusted (Wall 1)** | `blake3` | Serializes `.gfir` for multi-backends | **`+0 LOC` / `+0 crates`** |
| `gift-codegen-rust` / `llvm` / `clif` / `c23` / `wasm` | **Untrusted (Wall 1)** | Target-specific | Emits target code / SDKs | **`+0 LOC` / `+0 crates`** |
| `gift-vm` (`GFVM1`) | **Untrusted (Wall 1 / DDC)** | `gift-core-axioms` | Dev/Plugin/Comptime/Path C DDC oracle | **`+0 LOC` / `+0 crates`** |
| **`gift-verifier` (Wall 2 Kernel)** | **TRUSTED (Wall 2)** | **ONLY `{syn, sha2}`** | Independently parses emitted Rust-0 `core_m0` via `syn`, enforces 5-shape `M0-ANF` purity, checks `GFC1 v2` 3-primitive kernel (`0x02 RUP`, `EqChain`+2-rule ADT, `0x06 I256 Farkas`+3 ground axioms + `AntiTautologyWitness`), verifies `sha2` digests | **CLOSED & INVARIANT** |

**Why Multi-Backend Builds Never Bloat Wall 2:**
1. **Zone A `core_m0` Proof Checking:** Wall 2 never reads `L0-HIR`, `L1-CIR`, `L1-MemIR`, or `GFIR1`. It reads **only** the emitted `#![forbid(unsafe_code)]` Rust-0 `core_m0` kernel (via `syn`) and its `GFC1 v2` proof certificate (via `sha2` + its 3-primitive checker). Any bug in `gift-syntax`, `gift-hir`, `gift-check`, `gift-memir`, `gift-verify`, or `GFIR1` that produces an invalid `core_m0` or invalid proof is **rejected fail-closed by Wall 2**.
2. **Certifying Non-Rust Backends (LLVM / C23 / Wasm32):** When a production build compiles `core_m0` directly to LLVM IR, C23, or Wasm32 from `GFIR1`, Wall 2 **still** certifies the `M0-ANF` mathematical specification via the canonical Rust-0 `core_m0` witness (`{syn, sha2}` unchanged), while **Path C DDC (`gift-vm`)** independently cross-checks the target binary's bit-exact execution against the verified `M0-ANF` semantics — achieving **Diverse Double-Compiling (DDC) defense against *Trusting Trust* (Law 11)** with **`+0` TCB bloat**.

---

## 5. Architecture Decision Records (M37 Proposed Locks: `ADR-063`..`ADR-066`)

### ADR-063: 5-Tier Target-Independent IR Stack Over Direct Rust Transpilation or Direct LLVM-Only Frontend
- **Decision:** Lock the 5-tier IR stack (`CST/AST` -> `L0-HIR` -> `L1-CIR` -> `L1-MemIR` -> `M0-ANF` + `GFVM1`) with all Gift semantics fully closed before backend emission.
- **Rejected Alternatives:**
  1. *AST -> Rust-0 directly:* Leaks Rust NLL quirks into Gift semantics and prevents future non-Rust backends without reverse-engineering Rust source.
  2. *AST -> LLVM IR directly on Day 1:* Destroys Wall 2 `{syn, sha2}` auditability of `core_m0`, delays Day-1 production readiness by 12–18 months of ABI/DWARF/runtime engineering, and loses zero-cost Rust ecosystem interop.
- **Consequence:** Day-1 ships zero-`unsafe` Rust-0 AOT + `<50ms` `gift-vm`, while Direct LLVM IR, Cranelift, C23, Wasm32, and polyglot SDKs plug into the exact same `GFIR1` IR with zero frontend changes.

### ADR-064: Canonical Binary IR Container (`GFIR1`) as the Permanent Frontend/Backend Firewall
- **Decision:** Define `GFIR1` (`.gfir`) with 64B LE header, sorted 56B section directory, 11 orthogonal sections (`META`, `STRINGS`, `TYPES`, `CONSTS`, `DICTS`, `SEAMS`, `MEMIR`, `M0ANF`, `RELPLAN`, `PROOFS`, `SPANS`), span-excluded `semantic_hash`, and trailing `BLAKE3` digest.
- **Rejected Alternatives:**
  1. *In-memory Rust trait interface only:* Couples third-party backends to Gift compiler crate internals and Rust ABI instability.
  2. *JSON/Text IR only:* Slow to parse, non-canonical float/whitespace formatting, and poor fit for large monorepos (Law 23).
- **Consequence:** Third-party backends (written in Rust, C++, Go, Zig, or Python) consume `.gfir` cleanly with byte-exact reproducibility and zero frontend coupling.

### ADR-065: `L1-MemIR` Target-Neutral Ownership & Explicit `CpsFrameLayout`
- **Decision:** Represent MVS-2A ownership (`CopyVal < Borrow < MutBorrow < Own`), `EndBorrow`, `CowMakeMut`, `SplitAtMut`, `StaleView`, and `PersistedCps` frames using target-neutral `Place` trees and flat `__bb` state machines rather than Rust lifetimes or LLVM coroutines.
- **Rejected Alternatives:**
  1. *Defer borrow/ownership lowering to `rustc`:* Causes leaked `E0382`/`E0499`/`E0502` errors on synthesized symbols and makes non-Rust backends impossible.
  2. *Use LLVM `llvm.coro.*` intrinsics for `PersistedCps`:* Breaks deterministic serializable `schema_hash` cross-epoch migration (Axiom A2) and locks CPS to LLVM.
- **Consequence:** Every backend receives an already-verified, memory-safe, serializable state-machine CFG.

### ADR-066: Wall 2 `{syn, sha2}` Invariance Across All Multi-Backend Targets
- **Decision:** Keep Wall 2 (`gift-verifier`) permanently restricted to `{syn, sha2}` with zero dependency on `GFIR1`, `L0-HIR`, `L1-CIR`, `L1-MemIR`, `gift-vm`, or any future codegen backend.
- **Consequence:** Adding Direct LLVM IR, Cranelift, C23, Wasm32, or polyglot SDKs adds **`+0 LOC`** and **`+0 crates`** to the verification TCB.

---

## 6. 25-Point Supreme Audit Constitution Compliance Checklist

| Law | Constitutional Requirement | Document 46 Verification |
| :---: | :--- | :--- |
| **1** | Zero-Fear-of-Backend-Complexity | All surface ergonomics (`_`, `|>`, `.Variant`, ACI `! E1 \| E2`, MVS-2A, `PersistedCps`) absorbed cleanly into `L0-HIR`/`L1-CIR`/`L1-MemIR` with zero surface compromise. |
| **2** | Pure Design Only | Zero `.rs` files or Rust implementation code written; pure algebraic pseudotypes & formal proofs. |
| **4–8** | Zero `@`, 7 Constructs, 30 Keywords, Lexer Naming, Zero-Turbofish | Preserved 100% (`AST-I2`, `AST-I3`, `P0.0`–`P0.5`). |
| **9** | Zero Arbitrary / Magic-Number Limits | `GFIR1` uses 64-bit offsets and `u32` dense indices (Class 1 Hard Laws); Class 2 policies live in `gift.toml [limits.ir]`. |
| **11** | Honest 5 Fundamental Impossibilities | Path C DDC (`gift-vm` vs Rust-0/LLVM/C23/Wasm32) mitigates *Trusting Trust*; Wall 1/2 split honors Halting/Rice. |
| **12** | Dual-Wall & `{syn, sha2}` Wall 2 Hygiene | Theorem 6 proves **`+0 LOC` / `+0 crates`** to Wall 2 `{syn, sha2}` across all 5 IR tiers and all future backends. |
| **14–16** | 3-Zone Isolation, MVS-2A, Typestate & CPS Soundness | Enforced structurally by `ZoneTag`, `L1-MemIR` (`MEM-I1..I8`), `StaleView` decay (`ADR-060`), and `M0-ANF`. |
| **17–21** | `RelPlan`, Multi-Tenant MAC, 4-Way Recovery, `Decimal<S>`, Rolling Evolution | First-class sections/nodes in `L1-CIR`, `L1-MemIR`, `M0-ANF`, and `GFIR1` (`RELPLAN`, `SEAMS`, `TYPES` `GIFT:FIELD:V2`). |
| **22–25** | Air-Gapped Comptime, Human-AI Co-Authoring, Zero-Drift SSOT | `P3.75 const` in `gift-vm` Role 4; `DecideHole` tracked through `L1-CIR`; 100% synced with M36 (`ADR-053..062`). |
