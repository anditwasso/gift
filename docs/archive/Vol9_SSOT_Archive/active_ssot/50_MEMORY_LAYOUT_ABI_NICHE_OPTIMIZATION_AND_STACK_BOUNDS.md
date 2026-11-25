# 50. Gift v1.0 — Pareto-Optimal Memory Layout, ABI, Niche Optimization & Static Zone A Stack-Bound Calculus

> **Document Status:** Pure Language & Systems Design Specification (Milestone 37 — Zero Rust Implementation)  
> **Target Deliverable:** `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md`  
> **Primary SSOT Cross-References:**
> - `00_SUPREME_AUDIT_CONSTITUTION.md` (Permanent 25-Point Constitutional Rubric)
> - `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (`GFC1 v2`, Uniform 5-Arg `core_m0` ABI Family, Wall 2 `{syn, sha2}` Governance)
> - `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Canonical Built-in Type Inventory)
> - `23_GOD_TIER_CROSS_BOUNDARY_POLYGLOT_INTEROP.md` (`extern "..." effect`, `host_rust`, `wasm32-wasip2`, Cortex-M/RV32 `#![no_std]`)
> - `30_PARETO_BIDIRECTIONAL_INFERENCE_AND_ERROR_EFFECT_ELISION.md` (Anonymous ACI Error Unions `! E1 | E2`, `#[repr(u8)] __GiftErrU_*`)
> - `31_PARETO_DEPENDENT_DIMENSION_AND_UNITS_CALCULUS.md` (`Decimal<S>`, `Money<C>`, `Qty<D, S>`, Affine Torsors, Zero-Cost Erasure)
> - `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md` (MVS-2A Place Exclusivity, `CowArc`, Linear Leases)
> - `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (Unified `gift.diag.v1` Diagnostic Codes)
> - `APPENDIX_B_GIFT_TOML_LIMITS.toml` (Class 1 vs. Class 2 Limit Governance)
> - `ADR_PART3_MEMORY_3ZONE_AND_VM.md` (`ADR-021`..`ADR-027`, especially `ADR-024`) & `ADR_PART5_ANTI_NIH_LIMITS_AND_FIVE_LAWS.md` (`ADR-040`, `ADR-041`)
>
> **Hard Constitutional Invariants Verified:**
> - **+0 Global Reserved Keywords** (permanently frozen at **30**: 28 syntax + `true`/`false`; Law 6)
> - **+0 `@` Attributes** (`TokenKind::At` permanently banned via `E-LEX-NO-AT`; Law 4)
> - **+0 Top-Level Constructs** (permanently frozen at **7**: `use, type, effect, fn, handle, spec, design`; Law 5)
> - **+0 Arbitrary Magic-Number Limits** (Class 1 physical/mathematical laws immutable; Class 2 defaults in `gift.toml [limits.*]`; Law 9)
> - **+0 `unsafe` in `core_m0`, `dist_m2`, and Wall 2** (`#![forbid(unsafe_code)]`; Laws 12, 14, 15)
> - **Closed `{syn, sha2}` Wall 2 Dependency Quarantine** (stack-bound re-verifier is a pure, deterministic $O(|V| + |E|)$ AST pass with zero solver and zero I/O; Law 12)

---

## Executive Summary & Architectural Scorecard

High-assurance stateful backends, edge WebAssembly components, and bare-metal embedded controllers share three physical failure modes that type systems routinely ignore: **unpredictable memory bloat** (boxing, padding, and tag overhead), **undefined behavior (UB) across ABI/FFI seams** (uninitialized padding, dangling borrows, panics unwinding across C frames, or layout drift), and **silent stack overflow** (unbounded recursion, giant stack temporaries, or debug-mode frame inflation on 128 KiB musl threads and 4–16 KiB embedded stacks).

Gift v1.0 resolves all three at the **strict Pareto frontier** without adding a single keyword, `@` attribute, or `unsafe` block to user code or `core_m0`:

| Pillar | Mechanism Locked in Gift v1.0 | Physical / Runtime Cost | Safety & Verification Guarantee |
| :--- | :--- | :--- | :--- |
| **1. Data Representation & Niche Optimization** | Recursive niche lattice $\mathcal{N}(\tau)$ (`Bool`, `Char`, `NonZero*`, `&T`, enums, `len_plus_one: NonZeroU16/U32`), zero-cost phantom/dimension erasure (`Decimal<S>` / `Money<C>` / `Qty<D, S>` $\to$ unboxed `i128`), fixed 24B `CoreErr`, canonical `#[repr(u8)]` ACI `! E1 \| E2`, and zero-`unsafe` SoA `BoundedMap<K, V, N>` | **+0B** for `Decimal`/`Money`/`Qty`; **+0B** for `Option<Bounded*>` / `Option<Bool>` / `Option<&T>`; **~2.5x–4x** fewer L1 cache lines on `BoundedMap` binary search; **0B** heap alloc in Zone A | Zero `unsafe` (`[const { None }; N]`), auto-widening `NonZeroU16` $\to$ `NonZeroU32` (zero magic caps), zero uninit padding in `CoreErr` / `StepCtx` |
| **2. Uniform 5-Arg `core_m0` & Zone C FFI ABIs** | Uniform 5-argument `core_m0` family (`step`, `step_slice`, `step_in_place`) with host-heap double-buffering + ZST `OneShotLease<StepCap>`; closed $\mathcal{T}_{\text{Boundary}}$ & $\mathcal{T}_{\text{C-ABI}}$ grammars; `SyncPinLease` / `AsyncDmaLease<T>`; `gift_host_firewall`; WIT Canonical ABI for `wasm32-wasip2` | **5 integer/pointer registers** (fits System V AMD64 `rdi..r8` and AAPCS64 `x0..x4` with zero stack spills); **0B copied** on `Reject`; $O(1)$ `mem::swap` on `Commit` | Zero UB across `extern "c"`, `host_rust`, and `wasm32-wasip2`; deterministic panic containment; mandatory `Untrusted<T>` ingress taint |
| **3. Static Stack-Bound Calculus (`P4` + Wall 2)** | Acyclic `M0-ANF` call-graph DAG (zero recursion, zero indirect calls) + conservative debug-safe (`-O0`) frame upper bound + $O(|V| + |E|)$ topological DP in `P4` (`gift-memir`) and independent re-check in Wall 2 (`gift-verifier`) | Compile-time $O(|V| + |E|)$ check; **0 runtime stack-probe overhead**; CI cross-checked with `rustc -Z emit-stack-sizes` + `cargo-call-stack`; `flip-link` on MCUs | Mathematical proof that $\text{PeakStack} \le \min(\text{max\_step\_stack\_bytes}, \lfloor \text{thread\_stack} / 4 \rfloor)$ across all execution paths |

---

## 1. Exact Data Representation, Alignment & Zero-Cost Erasure

### 1.1 Target ABI Data Model Matrix

Every layout calculation in `P4` (`gift-memir`), `P7` (`gift-codegen-rust`), and Wall 2 (`gift-verifier`) is parameterized by an explicit target architecture descriptor $\mathcal{M} = (P, A_{\max}, A_{128}, S_{\text{align}}, S_{\text{thread}})$ selected by the target triple:

| Target Family | Triple(s) | Pointer Width $P$ | `UInt`/`Int` (`usize`/`isize`) | `align(I128/U128)` $A_{128}$ | Max Scalar Align $A_{\max}$ | Stack Align $S_{\text{align}}$ | Default `thread_stack_bytes` $S_{\text{thread}}$ | Class 1 Stack Ceiling $\lfloor S_{\text{thread}} / 4 \rfloor$ |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **Server Linux (musl)** | `x86_64-unknown-linux-musl` | `8 B` | `8 B` (align `8`) | `16 B` | `16 B` | `16 B` | `131_072 B` (128 KiB musl) | `32_768 B` (default Class 2 cap: `16_384 B`) |
| **Server ARM64 (musl)** | `aarch64-unknown-linux-musl` | `8 B` | `8 B` (align `8`) | `16 B` | `16 B` | `16 B` | `131_072 B` (128 KiB musl) | `32_768 B` (default Class 2 cap: `16_384 B`) |
| **Edge WebAssembly** | `wasm32-wasip2` | `4 B` | `4 B` (align `4`) | `16 B` | `16 B` | `16 B` | `1_048_576 B` (1 MiB shadow) | `262_144 B` (default Class 2 cap: `16_384 B`) |
| **Embedded Cortex-M** | `thumbv7em-none-eabihf`, `thumbv8m.main-none-eabihf` | `4 B` | `4 B` (align `4`) | `8 B` | `8 B` | `8 B` | Target-defined (e.g. `16_384 B`) | e.g. `4_096 B` (Class 2 cap $\le 4_096$ B) |
| **Embedded RISC-V 32** | `riscv32imac-unknown-none-elf` | `4 B` | `4 B` (align `4`) | `8 B` | `8 B` | `16 B` | Target-defined (e.g. `16_384 B`) | e.g. `4_096 B` (Class 2 cap $\le 4_096$ B) |

**Primitive Scalar Table (Canonical Gift v1.0 Built-ins):**

| Gift v1.0 Type | Rust-0 Lowering | Size (64-bit / 32-bit) | Align (64-bit / 32-bit) | Valid Bit Patterns | Niche States Available |
| :--- | :--- | :---: | :---: | :--- | :---: |
| `Unit` (`()`) | `()` | `0 B` / `0 B` | `1 B` / `1 B` | 1 (ZST) | `0` |
| `Never` (`!`) | `core::convert::Infallible` | `0 B` / `0 B` | `1 B` / `1 B` | 0 (uninhabited) | $\infty$ (elides enclosing variant) |
| `Bool` | `bool` | `1 B` / `1 B` | `1 B` / `1 B` | `{0x00, 0x01}` | **254** (`0x02..=0xFF`) |
| `Char` | `char` | `4 B` / `4 B` | `4 B` / `4 B` | `0..=0xD7FF` $\cup$ `0xE000..=0x10FFFF` | **$4{,}293{,}855{,}232$** (surrogates + `>0x10FFFF`) |
| `I8`, `U8` | `i8`, `u8` | `1 B` / `1 B` | `1 B` / `1 B` | All $2^8$ | `0` |
| `I16`, `U16` | `i16`, `u16` | `2 B` / `2 B` | `2 B` / `2 B` | All $2^{16}$ | `0` |
| `I32`, `U32`, `F32` | `i32`, `u32`, `f32` | `4 B` / `4 B` | `4 B` / `4 B` | All $2^{32}$ | `0` |
| `I64`, `U64`, `F64` | `i64`, `u64`, `f64` | `8 B` / `8 B` | `8 B` / `8 B` | All $2^{64}$ | `0` |
| `I128`, `U128` | `i128`, `u128` | `16 B` / `16 B` | `16 B` / `8 B` (MCU) | All $2^{128}$ | `0` |
| `Int`, `UInt` | `i64`, `u64` (portable) | `8 B` / `8 B` | `8 B` / `8 B` | All $2^{64}$ | `0` |
| `Wrap<U>`, `Sat<U>` | `#[repr(transparent)]` | `sizeof(U)` | `align(U)` | Identical to `U` | Identical to `U` |
| `NonZeroU16`/`U32` (internal) | `core::num::NonZeroU*` | `2 B` / `4 B` | `2 B` / `4 B` | `1..=MAX` | **1** (`0`) |
| `&T` / `&mut T` (internal) | Non-null aligned ref | `P` (`8 B` / `4 B`) | `P` (`8 B` / `4 B`) | Non-null | **1** (`0x0`) |

