> **语言**: [English](../../../../rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) | **简体中文**

# RFC-001：跳出 `I64` 标量宇宙与原生代码生成后端收敛

- **RFC 编号**：RFC-001
- **状态**：实施前规范（Normative Pre-Implementation Specification）
- **基线提交**：`da24c036`
- **目标 Crate 与目录树**：`crates/gift-syntax/`、`crates/gift-ir/`、`crates/gift-typeck/`、`crates/gift-runtime/`、`crates/gift-codegen/`、`std/`
- **跨 RFC 依赖**：
  - [`RFC-002`](RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md)（`gift-ir` 中的类型化契约降级 `TypedContractDef` 与 `VcExprArena`）
  - [`RFC-003`](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md)（`crates/gift-ffi-bridge` 中的 `extern "C"` 运行时 ABI 防火墙、`SecretArena` 易失清零，以及有界 Wasm 内存与受检算术）
  - [`RFC-004`](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)（由多类型 MIR 与泛型解锁的十大行业域 `D01`–`D10` 零关键词工业闭环及 Tier-1 库扩展）
  - [`RFC-005`](RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)（管辖 `GiftTy` 闭包、`CapVec5`、`Linear` 与 `Affine` `MultGrade` 分离以及三区制（Zone A / B / C）选择性控制的双轴 MECE 概念边界宪章）
- **规范性用语**：本文档中的关键词 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHALL NOT`、`SHOULD`、`SHOULD NOT`、`RECOMMENDED`、`MAY` 与 `OPTIONAL` 均按 RFC 2119 解释。

## 1. 执行摘要与取证问题陈述

在基线 `da24c036` 跨越前端解析、IR、类型检查、VM 执行、原生代码生成与标准库的 `101,997 LOC` 中，唯一端到端可执行的值表示是扁平的 64 位有符号整数（`I64`），辅以编码为 `0/1` 的 `Bool` 与仅含 `I64` 的扁平结构体。与此同时，`crates/gift-codegen/` 包含 `35,685 src LOC`（含测试共 `38,669 LOC`），其中 `19,415 LOC` 是未经验证的手写汇编器、目标文件发射器与寄存器分配器，在单元测试之外**零外部调用方**，重复造轮子覆盖了已集成的工业级 `cranelift-*` 与 `object` crate。

### 1.1 六层取证根因清单

| 层级 | 目录 | 文件数 / LOC | 已核实缺陷与精确代码锚点 |
| :--- | :--- | ---: | :--- |
| **L1：语法与降级** | `crates/gift-syntax/` | 13 / 12,748 | `parser.rs:1427-1431` 缺少定长数组 `[T; N]`；`parser.rs:1456` 拒绝借用切片 `&[T]`；`parser.rs:1069-1085, 1141-1153` 缺少 `packed` 位域子句；`cst.rs:64-70` 尽管存在 `TokenKind::FloatLit` 却遗漏了 `SyntaxKind::FloatLit`。在 `lower.rs`（2,615 LOC）中：`extract_type_name`（`L356-369`）丢弃 `TypeArgList`；`register_type_decl`（`L656-710`）忽略 `TypeParamList`，将结构体布局硬编码为 `fc * 8` 字节 / 对齐 8 / `is_copy = true`（`L682`），并将 `SumBody` 硬编码为 `(16, 8)` 或 `(4, 4)` 而无变体载荷类型（`L686-703`）；`resolve_type_node`（`L522-531`）为 `U8`、`I32`、`F32` 与类型变量伪造 8 字节不透明类型；`StringLit`（`L1242`）在没有 `.rodata` 池的情况下降级为源码字节偏移。零发射 `EnumNew`、`EnumTag`、`EnumPayload`、`Alloc`、`Dup`、`Drop`、`DropReuse`、`ReuseConstruct`、`CowCheck`、`MemCopy`、`FieldAddr`、`IndexAddr`、`SliceNew`、`SliceSet`、`SExt`、`ZExt`、`Trunc`、`BitCast`、`IntToFloat`、`FloatToInt` 或 `Vec*`。 |
| **L2：IR** | `crates/gift-ir/` | 26 / 25,919 | `module.rs:11-16` 仅定义 6 个原始 `TypeId`（`Unit`、`Bool`、`I64`、`U64`、`F64`、`Str`），遗漏 `I8..U32`、`I128`、`U128`、`F32`、`Never`、`Ptr`。`IrTypeInfo`（`module.rs:94-103`）缺少 `TypeKind`、枚举布局、位域布局、`rodata`、`vwt_table` 与 `pwt_table`。`CmpPred`（`module.rs:21-32`）仅有整数谓词 `0..=9`（无浮点或 IEEE-754 `totalOrder` 谓词）。`StructNew` 操作数编码在 `vm.rs:564-576`（读取 `[a, b, c]`）与 `cranelift_backend.rs:673-684`（跳过 `a`，读取 `[b, c]`）之间发生分歧。`repr_synth.rs`（761 LOC）与 `abi_gfabi1.rs`（196 LOC）处于断开孤岛状态。 |
| **L3：类型检查器** | `crates/gift-typeck/` | 10 / 7,973 | `jpi5.rs`（1,854 LOC）实现了 HM 合一、多态递归深度上界（`DEFAULT_MAX_POLY_REC_DEPTH = 16`）、`CapMask` 与 `MonoKey`/`ShapeKey`，但仅运行在与 CST/IR 断开的私有玩具 `jpi5::Expr` AST 上，且缺少窄整数、`F32`、`Array`、`Slice`、`Ref`、`PackedBitfield` 与 `ConstParam`。`driver.rs::check_upq_module`（1,202 LOC）仅运行擦除后的扁平 `TypeId == TypeId` 检查（`L351`）；`exhaustiveness.rs`（685 LOC）与 `decimal_unit.rs`（1,004 LOC）未接入主链路。 |
| **L4：VM 运行时** | `crates/gift-runtime/` | 16 / 10,233 | `vm.rs:464-465` 硬编码 `values: Vec<i64>` 与 `slots: BTreeMap<u32, i64>`。`ExecState`（`vm.rs:339-343`）使用 `aggregates: Vec<Vec<i64>>`（永不释放、无字节寻址、忽略 `arena.rs` 中的 `GenerationalArena`）。仅实现约 35/101 条操作码；浮点、类型转换、枚举、数组、切片、字符串、Perceus、闭包、效应与 SIMD 操作码均返回 `VmError::UnsupportedOp`。 |
| **L5：原生代码生成** | `crates/gift-codegen/` | 30 / 38,669 | `cranelift_backend.rs`（1,412 LOC）：`build_signature`（`L254-267`）与 `lower_function`（`L479-481`）硬编码 `types::I64`；`compile_module`（`L174-191`）分配了一个 64 KiB 静态、非原子、无越界检查的 BSS `__gift_agg_arena`（`L659-706`），超过 8,191 个字段即溢出且在并发下产生数据竞争；字段偏移硬编码为 `i * 8`（`L690, L701, L712`）；`StackSlot`（`L530-533`）发射 `iconst 0`；`Load`/`Store`（`L605-621`）退化为 SSA 变量移动；`SExt`/`ZExt`/`Trunc`/`BitCast`/`Dup`（`L606-614`）为空操作拷贝；`Drop`（`L527`）为空操作。此外，13 个手写原生后端文件（`19,415 LOC`）与 6 个过早合成器（`10,904 LOC`）外部调用方为 0。 |
| **L6：标准库** | `std/` | 60 / 6,459 | 58 个 `.gift` 文件包含 139 条 `type` 声明、552 条 `fn` 声明，以及 **0 条泛型声明**。核心容器均为硬编码的 `I64` 占位桩（`OptionI64`、`ResultI64`、含 `I64` 字段的 `Outcome4`、`SliceView`、`StrSlice`、`VecHeader`）。 |

## 2. 架构规范

### 2.1 规范类型代数（`crates/gift-ir/src/types.rs`）

`IrTypeInfo` SHALL 被替换为持有 `IrTypeDef` 条目的不可变、去重 `TypeTable`，作为跨越 `gift-ir`、`gift-typeck`、`gift-runtime` 与 `gift-codegen` 的单一事实源（SSOT）。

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

### 2.2 双模式泛型编译架构

编译管线 MUST 从 `CST -> erased UpqModule -> flat check` 重构为：

```text
CST (gift-syntax)
  -> HirModule (generics, SumBody, MatchExpr, FloatLit, StringLit preserved)
  -> JPI5 Bidirectional Inference + Constraint Solver + Maranget Exhaustiveness (gift-typeck)
  -> Monomorphizer + Shape Deduplicator + LayoutEngine (gift-typeck / gift-ir)
  -> Monomorphic UpqModule + rodata + VWT_v1 / PWT_v1 (gift-ir)
  -> UpqVm (gift-runtime) / Cranelift Native / Wasm32 (gift-codegen)
