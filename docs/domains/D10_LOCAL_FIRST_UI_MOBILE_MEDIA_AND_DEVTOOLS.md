> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md)

# D10: Local-First Collaborative Apps, Reactive UI/WebAssembly, Mobile/Edge, Media Pipelines, and Developer Tooling

| Metadata | Specification Value |
| :--- | :--- |
| **Document ID** | `GIFT-DOMAIN-D10-2026` |
| **Language Alignment** | Gift Core v1.0 (Frozen 21-Keyword LL(1) Surface, `v0.2.0` 27-Crate Workspace) |
| **Status** | Normative Domain Architecture Specification |
| **Surface & TCB Budget** | `+0` Global Keywords · `+0` Wall 2 TCB SLOC (reuses `gift-tcb-core`, `gift-mk-mach-wasm`, `gift-mk-epoch-lens`, `gift-mk-memir`, `gift-mk-src-za`) |
| **Normative Conventions** | `MUST`, `MUST NOT`, `SHALL`, `SHOULD`, `MAY` per RFC 2119 and RFC 8174 |
| **Repository Anchors** | [`llms-spec.txt`](../../llms-spec.txt) · [`ARCHITECTURE.md`](../../ARCHITECTURE.md) · [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../OPEN_GAPS.md) · [`std/dist/ui.gift`](../../std/dist/ui.gift) · [`std/sys/wasm.gift`](../../std/sys/wasm.gift) · [`crates/gift-codegen/src/wasm_emit.rs`](../../crates/gift-codegen/src/wasm_emit.rs) · [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) |
| **Domain & Constitutional Links** | [Domain Atlas (`D01`–`D10`)](README.md) · [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) · [`G29` Ten-Domain Diagram](../diagrams/mmd/G29_world_ten_industry_domains.mmd) |

## 1. Domain Scope and MECE Sub-Domain Taxonomy

Domain D10 governs client-side, edge-resident, interactive, media-intensive, and compiler-tooling software where low latency, intermittent connectivity, strict binary/memory budgets, and multi-platform host boundaries dominate. The domain partitions into five Mutually Exclusive, Collectively Exhaustive (MECE) sub-domains that share a single deterministic core and wire discipline.

### 1.1 D10.1 Local-First and Offline-First Collaborative Software

Local-first software treats the client's local replica as the primary read/write authority and reconciles state asynchronously over unreliable networks.

- **Algebraic CRDT Primitives**:
  - **LWW-Element-Set & LWW-Register**: State-based and delta-state registers and sets ordered by deterministic `(hlc_ts: I64, replica_id: I64)` Hybrid Logical Clock tuples with zero floating-point or randomized hash-map entropy.
  - **RGA / Yjs-Class Rich-Text Sequences**: Causal character/block sequences addressed by globally unique immutable operation IDs `(replica_id, seq_no)` with `origin_left` / `origin_right` causal links, guaranteeing total deterministic ordering of concurrent insertions without a central sequencer.
  - **Merkle-CRDT Anti-Entropy Sync**: Content-addressed causal DAGs hashed under the `CAUSAL-M64\0` BLAKE3 domain (`spec/07` §2) and exchanged as canonical `GFCBOR1` (RFC 8949 CDE) delta frames. Replicas exchange root hashes first and pull only missing causal subgraphs, minimizing bandwidth across flaky mobile and offline links.
- **CALM Convergence Boundary**:
  - **Monotone Zone (Coordination-Free)**: Join-semilattice merges (`join(a, b)`), additive counters, and append-only Merkle-DAG ingestion are logically monotone and execute locally in Zone A with zero network coordination.
  - **Non-Monotone Zone (Explicit Barrier)**: Tombstone garbage collection, access-control revocation, document sealing, and optimistic concurrency rebasing (`StaleSnapshot<E>` / `OccHandle<E>`) are non-monotone and `MUST` cross an explicit epoch barrier (`EpochId` + `fence_token`) in Zone B.

### 1.2 D10.2 Reactive UI and Browser WebAssembly

Interactive user interfaces require predictable frame pacing, minimal download footprints, and strict isolation between application logic and host rendering engines.

