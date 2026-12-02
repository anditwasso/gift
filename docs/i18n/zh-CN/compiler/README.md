> **语言**: [English](../../../../compiler/README.md) | **简体中文**

# Gift 自举引导架构（`compiler/`）

本目录存放按三区制（Zone A / B / C）清晰划分的 Gift 语言自举模块（`3 + 3 + 3 = 9` 个模块）。规范性表层规则见 [`spec/machine/grammar_21word.ebnf`](../../../../spec/machine/grammar_21word.ebnf)；Stage-2 自举二进制编译仍追踪于 [`GAP-V3-02`](../../../../OPEN_GAPS.md)。

## 三区单向拓扑

| 分区 | 层级 | 路径 | 不变量与职责 |
| --- | --- | --- | --- |
| **Zone A（纯核心内核）** | `core_m0` | `compiler/zone_a/*.gift`（`3`） | 词法分类状态机、LL(1) 顶层项预测器以及 Wall-2 `GFC3` 证书步进验真器。纯全值算术、零堆分配、零 `port`/FFI、零 `unsafe`。 |
| **Zone B（托管分析层）** | `dist_m2` | `compiler/zone_b/*.gift`（`3`） | 结构类型合一（`Jpi5State`）、内存 IR 位置/借用检查（`PlaceState`）及代数效应行消解（`EffectRowState`）。无直接 OS/FFI 调用。 |
| **Zone C（宿主边界层）** | `app_host` | `compiler/zone_c/*.gift`（`3`） | 多车道目标对象发射器（`LaneEmitter`）、内存区静默/清零协调（`ArenaCoord`）及 DDC 运维上下文（`OpsContext`）。与 Stage-0 Rust crate（`crates/`）对接。 |

依赖严格单向下流（`Zone C -> Zone B -> Zone A`）：Zone A MUST NOT 声明或调用任何 `port`，也不得依赖 Zone B/C。

## 模块清单

| 分区 | 文件 | 核心符号与职责 |
| --- | --- | --- |
| Zone A | [`zone_a/lexer.gift`](../../../../compiler/zone_a/lexer.gift) | `LexerState`, `is_forbidden_byte`, `is_forbidden_pair`, `classify_byte`, `lex_next` |
| Zone A | [`zone_a/parser.gift`](../../../../compiler/zone_a/parser.gift) | `ParserState`, `predict_top_item`, `parse_item`（LL(1) `k = 1`，深度 `<= 64`） |
| Zone A | [`zone_a/tcb_check.gift`](../../../../compiler/zone_a/tcb_check.gift) | `Gfc3Cursor`, `validate_gfc3_header`, `is_trust_hole_op`, `verify_step` |
| Zone B | [`zone_b/typeck.gift`](../../../../compiler/zone_b/typeck.gift) | `Jpi5State`, `unify_types` |
| Zone B | [`zone_b/memir.gift`](../../../../compiler/zone_b/memir.gift) | `PlaceState`, `check_loans` |
| Zone B | [`zone_b/effect.gift`](../../../../compiler/zone_b/effect.gift) | `EffectRowState`, `discharge_row` |
| Zone C | [`zone_c/codegen.gift`](../../../../compiler/zone_c/codegen.gift) | `LaneEmitter`, `emit_object` |
| Zone C | [`zone_c/runtime.gift`](../../../../compiler/zone_c/runtime.gift) | `ArenaCoord`, `quiesce_zero` |
| Zone C | [`zone_c/ops.gift`](../../../../compiler/zone_c/ops.gift) | `OpsContext`, `verify_ddc` |

## Stage-0 验证

对每个模块分别运行 `giftc check`。在仓库根目录下的 POSIX Shell 中执行：

```sh
for source in compiler/zone_[abc]/*.gift; do
    giftc check "$source" || exit 1
done
```

在 PowerShell 中执行：

```powershell
Get-ChildItem compiler/zone_?/*.gift -File | ForEach-Object {
    giftc check $_.FullName
    if ($LASTEXITCODE -ne 0) { throw "Stage-0 check failed for $($_.FullName)" }
}
```

Stage-0 检查逐一校验各源文件。独立的 Stage-2 编译及不动点（Fixed Point）验收标准定义于[自举缺口](../../../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)。
