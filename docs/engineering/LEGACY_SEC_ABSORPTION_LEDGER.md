# 原 `sec` TypeScript 控制面（63.7 万行）吸纳与退役台账

本台账明确划分原 `sec` TS/Bun 控制面（`src/` 1,320 文件）中 **已由 Gift 语言降维淘汰的 60%** 与 **具备独立工程价值并向纯 Rust 吸纳的 40%**：

| 原 `sec` 子系统 | 占比 | 处置状态 | 纯 Rust 规范落位 |
| :--- | :---: | :--- | :--- |
| `src/compiler/ir/`, `align/`, `projection/`, `semantics/policies/`, `tools/documentation/` | ~60% | **已完全取代（冻结只读）** | `gift-v1-frontend` + `gift-kernel-checker` + `gift-cli/src/ssot_sync.rs`（纯 Rust BLAKE3 + 断链体检） |
| `src/adapters/filesystem/write-lease*.ts`（单写者原子写租约） | ~10% | **已纯 Rust 吸纳** | `crates/gift-runtime-ledger/src/workspace_governance.rs` (`LeaseManager`, `WriteLease`) |
| `src/compiler/semantic-impact/`（语义变更影响传播图） | ~10% | **已纯 Rust 吸纳** | `crates/gift-runtime-ledger/src/workspace_governance.rs` (`ImpactGraph`, `ImpactReport`) |
| `src/application/semantic-mutation-recovery*.ts`（隔离验证会话与恢复收据） | ~10% | **已纯 Rust 吸纳** | `crates/gift-runtime-ledger/src/workspace_governance.rs` (`VerificationSession`, `RecoveryReceipt`) |
| `src/adapters/providers/git/`, `src/adapters/mutation/atomic-source-publish.ts`, `hosted-action-coordination.ts` | ~10% | **待下阶段纯 Rust 吸纳（`gift-ops`）** | 规划落位 `crates/gift-cli/src/ops_repro.rs` 扩展，吸纳完成后整包迁出 `src/` 至只读归档仓 |
