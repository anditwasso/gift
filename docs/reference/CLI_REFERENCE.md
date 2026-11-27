# `giftc` 命令行工具参考规范（CLI REFERENCE）

- **文档标识**：`GIFT-RFC-CLI-2026`
- **遵循标准**：POSIX.1-2017 Utility Conventions、RFC 2119 / RFC 8174、SARIF 2.1.0、JSON-RPC 2.0 / LSP 3.17
- **适用二进制**：`giftc`（构建自 `crates/gift-cli`，版本 `giftc 0.1.0 (Pure Unified Gift v1.0)`）
- **里程碑对齐**：单主干硬化基线–74（v2.0 ISO/IEC/IEEE 42010 SSOT 深度融合基线）（Phase D 收敛、深度硬化阶段 深度加固、泛型与多模块硬化阶段 全宇宙组合验证、全生态收敛阶段 全生态跨 Crate 收敛与 全特性交叉验证阶段 全特性交集及可复现验证）
- **覆盖范围**：全部 **47 个 `giftc` 子命令入口**（`check`、`run`、`build`、`verify`、`doctor`、`fmt`、`doc`、`test`、`workspace`、`repro`、`project`、`bindgen`、`docs-sync`、`lsp`、`spine`、`fuzz`、`audit`、`multitarget`、`dst`、`hygiene`、`self-host`、`perf`、`nostd-check`、`cross-crate`、`bitwidth`、`pareto`、`migrate`、`smt-verify`、`pkg-resolve`、`dst-1000`、`eval-50`、`p1-canonical`、`compose-root`、`emit-targets`、`replay`、`p1-atlas`、`lift`、`dev-fast`、`test-doc`、`fix-edition`、`ai-skeleton`、`mutation-gate`、`eject-workspace`、`lift-repo`、`compare-repo`、`remap-trace`、`smt-check`）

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

- **最大单文件读取上限**：`MAX_INPUT_BYTES = 4,194,304` 字节（4 MiB）。超出限制的源码或证明文件将被拒绝并报 `E-IO-LIMIT`。
- **LSP 单帧消息上限**：`MAX_LSP_MESSAGE_BYTES = 16,777,216` 字节（16 MiB）。
- **流分离规范**：机器可解析输出（JSON、SARIF 2.1.0、产物路径列表、VM 计算结果、LSP 帧）一律写入 `stdout`；人类可读错误与参数解析异常写入 `stderr`（注：`check --json` 与 `check --sarif` 在检查失败时仍将合法 JSON/SARIF 输出至 `stdout` 并返回退出码 `1`，便于 CI 管道直接解析）。

### 1.3 标准退出码表（Exit Codes）

| 退出码 | 语义常量 | 触发条件 |
| :-: | :--- | :--- |
| `0` | `ExitCode::SUCCESS` | 命令成功执行、静态检查零诊断、证明验证通过、代码质量审计达标（`--strict` 下 `10,000 bps`）、DST/模糊测试全部通过、`perf` 百万步零分配守恒通过、`nostd-check` 双库零告警且 `<= 16 KiB`、`cross-crate` 3 引擎逐比特等价且 Wall 2 `GFC1` 证明通过、格式化无差异或 `doctor` 7/7 健康 |
| `1` | `ExitCode::FAILURE` | 编译/类型/效应/深度检查报错、VM 燃料耗尽或算术溢出、`GFC1` 证明失败、代码质量审计未通过（`--strict` 低于 `10,000 bps`）、多目标或 `nostd-check` 栈红线超限（`> 16 KiB`）或活体 `rustc` 告警/失败、`perf` 守恒违例或热路径堆分配、`cross-crate` 跨引擎结果分歧或 Wall 2 `GFC1` 核验失败、DST/Fuzz 发现反例或失败、`fmt --check` 存在差异、`doctor` 任一项未通过或 I/O 业务失败 |
| `2` | `ExitCode::from(2)` | CLI 语法错误（缺失子命令、未知子命令/未知选项、缺少必填参数、参数类型非法、多余位置参数）或 `stdout` 写入失败 |

---

## 2. 47 子命令总览矩阵（含 `workspace` 双模式共 48 项）

| # | 子命令 | 简要职责 | 阶段 / 实现状态 | 默认输出格式 / 目录 |
| :-: | :--- | :--- | :--- | :--- |
| 1 | `check` | 词法/语法、类型/效应/借用与 6 阶段深度静态分析 | 核心（`main.rs` 已实装） | 文本 / JSON / SARIF 2.1.0 |
| 2 | `run` | 降级 `main()` 至 `gift-vm` 字节码并在燃料预算内执行 | 核心（`main.rs` 已实装） | `stdout` 单行 `i128` 结果 |
| 3 | `build` | 单文件或工作区降级为 `#![forbid(unsafe_code)]` Rust-0 Cargo crate | 核心（`main.rs` 已实装） | 默认目录 `gift_out/` |
| 4 | `verify` | 使用 Wall 2 独立 TCB 验证 `GFC1 v2` 证明 DAG | 核心（`main.rs` 已实装） | `stdout` 核验回执 JSON |
| 5 | `doctor` | 对全部 7 个核心运行/编译 crate 执行在线自检 | 核心（`main.rs` 已实装） | `stdout` `DoctorReport` JSON |
| 6 | `fmt` | 基于 `TriviaMap` 注释无损保真的规范源码格式化 | 核心（`main.rs` 已实装） | 就地写回或 `--check` 门禁 |
| 7 | `doc` | 确定性 API 文档生成 | 核心（`main.rs` 已实装） | 默认目录 `gift_docs/`（`.md` + `.html`） |
| 8 | `test` | 确定性仿真测试（DST）与 `design` 状态机故障注入 | 核心（`main.rs` 已实装） | `stdout` `DstSuiteReport` JSON |
| 9 | `workspace <gift.toml>` | 校验 `gift.toml` 多包工作区清单与离线锁文件摘要 | 核心（`main.rs` 已实装） | `stdout` 工作区锁定摘要 JSON |
| 10 | `repro` | 生成确定性可复现构建证明（Reproducible Build Attestation） | 核心（`main.rs` 已实装） | `stdout` 证明 JSON |
| 11 | `project` | 一键投影 6 轴 24 图原生 SVG 工程图谱与 10 份标准导出物 | 核心（`main.rs` 已实装） | 默认目录 `gift_graphs/` |
| 12 | `bindgen` | 生成并核验 Zone C `HostAdapter` 与多语言 SDK 绑定产物 | 核心（`main.rs` 已实装） | 默认目录 `gift_sdk/` |
| 13 | `docs-sync` | 同步 `docs/generated/` 仓库文档与 24 图图谱并执行漂移校验 | 核心（`main.rs` 已实装） | 默认目录 `docs/generated/` |
| 14 | `lsp` | 启动标准输入输出（stdio）JSON-RPC 2.0 语言服务器 | 核心（`main.rs` 已实装） | `Content-Length` 帧协议 |
| 15 | `spine` | 6 阶段单主干编译器显式驱动（`check\|build\|run`） | Phase A–D（`main.rs` 已实装） | `stdout` 结构化 JSON 报告 |
| 16 | `fuzz` | 1,000–2,000+ 语法引导组合与人体工学 `.gift` 模糊测试及 3 路预言机 | Phase B–D+（`main.rs` 已实装） | `stdout` `FuzzReport` JSON |
| 17 | `workspace <check\|build\|run>` | 多文件 `.gift` 拓扑工作区单主干编译、Rust-0 构建与 `gift-vm` 执行 | Phase D/D+（单主干多文件模式） | `stdout` JSON / 默认目录 `gift_ws_out/` |
| 18 | `audit` | `10,000 bps` Rust 2024 8 项代码质量审计与 Wall 2 证明擦除率检测 | Phase D/D+（单主干代码质量门禁） | `stdout` 联合审计 JSON |
| 19 | `multitarget` | 单主干多目标发射器（`wasm32-wasip2` WIT + `#![no_std]` `<= 16 KiB` + OpenAPI 3.1/Protobuf v3/TS/Python） | Phase D/D+（单主干多目标发射） | 默认目录 `gift_multitarget/` + JSON 摘要 |
| 20 | `dst` | Wall 2 静态形式化证明 + `5,000` 步 `SplitMix64` 确定性仿真测试 | Phase D/D+（单主干 `design` DST 门禁） | `stdout` `SpineDesignDstReport` JSON |
| 21 | `hygiene` | 全程序可达性死代码清理、未使用局部变量 `_` 卫生化与零 `#[allow]` Rust 2024 构建器 | 深度硬化阶段/D++（单主干卫生构建） | `stdout` `HygienePassReport` JSON / 可选 `--out <dir>` |
| 22 | `self-host` | 零 I/O 旗舰 `examples/blueprints/` 6 阶段单主干 + Wall 2 + 5,000 步 DST + `10,000 bps` 质量 + 线协议往返自检 | 深度硬化阶段/D++（零 I/O 旗舰自举验证） | `stdout` `SpineSelfHostSuiteReport` JSON |
| 23 | `perf` | 活体 `rustc --edition 2024 -C opt-level=3 -D warnings` 1,000,000 步零分配 `step_in_place` 吞吐与守恒律验证器 | 泛型与多模块硬化阶段/D+++（活体零分配性能门禁） | `stdout` `LiveMillionStepPerfReport` JSON |
| 24 | `nostd-check` | 活体 `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` `#![no_std]` + `PTR=4 <= 16 KiB` 栈红线与 `#![forbid(unsafe_code)]` Rust-0 库验证器 | 泛型与多模块硬化阶段/D+++（活体嵌入式 `#![no_std]` 门禁） | `stdout` `LiveNoStdVerifyReport` JSON |
| 25 | `cross-crate` | 3 引擎跨 Crate 证明与执行等价验证器（`gift-v1-frontend` 6 阶段单主干 × `gift-kernel-checker` 活体 Wall 2 `GFC1` × `gift-vm` 寄存器字节码 × 活体 `rustc -O3 -D warnings`） | 全生态收敛阶段/全特性交叉验证阶段（3 引擎跨 Crate 闭环门禁） | `stdout` `CrossCrateVerificationReceipt` / 批处理摘要 JSON |
| 26 | `bitwidth` | 基于不变式推导最小精确 Rust 位宽（`u8..i128`）并以活体 `rustc -O3 -D warnings` 实测 `size_of` | P-1 位宽综合（`audit_ops_cmds.rs` 已实装） | `stdout` 位宽核验 JSON |
| 27 | `pareto` | 运行 P-1 22 关键字前端闭环与位宽帕累托支配校验 | P-1 帕累托门禁（`audit_ops_cmds.rs` 已实装） | `stdout` 帕累托报告 JSON |
| 28 | `migrate` | 以规范 P-1 CST 校验源码并输出单花括号规范排版结果 | P-1 迁移工具（`main.rs` 已实装） | `stdout` 规范化 `.gift` 源码 |
| 29 | `smt-verify` | 离线 SMT 求解（Z3/cvc5 + 内存回退）、MARCO MUS 提取与 Alethe→`GFC1` 证明帧核验 | 形式验证与包管理（已实装） | 文本 / `--json` `SmtVerifySummary` |
| 30 | `pkg-resolve` | 校验 `gift.lock` v2 完整性、PubGrub 菱形依赖隔离解析与 Zero-RCE 构建沙箱审计 | 形式验证与包管理（已实装） | 文本 / `--json` `PkgResolveSummary` |
| 31 | `dst-1000` | 运行 1,000 种子确定性故障注入仿真套件（`dst_1000_harness`） | 形式验证与包管理（已实装） | 文本 / `--json` DST 仿真报告 |
| 32 | `eval-50` | 读取并校验 50 题 Gift-Eval-50 基准清单与领域/分区/证据分层配额 | 形式验证与包管理（已实装） | 文本 / `--json` `Eval50Summary` |
| 33 | `p1-canonical` | 以规范 P-1 前端执行词法/CST/HIR/MIR/Wall 2 端到端检查与结构化诊断 | 形式验证与包管理（已实装） | 文本 / `--json` `P1CanonicalSummary` |
| 34 | `compose-root` | 校验 `gift.toml` 端口一致性并生成 `.gift-build/Cargo.toml` 与 `src/host_bind.rs` | 产物投影与回放（已实装） | 默认目录 `.gift-build/` + 文本 / `--json` |
| 35 | `emit-targets` | 单趟发射 P-1 `#![no_std]`、Wasm `.wit`/宿主胶水及 TypeScript/Python/Go SDK | 产物投影与回放（已实装） | 可选 `--out <dir>` + 文本 / `--json` |
| 36 | `replay` | 加载并确定性回退/重放 `GFTREC01` 生产轨迹并核验 SHA-256/FNV-1a 状态摘要 | 产物投影与回放（已实装） | 文本 / `--json` `ReplaySummary` |
| 37 | `p1-atlas` | 将 P-1 源码投影为 24 张工程图（SVG）与自包含 HTML5 Engineering Atlas | 产物投影与回放（已实装） | 可选 `--out <dir>` + 文本 / `--json` |
| 38 | `lift` | 将既有 Rust/SQL/OpenAPI/Protobuf 契约提升为 ADR-074 Gift 骨架源码 | 生态提升与运维（已实装） | `stdout` Gift 骨架源码 |
| 39 | `dev-fast` | 生成 `<50ms` Cranelift + `mold`/`lld` 快速链接器 Cargo 开发配置 | 生态提升与运维（已实装） | `stdout` 配置 JSON |
| 40 | `test-doc` | 从 `.gift` `///` 文档注释或 `.md` 围栏代码块提取可执行文档测试 | 生态提升与运维（已实装） | `stdout` 文档测试块 JSON |
| 41 | `fix-edition` | 基于无损 CST 执行跨版本（`2026`/`2029`/`2032`）幂等源码迁移 | 生态提升与运维（已实装） | `stdout` 迁移报告 JSON |
| 42 | `ai-skeleton` | 生成受 `--max-tokens` 约束的 AI 符号与契约骨架摘要 | 生态提升与运维（已实装） | `stdout` 符号骨架 JSON |
| 43 | `mutation-gate` | 输出并评估 TCB 针对性变异测试门禁策略（85% 击杀率下限） | 生态提升与运维（已实装） | `stdout` 变异门禁策略 JSON |
| 44 | `eject-workspace` | 生成零供应商锁定的三区无环 Rust 2024 Cargo 工作区（`core_domain`/`app_workflow`/`host_runtime`） | 生态提升与运维 / 三区可弹射工作区（已实装） | 可选 `--out <dir>` + `stdout` 摘要 JSON |
| 45 | `lift-repo` | 多语言仓库三区（Zone A/B/C）扫描并将 Zone A/B 单元语义提升为 `.gift` 源码 | 跨仓迁移与验证（已实装） | Markdown / `--json` 扫描报告 + 可选 `--out <dir>` |
| 46 | `compare-repo` | 评估影子差分验证语料（旧实现 vs Gift Rust-0）并渲染迁移记分卡 | 跨仓迁移与验证（已实装） | Markdown / `--json` 差分记分卡 |
| 47 | `remap-trace` | 依据双向源映射将 Rust-0 Panic 堆栈或折叠火焰图回映至 `.gift` 源码跨度 | 跨仓迁移与验证（已实装） | `stdout` 回映后堆栈 / 折叠火焰图 |
| 48 | `smt-check` | 发射标准 SMT-LIB2 查询脚本（`z3`/`cvc5`/`alt-ergo`）或将求解器输出反译为源级反例诊断 | 形式验证与包管理（已实装） | `stdout` SMT-LIB2 脚本或反例 JSON |

