# Pure Human Intent vs. Compiler Representation Trade-Offs

| Metadata | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-ARCH-PURE-INTENT-REPR-2026` |
| **Version** | `Gift v0.2.0` (`Star-11` Workspace / Clean Spec v1.0) |
| **Status** | `Normative` |
| **Conventions** | `MUST`, `MUST NOT`, `SHALL`, `SHOULD`, `MAY` are interpreted per [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) and [RFC 8174](https://datatracker.ietf.org/doc/html/rfc8174) |
| **SSOT Cross-References** | [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) · [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [`spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md`](../../spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) · [`docs/architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md`](./LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md) |
| **Star-11 Implementation Anchors** | `crates/gift-ir/src/repr_synth.rs` · `crates/gift-ir/src/liveness_layout.rs` · `crates/gift-ir/src/polyhedral_vec.rs` · `crates/gift-verify/src/range_cert.rs` · `crates/gift-typeck/src/jpi5.rs` · `crates/gift-codegen/src/rust0_masterpiece.rs` · `crates/gift-codegen/src/ssa_graph_color.rs` |

---

## 1. The Selective Control Axiom

### 1.1 First-Principles Formulation

Gift Core v1.0 is governed by the **Selective Control Axiom** (`spec/00_CONSTITUTION_AND_BOUNDARIES.md` §1):

> **Axiom (Selective Control).** Human authors `MUST` declare only non-derivable domain and safety intent; every representation, layout, wire-encoding, ownership-lowering, and scheduling decision that can be mechanically derived from that intent `MUST` be synthesized by the compiler and verified fail-closed.

This axiom is coupled with two hard constitutional invariants:

1. **Minimum Description Length (MDL) Discipline** (`spec/00` §1.2, `spec/01` §1.2): Every construct in the frozen 21-word `LL(1)` surface grammar (17 global keywords, 2 contextual keywords `in`/`by`, 2 loop-only keywords `break`/`continue`; zero `@`, `;`, `/* */`, `?.`, `unsafe`, macros, or `*` wildcard imports) `MUST` reduce total description length $\Delta L(G) + \Delta \sum_{p \in \mathcal{P}} L(p \mid G) < 0$. Surface syntax `MUST NOT` spend vocabulary entropy on low-level machine plumbing that the compiler can derive deterministically.
2. **Observability Symmetry Law** (`spec/00` §7): Pushing representation plumbing out of `.gift` source does not permit opaque compiler magic. Every compiler-synthesized representation decision—wire-tag assignment, integer bit-width narrowing, overflow-check erasure, cache-line struct packing, and MVS-2A in-place reuse vs. `CowFallback`—`MUST` emit a deterministic, `GFTSPAN1`-mapped projection (LSP inlay/hover, CLI report, SARIF 2.1.0) and `MUST` support fail-closed `--strict` gates.

### 1.2 Orthogonal Partition: Pure Human Intent vs. Compiler Representation Plumbing

All concepts in Gift v0.2.0 (`Star-11`) fall strictly on one side of the intent/representation boundary:

| Dimension | Pure Human Intent (Surface `.gift` Domain) | Compiler Representation Plumbing (Synthesized in `Star-11`) |
| :--- | :--- | :--- |
| **Domain Invariants & Contracts** | `always`, `keep`, `never`, `check` predicates; `within` resource/time budgets (`spec/01` §2.4–2.5) | Verification condition (VC) lowering, SMT/interval proof search (`crates/gift-verify`), `GFC3-v1 Raw` certificate emission (`crates/gift-verify/src/gfc3_emit.rs`), Wall 2 `gift-tcb-core` checking |
| **Algebraic Effects & Boundaries** | First-order `port` declarations and `by PortA, PortB` effect rows (`spec/01` §2.4, `spec/02` §2.1); `Outcome4` failure semantics | Effect-row monomorphization or `GFPORT1` (`S1`, 96 B) / `VWT_v1` / `PWT_v1` dictionary lowering (`spec/07` §3.3, §5); zero-`async`-coloring `PersistedCps` state-machine splitting (`crates/gift-effect`) |
| **Trust Zones & Information Flow** | Strict isolation partial order $Z_A <: Z_B <: Z_C$ (`spec/00` §4); `Untrusted<T>` taint doors; `Secret<T>` non-interference & `.expose_scoped` (`spec/02` §5.2) | Constant-time lane routing (`R-01` -> `Direct x86_64-CT` / `AArch64-CT` / `RV64-CT`, `spec/05` §3.1); `SecretArena` `mlock`/`MADV_DONTDUMP`/volatile zeroize; 3-zone ejectable workspace layout (`docs/architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md` §3) |
| **Domain Semantics & Quantities** | Nominal `type` ADTs, `Decimal<S>` fixed-point finance, SI `unit` dimensional algebra (`spec/02` §4.5), semantic quantities (`Money`, `Count`, `Rate`) | Machine integer bit-widths (`I64`, `I32`, `I16`, `I8`, `U64`, `U32`, `U16`, `U8`), sign/zero extension, and proof-erased branchless arithmetic (`crates/gift-verify/src/range_cert.rs`, `crates/gift-ir/src/repr_synth.rs`) |
| **Schema Identity & Evolution** | Domain record/variant fields, semantic renames, intentional deprecations | Wire field tags `#1`/`#2`, `GFCBOR1` CDE canonical ordering (`spec/07` §3.4), `gift.lock` / `GFI2-GUA` tag commitment, automatic tombstones (`crates/gift-ir/src/repr_synth.rs`) |
| **Memory Ownership & Layout** | Value semantics (MVS-2A), logical graph relationships, `never: CowClone` in Zone A | Explicit lifetimes `'a`, two-phase borrow hoisting, disjoint field split-borrowing, `ArenaIdx<T>` / `StaticArena<T, N>` lowering (`LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md` §1), 64 B / 128 B cache-line struct packing (`crates/gift-ir/src/liveness_layout.rs`), zero-padding alignment |
| **Execution & Microarchitecture** | Pure algorithms, bounded `for` loops, deterministic arithmetic | SSA graph-coloring register allocation (`crates/gift-codegen/src/ssa_graph_color.rs`, `regalloc.rs`), polyhedral SIMD auto-vectorization (`crates/gift-ir/src/polyhedral_vec.rs`), Pettis-Hansen basic-block layout (`crates/gift-ir/src/liveness_layout.rs`), E-Graph extraction (`crates/gift-ir/src/egraph.rs`) |

