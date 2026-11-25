# 01. Supreme Zero-`@` Pure Unified Intent Grammar (Milestones 29–30 Final Lock)

## 1. Seven Irreducible Top-Level Constructs & Zero `@` Lexer
`TokenKind::At` (`@`) is permanently deleted from `gift-syntax` (`E-LEX-NO-AT` with `MachineApplicable` auto-fix). `module` is deleted (filesystem path = module path; `src/lib.gift` `export use` = external package API).

```ebnf
SourceFile ::= TopItem* EOF
TopItem    ::= Vis? ( UseDecl | "opaque"? TypeDecl | ("extern" StrLit)? EffectDecl
                    | FnDecl  | "coherent"? HandleDecl | SpecDecl | DesignDecl )
Vis        ::= "export" ( "(" ("pkg" | "workspace") ")" )?
```

**Global Reserved Keyword Budget (30 clean keywords; deleted `do`, `pub`, `mut`, `where`, `module`, `on_err`, `async`, `await`):**
- 7 Constructs: `use`, `type`, `effect`, `fn`, `handle`, `spec`, `design`
- 2 Visibility/Alias: `export`, `as`
- 18 Control/Binding/Concurrency/Error: `let`, `var`, `if`, `else`, `match`, `in`, `for`, `while`, `break`, `continue`, `return`, `with`, `when`, `fail`, `catch`, `is`, `parallel`, `race`
- 3 Values: `self`, `true`, `false`
- Contextual only (never globally reserved): `pkg`, `workspace`, `opaque`, `coherent`, `by`, `extern`, `states`, `from`, `init`, `on`, `const`, `decide`, `compensate`, `timeout`, `must`, `forbid`, `conserves`, `eventually`, `unique`, `within`, `residual`, `example`, `property`, `simulate`, `expect`, `cases`, `forall`, `exists`, `sum`, `old`.

## 2. How All 45 Historical `@attributes` Collapsed to ZERO
- `@derive(...)` -> **Value-First by default** (P1 structural induction for `Eq, Ord, Hash, Codec, Debug, Display, Default, Arbitrary, MetricLabels` + unique-payload `From`); `opaque type` opts out; `Secret<T>` / `SealedPii` fail structural `Display`/`Codec` automatically.
- `@validate`, `@conservation`, `@policy_theorem`, `@test`, `@prop`, `@dst`, `@decreases` -> Unified **9-clause `spec`** (`when`, `must`, `forbid`, `conserves`, `eventually`, `unique`, `example`, `property`, `simulate` + `by smt | induction | rank | dst | trust`).
- `@wire(...)` -> **3-Tier Wire Identity**: Tier 1 internal types (0 tags); Tier 2 persisted types (`GFI1 v2` auto-assigned deterministic `BLAKE3` field tags, rename via `as "wire_name"`); Tier 3 opt-in explicit compact trailing `#N` tags & `_ #5..=6` tombstones & `| ..` open enums.
- `@mem(...)` -> Zone A `core_m0` is `no_alloc` + 24B `CoreErr` by construction; `step_mode = "in_place"` lives in `gift.toml [design.<Name>]`.
- `@host(...)` -> Native `extern "rust" effect PgDriver in IsolatedPool { ... }` (audited in `gift.lock v2`).
- `@allow`, `@cfg` -> `gift.toml [[lints.allow]]` and `[target.<t>.modules]`.
- `@deprecated` -> Structured `/// Deprecated(since = "..."): ...` in lossless `TriviaMap` -> `GFI1 v2`.

## 3. Core Expressive & Aesthetic Locks (M30)
1. **Generics Without Turbofish (`<T>` + `f<T>(x)`)**: Guaranteed-$O(N)$ type-independent speculative lookahead with 1-bit `failed_lt` bitset + `UpperIdent` type stratification + atomic `Gt` lexer fusion. `.<T>` and `::<T>` emit `E-SYN-NO-TURBOFISH` with `MachineApplicable` auto-fix.
2. **Native Typed Errors & Optionals (`-> T ! E`, `fail`, `catch`, `T?`, `??`)**:
   - Happy path returns `T` directly (zero `Ok(...)` wrapping).
   - Failure uses diverging `fail e`; explicit postfix `?` preserves the **Single-Glyph Exit Invariant** for rollback/Saga auditability; `catch` handles single-arm or block recovery.
   - `T?` = `Option<T>`, `a ?? b` = right-assoc coalescing (`opt ?? fail .NotFound`). `?.` is explicitly **rejected** to prevent collision with `Db.load(id)?.balance`.
   - Checked-propagate operators `+?`, `-?`, `*?`, `/?`, `%?` at identical precedence to `+`/`-`/`*`/`/`/`%` auto-lift `Overflow`/`DivByZero`.
   - `| ..SubErr` sum inclusion + unique-wrapper `?` lifting eliminates manual `Into` glue.
3. **Persistent `design` Entities & Auto-Slices**: `design Account(id: AccountId) in Db { ... }` is the single source of truth for Zone A state, invariants, transitions, and Postgres persistence. Multi-entity `on transfer(from: Account, to: Account, ...)` auto-lowers to sorted-key `ORDER BY entity_id ASC FOR UPDATE`, `core_m0::step_slice`, `SqlxAdapter` batched `UNNEST` write-back, `FORCE ROW LEVEL SECURITY`, and atomic `E2.Outbox`.
4. **Zero-Coloring Concurrency & Block-Scoped `with`**: No `async`/`await`. `effect Pay = Db + Outbox + Auth`; `fn f(...) with Pay + Observe -> R ! E`; inline `with Observe.span("pay"), Db.tx(cap) { ... }` (3-way Commit/Abort exit, static `!CPS` barrier); `parallel { ... }`, `parallel(limit: N, queue: Q) for ...`, `race { ..., timeout(5s) => ... }`; pull-based `for chunk in stream` + `effect Yield<T>`.
5. **Surface Aesthetics & Data Manipulation**:
   - `{}` blocks with virtual `;` (zero `do`); `let` (immutable) vs `var` (local MVS-2A mutable + call-site `var` param).
   - Pratt `x => expr` / `(a, b) => expr` / `() => expr` lambdas + 1-level `_` placeholder (`_.rev`).
   - `{expr}` string interpolation + dedented `"""..."""` + `r"..."`; `0..n` / `0..=n` ranges; `|>` first-arg pipelines; `[T; N]` fixed arrays; transparent `Wrap<U>`/`Sat<U>`; named tuples `(k: v)` & named/default args `f(k = v)`.
   - Deep destructuring, `Pat as Ident` (zero `@`), `[head, ..tail]` zero-alloc slice patterns, `is` smart-narrowing, `for` auto-`BoundedFold` in Zone A, `.Variant` dot-shorthand inference, spread-first `{ ..old, a.b: v }`.
