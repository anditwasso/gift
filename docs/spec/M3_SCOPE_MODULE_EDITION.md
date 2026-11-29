---
id: SPEC-M3
status: frozen
cell: I1,I5->O1,O3/Safety+Pareto
discipline: Compiler/Modularity
axis: Referential-Locality
owns_goals: [G-09]
covers_goals: [G-02, G-09]
---

# M3 · 名称作用域、模块化与演化规约（$\text{AST} \times \text{Graph}_{\text{pkg}} \to \text{HIR}$）

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)。主责 `G-09`（`GFCBOR1` 单射与 HoTT 双向下透镜迁移），协覆盖 `G-02`（静态绑定与作用域子域）。标的唯一归属契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。本规约按 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 完成模块系统、四级可见性、单版本 MVS 消解与传递能力预算的统一收口。

## 1. 作用域不变量、局部栈纯度与前导 `_` 私有规则

1. **`FE-03` 实体内零字段遮蔽**：函数参数或局部绑定严禁与所属实体字段同名（违反报 `E-SCOPE-FIELD-SHADOW`），消除 `self.` 省略场景下的静态指称歧义。
2. **局部栈纯度定理**：纯因果规则内部允许对**局部声明槽位**执行 `<-`/`+=`/`-=`（支撑有界循环累加与图遍历），但严禁修改任何入参（`E-MUT-EXTERNAL-PARAM-FORBIDDEN`）或外部状态，对外保持 100% 引用透明。
3. **前导 `_UpperIdent` 与 `_LowerIdent` 模块私有规则**：
   - 任何以前导下划线命名的项——包括类型、实体、协议等大驼峰符号（`_UpperIdent`）以及函数、常量、辅助规则等小驼峰符号（`_LowerIdent`）——均严格归类为**模块私有（`private`）**，仅在定义模块内部可见；
   - 无前导 `_` 的顶层项默认具有包内可见性（`pkg`），并强制接受 `FE-04` 边界显式签名约束（`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`）。
4. **伴生测试文件白盒可见性规则**：
   - 与模块文件 `foo.gift` 位于同一目录下的伴生单元测试文件 `foo.test.gift` 与确定性仿真测试文件 `foo.dst.gift`，获得对 `foo.gift` 中全部 `_UpperIdent` 与 `_LowerIdent` 模块私有项的**同模块白盒可见性**；
   - 该白盒授权严格限定于精确同目录同名伴生文件对（`foo.gift` $\leftrightarrow$ `foo.test.gift` / `foo.dst.gift`），不可向其他模块或子目录传递；非伴生模块访问 `_` 前缀项一律静态拒绝（`E-VIS-PRIVATE`）。

## 2. 四级可见性格（`private ⊏ pkg ⊏ workspace ⊏ public`）

模块与跨包可见性构成满足交换律、结合律与幂等律的四级有界偏序格：

$$\texttt{private} \sqsubset \texttt{pkg} \sqsubset \texttt{workspace} \sqsubset \texttt{public}$$

| 可见性等级 | 声明形式 | 可访问范围 | 边界约束与诊断 |
| :--- | :--- | :--- | :--- |
| **`private`** | 前导 `_UpperIdent` / `_LowerIdent` | 定义模块自身及同目录伴生 `foo.test.gift` / `foo.dst.gift` | 跨模块访问报 `E-VIS-PRIVATE` |
| **`pkg`** | 无前导 `_` 且未纳入跨包导出 | 同一 `gift.toml` 包内全部模块 | 强制 `FE-04` 显式边界签名 |
| **`workspace`** | 经 `pub(workspace) use` 或 `gift.toml [exports.workspace]` 导出 | 同一工作区（monorepo）内兄弟包 | 不进入外部 SemVer `GFI1` 契约 |
| **`public`** | 经 `pub use` 与 `gift.toml [exports]` 导出 | 全部外部下游包 | 纳入 `GFI1` 公开 ABI 与兼容性门禁 |

