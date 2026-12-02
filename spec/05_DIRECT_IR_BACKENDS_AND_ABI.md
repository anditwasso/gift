> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/05_DIRECT_IR_BACKENDS_AND_ABI.md)

# 05 · Zero-rustc Direct-IR Backend Matrix, Semantic Red Lines & Low-Level Runtime

| Metadata | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-CLEAN-SPEC-05` |
| **Specification Version** | `Gift Core v1.0` (Clean Spec v1.0 SSOT) |
| **Status** | `Normative` |
| **Scope** | 3-axis orthogonal Direct-IR backend matrix, semantic equivalence red lines `R-01`..`R-04`, register-allocation tier boundaries, `G_CT` constant-time downward closure, target hardware hardening policies, Polyglot Bindgen, and 4-tier Anti-NIH wheel-isolation architecture |
| **Normative Language** | The key words `MUST`, `MUST NOT`, `SHALL`, `SHOULD`, and `MAY` in this document are to be interpreted as described in [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |

## 1. Zero-`rustc` Primary Path Principle and `Rust-0` Demoted Role

1. **Zero-`rustc` Primary Compilation Path**: The Gift Core v1.0 compiler `MUST` lower directly from `GPQ-SSA` / MemIR to target backend IR or machine code; the primary compilation, optimization, linking, and verification paths `MUST NOT` depend on `rustc` or `cargo`.
2. **Demoted Role of `Rust-0`**: `Rust-0` `SHALL NOT` serve as a Core compilation backend. It is strictly demoted to an optional Zone C FFI glue generator (`gift bindgen --lang rust`) and an explicit opt-in ejection target (`giftc eject` / `--target rust0`) for bridging existing Rust ecosystem crates or exporting auditable three-zone Rust 2024 source code. The `Rust-0` emitter `MUST` execute mandatory static auditing across all three zones (`Zone A`/`Zone B`/`Zone C`) in Release mode (forbidding reliance on stripped `debug_assert!`), insert a compile-time `#[cfg(panic = "abort")] compile_error!(...)` guard in Zone C host glue so external workspaces cannot silently break the panic firewall, fail-closed reject modules with in-body `Secret<T>` operations (`E-OBS-SECRET-LEAK`), and cover the full fixed-width integer arithmetic matrix (including `Neg`, `DivU`, `RemU`, `Shl`, `ShrS`, `ShrU`, and `I8..I128`/`U8..U128`).
3. **Single Semantic Source of Truth & Observability Symmetry**: All primary-path backends `MUST` maintain bit-for-bit equivalent observable behavior under semantic red lines `R-01`..`R-04`; every implicitly inserted check or conversion `MUST` map accurately back to `GFTSPAN1` source spans via `DebugSideTable`.

## 2. Orthogonal 3-Axis MECE Backend Matrix and Target Hardware Hardening Policies

Compiler targets are strictly partitioned along three orthogonal MECE axes: **`ExecutionLane` × `TargetTriple` (ISA & OS triple) × `OutputContainer`**. Execution engines, target architectures, binary containers, and Tier 2 Profiles `MUST NOT` be conflated into a single flat enum.

### 2.1 `ExecutionLane` Orthogonal Matrix (6 Core Lanes + 1 Demoted Ejection + 2 Tier 2 Profiles)

| Axis 1: `ExecutionLane` | Tier & Role | Prod `Secret<T>` (`R-01`) | Depends on `rustc` | Allowed `TargetTriple` × `OutputContainer` | Wall-2 Gate 3 Verification Microkernel |
| :--- | :--- | :---: | :---: | :--- | :--- |
| **`Gfvm1Oracle`** | Core 1 (Bytecode VM / `port Sim` / Differential Oracle) | **`port Sim`/Test only** (hard-banned in prod) | `false` | `gfvm1-bytecode` × `GFVM1` | `UpqVm` + `diff_oracle` |
| **`CraneliftNative`** | Core 2 (Default Dev/Prod industrial native lane) | **Hard-banned** | `false` | `{x86_64,aarch64,riscv64}-{linux-gnu,linux-musl,windows-msvc,apple-darwin}` × `{Elf64Obj, CoffObj, Macho64Obj}` | `gift-mk-mach-{x86,a64,rv64}` |
| **`DirectLlvmProd`** | Core 3 (Feature-gated Safe-LLVM prod optimization lane) | **Hard-banned** | `false` | `{x86_64,aarch64,riscv64}-*` × `{Elf64, Pe64, Macho64}` (obeys `SL-01..SL-06`) | `gift-mk-mach-{x86,a64,rv64}` |
| **`DirectWasmDet`** | Core 4 (Zone A / Browser / Edge deterministic sandbox) | **Hard-banned** | `false` | `wasm32-{micro-client,wasip2}` × `Wasm32Det` | `gift-mk-mach-wasm` |
| **`DirectRv64Cert`** | Core 5 (Minimal embedded & formally certified lane) | **Hard-banned** (route to `DirectCtNative`) | `false` | `riscv64imac-unknown-none-elf` × `Elf64Exec` | `gift-mk-mach-rv64` |
| **`DirectCtNative`** | Core 6 (Dedicated cryptography & confidential-compute lane) | **Sole legal prod lane** | `false` | `{x86_64,aarch64,riscv64}-ct` × `.text.gift_ct` (`Elf64`/`Macho64`/`Coff`) | `gift-mk-crypto-ct` + `gift-mk-mach-*` (`ct_mode=true`) |
| **`Rust0Eject`** | Demoted optional (3-Zone Rust 2024 ejection & interop) | **Hard-banned** (opaque handles only) | `true` (downstream) | `rust2024-{single-crate,three-zone}` × `RustSource` | `gift-mk-src-za` + all-3-zone static audit |
| **`SpirvCompute`** | Tier 2 Profile (`profile-compute`) | **Hard-banned** | `false` | `spirv1.6-vulkan1.3` × `SpirvBinary` (and WGSL projection) | `gift-mk-gpu-spirv` |
| **`EmbeddedMmio`** | Tier 2 Profile (`profile-embedded`) | **Hard-banned** | `false` | `{thumbv7em,riscv32imac,riscv64imac}-none` × `ElfObj` | `gift-mk-mmio-svd` + `gift-mk-rtic-srp` |

