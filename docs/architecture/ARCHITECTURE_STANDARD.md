# Gift 统一架构工程规范（v2.0 · ISO/IEC/IEEE 42010 工程蓝图）（ARCHITECTURE STANDARD）

- **文档标识**：`GIFT-STD-ARCH-42010-2026` · **Version `v2.0`**
- **信息架构定位**：正交四层信息架构中的**工程实现蓝图（`docs/architecture/`）** —— 唯一规范 Rust 2024 工作区 Crate 边界、单主干 `SemanticProjectIR` 数据流、3-Zone 安全边界与 `EB-2` 混合自举分区切分、线协议（`GFI1`/`GFTSPAN2`/`GFC1 v2`）与构建/验证门禁；语言表层词表、证明矩阵与动态指标均通过 SSOT 链接委托至各自唯一真源。
- **SSOT 权威交叉索引**：
  - **语言宪法、冻结数值与 P-1 零重载 22 词拐点（`ADR-072`）**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)
  - **边缘边界锁定、字典序帕累托理论与 `EB-2` 混合自举分区（`ADR-073`）**：[`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)
  - **16 格证明矩阵（`G-01`–`G-20`）、30 门理论（`T-01`–`T-30`）与 Token 经济学**：[`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md)
  - **实时指标与仓库验证快照**：[`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)
  - **单主干编译器实现规范、v0.1 纵向单主干核对清单、ADR 谱系与需求追溯**：[`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) · [`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md) · [`ADR_LINEAGE_MASTER.md`](../adr/ADR_LINEAGE_MASTER.md) · [`REQUIREMENTS_TRACEABILITY_MATRIX.md`](../governance/REQUIREMENTS_TRACEABILITY_MATRIX.md)
  - **诚实边界、九条人类意图红线与 Rust-0 三级机械化分诊/范式分类**：[`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) · [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) · [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md)
- **遵循标准**：ISO/IEC/IEEE 42010:2022（系统与软件工程——架构描述）、RFC 2119 / RFC 8174（规范性关键词）
- **适用范围**：Pure Unified Gift **11-Crate** Rust 2024 编译器、静态分析器、确定性虚拟机、Wall 2 证明核验器、纯 Rust 控制面与工程图谱投影工具链（与根目录 [`Cargo.toml`](../../Cargo.toml) 完全对齐）
- **安全基线**：全工作区强制 `#![forbid(unsafe_code)]`、零 `HashMap`/`HashSet`（严格 `BTreeMap`/`BTreeSet` 确定性集合）、零编译期 AI 依赖

---

## 1. 规范性约定与 ISO/IEC/IEEE 42010 架构描述元数据

### 1.1 RFC 2119 / RFC 8174 关键词约定

本文档中的大写关键词 **MUST**、**MUST NOT**、**REQUIRED**、**SHALL**、**SHALL NOT**、**SHOULD**、**SHOULD NOT**、**RECOMMENDED**、**MAY** 和 **OPTIONAL** 均按 RFC 2119 与 RFC 8174 解释。

### 1.2 利益相关方、关注点与架构视点（ISO/IEC/IEEE 42010）

