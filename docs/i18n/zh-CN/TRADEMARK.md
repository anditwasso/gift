> **语言**: [English](../../../TRADEMARK.md) | **简体中文**

# Gift 商标与品牌使用策略

本策略规范与 Gift 编程语言及编译器工具链（`https://github.com/sec-platform/gift`）相关的 **Gift** 名称、标识与徽标的使用。

## 1. 目的及与著作权许可的分离

Gift 项目依据 Mozilla Public License, v. 2.0（[`LICENSE`](../../../LICENSE)）发布源代码，并依据 Creative Commons Attribution 4.0 International License 发布文档与规范性技术文档，具体条款见 [`REUSE.toml`](../../../REUSE.toml) 与 [`NOTICE`](../../../NOTICE)。

著作权与专利许可**并不**授予商标权。你可以依据上述许可自由审阅、编译、再分发及分叉（fork）Gift 软件与文档，但使用 Gift 名称与标识的权利仅受本策略及适用商标法管辖。本策略旨在鼓励社区采用与清晰沟通，同时防止用户对官方发布、合规性与验证保障产生混淆。

## 2. 受保护标识

本策略适用于以下标识（统称“Gift 标识”），无论其是否已注册：

- 与编程语言、编译器、验真器、形式化规范或软件开发工具链关联使用的文字商标 **“Gift”**。
- 工具链标识符 **`giftc`** 以及包/组织命名空间 **`gift-lang`**。
- 官方仓库（`https://github.com/sec-platform/gift`）发布的任何官方 Gift 徽标、文字徽标、图标或合规性徽章。

## 3. 允许的使用方式（无需事先书面许可）

在保证表述真实、不具贬损性且不暗示官方赞助或背书的前提下，你无需事先书面许可即可以下列方式使用 Gift 标识：

1. **事实性与指称性引用**：在技术文章、学术论文、书籍、博客、演讲、文档或对比基准测试中指称 Gift 语言、编译器、规范或形式化证明。
2. **未修改再分发**：依据 [`LICENSE`](../../../LICENSE) 原样再分发从 Gift 官方仓库获取的未修改源码或二进制发行版，并完整保留所有著作权、许可与 [`NOTICE`](../../../NOTICE) 声明。
3. **生态包、库与工具**：说明独立库、编辑器插件、格式化集成、宿主适配器或教学资源支持 Gift（例如 “`acme-lsp` for Gift” 或 “Gift syntax highlighting for Editor X”），前提是该项目拥有独立名称且不以官方 `gift-lang` 包名开头或冒充官方包。
4. **社区聚会与非商业活动**：在本地非商业用户组、学习小组或技术聚会中描述性地使用 Gift 名称（例如 “Gift Berlin Meetup”），前提是活动页面明确说明其由社区组织，并非 Gift 项目官方活动。
5. **描述性分叉署名**：在文档与许可声明中如实说明分叉或衍生项目“基于 Gift（based on Gift）”或“分叉自 Gift（forked from Gift）”，同时为衍生作品使用独立的主名称。

## 4. 受限的使用方式（须事先书面许可）

以以下任何方式使用 Gift 标识前，你 MUST 事先获得 Gift 项目托管人（见 §6）的书面许可：

1. **修改后的编译器、验真器或语言方言**：你 MAY 依据 [`LICENSE`](../../../LICENSE) 分叉并修改 Gift，包括修改 Clean Spec 语法、编译器趟、Wall-2 验真器（`crates/gift-tcb-core/`、`tcb/`、`bin/gift-verifier/`）或 Lean 4 证明假设。但你 MUST NOT 以“Gift”或 `giftc` 名称分发修改后的二进制文件、编译器或方言，从而暗示其为官方 Gift 发行版或满足官方 Gift 验证不变量。
2. **暗示官方背书或隶属关系**：以暗示你的公司、产品、服务、培训课程或出版物获得 Gift 项目或 `@QzCrane` 官方背书、赞助、认证或运营的方式使用 Gift 标识。
3. **域名、组织名与社交账号**：注册以“Gift”或 `gift-lang` 为主品牌的域名、GitHub 组织、包仓库命名空间或社交媒体账号，从而可能令用户误以为该渠道为官方渠道。
4. **商业产品、付费服务与周边商品**：将 Gift 标识作为商业软件产品、付费托管或验证服务、付费认证项目或商业周边商品的主品牌组成部分。
5. **篡改官方徽标**：修改、扭曲、在已发布品牌指南之外重新配色，或将官方 Gift 徽标与第三方标识组合为复合徽标。

## 5. 合规性与验证声明

由于 Gift 以确定性编译、冻结 Clean Spec 语法、`#![forbid(unsafe_code)]` 与独立 Wall-2 验真为核心，准确的合规性声明对用户至关重要：

- 任何工具链、分叉或实现 MUST NOT 宣称自己为 **“Gift Conformant”** 或 **“Gift Wall 2 Verified”**，除非其在不削弱证据格或 [Wall-2 TCB 边界](../../../TRUST_BOUNDARY.md)的前提下，完整满足 [Clean Spec v1.0](spec/00_CONSTITUTION_AND_BOUNDARIES.md)、[`STABILITY.md`](STABILITY.md) 中的冻结不变量及相应验证门禁。
- 部分实现或实验性原型 SHOULD 清晰标注其覆盖范围（例如“Gift P-1 实验性部分解析器”）。

## 6. 许可申请、咨询与滥用举报

如果你不确定某项拟议使用是否被允许、希望申请书面许可，或需要举报疑似滥用 Gift 标识的行为，请通过官方仓库（`https://github.com/sec-platform/gift`），经 [`MAINTAINERS.md`](MAINTAINERS.md) 与 [`.github/SUPPORT.md`](.github/SUPPORT.md) 列出的治理与支持渠道联系项目托管人。

## 7. 策略更新

`@QzCrane` 可依据 [`GOVERNANCE.md`](GOVERNANCE.md) 定期更新本策略。实质性变更将通过仓库公告并在发布时生效。
