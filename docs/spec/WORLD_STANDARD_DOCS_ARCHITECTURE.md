---
id: SPEC-INFO-02
status: frozen
cell: I1..I5->O4/ISO42010-SSOT
discipline: Information-Architecture
axis: 6Dim-Zero-Drift
---

# Gift 单仓世界标准信息架构与零漂移文档规范（`SPEC-INFO-02`）

> **遵循标准**：ISO/IEC/IEEE 42010:2022（架构描述）· RFC 2119 / RFC 8174 · MADR v3.0
> **权威地位**：基于[统一宪法 `SPEC-CONST-00`](./00_CONSTITUTION_AND_NUMBERS.md)与[信息表征标准 `SPEC-INFO-01`](./INFORMATION_REPRESENTATION_STANDARD.md)，冻结 **6 维正交信息表征**、**ISO 42010 视点映射**、**BLAKE3 自动投影闭环**与 **6 条零断链铁律**。

## 一、四层严格单向权威链路

```text
层 1 · 规范唯一真理源（人工设计裁决 + 机器可读基准合同）
  docs/spec/*.md + docs/spec/ref/* + docs/adr/ADR-*.md
        │
        ├──[ -- @spec(ID) ]──▶ 层 2 · 形式化证明（proofs/lean4/Gift01..Gift57.lean，0 sorry）
        ├──[ // @spec(ID) ]──▶ 层 3 · 纯 Rust 工作区（crates/*，12 个 crate，#![forbid(unsafe_code)]）
        ▼ （纯 Rust `giftc docs-sync` + BLAKE3 确定性投影；严禁手工编辑）
层 0 · 只读自动投影与 ISO 42010 工程视图
  llms.txt + docs/MASTER_STATUS_TABLE.md + docs/.sync_lock.json + docs/engineering/（24 张 SVG）
```

## 二、6 维正交信息表征

| 维度 | 载体形态 | 数学与工程本质 | 权威落位 |
| :---: | :--- | :--- | :--- |
| **Dim 1** | **二维证明与覆盖矩阵** | 静态完备性、缺口发现与诚实边界（$4\times 4$ 16 格、$I_5\times O_4\times 4$ 20 格、$6\times 7+2$） | `docs/spec/00_CONSTITUTION_AND_NUMBERS.md`、`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`、`docs/MASTER_STATUS_TABLE.md` |
| **Dim 2** | **有类型知识图谱 DAG** | 因果依赖边（`[depends_on]`、`[refines]`、`[proves]`、`[mitigates]`、`[supersedes]`） | Obsidian 兼容 `docs/` 关系边 + `docs/engineering/01_architecture/arch_module_dependency_dag.svg` |
| **Dim 3** | **不可变 ADR 谱系** | 按时间顺序记录帕累托裁决、被否决方案与最小反例 | `docs/adr/ADR_LINEAGE_MASTER_001_TO_065.md`、`docs/adr/ADR-*.md` |
| **Dim 4** | **状态机与线协议** | 并发序、崩溃双模拟、`StaleView<E>`、`GFTSPAN1`/`GFI1`/`GFC1`/`GFCBOR1`/`GFVM1` | `docs/engineering/02_behavior_and_protocols/INDEX.md`、`docs/spec/ref/wire_formats.schema.json` |
| **Dim 5** | **机器可读基准四件套** | `grammar_44.ebnf`、`stdlib_30.sig`、`wire_formats.schema.json`、`diagnostics_catalog.json` | `docs/spec/ref/*`、`BOUNDARY_MANIFEST.json` |
| **Dim 6** | **BLAKE3 自动投影总账** | 真实实测计数、Spec–Lean–Rust 三方失步检测与 `< 800` Token AI 摘要索引 | `docs/.sync_lock.json`、`docs/MASTER_STATUS_TABLE.md`、`llms.txt` |

## 三、ISO/IEC/IEEE 42010:2022 利益相关方 → 视点映射

- **宪法与信息架构视点** → `SPEC-CONST-00`、`SPEC-INFO-02`、`docs/MASTER_STATUS_TABLE.md`
- **编译主干与模块化视点** → `SPEC-M1..M3`、`docs/spec/ref/grammar_44.ebnf`、`docs/engineering/01_architecture/`
- **验证与可信边界视点** → `SPEC-M4`、`SPEC-M7`、`SPEC-M8`、`proofs/lean4/`、`crates/gift-verifier/`
- **行为、协议与恢复视点** → `docs/engineering/02_behavior_and_protocols/INDEX.md`、`crates/gift-runtime-ledger/`
- **边界契约与运维视点** → `SPEC-M6`、`docs/engineering/ARCHITECTURE_RUNBOOK_V29.md`、`crates/gift-ops/`
- **AI 原生认知投影视点** → `llms.txt`、`SPEC-M5`、`docs/spec/ref/diagnostics_catalog.json`

## 四、六条零断链与零漂移铁律

1. **L1（`broken_active_links == 0`）**：活跃文档中的每条相对 Markdown 链接必须解析到真实文件/目录；活跃规范正文禁止反向依赖未迁移的归档/遗留草稿。
2. **L2（5 字段 YAML 头）**：`docs/spec/*.md` 每篇规范必须声明 `id`、`status`、`cell`、`discipline`、`axis`，并在 Lean 4 与 Rust 中绑定 `@spec(<ID>)`。
3. **L3（只读自动投影）**：严禁手工编辑 `llms.txt`、`docs/MASTER_STATUS_TABLE.md` 与 `docs/.sync_lock.json`。
4. **L4（确定性路径卫生）**：纯 ASCII/规范 UTF-8 路径、无 BOM、LF 换行与 `BTreeMap`/`BTreeSet` 确定性序列化。
5. **L5（单一主题粒度与统一语言纪律）**：保持文档模块化且统一以中文维护正文语义，杜绝同仓双语副本漂移。
6. **L6（单写者门禁）**：打包或推送前运行 `giftc docs-sync --verify-ssot .`，硬性要求返回 `IN_SYNC` 且 `broken_active_links == 0`。
