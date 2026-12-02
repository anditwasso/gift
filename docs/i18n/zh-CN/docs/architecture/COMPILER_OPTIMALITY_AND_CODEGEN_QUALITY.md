> **语言**: [English](../../../../architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) | **简体中文**

# Gift 编译器渐近复杂度、零开销代码生成质量与 4 层生态轮子隔离规范（`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY`）

This page documents performance targets, the 4-tier wheel quarantine boundary, and their evidence across the 3-binary toolchain (`giftc`, `gift-verifier`, `gift-ops`). Use [the compiler paths](README.md) for current call sites, [the 10-industry domain atlas](../domains/README.md) for cross-domain primitive reuse (`+0` global keywords), [the security reference](../reference/SECURITY_AND_THREAT_MODEL.md) for the 6-layer runtime stack, and [the benchmark procedure](../../BENCHMARKS.md) for target measurements.

## 1. 编译器全阶段渐近时间与空间复杂度合约

下表记录设计中的阶段复杂度目标。适用条件取决于各算子和输入范围。跨平台确定性由可观测结果验证。

| 编译阶段 | 实装 Crate | 时间上界 | 空间上界 | 核心机制与退化防线 |
| :--- | :--- | :---: | :---: | :--- |
| **词法扫描与 LL(1) CST 解析** | [`crates/gift-syntax`](../../../../../crates/gift-syntax/) | $O(N)$ | $O(N)$ | DFA 确定性单遍扫描 + 无回溯 $k=1$ LL(1) / Pratt 解析器 + 错误同步边界；禁止正则回溯爆炸。 |
| **类型 / MVS-2A / 效应检查** | `gift-typeck`, `gift-mem`, `gift-effect` | $O(N \log N)$ | $O(N)$ | 双向 HM 合一（路径压缩并查集）+ `BTreeMap` 符号表（$O(\log N)$）+ 稀疏工作表借用活性检查；静态拒绝多态递归（`HB-04`）。 |
| **Maranget 决策矩阵编译** | `gift-typeck` / `gift-ir` | $O(M \cdot K)$ | $O(M \cdot K)$ | 按必要性列特化构建 DAG 共享决策树，编译期同步完成穷尽性与死分支判定。 |
| **中端 IR 优化管线** | [`crates/gift-ir`](../../../../../crates/gift-ir/) (`unified_kernel`, `opt`) | $O(N \log N)$ | $O(N)$ | IPO L1i 内联、SCCP/GVN/LICM、燃料受限 `egg`/E-Graph 等式饱和、Click GCM、Polyhedral/SLP 与 Pettis-Hansen 块布局；格高度与燃料严格有界。 |
| **寄存器分配与多目标发射** | [`crates/gift-codegen`](../../../../../crates/gift-codegen/) | $O(N \log N)$ | $O(N)$ | LexBFS-PEO 弦图 / George–Appel IRC 着色、Linear-Scan、Direct-IR 直出（7 目标）、Cranelift ELF 与 Rust-0（9 遍）发射。 |
| **独立 Wall 2 `GFC3-v1` 复验（`T2`）** | `gift-tcb-core`, `tcb/*`, `bin/gift-verifier` | $O(\lvert P \rvert + \lvert \pi \rvert)$ | $O(\lvert P \rvert + \lvert \pi \rvert)$ | 对已给定证明 DAG 做线性确定性核验；复杂证明搜索留于 Wall 1 / 外部求解器，绝不阻塞 Wall 2（[TRUST_BOUNDARY.md](../../TRUST_BOUNDARY.md)）。 |

### 1.1 超大规模增量扩展契约（10 – 100M LOC Boundary）

