# 65. v1.0 Irreversible Lock A2: Recursive ADTs, Arenas & Graph Ergonomics Without `Box<T>` Noise

> **Milestone:** 39 — v1.0 Irreversible Problem Locks (Pure Design Only, Zero Rust Implementation)  
> **Problem ID:** **A2** — Recursive ADTs, Trees & Graphs Without `Box<T>` Noise  
> **Constitutional Budget:** **`+0` global keywords** (frozen at 30) · **`+0` `@` attributes** (`E-LEX-NO-AT`) · **`+0` top-level constructs** (frozen at 7) · **`+0 LOC` / `+0 crates` Wall 2 TCB** (`{syn, sha2}` untouched)  
> **Constitutional Lineage:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`), `ADR-021` (3-Zone Isolation), `ADR-022` (MVS-2A Ownership & `CowArc`), `ADR-027` (`Rust-0` Zero-`unsafe`), `ADR-065` (`L1-MemIR`), `ADR-070` (`LARGE_VAL_THRESHOLD = 128B`), `ADR-078` (Perceus-Lite & `T_a..T_e` NLL Acceptance Proof), `Doc 50` (Memory Layout, Niche Optimization & Stack Bounds), `Doc 60` (`gift-memir` `P4.1`–`P4.5` & `Rust-0` `P7`).  
> **Cryptographic & Wire Separation Laws (`HC-03`, `HC-09`, `NC-04`):** SHA-256 exclusively inside Wall 2 TCB (`GFC1 v2`, `GFI1 v2`); BLAKE3 exclusively outside Wall 2 (`GFCBOR1`, `GFTSPAN2`, `GSP2`, `GFTREC01`, `MemIRContractHash`).

---

## 0. Executive Summary & The Day-1 Usability Trap

Writing a recursive algebraic data type—an expression AST, a JSON value, a syntax tree, an organization hierarchy, or a binary decision diagram—is among the first things any backend, compiler, or domain engineer writes on Day 1.

In Rust, this hits an immediate ergonomic cliff:
1. **Infinite-Size Rejection (`rustc E0072`):** `enum Expr { Lit(i64), Add(Expr, Expr) }` fails to compile with `recursive type 'Expr' has infinite size`.
2. **`Box<T>` Viral Ceremony:** Adding `Add(Box<Expr>, Box<Expr>)` infects every constructor (`Expr::Add(Box::new(l), Box::new(r))`), every helper signature, and—worst of all—**breaks nested pattern matching** (`match e { Expr::Add(box Expr::Lit(0), r) => ... }` requires unstable `#![feature(box_patterns)]` or awkward `.as_ref()` / deref chains).
3. **Zone A (`core_m0`) Contradiction:** In Gift's safety-critical Zone A (`#![no_std]`, zero `alloc`, zero `unsafe`, total, stack-bounded), heap `Box<T>` is **mathematically illegal** (`E-MEM-ZONE-A-HEAP`). A single-zone heap-boxing strategy (like Haskell/OCaml/Java) destroys Zone A determinism and Wall 2 totality; a single-zone manual-`Box` strategy (like Rust) destroys Zone B/C Day-1 ergonomics.
4. **Graph & Stack-Drop Traps:** Even with `Box<T>`, Rust suffers from (a) default recursive `Drop::drop` stack overflows on deep trees/lists ($10^5$ nodes) and (b) `Rc<RefCell<T>>` runtime-panic soup for DAGs and cyclic graphs.

### The Pareto-Optimal Dual-Zone Lock (Summary Matrix)

| Dimension | Zone B / Zone C (Application & Systems) | Zone A (`core_m0` — Zero-`alloc`, Total, Wall 2) |
| :--- | :--- | :--- |
| **Surface Recursive ADT Syntax** | **Direct, zero-`Box`:** `export type Expr = \| Lit(Int) \| Add(Expr, Expr)` | **Statically rejected** (`E-MEM-ZONE-A-RECURSIVE-TYPE`) with `MachineApplicable` patch to `BoundedArena<ExprNode, N>` + `ArenaIdx<ExprNode>` |
| **Uninhabited Cycles** (`type Loop = { next: Loop }`) | **Statically rejected** at `P1.5`/`P4.0` (`E-TYP-UNINHABITED-CYCLE`) | **Statically rejected** at `P1.5`/`P4.0` (`E-TYP-UNINHABITED-CYCLE`) |
| **Pattern Matching** | **100% transparent** nested patterns (`match e { .Add(.Lit(0), r) => ... }`) via `T_a.3` Two-Phase `DecisionTree` | **100% transparent** via `arena.get(id)` + `match` over flat `ExprNode` |
| **Memory Representation (`Rust-0`)** | Compiler-inferred `CowArc<T>` (value-semantic $O(1)$ subtree sharing) or `Box<T>` (linear/unique) on minimal deterministic feedback edges; NPO `Option<CowArc<T>>` / `Option<Box<T>>` (`8 B`) | Inline fixed-capacity `[Option<T>; N]` in `BoundedArena<T, N>` + 4-byte niche-optimized `ArenaIdx<T>` (`Option<ArenaIdx<T>>` = `4 B`) |
| **In-Place Mutation & Reuse** | `P4.4` Perceus-Lite (`*__reuse_box = ...` / `CowArc::make_mut` when `strong_count == 1`) — zero `unsafe`, $O(1)$ | Sparse `clone_from`, `get_mut`, and `get_two_mut` (`split_at_mut`, zero `unsafe`) |
| **Drop & Recursion Safety** | Compiler-synthesized **iterative `Drop`** (`__gift_iterative_drop`) eliminates call-stack overflow on deep structures | Zero `Drop` recursion; monotonic `BoundedArena` enforces $\text{idx}(u) > \text{idx}(v)$ (DAG-by-construction $\implies$ Wall 2 `decreases idx` totality) |
| **Wire Serialization (`GFCBOR1`)** | **100% indirection-transparent** RFC 8949 §4.2 CDE; iterative encoder/decoder enforcing `[limits.codec].max_nesting_depth` | Canonical dense node array + bounds-validated `u32` indices; zero dangling handles on wire decode |
| **Cyclic Graphs & DAGs** | `std.arena.Arena<T>` (monotonic DAG) & `std.arena.GraphArena<T>` (generational `GenIdx<T>`) | `BoundedArena<T, N>` (monotonic DAG) & `BoundedGraphArena<T, N>` (generational `GenIdx<T>`) |

---

## 1. Surface Syntax & Ergonomics Showcase (`+0` Keywords, `+0` `@`)

All examples below conform strictly to Gift v1.0's 30 frozen global keywords, 7 top-level constructs, zero `@`, zero turbofish, and Lexer-Enforced Naming Constitution (`UpperIdent` for types/constructors, `LowerIdent` for functions/fields/values).

### 1.1 Zone B/C: Direct Recursive ADTs (Zero `Box<T>`, Transparent Nested Matching)

```gift
-- 1. Expression AST (direct self-recursion)
export type Expr =
  | Lit(Int)
  | Var(Text)
  | Neg(Expr)
  | Add(Expr, Expr)
  | Let(Text, Expr, Expr)

-- 2. JSON Value (recursive through List and Map — zero extra indirection needed!)
export type Json =
  | Null
  | Bool(Bool)
  | Num(Decimal<6>)
  | Str(Text)
  | Arr(List<Json>)
  | Obj(Map<Text, Json>)

-- 3. Mutual Recursion (Org-Chart & Statement/Expression AST)
export type OrgNode = {
  name: Text,
  role: Text,
  reports: List<OrgNode>,
  deputy: OrgNode?,           -- lowers to Option<CowArc<OrgNode>> (8 bytes via NPO!)
}

export type Stmt =
  | Assign(Text, Expr)
  | If(Expr, List<Stmt>, List<Stmt>)
  | Block(List<Stmt>)

-- 4. 100% Transparent Nested Pattern Matching (NO box, NO *, NO .as_ref())
export fn simplify(e: Expr) -> Expr {
  match e {
    .Add(.Lit(0), r)         => simplify(r),
    .Add(l, .Lit(0))         => simplify(l),
    .Add(.Lit(a), .Lit(b))   => .Lit(a + b),
    .Neg(.Neg(inner))        => simplify(inner),
    .Neg(.Lit(n))            => .Lit(-n),
    .Add(l, r)               => .Add(simplify(l), simplify(r)),
    .Neg(inner)              => .Neg(simplify(inner)),
    .Let(name, val, body)    => .Let(name, simplify(val), simplify(body)),
    other                    => other,
  }
}
```

