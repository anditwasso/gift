> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)

# 07 · Frozen Wire Protocols, Cross-Language GFABI1, and Four Extension Seams

| Metadata | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-CLEAN-SPEC-07` |
| **Specification Version** | `Gift Core v1.0` (Clean Spec v1.0 SSOT) |
| **Status** | `Normative / Frozen` |
| **Machine SSOT** | [`spec/machine/wire_protocols_v1.json`](machine/wire_protocols_v1.json) · [`spec/machine/upq_spine_v1.json`](machine/upq_spine_v1.json) |
| **Normative Language** | `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHOULD`, and `MAY` in this document are to be interpreted as described in [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |

## 1. Byte Order, Frame Boundaries, and Fail-Closed Rules

1. **Byte Order**: Except for `GFCBOR1`, which follows RFC 8949 Big-Endian encoding, all fixed-width multi-byte integer fields in this specification (`GFC3-v1 Raw`, `GFUPQ1`, `GFI2-GUA`, `GFI2-PRIV`, `GFTREC01`, `GSP2`, `GFABI1`, `GFTSPAN1`, `GFCPS1`, and `S1`–`S4`) `MUST` use **Little-Endian (LE)** encoding.
2. **Verify-Before-Expose**: Every wire-protocol decoder carrying a cryptographic digest or MAC `MUST` verify the magic bytes, version, exact length, all-zero reserved fields, and constant-time digest/MAC before exposing any decoded payload to its caller; skipping integrity checks or performing structure-only decoding is strictly forbidden.
3. **Eight Mutually Exclusive Fail-Closed Rejection Classes**: Any wire-protocol decoding failure `MUST` map to one of the following eight mutually exclusive rejection classes and abort immediately, with zero silent downgrade or permissive recovery:
   - **`BadMagic`**: Leading magic bytes do not match the frozen protocol constant exactly.
   - **`UnsupportedVersion`**: `version`, `format_version`, `abi_epoch`, or `abi_version` does not equal the current frozen constant.
   - **`NonZeroReserved`**: Any `reserved_zero`, `pad0`, `reserved_ext` byte, or reserved flag bit is non-zero.
   - **`LengthOrBoundsViolation`**: A length field exceeds its hard ceiling (e.g., `payload_len > 64 MiB`), input is truncated, a section is out of bounds or overlapping, an offset is unaligned, an element stride mismatches, or an overlong variable-length integer is encountered.
   - **`TrailingBytes`**: Unconsumed trailing bytes remain after the end of a valid frame (`GFI2-GUA` permits an immediately following `GFI2_PRIV` trailer only when `HAS_PRIV_TRAILER` is set).
   - **`DigestOrMacMismatch`**: Constant-time verification of a SHA-256 digest, BLAKE3 hash chain, or `BLAKE3_keyed` 32B MAC fails.
   - **`StructuralInvariantViolation`**: Mutually exclusive flags conflict (e.g., `S2` setting both `HARD_LIMIT` and `SOFT_TELEMETRY_ONLY`), an enum discriminant is out of range, a `VWT_v1` stride/ZST invariant fails, a `term_id`/`clause_id` is out of bounds, or an `ext_slot_id` is invalid.
   - **`QuotaExceeded`**: Proof step count, CBOR nesting depth, or per-message memory allocation exceeds the protocol hard limit.

## 2. 12-Domain Cryptographic Registry (Orthogonal SHA-256 and BLAKE3 Partition)

Gift Core v1.0 strictly partitions all **12 core frozen cryptographic domains** into two mutually exclusive primitive partitions and three execution modes (`Sha256Hash`, `Blake3Unkeyed`, `Blake3KeyedMac`). Every Domain Separation Tag (DST) is `\0`-terminated and pairwise prefix-free:

| # | Partition | Required Primitive & Mode | Digest | Domain Separation Tag (DST) | Protocol & Exact Preimage Rule |
| :-: | :--- | :--- | :---: | :--- | :--- |
| 1 | **Wall-2 / FIPS / Interop** | **SHA-256** (`Sha256Hash`, FIPS 180-4) | 32 B | `GFC3-v1\0` | `GFC3-v1 Raw` header target commitment: `SHA-256("GFC3-v1\0" \|\| artifact_sha256 \|\| vc_sha256)` |
| 2 | **Wall-2 / FIPS / Interop** | **SHA-256** (`Sha256Hash`, FIPS 180-4) | 32 B | `GFC3-VC\0` | `GFC3-v1 Raw` Section 1+2 commitment: `SHA-256("GFC3-VC\0" \|\| u64_le(\|sec1\|) \|\| sec1 \|\| u64_le(\|sec2\|) \|\| sec2)` |
| 3 | **Wall-2 / FIPS / Interop** | **SHA-256** (`Sha256Hash`, FIPS 180-4) | 32 B | `GFUPQ1\0` | `GFUPQ1` spine digest: `SHA-256("GFUPQ1\0" \|\| header[0x00..0x20] \|\| section_dir[0x40..0xE0] \|\| payload)` |
| 4 | **Wall-2 / FIPS / Interop** | **SHA-256** (`Sha256Hash`, FIPS 180-4) | 32 B | `GFI2-GUA-SLOT\0` | `GFI2_slot_entry` per-slot digest: `SHA-256("GFI2-GUA-SLOT\0" \|\| len_prefixed_slot_fields)` |
| 5 | **Wall-2 / FIPS / Interop** | **SHA-256** (`Sha256Hash`, FIPS 180-4) | 32 B | `GFI2-GUA-MOD\0` | `GFI2-GUA` module export header digest: `SHA-256("GFI2-GUA-MOD\0" \|\| header[0x00..0xE0])` |
| 6 | **Wall-2 / FIPS / Interop** | **SHA-256** (`Sha256Hash`, FIPS 180-4) | 32 B | `GFI2-PRIV\0` | `GFI2_PRIV_header` private slot root digest: `SHA-256("GFI2-PRIV\0" \|\| len_prefixed_priv_slots)` |
| 7 | **Wall-1 Content-Address / Cache / Causal** | **BLAKE3** (`Blake3Unkeyed`, 256-bit) | 32 B | `CAUSAL-M64\0` | `CausalFrame-M64` state digest: `BLAKE3("CAUSAL-M64\0" \|\| causal_frame_fields)` |
| 8 | **Wall-1 Content-Address / Cache / Causal** | **BLAKE3** (`Blake3Unkeyed`, 256-bit) | 32 B | `GSP2-SM\0` | `GSP2` state-machine identifier: `BLAKE3("GSP2-SM\0" \|\| state_machine_ir_bytes)` |
| 9 | **Wall-1 Content-Address / Cache / Causal** | **BLAKE3** (**`Blake3KeyedMac`**, 32B key `K`) | 32 B | `GSP2-MAC\0` | `GSP2` trailing authentication tag: `BLAKE3_keyed(K, "GSP2-MAC\0" \|\| header_64B \|\| payload[0..payload_len])` |
| 10 | **Wall-1 Content-Address / Cache / Causal** | **BLAKE3** (`Blake3Unkeyed`, 256-bit) | 32 B | `GFTREC01\0` | `GFTREC01` flight-recorder hash chain: `H_0 = BLAKE3("GFTREC01\0" \|\| file_hdr_32B)`, `H_n = BLAKE3("GFTREC01\0" \|\| H_{n-1} \|\| frame_hdr[0..48] \|\| payload)` |
| 11 | **Wall-1 Content-Address / Cache / Causal** | **BLAKE3** (`Blake3Unkeyed`, 256-bit) | 32 B | `GFCAS2-PKG\0` | `GFCAS2-Pkg` package content addressing: `BLAKE3("GFCAS2-PKG\0" \|\| len_prefixed_pkg_manifest)` |
| 12 | **Wall-1 Content-Address / Cache / Causal** | **BLAKE3** (`Blake3Unkeyed`, 256-bit) | 32 B | `GFCAS2-BLD\0` | `GFCAS2-Bld` build-artifact cache addressing: `BLAKE3("GFCAS2-BLD\0" \|\| len_prefixed_build_inputs)` |

### 2.1 Four Inviolable Cryptographic Partition Laws

1. **No Cross-Partition Primitive Mixing**: Wall-2 verification/FIPS/cross-language interop domains (entries 1–6) `MUST` use SHA-256 exclusively; Wall-1 content-addressing/cache/causal domains (entries 7–12, including `GFTREC01` and `GFCAS2-Pkg`) `MUST` use BLAKE3 exclusively. No component (including ops and package-management tools) `MUST NOT` substitute SHA-256 into a BLAKE3 domain or vice versa.
2. **No `derive_key` Substitution for Unkeyed Domain Hashing**: Unkeyed BLAKE3 domains (entries 7, 8, 10, 11, 12) `MUST` compute standard unkeyed `BLAKE3(DST || payload)` and `MUST NOT` use `BLAKE3::new_derive_key(DST)` (whose outputs are bit-incompatible).
3. **Strict Separation of Unkeyed Hash vs. Keyed MAC**: Entry 9 (`GSP2-MAC\0`) `MUST` be computed exclusively via `BLAKE3_keyed(K, ...)` with a 32-byte key `K` and verified in constant time; unkeyed hashing APIs `MUST` reject `GSP2-MAC\0` at compile time or at the type boundary.
4. **No Silent SHA-256 Fallback in Dependency-Free Builds**: When external crypto-acceleration features are disabled (e.g., `--no-default-features`), BLAKE3 domains `MUST` switch to a bit-identical pure-Rust 7-round BLAKE3 implementation and `MUST NOT` silently fall back to SHA-256. Multiple variable-length subfields fed into a hash `MUST` be prefixed with `u64` LE lengths; any new extension digest (such as range certificates or Causal Quadruple logs) `MUST` register a unique `\0`-terminated DST, and bare unprefixed hashes are forbidden.

## 3. Master Registry of 17 Frozen Wire Formats and Exact Contracts

This master registry completely closes all **17 fixed-layout structures** in [`spec/machine/wire_protocols_v1.json`](machine/wire_protocols_v1.json), listing their mutually exclusive magic bytes, fixed sizes, alignments, frame limits, cryptographic domains, and rejection classes (companion encoders and sidecar/continuation containers are specified in Section 3.7):

| # | Struct Name | Exclusive Magic (ASCII / Hex) | Fixed Size | Align | Endian | Frame & Count Hard Limits | Bound Crypto Domain | Primary Rejection Classes |
| :-: | :--- | :--- | :---: | :---: | :---: | :--- | :--- | :--- |
| 1 | `GFC3_v1_Raw_header` | `GFC3RAW\0` (`47 46 43 33 52 41 57 00`) | 48 B | 1 | LE | `0 < payload_len <= 64 MiB` | `GFC3-v1\0`, `GFC3-VC\0` | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `QuotaExceeded`, `DigestOrMacMismatch` |
| 2 | `GFUPQ1_header` | `GFUPQ1\0\0` (`47 46 55 50 51 31 00 00`) | 64 B | 8 | LE | `section_count == 10` | `GFUPQ1\0` | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `DigestOrMacMismatch` |
| 3 | `GFUPQ1_section_entry` | *(nested in `GFUPQ1`)* | 16 B | 4 | LE | `section_kind in 0..=9` | Covered by `GFUPQ1\0` | `LengthOrBoundsViolation`, `StructuralInvariantViolation` |
| 4 | `GFI2_GUA` | `GFI2GUA\0` (`47 46 49 32 47 55 41 00`) | 256 B | 8 | LE | `flags & 0xFFFF_FFF8 == 0` | `GFI2-GUA-MOD\0` | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `DigestOrMacMismatch`, `TrailingBytes` |
| 5 | `GFI2_slot_entry` | *(nested in `GFI2-GUA`)* | 144 B | 8 | LE | `slot_kind in 1..=6`, `visibility in 0..=3` | `GFI2-GUA-SLOT\0` | `NonZeroReserved`, `StructuralInvariantViolation` |
| 6 | `GFI2_import_entry` | *(nested in `GFI2-GUA`)* | 64 B | 1 | LE | Reduced into `dep_closure_sha256` | `GFI2-GUA-MOD\0` | `LengthOrBoundsViolation`, `DigestOrMacMismatch` |
| 7 | `GFI2_PRIV_header` | `GFI2PRV\0` (`47 46 49 32 50 52 56 00`) | 48 B | 4 | LE | Present only when `HAS_PRIV_TRAILER=1` | `GFI2-PRIV\0` | `BadMagic`, `NonZeroReserved`, `DigestOrMacMismatch`, `TrailingBytes` |
| 8 | `Outcome4` | *(ABI envelope)* | 24 B | 8 | LE | `tag in 0..=3`, `pad0 == [0; 7]` | *(none)* | `NonZeroReserved`, `StructuralInvariantViolation` (invalid inbound maps to `HALT`) |
| 9 | `VWT_v1` | *(ABI descriptor)* | 64 B | 8 | LE | `abi_version == 1`, `HAS_LINEAR == 0` | *(none)* | `UnsupportedVersion`, `NonZeroReserved`, `StructuralInvariantViolation` |
| 10 | `PWT_v1` | *(ABI descriptor)* | 48 B | 8 | LE | `abi_version == 1`, `flags == 0` | *(none)* | `UnsupportedVersion`, `NonZeroReserved`, `StructuralInvariantViolation` |
| 11 | `GFTREC01_file_header` | `GFTREC01` (`47 46 54 52 45 43 30 31`) | 32 B | 1 | LE | `version == 1`, `flags == 0` | `GFTREC01\0` | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `DigestOrMacMismatch` |
| 12 | `GFTREC01_frame_header` | *(nested in `GFTREC01`)* | 48 B | 8 | LE | `seq_no` strictly `+1` from `0`; payload `<= 16 MiB` | `GFTREC01\0` + `CAUSAL-M64\0` | `LengthOrBoundsViolation`, `StructuralInvariantViolation`, `DigestOrMacMismatch` |
| 13 | `GSP2_header` (+32B MAC) | `GSP2` (`47 53 50 32`) | 64 B (+32 B) | 8 | LE | `version == 2`, `payload_len <= 16 MiB` | `GSP2-SM\0`, `GSP2-MAC\0` | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `DigestOrMacMismatch`, `TrailingBytes` |
| 14 | `GFPORT1` (`S1`) | `GFP1` (`47 46 50 31`) | 96 B | 8 | LE | `version == 1`, `op_flags & 0xFFF8 == 0` | *(none)* | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `LengthOrBoundsViolation` |
| 15 | `BudgetEntryV1` (`S2`) | *(nested in `S1`/`S2`)* | 24 B | 8 | LE | `flags & 0xFFF0 == 0`, `pad0 == 0` | *(none)* | `NonZeroReserved`, `StructuralInvariantViolation`, `QuotaExceeded` |
| 16 | `UpqSliceRef` (`S4`) | *(nested in `UpqViewV1`)* | 16 B | 8 | LE | `elem_stride` must match section-table constant | *(none)* | `LengthOrBoundsViolation`, `StructuralInvariantViolation` |
| 17 | `UpqViewV1` (`S4`) | `UPQV` (`55 50 51 56`) | 208 B | 8 | LE | `version == 1`, `struct_size == 208` | *(none)* | `BadMagic`, `UnsupportedVersion`, `NonZeroReserved`, `StructuralInvariantViolation` |

> **Magic Exclusivity Proof**: All 8 standalone file/in-memory magics (`GFC3RAW\0`, `GFUPQ1\0\0`, `GFI2GUA\0`, `GFI2PRV\0`, `GFTREC01`, `GSP2`, `GFP1`, `UPQV`) and the Section 3.7 companion magics (`GFTSPAN1`, `GFCPS1\0\0`) are pairwise distinct in their first 4 bytes, guaranteeing $O(1)$ unambiguous dispatch from the leading 4 bytes of any stream.

### 3.1 `GFC3-v1 Raw` (48B Header + `PrefixVarint-4` + 8 Opcodes + `16 * bytes` Quota)

Byte-for-byte aligned with [`06_VERIFICATION_AND_WALL2_TCB.md`](06_VERIFICATION_AND_WALL2_TCB.md), consisting of a **48-byte fixed Little-Endian header** followed by a 3-section linear payload frame:

| Offset | Length | Field | Type | Normative Definition |
| :--- | :---: | :--- | :--- | :--- |
| `0x00` | 8 B | `magic` | `[u8; 8]` | `GFC3RAW\0` (`47 46 43 33 52 41 57 00`) |
| `0x08` | 2 B | `version` | `u16` | `0x0001` |
| `0x0A` | 2 B | `flags` | `u16` | Bit 0 `REQ_ANTI_TAUT (0x0001)`; Bits 1..15 reserved `MUST` be `0` (violation: `E-GFC3-BAD-HEADER`) |
| `0x0C` | 4 B | `payload_len` | `u32` | Exact payload byte length (`0 < payload_len <= 64 MiB`, no trailing bytes; overflow: `E-GFC3-QUOTA`) |
| `0x10` | 32 B | `target_sha256` | `[u8; 32]` | `SHA-256("GFC3-v1\0" \|\| artifact_sha256 \|\| vc_sha256)` (mismatch: `E-GFC3-VC-MISMATCH`) |

- **`PrefixVarint-4` (Little-Endian LSB-tag)**: 1–4 byte branchless encoding (`xxxxxxx1` 1B, `xxxxxx10` 2B, `xxxxx100` 3B, `xxxx1000` 4B; maximum value `268_435_455`; low 4 bits all `0` rejected). Decoded length `len = (b0.trailing_zeros() + 1) <= 4`; little-endian assembly followed by right shift by `len` bits. Shortest canonical encoding is mandatory (overlong encodings fail closed with `E-GFC3-OVERLONG-VARINT`).
- **Eight Frozen Step Opcodes (`tag[7:5]`)**:
  - `0b000` `RUP_ADD` (Hinted-RUP LRAT clause derivation, `sub5 = 0`)
  - `0b001` `EQ_CHAIN` (explicit equality transitivity/congruence chain, `sub5[0] = 0(TRANS)|1(CONG)`, `sub5[4:1] = 0`)
  - `0b010` `ADT_RULE` (2-Rule ADT: `sub5[0] = 0(DISJOINT)|1(INJECT)`, `sub5[4:1] = 0`)
  - `0b011` `FARKAS_I256` (fixed-width `I256` Farkas positive-integer linear combination, `sub5[0] = 0(DERIVE_EMPTY)|1(DERIVE_LE)`, `sub5[4:1] = 0`; invalid multiplier sign: `E-GFC3-FARKAS-SIGN`)
  - `0b100` `ANTI_TAUT` (`AntiTautologyWitness` premise-satisfiability evaluation, `sub5 = 0`)
  - `0b101` `DEL` (explicit working-slot/clause deletion, `sub5 = 0`; double-delete or dangling reference fails closed)
  - `0b110` `EXT_CALL` (`S3` extension checker seam, `sub5 = ext_slot_id`; valid range strictly locked to `0..=3` in v1.0, `4..=31` fail closed)
  - `0b111` `RES_CONS` (3-bit resource-conservation check: `sub5[2:0]` non-zero, `sub5[4:3] = 0`; failure: `E-GFC3-RES-CONS`)
- **Three-Section Linear Payload & Strict Index Bounds**: Immediately after the 48B header come **Section 1** (`term_count: PrefixVarint-4` + topologically ordered Term DAG with 12 Term Tags `0x00..=0x0B`, 0-based `term_id`, `child_id < node_id`, cap `262_144`), **Section 2** (`input_clause_count: PrefixVarint-4` + explicit-length initial clause table `[clause_flags:u8 (Bit0=IS_PREMISE, Bits1..7=0)][lit_count:PV4][lit:PV4; lit_count]`, `lit=(term_id<<1)|pol`, 1-based `clause_id`, cap `131_072`), and **Section 3** (8-opcode proof step stream, cap `524_288`, consuming bytes to exact `payload_len` and terminating with `derived_empty_clause == true`). Every `var_term_id` in `ANTI_TAUT` and every `term_id` referenced by `EQ_CHAIN`, `ADT_RULE`, `FARKAS_I256`, or `RES_CONS` `MUST` satisfy `< term_count`, and every `clause_id` `MUST` reference a live, non-`DEL` clause.
- **Section 1+2 Commitment Binding & `u64` Quota**: Before executing Section 3, the verifier `MUST` confirm that `vc_sha256 = SHA-256("GFC3-VC\0" || u64_le(|sec1|) || sec1 || u64_le(|sec2|) || sec2)` matches the header `target_sha256` (mismatch: `E-GFC3-VC-MISMATCH`). If `REQ_ANTI_TAUT` is set and no valid `ANTI_TAUT` step appears before Section 3 ends, the verifier rejects with `E-GFC3-MISSING-ANTI-TAUT`. Every `FARKAS_I256` multiply-accumulate, `EQ_CHAIN` hop, and `S3 ExtCheckerFn` internal step charges a `u64` step counter that `MUST NOT` exceed `16u64 * (48u64 + payload_len as u64)` (overflow: `E-GFC3-QUOTA`).

### 3.2 `GFI2-GUA` (256B Module Export Header, 144B Slot Table, 64B Import Table & 48B `GFI2_PRIV` Trailer)

- **256B `GFI2_GUA` Header**: `0x00` `magic="GFI2GUA\0"` (8B), `0x08` `format_version=2` (2B), `0x0A` `abi_epoch=1` (2B), `0x0C` `flags` (4B: Bit 0 `HAS_PRIV_TRAILER`, Bit 1 `HAS_GFABI1_EXPORTS`, Bit 2 `HAS_EPOCH_LENS`, Bits 3..31 reserved `0`), `0x10` `code_epoch` (8B), `0x18` `export_slot_count` (4B), `0x1C` `import_dep_count` (4B), `0x20` `module_id_sha256` (32B), `0x40` `nominal_slot_root_sha256` (32B), `0x60` `abi_layout_root_sha256` (32B), `0x80` `proof_contract_root_sha256` (32B), `0xA0` `dep_closure_sha256` (32B), `0xC0` `reserved_zero` (32B all `0`), `0xE0` `export_digest_sha256` (32B).
- **Slot Table & Import Table**: Immediately following the header are `export_slot_count × 144B GFI2_slot_entry` (`slot_kind` in `1..=6`, `visibility` in `1..=3` with `0=Private` restricted to `GFI2_PRIV`, `flags` reserved `0` in v1.0) and `import_dep_count × 64B GFI2_import_entry`. Nominal references break cycles at depth 1 and slot keys reduce in lexicographical order into root digests, guaranteeing 0/1-hop Early Cutoff.
- **Optional `GFI2_PRIV` Trailer & Integrity Check**: Decoders `MUST` first verify `export_digest_sha256 == SHA-256("GFI2-GUA-MOD\0" || header[0x00..0xE0])`. When `HAS_PRIV_TRAILER` (Bit 0) is `0`, zero trailing bytes `MUST` follow the export and import tables (otherwise reject with `TrailingBytes`). When `HAS_PRIV_TRAILER` is `1`, a **48B `GFI2_PRIV_header`** (`magic="GFI2PRV\0"`, `priv_slot_count:u32`, `reserved_zero:u32=0`, `priv_root_sha256:[u8;32]`) and `priv_slot_count × 144B` private slots (each with `visibility == 0`) `MUST` follow immediately, and the decoder `MUST` verify `priv_root_sha256` against `GFI2-PRIV\0` with zero trailing bytes.

### 3.3 `GFABI1` (Stable Cross-Language Layout, 24B `Outcome4`, 1B ZST Sentinel & `VWT_v1`/`PWT_v1`)

1. **Stable Layout Mode & `ZERO-PAD-INVARIANT`**: Aggregates crossing a `GFABI1` boundary `MUST` use stable layout mode (no field reordering, no niche compression, strictly separated from internal representation synthesis). Every non-ZST field alignment `MUST` be a non-zero power of two; all padding bytes and inactive union payloads `MUST` be explicitly zeroed (`0x00`) before control transfer.
2. **24B `Outcome4` (`align = 8`)**:
   - Exact layout: `0x00` `tag: u8` (`0=OK, 1=FAIL, 2=CANCEL, 3=HALT`), `0x01` `pad0: [u8; 7]` (always `[0; 7]`), `0x08` `code_or_meta: u64`, `0x10` `payload_or_ptr: u64`.
   - **Bidirectional Zero-Pad & `OutPtr` Contract**: Outbound serialization `MUST` write `pad0 = [0; 7]` (never leaking caller uninitialized memory); inbound deserialization observing `tag >= 4` or `pad0 != [0; 7]` `MUST` fail closed to `Outcome4::HALT`. All fallible or `Outcome4`-returning functions across `GFABI1` `MUST` write through a caller-supplied `OutPtr`.
3. **Unified 1B `0x00` Sentinel for `ZstImmortal` (Forbidding `ZstLinear` & `Secret<T>` Across ABI)**:
   - Whether passed as a standalone parameter/return, an empty struct, or a nested field inside a `GFABI1`-exported struct, every `ZstImmortal` value `MUST` materialize as a **1-byte `0x00` sentinel (`size = 1, align = 1`)** and never collapse to `size = 0`. For example, `{ a: U32, z: Unit, b: U32 }` has the unique `GFABI1` layout `a@0..4`, `z@4..5 = 0x00`, `pad@5..8 = 0x00`, `b@8..12` (`total_size = 12, align = 4`); an empty struct has `total_size = 1, align = 1`.
   - Bare `ZstLinear` crossing `GFABI1` is forbidden (`E-ABI-LINEAR-ZST-FORBIDDEN`); `Secret<T>` crossing public/FFI ABI boundaries is forbidden (`E-ABI-SECRET-EXPORT`).
4. **Cross-`.so`/`.dll` Descriptors `VWT_v1` (64B) & `PWT_v1` (48B)**:
   - **64B `VWT_v1` (`align = 8`)**: `abi_version=1`, `cap_flags:u16` (Bit 0 `IS_SEND`, Bit 1 `IS_PURE_FROZEN`, Bit 2 `IS_TRIVIAL_COPY`, Bit 3 `IS_ZST_IMMORTAL`, Bit 4 `HAS_LINEAR` [`MUST` be `0` across `GFABI1`], Bit 5 `HAS_ARENA`, Bit 6 `HAS_INTERIOR_MUT`, Bit 7 `HAS_FINALIZER`, Bits 8..15 reserved `0`), `align:u32`, `size:u64`, `stride:u64`, `type_id:u64`, `clone_fn:u64`, `drop_fn:u64`, `move_fn:u64`, `zero_pad_fn:u64`.
   - **`VWT_v1` Structural Invariants**: Verification `MUST` enforce `align.is_power_of_two()`, `stride >= size`, `stride % (align as u64) == 0`, `(cap_flags & HAS_LINEAR) == 0`; when `IS_ZST_IMMORTAL` is set, `size == 1 && align == 1 && stride == 1` with the unique read-only no-op `VWT`.
   - **48B `PWT_v1` (`align = 8`)**: `abi_version=1`, `flags=0`, `method_count:u32`, `super_pwt_count:u32`, `reserved_zero=0`, `trait_id:u64`, `vwt_ptr:u64`, `methods_ptr:u64`, `super_pwts_ptr:u64`.
5. **Wasm Component WIT / Canonical ABI & Panic Firewall**: `GFABI1` projects deterministically to WIT/Canonical ABI; every entry and exit boundary `MUST` enforce an unbypassable panic firewall converting any host exception/unwind into `Outcome4::HALT`.

### 3.4 `GFCBOR1` (RFC 8949 CDE, Permanent `#N` Tags, Canonical `f64` & ZST Anti-Amplification)

