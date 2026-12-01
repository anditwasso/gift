# Gift 快速上手

需要私有仓库的读取权限，以及 [rust-toolchain.toml](../../rust-toolchain.toml)指定的 Rust 工具链。安装和核对本地开发工具见[本地工具准备](../../scripts/README.md#local-tool-setup)。正式安装包的发布和验证见[私有发行流程](../governance/REPOSITORY_HYGIENE.md#release-procedure)。

## 1. 从源码构建

```sh
gh repo clone sec-platform/gift
cd gift
cargo build --locked -p giftc -p gift-verifier -p gift-ops
cargo run --locked -p giftc -- doctor
```

## 2. 检查、运行并发射 Wasm

在仓库根目录使用随附的 [Fibonacci 示例](../../examples/v1_showcase/02_fib_compute.gift)。

```sh
cargo run --locked -p giftc -- check examples/v1_showcase/02_fib_compute.gift
cargo run --locked -p giftc -- run examples/v1_showcase/02_fib_compute.gift
cargo run --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target wasm -o target/fib.wasm
```

更多程序见[示例索引](../../examples/README.md)。其他构建目标与平台要求见[命令参考](../reference/TOOLCHAIN.md)。

## 3. 检查演示证书

```sh
cargo run --locked -p giftc -- verify examples/v1_showcase/02_fib_compute.gift --emit-gfc3 target/fib.gfc3
cargo run --locked -p gift-verifier -- --verify-gfc3 target/fib.gfc3 --artifact examples/v1_showcase/02_fib_compute.gift
cargo run --locked -p gift-verifier -- --self-test
```

证书绑定示例的 Gift 源文件。独立核验命令执行 Gate 1，自测使用内置证书和构造的收据检验四路裁决。源码契约与机器产物的证明范围见[信任边界](../../TRUST_BOUNDARY.md)。

## 4. 查阅可用命令

通过 `cargo run --locked -p giftc -- --help`、`cargo run --locked -p gift-verifier -- --help` 和 `cargo run --locked -p gift-ops -- --help` 查看当前版本的命令。[归档的 P-1 教程](P1_QUICKSTART.md)保存早期语法和工具链工作流。
