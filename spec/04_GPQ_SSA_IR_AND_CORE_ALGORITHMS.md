> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md)

# 04 · GPQ-SSA 16-Byte Kernel IR & Three Fusion Engine Algorithms Specification

| Metadata | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-CLEAN-SPEC-04` |
| **Specification Version** | `Gift Core v1.0` (Clean Spec v1.0 SSOT) |
| **Status** | `Normative` |
| **Normative Language** | The key words `MUST`, `MUST NOT`, `REQUIRED`, `SHOULD`, and `MAY` in this document are to be interpreted as described in [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |

## 1. Scope and Four Architectural Invariants

This specification defines the single core intermediate representation of Gift Core v1.0, **`GPQ-SSA`**, including its 16-byte `UpqNode` physical contract, orthogonal 101-slot opcode semantic partition, hot/cold separated 9-side-table SoA matrix, three irreducible fusion engines (`WeightedEGraph`, Single-Spine `GPQ-SSA`, and `CausalFrame-M64`), three-phase deterministic optimization pipeline order, 34-algorithm parameterized completeness ledger, and end-to-end deterministic `Op-Count`/`rlimit` budgets and monomorphization explosion-prevention contract.

1. **Single-Spine Zero-Copy**: Optimization, dominance analysis, borrow checking, Perceus reuse, and register coloring `MUST` co-evolve in place over the same 16B `UpqNode` array spine.
2. **Hot/Cold Physical Isolation**: The hot working set of a typical 350-node function `MUST` remain strictly below the 48 KiB L1d cache capacity (measured `< 16 KiB` including `ext_operands`).
3. **Cross-Machine Bit-Exact Determinism**: Identical inputs and `opt_profile` `MUST` produce bit-for-bit identical IR and target code across any host machine and concurrent schedule.
4. **Observability Symmetry**: Every automatic reuse hit, `CowFallback`, monomorphization shape-sharing decision, and `rlimit` truncation `MUST` be deterministically projected via `GFTSPAN1`.

## 2. `GPQ-SSA` 16-Byte `UpqNode` 128-Bit Bit-Exact Frozen Physical Contract

### 2.1 Struct Definition and Alignment Constraints

```rust
#[repr(transparent)]
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct NodeId(pub u32);
// NodeId::NONE = NodeId(u32::MAX)