> **说明**：`giftc workspace` 根据首个位置参数形态自动分派：当传入 `.toml` 清单文件（如 `giftc workspace gift.toml`）时执行条目 #9 的清单/锁文件校验；当传入子命令 `check`、`build` 或 `run` 时执行条目 #17 的多文件单主干拓扑编译与运行。

---

## 3. 子命令完整技术参考

### 3.1 `giftc check`

解析并对 `.gift` 文件执行标准类型/效应/所有权检查，或触发完整 6 阶段深度静态分析管线。

- **用法**：
  ```bash
  giftc check <file.gift> [--json] [--deep] [--sarif]
  ```
- **选项**：
  - `--json`：以格式化 `CheckReport` JSON 输出诊断结果（不与 `--deep` 同时使用时生效）。
  - `--deep`：启用 `unified_check_pipeline::run_full_deep_check` 全部 6 阶段检查（`syntax_and_zero_at`、`type_and_effect_containment`、`determinism_ban`、`zone_c_ffi_zero_contamination`、`stack_depth_and_unbounded_loop_guard`、`exhaustiveness_and_conservation_spec`），输出含 `plain_explanation` 与 `fix_hint` 的人类可读报告。
  - `--sarif`：隐式启用 `--deep`，输出符合 **SARIF 2.1.0** 规范的 JSON 载荷，可直接上传 GitHub Code Scanning。
- **退出码**：`0`（零诊断通过）、`1`（存在语法或语义错误）、`2`（参数错误）。
- **输出 Schema（`--json`）**：
  ```json
  {
    "ok": true,
    "file": "examples/01_ledger_transfer.gift",
    "diagnostic_count": 0,
    "diagnostics": [
      { "code": "E-SYN-NO-AT-ATTR", "message": "..." }
    ]
  }
  ```

---

### 3.2 `giftc run`

解析、静态检查 `.gift` 文件，将 `main()` 降级为 `gift-vm` 寄存器字节码，并在严格加权燃料预算内执行。

- **用法**：
  ```bash
  giftc run <file.gift> [--fuel <N>]
  ```
- **选项**：
  - `--fuel <N>`：无符号 64 位整数（`u64`）加权燃料预算；默认值 `DEFAULT_FUEL = 100000`。
- **退出码**：`0`（正常停机，向 `stdout` 输出单行 `i128` 返回值）、`1`（解析/检查/降级失败，或运行期错误 `E-VM-FUEL` / `E-VM-OVERFLOW` / `E-VM-PC`）、`2`（参数或 `--fuel` 非法）。

---

### 3.3 `giftc build`

将单个 `.gift` 源文件或完整 `gift.toml` 多包工作区降级为自包含、`#![forbid(unsafe_code)]`、Rust 2024 版本的 Cargo crate，并同步输出 `GFTSPAN1` 与 `GFI1` 线协议产物。

- **用法**：
  ```bash
  giftc build <file.gift> [--out <dir> | -o <dir>]
  giftc build --workspace <gift.toml> [--out <dir> | -o <dir>]
  ```
- **选项**：
  - `--out <dir>`, `-o <dir>`：产物输出目录；默认值 `gift_out`。
  - `--workspace <gift.toml>`：启用多文件工作区模式（`workspace_builder::build_multi_file_workspace`），生成多模块 Rust-0 工程及 `target/gift_spans.bin`（`GFTSPAN1`）与 `.gift_iface`（`GFI1`）。
- **退出码**：`0`（向 `stdout` 逐行打印所有写入文件路径）、`1`（编译或 I/O 失败）、`2`（参数错误）。
- **单文件产物布局**：
  - `<out>/Cargo.toml`（`edition = "2024"`、`publish = false`）
  - `<out>/src/lib.rs`（头部强制 `#![forbid(unsafe_code)]`）
  - `<out>/src/main.rs`（调用 `<pkg_name>::gift_main()`）

---

### 3.4 `giftc verify`

使用独立 Wall 2 可信计算基（`gift-kernel-checker`）离线核验 `GFC1 v2` 证明 DAG JSON 文件。

- **用法**：
  ```bash
  giftc verify <proof.gfc1.json>
  ```
- **安全保证**：严格核验 `magic == GFC1_V2_MAGIC`、前提引用、推理规则合法性及目标公式一致性；无条件拒绝任何包含 `GfcRule::TrustHole` 的证明（返回 `E-GFC1-VERIFY`）。
- **退出码**：`0`（向 `stdout` 输出核验回执 JSON）、`1`（`E-GFC1-PARSE` 或 `E-GFC1-VERIFY`）、`2`（参数数量不为 1）。

---

### 3.5 `giftc doctor`

无参执行全工具链 7 个核心 crate 的在线实时自检，验证关键安全与数学不变量未被破坏。

- **用法**：
  ```bash
  giftc doctor
  ```
- **7 项内置活体自检矩阵**：
  1. `gift-kernel-checker`（`wall2_gfc1_v2_and_zero_hole`）：验证 3 步 `Trans` 证明通过且 `TrustHole` 被强制拒绝。
  2. `gift-vm`（`bytecode_eval_and_fuel_metering`）：验证 `(20 + 1) * 2 == 42` 在 `wcf_upper + 1` 燃料内停机且 `fuel = 1` 触发 `OutOfFuel`。
  3. `gift-codec`（`gfcbor1_roundtrip_and_tombstone_evolution`）：验证 `GFCBOR1` 往返一致且拒绝重用已墓碑化标签 `99`。
  4. `gift-security`（`mode3_ifc_tini_and_rls_isolation`）：验证拒绝 `High -> Low` 信息流泄露、`High` 遥测脱敏及租户 1 行级隔离。
  5. `gift-numerics`（`decimal2_double_entry_conservation`）：验证 `Decimal<2>` 复式转账守恒（`100.00 + 25.50 == 69.75 + 55.75`）。
  6. `gift-runtime-ledger`（`belnap_unknown_bans_and_conservation`）：验证 `UnknownDisconnect(⊥)` 状态下禁止自动冲正与盲目补偿、只读探针收敛及预算守恒。
  7. `gift-v1-frontend`（`author_frontend_parse_and_check`）：验证规范 `fn main() -> Int { return 40 +? 2; }` 解析与检查通过。
