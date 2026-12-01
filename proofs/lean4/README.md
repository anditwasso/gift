# Gift Core v1.0 统一 Lean 4.36.0 形式化证明工程

本目录为完整可独立 `lake build` 与 `lake exe axiom-check` 的 Lean 4.36.0 统一证明工程（`autoImplicit = false`、`relaxedAutoImplicit = false`、`warningAsError = true`、0 外部网络依赖、0 `sorry`、0 自定义 `axiom`、0 `unsafe`、0 `partial`）。

## 1. 实机验证状态（Lean 4.36.0 / Lake 5.0.0）
- **`lake build`**：全部 93 个 `.lean` 文件（原仓 `94d27b90` 融合 81 文件（含 4 个融合适配补丁文件 `Gift.lean`、`Audit/AxiomCheck.lean`、`Audit/GoldenVectors.lean`、`Gift/Integration/Gift70_OutliningAnd3ZoneClosure.lean`，并新增 `GV-31..GV-38` 黄金向量定理） + Clean Spec v1.0 核心 `Gift/V1/` 12 文件，共 **1,790** 条定理：**1,745** 条公开定理 + **45** 条私有定理，0 `sorry`，0 自定义 `axiom`）100% 编译通过（已修复原仓 `Gift70_OutliningAnd3ZoneClosure.lean` 的 `LexRankLt` 编译缺陷及本地 4 个 L1 模块在 `autoImplicit=false` 下的严格模式缺陷）。
- **`lake exe axiom-check`**：实机审计 **26,731** 条声明、**83** 个模块（82 个 `Gift.*` 叶模块 + `Audit.GoldenVectors`，强制门限 `minCheckedDeclarations = 24,500`、`minGiftModules = 83` 与全部 11 个 `Gift.V1.*` 必检白名单），全部仅依赖 Lean 4 标准三公理 `[propext, Classical.choice, Quot.sound]`。

## 2. `Gift/V1/` Clean Spec v1.0 核心与重绑定模块（11 叶模块 + 1 桶）
1. `Gift/V1/LambdaGuaPurifiedCore.lean`：重建并升级 $\lambda_{\text{GUA}}$ 4+1 母代数、$\mathbf{JPI}_5$ 5 轴负能力格 $\mathbb{B}^5$、`!PureFrozen(Secret<T>)`、单源可见性格、`ArithFault 0x0010..0x0015` 与 SI 7 维量纲代数。
2. `Gift/V1/Grammar21WordLL1.lean`：重绑定 21 词词表（17+2+2）、`__*` 词法双下划线拒绝、18 级 Pratt `|>`/`..` 偏序、`DelimStack` ASI 与面向无限设计空间的 Universal Global Pareto 定理。
3. `Gift/V1/MemoryPerceusAndForkJoin.lean`：MVS-2A + Perceus 3 态 `rc_word` 单调迁移、禁 `rc_word < 0` `reuse`、`perceus_free_shell` `Acquire` fence、Place Trie `(1,1) ∧ ¬PartialMoved` 与 Fork-Join `ZstLinear` 安全。
4. `Gift/V1/UpqSpineAndWireABI.lean`：128-bit `UpqNode`、101 连续操作码 `0x00..=0x64`、32-bit `VecDesc`、17 项线协议尺寸、`GFC3-v1 Raw` 段 2 长度前缀单射性（消解 `lit==0` 碰撞）与 `GFTREC01` `H_n[0..48]` 链哈希。
5. `Gift/V1/Wall2TCBAndCTSignal.lean`：`mk_mask` 与 `invoked_ext_mask` 双独立 16-bit 掩码、`Direct Wasm-Det` 全模式禁 `Secret<T>`、`.text.gift_ct` 闭环、`R-02` NaN 规范化、`SIGTERM` Quiesce 与纯 AS-Safe `SIGSEGV`/`SIGBUS`、`A09-Core` vs `A09-Ext-Log`。
6. `Gift/V1/ToolchainCapsAndDDC.lean`：菱形调用边能力衰减与 `!Escape(C)` 防闭包走私、`TestOnly` 生产域隔离、白盒 `*_test.gift` 0 入度与两阶段 DDC 收敛。
7. `Gift/V1/AdjointEffectCalculus.lean`、`Gift/V1/SpacetimeAdjoint.lean`、`Gift/V1/Round15CoreTheorems.lean`、`Gift/V1/GaloisMBSEReflection.lean`、`Gift/V1/EpochMigrationL1.lean`：L1 伴随效应、时空光锥守恒、`NoAllocGate`/`Lex4`/`PolyCone`/`PO-8`、Galois MBSE 与热升级双模拟。

## 3. 诚实边界说明
- 本工程属于 **Level 1 抽象元理论机械证明**；面向未来 `Star-11` Rust 源码的 **Level 2.5（Charon/Aeneas）** 与 **Level 3 翻译验证** 需在 `gift-tcb-core` 源码落地后继续闭合。
