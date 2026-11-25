---
id: SPEC-CONST-00
status: frozen
cell: I1-I5->O1-O4/All
discipline: Meta/Foundations
axis: Constitutional-SSOT
---

# Gift 统一工程宪法与冻结主数值总账（`GIFT-CONST-SSOT`）

> **权威定位**：统一 Gift 单仓（`sec_repo`）的**层 1 唯一真理源（SSOT）**手写宪法与冻结数值总账。  
> **严格单向层级**：层 1 设计规约（[`docs/spec/`](./M1_LEXER_PHYSICAL.md) + [`docs/adr/`](../adr/README.md)）$\to$ 层 2 形式化证明（`proofs/lean4/`）$\to$ 层 3 编译器实现（`crates/`）$\to$ 层 0 只读自动投影（`llms.txt`、`docs/MASTER_STATUS_TABLE.md`）。

---

## 一、单语言契约与单向主从铁律

1. **层 1（设计规约 SSOT — 手写最高权威）**：[`docs/spec/`](./M1_LEXER_PHYSICAL.md) 与 [`docs/adr/`](../adr/README.md) 承载全部冻结语言规范、帕累托裁决、被否决方案与诚实边界（`HB-*`、`DEL-*`）。
2. **层 2（Lean 4.36.0 形式化证明 — `proofs/lean4/`）**：对层 1 不变量提供机器可检定理，严格遵守**零 `sorry`、零自定义 `axiom`、零 `unsafe`**；若证明失败或发现碰撞反例，必须回头修正层 1 设计，严禁让半成品 Rust 代码反客为主。
3. **层 3（Rust 2024 编译器实现 — `crates/`）**：全工作区 9 个 crate 强制 `#![forbid(unsafe_code)]`，确定性容器一律使用 `BTreeMap`/`BTreeSet`（严禁 `HashMap`/`HashSet`），复用纯 Rust 世界级生态轮子（`blake3`、`sha2`、`rowan`、`pretty`、`unicode-normalization`、`unicode-bidi`、`unicode-ident`、`lsp-types`、`serde_json`、`serde_yaml_ng`），`giftc docs-sync` 纯 Rust 执行（严禁引入 Python/Node/Go/.NET 等外部重型运行时），并通过单遍 `unified_direct_lower.rs` 直接从 `rowan` CST 降级为 `Program` AST。
4. **层 0（只读自动投影 — 严禁手写）**：根目录 `llms.txt`（`< 800` Token）与 `docs/MASTER_STATUS_TABLE.md` 必须由纯 Rust `giftc docs-sync` 从 YAML Frontmatter、`@spec(ID)` 注释、BLAKE3 锁状态及实测计数全自动生成。

---

## 二、冻结主数值总账（Frozen Numbers Ledger）

| 规范维度 | 冻结精确值 | 规范构成与权威锚点 |
| :--- | :---: | :--- |
| **Felleisen 不可约表层原语** | **3** | `Entity+Law`（`UpperIdent` 实体+律法）、`Causal Rule`（纯因果规则 `f(x) = ...`）、`World Boundary`（`port`/`bind`）— [SPEC-M2](./M2_SYNTAX_CST_FMT.md) |
| **锁定 M0 内核原语** | **5** | `state_and_invariant`、`transition_and_effect_boundary`、`conflict_preservation_and_blame`、`causal_dependency_and_invalidation`、`honest_halting_and_sovereignty`（`BOUNDARY_MANIFEST.json`） |
| **冻结全局关键字** | **12** | `always`, `keep`, `never`, `when`, `else`, `match`, `port`, `bind`, `unit`, `decide`, `true`, `false` — [SPEC-M1](./M1_LEXER_PHYSICAL.md) |
| **上下文关键字** | **3** | `by`, `within`, `round` — [SPEC-M1](./M1_LEXER_PHYSICAL.md) |
| **表层 `@` 注解 / 过程宏 / `unsafe`** | **0** | 词法与前端硬拦截（`E-SYN-NO-AT-ATTR` / `E-ZON-FORBIDDEN-UNSAFE`） |
| **永久封禁的遗留噪音** | **0 容忍** | 严禁出现多行 `;`、`/* */`、`+?`/`-?`/`*?`、`let`/`var`/`mut`、`fn`/`design`/`spec`/`perform`/`with`、手写位宽 `u8..i128`（旧 30 关键字仅限 `--legacy-ir` 内部兼容） |
| **双模式 LL(1) 外层产生式** | **48** | 主风格 `{ ... }` + 兼容风格 `:` 2 空格缩进规约为同一 CST（`Gift14` 验证 `ll1ConflictCount = 0`）— [SPEC-M2](./M2_SYNTAX_CST_FMT.md) |
| **Pratt 表达式优先级** | **14 级** | `=>`、`\|\|`、`&&`、`== !=`、ANF 链式 `< <= > >=`、`\|>`、`??`、`.. ..=`、`+ -`、`* / %`、前缀 `! -`、`^`、后缀、原子 |
| **Unicode Stream-Safe 上限** | **$K \le 30$** | UAX #15 NFC + 零 BOM / NUL / 裸 CR + 零 12 种 Bidi Trojan-Source 控制字符（`CVE-2021-42574`） |
| **Zone A 静态栈红线** | **$\le 16\text{ KiB}$ / 32 帧** | `16_384 B` 硬上限、`#[repr(C, align(64))]` 缓存行对齐、`!needs_drop`、热路径零堆分配（`step_in_place`） |
| **三区安全隔离格** | **3** | 严格偏序 $Z_A <: Z_B <: Z_C$（`ZoneACoreM0`、`ZoneBDistM2`、`ZoneCFfiHost`）— [SPEC-M4](./M4_SEMANTICS_TYPES_PROOFS.md) |
| **统一诊断域前缀与扩展** | **8 前缀 / 65 核心码 + FE 扩展** | `E-SYN`, `E-TYP`, `E-EFF`, `E-OWN`, `E-VER`, `E-COL`, `E-LIT`, `E-PKG`（含 `E-SCOPE-FIELD-SHADOW`、`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`、`E-RANGE-PORT-OVERFLOW`、`W-OWN-LAYOUT-WIDENED`） |
| **ISO 42010 工程图谱投影** | **6 轴 / 24 张 SVG** | 确定性 `giftc project` / `docs-sync` 输出 + 零 `<script>` 离线 HTML 全景图集 |
| **算法与边界完备账本** | **26 `ALG` + 4 `INV` + 10 `DEL` + 8 `HB`** | 可证区 $\sqcup$ 显式边界 = 100% 全生命周期零空格闭合 |

