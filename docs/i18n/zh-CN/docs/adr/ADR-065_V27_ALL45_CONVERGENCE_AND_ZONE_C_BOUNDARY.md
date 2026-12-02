> **语言**: [English](../../../../adr/ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) | **简体中文**

---
id: ADR-065
title: "Gift v2.7 全量 45 项收敛、Rust-0 六机制吸收、Zone C 防火墙边界、独立 Wall 2 验证器、SPEC-M6 四生命线与纯 Rust gift-ops 控制面"
status: accepted
generation: "Gen 6"
date: 2026-11-26
version: "v2.7"
authors:
  - "Gift Language & Architecture Decision Record Lead"
supersedes:
  - "Legacy Dual-Frontend Grammar & TS SEC Control Plane"
related:
  - ADR-063
  - ADR-064
  - ADR-066
  - ADR-068
  - ADR-070
  - ADR-072
  - ADR-074
  - SPEC-M6
  - Gift14_Complete44LL1Grammar
  - Gift57_PerceusAndZoneCSoundness
---

# ADR-065：Gift v2.7 全量 45 项收敛与 Zone C 防火墙边界锁定

- **状态**：`已采纳（Gen 6 架构收敛基线；v1.0 统一表层语法与 Outcome4 格由 ADR-072 / ADR-074 正式承接）`
- **日期**：2026-11-26（2026-11-27 对齐 11-Crate 基线、零 `@` 词法表面与 `ADR-072`/`ADR-074` 谱系）
- **后续承接**：统一 v1.0 极简正交表层（`16+4+2=22` 词）、单一 `Outcome4<T, E>` 恢复格与 16 格封闭证明收敛见 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)

## 1. 背景与决策动因（Context）

在 Gift 从 v2.4 迈向 v2.7 的全仓收敛阶段，代码库与规范体系面临六类结构性张力：

1. **前端语法与双轨冗余**：历史上单体 `crates/gift-v1-frontend/` 混杂编译器核心、图表投影、组合 Fuzzer 与历史双轨前端文件，且早期旧版 `crates/gift-author-kernel/` 曾并存于工作区（后已按 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 物理退役），导致受限容器下链接峰值内存高与认知漂移。
2. **表面极简与底层高性能的张力**：Gift v2.4+ 曾冻结表面语法为 `14` 个全局关键字（后续已由 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 收敛至 `16+4+2=22` 词）、单一 `{ ... }` 块模式、无生命周期 `'a`、无 `async/await` 染色、无 `unsafe`、无可变接收者方法；但运行时仍需实现零堆分配 `core_m0`、原地复用、结构化并发与目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`）。
3. **外部原生生态互操作与零污染矛盾**：业务系统不可避免地需要调用 Rust crate、C/Zig FFI、内联汇编或 CUDA 核（Zone C），但外部代码的 Panic、未校验载荷或 `Secret<T>` 泄漏绝不能污染 `core_m0`（Zone A）与 `dist_m2`（Zone B）。
4. **验证信任根（TCB）膨胀风险**：若 Wall 2 验证器与主编译器共享重型依赖（`serde`/`tokio`/`clap`/`anyhow`）或在同进程执行，编译器缺陷可能同时绕过自检。
5. **前后端契约漂移与过度造轮子风险**：客户端需要同源校验、乐观并发防重提与增量状态投影，但 Gift 不应重造 CSS、DOM 或视图框架。
6. **双语言控制面运维割裂**：遗留 TypeScript 控制面导致工具链依赖 Node/TS 运行时，难以提供纯 Rust 原子发布、Git worktree 隔离结算、5 阶段优雅排空与 GDPR 防复活 PITR。

本 ADR 正式锁定 Gift v2.7 全量 45 项（`#1`–`#45`）的架构收敛约束，作为领域集成验收（统一收归 `crates/gift-cli/tests/integration/`）与长期演进的权威决策记录之一；其中 v1.0 统一表层语法、`Outcome4<T, E>` 恢复格唯一归属与 16 格证明闭环由 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 正式承接收口。

