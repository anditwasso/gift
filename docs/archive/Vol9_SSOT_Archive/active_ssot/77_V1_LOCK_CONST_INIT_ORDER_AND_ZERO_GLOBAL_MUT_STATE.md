# 77. v1.0 Irreversible Lock A13: Zero Global Mutable State & Deterministic Acyclic `const let` Initialization

> **Document ID:** `77_V1_LOCK_CONST_INIT_ORDER_AND_ZERO_GLOBAL_MUT_STATE.md`  
> **Milestone:** Milestone 40 — v1.0 Irreversible Pre-Implementation Locks (Pure Design Only — Zero Rust Implementation)  
> **Problem Solved:** **v1.0 Irreversible Class A13** — Permanently Banning Global Mutable State (`E-SYN-NO-GLOBAL-VAR`) & Locking Deterministic Acyclic Module `const let` Evaluation (`P3.75` in `gift-vm` Role 4, `E-CONST-CYCLE`, `[limits.comptime].max_const_fuel`, Zero-Cost `.rodata` in `Rust-0`)  
> **Authoritative Cross-References:**  
> - `00_SUPREME_AUDIT_CONSTITUTION.md` (Permanent 25-Point Supreme Audit Constitution, Laws L01–L25)  
> - `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 5: Macro-Free Safe Compile-Time Metaprogramming `P3.75` in `gift-vm` Role 4)  
> - `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` (Filesystem-as-Module, Zero-RCE Supply Chain, `gift.lock` v2)  
> - `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (`gift.diag.v1` NDJSON Schema & Orthogonal Diagnostic Registry)  
> - `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md` (`P1.0` Fixed-Point Name Resolution, `GlobalDefId`, `GFI1 v2` Compact Stubs, Salsa 2022)  
> - `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md` (`ProdRuntime`/`SimRuntime` Parity, Deterministic Crash/Restart Semantics)  
> - `68_V1_LOCK_STD_PRELUDE_MAIN_ENTRYPOINT_AND_REEXPORTS.md` (`fn main()` Entrypoint Lifecycle, `AppHost`, `export use` Facades)  
> - `APPENDIX_A_FROZEN_EBNF.ebnf` (Closed LL(2) Grammar — 7 Top-Level Constructs, 30 Frozen Keywords, 0 `@`)  
> - `APPENDIX_B_GIFT_TOML_LIMITS.toml` (Class 1 Hard Laws vs. Class 2 `gift.toml [limits.*]` Policies)  
> **Constitutional Compliance Locks:** **`+0` global keywords** (frozen at 30, Law L06) · **`+0` `@` attributes** (`TokenKind::At` deleted, Law L04) · **`+0` top-level constructs** (frozen at 7, Law L05) · **`+0` new stdlib modules** (frozen at 30 `std.*`, Doc 52) · **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB** (Law L12) · **Pure Design Only** (zero `.rs` files, Law L02).

---

## 0. Executive Summary: Why Class A13 Is an Irreversible v1.0 Lock

Every mainstream systems and backend language that ships v1.0 with ambient global mutable state or runtime module-initialization hooks pays a permanent, unfixable architectural tax:

- **C/C++** suffers the *Static Initialization Order Fiasco* across translation units and hidden `.init_array` constructors executing before `main()`.
- **Go** permits package-level `var` and implicit `func init()`, creating hidden import-order side effects, untestable singletons, and data races across concurrent tests.
- **Rust** permits `static mut`, `OnceLock<T>`, `LazyLock<T>`, and global `Mutex`/`Atomic*` singletons, allowing any library deep in the dependency graph to smuggle ambient mutable state, cross-tenant caches, or non-deterministic initialization past function signatures.
- **Python / TypeScript / Java** execute arbitrary imperative code at module import/class-load time, making cold-start behavior order-dependent and turning benign `import` statements into supply-chain RCE vectors.

If Gift v1.0 allowed top-level `var`, `static mut`, `OnceLock`, or `init()` hooks—even behind a warning or opt-in flag—the entire ecosystem would immediately ossify around ambient singletons, **irreversibly invalidating three foundational Gift v1.0 theorems**: Zone A `core_m0` purity, Rank-2 `'t` multi-tenant isolation, and `SimRuntime` deterministic simulation testing (DST).

This specification permanently locks **Class A13** for Gift v1.0 (`edition = "2026"`):

1. **Lock A13.1 — Permanent Ban on Global Mutable State & Runtime Startup Hooks (`E-SYN-NO-GLOBAL-VAR`):** Module top-level `var`, bare `let`, `static`, `static mut`, `OnceLock`/`LazyLock` singletons, and `init()` hooks are permanently illegal in Gift. Compiled Gift binaries emit **zero** `.init_array` / `__mod_init_func` / `.CRT$XCU` user constructors. All shared runtime state MUST flow explicitly through algebraic effects (`with Db + Cache + Config`) or persistent `design` aggregates (`design Entity(id: Id) in Db`).
2. **Lock A13.2 — Deterministic Acyclic Module `const let` Evaluation (`P3.75`):** The **sole** module-level value binding allowed in Gift is `const let name: T = const_expr` (pure `with []`, `!CPS`, Zone-A-compatible value types), evaluated completely at compile time inside air-gapped **`gift-vm` Role 4** (`P3.75`) over a binding-granular cross-module dependency DAG (`E-CONST-CYCLE` on cycles), strictly bounded by `[limits.comptime].max_const_fuel`, cached by `BLAKE3("GIFT:CONST:V1\0")`, and lowered directly into read-only `.rodata` in `Rust-0` with **zero runtime startup cost** and **+0 LOC to Wall 2 `{syn, sha2}` TCB**.

---

## Part 1: Permanently Banning Global Mutable State (`E-SYN-NO-GLOBAL-VAR`)

### 1.1 Syntactic & Binary Prohibition (`P0.5` Parser Lock & Zero-`.init_array` Invariant)

In Gift v1.0 (`APPENDIX_A_FROZEN_EBNF.ebnf`), the closed `TopItem` production permits only the **7 irreducible top-level constructs** (`use`, `type`, `effect`, `fn`, `handle`, `spec`, `design`), plus contextual `const let` compile-time value definitions and `decide` typed holes:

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