> **Portability Note on `Int` / `UInt`:** Gift surface `Int` and `UInt` are fixed-width 64-bit (`i64` / `u64`) across all targets so `State` semantics, `GFCBOR1` wire encoding, and SMT `QF_LIA` bit-width bounds never drift between `x86_64` and `wasm32`/`thumbv7em`. Target pointer-width `usize` appears exclusively inside `gift-core-axioms` slice indexing and `CByteSlice` FFI headers.

---

### 1.2 Formal Layout Calculus & Zero-Sized Type (ZST) Elimination

Define the helper rounding function $\mathrm{round\_up}(x, a) = \lceil x / a \rceil \cdot a$ for alignment $a = 2^k$.

1. **Zero-Sized Types (ZSTs):** Every type $\tau$ with $\mathrm{Size}_{\mathcal{M}}(\tau) = 0$ and $\mathrm{Align}_{\mathcal{M}}(\tau) = 1$ occupies **0 bytes** in structs, arrays, stack frames, and machine registers. Gift's ZSTs include:
   - `Unit` (`()`), empty record types `type Marker = {}`,
   - Affine capability tokens: `OneShotLease<StepCap>`, `RevokedLease<StepCap>`, `TenantBrand<'t>`, `TaintWitness<G>`,
   - Erased phantom markers: `PhantomData<C>`, `Dimension` witnesses, and `when` proof terms (erased completely prior to `P7`).
   - *Array of ZSTs:* $\mathrm{Size}_{\mathcal{M}}([Z; N]) = 0$, $\mathrm{Align}_{\mathcal{M}}([Z; N]) = \mathrm{Align}_{\mathcal{M}}(Z)$.

2. **Record / Product Layout (`type R = { f_1: T_1, ..., f_k: T_k }`):**
   - **Internal Rust-0 Mode (Default — `#[repr(Rust)]`):** `gift-codegen-rust` emits standard Rust structs, allowing `rustc` to sort fields in descending alignment order ($\mathrm{Align}(f_{\pi(1)}) \ge \dots \ge \mathrm{Align}(f_{\pi(k)})$) to achieve **provably minimal internal padding** (at most $\sum_{i} (\mathrm{Align}(f_i) - 1)$ bounded by a single alignment stair-step).
   - **Deterministic FFI / Wire-Exact Mode (`#[repr(C)]`):** Used strictly for `CoreErr`, `StepCtx`, `extern "c"` boundary structs, and `FxQuote` ABI carriers. Offsets are fixed strictly in declaration order:
     $$\mathrm{off}_1 = 0, \qquad \mathrm{off}_i = \mathrm{round\_up}\!\left(\mathrm{off}_{i-1} + \mathrm{Size}_{\mathcal{M}}(T_{i-1}),\; \mathrm{Align}_{\mathcal{M}}(T_i)\right)$$
     $$\mathrm{Align}_{\mathcal{M}}(R) = \max\big(\{1\} \cup \{\mathrm{Align}_{\mathcal{M}}(T_i)\}\big), \qquad \mathrm{Size}_{\mathcal{M}}(R) = \mathrm{round\_up}\!\left(\mathrm{off}_k + \mathrm{Size}_{\mathcal{M}}(T_k),\; \mathrm{Align}_{\mathcal{M}}(R)\right)$$
   - **Wall 2 Conservative Bound ($\widehat{\mathrm{Size}}_{\mathcal{M}}$):** In Section 3, Wall 2 computes stack bounds using the `#[repr(C)]` formula (worst-case declaration order without assuming `rustc` field reordering or niche folding). Because optimal reordering and niche folding can only *reduce* or preserve size, $\mathrm{Size}_{\mathcal{M}}^{\text{actual}}(\tau) \le \widehat{\mathrm{Size}}_{\mathcal{M}}(\tau)$ holds unconditionally for every type $\tau$.

---

### 1.3 Niche Optimization Calculus & Exact `T?` (`Option<T>`) Byte Layouts

A **niche** of a type $\tau$ is a contiguous range of bit-patterns at a fixed byte offset within $\tau$'s representation that is **statically forbidden** for every valid value of $\tau$. Formally, each type $\tau$ exposes a niche descriptor:

$$\mathcal{N}(\tau) = \begin{cases} \varnothing & \text{if all } 2^{8 \cdot \mathrm{Size}(\tau)} \text{ bit patterns are valid} \\ (\delta,\; w,\; [n_{\min}, n_{\max}]) & \text{offset } \delta,\; \text{scalar width } w \in \{1, 2, 4, 8\},\; \text{count } K = n_{\max} - n_{\min} + 1 \ge 1 \end{cases}$$

**Niche Propagation & Folding Laws:**
1. **Product Propagation Law:** A record $R = \{ f_1: T_1, \dots, f_k: T_k \}$ inherits the **largest-capacity niche** among its fields:
   $$\mathcal{N}(R) = \arg\max_{i \in \{1..k\}} \text{count}(\mathcal{N}(T_i)) \quad \text{with shifted offset } \delta' = \mathrm{off}_i + \delta_i$$
   *Consequence:* Because every `Bounded*` collection stores `len_plus_one: NonZeroU16` (or `NonZeroU32`), **every `Bounded*` collection and every struct containing at least one `Bounded*`, `Bool`, `Char`, `&T`, or niche-bearing enum automatically exposes a niche**!
2. **Option Folding Law (`T?` $\equiv$ `Option<T>`):**
   - If $\text{count}(\mathcal{N}(T)) \ge 1$ (e.g., `None` is encoded as bit pattern $n_{\min}$ at offset $\delta$):
     $$\mathrm{Size}_{\mathcal{M}}(T?) = \mathrm{Size}_{\mathcal{M}}(T), \qquad \mathrm{Align}_{\mathcal{M}}(T?) = \mathrm{Align}_{\mathcal{M}}(T)$$
     and the remaining niche shrinks by 1: $\mathcal{N}(T?) = (\delta, w, [n_{\min} + 1, n_{\max}])$ (if $K \ge 2$, else $\varnothing$).
   - If $\mathcal{N}(T) = \varnothing$ (e.g., `U64`, `Decimal<S>`, `CoreErr`): `Option<T>` allocates a 1-byte discriminant (`0` = `None`, `1` = `Some(v)`):
     $$\mathrm{Size}_{\mathcal{M}}(T?) = \mathrm{round\_up}\!\left(1 + \mathrm{Size}_{\mathcal{M}}(T),\; \mathrm{Align}_{\mathcal{M}}(T)\right) = \mathrm{Size}_{\mathcal{M}}(T) + \mathrm{Align}_{\mathcal{M}}(T)$$
     with **254 residual niches** (`2..=255`) at the discriminant byte!
3. **Nested Option Cascade Law (`T??`):**
   - For `Bool??`: `Bool` has 254 niches (`2..=255`). `Bool?` consumes `2` (`None`) leaving `3..=255`. `Bool??` consumes `3` (`None`) leaving `4..=255`. Thus `sizeof(Bool) == sizeof(Bool?) == sizeof(Bool??) == 1 B`!
   - For `U64??`: `U64?` is `16 B` with 1B tag (`0, 1`) and 254 residual niches (`2..=255`). `U64??` folds its outer `None` into tag value `2` $\implies$ `sizeof(U64??) == 16 B` (zero extra bloat for double-option!).

**Exact `T?` (`Option<T>`) Byte-Layout Reference Table (`x86_64` / `aarch64`):**

| Gift Type `T` | `sizeof(T)` | `align(T)` | Niche Source in `T` | `sizeof(T?)` | `align(T?)` | Overhead | `sizeof(T??)` |
| :--- | :---: | :---: | :--- | :---: | :---: | :---: | :---: |
| `Bool` | `1 B` | `1 B` | Byte `0`: `0x02..=0xFF` (254) | **`1 B`** | `1 B` | **`+0 B`** | **`1 B`** |
| `Char` | `4 B` | `4 B` | Surrogates + `>0x10FFFF` | **`4 B`** | `4 B` | **`+0 B`** | **`4 B`** |
| `U64` / `I64` / `WallTime` | `8 B` | `8 B` | None ($\varnothing$) | `16 B` | `8 B` | `+8 B` | `16 B` |
| `Decimal<S>` / `Money<C>` / `Qty<D, S>` | `16 B` | `16 B` | None ($\varnothing$, full `i128`) | `32 B` | `16 B` | `+16 B` | `32 B` |
| `CoreErr` | `24 B` | `8 B` | `None` (unless `ErrorCode` is `NonZeroU32`*) | `32 B` | `8 B` | `+8 B` | `32 B` |
| `Str<32>` (`BoundedStr<32>`) | `34 B` | `2 B` | `len_plus_one: NonZeroU16` (`0`) | **`34 B`** | `2 B` | **`+0 B`** | `36 B` |
| `BoundedVec<U64, 16>` | `258 B` | `8 B` | `len_plus_one: NonZeroU16` (`0`) | **`258 B`** | `8 B` | **`+0 B`** | `264 B` |
| `BoundedMap<U64, U64, 16>` | `520 B` | `8 B` | `len_plus_one: NonZeroU16` (`0`) | **`520 B`** | `8 B` | **`+0 B`** | `528 B` |
| `OrderRef` (`&Order` internal) | `8 B` | `8 B` | Null pointer `0x0` | **`8 B`** | `8 B` | **`+0 B`** | `16 B` |
| Closed `type Status = Open \| Closed \| Void` | `1 B` | `1 B` | Tag `3..=255` (253) | **`1 B`** | `1 B` | **`+0 B`** | **`1 B`** |

> **Design Lock (`CoreErr.code`):** `ErrorCode(0)` is permanently reserved as `ERR_NONE` (sentinel never emitted by any valid `CoreErr`), allowing `ErrorCode` to be represented as `NonZeroU32` internally while keeping the exact 4-byte `u32` ABI width at offset `0..4`. When `ErrorCode` is `NonZeroU32`, `Option<CoreErr>` folds to **`24 B` (`+0 B`)** and `Result<(), CoreErr>` folds to **`24 B`**! For conservative Wall 2 stack-bound proofs, Wall 2 still budgets `32 B` for `Option<CoreErr>` so proof soundness never depends on niche folding.