```

1. **模式 1 — 带形态共享的闭世界单态化（Closed-World Monomorphization with Shape Sharing）**：
   - 多态递归深度 MUST 受限于 `DEFAULT_MAX_POLY_REC_DEPTH = 16`；超过该深度 MUST 发射诊断 `E-TYP-POLY-RECURSION` 并使编译失败。
   - 每个具体实例化携带语义键 `MonoKey = (def_id, [TypeId; k], [ConstVal; m])`（修饰名为 `__gift_m_<blake3_16>`）与代码共享键 `ShapeKey = (def_id, [AbiShape; k], [ConstVal; m])`，其中 `AbiShape = (size, align, is_float, needs_drop, drop_fn_id, pwt_ids)`。具有相同 `ShapeKey` 的非析构/非算术函数（如 `vec_len`、`slice_split`）MUST 共享同一份机器码函数体。
   - 常量泛型长度（`[T; N]`）将 `N: u64` 折叠进 `IrTypeKind::Array { elem, len: N }`。
2. **模式 2 — 动态边界字典传递（`VWT_v1` 与 `PWT_v1`）**：
   - 跨越 `GFABI1` 动态库边界或 `DynPort` 存在分发（existential dispatch）的泛型函数，MUST 将不可变 `.rodata` 见证表作为尾部指针参数传递：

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

### 2.3 核心类型与容器的规范内存布局

| 类型 / 容器 | 布局（大小 / 对齐） | 规范性不变量 |
| :--- | :--- | :--- |
| **`Vec<T>`** | **24B / 对齐 8**：`{ ptr: *mut T (0..8), len: U64 (8..16), cap: U64 (16..24) }` | 空容器（`cap == 0`）使用非空对齐哨兵 `ptr = align(T)`，零堆分配。非空缓冲区在 `ptr - 16` 处放置 16B `PerceusHeader`。`rc == 1` 执行就地修改/复用；`rc > 1` 在 Zone B（常规应用托管区）触发 CoW，在 Zone A（硬实时/零分配核区）（`forbid_cow_clone`）失效封闭陷阱（`TRAP_ZONE_A_COW_FORBIDDEN`）。 |
| **`Slice<T>` / `&[u8]`** | **16B / 对齐 8**：`{ ptr: *const T (0..8), len: U64 (8..16) }` | 通过两个通用寄存器传递（x86-64 为 `rdi+rsi`/`rax+rdx`；AArch64 为 `x0+x1`）。`SliceGet`/`SliceSet` MUST 强制无符号 `idx < len` 边界检查，越界触发 `TRAP_OOB`。 |
| **`Option<T>`** | **`InternalOpt`**：当 `T` 存在空位（`Ptr`、`Slice`、`Str`、`Vec`、`Bool`）时空位压缩至 `size(T)`；**`GFABI1Stable`**：`{ tag: U8, pad, payload: T }` | 替代 `OptionI64`。`match` 在降级为 `EnumTag` + `Branch`/`Switch` + `EnumPayload` 前 MUST 通过 Maranget 穷尽性检查。 |
| **`Result<T, E>`** | `tag: U8`（`0=Ok, 1=Err`）+ 零填充 pad + `union { ok: T, err: E }` | 大小 `= align_up(align_up(1, max_align) + max(size(T), size(E)), max_align)`。填充字节 MUST 满足 `ZERO-PAD-INVARIANT`。 |
| **`Outcome4<T, E>`** | 载荷 `<= 16B` 时为 **24B / 对齐 8**：`{ tag: U8 (0), pad[7], payload[16] }`（`0=Ok, 1=Fail, 2=Cancel(U64), 3=Halt(U64)`）；载荷 `> 16B` 时扩展为 `align_up(8 + max_payload, max_align)` 并使用隐式 `sret` | 与 `abi_gfabi1.rs::outcome4_canonical_layout()` 逐位一致。 |
| **`Str`** | **16B / 对齐 8**：`{ ptr: *const U8 (0..8), len: U64 (8..16) }` | 构造时校验 UTF-8（`.rodata` 字面量、`from_utf8(&[u8]) -> Result<Str, Utf8Err>`）。`str_slice` MUST 校验 `is_char_boundary`（非 `0x80..=0xBF`）。 |
| **`F64`** | **8B / 对齐 8**（IEEE-754 binary64） | 所有算术运算在产生 NaN 时输出规范安静 NaN `0x7FF8_0000_0000_0000`。`FCmp(FTotalLt / FTotalEq)` MUST 使用无分支 IEEE-754 `totalOrder` 键 `let b = bitcast_i64(x); b ^ (((b >> 63) as u64 >> 1) as i64)`，在 x86-64、AArch64、RV64 与 UpqVm 确定性虚拟机上产生完全一致的序关系。 |
| **`[T; N]`** | 内联 `stride(T) * N` 字节，对齐 `align(T)` | 零堆分配（位于 `StackSlot` 或父结构体中）。通过 `SliceNew(addr, N)` 强转为 `Slice<T>`。 |
| **`packed` 位域** | 底层整数 `U8`/`U16`/`U32`/`U64`/`U128`（`sum(bits) <= 128`，LSB0 顺序，0 填充字节） | 读取降级为 `(word >> bit_offset) & mask`（有符号字段为算术符号扩展 `(word << (W - bit_offset - bit_width)) >> (W - bit_width)`）；写入降级为掩码清零 + 移位按位或。 |

### 2.4 冻结 16 字节 `UpqNode` 非破坏性升级契约

`size_of::<UpqNode>() == 16`（`#[repr(C, align(16))] { op: u8, meta: u8, flags: u16, a: u32, b: u32, c: u32 }`）与 101 条操作码表（`0x00..=0x64`）SHALL 保持不变。

