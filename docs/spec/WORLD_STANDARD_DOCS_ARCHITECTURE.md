---
id: SPEC-INFO-02
status: frozen
cell: I1..I5->O4/ISO42010-SSOT
discipline: Information-Architecture
axis: 6Dim-Zero-Drift
owns_goals: []
covers_goals: []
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

## 五、信息组织自诊断的现状台账（3 项结构摩擦 + 5 项信息断层）

本节是**信息架构自身的缺陷台账**，不是实施计划。它存在的唯一目的：让"信息组织得怎样"这一判断可被逐条核对，而不是靠印象。状态以当前 `docs-sync` 实测为准，**禁止把已关闭项继续当作待办，也禁止把仍开放项写成已解决**。

### 5.1 三项结构摩擦

| 编号 | 摩擦 | 当前状态 | 证据 / 判据 |
| :---: | :--- | :--- | :--- |
| **`F-1`** | 双轨文档权威直接冲突：归档区被 `llms.txt` 标为禁用，却又被部分工具链当现行入口 | **已关闭** | 现役权威链路唯一：`docs/spec/` + `docs/adr/` + `proofs/lean4/` + `CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`；归档只作溯源，`llms.txt` 显式禁引；文档同步为纯 Rust（`ADR-062`） |
| **`F-2`** | 两套 Spec 并立：`docs/spec/` 之外并存 `docs/engineering/spec/` 十一卷本 | **已关闭** | `docs/engineering/spec/` 已迁入 `docs/archive/gift_omega_v1_ten_volumes`；`docs/spec/` 现有 11 份受 BLAKE3 锁定的规范 |
| **`F-3`** | 非 ASCII 目录 + Windows 根路径预算：`docs/开发/`、`docs/维护/`、`examples/第一层作者/` 在非 UTF-8 解压环境乱码；全仓最长路径 155 字符，Windows 解压根预算仅 80 字符 | **仍开放** | 实测：解压根目录 80 字符可读、81 字符不可读（`findstr.exe` 与 `core.longpaths=false` 双向验证）；该约束直接限制交付包的顶层目录名长度，属结构性成本而非风格问题 |

### 5.2 五项信息断层

| 编号 | 断层 | 当前状态 | 证据 / 判据 |
| :---: | :--- | :--- | :--- |
| **`G-1`** | 活跃 SSOT 过薄，实现级细节（EBNF / `std.*` 签名 / 线协议字节布局 / 诊断码表）躺在禁用归档区 | **已关闭** | `docs/spec/ref/` 已齐备 `grammar_44.ebnf`、`stdlib_30.sig`、`wire_formats.schema.json`、`diagnostics_catalog.json`、`self_host_crucible_manifest.json`、`diagnostics_pending.json`，并纳入 `verify_spec_ref_artifacts` 硬门禁 |
| **`G-2`** | 三套 ADR 编号碰撞且缺连续映射 | **已关闭** | `docs/adr/ADR_LINEAGE_MASTER_001_TO_065.md` + `ADR_LINEAGE_MASTER_001_TO_065.md` 给出全历史映射与取代关系 |
| **`G-3`** | BLAKE3 锁的 Rust 覆盖率不足（曾仅 13 个文件带 `@spec`） | **已关闭** | `audit_rust_spec_coverage` 在 `docs-sync` 内运行；任一规范缺少 Rust 绑定即 `OUT_OF_SYNC` |
| **`G-4`** | Lean 模块缺活体联合编译（曾仅正则静态扫描） | **已关闭（活体可用）** | `host_lean_available: true`；57 模块 / 1393 定理 / 0 非注释 `sorry`/`axiom`；静态审计仍保留为第一道闸 |
| **`G-5`** | `docs/engineering/` 视图与流水账定位模糊：示例投影图易被误读为编译器自身架构，里程碑流水账与状态表重复 | **部分关闭** | 24 张 SVG 已按 ISO 42010 视点归档；但"示例视图 vs 编译器自身架构"的区分仍只靠文件名与正文说明，缺少机器可判的标记位 |

> **维护规则**：本节状态变化必须同时更新证据列（给出可复现的判据），仅改"状态"二字的修订视为无效。`F-3` 与 `G-5` 关闭前，任何"信息组织已达世界标准"的陈述均为**未证主张**。

