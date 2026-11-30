# 04 · GPQ-SSA 16 字节内核 IR 与三大融合引擎算法规范

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-04` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative` |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 范围与四项架构不变量

本规范定义 Gift Core v1.0 唯一核心中间表示 **`GPQ-SSA`** 的 16 字节 `UpqNode` 物理契约、冷热分离 SoA 侧表矩阵、三大不可约融合引擎（`WeightedEGraph`、Single-Spine `GPQ-SSA`、`CausalFrame-M64`）、34 项核心算法参数化完备性账本，以及全链路确定性 `Op-Count`/`rlimit` 预算与单态化防爆契约。

1. **单脊柱零拷贝**：优化、支配分析、借用检查、Perceus 复用与寄存器着色 `MUST` 在同一 16B `UpqNode` 数组脊柱上原地协同演进。
2. **冷热物理隔离**：350 节点典型函数热工作集 `MUST` 严格低于 48 KiB L1d 容量（实算 `~13.87 KiB`）。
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

### 2.2 128-bit 逐 bit 字段布局总表

| 字节区间 | Bit 区间 | 字段名 | 位宽 | 冻结语义与校验约束 |
| :--- | :--- | :--- | :---: | :--- |
| Byte 0 | `0..=7` | `op` | 8 | `0x00..=0x64`（101 槽已冻结）；`0x65..=0xFF`（155 槽保留，解码器遇之 `MUST` fail-closed 拒绝） |
| Byte 1 | `8..=9` | `meta.ZoneTag` | 2 | `00=ZoneA`, `01=ZoneB`, `10=ZoneC`, `11=PolyZone`（单态化后 `MUST NOT` 残留） |
| Byte 1 | `10..=11` | `meta.UnwindTier` | 2 | `00=NoUnwind`, `01=TypedErr`, `10=BoundedAbort`, `11=HostPanic`（仅 Zone C 合法） |
| Byte 1 | `12..=13` | `meta.MultGrade` | 2 | `00=Zero(0)`, `01=Linear(1)`, `10=Affine(0..1)`, `11=Unrestricted(ω)` |
| Byte 1 | `14..=15` | `meta.OperandEnc` | 2 | `00=Inline3`, `01=Imm64`, `10=ExtSlice`, `11=VecDesc` |
| Bytes 2..3 | `16..=30` | `flags[0..14]` | 15 | 15 个互不重叠单比特热标志（见 2.4 节） |
| Byte 3 | `31` | `flags[15]` | 1 | `RESERVED_ZERO`：`MUST` 恒为 `0`，非零值 `MUST` 拒绝 |
| Bytes 4..15 | `32..=127` | `(a, b, c)` | 96 | 按 `OperandEnc` 解释的 3×u32 载荷 |

### 2.3 `op: u8` 操作码空间分配（101/256 已用，余 155 槽）

