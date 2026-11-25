# 23. God-Tier Cross-Boundary Polyglot Interop, `extern effect` FFI, `host_rust` & Zero-Drift `gift bindgen`

> **Status**: Gift v1.0 Master Specification (M34 Lock)
> **Scope**: Pure Design Specification — Cross-Boundary Polyglot Interop, `extern "..." effect` FFI, `host_rust` Escape Hatch, `std.crypto.ct` Constant-Time Delegation, Zero-Drift `gift bindgen` SDK Generation, and Multi-Target Deployment (`x86_64` musl, `wasm32-wasip2`, and `#![no_std]` Embedded).
> **Invariants Enforced**: **0 `@` attributes** (`TokenKind::At` banned via `E-SYN-NO-AT-ATTRS`), **0 new global keywords** (frozen 30 global reserved words), **0 arbitrary magic-number limits** (all stack/buffer/pool/timeout budgets configured in `gift.toml`), **0 Rust implementation code** (pure language, type-system, IR, ABI, and wire-protocol specification), **+0 LOC Wall 2 TCB** for `gift bindgen` and `wasm32-wasip2` (with `+~30 LOC` target-parameterized `ptr_bytes = 4` + `max_stack_bytes` check in `gift-verifier` for embedded).

---

## 1. Executive Architecture: The Cross-Boundary Trust & Deployment Problem

Real-world stateful backends do not live in a vacuum. They must:
1. **Call out to impure external ecosystems** (Postgres via `sqlx`, HTTP/TLS via `hyper`/`reqwest`, hardware security modules, legacy C/C++ libraries, and custom Rust crates via `host_rust`) without allowing foreign lifetimes, `tokio` futures, untrusted bytes, or Rust panics to corrupt Zone A (`core_m0`) invariants or Zone B (`dist_m2`) durable workflows.
2. **Delegate constant-time cryptography** to assembly-audited native primitives (`aws-lc-rs`, `blake3`, `chacha20poly1305`) because high-level compiler backends cannot guarantee absence of timing side channels across arbitrary IR transformations.
3. **Serve polyglot clients** (TypeScript, Python, Go, Swift, gRPC/Protobuf, OpenAPI) with zero schema drift, preserving `states {}` typestate discriminators, `Money<C>`/`Decimal<S>` exact arithmetic, `Str<N>`/`when` refinements, `Secret<T>` write-only redaction, and `#N`/BLAKE3 wire-tag parity.
4. **Deploy the identical verified `core_m0` core** across three radically different execution substrates: `x86_64` musl distroless servers, `wasm32-wasip2` edge components, and `#![no_std]` ARM Cortex-M / RISC-V microcontrollers with statically proven `<= 16 KiB` stack bounds.

Gift v1.0 solves all four with a single unified boundary calculus:

```
┌─────────────────────────────────────────────────────────────────────────┐
│ Polyglot Clients (TS+Zod / Py+Pydantic v2 / Go / Swift / OpenAPI / PB3) │
│   ▲  X-Gift-Schema-FP: <hex64>  |  GFCBOR1 GCB1||fp  |  409 Drift Gate  │
├───┴─────────────────────────────────────────────────────────────────────┤
│ Zone C (host_rt / app_host | gift-host-wasi | gift-host-embedded)       │
│   • extern "..." effect & host_rust (root-only, trusted_native.lock)    │
│   • Panic Firewall: catch_unwind + QuarantineGuard -> HostPanicErr      │
│   • Ingress Taint: every non-axiom leaf wrapped in Untrusted<T>         │
│   • std.crypto.ct delegation (aws-lc-rs, blake3, chacha20poly1305)      │
├───▲─────────────────────────────────────────────────────────────────────┤
│   │  T_Boundary: HostCall (data-only) / HostOutcome<T, EErr>            │
├───┴─────────────────────────────────────────────────────────────────────┤
│ Zone B (dist_m2): PersistedCps<S>, Saga CompensateFrame, Zero-Tokio     │
├───▲─────────────────────────────────────────────────────────────────────┤
│   │  5-Arg Step ABI: (&State, &Event, &StepCtx, OneShotLease, &mut Out) │
├───┴─────────────────────────────────────────────────────────────────────┤
│ Zone A (core_m0): #![no_std] -F unsafe_code, Bounded*, Stack <= 16 KiB  │
└─────────────────────────────────────────────────────────────────────────┘
```

