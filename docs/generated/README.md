# 自动生成工程视图投影（`docs/generated/`，只读）

本目录集中存放由工具链自动生成的 ISO/IEC/IEEE 42010 工程视图投影与元数据清单，已在根目录 `.gitattributes` 标记为 `linguist-generated=true -diff`。**严禁手工修改本目录内任何生成产物。**

## 工程视图索引

各视图子目录包含自动生成的 SVG/DOT/MMD 工程投影及其索引文档：

- [`views/01_architecture/INDEX.md`](views/01_architecture/INDEX.md)：架构与结构视图（01. Architecture & Structure）。
- [`views/02_behavior_and_protocols/INDEX.md`](views/02_behavior_and_protocols/INDEX.md)：行为、协议与并发视图（02. Behavior, Protocols & Concurrency）。
- [`views/03_data_security_and_proofs/INDEX.md`](views/03_data_security_and_proofs/INDEX.md)：数据、安全与形式化证明视图（03. Data, Security & Formal Proofs）。
- [`views/04_industrial_mbse_and_ops/INDEX.md`](views/04_industrial_mbse_and_ops/INDEX.md)：工业 MBSE、自动化与生产运维视图（04. Industrial MBSE, Automation & Production Ops）。
- [`views/05_enterprise_views/INDEX.md`](views/05_enterprise_views/INDEX.md)：企业工程视图（05. Enterprise Engineering Views）。

## 契约、性能与指标投影

- [`contracts/INDEX.md`](contracts/INDEX.md)：多语言契约、目标平台与验证视图索引（06. Polyglot Contracts, Targets & Verification）。
- [`contracts/perf_parity.md`](contracts/perf_parity.md)：热路径性能与零分配对等验证报告。
- [`contracts/traceability_index.json`](contracts/traceability_index.json) 与 [`contracts/wasm_policy.json`](contracts/wasm_policy.json)：只读追溯索引与 Wasm 策略清单。
- [`SSOT_METRICS_SNAPSHOT.md`](SSOT_METRICS_SNAPSHOT.md)：仓库单一事实来源（SSOT）指标快照。
- [`engineering_manifest.json`](engineering_manifest.json)：工程投影元数据总清单。
- `atlas/`（已写入 `.gitignore`，不入库）：交互式 HTML 工程图集，按需由 `giftc docs-sync` 本地或 CI 生成。
