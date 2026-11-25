# 60. Engineering Detail: MVS-2A Borrow Lowering (`gift-memir`, `P4`) & Bit-Exact `Rust-0` Codegen (`gift-codegen-rust`, `P7`)

> **Milestone:** 38 — Pure Engineering Design Specification (Zero Rust Implementation)  
> **Scope:** Exact internal algorithms, algebraic lattices, dataflow equations, lowering transforms (`T_a`–`T_e`), NLL soundness proof, canonical mangling (`__gift_m_<blake3_8>`), and `GFTSPAN2` byte-offset emission for `gift-memir` (Phase `P4.1`–`P4.5`) and `gift-codegen-rust` (Phase `P7`).  
> **Constitutional Lineage:** `ADR-021` (3-Zone Isolation), `ADR-022` (MVS-2A Ownership, `CowArc`, `split_at_mut`, `W-MEM-COW-QUADRATIC`), `ADR-027` (`Rust-0` Backend & Zero-`unsafe`), `ADR-065` (`L1-MemIR` Target-Neutral Ownership), `Doc 41` (`E-MVS-SELF-ALIAS` & Place Exclusivity), `Doc 46` (`L1-MemIR` `MEM-I1..I8`), `Doc 47` (`GFTSPAN2` Offline Symbol Server), `Doc 49` (`P3.5` Monomorphization & `MonoKey`).  
> **Cryptographic & Wire Separation Laws (`HC-03`, `HC-09`, `NC-04`):** SHA-256 exclusively inside Wall 2 TCB (`GFC1 v2`, `GFI1 v2`); BLAKE3 exclusively outside Wall 2 (`__gift_m_<blake3_8>`, `GFTSPAN2`, `GSP2`, `GFTREC01`) with prefix-free domain tags `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`. `GFTSPAN2` = debug/span byte-offset symbol table **only**; `GSP2` = `PersistedCps<S>` checkpoints **only**.  
> **Wall 2 TCB Impact:** **`+0 LOC` / `+0 crates`** (Wall 2 `{syn, sha2}` remains strictly isolated from `gift-memir` and `gift-codegen-rust`).

---

## 0. Pipeline Seam & Phase Architecture (`P3.75 -> P4.1..P4.5 -> P7`)

`gift-memir` (`P4`) and `gift-codegen-rust` (`P7`) form the deterministic ownership-to-code bridge that turns Gift's lifetime-free Mutable Value Semantics (MVS-2A) into `#![forbid(unsafe_code)]` `Rust-0` guaranteed to pass stable `rustc` (1.90.0+) Non-Lexical Lifetimes (NLL) without Polonius.

```text
  Monomorphized L1-CIR (post-P3.5 / post-P3.75 const-eval, zero reflection/generics)
         │
         ▼
  ┌────────────────────────────────────────────────────────────────────────────┐
  │ PHASE P4 — gift-memir (Target-Neutral L1-MemIR Construction & Proof)      │
  │                                                                            │
  │  P4.1  Place-Projection & Aliasing Lattice Analysis                        │
  │        • PlacePath normalization, alias_rel(p1, p2, Φ)                     │
  │        • E-MVS-SELF-ALIAS, E-MVS-PARALLEL-VAR-RACE, E-MVS-VAR-ESCAPE       │
  │        • Flow-fact + bounded QF_LIA SMT discharge for split_at_mut (i != j)│
  │                                                                            │
  │  P4.2  Minimal Ownership Mode & Liveness Inference                         │
  │        • CopyVal < Borrow < MutBorrow < Own lattice                        │
  │        • LastUseMove insertion & colorless transitive no_alloc audit       │
  │                                                                            │
  │  P4.3  Static CowArc Uniqueness & W-MEM-COW-QUADRATIC Detector             │
  │        • Abstract RC domain {Bot, Unique, Shared, Top}                     │
  │        • Pre-loop CowMakeMut hoisting vs. in-loop re-aliasing O(N^2) cliff │
  │                                                                            │
  │  P4.4  Dominator-Scoped Perceus-Lite Exact-Layout Reuse                    │
  │        • ReuseToken / PerceusReuse on Unique dead allocations              │
  │                                                                            │
  │  P4.5  NLL-Preserving CFG Lowering (T_a–T_e IR Prep) & gift-memir/verify   │
  │        • Enforces MEM-I1..I8; rejects all 5 rustc borrow-checker traps     │
  └──────────────────────────┬─────────────────────────┬───────────────────────┘
                             │                         │
                             ▼ (Zone A core_m0)        ▼ (Zones A/B/C full)
                      P5: M0-ANF + P6: SMT       P7: gift-codegen-rust
                      (Wall 1 -> GFC1 v2)        • T_a..T_e Rust-0 emission
                                                 • BTreeMap canonical ordering
                                                 • __gift_m_<blake3_8> mangling
                                                 • GFTSPAN2 byte-offset sidecar
                                                 • #![forbid(unsafe_code)]
```

### Design Invariants Enforced End-to-End

| Invariant | Enforced By | Guarantee |
| :--- | :--- | :--- |
| **Zero `rustc` Borrow-Checker Leakage** | `P4.1`–`P4.5` (`gift-memir/verify`) | Any ownership, aliasing, escape, or linear-lease violation emits a Gift-native `gift.diag.v1` diagnostic (`E-MVS-*` / `E-MEM-*`) mapped via `GFTSPAN2`. `rustc` never emits `E0382`/`E0495`/`E0499`/`E0502`/`E0505`/`E0507`/`E0509`/`E0515`/`E0597`. |
| **Zero Surface Lifetimes** | `P4.1`, `P4.5`, `P7` | Gift surface syntax contains zero `'a` lifetime parameters; all Rust-0 lifetimes are either elided or mechanically derived from `L1-MemIR` `EndBorrow` intervals. |
| **Zero `unsafe` in Generated Code** | `P4.1` (`split_at_mut`), `P7` (`Rust-0`) | Every generated crate (`core_m0`, `dist_m2`, `app_host`) begins with `#![forbid(unsafe_code)]`. Disjoint indexing uses safe `core::slice::split_at_mut` exclusively. |
| **Bit-Exact Reproducibility** | `P4` & `P7` (`BTreeMap` only) | Zero `HashMap`/`HashSet` iteration, zero host path/timestamp leakage, identical `BLAKE3` digests across Linux/macOS/Windows (`gift build --verify-repro`). |

---

## 1. Exact MVS-2A Place-Projection & Disjointness Analysis (`P4.1`)

### 1.1 Formal `PlacePath` Grammar & Canonical Representation

In `L1-MemIR` (`Doc 46` §2.4), every memory location addressed by a statement, call argument, or pattern projection is normalized into a rooted **`PlacePath`**:

```text
type LocalId    = SsaId                       -- Root local binding (_s0, _s1, ...); strictly non-shadowing
type FieldIdx   = u32                         -- Canonical BTreeMap field index (0..F-1)
type VariantIdx = u32                         -- Canonical enum variant discriminant index

data ProjElem =
  | Field(FieldIdx)                           -- .field  (struct / tuple / design field projection)
  | Index(SsaId)                              -- [idx]   (slice / BoundedVec / Vec / array dynamic index)
  | ConstIndex(u64)                           -- [K]     (statically folded constant index, post-P3.75)
  | DerefBox                                  -- .*      (unique Box<T> dereference on recursive type)
  | Downcast(VariantIdx)                      -- @Var    (enum payload projection after SwitchTag)
  | ArenaSlot(SsaId)                          -- #key    (std.mem.Arena<T> Key<T> slot projection)

record PlacePath {
  root:  LocalId,
  projs: Vec<ProjElem>,                       -- Canonical notation: LocalId(.field | [idx] | .* | @Var | #key)*
}
```

#### Canonical Normalization Rules (`normalize_place`)
Before any aliasing query runs, `P4.1` normalizes every `PlacePath`:
1. **Constant Index Folding:** Any `Index(s)` where `s` is bound to a compile-time integer constant `K` in the dominating SSA definition is rewritten to `ConstIndex(K)`.
2. **Copy-Chain Compression:** If `LocalId` is a pure alias `Assign(s_b, CopyPlace(p))` introduced only by sugar desugaring (never across a mutation), `P4.1` keeps distinct SSA roots for owned values so mutations to `s_b` are independent of `p` (value semantics).
3. **Prefix Relation ($\preceq$):** Write $p_1 \preceq p_2$ ($p_1$ is a prefix of $p_2$) iff $p_1.\text{root} = p_2.\text{root}$, $|p_1.\text{projs}| \le |p_2.\text{projs}|$, and $\forall k < |p_1.\text{projs}|,\; p_1.\text{projs}[k] = p_2.\text{projs}[k]$. Write $p_1 \prec p_2$ for strict prefix.

---

### 1.2 Exact Aliasing Lattice ($\mathcal{A}$)

Place aliasing is evaluated over a 4-element complete lattice $\mathcal{A} = (\{\bot, \text{Disjoint}, \text{Alias}, \text{MayAlias}\}, \sqsubseteq)$:

```text
                MayAlias          (Top: cannot prove disjoint; sound conservative overlap)
               /        \
            Alias      Disjoint   (Exact structural overlap vs. proven non-overlap)
               \        /
                  Bot             (Bottom: unreachable / uninitialized CFG state)
```

#### Lattice Ordering & Operators