1. **RFC 8949 §4.2.1 CDE Canonical Encoding**: Big-Endian shortest integer encoding; indefinite-length encoding (`0xFF` break) is permanently forbidden; map keys `MUST` be sorted in canonical bytewise ascending order with no duplicate keys.
2. **Permanent `#N` Tags & Tombstones**: Field keys use permanent unsigned integer tags `#N`; retired fields are permanently marked with `#k: _` tombstones and never reused. Types lacking the `Codec` capability are forbidden at `GFCBOR1` boundaries (`E-CAP-NO-CODEC`).
3. **Deterministic `f64` Encoding**: CBOR Major 7 64-bit IEEE 754 `f64` (`ai = 27`) is permitted in `profile-compute` payloads; all NaNs `MUST` be canonicalized to the unique Quiet NaN bit pattern `0x7FF8_0000_0000_0000` (matching `05` §3.2 bit-for-bit), and decoders `MUST` reject non-canonical NaN payloads and invalid simple values.
4. **Mandatory 1B `0xF6` ZST Anti-Amplification**: Every ZST encodes as a single CBOR `null` byte (`0xF6`), blocking zero-byte amplification attacks.
5. **DoS Hard Bounds**: Maximum nesting depth `MAX_DEPTH = 64`, progressive allocation capped at `MAX_ALLOC_BYTES = 16 MiB` per message, and zero trailing bytes (`TrailingBytes`).

