> **语言**: [English](../../../../reference/CLI_REFERENCE.md) | **简体中文**

# Gift CLI 参考（`v0.2.0`）

[`giftc`](../../../../../bin/giftc/src/main.rs)、[`gift-verifier`](../../../../../bin/gift-verifier/src/main.rs) 与 [`gift-ops`](../../../../../bin/gift-ops/src/main.rs) 的命令、目标与参数参考。`just docs-check` 会对照调度源码校验命令键、目标键、构建目标别名、默认文件名以及核验器选项键和别名；行为描述已对照相应实现复核。规范性设计契约见 [Clean Spec §08](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md)。

## 1. 编译器 CLI（`giftc`）

全局选项：`--help` / `-h` / `help`、`--version` / `-V`。非零退出（`ExitCode::FAILURE`）会向 `stderr` 打印 `error: <reason>`。

<a id="giftc-commands"></a>

| 子命令 | 精确语法与参数 | `bin/giftc/src/main.rs` 中的行为 |
| --- | --- | --- |
| `build` | `giftc build <file.gift> [-o <path>] [--target <id>] [--wasm] [--no-opt] [--verify-diff]` | 通过共享前端与 IR 优化器（除非传入 `--no-opt`）执行编译。默认目标为 `elf64`，传入 `--wasm` 时默认目标切换为 `wasm`。`-o <path>` 的父目录必须存在。`--verify-diff` 在 100,000 步预算内比对优化前后 `UpqVm` 返回值与标准输出（传入 `--no-opt` 时跳过）。在 Unix 上，CLI 会为直接生成的 ELF、AArch64 Mach-O 与 `cranelift-exe` 产物设置权限 `0o755`。 |
| `check` | `giftc check <file.gift> [--verify] [--emit-gfc3 <out.gfc3>]` | 依次执行词法 -> LL(1) 解析 -> 降级 -> 类型检查 -> 逐函数内存与效应检查。传入 `--verify` 或 `--emit-gfc3` 时额外运行演示义务核验（`verify_module`），并按需写出绑定至 `sha256(src)` 的 `GFC3` 文件。 |
| `run` | `giftc run <file.gift> [--allow-net] [--allow-fs] [--allow-clock] [--allow-env] [--allow-ai]` | 从默认全拒的 `CapabilityGate::deny_all()` 起步，在确定性 `UpqVm` 中执行编译后的 `UpqModule`，仅授予显式传入的 `--allow-*` 能力标志。输出 `stdout`、`exit=<n>` 与 `steps=<n>`。 |
| `verify` | `giftc verify <file.gift> [--emit-gfc3 <out.gfc3>]` | 始终运行前端 + 演示义务检查 + 绑定至 `sha256(src)` 的 `GFC3-v1` 证明生成（可通过 `--emit-gfc3` 写出）。精确声称边界见 [TRUST_BOUNDARY.md](../../TRUST_BOUNDARY.md) 与 `GAP-V3-01`。 |
| `doctor` | `giftc doctor` | 在全部 9 个已链接的编译器/运行时子系统（`gift-ir` 16B `UpqNode`、`gift-syntax`、`gift-typeck`、`gift-mem`、`gift-effect`、`gift-verify`、`gift-codegen` ELF64/PE64/Wasm、`gift-runtime` `UpqVm`、`gift-lsp` MCP）上执行内存冒烟检查。 |
| `test` | `giftc test` | 在两个以相同种子（`2026`）初始化的 `SimRuntime` 实例间运行内置 Tier-2 DST `GFTREC01` 确定性一致性自检。（工作区 Cargo 测试请使用 `just test`。） |
| `fmt` | `giftc fmt <file.gift> [--write \| -w] [--check]` | 使用规范格式化器格式化源码。`--check` 在格式不一致时失败；`--write` / `-w` 原地写回规范格式输出。 |
| `doc` | `giftc doc <file.gift>` | 提取模块文档注释（`//!`）、条目文档注释（`///`）与文档测试，渲染为 Markdown 输出。 |
| `lint` | `giftc lint <file.gift>` | 运行 `LintEngine::default()` 静态检查并报告告警/发现计数。 |
| `fix` | `giftc fix <file.gift> [--write \| -w]` | 规范格式化源码（除非传入 `--write` / `-w`，否则为 `dry-run`），并报告修复前后的 lint 发现计数。 |
| `lsp` | `giftc lsp [--stdio]` | 在未附带额外参数或传入 `--stdio` 时运行 JSON-RPC stdio LSP 3.17 守护进程（`serve_lsp`）。 |
| `debug` | `giftc debug --dap [--program <path>] \| --self-test` | 运行 Debug Adapter Protocol（DAP）stdio 服务器（`--dap`，可选 `--program <path>`），或执行内置 5 请求 DAP 环回自检（`--self-test`）。 |
| `pkg` | `giftc pkg [init \| lock \| check] [dir]` | `init`：写入最小 `gift.toml`（`edition = "2026"`）；`lock`：使用 SHA-256 对 `gift.toml` 求哈希并写入 `gift.lock`；`check`（默认，目录 `.`）：报告 `gift.toml` / `gift.lock` 是否存在。 |
| `compat-check` | `giftc compat-check <baseline.gift> <candidate.gift>` | 检查公共函数签名兼容性：报告被移除符号、参数数量变化及返回类型变更。 |
| `bindgen` | `giftc bindgen [--lang rust\|ts\|typescript\|py\|python\|wit] <file.gift> [-o <path>]` | 生成宿主互操作绑定（默认 `rust`），写入 `-o <path>` 或打印至标准输出。 |
| `eject` | `giftc eject <file.gift> [-o <out_dir>] [optional Zone C ecosystem-crate flag]` | 弹出三区 Rust 2024 工作区（`core_domain/`、`app_workflow/`、`host_runtime/`，默认目录 `ejected_rust0/`）。发射器消费编译器推导的范围信息，CLI 对生成的领域源码执行审计。传入可选 Zone C 生态 crate 标志会将精选 Zone C 依赖追加至 `host_runtime/Cargo.toml`。共享解析器接受 `--lang` 并在状态输出中回显其值；对所有接受值均输出 Rust 工作区。 |
| `mcp` | `giftc mcp [--stdio \| <file.gift> [symbol]]` | `--stdio`：运行按行分隔的 JSON-RPC MCP 服务器；`<file.gift>`：返回文档检查 JSON；`<file.gift> <symbol>`：返回符号悬停 JSON。 |
| `inspect` | `giftc inspect <file.gift>` | 打印 IR 计数（`fn`、`block`、`UpqNode`）、优化器统计、George–Appel IRC 命中率/溢出/合并传送、Pettis–Hansen 热点/冷块、编译器推导范围记录（Wall 1）及 `PersistedCps` 帧分析。独立核验器另有下方专属入口。 |

