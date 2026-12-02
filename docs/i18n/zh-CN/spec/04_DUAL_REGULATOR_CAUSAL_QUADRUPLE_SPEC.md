> **语言**: [English](../../../../spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 04 · 双轨调节器、因果四元组协议与 AI 原生可观测性规范

> **语言 / Language**：中文（简体）| [English (Normative)](../../../../spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md)
> **说明**：本中文文档为**非规范性中文参考译本**，一切规范性定义以[英文原件](../../../../spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md)为准。

| 元数据 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-AI-SPEC-04` |
| **规范版本** | `Gift Core v1.0` / `gift.causal_quadruple.v1` / `MCP 2.0` |
| **规范状态** | `Normative / Implementation-Ready` |
| **适用范围** | `gift-ir`、`gift-syntax`、`gift-mem`、`gift-verify`、`gift-codegen`、`gift-runtime`、`gift-lsp`、`giftc` |
| **配套模式** | `spec/causal_quadruple.schema.json`（JSON Schema Draft 2020-12） |
| **配套 LLM 参考** | `llms-spec.txt`（单文件 LLM 规范与交互契约） |
| **一致性用语** | `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHALL NOT`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 架构铁律：双轨调节器与可观测性对称

Gift Core v1.0 通过**双轨调节器（Dual-Track Regulator）**架构调和两个相互竞争的工程目标——极简人类/AI 表层复杂度与完全编译器透明性：

1. **生产轨（硬隐藏）**：
   - 表层语言永久冻结为 21 个关键字（`ALL_KEYWORDS_21`：17 个全局、2 个上下文、2 个仅循环关键字），零手工位宽注解（无 `u8`/`u16` 收窄语法）、零生命周期注解、零手工引用计数或析构注解，且零冷/热段指令。
   - 机械化系统决策——Perceus 原地复用 vs. `CowFallback`、`VerifiedRange` 整数位宽合成（`repr_synth`）、结构体字段紧排、Pettis-Hansen 布局与冷错误路径外提、CALM 纪元屏障以及 Zone 桥接——均由中端 IR 与直出后端自动合成。
   - **Wall-2 TCB 失败关闭不变量**：生产发布产物（`giftc build`、`giftc verify`）`MUST` 拒绝任何未决 `OpCode::DecideHole`，`MUST` 强制执行防洗白证据格（`Proven > Dst > Trust`），且对任何 `forbid_cow_clone`（`never: CowClone`）或预算违例 `MUST` 失败关闭。
   - **编译器本体零 AI 不变量（`zero_ai_inside_compiler = true`）**：编译器前端、类型/效应/内存分析器、优化器、SMT/证明验真器与 Wall-2 TCB 微核 `MUST NOT` 包含任何神经网络权重或随机采样器。外部 LLM 与 AI 智能体仅通过结构化确定性协议（`--llm-compact`、MCP 2.0 与 `gift.causal_quadruple.v1`）在 Wall 0 之外交互。

2. **可观测性与训练轨（全息 X 光）**：
   - **可观测性对称律**：编译器在生产轨中隐藏的每项决策 `MUST` 100% 可观测、确定性，并通过 `GFTSPAN1` 与 `GFTDEC01` 精确映射回 L0 源码字节与 UTF-16 跨度。
   - **离线训练轨**：`giftc inspect --export-causal-quadruple` 发射符合 `gift.causal_quadruple.v1` 的规范 JSONL 记录，对齐四个编译期因果层 `(L0 Intent, L1 Mid-IR & Constraints, L2 Proof / MARCO MUS Counterexample, L3 Static Physical Cost Profile)`，用于确定性训练与编译器引导合成。
   - **在线交互轨**：LSP `textDocument/inlayHint`、MCP 2.0 JSON-RPC 工具与 CLI `--llm-compact` 投影**完全相同的编译器事实**（单一事实源），消除 IDE 提示、CLI 诊断与离线训练语料之间的漂移。严禁使用 CST 子串启发式替代真实编译器趟输出。

```text
                       L0 Gift Source (.gift, 21-word frozen LL(1) surface)
                                                │
                      ┌─────────────────────────┴─────────────────────────┐
                      ▼                                                   ▼
       [Production Track: Hard Hiding]                   [Observability / Training Track: Full X-Ray]
  - Zero manual bitwidth/RC/outline syntax          - GFTSPAN1 byte/UTF-16 spans + GFTDEC01 decisions
  - Automatic Perceus / IntRepr / Outlining         - LSP textDocument/inlayHint (6 projection classes)
  - Wall-2 TCB fail-closed (no DecideHole)          - First-class OpCode::DecideHole + MARCO MUS/MCS
  - Native ELF64/PE64/MachO64/Wasm32/Rust-0         - MCP 2.0 (8 structured tools) + CLI --llm-compact
                                                    - giftc inspect --export-causal-quadruple (JSONL)
```

## 2. 跨层因果四元组规范（`gift.causal_quadruple.v1`）

### 2.0 正交边界：编译期因果四元组 vs. 运行时溯源四元组

为消除编译器、MCP 与运行时工具间的模式混同，Gift 按生命周期阶段严格分离两个正交四元组：

| 概念 | 规范模式 ID | 生命周期阶段 | 精确 4 元组划分 | 权威归属 |
| :--- | :--- | :--- | :--- | :--- |
| **静态编译器因果四元组** | `gift.causal_quadruple.v1` | 编译期（离线训练 + IDE/MCP X 光） | `(L0 Intent, L1 Mid-IR & Constraints, L2 Proof / MARCO MUS, L3 Static Physical Cost)` | `spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md`、`spec/causal_quadruple.schema.json`、`crates/gift-ir/src/causal_quadruple.rs` |
| **运行时审计溯源四元组** | `gift.runtime_provenance.v1`（`GFTREC01`） | 运行时（黑匣子 + Day-2 SRE 审计） | `(Who: Principal/CapHandle, What: Effect/Outcome4, Why: Contract/CausalParentHash, When: MonotonicSeq + LogicalTick)` | `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`、`crates/gift-ops-core/src/flight_recorder.rs` |

MCP `gift.export_causal_quadruple` 与 `giftc inspect --export-causal-quadruple` `MUST` 仅发射 `gift.causal_quadruple.v1`，且 `MUST NOT` 用临时拼凑的 `Who/What/Why/When` 运行时溯源载荷替代。运行时 `Who/What/Why/When` 溯源严格归属 `GFTREC01` 黑匣子追踪（`gift-ops replay`）。

### 2.1 原子性、确定性与内容寻址

1. **原子因果单元**：每行 JSONL 代表一个原子因果单元，其 `unit_kind` 取自 `{"function", "type_layout", "port_interface", "decide_hole", "contract_obligation"}`，对应 `l0_intent.ast_kind` 取自 `{"FnDecl", "TypeDecl", "PortDecl", "DecideExpr", "ContractDecl"}`。
2. **确定性序列化**：所有序列化器（`crates/gift-ir/src/causal_quadruple.rs`，由 `giftc` 与 `gift-lsp` 共享）`MUST` 按固定规范顺序序列化对象键（使用 `BTreeMap` 或固定字段结构体；严禁依赖 `HashMap` 迭代顺序）。相同源码与编译器配置的重复运行 `MUST` 产出逐字节全等的 JSONL。
3. **确定性记录排序**：JSONL 流中的记录 `MUST` 按 `(module.uri, l0_intent.span_gftspan1.file_id, l0_intent.fn_def_id, l0_intent.span_gftspan1.byte_start, unit_kind)` 词典序排列。
4. **内容寻址 `quadruple_id`**：
   ```text
   quadruple_id = "sha256:" || lower_hex(SHA256(
       canonical_json({
           "l0_intent": ...,
           "l1_mid_ir_constraints": ...,
           "l2_proof_counterexample": ...,
           "l3_physical_cost_profile": ...
       })
   ))
   ```
5. **自包含 vs. 边车溯源**：每条记录 `MUST` 在 `span_gftspan1` 内嵌入自包含的 `byte_start`、`byte_end`、`utf16_start` 与 `utf16_end`，使离线训练管线无需查询外部文件。当启用 `--with-gftspan-sidecar` 时，导出器 `MAY` 在首行发射符合 `$defs/Gftspan1SidecarHeader` 的元数据行（`{"record_type":"gftspan1_header","gftspan1_sha256":"...","span_count":N}`）。

### 2.2 四层载荷契约

规范性机器可读模式冻结于 `spec/causal_quadruple.schema.json`（Draft 2020-12，`$id: https://gift-lang.org/schemas/causal_quadruple_v1.json`）。必需顶层节摘要如下：

| 顶层节 | 必需字段与规范不变量 |
| :--- | :--- |
| **信封（Envelope）** | `schema_version`（`"gift.causal_quadruple.v1"`）、`quadruple_id`（`sha256:<64-hex>`）、`toolchain_version`（SemVer）、`unit_kind`（`function \| type_layout \| port_interface \| decide_hole \| contract_obligation`）、`module`（`name`、`uri`、64-hex `gfi2_gua_sha256`、64-hex `gfi2_priv_sha256`、`zone` 取自 `ZoneA \| ZoneB \| ZoneC \| PolyZone`）。 |
| **`l0_intent`** | `symbol`、`fn_def_id`（`u32`）、`span_gftspan1`（`file_id`、`span_id`、`byte_start <= byte_end`、`utf16_start`、`utf16_end`）、`ast_kind`（`FnDecl \| TypeDecl \| PortDecl \| DecideExpr \| ContractDecl`）、`source_excerpt`、`declared_contracts[]`（`kind` 取自 `always \| keep \| never \| check`、`name`、`expr_src`、`span_id`）、`declared_effects[]`、`decide_hint`（`string \| null`）。 |
| **`l1_mid_ir_constraints`** | `spine_epoch`、`node_count_pre_opt`、`node_count_post_opt`、`block_count`、`opt_deltas`（`ipo_inlined`、`sccp_changes`、`gvn_eliminated`、`egraph_rewrites`、`gcm_hoisted`、`gcm_sunk`、`slp_packs`、`dce_eliminated`）、`type_refinements[]`（`node_id`、`span_id`、`surface_type`、`verified_range {min, max, proof_cert_id}`、`synthesized_repr`、`bitwidth_saved_bits`）、`perceus_decisions[]`（`node_id`、`span_id`、`opcode` 取自 `DropReuse \| ReuseConstruct \| CowCheck`、`uniqueness` 取自 `Unique \| Shared`、`strategy` 取自 `InPlaceReuse \| CowFallback`、`forbid_cow_clone`、可选 `aliasing_span_id`）、`constraints_smt[]`（`constraint_id`、`origin_span_id`、`logic`、`formula`）。 |
| **`l2_proof_counterexample`** | `verdict`（`Proven \| Refuted \| Ambiguous \| FuelExhausted \| Unchecked`）、`proof_tier`（`L2_ExportedVC \| L1_Abstract \| None`）、`gfc3_cert_sha256`（`64-hex \| null`）、`gfc3_bytes`、`vc_sha256`（`64-hex \| null`）、`obligations_total`、`obligations_proved`、`decide_resolution`（`hole_id`、`status` 取自 `None \| Unique \| Ambiguous \| Unsat \| FuelExhausted`、`unique_witness_expr`、`ambiguous_witnesses[]`）、`marco_mus`（`status` 取自 `NotInvoked \| Complete \| LimitReached \| BudgetExhausted`、`oracle_queries`、`muses[]` 含 `constraint_ids[]` 与 `source_spans[]`、`mcses[][]`、`counterexample_model`）。 |
| **`l3_physical_cost_profile`** | `target`（例如 `x86_64-linux-elf64`）、`irc_regalloc`（`k_regs`、`hit_rate_pct`、`register_assigned`、`total_values`、`spill_slots`、`actual_spills`、`moves_coalesced`）、`layout_outlining`（`ordered_blocks`、`hot_fallthroughs`、`cold_blocks_sunk`、`outlined_spans[]` 含 `block_id`、`category`、`section`、`span_id`）、`memory_footprint`（`stack_frame_bytes`、`cps_resumable`、`cps_suspension_points`、`cps_live_fields`、`cps_frame_bytes`、`struct_packing_saved_bytes`、`heap_alloc_sites`、`reuse_sites`、`cow_fallback_sites`）、`cost_bounds`（`static_cost_ticks`、`worst_case_fuel`、`calm_epoch_barriers`）。 |

### 2.3 `giftc inspect --export-causal-quadruple` CLI 与 6 阶段管线

`bin/giftc/src/main.rs` 为 `Subcommand::Inspect` 扩展以下规范性标志：

| 标志 | 类型 / 默认值 | 规范行为 |
| :--- | :--- | :--- |
| `<file.gift>` | 位置参数（必需） | 入口源文件；多模块图通过 `ModuleLoader` 展开。 |
| `--export-causal-quadruple <path\|->` | 可选路径 | 将 `gift.causal_quadruple.v1` JSONL 流式输出至 `<path>` 或 `stdout`（`-`）。 |
| `--with-proofs` | Bool（导出时默认 `true`） | 在 UNSAT 上运行真实 VC 提取、`SolverPortfolio`、`Gfc3Emitter` 与 `MarcoEnumerator`（替代 `verify_module` 中任何重言占位符）。 |
| `--strict-span-audit` | Bool（默认 `false`） | 在优化前后调用 `UpqFunctionArena::verify_span_provenance()`；若任何非合成 `UpqNode` 携带 `DebugSpan::DUMMY` 则非零退出。 |
| `--with-gftspan-sidecar` | Bool（默认 `false`） | 在首部前置引用已编码 `GFTSPAN1` 摘要与跨度计数的 `gftspan1_header` 元数据行。 |
| `--target <arch>` | 可选（默认 `elf64`） | 为 `l3_physical_cost_profile` 选择目标寄存器预算（`k_regs`）与 ABI 布局参数。 |
| `--llm-compact` | Bool（默认 `false`） | 发射面向 Token 压缩的竖线分隔检视摘要，替代人类可读散文。 |
| `--decode-spans <bin\|gftspan>` | 可选路径 | 从已编译工件或 `.gftspan` 边车解码并打印 `GFTSPAN1` 节点到源码映射表。 |

**6 阶段确定性执行管线**：
1. **L0 捕获**：`lex` -> `parse` -> 构建 `LineIndex` 与 CST 源码切片表。
2. **L1 降级与静态语义**：`lower_source_file`（保留 `OpCode::DecideHole` 与 `debug_spans`）-> `check_upq_module` -> `check_upq_function_mem`（为命中与回退同时发射结构化 `Vec<PerceusDecision>`）-> `check_upq_function_effects`。
3. **L1.5 优化与表示合成**：快照记录 `node_count_pre_opt` -> 带跨度溯源审计运行 `run_supreme_opt_stats` -> 运行 `derive_verified_ranges` + `repr_synth::synthesize_int_repr` / `synthesize_struct_repr`。
4. **L2 证明与空洞求解**：为每个 `ContractDef` 与 `DecideHoleRecord` 提取真实 VC -> 经 `SolverPortfolio` 求解 -> 为 `Proven` 项发射 `Gfc3` 证书 -> 在 UNSAT 上调用 `MarcoEnumerator::enumerate` 并经 `GFTSPAN1` 映射 MUS/MCS。
5. **L3 物理成本画像**：运行 `allocate_registers_irc`、`plan_pettis_hansen_layout`、`plan_cold_outlining`、`analyze_live_across_yield` 与静态 `CostTick`/`StackSlot` 核算。
6. **规范 JSONL 发射**：按确定性顺序排序记录，并连同 `quadruple_id` SHA-256 摘要一起发射 UTF-8 JSONL。

## 3. `GFTSPAN1` / `GFTDEC01` 线协议分离与 LSP `inlayHint` 投影

### 3.1 `GFTSPAN1` 跨度表 vs. `GFTDEC01` 编译器决策边车

`GFTSPAN1` 与 `GFTDEC01` 是严格互斥的二进制线协议格式，`MUST NOT` 共享同一魔数头：

- **`GFTSPAN1`（`crates/gift-ir/src/wire.rs` 中的 `Gftspan1Table`）**：小端布局的纯 `NodeId -> (file_id, byte_start, byte_end)` 溯源表：

| 偏移 | 大小 | 字段 | 规范定义 |
| :--- | :---: | :--- | :--- |
| `0x00` | 8 B | `magic` | ASCII `"GFTSPAN1"`（`47 46 54 53 50 41 4E 31`） |
| `0x08` | 2 B | `version` | `0x0001` |
| `0x0A` | 2 B | `flags` | Bit 0（`0x0001`）：`GFTSPAN1_FLAG_FILE_INDEX`；Bits 1..15 `MUST` 为 `0` |
| `0x0C` | 4 B | `span_count` | `N: u32` —— `DebugSpan` 条目数 |
| `0x10` | `8 * N` B | `spans` | `(start: u32, end: u32)` UTF-8 字节偏移数组 |
| `0x10 + 8 * N` | 可选 | `file_table` | 当且仅当 `flags & 0x0001 != 0` 时存在：`file_count: u32` 后接 `file_count` 个 `(file_id: u32, uri_len: u32, uri_utf8: [u8; uri_len], node_span_end: u32)` 条目 |

- **`GFTDEC01`（编译器决策边车）**：引用 `GFTSPAN1` 内 `span_id` 的专用小端流，用于承载编译器决策记录：
  `[magic: 8B "GFTDEC01"][version: u16 = 1][flags: u16 = 0][record_count: u32]([span_id: u32][decision_kind: u8 (1..=6)][detail_len: u16][detail_utf8: [u8; detail_len]])*`。
- 向后兼容：当 `GFTSPAN1` 满足 `flags & 0x0001 == 0` 时，载荷严格为 `16 + 8 * N` 字节（单文件 v1 格式）。`GFTSPAN1` 与 `GFTDEC01` 的解码器遇到非零保留标志、未知 `decision_kind`、截断载荷、`start > end` 或尾部冗余字节时 `MUST` 失败关闭。

### 3.2 优化趟跨度溯源契约

`crates/gift-ir/` 中的每个优化趟 `MUST` 在变换过程中保留 `DebugSpan` 溯源：
- **已保持的趟**：`egraph.rs`、`ipo_inliner.rs`、`sea_of_nodes_gcm.rs`。
- **强制整改的趟**：`sccp_gvn_licm.rs`、`loop_opt.rs`、`alias_escape_sroa.rs`、`structurizer.rs` 与 `opt.rs`。任何新折叠、改写、外提或下沉的 `UpqNode` `MUST` 继承源节点的 `DebugSpan`；任何由两个来源 `a` 与 `b` 合并的节点 `MUST` 赋值为 `a.merge(b)`。
- **机械化审计门禁**：`UpqFunctionArena::verify_span_provenance(&self) -> Result<(), SpanProvenanceError>` `MUST` 断言：
  1. `self.nodes.len() == self.debug_spans.len()`；
  2. 对每个非 `Nop`、非合成入口节点 `i`，`span.start <= span.end` 且 `span != DebugSpan::DUMMY`。

### 3.3 后端嵌入与运行时/工具解码

`UpqModule::encode_gftspan1(&self) -> Result<Vec<u8>, WireError>` 编码模块级跨度表。每个生产后端 `MUST` 将其嵌入或发射：

| 后端 / 目标 | 规范 `GFTSPAN1` 嵌入位置 |
| :--- | :--- |
| **ELF64**（x86-64、AArch64、RISC-V64、Cranelift ELF） | 不可分配节 `.gift_span`（`SHT_PROGBITS`，`sh_flags = 0`） |
| **Mach-O64**（AArch64/x86-64 macOS） | 节 `__GIFT,__span` |
| **PE64**（Windows） | 带 `IMAGE_SCN_MEM_DISCARDABLE` 的 `.gftspan` 节 |
| **Wasm32 / Wasm-Det** | 名为 `"gift_span"` 的 Wasm Custom Section |
| **Rust-0 弹射** | `#[doc(hidden)] pub const __GIFT_SPAN_TABLE: &[u8] = &[...];` |
| **边车输出** | `giftc build --emit-spans [path]` 写入 `<out>.gftspan` |

**消费方解码**：
- `UpqVm`（`crates/gift-runtime/`）：在任意运行时 `Trap`、`ArithFault` 或预算耗尽时，`MUST` 解码 `GFTSPAN1` 以将故障 `NodeId` 符号化为 `file:line:col`。
- `giftc inspect --decode-spans <artifact|file.gftspan>`：转储完整的已解码 `NodeId -> (file_id, byte_start..byte_end, line:col)` 表。

### 3.4 LSP `textDocument/inlayHint` 实时投影（6 类正交 `CompilerDecisionKind`）

`crates/gift-lsp/src/json_rpc.rs` `MUST` 在 `ServerCapabilities` 中声明 `inlayHintProvider: true`，且 `stdio_servers.rs` `MUST` 将 `"textDocument/inlayHint"` 分发至 `ide_features::inlay_hints(index, uri, range, config)`。所有提示 `MUST` 锚定到源自 `GFTSPAN1` 的 UTF-16 位置，与 6 变体 `CompilerDecisionKind` 枚举（`#[repr(u8)]` `1..=6`）一一映射，并在引用其他源码位置时附带结构化 Markdown `tooltip` 与可点击 `location`：

| `CompilerDecisionKind` (`u8`) | 配置键（`gift.inlayHints.*`） | 权威编译器来源 | 锚点位置 | 标签格式 | 必需 `tooltip` 因果详情 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **1. `PerceusReuse`** | `perceus` | `gift_mem::driver::check_upq_function_mem`（`Vec<PerceusProjection>`） | 修改/重构表达式末尾 | 复用：`reuse` (`TYPE`)<br>回退：`cow-fallback` | 唯一性（`Unique`/`Shared`）、对象大小与对齐；发生 `CowFallback` 时附精确 `GFTSPAN1` 位置与可点击跳转至别名点。 |
| **2. `BitWidthAndLayout`** | `bitwidth` | `gift_verify::range_cert::derive_verified_ranges` + `gift_ir::repr_synth` | 绑定或 `type` 声明行末尾 | 标量：`-> u8 [0..200]`<br>结构体：`layout: 12B (-50%)` | 已证 `[min, max]` 区间、符号性、表层类型 vs. 合成 `IntRepr`、重排后字段偏移及节省字节数。 |
| **3. `ColdOutlining`** | `outlining` | `gift_codegen::pgo_bolt_layout::plan_cold_outlining` + `plan_pettis_hansen_layout` | 冷错误/`?`/`Trap` 分支首行 | `outlined -> .text.unlikely` | 块类别（`ColdError`/`ColdTrap`）、热直落边计数与估算节省的 I-Cache 字节数。 |
| **4. `DecideHole`** | `decide` | `DecideHoleRecord` + `gift_verify::decide_solver` | `decide` 表达式之后 | 唯一：`=> <expr> (click to fill)`<br>歧义：`? ambiguous (N witnesses)`<br>不可满足：`x unsat (MUS: K clauses)` | 期望类型、活跃路径约束数、候选见证或 MARCO MUS 摘要以及 QuickFix 可用性。 |
| **5. `ZoneAndCalmBarrier`** | `zone` | `UpqNode::meta().zone()` + `EpochBarrier`/`ZoneBridge` | 跨区调用或纪元边界 | `zone-bridge` / `epoch-barrier` | 源/目标分区迁移、能力门控及 CALM 单调性状态。 |
| **6. `LinearLeaseConsume`** | `linear` | `gift_mem` NLL Place Trie / `BufLease` / `Secret<T>` | 最终线性消费站点 | `consumed (q=1)` | 线性资源种类（`BufLease`、`OneShotLease`、`Secret<T>`）、消费路径覆盖与析构点验证。 |

**噪声预算**：平凡恒等投影（例如未收窄的 `I64 -> I64`、非堆标量）默认 `MUST` 抑制。客户端 `MAY` 通过 `workspace/didChangeConfiguration` 键独立开关全部 6 类提示：`gift.inlayHints.{perceus, bitwidth, outlining, decide, zone, linear}`。

## 4. 一等 `decide` 空洞协议与 MARCO MUS 求解器

### 4.1 冻结 16B `UpqNode` 表示与第 10 张 SoA 冷侧表

严禁将 `SyntaxKind::DecideExpr` 降级为 `OpCode::Trap`。`crates/gift-ir/src/upq.rs` 与 `spec/machine/upq_spine_v1.json` `MUST` 在不改变 `size_of::<UpqNode>() == 16`（`align == 16`）的前提下将 `decide` 空洞表示为一等 IR 节点：

- **操作码**：`OpCode::DecideHole = 0x65`（`UPQ_OP_MAX_VALID = 0x65`，`UPQ_OPCODE_COUNT = 102`，族 `ProofCostInfoFlow`）。
- **标志位**：`NodeFlags::HAS_DECIDE_HOLE = 0x4000`（Bit 14；Bit 15 `RESERVED_ZERO = 0x8000` `MUST` 保持 `0`）。
- **NodeMeta**：`NodeMeta::pack(zone, UnwindTier::NoUnwind, MultGrade::Affine, OperandEnc::Inline3)`。
- **内联操作数**：
  - `a: u32` = `hole_id`（索引至 `UpqFunctionArena::decide_holes`）。
  - `b: u32` = `expected_type_id`（来自双向降级的 `TypeId`，或 `TypeId::INFER`）。
  - `c: u32` = `mode_bits`（Bit 0：`strict_mode`，在 `ZoneA` 中自动置 `1`；Bit 1：`has_hint_str`；Bits 2..31：`0`）。

**第 10 张 SoA 冷侧表（`UpqFunctionArena::decide_holes`）**：
```rust
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct DecideHoleRecord {
    pub hole_id: u32,
    pub node: NodeId,
    pub span: DebugSpan,
    pub expected_type: TypeId,
    pub strict: bool,
    pub hint: Option<String>,
    /// Active branch/contract constraints along the dominator path to this hole.
    pub path_constraints: Vec<PathConstraint>,
    /// Lexical bindings visible at the hole: (name, node_id, type_id).
    pub in_scope_bindings: Vec<(String, NodeId, TypeId)>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct PathConstraint {
    pub constraint_id: u32,
    pub origin_span: DebugSpan,
    pub polarity: bool, // true = then-branch / keep / always; false = else-branch
    pub cond_node: NodeId,
    pub source_excerpt: String,
}
```

**Wall-2 TCB 与代码生成门禁**：在 `giftc build` 或 `giftc verify` 期间，任何未决 `OpCode::DecideHole` 若抵达 `gift-tcb-core` 或 `gift-codegen` `MUST` 失败关闭并输出硬错误；`MUST NOT` 产出可执行代码或 `GFC3` 证书。

### 4.2 双向类型与路径约束降级

`FnLowerer`（`crates/gift-syntax/src/lower.rs`）`MUST` 实现 `lower_expr_with_expected(&mut self, node: &CstNode, expected: Option<TypeId>)` 并维护 `path_stack: Vec<PathConstraint>`：
- 从 `bind x: T = decide`、`fn f() -> T { decide }`、带类型调用实参 `foo(decide)` 以及 `when c { decide } else { e }` 向 `DecideExpr` 传播 `expected`。
- 进入 `when` then 分支时压入 `(cond, polarity = true)`，进入 `else` 分支时压入 `(cond, polarity = false)`，退出时弹出；在 `keep` 与 `always` 上压入持久作用域约束。
- 降级 `SyntaxKind::DecideExpr` 时，将 `path_stack` 与活跃 `scopes` 快照保存至 `DecideHoleRecord`，发射 `OpCode::DecideHole`，并返回 `(node_id, expected_ty)` 以防级联误报类型错误。

### 4.3 四态求解器与 MARCO MUS / MCS 循环

`crates/gift-verify/src/decide_solver.rs` 编排 `congruence_euf_arith`（`IdlSolver`、`EufSolver`、`NelsonOppenCombiner`）、`portfolio::SolverPortfolio` 与 `marco_mus::MarcoEnumerator` / `quickxplain`：

1. **约束编码**：将 `expected_type`、`path_constraints`、`in_scope_bindings` 与外围后置条件编码为未知量 `?h` 上带 `ConstraintId` 标签的公式 `C`。
2. **阶段 1（存在性）**：
   - 若为 **UNSAT**：调用 `MarcoEnumerator::new(MarcoConfig { max_mus: 3, max_mss: 64, prefer_maximal_seeds: true }).enumerate(&constraint_ids, &mut oracle, &mut budget)` 提取极小不可满足子集（`muses`）与极小修正子集（`mcses`）。经 `PathConstraint::origin_span` + `GFTSPAN1` 将每个 `ConstraintId` 映射回 L0 源码跨度，并发出 `E-DECIDE-UNSAT`。
   - 若为 **BudgetExhausted**：发出 `E-DECIDE-FUEL-EXHAUSTED`。
3. **阶段 2（通过阻塞子句检查唯一性）**：
   - 给定合成表达式 `e1` 的模型 `M1`，断言阻塞子句 `?h != M1` 并重新求解：
   - 若为 **UNSAT** -> **`DecideOutcome::Unique { expr: e1, proof_steps }`**：
     - LSP 发出 `CodeActionKind::QUICKFIX`（`is_preferred: true`、`MachineApplicable`），将 `decide` 替换为 `e1`。
     - `giftc fix --fill-decide` 批量填充所有唯一空洞（受 `SpecImmutableGuard` 约束）。
     - MCP `gift.solve_decide_hole` 返回精确 `TextEdit`。
   - 若为 **SAT** 且存在相异模型 `M2 != M1` -> **`DecideOutcome::Ambiguous { witnesses: [M1, M2] }`**：
     - 当 `strict == true`（Zone A 或 `--strict`）时发出 `E-DECIDE-AMBIGUOUS`，否则发出 `W-DECIDE-AMBIGUOUS`，并同时附带两个见证与缺失的区分谓词。

## 5. Salsa 2022 健全增量索引与诊断防坍缩

### 5.1 Salsa 2022 查询 DAG 与三层 `GFI2-GUA` / `GFI2-PRIV` / `GFI2-SRC` 早停

`crates/gift-lsp/src/workspace_index.rs` `MUST` 实现健全的 Salsa 2022 增量查询图（在 `industrial-lsp` 特性下由 `salsa` 支撑，在零轮子模式下由 `gift-typeck::module_graph::IncrementalDb` 支撑），并在 `giftc`、`gift-typeck` 与 `gift-lsp` 之间消费单一共享的 `crates/gift-ir/src/gfi2.rs` 摘要引擎：

1. **`#[salsa::input] SourceFile`**：`(uri, text, revision)`。
2. **`#[salsa::tracked] parse_file(file)`**：缓存 `LexOutput`、`ParseOutput`、`LineIndex`（消除逐请求 $O(N)$ 重建）以及三个正交 256-bit SHA-256 摘要：
   - **`GFI2-GUA`（`GFI2-GUA-MOD\0`）**：仅哈希导出的公开 AST/HIR 签名（可见性、名称、泛型参数、参数名/类型、返回类型、效应行、分区标签、公开 `always`/`keep`/`never` 契约、导出类型/端口/单元）。私有项、私有导入、函数体与琐碎空白/注释 `MUST` 排除在外。
   - **`GFI2-PRIV`（`GFI2-PRIV\0`）**：哈希私有项、私有导入、函数体与函数局部 `check` 断言的规范去琐碎词法单元流。空白、注释与字节偏移 `MUST` 排除在外，使格式化或注释编辑不会使白盒测试或求解器记忆化失效。
   - **`GFI2-SRC`（`GFI2-SRC-V1\0`）**：哈希精确原始 UTF-8 源码字节；仅使 `LineIndex`、`GFTSPAN1` 字节偏移与格式化投影失效。
3. **健全早停律（`EdgeKind::PublicDep` vs. `EdgeKind::WhiteBox`）**：
   - 编辑注释或空白仅改变 `GFI2-SRC`（`0` 次语义重算）。
   - 编辑私有函数体或私有导入仅改变 `GFI2-PRIV` 而保持 `GFI2-GUA` 不变（`early_cutoff_hits += 1`），仅使当前模块及其 1:1 `EdgeKind::WhiteBox` `<stem>_test.gift` 兄弟文件失效（下游 `EdgeKind::PublicDep` 零重算）。
   - 编辑任何公开参数类型、返回类型、效应行、公开契约或导出结构体字段 `MUST` 改变 `GFI2-GUA`，并通过 `RevDepCSR` 使所有传递依赖方失效。
   - 跨 CLI、LSP 与 MCP 暴露的所有摘要 `MUST` 为完整 64 位十六进制（256-bit）字符串；严禁 4 字节或 64-bit 截断。
4. **`#[salsa::tracked] lower_and_check_file(file)`**：产出 `Vec<RichDiagnostic>`（完整 `byte_span`、UTF-16 `Range`、规范 `DiagCode`、`witness`、`marco_mus`、带 `FixApplicability` 标签的 `Vec<StructuredPatch>`）以及全部 6 类 `CompilerDecisionKind` 投影与 `decide_holes`。
5. **`#[salsa::tracked] solve_file_holes_and_vcs(file)`**：在 `VerifyBudget::tier1_default()`（<= 50 ms 交互预算）下按需运行，并以 `(gfi2_priv_sha256, dep_gua_digests)` 为键记忆化。

### 5.2 `legacy_crosswalk` 诊断防坍缩与 `FixApplicability` 契约

为防止面向 AI 智能体及 SARIF/LSP 消费方发生语义失真，`crates/gift-ir/src/diag.rs` 与 `spec/machine/diagnostics_v1.json` `MUST` 强制执行两级诊断完整性与显式补丁安全性：

1. **Tier 1（立即误路由整改 —— 10 个精确 v1 目标）**：
   - `E-LEX-FORBIDDEN-AT` -> `ELexNoAt`（原误映射为 `ELexBidi`）
   - `E-SYN-FORBIDDEN-SEMICOLON`、`E-SYN-NO-SEMICOLON` -> `ELexNoSemi`（原误映射为 `ESynChainAssign`）
   - `E-SYN-FORBIDDEN-BLOCK-COMMENT` -> `ELexNoBlockComment`（原误映射为 `ESynChainAssign`）
   - `E-SYN-FORBIDDEN-OPT-CHAIN` -> `ELexNoOptChain`（原误映射为 `ESynChainAssign`）
   - `E-SYN-LOOP-CTRL-OUTSIDE-LOOP` -> `ESynLoopCtrlOutside`（原误映射为 `ESynChainAssign`）
   - `E-SYN-BIDI-TROJAN` -> `ELexBidi`（原误映射为 `ESynChainAssign`）
   - `E-MEM-STACK-OVERFLOW` -> `EMemStackBound`（原误映射为 `EMemAtomicZone`）
   - `E-MOD-WILDCARD-IMPORT-FORBIDDEN` -> `ESynWildcardImport`（原误映射为 `EVisLeak`）
   - `E-PKG-CYCLIC-DEPENDENCY` -> `EModPkgCycle`（原误映射为 `EPkgCapEscape`）
2. **Tier 2（无损子码保留与 `FixApplicability` 纪律）**：
   - 暴露 `pub fn legacy_crosswalk_detailed(raw: &str) -> Option<CrosswalkMapping>`，返回 `{ canonical: DiagCode, legacy_subcode: &'static str, exact: bool }`，在 SARIF 2.1.0 `properties` 与 `--llm-compact` 中保留 `legacySubcode`，且零冗余 `legacy == canonical` 条目。
   - 每个附带修复 `MUST` 携带显式 `FixApplicability`（`MachineApplicable | MaybeIncorrect | HasPlaceholders | Unspecified`）。仅 `MachineApplicable` 补丁可由 `giftc fix` 自动应用或在 `--llm-compact` 中以 `P|...|MachineApplicable|...` 发射，且每个补丁在写入磁盘前 `MUST` 通过 `SpecImmutableGuard`。

## 6. 完整 MCP 2.0 JSON-RPC 契约、LSP 边界与 CLI `--llm-compact` 协议

### 6.1 互斥的 LSP 3.17 vs. MCP 2.0 表层与 8 工具注册表（`crates/gift-lsp/src/mcp_bridge.rs`）

LSP 3.17（`giftc lsp --stdio`，`Content-Length` 分帧，人类 IDE 生命周期）与 MCP 2.0（`giftc mcp --stdio`，换行分隔 JSON-RPC 2.0，外部 AI 智能体交互）共享同一个 Salsa 2022 `WorkspaceIndex`，零重复语义逻辑：

- **LSP 专属方法**：`didOpen/Change/Close`、`publishDiagnostics`、`completion`（全部 58 个 `std.*` 模块）、`references`、`prepareRename`/`rename`、`codeAction`（含 `Extract Function` 与分区感知 `Auto-Import`）、`formatting`、`semanticTokens/full`。
- **MCP 专属工具**：`gift.gfi2_summary`、`gift.solve_decide_hole`、`gift.export_causal_quadruple`、`gift.apply_patch_preview`。
- **共享 SSOT 投影**：`hover`、`goto_definition` 与 `inlay_hints` 在 `WorkspaceIndex` 上执行完全相同的查询函数。

MCP 服务器 `MUST` 在单一统一的 `McpTool::ALL` 注册表中暴露全部 **8 个规范工具**，并由 `tools/list` 原样返回（禁止在 `tools/list` 中隐藏扩展工具）：

| # | 工具名称 | 输入参数（JSON） | 输出载荷契约（JSON） |
| :-: | :--- | :--- | :--- |
| 1 | **`gift.check_document`** | `{ "uri": string, "text"?: string, "include_verify"?: bool }` | `{ "tool": "gift.check_document", "uri": string, "revision": u64, "gfi2_gua_sha256": "<64-hex>", "error_count": u32, "warning_count": u32, "diagnostics": [RichDiagnostic] }`，其中每个 `RichDiagnostic` 包含 `code`、`severity`、`range`、`byte_span: [u32, u32]`、`message`、`notes[]`、`witness?`、`marco_mus?[]` 与 `machine_applicable_patches[]`。 |
| 2 | **`gift.gfi2_summary`** | `{ "uri": string }` | `{ "tool": "gift.gfi2_summary", "uri": string, "revision": u64, "gfi2_gua_sha256": "<64-hex>", "gfi2_priv_sha256": "<64-hex>", "early_cutoff_hits": u64, "dependencies": [string] }`（完整 64-hex 摘要；禁止 4 字节截断）。 |
| 3 | **`gift.hover_symbol`** | `{ "uri": string, "position": { "line": u32, "character": u32 } }` | `{ "tool": "gift.hover_symbol", "uri": string, "symbol": string, "signature": string, "effects": [string], "zone": "ZoneA\|ZoneB\|ZoneC\|PolyZone", "span_gftspan1": Gftspan1Ref }`。 |
| 4 | **`gift.goto_definition`** | `{ "uri": string, "position": { "line": u32, "character": u32 } }` | `{ "tool": "gift.goto_definition", "target_uri": string, "range": Range, "byte_span": [u32, u32], "span_id": u32 }`。 |
| 5 | **`gift.solve_decide_hole`** | `{ "uri": string, "hole_id"?: u32, "position"?: Utf16Position }` | `{ "tool": "gift.solve_decide_hole", "uri": string, "hole_id": u32, "status": "Unique\|Ambiguous\|Unsat\|FuelExhausted", "unique_patch"?: Patch, "witnesses"?: [object], "marco_mus"?: [MarcoMusEntry], "mcses"?: [[u32]] }`。 |
| 6 | **`gift.inlay_hints`** | `{ "uri": string, "range"?: Range, "categories"?: ["perceus"\|"bitwidth"\|"outlining"\|"decide"\|"zone"\|"linear"] }` | `{ "tool": "gift.inlay_hints", "uri": string, "hints": [{ "category": string, "position": Utf16Position, "label": string, "tooltip": string, "span_id": u32, "related_location"?: Location }] }`。 |
| 7 | **`gift.export_causal_quadruple`** | `{ "uri": string, "symbol"?: string }` | `{ "tool": "gift.export_causal_quadruple", "uri": string, "schema_version": "gift.causal_quadruple.v1", "quadruples": [CausalQuadrupleV1] }`。 |
| 8 | **`gift.apply_patch_preview`** | `{ "uri": string, "patches": [{ "byte_span": [u32, u32], "replacement": string }] }` | `{ "tool": "gift.apply_patch_preview", "uri": string, "before_errors": u32, "after_errors": u32, "spec_guard_blocked": bool, "remaining_diagnostics": [RichDiagnostic] }`（纯内存推演；永不写入磁盘）。 |

**规范 JSON-RPC 2.0 `tools/call` 示例（`gift.solve_decide_hole`）**：
```json
{
  "jsonrpc": "2.0",
  "id": 7,
  "method": "tools/call",
  "params": {
    "name": "gift.solve_decide_hole",
    "arguments": {
      "uri": "file:///workspace/src/ledger.gift",
      "hole_id": 0
    }
  }
}
```

### 6.2 CLI `--llm-compact` 线协议（`bin/giftc/src/main.rs`）

所有 `giftc` 诊断子命令（`check`、`verify`、`lint`、`inspect`、`build`）`MUST` 支持 `--llm-compact` 与 `--format <human|json|sarif|llm-compact>`：

- **Token 效率目标**：相比 `miette` 多行框与 SARIF 2.1.0 减少 >= 70% Token，同时 100% 无损保留诊断码、全部三种严重度（`Error`、`Warning`、`Note`）、跨度、见证、MARCO MUS/MCS 与 `MachineApplicable` 补丁。
- **行语法**（竖线 `|` 分隔，字面 `|` 转义为 `\|`，`\n` 转义为 `\n`）：
  ```text
  StatusLine  ::= "OK|" Cmd "|" Path "|fn=" U32 "|ty=" U32 "|node=" U32 "|err=0|warn=" U32
  DiagLine    ::= ("E" | "W_DIAG" | "N") "|" Path ":" L1 ":" C1 "-" L2 ":" C2 "|b" B0 ".." B1 "|" Code "|" Msg
  MarcoLine   ::= "M|mus=[" MusSpan ("," MusSpan)* "]|mcs=[" McsList "]"
  WitnessLine ::= "W|" Key "=" Val ("," Key "=" Val)*
  PatchLine   ::= "P|b" B0 ".." B1 "|" ("MachineApplicable" | "MaybeIncorrect") "|" SingleLineText
  ```
- **输出流与退出码纪律**：结构化输出 `MUST` 写入 `stdout`。退出码 `0` 表示零错误；`1` 表示用户诊断/验证失败；`2` 表示内部编译器或 I/O 故障。

## 7. 规范性合规与验证门禁

任何宣称符合 `GIFT-AI-SPEC-04` 的实现 `MUST` 通过全部五项自动化门禁：

1. **双轨不变量门禁**：`giftc build` 对任何包含未决 `decide` 的文件失败关闭；`giftc inspect --export-causal-quadruple - --strict-span-audit` 以零 `DebugSpan::DUMMY` 泄漏通过，且重复运行产出全等 SHA-256。
2. **可观测性对称 SSOT 门禁**：对任意 `.gift` 模块，LSP `textDocument/inlayHint`、MCP `gift.inlay_hints` 与 `giftc inspect --export-causal-quadruple` 上报的全部 6 类 `CompilerDecisionKind` 投影 `MUST` 100% 一致，且 `GFTSPAN1` 与 `GFTDEC01` 线记录 `MUST` 无魔数碰撞地解码。
3. **Salsa 2022 健全性红队门禁**：修改任意公开参数类型、返回类型、效应行、契约或结构体字段 `MUST` 翻转 `gfi2_gua_sha256` 并重算依赖方；仅修改私有函数体或私有导入 `MUST` 递增 `early_cutoff_hits` 且下游 `EdgeKind::PublicDep` 零重算；仅修改注释/空白 `MUST` 保持 `gfi2_gua_sha256` 与 `gfi2_priv_sha256` 均不变。
4. **诊断防坍缩与 MCP 完备性门禁**：覆盖全部旧诊断映射的单元测试 `MUST` 验证零跨子系统误路由、显式 `FixApplicability` 以及合法 SARIF 2.1.0 + `--llm-compact` 序列化；MCP `tools/list` `MUST` 广播 `McpTool::ALL` 中的全部 8 个工具。
5. **JSON Schema Draft 2020-12 门禁**：每行发射的 `gift.causal_quadruple.v1` JSONL `MUST` 通过 `spec/causal_quadruple.schema.json` 校验，零模式错误。
