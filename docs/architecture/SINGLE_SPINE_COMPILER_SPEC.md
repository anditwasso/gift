# Gift v1.0 单主干编译器工程规范（`SINGLE_SPINE_COMPILER_SPEC`）

- **文档标识**：`GIFT-SPEC-SPINE-2026`
- **信息架构定位**：正交四层信息架构中的第二层**工程实现蓝图（`docs/architecture/`）** —— 唯一规范 Rust Crate 边界、单主干编译器数据流、`EB-2` 混合自举分区映射与构建/验证门禁。
- **遵循标准**：ISO/IEC/IEEE 42010:2022、RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`）
- **现役核心编译 Crate**：`crates/gift-v1-frontend`、`crates/gift-kernel-checker`、`crates/gift-vm`、`crates/gift-cli`（完整 11-Crate 工作区拓扑见 [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) 与根目录 [`Cargo.toml`](../../Cargo.toml)）
- **安全与确定性基线**：`#![forbid(unsafe_code)]`、零 `HashMap`/`HashSet`（仅允许 `BTreeMap`/`BTreeSet`）、零编译期 AI 依赖、表层零 `@` 语法（`E-SYN-NO-AT-ATTR`）、生成代码零 `#[allow(...)]` 告警抑制、零 `dyn` 特征对象动态分派、实机 Wall 2 `GFC1` 认证且零 `GfcRule::TrustHole`
- **SSOT 权威交叉索引**：
  - **语言宪法、冻结数值与 P-1 零重载 22 词拐点（`ADR-072`）**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)
  - **边缘边界锁定、字典序帕累托理论与 `EB-2` 混合自举分区（`ADR-073`）**：[`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)
  - **全局语法精炼、人机 LSP 帕累托与十域意图图谱（`ADR-074`）**：[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · [`docs/guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](../guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md)
  - **16 格证明矩阵（`G-01`..`G-20`）、30 门理论（`T-01`..`T-30`）与 Token 经济学**：[`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md)
  - **实时指标与仓库验证快照**：[`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)
  - **表层词法、语法与 Wall 2 规范**：[`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md) · [`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md) · [`docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md`](../spec/M6_UI_CLIENT_BOUNDARY_PASS5.md) · [`docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
  - **配套工程与治理文档**：[`docs/architecture/ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) · [`docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md) · [`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md) · [`docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md`](../governance/REQUIREMENTS_TRACEABILITY_MATRIX.md) · [`docs/archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md)

---

## 1. 强制不可旁路的 6 阶段单主干编译管线

Gift v1.0 的全部编译、静态分析、形式化证明核验、虚拟机执行、原生 Rust-0 发射、多目标发射（`wasm32-wasip2` WIT / `#![no_std]` / 多语言 SDK）、LSP 语义诊断与 24 图谱投影 **MUST** 经由 `spine_driver`（多文件工作区经由 `spine_workspace_compiler`）编排的单一不可旁路 6 阶段管线执行。任何 CLI 子命令、后端发射器或分析工具 **MUST NOT** 直接调用下游阶段或绕过上游不变量门禁。

### 1.1 管线拓扑结构

```text
[.gift 源码文本 / 多文件工作区 (gift.toml / 目录)]
                         |
                         v
              +--------------------+
              |    spine_driver /  |  (唯一不可旁路编排器:
              |  spine_workspace_  |   giftc check | build | run | spine | fuzz
              |     compiler       |         workspace | audit | multitarget | dst)
              +---------+----------+
                        |
        [Stage 0-2]     v
              +--------------------+
              | spine_stage1_cst_  |  无损 CST (error_recovering_cst + TriviaMap)
              | hir                |  -> 表层脱糖器 (surface_desugarer)
              |                    |     (|>, |x|, A | B, when, .Variant, { ..base, f: v },
              |                    |      N 元守恒子句, 静态效应处理器, 泛型单元枚举)
              |                    |  -> 多文件链接器 (cross_module_linker, Kahn DAG)
              |                    |  -> 已解析 HIR (single_spine_hir / SemanticProjectIR)
              +---------+----------+
                        |
        [Stage 3]       v
              +--------------------+
              | spine_stage3_thir  |  双向 HM 类型推导 (type_inference_engine)
              |                    |  -> Rémy 效应行求解 (effect_row_solver)
              |                    |  -> 静态证据单态化核验器
              |                    |     (spine_effect_evidence_verifier — 零 `dyn`)
              |                    |  -> RFC-2451 一致性检查 (protocol_monomorphizer)
              |                    |  -> IFC/TINI 与 Zone C 门禁 (ifc_checker, zone_c_ffi_gate)
              +---------+----------+
                        |
        [Stage 4]       v
              +--------------------+
              | spine_stage4_mir   |  Maranget 决策树 (pattern_decision_tree)
              |                    |  -> CFG 所有权与活性分析 (cfg_dataflow_ownership)
              |                    |  -> 按需单态化 (protocol_monomorphizer)
              |                    |  -> 全程序可达性与零 #[allow] 卫生通道
              |                    |     (spine_deadcode_hygiene_pass)
              |                    |  -> SSA MIR 与优化 (mir_ssa_optimizer)
              +---------+----------+
                        |
        [Stage 5]       v
              +--------------------+
              | spine_stage5_      |  最弱前置条件 VCGen 与反例生成 (vcgen_wall2_certifier)
              | verify             |  -> 实机 Wall 2 GFC1 核验 (gift-kernel-checker)
              |                    |  -> 目标派生静态栈界与终止界限 (stack_bound)
              |                    |  -> 证明驱动擦除 (spine_proof_erasure_bridge)
              |                    |  -> 确定性种子 DST (spine_design_dst_verifier)
              +----+----------+----+
                   |          |
        [Stage 6A/M] v        v [Stage 6B]
     +-----------------+  +-----------------+
     | spine_stage6_   |  | spine_stage6_vm |
     | rust0 +         |  |                 |
     | spine_multi-    |  | (vm_full_       |
     | target_emitter  |  |  compiler ->    |
     | + 10,000 bps    |  |  gift-vm +      |
     |   质量审计       |  |  EffectHandler  |
     |                 |  |  Table)         |
     +--------+--------+  +--------+--------+
              |                    |
              v                    v
       实机 rustc --edition   gift-vm 字节码
       2024 --crate-type lib  精确 wcf_upper 燃料
       -C opt-level=3         受检 i128 算术陷阱
       -D warnings            VmVal::Str + 效应追踪
       (Rust-0 + #![no_std])       |
              \                    /
               +========  ========+
                 逐比特三路差分等价
              (组合模糊测试 + 12 维主模糊器
               + 多文件工作区与对抗性验证)
```

### 1.2 阶段契约、Crate 边界与失效封闭门禁

| 阶段 | Rust Crate 与模块 | 接入的核心引擎 | 产出中间物 | 强制失效封闭门禁 |
| :--- | :--- | :--- | :--- | :--- |
| **编排器** | `gift-v1-frontend`: `spine_driver`, `spine_workspace_compiler` | 跨单文件与多文件工作区协调 Stage 0–6，归并 `UnifiedDiagnostic` 向量（含 Stage 0 `parse_desugar_diagnostic` 透传），强制阶段顺序与 `GFI1` 早停缓存（`spine_incremental_salsa_bridge`） | `SpineCheckReport` / `SpineBuildOutput` / `WorkspaceCompileOutput` / `SpineVmRun` | 任一错误诊断立即终止下游降级；Stage 3 之后严禁静默错误恢复 |
| **Stage 0–2** | `gift-v1-frontend`: `surface_desugarer`, `spine_stage1_cst_hir` | `error_recovering_cst`、`surface_desugarer`（管道、闭包、或模式、`when` 警卫、`.Variant`、记录更新、N 元守恒子句、静态效应处理器、泛型单元变体枚举）、`cross_module_linker`、`single_spine_hir`、`source_map_traceability` | `LosslessCst` + `TriviaMap` + 脱糖后 `ResolvedHir`（`SemanticProjectIR`）+ `GFTSPAN2` | 拒绝 `@` 词元（`E-SYN-NO-AT-ATTR`）、无界循环（`E-TOT-UNBOUNDED-LOOP`）、畸形表层语法糖、导入环（`E-PKG-CYCLE`）、可见性越权（`Private`/`PubPkg`/`Pub`）、歧义导入与未解析符号（`E-PKG-*`） |
| **Stage 3** | `gift-v1-frontend`: `spine_stage3_thir`, `spine_effect_evidence_verifier` | `type_inference_engine`、`effect_row_solver`、`spine_effect_evidence_verifier`、`protocol_monomorphizer`、`ifc_checker`、`zone_c_ffi_gate` | `TypedEffectThir`（已解析类型、效应行、静态单态化证据参数、协议字典、安全级别标签） | 拒绝合一或出现性检查失败（`E-TYP-*`）、未处理效应（`E-EFF-*`）、动态 `dyn` 证据泄露、孤儿/不一致实现与多态递归（`E-COH-*`）、`High -> Low` IFC 泄露及 Zone A/B 至 FFI 污染 |
| **Stage 4** | `gift-v1-frontend`: `spine_stage4_mir`, `spine_deadcode_hygiene_pass` | `pattern_decision_tree`、`cfg_dataflow_ownership`、`spine_deadcode_hygiene_pass`、`mir_ssa_optimizer`、`protocol_monomorphizer` | `SsaMir`（穷尽分支跳转表、CFG 验证后的所有权移动、可达性裁剪且零 `#[allow]` 的单态化函数、常量折叠） | 拒绝非穷尽 `match`（附具体缺失见证）与不可达分支（`E-PAT-*`）、移动后使用、循环内移动、部分移动（`E-OWN-*`）、编译期算术溢出与除零 |
| **Stage 5** | `gift-v1-frontend`: `spine_stage5_verify`, `spine_proof_erasure_bridge`, `spine_design_dst_verifier` + `gift-kernel-checker` | `vcgen_wall2_certifier`、`gift-kernel-checker`、`proof_erased_codegen`、`stack_bound`、`real_design_dst` | `VerifiedProofErasedMir` + 实机 Wall 2 `GFC1` 证书 + `ProofErasureReport` + `SpineDesignDstReport` | 拒绝未获证明的不变式或守恒义务（附具体反例，`E-VER-*`）、任何 `GfcRule::TrustHole`、无界循环或超出目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式默认 `16 KiB` 仅作档位示例，默认 `<= 32` 帧）的 Zone A 栈占用 |
| **Stage 6A / 6M** | `gift-v1-frontend`: `spine_stage6_rust0`, `rust_codegen_quality_auditor`, `spine_multitarget_emitter`, `spine_nostd_live_verifier` | `rust0_master_backend`、`perf_zero_alloc_codegen`、`idiomatic_rust_optimizer`、`wasm_no_std_targets`、`polyglot_sdk_bindgen` | `#![forbid(unsafe_code)]` Rust 2024 crate（`10,000 bps` 审计通过）、实机验证 `#![no_std]`（满足目标派生静态栈界，嵌入式默认 `<= 16 KiB` 档位示例）、`wasm32-wasip2` WIT（`cap <= 5`）、OpenAPI 3.1 / Protobuf v3 / TS / Python SDK | 须在实机 `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` 下无警告通过编译（同时覆盖 Rust-0 与 `#![no_std]`），满足零 `#[allow]`、零 `dyn` 与 `10,000 bps` 质量评分 |
| **Stage 6B** | `gift-v1-frontend`: `spine_stage6_vm` + `gift-vm` | `vm_full_compiler`、`gift-vm`、`EffectHandlerTable` | 确定性单文件或跨模块寄存器字节码 + 精确 `wcf_upper` 燃料上界 + `VmVal::Str` + 确定性效应处理追踪 | 须在 `gift-vm` 受检 `i128` 算术陷阱下确定性执行，并与 `spine_stage6_rust0` 产生逐比特一致的结果 |

### 1.3 不可旁路约束规则

1. **禁止后门发射**：`spine_stage6_rust0`、`spine_multitarget_emitter` 与 `spine_stage6_vm` **MUST** 仅接受由 `spine_stage5_verify` 签发的 `VerifiedProofErasedMir` 凭证，**MUST NOT** 接受原始源码字符串、未类型化 CST 或未经核验的 HIR/AST 节点。
2. **确定性排序**：Stage 0–6 全部内部符号表、依赖图、基本块映射与诊断列表 **MUST** 使用 `BTreeMap`/`BTreeSet`，确保相同输入产生逐字节一致的 IR、证明证书、诊断与生成代码。
3. **全链路位置连续性**：自 Stage 1 CST 至 Stage 6 发射的每个 IR 节点 **MUST** 保留其 `GFTSPAN2` `SpanRecord`（`file_id`、`start_byte..end_byte`、`line`、`col`），确保任何验证失败或运行期陷阱均可回溯至精确的 `.gift` 源码跨度。

### 1.4 表层人体工学脱糖层（`surface_desugarer.rs`）

`surface_desugarer.rs` 在 `spine_driver` 与 `spine_stage1_cst_hir` 的 **Stage 0** 运行，将表层语法糖、N 元守恒律、静态效应处理器与泛型单元变体枚举规范化为核心 IR 后再送入 Stage 3 THIR 检查，且不增加任何一行 Wall 2 可信计算基（TCB）：

| 表层构造 | 脱糖规则 | 保持的不变量 |
| :--- | :--- | :--- |
| **`\|>` 管道** | `lhs \|> f(args...)` -> `{ __t = lhs; f(__t, args...) }` | 自左向右单次求值与 `GFTSPAN2` 位置归属 |
| **闭包** | 内联闭包 -> 确定性提升的捕获结构体与 `apply` 方法 | 确定性 `BTreeSet` 捕获顺序；CFG 所有权检查直接适用 |
| **`A \| B` 或模式** | 多选分支展开为共享分支体语义的规范决策树备选项 | 审查对象仅求值一次；进入 `pattern_decision_tree` 前校验绑定对称性 |
| **`when` 警卫** | `Pat when cond => body`（含复合 `when a && b` 与 `!expr`）-> 带回退至剩余决策子树的条件分支 | 带警卫分支不虚假满足 Maranget 穷尽性；Stage 5 Wall 2 提取全部合取下界 |
| **`.Variant` 推导** | 简写 `.Variant` 依据双向期望枚举类型解析为 `Enum.Variant` | 歧义或无上下文的 `.Variant` 失效封闭并报告 `E-TYP-*` |
| **记录更新** | 展开为显式全字段记录构造，从未修改字段复制自单次求值的 `__base` | `base` 仅求值一次；未知或重复字段失效封闭并报告 `E-TYP-*` |
| **N 元守恒子句** | 将 N 元（`k >= 2`）线性求和守恒子句规范化为左结合 Stage 5 守恒义务（见 **§5.1**） | 零 Wall 2 TCB 膨胀；多方账目失衡时给出具体反例 |
| **静态效应处理器** | 将静态效应处理器声明降级为确定性处理函数并静态解析效应调用点（保留未处理效应的外部 `EffectHandlerTable` 执行路径） | 零 `dyn` 特征对象；确定性静态分派并保持 VM/Rust-0 逐比特等价 |
| **泛型单元变体枚举** | 在进入 Stage 3 THIR 前将参数化单元变体枚举声明及引用单态化为确定性具体枚举符号 | 零堆定长标签表示；完整保留 Maranget 穷尽性检查 |

### 1.5 表层语法、词表预算与文法 SSOT 委托

依据正交四层信息架构，本工程实现蓝图 **MUST NOT** 复写归属 `docs/spec/` 的关键词主表、文法产生式清单、运算符优先级表、证明矩阵或 Token 经济学主表：

- **P-1 零重载 22 词拐点（`ADR-072`）**：全部面向用户的表层语法、关键词分区、单一 `{ ... }` 块定界、严格 `LValue` 跃迁（`<-`/`+=`/`-=`）与零 `@`/`;`/`/*` 词法规则均由 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md)、[`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md) 与 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 规范性拥有，并由 [`proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`](../../proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean) 提供机器核验的 LL(1) 零冲突证明。
- **全局语法精炼与统一预导入符号源（`ADR-074`）**：在维持 P-1 零重载 22 词表与 0 冲突 LL(1) 文法约束的前提下，6 项三方双赢表层语法精炼、`CORE_P1_PRELUDE_SYMBOLS` 唯一预导入符号清单及十域意图示范分别由 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 与 [`docs/guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](../guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md) 规范性拥有，并在 Stage 0–2 脱糖与前端解析层落位（不扩充 Wall 2 TCB）。
- **16 格证明矩阵、30 门理论与 Token 经济学**：唯一归属 [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。
- **实时定量指标与验证快照**：唯一归属 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)。
- **内部兼容 IR 边界**：`crates/gift-v1-frontend/src/lib.rs` 中仍保留的 7 项历史内部解析形式仅作为降级过渡期的 `[INTERNAL COMPATIBILITY IR]`，**MUST NOT** 对外暴露为第二套用户语言（见 **§8**）。