| 利益相关方（Stakeholder） | 核心架构关注点（Concerns） | 对应架构视点（Viewpoint） | 权威产出物 |
| :--- | :--- | :--- | :--- |
| **语言与编译器工程师** | 模块无环性、单主干语义一致性、增量编译早停、语法错误恢复、混合自举分区边界 | 工作区 DAG 视点、Single-Spine HIR 视点、Salsa/`GFI1` 增量视点、`EB-2` 自举分区视点 | `Cargo.toml`、`SemanticProjectIR`、`wire_contracts.rs` |
| **形式化验证与安全审计员** | 零 `unsafe` TCB、3-Zone 物理隔离、IFC/TINI 无干涉、Wall 2 证明无洞 | 3-Zone 安全边界视点、Wall 2 `GFC1` 追溯视点 | `gift-kernel-checker`、`gift-security`、`zone_c_ffi_gate.rs` |
| **高性能系统与底层架构师** | 热路径零堆分配、证明擦除、目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`）、确定性燃料上界 | Rust-0 零分配代码生成视点、资源界限视点 | `perf_zero_alloc_codegen.rs`、`stack_bound.rs` |
| **企业架构与工业 MBSE 团队** | 多视角图谱零漂移、C4/UML/SysML v2/IEC 61131-3/SBOM 同步 | 6 轴 24 图正交投影矩阵视点 | `graph_projector.rs`、`engineering_manifest.json` |
| **SRE 与 DevSecOps 团队** | 可复现构建证明、SARIF 2.1.0 门禁、SIGTERM 优雅排空、离线锁文件 | 供应链与生产运维视点 | `ops_repro.rs`、`workspace_manifest.rs` |

### 1.3 宪法封闭边界与表层语法 SSOT 对齐

- **核心封闭边界（Core Closure Lock）**：M0 五项不可约控制原语、五项排除公理（`A1`–`A5`）、六项不可约规则（`R1`–`R6`）及统一四级证据格（`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`）的唯一规范真源为 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) 与机器可读清单 [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json)（`schema: "gift.core-closure-lock/1"`），本文档不复写宪法细则。
- **表层语法对齐（P-1 零重载 22 词拐点 · `ADR-072`）**：编译器前端严格对齐 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 确立的 **P-1 零重载 22 词拐点**（P-1 Zero-Overload 22-Keyword knee），实施单一 `{ ... }` 块定界、严格 `LValue` 状态跃迁（`<-`/`+=`/`-=`）、零 `@`/`;`/`/*` 词法禁令（任何位于字符串/注释之外的 `@` 词元 **MUST** 触发 `E-SYN-NO-AT-ATTR`）与 0 冲突 LL(1) + Pratt 解析；完整词表与文法产生式以 [`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md) 及 [`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md) 为唯一权威。
- **边缘边界与自举分区对齐（`EB-2` · `ADR-073`）**：编译器自身的混合自举三区切分遵循 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 所锁定的 `EB-2` 边界约束（详见 **§4.4**），其 v0.1 阶段纵向落地核对项由 [`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md) 统一维护。

### 1.4 纯意图目标函数原则与 11 项可派生机械税编译器综合映射（Pure-Intent Objective Function Principle）

Gift 编译器与前端架构 **MUST** 遵循 **纯意图目标函数原则（Pure-Intent Objective Function Principle）**：

> **一切机器可推导要求全部升格为编译器目标函数 $\operatorname{lex-min}(V_1 = 0,\ \mathbf{J}_2)$，表层仅保留不可约纯意图与对外 `port` 边界。**

依据 [`Gift68_TargetDerivedSyntaxQuotient.lean`](../../proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean) 的全称观测商完备定理（`eliminable_iff_in_kernel`、`quotientFactor_bijective`、`strict_dominance_of_zero_tax_quotient`、`universal_target_derived_syntax_optimality`）及方法论展开 [`PL_HISTORICAL_ARCHAEOLOGY_AND_SELECTIVE_CONTROL.md`](../guides/PL_HISTORICAL_ARCHAEOLOGY_AND_SELECTIVE_CONTROL.md) **§2.4**，编译器 **SHALL** 将 `Gift68` 形式化的全部 **11 项零条件熵可派生机械税**（`DerivableTax`，含 `omittedInferableTypeAnnot` 与 `implicitOutcomeWrapper`）从人类语法彻底升格为单主干 `SemanticProjectIR` 至三区 Rust 2024 代码生成与 Wall 2 验证的自动综合目标，仅在对外 `port` 边界与 6 维不可约 `SelectiveControlCoord` 上要求人类显式声明：

| # | 表层消除的机械税 | `Gift68` 锚点 / 零熵依据 | 编译器综合目标（`V1 = 0` 硬约束 → `J2` 优化目标） | 单主干落点与对外 `port` 边界契约 |
| :-: | :--- | :--- | :--- | :--- |
| 1 | `lifetime`（`'a` 生命周期标注） | `DerivableTax.lifetime` | `V1=0` 零悬垂引用；`J2` 零手写生命周期注解 | `Pass 2` MVS-2A 区域分析；仅保留作用域与 `port` 边界 |
| 2 | `borrowMode`（`&`/`&mut`/`move`） | `DerivableTax.borrowMode` | `V1=0` 零可变别名冲突；`J2` 原地复用与最小拷贝 | `Pass 2` MVS-2A + Rust-0 降级；表层以 `=` / `<-` 区分 |
| 3 | `asyncColor`（`async`/`await`/`Pin`） | `DerivableTax.asyncColor` | `V1=0` 重放确定性；`J2` 零红蓝函数染色 | `Pass 2` 效应行 + Zone B `PersistedCps`；表层仅声明 `! Effect` |
| 4 | `turbofish`（`::<T>` 实参） | `DerivableTax.turbofish` | `V1=0` 0 冲突 LL(1)；`J2` 零冗余泛型实参 | 双向 Rank-1 HM + 按需单态化；表层保持线性泛型 |
| 5 | `autoTraitBound`（自动特征约束） | `DerivableTax.autoTraitBound` | `V1=0` 一致性无重叠；`J2` 零样板特征束 | `SemanticProjectIR` 结构综合；表层仅写领域结构 |
| 6 | `bitwidthPack`（手写位宽与填充） | `DerivableTax.bitwidthPack` | `V1=0` 零溢出 UB；`J2` 降序对齐零填充与最小位宽 | `Karr ⊗ Octagon ⊗ Interval` + `Rust-0` `#[repr(C)]` 布局 |
| 7 | `stackFraming`（栈帧与缓冲管理） | `DerivableTax.stackFraming` | `V1=0` 目标派生静态栈界；`J2` Zone A `0 allocs/step` | `Pass 5` `stack_bound.rs` + 双缓冲 `&mut StepScratch` |
| 8 | `wireTagNumber`（线协议编号样板） | `DerivableTax.wireTagNumber` | `V1=0` 墓碑演化兼容；`J2` 零手写编解码样板 | `gift-codec` 确定性 `GFCBOR1` 综合；`port` 保留墓碑 |
| 9 | `proofPlumbing`（证明与断言脚手架） | `DerivableTax.proofPlumbing` | `V1=0` Wall 2 零 `TrustHole`；`J2` 证明擦除零运行开销 | Tier-1/Tier-2 VCGen + `GFC1 v2`；表层仅写 `always`/`keep`/`never` |
| 10 | `omittedInferableTypeAnnot`（可推导内部 `: Type`/`: Int` 标注） | `DerivableTax.omittedInferableTypeAnnot` | `V1=0` 静态类型健全；`J2` 内部 `Param`/`Field`/`TypeFieldDecl` 零冗余标注 | 双向 HM 推导 + `GFI1.sig_hash`；**MUST** 在外部 `port` FFI 边界显式标注领域类型 |
| 11 | `implicitOutcomeWrapper`（冗余 `Outcome`/`Ok(...)` 包装） | `DerivableTax.implicitOutcomeWrapper` | `V1=0` Belnap/Saga 四态恢复完备；`J2` 纯内部流零机械包装税 | 自动错误并集提升与 `?` 传播；**SHALL** 在外部 `port`/`within` 边界统一收敛为四态 `Outcome<T, E>` |

> **对偶边界委托（不复写）**：上表 11 项 `DerivableTax` 界定编译器**必须机械化**的零熵机械税域；其对偶补集——编译器**严禁静默机械化**的**九条人类意图红线（`HIR-01`–`HIR-09`）**及 **Rust-0 三级机械化分诊与范式/设计模式/架构风格三分类**——分别唯一归属 [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) `§6` 与 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) `§2.4`–`§2.5`。

---

## 2. 11-Crate `#![forbid(unsafe_code)]` Rust 2024 工作区 DAG

### 2.1 工作区拓扑与严格无环依赖图

工作区根目录 [`Cargo.toml`](../../Cargo.toml)（`resolver = "2"`）包含严格无环的 **11 个** Rust 2024 crate。所有现役非 Wasm/非冻结 crate **MUST** 在根模块声明 `#![forbid(unsafe_code)]`，且严禁对任何 TypeScript/Bun 遗留宿主产生编译期或运行期依赖。实时 Crate 与测试指标以 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 为准。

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
| 2 | `gift-vm` | `2024` | `serde`, `serde_json` | 确定性寄存器字节码虚拟机（**严格非生产热路径**，仅承担 3 项限定职责：亚 50ms 开发/热重载沙盒、差分编译器预言机、确定性 DST/`GFTREC01` 重放；详见 §4.5）：加权燃料计量（`wcf_upper`）、受检 `i128` 算术、`VmOutcome::{Halted, OutOfFuel, ArithmeticOverflow, PcOutOfBounds}` |
| 3 | `gift-codec` | `2024` | **零外部依赖（纯 `std`）** | 规范确定性 `GFCBOR1` 线协议编解码器、DoS 边界限流（`CodecLimits`）、永久墓碑（Tombstone）模式演化校验器 |
| 4 | `gift-numerics` | `2024` | **零外部依赖（纯 `std`）** | 精确十进制 `Decimal<S>`、复式记账守恒（`transfer_double_entry`）、位级全序 `TotalF64Bits` 与 $\mathbb{Z}^7$ SI 量纲代数 |
| 5 | `gift-security` | `2024` | **零外部依赖（纯 `std`）** | Mode 3 信息流控制（`check_ifc_tini`）、观测安全脱敏（`obs_safe_emit`）、多租户强制行级隔离（`eval_rls_plan`） |
| 6 | `gift-runtime-ledger` | `2024` | `serde`, `serde_json` | 分布式凭证账本：Belnap 四值态 `UnknownDisconnect(⊥)` 下严格禁止自动冲正（`ForbiddenAutoVoidOnUnknown`）与盲目补偿（`ForbiddenCtdOnUnknown`），仅允许只读探针收敛 |
| 7 | `gift-v1-frontend` | `2024` | `gift-kernel-checker`, `gift-vm`, `serde`, `serde_json` | 完整编译前端与分析中枢：词法/语法、类型/效应/MVS-2A 借用、Maranget 穷尽性、IFC、Zone C 门禁、6 阶段深度检查、Rust-0 零分配代码生成、6 轴 24 图谱引擎与 `GFTSPAN2`/`GFI1`/`GFC1 v2` 线协议 |
| 8 | `gift-cli` | `2024` | 上述核心运行/编译 crate + `serde`/`serde_json` | 统一可执行文件 `giftc`：封装全套命令行子命令、可复现构建证明（`ops_repro.rs`）、生产优雅关停（`ShutdownCoordinator`）与 JSON-RPC 2.0 `lsp::server`（集成测试统一收口于 `crates/gift-cli/tests/integration/main.rs`） |
| 9 | `gift-verifier` | `2024` | `{syn, sha2}`（2 依赖极小 TCB，纯 SHA-256、零 LOC 上限） | 独立 Wall 2 源码与证书复核器，失效封闭地核验 Rust-0 产物与 `GFC1 v2` 证明证书（完整 22 操作码，严格模式零 `TrustHole`） |
| 10 | `gift-ops` | `2024` | 纯 Rust 运维控制面依赖 | Day-2 原子发布、Worktree CAS、隔离控制面探针（`/livez`、`/readyz`、`/metrics`）与 GDPR 合规 PITR 灾备原语 |
| 11 | `gift-client-wasm` | `2024` | `#![no_std]` 零环境权威客户端 | `SPEC-M6` `< 16 KiB` 共享 Wasm 校验器（`wasm32-unknown-unknown`、`GFCBOR1` 规范编码） |

### 2.3 确定性集合与禁止项规范

- 所有跨模块映射、图谱节点/边集合、依赖解析器与 LSP 文档存储 **MUST** 使用 `std::collections::BTreeMap` 与 `std::collections::BTreeSet`。
- 在编译前端与静态分析热路径中 **MUST NOT** 出现基于随机哈希种子的 `HashMap` / `HashSet` 遍历（违反时由 `unified_check_pipeline` 发射 `E-COL-NONDETERMINISTIC`）。
- 持续时间字面量 **MUST NOT** 使用模糊日历单位（如 `1d`），否则触发 `E-LIT-DURATION-NO-DAYS`。

---

## 3. 单主干类型化 HIR（Single-Spine Typed HIR / `SemanticProjectIR`）

### 3.1 架构原则：零平行前端、零正则漂移

Gift v1.0 强制实施 **Single-Spine Typed HIR（`SemanticProjectIR`）** 架构：所有下游消费者 **MUST** 共享同一条经过词法、语法、名称解析、类型/效应与区域标注的确定性中间表示主干。各阶段失败封闭门禁与降级契约详见 [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md)。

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
         |        └── Pass 6: exhaustiveness_and_conservation_spec (Maranget + invariants)
         |
         +---> (4) 单主干多端投影（全部消费同一 SemanticProjectIR）
                  ├── [Backend A] gift-vm 字节码降级 (spine_stage6_vm — 仅限非生产热路径 3 项职责)
                  ├── [Backend B] 全三区 Rust 2024 原生代码生成 (Zone A = Rust-0 / Zone B = Safe Std+Async Rust 2024 / Zone C = Host Rust 2024 + FFI)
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
| **Module** | `path`、`module_name`、`imports`、`types`、`entities`、`functions` | 显式可见性格与无环跨包依赖（Kahn DAG） |
| **Type / Record / Enum** | `name`、`kind`、`fields_or_variants`、模式演化墓碑集 | 禁止重用已墓碑化字段标签；代数类型满足 Maranget 穷尽矩阵 |
| **Stateful Entity Machine** | `states`、`transitions: Vec<ExtractedTransition>`（含 `event`、`params`、`guard`、`mutated_states`）、`invariants`（`always`/`keep`/`never` 与守恒不变量） | 所有状态迁移受警卫与守恒不变量约束，并可直接进入实景 DST（`real_design_dst`） |
| **Function / Effect / Zone** | `generics`、`params`、`return_ty`、`effects`、`zone`（Zone A/B/C）、`calls`、`branches`、`loops`、`est_stack_bytes`、`est_fuel` | 静态栈占用受目标派生静态栈界约束（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式默认 `16 KiB` 仅作档位示例，默认调用深度 `<= 32` 帧）；燃料上界可静态估测 |

---

## 4. 三区安全边界（3-Zone Security Boundary）

Gift v1.0 通过编译期强制执行的 **3-Zone 选择性控制模型**（定义于 `crates/gift-v1-frontend/src/zone_c_ffi_gate.rs` 的 `ExecutionZone` 枚举），在核心业务逻辑、分布式编排与外部宿主 FFI 之间建立不可逾越的物理与类型防火墙。

### 4.1 三区语义定义、全三区 Rust 2024 编译目标与能力矩阵

**全三区原生编译定律**：Gift 的 **全部 3 个执行区（Zone A / Zone B / Zone C）在生产路径均直接编译为原生 Rust 2024 代码**，由 `rustc --edition 2024` 编译为目标机器码执行，生产热路径 **MUST NOT** 落入字节码解释执行：

- **Zone A = `Rust-0`**（`#![no_std]`、零堆分配、证明擦除、目标派生静态栈界）；
- **Zone B = `Safe Std/Async Rust 2024`**（安全标准库与异步 Rust 2024，承载 `PersistedCps`、Saga/Belnap 凭证账本与代数效应处理器，零 `unsafe`、零直接 FFI）；
- **Zone C = `Host Rust 2024 + FFI`**（宿主 Rust 2024 与受控 `HostAdapterContract` FFI 桥接层，强制入站污点净化与 `catch_unwind` 防火墙）。

| 区域标识 | 枚举变体 | 模块归属 | Rust 2024 编译目标 | 内存与运行约束 | FFI / `unsafe` 策略 | 确定性要求 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Zone A** | `ExecutionZone::ZoneACoreM0` | `core_m0` | **Rust-0**（`#![no_std]` 零分配 Rust 2024） | `#![no_std]`、零堆分配、目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式默认 `16 KiB` 仅作档位示例）、双缓冲 `&mut StepScratch` | **严禁**任何 `extern` / `unsafe` / 裸指针 / 外部 I/O | 逐比特强确定性（位级可复现） |
| **Zone B** | `ExecutionZone::ZoneBDistM2` | `dist_m2` | **Safe Std/Async Rust 2024**（安全标准库/异步 Rust 2024） | 托管持久化 CPS（`PersistedCps`）、Saga/Belnap 凭证账本、代数效应处理器 | **严禁**直接调用 FFI 或 `unsafe`；所有外部效应须经类型化端口与幂等凭证 | 重放确定性（Replay-Deterministic，支持 DST 注入故障） |
| **Zone C** | `ExecutionZone::ZoneCFfiHost` | `app_host` (`HostAdapter`) | **Host Rust 2024 + FFI**（宿主 Rust 2024 + 受控 FFI） | 宿主适配层：隔离第三方 Rust crate、OS/网络/数据库驱动、C ABI | **唯一允许**受控 `HostAdapterContract` 桥接的区域；表层 ABI 仍禁止暴露 `*const`/`*mut` 裸指针 | 边界收敛：所有外部输入标为 `TaintedIngress`，异常由 `catch_unwind` 截断 |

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

### 4.4 `EB-2` 混合自举三区切分规范（Hybrid Self-Hosting Zone Split · `ADR-073`）

依据 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 所锁定的 **`EB-2` 边缘边界约束**，Gift 编译器自身的自举演进 **MUST** 遵循严格的三区混合职责切分（Hybrid Self-Hosting Zone Split），不得为追求单一区域自举而放宽 Zone A 终止性或零堆分配红线，亦不得将宿主 I/O 或外部求解器逻辑渗入纯验证核心：

| 自举分区 | 逻辑模块域 | 目标代码占比 | 编译器自举职责边界 | 强制静态与运行时约束 |
| :--- | :--- | :---: | :--- | :--- |
| **Zone A** | `core_m0` | 约 **60%** | 纯词法扫描、无状态核心语法解析、双向类型/效应/所有权检查器、Maranget 穷尽性判定与 **Wall 2 `GFC1` 独立核验核心** | `#![no_std]`、零堆分配、目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式默认 `16 KiB` 仅作档位示例）、有界终止与逐比特确定性；严禁直接接触 FFI 或宿主 I/O |
| **Zone B** | `dist_m2` | 约 **30%** | 递归 AST/CST/HIR 图结构管理、**Salsa 增量查询数据库**与 `GFI1` 早停调度、结构化诊断（`UnifiedDiagnostic` / MARCO MUS 最小不可满足核与修复建议） | 托管堆分配与递归表示，保持重放确定性；严禁直接调用原生 FFI 或 `unsafe` |
| **Zone C** | `app_host` | 约 **10%** | 操作系统文件系统与进程 I/O、JSON-RPC 2.0 **LSP** 传输适配、有界外部 **SMT** 求解器进程池（Z3/cvc5）以及 **LLVM**/原生代码发射与链接桥接 | 唯一允许跨越宿主边界的区域；须满足 §4.2 `HostAdapterContract`、入站污点净化与 `catch_unwind` 防火墙 |