**可见性防泄漏公理**：任何导出项的公开签名（参数类型、返回类型、效应边界与协议约束）中出现的全部类型 $T$，均须满足 $\text{vis}(T) \sqsupseteq \text{vis}(\text{item})$；严禁高可见性签名暴露低可见性私有类型（违反报 `E-VIS-ESCAPE`）。

## 3. 文件即模块、显式非通配 `use` 与门面重导出

按 `ADR-072`/`ADR-074`，本规约废止早期"零 `import`/`use` 关键字"的极端方案，在保留路径即命名空间简洁性的同时确立显式局部导入与稳定门面重导出：

1. **文件即模块（File-Path-as-Module）**：源码相对路径唯一确定规范模块路径（如 `src/ledger/account.gift` 对应 `ledger.account`），无需在文件顶部重复书写 `module` 样板声明。
2. **显式非通配 `use` 导入**：
   - 允许在模块顶部使用显式具名导入 `use path.to.mod.{ItemA, ItemB as LocalB}` 或 `use Alias.path.Item` 将常用符号引入局部作用域，避免深层限定路径噪音；
   - **永久禁止通配符导入**（如 `use foo.*` / `use foo::*`，违反报 `E-MOD-WILDCARD-IMPORT-FORBIDDEN`），确保任意标识符的静态来源可在单文件顶部 $O(1)$ 定位，杜绝上游新增导出引发的静默名称劫持。
3. **`pub use` 与 `gift.toml [exports]` 门面重导出**：
   - 包作者通过模块内显式非通配 `pub use internal.path.Item [as PublicName]` 结合 `gift.toml [exports]`（及 `[exports.workspace]`）构建稳定门面（Facade）；
   - 内部文件重组仅需调整门面重导出映射，不破坏下游调用方路径与 `GFI1` 符号签名。
4. **外部包别名消歧**：外部依赖包在 `gift.toml [dependencies]` 中绑定唯一大驼峰别名 `Alias`；跨包引用统一以 `Alias` 为根路径（支持限定访问或顶部显式 `use Alias.Sub.{...}`），彻底消除外部同名包冲突。

## 4. 无环 DAG 校验、单版本 MVS 菱形消解与传递能力预算

1. **Tarjan SCC 与 BFS 最短环见证**：
   - 模块依赖图与包依赖图均须为严格有向无环图（DAG）；
   - 编译器以 $O(|V| + |E|)$ 的 Tarjan 强连通分量算法检测规模 $\ge 2$ 的分量及自环；一旦检出循环依赖，立即在违规分量内执行广度优先搜索（BFS）构造确定性**最短环见证**（`A -> B -> ... -> A`）并报 `E-MOD-CYCLE`；
   - 通过无环校验后，采用字典序 Kahn 拓扑排序固定编译与初始化次序，确保跨平台确定性构建。
2. **单版本 MVS 菱形依赖消解（Single-Version Minimal Version Selection）**：
   - 依赖图中的菱形共享包（$A \to B \to D$ 与 $A \to C \to D$）严格采用**单版本最小版本选择（MVS）**：在同一主版本（Major）兼容谱系下，整个构建图对同一包身份至多解析出**唯一一个版本**（取各上游声明的最低兼容版本集合中的极大值）；
   - 若上游对同一包存在互不兼容的主版本约束或不可统一冲突，静态拒绝并报 `E-PKG-DIAMOND-CONFLICT`，**禁止**在同一产物中静默编入同一包的多个副本；
   - 单版本约束为 `SPEC-M4` 中的 RFC-2451 名义协议孤儿规则与全局实例一致性（Coherence）提供图论前提，消除同名类型多实例分裂。