### 1.6 `EB-2` 混合自举三区切分规范（Hybrid Self-Hosting Zone Split · `ADR-073`）

遵循 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 所锁定的 **`EB-2` 混合自举分区边界**（架构总则见 [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) **§4.4**），单主干编译器在向自举演进过程中 **MUST** 将各管线组件严格落位至以下三区边界，以同时维持 Zone A 的可证明终止性与编译器前端/宿主工具链的工程可维护性：

| 自举分区 | 模块域 | 占比目标 | 单主干管线落位组件 | 跨区接口与不变量 |
| :--- | :--- | :---: | :--- | :--- |
| **Zone A** | `core_m0` | 约 **60%** | 纯词法扫描器、核心语法解析核、双向类型/效应/所有权检查核、Maranget 决策树核心与 **Wall 2 `GFC1` 独立证明核验器**（Stage 1/3/4/5 纯核） | `#![no_std]`、零堆分配、目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式默认 `16 KiB` 仅作档位示例）与逐比特确定性；仅经由规范值与只读切片接口接收输入，严禁依赖 Zone B/C |
| **Zone B** | `dist_m2` | 约 **30%** | 递归 AST/CST/HIR 内存表示与工作区图谱、**Salsa 增量查询数据库**（`spine_incremental_salsa_bridge` / `GFI1` 早停）与 **诊断/MUS 引擎**（`UnifiedDiagnostic`、MARCO MUS、修复建议生成） | 托管堆分配与重放确定性；负责将递归语法结构平坦化后送入 Zone A 核验，严禁直接接触原生 FFI 或 `unsafe` |
| **Zone C** | `app_host` | 约 **10%** | 操作系统文件系统与 CLI/进程 I/O、JSON-RPC 2.0 **LSP** 传输适配、外部有界 **SMT** 求解器进程池（Z3/cvc5）与 **LLVM**/原生代码发射及链接桥接 | 唯一宿主适配层；须满足 `HostAdapterContract`、污点净化与 `catch_unwind` 防火墙，外部 SMT 产物仅作为待检 `GFC1` 证书回传 Zone A Wall 2 |

