> **语言**: [English](../../../../tutorials/QUICKSTART.md) | **简体中文**

# 60 秒首次出证快速上手

本快速上手指南带你从全新拉取的仓库出发，在 60 秒内完成首张经独立验证的 `GFC3-v1` 证书。你将构建编译器（`giftc`）与隔离的 Wall-2 独立可信计算基（TCB）验证器（`gift-verifier`），运行真实的示范套件（`01_payment_ledger.gift`、`02_fib_compute.gift` 与 `05_multifile_stdlib_app.gift`），查看紧凑的机器可读诊断输出（`--llm-compact`），并以失效即关闭（fail-closed）模式校验密码学证书绑定。

## 1. 构建工具链

在仓库根目录执行（使用 [`rust-toolchain.toml`](../../../../../rust-toolchain.toml) 中锁定的工具链）：

```sh
cargo build --locked -p giftc -p gift-verifier
./target/debug/giftc doctor
./target/debug/gift-verifier --self-test
```

`giftc doctor` 会对编译器、验证、代码生成、运行时与 LSP 全部子系统执行内存自检。`gift-verifier --self-test` 会验证零依赖 `#![no_std]` 的 Wall 2 验证器、全部 12 个微内核以及失效即关闭的裁决多路复用器。

## 2. 60 秒首次出证流程

在三个规范的 [Clean Spec v1.0](../../../../../spec/README.md) 示范程序上依次运行静态检查、紧凑诊断输出、确定性虚拟机执行与独立 Wall 2 证书校验：

```sh
# 1. Static type, zone, and contract check on the Zone A payment ledger
./target/debug/giftc check examples/v1_showcase/01_payment_ledger.gift

# 2. Emit compact, token-efficient diagnostics for CI or AI-assisted workflows
./target/debug/giftc check --llm-compact examples/v1_showcase/01_payment_ledger.gift

# 3. Execute deterministically with CapabilityGate::deny_all()
./target/debug/giftc run examples/v1_showcase/01_payment_ledger.gift
./target/debug/giftc run examples/v1_showcase/02_fib_compute.gift
./target/debug/giftc run examples/v1_showcase/05_multifile_stdlib_app.gift

# 4. Emit a GFC3-v1 certificate (Wall 1) and verify it independently (Wall 2)
./target/debug/giftc verify examples/v1_showcase/01_payment_ledger.gift \
  --emit-gfc3 target/ledger.gfc3
./target/debug/gift-verifier \
  --verify-gfc3 target/ledger.gfc3 \
  --artifact examples/v1_showcase/01_payment_ledger.gift
```

### 已验证的示范输出

| 示范程序 | 演示能力 | 确定性虚拟机输出 |
| :--- | :--- | :--- |
| [`01_payment_ledger.gift`](../../../../../examples/v1_showcase/01_payment_ledger.gift) | 带 `#1`..`#3` 线协议标签与 `always`/`never`/`keep` 契约的 Zone A（硬实时/零分配核区）复式记账本 | `exit=400`（`settled.to_bal`） |
| [`02_fib_compute.gift`](../../../../../examples/v1_showcase/02_fib_compute.gift) | 带 `print_i64` 输出的 Zone B（常规应用托管区）确定性计算（`fib(8) + fib(8)`） | 输出 `42`，`exit=42` |
| [`05_multifile_stdlib_app.gift`](../../../../../examples/v1_showcase/05_multifile_stdlib_app.gift) | 多文件 `use std.core.math` 与 `use std.core.num` 链接及死函数裁剪 | `exit=57` |

每个示范程序均采用 Gift 冻结的 **21 关键字** LL(1) 语法：零 `@` 属性、零 `;` 分号、零 `/* */` 块注释。

## 3. 检查 IR、生成目标代码并运行差分校验

查看降级后的 16 字节 `UpqNode` SSA 中间表示与优化器摘要：

```sh
./target/debug/giftc inspect examples/v1_showcase/02_fib_compute.gift
```

将同一份源码编译为 WebAssembly（附带优化前后虚拟机差分校验）或独立的 `#![no_std]` Rust 2024 代码：

```sh
./target/debug/giftc build examples/v1_showcase/02_fib_compute.gift \
  --target wasm -o target/fib.wasm --verify-diff
./target/debug/giftc build examples/v1_showcase/02_fib_compute.gift \
  --target rust0 -o target/fib_rust0.rs
```

> **验证范围说明：** 在 `v0.2.0` 中，`giftc verify` 生成绑定至 `sha256(source)` 的 `GFC3-v1` 证书，并在 `gift-verifier` 中执行 Gate 1 校验。任意契约验证义务在 Wall 2 Gate 2–4 的完整降级追踪于 [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md)。

## 4. 下一步

- 在[教程 01：5 分钟快速上手](01_five_minute_quickstart.md)中从零编写一个可验证程序。
- 在[教程 02：你的第一个可验证状态机](02_your_first_verified_state_machine.md)中构建无 panic 的 `Outcome4` 状态机并捕获刻意注入的守恒缺陷。
- 在[操作指南：在现有 Rust Cargo 项目中嵌入 Gift](../how-to/embed_gift_in_rust_cargo.md)中将 Gift 的 `#![no_std]` Rust-0 极简可审计子集内核嵌入现有 Cargo 工作区。
- 在[领域架构图谱](../../../../domains/README.md)中探索覆盖全部 10 个计算行业（`D01`–`D10`）的生产架构。
- 在 [CLI 参考](../../../../reference/CLI_REFERENCE.md)与[工具链参考](../../../../reference/TOOLCHAIN.md)中查阅全部 CLI 子命令、标志与 12 个构建目标。