### 1.2 Zone A (`core_m0`): Zero-Alloc `BoundedArena<T, N>` & Proven-Acyclic DAGs

```gift
use std.arena.{BoundedArena, ArenaIdx, ArenaErr}

-- Flat node type: ArenaIdx<ExprNode> is 4 bytes, Copy, zero heap, breaks inline cycle!
export type ExprNode =
  | Lit(Int)
  | Neg(ArenaIdx<ExprNode>)
  | Add(ArenaIdx<ExprNode>, ArenaIdx<ExprNode>)

-- Evaluates any DAG/tree in BoundedArena<ExprNode, 64> with ZERO recursion and ZERO alloc!
-- Because BoundedArena is append-only (monotonic), every child index < parent index.
-- A single forward pass 0..arena.len evaluates the entire DAG in O(N) time and O(N) stack!
export fn eval_arena(arena: BoundedArena<ExprNode, 64>, root: ArenaIdx<ExprNode>) -> Int ! ArenaErr {
  var vals: BoundedVec<Int, 64> = BoundedVec.new()
  for i in 0..arena.len() {
    let node = arena.get_raw(i)?
    let v = match node {
      .Lit(n)      => n,
      .Neg(a)      => -vals.get(a.raw())?,
      .Add(l, r)   => vals.get(l.raw())? + vals.get(r.raw())?,
    }
    vals.try_push(v)?
  }
  vals.get(root.raw())
}
```

### 1.3 Side-by-Side Comparison: Rust vs. Gift v1.0

| Task | Rust (Stable 1.90) | Gift v1.0 (Zone B/C) | Gift v1.0 (Zone A `core_m0`) |
| :--- | :--- | :--- | :--- |
| Define `Expr` | `enum Expr { Lit(i64), Add(Box<Expr>, Box<Expr>) }` | `type Expr = \| Lit(Int) \| Add(Expr, Expr)` | `type ExprNode = \| Lit(Int) \| Add(ArenaIdx<ExprNode>, ArenaIdx<ExprNode>)` |
| Construct `0 + x` | `Expr::Add(Box::new(Expr::Lit(0)), Box::new(x))` | `.Add(.Lit(0), x)` | `arena.alloc(.Add(zero_id, x_id))` |
| Match `Add(Lit(0), r)` | `match e { Expr::Add(l, r) => match *l { Expr::Lit(0) => *r, ... } }` | `match e { .Add(.Lit(0), r) => r, ... }` | `match arena.get(id)? { .Add(l, r) => ... }` |
| Deep tree drop ($10^5$ depth) | **Stack overflow (`SIGSEGV`)** unless manual `impl Drop` | **Safe:** compiler-generated `__gift_iterative_drop` | **Safe:** flat `[Option<T>; N]` drop, $O(1)$ stack |
| Functional subtree sharing | $O(N)$ deep `Box::clone` unless rewriting to `Arc<Expr>` | **$O(1)$ `CowArc` clone** + `P4.4` Perceus in-place reuse | $O(1)$ `ArenaIdx` copy (4 bytes) |

---

## 2. Formal Type-Size Graph, Inhabitation & Indirection Algorithm (`P1.5` & `P4.0`)

Recursive type layout resolution executes deterministically across two cooperating phases:
- **Phase `P1.5` (`gift-check/src/type_layout.rs`)**: Constructs the zone-agnostic inhabitation graph and rejects uninhabited infinite cycles (`E-TYP-UNINHABITED-CYCLE`) *before* monomorphization so errors are reported immediately in the IDE (`gift-lsp`).
- **Phase `P4.0` (`gift-memir/src/layout.rs`)**: Runs on monomorphized `L1-CIR` (post-`P3.5` / `P3.75`) where all generic parameters and `const N: usize` capacities are concrete, computing the zone-aware **Inline Containment Graph** $G_{\text{layout}}(Z)$, enforcing Zone A acyclicity (`E-MEM-ZONE-A-RECURSIVE-TYPE`), and selecting the deterministic feedback-edge indirection set $\mathcal{B}$ for Zone B/C.

### 2.1 Zone-Aware Inline Containment Graph $G_{\text{layout}}(Z)$

Let $V$ be the set of all nominal monomorphized type definitions (`GlobalDefId`, ordered canonically in a `BTreeMap` by span-free `CanonicalPath` + monomorphized `TypeArgs` — zero `HashMap` iteration nondeterminism).

For each nominal type $U \in V$, every variant $v \in \text{Variants}(U)$ (for records, single variant $v = 0$), and every field $f \in \text{Fields}(U, v)$ of type $\tau$: we compute the set of **inline-contained nominal types** $\text{InlineDeps}_Z(\tau)$ recursively:

$$
\text{InlineDeps}_Z(\tau) = \begin{cases}
\{ W \} & \text{if } \tau = W \in V \text{ (nominal record/sum/newtype)} \\
\bigcup_i \text{InlineDeps}_Z(\tau_i) & \text{if } \tau \in \{ (\tau_1, \dots, \tau_k),\; \tau_1?,\; \text{Result}\langle \tau_1, \tau_2 \rangle,\; [\tau_1; N] \} \\
\emptyset & \text{if } Z \in \{Z_B, Z_C\} \text{ and } \tau \in \{ \text{List}\langle \cdot \rangle, \text{Map}\langle \cdot \rangle, \text{Set}\langle \cdot \rangle, \text{CowArc}\langle \cdot \rangle, \text{Arena}\langle \cdot \rangle, \text{GraphArena}\langle \cdot \rangle \} \\
\text{InlineDeps}_{Z_A}(\tau_1) \cup \dots & \text{if } Z = Z_A \text{ and } \tau \in \{ \text{BoundedVec}\langle \tau_1, N \rangle, \text{BoundedMap}\langle K, V, N \rangle, \text{BoundedSet}\langle \tau_1, N \rangle, \text{BoundedArena}\langle \tau_1, N \rangle \} \\
\emptyset & \text{if } \tau \in \{ \text{Int}, \text{Bool}, \text{Decimal}\langle S \rangle, \text{Text}, \text{Str}\langle N \rangle, \text{ArenaIdx}\langle T \rangle, \text{GenIdx}\langle T \rangle, \text{Unit}, \dots \}
\end{cases}
$$

Each dependency $W \in \text{InlineDeps}_Z(\tau)$ emits a labeled directed edge:
$$e = (U \xrightarrow{(v, f, \text{wrap})} W) \in E_{\text{inline}}(Z)$$
where $\text{wrap} \in \{\text{Direct},\; \text{Option},\; \text{Tuple}(k),\; \text{Array}(N),\; \text{BoundedContainer}\}$.

> **Critical Zone A Subtlety:** Notice why `ArenaIdx<ExprNode>` has $\text{InlineDeps}_{Z_A}(\text{ArenaIdx}\langle T \rangle) = \emptyset$: it stores only a 4-byte `u32` index plus `PhantomData<fn() -> T>`, **never** an inline `T`. Conversely, `BoundedVec<Expr, 8>` in Zone A stores `[Option<Expr>; 8]` inline, so it **does** emit an inline edge `Expr -> Expr` and is properly caught by `P4.0` as `E-MEM-ZONE-A-RECURSIVE-TYPE` rather than leaking `rustc E0072`!

### 2.2 Static Rejection of Uninhabited Infinite Cycles (`E-TYP-UNINHABITED-CYCLE`)

A recursive type with no finite base case has no finite value in an eager call-by-value language. Even if boxed, `type Loop = { next: Loop }` cannot be constructed without `unsafe` or bottom ($\bot$).

