# 81. Gift v1.0 Final Lock: Complete M40 Master EBNF Sync & Exhaustive Class A (Irreversible) Closure Matrix (A1–A18)

**Milestone:** M40 — Pure Design Only (Zero Rust Implementation)  
**Status:** `v1.0.0-spec-lock` FINAL FREEZE (SSOT for `APPENDIX_A_FROZEN_EBNF.ebnf`)  
**Supersedes:** M36 `APPENDIX_A_FROZEN_EBNF.ebnf` (163 productions)  
**Constitutional Compliance:** 25/25 Supreme Audit Constitution Laws PASS | `+0` Global Keywords (30) | `+0` `@` Attributes (0) | `+0` Top-Level Constructs (7) | `+0` Wall 2 TCB LOC  

---

## Executive Summary

This document performs the **Final Exhaustive Class A (v1.0 Irreversible) Closure Audit** and publishes the **100% Closed M40 Final Frozen Master EBNF** for Pure Unified Gift v1.0. Every surface-syntax refinement locked across Milestones 39 and 40—Swift-style `[k: v]` / `[:]` map literals and `[val; N]` repeat literals (`BracketExpr`), ASCII/raw/hex byte-string and byte-char literals (`ByteStrLit`, `ByteCharLit`) plus compile-time formatted interpolation (`InterpStr`), record default-field completion (`RecordLitBody` trailing `..` and `{ .. }`), `export use` module facades (`Vis? UseDecl`), Law-7-aligned implicit effect/error row tails on function types (`fn(A) -> B ! ..E with ..Eff`), and the bottom type `Never` in `std.prelude`—is reconciled into a single mechanically verified **169-production LL(2)/$O(N)$ grammar**.

| Grammar / Audit Metric | M36 Frozen Baseline | M40 Final Lock | Delta | Status |
| :--- | :---: | :---: | :---: | :---: |
| Top-Level Constructs | 7 (`use`, `type`, `effect`, `fn`, `handle`, `spec`, `design`) | **7** | `+0` | **LOCKED** |
| Global Reserved Keywords | 30 | **30** | `+0` | **LOCKED** |
| LL(2)-Disjoint Contextual Keywords | 37 | **37** | `+0` | **LOCKED** |
| `@` Attribute Tokens (`TokenKind::At`) | 0 (deleted) | **0** | `+0` | **LOCKED** |
| Lexical Terminals | 10 | **17** | `+7` (`ByteStrLit`, `ByteCharLit`, `StrStart`, `StrPart`, `FmtColon`, `FmtSpec`, `StrEnd`) | **LOCKED** |
| EBNF Productions (LHS Nonterminals) | 163 | **169** | `+6` (`StaticLiteral`, `InterpStr`, `InterpSeg`, `BracketExpr`, `BracketBody`, `BracketTail`) | **LOCKED** |
| Undefined Nonterminals | 0 | **0** | `0` | **PROVEN** |
| Unused / Unreachable Nonterminals | 0 | **0** | `0` | **PROVEN** |
| Direct or Indirect Left-Recursion Cycles | 0 | **0** | `0` | **PROVEN** |
| Parser Complexity Bound | LL(2) + $O(N)$ memoized `<`/`=>` | **LL(2) + $O(N)$** | `0` | **PROVEN** |
| Class A (v1.0 Irreversible) Dimensions Audited | — | **18 / 18 (A1–A18)** | — | **0 OPEN DEFECTS** |
| Wall 2 (`gift-cert`) TCB Impact | $\le 2{,}200$ LOC `{syn, sha2}` | **$\le 2{,}200$ LOC** | `+0` LOC | **LOCKED** |

---

## 1. M36 $\to$ M40 EBNF Delta Ledger & LL(2)/$O(N)$ Conflict-Freedom Proof

Every M39 and M40 surface addition was audited against the M36 163-production grammar. Only **three surgical production groups** required EBNF updates; the remaining three additions (`export use`, `fn` type row tails beyond Law 7 `UpperIdent`, and `Never`) required **zero** new productions.

### 1.1 Exact Surface-Grammar Delta Table

| # | M39 / M40 Feature | Affected Production(s) | Exact M40 Change | Keywords / `@` / Constructs |
| :-: | :--- | :--- | :--- | :---: |
| **D1** | `[k: v, ...]`, `[:]`, `[val; N]`, `[e1, e2]` (`BracketExpr`) | `PrimaryExpr`, `PrimaryNoRec`, +`BracketExpr`, +`BracketBody`, +`BracketTail` | Replace `"[" ExprList? "]"` in both `PrimaryExpr` and `PrimaryNoRec` with `BracketExpr`. `ExprList` remains used in tuple/grouping `"(" ExprList? ")"` and `ParallelExpr`. | `+0` / `+0` / `+0` |
| **D2** | `ByteStrLit` (`b"..."`, `br"..."`, `br#"..."#`, `b"""..."""`, `x"..."`), `ByteCharLit` (`b'c'`), `InterpStr` (`"{x:.2}"`) | Section 0 terminals, +`StaticLiteral`, +`InterpStr`, +`InterpSeg`, `Literal`, `ConstAtom`, `PatAtom` | Keep `BytesLit` for byte-size unit literals (`10KB`, `64MiB`), add `ByteStrLit` and `ByteCharLit` to `StaticLiteral`, and split `Literal ::= StaticLiteral \| InterpStr`. `PatAtom` and `ConstAtom` reference `StaticLiteral` so runtime `InterpStr` is statically excluded from patterns and const expressions while `b"GSP2"` and `b'a'..=b'z'` are 100% valid pattern/const atoms. | `+0` / `+0` / `+0` |
| **D3** | Record default-field completion (`Config { host: "x", .. }`, `Config { .. }`, `.Http { host: "x", .. }`) | `VariantInit`, `RecordLitBody` | Change `VariantInit` record payload from `RecordFieldList?` to `RecordLitBody?`. Change `RecordLitBody` to `".." ( ExprNoRec ( "," UpdateField )* ","? )? \| RecordFieldInit ( "," RecordFieldInit )* ( "," ".." )? ","?`. `BraceExpr` (anonymous structural records) stays strictly on `RecordFieldList` (no default-fill `..`). | `+0` / `+0` / `+0` |
| **D4** | `export use` module facades (`export use a.b.{C, D as E}`) | `TopItem ::= Vis? ( UseDecl \| ... )` | **Verified already covered** by `Vis? UseDecl` in `TopItem`. Wildcard `export use a.*` is banned syntactically (`UseItem` requires `Ident`), and `export use` inside `design` is rejected semantically at `P1.0` (`E-VIS-REEXPORT-IN-DESIGN`). | `+0` / `+0` / `+0` |
| **D5** | Implicit effect/error row tail in `fn` types (`fn(A) -> B ! ..E with ..Eff`) | `EffectAtom`, `ErrorAtom`, `PrimaryType` | Reconcile `EffectAtom` from `".." LowerIdent` to `".." UpperIdent` (Law 7 `UpperIdent` unification for all type/effect/error row variables). `ErrorAtom ::= ".." TypeRef \| TypeRef` already accepts both `".." UpperIdent` (`! ..E`) and qualified concrete error sum spreads (`! ..net.NetErr`). `PrimaryType` (`"fn" "(" TypeRefList? ")" ReturnClause? WithClause?`) already parses full row-polymorphic function types. | `+0` / `+0` / `+0` |
| **D6** | `Never` bottom type | `PrimaryType ::= Path TypeArgs?` | **Zero grammar change.** `Never` is a canonical `UpperIdent` exported by `std.prelude` and resolved in `P1.0` with subtyping `Never <: T` for all types `T`. | `+0` / `+0` / `+0` |

