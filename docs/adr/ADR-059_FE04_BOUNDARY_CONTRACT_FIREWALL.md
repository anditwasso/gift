---
id: ADR-059
status: frozen
cell: I1,I5->O1,O4/Safety+Pareto
discipline: Verification/TypeTheory
axis: Soundness-Honesty
---

# ADR-059：`FE-04` 边界契约防火墙与私有规则零标注推导

- **状态**：已裁决锁定（Accepted & Locked）
- **精化规范**：[SPEC-M4](../archive/README.md#v01-corpus-disposition) · 机检定理位于 `Gift32` 与 `Gift50_FrontEndLocalityAndContracts.lean`

## 背景与核心冲突
全程序无界 Hindley–Milner 推导存在两大致命缺陷（Wadler 攻击 2）：内部辅助函数的微小实现改动会使错误报告漂移至数十行外的调用点，并摧毁 Salsa `GFI1` `sig_hash` 增量编译早停缓存；但若仿照传统语言强制每个函数标注完整类型，又丧失脚本级简洁体验。

## 裁决方案
设立非对称的**边界契约防火墙**：
1. **外部边界强制显式契约（`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`）**：凡 `port` 端口签名与导出 `entity` 公共变迁，一律强制显式声明参数类型及非单元返回类型。
2. **私有规则 100% 零标注**：所有内部因果规则自动执行 Rank-1 HM + DK 双向推导（配合实例化预算控制），静态禁绝多态递归（`E-TYP-POLY-RECURSION`）。

## 被否决方案与最小反例
- **否决方案 A（导出规则也省略签名）**：下游模块对内部实现改动高度敏感，既引起错误半径跨模块漂移，又导致每次编辑触发 `sig_hash` 全仓重编。
- **否决方案 B（强制所有函数写满类型与位宽）**：导致辅助规则可读性与 AI Token 经济性严重恶化。

## 帕累托最优理由与诚实边界
在 `Gift50`（桥接 `Gift32` MGU）中严格锁定跨边界错误半径 $= 1$，兼具亚 50ms 增量编译命中率与内部规则零样板流畅体验。诚实边界（`HB-01`）：多态递归因不可静态单态化闭环被明确拒绝。

## 知识图谱关联边（Knowledge Graph Edges）
- `[refines]` $\to$ [SPEC-M4](../archive/README.md#v01-corpus-disposition)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean`
- `[depends_on]` $\to$ `proofs/lean4/Gift/Frontend/Gift32_BidirectionalUnificationMgu.lean`
