# 仓库开发与工具协作规范（Pure Rust 2024 + Lean 4.36.0）

> **权威入口**：语言语义与冻结数值见 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)；产品、认知边界、双时态与运维不变量见 [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](../engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)；架构拓扑与命令行细节见 [`ARCHITECTURE_RUNBOOK_V29.md`](../engineering/ARCHITECTURE_RUNBOOK_V29.md)；冲突裁决见 [`ADR-066`](../adr/ADR-066_Truth_Alignment_And_Conflict_Resolution.md)。

---

## 1. 开发工作流铁律

1. **单一真相与最小可信基**：
   - 层 1 规范在 [`docs/spec/`](../spec/00_CONSTITUTION_AND_NUMBERS.md) 与 [`docs/adr/`](../adr/README.md)；层 2 机械证明在 `proofs/lean4/`（57 模块、0 `sorry`）；层 3 为 `crates/`（12 个 Rust 2024 crate）。
   - `llms.txt`、`docs/MASTER_STATUS_TABLE.md` 与 `docs/.sync_lock.json` 是 `giftc docs-sync` 的只读自动投影，**严禁手工修改**。
2. **观察、修改与真实作用分离**：
   - 只读读取、检索、静态分析不得静默修改工作区；每次逻辑运行保持单一活跃候选，避免多写者修改同一所有者。
   - **六工具边界职责**：读取/捕获观察、候选中编辑、编译/检查、隔离测试执行、VCS 提交/结算与外部能力准入各自保持明确前后置条件，局部通过不代签全链完成。
3. **验证与放行闭合**：
   - 本地与 CI 默认以主机全并行执行：
     - `cargo check --workspace --offline --all-targets`
     - `cargo test --workspace --offline`
     - `cargo build --offline -p gift-client-wasm --target wasm32-unknown-unknown --release`（`< 16 KiB`）
     - `cargo run --offline -p gift-cli --bin giftc -- doctor`
     - `cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .`
     - `bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version`
   - 低内存容器使用 `bash scripts/verify_and_package_v27.sh --serial`。
4. **文档维护与工作追踪**：
   - 文档写入准入与变更闭合遵循 [`docs/维护/规格写作与完整性.md`](../维护/规格写作与完整性.md)；
   - 工作身份层级遵循 [`config/repository/work-tracking-contract.json`](../../config/repository/work-tracking-contract.json)。
   - 原 TS/Bun 控制面文档已合并提炼进 `CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`，完整历史保留于 Git 提交 `2157b750`。
