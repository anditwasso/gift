# Gift Unified Monorepo (`v2.9 Sovereign Pure-Rust Edition`)

> **权威入口**：本仓库是 Gift 语言形式化规范、Lean 4.36.0 机械证明、纯 Rust 2024（`#![forbid(unsafe_code)]`）11-Crate 编译器与运维控制面的唯一单仓（SSOT）。工程治理与文档规范见 [`docs/GOVERNANCE.md`](docs/GOVERNANCE.md) 与 [`docs/README.md`](docs/README.md)。

## 四层严格单向主从架构

1. **层 1 · 唯一设计规范权威（SSOT）**：[`docs/spec/`](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)（11 份规范：`SPEC-CONST-00`、`SPEC-M1`–`SPEC-M8`、`SPEC-INFO-01`、`SPEC-INFO-02` + `docs/spec/ref/` 机器可读基准）与 [`docs/adr/`](docs/adr/README.md)（`ADR-056`–`ADR-070` 及 [`ADR_LINEAGE_MASTER.md`](docs/adr/ADR_LINEAGE_MASTER.md)）。
2. **层 2 · 形式化证明（Lean 4.36.0）**：`proofs/lean4/`（全部 **57** 个 `.lean` 模块，0 `sorry` / 0 `admit` / 0 自定义 `axiom`，**1,393+** 定理）。
3. **层 3 · 纯 Rust 2024 工作区**：`crates/`（11 个 crate：含 `gift-v1-frontend`、`gift-cli` 统一二进制 `giftc`、独立 3 依赖 Wall 2 验证器 `gift-verifier`、`< 16 KiB` `no_std` Wasm 客户端 `gift-client-wasm`、`gift-ops` 纯 Rust 控制面及全套 E2E 门禁）。
4. **层 0 · 只读自动投影与核心工程视图**：[`llms.txt`](llms.txt) 与 [`docs/MASTER_STATUS_TABLE.md`](docs/MASTER_STATUS_TABLE.md)（由 `giftc docs-sync` 消费 `blake3` 哈希自动计算，严禁手写），配合 [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](docs/engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)、[`ARCHITECTURE_STANDARD.md`](docs/engineering/ARCHITECTURE_STANDARD.md)（24 张 ISO/IEC/IEEE 42010 SVG 视图）与 [`ARCHITECTURE_RUNBOOK_V29.md`](docs/engineering/ARCHITECTURE_RUNBOOK_V29.md)。

## 工程治理与历史隔离边界

- [工程治理与文档协议](docs/GOVERNANCE.md)：单向权威链、规范写入准入、完整变化一次闭合、ASMRVE 审查与 Hosted CI 预算红线。
- [归档总索引](docs/archive/00_ARCHIVE_INDEX.md)：全部历史卷宗、旧版中文治理原文与过渡期工程台账已统一归档至 `docs/archive/`（只读隔离）；原 `legacy/`、`schema/`、`examples/第一层作者/` 与 `gift-author-kernel` 已按 [`ADR-070`](docs/adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 彻底退役至 Git 历史，全仓边界清单见 [`BOUNDARY_MANIFEST.json`](BOUNDARY_MANIFEST.json) 与 [`ADR-069`](docs/adr/ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md)。

## 快速验证命令（纯 Rust 2024 + Lean 4.36.0）

```bash
cargo test --offline --workspace
cargo build --offline -p gift-client-wasm --target wasm32-unknown-unknown --profile gift-wasm-client
cargo run --offline -p gift-cli --bin giftc -- doctor
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .
bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version
```