ConstLetDecl    ::= "const" "let" ConstBind ( ":" TypeRef )? "=" ConstExpr Semi
```

**Hard Syntactic Bans at `P0.5` (Zero Recovery into Mutable Globals):**
1. **Top-level `var`** (`var counter = 0`, `export var pool = ...`) -> **`E-SYN-NO-GLOBAL-VAR`** (fatal parse/syntax lock; never lowered).
2. **Top-level bare `let`** (`let limit = 100` without leading `const`) -> **`E-SYN-TOP-LEVEL-LET-REQUIRES-CONST`** (with `MachineApplicable` fix inserting `const ` if the RHS is pure, or redirecting to `with Config` / `fn main()` if impure).
3. **Foreign singleton keywords** (`static`, `static mut`, `mut`, `global`, `const var`) -> **`E-SYN-NO-GLOBAL-VAR`** (recognized in parser error-recovery production for high-signal migration diagnostics without adding any global reserved keyword).
4. **Module startup hooks** (`init { ... }`, `fn init()` used as implicit startup hook) -> **`E-SYN-NO-INIT-HOOK`** if bare `init { ... }` is written; a normal `fn init(...)` is an ordinary callable function that is **never** automatically invoked at program startup.
5. **Interior-mutability cells in pure types:** Gift's frozen 30-module `std.*` exposes **zero** `Cell<T>`, `RefCell<T>`, `OnceLock<T>`, `LazyLock<T>`, `Mutex<T>`, or `Atomic*` value types in Zone A or Zone B. Mutable local values exist solely via stack-scoped MVS-2A `var` bindings (Law L15), and shared concurrent state exists solely via explicit algebraic effects (`with Cache`, `with Db`, `with Metrics`) or persistent `design` state machines.

**Binary Startup Invariant (Zero-`.init_array` Law):**
> **Invariant A13-BIN:** For every Gift package compiled through `P6` (`Rust-0` codegen), the compiler emits **zero** link-time static constructors (`.init_array` on ELF, `__DATA,__mod_init_func` on Mach-O, `.CRT$XCU` on PE/COFF) for any Gift module. Execution of user code begins strictly at the single canonical entrypoint `fn main()` (Doc 68).

---

### 1.2 Three Formal Impossibility Proofs: Why Global Mutable State Destroys Gift v1.0

Any single global mutable cell (`var`, `static mut`, `OnceLock<T>`, `LazyLock<T>`, or Go-style `init()`) violates three non-negotiable mathematical properties of Gift v1.0.

#### Theorem A13-1 — Destruction of Zone A `core_m0` Purity, Totality & Wall 2 Verification Soundness

**Setup:** Every Zone A `core_m0` transition compiles to the double-buffered pure ABI:
$$\text{step} : (\&\text{State},\ \&\text{mut StepScratch}) \to \text{StepDecision}$$
Wall 2 (`gift-verifier`, `{syn, sha2}` TCB) certifies `spec` invariants (`must`, `conserves`, `when`) over the explicit state $\text{State}$ and explicit inputs $\text{Event}$ via `GFC1 v2` SMT proofs, and Path C (`gift-vm` DDC oracle) verifies bit-for-bit `GFCBOR1` equivalence against Path A (`Rust-0` + `rustc`).

**Proof of Breakage:**
Suppose a Zone A function or `design` transition can read or mutate a hidden global cell $g \in \Sigma_{\text{hidden}}$ (even a "write-once" `OnceLock<T>` initialized lazily on first call):
1. **Referential Transparency Collapse:** Two invocations $\text{step}(s, e)$ with identical explicit arguments $(s, e)$ observe $g_1 \neq g_2$, producing $\text{step}(s, e) \mapsto d_1 \neq d_2$. The function is no longer a mathematical function of its signature.
2. **Wall 2 Proof Unsoundness:** The SMT encoding in `GFC1 v2` quantifies over $\text{State} \times \text{Event}$ and has no symbol for $\Sigma_{\text{hidden}}$. A `spec` proving $\forall s.\ \text{conserves}(s.\text{total})$ holds on the modeled state while a hidden `static mut` accumulator silently alters transition branches in production — creating an undetectable soundness gap between `Proven` certificates and runtime execution (violating Law L12 & Law L13).
3. **Path A vs. Path C DDC Divergence:** A `OnceLock` populated by OS environment variables, wall-clock time, or first-caller arrival order causes `Rust-0` (Path A) and `gift-vm` (Path C) to diverge bit-for-bit on identical `GFCBOR1` inputs.
4. **Zone A Stack/Alloc Contamination:** Lazy global initialization (`OnceLock::get_or_init`) requires either OS futex/mutex synchronization or heap allocation, directly violating Zone A `core_m0`'s `#![no_std]`, zero-`alloc`, zero-lock, bounded-`WCF_upper` execution law (Law L14). $\blacksquare$

#### Theorem A13-2 — Destruction of Rank-2 `'t` Multi-Tenant Isolation & `Tenant` Brand Non-Interference

**Setup:** Per Law L18, Gift enforces multi-tenant isolation by installing a rank-2 branded `Tenant<'t>` capability once at the request boundary. All tenant-scoped storage (`Db`, `Cache`, `Search`) and `Secret<T>` / `SealedPii<T, S, P>` values are statically bound to `'t` and checked by Mode 3 IFC/TINI.

**Proof of Breakage:**
Let two concurrent requests execute in the same OS process under distinct existential tenant brands `'t1` ($\tau_1$) and `'t2` ($\tau_2$), where $\tau_1 \neq \tau_2$.
1. **Unmediated Cross-Tenant Channel:** Any process-global mutable binding `var cache: Map<K, V>` or `OnceLock<Client>` lives at lifetime `'static` (outside both `'t1` and `'t2`). If a handler for $\tau_1$ writes $v_1$ into $g$, a subsequent handler for $\tau_2$ can read $v_1$ from $g$ without possessing `Tenant<'t1>`, bypassing Postgres `FORCE ROW LEVEL SECURITY`, Tantivy pre-RRF tenant filters, and Mode 3 IFC checks.
2. **Ambient Authority Laundering:** Even a "read-only after init" `OnceLock<DbPool>` or `OnceLock<Config>` smuggles an unbranded ambient capability into arbitrary functions whose signatures claim `with []` (pure). Static capability attenuation in `gift.toml` (Law L22) becomes unenforceable because any transitive dependency can read the global handle without declaring `with Db` or `with Config`.
3. **Secret Lifetime Leakage:** A `Secret<T>` or tenant key cached in a global mutable map cannot be deterministically zeroized on tenant session exit or `VmInstancePool` tenant switch. $\blacksquare$

#### Theorem A13-3 — Destruction of `SimRuntime` DST Determinism & Crash-Clean Replay Parity

**Setup:** Per Doc 51, Gift's deterministic simulation testing engine (`SimRuntime`) runs an entire multi-node distributed cluster inside a **single OS process** driven by a deterministic PRNG seed, simulating node crashes, power-loss volatile-memory wipes, network partitions, clock skew, and concurrent restarts.

**Proof of Breakage:**
1. **Cross-Node & Cross-Crash Contamination:** In `SimRuntime`, Node A and Node B execute the same compiled Gift code inside one OS process. A process-global `var` or `OnceLock` is **physically shared** across simulated Node A and Node B—creating an impossible teleportation channel that bypasses simulated network partitions! Worse, when `SimRuntime` simulates a hard crash (`SIGKILL`) and restart of Node A, process-global `var` / `OnceLock` memory **survives the crash**, falsifying volatile-memory recovery testing.
2. **Seed Non-Reproducibility Across Parallel Tests:** Running `gift test --dst` with seeds $S_1, S_2, \dots, S_k$ in parallel threads inside one test binary causes seeds to corrupt each other's global `var` / `OnceLock` state, turning a deterministic bug reproducer (`seed = 0x4A9F...`) into a flaky Heisenbug.
3. **Go `init()` Import-Order Fragility & Supply-Chain RCE:** Implicit `init()` functions execute in an unspecified or brittle import-graph order before `SimRuntime` can even install its deterministic `Clock`, `Rng`, and `Net` handlers—and allow a transitive dependency to execute arbitrary side-effectful code merely by being linked (violating Law L22). $\blacksquare$

