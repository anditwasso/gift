---
id: SPEC-M6
status: frozen
cell: I3,I5->O2,O4/Causal-UI+Zero-Drift
discipline: Client-Boundary/Incremental-DBSP
axis: Wasm-StaleView-Projection
owns_goals: [G-12]
covers_goals: [G-09, G-10, G-12, G-16]
---

# M6 · UI/客户端边界与 Pass-5 因果 UI 规约（$\text{Manifest} \times \text{StaleView} \to \text{UiPatchBatch}$）

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)。主责 `G-12`（DBSP $O(|\Delta|)$ 增量视图与零开销效应），协覆盖 `G-09`（`GFI1` 契约指纹）、`G-10`（`StaleView<E>` 崩溃双模拟）、`G-16`（`< 16 KiB` 共享 Wasm 与无闪烁 Pass-5 UI）。标的唯一归属契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。
> **实现载体**：`crates/gift-client-wasm/`（`lib.rs`、`validator.rs`、`stale_view.rs`、`wasm_abi.rs`、`js/gift_client_wasm.ts`）与 `crates/gift-client-wasm/tests/spec_m6_live_abi_tests.rs`。
> **SSOT 锚点**：`GFI1` `SchemaWireManifest`（`schema_fp: u64`）。

## 1. 架构边界与明确非目标（Non-Goals）

Gift 绝不重造以下任何前端基础设施：

1. 不重造 CSS 布局引擎、Design Token 运行时或样式系统；
2. 不重造 DOM 抽象、Virtual DOM、Reconciler 或浏览器事件循环；
3. 不绑定或替代 React、Vue、Svelte、Solid、SwiftUI、Jetpack Compose 等任意客户端视图框架。

客户端视图层可自由选择任意宿主框架。Gift 在「后端确定性状态机 ↔ 客户端 UI」之间仅强治理 4 条生命线（Lifeline），对应清单项 #9、#27、#28、#29：

```text
[Gift Backend / GFI1 SchemaWireManifest (SSOT, schema_fp)]
       │
       ├── Lifeline 1 (#9)  ──► Polyglot SDK Bindgen (OpenAPI 3.1 / TS / WIT)
       │                        • X-Gift-Schema-FP 强指纹防漂移
       │                        • Secret<T> 仅写不出、i64/ScaledI64 字符串编码
       │
       ├── Lifeline 2 (#27) ──► gift-client-wasm (< 16 KiB, no_std, 0 alloc)
       │                        • 与后端 100% 同源的输入与跨字段不变量校验
       │
       ├── Lifeline 3 (#28) ──► StaleView<E> 4-State Machine
       │                        • Fresh → Submitting → StaleConflict → Recovered
       │                        • 确定性 IdempotencyToken 防重复提交 / 弱网重试
       │
       └── Lifeline 4 (#29) ──► Pass-5 Causal UI + DbspZSet<T> 增量投影
                                • 因果序号门禁 + Z-Set 差分算子 (Δ / ∫ / distinct / join)
                                • 输出 O(|Δ|) 确定性 UiPatchBatch<V> 供任意框架消费
```

## 2. 生命线规范详解

### 2.1 生命线 1（#9）：Polyglot SDK 零漂移（Zero-Drift Bindgen）

- **单一真理源**：所有 Entity、`port`、字段 `@tag(u32)`、`@validate(...)`、`ScaledI64` 与 `Secret<T>` 全部从 `GFI1` `SchemaWireManifest` 派生，禁止手写客户端 DTO。
- **契约指纹防漂移**：基于规范化 Manifest 计算 64-bit FNV-1a 指纹 `schema_fp`，所有生成客户端请求自动附带 `X-Gift-Schema-FP: <16-hex>`；服务端校验不匹配时直接拒绝并返回 `409 Conflict`（错误码 `E-M6-SCHEMA-DRIFT`）。
- **敏感字段静态隔离**：类型为 `Secret<T>` 的字段仅允许生成在 Request DTO 中（OpenAPI 标注 `writeOnly: true`），在所有 Response DTO 中静态彻底剔除，避免编译期之外的泄露面。
- **跨语言数值保真**：`i64`/`u64` 超过 IEEE-754 安全整数范围（$2^{53} - 1$）以及 `ScaledI64` 定点小数，在 JSON / OpenAPI / TypeScript 契约中一律编码为十进制字符串（`GiftInt64String` / `GiftScaledDecimal`）。

### 2.2 生命线 2（#27）：`< 16 KiB` 共享 Wasm 同源校验

- **体积硬红线**：`crates/gift-client-wasm` 编译目标为 `wasm32-unknown-unknown`，发布构建（含 `wasm-opt -Oz`）后的 `.wasm` 产物必须严格 $< 16{,}384$ bytes（16 KiB），违反即 `E-M6-WASM-BUDGET`。
- **零膨胀工程约束**：
  - `#![cfg_attr(all(target_arch = "wasm32", not(test)), no_std)]`，禁止引入 `alloc`、`serde`、`regex`、`wasm-bindgen` 胶水重依赖（`Cargo.toml [dependencies]` 保持为空）；
  - 根 `Cargo.toml` 提供 `[profile.gift-wasm-client]`（继承 `release`，`opt-level = "z"`、`lto = "fat"`、`codegen-units = 1`、`panic = "abort"`、`strip = "symbols"`），体积门禁以该 profile 构建；
  - 采用固定静态线性内存缓冲 + 纯 C-ABI 导出函数，宿主 JS/TS 通过极薄 $< 50$ LOC `WebAssembly.instantiate` 包装器调用。
- **100% 同源语义**：校验算子（整数区间、UTF-8 字节长、ASCII 字母数字、非空去空白、定点边界、`lhs <= rhs` 跨字段不变量）与后端共享同一套规则枚举与错误码，杜绝前后端校验分叉。

