# Gift 单一装配根、零漂移工程图投影与全目标闭环架构规范（`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC`）

- **文档标识**：`GIFT-ARCH-COMP-PROJ-2026` · **Version `v1.0`**
- **信息架构定位**：正交四层信息架构中的**工程实现蓝图（`docs/architecture/`）** —— 唯一规范 Gift 工作区的单一装配根机制（`gift.toml` `[bind]`、34 项 `One-Best-Default` 默认最优轮子、编译期 Coherence 唯一性门禁与自动生成隐藏 `.gift-build/Cargo.toml`）、代码即唯一事实源（Code-as-SSOT）下的 24 种工程图零漂移投影与“画布仅作为受控投影而非主源码”的架构边界，以及全目标后端闭环（`#![no_std]` 目标派生静态栈界、Wasm Component WIT、TS/Py/Go 零漂移 SDK）、函数体级 Early-Cutoff 增量 LSP、三层 SMT Portfolio + Assume-Guarantee 摘要与 `GFTREC01` 时间旅行确定性回放。
- **遵循标准**：ISO/IEC/IEEE 42010:2022、ISO/IEC/IEEE 29148:2018、RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY`）
- **SSOT 权威交叉索引**：
  - **工作区依赖清单与封闭边界**：根目录 [`Cargo.toml`](../../Cargo.toml) · [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json)
  - **系统拓扑、单主干编译器与轮子优先规范**：[`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) · [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) · [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](./WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md) · [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)
  - **语言宪法、模块与线格式机读规范**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`docs/spec/M3_SCOPE_MODULE_EDITION.md`](../spec/M3_SCOPE_MODULE_EDITION.md) · [`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md) · [`docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md`](../spec/M6_UI_CLIENT_BOUNDARY_PASS5.md) · [`docs/spec/ref/wire_formats.schema.json`](../spec/ref/wire_formats.schema.json)
  - **关键架构决策与需求追溯**：[`ADR-065`](../adr/ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) · [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) · [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) · [`REQUIREMENTS_TRACEABILITY_MATRIX.md`](../governance/REQUIREMENTS_TRACEABILITY_MATRIX.md)
  - **核心实现参考源码**：[`workspace_manifest.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/workspace/workspace_manifest/mod.rs) · [`pkg_resolver.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-ops/src/pkg_resolver/mod.rs) · [`coherence_orphan.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/typeck/coherence_orphan.rs) · [`graph_projector.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/diagrams/graph_projector.rs) · [`ast_graph_extract.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/diagrams/ast_graph_extract.rs) · [`spine_multitarget_emitter.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_multitarget_emitter.rs) · [`salsa_incremental_engine.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/ir/salsa_incremental_engine.rs) · [`spine_incremental_salsa_bridge.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_incremental_salsa_bridge.rs) · [`server.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-cli/src/lsp/server/mod.rs) · [`smt_worker_pool.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-verifier/src/smt_worker_pool/mod.rs) · [`dst_1000_harness.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-runtime-ledger/src/distributed/dst_1000_harness.rs)

---

## 1. 单一装配根（Single Composition Root）

Gift 通过**单一装配根**将抽象业务逻辑与具体基础设施实现彻底解耦：Zone A（`core_m0`）与 Zone B（`dist_m2`）的 `.gift` 源码仅面向抽象 `port` 接口与效应行编程，**MUST NOT** 在业务模块内直接导入具体底层 Crate、网络驱动、数据库引擎或宿主运行时；全工作区的端口绑定、默认轮子继承、能力预算与编译期一致性校验统一收口于项目根清单 `gift.toml` 及离线锁文件 `gift.lock`（当前清单解析与版本求解由 [`workspace_manifest.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/workspace/workspace_manifest/mod.rs) 与 [`pkg_resolver.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-ops/src/pkg_resolver/mod.rs) 承载）。

### 1.1 `gift.toml` `[bind]` 装配根声明契约

1. **唯一装配边界**：`gift.toml` 是开发者面向依赖、工作区成员、目标档位（Target Profile）与效应端口绑定的唯一权威入口。`[bind]` 段将每个声明的抽象 `port` 或标准库能力域显式映射至具名适配器实现；未在 `[bind]` 中显式覆写的标准域自动继承第 1.2 节的 `One-Best-Default` 锁定轮子。
2. **确定性配置文法**：`[bind]` 仅允许静态字面量与具名适配器标识符，严禁运行期反射装配、动态插件路径拼接或隐式环境变量注入：

```toml
[package]
name = "ledger_service"
version = "0.1.0"
edition = "2026"

[bind]
# 未声明的标准能力域自动继承 One-Best-Default；显式覆写须满足同一 port 契约与能力预算
"std.http.client" = "reqwest-rustls"
"std.db.sql"      = "sqlx-postgres"
"std.auth.jwt"    = "jsonwebtoken"
"port.payment"    = "adapters/stripe_zone_c.gift"
```