- **退出码**：`0`（`overall_healthy == true`，JSON 输出至 `stdout`）、`1`（任一项失败，JSON 输出至 `stderr`）、`2`（传入了非法位置参数）。
- **输出 Schema**：
  ```json
  {
    "version": "giftc 0.1.0 (Pure Unified Gift v1.0)",
    "overall_healthy": true,
    "passed_count": 7,
    "total_count": 7,
    "checks": [
      {
        "crate_name": "gift-kernel-checker",
        "check": "wall2_gfc1_v2_and_zero_hole",
        "passed": true,
        "detail": "GFC1v2 3-step Trans proof verified; TrustHole rejected"
      }
    ]
  }
  ```

---

### 3.6 `giftc fmt`

基于旁路 `TriviaMap` 对 `.gift` 文件执行规范格式化，无损保留 `//` 行注释与 `///` 文档注释。

- **用法**：
  ```bash
  giftc fmt <file.gift> [--check]
  ```
- **选项**：
  - `--check`：只读校验模式（CI 门禁专用）。若文件已符合规范则输出 `ok: \`<path>\` is canonically formatted` 并返回 `0`；若存在格式差异则不修改文件，向 `stderr` 报错并返回 `1`。
  - 默认模式（不带 `--check`）：若存在变更则原地写回 `<file.gift>`，并将格式化后的完整源码输出至 `stdout`。
- **退出码**：`0`（成功或无差异）、`1`（`--check` 失败、语法错误或读写失败）、`2`（参数错误）。

---

### 3.7 `giftc doc`

从 `.gift` 源码及 `///` 文档注释提取结构化接口说明，生成确定性 Markdown 与 HTML API 文档。

- **用法**：
  ```bash
  giftc doc <file.gift> [--out <dir> | -o <dir>]
  ```
- **选项**：
  - `--out <dir>`, `-o <dir>`：文档输出目录；默认值 `gift_docs`。
- **退出码**：`0`（向 `stdout` 打印生成的 `<out>/<module_name>.md` 与 `<out>/<module_name>.html` 路径）、`1`（读取或写入失败）、`2`（参数错误）。

---

### 3.8 `giftc test`

对 `.gift` 文件执行确定性仿真测试（Deterministic Simulation Testing, DST）。当源码包含 `design ` 声明时，自动切换至真实用户状态机仿真引擎（`real_design_dst::run_real_user_design_dst`）；否则执行守恒属性仿真套件（`test_dst_runner`）。

- **用法**：
  ```bash
  giftc test <file.gift> [--seeds <N>]
  ```
- **选项**：
  - `--seeds <N>`：正整数（`usize`，下限钳位为 `1`）仿真随机种子数量；默认值 `32`。
- **默认确定性配置**：初始种子 `initial_seed = 2026_1125`（`SplitMix64`）、每轮步数 `steps_per_seed = 32`、故障注入率 `fault_rate_bps = 1500`（15.00%）。
- **退出码**：`0`（`failed == 0`，JSON 报告输出至 `stdout`）、`1`（`failed > 0`，JSON 报告输出至 `stderr`，包含可精确复现失败的最小种子）、`2`（参数错误）。
- **输出 Schema（`DstSuiteReport`）**：
  ```json
  {
    "total": 1,
    "passed": 1,
    "failed": 0,
    "results": [
      {
        "name": "Vault",
        "passed": true,
        "seeds_run": 32,
        "total_steps": 1024,
        "failing_seed": null,
        "error": null
      }
    ]
  }
  ```

---

### 3.9 `giftc workspace <gift.toml>`（工作区清单与离线锁文件校验）

解析并校验 `gift.toml` 多包工作区清单，扫描同级 `src/*.gift` 源文件并生成/核验确定性离线锁文件摘要（`GiftLockfile`）。如需对多文件 `.gift` 工作区执行单主干拓扑编译、Rust-0 构建或 `gift-vm` 跨模块执行，请参见 **§3.17 `giftc workspace <check|build|run>`**。

- **用法**：
  ```bash
  giftc workspace <gift.toml>
  ```
- **退出码**：`0`（向 `stdout` 输出工作区校验 JSON）、`1`（清单解析或锁文件校验失败）、`2`（参数数量不为 1）。
- **输出 Schema**：
  ```json
  {
    "package": "ledger_workspace",
    "members": 3,
    "files_locked": 4,
    "root_digest": "a1b2c3d4e5f6..."
  }
  ```

---

### 3.10 `giftc repro`

递归采集目录下所有 `gift.toml` 与 `.gift` 源文件（按相对 POSIX 路径 `BTreeMap` 字典序规范化），生成确定性可复现构建证明（`ReproBuildAttestation`）。

- **用法**：
  ```bash
  giftc repro <dir> [--epoch <N>]
  ```
- **选项**：
  - `--epoch <N>`：确定性构建时间戳（`SOURCE_DATE_EPOCH` 等价 `u64` 整数）；默认值 `1764000000`。
- **退出码**：`0`（向 `stdout` 输出证明 JSON）、`1`（目录读取失败）、`2`（参数或 `--epoch` 非法）。

---

### 3.11 `giftc project`

一键式工程图谱投影器：消费单文件或整个工作区目录，一次性产出 **6 轴 24 张原生内联 `<svg>` 工程图** 及 **10 份工业标准交换文件**。

- **用法**：
  ```bash
  giftc project <file-or-dir> [--out <dir> | -o <dir>]
  ```
- **选项**：
  - `--out <dir>`, `-o <dir>`：图谱输出目录；默认值 `gift_graphs`。
- **渲染策略**：优先调用系统 Graphviz `dot -Tsvg`（Wheel-First）；若环境中未安装 `dot`，自动回退至内置零依赖纯安全 SVG 渲染引擎。
- **退出码**：`0`（向 `stdout` 逐行打印全部写入的 10 份产物路径）、`1`（路径不存在或 I/O 错误）、`2`（参数错误）。
- **产物清单（固定 10 份）**：
  - `engineering_graphs.html`（含 24 张内联 `<svg>`、零 `<script>`）、`engineering_graphs.mmd`、`engineering_graphs.dot`、`engineering_graphs.json`、`c4_workspace.dsl`、`petri_net.pnml`、`sysml_v2_mbse.sysml`、`plcopen_iec61131_sfc.xml`、`cyclonedx_slsa_sbom.cdx.json`、`prod_observability_sigterm.obs.json`。

---

### 3.12 `giftc bindgen`（Zone C `HostAdapter` 与多语言 SDK 绑定生成）

为 Zone C 宿主边界与跨语言消费者生成类型化、带入站污点净化与 `catch_unwind` Panic 防火墙的绑定骨架及多语言 SDK 契约，并在生成前强制执行 `zone_c_ffi_gate` 静态门禁与 `polyglot_sdk_bindgen` 单一架构指纹校验。

- **用法**：
  ```bash
  giftc bindgen <file-or-dir> [--out <dir> | -o <dir>]
  ```
- **选项**：
  - `--out <dir>`, `-o <dir>`：绑定与 SDK 文件输出目录；默认值 `gift_sdk`。
- **退出码**：`0`（向 `stdout` 逐行输出生成的绑定文件路径）、`1`（触发 `E-ZON-*` / `E-TYP-*` 门禁违规或 I/O 失败）、`2`（参数错误）。

---

### 3.13 `giftc docs-sync`（仓库工程文档与 24 图图谱同步门禁）

将工程源码通过单一 `SemanticProjectIR` 同步更新至仓库 `docs/generated/` 目录（联合驱动 24 张独立 SVG 图谱与分目录文档索引刷新），确保工程文档与源码零漂移。

- **用法**：
  ```bash
  giftc docs-sync <dir> [--out <dir> | -o <dir>]
  ```
- **选项**：
  - `--out <dir>`, `-o <dir>`：目标仓库工程文档根目录；默认值 `docs/generated`。
- **退出码**：`0`（同步完成，向 `stdout` 输出结构化同步摘要 JSON）、`1`（解析或写入失败）、`2`（参数错误）。
- **输出 Schema**：
  ```json
  {
    "ok": true,
    "docs_dir": "docs/generated",
    "diagrams_projected": 24,
    "files_written": 32
  }
  ```

---

### 3.14 `giftc lsp`

启动基于标准输入输出（`stdin`/`stdout`）的纯安全 Rust 2024 JSON-RPC 2.0 语言服务器，采用标准 `Content-Length: N\r\n\r\n` 帧头协议与 `BTreeMap` 确定性文档存储。

- **用法**：
  ```bash
  giftc lsp
  ```
- **已支持 JSON-RPC 2.0 方法清单**：
  - 生命周期：`initialize`、`shutdown`、`exit`
  - 文档同步：`textDocument/didOpen`、`textDocument/didChange`、`textDocument/didClose`
  - 语言智能：`textDocument/hover`、`textDocument/definition`、`textDocument/formatting`
  - 服务端主动推送：`textDocument/publishDiagnostics`（0-based `line`/`col` + 规范诊断码）
- **退出码**：`0`（收到 `shutdown` + `exit` 优雅退出）、`1`（协议帧或 I/O 异常）。

---

### 3.15 `giftc spine`（6 阶段单主干编译器显式驱动）

显式调用不可绕过的 **`spine_driver` 6 阶段单主干编译管线**（`Stage 1–2 CST/Desugar/HIR` -> `Stage 3 THIR` -> `Stage 4 SSA MIR` -> `Stage 5 Wall 2 Verify & Proof Erasure` -> `Stage 6A Rust-0` / `Stage 6B gift-vm`），并以机器可解析 JSON 输出单阶段或多阶段执行回执。

- **用法**：
  ```bash
  giftc spine <check|build|run> <file.gift> [--out <dir>]
  ```
- **子模式与选项**：
  - `check <file.gift>`：执行 Stages 1–5（含 `surface_desugarer`、双向 HM 类型推断、Rémy 效应行、Maranget 穷尽性、CFG 所有权及活体 Wall 2 `GFC1` 零 `TrustHole` 核验），向 `stdout` 输出 `SpineCheckReport` JSON。
  - `build <file.gift> [--out <dir>]`：执行 Stages 1–6A，发射 `#![forbid(unsafe_code)]` Rust 2024 零分配代码并输出构建审计 JSON（含 `hot_path_zero_alloc` 与 `clones_eliminated`）；提供 `--out <dir>` 时同步写入目标目录。
  - `run <file.gift>`：执行 Stages 1–6B，在 `gift-vm` 中按静态 `wcf_upper` 燃料上界运行入口 `main()`，输出 `SpineVmRun` JSON。
- **退出码**：`0`（全阶段验证/构建/运行成功）、`1`（任一阶段触发证明级 `UnifiedDiagnostic` 或文件读取失败，人类可读诊断输出至 `stderr`）、`2`（缺少参数或未知子模式）。
- **`.gift` 实战示例**：
  ```gift
  // examples/settlement_pipe.gift
  module finance.settlement;

  fn add_fee(base: Int, fee: Int) -> Int {
      base +? fee
  }

  fn main() -> Int {
      1000 |> add_fee(25)
  }
  ```
  ```bash
  giftc spine check examples/settlement_pipe.gift
  giftc spine build examples/settlement_pipe.gift --out target/spine_settlement
  giftc spine run examples/settlement_pipe.gift
  ```
