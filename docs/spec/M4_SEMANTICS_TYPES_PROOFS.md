---
id: SPEC-M4
status: frozen
cell: I1,I3,I4->O1,O2,O3/Safety+Liveness+Hyperproperty
discipline: Verification/TypeTheory-Numerics-Security
axis: Soundness-Honesty
---

# M4 · 静态语义、自动证明与诚实边界规约（$\text{HIR} \to \text{Verified CoreIR}$）

> **覆盖单元**：完整前端设计第 12–16 单元（隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)），定型 `FE-04` 边界契约防火墙、Maranget 决策树、`FE-05` $N$ 元守恒位宽防崖与 `QF_NIA` 诚实边界、并发恢复格及零泄漏诊断。

---

## 单元 12 · `FE-04` 边界契约防火墙、Rank-1 HM 与禁多态递归

1. **私有因果规则 100% 零标注推导**：
   采用 Rank-1 Hindley–Milner 合一（`Gift32`）与 Pierce–Turner / Dunfield–Krishnaswami 双向类型检查，配合实例化深度预算（`E-TYP-INST-LIMIT`），全部私有规则零手工类型标注。
2. **端口与导出实体强制显式签名（`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`）**：
   所有 `port` 成员签名与所有导出 `entity` 公共变迁/构造签名**必须显式声明参数类型及非单元返回类型**；缺失时立即报错 **`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`**。该防火墙将类型推导错误严格截断在单函数内部（Wadler 攻击 2 闭环，`Gift50` 与 `Gift32` 桥接证明错误半径 $= 1$），并支撑 `GFI1` `sig_hash` 早停。
3. **静默禁止多态递归（`E-TYP-POLY-RECURSION`）**：
   静态检测递归调用链中的非同构类型参数扩张并直接拒止，保证单态化必终止。

---

## 单元 13 · Maranget 决策树模式穷尽与冗余消除

全部 `match` 表达式经 DAG 共享 Maranget 模式矩阵引擎编译（`pattern_decision_tree.rs`、`Gift28`）：
- 未覆盖分支发射 **`E-TYP-NON-EXHAUSTIVE`** 并附具体反例见证构造子；
- 死分支/重复分支发射 **`E-TYP-UNREACHABLE-ARM`**；
- 带 `when` 守卫的模式分支按确定性顺序生成回溯测试矩阵。

---

## 单元 14 · `FE-05` 位宽防崖、$N$ 元守恒推演与诚实 `QF_NIA` 边界

1. **自由阿贝尔群 $\mathbb{Z}^k$ 量纲代数与单次舍入 `Decimal`**：
   量纲检查在编译期纯静态消去（`Gift08`/`Gift35`），零运行开销；`Decimal` 强制单次明确 `round(...)` 精度界定；浮点计算隔离在 Zone C `TotalF64`。
2. **$N$ 元（$n \ge 3$）Karr 仿射 $\otimes$ 模板多面体 $\otimes$ Octagon 守恒位宽收缩**：
   针对 `always f_i >= 0` 且满足线性守恒律 `keep f_1 + f_2 + ... + f_n <= M`（或 `== M`，含 3 方托管、4 方清算等 $n \ge 3$ 实体），联合域精确推导出每个字段上界 $f_i \le M$（`Gift49` 证明 $n \ge 3$ 健全性及 3 方 `u8` / 4 方 `u16` 定理），自动生成按对齐降序排列的 `#[repr(C)]` `u8`/`u16`/`u32`/`u64`/`i128` 紧凑内存布局（实测省 $7500$–$9375\text{ bps}$）。
3. **防崖双重哨兵**：
   - 当字段越过 `port` 边界的推断值域超出锁定线协议/边界位宽时，硬报 **`E-RANGE-PORT-OVERFLOW`** 并阻断构建。
   - 当热路径实体结构体相对 `schema.lock` 发生位宽或字节体积拓宽时，主动比对 `schema.lock` 并发射 **`W-OWN-LAYOUT-WIDENED`** 告警，杜绝静默缓存行越界。
4. **诚实非线性（`QF_NIA`）边界（`HB-01`）**：
   变量相乘/相除等非线性表达式若无法通过线性多面体定界，**拒绝伪造无溢出证明**（`E-VER-NONLINEAR-UNPROVED`），强制要求显式前置守卫、调用 `round(...)` 或显式 `decide "..."` 审批。

---

## 单元 15 · 并发、超时（`within`）、流式管道与 4 态恢复格 + IFC/TINI

基于无染色 `PersistedCps<S>` 降低异步/持久状态机：支持 `within` 确定性超时、`|>` 有界背压流管道、统一 4 态恢复格（`Ok | DomainErr | Retryable | FatalUnknown`，无损映射核心格 `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`），以及全路径 Mode 3 `Secret<T>` / `Untrusted<T>` 信息流无干涉检查（`Gift07`、`gift-security`）。

---

## 单元 16 · `decide` 4 阶段生命周期、QuickXplain/MARCO MUS 与零泄漏诊断防火墙

- `decide "决策依据"` 按 4 阶段演化：`Draft（草稿） -> Guarded（带守卫） -> Verified（已证明替换） -> Sealed（已审计签章）`；`--strict` 发布门禁默认拦截未消解的 `Draft`/`decide`。
- 约束冲突经 QuickXplain + 有界 MARCO MUS（`Gift31`）提取最小不可满足核心并经 `GFTSPAN1` 精确定位至源码；8 前缀 / 65 诊断码（及前端规范扩展码）严格屏蔽内部 `.rs` 路径、Rust IR 行号及学术黑话，统一生成 SARIF 2.1.0。

---

## 知识图谱关联边（Knowledge Graph Edges）
- `[depends_on]` $\to$ [SPEC-M3 名称与模块层](./M3_SCOPE_MODULE_EDITION.md)
- `[refines]` $\to$ [ADR-059 FE-04 边界契约防火墙](../adr/ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md)
- `[refines]` $\to$ [ADR-060 FE-05 N元守恒位宽与QFNIA诚实边界](../adr/ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md)
- `[proves]` $\to$ `proofs/lean4/Gift49_OmegaElaborationSoundness.lean` (`@spec(SPEC-M4)`)
- `[proves]` $\to$ `proofs/lean4/Gift50_FrontEndLocalityAndContracts.lean` (`@spec(SPEC-M4)`)
- `[refines]` $\to$ `crates/gift-v1-frontend/src/omega_stage6_bitwidth_bridge.rs` (`@spec(SPEC-M4)`)
