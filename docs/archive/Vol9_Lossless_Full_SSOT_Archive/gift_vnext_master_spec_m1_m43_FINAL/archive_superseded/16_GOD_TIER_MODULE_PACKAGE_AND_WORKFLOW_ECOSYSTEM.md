# 16. God-Tier Module, Package, Monorepo & AI-Native Workflow Ecosystem (Gift v1.0)

**Status:** Normative Master Specification (Gift v1.0)  
**Target Scale:** 100+ Engineers · 1,000,000+ LOC Monorepos · Autonomous AI Coding Agents  
**Constitutional Compliance:**
- **ZERO `@` attributes** (all metadata uses canonical syntax, `gift.toml`, or structured `TriviaMap` doc comments).
- **ZERO new global keywords** (strictly within the frozen 30 global reserved words of Gift v1.0; `pkg`, `workspace`, `example`, `simulate`, `by`, `smt`, `dst`, `trust`, `opaque`, `coherent`, `const` are strictly contextual).
- **ZERO arbitrary magic-number limits** (every operational bound is classified into a Class 1 mathematical/physical invariant or a Class 2 configurable `gift.toml` parameter under `[limits.build]`, `[limits.lsp]`, `[limits.vm]`, or `[limits.verifier_wire]`).
- **Cryptographic Separation Law (HC-03 / HC-09):** SHA-256 exclusively inside Wall 2 TCB & Offline Sysroot (`GFI1 v2`, `GFC1 v2`, `sysroot_sha256`); BLAKE3 exclusively outside Wall 2 (`gift.lock v2` trees/budgets, `GFTSPAN2`, `GSP2`, `GFTREC01`, `GFTPC001`), with prefix-free domain tags `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`.
- **Wire Naming Separation Law (NC-04):** `GFTSPAN2` denotes the debug/span symbol table **exclusively**; `GSP2` denotes `PersistedCps<S>` durable workflow checkpoints **exclusively**.

---

## 1. Filesystem-as-Module & 4-Tier Visibility Architecture

Gift v1.0 eliminates redundant module declaration boilerplate (`mod foo;`), directory-coupled visibility (`pub(super)`), and brittle file-move refactoring cascades. The filesystem **is** the module tree, and visibility is strictly **architectural-boundary-oriented**.

### 1.1 Deterministic Filesystem-to-Module Bijection

Every Gift package root contains a `gift.toml` manifest and a `src/` directory. The compiler (`P0.5` Module Graph Discovery) derives the complete module tree directly from the filesystem without requiring `mod` statements:

| Filesystem Path | Canonical Module Path | Role & Rules |
| :--- | :--- | :--- |
| `src/lib.gift` | `<pkg>` (Package Root) | Public/workspace facade and package root; importable by dependents. |
| `src/main.gift` | `<pkg>::__bin` (Binary Entry) | Executable entrypoint (`fn main`); **non-importable** by any module (`E-MOD-001`). |
| `src/orders/order.gift` | `<pkg>.orders.order` | Leaf or branch module; imported via `use orders.order.{Order, OrderErr}`. |
| `src/orders.gift` + `src/orders/order.gift` | `<pkg>.orders` + `<pkg>.orders.order` | **Allowed.** `orders.gift` acts as the namespace facade for its sibling directory `orders/`. |
| `src/orders/mod.gift` | **BANNED** | Hard syntax/layout error `E-MOD-002` (eliminates `mod.rs` / `index.ts` tab clutter in editors). |
| `src/Orders/Order.gift` | **BANNED** | Hard naming error `E-MOD-003`; all directory and `.gift` stems must match `LowerIdent` (`[a-z][a-z0-9_]*`, lowercase ASCII `snake_case`, zero symlinks `E-PKG-SYMLINK`). |

#### Import Syntax & Root Resolution Precedence
All imports use dot-separated paths with explicit item lists or aliases:
```gift
use std.money.{Money, Usd}
use billing_core.ledger.{LedgerEntry, post_entry}
use orders.order.{Order, OrderErr}
use orders.shipment as ship
```

1. **Deterministic Root Precedence:** The first path segment resolves in strict order:
   1. `std` — Reserved offline embedded standard library (`PkgId(0)`). Creating a local `src/std.gift`, `src/std/`, or naming a dependency `std` is a hard error (`E-MOD-004`).
   2. Direct `[dependencies]` alias declared in the package's `gift.toml` (hyphenated package names normalize `-` to `_` unless explicitly aliased via `alias = "..."`).
   3. Local package `src/` root (e.g., `src/orders.gift` or `src/orders/`).
2. **Zero Shadowing (`E-MOD-005`):** If a local top-level file/directory under `src/` shares a name with a declared `[dependencies]` alias, compilation fails immediately with `E-MOD-005`.
3. **Zero Wildcard Imports (`E-MOD-006`):** Glob imports (`use orders.order.*`) are permanently banned. Explicit import lists guarantee O(1) human and LLM symbol provenance and prevent silent name-capture when upstream packages add exports.
4. **Canonical Global Identity:** Every top-level definition receives a globally unique `GlobalDefId = (PkgId, FileId, DefId)` inside the compiler, decoupled from re-export paths.

---

### 1.2 The 4-Tier Visibility Lattice

Gift v1.0 defines a strict 4-tier totally ordered visibility lattice using **only** the existing `export` keyword plus contextual scope qualifiers (`pkg`, `workspace`):

$$\text{private} \;\sqsubset\; \text{export(pkg)} \;\sqsubset\; \text{export(workspace)} \;\sqsubset\; \text{export}$$

| Tier | Syntax | Visible To | Serialized in `GFI1 v2`? | Primary Architectural Purpose |
| :--- | :--- | :--- | :--- | :--- |
| **Tier 0: Private** | *(unmarked)* | Declaring `.gift` file only (or declaring `design` block only for `design` fields/helpers). | **No** | Module internals; enforces Zone A / R5 encapsulation inside `design` state machines. |
| **Tier 1: Package** | `export(pkg)` | All modules within the same `PkgId` (`src/**`). | **No** | Cross-module collaboration inside one bounded-context package without leaking to other packages. |
| **Tier 2: Workspace** | `export(workspace)` | All member packages sharing the same monorepo root `[workspace]` in `gift.toml`. | **Yes** (`0x0001` tagged `VIS_WORKSPACE`) | Monorepo-internal shared primitives, test harnesses, and internal RPC/event types invisible to external consumers. |
| **Tier 3: Public** | `export` | Any downstream package depending on this package (inside or outside the workspace). | **Yes** (`0x0001` tagged `VIS_PUBLIC`) | SemVer-governed public API contract. |