3. **传递 `gift.toml` 能力预算（Transitive Capability Budgets）**：
   - 每个包须在 `gift.toml [capabilities]` 中显式声明其允许触达的外部效应与分区能力集合（如 `Net`、`Fs`、`Clock`、`Ffi`，纯 Zone A 包为空集 `[]`）；
   - **传递单调子集律**：对任意包 $P$ 及其全部直接与传递依赖 $Q \in \text{Deps}^+(P)$，除非在包边界经显式能力衰减（`bind` 替换受限适配器），否则必须满足：

     $$\text{Cap}(Q) \subseteq \text{Budget}(P)$$

   - 任何传递依赖引入未经根包授权的能力（如纯解析库间接拉入 `Net` 或 `Ffi`），均在依赖解析阶段静态拒止并报 `E-CAP-BUDGET-EXCEEDED`，从链接层阻断供应链能力越权。

## 5. `edition`、HoTT 透镜迁移 `giftc migrate` 与测试物理隔离

- `giftc migrate` 在 `rowan` CST 上执行带自动优先级括号保全的无损改写，并核验 $\text{CoreIR}(\text{after}) = \text{CoreIR}(\text{before})$（同构输运零语义漂移）；
- `*.test.gift` 与 `*.dst.gift` 通过 `bind` 将 `port` 注入为 `SimClock`/`SimNet`/`MockDb`；正式发布构建（release / production graph）在文件发现阶段即物理排除所有 `*.test.gift` 与 `*.dst.gift`，杜绝测试代码与白盒探针渗入生产二进制；
- 工作区治理原语（单调围栏原子写租约、语义影响传播图、隔离验证恢复收据）以纯 Rust 固化于 `crates/gift-runtime-ledger/src/causal/workspace_governance.rs`。

## 6. 边界契约与本地重规划不变量（`ADR-070`）

以下 4 项边界治理契约已收口至现役 `SPEC-M3`，原历史原型文件已退出活跃工作树：

1. **局部重规划契约（Local Replanning Contract）**：当局部意图或约束发生变更时，编译器通过 `GFI1` 与 Salsa `SyncSet` 界定受影响因果子图半径，仅在失效闭包内触发有界重算，严禁借局部变更绕过全局不变量或扩大写权限。
2. **两阶段绑定选型与锁定（Selection vs. Binding-Lock）**：原生宿主与外部依赖绑定严格分离为“策略选型（`gift.toml` + MVS 求解）”与“确定性哈希锁定（`gift.lock` + `GFI1` 4-Hash）”，锁文件固定精确版本、ABI 摘要与已审验传递能力集，保障跨机器可复现构建。
3. **显式目标画像（Target Profile）**：`gift.toml [limits.targets.<name>]` 中实际声明的目标画像是构建 profile 选择的唯一配置源；解析器保留显式声明集合，并忽略 `LimitsConfig` 合并进来的内建默认值。`giftc build` 根据显式目标画像选择宿主、嵌入式或 Wasm 后端；同一清单声明互相冲突的画像时必须要求 `--target`，不得按资源默认值猜测。目标运行时约束（`core_m0` 零堆分配与目标派生静态栈界 `<= target.thread_stack_bytes / 4`、Zone B 托管运行时、`< 16 KiB` `no_std` Wasm 客户端）仍由对应 limits 和 Cargo profile 固定，禁止用零散隐式 feature flag 拼凑安全边界。
4. **受控人工豁免逃生舱（Audited Override with TTL）**：针对强证明体系中的紧急运维例外，任何人工豁免必须以结构化契约显式声明五要素——**签发主体、精确作用范围（scope）、硬过期时间（TTL）、审计理由与复核条件**——严禁无期限静默绕过门禁。

## 知识图谱关联边
- `[depends_on]` $\to$ [SPEC-M2 句法与 CST 层](./M2_SYNTAX_CST_FMT.md)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean`
- `[proves]` $\to$ `proofs/lean4/Gift/Integration/Gift52_ParadigmSeamAndControlClosure.lean`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/workspace/cross_module_linker.rs`
- `[refines]` $\to$ `crates/gift-runtime-ledger/src/causal/workspace_governance.rs`