### 3.5 `GFTREC01` (Flight Recorder) & `GSP2` (Persisted Snapshot: 64B LE Header + 32B Trailing MAC)

1. **`GFTREC01` (BLAKE3 Chained Flight Recorder)**:
   - **32B File Header**: `0x00 magic="GFTREC01"` (8B), `0x08 version:u16=1`, `0x0A flags:u16=0`, `0x0C reserved_zero:u32=0`, `0x10 trace_id:u128` (16B).
   - **48B Frame Header + Payload**: `0x00 seq_no:u64` (strictly `+1` from `0`), `0x08 frame_kind:u16` (core enum `0x0001..=0x000C`, reserved core range `0x000D..=0x7FFF` rejected, extension diagnostic range `0x8000..=0xFFFF`), `0x0A flags:u16=0`, `0x0C payload_len:u32` (`<= 16 MiB`), `0x10 causal_frame_m64:[u8;32]` (computed under `CAUSAL-M64\0`) + `GFCBOR1` payload.
   - **32B Trailing Hash Chain Verification**: Files end with `tail_chain_blake3 = H_last`, defined by `H_0 = BLAKE3("GFTREC01\0" || file_hdr_32B)` and `H_n = BLAKE3("GFTREC01\0" || H_{n-1} || frame_hdr[0..48] || payload)`. Decoders `MUST` recompute the chain frame-by-frame, verify `tail_chain_blake3` in constant time, and validate each `GFCBOR1` payload.
