# 48. Incremental Compilation, Salsa 2022 Query Architecture, Fixed-Point Name Resolution (`P1.0`) & `GFI1 v2` Binary Interface

**Document ID:** `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md`  
**Milestone:** Milestone 37 — Pure Design Only (Zero Rust Implementation)  
**Target Scale:** 100+ Engineers · 1,000,000+ LOC Monorepos · Sub-50ms p95 LSP Responsiveness · Bit-Exact Reproducible CI  
**Authoritative Cross-References:**
- `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` (Filesystem-as-Module, 4-Tier Visibility, `GFI1 v2`, `gift.lock` v2)
- `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` (M36 Static Semantics, ACI `! E1 | E2` Normal Form, `CanonTag`, Return-First `-> T ! E with Eff`)
- `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md` (M36 `spec` Prelude, Evidence Lattice `Proven > Dst > Trust`, Wall 2 `{syn, sha2}`)
- `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (M36 Pass Ownership `P0.0`–`P8`, Orthogonal Diagnostic Constitution)
- `ADR_PART7_M36_GRAMMAR_AND_SEMANTIC_RULE_LOCKS.md` (M36 Naming Constitution, `UpperIdent`/`LowerIdent`, `NamedArg` Colon `:`)

**Constitutional Compliance Locks:**
- **Zero `@` Attributes (Law 4):** `TokenKind::At` permanently banned (`E-LEX-NO-AT`); all metadata uses canonical syntax, `gift.toml`, or `TriviaMap` doc comments.
- **Zero New Global Keywords (Law 6):** Strictly within the 30 frozen global reserved words; `pkg`, `workspace`, `opaque`, `coherent`, `const`, `old`, `sum`, `idempotent`, etc. are strictly contextual.
- **Zero Arbitrary Magic-Number Limits (Law 9):** Every operational bound is partitioned into immutable **Class 1** mathematical/physical laws or configurable **Class 2** `gift.toml [limits.*]` parameters.
- **Cryptographic Separation Law (`HC-03` / `HC-09`):** **SHA-256** exclusively inside Wall 2 TCB, `GFI1 v2` wire header, `GFC1 v2`, and `sysroot_sha256`; **BLAKE3** exclusively outside Wall 2 (`api_hash`, `impl_hash`, `gift.lock` v2 trees/budgets, `GFTSPAN2`, `GSP2`, `GFTPC001`), using prefix-free domain tags `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`.
- **Wire Naming Separation Law (`NC-04`):** `GFTSPAN2` denotes debug/span symbol tables **exclusively**; `GSP2` denotes `PersistedCps<S>` checkpoints **exclusively**.
- **Wall 2 TCB Hygiene (Law 12):** **+0 LOC** Wall 2 TCB impact (`gift-verifier` remains strictly `{syn, sha2}`, zero solver/search/I/O).

---

## 0. Executive Architecture & End-to-End Incremental Pipeline

Gift v1.0 treats **incrementality, determinism, and supply-chain isolation** as first-class compiler invariants rather than afterthoughts bolted onto a batch compiler. The entire frontend-to-verifier pipeline (`P0.0`–`P8`) is structured as a **pure, content-addressed Salsa 2022 query DAG** bridged across package boundaries by **`GFI1 v2` binary interface stubs** and governed at the build-graph level by **`gift.lock` v2**.

```text
  [VFS / Disk / gift.toml / gift.lock v2]
           │
           ├── HIGH Durability:   StdVfs (PkgId(0)), External GFI1 v2 Stubs
           ├── MEDIUM Durability: WorkspaceManifest, PackageManifest, EffectBudget, Limits, LockfileV2
           └── LOW Durability:    SourceFile (Rope), ModuleSlot (per-path zero-cascade)
                                        │
                    ┌───────────────────▼───────────────────┐
                    │ P0.0–P0.5: parse_file (LRU=128)       │
                    │            line_index (LRU=256)       │
                    └───────────────────┬───────────────────┘
                                        │
                    ┌───────────────────▼───────────────────┐
                    │ P1.0: module_api_skeleton             │───▶ [Hash 1: api_hash (BLAKE3)]
                    │       package_name_map (Fixed-Point)  │      ▲ Early Cutoff Firewall #1
                    │       resolve_module_names            │      │ (stops NameRes cascades)
                    └───────────────────┬───────────────────┘
                                        │
                    ┌───────────────────▼───────────────────┐
                    │ P1.5–P3.0: module_item_signatures     │───▶ [Hash 2: type_effect_hash (SHA-256)]
                    │            check_item_body (per-fn!)  │      + zone_seam_hash, schema_compat_hash
                    │            check_package_budgets      │      ▲ Early Cutoff Firewall #2
                    │            coherence_index_pkg        │      │ (stops Type/Effect/Zone cascades)
                    └─────────┬───────────────────┬─────────┘
                              │                   │
              ┌───────────────▼──────┐     ┌──────▼────────────────────┐
              │ P3.75: eval_const    │     │ P4: memir_item (per-fn!)  │───▶ [Hash 4: impl_hash (BLAKE3)]
              │ (gift-vm Role 4)     │     │     memir_module          │      + memir_contract_hash (SHA-256)
              └───────────────┬──────┘     └──────┬────────────────────┘      ▲ Early Cutoff Firewall #4
                              │                   │                           │ (isolates body edits to 1 fn)
                    ┌─────────▼───────────────────▼─────────┐
                    │ P5: module_causal_fragment (pure)     │
                    │ P6: module_spec_summary               │───▶ [Hash 3: spec_hash (SHA-256)]
                    │     tier1_verify_item (<5ms in-Salsa) │      ▲ Early Cutoff Firewall #3
                    │     extract_vc_smt2 ──▶ [SmtWorkerPool│      │ (stops SMT/Wall 2 cascades)
                    │                         out-of-Salsa] │
                    └───────────────────┬───────────────────┘
                                        │
                    ┌───────────────────▼───────────────────┐
                    │ P7: emit_gfi1_v2 / emit_gftspan2      │
                    │     emit_rust_module / emit_rust_pkg  │
                    │ P8: verify_wall2 ({syn, sha2} TCB)    │
                    └───────────────────────────────────────┘