- **输出 Schema（`giftc spine run`）**：
  ```json
  {
    "entry": "main",
    "value": "Int(1025)",
    "fuel_used": 14,
    "wcf_upper": 64
  }
  ```

---

### 3.16 `giftc fuzz`（组合与人体工学 `.gift` 源码模糊测试及 3 路预言机）

执行基于确定性 `SplitMix64` 种子的语法引导 `.gift` 源码组合模糊测试器（`combinatorial_fuzzer.rs`），支持 **1,000–2,000+ 用例规模**，覆盖核心算术/循环/记录/枚举/`design` 状态机与人体工学语法糖（`|>`、`|x|`、`A | B`、`when`、`.Variant`、`{ ..base, f: v }`），并强制检验 **3 路预言机**（零 Panic、非法语料 8 前缀证明级拒绝、解析/VM/原生 Rust-0 逐比特等价）。

- **用法**：
  ```bash
  giftc fuzz [--cases <N>] [--seed <S>]
  ```
- **选项**：
  - `--cases <N>`：待生成的确定性 `.gift` 测试用例总数（`usize`）；CLI 默认值 `100`，CI Phase D 门禁推荐 `1000`，深度硬化阶段 深度加固门禁推荐 `2000`。
  - `--seed <S>`：无符号 64 位整数（`u64`）确定性 `SplitMix64` 初始种子；默认值 `0x2026_1125`（十进制 `539365669`）。相同 `(seed, cases)` 保证跨平台生成逐字节一致的语料。
- **退出码**：`0`（`panics_caught == 0` 且 `failures == 0`）、`1`（捕获任何编译器 panic、漏报非法程序或预言机分歧，报告 JSON 输出至 `stdout`）、`2`（非法参数值）。
- **实战示例**：
  ```bash
  # Phase D 1,000 用例回归门禁
  giftc fuzz --cases 1000 --seed 20261125

  # 深度硬化阶段 2,000 用例扩展回归门禁
  giftc fuzz --cases 2000 --seed 20261126
  ```
- **输出 Schema**：
  ```json
  {
    "total_cases": 1000,
    "valid_passed": 400,
    "invalid_rejected_with_diag": 600,
    "panics_caught": 0,
    "failures": 0
  }
  ```

---

### 3.17 `giftc workspace <check|build|run>`（多文件 `.gift` 拓扑工作区单主干编译器）

通过 `spine_workspace_compiler.rs` 将多个 `.gift` 源文件（或包含 `.gift` 文件的目录）按 `BTreeMap` 规范字典序加载，经 `cross_module_linker` 执行 Kahn 拓扑排序与 3 级可见性检查（`Private < PubPkg < Pub`），合并为统一单主干程序并执行静态验证、整包 `#![forbid(unsafe_code)]` Rust-0 代码生成或跨模块 `gift-vm` 执行。

- **用法**：
  ```bash
  giftc workspace <check|build|run> <dir_or_files...> [--entry <fn_name>] [--out <dir>]
  ```
- **子模式与选项**：
  - `check <dir_or_files...>`：执行跨模块拓扑排序、循环依赖检测（`E-PKG-CYCLE`）、私有项越界检测（`E-PKG-PRIVATE-ITEM`）及全工作区 Stages 1–5 验证，输出拓扑序与诊断摘要 JSON。
  - `build <dir_or_files...> [--out <dir>]`：经 Stage 6A 发射零死代码、零 `#[allow]` 抑制的整包 Rust 2024 Cargo crate（默认输出目录 `gift_ws_out`），可直接通过 `rustc --edition 2024 -C opt-level=3 -D warnings`。
  - `run <dir_or_files...> [--entry <fn_name>]`：将所有可达跨模块函数降级至统一 `gift-vm` 字节码镜像并运行指定入口函数。
  - `--entry <fn_name>`：`run` 模式下的入口函数名；默认值 `main`。
  - `--out <dir>`, `-o <dir>`：`build` 模式下的输出目录；默认值 `gift_ws_out`。
- **退出码**：`0`（多文件工作区检查/构建/运行通过）、`1`（循环导入、可见性违例、类型/证明错误或 VM 陷阱）、`2`（缺少子命令/文件参数或未知选项）。
- **多文件 `.gift` 实战示例**：
  ```gift
  // ws/types.gift
  module finance.types;
  pub type Currency = Usd | Eur | Sgd;
  pub type Payment = { amount: Int, fee: Int, currency: Currency };
  ```
  ```gift
  // ws/pricing.gift
  module finance.pricing;
  use finance.types;

  pub fn currency_bonus(c: Currency) -> Int {
      match c {
          Currency.Usd => 10,
          Currency.Eur => 20,
          Currency.Sgd => 30,
      }
  }

  pub fn net_settlement(p: Payment) -> Int {
      (p.amount -? p.fee) +? currency_bonus(p.currency)
  }
  ```
  ```gift
  // ws/main.gift
  module finance.app;
  use finance.types;
  use finance.pricing;

  pub fn main() -> Int {
      let p = Payment { amount: 1000, fee: 25, currency: Currency.Sgd };
      net_settlement(p)
  }
  ```
  ```bash
  giftc workspace check ws/
  giftc workspace build ws/types.gift ws/pricing.gift ws/main.gift --out target/finance_ws
  giftc workspace run ws/ --entry main
  ```
- **输出 Schema（`giftc workspace run`）**：
  ```json
  {
    "ok": true,
    "topo_order": ["finance.types", "finance.pricing", "finance.app"],
    "entry": "main",
    "value": "Int(1005)",
    "fuel_used": 28,
    "wcf_upper": 128
  }
  ```

---

### 3.18 `giftc audit`（`10,000 bps` Rust 2024 代码质量审计与 Wall 2 证明擦除检测）

联合驱动 `rust_codegen_quality_auditor.rs`（8 项正交代码质量门禁，满分 `10,000 bps`）与 `spine_proof_erasure_bridge.rs`（Stage 5 Wall 2 `GFC1` 证明驱动的受检算术擦除分析器），输出单一 `.gift` 源文件在 Stage 6A 产物上的定量性能、安全性与零开销证明擦除审计报告。

- **用法**：
  ```bash
  giftc audit <file.gift> [--strict]
  ```
- **选项**：
  - `--strict`：严格 CI 门禁模式。当 `quality_score_bps < 10000` 或 `violations` 非空时强制返回退出码 `1`；不带 `--strict` 时只要源码成功编译且无致命错误即返回 `0` 并在 JSON 中报告详细扣分项。
- **8 项 `1,250 bps` 审计维度**：
  1. `forbid_unsafe_present`（头部强制 `#![forbid(unsafe_code)]`）
  2. `zero_unsafe_blocks`（零 `unsafe` 块/函数）
  3. `zero_heap_alloc_on_hot_path`（热路径零 `Box::new`/`Vec::new`/`String::from`/`format!`）
  4. `zero_redundant_clones`（热路径零冗余 `.clone()`）
  5. `zero_dyn_dispatch`（零 `dyn` 虚表派发，全静态单态化）
  6. `zero_nondeterministic_hash`（零 `HashMap`/`HashSet`，仅 `BTreeMap`/`BTreeSet`）
  7. `cache_line_aligned_designs`（`design` 状态结构具备 `#[repr(C)] #[repr(align(64))]`）
  8. `release_profile_lto_fat`（`Cargo.toml` 具备 `opt-level = 3`、`lto = "fat"`、`codegen-units = 1`、`panic = "abort"`）
- **退出码**：`0`（审计完成，且 `--strict` 模式下满足 `quality_score_bps == 10000`）、`1`（编译失败、`--strict` 审计未满 `10,000 bps` 或检测到 `TrustHole`）、`2`（参数错误）。
- **`.gift` 实战示例**：
  ```gift
  // examples/escrow_vault.gift
  module phase_d.vault;

  design Vault {
      state buyer: Int = 1000;
      state escrow: Int = 0;

      on Deposit(amt: Int) when if amt <= buyer { amt > 0 } else { false } {
          buyer = buyer -? amt;
          escrow = escrow +? amt;
      }

      spec must buyer >= 0;
      spec must escrow >= 0;
      spec conserves buyer + escrow;
  }
  ```
  ```bash
  giftc audit examples/escrow_vault.gift --strict
  ```
- **输出 Schema**：
  ```json
  {
    "ok": true,
    "quality_score_bps": 10000,
    "forbid_unsafe_present": true,
    "zero_unsafe_blocks": true,
    "zero_heap_alloc_on_hot_path": true,
    "zero_redundant_clones": true,
    "zero_dyn_dispatch": true,
    "zero_nondeterministic_hash": true,
    "cache_line_aligned_designs": true,
    "release_profile_lto_fat": true,
    "violations": [],
    "proof_erasure": {
      "total_arith_sites": 2,
      "erased_sites": 2,
      "retained_checked_sites": 0,
      "wall2_certified_designs": 1,
      "erasure_ratio_bps": 10000
    }
  }
  ```

---

### 3.19 `giftc multitarget`（单主干多目标与多语言契约统一发射器）

调用 `spine_multitarget_emitter.rs` 从单一已验证 `VerifiedProofErasedMir` 与 `SemanticProjectIR` 同步发射全套生产级多目标产物，零并行前端、零跨语言契约漂移：

- **`wasm32-wasip2` WIT 组件接口**（严格遵循 `ZERO_WASI_MAX_CAPABILITIES = 5` 与 `zero_wasi_default_deny: true` 能力策略 JSON）
- **嵌入式 `#![no_std]` 核心代码**（严格证明 `PTR=4` 下 `max_stack_bytes_ptr4 <= 16_384`（16 KiB 红线）、零 `std`/`alloc`）
- **多语言 SDK 契约包**：OpenAPI 3.1 JSON（`openapi.json`）、Protobuf v3（`schema.proto`）、TypeScript 类型定义（`sdk.d.ts`）与 Python 类型存根（`sdk.pyi`）

- **用法**：
  ```bash
  giftc multitarget <file.gift> [--out <dir> | -o <dir>]
  ```
- **选项**：
  - `--out <dir>`, `-o <dir>`：多目标产物输出目录；默认值 `gift_multitarget`。
- **产物文件清单**：
  - `<out>/world.wit`（`wasm32-wasip2` Component Model WIT）
  - `<out>/wasm_policy.json`（Zero-WASI 默认拒绝能力策略）
  - `<out>/no_std_core.rs`（`#![no_std]` `#![forbid(unsafe_code)]` 核心模块）
  - `<out>/openapi.json`（OpenAPI 3.1.0 规范）
  - `<out>/schema.proto`（Protobuf `proto3` 定义）
  - `<out>/sdk.d.ts`（TypeScript 声明）
  - `<out>/sdk.pyi`（Python 类型存根）
