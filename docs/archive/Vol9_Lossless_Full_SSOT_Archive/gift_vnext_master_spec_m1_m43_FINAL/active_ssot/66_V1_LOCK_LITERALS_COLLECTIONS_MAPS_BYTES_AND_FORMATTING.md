# 66. Gift v1.0 Irreversible Lock A3: Collection, Map, Set & Byte Literals and Compile-Time String Formatting

> **Document ID:** `66_V1_LOCK_LITERALS_COLLECTIONS_MAPS_BYTES_AND_FORMATTING.md`  
> **Milestone:** Milestone 39 — Pure Design Only (Zero Rust Implementation, Law 2)  
> **Problem Solved:** **v1.0 Irreversible Problem A3** — Collection/Map/Set/Byte Literals & Zero-Alloc Compile-Time String Formatting Ergonomics  
> **Constitutional Authority:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`), `APPENDIX_A_FROZEN_EBNF.ebnf` (M36 SSOT), `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md`, `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md`, `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md`, and `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md`  
> **Budget Impact:** **`+0` global keywords** (frozen at 30, Law 6) · **`+0` `@` tokens** (Law 4) · **`+0` top-level constructs** (frozen at 7, Law 5) · **`+0` frozen stdlib modules** (frozen at 30) · **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB** (Law 12) · **Zero `.rs` implementation** (Law 2)

---

## Executive Summary

Gift v1.0 already locks a minimal, LL(2)-clean surface for records (`{ field: val }`), blocks (`{ stmt }`), arrays/lists (`[a, b]`), and basic string interpolation (`"hello {name}"`). However, three high-frequency Day-1 ergonomic gaps remained open before v1.0 syntax freeze — each **irreversible** once external codebases adopt Gift:

1. **Map & Set Literals (`{}` Collision Trap):** Overloading `{ "a": 1 }` collides directly with `Block`, `AnonRecord`, and `RecordUpdate` in `BraceExpr`, breaks variable keys (`{ k: v }`), and creates empty-brace `{}` ambiguity. Conversely, forcing `Map.from([("a", 1), ("b", 2)])` inflicts severe tuple boilerplate on HTTP headers, JSON/CBOR payloads, config tables, and DST fixtures.
2. **Byte Slices & Binary Fixtures (Unfinished `BytesLit` DFA):** `APPENDIX_A` declares `BytesLit`, but `37_` never locked the lexer DFA or typing rules for ASCII byte strings (`b"GSP2"`), raw byte strings (`br#"..."#`), byte chars (`b'\n'`), or arbitrary-length hex byte fixtures (`x"DE AD BE EF"`), while integer hex literals (`0xDEADBEEF`) cannot silently become byte slices due to endianness ambiguity.
3. **Rich & Zero-Alloc Interpolation Formatting:** `37_` §1.3 locked `interp_stack` for bare `{expr}` but omitted compile-time format specifiers (`{amount:.2}`, `{count:08x}`, `{hash:x}`), Zone A zero-alloc `Str<N>` / `TextBuf<N>` static length upper-bounding, Law 20 `Decimal<S>` / `Money<C>` silent-rounding protection, and explicit static Mode 3 IFC rejection of `Secret<T>` / `SealedPii<T, Subject, Purpose>` (`E-IFC-SECRET-LEAK`).

### M39-A3 Irreversible Lock Summary

| Sub-Lock | Canonical v1.0 Surface | Target Types (Bidirectional `P1.0`) | Grammar / Lexer Guarantee | Wall 2 TCB |
| :--- | :--- | :--- | :--- | :---: |
| **A3.1 Map, List, Repeat & Set Literals** | `["a": 1, "b": 2]`, `[:]`, `[1, 2, 3]`, `[0; 64]`, `[]`; `Set`: `["a", "b"]` (typed) / `Set.of(["a", "b"])` | `Map<K, V>`, `BoundedMap<K, V, N>`, `[T; N]`, `BoundedVec<T, N>`, `Vec<T>`, `Set<T>`, `BoundedSet<T, N>` | **Proven LL(1) after `"["` / LL(2) from `PrimaryExpr` & `PrimaryNoRec`**; 0 collision with `{}` | `+0` LOC |
| **A3.2 Byte & Hex-Byte Literals** | `b"GSP2"`, `b"\xDE\xAD"`, `br"..."`, `br#"..."#`, `b'A'`, `x"DE AD BE EF"` | `[U8; N]` (default), `BoundedBytes<N>`, `Bytes` (`.rodata` zero-copy), `U8` (`b'A'`) | Single-pass `P0.0` DFA; 0 clash with `LowerIdent("b"\|"br"\|"x")`; `0x...` stays `IntLit` | `+0` LOC |
| **A3.3 Compile-Time String Formatting** | `"{val}"`, `"{amount:.2}"`, `"{count:08x}"`, `"{hash:x}"`, `"{m:#}"` | `Str<N>` (Zone A total zero-alloc via `QF_LIA`), `Text` (Zone B single-alloc) | Depth-tracked `interp_stack` (`brace`, `paren`, `bracket`); 100% `P1.0` checked; `E-IFC-SECRET-LEAK` | `+0` LOC |

---

## 1. The Day-1 Usability Trap (Problem Statement & Failure Modes)

### 1.1 Why `{ "k": v }` Is Permanently Unviable in Gift v1.0

In `APPENDIX_A_FROZEN_EBNF.ebnf` (L299–L301), `{ ... }` is already saturated by three mutually LL(2)-disjoint expression forms inside `BraceExpr`:

```ebnf
BraceExpr ::= "{" ".." ExprNoRec ( "," UpdateField )* ","? "}"   (* RecordUpdate: LA(2) == ".." *)
            | "{" RecordFieldList "}"                            (* AnonRecord:   LA(2) == LowerIdent, LA(3) ∈ {":", ","} *)
            | Block                                              (* Block:        all other forms, incl. "{}" -> Unit *)
```

Attempting to add `{ k: v }` as a fourth `BraceExpr` production creates **four unresolvable collisions**:

