# 80. v1.0 Irreversible Lock A16: `extern "c"` / `host_rust` FFI Type-Safety Surface & Panic/`errno`-to-Outcome Firewall

**Document ID:** `80_V1_LOCK_EXTERN_FFI_SURFACE_AND_PANIC_FIREWALL.md`  
**Milestone:** Milestone 40 — Pure Design Only (Zero Rust Implementation)  
**Problem Solved:** **v1.0 Irreversible Class A16** — `extern "c"` / `host_rust` FFI Type-Safety Surface & Panic/`errno`-to-Outcome Firewall  
**ADR Lock:** `ADR-098` (Closed `FfiSafe` Type Subset, Zero-Raw-Pointer Surface, 4-Stage Zone C Panic/`errno`/Null Quarantine Trampoline, `Fail(FfiErr)` vs `Halt(ForeignPanic)` Outcome Partition, and Root-Only `gift.lock` v2 `allow_extern = true` Effect-Budget Gate)  
**Authoritative Cross-References:**
- `00_SUPREME_AUDIT_CONSTITUTION.md` (Permanent 25-Point Supreme Audit Constitution)
- `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` (`gift.lock` v2, Zero-RCE `gift-pkg`, Monotonic Capability Attenuation)
- `23_GOD_TIER_CROSS_BOUNDARY_POLYGLOT_INTEROP.md` (Zone C Host-Adapter Contract, 3-Tier C FFI, `QuarantineGuard`, `std.crypto.ct`)
- `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` (Frozen LL(2) Grammar: `extern`, `opaque`, `derive`)
- `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md` (4-Way Outcome Lattice `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`, Laws R1–R8)
- `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (Orthogonal Diagnostic Constitution v2, `E-IFC-*`, `E-SEC-*`, `E-REC-*`)
- `66_V1_LOCK_LITERALS_COLLECTIONS_MAPS_BYTES_AND_FORMATTING.md` (`Bytes`, `Str`, recursive `contains_secret(T)`, `SealedPii<T, Subject, Purpose>`)
- `69_V1_LOCK_VARIANCE_SUBTYPING_AND_EXISTENTIAL_SOUNDNESS.md` (`Untrusted<out T>`, `Secret<out T>`, `Design<*>`)
- `70_V1_LOCK_PERSISTED_CPS_PARALLEL_RACE_COMPENSATE_SOUNDNESS.md` (Structured Cancellation, Saga Compensation, Law R8 `Halted` Absorbing State)

**Constitutional Compliance Locks:**
- **+0 Global Keywords (Law 6):** Strictly within the 30 frozen global reserved words (`extern`, `opaque`, `derive` remain LL(2) contextual).
- **+0 `@` Attributes (Law 4):** `TokenKind::At` remains permanently banned (`E-LEX-NO-AT`); C-ABI layout uses frozen `derive(FfiSafe)` lowering to `#[repr(C)]` in Zone C Rust, never `@repr(C)` or `#[repr(C)]` in `.gift` source.
- **+0 Top-Level Constructs (Law 5):** Strictly within the 7 constructs (`use, type, effect, fn, handle, spec, design`).
- **+0 Wall 2 TCB (Law 12):** `gift-verifier` remains strictly `{syn, sha2}` with **`+0` LOC** and **`+0` crates** — Zone A (`core_m0`) and Zone B (`dist_m2`) remain 100% `#![forbid(unsafe_code)]` with zero `extern` tokens.
- **Naming Constitution (Law 7):** `UpperIdent` (`PascalCase`, no `_`) for 100% of types, effects, handles, and error variants (`FfiSafe`, `CtxHandle`, `FfiErr`, `ForeignPanic`); `LowerIdent` (`snake_case`) for 100% of values, fields, functions, and modules.
- **Cryptographic & Wire Separation (`HC-03` / `HC-09` / `NC-04`):** SHA-256 exclusively inside Wall 2 TCB (`GFC1 v2`, `GFI1 v2`, `trusted_native.lock`); BLAKE3 exclusively outside Wall 2 (`gift.lock` v2 `effect_budget_blake3`, `GFCBOR1`, `GSP2`, `GFAUDIT1`).

---

## 0. Executive Summary: The FFI Type-Safety & Panic-Firewall Imperative

Every systems or backend language that claims memory safety, information-flow security, or formal verification ultimately collides with the real world at the Foreign Function Interface (FFI). A single leaky FFI boundary can silently dismantle every guarantee above it:
1. **Type-Safety Erosion:** Exposing raw pointers (`*mut T`), leaking live state-machine handles, or letting unvalidated C bytes bypass taint gates destroys Zone A/B soundness.
2. **Confidentiality Breaches:** Passing `Secret<T>` or `SealedPii<...>` across arbitrary C/Rust FFI symbols leaks cryptographic keys or regulated personal data into unverified foreign logs, core dumps, or stack frames.
3. **Undefined Behavior on Unwind:** Allowing a Rust panic inside a `host_rust` adapter (or a C++ exception / `longjmp` across `extern "C"`) to unwind across an FFI boundary triggers immediate undefined behavior (UB) or process-wide aborts that leave database transactions and Saga compensations half-executed.
4. **Silent Supply-Chain Privilege Escalation:** Allowing any transitive dependency to declare `extern "c"` or `host_rust` bindings turns the package graph into an arbitrary native-code execution vector.

| Language / Runtime | FFI Type Boundary | Panic / Unwind Isolation | `errno` / `NULL` Discipline | Supply-Chain Gating | Fatal Defect |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **C / C++** | Unchecked raw pointers, `void*`, UB bitcasts | Undefined behavior across C/C++ unwind boundaries | Ad-hoc manual `errno` checks; silent `NULL` dereference | None (arbitrary headers & link flags) | Total loss of memory, type, and confidentiality safety. |
| **Rust (`extern "C"`)** | `unsafe` blocks allow arbitrary `*mut T`, `transmute`, lifetimes | `extern "C"` aborts on unwind (or requires `extern "C-unwind"`), manual `catch_unwind` discipline | Manual `errno` / `NonNull` checking per wrapper | Any transitive crate can link `-sys` C libraries & run `build.rs` | Transitive FFI smuggling + manual unwind/null/taint hygiene. |
| **Go (`cgo`)** | Raw `unsafe.Pointer`, CGo pointer-passing rules checked partly at runtime | C `SIGSEGV` crashes entire runtime; Go panics cannot safely cross C | Multi-return `(val, err)` auto-captures `errno`, but no typed error lattice or taint | Any imported package can invoke `import "C"` | Runtime crashes, no IFC/taint, no effect-budget gating. |
| **Gift v1.0 Lock A16 (This Spec)** | **Closed `FfiSafe` subset** (zero raw pointers, `E-IFC-SECRET-LEAK`, `E-SEC-UNTRUSTED-SINK`, zero `Design<S>`, zero effectful closures) | **Mandatory 4-stage Zone C Trampoline**: `catch_unwind` + `QuarantineGuard` + `zeroize` $\to$ **`Halt(ForeignPanic)`** (uncatchable, structured cancel) | **Deterministic `errno` / `NULL` $\to$ `Fail(FfiErr)`** (typed in `! E`, recoverable via `catch` / `?`) | **Root-only `allow_extern = true`** in `gift.lock` v2 (`E-SEC-DEP-EFFECT-ESCALATION`) | **Pareto-Optimal**: 0 raw pointers, 0 FFI unwind UB, 0 secret leaks, 0 Zone A/B contamination, 0 transitive FFI smuggling. |

### The Four Pillars of Lock A16