**Architectural Red Line**: Whenever a low-level representation artifact (`'a`, `usize`, mandatory `#1`, manual `I64` widening casts, or manual `#[repr(C)]` padding) is forced into everyday Zone A/B domain code, the compiler has violated Selective Control and shifted mechanical entropy onto humans and verification audits.

---

## 2. Why `#1` Wire Tags Exist and How to Make Them Invisible by Default

### 2.1 The Zero-Downtime Schema Evolution Trade-Off

In distributed systems and durable workflows (`GFCBOR1` wire payloads and `GSP2` persisted continuation snapshots, `spec/07` §3.4–3.6), record fields cannot be keyed by unstable source attributes:

- **Field names as wire keys** inflate payload size, burn CPU on string hashing/comparison, and turn every refactoring rename into a wire-breaking change.
- **Positional field indices** break silently whenever a field is inserted, deleted, or reordered for cache-line packing.

To guarantee zero-downtime rolling upgrades, deterministic canonical encoding (RFC 8949 §4.2.1 CDE), and anti-reuse safety across `EpochLens<V1, V2>` migrations (`spec/07` §4), `spec/01` §2.3 and `spec/07` §3.4 define permanent unsigned integer wire tags (`WireTag ::= '#' IntLit`) and permanent tombstones (`#k: _`).

However, requiring authors to hand-number `#1`, `#2`, `#3` on every record and sum variant leaks serialization plumbing into pure domain modeling—even for transient types or newly authored modules that have never been deployed over the wire.

### 2.2 The Two-Tier Wire-Tag Synthesis Rule (`crates/gift-ir/src/repr_synth.rs`)