---

## 2. `extern "..." effect` & `host_rust` Quarantine

### 2.1 Zone Floor & Supply-Chain Placement Rules
Every FFI declaration, native adapter, and `host_rust` binding carries an explicit **Zone C floor** ($Z_C$), enforced by the strict upward-only zone lattice ($Z_A <: Z_B <: Z_C$):
- **Static Zone Rejection (`P3.0`)**: Referencing an `extern "..." effect` or `host_rust` adapter inside Zone A (`core_m0`) or Zone B (`dist_m2`) fails compilation immediately with `E-ZON-FFI-IN-ZONE-A` or `E-ZON-FFI-IN-ZONE-B`.
- **Root-Only Native Policy (`gift.toml` & `trusted_native.lock`)**: Third-party `.gift` packages default to `allow_zone_a = false, allow_ffi = false`. Native `host_rust` and C FFI bindings are permitted **only at the root workspace** when explicitly authorized in `[workspace.policy] allow_ffi = true` and pinned by SHA-256 digest in `trusted_native.lock`. Transitive dependencies can never introduce native code (`E-SEC-TRANSITIVE-FFI`).
- **Crate-Graph Isolation (`P7` / Wall 2)**:
  - `core_m0`: `#![no_std]`, `#![forbid(unsafe_code)]`, dependencies restricted strictly to `{gift-core-axioms}`.
  - `dist_m2`: `#![forbid(unsafe_code)]`, dependencies restricted to `{core_m0, gift-core-axioms, gift-runtime-traits}`, zero `tokio`, `sqlx`, `hyper`, `reqwest`, or `libc`.
  - `app_host` (Zone C): holds all foreign crates, `tokio` runtime, `UnsafeCap` drivers, and `gift_host_firewall`.

### 2.2 Boundary Type Grammar ($\mathcal{T}_{\text{Boundary}}$)
All values crossing between Zone C (`app_host` / `extern "..." effect` / `host_rust`) and Zone B (`dist_m2`) MUST belong to the closed boundary grammar $\mathcal{T}_{\text{Boundary}}$:

$$\mathcal{T}_{\text{Boundary}} ::= \text{OwnedStaticGift} \mid \text{Untrusted}\langle T \rangle \mid \text{Verified}\langle T \rangle \mid \text{PolicyVerified}\langle T \rangle \mid \text{Safe}\langle \text{Sink} \rangle \mid \text{Secret}_{\text{out}}\langle T \rangle \mid \text{CasRef} \mid \text{OpaqueHandle}$$

| Category | Permitted Forms | Semantics & Constraints |
| :--- | :--- | :--- |
| **Owned `'static` Gift Values** | Primitives, `Str<N>`, `Decimal<S>`, `Money<C>`, `GFCBOR1`-serializable `type`/`design` | Zero borrowed references, zero interior mutability. |
| **Ingress Taint Wrappers** | `Untrusted<T>` | Mandatory on all Zone C $\to$ Zone B/A data leaves. |
| **Validated Witnesses** | `Verified<T>`, `PolicyVerified<T>`, `Safe<Sink>` | Sealed constructors (`pub(crate)` in `gift-core-axioms`); minted only by `TaintGate` or `when` witness checks. |
| **Outbound-Only Secrets** | `Secret<T>` | Allowed **only** in Zone B $\to$ Zone C outbound sinks (e.g., `Safe<HttpUrl>` auth headers, KMS/HSM); rejected on Zone C $\to$ Zone B ingress (`E-SEC-SECRET-LEAK`). |
| **Large-Payload Spillover** | `CasRef` | Content-addressed handle for payloads exceeding `gift.toml [limits.runtime] cas_spillover_bytes` (default `4096` bytes). |
| **Affine Opaque Handles** | `TxToken`, `ConnId`, `StreamId`, `SyncPinLease`, `AsyncDmaLease<T>` | Linear/affine tokens; never forgeable or inspectable in Zone A/B. |

**Statically Rejected Types (`E-TYP-HOST-LEAK`)**:
- Raw Rust lifetimes (`'a`, `&'a T`), raw pointers (`*const T`, `*mut T`), `tokio::*` handles (`JoinHandle`, `Sender`, `MutexGuard`), `impl Future`, `dyn Error`, closures with captured environment, and unmapped foreign crate structs are statically rejected at the Zone C $\leftrightarrow$ Zone B boundary with `E-TYP-HOST-LEAK`.

