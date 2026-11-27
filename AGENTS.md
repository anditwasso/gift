# AGENTS.md — Gift 单一仓库代理协作规范

本文件定义所有 AI 代理与自动化协作者在 Gift 单一仓库中的强制行为准则。文中的 **MUST**、**MUST NOT**、**SHOULD** 与 **MAY** 均按 RFC 2119 规范解释。

## 1. 仓库内技能目录（`.agents/skills/`）

代理在执行对应任务前 **MUST** 优先加载并遵循 `.agents/skills/` 中对应的技能说明：

| 技能名称 | 路径 | 强制触发条件 |
| :--- | :--- | :--- |
| `gift-master-rulebook` | [`.agents/skills/gift-master-rulebook/SKILL.md`](.agents/skills/gift-master-rulebook/SKILL.md) | 执行任何跨模块设计、实现、重构、审计、测试、证明或发布任务前，加载 `SPEC-RULEBOOK-01` 七大规则域 45 条强制规则、零延期执行铁律与统一预检门禁时。 |
| `gift-compiler-dev` | [`.agents/skills/gift-compiler-dev/SKILL.md`](.agents/skills/gift-compiler-dev/SKILL.md) | 修改 `crates/` 下 Rust 2024 编译器、前端、核查器、运行时或执行工作区测试与重构时。 |
| `gift-lean-proofs` | [`.agents/skills/gift-lean-proofs/SKILL.md`](.agents/skills/gift-lean-proofs/SKILL.md) | 编写或维护 `proofs/lean4/Gift/` 67 模块全称无限空间形式化证明、执行 Lake 构建与公理审计时。 |
| `gift-spec-ssot` | [`.agents/skills/gift-spec-ssot/SKILL.md`](.agents/skills/gift-spec-ssot/SKILL.md) | 起草、融合或审计 `docs/spec/`、`docs/adr/` 与 `docs/generated/` 文档时。 |
| `gift-info-architecture-ssot` | [`.agents/skills/gift-info-architecture-ssot/SKILL.md`](.agents/skills/gift-info-architecture-ssot/SKILL.md) | 维护正交四层信息架构、概念单一归属、自动化 SSOT 投影及边缘帕累托决策协议时。 |
| `gift-release-hygiene` | [`.agents/skills/gift-release-hygiene/SKILL.md`](.agents/skills/gift-release-hygiene/SKILL.md) | 执行提交、PR、隐私路径清理、许可证合规与干净归档打包时。 |
| `gift-language-author` | [`.agents/skills/gift-language-author/SKILL.md`](.agents/skills/gift-language-author/SKILL.md) | 编写或修复 `.gift` 源码、`examples/` 正例或 `tests/` 负例夹具时。 |

## 2. 正交四层 SSOT 与边缘边界纪律（`ADR-073`）

1. **权威层级与禁止漂移手写表**：机器可读制品（`Cargo.toml`、`BOUNDARY_MANIFEST.json`、`docs/spec/ref/tokens.json`、`docs/spec/ref/grammar.ebnf`、`proofs/lean4/`）**MUST** 优先于 Markdown 散文；每个概念与主表仅允许唯一归属文件。统计指标一律引用机生快照 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](docs/generated/SSOT_METRICS_SNAPSHOT.md) 与 [`proofs/THEOREM_INDEX.md`](proofs/THEOREM_INDEX.md)（当前 11 crates、67 Lean 4 叶模块、1,705 条定理、22 关键字、150 条 EBNF 产生式），**MUST NOT** 在普通文档中手写易漂移的硬编码大表。
2. **只读投影保护**：[`docs/generated/SSOT_METRICS_SNAPSHOT.md`](docs/generated/SSOT_METRICS_SNAPSHOT.md)、[`proofs/THEOREM_INDEX.md`](proofs/THEOREM_INDEX.md)、[`docs/MASTER_STATUS_TABLE.md`](docs/MASTER_STATUS_TABLE.md) 与 `docs/generated/` 下自动生成资产 **MUST NOT** 手工编辑，须通过 `python3 scripts/gen_ssot_projections.py` 或 `giftc docs-sync` 确定性刷新。
3. **`EB-1` 表层与 `llms.txt` 契约**：依据 [`ADR-073`](docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 与设计认识论指南 [`docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)，严禁为迎合通用 LLM 预训练先验而破坏 P-1 零重载 22 关键字表层（16 全局 + 4 上下文 + 2 循环域）；[`llms.txt`](llms.txt) **MUST** 保持在 `< 450` 词/Token 预算内并与单步确定性 JSON 修复协同。
4. **`EB-2` 三区自举隔离与 `EB-3` 纵贯切线**：编译器演进 **MUST** 严格遵守 `Zone C (app_host, ~10%) -> Zone B (dist_m2, ~30%) -> Zone A (core_m0, ~60%)` 单向依赖；在 [`docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md`](docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md) 定义的 `v0.1` 五目标纵向主干全部闭合前，**MUST NOT** 向主干合入 `v0.5`/`v1.0` 横向扩张特性。

## 3. 并行隔离、诚实校验与发布卫生

1. **并行隔离与串行落盘**：并行编辑必须保持严格不重叠的文件范围；跨文件整合、静态校验与原子提交 **MUST** 串行执行。
2. **静态门禁与禁止伪造验证**：修改完成后 **MUST** 运行零外部依赖静态门禁（`python3 scripts/check_ssot.py`、`python3 scripts/check_ll1_grammar.py`、`python3 scripts/check_pareto_16cell.py`）。代理 **MUST NOT** 编造或推测未实际执行的编译、测试或证明结论；在禁止运行 `cargo`/`rustc`/`lean`/`lake` 的受限环境中 **MUST** 如实声明并提供本地复现命令。
3. **安全、证据格与公开文风**：全工作区维持 `#![forbid(unsafe_code)]`、`Draft ⊑ Guarded ⊑ Dst ⊑ Proven` 证据格序（禁止空洞证明规避）、零本机路径泄漏、零损坏内部链接与冷静严谨的公开开源学术文风；`examples/` 仅留正向程序，负向夹具置于 `tests/`。