## 2. 决策一：v2.7 全量 45 项收敛与 11-Crate 无环 DAG 架构（#1–#45）

Gift v2.7 通过 13 个并行工作流与 4 个集成包完成 `#1`–`#45` 全量收敛：

### 2.1 前端语法与形式化对齐（#1–#18）

- **历史 14 个冻结全局关键字（#3, #10，已由 `ADR-072` 收敛至 `22` 词）**：历史基线为 `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `port`, `bind`, `unit`, `decide`, `true`, `false` 辅以 `3` 个上下文关键字（`by`, `within`, `round`）与 `2` 个循环域关键字（`break`, `continue`）；现行统一 v1.0 极简正交表层已由 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 正式收敛至 `16+4+2=22` 词。
- **真 LL(1) 单一主干与单一 `{ ... }` 块（#6, #11, #12）**：严格单 Token 前瞻（零回溯、零 `peek2()`），`<= 44` 条 CST 产生式，与 [`Gift14_Complete44LL1Grammar.lean`](../../../../../proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean)（Lean 4 Core 零 `sorry`/`admit`/自定义 `axiom`/`native_decide`）完全对齐；词法层硬拒绝 `?.` 与 `@` 属性前缀（`N-04` 零 `@` 语法表面，模式标注、标签与校验契约一律由零 `@` 模式元数据与清单承载）；`FE-04` 明确区分通配符 `_` 与模块私有标识符 `_helper`（降级为 `pub(crate)`）。
- **范式与诊断统一（#13–#16）**：零可变接收者方法、MVS-2A 槽位跃迁（`<-`/`+=`/`-=`）、Maranget 模式矩阵完备性、有界 `for` 终止性与 `check ... else { Never }` 发散性；统一 8 前缀错误码（`E-SYN`/`E-TYP`/`E-PAR`/`E-EFF`/`E-REC`/`E-INV`/`E-SEC`/`E-VER`）、MARCO MUS 最小冲突核与 `--llm-compact` 低 Token 输出。
- **Lean 4 机械化与多目标导出（#24–#26）**：全量 Lean `4.36.0` 零 `sorry` 模块（实测模块数与定理统计见 [`SSOT_METRICS_SNAPSHOT.md`](../archive/README.md#v01-corpus-disposition)，含 `Gift57_PerceusAndZoneCSoundness.lean`）及生产级 HIR -> Lean 4 / Quint (TLA+) 导出器。

### 2.2 11-Crate 现役工作区拓扑与历史兼容核退役（对齐 `Cargo.toml` 与 `ADR-070`）

