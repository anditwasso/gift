> **Language**: **English** | [简体中文](../../docs/i18n/zh-CN/examples/langsec_http1_framer/README.md)

# LangSec HTTP/1.1 Request Framer Specification (`examples/langsec_http1_framer/`)

[`http1_framer_spec.gift`](http1_framer_spec.gift) is Gift's flagship Language-Theoretic Security (LangSec) specification target (Release Gate G2). It specifies a **Zone A** (pure, total, zero-heap, zero-syscall), zero-copy, Sans-I/O HTTP/1.1 request framing and anti-smuggling state machine aligned with RFC 9110 and RFC 9112.

## Honest Boundary Notice (Specification Target Status)

`http1_framer_spec.gift` is a forward-looking specification target rather than a runnable `v1_showcase` program under the current compiler surface. Compiling and mechanically discharging all contracts in this file requires three prerequisite compiler and verifier capabilities:

1. **Fixed-width unsigned scalars and zero-copy slices**: `U8`, `U16`, `U64`, and read-only `BytesView` (lowered to Rust-0 `&[u8]` and Cranelift `(ptr: *const u8, len: usize)`).
2. **Compile-time range proofs (`VerifiedRangeCert`)**: Static proof discharge of `0 <= i < buf.len` so indexed byte reads (`buf[i]`) compile without runtime bounds-check panics.
3. **Non-trivial verification-condition (VC) lowering (`GAP-V3-01` closure)**: Full lowering of `always` / `keep` / `never` clauses into independent verification obligations checked by Wall 2 (`gift-tcb-core`).

## State Machine Architecture & Hard Bounds

The framer advances one bounded transition per call to `step_frame(buf, st)` without heap allocation or I/O, returning a four-way `Outcome4<FrameStep, SmuggleError>` (`#1 Ok`, `#2 Fail`, `#3 Cancel`, `#4 Halt`). Any `Outcome4.Fail(SmuggleError)` indicates a protocol violation or smuggling attempt; callers MUST close the connection.

### Hard DoS & Protocol Ceilings

| Constant | Value | Purpose |
| --- | :---: | --- |
| `MAX_HEADER_COUNT` | `128` | Hard cap on header and trailer lines per request |
| `MAX_LINE_BYTES` | `8192` | Maximum permitted single line length before CRLF |
| `MAX_BODY_BYTES` | `1073741824` (1 GiB) | Checked ceiling for `Content-Length` and chunk sizes |
| `MAX_CHUNK_HEX_DIGITS` | `8` | Maximum hexadecimal digits in a chunk-size line |

### Core Algebraic Types

- **`FramerPhase`**: Seven explicit phases (`ExpectRequestLine`, `ExpectHeaders`, `ExpectFixedBody(U64)`, `ExpectChunkSize`, `ExpectChunkData(U64)`, `ExpectChunkTrailers`, `FrameComplete`).
- **`FramingMode`**: Mutually exclusive body framing (`NoBody`, `ContentLength(U64)`, `Chunked`).
- **`SmuggleError`**: Exhaustive 13-variant rejection taxonomy (`#1 BareCrOrLf` through `#13 InvalidHeaderValueCtl`) mapped directly to RFC 9110/9112 rules.
- **`ByteSpan` / `RequestLineSpans`**: Zero-copy `(start, len)` offsets anchored inside the caller's immutable `BytesView`.

## RFC 9110 / RFC 9112 Anti-Smuggling Invariants

Every state transition in `http1_framer_spec.gift` enforces fail-closed parsing rules backed by inline `always`, `keep`, and `never` clauses:

| Invariant | RFC Reference | Enforced Rule & Contract | Rejection Variant |
| --- | --- | --- | --- |
| Strict CRLF delimiters | RFC 9112 §2.2 | Rejects bare CR (`\r` not followed by `\n`) and bare LF (`\n` without prior `\r`); enforces `keep crlf_strict_advance: next_offset == start + line_span.len + 2` | `BareCrOrLf` |
| Strict request-line syntax | RFC 9112 §3 | Requires `tchar` method, printable `VCHAR`-only request-target (zero embedded SP/CTL/CR/LF), and exact 8-byte `HTTP/1.1` version suffix | `InvalidRequestLine` |
| No `obs-fold` continuation | RFC 9112 §5.2 | Rejects any header line starting with `SP` (`0x20`) or `HTAB` (`0x09`) | `ObsFoldHeader` |
| Strict field-name & value bytes | RFC 9110 §5.6.2, RFC 9112 §5.1 | Rejects empty field-names (`: value`), whitespace before `:`, non-`tchar` name bytes, and forbidden C0/DEL control bytes in values | `EmptyHeaderName`, `SpaceBeforeColon`, `InvalidHeaderValueCtl` |
| CL / TE mutual exclusion | RFC 9112 §6.3 | Rejects any coexistence of `Content-Length` and `Transfer-Encoding` (`never cl_te_smuggling: next.has_cl && next.has_te`, `never te_cl_smuggling`) | `ClTeCoexistence` |
| Checked `Content-Length` | RFC 9110 §8.6 | Accepts only non-empty ASCII decimal digits with pre-multiply overflow guard (`never parsed_cl_overflow: acc > MAX_BODY_BYTES`); rejects conflicting duplicate values | `ConflictingContentLength`, `LengthOverflow` |
| Strict `Transfer-Encoding` | RFC 9112 §6.3, §7.1 | Rejects duplicate `Transfer-Encoding` headers and any value other than exact trimmed `chunked`; enforces bounded hex chunk sizes and strict CRLF chunk terminators | `DuplicateOrInvalidTe`, `InvalidChunkHeader` |
| Resource caps & cursor progress | RFC 9112 §2.2 | Enforces `offset <= buf.len`, `header_count <= MAX_HEADER_COUNT`, `line_len < MAX_LINE_BYTES`, and strictly monotonic progress (`next.offset > st.offset`) | `HeaderLimitExceeded`, `LineLengthExceeded` |