### 2.2 Target Container and Hardware Hardening Invariants (`TargetHardeningPolicy`)

1. **`CraneliftNative` Industrial Native Contract**: The `object` container layer `MUST` completely cover `elf`, `macho`, and `coff` (supporting `linux-gnu`, `linux-musl`, `windows-msvc`, and `apple-darwin`). The backend `MUST` enable `enable_probestack = true`, enable `use_bti = true` and `sign_return_address = true` on AArch64, cover the full `ClifAbiTy` matrix (including `ZeroSized`, `I8..I128`, `F32`/`F64`, aggregates, and `IndirectSret`), strictly forbid unchecked or non-atomic global static BSS aggregate scratch buffers, and lower `TailCall` to a true tail call or explicitly reject it.
2. **x86-64 / AArch64 Hardware CFI (CET / BTI)**: The x86-64 native emitter and `CraneliftNative` `MUST` support emitting Intel CET `endbr64` (`F3 0F 1E FA`) at all function entries and indirect jump targets; AArch64 `MUST` support emitting ARMv8.5-A `bti c` / `bti jc`.
3. **PE64 (Windows) and Mach-O64 (macOS) Secure Container Contracts**:
   - PE64 executables `MUST` lay out a read-only import table (or `IMAGE_DLLCHARACTERISTICS_GUARD_CF` `0x4000`) and `.pdata` structured exception handling (SEH) tables to eliminate writable IAT hijack surfaces;
   - Mach-O64 (Apple Silicon 16 KiB page-aligned) `MUST` carry `LC_BUILD_VERSION`, the `CS_RUNTIME` code-signing flag, and strictly verify that `LC_CODE_SIGNATURE` satisfies `dataoff + datasize == bytes.len()`.
4. **RV64IM / RV64IMAC Deterministic Contraction**: The default baseline locks to `RV64IMAC` soft-float (`EF_RISCV_FLOAT_ABI_SOFT` + `SoftFloat-Det`); when the target does not declare `Zicclsm`, all memory accesses not statically proven naturally aligned `MUST` lower to byte-by-byte unaligned load/store sequences.
5. **Wasm-Det Linear Memory Cap and Dual-Profile Split (`WasmProfile`)**: `DirectWasmDet` `MUST` emit an explicit linear-memory upper bound (`maximum: Some(max_pages)`; `maximum: None` is forbidden), reject `Secret<T>` (`E-OBS-SECRET-LEAK`), lock Wasm 2.0 `trunc_sat` and canonical Quiet NaN, disable `0xFE` atomics and relaxed SIMD, and explicitly split size budgets into `WasmProfile::MicroClient { max_bytes: 16_384, max_pages }` (`< 16 KiB` micro-client budget) and `WasmProfile::StandardApp { max_pages }` (general bounded application).
6. **SPIR-V 1.6 Compute Shader Hardening**: The `SpirvCompute` emitter `MUST` fail-closed reject `Secret<T>`, dynamic heap allocation, and function recursion, and emit structured merge instructions (`OpSelectionMerge` `247` / `OpLoopMerge` `246`) at every branch/loop reconvergence point to pass `gift-mk-gpu-spirv` structured-CFG and barrier-consistency audits.

### 2.3 Six Safe-LLVM Hard Contracts for `DirectLlvmProd` (`SL-01`..`SL-06`)