### 1.2 Formal `FIRST_2` / `FOLLOW_2` LL(2) Conflict-Freedom Proof for All M40 Deltas

1. **`BracketExpr` (`D1`):**
   - Upon entering `BracketExpr`, `LA(1) == "["`.
   - Inside `BracketBody?`:
     - `LA(1) == "]"` $\implies$ empty sequence literal `[]`.
     - `LA(1) == ":"` $\implies$ empty map literal `[:]` (note: `":"` is never in $\text{FIRST}(\text{Expr})$).
     - Otherwise parse leading `Expr`, then inspect `BracketTail?`:
       - `LA(1) == ":"` $\implies$ map literal `[k: v, ...]` (`":"` never occurs unenclosed inside `Expr`).
       - `LA(1) == ";"` $\implies$ repeat array literal `[val; N]` (`";"` never occurs unenclosed inside `Expr`).
       - `LA(1) == ","` $\implies$ sequence literal `[e1, e2, ...]`.
       - `LA(1) == "]"` $\implies$ 1-element sequence literal `[e1]`.
   - **Disjointness:** Strictly **LL(1)** after `"["` (and LL(1) from `PrimaryExpr` / `PrimaryNoRec` since `"["` starts no other primary expression). Works identically inside `if m == ["a": 1] { ... }` (`PrimaryNoRec`) with zero `{` ambiguity.

2. **`ByteStrLit`, `ByteCharLit`, `InterpStr` (`D2`):**
   - **Lexer DFA (P0.0, 2–3 bytes lookahead, zero backtracking):** Gift has no implicit juxtaposition operator, so `LowerIdent("b" | "br" | "x")` can never be immediately followed with zero whitespace by `"` or `'`, nor can `LowerIdent("br")` be followed by `#"`. Thus `b"..."`, `b"""..."""`, `br"..."`, `br#"..."#`, `b'c'`, and `x"..."` are lexically disjoint from `LowerIdent`.
   - **`InterpStr` inside `PrimaryNoRec`:** `StrStart` opens the lexer's brace-depth interpolation stack; `{` inside `"hello {x}"` is lexed as an interpolation expression delimiter and terminates at matching `}` before `StrEnd`, so it can never be mistaken for the opening `{` of a following `Block` in `if "hi {x}" == s { ... }`.
   - **`StaticLiteral` in `PatAtom` / `ConstAtom`:** Strictly excludes `InterpStr` at grammar level (`P0.5`), preventing runtime formatting expressions from entering pattern matching or compile-time constant expressions.

3. **`RecordLitBody` & `VariantInit` (`D3`):**
   - After `"{"` inside `RecordLitTail` or `VariantInit`:
     - `LA(1) == "}"` $\implies$ empty record literal `T {}`.
     - `LA(1) == ".."` and `LA(2) == "}"` $\implies$ all-default completion `T { .. }`.
     - `LA(1) == ".."` and `LA(2) != "}"` $\implies$ spread-first functional update `T { ..base, field: val }` (since `"}` is never in $\text{FIRST}(\text{ExprNoRec})$).
     - `LA(1) == LowerIdent` $\implies$ field initializer list `RecordFieldInit ( "," RecordFieldInit )*`; after each `","`:
       - `LA(1) == "}"` $\implies$ trailing comma.
       - `LA(1) == ".."` $\implies$ trailing default-fill `".."` followed by optional `","` and `"}"`.
       - `LA(1) == LowerIdent` $\implies$ next `RecordFieldInit`.
   - **Disjointness:** Strictly **LL(2)**, zero shift/reduce conflict, zero interference with `BraceExpr` (anonymous structural records never use `..` default-fill).

4. **`EffectAtom` & `PrimaryType` `fn(...)` (`D5`):**
   - In `EffectAtom`: `LA(1) == ".."` selects `".." UpperIdent`; `LA(1) ∈ {UpperIdent, LowerIdent}` selects `Path TypeArgs?`. Strictly **LL(1)**.
   - In `PrimaryType`: `LA(1) == "fn"` and `LA(2) == "("` selects function type (`fn(...) ReturnClause? WithClause?`), remaining LL(2)-disjoint from `FnDecl` (`LA(1) == "fn"`, `LA(2) == LowerIdent`) for panic-mode error recovery.
   - Inside `ParamList`, `WithClause` binds greedily to the innermost `fn(...)` type and terminates at `,` or `)` (`FOLLOW(Param)`).

### 1.3 Mechanical Closure Verification Certificate

The Section 2 EBNF block was mechanically checked by a Python CFG/closure validator:
- **Start Symbol:** `SourceFile`
- **Defined LHS Nonterminals:** `169` (0 duplicates)
- **Lexical Terminals:** `17` (`EOF`, `VIRTUAL_SEMI`, `UpperIdent`, `LowerIdent`, `IntLit`, `DecLit`, `DurationLit`, `BytesLit`, `ByteStrLit`, `ByteCharLit`, `StrLit`, `StrStart`, `StrPart`, `FmtColon`, `FmtSpec`, `StrEnd`, `CharLit`)
- **Undefined Nonterminals:** `0`
- **Unreachable / Unused Nonterminals:** `0`
- **Direct or Indirect Left-Recursion Cycles:** `0` (verified via nullable-first dependency graph cycle check)
- **Word Terminals:** `71` total = **30 Global Reserved Keywords** (`as, break, catch, continue, design, effect, else, export, fail, false, fn, for, handle, if, in, is, let, match, parallel, race, return, self, spec, true, type, use, var, when, while, with`) + **37 LL(2)-Disjoint Contextual Keywords** (`any, by, cases, coherent, compensate, conserves, const, decide, derive, dst, err, eventually, example, exists, expect, extern, forall, forbid, from, induction, init, must, on, opaque, out, pkg, property, rank, residual, simulate, smt, states, timeout, trust, unique, within, workspace`) + **3 `ExpectOutcome` Uppercase Constructors** (`Ok`, `Err`, `Halt`) + **1 Wildcard** (`_`).
- **`@` Token Count:** `0`.

---

## 2. Complete M40 Final Frozen Master EBNF (100% Closed, LL(2)/$O(N)$)