3. **锁定与防漂移**：所有 `[bind]` 绑定项、包版本约束与 `BuildCapabilityBudget` 均以领域分离 BLAKE3 摘要（`gift.lock.v2.canonical`、`gift.pkg.tree.v1`、`gift.pkg.gfi1.v1`、`gift.pkg.budget.v1`）钉扎至 `gift.lock` v2；任何未经锁文件同步的隐式依赖升级或能力扩张均触发 `E-LOCK-DRIFT` 或 `E-LOCK-BUDGET-DRIFT` 并阻断构建。

### 1.2 34 项 `One-Best-Default` 默认最优轮子目录

为消除生态选型碎片化并避免重复造轮子（遵循 [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](./WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md) 与 [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)），Gift 为 **34 项通用工程基础设施域**预设唯一 `One-Best-Default` 默认轮子。

> **术语消歧（34 项能力域 vs 21 个锁定 Crate）**：本规范与各架构文档中的 **34 项 `ONE_BEST_DEFAULT_WHEELS` 能力域**在底层物理映射至根目录 [`Cargo.toml`](../../Cargo.toml) 锁定的 **21 个 `sota-wheels` Crate**（外加常驻基础依赖与按需启用的外部工具链），因多个能力域复用同一核心基础轮子，二者属于能力域维度与物理 Crate 依赖维度的映射关系而非数量冲突。

> **诚实工程边界标注**：下表严格区分两类落地状态——**`[Locked-24]`** 表示已在仓库根目录 [`Cargo.toml`](../../Cargo.toml) `[workspace.dependencies]` 中物理锁定（含 3 项常驻基础依赖与 `sota-wheels` 21 项接入矩阵，外加 `gift-verifier` 受限 `syn` 与前端 `unicode-*`/`pretty`）；**`[Ext-10]`** 表示面向完整生产宿主生态与外部工具链的规范化默认绑定目标（在 `[bind]` 显式启用或外部工具链就绪时接入，未强行拉入默认离线核心编译树）。

