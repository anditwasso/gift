# Gift 语言统一工程文档总入口（SSOT & Obsidian 图谱导航）

本目录是 **Gift 唯一单仓** 的规范文档中枢（可用 Obsidian 直接将 `docs/` 作为 Vault 打开查看双向关系图谱）。

## 一、层 1 唯一规范权威（SSOT）与裁决记录

- [00 · 宪法数字总账与语言边界](spec/00_CONSTITUTION_AND_NUMBERS.md)：3 不可约原语、12 全局 + 3 上下文关键词、双模式语法、14 级 Pratt 与 16KiB 零外部运行期预算。
- [M1 · 词法物理层规约](spec/M1_LEXER_PHYSICAL.md)：UTF-8 NFC、Stream-Safe $K \le 30$、12 类 Bidi Trojan-Source 防御、FE-02 续行律。
- [M2 · 句法结构与 CST/格式化规约](spec/M2_SYNTAX_CST_FMT.md)：FE-01 构造/块正交分离、`rowan` 无损 CST 与 `pretty` Wadler-Lindig 幂等格式化。
- [M3 · 作用域、模块与演化规约](spec/M3_SCOPE_MODULE_EDITION.md)：FE-03 零遮蔽与纯值局部性、Tarjan SCC DAG 与版次迁移。
- [M4 · 静态语义、精化类型与证明规约](spec/M4_SEMANTICS_TYPES_PROOFS.md)：FE-04/FE-05、`decide` 待决洞与 Wall-2 位宽压缩守恒。
- [M5 · 工具链、CLI、LSP 与文档同步规约](spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md)：FE-06 唯一入口、FE-07 Inlay Hints 与 `blake3` 失步引擎 `giftc docs-sync`。
- [架构决策记录（ADR）](adr/README.md)：含 `ADR-062` 等帕累托裁决与被否决方案（`Rejected`）、最小反例与诚实边界 `HB-*`。

## 二、层 0 只读自动投影与 ISO 42010 工程视图

- [系统完备性总表与实测投影（MASTER_STATUS_TABLE）](MASTER_STATUS_TABLE.md)（由 `giftc docs-sync` 自动生成，严禁手写）
- [ISO/IEC/IEEE 42010 工程架构标准与 SVG 视图](engineering/ARCHITECTURE_STANDARD.md)

## 三、仓库开发与文档维护协议（Layer B · 现行有效）

- [仓库开发规范](开发/README.md)：Agent 协作、工具协议、Git 冻结与工作身份续接。
- [文档维护体系](维护/README.md)：文档身份域、规格写作与完整变化闭合门禁。

## 四、历史设计与替代方案归档（只读隔离，不作现行规范）

- [完整历史归档总索引](archive/00_ARCHIVE_INDEX.md)：统一收录全部历史卷宗与 `sec` 早期方案：
  - `Vol0 ~ Vol9` 历史卷宗与 M1–M43 文档（`archive/` 根目录）
  - 原 `sec` 工程设计与规范正文 272 篇（[`archive/sec_original_design/`](archive/sec_original_design/README.md)）
  - 原 `sec` 替代草案与封存草稿 109 篇（[`archive/sec_alternatives/`](archive/sec_alternatives/README.md)）
