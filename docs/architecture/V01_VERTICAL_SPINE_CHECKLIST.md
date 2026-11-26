# Gift v0.1 最小活体纵贯闭环实施清单（EB-3）

- **文档标识**：`GIFT-ARCH-V01-SPINE-EB3` · **版本 `v0.1`**
- **信息架构定位**：`docs/architecture/` 工程实施清单 —— 规范 Gift v0.1 最小活体纵贯闭环（EB-3）的五项可证伪验收目标、逐文件改造增量与验证命令；语言表层词表与文法以 [`docs/spec/ref/tokens.json`](../spec/ref/tokens.json) 与 [`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf) 为唯一权威，架构基准以 [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) 与 [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) 为准。
- **遵循标准**：RFC 2119 / RFC 8174（规范性关键词 **MUST**、**MUST NOT**、**SHALL**、**SHOULD**）
- **状态边界**：本文档基于静态源码与规格核查编制；所有需调用 Rust 工具链（`cargo`）或 Lean 4 工具链（`lake`）的构建与运行项均标注为待本地或 CI 执行的验收命令，不预设执行结果。

## 1. 闭环范围与五项验收目标总览

Gift v0.1 最小活体纵贯闭环（EB-3）要求单主干编译器前端、核心验证链路、形式化证明库、Rust 工作区与静态门禁在锁定规格下形成完整闭环。全部五项验收目标及其权威入口如下：

| 目标编号 | 验收目标 | 核心范围与权威文件 | 验收判定准则 |
| :--- | :--- | :--- | :--- |
| **T1** | Rust 词法与 CST 表层升级（`14+3+2` -> P-1 22 词） | `v27_unified_lexer.rs`、`v27_unified_cst.rs`、`tokens.json`、`grammar.ebnf` | 16 全局 + 4 上下文 + 2 循环域共 22 词；`type`/`fn`/`\|`/`?`/`\|>`/元组/`Vault(..base, f: v)`/`DecLit`/`min` 完整落地；`;` 与 `/*` 触发硬诊断；维持单 Token 前瞻 LL(1) |
| **T2** | 6 项黄金坩埚样例端到端编译与 Wall 2 核验 | `tests/conformance/crucible/*.gift`、`crates/gift-verifier/src/lib.rs` | 6/6 样例经编译生成 Rust-0 与 `GFC1 v2` 证书，经 `verify_wall2_bundle(..., strict = true)` 全部返回 `WALL2 PASS` 且 `cert_verified = true` |
| **T3** | 64 模块 Lean 4 形式化构建与公理白名单审计 | `proofs/lean4/Gift/`（`Gift01`..`Gift64`）、`proofs/lean4/Audit/AxiomCheck.lean` | `lake build` 零警告通过（`warningAsError = true`），`lake exe axiom-check` 输出零自定义公理、零 `unsafe`、仅依赖标准 TCB 三公理 |
| **T4** | 11-Crate Rust 2024 工作区全量测试 | 根目录 `Cargo.toml` 声明的 11 个工作区 Crate | `cargo check --workspace --all-targets --locked` 与 `cargo test --workspace --locked` 全量通过，全工作区维持 `#![forbid(unsafe_code)]` |
| **T5** | 4 项零外部依赖 Python 静态 CI 门禁 | `scripts/check_ssot.py`、`check_ll1_grammar.py`、`check_pareto_16cell.py`、`gen_ssot_projections.py` | 4/4 脚本在无编译工具链环境下均以退出码 `0` 通过且投影文件零漂移 |

## 2. 目标一：Rust 词法分析器与 CST 解析器逐文件增量（`14+3+2` -> P-1 22 词）

当前前端代码 [`crates/gift-v1-frontend/src/frontend/v27_unified_lexer.rs`](../../crates/gift-v1-frontend/src/frontend/v27_unified_lexer.rs)（617 行）与 [`crates/gift-v1-frontend/src/frontend/v27_unified_cst.rs`](../../crates/gift-v1-frontend/src/frontend/v27_unified_cst.rs)（1,618 行）仍停留在 `14+3+2`（19 词）表层，尚未与 [`docs/spec/ref/tokens.json`](../spec/ref/tokens.json)（`version: "5.0.0"`，P-1 零重载 22 词拐点）对齐。逐文件改造增量如下：

### 2.1 `crates/gift-v1-frontend/src/frontend/v27_unified_lexer.rs`

| 改造维度 | 当前实现位置与现状 | P-1 锁定目标（对齐 `tokens.json` v5.0.0） | 诊断码与约束 |
| :--- | :--- | :--- | :--- |
| **关键字分层表** | 第 17–28 行：`GLOBAL_KEYWORDS` 14 词，`CONTEXTUAL_KEYWORDS` 3 词（`by`/`within`/`round`），`LOOP_KEYWORDS` 2 词（`break`/`continue`） | 升级为 `16+4+2` = 22 词：`GLOBAL_KEYWORDS` 新增 `"type"`（`KwType`）与 `"fn"`（`KwFn`）；`CONTEXTUAL_KEYWORDS` 显式补齐 `"in"`（共 4 词）；`LOOP_KEYWORDS` 保持 2 词；同步更新 `TokenKind` 与 `scan_ident_or_keyword`（第 579–607 行） | 关键字总量 **MUST** 严格等于 22；`in`/`by`/`within`/`round` 在词法层保持上下文判定，不污染全局保留字 |
| **管道与和类型分隔符 `\|` / `\|>`** | 第 421–432 行：仅识别 `\|\|`（`OrOr`），单独 `\|` 直接报 `E-LEX-UNEXPECTED-CHAR` | 在 `TokenKind` 新增 `Pipe`（`\|`）与 `PipeGt`（`\|>`）；在 `b'\|'` 分支按下一字节分派：`\|\|` -> `OrOr`，`\|>` -> `PipeGt`，其余 -> `Pipe` | `\|` 服务于和类型变体与 `match` 或模式；`\|>` 服务于拉式管道组合 |
| **传播与可选运算符 `?`** | 第 433–449 行：`?.` 报 `E-SYN-FORBIDDEN-OPT-CHAIN`，单独 `?` 报 `E-LEX-UNEXPECTED-CHAR` | 保留 `?.` 硬拒绝；新增 `TokenKind::Question`（`?`），在 `b'?'` 非 `.` 分支发射 `Question` | `?.` **MUST** 维持 `E-SYN-FORBIDDEN-OPT-CHAIN` 硬拒绝 |
| **精确十进制定点 `DecLit`** | 第 114、532–544 行：含小数点数值发射 `TokenKind::FloatLit` | 移除 `TokenKind::FloatLit`，替换为 `TokenKind::DecLit`（Zone A/B 零原始浮点词元）；按 `tokens.json` 规划补齐 `SciLit`、`HexLit`、`BinLit`、`OctLit` 与 `UnitSuffix` | `raw_float_literal_token` **MUST** 为 `false`；小数点扫描需继续与范围符 `..` 及成员访问 `.ident` 无歧义区分 |
| **时长字面量后缀 `min` / `h`** | 第 561–576 行：`match_duration_suffix` 候选集为 `[b"ms", b"us", b"ns", b"s", b"m"]`，其中 `m` 与 SI 米单位冲突 | 将候选集更新为 `[b"min", b"ms", b"us", b"ns", b"s", b"h"]`（按最长前缀优先匹配，且优先于 `UnitSuffix`），同时支持带小数部分的时长字面量 | `min` **MUST** 替代 `m` 以消除分钟与 SI 长度单位米的词法冲突 |
| **硬禁令 `;` 与 `/*`** | 第 137、335 行合法发射 `TokenKind::Semicolon`；第 283–311 行允许嵌套块注释 `/* ... */` | 删除 `TokenKind::Semicolon` 合法路径，遇到 `;` 直接记录诊断 `E-SYN-NO-SEMICOLON`；删除 `skip_whitespace_and_comments` 中的块注释跳过逻辑，遇到 `/*` 直接记录诊断 `E-LEX-NO-BLOCK-COMMENT` | 仅允许 `//` 行注释；四项硬禁令（`;`、`?.`、`@`、`/*`）**MUST** 与 `tokens.json` 的 `forbidden_lexemes` 逐项一致 |
| **字符串与插值词法模式** | 第 471–519 行：单态 `scan_string`，仅支持基础 `StrLit` | 按 `tokens.json` `lexer_modes` 引入 `Normal` / `Str` / `Interp` 三态栈，支持 `InterpStart`/`InterpEnd`、`RawStrLit`、`ByteStrLit`、`TripleStrLit` | 大括号嵌套深度归零时必须精确弹栈回退至 `Str` 模式 |

### 2.2 `crates/gift-v1-frontend/src/frontend/v27_unified_cst.rs`

| 改造维度 | 当前实现位置与现状 | P-1 锁定目标（对齐 `grammar.ebnf`） | LL(1) 与语法约束 |
| :--- | :--- | :--- | :--- |
| **顶层声明与正交构词** | 第 76–82、553–741 行：`CstItem` 仅含 `Unit`/`Port`/`Decide`/`Invariant`/`TopBind`；`unit` 承担记录定义，`decide` 承担顶层函数 | 新增 `CstItem::Type(TypeDecl)` 与 `CstItem::Fn(FnDecl)`：`type` 统一承载数据记录（`type Point(x: Int)`）、代数和类型（`type Expr = \| Lit(Int) \| Add(Expr, Expr)`）、类型别名与含 `always`/`keep`/`never` 的状态实体（`type Escrow { ... }`）；`fn` 承载顶层函数、实体方法与端口函数签名；`unit` 收敛为量纲与货币声明（`unit USD`、`unit Speed = Meter / Second`）；`decide` 从顶层移除并收敛为表达式级类型洞 `decide("reason")` | 严格维持单 Token 前瞻 `peek()`，**MUST NOT** 引入 `peek2()` 或回溯 |
| **移除 `;` 宽容消费** | 第 664–666、879–881、889–891、907–909 行：在 `PortDecl`、`Stmt`、`BindStmt` 末尾可选消费 `TokenKind::Semicolon` | 全部删除对 `TokenKind::Semicolon` 的分支处理，由词法层 `E-SYN-NO-SEMICOLON` 统一拦截 | 语句终止完全由结构定界与换行延续规则决定 |
| **元组类型与可选后缀 `T?`** | 第 152–168、778–837 行：`CstType` 仅支持 `Named`/`List`/`Map`/`Unit`，`LParen` 分支仅接受空 `()` | 扩展 `CstType` 新增 `Tuple(Vec<CstType>, Span)` 与 `Optional(Box<CstType>, Span)`；在 `parse_type` 的 `LParen` 分支通过左因子分解区分 `()` 与 `(T1, T2, ...)`，并在类型解析尾部检查 `TokenKind::Question` | 兼容函数/端口返回签名中的 `! Effect` 效果行前缀与 `Outcome<T, E>` |
| **管道 `\|>` 与后缀 `?`** | 第 290–307、1144–1363 行：无 `PipeGt` 优先级层，无后缀 `?` 节点 | 在表达式优先级链中接入 `PipeGt`（`Expr::Pipe` 或 `BinaryOp::Pipe`）；在 `parse_postfix` 循环（第 1322–1361 行）新增 `TokenKind::Question` 分支构造 `Expr::TryPropagate` | 保持运算符结合性与 `grammar.ebnf` 机械检查结果一致 |
| **元组表达式与模式** | 第 1410–1415 行：`LParen` 仅解析单括号分组 `(expr)`；`Pattern`（第 263–272 行）无元组模式 | 在 `parse_primary` 的 `LParen` 分支左因子分解 `()`、分组 `(e)` 与多元元组 `(e1, e2, ...)`（`Expr::TupleLit`）；在 `parse_pattern` 新增 `Pattern::Tuple` 与 `\|` 或模式 `Pattern::Or`；在 `MatchArm` 增设 `when` 只读守卫 | 逗号歧义通过单前瞻左因子分解消除，零回溯 |
| **记录更新 `Vault(..base, f: v)`** | 第 310–318、1555–1593 行：`CallArg` 仅有 `Positional` 与 `Named`，不支持 `..base` | 扩展 `CallArg` 新增 `BaseSpread(Expr)`（或在 `Expr::Construct` 中增设 `base: Option<Box<Expr>>`）；在 `parse_arg_list` 中允许首项匹配 `TokenKind::DotDot` 后接基础表达式，再接命名覆盖字段 `f: v` | `..base` **MUST** 仅允许出现在构造器参数列表首位且至多出现一次 |
| **`Literal::Dec` 与 `for` 循环收敛** | 第 324、1077–1080、1384–1387 行使用 `Literal::Float`；第 944–985 行 `for` 仅接受 `for ident in expr` | 将 `Literal::Float` 替换为 `Literal::Dec(String)`；扩展 `parse_for_stmt` 兼容集合迭代（`for pat in xs`）与良基条件循环（`for cond by rank`）；在 `parse_primary` 新增 `TokenKind::KwDecide` 解析 `decide("reason")` | 同步更新 `GRAMMAR_PRODUCTION_COUNT` 常量以对齐 `grammar.ebnf` 实际产生式数 |

### 2.3 下游直连同步文件（单主干无分叉约束）

为保证新 CST 节点贯通至 `SemanticProjectIR` 与 Rust-0 代码生成，以下同 Crate 下游文件 **MUST** 随 T1 同步更新：

1. `crates/gift-v1-frontend/src/frontend/v27_unified_direct_lower.rs`：实现 `CstItem::Type`（记录、和类型、状态实体与不变式）、`CstItem::Fn`、`Expr::Pipe`、`Expr::TryPropagate`、`Expr::TupleLit`、`CallArg::BaseSpread`、`Literal::Dec` 与 `decide("reason")` 向统一 IR 的直连降级。
2. `crates/gift-v1-frontend/src/frontend/unified_check_pipeline.rs`：将 `v27_unified_lexer` + `v27_unified_cst` + `v27_unified_direct_lower` 接通至类型检查、效果行检查与证明义务生成管线。
3. `crates/gift-v1-frontend/src/frontend/formatter.rs`：适配无分号、无块注释、`type`/`fn`/`\|`/`\|>`/`?`/`Vault(..base, f: v)` 的幂等格式化输出。

## 3. 目标二：6 项黄金坩埚样例端到端编译与 Wall 2 核验

### 3.1 6 项黄金坩埚样例清单（`tests/conformance/crucible/`）

| 序号 | 样例文件（相对路径） | 行数 | 覆盖的 P-1 语法与核心验证特征 |
| :--- | :--- | :---: | :--- |
| **#1** | [`tests/conformance/crucible/wall2_gfc1_verifier.gift`](../../tests/conformance/crucible/wall2_gfc1_verifier.gift) | 59 | Zone A 有界 `for`、代数和类型（`GfcRule`/`GfcVerifyError`）、`when` 臂守卫、`Outcome<T, E>` 与 `?` 早退、零 `unsafe` 边界 |
| **#2** | [`tests/conformance/crucible/workspace_governance.gift`](../../tests/conformance/crucible/workspace_governance.gift) | 122 | `type`、`fn`、`bind`、`when`/`else`、状态跃迁 `<-`/`+=`、`WriteLease(..base, f: v)` 记录更新、良基条件循环 `for cond by rank` |
| **#3** | [`tests/conformance/crucible/escrow_clearing_noether.gift`](../../tests/conformance/crucible/escrow_clearing_noether.gift) | 57 | 物理/货币量纲 `unit USD`、`Untrusted<USD>` 污点追踪、`always`/`keep`/`never` 守恒不变式、`round(..., HalfEven)`、`within 3s` |
| **#4** | [`tests/conformance/crucible/lexer_fsm.gift`](../../tests/conformance/crucible/lexer_fsm.gift) | 213 | `type LexerFsm` 非空洞状态不变式、`TokenKind`/`LexState`/`LexError` 代数和类型、`for cond by rank`、`within` 端口截止期限 |
| **#5** | [`tests/conformance/crucible/ledger_transition.gift`](../../tests/conformance/crucible/ledger_transition.gift) | 150 | `type LedgerPair` 双向守恒不变式、`Vault(..base, f: v)` 记录更新、`SettlementStatus`/`LedgerError` 和类型、`within 100ms` |
| **#6** | [`tests/conformance/crucible/risk_rule_engine.gift`](../../tests/conformance/crucible/risk_rule_engine.gift) | 168 | `type RiskEngine` 重入与罚则不变式、线性租约 `GuardLease`、`Verdict`/`SanctionTier`/`RiskRule`/`RiskError` 和类型、Zone C 超时边界 |

### 3.2 Wall 2 独立核验入口与验收标准（`crates/gift-verifier/src/lib.rs`）

依据 [`crates/gift-verifier/src/lib.rs`](../../crates/gift-verifier/src/lib.rs)（73 行，强制 `#![forbid(unsafe_code)]`、`#![deny(clippy::indexing_slicing)]`、`#![deny(clippy::unwrap_used)]`、`#![deny(clippy::expect_used)]`）与 [`crates/gift-verifier/src/main.rs`](../../crates/gift-verifier/src/main.rs)，每项样例均 **MUST** 通过两阶段 Wall 2 核验：

1. **阶段 A（Rust-0 AST 与栈帧上界核验）**：调用 `rust0_ast_verifier::verify_rust0_source(rust0_src, ast_cfg)`，验证生成的 Rust-0 源码无违禁结构且最大调用链估算栈深不超过 `CORE_M0_MAX_STACK_BYTES`（默认 `16384` 字节）；违规返回 `Wall2Error::Ast`（CLI 退出码 `10`）。
2. **阶段 B（`GFC1 v2` 证书与三重哈希绑定核验）**：调用 `Gfc1V2Cert::parse_and_verify(raw_cert, strict)` 与 `cert.verify_bindings(&BindingInputs { gift_src, rust0_src, target_bin })`，并强制检查 `cert.meta.max_stack_bytes as usize <= ast_cfg.max_stack_bytes`；违规返回 `Wall2Error::Cert`（CLI 退出码 `11`）。

端到端本地验证命令模板（对上述 6 项样例逐一执行，以 `--strict` 模式零信任洞通过）：

```bash
# 对 tests/conformance/crucible/*.gift 逐项编译并执行 Wall 2 严格核验
cargo run -p gift-cli --bin giftc --locked -- spine build <crucible.gift>
cargo run -p gift-verifier --bin gift-verifier --locked -- \
  --rust0 <out.rs> \
  --cert <out.gfc1> \
  --gift-src <crucible.gift> \
  --strict \
  --max-stack 16384
```

验收准则：6/6 样例全部输出 `WALL2 PASS: ... cert_verified=true`，退出码均为 `0`。

## 4. 目标三：64 模块 Lean 4 形式化构建与 `AxiomCheck` 审计

### 4.1 Lean 4 项目配置与 64 模块树布局

- **工具链锁定**：[`proofs/lean4/lean-toolchain`](../../proofs/lean4/lean-toolchain) 锁定 `leanprover/lean4:v4.36.0`。
- **Lake 构建配置**：[`proofs/lean4/lakefile.toml`](../../proofs/lean4/lakefile.toml) 强制启用 `autoImplicit = false`、`relaxedAutoImplicit = false`、`warningAsError = true`；默认目标为 `["Gift", "Audit"]`，并提供可执行审计目标 `axiom-check`（入口 `Audit.AxiomCheck`）。
- **模块数量与目录分布**：共 73 个 `.lean` 文件，包含 1 个总伞模块 [`proofs/lean4/Gift.lean`](../../proofs/lean4/Gift.lean)、7 个领域聚合模块、1 个公理审计入口 [`proofs/lean4/Audit/AxiomCheck.lean`](../../proofs/lean4/Audit/AxiomCheck.lean) 及 **64 个叶证明模块（`Gift01`..`Gift64`）**：

| 领域目录（`proofs/lean4/Gift/`） | 领域聚合文件 | 叶证明模块数 | 代表性模块 |
| :--- | :--- | :---: | :--- |
| `Core/` | `Gift/Core.lean` | 12 | `Gift01_CoreSoundness`、`Gift36_CoreM0DoubleBufferAndBumpArena`、`Gift41_HaltingRiceDiagonalizationLaw1`、`Gift57_PerceusAndZoneCSoundness` |
| `Distributed/` | `Gift/Distributed.lean` | 9 | `Gift06_DistributedCalmMpstLocks`、`Gift42_CapTheoremAndBft3fPlus1Law5`、`Gift53_NoetherFrameAndAtomicityProof`、`Gift62_Hop3_LoweringDistributedParetoAndFullChain` |
| `Frontend/` | `Gift/Frontend.lean` | 9 | `Gift14_Complete44LL1Grammar`、`Gift51_FinalFrontendSyntaxProof`、`Gift56_Complete44LL1AndShannonProof`、`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain` |
| `Integration/` | `Gift/Integration.lean` | 7 | `Gift48_EndToEndWholeStackFusion`、`Gift58_UnifiedV3ClosureAndSoundness`、`Gift59_ParetoOptimalityFoundations`、`Gift64_Grand16CellAndParetoMasterTheorem` |
| `Security/` | `Gift/Security.lean` | 7 | `Gift07_SecurityIfcTiniConstantTime`、`Gift20_ZoneCFfiPanicFirewall`、`Gift21_AiAgentUntrustedPolicyGate`、`Gift44_MerkleTreeBlake3AndSlsaBinding` |
| `Semantics/` | `Gift/Semantics.lean` | 14 | `Gift04_EffectRowHandlerSoundness`、`Gift08_TotalF64OrderAndDecimalDim`、`Gift23_GiftVmBytecodeIsaAndFuel`、`Gift61_Hop2_StaticSemanticsParetoAndFullChain` |
| `Wall2/` | `Gift/Wall2.lean` | 6 | `Gift02_Wall2Gfc1Kernel`、`Gift40_ChcFixedPointAndAssumeGuarantee`、`Gift54_Wall2Rust0AndEvidenceLattice`、`Gift63_Hop4_MachineWall2ParetoAndFullChain` |

### 4.2 `AxiomCheck` 审计不变量与执行命令

[`proofs/lean4/Audit/AxiomCheck.lean`](../../proofs/lean4/Audit/AxiomCheck.lean) 通过 `Gift.Audit.auditEnvironment` 遍历 `Gift` 根命名空间下全部声明，强制检查三项不变量：零自定义 `axiom`、零 `unsafe` 定义、传递公理集合严格受限于 `[propext, Classical.choice, Quot.sound]`；同时以 `#print axioms` 显式输出 `Gift48`、`Gift58`、`Gift.Pareto`、`Gift.Hop1`–`Gift.Hop4` 与 `Gift.Grand16Cell` 主定理公理依赖。

本地与 CI 验证命令（与 [`scripts/verify_lean_zero_sorry.sh`](../../scripts/verify_lean_zero_sorry.sh) 对齐）：

```bash
REQUIRE_LAKE=1 bash scripts/verify_lean_zero_sorry.sh
# 等价直接执行：
cd proofs/lean4 && lake build && lake exe axiom-check
```

验收准则：静态扫描报告 `0 sorry, 0 admit, 0 unsafe, 0 custom axiom`；`lake build` 零警告完成；`lake exe axiom-check` 输出 `[PASS] Audited ... declarations across Gift01..Gift64.` 且退出码 `0`。

## 5. 目标四：11-Crate Rust 2024 工作区全量测试

根目录 [`Cargo.toml`](../../Cargo.toml) 显式锁定以下 11 个工作区 Crate（`members` 与 `default-members` 完全一致）：

| 序号 | Crate 路径 | 纵贯闭环职责定位 |
| :---: | :--- | :--- |
| 1 | `crates/gift-kernel-checker` | 核心类型、效果行与不变式静态检查内核 |
| 2 | `crates/gift-vm` | 确定性燃料有界字节码虚拟机（三方对拍基准之一） |
| 3 | `crates/gift-numerics` | 精确十进制定点运算、舍入模式与物理量纲代数 |
| 4 | `crates/gift-cli` | 统一命令行工具 `giftc`（`spine`、`doctor`、`docs-sync` 等） |
| 5 | `crates/gift-v1-frontend` | 词法、LL(1) CST、降级器、单主干管线与格式化器 |
| 6 | `crates/gift-security` | 3-Zone 隔离、IFC/TINI 无干涉与 Zone C 防火墙 |
| 7 | `crates/gift-codec` | 规范化线协议编解码（`GFI1`、`GFTSPAN1`、`GFC1`） |
| 8 | `crates/gift-runtime-ledger` | 账本运行时状态机与确定性持久化日志 |
| 9 | `crates/gift-ops` | 可复现构建证明、优雅关闭与运维自检 |
| 10 | `crates/gift-client-wasm` | 共享 Wasm 客户端校验器（独立 `gift-wasm-client` 档位，`< 16 KiB` 体积门禁） |
| 11 | `crates/gift-verifier` | 最小 TCB Wall 2 核验器（Rust-0 AST + 16 KiB 栈界 + `GFC1 v2` 证书） |

本地与 CI 验证命令（对齐 [`.github/workflows/rust-lean-ci.yml`](../../.github/workflows/rust-lean-ci.yml)）：

```bash
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo build -p gift-client-wasm --target wasm32-unknown-unknown --profile gift-wasm-client --locked
cargo run -p gift-cli --bin giftc --locked -- doctor
cargo run -p gift-cli --bin giftc --locked -- docs-sync --verify-ssot .
```

验收准则：11/11 Crate 全量编译与测试通过（0 失败），`gift_client_wasm.wasm` 体积严格小于 `16384` 字节，`giftc doctor` 与 `docs-sync --verify-ssot .` 均返回退出码 `0`。

## 6. 目标五：4 项静态 Python CI 门禁

仓库 `scripts/` 目录维护 4 项零外部依赖（仅依赖 Python 3.8+ 标准库）的静态门禁脚本，可在不触发 Rust 或 Lean 编译的前提下独立拦截结构漂移：

| 序号 | 门禁脚本 | 核查对象与核心断言 | 执行命令 |
| :---: | :--- | :--- | :--- |
| **G1** | [`scripts/check_ssot.py`](../../scripts/check_ssot.py) | 13 项 SSOT 与公开发布卫生门禁：工作区 Crate 数一致、零本地路径泄漏、公开发布文风禁词拦截、内部 Markdown 断链清零、概念表单一所有权、遗留路径与未合并平铺测试拦截 | `python3 scripts/check_ssot.py` |
| **G2** | [`scripts/check_ll1_grammar.py`](../../scripts/check_ll1_grammar.py) | `docs/spec/ref/grammar.ebnf` 机械化 LL(1) 文法分析：不动点求解 `NULLABLE`/`FIRST`/`FOLLOW`，验证 0 未定义非终结符、0 不可达非终结符、0 FIRST/FIRST 冲突、0 FIRST/FOLLOW 冲突、0 禁用 `;` 终结符 | `python3 scripts/check_ll1_grammar.py` |
| **G3** | [`scripts/check_pareto_16cell.py`](../../scripts/check_pareto_16cell.py) | 16 格证明矩阵与全局帕累托前沿门禁：64 个 Lean 4 叶模块零逃逸扫描（`sorry`/`sorryAx`/`axiom`/`admit`/`partial` 均为 0）、`Gift59`–`Gift64` 与 `Gift42` 主定理声明核验、13/13 跨模块导入连通性核验 | `python3 scripts/check_pareto_16cell.py` |
| **G4** | [`scripts/gen_ssot_projections.py`](../../scripts/gen_ssot_projections.py) | 确定性 SSOT 投影同步：从 `Cargo.toml`、`proofs/lean4/Gift/`、`docs/spec/ref/tokens.json`、`docs/spec/ref/grammar.ebnf` 与 `docs/` 重新生成 `docs/generated/SSOT_METRICS_SNAPSHOT.md` 与 `proofs/THEOREM_INDEX.md` 并核验零漂移 | `python3 scripts/gen_ssot_projections.py` |

验收准则：上述 4 项脚本按序执行后全部返回退出码 `0`，且 `git diff --exit-code` 在执行 `gen_ssot_projections.py` 后确认派生投影文件无未提交漂移。