- **退出码**：`0`（全部目标发射成功且满足 `max_stack_bytes_ptr4 <= 16384` 与能力上限，向 `stdout` 输出摘要 JSON）、`1`（前端验证失败、触发 `E-MEM-STACK-EXCEEDED` / `E-MEM-STACK-CYCLE` 或写入失败）、`2`（参数错误）。
- **实战示例**：
  ```bash
  giftc multitarget examples/escrow_vault.gift --out target/vault_bundle
  ```
- **输出 Schema**：
  ```json
  {
    "ok": true,
    "out_dir": "target/vault_bundle",
    "max_stack_bytes_ptr4": 128,
    "stack_budget_bytes": 16384,
    "zero_wasi_default_deny": true,
    "artifacts": [
      "target/vault_bundle/world.wit",
      "target/vault_bundle/wasm_policy.json",
      "target/vault_bundle/no_std_core.rs",
      "target/vault_bundle/openapi.json",
      "target/vault_bundle/schema.proto",
      "target/vault_bundle/sdk.d.ts",
      "target/vault_bundle/sdk.pyi"
    ]
  }
  ```

---

### 3.20 `giftc dst`（Wall 2 静态证明 + 5,000 步 `SplitMix64` 确定性仿真测试）

调用 `spine_design_dst_verifier.rs` 对 `.gift` 文件中的全部 `design` 状态机执行**静动态双重不变量核验**：首先通过 Stage 5 活体 Wall 2 `GFC1` 静态证明全部 `spec must`、`spec forbid` 与 N 元守恒律 `spec conserves f1 + f2 + ... + fk;`，随后使用零系统熵 `SplitMix64` 确定性调度器执行默认 `100` 种子 × `50` 步 = **`5,000` 次确定性状态迁移仿真**，确认静动态不变量 100% 一致。

- **用法**：
  ```bash
  giftc dst <file.gift> [--seeds <N>] [--steps <M>]
  ```
- **选项**：
  - `--seeds <N>`：每个 `design` 状态机运行的确定性 `SplitMix64` 随机种子数量（`usize`）；默认值 `100`。
  - `--steps <M>`：每个种子执行的连续状态迁移步数（`usize`）；默认值 `50`（默认总步数 `100 × 50 = 5,000` 步）。
- **退出码**：`0`（Stage 5 Wall 2 静态证明通过且 `all_invariants_held == true`，JSON 报告输出至 `stdout`）、`1`（静态证明失败并给出 WP 反例，或动态仿真发现不变量违例并给出精确可复现种子与迁移轨迹）、`2`（参数或数值解析错误）。
- **多方 N 元守恒 `.gift` 实战示例**：
  ```gift
  // examples/triparty_escrow.gift
  module clearing.triparty;

  design TriPartyEscrow {
      state buyer: Int = 1000;
      state escrow: Int = 0;
      state seller: Int = 0;
      state fee: Int = 0;

      on Lock(amt: Int) when if amt <= buyer { amt > 0 } else { false } {
          buyer = buyer -? amt;
          escrow = escrow +? amt;
      }

      on Settle(payout: Int, commission: Int)
          when if payout >= 0 { if commission >= 0 { payout +? commission <= escrow } else { false } } else { false }
      {
          escrow = escrow -? (payout +? commission);
          seller = seller +? payout;
          fee = fee +? commission;
      }

      spec must buyer >= 0;
      spec must escrow >= 0;
      spec must seller >= 0;
      spec must fee >= 0;
      spec conserves buyer + escrow + seller + fee;
  }
  ```
  ```bash
  giftc dst examples/triparty_escrow.gift --seeds 100 --steps 50
  ```
- **输出 Schema（`SpineDesignDstReport`）**：
  ```json
  {
    "ok": true,
    "designs_simulated": 1,
    "seeds_per_design": 100,
    "steps_per_seed": 50,
    "total_transitions_executed": 5000,
    "all_invariants_held": true,
    "dst_summary": "1 design(s), 5000 transitions, 0 invariant violations"
  }
  ```

---

### 3.21 `giftc hygiene`（全程序可达性死代码清理与零 `#[allow]` 卫生 Rust 2024 构建器）

调用 `spine_deadcode_hygiene_pass.rs`（`compile_hygienic_workspace_binary_rust0`）对单个或多个 `.gift` 源文件（或目录）执行 Stages 0–5 拓扑编译，随后以 `--entry`（默认 `main`）及全部 `design` 状态机为根集执行确定性传递闭包可达性分析：自动裁剪不可达私有函数（`FnDecl`）、记录类型（`RecordDecl`）与枚举类型（`EnumDecl`），对作用域内未被引用的局部 `let` 绑定执行 `_` 前缀卫生化，并经 `audit_zero_warning_suppression` 强制核验生成的 Rust 2024 代码头部声明 `#![forbid(unsafe_code)]` 且**零 `#[allow(...)]` / `#![allow(...)]` / `todo!()` / `unimplemented!()`**，确保产物可直接零告警通过 `rustc --edition 2024 -C opt-level=3 -D warnings`。

- **用法**：
  ```bash
  giftc hygiene <dir_or_files...> [--entry main] [--out <dir>]
  ```
- **选项**：
  - `<dir_or_files...>`：一个或多个 `.gift` 源文件路径或包含 `.gift` 文件的目录（按相对 POSIX 路径 `BTreeMap` 字典序规范化加载）。
  - `--entry <fn_name>`：全程序可达性传递闭包的根入口函数名；默认值 `main`。
  - `--out <dir>`, `-o <dir>`：可选输出目录。提供该参数时将卫生化后的 Rust 2024 Cargo crate（`Cargo.toml`、`src/lib.rs`、`src/main.rs`）写入目标目录；省略时仅在内存中完成编译与卫生审计并向 `stdout` 输出 JSON 报告。
- **退出码**：`0`（可达性裁剪与零 `#[allow]` 静态卫生审计全部通过，`zero_allow_attributes_verified == true`）、`1`（前端编译/链接失败、触发 `E-CGN-HYGIENE-AUDIT` 卫生违规或 I/O 错误）、`2`（缺少输入路径或非法选项）。
- **实战示例**：
  ```bash
  # 对多文件工作区执行内存级可达性裁剪与零 #[allow] 卫生审计
  giftc hygiene ws/ --entry main

  # 指定多个 .gift 文件并输出零告警 Rust 2024 工程目录
  giftc hygiene ws/types.gift ws/pricing.gift ws/main.gift --entry main --out target/hygienic_rust0
  ```
- **输出 Schema（`HygienePassReport`）**：
  ```json
  {
    "ok": true,
    "entry": "main",
    "out_dir": "target/hygienic_rust0",
    "reachable_functions": ["currency_bonus", "main", "net_settlement"],
    "pruned_dead_functions": ["unused_legacy_helper"],
    "reachable_records": ["Payment"],
    "pruned_dead_records": ["DeprecatedAuditRow"],
    "reachable_enums": ["Currency"],
    "pruned_dead_enums": ["LegacyStatus"],
    "unused_locals_prefixed": 1,
    "zero_allow_attributes_verified": true
  }
  ```

---

### 3.22 `giftc self-host`（零 I/O 旗舰 `examples/blueprints/` 全链路自举验证）

调用 `spine_self_host_suite.rs`（`run_spine_flagship_self_host_suite`），在**零文件系统 I/O**（全部旗舰 `.gift` 语料通过 `include_str!` 静态内嵌于二进制）条件下，对 `examples/blueprints/` 全部 4 份旗舰规范文件与 1 份 v1.0 人体工学语法糖展示程序执行端到端单主干自检：

1. `01_settlement_engine.gift`：结算引擎 6 阶段单主干编译、`10,000 bps` 代码质量审计、`GFTSPAN1`/`GFI1`/`GFC1` 线协议往返与 `gift-vm` 执行。
2. `02_verified_escrow_design.gift`：托管状态机 Stage 5 活体 Wall 2 `GFC1` 零 `TrustHole` 证明 + **5,000 步**（`100` 种子 × `50` 步）`SplitMix64` DST 仿真 + `10,000 bps` 质量审计 + 线协议往返。
3. `03_effectful_audit_pipeline.gift`：带效应行审计管线全阶段单主干核验、静态证据单态化、`10,000 bps` 质量审计与线协议往返。
4. `ergonomic_pipeline_showcase.gift`：Stage 0 人体工学语法糖（`|>`、`|v|`、`.Basic | .Plus`、`.Enterprise`、`{ ..base, tier: .Enterprise }`）全链路降级、`10,000 bps` 质量审计、线协议往返与 `gift-vm` 执行。
5. `04_adversarial_negatives.gift`：对抗性负例集验证，强制至少 `5` 个非法代码块全部以证明级 `UnifiedDiagnostic` 拒绝且零 panic。

- **用法**：
  ```bash
  giftc self-host
  ```
- **选项**：无参数子命令（零外部文件依赖、零网络/系统熵依赖；传入多余位置参数或未知选项时返回退出码 `2`）。
- **退出码**：`0`（`all_passed == true`：全部正向旗舰程序均达到 `quality_score_bps == 10000`、`wire_bundle_roundtrip_ok == true`、Wall 2 与 5,000 步 DST 零违例，且 `negative_blocks_rejected >= 5`，JSON 报告输出至 `stdout`）、`1`（任一旗舰程序或负例断言未通过，诊断与报告输出至 `stderr`）、`2`（传入了非法参数）。
- **实战示例**：
  ```bash
  # 在离线发布容器或 CI 启动前执行零 I/O 旗舰单主干自举验证
  giftc self-host
  ```
- **输出 Schema（`SpineSelfHostSuiteReport`）**：
  ```json
  {
    "positive_programs": [
      {
        "file_name": "01_settlement_engine.gift",
        "stages_passed": ["stage0_desugar", "stage1_2_cst_hir", "stage3_thir", "stage4_mir", "stage5_verify", "stage6a_rust0", "stage6b_vm"],
        "quality_score_bps": 10000,
        "vm_result": 1025,
        "wall2_designs_verified": 0,
        "dst_transitions_verified": 0,
        "wire_bundle_roundtrip_ok": true
      },
      {
        "file_name": "02_verified_escrow_design.gift",
        "stages_passed": ["stage0_desugar", "stage1_2_cst_hir", "stage3_thir", "stage4_mir", "stage5_verify", "stage5_dst", "stage6a_rust0"],
        "quality_score_bps": 10000,
        "vm_result": null,
        "wall2_designs_verified": 1,
        "dst_transitions_verified": 5000,
        "wire_bundle_roundtrip_ok": true
      },
      {
        "file_name": "03_effectful_audit_pipeline.gift",
        "stages_passed": ["stage0_desugar", "stage1_2_cst_hir", "stage3_thir", "stage4_mir", "stage5_verify", "stage6a_rust0"],
        "quality_score_bps": 10000,
        "vm_result": null,
        "wall2_designs_verified": 0,
        "dst_transitions_verified": 0,
        "wire_bundle_roundtrip_ok": true
      },
      {
        "file_name": "ergonomic_pipeline_showcase.gift",
        "stages_passed": ["stage0_desugar", "stage1_2_cst_hir", "stage3_thir", "stage4_mir", "stage5_verify", "stage6a_rust0", "stage6b_vm"],
        "quality_score_bps": 10000,
        "vm_result": 465,
        "wall2_designs_verified": 0,
        "dst_transitions_verified": 0,
        "wire_bundle_roundtrip_ok": true
      }
    ],
    "negative_blocks_rejected": 5,
    "all_passed": true
  }
  ```