2. **`GSP2` (64B LE Header + `GFCBOR1` Payload + 32B `BLAKE3_keyed` MAC)**:
   - **64B Fixed LE Header**: `0x00 magic="GSP2"` (4B), `0x04 version:u16=2`, `0x06 flags:u16=0`, `0x08 epoch_id:u64`, `0x10 fence_token:u64`, `0x18 state_machine_blake3:[u8;32]` (computed under `GSP2-SM\0`), `0x38 state_tag:u32`, `0x3C payload_len:u32` (`<= 16 MiB`).
   - **Verify-MAC-Before-Decode**: Immediately following the header are `payload_len` bytes of `GFCBOR1` state payload and a **32B trailing MAC** `BLAKE3_keyed(K, "GSP2-MAC\0" || header_64B || payload[0..payload_len])`. Decoders `MUST` verify the 32B MAC in constant time and confirm zero trailing bytes before decoding the `GFCBOR1` state (fields lacking persistence capability fail with `E-CAP-NOT-PERSISTED`).

### 3.6 `GFUPQ1` (64B LE Header + 10×16B Section Directory + Aligned Payload Region)

The persistent UPQ spine disk format consists of a **64B `GFUPQ1_header`** (`magic="GFUPQ1\0\0"`, `version=1`, `flags=0`, `section_count=10`, `spine_epoch:u64`, `fn_def_id:u64`, `content_sha256:[u8;32]`), a **10×16B `GFUPQ1_section_entry`** directory (`0x40..0xE0`), and an aligned payload region starting at `0xE0`:

