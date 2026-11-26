# Gift 统一架构工程规范（v2.0 · ISO/IEC/IEEE 42010 SSOT）（ARCHITECTURE STANDARD）

- **文档标识**：`GIFT-STD-ARCH-42010-2026` · **Version `v2.0`** · **Layer 0 Root**: [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`ADR_LINEAGE_MASTER.md`](../adr/ADR_LINEAGE_MASTER.md) · [`REQUIREMENTS_TRACEABILITY_MATRIX.md`](../governance/REQUIREMENTS_TRACEABILITY_MATRIX.md)
- **遵循标准**：ISO/IEC/IEEE 42010:2022（系统与软件工程——架构描述）、RFC 2119 / RFC 8174（规范性关键词）
- **适用范围**：Pure Unified Gift **11-Crate** Rust 2024 编译器、静态分析器、确定性虚拟机、Wall 2 证明核验器、纯 Rust 控制面与工程图谱投影工具链（与 `Cargo.toml` 及 `ADR-066` 完全对齐）
- **基线版本**：`giftc 0.1.0 (Pure Unified Gift v1.0)` / Rust Edition `2024`
- **安全基线**：全工作区强制 `#![forbid(unsafe_code)]`、零 `HashMap`/`HashSet`（严格 `BTreeMap`/`BTreeSet` 确定性集合）、零编译期 AI 依赖

---

## 1. 规范性约定与 ISO/IEC/IEEE 42010 架构描述元数据

### 1.1 RFC 2119 / RFC 8174 关键词约定

本文档中的大写关键词 **MUST**、**MUST NOT**、**REQUIRED**、**SHALL**、**SHALL NOT**、**SHOULD**、**SHOULD NOT**、**RECOMMENDED**、**MAY** 和 **OPTIONAL** 均按 RFC 2119 与 RFC 8174 解释。

### 1.2 利益相关方、关注点与架构视点（ISO/IEC/IEEE 42010）

| 利益相关方（Stakeholder） | 核心架构关注点（Concerns） | 对应架构视点（Viewpoint） | 权威产出物 |
| :--- | :--- | :--- | :--- |
| **语言与编译器工程师** | 模块无环性、单主干语义一致性、增量编译早停、语法错误恢复 | 工作区 DAG 视点、Single-Spine HIR 视点、Salsa/`GFI1` 增量视点 | `Cargo.toml`、`SemanticProjectIR`、`wire_contracts.rs` |
| **形式化验证与安全审计员** | 零 `unsafe` TCB、3-Zone 物理隔离、IFC/TINI 无干涉、Wall 2 证明无洞 | 3-Zone 安全边界视点、Wall 2 `GFC1` 追溯视点 | `gift-kernel-checker`、`gift-security`、`zone_c_ffi_gate.rs` |
| **高性能系统与底层架构师** | 热路径零堆分配、证明擦除、16 KiB 栈红线、确定性燃料上界 | Rust-0 零分配代码生成视点、资源界限视点 | `perf_zero_alloc_codegen.rs`、`stack_bound.rs` |
| **企业架构与工业 MBSE 团队** | 多视角图谱零漂移、C4/UML/SysML v2/IEC 61131-3/SBOM 一键同步 | 6 轴 24 图正交投影矩阵视点 | `graph_projector.rs`、`engineering_graphs.html` |
| **SRE 与 DevSecOps 团队** | 可复现构建证明、SARIF 2.1.0 门禁、SIGTERM 优雅排空、离线锁文件 | 供应链与生产运维视点 | `ops_repro.rs`、`workspace_manifest.rs` |

### 1.3 核心架构公理与不可变约束（Core Closure Lock）

根据 `BOUNDARY_MANIFEST.json`（`schema: "gift.core-closure-lock/1"`），系统 **MUST** 满足以下 5 项不可约原语与 5 项排除公理：

- **5 项原语**：`state_and_invariant`、`transition_and_effect_boundary`、`conflict_preservation_and_blame`、`causal_dependency_and_invalidation`、`honest_halting_and_sovereignty`。
- **5 项排除公理**：`A1_NO_CONTINUOUS_STOCHASTIC`、`A2_NO_IN_STEP_ONTOLOGY_MUTATION`、`A3_NO_OPEN_PRAGMATICS_OR_GAME_EQUILIBRIA`、`A4_NO_SELF_VERIFICATION_OR_SELF_AUTH`、`A5_NO_ILLUSORY_LOSSLESS_INVERSE_FUNCTOR`。
- **6 项不可约规则**：`R1_NON_COLLAPSE`、`R2_NON_AMPLIFICATION_ON_PARTIALITY`、`R3_LEXICOGRAPHIC_HARD_FIRST`、`R4_TRANSITIVE_POS_NEG_INVALIDATION`、`R5_MODALITY_AUTHORITY_ORTHOGONALITY`、`R6_HONEST_BUDGET_EXHAUSTION`。
- **零 `@` 语法与收敛语法约束**：Gift v1.0/v2.9 表层语法 **MUST NOT** 引入 `@` 属性标注；任何位于字符串/注释之外的 `@` 词元 **MUST** 触发诊断码 `E-SYN-NO-AT-ATTR`。用户层唯一语言已收敛为 **3 原语 + 14 全局 + 3 上下文 + 2 循环关键词（共 19 词） + 单一 `{ ... }` 块定界 + `<-` 唯一状态跃迁 + `<= 44` 严格 LL(1) 外层产生式**（`ADR-063`–`ADR-066`、`Gift14_Complete44LL1Grammar.lean`）。

---

## 2. 11-Crate `#![forbid(unsafe_code)]` Rust 2024 工作区 DAG

### 2.1 工作区拓扑与严格无环依赖图

工作区根目录 `Cargo.toml`（`resolver = "2"`）包含严格无环的 **11 个** Rust 2024 crate。所有现役非 Wasm/非冻结 crate **MUST** 在根模块声明 `#![forbid(unsafe_code)]`，且严禁对任何 TypeScript/Bun 遗留宿主产生编译期或运行期依赖。

