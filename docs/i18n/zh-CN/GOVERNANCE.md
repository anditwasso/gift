> **语言**: [English](../../../GOVERNANCE.md) | **简体中文**

# Gift 项目治理宪章

本宪章是 Gift 唯一权威的治理文档。项目公开仓库位于 [anditwasso/gift](https://github.com/anditwasso/gift)。本文档规范项目托管、决策机制、维护者生命周期与仓库归属权。文中关键字 **MUST**、**MUST NOT**、**SHOULD** 与 **MAY** 均按 RFC 2119 与 RFC 8174 解释。

## 1. 适用范围与统一治理权威

本文档同时规范横跨 **27-crate 无环工作区** 的**社区治理**（决策权、共识机制、RFC、维护者生命周期、安全与行为准则升级）以及**仓库工程与文档主权**。

配套治理与操作索引：

- [`docs/governance/DOCS_ARCHITECTURE.md`](../../governance/DOCS_ARCHITECTURE.md) 与 [`docs/ARCHITECTURE.toml`](../../ARCHITECTURE.toml) —— 五平面文档标准与单一归属者注册表。
- [`docs/governance/WORLD_STANDARD_ENGINEERING_RULES.md`](../../governance/WORLD_STANDARD_ENGINEERING_RULES.md) 与 [`docs/governance/REPOSITORY_HYGIENE.md`](../../governance/REPOSITORY_HYGIENE.md) —— 工程质量门禁与发布卫生规程。
- [`docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md`](../../contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md) 与 [`docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md`](../../contributing/TEST_CODE_SEPARATION_CONSTITUTION.md) —— 文档语态纪律与 Wall 1 / Wall 2 测试代码物理分离规则。
- [`docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) —— 横跨规范、IR、运行时与文档的双轴 MECE 概念边界宪法。
- [`TRUST_BOUNDARY.md`](../../../TRUST_BOUNDARY.md) 与 [`docs/reference/SECURITY_AND_THREAT_MODEL.md`](../../reference/SECURITY_AND_THREAT_MODEL.md) —— Wall 1 / Wall 2 信任边界、6 层运行时栈、双污点格与威胁模型参考。
- [`MAINTAINERS.md`](MAINTAINERS.md) —— 与 [`.github/CODEOWNERS`](../../../.github/CODEOWNERS) 对齐的当前子系统归属映射与代码评审升级路径。
- [`STABILITY.md`](STABILITY.md) —— Semantic Versioning 2.0.0 保障、当前工作区的稳定性分级及 `1.0.0` 之后的 Edition 演进规则。
- [`SECURITY.md`](SECURITY.md) —— 私有漏洞披露与 TCB 安全响应策略。
- [`rfcs/README.md`](../../../rfcs/README.md) —— 面向语言、编译器、TCB 与形式化验证实质性变更的社区 RFC 流程。
- [`TRADEMARK.md`](TRADEMARK.md) —— 商标与品牌使用策略。

代码与可执行工件采用 MPL-2.0 许可；文档与散文规范采用 CC-BY-4.0 许可。按路径区分的许可条款参见 [REUSE.toml](../../../REUSE.toml)，声明信息参见 [NOTICE](../../../NOTICE)。

## 2. 指导技术原则

所有治理决策 MUST 维护项目的基石工程不变量：

1. **确定性验证主权**：语言合法性、类型/效应健全性与安全保障完全由确定性静态分析、独立验真与显式人工评审决定。非确定性启发式方法或外部 LLM 推理 MUST NOT 进入编译器热路径或可信计算基（TCB）。
2. **极简正交表层（`Clean Spec v1.0`）**：面向用户的语言表层锚定在冻结的零重载 **21 词** LL(1) 语法（`17` 个全局关键字 + `2` 个上下文关键字 + `2` 个循环域关键字；主编译路径零 `@`、`;`、`/* */`、`?.`、`usize`、`unsafe` 或 `rustc`）。
3. **零依赖独立 TCB（`tcb_island`）**：独立 TCB（`crates/gift-tcb-core/`、`tcb/gift-verdict-mux/`、`bin/gift-verifier/` 及 `tcb/gift-mk-*` 中的 12 个 `#![no_std]` 微核）MUST 强制执行 Wall-2 硬安全不变量（**零**外部 crate 依赖、全部 14 个库 crate `#![no_std]`、`#![forbid(unsafe_code)]`、`src/` 中**零**内联 `#[cfg(test)]` 代码，以及与全部 12 个非 TCB 编译器/运行时 crate 的完全可达性隔离；零任意 LOC/SLOC 上限）。
4. **机械化形式健全性**：[`proofs/README.md`](../../../proofs/README.md) 中的形式化证明 MUST 保持 `0 sorry`、`0 admit`、`0` 自定义 `axiom` 以及无环领域结构，由 [`proofs/lean4/Audit/AxiomCheck.lean`](../../../proofs/lean4/Audit/AxiomCheck.lean) 审计。
5. **双轴 MECE 与工程诚实原则**：规范与代码 MUST 保持两两互斥的归属权与失败关闭的内部边界（[`RFC-005`](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)）；公开陈述 MUST 严格区分已验证实现、冻结规范、统一 `T0`–`T3` 证明层级、可判定性边界与未闭合缺口（[`OPEN_GAPS.md`](../../../OPEN_GAPS.md)、[`PROJECT_STATUS.md`](../../../PROJECT_STATUS.md)）。

## 3. 社区角色

### 3.1 社区参与者

任何使用 Gift、提交 Issue、参与讨论、评审提案或参加社区活动的人均为社区参与者。所有参与者 MUST 遵守 [`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md)。

### 3.2 贡献者

贡献者依据 [`CONTRIBUTING.md`](CONTRIBUTING.md) 提交 Pull Request、缺陷报告、测试、Lean 4 证明、文档改进或 RFC。贡献者不持有常设管理权限，但可参与所有公开设计与 RFC 评审。

### 3.3 评审者

评审者是在一个或多个子系统（编译器、形式化证明、安全/TCB、运行时/运维、文档与规范）中获维护者认可领域专长的常驻贡献者。评审者负责分流 Issue、为 PR 和 RFC 提供技术评审，并协助核查静态与形式化门禁合规性。

### 3.4 维护者

维护者是仓库的托管人，持有合入、发布与治理投票权。当前代码归属者记录于 [CODEOWNERS](../../../.github/CODEOWNERS)。维护者职责包括：

- 评审并批准 [`.github/CODEOWNERS`](../../../.github/CODEOWNERS) 与 [`MAINTAINERS.md`](MAINTAINERS.md) 所覆盖路径下的 Pull Request。
- 引导 RFC 推进、发起最终意见征询期（FCP）并记录正式裁决。
- 强制执行稳定性保障（[`STABILITY.md`](STABILITY.md)）、安全边界（[`BOUNDARY_MANIFEST.json`](../../../BOUNDARY_MANIFEST.json)、[`SECURITY_AND_THREAT_MODEL.md`](../../reference/SECURITY_AND_THREAT_MODEL.md)）与静态/形式化 CI 门禁。
- 依据 [`SECURITY.md`](SECURITY.md) 协调私密安全公告，并执行 [`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md)。

### 3.5 启动阶段与未来工作组

项目当前有一名活跃维护者。随着维护者团队扩大，团队 MAY 通过共识设立子系统工作组，同时保留跨子系统的宪法级监督权。

## 4. 决策流程

Gift 采用借鉴 Rust 与 CNCF 项目治理的分层共识寻求模型：

### 4.1 常规技术变更

缺陷修复、测试补充、文档更新、保持语义不变的内部重构以及对实验性工具的非破坏性改进，由相关子系统评审者通过**惰性共识（lazy consensus）**决定，并需满足：

1. 至少一名维护者批准；当至少有两名活跃维护者时，涉及核心编译器语义或证明的变更需第二人复审。单一维护者在合入前 MUST 在 PR 中记录其评审意见及精确修订版本的 CI 证据，且记录 MUST 标明任何未能独立复审的项。
2. 通过全部宪法级工作区门禁（`python -B scripts/verify_v02_world_standard.py`、`just docs-check`、`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace`）。
3. 实现代码、测试与文档的跨层闭环（[文档注册表](../../ARCHITECTURE.toml)）。

### 4.2 实质性语言、TCB、证明与架构变更

任何修改 21 词语法、调整 `tcb_island` 边界或 `BOUNDARY_MANIFEST.json`、变更 Lean 4 健全性义务、修改 [`STABILITY.md`](STABILITY.md) 中冻结表层或引入新公开线协议/ABI 契约（`GFC3-v1`、`GFI2`、`GFTSPAN1`、`GFABI1`）的变更，MUST 遵循 [`rfcs/README.md`](../../../rfcs/README.md) 中的 RFC 流程：

1. 使用 [`rfcs/0000-template.md`](../../../rfcs/0000-template.md) 提交完整的 RFC 提案。
2. 技术评审收敛后，由维护者发起 **10 个自然日的最终意见征询期（FCP）**，公布拟议处置（合入、关闭或延期）。
3. FCP 期间提出的任何未解决且具备充分技术依据的异议都将暂停处置，直至问题得到回应。
4. 提案通过需达成维护者共识（无未解决的正式否决），且在更新规范合入时须于 [`docs/adr/README.md`](../../adr/README.md) 下同步记录对应的规范性 ADR。

### 4.3 宪法底线（不可豁免不变量）

常规 Pull Request 与标准惰性共识 MUST NOT：

- 绕过或移除活跃工作区 crate 中的 `#![forbid(unsafe_code)]`。
- 向 **Wall 2** 的 `src/`（`crates/gift-tcb-core`、`tcb/`、`bin/gift-verifier`）引入外部 crate 依赖或内联 `#[cfg(test)]` 代码，或在 `Cargo.toml` 显式 Cargo 特性门控之外向 Wall 1 引入未经审查的外部 crate，或违反 `tcb_island` DAG 隔离（`scripts/check_star11_dag.py`）与 Wall-2 硬安全不变量（`scripts/check_tcb_sloc.py`：`0` 外部依赖、`#![no_std]`、`#![forbid(unsafe_code)]`、`0` 内联测试；零任意 LOC/SLOC 上限）。
- 在 `proofs/lean4/` 中引入 `sorry`、`admit` 或自定义公理。
- 削弱三级证据格（`crates/gift-tcb-core` 与 Clean Spec `06` 中的 `Trust ⊑ Dst ⊑ Proven`）或允许证明洗白。
- 破坏 Zone A/B/C 隔离、双轴 MECE 概念边界（[`RFC-005`](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)）或独立的 `GFC3-v1` 验真机制（`crates/gift-tcb-core/`、`tcb/gift-mk-*`、`bin/gift-verifier/`）。

任何试图修改上述宪法不变量的提案均需走正式 RFC、至少 **14 个自然日的 FCP**，并获得全部活跃维护者的**一致同意**。

### 4.4 投票与升级

经善意技术讨论仍无法达成共识时，任意维护者均可发起正式投票：

- **法定人数**：至少三分之二（2/3）的活跃维护者须参与（投票或弃权）。
- **通过门槛**：标准治理与 RFC 升级需有效票（不含弃权）的**三分之二（2/3）绝对多数**通过；宪法底线变更（§4.3）除外，须一致同意。
- **公开记录**：投票结果与书面理由 MUST 公开记录在对应的 RFC、Issue 或 Pull Request 上（涉密安全或行为准则事项除外）。

## 5. 维护者生命周期

### 5.1 提名与入职

任意活跃维护者均可基于候选人在代码、形式化证明、规范或社区评审方面的持续高质量贡献提名其成为维护者。提名需满足：

1. 书面推荐信，总结被提名人的技术履历与子系统方向。
2. 获活跃维护者三分之二（2/3）绝对多数批准，且无未解决的行为准则或安全顾虑。
3. 被提名人书面接受，随后更新 [`MAINTAINERS.md`](MAINTAINERS.md) 与 [`.github/CODEOWNERS`](../../../.github/CODEOWNERS)。

### 5.2 自愿卸任与荣誉维护者（Emeritus）状态

维护者可随时通知其他维护者卸任。在良好信誉下卸任的维护者可被列为 **Emeritus（荣誉维护者）** 以表彰过往贡献；其仓库写入权限将被收回，但仍保留社区话语权。

### 5.3 不活跃处理

若某维护者连续 **6 个月**无可见项目活动（提交、评审、RFC 参与或安全/治理事务），其余维护者将尝试私下联系。若 30 天内无回复，或该维护者确认无法继续活跃，其状态将转为 Emeritus 以确保法定人数与安全权限准确。Emeritus 维护者可经活跃维护者简单共识申请复职。

### 5.4 除名

维护者如严重违反 [`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md)、故意违背 [`SECURITY.md`](SECURITY.md) 中的私密漏洞披露机制，或持续实施损害项目技术完整性的行为，可被除名。除名需其余全部活跃维护者的三分之二（2/3）绝对多数投票通过。

## 6. 可执行真相与仓库卫生

全部仓库知识均锚定于**双核可执行真相**（[`Cargo.toml`](../../../Cargo.toml) 中的 **27-crate 无环 Rust 2024 工作区** 与 [`proofs/lean4/Gift.lean`](../../../proofs/lean4/Gift.lean) 中的 Lean 4 证明套件）：

1. **文档权威**：[Clean Spec](../../../spec/README.md) 定义规范性行为；Cargo 清单、CLI 实现、Lean 工程与可执行检查提供实现证据；规范与实现间的差距记录于 [OPEN_GAPS.md](../../../OPEN_GAPS.md)；[文档索引](../../README.md) 说明留存记录的生命周期。
2. **研究与决策溯源**：为退役材料保留精确源修订版本与路径，并将适用决策及未验证义务承接至当前归属者。[文档架构](../../governance/DOCS_ARCHITECTURE.md) · [Git 溯源](../../archive/README.md)
3. **机械化验证棘轮**：每个 PR MUST 通过 `scripts/check_star11_dag.py`、`scripts/check_tcb_sloc.py`、`spec/machine/check_clean_spec.py`、`scripts/check_documentation.py`、`scripts/verify_v02_world_standard.py`、`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace`。

### 6.1 分支、Git 标签与发布

- `main` 是唯一长期分支。每个远程主题分支 MUST 对应一名维护者或一个活跃 Pull Request。通过附带精确提交头（exact-head）CI 证据的 Pull Request 合入，并在合入前解决全部活跃评审讨论串。GitHub 会自动删除已合入的主题分支。删除其他任何分支前，须先读取远端尖端及所有未关闭 PR 的 head/base 引用。
- 已发布的版本标签 MUST 保留原始对象 ID。`archive/*` 标签 MUST 标明保留的源提交尖端及保留理由。在删除唯一可达该历史的分支前，须重新从远端读取该标签并核对其目标。[仓库收尾记录](../../governance/REPOSITORY_HYGIENE.md) 记录所有保留引用。
- 规范发布标签与资产须遵循[发布流程](../../governance/REPOSITORY_HYGIENE.md#release-procedure)。明确区分已存在标签与其发布状态；发布草稿前须由 GitHub 确认不可变性。
- 规范仓库托管于 [anditwasso/gift](https://github.com/anditwasso/gift)。账户权限、启用的工作流与生效的代码扫描规则由 GitHub 控制；对不可用的平台控制项应如实报告为不可用，并保留仓库自身检查的证据。

### 6.2 Issue、评审与讨论

- 每个未关闭的 Issue MUST 描述一项可落地的 Gift 成果，并具备责任人、当前证据或消费方以及可观测的验收标准。被替代的 Issue 须保留关闭原因与证据或后继链接。现有 Issue 表单用于收集修订版本与观测到的问题。
- 确保已授权读者可继续查阅历史 PR 对话与作者署名。使用 Checks 承载自动化状态，机器人需要评论时更新既有摘要。仅在具体事件确有必要时采取内容管理措施。保留历史标签，仅在核查其历史与当前消费方后方可移除未用标签。
- 通过 [`.mailmap`](../../../.mailmap) 规范化已核实的历史作者别名。新提交使用已验证的仓库身份，同时保留既有对象与机器人署名。

## 7. 安全、行为准则与品牌权威

- **安全**：漏洞接收、禁运协调与公告发布遵循 [`SECURITY.md`](SECURITY.md) 与 [`docs/reference/SECURITY_AND_THREAT_MODEL.md`](../../reference/SECURITY_AND_THREAT_MODEL.md)。安全公告 MAY 在公开披露前私下拟定。
- **行为准则**：执行遵循 [`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md)。维护者在与自身存在直接利益冲突的行为准则事项中须主动回避。
- **商标**：Gift 名称、`giftc` 标识与官方徽标的使用受 [`TRADEMARK.md`](TRADEMARK.md) 规范。

### 7.1 分层 MECE 开源许可与贡献者许可协议（CLA）

Gift 在 [`REUSE.toml`](../../../REUSE.toml)、[`NOTICE`](../../../NOTICE) 与 [`LICENSES/`](../../../LICENSES/) 中维护严格的四层 MECE 开源许可边界：

| 层级 | 路径范围 | 许可协议 |
| :--- | :--- | :--- |
| **核心编译器、工具链、Wall-2 TCB 与脚本** | `crates/*`（不含 `gift-runtime`）、`tcb/*`、`bin/*`、`compiler/*`、`scripts/*`、`spec/machine/*` | **MPL-2.0** |
| **用户产物层** | `std/*`、`crates/gift-runtime/*`、`contracts/*`、`examples/*`、`benchmarks/*`、`playground/*` 及编译器生成/弹出的 `rust0` 输出 | **Apache-2.0 WITH LLVM-exception** |
| **形式化证明套件** | `proofs/lean4/*` | **Apache-2.0** |
| **文档与规范性自然语言标准** | `docs/*`、`spec/*.md`、`*.md` | **CC-BY-4.0**（内嵌代码片段同步适用 **MIT-0** / **Apache-2.0** 豁免） |

所有贡献者除遵循 DCO `Signed-off-by:` 署名外，还 MUST 签署 [`CLA.md`](../../../CLA.md)（个人签署 ICLA、企业签署 CCLA），以保障项目跨层许可合规、安全关键认证工具包演进及可选商业双许可空间。

## 8. 修订

本宪章的修订 MUST 通过 Pull Request 或 RFC 提出，经历至少 **14 个自然日的公开意见征询期**，并获得活跃维护者**三分之二（2/3）绝对多数**批准。