Gift v0.2.0 resolves this trade-off through a strict two-tier rule implemented in `crates/gift-ir/src/repr_synth.rs` and anchored to `gift.lock` and `GFI2-GUA` (`spec/07` §3.2):

#### Tier 1: Automatic Deterministic Synthesis (Default — Invisible in `.gift` Source)

1. Authors write clean domain types with **zero `#N` syntax** in `.gift` source (`FieldOrTombstone ::= OuterDoc* (WireTag FieldAfterTag | LowerIdent ':' TypeExpr ('=' Expr)?)`, `spec/01` §2.3).
2. During compilation, `crates/gift-ir/src/repr_synth.rs` deterministically assigns canonical unsigned wire tags (`#1`, `#2`, ...) to every `Codec`/`Persisted` record field and sum variant, persists the mapping into `gift.lock`, and commits it into the `GFI2-GUA` module interface digest (`abi_layout_root_sha256` and `GFI2_slot_entry`, `spec/07` §3.2).
3. **Evolution under Tier 1**:
   - **Adding a field**: `repr_synth` allocates `max_ever_assigned_tag + 1` in `gift.lock` without disturbing existing tags.
   - **Reordering fields in source**: Existing fields retain their locked tag numbers from `gift.lock` / `GFI2-GUA`; source ordering stays decoupled from wire identity and physical cache-line packing.
   - **Removing a field**: `repr_synth` automatically converts the retired tag into a permanent tombstone entry in `gift.lock` / `GFI2-GUA`, blocking future reuse.
4. **Observability Symmetry**: `gift-lsp` projects synthesized `#N` tags as non-intrusive inlay hints on `Codec`/`Persisted` types, and `gift compat-check v1.gfi v2.gfi` (`spec/07` §4) audits every tag transition deterministically.

#### Tier 2: Explicit `#N` Pin and `#k: _` Tombstone (Reserved Strictly for Manual Overrides)

Explicit `#N` syntax in `.gift` source is **NOT** routine boilerplate; it is reserved strictly for three intentional engineering acts:

1. **Breaking Field Rename Pinning**: Renaming a deployed field (e.g., `amount` -> `gross_amount`) while preserving its wire identity `#2` without triggering a breaking schema bump or writing an `EpochLens<V1, V2>`.
2. **External Protocol Conformance**: Pinning exact `GFCBOR1` integer keys mandated by an external wire specification or cross-organization protocol.
3. **Explicit Source-Level Tombstones (`#k: _`)**: Documenting a permanently retired field slot directly in source when the team wants the retirement visible in code review alongside `gift.lock`.

#### Fail-Closed Integrity Invariants

`crates/gift-ir/src/repr_synth.rs` and `gift compat-check` `MUST` reject the build fail-closed if:
- two active fields or variants resolve to the same `#N` tag;
- an explicit `#N` pin collides with a previously tombstoned tag in `gift.lock` or baseline `GFI2-GUA`;
- an explicit `#N` pin contradicts an already-published tag for the same nominal field without an accompanying `EpochLens<V1, V2>` migration.

```gift
// Tier 1 (Default): Pure domain intent — zero wire plumbing in source.
// repr_synth deterministically locks #1=id, #2=subtotal, #3=status in gift.lock & GFI2-GUA.
type Invoice {
  id: InvoiceId
  subtotal: Decimal<2>
  status: InvoiceStatus
} by Eq, Codec

// Tier 2 (Manual Pin): Reserved strictly for a breaking field rename or explicit tombstone.
// `subtotal` was renamed to `gross_total` while pinning wire tag #2; #3 is permanently retired.
type Invoice {
  id: InvoiceId
  #2 gross_total: Decimal<2>
  #3: _
  settlement: SettlementState
} by Eq, Codec
```

---

## 3. Why Machine Types (`I64`) Must Not Contaminate Pure Intent

### 3.1 The Abstraction Leak of Machine Integer Widths

`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` §4.1 already bans platform-dependent `usize`/`isize` in user code (confining `PtrInt` strictly to Zone C with `!Codec`, `!DetHash`, `!Persisted`, `!ZoneA`) to guarantee cross-architecture determinism across `x86_64`, `AArch64`, `RV64`, and `Wasm-Det`.

