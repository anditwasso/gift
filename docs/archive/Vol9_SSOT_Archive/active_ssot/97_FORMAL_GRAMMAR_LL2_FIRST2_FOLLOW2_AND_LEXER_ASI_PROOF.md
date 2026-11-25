# 97. Gift v1.0 Deepest Class A Formalization (Track 7): Formal Lexer Automaton, Two-Sided ASI, Exhaustive `FIRST₂`/`FOLLOW₂` Disjointness & Lossless Round-Trip Proofs

> **Document ID:** `97_FORMAL_GRAMMAR_LL2_FIRST2_FOLLOW2_AND_LEXER_ASI_PROOF.md`  
> **Milestone:** Milestone 42 — Deepest Class A Formalization, Track 7 (**Pure Design & Formal Math Only — Zero Rust Implementation**, Law 2)  
> **Target Grammar (SSOT):** `APPENDIX_A_FROZEN_EBNF.ebnf` (M40 Final Frozen Master Closed EBNF: **169 productions**, **17 lexical terminals**, **30 global reserved keywords**, **37 LL(2)-disjoint contextual keywords**, **7 top-level constructs**, **0 `@` tokens**, **0 undefined/unused nonterminals**, **0 left-recursion cycles**)  
> **Authoritative Cross-References:** `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md`, `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md`, `55_ENGINEERING_DETAIL_PARSER_RECOVERY_TRIVIA_AND_FORMATTER_AST.md`, `66_V1_LOCK_LITERALS_COLLECTIONS_MAPS_BYTES_AND_FORMATTING.md`, `80_V1_LOCK_EXTERN_FFI_SURFACE_AND_PANIC_FIREWALL.md`, `81_V1_LOCK_FINAL_EBNF_SYNC_AND_COMPLETE_CLASS_A_MATRIX.md`, `87_CLASS_A_STRING_UNICODE_GRAPHEME_AND_SOURCE_ENCODING_CONTRACT.md`  
> **Constitutional Budget:** **`+0` global keywords** (30) · **`+0` contextual keywords** (37) · **`+0` `@` tokens** (0) · **`+0` top-level constructs** (7) · **`+0` EBNF productions** (169) · **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB** (Law 12)

---

## 0. Formal Proof Index & Verification Certificate

This document supplies the complete, zero-hand-waving mechanical proofs for Gift v1.0's lexical analyzer (`P0.0`), Two-Sided Automatic Semicolon Insertion (ASI), LL(2)+$O(N)$ recursive-descent/Pratt parser (`P0.5`), and canonical Wadler-Lindig formatter (`gift fmt`). Every theorem is proved directly against the frozen 169-production grammar `APPENDIX_A_FROZEN_EBNF.ebnf`.

| ID | Formal Result | Scope / Target | Complexity / Guarantee |
| :-: | :--- | :--- | :--- |
| **T1** | **Single-Pass Bounded-Stack Lexer Determinism** | $\mathcal{M}_{\text{lex}}$ (`/* */`, `interp_stack`, `r#"..."#`, `"""..."""`, `b"..."`/`br"..."`/`x"..."`, `E-LEX-BIDI`, atomic `Gt`, `DecLit`) | Strictly $O(|s|)$ time, zero backtracking, bounded stack $\le D_{\max}$ |
| **T2** | **Two-Sided ASI Determinism & Multiline Safety** | Closed-form $\mathsf{InsertVirtualSemi}(C, t_{\text{prev}}, t_{\text{next}}, t_{\text{next}+1})$ | 100% deterministic; preserves multiline `\|>`, `.method`, `when`, `else`, `catch`, binary ops; kills JS/Go footguns |
| **T3** | **Zero-Turbofish `<T>` Linear-Time Disambiguation** | `f<T>(x)` vs `a < b, c > d` (`failed_lt` + split `FOLLOW_TYPE_ARGS`) | Strictly $\le 2N = O(N)$ total speculative work across any file |
| **T4** | **LL(2) Disjointness of Collection, Brace & Dot Forms** | Branches 2–4: `[k: v]`/`[:]`/`[]`, `{ a: 1, .. }` vs `{ ..old, a.b: 2 }` vs `Block`, `.Variant` vs `e.field` | Pairwise disjoint $\mathsf{LA}_2$ sets; zero shift/reduce conflicts |
| **T5** | **Linear-Time Lambda & Keyword Partition Disjointness** | Branches 5–6: `x => e` / `(x, y) => e` / `(x)`; 30 global + all 37 contextual keywords | Strictly LL(2) + $O(N)$ flat paren-list check; 37/37 contextual words proven disjoint |
| **T6** | **Multi-Role Punctuation, Signatures & Narrowing Disjointness** | Branches 7–9: 5-role `\|`, `-> T ! E with Eff` vs `-> T`, `is` narrowing vs comparison | 100% mode-stratified; pairwise disjoint $\mathsf{FIRST}_2$/$\mathsf{FOLLOW}_2$ |
| **T7** | **Modifier, FFI & `spec` Clause Disjointness** | Branches 10–12: `const let`/`let`/`var`, `extern "c"`/`extern effect`, 12 `spec` clauses + `by` evidence | Strictly LL(1)/LL(2) disjoint; zero ambiguity with `LowerIdent` |
| **T8** | **Lossless AST Round-Trip Theorem** | $\mathsf{ast}(\mathsf{parse\_cst}(\mathsf{fmt}(s))) \equiv_{\text{norm}} \mathsf{ast}(\mathsf{parse\_cst}(s))$ and $\mathsf{parse}(\mathsf{fmt}(A, T)) = (A, T)$ | 100% AST-preserving & `TriviaMap`-bijective |
| **T9** | **Strict Formatter Idempotency** | $\forall s \in \mathcal{S}_{\text{valid}},\; \mathsf{fmt}(\mathsf{fmt}(s)) = \mathsf{fmt}(s)$ | Byte-identical fixed point in 1 pass; zero width oscillation |
| **T10** | **Zero Column Alignment & $O(1)$ Diff Locality** | Wadler-Lindig `Doc` algebra without `Align` | 0 sibling-line churn under single-line edits |

---

## Part 1: Formal Lexer & Two-Sided ASI Finite-State Automaton (`P0.0` + `P0.5`)

### 1.1 Source Encoding Preflight & Lexer Transducer Specification

Every `.gift` source file is a finite byte sequence $B \in \{0,\dots,255\}^*$. Before tokenization begins, `P0.0` executes a linear single-pass **Source Encoding Preflight** $\mathsf{Preflight}(B)$ (locked in Doc `87_` A24.1–A24.3):

1. **RFC 3629 UTF-8 Validity:** $B$ must decode to a sequence of Unicode Scalar Values $S = c_0 c_1 \dots c_{m-1} \in \mathcal{U}^*$, where $\mathcal{U} = [0\text{x}0000, 0\text{xD7FF}] \cup [0\text{xE000}, 0\text{x}10\text{FFFF}]$. Overlong encodings, bytes in `0xF5..=0xFF`, and UTF-16/UTF-32 BOMs emit `E-LEX-INVALID-UTF8`.
2. **Zero BOM:** $B[0..3] \neq \texttt{EF BB BF}$ (`E-LEX-UTF8-BOM`).
3. **Zero Raw NUL:** $\forall i,\; c_i \neq \text{U+0000}$ (`E-LEX-NUL-BYTE`).
4. **Canonical Line Endings:** Every `\r\n` (`0x0D 0x0A`) is normalized in the scalar stream to `\n` (`0x0A`) while retaining exact original byte offsets in `ByteSpan`; any lone `\r` (`0x0D` not followed by `0x0A`) emits `E-LEX-BARE-CR`.
5. **Universal Trojan Source Bidi Rejection (`E-LEX-BIDI`):** Define the 12-element banned Bidirectional control set:
   $$\mathcal{B}_{\text{bidi}} = \{\;\text{U+202A}, \text{U+202B}, \text{U+202C}, \text{U+202D}, \text{U+202E},\; \text{U+2066}, \text{U+2067}, \text{U+2068}, \text{U+2069},\; \text{U+200E}, \text{U+200F},\; \text{U+061C}\;\}$$
   **Invariant (Bidi-Free Source):** $\forall i \in [0, m),\; c_i \notin \mathcal{B}_{\text{bidi}}$. Any occurrence of $c_i \in \mathcal{B}_{\text{bidi}}$ in **any** lexical mode (code, identifiers, whitespace, `//`/`///`/`//!`/`/* */` comments, `"..."`, `"""..."""`, `r"..."`/`r#"..."#`, or `'c'`) immediately emits **`E-LEX-BIDI`** (with `MachineApplicable` fix: delete in code/comments, replace with `\u{HHHH}` in escaped string/char literals). Because `E-LEX-BIDI` runs as a universal guard on every raw scalar $c_i$, raw Bidi overrides are mathematically unreachable in any lexer state; the **sole** legal way to construct a Bidi scalar is an explicit ASCII escape `\u{202E}` inside an escaped string or char literal.

#### Formal Lexer Transducer $\mathcal{M}_{\text{lex}}$

Define the deterministic pushdown transducer:
$$\mathcal{M}_{\text{lex}} = \bigl(\, Q,\; \mathcal{U} \setminus (\{\text{U+0000}\} \cup \mathcal{B}_{\text{bidi}}),\; \Gamma_{\text{tok}} \times \Gamma_{\text{trivia}},\; \Sigma_{\text{stack}},\; \delta,\; q_0,\; F \,\bigr)$$

- **Output Token Record ($\Gamma_{\text{tok}}$):** Each non-trivia token $t_i$ is a 4-tuple:
  $$t_i = \bigl(\,\mathsf{kind}_i \in \mathcal{K},\; \mathsf{span}_i = [s_i, e_i),\; \mathsf{leading\_nl}_i \in \mathbb{B},\; \mathsf{glued}_i \in \mathbb{B}\,\bigr)$$
  where:
  - $\mathcal{K}$ consists of the **30 global reserved keywords**, **17 lexical terminals** (`EOF`, `VIRTUAL_SEMI`, `UpperIdent`, `LowerIdent`, `IntLit`, `DecLit`, `DurationLit`, `BytesLit`, `ByteStrLit`, `ByteCharLit`, `StrLit`, `StrStart`, `StrPart`, `FmtColon`, `FmtSpec`, `StrEnd`, `CharLit`), and **48 punctuation/operator tokens** (with **zero** `TokenKind::At`, **zero** `TokenKind::Shr`, **zero** `TokenKind::Ge`).
  - $\mathsf{leading\_nl}_i = \top \iff$ at least one `\n` occurred in the trivia bytes $[e_{i-1}, s_i)$ since the previous non-trivia token $t_{i-1}$ (including inside a multi-line `/* ... \n ... */` block comment or at the end of a `//` line comment).
  - $\mathsf{glued}_i = \top \iff (i > 0) \land (e_{i-1} = s_i)$ (zero trivia bytes between $t_{i-1}$ and $t_i$).
- **Control States ($Q$):**
  $$Q = \{\;\mathsf{Normal},\; \mathsf{LineCmt}(k),\; \mathsf{BlockCmt}(d, \nu),\; \mathsf{Str}(q, \eta),\; \mathsf{RawStr}(q, h, \beta),\; \mathsf{ByteStr}(q),\; \mathsf{HexBytes},\; \mathsf{FmtSpecScan}\;\}$$
  where $k \in \{\text{Plain}, \text{DocOuter}, \text{DocInner}\}$, $d \in \mathbb{N}^+$ is block-comment nesting depth, $\nu \in \mathbb{B}$ tracks whether `\n` was seen inside the block comment, $q \in \{\text{Single}, \text{Multi}\}$ is quote kind, $\eta \in \mathbb{B}$ tracks whether an interpolation `{` has been seen in the current string literal, $h \in [0, H_{\max}]$ is raw-string `#` count, and $\beta \in \mathbb{B}$ distinguishes UTF-8 raw strings (`false`) from raw byte strings (`true`).
- **Bounded Interpolation Stack ($\Sigma_{\text{stack}}$):** Each frame is a 5-tuple:
  $$\phi = (\, b \in \mathbb{N},\; p \in \mathbb{N},\; k \in \mathbb{N},\; f \in \mathbb{B},\; q \in \{\text{Single}, \text{Multi}\} \,)$$
  representing `(brace_depth, paren_depth, bracket_depth, in_fmt_spec, quote_kind)`, with stack height $|\sigma| \le D_{\max} = \texttt{limits.syntax.max\_parse\_depth}$ (overflow emits `E-SYN-MAX-DEPTH`).

---

### 1.2 Exact State Machines for All 8 Non-Trivial Lexical Sub-Automata

