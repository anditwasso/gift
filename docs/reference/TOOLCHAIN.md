# 当前工具链参考

以下入口来自当前工作区的三个二进制。[Clean Spec 工具链章节](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md)描述设计契约。示例见[快速上手](../guides/QUICKSTART_HUMAN_5MIN.md)。

| 二进制 | 当前命令与范围 |
| --- | --- |
| [`giftc`](../../bin/giftc/src/main.rs) | `build`、`check`、`run`、`verify`、`doctor`、`test`、`fmt`、`doc`、`lint`、`fix`、`lsp`、`pkg`、`compat-check`、`bindgen`、`eject`、`mcp`、`inspect`。`test` 检查内置回放样本。`pkg` 提供初始化、清单哈希记录及文件检查。 |
| [`gift-verifier`](../../bin/gift-verifier/src/main.rs) | `--gates` 列出静态关卡。`--self-test` 运行内置自测。`--verify-gfc3` 执行 Gate 1 证书核验。其输入绑定详见[信任边界](../../TRUST_BOUNDARY.md)。 |
| [`gift-ops`](../../bin/gift-ops/src/main.rs) | `pkg`、`sysroot`、`ddc`、`publish`、`pitr`、`chaos`、`telemetry`、`sbom`、`calibrate` 可运行内置样例。正式发行物和供应链证据由[发布流程](../governance/REPOSITORY_HYGIENE.md#release-procedure)维护。 |

## 构建目标

`giftc build <file.gift> --target <id> -o <path>`。省略目标时默认使用 `elf64`。单独传入 `--wasm` 选择 Wasm。指定 `--target` 时以该选项为准。显式输出路径的父目录须已存在。

| 输出 | 目标 ID 与别名 | 默认文件名 |
| --- | --- | --- |
| x86-64 Linux ELF | `elf64`、`linux-x86_64` | `a.out` |
| x86-64 Windows PE | `pe64`、`win64` | `a.exe` |
| AArch64 Linux ELF | `aarch64-elf64`、`linux-aarch64` | `a.aarch64.out` |
| Arm64 macOS Mach-O | `aarch64-macho64`、`macho64`、`macos-arm64` | `a.macho64` |
| RV64 Linux ELF | `riscv64-elf64`、`riscv64`、`rv64` | `a.riscv64.out` |
| WebAssembly | `wasm`、`wasm32` | `a.wasm` |
| SPIR-V | `spirv`、`spv` | `a.spv` |
| Rust-0 源码 | `rust0` | `a_rust0.rs` |
| Cranelift x86-64 ELF 对象 | `cranelift`、`cranelift-x86_64` | `a.cranelift.o` |
| Cranelift AArch64 ELF 对象 | `cranelift-aarch64` | `a.cranelift.a64.o` |
| Cranelift RV64 ELF 对象 | `cranelift-riscv64` | `a.cranelift.rv64.o` |

Cranelift 默认包含宿主架构。需要同时启用三个架构时，使用 `cargo build --locked -p giftc --features cranelift-cross`。特性来源见[编译器 Cargo 清单](../../bin/giftc/Cargo.toml)和[后端 Cargo 清单](../../crates/gift-codegen/Cargo.toml)。

`--verify-diff` 比较优化前后的无参 VM `main` 返回值与标准输出，步数预算为 100,000。传入 `--no-opt` 时关闭优化，同一命令也会跳过对拍。`giftc inspect <file.gift>` 输出 IR、优化器、寄存器分配、布局、值域和 CPS 摘要。

## 执行、编辑与互操作

| 使用方式 | 实际行为 |
| --- | --- |
| `giftc check <file.gift>` | 运行前端检查。`--verify` 或 `--emit-gfc3 <path>` 会运行演示证书路径，`giftc verify` 默认进入该路径。 |
| `giftc run <file.gift>` | 用 `UpqVm` 运行。初始拒绝受控能力，可分别授予 `--allow-net`、`--allow-fs`、`--allow-clock`、`--allow-env`、`--allow-ai`。输出包含程序标准输出、退出值与步数。 |
| `giftc fmt <file.gift> --check`、`giftc fmt <file.gift> --write`、`giftc fix <file.gift> --write` | `fmt --check` 在格式不同的情况下失败。`--write` 或 `-w` 才会写回。`fix` 同时报告格式化前后的 lint 数量。 |
| `giftc doc <file.gift>`、`giftc lint <file.gift>` | 从源码提取文档并输出 Markdown，或统计 lint 发现项。 |
| `giftc bindgen --lang <language> <file.gift>` | 默认 `rust`。另支持 `ts` / `typescript`、`py` / `python`、`wit`。`-o <path>` 写入文件，省略时输出绑定文本。 |
| `giftc eject --lang rust <file.gift> -o <dir>` | 导出 Rust 工作区。默认目录 `ejected_rust0`，包含 `core_domain`、`app_workflow`、`host_runtime`。`--sota-wheels` 显式启用 Zone C 依赖合成。 |
| `giftc pkg init <dir>`、`giftc pkg lock <dir>`、`giftc pkg check <dir>` | 创建最小清单、将清单内容的 SHA-256 写入锁文件、或报告两个文件是否存在。 |
| `giftc compat-check <baseline.gift> <candidate.gift>` | 报告函数符号移除、参数个数变化及返回类型变化。 |
| `giftc lsp --stdio`、`giftc mcp --stdio` | LSP 使用 `Content-Length` 帧，MCP 使用逐行 JSON-RPC。MCP 暴露文档检查、悬停、定义跳转和接口摘要。 |

`giftc doctor` 检查内置工具链自检路径。`giftc test` 对拍内置 GFTREC01 回放，仓库回归测试使用 [just test](../../scripts/README.md)。

## 验证与运维

`gift-verifier --verify-gfc3 <proof> --artifact <source>` 从输入源文件计算摘要。也可使用 `--artifact-sha256 <hex64>` 直接传入摘要。两个输入选项互斥。关卡和自测详见[信任边界](../../TRUST_BOUNDARY.md)。

`gift-ops sysroot --target <triple> --std-count <n>` 验证样例的 ABI 键。`gift-ops telemetry --format prometheus|otlp` 输出内置指标。`gift-ops sbom --format spdx|cyclonedx --root <name>` 为样例注册表输出 JSON。`gift-ops publish --pkg <name>` 生成样例发布收据。实际发行过程见[私有发行流程](../governance/REPOSITORY_HYGIENE.md#release-procedure)。

[历史 CLI 参考](CLI_REFERENCE.md)保存早期版本命令及输出格式。