```ebnf
(* ========================================================================= *)
(* Pure Unified Gift v1.0 — M40 Final Frozen Master Closed EBNF (SSOT)       *)
(*   - 7 Top-Level Constructs: use, type, effect, fn, handle, spec, design   *)
(*   - 0 `@` Attributes (TokenKind::At deleted)                              *)
(*   - Exact 30 Global Reserved Keywords + 37 LL(2)-Disjoint Contextual      *)
(*   - 169 Productions, 17 Lexical Terminals, 100% Closed LL(2)/O(N)         *)
(*   - 0 undefined nonterminals, 0 unused nonterminals, 0 left recursion     *)
(* ========================================================================= *)

(* === 0. LEXICAL TERMINALS & VIRTUAL SEMICOLON === *)
(* Terminals produced by lexer (not expanded further):                       *)
(*   EOF, VIRTUAL_SEMI, UpperIdent, LowerIdent, IntLit, DecLit,              *)
(*   DurationLit, BytesLit, ByteStrLit, ByteCharLit,                         *)
(*   StrLit, StrStart, StrPart, FmtColon, FmtSpec, StrEnd, CharLit           *)

Semi            ::= ";" | VIRTUAL_SEMI
Ident           ::= UpperIdent | LowerIdent
IdentList       ::= Ident ( "," Ident )* ","?
Path            ::= Ident ( "." Ident )*
PathList        ::= Path ( "," Path )* ","?
BoolLit         ::= "true" | "false"
StaticLiteral   ::= IntLit | DecLit | DurationLit | BytesLit
                  | ByteStrLit | ByteCharLit | StrLit | CharLit | BoolLit
InterpStr       ::= StrStart InterpSeg* StrEnd
InterpSeg       ::= Expr ( FmtColon FmtSpec )? StrPart?
Literal         ::= StaticLiteral | InterpStr

(* === 1. SOURCE FILE & 7 TOP-LEVEL CONSTRUCTS === *)
SourceFile      ::= TopItem* EOF
TopItem         ::= Vis? ( UseDecl
                         | TypeDecl
                         | ( "extern" StrLit )? EffectDecl
                         | FnDecl
                         | "coherent"? HandleDecl
                         | SpecDecl
                         | DesignDecl
                         | ConstLetDecl )
                  | DecideDecl

Vis             ::= "export" ( "(" ( "pkg" | "workspace" ) ")" )?
ConstLetDecl    ::= "const" "let" Pat ( ":" TypeRef )? "=" ConstExpr Semi
DecideDecl      ::= "decide" StrLit Block

(* --- 1.1 use (Includes `export use` Re-Export Facades via `Vis? UseDecl`) --- *)
UseDecl         ::= "use" Ident UseCont Semi
UseCont         ::= "." ( Ident UseCont | "{" UseItem ( "," UseItem )* ","? "}" )
                  | "as" Ident
                  | (* empty *)
UseItem         ::= Ident ( "as" Ident )?

(* --- 1.2 type (Value-First Default + 3-Tier Opt-In Trailing `#N` Wire Tags) --- *)
TypeDecl        ::= "type" UpperIdent TypeParams? ( "as" StrLit )? "=" TypeBody
                    ( "when" PureExpr )? DeriveClause? Semi
DeriveClause    ::= "derive" "(" PathList ")"
TypeBody        ::= "opaque" TypeRef
                  | "{" RecordMember* "}"
                  | "|" ( SumArm ( "|" SumArm )* )?
                  | TypeRef
RecordMember    ::= "_" ( "#" IntLit ( "..=" IntLit )? | "as" StrLit ) Semi?
                  | Vis? LowerIdent ( "as" StrLit )? ":" TypeRef
                    ( "when" PureExpr )? ( "=" Expr )? ( "#" IntLit )? Semi?
SumArm          ::= ".."
                  | "_" ( "#" IntLit ( "..=" IntLit )? | "as" StrLit )
                  | UpperIdent ( "as" StrLit )? VariantPayload? ( "#" IntLit )?
VariantPayload  ::= "(" TypeRefList? ")" | "{" RecordMember* "}"

(* --- 1.3 effect (Signatures, Bundles, `!CPS`, `extern effect`, Assoc Consts) --- *)
EffectDecl      ::= "effect" UpperIdent TypeParams?
                    ( "=" EffectRow Semi
                    | ( ":" EffectBoundList )? ( "in" UpperIdent )? "{" EffectMember* "}" )
EffectBoundList ::= EffectBound ( "+" EffectBound )*
EffectBound     ::= "!" UpperIdent | Path TypeArgs?
EffectMember    ::= "const" UpperIdent ":" TypeRef ( "=" ConstExpr )? Semi
                  | "fn" LowerIdent TypeParams? "(" ParamList? ")"
                    ReturnClause? WithClause? ( Block | Semi )

(* --- 1.4 fn (Zero-Coloring, Bracketless `with`, Native `-> T ! E`, `const fn`) --- *)
FnDecl          ::= "const"? "fn" LowerIdent TypeParams? "(" ParamList? ")"
                    ReturnClause? WithClause? Block
WithClause      ::= "with" EffectRow
EffectRow       ::= EffectAtom ( "+" EffectAtom )*
EffectAtom      ::= ".." UpperIdent | Path TypeArgs?
ReturnClause    ::= "->" TypeRef ( "!" ErrorUnion )?
                  | "!" ErrorUnion
ErrorUnion      ::= ErrorAtom ( "|" ErrorAtom )*
ErrorAtom       ::= ".." TypeRef | TypeRef
ParamList       ::= Param ( "," Param )* ","?
Param           ::= "var"? LowerIdent ":" TypeRef ( "=" Expr )?

(* --- 1.5 handle (Top-Level Interpreters, Coherent Impls & SchemaLens) --- *)
HandleDecl      ::= "handle" TypeParams?
                    ( "for" Path TypeArgs?
                    | UpperIdent TypeParams? ( "(" ParamList? ")" )? "for" Path TypeArgs? )
                    WithClause? ( "by" "extern" StrLit StrLit Semi | "{" HandlerMember* "}" )
HandlerMember   ::= "const" UpperIdent ":" TypeRef "=" ConstExpr Semi
                  | FnDecl
                  | LetStmt

(* --- 1.6 design (Zone A State Machine & Persistent Entity Auto-Slice) --- *)
DesignDecl      ::= "design" UpperIdent TypeParams? ( "(" ParamList? ")" )?
                    ( "in" Path )? "{" DesignMember* "}"
DesignMember    ::= StatesDecl
                  | InitDecl
                  | Vis? ( UseDecl | DesignField | OnDecl | FnDecl | TypeDecl | SpecDecl )
DesignField     ::= "_" ( "#" IntLit ( "..=" IntLit )? | "as" StrLit ) Semi?
                  | "var"? LowerIdent ( "as" StrLit )? ":" TypeRef
                    ( "when" PureExpr )? ( "=" Expr )? ( "#" IntLit )? Semi?
StatesDecl      ::= "states" "{" StateNode* "}"
StateNode       ::= "_" "#" IntLit Semi?
                  | UpperIdent ( "{" RecordMember* "}" )? ( "#" IntLit )?
                    ( "->" UpperIdent ( "|" UpperIdent )* )? Semi?
InitDecl        ::= "init" "(" ParamList? ")" ReturnClause? WithClause? InitGuard* Block
InitGuard       ::= "when" ( "let" Pat "=" ExprNoRec | ExprNoRec ) ( "else" ExprNoRec )?
OnDecl          ::= "on" LowerIdent "(" ParamList? ")" ReturnClause?
                    FromClause? WithClause? WhenGuard* Block
