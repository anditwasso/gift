> **语言**: [English](../../../../tutorials/01_five_minute_quickstart.md) | **简体中文**

# 5 分钟快速上手

学完本教程后，你将掌握如何构建 Gift 工具链、在内置示范程序上完成 60 秒首次出证闭环、使用规范的 21 词语法从零编写可验证的 `.gift` 程序、通过隔离的 Wall 2 验证器校验 `GFC3-v1` 证书，并将该程序编译为原生机器码、WebAssembly 以及独立的 Rust 2024 源码。

## 前置条件

- Git 以及 [`rust-toolchain.toml`](../../../../../rust-toolchain.toml) 中指定的锁定 Rust 工具链（在仓库目录内执行 `rustup show` 会自动安装）。

## 第 1 步：构建 `giftc` 与 `gift-verifier`

构建编译器（`giftc`）以及独立的零依赖 Wall-2 独立可信计算基（TCB）验证器（`gift-verifier`）：

```sh
cargo build --locked -p giftc -p gift-verifier
./target/debug/giftc doctor
./target/debug/gift-verifier --self-test
```

`giftc doctor` 会对编译器与运行时全部子系统执行内存冒烟自检。`gift-verifier --self-test` 会检验 `#![no_std]` TCB 证书解析器、全部 12 个微内核以及失效即关闭的裁决多路复用器。

> **提示：** 下文命令使用 `./target/debug/giftc` 与 `./target/debug/gift-verifier`。你可以将 `./target/debug` 加入 `PATH`，或通过 `cargo run --locked -p giftc -- ...` 调用。

## 第 2 步：在已验证示范程序上完成 60 秒首次出证

在编写自己的文件之前，先对内置示范套件运行四条校验命令，确认端到端链路健康：

```sh
# Check canonical syntax, types, and contracts (standard + compact LLM-friendly output)
./target/debug/giftc check examples/v1_showcase/01_payment_ledger.gift
./target/debug/giftc check --llm-compact examples/v1_showcase/01_payment_ledger.gift

# Run three verified showcases deterministically (CapabilityGate::deny_all())
./target/debug/giftc run examples/v1_showcase/01_payment_ledger.gift       # exit=400
./target/debug/giftc run examples/v1_showcase/02_fib_compute.gift          # prints 42, exit=42
./target/debug/giftc run examples/v1_showcase/05_multifile_stdlib_app.gift # exit=57

# Emit and independently verify a GFC3-v1 certificate
./target/debug/giftc verify examples/v1_showcase/01_payment_ledger.gift \
  --emit-gfc3 target/showcase_ledger.gfc3
./target/debug/gift-verifier \
  --verify-gfc3 target/showcase_ledger.gfc3 \
  --artifact examples/v1_showcase/01_payment_ledger.gift
```

请注意 `05_multifile_stdlib_app.gift` 所演示的能力：`use std.core.math` 与 `use std.core.num` 会解析真实的标准库模块并执行基于可达性的死函数裁剪，依次计算出 `gcd(84, 36) = 12`、`abs(-15) = 15`、`clamp(27, 10, 40) = 27`、`checked_div(120, 4) = 30` 以及 `saturating_add(27, 30, [0, 100]) = 57`。

## 第 3 步：编写你的第一个 Gift 程序

使用 Gift 规范的 **21 关键字** LL(1) 语法（无 `@` 属性、无 `;` 分号、无 `/* */` 块注释）创建名为 `ledger.gift` 的文件：

```gift
//! Double-entry transfer kernel (Zone A: pure total arithmetic).

/// Wire-stable ledger record with explicit field tags.
type Ledger {
  #1 from_bal: I64
  #2 to_bal: I64
  #3 total: I64
}

/// Transfers `amount` from `from_bal` to `to_bal` while conserving `total`.
fn transfer(ledger: Ledger, amount: I64) -> Ledger {
  always positive_amount: amount >= 0
  always sufficient_funds: ledger.from_bal >= amount
  never negative_source: ledger.from_bal - amount < 0

  bind next = Ledger {
    from_bal: ledger.from_bal - amount,
    to_bal: ledger.to_bal + amount,
    total: ledger.total
  }

  keep conservation: next.from_bal + next.to_bal == next.total
  next
}

/// Entry point returning the settled recipient balance (400).
fn main() -> I64 {
  bind initial = Ledger {
    from_bal: 1000,
    to_bal: 250,
    total: 1250
  }
  bind settled = transfer(initial, 150)
  print_i64(settled.to_bal)
  settled.to_bal
}
```

### 逐行解析

