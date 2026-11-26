# Gift 混合自举编译器架构（E-10 / ADR-073 EB-2）

本目录承载 Gift 编译器依据 [`ADR-073`](../docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) §4（边缘边界锁定 `EB-2`）建立的**三区混合自举（Hybrid Self-Hosting）** `.gift` 源码骨架与核心判定内核。全部 `.gift` 源文件严格遵循 [`docs/spec/ref/tokens.json`](../docs/spec/ref/tokens.json) 与 [`docs/spec/ref/grammar.ebnf`](../docs/spec/ref/grammar.ebnf) 所锁定的 **P-1 22 词零重载表层语法**（16 全局 + 4 上下文 + 2 循环域；零 `;`、零 `@`、零 `?.`、零 `/*` 块注释、零原始浮点字面量及零已淘汰关键字）。

## 1. 三区混合自举拓扑（60% + 30% + 10% = 100% 闭合）

根据 [`ADR-073`](../docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) §4.1 的反向证伪结论，两类极端方案均不可取：将递归 CST/HIR 内存池、Salsa 增量记忆化缓存及外部 OS/SMT I/O 强行塞入零堆/16 KiB 栈的 Zone A 会导致人工定长缓冲区膨胀；而将词法分析、LL(1) 预测解析、类型/效应检查与独立 Wall 2 证明复验滞留于外部宿主语言则削弱核心信任根的自洽性。据此，编译器按物理计算属性与可信边界划分为三个正交分区，并在本目录内完成 **Zone A 60% + Zone B 30% + Zone C 10% = 100%** 的三区 `.gift` 架构闭合：

| 分区 | 对应运行区 | 目标配比（架构锚点） | 源码位置 | 职责范围与物理约束 |
| :--- | :--- | :---: | :--- | :--- |
| **Zone A（纯核自举层）** | `core_m0` | **~60%** | `compiler/zone_a/*.gift`（4 模块） | 词法 FSM（`M1`）、无回溯 LL(1) 预测解析核（`M2`）、类型等价与 Zone A 零堆/循环作用域不变量检查核（`M3`/`M4`）、独立 Wall 2 `GFC1 v2` 证明步验签核。强制纯函数确定性、零堆分配、零 `port`/FFI、零 `unsafe`、零原始浮点、栈帧 $\le 16\text{ KiB}$ 且全部循环具备显式有界秩（`for ... by ...` 或有限区间）。 |
| **Zone B（托管增量层）** | `dist_m2` | **~30%** | `compiler/zone_b/*.gift`（2 模块） | 基于索引 Arena 的无损 CST/HIR 节点分配与遍历降级、Salsa 风格增量依赖指纹修订与早截断（Early Cutoff）查询图、结构化诊断收集与修复补丁编排。允许托管内存与有界图遍，严禁直接发起 OS/FFI 系统调用；外部诊断输出必须经由显式 `port` 与 `within` 截止预算隔离。 |
| **Zone C（薄宿主边界层）** | `app_host` | **~10%** | `compiler/zone_c/*.gift`（3 端口契约模块）+ `crates/`（Rust Stage 0 宿主适配器） | 操作系统文件系统与标准输入输出能力端口（`HostFsPort`、`HostStdioPort`）、外部 SMT 求解器（`Z3`/`cvc5`）SMT-LIB2 子进程通信端口（`SmtProcessPort`）及 `rustc`/LLVM 原生代码发射宿主端口（`TargetBackendPort`）。严格封装于显式 `port` 边界、`within` 超时预算与 FFI panic 防火墙之后，全部外部返回值按 `Untrusted<T>` / 污点回执校验后再注入 Zone B/A。 |
| **三区合计** | `core_m0` + `dist_m2` + `app_host` | **100% 闭合** | `compiler/zone_{a,b,c}/*.gift`（9 模块） | 词法/解析/类型/Wall 2 纯核、增量 Arena/Salsa 编排层与宿主 I/O/SMT/后端端口契约完整闭合，职责零越界。 |

### 单向依赖不变量

三区之间的调用与数据流严格维持单向无环拓扑：

```text
Zone C (app_host, Gift 端口契约 + Rust 适配器 ~10%)
   |  注入不可变源码快照与显式 port 句柄（Untrusted<T> / Alethe / SHA-256 校验边界）
   v
Zone B (dist_m2, Gift ~30%)
   |  调用纯核判定、校验与验签原语（零外部 I/O 泄漏）
   v
Zone A (core_m0, Gift ~60%)
```

- **禁止** Zone A 反向依赖 Zone B 或 Zone C，禁止在 Zone A 声明或调用任何 `port`。
- **禁止** Zone B 绕过显式 `port` 直接访问操作系统文件系统、网络或子进程。
- `~60% / ~30% / ~10%` 为依据子系统职责划定的架构锚点，其硬门禁在于**职责零越界**而非僵化行号配额。

## 2. 模块清单

### 2.1 Zone A 纯核自举模块（`compiler/zone_a/`）

