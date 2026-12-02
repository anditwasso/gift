> **语言**: [English](../../../../../proofs/lean4/README.md) | **简体中文**

# Gift Core v1.0 统一 Lean 4.36.0 形式化证明工程

本目录为完整可独立 `lake build` 与 `lake exe axiom-check` 的 Lean 4.36.0 统一证明工程（`autoImplicit = false`、`relaxedAutoImplicit = false`、`warningAsError = true`、0 外部网络依赖、0 `sorry`、0 自定义 `axiom`、0 `unsafe`、0 `partial`）。

## 1. 实机验证基线记录

在本目录执行 `lake build` 和 `lake exe axiom-check`，即可验证当前检出的版本。

- **`lake build`** 编译 L1 抽象元理论与 L2 线协议和 IR 后端精化模块。定理总索引列出源文件清单、公开定理数量以及 `sorry`/`admit` 扫描结果。[定理总索引](../THEOREM_INDEX.md)
- **`lake exe axiom-check`** 报告 `Gift` 导入树和 `Audit.GoldenVectors` 的实测声明数量。审计拒绝自定义公理，只允许传递依赖 `[propext, Classical.choice, Quot.sound]`。定理总索引记录锁定的审计基线。

## 2. Clean Spec v1.0 核心模块（`Gift/V1/`）与 L2 精化模块（`Gift/Refinement/`）

### `Gift/V1/`（L1 抽象模型：11 叶模块 + 1 桶）
1. `Gift/V1/LambdaGuaPurifiedCore.lean`：重建并升级 $\lambda_{\text{GUA}}$ 4+1 母代数、$\mathbf{JPI}_5$ 5 轴负能力格 $\mathbb{B}^5$、`!PureFrozen(Secret<T>)`、单源可见性格、`ArithFault 0x0010..0x0015` 与 SI 7 维量纲代数。
2. `Gift/V1/Grammar21WordLL1.lean`：重绑定 21 词词表（17+2+2）、`__*` 词法双下划线拒绝、18 级 Pratt `|>`/`..` 偏序、`DelimStack` ASI 与面向无限设计空间的 Universal Global Pareto 定理。
3. `Gift/V1/MemoryPerceusAndForkJoin.lean`：MVS-2A + Perceus 3 态 `rc_word` 单调迁移、禁 `rc_word < 0` `reuse`、`perceus_free_shell` `Acquire` fence、Place Trie `(1,1) ∧ ¬PartialMoved` 与 Fork-Join `ZstLinear` 安全。
4. `Gift/V1/UpqSpineAndWireABI.lean`：128-bit `UpqNode`、101 连续操作码 `0x00..=0x64`、32-bit `VecDesc`、17 项线协议尺寸、`GFC3-v1 Raw` 段 2 长度前缀单射性（消解 `lit==0` 碰撞）与 `GFTREC01` `H_n[0..48]` 链哈希。
5. `Gift/V1/Wall2TCBAndCTSignal.lean`：`mk_mask` 与 `invoked_ext_mask` 双独立 16-bit 掩码、`Direct Wasm-Det` 全模式禁 `Secret<T>`、`.text.gift_ct` 闭环、`R-02` NaN 规范化、`SIGTERM` Quiesce 与纯 AS-Safe `SIGSEGV`/`SIGBUS`、`A09-Core` vs `A09-Ext-Log`。
6. `Gift/V1/ToolchainCapsAndDDC.lean`：菱形调用边能力衰减与 `!Escape(C)` 防闭包走私、`TestOnly` 生产域隔离、白盒 `*_test.gift` 0 入度与两阶段 DDC 收敛。
7. `Gift/V1/AdjointEffectCalculus.lean`、`Gift/V1/SpacetimeAdjoint.lean`、`Gift/V1/Round15CoreTheorems.lean`、`Gift/V1/GaloisMBSEReflection.lean`、`Gift/V1/EpochMigrationL1.lean`：L1 伴随效应、时空光锥守恒、`NoAllocGate`/`Lex4`/`PolyCone`/`PO-8`、Galois MBSE 与热升级双模拟。

### `Gift/Refinement/`（L2 线协议与 IR 后端精化：2 模块）
1. `Gift/Refinement/Gfc3WireRefinement.lean`：`GFC3-CERT-v1` 头部/标志/SHA-256 绑定、反重言 ADT 结构相等可靠性与 12 微内核 Wall 2 合取精化（镜像 `crates/gift-tcb-core/src/gfc3.rs`、`tcb/gift-verdict-mux/src/lib.rs`、`bin/gift-verifier/src/main.rs`）。
2. `Gift/Refinement/BackendBisimulation.lean`：UPQ SSA 可观测迹语义、ELF64 / Wasm32 / Rust-0 前向模拟、无分支 `ct_select` 恒定时间迹独立性与多目标可观测等价（镜像 `crates/gift-ir/` 与 `crates/gift-codegen/`）。

## 3. 诚实边界说明
- 本工程已实现 **Level 1 抽象元理论模型** 与 **Level 2 线协议/IR 后端精化模型**（`Gfc3WireRefinement.lean`、`BackendBisimulation.lean`）的 Lean 4.36.0 机器证明。
- **Level 3 机械化 Rust 到 Lean 源码提取**（直接验证 Rust 编译器与验证器源码实现等价性）尚未完成；真实 Rust 源码、后端与机器产物的证据边界详见[信任边界](../../TRUST_BOUNDARY.md)与[开放缺口](../../OPEN_GAPS.md)。
