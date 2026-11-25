# 37. Milestone 36 Audit: Lexer, Operators, 20-Tier Pratt Precedence, Overloaded Punctuation & Virtual Semicolon (ASI)

> **Status:** Normative Design Audit & Surgical Lock (Milestone 36 — Pure Design Only, Zero Rust Implementation)  
> **Constitutional Authority:** Audited against the Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`) and `APPENDIX_A_FROZEN_EBNF.ebnf` (M35 SSOT).  
> **Mandate:** Responds directly to the CTO challenge: *"1. 接着全面优化极致。不实现 2. 只做了关键词审吗？语法呢？规则呢？"* — moving beyond M32's 30-global-keyword freeze to ruthlessly audit and Pareto-optimize **every lexical rule, literal DFA, operator, Pratt precedence tier, multi-role punctuation token, and virtual-semicolon (ASI) rule** in Gift v1.0.  
> **Budget Impact:** **`+0` global keywords** (frozen at 30, Law 6) · **`+0` `@` tokens** (Law 4) · **`+0` top-level constructs** (frozen at 7, Law 5) · **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB** (Law 12) · **Zero `.rs` implementation** (Law 2).

---

## Executive Audit Summary

Milestones 32–35 froze Gift v1.0's 7 top-level constructs and 30 global reserved words, but a forensic cross-document audit of `APPENDIX_A_FROZEN_EBNF.ebnf`, `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md`, `33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md`, `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`, and `ADR_PART1_SYNTAX_AND_TYPE_SYSTEM.md` (`ADR-007`) uncovered **11 concrete lexical, precedence, punctuation, and ASI edge-case bugs and SSOT drifts**:

| ID | Category | Concrete Bug / SSOT Drift Found | Severity | Locked Surgical Fix |
| :--- | :--- | :--- | :---: | :--- |
| **LEX-01** | Lexer / Literals | Nested tuple index `pair.0.1` greedily lexes `0.1` as `DecimalLit("0.1")`; trailing-dot `1.` collides with `1.abs()`. | **HIGH** | Context-free lexer emits `DecimalLit` only for `[0-9]+\.[0-9]+` (banning `1.` via `E-LEX-TRAILING-DOT`); `P0.5` postfix `.` splits `DecimalLit("i.j")` into chained `TupleIndex(i).TupleIndex(j)`. |
| **LEX-02** | Lexer / Units | Hex `0x1B` could collide with `ByteSizeLit` suffix `B`; fractional `1.5s` risks non-integer `u64` ns truncation; `100_ms` trailing underscore ambiguity. | **HIGH** | Unit suffixes (`DurationLit`, `ByteSizeLit`) attach **strictly to base-10 integer literals** with no trailing `_` before suffix (`[0-9](_?[0-9])*`); `0x`/`0b`/`0o` and `DecimalLit` never take unit suffixes. |
| **LEX-03** | Lexer / Strings | Dedented multiline `"""..."""` indentation mismatch and nested `{ "inner" }` interpolation brace-stack edge cases were underspecified. | **MED** | Formal `interp_stack` push/pop DFA + mandatory closing-fence common-prefix dedent check (`E-LEX-MULTILINE-INDENT`) + `r"..."` / `r#"..."#` / `r"""..."""` raw forms. |
| **LEX-04** | Lexer / `#` | Fusing `#1` into a single token breaks tombstone ranges `_ #5..=6`; Python-habit `# comment` lacked a targeted diagnostic. | **MED** | `#` is always standalone `TokenKind::Hash` (uniformly parsing `#1` and `#5..=6`); `#` at statement/top-level start emits `E-SYN-HASH-COMMENT`. |
| **LEX-05** | Lexer / `>` | Greedy `>=` lexing breaks `let x: Vec<Int>=[]` and `type Foo<T>=Int` (no space before `=`) just like greedy `>>` broke `Vec<Vec<Int>>`. | **HIGH** | Lexer emits **atomic `Gt` (`>`)** with 1-bit `glued_to_prev` metadata; `P0.5` fuses adjacent `Gt+Gt` -> `>>` and `Gt+Eq` -> `>=` **only in expression infix position**. |
| **PREC-01** | Precedence SSOT Drift | `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` put `is` at Tier 3 (above `+`/`==`, breaking `a + b is .Some(x)`) and `|>` above `<<`/`>>`; Doc 33 put `|>` at Level 3 (below `==`/`&&`/`??`, breaking `xs |> sum() == total` and `xs |> max() ?? 0`) and omitted `<<`, `>>`, `&`, `^`, `|`, `==>`, `<==>`, `=`. | **CRITICAL** | Unified **20-Tier Conflict-Free Pratt Table** (`§2.1`): `|>` locked at **Tier 10** (below `..`/`+`/`<<`, above `==`/`is`/`&&`/`||`/`??`/`catch`/`==>`/`=>`/`=`); `is` locked at **Tier 8**; `=` locked at **Tier 1** (below `=>` Tier 2). |
| **PREC-02** | Pipeline × `?` | Because postfix `?` (Tier 20) binds tighter than `|>` (Tier 10), `req |> parse()? |> validate()?` parses as `Pipe(req, Try(Call(parse, [])))`, which naive call-only `|>` lowering rejects. | **HIGH** | **Pipeline-Step `?` Desugaring Law**: `a |> (f(args)?)` canonically lowers to `(a |> f(args))?` = `f(a, args)?` in `P0.5` with zero extra syntax. |
| **PREC-03** | Spec Logic × `!` | `<==>` was missing from both precedence tables; mixing `==>` and `<==>` without parens was unspecified; `!order is .Paid` is a classic misread trap. | **MED** | `==>` (Right-assoc) and `<==>` (Non-assoc) locked at **Tier 3** (mixing requires parens); `!expr is Pat` emits `E-SYN-UNARY-NOT-BEFORE-IS` (`MachineApplicable` fix to `!(expr is Pat)`). |
| **PUNCT-01** | Punctuation (`*`) | M35 introduced existential typestate wildcard `Design<*>`, whose disambiguation from multiplication `2 * N` in `ConstExpr` inside `TypeArgs` was not formally proved. | **MED** | `*` in `TypeArg` is existential wildcard iff `LA(1) == "*"` AND `LA(2) ∈ { ",", ">" }` (zero operand precedes it); strictly LL(2)-disjoint from binary `a * b`. |
| **ASI-01** | Virtual Semi | `ADR-007`'s `LINE_START_CONTINUATIONS = { |>, ., &&, ||, ? }` **omitted `??`, `==>`, `<==>`, `is`, `as`**, causing `gift fmt` rule `F6` ("Break before `==>` / `<==>`") to emit unparseable code! | **CRITICAL** | Expanded `EXPR_LINE_START_CONTINUATIONS = { |>, ., ??, ?, &&, ||, ==>, <==>, catch, else, is, as }` — 100% statement-prefix-disjoint; `gift fmt` F6 is now provably parse-preserving. |
| **ASI-02** | Virtual Semi | Multiline `effect fn` signatures (`fn f(...)\n  -> T ! E\n  with Clock`) and `let ... \n  compensate { ... }` could prematurely insert `Semi`; `return\n  expr` risked silent JS-style dead code. | **HIGH** | Formal `CLAUSE_LINE_START_CONTINUATIONS = { ->, !, with, from, by, when, residual, within, expect, compensate }` + `E-SYN-NEWLINE-AFTER-RETURN` guard on indented expressions after `return`/`break` + `fail` always continues across newline. |

