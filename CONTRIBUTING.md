# 贡献指南（Gift 统一单仓 · 纯 Rust 2024 + Lean 4.36.0）

Gift（`v2.9` 统一单仓版）以 **Rust 2024 Edition**（`12` 个 Workspace Crate）、**Lean `4.36.0`**（`proofs/lean4/` 共 `57` 个零 `sorry` 形式化模块）与 **`< 16 KiB` 零 WASI WebAssembly 客户端边界**（`gift-client-wasm`）作为唯一活跃技术栈。原 `sec` 自托管控制面、GitHub CI 会话编排与宿主/环境管理参考代码以只读形式保留在 [`legacy/sec-ts-control-plane/`](legacy/sec-ts-control-plane/README.md) 供分期迁移至纯 Rust，不参与活跃构建与 CI 执行。

## 贡献前必读入口

1. [`README.md`](README.md) —— 仓库四层主从架构与快速验证入口；
2. [`ARCHITECTURE.md`](ARCHITECTURE.md) —— 单向权威流向与可信边界说明；
3. [`PROJECT_STATUS.md`](PROJECT_STATUS.md) —— 实测验证基线与当前状态入口；
4. [`AGENTS.md`](AGENTS.md) —— 仓库治理、写入准入与变更恢复铁律；
5. [`docs/README.md`](docs/README.md) —— 规范正文（`docs/spec/`）、决策记录（`docs/adr/`）、核心不变量（[`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](docs/engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)）与归档边界总索引。

> **严格单向真理源**：不得绕过规范正文手工篡改层 0 只读自动投影（`llms.txt`、`docs/MASTER_STATUS_TABLE.md`、`docs/.sync_lock.json`）。

## 开发环境依赖

根目录已锁定的最小工具链：

- **Rust 工具链**（`Cargo.toml` + `Cargo.lock`，`edition = "2024"`）；
- **WebAssembly 目标**：通过 `rustup target add wasm32-unknown-unknown` 安装；
- **Lean `4.36.0`**：通过 `elan` 安装，供 `proofs/lean4/` 核验。

## 核心红线与工程不变量

提交变更必须持续满足以下全部红线：

- **全仓现役零 `unsafe`**：全部活跃非 Wasm/非冻结 crate 强制启用 `#![forbid(unsafe_code)]`；
- **Wall 2 审计器极简可信基**：`gift-verifier` 严格维持 `{syn, sha2, blake3}` 三依赖；
- **Lean 零妥协形式核验**：`proofs/lean4/*.lean` 严格保持 `0 sorry`、`0 admit`、`0` 自定义 `axiom`；
- **零断链与 BLAKE3 零漂移**：任何规范或架构变更都必须执行 `giftc docs-sync .` 同步投影，并通过 `giftc docs-sync --verify-ssot .`（`broken_active_links == 0`）；
- **唯一权威**：禁止向活跃构建中重新引入 TypeScript/Bun 依赖，禁止制造平行的语法解析器或状态真相源。

## 推送前本地验证命令（默认最大并行）

```bash
cargo check --workspace --offline --all-targets
cargo test --workspace --offline
cargo build --offline -p gift-client-wasm --target wasm32-unknown-unknown --release
cargo run --offline -p gift-cli --bin giftc -- doctor
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .
bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version
```

低内存受限容器可改用 `bash scripts/verify_and_package_v27.sh --serial`。汇报验证结果时请如实给出实际执行的命令、覆盖修订、实测用例数及剩余边界，不得用局部测试通过代签全局完成。

## Issue、PR 与文档变更规范

- Issue 只追踪具体且有真实消费者与清晰退出条件的缺陷或有界提案；
- 文档改动遵守[`规格写作与完整性.md`](docs/GOVERNANCE.md#documentation-write-admission#documentation-write-admission)；
- [`legacy/sec-ts-control-plane/`](legacy/sec-ts-control-plane/README.md) 与 [`docs/archive/sec_control_plane_design/`](docs/archive/00_ARCHIVE_INDEX.md) 仅用于分期向 `crates/gift-ops` 迁入控制面能力时的只读对照。

## 许可协议

软件与可执行工程代码依据 **MPL-2.0** 协议贡献；设计规范与文档依据 **CC BY 4.0** 协议贡献。详见 [`LICENSES/README.md`](LICENSES/README.md) 与 [`REUSE.toml`](REUSE.toml)。
