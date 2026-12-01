# 当前工具链参考

以下入口来自当前工作区的三个二进制。[Clean Spec 工具链章节](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md)描述设计契约。示例见[快速上手](../guides/QUICKSTART_HUMAN_5MIN.md)。

| 二进制 | 当前命令与范围 |
| --- | --- |
| [`giftc`](../../bin/giftc/src/main.rs) | `build`、`check`、`run`、`verify`、`doctor`、`test`、`fmt`、`doc`、`lint`、`fix`、`lsp`、`pkg`、`compat-check`、`bindgen`、`eject`、`mcp`、`inspect`。`test` 检查内置回放样本。`pkg` 提供初始化、清单哈希记录及文件检查。 |
| [`gift-verifier`](../../bin/gift-verifier/src/main.rs) | `--gates` 列出静态关卡。`--self-test` 运行内置自测。`--verify-gfc3` 执行 Gate 1 证书核验。其输入绑定详见[信任边界](../../TRUST_BOUNDARY.md)。 |
| [`gift-ops`](../../bin/gift-ops/src/main.rs) | `pkg`、`sysroot`、`ddc`、`publish`、`pitr`、`chaos`、`telemetry`、`sbom`、`calibrate` 可运行内置样例。正式发行物和供应链证据由[发布流程](../governance/REPOSITORY_HYGIENE.md#release-procedure)维护。 |

## 构建目标

`giftc build <file.gift> --target <id> -o <path>`。默认目标是 `elf64`。

| 输出 | 目标 ID |
| --- | --- |
| x86-64 Linux ELF、Windows PE | `elf64`、`pe64` |
| AArch64 Linux ELF、macOS Mach-O、RV64 Linux ELF | `aarch64-elf64`、`aarch64-macho64`、`riscv64` |
| Wasm、SPIR-V、Rust-0 源码 | `wasm`、`spirv`、`rust0` |
| Cranelift ELF 对象 | `cranelift`、`cranelift-aarch64`、`cranelift-riscv64` |

Cranelift 默认包含宿主架构。需要同时启用三个架构时，使用 `cargo build --locked -p giftc --features cranelift-cross`。`giftc bindgen --lang …` 的语言选项为 `rust`、`ts`、`python` 与 `wit`。`giftc eject --sota-wheels` 显式启用 Zone C 依赖合成。特性来源见[编译器 Cargo 清单](../../bin/giftc/Cargo.toml)和[后端 Cargo 清单](../../crates/gift-codegen/Cargo.toml)。

[历史 CLI 参考](CLI_REFERENCE.md)保存早期版本命令及输出格式。