| Operator | Definition |
| :--- | :--- |
| **Partial Order ($\sqsubseteq$)** | $\bot \sqsubseteq \text{Disjoint} \sqsubseteq \text{MayAlias}$; $\bot \sqsubseteq \text{Alias} \sqsubseteq \text{MayAlias}$; $\text{Disjoint}$ and $\text{Alias}$ are incomparable. |
| **Join ($\sqcup$)** | $a \sqcup \bot = a$; $a \sqcup a = a$; $\text{Disjoint} \sqcup \text{Alias} = \text{MayAlias}$; $a \sqcup \text{MayAlias} = \text{MayAlias}$. |
| **Meet ($\sqcap$)** | $a \sqcap \text{MayAlias} = a$; $a \sqcap a = a$; $\text{Disjoint} \sqcap \text{Alias} = \bot$; $a \sqcap \bot = \bot$. |
| **Conflict Predicate** | `conflicts(r) := (r == Alias || r == MayAlias)`. **Only `Disjoint` (or `Bot`) authorizes simultaneous mutable/shared access.** |

#### Exact Pairwise Decision Procedure: `alias_rel(p1, p2, Φ)`

Given two normalized `PlacePath`s $p_1 = (r_1, \vec{\pi}_1)$ and $p_2 = (r_2, \vec{\pi}_2)$ under the flow-sensitive path-condition environment $\Phi$ (collected by `P2.5`/`P4.1` from dominating `if`, `match`, `when`, and `spec` assumptions):

```text
fn alias_rel(p1: PlacePath, p2: PlacePath, Φ: PathFacts) -> AliasRel:
  // Rule 1: Distinct SSA roots are ALWAYS disjoint (MVS-2A has zero &mut pointers in locals)
  if p1.root != p2.root:
    return Disjoint

  let n = min(p1.projs.len(), p2.projs.len())
  for k in 0..n:
    match (p1.projs[k], p2.projs[k]):
      // Rule 2: Identical projection step -> continue descending
      (Field(f1),      Field(f2))      if f1 == f2 => continue
      (ConstIndex(c1), ConstIndex(c2)) if c1 == c2 => continue
      (DerefBox,       DerefBox)                   => continue
      (Downcast(v1),   Downcast(v2))   if v1 == v2 => continue
      (Index(i1),      Index(i2))      if i1 == i2 => continue
      (ArenaSlot(k1),  ArenaSlot(k2))  if k1 == k2 => continue

      // Rule 3: Divergent structural projections -> provably Disjoint
      (Field(f1),      Field(f2))      if f1 != f2 => return Disjoint
      (ConstIndex(c1), ConstIndex(c2)) if c1 != c2 => return Disjoint
      (Downcast(v1),   Downcast(v2))   if v1 != v2 => return Disjoint  // Mutually exclusive enum variants

      // Rule 4: Dynamic Index vs. Dynamic/Const Index -> Discharge via Φ + Bounded QF_LIA
      (Index(i1),      Index(i2))      => return prove_index_disjoint(i1, i2, Φ)
      (Index(i1),      ConstIndex(c2)) => return prove_index_disjoint(i1, Const(c2), Φ)
      (ConstIndex(c1), Index(i2))      => return prove_index_disjoint(Const(c1), i2, Φ)

      // Rule 5: Dynamic ArenaSlot Keys -> Discharge via Φ + Key-equality facts
      (ArenaSlot(k1),  ArenaSlot(k2))  => return prove_key_disjoint(k1, k2, Φ)

      // Rule 6: Unmatched projection kind (unreachable on well-typed L1-CIR)
      _ => return MayAlias

  // Rule 7: One path is a prefix of (or equal to) the other -> Guaranteed Alias
  // Covers: p1 == p2, p1 ≺ p2 (ancestor/descendant), p2 ≺ p1 (descendant/ancestor)
  return Alias
```

#### Soundness Property (Projection-Extension Monotonicity)
For any projection suffix $\vec{\sigma}$:
1. If `alias_rel(p1, p2, Φ) == Disjoint`, then `alias_rel(p1 · σ1, p2 · σ2, Φ) == Disjoint`.
2. If `alias_rel(p1, p2, Φ) == Alias`, then either $p_1 \preceq p_2$ or $p_2 \preceq p_1$, so mutating one strictly mutates memory overlapping the other.
3. Because MVS-2A forbids storing `&T` or `&mut T` inside structs, enums, or locals (`MEM-I2`), **two distinct `LocalId`s can never point to overlapping mutable memory**. (Zone B `CowArc<T>` sharing is immutable until `CowMakeMut` clones or proves `rc == 1`, preserving value-semantic isolation.)

---

### 1.3 Exact `E-MVS-SELF-ALIAS` Check (`P4.1` + `P2.0` Early Hook)

