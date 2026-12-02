> **语言**: [English](../../../../../../.agents/skills/gift-compiler-tcb/SKILL.md) | **简体中文**

---
name: gift-compiler-tcb
description: 在双墙工作区中开发或审计 Gift Rust 编译器、运行时、CLI、LSP、线协议格式及隔离的 Wall 2 验真器。
---

# gift-compiler-tcb

1. 在 [ARCHITECTURE.md](../../../ARCHITECTURE.md)、[Cargo.toml](../../../../../../Cargo.toml)、[SYSTEM_SNAPSHOT.md](../../../docs/generated/SYSTEM_SNAPSHOT.md)、[docs/architecture/](../../../docs/architecture/README.md) 与 [Clean Spec](../../../spec/README.md) 中定位所属 crate。精确的 CLI 分发与参数标志请查阅 [CLI_REFERENCE.md](../../../docs/reference/CLI_REFERENCE.md)。
2. 依据 [TRUST_BOUNDARY.md](../../../TRUST_BOUNDARY.md) 与[线协议注册表](../../../../../../spec/machine/wire_protocols_v1.json)检查隔离、依赖、预算与线协议约束。保持所有第一方 crate 入口启用 `#![forbid(unsafe_code)]`，保持 Wall 2（`crates/gift-tcb-core`、`tcb/`、`bin/gift-verifier`）不引入第三方 crate 且库 crate 启用 `#![no_std]`，并保持编译器热路径不使用 `HashMap`/`HashSet`。
3. 运行 `just dag`、`just sloc` 与 `python -B scripts/verify_v02_world_standard.py` 执行静态信任边界检查；使用 [CI](../../../../../../.github/workflows/ci.yml) 中的 Rust CI 作业（`just check`、`just clippy`、`just test`）执行可执行编译器验证。

Gift 源码编写使用 [gift-author](../gift-author/SKILL.md)，Lean 证明使用 [gift-formal-proofs](../gift-formal-proofs/SKILL.md)。所有线协议、DAG 与安全不变量均位于 [docs/architecture/](../../../docs/architecture/README.md) 与 [TRUST_BOUNDARY.md](../../../TRUST_BOUNDARY.md)。
