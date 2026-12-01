# 历史 `giftc` 命令行参考

> 本文保存 v0.1 CLI 契约。当前二进制用法见[工具链参考](TOOLCHAIN.md)。

- **文档标识**：`GIFT-RFC-CLI-2026`
- **遵循标准**：POSIX.1-2017 Utility Conventions、RFC 2119 / RFC 8174、SARIF 2.1.0、JSON-RPC 2.0 / LSP 3.17、DAP 1.68
- **适用二进制**：`giftc`（构建自 `crates/gift-cli`，版本 `giftc 0.1.0 (Pure Unified Gift v1.0)`）
- **覆盖范围**：全部 **58 个 `giftc` 子命令入口**（含 `new`、`init`、`watch`、`repl`、`debug`，连同 `workspace` 双模式共 59 项）

---

## 1. 全局约定、安全限流与退出码

### 1.1 调用语法与全局选项

```text
giftc <COMMAND> [OPTIONS] [ARGS]
```

| 全局选项 / 子命令别名 | 说明 | 退出码 |
| :--- | :--- | :-: |
| `-h`, `--help`, `help` | 向 `stdout` 输出全局帮助文本（或对应子命令用法）并退出 | `0` |
| `-V`, `--version`, `version` | 向 `stdout` 输出 `giftc 0.1.0 (Pure Unified Gift v1.0)` 并退出 | `0` |

### 1.2 全局输入安全边界

- **最大单文件读取上限**：核心前端默认 `4,194,304` 字节（4 MiB），`gift-cli` 统一有界读取（含闭环工程子命令 `feedback-ingest` / `spec-trace` / `evidence-gate`）上限为 `MAX_FILE_BYTES = 16,777,216` 字节（16 MiB）。超出限制的源码、事件 JSON 或证明文件将被拒绝并报 `E-IO-LIMIT`。
- **LSP 单帧消息上限**：`MAX_LSP_MESSAGE_BYTES = 16,777,216` 字节（16 MiB）。
- **流分离规范**：机器可解析输出（JSON、SARIF 2.1.0、产物路径列表、VM 计算结果、LSP 帧）一律写入 `stdout`；人类可读错误与参数解析异常写入 `stderr`（注：`check --json`、`check --sarif`、`evidence-gate --json` 等门禁命令在检查或闸门失败时仍将合法 JSON/SARIF 输出至 `stdout` 并返回退出码 `1`，便于 CI 管道直接解析）。

### 1.3 标准退出码表（Exit Codes）

| 退出码 | 语义常量 | 触发条件 |
| :-: | :--- | :--- |
| `0` | `ExitCode::SUCCESS` | 命令成功执行、静态检查零诊断、证明验证通过、代码质量审计达标（`--strict` 下 `10,000 bps`）、DST/模糊测试全部通过、`perf` 百万步零分配守恒通过、`nostd-check` 双库零告警且 `<= target.thread_stack_bytes / 4（core_m0 默认 16 KiB）`、`cross-crate` 3 引擎逐比特等价且 Wall 2 `GFC1` 证明通过、`evidence-gate` 通过全部证据与洞闸门、格式化无差异或 `doctor` 7/7 健康 |
| `1` | `ExitCode::FAILURE` | 编译/类型/效应/深度检查报错、VM 燃料耗尽或算术溢出、`GFC1` 证明失败、代码质量审计未通过（`--strict` 低于 `10,000 bps`）、多目标或 `nostd-check` 栈红线超限（`> target.thread_stack_bytes / 4`）或活体 `rustc` 告警/失败、`perf` 守恒违例或热路径堆分配、`cross-crate` 跨引擎结果分歧或 Wall 2 `GFC1` 核验失败、DST/Fuzz 发现反例或失败、`feedback-ingest` 事件载荷校验失败、`evidence-gate` 证据等级/需求覆盖率/未决 `decide` 洞未通过闸门、`fmt --check` 存在差异、`doctor` 任一项未通过或 I/O 业务失败 |
| `2` | `ExitCode::from(2)` | CLI 语法错误（缺失子命令、未知子命令/未知选项、缺少必填参数、参数类型非法、多余位置参数）、输入文件超过 16 MiB 上限、路径穿越/符号链接拦截或 `stdout` 写入失败 |