```text
                        +---------------------------------------+
                        |               gift-cli                |
                        |  (bin: giftc — 统一 CLI / LSP / Ops)  |
                        +--+----+----+----+----+----+-----------+
                           |    |    |    |    |    |
          +----------------+    |    |    |    |    +------------------+
          v                     v    v    v    v                       v
+-------------------+  +--------+ +--+ +--+ +--+---------------+  +----+------------------+
| gift-v1-frontend  |  |gift-vm | |  | |  | |gift-runtime-     |  | 独立 TCB / Ops / Wasm |
| (前端/HIR/MIR/    |  |(字节码 | |  | |  | |ledger            |  | - gift-verifier (TCB) |
|  24图谱/Rust-0)   |  | 与燃料)| |  | |  | |(Belnap 账本状态机)|  | - gift-ops (Day-2 SRE)|
+----+---------+----+  +--------+ |  | |  | +------------------+  | - gift-client-wasm    |
     |         |                  |  | |  |                       +-----------------------+
     v         +--------->--------+  | |  +------> [gift-security]  (零外部依赖, 纯 std)
+----+----------------+              | +---------> [gift-numerics]  (零外部依赖, 纯 std)
| gift-kernel-checker |<-------------+-----------> [gift-codec]     (零外部依赖, 纯 std)
| (Wall 2 GFC1 v2 TCB)|
+---------------------+
```

### 2.2 11-Crate 职责矩阵与依赖边界

