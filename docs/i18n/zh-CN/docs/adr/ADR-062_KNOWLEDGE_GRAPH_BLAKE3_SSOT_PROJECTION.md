> **语言**: [English](../../../../adr/ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md) | **简体中文**

---
id: ADR-062
status: frozen
cell: I1,I2,I5->O1,O4/Safety+Pareto
discipline: Toolchain/Information-Org
axis: Zero-Drift-Projection
---

# ADR-062：Obsidian 知识图谱、纯 Rust BLAKE3 `docs-sync` 与双正交完备尺子

- **状态**：已裁决锁定（Accepted & Locked）
- **精化规范**：[SPEC-M5](../archive/README.md#v01-corpus-disposition) · [宪法总纲](../archive/README.md#v01-corpus-disposition)

## 背景与核心冲突
大块单一巨型规约文件会导致一处改动全身标黄和海量 Token 浪费；历史归档混入活跃检索目录会毒化 AI 上下文；手写状态总表几乎在提交瞬间即与代码及 Lean 证明脱节；引入 Python/Node 构建脚本又违反单引擎零重型运行时铁律。

## 裁决方案
1. **单主题小文件 + 历史物理隔离**：活跃规约拆为 100–300 行 `docs/spec/*.md`（顶部 3–5 行 YAML Frontmatter）与 `docs/adr/`，136 份 `Vol0`–`Vol9` 历史文档物理隔离于 `docs/archive/`。
2. **纯 Rust BLAKE3 三方失步守卫（`docs/.sync_lock.json`）**：
   - 在 `docs_publisher.rs` 中直接采用纯 `#![forbid(unsafe_code)]` Rust 世界轮子 `blake3`、`sha2` 与 `serde_yaml_ng`（绝不手写密码与 YAML 解析轮子，同时彻底避免 Python/Node/Go/.NET 外部运行时）；
   - 自动扫描 YAML Frontmatter 与 `.lean`/`.rs` `@spec(ID)` 锚点，对三方哈希建锁，任一方改而未同步则标黄 `OUT_OF_SYNC` 并在 `--verify-ssot` 下非零拦截。
3. **Layer 0 自动投影总表与导航**：
   - 生成 `< 800` Token `llms.txt`（含领域同义词检索提示与 1 行 `docs/archive/` 禁止当现行规范提醒）；
   - 生成只读 `docs/MASTER_STATUS_TABLE.md`：投影 **20 格外部完备性矩阵（$I_5 \times O_4 \times 4$）** + **6 学科 $\times$ 7 轴 + 2 现实维理论矩阵** + 全量实测数字表。

## 被否决方案与最小反例
- **否决方案 A（继续使用 Python 脚本同步文档或手写 `PROJECT_STATUS.md`）**：无法脱离外部解释器，且手写定理数/通过率极易残留过期幻觉数字。

## 帕累托最优理由与诚实边界
零外部运行时、密码学级 Spec-Lean-Rust 三方对齐、Obsidian 原生可视化图谱及诚实反映真机 `lean` 工具链在位情况。

## 知识图谱关联边（Knowledge Graph Edges）
- `[refines]` $\to$ [SPEC-M5](../archive/README.md#v01-corpus-disposition)
- `[refines]` $\to$ `crates/gift-cli/src/docs_publisher.rs`

## MECE & Normative Cross-References

- **Current Documentation Architecture & Single-Owner Registry**: [`../governance/DOCS_ARCHITECTURE.md`](../governance/DOCS_ARCHITECTURE.md) · [`../ARCHITECTURE.toml`](../../../../ARCHITECTURE.toml) · [`../../llms.txt`](../../../../../llms.txt)
- **MECE Concept Boundary Constitution**: [`../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Live Generated Projections**: [`../generated/SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md) · [`../../proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)