- **Signed Causal DAG UI (`std.ui`)**: Built on `std/dist/ui.gift` (`UiNode`, `UiViewport`, `UiPatch`, `UiPort`, `apply_causal_patch`, `clamp_scroll_y`), every UI mutation advances a node's `causal_clock` monotonically (`+1`) with Pass-5 signature verification (`signature_valid == 1`). Incremental view derivations use Z-set causal projections (finite integer weights with zero-weight pruning and incremental distinct/join maintenance) so updates touch only affected keys rather than re-rendering entire trees.
- **`< 16 KiB` Deterministic Wasm Client Budget**: `crates/gift-codegen/src/wasm_emit.rs` enforces `WASM_CLIENT_BUDGET_BYTES = 16_384` for client validation and UI-kernel `.wasm` artifacts emitted via `wasm-encoder` and validated by `wasmparser::validate`. Linear memory is hard-capped at `WASM_DEFAULT_MAX_PAGES = 256` (`16 MiB`), aligned with the Wall 2 `gift-mk-mach-wasm` microkernel and 32-bit `PTR = 4` stack bounds (`MAX_STEP_STACK_BYTES = 16_384`).
- **`O(viewport)` Virtual Lists**: Large collaborative documents, logs, and tables compute visible index slices `[first_idx, last_idx)` purely from `UiViewport` geometry (`scroll_y`, `height_px`, `content_height_px`, `row_height_px`) in Zone A. Per-frame layout and diff work scales with visible rows (`O(viewport)`) rather than total dataset cardinality (`O(N)`).
- **WebAssembly Component Model (WIT) Bindings**: `giftc bindgen --lang wit` projects `GFI2-GUA` module interfaces and `GFABI1` layouts (`ZERO-PAD-INVARIANT`, 24-byte `Outcome4`, Panic Firewall) into canonical WIT interfaces consumed by browser hosts (`jco`), Wasmtime, and edge runtimes.

### 1.3 D10.3 Mobile and Edge Applications

Mobile and edge clients operate under hostile OS lifecycle reclamation, constrained battery/thermal envelopes, and local relational persistence.

- **OS Suspend/Resume via `PersistedCPS`**: Long-lived sync workflows, multi-step onboarding wizards, and background upload coordinators compile to `PersistedCPS` state machines whose live locals across every yield point `MUST` satisfy the `Persisted(T) => Codec(T) && Send(T)` capability lattice rule (`E-CAP-NOT-PERSISTED` fail-closed). Before OS suspension (iOS `BGTaskScheduler` expiration, Android `onStop`/process death), Zone B commits an authenticated `GSP2` snapshot (64-byte LE header + `GFCBOR1` state payload + 32-byte trailing `BLAKE3_keyed` MAC under `"GSP2-MAC\0"`). On resume, constant-time MAC verification precedes any decoding.
- **Battery and Thermal Budgets**: Foreground and background tasks declare explicit `within` resource scopes lowered onto the frozen `S2 BudgetEntryV1` 24-byte seam (`CPU_FUEL`, `HEAP_BYTES`, `IO_OPS`, `IO_BYTES`, `LOGICAL_TIME_NS`, plus custom `0x8000..=0xFFFF` thermal-throttle and battery-draw budgets). Post-call verification enforces `consumed_before <= consumed_after <= limit` monotonically.
- **Embedded SQLite Local-First Storage**: Local persistence delegates to embedded SQLite in WAL mode behind Zone C `std.sql` (parameterized queries with taint defense) and Zone B `std.tx` (linear `Db.Tx` transactional scope). Schema upgrades across app updates execute via pure `EpochLens<V1, V2>` atomic CAS migrations.

### 1.4 D10.4 Media and Document Pipelines

Media transcoding, PDF parsing/rendering, and image codecs represent the highest-risk attack surface on client devices due to untrusted binary containers and decompression bombs.

- **Bounds-Checked Framing and Parsing**: Container header parsing (MP4 boxes, PNG/WebP chunks, PDF cross-reference tables) runs in Zone A over `std.slice` and `std.bounded` views, where `range_cert.rs` (`VerifiedRange`) and `repr_synth.rs` narrow integer bounds and eliminate proven-safe bounds checks while retaining fail-closed `ArithFault::BoundsFault (0x0015)` on unguarded offsets.
- **Streaming Zero-Pin Buffers**: Decoded frames and byte chunks flow through Zone B linear `BufLease<S, N>` completion I/O (`std.async_io`) and wait-free `std.ring` buffers, preventing unbounded buffering and copy-on-write frame duplication (`never: CowClone` in hot decode loops).
- **Sandboxed Codec Isolation**: Third-party native codecs (FFmpeg, PDFium, libwebp, platform hardware decoders) live strictly in Zone C behind `S1 GFPORT1` (96-byte canonical port descriptor) and are optionally wrapped in `std.wasm` (`Wasm-Det`) or RLBox sandboxes with `WasmFuel` instruction metering, `MAX_DEPTH = 64` structural recursion caps, and `MAX_ALLOC_BYTES = 16 MiB` per-frame allocation ceilings.

### 1.5 D10.5 Developer Tooling, Compilers, LSP, and MCP 2.0

Developer tools demand sub-50 ms incremental edit latency, deterministic build reproducibility, and lossless machine-readable diagnostics for both humans and coding agents.

