---
name: gift-language-author
description: 编写并修复符合 Gift v2.4+ 统一表层语法（ADR-068）的 .gift 源程序，规避常见语法陷阱并执行 decide 空洞两阶段开发与 giftc 自愈循环。
---

# Gift v2.4+ 语言编写规范

编写或修改任何 `.gift` 源程序时，严格遵循本规范、`ADR-068` 单一统一表层语法及 `docs/spec/ref/` 下的机器可读参考契约（`grammar.ebnf`、`stdlib.sig`、`ast.schema.json`、`tokens.json`、`error_codes.json`）。

## 1. 统一表层语法（ADR-068）

- 严格限定词法表为 14 个全局关键字、3 个上下文关键字与 2 个循环关键字。
- 严禁使用任何 `@` 属性语法（词法阶段以 `E-LEX-NO-AT` 拒绝）。
- 全文件统一采用 `{ ... }` 花括号代码块风格。
- 严格区分赋值语义：`=` 用于不可变纯值绑定，`<-`、`+=`、`-=` 仅用于实体状态迁移。

## 2. 核心语言构造

- `Entity`（状态实体）、`rule`（迁移规则）、`port`（外部副作用端口）、`unit`（语义计量单位）、`when`（完备分支匹配）、`always`/`keep`/`never`（不变式、守恒与禁用约束）、`decide`（有类型空洞）。

## 3. 五类常见 LLM 语法陷阱

1. 误用 `fn`/`let`/`struct`/`return`：改用 `Entity`、`rule`、`=` 纯绑定与末表达式求值。
2. 误用花括号构造器 `Vault {}`：统一使用圆括号调用 `Vault(...)`。
3. 编写悬空 `if`：改用完备 `when` 分支。
4. 使用裸位宽类型 `u64`/`i32`：改用语义化类型与 `unit`。
5. 混用 `:` 缩进块：所有块体必须使用 `{ ... }` 包裹。

## 4. `decide` 空洞两阶段工作流与夹具归属

1. 先定义 `Entity`/`unit`/`port`/`always`/`keep`/`never` 与 `rule` 骨架，未决体暂写为 `decide` 并通过 `giftc check`。
2. 逐洞填充具体迁移逻辑，反复执行 `giftc check --llm-compact <file.gift>` 按 `code | file:line:col | counterexample | patch` 修复直至零诊断。
3. **文件归属**：纯正向教学与参考蓝图置于 `examples/`（`basics/`、`workspaces/`、`blueprints/`）；预期报错的负向诊断用例置于 `tests/ui/fail/`；自举一致性压力模块置于 `tests/conformance/crucible/`，变更后执行 `python3 scripts/check_ssot.py` 校验隔离规则。