#[repr(C, align(16))]
#[derive(Copy, Clone, Eq, PartialEq)]
pub struct UpqNode {
    pub op: u8,     // Byte 0 (bits 0..=7): 101/256 used, remaining 155 slots reserved
    pub meta: u8,   // Byte 1 (bits 8..=15): 4 x 2-bit fields
    pub flags: u16, // Bytes 2..=3 (bits 16..=31): 15 single-bit hot flags + 1 reserved zero bit
    pub a: u32,     // Bytes 4..=7 (bits 32..=63)
    pub b: u32,     // Bytes 8..=11 (bits 64..=95)
    pub c: u32,     // Bytes 12..=15 (bits 96..=127)
}
```

### 2.2 128-Bit Field Layout and `meta` Cross-Field Legality Contract

| Byte Range | Bit Range | Field Name | Width | Frozen Semantics and Validation Constraints |
| :--- | :--- | :--- | :---: | :--- |
| Byte 0 | `0..=7` | `op` | 8 | `0x00..=0x64` (101 frozen slots); `0x65..=0xFF` (155 reserved slots; decoders `MUST` fail-closed reject) |
| Byte 1 | `8..=9` | `meta.ZoneTag` | 2 | `00=ZoneA`, `01=ZoneB`, `10=ZoneC`, `11=PolyZone` (`MUST NOT` remain after monomorphization) |
| Byte 1 | `10..=11` | `meta.UnwindTier` | 2 | `00=NoUnwind`, `01=TypedErr`, `10=BoundedAbort`, `11=HostPanic` (legal only in `ZoneC`) |
| Byte 1 | `12..=13` | `meta.MultGrade` | 2 | `00=Zero(0)`, `01=Linear(1)`, `10=Affine(0..1)`, `11=Unrestricted(ω)` |
| Byte 1 | `14..=15` | `meta.OperandEnc` | 2 | `00=Inline3`, `01=Imm64`, `10=ExtSlice`, `11=VecDesc` |
| Bytes 2..3 | `16..=30` | `flags[0..14]` | 15 | 15 mutually disjoint single-bit hot flags (see §2.4) |
| Byte 3 | `31` | `flags[15]` | 1 | `RESERVED_ZERO`: `MUST` always be `0`; any non-zero value `MUST` fail-closed reject |
| Bytes 4..15 | `32..=127` | `(a, b, c)` | 96 | 3×u32 payload interpreted according to `OperandEnc` (see §2.5) |

**`meta` Cross-Field Legal State Space (Fail-Closed Gate)**: Verifiers and decoders `MUST` reject all of the following illegal combinations:
1. `(ZoneTag::ZoneA | ZoneTag::ZoneB, UnwindTier::HostPanic)`: `HostPanic` (`0b11`) is legal only in `ZoneC`.
2. Any node retaining `ZoneTag::PolyZone` (`0b11`) after monomorphization completes.
3. `(flags & HAS_UNWIND_EDGE) != 0` while `meta.UnwindTier == UnwindTier::NoUnwind` (`0b00`).
4. A `ZoneTag::ZoneA` pure-total node carrying `UnwindTier::BoundedAbort` (`0b10`) without `HAS_UNWIND_EDGE` set.
5. `meta.OperandEnc == OperandEnc::VecDesc` appearing on any opcode outside `0x5F..=0x64`, or with out-of-range reserved `VecDesc` bitfields.

### 2.3 `op: u8` Opcode Space and Six Mutually Exclusive Semantic Partitions (101 Frozen + 155 Reserved = 256)

All 256 `u8` opcode slots are mapped by family in `spec/machine/upq_spine_v1.json` and semantically partitioned into **6 mutually exclusive and collectively exhaustive (MECE) opcode semantic classes** (101 slots total) plus **155 fail-closed reserved slots**:

| Semantic Class | Slots | Complete Opcode Roster (`0x00..=0x64`) | Scheduling, Folding, and Speculative Hoisting Constraints |
| :--- | :---: | :--- | :--- |
| **1. Pure Total (`PureTotal`)** | **41** | `Nop`(0x00), `ConstInt..=FloatToInt`(0x0C..=0x17, 12), `FAdd..=FRem`(0x20..=0x25, 6), `BitAnd..=BitNot`(0x26..=0x29, 4), `ICmp/FCmp/Select`(0x2D..=0x2F, 3), `FieldAddr/IndexAddr`(0x33..=0x34, 2), `TupleNew..=SliceLen`(0x40..=0x49, 10), `ClosureEnv`(0x54), `VecSplat`(0x5F), `VecShuffle`(0x64) | Strictly total, zero traps, zero state reads; when `IS_CT_SECRET` is clear, freely eligible for constant folding, GVN deduplication, and speculative hoisting across guards (`FloatToInt` locks saturating conversion `.to_i64_sat()`, and `FAdd..=FRem` lock IEEE 754-2019 RNE + Canonical qNaN) |
| **2. Pure May-Trap (`PureMayTrap`)** | **13** | `IAdd/ISub/IMul/IDivS/IDivU/IRemS/IRemU/INeg`(0x18..=0x1F, 8), `Shl/ShrU/ShrS`(0x2A..=0x2C, 3), `VecBinOp/VecReduce`(0x62..=0x63, 2) | Deterministic value computation that under default `ArithMode::TrapOverflow` / `VecDesc.mode=TrapOverflow` may trigger `ArithFault (0x0010..0x0015)`; foldable on constant inputs when trap-free, **`MUST NOT` be speculatively hoisted across control-flow guards**; eligible for `PureTotal` hoisting only when `IAdd..=INeg`/`Shl..=ShrS` explicitly carry `Wrap`/`Saturating`/`CheckedNoOverflowProven` (or non-trapping vector mode) with zero divide-by-zero risk |
| **3. Block-Pinned Read (`Pinned`)** | **5** | `Param`(0x01), `Phi`(0x02), `EvidenceGet`(0x50), `ProofWitness`(0x58), `GhostEval`(0x59) | Bound to its owning basic block or dynamic evidence/proof context; `MUST` set `IS_CFG_PINNED` and is forbidden from free cross-block reordering or speculative motion |
| **4. Constant-Time Sensitive (`CtSensitive`)** | **2** | `CtDeclassify`(0x5C), `CtSelect`(0x5D) | Secret information-flow boundary primitives; forcibly routed to the Direct CT lane, forbidding branchifying rewrites and cross-boundary speculation. Any `PureTotal`/`PureMayTrap` node with `IS_CT_SECRET` set dynamically inherits identical anti-speculation and anti-rewrite constraints |
| **5. Side-Effecting & Barriers (`Effectful`)** | **32** | `Call`(0x07), `CallIndirect`(0x09), `StackSlot/Load/Store`(0x30..=0x32, 3), `BorrowShared..=Fence`(0x35..=0x3F, 11), `SliceGet/SliceSet`(0x4A..=0x4B, 2), `EffPerform/EffHandle/EffResume`(0x4C..=0x4E, 3), `EvidencePush/EvidencePop/ClosureNew`(0x51..=0x53, 3), `EpochBarrier`(0x55), `Assert/Assume`(0x56..=0x57, 2), `CostTick/PotentialShift`(0x5A..=0x5B, 2), `ZoneBridge`(0x5E), `VecLoad/VecStore`(0x60..=0x61, 2) | Reads/writes memory, borrow/Perceus reference counts, Algebraic Effects, cost/proof state, or executes memory/zone barriers; executes in program order and cannot be silently eliminated as dead code |
| **6. Terminators (`Terminator`)** | **8** | `Jump`(0x03), `Branch`(0x04), `Switch`(0x05), `Return`(0x06), `TailCall`(0x08), `Trap`(0x0A), `Unreachable`(0x0B), `EffAbort`(0x4F) | Unique final instruction of a basic block; `MUST` set `IS_TERMINATOR` and `MUST NOT` set `IS_PURE`. CFG edge builders `MUST` completely cover `Jump`, `Branch`, and `Switch` (extracting paired targets via `ExtSlice`) |
| **Reserved Unallocated Slots** | **155** | `0x65..=0xFF` | Decoders, verifiers, and all backends `MUST` fail-closed reject upon encounter |

#### 2.3.1 Frozen `UpqNode::c` Sub-Mode Encodings (`ArithMode`, `FloatCmpPred`, `FenceMode`)

Without increasing the total opcode count (strictly locked at 101 slots), the `c: u32` sub-mode encodings for the following three opcode groups are frozen as follows; all unallocated discriminant values `MUST` fail-closed reject:

| Sub-Mode Type | Applicable Opcodes | Legal Value Range and Frozen Semantics | Reserved Values (Fail-Closed) |
| :--- | :--- | :--- | :--- |
| **`ArithMode`** | `0x18..=0x1F`, `0x2A..=0x2C` | `0=TrapOverflow` (default; overflow/div-by-zero/OOB shift triggers `ArithFault`); `1=Wrap` (modular arithmetic; `Shl`/`Shr*` mask by `& (W - 1)`); `2=Saturating` (clamped to `[MIN, MAX]`); `3=CheckedNoOverflowProven` (range-certified overflow-free, eligible for branchless lowering) | `4..=u32::MAX` |
| **`FloatCmpPred`** | `0x2E` (`FCmp`) | `0..=6` ordered comparisons (`OEq, ONe, OLt, OLe, OGt, OGe, Ord`; returns `false` if either operand is `NaN`); `7..=13` unordered comparisons (`UEq, UNe, ULt, ULe, UGt, UGe, Uno`; returns `true` if either operand is `NaN`) | `14..=u32::MAX` |
| **`FenceMode`** | `0x3F` (`Fence`) | `0=Acquire`; `1=Release`; `2=AcqRel`; `3=SeqCst`; `4=OpaqueMemoryBarrier` (`a=NodeId::NONE`, blocks cross-point memory optimization); `5=OpaqueValueBarrier` (`a=val_node_id`, opaque value pass-through, sets `IS_CFG_PINNED`, blocks SCCP/GVN/E-Graph/GCM/DCE folding) | `6..=u32::MAX` |

### 2.4 `flags: u16` 15+1 Single-Bit Hot Flags and Mutual-Exclusion / Bijection Invariants

| Bit | Mask | Symbol Name | Frozen Semantics and Validation Invariants |
| :---: | :---: | :--- | :--- |
| 0 | `0x0001` | `IS_PURE` | Node has no observable side effects; strictly mutually exclusive with `IS_TERMINATOR`; forbidden on `Effectful`/`Terminator` |
| 1 | `0x0002` | `IS_COMMUTATIVE` | Binary operation is commutative (`op(a, b) == op(b, a)`) |
| 2 | `0x0004` | `IS_ASSOCIATIVE` | Binary operation is associative (`MUST NOT` be set on floating-point ops) |
| 3 | `0x0008` | `IS_TERMINATOR` | Basic-block terminator; strictly mutually exclusive with `IS_PURE`; allowed only on class 6 `Terminator` |
| 4 | `0x0010` | `IS_CFG_PINNED` | Pinned to its owning basic block; GCM `MUST NOT` hoist or sink |
| 5 | `0x0020` | `IS_CT_SECRET` | Secret taint marker; E-Graph, SCCP, GCM, and backends `MUST` disable non-constant-time rewrites and speculation |
| 6 | `0x0040` | `IS_REUSE_CANDIDATE` | Perceus-2 in-place reuse candidate marker |
| 7 | `0x0080` | `IS_ZERO_ALLOC` | Statically verified zero-heap-allocation node |
| 8 | `0x0100` | `IS_LOOP_INVARIANT` | Set only when loop invariance is proven and legitimately hoisted/annotated; GCM `MUST NOT` mislabel skipped or unhoisted nodes |
| 9 | `0x0200` | `IS_DEAD_OR_ERASED` | Erased/dead node marker; when set, `MUST NOT` retain any sparse side-table flags (Bits `10..=14` all `0`) |
| 10 | `0x0400` | `HAS_PROOF_OBL` | Set iff cold table `proof_obls` contains a unique bound row for this `NodeId` |
| 11 | `0x0800` | `HAS_QUANT_WEIGHT` | Set iff warm table `quant_weights` contains a unique bound row for this `NodeId` |
| 12 | `0x1000` | `HAS_RES_CONS` | Set iff warm table `res_cons` contains a unique bound row for this `NodeId` |
| 13 | `0x2000` | `HAS_UNWIND_EDGE` | Set iff cold table `unwind_edges` contains a unique bound row for this `NodeId` (and `UnwindTier != NoUnwind`) |
| 14 | `0x4000` | `HAS_COV_HOOK` | Set iff cold table `cov_hooks` contains a unique bound row for this `NodeId` |
| 15 | `0x8000` | `RESERVED_ZERO` | **Always `0`**; any construction, union, or decode path encountering a non-zero bit `MUST` fail-closed reject and `MUST NOT` silently mask it off |

**Sparse Side-Table Bijection Invariant**: For all 5 sparse side tables $X \in \{\text{ProofObl}, \text{QuantWeight}, \text{ResCons}, \text{UnwindEdge}, \text{CovHook}\}$, the verifier `MUST` enforce the bijection `(flags & HAS_X != 0) <=> (table X contains exactly one record belonging to this NodeId)`. Whenever DCE or an optimization pass erases a node to `Nop` (and sets `IS_DEAD_OR_ERASED`), it `MUST` synchronously detach all of its sparse side-table bound rows.

### 2.5 `(a, b, c): 3×u32` Four `OperandEnc` Payloads and Complete `VecDesc` Bit Layout

| `meta[15:14]` | Encoding Mode | Frozen `(a, b, c)` Bit Semantics | Legal Opcode Set and Extraction Rules |
| :---: | :--- | :--- | :--- |
| `0b00` | **`Inline3`** | Up to 3 inline `NodeId`s or sub-mode modifiers (unused slots filled with `NodeId::NONE`) | All non-`Imm64` / non-`VecDesc` opcodes with $\le 3$ operands |
| `0b01` | **`Imm64`** | 64-bit little-endian immediate `imm64 = (a as u64) \| ((b as u64) << 32)`; `c` is `DefId`/sub-tag (`0` if unused). **Zero `NodeId` operands** | Restricted to `ConstInt`, `ConstFloat`, `ConstBool`, `ConstSym`, `StackSlot`, `CostTick`, `PotentialShift`; the unified operand extractor `MUST` immediately return an empty operand set upon seeing `Imm64` |
| `0b10` | **`ExtSlice`** | Mutually exclusively partitioned by `ExtSliceLayout` into two sub-modes:<br>• **Sub-mode A (`OffsetAB`)**: `a = ext_offset`, `b = len`, `c = tag/DefId`.<br>• **Sub-mode B (`OffsetBC`)**: `a = callee_or_eff_id`, `b = ext_offset`, `c = len`. | • **`OffsetAB`**: `Phi` (paired `[pred_blk, val_node]`), `Switch` (paired `[case_val, target_blk]`), `TupleNew`, `StructNew`, `ArrayNew`, `ClosureNew`, `EnumNew`.<br>• **`OffsetBC`**: `Call`, `TailCall`, `CallIndirect` (`a` is function-pointer `NodeId`), `EffPerform`, `EffHandle`. |
| `0b11` | **`VecDesc`** | `a` = left/source vector `NodeId`; `b` = right/auxiliary `NodeId` (`NodeId::NONE` for unary); `c` = 32-bit packed `VecDesc` word | Restricted to `0x5F..=0x64` (`VecSplat`, `VecLoad`, `VecStore`, `VecBinOp`, `VecReduce`, `VecShuffle`) |

**`VecDesc(u32)` Complete 32-Bit Partition (Bit-Exact with `spec/machine/upq_spine_v1.json`)**:

| Bit Range | Field Name | Width | Legal MECE Enum Values | Reserved Values (Fail-Closed) |
| :---: | :--- | :---: | :--- | :--- |
| `0..=3` | `elem` | 4 | `0=I8`, `1=U8`, `2=I16`, `3=U16`, `4=I32`, `5=U32`, `6=I64`, `7=U64`, `8=F32`, `9=F64`, `10=Bool1` | `11..=15` |
| `4..=5` | `width` | 2 | `0=V128` (128b), `1=V256` (256b), `2=V512` (512b), `3=ScalableVLA` (SVE/RVV) | None (4/4 complete) |
| `6..=9` | `mode` | 4 | `0=Wrap`, `1=TrapOverflow`, `2=Saturating`, `3=FmaOffDet` (IEEE 754-2019), `4=ReduceAdd`, `5=ReduceMin`, `6=ReduceMax`, `7=ReduceAnd`, `8=ReduceOr`, `9=ReduceXor` | `10..=15` |
| `10..=15` | `tile_log2` | 6 | `0..=16` (tile width $2^k$ lanes, cap $65536$) | `17..=63` |
| `16..=31` | `mask_delta` | 16 | `0x0000` = unmasked; `0x0001..=0xFFFE` = backward relative `NodeId` offset (`mask_node = self_id - mask_delta`); `0xFFFF` = **far-distance overflow**: deterministic side-index mapping `(self_node_id, mask_node_id)` via `ext_operands` | Fail-closed reject if `0xFFFF` has no valid binding entry |

### 2.6 9 Hot/Cold Separated SoA Side-Table Matrix (10 Segments of `UpqViewV1`/`GFUPQ1`)

`UpqViewV1` (208B, the single canonical workspace-wide definition) and the `GFUPQ1` container index **10 segments**: segment `0` is the primary `nodes` spine (`UpqNode`, 16B, align 16), and segments `1..=9` align byte-for-byte with the **9 SoA side tables** in `spec/machine/upq_spine_v1.json::soa_side_tables`:

| Segment | Side-Table Name | Temperature Tier | Elem Size | Align | Storage Semantics & Dense/Sparse Contract |
| :---: | :--- | :---: | :---: | :---: | :--- |
| 1 | `ext_operands` | Hot | 4 B | 4 | Dense `u32` payload pool carrying `ExtSlice` variable-length operands and `VecDesc` far-mask mappings |
| 2 | `block_spans` | Hot | 32 B | 16 | Dense `BlockSpan` table (1 entry per basic block: node range, predecessors/successors, dominance metadata) |
| 3 | `types` | Hot | 4 B | 4 | Dense `TypeId` table (1:1 equal-length index aligned with `nodes`) |
| 4 | `quant_weights` | Warm | 16 B | 4 | Sparse quantifier/weight table (unique bound row iff `HAS_QUANT_WEIGHT` is set) |
| 5 | `res_cons` | Warm | 24 B | 4 | Sparse resource-consumption table (carries rational `frac_num_den` and `MultGrade::Affine` budget; bound iff `HAS_RES_CONS` is set) |
| 6 | `debug_spans` | Cold | 8 B | 8 | Dense `DebugSpan { start: u32, end: u32 }` (half-open UTF-8 byte interval; `file_id` carried by outer `Gftspan1Ref`) |
| 7 | `proof_obls` | Cold | 24 B | 8 | Sparse proof-obligation table (unique bound row iff `HAS_PROOF_OBL` is set) |
| 8 | `unwind_edges` | Cold | 16 B | 4 | Sparse unwind/cancellation edge table (bound iff `HAS_UNWIND_EDGE` is set and `UnwindTier != NoUnwind`) |
| 9 | `cov_hooks` | Cold | 12 B | 4 | Sparse coverage/observability probe table (unique bound row iff `HAS_COV_HOOK` is set) |

**Hot Working-Set Accounting for a Typical 350-Node Function**: `nodes` (5,600 B) + `types` (1,400 B) + `block_spans` (35 blocks, 1,120 B) + `ext_operands` (typical 128 entries, 512 B) + transient union-find / 64-loan bitmaps (5,600 B) + warm-table hotspots (~480 B) = **`14,712 B ≈ 14.37 KiB << 48 KiB L1d`**. Cross-dynamic-library boundaries deliver read-only views exclusively through the single canonical 208B `S4 UpqViewV1`.

## 3. Three Irreducible Fusion Engines and Deterministic Optimization Pipeline Phase Order

### 3.1 Engine 1: 4-in-1 `WeightedEGraph` and Cross-Machine Determinism Axioms (D1–D5)

Fuses **Tarjan UF-DAG ⋈ Proof-EUF ⋈ Acyclic GVN ⋈ IDL 0-Weight Cycles** into a single engine governed strictly by 5 cross-machine determinism axioms:
- **D1 (No Randomized Hashing)**: Randomized-seed hash tables and pointer addresses as keys are strictly forbidden; iteration strictly follows ascending monotonic integer IDs.
- **D2 (Deterministic Union-Find)**: The representative of `union(c1, c2)` is uniquely determined by lexicographic order on `(eclass_rank, canonical_id)`.
- **D3 (BSP Bulk-Synchronous + Exact Integer Fuel)**: Read-only parallel matching followed by serial application sorted by `(rule_id, match_root_id)`; termination is governed solely by integer `fuel: u64` (`iter_limit` / `node_limit`), with **wall-clock early stopping strictly forbidden** (when integrating third-party E-Graph runners, default wall-clock timeouts `MUST` be explicitly disabled, e.g., set to `Duration::MAX`).
- **D4 (Tie-Free Lexicographic Composite Cost)**: `Cost = (zone_penalty: u8, alloc_delta: i32, latency_cycles: u64, code_size: u32, ast_depth: u32, canonical_node_id: u32)`; degeneration to a scalar `u64` cost function is forbidden, and the trailing ID guarantees zero ties.
- **D5 (`opt_profile` Locking and `IS_CT_SECRET` Isolation)**: Rule-set digest, fuel budget, and cost weights are locked in `opt_profile` and folded into the build fingerprint; any node or subexpression with `IS_CT_SECRET` set `MUST` block algebraic rewrites and constant folding; arithmetic-shift equivalence rules (e.g., `x * 2 -> x << 1`) activate only when `ArithMode` is non-trapping or proven overflow-free.
- **Offline `egglog` Tier Boundary**: [`egglog`](https://arxiv.org/abs/2304.04332) belongs strictly to the offline rule-exploration tier and `MUST NOT` enter the Core online compilation hot path or TCB.

### 3.2 Engine 2: 5-in-1 Single-Spine `GPQ-SSA`

Co-executes over the 16B `UpqSpine`: **16B `UpqSpine` ⋈ `Hybrid-SemiNCA-BLT` (Semi-NCA for $|B|\le 4096$, switching to linear BLT above) ⋈ Brandner 64-Loan NLL (single-word `u64` fast path, deterministic overflow into segmented `[u64; K]` above 64, capped at `MAX_LOANS_PER_FN = 1024`, reporting `E-MEM-LOAN-LIMIT` on overflow) ⋈ Perceus-2 (with `ReuseHit`/`CowFallback` projection) ⋈ Thorup Spill-before-Color (pressure trimming + single-pass exact `LexBFS` PEO coloring)**.

### 3.3 Engine 3: `CausalFrame-M64` and Contention-Free Concurrent Memory Substrate

1. **`CausalFrame-M64` (Standard BLAKE3)**: Causal frames and CAS digests use standard 7-round BLAKE3 in place of 64-round FIPS 180-4 SHA-256 (see Appendix A prototype reference benchmarks), yielding native Merkle-tree consistency across cores.
2. **`ScratchGuard` TLS Pool × `Arc<PackedSlab>` × `align(128)`**: Thread-local linear transient allocation, read-only compact cross-phase shared slabs, and 128B cache-line alignment preventing false sharing.
3. **SWAR 8B Lexing**: 8-byte parallel bit classification within 64-bit registers (see Appendix A prototype reference benchmarks).
4. **`PrefixVarint-4` Codec**: Little-endian LSB-tag prefix encoding (`len = (b0.trailing_zeros() + 1) <= 4`, bit-unified with `07` §3.1), decoded branchlessly with a single `ctz` while rejecting all-zero low 4 bits and overlong encodings.

### 3.4 Three-Phase Deterministic Optimization Pipeline Order (`Mutating` / `AnalysisOnly` / `Lowering`)

To eliminate overlapping optimization entrypoints and false mutation counts from read-only analyses, the mid-end pipeline `MUST` be partitioned into **3 strictly disjoint deterministic phases**, with all operand reads and remappings delegated to a single authoritative kernel (handling `Imm64` early return, `ExtSliceLayout::{OffsetAB, OffsetBC}`, and `Switch` successor edges):

| Phase | Execution Mode | Locked Stage Order and Determinism Constraints |
| :--- | :--- | :--- |
| **Phase A (IR-Mutating Optimization Pipeline)** | `Mutating` (rewrites `UpqModule` in place, counted in `total_mutations`) | **A1. `IPO`** (inlining + dead-function elimination) → **A2. `SCCP`** (respecting `ArithMode` and `IS_CT_SECRET`) → **A3. `GVN`** (acyclic value numbering) → **A4. `WeightedEGraph`** (zero-wallclock `D3` + 6-tuple `D4` cost + `IS_CT_SECRET` shield) → **A5. `GCM`** (hoists/sinks only `PureTotal` or proven trap-free nodes, fully remaps `VecDesc` without silently skipping entire functions, never mislabels unhoisted nodes with `IS_LOOP_INVARIANT`, and reports both `hoisted` and `sunk` counts) → **A6. `Post-GCM SCCP/DCE`** (canonicalization cleanup that synchronously detaches sparse side-table rows when erasing to `Nop`) |
| **Phase B (Read-Only Analysis & Planning Pipeline)** | `AnalysisOnly` (produces `AnalysisBundle`, `MUST NOT` increment mutation counts) | `LoopOpt` (Wu-Larus / SCEV / LSR / UnrollPlan / TCO) · `Interval+LICM` (interval-bound and invariant analysis) · `Alias/Escape/SROAPlan` (Steensgaard alias and scalar-replacement planning) · `Polyhedral/SLP` (exact `i128` GCD + Banerjee dependence test and vector-packing plan) · `Liveness + Pettis-Hansen` (liveness and hot/cold basic-block layout planning) |
| **Phase C (Representation Synthesis & Target Lowering)** | `Lowering` (consumed by direct backends) | `ReprSynth` (explicitly distinguishes `LayoutMode::{InternalPacked, Gfabi1Stable}`, returns `Option::None` uniformly on empty/inverted intervals `lo > hi`, covers `U8..U128`/`I8..I128`; `Gfabi1Stable` forbids field reordering and materializes 1B `0x00` sentinels for `ZstImmortal`) · `Structurizer` (structured control-flow reconstruction) · `JumpTableMatch` (deterministic jump-table lowering) |

## 4. Summary of the 34-Algorithm Parameterized Completeness Ledger

> **Note**: `L3` in the "Target Certification Tier" column below denotes a long-term architectural target; current v1.0 specification and implementation commit only up to `L2`/`L2.5` (governed by the Proof-Tier Honesty rule in `00` §6.1).

| ID | Algorithm Name | Stage / Engine | Complexity | Budget Key (`rlimit`) | Target Cert Tier |
| :---: | :--- | :--- | :--- | :--- | :---: |
| `A01`–`A04` | SWAR 8B Lexer, LL(1)+Pratt, `PrefixVarint-4`, Maranget Decision Trees | Frontend / Codec | $O(n)$ | `lex/parse/codec/match_ops` | `Det` |
| `A05`–`A11` | HM Principal Inference, $\{0,1,\omega\}$ Multiplicity, Packed Octagon ($k\le 16$), Local CEGAR, AARA $d\le 2$ LP (`A09-Core`; log/higher-order potential `A09-Ext-Log` on `S3`), Effect Lowering, `MonoKey×ShapeKey` | Types / Semantics | Poly / Bounded | `type/mult/oct/cegar/aara/mono_ops` | `Det`/`L2` |
| `A12`–`A16` | Tarjan UF-DAG, Proof-EUF, Acyclic GVN, IDL 0-Weight Cycles, Tie-Free E-Graph Extraction | `WeightedEGraph` | Bounded Quasilinear | `egraph_*_ops`, `idl_relax_ops` | `Det`/`L2` |
| `A17`–`A25` | `Hybrid-SemiNCA-BLT`, Pruned SSA, Brandner 64-Loan NLL, Perceus-2, `LexBFS-PEO` Coloring, Intra-Block Bipartite Matching, `ZoneA` DSA ILP, Static Stack DAG, Thorup Spill-before-Color | Single-Spine Engine 2 | $O(\|V\|+\|E\|)$/Bounded | `dom/ssa/nll/perceus/reg_ops` | `Det`/`L2`/`L3` |
| `A26`–`A30` | Constant-Time Taint, Three-Zone Gate, Deterministic ISel/Scheduling, Certified Direct Backends, L2 VC Export & Verification | Security / Backend / Verify | Linear / Bounded | `ct/zone/isel/vc_verify_rlimit` | `Det`/`L2`/`L3` |
| `A31`–`A34` | `CausalFrame-M64` BLAKE3, Fine-Grained Incremental Deps, Canonical Wire Codec, `ScratchGuard`+`PackedSlab` | Engine 3 Substrate | $O(n)$/$O(1)$ | `blake3/incr/wire/slab_max` | `Det` |

## 5. Deterministic `Op-Count`/`rlimit` Budget Iron Law & Monomorphization Explosion Contract

### 5.1 End-to-End Ban on Wall-Clock Timeouts

1. Compiler and verification pipelines `MUST NOT` use system wall-clock time as a termination or fallback criterion for optimization, analysis, or solving; all non-strictly-linear iterations `MUST` terminate solely via deterministic 64-bit `Op-Count` / `rlimit` decrements.
2. **Per-Zone Fail-Closed Behavior**: In `Zone A` and under `--strict`, any proof or analysis `rlimit` exhaustion `MUST` fail compilation with a diagnostic; in `Zone B`, non-proof optimizations (such as E-Graph saturation) exhausting `fuel` `MUST` deterministically fall back to the best verified candidate found so far and emit an observability projection.

### 5.2 `MonoKey × ShapeKey` Monomorphization Explosion Prevention and `max_mono_instances` Cap

1. **Shape-Sharing Monomorphization**: Generic instantiation keys are split into the semantic key `MonoKey = (DefId, [TypeId])` and the physical shape key `ShapeKey = (DefId, [(size, align, abi_class, vwt_kind)])`. Generic type arguments with identical physical layout and calling convention (e.g., distinct nominal pointers or equal-width handle types) automatically share a single `ShapeKey` code body, preventing code bloat.
2. **Hard Upper-Bound Gate**: Per-compilation-unit monomorphization instances are hard-capped by `gift.toml [limits] max_mono_instances` (default `4,096`); exceeding the limit or detecting infinite polymorphic recursion `MUST` abort immediately with **`E-MONO-LIMIT-EXCEEDED`**, recommending dynamic dictionary dispatch via `port`.
