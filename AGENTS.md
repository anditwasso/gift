# Gift 仓库与设计入口

先核当前用户目标、授权对象与必须保持的结果。**当前唯一权威规范**由 [`docs/spec/`](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`docs/adr/`](docs/adr/README.md)、[`proofs/lean4/`](proofs/lean4/) 与 [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](docs/engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md) 共同承担；冲突权衡与遗留处置裁决见 [`ADR-066`](docs/adr/ADR-066_Truth_Alignment_And_Conflict_Resolution.md)、[`ADR-068`](docs/adr/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) 与 [`ADR-069`](docs/adr/ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md)。历史归档位于 [`docs/archive/`](docs/archive/00_ARCHIVE_INDEX.md) 及 Git 提交 `2157b750`，严禁反向覆盖当前设计。

写 `docs/` 前先过 [规范文档写入准入](docs/GOVERNANCE.md#documentation-write-admission)：实现、测试、重构、文件布局、提交或一次运行事实没有改变稳定公共合同、架构责任、长期保证、理由或未决时，**docs 写集保持为空**。只有真实规范语义变化才回到唯一正文，并同步相交结构、图、身份与实际消费者；只读自动投影（`llms.txt`、`docs/MASTER_STATUS_TABLE.md`、`docs/.sync_lock.json`）由 `cargo run --offline -p gift-cli --bin giftc -- docs-sync .` 生成，**严禁手工编辑**，日常核验使用 `cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .` 与 `doctor`。完整规则见 [`docs/GOVERNANCE.md`](docs/GOVERNANCE.md#documentation-identity-domains)。

## 工作追踪身份

仓库工作的身份层级由 [工作追踪合同](config/repository/work-tracking-contract.json) 固定。G 是根目标，U 是稳定问题主题；两者都不是开发 task、GitHub Issue 或进度单位。真正可执行且有作用边界的工作由 Active Work Package/operation 承担，commit、branch、PR 和 Evidence 只证明或运输相应结果，不反向创造工作身份。

完整机制变更先遵守 [完整变化的一次闭合](docs/GOVERNANCE.md#complete-change-closure)，再按短时工具预算实施；不以局部 PASS 或文件存在代签全链完成。规范写入准入也覆盖原文的真实错误与遗漏，不是“没有代码变化就不许修文档”。

## 仓库实施与恢复

以下行为准入由 [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](docs/engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md) 与 [`docs/GOVERNANCE.md`](docs/GOVERNANCE.md) 统一规范：

1. 新任务、续跑、压缩恢复与实施前先绑定 live main、exact candidate、工作区与有效操作范围。状态只给 continuation，不签发作用权；unresolved/invalid 只阻断依赖它的动作，不能由 PR、branch 或测试绿色补足权限。
2. 写入前核唯一写者、前像、dirty 归属及并发。保护用户和无关工作，不 reset/stash/restore/格式化/清理或纳入交付。当前用户授权决定提交、推送、合并、发布、安装和删除的作用上限。**最新明确用户限制优先**。
3. 从可观察终态做删除反事实，判断保留对象的独立价值、真实消费者、失败恢复、并发、资源、外部能力、迁移及验证成本；展示、路径、摘要与测试 seam 不创造事实或权限。
4. 一个 logical run 保持一个 mutable candidate。只有独立结果与 owner/文件边界明确、并行有实际收益时委派；子任务权限只收窄，协调 owner 保留授权、架构裁决、集成、验证和收口，不能让多个 writer 修改同一 owner。
5. 编辑期执行最小有效哨兵；frozen 对象才生成完整证据。**Hosted evidence budget 是硬约束**：GitHub Actions、CodeQL 及其他托管 CI 只用于最终候选上无法由本地/静态等价证明的必要证据，不用于探索、试错或调参。
6. 失败先定位 owner、失效前提、影响闭包和恢复入口，不用扩大 timeout、切换 Provider、删测试或重复运行绕过。
7. 作用后取得真实 settlement/readback（纯 Rust 原语见 `crates/gift-ops`）；完成声明严格区分设计、源码、局部测试、全量 Gate、远端入库与合并状态。