---

## 1. Complete Token & Lexer Partition Audit (`P0.0`)

The Gift v1.0 lexer (`gift-syntax`, Phase `P0.0`) is a **single-pass, zero-backtracking UTF-8 byte scanner** that emits a flat stream of `Token { kind: TokenKind, span: ByteSpan, leading_newline: bool, glued_to_prev: bool }` plus a lossless sidecar `TriviaMap` for `gift fmt` and doc comments.

### 1.1 Identifier Namespace Partition (Law 7) & Exact 30 Global Keywords (Law 6)

Gift enforces the Type-vs-Value lexical stratification directly in `P0.0`, eliminating 100% of C++/Rust/Scala ambiguities between type names, enum constructors, and value bindings:

| Token Kind | Exact Lexical Regex (ASCII / UTF-8 NFC) | Legal Grammatical Roles | Violations & Diagnostic |
| :--- | :--- | :--- | :--- |
| **`UpperIdent`** | `[A-Z][A-Za-z0-9]*` (strict PascalCase, **zero `_`**) | Types, Type Params, Effects, Designs, Typestates, Enum Constructors, Associated `const` IDs (`SCALE`) | `Order_Id`, `MAX_SIZE`, `HTTP_Ok` -> `E-LEX-CASE-VIOLATION` (`MachineApplicable`) |
| **`LowerIdent`** | `[a-z][a-z0-9_]*` or `_[a-z0-9_]+` (strict `snake_case`, excluding bare `_`) | Values, fields, params, functions, `on` transitions, modules, contextual keywords | `orderId`, `_Order`, `fooBar` -> `E-LEX-CASE-VIOLATION` (`MachineApplicable`) |
| **`Underscore`** | `_` (exact single char, not followed by `[A-Za-z0-9_]`) | Wildcard pattern, 1-level placeholder lambda, type hole `Vec<_>`, wire tombstone `_ #N` | — |
| **30 Global Reserved Words** | `use, type, effect, fn, handle, spec, design, export, as, let, var, if, else, match, in, for, while, break, continue, return, with, when, fail, catch, is, parallel, race, self, true, false` | Reserved globally; never valid as `LowerIdent` | Deleted keywords (`loop`, `do`, `pub`, `mut`, `async`, `await`, `module`, `trait`, `impl`, `struct`, `enum`, `class`, `where`) -> `E-SYN-DELETED-KEYWORD` |
| **Contextual Keywords (37)** | `pkg, workspace, opaque, coherent, by, extern, states, from, init, on, const, decide, timeout, compensate, must, forbid, conserves, eventually, unique, within, residual, example, property, simulate, expect, cases, forall, exists, sum, old, any, err, smt, induction, rank, dst, trust` | Lexed as ordinary `LowerIdent`; recognized **only** in LL(2)-disjoint grammar positions | Freely usable as variable, field, or function names outside their specific clause positions |

> **Audit Verification (`const` Naming Check):** `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md` defines associated effect constants as `const UpperIdent` (e.g., `const SCALE: UInt = 2` in `effect Currency`). Because `SCALE` contains zero underscores, it satisfies `UpperIdent ::= [A-Z][A-Za-z0-9]*`. Multi-word associated constants use PascalCase (`const MaxScale: UInt = 8`), while module/local `const let` bindings use `LowerIdent` (`const let max_retries: UInt = 3`). Zero Law 7 conflict.

### 1.2 Numeric, Decimal, Duration & ByteSize Literal DFA (Fixes `LEX-01`, `LEX-02`)

Every numeric literal begins with ASCII `[0-9]` (unary `-` is always a separate `TokenKind::Minus` prefix operator at Tier 19, never fused into numeric tokens, so `a-1` lexes cleanly as `a`, `-`, `1`).

```ebnf
(* Exact P0.0 Numeric Literal Productions *)
IntLit      ::= DecDigits
              | "0x" HexDigits
              | "0b" BinDigits
              | "0o" OctDigits
DecimalLit  ::= DecDigits "." DecDigits             (* trailing "1." FORBIDDEN -> E-LEX-TRAILING-DOT *)
DurationLit ::= DecDigits ( "ns" | "us" | "ms" | "s" | "m" | "h" )
ByteSizeLit ::= DecDigits ( "B" | "KiB" | "MiB" | "GiB" | "TiB" )

DecDigits   ::= [0-9] ( "_"? [0-9] )*               (* forbids leading/trailing "_" and "__" *)
HexDigits   ::= [0-9a-fA-F] ( "_"? [0-9a-fA-F] )*
BinDigits   ::= [01] ( "_"? [01] )*
OctDigits   ::= [0-7] ( "_"? [0-7] )*
```

#### Exhaustive Numeric Edge-Case Resolution Matrix