1. **`UpqModule` 侧表（`crates/gift-ir/src/module.rs`）**：
   - 将 `types: Vec<IrTypeInfo>` 替换为 `pub type_table: TypeTable`。
   - 新增 `pub rodata: Vec<u8>`、`pub rodata_syms: Vec<RodataSym>`（`{ offset: u32, len: u32, align: u32, ty: TypeId }`）、`pub vwt_table: Vec<VwtEntry>`、`pub pwt_table: Vec<PwtEntry>`。
   - 扩展 `CmpPred`（`0..=15`）：保留 `0..=9`（`Eq..GeU`），新增 `10 = FOrdEq`、`11 = FOrdNe`、`12 = FOrdLt`、`13 = FOrdLe`、`14 = FTotalLt`、`15 = FTotalEq`。
   - 为 `BuiltinIntrinsic` 扩展 `PrintF64`、`PrintStr`、`Utf8Validate`、`VecGrow`。
2. **统一操作数编码（消除 VM 与 Cranelift 的分歧）**：
   `UpqFunctionArena::validate_typed(&self, module: &UpqModule)` MUST 强制以下规范编码：

| OpCode 族 | `OperandEnc` | `a` | `b` | `c` | `types[node]` |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `ConstFloat` | `Imm64` | `bits_lo` | `bits_hi` | `0` | `TY_F32` / `TY_F64` |
| `ConstSym` | `Inline3` | `rodata_sym_id` | `0` | `0` | `TY_STR` / `Slice<U8>` / `Array` |
| `SExt`/`ZExt`/`Trunc`/`BitCast`/`IntToFloat`/`FloatToInt` | `Inline3` | `src_node` | `0` | `0` | 目标 `TypeId` |
| `StackSlot` | `Inline3` | `target_type_id` | `count`（`>= 1`） | `0` | `Ptr { elem: target_type_id, mutable: true }` |
| `FieldAddr` | `Inline3` | `base_ptr_node` | `field_index` | `0` | `Ptr { elem: field_ty, .. }` |
| `IndexAddr` | `Inline3` | `base_ptr_or_slice` | `index_node` | `flags`（bit0=受检） | `Ptr { elem: elem_ty, .. }` |
| `Load` | `Inline3` | `addr_node` | `byte_offset` | `mem_flags` | 加载的 `TypeId` |
| `Store` | `Inline3` | `addr_node` | `val_node` | `byte_offset` | `TY_UNIT` |
| `StructNew` / `TupleNew` / `ArrayNew` | `ExtSlice`（强制） | `ext_off` | `ext_len` | `target_type_id` | `target_type_id` |
| `StructProj` / `TupleProj` | `Inline3` | `agg_node` | `field_index` | `0` | 字段 `TypeId` |
| `EnumNew` | `ExtSlice` 或 `Inline3` | `variant_idx` | `payload_node` / `ext_off` | `0` / `ext_len` | 枚举 `TypeId` |
| `EnumTag` / `EnumPayload` | `Inline3` | `enum_node` | `0` / `variant_idx` | `0` / `field_idx` | `tag_ty` / 载荷字段 `TypeId` |
| `SliceNew` / `SliceLen` / `SliceGet` / `SliceSet` | `Inline3` | `ptr` 或 `slice` | `len` 或 `idx` | `0` 或 `val` | `Slice`/`U64`/`elem`/`Unit` |
| `Alloc` / `Dup` / `Drop` / `DropReuse` / `CowCheck` | `Inline3` | `type_id` 或 `val` | `count` 或 `0` | `alloc_kind` 或 `0` | `Ptr`/`Vec`/`Unit`/`Bool` |
| `ReuseConstruct` / `CallIndirect` | `ExtSlice` | `token` / `callee` | `ext_off` | `ext_len` | 目标 / 返回 `TypeId` |
| `MemCopy` | `Inline3` | `dst_ptr` | `src_ptr` | `byte_len_node` | `TY_UNIT` |

