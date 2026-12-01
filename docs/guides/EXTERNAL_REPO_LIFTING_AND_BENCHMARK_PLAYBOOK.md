---
doc_id: GUIDE-EXTERNAL-REPO-LIFTING-01
title: 外部工程语义提升、双轨差分对拍与跨领域基准手册
diataxis_quadrant: how-to
layer: Layer 1 (Authored Normative & Explanation)
status: active
date: 2026-11-27
---

# 外部工程语义提升、双轨差分对拍与跨领域基准手册

> **文档定位（Diátaxis How-To Guide）**：面向需要将既有系统软件仓库渐进引入 Gift P-1 的工程团队，系统说明整仓语义提升管线（`giftc lift-repo`）、双轨影子差分对拍工作流（`giftc compare-repo`）、四类非金融系统核心的跨领域基准对照矩阵，以及面向大型工程的增量缓存、外部 SMT 桥接（`giftc smt-check`）与生产堆栈回映射（`giftc remap-trace`）闭环工具链。基础语法对照见 [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./ROSETTA_STONE_MIGRATION_GUIDE.md)，五分钟上手见 [`QUICKSTART_HUMAN_5MIN.md`](./QUICKSTART_HUMAN_5MIN.md)，完整命令参数索引见 [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)。

## 1. 三层外部工程语义提升管线（`giftc lift-repo`）

对外部存量仓库执行迁移时，Gift 遵循**保守提升、显式留洞、分层隔离**原则（参见 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 与 [`ADR-065`](../adr/ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)），不依赖黑盒自动转译猜测未声明不变量，而是通过三层确定性管线完成仓库级语义提升：

```text
[外部存量仓库 (Rust / C / Go / TS / Python)]
  -> 第 1 层: 整仓扫描与 Zone A / B / C 静态分层  (依赖图 + 效应/硬件边界分类)
  -> 第 2 层: AST 级 P-1 语义提升                 (类型/状态机/port/量纲骨架提取)
  -> 第 3 层: decide("...") 保守留洞与核验闭合    (TrustHole 标记 -> 人工补全 -> Wall 2 证明)
```

### 1.1 第 1 层：整仓扫描与 Zone A / B / C 分层规则

执行整仓扫描命令以生成模块拓扑与分层清单：

```bash
giftc lift-repo ./legacy_repo --out ./lifted_workspace --report ./lift_report.json
```

扫描器沿静态调用图与外部符号引用表将原仓模块划分至三个隔离区：

| 目标分区 | 判定依据与准入边界 | 典型系统模块 | 提升产物形态 |
| :--- | :--- | :--- | :--- |
| **Zone A（确定性纯核）** | 无非确定性 I/O、无动态堆分配需求、无裸指针与异步挂起；可静态验证栈帧与状态不变量 | 共识状态机、协议帧解析、PID 控制律、页位图与区间校验 | 纯 `.gift` 模块，启用 `always`/`keep`/`never` 与 Wall 2 静态证明 |
| **Zone B（受控效应编排）** | 存在网络收发、持久化 WAL 落盘、时钟与超时取消，但业务逻辑可通过抽象 `port` 与四态 `Outcome` 建模 | RPC 调度器、连接会话管理、WAL 刷盘与恢复编排 | 带效应行 `! PortName` 与 `within` 超时的 `.gift` 模块，统一收口于 `gift.toml` `[bind]` |
| **Zone C（底层适配隔离）** | 涉及 `unsafe` 裸指针、寄存器 MMIO、DMA 缓冲、系统调用或第三方原生库绑定 | 网卡零拷贝收发、MCU 外设寄存器驱动、`io_uring`/POSIX 文件描述符封装 | 保持既有语言极小薄层，自动生成 `port` 契约与 `FfiErrorCode` 防火墙垫片 |

### 1.2 第 2 层：AST 级 P-1 语义提升

对于划入 Zone A/B 的源码，提升器直接解析源语言 AST 并按确定性规则映射至 Gift P-1 22 关键字表层（词法与文法规范见 [`tokens.json`](../spec/ref/tokens.json) 与 [`grammar.ebnf`](../spec/ref/grammar.ebnf)）：

