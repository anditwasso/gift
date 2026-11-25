# 02. Supreme Language Design Decision Ledger (15 Core Trade-Offs)

Every core choice in Gift v1.0 is Pareto-optimal across 5 dimensions: **HR** (Human Readability), **AI** (LLM `pass@1`), **PU** (Parser Unambiguity), **FS** (Formal Soundness), and **RD** (Refactoring/Diff Stability).

| ID | Gift v1.0 Lock | Rejected Alternatives | Why Pareto-Optimal |
| :--- | :--- | :--- | :--- |
| **D01** | **7 Constructs** (`use, type, effect, fn, handle, spec, design`) | 8 (`+module`), 5–6 (drop `handle`/`design`) | Drops `module` file-header duplication while preserving Orphan Rule coherence and `core_m0` coalgebra encapsulation. |
| **D02** | **0 `@` Attributes** (`TokenKind::At` deleted) | 9 CoreAttrs, 45 Spring-style `@` | Eliminates `@` hallucination & cuts Code LOC `-38.6%` to `-69.2%` with 0 Wall-2 TCB growth. |
| **D03** | **`{}` Braces + Virtual `;` (no `do`)** | Python/Haskell offside indent, mandatory `;` | Zero whitespace lexer state, resilient to LLM diff/copy-paste, crisp line endings. |
| **D04** | **`let` / `var` (MVS-2A value-first)** | Rust `let mut` + `&mut` / `'a`, all-mutable `let` | Clean 3-char column alignment; separates local rebinding from aliasing; zero lifetime hell. |
| **D05** | **`-> T ! E` + `fail` + explicit `?` + `catch`** | `Result<T, E>` `Ok`/`Err` noise, silent throws | Zero `Ok(...)` clutter, preserves Single-Glyph Exit Invariant for `Db.tx` rollback & Saga auditability. |
| **D06** | **`<T>` + direct zero-turbofish `f<T>(x)`** | `.<T>`/`::<T>` turbofish, `[T]` square brackets | `[T]` collides irreducibly with `xs[i]` indexing (`handlers[X](req)`), breaking standalone CST; `<T>` + $O(N)$ `failed_lt` achieves >95% LLM `pass@1` with 1-to-1 delimiter orthogonality. |
| **D07** | **`.Variant` Dot-Shorthand** | Mandatory `Enum.Variant`, global unqualified | Eliminates enum stutter and ML typo-catch-all footgun while preserving nominal exhaustiveness. |
| **D08** | **Inline `with` Lexical Blocks** | Nested callback closures (`Db.tx(cap, fn(tx) => ...)`) | Halves nesting depth (`8 -> 4`), keeps native `?`/`return`, enforces `!CPS` barriers statically. |
| **D09** | **`for` Auto-`BoundedFold` (Zone A)** | Manual `.fold(...)`, unbounded `while` in Zone A | Familiar imperative loop ergonomics lowering directly to terminating total folds in `M0-ANF`. |
| **D10** | **Unified `when` (purged `where`)** | Overloaded `where` + `if` + `@validate` | Single predicate keyword projecting to SMT, `TaintGate`, `Codec`, and `Arbitrary` generators. |
| **D11** | **`export` / `export(pkg)` / `export(workspace)`** | Rust `pub(crate)`/`pub(super)` | Intent-oriented API visibility immune to internal directory moves; maps cleanly to `GFI1 v2`. |
| **D12** | **3-Tier Wire Tags (opt-in trailing `#N`)** | Mandatory `1:` prefix on every type, external `.proto` | 90% of domain types stay tag-free (`GFI1 v2` auto-hash); compact `#N` stays right-aligned when needed. |
| **D13** | **`+?`, `-?`, `*?`, `/?`, `%?` Checked-Propagate** | `.checked_add()?` chains, silent wrap/saturate | Preserves infix math precedence and eliminates silent financial clamping drift. |
| **D14** | **Value-First Default (`opaque type` opt-out)** | Explicit `@derive(...)` | Eliminates repetitive derive headers while `Secret`/`SealedPii` block unsafe traits by induction. |
| **D15** | **Zero `async`/`await` Coloring + `parallel`/`race`** | Colored `async`/`await` + `Future`/`Pin` | Direct-style algebraic effects compile identically to `PersistedCps<S>`, Tokio, Embassy, and Tier 2 DST. |
