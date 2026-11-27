# `giftc` 核心编译、运行与开发子命令参考

- **所属总纲**：[`CLI_REFERENCE.md`](../CLI_REFERENCE.md)（全局语法、输入限流与标准退出码）
- **姊妹分册**：[`workspace_and_ops.md`](./workspace_and_ops.md) · [`analysis_and_interop.md`](./analysis_and_interop.md)
- **覆盖子命令（11 项）**：`check`、`run`、`build`、`fmt`、`doc`、`verify`、`doctor`、`test`、`lsp`、`migrate`、`spine`

---

## 1. 核心编译、运行与开发子命令

### 1.1 `giftc check`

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

### 1.2 `giftc run`

解析、静态检查 `.gift` 文件，将 `main()` 降级为 `gift-vm` 寄存器字节码，并在严格加权燃料预算内执行。

- **用法**：
  ```bash
  giftc run <file.gift> [--fuel <N>]
  ```
- **选项**：
  - `--fuel <N>`：无符号 64 位整数（`u64`）加权燃料预算；默认值 `DEFAULT_FUEL = 100000`。
- **退出码**：`0`（正常停机，向 `stdout` 输出单行 `i128` 返回值）、`1`（解析/检查/降级失败，或运行期错误 `E-VM-FUEL` / `E-VM-OVERFLOW` / `E-VM-PC`）、`2`（参数或 `--fuel` 非法）。

---

### 1.3 `giftc build`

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

### 1.4 `giftc fmt`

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

### 1.5 `giftc doc`

从 `.gift` 源码及 `///` 文档注释提取结构化接口说明，生成确定性 Markdown 与 HTML API 文档。

- **用法**：
  ```bash
  giftc doc <file.gift> [--out <dir> | -o <dir>]
  ```
- **选项**：
  - `--out <dir>`, `-o <dir>`：文档输出目录；默认值 `gift_docs`。
- **退出码**：`0`（向 `stdout` 打印生成的 `<out>/<module_name>.md` 与 `<out>/<module_name>.html` 路径）、`1`（读取或写入失败）、`2`（参数错误）。

---

### 1.6 `giftc verify`

使用独立 Wall 2 可信计算基（`gift-kernel-checker`）离线核验 `GFC1 v2` 证明 DAG JSON 文件。

- **用法**：
  ```bash
  giftc verify <proof.gfc1.json>
  ```
- **安全保证**：严格核验 `magic == GFC1_V2_MAGIC`、前提引用、推理规则合法性及目标公式一致性；无条件拒绝任何包含 `GfcRule::TrustHole` 的证明（返回 `E-GFC1-VERIFY`）。
- **退出码**：`0`（向 `stdout` 输出核验回执 JSON）、`1`（`E-GFC1-PARSE` 或 `E-GFC1-VERIFY`）、`2`（参数数量不为 1）。

---

### 1.7 `giftc doctor`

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

### 1.8 `giftc test`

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

### 1.9 `giftc lsp`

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

### 1.10 `giftc migrate`（P-1 规范表层检查与单花括号格式化）

以 `P1CanonicalFrontend::parse_p1_cst` 校验 `<file.gift>` 是否符合 P-1 规范表层，并通过 `format_source` 向 `stdout` 输出规范化单花括号源码。

- **用法**：
  ```bash
  giftc migrate <file.gift>
  ```
- **退出码**：`0`（校验并输出规范源码，或 `-h`/`--help`）、`1`（`E-MIGRATE-FAILED` 或 `E-IO-READ`）。

---

### 1.11 `giftc spine`（6 阶段单主干编译器显式驱动）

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

## 2. 规范交叉引用

- 返回 CLI 总纲：[`CLI_REFERENCE.md`](../CLI_REFERENCE.md)
- 架构与编译器规范：[`SINGLE_SPINE_COMPILER_SPEC.md`](../../architecture/SINGLE_SPINE_COMPILER_SPEC.md) · [`ARCHITECTURE_STANDARD.md`](../../architecture/ARCHITECTURE_STANDARD.md)