#### (1) Nested Block Comments (`/* ... */`)
$$\begin{aligned}
\delta(\mathsf{Normal}, \texttt{"/*"}) &\longrightarrow \mathsf{BlockCmt}(1, \bot) \\
\delta(\mathsf{BlockCmt}(d, \nu), \texttt{"/*"}) &\longrightarrow \mathsf{BlockCmt}(d + 1, \nu) \\
\delta(\mathsf{BlockCmt}(d, \nu), \texttt{"\textbackslash n"}) &\longrightarrow \mathsf{BlockCmt}(d, \top) \\
\delta(\mathsf{BlockCmt}(d, \nu), \texttt{"*/"}) &\longrightarrow \begin{cases} \mathsf{BlockCmt}(d - 1, \nu) & \text{if } d > 1 \\ \mathsf{Normal} \text{ with } \mathsf{pending\_nl} \leftarrow \mathsf{pending\_nl} \lor \nu & \text{if } d = 1 \end{cases} \\
\delta(\mathsf{BlockCmt}(d, \nu), \text{EOF}) &\longrightarrow \text{emit } \texttt{E-LEX-UNCLOSED-COMMENT},\; \mathsf{Normal}
\end{aligned}$$
All bytes from the opening `/*` to the matching `*/` are recorded as a single `TriviaKind::BlockComment(span)` in `TriviaMap`. Because $\nu$ propagates to $\mathsf{pending\_nl}$, `let a = 1 /*\n*/ let b = 2` sets $\mathsf{leading\_nl}(\texttt{let}_2) = \top$ and inserts `VIRTUAL_SEMI`, whereas `let a = /* inline */ 1` keeps $\mathsf{leading\_nl}(\texttt{1}) = \bot$.

#### (2) String Interpolation Stack (`StrStart` / `StrPart` / `StrEnd` + `{expr:.2}` `FmtColon` / `FmtSpec`)
Let the current stack be $\sigma$ (top frame $\phi = (b, p, k, f, q)$ when $\sigma \neq \varepsilon$).

1. **Entering a String:** From $\mathsf{Normal}$, encountering `"` (not `"""`) transitions to $\mathsf{Str}(\text{Single}, \bot)$; encountering `"""` followed immediately by `\n` transitions to $\mathsf{Str}(\text{Multi}, \bot)$ (missing `\n` $\implies$ `E-LEX-MULTILINE-INDENT`).
2. **Scanning Inside $\mathsf{Str}(q, \eta)$:**
   - Escapes `\\`, `\"`, `\'`, `\{`, `\}`, `\n`, `\r`, `\t`, `\0`, `\x[0-7][0-9a-fA-F]`, `\u{H..HHHHHH}` (valid scalar, no surrogates) are consumed as literal string content (`\x80..\xFF` $\implies$ `E-LEX-HEX-ESCAPE-OUT-OF-ASCII`).
   - Closing delimiter (`"` for Single; `\n` + $P$ + `"""` for Multi):
     - If $\eta = \bot$ (no `{` was ever encountered): emit **`StrLit`** (a `StaticLiteral`, legal in `PatAtom` and `ConstAtom`) and return to $\mathsf{Normal}$.
     - If $\eta = \top$ (at least one interpolation occurred): emit **`StrEnd`** and return to $\mathsf{Normal}$.
   - Unescaped `{`:
     - If $\eta = \bot$: emit **`StrStart`**; else emit **`StrPart`**.
     - Push $\phi_{\text{new}} = (0, 0, 0, \bot, q)$ onto $\sigma$ (checking $|\sigma| \le D_{\max}$) and transition to $\mathsf{Normal}$.
3. **Scanning Inside Active Interpolation ($\mathsf{Normal}$ with $\sigma = \sigma' \cdot (b, p, k, \bot, q)$):**
   $$\begin{aligned}
   \texttt{'('} &\implies p \leftarrow p + 1,\; \text{emit } \texttt{LParen} &
   \texttt{')'} &\implies p \leftarrow \max(0, p - 1),\; \text{emit } \texttt{RParen} \\
   \texttt{'['} &\implies k \leftarrow k + 1,\; \text{emit } \texttt{LBracket} &
   \texttt{']'} &\implies k \leftarrow \max(0, k - 1),\; \text{emit } \texttt{RBracket} \\
   \texttt{'\{'} &\implies b \leftarrow b + 1,\; \text{emit } \texttt{LBrace} &
   \texttt{'\}'} \text{ with } b > 0 &\implies b \leftarrow b - 1,\; \text{emit } \texttt{RBrace} \\
   \texttt{':'} \text{ with } (b, p, k) = (0, 0, 0) &\implies f \leftarrow \top,\; \text{emit } \texttt{FmtColon},\; \text{enter } \mathsf{FmtSpecScan} \\
   \texttt{':'} \text{ with } (b, p, k) \neq (0, 0, 0) &\implies \text{emit normal } \texttt{Colon} \\
   \texttt{'\}'} \text{ with } b = 0 &\implies \text{pop } \phi,\; \text{enter } \mathsf{Str}(q, \top)
   \end{aligned}$$
4. **Scanning $\mathsf{FmtSpecScan}$ (with top frame $(0, 0, 0, \top, q)$):**
   - Scan all raw bytes until unescaped `}` (rejecting `{`, `\n`, or EOF with `E-TYP-INVALID-FMT-SPEC`).
   - Emit **`FmtSpec(raw_slice)`**, pop $\phi$, and enter $\mathsf{Str}(q, \top)$.

**Zero-Collision Verification:** Inside `"total={calc(tax: rate):.2}"`, `tax: rate` has $(b, p, k) = (0, 1, 0) \neq (0, 0, 0)$ so `:` emits `Colon`; at `:.2`, $(b, p, k) = (0, 0, 0)$ so `:` emits `FmtColon` followed by `FmtSpec(".2")`. Similarly `"m={["a": 1]}"` has $k = 1$, `"r={{ a: 1 }}"` has $b = 1$, and nested `"a={"b={c:.1}"}"` pushes a second frame cleanly.

#### (3) Raw Strings (`r"..."`, `r#"..."#`, `r"""..."""`, `r#"""..."""#`)
At `LowerIdent`-start character `r` (when not preceded by an identifier character):
- Peek forward over $h \ge 0$ consecutive `#` bytes (bounded by $H_{\max} = \texttt{limits.syntax.max\_raw\_hashes}$, default `255`).
- If the byte immediately after `#^h` is `"`:
  - If followed by `""` and `\n`, enter $\mathsf{RawStr}(\text{Multi}, h, \bot)$.
  - Else enter $\mathsf{RawStr}(\text{Single}, h, \bot)$.
- Otherwise, `r` is scanned as a normal `LowerIdent` (`r`, `rate`, `r_1`).
- **Disjointness from `LowerIdent("r")`:** Gift has zero juxtaposition operator, so `LowerIdent("r")` can never be immediately followed (with zero whitespace) by `"` or `#"` (`#` wire tags are only followed by `IntLit`, never `"`).
- Inside $\mathsf{RawStr}(q, h, \bot)$: zero escape processing, zero `{expr}` interpolation; terminates strictly at `"` (or `\n` + $P$ + `"""`) immediately followed by exact $h$ `#` bytes, emitting `StrLit`. Raw Bidi scalars still fail with `E-LEX-BIDI`.

#### (4) Multiline Dedented Strings (`"""..."""`, `r"""..."""`, `b"""..."""`)
Let the raw interior lines between the mandatory opening `"""\n` and the closing line be $L_1, \dots, L_m$, and let the closing line be $P \cdot \texttt{"""}$ (plus `#^h` for raw). Define the deterministic lex-time dedent function $\mathsf{Dedent}(L_1, \dots, L_m, P)$:
1. **Opening-Line Guard:** Opening fence MUST be followed immediately by `\n` (after `\r\n -> \n` normalization); any other char emits `E-LEX-MULTILINE-INDENT`.
2. **Closing-Fence Prefix $P$:** $P$ must satisfy $P \in \{\texttt{' '}, \texttt{'\t'}\}^*$; any non-whitespace before closing `"""` emits `E-LEX-MULTILINE-INDENT`.
3. **Per-Line Transform:** For each $i \in \{1, \dots, m\}$:
   $$\mathsf{strip}_P(L_i) = \begin{cases} \varepsilon & \text{if } L_i \in \{\texttt{' '}, \texttt{'\t'}\}^* \text{ (blank line)} \\ L_i' & \text{if } L_i = P \cdot L_i' \text{ (exact byte-for-byte prefix)} \\ \bot \text{ (\texttt{E-LEX-MULTILINE-INDENT})} & \text{otherwise (under-indented or space/tab mismatch)} \end{cases}$$
4. **Final Newline Strip:** Output is $\mathsf{strip}_P(L_1) \cdot \texttt{"\textbackslash n"} \cdots \texttt{"\textbackslash n"} \cdot \mathsf{strip}_P(L_m)$ (the single `\n` immediately before $P \cdot \texttt{"""}$ is stripped; an explicit blank line before $P \cdot \texttt{"""}$ yields a trailing `\n`).
5. **Interpolation Invariant:** Inside interpolated `"""..."""`, $\mathsf{Dedent}$ applies strictly to the static literal segments `StrStart`/`StrPart`/`StrEnd` at `P0.0`; runtime `{expr}` outputs are never re-indented or stripped.

#### (5) Byte Literals (`b"..."`, `b"""..."""`, `br"..."`, `br#"..."#`, `b'c'`, `x"..."`)
Using exact 2–3 byte lookahead at `b` or `x` (disjoint from `LowerIdent("b" | "br" | "x")` by zero-juxtaposition and from `0x...` `IntLit` because `IntLit` starts with `[0-9]`):

| Prefix Lookahead | Target State | Emitted Terminal | Interior Validation |
| :--- | :--- | :--- | :--- |
| `b"` (not `b"""`) | $\mathsf{ByteStr}(\text{Single})$ | `ByteStrLit` | Printable ASCII `0x20..=0x7E` + `ByteEscape` (`\x00..\xFF`); non-ASCII or `\u{...}` $\implies$ `E-LEX-NON-ASCII-BYTE-LIT` |
| `b"""\n` | $\mathsf{ByteStr}(\text{Multi})$ | `ByteStrLit` | Same as `b"..."` + $\mathsf{Dedent}$ (`E-LEX-MULTILINE-INDENT`) |
| `br` + `#^h` + `"` / `"""\n` | $\mathsf{RawStr}(q, h, \top)$ | `ByteStrLit` | Zero escapes; strictly ASCII `0x01..=0x7F` (`>= 0x80` $\implies$ `E-LEX-NON-ASCII-BYTE-LIT`) |
| `b'` | Single-byte char scan | `ByteCharLit` | Exactly 1 ASCII byte or `ByteEscape` $\implies$ `U8` |
| `x"` | $\mathsf{HexBytes}$ | `ByteStrLit` | Only `[0-9a-fA-F]`, `_`, and ASCII whitespace (`' '`, `\t`, `\n`, `\r`); even hex-nibble count required (`E-LEX-INVALID-HEX-BYTES`) |

Note that `BytesLit` in `APPENDIX_A_FROZEN_EBNF.ebnf` (L13, L22) is exclusively the **byte-size unit literal** (`16B`, `64KiB`, `4MiB`, `1GiB`, `2TiB` — base-10 `DecDigits` + IEC suffix, never `0x1B` or `1.5MiB`), while `ByteStrLit` and `ByteCharLit` carry raw byte sequences and single octets (`StaticLiteral`, valid in `PatAtom` and `ConstAtom`).

#### (6) Atomic `Gt` (`>`) Lexing & `glued_to_prev` Fusion
- **Lexer Rule (`LEX-05`):** On encountering `>`, $\mathcal{M}_{\text{lex}}$ **unconditionally** emits atomic `TokenKind::Gt` (`>`). It NEVER emits `Shr` (`>>`) or `Ge` (`>=`).
- **Parser Infix Fusion (`P0.5`):** Strictly inside Pratt expression infix position (`ShiftExpr` Tier 15 and `CompareExpr` Tier 9):
  $$\mathsf{IsShr}(t_i, t_{i+1}) \iff (t_i.\mathsf{kind} = \texttt{Gt}) \land (t_{i+1}.\mathsf{kind} = \texttt{Gt}) \land t_{i+1}.\mathsf{glued}$$
  $$\mathsf{IsGe}(t_i, t_{i+1}) \iff (t_i.\mathsf{kind} = \texttt{Gt}) \land (t_{i+1}.\mathsf{kind} = \texttt{Eq}) \land t_{i+1}.\mathsf{glued}$$
- **Consequences:**
  1. `Vec<Vec<Int>>` consumes two independent `Gt` tokens in `TypeArgs` with zero token-splitting hacks.
  2. `let x: Vec<Int>=[]` and `type Foo<T>=Int` consume `Gt` in `TypeArgs`/`TypeParams`, leaving `Eq` intact.
  3. `a >> b` and `a >= b` fuse cleanly when adjacent (`glued = true`), while `a > > b` (`glued = false`) is rejected as a syntax error.

#### (7) Context-Free `pair.0.1` Tuple-Index Splitting
- **Lexer Rule (`LEX-01`):** After scanning `DecDigits ::= [0-9](_?[0-9])*`:
  - If `peek(0) == '.'` and `peek(1) ∈ [0-9]`: scan fractional `DecDigits` and emit **`DecLit`**.
  - If `peek(0) == '.'` and `peek(1) == '.'`: emit **`IntLit`** (leaving `..` / `..=` for `1..10` / `1..=10`).
  - If `peek(0) == '.'` and `peek(1) ∈ [a-z_]`: emit **`IntLit`** (leaving `.` + `LowerIdent` for `1.abs()`).
  - If `peek(0) == '.'` and `peek(1) ∉ ([0-9] ∪ {'.'} ∪ [a-z_])`: emit **`E-LEX-TRAILING-DOT`** (banning `1.`).
- **Parser Postfix Split (`P0.5`):** In `PostfixOp ::= "." (LowerIdent | IntLit)`, after consuming `.`, if `LA(1)` is `DecLit(lexeme)`:
  $$\mathsf{SplitTupleDec}(\texttt{DecLit}(s)) = \begin{cases} \bigl(\mathsf{TupleIndex}(i),\, \mathsf{TupleIndex}(j)\bigr) & \text{if } s = i \cdot \texttt{"."} \cdot j \text{ with } i, j \in [0\text{-}9]^+ \text{ (zero `\texttt{\_}`)} \\ \texttt{E-SYN-INVALID-TUPLE-INDEX} & \text{otherwise} \end{cases}$$
  Thus `pair.0.1` lexes context-freely as `[LowerIdent("pair"), Dot, DecLit("0.1")]` and parses deterministically into `TupleIndex(TupleIndex(Var("pair"), 0), 1)`. Deep chains `t.0.1.2` lex as `[LowerIdent("t"), Dot, DecLit("0.1"), Dot, IntLit("2")]` and parse identically!

#### Theorem T1 (Single-Pass Bounded-Stack Lexer Determinism)
*For every valid UTF-8 source file $s$ of byte length $M$, $\mathcal{M}_{\text{lex}}(s)$ is deterministic, performs zero backtracking beyond fixed $O(1)$ peek (at most 3 bytes, or $h \le H_{\max}$ `#` bytes for raw strings), terminates in strictly $O(M)$ time, uses stack space $\le D_{\max}$, and emits zero raw Bidi scalars.*

**Proof.** Every transition $\delta(q, c)$ in $\mathsf{Normal}$, $\mathsf{LineCmt}$, $\mathsf{BlockCmt}$, $\mathsf{Str}$, $\mathsf{RawStr}$, $\mathsf{ByteStr}$, $\mathsf{HexBytes}$, and $\mathsf{FmtSpecScan}$ is uniquely determined by $(q, \text{top}(\sigma))$ and a disjoint byte-prefix predicate. Each byte in $s$ is consumed at most once (raw-string `#` prefix check either commits to $\mathsf{RawStr}$ consuming all $h$ `#` bytes, or fails at the first non-`#` byte which is not `"` — and since `#` cannot occur inside `LowerIdent`, only `r` + `#^h` followed by non-`"` could rewind $h$ bytes; in `P0.0`, `r` followed by `#` without `"` immediately emits `LowerIdent("r")` and leaves `#` as `Hash`, and since `#` is never followed by `r#"..."#`, each byte is inspected at most twice $\implies \le 2M = O(M)$). Every `interp_stack` push strictly checks $|\sigma| < D_{\max}$. The universal Bidi preflight rejects every $c \in \mathcal{B}_{\text{bidi}}$ before any mode-specific transition. $\blacksquare$

---

### 1.3 Formal Two-Sided ASI Predicate $\mathsf{InsertVirtualSemi}(C, t_{\text{prev}}, t_{\text{next}}, t_{\text{next}+1})$

Gift v1.0 uses `{ ... }` brace blocks with **Two-Sided Automatic Semicolon Insertion (ASI)**: a virtual semicolon (`VIRTUAL_SEMI`) is decided by inspecting **both** the previous non-trivia token $t_{\text{prev}}$ and the next non-trivia token $t_{\text{next}}$ (plus $t_{\text{next}+1}$ solely for sub-rule ASI-3a on `.`).

#### Container ASI Mode $\mathsf{AsiMode}(C)$
$$\mathsf{AsiMode}(C) = \begin{cases}
\mathsf{OFF} & C \in \{\texttt{(...)},\; \texttt{[...]},\; \texttt{<...>}\} \quad (\text{newlines are pure whitespace}) \\
\mathsf{ON} & C \in \{\texttt{SourceFile},\; \texttt{Block},\; \texttt{SpecBlock},\; \texttt{design\{\}},\; \texttt{states\{\}},\; \texttt{spec\{\}},\; \texttt{handle\{\}},\; \texttt{effect\{\}}\} \\
\mathsf{ARM} & C \in \{\texttt{match\{\}},\; \texttt{catch\{\}},\; \texttt{race\{\}},\; \texttt{Record\{\}}\} \quad (\text{comma or newline separates arms/fields})
\end{cases}$$

#### Exact Partitioned Token Sets
1. **Statement-Enders ($\mathcal{S}_{\text{end}}$):** Tokens that can legally terminate an expression, statement, or declaration clause:
   $$\mathcal{S}_{\text{end}} = \bigl\{\, \texttt{UpperIdent}, \texttt{LowerIdent}, \texttt{IntLit}, \texttt{DecLit}, \texttt{DurationLit}, \texttt{BytesLit}, \texttt{ByteStrLit}, \texttt{ByteCharLit}, \texttt{StrLit}, \texttt{StrEnd}, \texttt{CharLit}, \texttt{true}, \texttt{false}, \texttt{self}, \texttt{return}, \texttt{break}, \texttt{continue}, \texttt{)}, \texttt{]}, \texttt{\}}, \texttt{?}, \texttt{>}, \texttt{\_} \,\bigr\}$$