1. **Variable-Key vs. Record-Field Ambiguity:** Given `let host = "x-host"`, the expression `{ host: "api.gift.dev" }` is syntactically identical to an anonymous record literal with field name `host`. Resolving this requires JavaScript's `{ [host]: "api.gift.dev" }` sigil tax — a severe readability regression.
2. **Empty-Brace Trilemma:** `{}` already evaluates to `Unit` (`Block` with 0 statements and no tail expression). Overloading `{}` as an empty `Map` or empty `Set` breaks `fn noop() {}`, `if cond {}`, and `match x { _ => {} }`.
3. **Header-Safe `ExprNoRec` Violation:** Control-flow headers (`if`, `while`, `for`, `match`, `when`) rely on `ExprNoRec` never starting or ending an unparenthesized `{ ... }` tail so `{` unambiguously opens the control-flow `Block`. Adding `{ k: v }` maps would force ugly parentheses in `if headers == ({ "a": "1" }) { ... }`.
4. **Set vs. Block Ambiguity:** `{ a, b }` cannot distinguish a 2-element `Set` from a malformed `Block`, and `{ a }` is indistinguishable from a 1-expression `Block` returning `a`.

### 1.2 Why `Map.from([("a", 1)])` Fails the Day-1 Ergonomics Bar

Requiring constructor-plus-tuple lists (`Map.from([("content-type", "application/cbor"), ("x-tenant", tid)])`) for every map literal:
- Adds **4 extra punctuation tokens per entry** (`(`, `,`, `)` plus outer `Map.from(...)`), inflating deeply nested JSON/CBOR/config fixtures by 35–50% visual noise.
- Forces `P1.0` to allocate or elide intermediate `[(K, V); N]` tuple arrays before constructing `BoundedMap<K, V, N>` or `Map<K, V>`.
- Fails to give `gift fmt` a dedicated, scannable key-value AST node.

### 1.3 Why Binary Fixtures & Interpolation Need First-Class Compile-Time Locks

- **Binary Protocol & Crypto Ergonomics:** Gift's core domains (wire codecs `GSP2`/`GFC1`/`GFI1`/`GFENV1`, CBOR payloads, Ed25519/SHA-256 test vectors, embedded Zone A frames) constantly express fixed-length byte sequences. Writing `[0x47, 0x53, 0x50, 0x32]` for `b"GSP2"` or `[0xDE, 0xAD, 0xBE, 0xEF]` for `x"DE AD BE EF"` is error-prone and opaque in code review. Meanwhile, `0xDEADBEEF` is an integer literal whose byte representation depends on endianness (`to_be_bytes` vs `to_le_bytes`) and must never silently coerce to `[U8; 4]`.
- **Financial & Security Formatting Safety:** Without compile-time `FormatSpec` checking and IFC integration, teams fall back to ad-hoc string concatenation (`str_concat`), runtime format-string panics, silent floating/decimal rounding of `Money<Usd>`, or accidental leakage of `Secret<T>` / `SealedPii<T, Subject, Purpose>` into logs and error messages.

---

## 2. Lock A3.1: Zero-Collision Collection, Map, Repeat-Array & Set Literals

### 2.1 Comparative Pareto Matrix (ADR-083 Rationale)

| Candidate Syntax | Example | Empty Form | `{}` / `Block` Collision | Variable Key `{ k: v }` Safe? | `ExprNoRec` Header Safe? | LL(2) Conflict-Free? | Verdict |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| **A. Constructor + Tuples** | `Map.from([("a", 1), ("b", 2)])` | `Map.empty()` | None | Yes | Yes | Yes | **REJECTED** (high boilerplate; kept as `std.coll` API) |
| **B. Brace Map** | `{"a": 1, "b": 2}` | `{}` or `{:}` | **FATAL** (`RecordLit`, `Block`) | **NO** (clashes with `RecordFieldInit`) | **NO** (eats `Block`) | **NO** | **REJECTED** |
| **C. Sigil Map (`#{}` / `%{}`)** | `%{"a": 1, "b": 2}` | `%{}` | None | Yes | Yes | Yes | **REJECTED** (`%` is modulo; `#` is wire tag; sigil noise) |
| **D. Swift-Style Bracket Map (LOCKED)** | `["a": 1, "b": 2]` | `[:]` | **ZERO** | **YES** (`[k: v]`) | **YES** (`if m == ["a": 1] {}`) | **YES (LL(1) after `[`)** | **LOCKED (Pareto-Optimal)** |

### 2.2 Formal Grammar (`BracketExpr`) & Complete LL(2) Conflict-Freedom Proof

Replace `"[" ExprList? "]"` in **both** `PrimaryExpr` (L284) and `PrimaryNoRec` (L351) of `APPENDIX_A_FROZEN_EBNF.ebnf` with `BracketExpr`:

```ebnf
BracketExpr     ::= "[" BracketBody? "]"
BracketBody     ::= ":"                                     (* EmptyMapLit:    [:]              *)
                  | Expr BracketTail?
BracketTail     ::= ":" Expr ( "," Expr ":" Expr )* ","?    (* MapLit:         [k: v, k2: v2]   *)
                  | ";" ConstExpr                           (* RepeatArrayLit: [0; 64]          *)
                  | "," ( Expr ( "," Expr )* ","? )?        (* SeqLit:         [e1, e2, ...]    *)
```

#### Theorem 1 (LL(1) Disjointness Inside `BracketExpr` / LL(2) Disjointness From `PrimaryExpr`)

**Claim:** `BracketExpr`, `BracketBody`, and `BracketTail` introduce **zero LL(2) conflicts**, **zero backtracking**, and **zero ambiguity** with `PostfixOp` (`arr[i]`), `RecordLit` (`{ k: v }`), `LambdaExpr` (`x => expr`), `NamedArg` (`f(x: 1)`), or `ExprNoRec`.

**Proof:**

