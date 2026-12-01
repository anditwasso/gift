---
id: ADR-060
status: frozen
cell: I2,I3,I4->O1,O2,O3/Safety+Pareto
discipline: Compilers/Memory-Numerals
axis: Soundness-Honesty
---

# ADR-060：`FE-05` $N$ 元守恒位宽收缩、防崖哨兵与诚实 `QF_NIA` 边界

- **状态**：已裁决锁定（Accepted & Locked）
- **精化规范**：[SPEC-M4](../archive/README.md#v01-corpus-disposition) · 机检定理位于 `Gift49_OmegaElaborationSoundness.lean`

## 背景与核心冲突
1. 传统单变量区间分析面对 3 方或 4 方资金守恒律（`keep a + b + c <= 250`）退化为无穷上界 `[0, +∞)`，迫使结构体全部膨大为 `i64`/`i128`。
2. 无声自动窄化位宽后，若后续编辑无意造成字段越界或布局扩大，容易悄悄破坏 `port` 线协议兼容性或突破 64B 缓存行。
3. 变量乘除（`QF_NIA`）理论不可判定，编译器绝不能假装存在完备无溢出保证。

## 裁决方案
1. **$N$ 元（$n \ge 3$）Karr 仿射 $\otimes$ 模板多面体 $\otimes$ Octagon 推演**：联合非负前提与任意 $n$ 元 `keep` 线性守恒不等式/等式，在 `omega_stage6_bitwidth_bridge.rs` 自动推导紧上界并合成 `u8`/`u16`/`u32`/`u64`/`i128` 紧凑 `#[repr(C)]` 布局。
2. **双哨兵防崖机制**：
   - 跨 `port` 字段位宽超限触发硬错误 **`E-RANGE-PORT-OVERFLOW`**；
   - 内部热结构体相对 `schema.lock` 拓宽触发明确告警 **`W-OWN-LAYOUT-WIDENED`**。
3. **诚实非线性拦截**：未受显式前置守卫、显式 `round(...)` 或 `decide "..."` 约束的非线性算术强制报错 `E-VER-NONLINEAR-UNPROVED`（归口 `HB-01`）。

## 被否决方案与最小反例
- **否决方案 A（仅支持双字段 `a + b` 定界）**：最小反例 3 方托管 `Escrow(buyer, seller, fee)` 满足 `keep buyer + seller + fee == 200` 且各自 `>= 0` —— 仅处理双变量的分析器无法压缩为 `3 × u8`，导致 RAM 体积膨胀 6–12 倍。

## 帕累托最优理由与诚实边界
`Gift49` 正式证毕 $n \ge 3$ 守恒收缩及 3 方 `u8` / 4 方 `u16` 定理，活体 `rustc -O3 -D warnings` 实测省内存达 `7500`–`9375 bps`，同时彻底杜绝隐式 ABI 破裂与虚假非线性证明。

## 知识图谱关联边（Knowledge Graph Edges）
- `[refines]` $\to$ [SPEC-M4](../archive/README.md#v01-corpus-disposition)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift49_OmegaElaborationSoundness.lean`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/omega_stage6_bitwidth_bridge.rs`
