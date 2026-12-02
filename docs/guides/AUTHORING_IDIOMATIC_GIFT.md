> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/guides/AUTHORING_IDIOMATIC_GIFT.md)

# Writing Idiomatic Clean Spec v1.0 Gift (`v0.2.0`)

> **Distilled Active Guide** — Complete authoring handbook reconciled against [`spec/01`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md)–[`03`](../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md), [`crates/gift-syntax/src/{token,asi}.rs`](../../crates/gift-syntax/src/asi.rs), and [`examples/v1_showcase/`](../../examples/README.md). For cross-language migration (`Rust`/`Go`/`TS`/`Python` -> Gift), see [`POLYGLOT_MIGRATION.md`](POLYGLOT_MIGRATION.md); why these surface choices eliminate $\Omega(N)$ entropy lives in [`LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`](../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md).

## 1. Frozen 21-Keyword Vocabulary & Three-Law Line Continuation

Gift freezes **21 keywords** (`17` global + `2` contextual + `2` loop-only) so parsing stays deterministic LL(1) ($k = 1$) with zero semantic overloading (`crates/gift-syntax/src/token.rs::ALL_KEYWORDS_21`):

| Keyword Tier | Exact Vocabulary | Scope & Lexer Rule |
| :--- | :--- | :--- |
| **Global (`17`)** | `type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`, `within` | Reserved everywhere (`within` is global so `within (budget) { ... }` remains $k = 1$ LL(1)). |
| **Contextual (`2`)** | `in`, `by` | Recognized as keywords only in `for Pat in Expr` and `by Path(...)` clauses; usable as `LowerIdent` elsewhere. |
| **Loop-Only (`2`)** | `break`, `continue` | Legal only inside an enclosing `for` body (`E-SYN-LOOP-CTRL-OUTSIDE` outside loops or across `fn`/closure boundaries). |

### Three-Law Deterministic Line Continuation (`AsiMachine`)

Explicit semicolons are banned (`E-LEX-NO-SEMI`); statement boundaries are inserted deterministically by `crates/gift-syntax/src/asi.rs` (`DEFAULT_MAX_NESTING_DEPTH = 256`, `E-SYN-MAX-NESTING-DEPTH`):

1. **Inside `()` or `[]`**: newlines never terminate statements (re-enabled inside nested `{}`).
2. **Line-leading continuation tokens**: starting the next line with `.`, `|>`, `??`, `else`, `by`, `->`, `||`, `&&`, `==>`, or `<==>` suppresses the virtual semicolon at the end of the previous line.
3. **Header brace attachment**: keep `{` on the same line as `fn`, `type`, `port`, `when`, `else`, `match`, `for`, or `within` headers so expressions and blocks never collide.

### Identifier Namespaces & Lexical Prohibitions

- **`UpperIdent` (`TypeNS`)**: Nominal `type` declarations, sum constructors, `port`, `unit`, and type parameters (`Ledger`, `MacTag`, `Outcome4`, `I64`).
- **`LowerIdent` (`ValueNS ⊎ ModNS`)**: Functions, `bind` locals, fields, parameters, and module names (`transfer`, `from_bal`). Leading `_` (`fn _helper`, `type _Internal`) marks a declaration module-private (`private(_)`); double underscore `__*` is rejected lexically (`E-LEX-DOUBLE-UNDERSCORE`), and module/value collisions in the same scope trigger `E-RES-MOD-VAL-COLLISION`.
- **Forbidden Surface Tokens**: `@` (`E-LEX-NO-AT`), `;` (`E-LEX-NO-SEMI`), `/* ... */` (`E-LEX-NO-BLOCK-COMMENT`; use `//`, `///`, `//!`), `?.` (`E-LEX-NO-OPT-CHAIN`; use `?`, `??`, or `match`), `bind a.*` (`E-SYN-WILDCARD-IMPORT`), `unsafe` (`E-SYN-NO-UNSAFE`), text macros (`E-SYN-NO-MACRO`), chained comparisons `a < b < c` (`a < b && b < c`), chained assignments `a = b = c` (`E-SYN-CHAIN-ASSIGN`), and literal Unicode Bidi controls (`E-LEX-BIDI`).

---

## 2. Three-Zone Placement Rules (`Zone A <: Zone B <: Zone C`)

Keep dependencies unidirectional (`Zone C -> Zone B -> Zone A`, see [`compiler/README.md`](../../compiler/README.md) and [`ARCHITECTURE.md`](../../ARCHITECTURE.md)):