### 2.5 `UpqVm` 多类型值模型与 Perceus 运行时 ABI（`crates/gift-runtime/src/vm.rs`、`arena.rs`）

`values: Vec<i64>`、`slots: BTreeMap<u32, i64>` 与 `ExecState::aggregates: Vec<Vec<i64>>` SHALL 删除并替换为：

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

- **按帧字节栈**：`frame_stack: Vec<u8>` 为 `StackSlot` 分配对齐字节区间；解引用已弹出的帧 ID MUST 触发 `VmError::UseAfterFree`。
- **Perceus 语义**：
  - `Alloc`：在 `GenerationalArena` 中分配 `16 + stride * count`，写入 `PerceusHeader { rc: 1, .. }`，返回 `VmPtr::Heap { handle, byte_offset: 16 }`。
  - `Dup`：若 `rc == u32::MAX` 则为空操作；若 `is_linear || is_secret` 则触发 `TRAP_LINEAR_DUP`；否则执行 `checked_add(1)`。
  - `Drop`：递减 `rc`；当 `rc == 1` 时递归析构字段/元素并调用 `arena.dealloc(handle)`（对 `AllocKind::Secret` 执行易失清零）。
  - `DropReuse`：若 `rc == 1`，析构子引用并返回 `VmPtr::Heap` 作为 `ReuseToken` 而不释放内存（`stats.perceus_in_place_reuses += 1`）；否则递减 `rc` 并返回 `VmPtr::Null`。
  - `ReuseConstruct`：若 `token != Null` 且目标尺寸适配则就地覆写；否则若 `sig.forbid_cow_clone` 成立则触发 `TRAP_ZONE_A_COW_FORBIDDEN`，否则回退至 `Alloc`。
  - `CowCheck`：返回 `VmVal::Bool(hdr.rc == 1)`。

### 2.6 Cranelift 多类型 ABI 与 BSS 消除（`crates/gift-codegen/src/cranelift_backend.rs`）

1. **多类型 `ClifAbiRepr` 降级**：

| `IrTypeKind` | `ClifAbiRepr` | 参数 / 返回值 ABI | 局部 SSA 表示 |
| :--- | :--- | :--- | :--- |
| `Unit` / `Never` / ZST | `ZeroSized` | 0 个 `AbiParam` | 无 |
| `Bool` / `I8` / `U8` | `Scalar(I8)` | `AbiParam::new(I8)`（`Uext`/`Sext`） | `Variable(I8)` |
| `I16` / `U16` | `Scalar(I16)` | `AbiParam::new(I16)` | `Variable(I16)` |
| `I32` / `U32` | `Scalar(I32)` | `AbiParam::new(I32)` | `Variable(I32)` |
| `I64` / `U64` / `Ptr` / `FnPtr` | `Scalar(I64)` | `AbiParam::new(I64)` | `Variable(I64)` |
| `I128` / `U128` | `Scalar(I128)` | `AbiParam::new(I128)` | `Variable(I128)` |
| `F32` / `F64` | `Scalar(F32/F64)` | `AbiParam::new(F32/F64)` | `Variable(F32/F64)` |
| `Slice<T>` / `Str` / `Closure` / `DynPort` | `Pair(I64, I64)` | 2 个 `AbiParam::new(I64)` | `(Variable(I64), Variable(I64))` |
| `Vec<T>`（24B） | `Triple(I64, I64, I64)` / `IndirectSret` | 内部 3 个 `I64`；跨 C-ABI 使用 `sret` | 3 个 `Variable` 或 `StackSlot(24)` |
| `PackedBitfield` | `Scalar(backing_ty)` | 单个整数寄存器 | `Variable(backing_ty)` |
| 聚合体 `<= 16B` | `Scalar` / `Pair` | 1–2 个寄存器 | 寄存器或 `StackSlot` |
| 聚合体 `> 16B`（含跨 C-ABI 的 24B `Outcome4`） | `IndirectSret { size, align }` | 指针参数 / 隐式第 0 参数 `sret: ptr_ty` | 调用方/局部 `StackSlot` |