1. **Invariant — `:` and `;` Never Occur Unenclosed in `Expr`:**
   By inspection of all 11 Pratt tiers in `APPENDIX_A_FROZEN_EBNF.ebnf` (L217–L308):
   - `TokenKind::Colon` (`:`) appears in expressions **strictly inside balanced delimiters**:
     - `LambdaParam ::= LowerIdent (":" TypeRef)?` — enclosed in `(...)` (L220–L222).
     - `Arg ::= (LowerIdent ":")? ...` — enclosed in `(...)` (L265, L271).
     - `NamedArg ::= LowerIdent ":" Expr` — enclosed in `(...)` (L273–L275).
     - `RecordFieldInit` / `UpdateField` — enclosed in `{...}` (L296–L304).
     - Gift has **no** C-style ternary `c ? a : b` and **no** postfix type ascription `e : T` (casts use `as TypeRef`).
   - `TokenKind::Semi` (`;`) is a statement terminator (`Block`) and never appears as an operator in `Expr` (except enclosed inside a nested `Block` `{ ... }`).
   - `TokenKind::RBracket` (`]`) and `TokenKind::Comma` (` , `) never occur unenclosed inside `Expr`.
   - Therefore:
     $$\{ \text{`:`},\; \text{`;`},\; \text{`,`},\; \text{`]`}\} \cap \text{INFIX\_OR\_POSTFIX}(\text{Expr}) = \emptyset$$
     $$\{ \text{`:`},\; \text{`;`},\; \text{`,`},\; \text{`]`}\} \cap \text{FIRST}(\text{Expr}) = \emptyset$$

2. **Pairwise Disjointness at `BracketBody?` (after consuming `"["`):**
   - Branch 1 (`EmptySeqLit`, `BracketBody?` omitted): $\text{FOLLOW}(\text{BracketBody}) = \{ \text{`]`}\}$.
   - Branch 2 (`EmptyMapLit`, `":"`): $\text{FIRST}(\text{`:`}) = \{ \text{`:`}\}$.
   - Branch 3 (`Expr BracketTail?`): $\text{FIRST}(\text{Expr})$.
   - Since $\text{`:`} \notin \text{FIRST}(\text{Expr})$ and $\text{`]`} \notin \text{FIRST}(\text{Expr})$, all three branches are **pairwise disjoint on 1 token of lookahead after `"["`** (i.e., LL(2) from `PrimaryExpr` / `PrimaryNoRec`):
     $$\{ \text{`]`} \} \cap \{ \text{`:`} \} = \emptyset, \quad \{ \text{`]`} \} \cap \text{FIRST}(\text{Expr}) = \emptyset, \quad \{ \text{`:`} \} \cap \text{FIRST}(\text{Expr}) = \emptyset$$

3. **Pairwise Disjointness at `BracketTail?` (after parsing the first `Expr`):**
   - Branch 1 (`MapLit`): $\text{FIRST}(\text{`:`}) = \{ \text{`:`} \}$.
   - Branch 2 (`RepeatArrayLit`): $\text{FIRST}(\text{`;`}) = \{ \text{`;`} \}$.
   - Branch 3 (`SeqLit` with $\ge 2$ items or trailing comma): $\text{FIRST}(\text{`,`}) = \{ \text{`,`} \}$.
   - Branch 4 (1-element `SeqLit`, `BracketTail?` omitted): $\text{FOLLOW}(\text{BracketTail}) = \{ \text{`]`} \}$.
   - All four lookahead sets are singletons and strictly disjoint:
     $$\{ \text{`:`} \} \cap \{ \text{`;`} \} \cap \{ \text{`,`} \} \cap \{ \text{`]`} \} = \emptyset$$

4. **Zero Conflict With `PostfixOp` Indexing (`arr[i]`):**
   - `PrimaryExpr` parses `[...]` only in prefix/atom position; `PostfixOp ::= "[" Expr "]"` parses `[...]` only immediately following a `PrimaryExpr` with no intervening operator or `VIRTUAL_SEMI` (per `37_` §4 ASI rules, `[` on a new line after a complete statement does not attach as `PostfixOp` unless glued/same-line).
   - Indexing `m["a"]` parses `m` (`PrimaryExpr`) + `["a"]` (`PostfixOp`); a map literal inside an index `f(["a": 1])` or `matrix[i]` never conflicts.

5. **Zero Conflict With `ExprNoRec` (Header Safety):**
   - Every `BracketExpr` is delimited by `[` and `]`. Even if an element inside `[...]` contains a record literal (`["cfg": Config { retries: 3 }]`), the outer `]` terminates `BracketExpr` before the control-flow `{` block opens:
     ```gift
     if headers == ["x-env": "prod", "x-tier": "gold"] {
       route_priority(req)
     }
     for (k, v) in ["usd": 2, "jpy": 0] {
       register_scale(k, v)
     }
     ```

6. **Zero Conflict With `LambdaExpr` Inside Brackets:**
   - `[x => x + 1, y => y * 2]` parses `x => x + 1` as `Expr`, sees `,`, selects `SeqLit`.
   - `["inc": x => x + 1, "dec": x => x - 1]` parses `"inc"` as `Expr`, sees `:`, selects `MapLit`, then parses `x => x + 1` as the value `Expr`. $\blacksquare$

### 2.3 Bidirectional Type Synthesis & Checking (`P1.0`) — Zone A & Zone B Unification

All bracket literals participate in Gift's bidirectional type checker (`39_` / `56_`) so the **exact same clean syntax** works across Zone A (`#![no_std]`, zero-alloc, stack-bounded) and Zone B (`CowArc` heap collections):

