# 核心产品、认知分离与运行时工程不变量

> **来源与权威**：本文件从原 `sec` 工程设计体系、开发/维护规范、外部能力账本及本地运维实战经验中提炼真实有效的永久不变量，剔除冗余旧语言草案（完整历史原文保留于 Git 提交 `2157b750`）。
> **规范绑定**：锚定 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`ADR-066`](../adr/ADR-066_Truth_Alignment_And_Conflict_Resolution.md)、`crates/gift-kernel-checker`、`crates/gift-runtime-ledger`、`crates/gift-ops`、`crates/gift-security` 与 `crates/gift-author-kernel`。

---

## 一、认知与权威分离铁律

1. **现实高于模型**：模型完整、编译通过或证明成立，均不代表物理世界或远端状态已经改变，也不能推翻外部真实观察；实现反例应回改规范拥有者，不得靠弱化断言或隐藏故障制造绿灯。
2. **七种正交认知角色严禁混用**：
   - `ObservationCut`（观察切面）—— 在明确范围、修订与时间切片下读取到的内容；局部观察不证明全局缺失；
   - `Assertion`（断言）—— 某主体在特定上下文中声明的命题；
   - `Definition`（定义）—— 模型单元已接受的公共语义；
   - `Authority`（权威/权限）—— 谁有权在对应维度作出裁决或执行物理作用；
   - `Resolution`（决议）—— 冲突断言的裁决结果（`resolved` / `context-split` / `conflicted` / `underdetermined`）；
   - `Evidence`（证据）—— 绑定精确源码修订、输入与环境的可复核检查或证明结果；
   - `Verdict`（裁决结论）—— 证据在显式前提下是否满足目标声明。
3. **六种正交运行态禁止共用同一状态字段**：`ObservedCurrent`（实测现状）、`AcceptedTarget`（已接受目标）、`ProposedCandidate`（提案候选）、`PredictedOutcome`（预测结果）、`HistoricalEvidence`（历史证据）与 `AssumedCondition`（假设条件）严格分离，提案候选不得自授正式生效或实测完成资格。
4. **四类失败语义严格区分**：
   - `Unknown`（`⊥`）$\ne$ `false`；
   - `Undecidable`（不可判定）$\ne$ `ResourceLimit` / 超时；
   - `Infeasible`（不可行）$\ne$ 搜索预算耗尽 / 暂未找到；
   - `Conflict`（规范冲突）$\ne$ 技术性运行错误。
5. **严格权限收窄与外部能力防火墙**：
   - 委派权限只收窄、不放大：$\text{childAuthority} \subseteq \text{parentDelegableAuthority}$；`model_permit != host_grant`（`A4`）；
   - 编译与校验通道（`L0–L3`）严格零 AI / 零随机依赖；
   - [`config/external-capabilities/ledger.yaml`](../../config/external-capabilities/ledger.yaml) 登记的所有外部能力必须声明 `forbiddenAuthority`，严禁持有 `AgentOperationsAuthority`、`EngineeringIR`、`actualDelta`、`canonicalImpact` 或 `sourceWriter`。

---

## 二、核心封闭锁（`M0`）与第一层作者语义边界（`gift-author-kernel`）

1. **5 项不可约 `M0` 原语**（由 [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json) 与 `core_closure_lock.rs` 强制校验）：
   - `state_and_invariant`、`transition_and_effect_boundary`、`conflict_preservation_and_blame`、`causal_dependency_and_invalidation`、`honest_halting_and_sovereignty`。
2. **5 条排除公理（`A1–A5`）**：
   - `A1` 纯 `M0` 内核禁止连续浮点/随机动力学；
   - `A2` 禁止步内改写开放本体（仅允许跨 epoch 显式演进）；
   - `A3` 禁止在未闭合语用/博弈均衡下猜测（诚实返回 `UnresolvedHole`）；
   - `A4` 禁止自证自授（模型许可不等于宿主真实授权）；
   - `A5` 禁止虚幻的无损跨层逆函子。