| Section Index (`section_kind`) | Corresponding `UpqViewV1` Field | Element Stride (`elem_stride`) | Required Align (`elem_align`) | Payload Constraint |
| :-: | :--- | :---: | :---: | :--- |
| `0` | `nodes` | 16 B | 16 B | 16B `UpqNode` array |
| `1` | `ext_operands` | 4 B | 4 B | `u32` extended operand pool |
| `2` | `block_spans` | 32 B | 16 B | Basic-block span and successor table |
| `3` | `types` | 16 B | 4 B | Compact type node table |
| `4` | `quant_weights` | 16 B | 4 B | Multiplicity/cardinality sparse side-table |
| `5` | `res_cons` | 24 B | 4 B | Resource-conservation sparse side-table |
| `6` | `debug_spans` | 8 B | 8 B | Raw 8B `DebugSpan { start: u32, end: u32 }` (never embed the 16B `GFTSPAN1` header) |
| `7` | `proof_obls` | 24 B | 8 B | Verification-obligation sparse side-table |
| `8` | `unwind_edges` | 16 B | 4 B | Linear-unwind compensation edge sparse side-table |
| `9` | `cov_hooks` | 12 B | 4 B | Coverage-hook sparse side-table |

- **Full-Section Serialization & Decoding Invariant**: Encoders `MUST` write all 10 sections completely (never writing an empty slice while leaving a non-zero `elem_count`), explicitly zero (`0x00`) all inter-section alignment padding, and compute `content_sha256 = SHA-256("GFUPQ1\0" || header[0x00..0x20] || section_dir[0x40..0xE0] || payload[0xE0..file_len])`. Decoders `MUST` verify `content_sha256`, `section_kind == idx`, matching `elem_align`, `byte_offset >= 0xE0`, `byte_offset % elem_align == 0`, `byte_len == elem_count * elem_stride`, and strict non-overlap / in-bounds coverage for all 10 sections.