> 权威成员清单以根目录 [`Cargo.toml`](../../Cargo.toml) 与 [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json) 为准；历史兼容核已按 [`ADR-070`](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 正式退役，现役工作区收敛为下表所列 **11 个** Rust 2024 crate。

| # | Crate 名称 | Rust Edition | 外部依赖约束 | 核心架构职责 |
| :-: | :--- | :---: | :--- | :--- |
| 1 | `gift-kernel-checker` | `2024` | `serde`, `serde_json` | Wall 2 独立可信计算基（TCB）：验证 `GFC1 v2` `GfcProofDag` 证明 DAG，无条件拒绝 `GfcRule::TrustHole` |
| 2 | `gift-vm` | `2024` | `serde`, `serde_json` | 确定性寄存器字节码虚拟机：加权燃料计量（`wcf_upper`）、受检 `i128` 算术、`VmOutcome::{Halted, OutOfFuel, ArithmeticOverflow, PcOutOfBounds}` |
| 3 | `gift-codec` | `2024` | **零外部依赖（纯 `std`）** | 规范确定性 `GFCBOR1` 线协议编解码器、DoS 边界限流（`CodecLimits`）、永久墓碑（Tombstone）模式演化校验器 |
| 4 | `gift-numerics` | `2024` | **零外部依赖（纯 `std`）** | 精确十进制 `Decimal<S>`、复式记账守恒（`transfer_double_entry`）、位级全序 `TotalF64Bits` 与 $\mathbb{Z}^7$ SI 量纲代数 |
| 5 | `gift-security` | `2024` | **零外部依赖（纯 `std`）** | Mode 3 信息流控制（`check_ifc_tini`）、观测安全脱敏（`obs_safe_emit`）、多租户强制行级隔离（`eval_rls_plan`） |
| 6 | `gift-runtime-ledger` | `2024` | `serde`, `serde_json` | 分布式凭证账本：Belnap 四值态 `UnknownDisconnect(⊥)` 下严格禁止自动冲正（`ForbiddenAutoVoidOnUnknown`）与盲目补偿（`ForbiddenCtdOnUnknown`），仅允许只读探针收敛 |
| 7 | `gift-v1-frontend` | `2024` | `gift-kernel-checker`, `gift-vm`, `serde`, `serde_json` | 完整编译前端与分析中枢：词法/语法、类型/效应/MVS-2A 借用、Maranget 穷尽性、IFC、Zone C 门禁、6 阶段深度检查、Rust-0 零分配代码生成、6 轴 24 图谱引擎与 `GFTSPAN1`/`GFI1`/`GFC1` 线协议 |
| 8 | `gift-cli` | `2024` | 上述核心运行/编译 crate + `serde`/`serde_json` | 统一可执行文件 `giftc`：封装全套命令行子命令、可复现构建证明（`ops_repro.rs`）、生产优雅关停（`ShutdownCoordinator`）与 JSON-RPC 2.0 `lsp::server`（集成测试统一收口于 `crates/gift-cli/tests/integration/main.rs`） |
| 9 | `gift-verifier` | `2024` | `syn`, `sha2`, `blake3`（3 依赖极小 TCB） | 独立 Wall 2 源码与证书复核器，失效封闭地核验 Rust-0 产物与 `GFC1` 证明证书 |
| 10 | `gift-ops` | `2024` | 纯 Rust 运维控制面依赖 | Day-2 原子发布、Worktree CAS、隔离控制面探针（`/livez`、`/readyz`、`/metrics`）与 GDPR 合规 PITR 灾备原语 |
| 11 | `gift-client-wasm` | `2024` | `#![no_std]` 零环境权威客户端 | `SPEC-M6` `< 16 KiB` 共享 Wasm 校验器（`wasm32-unknown-unknown`、`GFCBOR1` 规范编码） |

### 2.3 确定性集合与禁止项规范

- 所有跨模块映射、图谱节点/边集合、依赖解析器与 LSP 文档存储 **MUST** 使用 `std::collections::BTreeMap` 与 `std::collections::BTreeSet`。
- 在编译前端与静态分析热路径中 **MUST NOT** 出现基于随机哈希种子的 `HashMap` / `HashSet` 遍历（违反时由 `unified_check_pipeline` 发射 `E-COL-NONDETERMINISTIC`）。
- 持续时间字面量 **MUST NOT** 使用模糊日历单位（如 `1d`），否则触发 `E-LIT-DURATION-NO-DAYS`。

---

## 3. 单主干类型化 HIR（Single-Spine Typed HIR / `SemanticProjectIR`）

### 3.1 架构原则：零平行前端、零正则漂移

传统工具链往往由独立脚本分别解析代码以生成文档、架构图、LSP 语义与目标代码，极易导致“文档与代码漂移”。Gift v1.0 强制实施 **Single-Spine Typed HIR（`SemanticProjectIR`）** 架构：所有下游消费者 **MUST** 共享同一条经过词法、语法、名称解析、类型/效应与区域标注的确定性中间表示主干。

```text
[.gift 源码 + gift.toml]
         |
         v
  (1) Lossless CST + TriviaMap (零-@ 扫描, 保留 // 与 /// 注释)
         |
         v
  (2) 统一解析与结构化提取 (Program / ExtractedProjectModel -> SemanticProjectIR)
         |
         +---> (3) 6-Pass 深度静态验证 (unified_check_pipeline)
         |        ├── Pass 1: syntax_and_zero_at
         |        ├── Pass 2: type_and_effect_containment (MGU, MVS-2A, IFC)
         |        ├── Pass 3: determinism_ban
         |        ├── Pass 4: zone_c_ffi_zero_contamination
         |        ├── Pass 5: stack_depth_and_unbounded_loop_guard (MAX=32 frames)
         |        └── Pass 6: exhaustiveness_and_conservation_spec (Maranget + spec)
         |
         +---> (4) 单主干多端投影（全部消费同一 SemanticProjectIR）
                  ├── [Backend A] gift-vm 字节码降级 (lower_main_to_vm)
                  ├── [Backend B] Rust-0 零分配/证明擦除代码生成 (lower_to_rust0 / perf_zero_alloc_codegen)
                  ├── [Backend C] 6 轴 24 图工程图谱投影 (graph_projector)
                  ├── [Backend D] API 文档生成 (doc_generator -> Markdown + HTML)
                  ├── [Backend E] 规范格式化 (formatter + TriviaMap)
                  └── [Backend F] JSON-RPC 2.0 LSP 语义服务 (lsp::server)
```

### 3.2 `SemanticProjectIR` 核心语义实体

`SemanticProjectIR`（在前端当前实现中由 `Program`、`CheckedProgram` 与 `ast_graph_extract::ExtractedProjectModel` 共同承载并向统一 HIR 演进）**MUST** 对每个工程单元维持以下规范字段：

| IR 实体层 | 关键结构与语义属性 | 强制不变量 |
| :--- | :--- | :--- |
| **Project / Workspace** | `project_name`、`workspace_members: Vec<String>`、`dependencies: BTreeMap<String, String>` | 依赖表按字典序稳定排序，与 `gift.lock` 根目录摘要一致 |
| **Module** | `path`、`module_name`、`imports`、`types`、`designs`、`functions` | 显式 4 级可见性格与无环跨包依赖 |
| **Type / Record / Enum** | `name`、`kind`、`fields_or_variants`、模式演化墓碑集 | 禁止重用已墓碑化字段标签；代数类型满足 Maranget 穷尽矩阵 |
| **Design State Machine** | `states`、`transitions: Vec<ExtractedTransition>`（含 `event`、`params`、`guard`、`mutated_states`）、`invariants`（`spec`/`must`/`forbid`/`conserves`） | 所有状态迁移受警卫与守恒不变量约束，并可直接进入实景 DST（`real_design_dst`） |
| **Function / Effect / Zone** | `generics`、`params`、`return_ty`、`effects`、`zone`（Zone A/B/C）、`calls`、`branches`、`loops`、`est_stack_bytes`、`est_fuel` | 静态栈深度 `<= 32` 帧（16 KiB 红线）；燃料上界可静态估测 |

---

## 4. 三区安全边界（3-Zone Security Boundary）

Gift v1.0 通过编译期强制执行的 **3-Zone 选择性控制模型**（定义于 `crates/gift-v1-frontend/src/zone_c_ffi_gate.rs` 的 `ExecutionZone` 枚举），在核心业务逻辑、分布式编排与外部宿主 FFI 之间建立不可逾越的物理与类型防火墙。

### 4.1 三区语义定义与能力矩阵

| 区域标识 | 枚举变体 | 模块归属 | 内存与运行约束 | FFI / `unsafe` 策略 | 确定性要求 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Zone A** | `ExecutionZone::ZoneACoreM0` | `core_m0` | `#![no_std]`、零堆分配、16 KiB 栈红线、双缓冲 `&mut StepScratch` | **严禁**任何 `extern` / `unsafe` / 裸指针 / 外部 I/O | 逐比特强确定性（位级可复现） |
| **Zone B** | `ExecutionZone::ZoneBDistM2` | `dist_m2` | 托管持久化 CPS（`PersistedCps`）、Saga/Belnap 凭证账本、代数效应处理器 | **严禁**直接调用 FFI 或 `unsafe`；所有外部效应须经类型化端口与幂等凭证 | 重放确定性（Replay-Deterministic，支持 DST 注入故障） |
| **Zone C** | `ExecutionZone::ZoneCFfiHost` | `app_host` (`HostAdapter`) | 宿主适配层：隔离第三方 Rust crate、OS/网络/数据库驱动、C ABI | **唯一允许**受控 `HostAdapterContract` 桥接的区域；表层 ABI 仍禁止暴露 `*const`/`*mut` 裸指针 | 边界收敛：所有外部输入标为 `TaintedIngress`，异常由 `catch_unwind` 截断 |

### 4.2 `HostAdapterContract` 与零污染定理（Zero-Contamination Theorem）

任何跨越 Zone C 边界的外部适配器 **MUST** 满足 `HostAdapterContract` 静态门禁：
1. **调用方隔离**：`caller_zone` **MUST** 为 `ZoneCFfiHost`。Zone A 或 Zone B 直接引用外部符号将立即触发 `DirectZoneAToFfi`（`E-ZON-FFI-IN-ZONE-A`）或 `DirectZoneBToFfi`（`E-ZON-FFI-IN-ZONE-B`）。
2. **入站污点净化（Ingress Taint Sanitization）**：凡携带 `TaintState::TaintedIngress` 的参数，合约 **MUST** 声明 `has_sanitizer == true`，否则触发 `UnsanitizedIngressTaint`（`E-TYP-UNTRUSTED-BYPASS`）。
3. **Panic 防火墙（Panic-Containment Boundary）**：适配器 **MUST** 声明 `panic_contained == true`（在边界处执行确定性 `catch_unwind` 并转换为类型化错误返回），禁止未受控 panic 穿透至 Zone A/B，否则触发 `UncontainedPanicBoundary`（`E-TCB-PANIC-UNCONTAINED`）。
4. **表层零裸指针与零 `unsafe`**：若 `uses_raw_ptr == true` 或表层签名出现 `*const`/`*mut`，触发 `RawPointerInSurfaceAbi`（`E-TYP-HOST-LEAK`）；表层源码出现 `unsafe` 块则触发 `ForbiddenUnsafeBlock`（`E-ZON-FORBIDDEN-UNSAFE`）。

### 4.3 Mode 3 信息流控制（IFC/TINI）与多租户 RLS

- **终止不敏感无干涉（TINI）**：`gift-security::check_ifc_tini` 在静态阶段拒绝任何从 `SecLevel::High` 向 `SecLevel::Low` 的显式或隐式赋值泄露（`SecurityError::ExplicitIfcLeak`）。
- **观测脱敏**：`obs_safe_emit(SecLevel::High, payload)` 恒返回 `None`；`SecretString` 在 `Debug`/`Display` 中恒输出 `[REDACTED]`，并在 `Drop` 时执行逐字节清零 + `black_box` + `compiler_fence(Ordering::SeqCst)`。
- **强制行级隔离（RLS）**：`eval_rls_plan(tenant_id, plan)` 在查询计划根部强制注入租户谓词，杜绝跨租户数据泄露。

---

## 5. 6 轴 24 图正交工程投影矩阵（6-Axis 24-Diagram Orthogonal Projection Matrix）

`giftc project` 通过 `crates/gift-v1-frontend/src/graph_projector.rs` 从单一 `SemanticProjectIR` 一次性确定性投影出 **6 大正交工程轴、共 24 张原生内联 `<svg>` 工程图** 及 **10 份工业标准交换文件**。

### 5.1 完整 6 轴 24 图规范矩阵

| 正交工程轴（Axis） | 生成模块 | 序号 | 规范图 ID（`id`） | 标准视图名称与工程语义 |
| :--- | :--- | :-: | :--- | :--- |
| **Axis 1: Architecture & Structure**（架构与结构，4 图） | `diagrams_arch_c4.rs` | 1 | `arch_c4_context_container` | C4 Context & Container Architecture Diagram（同步导出 `c4_workspace.dsl`） |
| | | 2 | `arch_module_dependency_dag` | Module & Package Dependency DAG（包与模块依赖无环图） |
| | | 3 | `arch_zone_security_topology` | Zone A/B/C Deployment & Security Boundary Topology（三区信任边界拓扑） |
| | | 4 | `arch_domain_type_hierarchy` | Domain Type & Record/Enum Class Hierarchy Diagram（领域类型与代数结构图） |
| **Axis 2: Behavior, Protocol & Concurrency**（行为、协议与并发，5 图） | `diagrams_behavior_flow.rs` | 5 | `uml_state_machine` | UML State Machine（`design` 状态机迁移与警卫图） |
| | | 6 | `sequence_diagram` | Sequence Diagram（跨角色/端口时序交互图，内置原生时序 SVG 渲染） |
| | | 7 | `control_flow_graph` | Control Flow Graph（函数分支/循环 CFG 控制流图） |
| | | 8 | `petri_net_model` | Petri Net Model（并发库所/变迁网，同步导出 `petri_net.pnml`） |
| | | 9 | `saga_outcome_recovery` | Saga 4-Way Outcome & Belnap Recovery Topology（含 `UnknownDisconnect(⊥)` 探针收敛） |
| **Axis 3: Data, Memory & Security**（数据、内存与安全，5 图） | `diagrams_data_security.rs` | 10 | `erd_schema_epoch` | ERD & Schema Evolution Epoch Diagram（实体关系与墓碑版本演化图） |
| | | 11 | `ifc_tini_stride` | IFC/TINI & STRIDE Threat Model Diagram（高低安全格信息流与威胁建模） |
| | | 12 | `mvs2a_borrow_lifetime` | MVS-2A Borrow & Ownership Lifetime Graph（可变值语义与单次租约生命周期） |
| | | 13 | `wall2_gfc1_proof_dag` | Wall 2 `GFC1` Proof Obligation DAG（形式化证明步骤与零 `TrustHole` 校验图） |
| | | 14 | `stack_redline_fuel_heatmap` | 16 KiB Stack Redline & Fuel Heatmap（静态栈帧与燃料预算热力图） |
| **Axis 4: Industrial MBSE & Automation**（工业 MBSE 与自动化，2 图） | `diagrams_industrial_ops.rs` | 15 | `sysml_v2_mbse` | SysML v2 Textual Model & Block/State Graph（同步导出 `sysml_v2_mbse.sysml`） |
| | | 16 | `plcopen_iec61131_sfc` | PLCopen XML (IEC 61131-3 SFC & ST)（同步导出 `plcopen_iec61131_sfc.xml`） |
| **Axis 5: Supply-Chain & Production Ops**（供应链与生产运维，2 图） | `diagrams_industrial_ops.rs` | 17 | `cyclonedx_slsa_sbom` | CycloneDX 1.5 SBOM & SLSA Provenance Dependency Graph（同步导出 `cyclonedx_slsa_sbom.cdx.json`） |
| | | 18 | `prod_observability_sigterm` | Production Observability, W3C TraceContext & SIGTERM Graceful-Drain Topology（同步导出 `prod_observability_sigterm.obs.json`） |
| **Axis 6: Enterprise Flows, Swimlanes & FTA**（经典企业工程视图，6 图） | `diagrams_enterprise_extra.rs` | 19 | `dfd_data_flow` | DFD Data Flow Diagram (Level 0/1)（数据流与信任边界穿越图） |
| | | 20 | `bpmn_swimlane` | BPMN 2.0 Cross-Role Swimlane / Activity Diagram（跨角色业务泳道图） |
| | | 21 | `call_graph` | Full Project Call Graph（全工程函数调用关系图） |
| | | 22 | `fault_tree_fta` | Fault Tree Analysis (FTA)（故障树与顶事件风险分解图） |
| | | 23 | `event_storming` | Event Storming Diagram（领域事件风暴：Command -> Aggregate -> Event） |
| | | 24 | `component_mesh` | Component & Service Mesh Interaction Topology（组件与服务网格交互拓扑） |

### 5.2 Wheel-First 渲染管线与 10 份标准导出物

- **双模确定性 SVG 渲染**：层次拓扑图优先调用系统 `PATH` 中的 Graphviz `dot -Tsvg`（`try_render_graphviz_svg`）；在离线或无 Graphviz 环境下自动无缝回退至内置 `#![forbid(unsafe_code)]` Sugiyama 层次渲染器（`svg_layout_engine::render_layered_svg`）。时序图与 16 KiB 栈热力图始终使用内置确定性引擎（`render_sequence_svg` / `render_bar_heatmap_svg`）。
- **零 `<script>` 安全 HTML 图集**：`engineering_graphs.html` **MUST NOT** 包含任何 `<script>` 标签或外链 CDN 资源，确保离线归档与安全审计环境零 XSS 风险。
- **10 份标准交付文件**：
  1. `engineering_graphs.html`（24 张内联 `<svg>` 全景图集）
  2. `engineering_graphs.mmd`（全量 Mermaid 源码集）
  3. `engineering_graphs.dot`（全量 Graphviz DOT 源码集）
  4. `engineering_graphs.json`（结构化节点/边/统计索引）
  5. `c4_workspace.dsl`（Structurizr C4 DSL）
  6. `petri_net.pnml`（ISO/IEC 15909 PNML）
  7. `sysml_v2_mbse.sysml`（OMG SysML v2 文本模型）
  8. `plcopen_iec61131_sfc.xml`（IEC 61131-3 PLCopen XML）
  9. `cyclonedx_slsa_sbom.cdx.json`（CycloneDX 1.5 SBOM + SLSA 溯源）
  10. `prod_observability_sigterm.obs.json`（W3C TraceContext + SIGTERM 排空拓扑）

---

## 6. 零分配与证明擦除 Rust-0 代码生成保障

由 `crates/gift-v1-frontend/src/perf_zero_alloc_codegen.rs` 与 `idiomatic_rust_optimizer.rs` 驱动，Gift v1.0 的 Zone A（`core_m0`）代码生成满足硬实时与高频金融撮合级吞吐要求。

### 6.1 高性能发布编译配置（`PerfProfileConfig::extreme_release()`）

生成的 `[profile.release]` 配置 **MUST** 默认锁定以下参数：

```toml
[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
strip = "symbols"
panic = "abort"
```

### 6.2 零堆分配热路径 ABI 与静态词法审计

1. **缓存行友好非装箱状态**：状态结构体使用 `#[repr(C)]`，数值字段降级为非装箱定点数 `i128`（严禁 `Box`/`Rc`/`Arc`/动态 trait 对象）。
2. **双缓冲原地步进签名**：核心状态机入口降级为 `#[inline(always)] pub fn step_in_place(&mut self, ev: Event, scratch: &mut StepScratch)`，复用调用方预分配的栈/静态 `StepScratch` 缓冲区，实现单步 **0 次堆分配（0 allocs/step）**。
3. **热路径禁词审计（`FORBIDDEN_HOT_PATH_TOKENS`）**：代码生成后静态审计器 **MUST** 验证所有 `#[inline(always)]` 热路径函数体绝对不包含以下 6 类分配/克隆原语：
   - `Box::new`、`Vec::new`、`String::from`、`.to_string()`、`.clone()`、`format!`
4. **静态栈红线**：`unified_check_pipeline` 与 `stack_bound.rs` 强制验证 Zone A 静态调用深度 `<= MAX_STATIC_STACK_FRAMES`（`32` 帧），且累计静态栈帧占用不超过 **16 KiB** 硬红线；无界循环（缺少 `max_iters` 或 `decreases` 度量）一律触发 `E-VER-TERMINATION-UNPROVEN`。

### 6.3 证明擦除（Proof Erasure）保证

所有 `spec` / `must` / `forbid` / `conserves` 规范断言与 Wall 2 `GFC1` 证明义务均在编译期由前端验证器与 `gift-kernel-checker` 静态核验完毕。在目标 Rust-0 产物的 `core_m0` 热路径中，已证明的逻辑凭证 **SHALL** 被完全擦除（Zero Runtime Proof Overhead），不产生任何运行期断言分支或证明结构内存占用。

---

## 7. 无损错误恢复 CST（Lossless Error-Recovering CST）

为同时满足确定性格式化器（`giftc fmt`）、文档提取器（`giftc doc`）、24 图谱提取器（`ast_graph_extract.rs`）与实时 IDE（`giftc lsp`）的严苛要求，前端实施无损源码表示与弹性错误恢复机制：

1. **旁路 `TriviaMap` 无损注释保真（`formatter.rs`）**：
   - 词法扫描器在剥离语义词元的同时，将所有 `//` 行注释、`///` 文档注释以及语义空行精确索引至旁路 `TriviaMap`（按 1-based 行号与附着锚点存储）。
   - 规范格式化重建源码时，`TriviaMap` 将注释无损回贴至原锚点位置，保证 `fmt(fmt(src)) == fmt(src)` 幂等性且零注释丢失。
2. **弹性错误恢复与局部解析**：
   - `ast_graph_extract.rs` 的递归下降提取器与 `lsp::server`（`crates/gift-cli/src/lsp/server.rs`）对不完整或含语法错误的在编源码（Partial Syntax）**MUST NOT** 发生 panic；在遇到局部语法残缺时通过同步点（`;`、`}`、顶级关键字 `module`/`type`/`design`/`fn`）继续恢复解析，保证单文件编辑期间 LSP 诊断、悬停提示与局部图谱投影持续可用。
3. **零 `@` 词法防火墙**：
   - 词法层在屏蔽字符串字面量与注释后全局扫描 `@` 字符，第一时间定位精确行列并报告 `E-SYN-NO-AT-ATTR`，防止非规范属性语法污染 CST。

---

## 8. Salsa 增量查询与 `GFI1` 四哈希早停（Early Cutoff）

为支撑百万行级 Monorepo（1M-LOC）与亚 50ms 本地增量反馈，Gift v1.0 将 Salsa 风格的查询依赖图与跨包二进制接口契约 `GFI1`（`.gift_iface`）深度耦合。

### 8.1 `GFI1` 四哈希接口元组与二进制线格式

定义于 `crates/gift-v1-frontend/src/wire_contracts.rs`（`GFI1_MAGIC = b"GFI1"`, `GFI1_VERSION = 1`）：

```text
+------------+--------------+--------------+----------------+------------+------------+---------------+--------------+---------------+
| magic (4B) | version (2B) | name_len(4B) | name_utf8 (NB) | ast_hash   | sig_hash   | effect_hash   | proof_hash   | fnv1a64 (8B)  |
|  "GFI1"    |   u16 LE=1   |   u32 LE     |   UTF-8 bytes  |  u64 LE    |  u64 LE    |    u64 LE     |   u64 LE     |   u64 LE      |
+------------+--------------+--------------+----------------+------------+------------+---------------+--------------+---------------+
```

- **`ast_hash`**：模块完整抽象语法树（含函数体实现）的规范哈希。
- **`sig_hash`**：导出类型、结构体/枚举布局与函数签名的规范哈希。
- **`effect_hash`**：导出函数效应行（Effect Row）与区域（Zone A/B/C）标注的规范哈希。
- **`proof_hash`**：模块导出不变量与 Wall 2 `GFC1` 证明承诺的规范哈希。
- **完整性校验**：尾部 `fnv1a64` 覆盖自字节 `0` 至 `proof_hash` 结束的全部载荷；解包时任何字节篡改、截断或尾部冗余字节均返回 `WireError::{BadMagic, UnsupportedVersion, TruncatedPayload, ChecksumMismatch}`。

### 8.2 早停判定谓词（Early Cutoff Predicate）与 Salsa 耐久度分层

当上游模块源码发生修改并重新生成 `GiftInterfaceTuple` 后，增量调度器执行严格早停判定：

```rust
pub fn can_early_cutoff(old: &GiftInterfaceTuple, new: &GiftInterfaceTuple) -> bool {
    old.sig_hash == new.sig_hash
        && old.effect_hash == new.effect_hash
        && old.proof_hash == new.proof_hash
}
```

- **早停生效条件**：若仅修改了函数内部实现（导致 `ast_hash` 变化），但 `sig_hash`、`effect_hash` 与 `proof_hash` 三者全部相等，则 `can_early_cutoff` 返回 `true`，所有下游依赖模块 **SHALL** 直接复用缓存的类型检查、Wall 2 证明与 Rust-0 代码生成结果，彻底截断级联重编译。
- **耐久度与 `ModuleSlot` 间接层**：标准库与离线 sysroot 归入 `High` 耐久度层，活跃编辑源码归入 `Low` 耐久度层；跨文件引用通过 `ModuleSlot` 间接句柄解耦，避免单文件文本变更导致全图缓存失效。

---

## 9. 双向 `GFTSPAN1` <-> `GFC1` 全链路可追溯性（Bidirectional Traceability）

Gift v1.0 通过统一的二进制跨箱线协议（`wire_contracts.rs`），将“表层 `.gift` 源码字节跨度”、“编译期/运行期诊断”与“Wall 2 数学证明凭证”绑定为不可篡改的双向追溯闭环。

### 9.1 `GFTSPAN1` 源码跨度表（`target/gift_spans.bin`）

- **魔数与版本**：`GFTSPAN1_MAGIC = b"GFTSPAN1"`（8B），`GFTSPAN1_VERSION = 1`（`u16 LE`）。
- **固定记录布局（`GFTSPAN1_RECORD_SIZE = 20` 字节/条）**：

```text
+-------------+--------------+------------+---------------------------------------------------+---------------+
| magic (8B)  | version (2B) | count (4B) | entries: count * 20B SpanRecord                   | fnv1a64 (8B)  |
| "GFTSPAN1"  |   u16 LE=1   |  u32 LE    | [file_id|start_byte|end_byte|line|col] (5x u32 LE)|   u64 LE      |
+-------------+--------------+------------+---------------------------------------------------+---------------+
```

### 9.2 `GFC1` 证明信封与 Wall 2 `GFC1 v2` 证明核验

- **二进制信封（`wire_contracts.rs`）**：`GFC1_MAGIC = b"GFC1"`（4B）`|| version (u16 LE=1) || payload_len (u32 LE) || payload || digest (fnv1a64 u64 LE)`。
- **Wall 2 独立核验（`gift-kernel-checker`）**：解析 `GFC1_V2_MAGIC` 标识的 `GfcProofDag`（包含 `premises`、`steps` 与 `target`），按拓扑顺序独立核验每步推理规则（如 `Assume`、`Trans` 等）；若任何步骤出现 `GfcRule::TrustHole`，核验器 **MUST** 立即拒绝并返回 `GfcVerifyError::ForbiddenTrustHole { step_idx }`。

### 9.3 双向追溯映射闭环

| 追溯方向 | 起点 | 桥接介质 | 终点与工程用途 |
| :--- | :--- | :--- | :--- |
| **正向追溯（Source -> Proof & Artifact）** | `.gift` 源码 AST 节点 / `spec conserves` 声明 | `SpanRecord` 索引（`file_id`, `start_byte..end_byte`, `line`, `col`）写入 `GFTSPAN1` | 绑定至 `GFI1.proof_hash`、生成的 Rust-0 符号、SARIF 2.1.0 规则位置及 `GFC1` 证明步骤 |
| **反向追溯（Proof / Runtime Failure -> Source）** | Wall 2 `GfcVerifyError`、SARIF 告警、`gift-vm` 运行期错误或 LSP 诊断 | 通过 `span_id` 查表 `target/gift_spans.bin`（`decode_gftspan1` 校验 `fnv1a64` 后 O(1) 索引） | 精确还原至原始 `.gift` 文件路径与行列范围，驱动 IDE 跳转、自动化修复提示（`fix_hint`）与审计取证 |

---

## 10. 合规性验证与门禁清单

任何提交至 `Gift 单仓` 的架构变更 **MUST** 通过以下工程门禁：

1. **安全红线门禁**：全工作区现役 Rust crate 零 `unsafe`（`#![forbid(unsafe_code)]`），`giftc doctor` 返回 `overall_healthy: true`（7/7 核心自检全绿），`giftc docs-sync --verify-ssot .` 返回 `IN_SYNC` 且 `broken_active_links == 0`。
2. **深度静态门禁**：目标工程通过 `giftc check <file.gift> --deep --sarif`，6 阶段检查零错误。
3. **证明无洞门禁**：所有交付 `GFC1` 证明包通过 `giftc verify <proof.gfc1.json>`，零 `TrustHole`。
4. **图谱与构建可复现门禁**：`giftc project` 完整产出 24 张原生 `<svg>` 与 10 份标准导出物，`giftc repro` 产出的构建摘要在相同 `--epoch` 下逐字节一致。

---

## 11. 形式化语言理论基石（Rank-1 vs. System F vs. LL(1)+Pratt）

- **Rank-1 多态（`GIFT-REQ-TYP-01`）**：全称量词 `∀` 仅允许出现在函数最外层签名。一阶合一（Robinson MGU + 路径压缩）为 $O(N \alpha(N))$；完整 Rank-1 `let`-多态最坏情况为 **DEXPTIME-complete**（Mairson 1990），工程上通过 DAG 共享与实例化深度预算（`E-TYP-INST-LIMIT`）有界化。
- **为何拒绝 System F（Rank-N）无标注推导**：Wells (1999) 已证明完整 System F 的无标注类型推导**严格不可判定**。Gift 用原语 3（`port`/`bind` 静态单态化证据传递）替代高阶多态，同时保持零标注与零虚表。
- **单一 `{ ... }` LL(1) + 14 级 Pratt 解析（`GIFT-REQ-SYN-01`）**：外层 $\le 44$ 条产生式严格 LL(1)（Lean 4 `Gift14_Complete44LL1Grammar` 实证 `ll1ConflictCount = 0`），统一使用单一显式 `{ ... }` 块定界（`ADR-063`–`ADR-066` 已退役 `:` 缩进块）；表达式内核采用 14 级 `(lbp, rbp)` Pratt 解析，链式不等式 `0 < x <= n` 单次求值去糖。

---

## 12. 完整闭环工程系统全表：26 算法（`ALG-01..26`）× 4 原创发明 × 10 外部契约 × 8 诚实边界

> 严格标注证据准入层级：**`[Tier-A]`** = 已在 `crates/` 实装并通过真机门禁；**`[Tier-B]`** = 规范与路径已定稿、待下一波次并入主干。

| 编号 | 算法 / 发明 | 层级 | 精确理论界 / SOTA 对标 | 覆盖需求 & 证明层级 |
| :--- | :--- | :---: | :--- | :--- |
| **`ALG-01`** | UTF-8 Stream-Safe NFC ($K \le 30$) + 零 Bidi 词法器（`INV-01`） | `[Tier-A]` | $\Theta(N)$ 下界；ASCII 快路径 | `GIFT-REQ-LEX-01` · **P1** (`Gift14`) |
| **`ALG-02`** | 单一 `{ ... }` 块 LL(1)+Pratt + Rowan 容错 CST（`INV-01`） | `[Tier-A/B]` | $\Theta(N)$ 批处理（`error_recovering_cst` 待与 `omega_elaborator` 合一） | `GIFT-REQ-SYN-01` · **P1** (`Gift14`) |
| **`ALG-03`** | 带 `flat_width` 记忆化的 Wadler-Lindig 规范 `{ ... }` 格式化器 | `[Tier-A]` | $O(N)$ 均摊（Bernardy 2017 为全局非贪心 SOTA） | `GIFT-REQ-SYN-02` · **P3** (100/300 例幂等) |
| **`ALG-04`** | Tarjan SCC + 字典序 Kahn 模块链接器 | `[Tier-A]` | $O(V \log V + E)$（字典序排序下界） | `GIFT-REQ-SYN-03` · **P3** (`Gift12/19`) |
| **`ALG-05`** | DK 双向推导 + Rank-1 HM MGU + 强制边界契约 | `[Tier-A]` | 合一 $O(N\alpha(N))$；HM DEXPTIME-complete（受实例化预算约束） | `GIFT-REQ-TYP-01` · **P1** (`Gift32/49`) |
| **`ALG-06`** | DAG 共享 Maranget 决策树 + `when` 回溯守卫 | `[Tier-A]` | 最优树 NP-complete；DAG 合并抑制 $\Omega(2^m)$ 膨胀 | `GIFT-REQ-TYP-02` · **P1** (`Gift28`) |
| **`ALG-07`** | 按需布局感知单态化 + 多态递归静态拒止 | `[Tier-A]` | 调用图 $O(V+E)$ 拒止 `E-TYP-POLY-RECURSION` + 实例化上限 | `GIFT-REQ-TYP-03` · **P3** (`Gift16/30`) |
| **`ALG-08`** | 模板多面体（`keep` 种子）$\otimes$ Karr 仿射 $\otimes$ Octagon DBM（`INV-02`） | `[Tier-A/B]` | $O(V^3)$–$O(V^{3.5})$ 多项式可解（解决 3+ 变量守恒律退化） | `GIFT-REQ-VER-01` · **P1** (`Gift49`) |
| **`ALG-09`** | Flanagan-Saxe 线性规模 VC + 分层 SMT + Wall 2 `GFC1 v2` 极小核 | `[Tier-A]` | $O(N)$ VC 消除 WP 指数爆炸；Wall 2 `{syn, sha2}` 零 `0xFF` | `GIFT-REQ-VER-02` · **P1/P2** (`Gift02/37..41/49`) |
| **`ALG-10`** | 阿贝尔群 $\mathbb{Z}^k$ `unit` 量纲统一与零开销擦除 | `[Tier-A]` | $O(N \cdot U \cdot \alpha(N))$（Kennedy 理论最优） | `GIFT-REQ-TYP-04` · **P1** (`Gift08/35`) |
| **`ALG-11`** | Unsat-Core → QuickXplain + 有界 MARCO MUS 切片 | `[Tier-A]` | QuickXplain $O(k \log(m/k))$ 单核快路径 + 零内部语法泄露 | `GIFT-REQ-VER-03` · **P1** (`Gift31/43..45`) |
| **`ALG-12`** | 证明携带型因果 e-graph 饱和重写与溢出擦除（`INV-03`） | `[Tier-A/B]` | 受限预算饱和 + `GFC1` 擦除证书（`mir_ssa` 待升级 `egglog`） | `GIFT-REQ-MEM-01` · **P2** (翻译验证) |
| **`ALG-13`** | MVS-2A 借用（严格分离 Perceus）+ 降序零填充 `#[repr(C)]` + AoS→SoA（`INV-02`） | `[Tier-A]` | $2^k$ 对齐全局最小填充；真机 `rustc -O3` 实测省 75%–93.75% 内存 | `GIFT-REQ-MEM-02` · **P1/P2** (`Gift03/36/48`) |
| **`ALG-14`** | 静态栈 DAG 最长路（`<= 16 KiB`）+ `gift-vm` `wcf_upper` | `[Tier-A]` | $O(V+E)$ 静态红线守卫 | `GIFT-REQ-MEM-03` · **P3** (`Gift23/26/36`) |
| **`ALG-15`** | Koka 静态单态化证据传递 + Mode 3 IFC + Zone C `catch_unwind`（`INV-04`） | `[Tier-A]` | 零 `dyn`、纯函数零证据开销 | `GIFT-REQ-BND-01` · **P1** (`Gift04/07/19..21/49`) |
| **`ALG-16`** | 结构化并发 + 零染色 `PersistedCps<S>` + 4 态恢复格（`INV-04`） | `[Tier-A/B]` | `StaleView` 衰减 + `UnknownDisconnect(⊥)` 禁自动冲正 | `GIFT-REQ-BND-02` · **P1** (`Gift05/06/17/33/34/42`) |
| **`ALG-17`** | Salsa 2022 需求增量图 + `GFI1` 4-Hash 早停 + `GFTSPAN1` | `[Tier-A]` | 体修改零下游重编；`docs-sync` 24 SVG 投影 | `GIFT-REQ-INC-01/OPS-01` · **P3** (`Gift15/18`) |
| **`ALG-18`** | Lean 4.36.0 元证明 + SplitMix64 三路差分模糊测试 | `[Tier-A]` | 50 桥接定理 + 46/48 核心模块 + 500–2,000 例差分 | `GIFT-REQ-OPS-02` · **P1/P2/P3** (`Gift14/48/49`) |
| **`ALG-19`** | ABI 布局钉死与跨区 FFI 封送校验器（禁用重排） | `[Tier-B]` | 配套 `DEL-01`（SysV/Win64/AAPCS64/WIT Canonical ABI） | `GIFT-REQ-SYS-01` · **P1** (`Gift20`) |
| **`ALG-20`** | `GFTSPAN1` → DWARF/PDB 调试投影与运行时符号化 | `[Tier-B]` | 配套 `DEL-02`；受 `HB-06`（`-O3` 擦除变量不可逆）约束 | `GIFT-REQ-SYS-01` · **P3** |
| **`ALG-21`** | 能力有界 PubGrub 依赖解析 + Merkle `gift.lock v2` | `[Tier-B]` | 配套 `DEL-03`（Sigstore/TUF + `cargo-vet`/`cargo-deny`） | `GIFT-REQ-SYS-01` · **P1/P3** (`Gift35`) |
| **`ALG-22`** | Zone B/C 可失败分配（`try_reserve`）与 `MemoryBudget` | `[Tier-B]` | 配套 `DEL-04`（cgroups v2）；受 `HB-01` 约束 | `GIFT-REQ-SYS-01` · **P3** |
| **`ALG-23`** | VWB `SchemaLens` + `#N: _` 墓碑单调演化校验 | `[Tier-A/B]` | 已有 `gift-codec`/`epoch_migration_4d`，待全链路接入 | `GIFT-REQ-SYS-02` · **P1** (`Gift33`) |
| **`ALG-24`** | IFC 安全零分配结构化遥测与 CPS `traceparent` 透传 | `[Tier-B]` | 配套 `DEL-06`（OTLP / `tracing` / Prometheus） | `GIFT-REQ-SYS-02` · **P1** (`Gift35`) |
| **`ALG-25`** | Wall 2 内核自举与 3 路 DDC 自举门禁 | `[Tier-B]` | 配套 `DEL-07`（`mrustc`/`rustc`/`gccrs`）；受 `HB-04` 约束 | `GIFT-REQ-SYS-02` · **P2/P3** |
| **`ALG-26`** | 确定性 `GFTREC01`/`GSP2` WAL 回放与彩虹纪元热切换排空 | `[Tier-B]` | 配套 `DEL-09`（Raft/PITR/systemd）；受 `HB-05` 约束 | `GIFT-REQ-SYS-02` · **P1/P3** (`Gift42`) |

- **10 项显式委派外部生态契约（`DEL-01..DEL-10`）**：`DEL-01` 底层寄存器与调用约定（`rustc`/LLVM/WIT）、`DEL-02` DWARF/PDB 编码、`DEL-03` Sigstore/TUF+`cargo-vet`、`DEL-04` OS cgroups v2、`DEL-05` 版本锁定 `ICU4X` + `jiff` TZDB（受 `HB-07` 约束）、`DEL-06` OTLP/Prometheus、`DEL-07` 宿主 Rust 自举链、`DEL-08` LLVM/`lld`/Zig-CC 交叉链接与 `TargetDataLayout`、`DEL-09` 持久存储与编排、`DEL-10` Zone C 原子指令与 `BINSEC/Rel` 恒定时间审计（受 `HB-08` 约束）。
- **8 项诚实边界（`HB-01..HB-08`）**与 **3 层证明分层（Tier P1/P2/P3）** 详见 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)。

