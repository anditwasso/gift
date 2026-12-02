> **语言**: [English](../../../../architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) | **简体中文**

# Rust 代码质量可判定性、三级分诊矩阵与九条意图红线（`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS`）

- **文档标识**：`GIFT-ARCH-RUST-DECIDABILITY-2026` · **Baseline `v0.2.0` (27-Crate Workspace)**
- **信息架构定位**：Plane 3 编译器可判定性与人类主权规范（`docs/architecture/`）—— 将“三层可计算性谱系”、“Rust-0 三级机械化分诊标准”、“GoF/宏观架构三分类”及“正则 vs SSA 算法边界”收敛为**同一张可判定性-分诊-实现因果总表（`§1`）**，并与九条人类意图红线唯一权威表（`§2 HIR-01`–`HIR-09`）形成双向闭合。
- **关联单一权威源**：[`VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md)（`Law 1..5`, `HB-01..08`, 统一 `T0`–`T3` 证明层级） · [`LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`](../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md)（`Gift68`） · [Rust-0 代码生成标准](RUST0_MASTERPIECE_CODEGEN_STANDARD.md) · [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) · [`docs/domains/README.md`](../domains/README.md)（10 大行业零关键词域架构）

## 1. 统一可判定性谱系 × 三级机械化分诊 × 模式/算法边界总表

因 Rice 定理、Matiyasevich `QF_NIA` 与物理微架构开放性（[`Law 1`–`Law 5`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md)），Gift **只允许用一根轴线**统筹全部代码质量属性、GoF 模式消融、宏观架构边界及正则/SSA 算法选用，禁止把“理论层级”“分诊级别”“模式分类”割裂成多张互不关联的表：

| 分诊与可判定层级 | 理论可计算性与准入判据 | 算法载体边界（正则 vs SSA/E-Graph） | 编程范式 / GoF / 宏观架构归属 | Gift & Rust-0 确定性执行与失效封闭底线 | 权威载体 Crate / 文档 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Tier 1 / `AUTO_MECHANIZE`**<br>*(精确可判定 $O(N)$–$O(N\log N)$ · 无条件确定性机械化)* | 零条件意图的表层机械税（[`Gift68`](../../../../../proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean)）、严格多项式语义保真、**0 条 `HIR` 冲突** | **语义重写**严禁正则窥孔，**MUST** 经由 SSA/CFG/E-Graph（`unified_kernel`、`sccp_gvn_licm`、`egraph`、`sea_of_nodes_gcm`、`liveness_layout`）执行；**文本扫描**仅用于终态红线卫生检查（`R01`–`R16`） | **类 A：语言固有消融**（Strategy / Command / Visitor / Iterator / Null Object / State / Guard / Builder / Singleton） | 默认自动执行：21 词 LL(1)、`unit` 量纲消去、MVS-2A 只读非 `Copy` 参数借用降级、`.clone() -> move` 末次使用消去、无中间 `Vec` 迭代管道、`step_in_place` / 闭式枚举静态分发、私有字段自然对齐降序、有界 E-Graph 化简、`#![forbid(unsafe_code)]` 与 `10,000 bps` `R01`–`R16` 审查 | `gift-syntax` · `gift-typeck` · `gift-mem` · `gift-ir` · `gift-codegen` (`rust0_masterpiece.rs`) |
| **Tier 2 / `GATED_MECHANIZE`**<br>*(半可判定 / 物理敏感 · 证明或预算门控机械化)* | 一般情形不可判定（`QF_NIA`、跨硬件缓存/并发、跨 pass 等价），由每项变换独立声明证明、纯度或配置前提，并遵循该算子的预算 | **依赖分析与区间门控**严格收口于 `range_cert`（`i128` 区间 + 按需局部 CEGAR 八边形）、`polyhedral_vec`（`i128` GCD/Banerjee）、`ipo_inliner`（32 KiB L1i）与 `pgo_bolt_layout`；**严禁启发式无证猜测** | **类 B：确定性后端映射**（Hexagonal Ports & Adapters、Actor/CSP/Async 并发映射、封闭静态分发） | **缺失证明、未达门限或超时 `MUST` 失效封闭回退**：算术擦除（`can_erase_overflow`）无有效 `VerifiedRange` (`GFC3-RNG-*`) 必回退 `checked_*`；`PersistedCps` 零染色状态机落盘；优化前后须经 `--verify-diff`（`diff_oracle.rs`，含 `Return`/`Trap` 终端态）与 `GFTREC01` / Porcupine 线性一致性预言机校验 | `gift-verify` (`range_cert.rs`, `smtlib.rs`) · `gift-effect` · `gift-runtime` · `gift-tcb-core` |
| **Tier 3 / `EXPLICIT_HUMAN_CHOICE_OR_LLVM`**<br>*(人类主权 `HIR-01..09` 与开放物理后端)* | **轨 A（人类主权）**：认知/领域边界与组织演化权衡。<br>**轨 B（后端委派）**：目标指令选择、寄存器着色与微架构乱序 | 不得用语法糖或编译器“猜意图”；轨 B 原生指令调度与底层着色由专用后端执行，**禁止在 IR 层私改 `HIR` 契约** | **类 C：不可机器化宏观权衡**（Event Sourcing vs CRUD、CQRS、Saga 补偿拓扑、CAP 强一致 vs 最终一致、Sync RPC vs Async Queue、单体 vs 微服务，受 `HIR-09` 锁定） | 轨 A 由 21 词 Clean Spec、`port` 与 [`AUTHORING_IDIOMATIC_GIFT.md`](../guides/AUTHORING_IDIOMATIC_GIFT.md) 显式锁定；轨 B 委派 [`crates/gift-codegen`](../../../../../crates/gift-codegen/) 原生/Cranelift/`rustc -O3` 后端并经 Wall 2 门（`gift-mk-*`）与 `--verify-diff` 核验（`T0`–`T2.5` 实证边界，`T3` 开放） | `bin/giftc` · `crates/gift-codegen` · `tcb/gift-mk-*` · `bin/gift-verifier` |

## 2. 九条人类意图红线唯一权威总表（`HIR-01`–`HIR-09`）

本表为全仓 **`HIR-01`–`HIR-09`** 唯一维护源，每条红线直接锚定 [`VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md) 的物理/数学定律与诚实边界：

<a id="human-intent-redlines"></a>

| 编号 | 红线名称 | 因果源头（`Law` & `HB`） | 严禁静默机械化行为（MUST NOT） | 强制显式表层或机械门禁出口（MUST） |
| :-: | :--- | :--- | :--- | :--- |
| **`HIR-01`** | 领域模型、状态跃迁与量纲 | `Law 2`, `Law 3` | 严禁擅自合并领域类型、虚构 `<-`/`+=`/`-=` 跃迁或抹平 `Decimal<S>` / `unit` 物理/货币量纲差异。 | 由作者通过 `type`、`unit` 与显式状态跃迁声明。 |
| **`HIR-02`** | 不变式、守恒律与舍入策略 | `Law 1`, `Law 3`, `HB-01` | 严禁静默选定金融/工程舍入模式、放宽 `always`/`keep`/`never` 或无证擦除受检算术。 | 显式书写不变量、舍入模式或持有效 `VerifiedRange` 证书。 |
| **`HIR-03`** | 效应权限、三区与污点边界 | `Law 3`, `Law 4`, `HB-02` | 严禁静默扩大效应权限、跨 `Zone A/B/C` 迁移代码或剥离 `Untrusted<T>` / `Secret<T>` / `Phi<T, P>` 双污点格隔离。 | 显式 `port`、`CapabilityPolicy` 与边界净化器声明。 |
| **`HIR-04`** | 分布式协调、超时与四态恢复 | `Law 5`, `HB-07` | 严禁对 `Outcome::Cancel`/`Halt` 静默重试、捏造 `within` 超时或引入隐式墙钟。 | 显式声明 `within` 边界并对 `Outcome4` 四态编写对账/终止分支。 |
| **`HIR-05`** | 算法选型与未决证明洞 | `Law 1`, `HB-01`, `HB-04` | 严禁静默替换为不同渐近复杂度算法、删除 `decide("reason")` 或伪升 `Unknown` 为 `Proven`。 | 保留 `decide("reason")`、`check` 守卫或显式算法/引理结构（证据格 $\sqcap$）。 |
| **`HIR-06`** | 访问模式与内存布局权衡 | `Law 4`, `HB-06` | 严禁无授权静默 `AoS <-> SoA` 转置、更改关联容器语义或盲目施加 `align(64)` 填充。 | 由源码/配置显式授权，否则保持自然对齐降序零填充。 |
| **`HIR-07`** | 可观测失败点可见性 | `Law 3`, `Law 5`, `HB-07` | 严禁吞并、重排、隐藏可观测失败/早退点（`?`、`check`、`Outcome4`），禁降级为 `.unwrap()`。 | 保持故障路径与 `GFTSPAN1` 一一对应并标 `#[cold]`。 |
| **`HIR-08`** | 公共 SemVer 与 ABI 稳定性 | `Law 3`, `Law 4`, `HB-02` | 严禁重排公开线缆 `#N` 声明序、变更公开枚举判别值或静默提升公开函数为 `pub const fn`。 | 受 `GFABI1` 声明序规则（[`contracts/README.md`](../../contracts/README.md)）与 `giftc compat-check` 保护。 |
| **`HIR-09`** | 宏观架构与演进拓扑权衡 | `Law 3`, `Law 5`, `HB-07` | 严禁静默在源码与 `port` 外猜测 Event Sourcing/CRUD、CQRS、Saga、RPC/队列或一致性格局。 | 在源码模块与 `port` 架构契约中显式锁定（对应 Tier 3 类 C）。 |

> 验证命令统一收口于 [`scripts/README.md`](../../scripts/README.md) 与 [`TOOLCHAIN.md`](../reference/TOOLCHAIN.md)（常用快捷复核：`just dag && just sloc` 或 `cargo run --locked -p giftc -- inspect examples/v1_showcase/02_fib_compute.gift`）。
