> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/reference/ERROR_CODE_ENCYCLOPEDIA.md)

# Gift Diagnostic and Error Code Encyclopedia

> **Normative Status**: Authoritative Reference (`spec/machine/diagnostics_v1.json`, schema `gift-diagnostics-v1`, **112** registered codes: **109** errors `E-*` and **3** warnings `W-*`)
> **RFC 2119 Convention**: `MUST`, `MUST NOT`, `REQUIRED`, `SHOULD`, `SHOULD NOT`, and `MAY` are interpreted per RFC 2119 and RFC 8174.

## 1. Taxonomy, MECE Subsystem Partition, and `--llm-compact` Wire Format

Every diagnostic emitted by `giftc`, `gift-verifier`, `gift-lsp`, or MCP tooling carries a stable uppercase identifier `<SEV>-<PREFIX>-<SPECIFIC>`, where `<SEV>` is `E` (error; non-zero exit status) or `W` (warning; promoted to error under `--deny-warnings` or strict Zone A builds). This reference maintains a 1:1 bijection with `spec/machine/diagnostics_v1.json`: zero unregistered codes are introduced and all 112 registered codes are partitioned into **eight mutually exclusive domain chapters** by exact machine subsystem ID.

| Chapter | Domain | Exact Machine Subsystems (`diagnostics_v1.json`) | Errors (`E-*`) | Warnings (`W-*`) | Total |
| :---: | :--- | :--- | :---: | :---: | :---: |
| **§3** | Lexing, Lint Directives, and Syntax | `01_lexer` (12), `01_lint` (1), `01_syntax` (8) | 21 | 0 | 21 |
| **§4** | Types, Coherence, Const, Cost, Layout, Modules, Mono, Ports, Visibility | `02_types` (9), `02_coherence` (3), `02_const` (1), `02_cost` (1), `02_layout` (1), `02_modules` (2), `02_mono` (1), `02_ports` (1), `02_visibility` (6) | 25 | 0 | 25 |
| **§5** | ABI Seams, Effects, Secrets, and Zone Boundaries | `02_abi` (2), `02_effects` (3), `02_secret` (3), `02_zones` (3) | 11 | 0 | 11 |
| **§6** | MVS-2A Memory, Linear Resources, and Concurrency | `03_memory` (16), `03_concurrency` (4) | 19 | 1 | 20 |
| **§7** | `decide` Holes and Interactive Synthesis | `04_decide` (4) | 3 | 1 | 4 |
| **§8** | Constant-Time Security and Deterministic Runtime | `05_ct` (4), `05_runtime` (2) | 5 | 1 | 6 |
| **§9** | Verification, `GFC3-v1`, Wall 2 TCB, and DDC | `06_ddc` (1), `06_gfc3` (7), `06_tcb` (6), `06_verify` (1) | 15 | 0 | 15 |
| **§10** | Packaging, Licensing, Testing, and Workspace DAG | `08_pkg` (6), `08_testing` (3), `09_star11` (1) | 10 | 0 | 10 |
| **Total** | **All Registered Diagnostics** | **28 Subsystems** | **109** | **3** | **112** |

### 1.1 Canonical `--llm-compact` Wire Format

When invoked with `--llm-compact` (or `--format llm-compact`), `giftc` and `gift-verifier` emit pipe-delimited (`|`) UTF-8 lines to `stdout` (`|` and `\n` inside fields are escaped as `\|` and `\n`; exit codes: `0` clean, `1` diagnostics failed, `2` internal or I/O error):

- `OK|<cmd>|<path>|fn=<N>|ty=<N>|node=<N>|err=0|warn=<W>`
- `E|<path>:<L1>:<C1>-<L2>:<C2>|b<start>..<end>|<CODE>|<message>` (warnings use prefix `W|<path>:...`)
- `W|<k>=<v>[,<k>=<v>...]` (counterexample witness attached to the preceding diagnostic)
- `M|mus=[<cid>:<L1>:<C1>..<L2>:<C2>,...]|mcs=[[<cid>]]` (MARCO MUS and MCS clause spans)
- `P|b<start>..<end>|<MachineApplicable|MaybeIncorrect>|<single-line replacement>` (source-mapped repair patch)

```text
E|src/ledger.gift:12:4-12:10|b210..216|E-DECIDE-UNSAT|decide obligation is unsatisfiable
M|mus=[0:8:2..8:18,2:12:4..12:10]|mcs=[[2]]
W|amount=-1
P|b210..216|MachineApplicable|0
```

## 2. Registered Legacy Alias Crosswalk

Ten compatibility diagnostic codes remain registered in `spec/machine/diagnostics_v1.json` so downstream tooling and historical test suites never collapse across subsystem boundaries. New emitters **SHOULD** emit the canonical code; parsers and SARIF consumers **MUST** recognize both identifiers without cross-subsystem remapping.

| Registered Compatibility Code | Subsystem | Canonical Target Code |
| :--- | :--- | :--- |
| `E-LEX-FORBIDDEN-AT` | `01_lexer` | `E-LEX-NO-AT` |
| `E-SYN-BIDI-TROJAN` | `01_lexer` | `E-LEX-BIDI` |
| `E-SYN-FORBIDDEN-BLOCK-COMMENT` | `01_lexer` | `E-LEX-NO-BLOCK-COMMENT` |
| `E-SYN-FORBIDDEN-SEMICOLON` | `01_lexer` | `E-LEX-NO-SEMI` |
| `E-SYN-NO-SEMICOLON` | `01_lexer` | `E-LEX-NO-SEMI` |
| `E-SYN-FORBIDDEN-OPT-CHAIN` | `01_syntax` | `E-LEX-NO-OPT-CHAIN` |
| `E-SYN-LOOP-CTRL-OUTSIDE-LOOP` | `01_syntax` | `E-SYN-LOOP-CTRL-OUTSIDE` |
| `E-MOD-WILDCARD-IMPORT-FORBIDDEN` | `01_syntax` | `E-SYN-WILDCARD-IMPORT` |
| `E-MEM-STACK-OVERFLOW` | `03_memory` | `E-MEM-STACK-BOUND` |
| `E-PKG-CYCLIC-DEPENDENCY` | `08_pkg` | `E-MOD-PKG-CYCLE` |