---

## 13. 设计不足与证明受限时的 4 层优雅降级闭环

1. **Tier 1（$<5	ext{ms}$ 进程内求解）**：Template Polyhedra $\otimes$ Karr $\otimes$ Octagon + `QF_IDL` 处理常见守恒与溢出证明，通过则自动擦除 `checked_*` 并产出 `GFC1 v2` 证书。
2. **Tier 2（有界外部 SMT）**：超界线性/复杂布尔义务交由受确定性资源预算（`ResourceLimit`）约束的外部 SMT 池，**仍只向 Wall 2 提交 `GFC1 v2` 证书**（绝不信任求解器本身）。
3. **Tier 3（`Unknown` / `ResourceLimit` / 证明失败时的诚实分流）**：
   - **反例或冲突**：QuickXplain + MARCO MUS 精准切片并通过双向 Span 表映射回唯一用户源码行列号，附具体反例见证与 `MachineApplicable` 修复建议（零 `.rs` 泄露）。
   - **Zone A（硬实时/核心账本）**：快速失败拒绝（`E-VER-NONLINEAR-UNPROVED`），要求显式守卫、`round`/`sat_mul` 或标明 `decide "..."`（`--strict` 发布禁令）。
   - **Zone B（分布式业务工作流）**：不插入静默 Panic，保留 `checked_*` 并自动将 `! Overflow`/`! DivByZero` 提升至隐式 ACI 错误并集或 `Ok/Fail/Cancel/Halt` 恢复格处理。
4. **可信边界诚实声明**：明确区分**模型证明**（Lean 4.36.0 验证抽象语义与核心定理）与**物理二进制**（经由 `rustc -O3` + 3 路 DDC 差分与 `BINSEC/Rel` 缓释，不声称消除编译器下游 C++ TCB）。