| Literal Form | Expected Type (Checking Mode $\Gamma \vdash e \Leftarrow \tau$) | Unconstrained Synthesis Mode ($\Gamma \vdash e \Rightarrow \tau$) | Compile-Time Invariants (`P1.0`) |
| :--- | :--- | :--- | :--- |
| `[]` | `[T; 0]`, `BoundedVec<T, N>`, `Vec<T>`, `Set<T>`, `BoundedSet<T, N>` | Requires expected type or later unification (`E-TYP-AMBIGUOUS-EMPTY-LIT` if unresolved) | Zero alloc in Zone A; static empty singleton in Zone B |
| `[e1, ..., ek]` | `[T; k]`, `BoundedVec<T, N>` (checks $k \le N$), `Vec<T>`, `Set<T>` (`T: Hash + Eq`), `BoundedSet<T, N>` (checks $k \le N$, `T: Hash + Eq`) | **`[T; k]`** (exact fixed-size stack array — 100% Zone A & B portable, exact Presburger length `k`) | `k > N` $\to$ `E-TYP-LITERAL-CAPACITY`; duplicate const items in `Set`/`BoundedSet` $\to$ `W-TYP-DUP-MAP-KEY` |
| `[v; N]` | `[T; N]`, `BoundedVec<T, CAP>` (checks $N \le \text{CAP}$) | **`[T; N]`** (`N: ConstExpr` evaluated at `P3.75`) | `T` must be `Copy` (or `v` is a `const` expr); `N > CAP` $\to$ `E-TYP-LITERAL-CAPACITY` |
| `[:]` | `Map<K, V>`, `BoundedMap<K, V, N>` | Requires expected type or later unification (`E-TYP-AMBIGUOUS-EMPTY-LIT` if unresolved) | Requires `K: Hash + Eq` |
| `[k1: v1, ..., km: vm]` | `Map<K, V>` (Zone B), `BoundedMap<K, V, N>` (Zone A, checks $m \le N$) | **`Map<K, V>`** in Zone B; in Zone A without expected `BoundedMap`, emits `E-EFF-ZONE-A-ALLOC` with `MA` fix `: BoundedMap<K, V, m>` | Requires `K: Hash + Eq`; `m > N` $\to$ `E-TYP-LITERAL-CAPACITY`; duplicate const keys $\to$ `W-TYP-DUP-MAP-KEY`; **deterministic insertion-ordered evaluation** (left-to-right; last value wins if runtime dynamic keys collide, preserving DST determinism) |

### 2.4 Set Literals Without Sigils (`Set<T>` & `BoundedSet<T, N>`)

Gift v1.0 **deliberately rejects** `#{1, 2}` and `{1, 2}` for sets (preserving `{}` for blocks/records and `#` for wire tags). Instead, Sets have two seamless, zero-ceremony forms:

1. **Contextual Type-Driven Form (Zero Boilerplate — 90% of Call Sites):**
   Whenever the expected type is `Set<T>` or `BoundedSet<T, N>` (function parameter, record field, `design` field, or `let` annotation), a plain `[e1, e2, ...]` literal checks directly into the set with zero intermediate list allocation:
   ```gift
   let allowed_ccys: BoundedSet<Str<3>, 8> = ["USD", "EUR", "SGD", "JPY"]
   let roles: Set<Role> = [.Admin, .Auditor]
   check_access(user, required: [.Admin, .Compliance])
   ```
2. **Explicit Unconstrained Constructor (`std.coll`):**
   When no expected type is in scope:
   ```gift
   let seen = Set.of(["ord_1", "ord_2"])           // synthesizes Set<Str<5>> (or Text)
   let empty_ids = Set.empty<AccountId>()          // explicit empty set
   let fixed = BoundedSet.of<U8, 4>([1, 2, 3])     // Zone A zero-alloc bounded set
   ```

> **Presburger Length & Capacity Proof (`QF_LIA`):** For `let m: BoundedMap<Str<8>, U64, 4> = ["a": 1, "b": 2]`, `P1.0` statically proves $2 \le 4$ and lowers directly to in-place `BoundedMap::from_pairs_unchecked` inside `StepScratch` / stack storage — **zero heap allocation, zero runtime `CapacityFull` error union (`! CollErr`), and zero Wall 2 TCB additions**.

---

## 3. Lock A3.2: Byte Literals (`b"..."`, `br"..."`, `b'a'`, `x"..."`) & Binary Fixtures

### 3.1 Exact `P0.0` Lexer DFA (Zero Clash With `LowerIdent`)

Gift's `P0.0` single-pass UTF-8 scanner already resolves raw strings (`r"..."`, `r#"..."#`, `r"""..."""`) without reserving `r` as a keyword (`37_` §1.3). Lock A3.2 extends the exact same maximal-munch lookahead rule to byte literals:

| Source Prefix | Lookahead Condition at `Ident` Start | Emitted Token | Escapes / Interpolation | Allowed Interior Bytes |
| :--- | :--- | :--- | :--- | :--- |
| `b"..."` | `ch == 'b' && peek(1) == '"'` (not `"""`) | `BytesLit(Vec<u8>)` | Escapes YES (`\\`, `\"`, `\n`, `\r`, `\t`, `\0`, `\xHH`); **NO `{expr}` interpolation**; **NO `\u{...}`** | Printable ASCII `0x20..=0x7E` + escapes |
| `b"""..."""` | `ch == 'b' && peek(1..=3) == "\"\"\""` | `BytesLit(Vec<u8>)` | Same as `b"..."` + `37_` §1.3 closing-fence dedent strip | Printable ASCII + escapes + newlines |
| `br"..."` / `br#"..."#` / `br"""..."""` | `ch == 'b' && peek(1) == 'r' && peek(2..) matches "#*\""` | `BytesLit(Vec<u8>)` | **Zero escape processing**, **zero interpolation** | ASCII `0x00..=0x7F` only |
| `b'c'` | `ch == 'b' && peek(1) == '\''` | `ByteCharLit(u8)` | Single ASCII char or `\\`, `\'`, `\n`, `\r`, `\t`, `\0`, `\xHH` | Exactly 1 byte (`U8`) |
| `x"..."` | `ch == 'x' && peek(1) == '"'` | `BytesLit(Vec<u8>)` | **Zero escapes**, **zero interpolation**; ASCII whitespace (`' '`, `'\t'`, `'\n'`, `'\r'`) and `'_'` ignored | Even number of `[0-9a-fA-F]` hex nibbles |

#### Proof of Zero Collision With `LowerIdent("b")`, `LowerIdent("br")`, `LowerIdent("x")`

In Gift v1.0, there is **no implicit juxtaposition operator**: a `LowerIdent` can **never** be immediately followed (with zero whitespace) by `"` or `'`, nor can `LowerIdent("br")` be immediately followed by `#"` (because `#` wire tags only appear in `RecordMember` / `SumArm` / `StateNode` / `DesignField` followed by `IntLit`, never `"`). Therefore:
- `b`, `b + 1`, `b.len()`, `b(x)`, `b: Bytes`, `br`, `x`, `x == 1` ALL lex unconditionally as `LowerIdent`.
- `b"GSP2"`, `br#"{"a":1}"#`, `b'\n'`, `x"DE AD BE EF"` ALL lex deterministically on 2–3 bytes of lookahead with **zero backtracking** and **+0 global keywords**.