1. **Exact Closed `FfiSafe` Type Subset:** Only fixed-width scalars (`I8..I64`, `U8..U64`, `F32`, `F64`, `Bool`), `[U8; N]`, outbound read-only `Bytes`/`Str` `(ptr, len)` slice views, nominal opaque handles (`opaque` handle types), and `#[repr(C)]` flat records may cross `extern "c" effect` boundaries (with `host_rust` additionally permitting `'static` owned `GFCBOR1` Gift values and `CasRef` at the Zone C $\leftrightarrow$ Zone B seam). Raw pointers do not exist in Gift; `Secret<T>` / `SealedPii<...>` (`E-IFC-SECRET-LEAK`), `Design<S>` live handles, effectful closures, and unverified `Untrusted<T>` into Zone A (`E-SEC-UNTRUSTED-SINK`) are statically rejected.
2. **Mandatory Zone C Quarantine & 4-Stage Trampoline:** Every `extern "c"` and `host_rust` call runs strictly in **Zone C** (`app_host`) behind a compiler-synthesized trampoline enforcing pre-call `errno` clearing, `catch_unwind` (never unwinding across FFI), null-pointer & bit-pattern validation, `QuarantineGuard<R>` resource poisoning, and `ZeroizeOnDrop` buffer scrubbing.
3. **Deterministic `Fail(FfiErr)` vs `Halt(ForeignPanic)` Outcome Partition:** Expected C error codes, non-zero `errno`, and nullable `NULL` returns map deterministically into typed **`Fail(FfiErr)`** (part of `! E`, recoverable by Gift callers). Unexpected foreign panics, `IsolatedPool` worker aborts, or FFI invariant violations map strictly into **`Halt(ForeignPanic)`** — never unwinding across FFI UB, statically uncatchable by `catch` (`E-REC-CATCH-HALT`), and triggering structured cancellation + `zeroize` cleanup under Outcome Lattice Law R8.
4. **Root-Only `allow_extern = true` Supply-Chain Gate:** Any package declaring `extern` requires explicit `allow_extern = true` pinned in the root workspace's `gift.lock` v2 (`effect_budget_blake3`) and `trusted_native.lock`. Unauthorized or transitive `extern` declarations fail closed at `P3.0` with **`E-SEC-DEP-EFFECT-ESCALATION`**.

---

## 1. Surface Syntax & Grammar Compliance (`+0` Keywords, `+0` `@`, LL(2) Frozen)

Lock A16 introduces **zero** new global keywords (Law 6), **zero** `@` attributes (Law 4), and **zero** new top-level constructs (Law 5). Every FFI construct uses the already-frozen LL(2) productions in `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md`:

| Construct | Frozen EBNF Production (`Doc 38`) | Gift v1.0 Surface Form | Zone C Lowered Form (`P7` `app_host`) |
| :--- | :--- | :--- | :--- |
| **C FFI Effect** | `TopItem ::= Vis? "extern" StrLit EffectDecl` | `extern "c" effect CryptoLib { ... }` | `app_host` `extern "C"` symbol bindings + 4-stage firewall trampoline |
| **Host Rust Effect** | `TopItem ::= Vis? "extern" StrLit EffectDecl` | `extern "rust" effect PaymentHost { ... }` | `app_host` typed `host_rust` trait + `catch_unwind` firewall |
| **External Handler Binding** | `HandleDecl ::= ... "by" "extern" StrLit StrLit Semi` | `handle LiveCrypto for CryptoLib by extern "c" "libcrypto_shim"` / `by extern "host_rust" "my_host::PaymentAdapter"` | Links `extern` effect to root-pinned symbol / Rust adapter in `trusted_native.lock` |
| **Opaque Handle Type** | `TypeDecl ::= "type" UpperIdent "=" "opaque" TypeRef Semi` | `type CtxHandle = opaque FfiHandle` *(conceptual shorthand: `opaque type CtxHandle`)* | `#[repr(transparent)] struct CtxHandle(NonNull<c_void>)` — affine, non-`Copy`, non-forgeable |
| **`#[repr(C)]` Flat Record** | `TypeDecl ::= "type" UpperIdent "=" "{" RecordMember* "}" DeriveClause? Semi` | `type PacketHdr = { ver: U16, flags: U16, len: U32 } derive(FfiSafe)` | `#[repr(C)] struct PacketHdr { ver: u16, flags: u16, len: u32 }` with compile-time layout + zero-padding proof |

### 1.1 Grammar Reconciliation Notes
1. **`opaque` Handle Declaration:** Under Law 5 (7 top-level constructs) and `Doc 38` Table 1 Row 3, the canonical surface syntax is `type CtxHandle = opaque FfiHandle` (where `FfiHandle` is a sealed, non-constructible marker type exported by `std.ffi` in Zone C). Throughout design discussions, "opaque handle (`opaque type CtxHandle`)" refers to this exact frozen `TypeDecl` form; `gift fmt` canonicalizes it to `type CtxHandle = opaque FfiHandle`.
2. **Zero `#[repr(C)]` in `.gift` Source:** Gift source never uses Rust `#[]` or `@` attributes. Marking a flat record with `derive(FfiSafe)` instructs `P1.5` to verify the inductive $\text{FfiSafe}_C$ predicate on every field and instructs `P4`/`P7` to emit `#[repr(C)]` in the generated Zone C Rust code (`app_host`).

---

## 2. Exact FFI-Legal Type Subset (`FfiSafe`) & Formal Typing Judgments

Gift v1.0 defines two nested, statically checked boundary type predicates in `P1.5` / `P3.0`:
- **$\text{FfiSafe}_C(\tau)$**: The exact closed type subset permitted to cross **`extern "c" effect`** boundaries (ABI-compatible with C23).
- **$\text{FfiSafe}_{\text{Rust}}(\tau)$**: The boundary type subset permitted to cross **`extern "rust" effect` / `host_rust`** boundaries across the Zone C $\leftrightarrow$ Zone B seam ($\text{FfiSafe}_C \subset \text{FfiSafe}_{\text{Rust}}$).

### 2.1 Inductive Definition of $\text{FfiSafe}_C(\tau)$ (`extern "c" effect`)

A Gift type $\tau$ satisfies $\text{FfiSafe}_C(\tau)$ (separating parameter/outbound position $\text{FfiSafe}_C^{\text{in}}$ from return/ingress position $\text{FfiSafe}_C^{\text{out}}$) **if and only if** it is derivable from the following closed rules:

$$\frac{\tau \in \{\text{I8}, \text{I16}, \text{I32}, \text{I64}, \text{U8}, \text{U16}, \text{U32}, \text{U64}, \text{F32}, \text{F64}, \text{Bool}\}}{\vdash \text{FfiSafe}_C^{\text{val}}(\tau)} \quad \text{[\textsc{Ffi-Scalar}]}$$

$$\frac{N \in \mathbb{N}^+ \quad N \le \text{limits.ffi.max\_inline\_array\_bytes}}{\vdash \text{FfiSafe}_C^{\text{val}}([\text{U8}; N])} \quad \text{[\textsc{Ffi-ByteArray}]}$$

$$\frac{\text{type } H = \text{opaque FfiHandle}}{\vdash \text{FfiSafe}_C^{\text{val}}(H)} \quad \text{[\textsc{Ffi-OpaqueHandle}]}$$

$$\frac{\text{type } R = \{ f_1 : \tau_1, \dots, f_k : \tau_k \}\ \text{derive(FfiSafe)} \quad k \ge 1 \quad \forall i.\ \vdash \text{FfiSafe}_C^{\text{val}}(\tau_i) \quad \text{non\_recursive}(R)}{\vdash \text{FfiSafe}_C^{\text{val}}(R)} \quad \text{[\textsc{Ffi-FlatRecord}]}$$

$$\frac{\vdash \text{FfiSafe}_C^{\text{val}}(\tau)}{\vdash \text{FfiSafe}_C^{\text{in}}(\tau)} \qquad \frac{\tau \in \{\text{Bytes}, \text{Str}\}}{\vdash \text{FfiSafe}_C^{\text{in}}(\tau)} \quad \text{[\textsc{Ffi-SliceView-In}]}$$