| 文件 | 核心职责 | 关键不变量与约束 |
| :--- | :--- | :--- |
| [`zone_a/lexer_fsm.gift`](./zone_a/lexer_fsm.gift) | P-1 22 词零重载确定性有限状态词法扫描核 | `classify_keyword` 精确覆盖 22 词；`is_retired_keyword` 显式拦截已淘汰词；`check_forbidden_lexeme` 硬拒绝 `;`（59）、`@`（64）、`?.`（63+46）、`/*`（47+42）；`LexerState` 保持 `pos` 与 `emitted` 单调递增。 |
| [`zone_a/ll1_parser_core.gift`](./zone_a/ll1_parser_core.gift) | 无回溯 LL(1)（$k=1$）顶层项与语句预测调度核 | `predict_top_level` 精确分派 `bind`/`type`/`unit`/`fn`/`port`/`EOF`；`classify_for_header` 实施左提取 `for ... in` / `for ... by` 零回溯消歧；`ParserCursor` 维持块嵌套深度 $\le 64$ 且括号配平。 |
| [`zone_a/type_invariant_kernel.gift`](./zone_a/type_invariant_kernel.gift) | 结构类型等价、Zone A 零堆/零浮点约束与循环作用域核 | `types_equivalent` 处理结构等价与底类型 `TyNever`；`verify_zone_a_type` 拒绝 `TyHeapList` 与 `TyRawFloat` 并累计栈帧字节 $\le 16384$；`check_loop_control` 强制 `break`/`continue` 仅出现于 `loop_depth > 0` 作用域内；强制 Zone A 零 `port` 调用。 |
| [`zone_a/wall2_gfc1_verifier.gift`](./zone_a/wall2_gfc1_verifier.gift) | 独立 Wall 2 `GFC1 v2` 字节码证明步验签核 | 校验魔数 `0x47464331`（`1195787057`）与版本 `2`；无条件拒绝 `TrustHoleOp`（防证明洗白）；逐步校验输入/输出哈希链与最终根哈希，全部通过时返回证据格顶层 `EvidenceLevel.Proven`。 |

### 2.2 Zone B 托管增量模块（`compiler/zone_b/`）

| 文件 | 核心职责 | 关键不变量与约束 |
| :--- | :--- | :--- |
| [`zone_b/ast_hir_arena.gift`](./zone_b/ast_hir_arena.gift) | 基于索引 Arena 的无损 CST/HIR 节点分配与遍历降级 | `ArenaLedger` 保持 `cst_len`/`hir_len`/`lowered_nodes` 单调递增且不超过容量上限；`validate_child_slice` 验证父子节点索引拓扑有序（`first_child > parent_id`）且切片不越界；迭代遍历避免无界递归栈溢出。 |
| [`zone_b/salsa_query_graph.gift`](./zone_b/salsa_query_graph.gift) | 增量依赖指纹修订与早截断查询图 + `port` 诊断输出 | `QueryRevisionGraph` 维持修订号 `current_rev >= 1` 单调递增；`evaluate_query_early_cutoff` 实现 Salsa 2022 早截断逻辑（指纹未变时仅推进 `verified_at` 而不推进 `changed_at`）；外部诊断与修订刷新严格经由 `port DiagnosticSink` 与 `within 50ms` 预算执行。 |

### 2.3 Zone C 宿主边界端口模块（`compiler/zone_c/`）

| 文件 | 核心职责 | 关键不变量与约束 |
| :--- | :--- | :--- |
| [`zone_c/host_io_bridge.gift`](./zone_c/host_io_bridge.gift) | 文件系统与标准输入输出能力端口（`HostFsPort`、`HostStdioPort`）、入口污点边界与路径规范化 | 全部宿主原始字节封装于 `Untrusted<T>`；`normalize_host_path` 强制拒绝空路径、空字节（`0`）、反斜杠（`92`）、`..` 越权遍历及深度 $> 64$；`load_verified_source` 强制 `within 200ms`/`50ms` 截止预算与 $\le 16\text{ MiB}$ 载荷上限。 |
| [`zone_c/smt_process_port.gift`](./zone_c/smt_process_port.gift) | 外部 `Z3`/`cvc5` SMT-LIB2 子进程通信端口（`SmtProcessPort`）、超时上限与 Alethe 原始回执污点隔离 | `validate_timeout_budget` 锁定 `[10ms, 30000ms]` 硬超时区间；`sanitize_alethe_receipt` 校验 `query_id` 绑定、`RawUnsat` 状态、Alethe 魔数 `0x414C5448`（`1095521352`）及步数上限 $\le 65536$，并强制置 `verified_for_wall2 = false` 以防证明洗白；超时自动触发 `terminate_solver`。 |
| [`zone_c/llvm_rust0_emitter_port.gift`](./zone_c/llvm_rust0_emitter_port.gift) | 底层 `rustc`/LLVM 代码发射宿主端口（`TargetBackendPort`）与确定性 SHA-256 产物校验 | `EmitRequest` 限制优化级别 `[0, 3]` 与 IR 体积 $\le 32\text{ MiB}$；`verify_deterministic_artifact` 校验零退出码、非空产物及独立重算的 32 字节（4×64-bit）`Sha256Digest` 全字精确相等，不匹配时返回 `NondeterministicDigest`。 |

## 3. 工程状态与分阶段切线说明（EB-3 诚实边界）

依据 [`ADR-073`](../docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) §5（`EB-3` 分阶段工程切线）：

- **当前已完成**：E-10 `EB-2` 混合自举编译器三区（Zone A 4 份纯核自举模块 + Zone B 2 份增量图与 Arena 模块 + Zone C 3 份宿主边界端口契约模块，合计 9 份 `.gift` 模块，60% + 30% + 10% = 100% 闭合）的 P-1 22 词零重载 `.gift` 源码骨架、核心算法实现、宿主污点隔离契约及静态词法/语法合规校验。
- **后续受控阶段验收**：Stage 0（Rust 宿主前端 `crates/gift-v1-frontend`）编译并运行 `compiler/` 全部 `.gift` 模块，以及 `v0.5` Zone A 首批自举双阶段逐比特等价校验与 `v1.0` 全量混合自举闭环，将在启用本地 `cargo`/`giftc` 构建与回归测试门禁后按里程碑依次闭合。