#### Inductive Inhabitation Least Fixed Point ($\mu$-Inhab)
Define $\text{Inhab}_0 = \emptyset$. Iterate until fixed point ($\text{Inhab}_{k+1} = \text{Inhab}_k$, bounded by $|V|$ iterations, $O(|V| + |E|)$ using worklist propagation):
1. **Primitives & Heap Containers:** Every primitive (`Int`, `Bool`, `Text`, `Unit`, `ArenaIdx<T>`, `GenIdx<T>`), `Option<T>` (`None`), `List<T>` (`[]`), `Map<K, V>` (`{}`), `Set<T>` (`{}`), `BoundedVec<T, N>` (empty), `BoundedArena<T, N>` (empty) is **immediately inhabited** (`true`), regardless of whether `T` is inhabited!
   - *Subtlety:* `type Node = { children: List<Node> }` **IS inhabited** (base case: `Node { children: [] }`).
   - *Subtlety:* `type ListNode = { val: Int, next: ListNode? }` **IS inhabited** (base case: `ListNode { val: 1, next: None }`).
   - *Subtlety:* `type Loop = { next: Loop }` is **NOT inhabited** ($\text{Inhab}(\text{Loop}) = \text{false}$).
   - *Subtlety:* `type Inf = | A(Inf) | B(Inf, Int)` is **NOT inhabited** (no variant is grounded).
2. **Product / Record / Tuple:** $\text{Inhab}(\{ f_1: \tau_1, \dots, f_m: \tau_m \}) = \bigwedge_{i=1}^{m} \text{Inhab}(\tau_i)$.
3. **Sum / Enum:** $\text{Inhab}(\text{Sum}(V_1, \dots, V_r)) = \bigvee_{j=1}^{r} \text{Inhab}(V_j)$.
4. **Fixed-Size Array `[T; N]`:** Inhabited iff $N = 0 \lor \text{Inhab}(T)$.
5. **Empty Enum (`type Void = |`):** Uninhabited by design (exempt from cycle error because it is not in a cycle; only types belonging to a **non-trivial SCC** in $G_{\text{inhabit}}$ with $\text{Inhab}(U) = \text{false}$ trigger `E-TYP-UNINHABITED-CYCLE`).

**Soundness Theorem (Inhabitation Decidability):** Because every type expression is finite and monotone in $\text{Inhab}$, Tarski's Fixed-Point Theorem guarantees the least fixed point $\text{Inhab}^*$ is unique, exact, and computable in $O(|V| + |E|)$ time. Any type $U$ participating in a cycle with $\text{Inhab}^*(U) = \text{false}$ is rejected with **`E-TYP-UNINHABITED-CYCLE`**, displaying the shortest witness cycle `A.b -> B.a -> A`.

### 2.3 Deterministic Feedback-Edge Indirection Selection (`P4.0`, Zone B/C)

After `E-TYP-UNINHABITED-CYCLE` passes, `P4.0` runs **Tarjan's SCC algorithm** over $G_{\text{layout}}(Z)$ using deterministic `BTreeMap` adjacency iteration order:
- Every trivial SCC ($|C| = 1$ with no self-loop) requires **zero indirection** (stored 100% inline).
- For every **non-trivial SCC** $C$ (either $|C| > 1$ or a self-loop $U \to U$):
  - **If $Z = Z_A$ (`core_m0`):** Immediately emit **`E-MEM-ZONE-A-RECURSIVE-TYPE`** with the SCC cycle trace and a `MachineApplicable` rewrite patch to `BoundedArena<Node, N>` + `ArenaIdx<Node>` (§4).
  - **If $Z \in \{Z_B, Z_C\}$:** Compute the deterministic **Feedback Edge Set** $\mathcal{B}_C \subseteq E_{\text{inline}}(C)$ that breaks every cycle in $C$:

#### Exact Deterministic Algorithm (`select_indirected_edges`)
```text
Input:  Non-trivial SCC C ⊆ V, canonical BTreeMap-sorted adjacency lists
Output: indirected_edges: BTreeSet<(GlobalDefId, VariantIdx, FieldIdx, IndirKind)>

1. Order vertices u ∈ C by canonical GlobalDefId (lexicographical CanonicalPath + TypeArgs).
2. Run deterministic iterative DFS from the smallest unvisited u ∈ C:
   - Maintain color[v] ∈ {White, Gray, Black}.
   - For each outgoing edge e = (u -> w) with w ∈ C, sorted by (VariantIdx, FieldIdx):
     - If color[w] == Gray:
         // Back-edge closes a cycle! Mark (u, e.variant, e.field) for indirection.
         feedback_set.insert(e)
     - Else if color[w] == White:
         dfs_push(w)
3. Structural Symmetry Normalization (Ergonomic Tie-Breaker):
   - If a sum variant V has multiple sibling fields of the SAME target type W ∈ C
     (e.g. Add(Expr, Expr)) and at least one is in feedback_set, mark ALL sibling
     fields of type W in V as indirected (so Add(l, r) has uniform representation).
4. Post-Check (Invariant Proof):
   - Assert G_layout(Z) \ feedback_set is strictly a DAG (Tarjan SCC count == |V|).
   - Hash sorted indirected_edges into MemIRContractHash via BLAKE3("GIFT:MEMIR:INDIR:V1\0").
```

**Why `MemIRContractHash` Includes `indirected_edges`:** Because `indirected_edges` is derived purely from canonical `GlobalDefId` + `(VariantIdx, FieldIdx)` (zero source spans, zero `HashMap` seed randomness), it is **100% deterministic across machines, OSes, and incremental Salsa rebuilds**, guaranteeing bit-identical layout between AOT builds, `gift-vm`, and 3-way DDC.

### 2.4 Choosing `CowArc<T>` vs. `Box<T>` per Indirected Edge (`IndirKind`)

Not all recursive fields should use the same pointer wrapper. `P4.0` selects `IndirKind ∈ { CowArc, Box }` per indirected field using a static, deterministic, 3-rule Pareto policy:

| Rule | Condition on Target Type `T` & Usage | Selected `IndirKind` | Rationale |
| :--- | :--- | :--- | :--- |
| **Rule 1 (Linear/Non-Clone)** | `T` is non-`Clone` (contains `OneShotLease`, `Unique`, `Secret<U>` non-copyable capability, or linear effect handle) | **`Box<T>`** | `CowArc<T>` requires `T: Clone` for `make_mut`; `Box<T>` preserves strict single-owner linear affine semantics. |
| **Rule 2 (Proven Strictly Unique)** | `P4.2` whole-module escape/sharing analysis proves no value of `T` is ever cloned/shared across multiple live bindings | **`Box<T>`** | Zero atomic refcount overhead (`Arc` atomic inc/dec eliminated); `P4.4` Perceus-Lite lowers updates to `*__box = ...`. |
| **Rule 3 (Default Value-Semantic MVS-2A)** | `T` is `Clone` (standard ASTs, JSON, Org trees, persistent data structures) | **`CowArc<T>`** | Cloning a 10,000-node `Expr` or sharing unchanged subtrees in `simplify(e)` is **$O(1)$** (atomic refcount bump, zero deep copy!), while unique last-use mutation (`strong_count == 1`) is **$O(1)$ in-place** via `CowArc::make_mut` / `P4.4` Perceus-Lite! |

#### Null-Pointer Optimization (NPO) & Container Lifting
- **`Option<T>` on an indirected edge (`deputy: OrgNode?`)**: Lowers directly to **`Option<CowArc<OrgNode>>`** or **`Option<Box<OrgNode>>`** (never `CowArc<Option<OrgNode>>`!). Because `NonNull` inside `Arc`/`Box` has a guaranteed non-zero niche, `sizeof(Option<CowArc<T>>) == 8` bytes (0 discriminant bytes, 0 heap allocation for `None`).
- **`Result<T, E>` on an indirected edge**: Lowers to `Result<CowArc<T>, E>` (indirected only on the cyclic arm).
- **Large Variant Balancing (`LARGE_VAL_THRESHOLD = 128B`, `ADR-070`)**: If a non-recursive variant in an enum has inline payload `> 128B` while other variants are tiny (e.g., `Lit(Int)` = `8B`), `P4.0` may additionally box the oversized variant payload (`CowArc<Payload>`) to prevent enum size bloat—completely invisible at the surface and wire levels.

---

## 3. Exact Lowering to `Rust-0` (`P4` -> `P7`), Transparent Matching & Iterative `Drop`