- **单向依赖与零逆向污染**：自举编译器内部依赖流 **MUST** 保持 `app_host (Zone C) -> dist_m2 (Zone B) -> core_m0 (Zone A)` 单向无环；Zone A 核验逻辑 **MUST NOT** 反向依赖 Zone B 增量缓存或 Zone C 外部求解器实现，外部 SMT 输出仅可作为待检 `GFC1 v2` 证书递交至 Zone A 的 Wall 2 核验器。
- **阶段映射与落地追溯**：各编译阶段到 `EB-2` 分区的具体映射见 [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) **§1.6**；v0.1 阶段最小可运行纵向主干的逐项验收标准见 [`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md)。

### 4.5 `gift-vm` 的精确 3 项非生产热路径职责（Non-Production-Hotpath Roles）

由于全三区生产产物均直接编译至原生 Rust 2024（`Zone A = Rust-0`、`Zone B = Safe Std/Async Rust 2024`、`Zone C = Host Rust 2024 + FFI`），确定性字节码虚拟机 `gift-vm` **MUST NOT** 进入任何生产热路径，其架构职责严格限定于以下 **3 项非生产热路径角色**：

1. **亚 50ms 开发与热重载沙盒（Sub-50ms Dev/Hot-Reload Sandbox）**：在本地开发、交互式验证与热重载循环中绕过原生链接开销，以加权燃料计量（`wcf_upper`）与受检 `i128` 算术提供亚 50ms 级安全沙盒执行反馈。
2. **差分编译器预言机（Differential Compiler Oracle）**：作为独立于 `LLVM`/`Cranelift` 的第三参考执行器，与原生 Rust 2024 编译产物执行三路差分编译校验（DDC）及模糊测试比对，捕获降级、优化器或后端代码生成偏差。
3. **确定性 DST 与 `GFTREC01` 重放引擎（Deterministic DST / `GFTREC01` Replay）**：支撑确定性模拟测试（DST）与 `GFTREC01` 录制轨迹的逐指令、逐比特确定性重放、故障注入及可复现根因取证。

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
| **Axis 2: Behavior, Protocol & Concurrency**（行为、协议与并发，5 图） | `diagrams_behavior_flow.rs` | 5 | `uml_state_machine` | UML State Machine（状态机迁移与警卫图） |
| | | 6 | `sequence_diagram` | Sequence Diagram（跨角色/端口时序交互图，内置原生时序 SVG 渲染） |
| | | 7 | `control_flow_graph` | Control Flow Graph（函数分支/循环 CFG 控制流图） |
| | | 8 | `petri_net_model` | Petri Net Model（并发库所/变迁网，同步导出 `petri_net.pnml`） |
| | | 9 | `saga_outcome_recovery` | Saga 4-Way Outcome & Belnap Recovery Topology（含 `UnknownDisconnect(⊥)` 探针收敛） |
| **Axis 3: Data, Memory & Security**（数据、内存与安全，5 图） | `diagrams_data_security.rs` | 10 | `erd_schema_epoch` | ERD & Schema Evolution Epoch Diagram（实体关系与墓碑版本演化图） |
| | | 11 | `ifc_tini_stride` | IFC/TINI & STRIDE Threat Model Diagram（高低安全格信息流与威胁建模） |
| | | 12 | `mvs2a_borrow_lifetime` | MVS-2A Borrow & Ownership Lifetime Graph（可变值语义与单次租约生命周期） |
| | | 13 | `wall2_gfc1_proof_dag` | Wall 2 `GFC1` Proof Obligation DAG（形式化证明步骤与零 `TrustHole` 校验图） |
| | | 14 | `stack_redline_fuel_heatmap` | Target-Derived Stack Bound & Fuel Heatmap（目标派生静态栈界与燃料预算热力图） |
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

- **双模确定性 SVG 渲染**：层次拓扑图优先调用系统 `PATH` 中的 Graphviz `dot -Tsvg`（`try_render_graphviz_svg`）；在离线或无 Graphviz 环境下自动无缝回退至内置 `#![forbid(unsafe_code)]` Sugiyama 层次渲染器（`svg_layout_engine::render_layered_svg`）。时序图与目标派生静态栈界热力图始终使用内置确定性引擎（`render_sequence_svg` / `render_bar_heatmap_svg`）。
- **按需生成 HTML 图集与入库真源**：`atlas/engineering_graphs.html` 为 `.gitignore` 排除的按需本地生成产物（且 **MUST NOT** 包含任何 `<script>` 标签或外链 CDN 资源，确保离线审计零 XSS 风险）；仓库入库真源以 **24 张原生 `<svg>` + `engineering_manifest.json`** 为准。
- **标准交换导出物**：按需或投影产出的 `atlas/engineering_graphs.html`（不入库）、`engineering_manifest.json`、`engineering_graphs.mmd`、`engineering_graphs.dot`、`engineering_graphs.json`、`c4_workspace.dsl`、`petri_net.pnml`、`sysml_v2_mbse.sysml`、`plcopen_iec61131_sfc.xml`、`cyclonedx_slsa_sbom.cdx.json`、`prod_observability_sigterm.obs.json`。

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
3. **热路径禁词审计（`FORBIDDEN_HOT_PATH_TOKENS`）**：代码生成后静态审计器 **MUST** 验证所有 `#[inline(always)]` 热路径函数体绝对不包含以下 6 类分配/克隆原语：`Box::new`、`Vec::new`、`String::from`、`.to_string()`、`.clone()`、`format!`。
4. **目标派生静态栈界**：`unified_check_pipeline` 与 `stack_bound.rs` 强制验证 Zone A 累计静态栈帧占用不超过目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式默认 `16 KiB` 仅作档位示例，默认静态调用深度上限 `32` 帧）；无界循环一律触发 `E-VER-TERMINATION-UNPROVEN`。

### 6.3 证明擦除（Proof Erasure）保证

所有 `always`/`keep`/`never` 不变式与守恒律义务均在编译期由前端验证器与 `gift-kernel-checker` 静态核验完毕。在目标 Rust-0 产物的 `core_m0` 热路径中，已证明的逻辑凭证 **SHALL** 被完全擦除（Zero Runtime Proof Overhead），不产生任何运行期断言分支或证明结构内存占用。

### 6.4 机械化分诊与意图红线委托

Zone A（`core_m0`）及全三区 Rust 2024 代码生成不重复定义机械化规则，统一委托以下规范真源执行：

- **三级机械化分诊与范式/GoF 模式/架构风格确定性三分类**：唯一归属 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) `§2.4`–`§2.5`。
- **9 遍 Rust-0 代码生成管线与越界阻断门禁**：唯一归属 [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md) `§2.1` 与 `§2.3`（禁止盲目 `align(64)`、全量 `#[inline]`、静默 `pub const fn` 与静默 `AoS -> SoA`/SIMD 分块）。
- **九条人类意图红线（`HIR-01`–`HIR-09`，含 `HIR-06`–`HIR-09` 四条工程与宏观架构红线）**：唯一归属 [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) `§6`。

---

## 7. 无损错误恢复 CST（Lossless Error-Recovering CST）

为同时满足确定性格式化器（`giftc fmt`）、文档提取器（`giftc doc`）、24 图谱提取器（`ast_graph_extract.rs`）与实时 IDE（`giftc lsp`）的要求，前端实施无损源码表示与弹性错误恢复机制：