---

## 2. 分册详述导航

各子命令的完整选项、退出码细节、JSON Schema 与实战示例已按职责拆分为以下 3 份聚焦子规范（以及本节新增的闭环工程子命令契约）：

| 分册文档 | 覆盖范围 | 子命令清单 |
| :--- | :--- | :--- |
| [`core_commands.md`](./cli/core_commands.md) | 核心编译、运行、校验与日常开发工作流（17 项） | `new`、`init`、`watch`、`repl`、`debug`、`check`、`run`、`build`、`fmt`、`doc`、`verify`、`doctor`、`test`、`lsp`、`migrate`、`spine`、`explain` |
| [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | 工作区管理、多目标投影、轨迹回放与运维（14 项，含 `workspace` 双模式共 15 节） | `workspace`（清单校验 / 多文件单主干）、`repro`、`project`、`docs-sync`、`bindgen`、`multitarget`、`pkg-resolve`、`compose-root`、`emit-targets`、`replay`、`dev-fast`、`fix-edition`、`eject-workspace`、`sync-upstream` |
| [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | 跨仓语义提升、形式验证、基准审计、闭环工程与 CI/CD 集成（27 项 + CI 示例） | `lift`、`lift-repo`、`compare-repo`、`remap-trace`、`smt-verify`、`smt-check`、`dst`、`dst-1000`、`fuzz`、`audit`、`eval-50`、`mutation-gate`、`ai-skeleton`、`test-doc`、`hygiene`、`self-host`、`perf`、`nostd-check`、`cross-crate`、`bitwidth`、`pareto`、`p1-canonical`、`p1-atlas`、`holes-triage`、`feedback-ingest`、`spec-trace`、`evidence-gate` |

---

## 3. 58 子命令总览矩阵（含 `workspace` 双模式共 59 项）

| # | 子命令 | 简要职责 | 实现模块 | 详述分册 | 默认输出格式 / 目录 |
| :-: | :--- | :--- | :--- | :--- | :--- |
| 1 | `check` | 词法/语法、类型/效应/借用与 6 阶段深度静态分析 | `core_cmds` / `main.rs` | [`core_commands.md`](./cli/core_commands.md) | 文本 / JSON / SARIF 2.1.0 |
| 2 | `run` | 降级 `main()` 至 `gift-vm` 字节码并在燃料预算内执行 | `core_cmds` / `main.rs` | [`core_commands.md`](./cli/core_commands.md) | `stdout` 单行 `i128` 结果 |
| 3 | `build` | 单文件或工作区降级为 `#![forbid(unsafe_code)]` Rust-0 Cargo crate | `core_cmds` / `main.rs` | [`core_commands.md`](./cli/core_commands.md) | 默认目录 `gift_out/` |
| 4 | `verify` | 使用 Wall 2 独立 TCB 验证 `GFC1 v2` 证明 DAG | `core_cmds` / `main.rs` | [`core_commands.md`](./cli/core_commands.md) | `stdout` 核验回执 JSON |
| 5 | `doctor` | 对全部 7 个核心运行/编译 crate 执行在线自检 | `core_cmds` / `main.rs` | [`core_commands.md`](./cli/core_commands.md) | `stdout` `DoctorReport` JSON |
| 6 | `fmt` | 基于 `TriviaMap` 注释无损保真的规范源码格式化 | `core_cmds` / `main.rs` | [`core_commands.md`](./cli/core_commands.md) | 就地写回或 `--check` 门禁 |
| 7 | `doc` | 确定性 API 文档生成 | `core_cmds` / `main.rs` | [`core_commands.md`](./cli/core_commands.md) | 默认目录 `gift_docs/`（`.md` + `.html`） |
| 8 | `test` | 确定性仿真测试（DST）与 `design` 状态机故障注入 | `core_cmds` / `main.rs` | [`core_commands.md`](./cli/core_commands.md) | `stdout` `DstSuiteReport` JSON |
| 9 | `workspace <gift.toml>` | 校验 `gift.toml` 多包工作区清单与离线锁文件摘要 | `workspace_cmds` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | `stdout` 工作区锁定摘要 JSON |
| 10 | `repro` | 生成确定性可复现构建证明（Reproducible Build Attestation） | `core_cmds` / `main.rs` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | `stdout` 证明 JSON |
| 11 | `project` | 投影 6 轴 24 图原生 SVG 工程图谱与 10 份标准导出物 | `core_cmds` / `main.rs` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | 默认目录 `gift_graphs/` |
| 12 | `bindgen` | 生成并核验 Zone C `HostAdapter` 与多语言 SDK 绑定产物 | `core_cmds` / `main.rs` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | 默认目录 `gift_sdk/` |
| 13 | `docs-sync` | 同步 `docs/generated/` 仓库文档与 24 图图谱并执行漂移校验 | `core_cmds` / `main.rs` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | 默认目录 `docs/generated/` |
| 14 | `lsp` | 启动标准输入输出（stdio）JSON-RPC 2.0 语言服务器 | `lsp` / `main.rs` | [`core_commands.md`](./cli/core_commands.md) | `Content-Length` 帧协议 |
| 15 | `spine` | 6 阶段单主干编译器显式驱动（`check\|build\|run`） | `spine_fuzz_cmds` | [`core_commands.md`](./cli/core_commands.md) | `stdout` 结构化 JSON 报告 |
| 16 | `fuzz` | 1,000–2,000+ 语法引导组合与人体工学 `.gift` 模糊测试及 3 路预言机 | `spine_fuzz_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` `FuzzReport` JSON |
| 17 | `workspace <check\|build\|run>` | 多文件 `.gift` 拓扑工作区单主干编译、Rust-0 构建与 `gift-vm` 执行 | `workspace_cmds` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | `stdout` JSON / 默认目录 `gift_ws_out/` |
| 18 | `audit` | `10,000 bps` Rust 2024 8 项代码质量审计与 Wall 2 证明擦除率检测 | `audit_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` 联合审计 JSON |
| 19 | `multitarget` | 单主干多目标发射器（`wasm32-wasip2` WIT + `#![no_std]` `<= target.thread_stack_bytes / 4（core_m0 默认 16 KiB）` + OpenAPI 3.1/Protobuf v3/TS/Python） | `audit_ops_cmds` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | 默认目录 `gift_multitarget/` + JSON 摘要 |
| 20 | `dst` | Wall 2 静态形式化证明 + `5,000` 步 `SplitMix64` 确定性仿真测试 | `audit_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` `SpineDesignDstReport` JSON |
| 21 | `hygiene` | 全程序可达性死代码清理、未使用局部变量 `_` 卫生化与零 `#[allow]` Rust 2024 构建器 | `audit_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` `HygienePassReport` JSON / 可选 `--out <dir>` |
| 22 | `self-host` | 零 I/O 旗舰 `examples/blueprints/` 6 阶段单主干 + Wall 2 + 5,000 步 DST + `10,000 bps` 质量 + 线协议往返自检 | `audit_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` `SpineSelfHostSuiteReport` JSON |
| 23 | `perf` | 活体 `rustc --edition 2024 -C opt-level=3 -D warnings` 1,000,000 步零分配 `step_in_place` 吞吐与守恒律验证器 | `audit_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` `LiveMillionStepPerfReport` JSON |
| 24 | `nostd-check` | 活体 `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` `#![no_std]` + `PTR=4 目标派生栈界 <= target.thread_stack_bytes / 4（core_m0 默认 16 KiB）` 栈红线与 Rust-0 库验证器 | `audit_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` `LiveNoStdVerifyReport` JSON |
| 25 | `cross-crate` | 3 引擎跨 Crate 证明与执行等价验证器（`gift-v1-frontend` × `gift-kernel-checker` × `gift-vm` × 活体 `rustc -O3 -D warnings`） | `audit_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` `CrossCrateVerificationReceipt` / 批处理摘要 JSON |
| 26 | `bitwidth` | 基于不变式推导最小精确 Rust 位宽（`u8..i128`）并以活体 `rustc -O3 -D warnings` 实测 `size_of` | `audit_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` 位宽核验 JSON |
| 27 | `pareto` | 运行 P-1 22 关键字前端闭环与位宽帕累托支配校验 | `audit_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` 帕累托报告 JSON |
| 28 | `migrate` | 以规范 P-1 CST 校验源码并输出单花括号规范排版结果 | `core_cmds` / `main.rs` | [`core_commands.md`](./cli/core_commands.md) | `stdout` 规范化 `.gift` 源码 |
| 29 | `smt-verify` | 离线 SMT 求解（Z3/cvc5 + 内存回退）、MARCO MUS 提取与 Alethe→`GFC1` 证明帧核验 | `verify_pkg_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | 文本 / `--json` `SmtVerifySummary` |
| 30 | `pkg-resolve` | 校验 `gift.lock` v2 完整性、PubGrub 菱形依赖隔离解析与 Zero-RCE 构建沙箱审计 | `verify_pkg_cmds` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | 文本 / `--json` `PkgResolveSummary` |
| 31 | `dst-1000` | 运行 1,000 种子确定性故障注入仿真套件（`dst_1000_harness`） | `verify_pkg_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | 文本 / `--json` DST 仿真报告 |
| 32 | `eval-50` | 读取并校验 50 题 Gift-Eval-50 基准清单与领域/分区/证据分层配额 | `verify_pkg_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | 文本 / `--json` `Eval50Summary` |
| 33 | `p1-canonical` | 以规范 P-1 前端执行词法/CST/HIR/MIR/Wall 2 端到端检查与结构化诊断 | `verify_pkg_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | 文本 / `--json` `P1CanonicalSummary` |
| 34 | `compose-root` | 校验 `gift.toml` 端口一致性并生成 `.gift-build/Cargo.toml` 与 `src/host_bind.rs` | `projection_replay_cmds` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | 默认目录 `.gift-build/` + 文本 / `--json` |
| 35 | `emit-targets` | 单趟发射 P-1 `#![no_std]`、Wasm `.wit`/宿主胶水及 TypeScript/Python/Go SDK | `projection_replay_cmds` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | 可选 `--out <dir>` + 文本 / `--json` |
| 36 | `replay` | 加载并确定性回退/重放 `GFTREC01` 生产轨迹并核验 SHA-256/FNV-1a 状态摘要 | `projection_replay_cmds` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | 文本 / `--json` `ReplaySummary` |
| 37 | `p1-atlas` | 将 P-1 源码投影为 24 张工程图（SVG）与自包含 HTML5 Engineering Atlas | `projection_replay_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | 可选 `--out <dir>` + 文本 / `--json` |
| 38 | `lift` | 将既有 Rust/SQL/OpenAPI/Protobuf 契约提升为 ADR-074 Gift 骨架源码 | `ecosystem_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` Gift 骨架源码 |
| 39 | `dev-fast` | 生成 `<50ms` Cranelift + `mold`/`lld` 快速链接器 Cargo 开发配置 | `ecosystem_ops_cmds` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | `stdout` 配置 JSON |
| 40 | `test-doc` | 从 `.gift` `///` 文档注释或 `.md` 围栏代码块提取可执行文档测试 | `ecosystem_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` 文档测试块 JSON |
| 41 | `fix-edition` | 基于无损 CST 执行跨版本（`2026`/`2029`/`2032`）幂等源码迁移 | `ecosystem_ops_cmds` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | `stdout` 迁移报告 JSON |
| 42 | `ai-skeleton` | 生成受 `--max-tokens` 约束的 AI 符号与契约骨架摘要 | `ecosystem_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` 符号骨架 JSON |
| 43 | `mutation-gate` | 输出并评估 TCB 针对性变异测试门禁策略（85% 击杀率下限） | `ecosystem_ops_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` 变异门禁策略 JSON |
| 44 | `eject-workspace` | 生成零供应商锁定的三区无环 Rust 2024 Cargo 工作区（`core_domain`/`app_workflow`/`host_runtime`） | `ecosystem_ops_cmds` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | 可选 `--out <dir>` + `stdout` 摘要 JSON |
| 45 | `lift-repo` | 多语言仓库三区（Zone A/B/C）扫描并将 Zone A/B 单元语义提升为 `.gift` 源码 | `interop_lifter_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | Markdown / `--json` 扫描报告 + 可选 `--out <dir>` |
| 46 | `compare-repo` | 评估影子差分验证语料（旧实现 vs Gift Rust-0）并渲染迁移记分卡 | `interop_lifter_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | Markdown / `--json` 差分记分卡 |
| 47 | `remap-trace` | 依据双向源映射将 Rust-0 Panic 堆栈或折叠火焰图回映至 `.gift` 源码跨度 | `interop_lifter_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` 回映后堆栈 / 折叠火焰图 |
| 48 | `smt-check` | 发射标准 SMT-LIB2 查询脚本（`z3`/`cvc5`/`alt-ergo`）或将求解器输出反译为源级反例诊断 | `interop_lifter_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | `stdout` SMT-LIB2 脚本或反例 JSON |
| 49 | `explain` | 查询 `docs/spec/ref/diagnostics.json` 并输出错误码原因与修复指引 | `verify_pkg_cmds` | [`core_commands.md`](./cli/core_commands.md) | 文本 / `--json` 诊断说明 |
| 50 | `holes-triage` | 按风险、扇入度与热度对语义提升产生的 `decide` 洞执行确定性分诊排序 | `interop_lifter_cmds` | [`analysis_and_interop.md`](./cli/analysis_and_interop.md) | Markdown / `--json` 分诊列表 |
| 51 | `sync-upstream` | 基于 `gift-lift.lock.json` 执行三路语义合并与上游符号哈希对账 | `interop_lifter_cmds` | [`workspace_and_ops.md`](./cli/workspace_and_ops.md) | Markdown / `--json` 同步报告 |
| 52 | `feedback-ingest` | 摄取生产反馈事件 JSON 并生成最小复现 `.gift` 回归测试、候选约束补丁与人工审批洞 | `feedback_loop_cmds` | 本文件 §4 | 文本 / `--json` `GiftCliJsonEnvelope` + 可选 `--out-dir <dir>` |
| 53 | `spec-trace` | 扫描 `.gift` 源码构建 `// @req(...)` 需求→声明→约束→`decide` 洞双向追踪矩阵 | `feedback_loop_cmds` | 本文件 §4 | 文本 / `--json` `GiftCliJsonEnvelope` |
| 54 | `evidence-gate` | 按 Zone A/B/C 策略评估 `.gift` 证据等级、需求覆盖率与未决洞放行闸门 | `feedback_loop_cmds` | 本文件 §4 | 文本 / `--json` `GiftCliJsonEnvelope` |
| 55 | `new` | 基于 5 套标准工程模板与 `.vscode` 配置脚手架创建新 Gift 项目 | `scaffold_cmds` | [`core_commands.md`](./cli/core_commands.md) | 目标项目目录 + `stdout` 摘要 |
| 56 | `init` | 在当前目录就地初始化 `gift.toml`、`src/` 与 `.vscode` 配置 | `scaffold_cmds` | [`core_commands.md`](./cli/core_commands.md) | 当前目录 + `stdout` 摘要 |
| 57 | `watch` | 基于 Salsa 增量 `GFI1` 早停监听 `.gift` 变更并即时重检/测试 | `watch_cmds` | [`core_commands.md`](./cli/core_commands.md) | 增量诊断流（文本 / JSON） |
| 58 | `repl` | 启动带原子回滚与 13 条元命令的交互式 `gift-vm` 求值环境 | `repl` | [`core_commands.md`](./cli/core_commands.md) | 交互式 `stdin`/`stdout` 会话 |
| 59 | `debug` | 启动 `gift-vm` Microsoft DAP 1.68 调试服务端（`--dap`）与 `GFTREC01` 时间旅行回放 | `debug` | [`core_commands.md`](./cli/core_commands.md) | `Content-Length` DAP 1.68 帧协议 |

> **双模式分派说明**：`giftc workspace` 根据首个位置参数形态自动分派：传入 `.toml` 清单文件（如 `giftc workspace gift.toml`）时执行条目 #9 的清单与锁文件校验；传入子命令 `check`、`build` 或 `run` 时执行条目 #17 的多文件单主干拓扑编译与运行。

---

## 4. 四阶段闭环工程子命令契约（`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`）

以下 3 条子命令均使用 `16 MiB`（`16,777,216` 字节）有界文件读取，统一采用 `GiftCliJsonEnvelope`（`schema = "gift.cli.envelope.v1"`）输出 `--json` 结构化结果，并严格遵守 `GiftExitCode`（`0` / `1` / `2`）退出码契约。

### 4.1 `giftc feedback-ingest`

```text
giftc feedback-ingest <event.json> [--out-dir <dir>] [--json]
```

- **职责**：读取生产反馈事件 JSON（支持 `incident_replay` / `shadow_divergence` / `contract_drift` / `slo_breach` / `rollback_trigger` 五类事件，对应 `IncidentReplay` / `ShadowDivergence` / `ContractDrift` / `SloBreach` / `RollbackTrigger`），调用 `ingest_feedback_event` 生成确定性最小复现 `.gift` 回归测试、候选 `always`/`never` 约束补丁、`decide("INCIDENT-...")` 审批洞、升级后的最小证据等级与域分离 SHA-256 指纹。
- **安全写出（`--out-dir <dir>`）**：对输出目录及相对文件名执行路径穿越（拒绝 `..`、绝对路径、反斜杠）与 `symlink_metadata` 符号链接拦截，安全写出最小复现 `<event_id>_regression.gift` 与约束补丁 `<event_id>_constraint.patch.gift`。
- **退出码契约**：
  - `0`：事件解析与摄取成功（含 `--out-dir` 产物安全落盘）。
  - `1`：事件 JSON 格式错误或必填字段校验失败（`E-LOOP-INVALID-EVENT`）。
  - `2`：CLI 参数错误、输入文件不可读/超过 16 MiB（`E-IO-LIMIT`）、路径穿越/符号链接拒绝（`E-IO-PATH`/`E-IO-SYMLINK`）或写出失败。

### 4.2 `giftc spec-trace`

```text
giftc spec-trace <file.gift> [--json]
```

- **职责**：有界读取 `.gift` 源码并调用 `build_spec_trace_matrix`，按行提取 `// @req(...)` 需求注解，关联 `unit`/`type`/`port`/`fn` 声明、`always`/`keep`/`never` 约束、未决 `decide(...)` 洞及有效 `EvidenceLevel`（`draft < guarded < dst < proven`），输出确定性需求→约束→洞追踪矩阵及域分离 SHA-256 指纹。
- **退出码契约**：
  - `0`：源码读取与追踪矩阵构建成功。
  - `1`：领域分析失败。
  - `2`：CLI 参数错误、文件不可读或超过 16 MiB 上限。

### 4.3 `giftc evidence-gate`

```text
giftc evidence-gate <file.gift> [--zone-a-min <draft|guarded|dst|proven>] [--json]
```

- **职责**：有界读取 `.gift` 源码构建追踪矩阵并调用 `evaluate_evidence_gate`，校验实际证据等级是否达到 Zone A 最低证据门槛（默认使用策略内置下限，可通过 `--zone-a-min <draft|guarded|dst|proven>` 显式覆盖）、需求→约束覆盖率与未决 `decide(...)` / `decide("INCIDENT-...")` 洞阻断规则。
- **退出码契约**：
  - `0`：全部证据等级、覆盖率与零未决洞闸门通过。
  - `1`：任一闸门项未通过（如证据等级不足 `E-GATE-EVIDENCE-INSUFFICIENT`、未决洞 `E-GATE-OPEN-DECIDE-HOLE` / `E-GATE-INCIDENT-HOLE-OPEN`、覆盖率不足 `E-GATE-COVERAGE-LOW` 等）；携带 `--json` 时仍向 `stdout` 输出合法 `GiftCliJsonEnvelope`（`ok: false` 与完整 `diagnostics`）。
  - `2`：CLI 参数错误（如非法 `--zone-a-min` 取值）、文件不可读或超过 16 MiB 上限。

---

## 5. 两层日常 CLI、显式能力标志与 4 层快速测试器

### 5.1 两层日常 CLI 与全兼容顶层别名

为降低日常开发心智负担并保持专业审计工具可发现性，`giftc` 采用**两层命令分层架构**：

- **Layer 1 · 日常高频命令（Everyday CLI）**：
  - `giftc new <name>`：生成标准项目脚手架（`gift.toml`、`src/main.gift` 与默认测试骨架）。
  - `giftc init`：在当前目录就地初始化 `gift.toml` 与 P-1 最小项目配置。
  - `giftc watch [path]`：增量监听 `.gift` 源文件变更并自动重跑 `check` / `test`，缩短本地编辑反馈闭环。
  - `giftc repl`：启动交互式 P-1 求值与类型探针会话，支持快速验证表达式、量纲算术与模式匹配。
  - `giftc debug <file.gift> [--record <trace.gftrec>] [--dap]`：内置 **DAP 1.68**（Debug Adapter Protocol）调试适配器，结合 `GFTREC01` 确定性飞行记录支持正向步进与**时间旅行反向回溯（reverse-step / step-back）**、寄存器/绑定检查及断点快照复现。
  - 连同高频主流程命令：`check`、`run`、`build`、`test`、`fmt`、`doc`、`lsp`、`explain`。
- **Layer 2 · 专业分组命名空间与 100% 向后兼容别名**：
  - 形式化验证、代码质量审计、多目标发射、跨仓语义提升与运维子命令统一归组至专业命名空间，便于通过 `giftc <group> --help` 分层探索。
  - 第 3 节总览矩阵中的全部既有顶层子命令继续作为 **100% 向后兼容的一等顶层别名**保留，既有自动化脚本与 CI 流水线零破坏。

### 5.2 `giftc run` 的 Deno 风格显式能力标志（Capability Flags）

`giftc run` 默认以**零隐式宿主权限**运行纯确定性 Zone A/B 逻辑；当程序通过 `port` 请求 Zone C 宿主能力时，调用方 **MUST** 通过显式命令行标志按最小权限授权：

| 能力标志 | 授权范围与安全边界 |
| :--- | :--- |
| `--allow-read[=<paths>]` | 允许经 `SandboxedFsHostAdapter` 只读访问限定根目录下的文件（拦截 `..` 路径穿越与符号链接逃逸） |
| `--allow-write[=<paths>]` | 允许经 `SandboxedFsHostAdapter` 写入限定根目录下的文件 |
| `--allow-net[=<hosts>]` | 允许经 Zone C 网络端口访问指定主机/白名单域名 |
| `--allow-env[=<keys>]` | 允许经 `ScopedEnvHostAdapter` 读取显式白名单环境变量键（禁止环境全量泄露） |
| `--allow-db[=<targets>]` | 允许访问指定受控数据库连接目标 |
| `--allow-run[=<bins>]` | 允许经 `StdProcessAdapter` 启动白名单子进程 |
| `--allow-clock` | 允许读取宿主机外部时钟端口（纯逻辑层仍禁止隐式墙钟） |
| `--allow-entropy` | 允许请求宿主机非确定性熵源（未开启时可绑定 `DeterministicSeedEntropyAdapter` 维持 DST 逐比特复现） |
| `--allow-all` | 开发/本地调试快捷总开关，等价于同时授予上述全部宿主能力（生产 CI 禁止默认开启） |

### 5.3 4 层分级快速测试运行器（`scripts/test_fast.py` / `just test-t0..t3`）

面向受限开发容器与高频本地迭代，仓库提供统一 4 层分级测试入口（[`scripts/test_fast.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/test_fast.py) · [`justfile`](../../justfile)）：

| 档位 | `just` 入口 | 覆盖范围与执行特征 |
| :-: | :--- | :--- |
| **T0** | `just test-t0` | 纯 Python 零编译静态预检与 SSOT 机械门禁（秒级完成，无需 Rust/Lean 工具链） |
| **T1** | `just test-t1` | 核心确定性 Crate（`gift-numerics`、`gift-codec`、`gift-security`、`gift-vm`、`gift-verifier`）快速单元测试 |
| **T2** | `just test-t2` | `gift-v1-frontend` 单主干管线与 `gift-cli` 核心集成回归测试 |
| **T3** | `just test-t3` | 全工作区测试、`cargo clippy --workspace --all-targets -- -D warnings`、`< 16 KiB` Wasm 体积门禁与 Lean 4 完整核验 |

---

## 6. 规范交叉引用

- **CLI 详述分册**：[`core_commands.md`](./cli/core_commands.md) · [`workspace_and_ops.md`](./cli/workspace_and_ops.md) · [`analysis_and_interop.md`](./cli/analysis_and_interop.md)
- **架构与编译规范**：[`SINGLE_SPINE_COMPILER_SPEC.md`](../architecture/SINGLE_SPINE_COMPILER_SPEC.md) · [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md) · [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](./CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md) · [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)