| 分类域 | 序号 | 基础设施域 | `One-Best-Default` 默认轮子 | 依赖隔离层 | 落地状态与工程职责 |
| :--- | :-: | :--- | :--- | :---: | :--- |
| **一、编译前端与工具链（1–10）** | 1 | 确定性词法扫描 DFA | `logos = "0.14"` | Tier 2 | `[Locked-24]` P-1 22 词表确定性 DFA 扫描加速 |
| | 2 | 无损具体语法树（CST） | `rowan = "0.15"` | Tier 2 | `[Locked-24]` 红绿无损 CST，保留注释与错误恢复节点 |
| | 3 | 按需增量计算图 | `salsa = "0.18"` | Tier 2 | `[Locked-24]` 增量查询缓存与 Early-Cutoff 引擎 |
| | 4 | LSP 传输骨架 | `lsp-server = "0.7"` | Tier 2 | `[Locked-24]` JSON-RPC 2.0 `stdio` 并发消息循环 |
| | 5 | LSP 协议类型契约 | `lsp-types = "0.97"` | Tier 2 | `[Locked-24]` LSP 3.17 规范类型定义 |
| | 6 | 多跨度终端诊断渲染 | `miette = "7"` | Tier 2 | `[Locked-24]` 多文件/多跨度高亮与修复建议渲染 |
| | 7 | 命令行接口解析 | `clap = "4"` | Tier 2 | `[Locked-24]` `giftc` 全子命令解析与校验 |
| | 8 | 结构化序列化框架 | `serde = "1"` | Tier 0/2 | `[Locked-24]` IR、证书与契约清单序列化契约 |
| | 9 | JSON 编解码 | `serde_json = "1"` | Tier 0/2 | `[Locked-24]` SARIF 2.1.0、OpenAPI 与 JSON-RPC |
| | 10 | TOML 清单编解码 | `toml = "0.8"` | Tier 2 | `[Locked-24]` `gift.toml` 与 `gift.lock` 读写 |
| **二、包求解、密码学与基础数据（11–18）** | 11 | CDCL 包版本求解 | `pubgrub = "0.2"` | Tier 2 | `[Locked-24]` 冲突驱动依赖求解与可读冲突溯源 |
| | 12 | 内容寻址高速哈希 | `blake3 = "1.5"` | Tier 0/2 | `[Locked-24]` Non-TCB `gift.lock` / `GSP2` / `GFCAS2` 摘要（`GFI1`/`GFTSPAN2`/`GFC1 v2` 使用域分隔 SHA-256） |
| | 13 | 标准密码学摘要 | `sha2 = "0.10"` | Tier 0 | `[Locked-24]` `GFC1 v2` 证书与 SLSA 校验摘要 |
| | 14 | 常量时间比较原语 | `subtle = "2.6"` | Tier 1/3 | `[Locked-24]` Mode 3 IFC 防侧信道比较与选择 |
| | 15 | 规范确定性 CBOR | `ciborium = "0.2"`（`no_std`：`minicbor`） | Tier 1/3 | `[Locked-24]` `GFCBOR1` 规范键序与 DoS 上界守卫 |
| | 16 | 精确十进制金融算术 | `rust_decimal = "1.36"` + `gift-numerics` | Tier 1/3 | `[Locked-24]` 宿主互操作与零依赖单舍入 `Decimal<S>` |
| | 17 | 时区与日历算术 | `jiff = "0.1"` | Tier 3 | `[Locked-24]` IANA 时区库与 RFC 9557 日历运算 |
| | 18 | 属性测试与反例收缩 | `proptest = "1.5"` | Dev/Test | `[Locked-24]` 结构化属性模糊测试与收缩驱动 |
| **三、Zone C 核心网络与存储宿主（19–24）** | 19 | 异步执行运行时 | `tokio = "1"` | Tier 3 | `[Locked-24]` 多线程异步调度与结构化取消 |
| | 20 | HTTP 客户端传输 | `reqwest = "0.12"`（`rustls-tls`） | Tier 3 | `[Locked-24]` 纯 Rust TLS HTTP 客户端，禁 OpenSSL |
| | 21 | gRPC / HTTP2 传输 | `tonic = "0.12"` | Tier 3 | `[Locked-24]` 强类型 Protobuf v3 gRPC 服务与客户端 |
| | 22 | 关系型数据库驱动 | `sqlx = "0.8"`（`postgres`） | Tier 3 | `[Locked-24]` 异步参数化 SQL 与 `RelPlan` RLS 集成 |
| | 23 | 传输层安全协议栈 | `rustls = "0.23"` | Tier 3 | `[Locked-24]` 纯 Rust TLS 1.2/1.3 协议实现 |
| | 24 | 身份令牌签名与核验 | `jsonwebtoken = "9"` | Tier 3 | `[Locked-24]` JWT 校验（产出经 `Untrusted<T>` 脱污） |
| **四、扩展生产宿主、嵌入式与验证工具链（25–34）** | 25 | Wall 2 Rust-0 AST 审计解析 | `syn`（受限特性：`full`, `parsing`, `visit`） | Tier 0 | `[Ext-10]` 已锁定于 `gift-verifier`，专供 Wall 2 AST 复核 |
| | 26 | Unicode 标识与安全归一化 | `unicode-ident` + `unicode-normalization` + `unicode-bidi` | Tier 2 | `[Ext-10]` UAX #31、NFC 归一化与 12 类 Bidi 防护 |
| | 27 | 代数文档漂亮打印 | `pretty` | Tier 2 | `[Ext-10]` Wadler-Lindig 确定性代码格式化 |
| | 28 | Zone C HTTP 服务端路由 | `axum` | Tier 3 | `[Ext-10]` 基于 `tokio`/`tower` 的类型安全 HTTP 入口 |
| | 29 | 嵌入式 `#![no_std]` 异步执行器 | `embassy-executor` + `embedded-hal` | Tier 1/3 | `[Ext-10]` Cortex-M / RISC-V 无堆静态异步执行框架 |
| | 30 | 结构化可观测与 W3C Trace | `tracing` + `opentelemetry` | Tier 3 | `[Ext-10]` 跨 CPS/事务 `W3C TraceContext` 与 `ObsSafe` 遥测 |
| | 31 | 线性时间无 ReDoS 正则引擎 | `regex-automata` | Tier 2/3 | `[Ext-10]` 严格 $O(N)$ 自动机匹配，阻断指数回溯 |
| | 32 | Wasm Component 宿主与 WIT 绑定 | `wasmtime` + `wit-bindgen` | Tier 3 / 工具链 | `[Ext-10]` `wasm32-wasip2` 组件实例化与能力沙箱 |
| | 33 | 外部 SMT Portfolio 求解后端 | `z3` + `cvc5`（配套 `carcara` Alethe 核验） | 外部子进程 | `[Ext-10]` 隔离于 TCB 之外的外部证明搜索进程池 |
| | 34 | 原生机器码编译、链接与工程图渲染 | `rustc`（LLVM / Cranelift）+ `lld`/`mold` + Graphviz `dot` | 外部工具链 | `[Ext-10]` 零开销机器码生成、三路 DDC 与层级 SVG 渲染 |

### 1.3 编译期 Coherence 唯一性门禁

Gift 将 RFC-2451 孤儿/一致性规则（[`coherence_orphan.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/typeck/coherence_orphan.rs) `verify_global_coherence_index` 与 [`protocol_monomorphizer.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/effects/protocol_monomorphizer.rs)，与 Lean 4 `Gift11` 1:1 对应）延伸至工作区装配根层，在 Stage 3/链接期实施以下四条编译期门禁：

