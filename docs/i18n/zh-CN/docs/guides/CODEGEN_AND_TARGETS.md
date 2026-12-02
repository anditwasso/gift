> **语言**: [English](../../../../guides/CODEGEN_AND_TARGETS.md) | **简体中文**

# 代码生成、工程弹出与跨语言绑定指南

本指南说明如何选择 Cargo 特性、生成原生/Wasm/SPIR-V/Rust-0 极简可审计子集/Cranelift 产物、弹出独立的三区制（Zone A / B / C）Rust 2024 工作区、生成多语言绑定，以及使用 `UpqVm` 交叉核验优化器行为。规范性降级规则见 [Clean Spec §05](../../../../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md)；精确目标 ID 与别名见 [CLI_REFERENCE.md](../../../../reference/CLI_REFERENCE.md#build-targets)。

## 1. 选择构建与代码生成通道

| 需求 | 命令 / 构建配置 | 后端实现 |
| --- | --- | --- |
| **零 `rustc` 原生可执行文件或字节码** | `giftc build <file.gift> --target <elf64\|pe64\|aarch64-elf64\|aarch64-macho64\|riscv64-elf64\|wasm\|spirv> -o <out>` | 位于 [`crates/gift-codegen`](../../../../../crates/gift-codegen/) 的直接发射器（x86-64/AArch64/RV64 ELF、PE32+、Mach-O、Wasm32、SPIR-V 1.6）。 |
| **Cranelift ELF 目标文件（`host` 或跨架构）** | `giftc build <file.gift> --target cranelift`（跨架构 AArch64 + RV64 请启用 `--features cranelift-cross` 构建） | [`crates/gift-codegen/Cargo.toml`](../../../../../crates/gift-codegen/Cargo.toml) 中默认启用 `cranelift-backend` 特性的 Cranelift 后端。 |
| **生成的单文件 Rust 2024（`Rust-0`）** | `giftc build <file.gift> --target rust0 -o out.rs` | 在 `#![forbid(unsafe_code)]` 约束下生成的 Rust 2024 源码。[Rust-0 证据边界](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) 说明了 Wall 1 区间记录如何影响发射结果。 |
| **独立的三区制 Rust 2024 工作区** | `giftc eject <file.gift> -o ejected_ws` | 生成 `core_domain/`、`app_workflow/` 与 `host_runtime/`，并审计生成的领域源码。可传入可选的 Zone C 生态 crate 标志（见 [CLI_REFERENCE.md](../../../../reference/CLI_REFERENCE.md#giftc-commands)）为 `host_runtime/Cargo.toml` 选择精选的 Zone C 依赖。 |
| **跨语言宿主/客户端绑定** | `giftc bindgen --lang <rust\|ts\|python\|wit> <file.gift> [-o <out>]` | 生成与 `GFABI1` 对齐的 Rust 2024 互操作代码、`.d.ts`、Python 类型声明或 Wasm Component Model WIT（[contracts/](../../../../../contracts/README.md)）。 |

> **当前验证范围（`GAP-V3-03`）**：直接发射器与 Cranelift 目标文件通道可直接从 `UpqModule` 生成目标字节，但各硬件架构上的原生运行时执行一致性仍持续追踪于 [OPEN_GAPS.md](../../../../../OPEN_GAPS.md)。

## 2. 检查优化遍与差分预言机一致性

在交付构建产物之前，对比未优化与 12 遍优化后的 `UpqVm` 执行结果，并检查合成的数据表示：

```sh
# 1. Inspect compiler IR, optimization, layout, range, and frame counters
giftc inspect examples/v1_showcase/02_fib_compute.gift

# 2. Verify pre/post-optimization UpqVm output & stdout equivalence (100,000-step budget)
giftc build examples/v1_showcase/02_fib_compute.gift --target elf64 -o target/fib.elf64 --verify-diff

# 3. Disable all mid-end IR optimizations for baseline emission
giftc build examples/v1_showcase/02_fib_compute.gift --target elf64 -o target/fib.noopt.elf64 --no-opt
```

注意：传入 `--no-opt` 会禁用优化遍，因此也会跳过 `--verify-diff`。

对于任何目标宣称，须使用该目标的真实消费者单独编译或加载精确发射的产物；在相同输入上对比已接受结果、类型化拒绝与有序可见效应；测试对该切片至关重要的边界条件（如数值溢出、有界索引或守恒性）；仅在对指定产物实测或核验后，才可报告布局、资源占用与独立验证结果。[原生与产物签收](../../../../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)

## 3. UNIX 权限与输出目录规则

在 Unix 宿主上，当 `--target` 为 `elf64`、`aarch64-elf64`、`aarch64-macho64` 或 `riscv64-elf64` 时，`giftc build` 会自动为 `-o <path>` 设置 `0o755` 权限。运行 `giftc build` 前，请确保 `-o <path>` 的父目录已存在。

各遍的深层架构保证请参阅 [MULTI_TARGET_CODEGEN_STANDARD.md](../../../../architecture/MULTI_TARGET_CODEGEN_STANDARD.md) 与 [RUST0_MASTERPIECE_CODEGEN_STANDARD.md](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md)。