### 3.7 Companion Sidecar and Continuation Containers (`GFTSPAN1`, `GFCPS1`, and `GFCAS2` / `CausalFrame-M64`)

To eliminate cross-specification boundary gaps, the following companion containers interoperate with the 17 core structures in Section 3 and share the Section 1 fail-closed and Section 2 cryptographic contracts:

- **`GFTSPAN1` (Source-Map Sidecar)**: 16B LE header (`magic="GFTSPAN1"` 8B, `version:u16=1`, `flags:u16=0`, `span_count:u32`) followed by `span_count × 8B DebugSpan { start: u32, end: u32 }` (half-open UTF-8 byte ranges; `file_id: u32` is carried externally by `Gftspan1Ref`).
- **`GFCPS1` (Zero-Heap Persisted Continuation Container)**: 32B LE header (`magic="GFCPS1\0\0"` 8B, `version:u16=1`, `flags:u16=0`, `state_tag:u32`, `epoch_id:u64`, `payload_len:u32`, `crc32_ieee:u32`) followed by the continuation frame payload for `PersistedCps` zero-heap state machines and cross-epoch lenses.
- **`CausalFrame-M64` & `GFCAS2-Pkg` / `GFCAS2-Bld`**: Preimages use canonical LE fixed fields plus `u64` LE length-prefixed subfields, bound strictly to the three unkeyed BLAKE3 domains `CAUSAL-M64\0`, `GFCAS2-PKG\0`, and `GFCAS2-BLD\0` in Section 2.

