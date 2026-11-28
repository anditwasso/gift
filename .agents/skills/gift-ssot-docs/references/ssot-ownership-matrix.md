# Gift 单一归属概念矩阵与四层文档边界

本参考手册汇总 Gift 单体仓库的正交四层文档边界与全仓概念唯一归属（Single-Owner SSOT）矩阵，作为 `docs/spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md`（`SPEC-INFO-02`）与 `docs/GOVERNANCE.md` 的快捷查询索引。

## 1. 四层单向权威边界

| 层级 | 名称 | 路径范围 | 编辑权限 | 反向依赖规则 |
| :--- | :--- | :--- | :--- | :--- |
| **Layer 0** | 机器可执行真源 | `Cargo.toml`、`BOUNDARY_MANIFEST.json`、`docs/spec/ref/`、`contracts/`、`proofs/lean4/` | 仅随代码/证明变更原子修改 | 最高裁决层，不依赖任何 Markdown 文档 |
| **Layer 1** | 人工编写规范与现行裁决层 | `docs/spec/*.md`、现行 `docs/adr/*.md`、`docs/GOVERNANCE.md`、`docs/governance/*.md` | 人工评审修改；已取代 ADR 移入只读 `docs/adr/superseded/` | 仅引用 Layer 0，严禁硬编码易失统计计数 |
| **Layer 2** | 自动指标快照与投影层 | `docs/generated/SSOT_METRICS_SNAPSHOT.md`、`proofs/THEOREM_INDEX.md`、`docs/MASTER_STATUS_TABLE.md`、`llms.txt`、`docs/.sync_lock.json` | 仅由 `scripts/gen_ssot_projections.py` 或 `giftc docs-sync` 确定性生成 | 派生自 Layer 0/1，禁止手工篡改统计数字 |
| **Layer 3** | 只读派生工程视图层 | `docs/generated/views/`、`docs/generated/contracts/` | 全量机生（`linguist-generated=true`），可随时销毁重建 | 严禁被 Layer 0/1/2 反向引用或依赖 |

## 2. 概念唯一归属矩阵（Single-Owner Concept Matrix）

全仓每个注册表、主表与核心定义仅允许存在唯一权威文件；其他文档必须通过相对路径链接引用，严禁镜像复制整表：

| 概念 / 注册表 / 主表 | 唯一权威归属文件 | 层级 |
| :--- | :--- | :---: |
| 11-Crate 工作区成员、版本真源（`0.1.0`）与 DAG 边界 | `Cargo.toml`、`BOUNDARY_MANIFEST.json` | Layer 0 |
| P-1 22 词词表、80 词元与禁用记号（`;`/`/*`/`@`/`?.`） | `docs/spec/ref/tokens.json` | Layer 0 |
| 150 条 0 冲突闭合 LL(1) 文法 | `docs/spec/ref/grammar.ebnf` | Layer 0 |
| `std.*` 标准库签名与分期切线 | `docs/spec/ref/stdlib.sig`、`std/*.gift` | Layer 0 |
| 全工具链结构化错误码与修复建议 | `docs/spec/ref/diagnostics.json` | Layer 0 |
| 10 种活跃/辅助 + 1 种预留二进制线格式与 22 域分离标签 | `docs/spec/ref/wire_formats.schema.json` | Layer 0 |
| Lean 4 形式化证明库（`-35.6%` 精简后 `1,434` 条实质定理、68 叶模块、0 `sorry`）、三公理审计与黄金向量入口 | `proofs/lean4/Gift.lean`、`proofs/lean4/Audit/AxiomCheck.lean`、`proofs/lean4/Audit/GoldenVectors.lean` | Layer 0 |
| 全局宪法参数与冻结数值总账 | `docs/spec/00_CONSTITUTION_AND_NUMBERS.md` | Layer 1 |
| 45 条全域强制规则与强控矩阵 | `docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md` | Layer 1 |
| 四阶段闭环软件工程主循环规范（`SPEC-WORKFLOW-01`） | `docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md` | Layer 1 |
| 43 项国际与工程标准合规矩阵（`WS-01..WS-43`） | `docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md` | Layer 1 |
| 诚实边界与可判定性宪法（`Law 1`–`5`、`HB-01`–`08`） | `docs/spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md` | Layer 1 |
| 外部仓库语义提升与影子对拍边界 | `docs/spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md` | Layer 1 |
| Rust-0 与独立最小 Wall 2 TCB 宪法 | `docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md` | Layer 1 |
| 词法、CST、模块、语义、CLI/LSP、UI 边界规范 | `docs/spec/M1_LEXER_PHYSICAL.md` .. `M6_UI_CLIENT_BOUNDARY_PASS5.md` | Layer 1 |
| 16 单元证明矩阵与 `T-01..30` 理论主表 | `docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md` | Layer 1 |
| 架构决策谱系与取代关系总表 | `docs/adr/ADR_LINEAGE_MASTER.md` | Layer 1 |
| 单主干编译器架构、工程拓扑蓝图与第 13–14 节（`L1`–`L7` 代码布局/永恒语义命名律 + 10-Pillar 宪法） | [`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../../docs/architecture/ARCHITECTURE_STANDARD.md)、`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md` | Layer 1/3 |
| `giftc` CLI 子命令与退出码参考（53 子命令含 3 闭环命令） | `docs/reference/CLI_REFERENCE.md` 及 `docs/reference/cli/*.md` | Layer 1/3 |
| 实时工作区与 Lean 定理统计快照 | `docs/generated/SSOT_METRICS_SNAPSHOT.md`、`proofs/THEOREM_INDEX.md` | Layer 2 |

## 3. 单语权威入口与 Diátaxis 分层规则

- **英文文件集合**：`README.md`（唯一根入口）、`LICENSE`、`NOTICE`、`CITATION.cff`、`.github/SECURITY.md`、`.github/CODE_OF_CONDUCT.md`、Rust/Lean 源码内技术注释。
- **中文文件集合**：`PROJECT_STATUS.md`、`docs/spec/`、`docs/adr/`、`docs/architecture/`、`docs/guides/`、`docs/reference/`、`docs/governance/`（不保留平行双语镜像文件）。
- **零孤儿可达性与 `28/28` 机械门禁**：`docs/` 下全部活跃文档必须从 `docs/README.md` 可达且零断链，全仓须通过 `scripts/check_ssot.py` `28/28` 机械门禁（含 `Check 25` `11/11` 零 panic crate 与 `Check 27–28` `L1`–`L7` + 10-Pillar 宪法校验）。