## 3. Lexing, Lint Directives, and Syntax (`01_lexer`, `01_lint`, `01_syntax` — 21 Codes)

### 3.1 `01_lexer` (12 Errors)

| Code | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :--- | :--- | :--- |
| `E-LEX-BIDI` | Unicode bidirectional control character (`U+061C`, `U+200E..U+200F`, `U+202A..U+202E`, `U+2066..U+2069`) in source. | Remove raw bidi control characters; use `\u{...}` escapes inside strings if needed. | `P\|b<s>..<e>\|MachineApplicable\|` |
| `E-LEX-CR` | Bare carriage return (`\r`) in source; LF-only line endings required. | Normalize line endings to LF (`\n`) via `giftc fmt`. | `P\|b<s>..<e>\|MachineApplicable\|\n` |
| `E-LEX-DOUBLE-UNDERSCORE` | User identifier starts with `__*` (reserved for compiler lowering). | Rename identifier to remove the leading double underscore (use `_name` for private). | `P\|b<s>..<e>\|MaybeIncorrect\|_name` |
| `E-LEX-FORBIDDEN-AT` | Compatibility alias for `E-LEX-NO-AT`: `@` sigil forbidden in v1.0 syntax. | Remove `@`; express protocol derivations with `by Eq, Codec` or contracts with `always`/`keep`/`never`. | `P\|b<s>..<e>\|MaybeIncorrect\|` |
| `E-LEX-NO-AT` | `@` attribute token appears outside strings/comments. | Remove `@` attribute; use `by` protocol clauses, `within`, or `gift.toml`. | `P\|b<s>..<e>\|MaybeIncorrect\|` |
| `E-LEX-NO-BLOCK-COMMENT` | `/* ... */` block comment encountered. | Replace with `//`, `///`, or `//!` line comments. | `P\|b<s>..<e>\|MachineApplicable\|// <text>` |
| `E-LEX-NO-OPT-CHAIN` | `?.` optional chaining operator encountered. | Replace with postfix `?`, `??`, `|> f?`, or an explicit `match`. | `P\|b<s>..<e>\|MaybeIncorrect\|?` |
| `E-LEX-NO-SEMI` | Explicit `;` statement separator encountered; ASI uses newline virtual separators (`VS`). | Delete `;` and place each statement on its own line. | `P\|b<s>..<e>\|MachineApplicable\|` |
| `E-SYN-BIDI-TROJAN` | Compatibility alias for `E-LEX-BIDI`: bidirectional override character rejected. | Strip raw bidi control bytes from source file. | `P\|b<s>..<e>\|MachineApplicable\|` |
| `E-SYN-FORBIDDEN-BLOCK-COMMENT` | Compatibility alias for `E-LEX-NO-BLOCK-COMMENT`. | Convert `/* ... */` to `//` line comments. | `P\|b<s>..<e>\|MachineApplicable\|// <text>` |
| `E-SYN-FORBIDDEN-SEMICOLON` | Compatibility alias for `E-LEX-NO-SEMI`. | Remove trailing or inline `;`. | `P\|b<s>..<e>\|MachineApplicable\|` |
| `E-SYN-NO-SEMICOLON` | Compatibility alias for `E-LEX-NO-SEMI`. | Remove `;` and terminate statements with newlines. | `P\|b<s>..<e>\|MachineApplicable\|` |

### 3.2 `01_lint` (1 Error)

| Code | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :--- | :--- | :--- |
| `E-LINT-INVALID-DIRECTIVE` | Unrecognized or malformed lint directive comment. | Use `// gift-lint: allow(<lint_id>, reason = "<non-empty>")` with a valid `W-*` lint ID. | `P\|b<s>..<e>\|MaybeIncorrect\|// gift-lint: allow(<id>, reason = "...")` |

### 3.3 `01_syntax` (8 Errors)

| Code | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :--- | :--- | :--- |
| `E-MOD-WILDCARD-IMPORT-FORBIDDEN` | Compatibility alias for `E-SYN-WILDCARD-IMPORT`. | Replace wildcard `*` with explicit `bind mod.{SymA, SymB}` imports. | `P\|b<s>..<e>\|MaybeIncorrect\|bind mod.{Sym}` |
| `E-SYN-CHAIN-ASSIGN` | Chained assignment (`a = b = c`) is non-associative and prohibited. | Split into two separate assignment statements on consecutive lines. | `P\|b<s>..<e>\|MaybeIncorrect\|b = c\na = b` |
| `E-SYN-FORBIDDEN-OPT-CHAIN` | Compatibility alias for `E-LEX-NO-OPT-CHAIN`. | Use `?`, `??`, or `match` instead of `?.`. | `P\|b<s>..<e>\|MaybeIncorrect\|?` |
| `E-SYN-LOOP-CTRL-OUTSIDE` | `break` or `continue` appears outside an enclosing `for` loop (or crosses a `fn`/lambda boundary). | Move `break`/`continue` inside the target `for` block or return a value normally. | `P\|b<s>..<e>\|MaybeIncorrect\|<expr>` |
| `E-SYN-LOOP-CTRL-OUTSIDE-LOOP` | Compatibility alias for `E-SYN-LOOP-CTRL-OUTSIDE`. | Confine `break`/`continue` to the lexical body of a `for` loop. | `P\|b<s>..<e>\|MaybeIncorrect\|<expr>` |
| `E-SYN-NO-MACRO` | Syntactic or procedural macro invocation (`name!(...)`) encountered. | Call typed functions, `port` methods, or `by` protocol derivations directly. | `P\|b<s>..<e>\|MaybeIncorrect\|<fn_call>(...)` |
| `E-SYN-NO-UNSAFE` | `unsafe` keyword encountered in Gift surface syntax. | Remove `unsafe`; isolate low-level operations behind a Zone C `port` returning `Untrusted<T>`. | `P\|b<s>..<e>\|MaybeIncorrect\|cap.<method>(...)` |
| `E-SYN-WILDCARD-IMPORT` | Wildcard `bind a.*` import encountered. | Enumerate imported items explicitly (`bind a.{Item, helper}`). | `P\|b<s>..<e>\|MaybeIncorrect\|bind a.{Item}` |

