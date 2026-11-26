# Gift 语言统一工程文档总入口（SSOT & Obsidian 图谱导航）

本目录是 **Gift 唯一单仓** 的规范文档中枢（可用 Obsidian 直接将 `docs/` 作为 Vault 打开查看双向关系图谱）。

## 一、层 1 唯一规范权威（SSOT）与裁决记录

- [00 · 宪法数字总账与语言边界](spec/00_CONSTITUTION_AND_NUMBERS.md)：3 不可约原语、14 全局 + 3 上下文 + 2 循环关键词、单一 `{ ... }` 块与 16KiB 零外部运行期预算。
- [信息表征标准（SPEC-INFO-01）](spec/INFORMATION_REPRESENTATION_STANDARD.md)：单仓规范元数据与机器可读表征基准。
- [世界标准信息架构与零漂移文档规范（SPEC-INFO-02）](spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md)：6 维正交信息架构、ISO 42010 视图与 6 条零断链铁律。
- [M1 · 词法物理层规约](spec/M1_LEXER_PHYSICAL.md)：UTF-8 NFC、Stream-Safe $K \le 30$、12 类 Bidi Trojan-Source 防御、FE-02 续行律。
- [M2 · 句法结构与 CST/格式化规约](spec/M2_SYNTAX_CST_FMT.md)：FE-01 构造/块正交分离、`rowan` 无损 CST 与 `pretty` Wadler-Lindig 幂等格式化。
- [M3 · 作用域、模块与演化规约](spec/M3_SCOPE_MODULE_EDITION.md)：FE-03 零遮蔽与纯值局部性、Tarjan SCC DAG 与版次迁移。
- [M4 · 静态语义、精化类型与证明规约](spec/M4_SEMANTICS_TYPES_PROOFS.md)：FE-04/FE-05、`decide` 待决洞与 Wall-2 位宽压缩守恒。
- [M5 · 工具链、CLI、LSP 与文档同步规约](spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md)：FE-06 唯一入口、FE-07 Inlay Hints 与 `blake3` 失步引擎 `giftc docs-sync`。
- [M6 · UI/客户端边界与 Pass-5 因果投影规约](spec/M6_UI_CLIENT_BOUNDARY_PASS5.md)：`< 16 KiB` Wasm 校验、`StaleView<E>` 4 态机与 `DbspZSet` 增量投影。
- [M7 · `Rust-0` 语法边界与独立 Wall 2 验证器宪法](spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)：`Rust-0` 允许/禁用语法清单、6 项补偿机制与 `GFC1 v2` 双哈希证书。
- [M8 · 16 格证明矩阵、30 学科理论与自举坩埚闭环](spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md)：`G-01`–`G-20` 四跳四公理闭环、`T-01`–`T-30` 与冯·诺依曼自举坩埚。
- [架构决策记录（ADR）](adr/README.md)：`ADR-056`–`ADR-069` 帕累托裁决、单一表层收敛与世界标准处置。
- [不可变架构决策谱系总表（ADR-001 – ADR-069）](adr/ADR_LINEAGE_MASTER_001_TO_065.md)：6 代演进总览、替代链与全规范域映射。

## 二、层 0 只读自动投影与 ISO 42010 工程视图

- [系统完备性总表与实测投影（MASTER_STATUS_TABLE）](MASTER_STATUS_TABLE.md)（由 `giftc docs-sync` 自动生成，严禁手写）
- [核心产品、认知分离与运行时不变量](engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)：产品底线、`M0` 边界、双时态/Belnap/Ops 与工程卫生总纲。
- [统一编译器主架构总览（ISO/IEC/IEEE 42010）](engineering/COMPILER_UNIFIED_ARCHITECTURE.md)：4 层 SSOT、单一表层、6 阶段主干、3 依赖 Wall 2 与 12-Crate 真实拓扑。
- [单一主干编译器架构规范](engineering/SINGLE_SPINE_COMPILER_SPEC.md)：6 阶段 Single Spine 编译器流水线详规。
- [45 项深度工程收口路线图与生态驱动边界](engineering/ENGINEERING_ROADMAP_45_CLOSURE.md)：v1.0/v1.1/v1.2 三级门禁与 Anti-NIH 商业生态驱动策略。
- [ISO/IEC/IEEE 42010 工程架构标准与 SVG 视图](engineering/ARCHITECTURE_STANDARD.md)
- [编译栈信息损耗审计与 Zone C 原生边界架构](engineering/COMPILATION_STACK_DROPS_AND_ZONEC_BOUNDARY.md)：8 层编译栈损耗分类与 6 类 Zone C 触发边界。
- [v2.9 生产架构与 SRE 运维手册](engineering/ARCHITECTURE_RUNBOOK_V29.md)：12-Crate 无环 DAG、构建锁与 `gift-ops` 灾备流程。
- [CLI 全量命令参考](engineering/CLI_REFERENCE.md)

## 三、工程治理与文档协议（现行有效，纯 ASCII）

- [工程治理与文档维护协议（GOVERNANCE）](GOVERNANCE.md)：四层单向权威、规范写入准入、完整变化一次闭合、ASMRVE 审查与 Hosted CI 预算。

## 四、历史设计与替代方案归档（只读隔离，不作现行规范）

- [完整历史归档总索引](archive/00_ARCHIVE_INDEX.md)：统一收录全部历史卷宗、旧版中文治理原文（`archive/sec_legacy_governance/`）、过渡期工程台账（`archive/engineering_ledgers/`）与原 `sec` 设计摘要。