1. **端口绑定全局唯一律（Unique Composition Binding）**：对于任意 `(PortId, TargetProfile)` 二元组，整个工作区装配根内 **MUST** 存在且仅存在一条生效绑定。若同一 `port` 在根 `gift.toml` 与成员包中被重复绑定、存在重叠实现或缺失必需绑定，编译器 **MUST** 在链接前以 `E-COH-*` 确定性拒绝。
2. **孤儿覆写禁令（Orphan Binding Prohibition）**：非根成员包与第三方依赖 **MUST NOT** 对外部 `port` 与外部适配器类型声明全局 `[bind]` 覆写；第三方包仅可暴露具名适配器构造器，唯一装配权严格收归顶层应用根 `gift.toml`。
3. **菱形依赖命名空间隔离（Diamond Isolation）**：[`pkg_resolver.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-ops/src/pkg_resolver/mod.rs) 通过 `canonical_namespace_id(name, major)` 与 `DiamondAuditReport`（`ERR_PKG_DIAMOND_ISOLATION`）保证不同主版本的间接依赖严格隔离，防止公共类型统一化冲突或隐式引入双份异步运行时。
4. **零 RCE 构建期能力沙箱**：构建系统彻底禁止 `build.rs` 式任意代码执行与隐式过程宏（`ERR_PKG_RCE_FORBIDDEN`）；每个依赖包在 `gift.toml` 声明的 `BuildCapabilityBudget` 必须满足 $\text{UsedEffects} \subseteq \text{ApprovedBudget}$，超界即在装配阶段阻断。

### 1.4 自动生成隐藏 `.gift-build/Cargo.toml` 机制

为向开发者彻底屏蔽底层 Rust 工具链样板并确保构建产物可复现，编译器采用**单向隐藏清单元生成**机制：

1. **隐藏生成与只读隔离**：执行 `giftc build` / `giftc check` / `giftc multitarget` 时，编译器根据 `gift.toml`、`gift.lock` 与各模块经 Stage 3 推导的静态效应行，单向生成隐藏构建目录 `.gift-build/` 及 `.gift-build/Cargo.toml`（连同生成的 `src/lib.rs` 与目标分包）。`.gift-build/` **MUST** 纳入版本控制忽略清单（`.gitignore`），严禁人工直接编辑；每次构建前先核对 `gift.toml` + `gift.lock` 摘要指纹，若检测到外部篡改则无条件覆写重建。
2. **效应驱动的最小特性裁剪（Effect-Driven Feature Pruning）**：生成器仅依据当前工程实际使用的效应行注入对应依赖与最小特性集（一律强制 `default-features = false`）。例如：纯 Zone A `core_m0` 工程生成的 `.gift-build/Cargo.toml` 包含零异步运行时与零网络依赖；仅当模块声明 `Http` 或 `Sql` 效应时，才在 Zone C 宿主胶水包中按 `[bind]` 注入 `reqwest`（`rustls-tls`）或 `sqlx`（`postgres`）。
3. **锁定发布优化与安全档位**：生成的 `.gift-build/Cargo.toml` **MUST** 自动写入与 [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) §6.1 及 [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) §2.5 一致的发布档位（`[profile.release]`：`opt-level = 3`、`lto = "fat"`、`codegen-units = 1`、`strip = "symbols"`、`panic = "abort"`；以及面向共享 Wasm 校验器的 `[profile.gift-wasm-client]`：`opt-level = "z"`、`lto = "fat"`、`panic = "abort"`、`strip = "symbols"`）。

---

## 2. 代码即唯一事实源（Code-as-SSOT）与 24 种工程图零漂移投影

### 2.1 Code-as-SSOT 形式化模型与物理隔离

Gift 确立**代码即唯一事实源（Code-as-SSOT）**的工程宪法：经过 P-1 零重载 22 词唯一规范前端（[`p1_canonical.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/frontend/canonical_ir.rs)）解析并由单主干编译器核验的 `.gift` 源码集合 $\mathcal{S}_{\text{P1}}$ 与装配根 $\mathcal{M}_{\text{gift.toml}}$ 构成系统的唯一权威真源。全部架构视图、行为图、数据/安全图、工业 MBSE 模型与供应链清单均为其确定性纯函数投影：

$$\Pi: (\mathcal{S}_{\text{P1}}, \mathcal{M}_{\text{gift.toml}}) \longrightarrow (\mathcal{G}_{24}, \mathcal{X}_{10})$$

其中 $\mathcal{G}_{24}$ 为 6 大正交工程轴下的 24 张内联 SVG 工程图，$\mathcal{X}_{10}$ 为 10 份配套工业标准交换文件。依据 [`docs/README.md`](../README.md) 的 Diátaxis 信息架构，**人工编写规范层**（`docs/spec/`、`docs/adr/`、`docs/architecture/`）与**自动生成只读投影层**（`docs/generated/`，标记 `linguist-generated=true`）物理隔离，并由 `giftc docs-sync --verify-ssot` 与 [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py) 在 CI 强制执行零漂移门禁。

### 2.2 `p1_diagram_bridge.rs` 与 6 轴 24 种工程图零漂移投影管线

为根除传统架构文档“手绘即过时”以及历史前端双轨解析导致的语义漂移，工程图投影管线遵循**单一规范前端直连**拓扑：

