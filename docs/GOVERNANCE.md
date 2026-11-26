# Gift 仓库与文档治理规范

本文档定义 Gift 单体仓库在权威层级、文档准入、变更闭合及持续集成（CI）与发布纪律方面的强制性治理规则。文中关键词 **必须（MUST）**、**严禁（MUST NOT）**、**应当（SHOULD）** 与 **可以（MAY）** 遵循 RFC 2119 定义。

<a id="documentation-identity-domains"></a>
## 1. 四层单向权威与文档身份域

| 权威层级 | 涵盖范围 | 权威效力 |
| :--- | :--- | :--- |
| **第一层：机器可读真值源** | 根 [`Cargo.toml`](../Cargo.toml)（11-Crate 工作区成员与依赖）、形式化 EBNF、线协议 Schema、[`proofs/`](../proofs/README.md) Lean 4 证明 | 最高权威；一切人工叙述须服从机器校验结果。 |
| **第二层：规范标准与架构决策** | `docs/spec/`、`docs/adr/`、`docs/GOVERNANCE.md` | 规范性权威；定义语言契约、不可变决策及治理边界。 |
| **第三层：工程参考与状态台账** | `docs/engineering/`、`docs/MASTER_STATUS_TABLE.md`、`docs/README.md`、`examples/README.md` | 派生权威；解释架构、操作流程与实现状态，不得与上层矛盾。 |
| **第四层：自动生成视图与历史归档** | 自动生成的 SVG/图谱投影、`docs/archive/` | 非规范性资产；仅供辅助阅读或历史溯源。 |

- **单一所有权（SSOT）**：每个概念、主表与拓扑在全仓仅允许存在唯一权威文件；其余文档必须以相对路径引用，严禁复制整表或硬编码易失计数。

<a id="documentation-write-admission"></a>
## 2. 文档写入准入与评审机制

1. **深度融合优先于文件蔓延**：新增设计结论必须优先融合进对应身份域的现有规范或手册中。
2. **纯 ASCII 路径与去版本化命名**：所有活跃路径必须为纯 ASCII，严禁携带版本号后缀（如 `_V29`、`_v24`）。
3. **公开学术工程文风**：规范、ADR 与工程手册采用正式简体中文，法律合规文件保持英文；严禁自封式最高级修辞、口语化隐喻、内部里程碑黑话与本机绝对路径。
4. **结构与静态门禁**：规范文档 H2 采用连续阿拉伯数字 `1..N` 并以 `## 知识图谱关联边` 收尾；合入前必须通过 `python3 scripts/check_ssot.py`。

<a id="complete-change-closure"></a>
## 3. 完整变更闭合与单写者执行模型

1. **跨层同步闭合**：代码变更必须在同一变更集中同步更新测试、对应规范条款、必要 ADR 及 `docs/MASTER_STATUS_TABLE.md`。
2. **遗留资产安全退役**：退役任何模块前，须先 100% 吸收有效不变量、确认零活跃代码消费者，再物理删除并清理全仓引用（如 [`ADR-070`](./adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)）。
3. **单写者串行集成**：广域审计与文档起草可采用纯文本并行轨道；所有磁盘写入、静态门禁执行与 Conventional Commits 原子提交必须由单一主协调者串行完成。

## 4. 托管 CI 资源预算与发布纪律

- 默认 PR 门禁保持轻量化（格式、`clippy -D warnings`、核心测试、`check_ssot.py`），重型 Fuzzer 与长周期压测与默认 PR 解耦。
- 受限容器环境必须使用单作业串行限流（`CARGO_BUILD_JOBS=1`、`RUST_TEST_THREADS=1`）并复用单一共享构建缓存。
- 发布归档严禁包含 `target/` 或未追踪临时文件；状态声明严格区分「已实现并验证」「已规范」与「已知开放缺口」。