Even fixed-width machine types (`I64`, `U32`, `U8`), however, remain **machine representation choices**, not domain intent:

- A percentage (`0..=100`), a retry count (`0..=8`), or an RGB channel (`0..=255`) is defined by its **mathematical domain invariant**, not by whether a CPU register is 8 or 64 bits wide.
- Forcing developers to pick `I64` everywhere wastes L1d cache bandwidth and inflates struct sizes; forcing developers to hand-pick `U8`/`U16` everywhere forces manual widening casts on every intermediate expression to avoid premature `ArithFault::Overflow (0x0010)`.

### 3.2 The Three-Stage Intent-to-Machine Lowering Pipeline

Gift v0.2.0 decouples domain semantics from machine bit-width selection through a deterministic, proof-carrying three-stage pipeline:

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

**Proof-Tier Honesty (`spec/00` §6.1)**: This pipeline provides **Level 2 (per-build VC/certificate)** soundness backed by independent re-verification (`verify_range_bundle_soundness`). In accordance with Hard Wall 1 (`spec/00` §9, Rice/Halting/`QF_NIA` undecidability), nonlinear or unguarded arithmetic fails closed to checked arithmetic rather than speculating widths.

### 3.3 The Exact Bidirectional Inference Boundary (`crates/gift-typeck/src/jpi5.rs` & `GFI2-GUA`)

Making machine types invisible inside logic does **not** mean abandoning explicit contracts everywhere. Gift v0.2.0 draws a razor-sharp architectural boundary between **private implementation internals** and **public module/ABI boundaries**:

| Scope | Type & Contract Annotation Rule | Compiler Engine & Algorithmic Reason |
| :--- | :--- | :--- |
| **Function Bodies & Private (`_`-prefixed) Helpers** | **100% inferred** — zero local type, bit-width, effect-row, or lifetime annotations required | `crates/gift-typeck/src/jpi5.rs` (`Jpi5Solver`) runs Rank-1 bidirectional $\mathbf{JPI}_5$ inference $(\tau, q, \varepsilon, \phi, \kappa)$ (`spec/02` §2.1) with occurs check, generalization, 5-axis `CapMask` propagation, and polymorphic recursion guard (`E-TYP-POLY-RECURSION`). Converges to a unique principal type or rejects with `E-TYP-AMBIGUOUS`. |
| **Public Module Signatures (`pkg` / `workspace.gift` / `lib.gift`), `port` Interfaces, & `GFABI1` Seams** | **Explicit domain contracts REQUIRED** (parameter & return domain types, `by Eff` effect rows, `always`/`keep`/`never` contracts) | 1. **$O(1)$ Incremental Compilation (0/1-hop Early Cutoff)**: `G_abi` / `GFI2-GUA` (`spec/02` §3.1, `spec/07` §3.2) computes depth-1 nominal slot hashes (`nominal_slot_root_sha256`, `abi_layout_root_sha256`, `proof_contract_root_sha256`). Editing a function body never alters downstream module fingerprints in `gift-lsp` (Salsa 2022).<br>2. **Stable Cross-Boundary ABI (`GFABI1`)**: Public FFI and `.so`/`.dll` seams (`spec/07` §3.3) forbid implicit layout reordering or niche compression and enforce `ZERO-PAD-INVARIANT` and `VWT_v1`/`PWT_v1` stability.<br>3. **Auditability**: Public signatures serve as human- and verifier-readable security/domain boundaries across $Z_A <: Z_B <: Z_C$. |

---

## 4. Complete Trade-Off Ledger

The following ledger summarizes every core representation and compilation trade-off in Gift v0.2.0 (`Star-11`), pinpointing where human intent ends, where deterministic compiler synthesis takes over, and how Observability Symmetry is enforced.