$$\frac{\tau = \text{Unit} \ \lor\ \tau = H_{\text{opaque}}}{\vdash \text{FfiSafe}_C^{\text{out}}(\tau)} \qquad \frac{\vdash \text{FfiSafe}_C^{\text{val}}(\tau) \quad \tau \neq H_{\text{opaque}}}{\vdash \text{FfiSafe}_C^{\text{out}}(\text{Untrusted}\langle \tau \rangle)} \qquad \frac{\tau \in \{\text{Bytes}, \text{Str}\}}{\vdash \text{FfiSafe}_C^{\text{out}}(\text{Untrusted}\langle \tau \rangle)} \quad \text{[\textsc{Ffi-Out-Taint}]}$$

### 2.2 Complete Normative Table of Permitted `FfiSafe` Types

| Gift Type | `extern "c"` Legal? | `host_rust` Legal? | Lowered C23 / Zone C Rust ABI | Direction & Validation Contract |
| :--- | :--- | :--- | :--- | :--- |
| **`I8`, `I16`, `I32`, `I64`** | **YES** (in & out) | **YES** (in & out) | `int8_t` .. `int64_t` / `i8` .. `i64` | Two's-complement fixed width; return wrapped in `Untrusted<T>` (unless `P_axiom`). |
| **`U8`, `U16`, `U32`, `U64`** | **YES** (in & out) | **YES** (in & out) | `uint8_t` .. `uint64_t` / `u8` .. `u64` | Fixed unsigned width; return wrapped in `Untrusted<T>`. |
| **`F32`, `F64`** | **YES** (in & out) | **YES** (in & out) | IEEE 754 `float`, `double` / `f32`, `f64` | Non-signaling quiet NaN canonicalization on ingress; return wrapped in `Untrusted<T>`. |
| **`Bool`** | **YES** (in & out) | **YES** (in & out) | C `_Bool` / `u8` across wire (`0x00` or `0x01`) | **Ingress bit-pattern check**: trampoline receives raw `u8`; `0x00` $\to$ `false`, `0x01` $\to$ `true`, any byte $\notin \{0, 1\}$ $\to$ `Fail(FfiErr.InvalidBool)` or `Halt(ForeignPanic)` (strict invariant mode) — never transmuted directly to Rust `bool` (eliminating Rust UB). |
| **`Unit` (`()`)** | **YES** (out only) | **YES** (out only) | `void` (or `int32_t` status code when `! FfiErr`) | No data payload; exempt from `Untrusted<T>` wrapping. |
| **`[U8; N]`** (`N >= 1`) | **YES** (in & out) | **YES** (in & out) | `uint8_t[N]` inside `#[repr(C)]` struct or out-buffer | Fixed-length byte array; `N = 0` rejected (`E-FFI-UNSAFE-TYPE`, C forbids zero-size arrays). |
| **`Bytes`** | **YES** (in: view; out: copy) | **YES** (owned `CowArc<[u8]>`) | Outbound C: `#[repr(C)] struct GiftByteSlice { ptr: *const u8, len: usize }` | **Read-only slice view** scoped strictly to the synchronous call frame (C callee MUST NOT mutate or retain `ptr` after return). Empty slice passes a non-null dangling aligned pointer (`NonNull::dangling()`) with `len = 0` so C never sees `NULL` unless explicitly nullable. Ingress copies into owned Gift `Bytes` wrapped in `Untrusted<Bytes>` (spilling to `CasRef` if `len > limits.runtime.cas_spillover_bytes`). |
| **`Str`** | **YES** (in: view; out: copy) | **YES** (owned `CowArc<str>`) | Outbound C: `#[repr(C)] struct GiftStrSlice { ptr: *const u8, len: usize }` (UTF-8, not NUL-terminated) | **Read-only UTF-8 slice view** (no implicit NUL terminator; explicit `CString` conversion happens only inside Zone C shim if C API requires NUL). Ingress copies bytes and runs strict UTF-8 validation (`std::str::from_utf8`); invalid UTF-8 maps deterministically to **`Fail(FfiErr.InvalidUtf8)`**, valid UTF-8 returns **`Untrusted<Str>`**. |
| **Opaque Handles (`type CtxHandle = opaque FfiHandle`)** | **YES** (in & out) | **YES** (in & out) | `#[repr(transparent)] struct CtxHandle(NonNull<c_void>)` (nullable `*mut c_void` at raw C ABI) | Nominal, non-`Copy`, affine handle token. Non-inspectable and non-forgeable in Gift. Raw `NULL` returned from C constructor maps deterministically to **`Fail(FfiErr.NullReturn)`**; never constructs a null `CtxHandle`. Managed by `QuarantineGuard<CtxHandle>` on drop/panic. |
| **`#[repr(C)]` Flat Records (`derive(FfiSafe)`)** | **YES** (in & out) | **YES** (in & out) | `#[repr(C)] struct R { ... }` | Strictly flat (no `Vec`, `Map`, `Str`, `Bytes`, sum types, recursion, or `CowArc` indirection); every field satisfies $\text{FfiSafe}_C^{\text{val}}$; `k >= 1` fields (zero-sized structs banned in C); **explicit padding zeroing** before outbound C calls prevents uninitialized stack memory leaks. |
| **Owned `'static` `GFCBOR1` Gift Values & `CasRef`** | **NO** (`E-FFI-UNSAFE-TYPE`) | **YES** (Zone C $\leftrightarrow$ Zone B seam) | `GFCBOR1` canonical owned structs / `CasRef` handle | Permitted **only** across `extern "rust" effect` / `host_rust` (`Doc 23` §2.2); never across raw `extern "c"`. |

### 2.3 `#[repr(C)]` Flat Record Layout & Padding-Zeroing Invariant

To guarantee bit-exact C23 ABI compatibility and zero information leakage across FFI:
1. **Field-Order Preservation:** `P4` disables field reordering and niche packing on any record with `derive(FfiSafe)`, lowering it strictly as `#[repr(C)]` in declared field order.
2. **Non-Empty & Non-Recursive Proof (`P1.5`):** Empty records (`{}`), recursive records (`AutoIndirect` from Lock A2), sum types (`| A | B`), and records containing heap-backed collections (`Vec`, `Map`, `Bytes`, `Str`, `CowArc`) fail `derive(FfiSafe)` with **`E-FFI-NON-FLAT-RECORD`**.
3. **Mandatory Padding Zeroing (`P7`):** Whenever Zone C marshals a `derive(FfiSafe)` struct outbound to C, the trampoline initializes the C-ABI struct buffer via `MaybeUninit::zeroed()` before writing each field, ensuring inter-field and trailing alignment padding bytes are strictly `0x00` and can never leak adjacent stack secrets across the FFI boundary.
4. **C Header Verification (`gift bindgen --c-header`):** `gift bindgen` emits canonical C23 `typedef struct` declarations directly from `GFI1 v2` with `_Static_assert(sizeof(T) == ..., ...)` and `_Static_assert(_Alignof(T) == ..., ...)` checks so C and Gift layouts can never silently drift.

### 2.4 Statically Forbidden Types & Security Enforcement Rules

The following types are **statically forbidden** from crossing `extern "c" effect` and `host_rust` boundaries. Every rejection is enforced at compile time in `P1.5` / `P3.0` (and re-audited by Wall 2 on Zone A/B):