- **Salsa-Style `GFI2-GUA` Early Cutoff**: Every module exports a 256-byte `GFI2-GUA` digest (`nominal_slot_root_sha256`, `abi_layout_root_sha256`, `proof_contract_root_sha256`, `dep_closure_sha256`). Nominal references break cycles at depth 1 and sort slot keys lexicographically, guaranteeing 0/1-hop early cutoff when function bodies change without altering public signatures or contracts.
- **End-to-End `GFTSPAN1` Traceability**: Every token, IR node (`UpqNode`), Perceus reuse/CoW decision, bitwidth narrowing, solver counterexample, and MARCO MUS/MCS core maps back to exact 32-bit byte offsets (`u32::MAX`, 4 GiB cap) and UTF-16 LSP coordinates via `GFTSPAN1` and offline `gift.causal_quadruple.v1` JSONL exports.
- **Unified CLI, LSP 3.17, and MCP 2.0 Surface**: `gift-lsp` serves both IDE editors (LSP 3.17) and AI agents (the 8-tool MCP 2.0 stdio JSON-RPC contract: `gift.check_document`, `gift.gfi2_summary`, `gift.hover_symbol`, `gift.goto_definition`, `gift.solve_decide_hole`, `gift.inlay_hints`, `gift.export_causal_quadruple`, `gift.apply_patch_preview`) from one Single Source of Truth, sharing `--llm-compact` pipe-delimited diagnostics and enforcing `SpecImmutableGuard` so automated repairs never silently weaken `always`/`keep`/`never`/`check` contracts.

## 2. Exact Mapping to Gift Core Primitives

Gift enforces strict three-zone monotonic isolation (`Zone A <: Zone B <: Zone C`). Zone C and Zone B may call Zone A; Zone B may invoke Zone C exclusively through typed `port` boundaries; Zone A `MUST NOT` invoke or capture Zone B/C effects, `PtrInt`, `port Atomic`, or `TestOnly` modules (`E-ZONE-BOUNDARY`, `E-ZONE-CAPTURE-VIOLATION`).

```text
+------------------------------------------------------------------------------+
|  ZONE A: Pure Bounded Core (`core_m0`, `#![no_std]`, `never: CowClone`)      |
|  - CRDT Join-Semilattice Algebra (LWW, RGA ordering, Merkle hash checks)     |
|  - Reactive UI State, `std.ui` Causal Patch Math, `O(viewport)` Windowing    |
|  - Media Header Bounds Validators & `GFI2-GUA` / `GFTSPAN1` Pure Reducers    |
|  Evidence: Proven (Wall 2 `GFC3-v1` + `gift-mk-src-za` + `gift-mk-memir`)    |
+--------------------------------------+---------------------------------------+
                                       | pure value call (MVS-2A, 0 lifetimes)
+--------------------------------------v---------------------------------------+
|  ZONE B: Orchestration, Sync & Lifecycle (`app_workflow`, MVS-2A + CoW)      |
|  - Merkle-CRDT Anti-Entropy Sync, Epoch Compaction & `OccHandle` Rebasing    |
|  - Mobile OS Suspend/Resume (`PersistedCPS` + `GSP2` MAC + `EpochLens`)      |
|  - Streaming `BufLease<S, N>` Media Pipelines & `WasmFuel` Codec Metering    |
|  - Incremental Salsa Query Cache, `decide` Solver & `GFTREC01` Replay        |
|  Evidence: Proven or Gated Dst (`by Sim` / `by Prop`)                        |
+--------------------------------------+---------------------------------------+
                                       | typed `port` over `S1 GFPORT1` / WIT
                                       | + `S2 BudgetEntryV1` + Panic Firewall
