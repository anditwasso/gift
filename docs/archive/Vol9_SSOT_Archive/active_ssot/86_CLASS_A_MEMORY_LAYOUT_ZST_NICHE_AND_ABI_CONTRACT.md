# 86. Class A Irreversible Lock A23: Memory Layout, ZST Erasure, Niche Optimizations & ABI Stability Contract

**Document ID:** `86_CLASS_A_MEMORY_LAYOUT_ZST_NICHE_AND_ABI_CONTRACT.md`  
**Milestone:** Milestone 41 — Pure Design Only (Zero Rust Implementation)  
**Problem Solved:** **v1.0 Irreversible Class A23** — Memory Layout Commitments vs. Compiler Freedom, Zero-Sized Type (ZST) & Phantom/Capability Erasure, Niche Optimization Guarantees, `repr(c)` Zone C ABI Exactness, and Absolute Wire-Format Decoupling (`GFI1` / `GSP2` / `GFC1`)  
**ADR Lock:** `ADR-107` (Two-Tier `repr(gift)` vs. Zone C `repr(c)` Layout Contract, Inductive Zero-Byte ZST/Phantom/Capability Erasure & `E-FFI-ZST-FORBIDDEN` Boundary Ban, Mandatory v1.0 Zero-Overhead `T?` Niche Floor, and Non-Leakage Theorem Decoupling In-Memory Representation from `GFI1 v2`, `GSP2`, `GFC1 v2`, and `GFCBOR1`)  
**Authoritative Cross-References:**
- `00_SUPREME_AUDIT_CONSTITUTION.md` (Permanent 25-Point Supreme Audit Constitution)
- `23_GOD_TIER_CROSS_BOUNDARY_POLYGLOT_INTEROP.md` (Zone C Host-Adapter Contract, 3-Tier C FFI, `QuarantineGuard`)
- `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` (Frozen 169-Production LL(2) Grammar; Zero `@` Attributes; Zero New Keywords)
- `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (Orthogonal Diagnostic Constitution v2)
- `58_ENGINEERING_DETAIL_PERSISTED_CPS_GSP2_POSTGRES_WIRE_AND_MIGRATION.md` (`GSP2` Durable Checkpoint Ledger & `CpsTenantHeader` MAC)
- `60_ENGINEERING_DETAIL_MVS2A_BORROW_LOWERING_AND_RUST0_CODEGEN.md` (MVS-2A `CowArc` Lowering & Zero-`unsafe` `Rust-0`)
- `66_V1_LOCK_LITERALS_COLLECTIONS_MAPS_BYTES_AND_FORMATTING.md` (`Bounded*` SoA Layout, `NonZeroU16` Length Niche, `GFCBOR1` Canonical Codec)
- `73_V1_LOCK_EVALUATION_ORDER_AND_SIDE_EFFECT_SEQUENCING.md` (Strict Left-to-Right Evaluation & Reverse-LIFO Destruction)
- `75_V1_LOCK_NEVER_TYPE_CONTROL_FLOW_AND_LABELED_LOOPS.md` (First-Class Bottom Type `Never` / $\bot$)
- `79_V1_LOCK_PUBLIC_API_SEMVER_AND_BINARY_COMPAT_CONTRACT.md` (Mechanical `GFI1 v2` SemVer Compatibility Contract)
- `80_V1_LOCK_EXTERN_FFI_SURFACE_AND_PANIC_FIREWALL.md` (Closed `FfiSafe` Type Subset, `derive(FfiSafe)`, Padding Zeroing & Zone C Panic Firewall)

**Constitutional Compliance Locks:**
- **+0 Global Keywords (Law 6):** Strictly within the 30 frozen global reserved words (`repr(gift)` and `repr(c)` are compiler-internal layout disciplines; surface source uses only frozen `derive(FfiSafe)` / `derive(FfiSafe(u8 | u16 | u32 | i32))` in Zone C).
- **+0 `@` Attributes (Law 4):** `TokenKind::At` remains permanently banned (`E-LEX-NO-AT`); neither `@repr(C)` nor `#[repr(C)]` ever appears in `.gift` source.
- **+0 Top-Level Constructs (Law 5):** Strictly within the 7 constructs (`use, type, effect, fn, handle, spec, design`).
- **+0 Wall 2 TCB (Law 12):** `gift-verifier` remains strictly `{syn, sha2}` with **`+0` LOC** and **`+0` crates**; Wall 2's conservative stack-bound upper bound (`<= 16 KiB` in `core_m0`) is strictly monotonic with respect to `repr(gift)` packing and niche shrinking.
- **Naming Constitution (Law 7):** `UpperIdent` (`PascalCase`, no `_`) for 100% of types, capabilities, and phantom markers (`Unit`, `Never`, `TenantCap`, `Dimension`, `Currency`, `NonZeroU8..64`, `NonZeroI8..64`, `FfiSafe`); `LowerIdent` (`snake_case`) for 100% of values, fields, functions, and modules.
- **Cryptographic & Wire Separation (`HC-03` / `HC-09` / `NC-04`):** SHA-256 exclusively inside Wall 2 TCB (`GFI1 v2`, `GFC1 v2`, `trusted_native.lock`); BLAKE3 exclusively outside Wall 2 (`GSP2`, `GFCBOR1`, `gift.lock` v2). Neither hash family ever hashes in-memory `repr(gift)` offsets, sizes, padding bytes, or niche encodings.

---

## 0. Executive Summary: Why Layout & ABI Boundaries Are Irreversible in v1.0

Every systems language eventually pays for ambiguity between **what the programmer may rely on** and **what the compiler may optimize**:
1. **Hyrum's Law on In-Memory Layout:** If a language exposes `offset_of`, `size_of` guarantees on default structs, or raw byte casts (`transmute`), user code and libraries ossify around v1.0 field ordering and padding—permanently blocking future compiler packing, SoA transforms, niche coalescing, and backend swaps (Class B).
2. **Phantom & Capability Tax:** Gift's zero-ceremony security and exactness model relies heavily on compile-time witnesses—Rank-2 `TenantCap<'t>`, `Dimension` and `Currency` markers (`Money<Usd>`, `Qty<Meters>`), `Design<S>` typestate tags, `Unit` (`()`), and `Never` ($\bot$). If these types were not **provably zero-sized** (`size_of == 0`, `align_of == 1`), type-level safety would impose unacceptable memory and register overhead in `core_m0` and hot loops.
3. **Option & Wrapper Bloat:** Gift eliminates `null` in favor of `T?` (`Option<T>`). Without a locked v1.0 niche optimization floor for `Bool`, `Char`, `< 256`-variant enums, `NonZero*`, and non-null `CowArc`/handles, idiomatic `T?` values would double in size due to alignment padding (e.g., `CowArc<T>?` bloating from 8 bytes to 16 bytes).
4. **C FFI ABI Fragility & Zero-Sized Struct UB:** C99 forbids empty structs (`struct {}` is a non-standard extension with `sizeof == 0` in C vs `1` in C++), leaves `enum` underlying integer width implementation-defined, and leaks uninitialized stack secrets through struct padding bytes.
5. **Memory-to-Wire Coupling:** Serializing raw in-memory structs into network frames, proof certificates, or durable checkpoints couples storage stability to CPU architecture, endianness, and compiler version—breaking zero-downtime rolling upgrades and cross-architecture replay.

### Comparative Landscape

| Language / Runtime | Default Struct Layout | ZST / Phantom Erasure | `Option<T>` Niche Guarantees | C FFI ABI & ZST Boundary | Wire / Persistence Decoupling |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **C / C++** | Fixed source order; no reordering; manual padding | `sizeof(struct {}) == 1` in C++ (UB/extension in C); `[[no_unique_address]]` opt-in | None (`std::optional<bool>` is 2 bytes) | Platform-dependent `enum` width; uninitialized padding leaks | Ad-hoc; `memcpy` wire structs notoriously break across arch/versions |
| **Go** | Fixed source order; no field reordering | `struct{}` is 0 bytes (except trailing field padding edge cases) | No sum types; pointers nullable by default | `cgo` marshaling; no C-ABI enum width lock | Reflection-based codecs; runtime struct tags |
| **Rust** | `#[repr(Rust)]` unspecified; allows `unsafe` `transmute` / `offset_of!` | Guaranteed 0 bytes for `()`, `!`, `PhantomData<T>`, unit structs | Guaranteed for `NonNull`, `NonZero*`, `&T`, `bool`, `char`, `fn`; general enum niches unspecified | `#[repr(C)]` + `#[repr(u8..i32)]`; ZST in `extern "C"` is a lint (`improper_ctypes`), not a hard universal error | `serde` decouples wire, but `unsafe` crates frequently cast `repr(C)` structs directly to byte slices |
| **Gift v1.0 Lock A23 (This Spec)** | **`repr(gift)`** compiler-owned (free reordering, niche packing); **zero `transmute`, zero raw pointers, zero `offset_of` in Zone A/B** | **Formal 0-byte / 1-align proof** for `()`, `Never`, `TenantCap`, `Dimension`, `Currency`, unit structs, and `[Zst; N]` | **Irreversible v1.0 Floor:** zero-overhead `T?` for `Bool`, `Char`, `<256`-variant `enum`, `NonZero*`, and non-null `CowArc`/refs/handles | **Zone C `repr(c)` (`derive(FfiSafe)`) only:** exact C99/SysV/Win64 layout, mandatory explicit `enum` width (`u8`/`u16`/`u32`/`i32`), **`0x00` padding zeroing**, hard **`E-FFI-ZST-FORBIDDEN`** | **Non-Leakage Theorem:** `repr(gift)` NEVER leaks into `GFI1 v2`, `GSP2`, `GFC1 v2`, or `GFCBOR1` |

