> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md)

# 01 · Frozen 21-Word Lexer, LL(1) Grammar & Lossless Formatting Toolchain

| Metadata | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-CLEAN-SPEC-01` |
| **Specification Version** | `Gift Core v1.0` (Clean Spec v1.0 SSOT) |
| **Scope** | `gift-syntax` (Single Lexer SSOT, ASI Mealy state machine, event-stream parser, `CstSink`/`RowanSink`, `UpqSink`), `gift fmt`, `gift doc`, `gift lint` |
| **Normative Language** | `MUST`, `MUST NOT`, `SHALL`, `SHOULD`, and `MAY` in this document are to be interpreted as described in [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |

## 1. Lexical Constitution & Frozen 21-Word Vocabulary

### 1.1 Encoding, Single Lexer SSOT & Byte Boundaries

All frontend tools (parser, `gift fmt`, `gift doc`, `gift lint`, and module loader) `MUST` consume the token stream or lossless CST produced by the single canonical lexer (Single Lexer SSOT) and `MUST NOT` maintain independent line-level scanners.

| Byte / Scalar Class | Exact Condition | Lexical Action & Normative Constraint | Diagnostic Code |
| :--- | :--- | :--- | :--- |
| **File length overflow** | `src.len() > u32::MAX` (> 4 GiB) | Abort lexing immediately so all `GFTSPAN1` byte ranges fit losslessly in `(u32, u32)` | Hard lexical rejection (length overflow) |
| **Invalid UTF-8** | Any invalid UTF-8 byte sequence | Reject source file loading | Hard lexical rejection (encoding error) |
| **NUL character** | `U+0000` anywhere (code, comments, strings, invalid block comments) | Reject immediately; `MUST NOT` skip or swallow | Hard lexical rejection (NUL forbidden) |
| **Bidi control characters (12 code points)** | `U+061C`, `U+200E`, `U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069` anywhere (code, comments, string literals) | Reject immediately with diagnostic span pointing to the UTF-8 byte range | `E-LEX-BIDI` |
| **Line endings** | `\n` or `\r\n` normalized to a single `Newline` token; bare `\r` (not immediately followed by `\n`, including inside comments) rejected | `gift fmt` always emits LF (`\n`) | `E-LEX-CR` |

### 1.2 Frozen 21-Word Canonical Vocabulary (`17 + 2 + 2 = 21`)

The Gift Core v1.0 keyword vocabulary is permanently and uniquely frozen at **21 keywords (`17 global + 2 contextual + 2 loop-only`)**. Earlier draft counts (`16 + 4 + 2`, `14 + 3 + 2`) are superseded; this document and `machine/grammar_21word.ebnf` are the sole authorities.

All ASCII lowercase word tokens form a strict 5-way mutually exclusive, collectively exhaustive (MECE) partition at the lexical layer:

| Partition Slot | Count | Exact Vocabulary | Tokenization & Scope Rules |
| :--- | :---: | :--- | :--- |
| **1. Global Reserved Keywords** | 17 | `type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`, `within` | Lexer emits dedicated `SyntaxKind`; `MUST NOT` be used as `LowerIdent`, field name, parameter name, or module name anywhere |
| **2. Contextual Keywords** | 2 | `in`, `by` | Lexer emits `KwIn`/`KwBy` in O(1); satisfies `is_lower_ident_like() == true` across parser, ASI, formatter, and lowering; acts as a keyword only in unambiguous positions (§1.2.2) and as a normal identifier elsewhere |
| **3. Loop-Only Keywords** | 2 | `break`, `continue` | Lexer emits dedicated `SyntaxKind`; permitted only inside a directly or indirectly enclosing `for` loop body; **`MUST NOT` cross `fn`, lambda (`\|\|` / `\|...\|`), or `check` boundaries**; outside a loop `MUST` emit `E-SYN-LOOP-CTRL-OUTSIDE` |
| **4. Forbidden Legacy Words** | Closed set | See §1.3 (including `unsafe`, `usize`, `isize`, `let`, `mut`, `if`, `while`, `return`, `pub`, `export`, `use`, `as`, etc.) | Hard-rejected at lexical or grammar layer; **cannot be suppressed by `gift lint`** |
| **5. Ordinary Lowercase Identifiers (`LowerIdent`)** | All remaining | `[a-z][A-Za-z0-9_]*` or `_[a-z0-9][A-Za-z0-9_]*` (excluding slots 1–4 and `__*`) | Belongs to `ValueNS ⊎ ModNS` |

#### 1.2.1 LL(1) Necessity Proof for Promoting `within` to Global Keyword

`within` delimits a resource, time, or transaction budget region (`within ExprNoStruct Block`). At expression start (`FIRST(Expr)`), if `within` were merely contextual, single-token lookahead ($k = 1$) could not distinguish `WithinExpr` (`within (timeout) { work() }`) from `CallExpr` (`within (timeout)`) without scanning past arbitrary balanced parentheses for a trailing `{`, violating LL(1). Promoting `within` to the 17th global reserved keyword achieves **0 LL(1) conflicts** across the entire grammar.

#### 1.2.2 Contextual Keywords (`in`, `by`) Exact Grammar Positions & ASI Classification

| Token | Keyword Trigger Position (Sole Legal Sites) | Ordinary Identifier Sites | ASI Classification (§5) |
| :--- | :--- | :--- | :--- |
| **`in`** | Exclusively `ForExpr ::= 'for' Pattern 'in' ExprNoStruct Block` | Valid as local variable, parameter, field, function, or module name | Member of $T_{\text{end}}$ (`CanEndStmt`); **never** in $T_{\text{cont}}$ |
| **`by`** | `DeriveClause` on `TypeDecl`/`UnitDecl`, `EffectClause` on `FnDecl`/`PortMember`, capability bounds in `TypeParamBound` | Valid as local variable, parameter, field, function, or module name | Member of $T_{\text{cont}}$ (line-leading `by` suppresses `VS`; an expression statement starting with identifier `by` after a $T_{\text{end}}$ line requires explicit binding or parentheses) |

### 1.3 Zero-Tolerance Forbidden Surface List (Zero-Surface-Debt)

The following symbols, keywords, and constructs are permanently forbidden in Gift Core v1.0. Lexical and grammatical hard rejections have single responsibility and **`MUST NOT`** be downgraded to suppressible `gift lint` rules:

| Category | Forbidden Item | Rejection Layer | Diagnostic Code (`diagnostics_v1.json`) | Normative Replacement |
| :--- | :--- | :--- | :--- | :--- |
| **Symbols / Comments** | `@` (attribute/annotation prefix) | Lexer | `E-LEX-NO-AT` | `by Path(...)` for derives; optional `#N` for wire tags; `// gift-lint: allow(...)` for lint suppression |
| **Symbols / Comments** | `;` (explicit semicolon) | Lexer | `E-LEX-NO-SEMI` | Statement boundaries are deterministically inserted as `VS` by the §5 ASI Mealy state machine |
| **Symbols / Comments** | `/* ... */` (block comment) | Lexer | `E-LEX-NO-BLOCK-COMMENT` | Single-line comments only: `//`, `///`, `//!` |
| **Symbols / Comments** | `?.` (optional chaining operator) | Lexer | `E-LEX-NO-OPT-CHAIN` | Postfix `?` propagation, `??` coalescing, `match`, and trailing `?` auto-lift on `\|>` |
| **Symbols / Comments** | `__*` (double-underscore identifier) | Lexer | `E-LEX-DOUBLE-UNDERSCORE` | Single leading underscore `_name` for file-private items |
| **Safety / Macros / Imports** | `unsafe` (unsafe escape hatch) | Lexer | `E-SYN-NO-UNSAFE` | External boundaries and side effects are declared via `port` under 3-Zone Selective Control |
| **Safety / Macros / Imports** | Macro calls `ident!(...)` (expr, top-level, or type position) | Grammar | `E-SYN-NO-MACRO` | Closed `by Path(...)` derives + zero-capability `Wasm-Det` pure generators |
| **Safety / Macros / Imports** | Wildcard imports `*` (`bind a.*` / `bind *`) | Grammar | `E-SYN-WILDCARD-IMPORT` | `TopBindDecl` permits only exact paths and explicit braced import lists |
| **Abolished Legacy Words / Types** | `usize`, `isize` (pointer-width integers) | Lexer / Type | Hard rejection (pointer-width integers forbidden) | Canonical `Int` (64-bit domain integer) or explicit fixed-width `U8..U128`, `I8..I128` (`PtrInt` in Zone C) |
| **Abolished Legacy Words / Types** | `let`, `mut`, `var`, `if`, `while`, `return`, `async`, `await` | Grammar | Hard rejection (non-21-word keyword) | `bind`, `when`/`else`, `for`, tail expression/`break`, `by Effect` |
| **Abolished Visibility Syntax** | `pub`, `export`, `use`, `as`, `::`, dual-source TOML export lists | Grammar / Module | Hard rejection (see §1.5) | Zero-keyword 4-tier visibility lattice (`_` / `pkg` / `workspace.gift` / `lib.gift`) and `bind a.b: alias` |

### 1.4 Comment Lexing (Single-Line Tri-State Only)

The lexer `MUST` recognize exclusively the following three single-line comment forms (each extending from its opening delimiter to `\n` or `EOF`, excluding `\n` itself):

1. **`//!` (`InnerDocComment`)**: Inner module documentation comment, permitted only before the first `TopItem` of a `SourceFile`. Any `//!` appearing after the first `TopItem` `MUST` be rejected and `MUST NOT` be silently dropped or merged across files.
2. **`///` (`OuterDocComment`)**: Outer item documentation comment attached to the immediately following declaration (`////` or more consecutive slashes lex as ordinary `LineComment`). The formatter `MUST` preserve the token distinction between `OuterDocComment` and `LineComment`.
3. **`//` (`LineComment`)**: Ordinary line comment (including structured `// gift-lint: allow(..., reason = "...")` directives).

### 1.5 Case-Split Lexical Partition, Namespace Disjointness & Zero-Keyword Visibility Matrix

#### 1.5.1 Lexical Partition & Namespace Disjointness Axiom

| Token Class | Regular Definition | Unique Namespace | Typical Syntactic Roles |
| :--- | :--- | :--- | :--- |
| **`UpperIdent`** | `[A-Z][A-Za-z0-9_]*` or `_[A-Z][A-Za-z0-9_]*` | `TypeNS` | Nominal types, sum constructors, `port`, `unit`, type parameters |
| **`LowerIdent`** | `[a-z][A-Za-z0-9_]*` or `_[a-z0-9][A-Za-z0-9_]*` | `ValueNS ⊎ ModNS` | Functions, local variables, top-level constants, fields, modules, parameters |
| **`Underscore`** | `_` (single underscore) | Wildcard / Discard / Tombstone | Wildcard pattern, ignored binding, `#k: _` wire tombstone |

- **Strict Namespace Disjointness Axiom**: Within any single lexical scope $S$, $\text{ModNS}(S) \cap \text{ValueNS}(S) = \emptyset$ `MUST` hold; collisions emit `E-RES-MOD-VAL-COLLISION`.
- **Zero-Keyword 4-Tier Visibility Lattice**:
  $$\text{private(\_)} \;\sqsubset\; \text{pkg (package-internal default)} \;\sqsubset\; \text{workspace (\texttt{workspace.gift} facade export)} \;\sqsubset\; \text{public (\texttt{lib.gift} facade export)}$$

#### 1.5.2 `_` / `_name` / `__name` Complete Syntactic MECE Matrix

| Syntactic Position | Bare `_` | `_name` (`_[a-z0-9]...` or `_[A-Z]...`) | `__name` |
| :--- | :--- | :--- | :--- |
| **Top-level `fn` / `type` / `port` / `unit` / `bind`** | Permitted only in `bind _ = expr` (discard evaluation) | `private(_)` file-private; cross-file references `MUST` emit `E-VIS-PRIVATE-ITEM` | `E-LEX-DOUBLE-UNDERSCORE` |
| **Record field (`FieldDecl`)** | Permitted only as `#k: _` (`FieldTombstone`) | `private(_)` module-private field; external access `MUST` emit `E-VIS-PRIVATE-FIELD` | `E-LEX-DOUBLE-UNDERSCORE` |
| **Sum variant (`VariantDecl`)** | Permitted only as `#k: _` (`VariantTombstone`) | **Forbidden** (variants inherit parent `type` visibility to preserve external exhaustive `match`) | `E-LEX-DOUBLE-UNDERSCORE` |
| **Port method (`PortMember`)** | **Forbidden** | **Forbidden** (port methods inherit parent `port` visibility) | `E-LEX-DOUBLE-UNDERSCORE` |
| **Local `bind` / parameter / `Pattern`** | `WildcardPat` (wildcard discard) | Explicitly unused local binding (silences unused-variable lint; **not** a visibility modifier) | `E-LEX-DOUBLE-UNDERSCORE` |
| **Facade files (`lib.gift` / `workspace.gift`)** | Forbidden (`E-VIS-FACADE-NON-EXPORT`) | Re-exporting private symbols is forbidden (`E-VIS-FACADE-NON-EXPORT`); duplicate exports emit `E-VIS-EXPORT-COLLISION`; leaking private types in public signatures emits `E-VIS-LEAK`; manifest drift emits `E-VIS-MANIFEST-DRIFT` | `E-LEX-DOUBLE-UNDERSCORE` |

### 1.6 Complete Literal Universe & String Interpolation

All literals partition strictly into 7 mutually exclusive lexical classes:

| Literal Class | Exact Lexical Rule | CST Token | Typing & Lowering Contract |
| :--- | :--- | :--- | :--- |
| **`IntLit`** | `0[xX][0-9a-fA-F](_?[0-9a-fA-F])*` \| `0[bB][01](_?[01])*` \| `0[oO][0-7](_?[0-7])*` \| `[0-9](_?[0-9])*` (trailing `_` forbidden; longest-match stops before `..` or `.LowerIdent`, e.g. `0..10` and `0.abs()`) | `IntLit` | Fixed-width integer (default `Int` / `I64`, or contextually typed as `I8..I128`/`U8..U128`) |
| **`DecLit`** | `[0-9](_?[0-9])* '.' [0-9](_?[0-9])*` (exact decimal without `e`/`E`, trailing `_` forbidden) | `DecLit` | Losslessly lowered to `Decimal<S>` in decimal context, or IEEE 754-2019 `F64`/`F32` in float context |
| **`FloatLit`** | `[0-9](_?[0-9])* ('.' [0-9](_?[0-9])*)? [eE] [+-]? [0-9](_?[0-9])*` | `FloatLit` | IEEE 754-2019 `F64`/`F32` (`CORE-MATH` $\le 0.5$ ULP) |
| **`UnitLit`** | `([0-9](_?[0-9])* ('.' [0-9](_?[0-9])*)?) [a-z][A-Za-z0-9_]*` (no `_` between number and suffix; no radix prefix or scientific notation) | `UnitLit` | Split at first `[a-z]` into `(IntLit \| DecLit, LowerIdent)` bound to in-scope `unit` declaration without truncating fractional digits |
| **`StringLit`** | `"([^"\\\r\0] \| Escape)*"` (plain string without interpolation) | `StringLit` | UTF-8 `Str` |
| **`InterpString`** | Double-quoted string with nested `\{Expr}` interpolation; lexer maintains an interpolation brace-depth stack in a single $O(N)$ pass | `StringStart`, `StringMid`, `StringEnd` | Lowered to `Str` segment concatenation; `MUST NOT` drop any subexpression |
| **`BoolLit`** | `true` \| `false` | `KwTrue` / `KwFalse` | `Bool` |

- **Valid Escape Set**: Only `\n`, `\r`, `\t`, `\\`, `\"`, `\{`, `\}`, `\0`, and `\u{HEX{1,6}}` (valid Unicode scalar value) are permitted inside strings; any other escape sequence `MUST` be rejected lexically.
- **Signed Numeric Patterns**: `Pattern` permits prefix unary `-` before numeric literals (e.g. `-42`, `-3.5`, `-50ms`) as `LiteralPat`.

## 2. Top-Level Left-Factoring & Core LL(1) Grammar (EBNF)

This grammar is strictly **LL(1)** (expressions are parsed by the 18-level Pratt parser in §4). `VS` denotes the zero-width `VirtualSemi` emitted by the §5 ASI Mealy state machine. The complete machine-checked EBNF is frozen in `machine/grammar_21word.ebnf`.

### 2.1 Compilation Unit & Top-Level Declarations

```ebnf
SourceFile      ::= InnerDoc* TopItemList? EOF

TopItemList     ::= TopItem TopItemTail
TopItemTail     ::= VS TopItemList? |
TopItem         ::= OuterDoc*
                    ( TopBindDecl
                    | TypeDecl
                    | FnDecl
                    | PortDecl
                    | UnitDecl
                    | AlwaysDecl
                    | KeepDecl
                    | NeverDecl
                    | CheckDecl
                    )
```

### 2.2 Left-Factored `TopBindDecl` (Unified Imports, Facade Re-Exports & Top-Level Bindings)

```ebnf
TopBindDecl     ::= 'bind'
                    ( LowerIdent TopBindIdentTail
                    | UpperIdent TopBindBareUpperTail
                    | '_' TypeAnnotOpt '=' Expr
                    | Literal TypeAnnotOpt '=' Expr
                    | '(' PatternList? ')' TypeAnnotOpt '=' Expr
                    )

TopBindIdentTail::= ':' TypeExpr '=' Expr | '=' Expr | '.' TopBindPathTail
TopBindPathTail ::= LowerIdent TopBindSubTail? | UpperIdent TopBindPathUpperTail? | '{' ImportItemList '}'
TopBindSubTail  ::= '.' TopBindPathTail | ':' LowerIdent
TopBindBareUpperTail ::= ('.' UpperIdent)* CtorPatTail? TypeAnnotOpt '=' Expr
TopBindPathUpperTail ::= '.' UpperIdent ('.' UpperIdent)* CtorPatTail? TypeAnnotOpt '=' Expr
                       | CtorPatTail TypeAnnotOpt '=' Expr
                       | '=' Expr
                       | ':' TypeExpr ('=' Expr)?
ImportItemList  ::= ImportItem ImportItemTail
ImportItemTail  ::= ',' ImportItemList? |
ImportItem      ::= LowerIdent (':' LowerIdent)? | UpperIdent (':' UpperIdent)?
```

- The three alternatives of `FIRST(TopBindIdentTail)` start with pairwise-disjoint tokens `{ ':' }`, `{ '=' }`, `{ '.' }`; `ImportItem` excludes `*`, eliminating wildcard imports at the grammar level (`E-SYN-WILDCARD-IMPORT`).
- **Facade Alias Constraint**: In the `':' TypeExpr ('=' Expr)?` branch of `TopBindPathUpperTail`, when `= Expr` is omitted (type import / facade alias `bind mod.Type: AliasType`), `TypeExpr` `MUST` be a single bare `UpperIdent`.

### 2.3 `type` Declarations: Optional `#N` Wire Tags, `#k: _` Tombstones & `by` Derives

```ebnf
TypeDecl        ::= 'type' UpperIdent TypeParamList?
                    ( '=' TypeBody
                    | RecordBody
                    )
                    DeriveClause?

TypeParamList   ::= '<' TypeParamListInner '>'
TypeParamListInner ::= TypeParam TypeParamTail
TypeParamTail   ::= ',' TypeParamListInner? |
TypeParam       ::= UpperIdent TypeParamBound? ('=' TypeArg)?
TypeParamBound  ::= ':' TypeExpr | 'by' TypePath ('+' TypePath)*

TypeBody        ::= '|' VariantItem ('|' VariantItem)* | '{' SumBody '}' | TypeExpr
SumBody         ::= VS? '|' VariantItem SumBodyTail
SumBodyTail     ::= '|' VariantItem SumBodyTail | VS SumAfterVS |
SumAfterVS      ::= '|' VariantItem SumBodyTail |

RecordBody      ::= '{' FieldList? '}'
FieldList       ::= FieldOrTombstone FieldListTail
FieldListTail   ::= VS FieldList? |
FieldOrTombstone::= OuterDoc* (WireTag FieldAfterTag | LowerIdent ':' TypeExpr ('=' Expr)?)
FieldAfterTag   ::= ':' '_' | LowerIdent ':' TypeExpr ('=' Expr)?
VariantItem     ::= OuterDoc* (WireTag VariantAfterTag | VariantPayload)
VariantAfterTag ::= ':' '_' | VariantPayload
VariantPayload  ::= UpperIdent ('(' TypeExprList ')' | RecordBody)?

WireTag         ::= '#' IntLit
DeriveClause    ::= 'by' DeriveItem (',' DeriveItem)*
DeriveItem      ::= TypePath ('(' ArgList? ')')?
TypePath        ::= (LowerIdent '.')* UpperIdent
```

### 2.4 Functions, Ports, Units & Specification Contracts

```ebnf
FnDecl          ::= 'fn' LowerIdent TypeParamList?
                    '(' ParamList? ')' ('->' TypeExpr)?
                    EffectClause?
                    (Block | '=' Expr)

ParamList       ::= Param ParamListTail
ParamListTail   ::= ',' ParamList? |
Param           ::= LowerIdent ':' TypeExpr ('=' Expr)?
EffectClause    ::= 'by' TypePath (',' TypePath)*

PortDecl        ::= 'port' UpperIdent TypeParamList?
                    '{' PortMemberList? '}'
PortMemberList  ::= PortMember PortMemberTail
PortMemberTail  ::= VS PortMemberList? |

PortMember      ::= OuterDoc* 'fn' LowerIdent TypeParamList?
                    '(' ParamList? ')' ('->' TypeExpr)? EffectClause?

UnitDecl        ::= 'unit' UpperIdent ('=' TypeExpr)? DeriveClause?

AlwaysDecl      ::= 'always' (LowerIdent ':' Expr | ':'? Expr)
KeepDecl        ::= 'keep'   (LowerIdent ':' Expr | ':'? Expr)
NeverDecl       ::= 'never'  (LowerIdent ':' Expr | ':'? Expr)
CheckDecl       ::= 'check'  LowerIdent? (Block | ':' Expr)
```

`CheckDecl` accepts only `Block` or `: Expr` (**no** `check <cond> else <err>` form); entering a `CheckDecl` body resets loop nesting depth to `0` (outer `break`/`continue` are forbidden inside `check`).

### 2.5 Statements, Blocks, Control Flow, `decide` & Loop Return Values

```ebnf
Block           ::= '{' BlockItemList? '}'
BlockItemList   ::= BlockItem BlockItemTail
BlockItemTail   ::= VS BlockItemList? |
BlockItem       ::= LocalBindStmt | FnDecl | AlwaysDecl | KeepDecl | NeverDecl | CheckDecl | Expr

LocalBindStmt   ::= 'bind' Pattern TypeAnnotOpt '=' Expr

Pattern         ::= OrPattern
OrPattern       ::= AtomPattern ('|' AtomPattern)*
AtomPattern     ::= LowerIdent PatternIdentTail?
                  | UpperIdent ('.' UpperIdent)* CtorPatTail?
                  | '.' UpperIdent CtorPatTail?
                  | '_' | Literal | '-' (IntLit | DecLit | FloatLit | UnitLit)
                  | '(' PatternList? ')'
PatternIdentTail::= '.' (LowerIdent '.')* UpperIdent ('.' UpperIdent)* CtorPatTail?

FieldPat        ::= LowerIdent (':' Pattern)?
Literal         ::= IntLit | DecLit | FloatLit | UnitLit | StringLit | 'true' | 'false'
InterpString    ::= StringStart Expr (StringMid Expr)* StringEnd
ExprStmt        ::= Expr

WhenExpr        ::= 'when' ExprNoStruct Block ('else' (WhenExpr | Block))?
MatchExpr       ::= 'match' ExprNoStruct '{' MatchArmList? '}'
MatchArmList    ::= MatchArm MatchArmTail
MatchArmTail    ::= VS MatchArmList? |
MatchArm        ::= Pattern (VS? 'when' Expr)? '->' Expr
ForExpr         ::= 'for' Pattern 'in' ExprNoStruct Block
WithinExpr      ::= 'within' ExprNoStruct Block
DecideExpr      ::= 'decide' StringLit?
BreakExpr       ::= 'break' Expr?
BreakNoBlock    ::= 'break' ExprNoBlock?
ContinueExpr    ::= 'continue'
```

- **Canonical `decide` Syntax**: `DecideExpr ::= 'decide' StringLit?` (parenthesis-free keyword expression matching `when`/`within`; function-call syntax `decide("reason")` and interpolated strings inside `decide` are forbidden). `decide` bridges two planes: (1) compile-time synthesis (`Unique` auto-patch, `Ambiguous` -> `E-DECIDE-AMBIGUOUS`/`W-DECIDE-AMBIGUOUS`, `Unsat` -> `E-DECIDE-UNSAT`, `FuelExhausted` -> `E-DECIDE-FUEL-EXHAUSTED`); (2) human audit governance (`gift.decisions.toml`, with production strict mode failing closed on any unresolved `decide`).
- **`for ... { break expr } -> T?` Typing**:
  - If the loop body contains value-carrying `break expr` (all unifying to `T`), the `ForExpr` has type `T?` (`Some(v)` on break, `None` on natural exhaustion).
  - If the loop contains only bare `break` or no `break`, the `ForExpr` has type `Unit`.
  - Mixing bare and value-carrying `break` inside the same loop `MUST` emit `E-TYP-BREAK-MIX`.
- **`ExprNoStruct` Boundary**: Bare struct literals and unparenthesized block-bodied lambdas are disallowed in `when`/`match`/`for`/`within` condition positions (write `when (|| { true }) { ... }`), guaranteeing that the first `{` unambiguously opens the control-flow body.

### 2.6 Type Expressions & `>>` Token-Splitting Law

```ebnf
TypeExpr        ::= TypePath ('<' TypeArgList '>')? '?'?
                  | '[' TypeExpr ']' '?'?
                  | '(' TypeExprList? ')' TypeParenTail
TypeParenTail   ::= '->' ('{' TypePathList '}')? TypeExpr | '?'?
```

Fixed-size arrays are written `Array<T, N>` (e.g. `Array<U8, 32>`, `TypeArg ::= TypeExpr | IntLit`), and slices are written `[T]`, with strictly zero `;`. When closing `TypeArgList` with `>`, if the lookahead token is `>>`, `>>=`, or `>=`, the parser `MUST` logically consume the leading `>` and leave the remainder (`>`, `>=`, or `=`) for enclosing constructs.

### 2.7 Pure-Intent Surface Ergonomics (Zero New Keywords, 0 LL(1) Conflicts)

All pure-intent ergonomics operate strictly inside the frozen 21-word LL(1) grammar with `+0` keywords and `+0` Wall-2 TCB expansion:

1. **Canonical `Int` Domain Integer Alias**: `Int` is the standard pure-intent signed 64-bit integer alias (lowering identically to `I64`), while explicit fixed-width `I8..I128` / `U8..U128` remain available for binary protocols and FFI.
2. **Optional `#1..#N` Wire Tags**: Field and variant wire tags (`#1`, `#2`, ...) are optional in pure-intent records and sum types; omitting them auto-synthesizes deterministic declaration-order indices. Explicit `#k` tags are required only when pinning wire-stable schemas or declaring `#k: _` tombstones.
3. **Anonymous Contracts**: Contract labels on `always`, `keep`, and `never` are optional (`always: Expr` / `always Expr`, `keep: Expr` / `keep Expr`, `never: Expr` / `never Expr`), alongside named contracts (`always positive: x > 0`).
4. **Functional Record Spread (`{ ..base, ... }`)**: Record construction supports spread-first updates `TypeName { ..base, field: new_val }`, copying unmodified fields from `base` without mutating it.
5. **Polymorphic `print(...)`**: `print(x)` dispatches statically by argument type across integers (`PrintI64`), booleans, and UTF-8 strings (`WriteStdout`), eliminating low-level `print_i64` boilerplate in user-facing code.
6. **Leading-Dot `.Variant` Shorthand**: In type-directed expression and pattern positions (e.g. `match` arms, returns, arguments), `.Variant` resolves unambiguously to the expected sum type without repeating the `UpperIdent` prefix.
7. **`A | B` Match Or-Patterns**: `MatchArm` patterns support `|` alternation (`Pattern ::= AtomPattern ('|' AtomPattern)*`) for grouping equivalent cases without duplicating arm bodies.
8. **Prefix Unary `-`**: Level-17 prefix unary `-` (`(_, 33)`) and signed numeric patterns (`-42`, `-3.5`, `-50ms`) are first-class, with `-` strictly excluded from $T_{\text{cont}}$ so newline-separated unary negation never mis-attaches as binary subtraction.

## 3. Postfix `.<T>` Generic Arguments & `|>` Trailing `?` Auto-Lift

### 3.1 Call-Site Explicit Generic Arguments `.<T>`

```ebnf
PostfixOp       ::= '.' ('<' TypeArgList '>' | LowerIdent | UpperIdent | IntLit)
                  | '(' ArgList? ')'
                  | '[' Expr ']'
                  | '?'
```

Immediately after `.`, single-token lookahead sets `{ '<' }`, `{ LowerIdent }`, `{ UpperIdent }`, and `{ IntLit }` are pairwise disjoint.

### 3.2 `|>` Right-Hand Trailing `?` Auto-Lift Law

When `lhs |> rhs` has a top-level `TryExpr(inner)` on the right-hand side (trailing `?`), lowering `MUST` lift `?` over the piped call result so `lhs` is never dropped:

$$\text{desugar}(e_1 \mathbin{\texttt{|>}} f\texttt{?}) \equiv (e_1 \mathbin{\texttt{|>}} f)\texttt{?}, \quad \text{desugar}(e_1 \mathbin{\texttt{|>}} f(a_1, \dots, a_k)\texttt{?}) \equiv f(e_1, a_1, \dots, a_k)\texttt{?}$$

Interior non-trailing `?` (e.g. `e1 |> f(x?)`) applies strictly to argument `x` and does not trigger pipe lifting.

## 4. 18-Level Pratt Expression Precedence Table

Expression precedence is strictly frozen at **18 levels** (`bp 1..35`):

| Level | Category | Operators / Forms | Associativity | Binding Power `(l_bp, r_bp)` | Normative Notes |
| :---: | :--- | :--- | :---: | :---: | :--- |
| **1** | Lambda & Value Break | `\|\| Expr`, `\|LambdaParamList?\| Expr`, `break Expr?` | Prefix right | `(_, 1)` | Supports untyped params and zero-arg `\|\|`; permits assignment inside body |
| **2** | Assignment & Compound Assignment | `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `\|=`, `^=`, `<<=`, `>>=` | Non-assoc | `(2, 2)` | Valid lvalues only (`PathExpr \| FieldExpr \| IndexExpr`); rejects chained assignment (`E-SYN-CHAIN-ASSIGN`) |
| **3** | Null/Option Coalescing | `??` | Right | `(6, 5)` | Lower than `\|>`, so `a \|> f ?? fb` parses as `(a \|> f) ?? fb` |
| **4** | Contract Implication | `==>`, `<==>` | Right | `(8, 7)` | Used in `always`/`keep`/`never`/`check` contracts |
| **5** | Logical OR | `\|\|` | Left | `(9, 10)` | Short-circuiting |
| **6** | Logical AND | `&&` | Left | `(11, 12)` | Short-circuiting |
| **7** | Equality Comparison | `==`, `!=` | Non-assoc | `(13, 13)` | Rejects `a == b == c` |
| **8** | Ordering Comparison | `<`, `<=`, `>`, `>=` | Non-assoc | `(15, 15)` | Rejects `a < b < c` |
| **9** | Pipe Application | `\|>` | Left | `(17, 18)` | Higher than comparisons/logic (`x \|> f == 0`); supports §3.2 trailing `?` auto-lift |
| **10** | Range Construction | `..`, `..=` | Non-assoc | `(19, 19)` | Higher than `\|>`, so `0..10 \|> sum` needs no parens |
| **11** | Bitwise OR | `\|` | Left | `(21, 22)` | Infix position only |
| **12** | Bitwise XOR | `^` | Left | `(23, 24)` | Infix |
| **13** | Bitwise AND | `&` | Left | `(25, 26)` | Infix |
| **14** | Bit Shifts | `<<`, `>>` | Left | `(27, 28)` | Right operand is fixed `U32` |
| **15** | Addition / Subtraction | `+`, `-` | Left | `(29, 30)` | Infix |
| **16** | Multiplication / Division / Remainder | `*`, `/`, `%` | Left | `(31, 32)` | Infix |
| **17** | Prefix Unary | `-`, `!`, `~` | Prefix right | `(_, 33)` | `-a.b()?` parses as `-(a.b()?)` |
| **18** | Postfix Chain | `.field`, `.UpperIdent`, `.0`, `.<T>`, `(args)`, `[idx]`, `?` | Postfix left | `(35, _)` | Free left-associative chaining (including `.Variant` enum paths) |

## 5. Newline-Aware ASI Mealy State Machine (Zero-`;` Mechanism)

The entire frontend (parser and formatter) `MUST` share the single authoritative ASI Mealy state machine $M = (Q, \Sigma, \Gamma, \delta, \lambda, q_0)$:

- **State Set**: $Q = \{ \text{Start}, \text{CanTerm} \} \times \text{DelimStack}$, where `DelimStack ::= (Paren | Bracket | Brace)*` (bounded nesting depth), with initial state $q_0 = (\text{Start}, \varepsilon)$.
- **Statement-Terminating Token Set** $T_{\text{end}}$: `LowerIdent` (including `KwIn`), `UpperIdent`, `Underscore` (`_`, ensuring `#k: _` tombstones emit `VS`), `IntLit`, `DecLit`, `FloatLit`, `UnitLit`, `StringLit`, `StringEnd`, `true`, `false`, `break`, `continue`, `decide`, `)`, `]`, `}`, `?`.
- **Exact 10-Token Line-Leading Continuation Set** $T_{\text{cont}}$:
  $$T_{\text{cont}} = \{ \texttt{.}, \texttt{|>}, \texttt{??}, \texttt{else}, \texttt{by}, \texttt{->}, \texttt{||}, \texttt{\&\&}, \texttt{==>}, \texttt{<==>} \}$$
  - **Strictly Excluded Tokens**: `-`, `|`, `+`, `*`, `/`, `(`, and `[` **`MUST NOT`** be added to $T_{\text{cont}}$. This guarantees `bind x = a\n-b` (unary minus), `foo()\n|x| x + 1` (lambda), and `f\n(x)` deterministically insert `VS` rather than mis-merging. Multi-line binary arithmetic places the operator at end-of-line (keeping state `Start`) or inside `(...)`.
  - **Zero-Arg Lambda Rule**: Because `||` belongs to $T_{\text{cont}}$, a zero-arg lambda `|| expr` on a new line immediately following a `CanTerm` expression `MUST` be delimited via `bind f = || expr` or `(|| expr)`.
- **Parser-Driven Generic Closing `>` / `>>` Termination Law**: `>` and `>>` are not unconditionally placed in $T_{\text{end}}$ or $T_{\text{cont}}$ during pre-scanning; when the parser consumes the final closing `>` of a `TypeArgList` (with no leftover split `>`), if followed by `Newline` while `stack.top() ∉ {Paren, Bracket}` and $t_{\text{next}} \notin T_{\text{cont}}$, the parser synthesizes `VirtualSemi`. This allows both `type Grid = Vec<Vec<Int>>\nfn main() {}` to terminate cleanly and `a >\nb` to continue cleanly.

### 5.1 Exhaustive ASI Transition & Output Table

| Current State `(Mode, stack.top())` | Input Token / Event | Next Non-Trivia Token $t_{\text{next}}$ | Action & Stack Transition | Emitted Output | Next State |
| :--- | :--- | :--- | :--- | :---: | :--- |
| `(Start, any)` | `Newline` | Any | None | None (suppressed) | `(Start, stack)` |
| `(CanTerm, Empty \| Brace)` | `Newline` | $t_{\text{next}} \notin T_{\text{cont}}$ | None | **`VirtualSemi`** | `(Start, stack)` |
| `(CanTerm, Empty \| Brace)` | `Newline` | $t_{\text{next}} \in T_{\text{cont}}$ | None | None (continuation) | `(Start, stack)` |
| `(CanTerm, Paren \| Bracket)` | `Newline` | Any | None | None (inside delimiters) | `(CanTerm, stack)` |
| `(any, any)` | `(` / `[` / `{` | — | `stack.push(Paren \| Bracket \| Brace)` | Pass token through | `(Start, stack')` |
| `(any, matching)` | `)` / `]` / `}` | — | `stack.pop()`, then update mode | Pass token through | `(CanTerm, stack')` |
| `(any, mismatch \| Empty)` | `)` / `]` / `}` | — | Do not pop, preserve mode, record delimiter mismatch | Error recovery | `(Mode, stack)` |
| `(any, any)` | $t \in T_{\text{end}}$ (non-closing delimiter) | — | None | Pass token through | `(CanTerm, stack)` |
| `(any, any)` | Other non-trivia tokens (operators, `,`, `:`, line-start keywords) | — | None | Pass token through | `(Start, stack)` |
| `(any, any)` | Whitespace / Comments (Trivia) | — | None | Pass trivia through | `(Mode, stack)` |
| `(CanTerm, Empty \| Brace)` | `EOF` | — | None | Implicit statement end | `(Start, stack)` |

`VirtualSemi` is a zero-width synthetic event that writes no physical bytes into the lossless CST.

## 6. Dual-Sink Single-Pass Frontend Architecture (`Vec<ParseEvent>` -> `CstSink` / `UpqSink`)

The core parser does not construct tree nodes directly; it appends events to a flat `Vec<ParseEvent>` (`StartNode { kind, forward_parent }`, `Token { kind, n_raw_tokens }`, `FinishNode`, `Error`, `Tombstone`) driving two sinks from the same event stream:

1. **`CstSink` / `RowanSink` (Lossless CST Sink)**: `CstSink` is a zero-external-dependency self-hosted lossless CST sink (with optional [`rowan`](https://crates.io/crates/rowan) red-green tree backend `RowanSink`) strictly satisfying `root.text() == source` byte-for-byte for `gift fmt`, `gift doc`, `gift lint`, `gift-lsp`, and mid-end lowering.
2. **`UpqSink` (Structural Spine & Isomorphism Sink)**: Emits fixed 16-byte `UpqSpineEntry` records and `GFTSPAN1` `(u32, u32)` spans while discarding whitespace and `//` comments, feeding `gift fmt` Gate 3 (AST isomorphism verification) and incremental spine hashing.
3. **Strict Separation of Error Tokens vs. Error Nodes**: `SyntaxKind` `MUST` separate leaf lexical error tokens (`ErrorToken`, `is_node() == false`) from composite syntax-recovery nodes (`ErrorNode`, `is_node() == true`); uncategorized syntax errors `MUST NOT` be mis-mapped to `E-SYN-CHAIN-ASSIGN`.

> **End-to-End 21-Word Pure-Intent Example (Normative Machine EBNF: `machine/grammar_21word.ebnf`)**:
> ```gift
> type OrderState = { | Pending | Paid(Decimal<2>) }
> fn settle(s: OrderState, cap: Ledger) -> Outcome4 by Ledger {
>   always: s != .Pending
>   within GasBudget(1000) { cap.commit(s) }
> }
> ```

## 7. Tri-Slot Trivia Attachment, `WillBreak` & Lossless Formatting / Doc / Lint Toolchain

### 7.1 Tri-Slot Trivia Attachment Law (Trailing / Leading / Dangling)

`CommentAttachPass` deterministically assigns every comment in a single CST traversal to exactly one of three mutually exclusive slots:

1. **Trailing**: Appears on the same physical line after a syntax node $N_{\text{prev}}$ (no intervening `\n`) -> attached to $N_{\text{prev}}$'s `trailing_comments`.
2. **Leading**: Appears on its own line with a subsequent sibling node $N_{\text{next}}$ in the same container -> attached to $N_{\text{next}}$'s `leading_comments` (`///` is pinned directly to its target declaration).
3. **Dangling**: Appears inside an empty container `{ }`/`( )`/`[ ]` or at end-of-file -> attached to the enclosing container's or `SourceFile`'s `dangling_comments`.

### 7.2 `WillBreak` Invariant Preventing `//` Code Swallowing

`gift fmt` consumes the canonical lexer and `DelimStack` (forbidding scalar bracket-depth approximations) using a Wadler-Lindig `Doc` IR. Every single-line comment node (`LineComment`, `OuterDocComment`, `InnerDocComment`) carries the intrinsic property **`WillBreak = true`**, which propagates upward to every enclosing `Group`: any `Group` containing a `//` comment `MUST` lay out in Break mode and can never be flattened onto a single line, mathematically eliminating `//` comment swallowing of trailing code.

### 7.3 `gift fmt` Triple Mechanical Gate

Before writing formatted output to disk (and in `--check` / CI mode), `gift fmt` `MUST` mechanically verify three invariants, aborting with an internal error on any violation:

1. **Idempotence**: `fmt(fmt(src)) == fmt(src)` byte-for-byte.
2. **Comment Conservation**: The ordered sequence of all `//`/`///`/`//!` comment tokens (after trailing-whitespace normalization) is 100% preserved with zero drops and zero duplicates.
3. **AST Isomorphism**: The canonical syntax-spine topology produced by full re-parsing + `UpqSink` before and after formatting `MUST` be 100% isomorphic (raw token-list comparison alone cannot catch cross-line ASI re-association and is forbidden as a substitute).

### 7.4 `gift doc` & 5-Mode Deterministic Doctest Boundary

- `gift doc` `MUST` extract `//!` (file header only) and `///` doc comments directly from the canonical lexer/CST (never from inside multi-line string literals), rendering offline static HTML and JSON indices.
- Fenced ```` ```gift ```` blocks in doc comments support exclusively **5 mutually exclusive deterministic Doctest modes** declared via fence info strings (zero `@` syntax; combining mutually exclusive modes or unclosed fences `MUST` be rejected):

| Mode Slot | Fence Info String | Execution Stage & Capability Sandbox | Pass Criterion |
| :---: | :--- | :--- | :--- |
| **1** | `gift` (default, `run`) | Full compile and execute under `port Test` | Zero compile errors and exit code `0` |
| **2** | `gift,no_run` | Full lex, parse, type, effect, memory, and verify checks; no execution | Zero compile errors |
| **3** | `gift,compile_fail` | Full compile-time checks (optional expected diagnostic code) | `MUST` fail compilation matching expected code; compiling cleanly fails the doctest |
| **4** | `gift,sim` | Full compile and execute inside seeded `port Sim` deterministic simulation sandbox | Deterministic replay passes with zero violations |
| **5** | `gift,ignore` | Skips type-checking and execution, still runs canonical lexing | Passes lexical validity check |

### 7.5 `gift lint` (4-Tier Rule Lattice & Audited Suppression)

- Lint severity is strictly partitioned into 4 tiers: **`allow` / `warn` / `deny` / `forbid`**, declared in the workspace/package root `gift.toml` `[lints]` table with workspace inheritance.
- Local single-site suppression forbids `@` and `MUST` use a structured line comment attached per §7.1 `CommentAttachPass` (`Trailing` suppresses the current line's node; `Leading` suppresses the immediately following AST node):
  `// gift-lint: allow(<lint_id>, reason = "<non-empty rationale>")`
- `reason` is mandatory and non-empty; omitting `reason`, referencing an unknown `lint_id`, or attempting to suppress a **`forbid`-level rule** or any §1.3 hard lexical/grammatical rejection `MUST` emit `E-LINT-INVALID-DIRECTIVE`. All diagnostics support OASIS SARIF 2.1.0 output.
