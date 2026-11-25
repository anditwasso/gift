# 87. Gift v1.0 Irreversible Lock A24: String, Unicode 16.0.0, Grapheme Cluster, Byte Slice & Source Encoding Permanent Contract

> **Document ID:** `87_CLASS_A_STRING_UNICODE_GRAPHEME_AND_SOURCE_ENCODING_CONTRACT.md`  
> **Milestone:** Milestone 41 — Pure Design Only (Zero Rust Implementation, Law 2)  
> **Problem Solved:** **v1.0 Irreversible Class A24** — Permanently Locking UTF-8 Source File Encoding, Strict ASCII Identifier Security (Law 7 Reconciliation), Trojan Source (`E-LEX-BIDI`) Rejection, Runtime `Str<N>`/`Text` UTF-8 Invariants, Permanent Ban on `s[i]` Indexing (`E-TYP-NO-STR-INDEX`), Complete Literal/Escape/Multiline Grammar, Immutable Unicode 16.0.0 Table Pinning for Bit-Exact DST, and `TaintGate` Normalization × `Eq`/`Hash`/`spec` Semantics  
> **Constitutional Authority:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`), `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (M32), `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` (M33), `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (M34), `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md` (M36), `66_V1_LOCK_LITERALS_COLLECTIONS_MAPS_BYTES_AND_FORMATTING.md` (M39), `68_V1_LOCK_STD_PRELUDE_MAIN_ENTRYPOINT_AND_REEXPORTS.md` (M39), `74_V1_LOCK_EQUALITY_ORDERING_HASHING_AND_NUMERIC_COERCION.md` (M40), `81_V1_LOCK_FINAL_EBNF_SYNC_AND_COMPLETE_CLASS_A_MATRIX.md` (M40), and `APPENDIX_A_FROZEN_EBNF.ebnf` (M40 169-Prod SSOT)  
> **Budget Impact:** **`+0` global keywords** (frozen at 30, Law 6) · **`+0` `@` tokens** (Law 4) · **`+0` top-level constructs** (frozen at 7, Law 5) · **`+0` frozen stdlib modules** (frozen at 30) · **`+0` EBNF productions** (reuses M40 169-prod closed grammar & 17 lexical terminals) · **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB** (Law 12) · **Zero `.rs` implementation** (Law 2)

---

## Executive Summary

Source encoding, identifier character sets, string indexing semantics, literal escape grammars, and Unicode version pinning are among the most **permanently irreversible** design decisions in any programming language. Once a v1.0 ecosystem ships:
- Allowing UTF-8 BOMs, non-UTF-8 encodings, or unescaped Bidi overrides creates permanent supply-chain vulnerabilities (Trojan Source, CVE-2021-42574) and breaks deterministic source hashing (`GFTSPAN2`, `GFI1 v2`).
- Permitting $O(1)$ arbitrary string indexing `s[i]` permanently locks in either UTF-8 byte-boundary panics (Rust's `&s[0..1]` crash on `"€"`), broken UTF-16 code-unit indexing (Java/JS/C# surrogate-pair corruption), or $O(n)$ hidden latency masquerading as $O(1)$ indexing.
- Linking runtime Unicode operations (`graphemes()`, `NFC`/`NFKC`, `UTS #39`) to host OS / libc / ICU tables permanently breaks cross-platform **Deterministic Simulation Testing (DST)** and distributed state-machine replication.
- Leaving `Eq`/`Hash` uncoupled from `TaintGate` Unicode normalization allows canonically equivalent strings (`"é"` vs `"e\u{0301}"`) and cross-script homoglyphs (`"раypal"` vs `"paypal"`) to bypass `unique` invariants and ledger keys.

This specification permanently locks **v1.0 Irreversible Class A24** across six mutually reinforcing sub-locks while reconciling every prior Milestone 24–40 string and lexer contract into one zero-drift SSOT:

### M41-A24 Irreversible Lock Summary