+--------------------------------------v---------------------------------------+
|  ZONE C: Capability-Gated Platform Hosts (`host_runtime`, `Untrusted<T>`)    |
|  - Browser: DOM, Canvas/WebGPU, IndexedDB, WebSocket/WebRTC (`jco` + Wasm)   |
|  - Mobile/Desktop: SwiftUI/Metal, Compose/Vulkan, BGTask/WorkManager         |
|  - Local Storage & Media: SQLite WAL (`std.sql`), FFmpeg/PDFium/Wasm-Det     |
|  Evidence: Trust (Fail-Closed `Untrusted<T>` Ingress + `Outcome4.HALT` Trap) |
+------------------------------------------------------------------------------+
```

| Sub-Domain | Zone A Primitives (Pure Bounded Kernels) | Zone B Primitives (Effects, Sync & Lifecycle) | Zone C Primitives (`port` Host Bindings) |
| :--- | :--- | :--- | :--- |
| **D10.1 Local-First CRDTs** | LWW-Element-Set `join`, RGA causal comparator, BLAKE3 Merkle-DAG verification, tombstone threshold predicate (`BoundedVec`, `always`/`keep`) | Anti-entropy Merkle diff loop, epoch compaction barrier (`EpochLens`), `StaleSnapshot<E>` / `OccHandle<E>` rebase, `GFTREC01` sync replay | WebSocket / WebRTC / QUIC transport (`std.net`, `AllowNet`), local op-log persistence (`std.sql` / IndexedDB) |
| **D10.2 Reactive UI & Wasm** | `std.ui` `apply_causal_patch`, `clamp_scroll_y`, `O(viewport)` visible slice math, Z-set delta weights, `< 16 KiB` `wasm_emit` validator | Causal DAG topological scheduler, frame pacing under `within LogicalTimeNs`, optimistic UI draft state machine | Browser DOM patch applier, WebGPU/Canvas2D renderer, WIT/Canonical ABI (`jco`), desktop/mobile native view trees |
| **D10.3 Mobile & Edge** | State-transition guards, battery/thermal policy thresholds, `EpochLens<V1, V2>` pure state transformer | `PersistedCPS` suspend/resume, `GSP2` MAC checkpointing, linear `std.tx` (`Db.Tx`) commit scopes, `S2 BudgetEntryV1` enforcement | iOS `BGTaskScheduler`/Keychain, Android `WorkManager`/Keystore, embedded SQLite WAL (`std.sql`), OS clock (`std.time`, `AllowClock`) |
| **D10.4 Media & Documents** | Container header parsers (MP4/PNG/PDF), `VerifiedRange` bounds/overflow proofs, fixed-capacity `std.ring` frame descriptors | Zero-pin `BufLease<S, N>` streaming (`std.async_io`), `std.wasm` `WasmFuel` codec orchestration, backpressure queues (`std.queue`) | FFmpeg, PDFium, libwebp/zune decoders, VideoToolbox/MediaCodec hardware accelerators behind `S1 GFPORT1` + RLBox/Wasm-Det |
| **D10.5 DevTools, LSP & MCP** | `GFI2-GUA` 256B interface hash reducer, `GFTSPAN1` UTF-16 span mapper, `--llm-compact` canonical diagnostic formatter | Salsa-style memoized query graph, `decide` 4-state solver (`Unique`/`Ambiguous`/`Unsat`/`FuelExhausted`), `SpecImmutableGuard` | Stdio/socket LSP 3.17 & MCP 2.0 transport (`gift-lsp`), filesystem watchers (`std.fs`, `AllowFs`), VS Code extension host |

## 3. Stress-Test and Zero-Keyword Gap Closure

Domain D10 stress-tests Gift's frozen 21-keyword surface and zero-dependency Wall 2 verifier against three historically difficult client/distributed systems problems. Every gap below closes with **zero new global keywords** and **zero Wall 2 TCB expansion**.

### 3.1 Stress-Test 1: Proving CRDT Semilattice Laws Directly as Gift `always`/`keep` Contracts

**Challenge**: State-based CRDT convergence depends on the merge operator `join(a, b)` forming a bounded join-semilattice:

1. **Commutativity**: `join(a, b) == join(b, a)`
2. **Idempotence**: `join(a, a) == a`
3. **Associativity**: `join(a, join(b, c)) == join(join(a, b), c)`

Many languages either require ad-hoc macro/typeclass annotations (`#[crdt]`) or external proof assistants detached from executable code.

**Zero-Keyword Closure**:
- Gift expresses all three semilattice laws directly in Zone A using existing `fn`, `always`, and `keep` keywords over symbolic domain records (for example, `LwwCell` with fixed-width `I64` timestamps, `replica_id`, `tombstone`, and `value`).
- Because `LwwCell` equality and total ordering `(hlc_ts, replica_id)` reduce strictly to linear integer arithmetic (`QF_LIA`), equality with uninterpreted functions (`EUF`), and 2-rule algebraic data types (`ADT_DISJOINT` / `ADT_INJECT`), Wall 1 lowers the three law functions into decidable verification conditions and emits a standard `GFC3-v1` certificate using existing Wall 2 opcodes (`FARKAS_I256`, `EQ_CHAIN`, `ADT_RULE`, `RUP_ADD`, `ANTI_TAUT`).
- **Wall 2 Delta**: `0` new opcodes, `0` new microkernels, `0` SLOC added to `gift-tcb-core`.
- **Unbounded Sequence Discipline**: For arbitrary-length RGA rich-text sequences, pairwise causal-order transitivity, antisymmetry, and deterministic sibling tie-breaking (`(origin_left, causal_id)`) discharge directly as Zone A `always`/`keep` contracts (`Proven` at Level 2). Whole-document multi-replica convergence over arbitrary edit schedules is validated via Zone B `by Sim` / `by Prop` deterministic simulation (`std.test`) with `GFTREC01` shrinking, explicitly tagged with `Dst` evidence (`Proven > Dst > Trust`, zero proof laundering).

### 3.2 Stress-Test 2: Bounding Tombstone Memory Growth in Long-Lived CRDT Documents

**Challenge**: In naive LWW-Element-Set and RGA implementations, deleted elements remain permanently as tombstones to prevent resurrection from delayed network packets. Over months of collaborative editing, tombstone ratios exceed `90%` of document memory, breaching the `16 MiB` Wasm linear-memory cap (`WASM_DEFAULT_MAX_PAGES = 256`) and degrading mobile battery and cold-start times.