## 4. Types, Coherence, Const, Cost, Layout, Modules, Mono, Ports, and Visibility (25 Codes)

### 4.1 `02_types` (9 Errors)

| Code | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :--- | :--- | :--- |
| `E-API-AMBIGUOUS-STR-LEN` | `.len()` invoked on UTF-8 `Str`. | Replace `.len()` with `.byte_len()` or `.char_count()`. | `P\|b<s>..<e>\|MachineApplicable\|.byte_len()` |
| `E-CAP-NO-CODEC` | Type lacking `Codec` crosses a `GFCBOR1`/JSON wire or persistence boundary. | Add `by Codec` on wire-tagged `#N` types or exclude non-serializable handles (`PtrInt`, `Secret<T>`). | `P\|b<s>..<e>\|MaybeIncorrect\|by Eq, Codec` |
| `E-CAP-NOT-PERSISTED` | Non-`Persisted` value (missing `Codec && Send`, or holding `BufLease`/`FrozenView`/`Secret<T>`) is live across a CPS suspension point. | Drop the handle or extract a `Codec + Send` identifier before suspending. | `P\|b<s>..<e>\|MaybeIncorrect\|<extract_id>` |
| `E-CAP-NOT-SEND` | Value lacking `Send` is captured by a Fork-Join task or sent across threads. | Pass a `Send` owned value or `PureFrozen` data across thread boundaries. | `P\|b<s>..<e>\|MaybeIncorrect\|<send_value>` |
| `E-STR-RAW-SLICE` | Raw byte-index slicing (`s[i..j]`) applied to UTF-8 `Str`. | Use checked UTF-8 slicing (`s.slice_bytes(i, j)?`) or scalar iteration. | `P\|b<s>..<e>\|MaybeIncorrect\|s.slice_bytes(i, j)?` |
| `E-TYP-AMBIGUOUS` | `JPI_5` Rank-1 principal inference cannot determine a unique type argument. | Add a local type annotation (`bind x: T = ...`) or explicit dot-generic (`f.<T>(...)`). | `P\|b<s>..<e>\|MaybeIncorrect\|.<T>` |
| `E-TYP-BREAK-MIX` | A `for` loop mixes valued `break expr` and bare `break` (or incompatible break value types). | Make every `break` in the loop either bare (`Unit`) or carry the same value type (`T?`). | `P\|b<s>..<e>\|MaybeIncorrect\|break <val>` |
| `E-TYP-BUDGET-EXCEEDED` | Rank-1 unification or monomorphization exceeded the deterministic `type_ops` budget. | Add explicit type annotations on intermediate `bind` statements to halt exponential type expansion. | `P\|b<s>..<e>\|MaybeIncorrect\|bind x: <Type> = ...` |
| `E-TYP-POLY-RECURSION` | Generic function recurses at a growing type instantiation (`PolyRecCheck` cycle). | Eliminate polymorphic recursion or erase the recursive dimension behind a `port` or bounded container. | `P\|b<s>..<e>\|MaybeIncorrect\|<monomorphic_sig>` |

### 4.2 `02_coherence`, `02_const`, `02_cost`, `02_layout`, `02_modules`, `02_mono`, `02_ports` (10 Errors)