---

### 3.23 `giftc perf`（活体 `rustc -O3 -D warnings` 1,000,000 步零分配 `step_in_place` 吞吐与守恒验证器）

调用 `spine_live_perf_verifier.rs`（`run_live_1m_zero_alloc_step_benchmark`），将内置规范 `.gift` `design Vault` 状态机与纯结算逻辑（`VAULT_PERF_GIFT_SOURCE`，初始守恒总额 `DEFAULT_INITIAL_BUYER_BALANCE = 1_000_000_000`）经 6 阶段单主干（`spine_build_source`）编译为 `#![forbid(unsafe_code)]` Rust 2024 产物，静态审计 `step_in_place` 热路径零堆分配禁用词（`Vec::`、`Box::`、`String::`、`.to_string()`、`.to_owned()`、`.clone()`、`format!`、`vec![`），随后在独立 RAII 临时目录中调用活体 **`rustc --edition 2024 -C opt-level=3 -D warnings`** 编译为原生基准二进制并实际执行 `iterations` 次（默认 **`1,000,000`** 步）原地状态迁移（`step_in_place`），机械核验以下 5 项硬指标：

1. **热路径零堆分配**：`hot_path_heap_allocations == 0`（静态词法审计 + 运行期 `!core::mem::needs_drop::<VaultState>()` 与 `!core::mem::needs_drop::<VaultEvent>()` 零堆所有权证明）。
2. **64 字节缓存行对齐**：`core::mem::align_of::<VaultState>() == 64`（`#[repr(C)] #[repr(align(64))]`）。
3. **守恒律逐比特精确保持**：`initial_conserved_total == final_conserved_total == 1_000_000_000`（`buyer + escrow` 零漂移，`conservation_held_bit_exact == true`）。
4. **解析闭式预言机一致**：终态 `(buyer, escrow)` 与理论闭式解逐比特一致。
5. **活体 `rustc` 零告警**：`rustc --edition 2024 -C opt-level=3 -D warnings` 退出码为 `0`（`rustc_zero_warnings == true`）。

- **用法**：
  ```bash
  giftc perf [--iterations <N>]
  ```
- **选项**：
  - `--iterations <N>`：正整数（`u64`，`>= 1`）原地 `step_in_place` 状态迁移迭代次数；默认值 `1000000`（1,000,000 步）。
  - `-h`, `--help`：输出 `giftc perf` 用法并退出（退出码 `0`）。
- **退出码**：`0`（`rustc_zero_warnings == true`、`hot_path_heap_allocations == 0`、`state_align_bytes == 64` 且 `conservation_held_bit_exact == true`，JSON 报告输出至 `stdout`）、`1`（单主干编译失败、热路径静态审计违例、活体 `rustc` 编译/运行失败或守恒律违例，错误输出至 `stderr`）、`2`（未知选项、缺少 `--iterations` 参数值或非正整数）。
- **实战示例**：
  ```bash
  # 执行默认 1,000,000 步活体 rustc -O3 -D warnings 零分配吞吐与守恒验证
  giftc perf

  # 显式指定 1,000,000 步（CI 性能与守恒回归门禁）
  giftc perf --iterations 1000000

  # 本地快速冒烟测试（100,000 步）
  giftc perf --iterations 100000
  ```
- **输出 Schema（`LiveMillionStepPerfReport`）**：
  ```json
  {
    "iterations_executed": 1000000,
    "elapsed_micros": 1842,
    "state_align_bytes": 64,
    "state_size_bytes": 64,
    "hot_path_heap_allocations": 0,
    "initial_conserved_total": 1000000000,
    "final_conserved_total": 1000000000,
    "conservation_held_bit_exact": true,
    "rustc_zero_warnings": true
  }
  ```

---

### 3.24 `giftc nostd-check`（活体 `rustc -O3 -D warnings` `#![no_std]` + `PTR=4 <= 16 KiB` 栈红线与 Rust-0 库验证器）

调用 `spine_nostd_live_verifier.rs`（`verify_live_nostd_and_rust0_source` / `verify_live_nostd_and_rust0_workspace`），对单个或多个 `.gift` 源文件（或包含 `.gift` 文件的目录，按相对 POSIX 路径 `BTreeMap` 字典序规范化加载）执行单主干多目标发射（`spine_multitarget_emitter`），并在独立 RAII 临时目录中对两份产物**同时**调用活体 **`rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings`** 进行零错误、零告警静态库编译核验：

1. **Stage 6A `#![forbid(unsafe_code)]` Rust-0 库（`lib.rs`）**：验证零 `unsafe`、零告警编译通过（`rust0_lib_compiled_clean == true`、`forbid_unsafe_verified == true`）。
2. **嵌入式 `#![no_std]` 核心库（`no_std_core.rs`）**：经 `prepare_nostd_lib_for_live_rustc` 保留根部 `#![no_std]` 与 `#![forbid(unsafe_code)]`（并移除宿主机 `--crate-type lib` 不可用的 `#[panic_handler]`），验证在零 `std`/零 `alloc` 下零告警编译通过（`nostd_lib_compiled_clean == true`、`nostd_attribute_verified == true`）。
3. **16 KiB 硬栈红线**：核验 32 位指针模型（`PTR=4`）下的静态最大栈占用 `max_stack_bytes_ptr4 <= 16_384`（`MAX_PTR4_STACK_BYTES = 16_384`，`within_16kib_stack_budget == true`）。

- **用法**：
  ```bash
  giftc nostd-check <file_or_dir...>
  ```
- **参数与选项**：
  - `<file_or_dir...>`：一个或多个 `.gift` 源文件路径，或包含 `.gift` 源文件的目录路径（目录内按相对 POSIX 路径字典序递归采集 `.gift` 文件）。
  - `-h`, `--help`：输出 `giftc nostd-check` 用法并退出（退出码 `0`）。
- **退出码**：`0`（`rust0_lib_compiled_clean && nostd_lib_compiled_clean && forbid_unsafe_verified && nostd_attribute_verified && within_16kib_stack_budget` 全部为 `true`，JSON 报告输出至 `stdout`）、`1`（前端编译失败、活体 `rustc` 报错或产生告警、缺少 `#![no_std]`/`#![forbid(unsafe_code)]`、栈占用超过 `16,384` 字节或 I/O 失败，报告/错误输出至 `stderr`）、`2`（缺少 `<file_or_dir...>` 参数或传入未知选项）。
- **实战示例**：
  ```bash
  # 单文件验证 Rust-0 库与嵌入式 #![no_std] 16 KiB 栈红线
  giftc nostd-check examples/escrow_vault.gift

  # 多文件工作区显式文件列表验证
  giftc nostd-check ws/types.gift ws/pricing.gift ws/main.gift

  # 对整个源码目录执行活体 rustc --crate-type lib -O3 -D warnings 双库门禁
  giftc nostd-check src/
  ```
- **输出 Schema（`LiveNoStdVerifyReport`）**：
  ```json
  {
    "project_name": "escrow_vault",
    "rust0_lib_compiled_clean": true,
    "nostd_lib_compiled_clean": true,
    "forbid_unsafe_verified": true,
    "nostd_attribute_verified": true,
    "max_stack_bytes_ptr4": 128,
    "within_16kib_stack_budget": true,
    "diagnostics": []
  }
  ```

---

### 3.25 `giftc cross-crate`（3 引擎跨 Crate 证明与执行等价验证器）

调用 `spine_cross_crate_kernel_bridge.rs`（`verify_three_engine_cross_crate_closure` / `run_cross_crate_differential_batch`），将核心工具链的 3 个独立工作区 crate 与活体原生 Rust 编译器闭环串联，执行端到端证明与逐比特执行等价验证：

1. **`gift-v1-frontend`（6 阶段单主干与线协议）**：执行 Stages 0–6A 完整编译（`build_and_package_wire_bundle`），完成 `GFTSPAN1`、`GFI1` 与 `GFC1` 二进制线协议封包与往返解码校验（`gfc1_wire_envelope_verified == true`），并经 `spine_stage5_verify::verify_program_spine` 生成守恒律与非负性验证条件。
2. **`gift-kernel-checker`（活体 Wall 2 `GFC1 v2` 证明内核）**：将每个 `design` 状态机与顶层 `spec` 的守恒证明 DAG 送入独立可信计算基 `gift_kernel_checker::verify_gfc1_proof`，严格拒绝任何 `GfcRule::TrustHole`（`wall2_kernel_proofs_verified >= 0`）。
3. **`gift-vm` 寄存器字节码 VM × `spine_stage6_vm` × 活体 `rustc -O3 -D warnings`（3 引擎逐比特等价）**：
   - **引擎 1（`gift-vm` crate）**：通过 `lower_main_to_vm` 构造 `Gfvm1Module` 并在 `gift_vm::vm_run`（加权燃料预算 `100,000`）上求值，得到 `gift_vm_crate_value`。
   - **引擎 2（`spine_stage6_vm`）**：通过 `spine_run_source` 在静态 `wcf_upper` 燃料上界内求值，得到 `spine_vm_value`。
   - **引擎 3（活体原生 `rustc`）**：在独立 RAII 临时目录中调用 `rustc --edition 2024 -C opt-level=3 -D warnings` 编译 Stage 6A `#![forbid(unsafe_code)]` Rust-0 产物并运行原生二进制，得到 `native_rustc_value`。
   - 强制断言 `gift_vm_crate_value == spine_vm_value == native_rustc_value`（`three_engine_bit_exact == true`）。

- **用法**：
  ```bash
  giftc cross-crate [<file.gift> | --batch <N>] [--entry main]
  ```
- **参数与选项**：
  - `<file.gift>`：单文件验证模式。读取指定 `.gift` 源文件并对其执行完整 3 引擎跨 Crate 证明与执行等价验证（与 `--batch` 互斥）。
  - `--batch <N>`：确定性批量差分验证模式。使用固定 `SplitMix64` 种子自动生成 `N`（正整数 `usize`，`>= 1`）个同时包含守恒 `design` 状态机与可执行结算 `fn main() -> Int` 的 `.gift` 程序，并逐一验证 3 引擎闭环等价（与 `<file.gift>` 互斥；省略 `<file.gift>` 与 `--batch` 时默认使用内置基准或批处理门禁）。
  - `--entry <fn_name>`：单文件模式下待比对的入口函数名（合法 ASCII Rust 标识符）；默认值 `main`。
  - `-h`, `--help`：输出 `giftc cross-crate` 用法并退出（退出码 `0`）。
