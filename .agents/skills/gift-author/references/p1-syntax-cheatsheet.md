# Gift P-1 Surface Syntax Cheatsheet (22-Keyword 16+4+2)

Aligned with `docs/spec/ref/tokens.json`, `docs/spec/ref/grammar.ebnf`, `std/*.gift`, and the finalized **10-Pillar World-Optimal Standard** ([`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../../docs/architecture/ARCHITECTURE_STANDARD.md) Sections 13–14: `L1`–`L7` Timeless Naming + 10-Pillar Constitution; `scripts/check_ssot.py` `28/28`, `Check 27–28`).

## 1. The Frozen 22 Keywords (16 + 4 + 2)

| Tier | Count | Keywords |
|---|---|---|
| **Global** | 16 | `type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false` |
| **Contextual** | 4 | `in`, `by`, `within`, `round` |
| **Loop-domain** | 2 | `break`, `continue` |

## 2. Five Orthogonal Top-Level Constructs

```gift
// 1. Module import / local immutable binding
bind std.core.Outcome
bind std.decimal.HalfEven

// 2. Dimensional / currency unit
unit USD
unit Meter
unit Second
unit Speed = Meter / Second

// 3. Data record, sum ADT, or stateful entity with invariants
type Outcome<T, E> =
  | Ok(value: T)
  | Fail(error: E)
  | Cancel
  | Halt

type BoundedSlice<T>(
  offset: Int,
  len: Int,
  cap: Int,
) {
  always offset >= 0 && len >= 0 && cap >= 0
  always offset + len <= cap
  never offset < 0 || len < 0 || offset + len > cap

  fn is_empty() -> Bool {
    len == 0
  }
}

// 4. External capability / Zone C FFI port
port AuditSink {
  fn emit(msg: Text) -> Outcome<Int, Text>
}

// 5. Pure function and entry point
fn add_checked(a: Int, b: Int) -> Int {
  a + b
}

fn main() -> Int {
  add_checked(20, 22)
}
```

## 3. Control Flow, Guards & State Transitions

- **Guards (`check ... else`)**: Early-exit guard returning a variant via leading dot-shorthand:
  ```gift
  check rel_end <= len else .OutOfBounds(index: rel_end, len: len)
  ```
- **Branching (`when` / `else`)**:
  ```gift
  when amount > 0 {
    amount
  } else {
    0
  }
  ```
- **Exhaustive `match`**: All ADT variants must be covered (Maranget matrix verified).
- **Bounded Loops (`for ... in`)**: Only bounded iteration is allowed in Zone A (`break`/`continue` valid inside loops only).
- **State Transition Operators (`<-`, `+=`, `-=`)**: Distinct from `=` (immutable `bind` / equality `==`). Never mutate `bind` locals, external params, or loop induction variables.
- **Entity Invariants**: `always` (state invariant), `keep` (frame/conservation invariant), `never` (unreachable forbidden state).

## 4. Forbidden Surface Constructs

| Forbidden | Diagnostic Code | Idiomatic Replacement |
|---|---|---|
| `;` | `E-SYN-NO-SEMICOLON` | Newline statement termination |
| `/* ... */` | `E-LEX-NO-BLOCK-COMMENT` | `//` line comments |
| `@attr` | `E-SYN-NO-AT-ATTR` | Native `type` / `always` / `keep` / `never` / `port` |
| `a?.b` | `E-SYN-FORBIDDEN-OPT-CHAIN` | `match`, `check`, or `?` propagation |
| `a < b < c` | `E-SYN-CHAINED-COMPARISON` | `a < b && b < c` |
| Bidi chars (`U+202E`, etc.) | `E-LEX-BIDI-CONTROL` | Pure ASCII identifiers & sanitized text |
| Zone A raw `f32`/`f64` | `E-TYP-ZONE-A-FLOAT` | Exact `Decimal` or Zone C `std.float.TotalF64` |
| Duration `1d` | `E-LIT-DURATION-NO-DAYS` | `24h` (`ns\|us\|ms\|s\|min\|h`) |