FromClause      ::= "from" UpperIdent ( "|" UpperIdent )* "->" UpperIdent
WhenGuard       ::= "when" ( "let" Pat "=" ExprNoRec | ExprNoRec ) "else" ExprNoRec

(* --- 1.7 spec (Unified Laws, Refinements, Unit/Property Tests & DST Chaos) --- *)
SpecDecl        ::= "spec" UpperIdent? ( "(" ParamList? ")" )?
                    ( ( "for" | "on" ) Path )? "{" SpecClause* "}"
SpecName        ::= StrLit | Ident
SpecClause      ::= ( "when" | "must" | "forbid" ) LabeledSpecExpr Evidence? Semi
                  | "conserves" LabeledSpecExpr ( "residual" SpecExpr )? Evidence? Semi
                  | "eventually" LabeledSpecExpr ( "within" Expr )? Evidence? Semi
                  | "unique" LabeledSpecExpr ( "in" SpecExpr | "for" LowerIdent "in" SpecExpr ) Evidence? Semi
                  | "on" PathList OnOutcome? "{" SpecClause* "}"
                  | "example" SpecName ( "expect" ExpectOutcome )? SpecBlock
                  | "property" SpecName ( "cases" IntLit )? "forall"? "(" ParamList ")"
                    ( "when" SpecExpr )? ( "expect" ExpectOutcome )? SpecBlock
                  | "simulate" SpecName ( "(" NamedArgList? ")" )?
                    ( "with" ExprNoRecList )? SpecBlock
                  | FnDecl
                  | LetStmt
LabeledSpecExpr ::= StrLit ":" SpecExpr | SpecExpr
Evidence        ::= "by" ( "smt" NamedArgs?
                         | "induction" "(" IdentList ")"
                         | "rank" "(" SpecExpr ")"
                         | "dst" NamedArgs?
                         | "trust" NamedArgs )
OnOutcome       ::= "err" ( "(" LowerIdent ")" )? | "any"
ExpectOutcome   ::= "Ok" "(" Pat ")" | "Err" "(" Pat ")" | "Halt" | ExprNoRec
SpecBlock       ::= "{" SpecStmt* Expr? "}"
SpecStmt        ::= ExpectStmt | Stmt
ExpectStmt      ::= "expect" Expr Semi

(* === 2. TYPES, GENERICS & CONST EXPRESSIONS === *)
TypeParams      ::= "<" TypeParam ( "," TypeParam )* ","? ">"
TypeParam       ::= "const" UpperIdent ":" TypeRef
                  | Variance? UpperIdent ( ":" BoundList )?
Variance        ::= "out" | "in"
BoundList       ::= BoundAtom ( "+" BoundAtom )*
BoundAtom       ::= Path TypeArgs?

TypeRef         ::= PrimaryType "?"?
TypeRefList     ::= TypeRef ( "," TypeRef )* ","?
PrimaryType     ::= Path TypeArgs?                           (* includes `Never` from std.prelude *)
                  | "fn" "(" TypeRefList? ")" ReturnClause? WithClause?
                  | "(" TupleTypeItems? ")"
                  | "[" TypeRef ( ";" ConstExpr )? "]"
                  | "_"
TupleTypeItems  ::= TypeRef ( "," TypeRef )* ","?

TypeArgs        ::= "<" TypeArg ( "," TypeArg )* ","? ">"    (* atomic Gt lexer fusion *)
TypeArg         ::= "*"                                      (* existential typestate Design<*> *)
                  | AssocConstProj                           (* C::SCALE *)
                  | ConstExpr                                (* integer / literal / const expr *)
                  | TypeRef
AssocConstProj  ::= UpperIdent "::" UpperIdent

ConstExpr       ::= ConstAddExpr
ConstAddExpr    ::= ConstMulExpr ( ( "+" | "-" ) ConstMulExpr )*
ConstMulExpr    ::= ConstUnary ( ( "*" | "/" | "%" ) ConstUnary )*
ConstUnary      ::= ( "-" | "!" ) ConstUnary | ConstAtom
ConstAtom       ::= StaticLiteral | AssocConstProj | Path | "(" ConstExpr ")"

(* === 3. PATTERNS === *)
Pat             ::= PatOr ( "as" LowerIdent )?
PatList         ::= Pat ( "," Pat )* ","?
PatOr           ::= PatAtom ( "|" PatAtom )*
PatAtom         ::= "_"
                  | LowerIdent
                  | StaticLiteral ( ( ".." | "..=" ) StaticLiteral )?
                  | "." UpperIdent VariantPatPayload?
                  | Path VariantPatPayload?
                  | "(" PatList? ")"
                  | "{" RecordPatItems? "}"
                  | "[" SlicePatItems? "]"
VariantPatPayload ::= "(" PatList? ")" | "{" RecordPatItems? "}"
RecordPatItems  ::= ".."
                  | RecordPatField ( "," RecordPatField )* ( "," ".." )? ","?
RecordPatField  ::= LowerIdent ( ":" Pat )?
SlicePatItems   ::= SlicePatElem ( "," SlicePatElem )* ","?
SlicePatElem    ::= ".." LowerIdent? | Pat

(* === 4. BLOCKS & STATEMENTS === *)
Block           ::= "{" Stmt* Expr? "}"
Stmt            ::= LetStmt
                  | VarStmt
                  | ReturnStmt
                  | BreakStmt
                  | ContinueStmt
                  | WhenElseStmt
                  | Expr Semi
LetStmt         ::= "const"? "let" Pat ( ":" TypeRef )? "=" Expr
                    ( "else" Block | "compensate" Block )? Semi
VarStmt         ::= "var" LowerIdent ( ":" TypeRef )? "=" Expr Semi
ReturnStmt      ::= "return" Expr? Semi
BreakStmt       ::= "break" Expr? Semi
ContinueStmt    ::= "continue" Semi
WhenElseStmt    ::= "when" ( "let" Pat "=" ExprNoRec | ExprNoRec ) "else" Expr Semi

(* === 5. EXPRESSIONS (11-TIER PRATT HIERARCHY, ZERO LEFT RECURSION) === *)
(* PureExpr is syntactically Expr; purity is enforced semantically at P2.0. *)
PureExpr        ::= Expr

(* SpecExpr extends Expr with LL(2)-disjoint `forall`/`exists` quantifiers. *)
SpecExpr        ::= ( "forall" | "exists" ) QuantBinder ( "," QuantBinder )* "." SpecExpr
                  | Expr
QuantBinder     ::= LowerIdent ":" TypeRef

Expr            ::= LambdaExpr | AssignExpr
ExprList        ::= Expr ( "," Expr )* ","?
LambdaExpr      ::= LambdaParams "=>" Expr
LambdaParams    ::= LowerIdent | "(" LambdaParamList? ")"
LambdaParamList ::= LambdaParam ( "," LambdaParam )* ","?
LambdaParam     ::= LowerIdent ( ":" TypeRef )?

