# `giftc` 工作区、多目标投影与运维子命令参考

- **所属总纲**：[`CLI_REFERENCE.md`](../CLI_REFERENCE.md)（全局语法、输入限流与标准退出码）
- **姊妹分册**：[`core_commands.md`](./core_commands.md) · [`analysis_and_interop.md`](./analysis_and_interop.md)
- **覆盖子命令（13 项，含 `workspace` 双模式共 14 节）**：`workspace`（清单校验 / 多文件单主干）、`repro`、`pkg-resolve`、`compose-root`、`eject-workspace`、`project`、`docs-sync`、`bindgen`、`multitarget`、`emit-targets`、`replay`、`dev-fast`、`fix-edition`

---

## 1. 工作区管理、依赖解析与构建复现

### 1.1 `giftc workspace <gift.toml>`（工作区清单与离线锁文件校验）

解析并校验 `gift.toml` 多包工作区清单，扫描同级 `src/*.gift` 源文件并生成/核验确定性离线锁文件摘要（`GiftLockfile`）。如需对多文件 `.gift` 工作区执行单主干拓扑编译、Rust-0 构建或 `gift-vm` 跨模块执行，请参见 **§1.2 `giftc workspace <check|build|run>`**。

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

### 1.2 `giftc workspace <check|build|run>`（多文件 `.gift` 拓扑工作区单主干编译器）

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

### 1.3 `giftc repro`（可复现构建证明）

递归采集目录下所有 `gift.toml` 与 `.gift` 源文件（按相对 POSIX 路径 `BTreeMap` 字典序规范化），生成确定性可复现构建证明（`ReproBuildAttestation`）。

- **用法**：
  ```bash
  giftc repro <dir> [--epoch <N>]
  ```
- **选项**：
  - `--epoch <N>`：确定性构建时间戳（`SOURCE_DATE_EPOCH` 等价 `u64` 整数）；默认值 `1764000000`。
- **退出码**：`0`（向 `stdout` 输出证明 JSON）、`1`（目录读取失败）、`2`（参数或 `--epoch` 非法）。

---

### 1.4 `giftc pkg-resolve`（`gift.lock` v2 校验、PubGrub 解析与 Zero-RCE 沙箱审计）

调用 `gift_ops::pkg_resolver` 校验 `gift.lock` v2 BLAKE3 完整性、执行 PubGrub 菱形依赖隔离解析，并对目标包目录运行 `ZeroRceBuildSandbox` 安全审计。

- **用法**：
  ```bash
  giftc pkg-resolve [<gift.lock>] [--lock <gift.lock>] [--pkg-dir <dir>] [--json]
  ```
- **退出码**：`0`（锁完整性、菱形隔离与沙箱审计全部通过）、`1`（解析或审计失败）、`2`（参数或文件读取错误）。

---

### 1.5 `giftc compose-root`（单一装配根校验与隐藏 Cargo 工作区生成）

解析 `gift.toml`（或 JSON 清单），通过 `gift_ops::composition_root_gen::verify_port_coherence` 核验端口绑定与三区一致性，并生成 `.gift-build/Cargo.toml` 与 `src/host_bind.rs`。

- **用法**：
  ```bash
  giftc compose-root [<gift.toml>] [--manifest <gift.toml>] [--profile server|wasm|embedded|dst] [--out <dir> | -o <dir>] [--json]
  ```
- **退出码**：`0`（一致性核验通过并写出产物）、`1`（清单/端口一致性失败）、`2`（参数或 I/O 错误）。

---

### 1.6 `giftc eject-workspace`（零供应商锁定三区 Rust 2024 Cargo 工作区弹射）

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

## 2. 多目标发射、绑定生成与文档投影

### 2.1 `giftc project`（6 轴 24 图工程图谱投影器）

消费单文件或整个工作区目录，一次性产出 **6 轴 24 张原生内联 `<svg>` 工程图** 及 **10 份工业标准交换文件**。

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

### 2.2 `giftc docs-sync`（仓库工程文档与 24 图图谱同步门禁）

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

