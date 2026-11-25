# 84. Gift v1.0 Irreversible Lock A21: Module System, Visibility, Cycle Ban & Re-Export Contract

> **Milestone:** 41 — Pure Design Only (Zero Rust Implementation)  
> **Problem Solved:** Class A — **A21** (Irreversible Module System, Visibility, Cycle Ban & Re-Export Contract)  
> **Constitutional Budget:** **`+0` global keywords** (frozen at 30; `super` and `pkg` are contextual visibility qualifiers strictly inside `export(...)`), **`+0` `@` tokens** (`E-LEX-NO-AT`), **`+0` top-level constructs** (frozen at 7: `use, type, effect, fn, handle, spec, design`), **`+0 LOC` / `+0 crates` Wall 2 TCB** (`{syn, sha2}` untouched — module graph construction, visibility reachability, cycle rejection, and coherence verification execute in `gift-check` phases `P0.5`–`P2` outside Wall 2).  
> **Constitutional Lineage:** `00_SUPREME_AUDIT_CONSTITUTION.md` (Laws 1–9, 12–16, 21–23, 25), `Doc 04` (`GFI1 v2` Binary Interface), `Doc 15` (`coherent handle` Open-World Coherence), `Doc 16` (Module/Workspace Ecosystem — **§1.2 & §1.3 superseded and locked here**), `Doc 44` (`gift.diag.v1` Diagnostic Constitution), `Doc 48` (Salsa 2022 Incremental Engine & `GFI1 v2`), `Doc 65` (Recursive Types & Arenas), `Doc 68` (`std.prelude`, `fn main()` & `export use`), `Doc 77` (`P3.75 const let` Acyclicity), `Doc 79` (`gift check --semver`), `Doc 81` (Frozen 169-Production EBNF).

---

## 0. Executive Charter: Why Module Resolution, Visibility, Acyclicity & Coherence Are v1.0-Irreversible

### 0.1 Why These Four Contracts Cannot Be Changed Post-v1.0

Every mainstream language regrets at least one v1.0 module-system mistake that becomes permanently unfixable once an ecosystem publishes packages:
1. **Boilerplate & Dual-Layout Fragmentation (Rust `mod.rs` vs. `foo.rs`, JS `index.js`):** Allowing multiple filesystem encodings for the same module forces teams and AI agents to maintain redundant `mod.rs` declarations, creates editor tab clutter, and fractures tooling assumptions.
2. **Wildcard Glob Imports (`use foo::*`, `from bar import *`):** Globs destroy single-file symbol provenance for both human reviewers and LLM coding agents, break Salsa incremental early cutoff, and turn **Minor** upstream API additions into silent downstream name-collision breaks.
3. **Cyclic Module Imports (Rust intra-crate cycles, Java/TypeScript circular imports):** Permitting cycles across files destroys deterministic compile-time constant initialization order, forces complex fixed-point cycle recovery in incremental compilers, and makes modular Assume-Guarantee SMT verification vulnerable to circular proof assumptions.
4. **Leaky Visibility & Fragile Diamond Dependencies:** Allowing private types to leak into public signatures, or allowing incompatible major versions to collide in a global trait/effect coherence table, poisons published APIs and makes ecosystem upgrades impossible to automate.

**Gift v1.0 permanently locks all four dimensions under Class A21:**
- **1 File = 1 Module** with deterministic root resolution and a permanent syntactic + semantic ban on wildcard globs (`E-MOD-NO-GLOB`).
- **4-Tier Visibility Lattice** (`private ⊏ export(super) ⊏ export(pkg) ⊏ export`) with strict signature reachability (`E-MOD-VIS-LEAK`) and the `export type T = opaque U` encapsulation firewall.
- **Strict Global & Intra-Package Acyclic Module Graph (`E-MOD-CYCLE`)** verified via deterministic Tarjan SCC at `P0.5`, keeping mutually recursive types cleanly co-located inside a single module.
- **Transparent `export use` Re-Exports, `gift.lock` v2 MVS Diamond Unification / Major-Split Isolation, and Per-`PkgId(name, major)` Open-World Coherence** with zero orphan collisions.

### 0.2 Permanent 25-Point Supreme Audit Constitution Compliance

| Law | Constitutional Requirement | Enforcement in Lock A21 |
| :--- | :--- | :--- |
| **Law 1** | Zero-Fear-of-Backend-Complexity | Tarjan SCC cycle witness minimization, reachability closure, MVS/PubGrub diamond explanation, and Robinson coherence unification live 100% in `gift-check` / `gift-pkg`; authors write zero `mod` boilerplate or coherence annotations. |
| **Law 2** | Pure Design First | Pure formal specification & contract lock; zero Rust implementation code authored. |
| **Law 3** | Full Knowledge & Rationale Preservation | All irreversible design trade-offs and superseded M33 rules are recorded in `ADR-M41-A21-01`..`ADR-M41-A21-05` and §7. |
| **Law 4** | Zero-`@` Surface | `0` `@` tokens; visibility uses `export`, `export(super)`, `export(pkg)`; opaque boundaries use `type T = opaque U`. |
| **Law 5** | 7 Irreducible Top-Level Constructs | `0` new constructs; `export use` reuses `Vis? UseDecl` in `TopItem`. |
| **Law 6** | Exact 30 Frozen Global Keywords | **`+0` global keywords** (frozen at 30); `super` and `pkg` are contextual identifiers only inside `export(...)`. |
| **Law 7** | Lexer-Enforced Naming Constitution | Module stems strictly match `LowerIdent` (`snake_case`); types/effects match `UpperIdent`, eliminating module-vs-type path ambiguity at the lexer level. |
| **Law 8** | Clean Operators & Call-Site `var` | Zero new sigils; `.` is the sole path separator across modules, items, and fields. |
| **Law 9** | Zero Arbitrary / Magic-Number Limits | Zero arbitrary limits on module depth, re-export chain length (acyclic DAG guarantees termination), or package count. |
| **Law 12** | Dual-Wall & `{syn, sha2}` Wall 2 Hygiene | Module resolution, visibility, cycle checks, and coherence run in `P0.5`–`P2` outside Wall 2; **`+0 LOC` Wall 2 TCB**. |
| **Law 13** | Strict Evidence Lattice (`Proven > Dst > Trust`) | Strict module acyclicity guarantees modular Assume-Guarantee SMT proofs cannot form cross-module circular justifications. |
| **Law 14** | 3-Zone / 6-Layer Isolation | Major-split packages isolate into disjoint `core_m0::pkg_<name>_v<major>::*` namespaces; `gift.lock` v2 pins `effect_budget_blake3`. |
| **Law 19** | Fast Incremental Compilation & Sub-50ms LSP | Acyclic `G_mod` + zero globs guarantees bounded topological invalidation and `GFI1 v2` 4-hash Salsa early cutoff. |
| **Law 21** | Zero-Downtime Rolling Evolution | `export use` preserves canonical `GlobalDefId` and wire identity; internal file refactors behind a facade are `PATCH`-level (`Doc 79` Rule F5). |
| **Law 22** | Zero-RCE Supply Chain | `gift.lock` v2 pins 3 domain-separated `BLAKE3` digests per package (`source_tree`, `gfi1_iface`, `effect_budget`); symlinks banned (`E-PKG-SYMLINK`). |
| **Law 23** | Human-AI Co-Authoring & Diagnostics | Zero wildcards (`E-MOD-NO-GLOB`) guarantee O(1) symbol provenance per file; every diagnostic emits `gift.diag.v1` JSON with `MachineApplicable` patches. |
| **Law 25** | 100% Zero-Drift SSOT Archive | Explicit SSOT reconciliation ledger (§7) syncs `APPENDIX_A_FROZEN_EBNF.ebnf`, `Doc 16`, `Doc 44`, `Doc 68`, `Doc 77`, `Doc 79`, and `Doc 81`. |

