# Gift Core v1.0 统一 Lean 4.36.0 形式化证明工程

本目录为完整可独立 `lake build` 与 `lake exe axiom-check` 的 Lean 4.36.0 统一证明工程（`autoImplicit = false`、`relaxedAutoImplicit = false`、`warningAsError = true`、0 外部网络依赖、0 `sorry`、0 自定义 `axiom`、0 `unsafe`、0 `partial`）。

## 1. 实机验证状态（Lean 4.36.0 / Lake 5.0.0）
- **`lake build`**：全部 **95** 个 `.lean` 文件（原仓 `94d27b90` 融合 81 文件（含 `Gift.lean`、`Audit/AxiomCheck.lean`、`Audit/GoldenVectors.lean`、`Gift/Integration/Gift70_OutliningAnd3ZoneClosure.lean`） + Clean Spec v1.0 核心 `Gift/V1/` 12 文件 + L2 Wire/IR Refinement `Gift/Refinement/` 2 文件，共 **1,820** 条定理：**1,771** 条公开定理 + **49** 条私有定理，0 `sorry`，0 自定义 `axiom`，0 `unsafe`，0 `partial`）100% 编译通过。
- **`lake exe axiom-check`**：实机审计 **27,337** 条声明、**85** 个模块（84 个 `Gift.*` 叶模块 + `Audit.GoldenVectors`，强制门限 `minCheckedDeclarations = 24,500`、`minGiftModules = 83` 与全部 11 个 `Gift.V1.*` 必检白名单），全部仅依赖 Lean 4 标准三公理 `[propext, Classical.choice, Quot.sound]`。

## 2. `Gift/V1/` Clean Spec v1.0 L1 核心与重绑定模块（11 叶模块 + 1 桶）
1. `Gift/V1/LambdaGuaPurifiedCore.lean`：重建并升级 $\lambda_{\text{GUA}}$ 4+1 母代数、$\mathbf{JPI}_5$ 5 轴负能力格 $\mathbb{B}^5$、`!PureFrozen(Secret<T>)`、单源可见性格、`ArithFault 0x0010..0x0015` 与 SI 7 维量纲代数。
2. `Gift/V1/Grammar21WordLL1.lean`：重绑定 21 词词表（17+2+2）、`__*` 词法双下划线拒绝、18 级 Pratt `|>`/`..` 偏序、`DelimStack` ASI 与面向无限设计空间的 Universal Global Pareto 定理。
3. `Gift/V1/MemoryPerceusAndForkJoin.lean`：MVS-2A + Perceus 3 态 `rc_word` 单调迁移、禁 `rc_word < 0` `reuse`、`perceus_free_shell` `Acquire` fence、Place Trie `(1,1) ∧ ¬PartialMoved` 与 Fork-Join `ZstLinear` 安全。
4. `Gift/V1/UpqSpineAndWireABI.lean`：128-bit `UpqNode`、101 连续操作码 `0x00..=0x64`、32-bit `VecDesc`、17 项线协议尺寸、`GFC3-v1 Raw` 段 2 长度前缀单射性（消解 `lit==0` 碰撞）与 `GFTREC01` `H_n[0..48]` 链哈希。
5. `Gift/V1/Wall2TCBAndCTSignal.lean`：`mk_mask` 与 `invoked_ext_mask` 双独立 16-bit 掩码、`Direct Wasm-Det` 全模式禁 `Secret<T>`、`.text.gift_ct` 闭环、`R-02` NaN 规范化、`SIGTERM` Quiesce 与纯 AS-Safe `SIGSEGV`/`SIGBUS`、`A09-Core` vs `A09-Ext-Log`。
6. `Gift/V1/ToolchainCapsAndDDC.lean`：菱形调用边能力衰减与 `!Escape(C)` 防闭包走私、`TestOnly` 生产域隔离、白盒 `*_test.gift` 0 入度与两阶段 DDC 收敛。
7. `Gift/V1/AdjointEffectCalculus.lean`、`Gift/V1/SpacetimeAdjoint.lean`、`Gift/V1/Round15CoreTheorems.lean`、`Gift/V1/GaloisMBSEReflection.lean`、`Gift/V1/EpochMigrationL1.lean`：L1 伴随效应、时空光锥守恒、`NoAllocGate`/`Lex4`/`PolyCone`/`PO-8`、Galois MBSE 与热升级双模拟。

## 3. `Gift/Refinement/` L2 Wire/IR Refinement 模块（2 叶模块，29 条定理）
1. `Gift/Refinement/Gfc3WireRefinement.lean`（20 条定理：16 公开 + 4 私有）：精确形式化 `crates/gift-tcb-core/src/gfc3.rs` 中的 `GFC3-CERT-v1` 48 字节头部 / 16 字节前缀 / SHA-256 域分离绑定、Anti-Taut ADT 结构等价性校验与 `tcb/gift-verdict-mux` 12 微内核合取门控，机械证明 `header_flags_tamper_changes_binding`、`proof_bytes_tamper_changes_binding`、`anti_taut_adt_soundness`、`all_twelve_microkernels_conjunction`。
2. `Gift/Refinement/BackendBisimulation.lean`（9 条定理：9 公开 + 0 私有）：形式化 UPQ SSA 可观测事件迹语义与跨 `ELF64` / `Wasm32` / `Rust-0` 前向模拟，机械证明 `forward_sim_preserves_termination`、`forward_sim_preserves_exit_code`、`ct_select_branchless_trace_independence`、`multi_target_observable_equivalence`。

## 4. 诚实边界与证明层级路线图（L1 / L2 / L3）
- **Level 1（Abstract Specification Model，82 个叶模块）**：证明语言核心代数、类型/记忆/效应/分布式/安全与 12 微内核 TCB 规范的内部一致性，不直接等价于 Rust 源码实现无缺陷（存在 Model-Code Drift）。
- **Level 2（Wire/IR Refinement，2 个叶模块：`Gift.Refinement.*`）**：在 Lean 4 中按字节级线协议与 IR 语义精确建模 `GFC3-CERT-v1` 绑定、Anti-Taut ADT 判定、12 微内核合取与跨后端可观测迹前向模拟，并与实机验证脚本 `scripts/verify_cross_target_live.py` 形成双向对应；但模型本身仍为手写 Lean 精化规范，尚未经由自动源码提取器与 Rust MIR 建立机械连接。
- **Level 3（Extraction & Translation Validation Roadmap，规划中）**：面向 `crates/gift-tcb-core` 与 `tcb/*` Rust 源码的自动提取（如 Charon/Aeneas）及编译器每次构建的逐指令翻译验证（Translation Validation），将在后续路线图中逐步闭合。