3. **6 条不可约规则（`R1–R6`）**：`R1` 禁止折叠未知与冲突、`R2` 局部性下禁止放大能力、`R3` 词典序硬约束优先、`R4` 正负依赖传递失效与单调墓碑、`R5` 模态与权限正交、`R6` 诚实预算耗尽停机（`ResourceLimit`）。
4. **第一层 Schema 与领域开放性边界**：
   - `gift-author-kernel` 兼容路径消费 [`schema/author/first-layer/codec-parameters.json`](../../schema/author/first-layer/codec-parameters.json)，校验范围严格限定在 JSON Schema 安全整数字面量 `[-(2^53-1), 2^53-1]`，完整保留 UTF-8 字节起源，并在缺绑定或超预算时诚实返回 `NeedsSurfaceBinding` / `ResourceLimit`。
   - 核心编译器保留词集严格封闭（`domain_keywords_in_l1_forbidden = true`）；工作流、仿真、定量误差、交易账本等广义领域通过可组合库定义与 `port`/`bind` 边界进入，不将行业词表硬编码进表层语法。

---

## 三、运行时、双时态、账本与运维控制面不变量

- **双时态与非溯及合法性（`gift-runtime-ledger`）**：历史账本同时保留事务时间与有效时间；规则修订产生新版本，不得回溯改写历史已成立的合法性裁决。
- **Belnap 四值态断路保护**：处于 `UnknownDisconnect(⊥)` 时，严禁自动冲正（`ForbiddenAutoVoidOnUnknown`）与盲目补偿（`ForbiddenCtdOnUnknown`），仅允许只读探针收敛后再结算。
- **线性宿主授权与幂等提交（`A4`）**：写效应必须绑定单次不可伪造授权与幂等键；重复请求仅返回已落盘终态回执或明确冲突，不得二次执行。
- **逆序 Saga 补偿与 GDPR 抹除防复活（`gift_ops::pitr_gdpr`）**：多步提交失败严格按因果逆序回滚；历史时间点恢复（PITR）必须重放后续全部 `shred_tombstones` 并校验 Merkle 根，确保已依法抹除主体永不复活。
- **Worktree CAS 与原子发布（`gift_ops::worktree_settle`, `atomic_publish`）**：单次逻辑运行仅维护单一可变候选，写前执行 `BaseRefDrifted` 失败关闭校验并保护用户未提交脏状态；发布采用同文件系统临时文件 `sync_all` + 原子 `rename` + 父目录 `fsync` + BLAKE3 密钥清单校验。

---

## 四、开发协作、方法选择、定量界限与打包卫生

1. **文档写入准入与唯一自动投影**：
   - 仅当稳定公共合同、架构边界、长期保证、决策理由或未决风险发生真实变化（或修补原文明确错误/遗漏）时才修改文档；私有实现与单次测试细节不机械复制进规范；
   - 每次修改规范后执行 `cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .`，保持 `broken_active_links == 0`。