1. **代数类型与状态机提取**：将结构体、带标签联合体与状态枚举映射为规范 `type` 定义；将隐式空值判断改写为 `check cond else .Variant` 前置守卫与穷尽 `match`。
2. **显式绑定与状态跃迁分离**：区分不可变绑定 `bind` 与受控状态跃迁 `<-` / `+=` / `-=`，消除赋值与等式混淆。
3. **物理量纲与外部输入边界**：对带有单位后缀或物理约束的数值字段生成名义量纲 `unit` 占位声明；来自网络套接字、串口帧或磁盘扇区的原始字节统一包裹为 `Untrusted<T>`，要求经显式校验函数脱污后方可进入核心状态机。
4. **端口抽象提取**：将跨层 I/O 调用抽离为 `port` 接口方法，并在目标工作区根清单 `gift.toml` 中生成待确认的 `[bind]` 映射骨架（规范见 [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)）。

### 1.3 第 3 层：`decide()` 保守留洞机制

当 AST 提升器遇到源语言无法静态确证语义的代码片段时，**严禁生成似是而非的伪实现或空洞不变量**，而是按确定性策略分类处理：

| 源仓 AST 结构 | 提升器默认动作 | 是否产生 `TrustHole` |
| :--- | :--- | :---: |
| 纯记录结构体、枚举与无副作用条件分支 | 直接反升为 P-1 `type`、`match` 与 `check ... else` | 否 |
| 外部网络/串口/磁盘原始字节入口 | 自动包裹 `Untrusted<T>` 并生成脱污 `port` 签名 | 否 |
| 隐式溢出算术、无界循环、隐式全局可变状态或跨线程共享锁 | 发射显式 `decide("...")` 意图空洞并记录源位置 | **是** |
| 裸指针解引用、内联汇编或寄存器 MMIO | 隔离至 Zone C 适配器并生成 `FfiErrorCode` 防火墙 | 否（受 Zone C 契约约束） |

典型留洞骨架示例（Raft 日志追加前置检查）：

```gift
fn on_append_entries(state: RaftNode, req: AppendEntriesReq) -> Result<RaftNode, RaftError> {
  check req.term >= state.current_term else .StaleTerm(current: state.current_term)
  decide("Verify log matching property and commit_index monotonicity for prev_log_index")
}
```

- **保守可靠性约束**：所有未闭合的 `decide("...")` 节点在编译期登记为 `TrustHole`，允许早期类型检查与局部原型联调，但在 `giftc build --release` 与 Wall 2 核验门禁下被严格阻断；该保守留洞与语义保持性质由 [`Gift67_SemanticLiftingAndSourceMapSoundness.lean`](../../proofs/lean4/Gift/Wall2/Gift67_SemanticLiftingAndSourceMapSoundness.lean) 提供形式化约束。
- **渐进闭合流程**：工程师依据 `lift_report.json` 中的空洞清单逐项补全前置守卫与不变量，直至 `TrustHole` 计数清零后进入双轨对拍阶段。

## 2. 双轨影子差分对拍工作流（`giftc compare-repo`）

在将提升后的 Gift 核心替换回原系统之前，通过 `giftc compare-repo` 执行离线语料回放与线上镜像双跑，对原仓实现（基线轨）与 Gift 生成的 Rust 2024 产物（候选轨）进行确定性差分对拍：

```bash
giftc compare-repo \
  --baseline ./legacy_repo/bin/baseline_harness \
  --candidate ./lifted_workspace/.gift-build/candidate_harness \
  --corpus ./benchmarks/corpus.jsonl \
  --scorecard ./compare_scorecard.json
```

### 2.1 对拍语料格式

对拍语料采用按行分隔的规范化 JSONL（或二进制 `GFTREC01` 录制流，线格式见 [`wire_formats.schema.json`](../spec/ref/wire_formats.schema.json)），每条记录完整描述输入事件、确定性环境上下文与比对策略：

```json
{
  "case_id": "raft-split-vote-0042",
  "domain": "raft_consensus_core",
  "seed": 42001,
  "steps": [
    { "op": "request_vote", "args": { "term": 5, "candidate_id": 2, "last_log_idx": 18, "last_log_term": 4 } },
    { "op": "append_entries", "args": { "term": 5, "leader_id": 1, "prev_log_idx": 18, "commit_idx": 17 } }
  ],
  "oracle_policy": "strict_state_and_error_code"
}
```