### 3.2 Strict Lexer Rejections (Eliminating Binary Encoding Footguns)

1. **Non-ASCII Bytes in `b"..."` / `br"..."` / `b'...'` (`E-LEX-NON-ASCII-BYTE-LIT`):**
   Raw UTF-8 non-ASCII characters (e.g., `b"€"`) and Unicode escapes (`b"\u{20AC}"`) are statically rejected at `P0.0`. Developers who want UTF-8 bytes of a Unicode string write `"€".as_bytes()`, while raw non-ASCII octets use `\xHH` (`b"\xE2\x82\xAC"`) or `x"E2 82 AC"`.
2. **Odd Nibble Count or Invalid Digit in `x"..."` (`E-LEX-INVALID-HEX-BYTES`):**
   `x"ABC"` (3 nibbles) or `x"ZZ"` fails immediately at `P0.0` with exact byte-span pinpointing and `MachineApplicable` fix hint (`x"0ABC"`).
3. **Why `0xDEADBEEF` Stays `IntLit` (Zero Silent Endianness Bugs):**
   `0xDEADBEEF` lexes as `IntLit` (`37_` §1.2) and types as an integer (`U32`, `U64`, `I64`, `U128`). Wire protocols and cryptographic hashes require explicit byte order:
   ```gift
   const let magic: [U8; 4] = b"GSP2"                          // [0x47, 0x53, 0x50, 0x32]
   const let crc_fixture: [U8; 4] = x"DE AD BE EF"             // [0xDE, 0xAD, 0xBE, 0xEF]
   const let frame_ver: [U8; 4] = (0xDEADBEEF as U32).to_be_bytes()
   const let lf: U8 = b'\n'                                    // 0x0A
   ```

### 3.3 Bidirectional Typing & Pattern Matching for Byte Literals

- **Unconstrained Synthesis:**
  - `b"GSP2"` / `br"GSP2"` / `x"47 53 50 32"` $\implies$ **`[U8; 4]`** (stack-allocated, Zone A native, exact `N = 4`).
  - `b'A'` $\implies$ **`U8`**.
- **Bidirectional Checking (`P1.0`):**
  - Against `[U8; N]`: statically checks `lit_len == N` (mismatch $\to$ `E-TYP-ARRAY-LEN-MISMATCH`).
  - Against `BoundedBytes<CAP>`: statically checks `lit_len <= CAP` via `QF_LIA` (overflow $\to$ `E-TYP-LITERAL-CAPACITY`), lowers to zero-alloc stack `BoundedBytes<CAP>`.
  - Against `Bytes` (Zone B): lowers to a static `.rodata` `CowArc` slice with **zero heap allocation**.
- **First-Class Pattern Matching:**
  Because `BytesLit` and `ByteCharLit` are `Literal` atoms in `PatAtom` (L178), wire headers and protocol frames match cleanly in `match` expressions (and compile to constant-time / jump-table byte comparisons):
  ```gift
  match header_magic {
    b"GSP2" => decode_cps_v2(frame),
    b"GFC1" => decode_cert_v2(frame),
    x"1F 8B" => fail .UnsupportedGzip,
    _ => fail .UnknownMagic,
  }
  ```

---

## 4. Lock A3.3: Zero-Alloc & Compile-Time Checked String Interpolation Formatting

### 4.1 Depth-Tracked Lexer DFA Extension (`interp_stack` v2)

In `37_` §1.3, `InterpFrame` tracked only `{ brace_depth, quote_kind }`. To support `{expr:spec}` without EVER colliding with `:` inside nested expressions (map literals `["a": 1]`, named args `f(x: 1)`, record literals `{ a: 1 }`, or typed lambdas `(x: Int) => x`), Lock A3.3 extends `InterpFrame` with three `u16` delimiter counters:

```text
InterpFrame {
  brace_depth:   u16,   // incremented on '{', decremented on '}'
  paren_depth:   u16,   // incremented on '(', decremented on ')'
  bracket_depth: u16,   // incremented on '[', decremented on ']'
  in_fmt_spec:   bool,  // true after top-level ':' until matching '}'
  quote_kind:    QuoteKind, // SingleLine | Multiline
}
```

#### Exact State Transition Rules (`P0.0`):
1. Inside `"..."` or `"""..."""`, unescaped `{` emits `StrPart`, pushes `InterpFrame { 0, 0, 0, false, quote_kind }`, emits `InterpStart`, and enters normal expression lexing.
2. While `interp_stack` is non-empty and `!top.in_fmt_spec`:
   - `(` / `)` increments / decrements `top.paren_depth`.
   - `[` / `]` increments / decrements `top.bracket_depth`.
   - `{` increments `top.brace_depth`.
   - `:` when `top.brace_depth == 0 && top.paren_depth == 0 && top.bracket_depth == 0`:
     - Sets `top.in_fmt_spec = true`.
     - Emits `TokenKind::FmtColon`, then scans all raw bytes until unescaped `}` (rejecting embedded `{`, newline, or EOF with `E-TYP-INVALID-FMT-SPEC`), emitting `TokenKind::FmtSpec(raw_slice)`.
   - `}` when `top.brace_depth > 0`: decrements `top.brace_depth` and emits normal `RBrace`.
   - `}` when `top.brace_depth == 0`: emits `InterpEnd`, pops `InterpFrame`, and resumes string scanning.
3. **Zero Collision Proof:**
   - `"total={calc(tax: rate):.2}"`: the `:` in `tax: rate` has `paren_depth == 1` $\implies$ normal `TokenKind::Colon`! The `:` in `:.2` has `(0, 0, 0)` $\implies$ `TokenKind::FmtColon` + `FmtSpec(".2")`!
   - `"map={["a": 1]}"`: the `:` in `"a": 1` has `bracket_depth == 1` $\implies$ normal `TokenKind::Colon`!
   - `"rec={{ a: 1 }}"`: the `:` in `a: 1` has `brace_depth == 1` $\implies$ normal `TokenKind::Colon`!
   - Literal braces inside strings remain `\{` and `\}` (locked in `37_` §1.3; zero `{{` doubling ambiguity).

