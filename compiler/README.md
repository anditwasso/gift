# Gift Self-Hosted Compiler Architecture (Clean Spec v1.0)

This directory contains the 9 live `.gift` self-hosted compiler modules organized across Gift's three orthogonal trust and execution zones (`zone_a`, `zone_b`, `zone_c`). Every module strictly conforms to the frozen **Clean Spec v1.0 21-word strict LL(1) grammar** defined in [`spec/machine/grammar_21word.ebnf`](../spec/machine/grammar_21word.ebnf) (17 global keywords + 2 contextual keywords `in`/`by` + 2 loop-only keywords `break`/`continue`; zero `@`, zero `;`, zero `/* */` block comments, zero `?.`, zero `unsafe`, zero `usize`, wire-tagged records `type Foo { #1 ... }`) and passes `giftc check` with 0 errors.

## 1. Three-Zone Hybrid Self-Hosting Topology (3 + 3 + 3 = 9 Modules)

| Zone | Runtime Tier | Source Path | Modules | Responsibilities & Invariants |
| :--- | :--- | :--- | :---: | :--- |
| **Zone A (Pure Core Kernel)** | `core_m0` | `compiler/zone_a/*.gift` | 3 | Deterministic token classification FSM, strict LL(1) (`k = 1`) top-level predictor, and independent Wall 2 `GFC3` certificate magic/header & proof-step validator. Pure total arithmetic, zero heap allocation, zero `port`/FFI, zero `unsafe`, bounded depth/step invariants via `always`/`keep`/`never`. |
| **Zone B (Managed Analysis Layer)** | `dist_m2` | `compiler/zone_b/*.gift` | 3 | Structural type unification (`Jpi5State`), memory-IR place/loan borrow verification (`PlaceState`), and algebraic effect row discharge (`EffectRowState`). Managed analysis state with zero direct OS/FFI calls. |
| **Zone C (Host Boundary Layer)** | `app_host` | `compiler/zone_c/*.gift` | 3 | Multi-lane object emission (`LaneEmitter`), arena quiescence & zeroing coordination (`ArenaCoord`), and Diverse Double-Compiling (DDC) operational verification (`OpsContext`). Interfaces with the Stage 0 Rust host crates in `crates/`. |

### Unidirectional Dependency Invariant

```text
Zone C (app_host: codegen, runtime, ops + Stage 0 crates/)
   |  injects immutable source snapshots and host boundary handles
   v
Zone B (dist_m2: typeck, memir, effect)
   |  invokes pure Zone A lexical, syntactic, and Wall 2 TCB kernels
   v
Zone A (core_m0: lexer, parser, tcb_check)
```

- Zone A MUST NOT depend on Zone B or Zone C and MUST NOT declare or invoke any `port`.
- Zone B MUST NOT bypass explicit `port` boundaries to invoke OS, filesystem, or subprocess calls directly.

## 2. Live Module Inventory

### 2.1 Zone A — Pure Core Kernel (`compiler/zone_a/`)

| File | Primary Types & Entrypoints | Core Responsibilities & Invariants |
| :--- | :--- | :--- |
| [`zone_a/lexer.gift`](./zone_a/lexer.gift) | `LexerState`, `is_forbidden_byte`, `is_forbidden_pair`, `classify_byte`, `lex_next` | Clean Spec v1.0 21-word deterministic token classification FSM; hard-rejects `;` (59), `@` (64), `?.` (63, 46), and `/*` (47, 42); enforces non-negative `pos`/`emitted` (`always`) and monotonic `pos`/`revision` (`keep`). |
| [`zone_a/parser.gift`](./zone_a/parser.gift) | `ParserState`, `predict_top_item`, `parse_item` | Backtrack-free LL(1) (`k = 1`) top-level item predictor covering `EOF`, `bind`, `type`, `fn`, `port`, `unit`, and `always`/`keep`/`never`/`check` declarations; enforces bounded nesting depth `<= 64` (`never`) and monotonic `cursor`/`revision` (`keep`). |
| [`zone_a/tcb_check.gift`](./zone_a/tcb_check.gift) | `Gfc3Cursor`, `validate_gfc3_header`, `is_trust_hole_op`, `verify_step` | Independent Wall 2 `GFC3` certificate validator; verifies magic `0x47464333` (`1195787059`) and version `3`, unconditionally rejects trust-hole opcodes (`255`), caps step count at `65536` (`never`), and updates deterministic XOR hash accumulator with monotonic `steps`/`revision` (`keep`). |

### 2.2 Zone B — Managed Analysis Layer (`compiler/zone_b/`)

| File | Primary Types & Entrypoints | Core Responsibilities & Invariants |
| :--- | :--- | :--- |
| [`zone_b/typeck.gift`](./zone_b/typeck.gift) | `Jpi5State`, `unify_types` | Jpi5 structural type inference and unification state transition kernel (`revision` monotonic increment, `status` validation). |
| [`zone_b/memir.gift`](./zone_b/memir.gift) | `PlaceState`, `check_loans` | Memory-IR place and non-lexical loan verification kernel for Zone A/B ownership and linear lease tracking. |
| [`zone_b/effect.gift`](./zone_b/effect.gift) | `EffectRowState`, `discharge_row` | Algebraic effect row tracking and capability discharge state transition kernel. |

### 2.3 Zone C — Host Boundary Layer (`compiler/zone_c/`)

| File | Primary Types & Entrypoints | Core Responsibilities & Invariants |
| :--- | :--- | :--- |
| [`zone_c/codegen.gift`](./zone_c/codegen.gift) | `LaneEmitter`, `emit_object` | Multi-lane native/Wasm object emission boundary (`Linux ELF64`, `Windows PE64`, `Wasm-Det`). |
| [`zone_c/runtime.gift`](./zone_c/runtime.gift) | `ArenaCoord`, `quiesce_zero` | Runtime arena coordination and deterministic quiescent zeroing boundary. |
| [`zone_c/ops.gift`](./zone_c/ops.gift) | `OpsContext`, `verify_ddc` | Diverse Double-Compiling (DDC) and reproducible-build verification context. |

## 3. Verification

All 9 modules under `compiler/zone_{a,b,c}/*.gift` are validated directly by the Stage 0 compiler frontend:

```bash
giftc check compiler/zone_a/lexer.gift
giftc check compiler/zone_a/parser.gift
giftc check compiler/zone_a/tcb_check.gift
giftc check compiler/zone_b/typeck.gift
giftc check compiler/zone_b/memir.gift
giftc check compiler/zone_b/effect.gift
giftc check compiler/zone_c/codegen.gift
giftc check compiler/zone_c/runtime.gift
giftc check compiler/zone_c/ops.gift
```