- **确定性驱动**：时钟刻度、随机数种子与故障注入序列（丢包、乱序、断电截断）均由语料显式注入，确保基线轨与候选轨在相同输入序列下可逐比特复现。
- **结构化分歧归因**：比对器按 `(case_id, step_index)` 对齐双方输出，精确区分输出值不一致（`FieldValueMismatch`）、状态机变体分歧（`VariantMismatch`）、错误码偏差（`ErrorCodeMismatch`）以及候选轨提前静态阻断的非法输入（`ExpectedStaticRejection`）。

### 2.2 三维计分卡说明（`compare_scorecard.json`）

`giftc compare-repo` 产出的计分卡由三组客观可复核指标组成，作为工程评审与灰度切流的量化依据：

| 计分维度 | 核心指标 | 计算口径与工程含义 |
| :--- | :--- | :--- |
| **行为等价率** | `behavioral_equivalence_rate`、`divergent_cases`、`expected_static_rejections` | 合法输入集上候选轨与基线轨状态输出及错误码完全一致的用例占比；针对非法/畸形输入单独统计“原仓崩溃或静默出错、Gift 显式返回错误变体”的安全偏离条目。 |
| **静态缺陷检出** | `static_defects_blocked`、`defect_taxonomy_counts`、`trust_holes_remaining` | 汇总提升与编译期由 Wall 2 及类型/效应检查器拦截的原仓潜在缺陷（越界访问、算术溢出、状态漏判、未处理 `Halt`/超时、悬垂页号等），要求上线前 `trust_holes_remaining == 0`。 |
| **代码复杂度计分卡** | `sloc_ratio`、`cyclomatic_delta`、`max_nesting_delta`、`implicit_state_count` | 对比基线与候选实现在剔除注释与空行后的有效代码行数（SLOC）、平均/最大圈复杂度、最大分支嵌套深度与模块级隐式可变状态数，用于评估迁移后的维护成本与可读性变化。 |

示例计分卡片段（节选自 Raft 基准对拍输出）：

```json
{
  "domain": "raft_consensus_core",
  "behavioral_equivalence_rate": 1.0,
  "divergent_cases": 0,
  "expected_static_rejections": 14,
  "static_defects_blocked": 6,
  "trust_holes_remaining": 0,
  "complexity": { "sloc_ratio": 0.78, "cyclomatic_delta": -9, "max_nesting_delta": -2, "implicit_state_count": 0 }
}
```

## 3. 跨领域非金融基准对照矩阵

为验证 Gift 在通用系统软件上的表达力与静态证明收益，基准套件覆盖四个典型非金融系统核心。所有示例源码均位于仓库 `examples/systems/` 目录，其语义提升与源映射可靠性依托 [`Gift67_SemanticLiftingAndSourceMapSoundness.lean`](../../proofs/lean4/Gift/Wall2/Gift67_SemanticLiftingAndSourceMapSoundness.lean) 及核心核验内核 [`Gift02_Wall2Gfc1Kernel.lean`](../../proofs/lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean)。

### 3.1 四大非金融系统核心对照表

