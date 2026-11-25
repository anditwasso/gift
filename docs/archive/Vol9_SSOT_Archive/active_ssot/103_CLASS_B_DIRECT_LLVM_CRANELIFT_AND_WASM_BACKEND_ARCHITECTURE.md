# 103. Class B Swappable Codegen Backends: Direct LLVM 20+, Cranelift Fast Dev JIT, and WasmGC / WASI 0.3 Architecture (Gift v1.5 / v2.0)

> **Document ID:** `103_CLASS_B_DIRECT_LLVM_CRANELIFT_AND_WASM_BACKEND_ARCHITECTURE.md`  
> **Milestone:** Milestone 43 — Class B Swappable Internals, Track B1 (Pure Design & Formal Architecture Only — Zero Implementation Code)  
> **Status:** `CLASS-B-NORMATIVE` — Post-v1.0 Swappable Backend Specification (`Gift v1.5 / v2.0`, strictly downstream of frozen `edition = "2026"` Class A)  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Normative Class A Upstream Anchors (Zero-Mutation Boundary):**  
> - `46_FULL_STACK_IR_ARCHITECTURE_HIR_CIR_MEMIR_M0ANF.md` (5-Tier IR, `L1-MemIR`, `M0-ANF`, `GFIR1` binary IR container)  
> - `47_BACKEND_STRATEGY_RUST0_VS_LLVM_CRANELIFT_C23_WASM.md` (v1.0 Pareto Lock: `Rust-0 + gift-vm`, Hardened Stripping Profile, `GFTSPAN2`)  
> - `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md` (Salsa 2022 4-hash early-cutoff, `GFI1 v2` interface schema)  
> - `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md` (Memory layout, niche rules, `CoreErr`, 5-arg `core_m0` ABI, stack bounds)  
> - `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md` (Dual-mode `tokio`/`SimRuntime` parity, `GFTREC01` flight recorder)  
> - `53_GIFT_VM_GFVM1_AND_P375_CONST_REFLECT_FORMAL_AUDIT.md` (`GFVM1` 16B ISA, weighted fuel `WCF_upper`, Path C DDC oracle)  
> - `94_FORMAL_MVS2A_OWNERSHIP_STACK_BOUND_AND_PERCEUS_PROOF.md` (MVS-2A uniqueness invariants `MEM-I1..I8`, `CowArc` Perceus equivalence)  
> - `99_FORMAL_COMPILER_PASS_SIMULATION_AND_SEMANTIC_PRESERVATION.md` (CompCert-style LTS $\Sigma_{\text{obs}}$, Theorems `S0`–`S7`)  
> - `100_FORMAL_SECURITY_IFC_TINI_AND_CONSTANT_TIME_PROOF.md` (Mode 3 IFC, Theorem `S3` constant-time leakage freedom, `BINSEC/Rel`)  
> **Class A Immutability Proof:** **`+0` global keywords** (`30`), **`+0` `@` tokens** (`0`), **`+0` EBNF productions** (`169`), **`+0` changes to `GFC1 v2` / `GFI1 v2` / `GSP2` / `GFCBOR1` / `GFIR1` wire formats**, **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB**, **Zero `.rs` / `.c` / `.wat` implementation code**.

---

## 0. Executive Overview & The Class A / Class B Architectural Firewall

Gift v1.0 (`Docs 01–102`, `ADR-001..ADR-122`) permanently freezes **Class A**: the surface grammar, typing/effect/ownership semantics, `L1-MemIR` / `M0-ANF` / `GFIR1` IR contracts, Wall 2 `{syn, sha2}` verification, and all wire formats (`GFC1 v2`, `GFI1 v2`, `GSP2`, `GFCBOR1`, `GFTREC01`, `GFTSPAN2`). In v1.0, production AOT compilation is served by **`Rust-0 -> rustc -> LLVM`** and interactive dev/plugin/oracle execution by **`gift-vm` (`GFVM1`)** (`Doc 47`).

**Milestone 43 Track B1** specifies the **Class B Swappable Backend Ecosystem** for Gift v1.5 and v2.0. Every backend in this specification plugs cleanly beneath the frozen `GFIR1` (`L1-MemIR` + `M0-ANF`) seam with **zero frontend coupling** and **zero Class A drift**:

```text
  ══════════════════════════════════════════════════════════════════════════════
  CLASS A (FROZEN v1.0 — ZERO CHANGES PERMITTED)
  .gift (169-prod LL(2)) -> L0-HIR -> L1-CIR -> L1-MemIR + M0-ANF -> GFIR1 (.gfir)
                                                   │          │
                                             GFI1 v2      GFC1 v2 / GSP2
  ═════════════════════════════════════════════════╪══════════╪═════════════════
                         CANONICAL CLASS B PLUG-IN SEAM (GFIR1 + GFI1 v2)
         ┌──────────────────┬──────────────────────┼──────────────────────┬───────────────────┐
         ▼                  ▼                      ▼                      ▼                   ▼
  [v1.0 Prod Default] [v1.0 Dev/Oracle]     [v1.5 Track B1.1]      [v2.0 Track B1.2]   [v1.5/2.0 Track B1.3]
   Rust-0 -> rustc     gift-vm (GFVM1)      Cranelift Fast JIT     Direct LLVM 20+     WasmGC / WASI 0.3
   -> LLVM + Wall 2    <= 50 ms / DDC       < 100 ms Native Dev    LTO + PGO + BOLT    Component Model Edge
   ({syn, sha2})       Path C Oracle        + GFTREC01 Tracing     + MVS-2A noalias    + Auto-WIT from GFI1
                                                                   + CT asm + BINSEC   + Deterministic Fuel
         │                  │                      │                      │                   │
         └──────────────────┴──────────────────────┴──────────────────────┴───────────────────┘
                                                   │
                                                   ▼
                  5-WAY OBSERVABLE-TRACE EQUIVALENCE & PATH C DDC GATE (Section 4)
             Bit-Exact: GFCBOR1 Outputs + BLAKE3("GIFT:VM:TRACE:V1\0") + GFTREC01 + GSP2
```

### 0.1 Lifecycle Positioning & Zero-Regret Complementarity

| Backend | Target Horizon | Primary Role | Compile Latency (Incremental) | Peak Runtime Perf | Trusting-Trust / DDC Lineage | Wall 2 `{syn, sha2}` Status |
| :--- | :---: | :--- | :---: | :---: | :--- | :--- |
| **`Rust-0 -> rustc -> LLVM`** | **v1.0** *(Prod Default)* | Primary full-stack AOT (Zone A/B/C + native Rust crates) | `0.8–3.0 s` warm | `1.00x` baseline | Path A (`rustc` + LLVM) | **Direct Native** (verifies `Rust-0` `core_m0` AST) |
| **`gift-vm` (`GFVM1`)** | **v1.0** *(Dev / Oracle)* | `<= 50 ms` dev/DST, `GFPLG1` hot-reload plugins, `P3.75 const`, Path C oracle | `<= 50 ms` | `0.05–0.15x` | Path C (Zero-`rustc`, Zero-LLVM, `#![forbid(unsafe_code)]`) | Exempt (VM verifier + static `WCF_upper`) |
| **`Cranelift` (`L1-MemIR -> CLIF`)** | **v1.5** *(Fast Native Dev)* | Sub-100ms native JIT/AOT for heavy `@dst` fuzzing, benchmarks & hot-reload native plugins | `20–90 ms` | `0.70–0.85x` | Path B-Direct (Zero-`rustc`, Zero-LLVM, Pure Rust CLIF) | Dual-artifact via `Rust-0` + Path C DDC |
| **`Direct LLVM 20+` (`L1-MemIR -> LLVM IR`)** | **v2.0** *(Opt-In Ultra-Perf)* | Maximum-throughput Zone A/B compute kernels (`noalias` from MVS-2A, Thin/Fat LTO, PGO, BOLT, hard CT barriers) | `1.5–8.0 s` (dev) / full LTO+BOLT (CI) | `1.02–1.12x` *(via MVS-2A `noalias` + BOLT)* | Path A-Direct (Zero-`rustc`, LLVM 20+ direct) | Dual-artifact `M0-ANF` parity + `BINSEC/Rel` gate |
| **`WasmGC / WASI 0.3`** | **v1.5–v2.0** *(Edge / Browser)* | Portable multi-tenant edge workers, browser execution, sandboxed Zone A/B Component Model modules | `40–150 ms` | `0.65–0.85x` (Linear) / `0.55–0.75x` (GC) | Path E (Independent Wasm runtime: Wasmtime / V8 / SpiderMonkey) | Wasm linear validator + static `WCF_upper` fuel |

