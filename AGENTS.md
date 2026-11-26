# 编码代理协作规范（AGENTS.md）

本文件规定自动化编码代理（Coding Agents）在 Gift 仓库中执行阅读、修改、验证与文档维护任务时必须遵守的工程纪律。文中关键词 **MUST**（必须）、**MUST NOT**（严禁）、**SHOULD**（应当）与 **MAY**（可以）按 RFC 2119 语义解释。

## 1. 权威来源与单一写入者（SSOT / Single-Writer）

- 仓库内关键事实的权威来源限定为：[Cargo.toml](Cargo.toml)（11 个活跃 crate）、[BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)（模块与依赖边界）、[docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)（核心数字常量）及 [docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md)（实现与验证状态）。
- 代理 **MUST** 遵循单一写入者原则：派生文档仅作索引与指针，**MUST NOT** 在多处手工抄录易漂移的指标或自行定义第二套状态表。只读自动投影（`llms.txt`、`docs/MASTER_STATUS_TABLE.md`、`docs/.sync_lock.json`）由 `giftc docs-sync` 生成。

## 2. 零漂移原则与文档写入准入

- 写 `docs/` 前 **MUST** 核对 [docs/GOVERNANCE.md#documentation-write-admission](docs/GOVERNANCE.md#documentation-write-admission)。
- 任何涉及语言表层（`ADR-068`，14 个全局关键字、零 `@` 属性）、6 阶段单主干编译器、11 个 Rust crate、57 个 Lean 4.36.0 模块或 CLI 接口的修改，代理 **MUST** 在同一变更集中同步更新对应规范、ADR 或状态表。
- 代理 **MUST** 在变更完成后运行 `python3 scripts/check_ssot.py`，确保文档、清单与代码之间无静态漂移。

## 3. 禁止伪造验证（No Fabricated Verification）

- 代理 **MUST NOT** 宣称已通过任何未实际执行的编译、测试、证明检查或审计脚本。
- 汇报任务结果时，代理 **MUST** 如实区分“已实际执行并通过的命令”与“因环境限制未执行的检查”；标准验证入口为 `python3 scripts/check_ssot.py` 与 `bash scripts/verify_all.sh`。
- 代理 **MUST NOT** 将仅存在于 `docs/spec/` 的规范条目或 `ADR-068` 中的 `GAP-01..03` 表述为已完成实现。

## 4. 安全、边界与形式化硬约束

- 代理 **MUST NOT** 移除或放宽任何 crate 中的 `#![forbid(unsafe_code)]`。
- 代理 **MUST NOT** 在 `proofs/lean4/` 中引入 `sorry`、`admit` 或任何自定义公理，且 **MUST** 维持 `proofs/lean4/Audit/AxiomCheck.lean` 审计通过。
- 代理 **MUST NOT** 破坏 `gift-verifier`（3 依赖 Wall 2 验证器）的依赖边界，亦 **MUST NOT** 破坏 `gift-client-wasm` 的 `no_std` 属性及 `< 16 KiB` 产物体积预算。

## 5. 工作跟踪与提交纪律

- 代理 **SHOULD** 依据 [.github/work-tracking-contract.json](.github/work-tracking-contract.json) 与 [CONTRIBUTING.md](CONTRIBUTING.md) 组织分支、提交信息（Conventional Commits）与变更说明，并优先参考 [docs/engineering/ARCHITECTURE_STANDARD.md](docs/engineering/ARCHITECTURE_STANDARD.md) 与 [docs/engineering/ARCHITECTURE_RUNBOOK.md](docs/engineering/ARCHITECTURE_RUNBOOK.md)。