### 4.2 Compile-Time `FormatSpec` Mini-Grammar & Validation (`P1.0`)

Every `FmtSpec` token is parsed and statically type-checked during `P1.0` — **zero runtime format-string parsing, zero runtime format panics**:

```ebnf
FmtSpec   ::= ( Fill? Align )? Sign? Alt? ZeroPad? Width? ( "." Precision )? FmtType?
Fill      ::= <any non-control, non-Bidi Unicode scalar except '{' and '}'>
Align     ::= "<" | "^" | ">"
Sign      ::= "+" | "-" | " "
Alt       ::= "#"
ZeroPad   ::= "0"
Width     ::= [1-9] [0-9]*           (* bounded by [limits.syntax].max_fmt_width, default 1024 *)
Precision ::= [0-9]+                 (* bounded by [limits.syntax].max_fmt_precision, default 38 *)
FmtType   ::= "x" | "X" | "b" | "o" | "e" | "E" | "%" | "?"
```

#### Static Type-to-`FmtSpec` Compatibility Matrix (`P1.0`)

| Expression Type `T` | Allowed `FmtType` | `.Precision` Semantics | `#` (Alternate) Semantics | Example Output |
| :--- | :--- | :--- | :--- | :--- |
| **Integers** (`Int`, `UInt`, `I8..I128`, `U8..U128`) | none, `x`, `X`, `b`, `o` | **FORBIDDEN** (`E-TYP-FMT-SPEC-MISMATCH`) | Prefix `0x`/`0X`/`0b`/`0o` | `"{count:08x}"` $\to$ `"0000cafe"`, `"{n:#x}"` $\to$ `"0x2a"` |
| **`Decimal<S>`** (`std.num`) | none, `%` | Exact if `P >= S` (right-zero-padded); **`P < S` FORBIDDEN** (`E-TYP-FMT-PRECISION-LOSS`) | Grouping `,` separators (`1,234.50`) | `"{rate:.4}"` $\to$ `"0.0725"`, `"{fee:#.2}"` $\to$ `"1,250.00"` |
| **`Money<C>`** (`std.money`) | none | Exact if `P >= C.SCALE`; **`P < C.SCALE` FORBIDDEN** (`E-TYP-FMT-PRECISION-LOSS`) | ISO code `C.IsoCode` (`"USD 12.50"`) vs default `C.SYMBOL` (`"$12.50"`) | `"{amount}"` $\to$ `"$12.50"`, `"{amount:#}"` $\to$ `"USD 12.50"` |
| **`Qty<D, S>` / `Duration` / `ByteSize`** | none | Same exact-scale law as `Decimal<S>` (integers: forbidden) | Space before unit (`"150 ms"`) vs default compact (`"150ms"`) | `"{lat}"` $\to$ `"42ms"`, `"{sz}"` $\to$ `"64KiB"` |
| **`Str<N>` / `Text` / `Char`** | none | Max grapheme-safe truncation width (only when explicit `.P` given) | N/A (`E-TYP-FMT-SPEC-MISMATCH`) | `"{code:>8}"` $\to$ `"   ORDER"` |
| **`[U8; N]` / `BoundedBytes<N>` / `Bytes`** | **`x`, `X` required** (bare `{bytes}` forbidden to prevent UTF-8 confusion!) | N/A | Prefix `0x` | `"{digest:x}"` $\to$ `"deadbeef"` |
| **`Bool`** | none | Forbidden | N/A | `"{ok}"` $\to$ `"true"` |
| **Any `Display<T>` user type** | none (or `?` if `Debug<T>`) | Forbidden unless `Format<T>` handled | Delegated to `Format<T>` | `"{order_id}"` |
| **`Secret<T>`, `Pii<...>`, `SealedPii<...>` (or any type with `contains_secret(T)`)** | **ALL FORBIDDEN (including `:?`)** | **ALL FORBIDDEN** | **ALL FORBIDDEN** | **`E-IFC-SECRET-LEAK`** (`spec_immutable: true`) |

> **Law 20 Financial Exactness Guarantee:** Writing `"{amount:.2}"` when `amount: Decimal<2>` (or `Money<Usd>` where `Usd.SCALE == 2`) succeeds cleanly because $P \ge S$. Writing `"{amount:.2}"` when `amount: Decimal<4>` is **statically rejected** with `E-TYP-FMT-PRECISION-LOSS` and a `MachineApplicable` fix: `"{amount.round<2>(.HalfEven):.2}"`. Display formatting can **never** silently truncate or round financial values.

### 4.3 `std.text` Effect Contract (`Display<T>` & `Format<T>`, +0 New Modules)

Lock A3.3 refines `std.text` (`52_` §6) with zero new modules and zero coherence overlap (`15_` Ordered Covered-Type rule):

```gift
// Additions to frozen std.text (Zone A `#![no_std]`, zero-alloc)
export type FmtAlign = | Left | Center | Right
export type FmtSign  = | MinusOnly | AlwaysPlus | SpaceForPlus
export type FmtKind  = | Default | LowerHex | UpperHex | Binary | Octal | ExpLower | ExpUpper | Percent | Debug

export type FormatSpec = {
  fill: Char = ' ',
  align: FmtAlign? = None,
  sign: FmtSign = .MinusOnly,
  alt: Bool = false,
  zero_pad: Bool = false,
  width: U16? = None,
  precision: U8? = None,
  kind: FmtKind = .Default,
}

export effect Display<T>: !CPS {
  fn fmt<const N: UInt>(val: T, var out: TextBuf<N>) -> Unit ! TextErr
}