---

## 1. The Two-Tier Layout Contract: Guaranteed v1.0 Commitments vs. Compiler-Reserved Freedom

Gift v1.0 establishes a **hard, irreversible partition** between layout properties that form part of the permanent v1.0 language contract and layout properties permanently reserved to the compiler (`P4` `MemIR` + `P7` Codegen / future Class B backends).

### 1.1 Partition Matrix: Guaranteed Commitments vs. Compiler-Reserved Freedom

| Dimension | **Tier 1: Guaranteed v1.0 Commitments (Irreversible)** | **Tier 2: Compiler-Reserved Layout Freedom (Unspecified / Evolvable)** |
| :--- | :--- | :--- |
| **Fixed-Width Scalars** | Exact size & natural alignment: `I8`/`U8`/`Bool` = `(1, 1)`; `I16`/`U16` = `(2, 2)`; `I32`/`U32`/`F32`/`Char` = `(4, 4)`; `I64`/`U64`/`F64` = `(8, 8)`; `I128`/`U128` = `(16, 8..16)` (target-natural); `Decimal<S>` = fixed 16-byte / 128-bit payload (internal `I256` intermediate math only). | Bit-level canonicalization of quiet `NaN` payloads inside Zone B/C `F32`/`F64` (except at `FfiSafe` / `TotalF64` / `GFCBOR1` boundaries). |
| **Default Aggregate Layout (`repr(gift)`)** | Every valid `repr(gift)` value is memory-safe, properly aligned, and preserves all semantic field values across copies, moves, and `CowArc` clones. | **Full compiler freedom:** field reordering for packing, struct-of-arrays (SoA) lowering (e.g., `BoundedMap`), discriminant placement, tag-payload interleaving, and padding size/contents. |
| **ZST & Phantom Types** | `size_of == 0`, `align_of == 1` for `()`, `Never`, `TenantCap<'t>`, `Dimension`/`Currency` phantoms, unit structs, and `[Zst; N]`. | Register/stack slot elimination strategy and exact dangling aligned address (`NonNull::dangling()`) used for zero-allocation `Vec<Zst>` / slice views. |
| **`T?` Niche Optimizations** | **Zero-overhead `T?` floor** (§3.1): `size_of(T?) == size_of(T)` and `align_of(T?) == align_of(T)` for `Bool`, `Char`, `< 256`-variant `enum`, `NonZero*`, `Bounded*`, `CowArc`-backed types, references, and `opaque FfiHandle`. | Specific invalid bit-pattern chosen for `None` (e.g., `0x02` vs `0xFF` for `Bool?`), multi-level nested `T??` niche packing beyond single-level `T?`, and niche propagation across multi-variant enums with payload niches. |
| **Zone C `repr(c)` (`derive(FfiSafe)`)** | Exact C99 / System V AMD64 / Win64 / AAPCS64 field order, alignment, inter-field padding, tail padding, explicit `enum` width (`u8`/`u16`/`u32`/`i32`), and `0x00` outbound padding zeroing. | Internal temporary stack allocation strategy inside the Zone C trampoline prior to marshaling. |
| **Closure Environments & `PersistedCps` Frames** | Non-escaping closures incur 0 heap allocation; escaping closures capture by MVS-2A value/`CowArc`; `PersistedCps` serializes strictly via `GSP2` (`GFCBOR1`). | In-memory field order of `__gift_env_<blake3_8>`, enum-dispatch layout for closed-world HOFs, and active RAM stack-frame layout of `PersistedCps<S>`. |
| **Core `core_m0` Stack Bound** | Conservative static upper bound in `Pass 4.6` / Wall 2 (`<= 16 KiB` default) is **sound**: actual runtime frame size under `repr(gift)` is guaranteed $\le$ the Wall 2 worst-case `repr(C)`-equivalent upper bound. | Actual tight stack frame size achieved after `repr(gift)` field reordering, niche packing, and backend register allocation. |
| **Wire & Proof Formats** | `GFI1 v2`, `GSP2`, `GFC1 v2`, and `GFCBOR1` are 100% deterministic, canonical, and **invariant** under all Tier 2 `repr(gift)` layout changes. | Internal compiler IR node IDs, struct packing heuristics, and LLVM/Cranelift/Wasm codegen backend selection. |

### 1.2 Default `repr(gift)`: Compiler Ownership & Source-Level Layout Blindness

Every Gift record, tuple, tagged sum (`enum`), `design` state payload, and generic specialization defaults to **`repr(gift)`**.

1. **Compiler Reordering & Packing Freedom:**
   Given a `repr(gift)` record:
   ```gift
   type AuditEvent = {
     is_retry: Bool,
     event_id: U64,
     severity: U8,
     tenant: TenantCap<'t>,
     amount: Decimal<2>,
     note: Str?,
   }
   ```
   Under `repr(gift)`, the compiler (`P4` `MemIR` / `P7` Codegen) is explicitly permitted—and expected—to:
   - **Erase** `tenant: TenantCap<'t>` completely (0 bytes, 0 register slots).
   - **Apply niche optimization** to `note: Str?` (zero-overhead `CowArc<str>` null-pointer niche).
   - **Reorder fields** by descending alignment (`amount` (16B) $\to$ `note` (16B) $\to$ `event_id` (8B) $\to$ `is_retry` (1B) $\to$ `severity` (1B) + 6B tail pad) to minimize struct size from naive 56+ bytes down to 48 bytes.
   - **Change this layout** between Gift v1.0, v1.1, and v2.0 (or across optimization levels `-O0` vs `-O3`, or across Class B backends) without notice and without constituting a breaking change.