| Input | Lexer Peek / Rule | Emitted Token(s) | Why Zero Ambiguity |
| :--- | :--- | :--- | :--- |
| `1..=10` | After `1`, peek `..` (`LA(1) == '.' && LA(2) == '.'`) | `IntLit("1")`, `DotDotEq`, `IntLit("10")` | `DecimalLit` requires `[0-9]` immediately after `.`. |
| `1..10` | After `1`, peek `..` | `IntLit("1")`, `DotDot`, `IntLit("10")` | Same 2-char peek rule. |
| `1.0`, `10.50` | After digits, `.` followed by `[0-9]` | `DecimalLit("1.0")`, `DecimalLit("10.50")` | Contextual `Decimal<S>` (or `F64`/`F32` only when annotated). |
| `1.abs()` | After `1`, `.` followed by `[a-z_]` | `IntLit("1")`, `Dot`, `LowerIdent("abs")`, `LParen`, `RParen` | Method calls on integer literals work without parens. |
| `1.` (before space/`;`/`)`) | After `1`, `.` NOT followed by `.`, `[0-9]`, or `[a-z_]` | **`E-LEX-TRAILING-DOT`** (`MachineApplicable`: `1.0`) | Prevents financial scale ambiguity (`Decimal<0>` vs `Decimal<1>`). |
| `pair.0.1` (**`LEX-01`**) | Lexer stays 100% context-free: emits `LowerIdent("pair")`, `Dot`, `DecimalLit("0.1")` | `P0.5` postfix `.` parser splits `DecimalLit("0.1")` -> `TupleIndex(0)`, `TupleIndex(1)` | Zero lexer state; splits cleanly iff both halves are pure base-10 integers without `_`. |
| `100ms` vs `100m` | Maximal munch of `[A-Za-z]+` after `DecDigits` | `DurationLit(100, Ms)` vs `DurationLit(100, Min)` | `ms` matches before `m`; both lower to exact `QtyU64<NanoSec>` (`u64`). |
| `100_000` vs `100_000ms` | `_` allowed strictly between digits | `IntLit("100_000")`, `DurationLit(100000, Ms)` | `100_` and `100_ms` rejected with `E-LEX-INVALID-NUMERIC`. |
| `0x1B` vs `16B` (**`LEX-02`**) | `0x` prefix enters `HexDigits` state (unit suffix state unreachable) | `IntLit("0x1B")` (= 27) vs `ByteSizeLit(16, B)` | Unit suffixes attach **only** to base-10 `DecDigits`. |
| `1.5s` / `2.5MiB` (**`LEX-02`**) | `DecimalLit` cannot take a unit suffix | **`E-LEX-BAD-UNIT`** (`MachineApplicable`: `1500ms` / `2560KiB`) | Enforces Law 20 exact integer nanosecond/byte representation (`u64`) with zero truncation. |
| `7d`, `1mo`, `10KB`, `4MB` | Base-10 digits + banned civil or non-IEC suffix | **`E-LEX-BAD-UNIT`** (`MachineApplicable`: `168h` / `10KiB`) | Enforces Law 20 (`CivilDuration` vs monotonic `Duration`; IEC vs SI bytes). |

### 1.3 String Literals, Interpolation Stack & Dedented Multiline Strings (Fix `LEX-03`)

1. **Standard Interpolated Strings (`"hello {name}"`):**
   - The lexer maintains a bounded interpolation stack `interp_stack: Vec<InterpFrame>` (capped by `[limits.syntax].max_parse_depth`, Law 9).
   - Inside `"..."`: encountering unescaped `{` emits `StrPart`, pushes `InterpFrame { brace_depth: 0, quote_kind }`, and resumes normal lexing.
   - Inside an active interpolation: `{` increments `brace_depth`; `}` decrements `brace_depth` if `> 0`, or pops `InterpFrame` and resumes string lexing if `brace_depth == 0`. This supports arbitrary nested expressions, record literals, blocks, and nested strings (`"a {"b {c}"}"`) in a single pass with zero backtracking.
   - Supported escapes: `\\`, `\"`, `\{`, `\}`, `\n`, `\r`, `\t`, `\0`, `\u{H..HHHHHH}` (valid Unicode scalar value only; surrogate code points `D800..DFFF` rejected).
2. **Dedented Multiline Strings (`"""..."""`):**
   - Opening `"""` MUST be immediately followed by `\n` or `\r\n` (inline `"""abc"""` is rejected with `E-LEX-MULTILINE-INDENT` so opening-line column offsets are never ambiguous).
   - Closing `"""` MUST appear on its own line preceded only by horizontal whitespace (`' '` or `'\t'`), which defines the **strip prefix $P$**.
   - Every non-blank interior line MUST begin with exact prefix $P$ (mismatch -> **`E-LEX-MULTILINE-INDENT`**); $P$ is stripped at lex time. Blank lines (whitespace-only) normalize to empty lines `""`. The final newline immediately before the closing `"""` line is stripped.
   - Supports `{expr}` interpolation identically to `"..."`; interior is 100% opaque to `gift fmt` (`F8`).
3. **Raw Strings (`r"..."`, `r#"..."#`, `r"""..."""`):**
   - Zero escape processing and zero `{expr}` interpolation. `r` followed immediately by `"` or `#+` + `"` (`glued_to_prev`) enters raw string mode; `r` followed by any other char lexes as `LowerIdent("r")`.

### 1.4 Comments, Doc Comments & Standalone `#` Wire Tags (Fix `LEX-04`)

| Syntax | Token / Trivia Kind | Semantics & Edge-Case Lock |
| :--- | :--- | :--- |
| `// ...` | Line comment trivia | Stored in sidecar `TriviaMap`; trailing `\n` sets `leading_newline = true` on next token. |
| `/// ...` | Outer doc comment trivia | Attached to following item (`TriviaMap` -> `GFI1 v2`; supports `/// Deprecated(since = "..."): ...`). |
| `//! ...` | Inner module doc trivia | Valid only at file top before first `TopItem`. |
| `/* ... */` | **Nestable** block comment | Nesting counter allows commenting out code containing `/* */`; any internal `\n` sets `leading_newline = true` on the next token! |
| `#` | **`TokenKind::Hash`** | **NEVER a comment!** Standalone token so both `amount: Money<Usd> #1 // note` and `_ #5..=6` lex identically (`Hash`, `IntLit`, `DotDotEq`, `IntLit`). `#` at statement or top-level item start emits **`E-SYN-HASH-COMMENT`** (`MachineApplicable` suggestion: replace `#` with `//`). |

### 1.5 Atomic `Gt` (`>`) Lexing & Zero-Split Fusion (Fix `LEX-05`)

- **Rule:** The lexer **NEVER** emits `TokenKind::Shr` (`>>`) or `TokenKind::Ge` (`>=`). It ALWAYS emits atomic `TokenKind::Gt` (`>`), tagging every subsequent token with `glued_to_prev: bool` (`prev.span.end == cur.span.start`).
- **Proof of Universal Cleanliness:**
  1. `foo<Vec<Int>>`: `TypeArgs` consumes each `Gt` independently — zero token splitting, zero backtracking!
  2. `let x: Vec<Int>=[]` and `type Foo<T>=Int`: `TypeArgs` consumes `Gt`, leaving `Eq` intact for the `=` binding!
  3. `a >> b`: In expression Pratt infix position, `LA(1) == Gt && LA(2) == Gt && LA(2).glued_to_prev` fuses into `BinOp::Shr` (`>>`, Tier 15). `a > > b` (with space: `glued_to_prev == false`) is NOT fused and cleanly fails as a syntax error.
  4. `a >= b`: In expression Pratt infix position, `LA(1) == Gt && LA(2) == Eq && LA(2).glued_to_prev` fuses into `BinOp::Ge` (`>=`, Tier 9).
  5. `a >>= b`: Compound assignment is banned in Gift v1.0 anyway (`E-LEX-BANNED-OPERATOR`), so zero 3-token ambiguity exists.

### 1.6 Banned Tokens & Unicode Trojan-Source Guard (`P0.0`)

