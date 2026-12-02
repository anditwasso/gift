> **语言**: [English](../../../../adr/ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md) | **简体中文**

---
id: ADR-060
status: frozen
cell: I2,I3,I4->O1,O2,O3/Safety+Pareto
discipline: Compilers/Memory-Numerals
axis: Soundness-Honesty
---

# ADR-060：`FE-05` $N$ 元守恒位宽收窄、悬崖哨兵与诚实 `QF_NIA` 边界

- **状态**：已接受并锁定
- **细化规范**：[SPEC-M4](../../../../archive/README.md#v01-corpus-disposition) · 机检定理位于 `proofs/lean4/Gift/Frontend/Gift49_OmegaElaborationSoundness.lean`

## 背景与核心冲突

1. 经典的单变量区间分析在三方或四方守恒律（`keep a + b + c <= 250`）上会退化为 `[0, +∞)`，迫使结构体不必要地拓宽为 `I64`/`I128`。
2. 静默自动位宽收窄在后续编辑拓宽某个字段时，存在破坏 `port` 线协议兼容性或跨越 64 B 缓存行边界的风险。
3. 非线性变量乘法与除法（`QF_NIA`）在一般情况下不可判定；编译器绝不能为无保护的非线性算术伪造完备溢出证明。

## 决策

1. **$N$ 元（$n \ge 3$）仿射 $\otimes$ 模板多面体 $\otimes$ 八角形域收窄**：在 `omega_stage6_bitwidth_bridge.rs` 中将非负前置条件与 $n$ 元线性 `keep` 守恒等式/不等式结合，推导出紧凑上界并合成紧凑的 `#[repr(C)]` 布局（`u8`/`u16`/`u32`/`u64`/`i128`）。
2. **双重悬崖哨兵护栏**：
   - 跨越 `port` 字段位宽上限触发硬错误（`E-RANGE-PORT-OVERFLOW`）。
   - 相对于 `schema.lock` 拓宽内部热路径结构体发出显式布局拓宽警告（`W-OWN-LAYOUT-WIDENED`）。
3. **诚实非线性拒绝**：缺少显式前置保护、显式舍入或显式 `decide "..."` 空洞的非线性整数算术失败关闭（`E-VER-NONLINEAR-UNPROVED`，归入 `HB-01`）。

## 被拒绝的备选方案与最小反例

- **被拒绝方案 A（仅限二元 `a + b` 界限）**：最小反例 —— 带 `keep buyer + seller + fee == 200` 与非负字段的三方 `Escrow(buyer, seller, fee)`。二元分析器无法将这些字段收窄为 `3 × u8`，使结构体内存占用膨胀 6–12 倍。

## Pareto 依据与诚实边界

`Gift49` 形式化了 $n \ge 3$ 守恒收窄（包括三方 `u8` 与四方 `u16` 定理），在防止静默 ABI 漂移与虚假非线性溢出声明的同时带来显著内存节省。

## 知识图谱边

- `[refines]` -> [SPEC-M4](../../../../archive/README.md#v01-corpus-disposition)
- `[proves]` -> `proofs/lean4/Gift/Frontend/Gift49_OmegaElaborationSoundness.lean`
- `[refines]` -> `crates/gift-v1-frontend/src/omega_stage6_bitwidth_bridge.rs`

## MECE 与规范性交叉引用

- **规范性类型、范围与验证规范**：[`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md)
- **MECE 边界宪法**：[`RFC-005` §3（类型系统）与 §9（验证与 `T0–T3` 层级）](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