1. **`SL-01` (Zero `undef`/`poison` Propagation)**: All local variables, padding bytes, and control-flow merge values `MUST` be explicitly zero-initialized or stabilized via `freeze`; `nsw`/`nuw`/`exact` `MUST NOT` be attached unless overflow freedom is statically proven.
2. **`SL-02` (Strict Ownership Aliasing)**: Aggressive C/C++ TBAA reordering is disabled; `noalias` is attached only to pointer parameters statically proven exclusive by MVS-2a.
3. **`SL-03` (Deterministic Floating-Point & Math Library Lock)**: `fast`/`nnan`/`ninf`/`nsz`/`arcp`/`contract`/`afn`/`reassoc` are disabled; implicit FMA contraction is forbidden; transcendental functions route uniformly to `gift-libm`.
4. **`SL-04` (Forward Progress & Barrier Preservation)**: Silent removal of polling loops via `mustprogress` is forbidden; `OpaqueBarrier` lowers to a protected semantic barrier immune to LICM/GVN/DSE elimination.
5. **`SL-05` (Zero-UB Arithmetic & Pre-Shift Guards)**: Full-path guards for `/`, `%`, `-x`, shifts, and float-to-int conversions are inserted prior to entering LLVM IR (see `R-03`).
6. **`SL-06` (Secret Data Isolation & Uneliminable Zeroization)**: The pipeline entrypoint hard-rejects all user-space `Secret<T>` domains; non-`Secret<T>` explicit wipes and runtime `SecretArena` raw page reclamation `MUST` lower to `llvm.memset.p0(..., isvolatile = true)` immediately followed by `OpaqueMemoryBarrier()`, never relying solely on `explicit_bzero` which LTO may inline away.

## 3. Semantic Equivalence Hard Red Lines (`R-01`..`R-04` Single Authoritative Numbering)

The following `R-01`..`R-04` numbering is the single authoritative specification across the entire repository; compiler code and architecture documents `MUST NOT` rebind `R-01`..`R-03` to `{OverflowPolicy, NaN, TrapCode}` or omit `R-04`.

### 3.1 `R-01`: Cryptographic Secret (`Secret<T>`) Routing Red Line & `G_CT` Downward Closure (`G-CT-1`..`G-CT-7`)

- **Permanent Hard Ban**: `Secret<T>` and any aggregate, slice, or closure environment containing `Secret<T>` `MUST NOT` enter `CraneliftNative` (including `TPDE`), `DirectLlvmProd`, `DirectWasmDet` (all AOT/JIT modes), `SpirvCompute`, `Rust0Eject`, or production `Gfvm1Oracle` (violations report `E-OBS-SECRET-LEAK`). Only `DirectCtNative` is permitted for production execution of `Secret<T>`; `Gfvm1Oracle` is permitted only for non-production `port Sim`/`Test` functional simulation stubs.
- **Cross-Function Downward Monomorphization Cloning & Upward-Inlining Ban**: Prior to any backend emission, the compiler `MUST` compute the **`G_CT` constant-time downward closure** across the entire `UpqModule` (including interprocedural `secret_param_mask` propagation):
  1. Any function whose signature contains `Secret<T>` or whose body invokes `.expose_scoped` is automatically tagged as a CT-tainted unit and placed in the dedicated `.text.gift_ct` section;
  2. If a pure helper function `h` is called by both a non-CT caller `f` and a CT caller `g`, the compiler `MUST` keep `h` in `.text` and downward-monomorphize a clone `h$ct` into `.text.gift_ct` for `Wall 2C v2` auditing;
  3. Upward inlining of any CT unit from `.text.gift_ct` into a non-CT caller is strictly forbidden (`E-OBS-SECRET-LEAK`).

| Rule | Side-Channel Class | Forbidden Operations in `.text.gift_ct` | Mandatory Safe Lowering |
| :--- | :--- | :--- | :--- |
| **`G-CT-1`** | Control-flow timing | Secret-tainted `Branch` / `Switch` / `JumpTable` | Branchless `CtSelect` (`cmov`/`csel` or bitmask selection with `OpaqueBarrier`) |
| **`G-CT-2`** | Cache & memory access | Secret-indexed `Load` **and `Store`**; untracked stack-spill taint laundering | Constant-address linear scan + `CtSelect`; joint register-and-stack-slot CFG taint fixed point |
| **`G-CT-3`** | ALU / FPU latency | Secret participation in `Div`/`Rem`, any floating-point op (`fdiv`/`fsqrt`/subnormals), or variable-cycle `Mul`/`Shift` | Constant-time Barrett/Montgomery reduction; floating-point forbidden in `.text.gift_ct` |
| **`G-CT-4`** | Indirect dispatch | Opaque `CallIndirect` / `port` / function-pointer calls inside `.text.gift_ct` (`E-CT-INDIRECT-CALL`) | Static `DirectCall` to downward-cloned `callee$ct` |
| **`G-CT-5`** | Trap/exception oracle | Secret-dependent overflow traps (e.g., `0 - i64::MIN`), div-by-zero, or out-of-bounds traps | Statically proven trap-free total branchless bit operations |
| **`G-CT-6`** | Call graph & inlining | Upward inlining of CT units into non-CT callers, or secret-dependent recursion depth | Hard `#[inline(never)]` `.text.gift_ct` section boundary; statically bounded loops only |
| **`G-CT-7`** | Microarchitectural residue | Returning without scrubbing secret registers and stack spill slots | Uneliminable epilogue `memset` + `OpaqueMemoryBarrier()` wipe before return |