### 3.1 Concrete Type Lowering (`Expr` & `OrgNode`)

Given the surface Gift definitions in §1.1:
```gift
export type Expr = | Lit(Int) | Var(Text) | Neg(Expr) | Add(Expr, Expr) | Let(Text, Expr, Expr)
export type OrgNode = { name: Text, role: Text, reports: List<OrgNode>, deputy: OrgNode? }
```

`P4.0` computes:
- `Expr`: self-loop SCC `{Expr}`; indirected edges = `{(Expr, Neg, 0), (Expr, Add, 0), (Expr, Add, 1), (Expr, Let, 1), (Expr, Let, 2)}`, all `IndirKind::CowArc`.
- `OrgNode`: `reports: List<OrgNode>` breaks its own edge in Zone B/C (stored as `CowArc<Vec<OrgNode>>` via `List<T>`), while `deputy: OrgNode?` is a direct `Option` self-edge $\implies$ indirected edge `(OrgNode, 0, 3)` with `Option` lifting (`Option<CowArc<OrgNode>>`).

`P7` (`gift-codegen-rust`) emits `#![forbid(unsafe_code)]` `Rust-0`:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    Lit(i64),
    Var(CowArc<String>),
    Neg(CowArc<Expr>),
    Add(CowArc<Expr>, CowArc<Expr>),
    Let(CowArc<String>, CowArc<Expr>, CowArc<Expr>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrgNode {
    pub name: CowArc<String>,
    pub role: CowArc<String>,
    pub reports: CowArc<Vec<OrgNode>>,
    pub deputy: Option<CowArc<OrgNode>>, // 8 bytes via NPO!
}
```

### 3.2 Transparent Nested Pattern Matching (`T_a.3` Two-Phase `DecisionTree`)

In `Doc 60` §3.1, Transform `T_a.3` lowers every `match` into a **Two-Phase `DecisionTree`** (`SwitchTag` / `SwitchInt` / `DerefIndir` / `Guard` in Phase 1, followed by atomic `Leaf` commit in Phase 2). For recursive types, `DerefIndir` transparently dereferences `CowArc<T>` (`&*__arc`) or `Box<T>` (`&*__box`) during Phase 1 without moving anything.

#### Lowering of `simplify(e: Expr) -> Expr` (Exact `Rust-0` Emission)
Notice how nested `.Add(.Lit(0), r)` compiles to clean, zero-`unsafe`, Polonius-free `Rust-0` with **zero unnecessary cloning** when `e` is uniquely owned (`LastUseMove`):

```rust
pub fn __gift_fn_simplify(_s0: Expr) -> Expr {
    // Phase 1: Pure read-only DecisionTree (zero moves, guard-backtrack safe)
    let _s_arm: u8 = match &_s0 {
        Expr::Add(_p0, _p1) => match &**_p0 {
            Expr::Lit(0i64) => 0u8,
            Expr::Lit(_) => match &**_p1 {
                Expr::Lit(_) => 2u8,
                _ => 5u8,
            },
            _ => match &**_p1 {
                Expr::Lit(0i64) => 1u8,
                _ => 5u8,
            },
        },
        Expr::Neg(_p0) => match &**_p0 {
            Expr::Neg(_) => 3u8,
            Expr::Lit(_) => 4u8,
            _ => 6u8,
        },
        Expr::Let(_, _, _) => 7u8,
        _ => 8u8,
    };

    // Phase 2: Atomic Leaf Commit (MVS-2A Own/LastUseMove -> O(1) unwrap_or_clone)
    match _s_arm {
        0u8 => {
            let Expr::Add(_s1, _s2) = _s0 else { unreachable!() };
            drop(_s1); // O(1) drop of Lit(0)
            let _s3: Expr = CowArc::unwrap_or_clone(_s2); // O(1) move if strong_count == 1!
            __gift_fn_simplify(_s3)
        }
        1u8 => {
            let Expr::Add(_s4, _s5) = _s0 else { unreachable!() };
            drop(_s5);
            let _s6: Expr = CowArc::unwrap_or_clone(_s4);
            __gift_fn_simplify(_s6)
        }
        2u8 => {
            let Expr::Add(_s7, _s8) = _s0 else { unreachable!() };
            let Expr::Lit(_s9) = CowArc::unwrap_or_clone(_s7) else { unreachable!() };
            let Expr::Lit(_s10) = CowArc::unwrap_or_clone(_s8) else { unreachable!() };
            Expr::Lit(_s9.wrapping_add(_s10)) // (or checked arithmetic per Zone B overflow rule)
        }
        // ... arms 3..7 follow identical atomic commit + Perceus-Lite reuse when applicable ...
        _ => _s0,
    }
}
```

#### Binding Modes Across All 4 `PatBindMode` Cases
| Scrutinee Mode (`P4.2`) | Phase 2 Extraction of Indirected Field `f: CowArc<T>` | Allocation / Cost |
| :--- | :--- | :--- |
| **`Borrow`** (read-only traversal like `eval(&e)`) | `let _s_f: &T = &*_raw_f;` | **Zero alloc, zero atomic op** |
| **`CopyVal`** (field `T: Copy`, e.g., `Lit(n)`) | `let _s_f: T = **_raw_f;` | **Zero alloc, `Copy`** |
| **`Own` (`LastUseMove`)** | `CowArc::unwrap_or_clone(_raw_f)` (or `*_raw_box` for `Box<T>`) | **$O(1)$ move** if `strong_count == 1`; **$O(1)$ shallow child `Arc::clone`** if shared |
| **`MutBorrow` (`var e` in-place update)** | `CowArc::make_mut(&mut _raw_f)` (or `&mut *_raw_box` for `Box<T>`) | **$O(1)$ in-place `&mut T`** if `strong_count == 1`; copy-on-write if shared |

### 3.3 Compiler-Synthesized Iterative `Drop` (Stack-Overflow Immunity)

**The Classic Rust Trap:** A 100,000-node right-skewed `Expr` (`Add(Lit(1), Add(Lit(1), ...))`) overflows the default 8 MiB OS thread stack during Rust's compiler-generated recursive `Drop::drop`, causing an unrecoverable `SIGSEGV` abort.

**Gift v1.0 Lock (`DROP-ITER-1`):** For every Zone B/C nominal type $U$ participating in a non-trivial SCC of $G_{\text{layout}}(Z_B)$ (or containing a recursive `List<U>`/`Map<K, U>` cycle), `P7` automatically emits a `#![forbid(unsafe_code)]` iterative `Drop` implementation using an explicit heap worklist `Vec<U>` (only draining children whose `CowArc::try_unwrap` succeeds, i.e., `strong_count == 1`):

```rust
impl Drop for Expr {
    fn drop(&mut self) {
        // Fast path: leaf variants need zero worklist allocation
        if matches!(self, Expr::Lit(_) | Expr::Var(_)) {
            return;
        }
        let mut __wl: Vec<Expr> = Vec::new();
        // Replace self with trivial leaf sentinel to extract owned children safely
        let __root = core::mem::replace(self, Expr::Lit(0));
        __gift_push_children_expr(__root, &mut __wl);
        while let Some(__cur) = __wl.pop() {
            __gift_push_children_expr(__cur, &mut __wl);
        }
    }
}

#[inline]
fn __gift_push_children_expr(__node: Expr, __wl: &mut Vec<Expr>) {
    match __node {
        Expr::Neg(a) => {
            if let Ok(inner) = CowArc::try_unwrap(a) { __wl.push(inner); }
        }
        Expr::Add(l, r) => {
            if let Ok(inner) = CowArc::try_unwrap(l) { __wl.push(inner); }
            if let Ok(inner) = CowArc::try_unwrap(r) { __wl.push(inner); }
        }
        Expr::Let(_, v, b) => {
            if let Ok(inner) = CowArc::try_unwrap(v) { __wl.push(inner); }
            if let Ok(inner) = CowArc::try_unwrap(b) { __wl.push(inner); }
        }
        Expr::Lit(_) | Expr::Var(_) => {}
    }
}
```

- **Zero `unsafe`:** Uses `core::mem::replace` with the statically proven inhabited base-case sentinel (guaranteed to exist by `E-TYP-UNINHABITED-CYCLE`!). If no zero-cost leaf sentinel exists (e.g., `type Node = { next: Node? }`), `P7` simply `Option::take()`s the indirected fields directly into `__wl` without needing a sentinel!
- **Constant Stack Depth ($O(1)$ stack):** Dropping a 10,000,000-node tree uses `< 256` bytes of OS call stack.
- **Zero Extra Allocation on Leaves:** Fast-path check returns immediately for non-recursive variants (`Lit`, `Var`).

---

## 4. Zone A (`core_m0`) Zero-Alloc Arenas, Typed Handles & Graph Ergonomics

Zone A (`core_m0`) enforces strict physical guarantees (`ADR-021`, `Doc 50`): `#![no_std]`, `#![forbid(unsafe_code)]`, zero heap allocation (`no_alloc`), statically bounded stack frame ($\le$ `[limits.core_m0].max_step_stack_bytes`), and **Wall 2 mathematical totality** (every function terminates).

### 4.1 Static Rejection (`E-MEM-ZONE-A-RECURSIVE-TYPE`) & `MachineApplicable` Patch

When a user writes a recursive type inside a Zone A module (`zone = "A"` or `core_m0` `design`):
```gift
type Expr = | Lit(Int) | Add(Expr, Expr)
```
`P4.0` detects the non-trivial SCC `{Expr}` in $G_{\text{layout}}(Z_A)$ and emits **`E-MEM-ZONE-A-RECURSIVE-TYPE`** (never leaking `rustc E0072` or conflating it with `E-MEM-ZONE-A-HEAP`):
- **Diagnostic Summary:** `"Recursive type 'Expr' requires heap indirection, which is forbidden in Zone A (core_m0)."`
- **Cycle Witness:** `Expr.Add#0 -> Expr`
- **`MachineApplicable` Patch:** Automatically generates the flat arena-indexed node type `ExprNode` replacing every feedback edge `Expr` with `ArenaIdx<ExprNode>`, and suggests storing nodes in `BoundedArena<ExprNode, N>` (defaulting template capacity placeholder to user-configurable `N` or inferred `[limits.core_m0]` capacity).

### 4.2 `std.arena` Hierarchy (Unified Across All 3 Zones, Zero New Keywords)

`std.arena` lives in `gift-core-axioms` (Zone A `#![no_std] -F unsafe_code` kernels) and `std` (Zone B/C unbounded mirrors):

| Type | Zone | Backing Storage | Handle Type | Deletion / Cycles | Wall 2 Totality Property |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`BoundedArena<T, N>`** | **Zone A** (also B/C) | Inline `[Option<T>; N]` + `len: u32` | `ArenaIdx<T>` (`4 B`, `Copy`) | Append-only (monotonic); **strict DAG only** | **Automatic `decreases idx`** ($\forall u \to v,\; \text{idx}(u) > \text{idx}(v)$) |
| **`BoundedGraphArena<T, N>`** | **Zone A** (also B/C) | Inline `[Slot<T>; N]` + `free_head: u32` + `gen: [u32; N]` | `GenIdx<T>` (`8 B`, `Copy`) | `remove(id)` + arbitrary cycles (ABA-safe) | Bounded by explicit `max_steps: UInt <= N` or `VisitedSet<N>` bitset |
| **`Arena<T>`** | **Zone B/C** | `CowArc<Vec<T>>` | `ArenaIdx<T>` (`4 B`, `Copy`) | Append-only (monotonic); **strict DAG only** | N/A (Zone B/C); $O(1)$ `CowArc` snapshot cloning! |
| **`GraphArena<T>`** | **Zone B/C** | `CowArc<Vec<Slot<T>>>` + free list | `GenIdx<T>` (`8 B`, `Copy`) | `remove(id)` + arbitrary cycles (ABA-safe) | N/A (Zone B/C); $O(1)$ `CowArc` snapshot cloning! |

### 4.3 Exact Memory Layout & Niche Optimization of `ArenaIdx<T>` and `BoundedArena<T, N>`

#### `ArenaIdx<T>` (4 Bytes, Niche-Optimized)
```rust
/// 100% safe, zero-unsafe, invariant phantom-typed index.
/// Stores (raw_index + 1) in NonZeroU32 so Option<ArenaIdx<T>> is 4 bytes!
#[repr(transparent)]
pub struct ArenaIdx<T> {
    idx_plus_one: core::num::NonZeroU32,
    _marker: core::marker::PhantomData<fn(T) -> T>, // invariant in T
}
```
- **`sizeof(ArenaIdx<T>) == 4` bytes**, **`sizeof(Option<ArenaIdx<T>>) == 4` bytes** (zero niche waste).
- **Static Type Safety:** `ArenaIdx<ExprNode>` cannot be accidentally passed to `BoundedArena<StmtNode, N>` (compile-time type error `E-TYP-MISMATCH`).
- **Max Capacity Guard:** `const { assert!(N < u32::MAX as usize) }` verified at `P3.75` (`const`-eval).

#### `BoundedArena<T, const N: usize>` (`#![no_std] -F unsafe_code`)
```rust
pub struct BoundedArena<T, const N: usize> {
    slots: [Option<T>; N], // initialized via [const { None }; N] (Rust 1.79+, zero Default/Copy bound!)
    len: u32,
}
```
- **Sparse In-Place `Clone::clone_from`:** Identical to `BoundedVec`/`BoundedMap` (`Doc 50`), `BoundedArena::clone_from(&mut self, src: &Self)` clones **only** `0..src.len` live slots in place and sets `src.len..old_len` to `None`—zero stack temporaries, zero $O(N)$ dead-slot copies, 100% compatible with the double-buffered `step(&State, &Event, lease, &mut StepScratch)` ABI.
- **State Size Audit:** Participates automatically in `P4` `sizeof(State)` check (`W-MEM-002` at `> 64 KiB`, `E-MEM-STATE-TOO-LARGE` at `> 256 KiB` or `[limits.core_m0].max_state_bytes`).

### 4.4 Structural Acyclicity Theorem (DAG-by-Construction for Wall 2 Totality)

**Theorem A1 (Monotonic `BoundedArena` Acyclicity & Totality):**  
Let `arena: BoundedArena<T, N>` be constructed exclusively via `BoundedArena.new()` and `arena.alloc(val) -> ArenaIdx<T> ! ArenaErr`. Suppose `T` has no interior mutability (guaranteed in Gift by MVS-2A) and `BoundedArena` exposes **no** `set(idx, val)` method that allows an older slot $u$ to store a newly allocated index $v \ge u$. Then:
1. **Strict Topological Invariant:** For every stored handle $v = \text{ArenaIdx}\langle T \rangle$ inside `arena.slots[u]`, strictly $v.\text{raw}() < u$.
2. **Acyclicity:** The induced directed graph $G = (\{0 \dots \text{len}-1\}, E)$ has **zero cycles** (it is a strict DAG).
3. **Wall 2 Totality (`+0 LOC` TCB):** Any downward walk from `cur: ArenaIdx<T>` to a child `child: ArenaIdx<T>` satisfies $0 \le \text{child.raw}() < \text{cur.raw}() < N$. Every bottom-up `for i in 0..arena.len()` loop (as in §1.2) visits all children before their parents in a **single linear pass** with bounded iteration count $\le N$. Wall 2 (`gift-verifier`) discharges loop/depth bounds using its existing arithmetic `QF_LIA` rules with **`+0 LOC` added to Wall 2 TCB**!

### 4.5 Safe Cyclic Graph Ergonomics (`BoundedGraphArena<T, N>` & `GraphArena<T>`)

When a domain genuinely requires **cyclic graphs** (e.g., payment routing networks, workflow dependency graphs, state-machine graphs, social graphs), `BoundedGraphArena<T, N>` (Zone A) and `GraphArena<T>` (Zone B/C) provide ergonomic, MVS-2A-native APIs with zero `Rc<RefCell<T>>` and zero `unsafe`:

```gift
use std.arena.{GraphArena, GenIdx, ArenaErr}

export type RouteNode = {
  venue_id: Text,
  fee_bps: Int,
  edges: List<GenIdx<RouteNode>>,
}

-- Safe simultaneous mutation of two distinct graph nodes (backed by split_at_mut!)
export fn connect_bidirectional(
  var g: GraphArena<RouteNode>,
  a: GenIdx<RouteNode>,
  b: GenIdx<RouteNode>,
) -> Unit ! ArenaErr {
  let (var na, var nb) = g.get_two_mut(a, b)?   -- returns Err(.AliasedHandle) if a == b!
  na.edges.push(b)
  nb.edges.push(a)
}
```

#### Core Arena & Graph Operations (All Total / Fallible, Zero Panic)
| Method | Signature | Behavior & Error |
| :--- | :--- | :--- |
| `alloc` | `fn alloc(var self, val: T) -> Idx<T> ! ArenaErr` | Zone A: `Err(.CapacityExceeded)` if `len == N`. Zone B/C: infallible (except OOM). |
| `get` | `fn get(self, id: Idx<T>) -> T?` | Returns `None` if out-of-bounds or stale generation (`GenIdx`). |
| `get_mut` | `fn get_mut(var self, id: Idx<T>) -> var T ! ArenaErr` | Returns `Err(.InvalidHandle)` or `Err(.StaleHandle)`. |
| `get_two_mut` | `fn get_two_mut(var self, a: Idx<T>, b: Idx<T>) -> (var T, var T) ! ArenaErr` | Lowers to `slice::split_at_mut` (zero `unsafe`); returns `Err(.AliasedHandle)` if `a.index == b.index`. |
| `remove` | `fn remove(var self, id: Idx<T>) -> T ! ArenaErr` | `GraphArena` / `BoundedGraphArena` only; increments slot `generation` (`wrapping_add(1)`, skipping `0`) so old handles yield `.StaleHandle`. |
| `bfs` / `dfs` | `fn bfs(self, root: Idx<T>, max_steps: Int) -> BoundedVec<Idx<T>, N> ! ArenaErr` | Built-in fixed-bitset visited set (`[u64; (N+63)/64]` in Zone A); terminates in $\le \min(N, \text{max\_steps})$ steps. |
| `topo_sort` | `fn topo_sort(self) -> BoundedVec<Idx<T>, N> ! ArenaErr` | Kahn's algorithm with deterministic `Idx` tie-breaking; returns `Err(.CycleDetected)` if cyclic. |

#### Seam `S1`/`S2` Conversions (Zone A $\leftrightarrow$ Zone B/C)
- **Zone B/C $\to$ Zone A (`S1`, Fallible):** `TryFrom<Arena<T>> for BoundedArena<T, N>` checks `src.len() <= N`, returning `Err(ArenaErr.CapacityExceeded)` if exceeded; preserves exact `ArenaIdx<T>` numbering 1:1.
- **Zone A $\to$ Zone B/C (`S2`, Infallible):** `From<&BoundedArena<T, N>> for Arena<T>` copies live slots `0..len` preserving exact `ArenaIdx<T>` numbering 1:1.

---

## 5. `GFCBOR1` Wire Serialization & `[limits.codec].max_nesting_depth` Proof

Every Gift `type` (including recursive ADTs and arenas) supports canonical RFC 8949 §4.2 Deterministic Encoding (`GFCBOR1`, backed by wheel-first `minicbor`/`ciborium` + `CRC32C` frame check).

### 5.1 Wire Transparency Law (`WIRE-REC-1`)

**Law `WIRE-REC-1` (Indirection-Invisible Wire Format):**  
Compiler-inferred `CowArc<T>` and `Box<T>` indirections MUST NOT appear as wrapper tags, pointer IDs, or reference-sharing tables on the `GFCBOR1` wire.
- `Expr::Add(CowArc(Lit(1)), CowArc(Lit(2)))` encodes to the **exact same canonical CBOR bytes** as a flat sum variant: `[tag("Add"), [tag("Lit"), 1], [tag("Lit"), 2]]` (or `#N` numeric wire tags when declared).
- **Consequence for Zero-Downtime Rolling Evolution (`Doc 14`, Law 21):** Adding a recursive variant or changing whether an edge is inline vs. `CowArc` vs. `Box` (e.g., refactoring a field) is **100% wire-compatible**!
- **Canonical Encoding of `BoundedArena<T, N>` / `Arena<T>`:** Encodes as a CBOR array of length `arena.len` containing each live slot `slots[0..len]` in exact index order; `ArenaIdx<T>` encodes as a canonical CBOR unsigned integer `u32` (`raw_index`).
  - **Decode-Time Referential Integrity (`WIRE-ARENA-1`):** After decoding the `BoundedArena<T, N>` node array of length $L \le N$, the generated `GFCBOR1` decoder runs a linear $O(L)$ validation pass verifying that every `ArenaIdx<T>` inside `slots[i]` satisfies `idx < i` (for monotonic `BoundedArena`) or `idx < L` (for `BoundedGraphArena`), rejecting forged/cyclic wire payloads with `CodecErr.InvalidArenaReference` **before** returning a `BoundedArena` value to application code!

### 5.2 `[limits.codec].max_nesting_depth` & Iterative DoS-Immune Codec

#### `gift.toml` SSOT Reconciliation (`APPENDIX_B_GIFT_TOML_LIMITS.toml`)
Per Law 9 (Zero Arbitrary / Magic-Number Limits), all codec nesting ceilings live in `gift.toml [limits.codec]`:
```toml
[limits.codec]
max_nesting_depth = 64     # Canonical SSOT key (alias of max_decode_depth; Class 1 law: > 3 * limits.durable.max_cps_recursion_depth)
max_cbor_bytes = 16_777_216
```
- **Class 1 Physical Invariant (Preserved from `ADR-029`):**
  $$\texttt{limits.codec.max\_nesting\_depth} > 3 \times \texttt{limits.durable.max\_cps\_recursion\_depth}$$
  (Default: $64 > 3 \times 16 = 48$.) Violations fail `gift check` at config load (`E-CFG-LIMIT-INVARIANT`).

#### Iterative Encode/Decode State Machine (Zero Call-Stack Recursion!)
A hostile peer sending 10,000 nested CBOR arrays (`[[[[...]]]]`) or a 5,000-deep `Expr` must NEVER overflow the Rust call stack during `GFCBOR1` encode or decode:
1. **`DecodeCursor` Explicit Frame Stack:** Both `gfcbor1_encode` and `gfcbor1_decode` use an explicit heap/bounded frame stack `frames: SmallVec<CodecFrame, 16>` (in Zone B/C) or fixed `[CodecFrame; MAX_NESTING_DEPTH]` (in Zone A), tracking `depth: u16`.
2. **Depth Gate on Every Recursive Push:** Before descending into any recursive `type`, `List`, `Map`, or nested record, the cursor asserts:
   ```rust
   if cursor.depth >= limits.codec.max_nesting_depth {
       return Err(CodecErr::MaxNestingDepthExceeded {
           limit: limits.codec.max_nesting_depth,
           byte_offset: cursor.pos,
       });
   }
   cursor.depth += 1;
   ```
3. **Information-Theoretic Prealloc Cap (Preserved from `ADR-038`):** Every container length header $k$ is validated against `k <= remaining_wire_bytes / min_elem_bytes` before allocation, defeating OOM-amplification bombs.
4. **3-Way DDC Bit-Exactness:** Because `gift-codec` (`minicbor`) is shared identically across Path A (`rustc`/LLVM), Path B (`rustc_codegen_cranelift`), and Path C (`gift-vm` `TypeTable` codec), recursive ADTs and `BoundedArena<T, N>` produce **bit-identical `GFCBOR1` bytes and `BLAKE3` digests** across all 3 paths.

---

## 6. MVS-2A Ownership Soundness & `Rust-0` NLL Acceptance Proof

This section extends `Doc 60` (`MEM-I1..I8` and transforms `T_a..T_e`) to prove that automatic recursive indirection and arena handles preserve every Gift safety invariant under `#![forbid(unsafe_code)]`.

### Theorem R1 — MVS-2A Value-Semantics Preservation (Zero Observable Aliasing)
**Claim:** For any Zone B/C recursive type $U$ with compiler-inserted `CowArc<T>` fields, no well-typed Gift program can observe aliasing between two distinct bindings `x: U` and `y: U` (even when `y = x` initially shares the same `CowArc` heap nodes).  
**Proof:**
1. Every read-only access (`Borrow`) observes immutable `&T` via `&*__arc`; because `T` has no interior mutability (`Cell`/`RefCell`/`Mutex` are banned from MVS-2A surface types), shared immutable pointers are observationally indistinguishable from deep copies.
2. Every mutation (`var x`, `MutBorrow`) along a path $x.\text{field}_1.\dots.\text{field}_k$ lowers in `P4.3` to a top-down chain of `CowArc::make_mut(&mut __arc_i)` calls. If `Arc::strong_count == 1`, mutation occurs in place ($O(1)$); if `strong_count > 1`, `CowArc::make_mut` allocates a fresh node copy (shallowly cloning sibling `CowArc` children in $O(1)$) before mutating, leaving `y`'s subtree 100% untouched.
3. **Performance Guardrail (`W-MEM-COW-QUADRATIC`):** If `P4.3` detects a `CowArc::make_mut` on a recursive type inside a loop where an outer binding holds a second live reference (forcing repeated copy-on-write cloning across $N$ iterations), `P4` emits **`W-MEM-COW-QUADRATIC`** with a suggestion to move the root uniquely (`LastUseMove`) or use `Arena<T>`. $\blacksquare$

### Theorem R2 — Perceus-Lite Exact-Layout Reuse Soundness on Recursive Trees
**Claim:** `P4.4` Perceus-Lite reuse on recursive `Box<T>` / `CowArc<T>` preserves memory safety, `SyncPinLease` (`I3`), and `#![forbid(unsafe_code)]`.  
**Proof:**
1. By `Doc 60` §2.3, `PerceusReuse` fires only when $\ell_d \text{ sdom } \ell_a$, $\text{Layout}(T_{\text{src}}) = \text{Layout}(T_{\text{dst}})$, $\sigma[\text{src}] = \text{Unique}$, and no `CpsYield` / `PinSyncLease` / `CancelUnwind` barrier intervenes.
2. For `Box<T>` of the same enum `Expr` (e.g., rewriting `.Add(l, r)` into `.Add(l', r')`), `P7` emits `*__reuse_box = Expr::Add(...);` — 100% safe Rust, zero `unsafe`, zero allocator call.
3. For `CowArc<T>`, `P7` emits `if let Some(__slot) = CowArc::get_mut(&mut __reuse_arc) { *__slot = Expr::Add(...); } else { __reuse_arc = CowArc::new(Expr::Add(...)); }` — 100% safe Rust, zero `unsafe`, and $O(1)$ in-place overwrite whenever `strong_count == 1`. $\blacksquare$

### Theorem R3 — Guaranteed Polonius-Free `rustc` NLL Acceptance
**Claim:** Every `L1-MemIR` function using recursive ADTs or `BoundedArena<T, N>` / `GraphArena<T>` passes stable `rustc` (1.90.0+) NLL borrow checking with `#![forbid(unsafe_code)]`.  
**Proof:**
1. **Pattern Matching (`T_a.3`):** Phase 1 borrows `&*__arc` / `&*__box` strictly inside a single `match &_s_scrut` expression whose borrows terminate completely at the semicolon before Phase 2 (`match _s_arm`) executes. Phase 2 destructures `_s_scrut` atomically once—eliminating Rust's `E0382`, `E0505`, `E0507`, and `E0509` partial-move and `box`-deref traps.
2. **Simultaneous Arena Mutation (`get_two_mut`):** `BoundedGraphArena::get_two_mut` delegates to `core::slice::split_at_mut`, returning two disjoint `&mut T` references without violating Rust's aliasing rules (`E0499`).
3. **Iterative `Drop`:** Uses `core::mem::replace` / `Option::take` on owned values inside a local `Vec<U>` worklist—zero self-referential borrows.
4. Any `rustc` borrow-checker rejection of emitted `Rust-0` is therefore a compiler bug (`E-ICE-RUST0-BORROWCK`). $\blacksquare$

### Theorem R4 — Zone A Zero-Alloc, Stack-Bound & Wall 2 Totality
**Claim:** Every Zone A (`core_m0`) program using `BoundedArena<T, N>` compiles with `#![no_std]`, `#![forbid(unsafe_code)]`, zero `alloc`, statically bounded stack $\le$ `[limits.core_m0].max_step_stack_bytes`, and `+0 LOC` Wall 2 TCB.  
**Proof:**
1. `P4.0` rejects all non-trivial inline SCCs in $G_{\text{layout}}(Z_A)$ (`E-MEM-ZONE-A-RECURSIVE-TYPE`), ensuring every Zone A type has finite, statically known `sizeof(T)` and zero `Box`/`CowArc`.
2. `BoundedArena<T, N>` stores `[Option<T>; N]` inline (initialized via `[const { None }; N]`, zero heap).
3. By Theorem A1, monotonic `BoundedArena<T, N>` enforces $\text{idx}(u) > \text{idx}(v)$, so every DAG traversal has a finite static bound $\le N$ verified by Wall 2's existing arithmetic/loop axioms with `+0 LOC` TCB. $\blacksquare$

---

## 7. Diagnostic Catalog Additions (`gift.diag.v1`)

All new diagnostics follow `Doc 44` (`44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md`) and emit deterministic JSON with `MachineApplicable` patches where safe.

| Code ID | Severity | Phase | Applicability | Summary |
| :--- | :--- | :--- | :--- | :--- |
| **`E-TYP-UNINHABITED-CYCLE`** | `Error` | `P1.5` / `P4.0` | `MaybeIncorrect` | Recursive type cycle has no finite base case (uninhabited); suggests `T?` or adding a base variant |
| **`E-MEM-ZONE-A-RECURSIVE-TYPE`** | `Error` | `P4.0` | `MachineApplicable` | Unbounded recursive ADT forbidden in Zone A (`core_m0`); patches to `BoundedArena<TNode, N>` + `ArenaIdx<TNode>` |
| **`W-MEM-COW-QUADRATIC`** *(existing, extended)* | `Warning` | `P4.3` | `HasPlaceholders` | Loop mutation of shared recursive `CowArc<T>` triggers $O(N^2)$ copy-on-write; suggests unique move or `Arena<T>` |

### Canonical `gift.diag.v1` JSON Payload — `E-MEM-ZONE-A-RECURSIVE-TYPE`
```json
{
  "schema": "gift.diag.v1",
  "code": "E-MEM-ZONE-A-RECURSIVE-TYPE",
  "severity": "error",
  "phase": "P4.0",
  "message": "Recursive type `Expr` requires heap indirection, which is forbidden in Zone A (`core_m0`).",
  "primary_span": { "file": "src/core_eval.gift", "line": 3, "col": 1, "len": 41 },
  "notes": [
    "Inline containment cycle detected in Zone A: `Expr.Add#0 -> Expr`.",
    "Zone A (`core_m0`) guarantees zero heap allocation, bounded stack, and Wall 2 totality."
  ],
  "suggestion": {
    "message": "Replace direct recursion with a flat node type stored in `BoundedArena<ExprNode, N>` using 4-byte `ArenaIdx<ExprNode>` handles",
    "applicability": "MachineApplicable",
    "replacement": "use std.arena.{BoundedArena, ArenaIdx}\n\nexport type ExprNode =\n  | Lit(Int)\n  | Add(ArenaIdx<ExprNode>, ArenaIdx<ExprNode>)"
  },
  "docs_url": "https://gift-lang.org/errors/E-MEM-ZONE-A-RECURSIVE-TYPE"
}
```

### Canonical `gift.diag.v1` JSON Payload — `E-TYP-UNINHABITED-CYCLE`
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-UNINHABITED-CYCLE",
  "severity": "error",
  "phase": "P1.5",
  "message": "Recursive type `Loop` is uninhabited (contains a cycle with no finite base case).",
  "primary_span": { "file": "src/model.gift", "line": 1, "col": 1, "len": 28 },
  "notes": [
    "Uninhabited cycle: `Loop.next -> Loop`.",
    "A finite value of `Loop` cannot be constructed without an optional field (`Loop?`), collection (`List<Loop>`), or terminating sum variant."
  ],
  "suggestion": {
    "message": "Make field `next` optional so a finite base case (`None`) exists",
    "applicability": "MaybeIncorrect",
    "replacement": "export type Loop = { next: Loop? }"
  },
  "docs_url": "https://gift-lang.org/errors/E-TYP-UNINHABITED-CYCLE"
}
```