---

## 1. Module & Package Namespace Resolution Algorithm

### 1.1 Deterministic Filesystem-to-Module Bijection (1 File = 1 Module)

Gift establishes a **strict mathematical bijection** between a package's `src/` directory tree and its module namespace. There is **no `mod foo;` declaration syntax** and **no `mod.gift` / `index.gift` directory-index file**.

| Filesystem Path (Relative to Package Root) | Canonical Module Path | Role & Rules |
| :--- | :--- | :--- |
| `src/lib.gift` | `<pkg>` (Package Root Facade) | Root library module; defines the package's public facade and `export use` re-exports. Optional for pure binary packages. |
| `src/main.gift` | `<pkg>::__bin` (Binary Entrypoint) | Executable entrypoint containing `fn main()`. **Strictly non-importable** by any module (`E-MOD-MAIN-IMPORT`). May import from `<pkg>` (`src/lib.gift` and internal `export(pkg)` modules). |
| `src/orders.gift` | `<pkg>.orders` | Top-level module `orders`. |
| `src/orders/pricing.gift` | `<pkg>.orders.pricing` | Child module `pricing` whose immediate parent is `<pkg>.orders` (if `src/orders.gift` exists) or virtual namespace parent `<pkg>.orders` (if `src/orders.gift` is absent). |
| `src/orders.gift` **+** `src/orders/pricing.gift` | `<pkg>.orders` **+** `<pkg>.orders.pricing` | **Explicitly Allowed.** `src/orders.gift` is the parent module and `src/orders/pricing.gift` is its child module—zero `mod.gift` boilerplate required. |
| `src/orders/mod.gift` (or `src/mod.gift`) | **BANNED** | Hard layout error **`E-MOD-NO-MOD-FILE`** at `P0.5`. Eliminates editor tab clutter and dual-layout ambiguity permanently. |
| `src/Orders/Pricing.gift` or `src/my-mod.gift` | **BANNED** | Hard naming error **`E-MOD-BAD-IDENT`** at `P0.5`. Every directory name and `.gift` stem (excluding `.gift`) MUST match `LowerIdent` (`[a-z][a-z0-9_]*`, lowercase ASCII `snake_case`) and MUST NOT be a frozen global keyword (`Doc 81`). |
| Symlinks inside `src/` | **BANNED** | Hard security/determinism error **`E-PKG-SYMLINK`** at `P0.5`. |
| Case-colliding paths (e.g., `src/foo.gift` vs. existing macOS/Windows case-folded sibling) | **BANNED** | Guaranteed impossible for valid `LowerIdent` stems (strictly lowercase ASCII), with defensive `P0.5` check **`E-MOD-CASE-COLLISION`** for non-ASCII or malformed paths. |

#### Virtual Parent Namespace Rule
If `src/orders/pricing.gift` and `src/orders/tax.gift` exist **without** a `src/orders.gift` file:
- The compiler synthesizes an empty **virtual namespace node** `<pkg>.orders` in the module tree.
- `<pkg>.orders` has no items of its own, cannot be imported as a value/type, and serves as the shared parent node `parent(<pkg>.orders.pricing) == parent(<pkg>.orders.tax) == <pkg>.orders` for `export(super)` visibility (§2.1).
- Adding `src/orders.gift` later attaches concrete items and `export use` facades to that exact node without breaking any child paths.

### 1.2 Frozen Grammar & Exact `use` Import Rules

To preserve the **30 frozen global keywords** (Law 6) and **LL(2)/$O(N)$ grammar** (`Doc 81`), `Vis` and `UseDecl` are locked as:

```ebnf
TopItem         ::= Vis? ( UseDecl
                         | TypeDecl
                         | ( "extern" StrLit )? EffectDecl
                         | FnDecl
                         | "coherent"? HandleDecl
                         | SpecDecl
                         | DesignDecl
                         | ConstLetDecl )
                  | DecideDecl

(* `super` and `pkg` are contextual qualifiers accepted ONLY inside `export(...)` *)
Vis             ::= "export" ( "(" ( "super" | "pkg" ) ")" )?

(* `export use` re-exports reuse `Vis? UseDecl` — zero wildcard `*` production *)
UseDecl         ::= "use" Ident UseCont Semi
UseCont         ::= "." ( Ident UseCont | "{" UseItem ( "," UseItem )* ","? "}" )
                  | "as" Ident
                  | (* empty *)
UseItem         ::= Ident ( "as" Ident )?
```

#### Legal `use` Forms & Semantics

| Surface Syntax | Binding Introduced in Current Scope | Allowed Targets |
| :--- | :--- | :--- |
| `use orders.pricing.calc_total` | `calc_total` → `GlobalDefId` | Item (`type`, `effect`, `fn`, `const let`, `design`, `spec`) |
| `use orders.pricing.calc_total as total` | `total` → `GlobalDefId` | Item with local alias (alias must obey Law 7 casing: `UpperIdent` for types/effects/designs, `LowerIdent` for fns/consts/modules) |
| `use orders.pricing.{TaxRate, calc_total as total}` | `TaxRate`, `total` → respective `GlobalDefId`s | Braced flat item list (1 level deep; nested `{a.{b}}` is intentionally excluded from `UseItem` to keep imports scannable and `gift fmt`-canonical) |
| `use orders.pricing` | `pricing` → module namespace alias | Module (enables qualified calls `pricing.calc_total(...)`) |
| `use orders.pricing as pr` | `pr` → module namespace alias | Module with short alias (`pr.calc_total(...)`) |
| `use orders.pricing.*` | **SYNTAX + SEMANTIC ERROR** | Permanently banned (**`E-MOD-NO-GLOB`**, §1.3) |

#### Exact 5-Step Namespace Resolution Algorithm (`P1.0`)

Given a `use` path $p_0 . p_1 . \dots . p_k$ inside module $M$ belonging to package $P = \texttt{PkgId}(\text{name}_P, \text{major}_P)$:

1. **Step 1 — Root Segment Classification (`p_0`):**
   - **Rule R1 (`std` Reserved Root):** If $p_0 = \texttt{"std"}$, resolve root to embedded offline standard library `PkgId("std", 0)`. Declaring `src/std.gift`, `src/std/`, or `[dependencies] std = ...` is a hard error (**`E-MOD-RESERVED-STD`**).
   - **Rule R2 (Declared Dependency Alias):** Check $P$'s `[dependencies]` table in `gift.toml` (keys normalized to `LowerIdent`). If $p_0$ matches an alias `dep`, resolve root to the `PkgId(dep_name, dep_major)` pinned in `gift.lock` v2.
   - **Rule R3 (Local Package Root):** Check $P$'s own `src/` filesystem tree for `src/<p_0>.gift` or `src/<p_0>/`, OR an item exported at `src/lib.gift` (when $M \neq \texttt{src/lib.gift}$).
   - **Rule R4 (Zero Root Shadowing):** If $p_0$ matches **both** a `[dependencies]` alias (R2) **and** a local `src/<p_0>` module (R3), fail immediately at `P0.5` with **`E-MOD-ROOT-SHADOW`**. Neither silently wins.
   - **Rule R5 (Unresolved Root):** If $p_0$ matches none of R1–R3, emit **`E-MOD-UNRESOLVED-PATH`** with edit-distance suggestions from `std`, `[dependencies]`, and `src/`.

