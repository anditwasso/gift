# Gift 形式化验证工程（Lean 4.36.0）

本目录包含 Gift 语言、编译器、运行时及分布式与安全子系统的机械化形式证明，基于 Lean 4.36.0 内核完成类型检查与公理审计。

## 1. 验证范围

证明套件位于 `proofs/lean4/Gift/`，由按七大验证域分目录组织的 57 个 Lean 4 模块（`Gift/{Core,Frontend,Semantics,Distributed,Security,Wall2,Integration}/`）、7 个域聚合模块与顶层伞形入口 [`lean4/Gift.lean`](lean4/Gift.lean) 构成，按七个正交验证域组织（完整 57 模块源码链接与规范追溯映射见 [THEOREM_INDEX.md](THEOREM_INDEX.md)）：

- **[Core](lean4/Gift/Core.lean)（12 模块）**：核心演算类型健全性、MVS-2A 非词法借用与 Perceus 内存复用、协议一致性、逻辑关系强规范化、分离逻辑框架规则与参数多态性。
- **[Frontend](lean4/Gift/Frontend.lean)（8 模块）**：44 条产生式 LL(1)/LL(2) 文法无歧义性、Maranget 模式矩阵完备性、双向类型统一（MGU）、表面语法繁化与信息论编码下界。
- **[Semantics](lean4/Gift/Semantics.lean)（12 模块）**：代数效应行多态与处理器安全、持久化 CPS 崩溃双模拟、全序 `TotalF64` 与定点数/量纲安全、关系查询代数 `RelPlan`、编译遍模拟、Salsa 增量缓存等价与 `gift-vm` 燃料终止性。
- **[Distributed](lean4/Gift/Distributed.lean)（8 模块）**：CALM/MPST 与分布式锁、结构化并发取消与 DST、良基活性与公平性、Escrow/CRDT 零协调安全、Raft 法定人数安全与 CAP/BFT 下界。
- **[Security](lean4/Gift/Security.lean)（7 模块）**：信息流控制（IFC/TINI）与恒定时间执行、供应链能力沙箱、Zone C FFI 防火墙、AI 代理策略门禁、Zanzibar ReBAC 与 BLAKE3 Merkle/SLSA 绑定。
- **[Wall2](lean4/Gift/Wall2.lean)（5 模块）**：Wall 2 三原语 GFC1 证明检查内核、非线性多面体锥与区间证书、MARCO MUS、CHC 不动点与 `Rust-0` 证据格单调性。
- **[Integration](lean4/Gift/Integration.lean)（5 模块）**：跨特性正交兼容、四轨道统一支柱、范式边界闭环、16 单元组合融合及端到端全栈保义定理。

## 2. 可信计算基（TCB）与公理约束

本工程的最小可信计算基限定为 Lean 4.36.0 校验内核及三项标准公理：`propext`、`Classical.choice` 与 `Quot.sound`（审计入口见 [`lean4/Audit/AxiomCheck.lean`](lean4/Audit/AxiomCheck.lean)）。[`lean4/lakefile.toml`](lean4/lakefile.toml) 全局启用 `autoImplicit = false`、`relaxedAutoImplicit = false` 与 `warningAsError = true`，严禁任何 `sorry`、`admit`、`unsafe` 或自定义 `axiom`。

## 3. 构建与全量审计命令

```bash
# 构建全部 57 个证明模块
cd proofs/lean4 && lake build

# 运行内核公理白名单审计
cd proofs/lean4 && lake exe axiom-check

# 执行仓库级零 sorry 门禁脚本（scripts/verify_lean_zero_sorry.sh）
bash scripts/verify_lean_zero_sorry.sh
```