### 2.3 `giftc bindgen`（Zone C `HostAdapter` 与多语言 SDK 绑定生成）

为 Zone C 宿主边界与跨语言消费者生成类型化、带入站污点净化与 `catch_unwind` Panic 防火墙的绑定骨架及多语言 SDK 契约，并在生成前强制执行 `zone_c_ffi_gate` 静态门禁与 `polyglot_sdk_bindgen` 单一架构指纹校验。

- **用法**：
  ```bash
  giftc bindgen <file-or-dir> [--out <dir> | -o <dir>]
  ```
- **选项**：
  - `--out <dir>`, `-o <dir>`：绑定与 SDK 文件输出目录；默认值 `gift_sdk`。
- **退出码**：`0`（向 `stdout` 逐行输出生成的绑定文件路径）、`1`（触发 `E-ZON-*` / `E-TYP-*` 门禁违规或 I/O 失败）、`2`（参数错误）。

---

### 2.4 `giftc multitarget`（单主干多目标与多语言契约统一发射器）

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

### 2.5 `giftc emit-targets`（P-1 单趟多目标代码与多语言 SDK 发射）

调用 `gift_v1_frontend::p1_multitarget_codegen` 从单一 P-1 源码同步生成 `#![no_std]` 嵌入式 Rust 库、Wasm `.wit` 与宿主胶水，以及 TypeScript/Python/Go SDK（含 16 KiB 栈预算核验）。

- **用法**：
  ```bash
  giftc emit-targets <file.gift> [--out <dir> | -o <dir>] [--json]
  giftc emit-targets --inline <source> [--out <dir> | -o <dir>] [--json]
  ```
- **退出码**：`0`（栈预算满足并完成发射）、`1`（P-1 检查/降级失败或栈超限）、`2`（参数或 I/O 错误）。

---

## 3. 轨迹回放与开发运维工具

### 3.1 `giftc replay`（`GFTREC01` 生产轨迹确定性回退与重放）

调用 `gift_runtime_ledger::gftrec01_replay::TimeTravelReplayer` 加载并验签 `GFTREC01` 轨迹，支持 `--seek <seq>` 定位、`--until-fault` 故障截停、`--verify-digest <sha256>` 摘要比对及从零重算一致性校验。

- **用法**：
  ```bash
  giftc replay <trace.gftrec01.json> [--seek <seq>] [--until-fault] [--verify-digest <sha256_hex>] [--json]
  ```
- **退出码**：`0`（重放与摘要一致）、`1`（解码/定位失败或摘要漂移）、`2`（参数或文件读取错误）。

---

### 3.2 `giftc dev-fast`（`<50ms` Cranelift 与快速链接器开发配置发射）

根据宿主机操作系统与目标三元组，生成严格隔离于发布构建的 Cranelift + `mold`/`lld` 预编译 sysroot Cargo 开发配置 JSON。

- **用法**：
  ```bash
  giftc dev-fast [--os <linux|macos|windows>] [--target <triple>]
  ```
- **退出码**：`0`（向 `stdout` 输出配置 JSON）、`1`（配置生成失败）。

---

### 3.3 `giftc fix-edition`（无损 CST 跨版本幂等迁移）

调用 `migrate_source_lossless` 对 `.gift` 源文件执行 `2026`/`2029`/`2032` 版本间的无损 CST 迁移并输出迁移报告 JSON。

- **用法**：
  ```bash
  giftc fix-edition --from <2026|2029> --to <2029|2032> <file.gift>
  ```
- **退出码**：`0`（迁移成功）、`1`（读取或迁移失败）、`2`（缺少 `<file.gift>`）。

---

## 4. 规范交叉引用

- 返回 CLI 总纲：[`CLI_REFERENCE.md`](../CLI_REFERENCE.md)
- 架构与装配规范：[`SINGLE_SPINE_COMPILER_SPEC.md`](../../architecture/SINGLE_SPINE_COMPILER_SPEC.md) · [`ARCHITECTURE_STANDARD.md`](../../architecture/ARCHITECTURE_STANDARD.md)
