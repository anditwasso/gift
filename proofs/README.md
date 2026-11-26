# Gift 形式化验证工程（Lean 4.36.0）

本目录包含 Gift 语言、编译器、运行时及分布式与安全子系统的机械化形式证明，基于 Lean 4.36.0 内核完成类型检查与公理白名单审计。

## 1. 验证范围与证明体系

证明套件位于 `proofs/lean4/Gift/`，由按七大验证域分目录组织的 64 个 Lean 4 模块（`Gift/{Core,Frontend,Semantics,Distributed,Security,Wall2,Integration}/`）、7 个域聚合模块与顶层伞形入口 [`lean4/Gift.lean`](lean4/Gift.lean) 构成，涵盖 `Gift01`–`Gift58` 全栈健全性证明及 `Gift59`–`Gift64` 16 单元四跳全链与无限可行设计空间全域 Pareto 前沿证明（完整 64 模块源码链接、规范追溯与 `G-01`–`G-20` 定理符号映射见 [THEOREM_INDEX.md](THEOREM_INDEX.md)）：

- **[Core](lean4/Gift/Core.lean)（12 模块）**：核心演算类型健全性、MVS-2A 非词法借用与 Perceus 内存复用、协议一致性、逻辑关系强规范化、分离逻辑框架规则、停机/Rice 不可判定性（`Gift41`）与参数多态性。
- **[Frontend](lean4/Gift/Frontend.lean)（9 模块）**：44 条产生式 LL(1)/LL(2) 文法无歧义性、Maranget 模式矩阵完备性、双向类型统一（MGU）、表面语法繁化、信息论编码下界，以及 Hop 1 表面语法全链与基于 LL(1)/基底维度下界的全域 $\forall L$ Pareto 最优性证明（`Gift60`）。
- **[Semantics](lean4/Gift/Semantics.lean)（13 模块）**：代数效应行多态与处理器安全、持久化 CPS 崩溃双模拟、全序 `TotalF64` 与定点数/量纲安全、关系查询代数 `RelPlan`、编译遍模拟、Salsa 增量缓存等价、`gift-vm` 燃料终止性，以及 Hop 2 静态语义全链与基于 Rice/停机不可判定性下界的全域 $\forall L$ Pareto 最优性证明（`Gift61`）。
- **[Distributed](lean4/Gift/Distributed.lean)（9 模块）**：CALM/MPST 与分布式锁、结构化并发取消与 DST、良基活性与公平性、Escrow/CRDT 零协调安全、Raft 法定人数安全、CAP/BFT 下界（`Gift42`），以及 Hop 3 降级与分布式语义全链与基于 CAP/FLP 不可能性下界的全域 $\forall L$ Pareto 最优性证明（`Gift62`）。
- **[Security](lean4/Gift/Security.lean)（7 模块）**：信息流控制（IFC/TINI）与恒定时间执行、供应链能力沙箱、Zone C FFI 防火墙、AI 代理策略门禁、Zanzibar ReBAC 与 BLAKE3 Merkle/SLSA 绑定。
- **[Wall2](lean4/Gift/Wall2.lean)（6 模块）**：Wall 2 三原语 GFC1 证明检查内核、非线性多面体锥与区间证书、MARCO MUS、CHC 不动点、`Rust-0` 证据格单调性，以及 Hop 4 机器执行与 Wall 2 全链与基于双墙 TCB 分离下界的全域 $\forall L$ Pareto 最优性证明（`Gift63`）。
- **[Integration](lean4/Gift/Integration.lean)（8 模块）**：跨特性正交兼容、四轨道统一支柱、范式边界闭环、16 单元组合融合、`G-17` 端到端全栈保义定理（`Gift48`）、`G-18` ADR-071 统一 v3 闭环（`Gift58`）、`G-20` 无限可行设计空间全域 Pareto 最优性（`Gift59`），以及将 `G-01`–`G-16`、`G-17`、`G-18` 与 `G-20` 统一归约的顶层主定理 `Gift.Grand16Cell.grand_16cell_full_chain_and_pareto_master`（`Gift64`）。

## 2. 全域 Pareto 证明方法论与边界声明

1. **无限空间全域量化（$\forall L$）而非有限评分表**：`Gift59`–`Gift64` 的核心 Pareto 定理均以选择性控制（Selective Control，即人类仅声明必要领域意图与不变式，编译器自动推断内存、并发、持久化与证明搜索等机械细节）及形式化不可能性定理为可行域约束，证明在全部可行语言设计空间中不存在严格 Pareto 支配者；主定理不依赖有限竞品集合的手工评分表。
2. **形式化结论与实证假设的严格区分**：本套件机械化证明的范畴严格限定为给定形式化公理与不可能性下界下的逻辑健全性、可判定边界及多目标前沿非支配性；涉及人类认知负荷、工程迁移成本或大语言模型生成准确率等经验性指标，均需通过独立实证基准评估，不作为形式证明前提。

## 3. 可信计算基（TCB）与公理审计

本工程的最小可信计算基限定为 Lean 4.36.0 校验内核及三项标准公理：`propext`、`Classical.choice` 与 `Quot.sound`。[`lean4/lakefile.toml`](lean4/lakefile.toml) 全局启用 `autoImplicit = false`、`relaxedAutoImplicit = false` 与 `warningAsError = true`，严禁任何 `sorry`、`admit`、`unsafe`、`partial` 或自定义 `axiom`。

公理审计入口 [`lean4/Audit/AxiomCheck.lean`](lean4/Audit/AxiomCheck.lean) 对全部 64 个模块中的所有声明执行传递公理白名单扫描，并对以下核心顶层定理显式输出 `#print axioms`：

- `Gift.Pareto.giftOptimal_universal_pareto_optimal` 与 `Gift.Pareto.giftOptimal_no_feasible_dominator`（`G-20` 全域 Pareto 前沿）
- `Gift.Hop1.hop1_g04_pareto_optimal`、`Gift.Hop2.hop2_g08_pareto_optimal`、`Gift.Hop3.hop3_g12_pareto_optimal` 与 `Gift.Hop4.hop4_g16_pareto_optimal`（四跳全域 Pareto 最优性）
- `Gift48.gift_whole_stack_end_to_end_theorem`、`Gift48.concrete_stack_end_to_end_safe`（`G-17` 全栈融合）与 `Gift58_UnifiedV3ClosureAndSoundness.*`（`G-18` v3 闭环）
- `Gift.Grand16Cell.grand_16cell_full_chain_and_pareto_master`（`Gift64` 16 单元四跳全链与全域 Pareto 联合主定理）

## 4. 构建与全量审计命令

```bash
# 构建全部 64 个证明模块
cd proofs/lean4 && lake build

# 运行内核公理白名单审计与关键主定理公理打印
cd proofs/lean4 && lake exe axiom-check

# 执行仓库级零 sorry 门禁脚本（scripts/verify_lean_zero_sorry.sh）
bash scripts/verify_lean_zero_sorry.sh
```
