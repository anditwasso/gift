# Gift 语言与工具链 45 项深度工程收口路线图与生态驱动边界

> **文档路径**：`docs/governance/ENGINEERING_ROADMAP_45_CLOSURE.md`
> **遵循标准**：ISO/IEC/IEEE 42010:2022 · 对应主架构见 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md) 与 [`ARCHITECTURE_RUNBOOK.md`](../guides/ARCHITECTURE_RUNBOOK.md)

## 1. 三级发布门禁总览（`#1` – `#45`）

| 发布层级 | 定位 | 涵盖条目 | 核心退出门禁 |
| :--- | :--- | :--- | :--- |
| **Tier 1 · v1.0 生存底线** | 拆巨石、清旧债、通自举、立极小 TCB | `#1–#7`, `#10–#11`, `#22`（10 项） | `gift-v1-frontend` 物理三拆、删 6 旧解析器、退役 `gift-author-kernel`、v2.4 原生编通 3 自举 Crucible、独立 3 依赖 `gift-verifier`、真机 Lean 4.36.0 `lake build` 0 `sorry`、纯 Rust `gift-ops` 与 TS 零依赖 |
| **Tier 2 · v1.1 生产红线** | 补齐内存、持久 WAL、外部 SMT、安全与黑盒一致性 | `#8–#9`, `#12–#21`, `#23–#29`, `#32–#33`, `#36–#45`（31 项） | Perceus MIR 原地复用、HoTT 透镜 `giftc migrate`、`gift.toml`/`gift.lock` 沙箱、`std.*` 30 模块、真实磁盘 WAL `PersistedCps`、`cvc5`/`Z3` Alethe 验签池、3-Way DDC + `--remap-path-prefix`、`zeroize`/`dudect`、完整 `GFPLG1` ISA、`GFTREC01` 黑盒回放、抗 DoS、ARM64/MSVC/musl CI、Tokio/Embassy、Zone C `catch_unwind` 代码生成、`GFENV1` 加密粉碎、`.gift_cache/`、`cargo-fuzz` 语料库、编译器无关黑盒一致性套、72h DST 浸泡 |
| **Tier 3 · v1.2 生态拓展线** | 降低企业采用门槛与生态体验 | `#30–#31`, `#34–#35`（4 项） | PubGrub + `.rlib` Sysroot、VS Code / Tree-sitter / DAP、真实 Postgres/SQLite `RelPlan` RLS 下推、`cargo-dist`/Cosign 签名发布与浏览器 Wasm Playground |

## 2. 全部 45 项工程条目精要台账

- **Tier 1（v1.0 生存底线）**：`#1` `gift-v1-frontend` 物理拆出 `gift-diagrams` 与 `gift-conformance`（按 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)）；`#2` 物理删除 6 个旧重叠前端文件；`#3` v2.4 原生词法/CST/降级贯通 3 份自举 Crucible；`#4` 根目录 TS 清理与纯 Rust `gift-ops` 接管；`#5` 物理退役 `gift-author-kernel` 旧壳；`#6` `final_paradigm_checker` 真接入编译报错流；`#7` `rust0_ast_verifier` 静态封闭约束为 `giftc build` 强制闸门；`#10` `Gift14` 对齐 44 产生式与全量 Lean 4.36.0 `lake build`；`#11` 真 `--llm-compact` 诊断流接入；`#22` 独立 3 依赖 `gift-verifier` 二进制与构建卫生门禁。
- **Tier 2（v1.1 生产红线）**：`#8` Perceus `rc==1` MIR 原地复用与区间索引擦除；`#9` `< 16 KiB` Wasm UI 端到端闭环；`#12` `giftc migrate` HoTT 无损迁移；`#13` `gift.toml` 跨包别名与 4 级可见性；`#14` `gift.lock` 能力预算沙箱；`#15` `docs/spec/ref/` 编译期强断言单源驱动；`#16` `std.*` 30 模块运行时实现；`#17` 真实磁盘 `fsync` WAL `PersistedCps` 断电重放；`#18` 生产二进制内嵌 `GSP2` 与 `SIGTERM` 排空；`#19` 多语言跨进程 FFI 实跑；`#20` 100K-LOC 增量 LSP `< 50ms` 压测；`#21` 全量 1,284+ 测试与 `live_rustc` 差分全绿；`#23` 24 张 SVG 投影编译器自身 11-Crate 架构；`#24–#25` 历史流水账与非 ASCII 路径卫生收口（已在 `ADR-069` 完成主体清理）；`#26` 外部 `cvc5`/`Z3` 进程池 + Alethe → `GFC1 v2`；`#27` 3-Way DDC（LLVM/Cranelift/`gift-vm`）+ `--remap-path-prefix`；`#28` `zeroize` 汇编防 DSE + `dudect` 常量时间实测；`#29` 完整 `GFPLG1` 16B 寄存器 ISA 与气隙 `comptime`；`#32` 真实 `*.dst.gift` 故障注入与 `ddmin_dst` 缩例；`#33` ARM Cortex-M / RISC-V `#![no_std]` 交叉编译与 ELF `.stack_sizes` 实测；`#36` `GFTREC01` 生产黑匣子录制与 `giftc replay`；`#37` 编译器自身防 DoS（深度/展开/内存上限）；`#38` AR单主干基线 / Windows MSVC / Linux musl 跨平台 CI 矩阵；`#39` Tokio（Zone B）/ Embassy（Zone A）结构化并发执行器；`#40` `PersistedCps<S>` 扁平状态机代码生成；`#41` Zone C FFI `catch_unwind` + `Untrusted<T>` 自动包装代码生成；`#42` GDPR `GFENV1` 信封加密粉碎与 KMS/HSM 适配；`#43` `.gift_cache/` 跨进程磁盘增量与证明缓存；`#44` `cargo-fuzz`/`libFuzzer` 语料库；`#45` 编译器无关黑盒语言一致性套与 72h DST 浸泡。
- **Tier 3（v1.2 生态拓展线）**：`#30` PubGrub 依赖求解器 + 离线 `.rlib` Sysroot；`#31` VS Code 扩展 + Tree-sitter + DAP 调试；`#34` 真实 Postgres/SQLite `RelPlan` 参数化 SQL 下推与强制 RLS；`#35` `cargo-dist` + Sigstore Cosign 签名发布与浏览器 Wasm Playground。

## 3. Anti-NIH 商业生态驱动边界与三层自动防火墙

**核心强制不变量**：严禁从零重造外部基础设施协议栈。Gift 业务代码仅通过 `port` 声明抽象能力（测试期 `bind` 替换 `SimDb`/`SimNet`），生产期在 **Zone C** 极薄封装成熟 Rust 生态轮子：

| 基础设施域 | Zone C 成熟轮子选型 | 编译器自动注入的三层边界护盾 |
| :--- | :--- | :--- |
| **关系与分析数据库** | `sqlx`（Postgres / MySQL / SQLite）、ClickHouse / DuckDB | ① `catch_unwind` Panic 防火墙（外部驱动崩不拖垮 Zone A/B） |
| **网络与 RPC** | `reqwest`、`axum`、`tonic`（gRPC）、WebSocket | ② `Untrusted<T>` 污点包装（外部字节须验证后方可进入核心） |
| **消息、缓存与云服务** | `rdkafka`、`async-nats`、`fred`（Redis）、S3 / KMS / OTel / MCP | ③ `within` 超时 + 4 态恢复格（断连收敛至 `Retryable`/`FatalUnknown`） |