2. **Step 2 — Deterministic Segment Traversal (`p_1 .. p_{k-1}`):**
   - For an external package $Q \neq P$:
     - If $Q$ declares `[package.policy] facade_only = true` (default in monorepo workspaces), external paths may only traverse `src/lib.gift` (`Q.<Item>`) or explicitly listed `public_submodules` in $Q$'s `GFI1 v2` manifest; deep-importing internal submodules fails with **`E-VIS-FACADE-BYPASS`**.
     - Traverse $Q$'s `GFI1 v2` TLV `0x0001` export table (which contains **only** `export` items; `private`, `export(super)`, and `export(pkg)` items are never emitted into external `GFI1 v2`).
   - For the local package $P$:
     - Traverse the local module tree `M_tree(P)` following filesystem modules and `export use` / `export(pkg) use` / `export(super) use` re-export edges (guaranteed acyclic by §3.1).

3. **Step 3 — Visibility Access Gate at Terminal Segment (`p_k`):**
   - Let $D$ be the resolved declaration (or re-export binding) in defining/re-exporting module $M_{\text{def}}$ with visibility $V$.
   - Verify $\text{CanAccess}(M, M_{\text{def}}, V)$ per §2.1. If false, emit **`E-MOD-VIS-DENIED`** naming the exact required tier (`export(super)`, `export(pkg)`, or `export`).
   - If $p_k$ traverses a re-export `export use`, record the transparent link to the underlying canonical `GlobalDefId = (PkgId_orig, OrigModulePath, DefId)` (§4.1).

4. **Step 4 — Local Scope Collision & Prelude Shadowing Rules:**
   - Every `use` binding in module $M$ enters $M$'s top-level lexical scope.
   - **Duplicate / Conflicting Imports (`E-MOD-IMPORT-COLLISION`):** Two `use` declarations in $M$ binding the same local name `X` (even if they resolve to the same `GlobalDefId`), or a `use` binding colliding with a local top-level `type`/`fn`/`effect`/`const let`/`design` named `X` in $M$, is a hard error (**`E-MOD-IMPORT-COLLISION`**). Disambiguate with `as Alias`.
   - **Prelude Shadowing (`Doc 68`):** Items from the frozen `std.prelude` (e.g., `Option`, `Outcome`, `List`, `Never`) live in the outer prelude layer; a local declaration or explicit `use` in $M$ may shadow a prelude item cleanly with an optional advisory lint, while `std.prelude` itself cannot be mutated.
   - **Design-Scope Restriction:** `export use` inside a `design D { ... }` block is rejected at `P1.0` (**`E-VIS-REEXPORT-IN-DESIGN`**, `Doc 81`); private `use` inside `design` is permitted for local readability only.

5. **Step 5 — Canonical `GlobalDefId` Emission:**
   - Every resolved symbol lowers to an immutable, globally unique identity:
     $$\texttt{GlobalDefId} \;=\; \big(\,\texttt{PkgId}(\text{pkg\_name}, \text{major}),\; \texttt{ModulePath},\; \texttt{DefIndex}\,\big)$$
   - All downstream phases (`P2` type/effect checking, `P3.75 const let`, `P6` SMT verification, `CoherenceIndex`, and `GFI1 v2` serialization) key exclusively on `GlobalDefId`, never on import alias strings.

### 1.3 Permanent Ban on Wildcard Glob Imports (`E-MOD-NO-GLOB`)

Wildcard imports (`use foo.*`, `use foo.bar.*`, `export use foo.*`) are **permanently banned** in Gift v1.0. Even though `UseCont` / `UseItem` contain no `*` production, the parser includes a dedicated recovery rule for `.*` after `use` so it emits the exact, targeted diagnostic **`E-MOD-NO-GLOB`** (never a generic syntax error), accompanied by a `gift-lsp` / `gift check --json` `MachineApplicable` quick-fix that expands `.*` into the exact referenced symbol list `use foo.{A, B}`.

**Why this ban is irreversible and load-bearing:**
1. **O(1) Human & AI-Agent Locality (Law 23):** Reading a single `.gift` file tells both a human reviewer and an LLM agent the exact origin of every non-prelude identifier without indexing the entire repository or external dependency graph.
2. **SemVer Minor-Addition Soundness (`Doc 79` Rule F2):** In languages with glob imports (Rust, Java, Python), adding a new public function `export fn parse()` to `pkg_a` in a Minor release `1.3.0` silently breaks downstream code that wrote `use pkg_a.*; use pkg_b.*;` (ambiguity error). Banning globs makes additive `export` items **mathematically guaranteed Minor-safe**.
3. **Salsa 2022 Early Cutoff Precision (Law 19):** With explicit imports, a module's dependency set is the exact finite set of named symbols in its `use` header. Adding or removing unrelated exports in `orders.pricing` produces zero re-typechecks in callers that do not name them.

---

## 2. The 4-Tier Visibility Lattice & Reachability Soundness

### 2.1 The Total-Order 4-Tier Visibility Lattice

Every top-level item (`use`, `type`, `effect`, `fn`, `spec`, `design`, `const let`) and every record field carries one of **four totally ordered visibility tiers**:

$$\texttt{private} \;\sqsubset\; \texttt{export(super)} \;\sqsubset\; \texttt{export(pkg)} \;\sqsubset\; \texttt{export}$$

