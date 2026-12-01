# Gift 系统架构

Star-11 工作区的成员与依赖由 [Cargo 清单](Cargo.toml)定义。编译、执行和开发工具归属 Wall 1，独立验证归属 Wall 2。[信任边界](TRUST_BOUNDARY.md)定义可复核的隔离范围。

| 路径 | 职责 | 当前入口 |
| --- | --- | --- |
| 源码与中间表示 | `gift-syntax` 解析源码，`gift-ir` 定义共享 IR，类型、内存和效应检查由各自的 crate 执行。 | [语法](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md)、[语义](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md)、[IR](spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) |
| 执行与代码生成 | `gift-runtime` 提供 VM，`gift-codegen` 提供直接发射、Cranelift 对象文件、Wasm、Rust-0 与语言绑定。 | [后端规范](spec/05_DIRECT_IR_BACKENDS_AND_ABI.md)、[命令实现](bin/giftc/src/main.rs)、[后端特性](crates/gift-codegen/Cargo.toml) |
| 独立验证 | `gift-verifier` 分派证书核验和自测。核验核心、微内核与裁决汇聚器沿隔离依赖图构建。 | [验证规范](spec/06_VERIFICATION_AND_WALL2_TCB.md)、[验证器实现](bin/gift-verifier/src/main.rs) |
| 开发与运维工具 | `giftc` 暴露编译和编辑器入口，`gift-ops` 暴露包、供应链和运维命令。 | [工具链规范](spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md)、[运维命令实现](bin/gift-ops/src/main.rs) |

`giftc build` 默认选择 x86-64 Linux ELF 直接发射目标。Cranelift 对象文件目标由默认启用的后端提供，跨架构支持可使用 `cargo build -p giftc --features cranelift-cross` 开启。依赖解析见 [Cargo.lock](Cargo.lock)。

此前的架构决策与工业后端演进记录位于[架构档案](docs/architecture/README.md)。当前实现及其验证状态见[项目状态](PROJECT_STATUS.md)。