`E-MVS-SELF-ALIAS` (`Doc 41` §1.2, `Doc 44` #60) prevents every write–write and non-`Copy` write–read aliasing collision within a single function or method call frame—including the M33 MP1 L114 receiver-duplication bug (`book.apply_fx_leg(var book, leg)`).

#### Algorithm: `check_call_exclusivity(call_site, Φ)`

Given a call `callee(arg_0, arg_1, ..., arg_{m-1})` (where for a `var self` dot-method call `p_recv.m(a_1, ..., a_k)`, `arg_0` is desugared to `VarPlace(p_recv)` with `is_method_receiver = true`):

1. **Partition Arguments:**
   - `W = [ (idx, p) | arg_idx is VarPlace(p) ]` — all mutable (`var`) argument places.
   - `R_noncopy = [ (idx, q) | arg_idx is ValueExpr(e), !is_copy(type_of(e)), q ∈ read_places(e) ]` — all non-`Copy` places read by value arguments (which lower to `&T` or move in `Rust-0`).
   - `R_copy = [ (idx, e) | arg_idx is ValueExpr(e), is_copy(type_of(e)) ]` — `Copy` scalar value arguments (e.g., `vec.len()`, `book.usd_nostro`). These are **exempt** from `E-MVS-SELF-ALIAS` because transform `T_b` evaluates them into fresh ANF temporaries *before* acquiring any `&mut` borrow.
2. **Priority 1 — Method Receiver Duplication Fast-Check (Before Arity Errors):**
   - If `is_method_receiver == true` and $\exists (j, p_j) \in W$ ($j > 0$) with `p_j == p_recv`:
     - Emit **`E-MVS-SELF-ALIAS`** (`sub_kind = DuplicateReceiverArg`) with two `MachineApplicable` fixes:
       1. Drop the duplicate `var` argument: `p_recv.m(a_2, ...)`
       2. Convert to UFCS: `Type.m(var p_recv, a_2, ...)`
3. **Priority 2 — Pairwise Write–Write Check ($\forall (i, p_i), (j, p_j) \in W,\; i < j$):**
   - Compute `rel = alias_rel(p_i, p_j, Φ)`.
   - If `rel == Disjoint`:
     - If disjointness was discharged at a dynamic `Index(idx_i)` vs `Index(idx_j)` step, record a `SplitRequirement { base_place, idx_i, idx_j, proof }` for `T_c` lowering.
   - If `rel == Alias`:
     - Emit **`E-MVS-SELF-ALIAS`** (identical place or strict prefix overlap such as `book` vs `book.usd_nostro`).
   - If `rel == MayAlias`:
     - If divergence occurred at `Index(idx_i)` vs `Index(idx_j)` (or `ArenaSlot(k_i)` vs `ArenaSlot(k_j)`), emit **`E-MVS-ALIAS-INDEX`** with fix-it suggesting `if idx_i != idx_j { ... }` or `when idx_i != idx_j`.
     - Otherwise emit **`E-MVS-SELF-ALIAS`**.
4. **Priority 3 — Pairwise Write–Read Check ($\forall (i, p_i) \in W,\; \forall (j, q_j) \in R_{\text{noncopy}}$):**
   - Compute `rel = alias_rel(p_i, q_j, Φ)`.
   - If `rel != Disjoint`:
     - In Zone A / `in_place` / `no_alloc`, or whenever `p_i` is `var self` and `q_j` aliases `p_i` (e.g., `book.merge_snapshot(book)`): emit **`E-MVS-SELF-ALIAS`**.
     - Note: in Zone B, an explicit user-written `.clone()` (`book.merge_snapshot(book.clone())`) produces a fresh `LocalId` temporary via `T_a`, so `p_i.root != temp.root` and `alias_rel == Disjoint` succeeds cleanly without silent implicit cloning.

---

### 1.4 Exact `E-MVS-PARALLEL-VAR-RACE` Dataflow Check (`P4.1`)

Structured concurrency (`parallel { b_1, ..., b_k }` and `race { b_1, ..., b_k }`, `ADR-030`, `Doc 51` §1) executes sibling branches concurrently over a shared enclosing lexical environment $\Gamma_{\text{outer}}$ (and shared Rank-2 tenant token `'t`).

#### Branch Access-Summary Dataflow Domain
For each branch $b_r$ ($1 \le r \le k$), `P4.1` computes a bottom-up inter-procedural (for closures) and intra-procedural CFG summary restricted to **captured outer locals** (`p.root ∈ Dom(Γ_outer)`):

```text
record AccessSummary {
  reads:        BTreeSet<PlacePath>,    -- Places read via Borrow / CopyVal / CowArc clone
  writes:       BTreeSet<PlacePath>,    -- Places written via assignment, var arg, or MutBorrow
  linear_moves: BTreeSet<PlacePath>,    -- Places consumed linearly (OneShotLease, StaleView, Own move)
}
```

Summary transfer equations over basic blocks of branch $b_r$:
- `Assign(dst, ReadPlace(p))` where `p.root ∈ Γ_outer`: `reads.insert(p)`
- `Assign(dst, WritePlace(p, _))` / `BorrowPlace(_, p, mut=true)` where `p.root ∈ Γ_outer`: `writes.insert(p)`
- `LastUseMove(_, p)` / `ReenterVerify(_, p, _)` / `TransferAsyncDma(_, p)` where `p.root ∈ Γ_outer`: `linear_moves.insert(p)`
- Nested `parallel`/`race`: union of child branch summaries (since the outer branch holds all child accesses until join).
- `impersonate` block (`TEN-PAR-1`, `Doc 18`): outer `var` bindings from `'t_outer` are additionally flagged non-assignable with any value containing `'t_imp`.

#### Cross-Branch Race Matrix (Checked for Every Pair $1 \le r < s \le k$)

For every pair of distinct branches $(b_r, b_s)$ with summaries $(S_r, S_s)$ under path facts $\Phi_{\text{entry}}$ at the `parallel`/`race` fork point:

| Branch $b_r$ Access | Branch $b_s$ Access | Condition for Legality | Diagnostic on Violation |
| :--- | :--- | :--- | :--- |
| `p ∈ S_r.reads` | `q ∈ S_s.reads` | **Always Legal** (read-read sharing via `&T` / `CowArc` clone; requires `T: Sync` in `Rust-0`) | None |
| `p ∈ S_r.writes` | `q ∈ S_s.writes` | `alias_rel(p, q, Φ_entry) == Disjoint` | **`E-MVS-PARALLEL-VAR-RACE`** (Write–Write race) |
| `p ∈ S_r.writes` | `q ∈ S_s.reads` | `alias_rel(p, q, Φ_entry) == Disjoint` | **`E-MVS-PARALLEL-VAR-RACE`** (Write–Read race) |
| `p ∈ S_r.reads` | `q ∈ S_s.writes` | `alias_rel(p, q, Φ_entry) == Disjoint` | **`E-MVS-PARALLEL-VAR-RACE`** (Read–Write race) |
| `p ∈ S_r.linear_moves` | `q ∈ (S_s.reads ∪ S_s.writes ∪ S_s.linear_moves)` | `alias_rel(p, q, Φ_entry) == Disjoint` | **`E-MEM-LINEAR-SPLIT`** (or **`E-STATE-STALE-CONSUMED`** if `StaleView<D<S>>`) |

**Key Ergonomic Win:** Two `parallel` branches mutating **disjoint struct fields** (`var state.left` vs `var state.right`) or **SMT-proven disjoint slice slices/indices** (`var xs[i]` vs `var xs[j]` under `i != j`) satisfy `alias_rel == Disjoint` and lower cleanly via pre-fork field borrowing or `split_at_mut` into `std::thread::scope` / `tokio::join!` without a single `Arc<Mutex<...>>` or `unsafe` block!

---

### 1.5 Exact SMT-Backed `split_at_mut` Disjoint-Index Discharge (`P4.1` -> `T_c`)

When `alias_rel` encounters `(Index(i), Index(j))` on a common base place `base` (of type `Slice<T>`, `Vec<T>`, `BoundedVec<T, N>`, or `[T; N]`), `prove_index_disjoint(i, j, Φ)` executes a **3-tier deterministic discharge cascade** (never invoking the SMT solver when a fast-path suffices):

#### Tier 1 — Syntactic & Constant Fast-Path ($O(1)$, `< 1 µs`)
1. Both `i = Const(c1)` and `j = Const(c2)` with `c1 != c2` $\implies$ `Disjoint(Proof::ConstNeq(c1, c2))`.
2. Literal fact `(i != j)`, `(j != i)`, `(i < j)`, or `(j < i)` is directly present in the dominating path-fact set $\Phi$ (e.g., from `if i != j`, `if i < j`, `when i != j`) $\implies$ `Disjoint(Proof::PathFact(fact_id))`.
3. Affine offset identity: `j == i + k` or `i == j + k` for non-zero constant $k \neq 0$ (within checked non-wrapping `UInt`/`Int` arithmetic) $\implies$ `Disjoint(Proof::AffineOffset(k))`.

#### Tier 2 — Bounded `QF_LIA` SMT Discharge (`R6` Deterministic Budget)
If Tier 1 is inconclusive, `P4.1` encodes the slice of $\Phi$ relevant to `free_vars(i) ∪ free_vars(j)` (via cone-of-influence backward slice over SSA definitions) into quantifier-free linear integer arithmetic (`QF_LIA`):
- **Goal:** Check satisfiability of $\text{Encode}(\Phi_{\text{slice}}) \land (i = j)$ under the strict deterministic `R6` resource limit (`rlimit = 100_000` ticks, zero wall-clock nondeterminism, fixed random seed `0`).
- **Outcomes:**
  - `UNSAT` $\implies$ `Disjoint(Proof::SmtQfLia { witness_hash })` (proven $i \neq j$ on all reachable executions).
  - `SAT(model)` $\implies$ `MayAlias` $\implies$ emit **`E-MVS-ALIAS-INDEX`** with the concrete counterexample values (e.g., *"possible alias when `i = 0, j = 0`"*).
  - `UNKNOWN` / `RLIMIT` $\implies$ `MayAlias` $\implies$ emit **`E-MVS-ALIAS-INDEX`** (never silently unsound, never falls back to `unsafe`, never leaks `rustc` `E0499`).

#### Tier 3 — Explicit Runtime Opt-In (Never Silent)
If the user cannot or does not want to prove $i \neq j$ statically, Gift provides the total stdlib API `std.coll.disjoint_pair_mut(var xs, i, j) -> Option<(var T, var T)>` (or `split_at_mut` returning `Unit ! CollErr`), which performs an explicit runtime `i == j` check. Automatic `E-MVS-ALIAS-INDEX` never silently inserts a panicking check.

---

## 2. Perceus-Style Static `CowArc` Reuse & `W-MEM-COW-QUADRATIC` Detector (`P4.3`–`P4.4`)

In Zone A (`core_m0`), `CowArc<T>` is **banned** (`MEM-I4`, zero heap allocation). In Zone B/C, `CowArc<T>` backs shared immutable values (`List<T>`, `Map<K, V>`, `Text`, `Bytes`, large persistent records) so MVS-2A value-copying is $O(1)$ pointer-copy on read and copy-on-write on mutation. Without static optimization, naive `CowArc` incurs two performance hazards:
1. Redundant atomic refcount increments/decrements and `Arc::make_mut` checks on **uniquely owned** values.
2. Hidden **$O(N^2)$ cloning cliffs** when a loop both shares and mutates the same `CowArc`.

### 2.1 Static Uniqueness & Reference-Count Abstract Domain ($\mathcal{U}$)

`P4.3` runs a forward flow-sensitive dataflow analysis over the `L1-MemIR` CFG assigning each `CowArc`-backed `SsaId` an abstract uniqueness state in the 4-element lattice $\mathcal{U}$:

```text
                Top            (Unknown aliasing / escaped across opaque FFI or closure)
               /   \
          Shared   Unique      (Shared: strong_count may be >= 2; Unique: proven strong_count == 1)
               \   /
                Bot            (Unreachable / dead)
```

With join $\sqcup$: `Unique ⊔ Shared = Shared`, `Shared ⊔ Top = Top`, `Unique ⊔ Top = Top`, `Bot ⊔ x = x`.

#### Exact Abstract Transfer Functions (`transfer_rc`)

Let $\sigma: \text{SsaId} \to \mathcal{U}$ be the abstract uniqueness map at program point $\ell$, and let `live_after(ℓ)` be the backward liveness set computed in `P4.2`:

| `L1-MemIR` Statement | Pre-Condition / Analysis | Post-State Update $\sigma'$ | Lowering Effect |
| :--- | :--- | :--- | :--- |
| `s = CowNew(val)` | Fresh allocation | $\sigma'[s] = \text{Unique}$ | Direct `CowArc::new(val)` (or unboxed `T` if `s` never transitions to `Shared`) |
| `s2 = LastUseMove(s1)` | `s1 ∉ live_after(ℓ)` | $\sigma'[s_2] = \sigma[s_1]$; $\sigma'[s_1] = \text{Bot}$ | Zero refcount bump (`std::mem::move`) |
| `s2 = CowClone(s1)` | `s1 ∈ live_after(ℓ)` | $\sigma'[s_1] = \text{Shared}$; $\sigma'[s_2] = \text{Shared}$ | `CowArc::clone(&s1)` ($O(1)$ atomic inc) |
| `m = CowMakeMut(s)` | $\sigma[s] == \text{Unique}$ | $\sigma'[s] = \text{Unique}$ | **Elides clone branch:** lowers to `CowArc::get_mut_unique(&mut s)` (or direct `&mut s` if unboxed) — zero clone, zero `Arc::make_mut` slow path |
| `m = CowMakeMut(s)` | $\sigma[s] \in \{\text{Shared}, \text{Top}\}$ | $\sigma'[s] = \text{Unique}$ *(after detach!)* | Lowers to `CowArc::make_mut(&mut s)`: mutates in-place if runtime `rc == 1`, clones once if `rc > 1`; **post-mutation `s` is guaranteed `Unique`!** |
| `StoreIntoContainer(c, s)` | `s ∈ live_after(ℓ)` | $\sigma'[s] = \text{Shared}$ | Marks `s` as shared with container `c` |
| `StoreIntoContainer(c, LastUseMove(s))` | `s ∉ live_after(ℓ)` | $\sigma'[s] = \text{Bot}$ | Moves `s` into `c` without bumping refcount |
| `Call(f, Borrow(s))` | Non-escaping `&T` borrow | $\sigma'[s]$ unchanged | Borrowing `&T` does **not** increment refcount or taint `Unique` |
| `Call(f, CowArc(s))` | By-value non-last-use | $\sigma'[s] = \text{Shared}$ | Callee receives a clone; caller's `s` becomes `Shared` |
| `Phi(s_1, ..., s_k)` | CFG merge | $\sigma'[s] = \bigsqcup_i \sigma[s_i]$ | Conservative join at control-flow merges |

#### Unboxed-Unique Elision Optimization
If a local `s: CowArc<T>` starts as `Unique` (`CowNew`) and **never** reaches `Shared` or `Top` at any program point in the function (and never escapes as a `CowArc<T>` return/parameter), `P4.3` **unboxes** `s` completely from `CowArc<T>` to plain stack/owned `T` — eliminating the `Arc` heap allocation and atomic counter entirely!

---

### 2.2 Pre-Loop `CowMakeMut` Hoisting vs. `W-MEM-COW-QUADRATIC` Detector

Consider a natural loop $L = (H, B_L, E_{\text{back}})$ identified by dominator back-edges $u \to h$ ($h \in H$, $h \text{ dom } u$), with preheader $P_L$:

#### Case A — Pre-Loop Aliasing (Safe & Automatically Hoisted)
```gift
let snapshot = acc          // acc becomes Shared BEFORE loop
for x in items {
  acc.push(x)               // Mutates acc inside loop, NEVER re-shares acc inside loop
}
```
1. At loop header $h$ on iteration 1: $\sigma_{\text{entry}}[\text{acc}] = \text{Shared}$.
2. Inside $B_L$, `acc` is mutated by `CowMakeMut(acc)` (setting $\sigma[\text{acc}] = \text{Unique}$), and **no statement in $B_L$ transitions `acc` back to `Shared` or `Top`**.
3. Therefore, on every back-edge $u \to h$: $\sigma_{\text{back}}[\text{acc}] = \text{Unique}$.
4. **Loop-Hoisting Transformation:** `P4.3` inserts `CowMakeMut(acc, loop_hoisted = true)` in the loop preheader $P_L$ (detaching once in $O(N)$ before the loop starts, if the loop executes at least once) and runs the entire loop body on a proven-unique `&mut` with **zero per-iteration refcount checks** and **zero warning**.

#### Case B — In-Loop Re-Aliasing ($O(N^2)$ Quadratic Cliff -> `W-MEM-COW-QUADRATIC`)
```gift
var history: Vec<Vec<Int>> = []
var acc: Vec<Int> = []
for x in items {
  history.push(acc)         // Site S_share: CowClone(acc) -> σ[acc] = Shared
  acc.push(x)               // Site S_mut:   CowMakeMut(acc) while σ[acc] == Shared!
}
```

#### Exact Dataflow Algorithm: `detect_cow_quadratic(fn_cfg)`

```text
fn detect_cow_quadratic(cfg: MemFn, σ_in: Map<BlockId, Map<SsaId, Uniq>>):
  let loops = compute_natural_loops(cfg)  // Sorted deterministically by header BlockId

  for L in loops:
    // Collect all CowArc-backed places mutated inside L
    let mutated_in_L = { (bb, stmt_idx, p) | bb ∈ L.blocks, stmt is CowMakeMut(p) }

    // Collect all sites inside L that transition a place p to Shared/Top
    let shared_in_L  = { (bb, stmt_idx, p) | bb ∈ L.blocks,
                         stmt ∈ { CowClone(p), StoreIntoContainer(_, p), EscapeClosure(p) } }

    for (bb_m, idx_m, p) in mutated_in_L:
      // Check if ANY sharing site S_share in L can reach (bb_m, idx_m) within L
      // (either intra-iteration: S_share ->* S_mut, OR loop-carried: S_share ->* backedge -> h ->* S_mut)
      let reaching_shares = [
        (bb_s, idx_s) | (bb_s, idx_s, q) ∈ shared_in_L,
                        alias_rel(p, q, Φ(bb_m)) != Disjoint,
                        reaches_within_loop(L, (bb_s, idx_s), (bb_m, idx_m))
      ]

      if !reaching_shares.is_empty():
        // Confirm σ at (bb_m, idx_m) is Shared or Top on the loop-carried fixed point
        assert(σ_at(bb_m, idx_m)[p.root] ∈ { Shared, Top })

        let severity = if cfg.zone == ZoneA || cfg.in_place || cfg.no_alloc || flags.strict {
          Severity::Error        // Hard compile error in Zone A / in_place / no_alloc / --strict
        } else {
          Severity::Warning      // W-MEM-COW-QUADRATIC in default Zone B/C
        }

        emit_diagnostic(
          code:            "W-MEM-COW-QUADRATIC",
          severity:        severity,
          primary_span:    span_of(bb_m, idx_m),       // The CowMakeMut site
          secondary_spans: reaching_shares.map(span_of), // Exact aliasing site(s)
          help:            "Loop both shares and mutates `CowArc`-backed place `" + name(p)
                           + "`, causing O(N^2) cloning. Use an immutable view, mutate `var` in-place, "
                           + "or make the snapshot explicit via `.clone()` outside the hot path."
        )