### 0.2 Class A Wire-Format Zero-Mutation Guarantee

No Class B backend may alter, extend with mandatory fields, or reinterpret any frozen Class A wire format:
1. **`GFC1 v2` (Proof Certificates):** Proof obligations remain strictly tied to `M0-ANF` semantics (`Doc 95`). Direct LLVM / Cranelift / Wasm backends never require Wall 2 (`{syn, sha2}`) to parse LLVM IR, CLIF, or Wasm; for Zone A high-assurance certification, `Rust-0` + Wall 2 certifies the `M0-ANF` artifact and Path C DDC proves bit-exact equivalence with the Class B backend binary.
2. **`GFI1 v2` (Module Interface):** `GFI1 v2`'s 4-hash Salsa incremental digests (`SignatureHash`, `BodyHash`, `WireHash`, `ProofHash`) and `SchemaWireManifest` (`#N` field tags, `wire_name`, ACI `ErrorUnion`, `EffectRow`) are consumed read-only to drive Salsa per-function Cranelift caching and automatic WIT generation.
3. **`GSP2` (Durable CPS Snapshots) & `GFCBOR1` (Canonical Wire Codec):** Every backend serializes `PersistedCps` frame locals (`frame_locals(p) = live_in*[b_res] \ {r}`) and `CpsTenantHeader` MACs in bit-identical `GFCBOR1` (RFC 8949 CDE) layout, ensuring a workflow suspended on `Rust-0` can resume seamlessly on `Direct LLVM 20+`, `Cranelift`, `Wasm`, or `gift-vm`.

---

## 1. Track B1.1 — Cranelift Fast Dev JIT Backend (`L1-MemIR -> CLIF`)

### 1.1 Architectural Mandate & Complementarity with `gift-vm`

While `gift-vm` (`GFVM1`) achieves `<= 50 ms` edit-run turnaround for unit tests and light `@dst` runs, heavy deterministic simulation workloads (e.g., `100,000`-seed `@dst` chaos campaigns, large `BoundedMap` stress tests, or hot-reloaded compute-intensive dev servers) hit the `~10–25 ns/op` interpreter ceiling. The **Cranelift Fast Dev JIT Backend** fills the exact gap between `gift-vm` (`<= 50 ms`, `0.1x` speed) and `Rust-0 -> rustc -> LLVM` (`1–3 s`, `1.0x` speed):

- **Target Latency Budget:** **`< 100 ms` end-to-end incremental rebuild + JIT link** for a typical 1–5 function edit (`P0..P4` Salsa incremental `< 15 ms`, `L1-MemIR -> CLIF` lowering `< 10 ms`, Cranelift ISel + RegAlloc2 `< 35 ms`, in-memory GOT/PLT reloc patch `< 5 ms`, total `~65 ms`).
- **Pure-Rust Zero-C++ TCB:** Uses `cranelift-codegen` + `cranelift-jit` + `cranelift-object` (pure Rust, auditable via `cargo-vet`), providing **zero-LLVM, zero-`rustc`** native execution on `x86_64`, `aarch64`, and `riscv64`.
- **No Unchecked Speculative Optimizations:** Dev JIT disables aggressive alias-based hoisting and loop vectorization by default (`opt_level = speed_and_size` or `none` for instant compile), prioritizing deterministic lowering fidelity and `GFTREC01` debuggability.

### 1.2 Incremental Salsa-2022 Per-Function Compilation & JIT Patching

Cranelift integrates directly with `GFI1 v2`'s 4-hash early-cutoff architecture (`Doc 48`):

```text
  Salsa 2022 Query Graph (Per-Function Granularity)
  ┌─────────────────────────────────────────────────────────────────────┐
  │  1. Function Edit -> Recompute L1-MemIR for changed DefId only      │
  │  2. Check GFI1 v2 Hashes:                                           │
  │     • SignatureHash unchanged? -> Keep existing ABI stub & callers  │
  │     • BodyHash changed?        -> Re-lower ONLY changed MemFn       │
  │  3. Lower MemFn -> CLIF Function (parallel across Rayon workers)    │
  │  4. Compile CLIF -> Relocatable Machine Code Slab (RW -> RX page)   │
  │  5. Atomic Trampoline Swap:                                         │
  │     • Update indirect dispatch slot in GiftJitDispatchTable         │
  │     • Zero re-linking of untouched functions or Zone B/C host libs  │
  └─────────────────────────────────────────────────────────────────────┘
```

- **ABI Stability Across Hot Patches:** Every JIT-compiled Gift function uses a fixed internal calling convention (`gift_fastcc`: SysV/AAPCS64 register-mapped for scalars + explicit hidden `sret` pointer for aggregates `> 16 B`, plus dedicated pinned context register `vmctx` holding `{ *mut GftRec01Cursor, *mut FuelCounter, *const HostTrampolineTable }`).
- **Solving the Zone B/C Rust Crate ABI Wall (Law 10 Compliance):** Unlike a production Direct LLVM backend that must link arbitrary monomorphized Rust crates, the Cranelift Dev JIT executes **Zone A (`M0-ANF`) and Zone B (`L1-MemIR`)** directly in native JIT code while routing **Zone C / external host effects (`SeamCall`, `CpsYield`, `RelPlan`, `tokio`/`SimRuntime` effects)** through a precompiled, static **`gift-runtime-dev` Host Trampoline Table** (`~35` fixed `extern "C"` entry points indexed by `OpIdx`, passing `GFCBOR1` or flat `#[repr(C)]` descriptors). This keeps FFI glue under `~1,200 LOC` while giving `100%` access to `SimRuntime` and `tokio`.

### 1.3 `L1-MemIR -> CLIF` Lowering Specification

Every `L1-MemIR` construct lowers deterministically with **strict left-to-right evaluation order** (`Doc 91 §2.2`):