| 系统领域 | 基准核心与源码链接 | 传统语言常见缺陷类别 | Gift 静态阻断机制 | Zone 划分 | 关键形式化不变量与证明锚点 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **分布式共识** | **Raft 共识核心**<br>[`raft_consensus_core.gift`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/examples/systems/raft_consensus_core.gift) | 任期回退（Term regression）、同任期重复投票（Double vote）、`commit_index` 超过日志末尾、未处理 RPC 超时导致脑裂重发 | `always`/`keep` 双态不变量检查、`match` 穷尽状态机、四态 `Outcome` 阻断 `Halt` 盲目重试 | 核心状态机 **Zone A**；网络 RPC 编排 **Zone B** | `keep current_term >= old(current_term)`；`always commit_index <= log_len`；单任期至多授出一票（[`Gift67`](../../proofs/lean4/Gift/Wall2/Gift67_SemanticLiftingAndSourceMapSoundness.lean) / [`Gift02`](../../proofs/lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean)） |
| **网络协议解析** | **HTTP/1.1 帧解析器**<br>[`http_frame_parser.gift`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/examples/systems/http_frame_parser.gift) | 缓冲区越界读、`Content-Length` 与 `Transfer-Encoding` 走私（Request smuggling）、半包状态机漏分支、未验证头部注入 | `Untrusted<T>` 污点隔离、有界切片与区间索引证明、零异常早退 `check ... else`、显式上限约束 | 零拷贝解析核 **Zone A**；Socket 读写 **Zone C** | `always cursor <= buf_len`；`never has_content_length && has_chunked`；单帧头部字节与字段数静态有界（[`Gift67`](../../proofs/lean4/Gift/Wall2/Gift67_SemanticLiftingAndSourceMapSoundness.lean)） |
| **嵌入式实时控制** | **无人机 PID 飞控与看门狗**<br>[`drone_pid_flight_controller.gift`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/examples/systems/drone_pid_flight_controller.gift) | 物理量纲混用（弧度/角度、毫秒/微秒）、积分饱和（Integral windup）与 PWM 占空比越界、看门狗喂狗超时漏处理、堆分配导致实时抖动 | 名义量纲 `unit` 静态检错、Zone A 零堆与栈帧上界门禁、有界定点/饱和算术、`never` 安全红线 | 控制律与安全闸门 **Zone A**（`#![no_std]`）；IMU/PWM 驱动 **Zone C** | `always pwm_min <= thrust_cmd && thrust_cmd <= pwm_max`；`always integral_abs <= integral_cap`；看门狗超时强制进入降级停机态（[`Gift67`](../../proofs/lean4/Gift/Wall2/Gift67_SemanticLiftingAndSourceMapSoundness.lean)） |
| **存储引擎内核** | **LSM-Tree 页分配器与 WAL**<br>[`lsm_page_allocator.gift`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/examples/systems/lsm_page_allocator.gift) | 重复分配同一页号（Double allocation）、释放后悬垂引用、WAL 序列号（LSN）非单调、断电恢复后空闲页位图与已分配计数不一致 | `keep` 资源守恒不变量、有界集合与容量前置检查、四态 `Outcome` 隔离落盘不确定态 | 页表分配与元数据核 **Zone A**；磁盘 `fsync` 与块设备 **Zone B/C** | `keep free_pages + allocated_pages == total_pages`；`keep next_lsn >= old(next_lsn)`；`never allocated_pages > total_pages`（[`Gift67`](../../proofs/lean4/Gift/Wall2/Gift67_SemanticLiftingAndSourceMapSoundness.lean) / [`Gift02`](../../proofs/lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean)） |

### 3.2 跨领域验证共性要点

1. **零堆与有界内存可迁移性**：上述四类核心的 Zone A 状态机均不依赖动态堆分配，既可嵌入服务器端高吞吐进程，也可通过 `#![no_std]` 路径部署至微控制器环境。
2. **故障语义统一建模**：网络分区（Raft）、半包截断（HTTP/1.1）、传感器超时（无人机看门狗）与磁盘落盘挂起（LSM-Tree WAL）均统一收敛为四态 `Outcome<T, E>` 中的 `Cancel` 与 `Halt`，消除“异常未捕获”或“对未知结果盲目重试”的共性缺陷。

## 4. 大工程闭环工具链

在十万行以上的多模块仓库中，仅靠单文件检查无法满足日常迭代、复杂不变量求解与生产排障需求。Gift 通过三项闭环工具链能力支撑大型工程的持续集成与运维。

### 4.1 多文件 `gift.lock` 与持久化增量早期截断缓存

大型工作区通过根清单 `gift.toml` 与离线锁文件 `gift.lock` v2 钉扎全部模块依赖、端口绑定与能力预算（使用领域分离 BLAKE3 哈希防止隐式漂移），并在 `.gift_cache/` 中维护跨进程持久化增量缓存：

```text
module.gift 变更 -> 计算 source_ast_hash (实现指纹)
                 -> 仅重检当前模块并重新推导 gfi1_interface_hash (接口+效应+不变量摘要)
                 -> 若 gfi1_interface_hash 与 .gift_cache/ 一致 => 触发早期截断 (跳过全部下游模块)
                 -> 若不一致 => 沿拓扑序增量重检直接受影响下游
```

- **双键内容寻址**：分离实现哈希与 `GFI1` 接口摘要哈希，确保仅修改函数体内部实现而不改变导出签名、效应行或公开不变量时，下游模块零重复编译与零重复证明。
- **离线可复现校验**：CI 流水线执行 `giftc pkg-resolve` 核验 `gift.lock` 摘要一致性，确保任意构建节点在离线环境下产出逐比特一致的中间产物。

### 4.2 外部 SMT-LIB2 升级桥接（`giftc smt-check`）

内置 Wall 2 核验内核优先以确定性微秒级策略闭合绝大多数线性算术与区间不变量；对于涉及高维约束、多变量耦合或较深路径条件的复杂验证条件（VC），可通过 `giftc smt-check` 桥接外部标准 SMT-LIB2 求解器（`Z3`、`cvc5`、`Alt-Ergo`）：