| Code | Subsystem | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :--- | :--- | :--- | :--- |
| `E-COH-CYCLE` | `02_coherence` | Cyclic `by` protocol instance dependency (`G_coh` cycle). | Break the cyclic protocol constraint by extracting a shared base record. | `P\|b<s>..<e>\|MaybeIncorrect\|<acyclic_bound>` |
| `E-COH-ORPHAN` | `02_coherence` | Protocol instance violates RFC 2451 Ordered Covered-Type orphan rule. | Wrap the foreign type in a local `type Wrapper { #1 inner: T }` newtype. | `P\|b<s>..<e>\|MaybeIncorrect\|type LocalWrap { #1 inner: T }` |
| `E-COH-OVERLAP` | `02_coherence` | Overlapping `by` protocol instances for unifiable target types (user specialization is forbidden). | Remove the duplicate instance or distinguish via nominal wrapper types. | `P\|b<s>..<e>\|MaybeIncorrect\|<remove_duplicate>` |
| `E-CONST-CYCLE` | `02_const` | Cyclic compile-time constant or array-length evaluation (`G_const` cycle). | Order compile-time constants into a strict acyclic DAG. | `P\|b<s>..<e>\|MaybeIncorrect\|<const_expr>` |
| `E-COST-BOUND-UNPROVABLE` | `02_cost` | Declared `within` / AARA ($d \le 2$ LP) cost bound cannot be discharged into a Wall 2 `FARKAS_I256` + `RES_CONS` certificate. | Bound loop iterations or allocations explicitly, add intermediate `keep` invariants, or raise the `within` budget. | `P\|b<s>..<e>\|MaybeIncorrect\|within GasBudget(<N>) { ... }` |
| `E-LAY-INF-SIZE` | `02_layout` | Recursive value `type` has infinite size (`G_layout` cycle without indirection). | Break the cycle with an index handle (`U64`) or indirect container. | `P\|b<s>..<e>\|MaybeIncorrect\|#2 next_idx: U64?` |
| `E-MOD-PKG-CYCLE` | `02_modules` | Directed dependency cycle in the package graph (`G_pkg`). | Extract shared definitions into a leaf package imported by both dependents. | `P\|b<s>..<e>\|MaybeIncorrect\|<remove_cyclic_dep>` |
| `E-RES-MOD-VAL-COLLISION` | `02_modules` | `LowerIdent` collides across `ModNS` and `ValueNS` in the same scope. | Rename the local `bind` or alias the module import (`bind a.b: alias`). | `P\|b<s>..<e>\|MaybeIncorrect\|bind a.b: b_mod` |
| `E-MONO-LIMIT-EXCEEDED` | `02_mono` | Compilation unit exceeded `gift.toml [limits] max_mono_instances` (default `4,096`). | Replace combinatorial const-generic instantiations with rank-erased views or `port` dispatch. | `P\|b<s>..<e>\|MaybeIncorrect\|<port_interface>` |
| `E-PORT-NOT-OBJ-SAFE` | `02_ports` | Dynamic-dispatch `port` returns bare `Self`, declares method-level generics `<U>`, or leaves effect rows unclosed. | Move type parameters to the `port` header and close effect rows on each `fn` signature. | `P\|b<s>..<e>\|MaybeIncorrect\|port P<T> { fn op(x: T) -> Outcome4 }` |

### 4.3 `02_visibility` (6 Errors)

| Code | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :--- | :--- | :--- |
| `E-VIS-EXPORT-COLLISION` | `lib.gift` or `workspace.gift` exports two distinct symbols under the same name. | Alias one re-export (`bind b.Entry: BEntry`). | `P\|b<s>..<e>\|MaybeIncorrect\|bind b.Entry: BEntry` |
| `E-VIS-FACADE-NON-EXPORT` | `lib.gift` or `workspace.gift` contains a non-export declaration or re-exports a `_`-prefixed `private(_)` item. | Restrict facade files to path-level `bind` re-exports of non-`_` items. | `P\|b<s>..<e>\|MaybeIncorrect\|bind mod.PublicItem` |
| `E-VIS-LEAK` | Exported item signature references a less-visible (`private(_)` or unexported) type or port. | Re-export the referenced type at matching or higher visibility, or wrap it opaquely. | `P\|b<s>..<e>\|MaybeIncorrect\|bind mod.ReferencedType` |
| `E-VIS-MANIFEST-DRIFT` | Derived `ExportManifest` digest diverges from the `lib.gift` / `workspace.gift` facade AST. | Regenerate the manifest via `giftc check` so facade and lock digests match. | `P\|b<s>..<e>\|MaybeIncorrect\|<regenerate_manifest>` |
| `E-VIS-PRIVATE-FIELD` | External module reads, writes, or constructs a `_`-prefixed private struct field. | Use a package-level constructor or accessor function defined alongside the type. | `P\|b<s>..<e>\|MaybeIncorrect\|Type.get_field(x)` |
| `E-VIS-PRIVATE-ITEM` | External module references a `_`-prefixed `private(_)` top-level item. | Call the module's exported entry point or drop the `_` prefix if package visibility is intended. | `P\|b<s>..<e>\|MaybeIncorrect\|<public_item>` |

## 5. ABI Seams, Effects, Secrets, and Zone Boundaries (`02_abi`, `02_effects`, `02_secret`, `02_zones` — 11 Codes)