| Trade-Off Axis | Where Human Intent Ends | Where Compiler Synthesis Takes Over | Star-11 Implementation Anchor | Observability & `--strict` Gate |
| :--- | :--- | :--- | :--- | :--- |
| **1. Explicit vs. Inferred Types** | Explicit domain contracts at public module boundaries (`lib.gift`/`workspace.gift`), `port` signatures, and `GFABI1` seams | 100% Rank-1 bidirectional $\mathbf{JPI}_5$ inference $(\tau, q, \varepsilon, \phi, \kappa)$ inside function bodies and `_`-private helpers; `GFI2-GUA` 0/1-hop Early Cutoff for $O(1)$ incremental rebuilds | `crates/gift-typeck/src/jpi5.rs`, `crates/gift-typeck/src/visibility.rs`, `crates/gift-typeck/src/module_graph.rs` | `gift-lsp` type/effect/capability inlay hints; `E-TYP-AMBIGUOUS`, `E-VIS-LEAK`, `E-TYP-POLY-RECURSION` |
| **2. Explicit `#N` vs. Synthesized Wire Tags** | Domain record/variant fields; explicit `#N` pin **only** for breaking field renames or external wire specs, `#k: _` for explicit tombstones | Deterministic tag allocation in `gift.lock` and `GFI2-GUA`; automatic tombstoning on deletion; RFC 8949 CDE canonical `GFCBOR1` encoding | `crates/gift-ir/src/repr_synth.rs`, `crates/gift-ir/src/wire.rs`, `crates/gift-effect` | `gift-lsp` synthesized `#N` inlay hints; `gift compat-check` (`ABI_COMPATIBLE` / `LENS_REQUIRED` / `BREAKING_REJECTED`) |
| **3. Machine Integer Widths (`I64`) vs. Proven-Interval Narrowing** | Domain types (`Decimal<S>`, SI `unit`, nominal `Int`) and `always`/`keep`/`never` range invariants (zero `usize`/`isize`) | `i128` closed-interval propagation (`VerifiedRange`) -> `synthesize_int_repr` automatic narrowing (`u8`/`i8`/`u16`/`i16`/`u32`/`i32`/`u64`/`i64`) | `crates/gift-verify/src/range_cert.rs`, `crates/gift-ir/src/repr_synth.rs`, `crates/gift-typeck/src/decimal_unit.rs` | `GFTSPAN1`-mapped synthesized width & interval `[lo, hi]` projection; fail-closed widening on unguarded inputs |
| **4. Checked vs. Proof-Erased Arithmetic** | Expressing exact domain arithmetic and `always` guards without manual `wrapping_*` or `unsafe` escapes | Wall 2 `VerifiedRange` (`GFC3-RNG-<32-hex>`) erases provably redundant `ArithFault (0x0010..0x0015)` traps; uncertified nodes remain checked -> `Outcome4::HALT` | `crates/gift-verify/src/range_cert.rs`, `crates/gift-codegen/src/rust0_masterpiece.rs` (`can_erase_overflow`), `crates/gift-tcb-core` | Per-node proof-erasure vs. residual-check projection; `--strict` rejects forged/tampered `cert_hash` via `verify_range_bundle_soundness` |
| **5. Declaration-Order AoS vs. Cache-Line Packed Layout** | Logical field grouping in `.gift` source; explicit `GFABI1` export marker when cross-language C/FFI layout stability is required | Natural-alignment descending zero-padding pack, 64 B L1d hot-affinity grouping, and 128 B false-sharing isolation for `concurrent_write` fields on internal structs; strict non-reordered `ZERO-PAD-INVARIANT` on `GFABI1` | `crates/gift-ir/src/liveness_layout.rs` (`pack_record_layout`), `crates/gift-codegen/src/abi_gfabi1.rs` | Layout offset/padding report (`giftc --emit-repr-plan`); `W-MEM-FALSE-SHARING` diagnostic |
| **6. Explicit `'a` Lifetimes vs. MVS-2A & `ArenaIdx<T>` Synthesis** | Mutable value semantics (MVS-2A), zero `'a` in `.gift`, and `never: CowClone` in Zone A (`within CowClone(0)`) | Sparse backward liveness & last-use `.clone() -> move` downgrade, 3-state Perceus-2 in-place reuse, automatic elimination of the 5 Rust borrow traps, `ArenaIdx<T>` / `StaticArena<T, N>` lowering, `PersistedCps` `'static` frame enforcement | `crates/gift-mem`, `crates/gift-ir/src/liveness_layout.rs` (`compute_liveness_and_last_uses`), `docs/architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md` §1 | Per-expression `ReuseHit` / `CowFallback` projection with byte-copy estimate; `never: CowClone` hard reject in $Z_A$; `E-CAP-NOT-PERSISTED` / `E-LIFE-CPS-NON-STATIC` |
| **7. Manual Register/SIMD Plumbing vs. Automated Backend Scheduling** | Pure loops, bounded slices, and `within` cost budgets | Polyhedral loop/SIMD auto-vectorization, Sea-of-Nodes GCM, SCCP/GVN/LICM, E-Graph cost extraction, Pettis-Hansen hot/cold BB chaining, SSA graph-coloring register allocation | `crates/gift-ir/src/polyhedral_vec.rs`, `crates/gift-ir/src/sea_of_nodes_gcm.rs`, `crates/gift-ir/src/sccp_gvn_licm.rs`, `crates/gift-ir/src/egraph.rs`, `crates/gift-codegen/src/ssa_graph_color.rs`, `crates/gift-codegen/src/regalloc.rs` | Deterministic IR/cost-model dumps; zero-UB `SL-01`..`SL-06` and `R-01`..`R-04` parity across all 6 Direct-IR lanes |
| **8. 0-`rustc` Direct-IR (6 Lanes) vs. Ejectable Rust-0 Workspace** | Selecting build target (Dev/Prod/Tiny/Embedded/CT/FFI) or invoking zero-lock-in ejection (`gift bindgen --rust-ffi` / Rust-0 export) | Primary compilation lowers `GPQ-SSA` directly to 6 `0-rustc` lanes (`GFVM1`, `Cranelift CLIF`, `Direct LLVM IR`, `Direct Wasm-Det`, `Direct RV64IMAC`, `Direct CT`); optional ejectable path emits a 3-zone acyclic Rust 2024 workspace (`core_domain` / `app_workflow` / `host_runtime`) with `#![forbid(unsafe_code)]` and 16-rule (`R01`–`R16`) `10,000 bps` audit | `crates/gift-codegen/src/{x86_64,aarch64,riscv64,wasm_emit,spirv_emit,rust0_masterpiece}.rs`, `spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`, `docs/architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md` §3 | Stripped vs. debug `.text` SHA-256 byte-equality gate; 6-way cross-architecture DDC; 16-rule Clippy Pedantic zero-warning gate on ejected Rust-0 |

