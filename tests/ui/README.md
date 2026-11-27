# Gift 静态诊断负向测试黄金集（`tests/ui/`）

本目录收录 Gift 编译器的**负向静态诊断回归测试夹具**，全部统一收纳于 `tests/ui/fail/`（共 18 份），用以检验词法分析、LL(1) 句法分析、类型检查、Zone A 全停机与效应隔离、恢复代数幂等性、可观测性基数防护以及 `always` 状态不变式验证器对非法程序的确定性拒绝行为。所有用例均预期在静态检查阶段以非零状态码退出，并命中对应规范错误码。

规范依据以仓库单一真源为准，参见[宪政总纲](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[M1 词法物理层规约](../../docs/spec/M1_LEXER_PHYSICAL.md)、[M2 句法与无损 CST 规约](../../docs/spec/M2_SYNTAX_CST_FMT.md)、[词法记号真源 `tokens.json`](../../docs/spec/ref/tokens.json) 与[诊断错误码真源 `error_codes.json`](../../docs/spec/ref/error_codes.json)。

## 1. P-1 零重载 22 关键字负向诊断黄金集（`tests/ui/fail/reject_*.gift`，12 份）

本组用例严格遵循 P-1 零重载 `16 + 4 + 2 = 22` 冻结表层语法，每份夹具以最小单故障模式精确触发一项规范硬拦截约束（其中 `fail/reject_at_attr.gift` 已与既有基线夹具去重合并）：

| 用例文件 | 校验阶段 | 触发违例 | 预期错误码 | 规范依据 |
| --- | --- | --- | --- | --- |
| [`fail/reject_semicolon.gift`](./fail/reject_semicolon.gift) | 词法层（M1） | 使用被物理移除的分号 `;` 终结语句 | `E-SYN-NO-SEMICOLON` | [SPEC-M1 §3.1 / §5](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`tokens.json`](../../docs/spec/ref/tokens.json) |
| [`fail/reject_at_attr.gift`](./fail/reject_at_attr.gift) | 词法层（M1） | 使用被永久禁用的 `@` 属性前缀（`@inline`） | `E-SYN-NO-AT-ATTR` | [SPEC-M1 §3.4](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| [`fail/reject_block_comment.gift`](./fail/reject_block_comment.gift) | 词法层（M1） | 使用被物理移除的 `/* ... */` 块注释 | `E-LEX-NO-BLOCK-COMMENT` | [SPEC-M1 §3.2](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`tokens.json`](../../docs/spec/ref/tokens.json) |
| [`fail/reject_optional_chain.gift`](./fail/reject_optional_chain.gift) | 词法/句法层（M1/M2） | 使用被永久禁用的可选链运算符 `?.` | `E-SYN-FORBIDDEN-OPT-CHAIN` | [SPEC-M1 §3.4](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| [`fail/reject_retired_keywords.gift`](./fail/reject_retired_keywords.gift) | 词法/句法层（M1/M2） | 使用已淘汰关键字 `pub`、`let`、`var`、`if`、`while`、`return` | `E-SYN-EXPECTED-ITEM` / `E-SYN-UNEXPECTED-TOKEN` | [总纲 §1.2 / N-02](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[SPEC-M1 §3.3](../../docs/spec/M1_LEXER_PHYSICAL.md) |
| [`fail/reject_unbounded_loop.gift`](./fail/reject_unbounded_loop.gift) | 全停机验证层（Zone A） | `for n > 0 by n` 循环体使终止秩递增，违反良基停机性 | `E-TOT-UNBOUNDED-LOOP` | [总纲 §1.2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[SPEC-M2 §1 / §3](../../docs/spec/M2_SYNTAX_CST_FMT.md) |
| [`fail/reject_zone_a_effect.gift`](./fail/reject_zone_a_effect.gift) | 效应隔离层（Zone A） | Zone A 纯核函数直接调用外部副作用端口 `AuditSink.emit` | `E-EFF-CORE-M0-IMPURE` / `E-EFF-CAPABILITY-MISSING` | [总纲 §1.2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| [`fail/reject_conservation_breach.gift`](./fail/reject_conservation_breach.gift) | 不变式验证层（M4） | 单边增发 `seller += amt` 违背 `always buyer + seller == total_supply` | `E-INV-CONSERVATION-VIOLATED` / `E-INV-ALWAYS-UNPROVEN` | [总纲 §1.2 / §2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| [`fail/reject_bidi_trojan.gift`](./fail/reject_bidi_trojan.gift) | 词法安全层（M1） | 源码包含 Trojan Source（CVE-2021-42574）双向控制符 `U+202E` | `E-LEX-BIDI-CONTROL` | [SPEC-M1](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`p1_evolution_doctest_unicode.rs`](../../crates/gift-v1-frontend/src/frontend/p1_evolution_doctest_unicode.rs) |
| [`fail/reject_zone_a_recursive_adt.gift`](./fail/reject_zone_a_recursive_adt.gift) | Zone A 静态栈界层 | Zone A 纯核中声明无界递归代数数据类型 `Expr` | `E-ZONEA-RECURSIVE-ADT` | [总纲 §1.2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md) |
| [`fail/reject_non_idempotent_retry.gift`](./fail/reject_non_idempotent_retry.gift) | 恢复代数层（Law R3） | 对 `L0NonIdempotent` 外部端口施加自动重试 | `E-REC-RETRY-NON-IDEMPOTENT` | [`error_codes.json`](../../docs/spec/ref/error_codes.json)、[`recovery_algebra.rs`](../../crates/gift-v1-frontend/src/analysis/recovery_algebra.rs) |
| [`fail/reject_metric_cardinality.gift`](./fail/reject_metric_cardinality.gift) | 可观测性防护层（#29） | 指标标签绑定无界动态 `user_id: Text` 触发高基数爆炸防护 | `E-OBS-UNBOUNDED-CARDINALITY` | [`p1_debug_pgo_observability.rs`](../../crates/gift-v1-frontend/src/analysis/p1_debug_pgo_observability.rs) |

## 2. 既有负向诊断回归夹具（`tests/ui/fail/*.gift`，其余 6 份）

本组夹具（连同上表已去重合并的 [`fail/reject_at_attr.gift`](./fail/reject_at_attr.gift)）由集成测试套件 [`differential_e2e.rs`](../../crates/gift-cli/tests/integration/differential_e2e.rs) 与 [`single_spine_oracle_e2e.rs`](../../crates/gift-cli/tests/integration/single_spine_oracle_e2e.rs) 直接消费，覆盖 v2.4 基线与 P-1 单主干诊断回归：

| 用例文件 | 校验阶段 | 触发违例 | 预期错误码 | 备注 |
| --- | --- | --- | --- | --- |
| [`fail/reject_duration_unit.gift`](./fail/reject_duration_unit.gift) | 词法层 | 模糊日历时长单位 `1d` | `E-LIT-DURATION-NO-DAYS` | 已标注 `// EXPECT-ERROR: E-LIT-DURATION-NO-DAYS`，仅允许 `ns\|us\|ms\|s\|min\|h` |
| [`fail/reject_non_exhaustive_match.gift`](./fail/reject_non_exhaustive_match.gift) | 类型检查层 | 对开放类型 `Str` 缺少兜底分支的 `match` | `E-TYP-NON-EXHAUSTIVE-MATCH` | 穷尽性校验回归 |
| [`fail/reject_type_mismatch.gift`](./fail/reject_type_mismatch.gift) | 类型检查层 | `Int + Bool` 算术运算两侧类型不相容 | `E-TYP-MISMATCH` | 基础类型相容性回归 |
| [`fail/reject_undeclared_effect.gift`](./fail/reject_undeclared_effect.gift) | 降级与端口边界层 | 调用未经 `port` 声明的外部动作 `write_log` | `E-LOW-UNKNOWN-CALLEE` | 外部动作端口封闭性回归 |
| [`fail/reject_unknown_type.gift`](./fail/reject_unknown_type.gift) | 类型检查层 | 引用未声明类型 `HashMap` | `E-TYP-UNKNOWN-TYPE` | 类型宇宙封闭性回归 |
| [`fail/adversarial_negatives.gift`](./fail/adversarial_negatives.gift) | 复合证明/静态检验层 | 非穷尽 `match`、纯函数泄露 `Audit.log` 及调用 `! Audit` 函数 | `E-TYP-NON-EXHAUSTIVE-MATCH` / `E-EFF-CORE-M0-IMPURE` | 已现代化至 P-1 22 关键字语法 |

## 3. 本地校验命令

本目录仅存放静态负向测试源文件与索引文档；在具备完整 Rust 工具链的本地环境中，可通过以下集成测试入口复测既有诊断夹具：

```bash
cargo test -p gift-cli --test integration differential_e2e
cargo test -p gift-cli --test integration single_spine_oracle_e2e
```