**Zero-Keyword Closure (Three-Layer Bounded Compaction)**:
1. **Zone A Deterministic Compaction Predicate**: Every CRDT document chunk tracks `live_count`, `tombstone_count`, and `max_tombstones` as explicit `I64` invariants. Zone A enforces `always valid_counts: live_count >= 0 && tombstone_count >= 0` and evaluates a pure compaction decision (`CompactionDecision.Hold` vs. `CompactionDecision.CompactEpoch`) whenever `tombstone_count > live_count` or `tombstone_count >= max_tombstones`. Memory growth inside any active epoch is strictly bounded by `within HeapBytes(limit)` (`S2 BudgetEntryV1`).
2. **Zone B CALM Epoch Barrier (`EpochLens<V1, V2>`)**: Tombstone purging is non-monotone and therefore forbidden inside coordination-free Zone A merges. When Zone A signals `CompactEpoch`, Zone B computes the causal stability watermark `stable_clock = min(peer_acked_clocks)` across all active replicas in the current `epoch_id`, increments `epoch_id` under an atomic `(epoch_id, fence_token)` CAS, strips tombstones with `hlc_ts <= stable_clock`, and commits a new `GSP2` authenticated base snapshot.
3. **Late-Joiner Snapshot Rebase**: If a device wakes from a multi-week offline period with `local_epoch < remote_epoch`, Zone B detects the epoch gap via `GSP2.epoch_id` before attempting any merge. Instead of replaying stale deletes that could resurrect purged items, Zone B fetches the current compacted `GSP2` snapshot as a `StaleSnapshot<E>` merge base and deterministically replays only the device's unacknowledged local operations on top of the compacted base.

### 3.3 Stress-Test 3: Unifying Browser Wasm-Det, Mobile Native, and Desktop Under One `std.ui` + WIT Contract

**Challenge**: Maintaining parallel TypeScript (web), Swift (iOS), and Kotlin (Android) implementations of collaborative state machines, input validation, and viewport math causes silent behavioral drift, divergent integer-overflow bugs (`Number.MAX_SAFE_INTEGER` vs. 64-bit signed integers), and triple maintenance cost.

**Zero-Keyword Closure (One Core, One WIT/GFABI1 Seam, Three Thin Hosts)**:
- **Shared Zone A/B Core**: All CRDT merges, validation contracts, Z-set projections, `O(viewport)` window calculations, and `std.ui` `UiPatch` generation compile from a single `.gift` codebase.
- **Canonical Wire & ABI Contract**: `giftc bindgen --lang wit` emits one WIT component contract aligned byte-for-byte with `GFABI1` (24-byte `Outcome4`, `ZERO-PAD-INVARIANT`, explicit decimal/string encoding for `I64` values exceeding `2^53 - 1` at JavaScript boundaries, `GFCBOR1` binary deltas, and `Secret<T>` write-only omission from outbound DTOs).
- **Target-Specific Emission Without Semantic Forking**:
  - **Browser**: `giftc build --target wasm` (`crates/gift-codegen/src/wasm_emit.rs`, `< 16 KiB` client kernel, `gift-mk-mach-wasm` verified) transpiled via `jco` into an ES module + `.d.ts` driving a minimal DOM/WebGPU patch applier.
  - **Mobile & Desktop Native**: `giftc build --target aarch64-macho64` / `aarch64-elf64` / `elf64` / `pe64` or `giftc eject` (`#![no_std]` Rust-0 library) paired with `giftc bindgen` native shims driving SwiftUI/Metal (iOS/macOS), Jetpack Compose/Vulkan (Android), or native desktop hosts.
- **Bit-Exact Cross-Platform Parity**: Because Gift bans `usize`/`isize` (`PtrInt` confined to Zone C), enforces IEEE 754-2019 RNE + Canonical qNaN floats, and uses deterministic ordered maps (`std.map`) rather than randomized hash maps, an identical `GFTREC01` user-input and sync trace yields identical `UiPatch` sequences and identical `BLAKE3` Merkle roots across browser Wasm, iOS, Android, and desktop.

## 4. Canonical Idiomatic Gift v1.0 Code Blueprint

The following self-contained Gift Core v1.0 blueprint adheres strictly to the frozen 21-keyword LL(1) grammar (`llms-spec.txt`) and demonstrates: (1) a Zone A LWW-Element-Set cell with compile-time semilattice law contracts, (2) a bounded tombstone compaction guard and `O(viewport)` virtual-list window kernel, and (3) a Zone B local-first sync, `std.ui` causal patch, and mobile `PersistedCPS` checkpoint coordinator.

