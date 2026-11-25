# 53. Exhaustive Formal Audit: `gift-vm` (`GFVM1` ISA), Air-Gapped `P3.75 const` / `std.reflect` & Path C DDC Oracle

> **Document ID:** `53_GIFT_VM_GFVM1_AND_P375_CONST_REFLECT_FORMAL_AUDIT.md`  
> **Milestone:** Milestone 37 — Deep Subsystem Formal Audit (Pure Design Only — Zero Rust Implementation)  
> **Audited Primary Sources:**  
> - `05_GIFT_VM_GFVM1_SPEC.md` (`GFVM1` / `GFPLG1` Bytecode VM Specification)  
> - `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md` (Generic Polymorphism, `coherent handle`, `P3.75` `derive`)  
> - `ADR_PART3_MEMORY_3ZONE_AND_VM.md` (ADR-024 `core_m0` ABI, ADR-025 `Decimal<S>`/`I256`, ADR-026 `gift-vm` 4-Role Engine)  
> - `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (`GFC1 v2`, 24B `CoreErr`, `StepDecision`, SHA-256 vs. BLAKE3 Registry)  
> - `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #4 *Trusting Trust* 3-Way DDC)  
> - `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` (`REF-OPAQUE-1`, `REF-SECRET-2`, `FX-2`)  
> - `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (`std.reflect`, `std.bitemporal.SealedPii`, `std.plugin`)  
> - `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (`gift.diag.v1` Codes #83–#90)  
> - `APPENDIX_B_GIFT_TOML_LIMITS.toml` (`[limits.vm]`, `[limits.const_eval]`)  
> - `00_SUPREME_AUDIT_CONSTITUTION.md` (Laws L01–L25)  
> **Audit Verdict:** **PASS WITH 5 SURGICAL SSOT DRIFT CLOSURES & 12 FORMAL LOCKS (`GFVM-1..5`, `CONST-1..4`, `DDC-1..3`)** (`+0` global keywords, `+0` `@` attributes, `+0` Wall 2 crates, `+0 LOC` Wall 2 TCB)

---

## Executive Summary

`gift-vm` (`GFVM1`) is the single `#![forbid(unsafe_code)]` register bytecode engine that simultaneously anchors four mission-critical pillars of Gift v1.0:
1. **Role 1 (`<=50ms` Dev & Test Loop):** `gift run --dev` and `gift test`/`spec simulate` bypassing `rustc`.
2. **Role 2 (`std.plugin` Multi-Tenant Hot-Reload):** `GFPLG1` signed bundles delivering `5–50µs` invocation latency at `100,000+` rules/GB.
3. **Role 3 (Path C Zero-`rustc` DDC Oracle):** Independent reference execution against `rustc`/LLVM and `rustc_codegen_cranelift` miscompilation on Zone A `core_m0`.
4. **Role 4 (`P3.75` Air-Gapped `const` & `std.reflect`):** Macro-free compile-time evaluation and structural `derive(...)` with zero supply-chain RCE and `+0 LOC` Wall 2 TCB.

Because one engine serves all four roles, **any** arithmetic drift, unchecked slice index, fuel accounting hole, or reflection metadata leak would propagate across development, production plugins, compile-time security, and compiler verification simultaneously. This Milestone 37 audit performs an exhaustive, adversarial verification across three pillars:

1. **`GFVM1` 16-Byte Register ISA Completeness & Determinism Audit (Part 1):** Audits every opcode family—constants/linear moves, checked integer/`I256` `Decimal<S>`/`EuclidScale`, control flow & `BoundedFold`, `SafeBumpSlab` memory, 24B `CoreErr`, weighted fuel metering + static `WCF_upper`, shared `gift-core-axioms::kernels` intrinsics, and role-gated host-effect traps. Catches and closes a critical SSOT parity drift (`ScaledI64` in Doc 05/ADR-026 vs. `Decimal128` + `I256` intermediate in Rust-0/ADR-025).
2. **Air-Gapped `P3.75 const` & Read-Only `std.reflect` Security Proof (Part 2):** Proves 100% Zero-RCE supply-chain isolation in Role 4 (zero IO/net/fs/env/clock/rand), formalizes the recursive $\mathrm{contains\_secret}(\tau)$ firewall uniting both `Secret<T>` and `SealedPii<T, Subject, Purpose>` under `E-IFC-SECRET-SIZE-LEAK` (closing compile-time length, type, fuel, and slab-allocation side channels), proves deterministic `derive(Eq, Ord, Hash, Codec, Display, Default, ObsSafe)` expansion, and proves `+0 LOC` Wall 2 TCB invariance.
3. **Path C DDC Oracle Formalization (Part 3):** Formalizes the 3-way Forward Simulation Bisimulation ($\text{Path A} \cong \text{Path B} \cong \text{Path C}$) over the uniform 5-arg `core_m0` ABI, defines the `BLAKE3("GIFT:VM:TRACE:V1\0")` trace digest, specifies the Zone A differential fuzzing and divergence-triage protocol, and documents honest *Trusting Trust* residual risks (Law L11).

---

## Part 1: `GFVM1` 16-Byte Register ISA Completeness, Bit-Exact Parity & Determinism Audit

### 1.1 Fixed-Width 16-Byte Instruction Format & Flat `u32` Register Window Model

Every `GFVM1` instruction is a fixed-width, 16-byte aligned, little-endian record (`#[repr(C)]`, zero variable-length decoding, $O(1)$ PC indexing):

```text
Byte Offset:  0      1      2..3     4..7      8..11     12..15
            +------+------+--------+---------+---------+---------+
Instr (16B):|  op  |flags |  aux   |   dst   |    a    |    b    |
            | (u8) | (u8) | (u16)  |  (u32)  |  (u32)  |  (u32)  |
            +------+------+--------+---------+---------+---------+
```

- **Flat `u32` Register Windows (`GFVM-1`):** Each call frame $F$ reserves a contiguous slice `regs[reg_base .. reg_base + frame_locals]` inside a single `Vec<ValueSlot>`. Local register access maps `LocalId(k) -> regs[reg_base + k]` with zero 256- or 65,535-register architectural ceiling.
- **Frame Allocation Bound Check:** Before pushing frame $F$, the VM checks:
  1. `call_depth + 1 <= limits.vm.max_call_depth` (Class 2 policy in `gift.toml`),
  2. `reg_base.checked_add(frame_locals) <= Some(limits.vm.max_regs)` (checked `u32` arithmetic; zero wraparound),
  3. All newly reserved slots initialize deterministically to `ValueSlot::Uninit` (preventing stale cross-frame value reuse).

#### Exhaustive `ValueSlot` Representation Audit & SSOT Drift Closure #1 (`GFVM-2`)

Auditing `05_GIFT_VM_GFVM1_SPEC.md` (L6) and `ADR_PART3_MEMORY_3ZONE_AND_VM.md` (L437) against `ADR-025` (L361) and Constitution Law L20 exposes a **critical bit-exact parity drift**: Doc 05 and ADR-026 still list `ValueSlot::ScaledI64 { mantissa, scale }`, whereas Rust-0 (`core_m0`) and Wall 2 (`0x08 EuclidScale`) use **`Decimal<S>` backed by `i128` mantissa with intermediate `I256` exact arithmetic and single deterministic rounding**.

**Lock `GFVM-2` (Canonical `ValueSlot` Zero-Drift Layout):** `ValueSlot::ScaledI64` is formally superseded by `ValueSlot::Decimal128 { mantissa: i128, scale: u8 }` (with `scale <= 38`, Class 1 decimal precision law). The complete safe `#![forbid(unsafe_code)]` `Copy` enum is:

| Variant | Payload | Size / Alignment | Rust-0 / `gift-core-axioms` Parity Mapping |
| :--- | :--- | :--- | :--- |
| `Uninit` | — | Tag only | Unassigned local; reading triggers load-time verifier rejection or `Trap::UninitRead` |
| `Moved` | — | Tag only | Dynamic MVS-2A / linear-lease tombstone written by `Move` (`Trap::UseAfterMove`) |
| `Unit` | — | Tag only | `()` (0-byte ZST) |
| `Bool` | `bool` | 1B | `bool` (strictly `0` or `1`) |
| `I64` / `U64` | `i64` / `u64` | 8B | `Int64` / `UInt64` |
| `I128` / `U128` | `i128` / `u128` | 16B | `Int` / `UInt` (128-bit checked exact integers) |
| `Decimal128` | `{ mantissa: i128, scale: u8 }` | 17B | `Decimal<S>` / `Money<C>` (`C::SCALE` erased to `scale: u8`; intermediate `I256` in `kernels::decimal`) |
| `WallTime` | `i64` | 8B | `std.time.WallTime` (UTC nanos since epoch; renamed from `Timestamp` in HC-10) |
| `LogicalMono` | `u64` | 8B | `std.time.LogicalMono` (monotonic logical tick in `StepCtx`) |
| `EpochMillis` | `i64` | 8B | `std.time.EpochMillis` (millisecond UTC epoch) |
| `StaticStr` | `u32` | 4B | Index into immutable validated UTF-8 `CONSTS` table |
| `StaticDfa` | `u32` | 4B | Index into immutable validated `DFAS` table (`StaticDfaView`) |
| `Lease` | `LeaseId(u64)` | 8B | Linear `OneShotLease<StepCap>` / `ScopeLease` token (non-`Copy`, revoked on `Commit`/`Park`/`Reject`) |
| `CoreErr` | `CoreErr` | **24B** | Exact `#[repr(C)] Copy` `{ code: ErrorCode(u32), span: SpanId(u32), ctx: [i64; 2] }` (zero uninit padding) |
| `ArenaRef` | `ArenaHandle` | 16B | `{ offset: u32, len: u32, kind: u16, gen: u32, pad: u16 }` into `SafeBumpSlab` |
| `ComptimeType` | `TypeId(u32)` | 4B | **Role 4 (`P3.75`) ONLY** — opaque handle to immutable compiler `TypeTable` (banned in Roles 1/2/3) |

> **Endianness & Canonicality Invariant:** `ValueSlot` is never transmuted to raw bytes. All serialization crossing module, snapshot, or DDC boundaries uses `gift-codec`'s `GFCBOR1` (RFC 8949 §4.2 Deterministic Encoding) over `TypeTable`, guaranteeing 100% host-architecture and endianness independence.

---

### 1.2 Complete `GFVM1` Opcode Family Audit Matrix

Every opcode in `GFVM1` belongs to one of 8 disjoint families. Unassigned opcode bytes (`0x90..0xFF` and reserved holes within `0x00..0x8F`) **fail closed** at load-time linear verification (`VerifyErr::IllegalOpcode`).

| Family | Range | Opcodes | Rust-0 / `gift-core-axioms::kernels` Parity Kernel | Bounds / UB / Trap Behavior | Base Fuel Weight $w(i)$ |
| :--- | :---: | :--- | :--- | :--- | :---: |
| **F0: Data & Linear** | `0x00..0x0F` | `Nop`, `LoadConst`, `Move`, `Copy`, `LeaseAcquire`, `LeaseRevoke` | Direct register transfer; `Copy` on `ArenaRef` calls deep-copy kernel | `LoadConst` bounds-checked at load; `Move` overwrites `src = Moved` (double-move $\to$ `Trap::UseAfterMove`); `Copy` rejects `Lease` at verify time | `1` (`Copy` + proportional arena bytes) |
| **F1: Integer, `I256` Decimal & `EuclidScale`** | `0x10..0x2F` | `CheckedAdd`, `CheckedSub`, `CheckedMul`, `DivEuclid`, `RemEuclid`, `CheckedNeg`, `Cmp`, `BitOp`, `ShiftChecked`, `CastChecked`, `DecAdd`, `DecSub`, `DecMulI256`, `DecDivEuclidScale`, `DecQuantize` | `gift-core-axioms::kernels::{int, decimal}` (identical `#![no_std]` functions called by AOT Rust-0) | Overflow, div-by-zero, `MIN / -1`, shift $\ge$ bit-width, or `I256` final narrow overflow $\to$ deterministic `CoreErr` (never wrap, never panic, never UB) | `1` (int/bit/cmp), `4` (`DivEuclid`/`RemEuclid`), `8` (`I256` `DecMul`/`EuclidScale`) |
| **F2: Control Flow & Bounded Loops** | `0x30..0x3F` | `Jump`, `Branch`, `SwitchTag`, `Call`, `Return`, `BoundedFold` | Direct CFG lowering of `CirBody` / `M0-ANF`; `BoundedFold` matches Zone A canonical `Ord`/index loop | All jump/switch targets verified in-bounds & pointing to `ChargeFuel` block leaders; `BoundedFold` enforces static `cap_bound` (cannot exceed `N`) | `2` (`Jump`/`Branch`), `3` (`SwitchTag`), `5` (`Call`/`Return`), `2 + cap_bound * body` |
| **F3: Aggregates & `SafeBumpSlab`** | `0x40..0x4F` | `MakeStruct`, `GetField`, `SetField`, `MakeEnum`, `UnwrapEnum`, `ArenaMark`, `ArenaRewind` | Struct/enum field order matches `TypeTable`; MVS-2A copy-on-write / exclusive mutation semantics | Field index & variant tag statically verified against `TypeTable`; `ArenaHandle.gen` checked on every deref; slab pre-alloc checked (`Trap::OutOfMemory`) | `2` (field/tag), `3 + fields` (alloc), `1` (`Mark`/`Rewind`) |
| **F4: `CoreErr` & Deterministic Traps** | `0x50..0x5F` | `MakeCoreErr`, `IsErr`, `UnwrapOrPropagate`, `Trap` | Exact 24B `CoreErr { code, span, ctx }` matching `core_m0` ABI (`ADR-024`) | Zero heap allocation; `span: SpanId(u32)` maps strictly to `.gift` via `GFTSPAN2`; `Trap` halts VM cleanly with `VmStep::Trap(VmTrap)` | `2` |
| **F5: Weighted Fuel Metering** | `0x60..0x6F` | `ChargeFuel` | Static `C_block(B)` emitted at every basic-block entry by `gift-vm-compile` | Checked `fuel.checked_sub(cost)`; underflow immediately returns `VmStep::Trap(VmTrap::OutOfFuel)` before executing any side-effecting op in block | `0` (self-metered by `aux`/`a` cost operand) |
| **F6: Shared Kernel Intrinsics** | `0x70..0x7F` | `IntrinsicCall` (`BoundedStr`, `BoundedVec`, `BoundedMap` SoA, `StaticDfa`, `GFCBOR1`, `Blake3`, `ConstTimeEq`) | Direct call into `#![no_std]` `gift-core-axioms::kernels::{str, vec, map, dfa, codec, ct}` | Pre-execution proportional fuel charge before kernel entry; all slice/index ops use `.get()`/`.get_mut()` (zero panics) | Pre-charged $f(\text{input\_size})$ (see §1.4) |
| **F7: Host Traps & Role-4 Reflect** | `0x80..0x8F` | `YieldHostCall` (Roles 1/2/3 only), `ReflectQuery` (Role 4 only) | Suspends VM to `VmStep::YieldHost { import_id, args, resume_dst }` / queries read-only `TypeTable` | Role-gated at load-time verification: `YieldHostCall` **banned** in Role 4 & Zone A plugins; `ReflectQuery` **banned** in Roles 1/2/3 | `10` (`YieldHostCall`), `4` (`ReflectQuery`) |

#### Bit-Exact Parity Proof for `F1` (`I256` Decimal & `EuclidScale`) (`GFVM-3`)

A common failure mode in bytecode VMs is re-implementing fixed-point or Euclidean arithmetic separately from the AOT compiler. Gift eliminates this class of bug by construction:

1. **Single-Source `#![no_std]` Kernel Sharing:** Both `gift-codegen-rust` (via thin const-generic wrappers `Decimal<S>`, `Money<C>`, `BoundedMap<K, V, N>`) and `gift-vm` (`F1` and `F6` dispatch arms) link against the **exact same crate** `gift-core-axioms::kernels`.
2. **Exact `I256` `EuclidScale` Semantics:** For `DecMulI256` and `DecDivEuclidScale` (used by `Money<C>` arithmetic and `std.money.convert` with `FxQuote<Src, Dst>`, corresponding to Wall 2 `GFC1 v2` opcode `0x08 EuclidScale`):
   - Both operands `(m_a: i128, s_a: u8)` and `(m_b: i128, s_b: u8)` widen losslessly to exact signed 256-bit integers `I256` (`[u64; 4]` two's complement, `#![forbid(unsafe_code)]`, zero heap).
   - Multiplication / scaling computes exact `num: I256 = I256::from(m_a) * I256::from(m_b)` and divides by exact power-of-ten denominator `den: I256 = POW10_I256[shift]` using Euclidean division `(q, r) = num.div_rem_euclid(den)` with $0 \le r < \text{den}$ and exact single-rounding mode (`HalfEven` / `Floor` / `Ceil` / `Trunc` encoded in `Instr.flags`).
   - Narrowing `q` back to `i128` checks `I256::from(i128::MIN) <= q <= I256::from(i128::MAX)`; out-of-range produces deterministic `CoreErr { code: ERR_ARITH_OVERFLOW, span, ctx: [s_a as i64, s_b as i64] }` in both Rust-0 and `gift-vm`.
3. **Edge-Case Parity Checklist (100% Covered):**
   - `i64::MIN.checked_div_euclid(-1)` / `i128::MIN.checked_div_euclid(-1)` $\to$ `CoreErr(ERR_ARITH_OVERFLOW)` (never hardware `SIGFPE`).
   - `a.div_euclid(b)` and `a.rem_euclid(b)` with $a < 0, b \neq 0$: always satisfies $a = b \cdot q + r$ with $0 \le r < |b|$.
   - `ShiftChecked` with shift amount $\ge 64$ (for `I64`/`U64`) or $\ge 128$ (for `I128`/`U128`) or negative shift $\to$ `CoreErr(ERR_ARITH_SHIFT_RANGE)` (eliminating Rust debug-panic vs. release-masking divergence).
   - `F32`/`F64` are excluded from Zone A `core_m0` and `derive(Eq, Ord, Hash)` (`E-DRV-FLOAT-UNORDERED`), eliminating IEEE-754 NaN payload / FMA / x87 rounding divergence.

---

### 1.3 Zero-UB Bounds Checking & `SafeBumpSlab` Memory Safety Proof (`GFVM-4`)

`gift-vm` enforces two orthogonal defense-in-depth layers with `#![forbid(unsafe_code)]` and `#![deny(clippy::indexing_slicing, clippy::arithmetic_side_effects, clippy::unwrap_used, clippy::expect_used, clippy::panic)]`:

#### Layer 1: Load-Time Linear Bytecode Verifier ($O(|CODE| + |FUNCS|)$)

Before any `GFPLG1` bundle or in-memory `CompiledModule` can execute, `verify_module(module, role)` executes a single linear pass enforcing:
1. **Structural Integrity:** Valid `GFPLG1` 64B LE header, sorted section directory, trailing 32B `BLAKE3("GIFT:GFPLG1:FILE:V1\0")` digest match, and Class 1 information-theoretic preallocation cap (`count <= remaining_bytes / min_elem_bytes`).
2. **Role-Specific Opcode & Import Gating:**
   - Role 4 (`P3.75 const`): `IMPORTS.is_empty()`, zero `YieldHostCall` opcodes, `ReflectQuery` allowed.
   - Role 2 (`std.plugin` Zone A): `IMPORTS` restricted to host-approved pure/capability allowlist (or empty when `allow_effects = []`), zero `ReflectQuery` opcodes.
   - Roles 1 & 3 (Dev/Test & DDC): zero `ReflectQuery` opcodes; Role 3 Zone A `core_m0` additionally requires `IMPORTS.is_empty()` (pure step function) or deterministic `HostReplies` log.
3. **Register & Type-Tag Soundness:** Every instruction's `dst`, `a`, `b` satisfy `< func.frame_locals`; every `Call` argument window `arg_base + arg_len <= func.frame_locals`; every `GetField`/`SetField`/`MakeEnum`/`UnwrapEnum` references a valid `TypeTable` entry and in-bounds field/variant index.
4. **CFG & `ChargeFuel` Dominance:** Every `Jump`, `Branch`, and `SwitchTable` target is an in-bounds PC whose instruction is `Opcode::ChargeFuel`, and every basic block's `ChargeFuel` operand equals $\sum_{i \in B} w(i)$.
5. **Zone A Acyclicity & Static `WCF_upper` Verification:** For Zone A functions, the verifier runs $O(|V| + |E|)$ Kahn/Tarjan topological validation confirming zero cycles in both the intra-procedural CFG and inter-procedural call graph (all iteration occurs strictly via bounded `BoundedFold`), and independently recomputes `WCF_upper(f)` to match the `FUEL_WCF` section bit-for-bit.

#### Layer 2: `SafeBumpSlab` Memory Model & Multi-Tenant Hygiene

`SafeBumpSlab` consists of three grow-capped safe Rust vectors:
- `bytes: Vec<u8>` (raw UTF-8 / byte payloads for `BoundedStr`, `GFCBOR1` buffers),
- `slots: Vec<ValueSlot>` (struct fields, enum payloads, `BoundedVec` / SoA `BoundedMap` elements),
- `headers: Vec<ObjHeader>` (object metadata: `{ type_id: u32, len: u32, cap: u32, gen: u32 }`).

**Safety Invariants:**
1. **Checked Quota Pre-Allocation:** Every allocation checks `slab_bytes_used.checked_add(needed) <= Some(limit)` (`[limits.vm].max_arena_bytes` = 64 MiB default; `[limits.const_eval].max_slab_bytes` = 4 MiB default). Exceeding the quota immediately returns `VmStep::Trap(VmTrap::OutOfMemory)` before mutating any vector.
2. **Zero Use-After-Free / Generational Handle Validation:** Every `ArenaHandle { offset, len, kind, gen }` validates `gen == slab.current_gen`, `kind == expected_kind`, and `offset.checked_add(len) <= Some(backing.len())` via `.get(offset..end)`—making out-of-bounds reads or dangling post-rewind references mathematically impossible.
3. **$O(1)$ `ArenaMark` Rewind & Pooled Reset:** On `Return` (copying scalar or promoted return value) or `Reject` (`CoreErr`), `rewind(mark)` truncates `bytes`/`slots`/`headers` back to `(mark.bytes, mark.slots, mark.headers)` in $O(1)$ and increments `current_gen`. Between plugin invocations in `crossbeam_queue::ArrayQueue<VmInstance>`, `reset_o1(zeroize_on_tenant_switch)`:
   - Same tenant: `.clear()` in ~3 ns (capacity retained, zero reallocation).
   - Tenant switch (`prev_tenant_id != next_tenant_id`): overwrites used prefix `0..high_water_mark` of `bytes` and `slots` via `zeroize::Zeroize` before `.clear()`, preventing cross-tenant residual memory disclosure.

---

### 1.4 Weighted Fuel Metering & Static `WCF_upper` Soundness Theorem (`GFVM-5`)

#### Cost Model

1. **Basic-Block Entry Charge:** Every basic block $B = [i_0, i_1, \dots, i_{k-1}]$ begins with `ChargeFuel(C_block(B))` where $C_{\text{block}}(B) = \sum_{j=0}^{k-1} w(i_j) \ge 1$.
2. **Pre-Execution Proportional Intrinsic Charges:** Before executing any variable-work `IntrinsicCall` or `Copy` on an `ArenaRef`, the VM charges fuel proportional to the exact worst-case operation work:
   - `ArenaCopy(n_bytes, n_slots)`: $2 + \lceil n_{\text{bytes}} / 16 \rceil + n_{\text{slots}}$,
   - `BoundedStr` (concat / slice / UTF-8 check / NFC): $4 + \text{len\_bytes}$,
   - `BoundedVec` (push/pop/get/set): $2$ (or $2 + n$ for linear shift/insert/remove),
   - `BoundedMap` SoA (`get` binary search): $4 + 2 \cdot \lceil \log_2(n + 1) \rceil$; (`insert`/`remove` with `rotate_right`/`rotate_left`): $4 + 2 \cdot \lceil \log_2(n + 1) \rceil + n$,
   - `StaticDfa::is_match(input)`: $4 + \text{input.len()}$ (strictly linear $O(N)$ zero-ReDoS DFA),
   - `GFCBOR1` encode/decode: $8 + 2 \cdot \text{wire\_bytes}$.
3. **`BoundedFold` Upper Bound:** For `BoundedFold { cap_bound: N, body_fn }`, each iteration charges $w_{\text{fold\_step}} = 2$ plus `body_fn`'s execution cost, bounded above by $N \cdot (2 + \text{WCF}_{\text{upper}}(\text{body\_fn}))$.

#### Theorem 1 (`WCF_upper` Soundness for Acyclic Zone A `M0-ANF`)

> **Theorem 1:** Let $M$ be a Zone A `GFPLG1` module accepted by `verify_module`. For every function $f \in M$, define $\text{WCF}_{\text{upper}}(f)$ bottom-up over the acyclic call DAG and each function's acyclic CFG DAG:
> $$\text{WCF}_{\text{upper}}(B) = C_{\text{block}}(B) + \sum_{k \in \text{Intrinsics}(B)} \text{MaxCost}(k) + \sum_{c \in \text{Calls}(B)} \text{WCF}_{\text{upper}}(c) + \max_{B' \in \text{Succ}(B)} \text{WCF}_{\text{upper}}(B')$$
> where $\text{MaxCost}(k)$ substitutes each bounded container's static `@cap(N)` / `Str<N>` / `BoundedMap<K, V, N>` capacity into its proportional cost formula. Then for **every** valid input $x$ and initial fuel budget $F_0 \ge \text{WCF}_{\text{upper}}(f_{\text{entry}})$, executing $f_{\text{entry}}(x)$ terminates in at most $\text{WCF}_{\text{upper}}(f_{\text{entry}})$ fuel units and **never** returns `VmStep::Trap(VmTrap::OutOfFuel)`.

*Proof Sketch:* By double structural induction: (1) outer induction on the reverse topological order of the acyclic call DAG (base case: leaf functions with zero `Call`/`BoundedFold` sites); (2) inner induction on the reverse topological order of each function's acyclic CFG DAG (base case: `Return`/`Trap` exit blocks with $\text{Succ}(B) = \emptyset$). Every executed block $B$ deducts exactly $C_{\text{block}}(B)$ plus at most $\text{MaxCost}(k)$ per intrinsic (since `Bounded*<N>` runtime length $n \le N$ is invariant) and at most $\text{WCF}_{\text{upper}}(c)$ per call (by outer IH), then transitions to a single successor $B' \in \text{Succ}(B)$ whose remaining cost is $\le \max_{B'' \in \text{Succ}(B)} \text{WCF}_{\text{upper}}(B'')$ (by inner IH). Because every path's actual fuel consumption $F_{\text{actual}} \le \text{WCF}_{\text{upper}}(f_{\text{entry}}) \le F_0$, `fuel.checked_sub(cost)` never underflows. $\blacksquare$

#### Class 1 Hard Laws vs. Class 2 `gift.toml` Policies (Law L09)

| Parameter | Classification | Canonical Value / Location |
| :--- | :--- | :--- |
| `Instr` width = 16B; `CoreErr` = 24B; `u32` index space; `WCF_upper` soundness; `prealloc <= remaining / min_elem` | **Class 1 Hard Law** | Immutable protocol / mathematical invariants |
| `[limits.vm].max_arena_bytes` | **Class 2 Policy** | `67_108_864` (64 MiB default in `gift.toml`) |
| `[limits.vm].plugin_fuel_budget` | **Class 2 Policy** | `10_000_000` (default in `gift.toml`) |
| `[limits.vm].max_regs` / `max_call_depth` / `pool_capacity` | **Class 2 Policy** | Configurable in `gift.toml [limits.vm]` |
| `[limits.const_eval].max_fuel_steps` | **Class 2 Policy** | `1_000_000` (default in `gift.toml`, `E-REFLECT-CONST-FUEL-EXCEEDED`) |
| `[limits.const_eval].max_slab_bytes` | **Class 2 Policy** | `4_194_304` (4 MiB default in `gift.toml`, `E-REFLECT-CONST-FUEL-EXCEEDED`) |

---

## Part 2: Air-Gapped `P3.75 const` & Read-Only `std.reflect` Security Proof

### 2.1 100% Zero-RCE Supply-Chain Isolation Proof (`CONST-1`)

In Rust, proc-macros and `build.rs` scripts compile and run arbitrary native code with full developer/CI filesystem, network, and environment access during `cargo build`—creating a structural supply-chain RCE vector. Gift v1.0 bans `build.rs` and proc-macros permanently (Constitution Law L22) and executes all compile-time evaluation (`const fn`, `const let`, `const if`, `const for`, `std.reflect`, and `derive(...)`) strictly inside **`gift-vm` Role 4 at Pipeline Pass `P3.75`**.

#### 4-Role Capability Isolation Matrix

| Capability / Surface | Role 1 (`gift dev` / `test`) | Role 2 (`std.plugin` `GFPLG1`) | Role 3 (Path C DDC Oracle) | **Role 4 (`P3.75 const` & `std.reflect`)** |
| :--- | :---: | :---: | :---: | :---: |
| `YieldHostCall` opcode | Allowed (mocked/host) | Host-allowlisted (`allow_effects`) | Pure `core_m0` or recorded `HostReplies` | **HARD BANNED (`E-REFLECT-CONST-FUEL-EXCEEDED`)** |
| `IMPORTS` section | Allowed | Allowlisted capabilities | Empty (`core_m0`) / replay log | **MUST BE EMPTY (`len == 0`)** |
| `fs` / `net` / `env` / `clock` / `rand` / `extern` | Via Zone B/C handlers | Denied unless host-granted | Strictly deterministic replay | **STRUCTURALLY ABSENT (Zero syscalls)** |
| `ReflectQuery` opcode (`std.reflect`) | **HARD BANNED** | **HARD BANNED** | **HARD BANNED** | **ALLOWED (Read-only, firewalled)** |
| Fuel & `SafeBumpSlab` Ceilings | `[limits.vm]` | `[limits.vm]` + `WCF_upper` | Unbounded / `[limits.vm]` | **`[limits.const_eval]` (`1_000_000` fuel, `4 MiB` slab)** |
| Pointer-to-Int / Address Exposure | Banned | Banned | Banned | **Banned (`SafeBumpSlab` opaque indices only)** |

#### Theorem 2 (Zero-RCE Supply-Chain Non-Interference for `P3.75`)

> **Theorem 2:** Let $P$ be any untrusted third-party Gift package containing arbitrary `const fn`, `const let`, `const if`, `const for`, `std.reflect`, and `derive(...)` declarations. Executing `P3.75` over $P$ inside `gift-vm` Role 4 satisfies:
> 1. **Zero Ambient Authority (Zero RCE):** Role 4's `VmEngine::eval_const(module, type_table, limits)` takes **only** immutable bytecode, immutable `TypeTable` metadata, and a fresh `SafeBumpSlab`. Its Rust type signature accepts no `HostDispatcher`, no file descriptors, no sockets, no clock, and no entropy source. Under `#![forbid(unsafe_code)]`, $P$ cannot invoke any OS syscall (zero `fs`, `net`, `env`, `clock`, `rand`, `exec`).
> 2. **Guaranteed Termination & Resource Containment:** Every basic block executes `ChargeFuel` and every slab allocation checks `max_slab_bytes` (4 MiB). Any infinite loop, exponential `const for`, or allocation bomb traps deterministically with `E-REFLECT-CONST-FUEL-EXCEEDED` in bounded wall-clock time.
> 3. **Bit-Exact Reproducibility:** Because `gift-vm` Role 4 has zero external inputs and serializes results via canonical `GFCBOR1` hashed with `BLAKE3("GIFT:CONST:V1\0")`, identical `(AST, TypeTable, [limits.const_eval])` produces bit-identical `ConstVal` outputs across Linux, macOS, Windows, x86_64, and ARM64—enabling sound Salsa 2022 caching in `.gift_iface`. $\blacksquare$

---

### 2.2 `E-IFC-SECRET-SIZE-LEAK` & `opaque type` Firewall Formal Proof (`CONST-2`)

Reflection introduces two classic security hazards: (a) piercing `opaque type` module encapsulation (e.g., inspecting `Money<Usd>` internals), and (b) compile-time side-channel leakage of `Secret<T>` or `SealedPii<T, Subject, Purpose>` inner types, field layouts, or byte sizes through generic containers (e.g., `type ApiCreds = Boxed<Secret<Str<64>>>`).

#### Formal Inductive Definition of $\mathrm{contains\_secret}(\tau)$ (SSOT Drift Closure #3)

At `P3.75`, the compiler computes the structural secret-taint predicate $\mathrm{contains\_secret}(\tau) \in \{\text{true}, \text{false}\}$ over normalized ground types (closing the gap where Doc 18 named `Secret<T>` explicitly while `SealedPii<T, Subject, Purpose>` in `std.bitemporal` also holds sealed sensitive material):

$$
\mathrm{contains\_secret}(\tau) \;\triangleq\;
\begin{cases}
\text{true} & \text{if } \tau = \text{Secret}\langle\sigma\rangle \;\lor\; \tau = \text{SealedPii}\langle\sigma, S, P\rangle \\
\bigvee_{i=1}^{k} \mathrm{contains\_secret}(\tau_i) & \text{if } \tau = \{ f_1: \tau_1, \dots, f_k: \tau_k \} \;\lor\; \tau = (\tau_1, \dots, \tau_k) \\
\bigvee_{j=1}^{m} \bigvee_{i=1}^{a_j} \mathrm{contains\_secret}(\tau_{j,i}) & \text{if } \tau = \sum_{j=1}^{m} C_j(\tau_{j,1}, \dots, \tau_{j,a_j}) \\
\mathrm{contains\_secret}(\sigma) & \text{if } \tau \in \{ [\sigma; N],\ \text{Option}\langle\sigma\rangle,\ \text{Vec}\langle\sigma\rangle,\ \text{BoundedVec}\langle\sigma, N\rangle \} \\
\mathrm{contains\_secret}(K) \lor \mathrm{contains\_secret}(V) & \text{if } \tau \in \{ \text{Map}\langle K, V\rangle,\ \text{BoundedMap}\langle K, V, N\rangle,\ \text{Result}\langle K, V\rangle \} \\
\mathrm{contains\_secret}(\text{underlying}(\tau)) & \text{if } \tau \text{ is an } \texttt{opaque type} \text{ (computed internally by compiler, never exposed)} \\
\text{false} & \text{for primitives (`Int`, `Bool`, `Str<N>`, `Decimal<S>`, etc.) and empty structs}
\end{cases}
$$

#### Normative Firewall Rules (`REF-OPAQUE-1` & `REF-SECRET-2`)

| Query in `std.reflect` | On External `opaque type` (e.g. `Money<Usd>`) | On Direct `Secret<T>` / `SealedPii<T, S, P>` | On Composite `C` where `contains_secret(C) == true` |
| :--- | :--- | :--- | :--- |
| `type_info<T>()` | **Allowed:** returns `{ name, kind: .Opaque, is_opaque: true, contains_secret, size_bytes, align_bytes }` | **Allowed:** returns `{ name: "Secret" \| "SealedPii", kind: .Opaque, is_opaque: true, contains_secret: true, size_bytes: None, align_bytes: None }` | **Allowed:** returns `{ name, kind, is_opaque: false, contains_secret: true, size_bytes: None, align_bytes: None }` |
| `fields_of<T>()` / `variants_of<T>()` | **Blocked:** `E-REFLECT-OPAQUE-TYPE` (`ReflectErr::OpaqueTypeBlocked`) | **Blocked:** `E-REFLECT-OPAQUE-TYPE` (both are `opaque` in `std.crypto` / `std.bitemporal`) | **Redacted:** for every field `f` with `contains_secret(f.ty)`: `f.is_secret = true`, `f.ty_name = "<redacted:Secret>"`, `f.size_bytes = None`. Non-secret sibling fields remain inspectable. |
| `size_of<T>()` / `layout_of<T>()` | **Blocked:** `E-REFLECT-OPAQUE-TYPE` | **Blocked:** **`E-IFC-SECRET-SIZE-LEAK`** (`spec_immutable: true`, outside `std.crypto`) | **Blocked:** **`E-IFC-SECRET-SIZE-LEAK`** (`spec_immutable: true`, outside `std.crypto`) |
| `const for f in fields_of<C>()` projection `f.get(val)` | N/A | N/A | For `f.is_secret == true`: permitted **only** to skip or emit constant redaction (`"[REDACTED]"`). Projecting, stringifying, hashing, or encoding `f.get(val)` fails with **`E-IFC-SECRET-LEAK`**. |
| Exported associated `const` (`Usd::SCALE`, `Money<Usd>.scale()`) | **Allowed (`REF-OPAQUE-1`):** public contract items never pierce private layout | Only explicitly exported non-secret contract constants | Public contract constants only |

#### Theorem 3 (Compile-Time TINI & Zero-Size-Oracle Non-Interference)

> **Theorem 3:** Let $S_1, S_2$ be any two distinct Gift types of arbitrary structure and byte size (e.g., `Str<32>` vs. `Str<256>` vs. a multi-field record), and let $C\langle X\rangle$ be any generic composite type. For any `const fn` $g$ defined outside `std.crypto` invoking any sequence of `std.reflect` queries on $C\langle\text{Secret}\langle S_i\rangle\rangle$ (or $C\langle\text{SealedPii}\langle S_i, \text{Subj}, \text{Purp}\rangle\rangle$):
> 1. **Value Non-Interference:** Every returned `TypeInfo`, `FieldInfo`, and `VariantInfo` value is bit-for-bit identical for $i = 1$ and $i = 2$. In particular, `f.ty_name == "<redacted:Secret>"` (constant 17-byte string), `f.size_bytes == None`, `type_info.size_bytes == None`, and `type_info.align_bytes == None`.
> 2. **Error Non-Interference:** Any call to `size_of` or `layout_of` fails identically with `E-IFC-SECRET-SIZE-LEAK`; any direct `fields_of`/`variants_of` on `Secret`/`SealedPii` fails identically with `E-REFLECT-OPAQUE-TYPE`.
> 3. **Resource-Channel Non-Interference (Fuel & Slab):** Because `ReflectQuery` builds the redacted `FieldInfo` from the constant string `"<redacted:Secret>"` without traversing inside $S_i$, both the `gift-vm` fuel consumed and the `SafeBumpSlab` bytes allocated are **identical** for $S_1$ and $S_2$—eliminating even compile-time fuel-exhaustion or OOM oracle attacks! $\blacksquare$

#### Zero-RTTI Erasure Proof (`E-REFLECT-RUNTIME-ESCAPE`, `CONST-3`)

`TypeInfo`, `FieldInfo`, `VariantInfo`, and `ComptimeType` are stratified as **comptime-only types** (`is_comptime_only(T) == true`). `P1.0` and `P3.75` reject any function signature, struct field, enum payload, or `let` binding outside `const` context that mentions a comptime-only type (`E-REFLECT-RUNTIME-ESCAPE`). At the conclusion of `P3.75`, every `const for` loop is completely unrolled into straight-line monomorphized `CirBody` statements and every `const` call is folded to a concrete `ConstVal`. Zero reflection tables, zero type-name strings, and zero `ReflectQuery` opcodes survive into `P4 L1-MemIR`, `P6 SMT`, `P7 Rust-0`, or `P8 Wall 2`.

---

### 2.3 Deterministic `derive(...)` Expansion & `+0 LOC` Wall 2 TCB Proof (`CONST-4`)

Gift v1.0 supports macro-free structural derivation for all 7 canonical algebraic contracts: `Eq`, `Ord`, `Hash`, `Codec`, `Display`, `Default`, and `ObsSafe`.

#### Deterministic Expansion Specification

1. **`P1` Registration & `LangItems` Hygiene:** `type T<A, B> = ... derive(Eq, Ord, ...)` desugars at `P1` into `CoherentImplItem { origin: ImplOrigin::Derived }` bound directly to canonical `LangItems` `GlobalDefId`s (100% immune to local shadowing). Minimal structural bounds are emitted exclusively for **non-phantom** type parameters (e.g., `Money<C: Currency>` does not require `C: Eq` for `derive(Eq)`).
2. **Coherence & Safety Pre-Checks (`P1` / `P3.75`):**
   - Duplicate manual + derived `coherent handle` $\to$ `E-COH-OVERLAP`.
   - `derive(Ord)` or `derive(Hash)` without `derive(Eq)` on the same type $\to$ `E-DRV-SUPER-MISMATCH`.
   - Any `F32`/`F64` field in `derive(Eq | Ord | Hash)` $\to$ `E-DRV-FLOAT-UNORDERED`.
   - Any linear capability / `OneShotLease` field in `derive(...)` $\to$ `E-DRV-LINEAR-FIELD`.
   - Any field with `contains_secret(f.ty) == true` in `derive(Codec | Display)` $\to$ `E-IFC-SECRET-LEAK`.
   - **Blanket-Free Std Invariant (`E-STD-DERIVABLE-BLANKET`):** `std.*` forbids blanket `coherent handle<T>` on derivable contracts, preserving 3-Layer Acyclic Bootstrap (`std.prim` with `--bootstrap-std` and zero `derive` $\to$ `std.collections`/`std.num`/`std.codec`/`std.money` $\to$ `std.prelude` pure `export use`).
3. **Canonical Per-Contract Semantics:**

| Contract | Deterministic Structural Expansion (`P3.75` `const for` Unrolling) | Secret / Opaque Interaction |
| :--- | :--- | :--- |
| **`Eq`** | Declaration-order short-circuiting conjunction $\bigwedge_i \text{Eq.eq}(a.f_i, b.f_i)$; sums compare discriminant `tag` first, then payload fields. | Blocked on `Secret<T>` (`E-SEC-SECRET-BRANCH` / opaque); use `std.crypto.ct_eq`. |
| **`Ord`** | Lexicographic declaration-order comparison on fields; sums compare discriminant `tag` (`U16`) first, then payload fields. | Blocked on `Secret<T>` (timing side-channel). |
| **`Hash`** | Feeds canonical domain tag + discriminant `tag` (for sums) + each field in declaration order into deterministic `Hasher`. | Blocked on `Secret<T>` (`E-IFC-SECRET-LEAK`). |
| **`Codec`** | Emits deterministic `GFCBOR1` encoder/decoder keyed by explicit `#N` wire tags or Tier-2 `BLAKE3("GIFT:FIELD:V2\0")` `wire_name`s (sorted canonically per RFC 8949 §4.2 CDE); `decode` returns `Untrusted<T> ! CodecErr` enforcing `when` refinements via `TaintGate`. | **Hard-blocked** if `contains_secret(T)` (`E-IFC-SECRET-LEAK`). |
| **`Display`** | Emits human-readable deterministic record/variant formatting into `TextBuf` (no heap allocation in Zone A `BoundedStr` target). | **Hard-blocked** if `contains_secret(T)` (`E-IFC-SECRET-LEAK`). |
| **`Default`** | Structs: invokes `Default.default()` on every field (or explicit field default); sums: requires unique `default` variant or fails `E-DRV-NO-DEFAULT`. | Allowed only if inner secret type defines an explicit safe default (otherwise rejected). |
| **`ObsSafe`** | Emits structured observability formatting into `TextBuf`; **automatically substitutes literal `"[REDACTED]"`** for any field where `f.is_secret == true` without reading the secret value. | **Safe by construction** (`const if f.is_secret { out.push_str("[REDACTED]") }`). |

#### Theorem 4 (`+0 LOC` Wall 2 TCB Invariance)

> **Theorem 4:** Adding `P3.75 const`, `std.reflect`, and macro-free `derive(...)` adds **exactly 0 lines of code and 0 crate dependencies** to Wall 2 (`gift-verifier`, closed dependency set `{syn, sha2}`).

*Proof:*
1. **Strict Pipeline Ordering:** `P3.75` runs strictly before `P4 L1-MemIR`, `P6 SMT`, `P7 Rust-0`, and `P8 Wall 2`.
2. **Complete Erasure:** Every `const` expression, `std.reflect` query, `const for` loop, and `derive(...)` item is lowered into ordinary concrete `M0-ANF` / monomorphized Rust-0 `impl Gift*` blocks before `P6` and `P8`.
3. **Independent Re-Verification:** Wall 2 (`gift-verifier`) never imports `gift-vm`, never executes bytecode, and never trusts `P3.75` outputs. It parses the final concrete Rust-0 `core_m0` source via `syn`, independently re-extracts every verification condition (`vc_sha256`), checks every `GFC1 v2` proof certificate, checks `TaintGate` / `Secret<T>` / `OneShotLease` invariants, and relies on `rustc -F unsafe_code`. Therefore, even a hypothetical soundness bug in `gift-vm` Role 4 **cannot** cause Wall 2 to accept an unsafe program or forged proof. $\blacksquare$

---

## Part 3: Path C DDC (Diverse Double-Compiling) Oracle Formalization

### 3.1 Threat Model, 3-Way Compilation Diversity & Honest Residual Risk (`DDC-1`)

Under Fundamental Law #4 (*Hardware/OS/Compiler Trusting Trust*, Doc 08), even a formally verified `GFC1 v2` certificate proves properties of the `M0-ANF` / Rust-0 source—not that `rustc`/LLVM translated that source into machine code without a miscompilation bug or supply-chain backdoor. Gift mitigates this via **3-Way Diverse Compilation** on Zone A `core_m0`:

| Execution Path | Lowering Pipeline | Codegen / Execution Backend | Shared Code With Path A |
| :--- | :--- | :--- | :--- |
| **Path A (Production AOT)** | `CirBody` $\to$ `gift-codegen-rust` $\to$ `rustc` | **LLVM** (`opt` + target isel/regalloc) | Baseline |
| **Path B (Alt Native AOT)** | `CirBody` $\to$ `gift-codegen-rust` $\to$ `rustc` | **`rustc_codegen_cranelift`** (completely distinct IR & backend) | `gift-codegen-rust` + `rustc` frontend/MIR |
| **Path C (`gift-vm` Oracle)** | `CirBody` $\to$ `gift-vm-compile` $\to$ `GFVM1` | **`gift-vm` (`#![forbid(unsafe_code)]` interpreter)** | **ZERO `gift-codegen-rust`, ZERO `rustc` MIR/LLVM/Cranelift** |

**Honest Residual Risk Ledger (Law L11):**
- **What Path C Eliminates:** 100% of miscompilations in `gift-codegen-rust`, `rustc` MIR optimizations, LLVM IR/backend passes, and Cranelift codegen on Zone A `core_m0` business logic.
- **Residual *Trusting Trust* Surface & Mitigation:** Because `gift-vm` itself is written in Rust and links `gift-core-axioms::kernels`, a *Trusting Trust* compiler backdoor inside the host `rustc` binary used to compile `gift-vm` could theoretically target both Path A and Path C. Per David A. Wheeler's Diverse Double-Compiling (DDC) methodology, release CI builds a **Path C-Alt** `gift-vm` binary compiled with an independent toolchain (`rustc_codegen_cranelift` or `mrustc` / `rustc_codegen_gcc` bootstrap chain) and asserts bit-exact output equivalence across `(Path A, Path B, Path C-LLVM, Path C-Alt)`.

---

### 3.2 Forward Simulation Bisimulation Formalization (`DDC-2`)

Let $D$ be any Zone A `core_m0` `design` compiled simultaneously to Path A, Path B, and Path C, exposing the uniform 5-argument canonical ABI (`step`, `step_slice`, `step_in_place`; `ADR-024`):

- **Input Tuple:** $I = (S_{\text{cbor}},\ E_{\text{cbor}},\ C_{32},\ H_{\text{replies}})$ where:
  - $S_{\text{cbor}}$ is the canonical `GFCBOR1` encoding of `State` (or `WorkingSet` for `step_slice`),
  - $E_{\text{cbor}}$ is the canonical `GFCBOR1` encoding of `Event`,
  - $C_{32}$ is the exact 32-byte `StepCtx { logical_mono: u64, wall_utc: i64, step_seq: u64, epoch: u64 }`,
  - $H_{\text{replies}}$ is the deterministic replay log of host replies (empty `[]` for pure Zone A `core_m0`).
- **Observable Output Tuple:**
  $$\mathcal{O}_p(I) \;\triangleq\; \bigl(\ S'_{\text{cbor}},\quad \text{Decision}_{\text{cbor}},\quad \text{Outbox}_{\text{cbor}},\quad T_{\text{digest}}\ \bigr)$$
  where:
  - $S'_{\text{cbor}}$ is the canonical `GFCBOR1` post-state (unchanged $S'_{\text{cbor}} = S_{\text{cbor}}$ on `Reject`, including after `step_in_place` Undo-Journal rollback),
  - $\text{Decision}_{\text{cbor}}$ encodes `StepDecision::Commit { outbox_len } | Park { wait_key, outbox_len } | Reject { err: CoreErr(24B) }`,
  - $\text{Outbox}_{\text{cbor}}$ encodes the ordered outbox emission slice `outbox[0..outbox_len]`,
  - $T_{\text{digest}} = \text{BLAKE3}\bigl(\texttt{"GIFT:VM:TRACE:V1\textbackslash 0"} \parallel \text{encode\_trace}(\text{events})\bigr)$ is the domain-separated 32-byte hash of every observable step transition and host-call boundary.

#### Theorem 5 (Forward Simulation Bisimulation: Path A $\cong$ Path B $\cong$ Path C)

> **Theorem 5:** For every well-typed, Wall-2-verified Zone A `core_m0` `design` $D$, every valid input $I$, and every `gift-vm` fuel budget $F_0 \ge \text{WCF}_{\text{upper}}(D.\text{step})$:
> $$\mathcal{O}_{\text{Path A}}(I) \;=\; \mathcal{O}_{\text{Path B}}(I) \;=\; \mathcal{O}_{\text{Path C}}(I) \quad \text{(bit-for-bit byte equality)}$$

*Why Bisimulation Holds Without Weakening:*
1. **Shared Semantic Kernels:** All `Decimal<S>` (`I256` + `EuclidScale`), `BoundedStr`, `BoundedVec`, SoA `BoundedMap`, `StaticDfa`, and `GFCBOR1` operations execute the exact same `#![no_std]` `gift-core-axioms::kernels` algorithms.
2. **Total Deterministic Error Codes:** Every checked arithmetic overflow, Euclidean division by zero, or refinement failure produces the exact same 24-byte `CoreErr { code, span, ctx }` with zero uninitialized padding bytes.
3. **Zero Unspecified Evaluation Order:** `CirBody` / `M0-ANF` is in A-Normal Form (every sub-expression is explicitly sequenced into named SSA bindings before lowering to either Rust-0 or `GFVM1`), eliminating argument-evaluation-order or short-circuit discrepancies.
4. **Zero `OutOfFuel` Divergence:** By Theorem 1, supplying $F_0 \ge \text{WCF}_{\text{upper}}(D.\text{step})$ guarantees Path C never diverges from Path A/B due to fuel exhaustion.

---

### 3.3 Zone A `core_m0` Differential Fuzzing & Triage Protocol (`DDC-3`)

To operationalize Theorem 5 continuously in CI (`gift doctor --ddc-verify` and PR fuzz gates):

1. **Dual-Axis Fuzzing Harness (`bolero` / `libAFL`):**
   - **Axis 1 (Data Fuzzing on User `core_m0` Designs):** Structure-aware generators synthesize boundary-heavy `(State, Event, StepCtx)` triples—targeting `i64::MIN`/`i128::MIN`, `Decimal<S>` `I256` rounding boundaries (`0.5` ties for `HalfEven`), `BoundedMap` full-capacity `rotate_right`/`rotate_left` splits, `BoundedFold` at `0`/`1`/`N`, and `step_in_place` `Reject` Undo-Journal rollbacks.
   - **Axis 2 (Synthetic Program Fuzzing on Compiler/VM):** Grammar-guided `CirBody` generator synthesizes random well-typed Zone A micro-programs exercising all `GFVM1` opcode families (`F0..F6`), compiles them through Path A, Path B, and Path C, and asserts $\mathcal{O}_A = \mathcal{O}_B = \mathcal{O}_C$.
2. **Deterministic 3-Way Divergence Triage Matrix:**

| Observed Equivalence Class | Root-Cause Classification | Automated CI Action |
| :--- | :--- | :--- |
| $\mathcal{O}_A = \mathcal{O}_B = \mathcal{O}_C$ | **PASS** | Record coverage & `BLAKE3` seed digest |
| $\mathcal{O}_A \neq \mathcal{O}_B = \mathcal{O}_C$ | **Path A (`rustc`/LLVM) Miscompilation** | Hard CI fail; shrink to minimal `GFTREC01` witness; block release |
| $\mathcal{O}_B \neq \mathcal{O}_A = \mathcal{O}_C$ | **Path B (Cranelift) Miscompilation** | Hard CI fail; shrink witness; file upstream Cranelift reproducer |
| $\mathcal{O}_C \neq \mathcal{O}_A = \mathcal{O}_B$ | **`gift-vm` / `gift-vm-compile` Bug** | Hard CI fail; shrink witness; halt `gift dev` / `std.plugin` / `P3.75` release |
| $\mathcal{O}_A, \mathcal{O}_B, \mathcal{O}_C$ pairwise distinct | **CRITICAL: Nondeterminism / UB /ABI Padding Leak** | Immediate P0 release freeze; dump `GFCBOR1` diff + `CoreErr` hex |

---

## Part 4: Cross-Document SSOT Drift Closures, Formal Lock Registry & 25-Law Audit

### 4.1 Five Concrete SSOT Drifts Caught & Closed

| # | Source Document(s) | Detected Drift | Surgical Resolution Lock |
| :---: | :--- | :--- | :--- |
| **1** | `05_GIFT_VM_GFVM1_SPEC.md` (L3) | Still states `gift-vm` unifies **3** roles (pre-M32), omitting Role 4 (`P3.75 const` & `std.reflect`). | Synchronize Doc 05 with `ADR-026` & Doc 44: `gift-vm` unifies **4** roles (`dev/test`, `std.plugin`, Path C DDC, `P3.75 const`/`std.reflect`). |
| **2** | `05_GIFT_VM_GFVM1_SPEC.md` (L6), `ADR-026` (L437) | Lists `ValueSlot::ScaledI64 { mantissa, scale }`, drifting from `ADR-025` / Rust-0 `Decimal<S>` (`i128` mantissa + `I256` intermediate + `0x08 EuclidScale`). | **Lock `GFVM-2`:** Replace `ScaledI64` with `ValueSlot::Decimal128 { mantissa: i128, scale: u8 }` dispatching to `gift-core-axioms::kernels::decimal` (`I256`). |
| **3** | `18_GOD_TIER_SECOND_HOSTILE_AUDIT...` (L112–118) | `REF-SECRET-2` formalizes `contains_secret(T)` for `Secret<T>` without explicitly enumerating `std.bitemporal.SealedPii<T, S, P>`. | **Lock `CONST-2`:** Extend $\mathrm{contains\_secret}(\tau)$ base case explicitly to both `Secret<T>` and `SealedPii<T, Subject, Purpose>`, plus fuel/slab side-channel invariance. |
| **4** | `15_GOD_TIER_GENERIC_TRAIT...` (L126, L291) | L126 uses pre-M36 pre-arrow `with` (`E-SYN-PRE-ARROW-WITH`); L291 omits `E-IFC-SECRET-SIZE-LEAK` and `E-REFLECT-CONST-FUEL-EXCEEDED`. | Align Doc 15 examples to M36 Return-First `-> T ! E with Eff` order and cite unified `gift.diag.v1` codes #85–#90 from Doc 44. |
| **5** | M32 Track 5 lock vs. `APPENDIX_B_GIFT_TOML_LIMITS.toml` (L87–89) | Early M32 notes used `[comptime]` with 16 MiB arena, whereas M33/M36 `APPENDIX_B` locked `[limits.const_eval]` with `max_slab_bytes = 4_194_304` (4 MiB). | Lock `APPENDIX_B` `[limits.const_eval]` (`max_fuel_steps = 1_000_000`, `max_slab_bytes = 4_194_304`) as sole SSOT. |

### 4.2 Formal Lock Registry (`GFVM-1..5`, `CONST-1..4`, `DDC-1..3`)

- **`GFVM-1`:** 16-byte fixed-width `#[repr(C)] Instr` over flat `u32` register windows with checked frame bounds and `ValueSlot::Uninit` initialization.
- **`GFVM-2`:** `ValueSlot::Decimal128 { mantissa: i128, scale: u8 }` + exact 24B `CoreErr` + role-gated `ComptimeType(TypeId)` (zero `ScaledI64` drift).
- **`GFVM-3`:** Single-source `#![no_std]` `gift-core-axioms::kernels` sharing for `I256` `Decimal<S>`, `EuclidScale`, `DivEuclid`/`RemEuclid`, `BoundedStr`, `BoundedVec`, SoA `BoundedMap`, `StaticDfa`, and `GFCBOR1`.
- **`GFVM-4`:** Two-layer zero-UB safety: $O(|CODE|+|FUNCS|)$ linear load-time verifier + `#![forbid(unsafe_code)]` `SafeBumpSlab` with generational `ArenaHandle`, pre-alloc quota, $O(1)$ rewind, and tenant-switch `zeroize`.
- **`GFVM-5`:** Weighted basic-block `ChargeFuel` + pre-execution proportional intrinsic fuel + load-verified topological `WCF_upper` guaranteeing zero mid-step `OutOfFuel` on Zone A when $F_0 \ge \text{WCF}_{\text{upper}}$.
- **`CONST-1`:** Air-gapped `gift-vm` Role 4 (`IMPORTS.is_empty()`, `YieldHostCall` banned, zero IO/net/fs/env/clock/rand, `[limits.const_eval]` bounded, `BLAKE3("GIFT:CONST:V1\0")` cached).
- **`CONST-2`:** Recursive $\mathrm{contains\_secret}(\tau)$ covering `Secret<T>` and `SealedPii<T, S, P>`; `REF-OPAQUE-1` (`E-REFLECT-OPAQUE-TYPE`) + `REF-SECRET-2` (`E-IFC-SECRET-SIZE-LEAK` / `E-IFC-SECRET-LEAK`) with value, error, fuel, and slab-byte non-interference.
- **`CONST-3`:** Comptime-only stratification of `std.reflect` types (`E-REFLECT-RUNTIME-ESCAPE`) with 100% erasure prior to `P4`/`P6`/`P7`/`P8` (zero RTTI).
- **`CONST-4`:** Deterministic `LangItems`-bound `derive(Eq, Ord, Hash, Codec, Display, Default, ObsSafe)` expansion with `+0 LOC` Wall 2 TCB invariance.
- **`DDC-1`:** 3-Way Diverse Compilation (Path A LLVM vs. Path B Cranelift vs. Path C `gift-vm`, plus Path C-Alt bootstrap verification) with honest *Trusting Trust* residual risk ledger.
- **`DDC-2`:** Bit-exact Forward Simulation Bisimulation over uniform 5-arg `core_m0` ABI (`next_state_cbor`, `StepDecision`, `outbox_cbor`, `BLAKE3("GIFT:VM:TRACE:V1\0")`).
- **`DDC-3`:** Dual-axis Zone A `core_m0` differential fuzzing (`bolero`/`libAFL`) + 3-way divergence triage matrix + `GFTREC01` witness shrinking.

### 4.3 25-Law Supreme Audit Constitution Verification

All 25 laws of `00_SUPREME_AUDIT_CONSTITUTION.md` are verified with zero regressions: **L02** (Pure Design Only, zero Rust implementation), **L04–L07** (`+0` `@` attributes, `7` top-level constructs, `30` global keywords), **L09** (Class 1 hard laws vs. Class 2 `gift.toml` limits), **L11** (Honest Law #4 *Trusting Trust* residual risks), **L12** (`+0 LOC` and `+0` crates to Wall 2 `{syn, sha2}`), **L14** (Zone A zero-`alloc`/zero-`unsafe`/total + Mode 3 `Secret<T>`/`SealedPii` IFC), **L20** (`Decimal<S>` `I256` single-rounding & `0x08 EuclidScale` parity), **L22** (100% Zero-RCE supply chain via Role 4 air-gapped `P3.75`), and **L25** (5 cross-document SSOT drifts identified and closed).
