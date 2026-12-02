> **语言**: [English](../../../../diagrams/README.md) | **简体中文**

# Gift 架构图谱（G01–G30）

本目录收录 Gift 经源码版本控制的精选可视化架构图体系。全部 30 张架构图均以纯文本、纯英文 Mermaid（v10/v11）源码维护于 [`mmd/`](../../../../diagrams/mmd/)，并由 [`scripts/render_and_verify_diagrams.py`](../../../../../scripts/render_and_verify_diagrams.py) 自动校验。

## 全部 30 张架构图总索引（L0–L4）

完整的 L0–L2 架构图规范、节点预算与源锚点维护于 [架构图目录（L0–L2）](../../../../diagrams/DIAGRAM_CATALOG_L0_L2.md)。

### L0 · 入口、心智模型与全局域闭合（G01–G04、G29）

- [`G01` — Gift 全景架构（单一主干、双墙架构与 96 模块 Lean 4）](../../../../diagrams/mmd/G01_hero_architecture.mmd)（`flowchart TB`）— 目标文档：`README.md`
- [`G02` — 选择性控制三分法（Partition A / B1–B3 / C）](../../../../diagrams/mmd/G02_selective_control_tripartition.mmd)（`flowchart LR`）— 目标文档：`README.md`、`docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`
- [`G03` — 认知税与形式化保证四象限（C / Rust / Go / Python / Gift）](../../../../diagrams/mmd/G03_cognitive_tax_quadrant.mmd)（`quadrantChart`）— 目标文档：`docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`、`docs/guides/POLYGLOT_MIGRATION.md`
- [`G04` — 五分钟开发者工作流（`check -> run -> inspect -> build -> verify -> eject`）](../../../../diagrams/mmd/G04_quickstart_workflow.mmd)（`flowchart LR`）— 目标文档：`docs/tutorials/QUICKSTART.md`、`docs/reference/CLI_REFERENCE.md`
- [`G29` — 全球十大行业零关键字域闭合（`D01`–`D10`，`+0` 关键字 / `+0` Wall 2 SLOC）](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd)（`flowchart TB`）— 目标文档：`docs/domains/README.md`、`docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`、`docs/architecture/README.md`

### L1 · 语言表面与核心代数（G05–G09）

- [`G05` — 4+1 正交核心代数（`λ_GUA`）与三条规范桥接律](../../../../diagrams/mmd/G05_lambda_gua_algebra.mmd)（`flowchart TB`）— 目标文档：`spec/00_CONSTITUTION_AND_BOUNDARIES.md`、`docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`
- [`G06` — 三区反链（`Z_A <: Z_B <: Z_C`）与冻结 ABI 接缝 S1–S5](../../../../diagrams/mmd/G06_three_zone_antichain_seams.mmd)（`flowchart TB`）— 目标文档：`spec/00_CONSTITUTION_AND_BOUNDARIES.md`、`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`
- [`G07` — 可弹出 Rust 2024 三区工作区隔离边界](../../../../diagrams/mmd/G07_rust2024_ejectable_workspace.mmd)（`flowchart TB`）— 目标文档：`docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md`、`docs/adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md`
- [`G08` — 冻结 21 词 LL(1) 词法分析器、确定性 ASI 与无损 CST 流水线](../../../../diagrams/mmd/G08_frozen_21word_lexer_cst.mmd)（`flowchart LR`）— 目标文档：`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`、`docs/guides/AUTHORING_IDIOMATIC_GIFT.md`
- [`G09` — 五轴负向能力格（`B^5`）与 `Outcome4` 恢复半格](../../../../diagrams/mmd/G09_cap_lattice_outcome4.mmd)（`flowchart LR`）— 目标文档：`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`、`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`

### L2 · 编译器主干、内存、Wall-2 TCB 与 MECE 宪法（G10–G14、G30）

- [`G10` — 单一主干 `UpqModule` 编译流水线与三通道代码生成](../../../../diagrams/mmd/G10_single_spine_pipeline.mmd)（`flowchart TB`）— 目标文档：`ARCHITECTURE.md`、`docs/architecture/README.md`
- [`G11` — Wall 1 与 Wall 2 四门禁 12 微核零信任数据流（`GFC3-v1`）](../../../../diagrams/mmd/G11_wall1_wall2_gfc3_dataflow.mmd)（`flowchart LR`）— 目标文档：`TRUST_BOUNDARY.md`、`spec/06_VERIFICATION_AND_WALL2_TCB.md`
- [`G12` — MVS-2a 三态单调 Perceus `rc_word` 状态机](../../../../diagrams/mmd/G12_mvs2a_perceus_state_machine.mmd)（`stateDiagram-v2`）— 目标文档：`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`
- [`G13` — 五核代数压缩映射（K1–K5）](../../../../diagrams/mmd/G13_five_kernel_algebra_map.mmd)（`flowchart LR`）— 目标文档：`docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`、`docs/architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`
- [`G14` — IR 降级、`ReprSynth` 窄化与 `GFTSPAN1` 双向可追溯性](../../../../diagrams/mmd/G14_ir_gftspan1_traceability.mmd)（`flowchart TB`）— 目标文档：`spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`、`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`
- [`G30` — 双轴 MECE 概念边界宪法（10 大支柱：包含闭包 × 内在闭包）](../../../../diagrams/mmd/G30_mece_boundary_constitution.mmd)（`flowchart TB`）— 目标文档：`docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`、`ARCHITECTURE.md`、`GOVERNANCE.md`