这些机制是大规模增量场景的设计目标。实际延迟和内存需要绑定机器、语料、工作集和冷/热条件的测量。 [历史性能义务](../../OPEN_GAPS.md#historical-obligation-routing)
1. **$O(\text{active\_working\_set})$ LRU CST 内存工作集**：未打开或非活跃模块允许释放绿树正文，仅保留轻量三层 `GFI2`（`GFI2-GUA` / `GFI2-PRIV` / `GFI2-SRC`）内容寻址指纹。
2. **$O(\lvert F \rvert)$ 假定-保证（Assume-Guarantee）组合验证目标**：为导出单元记录局部假设、保证与证据；只在相关消费者实际使用的接口、效应和证明契约均未变化时早停。比较增量结果与同一修订的全量结果，并记录受影响闭包及最坏工作量。
3. **Zone A 确定性树归约并行**：固定分块和合并次序。只有在算术和失败语义允许重关联或重排时，才采用相应的并行计划。对浮点舍入、溢出、提前失败和别名写入保留各自条件。跨线程比较实际结果与声明的串行参考结果。
4. **静态性能反模式**：用随输入增长的工作负载暴露循环内无界分配、跨模块 `N+1` 查询与隐式二次复杂度。验证复杂度结论时记录输入大小、工作集、缓存状态和实际覆盖的执行路径。

## 2. Rust-0 发射与统一 `T0`–`T3` 证明证据边界

The [Rust-0 evidence boundary](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) owns the implemented emitter scope (`T2` static audit and differential checks). [The Gift65 model](../../../../../proofs/lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean) gives a `T1` abstract model comparison. Hardware timing and `T3` certified target parity require measurements and mechanical extraction against the configured build and workload.

## 3. 4 层生态轮子隔离边界与 Zone C 21/21 弹射矩阵

> **Critical Distinction (`v0.2.0`)**: 必须严格区分以下四层隔离面——
> 1. **Tier 0（Wall 2 TCB）**：严格 `0` 外部依赖、`#![no_std]` 库、`#![forbid(unsafe_code)]`、`0` 内联 `src/` 测试（[信任边界](../../TRUST_BOUNDARY.md)）。
> 2. **Tier 1 / Tier 2（Wall 1 编译器与工具链）**：Direct-IR 无外部依赖引导通道（Tier 1）与默认启用的工业级编译/LSP/Ops 轮子（Tier 2），依赖闭包见[工具链配置](../reference/TOOLCHAIN.md)。
> 3. **Tier 3（弹射目标工程的 Zone C 生态，`giftc eject` 效应裁剪轮子注入）**：[`crates/gift-codegen/src/sota_wheels_synth.rs`](../../../../../crates/gift-codegen/src/sota_wheels_synth.rs) 在生成用户的三区 Rust 工作区 `host_runtime/Cargo.toml` 时，按源码实际使用到的效应类别从下表 `21/21` 矩阵按需裁剪注入外部轮子（绝不会泄露到 `core_domain` Zone A 或 Gift 的 Wall 2 TCB）。

### 3.1 `sota_wheels_synth.rs` 21/21 弹射目标 Zone C 生态轮子矩阵

下表与 `crates/gift-codegen/src/sota_wheels_synth.rs::SOTA_WHEELS_REGISTRY` 一一对应（Tier 2/3 仅用于生成的目标工程按效应裁剪合成）：

| # | 生态 Crate 与锁定版本 | 功能域 | 弹射层级 | 触发效应类别 / 工程职责 |
| :-: | :--- | :--- | :---: | :--- |
| 1 | `logos = "0.14"` | 词法前端 | Tier 2 Tooling | `CompilerFrontend`：确定性 DFA 词法扫描引擎。 |
| 2 | `rowan = "0.15"` | 语法树前端 | Tier 2 Tooling | `CompilerFrontend`：不可变红绿无损 CST。 |
| 3 | `salsa = "0.18"` | 增量计算 | Tier 2 Tooling | `CompilerFrontend`, `Lsp`：按需增量查询与早停缓存。 |
| 4 | `lsp-server = "0.7"` | 语言服务器 | Tier 2 Tooling | `Lsp`：JSON-RPC 2.0 stdio 传输骨架。 |
| 5 | `lsp-types = "0.97"` | 语言服务器 | Tier 2 Tooling | `Lsp`：LSP 3.17 协议类型定义。 |
| 6 | `miette = "7"` | 编译诊断 | Tier 2 Tooling | `Cli`：多跨度终端诊断渲染。 |
| 7 | `clap = "4"` | 命令行解析 | Tier 2 Tooling | `Cli`：结构化 CLI 参数与帮助生成。 |
| 8 | `toml = "0.8"` | 清单解析 | Tier 2 Tooling | `Pkg`, `Config`：配置与锁文件确定性解析。 |
| 9 | `pubgrub = "0.2"` | 依赖求解 | Tier 2 Tooling | `Pkg`：CDCL 冲突驱动版本求解。 |
| 10 | `blake3 = "1.5"` | 内容寻址哈希 | Tier 1 Bridge | `Crypto`, `Hash`, `Audit`：快速确定性摘要。 |
| 11 | `subtle = "2.6"` | 侧信道防护 | Tier 1 Bridge | `Crypto`, `Secret`, `Auth`：恒定时间比较原语。 |
| 12 | `ciborium = "0.2"` | 规范线编码 | Tier 3 Zone C | `Codec`, `Wire`, `Events`：有界 CBOR 编解码。 |
| 13 | `rust_decimal = "1.36"` | 金融定点十进制 | Tier 3 Zone C | `Ledger`, `Money`, `Decimal`：十进制财务互操作。 |
| 14 | `jiff = "0.1"` | 时区与日历 | Tier 3 Zone C | `Clock`, `Time`, `Cron`：内嵌 TZDB 日历计算。 |
| 15 | `tokio = "1"` | Zone C 异步运行时 | Tier 3 Zone C | `Async`, `Net`, `Http`, `Grpc`, `Db`, `Io`：受效应裁剪异步执行，禁入 Zone A。 |
| 16 | `reqwest = "0.12"` | Zone C HTTP 传输 | Tier 3 Zone C | `Http`, `Net`, `Ai`：纯 `rustls-tls`、`json` 传输客户端。 |
| 17 | `tonic = "0.12"` | Zone C gRPC 传输 | Tier 3 Zone C | `Grpc`：HTTP/2 gRPC 宿主适配器。 |
| 18 | `sqlx = "0.8"` | Zone C 关系存储 | Tier 3 Zone C | `Db`, `Sql`, `Storage`：`postgres` 异步参数化查询。 |
| 19 | `rustls = "0.23"` | Zone C TLS 安全 | Tier 3 Zone C | `Tls`, `Http`, `Net`：纯 Rust TLS 1.2/1.3 协议栈。 |
| 20 | `jsonwebtoken = "9"` | Zone C 令牌校验 | Tier 3 Zone C | `Auth`, `Jwt`：标准 JWT 校验与声明解包。 |
| 21 | `proptest = "1.5"` | 属性与收缩测试 | Dev / Test | `Test`：测试用结构化用例收缩，禁入生产依赖。 |

*(注：外加 `COMPILER_BACKEND_WHEELS` 5 项 Cranelift 轮子门控于 `CompilerBackend` 类别，详见 `sota_wheels_synth.rs` 与 [CLI_REFERENCE.md](../reference/CLI_REFERENCE.md)。)*

### 3.2 Zone C 宿主边界与 6 层运行时纵深防御契约

所有落位于 Zone C 的宿主/FFI/外部轮子适配器 **MUST** 接入 6 层无环运行时栈（[`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md)）并满足以下四条防线：
1. **单向双污点格净化（`Untrusted<T>` -> `Clean`；`CryptoSecret` 独立于 `PrivacyPhi`）**：Zone A 严禁直连 FFI；Zone B 仅经显式 `port` 发起调用，外部返回值强制包裹 `Untrusted<T>`，经范围/Schema/签名校验后方可降级入核。
2. **L0 `gift-ffi-bridge` Panic 防火墙与 `Secret<T>` 脱敏**：外部调用统一经 `catch_unwind` + 粘滞中毒锁折叠为 24B `Outcome4::HALT`；**严禁**将可能携带 `Secret<T>` 上下文的动态 panic 文本透传至状态机或日志。
3. **L2 正交 13-bit 能力与有界预算契约**：每次宿主越界调用必须绑定 `CapabilityPolicy`（拆分 `FsRead`/`FsWrite`、`NetLoopback`/`NetEgress`、`ClockMono`/`ClockWall`、`Env`/`Process`）与 `S2 BudgetEntryV1`，超时/耗尽直接映射为 `Outcome4::CANCEL` 或 `HALT`。
4. **只追加 SHA-256 审计链与 `GFTREC01` 取证**：所有 FFI 故障与策略拦截均写入不可擦除的哈希链审计日志，支撑确定性回放与安全审计。
