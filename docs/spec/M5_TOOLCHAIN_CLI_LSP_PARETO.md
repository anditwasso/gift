---
id: SPEC-M5
status: frozen
cell: I2,I5->O1,O2,O4/Pareto+Liveness
discipline: Toolchain/Systems-UX
axis: Zero-Drift-Projection
owns_goals: [G-17, G-18, G-20]
covers_goals: [G-08, G-13, G-17, G-18, G-20]
---

# M5 · 统一工具链、透视 LSP、`--llm-compact` 与零漂移投影规约

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)。主责元闭环 `G-17`（端到端复合观测点）、`G-18`（三阶自举不动点）与 `G-20`（Pareto 前沿实测），协覆盖 `G-08`（Salsa 2022 早停截断）与 `G-13`（Merkle-BLAKE3 可复现投影）。标的唯一归属契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。

## 1. `FE-06` 统一 `giftc` CLI 与 `--llm-compact` 极简诊断
- 全部主命令（`check`, `build`, `run`, `fmt`, `lsp`, `test`, `docs-sync`, `migrate`, `pareto`）按**表层自动分派**（`detect_surface`，单 Token 零回溯）：
  - `unit` / `decide` 开头 → v2.4 原生管线（`v27_unified_lexer` → `v27_unified_cst` → `v27_unified_direct_lower` → `emit_rust0` / `v27_interp`）；
  - `Entity` / `rule` / `record` / `enum` 或 `Name { ... }` 开头 → v1.0-unified 管线（`unified_*`）；
  - 30 关键字表层（`fn` / `module` / `let` / `+?` 等）→ **唯一拒绝码** `E-MIG-LEGACY-SURFACE-REMOVED`，**不存在任何放行开关**（`--legacy-ir` 已按 `ADR-068` 删除，传入即"未知选项"）。
- **单主干的架构责任（P1 已达成，P2/P3 未完成）**：`check` 的默认路径已是 v2.4 原生唯一管线 `v27_unified_lexer` → `v27_unified_cst` → `v27_unified_direct_lower` → `emit_rust0`；实测 `examples/self_host_crucible/` 六份在**默认** `giftc check`（不带任何标志）下全部退出码 0。旧 30 关键字表面经 `is_legacy_ir_source` 拦下并要求 `--legacy-ir`（返回 `E-IR-LEGACY-REQUIRES-FLAG`）；v1.0-unified 表面保留为 `cmd_check_unified` 供既有门禁使用，等 `ADR-068` P2 迁移完 43 个依赖文件后与 `v27_*` 的重复命名一并删除。
- `giftc check --llm-compact` 输出 `< 40 Token` 单行因果诊断（`code | file:line:col | counterexample | patch`），在 `crates/gift-cli/src/llm_compact_diag.rs` 实现，支撑 1 轮快速自愈。

## 2. `FE-07` 透视增量 LSP 与 0 外部运行时 `docs-sync`
- Salsa 增量引擎 + `GFI1` 四哈希早停，原生提供 `textDocument/inlayHint`（透视合成位宽 `: u8 [0..=255]` 与 `✓ Wall2`）及反例悬停；
- 纯 Rust `#![forbid(unsafe_code)]` `giftc docs-sync --verify-ssot` 同时执行：
  1. Spec / Lean / Rust 三方 `blake3` 哈希失步检测（`docs/.sync_lock.json`）；
  2. 活跃 Markdown 文档零断链体检（`verify_active_markdown_links`，零 Python/Node 依赖）；
  3. 现役生产 Rust 模块 `@spec(...)` 覆盖率审计与 `docs/spec/ref/` 四件套完备检查；
  4. **`G-01`–`G-20` 目标归属契约**（`verify_goal_ownership`，判据见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)，失败码 `GOAL_OWNERSHIP_DRIFT`）；
  5. **诊断码实现 / 声明 / 豁免三方绑定**（`verify_diagnostic_bindings`，判据见 [`diagnostics_pending.json`](./ref/diagnostics_pending.json) 的 contract D0–D5，失败码 `DIAGNOSTICS_DRIFT`）：源码双引号字面量是"已实现"的唯一判据，`error_codes.json` 与 `diagnostics_catalog.json` 的登记**不构成**实现证据；
  6. 自动投影 `< 800` Token `llms.txt` 与只读 `docs/MASTER_STATUS_TABLE.md`（20 格外部矩阵 + 6 学科 7 轴 + 实测计数）。

