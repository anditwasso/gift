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

### 1.1 单一统一表层（`ADR-072`/`ADR-074`）与单主干管线

- 依据 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) / [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 与 [`ADR-068`](../adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md)，Gift 废除历史双表层 `detect_surface` 分派裂隙：全部主命令（`check`、`build`、`run`、`fmt`、`lsp`、`test`、`docs-sync`、`migrate`、`pareto`）无条件进入**唯一统一单表层前端管线**，不再按首词元分流为两套平行前端。
- 旧版 30 关键字表层（`fn` / `module` / `let` / `+?` 等）由唯一拒绝码 `E-MIG-LEGACY-SURFACE-REMOVED` 静态拒收，不设任何放行开关（参见 [`ADR-068`](../adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md)）。
- **单主干收敛边界**：`tests/conformance/crucible/` 下全部 6 份自举与一致性模块统一以 `ADR-072`/`ADR-074` 单一表层作为唯一规范输入基准；不再维护任何双表层兼容分支或隐式回退路径。

### 1.2 结构化诊断、`decide("reason")` 有类型洞与接口压缩摘要

- **`--llm-compact` 结构化诊断**：`giftc check --llm-compact`（`crates/gift-cli/src/tools/llm_compact_diag.rs`）将单条因果诊断压缩至 `< 40 Token`，采用固定四段单行格式 `code | file:line:col | counterexample | patch`。
- **`decide("reason")` 有类型洞（Typed Holes，`LLM-7`）**：依据 `ADR-072`/`ADR-074`，`decide("reason")` 彻底释放并专用于**有类型洞表达式**，不再与顶层规则声明冲突。开发与合成流程可先编写含 `decide("reason")` 洞的契约骨架并通过 `giftc check` 锁定全局类型、效应行与不变式约束，再逐洞独立填充局部实现并分别通过 Wall 2 核验；任何未填充的 `decide("reason")` 洞在证据格中强制降级为 `Draft`，阻断 `Proven` 传递证明（见 `SPEC-M4` §4）。
- **`< 450 Token` 统一语法与反模式速查卡**：在 `llms.txt` 顶部内联不超过 450 Token 的 `ADR-072`/`ADR-074` 最小语法范例与高频反模式清单（详述见 §4.1 与 `LLM-9`）。
- **`GFI1` 接口摘要（10x–30x 跨文件上下文压缩）**：从二进制接口产物确定性投影导出签名、效应行、边界容量约束及 `always` / `keep` / `never` 律法，隐藏私有实现体。

### 1.3 两级渐进式日常 CLI（`--help` 与 `--help-all`）与脚手架/交互命令

- **两级命令展示（`--help` vs `--help-all`）**：`giftc --help` 仅暴露高频日常开发命令面（`new`、`init`、`check`、`run`、`test`、`build`、`fmt`、`watch`、`repl`、`debug`、`lsp`），降低认知负荷；`giftc --help-all` 展开全部专家分组命名空间（证明核验、迁移、SSOT 同步、Pareto 评测与诊断自检等），并保持顶层历史命令别名的 100% 向后兼容（详见 [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)）。
- **日常开发闭环子命令**：
  - `giftc new <name>` 与 `giftc init`：生成包含规范 `gift.toml` 与入口模块的最小可编译工程骨架；
  - `giftc watch`：监听源码变更并触发增量检查与测试，缩短编辑—验证反馈回路；
  - `giftc repl`：基于 `gift-vm` 提供交互式求值与类型/效应即时探查会话。

### 1.4 运行时最小权限能力门禁（Deno 风格 `--allow-*` 策略）

- **默认拒绝原则（Default-Deny）**：`giftc run` 在未显式授权时默认拒绝一切 Zone B / Zone C 外部宿主副作用（文件系统、网络、环境变量、数据库、子进程、墙钟与熵源）。
- **细粒度能力标志**：支持 Deno 风格的显式能力授权参数：`--allow-read[=<path>]`、`--allow-write[=<path>]`、`--allow-net[=<host>]`、`--allow-env[=<var>]`、`--allow-db`、`--allow-run`、`--allow-clock`、`--allow-entropy` 以及显式全开开关 `--allow-all`。
- **静动一致校验**：模块声明的静态效应行必须在启动阶段与 CLI 授予的能力集合进行子集核对；任何未获授权的宿主调用均在适配器边界确定性拦截，禁止隐式环境权限泄漏。

### 1.5 四级快速测试分层运行器（`scripts/test_fast.py`）

- 仓库提供四级快速测试分层运行器（[`scripts/test_fast.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/test_fast.py)，由 [`justfile`](../../justfile) 封装为 `test-t0`..`test-t3` 与 `test-sota-wheels`）：
  - **T0（静态 SSOT 门禁）**：仅运行纯 Python `scripts/check_ssot.py` 宪法级静态检查，零 Rust 编译开销；
  - **T1（快速增量单测）**：针对核心变更 crate 运行轻量级单元测试；
  - **T2（全工作区与 `--sota-wheels` 桥接验证）**：覆盖全工作区测试及 `--sota-wheels` 特性下编解码、高精度数值与密码安全桥接一致性校验；
  - **T3（全量发布前闭环）**：执行完整自举一致性套件与端到端确定性重放验证。

## 2. `FE-07` 增量 LSP（Salsa 2022）与零外部运行时 `docs-sync`

- **Salsa 2022 增量引擎与内联提示**：LSP 服务端（`crates/gift-cli/src/lsp/server.rs`）基于 Salsa 2022 与 `GFI1` 四哈希早停防火墙构建，原生支持 `textDocument/inlayHint`（透视推导类型、效应行、合成位宽与 `✓ Wall2` 徽章）及 `textDocument/hover`。
- **纯 Rust 零外部运行时 `giftc docs-sync`**（`crates/gift-cli/src/ssot/ssot_sync.rs`，`#![forbid(unsafe_code)]`）：一次执行三方 `blake3` 漂移检测、活跃文档零断链校验、`@spec(...)` 审计、`G-01`–`G-20` 目标归属校验、诊断码三方绑定校验（单一权威 [`docs/spec/ref/diagnostics.json`](./ref/diagnostics.json)），并同步校验 `llms.txt`（全文 `< 800 Token`，顶部内联 `< 450 Token` `ADR-072`/`ADR-074` 速查卡）与只读 `docs/MASTER_STATUS_TABLE.md`。

### 2.1 DAP 1.68 与 `GFTREC01` 时间旅行调试协议（模式 A / B / C）

- `giftc debug` 实现标准 Debug Adapter Protocol（DAP）1.68 与确定性 `GFTREC01` 执行录制/检查点重放协议，统一支持三种运行模式：
  - **模式 A（实时前向调试）**：直接附着 `gift-vm` 会话，支持源码断点、前向单步（`next`、`stepIn`、`stepOut`）以及局部变量与效应状态检视；
  - **模式 B（`GFTREC01` 录制与确定性时间旅行回放）**：将指令步进与宿主输入事件持久化为 `GFTREC01` 录制日志，支持逆向单步（`stepBack`、`reverseContinue`）与历史检查点精确跳转，保证多次重放逐比特确定一致；
  - **模式 C（IDE `stdio` DAP 1.68 适配器）**：通过标准输入输出暴露无状态 JSON-RPC DAP 1.68 传输通道，供主流编辑器（VS Code、Neovim、Zed 等）无缝接入实时调试与时间旅行回放。

## 3. 冯·诺依曼不动点自举验证套件

- `tests/conformance/crucible/` 下全部 6 份基准模块与机器可读清单 [`docs/spec/ref/self_host_crucible_manifest.json`](./ref/self_host_crucible_manifest.json)（`schema: gift.self-host-crucible-manifest/1`）构成前端表达力与静态核验能力的自举不动点基准。其中清单索引的 3 份核心自举模块如下（其余 3 份配套规范用例 `lexer_fsm.gift`、`ledger_transition.gift`、`risk_rule_engine.gift` 见 [`SPEC-M8` §4](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)）：

| 编号 | 源文件 | 安全域 | 覆盖目标 | 关键语法与语义构造 |
| :--- | :--- | :---: | :--- | :--- |
| `CRUCIBLE-01` | `tests/conformance/crucible/wall2_gfc1_verifier.gift` | `ZoneA` | `G-02`, `G-07`, `G-09`, `G-14`, `G-17`, `G-20` | 有界 `for`、`Err(...)?` `Never` 早退、Arena 索引边界、局部栈累加器 |
| `CRUCIBLE-02` | `tests/conformance/crucible/workspace_governance.gift` | `ZoneB` | `G-02`, `G-05`, `G-07`, `G-09`, `G-16`, `G-18` | 纯值方法 + 唯一更新 `<-`、Perceus 原地复用、`[:]` 映射字面量、无 `else` 语句级 `when` |
| `CRUCIBLE-03` | `tests/conformance/crucible/escrow_clearing_noether.gift` | `ZoneA+ZoneB` | `G-01`, `G-03`, `G-06`, `G-11`, `G-13`, `G-14`, `G-15`, `G-16` | `unit USD`、`always`/`keep`/`never`、`_` 私有规则、`Untrusted<USD>`、`within 3s` |

## 4. AI-Native Token 经济学与可证伪评测协议（`LLM-1`–`LLM-10`）

### 4.1 三个独立且不可相加的 Token 预算

| 度量对象 | 冻结上限 | 当前状态 | 关系与校验判据 |
| :--- | :---: | :---: | :--- |
| `llms.txt` 全文 | $< 800$ Token | 已机检 | 唯一受 `sync_monorepo_ssot` 硬门禁约束的整体预算 |
| `llms.txt` 顶部 `ADR-072`/`ADR-074` 语法与反模式速查卡段落 | $< 450$ Token | 已内联 | 上述 800 Token 预算的真子集，不构成额外额度 |
| 完整 EBNF（$\le 44$ 条）+ 冻结关键字表的单独编码 | $\le 650$ Token | 待接入 BPE 机检（v1.1+） | 独立对象：度量文法定义本身的符号压缩率 |

### 4.2 统一裁决与可证伪协议（`LLM-1`–`LLM-10`）

本表为仓库内 `LLM-1`–`LLM-10` 唯一权威台账，严格区分 **v1.0 已验证/已冻结项** 与 **v1.1+ 待实现演进项**：

| 编号 | 裁决与技术判据 | 阶段与仓内锚点 / 实现状态 |
| :---: | :--- | :--- |
| `LLM-1` | **真实期望总 Token 成本方程**：$\mathbb{E}[T_{\text{total}}] = T_{\text{sys}} + T_{\text{ctx}} + T_{\text{code}} + \sum_{r=1}^{R}(1 - p_r)(T_{\text{diag}}^{(r)} + T_{\text{retry}}^{(r)})$。所有语法取舍以最小化 $\mathbb{E}[T_{\text{total}}]$ 与最大化 `BugFree@k` 为准，摒弃单一字符数导向。 | **v1.0 规范冻结**：全局优化判据；`TR-28`（MDL） |
| `LLM-2` | **BPE 分词特性与 TPAN 度量**：语法紧凑度统一采用真实分词器测量的 **Tokens-per-AST-Node（TPAN）**，禁止凭肉眼字符数估算。 | **v1.1+ 演进项**：尚未接入真实 BPE 分词器 TPAN 机检桥接 |
| `LLM-3` | **五大高 KL 散度语法陷阱与收益准则**：显式隔离 5 类高频幻觉源（误写 `fn`/`let`/`struct`/`return`、大括号构造 `Vault {}`、悬空 `if`、手写位宽 `u64`、混用 `{}` 与 `:`）。引入 KL 散度成本的设计必须换取不可替代的形式化收益。 | **v1.0 已验证**：`ADR-072`/`ADR-074` 统一表层、`SPEC-M1` §2、`SPEC-M2` §2 静态拦截 |
| `LLM-4` | **跨文件上下文 10x–30x 压缩杠杆**：通过 `llms.txt` 与 `GFI1` 边界契约桩暴露导出签名、效应行与律法并隐藏私有实现体，将多文件上下文压缩 10x–30x。 | **v1.0 已验证**：`llms.txt`、`GFI1` 接口投影（`crates/gift-cli/src/ssot/ssot_sync.rs`） |
| `LLM-5` | **LL(1) 零词法反馈文法与 CFG 受限解码**：$\le 44$ 条 LL(1) 产生式可直接编译为确定性 PDA Token 掩码，接入 XGrammar / Outlines / SGLang / vLLM，目标实现 $p_{\text{syntax}} = 1$ 与 `< 0.1 ms/token` 掩码延迟。 | **v1.1+ 演进项**：文法已满足 LL(1)，但尚未集成 CFG 受限解码运行时 |
| `LLM-6` | **`--llm-compact` 四段紧凑诊断**：单条结构化诊断硬限 `< 40 Token`，输出 `code \| file:line:col \| counterexample \| patch`。 | **v1.0 已验证**：已实现（`crates/gift-cli/src/tools/llm_compact_diag.rs`） |
| `LLM-7` | **`decide("reason")` 有类型洞两阶段分治合成**：`ADR-072`/`ADR-074` 释放 `decide("reason")` 专作有类型洞；先生成契约骨架锁定全局不变量，再逐洞在局部上下文内独立填充并经 Wall 2 核验，打破长程生成的指数级注意力衰减。 | **v1.0 语义冻结**：`ADR-072`/`ADR-074` 与 `SPEC-M4` §4（防空洞证明格绑定） |
| `LLM-8` | **`Compile@1` 与 `BugFree@k` 双维度区分**：分别度量编译首过率与安全/守恒缺陷逃逸率，禁止以编译通过率替代缺陷逃逸率。 | **v1.0 规范冻结 / v1.1+ 实测**：缺陷闸门由 `SPEC-M7` Wall 2 承担，批量指标随 `LLM-10` 实测 |
| `LLM-9` | **`< 450 Token` 零样本语法与反模式速查卡**：在 `llms.txt` 顶部内联不超过 450 Token 的 `ADR-072`/`ADR-074` 核心三原语范例与禁用反模式清单，配合 Prompt Caching 降低零样本幻觉。 | **v1.0 已落地**：已内联至 `llms.txt` 顶部（与 §4.1 第二行对应同一对象） |
| `LLM-10` | **`Gift-Eval-50` 可复现评测协议**：50 题分层工业任务集（算法管道 10 / 金融状态机守恒 15 / 多模块边界 10 / 并发超时恢复 10 / 安全污点 5）与 4 组基线对照；在三项通过门禁完成独立实测前，任何 AI 综合占优表述均视为待证假设。 | **v1.1+ 演进项**：尚无题库与实测基线数据，严禁提前宣称综合占优 |

## 知识图谱关联边

- `[depends_on]` $\to$ [SPEC-00 总纲与宪法数值](./00_CONSTITUTION_AND_NUMBERS.md)
- `[depends_on]` $\to$ [SPEC-M4 静态语义与证明层](./M4_SEMANTICS_TYPES_PROOFS.md)
- `[realizes]` $\to$ [ADR-061 统一 CLI 与 LSP 内嵌提示](../adr/superseded/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md)
- `[realizes]` $\to$ [ADR-062 知识图谱 BLAKE3 投影](../adr/ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md)
- `[realizes]` $\to$ [ADR-068 单一表层无历史兼容](../adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md)
- `[references]` $\to$ [CLI 参考手册](../reference/CLI_REFERENCE.md)