```

### Core Engineering Guarantees Proven in This Specification

| Guarantee | Formal Statement | Mechanism |
| :--- | :--- | :--- |
| **Deterministic `P1.0` Convergence** | $\text{lfp}(F_P)$ exists, is unique, and terminates in $\le d_{\text{reexp}} + 1$ iterations independent of file order. | Monotone fixed-point operator over finite product lattice $L_P$ + Tarjan SCC cycle rejection (§1.5). |
| **Bit-Exact From-Scratch Equivalence** | $\forall S, \Delta.\; \text{incremental}(S, \Delta) \equiv_{\text{bit}} \text{clean\_build}(S')$ across all outputs. | Pure queries, span-erased canonical TLV hashing, `ModuleSlot` negative-lookup tracking, structural induction (§2.4). |
| **Sound 4-Hash Early Cutoff** | Editing a function body changes only `impl_hash`; 0 downstream modules or packages recompute. | 4-hash firewall (`api_hash`, `type_effect_hash` with canonical sorted ACI `! E1 \| E2`, `spec_hash`, `impl_hash`) (§2.3). |
| **Sub-50ms p95 LSP on 1M LOC** | Body edit $\approx 11.4\text{ ms}$ p95; signature edit (15 deps) $\approx 38.5\text{ ms}$ p95; file add/rename $\approx 14.2\text{ ms}$ p95. | `ModuleSlot` indirection, per-function body queries, LRU-bounded ASTs, out-of-Salsa `SmtWorkerPool`, `gift-vm` (§2.5). |
| **Zero-RCE Parallel Isolation** | Zero code execution during `lock`/`check`/`build`; monotonic transitive effect attenuation $B_{\text{eff}}(U \to V) \subseteq B_{\text{eff}}(U) \cap B_{\text{declared}}(U \to V)$. | `gift-pkg` Archive Guard, `gift.lock` v2 BLAKE3/SHA-256 pinning, Salsa-integrated `effect_budget_blake3`, Wall 2 `CoreM0CapTable` (§3). |

---

## 1. Deterministic Fixed-Point Name Resolution (`P1.0`)

`P1.0` transforms a package's parsed ASTs (`P0.5`) and its direct dependencies' `GFI1 v2` interface tables into a **total, deterministic, cycle-checked resolution map** assigning every identifier occurrence to a canonical `GlobalDefId`, a lexical local binding, a contextual `spec` prelude symbol, or an explicit poisoned error sentinel (`Res::Error`) that prevents downstream error cascades.

### 1.1 Filesystem-as-Module Bijection & Canonical Identity

Gift v1.0 has no `mod` keyword (7 irreducible top-level constructs: `use`, `type`, `effect`, `fn`, `handle`, `spec`, `design`). The filesystem under each package's `src/` directory **is** the module hierarchy.

#### Deterministic Path-to-Module Mapping

| Filesystem Path (relative to package root) | Canonical Module Path | Normative Rules & Diagnostics |
| :--- | :--- | :--- |
| `src/lib.gift` | `<pkg>` | Package root & public/workspace facade. Optional for pure binary packages; required if imported by any dependent. |
| `src/main.gift` | `<pkg>::__bin` | Binary entrypoint containing `fn main`. **Strictly non-importable** by any module, including sibling modules in `<pkg>` (`E-MOD-001`). |
| `src/orders/order.gift` | `<pkg>.orders.order` | Standard module. Imported via `use orders.order.{Order, OrderErr}`. |
| `src/orders.gift` + `src/orders/order.gift` | `<pkg>.orders` + `<pkg>.orders.order` | **Allowed.** `src/orders.gift` serves as the namespace facade for sibling directory `src/orders/`. |
| `src/orders/mod.gift` | **FORBIDDEN** | Hard error `E-MOD-002` (eliminates `mod.rs`/`index.ts` editor tab collisions). |
| `src/Orders/Order.gift` or `src/my-mod.gift` | **FORBIDDEN** | Hard error `E-MOD-003`. Every directory component and `.gift` filename stem MUST match `LowerIdent` (`^[a-z][a-z0-9_]*$`, ASCII `snake_case`, non-keyword). |
| Any symlink under `src/` or `gift.toml` | **FORBIDDEN** | Hard error `E-PKG-SYMLINK` (prevents filesystem traversal and non-canonical module aliasing). |
| Duplicate case-folding stems (e.g., macOS/Windows) | **FORBIDDEN** | Automatically prevented by strict lowercase ASCII `LowerIdent` (`E-MOD-003`). |

#### Canonical Global Identity (`GlobalDefId`) — Zero `FileId` Leakage

To guarantee cross-machine, cross-order, and incremental bit-exactness, Gift separates **internal session handles** from **canonical global identities**:

- **Canonical Package ID:** $\text{PkgId}_{\text{canon}} = (\text{PkgName}: \text{LowerIdent},\; \text{Major}: \text{u32})$. The embedded standard library is reserved as $\text{PkgId}(0) = (\texttt{"std"}, 1)$. Major-version splits authorized via `[workspace.policy] allow_major_split` produce distinct $\text{PkgId}_{\text{canon}}$ values (e.g., `("acme_money", 1)` vs. `("acme_money", 2)`).
- **Canonical Module Path:** $\text{ModPath} = [s_1, s_2, \dots, s_k]$ where each $s_i \in \text{LowerIdent}$ (empty `[]` for `src/lib.gift`).
- **Canonical Global Definition ID:**
  $$\text{GlobalDefId} = (\text{PkgId}_{\text{canon}},\; \text{ModPath},\; \text{Namespace},\; \text{Ident})$$
  where $\text{Namespace} \in \{\mathsf{TypeNS}, \mathsf{ValueNS}\}$.
- **Session-Local Interning:** Inside Salsa, `GlobalDefId` is interned into a compact `u32` handle for $O(1)$ equality in RAM, **never** serialized into `GFI1 v2`, `GFC1 v2`, `GFTPC001`, or `emit_rust` mangled symbols. Every hash and wire artifact projects through the canonical tuple above.

#### Import Syntax & Root Resolution Precedence

All imports use dot-separated paths with explicit item lists or module aliases:

```gift
use std.money.{Money, Usd}
use billing_core.ledger.{LedgerEntry, post_entry as record_entry}
use orders.order.{Order, OrderErr}
use orders.shipment as ship
```

1. **Strict 3-Tier Root Precedence** for the leading segment $s_0$ of any `use` path:
   1. **`std`**: Reserved offline embedded standard library (`PkgId(0)`). Declaring `src/std.gift`, `src/std/`, or naming a dependency `std` fails immediately with `E-MOD-004`.
   2. **Direct `[dependencies]` Alias**: Any dependency declared in the package's `gift.toml` (`-` normalized to `_`, or explicit `alias = "..."`). Transitive dependencies are **invisible** unless explicitly declared as direct dependencies.
   3. **Local `src/` Root**: Local module `src/<s_0>.gift` or directory `src/<s_0>/`.
2. **Local-vs-Dependency Root Shadowing Ban (`E-MOD-005`):** If a local top-level stem/directory under `src/` matches any declared `[dependencies]` alias, compilation fails immediately with `E-MOD-005`.
3. **Permanent Wildcard Import Ban (`E-MOD-006`):** Glob imports (`use foo.*`) are permanently banned. Every imported symbol is explicitly named (or accessed via a qualified module alias `ship.Shipment`), guaranteeing $O(1)$ symbol provenance for humans, LLMs, and Salsa's `api_hash` early cutoff.
4. **Single-Module Re-Export Qualification:** `use foo.bar as b` binds `b` in `ValueNS` as a module alias (usable only as a path prefix `b.Item`, never as a runtime value).

---

### 1.2 The 4-Tier Visibility Lattice & Encapsulation Laws

Gift v1.0 defines a **4-tier totally ordered visibility lattice** using zero new global keywords (`export` is frozen; `pkg` and `workspace` are strictly contextual inside `export(...)`):

$$\mathcal{V} = \bigl(\{\text{private} \;\sqsubset\; \text{export(pkg)} \;\sqsubset\; \text{export(workspace)} \;\sqsubset\; \text{export}\},\; \sqsubseteq\bigr)$$

| Tier | Surface Syntax | Visibility Domain $\text{Dom}(v, P)$ | In `GFI1 v2`? | Architectural Role |
| :---: | :--- | :--- | :---: | :--- |
| **0** | *(unmarked)* | Declaring `.gift` file only (or declaring `design` block only for `design` fields/private helpers) | No | File-local implementation details; enforces Zone A / R5 state-machine encapsulation. |
| **1** | `export(pkg)` | All modules $m \in M_P$ sharing the same `PkgId` | No | Cross-module collaboration inside one bounded-context package without leaking into `GFI1 v2`. |
| **2** | `export(workspace)` | All workspace member packages $P' \in W$ sharing the same monorepo root `[workspace]` | Yes (`VIS_WORKSPACE`) | Monorepo-internal shared primitives, event envelopes, and testkits invisible to external consumers. |
| **3** | `export` | Any package $P'$ depending on $P$ (workspace member or external `registry`/`git` consumer) | Yes (`VIS_PUBLIC`) | SemVer-governed public API contract. |

#### Six Normative Visibility Laws (Checked in `P1.0`)

1. **Zero Directory-Relative Visibility:** Qualifiers such as `pub(super)` or `pub(in path)` do not exist. Moving `src/a/b.gift` to `src/c/d.gift` preserves all `export(pkg)` and `export(workspace)` permissions.
2. **Design-Private Encapsulation (`E-VIS-DESIGN-PRIVATE`):** Inside `design Order { ... }`, unmarked fields (immutable or `var`) and unmarked helper `fn`s are **strictly design-private**: invisible even to sibling top-level functions in the same `.gift` file outside `design Order`. External mutation occurs exclusively through verified `on` transitions; read-only projections use `export fn` / `export(pkg) fn`.
3. **Workspace Boundary Firewall (`E-VIS-WORKSPACE-ESCAPE`):** When package $P$ is loaded as an external `registry` or `git` dependency ($P \notin W_{\text{consumer}}$), the `GFI1 v2` loader filters out every entry tagged `VIS_WORKSPACE`. Any reference to a workspace-only symbol from outside the monorepo fails at `P1.0` with `E-VIS-WORKSPACE-ESCAPE`.
4. **No Private-in-Public Leakage (`E-VIS-PRIVATE-TYPE-IN-EXPORT`):** For every item $d$ with visibility $v_d$ and every nominal type, effect, or generic bound $\tau$ appearing in $d$'s signature (including return type, `! E1 | E2` error union atoms, and `with Eff` row labels):
   $$\text{vis}(\tau) \;\sqsupseteq\; v_d$$
   *(Exception: `opaque type` hides its underlying representation while exposing its nominal `UpperIdent` at visibility $v_d$.)*
5. **Monotonic Re-Export Attenuation & Same-Package Facade Promotion (`E-VIS-001`):**
   - For any cross-package re-export `vis_reexp use dep.mod.{Item}`: $\text{vis\_reexp} \sqsubseteq \text{vis}(\text{Item})$ is strictly required. Promoting an external package's `export(workspace)` item to `export` is banned (`E-VIS-001`).
   - For an intra-package re-export inside the same `PkgId`: `export(pkg)` items from internal submodules **may** be promoted to `export(workspace)` or `export` by `src/lib.gift` or a facade module, decoupling internal file layout from the public API. Promoting a Tier 0 `private` item from another file is always banned (`E-VIS-001`).
6. **Facade-Only External Import Policy (`E-VIS-FACADE-BYPASS`):** When `[package.policy] facade_only = true` (default in monorepo `[workspace.policy]`), external packages may only resolve items exported by `src/lib.gift` (or modules listed in `public_submodules = [...]`). Deep-importing internal submodules fails at `P1.0` with `E-VIS-FACADE-BYPASS`.

---

### 1.3 Lexer-Enforced Separate Namespaces (`UpperIdent` / `LowerIdent`) & Contextual `spec` Prelude

#### Dual-Namespace Partition (Law 7)

Gift's lexer (`P0.0`) partitions all non-keyword identifiers into two disjoint token classes before `P1.0` runs (`E-LEX-CASE-VIOLATION` on any violation):

| Namespace | Lexer Token Class | Regex | Bound Language Entities |
| :--- | :--- | :--- | :--- |
| **`TypeNS`** | `UpperIdent` | `^[A-Z][A-Za-z0-9]*$` (**zero `_`**) | `type` (records, sums, aliases, opaques), `design`, `effect`, sum-type variant constructors, generic type parameters (`T`, `C`), typestate tags (`Draft`, `Paid`), `spec` block names (`SpecDecl`). |
| **`ValueNS`** | `LowerIdent` | `^[a-z][a-z0-9_]*$` (`snake_case`) | `fn`, `on` transitions, `const let` bindings (e.g., `tick_tier_table`, zero `SCREAMING_SNAKE_CASE`), local `let`/`var` bindings, function parameters, record/design fields, module path segments, module aliases (`use a.b as c`), named argument labels. |

**Theorem 1.0 (Zero Cross-Namespace Collision):** Because `TypeNS` and `ValueNS` have disjoint token alphabets ($\text{UpperIdent} \cap \text{LowerIdent} = \emptyset$), a module may legally contain both `type Order` (`TypeNS`) and `fn order(...)` or `use orders.order` (`ValueNS`) with zero syntactic or semantic ambiguity. In `use orders.order.{Order, create_order}`, `P1.0` routes each imported identifier directly to `TypeNS` or `ValueNS` in $O(1)$ based solely on its token kind.

#### Contextual `spec` Prelude ($\Gamma_{\text{spec\_prelude}}$)

To preserve the frozen 30 global keywords while keeping formal specifications clean and expressive, Gift defines a **strictly contextual `spec` prelude** injected into `ValueNS` **exclusively** inside `spec UpperIdent { ... }` blocks (and inline `design` invariant clauses):

| Symbol | Arity / Kind | Scope Restriction | Formal Semantics & Diagnostics |
| :--- | :--- | :--- | :--- |
| `old(e)` | 1-arg special form | **Only** inside `on` transition postconditions (`must`, `conserves`, `forbid`) | Evaluates pure state expression `e` in pre-transition state $s_{\text{pre}}$. Nested `old(old(e))`, effectful `e`, or use outside `on` postconditions fails with `E-SPEC-INVALID-OLD`. |
| `sum(xs, f)` | Aggregator | Any pure `spec` expression | Exact mathematical sum over finite collection/slice `xs` (used in `conserves` double-entry ledger laws). |
| `count(xs, p)` | Aggregator | Any pure `spec` expression | Exact cardinality of elements in `xs` satisfying pure predicate `p`. |
| `forall(xs, p)` / `exists(xs, p)` | Bounded quantifiers | Any pure `spec` expression | Finite bounded universal/existential quantification lowered to `QF_LIA`/array-theory or unrolled over `BoundedMap`/slices. |
| `idempotent(f)` | Hyperproperty | `spec` clause (`by smt` / `by dst`) | 2-way self-composition $\forall x.\; f(f(x)) = f(x)$ (Doc 42 §5A). |
| `commutative(f)` / `associative(f)` | Hyperproperty | `spec` clause | 2-way / 3-way algebraic law self-composition for CALM CRDTs. |
| `monotone(f)` / `non_interfering(f)` | Hyperproperty | `spec` clause | 2-way CALM monotonicity / Mode-3 TINI secret non-interference self-composition. |

**Lexical Precedence of $\Gamma_{\text{spec\_prelude}}$:**
1. **Outside `spec` blocks:** None of the symbols above are in scope. Users may freely declare `fn sum(...)`, `let old = ...`, or `fn idempotent(...)` in regular code with zero conflict.
2. **Inside `spec` blocks:** The lexical rib stack is:
   $$\text{SpecLocal (ghost } \texttt{let}\text{/}\texttt{fn}\text{, } \texttt{SpecParam}\text{)} \;\to\; \Gamma_{\text{spec\_prelude}} \;\to\; \Gamma_{\text{mod, pure}} \;\to\; \Gamma_{\text{std\_prelude}}$$
   - Shadowing any symbol in $\Gamma_{\text{spec\_prelude}}$ via a `SpecParam`, ghost `let`, or ghost `fn` inside a `spec` block is **hard-banned** (`E-RES-SHADOW-SPEC-PRELUDE`) so `old`, `sum`, and `idempotent` can never be silently hijacked inside a proof obligation.
   - Calling an impure (non-Zone-A) function from $\Gamma_{\text{mod}}$ inside a `spec` logical clause is rejected (`E-VER-IMPURE-SPEC`, except inside `spec simulate` / `spec example` executable blocks).

---

### 1.4 Strict Shadowing Bans & Lexical Binding Lattice

Ambiguous variable or import shadowing is a leading source of silent bugs in stateful financial code and autonomous AI edits. Gift v1.0 enforces a **Zero-Ambiguity Shadowing Constitution** checked deterministically in `P1.0`:

| # | Shadowing Pattern | Policy | Diagnostic Code | Rationale |
| :-: | :--- | :---: | :--- | :--- |
| **1** | Local `src/<name>` vs. `[dependencies]` alias `<name>` | **BANNED** | `E-MOD-005` | Eliminates root-path hijacking when adding dependencies. |
| **2** | Duplicate top-level item in same `(ModPath, Namespace)` | **BANNED** | `E-RES-DUPLICATE-DEF` | Guarantees bijection between `GlobalDefId` and AST item. |
| **3** | Conflicting `use` imports binding the same local ident (without `as`) | **BANNED** | `E-RES-DUPLICATE-IMPORT` | Forces explicit disambiguation (`use b.{Foo as BFoo}`). |
| **4** | `use` import colliding with local top-level definition in same module | **BANNED** | `E-RES-SHADOW-IMPORT` | Prevents silent local-definition capture of imported types/fns. |
| **5** | `SpecParam` / ghost `let` / ghost `fn` shadowing $\Gamma_{\text{spec\_prelude}}$ | **BANNED** | `E-RES-SHADOW-SPEC-PRELUDE` | Protects `old`, `sum`, `idempotent` soundness inside proofs. |
| **6** | Local `let`/`var`/pattern binding shadowing an enclosing parameter or outer local in the same `fn`/`on` body | **BANNED** | `E-RES-SHADOW-LOCAL` | Eliminates accidental state/money variable shadowing across nested `if`/`match`/`with` blocks; disjoint sibling arms (`match` branches, separate `if`/`else` blocks) may reuse names freely. |
| **7** | `is` smart-narrowing (`if order is Order<Paid>`) | **ALLOWED** (non-binding refinement) | — | Refines type/typestate of existing binding in $\Gamma$ without introducing a new shadowed slot. |

---

### 1.5 Deterministic Fixed-Point Resolution Algorithm & Cycle Detection

#### The Two-Level Graph Law

| Graph | Scope | Topology | Pass & Diagnostic |
| :--- | :--- | :--- | :--- |
| **Inter-Package Graph $G_{\text{pkg}}$** | Across packages (`gift.toml`) | **Strictly Acyclic DAG** | `P0.5` Tarjan SCC → `E-PKG-CYCLE` |
| **Intra-Package Module Graph $G_{\text{mod}}(P)$** | `.gift` files inside package $P$ | **Cycles Permitted** (for nominal `type`, `design`, `effect`, `fn`) | `P1.0` Fixed-Point + `P2` SCC Signatures |
| **6 Structural Subgraphs** | Re-exports ($G_{\text{reexport}}$), type aliases ($G_{\text{alias}}$), `..SubErr` embedding ($G_{\text{embed}}$), `const` initializers ($G_{\text{const}}$), `spec` lemma assumptions ($G_{\text{proof}}$), generic instantiation ($G_{\text{param}}$) | **Strictly Acyclic DAG** | `P1.0` / `P1.5` / `P3.75` / `P6` Tarjan SCC → `E-MOD-REEXPORT-CYCLE`, `E-TYP-ALIAS-CYCLE`, `E-TYP-ERR-EMBED-CYCLE`, `E-CONST-CYCLE`, `E-VER-PROOF-CYCLE`, `E-TYP-POLY-RECURSION` |

#### Formal Fixed-Point Algorithm for `package_name_map(P)`

Let $M_P$ be the finite, lexicographically sorted set of modules in package $P$. Assume all direct dependencies $Q \in \text{Deps}(P)$ have already been resolved (guaranteed because $G_{\text{pkg}}$ is acyclic), providing immutable external export tables $\text{Ext}(Q)$ loaded from `GFI1 v2` (filtered by workspace membership per §1.2).

1. **Skeleton Extraction (`module_api_skeleton`, parallel per file):**
   For each $m \in M_P$, extract only top-level declarations (excluding function bodies and private `design` fields):
   - $\text{Own}(m) = (\text{Own}_{\text{Type}}(m), \text{Own}_{\text{Val}}(m))$ mapping each declared `Ident` to $(\text{GlobalDefId}, v \in \mathcal{V}, \text{ItemKind})$.
   - $\text{Imports}(m)$: the ordered list of `vis? use path.{item (as alias)?}` and `vis? use path as mod_alias` statements.
   - Check intra-module duplicate definitions (`E-RES-DUPLICATE-DEF`).
2. **Product Lattice Definition:**
   Define the flat resolution value lattice:
   $$\mathcal{R} = \{\bot_{\text{unres}}\} \;\cup\; \{\text{Ok}(\text{GlobalDefId}, v_{\text{eff}}, \text{Origin})\} \;\cup\; \{\top_{\text{conflict}}\}$$
   ordered by $\bot_{\text{unres}} \sqsubset \text{Ok}(\dots) \sqsubset \top_{\text{conflict}}$ (distinct `Ok` values join to $\top_{\text{conflict}}$, triggering `E-RES-DUPLICATE-IMPORT` or `E-RES-SHADOW-IMPORT`).
   Let $L_P = \prod_{m \in M_P} \bigl(\text{Map}(\text{UpperIdent}, \mathcal{R}) \times \text{Map}(\text{LowerIdent}, \mathcal{R})\bigr)$ be the finite product lattice of module symbol tables.
3. **Monotone Propagation Operator $F_P : L_P \to L_P$:**
   - **Base state $x_0$:** Initialize every $m \in M_P$ with its own definitions $\text{Own}(m)$ plus all direct imports targeting external packages $\text{Ext}(Q)$ or `std` (`PkgId(0)`).
   - **Step $x_{k+1} = F_P(x_k)$:** For every module $m \in M_P$ and every intra-package import `vis_imp use target_mod.{sym as local}` in $\text{Imports}(m)$:
     - Look up `sym` in $x_k[\text{target\_mod}]$ (in the namespace determined by `sym`'s token class).
     - If found as $\text{Ok}(g, v_{\text{src}}, \_)$, verify visibility law (§1.2: $v_{\text{src}} \sqsupseteq \text{export(pkg)}$ and monotonic re-export attenuation / facade promotion).
     - Join $\text{Ok}(g, v_{\text{imp}}, \text{Import})$ into $x_{k+1}[m][\text{local}]$ (if `vis_imp` is `export*`, mark it visible to downstream importers of $m$ in iteration $k+2$).
4. **Termination & Cycle Extraction:**
   - Iterate $x_{k+1} = F_P(x_k)$ until $x_{k+1} = x_k$.
   - Any import edge still at $\bot_{\text{unres}}$ after convergence is either:
     - Part of a cycle in $G_{\text{reexport}}$: run Tarjan SCC on the unresolved `use` edges; every SCC of size $\ge 2$ (or self-loop) emits **`E-MOD-REEXPORT-CYCLE`** with the minimal cycle sorted lexicographically by `CanonicalModulePath`.
     - A genuine missing symbol: emit **`E-RES-UNRESOLVED-NAME`** (with Levenshtein edit-distance $\le 2$ suggestions from `target_mod` for `gift.diag.v1` auto-fix).
5. **Structural Subgraph Acyclicity Checks:**
   - Immediately after `package_name_map(P)` converges, run Tarjan SCC over $G_{\text{alias}}$ (`E-TYP-ALIAS-CYCLE`) and $G_{\text{embed}}$ (`E-TYP-ERR-EMBED-CYCLE`) within $P$.

**Theorem 1.1 (Termination, Uniqueness & Determinism of `P1.0`):**
*For any package $P$ with finite import set $U_P$:*
1. *$L_P$ is a finite lattice of height $h(L_P) \le 2 |U_P|$.*
2. *$F_P$ is monotone ($x \sqsubseteq y \implies F_P(x) \sqsubseteq F_P(y)$) because lattice join $\sqcup$ is monotone and visibility checks are pure predicates on fixed edge labels.*
3. *By the Kleene Fixed-Point Theorem, the ascending chain $x_0 \sqsubseteq x_1 \sqsubseteq \dots$ reaches the unique least fixed point $\text{lfp}(F_P)$ in at most $d_{\text{reexp}}(P) + 1$ iterations (where $d_{\text{reexp}}(P)$ is the longest acyclic re-export chain in $P$, bounded by $|M_P|$ and typically $\le 3$).*
4. *Because $\sqcup$ is associative, commutative, and idempotent (ACI), $\text{lfp}(F_P)$ is **100% invariant** to file traversal order, hash-map seeding, or parallel skeleton extraction.* $\blacksquare$

---

## 2. Salsa 2022 Incremental Query DAG & 4-Hash Early Cutoff (`GFI1 v2`)

### 2.1 Salsa 2022 Database Architecture (`GiftDb`) & Zero-Cascade `ModuleSlot`

To achieve sub-50ms LSP responsiveness in 1,000,000-LOC monorepos without memory blowup or whole-workspace invalidation storms, `GiftDb` enforces **five structural invariants**:

1. **Zero-Cascade `ModuleSlot` Indirection (Replaces Monolithic `FileIndex`):**
   - A naive compiler stores a single `#[salsa::input] FileIndex(BTreeMap<ModPath, SourceFile>)`. Adding, deleting, or renaming a single `.gift` file mutates `FileIndex` and invalidates **every** module in the 1M-LOC monorepo.
   - Instead, `GiftDb` maintains a lazily allocated, monotonic map `RwLock<FxHashMap<CanonicalModulePath, ModuleSlot>>` outside Salsa, where each entry is an independent Salsa input:
     ```text
     input ModuleSlot {
       path: CanonicalModulePath,      // immutable key
       file: Option<SourceFile>,       // None if path does not exist on disk
     }
     ```
   - When `P1.0` resolves `use orders.pricing.{Quote}`, it looks up `ModuleSlot("orders.pricing")` and reads `.file(db)`. Even if the file does not exist (`None`), Salsa tracks that exact negative dependency. Creating `src/orders/pricing.gift` mutates **only** `ModuleSlot("orders.pricing")`; renaming `a.gift` → `b.gift` atomically mutates **only** 2 slots. Zero unrelated modules invalidate.
   - A coarse `WorkspaceFiles` input exists **exclusively** for global whole-workspace queries (`workspace/symbol`, global `CoherenceIndex` orphan/overlap audit) and is **never** read by per-module parsing, name resolution, or type-checking.