1. **旁路 `TriviaMap` 无损注释保真（`formatter.rs`）**：词法扫描器在剥离语义词元的同时，将所有 `//` 行注释、`///` 文档注释以及语义空行精确索引至旁路 `TriviaMap`；规范格式化重建源码时无损回贴，保证 `fmt(fmt(src)) == fmt(src)` 幂等性且零注释丢失。
2. **弹性错误恢复与局部解析**：`ast_graph_extract.rs` 与 `lsp::server`（`crates/gift-cli/src/lsp/server.rs`）对不完整或含语法错误的在编源码（Partial Syntax）**MUST NOT** 发生 panic；在遇到局部语法残缺时通过同步点（`}` 与顶级声明起止界标）继续恢复解析，保证单文件编辑期间 LSP 诊断、悬停提示与局部图谱投影持续可用。
3. **零 `@` 词法防火墙**：词法层在屏蔽字符串字面量与注释后全局扫描 `@` 字符，第一时间定位精确行列并报告 `E-SYN-NO-AT-ATTR`，防止非规范属性语法污染 CST。

---

## 8. Salsa 增量查询与 `GFI1` 四哈希早停（Early Cutoff）

为支撑百万行级 Monorepo（1M-LOC）与亚 50ms 本地增量反馈，Gift v1.0 将 Salsa 风格的查询依赖图与跨包二进制接口契约 `GFI1`（`.gift_iface`）深度耦合。

### 8.1 `GFI1` 四哈希接口元组与二进制线格式

定义于 `crates/gift-v1-frontend/src/wire_contracts.rs`（`GFI1_MAGIC = b"GFI1"`, `GFI1_VERSION = 1`）：

```text
+------------+--------------+--------------+----------------+------------+------------+---------------+--------------+---------------+
| magic (4B) | version (2B) | flags (2B) | total_len (4B) | section_count (4B) | 6x32B SHA-256 hashes (192B) | sections[] | file_digest_sha256 (32B) |
|  "GFI1"    |   u16 LE=2   |  u16 LE    |     u32 LE     |       u32 LE       | type_eff/zone/memir/spec/m0/wire | dir+payload | SHA-256(GIFT:GFI1:FILE:V1\0) |
+------------+--------------+--------------+----------------+------------+------------+---------------+--------------+---------------+
```

- **`ast_hash`**：模块完整抽象语法树（含函数体实现）的规范哈希。
- **`sig_hash`**：导出类型、结构体/枚举布局与函数签名的规范哈希。
- **`effect_hash`**：导出函数效应行（Effect Row）与区域（Zone A/B/C）标注的规范哈希。
- **`proof_hash`**：模块导出不变量与 Wall 2 `GFC1` 证明承诺的规范哈希。
- **完整性校验**：尾部 32 字节域分隔 `SHA-256`（域标签 `GIFT:GFI1:FILE:V1\0`）覆盖自字节 `0` 至段载荷结束的全部内容；解包时任何字节篡改、截断或尾部冗余字节均返回 `WireError::{BadMagic, UnsupportedVersion, TruncatedPayload, ChecksumMismatch}`。

### 8.2 早停判定谓词（Early Cutoff Predicate）与 Salsa 耐久度分层

```rust
pub fn can_early_cutoff(old: &GiftInterfaceTuple, new: &GiftInterfaceTuple) -> bool {
    old.sig_hash == new.sig_hash
        && old.effect_hash == new.effect_hash
        && old.proof_hash == new.proof_hash
}
```

- **早停生效条件**：若仅修改了函数内部实现（导致 `ast_hash` 变化），但 `sig_hash`、`effect_hash` 与 `proof_hash` 三者全部相等，则 `can_early_cutoff` 返回 `true`，所有下游依赖模块 **SHALL** 直接复用缓存的类型检查、Wall 2 证明与 Rust-0 代码生成结果，阻断级联重编译。
- **耐久度与 `ModuleSlot` 间接层**：标准库与离线 sysroot 归入 `High` 耐久度层，活跃编辑源码归入 `Low` 耐久度层；跨文件引用通过 `ModuleSlot` 间接句柄解耦，避免单文件文本变更导致全图缓存失效。

---

## 9. 双向 `GFTSPAN2` <-> `GFC1 v2` 全链路可追溯性（Bidirectional Traceability）

Gift v1.0 通过统一的二进制跨箱线协议（`wire_contracts.rs`），将表层 `.gift` 源码字节跨度、编译期/运行期诊断与 Wall 2 数学证明凭证绑定为不可篡改的双向追溯闭环。

### 9.1 `GFTSPAN2` 源码跨度表（`target/gift_spans.bin`）

- **魔数、版本与域分隔校验**：`GFTSPAN2_MAGIC = b"GFTSPAN2"`（8B），`GFTSPAN2_VERSION = 2`（`u16 LE`），52B LE 头部 + 36B 固定跨度项，尾部采用 32B 域分隔 `SHA-256`（域标签 `GIFT:GFTSPAN2:FILE:V1\0`，上限 `32 MiB`）：

```text
+-------------+--------------+------------+---------------+---------------+-------------------+----------------------------------+
| magic (8B)  | version (2B) | flags (2B) | file_cnt (4B) | entry_cnt(4B) | build_hash (32B)  | tables + entries[] + SHA-256(32B)|
| "GFTSPAN2"  |   u16 LE=2   |  u16 LE    |    u32 LE     |    u32 LE     |   SHA-256 / B3    | GIFT:GFTSPAN2:FILE:V1\0          |
+-------------+--------------+------------+---------------+---------------+-------------------+----------------------------------+
```

### 9.2 `GFC1 v2` 证明证书与 Wall 2 完整 22 操作码核验

- **二进制证书布局（80B LE 头部 + 域分隔 `SHA-256`）**：`GFC1_MAGIC = b"GFC1"`（4B）`|| version (u16 LE=2) || flags (u16 LE) || total_len (u32 LE) || section_count (u32 LE) || ast_fn_sha256[32] || vc_sha256[32] || section_directory[16*N] || section_payloads[] || file_digest_sha256[32]`（域标签 `GIFT:GFC1:FILE:V1\0`，上限 `16 MiB`）。
- **Wall 2 独立核验（`gift-verifier` `{syn, sha2}` + `gift-kernel-checker`）**：解析 `GFC1 v2` 完整 **22 操作码**证明 DAG（核心规则 `0x01..0x09`、非线性/区间 `0x0A..0x0B`、地面集合公理 `0x10..0x19`、开发洞 `0xFF`；`0x00` 失效封闭拒绝），按拓扑顺序独立核验每步推理规则；严格/发布模式下任何 `0xFF`（`DevHole`/`TrustHole`）步骤 **MUST** 被立即拒绝。

### 9.3 双向追溯映射闭环

| 追溯方向 | 起点 | 桥接介质 | 终点与工程用途 |
| :--- | :--- | :--- | :--- |
| **正向追溯（Source -> Proof & Artifact）** | `.gift` 源码 AST 节点 / 不变式与守恒律声明 | `SpanRecord` 索引（`file_id`, `start_byte..end_byte`, `line`, `col`）写入 `GFTSPAN2` | 绑定至 `GFI1.proof_hash`、生成的 Rust-0 符号、SARIF 2.1.0 规则位置及 `GFC1 v2` 证明步骤 |
| **反向追溯（Proof / Runtime Failure -> Source）** | Wall 2 `GfcVerifyError`、SARIF 告警、`gift-vm` 运行期错误或 LSP 诊断 | 通过 `span_id` 查表 `target/gift_spans.bin`（`decode_gftspan2` 校验域分隔 `SHA-256` 后 O(1) 索引） | 精确还原至原始 `.gift` 文件路径与行列范围，驱动 IDE 跳转、自动化修复提示（`fix_hint`）与审计取证 |

---

## 10. 构建与合规性验证门禁清单