```gift
//! D10 Canonical Blueprint: Local-First CRDT, O(viewport) UI, and Mobile Sync.
//! Conforms strictly to Gift Core v1.0 (21-word LL(1) surface, 0 legacy tokens).

bind std.outcome4.{Outcome4}
bind std.ui.{UiNode, UiViewport, UiPatch, UiPort, apply_causal_patch, clamp_scroll_y}

/// Zone A LWW-Element-Set cell with deterministic (hlc_ts, replica_id) ordering.
type LwwCell {
  #1 key_id: I64
  #2 value: I64
  #3 hlc_ts: I64
  #4 replica_id: I64
  #5 tombstone: I64
} by Eq, Codec

/// Zone A tombstone budget state for bounded long-lived CRDT documents.
type CompactionState {
  #1 epoch_id: I64
  #2 live_count: I64
  #3 tombstone_count: I64
  #4 max_tombstones: I64
} by Eq, Codec

/// Zone A compaction decision emitted without non-monotone side effects.
type CompactionAction = {
  | #1 Hold
  | #2 CompactEpoch(I64)
} by Eq, Codec

/// Zone A O(viewport) virtual list slice descriptor [first_idx, last_idx).
type VirtualWindow {
  #1 first_idx: I64
  #2 last_idx: I64
  #3 clamped_scroll_y: I64
} by Eq, Codec

/// Zone C local embedded SQLite WAL persistence port (capability-gated).
port LocalSqlitePort {
  fn load_cell(key_id: I64) -> LwwCell
  fn commit_cell(epoch_id: I64, cell: LwwCell) -> Outcome4
  fn commit_gsp2_checkpoint(epoch_id: I64, fence_token: I64, root_hash: I64) -> Outcome4
}

/// Zone C network anti-entropy Merkle-CRDT sync port (capability-gated).
port MerkleSyncPort {
  fn fetch_remote_cell(key_id: I64) -> LwwCell
  fn publish_epoch_root(epoch_id: I64, root_hash: I64) -> Outcome4
}

/// Returns true iff `a` strictly dominates `b` under total order (hlc_ts, replica_id, tombstone, value).
fn lww_dominates(a: LwwCell, b: LwwCell) -> Bool {
  when a.hlc_ts != b.hlc_ts {
    a.hlc_ts > b.hlc_ts
  } else when a.replica_id != b.replica_id {
    a.replica_id > b.replica_id
  } else when a.tombstone != b.tombstone {
    // Delete-wins tie-break when identical (hlc_ts, replica_id) collides.
    a.tombstone > b.tombstone
  } else {
    a.value >= b.value
  }
}

/// Zone A join-semilattice merge for LWW-Element-Set cells (coordination-free CALM).
fn lww_join(a: LwwCell, b: LwwCell) -> LwwCell {
  always same_key: a.key_id == b.key_id
  always valid_flags_a: a.tombstone == 0 || a.tombstone == 1
  always valid_flags_b: b.tombstone == 0 || b.tombstone == 1
  bind merged = when lww_dominates(a, b) {
    a
  } else {
    b
  }
  keep preserves_key: merged.key_id == a.key_id
  keep monotonic_hlc: merged.hlc_ts >= a.hlc_ts && merged.hlc_ts >= b.hlc_ts
  merged
}

/// Compile-time Wall 2 contract proof of LWW commutativity: join(a, b) == join(b, a).
fn prove_lww_commutativity(a: LwwCell, b: LwwCell) -> Bool {
  always same_key: a.key_id == b.key_id
  always valid_a: a.tombstone == 0 || a.tombstone == 1
  always valid_b: b.tombstone == 0 || b.tombstone == 1
  bind ab = lww_join(a, b)
  bind ba = lww_join(b, a)
  keep comm_eq: ab == ba
  ab == ba
}

/// Compile-time Wall 2 contract proof of LWW idempotence: join(a, a) == a.
fn prove_lww_idempotence(a: LwwCell) -> Bool {
  always valid_a: a.tombstone == 0 || a.tombstone == 1
  bind aa = lww_join(a, a)
  keep idem_eq: aa == a
  aa == a
}

/// Compile-time Wall 2 contract proof of LWW associativity: join(a, join(b, c)) == join(join(a, b), c).
fn prove_lww_associativity(a: LwwCell, b: LwwCell, c: LwwCell) -> Bool {
  always same_ab: a.key_id == b.key_id
  always same_bc: b.key_id == c.key_id
  always valid_a: a.tombstone == 0 || a.tombstone == 1
  always valid_b: b.tombstone == 0 || b.tombstone == 1
  always valid_c: c.tombstone == 0 || c.tombstone == 1
  bind lhs = lww_join(a, lww_join(b, c))
  bind rhs = lww_join(lww_join(a, b), c)
  keep assoc_eq: lhs == rhs
  lhs == rhs
}

/// Zone A bounded tombstone compaction guard preventing unbounded CRDT memory growth.
fn evaluate_compaction(st: CompactionState) -> CompactionAction {
  always valid_epoch: st.epoch_id >= 0
  always non_neg_live: st.live_count >= 0
  always non_neg_tomb: st.tombstone_count >= 0
  always pos_cap: st.max_tombstones > 0
  when st.tombstone_count >= st.max_tombstones || st.tombstone_count > st.live_count {
    CompactionAction.CompactEpoch(st.epoch_id + 1)
  } else {
    CompactionAction.Hold
  }
}

/// Zone A O(viewport) virtual list window calculation with proven index bounds.
fn compute_virtual_window(vp: UiViewport, desired_y: I64, row_height_px: I64, total_rows: I64) -> VirtualWindow {
  always pos_vp_h: vp.height_px > 0
  always non_neg_content: vp.content_height_px >= 0
  always pos_row_h: row_height_px > 0
  always non_neg_rows: total_rows >= 0
  bind clamped_y = clamp_scroll_y(vp, desired_y)
  bind raw_first = clamped_y / row_height_px
  bind visible_rows = (vp.height_px / row_height_px) + 2
  bind first_idx = when raw_first > total_rows {
    total_rows
  } else {
    raw_first
  }
  bind raw_last = first_idx + visible_rows
  bind last_idx = when raw_last > total_rows {
    total_rows
  } else {
    raw_last
  }
  keep ordered_window: first_idx >= 0 && first_idx <= last_idx
  keep bounded_window: last_idx <= total_rows
  VirtualWindow {
    first_idx: first_idx,
    last_idx: last_idx,
    clamped_scroll_y: clamped_y
  }
}

/// Zone B local-first sync, std.ui causal patch projection, and mobile GSP2 suspend checkpoint.
fn sync_and_checkpoint_frame(
  node: UiNode,
  st: CompactionState,
  fence_token: I64,
  key_id: I64,
  db: LocalSqlitePort,
  sync: MerkleSyncPort,
  ui: UiPort
) -> Outcome4 by LocalSqlitePort, MerkleSyncPort, UiPort {
  always verified_ui: node.signature_valid == 1
  always non_neg_clock: node.causal_clock >= 0
  always pos_fence: fence_token > 0
  within CpuFuel(50000) {
    bind local_cell = db.load_cell(key_id)
    bind remote_cell = sync.fetch_remote_cell(key_id)
    bind merged = lww_join(local_cell, remote_cell)
    bind next_epoch = match evaluate_compaction(st) {
      CompactionAction.Hold -> st.epoch_id
      CompactionAction.CompactEpoch(e) -> e
    }
    bind db_res = db.commit_cell(next_epoch, merged)
    match db_res {
      Outcome4.OK -> {
        bind patch = UiPatch {
          target_node_id: node.node_id,
          expected_clock: node.causal_clock,
          next_clock: node.causal_clock + 1,
          op_code: 1
        }
        bind next_node = apply_causal_patch(node, patch)
        bind _ = ui.apply_patch(patch)
        // Commit authenticated GSP2 checkpoint safe for mobile OS suspend/resume.
        db.commit_gsp2_checkpoint(next_epoch, fence_token, next_node.causal_clock)
      }
      _ -> db_res
    }
  }
}
```