```bash
giftc smt-check ./examples/systems/lsm_page_allocator.gift --solver z3 --timeout-ms 5000 --emit-smt2 ./out/vc.smt2
```

| 求解结果 | 工具链动作与门禁语义 |
| :--- | :--- |
| **`unsat`（附可检证明）** | 外部求解器确认不存在违反不变量的反例，导出标准证明迹并经独立核验内核复核后签发通过证据。 |
| **`sat`（附反例模型）** | 将求解器返回的变量赋值自动反解为可读 `.gift` 字段值与调用前置条件，直接定位逻辑漏洞并可一键沉淀为回归用例。 |
| **`unknown` / 超时** | 针对不可判定的非线性算术（`QF_NIA`）或超出预算的查询，诚实返回 `HB-01` 边界诊断，引导开发者拆解引理、收紧区间或转交 Lean 4 证据槽，**严禁静默视为通过**。 |

### 4.3 `.gift.map` 生产堆栈与火焰图回映射（`giftc remap-trace`）

Gift 编译器在将 `.gift` 降级为自包含 Rust 2024 源码与二进制产物时，同步发射确定性源映射文件 `.gift.map`（记录生成产物中的函数符号、文件行号、内联展开链与原始 `.gift` 模块路径、行列区间及不变量名称的精确映射，其映射保真性由 [`Gift67_SemanticLiftingAndSourceMapSoundness.lean`](../../proofs/lean4/Gift/Wall2/Gift67_SemanticLiftingAndSourceMapSoundness.lean) 约束）。

生产环境出现进程异常堆栈或采集到 CPU 性能采样（如 `perf script` / 折叠火焰图 `.folded`）时，运维与研发人员可离线执行回映射，无需在生产容器中存放源码：

```bash
giftc remap-trace --map ./build/service.gift.map --input ./prod_panic.log --format backtrace
giftc remap-trace --map ./build/service.gift.map --input ./cpu_profile.folded --format flamegraph -o ./gift_cpu.folded
```

火焰图折叠栈回映射示意（保持采样计数守恒）：

```text
# 回映射前 (生成态 Rust 2024 符号)
lsm_gen::page_alloc::__gift_step_alloc_page_0x4a;lsm_gen::wal::__gift_append_lsn 1280

# 回映射后 (原始 .gift 源码语义层)
examples/systems/lsm_page_allocator.gift:alloc_page:L42;examples/systems/lsm_page_allocator.gift:append_wal_record:L89 1280
```

- **异常堆栈还原**：将底层 Rust 2024 生成符号与行号折叠还原为原始 `.gift` 函数名、源码行号及关联的 `check`/`always` 锚点。
- **火焰图热点归因**：保持采样权重守恒，将折叠栈中的生成态符号合并映射回 `.gift` 语义层，使性能分析团队能够直接针对 `.gift` 模块与状态机热点实施优化。

## 5. 关联文档与验证索引

- **迁移基础与快速上手**：[`ROSETTA_STONE_MIGRATION_GUIDE.md`](./ROSETTA_STONE_MIGRATION_GUIDE.md) · [`QUICKSTART_HUMAN_5MIN.md`](./QUICKSTART_HUMAN_5MIN.md) · [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)
- **四类非金融基准核心源码**：[`raft_consensus_core.gift`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/examples/systems/raft_consensus_core.gift) · [`http_frame_parser.gift`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/examples/systems/http_frame_parser.gift) · [`drone_pid_flight_controller.gift`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/examples/systems/drone_pid_flight_controller.gift) · [`lsm_page_allocator.gift`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/examples/systems/lsm_page_allocator.gift)
- **形式化可靠性证明**：[`Gift67_SemanticLiftingAndSourceMapSoundness.lean`](../../proofs/lean4/Gift/Wall2/Gift67_SemanticLiftingAndSourceMapSoundness.lean) · [`Gift02_Wall2Gfc1Kernel.lean`](../../proofs/lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean)
- **规范与工具链参考**：[`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md) · [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) · [`tokens.json`](../spec/ref/tokens.json) · [`grammar.ebnf`](../spec/ref/grammar.ebnf) · [`wire_formats.schema.json`](../spec/ref/wire_formats.schema.json) · [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · [`ADR-065`](../adr/ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)