| 操作码范围 | 槽数 | 操作码族 |
| :--- | :---: | :--- |
| `0x00..=0x0B` | 12 | 控制流与 SSA 结构（`Nop`, `Param`, `Phi`, `Jump`, `Branch`, `Switch`, `Return`, `Call`, `TailCall`, `CallIndirect`, `Trap`, `Unreachable`） |
| `0x0C..=0x17` | 12 | 常量与标量转换（`ConstInt`, `ConstFloat`, `ConstBool`, `ConstSym`, `ConstUnit`, `ZeroInit`, `SExt`, `ZExt`, `Trunc`, `BitCast`, `IntToFloat`, `FloatToInt`） |
| `0x18..=0x2F` | 24 | 整数/浮点/位运算与比较：`IAdd/ISub/IMul/IDivS/IDivU/IRemS/IRemU/INeg`（8 整型算术，溢出/饱和修饰于 `c`）、`FAdd/FSub/FMul/FDiv/FNeg/FRem`（6 浮点）、`BitAnd/BitOr/BitXor/BitNot/Shl/ShrU/ShrS`（7 位运算与移位）、`ICmp/FCmp/Select`（3 比较选择，全量枚举见 `machine/upq_spine_v1.json`） |
| `0x30..=0x3F` | 16 | 内存、借用与 Perceus 复用（`StackSlot`, `Load`, `Store`, `FieldAddr`, `IndexAddr`, `BorrowShared`, `BorrowMut`, `EndLoan`, `Alloc`, `Dup`, `Drop`, `DropReuse`, `ReuseConstruct`, `CowCheck`, `MemCopy`, `Fence`） |
| `0x40..=0x4B` | 12 | 代数数据类型与切片（`TupleNew/Proj`, `StructNew/Proj`, `EnumNew/Tag/Payload`, `ArrayNew`, `SliceNew/Len/Get/Set`） |
| `0x4C..=0x55` | 10 | 代数效应与有界 CPS（`EffPerform/Handle/Resume/Abort`, `EvidenceGet/Push/Pop`, `ClosureNew/Env`, `EpochBarrier`） |
| `0x56..=0x5E` | 9 | 证明、成本与信息流注解（`Assert`, `Assume`, `ProofWitness`, `GhostEval`, `CostTick`, `PotentialShift`, `CtDeclassify`, `CtSelect`, `ZoneBridge`） |
| `0x5F..=0x64` | 6 | 向量与定界聚合（`VecSplat`, `VecLoad`, `VecStore`, `VecBinOp`, `VecReduce`, `VecShuffle`） |
| `0x65..=0xFF` | 155 | **保留未分配槽** |

### 2.4 `flags: u16` 15 个互不重叠单比特热标志

- Bit 0 `IS_PURE` (`0x0001`) · Bit 1 `IS_COMMUTATIVE` (`0x0002`) · Bit 2 `IS_ASSOCIATIVE` (`0x0004`) · Bit 3 `IS_TERMINATOR` (`0x0008`) · Bit 4 `IS_CFG_PINNED` (`0x0010`) · Bit 5 `IS_CT_SECRET` (`0x0020`) · Bit 6 `IS_REUSE_CANDIDATE` (`0x0040`) · Bit 7 `IS_ZERO_ALLOC` (`0x0080`) · Bit 8 `IS_LOOP_INVARIANT` (`0x0100`) · Bit 9 `IS_DEAD_OR_ERASED` (`0x0200`) · Bit 10 `HAS_PROOF_OBL` (`0x0400`) · Bit 11 `HAS_QUANT_WEIGHT` (`0x0800`) · Bit 12 `HAS_RES_CONS` (`0x1000`) · Bit 13 `HAS_UNWIND_EDGE` (`0x2000`) · Bit 14 `HAS_COV_HOOK` (`0x4000`) · Bit 15 `RESERVED_ZERO` (`0x8000`, 恒 `0`)。

### 2.5 `(a, b, c): 3×u32` 四种载荷编码与 `NodeId` 冷热分离 SoA 侧表

- `00 Inline3`：直接存 3 个 `NodeId`（或子操作修饰符），零间接寻址；
- `01 Imm64`：`(a, b)` 小端 64-bit 立即数 + `c` 辅助索引；
- `10 ExtSlice`：`a` 为 `ext_operands` 偏移、`b` 为 `len`、`c` 为 `DefId`/Tag/表索引；
- `11 VecDesc`：`a` 为左/源向量 `NodeId`、`b` 为右/辅助 `NodeId`、`c` 为 32-bit `VecDesc` 打包字（`[elem:4 (0..3) | width:2 (4..5) | mode:4 (6..9) | tile_log2:6 (10..15) | mask_delta:16 (16..31)]`，超距 `0xFFFF` 溢出至 `4 B` `ext_operands`，与 `machine/upq_spine_v1.json` 逐 bit 一致）。