## 5. Client-Budget and Convergence Matrix

All budgets below align with existing compiler constants (`crates/gift-codegen/src/wasm_emit.rs`, `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`, `TRUST_BOUNDARY.md`, and `OPEN_GAPS.md`).

| Sub-Domain & Workload | Primary Target Lane | Hard Client / Resource Budget | Convergence / Invalidation Model | Default Evidence & Gate |
| :--- | :--- | :--- | :--- | :--- |
| **D10.1 LWW / Merkle-CRDT Sync** | `wasm` (`wasm32`) · `aarch64-macho64` · `aarch64-elf64` · `rust0` | `GFCBOR1` `MAX_DEPTH = 64`, `MAX_ALLOC_BYTES = 16 MiB`; `tombstone_count <= max_tombstones` per epoch | CALM coordination-free Strong Eventual Consistency (SEC) for joins; atomic `(epoch_id, fence_token)` CP barrier for tombstone compaction | `Proven` (Wall 2 `GFC3-v1` for LWW/order laws) + `Dst` (`by Sim` for multi-replica RGA schedules) |
| **D10.2 Reactive UI & Browser Wasm** | `wasm` (`wasm_emit.rs` + WIT / `jco`) | `< 16 KiB` (`16,384 B`) client validator/kernel `.wasm`; `<= 256` pages (`16 MiB`) linear memory; `<= 16 KiB` step stack; `O(viewport)` work within `16.6 ms` (60 Hz) / `8.3 ms` (120 Hz) | Pass-5 monotonic `causal_clock (+1)` DAG patches (`std.ui`); incremental Z-set delta projection | `Proven` (`gift-mk-mach-wasm` + `gift-mk-memir` + `gift-tcb-core`); host DOM applier `Trust` |
| **D10.3 Mobile & Edge Apps** | `aarch64-macho64` · `aarch64-elf64` · `wasm32-wasip2` · `rust0` | `GSP2` 64B header + 32B `BLAKE3_keyed` MAC overhead; `S2 BudgetEntryV1` monotonic `CPU_FUEL`, `HEAP_BYTES`, and custom thermal/battery limits | `PersistedCPS` committed-prefix recovery across OS suspend/resume; `EpochLens<V1, V2>` atomic CAS schema upgrade | `Proven` (`gift-mk-epoch-lens` + `gift-mk-src-za`); OS lifecycle & SQLite WAL host `Trust` |
| **D10.4 Media & Document Pipelines** | Native (`elf64`/`macho64`/`pe64`) + `std.wasm` (`Wasm-Det`) / RLBox | Zero-copy `BufLease<S, N>` streaming (`never: CowClone` in Zone A); `WasmFuel` instruction cap; `MAX_ALLOC_BYTES = 16 MiB` per decode frame | Bounded pull/push streaming with deterministic `Outcome4.HALT` on malformed containers or fuel exhaustion | `Proven` (`VerifiedRange` bounds checks in Zone A); native/Wasm codec bodies `Trust` |
| **D10.5 DevTools, LSP & MCP 2.0** | Native host (`giftc`, `gift-lsp`) | `< 50 ms` warm incremental check target on 100K-LOC corpus; `70%–85%` token reduction via `--llm-compact`; 4 GiB `GFTSPAN1` file ceiling | `GFI2-GUA` 256B depth-1 nominal hash 0/1-hop early cutoff; `SpecImmutableGuard` on agent repairs | Level 2 deterministic `GFI2` / `GFTSPAN1` projections; `gift-verifier` fail-closed on unresolved `decide` |