2. **Absolute Source-Level Layout Blindness (Zone A & Zone B):**
   Gift enforces layout blindness by construction rather than by convention:
   - **No Raw Byte Transmutes:** `transmute`, `bit_cast`, `as *const u8`, `as *mut u8`, `union` type-punning, and raw pointer casts **do not exist** in Gift syntax (`P0.5`) or `std.core`. Attempting to smuggle unchecked memory reinterpretation via foreign Rust wrappers into Zone A/B is statically rejected by `E-TYP-HOST-LEAK` / `E-ZON-FFI-IN-ZONE-A` / `E-ZON-FFI-IN-ZONE-B` and Wall 2 `#![forbid(unsafe_code)]`.
   - **No Field-Offset Introspection on `repr(gift)`:** Gift provides **no** `offset_of(T, field)` operator on `repr(gift)` types (`E-LAY-NO-OFFSET-OF-GIFT`). Field offsets are meaningful **only** on Zone C `repr(c)` (`derive(FfiSafe)`) types via generated C headers (`gift bindgen --c-header`).
   - **No Unstable `size_of` / `align_of` Assumptions in `const` or `spec`:** Zone A/B source code cannot branch on `size_of<T>()` of a `repr(gift)` type in `const let` or `spec` predicates (`E-LAY-NON-PORTABLE-SIZEOF`), preventing Hyrum's Law ossification and preserving 100% cross-architecture determinism (Tier 2 DST & `GFC1 v2` proof portability). Only `FfiSafe` types have target-defined C-ABI `size_of` / `align_of` exported at the Zone C bindgen boundary.
   - **Explicit Byte Conversion Only:** Converting any Gift value to or from bytes uses **explicit canonical codecs** (`std.codec.gfcbor1`, `U32.to_le_bytes()`, `U32.from_be_bytes()`, `Decimal<S>.to_canonical_bytes()`), never memory dumps.

### 1.3 Zone C `repr(c)` (`derive(FfiSafe)`): Exact C99 / SysV / Win64 ABI Contract

When interoperating with C libraries (`extern "c" effect`, `Doc 80`), Gift switches from compiler-owned `repr(gift)` to the deterministic, platform-ABI-locked **`repr(c)`** discipline—strictly gated to **Zone C** (`app_host`).

#### Surface Syntax (Zero `@`, Zero New Keywords)
- **C-ABI Flat Struct:**
  ```gift
  type PacketHdr = {
    version: U16,
    flags: U16,
    payload_len: U32,
    timestamp_ns: I64,
  } derive(FfiSafe)
  ```
- **C-ABI Explicit-Width Enum:**
  In C99, the underlying integer type of an `enum` is implementation-defined (`char`, `int`, `unsigned int`, etc.), making bare C enums an ABI hazard. Therefore, any Gift sum type deriving `FfiSafe` **MUST**:
  1. Be **fieldless** (unit variants only — tagged unions with payloads are rejected at `extern "c"` with `E-FFI-NON-FLAT-RECORD`), and
  2. Declare an **explicit fixed-width integer tag** from the closed set **`{U8, U16, U32, I32}`** (`u8` / `u16` / `u32` / `i32` in lowered Rust/C) with explicit or deterministic sequential discriminants:
  ```gift
  type CompressionAlg =
    | None = 0
    | Zstd = 1
    | Lz4 = 2
    derive(FfiSafe(U32))
  ```
  Omitting the integer width on an `FfiSafe` enum is statically rejected with **`E-FFI-ENUM-TAG-MISSING`**; choosing an unsupported width (e.g., `U64` on 32-bit C targets or `USize`) or out-of-range discriminant is rejected with **`E-FFI-ENUM-TAG-INVALID`**.

#### Exact C99 / System V AMD64 / Win64 / AAPCS64 Layout Algorithm
For any flat record $R = \{ f_1 : \tau_1, \dots, f_k : \tau_k \}$ with `derive(FfiSafe)` ($k \ge 1$, every $\tau_i \in \text{FfiSafe}_C^{\text{val}}$, non-ZST):

1. **Preserve Source Field Order:** Fields are laid out strictly in declared lexical order $f_1, f_2, \dots, f_k$. Reordering and niche packing are **disabled**.
2. **Exact Offset & Padding Calculation:**
   Let $\text{align\_up}(x, a) = \lceil x / a \rceil \cdot a$. Starting with $\text{off}_0 = 0$ and $A_0 = 1$:
   - For each field $i = 1 \dots k$ with C-ABI $(s_i, a_i) = \text{CLayout}(\tau_i)$:
     $$\text{offset}(f_i) = \text{align\_up}(\text{off}_{i-1}, a_i)$$
     $$\text{pad}_i = \text{offset}(f_i) - \text{off}_{i-1}$$
     $$\text{off}_i = \text{offset}(f_i) + s_i, \qquad A_i = \max(A_{i-1}, a_i)$$
   - Final struct alignment and size (including trailing tail padding):
     $$\text{align\_of}_C(R) = A_k, \qquad \text{size\_of}_C(R) = \text{align\_up}(\text{off}_k, A_k)$$
     $$\text{tail\_pad}(R) = \text{size\_of}_C(R) - \text{off}_k$$
3. **Target ABI Conformance:**
   - **System V AMD64 ABI (`x86_64-unknown-linux-gnu/musl`, `x86_64-apple-darwin`):** Standard natural alignment for all `FfiSafe` scalars (`1, 2, 4, 8`).
   - **Microsoft x64 / Win64 (`x86_64-pc-windows-msvc`):** Natural alignment (`1, 2, 4, 8`); structs of size 1, 2, 4, or 8 bytes passed in registers, larger structs passed by hidden pointer per Win64 calling convention.
   - **AAPCS64 (`aarch64-unknown-linux-gnu/musl`, `aarch64-apple-darwin`):** Natural alignment (`1, 2, 4, 8`) with HFA (Homogeneous Floating-Point Aggregate) rules handled transparently by `extern "C"` lowering.
4. **C-ABI Enum Layout & Ingress Bit-Pattern Validation:**
   - A `derive(FfiSafe(W))` enum with $W \in \{\text{U8}, \text{U16}, \text{U32}, \text{I32}\}$ has exact `size_of == size_of(W)` and `align_of == align_of(W)`, lowering in Zone C Rust to `#[repr(u8 | u16 | u32 | i32)]` and in C headers to `typedef uint8_t / uint16_t / uint32_t / int32_t <Name>;` plus named `enum` constants.
   - **Zero UB on Foreign Ingress:** The Zone C 4-stage trampoline (`Doc 80 §3`) **never** transmutes a raw C integer directly into a Gift enum. It receives the raw integer $W$, checks membership in the closed set of declared discriminants, and maps any unknown integer to deterministic **`Fail(FfiErr.InvalidEnumTag)`** (or `Halt(ForeignPanic)` in strict invariant mode).
5. **Mandatory `0x00` Outbound Padding Zeroing:**
   Before passing any `repr(c)` struct outbound to C, the Zone C trampoline initializes the ABI buffer to all-zero (`0x00`) before writing each field, guaranteeing that $\text{pad}_i$ and $\text{tail\_pad}(R)$ contain strictly `0x00` and never leak uninitialized stack memory or prior adjacent secrets across the FFI boundary.
6. **Compile-Time C Header Verification (`gift bindgen --c-header`):**
   Every exported `FfiSafe` record and enum emits C11/C23 `_Static_assert` guards for `sizeof(T)`, `_Alignof(T)`, and `offsetof(T, field)` for every field, failing the C build immediately if any C compiler flag (e.g., `-fpack-struct`) violates the ABI contract.
7. **Strict Zone C Confinement:**
   Declaring `derive(FfiSafe)` inside a Zone A (`core_m0`) module is statically rejected with **`E-LAY-REPR-C-OUTSIDE-ZONEC`** (Zone A has zero FFI; `repr(c)` is solely a Zone C boundary contract, though Zone B/C DTO projection functions may convert between `repr(gift)` domain types and Zone C `FfiSafe` boundary records).

---

## 2. Zero-Sized Types (ZST) & Phantom / Capability Erasure Contract

Gift's type system relies on compile-time proof witnesses, capability brands, and unit-of-measure phantoms that must carry **zero runtime footprint**. Gift v1.0 locks an **irreversible zero-byte erasure proof** for all ZSTs.

### 2.1 Inductive ZST Judgment ($\vdash \text{Zst}(\tau)$) & Zero-Byte Erasure Theorem

