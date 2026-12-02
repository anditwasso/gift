> **语言**: [English](../../../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) | **简体中文**

# RFC-004：十大行业闭环、双污点格与零关键字标准库扩展

- **RFC 编号**：RFC-004
- **状态**：规范性架构与标准库闭环规范
- **目标目录**：`std/`、`docs/domains/`、`spec/00_CONSTITUTION_AND_BOUNDARIES.md`、`crates/gift-typeck/`、`crates/gift-runtime/`
- **跨 RFC 依赖**：
  - `RFC-001`（完整泛型 `TypeTable`、`I128`/`U128`/`F32`/`F64`/常量泛型 `[T; N]` 布局、单态化与后端整合）
  - `RFC-002`（将带类型契约 `TypedContractDef` 与 `VcExprArena` 降级至 Wall 2 `GFC3-v1 Raw`）
  - `RFC-003`（`extern "C"` 运行时 ABI 防火墙、`SecretArena` 易失清零与有界 Wasm 内存/溢出检查算术）
- **规范锚点**：[`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`docs/domains/README.md`](../domains/README.md) · [`std/MANIFEST.json`](../../../../../std/MANIFEST.json) · [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../OPEN_GAPS.md)
- **可视化架构图**：[`G29：世界十大行业零关键字领域闭环`](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd) · [`架构图目录（L0–L2）`](../diagrams/DIAGRAM_CATALOG_L0_L2.md)
- **规范性用语**：本文中的关键字 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHALL NOT`、`SHOULD`、`SHOULD NOT`、`RECOMMENDED`、`MAY` 与 `OPTIONAL` 均按 RFC 2119 解释。

## 1. 执行摘要与宪法级保障

本 RFC 锁定 Gift Core v1.0 跨越全部十个相互独立、完全穷尽（MECE）的工业软件领域（`D01`–`D10`）的架构闭环，形式化定义了将加密机密性（`CryptoSecret`）与受监管隐私数据（`PrivacyPhi`）及不可信外部输入（`Untrusted`）正交分离的**双污点格（Dual Taint Lattice）**，为六项跨领域抽象（`Bitemporal<T>`、`HoldLease<Q>`、`Tensor<T, Shape>`、`Crdt<S>`、`PageLease<4096>` 与 `std.dist.{search, analytics, cdc}`）给出具体的零关键字库级契约，并在**当前已交付的 58 个 `std.*` 模块**与**拟议 Tier-1 库扩展**之间划定明确边界。

本 RFC 中的每一项要求均服从两条永久性宪法上限：
1. **表面关键字零扩张（`+0` 关键字）**：全部十大领域与六项库扩展均 MUST 严格使用 Gift Core v1.0 冻结的 21 词 LL(1) 文法（`17` 个全局、`2` 个上下文、`2` 个仅限循环）表达不变量，保持零 `@` 属性、零 `;` 分隔符、零 `/* */` 注释与零宏。
2. **Wall-2 独立可信计算基（TCB）零膨胀（`+0` Crate、`+0` SLOC、`0` 外部依赖）**：不得向 Wall 2（`gift-tcb-core`、`gift-verdict-mux`、`gift-verifier` 与 `12` 个领域微内核，严格执行 Wall-2 硬安全不变量：`0` 外部依赖、全部 14 个库 crate `#![no_std]`、`#![forbid(unsafe_code)]`、`0` 内联测试，且无任意 LOC/SLOC 上限）新增任何领域专属验证逻辑。所有领域不变量均 MUST 归约到既有 Wall 2 原语（`FARKAS_I256`、`RES_CONS`、`ANTI_TAUT`、`EQ_CHAIN`、`ADT_RULE`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-epoch-lens`、`gift-mk-crypto-ct`、`gift-mk-mmio-svd`、`gift-mk-rtic-srp`、`gift-mk-gpu-spirv`、`gift-mk-mpk-x86` 与 `gift-mk-mach-*`）。

## 2. MECE 十大行业覆盖闭环（`D01`–`D10`）

[`docs/domains/README.md`](../domains/README.md) 下的十份领域架构蓝图将现代系统与应用工程划分为互不重叠、无权威冲突的归属区域（可视化参见 [`G29_world_ten_industry_domains.mmd`](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd)）：

| 编号 | 行业领域 | 权威蓝图 | 核心 Gift 原语 | 复用的 Wall 2 门禁 | 增量（`KW` / `W2`） |
| :---: | :--- | :--- | :--- | :--- | :---: |
| **`D01`** | 金融、支付、清算、资金管理与复式账本 | [`D01_FINANCE_PAYMENTS_AND_CLEARING.md`](../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md) | `std.decimal`/`Dec128`、`unit`、`Outcome4`、`PersistedCPS`、`std.tx`、`std.outbox`、`std.reconcile`、CALM 分片 | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-crypto-ct` | `+0` / `+0` |
| **`D02`** | 云后端、SaaS、微服务、搜索、OLAP 与 CDC | [`D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md`](../domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md) | `std.auth`、`std.outbox`、`std.cron`、`std.ratelimit`、`std.flags`、`PersistedCPS`、`std.dist.{search,analytics,cdc}` | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-epoch-lens` | `+0` / `+0` |
| **`D03`** | 密码学、安全、语言安全（LangSec）、后量子与隐私 | [`D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md`](../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) | `std.crypto`（`.text.gift_ct`）、`std.secret`、全函数解析器、`Untrusted<T>`、`SecretArena`、6 路 DDC | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-mpk-x86`、`gift-mk-crypto-ct` | `+0` / `+0` |
| **`D04`** | 嵌入式、硬实时、汽车、航空航天与机器人 | [`D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md`](../domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md) | `std.unit`（$\mathbb{Z}^7$）、`within` 预算、`std.mmio`、`std.ring`、`std.bounded`、RTIC/SRP | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-mach-{rv64,a64}`、`gift-mk-mmio-svd`、`gift-mk-rtic-srp` | `+0` / `+0` |
| **`D05`** | 电商、供应链、物流、酒旅与双时态 ERP | [`D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md`](../domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md) | `HoldLease<Q>`、`Bitemporal<T>`、`std.decimal`、`PersistedCPS`、`std.cron`、`std.outbox`、CALM 托管额度 | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-epoch-lens` | `+0` / `+0` |
| **`D06`** | 科学计算、AI/ML 张量系统与流式数据 | [`D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md`](../domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md) | `CORE-MATH` `F64`、`Tensor<T, Shape>`、`std.ai`（`Untrusted<AgentProposal>`）、`Disjoint Fork-Join`、SPIR-V | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-gpu-spirv` | `+0` / `+0` |
| **`D07`** | 游戏引擎、实时仿真、空间/CAD 3D 与 DSP | [`D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md`](../domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md) | `never: CowClone`、`FrozenTopologyArena`、`GSP2`/`GFTREC01` 回滚、`BufLease`、`port Atomic`、SPIR-V/Wasm | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-gpu-spirv`、`gift-mk-mach-wasm` | `+0` / `+0` |
| **`D08`** | 医疗健康、医学科技、临床安全与生命科学 | [`D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md`](../domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md) | `Phi<T, Purpose>`、`std.unit`、`std.decimal`、`GSP2`/`GFTREC01`、`std.mmio`、`ConsentPort`/`AuditPort` | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-mmio-svd`、`gift-mk-rtic-srp`、`gift-mk-crypto-ct` | `+0` / `+0` |
| **`D09`** | 电信、5G/NFV、高速网络、OS/eBPF 与存储引擎 | [`D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md`](../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md) | `PageLease<4096>`、`BufLease<S, N>`、`OrphanDmaTable`、`std.bytes`/`std.slice`、`CausalFrame` `PCT-d` | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-mpk-x86`、`gift-mk-mmio-svd`、`gift-mk-crypto-ct` | `+0` / `+0` |
| **`D10`** | 本地优先应用、响应式 UI/Wasm、移动/边缘、媒体与开发工具 | [`D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md`](../domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md) | `Crdt<S>`、`std.ui`（`< 16 KiB` Wasm-Det）、`PersistedCPS`、`GFI2-GUA`、`BufLease`、MCP 2.0 | `gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-mach-wasm`、`gift-mk-epoch-lens` | `+0` / `+0` |

## 3. 双污点格（`Clean`、`Untrusted`、`PrivacyPhi`、`CryptoSecret`）

将密码学密钥机密性与受监管个人隐私（HIPAA PHI / GDPR PII）或外部网络污点混为一谈会导致严重架构失衡：强行将临床病历纳入 `.text.gift_ct` 恒定时间编译会破坏表达力，而将私钥视作普通可审计隐私字段则会引入时序侧信道。因此，Gift Core v1.0 在两条独立轴——**完整性污点轴**（`Clean` vs. `Untrusted`）与**机密性/隐私分级轴**（`Public`、`PrivacyPhi`、`CryptoSecret`）——之上强制实施**四元正交敏感度与污点格**。

### 3.1 格元素与能力约束

| 格类别 | 规范类型包装 | 所属轴与角色 | `Codec` / `Persisted` | `Debug` / `Observe` | 机器码恒定时间（`.text.gift_ct`） | 强制解除/解包门禁 |
| :--- | :--- | :--- | :---: | :---: | :---: | :--- |
| **`Clean`** | 裸类型 `T` | 已校验完整性、非敏感公共/领域值 | 允许（若 `T by Codec`） | 允许 | 不要求 | 无（常规 Zone A/B/C 值） |
| **`Untrusted`** | `Untrusted<T>` | 外部入口完整性污点（`GATE-Z2`） | 仅允许作为不透明不可信载荷 | 允许（脱敏/打标） | 不要求 | 显式解析/校验器（`SyntaxValidated -> PolicyVerified`）；校验前禁止进入 Zone A 策略或 `std.sql` |
| **`PrivacyPhi`** | `Phi<T, Purpose>` | 受监管个人/临床隐私（HIPAA/GDPR/PCI 属性） | 省略原始 `Codec`（`E-CAP-NO-CODEC`）；仅允许经审计 `port` 加密/令牌化持久化 | 省略原始 `Debug`；`std.observe` 仅输出脱敏令牌 | **不要求**（与 `G_CT` 解耦） | 显式 `by ConsentPort, AuditPort` 用途核验、最小必要投影或 k-匿名/加密粉碎门禁 |
| **`CryptoSecret`** | `Secret<T>`（`std.secret`） | 密码学密钥、MAC 密钥、HSM 种子、PAN/CVV | **禁止**（`!Codec`、`!Persisted`、`E-CAP-NOT-PERSISTED`） | **禁止**（`!Observe`，仅脱敏 `Debug`） | **强制**（经 `gift-mk-crypto-ct` 执行 `Wall 2C v2` `G-CT-1..4`） | 在 `SecretArena` 内通过 Rank-2 `!CPS` `.expose_scoped(|plain| ...)` 访问并执行易失清零（跨 FFI 触发 `E-ABI-SECRET-EXPORT`） |

### 3.2 代数并（Join）规则与无干扰定律

设 $\mathcal{L}_{\text{Taint}} = \{\text{Clean}, \text{Untrusted}, \text{PrivacyPhi}, \text{CryptoSecret}\}$，偏序关系满足 $\text{Clean} \sqsubset \text{Untrusted}$、$\text{Clean} \sqsubset \text{PrivacyPhi}$、$\text{Clean} \sqsubset \text{CryptoSecret}$，且 `Untrusted`、`PrivacyPhi` 与 `CryptoSecret` 两两不可比（构成菱形/皇冠积结构，复合值携带允许汇聚点的交集）：

1. **禁止隐式降级（No Implicit Downcast）**：任何表达式 MUST NOT 在定义模块之外通过字段投影剥离 `Untrusted<T>`、`Phi<T, Purpose>` 或 `Secret<T>`（`E-VIS-PRIVATE-FIELD`）。
2. **`CryptoSecret` 与 `PrivacyPhi` 严格解耦**：
   - `CryptoSecret` 值 MUST NOT 降级为 `PrivacyPhi`（否则将丢失 `.text.gift_ct` 恒定时间保障与 `SecretArena` 清零）。
   - 除非通过 `std.crypto` 显式加密或哈希，`PrivacyPhi` 值 MUST NOT 触发 `.text.gift_ct` 编译，以避免恒定时间代码生成限制临床/ERP 控制流。
3. **复合入口（`Untrusted<Phi<T, P>>` / `Untrusted<Secret<T>>`）**：来自 Zone C 的外部临床载荷（HL7 FHIR）或线协议凭据以 `Untrusted<Bytes>` 进入，MUST 先完成结构语法校验，并在边界处立即封装为 `Phi<T, Purpose>` 或 `Secret<T>`，防止原始明文逃逸至 `Clean` 作用域。
4. **禁止证据洗白（`E-VER-LAUNDER`）**：任何通过 Zone C 外部预言机解除 `Untrusted<T>` 或绕过硬件 `FEAT_DIT`/`DOITM`/`Zkt` 检查的函数，均通过证据格下确界 $\sqcap$（`Trust ⊑ Dst ⊑ Proven`）封顶下游 `EvidenceLevel`。

## 4. 具体零关键字库级契约

下文每一项抽象均严格以合法 Gift Core v1.0 21 词语法（`0` 新增关键字、`0` Wall 2 改动）编写，作为构建在 `RFC-001` 泛型与 `RFC-002` 契约降级之上的 Tier-1 标准库模块。

### 4.1 `Bitemporal<T>`（`std.bitemporal`，Zone A + Zone B）

为 `D01`、`D05` 与 `D08` 建模双轴不可变历史（业务有效时间 `valid_time` / `as_of` 与不可变记账时间 `tx_time` / `as_at`）。

```gift
//! Dual-axis bitemporal record algebra (Zone A).
bind std.outcome4.{Outcome4, outcome_ok, outcome_fail}

/// Half-open bitemporal interval [valid_from, valid_to) x [tx_from, tx_to).
/// Open-ended upper bounds use I64_MAX sentinel (9223372036854775807).
type Bitemporal<T> {
  #1 valid_from_sec: I64
  #2 valid_to_sec: I64
  #3 tx_from_sec: I64
  #4 tx_to_sec: I64
  #5 payload: T
} by Eq, Codec

/// Retroactive 3-way split preserving historical tx_time immutability.
type BitemporalSplit<T> {
  #1 closed_prior: Bitemporal<T>
  #2 prefix_active: Bitemporal<T>
  #3 restated_segment: Bitemporal<T>
} by Eq, Codec

/// Constructs a valid non-empty bitemporal interval.
fn bitemporal_new<T>(
  valid_from: I64,
  valid_to: I64,
  tx_from: I64,
  tx_to: I64,
  payload: T
) -> Bitemporal<T> {
  always valid_ordered: valid_from < valid_to
  always tx_ordered: tx_from < tx_to
  never inverted_valid: valid_from >= valid_to
  never inverted_tx: tx_from >= tx_to
  bind rec = Bitemporal {
    valid_from_sec: valid_from,
    valid_to_sec: valid_to,
    tx_from_sec: tx_from,
    tx_to_sec: tx_to,
    payload: payload
  }
  keep valid_span_pos: rec.valid_to_sec > rec.valid_from_sec
  keep tx_span_pos: rec.tx_to_sec > rec.tx_from_sec
  rec
}

/// Evaluates whether a bitemporal record is visible at (as_of, as_at).
fn bitemporal_visible<T>(rec: Bitemporal<T>, as_of: I64, as_at: I64) -> Bool {
  always valid_rec: rec.valid_from_sec < rec.valid_to_sec && rec.tx_from_sec < rec.tx_to_sec
  as_of >= rec.valid_from_sec
    && as_of < rec.valid_to_sec
    && as_at >= rec.tx_from_sec
    && as_at < rec.tx_to_sec
}

/// Applies an append-only retroactive correction effective at `effective_from` recorded at `now_tx`.
fn bitemporal_restate<T>(
  prior: Bitemporal<T>,
  effective_from: I64,
  now_tx: I64,
  updated: T
) -> Outcome4<BitemporalSplit<T>, I64> {
  always monotone_tx: now_tx > prior.tx_from_sec
  always open_tx: now_tx < prior.tx_to_sec
  when effective_from <= prior.valid_from_sec || effective_from >= prior.valid_to_sec {
    outcome_fail(
      BitemporalSplit { closed_prior: prior, prefix_active: prior, restated_segment: prior },
      4101,
      4101
    )
  } else {
    bind closed = Bitemporal {
      valid_from_sec: prior.valid_from_sec,
      valid_to_sec: prior.valid_to_sec,
      tx_from_sec: prior.tx_from_sec,
      tx_to_sec: now_tx,
      payload: prior.payload
    }
    bind prefix = Bitemporal {
      valid_from_sec: prior.valid_from_sec,
      valid_to_sec: effective_from,
      tx_from_sec: now_tx,
      tx_to_sec: prior.tx_to_sec,
      payload: prior.payload
    }
    bind restated = Bitemporal {
      valid_from_sec: effective_from,
      valid_to_sec: prior.valid_to_sec,
      tx_from_sec: now_tx,
      tx_to_sec: prior.tx_to_sec,
      payload: updated
    }
    keep contiguous_valid: prefix.valid_to_sec == restated.valid_from_sec
    keep contiguous_tx: closed.tx_to_sec == prefix.tx_from_sec && closed.tx_to_sec == restated.tx_from_sec
    outcome_ok(
      BitemporalSplit { closed_prior: closed, prefix_active: prefix, restated_segment: restated },
      0
    )
  }
}
```

### 4.2 `HoldLease<Q>`（`std.hold`，Zone A 线性资源 + Zone B `std.cron`）

为 `D01`、`D05` 与 `D09` 建模精确一次的线性稀缺资源预留（支付预授权冻结、库存锁定、座位预留、带宽配额）。

```gift
//! Exact-once linear reservation algebra (Zone A).
bind std.outcome4.{Outcome4, outcome_ok, outcome_fail}

/// Conserved stock or balance pool tracking available, held, and committed units.
type ScarcityPool {
  #1 pool_id: I64
  #2 available: I64
  #3 held: I64
  #4 committed: I64
  #5 total: I64
} by Eq, Codec

/// Reservation token bound to a specific pool, quantity, and expiry deadline.
type HoldLease<Q> {
  #1 lease_id: I64
  #2 pool_id: I64
  #3 qty: I64
  #4 expires_at_sec: I64
  #5 tag: Q
} by Eq, Codec

/// Reserves `qty` units from `pool`, conserving `available + held + committed == total`.
fn acquire_hold<Q>(
  pool: ScarcityPool,
  lease_id: I64,
  qty: I64,
  expires_at_sec: I64,
  tag: Q
) -> Outcome4<(ScarcityPool, HoldLease<Q>), I64> {
  always conserved_in: pool.available + pool.held + pool.committed == pool.total
  always pos_qty: qty > 0
  always non_neg_pool: pool.available >= 0 && pool.held >= 0 && pool.committed >= 0
  when pool.available < qty {
    bind empty = HoldLease { lease_id: 0, pool_id: pool.pool_id, qty: 0, expires_at_sec: 0, tag: tag }
    outcome_fail((pool, empty), 4201, 4201)
  } else {
    bind next = ScarcityPool {
      pool_id: pool.pool_id,
      available: pool.available - qty,
      held: pool.held + qty,
      committed: pool.committed,
      total: pool.total
    }
    bind lease = HoldLease {
      lease_id: lease_id,
      pool_id: pool.pool_id,
      qty: qty,
      expires_at_sec: expires_at_sec,
      tag: tag
    }
    keep conserved_out: next.available + next.held + next.committed == next.total
    keep non_neg_avail: next.available >= 0
    outcome_ok((next, lease), 0)
  }
}

/// Consumes a live HoldLease before expiry, moving held units into committed.
fn commit_hold<Q>(pool: ScarcityPool, lease: HoldLease<Q>, now_sec: I64) -> Outcome4<ScarcityPool, I64> {
  always matching_pool: pool.pool_id == lease.pool_id
  always conserved_in: pool.available + pool.held + pool.committed == pool.total
  always sufficient_held: pool.held >= lease.qty
  always pos_lease: lease.qty > 0
  when now_sec > lease.expires_at_sec {
    outcome_fail(pool, 4202, 4202)
  } else {
    bind next = ScarcityPool {
      pool_id: pool.pool_id,
      available: pool.available,
      held: pool.held - lease.qty,
      committed: pool.committed + lease.qty,
      total: pool.total
    }
    keep conserved_commit: next.available + next.held + next.committed == next.total
    outcome_ok(next, 0)
  }
}

/// Releases or expires a HoldLease, returning held units back to available.
fn release_hold<Q>(pool: ScarcityPool, lease: HoldLease<Q>) -> ScarcityPool {
  always matching_pool: pool.pool_id == lease.pool_id
  always conserved_in: pool.available + pool.held + pool.committed == pool.total
  always sufficient_held: pool.held >= lease.qty
  always pos_lease: lease.qty > 0
  bind next = ScarcityPool {
    pool_id: pool.pool_id,
    available: pool.available + lease.qty,
    held: pool.held - lease.qty,
    committed: pool.committed,
    total: pool.total
  }
  keep conserved_release: next.available + next.held + next.committed == next.total
  next
}
```

### 4.3 `Tensor<T, Shape>` 与 `TensorView<T, R>`（`std.tensor`，Zone A + Zone B/C）

为 `D06`、`D04`、`D07` 与 `D08` 建模静态分块张量及带八边形（Octagon）越界消解的秩参数化步幅视图。

```gift
//! Shape-checked tensor metadata and Octagon-verifiable view indexing (Zone A).
bind std.outcome4.{Outcome4, outcome_ok, outcome_fail}

/// Static 2D tile descriptor parameterized by element type T and shape descriptor S.
type Tensor<T, Shape> {
  #1 rows: I64
  #2 cols: I64
  #3 row_stride: I64
  #4 len_elems: I64
  #5 shape_tag: Shape
  #6 zero_elem: T
} by Eq, Codec

/// Rank-indexed zero-copy strided tensor view header (Zone A, never: CowClone).
type TensorView<T, R> {
  #1 rank_tag: R
  #2 dim0: I64
  #3 dim1: I64
  #4 stride0: I64
  #5 stride1: I64
  #6 total_elems: I64
  #7 zero_elem: T
} by Eq, Codec

/// Computes a statically bounds-checked flat offset for 2D TensorView indexing.
fn tensor_offset_2d<T, R>(view: TensorView<T, R>, i: I64, j: I64) -> Outcome4<I64, I64> {
  always valid_dims: view.dim0 > 0 && view.dim1 > 0
  always valid_strides: view.stride0 >= view.dim1 && view.stride1 >= 1
  always valid_cap: view.total_elems >= view.dim0 * view.stride0
  when i < 0 || i >= view.dim0 || j < 0 || j >= view.dim1 {
    outcome_fail(0, 4301, 4301)
  } else {
    bind off = i * view.stride0 + j * view.stride1
    keep in_bounds_lo: off >= 0
    keep in_bounds_hi: off < view.total_elems
    outcome_ok(off, 0)
  }
}
```

### 4.4 `Crdt<S>`（`std.crdt`，Zone A 半格 + Zone B 反熵同步）

为 `D10`、`D02`、`D05` 与 `D09` 建模满足 CALM 免协调收敛的无冲突复制数据类型（LWW-Register、RGA、Merkle-CRDT），并以确定性混合逻辑时钟（HLC）提供全序裁决。

```gift
//! Convergent join-semilattice CRDT algebra (Zone A, CALM coordination-free).

/// Deterministic Hybrid Logical Clock with replica tie-breaker.
type HlcStamp {
  #1 wall_ms: I64
  #2 logical: I64
  #3 replica_id: I64
} by Eq, Ord, Codec

/// Generic CRDT envelope carrying state payload `S` and causal digest.
type Crdt<S> {
  #1 stamp: HlcStamp
  #2 state: S
  #3 merkle_digest: I64
} by Eq, Codec

/// Total strict comparison on HlcStamp (reflexive-free strict order).
fn hlc_gt(a: HlcStamp, b: HlcStamp) -> Bool {
  when a.wall_ms != b.wall_ms {
    a.wall_ms > b.wall_ms
  } else when a.logical != b.logical {
    a.logical > b.logical
  } else {
    a.replica_id > b.replica_id
  }
}

/// Associative, commutative, idempotent LWW join over Crdt<S>.
fn crdt_lww_join<S>(left: Crdt<S>, right: Crdt<S>) -> Crdt<S> {
  always valid_left: left.stamp.wall_ms >= 0 && left.stamp.logical >= 0
  always valid_right: right.stamp.wall_ms >= 0 && right.stamp.logical >= 0
  bind winner = when hlc_gt(right.stamp, left.stamp) { right } else { left }
  keep monotonic_wall: winner.stamp.wall_ms >= left.stamp.wall_ms && winner.stamp.wall_ms >= right.stamp.wall_ms
  winner
}
```

### 4.5 `PageLease<4096>`（`std.storage.page_lease`，Zone B 线性资源 + Zone C `O_DIRECT`）

为 `D09`、`D06`、`D07` 与 `D10` 中的 4096 字节页对齐 DMA 存储引擎、B+ 树、WAL 与零拷贝网络特化 `BufLease<S, 4096>`（`Tier L-Adj`）。

```gift
//! Page-aligned 4096-byte linear DMA lease for O_DIRECT / io_uring (Zone B).

/// Lifecycle states: 0 = Idle, 1 = Submitted, 2 = Completed, 3 = Orphaned.
type PageLease4096 {
  #1 lease_id: I64
  #2 page_lba: I64
  #3 byte_len: I64
  #4 align_bytes: I64
  #5 state: I64
  #6 checksum_blake3: I64
} by Eq, Codec

/// Zone C completion I/O port backing O_DIRECT / io_uring / IOCP page transfers.
port PageIoPort {
  fn submit_read(lease: PageLease4096) -> PageLease4096
  fn submit_write(lease: PageLease4096) -> PageLease4096
  fn reap_completion(lease_id: I64) -> PageLease4096
  fn orphan_cancel(lease: PageLease4096) -> Bool
}

/// Transitions an Idle 4096-byte aligned page lease to Submitted before kernel handoff.
fn prepare_page_submit(lease: PageLease4096) -> PageLease4096 {
  always must_be_idle: lease.state == 0
  always exact_page_len: lease.byte_len == 4096
  always exact_page_align: lease.align_bytes == 4096
  always non_neg_lba: lease.page_lba >= 0
  never double_submit: lease.state != 0
  bind next = PageLease4096 {
    lease_id: lease.lease_id,
    page_lba: lease.page_lba,
    byte_len: 4096,
    align_bytes: 4096,
    state: 1,
    checksum_blake3: lease.checksum_blake3
  }
  keep is_submitted: next.state == 1
  next
}
```

### 4.6 `std.dist.{search, analytics, cdc}`（Zone A 纯评分/围栏 + Zone B/C 隔离生态轮子）

为 `D02`、`D01`、`D05`、`D06` 与 `D08` 提供混合词法/向量检索（倒数排名融合 RRF）、流式 OLAP（Arrow/Parquet）以及带 GDPR 加密粉碎墓碑的双通道 CDC，并通过 `StaleView<Untrusted<T>>` 隔离确保陈旧只读副本绝不绕过 OLTP Zone A 不变量。

```gift
//! Search RRF scoring, OLAP snapshot bounds, and CDC GDPR shred fence (Zone A/B).

/// Explicit stale/untrusted read-plane wrapper preventing direct OLTP state mutation.
type StaleView<T> {
  #1 snapshot_lsn: I64
  #2 max_staleness_ms: I64
  #3 payload: T
} by Eq, Codec

/// CDC replication event envelope carrying monotonic LSN and optional GDPR shred watermark.
type CdcEnvelope {
  #1 stream_id: I64
  #2 lsn: I64
  #3 shred_lsn: I64
  #4 schema_epoch: I64
  #5 payload_hash: I64
} by Eq, Codec

port SearchPort {
  fn query_hybrid(tenant_id: I64, limit: I64) -> StaleView<I64>
}

port AnalyticsPort {
  fn scan_parquet_batch(snapshot_lsn: I64, max_rows: I64) -> StaleView<I64>
}

port CdcPort {
  fn pull_next(stream_id: I64, after_lsn: I64) -> CdcEnvelope
  fn emit_shred_tombstone(tenant_id: I64, shred_lsn: I64) -> Bool
}

/// Deterministic scaled-integer Reciprocal Rank Fusion score (scale = 1_000_000, k = 60).
fn rrf_score_scaled(lex_rank: I64, vec_rank: I64) -> I64 {
  always pos_lex: lex_rank >= 1
  always pos_vec: vec_rank >= 1
  bind scale = 1000000
  bind k = 60
  bind score = scale / (k + lex_rank) + scale / (k + vec_rank)
  keep non_neg_score: score >= 0
  score
}

/// Returns true iff a CDC envelope is suppressed by an active GDPR crypto-shredding watermark.
fn is_cdc_shredded(env: CdcEnvelope) -> Bool {
  always non_neg_lsn: env.lsn >= 0
  always non_neg_shred: env.shred_lsn >= 0
  env.shred_lsn > 0 && env.lsn <= env.shred_lsn
}
```

## 5. 已交付 `std.*` 基线（58 模块）与拟议库扩展

为在仓库既有实现事实（`std/MANIFEST.json`）与规划中的生态演进之间保持严格诚实，本 RFC 将标准库明确划分为**当前已交付的 58 个模块**与**10 项拟议 Tier-1 扩展**。

### 5.1 当前已交付的 `std.*` 基线（`std/MANIFEST.json` 共 58 模块）

| 包分组 | 数量 | 已交付模块（权威来源 `std/MANIFEST.json`） | 区域跨度 |
| :--- | :---: | :--- | :--- |
| **`std/core/*`** | **15** | `std.core`、`std.option`、`std.result`、`std.outcome4`、`std.num`、`std.math`、`std.decimal`、`std.unit`、`std.str`、`std.bytes`、`std.cmp`、`std.hash`、`std.fmt`、`std.slice`、`std.iter` | `ZoneA`（全部 15 个） |
| **`std/data/*`** | **14** | `std.vec`、`std.map`、`std.set`、`std.bounded`、`std.queue`、`std.ring`、`std.json`、`std.cbor`、`std.csv`、`std.uuid`、`std.time`、`std.duration`、`std.tz`、`std.semver` | `ZoneA`（`bounded`、`ring`、`cbor`、`duration`、`semver`）· `ZoneB`（9 个模块） |
| **`std/sys/*`** | **15** | `std.io`、`std.fs`、`std.path`、`std.env`、`std.net`、`std.http`、`std.tls`、`std.crypto`、`std.secret`、`std.sync`、`std.async_io`、`std.signal`、`std.process`、`std.wasm`、`std.mmio` | `ZoneA`（`crypto`、`secret`）· `ZoneB`（`io`、`path`、`sync`、`async_io`、`wasm`）· `ZoneC`（8 个模块） |
| **`std/dist/*`** | **14** | `std.sql`、`std.tx`、`std.events`、`std.outbox`、`std.auth`、`std.cron`、`std.cache`、`std.ratelimit`、`std.flags`、`std.observe`、`std.reconcile`、`std.ai`、`std.ui`、`std.test` | `ZoneB`（12 个模块）· `ZoneC`（`sql`、`ai`） |

### 5.2 拟议 Tier-1 库扩展（尚未交付至 `std/MANIFEST.json`）

| 阶段 | 拟议模块 | 消费领域 | 前置 RFC / 缺口 | 区域与 Wall 2 影响 |
| :---: | :--- | :--- | :--- | :--- |
| **Phase A** | `std.finance.dec128`（`Dec128`、`RoundingMode`、显式余数拆分） | `D01`、`D05`、`D08` | `RFC-001`（`I128`） | `ZoneA`（`+0` Wall 2 SLOC） |
| **Phase A** | `std.bitemporal`（`Bitemporal<T>`、`BitemporalSplit<T>`） | `D01`、`D05`、`D08` | `RFC-001`（泛型） | `ZoneA` + `ZoneB`（`+0` Wall 2 SLOC） |
| **Phase A** | `std.hold`（`HoldLease<Q>`、`ScarcityPool`） | `D01`、`D05`、`D09` | `RFC-001`（泛型 + 线性 `q=1`） | `ZoneA` + `ZoneB`（`+0` Wall 2 SLOC） |
| **Phase A** | `std.privacy`（`Phi<T, Purpose>`、`ConsentPort`、`AuditPort`） | `D08`、`D02`、`D03`、`D05` | `RFC-001` + 双污点格（§3） | `ZoneA` + `ZoneB`（`+0` Wall 2 SLOC） |
| **Phase A** | `std.tensor`（`Tensor<T, Shape>`、`TensorView<T, R>`） | `D06`、`D04`、`D07`、`D08` | `RFC-001`（常量泛型 + `F64`） | `ZoneA` + `ZoneB/C`（`+0` Wall 2 SLOC） |
| **Phase A** | `std.crdt`（`Crdt<S>`、`HlcStamp`、LWW/RGA/Merkle-CRDT） | `D10`、`D02`、`D05`、`D09` | `RFC-001`（泛型） | `ZoneA` + `ZoneB`（`+0` Wall 2 SLOC） |
| **Phase B** | `std.storage.page_lease`（`PageLease4096`、`PageIoPort`） | `D09`、`D06`、`D07`、`D10` | `RFC-001` + `RFC-003` | `ZoneB` + `ZoneC`（`+0` Wall 2 SLOC） |
| **Phase B** | `std.dist.search`（`StaleView<T>`、`SearchPort`、RRF） | `D02`、`D05`、`D06` | `RFC-001` + `RFC-003` | `ZoneA` 数学 + `ZoneB/C` 生态轮子（`+0` Wall 2） |
| **Phase B** | `std.dist.analytics`（`AnalyticsPort`、基于 `GFCAS2` 的 Arrow/Parquet） | `D02`、`D01`、`D06`、`D08` | `RFC-001` + `RFC-003` | `ZoneB/C` 生态轮子（`+0` Wall 2） |
| **Phase B** | `std.dist.cdc`（`CdcEnvelope`、`CdcPort`、`shred_lsn` 墓碑） | `D02`、`D01`、`D03`、`D08` | `RFC-001` + `RFC-003` | `ZoneA` 围栏 + `ZoneB/C` 生态轮子（`+0` Wall 2） |

## 6. 验收标准与诚实边界声明

1. **零关键字与零 Wall 2 门禁**：每一项 Phase A 与 Phase B 扩展均 MUST 在 `spec/machine/grammar_21word.ebnf`（`check_clean_spec.py`）下无错解析，MUST NOT 向 Wall 2 增加任何依赖或源码行（`just dag && just sloc`），且 MUST 仅使用 `spec/machine/diagnostics_v1.json` 中已登记的诊断码。
2. **双污点无干扰门禁**：负向编译器测试 MUST 证明 `Secret<T>` 无法流入 `Phi<T, Purpose>` 或 `std.observe`，`Phi<T, Purpose>` 无法通过原始 `Codec` 序列化（`E-CAP-NO-CODEC`）或泄露私有字段（`E-VIS-PRIVATE-FIELD`），且 `Untrusted<T>` 未经显式校验无法进入 Zone A 策略逻辑。
3. **证明层级诚实原则**：在 `GAP-V3-01`（覆盖 Wall 2 Gates 2–4 的完整任意契约 VC 降级）与 L3 / T3 机械化 Rust 到 Lean 提取闭环之前，领域标准库随 **L1 / T1** Lean 模型、**Gate 1** `GFC3-v1` 承诺检查、`UpqVm` 差分测试与定种 `PCT-d` 确定性仿真测试（DST）套件共同交付——绝不过早宣称 L3 端到端编译器认证。