### 2.3 生命线 3（#28）：`StaleView<E>` 4 态恢复与防重复提交

- **严格 4 态集合**：`Fresh`、`Submitting`、`StaleConflict`、`Recovered`。
- **确定性幂等令牌**：`IdempotencyToken([u8; 16])` 由 `(schema_fp, entity_id, base_version, command_fp, client_nonce)` 经双路独立 FNV-1a-64 派生为 128-bit 令牌（32 位十六进制字符串 `Idempotency-Key`）。
- **合法状态转换表**（表外任何迁移均为非法迁移，必须静态拒绝）：

| 当前状态 | 触发事件 | 目标状态 | 关键不变量 / 行为 |
| :--- | :--- | :--- | :--- |
| `Fresh` / `Recovered` | `begin_submit(cmd_fp, nonce)` | `Submitting` | 签发新 `IdempotencyToken`，`submit_attempts = 1` |
| `Submitting` | `begin_submit(同 cmd_fp, _)` | `Submitting` | 防重复提交：原样复用 `active_token`（`reused = true`），`submit_attempts += 1` |
| `Submitting` | `begin_submit(异 cmd_fp, _)` | 拒绝 | 返回 `E-M6-INFLIGHT-CONFLICT`，禁止并发覆盖在途写操作 |
| `Submitting` | `on_commit_ok(new_ver, entity)` | `Fresh` | 要求 `new_ver > view_version`，更新快照并清空 `active_token` |
| `Submitting` / `Fresh` | `on_stale_conflict(srv_ver, srv_snap)` | `StaleConflict` | 要求 `srv_ver > view_version`，记录服务端快照并作废旧令牌 |
| `StaleConflict` | `begin_submit(...)` | 拒绝 | 返回 `E-M6-MUST-RECOVER`，禁止基于过期视图盲目重提 |
| `StaleConflict` | `recover_with(merge_fn)` | `Recovered` | 将本地草稿重基至 `server_snapshot`，`view_version = server_version` |

### 2.4 生命线 4（#29）：Pass-5 因果 UI 与 `DbspZSet<T>` 增量投影

- **Z-Set 数学定义**：`DbspZSet<T>` 是从有序键 `T: Ord` 到整数权重 `i64` 的有限支撑映射，强制维护**零权重不变量**（对任意 $k$，$w(k) \neq 0$），构成阿贝尔群 $(\mathbb{Z}(T), +, 0, -)$。
- **增量算子集**：
  - 线性算子：`map`、`filter`、`flat_map`，严格满足同态律 $L(a + b) = L(a) + L(b)$；
  - 双线性增量连接：`join_delta`，满足 $\Delta(A \bowtie B) = \Delta A \bowtie B_{t-1} + A_{t-1} \bowtie \Delta B + \Delta A \bowtie \Delta B$；
  - 增量去重：`distinct_delta`，仅扫描 $\Delta$ 涉及键的权重符号跳变（$w \le 0 \leftrightarrow w > 0$），复杂度 $O(|\Delta| \log |S|)$；
  - 流算子：积分器 `DbspIntegrator`（$\int$）与微分器 `DbspDifferentiator`（$\Delta$）互逆。
- **因果一致性门禁**：`Pass5CausalUiEngine` 校验 `CausalEpoch { logical_clock, causal_tx_id, schema_fp }`：
  - `schema_fp` 不匹配 → `SchemaDrift`；
  - 重复 `causal_tx_id` → 幂等空差分（`Empty`）；
  - `logical_clock` 倒退 → `OutOfOrder` 拒绝，消除客户端乱序渲染与幽灵态。

## 3. 错误码与 CI 验收门禁

| 错误码 | 所属生命线 | 触发条件 |
| :--- | :---: | :--- |
| `E-M6-SCHEMA-DRIFT` | #9 / #29 | 客户端 `X-Gift-Schema-FP` 与服务端 Manifest 指纹不一致 |
| `E-M6-WASM-BUDGET` | #27 | 发布态 `.wasm` 体积 $\ge 16{,}384$ bytes |
| `E-M6-INFLIGHT-CONFLICT` | #28 | `Submitting` 期间提交了不同 `command_fp` |
| `E-M6-MUST-RECOVER` | #28 | `StaleConflict` 状态未执行 `recover_with` 直接提交 |
| `E-M6-CAUSAL-OUT-OF-ORDER` | #29 | 投影输入 `logical_clock` 小于当前已提交因果时钟 |

CI 门禁：

1. 体积门禁：`cargo build -p gift-client-wasm --target wasm32-unknown-unknown --profile gift-wasm-client --offline` 后断言产物字节数 $< 16{,}384$；宿主未安装 `wasm32-unknown-unknown` 目标时输出 `HONEST-SKIP` 诊断并以非静默跳过标记记录，禁止伪绿。
2. 语义门禁：`cargo test -p gift-client-wasm --offline` 全绿，覆盖 DBSP 代数律（同态 / 双线性 / 互逆）、增量与全量等价性、`StaleView<E>` 非法迁移拒绝，以及 `Secret<T>` 静态剔除。

## 知识图谱关联边

- `[depends_on]` → [`SPEC-M5`](./M5_TOOLCHAIN_CLI_LSP_PARETO.md)（`GFI1` 线协议基准与 `docs-sync` 投影）
- `[refines]` → [`SPEC-M4`](./M4_SEMANTICS_TYPES_PROOFS.md)（`StaleView<E>` 跨挂起衰减与效应行约束）
- `[proves]` → `Gift25`（DBSP 增量 Z-Set 微积分）、`Gift30`（`StaleView` 四态）、`Gift36`（Pass-5 无闪烁投影）