(* Tier 11: Assignment (`=`) & Spec Implication (`==>`) *)
AssignExpr      ::= ImpliesExpr ( "=" Expr )?
ImpliesExpr     ::= CatchExpr ( "==>" ImpliesExpr )?

(* Tier 10: `catch`, `??`, `||`, `&&` *)
CatchExpr       ::= CoalesceExpr ( "catch" ( "{" MatchArm* "}" | Pat "=>" Expr ) )*
CoalesceExpr    ::= LogicalOrExpr ( "??" LogicalOrExpr )*
LogicalOrExpr   ::= LogicalAndExpr ( "||" LogicalAndExpr )*
LogicalAndExpr  ::= CompareExpr ( "&&" CompareExpr )*

(* Tier 9: Comparison *)
CompareExpr     ::= BitOrExpr ( ( "==" | "!=" | "<" | "<=" | ">" | ">=" ) BitOrExpr )?

(* Tier 8: Bitwise (`|`, `^`, `&`, `<<`, `>>`) *)
BitOrExpr       ::= BitXorExpr ( "|" BitXorExpr )*
BitXorExpr      ::= BitAndExpr ( "^" BitAndExpr )*
BitAndExpr      ::= ShiftExpr ( "&" ShiftExpr )*
ShiftExpr       ::= PipeExpr ( ( "<<" | ">>" ) PipeExpr )*

(* Tier 7: Pipeline (`|>`) *)
PipeExpr        ::= RangeExpr ( "|>" RangeExpr )*

(* Tier 6: Ranges (`..`, `..=`) *)
RangeExpr       ::= AddExpr ( ( ".." | "..=" ) AddExpr )?

(* Tier 5 & 4: Additive (`+`, `-`, `+?`, `-?`) & Multiplicative (`*`, `/`, `%`, `*?`, `/?`, `%?`) *)
AddExpr         ::= MulExpr ( ( "+" | "-" | "+?" | "-?" ) MulExpr )*
MulExpr         ::= CastExpr ( ( "*" | "/" | "%" | "*?" | "/?" | "%?" ) CastExpr )*

(* Tier 3: Cast (`as`) & Pattern Narrowing (`is`) *)
CastExpr        ::= UnaryExpr ( "as" TypeRef | "is" Pat )*

(* Tier 2: Unary (`-`, `!`, `fail`) *)
UnaryExpr       ::= ( "-" | "!" ) UnaryExpr
                  | "fail" Expr
                  | PostfixExpr

(* Tier 1: Postfix (`.field`, `.0`, `<T>`, `(args)`, `[idx]`, `?`) *)
PostfixExpr     ::= PrimaryExpr PostfixOp*
PostfixOp       ::= "." ( LowerIdent | IntLit )
                  | TypeArgs                                 (* O(N) via failed_lt + split FOLLOW *)
                  | "(" ArgList? ")"
                  | "[" Expr "]"
                  | "?"

(* Arguments & Named Arguments (UNIFIED ON `:` — `G-M36-01`) *)
ArgList         ::= Arg ( "," Arg )* ","?
Arg             ::= ( LowerIdent ":" )? ( "var" PlaceExpr | Expr )
PlaceExpr       ::= LowerIdent ( "." LowerIdent | "[" Expr "]" )*
NamedArgs       ::= "(" NamedArgList? ")"
NamedArgList    ::= NamedArg ( "," NamedArg )* ","?
NamedArg        ::= LowerIdent ":" Expr

(* Primary Expressions (Full `Expr`, allowing `RecordLit`) *)
PrimaryExpr     ::= Literal
                  | "self"
                  | "_"                                      (* 1-level placeholder lambda atom *)
                  | "." UpperIdent VariantInit?              (* leading-dot enum shorthand *)
                  | Path TypeArgs? RecordLitTail?            (* variable, path, or Typed RecordLit *)
                  | "(" ExprList? ")"
                  | BracketExpr                              (* [], [:], [e..], [k: v..], [val; N] *)
                  | BraceExpr                                (* Block | AnonRecord | RecordUpdate *)
                  | IfExpr
                  | MatchExpr
                  | WhileExpr
                  | ForExpr
                  | WithExpr
                  | ParallelExpr
                  | RaceExpr
                  | DecideDecl

BracketExpr     ::= "[" BracketBody? "]"
BracketBody     ::= ":"                                      (* EmptyMapLit: [:] *)
                  | Expr BracketTail?
BracketTail     ::= ":" Expr ( "," Expr ":" Expr )* ","?     (* MapLit: [k: v, ...] *)
                  | ";" ConstExpr                            (* RepeatArrayLit: [val; N] *)
                  | "," ( Expr ( "," Expr )* ","? )?         (* SeqLit: [e1, e2, ...] *)

VariantInit     ::= "(" ArgList? ")"
                  | "{" RecordLitBody? "}"                   (* supports .Http { host: "x", .. } *)
RecordLitTail   ::= "{" RecordLitBody? "}"
RecordLitBody   ::= ".." ( ExprNoRec ( "," UpdateField )* ","? )?
                  | RecordFieldInit ( "," RecordFieldInit )* ( "," ".." )? ","?
BraceExpr       ::= "{" ".." ExprNoRec ( "," UpdateField )* ","? "}"
                  | "{" RecordFieldList "}"                  (* LL(2): LowerIdent ":" or LowerIdent "," *)
                  | Block
RecordFieldList ::= RecordFieldInit ( "," RecordFieldInit )* ","?
RecordFieldInit ::= LowerIdent ( ":" Expr )?
UpdateField     ::= UpdatePath ":" Expr
UpdatePath      ::= UpdateRoot UpdateSeg*
UpdateRoot      ::= LowerIdent | "." IntLit
UpdateSeg       ::= "." LowerIdent | "." IntLit | "[" Expr "]"

(* Control-Flow & Concurrency Expressions *)
IfExpr          ::= "const"? "if" ( "let" Pat "=" ExprNoRec | ExprNoRec ) Block
                    ( "else" ( IfExpr | Block ) )?
MatchExpr       ::= "match" ExprNoRec "{" MatchArm* "}"
MatchArm        ::= Pat ( "when" PureExpr )? "=>" Expr ","?
WhileExpr       ::= "while" ( "let" Pat "=" ExprNoRec | ExprNoRec ) Block
ForExpr         ::= "const"? "for" Pat "in" ExprNoRec Block
WithExpr        ::= "with" ScopeItem ( "," ScopeItem )* ","? Block
ScopeItem       ::= ExprNoRec ( "as" LowerIdent )?
ParallelExpr    ::= "parallel" ( "(" NamedArgList ")" "for" Pat "in" ExprNoRec Block
                               | "{" ExprList? "}" )
RaceExpr        ::= "race" "{" RaceArm ( "," RaceArm )* ","? "}"
RaceArm         ::= "timeout" "(" Expr ")" "=>" Expr
                  | "let" Pat "=" Expr "=>" Expr
                  | Expr ( "=>" Expr )?