// Sub-effect for types supporting rich compile-time FormatSpec (integers, Decimal, Money, Bytes, Str)
export effect Format<T>: Display<T> + !CPS {
  const MaxFormattedBytes: UInt
  fn fmt_spec<const N: UInt>(val: T, spec: FormatSpec, var out: TextBuf<N>) -> Unit ! TextErr
}
```

### 4.4 Zone A Zero-Alloc Static Upper-Bound Lowering vs. Zone B Single-Alloc Lowering

String interpolation desugars completely in `P1.0` $\to$ `L0-HIR` (before `M0-ANF`, adding **+0 LOC to Wall 2 TCB**):

1. **Zone A (`Str<N>` Target — Total, Infallible, Zero-Alloc):**
   - For `"ord={id:08x} amt={amt}"` checked against `Str<N>`:
     - `P1.0` computes the exact static byte upper bound:
       $$U = \sum_i |\text{lit}_i| + \sum_j \max\big(\text{width}_j,\; \text{MaxFormattedBytes}(T_j, \text{spec}_j)\big)$$
     - If $U \le N$ (discharged in `<10 µs` by `QF_LIA` Stage 0 affine normal form): lowers to a **total, infallible** stack `TextBuf<N>` sequence returning `Str<N>` with **zero heap allocation and zero `! TextErr`**!
     - If $U > N$: statically rejected with **`E-TYP-LITERAL-CAPACITY`** (showing exact required minimum capacity `U` in a `MachineApplicable` fix: `Str<U>`), unless the caller explicitly formats into a fallible `var buf: TextBuf<N>` handling `! TextErr`.
2. **Zone B (`Text` Target — Single Pre-Sized Allocation):**
   - Pre-computes lower-bound capacity hint `sum(|lit_i|) + sum(min_len(T_j))`, allocates **one** `Text` buffer, writes all parts sequentially (even nested interpolations write directly into the outer buffer without intermediate `Text` copies), and freezes into immutable `CowArc` `Text`.

### 4.5 Mode 3 IFC Static Firewall (`E-IFC-SECRET-LEAK`)

Before resolving `Display<T>` or `Format<T>` for any interpolated `{expr}` or `{expr:spec}`, `P1.0`/`P3.0` runs the recursive structural predicate `contains_secret(T)` (locked in `18_` `REF-SECRET-2` & `63_` §2.1):

- `contains_secret(Secret<U>) = true`
- `contains_secret(Pii<U, S, P>) = true`
- `contains_secret(SealedPii<U, S, P>) = true`
- `contains_secret(Rec)` / `contains_secret(Enum)` / `contains_secret(Coll<U>)` = `true` iff any reachable field/payload/element satisfies `contains_secret`.

If `contains_secret(T) == true`:
- Compilation **immediately fails** with **`E-IFC-SECRET-LEAK`** (`P3.0`, `Manual`, **`spec_immutable: true`**) — never a generic "missing `Display`" error — and prints the exact nested field path that carries the secret/PII taint.
- `Secret<T>`, `Pii<...>`, and `SealedPii<...>` can **never** implement `Display<T>` or `Format<T>` (enforced by sealed negative coherence in `P1.5`).

---

## 5. Surgical EBNF Delta (`APPENDIX_A_FROZEN_EBNF.ebnf`)

All changes preserve **exact 30 global keywords (+0)**, **0 `@` attributes**, **7 top-level constructs**, and **100% closed LL(2) conflict-freedom**:

```ebnf
(* === DELTA 1: Section 0 — Lexical Terminals (L10-L21) === *)
(* Terminals produced by lexer (not expanded further):                       *)
(*   EOF, VIRTUAL_SEMI, UpperIdent, LowerIdent, IntLit, DecLit,              *)
(*   DurationLit, ByteSizeLit, BytesLit, ByteCharLit,                        *)
(*   StrLit, StrStart, StrPart, FmtColon, FmtSpec, StrEnd, CharLit           *)

Literal         ::= IntLit | DecLit | DurationLit | ByteSizeLit
                  | BytesLit | ByteCharLit | StrLit | InterpStr
                  | CharLit | BoolLit

InterpStr       ::= StrStart InterpSeg* StrEnd
InterpSeg       ::= Expr ( FmtColon FmtSpec )? StrPart?

(* === DELTA 2: Section 5 — PrimaryExpr (L284) & PrimaryNoRec (L351) === *)
(* Replace `"[" ExprList? "]"` in BOTH `PrimaryExpr` and `PrimaryNoRec` with: *)
BracketExpr     ::= "[" BracketBody? "]"
BracketBody     ::= ":"                                     (* EmptyMapLit:    [:]              *)
                  | Expr BracketTail?
BracketTail     ::= ":" Expr ( "," Expr ":" Expr )* ","?    (* MapLit:         [k: v, k2: v2]   *)
                  | ";" ConstExpr                           (* RepeatArrayLit: [val; N]         *)
                  | "," ( Expr ( "," Expr )* ","? )?        (* SeqLit:         [e1, e2, ...]    *)
