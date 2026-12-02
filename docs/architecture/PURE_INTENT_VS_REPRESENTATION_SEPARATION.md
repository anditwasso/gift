> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md)

# Pure Human Intent vs. Compiler Representation Trade-Offs

| Metadata | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-ARCH-PURE-INTENT-REPR-2026` |
| **Design baseline** | `Gift v0.2.0` (27-Crate Workspace / Clean Spec v1.0) |
| **Status** | Architecture explanation and design evidence |
| **Conventions** | `MUST`, `MUST NOT`, `SHALL`, `SHOULD`, `MAY` are interpreted per [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) and [RFC 8174](https://datatracker.ietf.org/doc/html/rfc8174) |
| **SSOT Cross-References** | [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [`LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`](../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md) · [`docs/domains/README.md`](../domains/README.md) · [Rust-0 Codegen Standard](RUST0_MASTERPIECE_CODEGEN_STANDARD.md) · [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) |
| **Workspace Implementation Anchors** | `crates/gift-ir/src/repr_synth.rs` · `crates/gift-ir/src/liveness_layout.rs` · `crates/gift-ir/src/polyhedral_vec.rs` · `crates/gift-verify/src/range_cert.rs` · `crates/gift-typeck/src/jpi5.rs` · `crates/gift-codegen/src/rust0_masterpiece.rs` · `crates/gift-codegen/src/ssa_graph_color.rs` |

## 1. Engineering Realization of Selective Control & Observability Symmetry

Selective control leaves domain decisions with the author and derives implementation choices where the inputs determine them—enabling all ten computing industries ([`docs/domains/README.md`](../domains/README.md), `D01`–`D10`) to share the same frozen 21-word surface grammar with zero new global keywords. The [intent redlines](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) identify decisions that require explicit human authority. Current `giftc inspect` exposes aggregate observations. The [observability requirement](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) concerns traceability from a decision to its originating source via `GFTSPAN1` and `GFTDEC01`.

> **Architectural Red Line**: Whenever a low-level representation artifact (`'a`, `usize`, mandatory `#1`, manual `I64` widening casts, or manual `#[repr(C)]` padding) is forced into everyday Zone A/B domain code, Selective Control has been violated. Sections `§2`–`§4` specify the exact synthesis pipelines and trade-off ledger.

## 2. Wire-tag identity and schema evolution

A field's wire identity survives source ordering and layout changes. Reserve retired identities so that a later field cannot inherit them. Follow [Clean Spec §07](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) for normative compatibility and the [seam workflow](../guides/POLYGLOT_MIGRATION.md) for evidence.

