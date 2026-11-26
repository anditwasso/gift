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

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)。主责 `G-09`（`GFCBOR1` 单射与 HoTT 双向下透镜迁移），协覆盖 `G-02`（静态绑定与作用域子域）。标的唯一归属契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。

## 1. `FE-03` 零字段遮蔽、局部栈纯度与前导 `_` 可见性
1. **实体内零字段遮蔽**：参数或局部绑定严禁与所属实体字段同名（`E-SCOPE-FIELD-SHADOW`）。
2. **局部栈纯度定理**：纯因果规则内部允许对**局部声明槽位**执行 `<-`/`+=`/`-=`（支撑有界 `for` 累加与 BFS），但严禁修改任何入参（`E-MUT-EXTERNAL-PARAM-FORBIDDEN`）或外部状态，对外保持 100% 引用透明。
3. **模块内 2 级 + 跨包 4 级可见性**：前导 `_helper` 为模块私有（零标注推导）；无前导 `_` 为模块公开（强制 `FE-04` 显式签名）；跨包 `pkg < workspace < public` 在 `gift.toml [exports]` 声明，零 `pub(crate)` 源码噪音。

## 2. 文件即模块、跨包别名消歧与无环 DAG
- 源码路径直接决定模块命名空间，零 `import`/`use`/`module` 关键字；
- 外部依赖包在 `gift.toml [dependencies]` 绑定唯一大驼峰别名 `Alias`，源码仅允许 `Alias.UpperIdent` 限定引用，彻底消除外部同名包冲突与目录移动 Diff 爆炸；
- Tarjan SCC 拒止循环依赖（输出最短环见证）+ 字典序 Kahn 拓扑排序确保跨平台确定性构建。

## 3. `edition`、HoTT 透镜迁移 `giftc migrate` 与零 `@` 测试隔离
- `giftc migrate` 在 `rowan` CST 上执行带自动优先级括号保全的无损改写，并核验 $\text{CoreIR}(\text{after}) = \text{CoreIR}(\text{before})$（同构输运零语义漂移）；
- `*.test.gift` / `*.dst.gift` 通过 `bind` 将 `port` 注入为 `SimClock`/`SimNet`/`MockDb`，正式构建物理隔离测试文件；
- 工作区治理原语（单调围栏原子写租约、语义影响传播图、隔离验证恢复收据）以纯 Rust 固化于 `crates/gift-runtime-ledger/src/workspace_governance.rs`。

## 知识图谱关联边
- `[depends_on]` $\to$ [SPEC-M2 句法与 CST 层](./M2_SYNTAX_CST_FMT.md)
- `[proves]` $\to$ `proofs/lean4/Gift50_FrontEndLocalityAndContracts.lean`
- `[proves]` $\to$ `proofs/lean4/Gift52_ParadigmSeamAndControlClosure.lean`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/cross_module_linker.rs`
- `[refines]` $\to$ `crates/gift-runtime-ledger/src/workspace_governance.rs`
