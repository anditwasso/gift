# Gift 语言统一工程单仓（Unified Monorepo）

> **权威入口提示**：本仓库是 Gift 语言形式化规范、Lean 4.36.0 机械证明、Rust 2024 零 `unsafe` 编译器与工程治理控制面的唯一单仓（SSOT）。核心规范声明边界见 [`.documentation/baseline.json`](.documentation/baseline.json) 与 [`docs/README.md`](docs/README.md)。

## 四层严格单向主从架构

1. **层 1 · 唯一设计规范权威（SSOT）**：[`docs/spec/`](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)（`M1`–`M5`）与 [`docs/adr/`](docs/adr/README.md)。
2. **层 2 · 形式化证明（Lean 4.36.0）**：`proofs/lean4/`（含全部 `Gift01`–`Gift49`+ 定理模块）。
3. **层 3 · 下位编译器实现（Rust 2024，`#![forbid(unsafe_code)]`）**：`crates/`（含 `gift-v1-frontend`、`gift-cli` 统一二进制 `giftc` 及 `gate01`–`gate64`）。
4. **层 0 · 只读自动投影**：[`llms.txt`](llms.txt) 与 [`docs/MASTER_STATUS_TABLE.md`](docs/MASTER_STATUS_TABLE.md)（由 `giftc docs-sync` 消费 `blake3` 哈希自动计算，严禁手写），配合 [`docs/engineering/`](docs/engineering/ARCHITECTURE_STANDARD.md) ISO/IEC/IEEE 42010 SVG 视图。

## 历史设计与演进归档（物理隔离，只读对照）

- [归档总索引](docs/archive/00_ARCHIVE_INDEX.md)
- [原 `sec` 工程设计文档（272 篇）与根快照](docs/archive/sec_original_design/README.md)
- [原 `sec` 替代草案与草稿封存（109 篇）](docs/archive/sec_alternatives/README.md)
- [仓库开发与维护现行规范（Layer B）](docs/维护/README.md)

## 快速验证命令

```bash
cargo test --offline --workspace
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot
bun run docs:doctor
```