### 2.3 Zero-`tokio` Data-Only Yield Seam
Zone B (`dist_m2`) contains zero async runtime types and zero `Future`s:
1. **Tail-Resumptive Effects**: Synchronous, non-blocking host operations lower to direct trait calls through `gift_host_firewall`.
2. **Yielding Effects (`Db`, `Http`, `Net`, `Durable`)**: Invoking a yielding `extern "..." effect` suspends the `PersistedCps<S>` state machine, checkpoints its `GSP2` frame, and emits a serializable, data-only `HostCall` descriptor across the Zone B $\to$ Zone C seam.
3. **Driver Loop**: The Zone C `app_host` (`tokio` / `gift-host-wasi` / `gift-host-embedded`) executes the `HostCall` and resumes the `PersistedCps<S>` continuation with:

$$\text{HostOutcome}\langle T, \text{EErr} \rangle = \text{Result}\langle \text{Untrusted}\langle T \rangle, \text{HostFailure}\langle \text{EErr} \rangle \rangle$$

where `HostFailure<EErr>` cleanly separates domain/transport errors (`Domain(EErr)`, `Timeout`, `ContractDrift`) from quarantined runtime faults (`Panic(HostPanicErr)`).

### 2.4 Surface Syntax (`extern "..." effect` & `host_rust`)
Gift v1.0 uses zero `@` attributes and zero new global keywords. External effect seams are declared with `extern "<abi>" effect`:

```gift
// Zone C only: declared in host_rt / root workspace
extern "rust" effect PaymentGateway {
  fn charge(
    idempotency: IdempotencyKey,
    amount: Money<Usd>,
    api_key: Secret<Str<128>>
  ) -> Untrusted<ChargeReceipt> ! GatewayErr
}

extern "c" effect LegacyHsm {
  fn sign_digest(
    slot: U32,
    digest: Bytes<32>
  ) -> Untrusted<Bytes<64>> ! HsmErr
}
```

- Every return value leaf is checked to ensure `Untrusted<T>` wrapping (unless in the closed $\mathcal{P}_{\text{axiom}}$ set). Omitting `Untrusted<T>` on a non-unit, non-handle return fails with `E-TYP-UNTRUSTED-BYPASS`.
- Passing an `Untrusted<T>` directly into a Zone A `design` transition or SQL write without passing through a `TaintGate` fails with `E-SEC-UNTRUSTED-SINK`.