- **Zone A (`core_m0` pure total kernels)**: Use pure arithmetic (`I64`, `Decimal<S>`, SI `unit`), `always`/`keep`/`never` invariants, and branchless `^`/`|` for `@ct` secrets. Never invoke `port`, ambient host I/O, raw IEEE-754 floats, or heap/FFI (`E-ZONE-BOUNDARY`, `E-ZONE-CAPTURE-VIOLATION`).
- **Zone B (`dist_m2` managed workflows)**: Use `Outcome4` orchestration (`1=Ok`, `2=Fail`, `3=Cancel`, `4=Halt`), linear `BufLease` pipelines, explicit effect rows `by Eff`, `within` deadlines, and `check ... else ...` early returns. Never read ambient wall clocks (`E-TIME-WALL-IN-DEADLINE`), auto-retry on `Cancel`/`Halt`, or use `ptr2int`.
- **Zone C (`app_host` host boundary)**: Isolate `port` interfaces, `Untrusted<T>` ingress validation, `Secret<T>` sanitization, and host-only `PtrInt`. Never export `Secret<T>` or zero-sized linear types across `GFABI1` (`E-ABI-SECRET-EXPORT`, `E-ABI-LINEAR-ZST-FORBIDDEN`).

---

## 3. Canonical Idioms & Copy-Paste Patterns

### Pattern 1: Headroom-First Conservation (`01_payment_ledger.gift`)

Establish arithmetic headroom before subtracting or adding, declare domain invariants with `always` / `never`, and verify post-state conservation with `keep`:

```gift
type Ledger {
  #1 from_bal: I64
  #2 to_bal: I64
  #3 total: I64
}

fn transfer(ledger: Ledger, amount: I64) -> Ledger {
  always positive_amount: amount >= 0
  always sufficient_funds: ledger.from_bal >= amount
  never negative_source: ledger.from_bal - amount < 0
  bind next = Ledger {
    from_bal: ledger.from_bal - amount,
    to_bal: ledger.to_bal + amount,
    total: ledger.total
  }
  keep conservation_of_money: next.from_bal + next.to_bal == next.total
  next
}
```

### Pattern 2: Flat Guard Early Exit & Wire Schema Evolution

Prefer flat `check <cond> else <err>` guards over nested `when` pyramids, keep inline `|` sum variants on the `=` line (`|` is not a line-leading ASI continuation token), and retire removed `#N` record fields with `#k: _` tombstones rather than renumbering existing wire tags:

```gift
type TransferErr = | NonPositiveAmount | InsufficientFunds

type LedgerV2 {
  #1 from_bal: I64
  #2: _
  #3 total: I64
  #4 memo_tag: I64
}
```

### Pattern 3: Constant-Time Secret Accumulation (`04_ct_mac.gift`)

Never branch (`when`), index memory, or divide on `Secret<T>` values; fold differences with constant-time XOR/OR masks (`E-OBS-SECRET-LEAK`, `E-CT-INDIRECT-CALL`):

```gift
fn ct_verify_words(a: I64, b: I64) -> I64 {
  bind diff = a ^ b
  bind folded = (diff | (0 - diff)) >> 63
  1 + folded
}
```

### Pattern 4: Explicit Undecidable Holes (`decide("reason")`)

When domain arithmetic exceeds decidable interval/linear bounds (`HB-01`), record `decide("explicit domain rationale")` rather than weakening invariants silently. `decide(...)` monotonically downgrades caller evidence via $\sqcap$ to `Trust` so proof laundering is impossible ([verification matrix](../concepts/VERIFICATION_AND_PROOF_MATRIX.md)).

---

## 4. Formatting, Lint & Verification Edit Loop

When authoring a bounded state transition, account for the safety of the guard's own arithmetic, check that refusal leaves the prior committed state intact, and test the exact boundary plus both adjacent inputs (`[lo - 1, lo, hi, hi + 1]`). Independent certificate acceptance follows the [trust boundary](../../TRUST_BOUNDARY.md).

Run this deterministic loop after every edit until clean:

```sh
giftc fmt <file.gift> --write
giftc fix <file.gift> --write
giftc lint <file.gift>
giftc check <file.gift>
```

Check full grammar rules in [Clean Spec §01](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) and diagnostic repair patterns in [TESTING_AND_DIAGNOSTICS.md](TESTING_AND_DIAGNOSTICS.md).