2. **3-Tier Durability Hierarchy & Equality-Guarded Setters:**
   - **`Durability::HIGH`**: Embedded `std` VFS (`PkgId(0)`, URI `gift-std:///...`) and pinned external `GFI1 v2` dependency stubs (`gift.lock` v2 verified). Never re-verified on source edits.
   - **`Durability::MEDIUM`**: `WorkspaceManifest`, `PackageManifest`, `EffectBudget`, `[limits.*]`, `LockfileV2`. Re-verified only when `gift.toml` or `gift.lock` changes.
   - **`Durability::LOW`**: Active workspace `SourceFile` buffers and `ModuleSlot`s.
   - Every `set_*` mutation is equality-guarded (`if old == new { return; }`) so redundant saves or no-op formatting trigger **zero** Salsa revision increments.
3. **Bounded Memory & Unbounded Early-Cutoff Firewall:**
   - Lightweight summary queries (`module_api_skeleton`, `module_type_effect_summary`, `module_spec_summary`, `module_interface_summary`) are **unbounded** in RAM (~200–600 bytes per module $\implies < 2.5\text{ MB}$ for 4,000 files) so the 4-hash early-cutoff firewall never evicts.
   - Heavy intermediate queries (`parse_file`, `resolve_module_names`, `check_item_body`, `memir_item`, `tier1_verify_item`) are LRU-bounded by Class 2 `[limits.lsp].salsa_heavy_lru` (default `128`), `line_index` by `salsa_line_index_lru` (`256`), and interned IDs GC'd after `salsa_interned_gc_revisions` (`3`), with `SourceFile` slot free-list reuse and idle `trigger_lru_eviction()`.
