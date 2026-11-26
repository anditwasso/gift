# Gift 架构决策摘要注册表（`ADR-001` – `ADR-066`）

- **文档编号**：`GIFT-ADR-REG-2026`
- **规范格式**：MADR v3.0 · ISO/IEC/IEEE 42010:2022 Clause 5.8
- **层 0 定位**：完整连续谱系见 [`ADR_LINEAGE_MASTER_001_TO_065.md`](../../adr/ADR_LINEAGE_MASTER_001_TO_065.md) 与 [`docs/adr/README.md`](../../adr/README.md)

> **对齐说明（`ADR-066`）**：下表中 `ADR-044`（`12` 关键词）与 `ADR-053`（`:` 缩进双模式）已被 [`ADR-063`](../../adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)–[`ADR-066`](../../adr/ADR-066_Truth_Alignment_And_Conflict_Resolution.md) 正式取代（收口为 `14+3+2` 关键词、单一 `{ ... }`、$\le 44$ 条 LL(1)、`12` Crate 与双轨归档政策）。

---

## 一、历史与基础架构决策（`ADR-001` – `ADR-042`）

| 编号区间 | 领域 | 状态 | 核心裁决摘要 |
| :--- | :--- | :---: | :--- |
| **`ADR-001`–`ADR-013`** | 基础治理与内核底线 | `✅ 主线锁定` | `G1–G10` 证伪 SOP、Rule 34 `M0` 五原语封闭、`M0→M1` 五闸门、纯 Rust、编译期零 AI、供应链限制。 |
| **`ADR-014`–`ADR-025`** | 编译器主干与内存 | `✅ 主线锁定` | 6 阶段单主干编译、`GFTSPAN1`/`GFI1`/`GFC1` 线协议、MVS-2A 借用优先、`#[repr(C, align(64))]`、Wall 2 极简 TCB、`gift-vm` 燃料上限与 16 KiB 栈红线。 |
| **`ADR-026`–`ADR-035`** | 数值、安全与分布式 | `✅ 主线锁定` | 自由阿贝尔群 $\mathbb{Z}^7$ 量纲、单舍入 `Decimal<S>`、SI 唯一定时长（禁用 `1d`）、Mode 3 IFC/TINI `Secret<T>`、`Untrusted<T>` 污点墙、Zone C `catch_unwind`、`GFCBOR1` 墓碑演进、`PersistedCps<S>` 与四态恢复。 |
| **`ADR-036`–`ADR-042`** | 诊断、工具链与 42010 | `✅ 主线锁定` | 8 前缀零黑话诊断宪法、MARCO/QuickXplain MUS、Salsa 2022 四哈希早停、`giftc docs-sync` 24 张 SVG 投影与无 `<script>` 离线图集。 |

---

## 二、表层语法重构与收口决策（`ADR-043` – `ADR-066`）

| ADR 编号 | 主题 | 状态 | 核心演进说明 |
| :--- | :--- | :---: | :--- |
| **`ADR-043`** | **3 原语因果现实表层** | `✅ 主线锁定` | 将早期 30 关键词结构收拢为 `Entity+Law`、`Causal Rule`、`port/bind` 三大原语，无损降级至 `M0`。 |
| **`ADR-044`** | **旧版 `12+3` 关键词表** | `📜 已被取代` | 后继演化由 `ADR-063`/`ADR-064` 补全 `check`/`for`/`break`/`continue`，定型为 `14+3+2`。 |
| **`ADR-045`–`ADR-052`** | **零 `@`/零 Turbofish/Flow-SMT/位宽/边界/P1–P3 分层证明** | `✅ 主线锁定` | 封禁 `@` 与 `::<T>`，确立 Flow-SMT 自动溢出擦除、`u8..i128` 位宽合成、`port`/导出强制契约签名与 `P1/P2/P3` 三级证明分层。 |
| **`ADR-053`–`ADR-055`** | **双模式缩进（旧）/单语言入口/ISO 42010 SSOT 融合** | `📜 部分取代` | `:` 缩进方案已由 `ADR-063`–`ADR-066` 彻底废除，仅保留单一 `{ ... }`；单语言与 SSOT 理念继承并固化。 |
| **`ADR-056`–`ADR-066`** | **前端全定型、`v2.9` 收口与全仓对齐** | `✅ 主线锁定` | 正文详列于 [`docs/adr/README.md`](../../adr/README.md)：涵盖 `FE-01..FE-07`、BLAKE3 `docs-sync`、4×4 16 格闭环、香农 6 意图槽、独立 Wall 2、`gift-ops` 原语、`< 16 KiB` Wasm 与全仓冲突消解。 |