```

> **Note on `PatAtom` (L178):** `PatAtom` allows `StaticLiteral` (all `Literal` atoms **except** `InterpStr`, which is a runtime expression). `BytesLit` (`b"GSP2"`, `x"DE AD"`) and `ByteCharLit` (`b'\n'`) are 100% valid in `PatAtom` and range patterns (`b'a'..=b'z'`).

---

## 6. Diagnostic Constitution v2 Delta (`44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md`)

Reuses existing canonical codes `E-IFC-SECRET-LEAK` (#85), `E-EFF-ZONE-A-ALLOC`, and `E-TYP-ARRAY-LEN-MISMATCH`, and registers **8 orthogonal M39-A3 codes** (`7 E-*` + `1 W-*`, zero overlap with existing 105 codes):

| Code | Sev | Pass | Fix | `spec_imm` | Trigger & Canonical Remediation |
| :--- | :-: | :-: | :-: | :-: | :--- |
| `E-LEX-NON-ASCII-BYTE-LIT` | `E` | `P0.0` | `MA` | `false` | Non-ASCII char or `\u{...}` inside `b"..."`/`br"..."`/`b'...'`; suggest `\xHH`, `x"..."`, or `"...".as_bytes()`. |
| `E-LEX-INVALID-HEX-BYTES` | `E` | `P0.0` | `MA` | `false` | Invalid hex digit or odd nibble count in `x"..."`; highlight exact offending byte span. |
| `E-TYP-AMBIGUOUS-EMPTY-LIT` | `E` | `P1.0` | `MA` | `false` | Unconstrained `[]` or `[:]` with no bidirectional expected type; suggest explicit type annotation. |
| `E-TYP-LITERAL-CAPACITY` | `E` | `P1.0` | `MA` | `false` | `[...]`, `[k: v]`, `b"..."`, or interpolated `Str<N>` exceeds fixed capacity `N`; emit exact required `N`. |
| `E-TYP-INVALID-FMT-SPEC` | `E` | `P1.0` | `MA` | `false` | Malformed `FmtSpec` syntax inside `{expr:spec}` or width/precision exceeding `[limits.syntax]`. |
| `E-TYP-FMT-SPEC-MISMATCH` | `E` | `P1.0` | `MA` | `false` | Specifier incompatible with type (e.g., `{s:08x}` on `Str<N>`, `{n:.2}` on `Int`, bare `{bytes}` without `:x`/`:X`). |
| `E-TYP-FMT-PRECISION-LOSS` | `E` | `P1.0` | `MA` | `false` | `{dec:.P}` where `P < S` on `Decimal<S>`/`Money<C>`; suggest `{dec.round<P>(.HalfEven):.P}` (Law 20). |
| `W-TYP-DUP-MAP-KEY` | `W` | `P1.0` | `MA` | `false` | Duplicate compile-time constant key in `[k: v, ...]` or duplicate element in `Set`/`BoundedSet` literal. |

---

## 7. Canonical `gift fmt` Rules (Zero Column Alignment, `F1`–`F12` Compliant)

- **Map Literals:** Single-line `["a": 1, "b": 2]` when $\le 100$ columns; multiline with 2-space indent, single space after `:`, mandatory trailing comma, and **zero vertical alignment of `:`** (`F2`, $O(1)$ diff locality).
- **Empty Map / Empty List / Repeat Array:** Strictly `[:]`, `[]`, and `[0; 64]` (no space before `;`, single space after `;`).
- **Hex Byte Literals:** `gift fmt` preserves author byte-grouping whitespace in `x"DE AD BE EF"` (opaque interior like `"""..."""`, `F8`).
- **String Interpolation:** Strictly `{expr}` and `{expr:spec}` (no spaces immediately inside `{` / `}` or around `FmtColon`).

---

## 8. End-to-End Gift v1.0 Example (All A3 Locks Working Together)

```gift
use std.bytes.{BoundedBytes, Bytes}
use std.coll.{BoundedMap, BoundedSet, Map}
use std.crypto.{Secret}
use std.money.{Money, Usd}
use std.text.{Str}

const let gsp2_magic: [U8; 4] = b"GSP2"
const let empty_sha256_prefix: [U8; 4] = x"E3 B0 C4 42"
const let zero_nonce: [U8; 12] = [0; 12]

export fn build_receipt_header(
  seq: U32,
  amount: Money<Usd>,
  digest: [U8; 4],
  api_key: Secret<Str<64>>,
) -> Str<96> {
  // Zone A zero-alloc BoundedMap & BoundedSet literals (statically proven len <= cap)
  let flags: BoundedMap<Str<8>, Bool, 4> = ["settled": true, "audited": true]
  let allowed_magic: BoundedSet<[U8; 4], 2> = [b"GSP2", b"GFC1"]

  // Empty map literal (zero collision with {} block)
  let extra_meta: BoundedMap<Str<8>, Str<16>, 4> = [:]

  // Compile-time checked, Zone A zero-alloc formatting (Str<96> upper-bound proven by QF_LIA)
  // NOTE: "{api_key}" here would fail statically with E-IFC-SECRET-LEAK (spec_immutable: true)!
  let _ = (flags, allowed_magic, extra_meta, api_key)
  "seq={seq:08x} amt={amount:#} digest={digest:x} ok={gsp2_magic == b"GSP2"}"
}

export fn route_headers(tenant: Str<16>) -> Map<Str<16>, Str<32>> {
  // Zone B Map literal with variable key — ZERO collision with RecordLit `{ tenant: ... }`!
  [
    "x-protocol": "GSP2",
    "x-tenant": tenant,
    "x-empty-hash": "{empty_sha256_prefix:x}",
  ]
}
```

---

## 9. Permanent 25-Point Supreme Audit Constitution Verification

| Law | Constitutional Check for Lock A3 | Status |
| :---: | :--- | :---: |
| **1–2** | Zero-Fear-of-Backend-Complexity (bidirectional typing, depth-tracked `interp_stack`, `QF_LIA` static capacity proof) & Pure Design Only (0 `.rs` files) | **PASS** |
| **3** | Full ADR rationale & rejected alternatives (`Map.from`, `{k: v}`, `#{k: v}`, `0x...` endianness) recorded | **PASS** |
| **4–6** | `+0` `@` tokens · `+0` top-level constructs (7) · **`+0` global keywords (frozen at 30)** | **PASS** |
| **7–9** | Full `UpperIdent`/`LowerIdent` compliance; zero new magic numbers (`max_fmt_width`/`max_fmt_precision` in `gift.toml [limits.syntax]`) | **PASS** |
| **12** | **+0 LOC / +0 crates to Wall 2 `{syn, sha2}` TCB** — all literals & interpolations desugar in `P0.0`/`P1.0` $\to$ `L0-HIR` | **PASS** |
| **14–15** | Strict Zone A zero-alloc (`[T; N]`, `[0; N]`, `BoundedMap`, `BoundedSet`, `BoundedBytes`, `Str<N>`) vs Zone B `CowArc` parity | **PASS** |
| **20** | Financial & dimensional exactness preserved: `Decimal<S>`/`Money<C>` forbid silent precision truncation (`E-TYP-FMT-PRECISION-LOSS`) | **PASS** |
| **22–23** | Mode 3 IFC static rejection of `Secret<T>`/`SealedPii<...>` (`E-IFC-SECRET-LEAK`, `spec_immutable: true`); `MachineApplicable` patches; `F2` Zero Column Alignment | **PASS** |
| **25** | 100% SSOT-aligned with `APPENDIX_A`, `37_`, `38_`, `44_`, `52_`, and `63_` | **PASS** |