## 4. Tier 2 Hot-Upgrade Protocol

1. **Static Gate**: `gift compat-check v1.gfi v2.gfi` classifies upgrades as `ABI_COMPATIBLE`, `LENS_REQUIRED`, or `BREAKING_REJECTED`.
2. **`EpochLens<V1, V2>` Atomic CAS Migration**: Pure state transformers commit new `GSP2` snapshots atomically under `(epoch_id, fence_token)` optimistic locking.
3. **`IdempotencyKey` Must Never Depend on `code_epoch`**: Static analysis and `gift compat-check` reject any dataflow from `code_epoch` into `IdempotencyKey` (`E-UPG-IDEMPOTENCY-EPOCH`), preventing duplicate side effects during rolling upgrades.
4. **On-Demand `Wasm-Det` Cold-Load Drain Without Lens**: New instances execute native `V2`; in-flight `V1` instances cold-load the `V1` `Wasm-Det` module from `GFCAS2-Pkg` keyed by `GSP2.state_machine_blake3`, sharing the same monotonic `fence_token` authority and `code_epoch`-free `IdempotencyKey` deduplication table over `S1 GFPORT1` until drained to completion and unloaded.

## 5. Four Permanently Frozen ABI Seams Between Core and Extensions (`S1`–`S4`)