2. **三层分配体系（删除 `__gift_agg_arena`）**：
   - 永久删除 `__gift_agg_arena`（`cranelift_backend.rs:174-191`）。
   - 局部非逃逸聚合体与 `StackSlot` MUST 使用 `builder.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, size, align_shift))`，并按 `GFABI1` 将所有 `zero_pad_ranges` 清零。
   - `module.rodata` MUST 发射为 `Linkage::Local, writable=false` 的 `DataId`；`ConstSym(sym_id)` 降级为 `(global_value(rodata) + sym.offset, iconst(I64, sym.len))`。
   - 逃逸堆 / `Vec<T>` / Perceus 慢路径 MUST 导入以下 `extern "C"` 符号（依据 [`RFC-003`](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) 经 `crates/gift-ffi-bridge` / `gift-runtime` 导出）：
     - `__gift_rt_alloc(size: u64, align: u64, type_id: u32, flags: u32) -> *mut u8`
     - `__gift_rt_realloc(ptr: *mut u8, old_size: u64, new_size: u64, align: u64) -> *mut u8`
     - `__gift_rt_free(ptr: *mut u8, size: u64, align: u64, flags: u32)`
     - `__gift_rt_dup(ptr: *mut u8)`（对 `rc != u32::MAX` 具备内联快路径）
     - `__gift_rt_drop(ptr: *mut u8, drop_fn: *const ())`（具备内联 `rc -= 1` 快路径）
     - `__gift_rt_drop_reuse(ptr: *mut u8, drop_fields_fn: *const ()) -> *mut u8`
     - `__gift_rt_trap(code: u32) -> !`
     - `__gift_utf8_validate(ptr: *const u8, len: u64) -> u8`、`__gift_print_f64(v: f64)`、`__gift_print_str(ptr: *const u8, len: u64)`
3. **无分支 `F64` 全序与规范 NaN**：
   - `emit_f64_total_key`：`bits = bitcast(I64, f); sign = sshr_imm(bits, 63); flip = ushr_imm(sign, 1); bxor(bits, flip)`，随后执行有符号 `icmp`。
   - 在 `FAdd`/`FSub`/`FMul`/`FDiv` 之后，发射 `fcmp(Unordered, res, res)` + `select` 以规范化为 `f64const(0x7FF8_0000_0000_0000)`。

### 2.7 后端收敛：裁减 30.3K LOC 未验证冗余代码生成

`crates/gift-codegen/src/` SHALL 从 `35,685 LOC` 缩减至 `~5,800 LOC`（`-83.7%`）：

| 处置方案 | 文件列表 | 当前 LOC | 规范性动作 |
| :--- | :--- | ---: | :--- |
| **永久删除（13 个文件）** | `x86_64.rs` (2,747)、`aarch64.rs` (3,167)、`riscv64.rs` (3,766)、`elf64.rs` (654)、`macho64.rs` (1,178)、`pe64.rs` (1,788)、`isel_sched.rs` (1,599)、`ssa_graph_color.rs` (1,592)、`regalloc.rs` (360)、`native_isa.rs` (273)、`backend_common.rs` (865)、`simd_native.rs` (658)、`pgo_bolt_layout.rs` (768) | **19,415** | 从仓库移除。替换为 `cranelift-*`（`x86`、`arm64`、`riscv64`、SIMD）+ `object`（`elf`、`macho`、`pe`）。同时消除 [`RFC-003`](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) 追踪的 `macho64.rs` 与 `pe64.rs` 安全负债。 |
| **移出工作区构建（6 个文件）** | `rust0_masterpiece.rs` (4,079)、`polyglot_bindgen.rs` (2,243)、`spirv_emit.rs` (1,659)、`persisted_cps_emit.rs` (1,238)、`arch_synth.rs` (1,058)、`sota_wheels_synth.rs` (627) | **10,904** | 迁移至 `legacy/experimental_codegen/` 并移出默认 Cargo 工作区成员，待核心类型化 IR 稳定后再行评估。 |
| **保留并升级（7 个文件）** | `cranelift_backend.rs` (1,412 -> ~2,600)、`abi_gfabi1.rs` (196 -> ~350)、`ct_closure.rs` (198)、`lanes.rs` (215 -> ~120)、`wasm_emit.rs` (2,444 -> 多类型 + 有界)、`rust_bindgen.rs` (871)、`lib.rs` (30) | **5,366**（目标 ~5,800） | 唯一活跃代码生成层。`lanes.rs` 收敛至 `CraneliftNative` 与 `Wasm32`。 |

## 3. 有序实施计划（精确签名与依赖 DAG）

执行严格按五阶段推进：`Phase A -> Phase B -> Phase C || Phase D -> Phase E`。

### Phase A：类型基座与语法完备性（`gift-ir`、`gift-syntax`）