| Code | Subsystem | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :--- | :--- | :--- | :--- |
| `E-ABI-LINEAR-ZST-FORBIDDEN` | `02_abi` | Bare `ZstLinear` ($q = 1$, size 0) crosses a `GFABI1` boundary (foreign callers could duplicate tokens by byte copy). | Replace with a non-ZST generational handle (`GfHandle16`) or keep linear witnesses inside Gift. | `P\|b<s>..<e>\|MaybeIncorrect\|handle: GfHandle16` |
| `E-ABI-SECRET-EXPORT` | `02_abi` | `Secret<T>` appears in a public or `GFABI1` FFI signature. | Export only sealed ciphertexts, MAC tags, or opaque `SecretSlotId` handles. | `P\|b<s>..<e>\|MaybeIncorrect\|slot: SecretSlotId` |
| `E-EFF-LINEAR-MULTISHOT` | `02_effects` | Linear value ($q = 1$) captured across a multi-shot or abortable effect handler (`M1` violation). | Restrict handler resumption to one-shot/affine or consume the linear resource before performing the effect. | `P\|b<s>..<e>\|MaybeIncorrect\|<consume_before_effect>` |
| `E-EFF-NON-REENTRANT` | `02_effects` | Non-reentrant effect handler invoked recursively while its own frame is active. | Restructure the handler to be non-reentrant or hoist shared state outside the active handler frame. | `P\|b<s>..<e>\|MaybeIncorrect\|<hoist_call>` |
| `E-EFF-NONTERM` | `02_effects` | Zone A function fails well-founded structural termination (`G_eff` check). | Ensure recursion/loops decrease a non-negative integer rank, or move unbounded loops to Zone B. | `P\|b<s>..<e>\|MaybeIncorrect\|always dec_rank: n >= 0` |
| `E-SEC-EXPOSE-CPS` | `02_secret` | `Secret<T>.expose_scoped(\|plain\| ...)` crosses a CPS suspension point or escapes its Rank-2 scope. | Perform constant-time operations synchronously inside `.expose_scoped` without yielding. | `P\|b<s>..<e>\|MaybeIncorrect\|<sync_ct_block>` |
| `E-SEC-FORBIDDEN-IMPL` | `02_secret` | Custom `by Debug`, `Eq`, `Hash`, `Codec`, or `PureFrozen` bound/impl attempted on `Secret<T>`. | Remove the forbidden protocol; compare secrets exclusively via `std.crypto` constant-time primitives. | `P\|b<s>..<e>\|MaybeIncorrect\|<remove_protocol>` |
| `E-SEC-PC-PERSIST` | `02_secret` | Secret-tainted control flow (`pc_secret = true`) executes `GSP2`, `GFTREC01`, I/O, or `CowFallback`. | Replace secret-dependent branches with branchless `CtSelect` before persisting or emitting I/O. | `P\|b<s>..<e>\|MaybeIncorrect\|ct_select(cond, a, b)` |
| `E-ZONE-BOUNDARY` | `02_zones` | Stricter zone calls a weaker zone without a `port`, or `PolyZone` survives monomorphization, or `!ZoneA` enters Zone A. | Invert the call through a `port` parameter from Zone B/C, or move orchestration into Zone B. | `P\|b<s>..<e>\|MaybeIncorrect\|by <PortName>` |
| `E-ZONE-CAPTURE-VIOLATION` | `02_zones` | Zone A closure captures a Zone B/C handle or violates monotone callback zone ordering (`M2`). | Extract pure Zone A data values before constructing the closure. | `P\|b<s>..<e>\|MaybeIncorrect\|bind v = handle.snapshot()` |
| `E-ZONE-PTRINT-FORBIDDEN` | `02_zones` | `PtrInt` or raw pointer-to-integer conversion used outside Zone C. | Replace `PtrInt` with fixed-width `U64` offsets or opaque generational handles in Zone A/B. | `P\|b<s>..<e>\|MaybeIncorrect\|U64` |

## 6. MVS-2A Memory, Linear Resources, and Concurrency (`03_memory`, `03_concurrency` — 20 Codes)

### 6.1 `03_memory` (15 Errors + 1 Warning)

| Code | Severity | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :---: | :--- | :--- | :--- |
| `E-MEM-ATOMIC-ZONE` | Error | Raw atomic or `Relaxed` ordering used inside deterministic Zone A. | Use MVS-2A value updates or Disjoint Fork-Join in Zone A; keep `port Atomic` in Zone B. | `P\|b<s>..<e>\|MaybeIncorrect\|<pure_value_update>` |
| `E-MEM-DISJOINT-FAIL` | Error | Place Trie alias analysis cannot prove two concurrent mutable accesses are disjoint. | Guard with `when i != j` or use a single-owner container swap method. | `P\|b<s>..<e>\|MaybeIncorrect\|when i != j { ... }` |
| `E-MEM-DMA-TIER-VIOLATION` | Error | In-flight DMA `BufLease<S, N>` violates tier rules (e.g., held across `Tier L-Strict` or unpinned buffer). | Allocate via linear `BufLease` and complete or register with `OrphanDmaTable` before scope exit. | `P\|b<s>..<e>\|MaybeIncorrect\|<complete_buf_lease>` |
| `E-MEM-FROZENVIEW-INTERIORMUT` | Error | `FrozenView<T>` constructed over a type containing interior mutability. | Remove interior-mutable fields or freeze only `PureFrozen` data. | `P\|b<s>..<e>\|MaybeIncorrect\|<pure_frozen_type>` |
| `E-MEM-LINEAR-EARLY-EXIT` | Error | Linear value ($q = 1$) left unconsumed on an early `?` propagation or `break` path. | Explicitly consume/release the linear handle before `?` or `break`. | `P\|b<s>..<e>\|MaybeIncorrect\|release(handle)` |
| `E-MEM-LINEAR-SPLIT-STATE` | Error | Linear value consumed in one `when`/`match` branch but left live in another at join point. | Consume the linear value symmetrically on every branch. | `P\|b<s>..<e>\|MaybeIncorrect\|else { release(handle) }` |
| `E-MEM-LOAN-LIMIT` | Error | Function exceeds `MAX_LOANS_PER_FN = 1024` active Brandner NLL loans. | Shorten view scopes or factor nested borrows into helper functions. | `P\|b<s>..<e>\|MaybeIncorrect\|<split_helper_fn>` |
| `E-MEM-LOOP-BORROW-CONFLICT` | Error | Active borrow carried across a `for` loop back-edge conflicts with next-iteration mutation. | Re-derive the view inside the loop body or index with a fixed-width `U64`. | `P\|b<s>..<e>\|MaybeIncorrect\|<index_u64>` |
| `E-MEM-MOVE-WHILE-BORROWED` | Error | Binding moved or mutated while an active borrow or `FrozenView` (`scoped_freeze_cnt > 0`) exists. | End the view's last use before mutating or moving the owner. | `P\|b<s>..<e>\|MaybeIncorrect\|<reorder_before_mut>` |
| `E-MEM-PARTIAL-LOOP` | Error | Value or field moved inside a `for` loop without re-initialization on all back-edges. | Pass a read-only view inside the loop or re-bind before the next iteration. | `P\|b<s>..<e>\|MaybeIncorrect\|<borrow_view>` |
| `E-MEM-PROMOTE-FORBIDDEN` | Error | Scoped view/lease promoted beyond owner lifetime, or Zone A implicit `CowClone` promotion attempted. | Return an owned value, or remove aliasing to satisfy `never: CowClone`. | `P\|b<s>..<e>\|MaybeIncorrect\|<owned_return>` |
| `E-MEM-PUREFROZEN-VIOLATION` | Error | Type in `T by PureFrozen` position fails `Send && !HasLinear && !HasArena && !HasInteriorMut && !HasFinalizer`. | Strip linear/mutable/arena fields from the shared type. | `P\|b<s>..<e>\|MaybeIncorrect\|<pure_frozen_struct>` |
| `E-MEM-STACK-BOUND` | Error | Static call-graph stack frame exceeds target high-water bound ($\mathbb{C}_{\max}$, e.g., `16 KiB` in Zone A). | Shrink stack-allocated arrays or move large buffers to bounded arenas. | `P\|b<s>..<e>\|MaybeIncorrect\|<bounded_arena_buf>` |
| `E-MEM-STACK-OVERFLOW` | Error | Compatibility alias for `E-MEM-STACK-BOUND` (Zone A 16 KiB static stack ceiling exceeded). | Reduce frame size or hoist large local arrays out of recursive/deep call chains. | `P\|b<s>..<e>\|MaybeIncorrect\|<bounded_arena_buf>` |
| `E-MEM-VIEW-ESCAPE` | Error | `FrozenView<T>` escapes its declaring lexical scope via return, field, or closure capture. | Copy the needed scalar field by value before returning or capturing. | `P\|b<s>..<e>\|MaybeIncorrect\|bind val = v.field` |
| `W-MEM-FALSE-SHARING` | Warning | Independently mutated concurrent/atomic fields share a 64-byte cache line. | Separate hot fields into cache-line-padded structs. | `P\|b<s>..<e>\|MaybeIncorrect\|<split_cache_line>` |