### L3 · 形式化证明、验证与安全（G15–G21）

| 编号 | 标题 | 源码 | 图类型 | 目标文档 |
| :---: | :--- | :--- | :--- | :--- |
| **G15** | 诚实证明层级精化阶梯（`T0 -> T1 -> T2 -> T2.5 -> T3`） | [`G15_proof_tier_ladder.mmd`](../../../../diagrams/mmd/G15_proof_tier_ladder.mmd) | `flowchart TB` | `TRUST_BOUNDARY.md`、`proofs/README.md`、`docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md` |
| **G16** | 96 模块 Lean 4 依赖 DAG 与内核公理审计 | [`G16_lean4_dependency_dag.mmd`](../../../../diagrams/mmd/G16_lean4_dependency_dag.mmd) | `flowchart TB` | `proofs/README.md`、`proofs/THEOREM_INDEX.md` |
| **G17** | 单调证据格棘轮与零证明洗白 | [`G17_evidence_lattice_ratchet.mmd`](../../../../diagrams/mmd/G17_evidence_lattice_ratchet.mmd) | `flowchart TB` | `spec/06_VERIFICATION_AND_WALL2_TCB.md`、`docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md` |
| **G18** | 4 跳 × 4 公理 16 格证明闭合矩阵 | [`G18_sixteen_cell_proof_closure.mmd`](../../../../diagrams/mmd/G18_sixteen_cell_proof_closure.mmd) | `flowchart LR` | `docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md` |
| **G19** | 六大信任环（`AC-1`–`AC-6`）与深度为 2 的无环 TCB 拓扑 | [`G19_trust_cycle_breakers.mmd`](../../../../diagrams/mmd/G19_trust_cycle_breakers.mmd) | `flowchart TB` | `spec/06_VERIFICATION_AND_WALL2_TCB.md`、`TRUST_BOUNDARY.md` |
| **G20** | 安全威胁模型与纵深防御架构 | [`G20_security_threat_defense_depth.mmd`](../../../../diagrams/mmd/G20_security_threat_defense_depth.mmd) | `flowchart TB` | `SECURITY.md`、`docs/reference/SECURITY_AND_THREAT_MODEL.md`、`docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md` |
| **G21** | CALM 三层 RTT、零停机 `EpochLens` 与 6 路 DDC 自举 | [`G21_calm_epoch_and_ddc_bootstrap.mmd`](../../../../diagrams/mmd/G21_calm_epoch_and_ddc_bootstrap.mmd) | `flowchart TB` | `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`、`docs/architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md` |

### L4 · AI 协同、基准测试、卫生治理与文档信息架构（G22–G28）

| 编号 | 标题 | 源码 | 图类型 | 目标文档 |
| :---: | :--- | :--- | :--- | :--- |
| **G22** | 双轨可见性调节器与跨层因果四元组（Causal Quadruple）流 | [`G22_dual_track_causal_quadruple.mmd`](../../../../diagrams/mmd/G22_dual_track_causal_quadruple.mmd) | `flowchart TB` | `spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md`、`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`、`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md` |
| **G23** | `decide("reason")` 类型化证明空洞生命周期与消解流 | [`G23_decide_hole_workflow.mmd`](../../../../diagrams/mmd/G23_decide_hole_workflow.mmd) | `flowchart LR` | `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`、`spec/06_VERIFICATION_AND_WALL2_TCB.md` |
| **G24** | C vs. Rust vs. Gift 四维可证伪基准画像 | [`G24_four_dim_benchmarks.mmd`](../../../../diagrams/mmd/G24_four_dim_benchmarks.mmd) | `flowchart TB` | `BENCHMARKS.md`、`spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md` |
| **G25** | Salsa 增量流水线与 `GFI2-GUA` 0/1 跳早停截断 | [`G25_incremental_salsa_gfi2.mmd`](../../../../diagrams/mmd/G25_incremental_salsa_gfi2.mmd) | `sequenceDiagram` | `spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md` |
| **G26** | 测试/生产代码物理分离拓扑与 `rustfmt` 后 SLOC 门禁 | [`G26_test_code_separation_topology.mmd`](../../../../diagrams/mmd/G26_test_code_separation_topology.mmd) | `flowchart TB` | `ARCHITECTURE.md`、`CONTRIBUTING.md`、`docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md` |
| **G27** | Day-2 SRE 可观测性、`GFTREC01` 回放与绞杀者模式迁移 | [`G27_sre_observability_and_strangler.mmd`](../../../../diagrams/mmd/G27_sre_observability_and_strangler.mmd) | `flowchart LR` | `docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md`、`docs/guides/POLYGLOT_MIGRATION.md` |
| **G28** | Diátaxis 文档架构与 SSOT 导航图 | [`G28_diataxis_docs_map.mmd`](../../../../diagrams/mmd/G28_diataxis_docs_map.mmd) | `flowchart TB` | `README.md`、`docs/README.md` |