- **退出码**：`0`（单文件模式下 `gfc1_wire_envelope_verified == true` 且 `three_engine_bit_exact == true`，或 `--batch <N>` 模式下 `N/N` 全部逐比特等价且零 Wall 2 失败，JSON 回执输出至 `stdout`）、`1`（前端编译失败、线协议往返失败、Wall 2 `GFC1` 证明核验拒绝、活体 `rustc` 报错/告警或 3 引擎输出分歧，错误输出至 `stderr`）、`2`（`<file.gift>` 与 `--batch` 同时传入、缺少必填参数值、`--batch` 非正整数、`--entry` 非法标识符或未知选项）。
- **实战示例**：
  ```bash
  # 单文件 3 引擎跨 Crate 证明与执行等价验证（默认入口 main）
  giftc cross-crate examples/blueprints/settlement_engine.gift

  # 指定自定义入口函数执行单文件 3 引擎闭环验证
  giftc cross-crate examples/settlement_vault.gift --entry settle_batch

  # 确定性 20 用例跨 Crate 差分批处理门禁（CI 跨 Crate 回归门禁推荐）
  giftc cross-crate --batch 20
  ```
- **输出 Schema（单文件模式：`CrossCrateVerificationReceipt`）**：
  ```json
  {
    "program_name": "settlement_vault",
    "spine_stages_passed": [
      "stage0_desugar",
      "stage1_2_cst_hir",
      "stage3_thir",
      "stage4_mir",
      "stage5_verify",
      "stage6a_rust0",
      "stage6b_vm"
    ],
    "wall2_kernel_proofs_verified": 1,
    "gfc1_wire_envelope_verified": true,
    "gift_vm_crate_value": 1025,
    "spine_vm_value": 1025,
    "native_rustc_value": 1025,
    "three_engine_bit_exact": true
  }
  ```
- **输出 Schema（批量模式：`--batch <N>`）**：
  ```json
  {
    "ok": true,
    "batch_count": 20,
    "passed_count": 20,
    "all_three_engine_bit_exact": true,
    "total_wall2_kernel_proofs_verified": 20,
    "receipts": [
      {
        "program_name": "cc_batch_20261125_0",
        "spine_stages_passed": [
          "stage0_desugar",
          "stage1_2_cst_hir",
          "stage3_thir",
          "stage4_mir",
          "stage5_verify",
          "stage6a_rust0",
          "stage6b_vm"
        ],
        "wall2_kernel_proofs_verified": 1,
        "gfc1_wire_envelope_verified": true,
        "gift_vm_crate_value": 4812,
        "spine_vm_value": 4812,
        "native_rustc_value": 4812,
        "three_engine_bit_exact": true
      }
    ]
  }
  ```

---

### 3.26 `giftc bitwidth`（N 元紧凑位宽综合与活体 `rustc` 布局核验）

从 `.gift` 源码中的 `always`/`keep`/`never` 区间不变式推导最小精确 Rust 整数位宽（`u8..i128`），发射零填充 `#[repr(C)]` 结构体并调用活体 `rustc -O3 -D warnings` 实测 `size_of` 与内存压缩率。

- **用法**：
  ```bash
  giftc bitwidth <file.gift>
  ```
- **退出码**：`0`（向 `stdout` 输出位宽核验 JSON）、`1`（文件读取或位宽综合/核验失败）、`2`（缺少 `<file.gift>`）。

---

### 3.27 `giftc pareto`（证明级帕累托支配核验）

无参运行规范 P-1 前端（`22` 关键字 `16+4+2` 预算与文法产生式计数）闭环校验与位宽帕累托压缩核验，向 `stdout` 输出结构化 JSON 报告。

- **用法**：
  ```bash
  giftc pareto
  ```
- **退出码**：`0`（核验通过）、`1`（P-1 校验或位宽综合失败）、`2`（传入了多余位置参数）。

---

### 3.28 `giftc migrate`（P-1 规范表层检查与单花括号格式化）

以 `P1CanonicalFrontend::parse_p1_cst` 校验 `<file.gift>` 是否符合 P-1 规范表层，并通过 `format_source` 向 `stdout` 输出规范化单花括号源码。

- **用法**：
  ```bash
  giftc migrate <file.gift>
  ```
- **退出码**：`0`（校验并输出规范源码，或 `-h`/`--help`）、`1`（`E-MIGRATE-FAILED` 或 `E-IO-READ`）。

---

### 3.29 `giftc smt-verify`（离线 SMT 核验与 Alethe→`GFC1` 证明帧翻译）

通过 `gift_verifier::smt_worker_pool`（支持 `z3` / `cvc5` 及确定性内存回退）执行作用域可满足性检查与 MARCO MUS 提取，并将 Alethe 证明翻译、编码及核验为 Wall 2 `GFC1` 证明帧。

- **用法**：
  ```bash
  giftc smt-verify [<query.smt2>] [--alethe <proof.alethe>] [--solver z3|cvc5] [--timeout-ms <N>] [--strict|--no-strict] [--json]
  ```
- **退出码**：`0`（验证通过）、`1`（查询/翻译/核验失败）、`2`（参数或文件读取错误）。

---

### 3.30 `giftc pkg-resolve`（`gift.lock` v2 校验、PubGrub 解析与 Zero-RCE 沙箱审计）

调用 `gift_ops::pkg_resolver` 校验 `gift.lock` v2 BLAKE3 完整性、执行 PubGrub 菱形依赖隔离解析，并对目标包目录运行 `ZeroRceBuildSandbox` 安全审计。

- **用法**：
  ```bash
  giftc pkg-resolve [<gift.lock>] [--lock <gift.lock>] [--pkg-dir <dir>] [--json]
  ```
- **退出码**：`0`（锁完整性、菱形隔离与沙箱审计全部通过）、`1`（解析或审计失败）、`2`（参数或文件读取错误）。

---

### 3.31 `giftc dst-1000`（1,000 种子确定性故障注入仿真套件）

调用 `gift_runtime_ledger::dst_1000_harness` 执行大规模多节点确定性故障注入仿真（默认 `1,000` 种子 × `64` 步），校验凭证守恒与零双花不变量并输出确定性轨迹摘要。

- **用法**：
  ```bash
  giftc dst-1000 [--seeds <N>] [--steps <M>] [--nodes <K>] [--json]
  ```
- **退出码**：`0`（全部种子通过）、`1`（发现最小反例或违例）、`2`（参数值非法）。

---

### 3.32 `giftc eval-50`（Gift-Eval-50 50 题基准清单审计）

读取并验证 `tests/eval/gift_eval_50_manifest.json`（或指定清单路径）的全部 50 题结构元数据、领域配额、DST 种子下限与分层统计。

- **用法**：
  ```bash
  giftc eval-50 [<manifest.json>] [--manifest <path>] [--json]
  ```
- **退出码**：`0`（50 题配额与元数据零错误）、`1`（配额不匹配或元数据缺项）、`2`（参数或 JSON 解析错误）。

---

### 3.33 `giftc p1-canonical`（规范 P-1 前端端到端检查）

直接调用 `P1CanonicalFrontend` 对文件或 `--inline` 源码执行 P-1 表层校验、词法/CST/HIR/MIR 栈字节统计与 Wall 2 标记核验。

- **用法**：
  ```bash
  giftc p1-canonical <file.gift> [--json]
  giftc p1-canonical --inline <source> [--json]
  ```
- **退出码**：`0`（零诊断通过）、`1`（存在 P-1 诊断错误）、`2`（参数或文件读取错误）。

---

### 3.34 `giftc compose-root`（单一装配根校验与隐藏 Cargo 工作区生成）

解析 `gift.toml`（或 JSON 清单），通过 `gift_ops::composition_root_gen::verify_port_coherence` 核验端口绑定与三区一致性，并生成 `.gift-build/Cargo.toml` 与 `src/host_bind.rs`。

- **用法**：
  ```bash
  giftc compose-root [<gift.toml>] [--manifest <gift.toml>] [--profile server|wasm|embedded|dst] [--out <dir> | -o <dir>] [--json]
  ```
- **退出码**：`0`（一致性核验通过并写出产物）、`1`（清单/端口一致性失败）、`2`（参数或 I/O 错误）。

---

### 3.35 `giftc emit-targets`（P-1 单趟多目标代码与多语言 SDK 发射）

调用 `gift_v1_frontend::p1_multitarget_codegen` 从单一 P-1 源码同步生成 `#![no_std]` 嵌入式 Rust 库、Wasm `.wit` 与宿主胶水，以及 TypeScript/Python/Go SDK（含 16 KiB 栈预算核验）。

- **用法**：
  ```bash
  giftc emit-targets <file.gift> [--out <dir> | -o <dir>] [--json]
  giftc emit-targets --inline <source> [--out <dir> | -o <dir>] [--json]
  ```
- **退出码**：`0`（栈预算满足并完成发射）、`1`（P-1 检查/降级失败或栈超限）、`2`（参数或 I/O 错误）。

---

### 3.36 `giftc replay`（`GFTREC01` 生产轨迹确定性回退与重放）

调用 `gift_runtime_ledger::gftrec01_replay::TimeTravelReplayer` 加载并验签 `GFTREC01` 轨迹，支持 `--seek <seq>` 定位、`--until-fault` 故障截停、`--verify-digest <sha256>` 摘要比对及从零重算一致性校验。

- **用法**：
  ```bash
  giftc replay <trace.gftrec01.json> [--seek <seq>] [--until-fault] [--verify-digest <sha256_hex>] [--json]
  ```
- **退出码**：`0`（重放与摘要一致）、`1`（解码/定位失败或摘要漂移）、`2`（参数或文件读取错误）。

---

### 3.37 `giftc p1-atlas`（P-1 24 图工程图谱与 HTML5 Atlas 投影）

调用 `project_p1_source_to_engineering_atlas` 将 P-1 源码投影为 24 张工程图 SVG、JSON 索引与自包含 HTML5 Engineering Atlas，并按 Zone A/B/C 汇总分布。

- **用法**：
  ```bash
  giftc p1-atlas <file.gift> [--out <dir> | -o <dir>] [--json]
  giftc p1-atlas --inline <source> [--out <dir> | -o <dir>] [--json]
  ```
- **退出码**：`0`（投影成功）、`1`（P-1 源码错误）、`2`（参数或 I/O 错误）。

---

### 3.38 `giftc lift`（既有契约向 Gift 骨架提升）

将既有 Rust 结构体、SQL DDL、OpenAPI JSON 或 Protobuf 定义提升为符合 ADR-074 规范的 Gift 源码骨架（自动生成端口桩与 `Secret` 敏感字段包装）。

- **用法**：
  ```bash
  giftc lift --from <rust|sql|openapi|proto> [--module <name>] <file>
  ```