The [tag allocator](../../crates/gift-ir/src/repr_synth.rs) accepts fields and a prior tag map. It preserves eligible pins and tombstones and assigns free positive tags deterministically. The [current frontend](../../crates/gift-syntax/src/lower.rs) builds its prior information from inline tombstones, invokes tag validation and discards the allocated map. The [CLI package lock](../reference/CLI_REFERENCE.md#giftc-commands) records a manifest hash. Persisting tag assignments across builds and testing real cross-version consumers require additional integration and evidence. [Historical compatibility obligations](../../OPEN_GAPS.md#historical-obligation-routing)

## 3. Why Machine Types (`I64`) Must Not Contaminate Pure Intent

### 3.1 The Abstraction Leak of Machine Integer Widths

`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` §4.1 already bans platform-dependent `usize`/`isize` in user code (confining `PtrInt` strictly to Zone C with `!Codec`, `!DetHash`, `!Persisted`, `!ZoneA`) to guarantee cross-architecture determinism across `x86_64`, `AArch64`, `RV64`, and `Wasm-Det`.

Even fixed-width machine types (`I64`, `U32`, `U8`), however, remain **machine representation choices**, not domain intent:

- A percentage (`0..=100`), a retry count (`0..=8`), or an RGB channel (`0..=255`) is defined by its **mathematical domain invariant**, not by whether a CPU register is 8 or 64 bits wide.
- Forcing developers to pick `I64` everywhere wastes L1d cache bandwidth and inflates struct sizes; forcing developers to hand-pick `U8`/`U16` everywhere forces manual widening casts on every intermediate expression to avoid premature `ArithFault::Overflow (0x0010)`.

### 3.2 The Three-Stage Intent-to-Machine Lowering Pipeline

The Gift lowering design decouples domain semantics from machine bit-width selection through a deterministic, proof-carrying three-stage pipeline:

$$\text{Intent-Level Type + } \texttt{always}/\texttt{keep}/\texttt{never} \;\xrightarrow{\text{Stage 1–2 (}\texttt{range\_cert.rs}\text{)}}\; \texttt{VerifiedRange } [\text{min}, \text{max}] \;\xrightarrow{\text{Stage 3 (}\texttt{repr\_synth.rs}\text{)}}\; \text{Minimal Machine Width + Zero-Check Lowering}$$

#### Stage 1: Intent-Level Domain Types and Invariants

Authors declare domain meaning using nominal types, `Decimal<S>`, SI `unit` dimensions (`crates/gift-typeck/src/decimal_unit.rs`), and `always`/`keep`/`never` invariants (`spec/01` §2.4):

```gift
type DiscountPct {
  value: Int
  always bounds: value >= 0 && value <= 100
}
```

#### Stage 2: Proven Closed Interval (`VerifiedRange` in `crates/gift-verify/src/range_cert.rs`)

`crates/gift-verify/src/range_cert.rs` runs deterministic, fail-closed `i128` closed-interval propagation (`derive_verified_ranges`) over each `UpqFunctionArena` in an `UpqModule`:

- **Tracked IR Semantics**: Constants, bounded arithmetic (`IAdd`, `ISub`, `IMul`, `IDivS`, `INeg`), bitmasks and shifts (`BitAnd`, `BitOr`, `BitXor`, `Shl`, `ShrU`, `ShrS`), `Select`, acyclic `Phi` joins, and path-sensitive `Branch`/`ICmp`/`Assume` guard refinements (`IntervalBounds::meet` / `IntervalEnv::join_all`).
- **Cryptographically Bound Certificate**: Every arithmetic node (`IAdd`, `ISub`, `IMul`, `IDivS`) whose proven closed interval `[min, max]` fits within `[I64_MIN_I128, I64_MAX_I128]`—and for `IDivS`, strictly excludes division by `0` and `i64::MIN / -1`—receives a `VerifiedRange` containing `func_name`, `node_id`, exact `i128` bounds `(min, max)`, a domain-separated `gift_ir::hash` commitment (`cert_hash` under `HashDomain::Gfc3V1` + `GFC3-RNG-V1\0`), and a canonical `proof_cert_id` (`"GFC3-RNG-<32-hex>"`).
- **Independent Soundness Re-Check**: `verify_range_bundle_soundness` independently re-derives function intervals, checks constant-time digest equality (`ct_eq_digest`), rejects duplicates/inverted intervals/unsafe divisions, and verifies sound containment `[derived_min, derived_max] ⊆ [cert.min, cert.max]`.
- **Fail-Closed Discipline**: Unknown parameters without closed guards, loop-widened values, potential overflows, or potentially-zero divisors receive **no** `VerifiedRange` certificate and retain deterministic `ArithFault (0x0010..0x0015)` traps (`spec/02` §4.2).

#### Stage 3: Automatic Machine Bit-Width Narrowing & Overflow Erasure (`crates/gift-ir/src/repr_synth.rs`)

Consuming the certified `[min, max]` interval from Stage 2, `crates/gift-ir/src/repr_synth.rs::synthesize_int_repr` selects the tightest native machine representation and eliminates redundant runtime traps:

| Proven Closed Interval `[min, max]` | Synthesized Machine Width (`synthesize_int_repr`) | Runtime Overflow / Trap Lowering |
| :--- | :---: | :--- |
| `[0, 255]` (e.g., `always x >= 0 && x <= 100`) | `u8` (1 B) | Zero overflow checks; branchless arithmetic |
| `[-128, 127]` | `i8` (1 B) | Zero overflow checks; branchless arithmetic |
| `[0, 65_535]` | `u16` (2 B) | Zero overflow checks; branchless arithmetic |
| `[-32_768, 32_767]` | `i16` (2 B) | Zero overflow checks; branchless arithmetic |
| `[0, 4_294_967_295]` | `u32` (4 B) | Zero overflow checks; branchless arithmetic |
| `[-2_147_483_648, 2_147_483_647]` | `i32` (4 B) | Zero overflow checks; branchless arithmetic |
| `[0, u64::MAX]` or `[i64::MIN, i64::MAX]` (certified) | `u64` / `i64` (8 B) | Proof-erased branchless ops (`wrapping_*` in Rust-0 via `can_erase_overflow` in `crates/gift-codegen/src/rust0_masterpiece.rs`, annotated with `GFC3-RNG-*`) |
| Unproven / loop-widened / unguarded | Canonical `i64` (or `i128` for widened intermediates) | Fail-closed checked arithmetic (`checked_*` -> `ArithFault 0x0010..0x0015` -> `Outcome4::HALT`) |

**End-to-End Example**: Given `always x >= 0 && x <= 100` and `always y >= 0 && y <= 100`, `range_cert::derive_verified_ranges` proves `x, y ∈ [0, 100]` and `x + y ∈ [0, 200] ⊆ [0, 255]`. `repr_synth::synthesize_int_repr` lowers `x`, `y`, and `x + y` to `u8` with zero overflow checks, while `crates/gift-ir/src/liveness_layout.rs::pack_record_layout` packs adjacent narrowed fields cleanly into 64-byte cache lines.

**Unified `T0`–`T3` Proof-Tier Honesty (`spec/00` §6.1)**: This pipeline provides **`T2` (per-build VC/certificate)** soundness backed by independent re-verification (`verify_range_bundle_soundness`). In accordance with Hard Wall 1 (`spec/00` §9, Rice/Halting/`QF_NIA` undecidability), nonlinear or unguarded arithmetic fails closed to checked arithmetic rather than speculating widths.

### 3.3 The Exact Bidirectional Inference Boundary (`crates/gift-typeck/src/jpi5.rs` & 3-Tier `GFI2`)

Making machine types invisible inside logic does **not** mean abandoning explicit contracts everywhere. Gift's design draws a razor-sharp architectural boundary between **private implementation internals** and **public module/ABI boundaries**:

| Scope | Type & Contract Annotation Rule | Compiler Engine & Algorithmic Reason |
| :--- | :--- | :--- |
| Function bodies and private helpers | Local inference reduces annotations where implemented. | [`jpi5.rs`](../../crates/gift-typeck/src/jpi5.rs) contains a bidirectional inference library. The current CLI frontend calls [`check_upq_module`](../../crates/gift-typeck/src/driver.rs) over lowered IR. Each entry point has its own supported inference. |
| **Public Module Signatures (`pkg` / `workspace.gift` / `lib.gift`), `port` Interfaces, & `GFABI1` Seams** | **Explicit domain contracts REQUIRED** (parameter & return domain types, `by Eff` effect rows, `always`/`keep`/`never` contracts) | 1. **$O(1)$ Incremental Compilation (0/1-hop Early Cutoff)**: 3-tier `GFI2` (`GFI2-GUA` / `GFI2-PRIV` / `GFI2-SRC`, `spec/07` §3.2, `spec/08` §3.1) computes depth-1 nominal slot hashes (`nominal_slot_root_sha256`, `abi_layout_root_sha256`, `proof_contract_root_sha256`). Editing a private body or comment never alters downstream `EdgeKind::PublicDep` fingerprints in `gift-lsp` (Salsa 2022).<br>2. **Stable Cross-Boundary ABI (`GFABI1`)**: Public FFI and `.so`/`.dll` seams (`spec/07` §3.3) forbid implicit layout reordering or niche compression and enforce `ZERO-PAD-INVARIANT` and `VWT_v1`/`PWT_v1` stability.<br>3. **Auditability**: Public signatures serve as human- and verifier-readable security/domain boundaries across $Z_A <: Z_B <: Z_C$. |

### 3.4 Downstream Client & UI Boundary (`v1.2+` Planned Design Contract)

This section is the downstream client design (detailed for local-first and reactive UI workloads in [`D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md`](../domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md)). The [CLI reference](../reference/CLI_REFERENCE.md) lists the shipped generation targets. The [roadmap](../../ROADMAP.md) and [acceptance ledger](../../OPEN_GAPS.md#historical-obligation-routing) track delivery.

1. **Client generation.** The downstream generator consumes one canonical schema and shared constraints. Rendering belongs to the host UI framework. Check the schema version or fingerprint at ingress, reject a mismatch before state changes, and keep secret inputs out of generated responses. At text and JavaScript seams, choose an exact encoding for integers beyond the safe range and for scaled decimals, then verify host round trips. [Wire and binding checks](../../contracts/README.md)
2. **Shared validator.** Derive both validators from the same supported invariants and test matching acceptance and rejection for UTF-8 byte length, fixed-point boundaries, and cross-field conditions. The client design retains the strict budget of fewer than 16,384 bytes for the pinned, optimized `wasm32-unknown-unknown` validator. Review the `no_std`, no-allocation, fixed-buffer assumptions with the actual binary, and instantiate it through the real host.
3. **Optimistic writes.** A read-only `StaleSnapshot<E>` can serve as a merge base. An `OccHandle<E>` carries entity identity, base version and schema identity. While `Submitting`, the exact same command reuses its accepted idempotency identity and a different command is refused. A commit must advance the version. A stale conflict invalidates the prior attempt. Recovery rebases the draft against the newer snapshot before issuing a fresh submission. Test the acknowledgement, duplicate, conflicting, stale and recovery paths through the consumer.
4. **Causal projection.** A Z-set stores finite integer weights and removes zero-weight entries. Incremental joins account for the new-left/old-right, old-left/new-right and new-left/new-right terms. Incremental distinct tracks crossings of zero into positive membership and back. Verify against full recomputation, including deletions and simultaneous updates. A patch consumer rejects schema mismatch and regressing logical clocks and handles a repeated transaction idempotently. Bound claims about work by the affected keys, indexed state, and produced output.

## 4. Reading independent design axes

The following ledger summarizes every core representation and compilation trade-off in Gift's representation design, pinpointing where human intent ends, where deterministic compiler synthesis takes over, and how Observability Symmetry is enforced.

| Design axis | Author-owned boundary | Design direction | Local implementation | Evidence to inspect |
| :--- | :--- | :--- | :--- | :--- |
| **1. Explicit vs. Inferred Types** | Public signatures and effect contracts | Local inference | [Static compiler stages](README.md) | Observe the current type-checker path. Use the inference library's tests for its own supported forms. |
| **2. Explicit tags and synthesized wire identity** | Stable identities, external contracts and tombstones | Deterministic allocation with a persistent prior map | [Current tag handling](#2-wire-tag-identity-and-schema-evolution) | Establish cross-version compatibility through real wire consumers. |
| **3. Machine Integer Widths (`I64`) vs. Proven-Interval Narrowing** | Domain types (`Decimal<S>`, SI `unit`, nominal `Int`) and `always`/`keep`/`never` range invariants (zero `usize`/`isize`) | `i128` closed-interval propagation (`VerifiedRange`) -> `synthesize_int_repr` automatic narrowing (`u8`/`i8`/`u16`/`i16`/`u32`/`i32`/`u64`/`i64`) | `crates/gift-verify/src/range_cert.rs`, `crates/gift-ir/src/repr_synth.rs`, `crates/gift-typeck/src/decimal_unit.rs` | `GFTSPAN1`-mapped synthesized width & interval `[lo, hi]` projection; fail-closed widening on unguarded inputs |
| **4. Checked and range-based arithmetic** | Numeric contracts and failure semantics | Erase only checks justified within the applicable range rules | [Rust-0 implementation boundary](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#22-automatic-elimination-of-five-low-level-borrow-traps--zero-a-philosophy) | Observe compiler-side range decisions and verify final product binding independently where required. |
| **5. Physical layout and external ABI** | Stable external representation | Internal layout choices within the declared contract | [ABI specification](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) and [layout library](../../crates/gift-ir/src/liveness_layout.rs) | Exercise actual offsets, padding and consumer layout. The CLI reports aggregate compiler metrics. |
| **6. Explicit `'a` Lifetimes vs. MVS-2A & `ArenaIdx<T>` Synthesis** | Mutable value semantics (MVS-2A), zero `'a` in `.gift`, and `never: CowClone` in Zone A (`within CowClone(0)`) | Sparse backward liveness & last-use `.clone() -> move` downgrade, 3-state Perceus-2 in-place reuse, automatic elimination of the 5 Rust borrow traps, `ArenaIdx<T>` / `StaticArena<T, N>` lowering, `PersistedCps` `'static` frame enforcement | `crates/gift-mem`, `crates/gift-ir/src/liveness_layout.rs` (`compute_liveness_and_last_uses`), [Rust-0 Codegen Standard §2.2](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#22-automatic-elimination-of-five-low-level-borrow-traps--zero-a-philosophy) | Per-expression `ReuseHit` / `CowFallback` projection with byte-copy estimate; `never: CowClone` hard reject in $Z_A$; `E-CAP-NOT-PERSISTED` / `E-LIFE-CPS-NON-STATIC` |
| **7. Manual Register/SIMD Plumbing vs. Automated Backend Scheduling** | Pure loops, bounded slices, and `within` cost budgets | Polyhedral loop/SIMD auto-vectorization, Sea-of-Nodes GCM, SCCP/GVN/LICM, E-Graph cost extraction, Pettis-Hansen hot/cold BB chaining, SSA graph-coloring register allocation | `crates/gift-ir/src/polyhedral_vec.rs`, `crates/gift-ir/src/sea_of_nodes_gcm.rs`, `crates/gift-ir/src/sccp_gvn_licm.rs`, `crates/gift-ir/src/egraph.rs`, `crates/gift-codegen/src/ssa_graph_color.rs`, `crates/gift-codegen/src/regalloc.rs` | Deterministic IR/cost-model dumps; zero-UB `SL-01`..`SL-06` and `R-01`..`R-04` parity across all 6 Direct-IR lanes |
| **8. 0-`rustc` Direct-IR vs. Ejectable Rust-0 Workspace** | Selecting build target (Native/Wasm/SPIR-V/CT/FFI) or invoking zero-lock-in ejection (`giftc eject` / `giftc bindgen`) | Primary compilation lowers `GPQ-SSA` directly across Native/Cranelift/Wasm/SPIR-V lanes; optional ejectable path emits a 3-zone acyclic Rust 2024 workspace (`core_domain` / `app_workflow` / `host_runtime`) with `#![forbid(unsafe_code)]` and 16-rule (`R01`–`R16`) `10,000 bps` audit | `crates/gift-codegen/src/{x86_64,aarch64,riscv64,wasm_emit,spirv_emit,rust0_masterpiece}.rs`, `spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`, [Rust-0 Codegen Standard](RUST0_MASTERPIECE_CODEGEN_STANDARD.md) | Stripped vs. debug `.text` SHA-256 byte-equality gate; 6-way cross-architecture DDC; 16-rule Clippy Pedantic zero-warning gate on ejected Rust-0 |

## 5. Normative Audit Invariants

Every future specification change, compiler pass, or language extension in the Gift workspace `MUST` pass four architectural gates derived from this constitution:

1. **Zero Plumbing Leakage Gate**: No PR may introduce mandatory machine-width annotations (`usize`, `isize`, or redundant `I64` casts), mandatory `#N` tags on unpinned domain structs, or surface `'a` lifetime annotations into `.gift` syntax (`spec/01` §1.2–1.3).
2. **Fail-closed synthesis.** Representation narrowing and arithmetic erasure require adequate range evidence. Wire identity follows [the tag contract](#2-wire-tag-identity-and-schema-evolution). Use the owning stage to verify its own failure behavior.
3. **Observability Symmetry Gate**: Every synthesized width, erased check, wire tag, and layout decision `MUST` be projectable back to `GFTSPAN1` / `GFTDEC01` source spans in `gift-lsp` and `giftc` diagnostics.
4. **Dependency boundary.** [Wall 2 policy](../../TRUST_BOUNDARY.md) owns independent verification and its dependencies. [Toolchain profiles](../reference/TOOLCHAIN.md) describe the selected Wall 1 dependency closure.