## 色彩与排版设计令牌

全部 30 张架构图均遵循色盲友好语义配色方案，在浅色与深色主题下均满足 WCAG AA（文字与背景对比度 `>= 4.5:1`）。

| 语义角色 | `classDef` 名称 | 浅色主题（填充 / 描边 / 文字） | 深色主题（填充 / 描边 / 文字） | 适用范围 |
| :--- | :--- | :--- | :--- | :--- |
| **Zone A / 纯核 / Wall 2 TCB** | `zoneA` | `#E8F5E9` / `#2E7D32` / `#1B5E20` | `#122B1A` / `#66BB6A` / `#C8E6C9` | `gift-tcb-core`、12 个微核、`core_domain`、已闭合 `T0`–`T2.5` 层级 |
| **Zone B / 编排 / 中端 IR** | `zoneB` | `#E3F2FD` / `#1565C0` / `#0D47A1` | `#0F233A` / `#42A5F5` / `#BBDEFB` | `UpqModule`、`gift-ir`、`app_workflow`、`Dst` 验证、X-Ray 轨道 |
| **Zone C / 非信任宿主 / 边界** | `zoneC` | `#FFF3E0` / `#E65100` / `#BF360C` | `#331E0B` / `#FFA726` / `#FFE0B2` | `host_runtime`、`port` FFI、`Untrusted<T>`、`Trust` 证据层 |
| **安全红线 / 失败关闭 / 禁止** | `danger` | `#FFEBEE` / `#C62828` / `#B71C1C` | `#351215` / `#EF5350` / `#FFCDD2` | 阻断证明洗白、禁止反向依赖边、破环屏障 |
| **开放缺口 / 规划中 `T3` / 虚线态** | `openGap` | `#F3E5F5` / `#6A1B9A` (dashed) / `#4A148C` | `#261333` / `#BA68C8` (dashed) / `#E1BEE7` | `T3` Charon/Aeneas 提取缺口、`decide("reason")` 空洞、ABI 接缝 |

### 排版与布局预算

- **字体栈**：节点正文使用 `14px` `Inter, ui-sans-serif, system-ui, -apple-system, Segoe UI, sans-serif`；线格式与 CLI 命令使用等宽字体（`JetBrains Mono, ui-monospace, monospace`）。
- **线宽规范**：主信任边界与 TCB 节点使用 `2px`；次级流水线阶段使用 `1.5px`；`stroke-dasharray: 5 5` 严格保留给开放缺口与虚线反馈边。
- **节点上限**：单图硬上限 **28 个核心节点**。复杂子系统按 C4 分层拆解，避免堆砌原始符号表。
- **渲染 SVG 约束**：宽高比介于 `1:2.2` 至 `2.6:1`，画布宽度 `<= 3,200 px`，单文件体积 `<= 120 KB`。
- **SSOT 锚点**：每个 `.mmd` 文件均以 `%% Source: ...` 注释开头，指向其权威规范或清单文件。

## 浅色与深色模式适配

### 在 GitHub Markdown 中嵌入

使用 GitHub 原生 `<picture>` 媒体查询语法，让读者零闪烁自动加载匹配的浅色或深色 SVG，同时链接回可编辑的 `.mmd` 源码：

```html
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/diagrams/rendered/G15_proof_tier_ladder.dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/diagrams/rendered/G15_proof_tier_ladder.light.svg">
    <img alt="Gift Honest Proof-Tier Refinement Ladder (T0 to T3)" src="docs/diagrams/rendered/G15_proof_tier_ladder.light.svg" width="920">
  </picture>
</p>
```

### CI 静态校验与双主题渲染

运行静态语法校验、零黑话检查与文档挂载校验（无需浏览器或 Node.js）：

```bash
python3 scripts/render_and_verify_diagrams.py --check
```

通过 `@mermaid-js/mermaid-cli`（`mmdc`）批量渲染浅色与深色 SVG，并强制校验画布宽度（`<= 3,200 px`）与文件体积（`<= 120 KB`）上限：

```bash
python3 scripts/render_and_verify_diagrams.py --render --check --require-rendered
```

执行 `--render` 时，脚本会自动根据上方“设计令牌”表生成 `gift-light.json` 与 `gift-dark.json` 主题配置，并将内联 `classDef` 浅色十六进制色值重映射为深色对应值后再调用透明背景的 `mmdc`。