### 6.2 `03_concurrency` (4 Errors)

| Code | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :--- | :--- | :--- |
| `E-MEM-FORK-LINEAR-UNRECOVERABLE` | Linear resource moved into a cancellable Fork-Join branch without cancellation recovery. | Scope linear resource creation inside the child branch or register deterministic cleanup. | `P\|b<s>..<e>\|MaybeIncorrect\|<scoped_child_linear>` |
| `E-MEM-FORK-UNINTERRUPTIBLE-FFI` | Uninterruptible blocking Zone C FFI call inside a structured Fork-Join task. | Delegate blocking FFI to a bounded worker `port` supporting `CancelSignal`. | `P\|b<s>..<e>\|MaybeIncorrect\|<interruptible_port>` |
| `E-MEM-ORDERING-ILLEGAL` | Invalid atomic memory ordering (e.g., `Release` on load, `Acquire` on store, or CAS failure > success). | Use `Acquire`/`SeqCst` for loads and `Release`/`SeqCst` for stores. | `P\|b<s>..<e>\|MachineApplicable\|Ordering.Acquire` |
| `E-MEM-PAR-LINEAR-CAPTURE` | Parallel Fork-Join branches capture the same linear or exclusive lease handle. | Split the resource into disjoint slices/handles prior to forking. | `P\|b<s>..<e>\|MaybeIncorrect\|<disjoint_split>` |

## 7. `decide` Holes and Interactive Synthesis (`04_decide` — 4 Codes)

| Code | Severity | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :---: | :--- | :--- | :--- |
| `E-DECIDE-AMBIGUOUS` | Error | Strict/Zone A `decide` hole admits two distinct witnesses (`M1 != M2`). | Strengthen enclosing `always`/`keep` constraints using the reported `W\|` witnesses, or write the expression explicitly. | `P\|b<s>..<e>\|MaybeIncorrect\|<explicit_expr>` |
| `E-DECIDE-FUEL-EXHAUSTED` | Error | `decide` solver exhausted deterministic `Op-Count`/`rlimit` fuel before proving uniqueness or UNSAT. | Simplify constraints to linear `QF_IDL`/`QF_LIA` or supply the expression directly. | `P\|b<s>..<e>\|MaybeIncorrect\|<explicit_expr>` |
| `E-DECIDE-UNSAT` | Error | No expression satisfies active `decide` constraints; accompanied by MARCO `M\|mus=[...]|mcs=[...]`. | Relax or fix one clause in the reported Minimal Correction Set (`mcs`). | `P\|b<s>..<e>\|MachineApplicable\|<mcs_fix>` |
| `W-DECIDE-AMBIGUOUS` | Warning | Non-strict Zone B/C `decide` hole admits multiple witnesses (`M1 != M2`). | Narrow constraints or fill the hole before running `giftc build` (which rejects unresolved holes). | `P\|b<s>..<e>\|MaybeIncorrect\|<explicit_expr>` |

## 8. Constant-Time Security and Deterministic Runtime (`05_ct`, `05_runtime` — 6 Codes)

