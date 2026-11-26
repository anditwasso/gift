# 项目当前状态与实测入口（Unified Gift Monorepo v2.9）

全部动态规范数、Lean 4 模块数、定理数、Rust Crate 测试门禁与 `blake3` 失步核验状态由 `giftc docs-sync` 实时计算并写入只读总表 [`docs/MASTER_STATUS_TABLE.md`](docs/MASTER_STATUS_TABLE.md)。

- 纯 Rust 与 Lean 4.36.0 本地全量验证：
  - `cargo test --offline`
  - `cargo build --offline -p gift-client-wasm --target wasm32-unknown-unknown --release`
  - `cargo run --offline -p gift-cli --bin giftc -- doctor`
  - `cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .`
- 遗留 TS 控制面已物理归档至 `legacy/sec-ts-control-plane/`（现役 Rust 运维控制面为 `crates/gift-ops`）；原 `sec` 项目状态快照归档见 [`docs/archive/sec_original_design/root_snapshots/PROJECT_STATUS.md`](docs/archive/sec_original_design/root_snapshots/PROJECT_STATUS.md)。
