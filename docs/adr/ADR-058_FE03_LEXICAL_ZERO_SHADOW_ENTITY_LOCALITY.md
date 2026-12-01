---
id: ADR-058
status: frozen
cell: I1->O1,O3/Safety
discipline: Compiler/Modularity
axis: Referential-Locality
---

# ADR-058：`FE-03` 词法级零字段遮蔽与仅实体可变局部性

- **状态**：已裁决锁定（Accepted & Locked）
- **精化规范**：[SPEC-M3](../archive/README.md#v01-corpus-disposition) · 机检定理位于 `Gift50_FrontEndLocalityAndContracts.lean`

## 背景与核心冲突
免除 `self.` 前缀后，`always buyer + seller == total` 等规律极大提升了可读性；但如果实体内函数参数或局部变量允许与字段重名，或外部普通函数能任意原地修改共享引用，则会同时遭遇静默遮蔽（Shadowing）与跨函数别名远距破坏（Hickey 反驳攻击）。

## 裁决方案
1. **词法级零字段遮蔽（`E-SCOPE-FIELD-SHADOW`）**：实体块内任何因果规则或变迁的参数名及局部变量名，绝对禁止与所属实体的字段名冲突；命中即静态报错拦截。
2. **仅实体自身字段允许 `+=` / `-=` / 赋值状态跃迁**：只有当前实体内部规则可直接修改自身字段；外部入参与独立因果规则 100% 不可变且引用透明。

## 被否决方案与最小反例
- **否决方案 A（强制处处写 `self.`）**：在 `always`/`keep` 高密度数学定律中制造大量表层重复噪音。
- **否决方案 B（允许静默遮蔽字段）**：最小反例 `deposit(buyer: Int) { buyer += 10 }` —— 开发者意图更新账户字段却静默递增了只读值参数，账本金额零变化而类型检查却放行。

## 帕累托最优理由与诚实边界
同时达成“零 `self.` 噪音”与“零静默遮蔽 / 零跨函数别名破坏”，无缝降级为 MVS-2A 零别名借用（`Gift03`、`Gift50`）。代价边界：实体内部参数须采用区分性命名（如 `delta`、`recv_buyer`）。

## 知识图谱关联边（Knowledge Graph Edges）
- `[refines]` $\to$ [SPEC-M3](../archive/README.md#v01-corpus-disposition)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/unified_direct_lower.rs`