4. **UTF-8 / UTF-16 Encoding Safety (`Rope` + `LineIndex`):**
   - `gift-lsp` negotiates `PositionEncodingKind::UTF8` when supported, falling back to `UTF16`. Open editor buffers use `ropey::Rope` for $O(\log N)$ incremental `didChange` patching; tracked `line_index(db, file)` performs surrogate-safe clamping between LSP positions and UTF-8 byte spans.
5. **Strict Out-of-Salsa Boundaries (`SmtWorkerPool` & Mutable `CausalGraph`):**
   - **Never spawn `cvc5`/Z3 inside Salsa queries.** Heavy Tier 2/3 SMT solving and `MARCO` MUS extraction run in a dedicated async `SmtWorkerPool` outside `GiftDb`, gated by `smt_debounce_ms` (`250 ms`), `Semaphore(min(smt_max_workers, max(1, cpus/2)))`, `vc_hash` deduplication backed by `GFTPC001`, monotonic `EditGen(u64)` preemptive cancellation (`PR_SET_PDEATHSIG` + `killpg` + `waitpid` on Unix; Win32 Job Object on Windows), and `vc_hash`-validated diagnostic merge.
   - **Pure `gift-causal` Split:** Inside Salsa, `gift-causal` runs strictly as pure `module_causal_fragment(db, file) -> Arc<ModuleCausalFragment>`. Mutable runtime `CausalGraph` (`GenClock`/`StateSeq`/`PatchOp`) lives strictly outside Salsa in runtime/CLI.

---

### 2.2 Complete Formal Salsa 2022 Query DAG (`parse_file` → `emit_rust` / `verify_wall2`)

Every compiler stage from `P0.0` to `P8` is formalized as a Salsa input or tracked query below. All query return types implement structural `Eq` (or hash-based early-cutoff `Eq` via verified 256-bit digests).

| # | Pass | Salsa Kind & Query Signature | Durability / LRU | Direct Dependencies | Early-Cutoff Boundary & Notes |
| :-: | :---: | :--- | :---: | :--- | :--- |
| 1 | Input | `input SourceFile { pkg, mod_path, text: Arc<str>, rev }` | `LOW` | — | Equality-guarded on `text`. |
| 2 | Input | `input ModuleSlot { pkg, mod_path, file: Option<SourceFile> }` | `LOW` | — | Zero-cascade file add/delete/rename indirection. |
| 3 | Input | `input PackageManifest { pkg, deps, policy, edition }` | `MEDIUM` | — | Parsed from package `gift.toml`. |
| 4 | Input | `input EffectBudgetInput { edge: (PkgId, PkgId), zone, allow_effects, budget_blake3 }` | `MEDIUM` | — | Canonical sorted effects + zone cap (§3.2). |
| 5 | Input | `input ExternalGfi1 { pkg, raw_bytes, header_208b }` | `HIGH` | — | Verified against `gift.lock` v2 `iface_sha256`. |
| 6 | Input | `input StdVfs { embedded_std_gfi1, std_sources }` | `HIGH` | — | Offline embedded `PkgId(0)`. |
| 7 | Input | `input LockfileV2 { toolchain, unicode_ver, tzdb_blake3, sysroot_sha256, pkg_pins }` | `MEDIUM` | — | Verified at build startup (`E-LOCK-DRIFT`). |
| 8 | `P0.0` | `tracked line_index(file: SourceFile) -> Arc<LineIndex>` | `LRU=256` | `file.text` | Surrogate-safe UTF-8/UTF-16 line table; isolated from semantic queries. |
| 9 | `P0.5` | `tracked parse_file(file: SourceFile) -> Arc<ParsedFile>` | `LRU=128` | `file.text` | LL(2) + Pratt AST + `TriviaMap` + `P0` diagnostics. |
| 10 | `P1.0` | `tracked module_api_skeleton(slot: ModuleSlot) -> Arc<ApiSkeleton>` | **Unbounded** | `parse_file` | **Firewall #1 (`api_hash`, BLAKE3).** Span-erased item names, visibilities, arities, `use` edges. Body/whitespace edits stop here! |
| 11 | `P1.0` | `tracked package_name_map(pkg: PkgId) -> Arc<PkgNameMap>` | **Unbounded** | `PackageManifest`, `module_api_skeleton` ($\forall m \in M_P$), `ExternalGfi1` | Fixed-point `P1.0` (§1.5) + Tarjan SCC on $G_{\text{reexport}}, G_{\text{alias}}, G_{\text{embed}}$. |
| 12 | `P1.0` | `tracked resolve_module_names(slot: ModuleSlot) -> Arc<ResolvedModule>` | `LRU=128` | `parse_file`, `package_name_map` | Full AST-to-`GlobalDefId` + local binding + `spec` prelude resolution + shadowing checks. |
| 13 | `P1.5–P2` | `tracked module_item_signatures(slot: ModuleSlot) -> Arc<ItemSigTable>` | **Unbounded** | `resolve_module_names`, `ExternalGfi1`, `StdVfs` | Cycle-safe (`cycle_fn`) for intra-package $G_{\text{mod}}(P)$ SCCs. Resolves explicit `export*` signatures & inferred `private fn` SCC signatures. |
| 14 | `P1.5` | `tracked coherence_index_pkg(pkg: PkgId) -> Arc<PkgCoherenceIndex>` | **Unbounded** | `module_item_signatures`, `ExternalGfi1` | Ordered Covered-Type orphan check (`E-TYP-ORPHAN`), open-world overlap (`E-TYP-OVERLAP`), `G_param` poly-recursion (`E-TYP-POLY-RECURSION`). |
| 15 | `P2–P3` | `tracked check_item_body(item: ItemId) -> Arc<TypedBody>` | `LRU=128` | `resolve_module_names`, `module_item_signatures`, `coherence_index_pkg` | **Per-item granularity!** Typechecking, ACI `! E1 \| E2`, Remy rows, typestate `P2.5`, Mode 3 IFC, recovery algebra. Editing `fn foo` never re-checks sibling `fn bar`! |
| 16 | `P3.0` | `tracked check_package_budgets(pkg: PkgId) -> Arc<BudgetVerdict>` | **Unbounded** | `EffectBudgetInput`, `module_type_effect_summary`, dep `ExternalGfi1` | Monotonic transitive effect attenuation + dead-code ceiling (`E-SEC-DEP-EFFECT-ESCALATION`). |
| 17 | `P3.0` | `tracked module_type_effect_summary(slot: ModuleSlot) -> Arc<TypeEffectSummary>` | **Unbounded** | `module_item_signatures`, `coherence_index_pkg`, `check_package_budgets` | **Firewall #2 (`type_effect_hash`, `zone_seam_hash`, `schema_compat_hash`, SHA-256).** Canonical sorted ACI `! E1 \| E2`. |
| 18 | `P3.75` | `tracked eval_const_item(item: ItemId) -> Arc<ConstVal>` | `LRU=128` | `check_item_body`, `LimitsInput` | Air-gapped `gift-vm` Role 4 (`with []`, fuel/arena bounded, `Secret<T>` layout firewall). |
| 19 | `P4` | `tracked memir_item(item: ItemId) -> Arc<MemIrBody>` | `LRU=128` | `check_item_body`, `eval_const_item` | MVS-2A borrow/ownership, `CowArc`, `split_at_mut`, `PersistedCps` frame analysis, stack bounds. Emits per-item **`impl_hash`** (BLAKE3) & `memir_contract_hash` (SHA-256). |
| 20 | `P5` | `tracked module_causal_fragment(slot: ModuleSlot) -> Arc<ModuleCausalFragment>` | `LRU=128` | `memir_item` ($\forall i \in m$) | Pure causal graph fragment + intra-doc symbol resolution (`W-DOC-BROKEN-LINK`). |
| 21 | `P6` | `tracked module_spec_summary(slot: ModuleSlot) -> Arc<SpecSummary>` | **Unbounded** | `check_item_body` (`spec` items), `module_type_effect_summary` | **Firewall #3 (`spec_hash`, SHA-256).** Exported `spec` clauses, Evidence Lattice (`Proven > Dst > Trust`), `VerifiedModulo`. |
| 22 | `P6` | `tracked tier1_verify_item(item: ItemId) -> Arc<Tier1Verdict>` | `LRU=128` | `memir_item`, `module_spec_summary` | `<5ms` in-process Tier 1 solver (affine/IDL/EUF/ADT/CDCL(T)); emits `vc_hash` + `vc_smt2` for out-of-Salsa `SmtWorkerPool` when Tier 2 is needed. |
| 23 | `P7` | `tracked emit_gfi1_v2(pkg: PkgId) -> Arc<Gfi1V2Blob>` | **Unbounded** | `module_type_effect_summary`, `memir_contract_hash`, `module_spec_summary`, `core_m0_surface_hash` | Emits canonical 208B header + 6 TLV sections (`0x0001`–`0x0006`) + `iface_sha256`. |
| 24 | `P7` | `tracked emit_rust_module(slot: ModuleSlot) -> Arc<EmittedRustModule>` | `LRU=128` | `memir_item` ($\forall i \in m$), `module_type_effect_summary` | Emits zero-`unsafe` `core_m0` / `dist_m2` / `app_host` Rust code + `GFTSPAN2` entries. Keyed by `impl_hash` + `type_effect_hash`. |
| 25 | `P8` | `tracked verify_wall2(pkg: PkgId) -> Arc<Wall2Verdict>` | **Unbounded** | `emit_rust_module` (Zone A only), `GFC1 v2` certs, `core_m0_surface_hash`, `LockfileV2` | Invokes Wall 2 `gift-verifier` (`{syn, sha2}`) on `core_m0` + `GFC1 v2` + `CoreM0CapTable`. Skipped completely when `core_m0_surface_hash` and Zone A `impl_hash` are unchanged! |

