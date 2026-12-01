# 历史资产归档总索引与退役台账

> 此台账保存早期处置记录。早期记录中的 `2157b750`、`1e1258e5` 和 `a691c990` 在当前克隆无法解析。下表列出已核实可读取的剪枝前版本。当前文档入口见[文档首页](../README.md)。

[文档整理前原件](DOCUMENTATION_BASELINE.md)逐项提供被改写文件的原始 Git 对象和本地恢复方法。

## 历史资产处置总表

| 资产路径 | 可核实的历史范围 | 当期承接记录 | 可读取的 Git 原件 |
| --- | --- | --- | --- |
| `crates/gift-author-kernel/` | 51 个源码 Rust 文件、39 个测试 Rust 文件，另有 `build.rs` | `gift-kernel-checker` / `gift-security` / `gift-runtime-ledger` / `gift-v1-frontend` | [退役前目录](https://github.com/sec-platform/gift/tree/982d941b509322e345e9c42e16ebed36190e476c/crates/gift-author-kernel) |
| `schema/` | 66 个 JSON 与 6 个 Markdown | [SPEC-M3](../spec/M3_SCOPE_MODULE_EDITION.md) §6 和 [SPEC-INFO-01](../spec/INFORMATION_REPRESENTATION_STANDARD.md) §2 | [退役前目录](https://github.com/sec-platform/gift/tree/982d941b509322e345e9c42e16ebed36190e476c/schema) |
| `legacy/sec-ts-control-plane/` | 较早版本 2,008 个文件，最后一次剪枝前 1,058 个文件 | `crates/gift-ops/` 和[产品运行约束](../reference/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md) §8–§9 | [首次剪枝前](https://github.com/sec-platform/gift/tree/f7b10b6482cac21511120769a35357ac4ba57396/legacy/sec-ts-control-plane) · [最后一次剪枝前](https://github.com/sec-platform/gift/tree/c2c3374bfda5dc15207fe225610cc3b05104b138/legacy/sec-ts-control-plane) |
| `examples/第一层作者/` 和 `examples/reference-workspace/` | 退役前分别为 11 和 3 个文件，更早版本保留 181 个中文示例文件 | [SPEC-M3](../spec/M3_SCOPE_MODULE_EDITION.md) §6.4 | [早期中文示例](https://github.com/sec-platform/gift/tree/f7b10b6482cac21511120769a35357ac4ba57396/examples/%E7%AC%AC%E4%B8%80%E5%B1%82%E4%BD%9C%E8%80%85) · [退役前中文示例](https://github.com/sec-platform/gift/tree/982d941b509322e345e9c42e16ebed36190e476c/examples/%E7%AC%AC%E4%B8%80%E5%B1%82%E4%BD%9C%E8%80%85) · [参考工作区](https://github.com/sec-platform/gift/tree/982d941b509322e345e9c42e16ebed36190e476c/examples/reference-workspace) |
| 控制面设计、研究档案与过渡台账 | 11 份控制面设计加索引，多卷档案，三份过渡台账 | [产品运行约束](../reference/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)与[架构规范](../architecture/ARCHITECTURE_STANDARD.md) | [剪枝前多卷档案](https://github.com/sec-platform/gift/tree/f7b10b6482cac21511120769a35357ac4ba57396/docs/archive) · [控制面设计](https://github.com/sec-platform/gift/tree/c2c3374bfda5dc15207fe225610cc3b05104b138/docs/archive/sec_control_plane_design) · [工程台账](https://github.com/sec-platform/gift/tree/c2c3374bfda5dc15207fe225610cc3b05104b138/docs/engineering) |
| `.codex/`、`INTEGRATION_MANIFEST.json`、`docs/adr/ADR_LINEAGE.md`、退役脚本 | 旧工具配置、迁移材料与脚本 | [ADR-070](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) | [旧工具配置](https://github.com/sec-platform/gift/tree/c2c3374bfda5dc15207fe225610cc3b05104b138/.codex) · [集成清单](https://github.com/sec-platform/gift/blob/c2c3374bfda5dc15207fe225610cc3b05104b138/INTEGRATION_MANIFEST.json) · [ADR 谱系](https://github.com/sec-platform/gift/blob/c2c3374bfda5dc15207fe225610cc3b05104b138/docs/adr/ADR_LINEAGE.md) · [退役前脚本](https://github.com/sec-platform/gift/tree/982d941b509322e345e9c42e16ebed36190e476c/scripts) |

`target/` 和 `.workbuddy/` 属于当时的缓存或日志清理记录。可达 Git 历史中没有这两个路径的跟踪对象。

当前仓内 Agent 工作流见 [AGENTS.md](../../AGENTS.md)。本地检查入口见 [justfile](../../justfile)。

## 相关文档

- [早期宪法与数字](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [ADR 索引](../adr/README.md) · [ADR 谱系](../adr/ADR_LINEAGE_MASTER.md) · [治理入口](../GOVERNANCE.md) · [边界清单](../../BOUNDARY_MANIFEST.json)
