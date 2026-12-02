> **语言**: [English](../../../../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 04 · GPQ-SSA 16 字节内核 IR 与三大融合引擎算法规范

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-04` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative` |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 范围与四项架构不变量

本规范定义 Gift Core v1.0 唯一核心中间表示 **`GPQ-SSA`** 的 16 字节 `UpqNode` 物理契约、101 槽操作码正交语义分区、冷热分离 9 侧表 SoA 矩阵、三大不可约融合引擎（`WeightedEGraph`、Single-Spine `GPQ-SSA`、`CausalFrame-M64`）、三阶段确定性优化管线顺序、34 项核心算法参数化完备性账本，以及全链路确定性 `Op-Count`/`rlimit` 预算与单态化防爆契约。

1. **单脊柱零拷贝**：优化、支配分析、借用检查、Perceus 复用与寄存器着色 `MUST` 在同一 16B `UpqNode` 数组脊柱上原地协同演进。
2. **冷热物理隔离**：350 节点典型函数热工作集 `MUST` 严格低于 48 KiB L1d 容量（含 `ext_operands` 实算 `< 16 KiB`）。
3. **跨机位级确定性**：相同输入与 `opt_profile` 在任意宿主机与并发调度下 `MUST` 产出逐 bit 一致的 IR 与目标码。
4. **可观测性对称**：所有自动复用命中、`CowFallback`、单态化形态共享与 `rlimit` 截断均 `MUST` 经 `GFTSPAN1` 确定性投影。

## 2. `GPQ-SSA` 16 字节 `UpqNode` 128-bit 逐 bit 冻结物理契约

### 2.1 结构定义与对齐约束

```rust
#[repr(transparent)]
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct NodeId(pub u32);
// NodeId::NONE = NodeId(u32::MAX)

#[repr(C, align(16))]
#[derive(Copy, Clone, Eq, PartialEq)]
pub struct UpqNode {
    pub op: u8,     // Byte 0 (bits 0..=7): 101/256 已用，余 155 槽保留
    pub meta: u8,   // Byte 1 (bits 8..=15): 4 × 2-bit 域
    pub flags: u16, // Bytes 2..=3 (bits 16..=31): 15 单比特热标志 + 1 保留零位
    pub a: u32,     // Bytes 4..=7 (bits 32..=63)
    pub b: u32,     // Bytes 8..=11 (bits 64..=95)
    pub c: u32,     // Bytes 12..=15 (bits 96..=127)
}
```

### 2.2 128-bit 逐 bit 字段布局与 `meta` 跨字段合法性契约

| 字节区间 | Bit 区间 | 字段名 | 位宽 | 冻结语义与校验约束 |
| :--- | :--- | :--- | :---: | :--- |
| Byte 0 | `0..=7` | `op` | 8 | `0x00..=0x64`（101 槽已冻结）；`0x65..=0xFF`（155 槽保留，解码器遇之 `MUST` fail-closed 拒绝） |
| Byte 1 | `8..=9` | `meta.ZoneTag` | 2 | `00=ZoneA`, `01=ZoneB`, `10=ZoneC`, `11=PolyZone`（单态化后 `MUST NOT` 残留） |
| Byte 1 | `10..=11` | `meta.UnwindTier` | 2 | `00=NoUnwind`, `01=TypedErr`, `10=BoundedAbort`, `11=HostPanic`（仅 `ZoneC` 合法） |
| Byte 1 | `12..=13` | `meta.MultGrade` | 2 | `00=Zero(0)`, `01=Linear(1)`, `10=Affine(0..1)`, `11=Unrestricted(ω)` |
| Byte 1 | `14..=15` | `meta.OperandEnc` | 2 | `00=Inline3`, `01=Imm64`, `10=ExtSlice`, `11=VecDesc` |
| Bytes 2..3 | `16..=30` | `flags[0..14]` | 15 | 15 个互不重叠单比特热标志（见 2.4 节） |
| Byte 3 | `31` | `flags[15]` | 1 | `RESERVED_ZERO`：`MUST` 恒为 `0`，非零值 `MUST` fail-closed 拒绝 |
| Bytes 4..15 | `32..=127` | `(a, b, c)` | 96 | 按 `OperandEnc` 解释的 3×u32 载荷（见 2.5 节） |

**`meta` 跨字段合法状态空间（Fail-Closed 门禁）**：验证器与解码器 `MUST` 拒绝以下全部非法组合：
1. `(ZoneTag::ZoneA | ZoneTag::ZoneB, UnwindTier::HostPanic)`：`HostPanic`（`0b11`）仅在 `ZoneC` 合法。
2. 单态化完成后任何节点残留 `ZoneTag::PolyZone`（`0b11`）。
3. `(flags & HAS_UNWIND_EDGE) != 0` 且 `meta.UnwindTier == UnwindTier::NoUnwind`（`0b00`）。
4. `ZoneTag::ZoneA` 纯全值节点携带 `UnwindTier::BoundedAbort`（`0b10`）但未置位 `HAS_UNWIND_EDGE`。
5. `meta.OperandEnc == OperandEnc::VecDesc` 出现于 `0x5F..=0x64` 之外的任意操作码，或其 `VecDesc` 保留位域越界。

### 2.3 `op: u8` 操作码空间与六类互斥语义分区（101 冻结 + 155 保留 = 256）

全部 256 个 `u8` 操作码槽位按族映射见 `spec/machine/upq_spine_v1.json`，并在语义上严格划分为 **6 个互斥且完备（MECE）的操作码语义类**（合计 101 槽）与 **155 个 Fail-Closed 保留槽**：

| 语义类 | 槽数 | 完备操作码清单（`0x00..=0x64`） | 调度、折叠与推测提升约束 |
| :--- | :---: | :--- | :--- |
| **1. 纯全值（`PureTotal`）** | **41** | `Nop`(0x00), `ConstInt..=FloatToInt`(0x0C..=0x17, 12), `FAdd..=FRem`(0x20..=0x25, 6), `BitAnd..=BitNot`(0x26..=0x29, 4), `ICmp/FCmp/Select`(0x2D..=0x2F, 3), `FieldAddr/IndexAddr`(0x33..=0x34, 2), `TupleNew..=SliceLen`(0x40..=0x49, 10), `ClosureEnv`(0x54), `VecSplat`(0x5F), `VecShuffle`(0x64) | 严格全函数、零陷阱、零状态读取；未置位 `IS_CT_SECRET` 时可自由常量折叠、GVN 去重与跨守卫推测提升（`FloatToInt` 锁死饱和转换 `.to_i64_sat()`，`FAdd..=FRem` 锁死 IEEE 754-2019 RNE + Canonical qNaN） |
| **2. 纯可陷阱（`PureMayTrap`）** | **13** | `IAdd/ISub/IMul/IDivS/IDivU/IRemS/IRemU/INeg`(0x18..=0x1F, 8), `Shl/ShrU/ShrS`(0x2A..=0x2C, 3), `VecBinOp/VecReduce`(0x62..=0x63, 2) | 确定性值计算但默认 `ArithMode::TrapOverflow` / `VecDesc.mode=TrapOverflow` 可触发 `ArithFault (0x0010..0x0015)`；常量输入且无陷阱时可折叠，**`MUST NOT` 跨控制流守卫推测提升**；仅当 `IAdd..=INeg`/`Shl..=ShrS` 显式携带 `Wrap`/`Saturating`/`CheckedNoOverflowProven`（或向量非陷阱模式）且无除零风险时，方可按 `PureTotal` 规则提升 |
| **3. 块钉扎读（`Pinned`）** | **5** | `Param`(0x01), `Phi`(0x02), `EvidenceGet`(0x50), `ProofWitness`(0x58), `GhostEval`(0x59) | 绑定所属基本块或动态证据/证明上下文；`MUST` 置位 `IS_CFG_PINNED`，禁止跨块自由重排或推测移动 |
| **4. 常量时间敏感（`CtSensitive`）** | **2** | `CtDeclassify`(0x5C), `CtSelect`(0x5D) | 秘密信息流边界原语；强制路由至 Direct CT 车道，禁止分支化改写与跨界推测。凡任意 `PureTotal`/`PureMayTrap` 节点置位 `IS_CT_SECRET` 时，动态继承同等防推测与防改写约束 |
| **5. 副作用与屏障（`Effectful`）** | **32** | `Call`(0x07), `CallIndirect`(0x09), `StackSlot/Load/Store`(0x30..=0x32, 3), `BorrowShared..=Fence`(0x35..=0x3F, 11), `SliceGet/SliceSet`(0x4A..=0x4B, 2), `EffPerform/EffHandle/EffResume`(0x4C..=0x4E, 3), `EvidencePush/EvidencePop/ClosureNew`(0x51..=0x53, 3), `EpochBarrier`(0x55), `Assert/Assume`(0x56..=0x57, 2), `CostTick/PotentialShift`(0x5A..=0x5B, 2), `ZoneBridge`(0x5E), `VecLoad/VecStore`(0x60..=0x61, 2) | 读写内存、借用/Perceus 引用计数、代数效应、成本/证明状态或执行内存/区域屏障；按程序顺序保序执行，不可作为死代码静默删除 |
| **6. 终结符（`Terminator`）** | **8** | `Jump`(0x03), `Branch`(0x04), `Switch`(0x05), `Return`(0x06), `TailCall`(0x08), `Trap`(0x0A), `Unreachable`(0x0B), `EffAbort`(0x4F) | 基本块唯一末尾指令；`MUST` 置位 `IS_TERMINATOR` 且禁止置位 `IS_PURE`。CFG 边重建器 `MUST` 完整覆盖 `Jump`、`Branch` 与 `Switch`（经 `ExtSlice` 成对目标提取） |
| **保留未分配槽** | **155** | `0x65..=0xFF` | 解码器、验证器与所有后端遇之 `MUST` fail-closed 拒绝 |

#### 2.3.1 `UpqNode::c` 冻结子模式编码（`ArithMode`、`FloatCmpPred`、`FenceMode`）

在不增加操作码总数（严格锁定 101 槽）的前提下，以下三类操作码的 `c: u32` 子模式编码冻结如下，所有未分配枚举值 `MUST` fail-closed 拒绝：

| 子模式类型 | 适用操作码 | 合法值域与冻结语义 | 保留值（Fail-Closed） |
| :--- | :--- | :--- | :--- |
| **`ArithMode`** | `0x18..=0x1F`, `0x2A..=0x2C` | `0=TrapOverflow`（默认，溢出/除零/越界移位触发 `ArithFault`）；`1=Wrap`（模运算，`Shl`/`Shr*` 按 `& (W - 1)` 掩码）；`2=Saturating`（钳位至 `[MIN, MAX]`）；`3=CheckedNoOverflowProven`（已由区间证明无溢出，可无分支降级） | `4..=u32::MAX` |
| **`FloatCmpPred`** | `0x2E` (`FCmp`) | `0..=6` 有序比较（`OEq, ONe, OLt, OLe, OGt, OGe, Ord`，任一操作数为 `NaN` 返回 `false`）；`7..=13` 无序比较（`UEq, UNe, ULt, ULe, UGt, UGe, Uno`，任一操作数为 `NaN` 返回 `true`） | `14..=u32::MAX` |
| **`FenceMode`** | `0x3F` (`Fence`) | `0=Acquire`；`1=Release`；`2=AcqRel`；`3=SeqCst`；`4=OpaqueMemoryBarrier`（`a=NodeId::NONE`，阻断跨点内存优化）；`5=OpaqueValueBarrier`（`a=val_node_id`，不透明透传值，置位 `IS_CFG_PINNED`，阻断 SCCP/GVN/E-Graph/GCM/DCE 折叠） | `6..=u32::MAX` |

### 2.4 `flags: u16` 15+1 单比特热标志与互斥/双射不变量

| Bit | 掩码 | 符号名称 | 冻结语义与校验不变量 |
| :---: | :---: | :--- | :--- |
| 0 | `0x0001` | `IS_PURE` | 节点无可见副作用；与 `IS_TERMINATOR` 严格互斥，禁止对 `Effectful`/`Terminator` 置位 |
| 1 | `0x0002` | `IS_COMMUTATIVE` | 二元操作满足交换律（`op(a, b) == op(b, a)`） |
| 2 | `0x0004` | `IS_ASSOCIATIVE` | 二元操作满足结合律（浮点运算 `MUST NOT` 置位） |
| 3 | `0x0008` | `IS_TERMINATOR` | 基本块终结指令；与 `IS_PURE` 严格互斥，仅允许于第 6 类 `Terminator` 置位 |
| 4 | `0x0010` | `IS_CFG_PINNED` | 钉扎于所属基本块，GCM `MUST NOT` 提升或下沉 |
| 5 | `0x0020` | `IS_CT_SECRET` | 秘密污点标记；E-Graph、SCCP、GCM 与后端 `MUST` 禁用非常量时间改写与推测 |
| 6 | `0x0040` | `IS_REUSE_CANDIDATE` | Perceus-2 原地复用候选标记 |
| 7 | `0x0080` | `IS_ZERO_ALLOC` | 静态验证零堆分配节点 |
| 8 | `0x0100` | `IS_LOOP_INVARIANT` | 仅当循环不变性被证明且合法提升/标注时置位；GCM 遇跳过或未提升节点 `MUST NOT` 误标 |
| 9 | `0x0200` | `IS_DEAD_OR_ERASED` | 已擦除/死节点标记；置位时 `MUST NOT` 残留任何稀疏侧表标志（Bits `10..=14` 全 0） |
| 10 | `0x0400` | `HAS_PROOF_OBL` | 当且仅当冷表 `proof_obls` 存在该 `NodeId` 的唯一绑定行时置位 |
| 11 | `0x0800` | `HAS_QUANT_WEIGHT` | 当且仅当温表 `quant_weights` 存在该 `NodeId` 的唯一绑定行时置位 |
| 12 | `0x1000` | `HAS_RES_CONS` | 当且仅当温表 `res_cons` 存在该 `NodeId` 的唯一绑定行时置位 |
| 13 | `0x2000` | `HAS_UNWIND_EDGE` | 当且仅当冷表 `unwind_edges` 存在该 `NodeId` 的唯一绑定行时置位（且 `UnwindTier != NoUnwind`） |
| 14 | `0x4000` | `HAS_COV_HOOK` | 当且仅当冷表 `cov_hooks` 存在该 `NodeId` 的唯一绑定行时置位 |
| 15 | `0x8000` | `RESERVED_ZERO` | **恒为 `0`**；任何构造、并集或解码路径遇非零值 `MUST` fail-closed 拒绝，严禁静默掩码清零 |

**稀疏侧表双射不变量**：对全部 5 张稀疏侧表 $X \in \{\text{ProofObl}, \text{QuantWeight}, \text{ResCons}, \text{UnwindEdge}, \text{CovHook}\}$，验证器 `MUST` 强制检查双射 `(flags & HAS_X != 0) <=> (表 X 中存在且仅存在一条属于该 NodeId 的记录)`。DCE 或优化将节点擦除为 `Nop`（并置位 `IS_DEAD_OR_ERASED`）时，`MUST` 同步剥离（detach）其所有稀疏侧表绑定行。

### 2.5 `(a, b, c): 3×u32` 四种 `OperandEnc` 载荷与 `VecDesc` 完备位布局

| `meta[15:14]` | 编码模式 | `(a, b, c)` 冻结位语义 | 合法操作码集合与提取规则 |
| :---: | :--- | :--- | :--- |
| `0b00` | **`Inline3`** | 最多 3 个内联 `NodeId` 或子模式修饰符（未使用槽位填 `NodeId::NONE`） | 所有 $\le 3$ 操作数的非 `Imm64`/非 `VecDesc` 操作码 |
| `0b01` | **`Imm64`** | 64-bit 小端立即数 `imm64 = (a as u64) \| ((b as u64) << 32)`；`c` 为 `DefId`/子标签（未使用为 `0`）。**零 `NodeId` 操作数** | 仅限 `ConstInt`, `ConstFloat`, `ConstBool`, `ConstSym`, `StackSlot`, `CostTick`, `PotentialShift`；统一操作数提取器遇 `Imm64` `MUST` 立即返回空操作数集 |
| `0b10` | **`ExtSlice`** | 按 `ExtSliceLayout` 互斥划分为两个子模式：<br>• **Sub-mode A (`OffsetAB`)**：`a = ext_offset`, `b = len`, `c = tag/DefId`。<br>• **Sub-mode B (`OffsetBC`)**：`a = callee_or_eff_id`, `b = ext_offset`, `c = len`。 | • **`OffsetAB`**：`Phi`（成对 `[pred_blk, val_node]`）、`Switch`（成对 `[case_val, target_blk]`）、`TupleNew`、`StructNew`、`ArrayNew`、`ClosureNew`、`EnumNew`。<br>• **`OffsetBC`**：`Call`、`TailCall`、`CallIndirect`（`a` 为函数指针 `NodeId`）、`EffPerform`、`EffHandle`。 |
| `0b11` | **`VecDesc`** | `a` = 左/源向量 `NodeId`；`b` = 右/辅助 `NodeId`（一元为 `NodeId::NONE`）；`c` = 32-bit `VecDesc` 打包字 | 仅限 `0x5F..=0x64`（`VecSplat`, `VecLoad`, `VecStore`, `VecBinOp`, `VecReduce`, `VecShuffle`） |

**`VecDesc(u32)` 32-bit 逐 bit 完备分区（与 `spec/machine/upq_spine_v1.json` 逐 bit 一致）**：

| Bit 区间 | 字段名 | 位宽 | 合法 MECE 枚举值 | 保留值（Fail-Closed） |
| :---: | :--- | :---: | :--- | :--- |
| `0..=3` | `elem` | 4 | `0=I8`, `1=U8`, `2=I16`, `3=U16`, `4=I32`, `5=U32`, `6=I64`, `7=U64`, `8=F32`, `9=F64`, `10=Bool1` | `11..=15` |
| `4..=5` | `width` | 2 | `0=V128` (128b), `1=V256` (256b), `2=V512` (512b), `3=ScalableVLA` (SVE/RVV) | 无（4/4 完备） |
| `6..=9` | `mode` | 4 | `0=Wrap`, `1=TrapOverflow`, `2=Saturating`, `3=FmaOffDet` (IEEE 754-2019), `4=ReduceAdd`, `5=ReduceMin`, `6=ReduceMax`, `7=ReduceAnd`, `8=ReduceOr`, `9=ReduceXor` | `10..=15` |
| `10..=15` | `tile_log2` | 6 | `0..=16`（瓦片宽度 $2^k$ 通道，上限 $65536$） | `17..=63` |
| `16..=31` | `mask_delta` | 16 | `0x0000` = 无掩码；`0x0001..=0xFFFE` = 向前 `NodeId` 相对偏移（`mask_node = self_id - mask_delta`）；`0xFFFF` = **超距溢出**：经 `ext_operands` 侧索引绑定确定性映射 `(self_node_id, mask_node_id)` | `0xFFFF` 且无有效绑定项时 fail-closed 拒绝 |

### 2.6 9 张冷热分离 SoA 侧表矩阵（对应 `UpqViewV1`/`GFUPQ1` 的 10 个段）

`UpqViewV1`（208B，全工作区唯一规范定义）与 `GFUPQ1` 容器共索引 **10 个段**：段 `0` 为主脊柱 `nodes`（`UpqNode`，16B，align 16），段 `1..=9` 与 `spec/machine/upq_spine_v1.json::soa_side_tables` 的 **9 张 SoA 侧表** 逐字节对齐：

| 段号 | 侧表名称 | 热度层级 | 元素大小 | 对齐 | 存储语义与稠密/稀疏契约 |
| :---: | :--- | :---: | :---: | :---: | :--- |
| 1 | `ext_operands` | 热（Hot） | 4 B | 4 | 稠密 `u32` 载荷池，承载 `ExtSlice` 变长操作数与 `VecDesc` 超距掩码映射 |
| 2 | `block_spans` | 热（Hot） | 32 B | 16 | 稠密 `BlockSpan` 表（每基本块 1 项，记录节点范围、前驱/后继与支配元数据） |
| 3 | `types` | 热（Hot） | 4 B | 4 | 稠密 `TypeId` 表（与 `nodes` 1:1 等长索引） |
| 4 | `quant_weights` | 温（Warm） | 16 B | 4 | 稀疏量词/权重表（仅 `HAS_QUANT_WEIGHT` 置位节点绑定唯一行） |
| 5 | `res_cons` | 温（Warm） | 24 B | 4 | 稀疏资源消耗表（承载分式系数 `frac_num_den` 与 `MultGrade::Affine` 预算，仅 `HAS_RES_CONS` 置位） |
| 6 | `debug_spans` | 冷（Cold） | 8 B | 8 | 稠密 `DebugSpan { start: u32, end: u32 }`（半开 UTF-8 字节区间，`file_id` 由外层 `Gftspan1Ref` 承载） |
| 7 | `proof_obls` | 冷（Cold） | 24 B | 8 | 稀疏证明义务表（仅 `HAS_PROOF_OBL` 置位节点绑定唯一行） |
| 8 | `unwind_edges` | 冷（Cold） | 16 B | 4 | 稀疏异常/取消展开边表（仅 `HAS_UNWIND_EDGE` 置位且 `UnwindTier != NoUnwind` 节点绑定） |
| 9 | `cov_hooks` | 冷（Cold） | 12 B | 4 | 稀疏覆盖率/观测探针表（仅 `HAS_COV_HOOK` 置位节点绑定唯一行） |

**350 节点典型函数热工作集核算**：`nodes`（5,600 B）+ `types`（1,400 B）+ `block_spans`（35 块，1,120 B）+ `ext_operands`（典型 128 项，512 B）+ 瞬态并查集/64-Loan 位图（5,600 B）+ 温表热点（~480 B）= **`14,712 B ≈ 14.37 KiB << 48 KiB L1d`**。跨动态库边界统一通过唯一规范的 208B `S4 UpqViewV1` 只读交付。

## 3. 三大不可约融合引擎与确定性优化管线相位顺序

### 3.1 引擎一：`WeightedEGraph` 4合1 与跨机确定性构造公理（D1–D5）

融合 **Tarjan UF-DAG ⋈ Proof-EUF ⋈ 无环 GVN ⋈ IDL 0-权环** 为单一引擎，严格遵循 5 条跨机确定性公理：
- **D1（禁随机哈希）**：严禁随机种子哈希表或指针地址作键；遍历严格按单调整数 ID 升序。
- **D2（确定性并查集）**：`union(c1, c2)` 代表元唯一由 `(eclass_rank, canonical_id)` 词典序决定。
- **D3（BSP 批同步 + 精确整数 Fuel）**：只读并行匹配后按 `(rule_id, match_root_id)` 排序串行应用；仅由整数 `fuel: u64`（`iter_limit` / `node_limit`）终止，**严禁墙钟早停**（接入第三方 E-Graph 运行器时 `MUST` 显式关闭默认墙钟超时，如设置为 `Duration::MAX`）。
- **D4（无平局词典序复合代价）**：`Cost = (zone_penalty: u8, alloc_delta: i32, latency_cycles: u64, code_size: u32, ast_depth: u32, canonical_node_id: u32)`，禁止退化为标量 `u64` 代价函数，末位 ID 保证零平局。
- **D5（`opt_profile` 锁定与 `IS_CT_SECRET` 隔离）**：规则集摘要、Fuel 预算与代价权重锁定于 `opt_profile` 并计入构建指纹；任何置位 `IS_CT_SECRET` 的节点或子表达式 `MUST` 阻断代数改写与常量折叠；算术移位等价规则（如 `x * 2 -> x << 1`）仅在 `ArithMode` 为非陷阱或已证无溢出时激活。
- **离线 `egglog` 分层边界**：[`egglog`](https://arxiv.org/abs/2304.04332) 仅归属离线规则探索层，严禁进入 Core 在线编译热路径或 TCB。

### 3.2 引擎二：Single-Spine `GPQ-SSA` 5合1

在 16B `UpqSpine` 上协同完成 **16B `UpqSpine` ⋈ `Hybrid-SemiNCA-BLT`（$|B|\le 4096$ 走 Semi-NCA，超限切线性 BLT）⋈ Brandner 64-Loan NLL（快路径单字 `u64`，超 64 确定性溢出分段 `[u64; K]`，上限 `MAX_LOANS_PER_FN = 1024`，超限报 `E-MEM-LOAN-LIMIT`）⋈ Perceus-2（含 `ReuseHit`/`CowFallback` 投影）⋈ Thorup Spill-before-Color（压力裁剪 + `LexBFS` PEO 单趟精确着色）**。

### 3.3 引擎三：`CausalFrame-M64` 与零争用并发内存底座

1. **`CausalFrame-M64`（标准 BLAKE3）**：因果帧与 CAS 摘要采用标准 7 轮压缩 BLAKE3 取代 64 轮 FIPS 180-4 SHA-256（见附录 A 原型参考基准），原生 Merkle 树跨核一致。
2. **`ScratchGuard` TLS 池 × `Arc<PackedSlab>` × `align(128)`**：线程局部线性瞬态分配、只读紧凑跨阶段共享块与 128B 缓存行对齐防伪共享。
3. **SWAR 8B 词法分析**：64-bit 寄存器内 8 字节并行位分类（见附录 A 原型参考基准）。
4. **`PrefixVarint-4` 编解码**：采用小端 LSB-tag 前缀编码（`len = (b0.trailing_zeros() + 1) <= 4`，与 `07` §3.1 逐 bit 统一），单条 `ctz` 无分支解码并拒绝低 4 位全 0 与 Overlong 编码。

### 3.4 确定性优化管线三阶段相位顺序（`Mutating` / `AnalysisOnly` / `Lowering`）

为消除多套优化入口重叠与只读分析假计数，中端管线 `MUST` 划分为 **3 个严格不相交的确定性相位**，所有操作数读取与重映射均委托单一权威内核（处理 `Imm64` 提前返回、`ExtSliceLayout::{OffsetAB, OffsetBC}` 与 `Switch` 后继边）：

| 相位 | 执行模式 | 锁定阶段顺序与确定性约束 |
| :--- | :--- | :--- |
| **Phase A（IR 变异优化管线）** | `Mutating`（原地改写 `UpqModule`，计入 `total_mutations`） | **A1. `IPO`**（内联 + 死函数消除）→ **A2. `SCCP`**（遵循 `ArithMode` 与 `IS_CT_SECRET`）→ **A3. `GVN`**（无环值编号）→ **A4. `WeightedEGraph`**（零墙钟 `D3` + 6 元组 `D4` 代价 + `IS_CT_SECRET` 屏蔽）→ **A5. `GCM`**（仅提升/下沉 `PureTotal` 或已证无陷阱节点，完整重映射 `VecDesc` 而不静默跳过整函数，严禁对未提升节点误标 `IS_LOOP_INVARIANT`，并同时上报 `hoisted` 与 `sunk` 计数）→ **A6. `Post-GCM SCCP/DCE`**（规范化清理并在擦除为 `Nop` 时同步剥离稀疏侧表行） |
| **Phase B（只读分析与规划管线）** | `AnalysisOnly`（产出 `AnalysisBundle`，`MUST NOT` 计入变异计数） | `LoopOpt`（Wu-Larus / SCEV / LSR / UnrollPlan / TCO）· `Interval+LICM`（区间边界与不变式分析）· `Alias/Escape/SROAPlan`（Steensgaard 别名与标量替换规划）· `Polyhedral/SLP`（精确 `i128` GCD + Banerjee 依赖判定与向量打包规划）· `Liveness + Pettis-Hansen`（活跃性与冷热基本块布局规划） |
| **Phase C（表示合成与目标降级）** | `Lowering`（供后端直出消费） | `ReprSynth`（显式区分 `LayoutMode::{InternalPacked, Gfabi1Stable}`，空/反转区间 `lo > hi` 统一返回 `Option::None`，完整覆盖 `U8..U128`/`I8..I128`；`Gfabi1Stable` 严禁重排字段且对 `ZstImmortal` 实体化 1B `0x00` 哨兵）· `Structurizer`（结构化控制流重建）· `JumpTableMatch`（确定性跳转表降级） |

## 4. 34 项核心算法参数化完备性账本摘要

> **注**：下表“目标认证级”中的 `L3` 代表远期架构目标；当前 v1.0 规范与落地仅承诺至 `L2`/`L2.5`（以 `00` §6.1 证明诚实律为准）。

| 编号 | 算法名称 | 阶段/引擎 | 复杂度 | 预算键（`rlimit`） | 目标认证级 |
| :---: | :--- | :--- | :--- | :--- | :---: |
| `A01`–`A04` | SWAR 8B 词法、LL(1)+Pratt、`PrefixVarint-4`、Maranget 决策树 | 前端/编解码 | $O(n)$ | `lex/parse/codec/match_ops` | `Det` |
| `A05`–`A11` | HM 主推断、$\{0,1,\omega\}$ 重数、打包 Octagon ($k\le 16$)、局部 CEGAR、AARA $d\le 2$ LP（`A09-Core`，对数/高阶势能 `A09-Ext-Log` 挂 `S3`）、效应降级、`MonoKey×ShapeKey` | 类型/语义 | 多项式/受界 | `type/mult/oct/cegar/aara/mono_ops` | `Det`/`L2` |
| `A12`–`A16` | Tarjan UF-DAG、Proof-EUF、无环 GVN、IDL 0-权环、无平局 E-Graph 提取 | `WeightedEGraph` | 受限拟线性 | `egraph_*_ops`, `idl_relax_ops` | `Det`/`L2` |
| `A17`–`A25` | `Hybrid-SemiNCA-BLT`、剪枝 SSA、Brandner 64-Loan NLL、Perceus-2、`LexBFS-PEO` 着色、块内二分匹配、`ZoneA` DSA ILP、静态栈 DAG、Thorup Spill-before-Color | Single-Spine 引擎二 | $O(|V|+|E|)$/有界 | `dom/ssa/nll/perceus/reg_ops` | `Det`/`L2`/`L3` |
| `A26`–`A30` | 常量时间污点、三域门禁、确定性指令选择调度、认证后端直出、L2 VC 导出与核验 | 安全/后端/验证 | 线性/受界 | `ct/zone/isel/vc_verify_rlimit` | `Det`/`L2`/`L3` |
| `A31`–`A34` | `CausalFrame-M64` BLAKE3、细粒度增量依赖、规范线编解码、`ScratchGuard`+`PackedSlab` | 引擎三底座 | $O(n)$/$O(1)$ | `blake3/incr/wire/slab_max` | `Det` |

## 5. 确定性 `Op-Count`/`rlimit` 预算铁律与单态化防爆契约

### 5.1 全链路禁墙钟超时铁律

1. 编译器与验证管线 `MUST NOT` 以系统墙钟时间作为优化、分析或求解的终止/回退判据；所有非严格线性迭代 `MUST` 仅以确定性 64-bit `Op-Count` / `rlimit` 扣减终止。
2. **分域 Fail-Closed**：`Zone A` 与 `--strict` 下任何证明/分析 `rlimit` 耗尽 `MUST` 编译失败并输出诊断；`Zone B` 非证明优化（如 E-Graph 饱和）耗尽 `fuel` 时 `MUST` 确定性回退至当前已验证最优候选并记录可观测投影。

### 5.2 `MonoKey × ShapeKey` 防单态化爆炸与 `max_mono_instances` 上限

1. **形态共享单态化**：泛型实例键拆分为语义键 `MonoKey = (DefId, [TypeId])` 与物理形态键 `ShapeKey = (DefId, [(size, align, abi_class, vwt_kind)])`。凡物理布局与调用约定一致的泛型实参（如不同名义指针/同宽句柄类型）自动共享同一份 `ShapeKey` 代码体，避免代码膨胀。
2. **硬上限门禁**：单编译单元单态化实例数受 `gift.toml [limits] max_mono_instances`（默认 `4,096`）硬约束；超限或检测到无限多态递归单态化时 `MUST` 立即中止并报 **`E-MONO-LIMIT-EXCEEDED`**，提示改用 `port` 动态字典分发。