| 任务 | 目标文件 | 精确结构体 / 函数签名 | 前置条件 |
| :--- | :--- | :--- | :--- |
| **A1** | `crates/gift-ir/src/types.rs` *（新增）* | `TY_UNIT..TY_STR`、`IntWidth`、`FloatWidth`、`LayoutPolicy`、`IrTypeKind`、`IrFieldLayout`、`BitFieldSpec`、`IrVariantLayout`、`NicheSpec`、`IrTypeDef`、`TypeTable::{intern, compute_struct_layout, compute_enum_layout, compute_packed_layout}` | 无 |
| **A2** | `crates/gift-ir/src/module.rs` | 将 `UpqModule::types` 替换为 `pub type_table: TypeTable`；新增 `rodata`、`rodata_syms`、`vwt_table`、`pwt_table`；扩展 `CmpPred`（`10..=15`）与 `BuiltinIntrinsic` | A1 |
| **A3** | `crates/gift-ir/src/upq.rs` | `pub fn UpqFunctionArena::validate_typed(&self, module: &UpqModule) -> Result<(), UpqValidateError>`，强制 `StructNew`/`TupleNew`/`ArrayNew` 的统一 `ExtSlice` 与类型化操作数检查 | A2 |
| **A4** | `crates/gift-ir/src/wire.rs` | 升级 UPQ 线缆编解码器（v2），序列化/反序列化 `TypeTable`、`rodata`、`rodata_syms`、`vwt_table`、`pwt_table` | A2 |
| **A5** | `crates/gift-syntax/src/{cst,parser}.rs` | 新增 `SyntaxKind::{FloatLit, ArrayType, RefSliceType, PackedClause}`；更新 `parse_type_expr` 支持 `[T; N]` 与 `&[T]`/`&[mut T]`，更新 `parse_type_decl` 支持 `by Packed(U*)` | 无 |
| **A6** | `crates/gift-syntax/src/hir.rs` *（新增）* 与 `lower.rs` | 拆分降级：`lower_cst_to_hir(&SyntaxNode) -> Result<HirModule, Vec<Diagnostic>>` 保留泛型、`SumBody`、`MatchExpr`、`FloatLit`、`StringLit`；新增 `lower_monomorphized_hir_to_upq(hir: &MonoHirModule) -> UpqModule` 发射全部 101 条操作码；删除 `extract_type_name` 擦除与 `fc * 8` 硬编码 | A2、A5 |

### Phase B：双向推导、单态化与穷尽性检查（`gift-typeck`）

| 任务 | 目标文件 | 精确结构体 / 函数签名 | 前置条件 |
| :--- | :--- | :--- | :--- |
| **B1** | `crates/gift-typeck/src/jpi5.rs` | 为 `Ty` 扩展 `Int(IntWidth, bool)`、`Float(FloatWidth)`、`Array(Box<Ty>, ConstExpr)`、`Slice(Box<Ty>, bool)`、`Vec(Box<Ty>)`、`Ptr(Box<Ty>, bool)`、`Packed(Box<Ty>, Vec<BitFieldTy>)`、`DynPort(String)`、`ConstVar(u32)`；更新 `unify`、`occurs`、`infer_caps`、`canonicalize` | A1 |
| **B2** | `crates/gift-typeck/src/hir_check.rs` *（新增）* | `pub fn check_hir_module(hir: &HirModule) -> Result<TypedHirModule, Vec<Diagnostic>>`，接入 `Jpi5Solver` + `exhaustiveness::check_match_exhaustiveness` + 位域宽度与 `Secret` 格检查 | A6、B1 |
| **B3** | `crates/gift-typeck/src/monomorphize.rs` *（新增）* | `pub fn monomorphize(typed: &TypedHirModule) -> Result<MonoHirModule, Vec<Diagnostic>>`，强制 `DEFAULT_MAX_POLY_REC_DEPTH = 16`、`ShapeKey` 去重与 `VwtEntry`/`PwtEntry` 生成 | B2 |
| **B4** | `crates/gift-typeck/src/driver.rs` | 升级 `check_upq_module(module: &UpqModule)`，调用 `arena.validate_typed(module)` 并强制 `ZERO-PAD-INVARIANT`、`Secret` 不可拷贝/无分支及 Zone A `forbid_cow_clone` | A3、B3 |

### Phase C：`UpqVm` 多类型与 Perceus 运行时（`gift-runtime`）

| 任务 | 目标文件 | 精确结构体 / 函数签名 | 前置条件 |
| :--- | :--- | :--- | :--- |
| **C1** | `crates/gift-runtime/src/arena.rs` | 新增 `PerceusHeader` 与 `GenerationalArena::{alloc_perceus, read_header, write_header, realloc_in_place, read_bytes, write_bytes}` | A1 |
| **C2** | `crates/gift-runtime/src/vm.rs` | 引入 `VmPtr`、`VmVal`、`SmallBytes`、`frame_stack: Vec<u8>`；删除 `aggregates` 与 `BTreeMap` 槽位；实现全部缺失操作码（浮点 + totalOrder `FCmp`、类型转换、`Enum*`、`Array*`/`Slice*`、`ConstSym`、`FieldAddr`/`IndexAddr`、Perceus 6 操作码、`CallIndirect`/`Closure*`、`packed` 位域）；保留 `VmRunResult::exit_val: VmVal` + `exit_i64()` 兼容辅助函数 | A2、C1 |
| **C3** | `crates/gift-runtime/src/c_abi.rs` 与 `crates/gift-ffi-bridge/` | 在 [`RFC-003`](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) 的 FFI 防火墙之后导出 10 个 `extern "C"` 运行时符号（`__gift_rt_alloc`..`__gift_print_str`） | C1 |