### 构建目标（`#build-targets`）

<a id="build-targets"></a>

| 规范 ID（`--target`） | 接受的别名 | 默认输出文件名 | 后端特性与说明 |
| --- | --- | --- | --- |
| `elf64` | `elf64`, `linux-x86_64` | `a.out` | 直接生成 Linux x86-64 ELF64 可执行文件 |
| `pe64` | `pe64`, `win64` | `a.exe` | 直接生成 Windows x86-64 PE32+ 可执行文件 |
| `aarch64` | `aarch64`, `aarch64-elf64`, `linux-aarch64` | `a.aarch64.out` | 直接生成 Linux AArch64 ELF64 可执行文件 |
| `aarch64-macho64` | `aarch64-macho64`, `macho64`, `macos-arm64` | `a.macho64` | 直接生成 macOS ARM64 Mach-O64 可执行文件 |
| `riscv64-elf64` | `riscv64-elf64`, `riscv64`, `rv64` | `a.riscv64.out` | 直接生成 Linux RISC-V 64 ELF64 可执行文件 |
| `wasm` | `wasm`, `wasm32` | `a.wasm` | 直接生成 Wasm32 1.0 二进制文件（默认启用 `wasm-wheels` 验证输出） |
| `spirv` | `spirv`, `spv` | `a.spv` | 直接生成 SPIR-V 1.6 计算着色器二进制文件 |
| `rust0` | `rust0` | `a_rust0.rs` | 单 crate Rust 2024 源码；发射时在适用处消费[编译器推导范围证据](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary)。 |
| `cranelift` | `cranelift`, `cranelift-x86_64` | `a.cranelift.o` | Cranelift x86-64 Linux ELF64 可重定位目标文件（默认启用 `cranelift-backend`） |
| `cranelift-aarch64` | `cranelift-aarch64` | `a.cranelift.a64.o` | Cranelift AArch64 Linux ELF64 目标文件（在非 AArch64 宿主或完整交叉构建上需要 `--features cranelift-cross`） |
| `cranelift-riscv64` | `cranelift-riscv64` | `a.cranelift.rv64.o` | Cranelift RISC-V 64 Linux ELF64 目标文件（需要 `--features cranelift-cross`） |
| `cranelift-exe` | `cranelift-exe` | `a.cranelift.out` | 使用 `CC`（默认为 `cc`）将 Cranelift 目标文件链接为宿主平台的原生可执行文件（默认启用 `cranelift-backend`）。在 Windows 上使用 `-o <name>.exe` 可直接运行产物。 |

