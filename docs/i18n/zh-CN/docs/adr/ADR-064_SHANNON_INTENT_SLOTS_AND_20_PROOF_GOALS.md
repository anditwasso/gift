> **语言**: [English](../../../../adr/ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md) | **简体中文**

---
id: ADR-064
status: frozen
cell: I1-I5->O1-O4/Pareto
discipline: Meta/Information-Theory
axis: Shannon-Intent-Optimality
---

# ADR-064：香农信源–信道最优、6 意图槽位完备基、20 证明目标与 `TD-1`–`TD-5` 最终裁决

- **状态**：已裁决锁定（Accepted & Locked）
- **精化规范**：[宪法总纲](../archive/README.md#v01-corpus-disposition) · [M1](../archive/README.md#v01-corpus-disposition) · [M2](../archive/README.md#v01-corpus-disposition) · [M3](../archive/README.md#v01-corpus-disposition) · [M4](../archive/README.md#v01-corpus-disposition) · [M5](../archive/README.md#v01-corpus-disposition)

## 核心裁决
1. **6 正交意图槽位**：语言语法不硬编码任何业务意图，仅提供 6 个正交意图槽位（本体、因果、法则、量纲、边界/时间、未知洞），一切条件熵 $H(\text{Detail} \mid \text{Intent}) = 0$ 的机械细节（位宽、对齐、借用、溢出擦除、异步着色）编码长度严格为 0 bit。
2. **香农信道纠错冗余律**：保留的一切显式标记（`FE-04` 边界签名、`<-` vs `=`、`check ... else`、`always`/`keep`/`never`）均为最小纠错校验位，确保错误半径 $= 1$ 且脱离 IDE 10 行切片局部失真 $= 0$。
3. **5 项帕累托前沿裁决（`TD-1`–`TD-5`）永久锁死**：
   - `TD-1`：纳入唯一有界循环 `for`（及循环内 `break`/`continue : Never`），永久禁 `while`/`loop`；
   - `TD-2`：前导 `_helper` 表模块私有，跨包 4 级可见性归 `gift.toml [exports]`；
   - `TD-3`：扁平早退独立为 `check cond else { e : Never }`（零 `when` 重载）；
   - `TD-4`：`port` 独占脏外部效应，纯静态泛型约束用结构函数签名 `T: { ... }`；
   - `TD-5`：砍掉双模式 `:` 缩进块，唯一锁定 `{ ... }` 代码块与 `[:]` 映射。
4. **20 项封闭证明目标（`G-01`–`G-20`）**：严格由 4 跳相变（$I \to S \to T \to C \to M$）× 4 公理（唯一、保真、完备、最优）导出，由 `Gift01`–`Gift55` 首尾复合闭环。

## MECE & Normative Cross-References

- **Selective Control & Zero-Keyword Domain Closure**: [`../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`](../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [`../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **Normative Core Constitution & Proof Matrix**: [`../../spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`../concepts/VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md)
- **MECE Concept Boundary Constitution**: [`../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
