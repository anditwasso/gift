> **语言**: [English](../../../../../docs/adr/ADR-079_LAYERED_MECE_OPEN_SOURCE_LICENSING_AND_CLA.md) | **简体中文**

---
id: ADR-079
title: "分层 MECE 开源许可架构、贡献者许可协议（CLA）与机械合规门禁"
status: accepted
date: 2026-12-03
generation: "Gen 6"
spec_domain: "Governance/Licensing/Supply-Chain-Compliance"
supersedes: []
superseded_by: []
depends_on:
  - ADR-075
  - ADR-078
---

# ADR-079：分层 MECE 开源许可架构、贡献者许可协议（CLA）与机械合规门禁

> **非规范性中文参考译本**：本文件对应规范性英文原件 [`ADR-079_LAYERED_MECE_OPEN_SOURCE_LICENSING_AND_CLA.md`](../../../../../docs/adr/ADR-079_LAYERED_MECE_OPEN_SOURCE_LICENSING_AND_CLA.md)。如存在表述差异，以规范性英文原件为准。

- **状态**：`Accepted`（已批准）
- **日期**：2026-12-03
- **裁决范围**：[`LICENSE`](../../../../../LICENSE)、[`REUSE.toml`](../../../../../REUSE.toml)、[`NOTICE`](../../../../../NOTICE)、[`CLA.md`](../../../../../CLA.md)、[`deny.toml`](../../../../../deny.toml)、[`scripts/check_license_headers.py`](../../../../../scripts/check_license_headers.py)
- **前序谱系**：与 [`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md)（三区零锁定 Rust-0 弹出）和 [`ADR-078`](ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md)（永久 Rust `giftc` 编译器与双墙 TCB 分离）保持一致。

## 1. 背景与问题

一门编程语言的单体仓库同时交付四类本质不同的产物：（1）在构建期执行的编译器与验证工具链，（2）链接进或发射进用户可执行文件的标准库与运行时组件，（3）与 Lean/Mathlib 生态对齐的形式化 Lean 4 证明库，以及（4）规范性标准与技术文档。在全部四类产物上套用单一许可证会造成不可调和的法律冲突：

1. **全仓宽松许可（全仓 `Apache-2.0` / `MIT`）**会允许云厂商或闭源商业方分叉并封闭核心 Wall-1 编译遍与 Wall-2 可信计算基（TCB）验证内核（`gift-tcb-core`、`gift-verifier`），却无需将改进回馈上游。
2. **全仓著佐权许可（全仓 `MPL-2.0` / `GPL` / `AGPL`）**会将静态链接传染或源码披露义务带入用户编译产物（`std/`、`gift-runtime`、弹出的 `rust0` 代码），导致企业法务直接禁用整门语言。
3. **非 OSI 源码可用许可（`BSL` / `SSPL`）**不符合 OSI 开源定义，会被 Linux 发行版与企业依赖白名单拦截，并损害开发者社区信任。

因此，Gift 必须建立**分层互斥且完备（MECE）开源许可架构**，配套清晰的贡献者许可协议（CLA）与自动化合规门禁。

## 2. 裁决：四层 MECE 许可与治理架构

Gift 将仓库内每一个文件划分为**四个互不相交的许可层级**，由 [`REUSE.toml`](../../../../../REUSE.toml)、[`deny.toml`](../../../../../deny.toml) 与 [`scripts/check_license_headers.py`](../../../../../scripts/check_license_headers.py) 机械强制执行。

### 2.1 四层 MECE 许可划分

| 层级 | 仓库路径与产物 | SPDX 许可证 | 裁决理据与下游影响 |
| :--- | :--- | :--- | :--- |
| **第一层：编译器、Wall-2 TCB、工具链与脚本** | `bin/giftc`、`bin/gift-verifier`、`bin/gift-ops`、`crates/gift-{syntax,ir,typeck,mem,effect,verify,codegen,lsp,ops-core,tcb-core,wasm-client}`、`tcb/*`、`editors/*`、`playground/*`、`scripts/*` | **`MPL-2.0`** | 文件级弱著佐权，具备明确专利授权及 GPLv2/GPLv3 次级许可兼容性。防止核心编译器与 Wall-2 验证器修改被静默闭源吞并，同时严格锁在构建期工具链边界之内。 |
| **第二层：用户链接运行时、标准库、契约、示例与生成产物** | `std/**`、`crates/gift-runtime/**`、`contracts/**`、`examples/**`、`benchmarks/**` 以及编译器生成的 `rust0` / Wasm / 原生脚手架代码 | **`Apache-2.0 WITH LLVM-exception`** | 提供明确专利授权与防御性专利终止条款，同时豁免因编译嵌入目标文件形态所触发的 Apache-2.0 第 4(a)、4(b)、4(d) 条署名/通知负担，并消除与 `GPL-2.0-only` 的链接不兼容。确保用户产物零著佐权传染、零二进制 `NOTICE` 负担。 |
| **第三层：形式化证明库** | `proofs/lean4/**` | **`Apache-2.0`** | 与上游 Lean 4（`leanprover/lean4`）及 Mathlib 许可保持一致，确保机械化定理与策略可与 Lean 生态无摩擦互操作。 |
| **第四层：规范与文档** | `docs/**`、`spec/*.md`、根目录文档（`README.md`、`ARCHITECTURE.md` 等） | **`CC-BY-4.0`** *（内嵌代码片段适用 **`MIT-0`** 豁免）* | 保护规范性标准的署名完整，同时对文档内嵌代码片段与示例给予 `MIT-0` 豁免，使开发者可将参考代码片段零署名成本地直接复用到任意闭源或开源项目中。 |

### 2.2 为何将 `MPL-2.0` 锁在工具链边界内不会被大厂禁用

大型企业（包括头部科技、金融、汽车与国防机构）的开源法务审查严格区分**构建期工具**与**运行时链接依赖**：

1. **对用户产物零传染**：`MPL-2.0` 严格限定于独立运行的构建期工具（`giftc`、`gift-verifier`、`gift-ops`）与编辑器/CI 工具链。凡进入用户编译产物或弹出 Rust-0 工作区的标准库、运行时与生成代码（`std/`、`crates/gift-runtime/`、生成脚手架）均采用 **`Apache-2.0 WITH LLVM-exception`**，用户可执行文件绝不链接任何 `MPL-2.0` 代码。
2. **文件级作用域区别于程序级强著佐权**：与 `GPL`/`AGPL` 不同，`MPL-2.0` 严格限定于文件级（第 3.3 条允许在“更大作品”中与闭源代码组合而不改变闭源部分许可），且包含明确专利授权（第 2.1(b) 条）。主流大厂法务策略普遍将 `MPL-2.0` 列为构建工具与独立二进制的可批准弱著佐权许可，而对 `AGPL-3.0` 与非 OSI 许可则采取一刀切禁用。
3. **`giftc eject` 零厂商锁定**：弹出的 Rust-0 工作区不包含任何 Gift 编译器 crate，运行时脚手架采用 `Apache-2.0 WITH LLVM-exception`（用户编写的领域逻辑 100% 归属用户自有许可），企业可无任何法律顾虑地采用或迁移退出 Gift。

### 2.3 贡献者许可协议（CLA）与机械合规门禁

1. **双轨 ICLA + CCLA（[`CLA.md`](../../../../../CLA.md)）**：外部贡献者签署个人（ICLA）或企业（CCLA）贡献者许可协议（参照标准 Apache 风格条款），确认入站贡献的版权与专利授权，在不要求转让版权的前提下保障项目长期治理清晰。
2. **REUSE 3.3 机器可读映射（[`REUSE.toml`](../../../../../REUSE.toml)）**：按路径权威声明全部四层的 SPDX 标注，使自动化 SBOM 生成器与企业许可扫描器确定性解析每一个文件。
3. **依赖许可白名单（[`deny.toml`](../../../../../deny.toml)）**：通过 `cargo-deny` 在 Wall-1 传递依赖上强制执行许可白名单（拒绝 `GPL`/`AGPL`/`SSPL`/`Unlicense` 及未批准许可），同时 Wall-2 保持严格零外部依赖。
4. **自动化文件头门禁（[`scripts/check_license_headers.py`](../../../../../scripts/check_license_headers.py)）**：机械校验每个受追踪源码文件顶部是否包含与 `REUSE.toml` 所在层级精确匹配的 `SPDX-License-Identifier`，在 CI 中对缺失或错配的文件头执行故障关闭。

## 3. 否决方案与权衡分析

| 否决方案 | 核心工程 / 法律失效模式 | 否决原因 |
| :--- | :--- | :--- |
| **全仓 `Apache-2.0`** | 允许云厂商或闭源方直接分叉并封闭 `giftc` 与 Wall-2 核心验证器（`gift-tcb-core`、`gift-verifier`），无需向社区回馈核心验证修复。 | 削弱核心编译器与验证 TCB 的可持续演进保护，且相比第二层采用 `Apache-2.0 WITH LLVM-exception` 并未给终端用户带来任何额外收益。 |
| **全仓 `GPL-3.0` 或 `AGPL-3.0`** | 触发企业法务一刀切禁用（尤其是 `AGPL-3.0` 在主流云厂商、金融与企业环境中几乎普遍被禁），即便用于构建工具与验证流水线也会显著阻碍商业采纳。 | 与 Gift 面向十大行业（`D01`–`D10`）企业级落地的目标直接冲突。 |
| **源码可用许可（`BSL-1.1` / `SSPL`）** | 不符合 OSI 开源定义；被 Linux 发行版、Debian/Fedora 打包及标准企业开源准入策略拒绝；损害开发者社区信任。 | 与基础编程语言及形式化验证工具链的公信力要求不兼容。 |
| **全仓 `MPL-2.0`** | 将 `MPL-2.0` 延伸至 `std/`、`crates/gift-runtime/` 与生成产物 `rust0`；静态链接与单态化内联会将文件级源码披露与署名边界模糊化，给闭源固件与 SaaS 二进制带来传染风险。 | 通过将 `MPL-2.0` 严格锁定在第一层（工具链）并将第二层（用户产物/运行时/标准库）划归 `Apache-2.0 WITH LLVM-exception` 彻底化解。 |

## 4. 后果与验证门禁

1. **四层零歧义归属**：所有新增 crate、标准库模块、形式化证明文件与文档必须（MUST）精确归入 [`REUSE.toml`](../../../../../REUSE.toml) 的四个互斥层级之一，并携带匹配的 `SPDX-License-Identifier` 文件头。
2. **强制 CI 门禁**：[`scripts/check_license_headers.py`](../../../../../scripts/check_license_headers.py) 与 [`deny.toml`](../../../../../deny.toml) 对全部拉取请求与发布产物执行机械把关，杜绝许可漂移或误引入未批准第三方 crate。
3. **商业与开源双向友好**：编译或弹出 Gift 程序的用户对所有链接的运行时/标准库享有无歧义的宽松授权（`Apache-2.0 WITH LLVM-exception`），对文档代码片段享有 `MIT-0` 零负担复用权，而核心工具链与 Wall-2 TCB 改进则在 `MPL-2.0` 下受到保护。
