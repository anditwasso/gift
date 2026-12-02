> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md)

# RFC-001: Escaping the `I64` Scalar Universe and Consolidating Native Code Generation

- **RFC ID**: RFC-001
- **Status**: Normative Pre-Implementation Specification
- **Baseline Commit**: `da24c036`
- **Target Crates & Trees**: `crates/gift-syntax/`, `crates/gift-ir/`, `crates/gift-typeck/`, `crates/gift-runtime/`, `crates/gift-codegen/`, `std/`
- **Cross-RFC Dependencies**:
  - [`RFC-002`](RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) (Typed contract lowering `TypedContractDef` and `VcExprArena` in `gift-ir`)
  - [`RFC-003`](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) (`extern "C"` runtime ABI firewall in `crates/gift-ffi-bridge`, `SecretArena` volatile zeroization, and bounded Wasm memory/checked arithmetic)
  - [`RFC-004`](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) (Ten-domain zero-keyword industrial closure `D01`–`D10` and Tier-1 library extensions unlocked by multi-type MIR and generics)
  - [`RFC-005`](RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) (Dual-Axis MECE Concept Boundary Constitution governing `GiftTy` closure, `CapVec5`, `Linear` vs. `Affine` `MultGrade`, and Three-Zone Selective Control)
- **Normative Language**: The key words `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, and `OPTIONAL` in this document are to be interpreted as described in RFC 2119.

## 1. Executive Summary & Forensic Problem Statement

Across `101,997 LOC` spanning frontend parsing, IR, type checking, VM execution, native code generation, and the standard library at baseline `da24c036`, the only end-to-end executable value representation is a flat 64-bit signed integer (`I64`), along with `Bool` encoded as `0/1` and flat `I64`-only structs. Simultaneously, `crates/gift-codegen/` carries `35,685 src LOC` (`38,669 LOC` including tests), of which `19,415 LOC` are unverified hand-written assemblers, object emitters, and register allocators with **zero external callers** outside unit tests, duplicating already-integrated industrial `cranelift-*` and `object` crates.

### 1.1 Six-Layer Forensic Root-Cause Inventory

| Layer | Directory | Files / LOC | Verified Defect & Exact Code Anchor |
| :--- | :--- | ---: | :--- |
| **L1: Syntax & Lowering** | `crates/gift-syntax/` | 13 / 12,748 | `parser.rs:1427-1431` lacks fixed-size array `[T; N]`; `parser.rs:1456` rejects `&[T]` borrowed slices; `parser.rs:1069-1085, 1141-1153` lack `packed` bitfield clauses; `cst.rs:64-70` omits `SyntaxKind::FloatLit` despite `TokenKind::FloatLit`. In `lower.rs` (2,615 LOC): `extract_type_name` (`L356-369`) discards `TypeArgList`; `register_type_decl` (`L656-710`) ignores `TypeParamList`, hardcodes struct layout to `fc * 8` bytes / align 8 / `is_copy = true` (`L682`), and hardcodes `SumBody` to `(16, 8)` or `(4, 4)` without variant payload types (`L686-703`); `resolve_type_node` (`L522-531`) fabricates 8-byte opaque types for `U8`, `I32`, `F32`, and type variables; `StringLit` (`L1242`) lowers to source-byte offsets without a `.rodata` pool. Zero emissions of `EnumNew`, `EnumTag`, `EnumPayload`, `Alloc`, `Dup`, `Drop`, `DropReuse`, `ReuseConstruct`, `CowCheck`, `MemCopy`, `FieldAddr`, `IndexAddr`, `SliceNew`, `SliceSet`, `SExt`, `ZExt`, `Trunc`, `BitCast`, `IntToFloat`, `FloatToInt`, or `Vec*`. |
| **L2: IR** | `crates/gift-ir/` | 26 / 25,919 | `module.rs:11-16` defines only 6 primitive `TypeId`s (`Unit`, `Bool`, `I64`, `U64`, `F64`, `Str`), omitting `I8..U32`, `I128`, `U128`, `F32`, `Never`, `Ptr`. `IrTypeInfo` (`module.rs:94-103`) lacks `TypeKind`, enum layouts, bitfield layouts, `rodata`, `vwt_table`, and `pwt_table`. `CmpPred` (`module.rs:21-32`) has only integer predicates `0..=9` (no float or IEEE-754 `totalOrder` predicates). `StructNew` operand encoding diverges between `vm.rs:564-576` (reads `[a, b, c]`) and `cranelift_backend.rs:673-684` (skips `a`, reads `[b, c]`). `repr_synth.rs` (761 LOC) and `abi_gfabi1.rs` (196 LOC) are disconnected islands. |
| **L3: Type Checker** | `crates/gift-typeck/` | 10 / 7,973 | `jpi5.rs` (1,854 LOC) implements HM unification, polymorphic recursion depth bounds (`DEFAULT_MAX_POLY_REC_DEPTH = 16`), `CapMask`, and `MonoKey`/`ShapeKey`, but operates only on a private toy `jpi5::Expr` AST disconnected from CST/IR and lacks narrow ints, `F32`, `Array`, `Slice`, `Ref`, `PackedBitfield`, and `ConstParam`. `driver.rs::check_upq_module` (1,202 LOC) runs only post-erasure flat `TypeId == TypeId` checks (`L351`); `exhaustiveness.rs` (685 LOC) and `decimal_unit.rs` (1,004 LOC) are unwired. |
| **L4: VM Runtime** | `crates/gift-runtime/` | 16 / 10,233 | `vm.rs:464-465` hardcodes `values: Vec<i64>` and `slots: BTreeMap<u32, i64>`. `ExecState` (`vm.rs:339-343`) uses `aggregates: Vec<Vec<i64>>` (never freed, no byte addressing, ignores `GenerationalArena` in `arena.rs`). Only ~35/101 opcodes are implemented; float, cast, enum, array, slice, string, Perceus, closure, effect, and SIMD opcodes return `VmError::UnsupportedOp`. |
| **L5: Native Codegen** | `crates/gift-codegen/` | 30 / 38,669 | `cranelift_backend.rs` (1,412 LOC): `build_signature` (`L254-267`) and `lower_function` (`L479-481`) hardcode `types::I64`; `compile_module` (`L174-191`) allocates a 64 KiB static, non-atomic, bounds-unchecked BSS `__gift_agg_arena` (`L659-706`) that overflows after 8,191 fields and races under concurrency; field offsets hardcode `i * 8` (`L690, L701, L712`); `StackSlot` (`L530-533`) emits `iconst 0`; `Load`/`Store` (`L605-621`) degenerate to SSA variable moves; `SExt`/`ZExt`/`Trunc`/`BitCast`/`Dup` (`L606-614`) are no-op copies; `Drop` (`L527`) is a no-op. Independently, 13 hand-written native backend files (`19,415 LOC`) and 6 premature synthesizers (`10,904 LOC`) have 0 external callers. |
| **L6: Standard Library** | `std/` | 60 / 6,459 | 58 `.gift` files contain 139 `type` declarations, 552 `fn` declarations, and **0 generic declarations**. Core containers are hardcoded `I64` stubs (`OptionI64`, `ResultI64`, `Outcome4` with `I64` fields, `SliceView`, `StrSlice`, `VecHeader`). |

## 2. Architectural Specification

### 2.1 Canonical Type Algebra (`crates/gift-ir/src/types.rs`)

`IrTypeInfo` SHALL be replaced by an immutable, deduplicated `TypeTable` holding `IrTypeDef` entries as the Single Source of Truth (SSOT) across `gift-ir`, `gift-typeck`, `gift-runtime`, and `gift-codegen`.

```rust
/// Frozen primitive TypeId reservations (0..=15).
/// All user-defined, container, and monomorphized types start at TypeId(16).
pub const TY_UNIT:  TypeId = TypeId(0);
pub const TY_NEVER: TypeId = TypeId(1);
pub const TY_BOOL:  TypeId = TypeId(2);
pub const TY_I8:    TypeId = TypeId(3);
pub const TY_U8:    TypeId = TypeId(4);
pub const TY_I16:   TypeId = TypeId(5);
pub const TY_U16:   TypeId = TypeId(6);
pub const TY_I32:   TypeId = TypeId(7);
pub const TY_U32:   TypeId = TypeId(8);
pub const TY_I64:   TypeId = TypeId(9);
pub const TY_U64:   TypeId = TypeId(10);
pub const TY_I128:  TypeId = TypeId(11);
pub const TY_U128:  TypeId = TypeId(12);
pub const TY_F32:   TypeId = TypeId(13);
pub const TY_F64:   TypeId = TypeId(14);
pub const TY_STR:   TypeId = TypeId(15); // 16B UTF-8 fat pointer { ptr: *const U8, len: U64 }

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum IntWidth { W8, W16, W32, W64, W128 }

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum FloatWidth { F32, F64 }

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum LayoutPolicy {
    /// GFABI1 stable ABI: declaration order, no reordering, no niche compression,
    /// mandatory zero-initialized padding (ZERO-PAD-INVARIANT).
    Gfabi1Stable,
    /// Internal optimized layout: descending-alignment field sort and niche compression.
    /// Forbidden across dynamic C-ABI / GFABI1 boundaries.
    InternalOpt,
    /// Packed bitfield layout over a fixed little-endian integer backing store.
    PackedBitfield { backing_bytes: u8 },
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum IrTypeKind {
    Unit,
    Never,
    Bool,
    Int { width: IntWidth, signed: bool },
    Float { width: FloatWidth },
    Str,
    Ptr { elem: TypeId, mutable: bool },
    Slice { elem: TypeId, mutable: bool },
    Vec { elem: TypeId },
    Array { elem: TypeId, len: u64 },
    Tuple { elems: Vec<TypeId> },
    Struct {
        fields: Vec<IrFieldLayout>,
        zero_pad_ranges: Vec<(u32, u32)>,
        policy: LayoutPolicy,
    },
    PackedBitfield {
        backing_ty: TypeId, // U8 | U16 | U32 | U64 | U128
        fields: Vec<BitFieldSpec>,
    },
    Enum {
        tag_ty: TypeId,           // U8 | U16 | U32
        niche: Option<NicheSpec>, // MUST be None under LayoutPolicy::Gfabi1Stable
        payload_offset: u32,
        variants: Vec<IrVariantLayout>,
        policy: LayoutPolicy,
    },
    FnPtr { params: Vec<TypeId>, ret: TypeId },
    Closure { params: Vec<TypeId>, ret: TypeId },
    DynPort { port_def_id: u64 },
    Secret { inner: TypeId },
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct IrFieldLayout {
    pub name: String,
    pub wire_tag: u32,
    pub ty: TypeId,
    pub byte_offset: u32,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct BitFieldSpec {
    pub name: String,
    pub ty: TypeId,
    pub bit_offset: u16, // LSB0 offset
    pub bit_width: u16,  // 1..=64
    pub signed: bool,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct IrVariantLayout {
    pub name: String,
    pub wire_tag: u32,
    pub discr: u32,
    pub payload_fields: Vec<IrFieldLayout>, // offsets relative to payload_offset
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub struct NicheSpec {
    pub niche_variant: u32,
    pub payload_variant: u32,
    pub niche_byte_offset: u32,
    pub niche_value: u64,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct IrTypeDef {
    pub id: TypeId,
    pub name: String,
    pub kind: IrTypeKind,
    pub size_bytes: u32,
    pub align_bytes: u32,
    pub stride_bytes: u32, // align_up(size_bytes, align_bytes)
    pub is_copy: bool,
    pub is_linear: bool,
    pub is_secret: bool,
    pub needs_drop: bool,
    pub is_zst: bool,
}
```

### 2.2 Dual-Mode Generic Compilation Architecture

The compilation pipeline MUST be refactored from `CST -> erased UpqModule -> flat check` into:

```text
CST (gift-syntax)
  -> HirModule (generics, SumBody, MatchExpr, FloatLit, StringLit preserved)
  -> JPI5 Bidirectional Inference + Constraint Solver + Maranget Exhaustiveness (gift-typeck)
  -> Monomorphizer + Shape Deduplicator + LayoutEngine (gift-typeck / gift-ir)
  -> Monomorphic UpqModule + rodata + VWT_v1 / PWT_v1 (gift-ir)
  -> UpqVm (gift-runtime) / Cranelift Native / Wasm32 (gift-codegen)
```

1. **Mode 1 — Closed-World Monomorphization with Shape Sharing**:
   - Polymorphic recursion MUST be bounded by `DEFAULT_MAX_POLY_REC_DEPTH = 16`; exceeding this depth MUST emit diagnostic `E-TYP-POLY-RECURSION` and fail compilation.
   - Each concrete instantiation carries a semantic `MonoKey = (def_id, [TypeId; k], [ConstVal; m])` (mangled as `__gift_m_<blake3_16>`) and a code-sharing `ShapeKey = (def_id, [AbiShape; k], [ConstVal; m])` where `AbiShape = (size, align, is_float, needs_drop, drop_fn_id, pwt_ids)`. Non-drop/non-arithmetic functions with identical `ShapeKey` (e.g., `vec_len`, `slice_split`) MUST share a single machine-code body.
   - Const generic lengths (`[T; N]`) fold `N: u64` into `IrTypeKind::Array { elem, len: N }`.
2. **Mode 2 — Dynamic Boundary Dictionary Passing (`VWT_v1` & `PWT_v1`)**:
   - Generic functions crossing `GFABI1` dynamic library boundaries or `DynPort` existential dispatch MUST pass immutable `.rodata` witness tables as trailing pointer arguments:

```rust
#[repr(C)]
pub struct VwtV1 {
    pub size: u64,
    pub align: u64,
    pub stride: u64,
    pub flags: u64, // bit0: IS_COPY, bit1: IS_SECRET, bit2: IS_ZST_SENTINEL
    pub drop_fn: Option<extern "C" fn(*mut u8)>,
    pub clone_fn: Option<extern "C" fn(*mut u8, *const u8)>,
}

#[repr(C)]
pub struct PwtHeaderV1 {
    pub port_hash: u64,
    pub method_count: u64,
    // Followed immediately by `method_count` extern "C" fn pointers in .rodata
}
```

### 2.3 Normative Memory Layouts for Core Types & Containers

| Type / Container | Layout (Size / Align) | Normative Invariants |
| :--- | :--- | :--- |
| **`Vec<T>`** | **24B / align 8**: `{ ptr: *mut T (0..8), len: U64 (8..16), cap: U64 (16..24) }` | Empty (`cap == 0`) uses non-null aligned sentinel `ptr = align(T)` with 0 heap allocation. Non-empty buffers place a 16B `PerceusHeader` at `ptr - 16`. `rc == 1` performs in-place mutation/reuse; `rc > 1` triggers CoW in Zone B and fails closed (`TRAP_ZONE_A_COW_FORBIDDEN`) in Zone A (`forbid_cow_clone`). |
| **`Slice<T>` / `&[u8]`** | **16B / align 8**: `{ ptr: *const T (0..8), len: U64 (8..16) }` | Passed in two GPRs (`rdi+rsi`/`rax+rdx` on x86-64; `x0+x1` on AArch64). `SliceGet`/`SliceSet` MUST enforce unsigned `idx < len` bounds check trapping with `TRAP_OOB`. |
| **`Option<T>`** | **InternalOpt**: niche-compressed to `size(T)` when `T` has a niche (`Ptr`, `Slice`, `Str`, `Vec`, `Bool`); **GFABI1Stable**: `{ tag: U8, pad, payload: T }` | Replaces `OptionI64`. `match` MUST pass Maranget exhaustiveness before lowering to `EnumTag` + `Branch`/`Switch` + `EnumPayload`. |
| **`Result<T, E>`** | `tag: U8` (`0=Ok, 1=Err`) + zeroed pad + `union { ok: T, err: E }` | Size `= align_up(align_up(1, max_align) + max(size(T), size(E)), max_align)`. Padding bytes MUST satisfy `ZERO-PAD-INVARIANT`. |
| **`Outcome4<T, E>`** | **24B / align 8** for payloads `<= 16B`: `{ tag: U8 (0), pad[7], payload[16] }` (`0=Ok, 1=Fail, 2=Cancel(U64), 3=Halt(U64)`); extends to `align_up(8 + max_payload, max_align)` with implicit `sret` for payloads `> 16B` | Bit-exact match with `abi_gfabi1.rs::outcome4_canonical_layout()`. |
| **`Str`** | **16B / align 8**: `{ ptr: *const U8 (0..8), len: U64 (8..16) }` | UTF-8 validated at construction (`.rodata` literals, `from_utf8(&[u8]) -> Result<Str, Utf8Err>`). `str_slice` MUST validate `is_char_boundary` (not `0x80..=0xBF`). |
| **`F64`** | **8B / align 8** (IEEE-754 binary64) | All arithmetic outputs canonical quiet NaN `0x7FF8_0000_0000_0000` on NaN. `FCmp(FTotalLt / FTotalEq)` MUST use branchless IEEE-754 `totalOrder` key `let b = bitcast_i64(x); b ^ (((b >> 63) as u64 >> 1) as i64)`, yielding identical ordering across x86-64, AArch64, RV64, and `UpqVm`. |
| **`[T; N]`** | Inline `stride(T) * N` bytes, align `align(T)` | Zero heap allocation (lives in `StackSlot` or parent struct). Coerces to `Slice<T>` via `SliceNew(addr, N)`. |
| **`packed` Bitfield** | Backing integer `U8`/`U16`/`U32`/`U64`/`U128` (`sum(bits) <= 128`, LSB0 order, 0 pad bytes) | Read lowers to `(word >> bit_offset) & mask` (or arithmetic sign-extension `(word << (W - bit_offset - bit_width)) >> (W - bit_width)` for signed fields); write lowers to mask-clear + shift-or. |

### 2.4 Frozen 16-Byte `UpqNode` Non-Breaking Upgrade Contract

`size_of::<UpqNode>() == 16` (`#[repr(C, align(16))] { op: u8, meta: u8, flags: u16, a: u32, b: u32, c: u32 }`) and the 101-opcode table (`0x00..=0x64`) SHALL remain unchanged.

1. **`UpqModule` Side Tables (`crates/gift-ir/src/module.rs`)**:
   - Replace `types: Vec<IrTypeInfo>` with `pub type_table: TypeTable`.
   - Add `pub rodata: Vec<u8>`, `pub rodata_syms: Vec<RodataSym>` (`{ offset: u32, len: u32, align: u32, ty: TypeId }`), `pub vwt_table: Vec<VwtEntry>`, `pub pwt_table: Vec<PwtEntry>`.
   - Extend `CmpPred` (`0..=15`): retain `0..=9` (`Eq..GeU`), add `10 = FOrdEq`, `11 = FOrdNe`, `12 = FOrdLt`, `13 = FOrdLe`, `14 = FTotalLt`, `15 = FTotalEq`.
   - Extend `BuiltinIntrinsic` with `PrintF64`, `PrintStr`, `Utf8Validate`, `VecGrow`.
2. **Unified Operand Encoding (Eliminating VM vs. Cranelift Divergence)**:
   `UpqFunctionArena::validate_typed(&self, module: &UpqModule)` MUST enforce the following canonical encodings:

| OpCode Family | `OperandEnc` | `a` | `b` | `c` | `types[node]` |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `ConstFloat` | `Imm64` | `bits_lo` | `bits_hi` | `0` | `TY_F32` / `TY_F64` |
| `ConstSym` | `Inline3` | `rodata_sym_id` | `0` | `0` | `TY_STR` / `Slice<U8>` / `Array` |
| `SExt`/`ZExt`/`Trunc`/`BitCast`/`IntToFloat`/`FloatToInt` | `Inline3` | `src_node` | `0` | `0` | Target `TypeId` |
| `StackSlot` | `Inline3` | `target_type_id` | `count` (`>= 1`) | `0` | `Ptr { elem: target_type_id, mutable: true }` |
| `FieldAddr` | `Inline3` | `base_ptr_node` | `field_index` | `0` | `Ptr { elem: field_ty, .. }` |
| `IndexAddr` | `Inline3` | `base_ptr_or_slice` | `index_node` | `flags` (bit0=checked) | `Ptr { elem: elem_ty, .. }` |
| `Load` | `Inline3` | `addr_node` | `byte_offset` | `mem_flags` | Loaded `TypeId` |
| `Store` | `Inline3` | `addr_node` | `val_node` | `byte_offset` | `TY_UNIT` |
| `StructNew` / `TupleNew` / `ArrayNew` | `ExtSlice` (mandatory) | `ext_off` | `ext_len` | `target_type_id` | `target_type_id` |
| `StructProj` / `TupleProj` | `Inline3` | `agg_node` | `field_index` | `0` | Field `TypeId` |
| `EnumNew` | `ExtSlice` or `Inline3` | `variant_idx` | `payload_node` / `ext_off` | `0` / `ext_len` | Enum `TypeId` |
| `EnumTag` / `EnumPayload` | `Inline3` | `enum_node` | `0` / `variant_idx` | `0` / `field_idx` | `tag_ty` / payload field `TypeId` |
| `SliceNew` / `SliceLen` / `SliceGet` / `SliceSet` | `Inline3` | `ptr` or `slice` | `len` or `idx` | `0` or `val` | `Slice`/`U64`/`elem`/`Unit` |
| `Alloc` / `Dup` / `Drop` / `DropReuse` / `CowCheck` | `Inline3` | `type_id` or `val` | `count` or `0` | `alloc_kind` or `0` | `Ptr`/`Vec`/`Unit`/`Bool` |
| `ReuseConstruct` / `CallIndirect` | `ExtSlice` | `token` / `callee` | `ext_off` | `ext_len` | Target / return `TypeId` |
| `MemCopy` | `Inline3` | `dst_ptr` | `src_ptr` | `byte_len_node` | `TY_UNIT` |

### 2.5 `UpqVm` Multi-Type Value Model & Perceus Runtime ABI (`crates/gift-runtime/src/vm.rs`, `arena.rs`)

`values: Vec<i64>`, `slots: BTreeMap<u32, i64>`, and `ExecState::aggregates: Vec<Vec<i64>>` SHALL be deleted and replaced by:

```rust
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum VmPtr {
    Null,
    Stack { frame_id: u32, offset: u32 },
    Rodata { offset: u32 },
    Heap { handle: ArenaHandle, byte_offset: u32 },
    FnRef { fn_def_id: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmVal {
    Unit,
    Bool(bool),
    Int { bits: i128, width: IntWidth, signed: bool },
    Float { bits: u64, width: FloatWidth },
    Ptr(VmPtr),
    FatPtr { ptr: VmPtr, meta: u64 },
    VecHeader { ptr: VmPtr, len: u64, cap: u64 },
    Bytes(SmallBytes), // Inline { len: u8, buf: [u8; 32] } | Heap(Vec<u8>)
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct PerceusHeader {
    pub rc: u32,          // 1 = unique/reusable; 0 = freed; u32::MAX = .rodata static
    pub elem_stride: u32,
    pub type_id: u32,
    pub flags: u32,       // bit0: IS_SECRET
}
```

- **Per-Frame Byte Stack**: `frame_stack: Vec<u8>` allocates aligned byte ranges for `StackSlot`; dereferencing a popped frame ID MUST trap with `VmError::UseAfterFree`.
- **Perceus Semantics**:
  - `Alloc`: allocates `16 + stride * count` in `GenerationalArena`, writes `PerceusHeader { rc: 1, .. }`, returns `VmPtr::Heap { handle, byte_offset: 16 }`.
  - `Dup`: no-op if `rc == u32::MAX`; traps with `TRAP_LINEAR_DUP` if `is_linear || is_secret`; otherwise `checked_add(1)`.
  - `Drop`: decrements `rc`; at `rc == 1`, recursively drops fields/elements and calls `arena.dealloc(handle)` (volatile zeroization for `AllocKind::Secret`).
  - `DropReuse`: if `rc == 1`, drops child references and returns `VmPtr::Heap` as `ReuseToken` without freeing (`stats.perceus_in_place_reuses += 1`); else decrements `rc` and returns `VmPtr::Null`.
  - `ReuseConstruct`: overwrites in-place if `token != Null` and target fits; otherwise traps with `TRAP_ZONE_A_COW_FORBIDDEN` if `sig.forbid_cow_clone`, or falls back to `Alloc`.
  - `CowCheck`: returns `VmVal::Bool(hdr.rc == 1)`.

### 2.6 Cranelift Multi-Type ABI & BSS Elimination (`crates/gift-codegen/src/cranelift_backend.rs`)

1. **Multi-Type `ClifAbiRepr` Lowering**:

| `IrTypeKind` | `ClifAbiRepr` | Parameter / Return ABI | Local SSA Representation |
| :--- | :--- | :--- | :--- |
| `Unit` / `Never` / ZST | `ZeroSized` | 0 `AbiParam` | None |
| `Bool` / `I8` / `U8` | `Scalar(I8)` | `AbiParam::new(I8)` (`Uext`/`Sext`) | `Variable(I8)` |
| `I16` / `U16` | `Scalar(I16)` | `AbiParam::new(I16)` | `Variable(I16)` |
| `I32` / `U32` | `Scalar(I32)` | `AbiParam::new(I32)` | `Variable(I32)` |
| `I64` / `U64` / `Ptr` / `FnPtr` | `Scalar(I64)` | `AbiParam::new(I64)` | `Variable(I64)` |
| `I128` / `U128` | `Scalar(I128)` | `AbiParam::new(I128)` | `Variable(I128)` |
| `F32` / `F64` | `Scalar(F32/F64)` | `AbiParam::new(F32/F64)` | `Variable(F32/F64)` |
| `Slice<T>` / `Str` / `Closure` / `DynPort` | `Pair(I64, I64)` | 2x `AbiParam::new(I64)` | `(Variable(I64), Variable(I64))` |
| `Vec<T>` (24B) | `Triple(I64, I64, I64)` / `IndirectSret` | 3x `I64` internal; `sret` across C-ABI | 3x `Variable` or `StackSlot(24)` |
| `PackedBitfield` | `Scalar(backing_ty)` | Single integer register | `Variable(backing_ty)` |
| Aggregates `<= 16B` | `Scalar` / `Pair` | 1-2 registers | Register(s) or `StackSlot` |
| Aggregates `> 16B` (incl. 24B `Outcome4` across C-ABI) | `IndirectSret { size, align }` | Pointer param / hidden param 0 `sret: ptr_ty` | Caller/local `StackSlot` |

2. **Three-Tier Allocation (Deleting `__gift_agg_arena`)**:
   - Delete `__gift_agg_arena` (`cranelift_backend.rs:174-191`) permanently.
   - Local non-escaping aggregates and `StackSlot` MUST use `builder.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, size, align_shift))` and zero all `zero_pad_ranges` for `GFABI1`.
   - `module.rodata` MUST be emitted as `Linkage::Local, writable=false` `DataId`; `ConstSym(sym_id)` lowers to `(global_value(rodata) + sym.offset, iconst(I64, sym.len))`.
   - Escaping heap / `Vec<T>` / Perceus slow paths MUST import the following `extern "C"` symbols (exported via `crates/gift-ffi-bridge` / `gift-runtime` per [`RFC-003`](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md)):
     - `__gift_rt_alloc(size: u64, align: u64, type_id: u32, flags: u32) -> *mut u8`
     - `__gift_rt_realloc(ptr: *mut u8, old_size: u64, new_size: u64, align: u64) -> *mut u8`
     - `__gift_rt_free(ptr: *mut u8, size: u64, align: u64, flags: u32)`
     - `__gift_rt_dup(ptr: *mut u8)` (with inline fast path for `rc != u32::MAX`)
     - `__gift_rt_drop(ptr: *mut u8, drop_fn: *const ())` (with inline `rc -= 1` fast path)
     - `__gift_rt_drop_reuse(ptr: *mut u8, drop_fields_fn: *const ()) -> *mut u8`
     - `__gift_rt_trap(code: u32) -> !`
     - `__gift_utf8_validate(ptr: *const u8, len: u64) -> u8`, `__gift_print_f64(v: f64)`, `__gift_print_str(ptr: *const u8, len: u64)`
3. **Branchless `F64` Total Order & Canonical NaN**:
   - `emit_f64_total_key`: `bits = bitcast(I64, f); sign = sshr_imm(bits, 63); flip = ushr_imm(sign, 1); bxor(bits, flip)` followed by signed `icmp`.
   - After `FAdd`/`FSub`/`FMul`/`FDiv`, emit `fcmp(Unordered, res, res)` + `select` with `f64const(0x7FF8_0000_0000_0000)`.

### 2.7 Backend Consolidation: Pruning 30.3K LOC of Unverified Redundant Codegen

`crates/gift-codegen/src/` SHALL be reduced from `35,685 LOC` to `~5,800 LOC` (`-83.7%`):

| Disposition | Files | Current LOC | Normative Action |
| :--- | :--- | ---: | :--- |
| **Delete Permanently (13 files)** | `x86_64.rs` (2,747), `aarch64.rs` (3,167), `riscv64.rs` (3,766), `elf64.rs` (654), `macho64.rs` (1,178), `pe64.rs` (1,788), `isel_sched.rs` (1,599), `ssa_graph_color.rs` (1,592), `regalloc.rs` (360), `native_isa.rs` (273), `backend_common.rs` (865), `simd_native.rs` (658), `pgo_bolt_layout.rs` (768) | **19,415** | Remove from repository. Replaced by `cranelift-*` (`x86`, `arm64`, `riscv64`, SIMD) + `object` (`elf`, `macho`, `pe`). Also eliminates `macho64.rs` and `pe64.rs` security liabilities tracked in [`RFC-003`](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md). |
| **Extract Out of Workspace Build (6 files)** | `rust0_masterpiece.rs` (4,079), `polyglot_bindgen.rs` (2,243), `spirv_emit.rs` (1,659), `persisted_cps_emit.rs` (1,238), `arch_synth.rs` (1,058), `sota_wheels_synth.rs` (627) | **10,904** | Move to `legacy/experimental_codegen/` excluded from default Cargo workspace members until core typed IR stabilizes. |
| **Retain & Upgrade (7 files)** | `cranelift_backend.rs` (1,412 -> ~2,600), `abi_gfabi1.rs` (196 -> ~350), `ct_closure.rs` (198), `lanes.rs` (215 -> ~120), `wasm_emit.rs` (2,444 -> multi-type + bounded), `rust_bindgen.rs` (871), `lib.rs` (30) | **5,366** (~5,800 target) | Sole active codegen layer. `lanes.rs` consolidates onto `CraneliftNative` and `Wasm32`. |

## 3. Ordered Implementation Plan (Exact Signatures & Dependency DAG)

Execution proceeds strictly in five phases: `Phase A -> Phase B -> Phase C || Phase D -> Phase E`.

### Phase A: Type Foundation & Syntax Completeness (`gift-ir`, `gift-syntax`)

| Task | Target File | Exact Structs / Function Signatures | Preconditions |
| :--- | :--- | :--- | :--- |
| **A1** | `crates/gift-ir/src/types.rs` *(new)* | `TY_UNIT..TY_STR`, `IntWidth`, `FloatWidth`, `LayoutPolicy`, `IrTypeKind`, `IrFieldLayout`, `BitFieldSpec`, `IrVariantLayout`, `NicheSpec`, `IrTypeDef`, `TypeTable::{intern, compute_struct_layout, compute_enum_layout, compute_packed_layout}` | None |
| **A2** | `crates/gift-ir/src/module.rs` | Replace `UpqModule::types` with `pub type_table: TypeTable`; add `rodata`, `rodata_syms`, `vwt_table`, `pwt_table`; extend `CmpPred` (`10..=15`) and `BuiltinIntrinsic` | A1 |
| **A3** | `crates/gift-ir/src/upq.rs` | `pub fn UpqFunctionArena::validate_typed(&self, module: &UpqModule) -> Result<(), UpqValidateError>` enforcing unified `ExtSlice` for `StructNew`/`TupleNew`/`ArrayNew` and typed operand checks | A2 |
| **A4** | `crates/gift-ir/src/wire.rs` | Upgrade UPQ wire codec (v2) to serialize/deserialize `TypeTable`, `rodata`, `rodata_syms`, `vwt_table`, `pwt_table` | A2 |
| **A5** | `crates/gift-syntax/src/{cst,parser}.rs` | Add `SyntaxKind::{FloatLit, ArrayType, RefSliceType, PackedClause}`; update `parse_type_expr` for `[T; N]` and `&[T]`/`&[mut T]`, and `parse_type_decl` for `by Packed(U*)` | None |
| **A6** | `crates/gift-syntax/src/hir.rs` *(new)* & `lower.rs` | Split lowering: `lower_cst_to_hir(&SyntaxNode) -> Result<HirModule, Vec<Diagnostic>>` preserving generics, `SumBody`, `MatchExpr`, `FloatLit`, `StringLit`; add `lower_monomorphized_hir_to_upq(hir: &MonoHirModule) -> UpqModule` emitting all 101 opcodes; delete `extract_type_name` erasure and `fc * 8` hardcoding | A2, A5 |

### Phase B: Bidirectional Inference, Monomorphization & Exhaustiveness (`gift-typeck`)

| Task | Target File | Exact Structs / Function Signatures | Preconditions |
| :--- | :--- | :--- | :--- |
| **B1** | `crates/gift-typeck/src/jpi5.rs` | Extend `Ty` with `Int(IntWidth, bool)`, `Float(FloatWidth)`, `Array(Box<Ty>, ConstExpr)`, `Slice(Box<Ty>, bool)`, `Vec(Box<Ty>)`, `Ptr(Box<Ty>, bool)`, `Packed(Box<Ty>, Vec<BitFieldTy>)`, `DynPort(String)`, `ConstVar(u32)`; update `unify`, `occurs`, `infer_caps`, `canonicalize` | A1 |
| **B2** | `crates/gift-typeck/src/hir_check.rs` *(new)* | `pub fn check_hir_module(hir: &HirModule) -> Result<TypedHirModule, Vec<Diagnostic>>` wiring `Jpi5Solver` + `exhaustiveness::check_match_exhaustiveness` + bitfield width & `Secret` lattice checks | A6, B1 |
| **B3** | `crates/gift-typeck/src/monomorphize.rs` *(new)* | `pub fn monomorphize(typed: &TypedHirModule) -> Result<MonoHirModule, Vec<Diagnostic>>` enforcing `DEFAULT_MAX_POLY_REC_DEPTH = 16`, `ShapeKey` deduplication, and `VwtEntry`/`PwtEntry` generation | B2 |
| **B4** | `crates/gift-typeck/src/driver.rs` | Upgrade `check_upq_module(module: &UpqModule)` to invoke `arena.validate_typed(module)` and enforce `ZERO-PAD-INVARIANT`, `Secret` non-copy/branch-freedom, and Zone A `forbid_cow_clone` | A3, B3 |

### Phase C: `UpqVm` Multi-Type & Perceus Runtime (`gift-runtime`)

| Task | Target File | Exact Structs / Function Signatures | Preconditions |
| :--- | :--- | :--- | :--- |
| **C1** | `crates/gift-runtime/src/arena.rs` | Add `PerceusHeader` and `GenerationalArena::{alloc_perceus, read_header, write_header, realloc_in_place, read_bytes, write_bytes}` | A1 |
| **C2** | `crates/gift-runtime/src/vm.rs` | Introduce `VmPtr`, `VmVal`, `SmallBytes`, `frame_stack: Vec<u8>`; delete `aggregates` and `BTreeMap` slots; implement all missing opcodes (float + totalOrder `FCmp`, casts, `Enum*`, `Array*`/`Slice*`, `ConstSym`, `FieldAddr`/`IndexAddr`, Perceus 6 ops, `CallIndirect`/`Closure*`, `packed` bitfields); keep `VmRunResult::exit_val: VmVal` + `exit_i64()` compatibility helper | A2, C1 |
| **C3** | `crates/gift-runtime/src/c_abi.rs` & `crates/gift-ffi-bridge/` | Export the 10 `extern "C"` runtime symbols (`__gift_rt_alloc`..`__gift_print_str`) behind [`RFC-003`](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md)'s FFI firewall | C1 |

### Phase D: Cranelift Multi-Type ABI & 30.3K LOC Pruning (`gift-codegen`)

| Task | Target File | Exact Structs / Function Signatures | Preconditions |
| :--- | :--- | :--- | :--- |
| **D1** | `crates/gift-codegen/src/` & `Cargo.toml` | Delete 13 hand-written native backend files (19,415 LOC); move 6 synthesizers (10,904 LOC) to `legacy/`; enable `cranelift-cross` (`x86`, `arm64`, `riscv64`) and `object` (`elf`, `macho`, `pe`); simplify `lanes.rs` to `CraneliftNative` + `Wasm32` | None |
| **D2** | `crates/gift-codegen/src/abi_gfabi1.rs` | Align `compute_struct_layout`, `outcome4_canonical_layout`, and `build_vwt` with `TypeTable`; add `pub fn classify_clif_abi(ty: &IrTypeDef) -> ClifAbiRepr` | A1, D1 |
| **D3** | `crates/gift-codegen/src/cranelift_backend.rs` | Delete `__gift_agg_arena`; rewrite `build_signature` and `NodeValueMap` for multi-type scalars, fat-pointer pairs, and `sret`; emit `.rodata`, `StackSlot`, typed `Load`/`Store`, casts, `ConstFloat`/canonical NaN/`emit_f64_total_key`, `Enum*`, `Slice*`/`Array*`, `packed` bitfields, and Perceus inline fast paths + `__gift_rt_*` calls | A2, C3, D2 |
| **D4** | `crates/gift-codegen/src/wasm_emit.rs` | Upgrade Wasm emission to multi-type `TypeTable` layouts + bounded memory and checked overflow arithmetic (coordinated with [`RFC-003`](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) SEC-10) | A2, D1 |

### Phase E: Standard Library Generic Rewrite (`std/`)

| Task | Target Modules | Normative Rewrite Scope | Preconditions |
| :--- | :--- | :--- | :--- |
| **E1** | `std/core/{option,result,outcome4,slice,str,bytes,num,cmp,iter,core}.gift`, `std/data/{vec,map,set,ring,queue}.gift` (14 modules) | Replace all `I64` stubs with real generics (`Option<T>`, `Result<T, E>`, `Outcome4<T, E>`, `Slice<T>`/`&[U8]`, UTF-8 `Str`, Perceus `Vec<T>`, total-order `F64`, narrow ints `I8..U128`) | A6, B3, C2, D3 |
| **E2** | Remaining 44 modules across `std/core/`, `std/data/`, `std/dist/`, `std/sys/` | Rewrite all remaining `I64` placeholder structs onto `Vec<T>`, `&[U8]`, `Str`, `Option<T>`, `Result<T, E>`, `Outcome4<T, E>`, `[U8; N]`, and `packed` bitfields | E1 |

## 4. Acceptance Criteria & Differential Test Matrix

Every test case `T01..T10` MUST execute under **both** `UpqVm` and Cranelift-compiled native ELF64 linked against `gift-runtime`, asserting **100% bit-exact equivalence** on return values, stdout, arena live-slot counts, and trap codes.

| Test ID | Verification Dimension | Concrete Test Scenario | Mandatory Pass Gate |
| :--- | :--- | :--- | :--- |
| **T01** | Full-Width Integers & `GFABI1` Padding | `I8..U128` arithmetic, `SExt`/`ZExt`/`Trunc`, signed overflow traps, div-by-zero traps, struct `{a: U8, b: U32, c: U8}` | VM == Cranelift; offsets `(0, 4, 8)`, size `12B`, padding bytes `[1..4)` and `[9..12)` equal `0x00`. |
| **T02** | Total-Order `F64` & Canonical NaN | Sort/compare `-NaN`, `+NaN`, `-Inf`, `-1.0`, `-0.0`, `+0.0`, `+1.0`, `+Inf`; compute `0.0 / 0.0` | Bit-identical sort order and `0x7FF8_0000_0000_0000` NaN pattern across VM, x86-64, AArch64, and RV64. |
| **T03** | Monomorphization & Shape Sharing | `Option<I64>`, `Option<&[U8]>` (niche 16B), `Result<Str, U32>`, `Outcome4<Vec<U8>, U32>` (24B), nested `map<T, U>` | `ShapeKey` deduplication confirmed in symbol table; `size_of::<Option<&[U8]>>() == 16` under `InternalOpt`. |
| **T04** | Poly-Recursion & Exhaustiveness Negative Tests | (a) `fn bad<T>(x: T) { bad((x, x)) }` (depth > 16); (b) `match opt { Some(x) => x }` missing `None` | (a) Fails with `E-TYP-POLY-RECURSION`; (b) Maranget fails with counterexample `None`. |
| **T05** | `Vec<T>` & Perceus In-Place Reuse | 100,000 `push` ops on `Vec<U64>` (`> 800 KiB`); `rc == 1` `map_inplace`; `rc == 2` write in Zone B vs Zone A | Zero crash, `arena.stats().live_slots == 0`; `rc == 1` `map_inplace` delta allocations `== 0`; Zone A shared write traps with `TRAP_ZONE_A_COW_FORBIDDEN`. |
| **T06** | `Slice<T>` / `&[U8]` & UTF-8 `Str` | Multi-byte UTF-8 (ASCII + CJK + Emoji) slicing; reject lone continuation `0x80`, overlong `0xC0 0xAF`, surrogate `0xED 0xA0 0x80`; OOB slice index | Invalid UTF-8 returns `Err(Utf8Err)`; OOB index traps with `TRAP_OOB` in both VM and native. |
| **T07** | Fixed Arrays `[T; N]` & `sret` | Stack `[U8; 64]` and `[F64; 16]` construction, pass/return via `sret`, coercion to `&[U8]` | Heap allocation count `== 0`; bit-exact round-trip with no stack corruption. |
| **T08** | `packed` Bitfields | 32-bit header `{ flag: Bool, ver: U4, delta: I5, len: U16 }` read/write | `size_of == 4`; signed `I5` `0b11111` sign-extends to `-1i8`; field writes do not clobber adjacent bits. |
| **T09** | Dynamic `VWT_v1`/`PWT_v1` Dispatch | `DynPort` calls over 3 concrete types (ZST, 8B scalar, 32B aggregate) + `Secret<T>` drop | Zero monomorphization explosion; exact drop dispatch; `secret_zeroizations >= 1`. |
| **T10** | Concurrency & 1 MiB Stress | 4 threads concurrently allocating/freeing `> 256 KiB` each via Cranelift native code | Zero data races (TSan clean), zero 64 KiB cap failure, `live_slots == 0` at exit. |
| **T11** | Post-Pruning Build & Hygiene Gate | Workspace check after deleting 19.4K LOC & moving 10.9K LOC | `cargo fmt --all -- --check`, `cargo clippy --workspace -- -D warnings`, `cargo test --workspace` all exit 0; `crates/gift-codegen/src/` `<= 6,500 LOC`. |

## 5. Cross-Domain Industrial Unlocks (MECE Alignment with RFC-004 & RFC-005)

Escaping the `I64`-only scalar universe is the exact compiler prerequisite for [`RFC-004`](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)'s ten-industry library closure (`+0` new global keywords, `+0` Wall 2 TCB SLOC) while maintaining strict adherence to [`RFC-005`](RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)'s closed `GiftTy` universe, `CapVec5` capability vector, `Linear` vs. `Affine` `MultGrade` separation, and four-tag `ZoneTag` lattice:

| Unlocked Industrial Domain | RFC-001 Type & Backend Enablers | Concrete Domain Capabilities Unlocked (`+0` Keywords) | Normative Anchor |
| :--- | :--- | :--- | :--- |
| **`D01` Finance, Payments & Clearing** | Native `TY_I128`/`TY_U128` (`Scalar(I128)`), monomorphized `Outcome4<T, E>`, `GFABI1` zero-padded structs | Wide-mantissa fixed-point decimals (`Dec128`), regulatory `RoundingMode` arithmetic, sub-cent dust conservation, and bitemporal `I128` minor-unit journals without `I64` overflow | [`D01`](../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md) · [`RFC-004`](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) |
| **`D06` Scientific Computing & AI/ML Tensors** | Const-generic `[T; N]` stack tiles, monomorphized generics, canonical-NaN & branchless total-order `F32`/`F64` | Compile-time shape-typed `Tensor<T, Shape>` and `TensorView<T, R>` kernels with deterministic IEEE-754 ordering across `UpqVm`, x86-64, AArch64, and RV64 | [`D06`](../domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md) · [`RFC-004`](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) |
| **`D07` Game Engines, Simulation & Audio/Video DSP** | Zero-alloc `[F32; N]`/`[F64; N]`, Perceus `rc == 1` in-place reuse (`forbid_cow_clone`), Cranelift native SIMD lowering | Hard-real-time audio/video DSP pipelines, lockstep ECS ticks, and deterministic rollback frames free of hidden heap copies | [`D07`](../domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md) · [`RFC-004`](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) |
| **`D09` Telecom, 5G/NFV, Networking & Storage Engines** | Narrow `U8`/`U16`/`U32` scalars, zero-copy `&[U8]` slices, `packed` bitfields (`by Packed(U*)`), `sret` aggregates | Line-rate L2–L7 packet frame parsers, bit-exact protocol headers, and 4096-byte aligned `PageLease4096` DMA storage engines | [`D09`](../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md) · [`RFC-004`](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) |

All `IrTypeKind` additions in Section 2.1 MUST remain strictly within [`RFC-005`](RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) Pillar 2 (`GiftTy` closure) and MUST NOT leak un-monomorphized `PolyZone` nodes past Phase B (`B3`) or allow `Secret<T>` payloads to derive raw `Codec` or cross `GFABI1` boundaries.

## 6. Non-Goals & Migration Guardrails

- **Non-Goals**: GPU SPIR-V codegen, persisted CPS emission, and polyglot bindgen are explicitly deferred out of the default workspace (`legacy/experimental_codegen/`) until Phase E passes `T01..T11`.
- **Wall 2 Isolation**: `TypeTable` and `VwtV1`/`PwtHeaderV1` remain strictly in Wall 1 (`gift-ir`, `gift-typeck`, `gift-runtime`, `gift-codegen`). Wall 2 TCB crates MUST NOT import `cranelift`, `object`, or `std`.