(* === 6. HEADER-SAFE EXPRESSION STRATUM (`ExprNoRec`, NO `RecordLitTail`) === *)
(* Identical Pratt precedence to `Expr`, except `PrimaryNoRec` omits          *)
(* `RecordLitTail` so `{` always opens the following `Block`.                *)
ExprNoRecList   ::= ExprNoRec ( "," ExprNoRec )* ","?
ExprNoRec       ::= NRCoalesceExpr ( "catch" Pat "=>" ExprNoRec )*
NRCoalesceExpr  ::= NROrExpr ( "??" NROrExpr )*
NROrExpr        ::= NRAndExpr ( "||" NRAndExpr )*
NRAndExpr       ::= NRCompareExpr ( "&&" NRCompareExpr )*
NRCompareExpr   ::= NRBitOrExpr ( ( "==" | "!=" | "<" | "<=" | ">" | ">=" ) NRBitOrExpr )?
NRBitOrExpr     ::= NRBitXorExpr ( "|" NRBitXorExpr )*
NRBitXorExpr    ::= NRBitAndExpr ( "^" NRBitAndExpr )*
NRBitAndExpr    ::= NRShiftExpr ( "&" NRShiftExpr )*
NRShiftExpr     ::= NRPipeExpr ( ( "<<" | ">>" ) NRPipeExpr )*
NRPipeExpr      ::= NRRangeExpr ( "|>" NRRangeExpr )*
NRRangeExpr     ::= NRAddExpr ( ( ".." | "..=" ) NRAddExpr )?
NRAddExpr       ::= NRMulExpr ( ( "+" | "-" | "+?" | "-?" ) NRMulExpr )*
NRMulExpr       ::= NRCastExpr ( ( "*" | "/" | "%" | "*?" | "/?" | "%?" ) NRCastExpr )*
NRCastExpr      ::= NRUnaryExpr ( "as" TypeRef | "is" Pat )*
NRUnaryExpr     ::= ( "-" | "!" ) NRUnaryExpr | NRPostfixExpr
NRPostfixExpr   ::= PrimaryNoRec PostfixOp*
PrimaryNoRec    ::= Literal
                  | "self"
                  | "_"
                  | "." UpperIdent ( "(" ArgList? ")" )?     (* no `{ ... }` variant payload *)
                  | Path TypeArgs?                           (* NO `RecordLitTail`! *)
                  | "(" ExprList? ")"                        (* `(...)` re-enters full `Expr` *)
                  | BracketExpr