---

### 2.3 `GFI1 v2` Binary Interface & The 4-Hash Early-Cutoff Architecture

#### SSOT Reconciliation: 4 Logical Salsa Early-Cutoff Hashes ↔ 208-Byte `GFI1 v2` Wire Header

Under Gift's **Cryptographic Separation Law (`HC-03` / `HC-09`)**, SHA-256 is used strictly for Wall 2 TCB boundaries (`GFI1 v2` wire header, `GFC1 v2`, `sysroot_sha256`), while BLAKE3 is used everywhere outside Wall 2 (`api_hash`, `impl_hash`, `gift.lock` v2, `GFTPC001`). The 4 logical early-cutoff hashes map onto the frozen 208-byte `GFI1 v2` binary header with **zero contradiction**:

| Logical Early-Cutoff Hash | Algorithm & Domain Tag | Wire Header Mapping (`GFI1 v2` 208B) | Exact Span-Erased Canonical Input | Downstream Queries Shielded |
| :--- | :--- | :--- | :--- | :--- |
| **1. `api_hash`** | **BLAKE3** `GIFT:SALSA:API:V2\0` | Internal Salsa firewall (projected into TLV `0x0001` export names) | Sorted `(Ident, Namespace, Visibility, ItemKind, GenericArity)` + explicit `export* use` targets. Excludes types, effects, bodies, spans, comments. | `package_name_map`, `resolve_module_names` |
| **2. `type_effect_hash`** | **SHA-256** `GIFT:IFACE:TYPE_EFFECT:V2\0` | **`0x10` `type_effect_hash`** (paired with **`0x30` `zone_seam_hash`**, **`0x50` `memir_contract_hash`**, **`0x90` `schema_compat_hash`**) | Sorted exported & workspace-exported signatures, generic bounds, variance, **canonical sorted ACI `! E1 \| E2` normal form**, Leijen `with Eff` rows, `/// Deprecated`, Zone/Coherence/MemIR/Wire contracts. | `module_item_signatures`, `check_item_body`, `coherence_index_pkg`, `memir_item`, `emit_rust` (cross-module) |
| **3. `spec_hash`** | **SHA-256** `GIFT:IFACE:SPEC:V2\0` | **`0x70` `spec_summary_hash`** | Sorted exported `spec` clauses (`when`/`must`/`forbid`/`conserves`/`eventually`/`unique`), Evidence Lattice tiers (`Proven > Dst > Trust`), `VerifiedModulo` obligations, ghost `fn` signatures. | `tier1_verify_item` (downstream callers), `SmtWorkerPool` VCs, `verify_wall2` |
| **4. `impl_hash`** | **BLAKE3** `GIFT:SALSA:IMPL:V2\0` | **Never exported** to downstream packages! (Zone A seam boundary independently hashed in **`0xB0` `core_m0_surface_hash`**, SHA-256) | Span-erased canonical CIR/MemIR of private & exported function bodies, `on` transition bodies, `const` bodies. | Local `emit_rust_module` & local `tier1_verify_item` **only** — 0 downstream invalidation! |

#### Frozen `GFI1 v2` Binary Wire Layout (208-Byte Fixed Header + 6 Canonical TLV Sections)

Little-endian, zero-`serde`, bounded by Class 2 `[limits.verifier_wire].max_gfi1_bytes`:

| Offset | Size | Field | Specification |
| :---: | :---: | :--- | :--- |
| `0x00` | 4 B | `magic` | `*b"GFI1"` |
| `0x04` | 2 B | `version` | `2u16` |
| `0x06` | 2 B | `flags` | Bit 0: `has_zone_a`, Bit 1: `has_llm_stub`, Bit 2: `facade_only` |
| `0x08` | 4 B | `unicode_ver` | Packed `(major: u16, minor: u8, patch: u8)` (`HC-07`) |
| `0x0C` | 4 B | `section_count` | Number of TLV sections (`6`) |
| `0x10` | 32 B | `type_effect_hash` | **SHA-256** (`GIFT:IFACE:TYPE_EFFECT:V2\0`) — includes canonical sorted ACI `! E1 \| E2` |
| `0x30` | 32 B | `zone_seam_hash` | **SHA-256** (`GIFT:IFACE:ZONE_SEAM:V2\0`) — Zone A/B/C boundaries, capability budgets, `CoherenceIndex` |
| `0x50` | 32 B | `memir_contract_hash` | **SHA-256** (`GIFT:IFACE:MEMIR:V2\0`) — MVS-2A borrow/ownership contracts, `var` aliasing, `StepMode` |
| `0x70` | 32 B | `spec_summary_hash` | **SHA-256** (`GIFT:IFACE:SPEC:V2\0`) — exported `spec` contracts & Evidence Lattice (`spec_hash`) |
| `0x90` | 32 B | `schema_compat_hash` | **SHA-256** (`GIFT:IFACE:SCHEMA_COMPAT:V2\0`) — persisted wire schema fingerprint (`0x0005`) |
| `0xB0` | 32 B | `core_m0_surface_hash` | **SHA-256** (`GIFT:IFACE:M0_SURFACE:V2\0`) — independent Wall 2 `seam_freeze` hash (`0` if no Zone A) |

*Total header size: $16 + 6 \times 32 = 208$ bytes exact. `iface_sha256` in `gift.lock` v2 is `SHA-256("GIFT:IFACE:HEADER:V2\0" || header_208b)`.*

**Canonical TLV Sections** (`(tag: u16, reserved: u16, byte_len: u32, payload: [u8; byte_len])`, strictly ordered by ascending `tag`):
- `0x0001 TYPE_EFFECT_TABLE`: Lex-sorted exported (`VIS_PUBLIC` & `VIS_WORKSPACE`) signatures, generic bounds, variance, canonical sorted ACI `! E1 | E2`, Leijen `with Eff` rows, `/// Deprecated` metadata. Zero `FileId`, zero spans, zero bodies.
- `0x0002 COHERENCE_INDEX`: Lex-sorted `coherent handle E for T` entries keyed by `PkgId_canon`.
- `0x0003 MEMIR_CONTRACT_TABLE`: Per-export MVS-2A aliasing, `var` contract, and Zone A stack-bound summaries.
- `0x0004 SPEC_SUMMARY_TABLE`: Exported `spec` pre/post-conditions, Evidence Lattice tiers, and `VerifiedModulo` obligations.
- `0x0005 SCHEMA_WIRE_MANIFEST`: Persisted `design`/`type` `wire_name` BLAKE3 tags (`GIFT:FIELD:V2\0`), `#N` tags, tombstones, and `states {}` graph.
- `0x0006 LLM_CONTEXT_STUB`: Deterministic zstd-compressed API stub for `gift context --gfi1` (85–95% token compression, KV-cache-stable across all body edits).

#### Canonical Sorted ACI `! E1 | E2` Hashing Algorithm

In Gift v1.0 (Doc 39 §1.1–1.2), error unions `! E1 | E2` form an **Associative, Commutative, Idempotent (ACI) semilattice** over nominal error atoms. Reordering `! DbErr | AuthErr` to `! AuthErr | DbErr` or deduplicating `! DbErr | DbErr` MUST NOT trigger downstream recompilation.

For any error union $\mathcal{E}$ in an exported signature:
1. **Flatten** nested unions and expand any nominal `| ..SubErr` transparency wrappers only when computing subtyping; preserve declared nominal atoms in the signature's canonical set.
2. **Canonical Tag Projection:** Map each atom $a$ to its span-free, alias-free canonical key:
   $$\text{CanonTag}(a) = (\text{PkgName},\; \text{Major},\; \text{ModPath},\; \text{UpperIdent},\; [\text{CanonTag}(t_i)],\; [\text{ConstVal}(c_j)])$$
   *(preserving phantom type arguments like `Err<Usd>` vs. `Err<Eur>` before `P3.5` erasure)*.
