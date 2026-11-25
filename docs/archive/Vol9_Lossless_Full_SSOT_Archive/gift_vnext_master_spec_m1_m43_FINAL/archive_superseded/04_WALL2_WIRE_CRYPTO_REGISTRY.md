# 04. Wall 2 Governance, `GFC1 v2`, 5-Arg `core_m0` ABI & 12-Format Wire/Crypto Registry

## 1. Unified `GFC1 v2` Opcode Registry (`ver = 2`, `u8`)
- `0x01 Input`, `0x02 Rup`, `0x03 EqChain`, `0x04 AdtInj`, `0x05 AdtDisj`, `0x06 Farkas` (`I256`), `0x07 SliceLen`, `0x08 EuclidScale`, `0x09 NonNegMul`.
- `0x0A PolyCone` (exact sparse Positivstellensatz/SOS over in-crate safe `BigInt`), `0x0B IntervalCert` (exact rational affine/Taylor enclosure over in-crate safe `BigRat`).
- `0x10 OptExhaust`, `0x11 CollBounds`, `0x12 MapEmpty`, `0x13 MapRoW`, `0x14 MapDel`, `0x15 MapDelta`, `0x16 SetAx`, `0x17 VecPushPop`, `0x18 VecSet`, `0x19 SlabUndoInv`.
- `0xFF DevHole` (dev-only; hard error under `--strict`/`--release`). All other opcodes (`0x00`, `0x0C..0x0F`, `0x1A..0xFE`) fail closed.

## 2. Uniform 5-Arg `core_m0` Canonical ABI Family
- `StepCtx` (strictly **32B `#[repr(C)] Copy`**): `{ logical_mono: LogicalMono, wall_utc: WallTime, step_seq: u64, epoch: u64 }`.
- `CoreErr` (strictly **24B `#[repr(C)] Copy`**): `{ code: ErrorCode(u32), span: SpanId(u32), ctx: [i64; 2] }`.
- `StepDecision`: `Commit { revoked, outbox_len: u32 } | Park { revoked, wait_key: u64, outbox_len: u32 } | Reject { revoked, err: CoreErr }`.
- 3 Uniform Entrypoints:
  1. `step(&State, &Event, &StepCtx, OneShotLease<StepCap>, &mut StepScratch)`
  2. `step_slice(&WorkingSet<K,V,W>, &Event, &StepCtx, OneShotLease<StepCap>, &mut SliceScratch<K,V,W,DIRTY_WORDS,MAX_OUTBOX>)` (`DIRTY_WORDS = W.div_ceil(64)`)
  3. `step_in_place(&mut State, &Event, &StepCtx, OneShotLease<StepCap>, &mut InPlaceScratch<UndoEntry, MAX_DIFFS, MAX_OUTBOX>)`

## 3. Unified 12 Binary Wire Formats & SHA-256 vs BLAKE3 Split
- **SHA-256 ONLY (Wall 2 TCB + Offline Sysroot/Packs)**: `GFC1 v2` (80B header), `GFI1 v2` (208B header, 5th section `0x0005 SCHEMA_WIRE_MANIFEST`, `SchemaCompatHash([u8; 32])`), `seam_freeze`, `ast_fn_sha256`, `vc_sha256`, `pred_ast_sha256`, sysroot/packs.
- **BLAKE3 ONLY (Everything Outside Wall 2)**: `GFTSPAN2` (debug/span symbols — NEVER called `GSP2`), `GSP2` (`PersistedCps<S>` snapshot ONLY), `GFTREC01` (flight recorder `*.gftr`), `GFPLG1` (`gift-vm` plugin bundle), `GFENV1` (`SealedPii` AEAD), `GFAUDIT1` (bi-temporal audit log), `GFSHRED1` (GDPR erasure cert), `GFCAS2` (Merkle 50GB+ blobs), `GFCBOR1` (RFC 8949 §4.2 CDE via `minicbor`/`ciborium` + CRC32C), `GFTPC001` (proof cache), `gift.lock v2`.
- **Normalized Domain Separation Grammar**: Every hash uses prefix-free injective framing `E(D, fields)` with ASCII tags strictly matching `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`.

## 4. Wall 2 (`gift-verifier`) Governance (Zero Arbitrary LOC Caps)
1. `#![forbid(unsafe_code)]` + `#![deny(clippy::indexing_slicing, clippy::arithmetic_side_effects, clippy::unwrap_used, clippy::expect_used, clippy::panic)]`.
2. Closed 2-crate dependency quarantine: **`{syn, sha2}` ONLY** (enforced by `tcb_audit.rs` on `Cargo.lock`).
3. Zero solver, zero search, zero I/O, zero nondeterminism (`verify_bundle(&[u8], ...)` pure slice entry).
4. Deterministic single-pass/polynomial complexity + Class 1 information-theoretic `prealloc <= remaining / min_elem`.
5. Target-derived static stack bound: `stack_upper(entry) <= target.thread_stack_bytes / 4`.
6. **100% red-team rejection** + continuous `bolero` zero-panic fuzzing on every PR.