| Sub-Lock | Canonical v1.0 Contract | Static Enforcement / Proof | Zone Scope | Wall 2 TCB |
| :--- | :--- | :--- | :---: | :---: |
| **A24.1 Source Encoding Hygiene** | Every `.gift` file MUST be valid RFC 3629 UTF-8 with **zero BOM** (`E-LEX-UTF8-BOM`), **zero lone surrogates** (`E-LEX-INVALID-UTF8`), **zero raw NUL** (`E-LEX-NUL-BYTE`), and **zero lone `\r`** (`E-LEX-BARE-CR`; `\r\n` normalized to `\n`). | `P0.0` single-pass UTF-8 scanner validates full file before tokenization; deterministic byte spans for `GFTSPAN2` & `GFI1 v2`. | Compiler (`P0.0`) | `+0` LOC |
| **A24.2 Strict ASCII Identifiers (Law 7 Reconciliation)** | All 30 global keywords, 37 contextual keywords, `UpperIdent` (`[A-Z][A-Za-z0-9]*`), and `LowerIdent` (`[a-z][a-z0-9_]* \| _[a-z0-9_]+`) are **strictly ASCII** (`E-LEX-NON-ASCII-IDENT`). Full UTF-8 Unicode 16.0.0 is allowed in comments, doc comments, string/char literals, and `as "..."` wire aliases. | `P0.0` lexer enforces Law 7 case stratification without UAX #31 tables (`+0` Unicode version coupling in lexer; 100% immune to code homoglyphs). | Compiler (`P0.0`) | `+0` LOC |
| **A24.3 Trojan Source Bidi Ban (`E-LEX-BIDI`)** | All **12 Unicode Bidi control characters** (`U+202A..=202E`, `U+2066..=2069`, `U+200E..=200F`, `U+061C`) are **statically rejected** in raw form across identifiers, comments, strings, multiline strings, raw strings, and char literals. Only explicit `\u{...}` escapes are permitted inside escaped string/char literals. | `P0.0` emits **`E-LEX-BIDI`** (`MachineApplicable` escape/strip fix; permanently aliases legacy `E-LEX-UNICODE-BIDI` & `E-LEX-BIDI-TROJAN-SOURCE`). | Compiler (`P0.0`) | `+0` LOC |
| **A24.4 Runtime String Semantics & `s[i]` Ban** | `Str<N>` (Zone A `#![no_std]` zero-alloc `BoundedStr<N>`) and `Text` (Zone B `CowArc<str>`) ALWAYS uphold the valid UTF-8 invariant. Arbitrary indexing `s[i]` / `s[i..j]` is **permanently banned** (`E-TYP-NO-STR-INDEX`), and bare `.len()` is banned (`E-API-AMBIGUOUS-STR-LEN`) in favor of the explicit 3-axis API: `.len_bytes()`/`.bytes()`/`.slice_bytes()` (Zone A/B $O(1)$), `.count_scalars()`/`.chars()` (Zone A/B $O(n)$), and `.graphemes()`/`.count_graphemes()` (UAX #29 Unicode 16.0.0, Zone B/C only; `E-ZON-UNICODE-TABLES-IN-ZONE-A`). | `P1.0` rejects `Index` on `Str<N>`/`Text` and enforces Zone A table/alloc isolation (`E-ZON-TEXT-ALLOC-IN-ZONE-A`, `E-ZON-UNICODE-TABLES-IN-ZONE-A`). | Zone A (`Str<N>`, `Char`, `BoundedBytes<N>`) + Zone B (`Text`, `Bytes`) | `+0` LOC |
| **A24.5 Complete Literal, Escape, Raw & Multiline Grammar** | Exact `P0.0` DFA for all 10 literal forms (`"..."`, `"""..."""`, `r"..."`/`r#"..."#`, `r"""..."""`, `'c'`, `b"..."`, `b"""..."""`, `br"..."`/`br#"..."#`, `b'c'`, `x"..."`), exact escape set (`\n`, `\r`, `\t`, `\\`, `\"`, `\'`, `\{`, `\}`, `\0`, `\xHH`, `\u{H..HHHHHH}` with 7-bit `\xHH` guard in UTF-8 literals), and deterministic closing-fence strip-prefix dedent law (`E-LEX-MULTILINE-INDENT`). | `P0.0` zero-backtracking DFA + `interp_stack` v2 (`66_` A3.3); `StaticLiteral` vs `InterpStr` split in `APPENDIX_A_FROZEN_EBNF.ebnf`. | Compiler (`P0.0` / `P1.0`) | `+0` LOC |
| **A24.6 Unicode 16.0.0 Pinning & `TaintGate` × `Eq`/`Hash`/`spec`** | Immutable **Unicode 16.0.0** static `.rodata` tries (`gift-unicode-data`, SHA-256 pinned in `gift.lock`, `unicode_ver: (16, 0, 0)` in `GFI1 v2`/`GFC1 v2`) — zero OS/libc/ICU dependency. `TaintGate` normalizes `Untrusted<Text>`/`Untrusted<Str<N>>` (NFC/NFKC + Stream-Safe 30-combining-mark bomb guard + post-norm byte cap + UTS #39 `ConfusableSkeleton`) into sealed canonical types whose exact UTF-8 byte `Eq`/`Hash` equals canonical Unicode equivalence. | `P3.0` Mode 3 IFC (`E-SEC-UNTRUSTED-SINK`), `P6` `QF_LIA` length proofs (`+0` `QF_S` string theory), `gift sim` bit-exact DST across OS/arch. | Zone A (`0 B` UCD) + Zone B (UCD tries) + Zone C (IDNA/collation) | `+0` LOC |

---

## 1. Problem Statement: Why Class A24 Is Irreversible Post-v1.0

1. **Source Encoding & Trojan Source Supply-Chain Integrity:** If a language accepts non-UTF-8 source files, UTF-8 BOMs, or raw Unicode Bidi override characters in comments and strings, security-critical code reviews can be visually spoofed (CVE-2021-42574: an early `return` or commented-out authorization check rendered in reversed visual order). Banning Bidi overrides and BOMs retroactively breaks existing source repositories; locking them at v1.0 eliminates the entire attack class at `P0.0`.
2. **The UAX #31 vs. Law 7 Case-Stratification Collision:** Gift's zero-turbofish `f<T>(x)`, leading-dot `.Paid`, and unambiguous `match` patterns depend fundamentally on Law 7's lexer-enforced case partition (`UpperIdent` vs. `LowerIdent`). Because the majority of Unicode scripts (CJK, Arabic, Hebrew, Devanagari, Thai, Hangul) are **caseless**, adopting UAX #31 Unicode identifiers would shatter Law 7 and reintroduce homoglyph supply-chain attacks (`а` Cyrillic vs. `a` Latin). Reconciling this permanently before v1.0 locks the lexer forever.
3. **The `s[i]` Indexing & `.len()` Ambiguity Scar:** Across Python, Go, Java, JavaScript, and Rust, string indexing and `.len()` are perennial sources of production bugs:
   - Byte-indexed `s[i]` in Go returns raw bytes (corrupting multi-byte UTF-8) and in Rust panics at runtime on non-character boundaries.
   - Code-unit-indexed `s[i]` in Java/JS/C# splits UTF-16 surrogate pairs (`"🚀".length == 2`).
   - Scalar-indexed `s[i]` in Python/Swift splits multi-scalar extended grapheme clusters (`"👨‍👩‍👧‍👦"`, `"🇸🇬"`, `"e\u{0301}"`).
   Banning `s[i]` and bare `.len()` at v1.0 forces every byte, scalar, and grapheme boundary to be explicit and panic-free.
4. **Unicode Version Drift & DST Replay Divergence:** If `std.text` delegates `graphemes()` or `NFKC` to OS/libc/ICU libraries, two nodes running Linux glibc 2.39 and macOS 15 compute different grapheme counts and normalization outputs for the same input — silently breaking Raft/Paxos deterministic state machines, `gift sim` replays, and `GFC1 v2` proof reproducibility.
5. **The `Eq`/`Hash` vs. Unicode Equivalence Trap:** Raw UTF-8 byte equality treats NFC `"é"` (`0xC3 0xA9`) and NFD `"e\u{0301}"` (`0x65 0xCC 0x81`) as unequal. Without type-level `TaintGate` canonicalization (`NfcText`, `NfcStr<N>`, `Safe<Username>` with `ConfusableSkeleton`), `unique` constraints and `Map`/`Set` keys are trivially bypassed by unnormalized or confusable user input.

---

## 2. Part I — Source File Encoding & Identifier Security (Locks A24.1 – A24.3)

### 2.1 Mandatory UTF-8 Source File Contract (Lock A24.1)

Every `.gift` source file ingested by `gift-syntax` (`P0.0`) is treated as a raw octet sequence `bytes: &[u8]` and MUST pass the **Source Encoding Preflight** before a single token is emitted:

| Preflight Rule | Exact Byte Condition | Diagnostic Code | Applicability | Rationale |
| :--- | :--- | :--- | :---: | :--- |
| **1. Strict RFC 3629 UTF-8** | Entire file MUST decode as valid UTF-8 (no overlong encodings, no bytes `0xF5..=0xFF`, no lone surrogates `U+D800..=U+DFFF` encoded as `ED A0 80..ED BF BF`). | `E-LEX-INVALID-UTF8` | `Manual` | Guarantees every `ByteSpan` and string slice is valid UTF-8 with zero `unsafe`. |
| **2. Zero BOM Tolerance** | Reject UTF-8 BOM (`EF BB BF`) at offset `0` (`E-LEX-UTF8-BOM`); reject UTF-16 LE/BE (`FF FE`, `FE FF`) and UTF-32 LE/BE (`FF FE 00 00`, `00 00 FE FF`) BOMs (`E-LEX-INVALID-UTF8`). | `E-LEX-UTF8-BOM` / `E-LEX-INVALID-UTF8` | `MachineApplicable` (strip `EF BB BF`) | Prevents 3-byte offset drift across `GFTSPAN2` byte spans, `GFI1 v2` source hashes, and reproducible builds. |
| **3. Zero Raw NUL Bytes** | Reject unescaped `0x00` anywhere in source (including comments and raw strings). Use `\0` or `\x00` inside escaped string/byte literals. | `E-LEX-NUL-BYTE` | `MachineApplicable` (replace with `\0` in string) | Prevents C-tool truncation in editors, git diff tools, and security scanners. |
| **4. Canonical Line Endings** | `\n` (`0x0A`) and `\r\n` (`0x0D 0x0A`) are accepted; lone `\r` (`0x0D` not followed by `0x0A`) is rejected (`E-LEX-BARE-CR`). Inside string/multiline literals and `leading_newline` trivia, `\r\n` normalizes deterministically to `\n`. | `E-LEX-BARE-CR` | `MachineApplicable` (convert `\r` -> `\n`) | Eliminates classic CR-overwrite terminal/reviewer spoofing and cross-OS line-number drift. |
| **5. No Implicit Source Normalization** | The compiler NEVER silently NFC-normalizes `.gift` source bytes on read. Raw UTF-8 bytes in string literals are preserved verbatim (so `"e\u{0301}"` vs `"é"` remains exact for protocol/Unicode test fixtures). | — | — | Preserves bit-exactness of `ByteSpan`, `TriviaMap`, and `gift fmt` round-tripping. |

### 2.2 Identifier Security Reconciliation: Strict ASCII Identifiers vs. UAX #31 NFC (Lock A24.2)

#### 2.2.1 Reconciling Prior Drift (`37_` §1.1 vs. Law 7)
In Milestone 36 (`37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md` §1.1), the identifier partition table header informally read `Exact Lexical Regex (ASCII / UTF-8 NFC)` while its actual regex rules locked strictly ASCII classes (`[A-Z][A-Za-z0-9]*` and `[a-z][a-z0-9_]*`). **Lock A24.2 permanently resolves this ambiguity in favor of Strict ASCII Identifiers for Gift v1.0:**

```ebnf
(* Exact P0.0 Identifier & Keyword Lexical Rules — Strictly ASCII *)
AsciiUpper  ::= [A-Z]                                 (* 0x41..=0x5A *)
AsciiLower  ::= [a-z]                                 (* 0x61..=0x7A *)
AsciiDigit  ::= [0-9]                                 (* 0x30..=0x39 *)

UpperIdent  ::= AsciiUpper ( AsciiUpper | AsciiLower | AsciiDigit )*
LowerIdent  ::= AsciiLower ( AsciiLower | AsciiDigit | "_" )*
              | "_" ( AsciiLower | AsciiDigit | "_" )+
Underscore  ::= "_"                                   (* not followed by [A-Za-z0-9_] *)
```

- **Keywords:** All **30 global reserved keywords** (Law 6) and **37 LL(2)-disjoint contextual keywords** (`81_` §1.3) are strictly lowercase ASCII.
- **Non-ASCII Identifier Rejection (`E-LEX-NON-ASCII-IDENT`):** Any non-ASCII Unicode scalar (`>= U+0080`) appearing in identifier position emits `E-LEX-NON-ASCII-IDENT` at `P0.0`. If the token's UTS #39 confusable skeleton is pure ASCII (e.g., Cyrillic `аmount` with `U+0430`), the diagnostic flags a **Suspected Homoglyph Attack** and emits a `MachineApplicable` replacement to the ASCII skeleton (`amount`).
- **Where Full Unicode 16.0.0 UTF-8 IS Permitted:**
  1. Line comments (`// ...`), outer doc comments (`/// ...`), inner module doc comments (`//! ...`), and nestable block comments (`/* ... */`) — subject to `E-LEX-BIDI`.
  2. All UTF-8 string and char literals (`"..."`, `"""..."""`, `r"..."`, `r#"..."#`, `r"""..."""`, `'c'`), including `decide "..."` intent strings and `spec` labels (`example "支付退款幂等性" { ... }`).
  3. Wire/external schema aliases (`as "用户编号"` on `type`, record fields, `design` fields, and enum variants — validated NFC at `P1.0` so international JSON/GraphQL/Protobuf/SQL schemas interoperate seamlessly).

#### 2.2.2 Formal Design Rationale (Why Strict ASCII Strictly Dominates UAX #31 NFC for Gift v1.0)
| Evaluation Criterion | **Option A (LOCKED): Strict ASCII Identifiers + Full UTF-8 Literals/Comments/`as "..."`** | **Option B (REJECTED): UAX #31 NFC Identifiers + UTS #39 Mixed-Script Lint** |
| :--- | :--- | :--- |
| **Law 7 Case Partition (`UpperIdent` vs `LowerIdent`)** | **100% Sound & Total.** Every ASCII letter is unambiguously uppercase (`A..Z`) or lowercase (`a..z`). Turbofish-free `f<T>(x)`, leading-dot `.Paid`, and `match` patterns remain 100% unambiguous. | **BROKEN.** CJK (`订单`), Arabic (`محفظة`), Hebrew, Devanagari, Thai, and Hangul have `General_Category = Lo` (caseless) — impossible to stratify into `UpperIdent` vs `LowerIdent` without breaking Law 7 or adding sigils. |
| **UTS #39 Homoglyph Supply-Chain Security** | **100% Immune by Construction.** Cyrillic `а` (`U+0430`), Greek `Α` (`U+0391`), and Mathematical Alphanumeric `𝐚` (`U+1D41A`) can never form valid identifiers. | **Residual Risk.** Requires complex UTS #39 mixed-script and single-script confusable heuristics (e.g., all-Cyrillic `рау` vs ASCII `pay`) in the compiler frontend. |
| **Lexer & Wall 2 TCB Complexity (Law 12)** | **`+0` UCD tables in `P0.0` and Wall 2.** Lexer identifier check is 4 CPU instructions (`is_ascii_alphanumeric`). Zero Unicode version coupling in syntax. | Requires baking `XID_Start` + `XID_Continue` + NFC normalization tables into `P0.0` lexer and updating grammar compatibility on every Unicode bump. |
| **Internationalization & External Schema Interop** | **Preserved.** Comments, docstrings, `decide` specs, UI strings, and `as "..."` wire aliases support full Unicode 16.0.0 UTF-8. | Marginal extra benefit (non-English variable names) at catastrophic cost to Law 7 and supply-chain security. |

### 2.3 Compile-Time Trojan Source (CVE-2021-42574) Bidi Override Rejection (`E-LEX-BIDI`, Lock A24.3)

Gift v1.0 permanently bans all **12 Unicode Bidirectional (Bidi) control characters** in raw, unescaped form anywhere in a `.gift` source file.

#### 2.3.1 Exact Banned Bidi Code-Point Set (12 Scalar Values)
| Category | Code Point | UTF-8 Bytes (Hex) | Unicode Name | Abbreviation |
| :--- | :---: | :---: | :--- | :---: |
| **Explicit Override / Embedding** | `U+202A` | `E2 80 AA` | LEFT-TO-RIGHT EMBEDDING | `LRE` |
| **Explicit Override / Embedding** | `U+202B` | `E2 80 AB` | RIGHT-TO-LEFT EMBEDDING | `RLE` |
| **Explicit Override / Embedding** | `U+202C` | `E2 80 AC` | POP DIRECTIONAL FORMATTING | `PDF` |
| **Explicit Override / Embedding** | `U+202D` | `E2 80 AD` | LEFT-TO-RIGHT OVERRIDE | `LRO` |
| **Explicit Override / Embedding** | `U+202E` | `E2 80 AE` | RIGHT-TO-LEFT OVERRIDE | `RLO` |
| **Explicit Isolate** | `U+2066` | `E2 81 A6` | LEFT-TO-RIGHT ISOLATE | `LRI` |
| **Explicit Isolate** | `U+2067` | `E2 81 A7` | RIGHT-TO-LEFT ISOLATE | `RLI` |
| **Explicit Isolate** | `U+2068` | `E2 81 A8` | FIRST STRONG ISOLATE | `FSI` |
| **Explicit Isolate** | `U+2069` | `E2 81 A9` | POP DIRECTIONAL ISOLATE | `PDI` |
| **Implicit Directional Mark** | `U+200E` | `E2 80 8E` | LEFT-TO-RIGHT MARK | `LRM` |
| **Implicit Directional Mark** | `U+200F` | `E2 80 8F` | RIGHT-TO-LEFT MARK | `RLM` |
| **Implicit Directional Mark** | `U+061C` | `D8 9C` | ARABIC LETTER MARK | `ALM` |

#### 2.3.2 Universal Enforcement Scope & Sole Escape Path
- **Identifiers & Whitespace:** Rejected immediately (`E-LEX-BIDI`, `MachineApplicable`: delete character).
- **Comments (`//`, `///`, `//!`, `/* ... */`):** Rejected immediately (`E-LEX-BIDI`, `MachineApplicable`: delete character). Even balanced pairs like `LRI ... PDI` inside comments are banned to eliminate nested-comment visual spoofing.
- **Standard & Multiline String / Char Literals (`"..."`, `"""..."""`, `'c'`):** Raw Bidi characters are rejected (`E-LEX-BIDI`, `MachineApplicable`: replace raw character with explicit `\u{HHHH}`, e.g. `\u{202E}`). **Explicit `\u{...}` escapes ARE permitted** so protocol parsers, security test suites, and i18n formatters can construct Bidi characters transparently using pure visible ASCII.
- **Raw Strings (`r"..."`, `r#"..."#`, `r"""..."""`):** Raw Bidi characters are **unconditionally rejected** (`E-LEX-BIDI`) because raw strings have no `\u{...}` escape mechanism. Callers requiring Bidi code points must use standard escaped strings (`"prefix \u{202E} suffix"`).
- **Diagnostic Code Reconciliation (Tombstone Stability):** Canonical v1.0 code is **`E-LEX-BIDI`**. Legacy pre-v1.0 codes **`E-LEX-UNICODE-BIDI`** (Docs `17_`/`37_`) and **`E-LEX-BIDI-TROJAN-SOURCE`** (M24) are permanently retained as immutable tombstone aliases resolving to `E-LEX-BIDI` in `gift.diag.v1` and `gift.toml` tooling.

---

## 3. Part II — Runtime String & Byte Semantics (`Str<N>`, `Text`, `Char`, `Bytes`) (Lock A24.4)

### 3.1 Canonical String & Byte Type Family (Zones A & B)

Gift v1.0 cleanly separates **UTF-8 text** (`Str<N>`, `Text`, `Char`) from **raw binary octets** (`Bytes`, `BoundedBytes<N>`, `[U8; N]`), and **Zone A bounded stack storage** from **Zone B `CowArc` heap storage**:

| Type | Zone | Allocation / Backing | UTF-8 Invariant | Physical Layout (`core_m0` / Rust-0) | `Option<T>` Niche |
| :--- | :---: | :--- | :---: | :--- | :---: |
| **`Str<const N: UInt>`** | **A / B / C** | Stack / `StepScratch` (`#![no_std]`, zero `alloc`) | **Always Valid UTF-8** | Lowers to `gift_core_axioms::BoundedStr<N>`: `#[repr(C)] { buf: [u8; N], len_plus_one: NonZeroU16 }` (`N <= 65_534`); canonical zero-padded tail `buf[len..N] == 0` on every mutation/truncation. Locals with `N > 128` require `@scratch` (`StepScratch`). | **0-byte niche** (`len_plus_one == 0` encodes `None`) |
| **`Text`** | **B / C only** (`E-ZON-TEXT-ALLOC-IN-ZONE-A`) | Zone B MVS-2A `CowArc<str>` (static `.rodata` slice for literals = 0 alloc) | **Always Valid UTF-8** | Tagged `CowArc<str>` pointer (`Static(&'static str)` or refcounted heap `Arc<str>` with CoW mutation) | Non-null pointer niche |
| **`Char`** | **A / B / C** | 4-byte register value (`Copy`) | **Always Valid Unicode Scalar** (`0x0000..=0xD7FF` ∪ `0xE000..=0x10FFFF`) | Rust `char` (`u32` restricted to scalar range; never surrogates) | **0-byte niche** (`0x110000` encodes `None`) |
| **`TextBuf<const N: UInt>`** | **A / B / C** | Mutable bounded stack/scratch UTF-8 builder (`#![no_std]`) | **Always Valid UTF-8** | Same `BoundedStr<N>` buffer; freezes to `Str<N>` in $O(1)$ zero-copy | Same as `Str<N>` |
| **`BoundedBytes<const N: UInt>`** | **A / B / C** | Stack / `StepScratch` (`#![no_std]`, zero `alloc`) | Arbitrary octets (`U8`) | `#[repr(C)] { data: [u8; N], len_plus_one: NonZeroU16 }` (`N <= 65_534`, zero-padded tail) | **0-byte niche** |
| **`[U8; N]`** | **A / B / C** | Fixed-length inline array (`Copy`) | Arbitrary octets (`U8`) | Rust `[u8; N]` | None |
| **`Bytes`** | **B / C only** | Zone B MVS-2A `CowArc<[u8]>` (static `.rodata` for `b"..."` = 0 alloc) | Arbitrary octets (`U8`) | Tagged `CowArc<[u8]>` | Non-null pointer niche |

> **Reconciliation Note (`19_` §6 vs. `core_m0` Layout):** `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` §6 wrote `export type Str<const N: UInt> = opaque { len: U32, buf: [U8; N] }` as an opaque conceptual placeholder. Because `Str<N>` is `opaque`, user code never accesses internal fields; its canonical `core_m0` physical layout is locked to `#[repr(C)] { buf: [u8; N], len_plus_one: NonZeroU16 }` (`N <= 65_534`, giving a zero-byte `Option<Str<N>>` niche and deterministic zero-padded tail `buf[len..N] == 0` for `memcmp` and `GFCBOR1`), while `len_bytes()` returns `UInt` (`U64`) in surface Gift. Larger bounded buffers (`N > 65_534`) belong in Zone B `Text` or `Bytes`.

#### 3.1.1 Zone A Zero-`dyn` Formatting & `FloorCharBoundary` Law
- **Ban on Unqualified Heap Interpolation in Zone A:** Using `"err: {x}"` where the expected type is unconstrained (synthesizing heap `Text`) inside Zone A (`core_m0`) fails at `P1.0` with **`E-ZON-TEXT-ALLOC-IN-ZONE-A`** (`MachineApplicable` fix: annotate target `: Str<N>` or route to Zone B).
- **Zero-`dyn` Monomorphic `Display`/`Format`:** `core::fmt::Formatter` (`&mut dyn Write`) is banned in `core_m0` to preserve the acyclic `M0-ANF` call DAG and Pass 4.6 static stack-bound proof ($\le 16\text{ KiB}$). All Zone A formatting uses monomorphic `Display.fmt<N>(val, var out: TextBuf<N>)` (stack frame $\le 128\text{ B}$, `-F unsafe_code`).
- **Two Explicit Formatting Modes (Never Silent Truncation):**
  1. **Exact / Total or Fallible:** `Str.try_format<N>(...) -> Str<N> ! TextErr` (or infallible total `Str<N>` when `QF_LIA` proves upper bound $U \le N$, per Doc `66_` §4.4).
  2. **Explicit Lossy Truncation:** `Str.format_trunc<N>(..., suffix: Str<K>) -> Str<N>` (compile-time proof $N \ge K$) using $O(1)$ UTF-8 **`floor_char_boundary`** (at most 3-byte continuation walkback checking `(b & 0xC0) == 0x80`, zero `unsafe`, zero UCD tables).
- **Error Payloads in Zone A:** `core_m0` errors remain 24-byte `Copy` `CoreErr { code: ErrorCode(u16), span: SpanId(u32), ctx: [i64; 2] }` — never heap `Text` — keeping `Result` frames tiny, preventing `Secret<T>` leaks, and keeping `P6` SMT decidable.

### 3.2 Permanent Ban on `s[i]` String Indexing (`E-TYP-NO-STR-INDEX`) & Bare `.len()` (`E-API-AMBIGUOUS-STR-LEN`)

1. **Permanent Ban on `s[i]` and `s[i..j]` (`E-TYP-NO-STR-INDEX`):**
   - Indexing `s[i]` or range-slicing `s[i..j]` / `s[i..=j]` on `Str<N>` or `Text` is **permanently banned at `P1.0`** with **`E-TYP-NO-STR-INDEX`**.
   - **Why:**
     - UTF-8 is variable-width (1–4 bytes per scalar): $O(1)$ byte indexing panics or slices mid-codepoint (`"€"[0..1]` is invalid UTF-8).
     - Scalar indexing is $O(n)$ (misleading when disguised as `s[i]`) and still corrupts multi-scalar grapheme clusters (`"🇸🇬"`, `"👨‍👩‍👧‍👦"`, `"e\u{0301}"`).
   - **Contrast with Raw Byte Containers:** `b[i]` on `[U8; N]`, `BoundedBytes<N>`, and `Bytes` **IS legal** (returning `U8` with Flow-SMT bounds proof `i < b.len_bytes()`, or `b.get(i) -> U8?`) because bytes are fixed-width 8-bit octets with zero UTF-8 boundary invariant.

2. **Permanent Ban on Bare `.len()` (`E-API-AMBIGUOUS-STR-LEN`) — The Explicit 3-Axis API:**
   - Calling `s.len()` on `Str<N>` or `Text` is rejected at `P1.0` with **`E-API-AMBIGUOUS-STR-LEN`** (reconciling draft `str_len` in `19_` §6 to `.len_bytes()`). Every length, slice, and iteration call MUST declare its exact Unicode axis:

| Axis | Unit | Zone | Complexity | Exact `std.text` API on `Str<N>` / `Text` | Failure / Edge Behavior |
| :---: | :--- | :---: | :---: | :--- | :--- |
| **Axis 1** | **UTF-8 Bytes** (`U8`) | **A / B / C** | **$O(1)$** | `.len_bytes() -> UInt`, `.is_empty() -> Bool`, `.bytes() -> ByteIter`, `.byte_at(i: UInt) -> U8?`, `.is_char_boundary(i: UInt) -> Bool`, `.floor_char_boundary(i: UInt) -> UInt`, `.slice_bytes(r: Range<UInt>) -> Str<N>?` / `Text?`, `.as_bytes()` | **Zero panics.** `.slice_bytes` returns `None` if `start > end`, `end > len_bytes`, or either bound is not a UTF-8 char boundary. |
| **Axis 2** | **Unicode Scalar Values** (`Char`) | **A / B / C** | **$O(n)$** | `.count_scalars() -> UInt`, `.chars() -> CharIter`, `.char_indices() -> CharIndexIter` | Table-free `#![no_std]` UTF-8 decoder; zero `unsafe`, zero UCD tables. |
| **Axis 3** | **Extended Grapheme Clusters** (UAX #29, Unicode 16.0.0) | **B / C only** (`E-ZON-UNICODE-TABLES-IN-ZONE-A`) | **$O(n)$** | `.graphemes() -> GraphemeIter`, `.count_graphemes() -> UInt`, `.truncate_graphemes(max: UInt) -> Text` | Full Unicode 16.0.0 UAX #29 (`Grapheme_Cluster_Break`, `Extended_Pictographic`, `Indic_Conjunct_Break`, `Regional_Indicator`, `ZWJ`). Calling in Zone A emits **`E-ZON-UNICODE-TABLES-IN-ZONE-A`**. |

- **Explicit Byte $\leftrightarrow$ String Bridge:**
  - `Str.from_utf8<N>(raw: Untrusted<BoundedBytes<N>>) -> Verified<Str<N>> ! TextErr` (or pure `Str.from_utf8_bytes<N>(raw: BoundedBytes<N>) -> Str<N> ! TextErr` on already-trusted internal bytes).
  - `Text.from_utf8(raw: Untrusted<Bytes>) -> Verified<Text> ! TextErr`.
  - Infallible projection: `s.as_bytes()` returns a zero-copy byte view (`BoundedBytes<N>` / `Bytes`).

---

## 4. Part III — Exact String, Char & Byte-String Literal Grammar, Raw Forms & Dedented Multiline Law (Lock A24.5)

### 4.1 Complete 10-Form Literal DFA Matrix (`P0.0`)

All 10 string, char, and byte-string literal forms map cleanly onto the **17 frozen lexical terminals** in `APPENDIX_A_FROZEN_EBNF.ebnf` (`StrLit`, `StrStart`, `StrPart`, `FmtColon`, `FmtSpec`, `StrEnd`, `CharLit`, `ByteStrLit`, `ByteCharLit`) with **+0 global keywords** and **zero backtracking** (2–3 bytes of lookahead, zero collision with `LowerIdent("r" | "b" | "br" | "x")` because Gift has no juxtaposition operator):

| # | Form | Syntax | Emitted Terminal(s) | Escapes | `{expr[:fmt]}` Interp | Dedent | Default Synthesis Type |
| :-: | :--- | :--- | :--- | :---: | :---: | :---: | :--- |
| **1** | Standard String | `"..."` | `StrLit` (static) or `StrStart..StrEnd` (interp) | Full UTF-8 | **Yes** | No | `Str<len>` (checking) / `Text` (Zone B) |
| **2** | Multiline String | `"""\n...\n"""` | `StrLit` (static) or `StrStart..StrEnd` (interp) | Full UTF-8 | **Yes** | **Yes** | `Str<len>` (checking) / `Text` (Zone B) |
| **3** | Raw String | `r"..."`, `r#"..."#` | `StrLit` | **None** | **No** | No | `Str<len>` / `Text` |
| **4** | Raw Multiline String | `r"""\n...\n"""`, `r#"""\n...\n"""#` | `StrLit` | **None** | **No** | **Yes** | `Str<len>` / `Text` |
| **5** | Char Literal | `'c'` | `CharLit` | Full UTF-8 + `\'` | **No** | No | `Char` (single Unicode scalar) |
| **6** | Byte String | `b"..."` | `ByteStrLit` | Byte-only (`\x00..\xFF`) | **No** | No | `[U8; len]` (checks `BoundedBytes<N>`, `Bytes`) |
| **7** | Multiline Byte String | `b"""\n...\n"""` | `ByteStrLit` | Byte-only (`\x00..\xFF`) | **No** | **Yes** | `[U8; len]` |
| **8** | Raw Byte String | `br"..."`, `br#"..."#` | `ByteStrLit` | **None** (ASCII `0x00..=0x7F`) | **No** | No | `[U8; len]` |
| **9** | Raw Multiline Byte String | `br"""\n...\n"""`, `br#"""\n...\n"""#` | `ByteStrLit` | **None** (ASCII `0x00..=0x7F`) | **No** | **Yes** | `[U8; len]` |
| **10** | Byte Char & Hex Bytes | `b'c'`, `x"DE AD BE EF"` | `ByteCharLit`, `ByteStrLit` | `b'c'`: Byte-only; `x"..."`: None (hex nibbles) | **No** | No | `U8` (`b'c'`), `[U8; len]` (`x"..."`) |

> **Const & Pattern Safety (`81_` D2):** `PatAtom` and `ConstAtom` accept `StaticLiteral` only (`StrLit`, `CharLit`, `ByteStrLit`, `ByteCharLit`), statically excluding `InterpStr` from `match` patterns and `P3.75 const let` at `P0.5`.

### 4.2 Exact Escape Sequence Grammar (`P0.0`)

```ebnf
(* Exact P0.0 Escape Sequence Productions *)
Utf8Escape   ::= "\\" ( "n" | "r" | "t" | "\\" | "\"" | "'" | "{" | "}" | "0"
                      | "x" AsciiHexHi HexDigit
                      | "u{" HexDigit{1,6} "}" )

ByteEscape   ::= "\\" ( "n" | "r" | "t" | "\\" | "\"" | "'" | "0"
                      | "x" HexDigit HexDigit )

AsciiHexHi   ::= [0-7]                 (* strictly 0x00..=0x7F in UTF-8 literals *)
HexDigit     ::= [0-9a-fA-F]
```

#### Escape Semantics & Static Rejections Matrix
| Escape | Value | Allowed In | Static Rejection Rule |
| :--- | :--- | :--- | :--- |
| `\n` | `U+000A` (`0x0A` LF) | `"..."`, `"""..."""`, `'c'`, `b"..."`, `b"""..."""`, `b'c'` | — |
| `\r` | `U+000D` (`0x0D` CR) | Same | — |
| `\t` | `U+0009` (`0x09` TAB) | Same | — |
| `\\` | `U+005C` (`0x5C` `\`) | Same | — |
| `\"` | `U+0022` (`0x22` `"`) | Same | — |
| `\'` | `U+0027` (`0x27` `'`) | Same (mandatory inside `'c'` / `b'c'`) | — |
| `\{`, `\}` | `U+007B`, `U+007D` | `"..."`, `"""..."""` (literal brace in interpolated strings) | Rejected in `b"..."` / `b'c'` (no interpolation in byte literals) |
| `\0` | `U+0000` (`0x00` NUL) | `"..."`, `"""..."""`, `'c'`, `b"..."`, `b"""..."""`, `b'c'` | Safe escaped NUL (raw `0x00` banned via `E-LEX-NUL-BYTE`) |
| `\xHH` (UTF-8) | `U+0000..=U+007F` (1-byte ASCII scalar) | `"..."`, `"""..."""`, `'c'` | **`\x80..\xFF` REJECTED (`E-LEX-HEX-ESCAPE-OUT-OF-ASCII`)** with `MachineApplicable` fix: `\u{00HH}` for Latin-1 scalar or `b"\xHH"` for raw byte. Never violates UTF-8! |
| `\xHH` (Byte) | `0x00..=0xFF` (any single octet) | `b"..."`, `b"""..."""`, `b'c'` | Requires exactly 2 hex digits (`E-LEX-INVALID-ESCAPE` otherwise). |
| `\u{H..HHHHHH}` | Any valid Unicode Scalar Value (`0x0000..=0xD7FF` ∪ `0xE000..=0x10FFFF`) | `"..."`, `"""..."""`, `'c'` | **1–6 hex digits**, zero underscores. Surrogates `D800..=DFFF` and values `> 10FFFF` rejected (`E-LEX-INVALID-UNICODE-ESCAPE`). Banned in `b"..."` / `b'c'` (`E-LEX-NON-ASCII-BYTE-LIT`). |
| Unknown `\q` | — | Nowhere | Rejected (`E-LEX-INVALID-ESCAPE`). No octal `\123`, no `\v`/`\f`/`\a`, no `\<LF>` hidden-whitespace line continuation (use `"""..."""`). |

- **Char Literal Single-Scalar Lock (`E-LEX-CHAR-MULTI-SCALAR`):** `'c'` MUST decode to **exactly 1 Unicode Scalar Value** (`Char`). Empty `''` and multi-scalar graphemes like `'e\u{0301}'` (2 scalars) or `'🇸🇬'` (2 regional indicators) or `'👨‍👩‍👧‍👦'` (7 scalars) are rejected with `E-LEX-CHAR-MULTI-SCALAR` (`MachineApplicable` fix: use a string literal `"🇸🇬"`).

### 4.3 Raw String Delimiter Law (`r"..."`, `r#"..."#`, `r"""..."""`)

1. **Delimiter Matching:** `r` (or `br`) immediately followed by $k \ge 0$ ASCII `#` characters (`0 <= k <= [limits.syntax].max_raw_hashes`, default `255`) and `"` (or `"""`) opens a raw literal that terminates ONLY at the matching `"` (or `"""`) followed by exact $k$ `#` characters.
2. **Zero Escapes & Zero Interpolation:** Backslashes `\` and braces `{}` inside raw literals are strictly literal characters (ideal for `regex_a!(r"^[A-Z]{3}-[0-9]{6}$")` and JSON/SQL fixtures).
3. **Mandatory Bidi Enforcement:** Raw UTF-8 strings (`r"..."`, `r#"..."#`, `r"""..."""`) still execute the `P0.0` Bidi preflight and reject any raw Bidi control character with `E-LEX-BIDI`.
4. **Raw Byte Strings (`br"..."`, `br#"..."#`):** Interior bytes MUST be ASCII `0x00..=0x7F` (excluding raw NUL `0x00`); any byte `>= 0x80` emits `E-LEX-NON-ASCII-BYTE-LIT`.

### 4.4 Dedented Multiline String (`"""..."""`, `r"""..."""`, `b"""..."""`) Indentation-Stripping Law

Gift v1.0 locks a **100% deterministic, zero-guesswork closing-fence dedent algorithm** executed entirely at lex time (`P0.0`) so `gift fmt` (`F8`) never alters string contents and indentation bugs are caught at compile time:

1. **Mandatory Opening Newline:** The opening `"""` (or `r#"""` / `b"""`) MUST be immediately followed by `\n` or `\r\n` with **zero trailing spaces or characters** on the opening line. Inline `"""hello"""` or `"""  \nhello\n"""` is rejected with **`E-LEX-MULTILINE-INDENT`**.
2. **Line-Ending Normalization:** Every `\r\n` inside the multiline body is normalized to `\n` (`0x0A`).
3. **Closing-Fence Strip Prefix $P$:** The closing `"""` (or `"""#`) MUST appear on its own line preceded **strictly by zero or more horizontal ASCII whitespace bytes** (`0x20` space or `0x09` tab). That exact byte sequence defines the **strip prefix $P$**. Any non-whitespace token before closing `"""` on the closing line is rejected with `E-LEX-MULTILINE-INDENT`.
4. **Exact Prefix Verification on Non-Blank Interior Lines:** Every non-blank interior line (containing at least one byte other than `' '` / `'\t'`) MUST begin with the **exact byte-for-byte prefix $P$**. If any line is under-indented OR mixes spaces vs. tabs differently from $P$ (Gift NEVER guesses tab width!), `P0.0` emits **`E-LEX-MULTILINE-INDENT`** pinpointing the offending line and column. Otherwise, prefix $P$ is stripped.
5. **Blank-Line Normalization:** Any interior line containing ONLY horizontal whitespace (`' '` / `'\t'`) normalizes to an empty line `""` (zero stray trailing spaces, even if shorter than $P$).
6. **Final Newline Stripping:** The single `\n` immediately preceding the closing `"""` line is stripped. To include a trailing `\n` in the resulting string value, place one blank line before the closing `"""`.
7. **Interpolation Non-Re-Dedenting Invariant:** Inside `"""..."""`, `{expr}` interpolation (tracked by `interp_stack` v2 from Doc `66_` §4.1) substitutes `expr`'s formatted output **verbatim** at runtime without stripping or adding indentation to newlines produced by `expr`. Only static literal lines are dedented at `P0.0`.

#### Multiline Dedent Edge-Case Truth Table
| Source Literal | Strip Prefix $P$ | Resulting Exact UTF-8 Value | Status |
| :--- | :---: | :--- | :---: |
| `"""\n  line 1\n  line 2\n  """` | `"  "` | `"line 1\nline 2"` | **Valid** |
| `"""\n  line 1\n    indented\n  """` | `"  "` | `"line 1\n  indented"` | **Valid** |
| `"""\n  line 1\n\n  line 3\n  """` | `"  "` | `"line 1\n\nline 3"` | **Valid** (blank line normalized to `""`) |
| `"""\n  line 1\n  \n  """` | `"  "` | `"line 1\n"` | **Valid** (explicit trailing newline) |
| `"""inline"""` | — | — | **`E-LEX-MULTILINE-INDENT`** (no newline after opening `"""`) |
| `"""\n    line 1\n  line 2\n    """` | `"    "` | — | **`E-LEX-MULTILINE-INDENT`** (`line 2` lacks 4-space prefix) |
| `"""\n\tline 1\n  """` | `"  "` | — | **`E-LEX-MULTILINE-INDENT`** (tab vs spaces mismatch) |

---

## 5. Part IV — Unicode 16.0.0 Pinning, DST Determinism & `TaintGate` Normalization × `Eq`/`Hash`/`spec` (Lock A24.6)

### 5.1 Immutable Unicode 16.0.0 Table Pinning in `std.text` (`gift-unicode-data`)

To uphold Gift's **Bit-Exact Distributed Determinism & DST Parity** (Laws 11 & 14), `std.text` NEVER calls host OS, libc, or system ICU libraries for Unicode classification, normalization, grapheme segmentation, or confusable checking.

1. **Pinned `gift-unicode-data` Crate:**
   - All runtime Unicode 16.0.0 tables are compiled into compact, immutable **2-stage static `.rodata` trie tables** in `gift-unicode-data`, generated reproducibly from the official Unicode 16.0.0 UCD (`UnicodeData.txt`, `CompositionExclusions.txt`, `DerivedNormalizationProps.txt`, `GraphemeBreakProperty.txt`, `emoji-data.txt`, `DerivedCoreProperties.txt`) plus **UTS #39** (`confusables.txt`, `IdentifierStatus.txt`, `IdentifierType.txt`) and **UTS #46** (`IdnaMappingTable.txt`).
   - The exact SHA-256 digest of the `gift-unicode-data` table bundle is recorded in **`gift.lock`** (`unicode_data_sha256`), and the version tuple **`unicode_ver: (16, 0, 0)`** is stamped into every **`GFI1 v2`** interface stub and **`GFC1 v2`** proof certificate header.
2. **Zone-Tiered Table Footprint (Zero Zone A Bloat):**
   | Zone | Unicode Tables Linked | Permitted Operations |
   | :---: | :--- | :--- |
   | **Zone A (`core_m0`)** | **`0 bytes`** (table-free `#![no_std]`) | UTF-8 validation, ASCII checks (`0x00..=0x7F`), `.len_bytes()`, `.bytes()`, `.slice_bytes()`, `.floor_char_boundary()`, `.chars()`, `.count_scalars()`, `StaticDfa` ($\le 16\text{ KiB}$), and consuming already-certified `NfcStr<N>` / `AsciiStr<N>`. |
   | **Zone B (`std.text`)** | Pinned Unicode 16.0.0 tries (~140 KiB `.rodata`, dead-stripped if unused) | UAX #15 (`NFC`, `NFKC`, Stream-Safe), UAX #29 (`.graphemes()`, `.count_graphemes()`, `.truncate_graphemes()`), UTS #39 (`ConfusableSkeleton`, single-script check). |
   | **Zone C (Host / Adapters)** | Pinned UTS #46 IDNA2008 + optional locale collation (`std.text.collate`) | `Safe<HttpUrl>` Punycode/IDNA2008 + SSRF IP check; UI display sorting via `std.text.collate(locale)` (explicitly **non-`Ord`**, banned from Zone A/B `Map`/`Set` keys). |
3. **Edition-Only Unicode Upgrade Policy:**
   - Patch and minor releases of the Gift 1.x toolchain **NEVER** silently upgrade Unicode 16.0.0 tables.
   - Any future Unicode 17.0+ upgrade requires an explicit **Gift Edition / `gift.toml` `unicode_version` opt-in** reflected in `gift.lock` and `GFC1 v2`, guaranteeing that `gift sim` DST traces and archived proof certificates remain bit-exact across Linux, macOS, Windows, ARM64, x86-64, and WASM for decades.

### 5.2 `TaintGate` Normalization & Per-Sink Security Matrix (`Untrusted<Text>`)

Per Mode 3 Information Flow Control (Law 14, `23_` Theorem 1), every external string from HTTP, gRPC, SQL, files, CLI args, or LLMs enters Zone B/C wrapped in **`Untrusted<Text>`** or **`Untrusted<Str<N>>`**. It cannot cross into Zone A, SQL, HTML, URLs, or `unique` identity stores (`E-SEC-UNTRUSTED-SINK`) without passing a **`TaintGate`** that applies sink-specific Unicode 16.0.0 normalization and mints a sealed `pub(crate)` phantom-proof wrapper:

| Minted Sealed Type | Sink Domain | Unicode 16.0.0 Normalization | Rejections / Security Guards | Zone A Handoff |
| :--- | :--- | :--- | :--- | :---: |
| **`NfcText` / `NfcStr<N>`** (`PolicyVerified<Text>`) | General prose, memos, descriptions, audit notes | **UAX #15 NFC** + Stream-Safe ($\le 30$ combining marks) | Reject C0/C1 controls (except `\t`, `\n`, `\r`), NUL, all **12 Bidi controls**, Unicode non-characters (`U+FDD0..=FDEF`, `*FFFE`, `*FFFF`). | `NfcStr<N>` (`Copy`/`Clone` in Zone A, `0 B` tables) |
| **`Safe<Username>` / `Safe<Identifier>`** | Usernames, handles, tenant slugs, API display IDs | **UAX #15 NFKC** + Stream-Safe ($\le 30$ combining marks) | Reject `Default_Ignorable_Code_Point` (`ZWSP`, `ZWJ`, `ZWNJ`, `U+00AD`), Bidi controls, C0/C1; enforce **UTS #39 Single-Script Restriction**; compute & attach **`ConfusableSkeleton`** (`Str<N>`). | `Safe<Username>` carries `display: NfkcStr<N>` + `skeleton: Str<N>` |
| **`AsciiStr<N>`** (`Safe<SqlIdent>`, `Safe<FilePath>`) | SQL table/column names, file path segments, wire keys | Table-free ASCII check (`0x00..=0x7F`) | Strict allowlist (`[A-Za-z0-9_]` for `SqlIdent`; `[A-Za-z0-9._-]` with no `..`/`/`/`\`/NUL for `FilePath`). | Native Zone A (`O(n)` table-free) |
| **`Safe<SqlParam>`** | Bound SQL query parameters | **UAX #15 NFC** + Stream-Safe | Reject NUL (`0x00`); always wire-bound (never concatenated into SQL text). | Zone B/C `std.db` |
| **`Safe<HttpUrl>`** | Outbound HTTP / webhook URLs | **UTS #46 IDNA2008** Punycode host + percent-encode path | Reject mixed-script IDN labels, control chars, private/link-local/loopback SSRF IPs. | Zone C `std.net` |
| **`Safe<HtmlText>` / `Safe<HtmlAttr>`** | Server-rendered HTML / email templates | **UAX #15 NFC** + Stream-Safe | Reject Bidi/controls + mandatory contextual entity escaping (`&`, `<`, `>`, `"`, `'`). | Zone B/C |

#### Normalization Bomb Defense (Two Mandatory Bounds)
Every `TaintGate` normalization pass enforces two unconditional DoS guards:
1. **UAX #15 Stream-Safe Combining-Mark Ceiling (`E-GATE-COMBINING-FLOOD` / `TextErr.CombiningFlood`):** At most **30 consecutive non-starter combining marks** (`Canonical_Combining_Class != 0`) per base character. Guarantees $O(n)$ time and $O(1)$ scratch memory (defeating $O(n^2)$ canonical-ordering Zalgo bombs).
2. **Post-Normalization Byte Ceiling (`max_output_bytes`):** Capacity `N` on `Str<N>` (and `max_output_bytes` on `Text`) is enforced **after** NFC/NFKC expansion, defeating **11×–18× NFKC expansion bombs** (e.g., `U+FDFA` `ﷺ` expands from 3 UTF-8 bytes to 18 Arabic characters / 33 UTF-8 bytes under NFKC). Exceeding `N` returns `TextErr.CapacityExceeded(required)` — never silent truncation.

### 5.3 Interaction with Total `Eq`/`Ord`/`Hash` (Doc 74 A10) and `spec` Verification

Lock A24.6 reconciles Unicode equivalence cleanly with Doc `74_` Lock A10.1 (Total `Eq`/`Ord`/`Hash`):

1. **Raw `Str<N>` and `Text` (`Eq`, `Ord`, `Hash`):**
   - `Eq`: Exact active-length UTF-8 byte equality (`a.as_bytes() == b.as_bytes()`).
   - `Ord`: Lexicographical unsigned UTF-8 byte order — which by UTF-8's design is **mathematically identical to Unicode Scalar Value order** (`a.chars().cmp(b.chars())`)!
   - `Hash`: Length-prefixed active UTF-8 bytes `buf[0..len]` (ignoring capacity `N` and trailing zero padding, so `Str<16>("abc")` and `Str<64>("abc")` and `Text("abc")` produce identical hashes).
   - **Why Raw `Eq`/`Hash` Does NOT Normalize On-The-Fly:** On-the-fly normalization inside `Eq`/`Hash` would require UCD tables in Zone A (violating Law 14), allocate or exceed stack budgets on NFKC expansions, and make `Eq` $O(n)$ with heavy constant factors on every `Map` lookup.

2. **Canonical Equivalence Theorem for `NfcStr<N>` / `NfcText`:**
   - Because `NfcStr<N>` and `NfcText` have sealed constructors minted **solely** by `TaintGate` NFC normalization, and UAX #15 NFC is **idempotent** ($\text{NFC}(\text{NFC}(x)) = \text{NFC}(x)$), every two canonically equivalent Unicode inputs $x \equiv_{\text{canon}} y$ produce byte-identical `NfcStr<N>` / `NfcText` values:
     $$x \equiv_{\text{canon}} y \implies \text{NFC}(x).\text{as\_bytes}() = \text{NFC}(y).\text{as\_bytes}() \implies \text{Eq.eq} = \text{true} \land \text{Hash.hash equal}$$
   - Thus Zone A `BoundedMap<NfcStr<64>, V, 1024>` achieves **canonical Unicode equality and hashing at raw `memcmp` speed with `0 bytes` of Unicode tables in Zone A**!

3. **`Safe<Username>` & `spec` `unique` Enforcement (Homoglyph-Proof Identity):**
   - For `Safe<Username>`, `Eq` and `Hash` are defined over **`self.skeleton`** (the UTS #39 `ConfusableSkeleton` computed at `TaintGate`), while `Display` renders `self.display` (the NFKC-normalized user-facing name).
   - **Proof of `OpsLaws` (Doc 74 A10.1):** Because `skeleton` is an immutable `Str<N>` computed once at mint time, `Eq`/`Ord`/`Hash` on `Safe<Username>` are trivially reflexive, symmetric, transitive, total, and hash-congruent (`Proven` structurally).
   - **`spec` Projection:** Writing `unique u.username in users` in a `design` `spec` block compiles simultaneously to:
     1. Zone A/B runtime uniqueness check on `u.username.skeleton` (so `"раypal"` Cyrillic collides with `"paypal"` Latin!).
     2. Postgres `UNIQUE` index on the generated `username_skeleton` column (`std.db`).
     3. `GFC1 v2` SMT uniqueness axiom over pure byte-array equality.

4. **Zero `QF_S` String Theory in Wall 2 (`P6` Decidability):**
   - `spec` predicates over `Str<N>` length (`s.len_bytes() <= N`, `s.len_bytes() > 0`, `Str<M + N>`) lower strictly to **`QF_LIA`** integer arithmetic over the `len` field.
   - `spec` predicates over `StaticDfa` (`dfa_is_match(pat, s)`) discharge non-emptiness and non-universality (`SAT(spec) && SAT(!spec)`) in $O(|Q|)$ DFA graph reachability — **zero Z3 `QF_S` string solver, `+0` LOC to Wall 2 `{syn, sha2}` TCB**.

---

## 6. Canonical `std.text` Surface Reconciliation (`+0` New Modules)

Reconciling `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` §6 and `66_` §4.3 under Lock A24 (with zero new modules and zero global keywords):

```gift
// Frozen std.text — Reconciled M41-A24 Public Surface
export const let unicode_version: (U16, U16, U16) = (16, 0, 0)

export type Str<const N: UInt> = opaque { /* core_m0 BoundedStr<N>: [U8; N] + NonZeroU16 */ }
export type Text = opaque { /* Zone B CowArc<str> */ }
export type TextBuf<const N: UInt> = opaque { /* Zone A mutable UTF-8 builder */ }

// Sealed canonical wrappers minted solely by TaintGate (pub(crate) constructors)
export type NfcStr<const N: UInt> = opaque { inner: Str<N> }
export type NfcText = opaque { inner: Text }
export type AsciiStr<const N: UInt> = opaque { inner: Str<N> }
export type ConfusableSkeleton<const N: UInt> = opaque { inner: Str<N> }

export type NormForm = | Nfc | Nfkc
export type ConfusablePolicy = | RejectMixedScript | RejectBidiOverride | StrictAscii

export type TextErr =
  | CapacityExceeded(UInt)
  | InvalidUtf8
  | RegexCompileError(Str<64>)
  | ConfusableDetected
  | BidiOverrideDetected
  | CombiningFlood              // UAX #15 Stream-Safe > 30 consecutive non-starters
  | ForbiddenControlChar

// ── Axis 1: UTF-8 Bytes (Zone A/B, O(1), Panic-Free) ───────────────────────
export fn len_bytes<const N: UInt>(s: Str<N>) -> UInt
export fn byte_at<const N: UInt>(s: Str<N>, i: UInt) -> U8?
export fn is_char_boundary<const N: UInt>(s: Str<N>, i: UInt) -> Bool
export fn floor_char_boundary<const N: UInt>(s: Str<N>, i: UInt) -> UInt
export fn slice_bytes<const N: UInt>(s: Str<N>, start: UInt, end: UInt) -> Str<N>?
export fn as_bytes<const N: UInt>(s: Str<N>) -> BoundedBytes<N>

// ── Axis 2: Unicode Scalars (Zone A/B, O(n), Table-Free) ───────────────────
export fn count_scalars<const N: UInt>(s: Str<N>) -> UInt
export fn chars<const N: UInt>(s: Str<N>) -> CharIter

// ── Axis 3: UAX #29 Extended Grapheme Clusters (Zone B/C Only, Unicode 16.0.0)
export fn graphemes(s: Text) -> GraphemeIter                  // E-ZON-UNICODE-TABLES-IN-ZONE-A in Zone A
export fn count_graphemes(s: Text) -> UInt                   // E-ZON-UNICODE-TABLES-IN-ZONE-A in Zone A
export fn truncate_graphemes(s: Text, max: UInt) -> Text     // E-ZON-UNICODE-TABLES-IN-ZONE-A in Zone A

// ── TaintGate Normalization & Confusable Checks (Zone B/C -> Zone A Handoff)
export fn normalize_nfc<const N: UInt>(raw: Untrusted<Text>) -> Verified<NfcStr<N>> ! TextErr
export fn verify_ascii<const N: UInt>(raw: Untrusted<Str<N>>) -> Verified<AsciiStr<N>> ! TextErr
export fn confusable_skeleton<const N: UInt>(raw: Untrusted<Text>) -> Verified<ConfusableSkeleton<N>> ! TextErr
```

---

## 7. Complete Diagnostic Catalog (`gift.diag.v1`) & Tombstone Alias Ledger

### 7.1 Class A24 Orthogonal Diagnostic Table

| Code ID | Sev | Pass | Fix | Trigger Rule | Tombstone Aliases |
| :--- | :-: | :-: | :-: | :--- | :--- |
| **`E-LEX-INVALID-UTF8`** | `E` | `P0.0` | `Manual` | Source file contains invalid RFC 3629 UTF-8 bytes, lone surrogates, or UTF-16/UTF-32 BOM. | — |
| **`E-LEX-UTF8-BOM`** | `E` | `P0.0` | `MA` | Leading UTF-8 BOM (`0xEF 0xBB 0xBF`) at byte offset `0`. | — |
| **`E-LEX-NUL-BYTE`** | `E` | `P0.0` | `MA` | Raw unescaped `0x00` byte anywhere in `.gift` source. | — |
| **`E-LEX-BARE-CR`** | `E` | `P0.0` | `MA` | Standalone `\r` (`0x0D`) not followed by `\n` (`0x0A`). | — |
| **`E-LEX-NON-ASCII-IDENT`** | `E` | `P0.0` | `MA*` | Non-ASCII character in identifier position (flags homoglyph if UTS #39 skeleton is ASCII). | — |
| **`E-LEX-BIDI`** | `E` | `P0.0` | `MA` | Any of the 12 unescaped Unicode Bidi control chars in identifiers, comments, or literals (CVE-2021-42574). | `E-LEX-UNICODE-BIDI`, `E-LEX-BIDI-TROJAN-SOURCE` |
| **`E-LEX-HEX-ESCAPE-OUT-OF-ASCII`** | `E` | `P0.0` | `MA` | `\x80..\xFF` used in UTF-8 string or char literal (`\u{00HH}` or `b"\xHH"` required). | — |
| **`E-LEX-INVALID-UNICODE-ESCAPE`** | `E` | `P0.0` | `Manual` | `\u{...}` has 0 or >6 hex digits, surrogate `D800..=DFFF`, or value `> 10FFFF`. | — |
| **`E-LEX-CHAR-MULTI-SCALAR`** | `E` | `P0.0` | `MA` | Char literal `'...'` contains 0 or $\ge 2$ Unicode scalar values (e.g., `'e\u{0301}'`, `'🇸🇬'`). | — |
| **`E-LEX-MULTILINE-INDENT`** | `E` | `P0.0` | `Manual` | Opening `"""` not followed by newline, non-whitespace before closing `"""`, or interior line missing exact strip prefix $P$. | — |
| **`E-TYP-NO-STR-INDEX`** | `E` | `P1.0` | `MA` | Arbitrary `s[i]` or `s[i..j]` indexing attempted on `Str<N>` or `Text`. | — |
| **`E-API-AMBIGUOUS-STR-LEN`** | `E` | `P1.0` | `MA` | Bare `.len()` called on `Str<N>` or `Text`; must specify `.len_bytes()`, `.count_scalars()`, or `.count_graphemes()`. | — |
| **`E-ZON-TEXT-ALLOC-IN-ZONE-A`** | `E` | `P1.0` | `MA` | Heap `Text` or unconstrained `"..."` interpolation used inside Zone A `core_m0`. | — |
| **`E-ZON-UNICODE-TABLES-IN-ZONE-A`** | `E` | `P1.0` | `Manual` | UAX #29 `.graphemes()` / UCD table operation invoked inside Zone A `core_m0`. | — |
| **`E-GATE-COMBINING-FLOOD`** | `E` | `P3.0`/RT | `Manual` | Input exceeds UAX #15 Stream-Safe ceiling of 30 consecutive non-starter combining marks. | — |

### 7.2 Representative `gift.diag.v1` JSON Payloads

#### `E-LEX-BIDI` (Trojan Source in Comment / String)
```json
{
  "schema": "gift.diag.v1",
  "code": "E-LEX-BIDI",
  "severity": "error",
  "pass": "P0.0",
  "title": "Unescaped Unicode Bidi control character (Trojan Source CVE-2021-42574)",
  "message": "Raw RIGHT-TO-LEFT OVERRIDE (U+202E) is banned in `.gift` source files to prevent visual code spoofing.",
  "primary_span": { "file": "src/auth.gift", "start_byte": 142, "end_byte": 145, "line": 7, "col": 18, "label": "raw U+202E inside string literal" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/auth.gift", "start_byte": 142, "end_byte": 145, "replacement": "\\u{202E}" }
  ],
  "counterexample": null,
  "help": "Replace raw Bidi control characters with explicit `\\u{...}` escapes in string/char literals, or delete them from comments and raw strings.",
  "docs_url": "https://gift-lang.org/errors/E-LEX-BIDI"
}
```

#### `E-TYP-NO-STR-INDEX` (Banned `s[i]` on `Str<N>` / `Text`)
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-NO-STR-INDEX",
  "severity": "error",
  "pass": "P1.0",
  "title": "Direct indexing `s[i]` is banned on UTF-8 strings",
  "message": "Cannot index `Str<32>` with `s[0..4]`; UTF-8 strings are variable-width and direct indexing causes boundary panics or grapheme corruption.",
  "primary_span": { "file": "src/parser.gift", "start_byte": 88, "end_byte": 94, "line": 4, "col": 14, "label": "banned string index on `Str<32>`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/parser.gift", "start_byte": 88, "end_byte": 94, "replacement": "s.slice_bytes(0, 4)" }
  ],
  "counterexample": null,
  "help": "Use `.byte_at(i)` / `.slice_bytes(start, end)` for O(1) panic-free UTF-8 byte access, `.chars()` for Unicode scalars, or `.graphemes()` (Zone B) for user-perceived characters.",
  "docs_url": "https://gift-lang.org/errors/E-TYP-NO-STR-INDEX"
}
```

---

## 8. End-to-End Worked Examples (Gift v1.0)

### 8.1 Zone A Zero-Alloc `Str<N>`, Safe Byte Slicing & Binary Wire Literals

```gift
use std.text.{ Str, TextErr, AsciiStr }

const let frame_magic: [U8; 4] = b"GFC1"
const let crc_seed: [U8; 4] = x"DE AD BE EF"

// Zone A: 0 alloc, 0 UCD tables, panic-free UTF-8 boundary slicing
export fn extract_currency_prefix(code: Str<16>) -> Str<16>? {
  // let bad = code[0..3]                // Compile Error: E-TYP-NO-STR-INDEX
  // let n = code.len()                  // Compile Error: E-API-AMBIGUOUS-STR-LEN
  if code.len_bytes() < 3 {
    return None
  }
  // Returns None safely if byte 3 falls inside a multi-byte UTF-8 scalar:
  code.slice_bytes(0, 3)
}

export fn format_order_tag(id: U32, ccy: AsciiStr<3>) -> Str<24> {
  // QF_LIA proves max length: 4 + 8 + 1 + 3 = 16 <= 24 -> total, infallible, 0 alloc!
  "ORD-{id:08x}-{ccy}"
}
```

### 8.2 Zone B/C `Untrusted<Text>` Ingress, `TaintGate` Normalization & Homoglyph-Proof `spec`

```gift
use std.text.{ Text, NfcStr, TextErr, normalize_nfc, confusable_skeleton, truncate_graphemes }

export type SafeUsername = {
  display: NfcStr<32>,
  skeleton: ConfusableSkeleton<32>,
}

export fn onboard_username(raw: Untrusted<Text>) -> Verified<SafeUsername> ! TextErr {
  // Unicode 16.0.0 pinned tables: NFC + Stream-Safe (<=30 combining) + UTS #39 skeleton
  let display = normalize_nfc<32>(raw)?
  let skeleton = confusable_skeleton<32>(raw)?
  Verified.mint(SafeUsername { display: display, skeleton: skeleton })
}

export fn render_badge(bio: NfcText) -> Text {
  // Zone B UAX #29 Unicode 16.0.0: never splits emoji ZWJ families or regional flags
  let preview = truncate_graphemes(bio.as_text(), max: 16)
  """
  === Profile Badge ===
  Bio: {preview}
  """
}

export design UserRegistry {
  var users: BoundedMap<ConfusableSkeleton<32>, SafeUsername, 1024>

  spec {
    // Homoglyph-proof uniqueness: Cyrillic "раypal" collides with Latin "paypal"
    unique u.skeleton for u in self.users.values() by smt
  }
}
```

---

## 9. Permanent 25-Point Supreme Audit Constitution Sign-Off & ADR Anchor

| Constitutional Law | Class A24 Verification | Status |
| :--- | :--- | :---: |
| **Law 1 (Zero-Fear-of-Backend-Complexity)** | `P0.0` enforces UTF-8/BOM/Bidi/dedent and `P1.0`/`P3.0` enforce `E-TYP-NO-STR-INDEX`, `QF_LIA` `Str<N>` bounds, and `TaintGate` canonicalization so user code stays clean and panic-free. | **PASS** |
| **Law 2 (Pure Design First)** | Pure Milestone 41 specification document; zero `.rs` files written or compiled. | **PASS** |
| **Law 3 (Full Rationale Preservation)** | Preserves explicit rejected-alternative analysis for UAX #31 Unicode identifiers, `s[i]` indexing, `\x80..\xFF` in UTF-8 literals, and OS/ICU Unicode tables. | **PASS** |
| **Law 4 (Zero-`@` Surface)** | `+0` `@` tokens introduced. | **PASS** |
| **Law 5 (7 Irreducible Constructs)** | Uses only frozen `use`, `type`, `fn`, `spec`, `design`. | **PASS** |
| **Law 6 (30 Global Keywords Freeze)** | `+0` global keywords (`r`, `b`, `br`, `x` remain zero-backtracking lookahead prefixes). | **PASS** |
| **Law 7 (Lexer-Enforced Naming)** | Reconciles and permanently locks strict ASCII `UpperIdent` (`[A-Z][A-Za-z0-9]*`) and `LowerIdent` (`[a-z][a-z0-9_]*`), guaranteeing caseless-script immunity. | **PASS** |
| **Law 11 (Honest Impossibilities & DST)** | Pinned immutable Unicode 16.0.0 `.rodata` tables (`gift-unicode-data`, `gift.lock` SHA-256, `GFC1 v2` `unicode_ver`) guarantee bit-exact DST across OS/arch. | **PASS** |
| **Law 12 (Dual-Wall & `{syn, sha2}` Wall 2 Hygiene)** | `+0` LOC and `+0` crates to Wall 2 `gift-verifier`; `+0` UCD tables in Zone A or `P0.0`; `+0` `QF_S` string theory in Wall 2. | **PASS** |
| **Law 14 (3-Zone / Mode 3 Isolation)** | Zone A `Str<N>` is zero-`alloc` / `0 B` UCD (`E-ZON-TEXT-ALLOC-IN-ZONE-A`, `E-ZON-UNICODE-TABLES-IN-ZONE-A`); `Untrusted<Text>` requires `TaintGate` normalization (`E-SEC-UNTRUSTED-SINK`). | **PASS** |
| **Law 23 (Diagnostic Excellence)** | 15 orthogonal `gift.diag.v1` codes with `MachineApplicable` patches and tombstone alias stability (`E-LEX-BIDI` aliasing `E-LEX-UNICODE-BIDI`). | **PASS** |
| **Law 25 (100% Zero-Drift SSOT)** | Reconciles Docs `12_`, `17_`, `19_`, `37_`, `66_`, `68_`, `74_`, `81_`, and M40 `APPENDIX_A_FROZEN_EBNF.ebnf` with zero drift. | **PASS** |

> **Proposed ADR Anchor (M41 Class A24):** **`ADR-M41-A24`** — *UTF-8 Source Encoding, Strict ASCII Identifier Reconciliation (Law 7), Trojan Source `E-LEX-BIDI` Rejection, `s[i]` Indexing Ban (`E-TYP-NO-STR-INDEX`), Complete Escape/Multiline Law, and Pinned Unicode 16.0.0 `TaintGate` Canonicalization*.
