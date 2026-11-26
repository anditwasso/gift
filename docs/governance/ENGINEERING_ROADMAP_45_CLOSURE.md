# Gift 语言与工具链 45 项深度工程收口路线图与生态驱动边界

> **文档路径**：`docs/governance/ENGINEERING_ROADMAP_45_CLOSURE.md`
> **遵循标准**：ISO/IEC/IEEE 42010:2022 · 对应主架构见 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)、[`ARCHITECTURE_RUNBOOK.md`](../guides/ARCHITECTURE_RUNBOOK.md)、[`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)（`EB-3` 分阶段切线）与 [`V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md)

## 1. 三级发布门禁与 `EB-3` 阶段切线总览（`#1` – `#45`）

依据 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) §5 锁定的 **`EB-3` 分阶段工程切线**，原 45 项深度工程收口台账按“先纵贯最小活体主干、再固化生产核心与首批自举、终至全生态冻结”的单调递增节奏，统一映射至 **`v0.1` 垂直脊柱 / `v0.5` 生产核心 / `v1.0` 全生态**三阶段门禁：

| `EB-3` 阶段切线（原发布层级） | 阶段定位 | 涵盖条目 | 核心退出门禁 |
| :--- | :--- | :--- | :--- |
| **`v0.1` 垂直脊柱**（Tier 1 · 生存底线） | 拆巨石、清旧债、贯通五目标最小活体纵贯主干、立极小 TCB（实施清单见 [`V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md)） | `#1–#7`, `#10–#11`, `#22`（10 项） | `gift-v1-frontend` 物理三拆与 P-1 22 词前端升级、删 6 旧解析器、退役 `gift-author-kernel`、6 项黄金坩埚编译与独立 3 依赖 `gift-verifier` Wall 2 严格核验全绿、真机 Lean 4.36.0 64 模块 `lake build` + `AxiomCheck` 0 `sorry`、11-Crate 工作区全量测试通过、4 项零依赖 Python 静态门禁通过、纯 Rust `gift-ops` 与 TS 零依赖 |
| **`v0.5` 生产核心**（Tier 2 · 生产红线） | 补齐三区隔离、内存复用、持久 WAL、外部 SMT、增量 LSP、黑盒一致性与 Zone A 首批自举 | `#8–#9`, `#12–#21`, `#23–#29`, `#32–#33`, `#36–#45`（31 项） | 完整 Zone A/B/C 隔离与 `port`/FFI 防火墙、Perceus MIR 原地复用、HoTT 透镜 `giftc migrate`、`gift.toml`/`gift.lock` 沙箱、`std.*` 30 模块、真实磁盘 WAL `PersistedCps`、`cvc5`/`Z3` Alethe 验签池与 `QF_NIA` 诚实 `HB-01` 降级、Zone B Salsa 增量查询与核心 LSP、3-Way DDC + DST 逐比特重放、`zeroize`/`dudect`、完整 `GFPLG1` ISA、`GFTREC01` 黑盒回放、抗 DoS、ARM64/MSVC/musl CI、Tokio/Embassy、Zone C `catch_unwind` 代码生成、`GFENV1` 加密粉碎、`.gift_cache/`、`cargo-fuzz` 语料库、72h DST 浸泡，以及 **Zone A（`core_m0`）核心子系统首批双阶段自举逐比特一致** |
| **`v1.0` 全生态**（Tier 3 · 生态拓展线） | 闭合完整 `EB-2` 混合自举、多目标发射、企业级工具生态与稳定线协议永久冻结 | `#30–#31`, `#34–#35`（4 项） | 完整 **EB-2 混合自举闭环**（Zone A ~60% + Zone B ~30% + Zone C ~10%）、PubGrub + `.rlib` Sysroot、VS Code / Tree-sitter / DAP、真实 Postgres/SQLite `RelPlan` RLS 下推、多目标发射（`wasm32-wasip2` WIT / `#![no_std]` / 多语言 SDK）、`cargo-dist`/Cosign 签名发布、浏览器 Wasm Playground、冻结 `1.0` ABI 与 `GFC1`/`GFI1` 线协议并归档 `Gift-Eval-50` 实证基准 |

## 2. `EB-3` 分阶段切线边界与不可逾越纪律

为防止单主干编译器在早期研发阶段发生横向特性蔓延导致纵向闭环迟迟无法跑通，各阶段必须严格执行以下纳入/延后切线（双向需求追踪见 [`REQUIREMENTS_TRACEABILITY_MATRIX.md`](./REQUIREMENTS_TRACEABILITY_MATRIX.md) `GIFT-REQ-EB-03`）：

| `EB-3` 里程碑 | 必须闭合的交付切线（In-Scope Cutline） | 显式延后边界（Explicitly Deferred） | 权威验收入口 |
| :--- | :--- | :--- | :--- |
| **`v0.1` 垂直脊柱** | 五目标最小活体纵贯主干：T1 P-1 22 词词法与 0 冲突 LL(1) CST/降级；T2 6 项黄金坩埚端到端编译与 Wall 2 `GFC1 v2` 严格核验；T3 64 模块 Lean 4 `lake build` 与 `AxiomCheck` 审计；T4 11-Crate 工作区全量测试；T5 4 项 Python 静态 CI 门禁，配套 `< 450`-Token `llms.txt` 与 1-step JSON 诊断修复契约。 | 延后 Salsa 增量查询缓存、完整 LSP 传输服务、多引擎外部 SMT 组合求解、多目标 WASM/多语言 SDK 与编译器自举。 | [`V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md) |
| **`v0.5` 生产核心** | Zone A/B/C 完整隔离、Phase 2 外部 SMT 与 `QF_NIA` `HB-01` 诚实降级、Zone B Salsa 增量查询引擎与核心 LSP、DST 三路差分逐比特等价性、Zone A（`core_m0`）词法/解析/静态检查/Wall 2 复验核首批自举。 | 延后全量 Zone B 自举、Pass-5 完整客户端 UI 生态、跨语言多目标 SDK 及 `1.0` 线协议永久冻结。 | [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) §5 · `GIFT-REQ-EB-02/03` |
| **`v1.0` 全生态** | 完整 `EB-2`（`60% / 30% / 10%`）混合自举闭环、全量多目标发射、零停机 `edition` 与双向模式透镜迁移、IDE/DAP/RLS/Wasm Playground、稳定 `1.0` ABI 与 `GFC1`/`GFI1` 线协议冻结及 `Gift-Eval-50` 实证基准报告归档。 | 无核心语言或编译器结构性债务；后续演进严格经 `edition` 轨道受控推进。 | [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) §4–§5 · `GIFT-REQ-CLO-01` |

**强制切线纪律**：在 `v0.1` 垂直脊柱（[`V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md) 目标 T1–T5）全部通过强制退出门禁前，**严禁**向主干合入任何 `v0.5` 或 `v1.0` 的横向扩张代码（例如增量缓存层、完整 LSP 服务或外部多目标发射器），以保证单主干在最小复杂度下率先闭合全链路单调健全性。

## 3. 全部 45 项工程条目精要台账

- **`v0.1` 垂直脊柱（Tier 1 生存底线）**：`#1` `gift-v1-frontend` 物理拆出 `gift-diagrams` 与 `gift-conformance`（按 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)）；`#2` 物理删除 6 个旧重叠前端文件；`#3` 原生词法/CST/降级贯通黄金坩埚样例（详见 [`V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md) T1–T2）；`#4` 根目录 TS 清理与纯 Rust `gift-ops` 接管；`#5` 物理退役 `gift-author-kernel` 旧壳；`#6` `final_paradigm_checker` 真接入编译报错流；`#7` `rust0_ast_verifier` 静态封闭约束为 `giftc build` 强制闸门；`#10` `Gift14` 对齐 P-1 无冲突 LL(1) 文法与全量 Lean 4.36.0 64 模块 `lake build`（T3）；`#11` 真 `--llm-compact` 诊断流接入；`#22` 独立 3 依赖 `gift-verifier` 二进制与构建卫生门禁。
- **`v0.5` 生产核心（Tier 2 生产红线）**：`#8` Perceus `rc==1` MIR 原地复用与区间索引擦除；`#9` `< 16 KiB` Wasm UI 端到端闭环；`#12` `giftc migrate` HoTT 无损迁移；`#13` `gift.toml` 跨包别名与 4 级可见性；`#14` `gift.lock` 能力预算沙箱；`#15` `docs/spec/ref/` 编译期强断言单源驱动；`#16` `std.*` 30 模块运行时实现；`#17` 真实磁盘 `fsync` WAL `PersistedCps` 断电重放；`#18` 生产二进制内嵌 `GSP2` 与 `SIGTERM` 排空；`#19` 多语言跨进程 FFI 实跑；`#20` 100K-LOC 增量 LSP `< 50ms` 压测；`#21` 全量 1,284+ 测试与 `live_rustc` 差分全绿；`#23` 24 张 SVG 投影编译器自身 11-Crate 架构；`#24–#25` 历史流水账与非 ASCII 路径卫生收口（已在 `ADR-069` 完成主体清理）；`#26` 外部 `cvc5`/`Z3` 进程池 + Alethe → `GFC1 v2`；`#27` 3-Way DDC（LLVM/Cranelift/`gift-vm`）+ `--remap-path-prefix`；`#28` `zeroize` 汇编防 DSE + `dudect` 常量时间实测；`#29` 完整 `GFPLG1` 16B 寄存器 ISA 与气隙 `comptime`；`#32` 真实 `*.dst.gift` 故障注入与 `ddmin_dst` 缩例；`#33` ARM Cortex-M / RISC-V `#![no_std]` 交叉编译与 ELF `.stack_sizes` 实测；`#36` `GFTREC01` 生产黑匣子录制与 `giftc replay`；`#37` 编译器自身防 DoS（深度/展开/内存上限）；`#38` ARM64 / Windows MSVC / Linux musl 跨平台 CI 矩阵；`#39` Tokio（Zone B）/ Embassy（Zone A）结构化并发执行器；`#40` `PersistedCps<S>` 扁平状态机代码生成；`#41` Zone C FFI `catch_unwind` + `Untrusted<T>` 自动包装代码生成；`#42` GDPR `GFENV1` 信封加密粉碎与 KMS/HSM 适配；`#43` `.gift_cache/` 跨进程磁盘增量与证明缓存；`#44` `cargo-fuzz`/`libFuzzer` 语料库；`#45` 编译器无关黑盒语言一致性套与 72h DST 浸泡。
- **`v1.0` 全生态（Tier 3 生态拓展线）**：`#30` PubGrub 依赖求解器 + 离线 `.rlib` Sysroot；`#31` VS Code 扩展 + Tree-sitter + DAP 调试；`#34` 真实 Postgres/SQLite `RelPlan` 参数化 SQL 下推与强制 RLS；`#35` `cargo-dist` + Sigstore Cosign 签名发布与浏览器 Wasm Playground。

## 4. Anti-NIH 商业生态驱动边界与三层自动防火墙

**核心强制不变量**：严禁从零重造外部基础设施协议栈。Gift 业务代码仅通过 `port` 声明抽象能力（测试期 `bind` 替换 `SimDb`/`SimNet`），生产期在 **Zone C** 极薄封装成熟 Rust 生态轮子：

| 基础设施域 | Zone C 成熟轮子选型 | 编译器自动注入的三层边界护盾 |
| :--- | :--- | :--- |
| **关系与分析数据库** | `sqlx`（Postgres / MySQL / SQLite）、ClickHouse / DuckDB | ① `catch_unwind` Panic 防火墙（外部驱动崩不拖垮 Zone A/B） |
| **网络与 RPC** | `reqwest`、`axum`、`tonic`（gRPC）、WebSocket | ② `Untrusted<T>` 污点包装（外部字节须验证后方可进入核心） |
| **消息、缓存与云服务** | `rdkafka`、`async-nats`、`fred`（Redis）、S3 / KMS / OTel / MCP | ③ `within` 超时 + 4 态恢复格（断连收敛至 `Retryable`/`FatalUnknown`） |