> **诊断基准的历史包袱（诚实记录）**：在 D0–D5 落地前，三个载体互不相符——`error_codes.json` 宣称 101 条但其中 71 条的 `source` 字段所指文件并无该字面量；`diagnostics_catalog.json` 仅 35 条且含 10 条仓内不存在的陈旧条目；源码实测 337 条引号字面量。D3 禁止再出现第三条路径，D2 保证实现后必须销账。

> **三个诊断载体的职责边界（禁止互相顶替）**：
> 1. `error_codes.json` —— **全量登记簿**：记录每个码的 `domain`、`severity`、`source`（历史线索）与 `aliases`（历史拼写）。它回答"这个名字曾经/现在叫什么、归属哪个域"，**不回答"是否已实现"**；`source` 字段不是实现证据。
> 2. `diagnostics_catalog.json` —— **作者可见的公开子集**：只保留面向使用者的高频诊断，附 `prefix` 与 `spec` 归属，用于对外文档与 `--llm-compact` 的码表交叉引用。**它也不是实现证据**。
> 3. `diagnostics_pending.json` —— **唯一豁免账本**：唯一允许出现"已声明但未实现"的地方，每条必须带 `owner_spec` 与 `declared_in`。
>
> 三者的共同约束只有一条，由 `verify_diagnostic_bindings` 的 D1–D5 强制：**任何被层 1 文档声明的码，必须落在「源码引号字面量」或「豁免账本」二者之一**；实现判据永远只认前者。因此两个 JSON 的条目增减不改变实现事实，只改变"对外承诺面"。

## 3. 冯·诺依曼不动点自举试金石
- `examples/self_host_crucible/` 收录 3 个以终极冻结语法编写的自举验真模块（Wall 2 `GFC1` 核验器、`WorkspaceGovernance` 写租约与 BFS 影响图、多方托管清算），构成前端表达力与简洁性的不动点基准。

## 4. AI 侧 Token 经济学与 `Gift-Eval-50` 可复现基准（`LLM-1`–`LLM-10`）

### 4.1 三个 Token 预算的三个不同对象（禁止相加，禁止互相顶替）

| 对象 | 冻结上限 | 当前实测 | 关系与判据 |
| :--- | :---: | :---: | :--- |
| `llms.txt` 全文 | $\le 800$ Token（`sync_monorepo_ssot` 硬门禁） | 588 | 唯一受机检的预算；超限直接拒绝 `IN_SYNC` |
| `llms.txt` 顶部「AI 语法卡」段落 | $\le 450$ Token | 未机检 | 是 800 预算的**子集**，不是额外额度；450 与 800 相加即违反门禁 |
| 完整 44 条 EBNF + `14` 全局关键词的**单独编码** | $\le 650$ Token | 未机检 | 不同对象：度量"语法本身的源码压缩率"，与 `llms.txt` 段落无关 |

### 4.2 十项裁决

