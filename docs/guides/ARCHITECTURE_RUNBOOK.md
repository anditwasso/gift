# Gift 架构运行与运维手册

本文档为 Gift 11-Crate 工具链与运行时的日常工程验证、核心二进制入口、Day-2 生产运维灾备及 `SPEC-M6` Wasm 客户端集成提供标准化操作指南。

> **工作区拓扑权威引用**：本手册不重复维护工作区 Crate 清单与依赖图。当前 11-Crate 工作区的机器可读成员定义见根目录 [`Cargo.toml`](../../Cargo.toml)，分层架构与有向无环图（DAG）约束见 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)。

## 1. 全量验证、受限容器串行模式与 Windows 打包卫生

### 1.1 标准全量验证流程

```bash
# 1. 快速静态 SSOT 与文档卫生门禁
python3 scripts/check_ssot.py

# 2. 刷新 docs/generated 只读投影并校验 BLAKE3 同步锁
cargo run --offline -p gift-cli --bin giftc -- docs-sync . --out docs/generated
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .

# 3. 一键全量验证（SSOT 静态门禁 + Rust 工作区 + Wasm 体积预算 + Lean 4 证明与公理检查）
just verify
```

### 1.2 受限容器 `--serial` 串行模式

在容器内存受限（如 `<= 4 GiB`）或低核数沙箱环境中，**必须（MUST）** 启用单作业串行限流并复用单一共享构建缓存目录：

```bash
export CARGO_BUILD_JOBS=1
export RUST_TEST_THREADS=1
cargo test --workspace --locked --jobs 1 -- --test-threads=1
```

### 1.3 Windows 打包与跨平台归档卫生

- 所有活跃源码、文档与夹具路径 **必须（MUST）** 为纯 ASCII 字符，规避 Windows 保留设备名（`CON`/`PRN`/`AUX`/`NUL` 等），统一采用 `LF` 换行符（由 `.gitattributes` 强制约束）。
- 分发归档 **严禁（MUST NOT）** 包含 `target/`、`.gift_cache/`、`.DS_Store` 或未追踪临时文件。

## 2. `giftc` 与 `gift-verifier` 运行入口

- **`giftc`（`crates/gift-cli/`）**：统一编译器与工具链入口，支持 `check`、`build`、`run`、`fmt`、`doctor`、`docs-sync` 等子命令（完整参考见 [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)）。
- **`gift-verifier`（`crates/gift-verifier/`）**：独立 Wall 2 最小可信计算基（3 依赖），失效封闭地复核最终 `Rust-0` 源码与 `GFC1` 证明证书；生产 CI 流水线应当将编译阶段与独立复核阶段物理隔离。

## 3. Day-2 `gift-ops` SRE 与灾备原语

- **隔离控制面探针（`control_plane_rt`）**：独立线程池暴露 `/livez`（死锁看门狗）、`/readyz`（配置、纪元兼容、`recovery_gate == 'OPEN'` 与非排空态联合检查）及有界基数 `/metrics`。
- **GDPR 合规 PITR 灾备门禁**：恢复实例默认锁定于 `PENDING_SHRED_REPLAY`，依次经由 `gift ops replay-shred-tombstones`（重放 `GFSHRED1` 防密钥复活）、`gift ops verify-ledger --from-anchor`（校验 `GFAUDIT1`/`GFCAS2` 与守恒律）及 `gift ops open-cluster-gate` 四阶段失效封闭流转后方可开放流量。
- **混沌演练（`gift ops gameday`）**：仅允许作用于 `SYNTHETIC_CANARY` 合成租户，异常场景通过 `gift replay --shrink --to-dst-test` 沉淀为最小 DST 回归用例。

## 4. `SPEC-M6` `< 16 KiB` Wasm 客户端集成规范

- `crates/gift-client-wasm/` 基于 `core_m0` `#![no_std]` 子集编译至 `wasm32-unknown-unknown`（`opt-level = "z"`、`lto = true`、`panic = "abort"`），硬体积上限 `< 16 KiB`（`< 16,384` 字节）。
- 宿主与 Wasm 客体采用规范 `GFCBOR1` 编码交互，执行无环境权威（No Ambient Authority）约束，由 CI 自动化校验体积预算。

## 5. Zone A / Zone B / Zone C（FFI）本质边界与算法工作负载归属

Gift 通过编译期强制执行的**三区安全与计算边界**（规范定义见 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md) §4、[`ADR-065`](../adr/ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) 与 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) `EB-2`），将强证明纯核、通用动态数据结构与分布式编排层、以及外部宿主 FFI 严格分层。三区依赖方向 **必须（MUST）** 保持严格单向无环：`Zone C (app_host) -> Zone B (dist_m2) -> Zone A (core_m0)`。

### 5.1 Zone A（`core_m0`）与 Zone B（`dist_m2`）的本质对比

在日常工程归类与模块设计中，开发者应依据内存模型、停机性要求、副作用边界与验证范式决定代码归属，而非仅凭业务领域名称猜测：

