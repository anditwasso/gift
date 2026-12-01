---
spec_id: SPEC-RULEBOOK-01
id: SPEC-RULEBOOK-01
title: Gift 全域规则总册与机械强控矩阵
status: active
version: 0.1.0
canonical_owner: docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md
cell: I1..I5->O1..O4/Mechanical-Enforcement
discipline: Governance/Verification
axis: Rulebook-Enforcement-Matrix
owns_goals: []
covers_goals: []
---

# Gift 全域规则总册与机械强控矩阵（`SPEC-RULEBOOK-01`）

本规范是 Gift 单一事实核（Single-Truth-Kernel）架构下的全域规则总册与机械强控矩阵，隶属 [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)（`SPEC-CONST-00`）与 [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)（`SPEC-HB-01`），并与 [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)（`SPEC-WORKFLOW-01`）及 8 大域 43 项国际标准合规总纲 [`WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](../governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md)（`GIFT-GOV-STANDARDS-MATRIX-010`，含 `WS-39..WS-43` 双向强控锚点）双向协同，共同定义四阶段闭环工程契约与外部国际标准映射。本文件将分布于表层语法前端、独立最小可信计算基（Wall 2）、全生命周期单一中间表示（`SystemSpecIR`）、二进制线格式与 CLI、测试与基准门禁、形式化证明与反编译器边界，以及开源治理七大规则域的 **45 条强制规则**（`R-SURF-01..08`、`R-WALL2-01..08`、`R-SYSIR-01..06`、`R-WIRE-01..05`、`R-TEST-01..06`、`R-FORMAL-01..06`、`R-OSS-01..06`）收口为单一零歧义权威参考，逐条载明冻结数值、精确代码或脚本强控落点与诚实落地状态。

状态分级约定：**已强控**表示规则已由当前 `0.1.0` 编译器、独立验证器或静态门禁脚本机械执行；**`0.1.0` 静态强控 / `0.2.0` 运行时落地**表示编译期与静态契约校验已在 `0.1.0` 接线，对应生产运行期控制器规划于 `0.2.0` 落地。本文档不复写 `G-01`–`G-20` 目标归属或 `T-01`–`T-30`、`LLM-1`–`LLM-10` 独立主表。

## 1. 表层文法与词法规则（R-SURF-01..08）

表层语言以 P-1 零重载 22 关键字拐点、闭合 LL(1) 无歧义文法与物理词法安全边界为核心，确保确定性线性时间扫描（$O(n)$）与零隐式语法重载。

### 1.1 P-1 零重载 22 关键字三层冻结清单（`16+4+2`）

| 词表层级 | 冻结数量 | 精确词元清单 | 作用域与零重载约束 |
| :--- | :---: | :--- | :--- |
| **全局保留关键字** | `16` | `always`、`keep`、`never`、`when`、`else`、`check`、`match`、`for`、`port`、`bind`、`type`、`unit`、`fn`、`decide`、`true`、`false` | `type` 独占数据结构与实体，`unit` 独占量纲与货币，`fn` 独占函数与方法签名，`decide` 独占未决空洞 |
| **上下文关键字** | `4` | `by`、`within`、`round`、`in` | 仅在对应句法子句上下文识别，不占用全局标识符命名空间 |
| **循环作用域词** | `2` | `break`、`continue` | 类型为底类型 `Never`（$\bot$），仅限有界 `for` 循环体内使用 |
| **永久排除冗余词** | `0`（清零 9 项） | 禁 `pub`、`let`、`var`、`if`、`while`、`decreases`、`with_lease`、`return`、`as` | 私有性由前导 `_` 表达，状态跃迁由严格 `LValue` 限定的 `<-`/`+=`/`-=` 表达 |

### 1.2 表层文法与词法强制规则（R-SURF-01..08）

| 规则编号 | 规范条文与冻结数值 | 精确机械强控落点 | 当前状态 |
| :--- | :--- | :--- | :--- |
| **`R-SURF-01`** | **22 词零重载词表（`16+4+2`）**：严格执行 §1.1 的 22 词冻结清单与 9 项冗余关键字清零；标识符限定纯 ASCII（`UpperIdent`/`LowerIdent`），前导 `_` 表示模块私有。 | [`tokens.json`](./ref/tokens.json)；`crates/gift-v1-frontend/src/frontend/v27_unified_lexer.rs` | 已强控 |
| **`R-SURF-02`** | **四类禁用记号物理清零（`0` 个 `;`、`/*`、`@`、`?.`）**：词法层硬拒止分号 `;`（`E-SYN-NO-SEMICOLON`）、C 风格块注释 `/*`（`E-LEX-NO-BLOCK-COMMENT`，仅允许 `//`/`///`/`//!`）、属性前缀 `@`（`E-SYN-NO-AT-ATTR`）与可选链 `?.`（`E-SYN-FORBIDDEN-OPT-CHAIN`）。 | `crates/gift-v1-frontend/src/frontend/v27_unified_lexer.rs`；[`tokens.json`](./ref/tokens.json) | 已强控 |
| **`R-SURF-03`** | **Trojan Source Bidi 零宽容拒止**：源码任意位置（含注释与字符串字面量）禁止 CVE-2021-42574 Unicode 双向控制字符（`U+202A`–`U+202E`、`U+2066`–`U+2069`、`U+061C`、`U+200E`、`U+200F`），命中即阻断（`E-LEX-BIDI-CONTROL` / `E-LEX-BIDI`）。 | `crates/gift-v1-frontend/src/frontend/v27_unified_lexer.rs`；`crates/gift-v1-frontend/src/frontend/p1_evolution_doctest_unicode.rs` | 已强控 |
| **`R-SURF-04`** | **禁止链式比较运算符**：关系运算符（`==`、`!=`、`<`、`<=`、`>`、`>=`）严格非结合（non-associative），禁止 `a < b < c` 链式比较，须显式写为 `a < b && b < c`。 | `crates/gift-v1-frontend/src/frontend/v27_unified_cst.rs`（Pratt 比较级解析与 `rejects_chained_comparison_operators_per_adr074`） | 已强控 |
| **`R-SURF-05`** | **Zone A/B 禁绝原始二进制浮点字面量**：Zone A/B 表层禁止二进制浮点字面量，统一使用精确十进制 `DecLit`/`SciLit` 与显式 `round(...)` 舍入模式；IEEE-754 全序浮点仅允许于 Zone C 经 `std.float.TotalF64` 显式构造；时长后缀固定 `ns\|us\|ms\|s\|min\|h`（以 `min` 规避与米制 `m` 冲突）。 | `crates/gift-v1-frontend/src/frontend/v27_unified_lexer.rs`；`crates/gift-v1-frontend/src/frontend/v27_unified_cst.rs`；[`tokens.json`](./ref/tokens.json) | 已强控 |
| **`R-SURF-06`** | **闭合 LL(1) 零冲突文法**：全语言正式 EBNF 须满足确定性 LL(1) 零 FIRST/FIRST 与零 FIRST/FOLLOW 冲突，单一 `{ ... }` 块定界与 `FE-02` 无分号续行规则确定性裁决。 | [`grammar.ebnf`](./ref/grammar.ebnf)；`scripts/check_ll1_grammar.py`；`crates/gift-v1-frontend/src/frontend/v27_unified_cst.rs` | 已强控 |
| **`R-SURF-07`** | **输入字节硬上限（`16 MiB`）**：词法扫描器强制执行 `MAX_LEX_INPUT_BYTES = 16 * 1024 * 1024`（`16 MiB`）单源码输入上限（核心前端常规读取 `4 MiB`，`gift-cli` 统一有界读取与 LSP 单帧 `16 MiB`），超限失效封闭拒绝。 | `crates/gift-v1-frontend/src/frontend/v27_unified_lexer.rs`（`MAX_LEX_INPUT_BYTES`）；`crates/gift-cli/src/lib.rs` | 已强控 |
| **`R-SURF-08`** | **语法嵌套深度上限（`MAX_PARSE_DEPTH = 128`）与 0-panic 恢复**：递归下降与 Pratt 表达式解析器硬限制最大嵌套深度为 `128`，超限确定性报错而不栈溢出；畸形源码收敛至无损 `ErrorNode`（`SyncSet` 限缩于单 `{}` 块）且含 `ErrorNode` 产物严禁进入代码生成。 | `crates/gift-v1-frontend/src/frontend/v27_unified_cst.rs`（`MAX_PARSE_DEPTH = 128`） | 已强控 |

## 2. 内核类型、内存与 Wall 2 TCB 规则（R-WALL2-01..08）

Gift 采用认证翻译器（Certifying Translator）信任模型：前端与求解层（Wall 1）视为不可信组件，所有 Zone A/B Rust-0 产物与 `GFC1 v2` 证明证书必须经由独立最小可信计算基（Wall 2，详见 [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)）执行失效封闭复验。

### 2.1 Wall 2 四道失效封闭复验流水线

1. **阶段 1 · Rust-0 AST 白名单与禁用黑名单扫描**：阻断 `unsafe`、宏、`'a`、`dyn Trait`、`HashMap`、`while`/`loop`、裸下标 `arr[i]` 与 `panic!`/`unwrap`/`expect`。
2. **阶段 2 · 全调用图无环性校验**：合并自由函数、`impl` 固有方法与关联函数调用边，检验严格有向无环图（阻断直接、间接与方法递归）。
3. **阶段 3 · `-O0` 保守静态栈深动态规划**：累加调用路径栈帧至目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式默认 `16 KiB` 仅作档位示例），饱和展开 `const N` 有界集合，并对未知外部类型执行失效封闭拒绝（`E-W2-UNKNOWN-TYPE-SIZE`）。
4. **阶段 4 · `GFC1 v2` 纯 SHA-256 证书与证据格交汇复验**：核验 80 字节 LE 证书头、尾部域分隔 `SHA-256`（`GIFT:GFC1:FILE:V1\0`）、完整 22 操作码证明 DAG 及证据格无 `decide("reason")` 越级伪升。

### 2.2 内核类型、内存与 Wall 2 强制规则（R-WALL2-01..08）

| 规则编号 | 规范条文与冻结数值 | 精确机械强控落点 | 当前状态 |
| :--- | :--- | :--- | :--- |
| **`R-WALL2-01`** | **全内核 `#![forbid(unsafe_code)]`**：全部核心编译、验证与运行时 crate 及生成的 Zone A/B Rust-0 产物强制声明 `#![forbid(unsafe_code)]`，禁用 `unsafe`、裸指针、`union` 与 `extern "C"`（`E-W2-UNSAFE-FORBIDDEN`）；外部不透明互操作唯一收口至 Zone C `port` 防火墙。 | `crates/gift-verifier/src/rust0_ast_verifier.rs`；各核心 crate `lib.rs` / `main.rs` | 已强控 |
| **`R-WALL2-02`** | **独立最小 Wall 2 2 依赖 TCB（零 LOC 上限）**：全仓唯一独立最小 TCB 物理收口于 `crates/gift-verifier/`，其 `Cargo.toml` 严格限定仅引入 `{syn, sha2}` 两个依赖（纯 SHA-256、零 LOC 上限），严禁 `blake3`、`serde`、`tokio`、`clap`、`anyhow` 等外围依赖进入核验边界。 | `crates/gift-verifier/Cargo.toml`；`crates/gift-verifier/src/lib.rs` | 已强控 |
| **`R-WALL2-03`** | **`giftc build` 强制过 Wall 2 门禁**：`giftc build`（及单主干构建管线）在写出 Rust-0 产物前，必须强制调用 `gift-verifier` 完成 AST 白名单、调用图、栈深与 `GFC1 v2` 复验，任一违规即阻断构建输出且不提供跳过开关。 | `crates/gift-cli/src/cmd/core_cmds.rs`；`crates/gift-verifier/src/lib.rs`（`verify_wall2_bundle`） | 已强控 |
| **`R-WALL2-04`** | **禁 `while`/`loop` 与调用递归环**：静态拦截全部 `while` 与 `loop` 无界循环语句（`E-W2-UNBOUNDED-LOOP`，仅允许静态有界 `for`）；静态调用图同时覆盖自由函数、`impl` 固有方法与关联函数，强制严格无环（`E-W2-CALL-CYCLE` / `E-W2-RECURSION`）。 | `crates/gift-verifier/src/rust0_ast_verifier.rs` | 已强控 |
| **`R-WALL2-05`** | **禁 `HashMap`/宏/`'a`/`dyn` 与裸索引**：静态拒绝非确定性哈希集合 `HashMap`/`HashSet`/`RandomState`（`E-COL-NONDETERMINISTIC`，由 `DetIndexMap`/`BoundedSet` 替代）、自定义 `macro_rules!` 与过程宏（`E-W2-MACRO-FORBIDDEN`）、显式生命周期 `'a`/`for<'a>`（`E-W2-LIFETIME-FORBIDDEN`）、`dyn Trait`（`E-W2-DYN-TRAIT-FORBIDDEN`）、裸下标 `arr[i]`（已证索引须经 `core_m0::verified_index`）及 `unwrap`/`expect`/`panic!`。 | `crates/gift-verifier/src/rust0_ast_verifier.rs` | 已强控 |
| **`R-WALL2-06`** | **Zone A 目标派生静态栈界强封顶**：沿无环调用图按 `-O0` 最坏路径执行静态栈帧动态规划累加，强制不超过目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式默认 `16 KiB` 仅作档位示例），并饱和展开定长数组 `[T; N]` 与 `const N` 有界集合字节占用（超限报 `E-W2-STACK-OVERFLOW`）。 | `crates/gift-verifier/src/rust0_ast_verifier.rs`（`CORE_M0_MAX_STACK_BYTES`） | 已强控 |
| **`R-WALL2-07`** | **未知外部类型失效封闭（`E-W2-UNKNOWN-TYPE-SIZE`）**：静态栈帧计账严禁将未定义于当前模块且不在经验证已知布局表中的外部/导入类型静默计为 `0` 字节；凡无法确定保守字节上界的未知外部类型一律硬拒绝并报 `E-W2-UNKNOWN-TYPE-SIZE`。 | `crates/gift-verifier/src/rust0_ast_verifier.rs` | 已强控 |
| **`R-WALL2-08`** | **燃料有界停机与证据格单调交汇**：`gift-vm` 字节码执行与静态求解查询均受显式燃料上界（`wcf_upper` / `FuelBudget`）硬截断以保证确定性停机；跨调用链证据等级唯一按 `Draft ⊑ Guarded ⊑ Dst ⊑ Proven` 下确界（$\sqcap$）聚合，阻断任何证据伪升（`E-VER-PROOF-LAUNDERING`）。 | `crates/gift-vm/src/`；`crates/gift-verifier/src/gfc1_cert.rs` | 已强控 |

## 3. 全生命周期单源工程强控规则（R-SYSIR-01..06）

为消除源码、构建清单、运维契约与部署配置之间的多源漂移，Gift 以单一 `SystemSpecIR` 统一覆盖 **10 大生命周期平面**，并在规范层严格区分 `0.1.0` 已接线机械强控项与 `0.2.0` 运行时落地项。

### 3.1 `SystemSpecIR` 十大生命周期平面落地切线表

| 平面序号 | 生命周期平面 | 核心规范要素 | `0.1.0` 已接线机械强控项 | `0.2.0` 运行时落地项 |
| :---: | :--- | :--- | :--- | :--- |
| 1 | **领域逻辑与不变式** | `type`/`fn`/`always`/`keep`/`never` | 单主干语义校验、不变式检查与 Rust-0 降级 | 增量跨包热重验流水线 |
| 2 | **`port` 契约边界** | `port` 签名、Zone C FFI 防火墙 | `giftc check`/`bindgen` 端口签名闭合校验 | 多协议托管连接池生命周期 |
| 3 | **持久化与模式演化** | 线缆标签、单调墓碑、双向透镜 | 静态演化约束与确定性编码校验 | 在线零停机滚动迁移控制器 |
| 4 | **IFC 与四态恢复代数** | `Qual<T, C, I>`、`Outcome<T, E>` | 秘密不降级、污点不越权、`Cancel`/`Halt` 禁重试 | 跨服务分布式策略遥测同步 |
| 5 | **韧性预算与超时** | `within d`、5 级幂等格、燃料配额 | 静态超时标注与非幂等重试硬拦截 | 自适应熔断与分布式限流执行器 |
| 6 | **可观测性与指标基数** | 有界指标维度、`GFCP` TraceContext | 静态高基数标签拒止与 `GFCP` 24B 编解码 | 生产 OpenTelemetry 实时导出管线 |
| 7 | **部署拓扑与 SLO 配额** | 目标派生静态栈界、`< 16 KiB` Wasm 体积 | `nostd-check`、Wasm profile 与静态配额核验 | 宿主机 cgroups v2 与 SLO 弹性控制 |
| 8 | **真实 `[dependencies]` 锁** | `gift.toml`、`gift.lock` v2、PubGrub | `pkg-resolve` 锁完整性与 Zero-RCE 沙箱审计 | 远端私有注册表镜像同步客户端 |
| 9 | **`HostPortAdapter` 装配根** | `.gift-build/Cargo.toml`、`host_bind.rs` | `compose-root` 端口一一绑定与装配根生成 | 多协议生产宿主热重载运行期 |
| 10 | **确定性重放与多目标投影** | `GFTREC01`、WIT、TS/Py/Go SDK | `replay` 离线重放与 `emit-targets` 投影 | 生产影子流量实时双轨分流器 |

### 3.2 全生命周期单源工程强制规则（R-SYSIR-01..06）

| 规则编号 | 规范条文与覆盖平面 | 精确机械强控落点 | 当前状态 |
| :--- | :--- | :--- | :--- |
| **`R-SYSIR-01`** | **唯一 `SystemSpecIR` 单源投影**：全部 10 大生命周期平面统一投影自单一 `SystemSpecIR`，下游 Rust-0 代码生成、多语言 SDK、装配根与架构图谱共享同一结构化真源，禁止平行无校验配置副本。 | `crates/gift-v1-frontend/`；`crates/gift-ops/src/`；`crates/gift-cli/src/cmd/projection_replay_cmds.rs` | `0.1.0` 静态强控 / `0.2.0` 运行时落地 |
| **`R-SYSIR-02`** | **逻辑、`port` 契约与持久化演化平面（平面 1–3）**：纯领域实体、状态不变式、效应行与 `port` 边界于编译期闭合；持久化模式演化强制显式线缆标签、单调墓碑与双向模式透镜兼容性检查。 | `crates/gift-v1-frontend/`；`crates/gift-runtime-ledger/`；`giftc check` / `giftc bindgen` | `0.1.0` 静态强控 / `0.2.0` 运行时落地 |
| **`R-SYSIR-03`** | **IFC 污点、四态恢复代数与韧性预算平面（平面 4–5）**：`Secret<T>`/`Untrusted<T>` 乘积格阻断秘密外泄与未校验提权；四态恢复格 `Ok ⊑ Fail ⊑ Cancel ⊑ Halt` 静态禁止对 `Cancel`/`Halt` 自动重试（`E-REC-FORBIDDEN-AUTO-RETRY`），外部调用须绑定 `within d` 有界超时。 | `crates/gift-v1-frontend/`；`crates/gift-security/`；`tests/ui/fail/reject_non_idempotent_retry.gift` | `0.1.0` 静态强控 / `0.2.0` 运行时落地 |
| **`R-SYSIR-04`** | **可观测性基数上界与轨迹传播平面（平面 6）**：静态拦截无界高基数指标标签（禁止自由 `Text` 或无界标识直接作为指标维度）；`PersistedCps` 挂起/恢复帧强制携带 `GFCP` 24 字节 W3C TraceContext 传播头。 | `crates/gift-v1-frontend/`；`crates/gift-ops/`；`tests/ui/fail/reject_metric_cardinality.gift` | `0.1.0` 静态强控 / `0.2.0` 运行时落地 |
| **`R-SYSIR-05`** | **部署/SLO 配额与真实 `[dependencies]` 供应链平面（平面 7–8）**：静态核验 Zone A 目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`）与 Wasm `< 16 KiB` 体积配额；工作区依赖强制经由 `gift.toml` 真实 `[dependencies]`、`gift.lock` v2 哈希锁、PubGrub 菱形依赖解析与 Zero-RCE 构建沙箱。 | `crates/gift-cli/src/cmd/verify_pkg_cmds.rs`（`pkg-resolve`）；`crates/gift-ops/`；`Cargo.toml` | `0.1.0` 静态强控 / `0.2.0` 运行时落地 |
| **`R-SYSIR-06`** | **`HostPortAdapter` 单一装配根与确定性重放平面（平面 9–10）**：`giftc compose-root` 校验 `gift.toml` 与全部 `port` 声明一一闭合，确定性生成 `.gift-build/Cargo.toml` 与 `src/host_bind.rs`（注入 `HostPortAdapter` 与 Zone C `catch_unwind` 防火墙）；`replay` 与 `emit-targets` 驱动 `GFTREC01` 重放与多目标投影。 | `crates/gift-ops/src/composition_root_gen.rs`；`crates/gift-cli/src/cmd/projection_replay_cmds.rs`（`cmd_compose_root`、`cmd_replay`、`cmd_emit_targets`） | `0.1.0` 静态强控 / `0.2.0` 运行时落地 |

## 4. 二进制线格式、错误码与 CLI 契约规则（R-WIRE-01..05）

全系统二进制协议、诊断码与命令行退出码遵循单一机器可读契约，确保跨语言工具、CI 管道与独立验证器按字节精确互操作。

### 4.1 九种核心二进制线格式冻结清单

| 线格式魔数 | 用途与结构摘要 | 主哈希原语 | 归属 crate 与实现落点 |
| :--- | :--- | :---: | :--- |
| **`GFC1`**（4B + `v2`） | Wall 2 独立证明 DAG 证书（80B LE 头，完整 22 操作码，严格模式零 `TrustHole 0xFF`，`0x00` 失效封闭，上限 `16 MiB`） | `SHA-256`（域标签 `GIFT:GFC1:FILE:V1\0`） | `gift-verifier`（`crates/gift-verifier/src/gfc1_cert.rs`）；[`wire_formats.schema.json`](./ref/wire_formats.schema.json) |
| **`GFI1`**（4B + `v2`） | Salsa 增量模块接口摘要与早停防火墙（208B LE 头 + 5 节目录，上限 `4 MiB`） | `SHA-256` | `gift-kernel-checker`（`crates/gift-kernel-checker/src/wire_codecs.rs`）；`gift-v1-frontend` |
| **`GFTSPAN2`**（8B） | 双向源映射跨度表（Surface Gift $\leftrightarrow$ CoreIR $\leftrightarrow$ Rust-0，v2，52B LE 头 + 36B 项，上限 `32 MiB`） | `SHA-256`（域标签 `GIFT:GFTSPAN2:FILE:V1\0`） | `gift-kernel-checker`（`crates/gift-kernel-checker/src/wire_codecs.rs`）；`gift-v1-frontend` |
| **`GFCBOR1\0`**（8B） | RFC 8949 Section 4.2 CDE 确定性规范 CBOR（48B 帧头 + 有界嵌套与长度 DoS 上限） | `BLAKE3 + CRC32C` | `gift-codec`（`crates/gift-codec/src/lib.rs`）；`gift-kernel-checker` |
| **`GFTREC01`**（8B） | 确定性影子回放与 DST 故障注入事件日志（二进制链式 `BLAKE3` + 逻辑帧 `SHA-256`） | `BLAKE3` | `gift-runtime-ledger`（`crates/gift-runtime-ledger/src/distributed/gftrec01_replay.rs`） |
| **`GFCP`**（4B） | `PersistedCps` 挂起/恢复 36 字节头（承载 24 字节 W3C TraceContext） | 无（帧头承载） | `gift-v1-frontend`（`crates/gift-v1-frontend/src/analysis/p1_debug_pgo_observability.rs`） |
| **`GFTAGL01`**（8B） | 后量子密码敏捷版本化信封（ML-KEM-768+X25519 / ML-DSA-65+Ed25519 / AES-256-GCM） | `SHA-256` | `gift-v1-frontend`（`crates/gift-v1-frontend/src/analysis/p1_supply_chain_pqc.rs`） |
| **`GFVM1`**（5B） | `gift-vm` 确定性寄存器字节码模块（含静态 `wcf_upper_bound` 燃料头，上限 `1,048,576` 指令） | `BLAKE3` | `gift-vm`（`crates/gift-vm/src/lib.rs`） |
| **`GFCAS2`**（6B） | Merkle/SLSA 确定性内容寻址产物绑定（`0x00`/`0x01` Merkle `SHA-256` 与 `GIFT:CAS:BLOB:V1\0` `BLAKE3`） | `SHA-256 / BLAKE3` | `gift-security`（`crates/gift-security/src/merkle_slsa.rs`）；`gift-kernel-checker` |

> 注：[`wire_formats.schema.json`](./ref/wire_formats.schema.json) 同步登记 22 域密码分离注册表（`12` 项 TCB `SHA-256` 域 + `10` 项 Non-TCB `BLAKE3` 域，源码真源 `crates/gift-kernel-checker/src/wire_codecs.rs`）、辅助状态机快照格式 `GSP2`（`PersistedCps<S>`，`BLAKE3`）及预留加密粉碎信封 `GFENV1`（`status: reserved`）。

### 4.2 线格式、诊断与 CLI 契约规则（R-WIRE-01..05）

| 规则编号 | 规范条文与冻结数值 | 精确机械强控落点 | 当前状态 |
| :--- | :--- | :--- | :--- |
| **`R-WIRE-01`** | **9 种核心线格式魔数与 22 域密码分离冻结**：全仓持久化、证明、调试、回放、字节码与内容寻址协议必须使用 §4.1 登记的冻结魔数、主哈希原语与 22 域密码分离标签，严禁引入未登记私有二进制格式。 | [`wire_formats.schema.json`](./ref/wire_formats.schema.json)；`crates/gift-codec/`；`crates/gift-kernel-checker/src/wire_codecs.rs` | 已强控 |
| **`R-WIRE-02`** | **线协议解码 DoS 与规范唯一编码红线**：所有解码器强制执行字节上限（如 `MAX_GFC1_BYTES = 16 MiB`、`MAX_GFI1_BYTES = 4 MiB`、`MAX_GFTSPAN2_BYTES = 32 MiB`）、有界嵌套与规范唯一字节序列化，魔数错配、非规范变长编码、重复键或摘要断裂一律失效封闭拒绝。 | `crates/gift-codec/`；`crates/gift-verifier/src/gfc1_cert.rs`；`crates/gift-kernel-checker/src/wire_codecs.rs` | 已强控 |
| **`R-WIRE-03`** | **统一 `diagnostics.json` 诊断真源**：全工具链诊断码统一收口至 [`diagnostics.json`](./ref/diagnostics.json)，每条错误码包含唯一域前缀（`E-LEX-*`/`E-SYN-*`/`E-TYP-*`/`E-EFF-*`/`E-VER-*`/`E-W2-*`/`E-REC-*`/`E-LIFT-*` 等）、稳定标识、严重级别与结构化修复建议，禁止未登记裸字符串诊断。 | [`diagnostics.json`](./ref/diagnostics.json)；`crates/gift-v1-frontend/src/frontend/p1_diagnostic_repair_engine.rs` | 已强控 |
| **`R-WIRE-04`** | **`giftc explain <CODE>` 离线诊断解释契约**：CLI 提供离线确定性 `giftc explain <CODE>` 入口，直接检索 [`diagnostics.json`](./ref/diagnostics.json) 输出错误成因、触发规则、合规改写示例与规范锚点；未知码返回非零退出码而不静默回退。 | `crates/gift-cli/`；[`diagnostics.json`](./ref/diagnostics.json) | 已强控 |
| **`R-WIRE-05`** | **53 条 `giftc` CLI 子命令与退出码契约（`0/1/2` vs `10/11/12`）**：`giftc` 统一提供 **53 条子命令入口**（含 `workspace` 双模式共 54 项，另加 `help`/`version` 全局选项），涵盖四阶段闭环工程命令 **`spec-trace`**、**`evidence-gate`** 与 **`feedback-ingest`**（详见 [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)）；`giftc` 严格执行退出码 `0`（成功）、`1`（业务/编译/验证/闸门失败）、`2`（CLI 语法错误、超限或 `stdout` 写入失败），且机器输出（JSON/SARIF 2.1.0/LSP）写 `stdout`、人类错误写 `stderr`；独立二进制 `gift-verifier` 执行 `0`（通过）、`2`（参数错误）、`10`（Rust-0 AST 违规）、`11`（`GFC1 v2` 证书失败）、`12`（I/O 读取失败）。 | `crates/gift-cli/src/main.rs`；`crates/gift-verifier/src/main.rs`；[`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)；[`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md) | 已强控 |

### 4.3 CLI 与独立验证器退出码对照表

| 二进制 | 退出码 `0` | 退出码 `1` | 退出码 `2` | 细分退出码 `10` / `11` / `12` |
| :--- | :--- | :--- | :--- | :--- |
| **`giftc`**（53 条子命令，含 `spec-trace` / `evidence-gate` / `feedback-ingest`） | 命令成功、静态检查/证明/DST/审计/证据闸门全通过 | 编译/类型/证明/证据闸门/事件校验未通过或业务 I/O 失败 | CLI 选项语法错误、超 `16 MiB` 上限或 `stdout` 写入失败 | 不适用（统一收敛于 `0/1/2`） |
| **`gift-verifier`** | Rust-0 AST 与绑定 `GFC1 v2` 证书全部通过 | 不使用（细分为 `10/11/12`） | CLI 参数缺失或非法 | `10`：AST 违规拒绝；`11`：`GFC1 v2` 证书失败；`12`：文件 I/O 失败 |

## 5. 专业测试与基准门禁规则（R-TEST-01..06）

测试与基准体系拒绝表面字符串匹配、空断言或表演式橡皮图章通过（对齐 [`WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](../governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md) `WS-40` 与 `WS-43`），坚持语义级断言、快慢测试分层、对抗性边界覆盖与单一薄预检入口。

### 5.1 专业测试与基准门禁规则（R-TEST-01..06）

| 规则编号 | 规范条文与冻结数值 | 精确机械强控落点 | 当前状态 |
| :--- | :--- | :--- | :--- |
| **`R-TEST-01`** | **禁止纯 `.contains()` 代码生成断言**：代码生成与降级测试严禁仅靠子串 `.contains(...)` 判定通过；必须执行 `syn` AST 结构解析、Wall 2 核验或在 `gift-vm`/活体 `rustc` 上验证语义执行结果（对应 `WS-43`）。 | `crates/gift-cli/tests/integration/`；`crates/gift-v1-frontend/` | 已强控 |
| **`R-TEST-02`** | **禁止盲 `.is_err()` 负向断言**：负向用例禁止仅断言 `.is_err()` 或非零退出码；必须精确匹配目标错误码或具体错误枚举变体，防止前置词法/语法崩溃掩盖真实语义拦截（对应 `WS-43`）。 | `crates/*/src/` 单测；`crates/gift-cli/tests/integration/` | 已强控 |
| **`R-TEST-03`** | **18 项负例 `//~ ERROR` 指令驱动校验**：`tests/ui/fail/` 下全部 `18` 份负向 `.gift` 固件须携带显式错误码断言指令（统一 `//~ ERROR <CODE>` 指令语法，兼容既有 `// EXPECT-ERROR:` 标头），由测试驱动逐项校验精确错误码命中，并与纯正向目录 `examples/` 严格物理隔离。 | `tests/ui/fail/`（18 份固件）；`scripts/check_ssot.py`（Check 10） | 已强控 |
| **`R-TEST-04`** | **核心 TCB/VM/Codec/Numerics 内联对抗单测**：`gift-verifier`、`gift-vm`、`gift-codec` 与 `gift-numerics` 四大底层高危 crate 必须保留内联对抗单元测试，覆盖畸形字节流、未知外部类型、燃料耗尽、定点数舍入/溢出与伪造证书，并配合 `mutation-gate` 维持 `>= 85%` 变异击杀率目标。 | `crates/gift-verifier/src/`、`crates/gift-vm/src/`、`crates/gift-codec/src/`、`crates/gift-numerics/src/` | 已强控 |
| **`R-TEST-05`** | **真实编译器驱动基准测试与快慢分层**：性能吞吐、零分配守恒与足迹基准（`giftc perf` 百万步零分配、`giftc nostd-check`、`giftc cross-crate` 3 引擎逐比特对拍）必须驱动真实编译管线与活体 `rustc -O3 -D warnings`，禁止硬编码估算或跳编译伪基准；重型 `spawn rustc` 与 50+ 用例 fuzzer 须按 `WS-40` 通过 `#[ignore = "slow: ..."]` 与秒级默认快测隔离。 | `crates/gift-cli/src/cmd/audit_ops_cmds.rs`；`tests/conformance/crucible/` | 已强控 |
| **`R-TEST-06`** | **`scripts/preflight.py` 单一薄预检入口与零表演式门禁铁律（`WS-43`）**：全仓离线静态预检统一收口至单一薄入口 [`scripts/preflight.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/preflight.py) 与 [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py)（17/17 可证伪静态门禁）；历史宽泛矩阵脚本 `scripts/check_pareto_16cell.py`、`scripts/check_50dim_completeness_matrix.py` 与 `scripts/check_language_completeness_matrix.py` 正式声明废弃，严禁在其中堆砌无实效检查或作为权威发布门禁。 | [`scripts/preflight.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/preflight.py)；[`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py) | 已强控 |

### 5.2 废弃脚本声明与单一预检收敛边界（`WS-43`）

历史宽泛核对表脚本（`check_pareto_16cell.py`、`check_50dim_completeness_matrix.py`、`check_language_completeness_matrix.py`）仅保留作演进回溯参照，不得写入 CI 阻断门槛、不得新增表演式字符串扫描项或作为功能完备性证明；所有离线静态预检必须通过 [`scripts/preflight.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/preflight.py) 单一入口调度执行，每条门禁必须具备可证伪失败模式与非空扫描守卫，所有运行时与编译正确性必须由 Cargo 语义测试与 `gift-verifier` 独立复验承接。

## 6. 形式化证明与反编译器诚实边界规则（R-FORMAL-01..06）

形式化验证与外部仓库语义提升严格遵守 [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)（`Law 1`–`Law 5`、`HB-01`–`HB-08`）与 [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./SEMANTIC_LIFTER_BOUNDARY_SPEC.md)，严禁任何越界宣称或证据伪升。

### 6.1 反编译器四层能力矩阵与 CWE-22/DoS 安全上限速查

| 能力层级 / 防护项 | 冻结定义与定量边界 | 证据等级 / 超限行为 |
| :--- | :--- | :--- |
| **Tier 0 · 确定性精确提升** | 源语言纯值域确定性子集 + 生产级类型化前端 + `giftc check` 与 Wall 2 核验，0 未闭合 `decide()` 洞 | `Proven`（允许 `--release`） |
| **Tier 1 · 类型引导保守提升** | `v0.1.0` 无外部依赖词法/结构原型或生产前端；零静默丢失，未证片段一律发显式 `decide()` 洞 | `UnverifiedHole`（阻断 `--release`） |
| **Tier 2 · AI 迭代 + 双轨影子对拍** | 原仓基线 vs Gift/Rust-0 候选可执行体双轨对拍（`ExactMatch` / `StaticDefectCatch` / `BehavioralDivergence`） | `Dst`（**严禁伪升 `Proven`**） |
| **Tier 3 · 永久 Zone C FFI 区** | `asm!`、自定义分配器、UB 依赖 C/C++、C-ABI 原生扩展与动态 `eval`/元类 | `Trust`（登记 TCB 清单） |
| **CWE-22 与 `O_NOFOLLOW` 门禁** | 拒绝 `..`、`\`、`\0`、前导 `/` 与驱动器前缀（`E-LIFT-PATH-TRAVERSAL`）；输出须位于 `--out` 内；`O_NOFOLLOW` 跳过符号链接与非普通文件 | 零外部代码执行（禁 `build.rs`/宏/`setup.py`） |
| **DoS 资源配额硬上限** | 最大目录深度 `32` 层、单文件 `4 MiB`、仓库总字节 `256 MiB`、最多 `50,000` 文件、前 `8 KiB` 二进制嗅探 | 超限即失效封闭中止并报 `E-LIFT-*` |

### 6.2 形式化证明与反编译器诚实边界规则（R-FORMAL-01..06）

| 规则编号 | 规范条文与冻结数值 | 精确机械强控落点 | 当前状态 |
| :--- | :--- | :--- | :--- |
| **`R-FORMAL-01`** | **68 模块 / 1,824 定理全量闭环**：Lean 4.36.0 证明工程 `proofs/lean4/` 统一维护 `Gift01`–`Gift67` 及 `SharedKernelIr.lean` 共 `68` 个叶模块、`1,824` 条机械化定理（实时计数以 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 为准），全局强制 `autoImplicit = false`、`relaxedAutoImplicit = false` 与 `warningAsError = true`。 | `proofs/lean4/Gift.lean`；`proofs/lean4/lakefile.toml`；[`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) | 已强控 |
| **`R-FORMAL-02`** | **零逃逸与三公理白名单（`0 sorry/axiom/admit/partial`）**：全部 68 个叶模块强制满足 `0 sorry`、`0 admit`、`0 partial`、`0 unsafe` 与 `0` 自定义 `axiom`，传递依赖公理严格限定于 Lean 4 标准 TCB 三公理：`propext`、`Classical.choice`、`Quot.sound`。 | `scripts/verify_lean_zero_sorry.sh`；[`AxiomCheck.lean`](../../proofs/lean4/Audit/AxiomCheck.lean) | 已强控 |
| **`R-FORMAL-03`** | **7 域严格无环 DAG 拓扑约束**：`proofs/lean4/Gift/` 下七大验证域（`Core`、`Frontend`、`Semantics`、`Distributed`、`Security`、`Wall2`、`Integration`）跨域导入必须构成严格 DAG（0 强连通环），由 Tarjan 算法静态检测拦截。 | `scripts/check_ssot.py`（Check 14 Part A）；`proofs/lean4/Gift/` | 已强控 |
| **`R-FORMAL-04`** | **`AxiomCheck` 声明数下限防空跑断言**：`Audit.AxiomCheck` 内置 `minCheckedDeclarations = 1700` 基数下限守卫；若因顶层桶导入遗漏导致实检声明数低于 `1,700`，强制返回退出码 `1`，杜绝静默空跑。 | [`AxiomCheck.lean`](../../proofs/lean4/Audit/AxiomCheck.lean)（`minCheckedDeclarations = 1700`） | 已强控 |
| **`R-FORMAL-05`** | **抽象元理论 vs 端到端认证编译诚实界限**：`Gift01`–`Gift67` 及 `SharedKernelIr.lean` 共 `68` 个叶模块证明的是语言核心演算、16 格闭环、无限空间不可能性下界与 Wall 2 三原语核的**抽象元理论模型可靠性**，不构成对 `crates/` 全部 Rust 实现源码的 CompCert/CakeML 式端到端机械化精化提取；实现层正确性通过独立 Wall 2 复验、3 引擎对拍与 `HB-01`–`HB-08` 诚实边界保障，严禁混淆两者宣称范围。 | [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)；`proofs/README.md` | 已强控 |
| **`R-FORMAL-06`** | **反编译器 Tier 0–3 能力矩阵与 CWE-22/DoS 安全上限**：外部仓库提升严格遵守 §6.1 四层证据边界、零代码执行、`O_NOFOLLOW`/CWE-22 路径约束与 5 项 DoS 资源配额，未闭合空洞通过内容寻址 `HoleId` 与 `gift-lift.lock.json` 三路合并追踪，冲突时强制降级为 `UnverifiedHole`。 | [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./SEMANTIC_LIFTER_BOUNDARY_SPEC.md)；`crates/gift-v1-frontend/src/codegen/p1_repo_lifter_scanner.rs` | 已强控 |