We define the compile-time layout judgment $\vdash \text{Layout}(\tau) = (s, a)$ (size in bytes $s \in \mathbb{N}$, alignment $a \in \{1, 2, 4, 8, 16\}$) and the Zero-Sized Type predicate $\text{Zst}(\tau) \iff \vdash \text{Layout}(\tau) = (0, 1)$.

#### Primitive & Built-In ZST Axioms

$$\frac{}{\vdash \text{Layout}(\texttt{()}) = (0, 1)} \quad \text{[\textsc{Zst-Unit}]} \qquad \frac{}{\vdash \text{Layout}(\texttt{Never}) = (0, 1)} \quad \text{[\textsc{Zst-Never}]}$$

$$\frac{}{\vdash \text{Layout}(\texttt{TenantCap<'t>}) = (0, 1)} \quad \text{[\textsc{Zst-TenantCap}]} \qquad \frac{D : \text{Dimension} \lor C : \text{Currency}}{\vdash \text{Layout}(\text{Phantom}\langle D \mid C \rangle) = (0, 1)} \quad \text{[\textsc{Zst-Phantom}]}$$

#### Inductive Composite ZST Rules (`repr(gift)`)

$$\frac{\text{type } U = \{\} \quad (\text{unit struct / empty record})}{\vdash \text{Layout}(U) = (0, 1)} \quad \text{[\textsc{Zst-UnitStruct}]}$$

$$\frac{\text{type } R = \{ f_1 : \tau_1, \dots, f_k : \tau_k \} \quad (\text{repr(gift)}) \quad \forall i \in 1..k.\ \vdash \text{Layout}(\tau_i) = (0, 1)}{\vdash \text{Layout}(R) = (0, 1)} \quad \text{[\textsc{Zst-AllZstRecord}]}$$

$$\frac{\text{type } E = |\ C_1(\tau_1) \quad (\text{single-variant enum}) \quad \vdash \text{Layout}(\tau_1) = (0, 1)}{\vdash \text{Layout}(E) = (0, 1)} \quad \text{[\textsc{Zst-SingleVariant}]}$$

$$\frac{\vdash \text{Layout}(\tau) = (0, 1) \quad N \in \mathbb{N}}{\vdash \text{Layout}([\tau; N]) = (0, 1)} \quad \text{[\textsc{Zst-Array}]}$$

$$\frac{\text{type } R = \{ f_1 : \tau_1, \dots, f_k : \tau_k \} \quad \vdash \text{Layout}(\tau_j) = (0, 1)}{\text{Layout}(R) = \text{Layout}(R \setminus \{f_j\})} \quad \text{[\textsc{Zst-FieldErasure}]}$$

#### Theorem 1 (Zero-Byte Phantom & Capability Erasure)
*In any well-typed `repr(gift)` program across Zones A, B, and C:*
1. `()`, `Never`, `TenantCap<'t>`, `Dimension` / `Currency` phantom markers (including the type parameters of `Money<C>` and `Qty<D>`), `Design<S>` typestate state-witness markers, and unit structs (`type Marker = {}`) satisfy **`size_of == 0` and `align_of == 1`**.
2. Adding any number of ZST fields to a `repr(gift)` record, tuple, or single-variant enum leaves `size_of` and `align_of` **strictly invariant** (`+0` bytes, `+0` alignment increase).
3. During `P4` `MemIR` lowering, every ZST storage location, parameter slot, return slot, and field projection is **erased to a compile-time proof token**, emitting **0 stack bytes, 0 heap allocations, 0 register pressure, and 0 memory loads/stores**.

*Proof Sketch:* By structural induction on the type derivation using `[\textsc{Zst-Unit}]` through `[\textsc{Zst-FieldErasure}]`. Because `repr(gift)` forbids `offset_of`, pointer arithmetic, and raw transmutes, no valid Gift expression can observe a memory address of a ZST value. Lowering to `Rust-0` maps `()` to `()`, `Never` to `!`/uninhabited enum, `TenantCap<'t>` and `Dimension`/`Currency` phantoms to `core::marker::PhantomData<...>`, and unit structs to zero-field Rust structs—all guaranteed `(0, 1)` by Rust's layout model and verified by `P4` `MemIR` erasure prior to `P7` emission. $\blacksquare$

### 2.2 Concrete Type-by-Type ZST Erasure Table

| Gift Construct | Example | Runtime `size_of` | Runtime `align_of` | Runtime Representation & Erasure Guarantee |
| :--- | :--- | :---: | :---: | :--- |
| **Unit** | `()` | `0` | `1` | Completely erased; unit-returning `fn` uses void ABI in `Rust-0`. |
| **Bottom Type** | `Never` | `0` | `1` | Uninhabited (`0` inhabitants); any record/tuple containing `Never` is itself uninhabited and unreachable after construction; `Never?` is 1-inhabitant ZST (`None` only $\implies$ `size_of(Never?) == 0` under `repr(gift)`!). |
| **Tenant Capability** | `TenantCap<'t>` | `0` | `1` | Rank-2 compile-time brand (`PhantomData<fn(&'t ()) -> &'t ()>`); 0 runtime bytes; tenant ID lives solely in the boundary `Session` / `CpsTenantHeader` MAC, never duplicated per branded query/value. |
| **Dimensional / Currency Phantoms** | `Dimension`, `Currency` in `Qty<Meters>`, `Money<Usd>` | `0` | `1` | `Money<Usd>` has identical layout to its underlying `Decimal<2>` (16 bytes); `Qty<Meters>` has identical layout to its scalar; 0 bytes for unit/currency tags. |
| **Unit Structs** | `type Ready = {}` | `0` | `1` | 0 bytes in structs, tuples, and enums; typestate tags in `Design<S>` carry 0 runtime bytes (state discriminant exists only when dynamically erased to `Design<*>` or `Design<S1 \| S2>`). |
| **Fixed ZST Array** | `[Marker; 1024]` | `0` | `1` | 0 stack bytes; length `1024` is a compile-time constant. |
| **Dynamic ZST Collection** | `Vec<Marker>`, `BoundedVec<Marker, 64>` | `Vec`: ptr+len+cap (or `0` heap bytes); `BoundedVec`: `2` bytes (`NonZeroU16` len) | `Vec`: `8`; `BoundedVec`: `2` | **0 heap bytes allocated** for `Vec<Zst>` (uses aligned dangling pointer, tracks logical `len` only); `BoundedVec<Zst, N>` stores only `len_plus_one: NonZeroU16` (2 bytes total regardless of `N`!). |

### 2.3 Exact Semantics of `[Zst; N]` and Side-Effect Preservation

1. **Array Storage & Indexing (`[Zst; N]`):**
   - `size_of([Zst; N]) == 0` and `align_of([Zst; N]) == 1` for every $N \ge 0$.
   - Indexing `arr[i]` STILL performs the mandatory bounds check `0 <= i < N` (statically discharged by `QF_LIA` in Zone A or checked at runtime in Zone B), then yields the unique ZST value without issuing any memory load instruction.
   - Iterating `for x in arr` executes the loop body exactly $N$ times (preserving side effects and fuel accounting in `gift-vm` / `core_m0`).
2. **Strict Preservation of Evaluation Order (`Doc 73` Lock A9):**
   - ZST erasure eliminates **storage and data movement**, NEVER **evaluation or control flow**.
   - In `let _ = (side_effect_1(), side_effect_2())`, both sub-expressions evaluate strictly left-to-right even though both produce `()` (`0` bytes).
   - If a ZST wrapper carries an `on_err` / `defer` cleanup scope (or linear/affine consumption obligation like an empty `OneShotLease` token), the obligation is enforced strictly at compile time and reverse-LIFO cleanup runs at the exact lexical scope exit.
3. **Uninhabited `Never` Propagation:**
   - Any record containing a `Never` field (e.g., `type Impossible = { x: U64, n: Never }`) is statically uninhabited (`inhabitants == 0`).
   - In a tagged sum `type OutcomeOkOnly<T> = | Ok(T) | Err(Never)`, the compiler is guaranteed to **eliminate the `Err(Never)` variant's discriminant**, collapsing `OutcomeOkOnly<T>` to the exact same `size_of` and `align_of` as `T` (zero tag overhead!).

### 2.4 ZST Prohibition at the C FFI Boundary (`E-FFI-ZST-FORBIDDEN`)

C99/SysV/Win64 has **no portable zero-sized object model**:
- ISO C99 §6.7.2.1 forbids empty `struct {}` (GCC permits it as a non-standard extension with `sizeof == 0`, whereas C++ defines `sizeof == 1` — causing catastrophic ABI mismatch when C and C++ headers meet).
- ISO C99 forbids zero-length arrays `T[0]` inside structs, and C pointer arithmetic on a 0-byte element divides by zero or produces aliased addresses (`&arr[0] == &arr[1]`).

Therefore, Gift v1.0 locks the hard compile-time rule **`E-FFI-ZST-FORBIDDEN`** at `P1.5` / `P3.0`:

| FFI Position (`extern "c" effect` or `derive(FfiSafe)`) | ZST Construct | Verdict | Diagnostic Code |
| :--- | :--- | :---: | :--- |
| **Return type of `extern "c" fn`** | `()` (`Unit`) **only** | **ALLOWED** (lowers to C `void`) | — |
| **Parameter of `extern "c" fn`** | `()`, `Never`, `TenantCap`, `Dimension`, unit struct | **REJECTED** | **`E-FFI-ZST-FORBIDDEN`** |
| **Field inside `derive(FfiSafe)` struct** | Any ZST (`()`, `TenantCap`, `Dimension`, unit struct, `[Zst; N]`) | **REJECTED** | **`E-FFI-ZST-FORBIDDEN`** |
| **Empty `derive(FfiSafe)` struct** | `type Empty = {} derive(FfiSafe)` | **REJECTED** | **`E-FFI-ZST-FORBIDDEN`** (also `E-FFI-NON-FLAT-RECORD`) |
| **Zero-length byte array in `FfiSafe`** | `[U8; 0]` | **REJECTED** | **`E-FFI-ZST-FORBIDDEN`** |
| **ZST array / slice / pointer view across C FFI** | `[Zst; N]` ($N \ge 0$), slice/pointer to ZST | **REJECTED** | **`E-FFI-ZST-FORBIDDEN`** |
| **Return type `Never` on `extern "c" fn`** | `fn abort_native() -> Never` | **REJECTED** (C `noreturn` functions cannot be caught by the Zone C panic firewall; violates Outcome Lattice) | **`E-FFI-ZST-FORBIDDEN`** |

**Rule Summary:**
$$\frac{\tau \text{ appears in } \text{derive(FfiSafe)} \text{ or } \text{extern "c" param/ptr/array} \quad \vdash \text{Zst}(\tau)}{\text{REJECT}(\texttt{E-FFI-ZST-FORBIDDEN})} \quad \text{[\textsc{Ffi-NoZst}]}$$

*Note on `host_rust` (`extern "rust" effect`):* Across the typed Zone C $\leftrightarrow$ Zone B `host_rust` seam (`Doc 80 §2`), Rust natively supports ZSTs (`()`, `PhantomData`). However, `TenantCap<'t>` remains banned from escaping its Rank-2 `'t` scope (`E-EFF-TENANT-BRAND-MISMATCH`), and `extern "c"` unconditionally enforces `E-FFI-ZST-FORBIDDEN`.

---

## 3. Niche Optimization Guarantees & Static Stack-Bound Compatibility

In Gift, optionality is first-class (`T?`, with `??` coalescing and zero `null`/`nil` keyword). To guarantee that safe optional types and wrapper types incur **zero memory penalty** in systems and high-throughput backend workloads, Gift v1.0 locks an **irreversible Niche Optimization Floor**.

### 3.1 Guaranteed Zero-Overhead `T?` Niche Floor (v1.0 Commitment)

Define the niche count $\mathcal{N}(\tau) \in \mathbb{N}$ as the number of bit patterns of size $\text{size\_of}(\tau)$ that are **statically invalid** for every well-formed value of type $\tau$. Whenever $\mathcal{N}(\tau) \ge 1$ for any type in the **Guaranteed v1.0 Niche Set** below, the compiler **MUST** encode `T?` (`Option<T>`) with **zero size increase and zero alignment increase**:

$$\forall \tau \in \mathcal{G}_{\text{Niche}}:\quad \text{size\_of}(\tau\texttt{?}) = \text{size\_of}(\tau) \;\land\; \text{align\_of}(\tau\texttt{?}) = \text{align\_of}(\tau)$$

| Category in $\mathcal{G}_{\text{Niche}}$ | Exact Gift Types | Valid Bit Patterns | Available Niches $\mathcal{N}(\tau)$ | `size_of(T)` | Guaranteed `size_of(T?)` | Savings vs. Naive Tagged Union |
| :--- | :--- | :--- | :---: | :---: | :---: | :--- |
| **1. Boolean** | `Bool` | `{0x00, 0x01}` | `254` (`0x02..=0xFF`) | `1 B` | **`1 B`** | **-50%** (avoids `2 B`) |
| **2. Unicode Scalar** | `Char` | `0x0000..=0xD7FF`, `0xE000..=0x10FFFF` | `> 4.29 × 10⁹` (surrogates & `> 0x10FFFF`) | `4 B` | **`4 B`** | **-50%** (avoids `8 B`) |
| **3. Small Enums (`< 256` variants)** | Any `repr(gift)` `enum` (fieldless **or** payload-bearing) with $1 \le V \le 255$ inhabited variants | Discriminant tags `0..V` (1-byte tag) | $256 - V \ge 1$ unused tag bytes | `S` (1B tag + payload) | **`S`** (exact same size!) | **Saves 1–8 B** (eliminates outer tag + alignment pad) |
| **4. Non-Zero Integers** | `NonZeroU8`, `NonZeroU16`, `NonZeroU32`, `NonZeroU64`, `NonZeroI8`, `NonZeroI16`, `NonZeroI32`, `NonZeroI64` | All bit patterns except `0` | `1` (`0x00...00`) | `1 / 2 / 4 / 8 B` | **`1 / 2 / 4 / 8 B`** | **-50%** (avoids `2 / 4 / 8 / 16 B`) |
| **5. `Bounded*` Zone A Collections** | `BoundedVec<T, N>`, `BoundedStr<N>`, `BoundedMap<K, V, N>`, `BoundedSet<T, N>` (all store `len_plus_one: NonZeroU16`, `Doc 66`) | `len_plus_one ∈ 1..=65535` | `1` (`len_plus_one == 0`) | `S` | **`S`** (exact same size!) | **Saves 2–8 B** in `core_m0` state |
| **6. Non-Null `CowArc` & Built-In Handles** | `CowArc<T>`, `Str`, `Text`, `Bytes`, `Vec<T>`, `Map<K, V>`, `Set<T>`, internal non-null references, `opaque FfiHandle` (`NonNull<c_void>`), `CasRef` | Non-null aligned pointer (`ptr != 0`) | `1` (`0x0` null pointer) | `8 / 16 / 24 B` | **`8 / 16 / 24 B`** | **Saves 8 B** per optional string/vec/handle |
| **7. Single-Field & Multi-Field `repr(gift)` Records** | Any `repr(gift)` record/tuple containing **at least one** field $\tau_i \in \mathcal{G}_{\text{Niche}}$ (recursively) | Inherits $\mathcal{N}(\tau_i) \ge 1$ from the niche-bearing field | $\ge 1$ | `S` | **`S`** (exact same size!) | **Saves 1–8 B** across entire domain records |

### 3.2 Explicit Boundaries of the Niche Guarantee (What Is NOT Guaranteed)

To prevent over-promising and preserve compiler freedom:
1. **`enum` with $\ge 256$ variants (`V >= 256`):** Requires a 2-byte (`u16`) discriminant; niche optimization for `T?` is **permitted** (and typically applied by `P7` Rust lowering since `u16` has $65{,}536 - V$ unused values), but only the `$V < 256$` single-byte discriminant niche is locked as an irreversible v1.0 guarantee.
2. **Double/Nested Optionals (`T??`):**
   - When $\mathcal{N}(\tau) \ge 2$ (e.g., `Bool??`, `Char??`, `enum` with $\le 254$ variants), the compiler *may* pack both levels into the same size (`1 B`, `4 B`, `S`), but **only single-level `T?`** is guaranteed by v1.0.
   - When $\mathcal{N}(\tau) = 1$ (e.g., `NonZeroU64??` or `CowArc<T>??`), the inner `?` consumes the sole niche (`0x0`), so the outer `?` MUST allocate an additional discriminant byte (+ alignment padding).
3. **`repr(c)` Structs Containing Niche Fields:**
   - Inside a `derive(FfiSafe)` (`repr(c)`) struct, **no niche sharing across fields** occurs; `T?` itself is not an `FfiSafe_C` type (`Doc 80 §2`, except via explicit nullable `opaque FfiHandle` return mapping to `Fail(FfiErr.NullReturn)`).
   - However, wrapping a `repr(c)` struct *outside* the C boundary in Gift (`PacketHdr?` where `PacketHdr` contains a `Bool` or `FfiSafe(U32)` enum) MAY still benefit from the niche in `repr(gift)` RAM without affecting `PacketHdr`'s C-ABI layout.
4. **Opaque Niche Bit-Patterns:**
   - Source code **never** observes *which* invalid bit pattern represents `None` (e.g., `0x02` vs `0xFF` for `Bool?`). Only the size/alignment equality `size_of(T?) == size_of(T)` is guaranteed.

### 3.3 Monotonic Compatibility with `core_m0` Static Stack-Bound Proof (`Pass 4.6` / Wall 2)

In Zone A (`core_m0`), `gift-memir` (Pass 4.6) and Wall 2 `gift-verifier` prove that every `step()` call DAG stays within `MAX_STEP_STACK_BYTES = 16_384` (configurable via `gift.toml [limits.stack]`, Law 9).
- **Sound Conservative Upper Bound:** Wall 2 computes a deliberately conservative `SizeAlign` upper bound using worst-case `repr(C)` field order and **non-niche** enum sizing (`size_upper(T?) = size_upper(T) + align_upper(T)`).
- **Monotonicity Lemma:** Because every `repr(gift)` field reordering and every niche optimization in §3.1 **strictly decreases or preserves** actual byte size ($\text{size\_actual}(\tau) \le \text{size\_upper}(\tau)$) while never increasing alignment ($\text{align\_actual}(\tau) \le \text{align\_upper}(\tau)$), **no future `repr(gift)` layout change or niche upgrade can ever invalidate a Wall 2 stack-bound proof or trigger a runtime stack overflow.**

---

## 4. Absolute In-Memory vs. Wire Decoupling (`GFI1` / `GSP2` / `GFC1` / `GFCBOR1`)

Gift enforces a **mathematical air-gap** between in-memory execution layout (`repr(gift)`) and all externalized binary representations (interface files, durable workflow checkpoints, formal proof certificates, and serialized data).

### 4.1 Theorem 2 (In-Memory Layout Non-Leakage Theorem)

*Let $\mathcal{L}_1$ and $\mathcal{L}_2$ be any two valid implementations of the `repr(gift)` layout engine (differing in field ordering, padding bytes, niche bit-pattern selection, target pointer width 32-bit vs. 64-bit, or target endianness little vs. big). For any well-typed Gift program $P$ and deterministic execution trace $\tau$:*

1. **`GFI1 v2` Invariance:** $\text{EmitGFI1}(P, \mathcal{L}_1) =_{\text{bit}} \text{EmitGFI1}(P, \mathcal{L}_2)$ — all four interface SHA-256 hashes (`type_effect_hash`, `zone_seam_hash`, `memir_contract_hash`, `spec_summary_hash`) and `core_m0_surface_hash` are **bit-for-bit identical**.
2. **`GSP2` Cross-Version & Cross-Arch Resumability:** $\text{EncodeGSP2}(\sigma, \mathcal{L}_1) =_{\text{bit}} \text{EncodeGSP2}(\sigma, \mathcal{L}_2)$ — any `PersistedCps<S>` checkpoint written under $\mathcal{L}_1$ (e.g., x86-64 Gift v1.0.0) decodes and resumes with **identical observable behavior** under $\mathcal{L}_2$ (e.g., ARM64 Gift v1.5.0).
3. **`GFC1 v2` Proof Portability:** $\text{EmitGFC1}(P, \mathcal{L}_1) =_{\text{bit}} \text{EmitGFC1}(P, \mathcal{L}_2)$ — Wall 2 `gift-verifier` accepts or rejects proof certificates purely on logical/AST structure, completely independent of memory layout.
4. **`GFCBOR1` Canonical Wire Determinism:** $\text{EncodeGFCBOR1}(v, \mathcal{L}_1) =_{\text{bit}} \text{EncodeGFCBOR1}(v, \mathcal{L}_2)$ — canonical RFC 8949 §4.2 CDE bytes never expose padding, niches, pointer addresses, or host endianness.

### 4.2 Per-Wire-Format Decoupling Contract

| Wire Format | Magic & Hash Family | What It Encodes (Canonical Semantic Projection) | What Is Strictly Excluded (`repr(gift)` Isolation) | Interaction with `repr(c)` (`FfiSafe`) |
| :--- | :--- | :--- | :--- | :--- |
| **`GFI1 v2`** (`.gift_iface` Module Interface & SemVer) | `b"GFI1"` / **SHA-256** (Wall 2 TCB) | Sorted canonical UTF-8 names of public types, fields, variants, explicit `#N` wire tags, effect signatures, `spec` summaries, and `0x0005 SCHEMA_WIRE_MANIFEST`. | Zero `repr(gift)` field offsets, zero `size_of`/`align_of`, zero niche assignments, zero `CowArc`/SoA internal layout decisions. | **Explicitly records `FfiSafe` marker, lexical field order, and C-enum tag width (`U8..I32`)** in `zone_seam_hash` so reordering a `repr(c)` field triggers `MAJOR` / **`E-SEMVER-FFI-ABI-BREAK`** (`Doc 79`). |
| **`GSP2`** (`PersistedCps<S>` Durable Workflow Ledger) | `b"GSP2"` / **BLAKE3** (`CpsTenantHeader` MAC) | Canonical state-machine PC (`suspend_point_id`), live logical variable bindings encoded as **`GFCBOR1`** keyed by stable `#N` field tags, `CompensateStack` descriptors, and tenant MAC. | Zero raw stack-frame dumps, zero CPU registers, zero `repr(gift)` struct bytes, zero `CowArc` pointers or refcounts, zero ZST payload bytes. | `FfiSafe` values cannot live across `PersistedCps` yields unless projected to `GFCBOR1` Gift values; `opaque FfiHandle` is `!Persist` (`E-CPS-NON-PERSIST-LIVE`). |
| **`GFC1 v2`** (`FlexCert` Wall 2 Proof Certificates) | `b"GFC1"` / **SHA-256** (Wall 2 TCB) | Mathematical AST/VC hashes (`ast_fn_sha256`, `vc_sha256`), `Term`/`Atom`/`ProofStep` opcodes (`0x01..0x1F`, `0xFF`), and `QF_LIA`/induction/`0x08 EuclidScale` steps. | Zero concrete memory offsets, zero niche encodings, zero machine-word-size assumptions. | Wall 2 checks `core_m0` & `dist_m2` only (zero `extern`, zero `repr(c)`). |
| **`GFCBOR1`** (Persisted State, `Db` JSONB/CBOR, RPC) | `b"GCB1"` / **BLAKE3** (`schema_fp`) | RFC 8949 §4.2 CDE: integer-keyed CBOR maps (`#N` wire field tags strictly ascending), `T?` as `null` (`0xF6`) vs `[x]`, `Bool` as `0xF4`/`0xF5`, `Decimal<S>` as Tag 4 `[-S, mantissa]`, `Timestamp` as Tag `39901`. | Zero in-memory niche bytes (never writes `0x02` for `Bool?::None`), zero struct padding bytes, zero ZST bytes (phantoms omitted canonically), zero host endianness (CBOR is big-endian network order). | Distinct from C FFI: `GFCBOR1` is for persistence/network/Zone B$\leftrightarrow$C `host_rust`; `repr(c)` is strictly for in-process synchronous C ABI calls. |

### 4.3 Concrete Wire Decoupling Example: `T?` & ZSTs on the Wire

Consider the `AuditEvent` record from §1.2:
- **In RAM (`repr(gift)` on x86-64):** `48 bytes`, reordered fields, `tenant: TenantCap<'t>` erased to `0 B`, `note: Str?` uses null-pointer niche (`16 B`), `is_retry: Bool` is `0x00`/`0x01`, 6 bytes of unspecified alignment padding.
- **In `GFCBOR1` / `GSP2`:** Encoded strictly as a canonical CBOR map keyed by ascending `#N` wire tags:
  - `#1` (`is_retry`): CBOR `0xF4` (`false`) or `0xF5` (`true`)
  - `#2` (`event_id`): shortest-form CBOR unsigned int
  - `#3` (`severity`): shortest-form CBOR unsigned int
  - *(ZST `tenant: TenantCap<'t>` is NOT serialized into the record body — tenant identity is authenticated in the outer `CpsTenantHeader` MAC / RLS session)*
  - `#4` (`amount`): CBOR Tag 4 `[-2, mantissa]`
  - `#5` (`note`): CBOR `0xF6` (`null`) when `None`, or `[utf8_text]` when `Some(s)`
- **Result:** Zero padding bytes ever touch the wire; zero niche bytes ever touch the wire; reordering fields in `repr(gift)` changes **0 bits** of `GFI1 v2`, `GSP2`, `GFC1 v2`, or `GFCBOR1`.

---

## 5. Diagnostic Catalog (Aligned with `Doc 44` Constitution v2)

All layout, ZST, niche, and ABI violations are statically rejected at compile time with deterministic, actionable `gift.diag.v1` diagnostics:

| Diagnostic Code | Pass | `spec_immutable` | Trigger Condition | Actionable Fix / Hint |
| :--- | :---: | :---: | :--- | :--- |
| **`E-FFI-ZST-FORBIDDEN`** | `P1.5` / `P3.0` | `true` | Any ZST (`()`, `Never`, `TenantCap`, `Dimension`, `Currency`, unit struct, `[Zst; N]`, `[U8; 0]`) appears in a `derive(FfiSafe)` struct, an `extern "c"` parameter, an `extern "c"` pointer/slice/array, or `-> Never` on `extern "c"`. | Remove the ZST field from the `FfiSafe` boundary DTO (keep phantoms/capabilities in Zone B domain types), or use `()` only as an `extern "c"` return type (`void`). |
| **`E-FFI-ENUM-TAG-MISSING`** | `P1.5` | `true` | A fieldless sum type specifies `derive(FfiSafe)` without an explicit C-ABI integer tag width. | Specify an explicit fixed width: `derive(FfiSafe(U8))`, `derive(FfiSafe(U16))`, `derive(FfiSafe(U32))`, or `derive(FfiSafe(I32))`. |
| **`E-FFI-ENUM-TAG-INVALID`** | `P1.5` | `true` | `derive(FfiSafe(W))` specifies a width outside `{U8, U16, U32, I32}` or declares a variant discriminant outside the representable range of `W`. | Choose a width in `{U8, U16, U32, I32}` that fits all declared discriminants. |
| **`E-LAY-REPR-C-OUTSIDE-ZONEC`** | `P3.0` | `true` | `derive(FfiSafe)` is declared in a Zone A (`core_m0`) module. | Move C-ABI `FfiSafe` boundary DTOs to a Zone C (`app_host`) module; keep Zone A strictly `repr(gift)` and FFI-free. |
| **`E-LAY-NO-OFFSET-OF-GIFT`** | `P1.5` | `true` | Attempting to query field offsets or raw byte layout of a `repr(gift)` type. | `repr(gift)` layout is compiler-owned; use `std.codec.gfcbor1` or explicit byte-order methods for serialization, or a Zone C `derive(FfiSafe)` DTO for C FFI. |
| **`E-LAY-NON-PORTABLE-SIZEOF`** | `P1.5` / `P3.75` | `true` | Referencing target-dependent `size_of`/`align_of` of a `repr(gift)` type in `const let`, `spec`, or Zone A/B logic. | Remove layout-dependent branching from `const`/`spec` so proofs (`GFC1 v2`) and DST replay (`GFTREC01`) remain 100% portable. |
| **`E-SEMVER-FFI-ABI-BREAK`** | `P3.0` / `gift check --semver` | `true` | Reordering fields, changing field types, or changing the integer tag width `W` of a public `derive(FfiSafe)` record/enum in a `Minor`/`Patch` release. | Bump the package `Major` version or introduce a new `FfiSafe` v2 boundary struct. |

---

## 6. Hostile Edge-Case Verification Matrix

Every edge case below was stress-tested against `Doc 66`, `Doc 73`, `Doc 75`, `Doc 79`, `Doc 80`, and the 25-Point Constitution:

| # | Hostile Edge Case | Expected Static / Runtime Outcome | Governing Rule |
| :---: | :--- | :--- | :--- |
| **1** | `type Bad = { cap: TenantCap<'t>, id: U64 } derive(FfiSafe)` | **Static Error: `E-FFI-ZST-FORBIDDEN`** (ZST capability cannot enter a C-ABI `repr(c)` struct). | §2.4 `[\textsc{Ffi-NoZst}]` |
| **2** | `type Empty = {} derive(FfiSafe)` | **Static Error: `E-FFI-ZST-FORBIDDEN`** (C99 forbids 0-byte structs; prevents C vs C++ `sizeof` 0 vs 1 mismatch). | §2.4 `[\textsc{Ffi-NoZst}]` |
| **3** | `extern "c" effect Lib { fn reset() -> () }` | **PASS** — `()` in `extern "c"` **return position only** lowers to C `void`. | §2.4 Table |
| **4** | `extern "c" effect Lib { fn ping(u: ()) -> U32 }` | **Static Error: `E-FFI-ZST-FORBIDDEN`** (`()` is forbidden in `extern "c"` parameter position). | §2.4 `[\textsc{Ffi-NoZst}]` |
| **5** | `type PadCheck = { a: U8, b: U64 } derive(FfiSafe)` passed outbound to C | Exact C-ABI size = `16 B` (`a` at `0`, `7 B` pad at `1..8`, `b` at `8..16`); Zone C trampoline zeroes bytes `1..8` to `0x00` before C call. | §1.3 (5) |
| **6** | `type Status = \| Ok = 0 \| Err = 1 derive(FfiSafe)` (no width) | **Static Error: `E-FFI-ENUM-TAG-MISSING`** (C `enum` width is platform-ambiguous). | §1.3 / §5 |
| **7** | `Bool?`, `Char?`, `NonZeroU64?`, `CowArc<Order>?`, `BoundedMap<U32, U64, 64>?` | **Guaranteed zero-overhead niche:** `1 B`, `4 B`, `8 B`, `8 B`, and `size_of(BoundedMap)` respectively. | §3.1 Table |
| **8** | `enum Color` with 255 variants wrapped in `Color?` | **Guaranteed zero-overhead niche:** `size_of(Color?) == 1 B` (tag `255` used for `None`). | §3.1 Row 3 |
| **9** | `enum OpCode` with 256 variants wrapped in `OpCode?` | 1-byte tag exhausted; `OpCode?` uses 2-byte discriminant (outside the `< 256` 1-byte niche floor). | §3.2 (1) |
| **10** | `let arr: [Marker; 10_000] = ...; let x = arr[i]` | `size_of(arr) == 0 B`; bounds check `i < 10_000` still runs; 0 memory loads. | §2.3 (1) |
| **11** | `let _ = (log("a"), log("b"))` where `log` returns `()` | Both `log("a")` and `log("b")` execute in strict left-to-right order despite `()` erasure. | §2.3 (2) & `Doc 73` |
| **12** | Compiler v1.1 changes `repr(gift)` field packing heuristic for `AuditEvent` | `GFI1 v2` SHA-256 hashes unchanged (`0` SemVer diff); `GSP2` checkpoints from v1.0 resume cleanly; `GFC1 v2` proofs unchanged. | §4.1 Theorem 2 |
| **13** | C function returns integer `99` for `derive(FfiSafe(U8))` enum with variants `{0, 1, 2}` | Zone C trampoline catches out-of-range tag before constructing enum $\to$ deterministic **`Fail(FfiErr.InvalidEnumTag)`**, 0 UB. | §1.3 (4) |
| **14** | `type ResultOkOnly<T> = \| Ok(T) \| Err(Never)` | `Err(Never)` uninhabited; compiler collapses discriminant $\implies$ `size_of(ResultOkOnly<T>) == size_of(T)`. | §2.3 (3) |

---

## 7. ADR Summary Lock (`ADR-107`)

- **ADR ID:** `ADR-107`
- **Title:** Two-Tier `repr(gift)` vs. Zone C `repr(c)` Layout Contract, Inductive ZST/Phantom Erasure (`E-FFI-ZST-FORBIDDEN`), Mandatory v1.0 Zero-Overhead `T?` Niche Floor, and Non-Leakage Wire Decoupling (`GFI1` / `GSP2` / `GFC1` / `GFCBOR1`)
- **Status:** **LOCKED (Class A — v1.0 Irreversible)**
- **Decision:**
  1. Reserve default `repr(gift)` layout completely to the compiler (free field reordering, packing, SoA transforms, niche selection) and forbid raw transmutes, `offset_of`, and layout-dependent `const`/`spec` branching in Zone A/B.
  2. Confine exact C99/SysV/Win64 `repr(c)` layout strictly to Zone C `derive(FfiSafe)` flat records and explicit-width (`U8`/`U16`/`U32`/`I32`) fieldless enums, with mandatory `0x00` outbound padding zeroing and `gift bindgen --c-header` `_Static_assert` guards.
  3. Guarantee `(size_of == 0, align_of == 1)` erasure for `()`, `Never`, `TenantCap<'t>`, `Dimension`/`Currency` phantoms, unit structs, and `[Zst; N]`, while unconditionally banning ZSTs from C FFI parameters, structs, arrays, and pointers via `E-FFI-ZST-FORBIDDEN` (sole exemption: `()` as C `void` return).
  4. Lock a permanent v1.0 zero-overhead `T?` niche floor for `Bool`, `Char`, `< 256`-variant `enum`, `NonZero*`, `Bounded*`, and non-null `CowArc`/references/handles, monotonically compatible with Wall 2's conservative `16 KiB` `core_m0` stack-bound proof.
  5. Enforce absolute non-leakage between in-memory `repr(gift)` layout and all canonical wire/proof formats (`GFI1 v2`, `GSP2`, `GFC1 v2`, `GFCBOR1`).
- **Rejected Alternatives:**
  - *Exposing `repr(C)` or `offset_of` in Zone A/B:* Rejected — invites Hyrum's Law ossification, breaks future Class B backend/packing improvements, and violates Zone A/B FFI isolation (Law 14).
  - *Allowing ZSTs across `extern "c"` as dummy 1-byte fields:* Rejected — creates silent C vs. C++ ABI drift and contradicts explicit C header fidelity.
  - *Leaving all `T?` niche optimizations unspecified:* Rejected — forces systems developers to abandon idiomatic `T?` for sentinel integers out of fear of 2x memory bloat.

---

## 8. 25-Point Supreme Audit Constitution Compliance Verification

| Law | Constitutional Requirement | Lock A23 Compliance Proof | Status |
| :---: | :--- | :--- | :---: |
| **L1** | Zero-Fear-of-Backend-Complexity | Compiler owns `repr(gift)` packing, niche propagation, ZST erasure, and Zone C padding zeroing; users write zero layout annotations in Zone A/B. | **PASS** |
| **L2** | Pure Design First | Zero Rust implementation code; 100% formal specification and layout/ABI contract. | **PASS** |
| **L3** | Full Rationale Preservation | Rejected alternatives and trade-offs permanently recorded in `ADR-107` (§7). | **PASS** |
| **L4** | Zero-`@` Surface Law | `+0` `@` attributes; `repr(gift)`/`repr(c)` are internal disciplines, surfaced only via frozen `derive(FfiSafe)` in Zone C. | **PASS** |
| **L5** | 7 Irreducible Top-Level Constructs | `+0` new top-level constructs. | **PASS** |
| **L6** | Exact 30 Global Reserved Words | `+0` new global keywords. | **PASS** |
| **L7** | Lexer-Enforced Naming Constitution | `UpperIdent` for all types/markers (`Never`, `TenantCap`, `Dimension`, `NonZeroU8`, `FfiSafe`); `LowerIdent` for all fields/values. | **PASS** |
| **L8** | Clean Operators (`T?` / `??`) | Zero-overhead `T?` niche floor makes null-free `T?` strictly cost-competitive with nullable pointers. | **PASS** |
| **L9** | Zero Arbitrary / Magic Limits | Only Class 1 hardware/C99/IEEE-754/Unicode physical laws are fixed (`< 256` = 1-byte tag, C99 alignment); stack budgets remain configurable in `gift.toml`. | **PASS** |
| **L12** | Dual-Wall & `{syn, sha2}` Wall 2 Hygiene | `+0` Wall 2 LOC, `+0` crates; `repr(gift)` packing/niches are strictly monotonic under Wall 2's conservative stack upper bound. | **PASS** |
| **L14** | 3-Zone / 6-Layer Isolation | `repr(c)` / `derive(FfiSafe)` confined strictly to Zone C (`E-LAY-REPR-C-OUTSIDE-ZONEC`); Zone A/B remain 100% `#![forbid(unsafe_code)]` and layout-blind. | **PASS** |
| **L15** | MVS-2A Zero-Lifetime Ergonomics | Non-null `CowArc<T>` enjoys guaranteed zero-overhead `CowArc<T>?` niche with zero user lifetime annotations. | **PASS** |
| **L16** | First-Class Typestate & CPS Soundness | `Design<S>` state markers erase to 0 bytes; `GSP2` durable CPS checkpoints are 100% decoupled from `repr(gift)` layout. | **PASS** |
| **L18** | Zero-Ceremony Multi-Tenant Capability Flow | `TenantCap<'t>` is formally proven 0 bytes / 1 align — zero runtime cost for Rank-2 tenant isolation. | **PASS** |
| **L20** | Financial & Dimensional Exactness | `Currency` and `Dimension` phantoms erase to 0 bytes; `Money<Usd>` has zero overhead over `Decimal<2>`. | **PASS** |
| **L21** | Zero-Downtime Rolling Evolution | Non-Leakage Theorem (§4.1) guarantees `repr(gift)` changes never break `GFCBOR1` or `GSP2` rolling upgrades. | **PASS** |
| **L25** | 100% Zero-Drift SSOT Archive | Cross-referenced cleanly with `Doc 66`, `Doc 73`, `Doc 75`, `Doc 79`, `Doc 80`, and `ADR-107`. | **PASS** |