- **退出码**：`0`（向 `stdout` 输出 Gift 骨架）、`1`（读取或提升失败）、`2`（不支持的格式或缺少路径）。

---

### 3.39 `giftc dev-fast`（`<50ms` Cranelift 与快速链接器开发配置发射）

根据宿主机操作系统与目标三元组，生成严格隔离于发布构建的 Cranelift + `mold`/`lld` 预编译 sysroot Cargo 开发配置 JSON。

- **用法**：
  ```bash
  giftc dev-fast [--os <linux|macos|windows>] [--target <triple>]
  ```
- **退出码**：`0`（向 `stdout` 输出配置 JSON）、`1`（配置生成失败）。

---

### 3.40 `giftc test-doc`（可执行文档测试块提取器）

从 `.gift` 源文件的 `///` 文档注释或 `.md` 文档中的 `gift` 围栏代码块提取可执行文档测试块，以 JSON 输出。

- **用法**：
  ```bash
  giftc test-doc <file.gift|file.md>
  ```
- **退出码**：`0`（提取成功）、`1`（读取或语法解析失败）。

---

### 3.41 `giftc fix-edition`（无损 CST 跨版本幂等迁移）

调用 `migrate_source_lossless` 对 `.gift` 源文件执行 `2026`/`2029`/`2032` 版本间的无损 CST 迁移并输出迁移报告 JSON。

- **用法**：
  ```bash
  giftc fix-edition --from <2026|2029> --to <2029|2032> <file.gift>
  ```
- **退出码**：`0`（迁移成功）、`1`（读取或迁移失败）、`2`（缺少 `<file.gift>`）。

---

### 3.42 `giftc ai-skeleton`（Token 有界 AI 符号与契约骨架生成）

按 `--max-tokens`（默认 `512`）预算提取 `.gift` 源码的紧凑符号与契约骨架摘要 JSON，供外部 Agent 与 LLM 低成本检索。

- **用法**：
  ```bash
  giftc ai-skeleton [--max-tokens <N>] <file.gift>
  ```
- **退出码**：`0`（生成成功）、`1`（文件读取失败）、`2`（缺少 `<file.gift>`）。

---

### 3.43 `giftc mutation-gate`（TCB 针对性变异测试门禁策略）

输出并评估 TCB 针对性变异测试默认规范（85% 击杀率下限）为结构化 JSON。

- **用法**：
  ```bash
  giftc mutation-gate
  ```
- **退出码**：`0`（成功输出策略 JSON）、`1`（序列化失败）。

---

### 3.44 `giftc eject-workspace`（零供应商锁定三区 Rust 2024 Cargo 工作区弹射）

调用 `gift_v1_frontend::p1_rust0_workspace_emitter` 生成包含 `core_domain`（Zone A `#![no_std]` 零外部依赖）、`app_workflow`（Zone B）与 `host_runtime`（Zone C 按效应裁剪依赖）的完整 Rust 2024 Cargo 工作区，并通过 `verify_workspace_zone_dag` 静态验证三区无环依赖图与零 Gift 供应商锁定。

- **用法**：
  ```bash
  giftc eject-workspace [--name <project>] [--effect <name>]... [--out <dir>]
  ```
- **选项**：
  - `--name <project>`（或位置参数 `<project>`）：工作区项目名；默认值 `gift_ejected_app`。
  - `--out <dir>`：可选输出目录；提供时按字典序写出全部工作区文件，省略时仅在内存中生成与验证并输出 JSON 摘要。
  - `--effect <name>`：可重复指定激活的 Zone C 效应（如 `clock`、`http`、`db`），自动裁剪宿主依赖。
- **退出码**：`0`（生成与 DAG 验证通过，向 `stdout` 输出摘要 JSON）、`1`（规范校验、DAG 验证或文件写出失败）、`2`（未知选项或参数错误）。

---

### 3.45 `giftc lift-repo`（多语言仓库三区扫描与语义提升）

调用 `scan_directory_on_disk` 对外部多语言代码仓库（支持 Rust、Go、TypeScript、Python、C/C++）执行三区分类扫描（Zone A 纯核 / Zone B 端口编排 / Zone C 宿主边界）；当指定 `--out <dir>` 时，通过 `lift_source_to_gift` 将全部 Zone A/B 单元语义提升为 `.gift` 源码文件并统计生成的 `decide` 洞数量。

- **用法**：
  ```bash
  giftc lift-repo <repo_dir> [--out <dir>] [--json]
  ```
- **选项**：
  - `--out <dir>`：可选输出目录；提供时按原相对路径将 Zone A/B 单元写出为 `.gift` 源文件。
  - `--json`：以结构化 JSON 输出扫描报告；省略时向 `stdout` 输出 Markdown 报告。
- **退出码**：`0`（扫描与可选提升完成，或 `-h`/`--help`）、`1`（目录扫描或文件读写失败）、`2`（缺少 `<repo_dir>` 或未知选项）。

---

### 3.46 `giftc compare-repo`（影子差分验证语料评估与记分卡）

读取包含项目名、影子差分用例集与代码度量（LOC、Token 数、分支数）的语料 JSON，调用 `evaluate_shadow_corpus` 核验旧实现与 Gift Rust-0 输出的一致性及静态缺陷拦截情况，并以 Markdown 记分卡或 JSON 格式输出评估结论。

- **用法**：
  ```bash
  giftc compare-repo <corpus_json> [--json]
  ```
- **选项**：
  - `--json`：以结构化 JSON 输出差分评估报告；省略时输出 Markdown 记分卡。
- **退出码**：`0`（`verdict_pass == true`，或 `-h`/`--help`）、`1`（`verdict_pass == false`、文件读取或 JSON 解析失败）、`2`（缺少 `<corpus_json>` 或未知选项）。

---

### 3.47 `giftc remap-trace`（双向源映射堆栈与火焰图回映）

加载 `BidirectionalSourceMap` 双向源映射 JSON 文件，将 Rust-0 运行期 Panic 堆栈（`remap_panic_backtrace`）或性能分析折叠火焰图（`remap_folded_flamegraph`）回映至对应的 `.gift` 源码文件路径与行列跨度。

- **用法**：
  ```bash
  giftc remap-trace --map <sourcemap.json> [--flamegraph] <trace_file>
  ```
- **选项**：
  - `--map <sourcemap.json>`：必填，双向源映射 JSON 文件路径。
  - `--flamegraph`：将 `<trace_file>` 按折叠火焰图格式回映；省略时默认按 Panic 堆栈文本回映。
- **退出码**：`0`（回映结果输出至 `stdout`，或 `-h`/`--help`）、`1`（文件读取或源映射解析失败）、`2`（缺少 `--map`/`<trace_file>` 或未知选项）。

---

### 3.48 `giftc smt-check`（外部 SMT-LIB2 脚本发射与反例反译）

读取 `SmtQuerySpec` JSON 规范文件，按指定求解器方言（`z3`、`cvc5` 或 `alt-ergo`）调用 `emit_smtlib2_script` 发射标准 SMT-LIB2 查询脚本；若同时传入 `--response <stdout.txt>`，则调用 `translate_smt_response` 将外部求解器标准输出反译为绑定至 `.gift` 源码变量的反例诊断 JSON。

- **用法**：
  ```bash
  giftc smt-check --query <spec.json> [--backend <z3|cvc5|alt-ergo>] [--response <stdout.txt>]
  ```
- **选项**：
  - `--query <spec.json>`：必填，`SmtQuerySpec` JSON 文件路径。
  - `--backend <z3|cvc5|alt-ergo>`：目标 SMT 求解器方言；默认值 `z3`。
  - `--response <stdout.txt>`：可选，外部求解器标准输出文件；提供时输出源级反例反译 JSON，省略时输出 SMT-LIB2 脚本。
- **退出码**：`0`（脚本发射或反例反译成功，或 `-h`/`--help`）、`1`（文件读取或 JSON 解析失败）、`2`（缺少 `--query`、不支持的求解器或参数错误）。

---

## 4. CI/CD 生产集成示例

### 4.1 GitHub Actions 完整安全与合规门禁（Phase D/D+ 全链路）

```yaml
name: Gift v1.0 Engineering, Codegen Quality & Security Gate

on:
  push:
    branches: [main]
  pull_request:

jobs:
  gift-verify-pipeline:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: 1. Toolchain 7-Crate & Zero-I/O Flagship Self-Host Verification
        run: |
          giftc doctor
          giftc self-host

      - name: 2. Canonical Format & Workspace Lock Check
        run: |
          for f in $(find src examples -name '*.gift' | sort); do
            giftc fmt "$f" --check
          done
          test -f gift.toml && giftc workspace gift.toml || true

      - name: 3. Deep 6-Pass Static Analysis (SARIF 2.1.0) & Multi-File Workspace Check
        run: |
          mkdir -p reports/sarif
          giftc check src/main.gift --deep --sarif > reports/sarif/main.sarif.json
          giftc workspace check src/

      - name: 4. Upload SARIF to GitHub Code Scanning
        if: always()
        uses: github/codeql-action/upload-sarif@v3
        with:
          sarif_file: reports/sarif/main.sarif.json

      - name: 5. 10,000 bps Rust 2024 Codegen Quality & Wall 2 Proof-Erasure Audit
        run: giftc audit src/main.gift --strict

      - name: 6. Wall 2 Static Proof + 5,000-Step Design DST
        run: giftc dst src/main.gift --seeds 100 --steps 50

      - name: 7. 1,000-Case Combinatorial & Ergonomic 3-Way Oracle Fuzz Gate
        run: giftc fuzz --cases 1000 --seed 20261125

      - name: 8. Multi-Target, Live no_std <= 16 KiB, 1M-Step Zero-Alloc Perf & Repro Attestation
        run: |
          giftc multitarget src/main.gift --out target/gift_multitarget
          giftc nostd-check src/
          giftc perf --iterations 1000000
          giftc cross-crate --batch 20
          giftc workspace build src/ --out target/gift_rust0
          giftc hygiene src/ --entry main --out target/gift_hygienic_rust0
          giftc repro . --epoch "${SOURCE_DATE_EPOCH:-1764000000}" > reports/repro_attestation.json

      - name: 9. 24-Diagram Engineering Atlas & Zero-Drift Docs Sync
        run: giftc docs-sync . --out docs/generated
```

### 4.2 本地 Git `pre-commit` 快速门禁钩子

```bash
#!/usr/bin/env bash
set -euo pipefail

STAGED_GIFT=$(git diff --cached --name-only --diff-filter=ACM | grep '\.gift$' || true)
[ -z "$STAGED_GIFT" ] && exit 0

for file in $STAGED_GIFT; do
  giftc fmt "$file" --check
  giftc spine check "$file" >/dev/null
  giftc audit "$file" --strict >/dev/null
done
```

---

## 5. 规范交叉引用

6 阶段单主干编译器架构、诊断宪法与证据分层详见 [`SINGLE_SPINE_COMPILER_SPEC.md`](../architecture/SINGLE_SPINE_COMPILER_SPEC.md) 与 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)。