- **v0.1 纵向单主干验收对齐**：上述三区切分在最小纵向单主干中的具体落地项与验收门禁由 [`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md) 统一追踪，本文档不重复展开清单明细。

---

## 2. 零兜底全量降级不变量与诊断变异审计

Stage 0–6 中每一处降级、类型检查、优化、验证与代码发射的 `match` 分支 **MUST** 满足**零兜底全量降级（Zero-Catchall Total Lowering）**不变量。

### 2.1 静默通配符禁令

- 全部单主干模块中 **MUST NOT** 出现静默兜底分支（如 `_ => Ok(...)`、`_ => continue`、`_ => Default::default()` 或以占位值吞没未支持的 AST/HIR/THIR/MIR 变体）。
- 每一项语言构造 **MUST** 满足严格二分律：
  1. **全量认证降级**：该构造完整通过全部 6 个阶段，保持类型、效应、所有权与证明义务；**或**
  2. **显式证明级拒绝**：当前阶段立即发射结构化 `UnifiedDiagnostic` 并阻断下游代码发射。

### 2.2 `UnifiedDiagnostic` 诊断契约

每项被拒绝的构造 **MUST** 发射符合 Gift v1.0 诊断宪法（`crates/gift-v1-frontend/src/diagnostics_constitution.rs`，`CATALOG_SIZE = 65`）的 `UnifiedDiagnostic`，并完整填充全部五项强制载荷字段：

| 强制字段 | 规范性要求 |
| :--- | :--- |
| **1. 精确源码跨度** | 字节级精确的 `GFTSPAN2` 跨度（`file`、1 基 `line`、1 基 `col`），指向违规词元、表达式、分支或状态跃迁。 |
| **2. 规范前缀错误码** | 严格属于 8 类前缀（`E-SYN`、`E-TYP`、`E-EFF`、`E-OWN`、`E-VER`、`E-PKG`、`E-LIT`、`E-COL`）下的 65 个规范码之一。 |
| **3. 推导溯源链** | 有序、确定性的矛盾推导轨迹（合一约束路径、效应行传播链、CFG 移动路径、Maranget 矩阵特化步骤或 WP 最弱前置条件推导序列）。 |
| **4. 具体见证 / 反例** | 对语义、穷尽性、所有权、一致性或验证失败，提供极小具体见证或反例（Maranget 缺失模式见证、冲突 CFG 分支路径、冲突实现偶对或违背不变式/守恒律的具体状态变量赋值）。 |
| **5. 可执行修复建议** | 不含禁用术语的清晰自然语言说明，配合具体的 `fix_hint` 或机械编辑建议。 |

### 2.3 8 前缀 65 码证明级诊断变异审计（`diagnostic_mutation_suite.rs`）

`diagnostic_mutation_suite.rs` 持续验证覆盖全部 8 类前缀的对抗性 `.gift` 变异样例，并核验 65/65 诊断宪法目录完整性（`verify_all_65_diagnostic_codes_proof_grade`），确保零禁用术语泄露且 SARIF 2.1.0 投影有效。需求追溯由 [`docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md`](../governance/REQUIREMENTS_TRACEABILITY_MATRIX.md)（`GIFT-REQ-VER-03`）与 [`docs/archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md) 统一管理。