| 对比维度 | Zone A（`core_m0` · 纯核与证明层） | Zone B（`dist_m2` · 通用动态数据结构与分布式编排层） |
| :--- | :--- | :--- |
| **内存与数据结构模型** | **零动态堆分配**（`#![no_std]`、预分配 `&mut StepScratch` 双缓冲、静态有界集合、16 KiB 静态栈红线）。 | 支持**动态堆分配与一般递归**；采用 **MVS-2A**（可变值语义与静态借用分析）结合 **Perceus** 确定性引用计数复用，兼顾零 GC 停顿与零 `'a` 生命周期标注。 |
| **停机性与控制流** | **严格有界必停机**：静态拒绝无界循环与无界递归，函数栈深与加权燃料上界可静态估测。 | 允许一般递归、动态图遍历、增量求值与长生命周期状态机，不强加 Zone A 的 16 KiB 静态栈或无堆红线。 |
| **纯净度与副作用边界** | **绝对纯净**：零外部 I/O、零时钟/随机源，满足逐比特强确定性（Bit-Exact Determinism）。 | **显式副作用边界**：所有外部交互 **必须（MUST）** 经由类型化 **`port`** 与幂等凭证显式声明，维持重放确定性（Replay-Deterministic）；严禁直接调用 FFI 或 `unsafe`。 |
| **核心验证范式** | 静态类型/效应/借用检查 + **SMT 自动判定** + **Wall 2（`GFC1`）独立复验**与热路径证明擦除（见 [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)）。 | **DST（Deterministic Simulation Testing，确定性仿真验证）**、可控故障注入重放、Belnap 四值凭证账本（`Outcome4`）与不变量回归收缩。 |
| **典型工程定位** | 资金守恒与账本核心状态转移、高频撮合/风控定点数演算、协议编解码、词法/LL(1) 解析核与 Wall 2 核验器。 | 通用动态数据结构与图/树算法、分布式长事务编排、事件驱动工作流、编译器 AST/CST/HIR 图遍与增量查询系统。 |

### 5.2 Zone B（`dist_m2`）的通用算法与系统工作负载归属

必须明确：**Zone B（`dist_m2`）不是“仅用于编译器自举”的特殊过渡区，而是 Gift 面向日常软件工程的通用动态数据结构与分布式编排层**（[`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) `EB-2` 混合自举中的编译器中端仅是其在工程系统中的一个具体实例）。凡需要动态堆内存、递归指针/句柄图结构或跨服务状态编排的通用工作负载，均原生归属 Zone B：

- **图与树算法**：深度优先搜索（**DFS**）、广度优先搜索（**BFS**）、拓扑排序、最短路、强连通分量及动态树遍历。
- **通用动态数据结构**：**并查集（Disjoint Set Union / DSU）**、**线段树（Segment Tree）**、平衡搜索树、动态邻接表与可变索引结构。
- **分布式长事务与编排**：**Saga** 多步事务与补偿状态机、持久化 CPS 挂起/恢复、幂等出箱与基于 `port` 的多服务协同。
- **编译器与增量计算基础设施**：递归 **AST / CST / HIR / MIR** 语义图表示、**Salsa** 增量查询数据库、依赖早停调度与结构化诊断引擎。

当某项业务同时包含“动态图调度”与“硬不变量核算”时，标准工程实践是将不变量核算与状态步进规则下沉至 **Zone A（`core_m0`）** 接受 SMT + Wall 2 强证明，由 **Zone B（`dist_m2`）** 负责动态数据结构维护、图遍历与 `port` 编排调用 Zone A 纯核。

### 5.3 FFI 定义与 Zone C（`app_host`）防火墙外隔离机制

- **FFI（Foreign Function Interface，外部函数接口）定义**：指程序跨越语言或 ABI 边界调用外部原生库、操作系统内核接口或其他语言生态代码（如 C ABI、未经 Gift 静态验证的第三方 Rust crate、外部求解器与原生代码生成库）的接口机制。
- **Zone C（`app_host`）防火墙外隔离范围**：Gift 将全部 FFI 与非验证宿主交互严格收容于 **Zone C（`app_host` / `HostAdapter`）** 防火墙之外，仅允许其承载以下受控宿主能力：
  1. **OS I/O 与底层驱动**：操作系统文件系统、进程、网络套接字、时钟与数据库/消息队列客户端驱动；
  2. **外部重型求解器与编译后端**：外部 SMT 求解器进程/库（如 **Z3 / cvc5**）、原生代码生成与链接后端（如 **LLVM**）以及 JSON-RPC 2.0 LSP 传输层；
  3. **极少数受审计底层 `unsafe` 算子**：确有硬件指令、SIMD 或内核 ABI 访问必要且经独立审计封装的底层算子。
- **零污染隔离不变量（Zero-Contamination Guarantee）**：
  - Zone A 与 Zone B **严禁（MUST NOT）** 直接调用 FFI、引用裸指针或包含 `unsafe` 块（违规在静态检查阶段触发 `E-ZON-FFI-IN-ZONE-A`、`E-ZON-FFI-IN-ZONE-B` 或 `E-ZON-FORBIDDEN-UNSAFE`）。
  - 任何跨越 Zone C 边界的宿主适配器 **必须（MUST）** 满足 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md) §4.2 规定的 `HostAdapterContract` 四项硬门禁：调用方限定为 `ZoneCFfiHost`、全部外部入站数据标记为 `TaintedIngress` 并经显式净化（sanitizer）、边界强制 `catch_unwind` 截断未受控 panic 转为类型化错误、表层 ABI 严禁暴露 `*const`/`*mut` 裸指针。
  - 外部求解器（如 Z3）或宿主计算产生的结论 **严禁（MUST NOT）** 免检信任，必须以可核验的 `GFC1` 证明证书形式交由 Zone A 的独立 Wall 2 核验器复核，确保 Zone C 的外部不确定性与 `unsafe` 实现绝不污染 Zone A / Zone B 的内存安全与形式化证明。