## Covered Historical CVE Classes

The state machine rules directly eliminate eight real-world HTTP/1.1 parser-differential and smuggling CVE classes:

- **CVE-2021-40346 (HAProxy)**: `Content-Length` integer overflow.
- **CVE-2022-32213 (Node.js llhttp)**: `CL.TE` coexistence and malformed `Transfer-Encoding` fallback.
- **CVE-2022-32214 (Node.js llhttp)**: Loose CRLF delimiter and `obs-fold` parsing.
- **CVE-2022-32215 (Node.js llhttp)**: Multi-line header continuation (`obs-fold`).
- **CVE-2020-8287 (Node.js llhttp)**: Duplicate `Transfer-Encoding` (`TE.TE`).
- **CVE-2023-25690 (Apache httpd)**: CR/LF injection in `request-target`.
- **CVE-2023-25725 (HAProxy)**: Empty header field-name (`: value`).
- **CVE-2023-30589 (Node.js llhttp)**: Bare CR (`\r` without `\n`) accepted as line terminator.

## Five Deliberately Injected CVE Negative-Variant Specifications

Section 7 of `http1_framer_spec.gift` defines five single-line security-bug mutations (`N1`–`N5`) used by the Release Gate G1/G2 mutation-kill suite. Each mutation removes or weakens one security check while leaving the surrounding `always` / `keep` / `never` contracts intact. A compliant Gift compiler and Wall 2 verifier MUST reject all five at compile/verify time with a concrete counterexample witness.

| Variant | CVE Class | Target Site & Injected Mutation | Violated Contract | Expected Verdict |
| :---: | --- | --- | --- | --- |
| **N1** | CVE-2022-32213 (`CL.TE` / `TE.CL` coexistence) | `step_header_line` (`is_transfer_encoding_name`): remove `when st.has_cl` rejection and set `has_cl: st.has_cl, has_te: true` | `never te_cl_smuggling: next.has_cl && next.has_te` | Wall 2 REJECT (`V2003`) |
| **N2** | CVE-2023-30589 (Bare CR line splitting) | `scan_strict_crlf` (`when b == BYTE_CR`): accept bare CR with `next_offset = i + 1` instead of failing | `keep crlf_strict_advance: next_offset == start + line_span.len + 2` | Wall 2 REJECT (`V2004`) |
| **N3** | CVE-2022-32214 / CVE-2022-32215 (`obs-fold` continuation) | `step_header_line` (`first_b` guard): delete leading `SP`/`HTAB` check and allow leading whitespace in colon scan | `always non_empty_tchar_name` (`is_tchar(buf[line.start])`) | Wall 2 REJECT (`V2005`) |
| **N4** | CVE-2021-40346 (`Content-Length` overflow) | `parse_content_length_strict`: delete pre-multiply overflow guard and execute unchecked `acc = (acc * 10) + d` | `never parsed_cl_overflow: acc > MAX_BODY_BYTES` and Zone A overflow obligation | Wall 2 REJECT (`V2003` / `E4012`) |
| **N5** | CVE-2023-25725 (Empty header field-name) | `step_header_line` (colon guard): weaken `colon_pos == line.start \|\| colon_pos == line_end` to `colon_pos == line_end` | `always non_empty_field_name: name_span.len >= 1` | Wall 2 REJECT (`V2003`) |

### Adversarial Wire Vectors & Counterexample Witnesses

- **N1 (`CVE-2022-32213`)**:
  - Witness: `st.has_cl = true, st.has_te = false, next.has_cl = true, next.has_te = true`
  - Wire vector: `"POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 4\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"`
- **N2 (`CVE-2023-30589`)**:
  - Witness: `start = 0, i = 10, buf[10] = 13, buf[11] = 88, line_span.len = 10, next_offset = 11 != 12`
  - Wire vector: `"GET / HTTP/1.1\r\nHost: a\rX-Smuggled: 1\r\n\r\n"`
- **N3 (`CVE-2022-32214` / `CVE-2022-32215`)**:
  - Witness: `line.start = 16, buf[16] = 32 (SP), is_tchar(32) = false`
  - Wire vector: `"POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding:\r\n chunked\r\n\r\n0\r\n\r\n"`
- **N4 (`CVE-2021-40346`)**:
  - Witness: `acc = 107374183, d = 0 => next_acc = 1073741830 > 1073741824 (MAX_BODY_BYTES)`
  - Wire vector: `"POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 18446744073709551620\r\n\r\n"`
- **N5 (`CVE-2023-25725`)**:
  - Witness: `line.start = 16, colon_pos = 16 => name_span.len = 0 < 1`
  - Wire vector: `"GET / HTTP/1.1\r\nHost: a\r\n: smuggled-header\r\n\r\n"`
