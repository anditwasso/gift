# Gift 静态诊断与表层合规 UI 测试黄金集（`tests/ui/`）

本目录收录 Gift 编译器的静态诊断与表层合规 UI 回归测试夹具，共计 **36 份**：

- `tests/ui/fail/`（**30 份**负向夹具）：覆盖词法物理层（M1）、LL(1) CST 句法层（M2）、类型检查与直接降级层（M4）、确定性集合律、MVS-2A 纯值范式、TINI 机密非干涉、Zone A 全停机与效应隔离、恢复代数幂等性以及 `always` 状态不变式验证器；每份均声明精确的 `//~ ERROR <CODE>` 指令，且全部诊断码均在 [`docs/spec/ref/diagnostics.json`](../../docs/spec/ref/diagnostics.json) 注册。
- `tests/ui/pass/`（**6 份**正向夹具）：覆盖有界 `for` 循环、穷尽 `match`、泛型记录、端口边界、`std.core` 绑定与 Zone A `unit` 不变式；每份均声明 `//~ PASS` 指令，预期零诊断通过。

规范依据以仓库单一真源为准，参见[宪政总纲](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[M1 词法物理层规约](../../docs/spec/M1_LEXER_PHYSICAL.md)、[M2 句法与无损 CST 规约](../../docs/spec/M2_SYNTAX_CST_FMT.md)、[词法记号真源 `tokens.json`](../../docs/spec/ref/tokens.json) 与[诊断错误码真源 `diagnostics.json`](../../docs/spec/ref/diagnostics.json)。

## 1. `//~ ERROR <CODE>` 与 `//~ PASS` 机读指令规范

为对标 `rustc compiletest` 风格并支持零硬编码自动化校验，所有 `tests/ui/` 夹具遵循统一的机读标注规范：

1. **负向指令格式**：在精确触发违例的源码行正上方（独立注释行，对应下一行行号）或同行行尾标注 `//~ ERROR <EXACT-CODE>`，其中 `<EXACT-CODE>` 必须与 [`diagnostics.json`](../../docs/spec/ref/diagnostics.json) 中已注册的规范诊断码逐字一致。
2. **正向指令格式**：所有 `tests/ui/pass/*.gift` 夹具在文件首行声明 `//~ PASS`，预期在 `giftc check` 静态检查下零诊断通过。
3. **单一真源驱动测试**：集成测试 [`differential_e2e.rs`](../../crates/gift-cli/tests/integration/differential_e2e.rs) 直接通过 `extract_ui_expected_errors` 解析每份 `tests/ui/fail/*.gift` 的 `(line, code)` 指令并进行精确错误码与行号断言，不再维护硬编码子串映射表；静态表层门禁由 [`.agents/skills/gift-author/scripts/check_gift_surface.py`](../../.agents/skills/gift-author/scripts/check_gift_surface.py) 校验；复合夹具 [`fail/adversarial_negatives.gift`](./fail/adversarial_negatives.gift) 同时由 [`single_spine_oracle_e2e.rs`](../../crates/gift-cli/tests/integration/single_spine_oracle_e2e.rs) 验证。

示例：

```gift
fn main() -> Int {
  //~ ERROR E-SYN-FORBIDDEN-SEMICOLON
  bind total = 42;
  total
}
```

## 2. 全部 30 份负向诊断夹具映射表（`tests/ui/fail/*.gift`）

| # | 用例文件 | 校验阶段 | `//~ ERROR` 预期错误码 | 测试不变量与触发违例 | 规范依据 |
| --- | --- | --- | --- | --- | --- |
| 1 | [`fail/adversarial_negatives.gift`](./fail/adversarial_negatives.gift) | 复合静态检验层 | `E-TYP-NON-EXHAUSTIVE-MATCH`、`E-EFF-CORE-M0-IMPURE` | 复合对抗夹具：缺少 `.Settled` 分支的非穷尽 `match`、纯函数直接调用 `Audit.log` 及纯 `main` 调用 `! Audit` 函数 | [`single_spine_oracle_e2e.rs`](../../crates/gift-cli/tests/integration/single_spine_oracle_e2e.rs)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 2 | [`fail/reject_at_attr.gift`](./fail/reject_at_attr.gift) | 词法层（M1） | `E-SYN-NO-AT-ATTR` | 永久禁用 `@` 属性前缀（`@inline`），防止隐藏注解与宏魔法 | [SPEC-M1 §3.4](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 3 | [`fail/reject_bidi_trojan.gift`](./fail/reject_bidi_trojan.gift) | 词法安全层（M1） | `E-SYN-BIDI-TROJAN` | 源码包含 Trojan Source（CVE-2021-42574）双向控制符 `U+202E`，防止视觉欺骗注入 | [SPEC-M1](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 4 | [`fail/reject_block_comment.gift`](./fail/reject_block_comment.gift) | 词法层（M1） | `E-SYN-FORBIDDEN-BLOCK-COMMENT` | 物理移除 C 风格 `/* ... */` 块注释，全语言仅允许 `//`、`///`、`//!` 单行注释 | [SPEC-M1 §3.2](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`tokens.json`](../../docs/spec/ref/tokens.json) |
| 5 | [`fail/reject_chained_comparison.gift`](./fail/reject_chained_comparison.gift) | 句法层（M2 CST） | `E-SYN-CHAINED-COMPARISON` | 禁止链式比较运算 `0 < x < 10`，强制使用 `&&` 显式连接（ADR-074） | [SPEC-M2](../../docs/spec/M2_SYNTAX_CST_FMT.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 6 | [`fail/reject_colon_block.gift`](./fail/reject_colon_block.gift) | 句法层（M2 CST） | `E-SYN-BLOCK-BRACE-ONLY` | 拒绝已移除的冒号缩进块语法 `fn ...:`，所有代码块必须使用 `{ ... }` | [SPEC-M2](../../docs/spec/M2_SYNTAX_CST_FMT.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 7 | [`fail/reject_conservation_breach.gift`](./fail/reject_conservation_breach.gift) | 不变式验证层（M4） | `E-INV-CONSERVATION-VIOLATED` | 单边增发 `seller += amt` 破坏 `always buyer + seller == total_supply` 账本守恒律 | [总纲 §1.2 / §2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 8 | [`fail/reject_duration_unit.gift`](./fail/reject_duration_unit.gift) | 词法层（M1） | `E-LIT-DURATION-NO-DAYS` | 拒绝模糊日历时长单位 `1d`，时长字面量仅允许精确 SI/时钟单位 `ns\|us\|ms\|s\|min\|h` | [`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 9 | [`fail/reject_for_missing_in.gift`](./fail/reject_for_missing_in.gift) | 句法层（M2 CST） | `E-SYN-FOR-IN` | `for i 0..4` 循环头缺少上下文关键字 `in` | [SPEC-M2](../../docs/spec/M2_SYNTAX_CST_FMT.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 10 | [`fail/reject_guard_must_be_never.gift`](./fail/reject_guard_must_be_never.gift) | 类型与降级层（M4） | `E-TYP-GUARD-MUST-BE-NEVER` | `check x > 0 else { 42 }` 的 `else` 分支返回 `Int` 而非发散为 `Never` | [`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 11 | [`fail/reject_immutable_rebind.gift`](./fail/reject_immutable_rebind.gift) | MVS-2A 纯值层（M4） | `E-PAR-IMMUTABLE-REBIND` | 对不可变 `bind count = 1` 值绑定施加 `count <- 2` 跃迁赋值 | [`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 12 | [`fail/reject_invalid_named_arg.gift`](./fail/reject_invalid_named_arg.gift) | 句法层（M2 CST） | `E-SYN-INVALID-NAMED-ARG` | 命名参数 `add_pair(1: 2)` 左侧非标识符 | [SPEC-M2](../../docs/spec/M2_SYNTAX_CST_FMT.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 13 | [`fail/reject_loop_ctrl_outside_loop.gift`](./fail/reject_loop_ctrl_outside_loop.gift) | 句法层（M2 CST） | `E-SYN-LOOP-CTRL-OUTSIDE-LOOP` | 在有界 `for` 循环体外使用循环域关键字 `break` | [SPEC-M2](../../docs/spec/M2_SYNTAX_CST_FMT.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 14 | [`fail/reject_metric_cardinality.gift`](./fail/reject_metric_cardinality.gift) | 端口值域与基数防护层 | `E-RANGE-PORT-OVERFLOW` | 将无界动态 `user_id: Text` 传入监控指标端口，触发端口值域溢出与高基数防护 | [`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 15 | [`fail/reject_missing_record_field.gift`](./fail/reject_missing_record_field.gift) | 类型检查层（M4） | `E-TYP-MISSING-FIELD` | 构造 `Money(amount: 100)` 时遗漏必填字段 `currency` | [`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 16 | [`fail/reject_non_exhaustive_match.gift`](./fail/reject_non_exhaustive_match.gift) | 类型检查层（M4） | `E-TYP-NON-EXHAUSTIVE-MATCH` | 对枚举 `Color` 执行 `match` 时缺少 `Color.Blue` 分支，违反穷尽性不变量 | [`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 17 | [`fail/reject_non_idempotent_retry.gift`](./fail/reject_non_idempotent_retry.gift) | 恢复代数层（Law R3） | `E-REC-RETRY-NON-IDEMPOTENT` | 禁止对未声明幂等键（`L0NonIdempotent`）的外部扣款端口施加自动重试 | [`diagnostics.json`](../../docs/spec/ref/diagnostics.json)、[`recovery_algebra.rs`](../../crates/gift-v1-frontend/src/analysis/effects/recovery_algebra.rs) |
| 18 | [`fail/reject_nondeterministic_collection.gift`](./fail/reject_nondeterministic_collection.gift) | 确定性集合层（M4） | `E-COL-NONDETERMINISTIC` | 禁止使用非确定性 `HashMap<Text, Int>`，强制使用有序确定性集合 | [总纲 §1.2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 19 | [`fail/reject_optional_chain.gift`](./fail/reject_optional_chain.gift) | 词法/句法层（M1/M2） | `E-SYN-FORBIDDEN-OPT-CHAIN` | 永久禁用可选链运算符 `?.`，强制使用显式 `match`、`check` 或后缀 `?` 传播 | [SPEC-M1 §3.4](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`tokens.json`](../../docs/spec/ref/tokens.json) |
| 20 | [`fail/reject_retired_keywords.gift`](./fail/reject_retired_keywords.gift) | 词法/句法层（M1/M2） | `E-SYN-EXPECTED-ITEM` | 拒绝已淘汰冗余关键字 `pub`、`let`、`var`、`if`、`while`、`return`，守护 22 关键字零重载冻结词表 | [总纲 §1.2 / N-02](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[SPEC-M1 §3.3](../../docs/spec/M1_LEXER_PHYSICAL.md) |
| 21 | [`fail/reject_secret_in_interp.gift`](./fail/reject_secret_in_interp.gift) | 安全与 TINI 层（M4） | `E-SEC-SECRET-IN-INTERP` | 禁止将 `Secret<Text>` 机密值插值进入字符串字面量，防止非干涉泄漏 | [`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 22 | [`fail/reject_semicolon.gift`](./fail/reject_semicolon.gift) | 词法层（M1） | `E-SYN-FORBIDDEN-SEMICOLON` | 物理移除分号 `;` 语句终结符，强制遵循确定性换行续行律（FE-02） | [SPEC-M1 §3.1 / §5](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`tokens.json`](../../docs/spec/ref/tokens.json) |
| 23 | [`fail/reject_trailing_closure.gift`](./fail/reject_trailing_closure.gift) | 句法层（M2 CST） | `E-SYN-FORBIDDEN-TRAILING-CLOSURE` | 禁止函数调用后的尾随闭包 `run_step(x) { ... }`，保障 LL(1) 无歧义解析 | [SPEC-M2](../../docs/spec/M2_SYNTAX_CST_FMT.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 24 | [`fail/reject_type_mismatch.gift`](./fail/reject_type_mismatch.gift) | 类型检查层（M4） | `E-TYP-RET-MISMATCH` | 函数体返回 `Bool` 与声明返回类型 `Int` 不相容 | [`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 25 | [`fail/reject_unbounded_loop.gift`](./fail/reject_unbounded_loop.gift) | Wall 2 全停机验证层 | `E-W2-UNBOUNDED-LOOP` | 超界/无界循环违反 Zone A 全停机与 Wall 2 有界循环约束 | [总纲 §1.2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 26 | [`fail/reject_undeclared_effect.gift`](./fail/reject_undeclared_effect.gift) | 效应与端口边界层 | `E-EFF-CAPABILITY-MISSING` | 纯函数调用未在签名中声明的 `AuditLog.record` 端口能力 | [`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 27 | [`fail/reject_unknown_type.gift`](./fail/reject_unknown_type.gift) | 类型检查层（M4） | `E-TYP-UNKNOWN-IDENT` | 引用未声明标识符/类型 `NonExistentType`，违反类型宇宙封闭性 | [`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 28 | [`fail/reject_when_missing_else.gift`](./fail/reject_when_missing_else.gift) | 类型与降级层（M4） | `E-TYP-WHEN-MISSING-ELSE` | 无 `else` 分支的 `when x > 1 { 99 }` 产出非 `Unit` 值 `Int` | [`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 29 | [`fail/reject_zone_a_effect.gift`](./fail/reject_zone_a_effect.gift) | 效应隔离层（Zone A） | `E-EFF-CORE-M0-IMPURE` | Zone A 纯核函数未声明能力即调用外部副作用端口 `AuditSink.emit`，违反零 I/O 纯度边界 | [总纲 §1.2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |
| 30 | [`fail/reject_zone_a_recursive_adt.gift`](./fail/reject_zone_a_recursive_adt.gift) | Zone A 静态栈界层 | `E-ZON-RECURSIVE-ADT-ZONE-A` | Zone A 纯核中声明无界递归代数数据类型 `Expr`，违反零堆分配与静态栈上界约束 | [总纲 §1.2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`diagnostics.json`](../../docs/spec/ref/diagnostics.json) |

## 3. 全部 6 份正向合规夹具映射表（`tests/ui/pass/*.gift`）

| # | 用例文件 | 指令 | 覆盖语言特性与不变量 |
| --- | --- | --- | --- |
| 1 | [`pass/pass_bounded_for.gift`](./pass/pass_bounded_for.gift) | `//~ PASS` | 有界范围 `for i in 0..10` 与合法循环体内 `continue` 控制流 |
| 2 | [`pass/pass_exhaustive_match.gift`](./pass/pass_exhaustive_match.gift) | `//~ PASS` | 封闭枚举 `Mode` 的完全穷尽 `match` 分支覆盖 |
| 3 | [`pass/pass_generic_pair.gift`](./pass/pass_generic_pair.gift) | `//~ PASS` | 泛型记录 `Pair<A, B>` 声明、具现化与纯值返回 |
| 4 | [`pass/pass_port_boundary.gift`](./pass/pass_port_boundary.gift) | `//~ PASS` | 显式 `port Clock` 能力边界声明与受控调用 |
| 5 | [`pass/pass_std_core_bind.gift`](./pass/pass_std_core_bind.gift) | `//~ PASS` | 标准库 `bind std.core` 绑定与完整 `when ... else` 条件求值 |
| 6 | [`pass/pass_zone_a_unit.gift`](./pass/pass_zone_a_unit.gift) | `//~ PASS` | Zone A `unit Counter` 声明、`always value >= 0` 状态不变式与纯方法 |

## 4. 本地校验命令

静态表层与注册诊断码校验（无需 Rust 工具链）：

```bash
python3 .agents/skills/gift-author/scripts/check_gift_surface.py tests/ui/fail tests/ui/pass
```

在具备完整 Rust 工具链的本地环境中，可通过以下集成测试入口复测全部 36 份 UI 夹具与系统级正例：

```bash
cargo test -p gift-cli --test integration differential_e2e
cargo test -p gift-cli --test integration single_spine_oracle_e2e
```
