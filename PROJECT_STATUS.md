# 项目当前状态与实测入口（Unified Gift Monorepo）

全部动态模块数、定理数、Rust Crate 测试门禁、内存压缩比与 `blake3` 失步核验状态由 `giftc docs-sync` 实时计算并写入只读总表 [`docs/MASTER_STATUS_TABLE.md`](docs/MASTER_STATUS_TABLE.md)。

- 在线/本地快速自检：
  - `cargo test --offline --workspace`
  - `cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot`
  - `bun run docs:doctor`
- 原 `sec` 项目状态快照归档见 [`docs/archive/sec_original_design/root_snapshots/PROJECT_STATUS.md`](docs/archive/sec_original_design/root_snapshots/PROJECT_STATUS.md)。