2. **方法选择、定量合同与工作流精华（压缩自原 `P0–P7` / `D01–D84`）**：
   - **硬资格先于代价寻优（`D49`）**：不确定性不得折叠为单一置信度标量，必须以区间/保守近似与 MUS 核心传递；缺供给保持诚实 `Needs`，独立验证 Oracle 与生成实现分离（`D42`）；
   - **定量与误差边界（`D05`）**：物理量纲（$\mathbb{Z}^7$）、舍入残差与抽样假设属于可机检契约字段，而非普通注释；
   - **工作流与历史追溯（`D69–D70`）**：步骤绑定显式 `/value`、`/error` 角色与宿主触发路由，历史上溯保留完整载体而不只留摘要 hash；
   - **控制面诚实迁移边界**：编译器主链已由 `~23.8 万行 Rust + 57 模块 Lean` 彻底取代；而自托管研发控制面、GitHub CI 会话编排与宿主/环境管理（`~14 MB` TS 原型及 11 份设计正文）仅在 `crates/gift-ops`（`1,836` 行）落地了底层原语，其余完整实现以只读形式保留于 [`legacy/sec-ts-control-plane/`](../../legacy/sec-ts-control-plane/README.md) 与 [`docs/archive/sec_control_plane_design/`](../archive/00_ARCHIVE_INDEX.md) 待分期迁入 Rust（见 [`../archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md)）。
3. **构建并行度与 Windows 干净打包规则**：
   - 本地与 CI 默认以主机全并行运行；低内存受限容器通过 `bash scripts/verify_and_package_v27.sh --serial` 降核运行。
   - **Windows 路径长度预算**：分发包面向未开启系统长路径支持的 Windows 解压目标时，解压根目录长度保持 $\le 80$ 字符，确保深层追踪路径不触及 `260` 字符上限。
   - **包外隔离导出**：发布级 `.zip` 快照一律输出至仓库目录外（或显式启用 `--package` 输出到忽略目录 `dist/`），随包校验 `.sha256` 并检查不含 `node_modules/`、`target/` 与本机私有路径泄露。

## 8. 提炼自原 `sec` 控制面的不可变公理：权威、持久化、栅栏与退役（`SEC-INV-1`–`SEC-INV-5`）

本节无损提炼自原 `sec_control_plane_design/`（`持久化提交与恢复`、`协作与状态边界`、`工作身份与续接`、`权限与资源管理`、`Git冻结与资源退役`），作为 850 KB 原始草稿剪枝封存至 Git 历史（`2157b750` / `1e1258e5`）后的唯一活跃基线：

1. **工作身份与执行权威分离（`SEC-INV-1`）**：`G`（根目标）与 `U`（稳定主题）独立于单次 Task/PR；计划可组合续接，但**执行许可与停止权威绝不从已合入 PR 或绿灯测试隐式继承**；显式停止指令具备最高抢占优先级。
2. **单写者栅栏与原子发布（`SEC-INV-2`）**：单调递增栅栏令牌拒绝过期写入；持久化发布强制遵循 `同 FS 临时文件 -> fsync -> 前像校验(CAS) -> 原子 rename -> 父目录 fsync`；检测到非本执行体的脏工作区必须 fail-fast，严禁静默覆写或清空无关用户工作。
3. **事务化变更、回读核验与崩溃恢复（`SEC-INV-3`）**：每次外部/持久化变更必须产出含前像哈希与目标回读摘要的结算回执（不轻信返回码）；中段崩溃必留显式可枚举恢复入口，杜绝静默半态，恢复流程严格幂等。
4. **调试与外部能力权限边界（`SEC-INV-4`）**：诊断、观测与外部能力受限于显式资源域与 TTL 白名单，与写控制面严格隔离，严禁借调试通道隐式提权；越界请求默认 Fail-Closed 并留审计痕。
5. **Git 冻结与资源退役协议（`SEC-INV-5`）**：退役分支同步清理本地 refs/config/worktree；退役资产彻底退出活跃构建与 CI，仅以只读 Git 提交锚点保留溯源。

## 9. 提炼自原 `sec` 的定型资格链：五种完成态、`Q0–Q7` 与窄原生宿主契约

本节无损提炼自原 `sec_control_plane_design/` 其余 6 份核心文稿（`约束强制与整体一致性`、`要求证据与裁决`、`验证与传输边界`、`主线前沿与准入`、`实现供给与替换`、`宿主生态与技术约束`）：

1. **五种不可互换的“完成”语义**：**已设计（Designed）** $\ne$ **已实现（Implemented）** $\ne$ **已配置/已接入（Configured/Adopted）** $\ne$ **环境已定型（Environment-Qualified）** $\ne$ **生命周期已清算（Lifecycle-Settled）**。严禁以低阶完成态代签高阶准入。
2. **使非法状态不可表示（Make Illegal States Unrepresentable）**：优先用类型系统、ADT、Schema 与状态机结构性强制规则，入口处一次性解析校验（Parse, Don't Validate），不靠散文约定与人工记忆兜底。
3. **`Q0–Q7` 实现定型资格链**：`Q0 需求语义` → `Q1 形式化规约` → `Q2 结构静态强制` → `Q3 实现落地` → `Q4 隔离验证` → `Q5 环境定型` → `Q6 生产清算` → `Q7 演进与退役`。严禁跳级准入；上游规约/代码/环境指纹变化自动触发下游资格失效重验。
4. **需求语义与验收证据严格分离**：需求语义单向定义系统目标，测试仅证明特定四元组 `(spec_version, code_revision, environment_fingerprint, transport_boundary)` 下的合规性，严禁以“测试已绿”反向窄化或篡改需求。
5. **源程序过渡与窄原生宿主集成契约**：外部 C/Rust/OS 供给方仅在显式窄组合边界接入，必须明示前置条件、效应/传输边界、显式失败模式与可替换契约，严禁宿主假设反向泄漏进核心意图层。