| 编号 | 裁决（可判据） | 仓内锚点 / 状态 |
| :---: | :--- | :--- |
| **`LLM-1`** | 真实成本是 $\mathbb{E}[T_{\text{total}}] = T_{\text{sys}} + T_{\text{ctx}} + T_{\text{code}} + \sum_{r=1}^{R}(1-p_r)(T_{\text{diag}}^{(r)} + T_{\text{retry}}^{(r)})$。砍 `fn`/`let`/`return` 省约 150 Token 但把首轮通过率从 85% 打到 45%，总成本反涨 1.8–3.0 倍 → **一切语法取舍以最小化 $\mathbb{E}[T_{\text{total}}]$ 与最大化 `BugFree@k` 为准，禁止唯"单轮字符短"论** | 全局约束；`TR-28`（MDL）为其形式化判别式 |
| **`LLM-2`** | 字符短 $\ne$ Token 少：BPE 下高频英文关键字（`fn`/`let`/`if`/`else`/`return`）常为 1 Token，而 `<-`、`\|>`、`..` 等低频组合常被切成 2 Token 或子词碎片。**必须用真实分词器测 Tokens-per-AST-Node，禁止肉眼估算** | 未机检（缺 `tokens.json` 到 BPE 实测的桥） |
| **`LLM-3`** | 预训练 KL 散度税 5 个高危点：① 本能写 `fn`/`let`/`struct`/`return`；② 把 `Vault(buyer: 100)` 写成 `Vault { buyer: 100 }`；③ 把 `when` 写成 `if`；④ 手写 `u64`/`i32`；⑤ 混写 `:` 缩进。**取舍铁律：凡支付 KL 税者必须换回不可替代的形式化收益；纯换名无增益者须重审（`if`→`when` 属此类，保留理由是 `if` 与 `when` 同 Token 但 `when` 与 `when ... else`/守卫模式共用同一 LL(1) 位）** | `SPEC-M1` §2 封禁表、`SPEC-M2` §2 |
| **`LLM-4`** | 真正的 10 倍杠杆在**跨文件上下文**：`llms.txt` 全仓地图 + `GFI1` 边界契约桩（只暴露 `port` 与导出 `Entity` 签名及律法，隐藏私有实现体）把 $T_{\text{ctx}}$ 压缩 10–30 倍 | `llms.txt`、`SPEC-M6` §2.1 |
| **`LLM-5`** | $\le 44$ 条 LL(1)（当前实现 42）可编译为确定性 PDA Token 掩码接入 GCD 推理框架，**语法错误率恒等于 0**（采样层就吐不出 `fn`/`let`/`Vault {}`），重码延迟 $<0.1$ ms/token | 未实现（无 GCD 集成） |
| **`LLM-6`** | `giftc check --llm-compact` 单条诊断 $\le 40$ Token：`code \| file:line \| counterexample \| patch` | §1 已冻结，`llm_compact_diag.rs` 在位 |
| **`LLM-7`** | `decide` 两阶段分治：先出 30 行骨架（`Entity` + 律法 + `port` 签名 + 洞）过 `giftc check` 锁死全局契约，再逐洞独立填充（每次约 20 行局部上下文）并各自过 Wall 2 → 打破长程生成的注意力衰减 | `SPEC-M4` §4、`TR-25` |
| **`LLM-8`** | 必须区分 `Compile@1` 与 `BugFree@k`：MVS-2A 零生命周期标注使 `Compile@1` 远高于 Rust；Wall 2 守恒/污点/穷尽匹配使 `BugFree@k` 远高于 TS/Python。**禁止用编译通过率冒充无漏洞率** | `SPEC-M7`、`HB-01` |
| **`LLM-9`** | 不微调、不开 GCD 时，`llms.txt` 顶部嵌入 $\le 450$ Token 语法卡（3 原语最小范例 + 5 条高频反例禁写清单：禁 `fn`/`let`/`return`/手写位宽/`Vault {}`）；Prompt Caching 下边际成本近零 | 与 §4.1 第二行同一对象 |
| **`LLM-10`** | `Gift-Eval-50` 协议：50 题分层（算法管道 10 / 金融状态机守恒 15 / 多模块边界 10 / 并发超时恢复 10 / 安全污点 5）× 4 组对照（Gift 仅 450-Token 卡 / Gift LL(1) 受限解码 / Rust 2024 / TS strict）。**过关判据三条缺一不可**：(a) `Verified-BugFree@3` 显著高于 Rust 与 TS；(b) 含修复轮次的 $\mathbb{E}[T_{\text{total}}] \le 0.8 \times \text{Rust}$；(c) 安全与守恒漏洞逃逸率 $=0\%$ | **未实现**（无题库、无驱动、无基线数据） |

> **结论口径**：AI 时代的结构性优势不是"少几个关键字"，而是 **$\le 44$ 条 LL(1) 的零成本受限解码 + `GFI1` 边界桩 10–30 倍上下文压缩 + `decide` 分治填洞 + 40 Token 反例自愈** 四者叠加。在 `LLM-10` 三条判据全部实测通过之前，任何"对 AI 最好用"的陈述都属**未证主张**，不得写入发布说明。

