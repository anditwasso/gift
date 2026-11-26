# 历史资产归档总索引与处置台账（`docs/archive/00_ARCHIVE_INDEX.md`）

> **权威边界声明**：本仓库已完成世界标准瘦身与单一真相源（SSOT）归一。全部历史 Gift / 旧 `sec` 资产中的持久工程真理均已 **100% 提炼吸收** 至现役 Layer 1 / Layer 0 规范文档中，原始冗余草稿与旧 TS 代码已从活跃工作树剪枝并完整封存于 Git 历史（提交 `2157b750` 与 `1e1258e5`）。当前唯一规范权威见 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`docs/adr/README.md`](../adr/README.md) 与 [`docs/GOVERNANCE.md`](../GOVERNANCE.md)。

## 1. 历史资产处置总表

| 资产路径 | 历史规模 / 类型 | 处置结论 | 提炼落位（现役权威文档） | 溯源方式 |
| :--- | :--- | :---: | :--- | :--- |
| `docs/archive/sec_control_plane_design/` | 11 份控制面设计稿（850 KB） | 已剪枝归档至 Git | [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](../engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)（§8–§9） | `git show 1e1258e5:<path>` |
| `docs/开发/`、`docs/维护/`、`.documentation/` | 中文治理/维护文档与旧基线 | 已剪枝归档至 Git | [`docs/GOVERNANCE.md`](../GOVERNANCE.md) 与 [`ADR-069`](../adr/ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md) | `git show 1e1258e5:<path>` |
| `COMPILER_CONVERGENCE_LEDGER` 等 3 份过渡台账 | 过渡期工程流水账（59 KB） | 已剪枝归档至 Git | [`COMPILER_UNIFIED_ARCHITECTURE.md`](../engineering/COMPILER_UNIFIED_ARCHITECTURE.md) 与 [`ENGINEERING_ROADMAP_45_CLOSURE.md`](../engineering/ENGINEERING_ROADMAP_45_CLOSURE.md) | `git show 1e1258e5:<path>` |
| `legacy/sec-ts-control-plane/src/` 等 | 1,040 个旧 TS 源码与旧工作流（15 MB） | 已剪枝归档至 Git | `crates/gift-ops/` + `CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md` | `git show 1e1258e5:<path>` |
| `Vol0`–`Vol9`、`Gift Ω` 十卷详稿、`sec_original_design` | 历史多卷宗与旧语法草案 | 已剪枝归档至 Git | `docs/spec/`（11 规范）+ `docs/adr/ADR_LINEAGE_MASTER_001_TO_065.md` | `git show 2157b750:<path>` |
| `target/`、`.workbuddy/`、`.codex/`、`.agents/`、`INTEGRATION_MANIFEST.json`、`ADR_LINEAGE.md` | 构建缓存、本地 IDE 临时日志与冗余清单 | **永久删除（纯垃圾）** | 无持久价值，严禁恢复 | — |
| `legacy/sec-ts-control-plane/{README.md,tools/documentation/}`、`examples/第一层作者/` | 极简只读测试夹具 | **只读冻结保留** | 专供 `gift-author-kernel/tests/reader.rs` 与 `gate65` 回归校验 | 边界见 [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json) |

## 2. Git 历史无损检索指引

```bash
git ls-tree -r --name-only 2157b750
git show 1e1258e5:docs/archive/sec_control_plane_design/README.md
```