---

### 1.4 Closed Sum Types, Open Sum Types & Anonymous ACI Error Unions (`! E1 | E2`)

#### A. Closed Nominal Sum Types (`type E = V_0 | V_1(T_1) | ... | V_{m-1}(T_{m-1})`)

1. **Tag Width Selection:**
   - $m = 0$: uninhabited (`Never`, `0 B`).
   - $m = 1$: single-variant newtype (`0 B` tag; layout identical to $T_0$).
   - $2 \le m \le 256$: 1-byte discriminant (`u8`).
   - $257 \le m \le 65{,}536$: 2-byte discriminant (`u16`).
2. **Niche-Elided Enum Representation (Rust-0 Default):**
   - If a sum type has **exactly one** payload-carrying variant $V_p(T_p)$ and $u = m - 1$ unit variants, and $\text{count}(\mathcal{N}(T_p)) \ge u$, `rustc` encodes all $u$ unit variants directly inside $T_p$'s niche:
     $$\mathrm{Size}_{\mathcal{M}}(E) = \mathrm{Size}_{\mathcal{M}}(T_p), \qquad \mathrm{Align}_{\mathcal{M}}(E) = \mathrm{Align}_{\mathcal{M}}(T_p)$$
   - Otherwise, the general tagged-union layout is:
     $$A_{\text{pay}} = \max_i \mathrm{Align}_{\mathcal{M}}(T_i), \qquad S_{\text{pay}} = \max_i \mathrm{Size}_{\mathcal{M}}(T_i), \qquad A_E = \max(\mathrm{Align}(\text{tag}), A_{\text{pay}})$$
     $$\mathrm{Size}_{\mathcal{M}}(E) = \mathrm{round\_up}\!\left(\mathrm{round\_up}(\mathrm{Size}(\text{tag}), A_{\text{pay}}) + S_{\text{pay}},\; A_E\right)$$
3. **Wire / FFI Boundary Enums (`#[repr(C, u8)]`):** Any sum type crossing `extern "c"` uses `#[repr(C, u8)]` with explicit sequential discriminants (`0, 1, ..., m-1`) so C/C++/Zig callers see an exact `{ uint8_t tag; union { ... } payload; }` ABI layout.

#### B. Open / Extensible Sum Types (`| ..SubErr` Composition)

Gift v1.0 supports modular error/sum extension via flat inclusion (`type AppErr = AuthFailed | ..DbErr | ..PayErr`) without dynamic heap boxing (`Box<dyn Error>`):
- During `P1.5`–`P2.0`, `gift-check` computes the **closed transitive flattening** of all included sum types within the package graph.
- In Rust-0 (`P7`), `AppErr` lowers to a **single flat closed enum** (either direct variant flattening for local sums or single-level wrapper variants `Sub0(DbErr) | Sub1(PayErr)` when preserving nominal sub-error identity), incurring **0 heap allocations** and **at most 1 byte of discriminant** (`u8`).
- Across Zone C plugin/host boundaries where the error set is genuinely open, errors serialize over `GFCBOR1` or lower to the fixed 24B `CoreErr` / `HostOutcome<T, HostErr>` envelope — never `Box<dyn Any>` inside Zone A/B.

#### C. Anonymous ACI Structural Error Unions (`! E1 | E2`)

Per Milestone 35 (`30_PARETO_BIDIRECTIONAL_INFERENCE_AND_ERROR_EFFECT_ELISION.md`), functions may return anonymous error unions `! E1 | E2 | E3` obeying **Associativity, Commutativity, and Idempotency (ACI)**:

$$A \mid (B \mid C) \equiv (A \mid B) \mid C, \qquad A \mid B \equiv B \mid A, \qquad A \mid A \equiv A$$

1. **Canonical Normal Form & Deduplication (`P1.5` $\to$ `P7`):**
   - Each error union $E$ is flattened, deduplicated, and sorted by canonical `(PackageId, ModulePath, TypeName)` `TypeId` order: $\text{nf}(E) = [A_0, A_1, \dots, A_{m-1}]$ with $A_0 < A_1 < \dots < A_{m-1}$ and $m \le 255$.
   - `P7` synthesizes **exactly one** deduplicated Rust enum per unique $\text{nf}(E)$, named by the first 12 hex characters of `BLAKE3("GIFT:ERR_UNION:V1\0" || canonical_type_ids)`:
     ```rust
     #[repr(u8)]
     #[derive(Debug, Clone, PartialEq, Eq)]
     pub enum __GiftErrU_7a9f2c10e4b1 {
         V0(crate::db::DbErr),        // tag = 0
         V1(crate::pay::PayErr),      // tag = 1
         V2(crate::limit::LimitErr),  // tag = 2
     }
     ```
2. **Exact Byte Layout:**
   - **Tag:** Fixed 1-byte `#[repr(u8)]` at byte offset `0` (`0..m-1`), leaving $256 - m$ unused tag values.
   - **Payload Union:** Aligned at $\mathrm{off}_{\text{pay}} = \max(1, \max_i \mathrm{Align}_{\mathcal{M}}(A_i))$, occupying $\max_i \mathrm{Size}_{\mathcal{M}}(A_i)$ bytes.
   - **Total Size:** $\mathrm{round\_up}(\mathrm{off}_{\text{pay}} + \max_i \mathrm{Size}_{\mathcal{M}}(A_i), A_{\text{pay}})$.
   - **Zero-Allocation `?` Widening & `catch` Narrowing:** Widening `A | B` $\to$ `A | B | C` lowers to a pure register-level tag-remapping `match` + move ($O(1)$ stack cost, zero heap allocation). Narrowing `catch (e: A)` removes `A` from $\text{nf}(E)$ and re-indexes the remaining variants into the narrower canonical `__GiftErrU_*` enum.
3. **Wire & FFI Stability Law (`E-TYP-ERR-UNION-NON-WIRE`):** Because anonymous unions have no user-assigned `#N` schema tags or C-header names, they are **statically forbidden** in persisted `design` fields, `GFCBOR1` wire codecs, `cache_err: true` idempotency envelopes, and `extern "c"` / `gift bindgen` public signatures. Users wrap them in a nominal `type ApiErr = ...` at wire boundaries.

---

### 1.5 Zero-Cost Erasure of `Decimal<S>`, `Money<C>`, `Qty<D, S>` & Affine Torsors

Per Milestone 35 (`31_PARETO_DEPENDENT_DIMENSION_AND_UNITS_CALCULUS.md`), Gift's entire financial, dimensional, and temporal type discipline erases completely during monomorphization (`P3.5` $\to$ `P7`), adding **+0 runtime bytes** and **+0 indirections**:

| Gift v1.0 Surface Type | Compile-Time Phantom / Const Parameters | Erased Rust-0 Representation | Exact Size | Exact Align (`x86_64` / `MCU`) | Runtime Overhead |
| :--- | :--- | :--- | :---: | :---: | :---: |
| `Decimal<S>` | `const S: U8` ($0 \le S \le 38$) | `#[repr(transparent)] pub struct Decimal(pub i128)` | **`16 B`** | `16 B` / `8 B` | **`+0 B`** |
| `Money<C: Currency>` | `C: Currency` (scale `C.SCALE`, ISO code) | `#[repr(transparent)] pub struct Money(pub i128)` | **`16 B`** | `16 B` / `8 B` | **`+0 B`** |
| `Qty<D: Dimension, S>` | Free Abelian group `D`, `const S: U8` | `#[repr(transparent)] pub struct Qty(pub i128)` | **`16 B`** | `16 B` / `8 B` | **`+0 B`** |
| `Rate<N, D, S>` | `Qty<N / D, S>` | `#[repr(transparent)] pub struct Qty(pub i128)` | **`16 B`** | `16 B` / `8 B` | **`+0 B`** |
| `Bps` | `Qty<BpsDim, 0>` | `#[repr(transparent)] pub struct Qty(pub i128)` | **`16 B`** | `16 B` / `8 B` | **`+0 B`** |
| `Duration` / `ByteSize` | `QtyU64<NanoSec>` / `QtyU64<Byte>` | `#[repr(transparent)] pub struct QtyU64(pub u64)` | **`8 B`** | `8 B` / `8 B` | **`+0 B`** |
| `SignedDuration` | `QtyI64<NanoSec>` | `#[repr(transparent)] pub struct QtyI64(pub i64)` | **`8 B`** | `8 B` / `8 B` | **`+0 B`** |
| `WallTime` | `AffinePoint<UtcEpoch, SignedDuration>` | `#[repr(transparent)] pub struct WallTime(pub i64)` | **`8 B`** | `8 B` / `8 B` | **`+0 B`** |
| `MonoTime` | `AffinePoint<BootEpoch, SignedDuration>` | `#[repr(transparent)] pub struct MonoTime(pub u64)` | **`8 B`** | `8 B` / `8 B` | **`+0 B`** |
| `FxQuote<Src, Dst>` | `Src: Currency`, `Dst: Currency` | `#[repr(C)] { rate: i128, valid_until: i64, scale: u8, _pad: [u8; 7] }` | **`32 B`** | `16 B` / `8 B` | **`+0 B`** (zeroed `_pad`) |

**Single-Rounding `I256` Transient Arithmetic:** Multiplication and division of `Decimal<S>` / `Money<C>` / `Qty<D, S>` widen operands to an internal stack-only `I256` (`[u64; 4]`, **32 bytes**, alignment `8 B`) inside `gift-core-axioms::kernels::scaled`, perform exact Euclidean division with single banker's rounding (`0x08 EuclidScale` in `GFC1 v2`), and narrow back to `i128` (returning `CoreErr` on overflow unless SMT-discharged). No heap allocation and no `BigInt` ever occur on the hot path.

---

### 1.6 Fixed 24-Byte `CoreErr`, 32-Byte `StepCtx` & `<= 64B` `StepDecision`

To guarantee zero heap allocation, zero `core::fmt` vtables, zero uninitialized padding bytes (NC-03 lock), and single-cache-line register/stack returns across Zone A and all FFI boundaries, the three core kernel ABI structs have **frozen `#[repr(C)]` layouts**:

#### A. `CoreErr` — Strictly 24 Bytes (`#[repr(C)]`, `Copy`, `align = 8`, 0B Padding)

```
Byte Offset:  0       3 4       7 8              15 16             23
             +---------+---------+-----------------+-----------------+
CoreErr:     |  code   |  span   |     ctx[0]      |     ctx[1]      |
(24 bytes)   |  (u32)  |  (u32)  |     (i64)       |     (i64)       |
             +---------+---------+-----------------+-----------------+
```