3. **Deduplicate & Lexicographically Sort** by total order $\prec_{\text{CanonTag}}$ (bytewise UTF-8 tuple comparison).
4. **Length-Prefixed TLV Encoding:** Encode as `TAG_ACI_ERR_UNION (0x41) || u32(len) || encode(a_1) || ... || encode(a_k)` directly into the `type_effect_hash` SHA-256 stream.

**Corollary 2.1 (ACI Hash Invariance):** $\text{nf}(\mathcal{E}_1) = \text{nf}(\mathcal{E}_2) \implies \text{type\_effect\_hash}(\mathcal{E}_1) = \text{type\_effect\_hash}(\mathcal{E}_2)$.

#### 4-Hash Edit Propagation Matrix (Early-Cutoff Behavior)

| Edit Class | `api_hash` | `type_effect_hash` | `spec_hash` | `impl_hash` | Downstream Modules Re-Checked | Wall 2 Re-Run? |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| Whitespace / non-doc comment edit | Unchanged | Unchanged | Unchanged | Unchanged | **0** | **No** |
| Local `fn` body edit (Zone B/C) | Unchanged | Unchanged | Unchanged | **Changed** | **0** (only edited `fn` re-checks) | **No** |
| Local `fn` body edit (Zone A `core_m0`) | Unchanged | Unchanged | Unchanged | **Changed** | **0** (only edited `fn` + local `core_m0` Wall 2) | **Yes (local pkg)** |
| Reorder `! E1 \| E2` → `! E2 \| E1` | Unchanged | **Unchanged** (ACI!) | Unchanged | Unchanged | **0** | **No** |
| Edit `spec` `must`/`conserves` clause | Unchanged | Unchanged | **Changed** | Unchanged | **0** typechecks; only dependent `P6` `verify` | **Yes (if Zone A)** |
| Edit `export fn` signature / `with Eff` | Unchanged | **Changed** | Unchanged | **Changed** | Direct callers' `check_item_body` only | **Only if Zone A** |
| Add/rename `export` item | **Changed** | **Changed** | Unchanged | **Changed** | Direct importers' `resolve_module_names` | **Only if Zone A** |
| Add/delete/rename `.gift` file | 1–2 `ModuleSlot`s | Local pkg only | Local pkg only | Local pkg only | Only modules importing that exact `ModPath` | **No** |

---

### 2.4 Formal Proof of From-Scratch Equivalence

