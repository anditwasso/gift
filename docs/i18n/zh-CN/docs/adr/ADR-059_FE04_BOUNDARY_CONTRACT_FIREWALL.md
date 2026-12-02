> **语言**: [English](../../../../adr/ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md) | **简体中文**

---
id: ADR-059
status: frozen
cell: I1,I5->O1,O4/Safety+Pareto
discipline: Verification/TypeTheory
axis: Soundness-Honesty
---

# ADR-059：`FE-04` 边界契约防火墙与零注解私有推导

- **状态**：已接受并锁定
- **细化规范**：[SPEC-M4](../../../../archive/README.md#v01-corpus-disposition) · 机检定理位于 `proofs/lean4/Gift/Frontend/Gift32_BidirectionalUnificationMgu.lean` 与 `proofs/lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean`

## 背景与核心冲突

无界的全程序 Hindley–Milner 推导存在两个严重工程缺陷：私有辅助函数中的微小修改会导致类型错误位置漂移至遥远的调用点，且跨模块签名不稳定会使增量编译早期截止缓存（`sig_hash`）失效。反之，强制对每个私有辅助函数编写完整显式注解又会降低简洁性。

## 决策

建立非对称的**边界契约防火墙（Boundary Contract Firewall）**：
1. **公开与端口边界强制显式契约（`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`）**：所有 `port` 签名以及导出的公开转移/函数都必须声明显式参数类型与非单元返回类型。
2. **零注解私有规则**：私有内部辅助函数在确定性复杂度预算下运行 Rank-1 Hindley–Milner + 双向推导，同时静态拒绝多态递归（`E-TYP-POLY-RECURSION`）。

## 被拒绝的备选方案与最小反例

- **被拒绝方案 A（省略导出项签名）**：下游模块会耦合到私有函数体，使跨模块报错爆炸半径扩大，并在每次编辑时触发全工作区级联重编译。
- **被拒绝方案 B（要求所有辅助函数显式标注完整类型与位宽）**：膨胀辅助函数样板代码，降低可读性与 token 效率。

## Pareto 依据与诚实边界

`Gift50`（桥接 `Gift32` MGU）将跨边界错误半径锁定为 `1`，将 50 ms 以内的增量缓存截止与简洁的私有辅助函数结合起来。诚实边界（`HB-01`）：多态递归因无法在有界单态化下闭合而被静态拒绝。

## 知识图谱边

- `[refines]` -> [SPEC-M4](../../../../archive/README.md#v01-corpus-disposition)
- `[proves]` -> `proofs/lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean`
- `[depends_on]` -> `proofs/lean4/Gift/Frontend/Gift32_BidirectionalUnificationMgu.lean`

## MECE 与规范性交叉引用

- **规范性类型与推导规范**：[`spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md`](../../../../../spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md) · [`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md)
- **MECE 边界宪法**：[`RFC-005` §3（类型系统、`CapVec5` 与 `JPI_5` 主推导）](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