1. **`//!` 与 `///` 文档注释**：模块级与条目级文档属于一等语法，可由 `giftc doc` 直接提取。块注释（`/* ... */`）被明确禁止（`E-LEX-NO-BLOCK-COMMENT`）。
2. **`type Ledger { #1 from_bal: I64 ... }`**：每个结构体字段都带有显式数字线协议标签（`#1`、`#2`、`#3`）。线协议布局在声明时即固定，而不依赖于字段名称；语句末尾绝不使用分号（`E-LEX-NO-SEMI`）。
3. **`always`、`never` 与 `keep`**：内联规约子句是冻结的 21 关键字语法的一部分：
   - `always <label>: <expr>` 声明调用方必须满足的前置条件。
   - `never <label>: <expr>` 声明必须不可达的禁止状态。
   - `keep <label>: <expr>` 声明状态转移后必须成立的后置条件或守恒不变量。
4. **`bind next = ...`**：不可变值绑定使用 `bind`（不存在 `let`、`mut` 或 `null`）。值语义保证 `ledger` 绝不会被隐式别名化或原地修改。
5. **隐式返回（`next` / `settled.to_bal`）**：函数体中的最后一个表达式即为其返回值。

## 第 4 步：静态检查、格式化与确定性运行

以人类可读与紧凑机器可读两种模式运行静态前端（词法器、LL(1) 解析器、IR 降级、类型检查器、内存与效应检查）：

```sh
./target/debug/giftc check ledger.gift
./target/debug/giftc check --llm-compact ledger.gift
./target/debug/giftc fmt ledger.gift --check
./target/debug/giftc run ledger.gift
```

预期虚拟机输出：

```text
400
exit=400
steps=<deterministic step count>
```

`giftc run` 默认以 `CapabilityGate::deny_all()` 启动。由于 `ledger.gift` 是纯 Zone A（硬实时/零分配核区）计算，它无需任何 `--allow-*` 标志，并且在每台机器上都会产生完全一致的 `exit` 值与 `steps` 步数。

## 第 5 步：生成并独立校验 `GFC3-v1` 证书

Gift 将编译（**Wall 1**，非可信）与验证（**Wall 2**，隔离的 TCB）严格拆分。生成绑定至 `ledger.gift` SHA-256 摘要的 `GFC3-v1` 证书，并通过 `gift-verifier` 独立校验：

```sh
./target/debug/giftc verify ledger.gift --emit-gfc3 target/ledger.gfc3
./target/debug/gift-verifier \
  --verify-gfc3 target/ledger.gfc3 \
  --artifact ledger.gift
```

若要确认失效即关闭行为，可在 `ledger.gift`（或 `target/ledger.gfc3`）中翻转任意 1 字节并重新运行 `gift-verifier`：它会立即以非零退出码拒绝不匹配的产物。

> **验证范围说明：** 在 `v0.2.0` 中，`giftc verify` 生成绑定至 `sha256(src)` 的有效 `GFC3-v1` 证书，并在 `gift-verifier` 中执行 Gate 1 校验。任意 `always`/`never`/`keep` 义务在 Wall 2 Gate 2–4 的完整降级追踪于 [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md)。

## 第 6 步：编译为原生可执行文件、WebAssembly 或独立 Rust-0

基于同一份 `.gift` 源码，生成任意受支持的目标并检查降级后的 SSA 中间表示：

```sh
# Native executable via Cranelift AOT
./target/debug/giftc build ledger.gift --target cranelift-exe -o target/ledger_bin
./target/debug/ledger_bin

# WebAssembly (Wasm32 1.0) with differential VM verification
./target/debug/giftc build ledger.gift --target wasm -o target/ledger.wasm --verify-diff

# Standalone #![no_std] Rust 2024 source
./target/debug/giftc build ledger.gift --target rust0 -o target/ledger_rust0.rs

# Inspect lowered UpqNode IR and optimizer summary
./target/debug/giftc inspect ledger.gift
```

## 下一步

- 在[教程 02：你的第一个可验证状态机](02_your_first_verified_state_machine.md)中基于 `Outcome4` 构建无 panic 状态机并捕获注入的守恒缺陷。
- 在[操作指南：在现有 Rust Cargo 项目中嵌入 Gift](../how-to/embed_gift_in_rust_cargo.md)中以零锁定方式将 Gift 的 `#![no_std]` Rust-0 极简可审计子集输出嵌入现有 Cargo 服务。
- 在[领域架构图谱](../../../../domains/README.md)中浏览覆盖全部 10 个计算行业（`D01`–`D10`）的领域蓝图。
- 在 [CLI 参考](../../../../reference/CLI_REFERENCE.md)中查阅全部 CLI 标志与 12 个构建目标。