## 6. Honest Residual Risk Boundary

In strict compliance with Gift's proof-tier honesty policy (`TRUST_BOUNDARY.md` and `OPEN_GAPS.md`), Domain D10 separates currently verified mechanisms, active engineering gaps, and irreducible mathematical or physical limits.

### 6.1 Active Engineering Boundaries (`v0.2.0` to `v1.0`)

- **Full Contract VC Lowering and Level 3 Extraction (`GAP-V3-01`)**: Wall 2 (`gift-tcb-core`, 12 `tcb/gift-mk-*` microkernels, `gift-verdict-mux`) and `gift-verifier` are operational with zero external dependencies and automated T0 wire-constant parity against Lean 4, but lowering arbitrary `.gift` `always`/`keep`/`never` CRDT and viewport contracts into full Gate 2–4 machine-checked certificates—and mechanical Level 3 Rust-to-Lean extraction—remains in progress.
- **Native Mobile, Desktop, and Live Browser Execution (`GAP-V3-03`, `GAP-V1-01`)**: `wasm_emit.rs`, `aarch64-macho64`, `aarch64-elf64`, and `pe64` codegen lanes are structurally verified on Linux x86-64 hosts, whereas continuous native execution on macOS ARM64, Windows x86-64, iOS/Android hardware, and live browser engines (real DOM/WIT round-trip acceptance) remains open prior to `v1.0`.
- **Editor DAP Subcommand**: `editors/vscode-gift/` delivers full LSP 3.17 integration (`giftc lsp --stdio`), while `giftc debug --dap` is not yet wired in `bin/giftc/src/main.rs`.

### 6.2 Irreducible Mathematical and Physical Limits

1. **Syntactic Convergence vs. Human Semantic Intent (Spec-to-Intent Gap)**: Proving `join(a, b) == join(b, a)`, `join(a, a) == a`, and associativity guarantees that all replicas converge to the *exact same bit-level state*, not that concurrent human edits to the same sentence or financial field are *semantically sensible*. Resolving semantic intent conflicts still requires application-level UX (conflict markers, `StaleSnapshot<E>` diff review, or explicit operational rules).
2. **Memory Bounds vs. Infinite Offline Survival (Physical Space-Time Trade-Off)**: Bounding tombstone memory via epoch compaction is mathematically incompatible with merging arbitrary incremental deltas from a replica that remained offline across compacted epochs without a full state transfer. Replicas exceeding the epoch retention window `MUST` accept a full `GSP2` snapshot rebase and local-delta replay.
3. **Host Browser, OS, GPU, SQLite, and Codec TCB**: Gift's Wall 2 TCB does not verify Chromium/V8, WebKit, iOS/Android kernels, Metal/Vulkan/WebGPU drivers, SQLite C internals, or FFmpeg assembly. Gift mitigates this boundary via `Untrusted<T>` ingress wrapping, `Wasm-Det` / RLBox fuel-metered sandboxing, `S2 BudgetEntryV1` ceilings, and `GFABI1` Panic Firewalls (`Outcome4.HALT`), but a compromised host kernel, browser JIT, or silicon microarchitecture remains outside software proof scope.
4. **Decidability Ceiling for Complex Data-Structure Invariants (Rice / Halting / `QF_NIA`)**: While LWW registers, bounded counters, viewport arithmetic, and pairwise RGA comparators fall inside decidable `QF_LIA`/EUF/2-rule ADT fragments, global invariants over unbounded dynamic pointer/tree graphs or nonlinear media transforms can exceed solver `rlimit` budgets and return `Unknown` (fail-closed). Such properties require algebraic decomposition into bounded Zone A lemmas or explicit `Dst` (`by Sim` / `by Prop`) verification rather than proof laundering.