任何提交至 Gift 单仓的架构变更 **MUST** 通过以下工程门禁（实时门禁指标与状态汇总于 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)，v0.1 纵向单主干验收项见 [`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md)）：

1. **安全与 SSOT 卫生门禁**：全工作区现役 Rust crate 零 `unsafe`（`#![forbid(unsafe_code)]`），`python3 scripts/check_ssot.py` 全项通过，`giftc doctor` 返回 `overall_healthy: true`，`giftc docs-sync --verify-ssot .` 返回 `IN_SYNC` 且 `broken_active_links == 0`。
2. **深度静态与单主干门禁**：目标工程通过 `giftc check <file.gift> --deep --sarif`，6 阶段检查零错误；生成的 Rust-0 与 `#![no_std]` 产物通过实机 `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings`（零 `#[allow]`、零 `dyn`、10,000 bps 质量审计，详见 [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) **§6.4**）。
3. **证明无洞与分区隔离门禁**：所有交付 `GFC1` 证明包通过 `giftc verify <proof.gfc1.json>`，零 `TrustHole`；自举分区模块严格遵守 **§4.4** `EB-2` 边界与 `ADR-073` 单向依赖规则。
4. **图谱与构建可复现门禁**：`giftc project` 完整产出 24 张原生 `<svg>` 与 10 份标准导出物，`giftc repro` 产出的构建摘要在相同 `SOURCE_DATE_EPOCH` 下逐字节一致。

---

## 11. 规范真源委托与外部生态边界（SSOT Delegation & Ecosystem Contracts）

遵循正交四层信息架构，本文档不复写归属 `docs/spec/` 的形式化语言理论、16 格证明矩阵或 Token 经济学主表，仅锁定工程边界归属：

- **语言宪法、冻结数值、诚实边界（`HB-01`–`HB-08`）与九条人类意图红线（`HIR-01`–`HIR-09`）**：冻结数值与语法/边缘裁决唯一归属 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)（P-1 零重载 22 词拐点）与 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)（`EB-2` 混合自举分区）；五大定律、`HB-01`–`HB-08` 与 `HIR-01`–`HIR-09` 唯一归属 [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)（`SPEC-HB-01`）。
- **Rust-0 三级机械化分诊、范式/模式/架构风格三分类与 9 遍代码生成标准**：三级机械化分诊与范式/GoF 模式/架构风格确定性三分类唯一归属 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) `§2.4`–`§2.5`；9 遍管线与 16 条终态门禁唯一归属 [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md)。
- **形式化语言理论、16 格证明矩阵（`G-01`–`G-20`）、30 门理论（`T-01`–`T-30`）与 Token 经济学**：唯一归属 [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md)（词法与静态语义细节分别见 [`M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md)、[`M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md) 与 [`M4_SEMANTICS_TYPES_PROOFS.md`](../spec/M4_SEMANTICS_TYPES_PROOFS.md)）。
- **v0.1 纵向单主干落地清单**：唯一归属 [`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md)。
- **子系统落地层级边界**：
  - **`[Tier-A]` 现役主干子系统（`ALG-01`–`ALG-18`）**：覆盖词法/CST/格式化、Kahn 链接、双向 Rank-1 HM、Maranget 决策树、按需单态化、模板多面体/VCGen/Wall 2 `GFC1 v2`（完整 22 操作码、纯 SHA-256）、量纲代数、QuickXplain/MARCO MUS、MVS-2A 借用、目标派生静态栈界、静态效应证据与 IFC/Zone C 门禁、Salsa/`GFI1`/`GFTSPAN2` 与三路差分模糊测试（实机指标见 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)）。
  - **`[Tier-B]` v1.1 宿主/运维扩展子系统（`ALG-19`–`ALG-26`）**：ABI 布局钉死与跨区 FFI 封送、`GFTSPAN2`→DWARF/PDB 调试投影、能力有界 PubGrub + Merkle `gift.lock v2`、Zone B/C 可失败分配与 `MemoryBudget`、全链路 `SchemaLens` 墓碑演化、IFC 安全零分配遥测与 `traceparent` 透传、3 路 DDC 自举门禁、确定性 WAL 回放与彩虹纪元热切换。
- **10 项显式委派外部生态契约（`DEL-01`–`DEL-10`）**：`DEL-01` 底层寄存器与调用约定（`rustc`/LLVM/WIT）、`DEL-02` DWARF/PDB 编码、`DEL-03` Sigstore/TUF + `cargo-vet`/`cargo-deny`、`DEL-04` OS cgroups v2、`DEL-05` 版本锁定 `ICU4X` + `jiff` TZDB（受 `HB-07` 约束）、`DEL-06` OTLP/Prometheus、`DEL-07` 宿主 Rust 自举链（受 `HB-04` 约束）、`DEL-08` LLVM/`lld`/Zig-CC 交叉链接与 `TargetDataLayout`、`DEL-09` 持久存储与编排（Raft/PITR/systemd，受 `HB-05` 约束）、`DEL-10` Zone C 原子指令与 `BINSEC/Rel` 恒定时间审计（受 `HB-08` 约束）。

---

## 12. 求解受限与证明降级工程闭环（4-Tier Verification Fallback）

1. **Tier 1（$< 5\text{ ms}$ 进程内求解）**：Template Polyhedra $\otimes$ Karr $\otimes$ Octagon + `QF_IDL` 处理常见守恒与溢出证明，通过则自动擦除 `checked_*` 并产出 `GFC1 v2` 证书。
2. **Tier 2（有界外部 SMT）**：超界线性/复杂布尔义务交由受确定性资源预算（`ResourceLimit`）约束的外部 SMT 池，**仍只向 Wall 2 提交 `GFC1 v2` 证书**（绝不信任求解器本身）。
3. **Tier 3（`Unknown` / `ResourceLimit` / 证明失败时的诚实分流）**：
   - **反例或冲突**：QuickXplain + MARCO MUS 精准切片并通过双向 Span 表映射回唯一用户源码行列号，附具体反例见证与 `MachineApplicable` 修复建议（零 `.rs` 泄露）。
   - **Zone A（硬实时/核心账本）**：快速失败拒绝（`E-VER-NONLINEAR-UNPROVED`），要求显式守卫、`round`/`sat_mul` 或标明 `decide "..."`（`--strict` 发布禁令）。
   - **Zone B（分布式业务工作流）**：不插入静默 Panic，保留 `checked_*` 并自动将 `! Overflow`/`! DivByZero` 提升至隐式 ACI 错误并集或 `Ok/Fail/Cancel/Halt` 恢复格处理。
4. **可信边界诚实声明**：明确区分**模型证明**（Lean 4 验证抽象语义与核心定理）与**物理二进制**（经由 `rustc -O3` + 3 路 DDC 差分与 `BINSEC/Rel` 缓释，不声称消除编译器下游 C++ TCB）。

---

## 13. 代码文件拆解、目录层级与归位宪法（Code Layout, Placement & Anti-Sprawl Constitution）

为防止大型 Rust 2024 编译器工作区随功能演进发生平面目录膨胀、跨信任域耦合与无语义碎片化，Gift 工作区所有源码树（以 `crates/gift-v1-frontend/src/` 为核心范式）**MUST** 遵守以下六项正交代码布局律（`L1`–`L6`）。所有机读约束统一登记于 [`docs/DOMAIN_OWNERSHIP.toml`](../DOMAIN_OWNERSHIP.toml) 的 `[code_layout]` 表，并由 [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py) 机械执行。

### 13.1 六项代码布局与归位宪法（L1–L6）

1. **L1 变化轴内聚拆解律（Parnas Change-Axis Cohesion — 严禁按 LOC 盲拆）**
   - 仅当单一源码文件同时混杂 **$\ge 2$ 条正交变化轴**、**不同信任边界**（Zone A/B/C 或 TCB/非 TCB）、**不同编译阶段**（词法/解析/类型/降级/验证/代码生成）或**生产与测试边界**时，方 **MAY** 对其执行模块拆解。
   - **MUST NOT** 以任意固定行数阈值（LOC Cap）作为拆解依据，严禁将单一高内聚算法或状态机按行数机械切分为无语义分片；本条款与 [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py) **Check 19**（`Zero Arbitrary LOC-Cap Backflow Guard`）互为交叉约束，任何在脚本中回流 `MAX_LOC` / `LOC_LIMIT` 等硬编码行数红线的行为均 **SHALL** 被 CI 阻断。

2. **L2 信任域与特性门归位律（Trust-Boundary & Feature-Gate Strict Placement）**
   - 源码文件的物理目录归属 **MUST** 唯一决定其信任层级与 Cargo Feature 边界；同一目录内 **MUST NOT** 混放默认核心编译路径与可选特性门（Feature-Gated）代码。
   - 核心编译域（`frontend/`、`spine/`、`analysis/`、`codegen/`、`workspace/`）**MUST NOT** 反向导入或依赖可选特性域（`fuzzers/`、`diagrams/`），确保默认编译构建路径与发布产物的攻击面、依赖闭包严格有界。

3. **L3 生产与测试物理隔离律（Production vs Test Separation）**
   - 纯测试源码文件（如 `*_tests.rs`、`*_test.rs`）**MUST NOT** 平铺混置于生产域源码目录中。
   - 单元测试与内部白盒测试 **MUST** 归位至对应模块子目录的 `<mod>/tests.rs`（通过 `#[cfg(test)] mod tests;` 引入）或专用内部测试域 `tests_internal/`；跨 crate 黑盒集成测试 **MUST** 统一归位至 crate 根目录 `tests/`。

4. **L4 有界目录扇出与正交子域分层律（Bounded Flat-Directory Fan-Out `<= 16`）**
   - 任意源码域目录内的直接平铺兄弟 `.rs` 文件数量 **MUST NOT** 超过 **16** 个（`max_direct_rs_per_dir = 16`）。
   - 当某域模块超过扁平扇出边界时，**MUST** 按正交语义子域进行分层归位，例如：
     - `analysis/{typeck,effects,lowering,security,dst}/`
     - `codegen/{rust0,opt,lifter,targets}/`
     - `spine/{stages,passes,opt,ir}/`
     - `fuzzers/{spine,harness}/`
   - **MUST NOT** 新建或保留无语义的临时切分目录（如 `parts/`、`workspace_parts/`、`extra_parts/` 等 ad-hoc `parts/` 碎片目录），存量碎片目录 **SHALL** 逐步并入对应正交子域。

5. **L5 物理树与模块路径双向闭合律（Zero-Drift Module Resolution）**
   - 所有目录级 `mod.rs` **SHALL** 保持为薄路由与重导出门面（Thin Router / Re-Export Facade），仅声明子模块与受控 `pub use` 接口，**SHOULD NOT** 堆砌核心业务逻辑实现。
   - 源码中的每一条 `#[path = "..."]` 属性、每一条 `mod foo;` 声明与磁盘上存在的每一个 `.rs` 文件之间 **MUST** 满足 100% 双向闭合（Bijective Closure）：零断链路径、零缺失模块声明、零磁盘孤儿 `.rs` 文件。

6. **L6 机械固化防熵增棘轮（Check 27 Mechanical Enforcement）**
   - 上述 `L1`–`L5` 约束 **SHALL** 在每次本地 Preflight 与 CI 门禁中由 [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py) **Check 27** 读取 [`docs/DOMAIN_OWNERSHIP.toml`](../DOMAIN_OWNERSHIP.toml) `[code_layout]` 表自动执行校验。
   - 任何违反目录扇出上限、核心域反向导入可选域、生产目录平铺测试文件或模块路径双向闭合的提交，**MUST** 在合并前被门禁自动拒绝。

### 13.2 六律机械验证映射矩阵

| 律编号 | 核心不变量 | 显式禁止模式 | 机读真源与校验门禁 |
| :---: | :--- | :--- | :--- |
| **L1** | 仅按正交变化轴 / 信任边界 / 编译阶段 / 产测边界拆解 | 按固定 LOC 行数上限盲拆单一内聚模块 | `[code_layout].forbid_loc_based_splitting` · `check_ssot.py` **Check 19 / 27** |
| **L2** | 物理目录唯一决定信任层级与 Cargo Feature 边界 | `frontend/spine/analysis/codegen/workspace` 导入 `fuzzers/diagrams` | `[code_layout].forbid_core_to_optional_imports` · `check_ssot.py` **Check 27** |
| **L3** | 生产代码与测试代码物理目录严格隔离 | 在生产域目录中平铺 `*_tests.rs` | `[code_layout].forbid_flat_test_files_in_prod_dirs` · `check_ssot.py` **Check 27** |
| **L4** | 单目录直接平铺 `.rs` 文件 `<= 16`，按正交子域分层 | 目录平铺 `> 16` 个 `.rs` 或引入 ad-hoc `parts/` 碎片目录 | `[code_layout].max_direct_rs_per_dir` · `[code_layout.allowed_frontend_subdomains]` · **Check 27** |
| **L5** | `mod.rs` 薄路由门面；声明与磁盘 `.rs` 100% 双向闭合 | 失效 `#[path]`、缺失子模块、磁盘孤儿 `.rs` 文件 | `check_ssot.py` **Check 27** |
| **L6** | Preflight 与 CI 每次运行自动执行防熵增棘轮 | 绕过 `[code_layout]` 登记表或人工口头约定替代机械门禁 | [`docs/DOMAIN_OWNERSHIP.toml`](../DOMAIN_OWNERSHIP.toml) · [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py) **Check 27** |

### 13.7 L7 永恒语义命名律（Timeless Semantic File Naming）

1. 所有 `crates/*/src/**` 源码文件与目录名 **MUST** 仅以领域语义命名，**MUST NOT** 携带历史阶段或版本前缀（禁止 `p1_*`、`v1_*`、`v27_*`、`omega_*`）或临时拆分目录名（禁止 `parts/`、`workspace_parts/`）及同义目录复读（如 `diagrams/diagrams_*`）。
2. 为保持外部公开 API 零破坏，历史模块标识符仅可在 `lib.rs` / `mod.rs` 中通过 `#[path = "<timeless_name>.rs"]` 映射至磁盘上的永恒语义文件名，由 `scripts/check_ssot.py` **Check 27** 永久机械拦截回流。

---

## 14. 全仓十大世界最优工程支柱总纲与机械棘轮映射（10-Pillar Engineering Constitution & Ratchet Map）

为将 Gift 单仓跨语言理论、编译器架构、可信计算基、形式化证明、测试门禁与信息架构的全部现行硬约束收敛为单一可审计总纲，全仓 **MUST** 共同遵守以下 **十大工程支柱（`P1`–`P10`）**。其机读参数统一固化于 [`docs/DOMAIN_OWNERSHIP.toml`](../DOMAIN_OWNERSHIP.toml) `[world_standards]`、`[dependency_governance]`、`[source_hygiene_and_constants]` 与 `[engineering_constitution]` 表，并由 [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py) **Check 1–45** 与单一薄预检入口 [`scripts/preflight.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/preflight.py) 执行机械防熵增棘轮校验。

| 支柱编号 | 支柱名称与核心不变量 | 权威规范真源（SSOT） | 机械 CI 棘轮映射（`check_ssot.py`） |
| :---: | :--- | :--- | :--- |
| **P1** | **第一性原理数学推导与零任意 LOC 上限**（First-Principles Math & Zero Arbitrary LOC Caps）：所有语言与架构约束均由第一性原理、P-1 零重载 22 词拐点与目标派生静态栈界推导，**MUST NOT** 在规范、源码或门禁脚本中引入或回流固定行数阈值（LOC Cap）或任意魔数上限。 | [`00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)、本文档 **§1.4、§13.1 (L1)** | **Check 13、Check 18、Check 19、Check 23** |
| **P2** | **单主干编译管线与零平行漂移**（Single-Spine Pipeline & Zero Parallel Drift）：所有下游消费者（VM、Rust-0、24 图谱、文档、格式化、LSP）**MUST** 消费唯一 `SemanticProjectIR` 主干与 `GFI1`/`GFTSPAN2`/`GFC1 v2` 线协议；严禁平行前端、正则漂移、陈旧 Crate 计数与重复概念主表，并维持 100% Rust `@spec(...)` 追溯。 | [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md)、[`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md)、本文档 **§2–§3、§7–§9** | **Check 1、Check 2、Check 4、Check 8** |
| **P3** | **七律代码布局、物理归位与永恒语义命名（`L1`–`L7`）**（7-Law Code Layout, Placement & Timeless Naming）：严格执行变化轴拆解（L1）、信任域/Feature 隔离（L2）、产测物理分离（L3）、目录直接 `.rs` 扇出 `<= 16`（L4）、模块路径 100% 双向闭合（L5）、机械棘轮（L6）与永恒语义命名（L7：`ws39_legacy_rs_ceiling = 0`，零非 ASCII 路径，零历史代号前缀与 `parts/` 碎片目录）。 | 本文档 **§13 (`L1`–`L7`)**、[`DOMAIN_OWNERSHIP.toml`](../DOMAIN_OWNERSHIP.toml) `[code_layout]`、[`WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](../governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md) (`WS-39`) | **Check 9、Check 11、Check 13、Check 16、Check 27** |
| **P4** | **极小 Wall 2 可信计算基与 11/11 零 Panic 安全防线**（Minimal Wall 2 TCB & 11/11 Zero-Panic Security）：`gift-verifier` 锁定 `{syn, sha2}` 极小依赖与纯 SHA-256 闭环（零 `TrustHole`）；全部 **11/11** 工作区 Crate 强制 `#![forbid(unsafe_code)]` 与零 Panic 防线（`zero_panic_crates = 11`），非 Wasm 源码禁止 `#[allow(...)]` 属性（`forbid_non_wasm_allow_attr = true`），库代码禁止标准输出打印宏（`forbid_lib_stdout_macros = true`）。 | [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)、[`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json)、本文档 **§2.2、§4、§9.2** | **Check 18、Check 21、Check 25、Check 28** |
| **P5** | **确定性集合、五律依赖治理与可复现供应链**（Deterministic Collections, 5-Rule Dependency Governance & Reproducible Supply Chain）：编译与分析热路径唯一允许 `BTreeMap`/`BTreeSet`（禁用 `HashMap`/`HashSet` 迭代）；核心确定性 Crate 严格无环分层；全仓强制执行 **5-Rule Dependency Governance（`D1`–`D5`）**：(**D1**) 100% `[workspace.dependencies]` SSOT 继承（成员 Crate 零硬编码外部版本号）、(**D2**) 最新稳定且兼容 MSRV 的版本基线（`Rust 1.100.0`、`Lean 4.36.0`、`syn 3.0.10`、`sha2 0.11.2`、`blake3 1.8.8`、`tokio 1.54.1`、`clap 4.6.10`）、(**D3**) 零未使用/幽灵工作区依赖（Zero Unused/Phantom Workspace Dependencies）、(**D4**) 严格 Wall 2 TCB `{syn, sha2}` 隔离（`wall2_allowed_deps = ["sha2", "syn"]`）、(**D5**) `deny.toml` 许可/安全通告/撤回包（license/advisory/yanked）锁定与低资源可复现构建证明——由 **Check 29** 机械强制执行。 | [`deny.toml`](../../deny.toml)、[`Cargo.toml`](../../Cargo.toml)、[`DOMAIN_OWNERSHIP.toml`](../DOMAIN_OWNERSHIP.toml) (`[dependency_governance]`)、[`WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](../governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md) (`WS-41`/`WS-42`)、本文档 **§2.3、§6、§10** | **Check 15、Check 17、Check 25、Check 29** |
| **P6** | **Lean 4 证明极简主义与 7 域严格无环 DAG**（Lean 4 Proof Minimalism & 7-Domain Acyclic DAG）：`proofs/lean4/` 全部叶模块保持零 `sorry`、零自定义公理与 7 域严格无环 DAG；锚定 `Gift68_TargetDerivedSyntaxQuotient.lean`（核心定理 `universal_target_derived_syntax_optimality` 及 **Universal `Quotient` Completeness Theorems**：`quotientFactor_bijective`、`eliminable_iff_in_kernel`、`no_strictly_smaller_faithful_syntax`、`universal_quotient_dominates_all_faithful_languages`）与 `Gift64_Grand16CellAndParetoMasterTheorem.lean`（`g21_universal_quotient_completeness`），确保 Lean 4 形式化模型与 Rust 编译器核心常量、操作码及目标派生静态栈界律保持逐项机械等价。 | [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md)、[`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)、[`Gift68_TargetDerivedSyntaxQuotient.lean`](../../proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean)、[`Gift64_Grand16CellAndParetoMasterTheorem.lean`](../../proofs/lean4/Gift/Integration/Gift64_Grand16CellAndParetoMasterTheorem.lean)（`g21_universal_quotient_completeness`）、[`scripts/verify_lean_zero_sorry.sh`](../../scripts/verify_lean_zero_sorry.sh) | **Check 14、Check 20、Check 23** |
| **P7** | **WS-43 零垃圾测试与全链路一致性验证**（WS-43 Zero-Junk-Test & Full-Chain Conformance）：正向示例与负向测试物理隔离、单一 CLI 集成测试入口与零垃圾断言上限（`ws43_junk_assertions_ceiling = 0`）；严禁纯 `.contains()` 代码生成断言、盲 `.is_err()` 负向断言与表演式门禁，强制语义级可执行与三路差分一致性校验。 | [`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md) (`R-TEST-01..06`)、[`WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](../governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md) (`WS-40`/`WS-43`) | **Check 10、Check 12、Check 28** |
| **P8** | **单一诊断、集中常量与全英文源码真源**（Single Diagnostics, Centralized Constants & English-Only Source SSOT）：全仓诊断码、修复提示与 SARIF/LSP 语义契约唯一收口于 `docs/spec/ref/diagnostics.json` 并集中投影至 `diagnostic_catalog_ssot.rs` 与 Wall 2 `error_codes.rs`；全部可调阈值收口于 `workspace_manifest/limits.rs`（`[limits.*]`）；全部 `.rs`/`.gift`/`.lean`/`.py` 源码、注释、标识符与面向用户字符串 **MUST** 为 100% 标准英文（0 原始 CJK 字符）；严禁未闭合 `Pending` 诊断、双语混杂诊断与非公开级夸张措辞。 | [`docs/spec/ref/diagnostics.json`](../spec/ref/diagnostics.json)、[`DOMAIN_OWNERSHIP.toml`](../DOMAIN_OWNERSHIP.toml) (`[source_hygiene_and_constants]`)、[`M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md)、[`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)、本文档 **§14.1** | **Check 6、Check 22、Check 26、Check 31** |
| **P9** | **薄三视图信息架构与单仓零丢失**（Thin 3-View IA & Single-Monorepo Zero-Loss）：严格实施 `thin-3-view` 与至多 12 个单一主权权威域（`docs/DOMAIN_OWNERSHIP.toml`），并坚守单仓零丢失策略（24 张原生 `<svg>`、全量 Lean 4 模块、规范与活跃/替代 ADR 全部留存仓内），实现零断链、零孤儿文档与零本机路径泄露。 | [`DOMAIN_OWNERSHIP.toml`](../DOMAIN_OWNERSHIP.toml)、[`GOVERNANCE.md`](../../GOVERNANCE.md)、本文档 **§5、§11** | **Check 3、Check 5、Check 7、Check 12、Check 14、Check 20、Check 24** |
| **P10** | **防熵增机械 CI 棘轮总控（Checks 1–45）**（Anti-Entropy Mechanical CI Ratchets Checks 1–45）：将 `P1`–`P9` 及 §15–§27 工程约束宪法全部规范化为 **45 项**具备可证伪失败模式与非空扫描基数守卫的只紧不松机械棘轮（`total_ssot_checks = 45`），统一经由 `scripts/preflight.py` 与 `scripts/check_ssot.py` 在本地预检与 CI 合并前自动执行阻断。 | [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py)、[`scripts/preflight.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/preflight.py)、[`DOMAIN_OWNERSHIP.toml`](../DOMAIN_OWNERSHIP.toml) `[world_standards]` & `[engineering_constitution]` | **Check 1–45（全量 45 项机械棘轮）** |

### 14.1 源码全英文与集中常量/诊断真源规则（English-Only Source & Centralized Constants/Diagnostics SSOT — Check 31）

作为支柱 `P8` 的永久机械治理条款，全仓源码树 **MUST** 满足以下两项硬性不变量，并由 [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py) **Check 31** 结合 [`docs/DOMAIN_OWNERSHIP.toml`](../DOMAIN_OWNERSHIP.toml) `[source_hygiene_and_constants]` 强制执行：

1. **100% 标准英文源码卫生（English-Only Source Hygiene）**：仓库内所有 `.rs`、`.gift`、`.lean` 与 `.py` 文件的源码逻辑、注释、标识符及面向用户的诊断/输出字符串 **MUST** 使用 100% 标准英文书写（`require_english_only_code_and_comments = true`，`0` 原始 CJK 字符）；涉及多字节 UTF-8 边界的测试用例 **MUST** 采用显式 `\u{...}` Unicode 转义序列，不得直接嵌入裸 CJK 字面量。
2. **集中诊断与可调阈值单一真源（Centralized Diagnostics & Thresholds SSOT）**：
   - 全仓所有诊断码与规范消息模板 **MUST** 集中定义于 `crates/gift-v1-frontend/src/workspace/diagnostic_catalog_ssot.rs`（由 `scripts/gen_ssot_projections.py` 从 [`docs/spec/ref/diagnostics.json`](../spec/ref/diagnostics.json) 自动投影生成）以及独立 Wall 2 零外部诊断依赖可信核 `crates/gift-verifier/src/error_codes.rs`，禁止在各子模块中散落重复硬编码诊断模板；
   - 全仓所有可调编译/优化/验证阈值 **MUST** 集中定义于 `crates/gift-v1-frontend/src/workspace/workspace_manifest/limits.rs`（`[limits.*]`），全仓协议魔数、配置文件名、密码学域标签与缓冲区字节常量 **MUST** 集中定义于 `crates/gift-codec/src/protocol_constants.rs`；
   - **五类零硬编码字面量全清零棘轮（Check 31）**：跨全部工作区生产与测试源码强制执行 `raw_err=0`（`raw_error_code_literal_ratchet_max = 0`）、`wire=0`（`raw_wire_magic_ratchet_max = 0`）、`cfg=0`（`raw_config_filename_ratchet_max = 0`）、`crypto=0`（`raw_crypto_domain_ratchet_max = 0`）与 `buf=0`（`raw_magic_buf_bytes_ratchet_max = 0`），严禁在模块中回流散落原始常量字面量。

## 15. Zero-Panic, Zero-Stdout-Leak & Unsafe Safety Contract（Check 32）

全部工作区非测试生产源码 **MUST** 满足以下运行态零崩溃与安全契约，由 **Check 32** 机械核验：

1. **零非测试 Panic 捷径**：非 `#[cfg(test)]` 生产代码 **MUST NOT** 调用 `.unwrap()`、`.expect(...)` 或 `dbg!(...)`（允许清单为 `0`）。
2. **零非 CLI 库标准输出泄露**：除 `crates/gift-cli/` 命令行入口外，所有库 Crate 生产源码 **MUST NOT** 调用 `println!` 或 `eprintln!`。
3. **显式 `// SAFETY:` 证明注释**：全工作区默认强制 `#![forbid(unsafe_code)]`；若未来经治理豁免存在真实 `unsafe { ... }` 块，每一处 `unsafe` 块正上方 **MUST** 紧邻 `// SAFETY:` 不变量证明注释。

## 16. Deterministic Core & No-Nondeterminism Law（Check 33）

编译器、验证器、虚拟机与 Wasm 客户端核心 **MUST** 保持逐字节确定性，由 **Check 33** 机械核验：

1. **零非确定性哈希集合**：P-1 核心与确定性编译器/验证器热路径 **MUST NOT** 使用 `HashMap` 或 `HashSet`（统一采用 `BTreeMap` / `BTreeSet` 或稠密确定性索引数组）。
2. **零隐式墙钟与环境变量漂移**：除白名单子进程超时守护外，核心代码 **MUST NOT** 调用 `SystemTime::now()` 或 `Instant::now()`；P-1 核心 **MUST NOT** 直接读取 `std::env::var`。
3. **Wasm 零宿主 I/O 隔离**：`crates/gift-client-wasm/` **MUST NOT** 引入操作系统、文件系统或网络模块（`std::fs`、`std::net`、`std::process`、`std::env`）。

## 17. Lint Suppression, API Surface & Technical-Debt Hygiene（Check 34）

静态分析抑制、公共 API 暴露面与未决技术债 **MUST** 受单调收紧棘轮管控，由 **Check 34** 机械核验：

1. **禁止通配告警屏蔽与无理由抑制**：全仓 **MUST NOT** 出现 `#[allow(warnings)]` 或 `#[allow(clippy::all)]`；任何经豁免保留的 `#[allow(...)]` 属性 **MUST** 携带显式 `reason = "..."` 说明。
2. **通配重导出向下棘轮**：全仓 `pub use ...::*` 通配重导出总数 **MUST** 满足向下棘轮 `<= 12`（登记于 `[engineering_constitution].glob_pub_use_ratchet_max`），防止公共命名空间污染。
3. **生产代码零未清债务标记**：非测试生产代码 **MUST NOT** 遗留 `TODO`、`FIXME`、`HACK` 或 `XXX` 注释标记；未决意图须显式转为带追踪编号的 `decide("...")` 空洞或规范 Issue。

## 18. Workspace-Lint Inheritance & Rust Toolchain Parity（Check 35 — Zero-LOC-Cap Law）

严格遵循 `P1` 与 `§13.1 (L1)` 的**零任意行数上限律（Zero-LOC-Cap Law，Check 19）**，Check 35 **MUST NOT** 施加任何文件行数上限或按行数机械切分的阈值，而是机械核验以下两项工作区一致性硬契约：

1. **11/11 成员 Crate 统一工作区继承**：全部 11 个工作区成员 `Cargo.toml` **MUST** 显式声明 `[lints] workspace = true`、`edition.workspace = true` 与 `rust-version.workspace = true`，确保编译器、Clippy 策略及最低支持版本无单点漂移。
2. **Rust 工具链一致性**：根目录 `Cargo.toml` 的 `workspace.package.rust-version` 是最低支持版本真源；`rust-toolchain.toml` 固定精确工具链。Clippy、独立 fuzz 包、Dev Container feature 与安装命令、Rust CI toolchain 输入及 Rust-0 生成器 **MUST** 与这两个来源一致，由 `scripts/check_ssot.py` Check 17 与 Check 35 阻断漂移。

## 19. Supply-Chain, Security Governance & CI Hardening（Check 36）

仓库根目录治理基线、依赖安全策略与 CI 工作流权限 **MUST** 满足以下硬性要求，由 **Check 36** 机械核验：

1. **根治理与工具链配置文件齐全**：仓库根目录 **MUST** 存在且非空：`SECURITY.md`、`CONTRIBUTING.md`、`rustfmt.toml`、`clippy.toml`（配置 `cognitive-complexity-threshold` 与 `disallowed-methods`）、`deny.toml`（强制 `yanked = "deny"`、`unknown-registry = "deny"`、`unknown-git = "deny"`）、`.editorconfig`、`.gitattributes` 与 `.github/CODEOWNERS`。
2. **CI 最小权限与有界超时**：`.github/workflows/*.yml` 中的每一个工作流文件 **MUST** 显式声明最小权限 `permissions:` 块与作业级 `timeout-minutes:` 上限，防止凭据过度授权或失控挂起。

## 20. Secrets, Line-Ending & Repository Artifact Hygiene（Check 37）

仓库文本卫生与密钥防泄露 **MUST** 满足零容忍基线，由 **Check 37** 机械核验：

1. **零密钥与凭据泄露**：全仓 **MUST NOT** 包含泄露的私钥、API Token、云凭据或高熵硬编码密钥。
2. **统一 LF 换行符**：所有受控文本文件 **MUST** 使用 Unix `LF` 换行符（`0` 个 `CRLF` 污染文件）。
3. **零编辑器与构建残留垃圾**：提交/归档树 **MUST NOT** 包含 `.DS_Store`、`*.pyc`、`__pycache__`、`*.bak`、`*.orig` 或 `*.swp` 文件。已忽略的工具链缓存（如 Lean `**/.lake/build/`）不进入可提交文件卫生与体积扫描；构建缓存不得混入发布归档。

## 21. Python Automation Script Safety & AST Integrity（Check 38）

所有仓内自动化与静态门禁脚本（`scripts/**/*.py`）**MUST** 满足以下安全与语法完整性约束，由 **Check 38** 机械核验：

1. **100% 合法 Python 3 AST**：每一个 `scripts/**/*.py` 文件 **MUST** 无错误通过 `ast.parse(...)` 语法校验。
2. **禁止危险动态执行与模糊异常捕获**：所有脚本 **MUST NOT** 使用 `shell=True`、`eval(...)`、`exec(...)`、`os.system(...)` 或裸 `except:`（须捕获具体异常类型）。

## 22. Lean 4 Formal Proof Soundness & Zero-Escape Hygiene（Check 39–40）

形式化证明库与全仓 40 项机械门禁总账 **MUST** 维持零逃逸闭合，由 **Check 39** 与 **Check 40** 机械核验：

1. **Lean 4 零逃逸与零内核旁路（Check 39）**：对 `proofs/lean4/**/*.lean` 剥离注释后，全库 **MUST** 保持 `0 sorry`、`0 admit`、`0 native_decide`、`0 implemented_by`、`0 dbg_trace`、`0 unsafe`、`0 partial` 且禁止滥用 `maxHeartbeats` 规避证明终止性。
2. **核心宪法 SSOT 注册总检（Check 40）**：核验 `docs/DOMAIN_OWNERSHIP.toml` `[engineering_constitution]` 与 `scripts/check_ssot.py` 中的全部机械门禁注册表与零字面量棘轮参数（`raw_err=0`、`wire=0`、`cfg=0`、`crypto=0`、`buf=0`）保持一致，并与 Check 45 共同构成 45 项自棘轮闭环。

## 23. Stdlib 58-Module Hygiene & Registry Symmetry（Check 41）

内置标准库目录（`std/`）与前端内置注册表（`crates/gift-v1-frontend/src/workspace/std_prelude_registry/`）**MUST** 保持精确双向对称，由 **Check 41** 机械核验：

1. **58 模块双向闭合**：磁盘 `std/**/*.gift` 模块清单、`std/README.md` 索引与前端 `std_prelude_registry` 声明的全部 **58 个内置 `std.*` 模块** **MUST** 逐一双向匹配（0 幽灵模块、0 未登记模块）。
2. **标准库源码卫生**：所有 `std/**/*.gift` 文件 **MUST** 符合 P-1 零重载语法（0 分号、0 `@` 属性、0 原始 CJK 字符），并维持纯确定性接口签名。

## 24. Spec Annotation Target Integrity（Check 42）

全部 Rust 源码中的 `// @spec(...)` 与 `//! @spec(...)` 追溯注解 **MUST** 指向真实有效且已注册的规范标识，由 **Check 42** 机械核验：

1. **零悬空规范标识**：每一处 `@spec(ID)` 引用 **MUST** 可解析至 `docs/spec/`、`docs/architecture/` 或 `docs/adr/` 中的已登记规范/章节/契约标识，禁止拼写漂移、已退役编号或悬空占位符。
2. **确定性追溯闭合**：确保 `Check 8`（100% 覆盖率）与 `Check 42`（100% 目标有效性）共同构成双向无损规范追溯闭环。

## 25. Wall 2 `Cargo.lock` TCB Transitive Closure（Check 43）

独立可信计算基 `crates/gift-verifier/` 的隔离边界不仅约束直接依赖（Check 21 / Check 29），**MUST** 穿透 `Cargo.lock` 锁文件核验完整传递依赖闭包，由 **Check 43** 机械核验：

1. **传递闭包白名单**：从 `Cargo.lock` 展开 `gift-verifier` 的完整传递依赖图，严禁出现异步运行时（`tokio`）、网络/HTTP 客户端、序列化框架（`serde`/`serde_json`）、CLI 解析器（`clap`）或非 TCB 哈希/压缩依赖。
2. **极小纯 SHA-256 信任根**：确保 `gift-verifier` 传递闭包严格收敛于 `{syn, sha2}` 所需的最小解析与密码学原语子集，防止隐式依赖膨胀污染 Wall 2 TCB。

## 26. Ergonomics & Zone C Host Adapter E2E Coverage（Check 44）

新手易用性能力、默认 Zone C 宿主适配器和已登记的 VM 标准库内建操作 **MUST** 具备端到端集成测试与示例覆盖，由 **Check 44** 机械核验：

1. **默认 Zone C 适配器全覆盖**：`StdConsoleAdapter`、`StdFsAdapter` 与 `StdProcessAdapter` 以及 `std.console`、`std.fs`、`std.float`、`std.path`、`std.regex`、`std.process`、`std.rand`、`std.json` 的核心能力 **MUST** 在集成测试与 `examples/basics/` 正向示例（含 `00_hello_console.gift` 与 `11_path_and_json_cli.gift`）中保持活跃接线。
2. **新手 Fix-It 与 `TotalF64` 易用性守卫**：核验 `unified_cst` 新手 Fix-It 诊断码与 `TotalF64` 双向字面量收窄测试均已登记且未被静默移除。
3. **VM 标准内建 fail-closed**：已登记为 `RustCrateIntrinsic`、但没有经过验证的 Gift VM 实现的调用 **MUST** 返回唯一诊断 `E-VM-STD-UNIMPLEMENTED`；不得生成哈希、占位整数或其他成功值。Check 44 同时拒绝重新引入合成 fallback。

## 27. Release Docs Parity & 45-Check Self-Ratchet Closure（Check 45）

发布文档关键度量与全仓 **45 项机械门禁** **MUST** 形成不可逆自棘轮闭环，由 **Check 45** 机械核验：

1. **发布文档多源一致性**：`docs/guides/RELEASE_NOTES_v0.1.0.md`、`docs/guides/QUICKSTART_HUMAN_5MIN.md`、`examples/README.md`、`docs/DOMAIN_OWNERSHIP.toml` 与 `docs/generated/SSOT_METRICS_SNAPSHOT.md` 中的关键基数（11 Crate、58 `std.*` 模块、71 Lean 模块、45 项机械门禁）**MUST** 保持一致。
2. **45/45 自棘轮总控闭合**：核验 `docs/DOMAIN_OWNERSHIP.toml` 中 `world_standards.total_ssot_checks = 45`、`engineering_constitution.total_mechanical_checks = 45`、`constitution_checks = [31..45]` 与 `scripts/check_ssot.py` 实际执行的 45 项检查函数逐项对齐，防止任何门禁被静默摘除或降级。

## 28. 四层轮子宪法、58 模块标准库与 VM 时间旅行调试架构

### 28.1 四层轮子宪法（4-Tier Wheel Constitution：`offline-core` vs `sota-wheels`）

为兼顾极小可信计算基（TCB）、离线可复现构建与生产级 Rust 生态复用，全仓依赖严格遵循 **4 层轮子隔离宪法**，所有外部 Crate 版本统一收口于根目录 [`Cargo.toml`](../../Cargo.toml) `[workspace.dependencies]`：

| 层级 | 作用范围 | 依赖策略与安全边界 |
| :-: | :--- | :--- |
| **Tier 0** | **Wall 2 极小 TCB**（`crates/gift-verifier/`） | 严格锁定 `{syn, sha2}` 双直接依赖与纯 SHA-256 闭环（Check 21 / Check 29 / Check 43 传递闭包审计），严禁引入异步运行时、序列化或网络依赖 |
| **Tier 1** | **Zone A 纯核与 `#![no_std]`**（`core_m0` / `crates/gift-client-wasm/`） | 零外部运行时依赖、零动态堆分配、确定性整数/量纲核与 `< 16 KiB` Wasm 客户端校验核 |
| **Tier 2** | **编译器前端、VM 与 CLI 工具链轮子**（`offline-core`） | 复用成熟确定性工具链轮子（`logos`、`rowan`、`salsa`、`clap`、`miette`、`pubgrub`、`blake3`、`sha2`、`ciborium`、`pretty`），保证默认构建 100% 离线可复现 |
| **Tier 3** | **Zone C 生产宿主轮子**（`offline-core` vs `sota-wheels`） | 默认 `offline-core` 档位不引入外部网络/DB/异步运行时，内置 `SimHostAdapter` 与安全隔离的 OS/CLI 适配器（`StdConsoleHostAdapter`、`SandboxedFsHostAdapter`、`ScopedEnvHostAdapter`、`DeterministicSeedEntropyAdapter`）实现 100% 离线 DST 对拍；开启 `--features sota-wheels` 时强制绑定生产级 Rust 生态轮子（`tokio`、`reqwest`、`sqlx`、`tonic`、`rustls`、`jsonwebtoken`、`jiff`、`rust_decimal`、`subtle`），全部隔离在 `catch_unwind` Panic 防火墙与 `Untrusted<T>` 污点边界之外 |

### 28.2 58 模块分层标准库（`std.*`）

内置标准库已扩展至 **58 个分层 `std.*` 模块**（总览见 [`std/README.md`](../../std/README.md)），按三区信任边界正交组织：

1. **Zone A 纯确定性与数据交换层**：覆盖精确十进制与 $\mathbb{Z}^7$ 物理/货币量纲、受检算术、确定性规范编解码（`GFCBOR1`、RFC 4648 Base32/Base64/Hex、RFC 3339 UTC 历法、ULID、RFC 9562 UUIDv4/v7/v8、RFC 3986 URI、SemVer 2.0、RFC 9457 Problem Details 与 RFC 7519 JWT 声明校验 `std.problem`）。
2. **Zone B 有状态编排与确定性集合层**：覆盖有序确定性容器（`BTreeMap`/`BTreeSet`/`SmallLinearMap`）、四态恢复格 `Outcome<T, E>`、线性租约、`PersistedCps<S>` 与 Saga 逆拓扑补偿编排。
3. **Zone C 显式能力端口层**：覆盖 `std.console`、`std.fs`、`std.env`、`std.path`、`std.process`、`std.json`、`std.regex`、`std.rand`、`std.float`、`std.http`、`std.db`、`std.auth`、`std.events`、`std.time` 等外部端口，全部通过显式 `port` 签名、`gift.toml [bind]` 单一装配根与 `giftc run --allow-*` 最小权限标志受控暴露。

### 28.3 `gift-vm` 时间旅行调试架构（DAP 1.68 + `GFTREC01`）

`giftc debug` 在 `gift-vm` 确定性寄存器字节码引擎之上构建标准 **DAP 1.68** 调试服务端，实现零不确定性漂移的时间旅行调试闭环：

1. **确定性单步与燃料锚点**：每条 `GFVM1` 指令具备正整数加权燃料成本与确定性寄存器/内存状态转移，任意执行点由 `(step_index, pc, fuel_remaining)` 唯一标定。
2. **`GFTREC01` 飞行记录与反向回溯**：所有跨 `port` 宿主输入均按序落盘至 `GFTREC01` 确定性回放日志；时间旅行调试器支持正向单步（`next` / `stepIn`）与反向回溯（`stepBack` / `reverseContinue`），通过检查点快照与确定性重放精确重建任意历史帧的绑定值、效应轨迹与不变量状态。
3. **跨编辑器标准集成**：通过 `stdio` 传输标准 DAP 1.68 JSON 帧，可直接接入 VS Code、Neovim 与 Zed，与 `GFTSPAN2` 源码跨度表联动实现 `.gift` 源码行级断点定位。