| Forbidden Category | Exact Types / Forms | Diagnostic Code | Pass & `spec_immutable` | Security & Soundness Rationale |
| :--- | :--- | :--- | :--- | :--- |
| **1. Raw Pointers** | `*mut T`, `*const T`, `void*`, pointer arithmetic | **Does not exist in Gift** (syntax rejected in `P0.5`; `host_rust` raw pointers rejected by **`E-TYP-HOST-LEAK`**) | `P0.5` / `P3.0` (`true`) | Raw pointers violate MVS-2A memory safety and Zone A/B `#![forbid(unsafe_code)]`. Foreign opaque addresses may only appear as sealed `opaque FfiHandle` tokens inside Zone C. |
| **2. Secrets & Sealed PII** | `Secret<T>`, `SealedPii<T, Subject, Purpose>`, `Pii<...>`, or any composite type with `contains_secret(T) == true` | **`E-IFC-SECRET-LEAK`** | `P3.0` (`true`) | Mode 3 TINI non-interference: foreign C/Rust code cannot be trusted to preserve constant-time execution, prevent logging/core-dump leakage, or run `zeroize`. **Sole Closed Exemption:** Wall-2-audited `std.crypto.ct` primitives and sealed outbound `SecretSink` adapters (`KMS`/`HSM`/`Nitro`/`TDX` and `ReqwestAdapter` scoped auth header, `Doc 23` §2.8), which are `pub(crate)` sealed in `gift-host-rt` and cannot be declared by user `extern "c"` / `host_rust` packages. |
| **3. Live State-Machine Handles** | `Design<S>`, `Design<S1 \| S2>`, `Design<*>`, `StaleView<Design<S>>` | **`E-FFI-UNSAFE-TYPE`** (and `E-TYP-HOST-LEAK` in `host_rust`) | `P1.5` / `P3.0` (`true`) | Live `Design<S>` handles carry typestate proof witnesses, optimistic `(state_tag, version)` DB tokens, and Zone A invariants. Foreign code can neither uphold `spec` invariants nor execute `on` transitions. Callers must project an explicit `FfiSafe` DTO before calling `extern`. |
| **4. Closures with Effects (and Capturing Closures)** | `fn(A) -> B with Eff` (`Eff != <>`), `fn(A) -> B ! E`, or any closure capturing environment / `var` | **`E-FFI-CLOSURE-WITH-EFFECT`** | `P1.5` / `P3.0` (`true`) | Foreign C/Rust code cannot thread Gift Leijen effect evidence vectors, cannot suspend `PersistedCps<S>` continuations, and cannot participate in structured `Cancel` or `Db.tx` lexical scoping. Passing arbitrary callbacks into C also introduces re-entrancy unwind hazards. |
| **5. Unverified `Untrusted<T>` into Zone A / Sinks** | Passing `Untrusted<T>` from `extern "c"` / `host_rust` directly into Zone A `design`, SQL, HTTP URL, or Shell without `TaintGate` | **`E-SEC-UNTRUSTED-SINK`** | `P3.0` (`true`) | Theorem 1 (`Doc 23` §2.5): every non-unit, non-handle data leaf returned from `extern` MUST be typed `Untrusted<T>` (`E-TYP-UNTRUSTED-BYPASS` if omitted). Crossing directly into Zone A or a sensitive sink without `verify_with` / `when` witness construction is unconditionally blocked. |
| **6. Foreign Runtime & Borrow Types** | Rust lifetimes (`'a`, `&'a T`), `tokio::*`, `impl Future`, `dyn Error`, unmapped crate structs | **`E-TYP-HOST-LEAK`** | `P3.0` (`true`) | Enforces the Zero-`tokio` Data-Only Yield Seam (`Doc 23` §2.3) so Zone B (`dist_m2`) remains 100% runtime-agnostic and replay-deterministic under Tier 2 DST. |

#### Formal Rejection Rules (`P1.5` / `P3.0`)

$$\frac{\text{extern } \text{abi} \text{ effect } E \{ \dots \text{fn } f(\dots, x : \tau, \dots) \dots \} \quad \text{contains\_secret}(\tau) = \text{true} \quad E \notin \mathcal{S}_{\text{SecretSink}}}{\text{REJECT}(\texttt{E-IFC-SECRET-LEAK})} \quad \text{[\textsc{Ffi-NoSecret}]}$$

$$\frac{\text{extern } \text{abi} \text{ effect } E \{ \dots \text{fn } f(\dots, x : \tau, \dots) \dots \} \quad \text{contains\_design}(\tau) \lor \text{is\_closure}(\tau)}{\text{REJECT}(\texttt{E-FFI-UNSAFE-TYPE} \mid \texttt{E-FFI-CLOSURE-WITH-EFFECT})} \quad \text{[\textsc{Ffi-NoDesignOrClosure}]}$$

$$\frac{\text{extern } \text{abi} \text{ effect } E \{ \dots \text{fn } f(\dots) \to \tau \dots \} \quad \tau \notin \{\text{Unit}, H_{\text{opaque}}, \text{Untrusted}\langle \_\rangle\} \quad E \notin \mathcal{P}_{\text{axiom}}}{\text{REJECT}(\texttt{E-TYP-UNTRUSTED-BYPASS})} \quad \text{[\textsc{Ffi-RequireUntrusted}]}$$

---

## 3. Panic, `errno` & Null-Pointer Quarantine Firewall

### 3.1 Strict Zone C Containment & Crate-Graph Isolation

Every `extern "c"` and `host_rust` binding carries a fixed **Zone C floor ($Z_C$)**:
- Calling or referencing an `extern` effect inside **Zone A** (`core_m0`) is statically rejected with **`E-ZON-FFI-IN-ZONE-A`** (`P3.0`).
- Calling or referencing an `extern` effect directly inside **Zone B** (`dist_m2`) without going through the typed Zone B $\leftrightarrow$ Zone C effect seam is statically rejected with **`E-ZON-FFI-IN-ZONE-B`** (`P3.0`).
- **Crate-Graph Isolation (`P7` / Wall 2):**
  - `core_m0` (Zone A): `#![no_std]`, `#![forbid(unsafe_code)]`, deps = `{gift-core-axioms}` — **0 `extern` tokens, 0 `unsafe` LOC**.
  - `dist_m2` (Zone B): `#![forbid(unsafe_code)]`, deps = `{core_m0, gift-core-axioms, gift-runtime-traits}` — **0 `extern`, 0 `libc`, 0 `tokio`**.
  - `app_host` (Zone C): hosts all `extern "c"` shims, `host_rust` adapters, `tokio` driver, and the compiler-synthesized **Quarantine Firewall Trampoline**.

### 3.2 The 4-Stage Firewall Trampoline Architecture

Every `extern "c"` and `host_rust` invocation in `app_host` is wrapped in a compiler-generated, non-bypassable 4-stage trampoline. User code **cannot** call raw C symbols directly.

```
  Zone B (dist_m2: #![forbid(unsafe_code)], Zero-tokio, PersistedCps<S>)
     │  1. Checkpoint GSP2 (if yielding) + emit HostCall / sync trait call
     ▼
╔══════════════════════════════════════════════════════════════════════════════╗
║  ZONE C QUARANTINE FIREWALL TRAMPOLINE (app_host)                           ║
║                                                                              ║
║  [Stage 1: Pre-Call Hygiene]                                                 ║
║    • Zero padding bytes on #[repr(C)] FfiSafe structs                        ║
║    • Convert Bytes/Str -> read-only (ptr, len) slice views (non-null empty)  ║
║    • Verify CtxHandle is live & non-poisoned; bind QuarantineGuard<R>        ║
║    • Clear thread-local errno = 0 (POSIX) / SetLastError(0) (Windows)        ║
║                                                                              ║
║  [Stage 2: Isolation Boundary (Zero-UB Unwind Barrier)]                      ║
║    • Sync host_rust / C InProcess: std::panic::catch_unwind(AssertUnwindSafe)║
║    • Async host_rust: FutureExt::catch_unwind + tokio::spawn JoinError check ║
║    • C IsolatedPool: shm IPC to OS worker process (SIGSEGV/abort caught)     ║
║    • C Sandboxed: Wasm/OS sandbox execution (trap caught cleanly)            ║
║    • Rust extern "C" shim NEVER unwinds across FFI (hard unwind barrier)     ║
║                                                                              ║
║  [Stage 3: Post-Call Validation & Deterministic Classification]               ║
║    ├─► Panic / WorkerAbort / Trap / Invariant Breach ──► Halt(ForeignPanic)  ║
║    ├─► C error code / non-zero errno / NULL return   ──► Fail(FfiErr)        ║
║    ├─► Invalid UTF-8 (Str) / invalid byte (Bool)     ──► Fail(FfiErr) / Halt ║
║    └─► Valid return value                            ──► Ok(Untrusted<T>)    ║
║                                                                              ║
║  [Stage 4: Cleanup, Quarantine & Zeroize]                                    ║
║    • On Halt(ForeignPanic):                                                  ║
║        1. QuarantineGuard poisons/destroys handle (never returned to pool)   ║
║        2. ZeroizeOnDrop scrubs all Secret<T>/scratch buffers on stack        ║
║        3. Custom panic hook strips dynamic panic strings (zero secret leak)  ║
║        4. Emit GFAUDIT1 HostPanicErr { adapter_id, op_id, span_id, kind }    ║
║        5. Propagate Halt(ForeignPanic) -> Law R8 structured cancellation     ║
╚══════════════════════════════════════════════════════════════════════════════╝
     │
     ▼
  Zone B Outcome Lattice: Ok(Untrusted<T>) | Fail(FfiErr) | Cancel | Halt(ForeignPanic)
```