| `L1-MemIR` / `M0-ANF` Construct | Exact CLIF Lowering Rule | Semantic Guarantee |
| :--- | :--- | :--- |
| **Evaluation Order** | `L1-MemIR` is already in strict ANF/CFG order (`SsaId` linear sequence). Emit CLIF instructions strictly in statement order; never reorder effectful or trapping ops across basic blocks. | Preserves exact left-to-right operand and trap ordering (`Doc 91`). |
| **Checked Integer Ops** (`CheckedAdd`, `CheckedSub`, `CheckedMul`) | Emit `uadd_overflow` / `sadd_overflow` / `ssub_overflow` / `smul_overflow` (returning `(val, carry)`). Emit `brif carry, trap_bb(span_id, ERR_ARITH_OVERFLOW), next_bb`. | Zero silent wraparound; exact `CoreErr(ERR_OVERFLOW, SpanId)` / 4-way outcome parity with `Rust-0` and `gift-vm`. |
| **Euclidean Div / Rem** (`DivEuclid`, `RemEuclid`) | Explicit divisor `== 0` and `(INT_MIN, -1)` guard branches -> `trap_bb`, followed by branchless Euclidean adjustment (`rem < 0 ? rem + |d| : rem`, `q - sign(d)`). | Identical to `gift-core-axioms::kernels` across x86_64/ARM64/RISC-V. |
| **`Decimal<S>` / `Money<C>` (`I256` Single-Rounding)** | Direct call into precompiled `gift-core-axioms::kernels::dec_mul_quantize` / `dec_div_quantize` (linked via `vmctx` fast-call table, zero dynamic dispatch). | Bit-exact `I256` single-rounding parity (`Doc 101`) with zero re-implementation. |
| **`TotalF64`** (`Doc 101`) | Canonicalize all NaNs after every FP op via branchless `fcmp uno` + `select` to quiet canonical `0x7ff8_0000_0000_0000`; total ordering via sign-magnitude integer bit-flip (`bitcast.i64`). | Bit-identical FP across x86_64 SSE/AVX and ARM64 NEON. |
| **MVS-2A `Own` / `Borrow` / `MutBorrow` / `LastUseMove`** | Scalar values live in CLIF SSA virtual registers; non-scalar values live in explicit `StackSlot`s. `LastUseMove` transfers ownership without `memcpy` when destination slot aliases or copies fixed-size stack bytes; `EndBorrow` emits zero runtime instructions (compile-time verified by `MEM-I1`). | Preserves MVS-2A value semantics; deterministic LIFO `Drop` calls emitted at exact `Drop(SsaId)` statements. |
| **`CowMakeMut` & `PerceusReuse`** | Inline atomic refcount check (`atomic_load` / `icmp eq 1`); fast path mutates in-place (`0` alloc), slow path calls `gift_rt_cow_clone(ptr, layout_id)`. `PerceusReuse` reuses verified unique slot directly. | Identical observational behavior to `Doc 94` Perceus proofs. |
| **Zone A `BoundedFold` & `M0-ANF`** | Lowered to counted CLIF loop with static trip-count bound `cap_bound` and single block-entry fuel decrement (`sub vmctx.fuel, C_block`); `StackSlot` total verified `<= M0Fn.stack_bytes`. | Matches `gift-vm` `WCF_upper` fuel budget and stack safety. |
| **`PersistedCps` (`CpsYield` + `GSP2`)** | Lowered to explicit `#[repr(C)]` flat state struct `{ discriminant: u32, frame_locals... }` + `br_table` dispatch on entry. At `CpsYield`, write live locals to frame, invoke `vmctx.yield_trampoline(state_ptr, effect_op, payload)`, return `Poll::Suspended`. | Exact weak bisimulation (`Doc 96`) and `GSP2` wire compatibility. |
| **4-Way Outcome (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`)** | Explicit tagged return struct `{ tag: u8, payload_or_err }` (zero DWARF unwinding / zero `setjmp`/`longjmp`). `CancelUnwind` branches directly to LIFO `defer`/`compensate` cleanup blocks. | Deterministic cleanup and zero unwinding overhead. |

### 1.4 Native `GFTREC01` Flight-Recorder Instrumentation in Cranelift

A unique strength of the Cranelift Dev JIT is **zero-drift native `GFTREC01` flight recording** (`Doc 51`) for deterministic time-travel debugging and `@dst` failure reproduction:

1. **Inline Ring-Buffer Fast Path:** The pinned `vmctx` register holds `(rec_ptr: *mut u8, rec_end: *mut u8)` pointing to the thread-local `GFTREC01` flight-recorder buffer.
2. **Event Emission Points:** Cranelift emits compact inline stores (`<= 6` machine instructions on the fast path, flushing to host only when `rec_ptr >= rec_end`) at strictly defined observable boundaries:
   - `SeamCall` / `ExtEff` entry and return (`OpId`, `BLAKE3` digest of `GFCBOR1` args/result),
   - `CpsYield` / `Gsp2Commit` state transitions (`state_idx`, `epoch`, `h_snap`),
   - `OutboxWrite` transitions,
   - `RaiseErr` / `CancelUnwind` / `Halt` events (`CoreErr(u16, SpanId)`),
   - Optional `--trace-branches` mode: 1-bit branch-direction ring log for reverse-execution replay in `gift-lsp` / `gift debug`.
3. **Zero Perturbation Guarantee:** When `GFTREC01` recording is enabled, the instrumented code never alters stack layout of user data, never allocates on the user heap, and emits the **exact same canonical `GFTREC01` binary frames** as `gift-vm` and `Rust-0` (`SimRuntime`), enabling seamless replay of a Cranelift `@dst` failure inside `gift-vm` or `Rust-0`.

---

## 2. Track B1.2 — Direct LLVM 20+ Release Backend (`L1-MemIR -> LLVM IR`)

### 2.1 Architectural Positioning (Resolving Doc 47's v1.0 Constraints Cleanly in v2.0)

`Doc 47` proved that **Direct LLVM IR must be rejected for v1.0** because of three laws: the Law 10 Rust-crate ABI wrapper tax, the Law 12 Wall 2 `{syn, sha2}` verification boundary, and the borrow-checker second safety wall. In **Gift v2.0**, the Direct LLVM 20+ Release Backend is introduced strictly as an **opt-in Class B high-performance release backend** (`--backend=llvm20`) that **respects all three laws** through explicit architectural scoping:

1. **Law 12 Preservation (Dual-Artifact Wall 2 Certification):** Wall 2 (`gift-verifier`, `{syn, sha2}`) is **never** modified to parse LLVM IR. For any Zone A `core_m0` module requiring Wall 2 certification under `--backend=llvm20`, the CI release gate emits `Rust-0` in parallel, verifies `Rust-0` against `GFC1 v2` in Wall 2, and runs the **Path C DDC + `BINSEC/Rel` equivalence gate** between `Rust-0`, `gift-vm`, and `Direct LLVM 20+`.
2. **Law 10 Preservation (Hybrid Zone Linking):** Direct LLVM 20+ compiles **100% of Zone A (`M0-ANF`) and Zone B (`L1-MemIR` pure/CPS logic)** directly to LLVM 20+ bitcode (`.bc`), while linking against the precompiled `gift-runtime` static library (`tokio`/`sqlx`/`rustls`/`duckdb`) solely across the **narrow, stable `SeamCall` / `HostCall` C-ABI boundary** (`~45` sealed seam functions, zero generic crate shims). Alternatively, when `gift-runtime` is compiled with matching LLVM 20+ `rustc`, **Cross-Language ThinLTO** (`-Clinker-plugin-lto`) inlines directly across the Gift-LLVM / Rust-LLVM boundary!
3. **Second-Wall Safety Preservation:** Every `L1-MemIR` module must pass `gift-memir/verify` (`MEM-I1..I8`, `Doc 94`) AND optionally a fast `Rust-0` `rustc --emit=metadata` NLL check in CI (`--verify-nll-wall`) before Direct LLVM 20+ release artifacts are signed.

### 2.2 LLVM 20+ IR Lowering & Post-Link Optimization Pipeline (LTO + PGO + BOLT)

Targeting **LLVM 20+** locks in modern, clean IR invariants: **opaque pointers (`ptr`) exclusively**, **New Pass Manager (`PassBuilder`)**, **`memory(...)` fine-grained effect attributes**, and **zero legacy typed-pointer or legacy-pass-manager debt**.

```text
  GFIR1 (L1-MemIR + M0-ANF)
       │
       ▼  1. Gift-LLVM Lowering (Per-Module Bitcode .bc)
  LLVM 20+ IR with:
   • MVS-2A derived `noalias`, `dereferenceable(N)`, `noundef`, `readonly`/`writeonly`
   • Zone A `M0-ANF` attributes: `willreturn`, `nofree`, `nosync`, `nounwind`, `memory(argmem: readwrite)`
   • Constant-Time `Secret<T>` opaque barriers (`asm sideeffect ""`, `cmov`/`csel`, volatile `zeroize`)
   • Explicit `PersistedCps` state structs (NEVER unstable `llvm.coro.*` intrinsics!)
       │
       ▼  2. Whole-Program Optimization (LTO + PGO)
   • ThinLTO (default release) or Fat LTO (`release-hardened`, `codegen-units = 1` for SLSA L4 repro)
   • Instrumentation PGO (`-fprofile-generate` / `-fprofile-use` on `@dst` + prod traffic profiles)
   • Context-Sensitive PGO (CSPGO) for hot `SwitchTag` / `PersistedCps` state dispatch
       │
       ▼  3. Native Linking (`lld`) + Emit Relocations (`--emit-relocs`)
       │
       ▼  4. Post-Link Binary Optimization (`llvm-bolt`)
   • Basic-block reordering (ext-tsp) & function clustering (HFSort) from LBR/SPE hardware profiles
   • Cold error/trap block splitting (`CoreErr` / `Halt` moved to `.text.cold`)
   • Indirect-call promotion & icache footprint reduction (typically +5–15% on dispatch-heavy Zone B)
       │
       ▼  5. Hardened Release Stripping & Mandatory Verification Gates
   • Strip `.symtab`/DWARF -> offline `GFTSPAN2` archive; verify zero `.rodata` leaks (`gift doctor`)
   • Mandatory `BINSEC/Rel` Constant-Time Binary Verification Gate on final post-BOLT ELF/Mach-O!
```

> **BOLT + Constant-Time Interaction Rule (Critical Security Invariant):** `llvm-bolt` MUST be invoked with `--skip-funcs-file=gift_ct_symbols.txt` listing every function containing `Secret<T>` operations (`contains_secret` closure). This prevents BOLT's branch-reordering or hot/cold splitting heuristics from touching constant-time code blocks, and `BINSEC/Rel` ALWAYS runs **post-BOLT** on the final shipped binary.

### 2.3 Deriving LLVM `noalias` & Memory Attributes Directly from MVS-2A Uniqueness Proofs

A primary performance advantage of lowering directly from `L1-MemIR` to LLVM 20+ IR is translating **MVS-2A formal ownership proofs (`Doc 94`, `MEM-I1..I8`)** directly into precise LLVM aliasing and memory-effect metadata without going through Rust's conservative intermediate re-borrowing patterns:

| MVS-2A Proven Fact in `L1-MemIR` (`Doc 94`) | Exact LLVM 20+ IR Attribute / Metadata | Soundness Condition (Zero-UB Guarantee) |
| :--- | :--- | :--- |
| **`MutBorrow` parameter (`&mut T`)** (`MEM-I1`: Aliasing-XOR-Mutability) | `ptr noalias nocapture noundef nonnull align(A) dereferenceable(N)` | Guaranteed by `MEM-I1` + `MEM-I2`: no other live alias overlaps the referenced `Place` for the duration of the call, and no borrow escapes. |
| **`Own` by-pointer aggregate (`sret` / large value)** | `ptr noalias noundef nonnull align(A) dereferenceable(N)` (plus `sret(T)` on return slot) | Owned value has unique provenance; caller never accesses moved-from slot (`LastUseMove`). |
| **Shared `Borrow` (`&T`) of immutable / non-interior-mut type** | `ptr noalias readonly nocapture noundef align(A) dereferenceable(N)` | Sound because Gift's `type` records have **zero `var` fields** (`ADR-056`) and zero interior mutability (`UnsafeCell` does not exist in Zone A/B). |
| **`SplitAtMut(left, right, arr, idx, proof)`** | `!alias.scope` + `!noalias` metadata tagging disjoint left/right slice accesses (`llvm.experimental.noalias.scope.decl`) | Disjointness (`[0..idx)` vs `[idx..len)`) is mathematically discharged by Flow-SMT / Wall 1 before `L1-MemIR`. |
| **`CowMakeMut` after loop-hoisted uniqueness check (`refcount == 1`)** | Scoped `!alias.scope` inside the unique-owned loop body; enables full LLVM loop auto-vectorization (`LoopVectorize` / `SLPVectorizer`) | Uniqueness is dynamically verified at loop preheader (`rc == 1`) and `W-MEM-COW-QUADRATIC` forbids in-loop re-aliasing. |
| **Zone A `M0-ANF` Function (`core_m0`)** | `willreturn nounwind nofree nosync memory(argmem: readwrite)` (or `memory(none)` for pure scalar `M0Fn`) | Proven by `M0-I1..I4` (total acyclic DAG, zero heap alloc, zero panics, strictly `&State` read + `&mut StepScratch` write). |
| **Zero-Byte Erasure (`Qty<D, S>`, `TenantCap<'t>`, `Unit`)** | Completely omitted from LLVM parameter lists & struct layouts (`0` registers, `0` bytes) | Phantom types statically erased after `L1-CIR` (`Doc 50`). |
| **Checked Arithmetic Proven Non-Overflowing by Wall 1** | Optional `nsw`/`nuw` **ONLY** when attached to an explicit `GFC1 v2` discharged `IntervalCert` (`0x0B`); otherwise ALWAYS `llvm.sadd.with.overflow` + explicit trap branch | Prevents LLVM `poison` UB on unproved arithmetic while unlocking full scalar evolution (SCEV) on proved loops. |

> **Soundness Rule (`LLVM-NOALIAS-01`):** `noalias` is **NEVER** emitted on raw Zone C FFI pointers, `AsyncDmaLease<T>` shared DMA buffers, or `CowArc` handles prior to a confirmed `refcount == 1` uniqueness proof. Every `noalias` tag in emitted LLVM IR has a 1-to-1 machine-checkable witness in `L1-MemIR`.

### 2.4 Constant-Time `Secret<T>` Barrier Lowering & Anti-Miscompilation Architecture

**The Core LLVM Miscompilation Threat:** Even when source code is mathematically constant-time (`Doc 100 Theorem S3` — zero secret-dependent branches, zero secret-dependent memory indexing, zero variable-time ops), **LLVM's middle-end (`InstCombine`, `SimplifyCFG`, `JumpThreading`, `GVN`) and backend (`CodeGenPrepare`, `DAGCombiner`, `EarlyIfConversion`) routinely destroy constant-time properties** by:
1. Converting branchless `select i1 %sec_cond, i64 %a, i64 %b` into a conditional jump (`br i1 %sec_cond`) when one operand looks cheaper or when `SimplifyCFG` speculates,
2. Transforming arithmetic masks (`(0 - %bit) & %x`) back into `select` and then into branches,
3. Eliminating final LIFO `zeroize` stores via **Dead Store Elimination (DSE)** because the stack slot is dead after function return,
4. Spilling `Secret<T>` registers to unzeroized stack scratch slots during register allocation.

Gift's Direct LLVM 20+ backend defeats all four failure modes with a **4-Layer Constant-Time Lowering Contract**:

#### Layer 1 — Secret SSA Web Tagging & Pass Fencing
Every `SsaId` in `L1-MemIR` with `contains_secret(ty) == true` (`Doc 100 Def 1.6`) is tagged `!gift.secret` in LLVM IR:
- Functions containing any `!gift.secret` SSA web receive `noinline` across public/secret boundaries (preventing cross-function constant propagation or branch-folding into secret logic) and disable `SimplifyCFG` branch-creation heuristics via function-level `gift-ct-protect` attribute.
- `Secret<T>` arithmetic (`ct_eq`, `ct_select`, `ct_lt`, bitwise ops) **NEVER** lowers to bare LLVM `select` or `icmp` followed by `zext`.

#### Layer 2 — Value-Barrier & Guaranteed Branchless `cmov` / `csel` Lowering
Every `Secret<Choice>` mask and `ct_select` operation is lowered through a **target-verified inline-assembly optimization barrier** (`asm sideeffect "", "=r,0"(x)`) + **mandatory hardware conditional-move lowering**:

| Target Architecture | `ct_barrier(x)` Primitive | `ct_select(choice, a, b)` Lowering | Guarantee Against LLVM Branch Introduction |
| :--- | :--- | :--- | :--- |
| **`x86_64`** | `call i64 asm sideeffect "", "=r,0,~{dirflag},~{fpsr},~{flags}"(i64 %x)` | `test %choice, %choice; cmovne %a, %b` via opaque inline asm (`asm sideeffect "test $1, $1; cmovne $2, $0", "=r,r,r,0,~{cc}"`) | LLVM cannot inspect, fold, or convert inline asm into a conditional jump (`jcc`). |
| **`aarch64`** | `call i64 asm sideeffect "", "=r,0"(i64 %x)` | `cmp %choice, #0; csel %dst, %a, %b, ne` via opaque inline asm (`~{nzcv}`) | Hardware `csel` executes in constant 1 cycle with zero branch predictor update. |
| **`riscv64` (`Zicond` / Base)** | `call i64 asm sideeffect "", "=r,0"(i64 %x)` | With `Zicond`: `czero.eqz` / `czero.nez` + `or`; Base RV64I: barriered mask `(neg %choice & %a) | (~(neg %choice) & %b)` with `ct_barrier` on `%choice` | Strictly branchless across all RISC-V profiles. |

#### Layer 3 — Non-Elidable Volatile `zeroize` & Spill-Slot Scrubbing
- **LIFO `Drop(Secret<T>)`:** Lowers to `call void @llvm.memset.p0.i64(ptr %slot, i8 0, i64 %len, i1 true)` (the `i1 true` **`isvolatile` flag** strictly forbids LLVM DSE from eliding the store), immediately followed by a compiler memory fence `call void asm sideeffect "", "r,~{memory}"(ptr %slot)`.
- **Register-Spill Hygiene:** Every function with `!gift.secret` enables LLVM's **`"zero-call-used-regs"="used"`** function attribute (scrubbing all caller-saved registers holding transient secret halves before `ret`) and zeroes its stack frame red-zone/spill slots in the epilogue (`-fzero-call-used-regs=used` + frame-epilogue scrub).

#### Layer 4 — Mandatory Post-Link `BINSEC/Rel` & `dudect` CI Gate (Zero-Trust Verification)
Because LLVM is a ~25M-LOC untrusted C++ codebase (`Law 4`), Gift **never trusts** that LLVM IR barriers survived codegen and linking:
1. **Static Relational Symbolic Execution (`BINSEC/Rel`):** Every release binary produced by `Direct LLVM 20+` (post-LTO, post-BOLT, post-strip) MUST pass **`BINSEC/Rel`** (`gift doctor --verify-ct` / `cargo-checkct`) over all exported `Secret<T>` entrypoints. `BINSEC/Rel` symbolically executes the actual x86_64/AArch64 machine code and proves **zero secret-dependent control-flow branches**, **zero secret-dependent memory addresses**, and **non-elided `zeroize` writes** on every exit path (`Ok`, `Fail`, `Cancel`). Any counterexample fails CI with **`E-SEC-CT-BACKEND-VIOLATION`**.
2. **Nightly Empirical Timing Gate (`dudect-bencher`):** Nightly bare-metal CI executes Welch's $t$-test over $10^6$ fixed-vs-random secret inputs; any $|t| > 4.5$ blocks release promotion.

---

## 3. Track B1.3 — WasmGC / WASI 0.3 Edge & Browser Backend

### 3.1 Dual-Profile WebAssembly Architecture (`Linear Zone A` + `WasmGC Zone B`)

WebAssembly in Gift v1.5/v2.0 targets the **WebAssembly Component Model** and **WASI 0.3** (native composable async `future<T>` and `stream<T>` directly in the Component Model Canonical ABI, eliminating WASI 0.2's `pollable` busy-loop boilerplate). To match both deterministic high-assurance compute and zero-bloat browser/edge deployment, the Wasm backend lowers `GFIR1` into **two clean, interoperable profiles**:

| Dimension | Profile 1: **Linear-Memory Wasm (`wasm32-wasip3`)** | Profile 2: **WasmGC Component (`wasm32-gc-wasip3`)** |
| :--- | :--- | :--- |
| **Target Scope** | **Zone A (`M0-ANF`)** + deterministic edge workers (Wasmtime, Spin, Fastly, Cloudflare Workers) | **Zone B pure & effect-sandboxed UI/edge modules** (Browser V8 / SpiderMonkey / JSC, Pass-5 Causal UI, lightweight edge) |
| **Data Representation** | Flat linear memory (`PTR = 4`), `Bounded*` SoA tables, `StaticDoubleBuf<State>`, zero allocator in `core_m0` | Native WasmGC `(type (struct ...))` / `(type (array ...))` for immutable records, enums (`sub` hierarchies), and closures |
| **Memory Reclamation** | Static stack frame (`<= 16 KiB`, verified with `PTR = 4`) + O(1) bump-arena reset per step | Host GC reclaims unreachable immutable structs; MVS-2A `CopyVal`/`CowArc` refcount ops are **erased** (replaced by immutable WasmGC refs + copy-on-write struct rebuild on `CowMakeMut`) |
| **`Secret<T>` Eligibility** | **Permitted** (linear-memory volatile scrub + `i64.xor`/mask branchless `ct_select` — no `br_if` on secrets) | **STATICALLY BANNED (`E-WASM-GC-SECRET-FORBIDDEN`)** — WasmGC host garbage collectors relocate/copy heap objects invisibly and **cannot guarantee deterministic `zeroize`**! |
| **Binary Footprint** | Compact (`~15–80 KB` gzipped, zero allocator in Zone A) | Ultra-compact (`~5–30 KB` gzipped — zero shipped malloc/RC runtime) |
| **Wire Boundary** | Canonical `GFCBOR1` over linear-memory buffers + WIT Canonical ABI | WIT Canonical ABI native lifting/lowering + `GFCBOR1` adapter at `PersistedCps` / `Outbox` seams |

> **Critical Security Boundary (Honest Boundary Manifesto):** Because WasmGC does not expose raw object addresses or deterministic destruction hooks, **`Secret<T>` values are strictly forbidden from crossing into WasmGC managed structs**. A module using `Secret<T>` in Wasm MUST compile its Zone A/crypto component under **Profile 1 (Linear-Memory Wasm)**, which performs explicit `memory.fill` zeroization in linear memory before returning to the host (while documenting the inherent Wasm host-VM residual TCB).

### 3.2 Automatic WIT Generation from `GFI1 v2` (Zero-Drift Component Model)

Because `GFI1 v2` (`Doc 48`) is the immutable Class A module interface containing `SchemaWireManifest`, `#N` field tags, `wire_name`, ACI-sorted `ErrorUnion`, `EffectRow`, and `TenantCap` requirements, **WIT (WebAssembly Interface Types) definitions are 100% auto-generated from `GFI1 v2`** with **zero manual `.wit` authoring**:

```text
  GFI1 v2 (Class A Frozen Module Interface)
       │
       ├──► SchemaWireManifest (Records, Enums, #N tags, Decimal<S>)
       │       └──► WIT `record`, `variant`, `flags`, fixed `decimal-wire` (s64/s128 + scale u8)
       │
       ├──► ACI-Sorted `ErrorUnion` (`! E1 | E2`)
       │       └──► WIT `variant <fn>-error { e1(...), e2(...) }` + `result<T, <fn>-error>`
       │
       ├──► `EffectRow` (`with Http, Clock, Kv, Db`)
       │       └──► WIT `import` clauses bound to WASI 0.3 standard interfaces:
       │              • `Http`  -> `wasi:http/handler@0.3.0` (native async `future`/`stream`)
       │              • `Clock` -> `wasi:clocks/monotonic-clock@0.3.0` + `wall-clock@0.3.0`
       │              • `Kv`    -> `wasi:keyvalue/store@0.3.0`
       │              • `Cps`   -> `gift:runtime/cps-host@1.0.0` (`GSP2` snapshot yield/resume)
       │
       ├──► `TenantCap<'t>` Branded Capability
       │       └──► WIT `resource tenant-cap` (opaque host-minted borrow handle; unforgeable in guest!)
       │
       └──► Exported Zone A/B Entrypoints (`core_m0::step`, Zone B `fn`)
               └──► WIT `world <pkg>-component` with `export` async/sync functions + `schema-fp: u64`
```

- **WASI 0.3 Async Alignment with `PersistedCps`:** Gift's `CpsYield` maps directly onto WASI 0.3's native async `future<T>` / `stream<T>` lifted functions, allowing `parallel` / `race` structured concurrency to run natively on the WASI 0.3 host event loop while preserving deterministic `SimRuntime` replay when run under a deterministic WASI 0.3 mock host.
- **Zero-Drift Schema Fingerprint:** Every generated WIT world exports a constant `gift-schema-fp: func() -> u64` matching `GFI1 v2`'s `schema_fp`, enabling host runtimes (Wasmtime / Spin / Cloudflare / `jco`) to reject mismatched component versions before invocation (`E-WIRE-SCHEMA-DRIFT`).

### 3.3 Deterministic Fuel Metering in Wasm (Zero Mid-Step `OutOfFuel` Guarantee)

To achieve **bit-exact equivalence with `gift-vm`'s weighted fuel model (`Doc 53`)** across ALL Wasm hosts — including browsers (V8/SpiderMonkey) and edge runtimes that do **not** expose Wasmtime's host `consume_fuel` API — Gift's Wasm backend supports **Dual-Mode Deterministic Fuel Metering**:

1. **Unified Cost Model (`C_block(B)`):** Every Wasm basic block $B$ lowered from `L1-MemIR` / `M0-ANF` is assigned the **exact canonical Gift fuel weight** $C_{\text{block}}(B) = \sum_{i \in B} w_{\text{gift}}(i)$ (using the identical opcode weight table as `GFVM1`, NOT host-dependent Wasm instruction counts!).
2. **Mode A — Portable Self-Metered Fuel (Default for Browser / Cloudflare / Universal Parity):**
   - The compiled Wasm module declares a private mutable global `(global $gift_fuel (mut i64) (i64.const 0))` initialized by the component entrypoint from the caller's `budget: u64`.
   - At every basic-block entry and before every proportional intrinsic (`BoundedMap`, `StaticDfa`, `GFCBOR1`), the emitter inserts a 4-instruction deterministic check:
     ```text
     local.set $rem (i64.sub (global.get $gift_fuel) (i64.const C_block))
     if (i64.lt_s (local.get $rem) (i64.const 0)) -> trap/return CoreErr(ERR_OUT_OF_FUEL, span_id)
     global.set $gift_fuel (local.get $rem)
     ```
   - **Zero Host Variance:** Because fuel decrements are purely deterministic `i64` arithmetic inside the guest module, **V8, SpiderMonkey, JavaScriptCore, Wasmtime, and `gift-vm` exhaust fuel at the exact same instruction and span**!
3. **Mode B — Host-Enforced Native Fuel (Wasmtime / Multi-Tenant Server Sandboxes):**
   - For untrusted multi-tenant plugins on Wasmtime, host `store.set_fuel(...)` runs as an **outer hardware/JIT watchdog** set to `k_scale * budget` (guarding against any guest-side infinite loop if a non-Zone-A module is buggy), while Mode A's `$gift_fuel` remains the exact deterministic semantic meter.
4. **Static `WCF_upper` Soundness for Zone A (`M0-ANF`):**
   - Because Zone A `M0-ANF` is acyclic and `BoundedFold` has static `cap_bound`, the Wasm backend embeds the `FUEL_WCF` custom section (`WCF_upper(f)`). Whenever the host supplies `budget >= WCF_upper(entry)`, **zero mid-step `OutOfFuel` traps can ever occur** — preserving Zone A totality on every edge and browser runtime.

---

## 4. Backend Equivalence & Swappability Contract (5-Way Path C DDC Proof)

### 4.1 The Formal Class B Swappability Interface (`BackendLoweringContract`)

Every backend $B \in \{\mathsf{Rust0}, \mathsf{GFVM1}, \mathsf{CLIF}, \mathsf{LLVM20}, \mathsf{Wasm32}\}$ is a **pure, stateless function** over the frozen Class A `GFIR1` + `GFI1 v2` artifacts:

$$\mathsf{Compile}_B \;:\; (\mathsf{GFIR1},\; \mathsf{GFI1}_{\text{v2}},\; \mathsf{TargetProfile}) \;\longrightarrow\; \mathsf{Result}\langle \mathsf{Artifact}_B,\; \mathsf{BackendDiag} \rangle$$

subject to **Six Mandatory Swappability Laws (`SWAP-1..6`)**:
1. **`SWAP-1` (Zero Frontend Leakage):** Backend $B$ reads **only** `.gfir` (`GFIR1`) and `.gfi` (`GFI1 v2`). It never parses `.gift` source, never runs type inference, never resolves `coherent handle` dictionaries, and never alters ACI error-union ordering.
2. **`SWAP-2` (Deterministic Reproducible Emission):** Given identical `(GFIR1, GFI1 v2, TargetProfile)` and `SOURCE_DATE_EPOCH=0`, $\mathsf{Compile}_B$ produces bit-identical output (`BLAKE3` invariant across OS hosts; `BTreeMap`-only iteration).
3. **`SWAP-3` (Canonical Data & Wire Parity):** Every backend implements bit-identical:
   - Checked integer overflow traps (`CoreErr(u16, SpanId)`),
   - Euclidean `DivEuclid` / `RemEuclid`,
   - `Decimal<S>` / `Money<C>` exact `I256` single-rounding (`Doc 101`),
   - `TotalF64` canonical NaN (`0x7ff8_0000_0000_0000`) & total order,
   - `GFCBOR1` (RFC 8949 CDE) serialization & `GSP2` durable CPS checkpoints.
4. **`SWAP-4` (Strict Left-to-Right & 4-Way Outcome Preservation):** Operand evaluation order is strictly left-to-right; exceptions/unwinding never occur; `Ok ⊑ Fail ⊑ Cancel ⊑ Halt` propagates with identical LIFO `defer`/`compensate` ordering.
5. **`SWAP-5` (Constant-Time & IFC Compliance):** Any backend accepting `Secret<T>` must preserve `Doc 100 Theorem S3` leakage freedom (enforced via `BINSEC/Rel` on native targets; rejected at compile time if unsupported, e.g., WasmGC `E-WASM-GC-SECRET-FORBIDDEN`).
6. **`SWAP-6` (Zero Wall 2 TCB Expansion):** Adding, upgrading, or removing backend $B$ adds **`+0 LOC` and `+0 crates`** to `gift-verifier` (`{syn, sha2}`).

---

### 4.2 CompCert-Style Simulation Theorems for All 3 New Class B Backends

Building directly on `Doc 99`'s observable event alphabet $\Sigma_{\text{obs}} = \{ \mathsf{ExtEff}, \mathsf{FfiCall}, \mathsf{Zeroize}, \mathsf{Gsp2Commit}, \mathsf{OutboxWrite}, \mathsf{Exit}(\Omega_{\text{term}}), \mathsf{Halt} \}$, trace digest homomorphism $\mathsf{Digest}(t) = \mathsf{BLAKE3}(\texttt{"GIFT:VM:TRACE:V1\textbackslash 0"} \| \dots)$, and Theorem `S0` (Forward Simulation + Receptiveness + Determinacy $\implies$ Backward Simulation & Trace Equality), we establish four Class B backend preservation theorems:

| Theorem | Compilation Span | Simulation Class | Key Invariant / Proof Obligation |
| :--- | :--- | :--- | :--- |
| **`B1-S1`** | `L1-MemIR -> CLIF` (Cranelift Dev JIT) | Lock-Step / Stuttering Forward ($\preceq_{\text{star}}$) | `SsaId` / `StackSlot` correspondence; checked-overflow trap equivalence; `GFTREC01` cursor non-interference; `gift-core-axioms::kernels` identity for `Decimal<S>` / `BoundedMap`. |
| **`B1-S2`** | `L1-MemIR -> LLVM 20+ IR` (Direct LLVM) | Stripped-Trace Forward ($\preceq_{\pi_{\text{strip}}}$) + CT Lockstep | Every `noalias`/`dereferenceable`/`willreturn` attribute is justified by `MEM-I1..I8` & `M0-I1..I4` (zero UB/poison); `ct_barrier`/`cmov`/`csel` + volatile `zeroize` preserve `Theorem S3` (audited post-BOLT by `BINSEC/Rel`). |
| **`B1-S3`** | `L1-MemIR -> Wasm32 / WasmGC + WASI 0.3` | Fuel-Bounded Forward ($\preceq_{\text{fuel}}$) | Exact `$gift_fuel` decrement isomorphism with `GFVM1` `ChargeFuel`; `PTR=4` stack bound `<= 16 KiB` for Zone A; WasmGC immutable struct bijection with MVS-2A value semantics; `GFCBOR1` / WIT Canonical ABI round-trip identity. |
| **`B1-S4`** | **5-Way Backend Equivalence** (`Rust-0` $\equiv$ `CLIF` $\equiv$ `LLVM20` $\equiv$ `Wasm` $\equiv$ `GFVM1`) | **Observable Trace Equality** ($\mathcal{T}_{B_1} = \mathcal{T}_{B_2}$) | Composition of `Doc 99` (`S1–S7`) + `B1-S1..S3` + Theorem `S0` (determinacy of deterministic Zone A/B programs under `SimRuntime`). |

#### Formal Statement of Theorem `B1-S4` (5-Way Observable-Trace & DDC Equivalence)
Let $P$ be any well-typed, closed Gift v1.0 program accepted by `gift-check` and `gift-memir/verify` (`GFIR1` artifact $M$), executing under deterministic `SimRuntime` seed $s$ (or pure Zone A `core_m0` input $x_{\text{cbor}}$) with fuel budget $F \ge \mathrm{WCF}_{\text{upper}}(M)$ (and excluding `Secret<T>` when targeting WasmGC). Let $\mathcal{T}_B(M, s) \in \Sigma_{\text{obs}}^* \cup \Sigma_{\text{obs}}^\omega$ denote the observable trace (projected by $\pi_{\text{strip}}$ for hardened stripped binaries) produced by backend $B \in \{\mathsf{Rust0}, \mathsf{GFVM1}, \mathsf{CLIF}, \mathsf{LLVM20}, \mathsf{Wasm32}\}$. Then:

$$\forall B_1, B_2 \in \{\mathsf{Rust0}, \mathsf{GFVM1}, \mathsf{CLIF}, \mathsf{LLVM20}, \mathsf{Wasm32}\}:\quad \mathcal{T}_{B_1}(M, s) \;=\; \mathcal{T}_{B_2}(M, s)$$

and for every terminating execution:
1. **Bit-Exact `GFCBOR1` Output Parity:** $\mathsf{enc}_{\text{cbor}}(\Omega_{B_1}) = \mathsf{enc}_{\text{cbor}}(\Omega_{B_2})$ (identical `Ok`/`Fail`/`Cancel`/`Halt` tag, payload, and `CoreErr(u16, SpanId)`).
2. **Bit-Exact Cryptographic Trace Digest:** $\mathsf{Digest}(\mathcal{T}_{B_1}) = \mathsf{Digest}(\mathcal{T}_{B_2})$ under `BLAKE3("GIFT:VM:TRACE:V1\0")`.
3. **Bit-Exact `GSP2` & `GFTREC01` Cross-Backend Portability:** Any `GSP2` checkpoint emitted at a `CpsYield` by backend $B_1$ is bit-identical to that emitted by $B_2$ and resumes identically on $B_2$; any `GFTREC01` flight log recorded under Cranelift replays bit-for-bit on `gift-vm` and `Rust-0`.

*Proof Sketch.* By `Doc 99` Lemma 1.1, $M$ has zero `GoesWrong` behaviors. Each backend lowering satisfies CompCert stuttering forward simulation (`S4`, `S5`, `B1-S1`, `B1-S2`, `B1-S3`) with respect to the shared reference semantics $\mathcal{L}_{\text{MemIR}}(M)$. Because $\mathcal{L}_{\text{MemIR}}(M)$ under deterministic `SimRuntime(s)` is **receptive and determinate**, Theorem `S0` (`Doc 99`) lifts every forward simulation to a backward simulation and exact behavior equality $\mathsf{Beh}(\mathcal{L}_B(M, s)) = \mathsf{Beh}(\mathcal{L}_{\text{MemIR}}(M, s))$. By transitivity of equality over $\mathcal{B}$, all five backends produce identical observable traces, `GFCBOR1` encodings, `GSP2` snapshots, and `BLAKE3` trace digests. $\blacksquare$

---

### 4.3 Path C Diverse Double-Compiling (DDC) & Differential CI Matrix

Because formal proofs can still be subverted by bugs in LLVM, Cranelift, `rustc`, Wasmtime, or V8 (Ken Thompson's *Trusting Trust*, `Law 4 & Law 11`), Gift operationalizes Theorem `B1-S4` as a **mandatory 5-Way Differential CI Oracle** (`gift test --diff-backends=all`):

```text
                        ┌──────────────────────────────────────┐
                        │   GFIR1 (.gfir) + @dst Seed Corpus   │
                        └──────────────────┬───────────────────┘
          ┌────────────────┬───────────────┼───────────────┬────────────────┐
          ▼                ▼               ▼               ▼                ▼
    [Path A: Rust-0] [Path B: CLIF]  [Path C: gift-vm] [Path A': LLVM20] [Path E: Wasm32]
    rustc + LLVM     Direct CLIF     Zero-rustc/LLVM   Direct LLVM 20+   Wasmtime + V8
    (Prod Baseline)  (Pure Rust JIT) (Bootstrap Pin)   (LTO+PGO+BOLT)    (Linear + GC)
          │                │               │               │                │
          └────────────────┴───────────────┴───────────────┴────────────────┘
                                           │
                                           ▼
                       ┌───────────────────────────────────────┐
                       │    5-WAY DIFFERENTIAL ORACLE GATE     │
                       │  1. BLAKE3(GFCBOR1(State', Outcome))  │
                       │  2. BLAKE3("GIFT:VM:TRACE:V1\0")      │
                       │  3. GSP2 Cross-Backend Resume Test    │
                       │  4. GFTREC01 Cross-Backend Replay     │
                       │  5. BINSEC/Rel CT Check (A, B, A')    │
                       └──────────────────┬────────────────────┘
                                          │
                       On ANY mismatch -> `E-DIFF-MISMATCH`
                       + automatic `ddmin_dst` minimal reproducer
```

#### Trusting-Trust TCB Diversity Matrix

| Failure Mode / Supply-Chain Attack | Caught by `Rust-0` vs `LLVM20`? | Caught by `Rust-0` vs `CLIF`? | Caught by `Rust-0` vs `gift-vm` (Path C)? | Caught by `Rust-0` vs `Wasm` (V8/Wasmtime)? |
| :--- | :---: | :---: | :---: | :---: |
| **LLVM Optimizer Miscompilation** (e.g., `noalias` / SCEV / `SimplifyCFG` bug) | Partial *(different IR shapes)* | **YES** *(Zero LLVM)* | **YES** *(Zero LLVM)* | **YES** *(Wasmtime CLIF / V8 TurboFan)* |
| **`rustc` Front-End / MIR Bug** | **YES** *(Zero `rustc`)* | **YES** *(Zero `rustc`)* | **YES** *(Zero `rustc`)* | **YES** *(Zero `rustc`)* |
| **MVS-2A `noalias` Over-Approximation Bug in `gift-codegen-llvm`** | **YES** *(vs conservative `Rust-0`)* | **YES** | **YES** *(Checked `ValueSlot::Moved`)* | **YES** |
| **LLVM `Secret<T>` Branch-Introduction Miscompilation** | Caught by **`BINSEC/Rel`** | Caught by **`BINSEC/Rel`** | N/A *(software oracle)* | Linear Wasm validated by **`BINSEC/Rel`** / Wasm CT check |
| **Target CPU ISA / ABI Mislowering** (`x86_64` vs `aarch64` vs `wasm32`) | Cross-arch CI | Cross-arch CI | **YES** *(target-neutral VM)* | **YES** *(32-bit Wasm ISA)* |

### 4.4 Swappability Acceptance Gate (Checklist for Any Future Class B Backend)

Before any Class B backend (`Cranelift`, `Direct LLVM 20+`, `WasmGC/WASI 0.3`, or future `C23`/GPU/embedded targets) may be promoted from `experimental` to `supported` in Gift v1.5/v2.0, it MUST pass all 6 mechanical gates:
1. **Zero-Diff Conformance Suite:** `100%` bit-exact pass on all Zone A/B conformance tests against `gift-vm` (`Path C`) and `Rust-0` (`Path A`).
2. **Differential Fuzzing Horizon:** `>= 10,000,000` `@dst` + grammar-fuzzed `GFIR1` programs with `0` `E-DIFF-MISMATCH` divergences.
3. **Cross-Backend `GSP2` Relay Test:** Suspend a `PersistedCps` workflow on Backend $X$ and resume to completion on Backend $Y$ across all ordered pairs $(X, Y)$.
4. **Cross-Backend `GFTREC01` Replay Test:** Record a deterministic execution trace on Cranelift/`Rust-0` and verify identical replay under `gift-vm`.
5. **Constant-Time & Binary Hygiene Gate:** Pass `BINSEC/Rel` (`0` violations) and `gift doctor --audit-binary` (`0` `.rodata` source/type/path leaks) on `release-hardened` output.
6. **SLSA L4 Cross-OS Reproducibility (`gift build --verify-repro`):** Bit-identical output `BLAKE3` across two independent builder OS images.

---

## 5. Summary of Class B Track B1 Architectural Decisions (Candidate M43 ADRs)

*(Reserved in the Class B v1.5/v2.0 ledger; strictly non-overlapping with frozen Class A `ADR-001..ADR-122`.)*

| Candidate ID | Decision Title | Locked Class B Resolution |
| :--- | :--- | :--- |
| **`ADR-B1-01`** | `GFIR1` as Sole Class B Backend Seam | All post-v1.0 backends (`Cranelift`, `LLVM 20+`, `WasmGC/WASI 0.3`) consume `GFIR1` + `GFI1 v2` exclusively with `+0` Class A syntax/wire/Wall-2 changes. |
| **`ADR-B1-02`** | Cranelift Fast Dev JIT + `GFTREC01` | Per-function Salsa-2022 CLIF JIT (`< 100 ms` incremental) with `vmctx` host trampoline (`~35` seams) and inline zero-perturbation `GFTREC01` recording. |
| **`ADR-B1-03`** | Direct LLVM 20+ Opt-In Release Backend | Opaque-pointer LLVM 20+ with Thin/Fat LTO, CSPGO, BOLT (`--skip-funcs-file` for CT), and MVS-2A-derived `noalias`/`willreturn` attributes; Wall 2 preserved via dual-artifact `Rust-0` + DDC. |
| **`ADR-B1-04`** | 4-Layer Constant-Time Lowering + `BINSEC/Rel` | `Secret<T>` SSA fencing, opaque `asm sideeffect ""` + `cmov`/`csel` branchless select, volatile `llvm.memset` + `zero-call-used-regs`, and mandatory post-BOLT `BINSEC/Rel` CI gate. |
| **`ADR-B1-05`** | Dual-Profile Wasm (`Linear` + `WasmGC`) & WASI 0.3 | Linear-memory `wasm32-wasip3` for Zone A / `Secret<T>`; WasmGC for Zone B browser/edge (`E-WASM-GC-SECRET-FORBIDDEN`); auto-WIT from `GFI1 v2`; portable `$gift_fuel` global matching `WCF_upper`. |
| **`ADR-B1-06`** | 5-Way Path C DDC Equivalence Gate | Mandatory bit-exact `GFCBOR1`, `BLAKE3("GIFT:VM:TRACE:V1\0")`, `GSP2` cross-resume, and `GFTREC01` replay across `Rust-0`, `Cranelift`, `LLVM 20+`, `Wasm`, and `gift-vm`. |