---

## 3. 文法引导 `.gift` 源码组合模糊测试与批处理实机 `rustc` 差分预言机

为在手工单元测试之外保障端到端编译器可靠性，`combinatorial_fuzzer.rs` 提供确定性、文法引导的 `.gift` 源码生成器与批处理实机 `rustc` **三路差分预言机**（`run_live_rustc_differential_batch`）。

### 3.1 文法引导生成范围

- **确定性种子合成**：采用确定性伪随机数生成器（`SplitMix64`，零操作系统熵），跨全部核心与人体工学 `FuzzCaseKind` 类别合成语法及语义多样的 `.gift` 程序。
- **双语料策略**：
  - **合法程序语料**：受检算术、有界循环、嵌套记录/枚举、管道表达式与带不变式状态机——保证类型良构、效应封闭、模式穷尽、所有权安全且守恒不变。
  - **对抗 / 变异语料**：`@` 属性注入、类型失配、非穷尽 `match` 分支、纯函数效应泄露、未知记录/更新字段与畸形语法——验证失效封闭的规范 `E-*` 拒绝与零 panic 韧性。

### 3.2 批处理实机 `rustc` 差分预言机（`run_live_rustc_differential_batch`）

`run_live_rustc_differential_batch` 将 `spine_stage6_rust0` 产出的合法 Rust-0 模块聚合为单一 `#![forbid(unsafe_code)]` Rust 2024 测试箱内的命名空间隔离字模块，经由实机 `rustc --edition 2024 -C opt-level=3 -D warnings` 编译并运行生成的原生二进制，随后核验其输出与 `spine_stage6_vm`（`gift-vm`）及解析参考预言机三方逐比特一致。

### 3.3 强制三路预言机契约

凡经 `combinatorial_fuzzer.rs` 执行的 `.gift` 模糊测试程序 **MUST** 同时满足以下四项预言机不变量：

| 预言机维度 | 不变量要求 | 失败条件（CI 硬阻断） |
| :--- | :--- | :--- |
| **1. 零 Panic 韧性** | 对任意生成或变异 `.gift` 文本运行 `spine_driver` **MUST NOT** 发生 panic、异常中止、编译器栈溢出或挂起。 | Stage 0–6 内出现任何 Rust `panic!`、`unwrap()` 崩溃或无界递归。 |
| **2. 证明级拒绝（非法语料）** | 任一非法 `.gift` 程序 **MUST** 在 Stage 6 发射前被拒绝，并至少产生一条携带规范 `E-*` 码、非空跨度、推导链、见证/反例（适用时）与修复建议的 `UnifiedDiagnostic`。 | 静默接受非法程序、静默 `_ =>` 丢弃、空诊断码或缺失源码跨度。 |
| **3. 原生 Rust-0 零警告编译（合法语料）** | 经 Stage 5 接受的任一合法 `.gift` 程序 **MUST** 通过 `spine_stage6_rust0` 生成 Rust-0 代码，并在实机 `rustc --edition 2024 -C opt-level=3 -D warnings` 下以退出码 `0` 编译通过（由 `run_live_rustc_differential_batch` 核验）。 | 出现任何 `rustc` 编译错误、借用检查拒绝、死代码或未使用警告、`#[allow]` 抑制或 `#![forbid(unsafe_code)]` 违规。 |
| **4. VM 与原生 Rust 逐比特等价（合法语料）** | 在相同输入下执行原生 Rust-0 二进制（`spine_stage6_rust0`）与 `gift-vm` 字节码（`spine_stage6_vm`）**MUST** 产生逐比特一致的输出（`i128` 结果或匹配的受检算术陷阱）。 | 原生 Rust-0 执行与 `gift-vm` 执行之间出现任何输出分歧（差分误编译）。 |

### 3.4 极小反例缩减与回归冻结

当种子 `S` 触发上述任一预言机不变量失败时，`combinatorial_fuzzer.rs` **MUST** 报告精确复现种子、对应 `.gift` 源码文本以及分歧输出（诊断、`rustc` stderr、`gift-vm` 与原生二进制 stdout），以便永久冻结为回归测试。

---

## 4. 统一默认 CLI 路由与历史路径退役清单

