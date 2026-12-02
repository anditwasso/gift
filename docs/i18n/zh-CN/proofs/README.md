> **语言**: [English](../../../../proofs/README.md) | **简体中文**

# Gift 形式化证明（`proofs/`）

[`lean4/`](lean4/README.md) 项目在 [`proofs/lean4/Gift/`](../../../../proofs/lean4/Gift.lean) 下存放全部机检 **Level 1 (L1) 抽象形式化模型**。包含每个 `.lean` 模块、定理计数、行数与固定公理审计基线的实时生成目录位于 [THEOREM_INDEX.md](THEOREM_INDEX.md)（通过 `just docs-sync` / `python -B scripts/sync_docs.py` 重新生成）。

## 运行实时内核与公理验证

使用 [`lean4/lean-toolchain`](../../../../proofs/lean4/lean-toolchain) 中记录的固定 Lean 工具链：

```sh
just proofs
# 在 proofs/lean4/ 内的等价命令：
cd proofs/lean4 && lake build && lake exe axiom-check
```

- **公理与内核门禁**：[`lean4/Audit/AxiomCheck.lean`](../../../../proofs/lean4/Audit/AxiomCheck.lean) 验证活跃模块中的声明仅使用标准公理（`propext`、`Classical.choice`、`Quot.sound`），且零 `sorry` 或 `admit`。
- **静态注册表一致性**：`python -B spec/machine/check_clean_spec.py` 验证 `spec/machine/proof_registry_v1.json` 与 `Gift/V1/*.lean` 文件头不变量（`autoImplicit false`）。静态检查**不能**替代 `lake build`。
- **黄金向量与证据边界**：[`lean4/Audit/GoldenVectors.lean`](../../../../proofs/lean4/Audit/GoldenVectors.lean) 与 [`crates/gift-tcb-core/tests/gfc3_golden.rs`](../../../../crates/gift-tcb-core/tests/gfc3_golden.rs) 在 Lean 与 Rust 之间测试对齐的黄金向量。L1 与 L2/L3 保证边界请参见 [TRUST_BOUNDARY.md](../TRUST_BOUNDARY.md#3-诚实保证矩阵当前已验证-vs-已测试-vs-仍开放t0t3) 与 [OPEN_GAPS.md](../OPEN_GAPS.md)。

## 无环领域架构与证明准入契约

`proofs/lean4/Gift/` 下的模块遵循 [`lean4/Gift.lean`](../../../../proofs/lean4/Gift.lean) 中导入的严格无环分层顺序：

- **分层结构**：`Core`（停机/Rice、MVS-2A、分离逻辑、Pareto 基础）-> `Frontend`（21 词 LL(1)、Shannon 界限、Maranget、双向合一）-> `Semantics`（效应、`PersistedCps`、`Decimal`/单位、增量缓存）-> `Distributed`（CALM、MPST、结构化取消/DST、CAP/BFT `3f+1`）-> `Security`（TINI/`@ct`、Zone C 防火墙、ReBAC、能力/时间旅行）-> `Wall2`（`GFC1`/`GFC3`、多面体锥、MARCO MUS、CHC）-> `Integration`（16 格闭合与端到端融合），配合提炼后的 Clean Spec v1.0 核心（`V1`）与机械审计门禁（`Audit`）。绝不允许向 `Core` 或 `Wall2` 引入反向或循环导入。
- **新增定理模块要求**：
  1. 声明 `set_option autoImplicit false`（在 `Gift/V1/*.lean` 上由 `check_clean_spec.py` 机械强制）并在模块头中显式映射 `Theorem -> Target Model -> Concrete Rust Correspondence`。
  2. 当定理带有非平凡假设时，提供构造性的**非空虚见证**（`example` 或可满足性引理），证明前提可联合满足。
  3. 保持零 `sorry`、`admit`、`native_decide`、`unsafe` 与自定义 `axiom` 声明（`scripts/verify_lean_zero_sorry.sh`）。

明确记录定理的对象、假设、作用域与实现对应关系。标明哪些源码被导入 Lean 模型、哪些外部工具生成独立证据，以及哪些论文贡献了设计技术。使用实际的导入图与公理审计报告内核依赖；实现精化需要额外的对应关系及其独立证据。