## 2. 独立 Wall-2 核验器 CLI（`gift-verifier`）

<a id="gift-verifier-options"></a>

| 选项 | 别名 | 参数 | 行为 |
| --- | --- | --- | --- |
| `--help` | `-h` | — | 打印用法。 |
| `--version` | `-V` | — | 打印 crate 版本。 |
| `--gates` | — | — | 列出门禁分配及其对应检查器。 |
| `--self-test` | — | — | 在内置夹具上运行嵌入式 GFC3 证书、微内核与裁决多路复用器自检。 |
| `--verify-gfc3` | — | `<path>` | 执行 Gate 1 并通过裁决多路复用器汇总回执。需要 `--artifact` 或 `--artifact-sha256`。 |
| `--verify-zone-a` | — | `<path>` | 经由 `gift-mk-src-za`（`verify_zone_a_raw_bytes`）核验原始 Zone A Rust-0 源码字节并报告证据与 SHA-256。不可与 `--verify-gfc3` 参数混用。 |
| `--artifact` | — | `<file>` | 配合 `--verify-gfc3` 使用，对调用方提供的文件计算哈希以完成输入绑定；与 `--artifact-sha256` 互斥。 |
| `--artifact-sha256` | — | `<hex64>` | 配合 `--verify-gfc3` 使用，采用调用方提供的 SHA-256 摘要完成输入绑定；与 `--artifact` 互斥。 |

## 3. 运维 CLI（`gift-ops`）

实现于 [`bin/gift-ops/src/main.rs`](../../../../../bin/gift-ops/src/main.rs)（支持 `--help`/`-h`、`--version`/`-V`）。**诚实范围**：当前演练内置样本注册表与样本指标（`GAP-V3-04`）：

<a id="gift-ops-commands"></a>

| 子命令 | 支持的参数 | 输出 / 演练行为 |
| --- | --- | --- |
| `pkg` | *（无）* | 在样本注册表上运行 MVS 并打印 `gfcas2_lock_digest` |
| `sysroot` | `[--target <triple>] [--std-count <n>]` | 核验离线 ABI sysroot 键（默认：`x86_64-unknown-linux-gnu`、`std_count = 58`） |
| `ddc` | *（无）* | 检查规范样本摘要上的 6 路 DDC 一致性 |
| `publish` | `[--pkg <name>]` | 生成样本内容寻址发布回执（默认 `gift-workspace`） |
| `pitr` | *（无）* | 运行 GDPR PITR 墓碑擦除重放门禁并打印擦除后 Merkle 根 |
| `chaos` | *（无）* | 执行 3 个合成故障注入场景（`gftrec01-wal-truncation`、`ambiguous-halt-partition`、`disk-full-checkpoint`） |
| `telemetry` | `[--format prometheus\|prom\|otlp\|json\|metrics\|sre]` | 导出样本存活/就绪/DDC 指标（默认 `prometheus`） |
| `sbom` | `[--format spdx\|cyclonedx] [--root <name>]` | 为样本注册表输出确定性 JSON SBOM（默认 `spdx`、根包 `gift-workspace`） |
| `calibrate` | *（无）* | 以纳秒为单位报告样本延迟 min/p50/p95/p99/max/mean |
| `doctor` | `[--format text\|json]` | 运行二进制版本、TCB 态势与确定性哈希自检（默认 `text`） |
| `probe` | `[--path /livez\|/readyz\|/metrics] [--boot] [--pending-shred] [--draining] [--deadlock]` | 渲染 Kubernetes `/livez`、`/readyz` 或 Prometheus `/metrics` HTTP 探针输出（默认 `/readyz`） |
| `replay` | *（无）* | 核验确定性 `GFTREC01` 飞行记录器帧并运行防篡改拒绝自检 |