```text
[.gift 源码 + gift.toml]
          |
          v
  frontend::p1_canonical::P1CanonicalFrontend
  (唯一 P-1 22 词词法 / 0 冲突 LL(1)+Pratt 无损 CST / HIR-THIR-MIR)
          |
          v
  p1_diagram_bridge.rs  <-- 规范桥接接口：将 P-1 规范语义 IR 无损映射为投影图元
  (现行提取与投影核心实现于 ast_graph_extract.rs + graph_projector.rs)
          |
          v
  diagrams/graph_projector.rs  (6 轴并行确定性投影 + BTreeMap 稳定排序)
          |
          +---> Graphviz `dot -Tsvg` (PATH 可用时优先渲染层次拓扑)
          +---> 内置 `#![forbid(unsafe_code)]` svg_layout_engine (时序/热力图及离线 Sugiyama 回退)
          |
          v
  [24 张原生内联 SVG + 零 <script> 安全 HTML 图集 + 10 份工业标准交换文件]
```

> **实现对齐与单一注册表说明**：24 张规范图 ID 与逐项视图名称的唯一权威注册表归属于 [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) §5.1（本规范不重复抄录逐图明细以恪守“每项注册表仅有一位所有者”的 SSOT 原则）。在代码演进中，`p1_diagram_bridge.rs` 规范定义了从 `P1CanonicalFrontend` / Stage 1–5 语义 IR 直连投影引擎的唯一无损桥接层，用于彻底取代基于局部文本扫描的旁路抽取，确保每一条边、状态转移、效应依赖与目标派生静态栈界热力数据均与实际通过编译核验的 IR 逐字节一致。

下表汇总 6 大正交工程轴的模块归属、核心语义输入与配套交换产物：

| 正交工程轴（Axis） | 图数 | 投影生成模块（`crates/gift-v1-frontend/src/diagrams/`） | 消费的规范 IR 语义输入 | 配套工业标准交换物（$\mathcal{X}_{10}$） |
| :--- | :-: | :--- | :--- | :--- |
| **Axis 1：架构与结构** | 4 | [`diagrams_arch_c4.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/diagrams/arch_c4.rs) | 包/模块 DAG、Zone A/B/C 边界、`record`/`enum` 代数类型 | `c4_workspace.dsl` |
| **Axis 2：行为、协议与并发** | 5 | [`diagrams_behavior_flow.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/diagrams/behavior_flow/mod.rs) | `design` 状态机转移、`port` 时序、CFG、并发库所、Saga 4 态恢复 | `petri_net.pnml` |
| **Axis 3：数据、内存与安全** | 5 | [`diagrams_data_security.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/diagrams/data_security/mod.rs) | 实体纪元、IFC/TINI 安全格、MVS-2A 租约、Wall 2 `GFC1 v2` DAG、目标派生静态栈界热力 | 汇总入 `engineering_graphs.json` |
| **Axis 4：工业 MBSE 与自动化** | 2 | [`diagrams_industrial_ops.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/diagrams/industrial_ops/mod.rs) | 系统块/状态机约束与确定性顺序功能图 | `sysml_v2_mbse.sysml`、`plcopen_iec61131_sfc.xml` |
| **Axis 5：供应链与生产运维** | 2 | [`diagrams_industrial_ops.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/diagrams/industrial_ops/mod.rs) | `gift.toml`/`gift.lock` 依赖摘要、W3C Trace 与 `SIGTERM` 排空拓扑 | `cyclonedx_slsa_sbom.cdx.json`、`prod_observability_sigterm.obs.json` |
| **Axis 6：经典企业工程视图** | 6 | [`diagrams_enterprise_extra.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/diagrams/enterprise_extra.rs) | 跨信任边界数据流、跨角色泳道、全工程调用图、FTA 故障树、事件风暴、组件网格 | 汇总入 `engineering_graphs.{html,mmd,dot,json}` |

全部投影产物 **MUST** 满足三项确定性约束：（1）所有图遍历与输出排序严格采用 `BTreeMap` / `BTreeSet`，保证同源码输入逐字节输出一致；（2）生成的 `engineering_graphs.html` **MUST NOT** 包含任何 `<script>` 标签或外部 CDN 链接，确保离线审计零 XSS 风险；（3）每个节点与边携带 `GFTSPAN2` 源码位置映射，支持与源码双向精准定位。

### 2.3 “画布仅作为受控投影而非主源码”的架构边界

Gift 明确拒绝“可视化画布即主源码（Visual Canvas-as-Source）”或无约束双向同步模型，从信息论与工程可维护性出发锁定**画布仅作为受控投影（Canvas-as-Controlled-Projection）**的硬边界：

1. **数学不可逆性（投影降维定理）**：投影函数 $\Pi$ 将高维形式化程序（包含精化类型、Rémy 效应行、MVS-2A 借用生命周期、`always`/`keep`/`never` 不变式与 `GFC1` 证明义务）降维为二维拓扑视图。画布的节点坐标、折线路由与分组折叠属于非语义展示信息，而画布连线缺失完整类型与证明语义，故语义等价逆映射 $\Pi^{-1}$ 不存在。
2. **版本控制与评审退化防线**：以画布 XML/JSON 作为主源码会导致单次微小逻辑变更引发大面积坐标抖动，破坏 `git diff` 可读性、三方合并确定性与代码审计可信度。
3. **四条刚性边界规范（RFC 2119）**：
   - **只读投影红线**：任何架构图、状态机画布或 HTML 图集 **MUST** 作为 `.gift` 源码的只读衍生视图存在；画布渲染器 **MUST NOT** 直接覆写或生成替代 `.gift` 的平行主源码文件。
   - **侧车布局隔离**：若交互式查看器允许用户拖拽微调布局或保存缩放状态，布局元数据 **MUST** 仅存为可随时丢弃的侧车文件（不参与 `GFI1` 哈希、不进入 `gift.lock`、不影响编译与证明结果）。
   - **受控结构化重构唯一通道**：当 IDE 视图支持从图形界面发起“重命名状态 / 新增转移边 / 调整端口连接”等操作时，操作 **MUST** 经由 LSP `CodeAction` 翻译为无损 CST 源码重构补丁并写入 `.gift` 文件，随后触发 `源码变更 -> 单主干编译与 Wall 2 核验 -> 确定性重新投影` 的单向闭环；任何未通过静态检查的编辑均不会产生合法投影。
   - **`GFTSPAN2` 精确溯源**：画布上的每个语义图元 **MUST** 通过 `GFTSPAN2` 锚定到精确的 `.gift` 文件路径与行列跨度，实现诊断高亮、覆写跳转与证明 DAG 反例定位的无缝闭环。

---

## 3. 全目标后端闭环、函数体级增量 LSP、三层 SMT 与 `GFTREC01` 回放

### 3.1 全目标后端闭环（Unified Multi-Target Backend Closure）

经由 Stage 1–5 统一类型、效应、MVS-2A 所有权、目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`）与 Wall 2 `GFC1 v2` 核验后，[`spine_multitarget_emitter.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_multitarget_emitter.rs) 从同一份已认证 `SemanticProjectIR` / `VerifiedProofErasedMir` 单点发射全部目标产物，确保跨平台、跨语言契约**零语义漂移**：

| 目标后端 | 发射与验证模块 | 核心技术规范与硬性不变量 | 仓库契约参考 |
| :--- | :--- | :--- | :--- |
| **原生 `Rust-0` 产物** | [`spine_stage6_rust0.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_stage6_rust0/mod.rs)、[`p1_rust0_pass.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/passes/rust0_pass/mod.rs)、[`rust_codegen_quality_auditor.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/rust_codegen_quality_auditor.rs) | `#![forbid(unsafe_code)]`、零 `dyn`、热路径零堆分配（`&mut StepScratch` 双缓冲）、Proof-Erased 算术、`#[repr(C, align(64))]`、8 项质量审计 `10,000 bps` 满分。 | `giftc build` / `giftc audit-codegen` |
| **嵌入式 `#![no_std]` 核心（目标派生静态栈界）** | [`spine_multitarget_emitter.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_multitarget_emitter.rs)、[`spine_nostd_live_verifier.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/fuzzers/spine/spine_nostd_live_verifier.rs) | 严格 `#![no_std]` + `#![forbid(unsafe_code)]`，禁止任何 `std::` 或 `alloc::` 导入；按目标平台指针与栈模型（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式 32 位 `PTR=4` 默认档位示例 `16_384` 字节 / `16 KiB`）执行传递调用图静态栈界估算（超限触发 `ERR_MEM_STACK_EXCEEDED`）、调用环拦截（`ERR_MEM_STACK_CYCLE`）与 `EMBEDDED_OUTBOX_CAPACITY = 16`；须在实机 `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` 下零告警编译通过。 | [`contracts/embedded_no_std.rs`](../../contracts/embedded_no_std.rs) |
| **Wasm Component Model WIT 与 `< 16 KiB` 客户端** | [`spine_multitarget_emitter.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_multitarget_emitter.rs)、`crates/gift-client-wasm` | （1）面向边缘与多语言组件互操作：发射 `wasm32-wasip2` Component Model WIT 世界定义，默认关闭环境权威（`zero_wasi_default_deny: true`），显式能力上限 `cap <= 5`（超限触发 `E-TARGET-POLICY-INVALID`）；（2）面向浏览器/移动端同源校验：`gift-client-wasm` 采用 `#![no_std]`、零 `alloc`、零外部依赖与 `--profile gift-wasm-client`，发布 `.wasm` 体积严格 `< 16,384` 字节（超限触发 `E-M6-WASM-BUDGET`）。 | [`contracts/component.wit`](../../contracts/component.wit) |
| **TS / Py / Go 零漂移多语言 SDK 与接口契约** | [`polyglot_sdk_bindgen.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/codegen/targets/polyglot_sdk_bindgen/mod.rs)、`v27_polyglot_sdk_bindgen.rs` *(superseded & removed)* | 从同一 `ContractIr` / `SchemaWireManifest` 同步生成接口定义与客户端 SDK，共享同一 `GFI1` 契约指纹与字段校验元数据（区间、长度、定点标度与 `GFCBOR1`/JSON 线编码）：<br>• **已落地契约**：OpenAPI 3.1 JSON、Protobuf v3、TypeScript 类型定义（`.d.ts`）、Python 类型化存根（`.py` / `.pyi`）；<br>• **Go 零漂移 SDK 规范扩展**：沿同一 `SchemaWireManifest` 映射为无反射强类型 Go `struct`、显式 `(T, error)` 返回值（映射 Gift `Result` 与 4 态 `Outcome`）、定点数精确表示及确定性 `GFCBOR1`/JSON 编解码器，彻底消除跨语言手写 DTO 漂移。 | [`contracts/client.d.ts`](../../contracts/client.d.ts)、[`contracts/client.py`](../../contracts/client.py)、[`contracts/openapi_3_1.json`](../../contracts/openapi_3_1.json)、[`contracts/service.proto`](../../contracts/service.proto) |

### 3.2 函数体级 Early-Cutoff 增量编译与 LSP 架构

Gift 在 [`salsa_incremental_engine.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/ir/salsa_incremental_engine.rs)、[`spine_incremental_salsa_bridge.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_incremental_salsa_bridge.rs) 与 [`wire_contracts.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/workspace/wire_contracts.rs) 中实现基于 **`GFI1 v2` 四哈希防火墙** 的增量编译与低延迟 LSP 闭环（协议入口位于 [`crates/gift-cli/src/lsp/server.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-cli/src/lsp/server/mod.rs)）：

1. **`GFI1 v2` 四哈希接口指纹**：每个编译单元维护 4 个独立的 BLAKE3-256 摘要（定义于 [`wire_formats.schema.json`](../spec/ref/wire_formats.schema.json)）：
   $$\text{GFI1}(m) = (\text{ast\_hash},\ \text{sig\_hash},\ \text{effect\_hash},\ \text{proof\_hash})$$
   其中 `ast_hash` 覆盖含函数体在内的规范抽象语法树；`sig_hash` 仅覆盖导出类型与函数签名；`effect_hash` 覆盖声明/推导的公开效应行；`proof_hash` 覆盖导出不变式与 Assume-Guarantee 证明摘要。
2. **函数体级 Early-Cutoff 判定定理**：依据 `can_early_cutoff(old, new)`（`wire_contracts.rs`）与 `InterfaceHashes::is_early_cutoff`（`salsa_incremental_engine.rs`）：
   $$\text{EarlyCutoff}(m_{\text{old}}, m_{\text{new}}) \iff (\text{sig\_hash}' = \text{sig\_hash}) \land (\text{effect\_hash}' = \text{effect\_hash}) \land (\text{proof\_hash}' = \text{proof\_hash})$$
   当开发者仅修改函数体内部实现或局部注释时，虽然 `ast_hash` 发生变化，但后三项接口哈希保持不变：编译器仅对当前已编辑的函数体/模块执行局部重检与局部代码生成，并立即在模块边界触发 **Early Cutoff**，所有下游传递依赖模块的重检与重验证数量严格为 **`0`**（记录于 `SpineIncrementalRun::modules_early_cutoff`）。仅当签名、公开效应行、导出证明契约或模块导出声明发生变化时，才沿反向依赖 DAG 精确使受影响子图失效。
3. **事务快照隔离与 LSP 编辑期韧性**：[`SpineIncrementalSession::check_workspace_incremental`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_incremental_salsa_bridge.rs) 在克隆数据库快照 `next_db` 上试算变更；若用户正处于未闭合输入或语法错误状态，LSP 仅通过 `LspDiagnostic` 回传增量错误恢复诊断与修复建议，**MUST NOT** 破坏最近一次已知良好的增量数据库状态 `last_report`，保证大型工作区在高频击键下的亚 50 ms 响应稳定性。

### 3.3 三层 SMT Portfolio 与 Assume-Guarantee 模块化摘要

为同时满足交互式编辑的低延迟要求与高安全边界的形式化完备性，Stage 5 验证子系统采用**三层 SMT Portfolio 调度**结合 **Assume-Guarantee 模块化摘要**，并将全部求解搜索严格隔离于最小可信计算基（Tier 0 Wall 2）之外：

| 验证层级 | 延迟量级 | 求解机制与组件 | 适用证明义务与失败处理策略 |
| :--- | :---: | :--- | :--- |
| **Tier 1：内置确定性决策核** | 微秒级（$\mu\text{s}$） | 编译器内联区间算术、线性守恒综合（`omega_bitwidth_synth`）、常量折叠与目标派生静态栈界动态规划 | 闭合常规算术边界、数组索引与守恒义务；无外部进程开销，直接签发基础 `GFC1 v2` 推导步。 |
| **Tier 2：常驻外部 SMT Portfolio 进程池** | 毫秒级（$\text{ms}$） | [`smt_worker_pool.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-verifier/src/smt_worker_pool/mod.rs) 维护确定性常驻 `z3` / `cvc5` 工作进程池（锁定 `random_seed = 0`、`timeout_ms`、`memory_limit_mb`、`--produce-unsat-cores`、`--proof-format=alethe`） | 对复杂线性/位向量/代数不变式并发投递多求解器 Portfolio；优先采纳首个产出可验证证明的结果，并提取极小不可满足核（Unsat Core / MARCO MUS）支撑精准诊断。 |
| **Tier 3：离线深度核验与诚实降级边界** | 秒级（受显式超时硬截断） | 长时限批量证明检查、Alethe 证明项转换至 `GFC1 v2` 并交由独立 Tier 0 `gift-kernel-checker` / `gift-verifier` 复验 | 对不可判定或超预算的非线性义务（`QF_NIA`、`HB-01`），失效封闭返回 `SmtQueryResult::Unknown` 与 `E-VER-*` 诊断，引导拆分辅助引理或切换有界验证，**MUST NOT** 静默放行或插入 `GfcRule::TrustHole`。 |

**Assume-Guarantee 模块化验证摘要协议**：

1. **边界契约抽象**：每个模块与 `design` 状态机在导出边界上仅暴露其经验证的 `(Assume, Guarantee)` 规范摘要——`Assume` 刻画调用方必须满足的前置类型精化、输入区间与端口前置条件；`Guarantee` 刻画被调方承诺的后置不变式、守恒律、效应行上界与静态栈深上界。
2. **局部可组合性与零全局耦合**：当模块 $A$ 调用模块 $B$ 时，Stage 5 仅将 $B$ 的已认证 `Guarantee` 作为公理前提引入 $A$ 的验证条件（VC），并核验 $A$ 的实参满足 $B$ 的 `Assume`，而无需展开 $B$ 的函数体或跨模块构造全程序单块 SMT 公式，从而将证明复杂度约束在单模块局部规模。
3. **与 `GFI1` Early-Cutoff 的正交协同**：模块摘要的规范哈希直接编码为 `GFI1 v2` 的 `proof_hash`。只要函数体内部优化或重构仍满足既有 `(Assume, Guarantee)` 摘要并重新通过局部 Wall 2 核验，其 `proof_hash` 保持不变，全工作区依赖方的 SMT 证明缓存与 `GFC1 v2` 证书全部命中复用。

### 3.4 `GFTREC01` 时间旅行确定性回放（Time-Travel Deterministic Replay）

为使生产环境偶发故障与分布式并发竞态在本地单进程内可 100% 逐比特复现，Gift 定义冻结线格式 **`GFTREC01`**（权威机读规范见 [`docs/spec/ref/wire_formats.schema.json`](../spec/ref/wire_formats.schema.json)），打通生产黑匣子录制与 Tier 2 确定性仿真运行时（[`dst_1000_harness.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-runtime-ledger/src/distributed/dst_1000_harness.rs)、[`zone_c_host_adapters.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-runtime-ledger/src/distributed/zone_c_host_adapters/mod.rs)）：

1. **线格式帧结构**：`GFTREC01` 轨迹日志由固定 8 字节魔数 `magic[8] = "GFTREC01"`、确定性伪随机根种子 `seed: u64`、按全序元组排列的事件序列 `events[(vtime, prio, node, seq, payload)]` 及全文件 `BLAKE3` 完整性校验摘要组成。
2. **仅记录边界非确定性输入（Zero-Core-Instrumentation）**：由于 Zone A（`core_m0`）与 Zone B（`dist_m2`）严格禁止隐式环境权威（物理时钟、非确定性随机数与无序哈希迭代），生产黑匣子仅需在 Zone C 宿主适配器与异步边界截获入站事件载荷（外部网络响应、逻辑时钟滴答、故障/断连信号与持久化回执），纯计算热路径零额外追踪插桩，满足 `ObsSafe` 脱敏约束且不泄露 `Secret<T>`。
3. **单命令时间旅行回放与极小反例收缩**：
   - 执行 `giftc replay <trace.gftrec01>` 将离线轨迹注入 Tier 2 DST 调度器，按 `(vtime, prio, node, seq)` 字典序优先队列逐比特重放全部节点状态迁移；
   - 结合周期性不可变状态检查点与 `GSP2` 源码符号表，支持任意逻辑时间点 `vtime` 的前后步进检视（时间旅行调试）、验证 Belnap `UnknownDisconnect(⊥)` 断连状态下是否严守“禁止自动冲正、仅允许只读探针收敛”不变量；
   - 当轨迹复现不变式违例或异常分支时，可对 `GFTREC01` 事件序列执行 `ddmin` 确定性增量缩例，自动产出可归档为永久回归测试的极小故障复现轨迹。