```

---

## 3. Exhaustive Class A (v1.0 Irreversible) Completeness Matrix (A1–A18)

A **Class A** language decision is one whose syntax, typing, evaluation, binary wire format, or soundness invariant **cannot be changed after v1.0 ships without breaking user source code or persisted artifacts**. Below is the exhaustive 18-dimension closure audit proving **0 open Class A defects** across the entire Gift v1.0 specification.

### 3.1 Master Class A Closure Summary Table (A1–A18)

| ID | Irreversible Dimension | Frozen v1.0 Contract (SSOT) | Authoritative Docs & ADRs | Verification / Proof | Open Defects |
| :-: | :--- | :--- | :--- | :--- | :---: |
| **A1** | **Lexical, Unicode & ASI** | UTF-8 + Unicode 16.0.0 NFC/Bidi rejection; nestable `/* */`, `//`/`///`/`//!`; exact 17 terminals; single-pass DFA; deterministic newline `VIRTUAL_SEMI` (ASI) with zero continuation ambiguity. | `37_`, `55_`, `61_`, `66_`; `ADR-053`, `ADR-073`, `ADR-085` | Single-pass DFA proof + Red-Green `TriviaMap` round-trip | **0** |
| **A2** | **Grammar, Precedence & Recovery** | 7 constructs, 0 `@`, 30 global + 37 contextual keywords, 169-production closed LL(2)/$O(N)$ EBNF, 11-tier Pratt hierarchy, `ExprNoRec` header stratum, 6-bitset panic-mode recovery. | `37_`, `38_`, `55_`, `81_`; `ADR-054`, `ADR-073` | Mechanical closure (0 undef, 0 unused, 0 left-rec) + `FIRST_2`/`FOLLOW_2` | **0** |
| **A3** | **Naming, Hygiene & Scopes** | Law 7 strict partition (`UpperIdent` = types/effects/variants/type & row params/const params; `LowerIdent` = values/fields/fns/modules); lexical block scoping; zero implicit shadowing of `self`/cmd in `design`. | `37_`, `48_`, `64_`; `ADR-053`, `ADR-065`, `ADR-083` | `P1.0` deterministic resolver + Salsa 2022 4-hash cutoff | **0** |
| **A4** | **Types, ADTs, Recursion & 3-Zone Ownership** | Value-first nominal records & tagged sums; Zone B compiler auto-indirection (`Arc`/Perceus `CowArc`) for recursive ADTs; Zone A zero-alloc `BoundedArena<T, N>` + `Idx<T>`; MVS-2A `var` exclusive-place borrow model. | `03_`, `20_`, `39_`, `50_`, `60_`, `65_`; `ADR-005`, `ADR-084` | Soundness in $\lambda_{\text{Gift}}$ v2 + `T_a..T_e` `rustc` NLL lowering proof | **0** |
| **A5** | **Generics, Const Generics, Units & Coherence** | Zero-turbofish `f<T>(x)` ($O(N)$ `failed_lt`); const generics (`const N: Usize`); $\mathbb{Z}^k$ SI/currency dimension solver (`Qty<D, S>`); trait-free coherent `handle` polymorphism + Ordered Covered-Type orphan rule. | `15_`, `31_`, `39_`, `40_`, `49_`, `56_`; `ADR-045`, `ADR-056`, `ADR-074` | Level-HM + $\mathbb{Z}^k$ Abelian group decidability + global coherence | **0** |
| **A6** | **Subtyping, Variance & Existentials** | Declaration-site `out`/`in` variance checked structurally; `var` fields/params strictly invariant (closing ACI-union unsoundness); `Design<*>` Skolemized existential unpacking; `Never <: T` universal bottom. | `69_`, `81_`; `ADR-088` | Formal preservation proof for `var` invariance & Skolem escape ban | **0** |
| **A7** | **Effect System & Implicit HOF Polymorphism** | Bracketless `with E1 + E2`; effect bundles (`effect DbTx = Db + Tx`); implicit effect & error row polymorphism on HOFs (`fn(A) -> B ! ..E with ..Eff`); zero-cost monomorphized evidence passing (`!CPS` marker). | `30_`, `39_`, `49_`, `64_`; `ADR-055`, `ADR-066`, `ADR-083` | Principal row unification + De Bruijn `GFI1 v2` canonical encoding | **0** |
| **A8** | **Errors (`! E`), ACI Unions & Propagation** | Native `-> T ! E1 \| E2` ACI error unions (commutative, associative, idempotent); `fail`, `catch`, `?` widening; `..SubErr` sum spreading; 24-byte `CoreErr` ABI; zero unchecked exceptions. | `30_`, `39_`, `50_`, `64_`, `67_`; `ADR-055`, `ADR-083`, `ADR-086` | ACI row solver completeness + exhaustive `catch` checking | **0** |
| **A9** | **Optionals (`T?`), Unified `?` & `??`** | `T?` canonical shorthand for `Option<T>`; unified postfix `?` works on both `Result` (`T ! E`) and `Option<T>` (`T?`); single crisp `Option<T> ?? T -> T` signature; `let Pat = e else { diverge }` requires `Never`. | `30_`, `67_`; `ADR-086` | Desugaring equivalence + `E-TYP-LET-ELSE-MUST-DIVERGE` | **0** |
| **A10** | **Defaults & Functional/Nested Updates** | Default field expressions on nominal records & enum record variants; trailing `..` and `{ .. }` default-fill; spread-first `{ ..old, a.b[i]: v }` nested MVS-2A updates; anonymous structural records forbid default-fill. | `33_`, `67_`; `ADR-086` | LL(2) `RecordLitBody` proof + deterministic left-to-right field eval | **0** |
| **A11** | **Literals, Maps, Bytes & Formatting** | Exact base-10 `DecLit`, `DurationLit`, `BytesLit` (`10KB`), `ByteStrLit` (`b"..."`, `br#"..."#`, `x"..."`), `ByteCharLit` (`b'c'`); `[k: v]`/`[:]`/`[val; N]`/`[e1, e2]` (`BracketExpr`); compile-time typed `{expr:spec}` formatting. | `37_`, `61_`, `66_`; `ADR-053`, `ADR-085` | `QF_LIA` capacity proof for Zone A `BoundedMap`/`BoundedBytes` + 0 runtime format panics | **0** |
| **A12** | **Evaluation Order & Closure Captures** | Strict left-to-right call-by-value across args, tuple/record/collection elements, binary ops, and `\|>` pipes; short-circuit `&&`/`\|\|`/`??`; Pratt `x => expr` closures capture by value/borrow per MVS-2A with zero-hidden-heap Zone A check. | `20_`, `39_`, `41_`, `60_`, `64_`; `ADR-055`, `ADR-083` | Operational big-step determinism in $\lambda_{\text{Gift}}$ v2 + `GFTREC01` replay parity | **0** |
| **A13** | **Equality, Ordering & Exact Numerics** | Structural `Eq`/`Ord`/`Hash` via `derive(...)` (zero silent float NaN ordering); IEEE-754 `F64` segregated from financial `Dec` (`I256` single-rounding); checked `+` traps/proves no overflow, `+?`/`-?`/`*?`/`/?`/`%?` return `! ArithErr`. | `29_`, `31_`, `40_`, `61_`; `ADR-056`, `ADR-078` | Zero-`unsafe` `I256` proof + SMT overflow discharge (`P2.0`) | **0** |
| **A14** | **Control Flow, `Never` & Totality** | Expression-oriented `if`/`match`/`while`/`for` (`while true` replaces deleted `loop`); `for` lowers to total `BoundedFold` in Zone A; `return`/`break`/`continue`/`fail` all have type `Never` with `Never <: T` coercion. | `33_`, `41_`, `67_`; `ADR-047`, `ADR-057`, `ADR-086` | Zone A totality/termination proof + `M0-ANF` bounded loop lowering | **0** |
| **A15** | **Const Init (`P3.75`) & Pattern Matching** | Acyclic deterministic `const let`/`const fn` evaluation on `GFVM1` (`P3.75`) with zero ambient I/O; Maranget decision-tree exhaustiveness & redundancy checking, `Pat as x`, or-patterns, slice `..rest`, `when` guards, `is` smart-narrowing. | `33_`, `43_`, `53_`; `ADR-059`, `ADR-070` | Deterministic `GFVM1` fuel-bounded const eval + Maranget matrix completeness | **0** |
| **A16** | **Modules, Prelude, `main()` & SemVer** | 4-tier visibility (`private`, `export(pkg)`, `export(workspace)`, `export`); `export use` canonical facades (0 wildcards); frozen minimal `std.prelude` (incl. `Never`); canonical `fn main()` exit/signal contract; `GFI1 v2` binary ABI & SemVer compatibility rules. | `14_`, `16_`, `48_`, `52_`, `68_`; `ADR-044`, `ADR-065`, `ADR-087` | `GFI1 v2` diamond-alias canonicalization + 3-tier opt-in `#N` wire-tag evolution | **0** |
| **A17** | **FFI & Zone C Firewall** | `extern "C"` / `extern effect` / `handle ... by extern` explicit boundaries; Zone C panic/unwind catch-wall; `#[repr(C)]` flat POD ABI; zero `unsafe` in Zone A/B; supply-chain effect-budget firewall in `gift.lock` v2. | `23_`, `47_`, `50_`, `63_`; `ADR-064`, `ADR-067`, `ADR-080` | Effect-capability confinement + Zone C FFI boundary soundness | **0** |
| **A18** | **Typestate, `PersistedCps`, Concurrency, `spec` & Wall 2** | `design` typestate machines (`states`, `init`, `on ... from A -> B`); `PersistedCps` (`GSP2` MAC-authenticated crash ledger across `parallel`/`race`/`compensate`); unified 9-clause `spec` + `by` evidence (`smt`/`induction`/`rank`/`dst`/`trust`); linear Wall 2 `GFC1 v2` checker ($\le 2{,}200$ LOC). | `04_`, `34_`, `35_`, `41_`, `42_`, `51_`, `57_`, `58_`, `70_`, `71_`; `ADR-089`, `ADR-090` | `PersistedCps` crash-idempotence theorem + `spec` 8-class desugaring equivalence + Wall 2 TCB audit | **0** |

---

### 3.2 Detailed Dimension-by-Dimension Closure Verification (A1–A18)

