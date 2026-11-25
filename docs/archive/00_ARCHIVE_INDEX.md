# Gift / SEC 全量历史设计归档总索引（只读隔离区）

> **权威边界声明**：本目录下所有材料仅作历史溯源、反例对照与设计演化考据，**严禁作为现行 Gift 语言规范权威使用**。当前唯一权威规范位于 [`docs/spec/`](../spec/00_CONSTITUTION_AND_NUMBERS.md) 与 [`docs/adr/`](../adr/README.md)。

## 一、归档全集物理分区总览

| 分区路径 | 物理来源 | 内容与定位 | 状态 |
|---|---|---|---|
| `docs/archive/` 根目录（`Vol0`–`Vol9`, `M1`–`M43` 等） | `GIFT_STANDARD_V1_0_UNIFIED.zip` | 早期多卷宗工程规范、134 条历史 ADR 与 M1–M43 原始文稿 | 只读历史归档 |
| [`sec_original_design/`](sec_original_design/README.md) | `sec` 仓库主线 Layer A（272 份正文 + 4 份根快照） | 原 `sec` 仓库十职责与产品/作者/架构/编译/运行/领域规范全集 | 只读历史归档 |
| [`sec_alternatives/`](sec_alternatives/README.md) | `sec` 仓库 Layer C `alternatives/`（109 份材料） | 文本意图草案、作者静态前端备选与历史封存研究原件 | 只读历史归档 |

## 二、原 `sec` 历史元数据快照说明

- 原根入口文档快照保留于 [`sec_original_design/root_snapshots/`](sec_original_design/root_snapshots/README.md)（含原 `README.md`、`README.zh-CN.md`、`ARCHITECTURE.md`、`PROJECT_STATUS.md`）。
- 原 `.documentation/documents.json` 中被归档文档的历史 `urn:uuid:...` 映射保留于 [`sec_original_design/documents_legacy_uuids.json`](sec_original_design/documents_legacy_uuids.json)。
- 原 `.documentation/known-regressions.json` 历史文本回归防线快照保留于 [`sec_original_design/known-regressions_legacy.json`](sec_original_design/known-regressions_legacy.json)。
