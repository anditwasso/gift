# Gift 45 项工程收口历史台账（Historical 45-Closure Ledger）

> **文档路径**：`docs/governance/ENGINEERING_ROADMAP_45_CLOSURE.md`
> **文档定位**：本文件为历史工程收口台账，用于留存 `#1`–`#45` 条目的原始编号、历史切线归属与生态边界约束。**前瞻版本规划（`v0.1.0` → `v0.2.0` → `v1.0.0`）已统一收敛至仓库根目录 [`ROADMAP.md`](../../ROADMAP.md)**，本文件不再重复维护前瞻路线图。
> **遵循标准**：ISO/IEC/IEEE 42010:2022 · 关联文档见 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)、[`ARCHITECTURE_RUNBOOK.md`](../guides/ARCHITECTURE_RUNBOOK.md)、[`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)、[`V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md) 与 [`REQUIREMENTS_TRACEABILITY_MATRIX.md`](./REQUIREMENTS_TRACEABILITY_MATRIX.md)。

## 1. 历史 45 项收口条目与公开路线图映射

依据 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) §5 确立的 `EB-3` 阶段切线原则，原始 45 项工程条目按依赖拓扑划分为三组历史收口批次，并统一映射至现行公开路线图 [`ROADMAP.md`](../../ROADMAP.md) 的对应版本轨道：

