# Legacy SEC Read-Only Compatibility Fixture (`legacy/sec-ts-control-plane/`)

> **处置说明（`ADR-066` / `ADR-069`）**：原 1,040 个 TypeScript 控制面源码、旧工作流与配置模板的全部持久工程真理已 100% 提炼至 [`docs/engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](../../docs/engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)（§8–§9）与 `crates/gift-ops/`，冗余 TS 源码已从活跃工作树剪枝（完整历史可随时从 Git 提交 `2157b750` 或 `1e1258e5` 无损检出）。

## 仅存的最小只读兼容夹具

- `tools/documentation/`（3 个只读 Python 参照夹具）：供冻结兼容核 `crates/gift-author-kernel/tests/reader.rs` 回归比对使用。
- 本目录本身：供 `crates/gift-cli/tests/gate65_to_gate72_v28_e2e.rs` 与 `crates/gift-ops/src/worktree_settle.rs` 验证只读隔离边界。

严禁在本目录下新增任何业务代码或被活跃 Rust 编译器链依赖。