工作区严格收敛为根目录 [`Cargo.toml`](../../../../../Cargo.toml) 与 [`00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition)（`N-10`）锁定的 **11 个现役纯 Rust 2024 Crate** 无环 DAG（早期规划草案中的独立 `gift-diagrams`/`gift-conformance` Crate 未落地为独立工作区成员，图表投影与一致性测试模块分别以领域子目录收归于 `crates/gift-v1-frontend/src/` 与 `crates/gift-cli/tests/integration/`）：

- **Tier 0–1（基础数值、编解码、安全、核验、虚拟机、账本、Wasm 与控制面）**：`gift-numerics`、`gift-codec`、`gift-security`、`gift-verifier`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`、`gift-client-wasm`、`gift-ops`（共 9 个 Crate）。
- **Tier 2（编译前端与内部分域子模块）**：`gift-v1-frontend`（按领域子目录隔离编译器前端、分析、代码生成与测试辅助）。
- **Tier 3（命令行入口与领域集成测试）**：`gift-cli`（单一二进制入口与 `crates/gift-cli/tests/integration/` 领域集成套件）。
- **历史兼容核退役**：旧版 `crates/gift-author-kernel/` 已在确认零活跃跨 Crate 消费者且全部有效不变量被吸收后，依据 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 完成物理退役；双轨前端文件清理路线由 [`ADR-068`](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) P1–P3 治理。
- **低内存确定性构建**：通过 `.cargo/config.toml` 与 `Cargo.toml` Profile 锁定 `jobs = 1`、关闭默认 DWARF 调试信息与确定性链接参数。

### 2.3 工具链治理、数据语义与 Wire 协议闭环（#35–#45）

- **SSOT 与迁移工具（#35–#38）**：`ssot_sync.rs` 与 `scripts/check_ssot.py` 执行硬失败门禁（Rust 源码 `@spec(...)` 追溯 100%、文档 0 死链、Lean 全量模块 0-`sorry`（口径见 [`SSOT_METRICS_SNAPSHOT.md`](../archive/README.md#v01-corpus-disposition)）、`docs/spec/ref/` 4 件套 + `.sync_lock.json` 与 `<= 800` Token `llms.txt`）；`migrate_v24.rs` 无损迁移 v2.3 -> v2.4；`fmt_and_doctor.rs` 提供 100 列 / 2 空格零配置格式化（侧车 `TriviaMap`）与 `giftc doctor`。
- **双时态、零 `@` 模式演化与 CALM（#39–#41）**：追加式双时态账本 + Belnap FOUR 四值逻辑 + Chisholm 义务追踪；采用**零 `@` 双向模式透镜元数据**（schema lens metadata，通过 `gift.toml` 与 `GFI1` 模式清单声明字段映射、线缆标签与校验契约，不在 Gift 源码表层引入任何 `@` 语法记号）保障 N-1/N+1 混合集群无损往返与非阻塞 PostgreSQL DDL；CALM 单调性静态分析自动插入最小 Epoch Seal 屏障。
- **Wire 协议与端到端门禁（#42–#45）**：零 `unsafe` 字节级编解码器覆盖 `GFC1 v2`、`GFI1 v2`、`GFTSPAN2`、`GSP2`、`GFCBOR1`（含 5 重防 DoS 硬限）及 22 域密码学域分离注册表（11 项 Wall 2 SHA-256 + 11 项非 TCB BLAKE3）；领域集成测试套件（`crates/gift-cli/tests/integration/`）与 `scripts/verify_all.sh` 构成全链路发布闸口。

## 3. 决策二：Rust-0 吸收 6 大核心机制（Six-Mechanism Absorption）

为了保持 Gift 表面语法的极简性与纯值语义，同时获得系统级零开销性能与静态可验证性，编译器在 HIR -> Rust-0 降级层吸收以下 6 大机制，严禁将其复杂性泄露至 Gift 表面语法：

| 序号 | Rust-0 吸收机制 | 核心实现模块 | 表面层隐匿能力 | 确定性与安全保证 |
| :---: | :--- | :--- | :--- | :--- |
| 1 | MVS-2A 值语义 + Perceus `refcount == 1` 原地复用 | `perceus_reuse_lower.rs`, `Gift57_PerceusAndZoneCSoundness.lean` | 用户仅写纯值跃迁 `<-` / `+=` / `-=`，零可变借用标注 | 静态唯一路径走 `StaticInPlace`（0 克隆、0 RC）；RC 共享路径 `rc == 1` 原地复用否则 CoW；Lean 4 已证观测等价且 0 堆分配 |
| 2 | 零堆分配确定性集合 + 双缓冲 `step()` ABI | `det_collections.rs` | 用户直接使用 `[k: v]` / `Set([...])` | `no_std` SoA 布局 `DetIndexMap`/`DetIndexSet`，FNV-1a+SplitMix64 确定性哈希（禁用 `HashMap`/`RandomState`），最坏固定 N 步探测，`&State` / `&mut StepScratch` 零堆分配 |
| 3 | 无生命周期零拷贝视图 `SliceRef<T>` + `ContiguousArena` | `slice_ref.rs` | 顶层类型系统零 `'a` 生命周期参数 | 16 字节 `'static + Copy` 句柄 `{ arena_id, generation, offset, len }`，O(1) 子切片、防跨 Arena 误用与防悬垂代数校验 |
| 4 | 无染色直线 CPS 降级 + 三端等价桥接 | `cps_async_bridge.rs` | 用户写直线代码与 `within`，零 `async/await` 函数染色 | `StraightLineExpr` 降级为显式 `PersistedCps` 状态机，纯数据 `HostCall`/`HostReply` 接缝，Tokio / Embassy `no_std` / DST 三端位等价，确定性 `GSP2` 检查点与败者排空 |
| 5 | 4 态结果格 `Outcome4<T, E>` + 5 级幂等格 + R1–R8 恢复代数与 6×6 矩阵 | `recovery_algebra.rs` | 声明式 `within` / `check` / 恢复策略 | `Outcome4<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`，其与表层四态语义的统一收口见 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)/[`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)）与 `L0..L4` 静态组合；仅可重试态允许重试/降级，取消与未知停机态绝对穿透；6×6 矩阵编译期阻断 `!CPS` 内嵌套 CPS（`E-EFF-CPS-IN-NONCPS`）与非幂等重试（`E-REC-RETRY-NON-IDEMPOTENT`） |
| 6 | 确定性零 `unsafe` / 零 Panic / 目标派生静态栈界 `core_m0` 后端 | `rust0_ast_verifier.rs` | 用户无需关心底层栈帧与算术溢出陷阱 | 禁止 `unsafe`、显式生命周期、`dyn`、非白名单宏、`unwrap`/`expect` 与裸索引；仅允许 `checked_*`、`.get()` 与 `{matches!, cfg!, stringify!}`；静态传递调用图栈深严格满足目标派生栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`） |

## 4. 决策三：Zone C 防火墙边界（Zone C Firewall Boundary）

Zone C 囊括全部非形式化外部原生执行后端：`NativeBackendKind::{RustCrate, CFfi, ZigFfi, InlineAsm, CudaKernel}`。为防止外部缺陷破坏 Zone A（`core_m0`）与 Zone B（`dist_m2`）的数学不变量，本 ADR 强制锁定四重防火墙边界（`crates/gift-security/src/zone_c_firewall.rs`）：

1. **强制污点隔离（Ingress Taint Sealing）**：Zone C 所有外部返回值必须由编译器自动包裹为 `Untrusted<T>`，禁止直接解包进入 `core_m0` 或 `dist_m2`。唯一合法净化通道为显式调用 `Untrusted::validate(validator) -> Result<Validated<T>, E>`，再通过 `Validated::into_core_m0()` / `into_dist_m2()` 签发 `CoreM0Ingress<T>` / `DistM2Ingress<T>` 类型见证。
2. **Panic 收容与 `Secret<T>` 零泄漏（Panic Containment）**：所有跨 Zone C 边界调用均由 `catch_unwind(AssertUnwindSafe(...))` 收容，并将任意异常载荷映射为封闭、脱敏的 `PanicKind`（`AssertionFailed`, `IndexOutOfBounds`, `ArithmeticOverflow`, `ExplicitPanic`, `ForeignAbort`, `UnknownNonStringPayload`）封装在 `HostPanicErr { adapter_id, op_id, span_id, backend, panic_kind }` 中，彻底剔除动态用户字符串，阻断 `Secret<T>` 借 Panic 消息侧信道外泄。
3. **统一失败代数与确定性预算**：所有边界异常统一收敛至 `HostFailure::{Panic, Timeout, FuelExhausted, TaintRejected, AdapterError}`；`within` 截止时间通过确定性虚拟时钟 `DeadlineBudget` 与燃料预算 `FuelBudget` 执行，避免宿主机时钟抖动导致 DST 分叉。
4. **自动句柄隔离（`QuarantineLedger`）与机械化证明**：发生 Panic、Timeout 或 FuelExhausted 时，防火墙自动记录 `QuarantineEvent` 并回滚/隔离受损外部资源句柄。`Gift57_PerceusAndZoneCSoundness.lean` Part II 已在 Lean 4 内核中无 `sorry` 机械化证明：Zone C 任意故障对 `core_m0` 状态与不变量构成严格零污染（Zero Contamination）。

## 5. 决策四：独立 `{syn, sha2}` 纯 SHA-256 Wall 2 最小可信计算基（`gift-verifier`）

为彻底切断主编译器缺陷对安全验收的共模影响，Wall 2 独立验证器 `crates/gift-verifier`（#7, #22, #23）被锁定为独立进程、极简 TCB 二进制：

1. **二依赖硬红线（纯 SHA-256 TCB）**：`crates/gift-verifier/Cargo.toml` 仅允许以下 2 个直接依赖，严禁引入 `blake3`、`serde`、`serde_json`、`tokio`、`clap`、`anyhow` 或任何主编译器 crate（`BLAKE3` 仅属非 TCB 工具链）：
   - `syn = { version = "2.0", default-features = false, features = ["full", "parsing", "visit"] }`
   - `sha2 = { version = "0.10", default-features = false, features = ["std"] }`
2. **Fail-Closed 构建闸口**：`giftc build` 在生成 `generated_core_m0.rs` 与 `generated_core_m0.gfc1` 后、调用 `rustc --edition 2024` 之前，必须以独立子进程执行 `gift-verifier --rust0 <rs> --cert <gfc1> --gift-src <gift> [--strict]`。若退出码非零，立即删除已落盘的 `.rs` 产物并返回 `E-W2-GATE-DENIED`。
3. **双轨静态与密码学审计**：
   - **Rust-0 AST 审计（`rust0_ast_verifier.rs`）**：三遍扫描（类型收集 → 全量 AST 规则检查 → 逐函数栈帧 + 调用图传递栈深检查），强拦截 `E-W2-UNSAFE`、`E-W2-MACRO`、`E-W2-LIFETIME`、`E-W2-DYN`、`E-W2-HASH-COLL`、`E-W2-ASYNC`、`E-W2-INDEX`、`E-W2-PANIC` 及超目标派生栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`）栈深。
   - **GFC1 v2 凭证审计（`gfc1_cert.rs`）**：常量时间比对尾部域分隔 SHA-256 摘要，校验严格升序无重叠段目录及纯 SHA-256 凭证绑定（非 TCB 工具链侧另行维护 BLAKE3 缓存/索引摘要）；`--strict` 模式下硬拒 `OPCODE_ASSUMED_TRUSTED (0xFF)` 并要求证明链以 `OPCODE_EMPTY_CLAUSE (0x00)` 闭合。

## 6. 决策五：SPEC-M6 客户端边界与 4 条生命线（#9, #27, #28, #29）

SPEC-M6 明确划定 Gift 与前端生态的职责边界：绝不重造 CSS 布局引擎、DOM/Virtual DOM 或替代 React/Vue/Svelte/SwiftUI/Compose。后端确定性状态机与任意客户端视图层之间仅通过锚定于 `GFI1 SchemaWireManifest`（64-bit FNV-1a 指纹 `schema_fp`）的 4 条生命线进行强治理：

1. **生命线 1（#9）— Polyglot SDK 零漂移（`v27_polyglot_sdk_bindgen.rs`）**：从 `SchemaWireManifest` 确定性生成 OpenAPI 3.1 YAML、强类型 TypeScript fetch 客户端与 Wasm Component Model WIT。请求自动携带 `X-Gift-Schema-FP: <16-hex>`（漂移即返回 409 `E-M6-SCHEMA-DRIFT`）；`Secret<T>` 标注 `writeOnly: true` 并从所有 Response DTO 静态剔除；`i64`/`u64`/`ScaledI64` 一律编码为十进制字符串防 IEEE-754 精度丢失。
2. **生命线 2（#27）— `< 16 KiB` 共享 Wasm 同源校验（`crates/gift-client-wasm`）**：`#![cfg_attr(not(test), no_std)]`、零 `alloc`、零外部依赖、`opt-level = "z"` + `lto = "fat"` + `panic = "abort"` + `strip = "symbols"`，确保 `wasm32-unknown-unknown` 发布产物严格 `< 16,384` bytes（超限触发 `E-M6-WASM-BUDGET`），与后端 100% 同源执行字段区间、字节长、ASCII 字母数字、定点边界与 `lhs <= rhs` 跨字段不变量校验。
3. **生命线 3（#28）— `StaleView<E>` 4 态恢复与防重复提交**：严格限定 `{Fresh, Submitting, StaleConflict, Recovered}` 四态，基于 `(schema_fp, entity_id, base_version, command_fp, client_nonce)` 双路 FNV-1a-64 派生 128-bit 确定性 `IdempotencyToken`；同 `command_fp` 重提复用令牌，异 `command_fp` 并发写拒收（`E-M6-INFLIGHT-CONFLICT`），过期冲突未 `recover_with` 禁止盲目提交（`E-M6-MUST-RECOVER`）。
4. **生命线 4（#29）— Pass-5 因果 UI 与 `DbspZSet<T>` 增量投影**：以有限支撑阿贝尔群 `DbspZSet<T>` 实现线性算子、双线性 `join_delta`、`O(|Δ| log |S|)` `distinct_delta` 及互逆积分/微分算子，由 `Pass5CausalUiEngine` 校验 `CausalEpoch { logical_clock, causal_tx_id, schema_fp }`（倒退即拒收 `E-M6-CAUSAL-OUT-OF-ORDER`），向任意宿主框架输出 `O(|Δ|)` 确定性 `UiPatchBatch<V>`。

## 7. 决策六：纯 Rust `gift-ops` 全面替代遗留 TypeScript 控制面（#4, #32–#34）

遗留 TypeScript 控制面在过渡期先经只读隔离，随后已依据 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 从活跃工作树物理退役（完整历史保留于 Git 提交），由纯 Rust 2024、零 `unsafe`（`#![forbid(unsafe_code)]`）的 `crates/gift-ops`（仅依赖 `blake3`、`serde`、`serde_json`、`thiserror`）全面接管 Day-2 控制面：

1. **原子文件系统发布（`atomic_publish.rs`，#32）**：执行“同文件系统唯一临时文件 → `File::sync_all()` → 原子 `fs::rename` → 父目录 `fsync`”原语，拦截绝对路径与 `..` 逃逸，输出按 `BTreeMap` 字典序规范化的 `PUBLISH_MANIFEST.json` 并附带恒定时间校验的 BLAKE3 keyed-MAC 签名。
2. **Git Worktree 隔离结算（`worktree_settle.rs`，#33）**：通过 RAII 托管的 `IsolatedWorktree` 在独立分支执行变更，脏状态 fail-closed 拦截、策略前缀白/黑名单审查、二进制 diff BLAKE3 摘要校验及并发基线漂移拦截（`BaseRefDrifted`）。
3. **原生控制面探针与 5 阶段优雅排空（`control_plane_rt.rs`，#34）**：原生提供 `/livez`、`/readyz`、Prometheus 0.0.4 `/metrics` 与 OTLP/JSON `SpanRecorder`；`ShutdownCoordinator` 严格按 5 阶段执行 `SIGTERM` 排空：`IngressFence (1)` → `InFlightDrain (2)` → `CheckpointLeaseRelease (3)` → `OutboxSettle (4)` → `ObserveFlush (5)`，干净退出返回 0，宽限期超时返回 124。
4. **GDPR 安全 PITR 与防复活门禁（`pitr_gdpr.rs`，#34）**：任意时间点恢复（PITR）强制校验 Merkle 粉碎账本完整性，按序重放全部 `shred_tombstones` 并执行恢复后防复活审计，发现任何已粉碎主体残余立即返回 `GdprResurrectionDetected` 并中止发布。

## 8. 影响、合规门禁与签收（Consequences & Verification）

### 8.1 正向收益

- **单一语言与单一主干**：编译前端、形式化证明、Wall 2 审计、Wasm 客户端校验与 Day-2 控制面全栈统一于零 `unsafe` Rust 2024（11 个现役 Crate）+ Lean `4.36.0`，彻底消除 Node/TS 运行时依赖与双轨语法漂移。
- **可证明的安全与确定性**：Zone C 零污染与 Perceus 原地复用均具 Lean 4 机械化证明；1,000-seed DST、22 域密码学域分离与独立 2 依赖 `{syn, sha2}` 纯 SHA-256 Wall 2 构建起纵深防御闭环。
- **向 v1.0 极简正交表层平滑演进**：本 ADR 确立的底层机制与边界约束无缝承接至 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 的统一表层语法、`Outcome4<T, E>` 唯一格定义与 16 格证明闭环。

### 8.2 强制领域验收门禁（统一收归 `crates/gift-cli/tests/integration/`）

- **验收项 1（自举与 Wall 2）**：3 个自举 Crucible `.gift`（`tests/conformance/crucible/`）端到端编通 + Wall 2 Verifier 签发与篡改拒收；
- **验收项 2（确定性仿真）**：1,000-seed 确定性仿真（DST）跨调度零分叉；
- **验收项 3（安全与防火墙）**：Mode 3 信息流污点（IFC）+ Zone C Panic 防火墙零污染压测；
- **验收项 4（零堆分配与栈预算）**：`DetIndexMap`/`SliceRef`/Perceus 零堆分配与 `no_std` 目标派生栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`）验证；
- **验收项 5（Wasm 客户端）**：`SPEC-M6` Wasm `< 16 KiB` 体积与 `StaleView<E>` 4 态幂等验证；
- **验收项 6（运维与 PITR）**：`gift-ops` 原子发布 + GDPR PITR `shred_tombstones` 防复活验证；
- **验收项 7（迁移与 SSOT）**：`giftc migrate` + `docs-sync --verify-ssot` 与 `scripts/check_ssot.py` 100% 覆盖与零死链门禁；
- **验收项 8（双时态与零 `@` 模式透镜）**：双时态 Chisholm + 零 `@` 模式透镜元数据（schema lens metadata）N-1/N+1 双向往返无损验证。

本决策自 2026-11-26 起生效，作为 Gift v2.7 全量 45 项架构收敛与 Zone C 防火墙边界的权威架构契约，并由 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 承接 v1.0 统一表层与 `Outcome4<T, E>` 闭环。

## MECE Reconciliation Note (`ZoneC-Safe` vs. `ZoneC-UnsafeFFI`)

While this historical record established the logical Zone C firewall boundary and early dependency baseline, the normative MECE architecture refines logical Zone C into two orthogonal physical sub-zones under [`../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) and [`../../spec/rust2024_zone_abc_matrix.json`](../../../../../spec/rust2024_zone_abc_matrix.json):