| 历史批次（原 `EB-3` 层级） | 涵盖条目编号 | 历史收口范围摘要 | 现行权威前瞻轨道 |
| :--- | :--- | :--- | :--- |
| **批次 I（Tier 1 · 垂直脊柱）** | `#1–#7`, `#10–#11`, `#22`（10 项） | 单主干物理拆解、旧解析器与旧壳清理、P-1 22 词前端贯通、独立 Wall 2 核验器、Lean 4 模块对齐与静态门禁建立（细项清单见 [`V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md)） | [`ROADMAP.md`](../../ROADMAP.md) · `v0.1.0` |
| **批次 II（Tier 2 · 生产核心）** | `#8–#9`, `#12–#21`, `#23–#29`, `#32–#33`, `#36–#45`（31 项） | Zone A/B/C 三区隔离、`port`/FFI 防火墙、Perceus 原地复用、持久 WAL、外部 SMT 验签池、增量 LSP、黑盒一致性与 Zone A 核心首批自举 | [`ROADMAP.md`](../../ROADMAP.md) · `v0.2.0` → `v1.0.0` |
| **批次 III（Tier 3 · 全生态拓展）** | `#30–#31`, `#34–#35`（4 项） | PubGrub 依赖求解与离线 Sysroot、VS Code / Tree-sitter / DAP、关系数据库参数化 RLS 下推、签名发布与公开包生态 | [`ROADMAP.md`](../../ROADMAP.md) · `v0.2.0` → `v1.0.0` |

## 2. 全部 45 项历史工程条目精要台账

- **批次 I（10 项，对应 `v0.1.0` 垂直脊柱）**：`#1` `gift-v1-frontend` 物理拆出 `gift-diagrams` 与 `gift-conformance`（按 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)）；`#2` 物理删除 6 个旧重叠前端文件；`#3` 原生词法/CST/降级贯通黄金坩埚样例（详见 [`V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md) T1–T2）；`#4` 根目录 TS 清理与纯 Rust `gift-ops` 接管；`#5` 物理退役 `gift-author-kernel` 旧壳；`#6` `final_paradigm_checker` 接入编译报错流；`#7` `rust0_ast_verifier` 静态封闭约束作为 `giftc build` 闸门；`#10` `Gift14` 对齐 P-1 无冲突 LL(1) 文法与 Lean 4 证明库构建；`#11` `--llm-compact` 诊断流接入；`#22` 独立 3 依赖 `gift-verifier` 二进制与构建卫生门禁。
- **批次 II（31 项，历史 Tier 2 生产核心条目）**：`#8` Perceus `rc==1` MIR 原地复用与区间索引擦除；`#9` `< 16 KiB` Wasm UI 端到端闭环；`#12` `giftc migrate` HoTT 无损迁移；`#13` `gift.toml` 跨包别名与 4 级可见性；`#14` `gift.lock` 能力预算沙箱；`#15` `docs/spec/ref/` 编译期强断言单源驱动；`#16` `std.*` 30 模块运行时实现；`#17` 真实磁盘 `fsync` WAL `PersistedCps` 断电重放；`#18` 生产二进制内嵌 `GSP2` 与 `SIGTERM` 排空；`#19` 多语言跨进程 FFI 实跑；`#20` 100K-LOC 增量 LSP `< 50ms` 压测；`#21` 全量测试集与 `live_rustc` 差分验证；`#23` 24 张 SVG 投影编译器自身 11-Crate 架构；`#24–#25` 历史流水账与非 ASCII 路径卫生收口（已在 `ADR-069` 完成主体清理）；`#26` 外部 `cvc5`/`Z3` 进程池 + Alethe → `GFC1 v2`；`#27` 3-Way DDC（LLVM/Cranelift/`gift-vm`）+ `--remap-path-prefix`；`#28` `zeroize` 汇编防 DSE + `dudect` 常量时间实测；`#29` 完整 `GFPLG1` 16B 寄存器 ISA 与气隙 `comptime`；`#32` 真实 `*.dst.gift` 故障注入与 `ddmin_dst` 缩例；`#33` ARM Cortex-M / RISC-V `#![no_std]` 交叉编译与 ELF `.stack_sizes` 实测；`#36` `GFTREC01` 生产黑匣子录制与 `giftc replay`；`#37` 编译器自身防 DoS（深度/展开/内存上限）；`#38` ARM64 / Windows MSVC / Linux musl 跨平台 CI 矩阵；`#39` Tokio（Zone B）/ Embassy（Zone A）结构化并发执行器；`#40` `PersistedCps<S>` 扁平状态机代码生成；`#41` Zone C FFI `catch_unwind` + `Untrusted<T>` 自动包装代码生成；`#42` GDPR `GFENV1` 信封加密粉碎与 KMS/HSM 适配；`#43` `.gift_cache/` 跨进程磁盘增量与证明缓存；`#44` `cargo-fuzz`/`libFuzzer` 语料库；`#45` 编译器无关黑盒语言一致性套与 72h DST 浸泡。
- **批次 III（4 项，历史 Tier 3 生态拓展条目）**：`#30` PubGrub 依赖求解器 + 离线 `.rlib` Sysroot；`#31` VS Code 扩展 + Tree-sitter + DAP 调试；`#34` 真实 Postgres/SQLite `RelPlan` 参数化 SQL 下推与强制 RLS；`#35` `cargo-dist` + Sigstore Cosign 签名发布与浏览器 Wasm Playground。

## 3. Anti-NIH 生态驱动边界与三层隔离约束

**核心不变量**：不在编译器或标准库内重复实现成熟外部基础设施协议栈。Gift 业务代码仅通过 `port` 声明抽象能力（测试期以 `bind` 替换 `SimDb`/`SimNet`），生产期在 **Zone C** 极薄封装成熟 Rust 生态依赖：

| 基础设施域 | Zone C 成熟依赖选型 | 编译器自动注入的三层边界护盾 |
| :--- | :--- | :--- |
| **关系与分析数据库** | `sqlx`（Postgres / MySQL / SQLite）、ClickHouse / DuckDB | ① `catch_unwind` Panic 防火墙（外部驱动异常不波及 Zone A/B） |
| **网络与 RPC** | `reqwest`、`axum`、`tonic`（gRPC）、WebSocket | ② `Untrusted<T>` 污点包装（外部字节须经校验后方可进入核心） |
| **消息、缓存与云服务** | `rdkafka`、`async-nats`、`fred`（Redis）、S3 / KMS / OTel / MCP | ③ `within` 超时 + 4 态恢复格（断连收敛至 `Retryable`/`FatalUnknown`） |