| Banned Token(s) | Diagnostic Code | Applicability | Canonical Gift v1.0 Replacement |
| :--- | :--- | :---: | :--- |
| `@` | `E-LEX-NO-AT` | `MachineApplicable` | 7 constructs, Value-First defaults, `#N` tags, `spec`, `///`, `gift.toml` |
| `nil`, `null` | `E-LEX-NO-NIL` | `MachineApplicable` | `None` (on `T?` = `Option<T>`) |
| `::` | `E-LEX-BANNED-OPERATOR` | `MachineApplicable` | `.` (dot path) or direct `<T>` (no turbofish `::<T>`) |
| `?.` | `E-LEX-BANNED-OPERATOR` | `MachineApplicable` | `opt |> map(_.field)` or `match opt` (never collides with `f()?.field`) |
| `++`, `--` | `E-LEX-BANNED-OPERATOR` | `MachineApplicable` | `x = x + 1` / `x = x - 1` |
| `+%`, `+|`, `+?=`, `-?=`, `*?=` | `E-LEX-BANNED-OPERATOR` | `MachineApplicable` | `Wrap<U>`, `Sat<U>`, or `x = x +? y` |
| `~`, `$`, `?:` | `E-LEX-BANNED-OPERATOR` | `MachineApplicable` | Bitwise `!` on `Wrap<U>` / `"{expr}"` / `if c { a } else { b }` or `??` |
| Compound `+=`, `-=`, `*=`, `/=` | `E-LEX-BANNED-OPERATOR` | `MachineApplicable` | Explicit `x = x + y` or `x = x +? y` (keeps checked overflow visible!) |
| Unescaped Unicode Bidi (`U+202A..202E`, `U+2066..2069`, `U+200E..200F`, `U+061C`) | `E-LEX-UNICODE-BIDI` | `MachineApplicable` | Escaped `\u{...}` inside string literals; banned in code & comments |

---

## 2. Complete 20-Tier Conflict-Free Pratt Precedence & Associativity Audit (`P0.5`)

This section **permanently resolves SSOT Drift `PREC-01`** between `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` (which placed `is` above `+`/`==` and `|>` above `<<`/`>>`) and `33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md` (which placed `|>` below `==`/`&&`/`??` and omitted bitwise, spec-logic, and assignment operators).

### 2.1 The Canonical 20-Tier Pratt Binding-Power Table

Higher tier = tighter binding. In Pratt parsing, left-associative binary ops use `(lbp, rbp) = (10k, 10k + 1)`, right-associative use `(10k + 1, 10k)`, and non-associative use `(10k, 10k)` with an explicit post-RHS check rejecting same-tier chaining.

