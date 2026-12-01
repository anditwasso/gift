# Gift 5 分钟快速上手（`v0.2.0` Star-11 Tutorial）

本教程带你在本地构建 `v0.2.0` Star-11 工具链，运行符合 [Clean Spec v1.0](../../spec/README.md) 21 词语法的示例程序，观察 `giftc inspect` 优化与证明摘要，生成多目标产物，并使用隔离在 Wall 2 的独立验证器 `gift-verifier` 核验演示证书。

## 1. 从源码构建工具链

在检出仓库根目录，确认 Rust 工具链与 [`rust-toolchain.toml`](../../rust-toolchain.toml) 一致后锁定构建三个二进制：

```sh
cargo build --locked -p giftc -p gift-verifier -p gift-ops
cargo run --locked -p giftc -- doctor
```

`giftc doctor` 会依次对 `gift-ir`、`gift-syntax`、`gift-typeck`、`gift-mem`、`gift-effect`、`gift-verify`、`gift-codegen`、`gift-runtime` 与 `gift-lsp` 共 9 个链接子系统做烟雾自检，同时输出当前嵌入式标准库模块数与目标发射字节长度。

## 2. 检查与运行 Clean Spec v1.0 示例

运行 [examples/v1_showcase/](../../examples/README.md) 中的双式记账核与确定性斐波那契样例：

```sh
cargo run --locked -p giftc -- check examples/v1_showcase/01_payment_ledger.gift
cargo run --locked -p giftc -- run examples/v1_showcase/02_fib_compute.gift
```

注意观察 [`01_payment_ledger.gift`](../../examples/v1_showcase/01_payment_ledger.gift) 的 Clean Spec v1.0 写法：

- **线缆序号类型**：`type Ledger { #1 from_bal: I64 ... }` 显式冻结字段序号 `#1`..`#3`。
- **声明式契约**：函数体直接使用 `always`（前置）、`never`（禁令）与 `keep`（后置守恒），无需 `;`、无需 `return`、无需 `@`。
- **显式能力隔离**：纯计算无需额外能力标志；若源码调用外部能力模块（`std.net`、`std.fs` 等），须显式传入 `--allow-net` / `--allow-fs` 等标志（见 [CLI 参考](../reference/CLI_REFERENCE.md)）。

## 3. 查看静态综合与优化报告（`giftc inspect`）

用 `giftc inspect` 查看 IR、优化、寄存器分配、块布局、Wall 1 区间推导和可恢复帧的汇总。独立证书校验见下方的 verifier 步骤。

```sh
cargo run --locked -p giftc -- inspect examples/v1_showcase/02_fib_compute.gift
```

## 4. 生成多目标产物并运行执行期差分校验

`giftc build` 支持 11 个目标（包括 7 个直出原生/字节码目标、`rust0` 源码及 3 个 Cranelift ELF 对象目标；详细清单见 [CODEGEN_AND_TARGETS.md](../guides/CODEGEN_AND_TARGETS.md)）：

```sh
cargo run --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target wasm -o target/fib.wasm --verify-diff
cargo run --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target rust0 -o target/fib_rust0.rs
```

说明：输出目录 `target/` 须已存在（在 `cargo build` 后已自动创建）；`--verify-diff` 会在 100,000 步预算内对优化前后的 `UpqVm` 执行结果做逐比特差分比对。

## 5. 发射证书并用独立 Wall 2 `gift-verifier` 核验

在信任边界下，Compiler（Wall 1）与 Verifier（Wall 2）物理隔离（详见 [TRUST_BOUNDARY.md](../../TRUST_BOUNDARY.md)）：

```sh
cargo run --locked -p giftc -- verify examples/v1_showcase/01_payment_ledger.gift --emit-gfc3 target/ledger.gfc3
cargo run --locked -p gift-verifier -- --verify-gfc3 target/ledger.gfc3 --artifact examples/v1_showcase/01_payment_ledger.gift
cargo run --locked -p gift-verifier -- --gates
cargo run --locked -p gift-verifier -- --self-test
```

> **诚实边界提示**：当前 `v0.2.0` 中 `giftc verify` 下降的是绑定源码字节 SHA-256 的演示证明义务，`gift-verifier --verify-gfc3` 执行 **Gate 1** 核验；完整源码合约自动下降与 Gate 2–4 端到端实测见 [OPEN_GAPS.md](../../OPEN_GAPS.md)。

## 6. 下一步导览

- 学习Clean Spec 21 词习惯用法与避坑指南 → [AUTHORING_IDIOMATIC_GIFT.md](../guides/AUTHORING_IDIOMATIC_GIFT.md)
- 查阅全部命令、标志与 11 个构建目标 → [CLI_REFERENCE.md](../reference/CLI_REFERENCE.md) · [TOOLCHAIN.md](../reference/TOOLCHAIN.md)
- 理解核心语言哲学与选择性控制原则 → [LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md](../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md)