| Code | Subsystem | Severity | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :--- | :---: | :--- | :--- | :--- |
| `E-CT-INDIRECT-CALL` | `05_ct` | Error | Indirect call or dynamic `port` dispatch inside `.text.gift_ct` constant-time unit. | Replace with a direct monomorphic call to an audited CT helper. | `P\|b<s>..<e>\|MaybeIncorrect\|ct_helper(x)` |
| `E-CT-NO-HW-DIT` | `05_ct` | Error | Target CPU lacks hardware Data-Independent Timing (`DIT`/`DOITM`) under strict CT policy. | Target a DIT/DOITM-capable CPU profile or explicitly opt into software-only CT policy. | `P\|b<s>..<e>\|MaybeIncorrect\|--target <dit_target>` |
| `E-OBS-SECRET-LEAK` | `05_ct` | Error | `Secret<T>` flows into a branch condition, memory index, variable-latency op, or observable I/O/telemetry sink. | Use branchless `std.crypto` primitives (`ct_eq`, `CtSelect`) and redact logs. | `P\|b<s>..<e>\|MaybeIncorrect\|ct_select(mask, a, b)` |
| `W-SEC-TERMINATION-CHANNEL` | `05_ct` | Warning | Secret-dependent loop termination count detected in Zone B (`M3` TINI boundary). | Iterate over a fixed public upper bound and accumulate via `CtSelect`. | `P\|b<s>..<e>\|MaybeIncorrect\|for i in 0..fixed_len { ... }` |
| `E-TIME-WALL-IN-DEADLINE` | `05_runtime` | Error | `UtcInstant` / wall-clock time used in a deterministic `within` deadline or timeout. | Use monotonic logical/virtual time (`std.duration`) for deadlines and timeouts. | `P\|b<s>..<e>\|MaybeIncorrect\|within 50ms { ... }` |
| `E-UPG-IDEMPOTENCY-EPOCH` | `05_runtime` | Error | `IdempotencyKey` incorporates `code_epoch` or mismatches active `EpochLens` replay epoch. | Remove `code_epoch` from idempotency keys and supply a verified `EpochLens` migration adapter. | `P\|b<s>..<e>\|MaybeIncorrect\|<epoch_free_key>` |

## 9. Verification, `GFC3-v1`, Wall 2 TCB, and DDC (`06_ddc`, `06_gfc3`, `06_tcb`, `06_verify` — 15 Codes)

| Code | Subsystem | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :--- | :--- | :--- | :--- |
| `E-DDC-HASH-MISMATCH` | `06_ddc` | Diverse Double-Compiling detected a 1-bit SHA-256 mismatch across independent bootstrap compilers. | Audit deterministic build flags (`SOURCE_DATE_EPOCH=0`, `--remap-path-prefix`) and non-deterministic map iteration. | `P\|b<s>..<e>\|MaybeIncorrect\|<repro_build_flags>` |
| `E-GFC3-BAD-HEADER` | `06_gfc3` | `GFC3-v1 Raw` header truncated (<48B), wrong magic (`GFC3RAW\0`), bad version, or non-zero reserved flags. | Regenerate the certificate with matching `giftc verify` and check transport integrity. | `P\|b<s>..<e>\|MaybeIncorrect\|<regenerate_gfc3>` |
| `E-GFC3-FARKAS-SIGN` | `06_gfc3` | `FARKAS_I256` step supplied a negative multiplier ($\lambda_i < 0$). | Fix Wall 1 proof emission so all Farkas multipliers are non-negative `I256`. | `P\|b<s>..<e>\|MaybeIncorrect\|<nonneg_farkas>` |
| `E-GFC3-MISSING-ANTI-TAUT` | `06_gfc3` | Required `REQ_ANTI_TAUT` bit missing, vacuous premise (`UNSAT(P)`), or tautological goal (`UNSAT(!G)`). | Ensure preconditions are satisfiable and postconditions are non-trivial (`w_sat` + `w_viol`). | `P\|b<s>..<e>\|MaybeIncorrect\|always valid_dom: <sat_pred>` |
| `E-GFC3-OVERLONG-VARINT` | `06_gfc3` | Non-canonical/overlong `PrefixVarint-4` encoding in `GFC3-v1` stream. | Encode every integer in shortest canonical `PrefixVarint-4` form with non-zero low nibble. | `P\|b<s>..<e>\|MaybeIncorrect\|<canonical_pv4>` |
| `E-GFC3-QUOTA` | `06_gfc3` | Certificate exceeds `64 MiB` payload cap or linear step quota `16 * (48 + payload_len)`. | Split large obligations into modular `keep` lemmas so each certificate fits within quota. | `P\|b<s>..<e>\|MaybeIncorrect\|<split_lemma>` |
| `E-GFC3-RES-CONS` | `06_gfc3` | `0b111 RES_CONS` resource conservation check failed or contained invalid/overlapping bitmap. | Ensure every transition preserves exact conservation in `I256` arithmetic. | `P\|b<s>..<e>\|MaybeIncorrect\|keep conserved: <lhs> == <rhs>` |
| `E-GFC3-VC-MISMATCH` | `06_gfc3` | `target_sha256` / `GFC3-VC\0` commitment does not match artifact or Section 1+2 bytes. | Pass the exact matching artifact to `gift-verifier --artifact` or re-emit the certificate. | `P\|b<s>..<e>\|MaybeIncorrect\|<matching_artifact>` |
| `E-MUX-EXT-MASK` | `06_tcb` | `gift-verdict-mux` observed an unauthorized, out-of-range (`> 3` in v1.0), or mismatched `invoked_ext_mask` bit. | Register only approved `ABI-S3` extensions (`0..=3`) against identical artifact digests. | `P\|b<s>..<e>\|MaybeIncorrect\|<aligned_ext_mask>` |
| `E-TCB-OUT-DEGREE` | `06_tcb` | Wall 2 TCB crate imports third-party crates or exceeds dependency out-degree (`gift-tcb-core` MUST be 0). | Remove all external and Wall 1 dependencies from Wall 2 `Cargo.toml` manifests. | `P\|b<s>..<e>\|MaybeIncorrect\|<remove_tcb_dep>` |
| `E-TCB-SELF-CERT` | `06_tcb` | Untrusted Wall 1 (`giftc`) or Zone B/C component attempted to link TCB or self-issue `Proven`. | Emit `GFC3-v1` from Wall 1 and obtain verdicts exclusively from standalone `gift-verifier`. | `P\|b<s>..<e>\|MaybeIncorrect\|<decouple_tcb>` |
| `E-TCB-UNSAFE` | `06_tcb` | `unsafe`, missing `#![forbid(unsafe_code)]`, or panic-capable indexing/unwrap detected inside Wall 2. | Use checked slice cursors returning `Result` and enforce `#![no_std]` + `#![forbid(unsafe_code)]`. | `P\|b<s>..<e>\|MaybeIncorrect\|slice.get(i)` |
| `E-VER-LAUNDER` | `06_tcb` | Proof or verdict laundering attempted across a Zone or module boundary (`Unproved < Trust < Runtime < Dst < Proven`). | Discharge the callee with a `Proven` Wall 2 receipt or downgrade the caller's evidence claim. | `P\|b<s>..<e>\|MaybeIncorrect\|<downgrade_or_prove>` |
| `E-VER-WALLCLOCK-BANNED` | `06_tcb` | Wall-clock syscall (`SystemTime`/`Instant`) referenced in Wall 1/Wall 2 verification path. | Replace wall-clock checks with deterministic `Op-Count` / `step_quota` budgets. | `P\|b<s>..<e>\|MaybeIncorrect\|<step_quota_check>` |
| `E-VER-EVIDENCE-LAUNDERING` | `06_verify` | Attempted to upgrade `Unproved`/`Runtime` evidence to `Proven` without an attested Wall 2 `CoreReceipt`. | Produce a valid `GFC3-v1` certificate verified by Wall 2 before claiming `Proven`. | `P\|b<s>..<e>\|MaybeIncorrect\|<wall2_receipt>` |