## 7. 开源治理与工程卫生规则（R-OSS-01..06）

公共开源仓的元数据一致性、双语入口结构、源码可追溯性与零私密残留均由自动化静态门禁长期守卫，并与 [`WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](../governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md) 的 8 大域 43 项国际标准矩阵（`WS-01..WS-43`）保持双向对齐。

### 7.1 开源治理与工程卫生强制规则（R-OSS-01..06）

| 规则编号 | 规范条文与冻结数值 | 精确机械强控落点 | 当前状态 |
| :--- | :--- | :--- | :--- |
| **`R-OSS-01`** | **`0.1.0` 单一工作区版本真源**：根目录 `Cargo.toml` 中 `[workspace.package].version = "0.1.0"` 为全仓唯一版本真源，全部 11 个活跃 crate 通过 `version.workspace = true` 继承，并与 `BOUNDARY_MANIFEST.json` 严格一一匹配。 | `Cargo.toml`；`BOUNDARY_MANIFEST.json`；`scripts/check_ssot.py`（Check 1, Check 2） | 已强控 |
| **`R-OSS-02`** | **单一仓库身份**。现行入口遵循 [GOVERNANCE.md](../../GOVERNANCE.md) 中的私有 Gift 仓库地址，历史资料保留原始引用。 | `scripts/check_repository_hygiene.py` | CI 检查 |
| **`R-OSS-03`** | **`REUSE.toml` 代码/文档双许可一致（`MPL-2.0` + `CC-BY-4.0`）**：全仓代码与机读规范真源（根工作区、全部 11 个 crate、`docs/spec/ref/**`、`editors/vscode-gift/package.json` 及根目录 `LICENSE`）统一适用 `MPL-2.0`（Mozilla Public License 2.0）；Markdown 文档、`docs/**`（`docs/spec/ref/**` 除外）、`NOTICE` 与 `CITATION.cff` 适用 `CC-BY-4.0`（Creative Commons Attribution 4.0 International），并由 `REUSE.toml` 与 `LICENSES/` 机械声明。 | [`REUSE.toml`](../../REUSE.toml)；`Cargo.toml`；`LICENSE`；`LICENSES/`；`NOTICE`；`CITATION.cff` | 已强控 |
| **`R-OSS-04`** | **中英双语入口、零断链与零孤儿可达性**：根目录及法律合规文件（`README.md`、`LICENSE`、`NOTICE`、`CITATION.cff`、`.github/SECURITY.md`、`.github/CODE_OF_CONDUCT.md`）保持英文；`docs/` 下规范、架构与指南采用正式简体中文，全部活跃文档须从 [`docs/README.md`](../README.md) 零孤儿可达且零断链。 | [`docs/README.md`](../README.md)；`scripts/check_ssot.py`（Check 3, Check 7, Check 14 Part B） | 已强控 |
| **`R-OSS-05`** | **源码纯英文注释、纯 ASCII 路径与 100% `@spec(...)` 追溯**：全部 Rust 与 Lean 源码维持纯英文技术注释与标识符；全仓文件路径严格纯 ASCII；`crates/*/src/**/*.rs` 100% 携带 `@spec(...)` 规范锚点注释，且禁止平铺散落与超长 CLI 入口（`main.rs <= 400` 行）。 | `scripts/check_ssot.py`（Check 8, Check 9, Check 11, Check 13） | 已强控 |
| **`R-OSS-06`** | **Check 15–17 零残留、命名棘轮与资源/MSRV 卫生门禁**：严禁仓内残留 `wave_*_cmds.rs`、`world_apex_cmds.rs`、`gate[0-9]+_*.rs`、本机绝对路径泄露（Check 5）、夸张或营销禁用词（Check 6）、`.github/work-tracking-contract.json` 与 `scripts/__pycache__/*.pyc` 碎片（Check 15d）；同步执行 `WS-39` 历史代号文件棘轮与新建 crate 去版本号门禁（Check 16）、`WS-41` 工作区 MSRV 声明门禁（Check 17）及 `WS-42` 低资源构建档位门禁（Check 17）。 | `scripts/check_ssot.py`（Check 5, Check 6, Check 15, Check 16, Check 17） | 已强控 |

### 7.2 四阶段闭环工作流索引与 6 个可执行正交仓内 Skill

全仓 AI 协同与四阶段闭环工程契约统一索引至 [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)（`SPEC-WORKFLOW-01`），由 53 条 `giftc` CLI 子命令（重点含 Stage 1 `giftc spec-trace`、Stage 2 `giftc evidence-gate` 与 Stage 4 `giftc feedback-ingest`）及 `.agents/skills/` 下 **6 个可执行正交仓内 Skill**（由 `scripts/check_ssot.py` Check 11 强制校验）共同承接：

| 序号 | 仓内 Skill 名称 | 规范入口 | 负责作用域与闭环阶段 |
| :---: | :--- | :--- | :--- |
| 1 | **`gift-author`** | [`.agents/skills/gift-author/SKILL.md`](../../.agents/skills/gift-author/SKILL.md) | Stage 1 / Stage 3：`.gift` 模块、标准库、`tests/ui/fail/` 负例、`decide("INCIDENT-...")` 闭合与 `giftc spec-trace` 追踪 |
| 2 | **`gift-compiler-tcb`** | [`.agents/skills/gift-compiler-tcb/SKILL.md`](../../.agents/skills/gift-compiler-tcb/SKILL.md) | Stage 2 / Stage 3：11-crate Rust 2024 编译器、Wall 2（`gift-verifier`）、`gift-vm`、9 种线协议、`giftc`（含 `evidence-gate`）与 `gift-lsp` |
| 3 | **`gift-formal-proofs`** | [`.agents/skills/gift-formal-proofs/SKILL.md`](../../.agents/skills/gift-formal-proofs/SKILL.md) | Stage 2：`proofs/lean4/Gift/` 形式化定理审计、`0 sorry / 0 custom axiom` 与 7 域严格无环 DAG |
| 4 | **`gift-polyglot-migration`** | [`.agents/skills/gift-polyglot-migration/SKILL.md`](../../.agents/skills/gift-polyglot-migration/SKILL.md) | Stage 3 / Stage 4：外部多语言仓库渐进迁移（`lift-repo` / `compare-repo` / `remap-trace` / `holes-triage` / `sync-upstream`） |
| 5 | **`gift-ssot-docs`** | [`.agents/skills/gift-ssot-docs/SKILL.md`](../../.agents/skills/gift-ssot-docs/SKILL.md) | Stage 1 / 全程：四层单向 SSOT、`docs/spec/`（含 `CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`）、`docs/adr/` 与机读 Schema 零漂移同步 |
| 6 | **`gift-release-audit`** | [`.agents/skills/gift-release-audit/SKILL.md`](../../.agents/skills/gift-release-audit/SKILL.md) | Stage 2 / 发布闸门：发布前全量预检（`preflight.py --all`）、SPDX/REUSE/SHA 锁定扫描与双版本可复现归档打包 |

### 7.3 静态门禁映射总览（`17/17` 可证伪硬门禁）

- **结构与真源门禁**：`check_ssot.py` Check 1–4、Check 11–12 覆盖工作区 11 crate 一致性、规范 H2 编号与图谱尾节、单一概念主表、6 个正交仓内 Skill 与四层 Diátaxis 文档结构。
- **链接、路径与可追溯门禁**：`check_ssot.py` Check 5–10、Check 13–14 覆盖零本机路径泄露、禁用措辞、零断链、100% `@spec(...)`、纯 ASCII 路径、正负例隔离、Lean 7 域无环 DAG 与文档零孤儿可达性。
- **发布卫生、命名棘轮与资源/MSRV 门禁**：`check_ssot.py` Check 15（公共卫生零残留）、Check 16（`WS-39` 历史代号 `.rs` 棘轮 `<= 77` 及禁新增版本号 crate）、Check 17（`WS-41` 根 MSRV 有效性、`WS-42` 低资源档位）与 Check 35（Cargo、Clippy、rustup、Dev Container、CI 和 Rust-0 生成器的工具链一致性）共同构成提交前与发布前的唯一离线静态阻断入口，均遵循 `WS-43` 可证伪失败模式与非空扫描守卫。

### 7.4 实测工程缺口与国际标准双向强控锚点（`WS-39..WS-43`）

| 标准编号 | 对应国际工程标准 | 规则总册锚点 | 精确机械强控落点与可证伪失败条件 |
| :---: | :--- | :---: | :--- |
| **`WS-39`** | [源码与测试命名卫生及去历史代号棘轮门禁](../governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md) | `R-OSS-05`、`R-OSS-06` | `scripts/check_ssot.py` Check 16：扫描 `crates/` 全部 `.rs`，锁死含 `v27_`/`v28_`/`p1_`/`gate\d+`/`omega` 文件名基线 `<= 77`，并禁止除存量 `gift-v1-frontend` 外任何新增含版本号片段的 crate；任一新增即 FAIL。 |
| **`WS-40`** | [测试分层与快速反馈 SLA 门禁](../governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md) | `R-TEST-04`、`R-TEST-05` | 默认单测秒级反馈；所有 `spawn rustc` 与 50+ 用例重型 fuzzer 须标记 `#[ignore = "slow: ..."]` 与快测隔离，确保默认 `cargo test` 快速通过且 `-- --ignored` 一键可跑全量重型层。 |
| **`WS-41`** | [严格工作区 MSRV 与零编译阻断门禁](../governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md) | `R-OSS-01`、`R-OSS-06` | 根 [`Cargo.toml`](../../Cargo.toml) 的 `rust-version` 是最低支持版本真源，根 [`rust-toolchain.toml`](../../rust-toolchain.toml) 固定开发工具链；`scripts/check_ssot.py` Check 17 校验 MSRV 声明，Check 35 校验 Cargo、Clippy、rustup、Dev Container、CI 与 Rust-0 生成器的版本一致性。 |
| **`WS-42`** | [容器与 CI 资源预算治理门禁](../governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md) | `R-OSS-06` | 根 [`Cargo.toml`](../../Cargo.toml) 强制 `[profile.dev]` 与 `[profile.test]` 关闭调试信息（`debug = 0`/`false`），并约定 `CARGO_TARGET_DIR` 仓外隔离、`CARGO_INCREMENTAL=0` 与单线程安全模式；`scripts/check_ssot.py` Check 17 缺失低资源配置即 FAIL。 |
| **`WS-43`** | [零垃圾测试与零表演式门禁铁律](../governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md) | `R-TEST-01`、`R-TEST-02`、`R-TEST-06` | 严禁保留或新增纯字符串扫描、空断言、永远 PASS 的表演式门禁或占位测试；废弃矩阵（`check_pareto_16cell.py`、`check_language_completeness_matrix.py`、`check_50dim_completeness_matrix.py`）退出权威门禁；`scripts/check_ssot.py` 17/17 每条检查均强制非空扫描基数守卫与可证伪失败模式。 |

## 知识图谱关联边

- `[refines]` $\to$ [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)
- `[refines]` $\to$ [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)
- `[refines]` $\to$ [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./SEMANTIC_LIFTER_BOUNDARY_SPEC.md)
- `[refines]` $\to$ [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
- `[aligned_with]` $\to$ [`WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](../governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md)
- `[references]` $\to$ [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)
- `[references]` $\to$ [`ref/diagnostics.json`](./ref/diagnostics.json)
- `[references]` $\to$ [`ref/wire_formats.schema.json`](./ref/wire_formats.schema.json)
- `[references]` $\to$ [`ref/tokens.json`](./ref/tokens.json)
- `[references]` $\to$ [`ref/grammar.ebnf`](./ref/grammar.ebnf)
- `[references]` $\to$ [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)
- `[enforced_by]` $\to$ [`preflight.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/preflight.py)
- `[enforced_by]` $\to$ [`check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py)
- `[proved_by]` $\to$ [`AxiomCheck.lean`](../../proofs/lean4/Audit/AxiomCheck.lean)
