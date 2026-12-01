# 历史资产归档总索引与退役台账（`docs/archive/00_ARCHIVE_INDEX.md`）

> 此台账保存早期处置记录。表中的提交缩写来自原记录，当前克隆无法解析 `2157b750`、`1e1258e5` 和 `a691c990`。当前文档入口见[文档首页](../README.md)。

## 历史资产处置总表

| 资产路径 | 历史规模 | 处置结论 | 现役权威落位 | Git 无损溯源 |
| :--- | :--- | :---: | :--- | :--- |
| `crates/gift-author-kernel/` | 51 源码 + 40 测试（32.1K LOC） | **已退役** | 核心引擎已吸收至 `gift-kernel-checker` / `gift-security` / `gift-runtime-ledger` / `gift-v1-frontend` | `git show a691c990:<path>` |
| `schema/` | 72 JSON Schema（908 KB） | **已退役** | 核心契约概念已吸收至 [`SPEC-M3`](../spec/M3_SCOPE_MODULE_EDITION.md)（§6）与 [`SPEC-INFO-01`](../spec/INFORMATION_REPRESENTATION_STANDARD.md)（§2） | `git show a691c990:<path>` |
| `legacy/sec-ts-control-plane/` | 1,040 TS 文件 + 夹具（15 MB） | **已退役** | `crates/gift-ops/` + [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](../reference/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)（§8–§9） | `git show 1e1258e5:<path>` |
| `examples/历史作者内核/` & `examples/reference-workspace/` | 14 文件（中文夹具 + 旧 YAML） | **已退役** | TTL 人工豁免契约已吸收至 [`SPEC-M3`](../spec/M3_SCOPE_MODULE_EDITION.md)（§6.4） | `git show a691c990:<path>` |
| `docs/archive/sec_control_plane_design/` 等原始归档 | 11 份设计稿（850 KB）+ 中文治理 + 过渡台账 | **已剪枝归档至 Git** | [`docs/GOVERNANCE.md`](../GOVERNANCE.md) + [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](../reference/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md) + [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md) | `git show 1e1258e5:<path>` |
| `target/`、`.workbuddy/`、`.codex/`、`INTEGRATION_MANIFEST.json`、`ADR_LINEAGE.md`、一次性迁移脚本 | 构建缓存、IDE 日志与过期脚本 | **已清理删除** | 历史处置见 [`ADR-070`](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) | — |

> 当前仓内 Agent 工作流见 [AGENTS.md](../../AGENTS.md)。本地检查入口见 [justfile](../../justfile)。

## 权威入口（零断链）

- [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`docs/adr/README.md`](../adr/README.md) · [`docs/adr/ADR_LINEAGE_MASTER.md`](../adr/ADR_LINEAGE_MASTER.md) · [`docs/GOVERNANCE.md`](../GOVERNANCE.md) · [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json)