#### Visibility Invariants
1. **No Directory-Relative Visibility:** Qualifiers like `pub(super)` or `pub(in path)` are intentionally absent. Moving `src/orders/pricing.gift` to `src/pricing/rules.gift` never breaks `export(pkg)` or `export(workspace)` invariants.
2. **Design-Private Encapsulation:** Inside a `design Order { ... }` block, unmarked bare fields and `var` fields are strictly **design-private** (inaccessible even to sibling functions in the same `.gift` file outside `design Order`), guaranteeing that every mutation passes through verified `on` transitions. Read-only projections are exposed via `export fn` or `export(pkg) fn` methods.
3. **Workspace Boundary Enforcement (`E-VIS-WORKSPACE-ESCAPE`):** When a package `A` is consumed as an external `registry` or `git` dependency (outside the consumer's `[workspace]`), the `GFI1 v2` loader strips all `VIS_WORKSPACE` symbols from name resolution. Any attempt by an external consumer to reference an `export(workspace)` symbol fails at `P1` with `E-VIS-WORKSPACE-ESCAPE`.
4. **No Private-in-Public Leakage (`E-VIS-PRIVATE-IN-PUBLIC`):** Every type, effect, and generic bound appearing in the signature of an item with visibility $V$ must have visibility $V' \ge V$.
5. **Opaque Type Encapsulation:** `export opaque type OrderId = Str<36>` exports the nominal type `OrderId` at `export` visibility while keeping its underlying representation (`Str<36>`) and constructor strictly `private` to its defining module (also enforced by the `P3.75` `std.reflect` firewall `E-REFLECT-OPAQUE-TYPE`).
6. **Monotonic Re-Export Attenuation (`E-VIS-001`):** Re-exports (`export use`, `export(workspace) use`, `export(pkg) use`) must satisfy $\text{vis}(\text{re-export}) \le \text{vis}(\text{original})$, with one intentional exception: a package root (`src/lib.gift`) or facade module may **promote** an `export(pkg)` item from a private submodule inside the **same package** to `export` or `export(workspace)` so internal file hierarchy stays decoupled from the public API. Promoting a `private` item or an external package's `export(workspace)` item is always rejected (`E-VIS-001`).

---

### 1.3 Graph Topology: Intra-Package Cycles vs. Acyclic Inter-Package DAG

Large 100-engineer domain models naturally contain mutually referencing entities within a bounded context (e.g., `src/orders/order.gift` referencing `ShipmentId`/`Shipment` in `src/orders/shipment.gift`, which references `OrderId`/`OrderStatus` in `src/orders/order.gift`), while package boundaries represent team ownership, verification seams, and caching units.

Gift v1.0 enforces a **Two-Level Graph Law**:

| Graph | Scope | Topology | Enforcement Pass & Error | Rationale |
| :--- | :--- | :--- | :--- | :--- |
| **Inter-Package Graph $G_{\text{pkg}}$** | Across packages (`gift.toml` `[dependencies]`) | **Strictly Acyclic DAG** | `P0.5` Tarjan SCC → `E-PKG-CYCLE` | Guarantees bottom-up `GFI1 v2` compilation, remote cache determinism, monotonic effect-budget attenuation, and Wall 2 `core_m0` seam verification. |
| **Intra-Package Module Graph $G_{\text{mod}}(P)$** | Modules within a single package $P$ | **Cycles Permitted** for nominal types, `design`s, `effect`s, and `fn` calls | `P1` 2-pass package skeleton index + Salsa cycle-safe queries | Eliminates artificial "god-files" (5,000-LOC `types.gift`) when domain entities mutually reference each other inside a bounded context. |
| **Intra-Package Structural Subgraphs** | Re-export chains, `type` aliases, `const` initializers, `by smt` proof assumptions | **Strictly Acyclic DAG** | `P1` / `P3.75` / `P6` → `E-MOD-REEXPORT-CYCLE`, `E-TYP-ALIAS-CYCLE`, `E-CONST-CYCLE`, `E-VER-PROOF-CYCLE` | Prevents infinite type expansion, non-terminating `const` evaluation, and circular proof justifications. |

#### Compilation Mechanics for Intra-Package Cycles
1. **Package-Local Skeleton Phase (`P1.1`):** Within package $P$, Salsa extracts a lightweight `ModuleSkeleton` (exported/pkg-visible item names, kinds, and arities, excluding function bodies) per `.gift` file.
2. **SCC-Scoped Type & Effect Resolution (`P2`):** If modules $M_1, M_2 \in P$ form a strongly connected component in $G_{\text{mod}}(P)$, Salsa resolves their item signatures jointly within the SCC while still isolating **function bodies** behind per-function queries. Editing a function body in `order.gift` never invalidates `shipment.gift` unless the 4-hash signature of the edited item changes.
3. **Zero Cross-Package Cycle Loophole:** Two workspace members `pkg_a` and `pkg_b` can **never** depend on each other (`E-PKG-CYCLE`), even for `spec simulate` or test-only code. Shared test fixtures must live in a dedicated leaf workspace package (e.g., `orders_testkit`) with `export(workspace)` visibility.

---

### 1.4 Re-Export Facade Hygiene & Public API Governance

In a 1M-LOC monorepo, consumers must never break when a team refactors internal files inside a package.

1. **Canonical Facade Pattern (`src/lib.gift`):**
   ```gift
   // packages/orders/src/lib.gift
   //! Public API facade for the `orders` bounded context.

   export use orders.order.{Order, OrderId, OrderErr}
   export use orders.pricing.{Quote, calculate_quote}

   // Visible to sibling monorepo services (e.g., `billing`, `fulfillment`), hidden externally:
   export(workspace) use orders.events.{OrderPaidEvent, OrderCancelledEvent}
   ```
2. **Facade-Only External Imports (`[package.policy] facade_only = true`):** Packages can opt into strict facade hygiene in `gift.toml` (enabled by default in `[workspace.policy]` for monorepos). When `facade_only = true`, external packages may only import items re-exported from `src/lib.gift` (or explicitly listed `public_submodules = ["events", "errors"]`); deep-importing internal submodules fails with `E-VIS-FACADE-BYPASS`.
3. **Structured Deprecation via `TriviaMap` (Zero `@` Attributes):**
   ```gift
   /// Deprecated(since = "1.4.0", replace = "calculate_quote_v2"):
   /// Legacy flat-rate pricing will be removed in 2.0.0.
   export fn calculate_quote(items: Vec<LineItem>) -> Money<Usd> { ... }
   ```
   The lexer/parser attaches `/// Deprecated(...)` losslessly in `TriviaMap` and serializes it into `GFI1 v2`. Callers receive `W-DEPRECATED` (waivable with mandatory `reason` and `expires` date in `gift.toml [[lints.allow]]`).
4. **Move-Immune Persistence (Hickey Lock):** Moving a persisted `design` or `type` from `src/orders/order.gift` to `src/orders/v2/order.gift` never invalidates database rows or wire payloads, because Tier 2 per-field wire hashes depend solely on the local `wire_name` (`BLAKE3("GIFT:FIELD:V2\0" || wire_name)`) pinned in `schema.lock` (`E-WIRE-SCHEMA-DRIFT`), never on module file paths.

---

## 2. Monorepo `gift.toml` Workspace, `gift.lock` v2, `GFI1 v2` & Zero-RCE Supply Chain

### 2.1 Monorepo Root `gift.toml` & Member Manifests

A 100-engineer Gift monorepo has a single root `gift.toml`, a single `gift.lock` (v2), a single `schema.lock`, and an optional root-only `trusted_native.lock`. Member packages inherit toolchain pins, dependency versions, security policies, and limit profiles from the workspace root.

```toml
# /gift.toml — Monorepo Root Manifest (Gift v1.0)
[workspace]
resolver = "mvs-2"
members = ["packages/*", "services/*", "libs/*"]
exclude = ["scratch/*"]

[toolchain]
gift = "1.0.0"
rust = "1.90.0"                        # Single LTS pin (HC-08)
unicode = "16.0.0"                     # Pinned across GFI1 v2, gift.lock v2, GFTREC01 (HC-07)

[workspace.policy]
facade_only = true                     # Require imports through package src/lib.gift facades
allow_zone_a_deps = false              # Quarantine: third-party deps cannot enter Zone A by default
allow_ffi = false                      # Root-only FFI via trusted_native.lock
allow_major_split = ["acme-money"]     # Explicit opt-in for major-version diamond coexistence
enforce_spec_immutable_ci = true       # Reject PRs weakening spec proofs without CODEOWNERS approval

[workspace.dependencies]
acme_money = { registry = "corp", version = "2.1.0", zone = "A", allow_effects = [] }
stripe_sdk = { registry = "official", version = "1.4.2", zone = "B", allow_effects = ["Net.Http", "Clock.Mono"] }
orders_core = { path = "packages/orders_core", zone = "A", allow_effects = [] }

[limits]
profile = "server"                     # "dev" | "server" | "embedded" | "hft" | "strict-dos"

[limits.build]
max_parallel_pkgs = 0                  # 0 = host physical cores
dev_cache_max_bytes = 4_294_967_296    # 4 GiB default LRU cap for $GIFT_HOME/target-cache
remote_cache_timeout_ms = 5_000
verify_cache_max_bytes = 2_147_483_648 # 2 GiB default LRU cap for GFTPC001 proof cache

[limits.lsp]
salsa_heavy_lru = 128                  # parse_file, lower_cir, check_module, memir_module, tier1_verify
salsa_line_index_lru = 256
salsa_interned_gc_revisions = 3
smt_debounce_ms = 250
smt_max_workers = 2                    # Clamped by Class 1 law: 1 <= val <= max(1, host_cpus / 2)
smt_timeout_ms = 5_000                 # Tier 2 cvc5 per-VC budget in IDE
smt_memory_max_mib = 512               # Per-worker OS cgroup/rlimit ceiling
marco_max_mus_queries = 32             # Bounded MARCO MUS/MCS solver calls per failing VC
marco_timeout_ms = 1_500
inline_eval_timeout_ms = 50            # gift-vm gutter eval wall-clock budget
inline_eval_fuel = 1_000_000           # gift-vm deterministic instruction fuel
gfi1_llm_stub_max_tokens = 8_192       # Soft truncation ceiling for `gift context --gfi1`
```

All `[limits.build]` and `[limits.lsp]` keys follow the Gift v1.0 Zero Magic-Number Classification:
- **Class 1 (Invariant Laws):** Enforced by the compiler regardless of manifest values (e.g., `1 <= smt_max_workers <= max(1, host_cpus / 2)`, `prealloc_cap <= remaining_bytes / min_elem_bytes`, `G_pkg` acyclicity).
- **Class 2 (Configurable Defaults):** All operational budgets above are overridable per workspace or per profile (`dev`, `server`, `ci`) in `gift.toml`.

---

### 2.2 `gift.lock` v2 Schema & Dual-Hash Cryptographic Integrity

`gift.lock` (`version = 2`) guarantees bit-exact, zero-network builds (`CARGO_NET_OFFLINE=true`) across all developer machines and CI runners. In strict adherence to **HC-09**, `gift.lock v2` uses **BLAKE3** for non-TCB supply-chain digests and **SHA-256** strictly for Wall 2 TCB boundaries (`iface_sha256` and `sysroot_sha256`):

```toml
# /gift.lock — Auto-generated by `gift lock`. DO NOT EDIT BY HAND.
version = 2
gift_toolchain = "1.0.0"
rust_toolchain = "1.90.0"
unicode_ver = "16.0.0"
tzdb_blake3 = "b3:9e1a..."
sysroot_sha256 = "sha256:4f8c..."      # Wall 2 / Offline Sysroot boundary (SHA-256)

[[package]]
name = "stripe_sdk"
major = 1
version = "1.4.2"
source = "registry+https://registry.gift-lang.org"
zone = "B"
allow_effects = ["Clock.Mono", "Net.Http"]
archive_blake3 = "b3:7c21..."          # Domain: "GIFT:PKG:ARCHIVE:V2\0"
source_tree_blake3 = "b3:3a90..."      # Domain: "GIFT:PKG:TREE:V2\0" (sorted UTF-8 POSIX Merkle tree)
effect_budget_blake3 = "b3:1d04..."    # Domain: "GIFT:PKG:BUDGET:V2\0" (canonical zone + sorted effects)
iface_sha256 = "sha256:a8b2..."        # Domain: "GIFT:IFACE:HEADER:V2\0" (Wall 2 GFI1 v2 digest)
dependencies = [
  "acme_money@2.1.0",
]
```

#### Lockfile Security & Drift Guarantees
1. **Zero-Network Execution:** `gift check`, `gift verify`, `gift test`, and `gift build` **never** access the network. Missing packages or digest mismatches fail closed with `E-LOCK-DRIFT`.
2. **Canonical Merkle Source Tree (`source_tree_blake3`):** Computed over the sorted UTF-8 relative POSIX paths and raw bytes of `gift.toml` and `src/**/*.gift` (normalized LF line endings, symlinks banned `E-PKG-SYMLINK`).
3. **Explicit Capability Audit Gate (`E-LOCK-BUDGET-DRIFT`):** Updating a dependency version that requests any new effect (e.g., adding `Fs.Write` or `Env.Read`) or zone elevation fails closed with `E-LOCK-BUDGET-DRIFT`. Developers must run `gift lock --audit-caps`, which prints a colorized capability diff and requires explicit confirmation (and CI CODEOWNERS approval on `gift.lock`).

---

### 2.3 Shared Build, Verification & Proof Cache Architecture

To keep 100-engineer / 1M-LOC monorepos sub-second on warm edits and fast on cold CI checkouts, Gift separates **compile-time interface artifacts**, **verification proofs**, and **Rust native codegen** into a 3-layer content-addressed cache:

1. **Layer 1 — Per-Package `GFI1 v2` & `GFTPC001` Proof Cache:**
   - Keyed by `(pkg_source_tree_blake3, dep_iface_sha256_list, toolchain_id, limits_hash)`.
   - Remote read/write cache (HTTP/S3/OCI CAS) shares compiled `GFI1 v2` stubs and `GFTPC001` SMT proof summaries across all 100 engineers and CI. Changing a function body inside `pkg_a` hits the 4-hash early-cutoff firewall and reuses 100% of downstream `GFI1 v2` and `GFTPC001` entries.
2. **Layer 2 — Effect-Pruned `app_host` & Empty-Crate Elision:**
   - `P2/P3` computes `(HostFeatureSet, ZoneMask)` from reachable non-handled effects:
     - **Tier 0 (`rt-cli`):** Pure / Console / Fs / Clock / Config / Args / Exit — depends **only** on `gift-core-axioms` (`#![no_std]`) + `gift-host-rt-cli` (zero external Cargo crates). When `!ZoneMask.has_zone_a()`, `gift run` bypasses `cargo` entirely and invokes pinned `rustc` directly.
     - **Tier 1 (`rt-codec`):** Zero-proc-macro `gift-codec` (no `serde_derive`/`syn`/`quote`).
     - **Tier 2 (`rt-sim`):** 100% synchronous `SimRuntime` (`MemDb`/`MemWal`/`SimClock`/`DstHarness`) for `spec simulate` and `gift test --dst`.
     - **Tier 3 (Async Opt-In):** `rt-http-server`, `rt-http-client`, `rt-db-pg` (`sqlx-core` without `sqlx-macros`), `rt-durable`, `rt-observe` — pulled strictly per reachable effect.
   - Empty crates are elided: `core_m0` is emitted iff `ZoneMask` has Zone A (preserving Wall 2 `#![no_std] -F unsafe_code` isolation); `data_m1` iff Zone C; `dist_m2` iff `Durable`/CPS/MPST.
3. **Layer 3 — Shared Global Target Cache (`$GIFT_HOME/target-cache/<SysrootAbiKey>/`) & Precompiled `.rlib` Sysroot:**
   - `SysrootAbiKey = BLAKE3("GIFT:BUILD:ABI:V1\0" || rustc_version_verbose || target_triple || profile || normalized_rustflags || sysroot_sha256)`.
   - Dev and test builds share precompiled `.rlib`s across all worktrees and projects under `$GIFT_HOME/target-cache/<ABI_KEY>/`, bounded by `[limits.build].dev_cache_max_bytes` (LRU eviction) and accelerated by auto-probed fast linkers (`mold` -> `lld` -> `ld` on Linux; `ld_prime` + `split-debuginfo="unpacked"` on macOS; `lld-link` on Windows) plus `[profile.dev.package."*"] debug = 0`.
   - `mtime`-diff manifest writes ensure Zone B edits never invalidate `core_m0` or Wall 2.
   - **Strict Reproducibility Isolation:** `--release` and `--verify-repro` **never** read from `$GIFT_HOME/target-cache`, precompiled dev `.rlib`s, `dylib`, or Cranelift; they build in an isolated `target/rust-release/` directory with `SOURCE_DATE_EPOCH=0`.

---

### 2.4 `GFI1 v2` Binary Interface Stubs (4-Hash Salsa Early Cutoff + LLM Context Summaries)

Every compiled package emits a canonical, zero-`serde`, little-endian binary interface file `<pkg>.gift_iface` (`GFI1 v2`), bounded by `[limits.verifier_wire].max_gfi1_bytes`.

#### Binary Wire Layout (`GFI1 v2` — 208-Byte Fixed Header)
| Offset | Size | Field | Description |
| :--- | :--- | :--- | :--- |
| `0x00` | 4 B | `magic` | `*b"GFI1"` |
| `0x04` | 2 B | `version` | `2u16` |
| `0x06` | 2 B | `flags` | Bit 0: `has_zone_a`, Bit 1: `has_llm_stub`, Bit 2: `facade_only` |
| `0x08` | 4 B | `unicode_ver` | Packed `(major: u16, minor: u8, patch: u8)` (HC-07) |
| `0x0C` | 4 B | `section_count` | Number of TLV sections (typically `6`) |
| `0x10` | 32 B | `type_effect_hash` | **Hash 1 (SHA-256):** Domain `GIFT:IFACE:TYPE_EFFECT:V2\0` — exported & workspace-exported types, signatures, effect rows, visibility, deprecations. |
| `0x30` | 32 B | `zone_seam_hash` | **Hash 2 (SHA-256):** Domain `GIFT:IFACE:ZONE_SEAM:V2\0` — Zone A/B/C boundaries, capability budgets, `CoherenceIndex` entries. |
| `0x50` | 32 B | `memir_contract_hash` | **Hash 3 (SHA-256):** Domain `GIFT:IFACE:MEMIR:V2\0` — MVS-2A borrow/ownership contracts, `var` aliasing summaries, `StepMode`. |
| `0x70` | 32 B | `spec_summary_hash` | **Hash 4 (SHA-256):** Domain `GIFT:IFACE:SPEC:V2\0` — exported `spec` pre/post-conditions, Evidence Lattice tiers (`Proven`/`Dst`/`Trust`), `VerifiedModulo` obligations. |
| `0x90` | 32 B | `schema_compat_hash` | **Hash 5 (SHA-256):** Domain `GIFT:IFACE:SCHEMA_COMPAT:V2\0` — canonical wire schema fingerprint for Section `0x0005` (HC-04). |
| `0xB0` | 32 B | `core_m0_surface_hash` | **Hash 6 (SHA-256):** Domain `GIFT:IFACE:M0_SURFACE:V2\0` — independent Wall 2 `seam_freeze.rs` surface hash (all-zero if no Zone A items). |

*Header size check: $16 + 6 \times 32 = 208$ bytes exact.*

#### Canonical TLV Sections
- `0x0001 TYPE_EFFECT_TABLE`: Sorted UTF-8 exported (`VIS_PUBLIC` and `VIS_WORKSPACE`) signatures, generic bounds, effect rows, `/// Deprecated` metadata. Excludes `FileId`, byte spans, comments, and private bodies.
- `0x0002 COHERENCE_INDEX`: Canonical `coherent handle E for T` declarations for whole-program orphan/overlap checking (`P1`).
- `0x0003 MEMIR_CONTRACT_TABLE`: Per-function ownership/borrow/stack-bound summaries.
- `0x0004 SPEC_SUMMARY_TABLE`: Exported `spec` contracts and Evidence Lattice levels (`Proven > Dst > Trust`).
- `0x0005 SCHEMA_WIRE_MANIFEST`: Persisted type field names, `BLAKE3` Tier 2 field tags, `#N` Tier 3 tags, tombstones, and `schema_compat_hash` (consumed by `gift bindgen` and migration checkers).
- `0x0006 LLM_CONTEXT_STUB`: Pre-rendered, deterministic, zstd-compressed canonical Gift API stub (`export` + `export(workspace)` signatures, doc-summary first lines, `states` transition graphs, and `spec` invariants — **zero** function bodies).

#### 4-Hash Salsa Early Cutoff & LLM KV-Cache Stability
1. **Surgical Compiler Invalidation:** Downstream Salsa queries subscribe only to the hashes they depend on:
   - Type-checking (`P2/P3`) depends on `type_effect_hash` + `zone_seam_hash`.
   - Memory/borrow lowering (`P4`) depends on `memir_contract_hash`.
   - SMT verification (`P6`) depends on `spec_summary_hash`.
   - Editing a private helper or function body changes **zero** of the 4 hashes → **O(1) early cutoff** across the entire 1M-LOC monorepo.
2. **Token-Efficient AI Context (`gift context --gfi1`):** Autonomous agents and IDE copilots invoke `gift context --gfi1 <pkg_or_file>` to materialize Section `0x0006` stubs for all transitive dependencies of the target file. This achieves **85–95% token compression** compared to raw source ingestion, and because stubs are deterministically sorted and keyed by `(type_effect_hash, spec_summary_hash)`, the LLM prompt prefix remains **KV-cache-stable** across all body edits.

---

### 2.5 Diamond-Dependency Safety Across Major Versions

1. **Minimal Version Selection (MVS) + PubGrub Diagnostics:**
   - Within a single major version (SemVer 2.0), Gift resolves strictly via deterministic **MVS** (selecting the minimum version satisfying all constraints — zero solver nondeterminism, zero surprise upgrades).
   - Incompatible constraints emit PubGrub-style human- and machine-readable incompatibility chains (`E-PKG-CONFLICT`).
2. **Default Single-Version Rule & Explicit Major-Split Coexistence:**
   - By default, a workspace allows at most **one** version per package name (`E-PKG-MAJOR-SPLIT-REQUIRED`).
   - When a 1M-LOC monorepo needs incremental migration across a breaking major version (e.g., `acme_money@1.8.0` and `acme_money@2.1.0`), the root `gift.toml` explicitly authorizes `[workspace.policy] allow_major_split = ["acme_money"]`.
   - Each major version receives a distinct canonical `PkgId = (PkgName, Major)` and mangled codegen namespace (`pkg_acme_money_v1`, `pkg_acme_money_v2`).
3. **Zero Coherent-Effect Orphan Collisions & Nominal Isolation:**
   - The Strict Orphan Rule (`E-COH-ORPHAN`) and whole-program `CoherenceIndex` (`E-COH-OVERLAP`) key every type and effect by full `PkgId = (PkgName, Major)`.
   - Consequently, `acme_money@1::Money` and `acme_money@2::Money` are **nominally disjoint** types; passing a `v1::Money` where `v2::Money` is expected is a clean type error (`E-TYP-MAJOR-VERSION-MISMATCH`) with an actionable diagnostic identifying both `PkgId`s, and their `coherent handle` implementations can **never** collide or silently shadow each other.

---

### 2.6 Strict Zero-RCE Supply Chain & Monotonic Capability Attenuation

Gift eliminates the #1 supply-chain attack vector in modern package ecosystems: arbitrary code execution during dependency installation or compilation.

#### Zero-RCE Build Quarantine (`gift-pkg` Archive Guard)
| Attack Vector | Gift v1.0 Enforcement | Diagnostic Code |
| :--- | :--- | :--- |
| `build.rs` / `postinstall` / shell hooks | **Permanently banned.** Zero build scripts exist in Gift. | `E-SEC-PKG-EXEC-HOOK` |
| Procedural macros (`proc-macro`) | **Permanently banned.** Compile-time metaprogramming is restricted to air-gapped, fuel-bounded `const fn` + read-only `std.reflect` in `gift-vm` (`with []` pure only). | `E-SEC-PKG-EXEC-HOOK` |
| Foreign source/binary payloads (`.rs`, `.c`, `.sh`, `.so`, `.dll`, `.wasm`) | **Banned** in all registry/git packages; packages may contain only `gift.toml` and `src/**/*.gift`. | `E-SEC-PKG-NON-GIFT-FILE` |
| Symlinks / path traversal in tarballs | **Banned** at archive extraction and Merkle hashing. | `E-PKG-SYMLINK` |
| Transitive FFI / unsafe Rust | **Banned.** Native L4/FFI bindings are strictly **root-only** via `trusted_native.lock` (`[workspace.policy] allow_ffi = true`). Dependencies cannot pull native code transitively. | `E-SEC-TRANSITIVE-FFI` |

#### Static Monotonic Capability Attenuation (`E-SEC-DEP-EFFECT-ESCALATION`)
Every dependency edge $U \to V$ in `gift.toml` declares an explicit capability budget $B_{\text{declared}}(U \to V) = (\text{zone}, \text{allow\_effects})$. By default, `zone = "B"` and `allow_effects = []` (100% pure — zero network, zero filesystem, zero env, zero clock).

1. **Monotonic Transitive Attenuation Law:**
   For every package $U$ with effective budget $B_{\text{eff}}(U)$ depending on $V$:
   $$B_{\text{eff}}(U \to V) \;\subseteq\; B_{\text{eff}}(U) \;\cap\; B_{\text{declared}}(U \to V)$$
   A transitive dependency can **never** acquire an effect not granted to its parent along the dependency chain (zero privilege smuggling).
2. **Two-Level Static Enforcement (`P2/P3`):**
   - **Per-Edge Reachable Closure:** Every effect reachable in the call graph across edge $U \to V$ must satisfy $E_{\text{reach}}(U \to V) \subseteq B_{\text{eff}}(U \to V)$.
   - **Whole-Package Ceiling:** Even uncalled or dead-code functions inside $V$ must satisfy $E_{\text{actual}}(V) \cup E_{\text{trans}}(V) \subseteq B_{\text{root\_ceiling}}(V)$, preventing dormant exfiltration payloads from entering the workspace.
   - Any violation emits **`E-SEC-DEP-EFFECT-ESCALATION`** (or **`E-SEC-ZONE-A-EFFECT-VIOLATION`** if a Zone A package references any host effect).
3. **Caller-Delegated Polymorphic Callbacks:** Higher-order functions such as `export fn map_items<T, U, ..e>(xs: Vec<T>, f: fn(T) with [..e] -> U) with [..e] -> Vec<U>` do **not** require `allow_effects` in the library's budget because `..e` is quantified and supplied exclusively by the caller.
4. **Sealed Capability Constructors:** Host effect constructors (`Net.Http`, `Fs.Write`, `Db.Query`, `Env.Read`) are sealed inside `std` (`PkgId(0)`) and `app_host` (L4); third-party packages cannot forge ambient handlers.
5. **Wall 2 Independent Verification:** `gift-verifier` (`#![forbid(unsafe_code)]`, `{syn, sha2}` only) independently audits generated `core_m0::pkg_<name>::*` against `CoreM0CapTable` (`#![no_std]`, `-F unsafe_code`, banning `std::net`/`fs`/`env`/`process`/`ffi`/`extern`) and runs `cap_audit` on Zone B/C generated modules, failing closed on any compiler bug or tampering with **`E-TCB-CAP-BREACH`**.

---

## 3. AI-Native Compiler, `gift-lsp` & Time-Travel Debugging Experience

### 3.1 Salsa 2022 Incremental `gift-lsp` Architecture

`gift-lsp` (invoked via `gift lsp`) is engineered for **$\le 30\text{ ms}$ p95** edit-to-diagnostic latency on 1M-LOC monorepos without memory leaks or whole-workspace invalidation storms:

1. **Zero-Cascade `ModuleSlot` Indirection:**
   - Instead of a monolithic `FileIndex` input (where creating or renaming one file invalidates every query in the monorepo), `GiftDb` maintains a lazily allocated `#[salsa::input] struct ModuleSlot { file: Option<SourceFile> }` keyed by `CanonicalModulePath`.
   - Adding, renaming (`didRenameFiles`), or deleting (`didDeleteFiles`) a `.gift` file mutates only its 1–2 affected `ModuleSlot`s atomically. Whole-workspace inputs (`WorkspaceFiles`) are strictly restricted to global queries (`workspace/symbol`, whole-program `CoherenceIndex`).
2. **3-Tier Durability & Equality Guards:**
   - `HIGH`: Embedded `std` VFS (`PkgId(0)`, URI `gift-std:///...`) and pinned external `GFI1 v2` interfaces.
   - `MEDIUM`: `gift.toml` workspace/package manifests and `[limits.*]` configs.
   - `LOW`: Active workspace `.gift` source buffers and `ModuleSlot`s.
   - Every `set_*` mutation is equality-guarded so identical saves trigger zero recomputation.
3. **Bounded Memory & `GFI1 v2` Firewall:**
   - `module_interface_summary` (4-hash `GFI1 v2` tuple) is unbounded and lightweight, acting as the early-cutoff firewall.
   - Heavy intermediate queries (`parse_file`, `lower_cir`, `check_module`, `memir_module`, `tier1_verify_module`) are LRU-bounded by `[limits.lsp].salsa_heavy_lru` (default `128`), `line_index` by `salsa_line_index_lru` (default `256`), and interned values by `salsa_interned_gc_revisions` (default `3`), with idle eviction and `SourceFile` free-list reuse.
   - `gift-causal` runs inside Salsa strictly as pure `module_causal_fragment(db, file) -> Arc<ModuleCausalFragment>`; mutable runtime causal graphs never enter Salsa.
4. **UTF-8 / UTF-16 Encoding Safety:**
   - Negotiates `PositionEncodingKind::UTF8` when supported by the client, falling back to `UTF16`.
   - Open documents are stored in `ropey::Rope` for $O(\log N)$ incremental `didChange` patching; tracked `LineIndex` performs surrogate-safe clamping between LSP positions and UTF-8 byte offsets.

---

### 3.2 Sub-50ms `gift-vm` Inline Evaluation & Live `spec example` / `spec simulate` Gutter Execution

Engineers and AI agents get immediate runtime feedback without waiting for `rustc` or Docker:

```gift
spec example "applies 10% loyalty discount without rounding drift" {
  let total = apply_discount(Money<Usd>.from_cents(10_000), DiscountBps(1_000))
  assert total == Money<Usd>.from_cents(9_000)
}

spec simulate "order payment and refund under 15% network drops" (seed = 42, steps = 500) {
  with SimNet.faults(drop_rate: 0.15), MemDb.fresh() {
    let order = Order.create(tenant: test_tenant(), amount: Money<Usd>.from_cents(5_000))?
    order.pay(tx_id: TxId("tx_01"))?
    order.refund(reason: "duplicate")?
    assert order is Order<Refunded>
  }
}
```

1. **Zero-`rustc` Execution Path:** `gift-lsp` compiles the edited module's CIR directly to `GFVM1` bytecode and executes it inside the embedded, air-gapped `gift-vm` (bounded by `[limits.lsp].inline_eval_timeout_ms` = `50 ms`, `inline_eval_fuel`, and `[limits.vm].max_arena_bytes`).
2. **Live IDE Gutter & CodeLens:**
   - Every `spec example` and `spec simulate` block renders an inline gutter status icon (`✓ 1.8ms`, `✗ Failed (seed=42, step=17)`, or `▶ Run`) plus hoverable intermediate values and virtual-clock timestamps.
   - `spec simulate` runs against the zero-Docker synchronous `MemDb` + deterministic `SimRuntime` (`EventPQ`), printing the exact `(seed, step_seq)` reproduction coordinates on failure.
3. **Hot-Reload State Preservation (`gift dev`):** Tier I body edits hot-swap `GFVM1` bytecode in `<= 50 ms` p50 while retaining live `MemDb` state and exposing the `/_gift` virtual-clock inspector.

---

### 3.3 Out-of-Salsa `SmtWorkerPool` & Progressive Disclosure Verification

External SMT solvers (`cvc5`) are **strictly forbidden** inside Salsa queries so slow proofs can never stall typing, completions, or hover.

#### Architecture & Cancellation Protocol
- **`SmtWorkerPool`:** A dedicated background worker pool outside `GiftDb`, gated by:
  - Per-file debounce (`[limits.lsp].smt_debounce_ms`, default `250 ms`).
  - Bounded concurrency (`Semaphore([limits.lsp].smt_max_workers)`, Class 1 clamped to `<= max(1, cpus / 2)`).
  - Content-addressed deduplication via `vc_hash = BLAKE3("GIFT:SMT:VC:V2\0" || canonical_vc_smt2)` backed by the persistent `GFTPC001` proof cache.
- **Generation-Stamped Preemptive Cancellation:** Every keystroke increments a monotonic `EditGen(u64)`. When a new `EditGen` supersedes an in-flight VC, `SmtWorkerPool` immediately cancels the task and terminates the entire OS process group (`PR_SET_PDEATHSIG` + `killpg(SIGKILL)` + `waitpid` on Unix; Win32 Job Object on Windows) so zero orphaned `cvc5` processes ever leak.
- **Verified Merge:** Completed Tier 2 results are merged into LSP diagnostics and hover cards **only** if the current Salsa snapshot's `vc_hash` still matches the worker's `vc_hash`.

#### 4-Stage Progressive Disclosure Pipeline
| Stage | Latency Target | Engine | IDE Behavior & Output |
| :--- | :--- | :--- | :--- |
| **Stage 1: Instant Tier 1** | **$< 5\text{ ms}$** | In-process Salsa `tier1_verify_module` (linear arithmetic, congruence closure, interval bounds, typestate reachability) | Synchronous red squiggles and green `✓ Proven (Tier 1)` gutter badges on every keystroke. |
| **Stage 2: Async Tier 2** | **$50\text{ ms} - 5\text{ s}$** (`smt_timeout_ms`) | Out-of-Salsa `SmtWorkerPool` running `cvc5` **without** Alethe proof generation in LSP/dev mode (Alethe -> `GFC1 v2` runs only in `gift verify --strict` / CI) | Streaming gutter spinner `⟳ Verifying...` → upgrades to `✓ Proven (Tier 2)` or transitions to Stage 3 on `SAT`/`UNKNOWN`. |
| **Stage 3: `MARCO` MUS Counterexample** | **$\le 1.5\text{ s}$** (`marco_timeout_ms`) | Bounded `MARCO` MUS/MCS extractor (`marco_max_mus_queries`) + 5-class timeout cause classifier + 500ms DST boundary fuzzer (`gift verify --explain`) | Extracts the **Minimal Unsatisfiable Subset (MUS)** of conflicting constraints and decodes SMT bitvectors/rationals back into **native Gift values** (e.g., `Money<Usd>.from_cents(-1)`, `Order<Draft>`) plus a **runnable `spec example` / `spec simulate` counterexample** directly in the hover card. |
| **Stage 4: 1-Click Quick-Fix** | **Instant** | LSP `textDocument/codeAction` | Offers concrete repairs: (a) add missing guard/precondition (e.g., `when amount.cents() > 0`), (b) insert the generated `spec example` regression test, or (c) insert an audited escape hatch `by trust(reason: "...", ticket: "JIRA-...", expires: "YYYY-MM-DD")` (compiled as a checked runtime `CoreErr` guard; emits `W-SPEC-TRUST-EXPIRING-SOON` 14 days prior and hard-fails CI past `expires`). |

---

### 3.4 Autonomous Coding Agent Contract: `gift check --json` (`gift.diag.v1`)

Gift v1.0 is designed from the ground up to maximize autonomous coding agent **`pass@1`** and single-turn self-repair rates. Running `gift check --json` (or `gift verify --json`) emits a strict **NDJSON** stream conforming to schema `gift.diag.v1`:

```json
{
  "schema": "gift.diag.v1",
  "severity": "error",
  "code": "E-VER-POSTCOND-FAILED",
  "category": "VER",
  "message": "Postcondition `self.balance.cents() >= 0` may be violated in `on withdraw`",
  "spec_immutable": true,
  "span": {
    "file": "packages/ledger/src/account.gift",
    "byte_lo": 1420,
    "byte_hi": 1478,
    "line_lo": 42,
    "col_lo": 5,
    "line_hi": 44,
    "col_hi": 6
  },
  "mus_explanation": {
    "minimal_unsat_spans": [
      { "file": "packages/ledger/src/account.gift", "line_lo": 39, "label": "withdrawal amount unbounded: `amount.cents() == 1001`" },
      { "file": "packages/ledger/src/account.gift", "line_lo": 48, "label": "invariant requires `self.balance.cents() >= 0`" }
    ],
    "counterexample_gift": {
      "self.balance": "Money<Usd>.from_cents(1000)",
      "amount": "Money<Usd>.from_cents(1001)"
    },
    "runnable_spec_example": "spec example \"repro_withdraw_underflow\" {\n  var acc = Account.init(balance: Money<Usd>.from_cents(1000))\n  // fails invariant when withdrawing 1001 cents\n}"
  },
  "fix_edits": [
    {
      "applicability": "MachineApplicable",
      "description": "Guard withdrawal against insufficient funds",
      "spec_mutating": false,
      "edits": [
        {
          "file": "packages/ledger/src/account.gift",
          "byte_lo": 1416,
          "byte_hi": 1416,
          "replacement": "    if amount.cents() > self.balance.cents() { fail AccountErr.InsufficientFunds }\n"
        }
      ]
    }
  ],
  "context_gfi1_ref": {
    "package": "ledger",
    "type_effect_hash": "sha256:9c12...",
    "spec_summary_hash": "sha256:41ab..."
  }
}
```

#### Agent-Centric Design Guarantees
1. **Minimal-Diff `MachineApplicable` Patches:** Compiler errors for common cross-language LLM slips (`::<T>` turbofish, `.<T>`, `let mut`, `@` attributes, post-arrow `with [...]`, missing call-site `var`, `nil`/`null`) emit deterministic, byte-exact `MachineApplicable` `fix_edits` that agents (or `gift check --fix`) apply directly without regenerating entire files.
2. **Anti-Reward-Hacking `spec_immutable: true` Guard:** When a verification failure occurs on a `spec` block, `gift.diag.v1` sets `"spec_immutable": true` and marks any edit touching `spec` lines as `"spec_mutating": true`. Autonomous agent harnesses and CI (`enforce_spec_immutable_ci = true`) reject patches that weaken or delete `spec` assertions instead of fixing the implementation.
3. **Canonical Formatting Zero-Noise Diffs:** Running `gift fmt` enforces the Zero Column Alignment Law (`F1`–`F10`), guaranteeing $O(1)$ minimal diffs and deterministic round-tripping (`fmt(fmt(x)) == fmt(x)`).

---

### 3.5 `GFTSPAN2` / `GSP2` Time-Travel Debugging & 1-Command `gift replay`

Production incidents in Gift are deterministically reproducible inside the developer's IDE in one command — with **zero** generated Rust (`_sN`, `__bb`, `.rs`) leakage and **zero** customer PII exposure.

#### Strict 3-Format Separation (NC-04)
| Binary Format | Hash | Role in Time-Travel Debugging |
| :--- | :--- | :--- |
| **`GFTSPAN2`** (`target/gift_spans.bin` or OCI 1.1 referrer) | **BLAKE3** (`GIFT:SPAN:BUILD:V2\0`) | Debug & source-span symbol table mapping generated Rust locations, `SpanId(u32)` in `CoreErr`, and `GFVM1` bytecode PCs back to exact `.gift` files, lines, and variable names. **Never** contains runtime state. |
| **`GSP2`** (`*.gsp2` / DB checkpoint blob) | **BLAKE3** (`GIFT:CPS:SNAP:V2\0`) | `PersistedCps<S>` durable workflow snapshot format capturing exact Zone A/B state machines and suspended continuation frames at every checkpoint boundary. |
| **`GFTREC01`** (`*.gftr` flight recorder) | **BLAKE3** (`GIFT:REC:TRACE:V1\0`) | Deterministic flight-recorder log capturing inbound events, `StepCtx` (`logical_mono`, `wall_utc`, `step_seq`, `epoch`), external oracle responses, and `GSP2` checkpoint references. |

#### 1-Command IDE `gift replay` & Native DAP Time-Travel Flow
1. **Zero-Friction Invocation:** From the terminal or an IDE CodeLens / alert link:
   ```bash
   gift replay incident_2026_11_24.gftr --ide
   # or headless CLI debugger:
   gift debug --replay incident_2026_11_24.gftr
   ```
2. **Build-Hash & Symbolication Alignment:** `gift-lsp`'s embedded Debug Adapter Protocol (DAP) server verifies the `build_hash` in `incident.gftr` against the local or OCI-fetched `GFTSPAN2` table and hydrates the exact `GSP2` checkpoint preceding the fault.
3. **True Reverse-Step & Checkpoint Scrubbing:** Because `GFTREC01` records every nondeterministic boundary and `GSP2` stores periodic snapshots, the DAP server supports:
   - `Step Forward` / `Step Back` (`reverseContinue`, `stepBack`) down to individual `on` transitions and `GFVM1` statements.
   - `Jump to Step(step_seq)` — restores the nearest preceding `GSP2` snapshot and deterministically fast-forwards `SimRuntime` to `step_seq` in milliseconds.
   - **Zero Rust Leakage:** Stack frames, `CoreErr { code, span, ctx }`, and variable watches are symbolicated strictly through `GFTSPAN2` into Gift types (`Order<Paid>`, `Money<Usd>`); raw Rust frames remain hidden unless `--raw-backtrace` is passed.
4. **PII-Safe Redaction Boundary (`GFENV1`):** Any field wrapped in `Secret<T>` or `SealedPii<T>` is recorded in `GFTREC01` as an opaque AEAD ciphertext envelope (`GFENV1`) plus structural length/tag metadata. Local developer `gift replay` executes bit-exact state transitions without holding production decryption keys, rendering `<Redacted:SealedPii>` in the IDE watch panel.
5. **1-Click Regression Export:** Clicking **"Export as `spec simulate`"** inside the IDE time-travel scrubber minimizes the `GFTREC01` trace and emits a self-contained `spec simulate` test case ready to commit in the bugfix PR.

---

## 4. Unified Diagnostic, Limit & SLO Reference

### 4.1 Module, Package, Supply-Chain & Workflow Diagnostic Codes

| Code | Pass | Trigger Condition |
| :--- | :--- | :--- |
| `E-MOD-001` | P0.5 | Attempt to import `src/main.gift`. |
| `E-MOD-002` | P0.5 | Forbidden `mod.gift` filename detected. |
| `E-MOD-003` | P0.5 | Non-`snake_case` ASCII directory or `.gift` filename. |
| `E-MOD-004` | P0.5 | Local module or dependency collides with reserved `std` root. |
| `E-MOD-005` | P0.5 | Local `src/` module shadows a declared `[dependencies]` alias. |
| `E-MOD-006` | P0.5 | Forbidden wildcard import (`use foo.*`). |
| `E-MOD-REEXPORT-CYCLE` | P1 | Circular `export use` re-export chain within a package. |
| `E-VIS-001` | P1 | Re-export attempts forbidden visibility promotion. |
| `E-VIS-WORKSPACE-ESCAPE` | P1 | External package references an `export(workspace)` item. |
| `E-VIS-PRIVATE-IN-PUBLIC` | P2 | Public/workspace signature exposes a narrower-visibility type or effect. |
| `E-VIS-FACADE-BYPASS` | P1 | External import bypasses `src/lib.gift` on a `facade_only = true` package. |
| `E-PKG-CYCLE` | P0.5 | Cyclic dependency detected in inter-package graph $G_{\text{pkg}}$. |
| `E-PKG-CONFLICT` | P0.5 | Unsatisfiable SemVer constraints (emits PubGrub explanation). |
| `E-PKG-MAJOR-SPLIT-REQUIRED` | P0.5 | Multiple major versions of a package without `[workspace.policy] allow_major_split`. |
| `E-PKG-SYMLINK` | P0.5 | Symlink detected inside package source tree or archive. |
| `E-LOCK-DRIFT` | P0.5 | `gift.lock v2` missing, stale, or digest mismatch under offline build. |
| `E-LOCK-BUDGET-DRIFT` | P0.5 | Dependency capability budget changed without `gift lock --audit-caps`. |
| `E-SEC-PKG-EXEC-HOOK` | P0.5 | Package contains `build.rs`, proc-macro, or install script. |
| `E-SEC-PKG-NON-GIFT-FILE` | P0.5 | Registry/git package contains non-Gift source or binary payload. |
| `E-SEC-TRANSITIVE-FFI` | P0.5 | Non-root dependency attempts to declare or pull native FFI. |
| `E-SEC-DEP-EFFECT-ESCALATION` | P2/P3 | Dependency invokes or exposes an effect exceeding its monotonic `allow_effects` budget. |
| `E-SEC-ZONE-A-EFFECT-VIOLATION` | P2/P3 | Zone A package or module references a banned host effect. |
| `E-TCB-CAP-BREACH` | P8 | Wall 2 `gift-verifier` detected unauthorized capability or forbidden `std::*` import. |
| `E-COH-ORPHAN` / `E-COH-OVERLAP` | P1 | Orphan or overlapping `coherent handle` across `PkgId = (PkgName, Major)`. |
| `E-TYP-MAJOR-VERSION-MISMATCH` | P2 | Value from `pkg@V1` passed where `pkg@V2` is expected under `allow_major_split`. |
| `W-DEPRECATED` | P2 | Usage of an item annotated with `/// Deprecated(...)` (waivable with `expires`). |
| `W-SPEC-TRUST-EXPIRING-SOON` | P6 | `by trust(...)` expires within 14 days (hard error `E-VER-TRUST-EXPIRED` past date). |

---

### 4.2 End-to-End 100-Engineer / 1M-LOC Monorepo SLOs

| Workflow | Target Latency (8-Core Dev Machine) | Mechanism |
| :--- | :--- | :--- |
| `gift lsp` edit → diagnostics (1M-LOC monorepo) | **$\le 30\text{ ms}$ p95** | Salsa 2022 `ModuleSlot` + 4-hash `GFI1 v2` early cutoff + bounded LRU |
| `gift-vm` inline `spec example` / `spec simulate` gutter run | **$\le 50\text{ ms}$ p50** | Embedded `GFVM1` + `MemDb` + fuel-bounded `[limits.lsp]` |
| `gift dev` hot-reload (Tier I body edit) | **$\le 50\text{ ms}$ p50** | `GFVM1` bytecode swap preserving live `MemDb` state |
| Tier 1 in-process verification (per function) | **$< 5\text{ ms}$ p95** | Synchronous Salsa `tier1_verify_module` |
| Tier 2 `cvc5` + `MARCO` MUS rescue (failing VC) | **$\le 1.5\text{ s}$** | Out-of-Salsa `SmtWorkerPool` + `GFTPC001` cache + bounded `MARCO` |
| Warm native build — Tier 0 CLI / Tier 3 Async Service | **$\le 250\text{ ms}$** / **$\le 1.2\text{ s}$** | Direct `rustc` bypass / `$GIFT_HOME/target-cache` + `mold`/`lld` |
| `gift context --gfi1` token compression | **85–95% reduction** | `GFI1 v2` Section `0x0006` KV-cache-stable stubs |
| `gift replay incident.gftr --ide` time-travel jump | **$\le 150\text{ ms}$** | `GSP2` checkpoint restore + `GFTREC01` fast-forward + `GFTSPAN2` symbolication |