| Field | Offset | Size | Type | Invariant |
| :--- | :---: | :---: | :--- | :--- |
| `code` | `0..4` | `4 B` | `ErrorCode(u32)` | Canonical numeric error ID (`0` reserved as `ERR_NONE`); mapped to human text only in Zone C via `GFTSPAN2`. |
| `span` | `4..8` | `4 B` | `SpanId(u32)` | Dense index into `GFTSPAN2` source table; zero `.rs` filenames or strings in `core_m0`. |
| `ctx` | `8..24` | `16 B` | `[i64; 2]` | Up to two structured public numeric witnesses (e.g., `(actual_len, cap)`). **TINI Law:** `Secret<T>` values are statically forbidden from flowing into `ctx` (`E-IFC-SECRET-LEAK`). |

**Zero-Padding Proof:** $\mathrm{off}(\text{code}) = 0$, $\mathrm{off}(\text{span}) = 4$, $\mathrm{off}(\text{ctx}) = 8$, $8 + 16 = 24$, and $24 \equiv 0 \pmod{8}$. Every single bit of all 24 bytes is initialized and deterministic.

#### B. `StepCtx` — Strictly 32 Bytes (`#[repr(C)]`, `Copy`, `align = 8`, 0B Padding)

```
Byte Offset:  0         7 8        15 16       23 24       31
             +-----------+-----------+-----------+-----------+
StepCtx:     |logical_   | wall_utc  | step_seq  |   epoch   |
(32 bytes)   |mono (u64) |  (i64)    |   (u64)   |   (u64)   |
             +-----------+-----------+-----------+-----------+
```

Total: `32 B`, `align = 8`, **0 bytes padding**. Passed by shared reference `&StepCtx` (1 register).

#### C. `StepDecision` — Strictly $\le 40$ Bytes ($\le 64\text{B}$ Single Cache-Line Return)

```rust
#[repr(C, u8)]
pub enum StepDecision {
    Commit { revoked: RevokedLease<StepCap>, outbox_len: u32 },               // tag(1) + pad(3) + u32(4) = 8B
    Park   { revoked: RevokedLease<StepCap>, wait_key: u64, outbox_len: u32 },// tag(1) + pad(7) + u64(8) + u32(4) + pad(4) = 24B
    Reject { revoked: RevokedLease<StepCap>, err: CoreErr },                  // tag(1) + pad(7) + CoreErr(24) = 32B
}
```
- Because `RevokedLease<StepCap>` is a **0-byte ZST**, the maximum variant payload is `CoreErr` (`24 B`, `align = 8`).
- Under `#[repr(C, u8)]`: `1 B tag + 7 B pad + 24 B payload = 32 B` total (`align = 8`), fitting in **half of a single 64-byte L1 cache line** and well within the `<= 64 B` ABI lock.

---

### 1.7 Fixed-Capacity Zone A Collections (`BoundedVec`, `BoundedStr` / `Str`, SoA `BoundedMap`, `BoundedSet`)

All Zone A collections reside in `gift-core-axioms` under `#![no_std]` and `#![forbid(unsafe_code)]`. They share three universal layout invariants:

1. **Auto-Widening Niche-Bearing Length Index (`LenIdx<N>` — ADR-040 Zero Magic Caps):**
   - For $N \le 65{,}534$: `len_plus_one: NonZeroU16` (`2 B`, storing `len + 1` in `1..=N+1`; bit pattern `0` is a **100% free niche** for `Option<Bounded*>`).
   - For $65{,}534 < N \le 2^{32} - 2$: transparently auto-widens at monomorphization to `len_plus_one: NonZeroU32` (`4 B`, storing `len + 1`; bit pattern `0` remains a **100% free niche**).
   - Thus `65_534` is purely a `NonZeroU16` hardware representation threshold, never a language ceiling.
2. **Zero-`unsafe`, Zero-`Default`, Zero-`Copy` Initialization:**
   - Every slot array `[Option<T>; N]` initializes safely via Rust's `[const { None }; N]` inline const expression — requiring **zero `unsafe` (`MaybeUninit`)**, **zero `Default` bound**, and **zero `Copy` bound**.
3. **Sparse In-Place `clone_from`:**
   - Every `Bounded*` collection implements custom `Clone::clone_from(&mut self, src: &Self)` that clones **only** the live prefix `0..src.len()` directly into `self`, setting `src.len()..old_len` to `None`. Dead slots `max(src.len(), old_len)..N` are **never touched**, eliminating $O(N)$ dead-slot `memcpy` and stack temporaries during double-buffered `step()`.

#### A. `BoundedVec<T, N>`

```rust
pub struct BoundedVec<T, const N: usize> {
    data: [Option<T>; N],       // live elements packed densely in 0..len()
    len_plus_one: LenIdx<N>,    // NonZeroU16 (N <= 65_534) or NonZeroU32
}
```
- **Exact Size Formula:**
  $$S_{\text{slot}} = \mathrm{Size}_{\mathcal{M}}(\text{Option}\langle T \rangle), \qquad A_{\text{vec}} = \max\big(\mathrm{Align}_{\mathcal{M}}(\text{Option}\langle T \rangle),\; \mathrm{Align}_{\mathcal{M}}(\text{LenIdx}\langle N \rangle)\big)$$
  $$\mathrm{Size}_{\mathcal{M}}(\text{BoundedVec}\langle T, N \rangle) = \mathrm{round\_up}\!\left(N \cdot S_{\text{slot}} + \mathrm{Size}_{\mathcal{M}}(\text{LenIdx}\langle N \rangle),\; A_{\text{vec}}\right)$$
- **Niche Preservation:** If `T` has a niche (e.g., `Order` containing a `Bool` or `Str<16>` or enum), `Option<T>` is **+0 bytes**, so `[Option<T>; N]` has the exact same footprint as `[T; N]`! Regardless of `T`, `Option<BoundedVec<T, N>>` has **+0 bytes** overhead via `len_plus_one`.

#### B. `BoundedStr<N>` (Surface Alias: `Str<N>`)

```rust
pub struct BoundedStr<const N: usize> {
    buf: [u8; N],               // valid UTF-8 in 0..len(), zeroed in len()..N
    len_plus_one: LenIdx<N>,    // NonZeroU16 (N <= 65_534) or NonZeroU32
}
```
- **Exact Size Formula:**
  $$\mathrm{Size}_{\mathcal{M}}(\text{BoundedStr}\langle N \rangle) = \mathrm{round\_up}\!\left(N + \mathrm{Size}_{\mathcal{M}}(\text{LenIdx}\langle N \rangle),\; \mathrm{Align}_{\mathcal{M}}(\text{LenIdx}\langle N \rangle)\right)$$
  *(Example: `Str<32>` = `34 B` with `align = 2`; `Option<Str<32>>` = **`34 B` (`+0 B`)**).*
- **Dense Encoding & Zero-Tail-Leak Invariant:** Unlike `BoundedVec<u8, N>`, `BoundedStr<N>` stores a dense `[u8; N]` without per-byte `Option` tags. Inactive bytes `len..N` are maintained as `0x00` on truncation/clear/`clone_from`, guaranteeing zero stale-data leakage across `StepScratch` reuse.

#### C. Structure-of-Arrays (SoA) `BoundedMap<K: Ord, V, N>` & `BoundedSet<T: Ord, N>`

To eliminate AoS cache-line pollution during binary search while maintaining `#![forbid(unsafe_code)]`, `BoundedMap<K, V, N>` uses a **sorted Structure-of-Arrays (SoA)** backing:

```rust
pub struct BoundedMap<K: Ord, V, const N: usize> {
    keys: [Option<K>; N],       // strictly sorted in 0..len(), None in len()..N
    vals: [Option<V>; N],       // parallel values aligned 1:1 with keys[0..len()]
    len_plus_one: LenIdx<N>,    // NonZeroU16 (N <= 65_534) or NonZeroU32
}
```
*(And `BoundedSet<T: Ord, N>` uses `elems: [Option<T>; N]` + `len_plus_one: LenIdx<N>`.)*

- **Exact Size Formula:**
  $$A_{\text{map}} = \max\big(\mathrm{Align}(\text{Option}\langle K \rangle),\; \mathrm{Align}(\text{Option}\langle V \rangle),\; \mathrm{Align}(\text{LenIdx}\langle N \rangle)\big)$$
  $$\text{payload} = \mathrm{round\_up}\!\left(N \cdot \mathrm{Size}(\text{Option}\langle K \rangle),\; \mathrm{Align}(\text{Option}\langle V \rangle)\right) + N \cdot \mathrm{Size}(\text{Option}\langle V \rangle)$$
  $$\mathrm{Size}_{\mathcal{M}}(\text{BoundedMap}\langle K, V, N \rangle) = \mathrm{round\_up}\!\left(\text{payload} + \mathrm{Size}(\text{LenIdx}\langle N \rangle),\; A_{\text{map}}\right)$$
  *(Rust-0 reorders the 3 struct fields by descending alignment so internal inter-array padding is minimal.)*
- **Quantitative L1 Cache-Locality Proof (SoA vs. AoS):**
  - Consider a realistic domain map `BoundedMap<AccountId(U64), AccountState(128 B), 256>` (8 probes for binary search, 64B L1 cache line):
    - **AoS `[Option<(K, V)>; 256]`:** Each entry is `144 B` (>2 cache lines). Every binary search probe misses L1 and pulls 128 B of unused `AccountState` payload: **8 cache-line fetches (512 B)** to locate the key.
    - **SoA `keys: [Option<K>; 256]` + `vals: [Option<V>; 256]`:** With niche-bearing `AccountId` (`8 B`), 8 keys fit in a single 64B cache line (256 keys = only 32 cache lines = 2 KiB, fitting entirely in L1d). Even with non-niche `Option<U64>` (`16 B`), 4 keys share each cache line, cutting probe traffic by **~2.5x–4x** and touching `vals[idx]` **exactly once** after the key is found.
- **$O(1)$ Stack-Temp Insert/Remove:** Insertion at index `pos` places the new key/value at slot `len`, then executes safe `self.keys[pos..=len].rotate_right(1)` and `self.vals[pos..=len].rotate_right(1)` (and `rotate_left(1)` on removal), using strictly $O(\mathrm{Size}(K) + \mathrm{Size}(V))$ stack temporary space with **zero `unsafe`** and **zero heap allocation**.
- **Deterministic Iteration & Zero-Drift Kernel Sharing:** Iteration yields `(K, V)` in strictly ascending `Ord` order (100% bit-identical to `BTreeMap` in Zone B/C). The underlying const-generic-free slice kernel in `gift-core-axioms::kernels::map` is shared verbatim between AOT `rustc` `core_m0` and `gift-vm` `GFVM1`.
- **Capacity & State-Size Governance (`gift.toml [limits.core_m0]`):**
  - `N <= 16`: micro-state (linear/binary search in 1–2 cache lines).
  - `16 < N <= 256`: Zone A sweet spot (5–8 probes ~15–30 ns; average shift $\le 450$ ns).
  - `sizeof(State) > limits.core_m0.max_state_bytes` (default `65_536 B`): emits `W-MEM-STATE-LARGE` (configurable per profile in `gift.toml`; no hardcoded brick wall per Law 9 — HFT/embedded profiles set their own `max_state_bytes` or select `step_mode = "in_place"` / `step_slice`).