```

**Precision Guarantee:**
- **Zero False Positives on Pre-Loop Sharing:** Because `reaching_shares` only considers sharing sites inside `L.blocks`, Case A (`let snap = acc; for x in items { acc.push(x) }`) has `reaching_shares == []` and is hoisted cleanly.
- **Zero False Negatives on Loop-Carried Sharing:** Even when `acc.push(x)` appears *before* `history.push(acc)` in the loop body, `reaches_within_loop` follows the back-edge `u -> h` from `history.push(acc)` in iteration $k$ to `acc.push(x)` in iteration $k+1$, catching the $O(N^2)$ cliff with 100% precision.

---

### 2.3 Dominator-Scoped Perceus-Lite Exact-Layout Reuse (`P4.4`)

`P4.4` implements **Perceus-Lite** (`ADR-022`, `Doc 46` §2.4): deterministic, same-layout in-place memory reuse for recursive `Box<T>` / `CowArc<T>` algebraic types (e.g., functional tree updates, AST/ledger transforms) **without** speculative heap-size guessing or unbounded cross-function reuse tokens.

#### Exact Applicability Preconditions (All 5 Must Hold)
A dead heap value `src: Box<T>` (or `CowArc<T>`) dropped at statement $\ell_d$ and a newly constructed value `dst = HeapAlloc(Ctor(v, fields))` at statement $\ell_a$ are paired into `ReuseToken` + `PerceusReuse` iff:
1. **Strict Dominance:** $\ell_d$ strictly dominates $\ell_a$ ($\ell_d \text{ sdom } \ell_a$) within the same function (no cross-function token ABI pollution).
2. **Exact Layout Equality:** $\text{Layout}(T_{\text{src}}) = (\text{size}, \text{align}) = \text{Layout}(T_{\text{dst}})$ (verified statically via `P4` layout table; zero size mismatch).
3. **Proven Uniqueness:** $\sigma[\text{src}] = \text{Unique}$ (for `Box<T>`, always `Unique` on `LastUseMove`; for `CowArc<T>`, requires `Unique` or runtime `Arc::try_unwrap` branch when `!no_alloc`).
4. **Barrier-Free Path:** No intervening path from $\ell_d$ to $\ell_a$ contains a `CpsYield`, `PinSyncLease`, `RaiseErr` (without cleanup), or `CancelUnwind` that could leak or observe the uninitialized reuse slot.
5. **`no_alloc` Soundness:** Under `no_alloc`, `PerceusReuse` is permitted **only** when uniqueness is statically proven (`Box<T>` last-use move or `Unique` `CowArc<T>`), so the malloc fallback branch is dead and never emitted (`MEM-I4`).

#### Lowering Pattern
```text
// Before P4.4:
  _s1 = DerefBox(_s0)              // extract fields of Node(l, val, r)
  Drop(_s0)                        // free Box<Node>
  _s5 = HeapAlloc(Node(_s2, _s3, _s4))

// After P4.4 (Perceus-Lite):
  _tok = DropReuse(_s0)            // extract fields, retain Box<Node> allocation in-place
  _s5  = PerceusReuse(_tok, Node, [_s2, _s3, _s4])  // overwrite payload in-place via safe `*box_val = Node(...)`
```
Notice the elegance for `#![forbid(unsafe_code)]`: for `Box<T>` of the exact same type `T` (e.g., enum variant rewrite `Tree::Node { .. } -> Tree::Node { .. }`), Rust-0 emits **100% safe `*__reuse_box = Tree::Node { .. };`**, which LLVM compiles to zero-allocation in-place overwrite with zero `unsafe`!

---

## 3. Exact `T_a`–`T_e` Rust-0 Transforms & Guaranteed `rustc` NLL Acceptance Proof (`P4.5` -> `P7`)

Every `L1-MemIR` function verified by `gift-memir/verify` (`MEM-I1..I8`) passes through five orthogonal, compositional lowering transforms $T_e \circ T_d \circ T_c \circ T_b \circ T_a$ during `P4.5` -> `P7` emission. Together, they eliminate **all 5 real `rustc` borrow-checker traps** (`topics/gift_codegen_borrow_locks`) and prove 100% Polonius-free NLL acceptance.