### 3.3 Deterministic `errno` & `NULL` $\to$ `Fail(FfiErr)` Mapping

Expected, domain-recoverable C failure modes **never** panic and **never** produce `Halt`. They map deterministically into the typed `Fail(FfiErr)` channel (declared in the effect's `! E` error union), allowing Gift callers to handle them with `?`, `catch`, or `retry`:

```gift
// Canonical std.ffi error union (Zone C / Zone B boundary)
export type FfiErr =
  | InvalidArg                    // EINVAL / ERANGE
  | PermissionDenied              // EACCES / EPERM
  | NotFound                      // ENOENT
  | AlreadyExists                 // EEXIST
  | WouldBlock                    // EAGAIN / EWOULDBLOCK
  | TimedOut                      // ETIMEDOUT
  | OutOfMemory                   // ENOMEM
  | BrokenPipe                    // EPIPE / ECONNRESET
  | IoError(I32)                  // EIO / EBADF / other POSIX errno
  | NullReturn                    // C function returned NULL for non-optional handle/buffer
  | InvalidUtf8                   // C returned non-UTF-8 bytes for Str return
  | InvalidBool(U8)               // C returned byte outside {0x00, 0x01} for Bool
  | BufferTooSmall(U64)           // Output buffer capacity exceeded
  | Code(I32)                     // Library-specific non-zero C return code
```

#### Deterministic Mapping Rules
1. **`errno` Capture:** Stage 1 clears thread-local `errno = 0` immediately before the C call. Immediately after the C call returns a failure sentinel (`-1`, `NULL`, or non-zero status per the adapter's `ErrnoPolicy`), Stage 3 reads `errno` **before** executing any allocator, logging, or Rust stdlib call that might clobber `errno`, and maps it via the canonical table above to `Fail(FfiErr.*)`.
2. **Null-Pointer Quarantine:** Every C function returning an opaque handle (`CtxHandle`) or byte buffer is checked against `ptr.is_null()` inside Stage 3:
   - If the Gift signature returns `CtxHandle ! FfiErr` (non-optional), `NULL` maps deterministically to **`Fail(FfiErr.NullReturn)`** (or the mapped `errno` if `errno != 0` and `ErrnoPolicy::PreferErrno` is active).
   - If the Gift signature returns `CtxHandle? ! FfiErr` (optional), `NULL` with `errno == 0` maps to `Ok(None)`, while `NULL` with `errno != 0` maps to `Fail(FfiErr.*)`.
   - Under **no circumstance** can a `NULL` pointer ever be wrapped into a `CtxHandle` or dereferenced in Gift.
3. **Boolean & UTF-8 Validation:**
   - Returning `Str` from C runs `std::str::from_utf8` over the returned `(ptr, len)` copy; invalid UTF-8 maps to `Fail(FfiErr.InvalidUtf8)`.
   - Returning `Bool` from C reads a raw `u8`; `0x00` $\to$ `Ok(Untrusted(false))`, `0x01` $\to$ `Ok(Untrusted(true))`, and any other byte maps to `Fail(FfiErr.InvalidBool(b))` (or escalates to `Halt(ForeignPanic)` if the adapter is marked strict-invariant).

### 3.4 Deterministic Foreign Panic & Invariant Violation $\to$ `Halt(ForeignPanic)`

Unexpected foreign panics, process traps, and broken FFI invariants represent **unrecoverable foreign fault states**, not expected domain errors. They map strictly into the absorbing **`Halt(ForeignPanic)`** outcome of Gift's 4-way Outcome Lattice (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`, `Doc 41` & `Doc 70`):

```gift
// Carried inside Halt(ForeignPanic) — zero dynamic panic strings (Secret-safe)
export type ForeignPanic = {
  adapter_id: U32,
  op_id: U32,
  span_id: U64,
  kind: ForeignPanicKind,
}

export type ForeignPanicKind =
  | RustPanic              // catch_unwind caught panic in host_rust or Rust shim
  | AsyncTaskPanic         // tokio::spawn JoinError::is_panic()
  | WorkerAborted          // IsolatedPool C worker exited via SIGSEGV / SIGABRT / SIGBUS
  | SandboxTrap            // Sandboxed Wasm/OS C module trapped (OOB, unreachable, fuel)
  | InvariantViolation     // Poisoned handle reuse, double-free attempt, or corrupt ABI tag
```

#### Five Non-Negotiable Laws of `Halt(ForeignPanic)`

1. **Zero Unwind Across FFI UB (`[FFI-NO-UNWIND]`):** Every generated `extern "C"` Rust shim wraps its body in `std::panic::catch_unwind` and uses the standard non-unwinding `"C"` ABI (`Rust-0` never emits `extern "C-unwind"`). For C libraries linked in-process (Tier 3), C++ exceptions and `longjmp` across `extern "C"` are contractually forbidden (and Tier 1 `Sandboxed` / Tier 2 `IsolatedPool` contain native crashes at the OS/sandbox boundary).
2. **Statically Uncatchable (`E-REC-CATCH-HALT`):** Under Recovery Law R8 (`Doc 41`, `Doc 44` Code #67), Gift's `catch` expression operates **exclusively** on `Fail(e)`. Any attempt to catch or suppress `Halt(ForeignPanic)` is statically rejected with **`E-REC-CATCH-HALT`**. At runtime, `Halt` strictly dominates `Ok`, `Fail`, and `Cancel`.
3. **Structured Cancellation & Saga Containment:** When a branch inside `parallel` or `race` returns `Halt(ForeignPanic)`:
   - The enclosing scope transitions immediately to `Halted` (`Doc 70` Case 1D).
   - Active sibling branches receive structured `Cancel` and drain cleanly within `loser_drain_timeout_secs`.
   - Any in-flight `Db.tx` rolls back immediately and its `PgPool` connection is **closed** (destroyed) by `QuarantineGuard`, never returned to the pool (`Doc 23` §2.6).
   - Completed `PersistedCps<S>` workflows checkpointed prior to the `HostCall` yield record `Halted` in `GFAUDIT1`, freezing ambiguous `OpaqueNonIdempotentE2` compensations for operator inspection (`gift ops resolve-halt`) while cleanly releasing all local resources.
4. **Mandatory `QuarantineGuard<R>` + `zeroize` Cleanup:**
   - Every stateful FFI handle (`CtxHandle`, `Db.tx` connection, `IsolatedPool` worker) is owned by a `QuarantineGuard<R>`. On `Halt(ForeignPanic)`, `QuarantineGuard` destroys/poisons the resource (or respawns the `IsolatedPool` worker) so no corrupted foreign state can ever serve a subsequent request.
   - All in-scope `Secret<T>`, `SealedPii<...>`, and temporary FFI marshaling buffers implement `ZeroizeOnDrop`, scrubbing sensitive bytes from memory during unwinding before `Halt(ForeignPanic)` propagates.
   - `app_host` installs a process-wide custom panic hook that **strips dynamic panic payload strings** before logging; `ForeignPanic` carries **only** static `ForeignPanicKind` discriminants and numeric IDs (`adapter_id`, `op_id`, `span_id`), guaranteeing zero secret leakage into logs or error telemetry.
5. **`panic = "unwind"` Enforcement (`E-TCB-PANIC-ABORT-HOST`):**
   - Server `app_host` profiles statically require `panic = "unwind"` (`E-TCB-PANIC-ABORT-HOST` if `panic = "abort"` is configured) so `catch_unwind` is guaranteed operational.
   - **Two Closed Exemptions:** (a) `IsolatedPool` child worker processes (where `SIGSEGV`/`abort` is caught by the parent supervisor and mapped to `Halt(ForeignPanic { kind: WorkerAborted, .. })`), and (b) `profile = "embedded"` bare-metal targets (where `core_m0` is SMT-proven panic-free and Zone C uses `panic-reset` + hardware Watchdog Timer).

### 3.5 Integration with the 3-Tier C FFI Isolation Model

| C FFI Tier | Isolation Boundary | Native `SIGSEGV` / UB Containment | Performance Profile | Firewall Mapping on Fault |
| :--- | :--- | :--- | :--- | :--- |
| **Tier 1: `Sandboxed`** *(default for untrusted C)* | Wasm (`wasmtime`) or OS seccomp sandbox; zero ambient authority | **100% contained** (trap kills only sandbox instance) | Microsecond call overhead | Trap $\to$ `Halt(ForeignPanic { kind: SandboxTrap, .. })` |
| **Tier 2: `IsolatedPool`** | Dedicated OS worker process pool + `shm` `#[repr(C)]` ring buffers | **100% contained** (OS kills worker; supervisor respawns) | ~5–20 µs IPC overhead | Worker exit/signal $\to$ `Halt(ForeignPanic { kind: WorkerAborted, .. })` |
| **Tier 3: `InProcess`** *(root-pinned `trusted_native.lock`)* | Direct `extern "C"` call inside `app_host` `catch_unwind` trampoline | Rust panics caught by `catch_unwind`; C memory safety trusted per SHA-256 audit | Nanosecond direct call | Rust shim panic / invariant breach $\to$ `Halt(ForeignPanic { kind: RustPanic \| InvariantViolation, .. })` |

---

## 4. Effect-Budget & Supply-Chain Gating (`gift.lock` v2 & `allow_extern = true`)

Under Law 22 (Zero-RCE Supply Chain) and `Doc 16`, FFI is a **root-only, explicitly audited capability** that can never be smuggled by a transitive dependency.

### 4.1 Static Gating Rules (`P3.0` + `gift-pkg`)

1. **Default Deny (`allow_extern = false`):** Every package in a Gift workspace — including the root package and all dependencies — defaults to `allow_extern = false`.
2. **Explicit Root Authorization Required:** Any package containing an `extern "c" effect`, `extern "rust" effect`, or `handle ... by extern ...` declaration MUST be explicitly authorized with **`allow_extern = true`** in:
   - the root workspace `gift.toml` (`[workspace.policy]` / per-package capability budget), **and**
   - the root **`gift.lock` v2** entry for that package, **and**
   - **`trusted_native.lock`** (SHA-256 digest pinning of the bound native library or `host_rust` crate).
3. **Zero Transitive FFI Smuggling (`E-SEC-DEP-EFFECT-ESCALATION` & `E-SEC-TRANSITIVE-FFI`):**
   - Under monotonic capability attenuation (`B_eff(U -> V) <= B_parent(U) ∩ B_declared(U -> V)`), if any package `P` declares `extern` without `allow_extern = true` in root `gift.lock` v2, `P3.0` immediately fails compilation with **`E-SEC-DEP-EFFECT-ESCALATION`** (`spec_immutable: true`).
   - Third-party registry packages cannot declare `allow_extern = true` on their own behalf; any transitive dependency attempting to introduce native FFI or `host_rust` fails with **`E-SEC-TRANSITIVE-FFI`** / **`E-SEC-DEP-EFFECT-ESCALATION`**.

### 4.2 Canonical `gift.lock` v2 Schema (`allow_extern` & `effect_budget_blake3`)

`gift.lock` (`version = 2`) pins `allow_extern` inside the domain-separated `effect_budget_blake3` (`"gift.pkg.budget.v1\0"`) digest so that any silent edit or dependency upgrade attempting to enable `extern` fails closed:

```toml
# Root gift.lock (version = 2)
lock_version = 2
sysroot_blake3 = "8f4c1a9e...e03b"

[[package]]
name = "acme-hsm-host"
version = "1.0.0"
zone_ceiling = "C"
allow_zone_a = false
allow_extern = true                              # Required for any extern "c" / host_rust decl
extern_tier = "IsolatedPool"                     # "Sandboxed" | "IsolatedPool" | "InProcess"
allow_effects = ["LegacyHsm", "Clock", "Log"]
trusted_native_sha256 = "4d2b7f10...91aa"        # Matches trusted_native.lock entry
source_tree_blake3 = "a19f02c4...77b1"           # BLAKE3("gift.pkg.tree.v1\0" || merkle)
gfi1_iface_blake3 = "c77e81d0...3e44"            # BLAKE3("gift.pkg.gfi1.v1\0" || gfi1)
effect_budget_blake3 = "9b04d2f8...12c9"         # BLAKE3("gift.pkg.budget.v1\0" || canonical_budget)
```

- **Drift Detection:** If a package adds an `extern` declaration or changes `extern_tier` (e.g., from `IsolatedPool` to `InProcess`) without updating the root lockfile via an explicit human-audited **`gift lock --audit-caps`** run, `gift check` / `gift build` fails closed with **`E-LOCK-BUDGET-DRIFT`** (`P3.0`) or **`E-SEC-DEP-EFFECT-ESCALATION`**.
- **Wall 2 (`gift-verifier`) Zero-TCB-Bloat Guarantee:** Wall 2 (`{syn, sha2}`) independently verifies that `core_m0` and `dist_m2` contain **zero** `extern`, `unsafe`, `#[link]`, or `libc` tokens and that every `app_host` FFI entrypoint is wrapped by the compiler-generated `gift_host_firewall` trampoline, adding **`+0 LOC`** to the core proof checker.

---

## 5. End-to-End Illustrative Examples

### 5.1 Safe `extern "c" effect` with Opaque Handle, `#[repr(C)]` Flat Record & `TaintGate`

```gift
// Zone C host package (authorized with allow_extern = true in root gift.lock v2)
use std.ffi.{FfiHandle, FfiErr, FfiSafe}

export type CtxHandle = opaque FfiHandle

export type HsmReq = {
  slot: U32,
  flags: U32,
  digest: [U8; 32],
} derive(FfiSafe)

export extern "c" effect LegacyHsm {
  fn open_ctx(device_path: Str) -> CtxHandle ! FfiErr
  fn sign_block(ctx: CtxHandle, req: HsmReq, aad: Bytes) -> Untrusted<[U8; 64]> ! FfiErr
  fn close_ctx(ctx: CtxHandle) -> Unit ! FfiErr
}

handle LiveHsm for LegacyHsm by extern "c" "libacme_hsm"

// Zone B caller: handles Fail(FfiErr) cleanly; validates Untrusted before Zone A
fn sign_and_record(path: Str, req: HsmReq, aad: Bytes) -> Verified<[U8; 64]> ! FfiErr | VerifyErr with LegacyHsm {
  let ctx = LegacyHsm.open_ctx(path)?                       // NULL / ENOENT -> Fail(FfiErr)
  let raw_sig = LegacyHsm.sign_block(ctx, req, aad)?        // aad passed as read-only (ptr, len)
  LegacyHsm.close_ctx(ctx)?
  raw_sig |> verify_with(sig => check_ed25519_shape(sig))?  // TaintGate -> Verified<[U8; 64]>
}
```

### 5.2 Compile-Time Rejection Gallery (Zero Runtime Surprises)

```gift
// [1] REJECTED: E-IFC-SECRET-LEAK (Secret<T> / SealedPii<...> cannot cross extern "c")
extern "c" effect BadLeak {
  fn export_key(k: Secret<[U8; 32]>) -> Unit ! FfiErr
  //            ^^^^^^^^^^^^^^^^^^^ E-IFC-SECRET-LEAK: Secret<T> cannot cross extern "c" boundary
}

// [2] REJECTED: E-FFI-CLOSURE-WITH-EFFECT (Closures with effects cannot cross FFI)
extern "c" effect BadCallback {
  fn register_cb(cb: fn(U32) -> Unit with Db) -> Unit ! FfiErr
  //             ^^^^^^^^^^^^^^^^^^^^^^^^^^^ E-FFI-CLOSURE-WITH-EFFECT
}

// [3] REJECTED: E-FFI-UNSAFE-TYPE (Live Design<S> handle cannot cross FFI)
extern "c" effect BadDesign {
  fn inspect_order(o: Order<Open>) -> U64 ! FfiErr
  //               ^^^^^^^^^^^^^^ E-FFI-UNSAFE-TYPE: Design<S> live handles cannot cross FFI
}

// [4] REJECTED: E-SEC-UNTRUSTED-SINK (Untrusted<T> crossing directly into Zone A)
fn bad_zone_a_call(raw: Untrusted<[U8; 64]>, var ledger: Ledger<Active>) {
  ledger.record_signature(raw)
  //                      ^^^ E-SEC-UNTRUSTED-SINK: Untrusted<T> requires TaintGate before Zone A
}

// [5] REJECTED: E-REC-CATCH-HALT (Halt(ForeignPanic) can never be caught by catch)
fn bad_catch_halt() with LegacyHsm {
  LegacyHsm.open_ctx("/dev/hsm0") catch {
    ForeignPanic(_) => ()
    // ^^^^^^^^^^^^ E-REC-CATCH-HALT: Halt(ForeignPanic) is fatal and cannot be caught
  }
}
```

---

## 6. Diagnostic Catalog Delta & Pass Ownership (`gift.diag.v1`)

Lock A16 reuses existing locked diagnostic codes from `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` and locks 3 precise FFI-surface codes in the `E-FFI-*` namespace (all `spec_immutable: true` so neither users nor `--emergency-hotfix` can suppress FFI safety):

| Code | Severity | Pass | Fixability | `spec_immutable` | Status | Trigger Condition |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`E-IFC-SECRET-LEAK`** | `Error` | `P3.0` | `Manual` | `true` | Existing (M33) | `Secret<T>`, `SealedPii<...>`, or `contains_secret(T)` crosses `extern "c"` / `host_rust` outside sealed `SecretSink`. |
| **`E-SEC-UNTRUSTED-SINK`** | `Error` | `P3.0` | `Manual` | `true` | Existing (M33) | `Untrusted<T>` from `extern` crosses directly into Zone A or SQL/HTTP/Shell sink without `TaintGate`. |
| **`E-SEC-DEP-EFFECT-ESCALATION`** | `Error` | `P3.0` | `Manual` | `true` | Existing (M33) | Package declares `extern` without root `allow_extern = true` in `gift.lock` v2 or exceeds effect budget. |
| **`E-SEC-TRANSITIVE-FFI`** | `Error` | `P3.0` | `Manual` | `true` | Existing (M28) | Transitive dependency attempts to introduce `extern` / native FFI or `host_rust` code. |
| **`E-TYP-HOST-LEAK`** | `Error` | `P3.0` | `Manual` | `true` | Existing (M23) | Raw pointer (`*const`/`*mut`), Rust lifetime (`'a`), `tokio::*`, `impl Future`, or foreign crate type crosses `host_rust` seam. |
| **`E-TYP-UNTRUSTED-BYPASS`** | `Error` | `P3.0` | `MachineApplicable` | `true` | Existing (M23) | Non-unit, non-handle `extern` return type omits `Untrusted<T>` wrapper outside $\mathcal{P}_{\text{axiom}}$. |
| **`E-REC-CATCH-HALT`** | `Error` | `P3.0` | `Manual` | `true` | Existing (M33) | `catch` attempts to intercept `Halt(ForeignPanic)` or any fatal `Halt(h)` outcome. |
| **`E-ZON-FFI-IN-ZONE-A`** | `Error` | `P3.0` | `Manual` | `true` | Existing (M23) | `extern` effect or `host_rust` adapter referenced inside Zone A (`core_m0`). |
| **`E-ZON-FFI-IN-ZONE-B`** | `Error` | `P3.0` | `Manual` | `true` | Existing (M23) | Direct `extern` symbol or `UnsafeCap` referenced inside Zone B (`dist_m2`) outside Zone C seam. |
| **`E-TCB-PANIC-ABORT-HOST`** | `Error` | `P7` / Wall 2 | `MachineApplicable` | `true` | Existing (M23) | Server `app_host` configured with `panic = "abort"` (disabling `catch_unwind` firewall). |
| **`E-LOCK-BUDGET-DRIFT`** | `Error` | `P3.0` | `Manual` | `true` | Existing (M28) | `allow_extern` or `extern_tier` changed without audited `gift lock --audit-caps` update. |
| **`E-FFI-UNSAFE-TYPE`** | `Error` | `P1.5` | `Manual` | `true` | **New (M40 A16)** | Type outside closed $\text{FfiSafe}_C$ subset (e.g., `Design<S>`, `[U8; 0]`, `Vec<T>`, sum type) used in `extern "c" effect`. |
| **`E-FFI-CLOSURE-WITH-EFFECT`** | `Error` | `P1.5` | `Manual` | `true` | **New (M40 A16)** | Function/closure type (with effects, errors, or captured env) passed across `extern "c"` or `host_rust`. |
| **`E-FFI-NON-FLAT-RECORD`** | `Error` | `P1.5` | `Manual` | `true` | **New (M40 A16)** | Record with `derive(FfiSafe)` is empty, recursive, or contains non-$\text{FfiSafe}_C^{\text{val}}$ fields. |

---

## 7. Formal Soundness Theorems & DST Fault-Injection Parity

### Theorem A16-1 (FFI Type-Safety & TINI Non-Leakage)
> *For every well-typed Gift program passing `P1.5`, `P3.0`, and Wall 2 verification: (1) zero raw pointers exist in Gift surface or Zone A/B lowered code; (2) no value with `contains_secret(T) == true` (including `Secret<T>` and `SealedPii<...>`) flows across any user-declared `extern "c"` or `host_rust` boundary, and zero uninitialized struct padding bytes cross outbound `#[repr(C)]` calls; (3) no `Design<S>` handle or effectful closure escapes into foreign code; and (4) every non-unit, non-handle value returning from `extern` carries `Untrusted<T>` and cannot enter Zone A without a `TaintGate` witness.*

**Proof Sketch:** By structural induction over the closed $\text{FfiSafe}_C$ / $\text{FfiSafe}_{\text{Rust}}$ judgments (§2.1), `[\textsc{Ffi-NoSecret}]`, `[\textsc{Ffi-NoDesignOrClosure}]`, `[\textsc{Ffi-RequireUntrusted}]`, `P7` `MaybeUninit::zeroed()` padding initialization (§2.3), and `gift-core-axioms` `pub(crate)` sealed `Verified<T>` constructors (`Doc 23` Theorem 1). $\blacksquare$

### Theorem A16-2 (Zero-UB Unwind Barrier & Deterministic `Fail`/`Halt` Partition)
> *Every invocation of an `extern "c"` or `host_rust` operation through the Zone C Quarantine Firewall Trampoline terminates in one of four mutually exclusive outcomes in the 4-way Outcome Lattice (`Ok(Untrusted<T>)`, `Fail(FfiErr)`, `Cancel`, or `Halt(ForeignPanic)`). Zero Rust panics unwind across an `extern "C"` boundary; zero `NULL` pointers construct a valid `CtxHandle`; zero `Halt(ForeignPanic)` outcomes are caught by `catch`; and every `Halt(ForeignPanic)` executes `QuarantineGuard` resource destruction, `ZeroizeOnDrop` secret scrubbing, and Law R8 structured cancellation.*

**Proof Sketch:** Stage 2 encloses all synchronous calls in `catch_unwind` with `"C"` non-unwinding shims (and isolates untrusted C in Tier 1/2 sandboxes/processes), enforced by `E-TCB-PANIC-ABORT-HOST`. Stage 3 validates `NULL`, `errno`, UTF-8, and `_Bool` before constructing any Gift value. `E-REC-CATCH-HALT` statically eliminates `Halt` interception in `catch`, while `QuarantineGuard` and `ZeroizeOnDrop` execute deterministically on unwind/drop before `Halt` propagates into the `PersistedCps<S>` / `parallel` / `race` runtime (`Doc 70`). $\blacksquare$

### Theorem A16-3 (Zero Zone A/B Contamination & Tier 2 DST Replay Parity)
> *Because `extern "c"` and `host_rust` are confined strictly to Zone C (`app_host`) behind typed `effect` seams, swapping `app_host` for `gift-dst-driver` in Tier 2 Deterministic Simulation Testing (`gift test --dst --seed <S>`) achieves 100% bit-exact replay determinism — including deterministic fault injection of both `Fail(FfiErr.*)` (simulated `errno`/`NULL`/timeout) and `Halt(ForeignPanic)` (simulated foreign panic / `WorkerAborted`) — with 0 LOC of `unsafe` in `core_m0` and `dist_m2`.* $\blacksquare$

---

## 8. 25-Point Supreme Audit Constitution Compliance Matrix & ADR-098

### 8.1 25-Point Constitution Audit

| Law(s) | Requirement | Lock A16 Verification | Verdict |
| :--- | :--- | :--- | :--- |
| **1–2** | Zero-Fear-of-Backend-Complexity; Pure Design First | All trampoline, padding-zeroing, `catch_unwind`, and `errno` hygiene pushed into `P4`/`P7` `app_host` lowering; 0 Rust implementation written. | **PASS** |
| **3** | Full Knowledge & Rationale Preservation | All rejected alternatives recorded in `ADR-098` (§8.2). | **PASS** |
| **4–6** | Zero-`@`, 7 Constructs, 30 Frozen Keywords | Uses frozen `extern`, `opaque`, `derive(FfiSafe)`; `+0` keywords, `+0` `@` attributes, `+0` constructs. | **PASS** |
| **7–8** | Naming Constitution & Clean Operators | `FfiSafe`, `CtxHandle`, `FfiErr`, `ForeignPanic` strictly `UpperIdent`; `T?`, `! E`, zero raw `*mut` syntax. | **PASS** |
| **9** | Zero Arbitrary / Magic-Number Limits | `max_inline_array_bytes` and `cas_spillover_bytes` live in `gift.toml [limits.*]` (Class 2); fixed-width scalar sizes & C23 ABI rules are Class 1 physical laws. | **PASS** |
| **10–11** | Wheel-First Anti-NIH & 5 Impossibilities | Reuses `wasmtime`, `aws-lc-rs`, `zeroize`, `subtle`, OS `shm` workers; explicitly acknowledges Tier 3 `InProcess` C UB residual risk (mitigated by Tier 1/2 defaults + SHA-256 `trusted_native.lock`). | **PASS** |
| **12–13** | Dual-Wall & `{syn, sha2}` Wall 2 Hygiene; Evidence Lattice | `+0 LOC` / `+0 crates` in Wall 2; `E-IFC-*`, `E-SEC-*`, `E-FFI-*` are `spec_immutable: true` (cannot be bypassed by `by trust` or `--emergency-hotfix`). | **PASS** |
| **14–16** | 3-Zone Isolation, MVS-2A, Typestate/CPS Soundness | Strict $Z_C$ floor; `Design<S>` forbidden across FFI; `PersistedCps<S>` checkpoints before `HostCall` yield. | **PASS** |
| **17–19** | `RelPlan`, Multi-Tenant, 4-Way Recovery & Law R8 | `Fail(FfiErr)` vs `Halt(ForeignPanic)` aligns 100% with `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`, `E-REC-CATCH-HALT`, and Law R8 structured cancellation. | **PASS** |
| **20–21** | Financial Exactness & Rolling Evolution | `Decimal<S>`/`Money<C>` never coerced to raw C floats; `GFI1 v2` drives `gift bindgen --c-header` `_Static_assert` checks. | **PASS** |
| **22–23** | Zero-RCE Supply Chain & Diagnostic Excellence | Root-only `allow_extern = true` in `gift.lock` v2 (`effect_budget_blake3`), `E-SEC-DEP-EFFECT-ESCALATION`, `gift.diag.v1` catalog synchronized. | **PASS** |
| **24–25** | Single Cargo Cache & 100% Zero-Drift SSOT | Fully synchronized with `Doc 16`, `Doc 23`, `Doc 38`, `Doc 41`, `Doc 44`, `Doc 66`, `Doc 69`, `Doc 70`. | **PASS** |

### 8.2 `ADR-098`: Rejected Alternatives & Trade-Off Rationale

1. **Rejected: Exposing `unsafe` / `*mut T` / `*const T` in Gift surface for "escape-hatch" FFI.**
   - *Rationale:* Introducing raw pointers anywhere in `.gift` destroys Gift's universal MVS-2A memory safety guarantee, complicates the type system permanently, and invites AI agents and developers to bypass `TaintGate` and `Secret<T>`. Confining raw pointers strictly to Zone C `app_host` shims (`opaque FfiHandle` + `(ptr, len)` read-only slice views + `derive(FfiSafe)` `#[repr(C)]` records) preserves 100% raw-pointer-free Gift source forever.
2. **Rejected: Mapping foreign panics to recoverable `Fail(FfiErr.Panic)`.**
   - *Rationale:* A foreign Rust panic or C worker `SIGSEGV` leaves external invariants, mutexes, or native heap structures potentially corrupted. Allowing user `catch` blocks to swallow a foreign panic and keep executing inside the same transaction or handle violates fail-closed soundness. Mapping foreign panics strictly to uncatchable **`Halt(ForeignPanic)`** forces `QuarantineGuard` handle destruction, `zeroize` cleanup, and Law R8 structured cancellation.
3. **Rejected: Allowing arbitrary `Secret<T>` passage into `extern "c"` functions.**
   - *Rationale:* Arbitrary C libraries cannot guarantee constant-time execution, stack zeroing, or non-logging. Rejecting `Secret<T>` / `SealedPii<...>` with `E-IFC-SECRET-LEAK` while delegating audited crypto/HSM/auth-header sinks exclusively to sealed `std.crypto.ct` / `SecretSink` adapters closes the largest real-world confidentiality side door.
4. **Rejected: Allowing transitive dependencies to opt into `extern` via their own `gift.toml`.**
   - *Rationale:* Transitive FFI turns any innocent-looking utility package into an arbitrary native-code RCE vector. Requiring explicit root **`allow_extern = true`** pinned in `gift.lock` v2 (`effect_budget_blake3`) and `trusted_native.lock` ensures every native boundary in a production binary is explicitly audited by the root workspace owner.

### 8.3 v1.0 Irreversible Freeze Boundary Confirmation (Class A16)
- **Frozen in v1.0 (Irreversible):** The closed $\text{FfiSafe}_C$ / $\text{FfiSafe}_{\text{Rust}}$ type rules, zero raw pointers in Gift, `E-IFC-SECRET-LEAK` / `E-SEC-UNTRUSTED-SINK` / `E-FFI-*` / `E-REC-CATCH-HALT` / `E-SEC-DEP-EFFECT-ESCALATION` static rejections, `Fail(FfiErr)` vs `Halt(ForeignPanic)` outcome partition, and root-only `allow_extern = true` in `gift.lock` v2.
- **Post-v1.0 Swappable Internals (`v1.x`):** `IsolatedPool` shared-memory transport optimizations (`io_uring` / `memfd`), Wasmtime sandbox engine upgrades, and additional `gift bindgen` C++/Zig header emitters (all preserving identical Class A16 semantics and `GFI1 v2` / `gift.lock` v2 contracts).