---

## 2. Uniform 5-Arg `core_m0` ABI & Zone C FFI Boundary ABIs

### 2.1 The Uniform 5-Argument `core_m0` Canonical ABI Family

#### A. Reconciliation of Conceptual 5-Arg Model & Locked Rust-0 Entrypoints

At the semantic level, every Zone A deterministic state transition consumes 5 logical inputs/outputs: `(State, Cmd/Event, StepScratch, Env/StepCtx, OutEvents)`. To keep **100% of Zone A transitions within 5 machine registers** (zero stack-spilled arguments on System V AMD64 `rdi, rsi, rdx, rcx, r8` and AAPCS64 `x0..x4`) while enforcing linear lease consumption, `core_m0` lowers every `design` transition to one of three **Uniform 5-Argument Canonical Entrypoints** selected by `gift.toml [design.<Name>] step_mode`:

| Mode (`gift.toml`) | Exact Rust-0 5-Argument Entrypoint Signature | Register Allocation (`x86_64` / `aarch64`) | Target Use Case |
| :--- | :--- | :--- | :--- |
| **`"double_buf"`** *(Default)* | `pub fn step(state: &State, cmd: &Cmd, env: &StepCtx, lease: OneShotLease<StepCap>, scratch: &mut StepScratch<State, MAX_OUTBOX>) -> StepDecision` | `rdi=&State`, `rsi=&Cmd`, `rdx=&StepCtx`, `rcx=&mut StepScratch` (**4 regs**; `lease` is 0B ZST, `out_events` lives inside `StepScratch`) | Standard services, financial ledgers, Wasm32, embedded `.bss` `StaticDoubleBuf` |
| **`"slice"`** *(Partitioned)* | `pub fn step_slice(ws: &WorkingSet<K, V, W>, cmd: &Cmd, env: &StepCtx, lease: OneShotLease<StepCap>, scratch: &mut SliceScratch<K, V, W, DIRTY_WORDS, MAX_OUTBOX>) -> StepDecision` | `rdi=&WorkingSet`, `rsi=&Cmd`, `rdx=&StepCtx`, `rcx=&mut SliceScratch` (**4 regs**; `DIRTY_WORDS = ceil(W / 64)`) | Large partitioned state where only $W$ keys are loaded per transaction |
| **`"in_place"`** *(HFT / Ultra-Low-SRAM)* | `pub fn step_in_place(state: &mut State, cmd: &Cmd, env: &StepCtx, lease: OneShotLease<StepCap>, scratch: &mut InPlaceScratch<UndoEntry, MAX_DIFFS, MAX_OUTBOX>) -> StepDecision` | `rdi=&mut State`, `rsi=&Cmd`, `rdx=&StepCtx`, `rcx=&mut InPlaceScratch` (**4 regs**; `InPlaceScratch` holds `undo` + `out_events`) | Sub-$\mu$s HFT order books (`ADR-024`), 16–32 KiB SRAM MCUs |

*(In the ultra-low-SRAM embedded variant where post-mutation fallibility is statically banned and no undo journal is needed, the 5th argument specializes directly to `out_events: &mut OutEvents<MAX_OUTBOX>`, preserving the exact 5-argument form `(&mut State, &Cmd, &StepCtx, OneShotLease<StepCap>, &mut OutEvents)`.)*

**Exact `StepScratch` Layout (Host-Heap / `.bss` Owned):**
```rust
pub struct StepScratch<S, E, const MAX_OUTBOX: usize> {
    pub next_state: S,                              // Populated via sparse clone_from in Stage 6
    pub out_events: BoundedVec<E, MAX_OUTBOX>,      // Cleared to len = 0 before each step()
    pub scratch_crc32c: u32,                        // Hardware CRC32C trailer verified at L4 boundary
}
```

#### B. 7-Stage Execution & Zero-`Reject`-`memcpy` Atomic Rollback Invariant

1. **Stages 1–5 (Read-Only):** Authentication/tenant check, input validation, policy guards, typestate precondition check, and guard expressions execute strictly over immutable `&State`, `&Cmd`, and `&StepCtx`.
   - **Zero-Copy Reject Guarantee:** If any check in Stages 1–5 fails, `step()` immediately consumes `lease` into `RevokedLease<StepCap>` and returns `StepDecision::Reject { revoked, err: CoreErr }` having copied **0 bytes** of `State`.
2. **Stage 6 (Sparse State Materialization):**
   - In `"double_buf"` mode: emits field-by-field `scratch.next_state.<f>.clone_from(&state.<f>)` (skipping any field completely overwritten in Stage 6, and copying only `0..len` live entries of `Bounded*` collections), mutates `scratch.next_state`, and pushes emitted events into `scratch.out_events`.
   - In `"in_place"` mode: records pre-mutation values in `scratch.undo` (`BoundedVec<UndoEntry, MAX_DIFFS>`); on Stage 7 failure, replays `undo` in reverse LIFO order (`0x19 SlabUndoInv` in `GFC1 v2`) to restore bit-exact `State`.
3. **Stage 7 (Post-Invariant Verification & Affine Lease Revocation):** Checks post-invariants (if any are runtime-guarded via `by trust`) on `&scratch.next_state`, revokes `lease: OneShotLease<StepCap>` $\to$ `RevokedLease<StepCap>`, and returns `StepDecision::Commit { revoked, outbox_len }` or `StepDecision::Park { revoked, wait_key, outbox_len }`.
4. **Host Heap / `.bss` Initialization (`-O0` Debug Stack-Overflow Immunity):**
   - In `app_host` (Zone C), `curr: Box<State>` and `scratch: Box<StepScratch<...>>` are allocated via `Box::<MaybeUninit<_>>::new_uninit()` and initialized field-by-field in-place (never `Box::new(State::default())`, which would materialize a 64 KiB `State` on the stack in debug builds). On `Commit`/`Park`, `app_host` executes an $O(1)$ pointer swap (`core::mem::swap(&mut curr, &mut scratch.next_state)`).
   - On `#![no_std]` embedded targets, `curr` and `scratch` live statically in `.bss` via `StaticCell`, using **0 bytes of heap** and **0 bytes of stack**.
5. **Internal Zone A Helper Calling Convention (`LARGE_VAL_THRESHOLD`):**
   - For every internal helper function inside `core_m0`, `P4` (`gift-memir`) checks $\widehat{\mathrm{Size}}_{\mathcal{M}}(T) > \text{limits.core\_m0.large\_local\_bytes}$ (default `128 B`). Any value parameter exceeding this threshold is automatically lowered to `&T` (or `&mut T` for `var` parameters), and large return values are lowered to out-pointer (`&mut MaybeSlot`) passing inside `StepScratch`, preventing stack blowup across helper calls.

---

### 2.2 Zone C `extern "c"` FFI Boundary ABI (Zero-UB Contract)

All foreign C/C++/Zig calls are declared exclusively via `extern "c" effect` in root-workspace Zone C packages (`allow_ffi = true` + SHA-256 pinned in `trusted_native.lock`; transitive deps rejected via `E-SEC-TRANSITIVE-FFI`).

#### A. Closed C-ABI Type Projection ($\mathcal{T}_{\text{C-ABI}} \subset \mathcal{T}_{\text{Boundary}}$)

Only types in $\mathcal{T}_{\text{C-ABI}}$ may cross an `extern "c"` boundary (all other types fail at `P3.0` with `E-TYP-HOST-LEAK`):

| Gift Surface / Boundary Type | Exact C-ABI Lowering (`#[repr(C)]`) | C99 Equivalent Header (`gift-bindgen`) | Ownership & Safety Contract |
| :--- | :--- | :--- | :--- |
| Fixed-width scalars (`Bool`, `I8..I64`, `U8..U64`, `F32`, `F64`) | Native C scalar (`bool`, `int8_t..int64_t`, etc.) | `bool`, `int64_t`, `double`, ... | Value copy; `Bool` validated $\in \{0, 1\}$ on ingress (`u8` read + `!= 0` normalize to prevent UB) |
| `I128`, `U128`, `Decimal<S>`, `Money<C>`, `Qty<D, S>` | `#[repr(C)] struct GiftI128 { lo: u64, hi: i64 }` | `typedef struct { uint64_t lo; int64_t hi; } gift_i128_t;` | Avoids MSVC / GCC `__int128` ABI mismatch across platforms (`16 B`, `align = 8`) |
| `CoreErr` | `#[repr(C)] { code: u32, span: u32, ctx: [i64; 2] }` | `typedef struct { uint32_t code; uint32_t span; int64_t ctx[2]; } gift_core_err_t;` | Exact `24 B`, 0B padding |
| Flat record `type R` | `#[repr(C)]` struct with explicit `_padN: [u8; k]` | `struct gift_R` | Zero uninit padding enforced before every C call |
| Closed sum `type E` | `#[repr(C, u8)]` tagged union | `struct gift_E { uint8_t tag; union { ... } u; }` | Tag range validated on ingress (`tag < m`, else `HostAbiErr`) |
| Borrowed bytes / UTF-8 (`SyncPinLease`) | `#[repr(C)] struct GiftByteSlice { ptr: *const u8, len: usize }` | `typedef struct { const uint8_t *ptr; size_t len; } gift_slice_t;` | Non-null even when `len == 0` (dangling aligned sentinel); valid only for synchronous call duration |
| Mutable output buffer (`SyncPinLease`) | `#[repr(C)] struct GiftMutSlice { ptr: *mut u8, len: usize, cap: usize }` | `typedef struct { uint8_t *ptr; size_t len; size_t cap; } gift_mut_slice_t;` | Exclusive `&mut` lease; `len <= cap` validated on return |
| Opaque foreign resource | `#[repr(transparent)] struct OpaqueHandle(NonNull<c_void>)` | `typedef void *gift_handle_t;` | Affine/scoped wrapper; null return mapped to `Option::None` |

#### B. Five Mandatory Zero-UB Invariants at `extern "c"` Seams

1. **Zero Uninitialized Padding & Invalid-Discriminant Immunity:**
   - Outbound `#[repr(C)]` structs are zero-initialized at all padding offsets before crossing to C (preventing info leaks and C `memcmp` UB).
   - Inbound `Bool`, `Char`, and `#[repr(C, u8)]` enum discriminants are received as raw `u8`/`u32` integers in the generated Zone C shim and validated **before** constructing any Rust value (preventing instant Rust UB from invalid `bool` `0x02` or out-of-range enum tags).
   - Inbound `Str<N>` / `Text` byte slices run `core::str::from_utf8` validation before construction.
