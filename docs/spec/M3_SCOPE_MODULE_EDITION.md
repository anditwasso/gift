---
id: SPEC-M3
status: frozen
cell: I1,I5->O1,O3/Safety+Pareto
discipline: Compiler/Modularity
axis: Referential-Locality
---

# M3 · 名称作用域、模块化与演进规约（$\text{AST} \times \text{Graph}_{\text{pkg}} \to \text{HIR}$）

> **覆盖单元**：完整前端设计第 9–11 单元（隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)），定型 `FE-03` 词法级零遮蔽与纯值局部性、文件即模块与无环依赖 DAG、`gift.toml` 演进及零 `@` 测试隔离规范。

---

## 单元 9 · `FE-03` 词法级零遮蔽与纯值局部性

为在不引入满屏 `self.` 噪音的同时根治同义遮蔽（Field Shadowing）与跨引用远距修改（Hickey 反驳攻击）：
1. **实体内零字段遮蔽（`E-SCOPE-FIELD-SHADOW`）**：
   在任一实体 `Entity` 内部的变迁规则或成员函数中，严禁参数或局部绑定使用与该实体任一字段同名的标识符。违反时编译器静态拒止并发射 **`E-SCOPE-FIELD-SHADOW`**，彻底消灭“误改局部变量却以为修改账本字段”的静默逻辑错误。
2. **仅实体自身字段允许状态跃迁（`+=` / `-=` / 字段赋值）**：
   字段变更语法（`field += x`、`field -= x`、`field = x`）**仅合法存在于所属实体自身的因果变迁规则内部**。对外部函数参数执行原地修改（`E-MUT-EXTERNAL-PARAM-FORBIDDEN`）或在独立纯因果规则内试图变异外部状态（`E-MUT-OUTSIDE-ENTITY`）均被静态拒止。
3. **独立因果规则 100% 引用透明**：
   实体外的所有因果规则均为纯值计算，结合 MVS-2A 借用语义零堆别名（`Gift03`、`Gift50`）。

---

## 单元 10 · 文件即模块、目录限定引用与无环包依赖 DAG

1. **零 `module` / `use` 全局关键字**：
   源码文件路径直接决定模块命名空间（如 `ledger/Vault.gift` $\to$ `ledger.Vault`）；跨模块调用通过路径/大驼峰命名空间限定引用（如 `Vault.open(...)`），杜绝通配符 `import *` 污染作用域。
2. **Tarjan SCC + 字典序 Kahn 无环 DAG**：
   多文件/多包链接器通过 Tarjan 强连通分量检测拒绝循环依赖（`E-PKG-CYCLIC-DEPENDENCY`，输出最短循环见证链），并按字典序 Kahn 拓扑排序（$O(V \log V + E)$）确保任何文件系统枚举顺序下输出逐比特一致。
3. **4 级可见性格**：
   `private < pkg < workspace < public` 在单主干链接阶段严格核验，防止内部实现类型越界泄漏（`E-PKG-VISIBILITY`）。

---

## 单元 11 · `gift.toml` Edition 演进、`giftc migrate` 与零 `@` 测试/DST 隔离

1. **`gift.toml` Edition 与 `giftc migrate`**：
   工程清单 `gift.toml` 固定声明 `edition`（如 `"2026"`）与能力授权上限；`giftc migrate` 通过 CST 无损改写执行历史语法升级并保留全部注释。
2. **零 `@` 测试与确定性仿真测试（`*.test.gift` / `*.dst.gift`）**：
   - 全语言严禁 `@test` 等注解装饰器（零 `@` 宪法）。
   - 单元测试与多随机种子故障注入测试分别独立置于 `*.test.gift` 与 `*.dst.gift` 文件中，通过第 3 原语 **`bind`** 将生产代码依赖的真实 `port`（如 `Clock`、`Net`、`Db`）确定性注入为 `SimClock` / `SimNet` / `MockDb` 桩实现。
   - 正式构建产物（`giftc build`）在目录层与端口解析层天然隔离测试文件，绝不将测试/仿真代码或故障注入钩子打入生产二进制。

---

## 知识图谱关联边（Knowledge Graph Edges）
- `[depends_on]` $\to$ [SPEC-M2 句法与 CST 层](./M2_SYNTAX_CST_FMT.md)
- `[refines]` $\to$ [ADR-058 FE-03 实体零遮蔽与纯值局部性](../adr/ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md)
- `[proves]` $\to$ `proofs/lean4/Gift50_FrontEndLocalityAndContracts.lean` (`@spec(SPEC-M3)`)
- `[refines]` $\to$ `crates/gift-v1-frontend/src/unified_direct_lower.rs` (`@spec(SPEC-M3)`)
- `[refines]` $\to$ `crates/gift-v1-frontend/src/cross_module_linker.rs` (`@spec(SPEC-M3)`)
