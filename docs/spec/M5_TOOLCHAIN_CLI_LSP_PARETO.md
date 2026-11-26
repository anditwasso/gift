---
id: SPEC-M5
spec_id: SPEC-M5
status: frozen
cell: I2,I5->O1,O2,O4/Pareto+Liveness
discipline: Toolchain/Systems-UX
axis: Zero-Drift-Projection
owns_goals: [G-17, G-18, G-20]
covers_goals: [G-08, G-13, G-17, G-18, G-20]
---

# M5 · 统一工具链、增量 LSP、`--llm-compact` 与零漂移投影规约

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)。主责元闭环 `G-17`（端到端复合观测点）、`G-18`（三阶自举不动点）与 `G-20`（Pareto 前沿实测），协覆盖 `G-08`（Salsa 2022 早停截断）与 `G-13`（Merkle-BLAKE3 可复现投影）。目标唯一归属契约见 [`SPEC-M8`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。

## 1. `FE-06` 统一 `giftc` CLI、`--llm-compact` 诊断与 `GFI1` 摘要

### 1.1 表层自动分派与单主干演进边界

- 全部主命令（`check`、`build`、`run`、`fmt`、`lsp`、`test`、`docs-sync`、`migrate`、`pareto`）通过单 Token 零回溯表层分派函数 `detect_surface` 路由至对应管线：
  - 以 `unit` / `decide` 起首的源码进入 v2.4 原生管线；
  - 以 `Entity` / `rule` / `record` / `enum` 或 `Name { ... }` 起首的源码进入统一前端管线；
  - 旧版 30 关键字表层（`fn` / `module` / `let` / `+?` 等）由唯一拒绝码 `E-MIG-LEGACY-SURFACE-REMOVED` 静态拒收，不设任何放行开关（参见 [`ADR-068`](../adr/ADR-068_SINGLE_SURFACE_NO_LEGACY.md)）。
- **单主干收敛状态（P1 已达成，P2/P3 待完成）**：`giftc check` 默认路径已切换为 v2.4 原生管线；`examples/self_host_crucible/` 下全部 6 份模块在默认 `giftc check` 下均以退出码 `0` 通过。

### 1.2 结构化诊断、`decide` 有类型洞与接口压缩摘要

- **`--llm-compact` 结构化诊断**：`giftc check --llm-compact`（`crates/gift-cli/src/llm_compact_diag.rs`）将单条因果诊断压缩至 `< 40 Token`，采用固定四段单行格式 `code | file:line:col | counterexample | patch`。
- **`decide` 有类型洞（Typed Holes）工作流**：允许先编写含 `decide` 洞的契约骨架并通过 `giftc check` 锁定全局类型、效应行与不变式约束，再逐洞独立填充局部实现并分别通过 Wall 2 核验。
- **`< 450 Token` 语法与诊断速查卡**：在 `llms.txt` 顶部内联不超过 450 Token 的最小语法范例与高频禁用模式清单（详述见 §4.1 与 `LLM-9`）。
- **`GFI1` 接口摘要（10x–30x 跨文件上下文压缩）**：从二进制接口产物确定性投影导出签名、效应行、边界容量约束及 `always` / `keep` / `never` 律法，隐藏私有实现体。

## 2. `FE-07` 增量 LSP（Salsa 2022）与零外部运行时 `docs-sync`

- **Salsa 2022 增量引擎与内联提示**：LSP 服务端（`crates/gift-cli/src/lsp_v1_server.rs`）基于 Salsa 2022 与 `GFI1` 四哈希早停防火墙构建，原生支持 `textDocument/inlayHint`（透视推导类型、效应行、合成位宽与 `✓ Wall2` 徽章）及 `textDocument/hover`。
- **纯 Rust 零外部运行时 `giftc docs-sync`**（`crates/gift-cli/src/ssot_sync.rs`，`#![forbid(unsafe_code)]`）：一次执行三方 `blake3` 漂移检测、活跃文档零断链校验、`@spec(...)` 审计、`G-01`–`G-20` 目标归属校验、诊断码三方绑定校验（[`diagnostics_pending.json`](./ref/diagnostics_pending.json) D0–D5），并自动投影 `llms.txt`（`<= 800 Token`）与只读 `docs/MASTER_STATUS_TABLE.md`。

## 3. 冯·诺依曼不动点自举验证套件

- `examples/self_host_crucible/` 与机器可读清单 [`docs/spec/ref/self_host_crucible_manifest.json`](./ref/self_host_crucible_manifest.json)（`schema: gift.self-host-crucible-manifest/1`）构成前端表达力与静态核验能力的自举不动点基准：

| 编号 | 源文件 | 安全域 | 覆盖目标 | 关键语法与语义构造 |
| :--- | :--- | :---: | :--- | :--- |
| `CRUCIBLE-01` | `examples/self_host_crucible/01_wall2_gfc1_verifier.gift` | `ZoneA` | `G-02`, `G-07`, `G-09`, `G-14`, `G-17`, `G-20` | 有界 `for`、`Err(...)?` `Never` 早退、Arena 索引边界、局部栈累加器 |
| `CRUCIBLE-02` | `examples/self_host_crucible/02_workspace_governance.gift` | `ZoneB` | `G-02`, `G-05`, `G-07`, `G-09`, `G-16`, `G-18` | 纯值方法 + 唯一更新 `<-`、Perceus 原地复用、`[:]` 映射字面量、无 `else` 语句级 `when` |
| `CRUCIBLE-03` | `examples/self_host_crucible/03_escrow_clearing_noether.gift` | `ZoneA+ZoneB` | `G-01`, `G-03`, `G-06`, `G-11`, `G-13`, `G-14`, `G-15`, `G-16` | `unit USD`、`always`/`keep`/`never`、`_` 私有规则、`Untrusted<USD>`、`within 3s` |

## 4. AI-Native Token 经济学与可证伪评测协议（`LLM-1`–`LLM-10`）

### 4.1 三个独立且不可相加的 Token 预算

| 度量对象 | 冻结上限 | 当前实测 | 关系与校验判据 |
| :--- | :---: | :---: | :--- |
| `llms.txt` 全文 | $\le 800$ Token | 588 | 唯一受 `sync_monorepo_ssot` 机检门禁约束的预算 |
| `llms.txt` 顶部语法与诊断速查卡段落 | $\le 450$ Token | 未机检 | 上述 800 Token 预算的真子集，不构成额外额度 |
| 44 条完整 EBNF + 14 个全局关键字的单独编码 | $\le 650$ Token | 未机检 | 独立对象：度量文法定义本身的符号压缩率 |

### 4.2 统一裁决与可证伪协议（`LLM-1`–`LLM-10`）

| 编号 | 裁决与技术判据 | 仓内锚点 / 实现状态 |
| :---: | :--- | :--- |
| `LLM-1` | **真实期望总 Token 成本方程**：$\mathbb{E}[T_{\text{total}}] = T_{\text{sys}} + T_{\text{ctx}} + T_{\text{code}} + \sum_{r=1}^{R}(1 - p_r)(T_{\text{diag}}^{(r)} + T_{\text{retry}}^{(r)})$。所有语法取舍以最小化 $\mathbb{E}[T_{\text{total}}]$ 与最大化 `BugFree@k` 为准，摒弃单一字符数导向。 | 全局约束；`TR-28`（MDL） |
| `LLM-2` | **BPE 分词特性与 TPAN 度量**：语法紧凑度统一采用真实分词器测量的 **Tokens-per-AST-Node（TPAN）**，禁止凭肉眼字符数估算。 | 未机检（待接入 BPE 分词器测量桥接） |
| `LLM-3` | **五大高 KL 散度语法陷阱与收益准则**：显式隔离 5 类高频幻觉源（误写 `fn`/`let`/`struct`/`return`、大括号构造 `Vault {}`、悬空 `if`、手写位宽 `u64`、混用 `{}` 与 `:`）。引入 KL 散度成本的设计必须换取不可替代的形式化收益。 | `SPEC-M1` §2、`SPEC-M2` §2 |
| `LLM-4` | **跨文件上下文 10x–30x 压缩杠杆**：通过 `llms.txt` 与 `GFI1` 边界契约桩暴露导出签名、效应行与律法并隐藏私有实现体，将多文件上下文压缩 10x–30x。 | `llms.txt`、`SPEC-M6` §2.1 |
| `LLM-5` | **LL(1) 零词法反馈文法与 CFG 受限解码**：$\le 44$ 条 LL(1) 产生式可直接编译为确定性 PDA Token 掩码，接入 XGrammar / Outlines / SGLang / vLLM，目标实现 $p_{\text{syntax}} = 1$ 与 `< 0.1 ms/token` 掩码延迟。 | 未实现（尚未集成 CFG 受限解码运行时） |
| `LLM-6` | **`--llm-compact` 四段紧凑诊断**：单条结构化诊断硬限 `< 40 Token`，输出 `code \| file:line:col \| counterexample \| patch`。 | 已实现（`crates/gift-cli/src/llm_compact_diag.rs`） |
| `LLM-7` | **`decide` 有类型洞两阶段分治合成**：先生成契约骨架锁定全局不变量，再逐洞在局部上下文内独立填充并经 Wall 2 核验，打破长程生成的指数级注意力衰减。 | `SPEC-M4` §4 |
| `LLM-8` | **`Compile@1` 与 `BugFree@k` 双维度区分**：分别度量编译首过率与安全/守恒缺陷逃逸率，禁止以编译通过率替代缺陷逃逸率。 | `SPEC-M7` |
| `LLM-9` | **`< 450 Token` 零样本语法卡**：在 `llms.txt` 顶部内联不超过 450 Token 的核心三原语范例与禁用反模式清单，配合 Prompt Caching 降低零样本幻觉。 | 与 §4.1 第二行对应同一对象 |
| `LLM-10` | **`Gift-Eval-50` 可复现评测协议**：50 题分层工业任务集（算法管道 10 / 金融状态机守恒 15 / 多模块边界 10 / 并发超时恢复 10 / 安全污点 5）与 4 组基线对照；在三项通过门禁完成独立实测前，任何 AI 综合占优表述均视为待证假设。 | **未实现**（尚无题库与实测基线数据） |

## 知识图谱关联边

- `[depends_on]` $\to$ [SPEC-00 总纲与宪法数值](./00_CONSTITUTION_AND_NUMBERS.md)
- `[depends_on]` $\to$ [SPEC-M4 静态语义与证明层](./M4_SEMANTICS_TYPES_PROOFS.md)
- `[realizes]` $\to$ [ADR-061 统一 CLI 与 LSP 内嵌提示](../adr/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md)
- `[realizes]` $\to$ [ADR-062 知识图谱 BLAKE3 投影](../adr/ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md)
- `[references]` $\to$ [CLI 参考手册](../engineering/CLI_REFERENCE.md)