**冷热分离 SoA 侧表矩阵（全部侧表由 `const_assert!` 静态锁定与 `machine/upq_spine_v1.json` 逐字节一致，稀疏表 `MUST` 仅在对应 `flags` 置位时查表）**：
- **热表**：`BlockSpan`（32B/块）、`types`（4B/节点）、`ext_operands`（4B/项，`ExtSlice` 载荷数组）；
- **温表**：`QuantWeight`（16B 稀疏）、`ResCons`（24B 稀疏，承载分式系数 `frac_num_den` 与对齐重数 `MultGrade::Affine` 预算）；
- **冷表**：`debug_spans`（8B `GFTSPAN1`）、`ProofObl`（24B 稀疏）、`UnwindEdge`（16B 稀疏）、`CovHook`（12B 稀疏）。
- **350 节点热工作集核算**：`UpqNode` 5,600 B + `types` 1,400 B + `BlockSpan`（35 块）1,120 B + 瞬态并查集/64-Loan 位图 5,600 B + 温表热点 ~480 B = **`14,200 B ≈ 13.87 KiB << 48 KiB L1d`**（且全表跨 `.so` 借道 `S4 UpqViewV1` 208B 只读交付）。

## 3. 三大不可约融合引擎规范

### 3.1 引擎一：`WeightedEGraph` 4合1 与跨机确定性构造公理（D1–D5）

融合 **Tarjan UF-DAG ⋈ Proof-EUF ⋈ 无环 GVN ⋈ IDL 0-权环** 为单一引擎，严格遵循 5 条跨机确定性公理：
- **D1（禁随机哈希）**：严禁随机种子哈希表或指针地址作键；遍历严格按单调整数 ID 升序。
- **D2（确定性并查集）**：`union(c1, c2)` 代表元唯一由 `(eclass_rank, canonical_id)` 词典序决定。
- **D3（BSP 批同步 + 精确整数 Fuel）**：只读并行匹配后按 `(rule_id, match_root_id)` 排序串行应用；仅由整数 `fuel: u64` 终止，严禁墙钟早停。
- **D4（无平局词典序复合代价）**：`Cost = (zone_penalty, alloc_delta, latency_cycles, code_size, ast_depth, canonical_node_id)`，末位 ID 保证零平局。
- **D5（`opt_profile` 锁定）**：规则集摘要、Fuel 预算与代价权重锁定于 `opt_profile` 并计入构建指纹。
- **离线 `egglog` 分层边界**：[`egglog`](https://arxiv.org/abs/2304.04332) 仅归属 **Tier 2** 离线规则探索，严禁进入 Core 在线编译热路径或 TCB。

### 3.2 引擎二：Single-Spine `GPQ-SSA` 5合1

在 16B `UpqSpine` 上协同完成 **16B `UpqSpine` ⋈ `Hybrid-SemiNCA-BLT`（$|B|\le 4096$ 走 Semi-NCA，超限切线性 BLT）⋈ Brandner 64-Loan NLL（快路径单字 `u64`，超 64 确定性溢出分段 `[u64; K]`，上限 `MAX_LOANS_PER_FN = 1024`，超限报 `E-MEM-LOAN-LIMIT`）⋈ Perceus-2（含 `ReuseHit`/`CowFallback` 投影）⋈ Thorup Spill-before-Color（压力裁剪 + `LexBFS` PEO 单趟精确着色）**。

### 3.3 引擎三：`CausalFrame-M64` 与零争用并发内存底座

1. **`CausalFrame-M64`（标准 BLAKE3）**：因果帧与 CAS 摘要采用标准 7 轮压缩 BLAKE3 取代 64 轮 FIPS 180-4 SHA-256（见附录 A 原型参考基准），原生 Merkle 树跨核一致。
2. **`ScratchGuard` TLS 池 × `Arc<PackedSlab>` × `align(128)`**：线程局部线性瞬态分配、只读紧凑跨阶段共享块与 128B 缓存行对齐防伪共享。
3. **SWAR 8B 词法分析**：64-bit 寄存器内 8 字节并行位分类（见附录 A 原型参考基准）。
4. **`PrefixVarint-4` 编解码**：采用小端 LSB-tag 前缀编码（`len = (b0.trailing_zeros() + 1) <= 4`，与 `07` §3.1 逐 bit 统一），单条 `ctz` 无分支解码并拒绝低 4 位全 0 与 Overlong 编码。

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