2. **Trailing Line-End Continuators ($\mathcal{S}_{\text{trail}}$, Rule ASI-2):** Tokens after which a construct is syntactically incomplete and MUST continue across a newline:
   $$\mathcal{S}_{\text{trail}} = \bigl\{\, \texttt{+}, \texttt{-}, \texttt{*}, \texttt{/}, \texttt{\%}, \texttt{+?}, \texttt{-?}, \texttt{*?}, \texttt{/?}, \texttt{\%?}, \texttt{<<}, \texttt{>>}, \texttt{\&}, \texttt{\^}, \texttt{|}, \texttt{..}, \texttt{..=}, \texttt{|>}, \texttt{==}, \texttt{!=}, \texttt{<}, \texttt{<=}, \texttt{>=}, \texttt{\&\&}, \texttt{||}, \texttt{??}, \texttt{==>}, \texttt{<==>}, \texttt{=}, \texttt{!}, \texttt{as}, \texttt{is}, \texttt{,}, \texttt{:}, \texttt{->}, \texttt{=>}, \texttt{(}, \texttt{[}, \texttt{\{}, \texttt{with}, \texttt{from}, \texttt{by}, \texttt{when}, \texttt{else}, \texttt{catch}, \texttt{in}, \texttt{fail} \,\bigr\}$$
   *(Observe $\mathcal{S}_{\text{end}} \cap \mathcal{S}_{\text{trail}} = \emptyset$; atomic `>` is in $\mathcal{S}_{\text{end}}$ when closing `TypeArgs`, and in infix relational/shift position the Pratt parser has already committed to expecting an RHS operand before checking ASI!)*
3. **Expression Line-Start Continuators ($\mathcal{C}_{\text{expr}}$, Rule ASI-3):** Tokens that can legally continue an expression at the start of a new line (and can NEVER start a statement):
   $$\mathcal{C}_{\text{expr}} = \bigl\{\, \texttt{|>},\; \texttt{??},\; \texttt{?},\; \texttt{\&\&},\; \texttt{||},\; \texttt{==>},\; \texttt{<==>},\; \texttt{catch},\; \texttt{else},\; \texttt{is},\; \texttt{as} \,\bigr\}$$
   *(Note on legacy `on_err`: pre-M29 `on_err` was permanently unified into global keyword `catch` in v1.0, which is in $\mathcal{C}_{\text{expr}}$; if a user defines a method `.on_err(...)`, it continues across newlines via Sub-Rule ASI-3a below.)*
4. **Dot Continuation Sub-Predicate (Sub-Rule ASI-3a):**
   $$\mathsf{DotCont}(t_{\text{next}}, t_{\text{next}+1}) \iff (t_{\text{next}}.\mathsf{kind} = \texttt{.}) \land \bigl(t_{\text{next}+1}.\mathsf{kind} \in \{\texttt{LowerIdent}, \texttt{IntLit}\}\bigr)$$
   *(Crucially excludes `t_{next+1}.kind == UpperIdent`, so `let x = a\n.Done` inserts `VIRTUAL_SEMI` and parses `.Done` as a leading-dot enum expression rather than `a.Done`!)*
5. **Declaration / Clause / `let`-Tail Line-Start Continuators ($\mathcal{C}_{\text{clause}}$, Rule ASI-3):**
   $$\mathcal{C}_{\text{clause}} = \bigl\{\, \texttt{->},\; \texttt{!},\; \texttt{with},\; \texttt{from},\; \texttt{by},\; \texttt{when},\; \texttt{residual},\; \texttt{within},\; \texttt{expect},\; \texttt{else},\; \texttt{compensate},\; \texttt{derive} \,\bigr\}$$
   *(Active in declaration headers, `spec` clauses, and `LetStmt` tails — NOT inside bare `Expr` Pratt loop where `!` is unary prefix NOT!)*
6. **Hard-Break Control-Flow Tokens ($\mathcal{S}_{\text{jump}}$):** $\mathcal{S}_{\text{jump}} = \{\texttt{return}, \texttt{break}, \texttt{continue}\}$.

#### Closed-Form Two-Sided ASI Predicate

Given container $C$, parser mode $M \in \{\mathsf{ExprMode}, \mathsf{ClauseMode}\}$, previous token $t_{\text{prev}}$, and lookahead pair $(t_{\text{next}}, t_{\text{next}+1})$:

$$\mathsf{InsertVirtualSemi}_M(C, t_{\text{prev}}, t_{\text{next}}, t_{\text{next}+1}) \;\triangleq\; \begin{cases}
\bot & \text{if } \mathsf{AsiMode}(C) = \mathsf{OFF} \\
\bot & \text{if } t_{\text{next}}.\mathsf{kind} = \texttt{;} \quad (\text{explicit semi consumed}) \\
\top & \text{if } t_{\text{next}}.\mathsf{kind} \in \{\texttt{\}}, \texttt{EOF}\} \\
\bot & \text{if } \neg t_{\text{next}}.\mathsf{leading\_nl} \\
\top & \text{if } t_{\text{prev}}.\mathsf{kind} \in \mathcal{S}_{\text{jump}} \quad (\text{+ ASI-4 guard } \texttt{E-SYN-NEWLINE-AFTER-RETURN}) \\
\bot & \text{if } t_{\text{prev}}.\mathsf{kind} \in \mathcal{S}_{\text{trail}} \quad (\text{ASI-2}) \\
\bot & \text{if } t_{\text{next}}.\mathsf{kind} \in \mathcal{C}_{\text{expr}} \lor \mathsf{DotCont}(t_{\text{next}}, t_{\text{next}+1}) \quad (\text{ASI-3 / ASI-3a}) \\
\bot & \text{if } (M = \mathsf{ClauseMode}) \land (t_{\text{next}}.\mathsf{kind} \in \mathcal{C}_{\text{clause}}) \quad (\text{ASI-3}) \\
\top & \text{if } t_{\text{prev}}.\mathsf{kind} \in \mathcal{S}_{\text{end}} \\
\bot & \text{otherwise}
\end{cases}$$

#### Theorem T2 (Two-Sided ASI Determinism & Multiline Continuation Safety)
*The predicate $\mathsf{InsertVirtualSemi}_M$ is a total, single-valued Boolean function evaluable in $O(1)$ time with zero ambiguity. Moreover, for every syntactically valid Gift v1.0 construct:*
1. **Multiline `|>` pipelines** (`xs\n  |> filter(p)\n  |> map(f)`): $t_{\text{next}} = \texttt{|>} \in \mathcal{C}_{\text{expr}} \implies \mathsf{InsertVirtualSemi} = \bot$.
2. **Multiline `.method()` / `.field` / `.0` chains** (`user\n  .profile\n  .email`): $\mathsf{DotCont}(\texttt{.}, \texttt{LowerIdent}) = \top \implies \mathsf{InsertVirtualSemi} = \bot$; while `let x = a\n.Done` has $t_{\text{next}+1} = \texttt{UpperIdent} \implies \mathsf{DotCont} = \bot \implies \mathsf{InsertVirtualSemi} = \top$.
3. **Multiline `when` / `else` / `catch` / `compensate`**: `else`, `catch` $\in \mathcal{C}_{\text{expr}}$ and `when`, `else`, `compensate` $\in \mathcal{C}_{\text{clause}} \implies \mathsf{InsertVirtualSemi} = \bot$.
4. **Multiline binary operators**:
   - *Trailing-operator style* (`a +\n  b`, `a *?\n  b`, `a ==\n  b`): $t_{\text{prev}} \in \mathcal{S}_{\text{trail}} \implies \mathsf{InsertVirtualSemi} = \bot$.
   - *Leading-operator style* for non-prefix operators (`&&`, `||`, `??`, `|>`, `==>`, `<==>`): $t_{\text{next}} \in \mathcal{C}_{\text{expr}} \implies \mathsf{InsertVirtualSemi} = \bot$.
   - *Prefix-capable operators* (`-`, `!`, `(`, `[`, `<`, `{`) at line start: strictly excluded from $\mathcal{C}_{\text{expr}}$ so `let a = f\n(b + c)` and `let a = x\n-1` ALWAYS terminate at the newline, eliminating the JS/Swift ASI footgun.
5. **Anti-Dead-Code `return`/`break` Guard (ASI-4):** $t_{\text{prev}} \in \{\texttt{return}, \texttt{break}\}$ with $t_{\text{next}}.\mathsf{leading\_nl} = \top$ ALWAYS inserts `VIRTUAL_SEMI`; if $t_{\text{next}} \in \mathsf{FIRST}_1(\text{Expr})$ and either the enclosing return type is non-`Unit` or $\mathsf{col}(t_{\text{next}}) > \mathsf{col}(t_{\text{prev}})$, `P0.5` emits `E-SYN-NEWLINE-AFTER-RETURN` (`MachineApplicable`), eliminating silent JS-style dead code. Meanwhile `fail \in \mathcal{S}_{\text{trail}}` always continues across newlines since bare `fail` does not exist. $\blacksquare$

---

## Part 2: Formal `FIRST₂` / `FOLLOW₂` Disjointness Proofs for All 12 High-Risk Grammar Branches

### 2.1 Formal Definitions & Notation

For the frozen 169-production grammar $G = (N, T, P, \texttt{SourceFile})$ in `APPENDIX_A_FROZEN_EBNF.ebnf`:
- **2-Token Truncated Concatenation:** For languages $L_1, L_2 \subseteq T^*$, $L_1 \oplus_2 L_2 = \{ \mathsf{take}_2(u \cdot v) \mid u \in L_1,\; v \in L_2 \}$.
- **2-Token First Set:** $\mathsf{FIRST}_2(\alpha) = \{ \mathsf{take}_2(w) \mid \alpha \Rightarrow^*_G w \in T^* \}$.
- **2-Token Follow Set:** $\mathsf{FOLLOW}_2(A) = \{ \mathsf{take}_2(w) \mid \texttt{SourceFile} \Rightarrow^*_G \gamma A \beta \land w \in \mathsf{FIRST}_2(\beta) \}$.
- **2-Token Lookahead Set:** For production $A \to \alpha$, $\mathsf{LA}_2(A \to \alpha) = \mathsf{FIRST}_2(\alpha) \oplus_2 \mathsf{FOLLOW}_2(A)$.
- **Disjointness Criterion:** A choice $A \to \alpha_1 \mid \alpha_2$ is **strictly LL(2)** iff $\mathsf{LA}_2(A \to \alpha_1) \cap \mathsf{LA}_2(A \to \alpha_2) = \emptyset$. Where a construct is inherently non-LL($k$) for fixed $k$ (solely Branches **1** `<T>` and **5** untyped `(x, y) => expr`), Gift uses a provably $O(N)$ linear-time bounded discriminator.

In all proofs below, `Upper` abbreviates `UpperIdent`, `Lower` abbreviates `LowerIdent`, and `*` denotes any token in $T$.

---

### Branch 1: Zero-Turbofish Generic Call `f<T>(x)` vs. Relational `a < b, c > d`

- **Frozen Productions (`APPENDIX_A` L240, L267–L270, L164–L169):**
  $$\begin{aligned}
  \texttt{PostfixOp} &::= \texttt{TypeArgs} \mid \texttt{"("} \texttt{ArgList?} \texttt{")"} \mid \dots \\
  \texttt{CompareExpr} &::= \texttt{BitOrExpr} \;\bigl((\texttt{"=="}\mid\texttt{"!="}\mid\texttt{"<"}\mid\texttt{"<="}\mid\texttt{">"}\mid\texttt{">="})\; \texttt{BitOrExpr}\bigr)? \\
  \texttt{TypeArgs} &::= \texttt{"<"} \texttt{TypeArg} \;(\texttt{","} \texttt{TypeArg})^*\; \texttt{","?} \texttt{">"}
  \end{aligned}$$
- **Why Finite $k$ Is Insufficient:** In `f<A<B<C>>>(x)` vs `a < B < C`, the deciding token (`(` vs EOF/operator) lies arbitrarily far right of `<`.
- **Gift v1.0 4-Part Mechanical Disambiguator (100% Type-Independent):**
  1. **Law 7 Fast-Reject at `LA(2)`:** After `LA(1) == "<"` (with `!leading_nl`), check `LA(2)`:
     $$\mathsf{FIRST}_1(\texttt{TypeArg}) = \{\texttt{*},\; \texttt{Upper},\; \texttt{Lower}\text{ (only if } \texttt{LA(3)}=\texttt{"."}\text{)},\; \texttt{fn},\; \texttt{(},\; \texttt{[},\; \texttt{\_},\; \texttt{StaticLiteral},\; \texttt{-},\; \texttt{!}\}$$
     On `a < b, c > d`, `LA(2) = Lower("b")` and `LA(3) = "," ≠ "."` $\implies$ **immediate 2-token rejection** before any speculative descent!
  2. **Atomic `Gt` (`>`) Lexing (`LEX-05`):** Each closing `>` is consumed individually without breaking `>>` or `>=`.
  3. **Split `FOLLOW_TYPE_ARGS` Post-`>` Check (M33 Lock `G-LT-1`):** Let $r \ge 1$ be the number of comma-separated `TypeArg`s parsed inside `<...>`. Speculative `TypeArgs` **commits** iff the token $t_{\text{after}}$ immediately following the closing `>` satisfies:
     $$\mathsf{CommitTypeArgs}(r, t_{\text{after}}) \iff t_{\text{after}} \in \mathcal{F}_{\text{strict}} \;\lor\; \bigl(r = 1 \land t_{\text{after}} \in \mathcal{F}_{\text{binop}}\bigr)$$
     where:
     $$\begin{aligned}
     \mathcal{F}_{\text{strict}} &= \{\texttt{(}, \texttt{\{}, \texttt{.}, \texttt{[}, \texttt{?}, \texttt{as}, \texttt{is}, \texttt{|>}, \texttt{,}, \texttt{)}, \texttt{]}, \texttt{;}, \texttt{\}}, \texttt{VIRTUAL\_SEMI}, \texttt{EOF}\} \\
     \mathcal{F}_{\text{binop}} &= \{\texttt{+}, \texttt{-}, \texttt{*}, \texttt{/}, \texttt{\%}, \texttt{+?}, \texttt{-?}, \texttt{*?}, \texttt{/?}, \texttt{\%?}, \texttt{==}, \texttt{!=}, \texttt{\&\&}, \texttt{||}, \texttt{??}, \texttt{==>}\}
     \end{aligned}$$
  4. **1-Bit `failed_lt: BitVec` Memoization:** Indexed by token offset $i$ of `<`. If speculative `parse_type_args` at $i$ fails (either inside `<...>` or at $\mathsf{CommitTypeArgs}$), set `failed_lt[i] = 1` and rewind to $i$. Any subsequent attempt at $i$ aborts in $O(1)$.

#### Theorem T3 (Linear-Time $O(N)$ Zero-Turbofish Complexity & Disambiguation)
*Across any token stream of length $N$, speculative `TypeArgs` parsing performs at most $\le 2N = O(N)$ total token inspections, and deterministically resolves all adversarial cases:*

| Input | Arity $r$ | $t_{\text{after}}$ / Reject Point | Decision | Parse Result |
| :--- | :-: | :--- | :--- | :--- |
| `f<T>(x)` | 1 | `(` $\in \mathcal{F}_{\text{strict}}$ | Commit `TypeArgs` | `Call(Path(f, [T]), [x])` |
| `a < b, c > d` | — | `LA(2)=Lower("b"), LA(3)=","` | Fast-reject in $O(1)$ | `(a < b), (c > d)` |
| `bar(a < Mode.Fast, Mode.Slow > -1)` | 2 | `-` $\notin \mathcal{F}_{\text{strict}}$ ($r=2$ disables $\mathcal{F}_{\text{binop}}$!) | Rewind + `failed_lt[i]=1` | `bar((a < Mode.Fast), (Mode.Slow > -1))` |
| `size_of<Header> + 16` | 1 | `+` $\in \mathcal{F}_{\text{binop}}$ ($r=1$) | Commit `TypeArgs` | `(size_of<Header>) + 16` |
| `Map<Str<32>, Vec<Int>>.new()` | 2 | `.` $\in \mathcal{F}_{\text{strict}}$ (atomic `>`) | Commit `TypeArgs` | `(Map<Str<32>, Vec<Int>>).new()` |
| `a < B < C < D < E` ($k$ nested `<`) | — | Each `<` sets `failed_lt[i]=1` once | $O(k)$ total work | `((((a < B) < C) < D) < E)` |

**Proof of $\le 2N$ Bound:** Charge every token $j$ scanned during a failed speculative call starting at $i$ to token $j$ itself. If token $j$ is itself a `<` that initiates an inner speculative call, that inner call either commits (permanently consuming its tokens once) or sets `failed_lt[j] = 1` and rewinds; the outer call then fails immediately upon seeing `failed_lt[j] = 1` without re-scanning $j$'s interior. Hence no token is scanned more than twice across all failed speculative frames, yielding $\le 2N$ speculative steps plus $N$ main-stream steps $= O(N)$. $\blacksquare$

---

### Branch 2: Map Literal `[k: v]` / `[:]` vs. Array/List Literal `[a, b]` vs. Empty List `[]` (and `[val; N]`)

- **Frozen Productions (`APPENDIX_A` L300–L305):**
  $$\begin{aligned}
  \texttt{BracketExpr} &::= \texttt{"["} \texttt{BracketBody?} \texttt{"]"} \\
  \texttt{BracketBody} &::= \texttt{":"} \mid \texttt{Expr} \; \texttt{BracketTail?} \\
  \texttt{BracketTail} &::= \texttt{":"} \texttt{Expr} (\texttt{","} \texttt{Expr} \texttt{":"} \texttt{Expr})^* \texttt{","?} \;\mid\; \texttt{";"} \texttt{ConstExpr} \;\mid\; \texttt{","} (\texttt{Expr} (\texttt{","} \texttt{Expr})^* \texttt{","?})?
  \end{aligned}$$
- **Key Structural Invariant:** Across all 11 Pratt tiers of `Expr` (`APPENDIX_A` L222–L336), `:`, `;`, `,`, and `]` NEVER appear unenclosed (Gift has no ternary `c ? a : b` and no postfix type ascription `e : T`; `:` only appears inside `(...)` or `{...}`). Therefore:
  $$\{\texttt{:}, \texttt{;}, \texttt{,}, \texttt{]}\} \cap \bigl(\mathsf{FIRST}_1(\texttt{Expr}) \cup \mathsf{INFIX}(\texttt{Expr})\bigr) = \emptyset$$
- **Exact `FIRST₂` Disjointness at `BracketExpr`:**
  $$\begin{aligned}
  \mathsf{FIRST}_2(\texttt{EmptySeqLit: []}) &= \{(\texttt{[}, \texttt{]})\} \\
  \mathsf{FIRST}_2(\texttt{EmptyMapLit: [:]}) &= \{(\texttt{[}, \texttt{:})\} \\
  \mathsf{FIRST}_2(\texttt{NonEmpty: [Expr ...]}) &= \{\texttt{[}\} \times \mathsf{FIRST}_1(\texttt{Expr})
  \end{aligned}$$
  Since $\texttt{]}, \texttt{:} \notin \mathsf{FIRST}_1(\texttt{Expr})$, all three sets are **pairwise disjoint on `LA(2)`** (strictly **LL(1)** after consuming `[`).
- **Exact `LA(1)` Disjointness at `BracketTail?` (after parsing the leading `Expr`):**
  - `MapLit` (`[k: v, ...]`): $\mathsf{FIRST}_1 = \{\texttt{:}\}$
  - `RepeatArrayLit` (`[val; N]`): $\mathsf{FIRST}_1 = \{\texttt{;}\}$
  - `SeqLit` ($\ge 2$ items or trailing `,`): $\mathsf{FIRST}_1 = \{\texttt{,}\}$
  - 1-element `SeqLit` (`[e]`): $\mathsf{FOLLOW}_1(\texttt{BracketTail}) = \{\texttt{]}\}$
  $$\{\texttt{:}\} \cap \{\texttt{;}\} \cap \{\texttt{,}\} \cap \{\texttt{]}\} = \emptyset \quad \text{(strictly LL(1))}$$
- **Header Safety (`ExprNoRec`):** `BracketExpr` is delimited by `[...]`, so `if m == ["a": 1] { ... }` terminates cleanly at `]` before `{` opens the `if` `Block`.

---

### Branch 3: Record Literal `{ a: 1, .. }` vs. Record Update `{ ..old, a.b: 2 }` vs. Block `{ let x = 1; x }`

- **Frozen Productions (`APPENDIX_A` L287, L290, L309–L320, L358–L364):**
  $$\begin{aligned}
  \texttt{PrimaryExpr} &::= \texttt{Path} \texttt{TypeArgs?} \texttt{RecordLitTail?} \mid \texttt{BraceExpr} \mid \dots \\
  \texttt{RecordLitBody} &::= \texttt{".."} (\texttt{ExprNoRec} (\texttt{","} \texttt{UpdateField})^* \texttt{","?})? \;\mid\; \texttt{RecordFieldInit} (\texttt{","} \texttt{RecordFieldInit})^* (\texttt{","} \texttt{".."})? \texttt{","?} \\
  \texttt{BraceExpr} &::= \texttt{"\{"} \texttt{".."} \texttt{ExprNoRec} (\texttt{","} \texttt{UpdateField})^* \texttt{","?} \texttt{"\}"} \;\mid\; \texttt{"\{"} \texttt{RecordFieldList} \texttt{"\}"} \;\mid\; \texttt{Block}
  \end{aligned}$$
- **Part A — Nominal Record / Variant (`Type { ... }` & `.Var { ... }`) vs. `Block`:**
  - In `PrimaryExpr`, `RecordLitTail` attaches ONLY after a `Path` ending in `UpperIdent` (or `.UpperIdent` in `VariantInit`) with `!leading_nl`. A bare `Path` can never be followed by a `Block` in `Expr`; conversely, in control-flow headers (`if`, `while`, `for`, `match`, `with`, `WhenGuard`), `ExprNoRec` omits `RecordLitTail` so `{` unambiguously opens the header's `Block`.
  - Inside `RecordLitBody?` (after consuming `{`), exact `LA(2)` partition:
    - `LA(1) == "}"` $\implies$ empty record `T {}`.
    - `(LA(1), LA(2)) == ("..", "}")` $\implies$ all-default completion `T { .. }`.
    - `LA(1) == ".." ∧ LA(2) != "}"` $\implies$ spread-first update `T { ..old, a.b: 2 }` (since `}` $\notin \mathsf{FIRST}_1(\texttt{ExprNoRec})$).
    - `LA(1) == LowerIdent` $\implies$ field list `T { a: 1, .. }`; after each `,`, `LA(1) ∈ {"}", "..", LowerIdent}` are 3 pairwise disjoint singletons!
- **Part B — Anonymous `BraceExpr` (After Consuming Leading `"{"`):**
  Inspect $(t_1, t_2) = (\texttt{LA(1)}, \texttt{LA(2)})$ immediately after `{`:

| $(t_1, t_2)$ After `"{"` | Selected Production | Disjointness Proof |
| :--- | :--- | :--- |
| `("..", *)` | **Record/Tuple Update** `{ ..old, a.b: 2 }` | Prefix `..` is illegal in $\mathsf{FIRST}_1(\texttt{Stmt}) \cup \mathsf{FIRST}_1(\texttt{Expr})$ (ranges require LHS: `0..n`). **LL(1).** |
| `(Lower, ":")` | **Anonymous Record Literal** `{ a: 1, b: 2 }` | Gift has zero statement labels and zero unenclosed `:` in `Expr` $\implies (\texttt{Lower}, \texttt{:}) \notin \mathsf{FIRST}_2(\texttt{Stmt}) \cup \mathsf{FIRST}_2(\texttt{Expr})$. **LL(2).** |
| `(Lower, ",")` | **Punned Anonymous Record** `{ a, b }` / `{ a, }` | `,` is illegal immediately after `Lower` in `Stmt`/`Expr` $\implies (\texttt{Lower}, \texttt{,}) \notin \mathsf{FIRST}_2(\texttt{Stmt}) \cup \mathsf{FIRST}_2(\texttt{Expr})$. **LL(2).** |
| All other $(t_1, t_2)$ | **`Block`** `{}`, `{ x }`, `{ let x = 1; x }` | Includes `("}", *)`, `(Lower, "}")`, `("let", *)`, `("var", *)`, `(Lower, "(")`, etc. Single-field punned record uses `{ a: a }` or `{ a, }`. **LL(2).** |

*(Note: trailing `..` default-fill `{ a: 1, .. }` is valid exclusively on nominal `Type { a: 1, .. }` and `.Variant { a: 1, .. }` via `RecordLitBody`; anonymous structural `BraceExpr` uses `RecordFieldList` and forbids default-fill `..`, keeping `BraceExpr` 100% disjoint from `Block`.)*

---

### Branch 4: Leading-Dot `.Variant` Shorthand vs. Field Projection `e.field` (and `.0`)

- **Frozen Productions (`APPENDIX_A` L268, L286, L361, L184):**
  $$\begin{aligned}
  \texttt{PrimaryExpr} &::= \texttt{"."} \texttt{UpperIdent} \texttt{VariantInit?} \mid \dots \quad (\text{prefix } \mathsf{nud}) \\
  \texttt{PostfixOp} &::= \texttt{"."} (\texttt{LowerIdent} \mid \texttt{IntLit}) \mid \dots \quad (\text{postfix } \mathsf{led})
  \end{aligned}$$
- **Exact `FIRST₂` & Mode Disjointness:**
  1. **Prefix vs. Postfix Position:** `PrimaryExpr` is entered only when no LHS operand has been parsed; `PostfixOp` is entered only immediately after a completed `PrimaryExpr`.
  2. **Law 7 `LA(2)` Disjointness:** Even independent of prefix/postfix position:
     $$\mathsf{FIRST}_2(\text{Leading-Dot}) = \{(\texttt{.}, \texttt{Upper})\}, \qquad \mathsf{FIRST}_2(\text{Field/Tuple Postfix}) = \{(\texttt{.}, \texttt{Lower}),\; (\texttt{.}, \texttt{IntLit})\}$$
     Since $\texttt{Upper} \cap (\texttt{Lower} \cup \texttt{IntLit}) = \emptyset$, the two sets are **strictly disjoint**! (Qualified paths like `Order.Paid` are parsed inside `Path ::= Ident ("." Ident)*` as a single `PrimaryExpr`, never via `PostfixOp`.)
  3. **Cross-Line ASI Disjointness (Sub-Rule ASI-3a):**
     - `user\n.name` has `LA(1) = "."` (`leading_nl = true`) and `LA(2) = Lower("name")` $\implies \mathsf{DotCont} = \top \implies$ continues as `PostfixOp` (`user.name`).
     - `let x = a\n.Done` has `LA(1) = "."` (`leading_nl = true`) and `LA(2) = Upper("Done")` $\implies \mathsf{DotCont} = \bot \implies$ inserts `VIRTUAL_SEMI` and parses `.Done` as a fresh `PrimaryExpr`!

*(Branches 2, 3, and 4 together establish **Theorem T4**.)*

---

### Branch 5: Pratt Lambda `x => expr` vs. `(x, y) => expr` vs. Parenthesized Expr `(x)`

- **Frozen Productions (`APPENDIX_A` L222–L228, L288):**
  $$\begin{aligned}
  \texttt{Expr} &::= \texttt{LambdaExpr} \mid \texttt{AssignExpr} \\
  \texttt{LambdaExpr} &::= \texttt{LambdaParams} \texttt{"=>"} \texttt{Expr} \\
  \texttt{LambdaParams} &::= \texttt{LowerIdent} \mid \texttt{"("} \texttt{LambdaParamList?} \texttt{")"} \\
  \texttt{PrimaryExpr} &::= \texttt{"("} \texttt{ExprList?} \texttt{")"} \mid \dots
  \end{aligned}$$
- **Case 5a — Single Unparenthesized Parameter `x => expr` (Strictly LL(2)):**
  $$\mathsf{FIRST}_2(\texttt{LowerIdent "=>" Expr}) = \{(\texttt{Lower}, \texttt{=>})\}$$
  Because `=>` is **never** an infix or postfix operator in `AssignExpr` (it appears only in `LambdaExpr`, `MatchArm`, `CatchExpr`, and `RaceArm`), $(\texttt{Lower}, \texttt{=>}) \cap \mathsf{FIRST}_2(\texttt{AssignExpr}) = \emptyset$. Strictly **LL(2)**!
- **Case 5b — Parenthesized Parameters `() => expr`, `(x: T) => expr`, `(x, y) => expr` vs. `(x)` / `(x, y)`:**
  After `LA(1) == "("`:
  1. **Zero-arg `() => expr` vs. Unit `()`:** `LA(2) == ")"` $\implies$ peek `LA(3) == "=>"` ($O(1)$).
  2. **Typed param `(x: T, ...) => expr`:** `LA(2) == Lower` and `LA(3) == ":"` $\implies$ **immediate commit to `LambdaParams`** because unenclosed `:` is illegal in `ExprList`!
  3. **Untyped param list `(x, y) => expr` vs. tuple `(x, y)` or grouping `(x)`:** Execute a flat, non-recursive linear scan over `Lower ("," Lower)* ","? ")"`:
     - If any token inside `(...)` is NOT in `{Lower, ","}` (e.g., `(x + 1)` or `((x))`): immediately abort scan and parse as `PrimaryExpr` (`(ExprList?)`).
     - If matching `)` is reached and immediately followed by `=>`: commit to `LambdaParams`.
     - **Linear-Time Proof ($O(N)$):** Because untyped `LambdaParamList` contains **strictly flat** `LowerIdent`s with **zero nested `(`**, nested parenthesized expressions `((((x))))` abort at token 2 (`LA(2) == "("`), so no token inside `(...)` is ever scanned by more than **one** outer `(` probe across the entire file! Total probe work across a file of $N$ tokens is strictly $\le N$.

---

### Branch 6: Exact Keyword Partition — 30 Global Reserved + All 37 Contextual Keywords

#### 6.1 Exact 30 Global Reserved Keywords (NEVER Valid as Identifiers)
Every word below is lexed as its own dedicated `TokenKind` (never `LowerIdent`):
$$\begin{aligned}
\mathcal{K}_{\text{global}} = \{&\texttt{use}, \texttt{type}, \texttt{effect}, \texttt{fn}, \texttt{handle}, \texttt{spec}, \texttt{design}, \texttt{export}, \texttt{let}, \texttt{var}, \\
&\texttt{if}, \texttt{else}, \texttt{match}, \texttt{for}, \texttt{while}, \texttt{break}, \texttt{continue}, \texttt{return}, \texttt{with}, \texttt{when}, \\
&\texttt{fail}, \texttt{catch}, \texttt{in}, \texttt{as}, \texttt{is}, \texttt{parallel}, \texttt{race}, \texttt{self}, \texttt{true}, \texttt{false}\}
\end{aligned}$$
*(Clarification against legacy/informal lists: `design`, `spec`, `handle`, and `when` are **Global Reserved Keywords** in Gift v1.0, never contextual identifiers. Conversely, `sealed` is **not** a keyword at all — Gift sum types are closed by default with `| ..` open-enum opt-in, so `sealed` is a 100% free ordinary `LowerIdent`.)*

#### 6.2 Exhaustive 37-Entry Contextual Keyword `FIRST₂` / `FOLLOW₂` Disjointness Proof Table
Every word below is lexed strictly as `TokenKind::LowerIdent`. Outside its exact grammatical slot and $\mathsf{LA}_2$ guard, it parses unconditionally as a variable, field, parameter, function, or module name:

| # | Word | Exclusive Production(s) | Exact $\mathsf{LA}_2$ Trigger Predicate | Disjointness Proof ($\mathsf{LA}_2(\text{kw}) \cap \mathsf{LA}_2(\text{id}) = \emptyset$) |
| :-: | :--- | :--- | :--- | :--- |
| 1 | `any` | `OnOutcome` | In `spec` `on PathList ...`: `LA(1)=="any"` | Only `err`, `any`, `{` allowed in `OnOutcome`. Free `Lower` everywhere else. **LL(1).** |
| 2 | `by` | `HandleDecl`, `Evidence` | After `HandleDecl` `WithClause?` or `SpecClause` expr: `LA(1)=="by"` | `HandleDecl` body starts with `by` or `{`; `by ∉ INFIX(SpecExpr)`. **LL(1).** |
| 3 | `cases` | `SpecClause` (`property`) | After `property SpecName`: `LA(1)=="cases" ∧ LA(2)==IntLit` | Disjoint from `forall` and `(` on `LA(1)`. **LL(2).** |
| 4 | `coherent` | `TopItem` | After `Vis?`: `LA(1)=="coherent" ∧ LA(2)=="handle"` | `handle` is global; no `TopItem` starts with `Lower handle`. **LL(2).** |
| 5 | `compensate` | `LetStmt` | After `LetStmt` `Expr`: `LA(1)=="compensate" ∧ LA(2)=="{"` | `Lower "{"` never continues `Expr` (`RecordLit` requires `Upper "{"`). **LL(2).** |
| 6 | `conserves` | `SpecClause` | At `SpecClause` start: `LA(1)=="conserves"` | Pairwise disjoint from all other 11 `SpecClause` starters on `LA(1)`. **LL(1).** |
| 7 | `const` | `TopItem`/`Stmt`/`Expr`/`TypeParam`/`EffectMember`/`HandlerMember` | `LA(1)=="const" ∧ LA(2) ∈ {fn, let, if, for}` (val/top) or `LA(2)==Upper` (type/member) | `fn, let, if, for` are global keywords and never follow `Lower` in `Expr`; `TypeParam` is `Upper`/`out`/`in`. **LL(2).** |
| 8 | `decide` | `TopItem`, `PrimaryExpr` | `LA(1)=="decide" ∧ LA(2)==StrLit` (same line) | `Lower` is never followed directly by `StrLit` (no juxtaposition). `decide(x)` has `LA(2)=="("`. **LL(2).** |
| 9 | `derive` | `TypeDecl` | After `TypeBody ("when" PureExpr)?`: `LA(1)=="derive" ∧ LA(2)=="("` | Bare `Lower` never continues `TypeBody` or `PureExpr`; only `when`, `derive`, `Semi` follow. **LL(2).** |
| 10 | `dst` | `Evidence` | Immediately after `"by"` in `Evidence`: `LA(1)=="dst"` | `Evidence` accepts only `{smt, induction, rank, dst, trust}`. **LL(1).** |
| 11 | `err` | `OnOutcome` | In `spec` `on PathList ...`: `LA(1)=="err"` | Disjoint from `any` and `{` on `LA(1)`. **LL(1).** |
| 12 | `eventually` | `SpecClause` | At `SpecClause` start: `LA(1)=="eventually"` | Pairwise disjoint from all other `SpecClause` starters on `LA(1)`. **LL(1).** |
| 13 | `example` | `SpecClause` | At `SpecClause` start: `LA(1)=="example"` | Pairwise disjoint from all other `SpecClause` starters on `LA(1)`. **LL(1).** |
| 14 | `exists` | `SpecExpr` | At `SpecExpr` start: `LA(1)=="exists" ∧ LA(2)==Lower` | `Lower Lower` is illegal in `Expr`; `m.exists(k)` has `LA(2)=="("`. **LL(2).** |
| 15 | `expect` | `SpecClause`, `ExpectStmt` | (a) In `example`/`property` header: `LA(1)=="expect"`; (b) `SpecBlock` stmt start: `LA(1)=="expect" ∧ LA(2) ∉ {"=", ".", "("}` | (a) Disjoint from `{`; (b) Inside `SpecBlock`, `expect = 1`, `expect.m()`, `expect(x)` fail `LA(2)` while `expect a == b` parses as `ExpectStmt`. **LL(2).** |
| 16 | `extern` | `TopItem`, `HandleDecl` | (a) `TopItem`: `LA(1)=="extern" ∧ LA(2)==StrLit`; (b) `HandleDecl` after `"by"`: `LA(1)=="extern"` | (a) Only `decide StrLit` shares `LA(2)==StrLit`, disjoint on `LA(1)`; (b) Sole token after `by` in `HandleDecl`. **LL(2).** |
| 17 | `forall` | `property`, `SpecExpr` | (a) `property` header: `LA(1)=="forall" ∧ LA(2)=="("`; (b) `SpecExpr`: `LA(1)=="forall" ∧ LA(2)==Lower` | (a) Dedicated header slot; (b) `Lower Lower` is illegal in `Expr`. **LL(2).** |
| 18 | `forbid` | `SpecClause` | At `SpecClause` start: `LA(1)=="forbid"` | Pairwise disjoint from all other `SpecClause` starters on `LA(1)`. **LL(1).** |
| 19 | `from` | `OnDecl` (`FromClause`) | In `OnDecl` after `ReturnClause?`: `LA(1)=="from" ∧ LA(2)==Upper` | Header after `ReturnClause?` only accepts `from`, `with`, `when`, `{`. `on f(from: T)` is inside `(...)`. **LL(2).** |
| 20 | `induction` | `Evidence` | Immediately after `"by"` in `Evidence`: `LA(1)=="induction"` | Disjoint from `{smt, rank, dst, trust}` on `LA(1)`. **LL(1).** |
| 21 | `init` | `DesignMember` | At `DesignMember` start: `LA(1)=="init" ∧ LA(2)=="("` | Field `init: Bool` has `LA(2)==":"`; `fn init()` starts with global `fn`. **LL(2).** |
| 22 | `must` | `SpecClause` | At `SpecClause` start: `LA(1)=="must"` | Pairwise disjoint from all other `SpecClause` starters on `LA(1)`. **LL(1).** |
| 23 | `on` | `DesignMember`, `SpecDecl`, `SpecClause` | (a) `DesignMember`: `LA(1)=="on" ∧ LA(2)==Lower`; (b) `SpecDecl` header: `LA(1)=="on"`; (c) `SpecClause`: `LA(1)=="on"` | (a) Field `on: Bool` has `LA(2)==":"` $\neq$ `Lower`; (b) Disjoint from `for`, `{`; (c) Disjoint from other `SpecClause` starters. **LL(2).** |
| 24 | `opaque` | `TypeBody` | Immediately after `"="` in `TypeDecl`: `LA(1)=="opaque" ∧ LA(2) ∈ FIRST₁(TypeRef) \ {"."}` | Distinguishes `type Id = opaque Str<32>` (`LA(2)=Upper`) from module-path alias `type T = opaque.Foo` (`LA(2)=="."`)! **LL(2).** |
| 25 | `out` | `TypeParam` (`Variance`) | Inside `TypeParams`: `LA(1)=="out" ∧ LA(2)==Upper` | Regular `TypeParam` starts with `Upper` (`Lower ∩ Upper = ∅`); `const`/`in` disjoint on `LA(1)`. **LL(2).** |
| 26 | `pkg` | `Vis` | Inside `export(...)`: `LA(1)=="pkg"` | Only `pkg \| workspace` legal inside `export(...)`. **LL(1).** |
| 27 | `property` | `SpecClause` | At `SpecClause` start: `LA(1)=="property"` | Pairwise disjoint from all other `SpecClause` starters on `LA(1)`. **LL(1).** |
| 28 | `rank` | `Evidence` | Immediately after `"by"` in `Evidence`: `LA(1)=="rank"` | Disjoint from `{smt, induction, dst, trust}` on `LA(1)`. **LL(1).** |
| 29 | `residual` | `SpecClause` (`conserves`) | After `conserves LabeledSpecExpr`: `LA(1)=="residual"` | Bare `Lower` never continues `SpecExpr`; disjoint from `by` and `Semi`. **LL(1).** |
| 30 | `simulate` | `SpecClause` | At `SpecClause` start: `LA(1)=="simulate"` | Pairwise disjoint from all other `SpecClause` starters on `LA(1)`. **LL(1).** |
| 31 | `smt` | `Evidence` | Immediately after `"by"` in `Evidence`: `LA(1)=="smt"` | Disjoint from `{induction, rank, dst, trust}` on `LA(1)`. **LL(1).** |
| 32 | `states` | `DesignMember` | At `DesignMember` start: `LA(1)=="states" ∧ LA(2)=="{"` | Field `states: Vec<S>` has `LA(2)==":"`; `if states { ... }` is in `Expr`, never `DesignMember`. **LL(2).** |
| 33 | `timeout` | `RaceArm` | At `RaceArm` start inside `race { ... }`: `LA(1)=="timeout" ∧ LA(2)=="("` | Dedicated timer arm in `race`; outside `race` or as `self.timeout(...)` it is ordinary `Lower`. **LL(2).** |
| 34 | `trust` | `Evidence` | Immediately after `"by"` in `Evidence`: `LA(1)=="trust"` | Disjoint from `{smt, induction, rank, dst}` on `LA(1)`. **LL(1).** |
| 35 | `unique` | `SpecClause` | At `SpecClause` start: `LA(1)=="unique"` | Pairwise disjoint from all other `SpecClause` starters on `LA(1)`. **LL(1).** |
| 36 | `within` | `SpecClause` (`eventually`) | After `eventually LabeledSpecExpr`: `LA(1)=="within"` | Bare `Lower` never continues `SpecExpr`; disjoint from `by` and `Semi`. **LL(1).** |
| 37 | `workspace` | `Vis` | Inside `export(...)`: `LA(1)=="workspace"` | Disjoint from `pkg` inside `export(...)`. **LL(1).** |

*(Branches 5 and 6 together establish **Theorem T5**.)*

---

### Branch 7: `PatOr` (`A | B`) vs. Bitwise `|` vs. `ErrorUnion` `|` (and `SumArm` / `FromClause` `|`)

- **Frozen Productions (`APPENDIX_A` L57, L85, L116, L180, L243):**
  1. **Pattern Or (`PatOr`):** `PatOr ::= PatAtom ("|" PatAtom)*` — strictly in **Pat** mode (`match`, `is`, `let`, `catch`).
  2. **Bitwise Or (`BitOrExpr`):** `BitOrExpr ::= BitXorExpr ("|" BitXorExpr)*` — strictly in **Expr** mode (Tier 12).
  3. **Error Union (`ErrorUnion`):** `ErrorUnion ::= ErrorAtom ("|" ErrorAtom)*` — strictly in **Type/ReturnClause** mode after `!`.
  4. **Sum Type Arm (`TypeBody`):** `TypeBody ::= "|" (SumArm ("|" SumArm)*)?` — strictly in **Decl/TypeBody** mode after `=`.
  5. **Typestate Source Set (`FromClause`):** `FromClause ::= "from" UpperIdent ("|" UpperIdent)* "->" UpperIdent` — strictly in **Decl/OnDecl** mode.
- **Mode-Boundary Disjointness Proof:**
  - `PatOr` vs. `BitOrExpr`: In `match x { .A | .B => a | b }`, `=>` ($\notin \mathsf{FIRST}_1(\texttt{PatAtom})$) switches from **Pat** mode to **Expr** mode. In `x is .A | .B && y`, `|` stays in `PatOr`, while `||` and `&&` are distinct 2-char lexer tokens in $\mathsf{FOLLOW}_1(\texttt{Pat})$ that terminate `PatOr` cleanly.
  - `ErrorUnion` vs. `SumArm`: In `TypeBody`, sum types **must** open with a leading `"|"` (`LA(1) == "|"`), whereas function type aliases `type F = fn() -> Int ! E1 | E2` open with `LA(1) == "fn"`. Any `FnType` inside a `SumArm` payload is enclosed in `(...)` (`| Wrap(fn() -> Int ! E1 | E2) | None`), so `)` terminates `ErrorUnion` before the next `SumArm`'s `"|"`.
  - `ErrorUnion` vs. `FromClause`: `from` is $\notin \mathsf{FIRST}_1(\texttt{ErrorAtom})$ (`ErrorAtom` starts with `..` or `Path` where `from` is not followed by `.`), so `ErrorUnion` terminates before `from`, and `->` terminates `FromClause`.

---

### Branch 8: Return-First Signature `-> T ! E with Eff` vs. `-> T` (and `! E`)

- **Frozen Productions (`APPENDIX_A` L78–L86, L158):**
  $$\begin{aligned}
  \texttt{FnDecl} &::= \texttt{"const"?} \texttt{"fn"} \texttt{LowerIdent} \texttt{TypeParams?} \texttt{"("} \texttt{ParamList?} \texttt{")"} \texttt{ReturnClause?} \texttt{WithClause?} \texttt{Block} \\
  \texttt{ReturnClause} &::= \texttt{"->"} \texttt{TypeRef} (\texttt{"!"} \texttt{ErrorUnion})? \;\mid\; \texttt{"!"} \texttt{ErrorUnion} \\
  \texttt{WithClause} &::= \texttt{"with"} \texttt{EffectRow}
  \end{aligned}$$
- **Exact `FIRST₁` / `FOLLOW₁` Disjointness Chain:**
  1. **At `ReturnClause?` (immediately after `")"`):**
     - `-> T [! E]`: $\mathsf{FIRST}_1 = \{\texttt{->}\}$
     - `! E` (void-fallible): $\mathsf{FIRST}_1 = \{\texttt{!}\}$
     - Omitted (`Unit`, infallible): $\mathsf{FOLLOW}_1(\texttt{ReturnClause}) = \{\texttt{with}, \texttt{from}, \texttt{when}, \texttt{\{}, \texttt{;}, \texttt{VIRTUAL\_SEMI}, \texttt{)}, \texttt{,}, \texttt{>}\}$
     All three sets are pairwise disjoint (**LL(1)**).
  2. **At `("!" ErrorUnion)?` (immediately after `TypeRef` inside `ReturnClause`):**
     - Present (`-> T ! E`): $\mathsf{FIRST}_1 = \{\texttt{!}\}$. Crucially, `!` is **never** a postfix operator on `TypeRef` (only `?` is!).
     - Absent (`-> T`): $\mathsf{FOLLOW}_1(\texttt{ReturnClause})$ above, which does NOT contain `!`.
     - Therefore `{"!"} ∩ FOLLOW₁(ReturnClause) = ∅` (**LL(1)**).
  3. **At `WithClause?` (immediately after `ReturnClause?`):**
     - Present (`with Eff`): $\mathsf{FIRST}_1 = \{\texttt{with}\}$ (global keyword, never in `FIRST₁(ErrorAtom)` or `TypeRef`).
     - Absent: $\mathsf{FOLLOW}_1(\texttt{WithClause}) = \{\texttt{from}, \texttt{when}, \texttt{\{}, \texttt{;}, \texttt{VIRTUAL\_SEMI}, \texttt{)}, \texttt{,}, \texttt{>}\}$.
     - `{"with"} ∩ FOLLOW₁(WithClause) = ∅` (**LL(1)**).
  4. **Zero Collision with Body Prefix `!`:** In `fn f() -> T ! E { !flag }`, `{` terminates `ErrorUnion` and switches to `Block` (`Expr` mode), where `!flag` is Tier-19 prefix unary NOT.

---

### Branch 9: `is` Narrowing (`x is .Some(v) && v > 0`) vs. Comparison (`x < y`, `x == y`)

- **Frozen Productions (`APPENDIX_A` L237–L240, L259) & 20-Tier Pratt Lock (Doc `37_` §2.1 `PREC-01`):**
  - Canonical Pratt binding powers: Additive `+` (Tier 16) $>$ Pipeline `|>` (Tier 10) $>$ Relational `==, !=, <, <=, >, >=` (Tier 9, non-assoc) $>$ Pattern Narrowing `is Pat` (Tier 8, non-assoc) $>$ Logical AND `&&` (Tier 7) $>$ Logical OR `||` (Tier 6) $>$ Spec `==>` (Tier 3).
- **Exact Disjointness & Termination Proof:**
  1. `is` is a dedicated global reserved keyword (`TokenKind::Is`), strictly disjoint from all comparison operators `{==, !=, <, <=, >, >=}`.
  2. After consuming `is`, the parser switches deterministically from `Expr` mode to `Pat` mode.
  3. Inside `Pat ::= PatOr ("as" LowerIdent)?`, the only continuation tokens after a `PatAtom` are `|` and `as`.
  4. On `x is .Some(v) && v > 0`: `.Some(v)` parses as `PatAtom`; next token is `&&` $\notin \{\texttt{|}, \texttt{as}\}$, so `Pat` terminates cleanly and returns to `Expr` mode at Tier 7 (`&&`), parsing `v > 0` as Tier-9 `CompareExpr`!
  5. On `a + b is .Some(v)`: `+` (16) $>$ `is` (8) $\implies$ `(a + b) is .Some(v)`.
  6. On `x is .A | .B && v > 0`: `|` stays inside `PatOr`; `&&` terminates `Pat`.
  7. On `!order is .Paid`: Prefix `!` (Tier 19) $>$ `is` (Tier 8) would parse `(!order) is .Paid`; `P0.5` checks if the immediate LHS of `is` is `UnaryExpr::Not` and emits `E-SYN-UNARY-NOT-BEFORE-IS` (`MachineApplicable` fix: `!(order is .Paid)`).

*(Branches 7, 8, and 9 together establish **Theorem T6**.)*

---

### Branch 10: `const let` vs. `let` vs. `var` (and `const fn` / `const if` / `const for`)

- **Frozen Productions (`APPENDIX_A` L30–L41, L78, L198–L207, L323, L328):**
  $$\begin{aligned}
  \texttt{ConstLetDecl} &::= \texttt{"const"} \texttt{"let"} \texttt{Pat} (\texttt{":"} \texttt{TypeRef})? \texttt{"="} \texttt{ConstExpr} \texttt{Semi} \\
  \texttt{LetStmt} &::= \texttt{"const"?} \texttt{"let"} \texttt{Pat} (\texttt{":"} \texttt{TypeRef})? \texttt{"="} \texttt{Expr} (\texttt{"else"} \texttt{Block} \mid \texttt{"compensate"} \texttt{Block})? \texttt{Semi} \\
  \texttt{VarStmt} &::= \texttt{"var"} \texttt{LowerIdent} (\texttt{":"} \texttt{TypeRef})? \texttt{"="} \texttt{Expr} \texttt{Semi}
  \end{aligned}$$
- **Exact `FIRST₂` Disjointness Across Scopes:**

| Scope | Production | Exact $\mathsf{FIRST}_2$ Set | Disjointness |
| :--- | :--- | :--- | :--- |
| **`TopItem`** (after `Vis?`) | `ConstLetDecl` | $\{(\texttt{"const"}, \texttt{let})\}$ | Pairwise disjoint on `LA(2)` from `FnDecl` $\{(\texttt{"const"}, \texttt{fn}), (\texttt{fn}, \texttt{Lower})\}$. Bare `let`/`var` are **illegal** at `TopItem` (zero global mutable state, Doc `77_`). |
| **`Stmt`** (inside `Block`) | `LetStmt(const)` | $\{(\texttt{"const"}, \texttt{let})\}$ | `let`, `if`, `for`, `var` are all **Global Reserved Keywords** and can NEVER follow a `LowerIdent` in `Expr`. |
| **`Stmt`** (inside `Block`) | `LetStmt(runtime)` | $\{(\texttt{let}, t) \mid t \in \mathsf{FIRST}_1(\texttt{Pat})\}$ | `LA(1) == let` $\neq$ `var`, `Lower("const")`. |
| **`Stmt`** (inside `Block`) | `VarStmt` | $\{(\texttt{var}, \texttt{Lower})\}$ | `LA(1) == var` $\neq$ `let`, `Lower("const")`. |
| **`Stmt` / `Expr`** | `IfExpr(const)` / `ForExpr(const)` | $\{(\texttt{"const"}, \texttt{if})\}$, $\{(\texttt{"const"}, \texttt{for})\}$ | Disjoint on `LA(2)` from `const let` and from `Lower("const")` exprs (`const + 1`, `const(x)`). |
| **`TypeParam` / `EffectMember`** | Const generic / assoc const | $\{(\texttt{"const"}, \texttt{Upper})\}$ | `LA(2) == Upper`, disjoint from `fn` / `out` / `in` / bare `Upper`. |

---

### Branch 11: `extern "c"` / `extern "rust"` (`extern` Effect & External Handler Binding)

- **Frozen Productions (`APPENDIX_A` L32, L94; Doc `80_` §1):**
  $$\begin{aligned}
  \texttt{TopItem} &::= \texttt{Vis?} \bigl(\dots \mid (\texttt{"extern"} \texttt{StrLit})? \texttt{EffectDecl} \mid \dots \bigr) \\
  \texttt{HandleDecl} &::= \dots \texttt{WithClause?} \bigl(\texttt{"by"} \texttt{"extern"} \texttt{StrLit} \texttt{StrLit} \texttt{Semi} \mid \texttt{"\{"} \texttt{HandlerMember*} \texttt{"\}"}\bigr)
  \end{aligned}$$
- **Exact `FIRST₂` Disjointness Proof:**
  1. **At `TopItem` (after `Vis?`):**
     - `extern "c" effect ...` / `extern "rust" effect ...`: $\mathsf{FIRST}_2 = \{(\texttt{"extern"}, \texttt{StrLit})\}$.
     - Only `DecideDecl` (`decide "reason" { ... }`) also has `LA(2) == StrLit`, and it is disjoint on `LA(1)` (`"decide" ≠ "extern"`).
     - All other `TopItem`s start with global keywords (`use`, `type`, `effect`, `fn`, `handle`, `spec`, `design`) or contextual `("coherent", "handle")`, `("const", "fn" | "let")`.
     - **Bare `extern effect` Guard:** Because `APPENDIX_A` requires an explicit ABI string (`"c"` or `"rust"`), writing bare `extern effect Foo {}` has `(LA(1), LA(2)) = ("extern", "effect")` which matches no valid `TopItem`; `P0.5` detects `LA(1)=="extern" ∧ LA(2)=="effect"` and emits a targeted diagnostic (`E-SYN-EXTERN-MISSING-ABI`, `MachineApplicable`: insert `"c"`).
  2. **At `HandleDecl` body (after `WithClause?`):**
     - External binding (`by extern "c" "sym"`): $\mathsf{FIRST}_2 = \{(\texttt{"by"}, \texttt{"extern"})\}$.
     - Inline handler (`{ ... }`): $\mathsf{FIRST}_1 = \{\texttt{\{}\}$.
     - Strictly **LL(1)** disjoint on `LA(1)`.
  3. **Outside `TopItem` / `HandleDecl`:** `extern` is an ordinary `LowerIdent` (`let extern = true`).

---

### Branch 12: `spec Name(params)` Clauses (`when` / `must` / `forbid` / `conserves` / `eventually` / `by`)

- **Frozen Productions (`APPENDIX_A` L120–L145):**
  $$\begin{aligned}
  \texttt{SpecDecl} &::= \texttt{"spec"} \texttt{UpperIdent?} (\texttt{"("} \texttt{ParamList?} \texttt{")"})? ((\texttt{"for"} \mid \texttt{"on"}) \texttt{Path})? \texttt{"\{"} \texttt{SpecClause*} \texttt{"\}"} \\
  \texttt{LabeledSpecExpr} &::= \texttt{StrLit} \texttt{":"} \texttt{SpecExpr} \mid \texttt{SpecExpr} \\
  \texttt{Evidence} &::= \texttt{"by"} (\texttt{"smt"} \texttt{NamedArgs?} \mid \texttt{"induction"} \texttt{"("} \texttt{IdentList} \texttt{")"} \mid \texttt{"rank"} \texttt{"("} \texttt{SpecExpr} \texttt{")"} \mid \texttt{"dst"} \texttt{NamedArgs?} \mid \texttt{"trust"} \texttt{NamedArgs})
  \end{aligned}$$
- **Exact `FIRST₂` / `FOLLOW₂` Disjointness Proofs:**
  1. **`SpecDecl` Header Cascade (Strictly LL(1)):** After `"spec"`, the 4 optional/mandatory header slots have pairwise disjoint `FIRST₁` sets:
     $$\underbrace{\{\texttt{Upper}\}}_{\text{Name?}} \;\cap\; \underbrace{\{\texttt{(}\}}_{\text{(ParamList?)?}} \;\cap\; \underbrace{\{\texttt{for}, \texttt{"on"}\}}_{\text{Target?}} \;\cap\; \underbrace{\{\texttt{\{}\}}_{\text{Body}} = \emptyset$$
  2. **All 12 `SpecClause` Starters Inside `spec { ... }`:**
     - `when`, `must`, `forbid`, `conserves`, `eventually`, `unique`, `on`, `example`, `property`, `simulate`, `fn`, `let`: 12 pairwise disjoint singletons on `LA(1)` (**LL(1)**).
     - `const fn` / `const let`: `LA(1) == "const"` + `LA(2) ∈ {fn, let}` (**LL(2)**).
  3. **`LabeledSpecExpr` (`"label": expr` vs. string-starting `SpecExpr`):**
     $$\mathsf{FIRST}_2(\texttt{StrLit ":" SpecExpr}) = \{(\texttt{StrLit}, \texttt{:})\}, \qquad \mathsf{FIRST}_2(\texttt{SpecExpr}) \not\ni (\texttt{StrLit}, \texttt{:})$$
     Because `:` never follows `StrLit` in `Expr`, `must "positive": x > 0` and `must "abc".len_bytes() == 3` (`LA(2) = "."`) are **100% LL(2) disjoint**!
  4. **Trailing Sub-Clauses (`residual`, `within`, `in`/`for`, `by`) & `Evidence`:**
     - After `LabeledSpecExpr`, none of the contextual words `residual`, `within`, `by` is in $\mathsf{INFIX}(\texttt{SpecExpr})$. Thus $\mathsf{FOLLOW}_1(\texttt{SpecExpr})$ dispatches cleanly in **LL(1)**:
       - In `conserves`: `LA(1) ∈ {"residual", "by", ";", VIRTUAL_SEMI, "}"}` — pairwise disjoint!
       - In `eventually`: `LA(1) ∈ {"within", "by", ";", VIRTUAL_SEMI, "}"}` — pairwise disjoint!
       - In `unique`: `LA(1) ∈ {in, for}` (both global keywords, disjoint on `LA(1)`).
     - Immediately after `"by"` in `Evidence`: `LA(1) ∈ {"smt", "induction", "rank", "dst", "trust"}` — 5 pairwise disjoint singletons (**LL(1)**).
  5. **Quantifiers in `SpecExpr` (`forall`/`exists`):** `LA(1) ∈ {"forall", "exists"} ∧ LA(2) == Lower` is strictly **LL(2)** disjoint from function calls `forall(xs)` (`LA(2) == "("`) because `Lower Lower` cannot occur in `Expr`.

*(Branches 10, 11, and 12 together establish **Theorem T7**.)*

---

## Part 3: Lossless Round-Trip Theorem (`parse(fmt(ast, trivia)) == ast`) & Idempotency Proof

### 3.1 Formal Algebraic Model of `gift-syntax` + `gift fmt`

Define the semantic and syntactic domains:
- $\mathcal{S}_{\text{valid}} \subset \text{UTF-8}^*$: the set of syntactically valid Gift v1.0 source files (`parse_cst` emits 0 `E-LEX-*` and 0 `E-SYN-*` errors).
- $\mathcal{C}$: immutable Red-Green Concrete Syntax Trees (storing every token and trivia byte verbatim via `GreenNodeData` / `GreenTokenData`, Doc `55_` §2.1).
- $\mathcal{A}$: span-erased, trivia-erased Abstract Syntax Trees.
- $\mathcal{T}$: `TriviaMap` projections `(leading, trailing, dangling, eof)` mapping each `NodeId` to its `AttachedComment`s and saturating `blank_lines ∈ {0, 1, 2}` (Doc `55_` §2.2).
- $\mathcal{D}$: the **Align-Free Wadler-Lindig `Doc` algebra** (`Empty`, `Text`, `Line`, `SoftLine`, `HardLine`, `BlankLine`, `Indent(2|4, d)`, `Group(g, d)`, `IfBreak(b, f)`, `Opaque(raw_slice)`, `Concat`, Doc `55_` §3.1).

Define the deterministic pipeline morphisms (with canonical `max_width` $W = 100$):
$$\begin{aligned}
\mathsf{parse\_cst} &: \text{UTF-8}^* \to \mathcal{C} &
\mathsf{text} &: \mathcal{C} \to \text{UTF-8}^* \\
\mathsf{ast} &: \mathcal{C} \to \mathcal{A} &
\mathsf{trivia} &: \mathcal{C} \to \mathcal{T} \quad (\texttt{build\_trivia\_map}) \\
\mathsf{norm} &: \mathcal{A} \times \mathcal{T} \to \mathcal{A}_{\text{norm}} \times \mathcal{T}_{\text{norm}} &
\mathsf{lower} &: \mathcal{A}_{\text{norm}} \times \mathcal{T}_{\text{norm}} \to \mathcal{D} \quad (\text{Rules } \texttt{F1}\text{--}\texttt{F12}) \\
\mathsf{render}_W &: \mathcal{D} \to \mathcal{S}_{\text{valid}} &
\mathsf{fmt}(s) &\triangleq \mathsf{render}_W\bigl(\mathsf{lower}\bigl(\mathsf{norm}\bigl(\mathsf{ast}(\mathsf{parse\_cst}(s)),\; \mathsf{trivia}(\mathsf{parse\_cst}(s))\bigr)\bigr)\bigr)
\end{aligned}$$

---

### 3.2 Supporting Lemmas (L1–L4)

#### Lemma L1 (Byte-Exact CST Losslessness)
*For every UTF-8 input $s \in \text{UTF-8}^*$ (including syntactically malformed files), $\mathsf{text}(\mathsf{parse\_cst}(s)) = s$.*

**Proof.** Every byte of $s$ is placed into exactly one `GreenTokenData` (either a syntactic token, a trivia token, or an error token inside `SyntaxKind::Error`) in strict monotonic byte order without dropping or mutating bytes. Inductively, `text(Node(c_1, ..., c_k)) = text(c_1) · ... · text(c_k)`, so the root concatenation equals $s$ byte-for-byte. $\blacksquare$

#### Lemma L2 (ASI-Preserving Line-Break Soundness of $\mathsf{lower}$)
*For every $(A, T) \in \mathcal{A}_{\text{norm}} \times \mathcal{T}_{\text{norm}}$ and every line break emitted by $\mathsf{render}_W(\mathsf{lower}(A, T))$ between adjacent non-trivia tokens $(t_{\text{prev}}, t_{\text{next}})$:*
1. *If the break lies strictly inside a single expression, type, pattern, or declaration header, then $\mathsf{InsertVirtualSemi}_M(C, t_{\text{prev}}, t_{\text{next}}, t_{\text{next}+1}) = \bot$.*
2. *If the break lies between two consecutive statements, members, clauses, or top-level items (where `Semi` is required), then $\mathsf{InsertVirtualSemi}_M(C, t_{\text{prev}}, t_{\text{next}}, t_{\text{next}+1}) = \top$.*

**Proof.** By exhaustive structural induction over all 12 lowering rules `F1`–`F12` (Doc `55_` §3.2):
- Inside `(...)`, `[...]`, `<...>` (`F1`, `F2` params, `BracketExpr`, `TypeArgs`): $\mathsf{AsiMode}(C) = \mathsf{OFF}$, so $\mathsf{InsertVirtualSemi} = \bot$ unconditionally.
- Inside ASI-ON containers, $\mathsf{lower}$ emits `Line`/`SoftLine`/`HardLine` **inside** an expression/clause strictly in two configurations:
  - *After* a token in $\mathcal{S}_{\text{trail}}$ (`=`, `,`, `:`, `{`, `=>`, trailing binary ops) $\implies$ Rule ASI-2 yields $\bot$.
  - *Before* a token in $\mathcal{C}_{\text{expr}}$ (`|>`, `??`, `&&`, `||`, `==>`, `<==>`, `catch`, `else`, `is`, `as`), `.LowerIdent` (`DotCont = true`), or $\mathcal{C}_{\text{clause}}$ (`->`, `!`, `with`, `from`, `by`, `when`, `residual`, `within`, `expect`, `compensate`, `derive`) $\implies$ Rule ASI-3 / ASI-3a yields $\bot$.
- $\mathsf{lower}$ **never** emits a break after `return`/`break` before its operand (ASI-4), **never** emits a break before postfix `(`, `[`, `<T>` (ASI-4), and **never** emits a break before `.UpperIdent` (ASI-3a).
- Between consecutive statements/items (`F9`), $t_{\text{prev}} \in \mathcal{S}_{\text{end}}$ and $t_{\text{next}} \notin (\mathcal{C}_{\text{expr}} \cup \mathcal{C}_{\text{clause}})$, so $\mathsf{InsertVirtualSemi} = \top$.
- Inside `"""..."""` / `r"""..."""` / `b"""..."""` (`F8`), `Doc::Opaque` emits `raw_slice` byte-verbatim without altering the closing-fence strip prefix $P$, so $\mathsf{Dedent}$ yields the exact same literal value. $\blacksquare$

#### Lemma L3 (`TriviaMap` Attachment Bijection on Formatted Output)
*For every normalized pair $(A, T) \in \mathsf{Im}(\mathsf{norm})$, let $y = \mathsf{render}_W(\mathsf{lower}(A, T))$. Then $\mathsf{trivia}(\mathsf{parse\_cst}(y)) = T$.*

**Proof.** Check all 4 classification rules of `build_trivia_map` (Doc `55_` §2.2):
1. **File-Top `//!` (`DocInner`):** Emitted at file offset 0 before the first `TopItem` $\implies$ re-attaches to `SourceFile` (`NodeId(0)`) as `leading`.
2. **Trailing Same-Line Comments:** Emitted on the same line immediately after the owner node (and *after* `,` on `match`/`race`/record arms so `,` is never commented out) $\implies$ `same_line_as_prev = true`, `same_line_as_next = false`, lifting back to the exact same highest ending ancestor `A` as `trailing`. Inline `/* ... */` before a same-line token stays `same_line_as_next = true`, lifting back as `leading` on `next_tok`'s owner.
3. **Dangling Container-End Comments:** Emitted indented inside container `C` immediately before `}` / `)` / `]` $\implies$ re-attaches as `dangling` on `C`.
4. **Leading Comments & Blank Lines:** Emitted on their own line immediately before owner `B`, with `blank_lines_before, blank_lines_after ∈ {0, 1}` preserved via `BlankLine` / `HardLine` $\implies$ re-attaches as `leading` on `B` with identical blank-line counts.
5. **`W-FMT-REDUNDANT-BY-SMT` Elision Safety (`F6`):** Trailing comments on `must p by smt // note` attach to `SpecClause` (not `Evidence`), so eliding `by smt` emits `must p // note` and re-attaches identically to `SpecClause`. $\blacksquare$

#### Lemma L4 (Normalization Idempotency & `L0-HIR` Semantic Equivalence)
*$\mathsf{norm} \circ \mathsf{norm} = \mathsf{norm}$, and for every $s \in \mathcal{S}_{\text{valid}}$, $\mathsf{HIR}(\mathsf{fmt}(s)) \equiv_{\text{span-erased}} \mathsf{HIR}(s)$.*

**Proof.** Every transformation in $\mathsf{norm}$ is an algebraic projection ($p \circ p = p$) that preserves `L0-HIR` semantics:
1. Sorting top-level `use` groups (`F1`) & `UseItem`s: $\text{sort}(\text{sort}(X)) = \text{sort}(X)$; imports are unordered set bindings in `P1.0`.
2. Sorting `with` effect rows with `..E` last (`F2`): idempotent total order; Remy effect rows are commutative/associative sets in `L0-HIR`.
3. Stripping redundant end-of-line `;` and optional trailing `,`: erased in `L0-HIR`.
4. Eliding bare `by smt` (`F6`) and empty unit-state braces `.Released {}` $\to$ `.Released` (`F11`, when 0 fields and 0 dangling comments): once stripped, absent on pass 2; lower identically to `DefaultSmt` and `ContextualCtor("Released", [])`.
5. Clamping blank lines (`F9`): $\min(1, \min(1, k)) = \min(1, k)$; blank lines are erased in `L0-HIR`.
6. Never reordering declarations (`F10` read-only) and never re-sorting `! E1 | E2` (`F12`): preserves author order identically. $\blacksquare$

---

### 3.3 Main Round-Trip, Idempotency & Diff-Locality Theorems

#### Theorem T8 (Lossless AST & Trivia Round-Trip Theorem)
*For every syntactically valid Gift v1.0 file $s \in \mathcal{S}_{\text{valid}}$:*
$$\mathsf{ast}\bigl(\mathsf{parse\_cst}(\mathsf{fmt}(s))\bigr) \;\equiv_{\text{norm}}\; \mathsf{ast}\bigl(\mathsf{parse\_cst}(s)\bigr)$$
*Moreover, for every normalized pair $(A, T) \in \mathsf{Im}(\mathsf{norm})$:*
$$\bigl(\mathsf{ast}(\mathsf{parse\_cst}(\mathsf{render}_W(\mathsf{lower}(A, T)))),\; \mathsf{trivia}(\mathsf{parse\_cst}(\mathsf{render}_W(\mathsf{lower}(A, T))))\bigr) \;=\; (A, T)$$

**Proof.** Let $y = \mathsf{render}_W(\mathsf{lower}(A, T))$. By **Lemma L2**, every line break in $y$ preserves the exact `VIRTUAL_SEMI` boundary behavior of $A$, and every `Doc::Opaque` multiline literal preserves its exact bytes and strip prefix $P$. By **Theorems T1–T7**, $\mathcal{M}_{\text{lex}}$ and the LL(2)+$O(N)$ parser $\mathsf{parse\_cst}$ are deterministic functions of the token stream and `leading_nl` / `glued` flags, so re-parsing $y$ reconstructs the exact normalized syntax tree $A$. By **Lemma L3**, `build_trivia_map` on $\mathsf{parse\_cst}(y)$ reconstructs the exact `TriviaMap` $T$. Composing with **Lemma L4** yields $\mathsf{ast}(\mathsf{parse\_cst}(\mathsf{fmt}(s))) \equiv_{\text{norm}} \mathsf{ast}(\mathsf{parse\_cst}(s))$. $\blacksquare$

#### Theorem T9 (Strict Formatter Idempotency)
*For every syntactically valid Gift v1.0 source file $s \in \mathcal{S}_{\text{valid}}$:*
$$\mathsf{fmt}\bigl(\mathsf{fmt}(s)\bigr) \;=\; \mathsf{fmt}(s)$$

**Proof.** Let $(A_1, T_1) = \mathsf{norm}(\mathsf{ast}(\mathsf{parse\_cst}(s)), \mathsf{trivia}(\mathsf{parse\_cst}(s)))$, $D_1 = \mathsf{lower}(A_1, T_1)$, and $y = \mathsf{fmt}(s) = \mathsf{render}_W(D_1)$. On the second pass:
$$\begin{aligned}
(A_2, T_2) &= \mathsf{norm}\bigl(\mathsf{ast}(\mathsf{parse\_cst}(y)),\; \mathsf{trivia}(\mathsf{parse\_cst}(y))\bigr) \\
&= \mathsf{norm}(A_1, T_1) \quad && \text{(by Theorem T8)} \\
&= (A_1, T_1) \quad && \text{(by Lemma L4)}
\end{aligned}$$
Because $\mathsf{lower}$ is a pure function of $(A, T)$ (inspecting zero original horizontal whitespace or original line-break choices), $D_2 = \mathsf{lower}(A_2, T_2) = \mathsf{lower}(A_1, T_1) = D_1$. Because $\mathsf{render}_W$ is a pure deterministic function of $(D, W)$ with fixed $W = 100$ (and any trailing `//` comment inside a `Group` carries `HardLine`, causing `fits()` to return `false` identically on both passes — eliminating width-threshold oscillation), $\mathsf{fmt}(y) = \mathsf{render}_W(D_2) = \mathsf{render}_W(D_1) = y = \mathsf{fmt}(s)$. $\blacksquare$

#### Theorem T10 (Zero Column Alignment & $O(1)$ Diff Locality)
*In $\mathsf{fmt}(s)$, the starting column of any token on line $\ell$ is strictly independent of token lengths on any other line $\ell' \neq \ell$, and editing any single token on line $\ell$ produces $0$ sibling-line diffs.*

**Proof.** The algebra $\mathcal{D}$ contains no `Align` / `TabStop` / `PadTo` combinator. Indentation changes strictly via `Indent(n, inner)` with $n \in \{2, 4\}$ determined solely by syntactic nesting depth, and `Flat`-mode `Line` always emits a single ASCII space `0x20`. Hence no column coordinate depends on sibling line widths, and any edit either modifies 1 line in place or toggles `Flat`/`Break` for its single enclosing `Group` with 0 sibling-line churn. $\blacksquare$

---

## 4. Constitutional & Mechanical Closure Sign-Off

| Verification Dimension | Frozen Gift v1.0 Metric | Proof Reference | Status |
| :--- | :--- | :--- | :---: |
| **Grammar Closure (`APPENDIX_A_FROZEN_EBNF.ebnf`)** | 169 productions, 17 terminals, 0 undef, 0 unused, 0 left-rec | Doc `81_` §1.3 | **VERIFIED** |
| **Keyword Budget (Laws 4–6)** | 7 constructs, 0 `@`, 30 global + 37 contextual keywords | Part 2 Branch 6 | **PROVEN** |
| **Lexer & Bidi Hygiene (Law 7, A24)** | Single-pass $O(M)$ DFA, bounded `interp_stack`, 12-codepoint `E-LEX-BIDI` | Theorem T1 | **PROVEN** |
| **Two-Sided ASI Safety** | Closed-form $\mathsf{InsertVirtualSemi}_M$, ASI-1..ASI-4 + ASI-3a | Theorem T2 | **PROVEN** |
| **LL(2) + $O(N)$ Parsing Complexity** | All 12 high-risk branches proven disjoint; `failed_lt` $\le 2N$; flat paren scan $\le N$ | Theorems T3–T7 | **PROVEN** |
| **Lossless Round-Trip & Idempotency** | `parse(fmt(A, T)) == (A, T)`, `fmt(fmt(s)) == fmt(s)`, $O(1)$ diff locality | Theorems T8–T10 | **PROVEN** |
| **Wall 2 TCB & Pure Design (Laws 2, 12)** | Zero `.rs` implementation; `+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` | Constitutional Lock | **PASS** |