---

### 1.3 Mandatory Gift v1.0 Architecture: How Shared Runtime State Flows

Eliminating global mutable state does **not** eliminate shared runtime state—it makes every state dependency **explicit, tenant-scoped, testable in `SimRuntime`, and auditable from the function signature**.

| Legacy Anti-Pattern (Banned in Gift) | Failure Mode | Canonical Gift v1.0 Replacement | Mechanism |
| :--- | :--- | :--- | :--- |
| `var req_count: U64 = 0` | Race condition, cross-tenant leak, survives DST crash | `fn handle_req(...) with Metrics { Metrics.inc("req_total") }` | Algebraic effect (`std.observe.Metrics`) |
| `static CACHE: OnceLock<Map<K, V>>` | Cross-tenant data leak, untestable invalidation | `fn get_rate(k: Key) -> Rate with Cache + Tenant { ... }` | Scoped `Cache` effect bound to `Tenant` |
| `static CFG: OnceLock<AppConfig>` | Hidden ambient dependency, blocks per-test config overrides | `fn charge(...) with Config<BillingCfg> { ... }` | Read-only `Config` effect installed in `fn main()` |
| `static DB_POOL: LazyLock<Pool>` | Implicit I/O in pure functions, bypasses `gift.toml` attenuation | `design Account(id: AccountId) in Db` or `with Db` | Persistent `design` / `Db` effect handler |
| Go `func init() { register(...) }` | Import-order fiasco, pre-`main` RCE, untestable | Explicit `const let` lookup table (`P3.75`) or `handle` wiring in `fn main()` | Acyclic `const let` `.rodata` + explicit `AppHost` |
| `static REGEX: OnceLock<Regex>` | Runtime init latency + heap alloc on first call | `const let email_dfa: StaticDfa = Regex.compile_const("^...")` | `P3.75` compiled `StaticDfa` in `.rodata` |

**Idiomatic Gift v1.0 Example (Zero Global Mutable State, Full `SimRuntime` Parity):**
```gift
use std.time.{Duration}
use std.observe.{Metrics}

// 1. Pure compile-time constant (P3.75 -> .rodata, zero startup code)
export const let max_retry_window: Duration = 30s
const let default_fee_bps: U64 = 25

// 2. Runtime configuration & shared state flow strictly via algebraic effects
effect BillingConfig {
    fn merchant_fee_bps() -> U64
}

export fn compute_fee(amount_cents: U64) -> U64 ! Overflow with BillingConfig + Metrics {
    let bps = BillingConfig.merchant_fee_bps()
    let fee = (amount_cents *? bps) / 10_000
    Metrics.inc("billing.fee_computed")
    fee
}
```
In production (`fn main()`), `AppHost` reads `BillingConfig` once from environment/secret-store and installs the handler (`with handle BillingConfig { ... }`). In `SimRuntime` DST, each simulated node installs its own isolated `BillingConfig` and `Metrics` handler—achieving 100% crash-clean, multi-tenant, deterministic parity.

---

### 1.4 Zone C FFI Containment Rule

External C or Rust libraries wrapped via `extern effect` in **Zone C** (e.g., an HSM driver, OpenSSL/ring context, or OS allocator) may internally possess C `static` state. Gift enforces strict **Zero-Contamination Containment** (Law L14):

1. Such state is **never** directly visible as a Gift variable; it is accessible **only** by invoking an `extern effect` operation declared in the function's `with ...` effect row.
2. Zone A `core_m0` modules cannot invoke `extern effect` (`E-ZONE-VIOLATION`).
3. Every `extern effect` is subject to `gift.toml` monotonic capability attenuation (`[host.extern."..."] tier = "Sandboxed" | "Trusted"`) and can be replaced with a deterministic pure `handle` in `SimRuntime` DST without linking the native library.

---

## Part 2: Deterministic Acyclic Module `const let` Evaluation (`P3.75`)

### 2.1 Grammar, Naming, Visibility & Type Eligibility

#### 2.1.1 Frozen EBNF Grammar (`+0` Global Keywords, `+0` Top-Level Constructs)

Reconciling `APPENDIX_A_FROZEN_EBNF.ebnf`, `const` remains a **contextual `LL(2)`-disjoint modifier** (never added to the 30 global reserved keywords, Law L06) parsed only before `let`, `fn`, `if`, `for`, or type-level `const N: UInt` parameters:

```ebnf
ConstLetDecl    ::= "const" "let" ConstBind ( ":" TypeRef )? "=" ConstExpr Semi
ConstBind       ::= LowerIdent
                  | "(" ConstBind ( "," ConstBind )* ","? ")"
                  | "{" ConstFieldBind ( "," ConstFieldBind )* ","? "}"
ConstFieldBind  ::= LowerIdent ( ":" ConstBind )?
```

**Strict Surface Rules:**
1. **Naming Constitution (Law L07):** Every bound identifier in `ConstBind` MUST be a `LowerIdent` (`snake_case`, e.g., `max_retries`, `fee_bps`, `iso_4217_codes`). Using `UpperIdent` (`MAX_RETRIES` or `MaxRetries`) is rejected by the lexer/parser naming constitution (`E-LEX-IDENT-CASE`) so `UpperIdent` remains 100% reserved for Types, Effects, Designs, and Constructors.
2. **Explicit Type Annotation on `export const let` (`E-CONST-EXPORT-MISSING-TYPE`):**
   - Module-private `const let` MAY omit `: TypeRef` when the type is uniquely inferable from `ConstExpr` (e.g., `const let timeout = 5s` infers `Duration`).
   - Public/exported `export const let` (including `export(pkg)` and `export(workspace)`) **MUST** include an explicit `: TypeRef` (e.g., `export const let max_batch: UInt = 128`).
   - **Rationale:** Guarantees that `GFI1 v2` interface stubs (Doc 48) can be extracted during `P1.5` without forcing full body inference or cascading Salsa invalidations across downstream crates. Missing annotations emit `E-CONST-EXPORT-MISSING-TYPE` with a `MachineApplicable` quick-fix inserting the inferred `: TypeRef`.
3. **Irrefutable Destructuring Only:** `ConstBind` permits irrefutable tuple/record destructuring of a pure `const fn` return value (e.g., `const let (min_bps, max_bps): (U64, U64) = compute_bounds()`). Refutable patterns (enum variants, literals) are rejected at `P0.5`/`P1.5`.