---

## 三、两把正交完备尺子与三层证明体系

### 3.1 证明分层（`P1` / `P2` / `P3`）
- **`P1`（Lean 4.36.0 机检内核）**：语法与双模式规则（`Gift14`）、精细化与守恒位宽收缩（`Gift49`）、实体零遮蔽与边界契约隔离（`Gift50`）、合一（`Gift32`）、MVS-2A（`Gift03`）、Wall 2 `GFC1`（`Gift02`）及全部保留语义模块（`proofs/lean4/`）。
- **`P2`（`GFC1 v2` 翻译验证）**：外部求解器或优化器证明步骤经独立极小内核 `gift-kernel-checker`（`{syn, sha2}` TCB）核验，严禁 `0xFF TrustHole`。
- **`P3`（SplitMix64 差分与可复现验证）**：`gift-vm` 与活体 `rustc --edition 2024 -C opt-level=3 -D warnings` 逐比特等价、畸形 UTF-8 0-panic 往返与构建置换不变性。

### 3.2 `docs/MASTER_STATUS_TABLE.md` 自动投影的两把正交完备尺子
1. **外部系统完备性矩阵（$I_5 \times O_4 \times 4$ 性质基 = 20 格）**：
   - 5 类输入：$I_1$ 源码与编辑流、$I_2$ 构建与硬件环境、$I_3$ 运行时外部世界、$I_4$ 物理故障与对抗、$I_5$ 时间演化。
   - 4 类输出：$O_1$ 编译产物/证书、$O_2$ 运行期足迹、$O_3$ 故障与安全表现、$O_4$ 人机认知投影。
   - 4 类性质基：Alpern–Schneider Safety & Liveness + Clarkson–Schneider Hyperproperty + Pareto 最优，并显式绑定 `DEL-*` / `HB-*` 边界。
2. **内部理论完备性矩阵（6 大 CS 学科 $\times$ 7 轴性质 + 2 现实维）**：
   - 6 大学科：PL/类型论、验证/逻辑、编译器/内存、分布式/并发、数据库/数值、安全/密码。
   - 7 条性质轴 + 2 条现实维：句法/静态、操作语义、不变式/安全性、活性/终止性、超性质/无干涉、复杂度/资源、演化/兼容性 + **人机认知 UX 维** + **物理运维生命周期维**，全量映射 `Gift01..50+`。

---

## 四、Obsidian 兼容知识图谱协议

- **8 类一等节点**：宪法需求、ADR 决策（[`docs/adr/`](../adr/README.md)）、规约算法（`SPEC-M1..M5`）、性质/诚实边界（`HB-01..08`）、Lean 证明（`proofs/lean4/Gift*.lean`）、Rust 代码（`crates/`）、Gate 测试（`gate11..64`）、历史归档（[`docs/archive/`](../archive/00_MASTER_INDEX.md) — 物理隔离）。
- **6 类强类型边**：`[depends_on]`（有向无环依赖）、`[refines]`（需求 $\to$ 规约 $\to$ 实现）、`[mitigates]`（二阶碰撞/边界超边）、`[supersedes]` / `[rejected]`（取代与否决关系）、`[proves]`（形式化证明边）、`[covers]`（矩阵坐标覆盖边）。

---

## 知识图谱关联边（Knowledge Graph Edges）
- `[refines]` $\to$ [SPEC-M1 词法物理层](./M1_LEXER_PHYSICAL.md)
- `[refines]` $\to$ [SPEC-M2 句法与 CST 层](./M2_SYNTAX_CST_FMT.md)
- `[refines]` $\to$ [SPEC-M3 名称与模块层](./M3_SCOPE_MODULE_EDITION.md)
- `[refines]` $\to$ [SPEC-M4 静态语义与证明层](./M4_SEMANTICS_TYPES_PROOFS.md)
- `[refines]` $\to$ [SPEC-M5 工具链与投影层](./M5_TOOLCHAIN_CLI_LSP_PARETO.md)
- `[depends_on]` $\to$ [ADR 决策索引](../adr/README.md)
- `[supersedes]` $\to$ [历史归档索引](../archive/00_MASTER_INDEX.md)
