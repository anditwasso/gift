# Gift 静态诊断负向测试黄金集（`tests/ui/`）

本目录收录 Gift 编译器的**负向静态诊断回归测试夹具**，全部统一收纳于 `tests/ui/fail/`（共 18 份），用以检验词法分析、LL(1) 句法分析、类型检查、Zone A 全停机与效应隔离、恢复代数幂等性、可观测性基数防护以及 `always` 状态不变式验证器对非法程序的确定性拒绝行为。所有用例均预期在静态检查阶段以非零状态码退出，并命中对应规范错误码。

规范依据以仓库单一真源为准，参见[宪政总纲](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[M1 词法物理层规约](../../docs/spec/M1_LEXER_PHYSICAL.md)、[M2 句法与无损 CST 规约](../../docs/spec/M2_SYNTAX_CST_FMT.md)、[词法记号真源 `tokens.json`](../../docs/spec/ref/tokens.json) 与[诊断错误码真源 `error_codes.json`](../../docs/spec/ref/error_codes.json)。

## 1. `//~ ERROR <CODE>` 诊断标注规范

为对标 `rustc compiletest` 风格并确保每一份负向夹具都可被自动化解析与精准定位，所有 `tests/ui/fail/*.gift` 文件均遵循统一的机读诊断标注规范：

1. **指令格式**：在精确触发违例的源码行正上方（或同行行尾）标注 `//~ ERROR <EXACT-CODE>`，其中 `<EXACT-CODE>` 必须与 [`error_codes.json`](../../docs/spec/ref/error_codes.json) 登记的规范诊断码逐字一致。
2. **真源对齐**：17 份 `tests/ui/fail/reject_*.gift` 夹具的 `<EXACT-CODE>` 与集成测试 [`differential_e2e.rs`](../../crates/gift-cli/tests/integration/differential_e2e.rs) 中的 `NEGATIVE_CODES` 注册表逐字一致；复合夹具 [`fail/adversarial_negatives.gift`](./fail/adversarial_negatives.gift) 的多点标注由 [`single_spine_oracle_e2e.rs`](../../crates/gift-cli/tests/integration/single_spine_oracle_e2e.rs) 验证。
3. **兼容性与最小故障原则**：既有文件头部的 `// EXPECT-ERROR: <CODE>` 声明予以保留以兼容历史校验脚本；每份夹具保持最小违例构造，不得因注释修改原有的词法或语义非法结构。

示例：

```gift
fn main() -> Int {
  //~ ERROR E-SYN-NO-SEMICOLON
  bind total = 42;
  total
}
```

## 2. 全部 18 份负向诊断夹具映射表（`tests/ui/fail/*.gift`）

下表完整映射 `tests/ui/fail/` 下全部 18 份负向夹具的 `//~ ERROR` 主错误码（含 `NEGATIVE_CODES` 允许的别名）、校验阶段及所测试的核心不变量：

| # | 用例文件 | 校验阶段 | `//~ ERROR` 预期错误码（及允许别名） | 测试不变量与触发违例 | 规范依据 |
| --- | --- | --- | --- | --- | --- |
| 1 | [`fail/adversarial_negatives.gift`](./fail/adversarial_negatives.gift) | 复合证明/静态检验层 | `E-TYP-NON-EXHAUSTIVE-MATCH`、`E-EFF-CORE-M0-IMPURE` | 复合对抗夹具：缺少 `.Settled` 分支的非穷尽 `match`、纯函数直接调用 `Audit.log` 及纯 `main` 调用 `! Audit` 函数 | [`single_spine_oracle_e2e.rs`](../../crates/gift-cli/tests/integration/single_spine_oracle_e2e.rs)、[`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| 2 | [`fail/reject_at_attr.gift`](./fail/reject_at_attr.gift) | 词法层（M1） | `E-SYN-NO-AT-ATTR` | 永久禁用 `@` 属性前缀（`@inline`），防止隐藏注解与宏魔法 | [SPEC-M1 §3.4](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| 3 | [`fail/reject_bidi_trojan.gift`](./fail/reject_bidi_trojan.gift) | 词法安全层（M1） | `E-LEX-BIDI-CONTROL`（别名：`E-LEX-UNICODE-GUARD`） | 源码包含 Trojan Source（CVE-2021-42574）双向控制符 `U+202E`，防止视觉欺骗注入 | [SPEC-M1](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`p1_evolution_doctest_unicode.rs`](../../crates/gift-v1-frontend/src/frontend/p1_evolution_doctest_unicode.rs) |
| 4 | [`fail/reject_block_comment.gift`](./fail/reject_block_comment.gift) | 词法层（M1） | `E-LEX-NO-BLOCK-COMMENT`（别名：`E-SYN-P1-FORBIDDEN-BLOCK-COMMENT`） | 物理移除 C 风格 `/* ... */` 块注释，全语言仅允许 `//`、`///`、`//!` 单行注释 | [SPEC-M1 §3.2](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`tokens.json`](../../docs/spec/ref/tokens.json) |
| 5 | [`fail/reject_conservation_breach.gift`](./fail/reject_conservation_breach.gift) | 不变式验证层（M4） | `E-INV-CONSERVATION-VIOLATED`（别名：`E-INV-ALWAYS-UNPROVEN`） | 单边增发 `seller += amt` 破坏 `always buyer + seller == total_supply` 账本守恒律 | [总纲 §1.2 / §2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| 6 | [`fail/reject_duration_unit.gift`](./fail/reject_duration_unit.gift) | 词法层（M1） | `E-LIT-DURATION-NO-DAYS` | 拒绝模糊日历时长单位 `1d`，时长字面量仅允许精确 SI/时钟单位 `ns\|us\|ms\|s\|min\|h` | [`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| 7 | [`fail/reject_metric_cardinality.gift`](./fail/reject_metric_cardinality.gift) | 可观测性防护层（#29） | `E-OBS-UNBOUNDED-CARDINALITY` | 禁止将无界动态 `user_id: Text` 作为指标标签值，静态阻断高基数爆炸 | [`p1_debug_pgo_observability.rs`](../../crates/gift-v1-frontend/src/analysis/p1_debug_pgo_observability.rs) |
| 8 | [`fail/reject_non_exhaustive_match.gift`](./fail/reject_non_exhaustive_match.gift) | 类型检查层 | `E-TYP-NON-EXHAUSTIVE-MATCH` | 对开放类型 `Str` 执行 `match` 时缺少兜底分支，违反穷尽性不变量 | [`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| 9 | [`fail/reject_non_idempotent_retry.gift`](./fail/reject_non_idempotent_retry.gift) | 恢复代数层（Law R3） | `E-REC-RETRY-NON-IDEMPOTENT` | 禁止对未声明幂等键（`L0NonIdempotent`）的外部扣款端口 `WireTransfer.debit_once` 施加自动重试 | [`error_codes.json`](../../docs/spec/ref/error_codes.json)、[`recovery_algebra.rs`](../../crates/gift-v1-frontend/src/analysis/recovery_algebra.rs) |
| 10 | [`fail/reject_optional_chain.gift`](./fail/reject_optional_chain.gift) | 词法/句法层（M1/M2） | `E-SYN-FORBIDDEN-OPT-CHAIN`（别名：`E-SYN-P1-FORBIDDEN-OPT-CHAIN`） | 永久禁用可选链运算符 `?.`，强制使用显式 `match`、`check` 或后缀 `?` 传播 | [SPEC-M1 §3.4](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`tokens.json`](../../docs/spec/ref/tokens.json) |
| 11 | [`fail/reject_retired_keywords.gift`](./fail/reject_retired_keywords.gift) | 词法/句法层（M1/M2） | `E-SYN-EXPECTED-ITEM`（别名：`E-SYN-UNEXPECTED-TOKEN`、`E-SYN-P1-FORBIDDEN-LEGACY-DECL`） | 拒绝已淘汰冗余关键字 `pub`、`let`、`var`、`if`、`while`、`return`，守护 22 关键字零重载冻结词表 | [总纲 §1.2 / N-02](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[SPEC-M1 §3.3](../../docs/spec/M1_LEXER_PHYSICAL.md) |
| 12 | [`fail/reject_semicolon.gift`](./fail/reject_semicolon.gift) | 词法层（M1） | `E-SYN-NO-SEMICOLON`（别名：`E-SYN-P1-FORBIDDEN-SEMICOLON`） | 物理移除分号 `;` 语句终结符，强制遵循确定性换行续行律（FE-02） | [SPEC-M1 §3.1 / §5](../../docs/spec/M1_LEXER_PHYSICAL.md)、[`tokens.json`](../../docs/spec/ref/tokens.json) |
| 13 | [`fail/reject_type_mismatch.gift`](./fail/reject_type_mismatch.gift) | 类型检查层 | `E-TYP-MISMATCH` | 算术运算 `10 + true` 两侧类型不相容，违反强静态类型相容性不变量 | [`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| 14 | [`fail/reject_unbounded_loop.gift`](./fail/reject_unbounded_loop.gift) | 全停机验证层（Zone A） | `E-TOT-UNBOUNDED-LOOP`（别名：`E-MIR-P1-UNBOUNDED-LOOP`） | `for n > 0 by n` 循环体使终止秩 `n` 递增而非向良基下界严格递减，违反 Zone A 全停机公理 | [总纲 §1.2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[SPEC-M2 §1 / §3](../../docs/spec/M2_SYNTAX_CST_FMT.md) |
| 15 | [`fail/reject_undeclared_effect.gift`](./fail/reject_undeclared_effect.gift) | 降级与端口边界层 | `E-LOW-UNKNOWN-CALLEE` | 调用未经 `port` 声明的外部动作 `write_log`，违反外部动作端口封闭性 | [`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| 16 | [`fail/reject_unknown_type.gift`](./fail/reject_unknown_type.gift) | 类型检查层 | `E-TYP-UNKNOWN-TYPE` | 引用未声明类型 `HashMap`，违反类型宇宙封闭性不变量 | [`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| 17 | [`fail/reject_zone_a_effect.gift`](./fail/reject_zone_a_effect.gift) | 效应隔离层（Zone A） | `E-EFF-CORE-M0-IMPURE`（别名：`E-EFF-CAPABILITY-MISSING`、`E-EFF-UNDECLARED`） | Zone A 纯核函数未声明能力即调用外部副作用端口 `AuditSink.emit`，违反 Zone A 零 I/O 纯度边界 | [总纲 §1.2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`error_codes.json`](../../docs/spec/ref/error_codes.json) |
| 18 | [`fail/reject_zone_a_recursive_adt.gift`](./fail/reject_zone_a_recursive_adt.gift) | Zone A 静态栈界层 | `E-ZONEA-RECURSIVE-ADT` | Zone A 纯核中声明无界递归代数数据类型 `Expr`，违反零堆分配与静态栈上界约束 | [总纲 §1.2](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md) |

## 3. 本地校验命令

本目录仅存放静态负向测试源文件与索引文档；在具备完整 Rust 工具链的本地环境中，可通过以下集成测试入口复测全部诊断夹具：

```bash
cargo test -p gift-cli --test integration differential_e2e
cargo test -p gift-cli --test integration single_spine_oracle_e2e
```
