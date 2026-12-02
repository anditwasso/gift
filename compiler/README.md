> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/compiler/README.md)

# Gift Self-Hosted Bootstrap Architecture (`compiler/`)

This directory holds the Gift-language bootstrap modules partitioned cleanly into Zones A, B, and C (`3 + 3 + 3 = 9` modules). Normative surface rules live in [`spec/machine/grammar_21word.ebnf`](../spec/machine/grammar_21word.ebnf); Stage-2 self-hosted binary compilation remains tracked under [`GAP-V3-02`](../OPEN_GAPS.md).

## Three-Zone Unidirectional Topology

| Zone | Tier | Paths | Invariants & Responsibilities |
| --- | --- | --- | --- |
| **Zone A (Pure Core Kernel)** | `core_m0` | `compiler/zone_a/*.gift` (`3`) | Token classification FSM, LL(1) top-level item predictor, and Wall 2 `GFC3` certificate step validator. Pure total arithmetic, zero heap, zero `port`/FFI, zero `unsafe`. |
| **Zone B (Managed Analysis)** | `dist_m2` | `compiler/zone_b/*.gift` (`3`) | Structural type unification (`Jpi5State`), memory-IR place/loan verification (`PlaceState`), and algebraic effect row discharge (`EffectRowState`). No direct OS/FFI calls. |
| **Zone C (Host Boundary)** | `app_host` | `compiler/zone_c/*.gift` (`3`) | Multi-lane object emitter (`LaneEmitter`), arena quiescence/zeroing (`ArenaCoord`), and DDC ops context (`OpsContext`). Interfaces with Stage-0 Rust crates (`crates/`). |

Dependencies flow strictly downward (`Zone C -> Zone B -> Zone A`): Zone A MUST NOT declare or invoke any `port` or depend on Zone B/C.

## Module Inventory

| Zone | File | Primary Symbols & Focus |
| --- | --- | --- |
| Zone A | [`zone_a/lexer.gift`](zone_a/lexer.gift) | `LexerState`, `is_forbidden_byte`, `is_forbidden_pair`, `classify_byte`, `lex_next` |
| Zone A | [`zone_a/parser.gift`](zone_a/parser.gift) | `ParserState`, `predict_top_item`, `parse_item` (LL(1) `k = 1`, depth `<= 64`) |
| Zone A | [`zone_a/tcb_check.gift`](zone_a/tcb_check.gift) | `Gfc3Cursor`, `validate_gfc3_header`, `is_trust_hole_op`, `verify_step` |
| Zone B | [`zone_b/typeck.gift`](zone_b/typeck.gift) | `Jpi5State`, `unify_types` |
| Zone B | [`zone_b/memir.gift`](zone_b/memir.gift) | `PlaceState`, `check_loans` |
| Zone B | [`zone_b/effect.gift`](zone_b/effect.gift) | `EffectRowState`, `discharge_row` |
| Zone C | [`zone_c/codegen.gift`](zone_c/codegen.gift) | `LaneEmitter`, `emit_object` |
| Zone C | [`zone_c/runtime.gift`](zone_c/runtime.gift) | `ArenaCoord`, `quiesce_zero` |
| Zone C | [`zone_c/ops.gift`](zone_c/ops.gift) | `OpsContext`, `verify_ddc` |

## Stage-0 Validation

Run `giftc check` separately for each module. From the repository root on POSIX shells:

```sh
for source in compiler/zone_[abc]/*.gift; do
    giftc check "$source" || exit 1
done
```

On PowerShell:

```powershell
Get-ChildItem compiler/zone_?/*.gift -File | ForEach-Object {
    giftc check $_.FullName
    if ($LASTEXITCODE -ne 0) { throw "Stage-0 check failed for $($_.FullName)" }
}
```

Stage-0 checking verifies the source files individually. The [bootstrap gap](../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10) defines the separate compiled Stage-2 and fixed-point acceptance.