### 2.5 Theorem 1: Mandatory Ingress Taint
> **Theorem 1 (Mandatory Ingress Taint)**: *Let $\mathcal{P}_{\text{axiom}}$ be the closed, Wall-2-audited exemption set (`gift-core-axioms` + pure `std.core`). For every Zone C adapter or `extern "..." effect` operation returning a non-unit, non-handle data leaf $\tau \notin \mathcal{P}_{\text{axiom}}$, the compiler enforces $\tau = \text{Untrusted}\langle T \rangle$ (`E-TYP-UNTRUSTED-BYPASS`). Because `Verified<T>`, `PolicyVerified<T>`, and `Safe<Sink>` constructors are `pub(crate)` sealed inside `gift-core-axioms`, no external byte sequence can influence Zone A state or SQL/HTTP/Shell sinks without passing a `TaintGate` witness check (including Unicode 16.0.0 NFKC/UTS #39 normalization and anchored linear-time `StaticDfa` validation).*

### 2.6 Theorem 2: Deterministic Panic Containment (`catch_unwind` + `QuarantineGuard`)
Foreign Rust crates (`sqlx`, `hyper`, `reqwest`, `host_rust` glue) and C libraries can panic or abort. Gift v1.0 enforces a strict **Panic Firewall** at every Zone C $\to$ Zone B return edge:

1. **Synchronous & Asynchronous Capture**:
   - Every synchronous Zone C adapter entrypoint wraps execution in `std::panic::catch_unwind(AssertUnwindSafe(...))`.
   - Every asynchronous Zone C adapter entrypoint wraps execution in `FutureExt::catch_unwind(AssertUnwindSafe(...))` (and captures `tokio::spawn` `JoinError::is_panic()`).
   - Caught panics translate deterministically into `Err(HostFailure::Panic(HostPanicErr { adapter_id, op_id, span_id, panic_kind }))`.
2. **`QuarantineGuard<R>` Resource Poisoning**:
   - Every stateful host resource (`Db.tx` connection, `IsolatedPool` worker, FFI handle) is wrapped in a `QuarantineGuard<R>`.
   - On panic (or drop-during-unwind), `QuarantineGuard<R>` **never** returns the resource to a healthy pool:
     - **`Db.tx` Lemma**: A panic inside `Db.tx` triggers immediate `ROLLBACK` and **closes** (destroys) the underlying `PgPool` connection so no partial/corrupted transaction state can ever be reused. Zero Rust unwinds cross a `Db.tx` boundary.
     - **`PersistedCps<S>` Lemma**: Because `PersistedCps<S>` checkpoints `GSP2` *prior* to emitting `HostCall`, a panic in Zone C resumes the workflow cleanly with `Err(HostFailure::Panic(...))`, triggering deterministic LIFO `CompensateFrame` Saga unwinds without corrupting workflow state.
     - **`Secret<T>` Non-Leakage Lemma**: A process-wide custom panic hook installed by `app_host` strips dynamic panic payload strings before logging. `HostPanicErr` carries **only** static `PanicKind` discriminants and numeric IDs (`adapter_id`, `op_id`, `span_id`), while `ZeroizeOnDrop` scrubs all `Secret<T>` buffers during stack unwind.
3. **`panic = "unwind"` Enforcement (`E-TCB-PANIC-ABORT-HOST`)**:
   - Server `app_host` builds enforce `panic = "unwind"` (`E-TCB-PANIC-ABORT-HOST` if `panic = "abort"` is configured), ensuring `catch_unwind` is always active.
   - **Two Explicit Exemptions**:
     1. `IsolatedPool` child worker processes (where OS process termination is caught by the supervisor and translated into `HostPanicErr::WorkerAborted`).
     2. `profile = "embedded"` bare-metal targets (where `core_m0` is SMT-proven panic-free and Zone C L4 uses `panic-reset` / `panic-halt` + hardware Watchdog Timer).

### 2.7 Concrete Host-Adapter & 3-Tier C FFI Contracts

| Adapter / Tier | Mechanism & Safety Contract |
| :--- | :--- |
| **`SqlxAdapter` (`Db`)** | Backed by `PgPool`. Enforces `!CPS` lexical `Db.tx` scoping (`E-EFF-CPS-ACROSS-TX`), `QuarantineGuard` rollback + connection destruction on panic, and `Untrusted<RowVal>` on all non-schema-verified row leaves. |
| **`HyperServerAdapter` (`Http`)** | Streams HTTP/1.1 & HTTP/2 ingress; payloads exceeding `cas_spillover_bytes` (4 KiB default) spill to `CasRef`; headers, path params, and bodies enter as `Untrusted<T>`. |
| **`ReqwestAdapter` (`HttpOut`)** | Enforces `Safe<HttpUrl>` SSRF gate (blocking private/link-local/metadata IP ranges), scoped `Secret<T>` header injection with immediate `ZeroizeOnDrop`, ingress `jsonschema` contract-drift canary, and `Untrusted<HttpResp>` return. |
| **C FFI Tier 1 (`Sandboxed`)** | Executes untrusted C/C++ inside an isolated Wasm/OS sandbox with zero host ambient authority. |
| **C FFI Tier 2 (`IsolatedPool`)** | Executes native C/C++ in a dedicated OS worker process pool communicating over shared memory (`shm`) with `#[repr(C)]` `FfiPod` structs; worker `SIGSEGV`/`abort` respawns the worker and returns `HostPanicErr::WorkerAborted`. |
| **C FFI Tier 3 (`InProcess`)** | Root-only (`trusted_native.lock` SHA-256 pinned); requires `#[repr(C)]` `FfiPod` types, zero C++ exceptions / `longjmp` across `extern "C"`, and `catch_unwind` + `QuarantineGuard` at the Rust-to-Gift seam. |

### 2.8 Constant-Time Crypto Delegation (`std.crypto.ct`)
General-purpose optimizing compilers (including LLVM) are free to transform branchless source expressions into conditional branches or variable-time table lookups based on target microarchitecture heuristics. Therefore, Gift v1.0 **forbids** rolling custom cryptographic primitives in user code and delegates all constant-time operations to `std.crypto.ct` backed by assembly-audited native implementations:

- **Delegated Crates (Zone C `gift-host-rt` / audited `std.crypto.ct` FFI)**:
  - **`aws-lc-rs`**: AEAD (`AES-GCM`, `HMAC`), ECDH/Ed25519 signatures, HKDF, and FIPS-validated CSPRNG.
  - **`blake3`**: High-throughput keyed MAC, KDF, and content-addressed hashing (`CasRef`, `GIFT:FIELD:V2`).
  - **`chacha20poly1305`**: Portable constant-time AEAD for targets without AES-NI (including `wasm32-wasip2` and Cortex-M/RISC-V).
- **`std.crypto.ct` Surface Primitives**:
  - `CtChoice`: Opaque constant-time boolean mask (`0x00` / `0xFF`) supporting `ct_select(choice, a, b)` without secret-dependent control flow.
  - `ct_eq(a: Secret<Bytes<N>>, b: Secret<Bytes<N>>) -> CtChoice`: Constant-time byte-slice comparison backed by `subtle::ConstantTimeEq`.
- **`Secret<T>` Non-Interference (TINI) Enforcement**:
  - `Secret<T>` is `!Persist`, `!Observe`, and `!Eq` (cannot be compared with `==`, logged, serialized to `Db`, or inspected via `size_of` — `E-IFC-SECRET-SIZE-LEAK`).
  - `contains_secret(T)` applies recursively across record/sum types so wrapping a struct containing `Secret<T>` automatically redacts the entire outer value from logs and response DTOs.
  - `Secret<T>` may only exit Zone B through a sealed `SecretSink` (HSM/KMS/Nitro/TDX or scoped outbound `ReqwestAdapter` auth header).

---

## 3. Zero-Drift `gift bindgen` Targets

### 3.1 Single Source of Truth: `GFI1 v2` `SchemaWireManifest` & `schema.lock`
`gift bindgen` reads **exclusively** from the compiler-verified `GFI1 v2` `SchemaWireManifest` and `schema.lock` — never by regex-scraping `.gift` source files. Every exported contract carries:
- `schema_fp: u64`: 64-bit canonical schema fingerprint computed over sorted `export` types, `states {}` graphs, `#N` / `wire_name` tags, `Money<C>`/`Decimal<S>` scales, `Str<N>`/`when` refinements, and `effect Http` / RPC route signatures.
- **3-Tier Wire Identity**:
  - **Tier 3 (`#N`)**: Explicit compact positive integer tag (`1..=65535`), immutable once committed to `schema.lock`.
  - **Tier 2 (`wire_name` BLAKE3)**: Deterministic 64-bit integer key independent of file/module paths:
    $$\text{wire\_tag}_{T2}(\text{field}) = \text{u64\_le}\!\left(\text{BLAKE3}\!\left(\texttt{"GIFT:FIELD:V2\textbackslash 0"} \parallel \text{utf8}(\text{wire\_name})\right)[0..8]\right) \mathbin{|} 2^{63}$$
  - Tombstoned tags (`#N: _` and `_ as "name"`) are permanently excluded (`E-WIRE-TOMBSTONE-REUSE`).
- **`Secret<T>` DTO Redaction**: Fields whose type satisfies `contains_secret(T)` are **strictly write-only** in request/input DTOs and **statically omitted** from all response/output DTOs and generated SDK models.

### 3.2 Refinement & Typestate Mapping Across All 6 Targets
Every `gift bindgen` emitter preserves Gift's exact domain refinements (`Money<C>`, `Decimal<S>`, `Str<N>`, `states {}`, `export` routes) using idiomatic, zero-custom-runtime target constructs:

| Gift Construct | OpenAPI 3.1 | Protobuf v3 | TypeScript + Zod | Python + Pydantic v2 | Go | Swift 6 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`export` Record** | `components.schemas.<Name>` (`additionalProperties: false`) | `message <Name>` | `export const <Name>Schema = z.object(...)` + inferred TS `type` | `class <Name>(BaseModel)` (`extra="forbid"`) | `type <Name> struct` | `public struct <Name>: Sendable, Codable` |
| **`#N` / `wire_name` Tag** | `x-gift-wire-tag: N` + JSON property `wire_name` | Field number `= N` (Tier 3 `#N` required for PB3; `E-WIRE-PB3-NEEDS-TAG` if untagged) | JSON key `wire_name` + optional `cbor-x` integer key map | JSON key `wire_name` + `cbor2` integer key map | `json:"wire_name"` + `cbor:"N,keyasint"` (`fxamacker/cbor/v2`) | `CodingKeys` (`wire_name`) + CBOR key table |
| **`states {}` Typestate** | `oneOf` + `discriminator: { propertyName: "state" }` | `oneof state { ... }` + `enum StateTag` | `z.discriminatedUnion("state", [...])` | `Annotated[Union[...], Field(discriminator="state")]` | Tagged interface + `State` enum + `UnmarshalJSON` | `public enum <Name>State: Sendable, Codable` with associated values |
| **`Money<C>` / `Decimal<S>`** | `type: string`, `format: decimal`, `pattern`, `x-gift-currency: C`, `x-gift-scale: S` | `message Money { string amount = 1; string currency = 2; }` (or scaled `int64` + `x_scale`) | Decimal `string` in JSON (or CBOR Tag 4 via `cbor-x`) + branded `Money<C>` type | `Decimal` with `max_digits` / `decimal_places=S` + currency `Literal[C]` | `Money` struct (`Amount string`, `Currency string`) + `Validate()` | `Decimal` + `currency: String` (`Money<C>`) |
| **`Str<N>` & `when` Bounds** | `type: string`, `maxLength: N`, `pattern` (from `StaticDfa`), `minimum`/`maximum` | `buf.validate` / `protovalidate` `string.max_len = N`, `pattern` | `z.string().max(N).regex(...)`, `z.number().min(...).max(...)` | `Annotated[str, Field(max_length=N, pattern=...)]` | `Validate() error` checking `utf8.RuneCountInString` / byte len `<= N` & compiled regex | Validated `init` throwing `GiftValidationError` on `> N` or regex mismatch |
| **`I64` / `U64`** | `type: string` or `integer` (`format: int64`) per wire profile | `int64` / `uint64` | Decimal `string` or `bigint` (avoiding IEEE-754 $2^{53}-1$ precision loss) | `int` (arbitrary precision) | `int64` / `uint64` | `Int64` / `UInt64` |
| **`Secret<T>`** | `writeOnly: true` in request; omitted in response | Request-only message field; omitted in response | Request-only type; omitted from response schema | Request-only field (`SecretStr`); omitted in response | Request-only struct field; omitted in response | Request-only property; omitted in response |

### 3.3 `X-Gift-Schema-FP` Header & Wire-Drift Gate
Every generated HTTP/JSON client (`fetch`, `httpx`, `net/http`, `URLSession`) automatically injects:

```http
X-Gift-Schema-FP: <16-hex-char schema_fp>
```

For binary `GFCBOR1` frames, the frame header carries `GCB1 || schema_fp (u64_le)`.
- **Server-Side Drift Gate**: On ingress, Zone C (`HyperServerAdapter`) compares the client's `X-Gift-Schema-FP` against the active `{N, N+1}` epoch window in `gift_schema_control`.
  - If the fingerprint matches epoch `N` or `N+1` (during `EXPAND`), the request proceeds through `SchemaLens` / `TaintGate`.
  - If the fingerprint is unknown or outside the live `{N, N+1}` window, the server fails closed with **`409 Conflict`** and structured error code **`E-WIRE-SCHEMA-DRIFT`**, preventing silent field dropping or scale misinterpretation.
- **CI Drift Check**: `gift bindgen --check` regenerates all configured targets in memory and fails CI if any committed SDK, `.proto`, or `openapi.yaml` differs from `schema.lock`.

---

## 4. Multi-Target Deployment (`x86_64` musl, `wasm32-wasip2`, and `#![no_std]` Embedded)

Zone A (`core_m0`) is authored **once** in pure Gift v1.0 (`#![no_std]`, `#![forbid(unsafe_code)]`, zero `alloc`, zero `tokio`, `Bounded*` fixed-capacity collections). Only the Zone C host driver swaps per target:

| Dimension | `x86_64` musl Distroless (Server) | `wasm32-wasip2` (Edge / Browser) | ARM Cortex-M / RISC-V (`#![no_std]`) |
| :--- | :--- | :--- | :--- |
| **Zone A (`core_m0`)** | Identical `#![no_std] -F unsafe_code` | Identical `#![no_std] -F unsafe_code` | Identical `#![no_std] -F unsafe_code` |
| **Zone B (`dist_m2`)** | Identical `PersistedCps<S>` | Identical `PersistedCps<S>` (for stateful edge) | Optional / omitted when `profile = "embedded"` (pure `core_m0` loop) |
| **Zone C Host Driver** | `gift-host-rt` (`tokio`, `sqlx`, `hyper`, `reqwest`) | `gift-host-wasi` (~600 LOC over WASI Preview 2) | `gift-host-embedded` (~500 LOC over `embassy` + `embedded-hal`) |
| **Pointer Width (`ptr_bytes`)** | `8` (64-bit) | `4` (32-bit Wasm linear memory) | `4` (32-bit Cortex-M / RV32) |
| **Stack Proof Bound** | `max_stack_bytes` in `gift.toml` (default `16_384`) | `<= 16_384` bytes (fits Wasm 1 MiB shadow stack) | `<= 16_384` bytes (typically `2048`–`4096` in `gift.toml`) |
| **Fault / Panic Policy** | `panic = "unwind"` + `catch_unwind` + `QuarantineGuard` | Wasm trap isolation per component instance | `core_m0` panic-free; Zone C `panic-reset` + WDT + fail-safe GPIO |

### 4.1 `wasm32-wasip2` Component Model Architecture (`wit-bindgen` + `jco`)
1. **Zero-Macro `gift.wit` Generation**: `gift-bindgen --wit` emits `gift.wit` directly from `GFI1 v2` `SchemaWireManifest`, mapping `export` types, `states {}` variants, and `HostCall` interfaces to Wasm Component Model WIT definitions.
2. **Host Backing (`gift-host-wasi`)**:
   - `Http` / `HttpOut` $\to$ `wasi:http/incoming-handler` & `wasi:http/outgoing-handler`
   - `Clock` $\to$ `wasi:clocks/wall-clock` & `wasi:clocks/monotonic-clock`
   - `Kv` / `Durable` $\to$ `wasi:keyvalue`
   - Bindings generated via `wit-bindgen` exclusively in Zone C (`gift-host-wasi`), keeping Zone A/B 100% free of proc-macros.
3. **Three Edge Deployment Lanes from One `.wasm` Artifact**:
   - **Wasmtime / Fermyon Spin**: Direct `wasmtime` Component Model execution.
   - **Cloudflare Workers**: `workers-rs` / WASI HTTP shim.
   - **Browser / Node.js**: `jco transpile` compiles the `.wasm` component into a standard ES module + TypeScript `.d.ts` definitions.
4. **OOM Immunity**: Because `core_m0` uses fixed-capacity `BoundedMap`, `BoundedSet`, `BoundedVec`, and `BoundedStr` with zero heap `alloc`, Wasm linear-memory growth and OOM panics inside domain logic are structurally impossible.

### 4.2 Embedded `#![no_std]` Architecture (Cortex-M & RISC-V)
Supported targets: `thumbv6m-none-eabi`, `thumbv7em-none-eabihf`, `thumbv8m.main-none-eabihf`, `riscv32imac-unknown-none-elf`.

1. **Zero-Heap State Hosting**:
   - **Default (`StaticDoubleBuf<State>`)**: Allocates `curr` and `next` `State` buffers statically in `.bss` via `StaticCell`, preserving the exact 5-argument `core_m0::step(&State, &Event, &StepCtx, OneShotLease, &mut StepScratch)` atomic rollback semantics with **0 bytes of heap allocation**.
   - **Ultra-Low-SRAM Opt-In (`gift.toml [target.embedded] in_place = true`)**: For 16–32 KiB SRAM MCUs that cannot fit two copies of `State`, `gift-codegen-rust` lowers `step_in_place(&mut State, &Event, &StepCtx, OneShotLease, &mut Outbox)`. Stages 1–5 (auth, validation, policy, guards) remain strictly read-only over `&State` (0 bytes mutated on `Reject`), and Stage 6 mutates in-place only after all guards and SMT-discharged post-conditions pass (statically banning fallible post-invariant checks after the first mutation).
2. **Zone C L4 Embedded Drivers (`gift-host-embedded`)**:
   - Built on `embassy-executor` (`#![no_std]` async task scheduler), `embassy-time` (feeding `StepCtx.logical_mono`), and `embedded-hal` 1.0 traits (SPI, I2C, CAN, GPIO, PWM).
   - **Sensor $\to$ Core Taint**: Raw ADC/I2C/SPI/CAN sensor readings enter as `Untrusted<T>` and must pass a `TaintGate` (range/CRC/NaN-free bounds) before `core_m0::step`.
   - **Core $\to$ Actuator Gate**: Hardware actuators accept only `Safe<ActuatorCmd>`.
   - **Zero-Format Telemetry & Flashing**: `CoreErr { code, span, ctx }` logs via `defmt` with zero runtime format-string overhead and flashes/debugs via `probe-rs`.
3. **Bare-Metal Fault Policy**:
   - `core_m0` is statically panic-free (SMT-discharged arithmetic + fallible `Bounded*` operations).
   - Zone C L4 hardware drivers use `panic-reset` or `panic-halt` paired with a hardware Watchdog Timer (WDT) and hardware fail-safe GPIO pull-downs (explicitly exempt from server `E-TCB-PANIC-ABORT-HOST` when `profile = "embedded"`).

### 4.3 Static `<= 16 KiB` Stack-Bound Proof & `flip-link` Hardware Protection
Stack overflow on `wasm32-wasip2` or bare-metal MCUs is silent and catastrophic if unchecked. Gift v1.0 enforces a 3-layer stack-safety guarantee:
1. **IR-Level Worst-Case Stack Proof (`gift-memir` Pass 4.6 + Wall 2 `gift-verifier`)**:
   - Reads `ptr_bytes = 4` (for `wasm32-wasip2` and 32-bit MCUs) and `max_stack_bytes` from `gift.toml` (hard ceiling `<= 16_384` bytes; e.g., `2048` or `4096` for Cortex-M0+).
   - Computes exact static frame sizes + call-DAG worst-case stack depth over `core_m0` (total terminating DAG with zero recursion and `LARGE_VAL_THRESHOLD = 128` bytes pass-by-reference lowering). Fails compilation with `E-MEM-STACK-BOUND-EXCEEDED` if the worst-case path exceeds `max_stack_bytes`.
2. **Compiler-Output Cross-Verification (CI)**:
   - CI cross-checks the compiled machine frames via `cargo-call-stack` and `rustc -Z emit-stack-sizes` to confirm LLVM frame lowering matches the `gift-memir` / Wall 2 bound.
3. **Hardware Guard (`flip-link`)**:
   - Embedded linker scripts use `flip-link` to place the stack *below* `.bss` and `.data` (growing downward toward the memory boundary), converting any unexpected Zone C ISR/driver stack overflow into an immediate deterministic hardware `HardFault` (caught by WDT) rather than silent `.bss` state corruption.

---

## 5. Diagnostic & CLI Contract Summary

| Code / Command | Pass / Owner | Trigger & Guarantee |
| :--- | :--- | :--- |
| `E-TYP-HOST-LEAK` | `P3.0` | Raw lifetime, `*const`/`*mut`, `tokio::*`, `impl Future`, or foreign type crosses Zone C $\leftrightarrow$ Zone B. |
| `E-TYP-UNTRUSTED-BYPASS` | `P3.0` | Non-unit, non-handle Zone C return leaf outside $\mathcal{P}_{\text{axiom}}$ omits `Untrusted<T>`. |
| `E-SEC-UNTRUSTED-SINK` | `P3.0` | `Untrusted<T>` passed to Zone A transition or SQL/HTTP/Actuator sink without `TaintGate`. |
| `E-SEC-TRANSITIVE-FFI` | `P3.0` | Non-root package attempts to declare `host_rust` or `extern "..." effect`. |
| `E-TCB-PANIC-ABORT-HOST` | `P8` (Wall 2) | Server `app_host` built with `panic = "abort"` (exempt only for `IsolatedPool` & `profile = "embedded"`). |
| `E-WIRE-SCHEMA-DRIFT` | `P3.0` / Runtime | `X-Gift-Schema-FP` or `GFCBOR1` `schema_fp` mismatches `{N, N+1}` live epoch window (`409 Conflict`). |
| `E-MEM-STACK-BOUND-EXCEEDED` | `P4.6` / `P8` | `core_m0` worst-case call-DAG stack exceeds `gift.toml` `max_stack_bytes` (`<= 16_384`). |
| `gift bindgen --ts\|--py\|--go\|--swift\|--openapi\|--proto\|--wit\|--check` | `gift-bindgen` | Emits zero-drift polyglot SDKs & `gift.wit` from `GFI1 v2` `SchemaWireManifest` + `schema.lock`. |