## 10. Packaging, Licensing, Testing, and Workspace DAG (`08_pkg`, `08_testing`, `09_star11` — 10 Codes)

| Code | Subsystem | Trigger Summary | Recovery Hint | `--llm-compact` Patch Pattern |
| :--- | :--- | :--- | :--- | :--- |
| `E-LIC-FORBIDDEN` | `08_pkg` | Dependency SPDX license falls outside the commercial-free OSS allowlist (`MIT`, `Apache-2.0`, `BSD`, `MPL-2.0`, `Unicode-3.0`). | Replace the dependency with an allowlisted alternative and verify via SPDX scan. | `P\|b<s>..<e>\|MaybeIncorrect\|<allowlisted_dep>` |
| `E-PKG-CAP-ESCAPE` | `08_pkg` | Higher-order closure or callback attempts to smuggle a host capability outside its granted package sandbox. | Confine capability usage to lexical scopes inside the authorized package and return pure data. | `P\|b<s>..<e>\|MaybeIncorrect\|<return_pure_data>` |
| `E-PKG-CAP-EXCEEDED` | `08_pkg` | Package invokes a host effect outside its `gift.toml` manifest or attenuated parent capability policy. | Remove the unauthorized effect or explicitly declare and audit it in `gift.toml`. | `P\|b<s>..<e>\|MaybeIncorrect\|<declare_cap_in_toml>` |
| `E-PKG-CYCLIC-DEPENDENCY` | `08_pkg` | Compatibility alias for `E-MOD-PKG-CYCLE`: cyclic package or workspace dependency graph. | Extract shared types into an acyclic leaf package. | `P\|b<s>..<e>\|MaybeIncorrect\|<break_pkg_cycle>` |
| `E-PKG-EFFECT-MISMATCH` | `08_pkg` | Dependency `GFI2-GUA` effect signature exceeds the ceiling pinned in `GFCAS2-Pkg` / `gift.lock`. | Audit the dependency update and reject unexpected effect escalation or re-approve in `gift.toml`. | `P\|b<s>..<e>\|MaybeIncorrect\|<pin_effect_ceiling>` |
| `E-PKG-KEY-COLLISION` | `08_pkg` | Two workspace packages claim the same canonical package key or domain namespace. | Assign globally unique package names in `gift.toml`. | `P\|b<s>..<e>\|MaybeIncorrect\|name = "<unique_pkg>"` |
| `E-REGR-ORPHAN` | `08_testing` | Recorded `.gftr` (`GFTREC01`) regression trace is not bound to any active test or spec target. | Bind the `.gftr` file to an active `by Sim` regression test or remove the obsolete trace. | `P\|b<s>..<e>\|MaybeIncorrect\|<bind_gftr_test>` |
| `E-TEST-DOMAIN-LEAK` | `08_testing` | `TestOnly` item (`by Test`/`Sim`/`Prop`/`Fuzz`/`Bench`) referenced from a production Zone A/B/C module. | Confine `TestOnly` mocks to `*_test.gift` or `tests/` and inject production `port` adapters. | `P\|b<s>..<e>\|MaybeIncorrect\|<prod_port_adapter>` |
| `E-TEST-ORPHAN-WHITEBOX` | `08_testing` | Whitebox `*_test.gift` file has non-zero incoming dependency degree or lacks a target source module. | Move shared helpers to a `TestOnly` support module; never import `*_test.gift` from other files. | `P\|b<s>..<e>\|MaybeIncorrect\|<remove_test_import>` |
| `E-STAR11-COUPLING` | `09_star11` | Forbidden cross-crate dependency violating the dual-wall acyclic workspace DAG (Wall 1 -> Wall 2 or lateral layer coupling). | Move shared primitives to a lower-layer crate and keep Wall 1 strictly decoupled from Wall 2. | `P\|b<s>..<e>\|MaybeIncorrect\|<remove_forbidden_dep>` <!-- lint-ignore: PROF-JARGON --> |
