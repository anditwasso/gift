# Gift v0.1 最小活体纵贯闭环实施清单（EB-3）

- **文档标识**：`GIFT-ARCH-V01-SPINE-EB3` · **版本 `v0.1`**
- **信息架构定位**：`docs/architecture/` 工程实施清单 —— 规范 Gift v0.1 最小活体纵贯闭环（EB-3）的五项可证伪验收目标、静态/实机里程碑状态、逐文件改造契约与验证命令；语言表层词表与文法以 [`docs/spec/ref/tokens.json`](../spec/ref/tokens.json) 与 [`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf) 为唯一权威，架构基准以 [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) 与 [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) 为准，全量工具链实机回归步骤同步见 [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](../governance/LOCAL_VERIFICATION_CHECKLIST.md)。
- **遵循标准**：RFC 2119 / RFC 8174（规范性关键词 **MUST**、**MUST NOT**、**SHALL**、**SHOULD**）
- **状态边界**：本文档严格区分“静态门禁已验项（`[x]`）”与“全量工具链实机回归项（`[ ]`）”；凡依赖 Rust 2024（`cargo`）或 Lean 4.36.0（`lake`）工具链的实机编译、测试与内核核验项均保留为 `[ ]` 并附可直接复制执行的命令，不预设实机运行结果。

## 1. 闭环范围、五项验收目标与里程碑状态

Gift v0.1 最小活体纵贯闭环（EB-3）要求单主干编译器前端、核心验证链路、形式化证明库、11-Crate Rust 工作区与静态 Python 门禁在锁定规格下形成完整闭环。全部五项验收目标及其权威入口如下：

| 目标编号 | 验收目标 | 核心范围与权威文件 | 验收判定准则 |
| :--- | :--- | :--- | :--- |
| **T1** | Rust 词法与 CST 表层 P-1 22 词契约对齐 | `v27_unified_lexer.rs`、`v27_unified_cst.rs`、`tokens.json`、`grammar.ebnf` | 16 全局 + 4 上下文 + 2 循环域共 22 词；`type`/`fn`/`\|`/`?`/`\|>`/元组/`Vault(..base, f: v)`/`DecLit`/`min` 与单元测试对齐；`;` 与 `/*` 触发硬诊断；维持单 Token 前瞻 LL(1) |
| **T2** | 19 份正向示例 + 6 份 Golden Crucibles 对齐与 Wall 2 核验 | `examples/**/*.gift`、`tests/conformance/crucible/*.gift`、`crates/gift-verifier/src/lib.rs` | 19 份正向示例与 6 份 Golden Crucibles 静态对齐 P-1 语法；6/6 坩埚样例在实机经编译生成 Rust-0 与 `GFC1 v2` 证书，经 `verify_wall2_bundle(..., strict = true)` 全部返回 `WALL2 PASS` 且 `cert_verified = true` |
| **T3** | 全量 Lean 4 证明模块与定理构建及公理白名单审计（实时统计见 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 与 [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)） | `proofs/lean4/Gift/`（全量叶证明模块，见 [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)）、`proofs/lean4/Audit/AxiomCheck.lean` | 静态扫描 0 `sorry`/0 `admit`/0 `unsafe`/0 自定义 `axiom`；实机 `lake build` 零警告通过（`warningAsError = true`），`lake exe axiom-check` 仅依赖标准 TCB 三公理 |
| **T4** | 11-Crate Rust 2024 工作区全量测试 | 根目录 `Cargo.toml` 声明的 11 个工作区 Crate | 实机 `cargo check --workspace --all-targets --locked` 与 `cargo test --workspace --locked` 全量通过，全工作区维持 `#![forbid(unsafe_code)]` |
| **T5** | 4 项静态 Python CI 门禁 + `examples/` P-1 门禁与 `llms.txt` 预算 | `scripts/check_ssot.py`、`check_ll1_grammar.py`、`check_pareto_16cell.py`、`gen_ssot_projections.py`、`check_examples_p1.py`、`llms.txt` | 5/5 静态 Python 脚本在无编译工具链环境下均以退出码 `0` 通过且投影文件零漂移；根目录 `llms.txt` 严格满足 `<= 450` 词预算 |

### 1.1 静态门禁已验与全量工具链实机回归总表

#### 静态门禁已验项（`[x]`）

- [x] **全量 Lean 4 证明模块与定理静态闭环**：`proofs/lean4/Gift/` 下全部叶证明模块及定理（连同总伞模块、7 个领域聚合模块与 `AxiomCheck`，实时精确模块数与定理总数见 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 与 [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)）完成静态零逃逸扫描（`0 sorry`、`0 sorryAx`、`0 admit`、`0 unsafe`、`0 custom axiom`）与 16 格证明矩阵导入连通性校验。
- [x] **4 项静态 Python 门禁 + `examples/` P-1 门禁**：[`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py)、[`scripts/check_ll1_grammar.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ll1_grammar.py)、[`scripts/check_pareto_16cell.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_pareto_16cell.py)、[`scripts/gen_ssot_projections.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/gen_ssot_projections.py) 及新增 `scripts/check_examples_p1.py` 全部就绪并在零编译依赖环境下完成静态验收。
- [x] **`llms.txt <= 450` 词预算收敛**：根目录 [`llms.txt`](../../llms.txt) 词数严格收敛于 `<= 450` 词阈值内，所有权威索引路径与仓库结构零漂移。
- [x] **Rust 前端 P-1 契约与单元测试对齐**：`crates/gift-v1-frontend` 词法、CST、降级契约与单元测试完成 P-1 22 词零重载规范（16 全局 + 4 上下文 + 2 循环域）静态对齐，同时保持下游接口编译兼容。
- [x] **19 份正向示例 + 6 份 Golden Crucibles 对齐**：`examples/` 下 **19 份正向示例**与 `tests/conformance/crucible/` 下 **6 份 Golden Crucibles** 全部完成 P-1 22 词表层语法对齐，且严格维持正向示例与负向测试物理隔离。

#### 全量工具链实机回归项（`[ ]`）

以下三类验证依赖完整 Rust 2024 与 Lean 4.36.0 工具链，须在具备全量工具链的环境或 CI 中实机执行并留存退出码 `0` 日志：

- [ ] **Lean 4.36.0 内核构建（`lake build`）与公理审计（`AxiomCheck`）**：
  ```bash
  REQUIRE_LAKE=1 bash scripts/verify_lean_zero_sorry.sh
  # 等价直接执行：
  cd proofs/lean4 && lake build && lake exe axiom-check
  ```
- [ ] **11-Crate Rust 2024 工作区全量编译与测试（`cargo test --workspace`）**：
  ```bash
  cargo check --workspace --all-targets --locked
  cargo test --workspace --locked
  cargo build -p gift-client-wasm --target wasm32-unknown-unknown --profile gift-wasm-client --locked
  cargo run -p gift-cli --bin giftc --locked -- doctor
  cargo run -p gift-cli --bin giftc --locked -- docs-sync --verify-ssot .
  ```
- [ ] **6 份 Golden Crucibles 端到端编译与 Wall 2 严格核验（`--strict`）**：
  ```bash
  for f in tests/conformance/crucible/*.gift; do
    cargo run -p gift-cli --bin giftc --locked -- spine build "$f"
  done
  # 对生成的 Rust-0 与 GFC1 v2 证书逐项执行 Wall 2 严格核验：
  cargo run -p gift-verifier --bin gift-verifier --locked -- \
    --rust0 <out.rs> --cert <out.gfc1> --gift-src <crucible.gift> --strict --max-stack 16384
  ```

## 2. 目标一：Rust 词法分析器与 CST 解析器 P-1 22 词契约对齐

前端核心源码 [`crates/gift-v1-frontend/src/frontend/v27_unified_lexer.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/frontend/unified_lexer.rs) 与 [`crates/gift-v1-frontend/src/frontend/v27_unified_cst.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/frontend/unified_cst/mod.rs) 已完成与 [`docs/spec/ref/tokens.json`](../spec/ref/tokens.json)（`version: "5.0.0"`，P-1 零重载 22 词拐点）及 [`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf) 的静态契约与单元测试对齐（`[x]` 静态门禁已验；`[ ]` 全量工具链实机回归 `cargo test --workspace --locked`）。逐文件规范契约如下：

### 2.1 `crates/gift-v1-frontend/src/frontend/v27_unified_lexer.rs`

| 契约维度 | 对齐基线与兼容策略 | P-1 锁定目标（对齐 `tokens.json` v5.0.0） | 诊断码与约束 |
| :--- | :--- | :--- | :--- |
| **关键字分层表** | 显式声明 `P1_GLOBAL_KEYWORDS[16]`、`P1_CONTEXTUAL_KEYWORDS[4]`、`P1_LOOP_DOMAIN_KEYWORDS[2]`，并保持下游公开符号编译兼容 | 锁定 `16+4+2` = 22 词：`type`/`fn` 纳入全局保留字，`in`/`by`/`within`/`round` 保持上下文关键字，`break`/`continue` 保持循环域关键字 | 关键字总量 **MUST** 严格等于 22；上下文关键字不污染全局保留字表 |
| **管道与和类型分隔符 `\|` / `\|>`** | 区分 `\|\|`（`OrOr`）、`\|>`（`PipeGt`）与单竖线 `\|`（`Pipe`） | 按下一字节无回溯分派：`\|\|` -> `OrOr`，`\|>` -> `PipeGt`，其余 -> `Pipe` | `\|` 服务于和类型变体与 `match` 或模式；`\|>` 服务于拉式管道组合 |
| **传播与可选运算符 `?`** | 保留 `?.` 硬拒绝并支持后缀 `?` 词元 | 保留 `?.` -> `E-SYN-FORBIDDEN-OPT-CHAIN`；在 `b'?'` 非 `.` 分支发射 `Question` | `?.` **MUST** 维持 `E-SYN-FORBIDDEN-OPT-CHAIN` 硬拒绝 |
| **精确十进制定点 `DecLit`** | Zone A/B 零原始浮点词元，十进制小数统一映射至 `DecLit` | 禁止原始二进制浮点字面量词元；按 `tokens.json` 覆盖 `DecLit`、`SciLit`、`HexLit`、`BinLit`、`OctLit` 与 `UnitSuffix` | `raw_float_literal_token` **MUST** 为 `false`；小数点扫描与范围符 `..` 及成员访问 `.ident` 无歧义区分 |
| **时长字面量后缀 `min` / `h`** | 最长前缀优先匹配 `[min, ms, us, ns, s, h]`，优先于 `UnitSuffix` | 使用 `min` 替代单字符 `m`，消除分钟与 SI 长度单位米的词法冲突，并支持带小数部分的时长字面量 | `min` **MUST** 替代 `m` 以保证量纲词法正交性 |
| **硬禁令 `;` 与 `/*`** | 词法层对禁用分号与块注释输出确定性硬诊断 | 遇到 `;` 触发 `E-SYN-NO-SEMICOLON`；遇到 `/*` 触发 `E-LEX-NO-BLOCK-COMMENT` | 仅允许 `//` 行注释；四项硬禁令（`;`、`?.`、`@`、`/*`）**MUST** 与 `tokens.json` 的 `forbidden_lexemes` 逐项一致 |
| **字符串与插值词法模式** | 按 `tokens.json` `lexer_modes` 维护 `Normal` / `Str` / `Interp` 三态栈 | 支持 `InterpStart`/`InterpEnd`、`RawStrLit`、`ByteStrLit`、`TripleStrLit` | 大括号嵌套深度归零时必须精确弹栈回退至 `Str` 模式 |

### 2.2 `crates/gift-v1-frontend/src/frontend/v27_unified_cst.rs`

| 契约维度 | P-1 锁定目标（对齐 `grammar.ebnf`） | LL(1) 与语法约束 |
| :--- | :--- | :--- |
| **顶层声明与正交构词** | `type` 统一承载数据记录（`type Point(x: Int)`）、代数和类型（`type Expr = \| Lit(Int) \| Add(Expr, Expr)`）、类型别名与含 `always`/`keep`/`never` 的状态实体（`type Escrow { ... }`）；`fn` 承载顶层函数、实体方法与端口函数签名；`unit` 收敛为量纲与货币声明（`unit USD`、`unit Speed = Meter / Second`）；`decide` 收敛为表达式级类型洞 `decide("reason")` | 严格维持单 Token 前瞻 `peek()`，**MUST NOT** 引入 `peek2()` 或回溯 |
| **零分号语句终止** | 语句终止完全由结构定界与换行延续规则决定，禁止 CST 宽容消费 `;` | 由词法层 `E-SYN-NO-SEMICOLON` 统一拦截 |
| **元组类型与可选后缀 `T?`** | 支持 `Tuple` 与 `Optional` 类型节点；在 `LParen` 分支通过左因子分解区分 `()` 与 `(T1, T2, ...)`，并在类型尾部识别 `?` | 兼容函数/端口返回签名中的 `! Effect` 效果行前缀与 `Outcome<T, E>` |
| **管道 `\|>` 与后缀 `?`** | 表达式优先级链包含 `PipeGt` 层；后缀解析循环支持 `?` 传播节点（`TryPropagate`） | 保持运算符结合性与 `grammar.ebnf` 机械检查结果一致 |
| **元组表达式与模式** | `LParen` 分支左因子分解 `()`、分组 `(e)` 与多元元组 `(e1, e2, ...)`；模式解析支持元组模式与 `\|` 或模式；`MatchArm` 支持 `when` 只读守卫 | 逗号歧义通过单前瞻左因子分解消除，零回溯 |
| **记录更新 `Vault(..base, f: v)`** | 构造器参数列表首位允许 `..base` 基础展开，后接命名覆盖字段 `f: v` | `..base` **MUST** 仅允许出现在构造器参数列表首位且至多出现一次 |
| **`Literal::Dec` 与 `for` 循环收敛** | 使用精确十进制字面量节点；`for` 兼容集合迭代（`for pat in xs`）与良基条件循环（`for cond by rank`）；`decide("reason")` 纳入主表达式 | 同步保持与 `grammar.ebnf` 产生式定义一致 |

### 2.3 下游直连同步文件（单主干无分叉约束）

为保证 P-1 CST 节点贯通至 `SemanticProjectIR` 与 Rust-0 代码生成，以下同 Crate 下游文件与前端契约保持联动验证（`[ ]` 实机测试覆盖见 T4）：

1. `crates/gift-v1-frontend/src/frontend/v27_unified_direct_lower.rs`：承接 `type`（记录、和类型、状态实体与不变式）、`fn`、管道 `|>`、传播 `?`、元组、`..base` 记录更新、十进制字面量与 `decide("reason")` 向统一 IR 的直连降级。
2. `crates/gift-v1-frontend/src/frontend/unified_check_pipeline.rs`：将 `v27_unified_lexer` + `v27_unified_cst` + `v27_unified_direct_lower` 接通至类型检查、效果行检查与证明义务生成管线。
3. `crates/gift-v1-frontend/src/frontend/formatter.rs`：保障无分号、无块注释、`type`/`fn`/`|`/`|>`/`?`/`Vault(..base, f: v)` 的幂等格式化输出。

## 3. 目标二：19 份正向示例 + 6 份 Golden Crucibles 对齐与 Wall 2 核验

### 3.1 正向示例与 6 份 Golden Crucibles 清单

- **`examples/` 正向示例集（`[x]` 静态对齐）**：共 **19 份正向示例**（分布于 `examples/basics/`、`examples/blueprints/` 与 `examples/workspaces/`），全部完成 P-1 22 词表层语法对齐，并纳入 `scripts/check_examples_p1.py` 静态门禁。
- **6 份 Golden Crucibles（`tests/conformance/crucible/`，`[x]` 静态对齐 / `[ ]` 实机 Wall 2 核验）**：

| 序号 | 样例文件（相对路径） | 覆盖的 P-1 语法与核心验证特征 |
| :--- | :--- | :--- |
| **#1** | [`tests/conformance/crucible/wall2_gfc1_verifier.gift`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/tests/conformance/crucible/wall2_gfc1_verifier.gift) | Zone A 有界 `for`、代数和类型（`GfcRule`/`GfcVerifyError`）、`when` 臂守卫、`Outcome<T, E>` 与 `?` 早退、零 `unsafe` 边界 |
| **#2** | [`tests/conformance/crucible/workspace_governance.gift`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/tests/conformance/crucible/workspace_governance.gift) | `type`、`fn`、`bind`、`when`/`else`、状态跃迁 `<-`/`+=`、`WriteLease(..base, f: v)` 记录更新、良基条件循环 `for cond by rank` |
| **#3** | [`tests/conformance/crucible/escrow_clearing_noether.gift`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/tests/conformance/crucible/escrow_clearing_noether.gift) | 物理/货币量纲 `unit USD`、`Untrusted<USD>` 污点追踪、`always`/`keep`/`never` 守恒不变式、`round(..., HalfEven)`、`within 3s` |
| **#4** | [`tests/conformance/crucible/lexer_fsm.gift`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/tests/conformance/crucible/lexer_fsm.gift) | `type LexerFsm` 非空洞状态不变式、`TokenKind`/`LexState`/`LexError` 代数和类型、`for cond by rank`、`within` 端口截止期限 |
| **#5** | [`tests/conformance/crucible/ledger_transition.gift`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/tests/conformance/crucible/ledger_transition.gift) | `type LedgerPair` 双向守恒不变式、`Vault(..base, f: v)` 记录更新、`SettlementStatus`/`LedgerError` 和类型、`within 100ms` |
| **#6** | [`tests/conformance/crucible/risk_rule_engine.gift`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/tests/conformance/crucible/risk_rule_engine.gift) | `type RiskEngine` 重入与罚则不变式、线性租约 `GuardLease`、`Verdict`/`SanctionTier`/`RiskRule`/`RiskError` 和类型、Zone C 超时边界 |

### 3.2 Wall 2 独立核验入口与验收标准（`crates/gift-verifier/src/lib.rs`）

依据 [`crates/gift-verifier/src/lib.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-verifier/src/lib.rs)（强制 `#![forbid(unsafe_code)]`、`#![deny(clippy::indexing_slicing)]`、`#![deny(clippy::unwrap_used)]`、`#![deny(clippy::expect_used)]`）与 [`crates/gift-verifier/src/main.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-verifier/src/main.rs)，每项样例在全量工具链实机回归时均 **MUST** 通过两阶段 Wall 2 核验：

1. **阶段 A（Rust-0 AST 与栈帧上界核验）**：调用 `rust0_ast_verifier::verify_rust0_source(rust0_src, ast_cfg)`，验证生成的 Rust-0 源码无违禁结构且最大调用链估算栈深不超过 `CORE_M0_MAX_STACK_BYTES`（默认 `16384` 字节）；违规返回 `Wall2Error::Ast`（CLI 退出码 `10`）。
2. **阶段 B（`GFC1 v2` 证书与三重哈希绑定核验）**：调用 `Gfc1V2Cert::parse_and_verify(raw_cert, strict)` 与 `cert.verify_bindings(&BindingInputs { gift_src, rust0_src, target_bin })`，并强制检查 `cert.meta.max_stack_bytes as usize <= ast_cfg.max_stack_bytes`；违规返回 `Wall2Error::Cert`（CLI 退出码 `11`）。

- [ ] **全量工具链实机回归命令**（对上述 6 项样例逐一以 `--strict` 模式零信任洞核验）：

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

## 4. 目标三：全量 Lean 4 证明模块构建与 `AxiomCheck` 审计

### 4.1 Lean 4 项目配置与证明模块树布局

- **工具链锁定**：[`proofs/lean4/lean-toolchain`](../../proofs/lean4/lean-toolchain) 锁定 `leanprover/lean4:v4.36.0`。
- **Lake 构建配置**：[`proofs/lean4/lakefile.toml`](../../proofs/lean4/lakefile.toml) 强制启用 `autoImplicit = false`、`relaxedAutoImplicit = false`、`warningAsError = true`；默认目标为 `["Gift", "Audit"]`，并提供可执行审计目标 `axiom-check`（入口 `Audit.AxiomCheck`）。
- **模块数量与定理规模（`[x]` 静态零逃逸扫描通过）**：包含 1 个总伞模块 [`proofs/lean4/Gift.lean`](../../proofs/lean4/Gift.lean)、7 个领域聚合模块、1 个公理审计入口 [`proofs/lean4/Audit/AxiomCheck.lean`](../../proofs/lean4/Audit/AxiomCheck.lean) 及七大验证域下的全部叶证明模块；实时精确文件数、分域模块数与定理总数以 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 与 [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md) 为唯一权威：

| 领域目录（`proofs/lean4/Gift/`） | 领域聚合文件 | 实时模块与定理统计 | 代表性模块 |
| :--- | :--- | :--- | :--- |
| `Core/` | `Gift/Core.lean` | 见 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) | `Gift01_CoreSoundness`、`Gift36_CoreM0DoubleBufferAndBumpArena`、`Gift41_HaltingRiceDiagonalizationLaw1`、`Gift57_PerceusAndZoneCSoundness` |
| `Distributed/` | `Gift/Distributed.lean` | 见 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) | `Gift06_DistributedCalmMpstLocks`、`Gift42_CapTheoremAndBft3fPlus1Law5`、`Gift53_NoetherFrameAndAtomicityProof`、`Gift62_Hop3_LoweringDistributedParetoAndFullChain` |
| `Frontend/` | `Gift/Frontend.lean` | 见 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) | `Gift14_Complete44LL1Grammar`、`Gift51_FinalFrontendSyntaxProof`、`Gift56_Complete44LL1AndShannonProof`、`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain` |
| `Integration/` | `Gift/Integration.lean` | 见 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) | `Gift48_EndToEndWholeStackFusion`、`Gift58_UnifiedV3ClosureAndSoundness`、`Gift59_ParetoOptimalityFoundations`、`Gift64_Grand16CellAndParetoMasterTheorem` |
| `Security/` | `Gift/Security.lean` | 见 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) | `Gift07_SecurityIfcTiniConstantTime`、`Gift20_ZoneCFfiPanicFirewall`、`Gift21_AiAgentUntrustedPolicyGate`、`Gift44_MerkleTreeBlake3AndSlsaBinding` |
| `Semantics/` | `Gift/Semantics.lean` | 见 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) | `Gift04_EffectRowHandlerSoundness`、`Gift08_TotalF64OrderAndDecimalDim`、`Gift23_GiftVmBytecodeIsaAndFuel`、`Gift61_Hop2_StaticSemanticsParetoAndFullChain` |
| `Wall2/` | `Gift/Wall2.lean` | 见 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) | `Gift02_Wall2Gfc1Kernel`、`Gift40_ChcFixedPointAndAssumeGuarantee`、`Gift54_Wall2Rust0AndEvidenceLattice`、`Gift63_Hop4_MachineWall2ParetoAndFullChain` |

### 4.2 `AxiomCheck` 审计不变量与全量工具链实机回归命令

[`proofs/lean4/Audit/AxiomCheck.lean`](../../proofs/lean4/Audit/AxiomCheck.lean) 通过 `Gift.Audit.auditEnvironment` 遍历 `Gift` 根命名空间下全部声明，强制检查三项不变量：零自定义 `axiom`、零 `unsafe` 定义、传递公理集合严格受限于 `[propext, Classical.choice, Quot.sound]`；同时以 `#print axioms` 显式输出 `Gift48`、`Gift58`、`Gift.Pareto`、`Gift.Hop1`–`Gift.Hop4` 与 `Gift.Grand16Cell` 主定理公理依赖。

- [x] **静态零逃逸扫描**：`bash scripts/verify_lean_zero_sorry.sh`（无 `lake` 静态模式）与 `python3 scripts/check_pareto_16cell.py` 均确认 `0 sorry, 0 sorryAx, 0 admit, 0 unsafe, 0 custom axiom`。
- [ ] **全量工具链实机回归 `lake build` 与 `AxiomCheck`**（与 [`scripts/verify_lean_zero_sorry.sh`](../../scripts/verify_lean_zero_sorry.sh) 对齐）：

```bash
REQUIRE_LAKE=1 bash scripts/verify_lean_zero_sorry.sh
# 等价直接执行：
cd proofs/lean4 && lake build && lake exe axiom-check
```

验收准则：`lake build` 零警告完成；`lake exe axiom-check` 输出 `[PASS] Audited ... declarations across Gift01..Gift*`（覆盖 [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md) 登记的全部叶证明模块）且退出码 `0`。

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

- [ ] **全量工具链实机回归工作区编译与全量测试**（对齐 [`.github/workflows/rust-lean-ci.yml`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/.github/workflows/rust-lean-ci.yml)）：

```bash
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo build -p gift-client-wasm --target wasm32-unknown-unknown --profile gift-wasm-client --locked
cargo run -p gift-cli --bin giftc --locked -- doctor
cargo run -p gift-cli --bin giftc --locked -- docs-sync --verify-ssot .
```

验收准则：11/11 Crate 全量编译与测试通过（0 失败），`gift_client_wasm.wasm` 体积严格小于 `16384` 字节，`giftc doctor` 与 `docs-sync --verify-ssot .` 均返回退出码 `0`。

## 6. 目标五：4 项静态 Python CI 门禁 + `examples/` P-1 门禁

仓库 `scripts/` 目录维护 5 项零外部依赖（仅依赖 Python 3.8+ 标准库）的静态门禁脚本，可在不触发 Rust 或 Lean 编译的前提下独立拦截结构与语法漂移（`[x]` 均已通过静态门禁验证）：

| 序号 | 门禁脚本 | 核查对象与核心断言 | 执行命令 | 状态 |
| :---: | :--- | :--- | :--- | :---: |
| **G1** | [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py) | 13 项 SSOT 与公开发布卫生门禁：11-Crate 清单一致、零本地路径泄漏、公开发布文风禁词拦截、内部 Markdown 断链清零、概念表单一所有权、正负示例隔离与目录树规范 | `python3 scripts/check_ssot.py` | `[x]` |
| **G2** | [`scripts/check_ll1_grammar.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ll1_grammar.py) | `docs/spec/ref/grammar.ebnf` 机械化 LL(1) 文法分析：不动点求解 `NULLABLE`/`FIRST`/`FOLLOW`，验证 0 未定义非终结符、0 不可达非终结符、0 FIRST/FIRST 冲突、0 FIRST/FOLLOW 冲突、0 禁用 `;` 终结符 | `python3 scripts/check_ll1_grammar.py` | `[x]` |
| **G3** | [`scripts/check_pareto_16cell.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_pareto_16cell.py) | 16 格证明矩阵与全局帕累托前沿门禁：全量 Lean 4 叶模块与定理（实时统计见 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 与 [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)）零逃逸扫描（`sorry`/`sorryAx`/`axiom`/`admit`/`partial` 均为 0）、`Gift59`–`Gift64` 与 `Gift42` 主定理声明核验、13/13 跨模块导入连通性核验 | `python3 scripts/check_pareto_16cell.py` | `[x]` |
| **G4** | [`scripts/gen_ssot_projections.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/gen_ssot_projections.py) | 确定性 SSOT 投影同步：从 `Cargo.toml`、`proofs/lean4/Gift/`、`docs/spec/ref/tokens.json`、`docs/spec/ref/grammar.ebnf` 与 `docs/` 重新生成 `docs/generated/SSOT_METRICS_SNAPSHOT.md` 与 `proofs/THEOREM_INDEX.md` 并核验零漂移 | `python3 scripts/gen_ssot_projections.py` | `[x]` |
| **G5** | `scripts/check_examples_p1.py` | `examples/` 19 份正向示例与 `tests/conformance/crucible/` 6 份 Golden Crucibles 的 P-1 22 词语法合规门禁：拦截禁用词法（`;`、`/*`、`?.`、`@`）与旧表层关键字漂移，核验示例目录完整性 | `python3 scripts/check_examples_p1.py` | `[x]` |

附加静态预算断言（`[x]`）：根目录 [`llms.txt`](../../llms.txt) 词数满足 `wc -w llms.txt <= 450`。

验收准则：上述 5 项脚本按序执行后全部返回退出码 `0`，且 `git diff --exit-code` 在执行 `gen_ssot_projections.py` 后确认派生投影文件无未提交漂移。