### 3.1 Transform `T_a`: Temporary Materialization, Zero Shadowing & Two-Phase `DecisionTree`

`T_a` eliminates every implicit Rust temporary lifetime extension, variable shadowing hazard, partial-move trap, and NLL Case #3 conditional-borrow-return trap.

| Sub-Rule | Input `L1-MemIR` Pattern | Emitted `Rust-0` Pattern | `rustc` Trap Killed |
| :--- | :--- | :--- | :--- |
| **`T_a.1` (Unique SSA Naming)** | Every `SsaId(k)` | `let _s{k}: T = ...;` (or `let mut _s{k}: T = ...;`). Identifiers `_s0, _s1, ...` are globally unique per function; **zero `let` shadowing**. | `E0382`, `E0597` (shadowed drop order) |
| **`T_a.2` (Zero Scrutinee Temp Extension)** | `SwitchTag` / `SwitchInt` on expression $e$ | Bind scrutinee to `_s_scrut` **before** `match`: `let _s_scrut = ...; match &_s_scrut { ... }`. Never `match expr { ... }`. | `E0597`, `E0505` (dropck scrutinee extension) |
| **`T_a.3` (Two-Phase `DecisionTree`)** | Pattern match with guards / nested `Box<T>` | **Phase 1 (Test/Guard):** All `SwitchTag`, `SwitchInt`, `DerefBox`, `Guard` nodes borrow strictly via `&T` (`match &_s_scrut`). Failed guards backtrack with `_s_scrut` 100% intact. **Phase 2 (Atomic Leaf Commit):** After guard borrows end, `Leaf` emits one atomic destructure `let S { f0: _s2, f1: _s3, .. } = _s_scrut;` (unboxing `Box` once via `let _s_u = *_s_box;`). | `E0382`, `E0505`, `E0507`, `E0509` (partial moves) |
| **`T_a.4` (End-Borrow-Before-Move Block)** | Returning `(val, root)` where `val` derives from `CowMakeMut(root)` or `&mut root` | Wrap mutation in a lexical block: `let _s_val = { let _s_m = CowArc::make_mut(&mut _s_root); ... }; (_s_val, _s_root)`. | `E0505`, `E0515` (move while borrowed / local borrow escape) |
| **`T_a.5` (Polonius-Free Case #3 Guard)** | Map lookup-or-insert or conditional `&mut` return | Lower map lookup-or-insert to `match map.entry(k) { Entry::Occupied(e) => ..., Entry::Vacant(e) => ... }` or key-check + terminal borrow. `gift-memir/verify` rejects unlowerable NLL Case #3 patterns at `P4.5` (`E-MVS-CONDITIONAL-BORROW-RETURN`). | `E0499`, `E0502` (Polonius Case #3) |

---

### 3.2 Transform `T_b`: Argument Evaluation Order for `var` Places & Explicit Re-Borrowing

`T_b` eliminates Rust's fragile two-phase borrow autoref rules (which break on UFCS calls like `Vec::push(&mut v, v.len())`, `CowArc::make_mut(&mut v).push(v.len())`, and nested `&mut` calls) and closure-environment capture bugs.

#### Rule `T_b.1` — Strict Value-First ANF Hoisting
For any call `f(arg_0, ..., arg_{m-1})` mixing `var` places (`MutBorrow`) and value expressions (`CopyVal` / `Borrow` / `Own`):
1. **Step 1 (Evaluate Value Args First):** Emit `let _s_arg_j = <eval(arg_j)>;` in strict left-to-right source order for every non-`MutBorrow` argument $j$ (including nested mutating calls like `list.push(list.pop())` where `list.pop()` completes and ends its `&mut list` borrow *before* the outer `&mut list` begins!).
2. **Step 2 (Acquire Disjoint `&mut` Borrows):** Only *after* all value arguments are materialized into `_s_arg_j` (and any nested borrows have ended), acquire `&mut <place_i>` (or `CowArc::make_mut(&mut <place_i>)`) for each `var` argument $i$.
3. **Step 3 (Invoke Callee):** Emit `f(&mut _p_0, ..., _s_arg_j, ...);`.

*Example (`xs.push(xs.len())`):*
```rust
// Emitted Rust-0 (100% immune to E0502):
let _s1: usize = _s0.len();          // CopyVal hoisted BEFORE &mut _s0
Vec::push(&mut _s0, _s1);            // Disjoint borrow interval
```

#### Rule `T_b.2` — Mandatory Explicit Re-Borrow (`Reborrow`)
Whenever a local `_s_ref: &mut T` (or `&T`) is passed to a call or generic function and `_s_ref` is **still live** after the call (`_s_ref ∈ live_after(ℓ)`):
- `T_b` **always** emits `&mut *_s_ref` (or `&*_s_ref`) instead of bare `_s_ref`.
- This prevents Rust from **moving** `&mut T` into a generic parameter `U` (`E0382`).

#### Rule `T_b.3` — Materialize-at-Use `CirClosureEnv`
For monomorphized higher-order functions (`Doc 49`, `topics/gift_codegen_borrow_locks` #4):
- `FnCopy` takes `env: &E`, `FnMut` takes `env: &mut E`, `FnOnce` takes `env: E` by value.
- A `MutBorrow`-capturing `CirClosureEnv` is **never hoisted** across a loop or outer statement that accesses a captured place; `T_b` materializes `let mut _s_env = __gift_env_... { x: &mut _s_x };` directly at the call site and drops `_s_env` immediately after the call.
- Invoking an outer `FnOnce` env inside a loop is rejected at `P4.5` (`E-MVS-VAR-ESCAPE` / `E_FN_ONCE_IN_LOOP`).

---

### 3.3 Transform `T_c`: Zero-`unsafe` `split_at_mut` Disjoint Indexing

When `P4.1` attaches a `SplitRequirement` with a verified `DisjointProof` ($i \neq j$) to a call or `parallel` fork accessing `base[i]` and `base[j]`, `T_c` lowers it with **zero `unsafe`**:

#### Sub-Rule `T_c.1` — Fast Path for Small `Copy` Elements (`size_of::<T>() <= 64`)
If `T: Copy` and `size_of::<T>() <= 64` and the callee is synchronous (not a `parallel` fork):
- `T_c` may optionally emit **copy-in / copy-out**:
  ```rust
  let mut _s_v0: T = _s_base[_s_i];
  let mut _s_v1: T = _s_base[_s_j];
  callee(&mut _s_v0, &mut _s_v1);
  _s_base[_s_i] = _s_v0;
  _s_base[_s_j] = _s_v1;
  ```
- Zero slice-splitting overhead, zero `unsafe`, 100% semantically equivalent because $i \neq j$ is statically proven!

#### Sub-Rule `T_c.2` — General 2-Way `split_at_mut` (`__gift_disjoint_pair_mut`)
For non-`Copy`, large (`> 64B`), or `parallel`-forked elements, `T_c` calls the `#![forbid(unsafe_code)]` helper in `gift-core-axioms`:
```rust
#[inline(always)]
pub fn __gift_disjoint_pair_mut<T>(slice: &mut [T], i: usize, j: usize) -> (&mut T, &mut T) {
    if i < j {
        let (_left, _right) = slice.split_at_mut(j);
        (&mut _left[i], &mut _right[0])
    } else {
        // P4.1 statically proved i != j, so i > j here
        let (_left, _right) = slice.split_at_mut(i);
        (&mut _right[0], &mut _left[j])
    }
}
```
- **Bounds Safety:** `P2.5`/`P4.1` bounds checks guarantee `i < slice.len()` and `j < slice.len()` (or return `CoreErr::IndexOutOfBounds` prior to splitting).
- **Zero `unsafe`:** `core::slice::split_at_mut` is standard `#![no_std]` safe Rust.

#### Sub-Rule `T_c.3` — General $k$-Way ($k \ge 3$) Disjoint Indexing
For $k \ge 3$ pairwise-disjoint indices $(i_0, \dots, i_{k-1})$ on `slice`:
1. Sort the index-slot pairs `[(i_0, 0), ..., (i_{k-1}, k-1)]` into ascending index order `[(p_0, orig_0), ..., (p_{k-1}, orig_{k-1})]` using a fixed-size stack insertion sort ($k$ is compile-time constant, typically $k \le 8$).
2. Iteratively split `rem = slice` from left to right:
   - Track `offset = 0`.
   - For each `(p_r, orig_r)`: `let (_pre, _rest) = rem.split_at_mut(p_r - offset); let (_elem, _tail) = _rest.split_at_mut(1);`
   - Store `&mut _elem[0]` into output slot `orig_r`, set `offset = p_r + 1`, `rem = _tail`.
3. Every `split_at_mut` call is 100% safe `#![no_std]` Rust with zero heap allocation and zero `unsafe`.

#### Sub-Rule `T_c.4` — `std.mem.Arena<T>` Disjoint Slot Splitting
For `Arena<T>` (`Chunk<T, 64>` paged layout):
- If `key_1.chunk_idx != key_2.chunk_idx`: apply `T_c.2` to `arena.chunks.as_mut_slice()`.
- If `key_1.chunk_idx == key_2.chunk_idx` and `key_1.slot_idx != key_2.slot_idx`: `CowArc::make_mut` on that single chunk, then apply `T_c.2` to `chunk.slots.as_mut_slice()`.

---

### 3.4 Transform `T_d`: 1-Shot Linear Lease Consumption

`T_d` enforces exact-once consumption (`MEM-I3`) of all affine/linear handles across normal (`Ok`), error (`Fail` / `on_err`), and cancellation (`Cancel` / `CancelUnwind`) paths:

| Linear Resource | Acquisition (`L1-MemIR`) | Consumption (`Rust-0`) | Escape / Drop Guard |
| :--- | :--- | :--- | :--- |
| **`OneShotLease`** | Private-sealed token (`!Clone`, `!Copy`) | Passed by value (`_s_lease`) to terminal consumer (`commit`, `release`, `abort`) | `gift-memir/verify` checks `LiveLinearSet == ∅` at every `Return`, `RaiseErr`, `CancelUnwind` (`E-MEM-LINEAR-SPLIT` / `E-MEM-LINEAR-LEAK`). |
| **`SyncPinLease`** | `PinSyncLease(dst, src)` | Affine RAII guard dropped in LIFO order via `T_e` | `P4.5` forbids any `CpsYield`, `timeout`, or `race` while live (`MEM-I2`, `E-MEM-PIN-ACROSS-YIELD`). |
| **`AsyncDmaLease<T>`** | `TransferAsyncDma(dst, src)` | Owned buffer moved into L4 submission queue | On `timeout`/`CancelUnwind`, `Drop` posts non-blocking cancel to L4 and transfers ownership to L4's CQE table (zero UAF). |
| **`OneShotCont`** | Algebraic effect `handle` clause | Consumed once by `Resume(val)` or `Abort(k)` (`ADR-030`) | `P4.5` verifies every branch of `handle` consumes `k` exactly once. |
| **`StaleView<D<S>>`** | `DecayToStaleView` at `CpsYield` | Consumed once by `D.reenter<S>(stale)` (`ReenterVerify`) | `P4.1`/`P4.5` marks `stale` moved after `reenter`; second use rejected (`E-STATE-STALE-CONSUMED`). |

#### `on_err` / `ErrTrampoline` Linear Cleanup (`Doc 49`)
`gift-codegen-rust` **never** emits raw Rust `?` inside any function containing `on_err` handlers or live linear tokens. Instead, `T_d` lowers each lexical `try` scope to a labeled block `'__gift_try_N: { ... }` with explicit `match` arms that consume/drop every token in `LiveLinearSet` in LIFO order before `break '__gift_try_N Err(__gift_widen_...(__e))`.

---

### 3.5 Transform `T_e`: Deterministic LIFO Drop Ordering & Dropck Defeat

`T_e` makes every borrow termination and resource drop **explicit** in the emitted `Rust-0` AST, defeating Rust's lexical scope-exit dropck extension (`E0597`) and guaranteeing deterministic Saga/RAII teardown (`MEM-I5`):

1. **Explicit `EndBorrow` -> `core::mem::drop(_sN);`:**
   - For every `MemStmt::EndBorrow(_sN)` where `_sN` has a non-trivial `Drop` implementation (e.g., `SyncPinLease`, `MutexGuard`, `DbTxGuard`, `Entry` handle), `T_e` emits `core::mem::drop(_sN);` at the exact `L1-MemIR` program point immediately after `_sN`'s last use.
   - Because `core::mem::drop` consumes `_sN` by value before the enclosing block ends, `rustc` NLL terminates `_sN`'s loan at that exact statement rather than extending it to the closing `}` (killing `E0597` and `E0502`).
2. **Zero Custom `Drop` on User `type` Structs:**
   - User-defined Gift `type` records and enums **never** emit `impl Drop for ...` (all runtime resource handles are opaque sealed structs in `gift-runtime`). This structurally eliminates `E0509` (cannot move out of type implementing `Drop`) across all user pattern matches.
3. **Strict LIFO Teardown Across All 3 Exits (`Ok`, `Fail`, `Cancel`):**
   - On `Return`, `RaiseErr` (`'__gift_try_N`), and `CancelUnwind(SagaStepIdx)`, `T_e` emits `Drop` / `compensate` invocations in exact reverse order of acquisition: if resources $(r_1, r_2, \dots, r_k)$ were acquired in order, teardown executes $(r_k, \dots, r_2, r_1)$.

---

### 3.6 Formal Theorem & Proof: 100% Stable `rustc` NLL Acceptance

#### Theorem 1 (Polonius-Free `rustc` NLL Acceptance Guarantee)
> Let $P$ be any well-typed `L1-MemIR` program accepted by `gift-memir/verify` (satisfying invariants `MEM-I1` through `MEM-I8`). Let $R = \mathcal{E}(T_e \circ T_d \circ T_c \circ T_b \circ T_a(P))$ be the emitted `Rust-0` program. Then:
> 1. $R$ contains **zero** `unsafe` blocks, **zero** user-written lifetime annotations on surface types, and passes `#![forbid(unsafe_code)]`.
> 2. Stable `rustc` (1.90.0+) NLL borrow checking accepts $R$ with **zero** borrow-checker errors (`E0382`, `E0495`, `E0499`, `E0502`, `E0505`, `E0507`, `E0509`, `E0515`, `E0597`).

#### Proof
We map the `L1-MemIR` CFG $\mathcal{G} = (B, E)$ onto the `rustc` MIR CFG $\mathcal{G}_{\text{MIR}}$ generated for $R$, and verify the three conditions of the NLL region-inference fixed point (RFC 2094):

1. **Construction of NLL Loan Intervals ($\mathcal{L}$):**
   - Every `BorrowPlace(dst, p, mut)` and `Reborrow(dst, src, mut)` in `L1-MemIR` corresponds to a unique NLL loan $\lambda_k = (\text{point}_k, \text{kind}_k, p_k)$ bound to a unique non-shadowed local `_s{k}` (`T_a.1`).
   - By `MEM-I2` (Zero Escaping Borrows), no loan $\lambda_k$ escapes the function into a return value (except `view[T]` derived from a borrowed parameter `'a` with no Case #3 conditional return per `T_a.5`), nor crosses a `CpsYield` boundary (which persists only owned `GSP2` frame fields).
   - By `T_a.2` (zero scrutinee temporary extension) and `T_e.1` (explicit `core::mem::drop(_s{k})` at `EndBorrow`), the liveness set `live(_s{k})` in `rustc` MIR is **contained within** the `L1-MemIR` borrow interval $[d_k, e_k]$ from `BorrowPlace` to `EndBorrow`.
   - Because `T_a.5` rejects NLL Case #3 conditional-return patterns at `P4.5`, no loan $\lambda_k$ has an outlives constraint $\lambda_k : \text{'a}_{\text{ret}}$ on one branch that propagates back through a merge point into a sibling mutation branch. Therefore, the NLL region of every loan $\lambda_k$ is strictly bounded by $[d_k, e_k]$.

2. **Disjointness of Conflicting Loans in $\mathcal{G}_{\text{MIR}}$:**
   - Suppose two loans $\lambda_1$ (on $p_1$, at least one mutable) and $\lambda_2$ (on $p_2$) are simultaneously live at some MIR point $\ell \in [d_1, e_1] \cap [d_2, e_2]$.
   - By `MEM-I1` (Aliasing XOR Mutability) and `P4.1` `alias_rel(p_1, p_2, Φ) == Disjoint`, one of three cases holds:
     - *Case 1 (Distinct roots):* $p_1.\text{root} \neq p_2.\text{root}$ $\implies$ distinct MIR locals `_s{r1} != _s{r2}`, trivially accepted by `rustc` NLL.
     - *Case 2 (Divergent fields / variants):* $p_1$ and $p_2$ diverge at `Field(f1) != Field(f2)` or `Downcast(v1) != Downcast(v2)` $\implies$ `rustc` MIR field-level borrow splitting accepts disjoint fields natively.
     - *Case 3 (Proven disjoint indices):* `T_c` rewrote the access into either `Copy` copy-in/copy-out (`T_c.1`, distinct stack locals) or safe `core::slice::split_at_mut` (`T_c.2`/`T_c.3`), which produces two independent `&mut T` references whose lifetimes derive from non-overlapping slice halves, accepted natively by `rustc` NLL with zero `unsafe`.

3. **Exhaustive Refutation of All 9 `rustc` Borrow-Checker Errors:**

| `rustc` Code | Failure Mode | Exact Structural Elimination in `L1-MemIR` + `T_a`–`T_e` |
| :--- | :--- | :--- |
| **`E0382`** | Use of moved value | `P4.2` only emits `LastUseMove` when `s ∉ live_after(ℓ)`; `T_b.2` emits explicit `&mut *_sN` on every non-last-use call; `T_a.3` defers leaf moves until after guards; `T_b.3` bans `FnOnce` in loops. |
| **`E0495`** | Lifetime inference conflict | Zero surface lifetimes; `T_b.3` materializes `FnMut` `CirClosureEnv` at call site and never returns capture-tied borrows (`E_FN_MUT_ESCAPES_CAPTURE_BORROW`). |
| **`E0499`** | Double `&mut` borrow | `P4.1` `E-MVS-SELF-ALIAS` + `MEM-I1` + `T_b.1` (Value-First ANF hoisting) + `T_c` (`split_at_mut`) + `T_a.5` (Polonius Case #3 ban). |
| **`E0502`** | Simultaneous `&mut` + `&` borrow | `P4.1` Write–Read exclusivity + `T_b.1` (`Copy` scalar pre-evaluation before `&mut`) + `T_a.3` (guard `&T` ends before leaf commit). |
| **`E0505`** | Move out of borrowed value | `T_a.4` closes `CowMakeMut`/`&mut` inside lexical block before moving root; `T_a.3` ends `&T` match borrows before atomic leaf destructure; `T_e.1` drops borrow handles before move. |
| **`E0507`** | Move out of behind `&T` | `T_a.3` only destructures by value on `Own` scrutinees; `Borrow`/`CowArc` scrutinees copy `CopyVal` fields or `CowArc::clone` non-`Copy` fields. |
| **`E0509`** | Move out of `Drop` struct | `T_e.2` guarantees user Gift `type` structs never implement `Drop`; runtime `Drop` handles are opaque and never destructured. |
| **`E0515`** | Return reference to local | `MEM-I2` (`E_BORROW_ESCAPES_LOCAL`) restricts returned borrows strictly to borrowed parameter `'a`; `T_a.4` returns owned values from local `CowMakeMut`. |
| **`E0597`** | Borrowed value does not live long enough | `T_a.1` (zero shadowing), `T_a.2` (zero scrutinee temporary extension), `T_e.1` (explicit `core::mem::drop` at `EndBorrow` defeating dropck scope extension). |

Since every loan interval is bounded, disjoint, and free of all 9 MIR borrow-check failure modes, `rustc` NLL accepts $R$ unconditionally. $\blacksquare$

---

## 4. Bit-Exact Reproducible `Rust-0` Emission (`gift-codegen-rust`, `P7`)

`gift-codegen-rust` (`P7`) guarantees that compiling the same Gift workspace with the same `gift.lock v2` produces **byte-for-byte identical `.rs` files, `GFTSPAN2` tables, and native binaries** across Linux, macOS, and Windows (`gift build --verify-repro`).

### 4.1 Deterministic `BTreeMap` Ordering Specification

Workspace-wide `clippy::disallowed_types` bans `std::collections::HashMap` and `std::collections::HashSet` across `gift-memir` and `gift-codegen-rust`. Every collection emitted by `P7` is canonically sorted in a `BTreeMap` / `BTreeSet` by the exact keys below:

| Emitted Construct | Canonical Sort Key (`Ord`) | Tie-Breaker |
| :--- | :--- | :--- |
| **Workspace Crates** | Fixed topological list: `["core_m0", "dist_m2", "app_host"]` | Fixed |
| **Modules (`mod ...;`)** | Lexicographic `CanonicalModPath` (UTF-8 byte order) | Unique |
| **Imports (`use ...;`)** | Lexicographic `(CrateName, CanonicalPath)` | Deduplicated in `BTreeSet` |
| **Type & Design Structs** | `(ZoneTag, CanonicalDefPath)` | Unique |
| **Struct Fields** | **Declaration / `#N` wire-tag order** (for `design` / wire structs, sorted by explicit `#N` or declaration order; never hash-ordered) | Field index `FieldIdx` |
| **Enum Variants** | Canonical `VariantIdx` (declaration order; for ACI error unions `__GiftErrU_*`, lexicographic `CanonicalTypePath`) | Unique |
| **Monomorphized Functions** | Lexicographic `MangledSymbol` (`__gift_m_<blake3_8>_...`) | Auto-widened 128-bit hash on collision |
| **Coherent Effect Handlers** | Lexicographic `(EffectPath, SortedTypeArgs)` | Unique by Ordered Covered-Type rule |
| **CPS Frame Variants (`GSP2`)** | Monotonic `state_idx: u32` (`0..S-1`); frame fields sorted by `(SsaId, CanonicalName)` | Unique |
| **Basic Blocks (`__bb`)** | Reverse Post-Order (RPO) `BlockId(u32)` from entry block `0` | Deterministic DFS edge order |

#### Formatting & Hygiene Laws
- **Canonical Pretty-Printer (`Rust0Writer`):** Fixed 4-space indentation, `\n` (LF) line endings on all OSes, single trailing `\n`, zero trailing whitespace, zero host timestamps, zero absolute host filesystem paths, zero compiler version strings in `.rs` headers.
- **Keyword Escaping:** Rust reserved keywords (`match`, `type`, `ref`, `in`, `mod`, `async`, `await`, `dyn`, `try`, `gen`, etc.) are escaped with the deterministic prefix `_g_<ident>` (never raw `r#` identifiers) so emitted `Rust-0` is 100% edition-neutral and trivially parseable by Wall 2 `syn`.

---

### 4.2 Canonical Mangling (`__gift_m_<blake3_8>`)

All generated module namespaces and monomorphized items use **span-free, prefix-free domain-separated BLAKE3** hashing (excluding file paths, line/column numbers, and comments per Law D2):

#### Mangling Grammar & Domain Tags

| Symbol Kind | Domain Tag (UTF-8 + `\0`) | Hash Input (Canonical `GFCBOR1` Bytes) | Emitted Identifier |
| :--- | :--- | :--- | :--- |
| **Module Namespace** | `GIFT:MANGLE:MOD:V1\0` | `(pkg_name, pkg_semver, canonical_mod_path)` | `__gift_m_<blake3_8>` |
| **Monomorphized Function** | `GIFT:MANGLE:FN:V1\0` | `MonoKey { def, type_args, zone, cps_mode, ev_shape, mem_contract }` | `__gift_m_<blake3_8>::__gift_fn_<base>_<blake3_8>` |
| **Closure Environment** | `GIFT:MANGLE:ENV:V1\0` | `(enclosing_mono_key, closure_ordinal, sorted_capture_types)` | `__gift_m_<blake3_8>::__gift_env_<blake3_8>` |
| **ACI Error Union** | `GIFT:MANGLE:ERRU:V1\0` | `BTreeSet<CanonicalTypePath>` (flattened, sorted) | `__GiftErrU_<blake3_8>` |
| **Coherent Effect Handler** | `GIFT:MANGLE:COH:V1\0` | `(effect_path, concrete_type_args, op_name)` | `__gift_m_<blake3_8>::__gift_coh_<blake3_8>` |
| **CPS Frame Enum (`GSP2`)** | `GIFT:MANGLE:CPS:V1\0` | `(fn_mono_key, frame_schema_hash)` | `__gift_m_<blake3_8>::__GiftCps_<blake3_8>` |

Where `<blake3_8>` is the **first 8 bytes (16 lowercase hex characters)** of the 32-byte BLAKE3 digest.

#### Deterministic Collision Resolution
`P7` maintains `mangle_registry: BTreeMap<String, CanonicalKey>`. If two distinct `CanonicalKey`s ever collide on their 8-byte prefix (probability $< 2^{-64}$), `P7` deterministically widens **both** colliding symbols (sorted lexicographically by `CanonicalKey`) to 16 bytes (32 lowercase hex characters: `<blake3_16>`), preserving 100% determinism regardless of compilation order.

---

### 4.3 `GFTSPAN2` Byte-Offset Table Emission (`target/gift_spans.bin` / `<app>.gftspan2`)

During `Rust-0` emission, `Rust0Writer` maintains an exact **byte-offset cursor** (`rs_byte_offset: u32`) for each emitted `.rs` file. Whenever `Rust0Writer` emits a statement, expression, `CoreErr` constructor, `?` `break`, or `CpsYield` arm carrying a Gift `SpanId(u32)`, it records a `(rs_file_id, rs_byte_start, rs_byte_len) <-> (gift_file_id, gift_byte_start, gift_byte_len)` entry into the `GFTSPAN2` builder — **embedding zero `.gift` paths or comments in hardened `.rs` output**.

#### Exact `GFTSPAN2` Binary Layout (Little-Endian)

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ HEADER (64 bytes, fixed)                                                     │
│   [0..8]    magic          : [u8; 8]   = b"GFTSPAN2"                         │
│   [8..10]   format_ver     : u16       = 2                                   │
│   [10..12]  flags          : u16       (bit 0: HAS_ADDR_TABLE,               │
│                                         bit 1: HARDENED_RELEASE)             │
│   [12..16]  section_count  : u32       = 5 (or 6 with ADDR_TABLE)            │
│   [16..48]  build_id       : [u8; 32]  = BLAKE3("GIFT:SPAN:BUILD:V2\0"       │
│                                                 || workspace_merkle_root)    │
│   [48..64]  reserved       : [u8; 16]  = [0u8; 16]                           │
├──────────────────────────────────────────────────────────────────────────────┤
│ SECTION DIRECTORY (section_count × 24 bytes, sorted by section_tag)          │
│   • tag    : [u8; 8]   ("FILES\0\0\0", "SPANS\0\0\0", "LOCALS\0\0",          │
│                         "ERRCAT\0\0",  "SYMS\0\0\0\0", "ADDRS\0\0\0")        │
│   • offset : u64       (byte offset from start of file, 8-byte aligned)      │
│   • length : u64       (exact section byte length)                           │
├──────────────────────────────────────────────────────────────────────────────┤
│ SECTION 1: FILES\0\0\0  (Canonical BTreeMap-sorted source & Rust-0 files)    │
│   • file_count: u32                                                          │
│   • entries[file_count]:                                                     │
│       file_id: u32, kind: u8 (0=GiftSrc, 1=Rust0Gen),                        │
│       rel_path_len: u16, rel_path_utf8: [u8], content_blake3: [u8; 32]       │
├──────────────────────────────────────────────────────────────────────────────┤
│ SECTION 2: SPANS\0\0\0  (Sorted by span_id: u32 for O(log N) binary search)  │
│   • span_count: u32                                                          │
│   • entries[span_count] (36 bytes fixed per entry):                          │
│       span_id         : u32   (key used in CoreErr { code, span, ctx })      │
│       gift_file_id    : u32   (index into FILES, kind=0)                     │
│       gift_byte_start : u32   (exact UTF-8 byte offset in .gift file)        │
│       gift_byte_len   : u32   (exact UTF-8 byte length in .gift file)        │
│       rs_file_id      : u32   (index into FILES, kind=1)                     │
│       rs_byte_start   : u32   (exact UTF-8 byte offset in emitted .rs file)  │
│       rs_byte_len     : u32   (exact UTF-8 byte length in emitted .rs file)  │
│       fn_sym_id       : u32   (index into SYMS: Gift fn & mangled Rust sym)  │
│       typestate_id    : u16   (active Design<S> StateId, or 0xFFFF if none)  │
│       span_flags      : u16   (bit 0: IS_TRY_BREAK, bit 1: IS_CPS_YIELD,     │
│                                bit 2: IS_ZONE_A,    bit 3: IS_SPEC_ASSERT)   │
├──────────────────────────────────────────────────────────────────────────────┤
│ SECTION 3: LOCALS\0\0   (DAP time-travel watch map: _sN -> Gift variable)    │
│   • local_count: u32                                                         │
│   • entries: (fn_sym_id: u32, ssa_id: u32, gift_name_str_off: u32,           │
│               type_str_off: u32, flags: u8 [bit0=is_secret, bit1=is_pii])    │
├──────────────────────────────────────────────────────────────────────────────┤
│ SECTION 4: ERRCAT\0\0   (Numeric err_code: u16 -> canonical Gift diag code)  │
├──────────────────────────────────────────────────────────────────────────────┤
│ SECTION 5: SYMS\0\0\0\0 (fn_sym_id -> Gift CanonicalPath + __gift_m_* name)  │
├──────────────────────────────────────────────────────────────────────────────┤
│ SECTION 6: ADDRS\0\0\0  (Optional: stripped PC-offset -> SpanId crash map)   │
├──────────────────────────────────────────────────────────────────────────────┤
│ TRAILER (32 bytes, fixed)                                                    │
│   BLAKE3("GIFT:GFTSPAN2:FILE:V1\0" || all_preceding_bytes)                   │
└──────────────────────────────────────────────────────────────────────────────┘
```

- **Zero-Leakage Guarantee:** `gift debug --replay` and `gift symbolicate` resolve `SpanId(u32)` in $O(\log N)$ via binary search over `SPANS\0\0\0`, and redact any local with `is_secret = 1` or `is_pii = 1` in `LOCALS\0\0` as `<Redacted:Secret<T>>` / `<Redacted:SealedPii<T>>`. Production binaries contain **only** the `u32` `SpanId`, never a single `.gift` or `.rs` string (`E-SEC-BINARY-META-LEAK` CI gate).

---

### 4.4 Zero-`unsafe` Structural Guarantee (`Rust-0` Subset)

Every crate generated by `gift-codegen-rust` (`core_m0`, `dist_m2`, `app_host`) is structurally constrained to the **`Rust-0`** grammar:

1. **Mandatory Crate Attributes:**
   ```rust
   #![forbid(unsafe_code)]
   #![deny(clippy::all)]
   #![allow(unused_variables, dead_code, non_snake_case, non_camel_case_types)]
   ```
   *(Plus `#![no_std]` on `core_m0`, with zero `extern crate alloc;`.)*
2. **Forbidden `Rust-0` Constructs (Never Emitted by `Rust0Writer`):**
   - `unsafe { ... }`, `unsafe fn`, `unsafe impl`, `unsafe trait`
   - Raw pointers (`*const T`, `*mut T`), `core::mem::transmute`, `MaybeUninit`
   - `extern "C"` blocks, inline `asm!`, `proc_macro` invocations, `build.rs` scripts
   - `std::collections::{HashMap, HashSet}`
   - User-defined `impl Drop`, implicit `DerefMut` coercion chains, or `#[allow(unsafe_code)]`
3. **End-to-End 4-Gate Verification Chain:**
   - **Gate 1 (`P4.5`):** `gift-memir/verify` checks `MEM-I1..I8` before emission.
   - **Gate 2 (`P7`):** `rustc 1.90.0` compiles `Rust-0` with `#![forbid(unsafe_code)]` and standard NLL (independent second safety wall catching any latent compiler bug).
   - **Gate 3 (`P8`):** Wall 2 `gift-verifier` (`{syn, sha2}`) parses `core_m0` directly and verifies its `GFC1 v2` proof certificate.
   - **Gate 4 (`CI / Release`):** `gift doctor --audit-binary` scans `.rodata`/`.symtab` (`E-SEC-BINARY-META-LEAK`), and `gift build --verify-repro` confirms bit-exact `BLAKE3` reproducibility across clean builds with `SOURCE_DATE_EPOCH=0`, `CARGO_INCREMENTAL=0`, and `codegen-units=1`.

---

## 5. Adversarial Edge-Case & Verification Matrix

| # | Adversarial Case | Phase | Exact Algorithm Outcome | Emitted Code / Diagnostic |
| :---: | :--- | :---: | :--- | :--- |
| **1** | `book.apply_fx_leg(var book, leg)` | `P4.1` (`P2.0` hook) | `alias_rel(book, book) == Alias` (Receiver duplication) | **`E-MVS-SELF-ALIAS`** (`MachineApplicable` fix) |
| **2** | `book.rebalance(var book.usd_nostro)` | `P4.1` | `book ≺ book.usd_nostro` $\implies$ `Alias` | **`E-MVS-SELF-ALIAS`** |
| **3** | `book.merge_snapshot(book)` (non-`Copy`) | `P4.1` | Write–Read `Alias` on non-`Copy` aggregate | **`E-MVS-SELF-ALIAS`** |
| **4** | `xs.push(xs.len())` (`UInt` is `Copy`) | `P4.1` + `T_b.1` | `Copy` scalar hoisted to `_s1 = xs.len()` before `&mut xs` | **Valid** (`Vec::push(&mut _s0, _s1)`) |
| **5** | `swap(var xs[i], var xs[j])` (unguarded) | `P4.1` | `QF_LIA` `SAT(i=0, j=0)` $\implies$ `MayAlias` | **`E-MVS-ALIAS-INDEX`** |
| **6** | `if i != j { swap(var xs[i], var xs[j]) }` | `P4.1` + `T_c.2` | Tier-1 `PathFact(i != j)` $\implies$ `Disjoint` | **Valid** (`__gift_disjoint_pair_mut`, zero `unsafe`) |
| **7** | `parallel { a.x = 1, a.y = 2 }` | `P4.1` | `Field(0) != Field(1)` $\implies$ `Disjoint` | **Valid** (disjoint field borrows) |
| **8** | `parallel { acc.push(1), log(acc) }` | `P4.1` | Write–Read `Alias` across `parallel` branches | **`E-MVS-PARALLEL-VAR-RACE`** |
| **9** | `let s = acc; for x in xs { acc.push(x) }` | `P4.3` | Pre-loop share, zero in-loop share $\implies$ hoisted | **Valid** (`CowMakeMut` hoisted to preheader) |
| **10** | `for x in xs { hist.push(acc); acc.push(x) }` | `P4.3` | Loop-carried share reaches `CowMakeMut` | **`W-MEM-COW-QUADRATIC`** (Error in Zone A/`--strict`) |
| **11** | `match opt_box { Some(b) when b.ok => consume(b), _ => use_again(opt_box) }` | `T_a.3` | Phase-1 `&T` guard; atomic `Leaf` destructure | **Valid** (zero `E0382`/`E0505`/`E0507`) |
| **12** | `if let Some(v) = map.get_mut(k) { return v }; map.insert(k, d)` | `T_a.5` | Lowered to `map.entry(k)` (or rejected if unlowerable) | **Valid** (`Entry` API, Polonius-free NLL) |
| **13** | `SyncPinLease` live across `CpsYield` | `T_d` (`MEM-I2`) | Borrow/pin crosses yield boundary | **`E-MEM-PIN-ACROSS-YIELD`** |
| **14** | `StaleView<Order<Paid>>` reentered twice | `P4.1` + `T_d` | Linear token consumed on first `reenter` | **`E-STATE-STALE-CONSUMED`** |
| **15** | Two modules with colliding 8-byte BLAKE3 | `P7` | `mangle_registry` detects collision, widens both to 16-byte | **Deterministic `__gift_m_<blake3_16>`** |

---

## 6. Cross-Reference Summary

- **Upstream IR Contract:** `46_FULL_STACK_IR_ARCHITECTURE_HIR_CIR_MEMIR_M0ANF.md` (§2.4 `L1-MemIR` `MEM-I1..I8`)
- **Surface Rules & Diagnostics:** `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md` (§1), `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (`E-MVS-*`, `E-MEM-*`, `W-MEM-COW-QUADRATIC`)
- **Monomorphization & CPS Lowering:** `49_LOWERING_MONOMORPHIZATION_EFFECT_EVIDENCE_AND_CPS_TRANSFORM.md` (`MonoKey`, `on_err`, `GSP2`)
- **Backend Strategy & Offline `GFTSPAN2`:** `47_BACKEND_STRATEGY_RUST0_VS_LLVM_CRANELIFT_C23_WASM.md` (§4.3)