- **`ZoneC-Safe` (`host_runtime`)**: Enforces `#![forbid(unsafe_code)]`, hosts safe external adapters and `InProcessUnwindFirewall` (`panic = "unwind"` with `catch_unwind` containment), and seals all outputs in `Untrusted<T>` (`GATE-Z1`/`GATE-Z2`).
- **`ZoneC-UnsafeFFI` (`host_ffi_quarantine`, optional)**: Isolates `extern "C"`, inline assembly, `PtrInt`, and hardware/driver FFI under `#![deny(unsafe_code)]`, `#![forbid(unsafe_op_in_unsafe_fn)]`, mandatory `// SAFETY:` proofs, and `OutOfProcessSandbox` / Wasm-Det / MPK containment.

Additionally, the isolated Wall 2 TCB (`crates/gift-tcb-core`, `tcb/*`, `bin/gift-verifier`) now enforces literally zero external dependencies (replacing the historical `{syn, sha2}` note above), as governed by [`../../TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md).

## MECE & Normative Cross-References

- **MECE Concept Boundary Constitution**: [`../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Rust 2024 Zone A/B/C Matrix & Partition**: [`../../spec/rust2024_zone_abc_matrix.json`](../../../../../spec/rust2024_zone_abc_matrix.json) · [`../reference/RUST_2024_ZONE_PARTITION.md`](../reference/RUST_2024_ZONE_PARTITION.md)
- **Current Core Constitution & Trust Boundary**: [`../../spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`../../TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md)
