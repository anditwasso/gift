# Gift 统一工程宪法（层 0 SSOT 摘要投影）

- **文档编号**：`GIFT-CONST-L0-2026`
- **版本**：`v2.9`（与 `SPEC-CONST-00` 及 `ADR-066` 完全对齐）
- **遵循标准**：ISO/IEC/IEEE 42010:2022、RFC 2119 / RFC 8174
- **层级定位**：层 0（层 1 `docs/spec/` 的工程摘要投影）
- **权威来源**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`BOUNDARY_MANIFEST.json`](../../../BOUNDARY_MANIFEST.json) · [`核心产品与运行时不变量`](../CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md) · [`ADR-066`](../../adr/ADR-066_Truth_Alignment_And_Conflict_Resolution.md)

---

## 一、元方法论与认知纪律（`G1–G10`）

1. **零夸大与可证伪边界（`GOV-01` / `G1`）**：所有声明必须明确前置条件、可判定界限与实证来源，严禁“100% 无缺陷”“永远可判定”等不可证伪宣传。
2. **证据准入三级划分（`GOV-03`）**：
   - **`[Tier-A]`（已实装并活体验证）**：已在 `crates/` 通过 `cargo test` / `gate*` / `lean` 退出码 0 实测；
   - **`[Tier-B]`（已设计但未接入全链）**：在规范中定义有界迁移路径，尚待逐阶段接入；
   - **`[Tier-C]`（探索/超出边界）**：严格排除在主线架构前提之外。
3. **零任意魔数（`GOV-10` / `G2`）**：阈值必须源于物理/硬件常数（如 `64B` 缓存行、`16,384B` Zone A 栈红线）、经验标度律或正交推导；以极简 TCB 依赖约束（`gift-verifier` 仅 `{syn, sha2, blake3}`）替代机械 LOC 上限。
4. **编译期零 AI 铁律（`TOOL-01`）**：编译管线（`L0–L3`）100% 确定性执行，AI 仅作外部调用者，禁止随机代码进入编译器。
5. **M1+ 纯 Rust 单一目标与防重复造轮子**：现役核心统一为 Rust 2024，`gift-author-kernel` 锁定为历史兼容核（`FROZEN_COMPAT_ONLY`）；生态轮子通过 `Port`/`Zone C` 隔离适配复用。

---

## 二、核心–表层对偶与控制结构封闭性

### 2.1 唯一用户表层语言（`SPEC-M1..M3`）
- **三大不可约原语**：`Entity + Law`（实体与不变量）、`Causal Rule`（因果规则与纯计算）、`World Boundary`（`port`/`bind` 外部边界）。
- **冻结词表（`14 + 3 + 2`）**：全局词 `14` 个（`always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `port`, `bind`, `unit`, `decide`, `true`, `false`）；上下文词 `3` 个（`by`, `within`, `round`）；循环控制词 `2` 个（`break`, `continue`）。
- **单一块定界与 LL(1) 文法**：统一使用显式大括号 `{ ... }`（已退役旧 `:` 缩进块），$\le 44$ 条严格 LL(1) 外层产生式 + 14 级 Pratt 表达式，[`Gift14_Complete44LL1Grammar.lean`](../../../proofs/lean4/Gift14_Complete44LL1Grammar.lean) 机检证明 `ll1ConflictCount = 0`；唯一状态变更运算符为 `<-` / `+=` / `-=`。
- **永久表层封禁**：零 `@` 属性、零宏、零 `let`/`var`/`mut`、零手写 `u8..i64`、零 `unsafe`、零 `null`/`nil`、零无界 `while`/`loop`、零 `/* ... */` 块注释、零 Bidi 控制字符。

### 2.2 `M0` 锁定原语、排除公理与规则
- **5 项不可约 `M0` 原语**：状态与不变量、跃迁与效应边界、Belnap-Dunn 四值双格冲突保持、正负传递失效与墓碑、诚实停机与主权边界（详见[`核心产品与运行时不变量`](../CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)）。
- **5 条排除公理（`A1–A5`）与 6 条不可约规则（`R1–R6`）**：禁止 `M0` 浮点随机、禁止步内改写本体、禁止无凭据语用猜测、禁止自证自授（`model_permit != host_grant`）、禁止虚假无损逆函子；硬约束词典序优先、预算耗尽诚实返回 `ResourceLimit`。

---

## 三、双墙验证、安全隔离与零停机演化

- **Wall 1 / Wall 2 隔离**：不可信求解器（Wall 1）仅能产出 `GFC1 v2` 证书（禁用 `TrustHole`）+ `PredAst` 哈希交由 `gift-verifier`（`#![forbid(unsafe_code)]`，`{syn, sha2, blake3}`）与 `gift-kernel-checker` 核验，证明强度严格单调不洗白（`Proven > Dst > Trust`）。
- **3-Zone 物理边界**：Zone A（`core_m0`，`#![no_std]` 零堆分配 $\le 16\text{ KiB}$ 栈）；Zone B（`dist_m2`，无染色 `PersistedCps<S>`）；Zone C（唯一合法 FFI 宿主，强制 `catch_unwind` + `Untrusted<T>` 污点防火墙）。
- **Mode 3 IFC / 确定性集合 / 演化**：工作区全面禁用 `HashMap`/`HashSet`（严格 `BTreeMap`/`BTreeSet`），`Secret<T>` 析构清零，`#N: _` 永久墓碑防护零停机升级，8 前缀 75+ 零泄露诊断码与 SARIF 2.1.0。