2. **Split Pinning Leases (`SyncPinLease` vs. `AsyncDmaLease<T>`):**
   - **Synchronous C Calls (`SyncPinLease`):** Affine RAII guard pinning the buffer address. `P4` (`gift-memir`) statically freezes moves, `CowArc::make_mut`, and Perceus reuse, and **statically forbids any CPS yield, `timeout`, or `race`** while a `SyncPinLease` is live. `Drop` unpins cleanly on normal return or `?` early exit.
   - **Asynchronous / `io_uring` / DMA C Calls (`AsyncDmaLease<T>`):** Transfers **owned (`take`) heap-pinned buffer ownership** into the L4 driver's in-flight completion table. If the caller cancels or hits `timeout(D)`, `Drop` posts a non-blocking cancel request to L4 and leaves the buffer owned by L4 until the kernel/hardware CQE arrives — **structurally eliminating use-after-free (UAF) on async cancellation**.
3. **No-Unwind ABI Firewall:**
   - Rust panics MUST NEVER unwind across an `extern "C"` frame (which is UB in Rust/C). Every C-to-Rust callback is wrapped in `std::panic::catch_unwind` converting panics into a `gift_core_err_t` error code (or deterministic `abort` if `catch_unwind` itself is bypassed).
   - C `longjmp` / C++ exceptions across `extern "C"` are forbidden by the C-ABI contract and documented in `trusted_native.lock`.
4. **Mandatory Ingress Taint (`Untrusted<T>`):** Every non-unit, non-handle value returned from `extern "c"` enters Gift wrapped in `Untrusted<T>` (`E-TYP-UNTRUSTED-BYPASS`), forcing explicit `TaintGate` validation before reaching Zone A `core_m0` or SQL/HTTP/actuator sinks (`E-SEC-UNTRUSTED-SINK`).
5. **Compile-Time `LayoutAbiHash` Verification:** `gift-bindgen` emits a C static-assertion header (`_Static_assert(sizeof(gift_R) == ..., "Gift ABI drift")`) keyed to the `GFI1 v2` `LayoutAbiHash` so any C struct-packing or compiler-flag mismatch fails at C compile time rather than corrupting memory at runtime.

---

### 2.3 Zone C `host_rust` Escape-Hatch ABI

`host_rust` provides a ~15–30 LOC/op safe escape hatch for integrating arbitrary Rust crates (`sqlx`, `aws-lc-rs`, `tonic`, custom SDKs) without polluting Zone A/B:

1. **Strict Zone C Quarantine:** Permitted only in root-workspace Zone C modules (`trusted_native.lock` SHA-256 pinned; `E-SEC-TRANSITIVE-FFI` for dependencies; `E-ZON-FFI-IN-ZONE-A` / `E-ZON-FFI-IN-ZONE-B` if referenced in lower zones).
2. **Closed Boundary Grammar ($\mathcal{T}_{\text{Boundary}}$):** Only `'static` owned Gift values, `Untrusted<T>`, `Verified<T>`, `PolicyVerified<T>`, `Safe<Sink>`, `Secret<T>`, `CasRef`, and `OpaqueHandle` may cross. Raw Rust lifetimes (`&'a T`), raw pointers (`*const T`/`*mut T`), `tokio::*` types, `impl Future`, and `dyn Error` are rejected at `P3.0` (`E-TYP-HOST-LEAK`).
3. **Zero-`tokio` Data-Only Yield Seam:** Yielding `host_rust` effects suspend `dist_m2`'s `PersistedCps<S>` state machine, checkpoint `GSP2`, and emit a pure-data `HostCall` value across the Zone B $\to$ Zone C boundary. Zone B never links `tokio` or polls `Future`s.
4. **Deterministic Panic Firewall (`gift_host_firewall`):** Every `host_rust` invocation executes inside `std::panic::catch_unwind(AssertUnwindSafe(...))` paired with an RAII `QuarantineGuard`:
   - Server builds enforce `panic = "unwind"` in `app_host` (Wall 2 rejects `panic = "abort"` via `E-TCB-PANIC-ABORT-HOST` unless `IsolatedPool` or `profile = "embedded"`).
   - Any panic inside a foreign Rust crate is caught cleanly, converted to `HostOutcome::Panic(HostPanicErr)` (lifting into `Halt` / `Cancel` per the 4-way Outcome Lattice), and poisons only the faulting host handle — never corrupting `core_m0` state or crashing sibling tenants.

---

### 2.4 `wasm32-wasip2` Component Model Canonical ABI

Deploying `core_m0` + `dist_m2` to `wasm32-wasip2` (Wasmtime, Fermyon Spin, Cloudflare Workers, or `jco` browser/Node) uses the **Wasm Component Model Canonical ABI** generated directly from `GFI1 v2` `SchemaWireManifest` with **zero proc-macros** in Zone A/B:

| Gift v1.0 Type | WIT Interface Type (`gift.wit`) | Canonical ABI Linear-Memory Representation (`ptr_bytes = 4`) | Zero-UB / OOM Invariant |
| :--- | :--- | :--- | :--- |
| `Bool`, `U8..U64`, `I8..I64`, `F32`, `F64` | `bool`, `u8..u64`, `s8..s64`, `f32`, `f64` | Core Wasm `i32`/`i64`/`f32`/`f64` registers | Canonical ABI masks `bool` to `0/1` |
| `I128`, `Decimal<S>`, `Money<C>`, `Qty<D, S>` | `record gift-i128 { lo: u64, hi: s64 }` | Two `i64` values (`16 B` flat; WIT has no native `s128`) | Exact bit-identical reconstruction `(hi as i128) << 64 \| (lo as i128)` |
| `CoreErr` | `record core-err { code: u32, span: u32, ctx0: s64, ctx1: s64 }` | Flat 4-scalar record (`24 B`, 0B padding) | Identical across server, Wasm, and embedded |
| `Str<N>` / `BoundedStr<N>` | `string` (annotated with `max-bytes = N`) | `(ptr: i32, len: i32)` UTF-8 in linear memory | Boundary shim checks `len <= N` **before** copying into `BoundedStr<N>` (`E-WIRE-CAP-EXCEEDED` on overflow) |
| `BoundedVec<T, N>` | `list<T>` (annotated with `max-len = N`) | `(ptr: i32, len: i32)` | Boundary shim checks `len <= N` before writing directly into `BoundedVec` (0 extra allocs) |
| `states {}` & closed sum `type E` | `variant e { v0, v1(t1), ... }` | 1-byte `u8` tag + aligned payload | Exhaustive WIT variant matching; invalid discriminant traps cleanly inside component instance |
| `cabi_realloc` Allocator | Component Model canonical realloc | Lives **exclusively** in Zone C (`gift-host-wasi`) | `core_m0` remains `#![no_std]` zero-`alloc`; Wasm linear memory **cannot grow or OOM** inside `core_m0::step` |

---

## 3. Static Worst-Case Stack-Bound Calculus (`P4` + Wall 2)

On `x86_64-unknown-linux-musl` (default 128 KiB thread stack), `wasm32-wasip2` (1 MiB linear shadow stack), and bare-metal Cortex-M / RISC-V MCUs (4–32 KiB total SRAM), a stack overflow is unrecoverable and bypasses memory safety. Gift v1.0 eliminates Zone A stack overflow **mathematically at compile time** through a two-wall static stack-bound calculus executed in `P4` (`gift-memir`) and independently re-verified by Wall 2 (`gift-verifier`).

### 3.1 Acyclic Call-Graph DAG & Zone A Prohibitions

Let $\mathcal{F}_{A}$ be the finite set of all monomorphized `M0-ANF` functions reachable from any `core_m0` entrypoint (`step`, `step_slice`, `step_in_place`), together with the closed set of `gift-core-axioms` primitive kernels $\mathcal{K}_{\text{ax}}$.

**Definition 3.1 (Zone A Static Call Graph):**  
$G_{\text{call}} = (V, E)$ where $V = \mathcal{F}_A \cup \mathcal{K}_{\text{ax}}$ and $(f, g) \in E$ iff the body of $f$ contains a direct call expression to $g$.

**Four Structural Closure Laws Enforced in `P4` and Wall 2:**
1. **Strict Acyclicity (Zero Recursion):** Tarjan's Strongly Connected Components algorithm runs on $G_{\text{call}}$. Any cycle ($f \to^+ f$, direct or mutual recursion) is statically rejected with **`E-MEM-ZONE-A-RECURSION`**. Therefore, $G_{\text{call}}$ is guaranteed to be a **finite Directed Acyclic Graph (DAG)**.
2. **Zero Indirect / Dynamic Dispatch:** Function pointers (`fn(...)`), trait objects (`dyn Trait`), and non-inlined higher-order closures are statically forbidden inside `core_m0` (`E-MEM-ZONE-A-INDIRECT-CALL`). Every call site resolves to a single static target $g \in V$.
3. **Zero Variable-Length Stack Allocations:** `alloca`, VLAs, and unbounded loop-carried stack growth do not exist in `M0-ANF`. All locals live in a flat, statically typed frame table $\text{Locals}(f)$ declared at function entry.
4. **Finite Type Size ($G_{\text{layout}}$ Acyclicity):** In Zone A, `BoundedVec<T, N>`, `BoundedMap<K, V, N>`, and `BoundedSet<T, N>` store elements **inline** (unlike Zone B/C `Vec`/`BTreeMap` which break cycles via heap indirection). `gift-check` adds inline containment edges for all `Bounded*` fields in $G_{\text{layout}}$ and rejects any type-layout cycle with **`E-RECURSIVE-TYPE-REQUIRES-ALLOC`** (preventing leaked `rustc E0072`).

---

### 3.2 Conservative Target-Parameterized `SizeAlign` & Debug-Safe (`-O0`) Frame Upper Bound

To guarantee that Wall 2's stack proof is **100% sound even under unoptimized `-O0` debug builds** (where LLVM disables stack-slot coloring and dead-local reuse) and **100% independent of `rustc`'s internal layout heuristics**, both `P4` and Wall 2 use the following conservative upper-bound calculus:

#### A. Conservative Type Size Upper Bound $\widehat{\mathrm{Size}}_{\mathcal{M}}(\tau)$

$$\widehat{\mathrm{Size}}_{\mathcal{M}}(\tau) = \begin{cases}
\text{exact scalar size} & \text{if } \tau \text{ is a primitive scalar or ZST} \\
P & \text{if } \tau \text{ is } \&T \text{ or } \&\text{mut } T \\
2 P & \text{if } \tau \text{ is a slice } \&[T] \text{ or } \&\text{str} \\
\mathrm{Size}_{\mathcal{M}}^{\text{repr(C)}}(f_1, \dots, f_k) & \text{if } \tau \text{ is a record/struct (ignores } \texttt{rustc} \text{ reordering)} \\
\mathrm{round\_up}\!\big(\mathrm{round\_up}(\text{tag\_bytes}(m), A_{\max}) + \max_i \widehat{\mathrm{Size}}_{\mathcal{M}}(T_i),\, A_{\max}\big) & \text{if } \tau \text{ is a sum/enum/Option (ignores niche folding)} \\
N \cdot \widehat{\mathrm{Size}}_{\mathcal{M}}(T) & \text{if } \tau \text{ is an array } [T; N]
\end{cases}$$