### Phase D：Cranelift 多类型 ABI 与 30.3K LOC 裁减（`gift-codegen`）

| 任务 | 目标文件 | 精确结构体 / 函数签名 | 前置条件 |
| :--- | :--- | :--- | :--- |
| **D1** | `crates/gift-codegen/src/` 与 `Cargo.toml` | 删除 13 个手写原生后端文件（19,415 LOC）；将 6 个合成器（10,904 LOC）移至 `legacy/`；启用 `cranelift-cross`（`x86`、`arm64`、`riscv64`）与 `object`（`elf`、`macho`、`pe`）；将 `lanes.rs` 简化为 `CraneliftNative` + `Wasm32` | 无 |
| **D2** | `crates/gift-codegen/src/abi_gfabi1.rs` | 使 `compute_struct_layout`、`outcome4_canonical_layout` 与 `build_vwt` 与 `TypeTable` 对齐；新增 `pub fn classify_clif_abi(ty: &IrTypeDef) -> ClifAbiRepr` | A1、D1 |
| **D3** | `crates/gift-codegen/src/cranelift_backend.rs` | 删除 `__gift_agg_arena`；重写 `build_signature` 与 `NodeValueMap` 以支持多类型标量、胖指针二元组与 `sret`；发射 `.rodata`、`StackSlot`、类型化 `Load`/`Store`、类型转换、`ConstFloat`/规范 NaN/`emit_f64_total_key`、`Enum*`、`Slice*`/`Array*`、`packed` 位域，以及 Perceus 内联快路径 + `__gift_rt_*` 调用 | A2、C3、D2 |
| **D4** | `crates/gift-codegen/src/wasm_emit.rs` | 将 Wasm 发射升级为多类型 `TypeTable` 布局 + 有界内存与受检溢出算术（与 [`RFC-003`](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) SEC-10 协同） | A2、D1 |

### Phase E：标准库泛型重写（`std/`）

| 任务 | 目标模块 | 规范性重写范围 | 前置条件 |
| :--- | :--- | :--- | :--- |
| **E1** | `std/core/{option,result,outcome4,slice,str,bytes,num,cmp,iter,core}.gift`、`std/data/{vec,map,set,ring,queue}.gift`（14 个模块） | 将所有 `I64` 占位桩替换为真实泛型（`Option<T>`、`Result<T, E>`、`Outcome4<T, E>`、`Slice<T>`/`&[U8]`、UTF-8 `Str`、Perceus `Vec<T>`、全序 `F64`、窄整数 `I8..U128`） | A6、B3、C2、D3 |
| **E2** | `std/core/`、`std/data/`、`std/dist/`、`std/sys/` 中剩余 44 个模块 | 将所有剩余 `I64` 占位结构体迁移至 `Vec<T>`、`&[U8]`、`Str`、`Option<T>`、`Result<T, E>`、`Outcome4<T, E>`、`[U8; N]` 与 `packed` 位域 | E1 |

## 4. 验收标准与差分测试矩阵

每个测试用例 `T01..T10` MUST **同时**在 UpqVm 确定性虚拟机与链接 `gift-runtime` 的 Cranelift 编译原生 ELF64 下运行，断言返回值、stdout、arena 存活槽位计数与陷阱码 **100% 逐位等价**。

| 测试 ID | 验证维度 | 具体测试场景 | 强制通过门禁 |
| :--- | :--- | :--- | :--- |
| **T01** | 全宽整数与 `GFABI1` 填充 | `I8..U128` 算术、`SExt`/`ZExt`/`Trunc`、有符号溢出陷阱、除零陷阱、结构体 `{a: U8, b: U32, c: U8}` | VM == Cranelift；偏移 `(0, 4, 8)`、大小 `12B`，填充字节 `[1..4)` 与 `[9..12)` 等于 `0x00`。 |
| **T02** | 全序 `F64` 与规范 NaN | 排序/比较 `-NaN`、`+NaN`、`-Inf`、`-1.0`、`-0.0`、`+0.0`、`+1.0`、`+Inf`；计算 `0.0 / 0.0` | 在 VM、x86-64、AArch64 与 RV64 上排序顺序与 `0x7FF8_0000_0000_0000` NaN 位模式逐位一致。 |
| **T03** | 单态化与形态共享 | `Option<I64>`、`Option<&[U8]>`（空位 16B）、`Result<Str, U32>`、`Outcome4<Vec<U8>, U32>`（24B）、嵌套 `map<T, U>` | 符号表中确认 `ShapeKey` 去重；`InternalOpt` 下 `size_of::<Option<&[U8]>>() == 16`。 |
| **T04** | 多态递归与穷尽性负例测试 | (a) `fn bad<T>(x: T) { bad((x, x)) }`（深度 > 16）；(b) `match opt { Some(x) => x }` 缺少 `None` | (a) 以 `E-TYP-POLY-RECURSION` 失败；(b) Maranget 以反例 `None` 失败。 |
| **T05** | `Vec<T>` 与 Perceus 就地复用 | 对 `Vec<U64>` 执行 100,000 次 `push`（`> 800 KiB`）；`rc == 1` 的 `map_inplace`；Zone B 与 Zone A 中的 `rc == 2` 写入 | 零崩溃、`arena.stats().live_slots == 0`；`rc == 1` 的 `map_inplace` 增量分配 `== 0`；Zone A 共享写入触发 `TRAP_ZONE_A_COW_FORBIDDEN`。 |
| **T06** | `Slice<T>` / `&[U8]` 与 UTF-8 `Str` | 多字节 UTF-8（ASCII + CJK + Emoji）切片；拒绝孤立续字节 `0x80`、过长编码 `0xC0 0xAF`、代理项 `0xED 0xA0 0x80`；越界切片索引 | 非法 UTF-8 返回 `Err(Utf8Err)`；越界索引在 VM 与原生侧均触发 `TRAP_OOB`。 |
| **T07** | 定长数组 `[T; N]` 与 `sret` | 栈上 `[U8; 64]` 与 `[F64; 16]` 构造、经 `sret` 传参/返回、强转为 `&[U8]` | 堆分配次数 `== 0`；往返逐位一致且无栈破坏。 |
| **T08** | `packed` 位域 | 32 位头部 `{ flag: Bool, ver: U4, delta: I5, len: U16 }` 读写 | `size_of == 4`；有符号 `I5` `0b11111` 符号扩展为 `-1i8`；字段写入不破坏相邻位。 |
| **T09** | 动态 `VWT_v1`/`PWT_v1` 分发 | 跨 3 种具体类型（ZST、8B 标量、32B 聚合体）的 `DynPort` 调用 + `Secret<T>` 析构 | 零单态化爆炸；精确析构分发；`secret_zeroizations >= 1`。 |
| **T10** | 并发与 1 MiB 压力测试 | 4 个线程并发经 Cranelift 原生代码各分配/释放 `> 256 KiB` | 零数据竞争（TSan 通过）、无 64 KiB 上限故障、退出时 `live_slots == 0`。 |
| **T11** | 裁减后构建与卫生门禁 | 删除 19.4K LOC 并迁移 10.9K LOC 后的工作区检查 | `cargo fmt --all -- --check`、`cargo clippy --workspace -- -D warnings`、`cargo test --workspace` 均退出码 0；`crates/gift-codegen/src/` `<= 6,500 LOC`。 |