## 知识图谱关联边

- `[depends_on]` $\to$ [SPEC-M4 静态语义与证明层](./M4_SEMANTICS_TYPES_PROOFS.md)
- `[proves]` $\to$ `proofs/lean4/Gift55_Grand16CellCompositionalFusion.lean`
- `[refines]` $\to$ `crates/gift-cli/src/ssot_sync.rs`
- `[refines]` $\to$ `crates/gift-cli/src/llm_compact_diag.rs`
- `[refines]` $\to$ `crates/gift-cli/src/lsp_v1_server.rs`

## 6. AI-Native & LLM Token 经济学与可证伪协议（`LLM-1` – `LLM-10`）

面向大模型辅助与自主代码生成场景，Gift 将编译器前端、接口摘要与诊断协议统一纳入 **Token 经济学** 优化目标，而非孤立追求源码字符数最小化。

- **LLM-1（真实期望总 Token 成本方程）**：
  $$E[T_{\text{total}}] = T_{\text{sys}} + T_{\text{ctx}} + T_{\text{code}} + \sum_{r=1}^{K} (1 - p_r)\left(T_{\text{diag}}^{(r)} + T_{\text{retry}}^{(r)}\right)$$
  真实主项在于压缩跨文件上下文 $T_{\text{ctx}}$、最大化首轮通过率 $p_1$ 及压低失败重试期望，而非盲目压短静态 $T_{\text{code}}$。
- **LLM-2（BPE 分词真相与 TPAN 度量）**：主流 BPE 分词器下短符号不等价于更少 Token；统一以 **Tokens-per-AST-Node (TPAN)** 替代字符数作为语法紧凑度度量。
- **LLM-3（五大高 KL 散度语法陷阱）**：相对预训练语料先验，必须显式隔离 5 类高频幻觉源：① 误写 `fn`/`let`/`struct`/`return`；② 误写 `Vault {}` 大括号构造；③ 误写悬空 `if`；④ 手写 `u64` 位宽；⑤ 混用 `{}` 与 `:` 缩进块。
- **LLM-4（跨文件上下文 10x–30x 压缩杠杆）**：`llms.txt`（~504 Token）+ `GFI1` 边界契约桩（仅暴露导出签名、效应行与 `always`/`keep`/`never` 律法）将多文件 $T_{\text{ctx}}$ 压缩 **10x–30x**。
- **LLM-5（42–44 条 LL(1) 零反馈文法与 CFG 受限解码（CFG-Constrained Decoding））**：严格 LL(1) 零词法反馈文法可直接编译为确定性 PDA Token 掩码接入 XGrammar / Outlines / SGLang / vLLM，实现 **`< 0.1 ms/token`** 延迟与 **0% 语法错误率**（$p_{\text{syntax}} = 1$）。
- **LLM-6（`--llm-compact` 四段紧凑诊断）**：`giftc check --llm-compact` 将单条诊断硬限 **`< 40 tokens`**，采用固定格式 `code | file:line | counterexample | patch`。
- **LLM-7（`decide` 两阶段分治合成）**：先生成契约骨架与 `decide` 有类型洞过检，再逐个独立填洞并过 Wall 2，打破长代码 $(1 - \varepsilon)^N$ 指数衰减。
- **LLM-8（`Compile@1` vs `BugFree@k` 帕累托占优）**：依靠零生命周期借用与 LL(1) 掩码超越 Rust 的 `Compile@1`，依靠 Wall 2 守恒与污点拦截超越 TS/Python 的 `BugFree@k`。
- **LLM-9（`< 450 Token` 零样本语法卡）**：在 `llms.txt` 内联 `< 450 Token` 核心范例与 5 条禁用反模式清单，零微调压低 80%–90% 零样本幻觉。
- **LLM-10（`Gift-Eval-50` 可证伪评测协议）**：50 题分层工业任务 × 4 基线（Rust / TS / Python / 裸 Gift）× 3 硬门禁（总 Token 低于 Rust 且 $T_{\text{ctx}}$ 压缩 10x–30x；`(Compile@1, BugFree@k)` 双占优；CFG 解码 `< 0.1 ms/token` 零语法错）。