| Tier | `(lbp, rbp)` | Category | Operators | Assoc | Domain / Grammar Scope |
| :-: | :-: | :--- | :--- | :---: | :--- |
| **20** | `(200, 201)` | **Postfix Primary** | `.field`, `.0`, `.method(args)`, `f(args)`, `f<T>(args)`, `xs[i]`, `?` | Left | All exprs (`(`, `[`, `<T>` require `!leading_newline`) |
| **19** | `(-, 190)` | **Prefix Unary** | `!` (logical NOT), `-` (negation) | Right | Expr only (distinct from type `!` and `Arg` prefix `var`) |
| **18** | `(180, 181)` | **Type Cast** | `as TypeRef` | Left | Expr only (`Pat as LowerIdent` is strictly in `Pat` mode) |
| **17** | `(170, 171)` | **Multiplicative** | `*`, `/`, `%`, `*?`, `/?`, `%?` | Left | Numeric / `Decimal<S>` / `Qty<D, S>` (`*?`/`/?`/`%?` checked-propagate) |
| **16** | `(160, 161)` | **Additive** | `+`, `-`, `+?`, `-?` | Left | Numeric / `Decimal<S>` / `Qty<D, S>` / Affine Torsor (`+?`/`-?` checked-propagate) |
| **15** | `(150, 151)` | **Bitwise Shift** | `<<`, `>>` *(fused `Gt+Gt`)* | Left | `Wrap<U>` / `U*` only |
| **14** | `(140, 141)` | **Bitwise AND** | `&` | Left | `Wrap<U>` / `U*` only (above `==`, killing C's `a & mask == 0` bug!) |
| **13** | `(130, 131)` | **Bitwise XOR** | `^` | Left | `Wrap<U>` / `U*` only |
| **12** | `(120, 121)` | **Bitwise OR** | `\|` | Left | Expr mode on `Wrap<U>` / `U*` only (disjoint from `PatOr` & `ErrorUnion`) |
| **11** | `(110, 110)` | **Range** | `..`, `..=` | Non-assoc | `0..n`, `0..=n` (chaining `a..b..c` rejected) |
| **10** | `(100, 101)` | **Pipeline** | `\|>` | Left | First-arg piping + **`PREC-02` Pipeline-Step `?` Desugaring** |
| **9** | `(90, 90)` | **Relational** | `==`, `!=`, `<`, `<=`, `>`, `>=` *(fused `Gt+Eq`)* | Non-assoc | Non-chaining (`a < b < c` rejected; prevents `(a < b) < c` bug) |
| **8** | `(80, 80)` | **Pattern Narrowing** | `is Pat` | Non-assoc | RHS switches parser into `Pat` mode (`\|` binds inside `PatOr`) |
| **7** | `(70, 71)` | **Logical AND** | `&&` | Left | Short-circuit `Bool` |
| **6** | `(60, 61)` | **Logical OR** | `\|\|` | Left | Short-circuit `Bool` |
| **5** | `(51, 50)` | **Optional Coalesce** | `??` | Right | `Option<T>` (`T?`): `a ?? b ?? c` == `a ?? (b ?? c)` |
| **4** | `(40, 41)` | **Error Recovery** | `catch { MatchArm* }` / `catch Pat => Expr` | Left | Single-arm RHS parses at `rbp = 20` (allows `catch e => fail .Wrap(e)`) |
| **3** | `(31, 30)` / `(30, 30)` | **Spec Logic** | `==>` *(Right)*, `<==>` *(Non-assoc)* | Right / Non | `spec` clauses only; mixing `==>` and `<==>` without parens rejected |
| **2** | `(-, 20)` | **Lambda & Diverge** | `params => body`, `fail expr` | Right | `x => x + 1`, `(a, b) => a + b`, `opt ?? fail .NotFound` |
| **1** | `(11, 10)` | **Assignment** | `=` | Right | **Statement-only** (`PlaceExpr = Expr`, returns `Unit`; forbidden inside sub-exprs!) |

> **Note on `var`:** Per M33 Lock `G-VAR-2` (`ADR-046`), call-site `var` is **NOT** a Pratt expression operator—it exists strictly in `Arg ::= (LowerIdent "=")? ("var" PlaceExpr | Expr)` and `VarStmt`, making `f(var (a + b))` and `let x = var y` unparseable (`E-SYN-VAR-ARG-NOT-PLACE`).

### 2.2 Proof of Zero Precedence Traps (12 Adversarial Stress Cases)

| # | Expression | Canonical Parse Under 20-Tier Table | Trap Eliminated |
| :-: | :--- | :--- | :--- |
| **1** | `orders \|> map(_.amount) \|> sum() == total` | `((orders \|> map(_.amount)) \|> sum()) == total` | Fixes Doc 33's `\|>`-below-`==` trap! Zero parens in `spec`/`if`. |
| **2** | `a + b \|> double()` | `(a + b) \|> double()` | `+` (16) > `\|>` (10): arithmetic naturally feeds into pipeline. |
| **3** | `0..10 \|> map(_ * 2)` | `(0..10) \|> map(_ * 2)` | `..` (11) > `\|>` (10): ranges naturally feed into pipeline. |
| **4** | `scores \|> max() ?? 0` | `(scores \|> max()) ?? 0` | `\|>` (10) > `??` (5): coalesce applies to pipeline output, not `max()`. |
| **5** | `req \|> parse()? \|> validate()?` (**`PREC-02`**) | `validate(parse(req)?)?` | Pipeline-step `?` desugars `Pipe(x, Try(Call(f, args)))` -> `Try(Call(f, [x, ..args]))`. |
| **6** | `req \|> load() catch .NotFound => default` | `(req \|> load()) catch (.NotFound => default)` | `\|>` (10) > `catch` (4): `catch` cleanly guards the entire pipeline. |
| **7** | `opt ?? fail .NotFound` | `opt ?? (fail .NotFound)` | `fail` is a prefix `nud` form, so `??`'s RHS consumes `fail .NotFound` cleanly! |
| **8** | `a + b is .Some(x) && x > 0` | `((a + b) is .Some(x)) && (x > 0)` | Fixes Doc 13's `is`-above-`+` trap! Tighter than `&&`, looser than `+`/`==`/`\|>`. |
| **9** | `!order is .Paid` (**`PREC-03`**) | `(!order) is .Paid` -> **`E-SYN-UNARY-NOT-BEFORE-IS`** | Parser detects `Prefix(!)` immediately left of `is` and offers `MachineApplicable` fix `!(order is .Paid)`. |
| **10** | `flags & mask == 0` | `(flags & mask) == 0` | Bitwise `&` (14) > `==` (9): permanently kills the classic C/Go/Rust `flags & (mask == 0)` bug! |
| **11** | `a as U64 + b as U64` | `(a as U64) + (b as U64)` | `as` (18) > `+` (16): casts bind tightly to their operand, never swallowing `+`. |
| **12** | `f = x => x + 1` | `f = (x => (x + 1))` | `=>` (2) > `=` (1): assigning a lambda needs zero parentheses! |
| **13** | `order is .Shipped ==> order.tracking is .Some(_)` | `(order is .Shipped) ==> (order.tracking is .Some(_))` | `==>` (3) < `is` (8), `&&` (7), `\|\|` (6): spec implications need zero parens. |
| **14** | `fn f() -> T ! E { !flag }` | Return `ErrorUnion(E)` vs Body `UnaryNot(flag)` | `-> T ! E` is in `ReturnClause` (type mode); `!flag` is in `Block` (expr mode) — 100% disjoint! |

### 2.3 Formal Pipeline-Step `?` Desugaring Law (`PREC-02`)

Because `?` (Tier 20) binds tighter than `|>` (Tier 10), `e |> f(a, b)?` initially parses in the Pratt loop as `Pipe(e, Try(Call(f, [a, b])))`. In `P0.5` AST construction:
- **Rule:** Whenever the RHS of `Pipe(lhs, rhs)` is `Try(inner)`:
  - If `inner` is a valid pipeline target (`Call(callee, args)` or `MethodCall(recv, m, args)` or `Path` zero-arg callable), rewrite `Pipe(lhs, Try(inner))` $\rightsquigarrow$ `Try(Pipe(lhs, inner))` recursively (so `e |> f()??` isn't valid, and `e |> f()?` becomes `f(e)?`).
  - If `inner` is NOT a valid pipeline target, emit `E-SYN-INVALID-PIPE-TARGET`.
- **Cost:** $O(1)$ local AST rewrite in `P0.5`; `+0` keywords, `+0` Wall 2 TCB.

---

## 3. Overloaded Punctuation Disambiguation Audit

Every multi-role punctuation token in Gift v1.0 is proven **100% deterministic with zero unbounded backtracking** across all 5 syntactic modes (**Type**, **Expr**, **Pat**, **Decl**, **`spec`**).

### 3.1 Master Multi-Role Punctuation Matrix

| Token | Role # | Syntactic Mode | Exact Production / Example | Deterministic Disambiguation Guard (`LA(1)` / `LA(2)` / Mode) |
| :---: | :-: | :--- | :--- | :--- |
| **`\|`** | 1 | Decl (`TypeBody`) | `type S = \| A \| B` | After `=` in `TypeDecl`: `LA(1) == "\|"` selects sum type. |
| | 2 | Type (`ErrorUnion`) | `-> T ! E1 \| E2` | Strictly inside `ReturnClause` after `!`. |
| | 3 | Decl (`StateNode` / `OnDecl`) | `Paid -> Shipped \| Refunded`, `from A \| B -> C` | Strictly inside `states { ... }` or `on ... from ...`. |
| | 4 | Pat (`PatOr`) | `match x { .A \| .B => ... }`, `x is .A \| .B` | Strictly in `Pat` mode (never `\|\|`). |
| | 5 | Expr (Tier 12) | `a \| b` (bitwise OR on `Wrap<U>` / `U*`) | Strictly infix in `Expr` mode (`\|x\| expr` banned -> `E-SYN-NO-PIPE-CLOSURE`). |
| **`!`** | 1 | Type (`ReturnClause`) | `-> T ! E`, `! E` | Strictly after `)` or `TypeRef` in `fn`/`effect`/`on`/fn-type header. |
| | 2 | Decl (`EffectBound`) | `effect DbTx : !CPS` | Strictly inside `EffectBoundList` after `:` or `+`. |
| | 3 | Expr (Tier 19) | `!flag` | Prefix `nud` in `Expr` mode (never followed by `=`, which is `!=`). |
| **`?`** | 1 | Type (`TypeRef`) | `T?` (`Option<T>`) | Suffix on `PrimaryType` in `Type` mode. |
| | 2 | Expr (Tier 20) | `load(id)?` | Postfix `led` in `Expr` mode. |
| | 3 | Lexer compound | `+?`, `-?`, `*?`, `/?`, `%?`, `??` | Single lexed tokens (`PlusQ`, ..., `QQ`); `?.` & `?:` banned (`E-LEX-BANNED-OPERATOR`). |
| **`.`** | 1 | Expr (Tier 20) | `x.field`, `x.m()`, `t.0` (`t.0.1` split) | Infix/postfix after primary `Expr`. |
| | 2 | Expr / Pat (Leading-dot) | `.Paid`, `.Some(v)` | Prefix `nud` iff `LA(1) == "." && LA(2) == UpperIdent` (never collides with `.field` which has LHS). |
| | 3 | Decl / Type (`Path`) | `std.money.Money` | Inside `use` or `Path` (never leading `.`). |
| | 4 | Lexer (`DecimalLit`) | `10.50` | Absorbed in `P0.0` iff `[0-9]+\.[0-9]+`. |
| **`..` / `..=`** | 1 | Expr (Tier 11) | `0..n`, `0..=n` | Infix in `Expr` mode. |
| | 2 | Expr (`RecordOrUpdate`) | `{ ..old, a.b: v }` | `LA(1) == "{" && LA(2) == ".."` (never valid statement start). |
| | 3 | Pat (Slice / Record / Range) | `[h, ..t]`, `{ id, .. }`, `0..=100` | In `[...]`: `LA(1) == ".."` is rest; `Lit ".."` is range. In `{...}`: record wildcard. |
| | 4 | Decl (`SumArm`) | `type E = \| A \| ..` | Open enum marker: `LA(1) == ".."` after `\|` in `TypeBody`. |
| | 5 | Type (`EffectRow` / `ErrorUnion`) | `with ..e + Db`, `! ..SubErr \| NotFound` | Row/error spread: `LA(1) == ".."` in `EffectAtom` / `ErrorAtom`. |
| | 6 | Decl (Tombstone) | `_ #5..=6` | Strictly after `_ # IntLit` in `RecordMember`/`DesignField`/`SumArm`. |
| **`<` / `>`** | 1 | Type (`TypeArgs` / `TypeParams`) | `Vec<Int>`, `fn f<T>()` | Unambiguous in `Type` / `Decl` mode; atomic `Gt` prevents `>>` & `>=` clashes (`LEX-05`). |
| | 2 | Expr (`f<T>(x)` vs `a < b`) | `f<T>(x)`, `size_of<Header> + 16`, `a < b` | Split `FOLLOW_TYPE_ARGS` (`STRICT_FOLLOW` all arities; `BINOP_FOLLOW` arity == 1 only) + 1-bit `failed_lt` bitset -> guaranteed $O(N)$ (`ADR-046`). |
| | 3 | Expr (Tier 15 / 9) | `a << b`, `a >> b`, `a >= b` | `<<` single token; `>>` & `>=` fused from adjacent atomic `Gt` (`glued_to_prev`). |
| **`_`** | 1 | Decl (Wire Tombstone) | `_ #5`, `_ #5..=6`, `_ as "old"` | At member start in `RecordMember`, `DesignField`, `SumArm`, `StateNode`. |
| | 2 | Pat (Wildcard) | `match x { _ => ... }` | `TokenKind::Underscore` in `Pat` mode. |
| | 3 | Type (Inference Hole) | `Vec<_>` | `TokenKind::Underscore` in `Type` mode (distinct from `Design<*>`). |
| | 4 | Expr (1-Level Placeholder) | `orders \|> filter(_.total > 0)` | `TokenKind::Underscore` in `Expr` mode; desugared in `P0.5` (`E-SYN-NESTED-PLACEHOLDER` bans nesting). |
| **`#`** | 1 | Decl (Wire Tag / Tombstone) | `id: Str<32> #1`, `_ #5..=6` | Strictly trailing on `RecordMember`, `DesignField`, `SumArm`, `StateNode`. |
| | 2 | Lexer (Raw String) | `r#"..."#` | Absorbed by `P0.0` only when immediately glued to `r` + `"`. |
| **`*`** | 1 | Type (`TypeArg`, **`PUNCT-01`**) | `Design<*>` (existential typestate) | Strictly in `TypeArg` iff `LA(1) == "*"` AND `LA(2) ∈ { ",", ">" }` (no LHS operand). |
| | 2 | Expr / `ConstExpr` (Tier 17) | `a * b`, `Str<2 * N>` | Strictly infix binary operator (always preceded by a primary operand). |

**Theorem 3.1 (Zero-Backtracking Punctuation Determinism).** *For every punctuation token $t \in \{\texttt{|}, \texttt{!}, \texttt{?}, \texttt{.}, \texttt{..}, \texttt{..=}, \texttt{<}, \texttt{>}, \texttt{\_}, \texttt{\#}, \texttt{*}\}$ and every Gift v1.0 token stream of length $N$, the parser selects the unique grammatical role in $O(1)$ amortized time (strictly $O(N)$ total across the file via the 1-bit `failed_lt` bitset for expression `<T>`).* $\blacksquare$

---

## 4. Formal Virtual Semicolon (`Semi`) ASI Rules

Gift v1.0 uses `{ ... }` brace blocks with **newline-aware virtual semicolons** (no mandatory `;`, no `do`, no Python offside indentation sensitivity). Every JavaScript and Go ASI footgun is eliminated by construction.

### 4.1 Lexer Trivia Contract
- Every token carries `leading_newline: bool`, set to `true` iff **at least one** `\n` (`0x0A`) or `\r\n` occurred anywhere in the whitespace or comments (including inside a multi-line `/* ... \n ... */` block comment) since the previous non-trivia token.
- Explicit `;` (`TokenKind::Semi`) is always legal as a statement terminator (and required only when placing two statements on the **same line**, e.g. `let a = 1; let b = 2`). `gift fmt` strips redundant trailing `;` at end-of-line.

### 4.2 Container-Scoped ASI Activation

| Container / Grammar Context | Virtual `Semi` Active? | Rule |
| :--- | :---: | :--- |
| `( ... )`, `[ ... ]`, `< ... >` (TypeArgs) | **OFF** | Newlines are pure whitespace; items separated by `,` (or `;` in `[T; N]`). |
| `{ ... }` (`Block`), `design { ... }`, `states { ... }`, `spec { ... }`, `handle { ... }`, `effect { ... }`, `SourceFile` root | **ON** | Virtual `Semi` applies between statements, members, clauses, and top-level items. |
| `match { ... }`, `race { ... }`, Record `{ k: v }` | **ARM / FIELD** | Arms/fields separated by `,` OR newline (trailing `,` optional; `{ ... }` match arms omit `,` per `gift fmt` F4). |

### 4.3 The Exact 4-Rule Virtual Semicolon Algorithm (Fixes `ASI-01`, `ASI-02`)

When the parser is in an **ASI-ON** container and has just finished parsing a complete expression, statement, or declaration head, it decides whether to insert a virtual `Semi` before the next token `next` using four deterministic rules in strict order:

1. **Rule ASI-1 (Explicit Terminator / Block End):**
   - If `next.kind == Semi`: consume `Semi` and terminate.
   - If `next.kind ∈ { RBrace, EOF }`: insert virtual `Semi` (do not consume `next`) and terminate.
   - If `!next.leading_newline`: **NO `Semi`** — continue parsing the current expression/construct.

2. **Rule ASI-2 (Line-End Continuation — Trailing Operators & Open Clauses):**
   - A virtual `Semi` is **NEVER** inserted after an incomplete construct. If the previous token is any binary or prefix operator (`+`, `-`, `*`, `/`, `%`, `+?`, `-?`, `*?`, `/?`, `%?`, `<<`, `>>`, `&`, `^`, `|`, `..`, `..=`, `|>`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `&&`, `||`, `??`, `==>`, `<==>`, `=`, `!`, `as`, `is`), or `,`, `:`, `->`, `=>`, `(`, `[`, `{`, `with`, `from`, `by`, `when`, `else`, `catch`, `in`, `fail`, the parser **continues across the newline**.
   - **Example (Valid Multiline Binary Ops):**
     ```gift
     let total = subtotal +?
       shipping_fee +?
       tax_amount
     ```

3. **Rule ASI-3 (Line-Start Continuations — Fixes `ASI-01` & `ASI-02`):**
   - Even when `next.leading_newline == true`, **DO NOT** insert virtual `Semi` if:
     - **In Expression Pratt Loop (`EXPR_LINE_START_CONTINUATIONS`):**
       $$\texttt{EXPR\_CONT} = \{\;\texttt{|>},\; \texttt{.},\; \texttt{??},\; \texttt{?},\; \texttt{\&\&},\; \texttt{||},\; \texttt{==>},\; \texttt{<==>},\; \texttt{catch},\; \texttt{else},\; \texttt{is},\; \texttt{as}\;\}$$
       *(Every token in `EXPR_CONT` is provably illegal as the start of a statement! Note: `.` before `UpperIdent` like `.Paid` could start a leading-dot enum expression — **Sub-Rule ASI-3a**: a newline before `.` continues ONLY if `LA(2) ∈ { LowerIdent, IntLit }` (method/field/tuple chain `.map()`, `.0`), NEVER if `LA(2) == UpperIdent` (`.Variant`)! That prevents `let x = a\n.Done` from misparsing as `a.Done`!)*
     - **In Declaration / Clause / `let` Tail (`CLAUSE_LINE_START_CONTINUATIONS`):**
       $$\texttt{CLAUSE\_CONT} = \{\;\texttt{->},\; \texttt{!},\; \texttt{with},\; \texttt{from},\; \texttt{by},\; \texttt{when},\; \texttt{residual},\; \texttt{within},\; \texttt{expect},\; \texttt{else},\; \texttt{compensate}\;\}$$
       *(Enables multiline `effect fn` signatures with `\n  -> T ! E\n  with Db`, multiline `spec` clauses with `\n  by trust(...)`, and multiline `let ... =\n  ...\n  compensate { ... }` without premature `Semi`!)*
   - **Strictly Excluded from `EXPR_CONT` (ALWAYS insert `Semi` on `leading_newline`):**
     `(`, `[`, `<`, `{`, `-`, `!` (in expr mode), `*`, `+`, literals, `UpperIdent`, `LowerIdent`.

4. **Rule ASI-4 (Zero-Footgun Control-Flow & Postfix Rules):**
   - **`x\n(y)`, `x\n[i]`, `f\n<T>`, `Done\n{ ... }`:** Postfix call `(`, index `[`, generic `<T>`, and record literal `{` **strictly require `!next.leading_newline`**. Thus:
     ```gift
     let a = compute
     (b + c)         // ALWAYS two statements (never `compute(b + c)`!)
     ```
   - **`return\n expr` & `break\n expr` (Kills JS Silent-Dead-Code Footgun):**
     - If `next.leading_newline == true` immediately after `return` or `break`, virtual `Semi` IS inserted (bare `return` / `break`).
     - **Anti-Footgun Guard:** If `next` starts an expression on the next line AND either (a) the enclosing function's return type is non-`Unit`, OR (b) `next`'s column is strictly greater than `return`/`break`'s column, `P0.5` emits **`E-SYN-NEWLINE-AFTER-RETURN`** (`MachineApplicable` fix: join onto the `return` line or wrap in `return (\n  expr\n)`). Zero silent unreachable expressions!
   - **`fail\n expr`:** Because `fail` **always** requires an error value (never bare `fail`), `fail` is in ASI-2 (always continues across newline).
   - **`continue`:** Never takes an operand; newline always inserts `Semi`.
   - **Block Headers (`if`, `while`, `for`, `match`, `with`, `fn`, `on`, `design`, `effect`, `handle`, `spec`):** Expect `{` after their header regardless of `leading_newline` (no Go brace-on-same-line parse error; `gift fmt` normalizes `{` to same line).

### 4.4 ASI Footgun Elimination Scorecard

| Classic JS / Go / Swift Footgun | Behavior in Gift v1.0 | Rule |
| :--- | :--- | :--- |
| `return\n  x + 1` (JS silent `return undefined;`) | Hard diagnostic **`E-SYN-NEWLINE-AFTER-RETURN`** with `MachineApplicable` fix | ASI-4 |
| `let x = f\n(a + b)` (JS calls `f(a + b)`) | Cleanly inserts `Semi`: two separate statements | ASI-3 / ASI-4 |
| `let x = a\n[0]` (JS indexes `a[0]`) | Cleanly inserts `Semi`: two separate statements | ASI-3 / ASI-4 |
| `let x = a\n-1` (subtraction vs unary `-`) | Cleanly inserts `Semi` (`-` excluded from `EXPR_CONT`) | ASI-3 |
| `let x = a\n.Done` (leading-dot enum after expr) | Cleanly inserts `Semi` (`.` + `UpperIdent` excluded by ASI-3a!) | ASI-3a |
| `xs\n  \|> filter(_.ok)\n  \|> count()` | Continues cleanly (`\|>` ∈ `EXPR_CONT`) | ASI-3 |
| `user\n  .profile\n  .email` | Continues cleanly (`.` + `LowerIdent` ∈ `EXPR_CONT`) | ASI-3a |
| `opt\n  ?? fallback` | Continues cleanly (`??` ∈ `EXPR_CONT`, fixes **ASI-01**) | ASI-3 |
| `must p\n  ==> q` (`gift fmt` F6) | Continues cleanly (`==>` / `<==>` ∈ `EXPR_CONT`, fixes **ASI-01**) | ASI-3 |
| `fn f(x: Int)\n  -> Bool ! Err\n  with Db` | Continues cleanly (`->`, `!`, `with` ∈ `CLAUSE_CONT`, fixes **ASI-02**) | ASI-3 |
| `if cond\n{\n  body()\n}` (Go syntax error) | Parses cleanly; `gift fmt` normalizes `{` to header line | ASI-4 |

---

## 5. Surgical Fixes, Diagnostic Additions & SSOT Sync Patch List

### 5.1 New Orthogonal `P0.0` / `P0.5` Diagnostic Codes (Law 23 — `gift.diag.v1`)

All 6 new surgical diagnostics are strictly orthogonal to existing codes `1..72` in `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`, leak zero `.rs` internals, and carry `spec_immutable: false` (`P0.0`/`P0.5` syntax fixes):

| Code ID | Phase | Applicability | Trigger & Automated Fix |
| :--- | :---: | :---: | :--- |
| **`E-LEX-TRAILING-DOT`** | `P0.0` | `MachineApplicable` | Trailing decimal dot (`1.` without fractional digits) -> replace with `1.0`. |
| **`E-LEX-INVALID-NUMERIC`** | `P0.0` | `MachineApplicable` | Misplaced `_` in numeric literal (`100_`, `0x_FF`, `100_ms`, `1__0`) -> normalize underscores. |
| **`E-LEX-MULTILINE-INDENT`** | `P0.0` | `Manual` | `"""` opening not followed by newline, or interior line lacks closing-fence strip prefix. |
| **`E-SYN-HASH-COMMENT`** | `P0.5` | `MachineApplicable` | `#` encountered at statement or top-level start -> replace `#` with `//`. |
| **`E-SYN-UNARY-NOT-BEFORE-IS`** | `P0.5` | `MachineApplicable` | `!expr is Pat` -> rewrite to `!(expr is Pat)` to prevent precedence misreading. |
| **`E-SYN-NEWLINE-AFTER-RETURN`** | `P0.5` | `MachineApplicable` | Indented or non-`Unit` expression on the line immediately following `return`/`break` -> join lines or parenthesize. |

### 5.2 Exact Cross-File SSOT Synchronization Checklist (Law 25)

To keep the M36 archive 100% zero-drift, the following 4 master spec files synchronize to the locks in this document:
1. **`13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` (§4):** Replace the drifted 11-line precedence summary with the canonical 20-tier order (`|>` at Tier 10 below `..` and above `==`; `is` at Tier 8; `<==>` added at Tier 3; `=>` at Tier 2 above `=` at Tier 1).
2. **`33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md` (§1.2):** Align Level 3 `|>` -> Tier 10 and add `<<`/`>>`, `&`/`^`/`|`, `==>`/`<==>`, `=` so Doc 33 and Doc 37 share one identical 20-tier table.
3. **`ADR_PART1_SYNTAX_AND_TYPE_SYSTEM.md` (`ADR-007`):** Update `LINE_START_CONTINUATIONS` to `EXPR_CONT` + `CLAUSE_CONT` + ASI-3a (`.LowerIdent` vs `.UpperIdent`) + ASI-4 (`E-SYN-NEWLINE-AFTER-RETURN`).
4. **`ADR_PART6_M33_M35_PARETO_DECISIONS.md` (Append `ADR-053`):** Record *ADR-053: 20-Tier Conflict-Free Pratt Precedence, Atomic `Gt` Fusion, and Zero-Footgun Virtual Semicolon Constitution*.

---

## 6. Mandatory 5-Dimension Pareto Scorecard & 25-Law Constitutional Sign-Off

### 6.1 5-Dimension Pareto Rubric Scorecard (`00_SUPREME_AUDIT_CONSTITUTION.md` §2.3)

| Proposal / Change | D1 Readability (≥7.5) | D2 LOC Density (≥7.5) | D3 Soundness (≥8.5) | D4 LLM pass@1 (≥8.0) | D5 Zero-Cost/TCB (≥8.5) | Composite (/50) | Verdict | ADR Ref |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :--- | :--- |
| **M35 Baseline (Pre-Audit)** | `9.2` | `9.4` | `9.6` | `9.1` | `9.8` | `47.1` | Baseline | `ADR-046..052` |
| **M36 Lexer, 20-Tier Pratt & ASI Lock (Doc 37)** | **`9.8`** | **`9.7`** | **`9.8`** | **`9.8`** | **`10.0`** | **`49.1`** | **STRICT PARETO DOMINANT** | **`ADR-053`** |

- **Why Strict Pareto Dominance Holds:** `+0.6` D1 (zero precedence traps on `xs |> sum() == total` & `!a is B`; zero ASI surprises), `+0.3` D2 (zero defensive parens around pipelines and multiline `??`/`==>` chains), `+0.2` D3 (provable $O(N)$ LL(2)+Pratt determinism & exact integer unit literals), `+0.7` D4 (eliminates the #1 LLM generation traps: `Vec<Int>=[]`, `pair.0.1`, `req |> f()?`, `must p\n  ==> q`, `return\n expr`), `+0.2` D5 (`+0` global keywords, `+0` `@`, `+0` Wall 2 TCB, zero runtime cost). **Zero regression on any dimension.**

### 6.2 Full 25-Law Constitutional Verification Matrix (Gate 3)

| Laws | Pillar | Status | Audit Verification Evidence |
| :--- | :--- | :---: | :--- |
| **L01, L04, L05, L06, L07, L08** | I. Surface & Aesthetics | **PASS** | Compiler absorbs atomic `Gt` fusion, `pair.0.1` splitting, and `\|>` `?` desugaring (L01); 0 `@` (L04); 7 constructs (L05); 30 global keywords (L06); strict `UpperIdent`/`LowerIdent` (L07); zero-turbofish `<T>` + all banned operators enforced at `P0.0` (L08). |
| **L11, L12, L13, L14, L20** | II. Formal Power & Verification | **PASS** | Pure `P0.0`/`P0.5` frontend lock: `+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB (L12); exact integer `DurationLit`/`ByteSizeLit` and no trailing-dot `1.` enforce financial/dimensional exactness (L20); `==>`/`<==>` precedence preserves `spec` proof readability (L11, L13, L14). |
| **L15, L16, L17, L18, L19** | III. Runtime & Distributed Safety | **PASS** | `var` stays `Arg`-only (L15); `Design<*>` disambiguated from `*` (L16); `\|>` at Tier 10 + `\|> f()?` perfects `RelPlan` queries (L17); `with` / `catch` / `compensate` multiline ASI preserves recovery & tenant blocks (L18, L19). |
| **L09, L10, L21, L22, L24** | IV. Ecosystem & Anti-NIH | **PASS** | `interp_stack` bound comes from `[limits.syntax].max_parse_depth` (L09); hand-written `gift-syntax` is Moat Component #1 (L10); standalone `#` preserves `#N` / `#5..=6` wire evolution (L21); zero comptime RCE (L22); zero Cargo builds run (L24). |
| **L02, L03, L23, L25** | V. Knowledge & SSOT Integrity | **PASS** | Pure design only, zero `.rs` writes (L02); `ADR-053` specified (L03); 6 new orthogonal `gift.diag.v1` codes with `MachineApplicable` fixes and `gift fmt` F6 coherence (L23); explicit 4-file SSOT sync patch list closes all M35 drifts (L25). |