**Theorem 2.1 (Bit-Exact From-Scratch Equivalence):**
*Let $S$ be any valid workspace state, $\Delta = (\delta_1, \dots, \delta_n)$ be any finite sequence of edits (text mutations, file additions/deletions/renames, `gift.toml` or `gift.lock` updates) producing state $S' = \Delta(S)$, and let $Q \in \{\texttt{emit\_rust\_package}, \texttt{emit\_gfi1\_v2}, \texttt{emit\_gftspan2}, \texttt{verify\_wall2}, \texttt{diagnostics}\}$ be any compiler output query. Assuming collision resistance of SHA-256 and BLAKE3:*
$$\text{incremental}(S, \Delta)(Q) \;\equiv_{\text{bit}}\; \text{clean\_build}(S')(Q)$$

**Proof.** We establish five lemmas and combine them by structural induction over the Salsa 2022 verification DAG.

1. **Lemma 2.1 (Query Purity & Determinism):**
   Every tracked query $q$ in §2.2 is a pure mathematical function of its arguments and Salsa-read dependencies:
   - Zero wall-clock timestamps, PIDs, random seeds, or pointer addresses enter any query (`SOURCE_DATE_EPOCH=0` in release/repro builds).
   - Zero `HashMap`/`HashSet` iteration order leaks into outputs: all exported tables, `GFI1 v2` TLV sections, ACI `! E1 | E2` unions, `CoherenceIndex` tables, and emitted Rust items are canonically sorted by `GlobalDefId` / `CanonTag` (`BTreeMap` / explicit `.sort()`).
   - `FileId` and interned `u32` IDs never enter `api_hash`, `type_effect_hash`, `spec_hash`, `impl_hash`, or emitted Rust/GFI1 bytes.
   - `eval_const_item` (`P3.75`) executes inside deterministic, fuel-bounded, air-gapped `gift-vm` Role 4 (`with []`).
   - Out-of-Salsa `SmtWorkerPool` results are **never** fed back into Salsa's `GiftDb`; they merge strictly into the LSP presentation layer keyed by `vc_hash`.

2. **Lemma 2.2 (Dependency Soundness & Negative-Lookup Completeness):**
   Every external read performed during $q(k)$ occurs strictly through a Salsa input getter or tracked query call, registering an edge in $q(k)$'s dynamic dependency list $D(q, k)$. In particular:
   - Missing module lookups read `ModuleSlot(path).file(db) == None`, registering an explicit dependency on that `ModuleSlot`.
   - Workspace/policy/budget checks read `PackageManifest`, `EffectBudgetInput`, and `LockfileV2`.
   - Therefore, if all inputs reachable from $D^*(q, k)$ are identical between $S$ and $S'$, $q(k)$ must execute the exact same trace and produce the exact same value.

3. **Lemma 2.3 (Injective Domain-Separated Hash Firewall):**
   Every early-cutoff digest $H \in \{\texttt{api\_hash}, \texttt{type\_effect\_hash}, \texttt{spec\_hash}, \texttt{impl\_hash}\}$ hashes a **prefix-free, length-delimited, tag-disambiguated canonical TLV byte stream** prefixed by its unique domain tag `GIFT:<SUBSYSTEM>:<KIND>:V2\0`. Because the TLV encoding $\text{enc}$ is injective ($\text{enc}(x) = \text{enc}(y) \iff x = y$), under cryptographic collision resistance of SHA-256 and BLAKE3:
   $$H(x) = H(y) \;\implies\; x = y$$
   Consequently, Salsa's early-cutoff check (`new_val == old_val`) never falsely marks a changed query green.

4. **Lemma 2.4 (Cycle Fixed-Point Confluence):**
   The only cyclic queries in `GiftDb` are intra-package `package_name_map` (`P1.0`) and SCC-scoped `module_item_signatures` (`P1.5`–`P2`). By Theorem 1.1 (`P1.0`) and Doc 39 §4 (monomorphic-within-SCC finite bitset lattice for `P2`), both operators are monotone over finite-height lattices and always initialize cycle recovery from $\bot$ rather than stale memoized values. Therefore, incremental re-evaluation converges to the **unique** least fixed point $\text{lfp}(F)$, identical to a clean build.

5. **Lemma 2.5 (Span-Erasure vs. Span-Preserving Partition):**
   Cross-module summaries (`api_hash`, `type_effect_hash`, `spec_hash`) erase byte spans so whitespace edits in module $A$ do not invalidate module $B$. Span-bearing outputs (`diagnostics(A)`, `emit_gftspan2(A)`) read `parse_file(A)` and `line_index(A)` directly, so local spans are always exact for $S'$. Cross-module diagnostic secondary labels ("defined here") resolve the target `GlobalDefId`'s current span lazily via `parse_file(target_slot)` at diagnostic-rendering time — guaranteeing bit-exact `GFTSPAN2` and `gift.diag.v1` spans even after early cutoff.

6. **Induction Step (Salsa Revision Verification):**
   Proceed by strong induction on the topological depth $d(q, k)$ of query $(q, k)$ in the acyclic condensed verification DAG (collapsing intra-package SCCs via Lemma 2.4):
   - *Base case ($d = 0$):* $(q, k)$ is a Salsa input; by definition its value in $\text{incremental}(S, \Delta)$ equals its value in $S'$.
   - *Inductive step ($d > 0$):* When Salsa verifies $(q, k)$ at revision $R'$:
     - **Case A (Verified Green / Early Cutoff):** Every dependency $(q_i, k_i) \in D(q, k)$ was verified to have the exact same value (or equal injective hash by Lemma 2.3) as when $(q, k)$ was last computed. By the inductive hypothesis, those values equal $\text{clean\_build}(S')(q_i, k_i)$. By Lemmas 2.1–2.2, re-running $q(k)$ on $S'$ would produce the identical value, so the cached result is bit-exact.
     - **Case B (Recomputed):** At least one dependency changed; Salsa re-executes $q(k)$ reading inductively clean-build-equivalent dependency values. By Lemmas 2.1 and 2.4, the recomputed result equals $\text{clean\_build}(S')(q, k)$ bit-for-bit.

   Applying this to every output query $Q$ concludes the proof. $\blacksquare$

---

### 2.5 Quantitative Sub-50ms p95 LSP Latency Budget (1M-LOC Monorepo)

**Reference Monorepo Profile:** 1,000,000 LOC · 200 workspace packages · 4,000 `.gift` files (~250 LOC / ~8 KB per file) · 30 external `GFI1 v2` dependencies · 8-core developer laptop.

| LSP Edit Scenario | Queries Executed (Salsa 2022) | Queries Skipped via Cutoff | Latency Breakdown (p95) | Total p95 | Target |
| :--- | :--- | :--- | :--- | :---: | :---: |
| **1. Function Body Edit** (inside core 250-LOC file) | `Rope` patch + `line_index` + `parse_file` (1 file) + `module_api_skeleton` (hits `api_hash`!) + `check_item_body` (1 fn) + `memir_item` (1 fn) + `tier1_verify_item` (1 fn) | 3,999 files · 199 pkgs · all sibling fns in same file | Rope `0.05ms` + Lex/Parse `0.9ms` + `api_hash` cutoff `0.2ms` + 1-fn Type/MVS `4.8ms` + Tier 1 SMT `3.5ms` + LSP JSON `1.9ms` | **11.4 ms** | **< 50 ms** |
| **2. `export fn` Signature / `! E1 \| E2` Edit** (15 direct caller files) | Above + `type_effect_hash` changes → 15 caller fns re-run `check_item_body` + `memir_item` (only callers of that `GlobalDefId`) | 3,984 files · all non-calling fns in the 15 caller files | Local edit `6.0ms` + `type_effect_hash` `0.4ms` + 15 caller bodies (`15 × 1.9ms` parallel/incremental) `28.5ms` + LSP publish `3.6ms` | **38.5 ms** | **< 50 ms** |
| **3. File Add / Rename / Delete** (`didRenameFiles`) | Atomic mutation of 1–2 `ModuleSlot`s + `parse_file` + `package_name_map` (1 pkg, ~20 files) | 199 pkgs · 3,980 files (`WorkspaceFiles` untouched!) | `ModuleSlot` swap `0.1ms` + Parse `0.9ms` + 1-pkg `P1.0` fixed-point `2.8ms` + affected callers `8.4ms` + LSP `2.0ms` | **14.2 ms** | **< 50 ms** |
| **4. Live `spec example` / `spec simulate` Gutter Eval** | Incremental CIR → `GFVM1` bytecode (1 module) + `gift-vm` synchronous `SimRuntime` execution | Zero `rustc` invocation · zero Docker · zero cargo | Incremental check `6.0ms` + `GFVM1` emit `1.2ms` + `gift-vm` exec (`inline_eval_fuel`) `10–32ms` | **18–40 ms** | **< 50 ms** |
| **5. Async Tier 2 `cvc5` Proof** (complex non-linear / CHC) | Strictly **out-of-Salsa** `SmtWorkerPool` (`250ms` debounce, `GFTPC001` cache hit = `0.3ms`) | **0 ms** blocking on typing/hover/completion | Non-blocking background stream (`⟳ Verifying...` → `✓ Proven (Tier 2)`) | **0 ms UI stall** | **Non-blocking** |

---

## 3. Parallel Build Graph & Zero-RCE Dependency Isolation

### 3.1 Parallel Inter-Package Build Graph ($G_{\text{pkg}}$) & Pipelined Wave Scheduling

Because $G_{\text{pkg}}$ is strictly acyclic (`E-PKG-CYCLE`), `gift build` and `gift verify` partition the workspace and its transitive dependency closure into topological waves $W_0, W_1, \dots, W_k$:
- **$W_0$:** Embedded `std` (`PkgId(0)`, precompiled `std.gift_iface`, zero build time).
- **$W_d$:** All packages whose direct dependencies lie strictly in $\bigcup_{j < d} W_j$.

#### Work-Stealing Pipelined Compilation (Metadata-First Overlap)

Rather than waiting for upstream package $V$ to finish slow Rust codegen (`P7`) before starting downstream package $U$, Gift pipelines package compilation around `GFI1 v2`:

1. **Phase A (Fast Front-End + `GFI1 v2` Emission):** Package $V$ runs `P0`–`P6` (Tier 1) and emits `V.gift_iface` (`GFI1 v2`) in milliseconds.
2. **Immediate Downstream Unblock:** The moment `V.gift_iface` is written (or fetched from Layer 1 remote CAS), **every** dependent package $U$ in $W_{d+1}$ unblocks and begins `P1`–`P6` in parallel, reading **only** `V.gift_iface` (never $V$'s `.gift` sources or ASTs).
3. **Phase B (Overlapped Backend & Verification):** Concurrently with $U$'s front-end, $V$ executes `P6` Tier 2/3 (`cvc5` -> `GFC1 v2`), `P7` Rust workspace emission (`core_m0` / `dist_m2` / `app_host`), and `P8` Wall 2 `gift-verifier` audit.
4. **Bounded Concurrency & Deterministic Output:** The DAG scheduler is bounded by Class 2 `[limits.build].max_parallel_pkgs` (`0` = host physical cores). Because every package's `GFI1 v2`, `GFTSPAN2`, `GFC1 v2`, and emitted Rust modules are sorted canonically by `GlobalDefId`, build artifacts are **bit-for-bit identical** regardless of thread count (`1` vs. `64`) or execution schedule.

---

### 3.2 Per-Package Effect Budgets & Incremental Compilation Integration

Every dependency edge $U \to V$ in `gift.toml` declares an explicit capability budget $B_{\text{declared}}(U \to V) = (\text{zone}, \text{allow\_effects})$. The default for any dependency without an explicit grant is **`zone = "B", allow_effects = []`** (100% pure — zero network, filesystem, environment, or clock access).

#### Monotonic Transitive Attenuation Law

For every package $U$ with effective capability budget $B_{\text{eff}}(U)$ depending on package $V$:

$$B_{\text{eff}}(U \to V) \;\subseteq\; B_{\text{eff}}(U) \;\cap\; B_{\text{declared}}(U \to V)$$

1. **Zero Privilege Smuggling:** A transitive dependency $W$ reachable via $U \to V \to W$ can **never** acquire an effect not granted along the entire path from the workspace root.
2. **Two-Level Static Enforcement (`check_package_budgets` in `P3.0`):**
   - **Per-Edge Reachable Closure:** Every concrete effect reachable across edge $U \to V$ satisfies $E_{\text{reach}}(U \to V) \subseteq B_{\text{eff}}(U \to V)$.
   - **Whole-Package Dead-Code Ceiling:** Even uncalled functions inside $V$ must satisfy $E_{\text{actual}}(V) \cup E_{\text{trans}}(V) \subseteq B_{\text{root\_ceiling}}(V)$, preventing dormant supply-chain exfiltration payloads from entering the build.
   - Violations emit **`E-SEC-DEP-EFFECT-ESCALATION`** (or **`E-SEC-ZONE-A-EFFECT-VIOLATION`** if a Zone A package touches any host effect).
3. **Caller-Delegated Polymorphic Exemption:** Higher-order library functions with quantified effect rows (`fn map<T, U, ..e>(xs: Vec<T>, f: fn(T) -> U with ..e) -> Vec<U> with ..e`) require **zero** `allow_effects` in the library's budget because `..e` is instantiated strictly by the caller.
4. **Sealed Capability Constructors:** Host effects (`Net.Http`, `Fs.Write`, `Db.Query`, `Env.Read`) have sealed constructors inside `std` (`PkgId(0)`) and `app_host` (L4); third-party packages cannot forge ambient handlers.

#### Seamless Integration With Salsa 2022 & Remote Caching

- Each dependency edge's canonical budget digest `effect_budget_blake3 = BLAKE3("GIFT:PKG:BUDGET:V2\0" || zone || sorted_allow_effects)` is modeled as a **`MEDIUM`-durability Salsa input** (`EffectBudgetInput`).
- **Surgical Invalidation on Budget Edits:** Tightening or widening `allow_effects` in `gift.toml` invalidates **only** `check_package_budgets` and `zone_seam_hash` (`0x30`) — **zero** `.gift` files are re-lexed, re-parsed, or re-verified in Zone A!
- **Budget-Safe Remote CAS:** Layer 1 `GFI1 v2` artifacts are compiled pure of caller budgets and record $V$'s exact actual/transitive effect summary in Section `0x0001` / `0x0002`, so a single cached `V.gift_iface` can be safely reused across multiple consumers with different `B_declared` ceilings while `check_package_budgets` validates each edge in $< 0.1\text{ ms}$.

---

### 3.3 `gift.lock` v2 Integration, 3-Layer Content-Addressed Cache & Zero-RCE Isolation

#### `gift.lock` v2 Cryptographic Pinning & Salsa Verification

`gift.lock` (`version = 2`) binds the entire workspace to exact, offline-verifiable cryptographic digests adhering strictly to `HC-09` (BLAKE3 for non-TCB supply-chain trees/budgets; SHA-256 for Wall 2 / `GFI1 v2` / sysroot):

| Lockfile Field | Algorithm & Domain Tag | Incremental & Security Role |
| :--- | :--- | :--- |
| `archive_blake3` | **BLAKE3** `GIFT:PKG:ARCHIVE:V2\0` | Pins exact compressed package tarball bytes from registry/git. |
| `source_tree_blake3` | **BLAKE3** `GIFT:PKG:TREE:V2\0` | Canonical Merkle root over sorted UTF-8 POSIX paths (`gift.toml` + `src/**/*.gift`, LF-normalized, zero symlinks `E-PKG-SYMLINK`). Primary key for Layer 1 CAS. |
| `effect_budget_blake3` | **BLAKE3** `GIFT:PKG:BUDGET:V2\0` | Pins canonical `(zone, sorted allow_effects)`. Any dependency upgrade requesting a new effect fails closed with **`E-LOCK-BUDGET-DRIFT`** until audited via `gift lock --audit-caps`. |
| `iface_sha256` | **SHA-256** `GIFT:IFACE:HEADER:V2\0` | Pins the 208-byte `GFI1 v2` header. Verified before loading any cached/external `ExternalGfi1` into Salsa `HIGH` durability (`E-LOCK-DRIFT` on mismatch). |
| `sysroot_sha256` | **SHA-256** `GIFT:SYSROOT:BUNDLE:V2\0` | Pins offline `std`, `gift-core-axioms`, and pinned `rustc` LTS (`1.90.0`). |
| `unicode_ver` / `tzdb_blake3` | SemVer + **BLAKE3** | Pins Unicode (`16.0.0`) and `TzDb` across `GFI1 v2`, `GSP2`, and `GFTREC01`. |

**Zero-Network Guarantee:** `gift check`, `gift verify`, `gift test`, and `gift build` **never** open network sockets (`CARGO_NET_OFFLINE=true`). Any missing package or digest mismatch fails closed with `E-LOCK-DRIFT`.

#### 3-Layer Content-Addressed Incremental Build Cache

1. **Layer 1 — Shared `GFI1 v2` & `GFTPC001` Proof Cache (Local + Remote HTTP/S3/OCI CAS):**
   - Key: `BLAKE3("GIFT:CAS:KEY:V2\0" || source_tree_blake3 || sorted_dep_iface_sha256s || toolchain_id || limits_hash)`.
   - Bounded locally by `[limits.build].verify_cache_max_bytes` (default `2 GiB` LRU) and `remote_cache_timeout_ms` (`5_000 ms`).
   - Because downstream keys depend on `dep_iface_sha256` (not `dep_source_tree_blake3`), a body-only edit in `pkg_a` keeps `iface_sha256` unchanged → **100% cache hit** for all 199 downstream packages in CI and across all 100 engineers!
2. **Layer 2 — Effect-Pruned `app_host`, Empty-Crate Elision & `mtime`-Diff Isolation:**
   - `P2/P3` derives `(HostFeatureSet, ZoneMask)` from reachable unhandled effects: Tier 0 (`rt-cli`, zero external crates; bypasses `cargo` when `!ZoneMask.has_zone_a()`), Tier 1 (`rt-codec`), Tier 2 (`rt-sim` synchronous DST), Tier 3 (opt-in async `rt-http-server`, `rt-db-pg`, `rt-durable`, `rt-observe`).
   - Empty crates are elided (`core_m0` emitted iff Zone A exists; `data_m1` iff Zone C; `dist_m2` iff `Durable`/CPS/MPST).
   - `emit_rust_package` writes generated `.rs` / `Cargo.toml` files via `mtime`-preserving content diff: editing a Zone B HTTP handler leaves `core_m0` untouched, skipping both `rustc -p core_m0` and Wall 2 `gift-verifier` completely.
3. **Layer 3 — Shared Global Target Cache (`$GIFT_HOME/target-cache/<SysrootAbiKey>/`):**
   - `SysrootAbiKey = BLAKE3("GIFT:BUILD:ABI:V1\0" || rustc_version_verbose || target_triple || profile || normalized_rustflags || sysroot_sha256)`.
   - Dev/test builds share precompiled `.rlib`s across all worktrees (`[limits.build].dev_cache_max_bytes = 4 GiB` LRU) with auto-probed fast linkers (`mold` → `lld` → `ld` on Linux; `ld_prime` + `split-debuginfo="unpacked"` on macOS; `lld-link` on Windows).
   - **Strict Reproducibility Isolation:** `--release` and `--verify-repro` **never** read `$GIFT_HOME/target-cache`; they compile in an isolated `target/rust-release/` directory with `SOURCE_DATE_EPOCH=0`.

#### Zero-RCE Dependency Quarantine & Wall 2 Independent Audit

| Supply-Chain Attack Vector | Gift v1.0 Defense-in-Depth | Enforcement Layer | Diagnostic |
| :--- | :--- | :--- | :--- |
| `build.rs` / `postinstall` / shell hooks | **Permanently banned.** Zero build scripts exist in Gift. | `gift-pkg` Archive Guard | `E-SEC-PKG-EXEC-HOOK` |
| Procedural macros (`proc-macro`) | **Permanently banned.** Comptime limited to pure, air-gapped, fuel-bounded `P3.75 const` + read-only `std.reflect` in `gift-vm` Role 4 (`with []`). | `gift-pkg` + `P3.75` `gift-vm` | `E-SEC-PKG-EXEC-HOOK`, `E-REFLECT-CONST-FUEL-EXCEEDED` |
| Foreign payloads (`.rs`, `.c`, `.sh`, `.so`, `.dll`, `.wasm`) | **Rejected** in all registry/git packages; archives may contain strictly `gift.toml` and `src/**/*.gift`. | `gift-pkg` Archive Guard | `E-SEC-PKG-NON-GIFT-FILE` |
| Tarball symlinks / `..` path traversal | **Rejected** during extraction and `source_tree_blake3` Merkle hashing. | `gift-pkg` + `P0.5` | `E-PKG-SYMLINK` |
| Transitive FFI / `unsafe` Rust | **Banned.** Native L4/FFI bindings are strictly **root-only** via `trusted_native.lock` (`[workspace.policy] allow_ffi = true`). | `P0.5` + `gift.lock` v2 | `E-SEC-TRANSITIVE-FFI` |
| Compiler bug / tampered codegen bypassing effect budgets | **Wall 2 Independent Audit:** `gift-verifier` (`#![forbid(unsafe_code)]`, `{syn, sha2}` only) audits `core_m0::pkg_<name>::*` against `CoreM0CapTable` (`#![no_std]`, `-F unsafe_code`, banning `std::net`/`fs`/`env`/`process`/`ffi`/`extern`) and runs `cap_audit` on Zone B/C modules. | `P8` Wall 2 (`verify_wall2`) | `E-TCB-CAP-BREACH`, `E-VER-WALL2-REJECT` |

---

## 4. Diagnostic Registry Alignment & Constitutional Audit Scorecard

### 4.1 Complete Module, Name Resolution, Visibility & Supply-Chain Diagnostic Matrix

All codes conform strictly to `gift.diag.v1` NDJSON (`44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md`), preserving orthogonal namespaces and tombstone-only stability:

| Code ID | Pass | Patch | `spec_immutable` | Trigger Condition |
| :--- | :---: | :---: | :---: | :--- |
| `E-MOD-001` | `P1.0` | `Man` | `false` | Attempting to import binary entrypoint `src/main.gift` (`<pkg>::__bin`). |
| `E-MOD-002` | `P0.5` | `MA` | `false` | Forbidden `mod.gift` file detected (use sibling `<dir>.gift` facade). |
| `E-MOD-003` | `P0.5` | `MA` | `false` | Directory or `.gift` filename stem violates `LowerIdent` (`snake_case`). |
| `E-MOD-004` | `P0.5` | `Man` | `false` | Local module or dependency attempts to shadow reserved `std` (`PkgId(0)`). |
| `E-MOD-005` | `P1.0` | `Man` | `false` | Local `src/<name>` shadows a declared `[dependencies]` alias. |
| `E-MOD-006` | `P0.5` | `MA` | `false` | Wildcard glob import `use foo.*` encountered (explicit import lists required). |
| `E-MOD-REEXPORT-CYCLE` | `P1.0` | `Man` | `false` | Cycle detected in intra-package re-export graph $G_{\text{reexport}}$. |
| `E-PKG-CYCLE` | `P0.5` | `Man` | `false` | Cycle detected in inter-package dependency graph $G_{\text{pkg}}$. |
| `E-PKG-SYMLINK` | `P0.5` | `Man` | `true` | Symlink or path-traversal entry detected in package source tree or archive. |
| `E-PKG-CONFLICT` / `E-PKG-MAJOR-SPLIT-REQUIRED` | `P0.5` | `Man` | `false` | MVS constraint conflict (PubGrub chain) or unauthorized major-version diamond. |
| `E-VIS-001` | `P1.0` | `Man` | `false` | Re-export widens visibility beyond original (outside same-pkg `export(pkg)` facade promotion). |
| `E-VIS-DESIGN-PRIVATE` | `P1.0` | `Man` | `false` | Accessing unmarked `design` field or private helper outside its `design` block. |
| `E-VIS-WORKSPACE-ESCAPE` | `P1.0` | `Man` | `true` | External `registry`/`git` consumer references an `export(workspace)` symbol. |
| `E-VIS-PRIVATE-TYPE-IN-EXPORT` | `P1.0` | `Man` | `false` | Exported signature leaks a type, effect, or bound of strictly lower visibility. |
| `E-VIS-FACADE-BYPASS` | `P1.0` | `MA` | `false` | External package deep-imports internal submodule of a `facade_only = true` package. |
| `E-RES-UNRESOLVED-NAME` | `P1.0` | `MI` | `false` | Identifier does not resolve in `TypeNS` or `ValueNS` (emits edit-distance $\le 2$ fix). |
| `E-RES-DUPLICATE-DEF` | `P1.0` | `Man` | `false` | Duplicate top-level item in the same `(ModPath, Namespace)`. |
| `E-RES-DUPLICATE-IMPORT` | `P1.0` | `MA` | `false` | Two `use` imports bind the same local name without `as` disambiguation. |
| `E-RES-SHADOW-IMPORT` | `P1.0` | `Man` | `false` | Local top-level definition collides with an imported symbol in the same module. |
| `E-RES-SHADOW-SPEC-PRELUDE` | `P1.0` | `Man` | `true` | `SpecParam` or ghost binding inside `spec` shadows `old`, `sum`, `idempotent`, etc. |
| `E-RES-SHADOW-LOCAL` | `P1.0` | `MA` | `false` | Local `let`/`var`/pattern binding shadows an enclosing parameter or outer local. |
| `E-TYP-ALIAS-CYCLE` | `P1.0` | `Man` | `false` | Cycle in transparent `type` alias graph $G_{\text{alias}}$. |
| `E-TYP-ERR-EMBED-CYCLE` | `P1.0` | `Man` | `false` | Cycle in nominal error-embedding graph $G_{\text{embed}}$ (`\| ..SubErr`). |
| `E-CONST-CYCLE` | `P3.75` | `Man` | `false` | Cycle in `const let` / `const fn` initializer graph $G_{\text{const}}$. |
| `E-LOCK-DRIFT` | `P0.5` | `Man` | `true` | `gift.lock` v2 missing package, `archive_blake3`/`source_tree_blake3`/`iface_sha256` mismatch. |
| `E-LOCK-BUDGET-DRIFT` | `P0.5` | `Man` | `true` | Dependency upgrade requests new effect or zone elevation not approved in `gift.lock` v2. |
| `E-SEC-DEP-EFFECT-ESCALATION` | `P3.0` | `Man` | `true` | Dependency uses effect outside monotonic attenuated budget $B_{\text{eff}}(U \to V)$. |
| `E-SEC-PKG-EXEC-HOOK` / `E-SEC-PKG-NON-GIFT-FILE` / `E-SEC-TRANSITIVE-FFI` | `P0.5` | `Man` | `true` | Zero-RCE `gift-pkg` Archive Guard rejection (`build.rs`, proc-macro, foreign files, transitive FFI). |
| `E-TCB-CAP-BREACH` | `P8` | `Man` | `true` | Wall 2 `gift-verifier` detects unauthorized capability or `unsafe` in generated Rust. |

### 4.2 Supreme Audit Constitution Verification Scorecard

| Constitutional Law | Verdict | Evidence in This Document |
| :--- | :---: | :--- |
| **Law 2 (Pure Design Only)** | **PASS** | Zero Rust implementation files; formal math, wire tables, and declarative query contracts only. |
| **Laws 4, 5, 6, 7 (0 `@`, 7 Constructs, 30 Keywords, `UpperIdent`/`LowerIdent`)** | **PASS** | Contextual `pkg`/`workspace` & contextual `spec` prelude (`old`, `sum`, `idempotent`); strict `TypeNS`/`ValueNS` separation (§1.2–1.3). |
| **Law 9 (Zero Magic Numbers)** | **PASS** | All LRU/debounce/worker/cache limits parameterized in Class 2 `gift.toml [limits.*]`; Class 1 invariants mathematically separated (§2.1, §3.3). |
| **Law 12 & `HC-03`/`HC-09` (Wall 2 `{syn, sha2}` & Crypto Split)** | **PASS** | SHA-256 strictly for Wall 2, `GFI1 v2` 208B header, and `sysroot_sha256`; BLAKE3 strictly for `api_hash`, `impl_hash`, `gift.lock` v2, and CAS (§2.3, §3.3). |
| **Law 22 (Zero-RCE Supply Chain & Air-Gapped Comptime)** | **PASS** | Zero `build.rs`/proc-macros, `gift-vm` Role 4 `eval_const_item`, monotonic effect budgets, `gift.lock` v2 pinning, Wall 2 `CoreM0CapTable` (§3.2–3.3). |
| **Law 25 (Zero-Drift SSOT)** | **PASS** | 100% aligned with M33 Doc 16 (`GFI1 v2` 208B), M36 Doc 39 (ACI `! E1 \| E2`, `CanonTag`), M36 Doc 42 (`spec` prelude), and M36 Doc 44 (`gift.diag.v1`). |