全部 `giftc` 命令入口统一收敛至 6 阶段单主干（`spine_driver` 与 `spine_workspace_compiler`），`cmd_check`、`cmd_build` 与 `cmd_run` 不存在任何 Stage 0 旁路。完整子命令参考见 [`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)。

### 4.1 统一单主干 CLI 路由矩阵

| CLI 命令 | 单主干管线路径 | 主要后端 / 核验器 |
| :--- | :--- | :--- |
| `giftc check <file.gift> [--json\|--deep\|--sarif]` | Stage 0 `desugar_surface_gift` + `spine_driver::spine_check_source`（Stages 0–5） | `UnifiedDiagnostic` / SARIF 2.1.0 |
| `giftc build <file.gift> [--out <dir>\|--workspace <gift.toml>]` | Stage 0 `desugar_surface_gift` + `spine_driver::spine_build_source`（Stages 0–6A） | `#![forbid(unsafe_code)]` Rust 2024 crate |
| `giftc run <file.gift> [--fuel <N>]` | Stage 0 `desugar_surface_gift` + `spine_driver::spine_run_source`（Stages 0–6B） | `gift-vm` 确定性字节码 |
| `giftc spine <check\|build\|run> <file.gift>` | 显式 `spine_driver` JSON 驱动入口（Stages 0–6） | `SpineCheckReport` / `SpineBuildOutput` / `SpineVmRun` |
| `giftc fuzz [--cases <N>] [--seed <S>]` | `combinatorial_fuzzer::run_combinatorial_oracle` | 文法引导 `.gift` 文本三路预言机 |
| `giftc workspace <check\|build\|run> <dir_or_files...> [--entry main] [--out <dir>]` | `spine_workspace_compiler`（Kahn DAG，Stages 0–6A/6B） | 多文件 Rust-0 crate 与跨模块 `gift-vm` |
| `giftc audit <file.gift> [--strict]` | `rust_codegen_quality_auditor` + `spine_proof_erasure_bridge` | `10,000 bps` 八项质量门禁与擦除比例 |
| `giftc multitarget <file.gift> [--out <dir>]` | `spine_multitarget_emitter`（Stages 0–6M） | `wasm32-wasip2` WIT + `#![no_std]`（目标派生静态栈界，嵌入式默认 `<= 16 KiB` 档位示例）+ OpenAPI 3.1/Protobuf v3/TS/Python |
| `giftc dst <file.gift> [--seeds 100] [--steps 50]` | `spine_design_dst_verifier`（Stage 5 Wall 2 + `real_design_dst`） | Wall 2 静态证明 + 5,000 步 `SplitMix64` DST |
| `giftc hygiene <dir_or_files...> [--entry main] [--out <dir>]` | `spine_deadcode_hygiene_pass`（Stages 0–6A） | 全程序可达性裁剪与零 `#[allow]` Rust 2024 crate |
| `giftc self-host` | `spine_self_host_suite`（零 I/O Stages 0–6B） | 标杆 `examples/blueprints/` 端到端自验证 |
| `giftc perf [--iterations <N>]` | `spine_live_perf_verifier`（Stage 6A 实机 `rustc -O3 -D warnings`） | 1,000,000 步零分配 `step_in_place` 吞吐与守恒门禁 |
| `giftc nostd-check <file_or_dir...>` | `spine_nostd_live_verifier`（Stages 0–6M 实机 `rustc`） | 实机 `rustc --crate-type lib -O3 -D warnings` Rust-0 与 `#![no_std]`（目标派生静态栈界，嵌入式默认 `<= 16 KiB` 档位示例）门禁 |
| `giftc cross-crate [<file.gift> \| --batch <N>] [--entry main]` | `spine_cross_crate_kernel_bridge`（Stages 0–6 + Wall 2 + `gift-vm` + `rustc`） | 三引擎跨 Crate 证明与逐比特执行等价核验器 |

### 4.2 历史路径向单主干迁移与退役矩阵

| 历史模块 / 路径 | 历史角色 | 单主干替代实现 | 退役状态 / 门禁 |
| :--- | :--- | :--- | :--- |
| `gift-cli` 默认 `check` / `build` / `run` 历史分派 | 直接调用独立 `check_program`、`lower_to_rust0`、`lower_main_to_vm` | 统一经由 Stage 0 `desugar_surface_gift` + `spine_driver` 路由 | `[x]` 默认与验证命令均已收口至 6 阶段单主干（`crates/gift-cli/tests/integration/main.rs`） |
| 零散表层语法糖辅助（`loops_and_pipelines.rs`、`closures_hof_lowering.rs` 临时钩子） | 按特性分散的表层重写 | Stage 0–2 统一 `surface_desugarer.rs` | `[x]` 已合并至 Stage 0 脱糖器 |
| `module_resolver.rs` | 早期单遍模块解析器 | `cross_module_linker` + `spine_workspace_compiler` | `[x]` 已由 Stage 1–2 Kahn DAG 工作区链接器替代 |
| `unifier_mgu.rs` | 独立 MGU 合一桩模块 | Stage 3 `spine_stage3_thir` 内置 `type_inference_engine` | `[x]` 已由 Stage 3 `type_inference_engine` 替代 |
| `effect_handler_lowering.rs` | 早期独立效应处理器降级 | `effect_row_solver` + `spine_effect_evidence_verifier` + Stage 0 静态处理器 | `[x]` 已由 Stage 0/3 静态单态化证据传递替代 |
| `coherence_orphan.rs` 与 `generics_mono.rs` | 分离的一致性与泛型单态化桩 | Stage 3–4 `protocol_monomorphizer` | `[x]` 已合并至 Stage 3–4 `protocol_monomorphizer` |
| `maranget_matrix.rs` | 独立模式矩阵原型 | Stage 4 `spine_stage4_mir` 内置 `pattern_decision_tree` | `[x]` 已合并至 Stage 4 `pattern_decision_tree` |
| `borrow_nll.rs` | 早期词法借用检查桩 | Stage 4 `spine_stage4_mir` 内置 `cfg_dataflow_ownership` | `[x]` 已合并至 Stage 4 `cfg_dataflow_ownership` |
| `design_sm_lowering.rs` 直出 Rust 路径 | 绕过 MIR/VCGen 直接拼接 Rust 字符串 | `spine_stage5_verify`（`vcgen_wall2_certifier` -> `spine_proof_erasure_bridge`）-> `spine_stage6_rust0` | `[x]` 状态机验证与证明擦除已收口至 Stage 5 Wall 2 门禁 |
| `lib.rs` 中 `lower_to_rust0` 与 `lower_main_to_vm` | 重复的旧版 Rust-0 与 VM 发射器 | `spine_stage6_rust0`（`rust0_master_backend`）与 `spine_stage6_vm`（`vm_full_compiler`） | `[x]` 默认 `giftc build` 与 `giftc run` 已路由至 Stage 6A/6B |
| `lib.rs` 临时兼容导出与 `ast_graph_extract.rs` 回退路径 | 历史兼容层导出 | `single_spine_hir`（`SemanticProjectIR`）+ `spine_deadcode_hygiene_pass` | `[ ]` 待下游 Crate 清理完成后执行最终废弃清理 |

---

## 5. 编译器加固通道与双目标构建门禁

基于 [`docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md`](../spec/M6_UI_CLIENT_BOUNDARY_PASS5.md) 与 [`docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)，单主干在不扩充 Wall 2 可信计算基（TCB）的前提下强制执行五项加固通道。

### 5.1 N 元守恒律脱糖（`surface_desugarer.rs`）

金融清算与多方托管状态机常在三个及以上账簿桶之间维护总量守恒（`f_1 + f_2 + ... + f_k`，`k >= 2`）：

- **Stage 0 规范化（`surface_desugarer.rs`）**：
  1. 校验每个 `f_i` 均解析至所属状态实体的已声明数值状态字段（未知字段失效封闭并报告 `E-VER-UNKNOWN-STATE-FIELD` 与精确 `GFTSPAN2` 跨度）。
  2. 将 N 元守恒子句脱糖为确定性左结合规范守恒和 `(((f_1 + f_2) + ...) + f_k)`，并附带精确字段集合签名 `BTreeSet<FieldId>`，不新增任何 Wall 2 内核推理规则。
- **Stage 5 Wall 2 VCGen 与反例联动**：
  - 对每个携带警卫 `guard(s, args)` 的状态跃迁，`vcgen_wall2_certifier` 生成最弱前置条件证明义务：
    $$\text{guard}(s, \text{args}) \implies \sum_{i=1}^{k} f_i(s') = \sum_{i=1}^{k} f_i(s)$$
  - 已消解义务编译为 `GFC1 v2` 线性算术证明步骤，由 `gift-kernel-checker` 实机核验（零 `GfcRule::TrustHole`）。
  - 任一多方失衡跃迁均失效封闭并报告 `E-VER-CONSERVATION-VIOLATED`，给出精确差额与具体状态反例。
  - `spine_design_dst_verifier.rs` 在每步 `SplitMix64` 仿真跃迁后求值相同的 N 元守恒和，确保静态证明与动态仿真 100% 一致。

### 5.2 全程序可达性与零 `#[allow]` 卫生通道（`spine_deadcode_hygiene_pass.rs`）

生成的 Rust-0 代码 **MUST** 凭借洁净的代码生成本身通过 `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings`，**MUST NOT** 使用 `#[allow(dead_code)]`、`#[allow(unused_variables)]`、`#[allow(unused_mut)]` 或 `#[allow(warnings)]` 抑制警告：

- 基于 `BTreeMap`/`BTreeSet` 在 Stage 4 `SsaMir` 上构造完整调用图、类型引用图与状态跃迁图。
- 以公开导出符号与入口 `main` 为根执行可达性分析，在 Stage 6A 发射前裁剪不可达私有辅助函数、未引用局部绑定与冗余 `mut` 修饰符。
- 断言发射产物 `src/lib.rs` 与 `no_std_core.rs` 中零出现 `#[allow(`，支撑 `rust_codegen_quality_auditor.rs` 第 8 项门禁（`10,000 bps`）。

### 5.3 静态单态化效应行证据传递（`spine_effect_evidence_verifier.rs`）

Zone A 与 `#![no_std]` 目标禁止堆分配闭包与特征对象虚表。`spine_effect_evidence_verifier.rs` 跨 Stage 3–6A 强制实施 **100% 静态单态化证据传递**：

- 每个多态效应行 `<E>` 在 Stage 4 单态化期间于调用点特化为零尺寸或栈分配的具体处理器证据结构体，以值或 `&mut` 引用传递。
- 扫描 Stage 4 单态化 MIR 与 Stage 6A/6M 发射的 Rust 代码，拒绝任何 `dyn `、`&dyn `、`Box<dyn `、`Arc<dyn ` 或 `Rc<dyn ` 出现（`E-EFF-DYNAMIC-DISPATCH-FORBIDDEN`），并在 `RustQualityAuditReport` 中认证 `zero_dyn_dispatch == true`。

### 5.4 Rust-0 与 `#![no_std]` 实机双路 `rustc` 门禁（`spine_nostd_live_verifier.rs`）

`spine_nostd_live_verifier.rs` 调用**宿主实机 `rustc` 编译器**，作为原生 Rust-0 与嵌入式 `#![no_std]` 产物的强制验证门禁：

| 验证分支 | 精确 `rustc` 调用命令 | 强制验证属性 |
| :--- | :--- | :--- |
| **分支 A — 原生 Rust-0 库** | `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` | `#![forbid(unsafe_code)]`、零 `#[allow(...)]`、零 `dyn`、零警告、`10,000 bps` 质量审计通过 |
| **分支 B — 嵌入式 `#![no_std]` 核心** | `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings`（带 `#![no_std]` 属性且无 `extern crate alloc`） | `#![no_std]` + `#![forbid(unsafe_code)]`、零 `std::` / `alloc::` 导入、`PTR=4` 目标派生静态栈界证明（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式档位示例 `max_stack_bytes_ptr4 <= 16_384`）、`EMBEDDED_OUTBOX_CAPACITY = 16`、零警告 |

### 5.5 多文件工作区、对抗性词法/语法模糊测试与自验证套件

1. **多文件工作区组合模糊器（`spine_workspace_fuzzer.rs`）**：基于 `SplitMix64` 确定性合成 3–5 模块的 DAG 工作区（线性链、菱形 DAG、跨模块导入与可见性边界）及对抗性变异体（`E-PKG-CYCLE`、`E-PKG-PRIVATE-ITEM`、`E-PKG-UNKNOWN-MODULE`、`E-PKG-DUPLICATE-IMPORT`），强制验证三路逐比特等价（`compile_workspace_spine` == `run_workspace_on_vm` == 实机 `rustc -O3 -D warnings`）。
2. **对抗性词法/语法变异模糊器（`adversarial_lexer_parser_fuzzer.rs`）**：确定性生成 500 组恶意输入（截断 UTF-8、NUL/控制字节、未闭合字面量/注释、深层定界符嵌套、违规 `@` 词元与畸形子句），覆盖 `error_recovering_cst`、`surface_desugarer` 与 `spine_stage1_cst_hir`。**硬不变量**：`500/500` 用例均须确定性终止，`0` panic、`0` 栈溢出并输出结构化 `UnifiedDiagnostic`。
3. **标杆蓝图自验证套件（`spine_self_host_suite.rs`）**：对 `examples/blueprints/` 标杆系统执行全 6 阶段验证、质量审计、证明擦除、多目标发射、实机 `rustc`（`Rust-0` + `#![no_std]`）、5,000 步 DST、Salsa `GFI1` 早停及二进制线协议包（`GFTSPAN2`/`GFI1`/`GFC1 v2`）核验。

---

## 6. 全特性交叉与可复现验证门禁

集成测试套件（`crates/gift-cli/tests/integration/main.rs`）闭合跨模块泛型、规范格式化、LSP 跨度、MUS 诊断、线协议防篡改与可复现构建在不可旁路 6 阶段单主干上同时交互的验证边界。

### 6.1 跨模块泛型传播（`spine_workspace_compiler.rs` + `spine_workspace_fuzzer.rs`）

- 上游模块经拓扑 Kahn-DAG 工作区链接器导出公开泛型函数与参数化记录，并强制实施三级可见性（`Private < PubPkg < Pub`；越权访问失效封闭并报告 `E-PKG-PRIVATE-ITEM`）。
- 下游模块在 Stage 3 THIR 与 Stage 4 MIR 降级前，通过自底向上不动点单态化将导入泛型实例化为满足 `-D non_snake_case` 的确定性具体符号（`_mono_`），保留 `Copy` 值语义与精确 `GFTSPAN2` 源跨度。

### 6.2 12 维主组合模糊测试器（`spine_everything_master_fuzzer.rs`）

`spine_everything_master_fuzzer.rs` 在每个确定性 `SplitMix64` 用例中同时组合 12 个正交编译维度：(1) 经 Wall 2 `GFC1` 实机核验的 N 元守恒状态机，(2) 嵌套泛型函数，(3) 泛型记录与单元枚举，(4) `|>` 管道，(5) `A | B` 或模式，(6) 记录更新，(7) 定点 `Decimal` 与 `Duration`，(8) 带精确 `wcf_upper` 燃料上界的有界 `for` 循环，(9) `std.*` 导入，(10) 受检算术与复合 `when a && b` 警卫，(11) 无损 UTF-8 `String` 相等性（`VmVal::Str`），以及 (12) 三引擎单主干闭环（Wall 2 `GFC1` + Stage 6A 实机 `rustc -O3 -D warnings` + Stage 6B `gift-vm`）。每个综合用例 **MUST** 以 `0` panic、`0` 静默兜底、`0` `rustc -D warnings` 告警及 Rust-0/VM 逐比特等价完成。

### 6.3 格式化幂等性、LSP 跨度界限、MARCO MUS 与线协议防篡改门禁

- **规范格式化幂等性（`spine_fmt_idempotence_fuzzer.rs`）**：执行 `300+` 确定性用例，验证 $\text{fmt}(\text{fmt}(x)) \equiv \text{fmt}(x)$、Stage 6A Rust-0 逐字节一致（`rust0(x) == rust0(fmt(x))`）以及 Stage 6B `gift-vm` 逐比特等价（`vm(x) == vm(fmt(x))`）。
- **LSP 与 `GFTSPAN2` 跨度界限（`spine_lsp_trace_fuzzer.rs`）**：通过 `giftc lsp` 与 `GFTSPAN2` 编解码驱动 `250` 组用例，强制 `start_byte <= end_byte <= src.len()` 落于合法 UTF-8 字符边界，且对截断/输入中编辑保持 `0` panic。
- **MARCO MUS 与 8/8 前缀修复收敛（`spine_diagnostic_mus_minimizer_verifier.rs`）**：核验不可约极小不可满足核，并确认机械应用 `fix_hint` 编辑可使全部 `8/8` 诊断前缀收敛回零警告 Rust-0。
- **SHA-256 置换不变可复现构建与线协议篡改检测（`spine_repro_determinism_verifier.rs`）**：在固定 `SOURCE_DATE_EPOCH` 下运行 `180` 组多文件工作区置换构建并断言 `zero_sha256_drift == true`，同时对 `GFTSPAN2`/`GFI1`/`GFC1 v2` 施加 `150+` 字节级损坏变异并断言 `false_accepts == 0`。

### 6.4 单主干构建与验证门禁总表

> 实时仓库计数与当前测试通过统计由 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 统一维护；形式化证明义务（`G-01`..`G-20`）由 [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md) 唯一拥有；v0.1 纵向单主干验收项由 [`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md) 追踪。

| 验证门禁轴 | 目标 Rust 模块 / CLI 入口 | 强制验收标准 |
| :--- | :--- | :--- |
| **组合、人体工学与 12 维主模糊器** | `combinatorial_fuzzer.rs`、`spine_everything_master_fuzzer.rs` | `0` panic、`0` 静默兜底丢弃、`100%` 三路等价（`gift-vm` == 实机 `rustc -O3 -D warnings`） |
| **多文件工作区与对抗性词法/语法模糊器** | `spine_workspace_fuzzer.rs`、`adversarial_lexer_parser_fuzzer.rs` | Kahn DAG 泛型与状态机工作区通过三路预言机（`0` 等价偏差）；`500/500` 恶意解析变异以 `0` panic 终止 |
| **65 码诊断宪法与 MARCO MUS 修复收敛** | `diagnostic_mutation_suite.rs`、`spine_diagnostic_mus_minimizer_verifier.rs` | `65/65` 诊断码覆盖 `8/8` 前缀；`0` 禁用术语泄露；有效 SARIF 2.1.0；`8/8` 前缀机械修复收敛至洁净 Rust-0 |
| **Rust 2024 代码质量、卫生与静态证据** | `rust_codegen_quality_auditor.rs`、`spine_deadcode_hygiene_pass.rs`、`spine_effect_evidence_verifier.rs` | `quality_score_bps == 10_000`（`8/8` PASS）；`0` `#[allow(...)]`；`0` `dyn` 分派（`zero_dyn_dispatch == true`）；`erased_sites > 0`；`0` `TrustHole` |
| **实机双路 `rustc`（`Rust-0` + `#![no_std]`）与多目标** | `spine_nostd_live_verifier.rs`、`spine_multitarget_emitter.rs` | Rust-0 与 `#![no_std]`（满足目标派生静态栈界，嵌入式 `PTR=4 <= 16 KiB` 档位示例、零 `std`/`alloc`）均通过实机 `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings`；`wasm32-wasip2` WIT（`zero_wasi_default_deny: true`） |
| **N 元守恒 Wall 2 + DST 与 Salsa `GFI1` 早停** | `vcgen_wall2_certifier.rs`、`spine_design_dst_verifier.rs`、`spine_incremental_salsa_bridge.rs` | `k >= 3` 守恒通过 Wall 2 `GFC1` + `100` 种子 × `50` 步（`5,000` 跃迁）DST；函数体局部编辑触发逐比特 `GFI1` 早停 |
| **格式化幂等性与 LSP `GFTSPAN2` 跨度界限** | `spine_fmt_idempotence_fuzzer.rs`、`spine_lsp_trace_fuzzer.rs` | `300+` 用例满足 `fmt(fmt(x)) == fmt(x)` 且 Rust-0/VM 零漂移；`250/250` LSP 与 `GFTSPAN2` 跨度处于合法 UTF-8/行列界限内 |
| **可复现构建、线协议防篡改与三引擎跨 Crate 闭环** | `spine_repro_determinism_verifier.rs`、`giftc cross-crate`、`spine_self_host_suite.rs` | `180/180` 置换构建 `0` SHA-256 漂移；`150+` 线协议篡改变异 `false_accepts == 0`；三引擎闭环 `100%` 逐比特一致 |

---

## 7. 退役与发布验证准则

仅当同时满足以下全部条件时，历史路径方可在 **§4.2** 与 [`docs/archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md) 中标记为已退役（`[x]`），并锁定发布基线：

1. `gift-cli` 全部生产调用点均不再直接调用任何历史旁路路径。
2. 全部工作区测试（`gift-v1-frontend`、`gift-kernel-checker`、`gift-vm`、`gift-cli`、`diagnostic_mutation_suite.rs`、`spine_self_host_suite.rs` 与统一 CLI 集成测试 `crates/gift-cli/tests/integration/main.rs`）均经由单主干以 `0` 错误、`0` 警告通过。
3. **§6.4** 所列全部验证门禁与 [`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md) 验收项均满足 `0` panic、非法输入证明级拒绝、Rust-0 与 `#![no_std]` 实机 `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` 零警告通过、零 SHA-256 漂移、零线协议误接收与三引擎逐比特等价。
4. [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md)、[`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)、[`docs/adr/`](../adr/README.md)、[`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)、[`docs/architecture/ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md)、[`docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md)、[`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)、[`docs/archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md) 与本文档经 `giftc docs-sync --verify-ssot .` 及 `python3 scripts/check_ssot.py` 保持零架构漂移。

---

## 8. 单语言收敛与 `[INTERNAL COMPATIBILITY IR]` 边界（`ADR-054` / `ADR-072` / `ADR-073`）

- **唯一面向用户表层语言**：全部面向用户的工作流统一针对 Gift 的 **P-1 零重载 22 词拐点（`ADR-072`）**，实施单一 `{ ... }` 块定界、严格 `LValue` 跃迁（`<-`/`+=`/`-=`）、零 `@`/`;`/`/*` 词元与 0 冲突 LL(1) + Pratt 解析；规范定义见 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md)、[`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md) 与 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)，并由 [`proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`](../../proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean) 提供机器核验。
- **混合自举三区边界锁定（`EB-2` · `ADR-073`）**：编译器自举演进严格受 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 的 `EB-2` 混合分区约束（Zone A `core_m0` 约 60% / Zone B `dist_m2` 约 30% / Zone C `app_host` 约 10%，见 **§1.6** 与 [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) **§4.4**），并按 [`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md) 推进 v0.1 纵向单主干落地。
- **历史核心 IR 降级**：`crates/gift-v1-frontend` 内仍保留的 7 项历史内部解析形式（`fn`/`design`/`spec`/`let`/`var`/`+?`）严格限定为统一前端过渡期的 **`[INTERNAL COMPATIBILITY IR]`**，**MUST NOT** 作为第二套用户语言暴露。
- **显式 v1.1 长期扩展边界（`[Tier-B]`）**：(1) 递归载荷代数数据类型（Zone A 采用 `BoundedArena` / Zone B 采用 `AutoBox`）；(2) 捕获闭包与动态局部效应处理器；(3) 异步 `PersistedCps<S>` 运行时；(4) 外部 Z3/cvc5 SMT 工作进程池的多求解器扩展（基础 SMT 常驻池与 Alethe→`GFC1` 桥接已落地，见 **§9**）；(5) Zone B/C 真实网络/WAL/OTLP/PubGrub 宿主适配器（详见 [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) **§11**）。

---

## 9. 当前单主干与配套生态落地状态

以下条目记录当前基线在单主干编译器、宿主协议适配、标准库、混合自举与评测套件上已落地的工程边界，均受前文不可旁路约束、Wall 2 零 `GfcRule::TrustHole` 基线与全仓 P-1 静检门禁约束：

| 落地子系统 | 所在路径 / 边界 | 当前工程状态 |
| :--- | :--- | :--- |
| **真强类型 `Program` IR 6 阶贯通** | `crates/gift-v1-frontend`（Stage 1–6 主干） | Stage 1–6 单主干已贯通真强类型 `Program` IR 载荷流转，消除中间阶段字符串回退拼接，保持类型、效应与 `GFTSPAN2` 跨度连续性。 |
| **LSP stdio JSON-RPC** | Zone C 宿主适配层（`giftc lsp`） | 已落地基于标准输入/输出（`stdio`）的 JSON-RPC 2.0 协议传输与请求分发，直接复用单主干诊断与 `GFTSPAN2` 源码定位。 |
| **SMT 常驻池 + Alethe→`GFC1`** | Zone C 求解器适配 + Zone A `gift-kernel-checker` | 已落地有界 SMT 常驻工作进程池及 Alethe 证明项至 `GFC1` 证书转换桥接；外部求解产物须经 Zone A Wall 2 独立核验，不扩大 TCB 且维持零 `GfcRule::TrustHole`。 |
| **`std/` 核心 7 模块** | [`std/README.md`](../../std/README.md) | 已落地采用 P-1 零重载 22 词语法编写的核心 7 模块标准库源码，并纳入 `scripts/check_examples_p1.py` 全仓正向 `.gift` 零违规门禁。 |
| **`compiler/` 混合自举源码** | [`compiler/README.md`](../../compiler/README.md) | 已落地遵循 `EB-2` 三区切分（`ADR-073`）的 `.gift` 混合自举源码，同步纳入 `scripts/check_examples_p1.py` 静态门禁校验。 |
| **`Gift-Eval-50` 套件** | [`tests/eval/README.md`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/tests/eval/README.md) | 已建立 `Gift-Eval-50` 端到端评测套件，用于系统化回归评估单主干编译、形式化验证、证明级诊断与代码生成质量。 |
### 9.1 `ADR-074` 语法升级与常驻 LSP 联想恢复索引

- **`ADR-074` 语法精炼与十域图谱索引**：6 项人类/AI/编译器三方双赢表层语法优化在 Stage 0–2（`unified_lexer.rs`、`unified_cst.rs`、`surface_desugarer.rs`）完成规范化降级，保持 P-1 零重载 22 词表、LL(1) 零冲突及零 Wall 2 TCB 扩充；完整裁决与十域范式见 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 与 [`docs/guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](../guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md)。
- **常驻 LSP 联想、容错恢复与有界内存索引**：`giftc lsp`（`crates/gift-cli/src/lsp/server.rs`）结合 `error_recovering_cst` 与增量 Salsa/`GFI1` 缓存实现编辑态容错恢复与实时符号联想补全，直接共享前端唯一预导入符号表 `CORE_P1_PRELUDE_SYMBOLS`，并对文档缓存与诊断索引实施显式有界内存回收；工具链规约见 [`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md)，双向需求追溯见 [`docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md`](../governance/REQUIREMENTS_TRACEABILITY_MATRIX.md)（`GIFT-REQ-SYN-04`、`GIFT-REQ-LSP-01`、`GIFT-REQ-STD-01`）。
