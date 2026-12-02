> **语言**: [English](../../../../archive/README.md) | **简体中文**

# Gift 历史溯源

历史草案、盘点清单与已退役生成视图均可通过下方的 Git 修订记录访问。**约束（历史中不残留活跃标准）**：来自已退役路径的所有持久性标准工程规则、约束、阈值、工作流与失败处理契约均已提取并直接归档至其所属的活跃平面 1–3 文档（[`DOCS_ARCHITECTURE.md`](../../../../governance/DOCS_ARCHITECTURE.md#knowledge-changes)）。了解当前行为请从 [Clean Spec](../../../../../spec/README.md) 与[文档门户](../../../../README.md)入手；查看未验证或仍适用的验收工作请参阅[缺口账本](../../../../../OPEN_GAPS.md)。

---

## 1. 不可变 Git 对象检索与已退役目录树

重组前提交在其原始路径保留了已退役文件，可在包含该提交历史的检出中检索。下方三条命令分别对应原始清单、原始归档索引与历史义务记录。

```sh
git show 52b3fa8630826650712f5ead4eb3bd9dca55c92b:docs/archive/DOCUMENTATION_BASELINE.md
git show 52b3fa8630826650712f5ead4eb3bd9dca55c92b:docs/archive/00_ARCHIVE_INDEX.md
git show b7aface05e46c96a46e43a36a5a80bfc287d09b0:docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md
```

| 已退役历史范围 | 已验证 Git 对象 / 标签 | 活跃平面 1–4 继承者 |
| :--- | :--- | :--- |
| **SSOT 重组前 `v0.1 -> v0.2.0` 全量快照**（`docs/spec/*`、`docs/architecture/*`、`docs/guides/*`、`docs/reference/*`、`docs/generated/{views,contracts}`、`WAVE37_39`、`ROADMAP_45`、`RTM`、`.sync_lock.json`） | `52b3fa8630826650712f5ead4eb3bd9dca55c92b` | 经由 [`Clean Spec`](../../../../../spec/README.md)、[`docs/README.md`](../../../../README.md)、[`SYSTEM_SNAPSHOT.md`](../../../../generated/SYSTEM_SNAPSHOT.md) 与 [`contracts/README.md`](../../../../../contracts/README.md) 组织的活跃平面 1–4 |
| **锁定前代需求追踪矩阵** | `b7aface05e46c96a46e43a36a5a80bfc287d09b0` | [工程义务](../../../../../OPEN_GAPS.md#historical-obligation-routing) · [需求编号](../../../../../OPEN_GAPS.md#historical-requirement-routing) |
| **`v0.1` 前代工作区** | 提交 `94d27b90af29ac56e5fafd69c1233ccfbde9088d`（标签 `refs/tags/archive/v0.1-14crate-94d27b90` 目标） | [CHANGELOG.md](../../../../../CHANGELOG.md) 中的发布谱系与[远端引用校验](../../../../governance/REPOSITORY_HYGIENE.md) |
| **`crates/gift-author-kernel/`、`schema/`、`examples/reference-workspace/`** | [`982d941b`](https://github.com/sec-platform/gift/tree/982d941b509322e345e9c42e16ebed36190e476c) | 单一 Star-11 主干与 Clean Spec（[`ADR-070`](../../../../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)） |
| **`legacy/sec-ts-control-plane/`、多卷研究文档与旧脚本** | [`f7b10b64`](https://github.com/sec-platform/gift/tree/f7b10b6482cac21511120769a35357ac4ba57396/legacy/sec-ts-control-plane) · [`c2c3374b`](https://github.com/sec-platform/gift/tree/c2c3374bfda5dc15207fe225610cc3b05104b138/docs/archive/sec_control_plane_design) | [退役决策](../../../../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) · [当前工具链](../../../../reference/TOOLCHAIN.md) |

---

## 2. 已退役文件清单

<a id="v01-corpus-disposition"></a>
<a id="retired-executable-and-interface-examples"></a>

下表覆盖了[归属注册表](../../../../ARCHITECTURE.toml)所声明退役根目录下、当前活跃检出中不再存在的路径。第一列为提交 `52b3fa8630826650712f5ead4eb3bd9dca55c92b` 中的精确仓库相对路径，可运行 `git show 52b3fa8630826650712f5ead4eb3bd9dca55c92b:<path>` 读取原文。当前路由列指明了适用的规则、消费端、验收缺口或后继入口。多种格式可能表达同一模型，而当前能力的证明来自所链接的归属者及其证据。

原 `docs/reference/CLI_REFERENCE.md` 已在同一路径被取代，当前版本归属于 [CLI 参考手册](../../../../reference/CLI_REFERENCE.md)，因此不在本退役清单内。原需求矩阵针对其[工程义务](../../../../../OPEN_GAPS.md#historical-obligation-routing)与[规范需求编号](../../../../../OPEN_GAPS.md#historical-requirement-routing)分别设有独立当前条目。

历史工程清单中扫描的 80 个文件为输入项；其 55 条输出项包含在锁定修订上匹配的 53 个 SHA-256、一份随后重写的 README 以及一份未纳入跟踪树的按需 HTML 图集。历史证明轨迹 `GFC1` 标签为生成字符串；历史性能快照对比了两段手写 Rust 程序并采用固定分配计数；工业 XML、流程与组件模型记录了命名的历史示例及其前提假设。

<a id="retired-file-inventory"></a>

| 原始路径 | 原文件记录内容 | 当前路由 |
| --- | --- | --- |
| `.agents/skills/gift-author/assets/ui_fail_fixture.gift.tmpl` | 前代邻接错误标记与源码引用模板；当前回归归属于发出诊断的阶段。 | [测试与诊断](../../../../guides/TESTING_AND_DIAGNOSTICS.md) |
| `.agents/skills/gift-author/assets/zone_a_unit.gift.tmpl` | 前代语法的有界余额、类型化领域失败与余量教学模板。 | [示例](../../../../../examples/README.md) |
| `.agents/skills/gift-author/references/diag-fix-playbook.md` | 分阶段词法、类型、区间、栈与宿主边界修复模式及前代诊断码。 | [测试与诊断](../../../../guides/TESTING_AND_DIAGNOSTICS.md) |
| `.agents/skills/gift-author/references/p1-syntax-cheatsheet.md` | 前代 22 词语法、状态迁移、边界与被拒构造。 | [Gift 编写指南](../../../../guides/AUTHORING_IDIOMATIC_GIFT.md) |
| `.agents/skills/gift-author/scripts/check_gift_surface.py` | 前代词法、Bidi、启发式浮点与注解 UI 夹具扫描脚本；当前编译器测试归属可观测诊断。 | [测试与诊断](../../../../guides/TESTING_AND_DIAGNOSTICS.md) · [词法与文法](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) |
| `.agents/skills/gift-compiler-tcb/references/crate-dag-and-spine.md` | 前代 crate 图、流水线与 CLI 清单。 | [架构](../../../../../ARCHITECTURE.md) · [CLI](../../../../reference/CLI_REFERENCE.md) |
| `.agents/skills/gift-compiler-tcb/references/wire-and-security-invariants.md` | 线身份与边界检查、摘要归属、类型化入口与前代协议版本。 | [线格式与 ABI](../../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `.agents/skills/gift-compiler-tcb/scripts/audit_rust_tcb.py` | 前代 Rust 源码启发式扫描（FNV-1a、孤儿模块、panic、lint 抑制与集合使用）；当前门禁另有其界定范围。 | [信任边界](../../../../../TRUST_BOUNDARY.md) · [工程门禁](../../../../../scripts/README.md) |
| `.agents/skills/gift-formal-proofs/assets/TheoremModule.lean.tmpl` | 假设、证明作用域、Rust 对应关系与前提构造见证模板。 | [形式化证明](../../../../../proofs/README.md) |
| `.agents/skills/gift-formal-proofs/references/lean-domain-dag.md` | 前代 Lean 领域导入限制与不同类型精化证据说明。 | [形式化证明](../../../../../proofs/README.md) |
| `.agents/skills/gift-formal-proofs/scripts/audit_lean_quality.py` | 前代 Lean 导入图与证明风格扫描器，统计引理体积与标记构造。 | [形式化证明](../../../../../proofs/README.md) |
| `.agents/skills/gift-polyglot-migration/assets/shadow-corpus.schema.json` | 前代影子语料对比模式，覆盖用例身份、结果、拒绝、类型化缺陷与复杂度指标。 | [迁移指南](../../../../guides/POLYGLOT_MIGRATION.md) |
| `.agents/skills/gift-polyglot-migration/references/rosetta-lift-patterns.md` | 跨语言提升案例、不透明边界与显式未解语义空洞。 | [迁移指南](../../../../guides/POLYGLOT_MIGRATION.md) |
| `.agents/skills/gift-polyglot-migration/scripts/triage_lift_holes.py` | 带稳定 ID、有界扫描与类型化证据的前代标记与锁文件报告消费脚本。 | [迁移指南](../../../../guides/POLYGLOT_MIGRATION.md) |
| `.agents/skills/gift-release-audit/references/release-gate-matrix.md` | 历史规则到证据映射及发布阻断、夹具拒绝、变异与可复现性阈值。 | [发布流程](../../../../governance/REPOSITORY_HYGIENE.md#release-procedure) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `.agents/skills/gift-release-audit/scripts/preflight_and_package.py` | 前代本地预检与 ZIP 打包脚本，支持有序路径、规范化元数据与可选仓库内部文件。 | [发布流程](../../../../governance/REPOSITORY_HYGIENE.md#release-procedure) |
| `.agents/skills/gift-ssot-docs/assets/ADR-template.md` | 包含备选方案、反例、门禁、机器契约与回滚线索的架构决策模板。 | [ADR 模板](../../../../adr/ADR-000_TEMPLATE.md) |
| `.agents/skills/gift-ssot-docs/assets/RFC-template.md` | 包含机器变更量、兼容性、行为证据与反馈的提案模板。 | [RFC 模板](../../../../../rfcs/0000-template.md) |
| `.agents/skills/gift-ssot-docs/references/ssot-ownership-matrix.md` | 前代文档分层、唯一权威链接与生成清单规则。 | [文档架构](../../../../governance/DOCS_ARCHITECTURE.md) |
| `.agents/skills/gift-ssot-docs/scripts/sync_and_verify_ssot.py` | 前代文档投影与散文指标扫描封装及遗留输出契约。 | [工程门禁](../../../../../scripts/README.md) |
| `.githooks/pre-commit` | 调用已退役 `gift-cli docs` 命令的可选前代预提交验证钩子。 | [工程门禁](../../../../../scripts/README.md) |
| `.githooks/pre-push` | 前代推送前测试与文档验证钩子。 | [工程门禁](../../../../../scripts/README.md) |
| `contracts/client.d.ts` | 前代类型化事件与托管声明（示例请求与响应名称存在重复）。 | [线格式与绑定入口](../../../../../contracts/README.md) |
| `contracts/client.py` | 前代 dataclass 与 Protocol 桩文件（包含重复声明）。 | [线格式与绑定入口](../../../../../contracts/README.md) |
| `contracts/component.wit` | 前代组件记录、命令、模式指纹与 preview-2 时钟/HTTP 接缝。 | [线格式与绑定入口](../../../../../contracts/README.md) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `contracts/embedded_no_std.rs` | 带静态体积估算的前代固定发件箱、受检更新与分阶段失败行为。 | [Rust-0 证据边界](../../../../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `contracts/openapi_3_1.json` | 前代托管与投影函数 REST 模式（含诊断夹具函数）。 | [线格式与绑定入口](../../../../../contracts/README.md) |
| `contracts/service.proto` | 前代带编号线字段与 RPC 形态（含重复示例声明）。 | [线格式与 ABI](../../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [线格式与绑定入口](../../../../../contracts/README.md) |
| `docs/.sync_lock.json` | 前代同步回执，记录清单计数、协议锁定与文件摘要（数值仅限该快照有效）。 | [当前快照](../../../../generated/SYSTEM_SNAPSHOT.md) · [文档架构](../../../../governance/DOCS_ARCHITECTURE.md) |
| `docs/DOMAIN_OWNERSHIP.toml` | 前代拓扑的十二域归属表，约定每域唯一归属者、局部投影与单仓保留规则。 | [归属注册表](../../../../ARCHITECTURE.toml) · [文档架构](../../../../governance/DOCS_ARCHITECTURE.md) |
| `docs/GOVERNANCE.md` | 指向项目治理、文档架构、决策与历史路线图证据的简短中文导航垫片。 | [项目治理](../../../../../GOVERNANCE.md) · [文档门户](../../../../README.md) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/INDEX.md` | 指向文档平面、活跃规范与早期参考资料的简短中文导航垫片。 | [文档门户](../../../../README.md) |
| `docs/MASTER_STATUS_TABLE.md` | 迁移至 Star-11 与 Clean Spec 期间的时点 crate、算法、规范、定理、命令、工作流与缺口清单。 | [项目状态](../../../../../PROJECT_STATUS.md) · [当前快照](../../../../generated/SYSTEM_SNAPSHOT.md) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/architecture/ARCHITECTURE_STANDARD.md` | 前代架构视图契约、语义权威、变更轴归属、公开接口失效与源码映射边界。 | [架构](../../../../../ARCHITECTURE.md) |
| `docs/architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md` | 前代设计维度决策矩阵与静态词法门禁代理；当前运行时与工具验收归属具名义务。 | [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md` | 借用降级用例、成本模型假设与弹出工作区设计及检查。 | [Rust-0 证据边界](../../../../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) |
| `docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md` | 多目标代码生成标准的已退役前代文件名，已重命名为 `MULTI_TARGET_CODEGEN_STANDARD.md`。 | [多目标代码生成标准](../../../../architecture/MULTI_TARGET_CODEGEN_STANDARD.md) |
| `docs/architecture/PLANETARY_SCALE_AND_FULL_COMPILER_AUTOMATION.md` | 扩展目标、活跃工作集、组合验证、受保护重构与部署提案。 | [编译器最优性](../../../../architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) |
| `docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md` | 单一提供方绑定、类型化装配、生成产物与图归属（前代工具链与轮子计数为历史记录）。 | [架构](../../../../../ARCHITECTURE.md) |
| `docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md` | 前代阶段顺序、拒绝行为、Rust 与解释器一致性以及最终证明边界。 | [架构视图](../../../../architecture/README.md) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md` | 前代纵向切片准入、退出门禁以及静态验收与可执行验收的区分。 | [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/architecture/WAVE37_39_CLOSEOUT_DECISIONS.md` | 证据身份、语义追踪、分支特定线格式与拆分决策以及延后工作流。 | [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) · [架构](../../../../../ARCHITECTURE.md) |
| `docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md` | 外部轮子选型与证明复用，包括模型、工具与 TCB 依赖区分。 | [形式化证明](../../../../../proofs/README.md) · [工具链](../../../../reference/TOOLCHAIN.md) |
| `docs/archive/00_ARCHIVE_INDEX.md` | 早期遗留目录树与形式化产物的前代资产处置与 Git 恢复指针。 | [仓库卫生](../../../../governance/REPOSITORY_HYGIENE.md) · [文档门户](../../../../README.md) |
| `docs/archive/DOCUMENTATION_BASELINE.md` | 重组前四类路径清单：仓库治理、技能/模板、技术导航与规范/子系统。 | [文档架构](../../../../governance/DOCS_ARCHITECTURE.md) · [归属注册表](../../../../ARCHITECTURE.toml) |
| `docs/generated/SSOT_METRICS_SNAPSHOT.md` | 绑定于当时目录树的前代 crate、文法、Lean 与表格计数。 | [当前快照](../../../../generated/SYSTEM_SNAPSHOT.md) |
| `docs/generated/contracts/INDEX.md` | 前代生成 SDK、模型与测试证据索引。 | [线格式与绑定入口](../../../../../contracts/README.md) |
| `docs/generated/contracts/client.d.ts` | 从前代源码语料生成的 TypeScript 声明（含遗留导出名）。 | [线格式与绑定入口](../../../../../contracts/README.md) |
| `docs/generated/contracts/client.py` | 从前代语料生成的 Python 桩（若干类含重复赋值）。 | [线格式与绑定入口](../../../../../contracts/README.md) |
| `docs/generated/contracts/component.wit` | 带版本特定模式指纹的前代组件 world 与导入接口声明。 | [线格式与绑定入口](../../../../../contracts/README.md) |
| `docs/generated/contracts/embedded_no_std.rs` | 前代嵌入式 Rust 布局、发件箱与静态内存预算估算。 | [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/generated/contracts/openapi_3_1.json` | 前代 REST 操作与模式投影（含夹具函数）；当前 bindgen 无 OpenAPI 通道。 | [线格式与绑定入口](../../../../../contracts/README.md) |
| `docs/generated/contracts/perf_parity.md` | 两段手写 Rust 例程的历史 100,000 次迭代对比（分配计数固定且耗时仅限该次运行）。 | [基准测试](../../../../../BENCHMARKS.md) |
| `docs/generated/contracts/service.proto` | 前代 Protobuf 消息与 RPC 声明（示例中含重复声明）；当前 bindgen 无 Protobuf 通道。 | [线格式与绑定入口](../../../../../contracts/README.md) |
| `docs/generated/contracts/traceability_index.json` | 覆盖前代源码路径的历史 CFG、调用与证明视图标签（`GFC1` 标签为合成标识符）。 | [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `docs/generated/contracts/wasm_policy.json` | 前代组件宿主导入白名单与限制，属设计夹具而非实跑宿主验收记录。 | [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/generated/engineering_manifest.json` | 前代生成器输入与输出清单及单资产哈希（输入数与保留输出数彼此独立）。 | [文档架构](../../../../governance/DOCS_ARCHITECTURE.md) |
| `docs/generated/views/01_architecture/INDEX.md` | 前代架构视图源码与渲染产物索引。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/01_architecture/arch_c4_context_container.dot` | 前代参与者、外部系统与编译器容器的 DOT 源码。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/01_architecture/arch_c4_context_container.mmd` | 前代参与者、外部系统与编译器容器的 Mermaid 源码。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/01_architecture/arch_c4_context_container.svg` | 前代参与者、外部系统与编译器容器的渲染快照。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/01_architecture/arch_domain_type_hierarchy.dot` | 前代领域记录、变体与别名关系的 DOT 源码。 | [类型与效应](../../../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) |
| `docs/generated/views/01_architecture/arch_domain_type_hierarchy.mmd` | 前代领域记录、变体与别名关系的 Mermaid 源码。 | [类型与效应](../../../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) |
| `docs/generated/views/01_architecture/arch_domain_type_hierarchy.svg` | 前代领域记录、变体与别名关系的渲染快照。 | [类型与效应](../../../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) |
| `docs/generated/views/01_architecture/arch_module_dependency_dag.dot` | 前代模块图 DOT 源码（区别于 Cargo crate 图）。 | [架构](../../../../../ARCHITECTURE.md) |
| `docs/generated/views/01_architecture/arch_module_dependency_dag.mmd` | 前代模块图 Mermaid 源码（区别于 Cargo crate 图）。 | [架构](../../../../../ARCHITECTURE.md) |
| `docs/generated/views/01_architecture/arch_module_dependency_dag.svg` | 前代模块图渲染快照（区别于 Cargo crate 图）。 | [架构](../../../../../ARCHITECTURE.md) |
| `docs/generated/views/01_architecture/arch_zone_security_topology.dot` | 前代执行分区、信任边界与允许数据路径的 DOT 源码。 | [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `docs/generated/views/01_architecture/arch_zone_security_topology.mmd` | 前代执行分区、信任边界与允许数据路径的 Mermaid 源码。 | [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `docs/generated/views/01_architecture/arch_zone_security_topology.svg` | 前代执行分区、信任边界与允许数据路径的渲染快照。 | [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `docs/generated/views/01_architecture/c4_workspace.dsl` | 前代上下文与容器模型的 Structurizr 源码。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/02_behavior_and_protocols/INDEX.md` | 前代控制、状态、时序与恢复视图索引。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/02_behavior_and_protocols/control_flow_graph.svg` | 前代函数基本块与分支关系渲染快照。 | [IR 与算法](../../../../../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) |
| `docs/generated/views/02_behavior_and_protocols/petri_net.pnml` | 有界令牌流与示例故障汇的机器可读 PNML 图示。 | [内存与并发](../../../../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) |
| `docs/generated/views/02_behavior_and_protocols/petri_net_model.svg` | 同一示意令牌流网的渲染快照。 | [内存与并发](../../../../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) |
| `docs/generated/views/02_behavior_and_protocols/saga_outcome_recovery.svg` | 补偿顺序、幂等性与回执去重渲染快照。 | [安全与运维](../../../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) |
| `docs/generated/views/02_behavior_and_protocols/sequence_diagram.svg` | 校验、不变量检查、效应、补偿与响应顺序渲染快照。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/02_behavior_and_protocols/uml_state_machine.svg` | 前代状态迁移、守卫与终止失败渲染快照。 | [类型与效应](../../../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) |
| `docs/generated/views/03_data_security_and_proofs/INDEX.md` | 前代数据、安全、资源与证明视图索引。 | [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `docs/generated/views/03_data_security_and_proofs/erd_schema_epoch.svg` | 带稳定身份与已退役标签的示例模式纪元渲染快照。 | [线格式与 ABI](../../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) |
| `docs/generated/views/03_data_security_and_proofs/ifc_tini_stride.svg` | 分级数据、信息流边界与威胁关注点渲染快照。 | [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `docs/generated/views/03_data_security_and_proofs/mvs2a_borrow_lifetime.svg` | 前代词法借用、所有权与移动关系渲染快照。 | [内存与并发](../../../../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) |
| `docs/generated/views/03_data_security_and_proofs/stack_redline_fuel_heatmap.svg` | 假设目标预算下的前代分符号栈与燃料估算渲染快照。 | [基准测试](../../../../../BENCHMARKS.md) |
| `docs/generated/views/03_data_security_and_proofs/wall2_gfc1_proof_dag.svg` | 前代 `GFC1` 规则依赖与检查器角色渲染快照。 | [独立验证](../../../../../spec/06_VERIFICATION_AND_WALL2_TCB.md) |
| `docs/generated/views/04_industrial_mbse_and_ops/INDEX.md` | 前代工业模型、运维设计与溯源投影索引。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/04_industrial_mbse_and_ops/cyclonedx_slsa_sbom.cdx.json` | 前代 CycloneDX 文件清单与溯源标签（哈希具有历史覆盖边界）。 | [发布流程](../../../../governance/REPOSITORY_HYGIENE.md#release-procedure) |
| `docs/generated/views/04_industrial_mbse_and_ops/cyclonedx_slsa_sbom.svg` | 前代 SBOM 与发布溯源视图渲染快照。 | [发布流程](../../../../governance/REPOSITORY_HYGIENE.md#release-procedure) |
| `docs/generated/views/04_industrial_mbse_and_ops/plcopen_iec61131_sfc.svg` | 示意初始化、空闲、运行与安全停机序列的渲染快照。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/04_industrial_mbse_and_ops/plcopen_iec61131_sfc.xml` | 示意初始化、空闲、运行与安全停机序列的 PLCopen XML 模型。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/04_industrial_mbse_and_ops/prod_observability_sigterm.obs.json` | 追踪传播、有界排空、刷盘、检查点与退出的运维模型。 | [安全与运维](../../../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) |
| `docs/generated/views/04_industrial_mbse_and_ops/prod_observability_sigterm.svg` | 同一运维停机与遥测模型的渲染快照。 | [安全与运维](../../../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) |
| `docs/generated/views/04_industrial_mbse_and_ops/sysml_v2_mbse.svg` | 前代模块到需求关联的渲染快照（历史验证标志为模型注解）。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/04_industrial_mbse_and_ops/sysml_v2_mbse.sysml` | 前代模块到需求关联的 SysML 源码（历史验证标志为模型注解）。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/05_enterprise_views/INDEX.md` | 前代企业架构与故障分析视图索引。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/05_enterprise_views/bpmn_swimlane.svg` | 业务入口校验、核心不变量与外部确认的渲染快照。 | [架构视图](../../../../architecture/README.md) |
| `docs/generated/views/05_enterprise_views/call_graph.svg` | 前代作用域与调用链路的渲染快照。 | [IR 与算法](../../../../../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) |
| `docs/generated/views/05_enterprise_views/component_mesh.svg` | 拟议宿主数据库、传输层与队列依赖的渲染快照。 | [安全与运维](../../../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) |
| `docs/generated/views/05_enterprise_views/dfd_data_flow.svg` | 跨越前代信任边界的数据流渲染快照。 | [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `docs/generated/views/05_enterprise_views/event_storming.svg` | 领域命令、事件、策略与读模型的渲染快照。 | [语言设计](../../../../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) |
| `docs/generated/views/05_enterprise_views/fault_tree_fta.svg` | 算术、不变量与基础设施故障示意布尔组合的渲染快照。 | [测试与诊断](../../../../guides/TESTING_AND_DIAGNOSTICS.md) |
| `docs/governance/ENGINEERING_ROADMAP_45_CLOSURE.md` | 45 项原始工程条目的目标、历史状态、依赖关系及反重复造轮子（Anti-NIH）与三区约束。 | [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) · [三区架构](../../../../adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) |
| `docs/governance/LOCAL_VERIFICATION_CHECKLIST.md` | 历史本地/容器构建、测试、生成文档、Lean 与熔炉验证序列（命令名与夹具计数仅限当时检出）。 | [工程门禁](../../../../../scripts/README.md) · [测试与诊断](../../../../guides/TESTING_AND_DIAGNOSTICS.md) · [形式化证明](../../../../../proofs/README.md) |
| `docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md` | 正反向需求到规范/定理/实现/验证链接，以及原始 45 项工程与 26 项 Wave 37–39 义务及其记录证据与未解条件。 | [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) · [文档架构](../../../../governance/DOCS_ARCHITECTURE.md) |
| `docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md` | 跨八个领域的 `WS-01`–`WS-43` 历史评估（具有不同对齐、实现与声明证据范围，结论仅适用原评估）。 | [文档架构](../../../../governance/DOCS_ARCHITECTURE.md) · [安全与运维](../../../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/guides/AI_AGENT_ZERO_SHOT_COOKBOOK.md` | 前代生成指令、基于夹具的修复与编辑工作流（命令与提示契约为版本特定）。 | [Gift 编写指南](../../../../guides/AUTHORING_IDIOMATIC_GIFT.md) · [测试与诊断](../../../../guides/TESTING_AND_DIAGNOSTICS.md) |
| `docs/guides/ARCHITECTURE_RUNBOOK.md` | 开发者资源限制、打标与打包卫生、诊断及生产恢复序列。 | [工程门禁](../../../../../scripts/README.md) · [安全与运维](../../../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) |
| `docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md` | 硬领域意图、证据权威、边界准则与度量代理的可谬性。 | [语言设计](../../../../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) |
| `docs/guides/EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md` | 只读准入、影子语料身份、锁定时钟与故障、可复现测量与迁移切流。 | [迁移指南](../../../../guides/POLYGLOT_MIGRATION.md) |
| `docs/guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md` | 示意无人机、HTTP 游标与分配的源码到 Rust 示例；当前支持的对比须使用真实检出与实际目标。 | [快速上手](../../../../tutorials/QUICKSTART.md) · [Rust-0 证据边界](../../../../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) |
| `docs/guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md` | 跨领域建模轴与前代编辑器响应延迟、取消及回退设计。 | [语言设计](../../../../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [编辑器](../../../../../editors/vscode-gift/README.md) |
| `docs/guides/P1_QUICKSTART.md` | 含 22 词示例、历史 CLI、分区与装配配方的完整前代教程。 | [快速上手](../../../../tutorials/QUICKSTART.md) |
| `docs/guides/PL_HISTORICAL_ARCHAEOLOGY_AND_SELECTIVE_CONTROL.md` | 围绕语法、效应、错误、舍入与切换成本的历史编程语言权衡。 | [语言设计](../../../../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) |
| `docs/guides/QUICKSTART_HUMAN_5MIN.md` | 前代人类快速上手、源码构建、代表性示例与编辑器工作流。 | [快速上手](../../../../tutorials/QUICKSTART.md) |
| `docs/guides/README.md` | 前代指南章节导航与 Diátaxis 路由。 | [文档门户](../../../../README.md) |
| `docs/guides/RELEASE_NOTES_v0.1.0.md` | 版本特定特性、安装与已知限制记录。 | [变更日志](../../../../../CHANGELOG.md) |
| `docs/guides/ROSETTA_STONE_MIGRATION_GUIDE.md` | 分语言语义、准入规则、影子比对、金丝雀与回滚设计。 | [迁移指南](../../../../guides/POLYGLOT_MIGRATION.md) |
| `docs/reference/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md` | SEC 不变量、历史 Q0–Q7 认证、预算、证据与生产账本设计。 | [证据模型](../../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [安全与运维](../../../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) |
| `docs/reference/cli/analysis_and_interop.md` | 历史诊断、分析、bindgen、FFI 及负向与差分测试表面。 | [CLI](../../../../reference/CLI_REFERENCE.md) · [测试与诊断](../../../../guides/TESTING_AND_DIAGNOSTICS.md) |
| `docs/reference/cli/core_commands.md` | 历史标志、输入输出与退出模式、CLI 与编辑器命令分发。 | [CLI](../../../../reference/CLI_REFERENCE.md) |
| `docs/reference/cli/workspace_and_ops.md` | 前代包管理、回放、工作区与运维命令契约及可复现性输入。 | [CLI](../../../../reference/CLI_REFERENCE.md) · [发布流程](../../../../governance/REPOSITORY_HYGIENE.md#release-procedure) |
| `docs/spec/00_CONSTITUTION_AND_NUMBERS.md` | 前代 22 词与 LL(1) 预算、五项控制、墙体隔离、证据层级、工程工作流与选择性控制边界。 | [Clean Spec](../../../../../spec/README.md) · [语言设计](../../../../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md` | 四阶段意图、证据、实现与反馈闭环、需求链接、`SEC-INV-1`–`5` 以及历史完成态与 CLI 提案。 | [文档架构](../../../../governance/DOCS_ARCHITECTURE.md) · [证据模型](../../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [安全与运维](../../../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md` | 五类不可能性与作用域族、`HB-01`–`08`、证明目标与诊断，以及有界证据与无界声明的区分。 | [证据模型](../../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [可判定性与算法](../../../../architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) · [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `docs/spec/INFORMATION_REPRESENTATION_STANDARD.md` | 六种正交信息载体及结构化源码、约束、需求、验证与归属关系。 | [文档架构](../../../../governance/DOCS_ARCHITECTURE.md) |
| `docs/spec/M1_LEXER_PHYSICAL.md` | UTF-8/NFC/Bidi 规则、标识符、遗留关键字分配、行续接、数值与量纲字面量及旧保留记号。 | [词法与文法](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [机器文法](../../../../../spec/machine/grammar_21word.ebnf) · [Clean Spec 检查](../../../../../spec/machine/check_clean_spec.py) |
| `docs/spec/M2_SYNTAX_CST_FMT.md` | 遗留声明与更新语法、CST 恢复、格式化、优先级、`SH-1`–`20` 自举夹具以及机械细节推断依据。 | [词法与文法](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [机器文法](../../../../../spec/machine/grammar_21word.ebnf) · [测试与诊断](../../../../guides/TESTING_AND_DIAGNOSTICS.md) |
| `docs/spec/M3_SCOPE_MODULE_EDITION.md` | 词法作用域、历史可见性格、文件模块、导入/重导出策略、MVS、能力预算与版本迁移。 | [词法与文法](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [内存与并发](../../../../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) · [工具链](../../../../reference/TOOLCHAIN.md) |
| `docs/spec/M4_SEMANTICS_TYPES_PROOFS.md` | 两阶段验证、遗留类型与效应格、四态结果与重试权限、租约区域、状态快照与证明交接。 | [类型与效应](../../../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [独立验证](../../../../../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md` | 当时已实现或拟议的前代 CLI 标志、紧凑诊断、类型化空洞、能力标志与防过期结果增量工具链。 | [CLI](../../../../reference/CLI_REFERENCE.md) · [工具链](../../../../reference/TOOLCHAIN.md) · [编辑器](../../../../../editors/vscode-gift/README.md) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md` | 零漂移绑定、`<16 KiB` 一致性目标、区分过期与出现句柄以及因果 Z-set 补丁投影的下游 UI 设计（UI 部署仍属设计议题）。 | [规划中的客户端与 UI 边界](../../../../architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md#34-downstream-client--ui-boundary-v12-planned-design-contract) · [线格式与绑定入口](../../../../../contracts/README.md) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md` | 前代词法、Wall 2、CI、一致性与生命周期门禁规则编号（含预期失败关闭检查）。 | [Clean Spec](../../../../../spec/README.md) · [Clean Spec 检查](../../../../../spec/machine/check_clean_spec.py) · [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `docs/spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md` | 单依赖预算、构建隔离、SLSA/DSSE 溯源、后量子算法标识符以及隐私与恢复义务（当前可用性以实现与发布证据为准）。 | [安全与运维](../../../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) · [线格式与 ABI](../../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [发布流程](../../../../governance/REPOSITORY_HYGIENE.md#release-procedure) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md` | 历史 16 格分类、`G-01`–`20` 证明目标、`T-01`–`30` 理论基础与自举熔炉映射（旧矩阵本身为历史分类）。 | [证据模型](../../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [形式化证明](../../../../../proofs/README.md) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/spec/README.md` | 前驱治理、M1–M8 与互操作性、提升及安全规范索引。 | [Clean Spec](../../../../../spec/README.md) · [文档门户](../../../../README.md) |
| `docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md` | 历史 Rust 子集文法与禁用构造、补偿机制、安全权衡及隔离验证器验收。 | [Rust-0 证据边界](../../../../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) · [独立验证](../../../../../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `docs/spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md` | 原型提升范围、可复现规范化、Tier 0–3 与五种源语言边界，以及未支持或未证明行为的类型化保留。 | [迁移指南](../../../../guides/POLYGLOT_MIGRATION.md) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md` | 早期薄三视图模型、十二域分配、利益相关方/视图点映射以及归档、链接与投影不变量。 | [文档架构](../../../../governance/DOCS_ARCHITECTURE.md) · [归属注册表](../../../../ARCHITECTURE.toml) |
| `docs/spec/ref/ast.schema.json` | 绑定当时合并 22 词语法的前代 AST 节点、源码区间、名称与字段形态；当前前端树遵循解析器归属者与现行规范文法。 | [词法与文法](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [架构](../../../../../ARCHITECTURE.md) |
| `docs/spec/ref/diagnostics.json` | 前代汇总诊断族、诊断码、保留项与实现链接；当前诊断码与别名随机器可读 Clean Spec 维护。 | [诊断注册表](../../../../../spec/machine/diagnostics_v1.json) · [诊断对照表](../../../../../spec/machine/repo_fused/repo_diagnostics_crosswalk.json) · [测试与诊断](../../../../guides/TESTING_AND_DIAGNOSTICS.md) |
| `docs/spec/ref/grammar.ebnf` | 使用 `bind`、历史表达式、声明与测试语法的完整前代可执行产生式。 | [词法与文法](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [机器文法](../../../../../spec/machine/grammar_21word.ebnf) |
| `docs/spec/ref/self_host_crucible_manifest.json` | 旧不动点声明对应的具名前代自举夹具/检查命令与预期用例；当前自举验收仍显式路由追踪。 | [示例](../../../../../examples/README.md) · [Clean Spec 检查](../../../../../spec/machine/check_clean_spec.py) · [验收缺口](../../../../../OPEN_GAPS.md#historical-obligation-routing) |
| `docs/spec/ref/stdlib.sig` | 34 模块前代签名映射及接收者与效应约定；当前标准库以清单、注册签名与后端消费为准。 | [标准库归属者](../../../../../std/README.md) · [类型与效应](../../../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) |
| `docs/spec/ref/tokens.json` | 包含旧 22 词划分、上下文名称与运算符拼写的前代记号目录。 | [词法与文法](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [机器文法](../../../../../spec/machine/grammar_21word.ebnf) |
| `docs/spec/ref/wire_formats.schema.json` | 线格式与证据格式的前代签名、标签、字节序与长度边界；活跃版本由现行线注册表与解码归属者治理。 | [线格式与 ABI](../../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [线注册表](../../../../../spec/machine/wire_protocols_v1.json) · [信任边界](../../../../../TRUST_BOUNDARY.md) |
| `playground/README.md` | 如何预览前代浏览器模拟并区分其与真实编译器及验证器行为。 | [快速上手](../../../../tutorials/QUICKSTART.md) |
| `scripts/build_min_size_release.sh` | 含交叉特性、nightly 标准库重编与可选压缩的前代 GNU 链接与裁剪实验。 | [基准测试](../../../../../BENCHMARKS.md) · [发布流程](../../../../governance/REPOSITORY_HYGIENE.md#release-procedure) |