## 5. 跨行业工业能力解锁（与 RFC-004 及 RFC-005 的 MECE 对齐）

跳出仅限 `I64` 的标量宇宙，是 [`RFC-004`](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) 十大行业库闭环（`+0` 新全局关键词、`+0` Wall 2 TCB SLOC）的精确编译器前置条件，同时严格遵守 [`RFC-005`](RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) 的封闭 `GiftTy` 宇宙、`CapVec5` 能力向量、`Linear` 与 `Affine` `MultGrade` 分离以及四标签 `ZoneTag` 格：

| 解锁行业域 | RFC-001 类型与后端使能项 | 解锁的具体领域能力（`+0` 关键词） | 规范锚点 |
| :--- | :--- | :--- | :--- |
| **`D01` 金融、支付与清算** | 原生 `TY_I128`/`TY_U128`（`Scalar(I128)`）、单态化 `Outcome4<T, E>`、`GFABI1` 零填充结构体 | 宽尾数定点数（`Dec128`）、监管 `RoundingMode` 算术、亚分尘埃守恒，以及无 `I64` 溢出的双时态 `I128` 最小货币单位账本 | [`D01`](../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md) · [`RFC-004`](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) |
| **`D06` 科学计算与 AI/ML 张量** | 常量泛型 `[T; N]` 栈分块、单态化泛型、规范 NaN 与无分支全序 `F32`/`F64` | 编译期形状类型化的 `Tensor<T, Shape>` 与 `TensorView<T, R>` 算子核，在 `UpqVm`、x86-64、AArch64 与 RV64 上具有确定性 IEEE-754 序关系 | [`D06`](../domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md) · [`RFC-004`](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) |
| **`D07` 游戏引擎、仿真与音视频 DSP** | 零分配 `[F32; N]`/`[F64; N]`、Perceus `rc == 1` 就地复用（`forbid_cow_clone`）、Cranelift 原生 SIMD 降级 | 无隐式堆拷贝的硬实时音视频 DSP 管线、锁步 ECS 帧步进与确定性回滚帧 | [`D07`](../domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md) · [`RFC-004`](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) |
| **`D09` 电信、5G/NFV、网络与存储引擎** | 窄整数 `U8`/`U16`/`U32` 标量、零拷贝 `&[U8]` 切片、`packed` 位域（`by Packed(U*)`）、`sret` 聚合体 | 线速 L2–L7 报文帧解析器、逐位精确协议头与 4096 字节对齐的 `PageLease4096` DMA 存储引擎 | [`D09`](../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md) · [`RFC-004`](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) |

第 2.1 节中的所有 `IrTypeKind` 扩充 MUST 严格保持在 [`RFC-005`](RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) 支柱 2（`GiftTy` 闭包）之内，且 MUST NOT 将未单态化的 `PolyZone` 节点泄漏到 Phase B（`B3`）之后，也 MUST NOT 允许 `Secret<T>` 载荷派生原始 `Codec` 或跨越 `GFABI1` 边界。

## 6. 非目标与迁移护栏

- **非目标**：GPU SPIR-V 代码生成、持久化 CPS 发射与多语言绑定生成明确延后至默认工作区之外（`legacy/experimental_codegen/`），直至 Phase E 通过 `T01..T11`。
- **Wall 2 隔离**：`TypeTable` 与 `VwtV1`/`PwtHeaderV1` 严格停留在 Wall 1（`gift-ir`、`gift-typeck`、`gift-runtime`、`gift-codegen`）。Wall 2 独立可信计算基（TCB）crate MUST NOT 导入 `cranelift`、`object` 或 `std`。
