# Gift v1.0 — 1-Page God-Tier Language Reference Card

> **7 Top-Level Constructs · 30 Global Keywords · Zero `@` · 100% LL(2) · Zero Unsafe Core · Formal-by-Default**

## 1. Quick Translation Table (From Rust / TypeScript / Go)
| Concept | Rust / TS / Go | Gift v1.0 |
| :--- | :--- | :--- |
| Module / Exports | `mod` / `pub` | File path = module; `export`, `export(pkg)`, `export(workspace)` |
| Generics (zero turbofish) | `f::<T>(x)` | `f<T>(x)` (`FOLLOW_TYPE_ARGS` disambiguated) |
| Fallible return / propagate | `Result<T, E>` / `?` | `-> T ! E`, `fail Err`, `expr?`, `expr catch e => ...` |
| Optional / coalesce | `Option<T>` / `??` | `T?`, `Some(v)` / `None`, `opt ?? fallback` (no `nil`/`null`, no `?.`) |
| Mutation (MVS-2A) | `let mut x; f(&mut x)` | `var x = ...; f(var x)` (call-site `var` mandatory) |
| Closure / Pipeline | `\|x\| x + 1` / chained | `x => x + 1` and `xs \|> filter(x => x > 0) \|> sum()` |
| Effects / DI / Tx | `ctx: Context` / `async` | `with Db.tx(idempotency: key) { ... }` (zero function coloring) |
| Persistent Aggregate | ORM + State machine | `design Order(id: OrderId) { ... states { ... } on ... }` |
| Verification / Tests | Unit tests + external prover | `spec Name { must ... conserves ... example ... simulate ... }` |

## 2. Lexicon & Naming Constitution (Lexer-Enforced)
- **`UpperIdent`** (`PascalCase`, no `_`): 100% of Types, Effects, Designs, Constructors (`Int`, `UInt`, `Str<64>`, `WallTime`, `Money<Usd>`, `Order<Paid>`).
- **`LowerIdent`** (`snake_case`): 100% of values, fields, functions, `on` transitions, modules.
- **Literals**: `42`, `10.50` (contextual `Decimal<S>`), `500ms`/`30s`/`5m`/`2h` (SI `Duration` only), `64KiB`/`16MiB` (IEC bytes only), `"hello {name}"`.
- **Exact 30 Global Reserved Words** (`28` syntax + `2` bools):
  `use`, `type`, `effect`, `fn`, `handle`, `spec`, `design`, `export`, `as`, `let`, `var`, `if`, `else`, `match`, `in`, `for`, `while`, `break`, `continue`, `return`, `with`, `when`, `fail`, `catch`, `is`, `parallel`, `race`, `self`, `true`, `false`.
- **Contextual Only** (free as identifiers): `pkg`, `workspace`, `opaque`, `coherent`, `by`, `extern`, `states`, `from`, `init`, `on`, `const`, `decide`, `timeout`, `compensate`, `must`, `forbid`, `conserves`, `eventually`, `unique`, `within`, `residual`, `example`, `property`, `simulate`, `expect`, `cases`, `forall`, `exists`, `sum`, `old`, `any`, `err`, `smt`, `induction`, `rank`, `dst`, `trust`.

## 3. Seven Irreducible Top-Level Constructs
```gift
use std.money.{Money, Usd}
export type OrderId = opaque Str<32>
export effect Payments { fn charge(key: Str<64>, amt: Money<Usd>) -> TxId ! PayErr }
export fn total(items: Vec<Money<Usd>>) -> Money<Usd> ! Overflow { items |> fold(Money.zero(), (a, b) => a +? b) }
export handle StripePayments for Payments { ... }
export design Order(id: OrderId) { ... }
export spec OrderLaws for Order { ... }
```

## 4. Operator Precedence (Highest -> Lowest, Zero Clash)
1. `.field`, `.method()`, `f<T>(...)`, `xs[i]`, `?` (propagate)
2. Unary `-`, `!` (call-site `var` is strictly an `Arg` prefix, not an expression operator)
3. `as` (cast), `is` (type/pattern narrowing)
4. `*`, `/`, `%`, `*?`, `/?`, `%?`
5. `+`, `-`, `+?`, `-?`
6. `..`, `..=` (ranges)
7. `|>` (pipeline)
8. `<<`, `>>`, `&`, `^`, `|` (bitwise, on `Wrap<U>`/`U*`)
9. `==`, `!=`, `<`, `<=`, `>`, `>=`
10. `&&` -> `||` -> `??` (optional coalesce) -> `catch`
11. `==>` (spec implication) -> `=` (assignment) -> `x => expr` (lambda)

## 5. Three Zones & Effects
- **Zone A (`core_m0`, Pure & Total)**: Zero `alloc`, zero `unsafe`, bounded loops (`for`/`BoundedFold`), SMT + Wall 2 proven.
- **Zone B (`dist_m2`, Durable Workflows)**: `PersistedCps<S>`, `with Db.tx(idempotency: ...)`, `parallel` / `race`, `Retry`, `timeout`, `compensate` (4-way Outcome Lattice `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`).
- **Zone C (`host_rt`, Boundary & I/O)**: HTTP/gRPC/SQL/DuckDB/AI adapters; all ingress wrapped in `Untrusted<T>` until validated.
- **Capabilities**: Install once at boundary via `with Auth.authenticate(req)? { ... }` (`Session<out Role> + Tenant` with rank-2 brand `'t`).

## 6. Complete Mini-Capstone (Typestate + Money + Idempotent Tx + Spec)
```gift
use std.money.{Money, Usd}
use std.db.Db

export design Escrow(id: Str<32>) {
  amount: Money<Usd> #1
  var released: Money<Usd> #2

  states {
    Funded -> Released | Refunded
    Released
    Refunded
  }

  on release(key: Str<64>) -> Unit ! EscrowErr from Funded -> Released with Db {
    with Db.tx(idempotency: key) {
      released = amount
      state = .Released
    }
  }

  spec Laws {
    must released <= amount by smt
    conserves amount by smt
  }
}
```