#### 2.1.2 `Pure` & `!CPS` Type/Expression Eligibility Gate

Every `ConstExpr` and every `const fn` reachable from a `const let` MUST satisfy **all five** static gates checked prior to `P3.75` bytecode emission:

| Gate | Requirement | Rejected Examples | Diagnostic |
| :--- | :--- | :--- | :--- |
| **G1: Pure Effect Row** | Effective effect row MUST be empty (`with []`). | `Db.query(...)`, `Clock.now()`, `Env.get(...)`, `Rng.u64()`, `extern effect` | `E-CONST-IMPURE-OR-SECRET` |
| **G2: Strictly `!CPS`** | Zero suspension, `parallel`, `race`, `yield`, or `PersistedCps` frames. | `parallel { ... }`, `race { ... }` | `E-CONST-IMPURE-OR-SECRET` |
| **G3: `.rodata`-Freezeable Type** | Resulting type $T$ MUST satisfy `ConstFreezeable(T)` (defined below). | `Vec<T>`, `Map<K, V>`, `Bytes`, `Design<S>`, `Lease`, `FileHandle`, `TypeInfo` (escaping `std.reflect`) | `E-CONST-IMPURE-OR-SECRET` / `E-REFLECT-RUNTIME-ESCAPE` |
| **G4: Zero Secrets in `.rodata`** | $T$ MUST NOT contain `Secret<U>` or `SealedPii<U, S, P>` at any nesting depth. | `const let api_key: Secret<Str<64>> = ...` (would bake plaintext secret into binary `.rodata`!) | `E-CONST-IMPURE-OR-SECRET` |
| **G5: Bounded / Acyclic Zone A Core** | Calls only `const fn`, pure operators, `const if`, `const for`, `BoundedFold`, and read-only `std.reflect` (erased before exit). | Runtime non-`const fn`, opaque FFI calls | `E-CONST-IMPURE-OR-SECRET` |

**Inductive Definition of `ConstFreezeable(T)`:**
$$\begin{aligned}
\text{ConstFreezeable}(T) \iff\ & T \in \{\text{Unit}, \text{Bool}, \text{Char}, \text{Int}, \text{UInt}, \text{I8..I128}, \text{U8..U128}, \text{Decimal}\langle S\rangle, \text{Duration}, \text{StaticDfa}\} \\
&\lor\ T = \text{Str}\langle N\rangle \lor T = \text{Bytes}\langle N\rangle \text{ (fixed-cap)} \\
&\lor\ (T = [U; N] \land \text{ConstFreezeable}(U)) \\
&\lor\ (T = \text{BoundedVec}\langle U, N\rangle \land \text{ConstFreezeable}(U)) \\
&\lor\ (T = \text{BoundedSet}\langle U, N\rangle \land \text{ConstFreezeable}(U)) \\
&\lor\ (T = \text{BoundedMap}\langle K, V, N\rangle \land \text{ConstFreezeable}(K) \land \text{ConstFreezeable}(V)) \\
&\lor\ (T = \text{Option}\langle U\rangle \land \text{ConstFreezeable}(U)) \\
&\lor\ (T \text{ is a pure record/sum/tuple/newtype ADT whose fields } F_i \text{ all satisfy } \text{ConstFreezeable}(F_i))
\end{aligned}$$
*(Note: Inside a `const fn` body during `P3.75` evaluation, temporary local `var` bindings on the `SafeBumpSlab` are fully permitted—just like Zone A MVS-2A—provided the returned value satisfies `ConstFreezeable(T)` and all mutations remain strictly local to the `SafeBumpSlab` frame.)*

---

### 2.2 Cross-Module Dependency DAG & Cycle Detection (`E-CONST-CYCLE`)

To guarantee 100% deterministic evaluation order across modules, packages, operating systems, and parallel build threads—with zero false positives—`P3.75` constructs a **binding-granular** static dependency graph $G_{\text{const}} = (V_{\text{const}}, E_{\text{const}})$ across the entire compilation unit.

#### 2.2.1 Binding-Granular Graph Construction (Zero False-Positive Module Cycles)

In Gift, two sibling modules within the same package (e.g., `billing/rates.gift` and `billing/fees.gift`) may legitimately import each other via `use`. Therefore, cycle detection **MUST NOT** operate at file/module granularity.

- **Vertices $V_{\text{const}}$:** Every `const let` binding in the compilation unit, uniquely identified by its canonical `GlobalDefId = (PkgId, ModulePath, LowerIdent)` (Doc 48).
  - *Destructured `const let (a, b) = expr`:* Shares a single synthetic initializer node `ConstInitId` so both `a` and `b` depend on the exact same `expr` evaluation without evaluating `expr` twice.
- **Directed Edges $E_{\text{const}}$:** There is a directed edge $u \to v$ ($u$ depends on $v$) if and only if:
  1. **Direct Value Reference:** `ConstExpr(u)` references `v` (directly or via `export use` re-export, resolved to canonical `GlobalDefId`), OR
  2. **Type-Level `const` Parameter Reference:** The type annotation or an intermediate expression inside `ConstExpr(u)` uses `v` as a `const` generic argument (e.g., `Str<v>` or `BoundedVec<U64, v>`), OR
  3. **Transitive `const fn` Call Reference:** `ConstExpr(u)` invokes a `const fn f` whose static call graph (within `P3.75` reachable `const fn`s) reads `const let v`.
- **Cross-Package Acyclicity:** Because Gift package dependencies in `gift.toml` form a strict DAG (Doc 16), cross-package `const let` edges are automatically acyclic; upstream `export const let` values are loaded directly from pre-verified `GFI1 v2` stubs (already evaluated and hashed when the upstream package compiled).

#### 2.2.2 Deterministic SCC Cycle Detection & Canonical Evaluation Order

1. **Tarjan SCC Pass (`O(|V| + |E|)`):** Run Tarjan's Strongly Connected Components algorithm over $G_{\text{const}}$ with outgoing adjacency lists sorted lexicographically by canonical `GlobalDefId`.
2. **Cycle Rejection (`E-CONST-CYCLE`):**
   - If any SCC $C$ has $|C| > 1$, OR any vertex $u$ has a self-loop $(u, u) \in E_{\text{const}}$:
   - Abort `P3.75` immediately and emit **`E-CONST-CYCLE`**.
   - **Deterministic Cycle Reporting:** Rotate the minimal simple cycle inside $C$ so it starts at the lexicographically smallest `GlobalDefId` $u_{\min} \in C$ and follows the canonical shortest path back to $u_{\min}$:
     `billing.fees.base_cap -> billing.rates.derived_cap -> billing.fees.base_cap`
     This guarantees identical diagnostic output on every machine, CI runner, and AI agent retry.