---

## 8. Architecture Decision Record & Rejected Alternatives (`ADR-084`)

### ADR-084: Dual-Zone Recursive ADTs (Automatic `P4` Indirection in Zone B/C + `BoundedArena<T, N>` in Zone A)
- **Status:** Locked (Milestone 39 — Irreversible v1.0 Lock A2)
- **Constitutional Impact:** `+0` global keywords · `+0` `@` · `+0` top-level constructs · `+0 LOC` Wall 2 TCB
- **Decision:** Adopt automatic compiler-inferred `CowArc<T>` / `Box<T>` feedback-edge indirection with transparent `T_a.3` `DecisionTree` pattern matching and iterative `Drop` in Zone B/C; statically reject unbounded recursive types in Zone A (`E-MEM-ZONE-A-RECURSIVE-TYPE`) with `MachineApplicable` migration to `#![no_std] -F unsafe_code` `BoundedArena<T, N>` + 4-byte `ArenaIdx<T>` (and generational `BoundedGraphArena<T, N>` / `GraphArena<T>` for cyclic graphs).

#### Rejected Alternatives & Counterexamples (Law 3 Knowledge Preservation)
| Rejected Alternative | Concrete Failure / Counterexample | Constitutional Law Violated |
| :--- | :--- | :--- |
| **Option 1: Rust-style explicit `Box<T>`** | `Add(Box<Expr>, Box<Expr>)` destroys Day-1 ergonomics, breaks nested `match .Add(.Lit(0), r)` without unstable `box_patterns`, and forces users to pick `Box` vs. `Arc` up front. | Law 1 (Zero-Fear-of-Backend-Complexity), Law 15 (MVS-2A Ergonomics) |
| **Option 2: Uniform heap-boxing of all ADTs (OCaml/Haskell/Java)** | Allocates every `Lit(Int)` and small record on the heap, destroys Zone A zero-`alloc` `core_m0`, and explodes cache misses on non-recursive structs. | Law 14 (3-Zone Isolation), Law 15 (Rust-grade performance) |
| **Option 3: Tracing GC or `Rc<RefCell<T>>` cycles** | Breaks deterministic zero-GC latency, leaks memory on cyclic `CowArc` graphs, introduces runtime borrow panics (`RefCell`), and fails Zone A totality. | Law 12 (Wall 2 Hygiene), Law 14 (3-Zone), Law 15 (MVS-2A) |
| **Option 4: `indirect` keyword (Swift-style `indirect enum`)** | Adds a 31st keyword or contextual syntax tax on every recursive type when Tarjan SCC + feedback-edge selection is 100% statically decidable by `P4`. | Law 1 (Backend Complexity), Law 6 (30 Frozen Global Keywords) |
| **Option 5: Unsafe self-referential structs / raw pointers in Zone A** | Violates `#![forbid(unsafe_code)]`, invalidates pointers on double-buffered `step()` `clone_from`/move, and breaks Wall 2 verification. | Law 12 (Wall 2), Law 14 (Zone A zero-`unsafe`) |