---

## 5. Normative Audit Invariants

Every future specification change, compiler pass, or language extension in `Star-11` `MUST` pass four architectural gates derived from this constitution:

1. **Zero Plumbing Leakage Gate**: No PR may introduce mandatory machine-width annotations (`usize`, `isize`, or redundant `I64` casts), mandatory `#N` tags on unpinned domain structs, or surface `'a` lifetime annotations into `.gift` syntax (`spec/01` §1.2–1.3).
2. **Fail-Closed Synthesis Gate**: Any representation narrowing (`repr_synth::synthesize_int_repr`), overflow erasure (`range_cert::derive_verified_ranges` + `verify_range_bundle_soundness`), or wire-tag synthesis (`gift.lock` / `GFI2-GUA`) `MUST` fail closed on missing proofs, loop widening, or schema tag conflicts.
3. **Observability Symmetry Gate**: Every synthesized width, erased check, wire tag, and layout decision `MUST` be projectable back to `GFTSPAN1` source spans in `gift-lsp` and `giftc` diagnostics.
4. **TCB & Star-11 Isolation Gate**: `crates/gift-ir` and `crates/gift-verify` `MUST` maintain zero external dependencies and `#![forbid(unsafe_code)]`; `crates/gift-tcb-core` `MUST` retain out-degree 0 (`spec/09` §2.1) and independently verify exported `GFC3-v1 Raw` / `VerifiedRange` commitments without trusting Wall 1 synthesis.