3. **Deterministic Topological Schedule:** When $G_{\text{const}}$ is a valid DAG (all SCCs are trivial with no self-loops), compute the unique **lexicographically smallest topological ordering** (Kahn's algorithm with a min-heap keyed by canonical `GlobalDefId`).
   - Because every `const let` evaluation is pure (`with []`) and reads only already-evaluated dependencies, independent branches of the DAG MAY execute in parallel across worker threads in `gift build`, while always producing the **exact same bit-for-bit results and deterministic diagnostic ordering** as the canonical sequential schedule.

#### 2.2.3 Salsa 2022 Incremental Caching (`BLAKE3("GIFT:CONST:V1\0")`)

Each `const let` node $u \in V_{\text{const}}$ is memoized in the Salsa 2022 incremental compiler database and disk build cache using a domain-separated cryptographic key:

$$\text{CacheKey}(u) = \text{BLAKE3}\Big(\texttt{"GIFT:CONST:V1\textbackslash 0"} \parallel \text{GlobalDefId}(u) \parallel H(\text{CirBody}(u)) \parallel \big\|_{f \in \text{Callee}(u)} H(\text{CirBody}(f)) \parallel \big\|_{v \in \text{Dep}(u)} H(\text{ConstVal}(v)) \parallel \text{LimitsTag}\Big)$$

where $\text{LimitsTag} = (\text{max\_const\_fuel}, \text{max\_const\_arena\_bytes}, \text{max\_const\_rodata\_bytes}, \text{max\_const\_call\_depth})$.
- Editing an unrelated runtime `fn` in the same file leaves $\text{CacheKey}(u)$ unchanged -> **`O(1)` cache hit, 0 fuel spent**.
- Changing `[limits.comptime].max_const_fuel` in `gift.toml` cleanly invalidates only affected `const let` evaluations without forcing full re-parsing.

---

### 2.3 Air-Gapped Execution in `gift-vm` Role 4 & Deterministic Fuel Metering

#### 2.3.1 `gift-vm` Role 4 Hardening Contract

All `const let` initializers (together with `const fn`, `const if`, `const for`, and read-only `std.reflect`) execute at **`P3.75`** inside **`gift-vm` Role 4** — the exact same `#![forbid(unsafe_code)]`, 16-byte register-based `GFVM1` bytecode engine used for dev runs (Role 1), hot-reloadable plugins (Role 2), and the Path C DDC oracle (Role 3):

1. **Zero Host Imports (Air-Gapped `with []`):** The Role 4 `VmEngine` instantiates with an **empty host import table**. The load-time bytecode verifier rejects any `YieldHostCall` opcode in Role 4 bytecode as an internal compiler invariant violation. It is physically impossible for `const let` evaluation to touch the filesystem, network, OS clock, environment variables, or process memory (Law L22).
2. **Zero-Drift Kernel Sharing:** Role 4 dispatches arithmetic (`CheckedAdd`/`CheckedSub`/`CheckedMul`/`DivEuclid`), `Decimal<S>` (`I256` single-rounding), `Str<N>` UTF-8 NFC normalization, `BoundedMap`/`BoundedSet` SoA kernels, and `StaticDfa` compilation to the exact same `gift-core-axioms::kernels` crate linked into AOT `Rust-0` binaries. Therefore, `const let x = f(a)` evaluated at `P3.75` produces the **exact bit-for-bit identical value** as `f(a)` executed at runtime in Zone A.
3. **Deterministic Memory Isolation (`SafeBumpSlab`):** Each `const let` evaluation runs on a fresh O(1)-reset `SafeBumpSlab` bounded by `[limits.comptime].max_const_arena_bytes`. Out-of-memory traps cleanly into `E-CONST-FUEL-EXCEEDED` (subtype `arena_exhausted`) without aborting the compiler process.
4. **Zero-RTTI `std.reflect` Erasure:** Read-only `std.reflect` intrinsics (`type_info<T>()`, `fields_of<T>()`, `variants_of<T>()`) are available exclusively inside Role 4. Before `P3.75` commits the evaluated `ConstVal(u)` to `CirConst`, the type-erasure guard verifies that no `TypeInfo` / `FieldInfo` / `VariantInfo` handle survives in the output (`E-REFLECT-RUNTIME-ESCAPE`).

#### 2.3.2 Deterministic Fuel Metering & `[limits.comptime]` Schema

Per Constitution Law L09 (**Zero Arbitrary / Magic-Number Limits**), `P3.75` strictly separates **Class 1 Hard Physical/Math Laws** from **Class 2 Configurable Policies** in `gift.toml`:

**Class 1 Hard Laws (Immutable):**
- `GFVM1` 32-bit flat register & constant-pool index space (`u32`).
- Strict acyclicity of $G_{\text{const}}$ (`E-CONST-CYCLE`).
- Weighted block-entry `ChargeFuel` ($C_{\text{block}}(B) = \sum_{i \in B} w(i)$) + pre-execution proportional intrinsic fuel (`BoundedMap` $O(\log n + n)$, `Str` $O(\text{bytes})$, `StaticDfa` NFA->DFA state-cost metering) identical across all platforms and CPU architectures.
- Zero I/O (`with []`), zero `Secret<T>` in `.rodata`, bit-exact `gift-core-axioms` semantics.

**Class 2 Configurable Policies (`gift.toml` `[limits.comptime]`):**
```toml
[limits.comptime]
max_const_fuel = 1_000_000          # Weighted GFVM1 fuel units per root `const let` evaluation
max_const_arena_bytes = 4_194_304   # 4 MiB SafeBumpSlab ceiling per evaluation
max_const_rodata_bytes = 1_048_576  # 1 MiB max serialized .rodata footprint per `const let`
max_const_call_depth = 64           # Max `const fn` call stack depth in Role 4
max_const_dag_depth = 256           # Max dependency chain length in G_const
```

**Profile Defaults Matrix (`[limits].profile`):**

| Profile | `max_const_fuel` | `max_const_arena_bytes` | `max_const_rodata_bytes` | `max_const_call_depth` |
| :--- | :---: | :---: | :---: | :---: |
| `"dev"` | `2_000_000` | `8 MiB` | `2 MiB` | `64` |
| `"server"` *(default)* | `1_000_000` | `4 MiB` | `1 MiB` | `64` |
| `"embedded"` | `500_000` | `1 MiB` | `64 KiB` | `32` |
| `"hft"` | `1_000_000` | `4 MiB` | `256 KiB` | `64` |
| `"strict-dos"` | `250_000` | `1 MiB` | `128 KiB` | `32` |

> **SSOT Reconciliation Note (Law L25):** `[limits.comptime]` is the **single canonical v1.0 table** for all `P3.75` compile-time evaluation budgets, replacing the earlier M35/M39 draft name `[limits.const_eval]` (`max_fuel_steps` -> `max_const_fuel`, `max_slab_bytes` -> `max_const_arena_bytes`). `APPENDIX_B_GIFT_TOML_LIMITS.toml` is updated accordingly so zero duplicate tables exist; `gift doctor` emits a `MachineApplicable` migration warning if an older draft manifest uses `[limits.const_eval]`.

#### 2.3.3 Clean Error Termination During `P3.75` (`E-CONST-EVAL-FAILED`)

Because Gift has no exceptions and no panicking arithmetic (`+?`, `-?`, `*?`, `/` return typed errors or require SMT proof):
- If a `const fn` invoked by `const let` evaluates to `fail e` (e.g., `Overflow`, `DivByZero`, `IndexOutOfBounds`, `CapacityExceeded`, or a user domain error `fail .InvalidRate`), `gift-vm` Role 4 terminates cleanly and emits **`E-CONST-EVAL-FAILED`** rendering the exact `GFCBOR1` error value and `const fn` call stack.
- If a `const let` expression uses `checked` ops (`+?`) and handles the error via `catch`, the `catch` branch executes normally inside Role 4.
- If a `const let` evaluates a `const fn` whose `spec` precondition (`when`) is violated, `P3.75` rejects it with **`E-CONST-EVAL-FAILED`** (never silently bypassing preconditions).

---

### 2.4 Zero-Cost `.rodata` Embedding in `Rust-0` (`P6` Codegen) & +0 Wall 2 TCB

Once `P3.75` completes, every `const let` binding $u$ has a concrete, immutable, canonically serialized `CirConst` value. Downstream passes (`P4` Zone/Memory check, `P5` SMT & `GFC1 v2` certificate generation, `P6` `Rust-0` codegen) **never re-evaluate `ConstExpr(u)`**.

#### 2.4.1 Exact `Rust-0` Lowering Rules (`P6`)

`P6` selects between `const` and immutable `static` in generated `Rust-0` based on `size_of::<T>()` relative to `[limits.core_m0].large_local_bytes` (default `128` bytes), ensuring **zero** runtime initialization code and **zero** `.rodata` duplication bloat:

| Gift `const let` Category | Size / Structure | Generated `Rust-0` Emission | Binary Section | Runtime Startup Cost |
| :--- | :--- | :--- | :--- | :---: |
| **Scalars & Small Copy** (`Bool`, `I64`, `U64`, `Decimal<S>`, `Duration`, small tuples/enums) | `size <= large_local_bytes` (default `128B`) | `pub const NAME: T = <const_literal>;` | Inlined immediate / `.rodata` | **0 ns** (0 `.init_array`) |
| **Large Aggregates & Tables** (`Str<N>`, `[T; N]`, `BoundedVec<T, N>`, `BoundedMap<K, V, N>`, `StaticDfa`, large records) | `size > large_local_bytes` | `pub static NAME: T = <const_struct_literal>;` (read-only immutable `static`, accessed as `&'static T`) | `.rodata` / `__TEXT,__const` | **0 ns** (0 `.init_array`) |
| **Type-Level `const` Params** (`const let max_legs: UInt = 16`) | `UInt` used in `BoundedVec<Leg, max_legs>` | `pub const MAX_LEGS: usize = 16usize;` (substituted directly into Rust const generics) | Compile-time only | **0 ns** |

**Concrete Lowering Example:**
```gift
// Gift v1.0 source
export const let supported_ccy: BoundedVec<Str<3>, 4> =
    BoundedVec.from_const(["USD", "EUR", "SGD", "JPY"])
```
Lowers cleanly after `P3.75` to **zero-`unsafe`, zero-`OnceLock`, zero-`.init_array` `Rust-0`**:
```rust
// Generated Rust-0 (conceptual target representation — pure design spec)
pub static SUPPORTED_CCY: ::gift_core_m0::BoundedVec<::gift_core_m0::Str<3>, 4> =
    ::gift_core_m0::BoundedVec::from_raw_parts_const(
        [
            ::gift_core_m0::Str::from_bytes_const(*b"USD", 3),
            ::gift_core_m0::Str::from_bytes_const(*b"EUR", 3),
            ::gift_core_m0::Str::from_bytes_const(*b"SGD", 3),
            ::gift_core_m0::Str::from_bytes_const(*b"JPY", 3),
        ],
        4usize,
    );
```
- **MVS-2A Mutability Safety:** Passing a `const let` aggregate into a `var` parameter performs an explicit local copy (or `CowArc` clone in Zone B), never mutating `.rodata`. Passing by read-only value borrows `&'static T` at zero copy cost.
- **Link-Time Deduplication:** All immutable `static` `.rodata` blobs emitted by `P6` are marked eligible for linker ICF/merge-constants, keeping binary size minimal.
- **Zero-`.init_array` Verification Gate:** `gift doctor --verify-zero-init` (and CI self-verification) inspects the final binary's section headers to assert zero Gift-emitted `.init_array` / `__mod_init_func` entries.

#### 2.4.2 `+0` LOC / `+0` Crates to Wall 2 `{syn, sha2}` TCB (Law L12)

Wall 2 (`gift-verifier`) does **not** embed `gift-vm`, does **not** run `P3.75`, and gains **+0 LOC** from `const let`:
1. Before `P5` emits `GFC1 v2` verification certificates, `P3.75` substitutes every `const let` reference inside Zone A `core_m0` bodies and `spec` clauses with its concrete evaluated `CirConst` literal (bound by its `BLAKE3("GIFT:CONST:V1\0")` digest).
2. Wall 2 checks the `GFC1 v2` proof directly over those concrete literals—matching the exact `Rust-0` `.rodata` literals emitted by `P6`.
3. Path C (`gift-vm` Role 3 DDC oracle) independently re-verifies `P3.75` outputs against the compiled binary's `.rodata` constants, closing *Trusting Trust* (Law L11 #4) for compile-time evaluation as well.

---

## Part 3: Cross-Feature Coherence (`spec`, `design`, `GFI1 v2`, `export use`, `SimRuntime`)

| Gift Subsystem | Interaction with Class A13 (`const let` & Zero Global Mutability) | Guarantee |
| :--- | :--- | :--- |
| **`spec` Clauses** (`when`, `must`, `conserves`) | `const let` bindings of scalar/bounded types appear directly as exact ground constants in `QF_LIA`/`QF_BV` SMT queries. | Zero uninterpreted-function overhead; 100% `Proven` precision. |
| **Type-Level `const` Params** (`Str<N>`, `BoundedVec<T, N>`, `Decimal<S>`) | Any `const let n: UInt = ...` (or `U8` for `Decimal<S>`) evaluated at `P3.75` is valid in type-level length/scale positions; `P3.75` runs before `P4` layout/stack sizing. | Eliminates magic numbers in `design` schemas while keeping exact static stack bounds. |
| **`export use` Re-Exports** (Doc 68) | `export use internal.limits.{max_batch}` re-exports the exact canonical `GlobalDefId` and its `.rodata` symbol without duplicating storage or re-evaluating `const let`. | Diamond re-exports of the same `const let` are identical by `GlobalDefId`. |
| **`GFI1 v2` Compact Stubs** (Doc 48) | `export const let name: T = ...` records `(GlobalDefId, TypeRef, value_hash)` plus the inline `GFCBOR1` literal for scalar/`UInt`/`U8` constants so downstream crates type-check `Str<upstream.max_len>` without invoking `gift-vm`. | O(1) incremental cross-crate compilation; zero downstream re-evaluation. |
| **`SimRuntime` DST** (Doc 51) | Because `.rodata` `const let` values are 100% immutable and zero global `var`/`OnceLock` exists, multi-node simulated clusters share `.rodata` safely with **zero** cross-node or cross-crash contamination. | 100% deterministic seed replay across parallel DST threads. |
| **Zone A `core_m0` & `WCF_upper`** | Reading a `const let` scalar is O(1) (`LoadConst`, 1 fuel); reading a `const let` aggregate is O(1) immutable reference (zero heap allocation, zero lock). | Preserves static `WCF_upper` totality and 16 KiB stack bound. |

---

## Part 4: Frozen `gift.diag.v1` Diagnostic Catalog for Class A13

All diagnostics conform strictly to `gift.diag.v1` NDJSON schema (Doc 44) with orthogonal codes, exact emitting passes, and actionable remediation:

| Code | Severity | Pass | Fixability | Trigger Condition |
| :--- | :---: | :---: | :---: | :--- |
| `E-SYN-NO-GLOBAL-VAR` | `Error` | `P0.5` | `Manual` | Top-level `var`, `static`, `static mut`, or `const var` declared at module scope. |
| `E-SYN-TOP-LEVEL-LET-REQUIRES-CONST` | `Error` | `P0.5` | `MachineApplicable` | Top-level `let name = expr` written without leading `const` modifier. |
| `E-SYN-NO-INIT-HOOK` | `Error` | `P0.5` | `Manual` | Top-level `init { ... }` startup hook attempted at module scope. |
| `E-CONST-EXPORT-MISSING-TYPE` | `Error` | `P1.5` | `MachineApplicable` | `export const let` (or `export(pkg)`/`export(workspace)`) omits explicit `: TypeRef`. |
| `E-CONST-CYCLE` | `Error` | `P3.75` | `Manual` | Strongly connected component ($|C|>1$ or self-loop) detected in binding-granular `const let` graph $G_{\text{const}}$. |
| `E-CONST-FUEL-EXCEEDED` | `Error` | `P3.75` | `Manual` | Role 4 evaluation exhausts `[limits.comptime].max_const_fuel`, `max_const_arena_bytes`, `max_const_call_depth`, or `max_const_dag_depth`. |
| `E-CONST-IMPURE-OR-SECRET` | `Error` | `P3.75` | `Manual` | `const let` invokes non-empty effects (`with E`), CPS concurrency, non-`ConstFreezeable` heap type, or embeds `Secret<T>`/`SealedPii`. |
| `E-CONST-EVAL-FAILED` | `Error` | `P3.75` | `Manual` | `const fn` / `ConstExpr` evaluates to `fail e` (e.g., `Overflow`, `DivByZero`, precondition violation) in Role 4. |
| `E-CONST-RODATA-LIMIT` | `Error` | `P3.75` | `Manual` | Evaluated `const let` `.rodata` blob exceeds `[limits.comptime].max_const_rodata_bytes`. |

*(Note: Existing `E-REFLECT-CONST-FUEL-EXCEEDED` in Doc 17/44 maps as a specialized sub-reason under `E-CONST-FUEL-EXCEEDED` when the fuel exhaustion occurs inside a `std.reflect` traversal, preserving 100% backward compatibility with the unified diagnostic catalog.)*

### Representative `gift.diag.v1` NDJSON Payloads

#### 1. `E-SYN-NO-GLOBAL-VAR` (`P0.5`)
```json
{
  "schema": "gift.diag.v1",
  "code": "E-SYN-NO-GLOBAL-VAR",
  "severity": "error",
  "pass": "P0.5",
  "message": "Global mutable `var` declarations are permanently banned in Gift v1.0.",
  "primary_span": { "file": "src/billing/cache.gift", "line": 4, "col": 1, "len": 32 },
  "notes": [
    "Global mutable state breaks Zone A purity, Rank-2 `Tenant` isolation, and `SimRuntime` DST determinism.",
    "Pass shared runtime state through an algebraic effect (`with Cache + Config`) or a persistent `design` aggregate."
  ],
  "help": "Replace `var rate_cache = ...` with an effect (`effect RateCache { ... }`) installed in `fn main()`, or use `const let` for pure compile-time constants.",
  "fixability": "Manual"
}
```

#### 2. `E-CONST-CYCLE` (`P3.75`)
```json
{
  "schema": "gift.diag.v1",
  "code": "E-CONST-CYCLE",
  "severity": "error",
  "pass": "P3.75",
  "message": "Cyclic `const let` dependency detected during `P3.75` DAG validation.",
  "primary_span": { "file": "src/billing/fees.gift", "line": 7, "col": 11, "len": 8 },
  "secondary_spans": [
    { "file": "src/billing/rates.gift", "line": 12, "col": 11, "len": 11, "label": "depends back on `billing.fees.base_cap`" }
  ],
  "notes": [
    "Canonical cycle: `billing.fees.base_cap -> billing.rates.derived_cap -> billing.fees.base_cap`."
  ],
  "help": "Break the cycle by extracting the shared base value into an independent `const let` or computing one value via a `const fn` parameter.",
  "fixability": "Manual"
}
```

#### 3. `E-CONST-FUEL-EXCEEDED` (`P3.75`)
```json
{
  "schema": "gift.diag.v1",
  "code": "E-CONST-FUEL-EXCEEDED",
  "severity": "error",
  "pass": "P3.75",
  "message": "Evaluating `const let prime_table` in `gift-vm` Role 4 exhausted `[limits.comptime].max_const_fuel` (1,000,000 fuel).",
  "primary_span": { "file": "src/math/primes.gift", "line": 14, "col": 11, "len": 11 },
  "notes": [
    "Fuel consumed: 1,000,000 / 1,000,000 (limit source: `gift.toml` profile \"server\").",
    "Top frame: `math.primes.sieve_const(limit = 50000)`."
  ],
  "help": "Reduce compile-time iteration work, or raise `[limits.comptime].max_const_fuel` in `gift.toml` if this table is intentional.",
  "fixability": "Manual"
}
```

---

## Part 5: Architectural Decision Record (ADR-A13 / Permanent Institutional Memory)

### ADR-A13: Zero Global Mutable State & Deterministic Acyclic `P3.75` `const let` in `gift-vm` Role 4

- **Status:** **Locked for Gift v1.0 (`edition = "2026"`, Irreversible Class A13)**
- **Decision:** Permanently ban top-level `var`, `static mut`, `OnceLock`/`LazyLock` singletons, and `init()` runtime hooks (`E-SYN-NO-GLOBAL-VAR`); restrict module-level value bindings exclusively to pure (`with []`), `!CPS`, `ConstFreezeable` `const let` bindings evaluated deterministically at `P3.75` in air-gapped `gift-vm` Role 4 over a binding-granular acyclic DAG (`E-CONST-CYCLE`), metered by `[limits.comptime].max_const_fuel`, and lowered directly into read-only `.rodata` in `Rust-0` with zero `.init_array` startup code.
- **Rejected Alternatives & Exact Counterexamples:**
  1. **Option A — Allow `OnceLock<T>` / `LazyLock<T>` for "Initialize-Once" Singletons (Rust-style):** *Rejected.* Even write-once globals smuggle ambient authority past `with ...` effect signatures, leak across simulated nodes and crashes in `SimRuntime` DST (Theorem A13-3), require OS synchronization/allocation (breaking Zone A), and allow cross-tenant data caching outside `Tenant<'t>` (Theorem A13-2).
  2. **Option B — Allow Go-Style `init()` Startup Hooks or Runtime Module Top-Level `let`:** *Rejected.* Creates hidden import-order dependency graphs, emits `.init_array` code before `fn main()` / `SimRuntime` handler installation, and opens a supply-chain RCE vector on mere `use` import (violating Law L22).
  3. **Option C — File-Granularity `const let` Acyclicity:** *Rejected.* Produces false-positive cycle errors when two cohesive modules (`a.gift`, `b.gift`) within the same package cross-reference disjoint constants (`a.x -> b.y` while `b.z -> a.w`). Binding-granular `GlobalDefId` Tarjan SCC eliminates all false positives at `O(|V|+|E|)` cost.
  4. **Option D — Unmetered Comptime or External Build-Script Codegen (`build.rs` / Zig-style I/O):** *Rejected.* Unmetered comptime enables compile-time DoS (Halting Problem, Law L11 #1); comptime I/O breaks air-gapped reproducible builds and zero-RCE supply-chain guarantees (Law L22).
  5. **Option E — Evaluate `const let` inside Wall 2 `gift-verifier`:** *Rejected.* Would pull `gift-vm` into the minimal `{syn, sha2}` Wall 2 TCB, violating Law L12. Folding `const let` into concrete `CirConst` literals at `P3.75` keeps Wall 2 TCB expansion at strictly **+0 LOC**.

---

## Part 6: 25-Point Supreme Audit Constitution Compliance Matrix

| Law | Constitutional Requirement | Class A13 Lock Verification | Status |
| :-: | :--- | :--- | :---: |
| **L01** | Zero-Fear-of-Backend-Complexity | Binding-granular SCC + Role 4 `gift-vm` + `.rodata` lowering absorb all complexity; user writes clean `const let`. | PASS |
| **L02** | Pure Design First | Zero `.rs` implementation files written; pure specification lock only. | PASS |
| **L03** | Full Knowledge & Rationale Preservation | All 3 formal theorems and 5 rejected alternatives permanently recorded in ADR-A13. | PASS |
| **L04** | Zero-`@` Surface Law | `+0` `@` attributes; `const` is clean contextual syntax. | PASS |
| **L05** | 7 Irreducible Top-Level Constructs | Frozen at 7 constructs (`ConstLetDecl` already in `APPENDIX_A` `TopItem`). | PASS |
| **L06** | Exact 30 Global Reserved Words | `+0` global keywords (`const` remains `LL(2)`-disjoint contextual). | PASS |
| **L07** | Lexer-Enforced Naming Constitution | `const let` strictly requires `LowerIdent` (`snake_case`); `UpperIdent` remains 100% types/effects/constructors. | PASS |
| **L08** | Zero-Turbofish `<T>` & Clean Operators | `const let` supports `f<T>(x)`, `Str<N>`, `Decimal<S>`, and `+?`/`catch` cleanly. | PASS |
| **L09** | Zero Arbitrary / Magic-Number Limits | All budgets live in `gift.toml [limits.comptime]` (Class 2) separated from Class 1 hard laws. | PASS |
| **L10** | Wheel-First Anti-NIH | Reuses `gift-vm` (existing 5-moat VM), `gift-core-axioms`, Salsa 2022, and `BLAKE3`. | PASS |
| **L11** | Honest 5 Fundamental Impossibilities | Halting handled via deterministic `[limits.comptime].max_const_fuel`; *Trusting Trust* mitigated via Path C DDC oracle. | PASS |
| **L12** | Dual-Wall Verification & `{syn, sha2}` Hygiene | `P3.75` folds `const let` to concrete literals before `P5`; **+0 LOC / +0 crates** to Wall 2 TCB. | PASS |
| **L13** | Strict Evidence Lattice (`Proven > Dst > Trust`) | Zero hidden global state ensures `Proven` SMT certificates remain sound over explicit `State`. | PASS |
| **L14** | 3-Zone / 6-Layer Isolation | Zone A stays zero-`alloc`, zero-lock, total; Zone C C/Rust static state quarantined behind `extern effect`. | PASS |
| **L15** | MVS-2A Zero-Lifetime Ergonomics | Local `var` allowed inside `const fn` on `SafeBumpSlab`; `.rodata` exports are deeply immutable. | PASS |
| **L16** | First-Class Typestate & CPS Soundness | `const let` is strictly `!CPS`; no `Design<S>` or `StaleView` handles allowed in `.rodata`. | PASS |
| **L17** | Unified `|>` Zero-String Querying | `const let` values bind cleanly as typed parameters in `|>` `RelPlan` queries. | PASS |
| **L18** | Zero-Ceremony Multi-Tenant Capability Flow | Eliminates process-global cross-tenant storage channels; all shared state flows through `Tenant`-scoped effects. | PASS |
| **L19** | Unified 4-Way Recovery & Idempotency Algebra | `const let` errors terminate cleanly (`E-CONST-EVAL-FAILED`); runtime recovery state lives in `Db`/effects, never globals. | PASS |
| **L20** | Financial & Dimensional Exactness | Role 4 shares `gift-core-axioms::kernels` (`Decimal<S>` `I256` single-rounding), guaranteeing bit-exact comptime finance math. | PASS |
| **L21** | Zero-Downtime Rolling Evolution | `export const let` requires explicit `: TypeRef` for stable `GFI1 v2` wire/API contracts. | PASS |
| **L22** | Zero-RCE Supply Chain & Air-Gapped Comptime | Zero `init()`, zero `.init_array`, zero host I/O in `gift-vm` Role 4 (`with []`). | PASS |
| **L23** | Human-AI Co-Authoring & Diagnostics | 9 orthogonal `gift.diag.v1` codes with canonical cycle traces and `MachineApplicable` fixes. | PASS |
| **L24** | Single Shared Cargo Cache | N/A (Pure Design milestone; zero Rust build artifacts created). | PASS |
| **L25** | 100% Zero-Drift SSOT Archive | Reconciles `APPENDIX_A_FROZEN_EBNF.ebnf`, `APPENDIX_B_GIFT_TOML_LIMITS.toml` (`[limits.comptime]`), and Doc 44 diagnostics. | PASS |