**Lemma 3.1 (Layout Domination):** For every valid Zone A type $\tau$ and every target $\mathcal{M}$, $\mathrm{Size}_{\mathcal{M}}^{\text{rustc}}(\tau) \le \widehat{\mathrm{Size}}_{\mathcal{M}}(\tau)$.  
*Proof:* `#[repr(Rust)]` field reordering minimizes padding relative to declaration-order `#[repr(C)]`, and niche optimization strictly reduces or preserves enum/Option size relative to an explicit tag. By structural induction on $\tau$, $\mathrm{Size}_{\mathcal{M}}^{\text{rustc}}(\tau) \le \widehat{\mathrm{Size}}_{\mathcal{M}}(\tau)$. $\square$

#### B. Debug-Safe (`-O0`) Per-Function Frame Upper Bound

For each user function $f \in \mathcal{F}_A$ with parameter types $\text{Params}(f)$, return type $\text{Ret}(f)$, ANF local bindings $\text{Locals}(f)$ (including all materialized intermediate temporaries), and call-site arities $\text{Arities}(f)$:

$$\mathrm{frame\_upper}_{\mathcal{M}}(f) = \mathrm{round\_up}\!\left(C_{\text{pro}}(\mathcal{M}) + S_{\text{param}}(f) + S_{\text{ret}}(f) + \left\lceil \alpha \cdot \sum_{v \in \text{Locals}(f)} \widehat{\mathrm{Size}}_{\mathcal{M}}(v) \right\rceil + C_{\text{arg}}(\mathcal{M}) \cdot \max_{c \in \text{Calls}(f)} \text{arity}(c),\; S_{\text{align}}(\mathcal{M})\right)$$

where:
- $S_{\text{param}}(f) = \sum_{p \in \text{Params}(f)} \widehat{\mathrm{Size}}_{\mathcal{M}}(p)$ (accounts for `-O0` register-to-stack spilling of every argument),
- $S_{\text{ret}}(f) = \widehat{\mathrm{Size}}_{\mathcal{M}}(\text{Ret}(f))$ (accounts for `-O0` return-value temporary slot),
- $\alpha = 1.25$ (25% conservative headroom for LLVM `-O0` spill slots, alignment gaps, and red-zone/debug-frame metadata),
- Target constants:

| Target Family | $C_{\text{pro}}(\mathcal{M})$ (Prologue + Callee-Saved Regs + Return Addr) | $C_{\text{arg}}(\mathcal{M})$ (Per-Call-Arg Spill Budget) | $S_{\text{align}}(\mathcal{M})$ |
| :--- | :---: | :---: | :---: |
| `x86_64` musl / `aarch64` musl | `96 B` | `32 B` | `16 B` |
| `wasm32-wasip2` | `64 B` | `16 B` | `16 B` |
| ARM Cortex-M / RISC-V 32 | `48 B` | `16 B` | `8 B` / `16 B` |

#### C. Closed-Form Parametric Costs for `gift-core-axioms` Leaf Primitives ($\mathcal{K}_{\text{ax}}$)

Every primitive kernel $k \in \mathcal{K}_{\text{ax}}$ is leaf-bounded with an explicit closed-form parametric stack cost verified on every CI commit via `rustc -Z emit-stack-sizes` and `cargo-call-stack` (CI fails immediately if actual LLVM frame size exceeds the modeled formula):

| `gift-core-axioms` Primitive Kernel | Parametric Stack Upper Bound $\mathrm{stack\_upper}_{\mathcal{M}}(k)$ | Notes |
| :--- | :--- | :--- |
| `BoundedVec<T, N>::try_push` / `pop` | $C_{\text{pro}} + 2P + \lceil 1.25 \cdot \widehat{\mathrm{Size}}(T) \rceil$ | Moves at most 1 element |
| `BoundedVec<T, N>::clone_from` | $C_{\text{pro}} + 4P + \mathrm{stack\_upper}(\text{Clone::clone\_from}_T)$ | Sparse in-place `0..src.len`, 0 array temp |
| `BoundedStr<N>::try_push_str` / `clone_from` | $C_{\text{pro}} + 6P + 32$ | Pure `copy_from_slice` over `0..len` |
| `BoundedMap<K, V, N>::get` (SoA binary search) | $C_{\text{pro}} + 6P + \mathrm{stack\_upper}(\text{Ord::cmp}_K)$ | Iterative binary search (0 recursion) |
| `BoundedMap<K, V, N>::try_insert` / `remove` | $C_{\text{pro}} + 8P + \lceil 1.25 \cdot (\widehat{\mathrm{Size}}(K) + \widehat{\mathrm{Size}}(V)) \rceil + \mathrm{stack\_upper}(\text{Ord::cmp}_K)$ | In-place `rotate_right(1)` / `rotate_left(1)` |
| `BoundedMap<K, V, N>::clone_from` | $C_{\text{pro}} + 6P + \max(\mathrm{stack\_upper}(\text{clone\_from}_K), \mathrm{stack\_upper}(\text{clone\_from}_V))$ | Sparse in-place over `keys[0..len]` then `vals[0..len]` |
| `Decimal<S>::mul_div_i256` (`0x08 EuclidScale`) | $C_{\text{pro}} + 256\text{ B}$ (64-bit) / $192\text{ B}$ (32-bit) | Fixed-size `[u64; 4]` `I256` transient arithmetic |

---

### 3.3 Exact $O(|V| + |E|)$ Topological DP & Class 1 Safety Invariant

Because $G_{\text{call}} = (V, E)$ is a finite DAG, we compute the exact worst-case call-stack upper bound in reverse topological order in **$O(|V| + |E|)$ time**:

$$\mathrm{stack\_upper}_{\mathcal{M}}(f) = \mathrm{frame\_upper}_{\mathcal{M}}(f) + \max\!\Big(\{0\} \cup \big\{\mathrm{stack\_upper}_{\mathcal{M}}(g) \;\big|\; (f, g) \in E\big\}\Big)$$

#### Effective Budget Law (Class 1 Physical Invariant + Class 2 Config)

Let $B_{\text{cfg}} = \text{limits.core\_m0.max\_step\_stack\_bytes}$ (from `gift.toml`, default `16_384 B`) and $S_{\text{thread}} = \text{target.thread\_stack\_bytes}$. The effective stack ceiling is clamped by the **immutable Class 1 physical law**:

$$B_{\text{eff}}(\mathcal{M}) = \min\!\left(B_{\text{cfg}},\; \left\lfloor \frac{S_{\text{thread}}}{4} \right\rfloor\right)$$

1. **Class 1 Config Validation:** If `gift.toml` sets `max_step_stack_bytes > floor(thread_stack_bytes / 4)`, `gift-check` rejects the configuration statically at startup with `E-CFG-CLASS1-VIOLATION` citing the exact `thread_stack / 4` formula.
2. **Hard Compile-Time Error (`E-MEM-STACK-BOUND`):** If any `core_m0` entrypoint $e \in \text{Entries}$ satisfies $\mathrm{stack\_upper}_{\mathcal{M}}(e) > B_{\text{eff}}(\mathcal{M})$, compilation halts with `E-MEM-STACK-BOUND`, printing:
   - the exact worst-case call path $e \to f_1 \to \dots \to f_k$ with per-frame byte breakdown,
   - the **top-3 largest local variables** on that path (with `.gift` line/column spans via `GFTSPAN2`), and
   - concrete remediation (hoist scratch buffer to `design` / `StepScratch`, reduce local `Bounded*` temporary capacity, or enable `step_mode = "in_place"`).
3. **High-Water Warning (`W-MEM-STEP-STACK-HIGH`):** If $\mathrm{stack\_upper}_{\mathcal{M}}(e) > \text{limits.core\_m0.warn\_step\_stack\_ratio} \cdot B_{\text{eff}}(\mathcal{M})$ (default `0.75 * 16_384 = 12_288 B`), emits `W-MEM-STEP-STACK-HIGH` with the same critical-path breakdown.

---

### 3.4 Soundness Theorem & Three-Layer Defense-in-Depth

**Theorem 3.1 (Compile-Time Zero Stack Overflow in Zone A):**  
*Assume (i) $G_{\text{call}}$ is a finite DAG with zero indirect calls and zero VLAs, (ii) every primitive kernel $k \in \mathcal{K}_{\text{ax}}$ satisfies $\text{ActualFrame}_{\mathcal{M}}(k) \le \mathrm{frame\_upper}_{\mathcal{M}}(k)$ (CI-verified via `-Z emit-stack-sizes`), and (iii) every user function $f \in \mathcal{F}_A$ satisfies $\text{ActualFrame}_{\mathcal{M}}(f) \le \mathrm{frame\_upper}_{\mathcal{M}}(f)$ under Lemma 3.1 and the `-O0` non-overlapping frame bound. Then for every dynamic execution trace $\sigma$ of any `core_m0` entrypoint $e$ with $\mathrm{stack\_upper}_{\mathcal{M}}(e) \le B_{\text{eff}}(\mathcal{M})$:*

$$\text{PeakStack}_{\mathcal{M}}(\sigma) \le \mathrm{stack\_upper}_{\mathcal{M}}(e) \le \min\!\left(B_{\text{cfg}},\; \left\lfloor \frac{S_{\text{thread}}}{4} \right\rfloor\right)$$

*Proof (Strong Induction on Topological Height $h(f)$ of $G_{\text{call}}$):*
- **Base Case ($h(f) = 0$, leaf function or kernel):** $f$ makes no calls, so $\text{PeakStack}(\sigma_f) = \text{ActualFrame}_{\mathcal{M}}(f) \le \mathrm{frame\_upper}_{\mathcal{M}}(f) = \mathrm{stack\_upper}_{\mathcal{M}}(f)$.
- **Inductive Step ($h(f) > 0$):** At any point during execution of $f$, either $f$ is executing locally (stack depth $\text{ActualFrame}_{\mathcal{M}}(f)$) or $f$ has invoked a direct callee $g$ with $(f, g) \in E$ and $h(g) < h(f)$. Because `M0-ANF` evaluates call arguments sequentially before transferring control (no parallel stack-sharing fibers), peak stack during a call to $g$ is $\text{ActualFrame}_{\mathcal{M}}(f) + \text{PeakStack}(\sigma_g)$. By the inductive hypothesis, $\text{PeakStack}(\sigma_g) \le \mathrm{stack\_upper}_{\mathcal{M}}(g)$. Taking the maximum over all callees $(f, g) \in E$:
  $$\text{PeakStack}(\sigma_f) \le \mathrm{frame\_upper}_{\mathcal{M}}(f) + \max_{(f, g) \in E} \mathrm{stack\_upper}_{\mathcal{M}}(g) = \mathrm{stack\_upper}_{\mathcal{M}}(f) \le B_{\text{eff}}(\mathcal{M}) \le \left\lfloor \frac{S_{\text{thread}}}{4} \right\rfloor.$$
  Thus at least $75\%$ of the thread stack remains untouched for L4 host frames, OS signal handlers, embedded ISRs, and guard pages. $\square$

