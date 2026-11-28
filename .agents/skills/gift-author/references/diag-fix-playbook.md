# Gift Diagnostic Fix Playbook

Maps each diagnostic prefix family (`E-LEX`, `E-PAR`/`E-SYN`, `E-CHK` checker family `E-TYP`/`E-EFF`/`E-INV`/`E-VER`, `E-W2`, `E-SEC`) to its exact failure boundary and minimal repair action. Always verify codes against `docs/spec/ref/diagnostics.json` (zero-pending closure enforced by `scripts/check_ssot.py` `Check 26`, part of the `28/28` SSOT & 10-Pillar gate alongside `Check 27–28` and [`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../../docs/architecture/ARCHITECTURE_STANDARD.md) Sections 13–14).

## 1. `E-LEX` (Lexical & Physical Input Layer)

| Code Pattern | Root Cause | Minimal Fix |
|---|---|---|
| `E-LEX-NO-BLOCK-COMMENT` | `/* ... */` block comment in source. | Convert each line to `//` line comments. |
| `E-LEX-BIDI` / `E-LEX-BIDI-CONTROL` | Trojan Source Unicode Bidi control character (`U+202A`–`U+202E`, `U+2066`–`U+2069`, `U+200E`, `U+200F`, `U+061C`). | Strip all invisible Bidi codepoints; keep identifiers ASCII-only. |
| `E-LEX-INPUT-TOO-LARGE` | Single source file exceeds 16 MiB cap. | Split into smaller cohesive `.gift` modules. |
| `E-LIT-DURATION-NO-DAYS` | Duration literal used `d` suffix (ambiguous across DST). | Replace with `h` (e.g., `24h`) or `min`/`s`/`ms`/`us`/`ns`. |

## 2. `E-PAR` & `E-SYN` (Parser & Surface Syntax Layer)

| Code Pattern | Root Cause | Minimal Fix |
|---|---|---|
| `E-SYN-NO-SEMICOLON` | Trailing or inline `;` statement separator. | Delete `;` and place each statement on its own line. |
| `E-SYN-NO-AT-ATTR` | `@` attribute prefix used. | Express invariants via `always`/`keep`/`never`, capabilities via `port`, and units via `unit`. |
| `E-SYN-FORBIDDEN-OPT-CHAIN` | `?.` optional chaining operator used. | Rewrite using explicit `match`, `check ... else`, or `?` propagation. |
| `E-SYN-CHAINED-COMPARISON` | Chained comparison such as `0 <= x < n`. | Expand to `0 <= x && x < n`. |
| `E-PAR-IMMUTABLE-REBIND` | Re-assigning a `bind` local variable. | Introduce a new `bind` name or use an entity field transition (`<-`/`+=`/`-=`). |
| `E-PAR-INDUCTION-VAR-MUTATED` | Mutating a `for` loop induction variable inside the body. | Remove the mutation; compute derived values in a new `bind`. |
| `E-PAR-LOOP-CTRL-OUTSIDE-LOOP` | `break` or `continue` used outside a `for` loop. | Move control flow inside the loop or replace with `check ... else` / `when`. |
| `E-PAR-PURE-CALL-DISCARD` | Discarding the return value of a pure call without binding. | Bind the result (`bind res = ...`) or remove the dead pure call. |

## 3. `E-CHK` Checker Family (`E-TYP`, `E-EFF`, `E-INV`, `E-VER`, `E-OWN`)

| Code Pattern | Root Cause | Minimal Fix |
|---|---|---|
| `E-TYP-ARG-MISMATCH` / `E-TYP-RET-MISMATCH` / `E-TYP-ARG-ARITY` | Call argument, return type, or arity mismatch. | Align argument/return types and count with the declared `fn` signature; use explicit conversions. |
| `E-TYP-AMBIGUOUS-DOT-VARIANT` | `.Variant` shorthand cannot be inferred from expected type. | Add an explicit return/binding type annotation or qualify `EnumName.Variant`. |
| `E-EFF-CORE-M0-IMPURE` / `E-EFF-CAPABILITY-MISSING` | Calling a `port` or performing I/O inside a Zone A pure function. | Move I/O to a Zone B/C orchestrator that receives the `port` capability, keeping Zone A pure. |
| `E-INV-ALWAYS-UNPROVEN` / `E-INV-CONSERVATION-VIOLATED` | State transition can violate an `always` or `keep` invariant. | Add a `check <guard> else .ErrVariant` precondition before the transition or strengthen the invariant. |
| `E-INV-NEVER-REACHABLE` | A state marked `never` is reachable on some path. | Tighten the `when`/`check` guard so the forbidden state is unreachable. |
| `E-VER-INDEX-UNPROVED` | Slice/array index not statically proven within `0 <= i < len`. | Guard with `check i >= 0 && i < len else .OutOfBounds(...)` before indexing. |
| `E-ZON-RECURSIVE-ADT-ZONE-A` | Unbounded recursive ADT declared in Zone A. | Use a bounded fixed-capacity representation (`BoundedSlice`) or move to Zone B. |

## 4. `E-W2` (Wall 2 Independent Verifier Layer)

| Code Pattern | Root Cause | Minimal Fix |
|---|---|---|
| `E-W2-CALL-CYCLE` | Direct or mutual recursion in Zone A `core_m0`. | Refactor to a bounded `for` loop over a fixed capacity. |
| `E-W2-ASYNC` / `E-W2-ASYNC-FORBIDDEN` | Async/await construct emitted in Zone A kernel. | Keep Zone A synchronous; confine async orchestration to Zone B/C. |
| `E-W2-UNKNOWN-TYPE-SIZE` | External or opaque type without known static stack footprint. | Replace with a concrete fixed-size Zone A type or pass across a Zone C `port` boundary. |
| `E-MEM-STACK-OVERFLOW` | Estimated Zone A stack frame exceeds the target-derived stack bound (`<= target.thread_stack_bytes / 4` via `gift.toml [limits.core_m0]` / `TargetStackPolicy`, default `16 KiB` ceiling). | Reduce local buffer sizes or split oversized structs into smaller bounded views. |

## 5. `E-SEC` (Security, IFC, Constant-Time & Zone C Firewall)

| Code Pattern | Root Cause | Minimal Fix |
|---|---|---|
| `E-SEC-SECRET-LEAKAGE` / `E-SEC-SECRET-IN-INTERP` | Secret-labeled value flows into a public sink, log, string interpolation, or secret-dependent branch. | Redact or omit the secret before emitting; use constant-time primitives (`std.security`) instead of secret-dependent branches. |
| `E-SEC-FIREWALL-AUDIT-MISSING` | Zone C boundary crossing lacks mandatory audit/firewall registration. | Register the boundary adapter in the Zone C firewall audit manifest and validate all ingress payloads. |
| `E-SEC-TAINT-UNVALIDATED-INGRESS` | `Untrusted<T>` payload used in Zone A/B without validation. | Call the validator at the Zone C firewall boundary before unwrapping into typed domain data. |
| `E-SEC-ZONE-C-FFI-IN-ZONE-A` | Zone C FFI port invoked directly from Zone A. | Isolate FFI behind a Zone C `port` adapter and pass validated values into Zone A. |