### 3.2 `R-02`: Unaligned Memory Access, Soft-Float & Deterministic Math Library Red Line

- When `DirectRv64Cert` / `RV64IMAC` does not declare `Zicclsm`, all memory accesses not statically proven naturally aligned `MUST` lower to byte-by-byte unaligned load/store sequences; FPU-less targets forcibly use `SoftFloat-Det`.
- All primary-path backends link `gift-libm` built on [CORE-MATH](https://gitlab.inria.fr/core-math/core-math) (MIT, $\le 0.5\text{ ULP}$) and strictly adhere to the deterministic subset of [IEEE 754-2019](https://standards.ieee.org/standard/754-2019.html) (`roundTiesToEven`; canonicalizing Quiet NaN to `0x7FC0_0000`/`0x7FF8_0000_0000_0000` only at bit-observable boundaries `to_bits`/`is_sign_negative`/`is_sign_positive`/`signum`/`copysign`/`total_cmp`/`Display`/`Debug`/`GFABI1`/`GFCBOR1` without polluting hot loops; unifying `min`/`max` to IEEE `minimum`/`maximum`; forbidding implicit FMA and FTZ/DAZ; and saving/restoring `MXCSR`/`FPCR` across Zone C FFI boundaries).

### 3.3 `R-03`: Zero-UB Arithmetic, Overflow Trap Policy & Truncating Conversion Red Line

- All backends `MUST` enforce `OverflowPolicy::TrapOnOverflow` end-to-end (e.g., `CraneliftNative` lowering to `sadd_overflow`/`ssub_overflow`/`smul_overflow` + `trapnz`; `DirectWasmDet` and direct native emitters emitting explicit overflow guards), erasing checks only when a Wall-2 verified `VerifiedRange` certificate proves overflow freedom; silent wraparound without a certificate is strictly forbidden.
- Raw `/`, `%`, `-x`, shifts, and out-of-bounds slice accesses are guarded on all paths, uniformly raising deterministic `ArithFault (0x0010..0x0015)` traps (mapped uniformly to `Outcome4::HALT` across `GFABI1`) with zero hardware divergence; 128-bit double-word shifts `MUST` explicitly guard `k == 0` and `k == 64`.
- `DirectWasmDet` locks the Wasm 2.0 `trunc_sat` instruction family; saturating float-to-int conversion maintains bit-exact `NaN -> 0` equivalence across all backends.

### 3.4 `R-04`: `Outcome4`, ZST, `DetRng` & `OpaqueBarrier` Red Line

1. **`Outcome4` 24B Explicit `OutPtr` + `ZERO-PAD-INVARIANT`**: `Outcome4` is fixed at 24B (`align = 8`). All cross-`GFABI1` and fallible boundary functions returning `Outcome4` write back via a caller-supplied explicit `OutPtr`; all backends forcibly zero-fill (`0x00`) padding bytes of structs/enums crossing `GFABI1` or observable bytewise.
2. **Internal ZST Erasure + `GFABI1` 1B Sentinel (Including Exported Struct Fields)**: Physical slot erasure of `ZstImmortal` before backend codegen applies strictly to internal Gift ABI paths (`ZstLinear` obeys late erasure). Whenever crossing `GFABI1` (including standalone params/returns and **ZST fields inside `GFABI1`-exported structs**), backends `MUST` match `07` §3.3.3 by materializing a 1B `0x00` sentinel (`size=1, align=1`, included in `ZERO-PAD-INVARIANT` zeroing ranges) bound to a unique static read-only no-op `VWT`, never collapsing interior struct ZST fields to 0 bytes; raw `ZstLinear` is permanently forbidden across `GFABI1` (`E-ABI-LINEAR-ZST-FORBIDDEN`).
3. **Globally Unique `DetRng` (`ChaCha12`)**: All backends and runtimes lock `port DetRng` exclusively to 12-round `ChaCha12`, forbidding substitution with OS `rand()` or hardware RNG instructions.
4. **Universal `OpaqueBarrier` Contract**: All backends provide uniform `OpaqueBarrier(val)` and `OpaqueMemoryBarrier()` primitives preventing constant propagation, CSE, DSE, and reordering across the barrier.

## 4. Register Allocation Tier Boundaries (Chordal LexBFS-PEO vs George-Appel IRC vs `regalloc2`)

Backend register allocation is strictly tiered by execution lane, eliminating cross-architecture hardcoding and call-clobber bugs:

| Target Lane & Architecture | Allocator Engine & Fallback | `RegClass::Gpr` Callee-Saved | `RegClass::Gpr` Caller-Saved (Non-Arg) | `RegClass::FpSimd` Register Bank | Live-Across-Call Constraint (`live_across_call`) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`CraneliftNative`** | Industrial **`regalloc2`** | Target ABI native | Target ABI native | Target ABI native | Native ABI clobber mask |
| **`DirectCtNative` / `DirectRv64Cert` (x86-64 SysV)** | **Chordal LexBFS-PEO** ($\chi \le K$) → **George-Appel IRC** (with iterative spill rewrite) | `rbx, r12..r15` (5) | `r10, r11` (2) + scratch `r8, r9` | `xmm0..xmm15` | `live_across_call` restricted strictly to `callee_saved` |
| **`DirectCtNative` (AArch64 AAPCS64)** | **Chordal LexBFS-PEO** → **George-Appel IRC** | `x19..x28` (10) | `x9..x15` (7) | `v8..v15` (callee), `v0..v7, v16..v31` | `live_across_call` restricted strictly to `x19..x28` / `v8..v15` |
| **`DirectCtNative` / `DirectRv64Cert` (RV64 LP64)** | **Chordal LexBFS-PEO** → **George-Appel IRC** | `s0..s11` (12) | `t0..t6` (7) | None (`SoftFloat-Det`) / `fs0..fs11` | `live_across_call` restricted strictly to `s0..s11` |

- **ISA-Parameterization Iron Law**: `crates/gift-codegen/src/regalloc.rs` serves solely as a `TargetRegFile`-parameterized facade delegating to `ssa_graph_color.rs` (Chordal LexBFS-PEO + George-Appel IRC); reusing x86-64 register-number arrays for AArch64 or RV64 is strictly forbidden.
- **Register-Class & Call-Clobber Invariant**: `Location::Reg { class: RegClass, hw_id: u8 }` strictly separates `Gpr` from `FpSimd`; interference-graph construction `MUST` record the set `live_across_call` of all SSA nodes live across `Call`/`CallIndirect` and forbid assigning any caller-saved register during coloring/selection; when a graph is not $K$-colorable, IRC `MUST` iterate spill rewriting until convergence.

## 5. Polyglot Bindgen Matrix and Bidirectional Transitive `Secret<T>` Fail-Closed Red Line

### 5.1 Normative Binding Target Matrix

| Target (`giftc bindgen --lang`) | Implementation Module | Output Container / ABI | Primitive Coverage | Bidirectional & Transitive `Secret<T>` Policy | `Outcome4<T>` Projection |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`rust`** | `rust_bindgen.rs` | `GFABI1` `#[repr(C)]` | Full fixed-width (`Unit`, `Bool`, `I8..I128`, `U8..U128`, `F32`/`F64`, `Str`, `Slice`/`Array`, etc.) | Fail-closed blocks direct and transitive `Secret<T>` in exported params and returns (`E-ABI-SECRET-EXPORT`); opaque handles forbid `Copy`/`Clone`/`Debug`/`Eq`/`Hash` (`E-SEC-FORBIDDEN-IMPL`) with mandatory uneliminable `Drop` zeroization | `Result<T, Outcome4Abi>` (24B) |
| **`ts`** | `polyglot_bindgen.rs` | Read-only `.d.ts` | Full fixed-width (`number`/`bigint`/`string`/`Uint8Array`) | Fail-closed blocks direct/transitive `Secret<T>` params and returns; secret fields redacted with `toJSON(): never` | `Outcome4<T, Outcome4Error>` |
| **`python`** | `polyglot_bindgen.rs` | Python 3.11+ `.py` | Full fixed-width (`int`/`float`/`str`/`bytes`) | Fail-closed blocks direct/transitive `Secret<T>` params and returns; accessing secret fields raises `PermissionError` | `Outcome4[T, Outcome4Error]` |
| **`wit`** | `polyglot_bindgen.rs` | Component Model `.wit` | Full fixed-width (`s8..u64`, `f32`/`f64`, `tuple<u64,u64>`) | Fail-closed blocks direct/transitive `Secret<T>` params and returns; opaque `resource secret-handle` | Preserves per-signature generic `result<T, outcome4-err>` (never erased to `list<u8>`) |
| **`c`** *(planned)* | Unimplemented (deferred) | `GFABI1` C11 `.h` | `stdint.h` + `_Static_assert` | Docs and comments `MUST NOT` claim C `.h` or Swift binding support prior to implementation | `gift_outcome4_t` (24B) |

### 5.2 Bidirectional Transitive Closure Validation Invariant for `Secret<T>`

Before emitting any cross-language binding, every bindgen generator `MUST` execute a cycle-safe transitive-closure fixed-point computation (`compute_transitive_secret_types`) over the `UpqModule` type graph: any type with `is_secret == true` or directly/indirectly containing a secret field or variant is added to `secret_ids`. Any exported function whose **any parameter type (`param_types`) or return type (`ret_type`)** intersects `secret_ids` `MUST` fail-closed reject (`E-ABI-SECRET-EXPORT`), preventing return-only checks or shallow wrapper bypasses.

## 6. 4-Tier Anti-NIH Wheel-Isolation Constitution (+ Non-Prod Test Tier) & Glue Red Line

The entire repository and ejected outputs adopt the unified **4 production isolation tiers + 1 non-production test tier** classification below; parallel numbering schemes are forbidden, and all third-party dependencies `MUST` use 100% commercially permissive open-source licenses (MIT / Apache-2.0 / Unicode-3.0; violations report `E-LIC-FORBIDDEN`) with `default-features = false` by default.

| Normative Tier | Domain & Trust Boundary | External Dep Cap | `unsafe` Isolation Policy | `default-features` | Representative Audited Wheels |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **`Tier0ZeroDep`** | **Wall-2 TCB** (`gift-tcb-core`, 12 microkernels, `gift-verdict-mux`, `gift-verifier`) **+ ejected Zone A (`core_domain`) and Zone B (`app_workflow`)** | **Strictly `0`** | `#![forbid(unsafe_code)]` (`#![no_std]` libs) | N/A (`0` deps) | None (physically air-gapped zero-dep island) |
| **`Tier1AuditedPrimitive`** | **Zone C pure crypto/memory/OS low-level primitives** and audited isolation bridge crates | Audited `#![no_std]` / minimal primitives only | `#![forbid(unsafe_code)]` everywhere except audited secret-memory & FFI isolation bridges | **`false`** (explicit features only) | `blake3`, `subtle`, `zeroize`, `hmac`, `sha2`, `getrandom`, `crc32fast`, `compiler-builtins`, `allocator-api2`, [CORE-MATH](https://gitlab.inria.fr/core-math/core-math) |
| **`Tier2CompilerTooling`** | **Wall 1 compiler, backends, IR, LSP, CLI & ops tooling** (feature-gated, preserving `--no-default-features` bootstrap fallback) | Audited industrial compiler wheels; **strictly banned from Wall 2 & ejected Zone A/B/C** | First-party Gift code `#![forbid(unsafe_code)]` | **`false`** (explicit features only) | `cranelift-{codegen,frontend,module,object}`, `target-lexicon`, `object`, `wasm-encoder`, `wasmparser`, `egg`, `logos`, `rowan`, `salsa`, `lsp-server`, `lsp-types`, `serde`, `serde_json`, `toml`, `clap`, `miette`, `pubgrub`, [`gimli`](https://github.com/gimli-rs/gimli), [LLVM `lld`](https://lld.llvm.org/) / [`wild`](https://github.com/wild-linker/wild), [`musl`](https://musl.libc.org/about.html) |
| **`Tier3ZoneCRuntime`** | **Ejected Zone C (`host_runtime`) & `gift-runtime` host adapters** | Pruned precisely by static `EffectRow` & type info; **banned from Wall 2, Zone A, Zone B** | Gift glue `#![forbid(unsafe_code)]`; wrapped by Zone C firewall | **`false`** (explicit features only) | `tokio`, `reqwest`, `tonic`, `sqlx`, `rustls`, `jsonwebtoken`, `ciborium`, `rust_decimal`, `jiff`, `cap-std`, `httparse`, `signal-hook` |
| **`Tier4DevTestOnly`** *(non-prod)* | `[dev-dependencies]` only (property testing, fuzzing, differential & CT benchmarks) | **Strictly banned from any prod `[dependencies]`**; injected only when `Test` effect is explicitly declared | N/A (test only) | Explicitly declared | `proptest`, `dudect-bencher` |

- **Type-Driven Pruning & Glue Budget Red Line**: Zone C wheel planning `MUST` be driven by `IrTypeInfo` (e.g., `is_secret`, exact `Decimal` types) and declared `EffectRow`s, never by type-name substring heuristics (such as `contains("secret")` or `contains("ledger")`). Total infrastructure glue source stays strictly **`< 3,000 LOC`**; for identical source, the `.text` and `.rodata` SHA-256 digests of full-debug and `--strip-debug` builds `MUST` be 100% byte-for-byte identical.

## 7. OS Survival Semantics and Low-Level Runtime Contract

1. **Explicit Fallible Allocation (`TryAlloc` / `allocator-api2`)**: All heap-allocation entrypoints expose explicit error returns and `MUST NOT` default to `abort()`.
2. **Stack-Overflow Protection (`sigaltstack` + Guard Page)**: Every thread maps at least one unreadable/unwritable Guard Page at the bottom of its stack and registers an independent `sigaltstack` (recommended $\ge 64\text{ KiB}$); on stack overflow, the handler emits diagnostics using only async-signal-safe primitives combined with `.gift_causal_unwind` and exits. Zone A static stack frames exceeding 16 KiB report `E-MEM-STACK-OVERFLOW`.
3. **`SIGTERM` Signal Coordinator Thread, `ACTIVE_CT_LEASES` Quiescence Barrier & Zero-Before-Exit Lossless Shutdown**: The business ring **`Ring_Biz`** and persistence ring **`Ring_Wal`** are physically isolated. At process startup, before spawning any worker threads, the main thread `MUST` call `pthread_sigmask(SIG_BLOCK, ...)` to mask `SIGTERM`/`SIGINT` (inherited by all child threads), and a dedicated non-blocking signal-coordinator thread (`signalfd` / `kqueue EVFILT_SIGNAL` / `sigwait`) receives `SIGTERM`, immediately halting new `Ring_Biz` requests and canceling cancelable business tasks while **never interrupting `Ring_Wal` flushes inside `NoCancelRegion`**. Over the global static fixed-slot pool **`SECRET_ARENA_REGISTRY`** (pooled for runtime reuse, **never `munmap`'d at runtime**), shutdown first awaits the **`ACTIVE_CT_LEASES == 0` quiescence barrier** (preventing zeroization of plaintext actively held by a running CT thread), then performs byte-by-byte uneliminable zeroization + `OpaqueMemoryBarrier()` + `munlock`, and calls `_exit(0)` (`SecretArena` is permanently exempt from `LEAK_ON_EXIT`). Inside emergency `SIGSEGV`/`SIGBUS` `sigaltstack` handlers, only pure async-signal-safe zeroization + `OpaqueMemoryBarrier()` + `_exit` execute (never calling non-AS-safe `munlock`).
4. **OS Protection for Secret Memory**: The runtime allocates page-aligned `SecretArena` slabs (default 64 KiB, registered in `SECRET_ARENA_REGISTRY`) for `Secret<T>`, applying `MADV_DONTDUMP`, `MADV_WIPEONFORK` (`minherit(..., INHERIT_ZERO)` on macOS/BSD to block `fork()` plaintext inheritance), `mlock`, and uneliminable `zeroize`. If `mlock` returns `ENOMEM`/`EPERM`, production strict mode fails closed while non-strict dev mode emits a structured audit warning.

## 8. Tier 2 Vertical Backend Mount Points (Profile Isolation)

The following backend mount points belong strictly to Tier 2 Profiles and `MUST NOT` pollute Tier 0 Core:
1. **`profile-compute` (VLA-SIMD / GPU SPIR-V & WGSL)**: Vector-length-agnostic lowering for ARM SVE/RVV and SPIR-V 1.6 / WGSL GPU compute-kernel lowering via `naga` or zero-dep `crates/gift-codegen/src/spirv_emit.rs` (zero dynamic heap allocation, zero recursion, mandatory structured CFG merges, `Secret<T>` forbidden).
2. **`profile-embedded` (`port Mmio` + [`RTIC`](https://rtic.rs/)/SRP)**: Typed memory-mapped I/O ports (exact bit width, non-coalesceable, hardware-barrier protected) and Stack Resource Policy (SRP) single-stack static-priority preemptive scheduling.

## 9. `v0.2.0` Implemented Optimization Pipeline, Multi-Target Emitters & Differential Verification Matrix

The tables below map the repository's implemented mid-end optimization, backend codegen, and differential verification modules; see the [Toolchain Reference](../docs/reference/TOOLCHAIN.md) for current CLI commands and build targets, and [Trust Boundary](../TRUST_BOUNDARY.md) for active differential and certification coverage.

### 9.1 `gift-ir` GPQ-SSA Mid-End Optimization & Representation Synthesis Pipeline (8 Modules)

| Implemented Module | Algorithm & Determinism Contract |
| :--- | :--- |
| `crates/gift-ir/src/egraph.rs` | **Fuel-Bounded E-Graph**: Path-compressed Union-Find + `BTreeMap` hashconsing + congruence closure (`rebuild`), eliminating phase-ordering issues for pure integer/bitwise/comparison expressions |
| `crates/gift-ir/src/sccp_gvn_licm.rs` | **SCCP / GVN / LICM**: Wegman-Zadeck sparse conditional constant propagation (fail-closed on overflow/div-by-zero), global value numbering, and loop-invariant code motion |
| `crates/gift-ir/src/sea_of_nodes_gcm.rs` | **Click GCM**: Cliff Click Sea-of-Nodes global code motion (Schedule-Early / Schedule-Late / minimum-loop-depth placement under dominator-tree and natural-loop depth) |
| `crates/gift-ir/src/liveness_layout.rs` | **Sparse Liveness + Pettis-Hansen + Cache-Line Packer**: Sparse backward liveness with `.clone() -> move` lowering, Pettis-Hansen hot-path basic-block layout, and 64B cache-line struct packing |
| `crates/gift-ir/src/polyhedral_vec.rs` | **GCD / Banerjee + SLP**: Exact `i128` Euclidean GCD and Banerjee inequality affine loop-dependence analysis + deterministic superword-level parallelism (SLP) vectorization planning |
| `crates/gift-ir/src/ipo_inliner.rs` | **Tarjan SCC + 32 KiB L1i IPO**: Deterministic call-graph Tarjan strongly connected component detection (direct/mutual recursion) and 32 KiB L1i instruction-cache-budgeted inliner |
| `crates/gift-ir/src/structurizer.rs` | **CFG-to-AST Structurizer**: Structured control-flow reconstruction from flat `GPQ-SSA` basic blocks using dominator trees, post-dominator merge points, and natural loops |
| `crates/gift-ir/src/repr_synth.rs` | **Auto Bit-Width & Wire-Tag Synthesis**: Automatically narrows minimum sound machine integer bit-widths from proven closed intervals `[lo, hi]` and deterministically synthesizes stable wire tags |

### 9.2 `gift-codegen` Zero-`rustc` Multi-Target Code Generation, Allocation & Bindgen Matrix

| Implemented Module | Target Platform / Algorithm & Contract |
| :--- | :--- |
| `crates/gift-codegen/src/cranelift_backend.rs` | **`CraneliftNative`**: Cranelift CLIF + `regalloc2` + `object` multi-target native object emission |
| `crates/gift-codegen/src/regalloc.rs` + `ssa_graph_color.rs` | **ISA-Parameterized `TargetRegFile` Facade + Chordal LexBFS-PEO / George-Appel IRC**: Allocates per target register file and `RegClass`, forcing `live_across_call` onto callee-saved registers |
| `crates/gift-codegen/src/ct_closure.rs` | **`G_CT` Constant-Time Downward Closure**: Enforces `G-CT-1..G-CT-7` static side-channel auditing and dual-caller `callee$ct` monomorphization cloning |
| `crates/gift-codegen/src/simd_native.rs` | **x86 AVX2 / AArch64 NEON**: x86-64 SSE2 and 2B/3B VEX-encoded 256-bit AVX2 + AArch64 NEON 128-bit native machine-code emission and direct `SlpPack` lowering bridge |
| `crates/gift-codegen/src/persisted_cps_emit.rs` | **`GFCPS1` + Axiom A2**: Zero-heap `#![no_std]` `PersistedCps` resumable state-machine emitter with `b"GFCPS1\0\0"` magic, epoch tag, IEEE CRC-32, and Axiom A2 cross-epoch migration lenses |
| `crates/gift-codegen/src/x86_64.rs` + `elf64.rs` + `pe64.rs` | **x86-64 Native (Linux ELF64 / Windows PE32+)**: SysV AMD64 / Win64 assembler and standalone ELF64 and Windows CUI PE32+ (`.exe`) emitters |
| `crates/gift-codegen/src/aarch64.rs` + `macho64.rs` | **AArch64 Native (Linux ELF64 / macOS ARM64 Mach-O64)**: ARMv8-A fixed 32-bit instruction emitter + Linux ELF64 and 16 KiB page-aligned Apple Silicon Mach-O64 emitters |
| `crates/gift-codegen/src/riscv64.rs` | **RISC-V 64 Native (Linux ELF64)**: `RV64IM`/`RV64IMAC` fixed 32-bit encoder, Linux RV64 ELF64 emitter, and structural validator |
| `crates/gift-codegen/src/wasm_emit.rs` | **Wasm-Det (`.wasm`)**: Zero-dependency deterministic WebAssembly binary module compiler (bounded linear memory, deterministic Relooper, and dual `WasmProfile`) |
| `crates/gift-codegen/src/spirv_emit.rs` | **SPIR-V 1.6 (`.spv`)**: Zero-dependency deterministic SPIR-V 1.6 (`0x07230203` / `0x00010600`) compute-shader compiler and structural validator |
| `crates/gift-codegen/src/abi_gfabi1.rs` | **`GFABI1` Layout Calculator**: No-reorder / no-niche layout, interior and boundary ZST 1B `0x00` sentinels, and `ZERO-PAD-INVARIANT` zeroing ranges |
| `crates/gift-codegen` (`Rust-0` 3-Zone Ejection) | **Demoted Optional `Rust-0` Emitter**: Outputs three-zone Rust 2024 source, integrates Wall-2 `VerifiedRange` proof erasure, and runs all-3-zone Release static auditing |
| `crates/gift-codegen/src/rust_bindgen.rs` | **Rust 2024 `GFABI1` Bindgen**: Zone B/C `#![forbid(unsafe_code)]` host interop binding generator with bidirectional transitive `Secret<T>` checking |
| `crates/gift-codegen/src/polyglot_bindgen.rs` | **Polyglot Bindgen (TS / Python / WIT)**: Deterministically generates TypeScript `.d.ts`, Python 3.11+ `.py`, and generic `result<T, outcome4-err>` `.wit` interfaces |

### 9.3 Wall-2 Proof Erasure and 3-Way Bit-Exact Differential Verification (2 Modules)

| Implemented Module | Verification & Differential Contract |
| :--- | :--- |
| `crates/gift-verify/src/range_cert.rs` | **Wall-2 `VerifiedRange` `i128` Proof Erasure**: Runs deterministic fail-closed exact `i128` closed-interval propagation and branch-guard refinement over `UpqFunctionArena`, producing `VerifiedRange` certificates enabling backends to safely erase redundant overflow/bounds checks |
| `crates/gift-runtime/src/diff_oracle.rs` | **3-Way Bit-Exact Differential Oracle + `ddmin`**: Compares `exit_code` and `stdout` bit-for-bit across unoptimized `UpqVm`, optimized `UpqVm`, and an optional third external native execution lane (e.g., ELF64), running deterministic `ddmin` minimization on any divergent counterexample |
