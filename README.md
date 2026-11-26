# Gift Unified Monorepo (`v2.9 Sovereign Pure-Rust Edition`)

> **权威入口提示**：本仓库是 Gift 语言形式化规范、Lean 4.36.0 机械证明、纯 Rust 2024（`#![forbid(unsafe_code)]`）12-Crate 编译器与运维控制面的唯一单仓（SSOT）。规范声明边界见 [`.documentation/baseline.json`](.documentation/baseline.json) 与 [`docs/README.md`](docs/README.md)。

## 四层严格单向主从架构

1. **层 1 · 唯一设计规范权威（SSOT）**：[`docs/spec/`](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)（11 份规范：`SPEC-CONST-00`、`SPEC-M1`–`SPEC-M8`、`SPEC-INFO-01`、`SPEC-INFO-02`）与 [`docs/adr/`](docs/adr/README.md)（`ADR-056`–`ADR-066` 及 [`ADR_LINEAGE_MASTER_001_TO_065.md`](docs/adr/ADR_LINEAGE_MASTER_001_TO_065.md)）。
2. **层 2 · 形式化证明（Lean 4.36.0）**：`proofs/lean4/`（全部 **57** 个 `.lean` 模块，0 `sorry` / 0 `admit` / 0 自定义 `axiom`，**1,393+** 定理）。
3. **层 3 · 纯 Rust 2024 工作区**：`crates/`（12 个 crate：含 `gift-v1-frontend`、`gift-cli` 统一二进制 `giftc`、独立 3 依赖 Wall 2 验证器 `gift-verifier`、`< 16 KiB` `no_std` Wasm 客户端 `gift-client-wasm`、`gift-ops` 纯 Rust 控制面、`gift-author-kernel` 冻结兼容核及 `gate01`–`gate72`）。
4. **层 0 · 只读自动投影与核心工程视图**：[`llms.txt`](llms.txt) 与 [`docs/MASTER_STATUS_TABLE.md`](docs/MASTER_STATUS_TABLE.md)（由 `giftc docs-sync` 消费 `blake3` 哈希自动计算，严禁手写），配合 [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](docs/engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)、[`ARCHITECTURE_STANDARD.md`](docs/engineering/ARCHITECTURE_STANDARD.md)（24 张 ISO/IEC/IEEE 42010 SVG 视图）与 [`ARCHITECTURE_RUNBOOK_V29.md`](docs/engineering/ARCHITECTURE_RUNBOOK_V29.md)。

## 历史设计与遗留控制面说明

- [归档总索引](docs/archive/00_ARCHIVE_INDEX.md)：冗余历史卷宗与 `sec` 废弃 TS 控制面已完成精简并保留在 Git 历史（`2157b750`）；[`legacy/sec-ts-control-plane/`](legacy/sec-ts-control-plane/README.md) 仅留存 `gift-author-kernel` 测试所需的最小 Python 参照夹具，边界清单见 [`BOUNDARY_MANIFEST.json`](BOUNDARY_MANIFEST.json)。
- [仓库开发规范](docs/开发/README.md) · [文档维护规范（Layer B）](docs/维护/README.md)

## 快速验证命令（纯 Rust 2024 + Lean 4.36.0）

```bash
cargo test --offline
cargo build --offline -p gift-client-wasm --target wasm32-unknown-unknown --release
cargo run --offline -p gift-cli --bin giftc -- doctor
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .
```