**Three-Layer Stack-Safety Defense-in-Depth:**
1. **Layer 1 — Dual-Wall Static Proof (`P4` + Wall 2 `gift-verifier`):** `gift-memir` computes the DP and emits actionable diagnostics; Wall 2 (`gift-verifier/src/stack_bound.rs`, ~85 LOC, `{syn, sha2}` only) **independently re-parses the emitted `core_m0` Rust-0 AST**, reconstructs $G_{\text{call}}$, checks acyclicity + absence of `dyn`/fn-ptr/closures, and re-runs the exact DP. Even a compromised Wall 1 compiler cannot forge a stack-bound proof.
2. **Layer 2 — Machine-Code Cross-Verification (CI):** CI compiles `core_m0` with `rustc -Z emit-stack-sizes` and runs `cargo-call-stack` on the emitted ELF/Wasm object files, asserting `actual_llvm_stack(e) <= stack_upper(e)` for every target triple (catching any unexpected LLVM backend frame inflation).
3. **Layer 3 — Hardware Guard (`flip-link` on Embedded / OS Guard Page on Server):** Embedded targets link with `flip-link` placing the stack *below* `.bss`/`.data` so any unexpected Zone C ISR overflow triggers an immediate hardware `HardFault` (caught by WDT) rather than silently corrupting `core_m0` state in `.bss`.

---

### 3.5 Worked Numerical Example: HFT `OrderBook.submit` (`step_in_place`)

Consider `OrderBook` (`examples/04_hft_order_book.gift`) compiled with `step_mode = "in_place"` on `x86_64-unknown-linux-musl` ($P=8, C_{\text{pro}}=96, C_{\text{arg}}=32, B_{\text{eff}}=16{,}384\text{ B}$):
- `Order` = `{ id: U64 (8B), price: Money<Usd> (16B), qty: U64 (8B), side: Side (1B + 7B pad) }` $\implies \widehat{\mathrm{Size}}(\text{Order}) = 48\text{ B}$ (actual Rust-0: `40 B`).
- `Fill` = `{ maker_id: U64 (8B), taker_id: U64 (8B), price: Money<Usd> (16B), qty: U64 (8B) }` $\implies \widehat{\mathrm{Size}}(\text{Fill}) = 48\text{ B}$ (actual Rust-0: `40 B`).
- `OrderBook` state (`bids: BoundedVec<Order, 1024>`, `asks: BoundedVec<Order, 1024>`) lives on the **host heap** (`~82 KiB`), passed by `&mut State` (**8 B** pointer!).

| Function in Call DAG $G_{\text{call}}$ | Params + Ret | Locals Sum (Conservative) | $\lceil 1.25 \cdot \text{Locals} \rceil$ | Max Call Arity $\times 32$ | $\mathrm{frame\_upper}(f)$ | Callee Max | $\mathrm{stack\_upper}(f)$ |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `BoundedVec<Order, 1024>::try_push` (leaf) | `16 + 48 + 32 = 96 B` | `48 B` | `60 B` | `0 B` | **`256 B`** | `0 B` | **`256 B`** |
| `match_side(&mut bids, &mut asks, &ord, &mut fills_out)` | `32 + 32 = 64 B` | `224 B` (loop idx + 2 `Order` refs + 1 `Fill` temp + `U64`) | `280 B` | `3 * 32 = 96 B` | **`544 B`** | `256 B` (`try_push`) | **`800 B`** |
| `OrderBook::step_in_place` (entry) | `32 + 32 = 64 B` | `192 B` (`StepDecision` + `UndoEntry` temp + refs) | `240 B` | `4 * 32 = 128 B` | **`528 B`** | `800 B` (`match_side`) | **`1,328 B`** |

- **Result:** $\mathrm{stack\_upper}(\text{step\_in\_place}) = \mathbf{1{,}328\text{ B}} \ll 12{,}288\text{ B}$ (`W-MEM-STEP-STACK-HIGH`) $\ll 16{,}384\text{ B}$ (`B_eff`) $\ll 32{,}768\text{ B}$ (`musl / 4`). Even if `OrderBook` scales to 100,000 orders via `NonZeroU32` auto-widening, `step_in_place` stack usage stays **constant at `1,328 B`** ($O(1)$ stack independent of $N$)!

---

## 4. Diagnostic Catalog, `gift.toml` Contract & 25-Law Constitutional Audit

### 4.1 Unified Memory, ABI, FFI & Stack Diagnostic Codes (Synced with Doc 44)

| Code | Severity | Pass | Trigger Condition | Remediation |
| :--- | :---: | :---: | :--- | :--- |
| `E-MEM-ZONE-A-HEAP` | Error | `P4` | Unbounded heap type (`Vec`, `Map`, `Text`, `Box`, `CowArc`) in Zone A `core_m0` | Replace with `BoundedVec<T, N>`, `BoundedMap<K, V, N>`, `Str<N>`, `BoundedBytes<N>` |
| `E-MEM-STACK-BOUND` | Error | `P4` / `P8` | $\mathrm{stack\_upper}(e) > \min(\text{max\_step\_stack\_bytes}, \lfloor \text{thread\_stack} / 4 \rfloor)$ | Prints heaviest call path + top-3 locals; hoist to `StepScratch` or use `step_mode = "in_place"` |
| `E-MEM-ZONE-A-RECURSION` | Error | `P4` / `P8` | Direct or mutual call-graph cycle in Zone A `core_m0` | Rewrite as bounded iteration over fixed-capacity `Bounded*` |
| `E-MEM-ZONE-A-INDIRECT-CALL` | Error | `P4` / `P8` | Indirect call (`dyn`, function pointer, non-inlined closure) in Zone A | Use closed enum dispatch or static monomorphized generics |
| `E-RECURSIVE-TYPE-REQUIRES-ALLOC` | Error | `P1.5` | Inline type-layout cycle through `Bounded*` in Zone A $G_{\text{layout}}$ | Move recursive structure to Zone B (`Box<T>` / `std.mem.Arena<T>`) |
| `E-TYP-ERR-UNION-NON-WIRE` | Error | `P3.0` | Anonymous ACI `! E1 \| E2` used in wire codec, `design` field, `cache_err`, or `extern "c"` | Wrap in nominal `type WireErr = ...` with explicit `#N` tags |
| `E-TYP-HOST-LEAK` | Error | `P3.0` | Raw lifetime, `*const`/`*mut`, `tokio::*`, `impl Future`, or non-C-ABI type crosses Zone C $\leftrightarrow$ B | Convert to closed $\mathcal{T}_{\text{Boundary}}$ / $\mathcal{T}_{\text{C-ABI}}$ type |
| `E-TYP-UNTRUSTED-BYPASS` | Error | `P3.0` | Foreign `extern "c"` / `host_rust` return leaf omits `Untrusted<T>` | Wrap return in `Untrusted<T>` and pass through `TaintGate` |
| `E-SEC-TRANSITIVE-FFI` | Error | `P3.0` | Non-root package declares `extern "..." effect` or `host_rust` | Move native binding to root workspace + `trusted_native.lock` |
| `E-TCB-PANIC-ABORT-HOST` | Error | `P8` | Server `app_host` built with `panic = "abort"` (breaks `gift_host_firewall`) | Set `panic = "unwind"` (exempt only for `IsolatedPool` & `profile = "embedded"`) |
| `E-CFG-CLASS1-VIOLATION` | Error | `P0` | `gift.toml` sets `max_step_stack_bytes > floor(thread_stack_bytes / 4)` | Lower `max_step_stack_bytes` to satisfy Class 1 physical law |
| `W-MEM-STEP-STACK-HIGH` | Warn | `P4` | $\mathrm{stack\_upper}(e) > \text{warn\_step\_stack\_ratio} \cdot B_{\text{eff}}$ (default 75%) | Inspect top-3 locals before hitting hard `E-MEM-STACK-BOUND` |
| `W-MEM-STATE-LARGE` | Warn | `P4` | $\mathrm{Size}(\text{State}) > \text{limits.core\_m0.max\_state\_bytes}$ (default 64 KiB) | Consider `step_mode = "in_place"`, `step_slice`, or partitioning aggregate |

### 4.2 Canonical `gift.toml` Configuration Contract (`APPENDIX_B` Synced)

```toml
[limits.core_m0]
max_state_bytes = 65_536            # Class 2 default warning threshold (no hard brick wall)
max_step_stack_bytes = 16_384       # Class 2 default; clamped by Class 1: <= target.thread_stack_bytes / 4
warn_step_stack_ratio = 0.75        # Emits W-MEM-STEP-STACK-HIGH at 12,288 B
large_local_bytes = 128             # Auto pass-by-reference threshold for internal Zone A helpers

[design.OrderBook]
step_mode = "in_place"              # "double_buf" (default) | "slice" | "in_place"
max_diffs = 64                      # UndoEntry journal capacity for atomic Stage-7 rollback
```

### 4.3 25-Law Supreme Audit Constitution Verification

| Constitutional Pillar | Verification Result |
| :--- | :--- |
| **Laws 1–8 (Syntax, 30 Keywords, Zero-`@`, 7 Constructs)** | **PASS:** Zero new keywords, zero `@` attributes (all capacities in type `Bounded*<..., N>`, all budgets in `gift.toml`), pure design only (zero Rust implementation). |
| **Law 9 (Zero Arbitrary Magic-Number Limits)** | **PASS:** `NonZeroU16` $\to$ `NonZeroU32` auto-widening eliminates the `65_534` ceiling; `max_step_stack_bytes` and `max_state_bytes` live in `gift.toml [limits.core_m0]`, bounded only by the Class 1 physical law `<= thread_stack / 4`. |
| **Laws 12–15 (Wall 2 `{syn, sha2}`, 3-Zone Isolation, Zero-`unsafe` MVS-2A)** | **PASS:** `core_m0`, `Bounded*` (`[const { None }; N]` + SoA `rotate_right`/`rotate_left`), and Wall 2 `stack_bound.rs` are 100% `#![forbid(unsafe_code)]`; Wall 2 remains strictly `{syn, sha2}` with zero solver/I/O. |
| **Laws 20–25 (Financial Exactness, Zero-RCE, Zero-Drift SSOT)** | **PASS:** `Decimal<S>`/`Money<C>`/`Qty<D, S>` erase to unboxed 16B `i128` (+0B) with `I256` single-rounding; `CoreErr` 24B / `StepCtx` 32B / 5-arg ABI / `gift.toml` / Doc 44 diagnostics are 100% zero-drift with M1–M36 SSOT. |