- **A1 (Lexical & ASI):** All 17 lexer terminals are produced by a single-pass deterministic DFA with zero backtracking. Bidi control characters (`U+202A..U+202E`, `U+2066..U+2069`) are rejected outside explicit `\u{...}` escapes (`E-LEX-BIDI`). Newline `VIRTUAL_SEMI` suppression follows the frozen token-pair matrix in Doc 37 §4, guaranteeing identical ASTs under `gift fmt`.
- **A2 (Grammar & Precedence):** Locked in Section 2 of this document (169 productions, 0 undefined, 0 unused, 0 left-recursion cycles). All 11 expression tiers plus `ExprNoRec` are strictly stratified; named arguments are 100% unified on `:` (`G-M36-01`).
- **A3 (Naming & Hygiene):** Law 7 (`UpperIdent` vs `LowerIdent`) is now 100% exception-free across the entire grammar after reconciling `EffectAtom ::= ".." UpperIdent` in M39/M40.
- **A4 (Types, ADTs & 3-Zone Ownership):** Zone B recursive ADTs (e.g., JSON, ASTs) require zero manual `Box` syntax thanks to compiler-inserted `CowArc` indirection (Doc 65), while Zone A remains strictly zero-allocation via `BoundedArena<T, N>` and typed `Idx<T>` handles with `QF_LIA` bounds checks.
- **A5 (Generics, Const Generics, Units & Coherence):** Generic instantiation uses `<T>` everywhere with zero `::<T>` turbofish (`O(N)` `failed_lt` memoization). Coherent `handle` lookup obeys the Ordered Covered-Type orphan rule so cross-package diamond builds can never produce conflicting dictionaries.
- **A6 (Subtyping, Variance & Existentials):** Mutable `var` places are strictly invariant even under ACI error/sum subtyping (blocking covariant heap-pollution attacks, Doc 69). `Design<*>` existential typestates unpack to fresh Skolem state types that cannot escape their `match` arm. `Never <: T` holds universally across expressions, `??`, `if`/`match` arms, and `let ... else`.
- **A7 (Effects & Implicit HOF Polymorphism):** Writing `fn map<A, B>(xs: Vec<A>, f: fn(A) -> B) -> Vec<B>` automatically generalizes over implicit row variables `! ..E with ..Eff` (Doc 64), eliminating function coloring while preserving exact static effect tracking and zero-vtable monomorphization.
- **A8 (Errors & ACI Unions):** Error unions form a free semilattice (ACI: `A | B == B | A`, `A | A == A`) with automatic widening on `?` and exact `catch` exhaustiveness. `CoreErr` has a frozen 24-byte layout across all 4 backends.
- **A9 (Optionals & Unified `?`):** `T?` is syntactic sugar for `Option<T>`. Postfix `?` unwraps both `T ! E` and `T?` (short-circuiting to `None` in `-> U?` functions or converting via `.ok_or(err)?` in `-> U ! E` functions), while `??` strictly has signature `Option<T> ?? T -> T` (with `Never <: T` allowing `opt ?? fail ...` and `opt ?? return ...`).
- **A10 (Defaults & Partial Updates):** Nominal records and enum record variants support default field values evaluated left-to-right at call/construction sites, completed explicitly via trailing `..` (`Config { host: "x", .. }`, `Config { .. }`) so omitted fields are never silently defaulted by accident. Deep updates (`{ ..cfg, retry.max: 5 }`) lower to MVS-2A in-place mutation when uniquely owned.
- **A11 (Literals, Maps, Bytes & Formatting):** `[k: v]` and `[:]` resolve the brace-collision trap cleanly inside `BracketExpr`. `b"..."`, `br#"..."#`, `x"..."`, and `b'c'` default to Zone-A-native `[U8; N]` / `U8` and are valid pattern/const atoms (`StaticLiteral`). `{expr:spec}` is parsed and type-checked at `P1.0` with zero runtime format-string parser.
- **A12 (Evaluation Order & Closures):** Left-to-right call-by-value is frozen across all expression forms, guaranteeing deterministic side-effect ordering and bit-for-bit `SimRuntime` / `GFTREC01` replay parity. Closures (`x => expr`) capture minimally under MVS-2A; Zone A closures reject escaping heap captures statically.
- **A13 (Equality, Ordering & Numerics):** Financial math uses exact `Dec` (`I256` single-rounding, zero `unsafe`, Doc 61) and `Qty<D, S>` dimensional types; floating-point `F64` is explicit and never silently coerces to `Dec` or participates in total `Ord` without an explicit comparator. Standard arithmetic proves no overflow or traps deterministically; `+?`/`-?`/`*?`/`/?`/`%?` explicitly propagate `! ArithErr`.
- **A14 (Control Flow & `Never`):** `while true` unifies infinite loops without a `loop` keyword; `for` over bounded ranges/collections lowers to total `BoundedFold` in Zone A; every diverging statement/expression (`return`, `break`, `continue`, `fail`, exhaustive `match` on `Never`) types as `Never`.
- **A15 (Const Init & Patterns):** `const let` / `const fn` initialize in strict topological dependency order with cycle rejection (`E-CONST-CYCLE`) and deterministic `GFVM1` fuel bounds (`P3.75`). Pattern matching compiles via Maranget's algorithm with 100% exhaustiveness and unreachable-arm diagnostics (`E-PAT-NON-EXHAUSTIVE`, `W-PAT-UNREACHABLE`).
- **A16 (Modules, Prelude, `main()` & SemVer):** `std.prelude` is minimal and frozen (core primitives, `Option`/`Result`/`Never`, `Vec`/`Map`/`Set`/`Str`/`Bytes`, `Bounded*` Zone A core types, zero ambient I/O effects). `fn main()` supports pure, fallible (`! E`), and effectful (`with Cli + Net + ...`) signatures with deterministic exit codes and `SIGTERM` cooperative shutdown. `export use` aliases canonicalize in `GFI1 v2` for diamond-safe SemVer evolution.
- **A17 (FFI & Zone C Firewall):** All foreign calls cross `extern "C"` or `extern effect` with explicit capability tokens (`Ffi` effect), zero raw pointers in Zone A/B, mandatory unwind catch-walls at Zone C boundaries, and `gift.lock` v2 effect-budget auditing.
- **A18 (Typestate, `PersistedCps`, Concurrency, `spec` & Wall 2):** `design` typestates enforce valid transitions statically; `PersistedCps` checkpoints `parallel`/`race`/`compensate` branches into an HMAC-authenticated `GSP2` crash ledger ensuring at-most-once compensation and replay idempotence (Doc 70); all 8 classes of `spec` clauses desugar totally into Core $\lambda_{\text{Gift}}$ v2 (Doc 71) and emit `GFC1 v2` proof certificates verified by the $\le 2{,}200$-LOC Wall 2 `{syn, sha2}` TCB.

---

## 4. v1.0 Irreversible Freeze Gate & Post-v1.0 Additive Boundary

### 4.1 Permanently Frozen at `v1.0.0-spec-lock` (Class A)
- The 169-production EBNF in Section 2 (`APPENDIX_A_FROZEN_EBNF.ebnf`), 7 top-level constructs, 30 global keywords, 0 `@` attributes, and 11-tier Pratt precedence.
- Core typing, variance (`var` invariance), ACI error unions, implicit HOF row polymorphism, `Never <: T`, `T?` / `?` / `??`, strict left-to-right evaluation, and `std.prelude` exports.
- Wire and binary contracts: `GFI1 v2` (208-byte header), `GFC1 v2` (Wall 2 certificate DAG), `GSP2` (persisted CPS ledger), `GFTREC01` (DST replay trace), `GFVM1` (16-byte const/oracle ISA), and 24-byte `CoreErr`.

### 4.2 Safely Additive / Swappable Post-v1.0 (Class B — Zero Breaking Changes)
- Additional `std.*` library functions, methods, and new opt-in modules outside `std.prelude`.
- Additional Wall 1 proof backends / SMT solver heuristics (as long as emitted certificates conform to `GFC1 v2`).
- Compiler backend codegen upgrades (direct LLVM/Cranelift/C23/Wasm optimizations behind the frozen `GFIR1` / `M0-ANF` boundary).
- Additional `derive(...)` macros, lints, LSP code actions, and `gift fmt` non-AST-changing layout refinements.

### 4.3 Final Sign-Off
All **18 Class A irreversible language dimensions (A1–A18)** are **CLOSED (0 open defects)**, all **25 Supreme Audit Constitution laws** pass without exception, and the **169-production M40 Final Frozen Master EBNF** in Section 2 is certified ready for direct extraction into `APPENDIX_A_FROZEN_EBNF.ebnf` by `build_spec_zip_m40.py`.