---

## 9. Permanent 25-Point Supreme Audit Constitution Compliance Matrix

| Law | Audit Requirement | Lock A2 Verification Status |
| :--- | :--- | :--- |
| **L1** | Zero-Fear-of-Backend-Complexity | **PASS** — Tarjan SCC, inhabitation fixed point, `T_a.3` two-phase `DecisionTree`, `P4.4` Perceus-Lite, and iterative `Drop` live in `P1.5`/`P4`/`P7`; user writes `type Expr = \| Lit(Int) \| Add(Expr, Expr)` with zero ceremony. |
| **L2** | Pure Design First | **PASS** — Pure specification; zero Rust implementation code compiled or modified. |
| **L3** | Full Knowledge & Rationale Preservation | **PASS** — `ADR-084` records all 5 rejected alternatives with concrete counterexamples. |
| **L4** | Zero-`@` Surface Law | **PASS** — `+0` `@` attributes anywhere in surface or arena APIs. |
| **L5** | 7 Irreducible Top-Level Constructs | **PASS** — Uses only `use`, `type`, `fn`. |
| **L6** | Exact 30 Global Reserved Words Freeze | **PASS** — `+0` global keywords (no `indirect`, no `box`, no `ref`). |
| **L7** | Lexer-Enforced Naming Constitution | **PASS** — `Expr`, `ExprNode`, `BoundedArena`, `ArenaIdx`, `GenIdx`, `ArenaErr` (`UpperIdent`); `alloc`, `get_two_mut`, `simplify` (`LowerIdent`). |
| **L8** | Zero-Turbofish `<T>` & Clean Operators | **PASS** — `BoundedArena<ExprNode, 64>`, `OrgNode?`, `.Add(...)`, `-> T ! ArenaErr`. |
| **L9** | Zero Arbitrary / Magic-Number Limits | **PASS** — `[limits.codec].max_nesting_depth` (64 default, Class 2) with Class 1 law `> 3 * max_cps_recursion_depth`. |
| **L10** | Wheel-First Anti-NIH | **PASS** — `GFCBOR1` reuses `minicbor`/`ciborium`; arena internals reuse Rust `core::slice::split_at_mut` & `NonZeroU32`. |
| **L11** | Honest 5 Fundamental Impossibilities | **PASS** — Unbounded cyclic graphs in Zone A require explicit `max_steps` / `VisitedSet<N>` rather than claiming undecidable halting proofs. |
| **L12** | Dual-Wall & `{syn, sha2}` Wall 2 Hygiene | **PASS** — **`+0 LOC` / `+0 crates`** in Wall 2; monotonic `BoundedArena` totality uses existing `QF_LIA` rules. |
| **L13** | Strict Evidence Lattice (`Proven > Dst > Trust`) | **PASS** — Zero proof weakening; `BoundedArena` DAG acyclicity is statically `Proven`. |
| **L14** | 3-Zone / 6-Layer Isolation | **PASS** — Zone A strictly zero-`alloc`, zero-`unsafe` (`E-MEM-ZONE-A-RECURSIVE-TYPE`); Zone B/C automatic `CowArc`/`Box`; explicit `S1`/`S2` `TryFrom`/`From` seams. |
| **L15** | MVS-2A Zero-Lifetime Ergonomics | **PASS** — Theorems R1–R3 prove zero observable aliasing, Perceus-Lite reuse, `W-MEM-COW-QUADRATIC`, and Polonius-free NLL acceptance. |
| **L16** | First-Class Typestate & CPS Soundness | **PASS** — Recursive ADTs and arenas serialize cleanly into `GSP2` `PersistedCps<S>` via `GFCBOR1` with `max_nesting_depth` enforcement; `P4.4` respects `CpsYield` barriers. |
| **L17–L20** | Query, Multi-Tenant, Recovery, Finance | **PASS** — Orthogonal; `Json` uses `Decimal<6>`, `ArenaErr` composes with `-> T ! E` and 4-way recovery. |
| **L21** | Zero-Downtime Rolling Evolution | **PASS** — `WIRE-REC-1` makes inline vs. `CowArc` vs. `Box` 100% wire-transparent across rolling upgrades. |
| **L22** | Zero-RCE Supply Chain & Air-Gapped Comptime | **PASS** — Zero proc-macros or `build.rs`; `const` capacity checks run in `P3.75` `gift-vm`. |
| **L23** | Human-AI Co-Authoring & Diagnostic Excellence | **PASS** — `E-MEM-ZONE-A-RECURSIVE-TYPE` ships a `MachineApplicable` `gift.diag.v1` JSON patch; `E-TYP-UNINHABITED-CYCLE` gives shortest cycle witness. |
| **L24–L25** | Single Cargo Cache & 100% Zero-Drift SSOT | **PASS** — Harmonizes `[limits.codec].max_nesting_depth`, `ADR-084`, `Doc 50`, `Doc 60`, and `gift.diag.v1` with zero drift. |
