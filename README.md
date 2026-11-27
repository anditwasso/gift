# Gift

Gift 是一门面向确定性执行与形式化可验证系统的编程语言及其编译器工具链。当前公共代码库暂保留于 [`https://github.com/sec-platform/sec`](https://github.com/sec-platform/sec)，后续计划更名为 `gift`。

## 核心构成

- **P-1 零重载单一表层与词典序帕累托边界**：依据 [`ADR-072`](docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-073`](docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)，语言表层锁定为 **22 关键字 P-1 零重载拐点**（16 全局 + 4 上下文 + 2 循环域，0 个 `@`/`;`/`/*` 记号，0 冲突 LL(1) 文法），通过词典序约束多目标帕累托理论锁定三项边缘边界：`EB-1`（原生语法 + `<450`-Token [`llms.txt`](llms.txt) + 单步确定性 JSON 修复）、`EB-2`（Zone A ~60% / Zone B ~30% / Zone C ~10% 混合自举三区切分）与 `EB-3`（`v0.1` 五目标纵向主干切线）。设计认识论与意图边界说明见 [`docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)。
- **Rust 2024 单主干工作区**：包含 11 个活跃 crate（实时清单见 [`Cargo.toml`](Cargo.toml) 与 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](docs/generated/SSOT_METRICS_SNAPSHOT.md)），全工作区强制启用 `#![forbid(unsafe_code)]`，覆盖数值核、线协议编解码、安全边界、静态检查核、确定性虚拟机、账本运行时、前端、独立 Wall 2 核验器（`gift-verifier`）、运维组件、`no_std` WebAssembly 客户端（`gift-client-wasm`，体积预算 `< 16 KiB`）及命令行入口 `giftc`（`gift-cli`）。
- **64 模块全称无限空间形式化证明**：[`proofs/lean4/`](proofs/README.md) 包含 64 个 Lean 4.36.0 叶证明模块（`Gift01`..`Gift64`，共 1,705 条机械化定理，完整索引见 [`proofs/THEOREM_INDEX.md`](proofs/THEOREM_INDEX.md)），保持 `0 sorry`、`0 admit`、`0 custom axiom`，涵盖 16 单元全链闭环与无限可行空间全称帕累托不可能性下界定理（`Gift59`–`Gift64` 结合 `Gift41`/`Gift42`），配备 Lake 严格构建配置与公理白名单审计（`proofs/lean4/Audit/AxiomCheck.lean`）。

## 项目状态与实施切线

仓库严格区分已实现并验证项、冻结规范文本与待闭合工程切线，所有实时统计指标以机生快照 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](docs/generated/SSOT_METRICS_SNAPSHOT.md) 为唯一权威，详细状态见 [`PROJECT_STATUS.md`](PROJECT_STATUS.md) 与 [`docs/MASTER_STATUS_TABLE.md`](docs/MASTER_STATUS_TABLE.md)：

- **静态规范、证明库与自动化门禁**：Layer 0 机读契约（[`tokens.json`](docs/spec/ref/tokens.json)、[`grammar.ebnf`](docs/spec/ref/grammar.ebnf)）、Layer 1 冻结规范与 ADR、64 模块 Lean 4 证明树以及 4 项零外部依赖 Python 静态 CI 门禁均已就位。
- **`v0.1` 五目标纵向主干切线（`EB-3`）**：前端源码（`v27_unified_lexer.rs`/`v27_unified_cst.rs`）向 P-1 22 关键字表层的对齐升级、6 项黄金坩埚样例端到端编译与 Wall 2 严格复验、64 模块 Lean 4 构建审计与 11-crate 工作区全量测试的逐项验收标准见 [`docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md`](docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md)。

## 本地验证

```bash
# 零外部依赖静态门禁（无需 Rust 或 Lean 工具链）
python3 scripts/check_ssot.py
python3 scripts/check_ll1_grammar.py
python3 scripts/check_pareto_16cell.py
python3 scripts/gen_ssot_projections.py

# 全量本地验证（静态门禁 + Rust 工作区 + Wasm 体积门禁 + Lean 4 证明与公理检查）
just verify
```

完整分步验证清单见 [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)。

## 核心入口索引

- **宪法与机读契约**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`docs/spec/ref/tokens.json`](docs/spec/ref/tokens.json)、[`docs/spec/ref/grammar.ebnf`](docs/spec/ref/grammar.ebnf)、[`BOUNDARY_MANIFEST.json`](BOUNDARY_MANIFEST.json)
- **架构决策与认识论**：[`docs/adr/README.md`](docs/adr/README.md)、[`ADR-072`](docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-073`](docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)、[`docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)
- **工程蓝图与实施清单**：[`ARCHITECTURE.md`](ARCHITECTURE.md)、[`docs/architecture/ARCHITECTURE_STANDARD.md`](docs/architecture/ARCHITECTURE_STANDARD.md)、[`docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md`](docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md)、[`docs/guides/ARCHITECTURE_RUNBOOK.md`](docs/guides/ARCHITECTURE_RUNBOOK.md)
- **实测指标、证明与手册**：[`docs/generated/SSOT_METRICS_SNAPSHOT.md`](docs/generated/SSOT_METRICS_SNAPSHOT.md)、[`proofs/THEOREM_INDEX.md`](proofs/THEOREM_INDEX.md)、[`docs/reference/CLI_REFERENCE.md`](docs/reference/CLI_REFERENCE.md)、[`llms.txt`](llms.txt)
- **目录与契约总览**：[`docs/README.md` · [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./docs/guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md) (``](docs/README.md)、[`contracts/README.md`](contracts/README.md)、[`docs/generated/README.md`](docs/generated/README.md)

## 治理、协作与安全

- **项目治理与协作**：请参阅 [`docs/GOVERNANCE.md`](docs/GOVERNANCE.md)、[`CONTRIBUTING.md`](CONTRIBUTING.md)、[`AGENTS.md`](AGENTS.md) 与 [`CHANGELOG.md`](CHANGELOG.md)。
- **安全披露与社区准则**：见 [`.github/SECURITY.md`](.github/SECURITY.md)、[`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md) 与 [`.github/SUPPORT.md`](.github/SUPPORT.md)。