| Tier | Surface Syntax | Visibility Scope $\text{Scope}(M, V)$ for Item Defined in Module $M$ of Package $P$ | Emitted in External `GFI1 v2`? | Primary Engineering Use Case |
| :---: | :--- | :--- | :---: | :--- |
| **0** | *(unmarked)* `private` | Strictly inside module $M$ itself. *(Exception: inside `design D { ... }`, unmarked fields/`var` state are **design-private**—invisible even to sibling functions in the same `.gift` file outside `design D`, enforcing Zone A/R5 state encapsulation.)* | **No** | Local helper functions, internal representation types, `design` state fields. |
| **1** | `export(super)` | Visible to the immediate parent module $\text{parent}(M)$ and all modules in the subtree rooted at $\text{parent}(M)$ (i.e., $\text{parent}(M)$ and all sibling/cousin submodules under the same directory). **Rejected at package root** (`src/lib.gift`, `src/main.gift`) with **`E-MOD-SUPER-AT-ROOT`**. | **No** | Cohesive multi-file subsystems (e.g., `src/ledger/wal.gift` and `src/ledger/index.gift` collaborating tightly under `src/ledger.gift` without exposing internals to `src/billing.gift`). |
| **2** | `export(pkg)` | Visible to all modules within the same `PkgId` ($P$'s `src/**` tree, including `src/main.gift` and `spec` tests). Invisible to all external packages. | **No** | Cross-subsystem package internals shared across bounded contexts inside one package. |
| **3** | `export` | Publicly visible to all modules in $P$ and to all downstream packages depending on $P$ (subject to `[package.policy] facade_only` if enabled). | **Yes** (`0x0001`) | Stable, SemVer-governed public API (`gift check --semver`, `Doc 79`). |

#### Formal Access Predicate
Let $\text{ancestor\_or\_eq}(A, B)$ hold iff module path $A$ is a path prefix of $B$ (including $A = B$). A caller module $C$ in package $P_C$ may access an item $D$ with visibility $V$ declared in module $M$ of package $P_M$ iff:

$$\text{CanAccess}(C, M, V) \;\iff\; \begin{cases}
P_C = P_M \;\land\; C = M & \text{if } V = \texttt{private} \\
P_C = P_M \;\land\; \text{ancestor\_or\_eq}(\text{parent}(M),\, C) & \text{if } V = \texttt{export(super)} \\
P_C = P_M & \text{if } V = \texttt{export(pkg)} \\
\texttt{true} \quad (\text{subject to } \texttt{facade\_only} \text{ if } P_C \neq P_M) & \text{if } V = \texttt{export}
\end{cases}$$

*(Note on `coherent handle`: Global `coherent handle` declarations do **not** take a `Vis` modifier—they are unconditionally active across the whole program and always emitted in `GFI1 v2` TLV `0x0002` to guarantee global coherence soundness; see §4.3.)*

### 2.2 Strict Reachability & Anti-Leakage Law (`E-MOD-VIS-LEAK`)

A module MUST NEVER expose a narrower-visibility symbol in a wider-visibility signature. At `P1.5` (immediately after name resolution and before body typechecking), `gift-check` enforces the **Strict Reachability Invariant**:

> **Reachability Law (`E-MOD-VIS-LEAK`):** For every declaration $D$ in module $M$ with effective visibility $V_{\text{eff}}(D)$ (the supremum of $D$'s declared visibility and any `export use` facade that re-exports $D$), every symbol $S$ appearing in any **exposed signature position** of $D$ must satisfy:
> $$\text{Scope}\big(M,\, V_{\text{eff}}(D)\big) \;\subseteq\; \text{EffectiveScope}(S)$$
> where $\text{EffectiveScope}(S)$ is the union of $S$'s declared visibility scope and all `export use` re-export scopes that make $S$ publicly nameable. If any exposed symbol $S$ violates this inclusion, compilation fails with **`E-MOD-VIS-LEAK`**.

#### Exhaustive Signature Position Audit Table

| Declaration Kind | Checked Exposed Positions (Must Satisfy $\supseteq \text{Scope}(V_{\text{eff}}(D))$) | Unchecked / Encapsulated Positions |
| :--- | :--- | :--- |
| `fn` / `const fn` | Parameter types, default-arg expressions' referenced public symbols, return type, `! E` error union arms, `with Eff` effect row atoms, generic type/effect bounds. | Function body (`Block`), local `let` bindings. |
| `type T = { ... }` (Record) | Generic bounds; types of **exported fields** (each field $f$ checked against $\min(V_{\text{eff}}(T), V(f))$); `when` refinement predicate symbols if `T` is constructible outside $M$. | Types of **`private` fields** (or `export(super)` fields when $T$ is `export` — external callers cannot name, construct, or destructure those fields without `..`). |
| `type T = \| A \| B` (Sum) | Generic bounds; **all** variant payload types (sum variants inherit $T$'s visibility—Gift has no per-variant visibility). | None (use `opaque` wrapper if variant payloads must stay private). |
| `type T = U` (Transparent Alias) | Generic bounds; the aliased `TypeRef` `U` itself (and all its constituent types). | None—transparent aliases cannot hide private types (`E-MOD-VIS-LEAK`). |
| `type T = opaque U` (Opaque Type) | Generic bounds and explicitly exported `when` refinement predicates. | **Underlying type `U` is SEALED** (exempt from `E-MOD-VIS-LEAK`—see §2.3). |
| `effect E { ... }` | Super-effect bounds (`: Bound`), all method signatures (`fn`), associated `const` types. | Default method bodies. |
| `design D { ... }` | `export` / `export(pkg)` / `export(super)` methods, `on` event payload types, public `states {}` names. | Unmarked design-private fields and `var` state, private helper methods. |
| `const let c: T = e` | Type annotation `T` (mandatory on all non-private `const let`, `Doc 77`). | Private helper `const fn`s invoked inside `e` (since `e` evaluates to a canonical value at `P3.75`). |
| `spec` (exported) | Referenced types, functions, and effects in `requires` / `ensures` / `invariant` clauses. | Private proof witness lemmas. |

#### Diagnostic Example (`E-MOD-VIS-LEAK`)
```gift
// src/ledger.gift
type RawAccountId = U64                     // private to `ledger`

export fn open_account(id: RawAccountId)    // ERROR E-MOD-VIS-LEAK:
                                            // `export fn open_account` exposes `private` type `RawAccountId`
                                            // Help: widen `RawAccountId` to `export`, or wrap it in
                                            //       `export type AccountId = opaque RawAccountId`
```

### 2.3 Opaque Type Boundary Rules (`export type T = opaque U`)

`export type T = opaque U` is Gift's **sole, zero-cost nominal encapsulation firewall**. It allows a module to export an abstract type `T` while keeping its underlying representation `U` completely `private` (or `export(super)` / `export(pkg)`).

1. **Nominal Identity & Representation Sealing:**
   - Outside its defining module $M$, `T` is an **abstract nominal type** (`GlobalDefId(P, M, T)`).
   - `T` and `U` are **never** implicitly convertible, even inside $M$ (inside $M$, explicit construction `T(u)` and unwrapping `t.inner`—or pattern matching `let T(u) = t`—make representation crossings auditable and zero-cost).
   - Outside $M$, attempting `T(u)`, `t.inner`, or accessing fields/variants of `U` fails with **`E-MOD-OPAQUE-ACCESS`**.
2. **Visibility Firewall (`E-MOD-VIS-LEAK` Exemption):**
   - `export type AccountId = opaque RawAccountId` is **100% legal** even when `RawAccountId` is `private` (or contains private types from `export(super)` submodules).
   - `GFI1 v2` emits `AccountId` as an opaque nominal handle in TLV `0x0001` **without** emitting `RawAccountId`'s structure.
3. **What Crosses the Opaque Boundary (Compiled Summary Only):**
   - **Explicit API:** `export fn` constructors/methods, `export` `when` refinement invariants, and explicitly declared/derived `coherent handle` instances (e.g., `derive(Eq, Ord, Hash, Codec)`).
   - **Auto-Summarized ABI Metadata (`GFI1 v2` TLV `0x0003`):** Zone A/B/C eligibility (`is_zone_a_safe`), MVS-2A value/copy/linear-resource classification, and stack-size upper bound. Changing `U` in a way that demotes `T` from Zone A to Zone B or breaks `Codec` wire layout is still caught mechanically by `gift check --semver` (`Doc 79` Plane 2 & Plane 3).
   - **Zero-Cost Lowering:** `opaque U` lowers to `#[repr(transparent)] struct T(U);`—zero heap allocation, zero runtime wrapper overhead, identical memory layout to `U`.
4. **No Accidental Leakage via `coherent handle`:**
   - `T` does **not** automatically inherit `U`'s `coherent handle` implementations (e.g., if `U = U64` has `Ord` and `Add`, `AccountId = opaque U64` does **not** inherit `Add` unless explicitly implemented or derived). This prevents invalid domain operations like adding two `AccountId`s while preserving full `U64` performance.

---

## 3. Strict Acyclic Module Graph (`E-MOD-CYCLE`)

### 3.1 Formal Graph Definition & Deterministic Tarjan SCC Rejection (`P0.5`)

> **Irreversible Acyclicity Law (`E-MOD-CYCLE`):** Both the **inter-package dependency graph** $G_{\text{pkg}}$ and the **intra-package module dependency graph** $G_{\text{mod}}$ MUST be strictly acyclic Directed Acyclic Graphs (DAGs). **Zero module import cycles are permitted anywhere in Gift v1.0**—including inside a single package.

*(Supersession Note: This formally supersedes the preliminary intra-package cycle allowance explored in `Doc 16 §1.3`. See `ADR-M41-A21-03` and §7.)*

#### Formal Graph Construction
For a package $P$, define the directed module graph $G_{\text{mod}}(P) = (V_{\text{mod}}, E_{\text{mod}})$:
- $V_{\text{mod}}$ is the set of all concrete `.gift` files under `src/` (excluding `src/main.gift` as an import target).
- A directed edge $(M_1 \to M_2) \in E_{\text{mod}}$ exists iff $M_1$ contains at least one `use` or `export use` declaration whose resolved target module is $M_2$ (or traverses a re-export hosted in $M_2$).
- **Self-edge ban:** $(M \to M)$ is a trivial cycle of length 1 and is rejected as **`E-MOD-CYCLE`**.

#### `P0.5` Verification Algorithm
1. Run deterministic **Tarjan Strongly Connected Components (SCC)** over $G_{\text{mod}}(P)$ with vertices and adjacency lists sorted lexicographically by canonical module path.
2. For any SCC $C$ with $|C| > 1$ (or $|C| = 1$ with a self-loop), extract the **lexicographically smallest elementary cycle** $M_0 \to M_1 \to \dots \to M_{k-1} \to M_0$ via deterministic BFS.
3. Emit **`E-MOD-CYCLE`** with the exact `use` span for every edge in the cycle and actionable refactoring suggestions (§3.3).
4. Analogously, run Tarjan SCC on $G_{\text{pkg}}$ across all workspace members and dependencies (including `spec` / test dependencies); any cycle emits **`E-PKG-CYCLE`**.

### 3.2 Three Irreversible Engineering Foundations Enabled by Acyclicity

Banning module cycles is not an aesthetic preference—it is a load-bearing structural invariant for three core Gift v1.0 guarantees:

1. **Deterministic Compile-Time `const let` Initialization (`Doc 77`, A13):**
   - Because $G_{\text{mod}}$ is a DAG, topological sorting yields a unique, canonical evaluation order across all modules in the workspace.
   - Cross-module `const let` definitions (`orders.pricing.MAX_FEE` referencing `core.limits.BASE_CAP`) can **never** form a cross-file initialization cycle. Only intra-module `const` cycles remain possible, which `P3.75` catches locally in $O(|V_{\text{const}}|)$ (`E-CONST-CYCLE`).
   - Eliminates C++'s Static Initialization Order Fiasco and Go's hidden `init()` ordering hazards permanently.

2. **Fast Salsa 2022 Incremental Compilation & Early Cutoff (`Doc 48`, Law 19):**
   - In a cyclic module graph (e.g., Rust intra-crate cycles), editing one file inside a 50-file SCC forces the compiler to re-run name resolution and type checking across the entire SCC using expensive fixed-point cycle recovery.
   - With a strict DAG, every module $M$ compiles strictly bottom-up: `GFI1 v2` signature hashes (`interface_hash`, `coherence_hash`, `memir_hash`, `spec_hash`) are computed once per module. If an edit inside $M$'s function body leaves its 4 `GFI1 v2` hashes unchanged, **Salsa early cutoff terminates invalidation immediately**—zero downstream modules re-typecheck, keeping `gift-lsp` latency `< 50 ms` at 1M LOC.

3. **Modular Assume-Guarantee Verification (`P6` SMT & Wall 2, Law 13):**
   - Formal verification scales to large codebases only via **Assume-Guarantee reasoning**: when verifying module $M$, `P6` *assumes* the already-proven `ensures` / `invariant` contracts of imported functions from $M$'s dependencies and *proves* $M$'s own contracts.
   - If module $A$ imported module $B$ and $B$ imported $A$, $A$'s proof could assume $B$'s contract while $B$'s proof assumed $A$'s contract—an unsound **circular proof justification** unless the verifier abandons modularity and merges both modules into one monolithic SMT query.
   - Strict module acyclicity guarantees by structural induction on the DAG that **cross-module circular proofs are mathematically impossible**. Mutual recursion (with explicit `decreases` termination measures) is cleanly bounded inside a single module where `P6` verifies the SCC jointly.

### 3.3 Mutually Recursive Types & Functions: Single-Module Cohesion & Cycle-Breaking Patterns

Because Gift resolves all top-level `type`, `effect`, `fn`, and `design` declarations **order-independently within a single `.gift` file** (zero forward declarations), mutually recursive domain types live cleanly and idiomatically in the same module:

```gift
// src/ast.gift — Mutually recursive types in one cohesive module (100% legal)
export type Expr =
  | Lit(I64)
  | Block(List<Stmt>, Box<Expr>)   // Indirection via Box / List / ArenaId (Doc 65)

export type Stmt =
  | Let(Str, Expr)
  | Return(Expr)

export fn eval_expr(e: Expr) -> I64 { ... eval_stmt(...) ... }
export fn eval_stmt(s: Stmt) -> I64 { ... eval_expr(...) ... }
```

When a codebase grows and two separate files would otherwise form a cycle, Gift provides **three canonical cycle-breaking architectures** (surfaced directly in `E-MOD-CYCLE` diagnostic help):

| Pattern | When to Use | Resulting Acyclic Topology |
| :--- | :--- | :--- |
| **1. Cohesive Core + Unidirectional Algorithms** | Mutually recursive AST / IR / domain state (`Expr` ↔ `Stmt`) with large algorithm suites. | Keep `Expr` + `Stmt` in `src/ast.gift`; place `src/ast/eval.gift`, `src/ast/typecheck.gift`, `src/ast/fmt.gift` as leaf modules importing `ast` (zero cycles). |
| **2. Leaf Types Extraction** | Two sibling services (`orders.gift` and `billing.gift`) both reference shared data types (`OrderId`, `InvoiceId`). | Extract shared types into `src/domain_types.gift`; both `orders` and `billing` import `domain_types` (`orders -> domain_types <- billing`). |
| **3. Dependency Inversion via `effect`** | High-level workflow `orders.gift` needs to invoke a capability implemented by `billing.gift`, while `billing.gift` reads `Order` types. | Define `effect BillingPort` + `type Order` in `orders.gift`; `billing.gift` imports `orders` and provides `handle BillingPort`; `app.gift` wires them together (`app -> {orders, billing}`, `billing -> orders`). |

---

## 4. Re-Exports, Diamond Dependencies & Cross-Package Coherence

### 4.1 `export use` Re-Export Transparency & Nominal Identity Preservation

Gift supports curated package facades via `Vis? UseDecl` (`export use`, `export(pkg) use`, `export(super) use`):

```gift
// src/lib.gift — Curated public facade
export use orders.model.{Order, OrderId}
export use orders.service.{place_order as submit_order}
```

#### Core Re-Export Laws
1. **Nominal Identity Transparency:**
   - `export use` creates a **transparent symbolic binding**, never a new nominal type or wrapper function.
   - The re-exported symbol resolves to the exact canonical `GlobalDefId = (PkgId_orig, OrigModulePath, DefId)`.
   - **Diamond-Path Identity Guarantee:** If module `A` imports `Order` via `use shop.Order` (facade) and module `B` imports `Order` via `use shop.orders.model.Order` (direct path), `A::Order` and `B::Order` are **identically the same type** (`GlobalDefId` equality), share all `coherent handle` implementations, and serialize identically.
2. **Visibility Promotion & Attenuation Rules (`E-MOD-REEXPORT-VIS`):**
   - **Standard Attenuation:** Any module may re-export a visible symbol at the same or narrower visibility: $V_{\text{re-export}} \le V_{\text{orig}}$.
   - **Controlled Intra-Package Facade Promotion:** Inside the **same package $P$**, a module $M_{\text{facade}}$ (typically `src/lib.gift` or a subsystem root `src/orders.gift`) MAY promote an `export(pkg)` or `export(super)` item from an internal module $M_{\text{impl}} \in P$ to `export` (or `export(pkg)`) via `export use`. This decouples internal file organization from the public API surface.
   - **Strict Reachability Re-Check on Promotion:** Promoting an item $D$ from `export(pkg)` to `export` sets $V_{\text{eff}}(D) = \texttt{export}$ and triggers the full **Reachability Law (§2.2)** against $D$'s signature. If $D$'s signature mentions an unpromoted `export(pkg)` type, compilation fails at the `export use` site with **`E-MOD-VIS-LEAK`**.
   - **Zero Cross-Package Promotion:** External `private` / `export(super)` / `export(pkg)` items are absent from `GFI1 v2` and cannot be named or promoted by downstream packages.
3. **Zero Ownership Transfer (Coherence Safety):**
   - Re-exporting a foreign type or effect (`export use dep.Widget`) **never** transfers package ownership ($\text{owner}(\texttt{Widget})$ remains `PkgId(dep)`). Downstream packages cannot smuggle orphan `coherent handle` implementations by re-exporting a dependency's type (§4.3).
4. **SemVer Refactoring Immunity (`Doc 79` Rule F5):**
   - Because `GFI1 v2` keys public API entries by their exported facade path, moving `Order` from `src/orders.gift` to `src/orders/v2/model.gift` while keeping `export use orders.v2.model.Order` in `src/lib.gift` produces an **`IDENTICAL` / `PATCH`** diff under `gift check --semver`.
5. **Optional Strict Facade Governance (`facade_only = true`):**
   - A package may set `[package.policy] facade_only = true` (default in monorepo `[workspace.policy]`) in `gift.toml`. External consumers may then import **only** symbols re-exported from `src/lib.gift` (plus any explicitly whitelisted `public_submodules = ["errors", "events"]`); bypassing the facade fails with **`E-VIS-FACADE-BYPASS`**.

### 4.2 Diamond Dependency Version Unification in `gift.lock` v2

Gift's package resolver (`gift-pkg`) uses **Strict SemVer 2.0 + Minimal Version Selection (MVS)** paired with **PubGrub-style incompatibility diagnostics**—completely eliminating SAT-solver backtracking cliffs and non-deterministic lockfile churn.

#### Case A: Compatible Minor/Patch Diamond → Mandatory Unification
Suppose `app` depends on `pkg_a` (requiring `http ^1.2.0`) and `pkg_b` (requiring `http ^1.5.0`):
- Both constraints share Major version `1` (`1.x.y`).
- MVS selects the **maximum of minimal compatible versions** within Major `1`: **`http 1.5.0`**.
- `gift.lock` v2 emits a **single** package instance `PkgId("http", 1)` at `1.5.0`.
- **Soundness Guarantee:** Because Gift enforces mechanical SemVer via `gift check --semver` (`Doc 79`), `http 1.5.0` is mathematically guaranteed to be a backwards-compatible superset of `http 1.2.0`. Both `pkg_a` and `pkg_b` share the exact same `GlobalDefId` for `http.Request`, allowing values produced by `pkg_a` to pass seamlessly into `pkg_b`.

#### Case B: Incompatible Major Diamond → Fail-Closed Default vs. Explicit Major Isolation
Suppose `app` depends on `pkg_a` (requiring `http ^1.5.0`) and `pkg_b` (requiring `http ^2.0.0`):
1. **Default Policy (Single-Version Discipline):** `gift lock` fails immediately with **`E-PKG-CONFLICT`** and a PubGrub-style derivation tree showing why `pkg_a` and `pkg_b` disagree on `http`. This prevents accidental binary bloat and silent duplicate-type confusion.
2. **Explicit Root Opt-In (`allow_major_split`):** The workspace root `gift.toml` may explicitly authorize Major-version isolation for specific packages:
   ```toml
   [workspace.policy]
   allow_major_split = ["http"]
   ```
   When authorized:
   - `gift.lock` v2 instantiates **two completely isolated package identities**: `PkgId("http", 1)` (pinned at `1.5.0`) and `PkgId("http", 2)` (pinned at `2.0.0`).
   - Within each Major, MVS still unifies all Minor/Patch demands (at most **one** resolved version per `(pkg_name, major)` pair—never two distinct `1.x` versions).
   - Codegen isolates namespaces deterministically: `pkg_http_v1::*` vs. `pkg_http_v2::*` (and in Zone A `core_m0::pkg_http_v1::*` vs. `core_m0::pkg_http_v2::*`).
   - **Type-Safety & Diagnostics (`E-TYP-MAJOR-VERSION-MISMATCH`):** `http@1::Request` and `http@2::Request` have distinct `GlobalDefId`s and are **nominally disjoint**. If `app` attempts to pass a `http@2::Request` where `pkg_a` expects `http@1::Request`, `P2` emits **`E-TYP-MAJOR-VERSION-MISMATCH`** displaying both full `PkgId` versions and the dependency edges that introduced them.

#### `gift.lock` v2 Cryptographic Integrity Contract
Every resolved `(pkg_name, major)` entry in `gift.lock` (`version = 2`) pins **three domain-separated `BLAKE3` digests** alongside the global `sysroot_blake3`:
- `source_tree_blake3` (`"gift.pkg.tree.v1\0"` over sorted POSIX Merkle tree of `gift.toml` + `src/` + `profiles/`),
- `gfi1_iface_blake3` (`"gift.pkg.gfi1.v1\0"` over canonical `GFI1 v2` binary interface),
- `effect_budget_blake3` (`"gift.pkg.budget.v1\0"` over canonical `zone` + `allow_effects` capability contract).

`gift check`, `gift verify`, `gift test`, and `gift build` operate **100% offline**; any digest mismatch fails closed with **`E-LOCK-DRIFT`** (or **`E-LOCK-BUDGET-DRIFT`** on capability escalation, requiring explicit `gift lock --audit-caps`).

### 4.3 Cross-Package `effect` / `handle` Coherence Without Orphan Collisions

Gift cleanly separates **lexically scoped algebraic handlers** from **globally coherent type-directed handlers**:

| Handler Regime | Syntax | Resolution Scope | Subject to Orphan Rule? | Cross-Package Behavior |
| :--- | :--- | :--- | :---: | :--- |
| **Scoped Algebraic `handle`** | `handle E with impl in expr` (or named `handle MyDb for Db { ... }`) | Lexical / dynamic call-stack scope | **No** | Any package may define and install any number of scoped handlers for any foreign `effect` (e.g., `Db`, `Http`, `Clock`). Zero global registry, zero collisions. |
| **Global `coherent handle`** | `coherent handle E<T1..Tn> { ... }` | Whole-program canonical dictionary (`CoherenceIndex`) | **Yes (Strict)** | Unconditionally exported in `GFI1 v2` TLV `0x0002`. Guarantees that `Eq`, `Ord`, `Hash`, `Codec`, `Into`, etc. resolve to the **exact same implementation** in every package (critical for `Map<K, V>` invariants and `GFCBOR1` wire determinism). |

#### Law 1: Per-`PkgId(name, major)` Ordered Covered-Type Orphan Rule (`E-COH-ORPHAN`)
A `coherent handle E<T_1, ..., T_n>` declaration inside package $P = \texttt{PkgId}(\text{name}_P, \text{major}_P)$ (evaluated after expanding all transparent type aliases) is **valid iff**:
1. **Local Effect:** $\text{owner}(E) = P$, **OR**
2. **Ordered Covered Local Type:** There exists an index $k \in \{1 \dots n\}$ such that:
   - $\text{is\_local}(P, T_k)$ holds — meaning $\text{head}(T_k)$ is a nominal `type` (record, sum, `opaque`, or `design`) whose defining package is $P$ (Gift's `@fundamental` wrapper set is **empty**: `Option`, `List`, `Outcome`, and `Box` are NOT fundamental), **AND**
   - Every preceding type argument $T_1, \dots, T_{k-1}$ contains **no uncovered type parameter** (opaque/associated types count as uncovered).

Violations fail immediately at `P1` with **`E-COH-ORPHAN`**. Local `coherent handle` inside `fn` or `do` blocks is permanently banned (**`E-COH-LOCAL-ONLY`**).

*Concrete Example (`Into<Src, Dst>`):* `std.prim` (`PkgId("std", 0)`) owns `Into<Src, Dst>` and provides the single reflexive blanket `coherent handle<T> Into<T, T>`. Downstream package `orders` can legally write `coherent handle Into<DepErr, OrderErr>` ($T_1 = \texttt{DepErr}$ has no uncovered type param, $T_2 = \texttt{OrderErr}$ is local to `orders`). Conversely, `coherent handle<T> Into<T, OrderErr>` is rejected (`E-COH-ORPHAN` because $T_1 = T$ is an uncovered type parameter before $T_2$), preventing overlap with `Into<T, T>`.

#### Law 2: Open-World Whole-Program Overlap Rejection (`E-COH-OVERLAP`)
At `P1`, `gift-check` merges TLV `0x0002` (`COHERENCE_INDEX`) from every transitive `GFI1 v2` in the workspace into a single whole-program `CoherenceIndex` and runs **first-order Robinson unification** on normalized `(E, T_1..T_n)` tuples (deliberately ignoring effect/trait bounds for open-world soundness—adding a bound impl later in a Minor release can never cause silent specialization conflicts):
- Any two distinct `coherent handle` declarations whose heads unify fail with **`E-COH-OVERLAP`** (zero shadowing, zero specialization, zero silent winner).
- `@derive` / `derive(...)` clauses desugar at `P1` into ordinary `CoherentImplItem` entries in the exact same `CoherenceIndex`, catching manual + derived duplicates deterministically as `E-COH-OVERLAP`.

#### Law 3: Zero Orphan Collisions Under Major-Version Diamond Splits (Proof)
Suppose `app` enables `allow_major_split = ["http"]`, loading both `PkgId("http", 1)` and `PkgId("http", 2)`, and both define `export effect Serialize<T>` and `export type Header` plus `coherent handle Serialize<Header>`:
1. **Disjoint Ownership Keys:** Because `owner(·)` returns the full `PkgId = (PkgName, Major)`:
   - $\text{owner}(\texttt{http@1::Serialize}) = \texttt{PkgId("http", 1)} \neq \texttt{PkgId("http", 2)} = \text{owner}(\texttt{http@2::Serialize})$,
   - $\text{owner}(\texttt{http@1::Header}) = \texttt{PkgId("http", 1)} \neq \texttt{PkgId("http", 2)} = \text{owner}(\texttt{http@2::Header})$.
2. **Non-Unifiable Heads:** In `CoherenceIndex`, the keys `(http@1::Serialize, http@1::Header)` and `(http@2::Serialize, http@2::Header)` have distinct `GlobalDefId`s and **never unify**.
3. **Downstream Safety:** A third package `pkg_c` can even implement `coherent handle http@1::Serialize<MyType>` and `coherent handle http@2::Serialize<MyType>` simultaneously—both satisfy the orphan rule (since `MyType` is local to `pkg_c`) and remain 100% disjoint in `CoherenceIndex`.
4. **Re-Export Immunity:** Re-exporting `http@1::Header` via `export use` does not change `owner(http@1::Header)`, so no intermediate facade package can forge an orphan `coherent handle` that collides with `http@1` or any sibling package.

---

## 5. Complete Diagnostic Catalog (`gift.diag.v1`)

| Code | Severity | Phase | Fixability | Trigger Condition |
| :--- | :---: | :---: | :---: | :--- |
| **`E-MOD-NO-GLOB`** | Error | `P0` / `P0.5` | `MachineApplicable` | Wildcard glob import `use foo.*` or `export use foo.*` detected. Quick-fix expands to explicit `{A, B}` list. |
| **`E-MOD-VIS-LEAK`** | Error | `P1.5` | `MaybeIncorrect` | An exported declaration (or promoted `export use` re-export) exposes a narrower-visibility type, effect, error, or bound in its signature. |
| **`E-MOD-CYCLE`** | Error | `P0.5` | `None` (Guidance) | Cyclic `use` / `export use` import graph detected within a package (`G_mod` Tarjan SCC); emits minimal canonical cycle witness. |
| **`E-MOD-NO-MOD-FILE`** | Error | `P0.5` | `MachineApplicable` | Forbidden `src/**/mod.gift` file detected; suggests promoting to `src/<dir>.gift`. |
| **`E-MOD-BAD-IDENT`** | Error | `P0.5` | `None` | Directory or `.gift` filename does not match lowercase ASCII `snake_case` `LowerIdent` or collides with a frozen keyword. |
| **`E-MOD-RESERVED-STD`** | Error | `P0.5` | `None` | Local `src/std.gift`, `src/std/`, or `[dependencies] std` collides with reserved `PkgId("std", 0)`. |
| **`E-MOD-ROOT-SHADOW`** | Error | `P0.5` | `None` | Local top-level `src/<name>` collides with a declared `[dependencies]` alias in `gift.toml`. |
| **`E-MOD-MAIN-IMPORT`** | Error | `P0.5` | `None` | Any module attempts to import from `src/main.gift` (`<pkg>::__bin`). |
| **`E-MOD-CASE-COLLISION`** | Error | `P0.5` | `None` | Two filesystem paths under `src/` collide under case-insensitive normalization. |
| **`E-MOD-UNRESOLVED-PATH`** | Error | `P1.0` | `MaybeIncorrect` | `use` path root or segment does not resolve to any `std`, dependency, or local module/item. |
| **`E-MOD-IMPORT-COLLISION`** | Error | `P1.0` | `MachineApplicable` | Duplicate/conflicting `use` binding name or collision with local top-level item in the same module. |
| **`E-MOD-SUPER-AT-ROOT`** | Error | `P1.0` | `MachineApplicable` | `export(super)` used in package root (`src/lib.gift` or `src/main.gift`), which has no parent module. |
| **`E-MOD-VIS-DENIED`** | Error | `P1.0` | `None` | Import references an item whose visibility (`private`, `export(super)`, `export(pkg)`) excludes the caller module. |
| **`E-MOD-REEXPORT-VIS`** | Error | `P1.0` | `None` | `export use` attempts an illegal visibility promotion (e.g., promoting a `private` or external non-`export` item). |
| **`E-MOD-OPAQUE-ACCESS`** | Error | `P2.0` | `None` | Module outside the defining module attempts to construct, unwrap, or inspect the sealed representation `U` of `type T = opaque U`. |
| **`E-VIS-REEXPORT-IN-DESIGN`** | Error | `P1.0` | `MachineApplicable` | `export use` placed inside a `design` block. |
| **`E-VIS-FACADE-BYPASS`** | Error | `P1.0` | `MaybeIncorrect` | External package deep-imports an internal submodule of a package with `[package.policy] facade_only = true`. |
| **`E-PKG-CYCLE`** | Error | `P0.5` | `None` | Cyclic dependency between packages in `G_pkg` (including test/simulation dependencies). |
| **`E-PKG-CONFLICT`** | Error | `gift lock` | `None` | Incompatible Major versions requested for the same package without root `allow_major_split`; prints PubGrub derivation tree. |
| **`E-PKG-SYMLINK`** | Error | `P0.5` | `None` | Symbolic link found inside `src/` or `profiles/` (banned for Merkle determinism & security). |
| **`E-TYP-MAJOR-VERSION-MISMATCH`** | Error | `P2.0` | `None` | Value of `foo@1::T` passed where `foo@2::T` is expected under `allow_major_split`. |
| **`E-COH-ORPHAN`** | Error | `P1.0` | `None` | `coherent handle` violates the per-`PkgId(name, major)` ordered covered-type orphan rule. |
| **`E-COH-OVERLAP`** | Error | `P1.0` | `None` | Two `coherent handle` declarations unify in the whole-program `CoherenceIndex`. |
| **`E-COH-LOCAL-ONLY`** | Error | `P1.0` | `None` | `coherent handle` declared inside a function body or `do` block rather than top-level. |
| **`E-LOCK-DRIFT`** | Error | `P0.5` | `None` | `gift.lock` v2 `source_tree_blake3`, `gfi1_iface_blake3`, or `sysroot_blake3` does not match on-disk artifacts. |
| **`W-MOD-UNUSED-IMPORT`** | Warning | `P1.5` | `MachineApplicable` | Explicit `use` binding is never referenced in the module; quick-fix removes it cleanly. |

---

## 6. Architectural Decision Records (`ADR-M41-A21-01` .. `ADR-M41-A21-05`)

### `ADR-M41-A21-01`: 1-File = 1-Module Bijection & Permanent Ban on `mod.gift` and Wildcard Globs (`E-MOD-NO-GLOB`)
- **Decision:** Every `.gift` file under `src/` is deterministically one module; `mod.gift` is permanently banned (`E-MOD-NO-MOD-FILE`); wildcard glob imports `use foo.*` are permanently banned (`E-MOD-NO-GLOB`).
- **Rationale:** Zero boilerplate for humans and AI agents, zero dual-layout fragmentation, guaranteed O(1) per-file symbol provenance, guaranteed Minor-addition SemVer safety (`Doc 79` F2), and tight Salsa 2022 early cutoff.
- **Rejected Alternatives:** Rust-style `mod foo;` declarations + `mod.rs` (high boilerplate, split-brain layouts); allowing `use foo.*` for "ergonomics" (breaks SemVer stability and forces whole-repo reads for LLMs).

### `ADR-M41-A21-02`: 4-Tier Visibility Lattice (`private ⊏ export(super) ⊏ export(pkg) ⊏ export`) & `opaque U` Firewall (`E-MOD-VIS-LEAK`)
- **Decision:** Lock the 4-tier module visibility lattice to `private` (default), `export(super)` (parent + sibling subtree), `export(pkg)` (package-wide), and `export` (public cross-package), enforced by strict signature reachability (`E-MOD-VIS-LEAK`) with `export type T = opaque U` as the sole zero-cost visibility firewall.
- **Rationale:** `export(super)` solves real-world multi-file subsystem encapsulation inside a package (without exposing internals to unrelated sibling subsystems), while keeping external `GFI1 v2` wire artifacts 100% pure public API (monorepo cross-package sharing uses standard `export` + `[workspace.policy]` / `path` deps, avoiding leaky `VIS_WORKSPACE` wire metadata in published packages). Zero new global keywords (`super` and `pkg` are contextual inside `export(...)`).
- **Rejected Alternatives:** Rust's arbitrary `pub(in a::b::c)` path visibility (fragile under refactoring and complicates reachability proofs); keeping `export(workspace)` in `GFI1 v2` (leaks internal monorepo boundaries into the binary interface format).

### `ADR-M41-A21-03`: Permanent Global & Intra-Package Acyclic Module Graph (`E-MOD-CYCLE`) — Superseding `Doc 16 §1.3`
- **Decision:** Permanently ban **all** cyclic module imports—both inter-package (`E-PKG-CYCLE`) and intra-package (`E-MOD-CYCLE`)—enforced at `P0.5` via deterministic Tarjan SCC. Mutually recursive types and functions live cleanly in the same `.gift` module.
- **Rationale:** Guarantees deterministic topological `P3.75 const let` evaluation (`Doc 77`), eliminates cyclic SCC invalidation cascades in Salsa 2022 (`Doc 48`), and makes modular Assume-Guarantee SMT verification (`P6`) structurally sound against circular cross-module proof assumptions.
- **Rejected Alternatives:** Allowing intra-package cycles as sketched in `Doc 16 §1.3` (forces fixed-point Salsa recovery across files, complicates `const let` init order, and requires merging cyclic modules into monolithic SMT queries).

### `ADR-M41-A21-04`: Transparent `export use` Facades with Controlled Intra-Package Promotion & Zero Ownership Transfer
- **Decision:** `export use` creates a transparent symbolic alias preserving exact `GlobalDefId` nominal identity. Intra-package facade modules may promote `export(super)` / `export(pkg)` items to `export` (subject to full `E-MOD-VIS-LEAK` re-checking), but re-exporting never transfers `owner(·)` for `coherent handle` orphan checking.
- **Rationale:** Lets library authors refactor internal file trees freely with `PATCH`-level SemVer compatibility (`Doc 79` F5) while preventing both private-type leakage and orphan-rule smuggling.

### `ADR-M41-A21-05`: `gift.lock` v2 MVS Minor Unification, Opt-In Major Split (`PkgId(name, major)`), and Per-`PkgId` Coherence Isolation
- **Decision:** Use MVS + PubGrub diagnostics to unify compatible Minor/Patch diamonds to a single `PkgId(name, major)`, fail closed on Major conflicts by default (`E-PKG-CONFLICT`), and support explicit root `allow_major_split` with full `PkgId(name, major)` isolation in both codegen namespaces and the `CoherenceIndex`.
- **Rationale:** Combines Go's deterministic MVS simplicity with Rust/Cargo's major-version migration escape hatch—while guaranteeing zero `coherent handle` orphan collisions across major versions by construction.

---

## 7. SSOT Reconciliation & Cross-Document Sync Checklist

To maintain **100% Zero-Drift SSOT** (Law 25), the following cross-document updates are synchronized with Lock A21:

| Target Document | Section / Symbol | Exact Reconciliation Delta |
| :--- | :--- | :--- |
| **`APPENDIX_A_FROZEN_EBNF.ebnf`** & **`Doc 81`** | Production `Vis` (line 137) | Update `Vis ::= "export" ( "(" ( "super" | "pkg" ) ")" )?` (replaces `"workspace"` with `"super"`; **`+0` global keywords**, still 169 closed LL(2) productions). |
| **`Doc 16`** (`16_GOD_TIER_MODULE_PACKAGE...`) | §1.2 (4-Tier Visibility), §1.3 (Intra-Package Cycles) | Superseded by `Doc 84` §2 & §3: 4-tier lattice is `private ⊏ export(super) ⊏ export(pkg) ⊏ export`; intra-package module cycles are **permanently banned** (`E-MOD-CYCLE`). |
| **`Doc 44`** (`gift.diag.v1` Catalog) | Module & Visibility Codes | Canonicalize `E-MOD-006` → **`E-MOD-NO-GLOB`**, `E-VIS-PRIVATE-IN-PUBLIC` → **`E-MOD-VIS-LEAK`**, `E-MOD-002` → **`E-MOD-NO-MOD-FILE`**, `E-MOD-003` → **`E-MOD-BAD-IDENT`**, `E-MOD-004` → **`E-MOD-RESERVED-STD`**, `E-MOD-005` → **`E-MOD-ROOT-SHADOW`**, `E-MOD-001` → **`E-MOD-MAIN-IMPORT`**, `E-VIS-001` → **`E-MOD-REEXPORT-VIS`**; add `E-MOD-SUPER-AT-ROOT`, `E-MOD-OPAQUE-ACCESS`, `E-TYP-MAJOR-VERSION-MISMATCH`. |
| **`Doc 68`** (`export use` Facades) | Re-Export Visibility & Identity | Cross-reference `Doc 84` §4.1 for `export(super)` promotion, `E-MOD-VIS-LEAK` re-checking, and zero ownership transfer. |
| **`Doc 77`** (`P3.75 const let`) | §2.1 & Cross-Module Init Order | Cross-reference `Doc 84` §3.1–§3.2 (`E-MOD-CYCLE` guarantees cross-module `const let` topological acyclicity; replace `export(workspace)` mention with `export(super)` / `export(pkg)`). |
| **`Doc 79`** (`gift check --semver`) | §1.1 & §2.1 Rules F2–F5 | Cross-reference `Doc 84` §1.3 (`E-MOD-NO-GLOB` proves F2 Minor-safety), §2.1 (4-tier lattice), and §4.1 (facade F5 stability). |
