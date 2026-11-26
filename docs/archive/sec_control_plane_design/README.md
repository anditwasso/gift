# SEC 自托管研发控制面、GitHub CI 编排与宿主/环境管理参考归档（只读）

> **边界定位（`ADR-066` 双轨并举）**：
> - 旧 `sec` 语言句法、编译器多卷宗草案（`Vol0–Vol9`）与废弃备选已完全被 `v2.9` 纯 Rust 编译核（`~23.8 万行 Rust + 57 模块 Lean`）取代并清理，精炼规则已并入 [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](../../engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)。
> - 与此相对，**自托管研发控制面、GitHub CI 会话编排与宿主/环境管理**目前仅在 [`crates/gift-ops`](../../../crates/gift-ops/src/lib.rs)（`1,836` 行）完成了底层原语；完整的分阶段 Rust 迁移设计原型与参考规格集中归档于本目录及 [`legacy/sec-ts-control-plane/`](../../../legacy/sec-ts-control-plane/README.md)，供后续向纯 Rust 分期迁移（不执行任何 TypeScript/Bun）。

## 收录原件索引（11 份核心设计正文）

- [工作身份与续接](工作身份与续接.md)：Active Work Package / `source-checkpoint` / 自主恢复与有界源码采用。
- [验证与传输边界](验证与传输边界.md)：`--github-credential-store`、私有 `0700`/`0600` 校验、`repository_dispatch` / `workflow_run` 会话握手。
- [Git冻结与资源退役](Git冻结与资源退役.md)：生成物退役、辅助工作树物理收口与孤儿句柄清理。
- [协作与状态边界](协作与状态边界.md)：十职责总装与请求态界分。
- [实现供给与替换](实现供给与替换.md)：成熟外部能力接入、账本准入与退出。
- [约束强制与整体一致性](约束强制与整体一致性.md)：跨层系统闭环强制检查。
- [宿主生态与技术约束](宿主生态与技术约束.md)：依赖物化代际、Windows/Linux 宿主资源寿命。
- [持久化提交与恢复](持久化提交与恢复.md)：VerificationSession、Review 稳定性与事务恢复。
- [权限与资源管理](权限与资源管理.md)：执行许可、调试权与停止预算。
- [要求证据与裁决](要求证据与裁决.md)：Evidence/Verdict 分级与最小证据载荷。
- [主线前沿与准入](主线前沿与准入.md)：实施交付主线排序与验收门禁。