| Seam | Frozen Struct / Primitive | Fixed Size / Layout | Core Responsibility & Anti-Tampering Hard Constraints |
| :--- | :--- | :---: | :--- |
| **`S1`** | **`GFPORT1`** | **96 B** (`align=8`) | `magic="GFP1"(4)+version=1(2)+op_flags(2)` (Bit 0 `IDEMPOTENT_RETRY`, Bit 1 `READ_ONLY`, Bit 2 `DETERMINISTIC_REPLAY`, Bits 3..15=`0`) `+port_id(4)+op_id(4)+req_ptr(8)+req_len(4)+resp_cap(4)+resp_ptr(8)+resp_len(4)+budget_count(4)+budget_ptr(8)+causal_seq(8)+Outcome4(24)+reserved_zero(8)=96B`; request/response payloads use `GFCBOR1` behind the panic firewall, and return validation enforces `resp_len <= resp_cap`, `Outcome4.pad0 == [0;7]`, and `reserved_zero == 0` |
| **`S2`** | **`BudgetEntryV1`** | **24 B** (`align=8`) | `resource_kind:u16` (core `1=CPU_FUEL..8=GFTREC_BYTES`, `0x0009..=0x7FFF` reserved/rejected, `0x8000..=0xFFFF` custom) `+ flags:u16` (Bit 0 `HARD_LIMIT`, Bit 1 `MONOTONIC_STRICT`, Bit 2 `EXT_CUSTOM`, Bit 3 `SOFT_TELEMETRY_ONLY`, Bits 4..15=`0`) `+ pad0:[u8;4]=0 + limit:u64 + consumed:u64`; **mutual-exclusion and bijection invariant**: `HARD_LIMIT` and `SOFT_TELEMETRY_ONLY` MUST NOT both be set, and `((flags & EXT_CUSTOM) != 0) <=> (resource_kind >= 0x8000)`; on return, Core verifies `resource_kind`/`flags`/`limit` are unmodified, `pad0 == 0`, and `consumed_before <= consumed_after <= limit` |
| **`S3`** | **`GFC3-v1 Raw EXT_CALL`** | `0b110` step frame | Dispatched via a read-only dependency-injected slice `&[ExtCheckerFn]` (zero reverse Cargo dependencies; default empty table fails closed); in v1.0, `sub5 = ext_slot_id` is locked to **`0..=3`**, corresponding 1-to-1 with the four registered bits of `invoked_ext_mask: u16` (Bit 0 `ext-interval-pade`, Bit 1 `ext-polycone-sos`, Bit 2 `ext-lyapunov-cbf`, Bit 3 `ext-aara-log`), while `4..=31` fail closed; internal steps charge the `16 * bytes` quota, and `gift-verdict-mux` enforces `invoked_ext_mask` is a subset of the profile's allowed mask (`E-MUX-EXT-MASK`) |
| **`S4`** | **`UpqViewV1`** | **208 B** (`align=8`) | Sole canonical `#[repr(C)]` struct across `.so`/`.dll` boundaries (`magic="UPQV"(4)+version=1(2)+flags=0(2)+struct_size=208(4)+reserved_zero=0(4)+spine_epoch(8)+fn_def_id(8)+10 × UpqSliceRef(160)+reserved_ext(16)=208B`); the ten 16B `UpqSliceRef { ptr:u64, len:u32, elem_stride:u32 }` entries map 1-to-1 to Section 3.6 `GFUPQ1` sections with strict `elem_stride` and alignment checks, read-only and zero-copy |
