# Gift `v0.2.0` 仓库与文档治理入口（Clean Spec v1.0 SSOT 指针）

> **文档定位**：本文档是 `docs/` 目录内的治理重定向指针，本身**不**持有独立于根目录的并行治理主权。
>
> **唯一权威事实源（Single Source of Truth, SSOT）**：
> - **规范与技术宪法唯一真源**：根目录 [**`spec/`**](../spec/00_CONSTITUTION_AND_BOUNDARIES.md)（**Clean Spec v1.0**，10 份核心规范 + 3 份附录 + 12 份机读清单，由 [`spec/SSOT_LOCK.json`](../spec/SSOT_LOCK.json) 锁定，通过 [`spec/machine/check_clean_spec.py`](../spec/machine/check_clean_spec.py) 机械校验）。
> - **社区与项目治理唯一权威**：根目录 [**`GOVERNANCE.md`**](../GOVERNANCE.md)（社区决策、RFC 流程、维护者生命周期、安全与行为准则）。
> - **可执行工作区与门禁权威**：[`Cargo.toml`](../Cargo.toml)（**`v0.2.0` Star-11 27-Crate 零外部依赖工作区**）、[`justfile`](../justfile)（`just dag`、`just sloc`、`just spec-check`、`just proofs`）与 [`proofs/lean4/`](../proofs/lean4/)（93 个 Lean 4.36.0 证明模块，`0 sorry`）。

## 权威条款与 `v0.2.0` 治理边界映射

<a id="documentation-identity-domains"></a>
- **规范主权与文档分层（原 §1）**：`v0.2.0` 起，全部现行规范性裁决统一收口于根目录 [`spec/`](../spec/00_CONSTITUTION_AND_BOUNDARIES.md)（Clean Spec v1.0）。`docs/README.md` 与 `docs/MASTER_STATUS_TABLE.md` 作为导航与实测状态总览视图；[`docs/adr/`](./adr/README.md) 下的 `v0.1` ADR、`docs/spec/`、`docs/architecture/` 及 `docs/archive/` 仅保留为**历史 `v0.1` 演进背景与只读归档**（历史 12 域登记见 [`docs/DOMAIN_OWNERSHIP.toml`](./DOMAIN_OWNERSHIP.toml)）。

<a id="documentation-write-admission"></a>
- **文档写入准入与不可豁免宪法底线（原 §2）**：可执行真源（`Cargo.toml`、`spec/machine/*`、`justfile`、`proofs/lean4/`）拥有最高裁决权。任何变更均须严守 `v0.2.0` Star-11 不可豁免底线：27-Crate 无环拓扑与 0 外部依赖（[`scripts/check_star11_dag.py`](../scripts/check_star11_dag.py)）、全仓 `#![forbid(unsafe_code)]`、TCB 硬 SLOC 上限（`gift-tcb-core <= 2,000`、`gift-verdict-mux <= 220`、`bin/gift-verifier <= 400`、12 个 `#![no_std]` 微核各 `<= 450`，[`scripts/check_tcb_sloc.py`](../scripts/check_tcb_sloc.py)），以及 Lean 4 `0 sorry / 0 admit / 0 custom axiom`（详见根 [`GOVERNANCE.md`](../GOVERNANCE.md) 与 [`TRUST_BOUNDARY.md`](../TRUST_BOUNDARY.md)）。

<a id="complete-change-closure"></a>
- **变更闭合、RFC 与发布纪律（原 §3–§4）**：实质性语言、TCB、证明或线协议变更须遵循 [`rfcs/README.md`](../rfcs/README.md) 与根 [`GOVERNANCE.md`](../GOVERNANCE.md) 审批流程，并在同一提交集合内通过 `just wave0-gate`（含 `check`、`clippy`、`test`、`dag`、`sloc`、`spec-check`、`proofs`）并同步更新 [`PROJECT_STATUS.md`](../PROJECT_STATUS.md) 与 [`OPEN_GAPS.md`](../OPEN_GAPS.md)；安全披露见 [`SECURITY.md`](../SECURITY.md)，版本稳定性见 [`STABILITY.md`](../STABILITY.md)。
