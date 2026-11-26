# 自动生成工程视图投影（`docs/generated/`，只读）

本目录集中存放由工具链自动生成的 ISO/IEC/IEEE 42010 工程视图投影与元数据清单，已在根目录 `.gitattributes` 标记为 `linguist-generated=true -diff`。**严禁手工修改本目录内任何文件。**

- `views/01_architecture/` .. `views/05_enterprise_views/`：自动生成的架构、行为、安全、MBSE 与企业视图 SVG/DOT/MMD 投影。
- `contracts/`：只读追溯与策略投影（`traceability_index.json`、`wasm_policy.json`、`perf_parity.md`）。
- `engineering_manifest.json`：工程投影元数据总清单。
- `atlas/`（已写入 `.gitignore`，不入库）：交互式 HTML 工程图集，按需由 `giftc docs-sync` 本地或 CI 生成。
