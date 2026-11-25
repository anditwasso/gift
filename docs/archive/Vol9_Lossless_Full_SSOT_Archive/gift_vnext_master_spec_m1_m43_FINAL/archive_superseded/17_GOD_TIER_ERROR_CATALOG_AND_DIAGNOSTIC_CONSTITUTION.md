# 17. Gift v1.0 God-Tier Error Catalog & Diagnostic Constitution

> **Status**: Frozen Normative SSOT (Milestones 1–33 Unified)  
> **Scope**: All Static Errors (`E-*`) and First-Class Actionable Warnings (`W-*`) across Compiler Passes `P0`–`P8`  
> **Wire Contract**: `gift.diag.v1` (NDJSON) · `GFTSPAN2` Zero-Leakage Span Symbolication · Tombstone-Only Code Stability

---

## 0. Constitutional Laws of Gift Diagnostics

Every diagnostic emitted by `gift check`, `gift verify`, `gift build`, `gift doc`, `gift fmt`, and `gift lsp` obeys six inviolable constitutional laws:

1. **Orthogonal Namespace Partition & Tombstone-Only Stability**: Every diagnostic belongs to exactly one of 11 non-overlapping namespaces (`E-LEX-*`, `E-SYN-*`, `E-TYP-*`, `E-STATE-*`, `E-EFF-*`, `E-MVS-*`/`E-MEM-*`, `E-REC-*`, `E-VER-*`, `E-WIRE-*`, `E-SEC-*`/`E-REFLECT-*`, `W-*`). Once published, a code ID is **never** reused or reassigned; superseded pre-v1.0 codes are permanently aliased in Appendix A.
2. **Poison-Firewall & Zero-Cascade Recovery**: `gift-syntax` uses 6 LL(1) synchronization bitmasks with single-turn panic suppression; `gift-check` absorbs upstream failures into `Ty::Error` and `EffRow::Error` so a single root error never cascades into spurious downstream errors across `P1`–`P8`.
3. **Zero-Leakage Symbolication (`GFTSPAN2`)**: Every diagnostic span and runtime `CoreErr` (`span: SpanId(u32)`) maps strictly back to `.gift` source coordinates via `GFTSPAN2`. Generated Rust internals (`_sN`, `__bb`, `core_m0`, `.rs` paths) MUST NEVER leak into user diagnostics.
4. **AI-First Repair Contract (`gift.diag.v1`)**: Every diagnostic serializes deterministically to `gift.diag.v1` NDJSON (`gift check --json`). Mechanical syntax/migration/style fixes MUST emit exact byte-span `fix_edits` tagged `"applicability": "MachineApplicable"`.
5. **Anti-Spec-Weakening Lock (`spec_immutable`)**: Any diagnostic triggered by a `spec` violation, Evidence Lattice breach, or Wall 2 failure sets `"spec_immutable": true`, signaling IDEs and AI repair loops that remediation MUST fix the implementation (or provide a stronger proof/audited `by trust`), NEVER weaken or delete the `spec` clause.
6. **Zero-Config Warning Governance**: Warnings (`W-*`) are actionable, low-noise, and promoted to errors under `--deny-warnings` or CI release profiles. Waivers require an explicit, time-bombed `[[lints.allow]]` entry in `gift.toml` with `item`, `code`, `reason`, and ISO-8601 `expires`.

---

## 1. Canonical `gift.diag.v1` NDJSON Wire Schema

Each line emitted by `gift check --json` / `gift verify --json` is a single UTF-8 JSON object conforming to `gift.diag.v1`:

```json
{
  "schema": "gift.diag.v1",
  "code": "E-LEX-NO-NIL",
  "severity": "error",
  "pass": "P0.0",
  "title": "Use of banned literal `nil` or `null`",
  "message": "Gift v1.0 has no `nil` or `null` literal; represent absence with `Option<T>` (`T?`) and `None`.",
  "primary_span": {
    "file": "src/orders.gift",
    "start_byte": 142,
    "end_byte": 145,
    "line": 7,
    "col": 22,
    "label": "`nil` is forbidden in Gift v1.0"
  },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    {
      "file": "src/orders.gift",
      "start_byte": 142,
      "end_byte": 145,
      "replacement": "None"
    }
  ],
  "counterexample": null,
  "help": "Replace `nil` with `None` and ensure the binding or return type is `T?`.",
  "docs_url": "https://gift-lang.org/errors/E-LEX-NO-NIL"
}
```

### Normative Field Definitions
| Field | Type | Contract |
| :--- | :--- | :--- |
| `schema` | `string` | Always `"gift.diag.v1"`. |
| `code` | `string` | Canonical Code ID from this Constitution. |
| `severity` | `"error" \| "warning"` | `"error"` for `E-*`, `"warning"` for `W-*`. |
| `pass` | `string` | Emitting pass (`P0.0`, `P0.5`, `P1.0`, `P1.5`, `P2.0`, `P2.5`, `P3.0`, `P3.5`, `P3.75`, `P4`, `P5`, `P6`, `P7`, `P8`). |
| `title` | `string` | Concise invariant summary (`<= 80` chars). |
| `message` | `string` | Concrete instance explanation naming exact symbols, types, states, or limits. |
| `primary_span` | `Span` | Exact UTF-8 byte offsets + 1-based `line`/`col` + inline `label`. |
| `secondary_spans` | `Span[]` | Supporting sites (conflicting impl, origin scope, prior state, or spec clause). |
| `spec_immutable` | `bool` | `true` for verification/safety/IFC/Wall 2 violations; prevents automated spec weakening. |
| `applicability` | `"MachineApplicable" \| "MaybeIncorrect" \| "HasPlaceholders" \| "Manual"` | `MachineApplicable` guarantees the edit compiles cleanly without changing intended semantics. |
| `fix_edits` | `TextEdit[]` | Non-overlapping UTF-8 byte-span replacements applied atomically. |
| `counterexample` | `object \| null` | Populated by `P6` (`gift-verify`) with MARCO MUS witness bindings & runnable `example` snippet. |
| `help` | `string` | Actionable human & AI remediation guidance. |
| `docs_url` | `string` | Canonical `gift explain <CODE>` / reference URL. |

---

## 2. Compiler Pass Ownership Matrix (`P0`–`P8`)

| Pass | Sub-Pass | Owning Crate | Responsibility | Diagnostic Namespaces |
| :--- | :--- | :--- | :--- | :--- |
| **P0** | `P0.0` | `gift-syntax` | Single-pass Lexer, Naming Constitution, Unit Literals, Bidi Guard | `E-LEX-*` |
| **P0** | `P0.5` | `gift-syntax` | LL(1) + 19-tier Pratt Parser, `FOLLOW_TYPE_ARGS`, `TriviaMap` | `E-SYN-*` |
| **P1** | `P1.0` | `gift-check` | Monomorphic HM Inference, Currency/Units, Maranget Exhaustiveness, Value-First Induction | `E-TYP-*` |
| **P1** | `P1.5` | `gift-check` | Ordered Covered-Type Orphan Rule, Open-World Overlap, `G_param` Poly-Recursion | `E-TYP-*` |
| **P2** | `P2.0` | `gift-check` | Remy Effect Rows, Rank-2 Tenant Brands, Role Attenuation, `!CPS` Barriers | `E-EFF-*` |
| **P2** | `P2.5` | `gift-check` | Typestate Lifecycle Graph ($O(V+E)$ Reachability, Dead-Ends, Payload Intersections) | `E-STATE-*` |
| **P3** | `P3.0` | `gift-check` | 3-Zone Seams, Recovery/Retry/Saga Algebra, Mode 3 IFC/TINI, Supply-Chain Budgets, Wire Schema Lock, Cron | `E-EFF-*`, `E-REC-*`, `E-WIRE-*`, `E-SEC-*`, `W-IDEMP-*`, `W-DEPRECATED` |
| **P3** | `P3.5` | `gift-check` | Pure-Predicate Query Quotation (`RelPlan<Row, B>`) & Monomorphization | `W-CODEGEN-*` |
| **P3** | `P3.75` | `gift-vm` (Role 4) | Air-Gapped Comptime `const` Evaluation & Read-Only `std.reflect` | `E-REFLECT-*`, `E-IFC-*` |
| **P4** | `P4` | `gift-memir` | MVS-2A Borrow Preservation, `split_at_mut`, Linear Leases, Zone A Bounds, Stack Upper Bounds | `E-MVS-*`, `E-MEM-*`, `W-MEM-*`, `W-EFF-*` |
| **P5** | `P5` | `gift-causal` | Causal Graph, `GFI1 v2` 4-Hash Early Cutoff, Intra-Doc Symbol Resolution | `W-DOC-*` |
| **P6** | `P6` | `gift-verify` | Evidence Lattice, Tier 1–3 SMT Verification, MARCO MUS, `by trust` Expiry | `E-VER-*`, `W-SPEC-*` |
| **P7** | `P7` | `gift-codegen-rust` | Rust Workspace Emission (`core_m0`, `dist_m2`, `app_host`), `GFI1 v2`, `GFTSPAN2` | `E-WIRE-*`, `W-CODEGEN-*` |
| **P8** | `P8` | `gift-verifier` | Wall 2 TCB Audit (`{syn, sha2}` only), `GFC1 v2` Independent Proof Checking | `E-VER-WALL2-REJECT` |

---

## 3. Master Diagnostic Quick-Reference Index (72 Codes)

| # | Code ID | Sev | Pass | Applicability | Summary Trigger |
| :-: | :--- | :---: | :---: | :--- | :--- |
| 1 | `E-LEX-NO-AT` | `E` | `P0.0` | `MachineApplicable` | `@` attribute token encountered (deleted in v1.0) |
| 2 | `E-LEX-NO-NIL` | `E` | `P0.0` | `MachineApplicable` | `nil` or `null` literal used instead of `None` |
| 3 | `E-LEX-CASE-VIOLATION` | `E` | `P0.0` | `MachineApplicable` | `UpperIdent` / `LowerIdent` namespace casing violated |
| 4 | `E-LEX-BAD-UNIT` | `E` | `P0.0` | `MachineApplicable` | Civil duration (`d/w/mo/y`) or non-IEC byte (`KB/MB/GB`) suffix |
| 5 | `E-LEX-BANNED-OPERATOR` | `E` | `P0.0` | `MachineApplicable` | Banned operator (`?.`, `::`, `~`, `$`, `?:`, `++`, `--`, `+%`, `+\|`, `+?=`) |
| 6 | `E-LEX-UNICODE-BIDI` | `E` | `P0.0` | `MachineApplicable` | Unescaped Unicode Bidi override/isolate character in source |
| 7 | `E-SYN-DESIGN-NO-STATE-BLOCK` | `E` | `P0.5` | `MachineApplicable` | Legacy `state { ... }` block inside `design` |
| 8 | `E-SYN-CALLSITE-VAR-REQUIRED` | `E` | `P0.5` | `MachineApplicable` | Mutable argument passed without call-site `var` |
| 9 | `E-SYN-MAX-DEPTH` | `E` | `P0.5` | `Manual` | AST nesting exceeds `MAX_PARSE_DEPTH` (256) |
| 10 | `E-SYN-NO-TURBOFISH` | `E` | `P0.5` | `MachineApplicable` | `::<T>` or `.<T>` turbofish used instead of `f<T>(x)` |
| 11 | `E-SYN-NO-PIPE-CLOSURE` | `E` | `P0.5` | `MachineApplicable` | `\|x\| expr` closure syntax used instead of `x => expr` |
| 12 | `E-SYN-DELETED-KEYWORD` | `E` | `P0.5` | `MachineApplicable` | Deleted keyword (`loop`, `do`, `pub`, `mut`, `async`, `await`, `module`) |
| 13 | `E-SYN-POST-ARROW-WITH` | `E` | `P0.5` | `MachineApplicable` | `with` clause placed after `-> ReturnType` |
| 14 | `E-TYP-POLY-RECURSION` | `E` | `P1.5` | `Manual` | Positive cycle or const-generic drift in `G_param(C)` |
| 15 | `E-TYP-ORPHAN` | `E` | `P1.5` | `Manual` | `coherent handle` violates Ordered Covered-Type orphan rule |
| 16 | `E-TYP-OVERLAP` | `E` | `P1.5` | `Manual` | Two `coherent handle` impls unify under open-world check |
| 17 | `E-TYP-CURRENCY-MISMATCH` | `E` | `P1.0` | `Manual` | Arithmetic/comparison between distinct `Money<C1>` and `Money<C2>` |
| 18 | `E-TYP-DRV-SUPER-MISMATCH` | `E` | `P1.5` | `Manual` | Derived `Ord`/`Hash` paired with manual `Eq` |
| 19 | `E-TYP-DERIVABLE-BLANKET` | `E` | `P1.5` | `Manual` | Blanket `coherent handle` for a derivable Value-First effect in `std` |
| 20 | `E-TYP-EXHAUSTIVENESS` | `E` | `P1.0` | `HasPlaceholders` | Non-exhaustive `match` expression missing pattern arms |
| 21 | `E-TYP-UNCHECKED-OVERFLOW` | `E` | `P1.0` | `MaybeIncorrect` | Unchecked arithmetic in Zone A without `+?`/`Wrap`/`Sat` or proof |
| 22 | `E-STATE-INVALID-CALL` | `E` | `P2.5` | `Manual` | `on` transition called on incompatible static typestate |
| 23 | `E-STATE-UNREACHABLE` | `E` | `P2.5` | `Manual` | Declared `states` node unreachable from `init` |
| 24 | `E-STATE-DEAD-END` | `E` | `P2.5` | `Manual` | Non-terminal `states` node has zero outgoing transitions |
| 25 | `E-STATE-PAYLOAD-MISMATCH` | `E` | `P2.5` | `Manual` | State transition payload fields missing or outside multi-source intersection |
| 26 | `E-EFF-SHADOWED-TENANT` | `E` | `P2.0` | `Manual` | Nested `Tenant` handler installed when `Tenant ∈ Δ` |
| 27 | `E-EFF-TENANT-BRAND-MISMATCH` | `E` | `P2.0` | `Manual` | Rank-2 tenant brand `'t` escapes scope or crosses tenant boundaries |
| 28 | `E-EFF-ROLE-ESCALATION` | `E` | `P2.0` | `Manual` | Covariant `Session<out Role>` widened to higher privilege |
| 29 | `E-EFF-CPS-IN-NONCPS` | `E` | `P2.0` | `Manual` | Resumable/CPS effect (`Retry`, `timeout`, yield) inside `!CPS` (`Db.tx`) |
| 30 | `E-EFF-UNHANDLED` | `E` | `P2.0` | `MaybeIncorrect` | Effect invoked without `with` declaration or enclosing handler |
| 31 | `E-EFF-ZONE-A-VIOLATION` | `E` | `P3.0` | `Manual` | Zone B/C effect or non-determinism used inside Zone A `core_m0` |
| 32 | `E-EFF-CRON-UTC-RECURRENCE` | `E` | `P3.0` | `MaybeIncorrect` | `std.cron` recurrence anchored to `WallTime`/UTC instead of `(CivilRecurrence, TzId)` |
| 33 | `E-MVS-ALIAS-INDEX` | `E` | `P4` | `Manual` | Unproven disjoint mutable indexing `f(var xs[i], var xs[j])` |
| 34 | `E-MVS-VAR-ESCAPE` | `E` | `P4` | `Manual` | Mutable `var` reference or capture escapes lexical scope or crosses yield |
| 35 | `E-MVS-PARALLEL-VAR-RACE` | `E` | `P4` | `Manual` | Conflicting `var` access across `parallel` branches |
| 36 | `E-MEM-LINEAR-SPLIT` | `E` | `P4` | `Manual` | `OneShotLease` or `DurableLease` duplicated, dropped, or unevenly consumed |
| 37 | `E-MEM-ZONE-A-HEAP` | `E` | `P4` | `MaybeIncorrect` | Unbounded heap collection (`Vec`/`Map`/`Text`) in Zone A `core_m0` |
| 38 | `E-MEM-STACK-BOUND` | `E` | `P4` | `Manual` | Static Zone A `step` stack exceeds `max_step_stack_bytes` / `thread_stack / 4` |
| 39 | `E-REC-RETRY-NON-IDEMPOTENT` | `E` | `P3.0` | `Manual` | `Retry` wraps an `OpaqueNonIdem` / `OpaqueNonIdempotentE2` effect |
| 40 | `E-REC-COMPENSATE-NON-IDEMPOTENT` | `E` | `P3.0` | `Manual` | `compensate` block invokes an `OpaqueNonIdem` effect |
| 41 | `E-REC-COMPENSATE-EXCEEDS-BUDGET` | `E` | `P3.0` | `Manual` | Static saga compensation depth exceeds `max_compensate_frames` or loops unboundedly |
| 42 | `E-REC-CATCH-HALT` | `E` | `P3.0` | `Manual` | `catch` attempts to intercept or suppress a fatal `Halt(h)` outcome |
| 43 | `E-VER-ASSUMPTION-WEAKER-THAN-PROOF` | `E` | `P6` | `Manual` | `by smt`/`by induction` imports a `by dst` or `by trust` lemma |
| 44 | `E-VER-WALL2-REJECT` | `E` | `P8` | `Manual` | Wall 2 (`gift-verifier`) rejects `GFC1 v2` certificate or `core_m0` bundle |
| 45 | `E-VER-TRUST-EXPIRED` | `E` | `P6` | `Manual` | `by trust(..., expires)` date has elapsed in CI/release build |
| 46 | `E-VER-SPEC-FALSIFIED` | `E` | `P6` | `Manual` | SMT solver refutes `spec` clause with concrete MARCO MUS counterexample |
| 47 | `E-VER-TIMEOUT-UNRESCUED` | `E` | `P6` | `Manual` | SMT solver times out without discharging VC or rescue strategy |
| 48 | `E-WIRE-SCHEMA-DRIFT` | `E` | `P3.0` | `Manual` | Persisted `type`/`design` breaks compatibility with `schema.lock` / `GFI1 v2` |
| 49 | `E-WIRE-TAG-COLLISION` | `E` | `P3.0` | `Manual` | Duplicate `#N` tag or Tier-2 `BLAKE3` `wire_name` hash in same record/sum |
| 50 | `E-WIRE-TOMBSTONE-REUSE` | `E` | `P3.0` | `Manual` | New field or variant reuses a tombstoned `#N` tag or `wire_name` |
| 51 | `E-SEC-DEP-EFFECT-ESCALATION` | `E` | `P3.0` | `Manual` | Dependency requests effect outside `gift.toml` supply-chain effect budget |
| 52 | `E-SEC-SECRET-BRANCH` | `E` | `P3.0` | `Manual` | Control-flow branch, index, or variable-time op on `Secret<T>` |
| 53 | `E-IFC-SECRET-LEAK` | `E` | `P3.0` | `Manual` | `Secret<T>` or `SealedPii` flows into public sink (`Display`/`Codec`/`ObsSafe`/`reflect`) |
| 54 | `E-SEC-UNTRUSTED-SINK` | `E` | `P3.0` | `Manual` | `Untrusted<T>` or `StaleView<T>` crosses into Zone A/SQL without `TaintGate` |
| 55 | `E-REFLECT-OPAQUE-TYPE` | `E` | `P3.75` | `Manual` | `std.reflect` inspects fields/variants of an `opaque type` across module boundary |
| 56 | `E-REFLECT-RUNTIME-ESCAPE` | `E` | `P3.75` | `Manual` | `std.reflect` called outside `const` or `TypeInfo` escapes to runtime |
| 57 | `E-REFLECT-CONST-FUEL-EXCEEDED` | `E` | `P3.75` | `Manual` | `P3.75` `const` evaluation exceeds `gift-vm` Role 4 fuel/arena budget or purity |
| 58 | `W-MEM-COW-QUADRATIC` | `W` | `P4` | `MaybeIncorrect` | Shared `CowArc` mutated inside loop causing $O(N^2)$ cloning |
| 59 | `W-IDEMP-MISSING` | `W` | `P3.0` | `HasPlaceholders` | `with Db.tx` in durable/API workflow omits `idempotency: key` |
| 60 | `W-SPEC-TRUST-EXPIRING-SOON` | `W` | `P6` | `Manual` | `by trust(..., expires)` expires within 14 days |
| 61 | `W-MEM-STEP-STACK-HIGH` | `W` | `P4` | `Manual` | Zone A `step` static stack exceeds `warn_step_stack_ratio` (75%) |
| 62 | `W-EFF-CPS-FRAME-LARGE` | `W` | `P4` | `Manual` | `PersistedCps<S>` checkpoint frame exceeds `warn_cps_frame_bytes` (64 KiB) |
| 63 | `W-CODEGEN-MONO-BLOAT` | `W` | `P3.5` | `Manual` | Generic function exceeds 32 monomorphized instances |
| 64 | `W-DEPRECATED` | `W` | `P3.0` | `Manual` | Reference to item annotated with `/// Deprecated(since = "...")` |
| 65 | `W-DOC-BROKEN-LINK` | `W` | `P5` | `Manual` | Broken intra-doc link or undocumented `export` item in `gift doc` |

---

| 66 | `E-STATE-STALE-ACROSS-YIELD` | Error | `P2.5` | Manual | Calling `on` transition on `StaleView<D<S>>` after CPS yield |
| 67 | `E-WIRE-STATE-EVOLUTION-BREAK` | Error | `P3.0` | Manual | Removing/narrowing `states` node held by live `GSP2` frames |
| 68 | `E-IFC-SECRET-SIZE-LEAK` | Error | `P3.75` | Manual | Querying `size_of`/`layout_of` on `Secret<T>` outside `std.crypto` |
| 69 | `E-REC-COMPENSATE-IN-TX` | Error | `P3.0` | Manual | Registering `compensate` lexically inside `with Db.tx(...)` |
| 70 | `E-SYN-VAR-ARG-NOT-PLACE` | Error | `P0.5` | `MachineApplicable` | Using call-site `var` on non-place expression |
| 71 | `E-TYP-BREAK-VAL-IN-COND-WHILE` | Error | `P1.0` | `MachineApplicable` | Using valued `break expr` inside conditional `while cond` |
| 72 | `W-STATE-VACUOUS-TRANSITION` | Warning | `P6` | Manual | `P6` proves `UNSAT(state_inv(S1) && guard)` on `on` edge |

## Namespace 1: `E-LEX-*` — Lexer & Naming Constitution (`P0.0`)

### `E-LEX-NO-AT`
- **Code ID**: `E-LEX-NO-AT` *(supersedes legacy `E-SYN-NO-AT-ATTRS`)*
- **Compiler Pass**: `P0.0` (`gift-syntax` Lexer)
- **Trigger Rule**: Encountering ASCII `@` (`0x40`) outside string/raw-string literals or comments. `TokenKind::At` is permanently deleted from Gift v1.0.
- **Minimal Failing Snippet**:
```gift
@derive(Eq, Codec)
type Invoice = { id: Str<32>, total: Int }
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MachineApplicable` for known pre-v1.0 attributes (`@derive(...)` -> delete, since Value-First induction is automatic; `@wire(N)` -> trailing `#N`; `@test` -> `spec { example ... }`; `@allow(...)` -> `gift.toml [[lints.allow]]`).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-LEX-NO-AT",
  "severity": "error",
  "pass": "P0.0",
  "title": "Banned `@` attribute token",
  "message": "`@` attributes are permanently removed in Gift v1.0; Value-First `Eq` and `Codec` are synthesized automatically.",
  "primary_span": { "file": "src/invoice.gift", "start_byte": 0, "end_byte": 18, "line": 1, "col": 1, "label": "remove `@derive(Eq, Codec)`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/invoice.gift", "start_byte": 0, "end_byte": 19, "replacement": "" }
  ],
  "counterexample": null,
  "help": "Remove `@derive(...)`; types derive structural Eq, Ord, Hash, Codec, Debug, and Display by default. Use `opaque type` to opt out.",
  "docs_url": "https://gift-lang.org/errors/E-LEX-NO-AT"
}
```

### `E-LEX-NO-NIL`
- **Code ID**: `E-LEX-NO-NIL`
- **Compiler Pass**: `P0.0` (`gift-syntax` Lexer)
- **Trigger Rule**: Lexing the bare identifier `nil` or `null` in any value or pattern position.
- **Minimal Failing Snippet**:
```gift
fn find_coupon(code: Str<16>) -> Str<16>? {
  nil
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MachineApplicable` — replace `nil`/`null` token span with `None`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-LEX-NO-NIL",
  "severity": "error",
  "pass": "P0.0",
  "title": "Banned `nil`/`null` literal",
  "message": "`nil` does not exist in Gift v1.0; use `None` for optional `T?` values.",
  "primary_span": { "file": "src/coupon.gift", "start_byte": 46, "end_byte": 49, "line": 2, "col": 3, "label": "replace with `None`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/coupon.gift", "start_byte": 46, "end_byte": 49, "replacement": "None" }
  ],
  "counterexample": null,
  "help": "Use `None` and `Some(value)` with `T?` (`Option<T>`).",
  "docs_url": "https://gift-lang.org/errors/E-LEX-NO-NIL"
}
```

### `E-LEX-CASE-VIOLATION`
- **Code ID**: `E-LEX-CASE-VIOLATION`
- **Compiler Pass**: `P0.0` (`gift-syntax` Lexer)
- **Trigger Rule**: Violating the Lexer-Enforced Namespace Partition: (a) a Type, Effect, Design, or Enum Constructor contains `_` or starts with lowercase (`[a-z]`), violating `UpperIdent ::= [A-Z][A-Za-z0-9]*`; or (b) a value, field, function, `on` transition, or module starts with uppercase (`[A-Z]`) or contains camelCase, violating `LowerIdent ::= [a-z_][a-z0-9_]*`.
- **Minimal Failing Snippet**:
```gift
type Order_Status = | Pending | paid
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MachineApplicable` — convert violating Type/Constructor identifiers to strict `PascalCase` (`OrderStatus`, `Paid`) and violating value/fn/field identifiers to `snake_case`, updating all local references within the module.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-LEX-CASE-VIOLATION",
  "severity": "error",
  "pass": "P0.0",
  "title": "Naming Constitution casing violation",
  "message": "Type name `Order_Status` contains `_`; types, effects, designs, and constructors must be strict PascalCase (`UpperIdent`).",
  "primary_span": { "file": "src/order.gift", "start_byte": 5, "end_byte": 17, "line": 1, "col": 6, "label": "invalid `UpperIdent`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/order.gift", "start_byte": 5, "end_byte": 17, "replacement": "OrderStatus" }
  ],
  "counterexample": null,
  "help": "Rename `Order_Status` to `OrderStatus` (strict `[A-Z][A-Za-z0-9]*`).",
  "docs_url": "https://gift-lang.org/errors/E-LEX-CASE-VIOLATION"
}
```

### `E-LEX-BAD-UNIT`
- **Code ID**: `E-LEX-BAD-UNIT`
- **Compiler Pass**: `P0.0` (`gift-syntax` Lexer)
- **Trigger Rule**: Numeric literal carries a forbidden duration suffix (`d`, `w`, `mo`, `y` — civil calendar units are ambiguous across DST/leap years; only SI `ns`, `us`, `ms`, `s`, `m`, `h` are legal) or decimal byte suffix (`KB`, `MB`, `GB`, `TB` — only IEC binary `B`, `KiB`, `MiB`, `GiB`, `TiB` are legal).
- **Minimal Failing Snippet**:
```gift
let ttl = 7d
let max_body = 16MB
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MachineApplicable` for byte units (`16MB` -> `16MiB`) and exact hour conversion for fixed durations (`7d` -> `168h` or `CivilDuration.days(7)`).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-LEX-BAD-UNIT",
  "severity": "error",
  "pass": "P0.0",
  "title": "Forbidden duration or byte unit suffix",
  "message": "Suffix `MB` is banned to avoid base-10/base-2 ambiguity; use IEC binary suffixes (`B`, `KiB`, `MiB`, `GiB`, `TiB`).",
  "primary_span": { "file": "src/config.gift", "start_byte": 28, "end_byte": 32, "line": 2, "col": 16, "label": "non-IEC byte suffix `MB`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/config.gift", "start_byte": 28, "end_byte": 32, "replacement": "16MiB" }
  ],
  "counterexample": null,
  "help": "Use `16MiB` for 16 * 1024^2 bytes, or `16_000_000B` for exact decimal bytes.",
  "docs_url": "https://gift-lang.org/errors/E-LEX-BAD-UNIT"
}
```

### `E-LEX-BANNED-OPERATOR`
- **Code ID**: `E-LEX-BANNED-OPERATOR`
- **Compiler Pass**: `P0.0` (`gift-syntax` Lexer)
- **Trigger Rule**: Lexer encounters any permanently banned operator token: `?.`, `::`, `~`, `$`, `?:`, `++`, `--`, `+%`, `+|`, or `+?=`.
- **Minimal Failing Snippet**:
```gift
let name = user?.profile?.name ?: "guest"
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MachineApplicable` — rewrite `::` -> `.`, `?:` -> `??`, `x++` -> `x = x + 1`, `a +% b` -> `Wrap(a) + Wrap(b)`, and `a?.b` -> `a.map(v => v.b)` (preventing ambiguity with fallible `expr?.field`).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-LEX-BANNED-OPERATOR",
  "severity": "error",
  "pass": "P0.0",
  "title": "Use of permanently banned operator `?:`",
  "message": "Elvis operator `?:` is banned; Gift v1.0 uses `??` for right-associative `Option<T>` coalescing.",
  "primary_span": { "file": "src/user.gift", "start_byte": 31, "end_byte": 33, "line": 1, "col": 32, "label": "replace `?:` with `??`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/user.gift", "start_byte": 31, "end_byte": 33, "replacement": "??" }
  ],
  "counterexample": null,
  "help": "Use `??` for optional coalescing and `.map(...)` for optional chaining (reserving `expr?.field` strictly for `?` error propagation).",
  "docs_url": "https://gift-lang.org/errors/E-LEX-BANNED-OPERATOR"
}
```

### `E-LEX-UNICODE-BIDI`
- **Code ID**: `E-LEX-UNICODE-BIDI`
- **Compiler Pass**: `P0.0` (`gift-syntax` Lexer)
- **Trigger Rule**: Source file contains unescaped Unicode Bidirectional control codepoints (`U+202A`..`U+202E`, `U+2066`..`U+2069`, `U+061C`, `U+200E`, `U+200F`) in code, comments, or string literals (UTS #39 Trojan Source defense).
- **Minimal Failing Snippet**:
```gift
let role = "user\u{202E}admin" // raw U+202E embedded in source
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MachineApplicable` — inside string literals replace raw codepoint with explicit `\u{XXXX}` escape; outside strings strip the control codepoint.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-LEX-UNICODE-BIDI",
  "severity": "error",
  "pass": "P0.0",
  "title": "Unescaped Unicode Bidi control character",
  "message": "Raw bidirectional override `U+202E` is forbidden in `.gift` source files.",
  "primary_span": { "file": "src/auth.gift", "start_byte": 16, "end_byte": 19, "line": 1, "col": 17, "label": "raw U+202E Bidi control character" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/auth.gift", "start_byte": 16, "end_byte": 19, "replacement": "\\u{202E}" }
  ],
  "counterexample": null,
  "help": "Escape bidirectional control characters with `\\u{202E}` inside string literals or remove them from source.",
  "docs_url": "https://gift-lang.org/errors/E-LEX-UNICODE-BIDI"
}
```

---

## Namespace 2: `E-SYN-*` — Parser & LL(1) Grammar (`P0.5`)

### `E-SYN-DESIGN-NO-STATE-BLOCK`
- **Code ID**: `E-SYN-DESIGN-NO-STATE-BLOCK`
- **Compiler Pass**: `P0.5` (`gift-syntax` Parser)
- **Trigger Rule**: Parser encounters `state { ... }` inside a `design` declaration. Milestone 32 permanently bans `state { ... }` blocks in favor of bare fields (freeing `state` as an ordinary field identifier and unifying typestate via `states { ... }`).
- **Minimal Failing Snippet**:
```gift
design Vault(id: Str<32>) {
  state { var balance: Int #1 }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MachineApplicable` — unwrap `state { ... }` and hoist its member declarations directly into the `design` body.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-SYN-DESIGN-NO-STATE-BLOCK",
  "severity": "error",
  "pass": "P0.5",
  "title": "`state { ... }` block banned inside `design`",
  "message": "Declare fields directly inside `design Vault`; `state { ... }` blocks are removed in Gift v1.0.",
  "primary_span": { "file": "src/vault.gift", "start_byte": 30, "end_byte": 59, "line": 2, "col": 3, "label": "unwrap `state { ... }` into bare fields" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/vault.gift", "start_byte": 30, "end_byte": 59, "replacement": "var balance: Int #1" }
  ],
  "counterexample": null,
  "help": "Place fields directly in the `design` body in canonical order: bare fields -> `states` -> `init` -> `fn` -> `on` -> `spec`.",
  "docs_url": "https://gift-lang.org/errors/E-SYN-DESIGN-NO-STATE-BLOCK"
}
```

### `E-SYN-CALLSITE-VAR-REQUIRED`
- **Code ID**: `E-SYN-CALLSITE-VAR-REQUIRED`
- **Compiler Pass**: `P0.5` / `P1.0` (`gift-syntax` + `gift-check` call-site binder)
- **Trigger Rule**: Passing an argument to a `var` parameter without the mandatory call-site `var` marker (`Arg ::= "var"? Expr`). Every in-place mutation must be syntactically visible at the call site.
- **Minimal Failing Snippet**:
```gift
fn debit(var bal: Int, amt: Int) { bal = bal - amt }
fn run() {
  var total = 100
  debit(total, 20)
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MachineApplicable` — insert `var ` immediately before the argument expression (`debit(var total, 20)`).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-SYN-CALLSITE-VAR-REQUIRED",
  "severity": "error",
  "pass": "P0.5",
  "title": "Missing call-site `var` for mutable parameter",
  "message": "Parameter `bal` of `debit` is declared `var`; call sites must pass `var total` explicitly.",
  "primary_span": { "file": "src/ledger.gift", "start_byte": 90, "end_byte": 95, "line": 4, "col": 9, "label": "insert `var ` before `total`" },
  "secondary_spans": [
    { "file": "src/ledger.gift", "start_byte": 9, "end_byte": 21, "line": 1, "col": 10, "label": "parameter declared `var` here" }
  ],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/ledger.gift", "start_byte": 90, "end_byte": 90, "replacement": "var " }
  ],
  "counterexample": null,
  "help": "Prefix the mutable argument with `var` so mutation is visible at the call site.",
  "docs_url": "https://gift-lang.org/errors/E-SYN-CALLSITE-VAR-REQUIRED"
}
```

### `E-SYN-MAX-DEPTH`
- **Code ID**: `E-SYN-MAX-DEPTH`
- **Compiler Pass**: `P0.5` (`gift-syntax` Parser)
- **Trigger Rule**: Recursive expression, pattern, type, or block nesting depth exceeds `MAX_PARSE_DEPTH` (256), preventing stack exhaustion on adversarial inputs.
- **Minimal Failing Snippet**:
```gift
let deep = (((((((((((... 260 nested parens ...)))))))))))
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — factor deeply nested expressions or types into named `let` bindings or helper functions.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-SYN-MAX-DEPTH",
  "severity": "error",
  "pass": "P0.5",
  "title": "Maximum AST nesting depth exceeded",
  "message": "Expression nesting depth exceeded `MAX_PARSE_DEPTH` (256); parsing halted safely.",
  "primary_span": { "file": "src/expr.gift", "start_byte": 267, "end_byte": 268, "line": 1, "col": 268, "label": "depth limit 256 reached here" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Break the deeply nested expression or type into intermediate `let` bindings or helper functions.",
  "docs_url": "https://gift-lang.org/errors/E-SYN-MAX-DEPTH"
}
```

### `E-SYN-NO-TURBOFISH`
- **Code ID**: `E-SYN-NO-TURBOFISH`
- **Compiler Pass**: `P0.5` (`gift-syntax` Parser)
- **Trigger Rule**: Parser encounters Rust-style `::<T>` or legacy M21 `.<T>` generic application syntax instead of zero-turbofish `f<T>(x)` (disambiguated in $O(N)$ via `FOLLOW_TYPE_ARGS` + 1-bit `failed_lt`).
- **Minimal Failing Snippet**:
```gift
let id = parse::<OrderId>(raw)?
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MachineApplicable` — delete `::` or `.` immediately preceding `<TypeArgs>`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-SYN-NO-TURBOFISH",
  "severity": "error",
  "pass": "P0.5",
  "title": "Turbofish `::<T>` / `.<T>` is removed",
  "message": "Gift v1.0 supports direct generic calls `parse<OrderId>(raw)` without turbofish.",
  "primary_span": { "file": "src/parse.gift", "start_byte": 14, "end_byte": 16, "line": 1, "col": 15, "label": "remove `::`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/parse.gift", "start_byte": 14, "end_byte": 16, "replacement": "" }
  ],
  "counterexample": null,
  "help": "Write `parse<OrderId>(raw)` directly.",
  "docs_url": "https://gift-lang.org/errors/E-SYN-NO-TURBOFISH"
}
```

### `E-SYN-NO-PIPE-CLOSURE`
- **Code ID**: `E-SYN-NO-PIPE-CLOSURE`
- **Compiler Pass**: `P0.5` (`gift-syntax` Parser)
- **Trigger Rule**: Parser encounters `|x| expr` or `|| expr` closure syntax in expression position. Gift v1.0 exclusively uses Pratt arrow lambdas (`x => expr`, `(a, b) => expr`, `() => expr`).
- **Minimal Failing Snippet**:
```gift
let doubled = xs |> map(|x| x * 2)
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MachineApplicable` — rewrite `|x| body` -> `x => body`, `|a, b| body` -> `(a, b) => body`, `|| body` -> `() => body`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-SYN-NO-PIPE-CLOSURE",
  "severity": "error",
  "pass": "P0.5",
  "title": "Pipe closure `|x|` syntax is banned",
  "message": "Use Pratt arrow lambda syntax `x => x * 2` instead of `|x| x * 2`.",
  "primary_span": { "file": "src/math.gift", "start_byte": 24, "end_byte": 27, "line": 1, "col": 25, "label": "replace `|x|` with `x =>`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/math.gift", "start_byte": 24, "end_byte": 27, "replacement": "x =>" }
  ],
  "counterexample": null,
  "help": "Gift v1.0 uses `x => expr`, `(a, b) => expr`, and `() => expr` for lambdas.",
  "docs_url": "https://gift-lang.org/errors/E-SYN-NO-PIPE-CLOSURE"
}
```

### `E-SYN-DELETED-KEYWORD`
- **Code ID**: `E-SYN-DELETED-KEYWORD`
- **Compiler Pass**: `P0.5` (`gift-syntax` Parser)
- **Trigger Rule**: Encountering a deleted pre-v1.0 syntax keyword in keyword position: `loop`, `do`, `pub`, `mut`, `where`, `module`, `on_err`, `async`, or `await` (outside the exact 30 global reserved words).
- **Minimal Failing Snippet**:
```gift
pub fn tick() {
  let mut i = 0
  loop { i = i + 1; if i == 10 { break } }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MachineApplicable` — rewrite `pub` -> `export`, `let mut` -> `var`, `loop {` -> `while true {`, `do {` -> `{`, and delete `async`/`await` (zero-coloring concurrency).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-SYN-DELETED-KEYWORD",
  "severity": "error",
  "pass": "P0.5",
  "title": "Use of deleted keyword `loop`",
  "message": "`loop` was deleted in Gift v1.0; use `while true { ... }` (false-edge pruned with `Never` divergence).",
  "primary_span": { "file": "src/tick.gift", "start_byte": 34, "end_byte": 38, "line": 3, "col": 3, "label": "replace `loop` with `while true`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/tick.gift", "start_byte": 34, "end_byte": 38, "replacement": "while true" }
  ],
  "counterexample": null,
  "help": "Replace `loop` with `while true`, `let mut` with `var`, and `pub` with `export`.",
  "docs_url": "https://gift-lang.org/errors/E-SYN-DELETED-KEYWORD"
}
```

### `E-SYN-POST-ARROW-WITH`
- **Code ID**: `E-SYN-POST-ARROW-WITH`
- **Compiler Pass**: `P0.5` (`gift-syntax` Parser)
- **Trigger Rule**: Placing a `with EffectRow` clause *after* `-> ReturnType` in a `fn` or `effect` signature instead of canonical pre-arrow position `fn f(...) with Eff -> T ! E`.
- **Minimal Failing Snippet**:
```gift
fn charge(amt: Int) -> TxId ! PayErr with Payments {
  Payments.charge(amt)
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MachineApplicable` — relocate `with EffectRow` immediately before `-> ReturnType`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-SYN-POST-ARROW-WITH",
  "severity": "error",
  "pass": "P0.5",
  "title": "`with` clause must precede `->` return type",
  "message": "Move `with Payments` before `-> TxId ! PayErr` to match canonical pre-arrow syntax.",
  "primary_span": { "file": "src/pay.gift", "start_byte": 37, "end_byte": 50, "line": 1, "col": 38, "label": "move `with Payments` before `->`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    { "file": "src/pay.gift", "start_byte": 20, "end_byte": 50, "replacement": "with Payments -> TxId ! PayErr" }
  ],
  "counterexample": null,
  "help": "Place `with <EffectRow>` between `)` and `->` in `fn` declarations.",
  "docs_url": "https://gift-lang.org/errors/E-SYN-POST-ARROW-WITH"
}
```

---

## Namespace 3: `E-TYP-*` — Type System, Coherence & Polymorphism (`P1.0` / `P1.5`)

### `E-TYP-POLY-RECURSION`
- **Code ID**: `E-TYP-POLY-RECURSION`
- **Compiler Pass**: `P1.5` (`gift-check/src/poly_rec.rs`)
- **Trigger Rule**: Within a cyclic Tarjan SCC $C$ of the generic call graph $G_{\text{mono}}$, the Parameter Flow Graph $G_{\text{param}}(C)$ contains a strictly positive weight cycle ($\alpha_i \xrightarrow{+1} F(\dots\alpha_i\dots)$) or a non-identity const-generic cyclic edge ($N \to N+1$ or $N \to N-1$), proving non-terminating monomorphization.
- **Minimal Failing Snippet**:
```gift
fn explode<T>(n: Int, x: T) -> Int {
  if n <= 0 { 0 } else { explode<(T, T)>(n - 1, (x, x)) }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — break polymorphic recursion by boxing into a nominal recursive `type` (Zone B/C) or passing an erased slice/bounded container (Zone A).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-POLY-RECURSION",
  "severity": "error",
  "pass": "P1.5",
  "title": "Non-terminating polymorphic recursion detected",
  "message": "Recursive call `explode<(T, T)>` grows type parameter `T` across a cycle in `G_param`, preventing finite monomorphization.",
  "primary_span": { "file": "src/tree.gift", "start_byte": 62, "end_byte": 92, "line": 2, "col": 26, "label": "type parameter `T` grows to `(T, T)`" },
  "secondary_spans": [
    { "file": "src/tree.gift", "start_byte": 11, "end_byte": 12, "line": 1, "col": 12, "label": "type parameter `T` declared here" }
  ],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Represent recursive structure with a nominal `type` or pass an erased slice rather than growing generic type arguments recursively.",
  "docs_url": "https://gift-lang.org/errors/E-TYP-POLY-RECURSION"
}
```

### `E-TYP-ORPHAN`
- **Code ID**: `E-TYP-ORPHAN` *(supersedes legacy `E-COH-ORPHAN`)*
- **Compiler Pass**: `P1.5` (`gift-check/src/coherence.rs`)
- **Trigger Rule**: A `coherent handle E<T1..Tn>` in package $P$ fails the per-`PkgId` Ordered Covered-Type Orphan Rule: $\text{owner}(E) \neq P$ AND there is no index $k \in \{1..n\}$ such that $\text{is\_local}(P, T_k)$ with zero uncovered type parameters in $T_1..T_{k-1}$ (after expanding type aliases; `Option`/`Vec`/`Result` are non-fundamental).
- **Minimal Failing Snippet**:
```gift
use std.codec.Codec
use ext_pkg.ExternalId

coherent handle for Codec<ExternalId> {
  fn encode(v: ExternalId) -> Bytes { v.raw() }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — wrap `ExternalId` in a local newtype (`type LocalId = ExternalId`) or move the `coherent handle` into the package owning `Codec` or `ExternalId`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-ORPHAN",
  "severity": "error",
  "pass": "P1.5",
  "title": "Coherent handle violates orphan rule",
  "message": "Neither effect `std.codec.Codec` nor type `ext_pkg.ExternalId` is owned by the current package.",
  "primary_span": { "file": "src/codec.gift", "start_byte": 44, "end_byte": 81, "line": 4, "col": 1, "label": "orphan `coherent handle`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Define a local nominal wrapper type (e.g., `type LocalId = { inner: ExternalId }`) and implement `Codec<LocalId>` on it.",
  "docs_url": "https://gift-lang.org/errors/E-TYP-ORPHAN"
}
```

### `E-TYP-OVERLAP`
- **Code ID**: `E-TYP-OVERLAP` *(supersedes legacy `E-COH-OVERLAP`)*
- **Compiler Pass**: `P1.5` (`gift-check/src/coherence.rs`)
- **Trigger Rule**: Two `coherent handle` entries (manual or Value-First derived) for the same effect $E$ unify under open-world first-order Robinson unification on their normalized type arguments $(T_1..T_n)$ (ignoring effect/trait bounds).
- **Minimal Failing Snippet**:
```gift
type MyErr = | Timeout | Denied
coherent handle<T> for Into<T, MyErr> {
  fn into(v: T) -> MyErr { .Denied }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — replace the blanket implementation with concrete source error types (`coherent handle for Into<DepErr, MyErr>`) or use `| ..SubErr` sum inclusion / `catch`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-OVERLAP",
  "severity": "error",
  "pass": "P1.5",
  "title": "Overlapping `coherent handle` implementations",
  "message": "`Into<T, MyErr>` overlaps with reflexive blanket `Into<T, T>` in `std.prim` when `T = MyErr`.",
  "primary_span": { "file": "src/err.gift", "start_byte": 32, "end_byte": 69, "line": 2, "col": 1, "label": "conflicting blanket `coherent handle`" },
  "secondary_spans": [
    { "file": "std/prim.gift", "start_byte": 410, "end_byte": 448, "line": 18, "col": 1, "label": "conflicts with `std.prim` reflexive `Into<T, T>`" }
  ],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Implement `Into<ConcreteErr, MyErr>` for concrete error types or use sum inclusion `type MyErr = | ..DepErr | Denied`.",
  "docs_url": "https://gift-lang.org/errors/E-TYP-OVERLAP"
}
```

### `E-TYP-CURRENCY-MISMATCH`
- **Code ID**: `E-TYP-CURRENCY-MISMATCH`
- **Compiler Pass**: `P1.0` (`gift-check` Type Inference)
- **Trigger Rule**: Binary arithmetic (`+`, `-`, `+?`, `-?`) or ordering comparison (`<`, `<=`, `>`, `>=`, `==`) applied to `Money<C1>` and `Money<C2>` where phantom `Currency` types $C_1 \neq C_2$.
- **Minimal Failing Snippet**:
```gift
use std.money.{Money, Usd, Eur}
fn sum_mixed(a: Money<Usd>, b: Money<Eur>) -> Money<Usd> {
  a +? b
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — convert one operand explicitly through a typed FX rate (`fx.convert<Eur, Usd>(b)`) before arithmetic or comparison.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-CURRENCY-MISMATCH",
  "severity": "error",
  "pass": "P1.0",
  "title": "Incompatible `Money<Currency>` units",
  "message": "Cannot add `Money<Usd>` and `Money<Eur>` without an explicit currency conversion.",
  "primary_span": { "file": "src/fx.gift", "start_byte": 93, "end_byte": 99, "line": 3, "col": 3, "label": "expected `Money<Usd>`, found `Money<Eur>`" },
  "secondary_spans": [
    { "file": "src/fx.gift", "start_byte": 60, "end_byte": 73, "line": 2, "col": 29, "label": "`b` has type `Money<Eur>`" }
  ],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Convert `b` to `Money<Usd>` via an explicit `FxRate<Eur, Usd>` before adding.",
  "docs_url": "https://gift-lang.org/errors/E-TYP-CURRENCY-MISMATCH"
}
```

### `E-TYP-DRV-SUPER-MISMATCH`
- **Code ID**: `E-TYP-DRV-SUPER-MISMATCH` *(supersedes legacy `E-DRV-SUPER-MISMATCH`)*
- **Compiler Pass**: `P1.5` (`gift-check/src/derive.rs`)
- **Trigger Rule**: A nominal type defines a custom manual `coherent handle for Eq<T>` while relying on Value-First structural induction for `Ord<T>` or `Hash<T>`, violating the `Eq`/`Ord`/`Hash` consistency law ($a = b \implies \text{hash}(a) = \text{hash}(b)$).
- **Minimal Failing Snippet**:
```gift
type CaseInsensitive = { raw: Str<32> }
coherent handle for Eq<CaseInsensitive> {
  fn eq(a: CaseInsensitive, b: CaseInsensitive) -> Bool { a.raw.eq_ascii_ci(b.raw) }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — either declare `opaque type CaseInsensitive` and implement `Eq`, `Ord`, and `Hash` consistently together, or remove the manual `Eq` impl and normalize on construction.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-DRV-SUPER-MISMATCH",
  "severity": "error",
  "pass": "P1.5",
  "title": "Manual `Eq` conflicts with structural `Ord`/`Hash`",
  "message": "`CaseInsensitive` overrides `Eq` manually while retaining structural `Ord`/`Hash`, which may violate hash/order consistency.",
  "primary_span": { "file": "src/key.gift", "start_byte": 40, "end_byte": 79, "line": 2, "col": 1, "label": "manual `Eq` without `opaque type`" },
  "secondary_spans": [
    { "file": "src/key.gift", "start_byte": 0, "end_byte": 39, "line": 1, "col": 1, "label": "type derives structural `Ord`/`Hash` here" }
  ],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Mark `CaseInsensitive` as `opaque type` and provide matching manual `Eq`, `Ord`, and `Hash` handles.",
  "docs_url": "https://gift-lang.org/errors/E-TYP-DRV-SUPER-MISMATCH"
}
```

### `E-TYP-DERIVABLE-BLANKET`
- **Code ID**: `E-TYP-DERIVABLE-BLANKET` *(supersedes legacy `E-STD-DERIVABLE-BLANKET`)*
- **Compiler Pass**: `P1.5` (`gift-check/src/derive.rs`)
- **Trigger Rule**: A `std` crate (`PkgId(0)`) defines a blanket `coherent handle<T> for E<T>` for any derivable Value-First effect $E \in \{\text{Eq}, \text{Ord}, \text{Hash}, \text{Debug}, \text{Display}, \text{Codec}, \text{Default}, \text{Arbitrary}\}$, which would collide with user nominal structural induction.
- **Minimal Failing Snippet**:
```gift
// Inside std.codec (PkgId(0)):
coherent handle<T> for Display<T> {
  fn fmt(v: T) -> Text { "..." }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — restrict all `std` implementations of derivable effects to head-concrete nominal types owned by `PkgId(0)`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-DERIVABLE-BLANKET",
  "severity": "error",
  "pass": "P1.5",
  "title": "Blanket impl forbidden for derivable effect in `std`",
  "message": "Derivable effect `Display` cannot have a blanket `coherent handle<T>` in `std`; all `std` impls must be head-concrete.",
  "primary_span": { "file": "std/codec.gift", "start_byte": 31, "end_byte": 64, "line": 2, "col": 1, "label": "blanket impl on derivable effect" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Implement `Display` only for concrete `std` nominal types so Value-First induction remains overlap-free.",
  "docs_url": "https://gift-lang.org/errors/E-TYP-DERIVABLE-BLANKET"
}
```

### `E-TYP-EXHAUSTIVENESS`
- **Code ID**: `E-TYP-EXHAUSTIVENESS`
- **Compiler Pass**: `P1.0` (`gift-check` Maranget Pattern Matrix)
- **Trigger Rule**: Maranget usefulness analysis on a `match` expression produces at least one uncovered witness constructor/value (including `| ..` open enums matched without a wildcard `_` arm).
- **Minimal Failing Snippet**:
```gift
type Status = | Pending | Paid | Cancelled
fn label(s: Status) -> Str<16> {
  match s {
    .Pending => "pending"
    .Paid => "paid"
  }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `HasPlaceholders` — insert the exact missing witness arms (e.g., `.Cancelled => decide "handle Cancelled"`).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-EXHAUSTIVENESS",
  "severity": "error",
  "pass": "P1.0",
  "title": "Non-exhaustive `match` expression",
  "message": "Pattern `.Cancelled` is not covered by `match s`.",
  "primary_span": { "file": "src/status.gift", "start_byte": 78, "end_byte": 136, "line": 3, "col": 3, "label": "missing arm `.Cancelled`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "HasPlaceholders",
  "fix_edits": [
    { "file": "src/status.gift", "start_byte": 134, "end_byte": 134, "replacement": "\n    .Cancelled => decide \"handle Cancelled\"" }
  ],
  "counterexample": null,
  "help": "Add the missing `.Cancelled` arm (or a `_ => ...` fallback for open enums).",
  "docs_url": "https://gift-lang.org/errors/E-TYP-EXHAUSTIVENESS"
}
```

### `E-TYP-UNCHECKED-OVERFLOW`
- **Code ID**: `E-TYP-UNCHECKED-OVERFLOW`
- **Compiler Pass**: `P1.0` / `P6` (`gift-check` + `gift-verify` Zone A Totality)
- **Trigger Rule**: Integer arithmetic (`+`, `-`, `*`, `/`, `%`) in Zone A `core_m0` where the enclosing function has no error channel `! E` (or did not use checked-propagate `+?`/`-?`/`*?`/`/?`/`%?`), operands are not `Wrap<U>`/`Sat<U>`, and SMT cannot prove no overflow/division-by-zero occurs.
- **Minimal Failing Snippet**:
```gift
fn add_fee(price: I64, fee: I64) -> I64 {
  price + fee
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MaybeIncorrect` — switch to checked-propagate `price +? fee` with `-> I64 ! MathErr`, wrap operands in `Sat<I64>`/`Wrap<I64>`, or constrain inputs via `when` refinement.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-UNCHECKED-OVERFLOW",
  "severity": "error",
  "pass": "P1.0",
  "title": "Unproven integer overflow in Zone A",
  "message": "`price + fee` may overflow `I64` in Zone A `core_m0` without a checked operator or range precondition.",
  "primary_span": { "file": "src/fee.gift", "start_byte": 44, "end_byte": 55, "line": 2, "col": 3, "label": "potential `I64` overflow" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MaybeIncorrect",
  "fix_edits": [
    { "file": "src/fee.gift", "start_byte": 50, "end_byte": 51, "replacement": "+?" }
  ],
  "counterexample": null,
  "help": "Use `+?` with `! MathErr`, use `Sat<I64>`/`Wrap<I64>`, or add a `when` precondition bounding `price` and `fee`.",
  "docs_url": "https://gift-lang.org/errors/E-TYP-UNCHECKED-OVERFLOW"
}
```

---

## Namespace 4: `E-STATE-*` — Typestate Lifecycle Graphs (`P2.5`)

### `E-STATE-INVALID-CALL`
- **Code ID**: `E-STATE-INVALID-CALL`
- **Compiler Pass**: `P2.5` (`gift-check` Typestate Checker)
- **Trigger Rule**: Invoking an `on` transition declared `from S_req -> S_next` on a receiver whose static state-indexed type `Design<S_cur>` satisfies $S_{\text{cur}} \not\subseteq S_{\text{req}}$ (including existential `Design` / `Design<_>` without narrowing via `match` or `Design.load<S_req>(id)?`).
- **Minimal Failing Snippet**:
```gift
fn dispatch(order: Order<Draft>) -> TrackingId ! OrderErr {
  order.ship(.Fedex) // `on ship` requires `from Paid -> Shipped`
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — narrow the receiver's typestate via `match order.state`, load with the required state (`Order.load<Paid>(id)?`), or update the function signature to `order: Order<Paid>`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-STATE-INVALID-CALL",
  "severity": "error",
  "pass": "P2.5",
  "title": "Transition `ship` invalid for state `Draft`",
  "message": "`Order.ship` requires state `Paid`, but `order` has static typestate `Order<Draft>`.",
  "primary_span": { "file": "src/fulfill.gift", "start_byte": 62, "end_byte": 80, "line": 2, "col": 3, "label": "cannot call `ship` in state `Draft`" },
  "secondary_spans": [
    { "file": "src/order.gift", "start_byte": 412, "end_byte": 468, "line": 19, "col": 3, "label": "`ship` requires `from Paid -> Shipped`" }
  ],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Change parameter type to `Order<Paid>`, call `order.pay(...)` first, or narrow via `Order.load<Paid>(id)?`.",
  "docs_url": "https://gift-lang.org/errors/E-STATE-INVALID-CALL"
}
```

### `E-STATE-UNREACHABLE`
- **Code ID**: `E-STATE-UNREACHABLE`
- **Compiler Pass**: `P2.5` (`gift-check` $O(V+E)$ Lifecycle Graph Audit)
- **Trigger Rule**: In a `design`'s `states { ... }` graph $G = (V, E)$, BFS/DFS from the initial state(s) constructed by `init` does not visit state $v \in V$.
- **Minimal Failing Snippet**:
```gift
design Ticket(id: Str<32>) {
  states {
    Open -> Closed
    Escalated -> Closed
    Closed {}
  }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — add a legal incoming edge to the unreachable state (e.g., `Open -> Escalated | Closed`) and its implementing `on` handler, or remove the dead state node.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-STATE-UNREACHABLE",
  "severity": "error",
  "pass": "P2.5",
  "title": "Unreachable typestate `Escalated`",
  "message": "State `Escalated` in `design Ticket` has no path from initial state `Open`.",
  "primary_span": { "file": "src/ticket.gift", "start_byte": 63, "end_byte": 72, "line": 4, "col": 5, "label": "unreachable from `Open`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Add an incoming transition to `Escalated` in `states { ... }` or delete the unused state.",
  "docs_url": "https://gift-lang.org/errors/E-STATE-UNREACHABLE"
}
```

### `E-STATE-DEAD-END`
- **Code ID**: `E-STATE-DEAD-END`
- **Compiler Pass**: `P2.5` (`gift-check` $O(V+E)$ Lifecycle Graph Audit)
- **Trigger Rule**: A state node $v \in V$ is not explicitly marked terminal (`State {}` with no `->`), yet has out-degree 0 in the realized `on` transition graph (either no outgoing edge declared or no `on` handler implements any declared outgoing edge).
- **Minimal Failing Snippet**:
```gift
design Payment(id: Str<32>) {
  states {
    Pending -> Settled
    Settled -> Reversed
    Reversed {}
  }
  on settle() from Pending -> Settled { state = .Settled {} }
  // Missing `on reverse()` leaving `Settled` as a dead end
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — implement an `on` transition leaving the state (`from Settled -> Reversed`) or explicitly declare the state terminal (`Settled {}`).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-STATE-DEAD-END",
  "severity": "error",
  "pass": "P2.5",
  "title": "Non-terminal state `Settled` is a dead end",
  "message": "State `Settled` declares outgoing edge `-> Reversed`, but no `on` transition leaves `Settled`.",
  "primary_span": { "file": "src/payment.gift", "start_byte": 68, "end_byte": 87, "line": 4, "col": 5, "label": "no `on` transition exits `Settled`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Implement an `on` handler with `from Settled -> Reversed` or mark `Settled {}` as terminal.",
  "docs_url": "https://gift-lang.org/errors/E-STATE-DEAD-END"
}
```

### `E-STATE-PAYLOAD-MISMATCH`
- **Code ID**: `E-STATE-PAYLOAD-MISMATCH`
- **Compiler Pass**: `P2.5` (`gift-check` Typestate Payload Checker)
- **Trigger Rule**: Inside an `on` transition `from S_1 | ... | S_k -> S_next`, either: (a) the assigned `state = .S_next { ... }` omits or mistypes a payload field declared on `S_next`, or (b) the body accesses a state payload field `state.f` that is not in the non-optional field intersection $\bigcap_{i=1}^k \text{fields}(S_i)$.
- **Minimal Failing Snippet**:
```gift
on refund() from Paid | Shipped -> Refunded {
  let track = state.tracking_id // Only exists on `Shipped`, not `Paid`
  state = .Refunded {}
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — match on `state` (`match state { .Shipped { tracking_id, .. } => ... .Paid { .. } => ... }`) to access state-specific fields, or supply all required payload fields in `state = .Next { ... }`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-STATE-PAYLOAD-MISMATCH",
  "severity": "error",
  "pass": "P2.5",
  "title": "State field `tracking_id` not in intersection of `Paid | Shipped`",
  "message": "Field `tracking_id` exists on `Shipped` but not on `Paid`; multi-source transitions only project the shared field intersection.",
  "primary_span": { "file": "src/order.gift", "start_byte": 60, "end_byte": 77, "line": 2, "col": 15, "label": "`tracking_id` absent in state `Paid`" },
  "secondary_spans": [
    { "file": "src/order.gift", "start_byte": 12, "end_byte": 31, "line": 1, "col": 13, "label": "multi-source state set `Paid | Shipped`" }
  ],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Use `match state` to handle `Paid` and `Shipped` separately, or restrict the transition to `from Shipped -> Refunded`.",
  "docs_url": "https://gift-lang.org/errors/E-STATE-PAYLOAD-MISMATCH"
}
```

---

## Namespace 5: `E-EFF-*` — Algebraic Effects, Capabilities & Multi-Tenant Brands (`P2.0` / `P3.0`)

### `E-EFF-SHADOWED-TENANT`
- **Code ID**: `E-EFF-SHADOWED-TENANT`
- **Compiler Pass**: `P2.0` (`gift-check` Effect & Capability Checker)
- **Trigger Rule**: Installing a `Tenant` effect handler via `with ... { ... }` while `Tenant` is already present in the ambient effect environment $\Delta$ (`Tenant ∈ Δ`), which would silently rebind tenant isolation mid-request.
- **Minimal Failing Snippet**:
```gift
fn handle_req(req: HttpReq, other: TenantId) with Tenant + Db -> Unit ! AppErr {
  with Tenant.for_id(other) {
    Db.delete_all()
  }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — remove the nested `Tenant` handler, or for legitimate cross-tenant admin workflows use the audited `with Tenant.impersonate(other, reason: "...")` seam requiring `Session<SystemAdmin>` (or `SystemCap<JobTag>.scope_tenant(id)` in background jobs).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-EFF-SHADOWED-TENANT",
  "severity": "error",
  "pass": "P2.0",
  "title": "Shadowing active `Tenant` capability is forbidden",
  "message": "A `Tenant` handler is already active in this scope; silent tenant rebinding violates multi-tenant isolation.",
  "primary_span": { "file": "src/api.gift", "start_byte": 83, "end_byte": 108, "line": 2, "col": 3, "label": "nested `Tenant` handler forbidden" },
  "secondary_spans": [
    { "file": "src/api.gift", "start_byte": 50, "end_byte": 56, "line": 1, "col": 51, "label": "ambient `Tenant` already in scope here" }
  ],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Use `with Tenant.impersonate(other, reason: \"...\")` under `Session<SystemAdmin>`, or run cross-tenant work in an unbranded `SystemCap` job.",
  "docs_url": "https://gift-lang.org/errors/E-EFF-SHADOWED-TENANT"
}
```

### `E-EFF-TENANT-BRAND-MISMATCH`
- **Code ID**: `E-EFF-TENANT-BRAND-MISMATCH`
- **Compiler Pass**: `P2.0` (`gift-check` Rank-2 Existential Brand Checker)
- **Trigger Rule**: A value parameterized by a rank-2 existential tenant brand `'t` (such as `TenantCap<'t>` or a tenant-scoped `Query<Row, 't>`) either (a) escapes its introducing `with Auth.authenticate(req)? { ... }` scope via return/storage, or (b) is unified with a distinct brand `'t2` from another tenant scope.
- **Minimal Failing Snippet**:
```gift
fn leak_cap(req: HttpReq) with Auth -> TenantCap<_> ! AuthErr {
  with Auth.authenticate(req)? {
    Tenant.cap()
  }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — keep all branded tenant operations inside the `with Auth.authenticate(req)?` block and return only unbranded domain DTOs or an explicit `DurableLease<Role, Tenant>` for persisted resume.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-EFF-TENANT-BRAND-MISMATCH",
  "severity": "error",
  "pass": "P2.0",
  "title": "Rank-2 tenant brand `'t` escapes scope",
  "message": "`TenantCap<'t>` cannot escape the `with Auth.authenticate(req)?` block that introduced existential brand `'t`.",
  "primary_span": { "file": "src/auth.gift", "start_byte": 102, "end_byte": 114, "line": 3, "col": 5, "label": "branded `TenantCap<'t>` escapes here" },
  "secondary_spans": [
    { "file": "src/auth.gift", "start_byte": 66, "end_byte": 96, "line": 2, "col": 3, "label": "brand `'t` introduced here" }
  ],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Perform tenant-scoped DB/cache work inside the `with` block rather than returning `TenantCap`.",
  "docs_url": "https://gift-lang.org/errors/E-EFF-TENANT-BRAND-MISMATCH"
}
```

### `E-EFF-ROLE-ESCALATION`
- **Code ID**: `E-EFF-ROLE-ESCALATION`
- **Compiler Pass**: `P2.0` (`gift-check` Covariant `Session<out Role>` Checker)
- **Trigger Rule**: Calling a function requiring `Session<TargetRole>` from a context holding `Session<ActualRole>` where $\text{ActualRole} \not\le \text{TargetRole}$ in the `RoleSpec` lattice (attempting privilege escalation instead of covariant attenuation).
- **Minimal Failing Snippet**:
```gift
fn delete_tenant(id: TenantId) with Session<Admin> + Db -> Unit ! AppErr { ... }
fn viewer_route(id: TenantId) with Session<Viewer> + Db -> Unit ! AppErr {
  delete_tenant(id)
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — require `Session<Admin>` on the caller (enforced at the boundary `Auth.authenticate` check) or guard with an explicit `AuthzProof<Admin, TenantId>` verification gate.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-EFF-ROLE-ESCALATION",
  "severity": "error",
  "pass": "P2.0",
  "title": "Session role escalation from `Viewer` to `Admin`",
  "message": "`delete_tenant` requires `Session<Admin>`, but caller only holds `Session<Viewer>`.",
  "primary_span": { "file": "src/routes.gift", "start_byte": 157, "end_byte": 174, "line": 3, "col": 3, "label": "requires `Session<Admin>`, found `Session<Viewer>`" },
  "secondary_spans": [
    { "file": "src/routes.gift", "start_byte": 36, "end_byte": 50, "line": 1, "col": 37, "label": "`Session<Admin>` required here" }
  ],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Elevate the route's required capability to `with Session<Admin>` so authentication enforces the role at ingress.",
  "docs_url": "https://gift-lang.org/errors/E-EFF-ROLE-ESCALATION"
}
```

### `E-EFF-CPS-IN-NONCPS`
- **Code ID**: `E-EFF-CPS-IN-NONCPS`
- **Compiler Pass**: `P2.0` (`gift-check` `!CPS` Barrier Checker)
- **Trigger Rule**: Invoking any suspending/resumable CPS operation (`Retry`, `timeout`, `PersistedCps` yield, HTTP call, or `sleep`) inside a `!CPS` non-resumable scope such as `with Db.tx(...) { ... }` (prevents holding open database locks across network/retry yields).
- **Minimal Failing Snippet**:
```gift
fn bad_tx(key: Str<64>) with Db + Retry + Http -> Unit ! AppErr {
  with Db.tx(idempotency: key) {
    Retry.run(max: 3, () => Http.post("https://pay.example/charge")?)
  }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — invert the nesting (`Retry` wrapping `Db.tx` is canonical), or write an atomic `E2.Outbox` intent inside `Db.tx` and dispatch HTTP outside the transaction.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-EFF-CPS-IN-NONCPS",
  "severity": "error",
  "pass": "P2.0",
  "title": "CPS operation `Retry` forbidden inside `!CPS` `Db.tx`",
  "message": "`Db.tx` enforces a `!CPS` barrier; suspending or retrying inside an open DB transaction is statically rejected.",
  "primary_span": { "file": "src/checkout.gift", "start_byte": 104, "end_byte": 169, "line": 3, "col": 5, "label": "CPS operation inside `!CPS` scope" },
  "secondary_spans": [
    { "file": "src/checkout.gift", "start_byte": 69, "end_byte": 98, "line": 2, "col": 3, "label": "`!CPS` barrier entered by `Db.tx` here" }
  ],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Wrap `Db.tx` inside `Retry.run(...)`, or emit an `E2.Outbox` record inside `Db.tx` for async HTTP dispatch.",
  "docs_url": "https://gift-lang.org/errors/E-EFF-CPS-IN-NONCPS"
}
```

### `E-EFF-UNHANDLED`
- **Code ID**: `E-EFF-UNHANDLED`
- **Compiler Pass**: `P2.0` (`gift-check` Remy Effect Row Unifier)
- **Trigger Rule**: An expression invokes effect atom $E$ that is neither present in the enclosing function's `with` row nor discharged by an enclosing `with Handler { ... }` block.
- **Minimal Failing Snippet**:
```gift
fn load_user(id: UserId) -> User ! DbErr {
  Db.get<User>(id)?
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MaybeIncorrect` — add `with Db` before `-> User ! DbErr` in the function signature, or install a handler via `with ... { ... }`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-EFF-UNHANDLED",
  "severity": "error",
  "pass": "P2.0",
  "title": "Unhandled effect `Db`",
  "message": "`Db.get` requires effect `Db`, which is not declared in `load_user`'s `with` clause or handled in scope.",
  "primary_span": { "file": "src/users.gift", "start_byte": 44, "end_byte": 61, "line": 2, "col": 3, "label": "requires unhandled effect `Db`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MaybeIncorrect",
  "fix_edits": [
    { "file": "src/users.gift", "start_byte": 25, "end_byte": 25, "replacement": "with Db " }
  ],
  "counterexample": null,
  "help": "Declare `with Db` before `->` on `load_user`, or handle `Db` locally with `with ... { ... }`.",
  "docs_url": "https://gift-lang.org/errors/E-EFF-UNHANDLED"
}
```

### `E-EFF-ZONE-A-VIOLATION`
- **Code ID**: `E-EFF-ZONE-A-VIOLATION`
- **Compiler Pass**: `P3.0` (`gift-check` 3-Zone Seam Auditor)
- **Trigger Rule**: A Zone A `core_m0` pure function or `design` transition invokes a Zone B/C effect (`Http`, `Fs`, `Rand`, `Env`, `extern "rust"`) or ambient wall-clock call that violates Zone A totality and determinism.
- **Minimal Failing Snippet**:
```gift
design Ledger(id: Str<32>) {
  var total: Int #1
  on credit(amt: Int) {
    Http.post("https://audit.example/log")
    total = total + amt
  }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — move external I/O to a Zone B/C orchestrator or emit a deterministic `E2.Outbox` command from the Zone A transition.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-EFF-ZONE-A-VIOLATION",
  "severity": "error",
  "pass": "P3.0",
  "title": "Zone C effect `Http` forbidden inside Zone A `design`",
  "message": "`Http.post` is a Zone C I/O effect and cannot execute inside pure Zone A `design Ledger`.",
  "primary_span": { "file": "src/ledger.gift", "start_byte": 77, "end_byte": 115, "line": 4, "col": 5, "label": "Zone C I/O forbidden in Zone A" },
  "secondary_spans": [
    { "file": "src/ledger.gift", "start_byte": 0, "end_byte": 26, "line": 1, "col": 1, "label": "Zone A `design Ledger` defined here" }
  ],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Emit an `E2.Outbox` event from `on credit` and perform the `Http.post` in a Zone B/C worker.",
  "docs_url": "https://gift-lang.org/errors/E-EFF-ZONE-A-VIOLATION"
}
```

### `E-EFF-CRON-UTC-RECURRENCE`
- **Code ID**: `E-EFF-CRON-UTC-RECURRENCE` *(supersedes legacy `E-CRON-UTC-RECURRENCE`)*
- **Compiler Pass**: `P3.0` (`gift-check` `std.cron` Domain Law Checker)
- **Trigger Rule**: Constructing a recurring `std.cron` schedule anchored directly to `WallTime` / UTC epoch arithmetic instead of `(CivilRecurrence, TzId, Disambiguation, OverlapPolicy, MisfirePolicy)`, preventing silent 1-hour DST drift bugs.
- **Minimal Failing Snippet**:
```gift
use std.cron.Cron
fn schedule_billing() with Cron -> Unit ! CronErr {
  Cron.every_utc(hour: 9, minute: 0, job: "daily_invoice")?
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MaybeIncorrect` — replace with `Cron.schedule(CivilRecurrence.daily(9, 0), tz: TzId.parse("America/New_York")?, disambiguation: .Compatible, overlap: .Skip, misfire: .FireOnce)`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-EFF-CRON-UTC-RECURRENCE",
  "severity": "error",
  "pass": "P3.0",
  "title": "UTC-anchored recurring cron schedule is banned",
  "message": "Recurring schedules cannot anchor to `WallTime`/UTC; specify an explicit `CivilRecurrence`, `TzId`, and DST `Disambiguation`.",
  "primary_span": { "file": "src/jobs.gift", "start_byte": 71, "end_byte": 127, "line": 3, "col": 3, "label": "UTC-anchored recurrence forbidden" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MaybeIncorrect",
  "fix_edits": [],
  "counterexample": null,
  "help": "Use `Cron.schedule(CivilRecurrence.daily(9, 0), tz: TzId.utc(), disambiguation: .Compatible, ...)` with an explicit IANA `TzId`.",
  "docs_url": "https://gift-lang.org/errors/E-EFF-CRON-UTC-RECURRENCE"
}
```

---

## Namespace 6: `E-MVS-*` / `E-MEM-*` — MVS-2A Ownership & Zone A Bounds (`P4`)

### `E-MVS-ALIAS-INDEX`
- **Code ID**: `E-MVS-ALIAS-INDEX`
- **Compiler Pass**: `P4` (`gift-memir` `PlaceTree` & `QF_LIA` Disjointness Checker)
- **Trigger Rule**: Passing two mutable indexed projections of the same collection (`f(var xs[i], var xs[j])`) where `P4`'s `QF_LIA` index solver cannot statically prove $i \neq j$ for safe zero-`unsafe` `split_at_mut` lowering.
- **Minimal Failing Snippet**:
```gift
fn swap_cells(var xs: BoundedVec<Int, 64>, i: UInt, j: UInt) {
  transfer(var xs[i], var xs[j])
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — guard the call with `if i != j { transfer(var xs[i], var xs[j]) }` (so `P4` proves $i \neq j$ and lowers cleanly to `split_at_mut`) or add a `when i != j` precondition.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-MVS-ALIAS-INDEX",
  "severity": "error",
  "pass": "P4",
  "title": "Potentially aliasing mutable indices `xs[i]` and `xs[j]`",
  "message": "Cannot prove `i != j` for concurrent mutable borrows `var xs[i]` and `var xs[j]`.",
  "primary_span": { "file": "src/swap.gift", "start_byte": 65, "end_byte": 95, "line": 2, "col": 3, "label": "`i` and `j` may be equal" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Guard with `if i != j { ... }` or add a `when i != j` constraint so `gift-memir` can lower via safe `split_at_mut`.",
  "docs_url": "https://gift-lang.org/errors/E-MVS-ALIAS-INDEX"
}
```

### `E-MVS-VAR-ESCAPE`
- **Code ID**: `E-MVS-VAR-ESCAPE`
- **Compiler Pass**: `P4` (`gift-memir` Escape Fixed-Point & `!Borrow` Across Yields)
- **Trigger Rule**: A mutable `var` binding (or a closure capturing a `var` binding mutably) escapes its lexical frame by being returned, stored in a heap/record field, or held live across a `PersistedCps` suspension point.
- **Minimal Failing Snippet**:
```gift
fn make_counter() -> fn() -> Int {
  var n = 0
  () => { n = n + 1; n }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — return an owned value/struct with explicit state transitions (`design` or value-returning `fn`), or re-acquire mutable state after a CPS yield point.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-MVS-VAR-ESCAPE",
  "severity": "error",
  "pass": "P4",
  "title": "Mutable `var` binding `n` escapes lexical scope",
  "message": "Closure returned from `make_counter` mutably captures local `var n`, violating MVS-2A lexical confinement.",
  "primary_span": { "file": "src/counter.gift", "start_byte": 49, "end_byte": 71, "line": 3, "col": 3, "label": "closure captures `var n` and escapes" },
  "secondary_spans": [
    { "file": "src/counter.gift", "start_byte": 37, "end_byte": 46, "line": 2, "col": 3, "label": "`var n` declared here" }
  ],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Model mutable state explicitly with a `design` or pass `var` state into a non-escaping function.",
  "docs_url": "https://gift-lang.org/errors/E-MVS-VAR-ESCAPE"
}
```

### `E-MVS-PARALLEL-VAR-RACE`
- **Code ID**: `E-MVS-PARALLEL-VAR-RACE`
- **Compiler Pass**: `P4` (`gift-memir` Invariant I1 Aliasing XOR Mutability)
- **Trigger Rule**: Two concurrent branches inside `parallel { ... }` or iterations of `parallel(limit: N) for ...` access the same `var` place where at least one branch mutates it.
- **Minimal Failing Snippet**:
```gift
fn race_sum(xs: Vec<Int>) -> Int {
  var acc = 0
  parallel {
    acc = acc + xs.len()
    acc = acc + 1
  }
  acc
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — return pure values from each `parallel` branch and combine them deterministically after the join (`let (a, b) = parallel { ... }`), or use a CALM lattice accumulator.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-MVS-PARALLEL-VAR-RACE",
  "severity": "error",
  "pass": "P4",
  "title": "Concurrent mutable access to `var acc` in `parallel`",
  "message": "Multiple branches of `parallel` mutate `var acc`, violating MVS-2A Aliasing XOR Mutability.",
  "primary_span": { "file": "src/par.gift", "start_byte": 90, "end_byte": 103, "line": 5, "col": 5, "label": "second mutable access to `acc`" },
  "secondary_spans": [
    { "file": "src/par.gift", "start_byte": 65, "end_byte": 85, "line": 4, "col": 5, "label": "first mutable access to `acc` here" }
  ],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Return independent results from `parallel { branch1, branch2 }` and combine them after the join.",
  "docs_url": "https://gift-lang.org/errors/E-MVS-PARALLEL-VAR-RACE"
}
```

### `E-MEM-LINEAR-SPLIT`
- **Code ID**: `E-MEM-LINEAR-SPLIT`
- **Compiler Pass**: `P4` (`gift-memir` Invariant I3 1-Shot Linear Lease Checker)
- **Trigger Rule**: A linear/1-shot resource (`OneShotLease<StepCap>` or `DurableLease<Role, Tenant>`) is consumed more than once, dropped without consumption on any CFG path, or consumed on only one arm of an `if`/`match` branch.
- **Minimal Failing Snippet**:
```gift
fn commit_maybe(flag: Bool, lease: OneShotLease<StepCap>) -> StepDecision {
  if flag {
    StepDecision.commit(lease)
  } else {
    StepDecision.park(0) // `lease` dropped unconsumed
  }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — consume the linear lease exactly once along every exit path (`StepDecision.park(lease, 0)`).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-MEM-LINEAR-SPLIT",
  "severity": "error",
  "pass": "P4",
  "title": "Linear `OneShotLease<StepCap>` not consumed on all paths",
  "message": "`lease` is consumed in the `then` branch but dropped unconsumed in the `else` branch.",
  "primary_span": { "file": "src/step.gift", "start_byte": 134, "end_byte": 154, "line": 5, "col": 5, "label": "`lease` unconsumed on this path" },
  "secondary_spans": [
    { "file": "src/step.gift", "start_byte": 92, "end_byte": 118, "line": 3, "col": 5, "label": "`lease` consumed here" }
  ],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Pass `lease` into `StepDecision.park(lease, 0)` or `StepDecision.reject(lease, err)` so every path consumes it exactly once.",
  "docs_url": "https://gift-lang.org/errors/E-MEM-LINEAR-SPLIT"
}
```

### `E-MEM-ZONE-A-HEAP`
- **Code ID**: `E-MEM-ZONE-A-HEAP`
- **Compiler Pass**: `P4` (`gift-memir` Zone A `no_alloc` Enforcer)
- **Trigger Rule**: A Zone A `core_m0` type, `design` field, or `step` body constructs or stores an unbounded heap-allocated container (`Vec<T>`, `Map<K, V>`, `Set<T>`, `Text`, `Bytes`, `Box<T>`).
- **Minimal Failing Snippet**:
```gift
design Cart(id: Str<32>) {
  var items: Vec<Str<32>> #1
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MaybeIncorrect` — replace unbounded types with fixed-capacity Zone A equivalents (`BoundedVec<Str<32>, 64>`, `BoundedMap<K, V, N>`, `Str<N>`, `BoundedBytes<N>`).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-MEM-ZONE-A-HEAP",
  "severity": "error",
  "pass": "P4",
  "title": "Heap-allocated `Vec<T>` forbidden in Zone A `core_m0`",
  "message": "`design Cart` compiles to `#![no_std]` zero-alloc `core_m0`; replace `Vec<Str<32>>` with `BoundedVec<Str<32>, N>`.",
  "primary_span": { "file": "src/cart.gift", "start_byte": 40, "end_byte": 52, "line": 2, "col": 14, "label": "unbounded heap type in Zone A" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "MaybeIncorrect",
  "fix_edits": [
    { "file": "src/cart.gift", "start_byte": 40, "end_byte": 52, "replacement": "BoundedVec<Str<32>, 64>" }
  ],
  "counterexample": null,
  "help": "Use `BoundedVec<T, N>`, `BoundedMap<K, V, N>`, `BoundedSet<T, N>`, `Str<N>`, or `BoundedBytes<N>` in Zone A.",
  "docs_url": "https://gift-lang.org/errors/E-MEM-ZONE-A-HEAP"
}
```

### `E-MEM-STACK-BOUND`
- **Code ID**: `E-MEM-STACK-BOUND`
- **Compiler Pass**: `P4` (`gift-memir` Static Stack Upper-Bound Verifier)
- **Trigger Rule**: Static call-graph stack frame upper bound of a Zone A `step` entrypoint exceeds `min(limits.core_m0.max_step_stack_bytes, target.thread_stack_bytes / 4)` (default 16 KiB).
- **Minimal Failing Snippet**:
```gift
design Heavy(id: Str<32>) {
  on process() {
    let scratch: [U8; 32768] = [0; 32768] // 32 KiB > 16 KiB limit
  }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — reduce local stack buffer size, store persistent buffers in `design` fields (allocated on host heap via double-buffered `&State` / `StepScratch`), or enable `step_mode = "in_place"` in `gift.toml [design.<Name>]`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-MEM-STACK-BOUND",
  "severity": "error",
  "pass": "P4",
  "title": "Zone A static stack bound exceeded (32896B > 16384B)",
  "message": "`Heavy.process` requires up to 32,896 bytes of stack, exceeding `limits.core_m0.max_step_stack_bytes` (16,384 bytes).",
  "primary_span": { "file": "src/heavy.gift", "start_byte": 50, "end_byte": 87, "line": 3, "col": 5, "label": "32,768B stack local exceeds budget" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Move large buffers into `design` state fields (host-heap double-buffered) or configure `step_mode = \"in_place\"` in `gift.toml`.",
  "docs_url": "https://gift-lang.org/errors/E-MEM-STACK-BOUND"
}
```

---

## Namespace 7: `E-REC-*` — Unified Recovery, Retry, Timeout & Saga Algebra (`P3.0`)

### `E-REC-RETRY-NON-IDEMPOTENT`
- **Code ID**: `E-REC-RETRY-NON-IDEMPOTENT`
- **Compiler Pass**: `P3.0` (`gift-check` Recovery & Idempotency Lattice Checker)
- **Trigger Rule**: Wrapping an operation whose inferred idempotency level is `OpaqueNonIdem` (or `OpaqueNonIdempotentE2`) inside `Retry.run(...)`, violating Recovery Law R3 (`Retry` requires body $\sqsubseteq \text{Reconcilable}$).
- **Minimal Failing Snippet**:
```gift
fn send_wire(req: WireReq) with SwiftWire + Retry -> WireId ! WireErr {
  // `SwiftWire.send` is classified `OpaqueNonIdempotentE2`
  Retry.run(max: 3, () => SwiftWire.send(req)?)
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — attach an idempotency key to upgrade the endpoint to `IdempotentE2`, add a reconciliation probe (`ReconcilableE2`), or remove `Retry` and handle `AMBIGUOUS_HALT` via human/reconciliation saga.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-REC-RETRY-NON-IDEMPOTENT",
  "severity": "error",
  "pass": "P3.0",
  "title": "Cannot wrap `OpaqueNonIdem` effect in `Retry`",
  "message": "`SwiftWire.send` has idempotency class `OpaqueNonIdem`; automatic retries risk duplicate external side effects.",
  "primary_span": { "file": "src/wire.gift", "start_byte": 133, "end_byte": 178, "line": 3, "col": 3, "label": "`Retry` forbidden over `OpaqueNonIdem`" },
  "secondary_spans": [
    { "file": "src/wire.gift", "start_byte": 157, "end_byte": 177, "line": 3, "col": 27, "label": "`SwiftWire.send` is `OpaqueNonIdem`" }
  ],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Supply an idempotency key (`IdempotentE2`), register a reconciliation probe (`ReconcilableE2`), or remove `Retry`.",
  "docs_url": "https://gift-lang.org/errors/E-REC-RETRY-NON-IDEMPOTENT"
}
```

### `E-REC-COMPENSATE-NON-IDEMPOTENT`
- **Code ID**: `E-REC-COMPENSATE-NON-IDEMPOTENT`
- **Compiler Pass**: `P3.0` (`gift-check` Saga Compensation Checker)
- **Trigger Rule**: A `let x = ... compensate { ... }` block invokes an effect with idempotency level `> Idempotent` (`Reconcilable` or `OpaqueNonIdem`). Because crash recovery may replay saga unwinding, compensators MUST be `<= Idempotent`.
- **Minimal Failing Snippet**:
```gift
fn book_trip(id: TripId) with Flights + Email -> Unit ! TripErr {
  let seat = Flights.reserve(id)? compensate {
    Email.send_raw_alert("cancelled") // `OpaqueNonIdem`
  }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — use an idempotent cancellation endpoint keyed by `seat.id` (`Flights.cancel(idempotency: seat.id)`) or emit an idempotent `E2.Outbox` notification.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-REC-COMPENSATE-NON-IDEMPOTENT",
  "severity": "error",
  "pass": "P3.0",
  "title": "`compensate` block invokes non-idempotent effect",
  "message": "`Email.send_raw_alert` is `OpaqueNonIdem`; `compensate` handlers must be `<= Idempotent` for safe crash-recovery replay.",
  "primary_span": { "file": "src/trip.gift", "start_byte": 116, "end_byte": 149, "line": 3, "col": 5, "label": "non-idempotent call inside `compensate`" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Replace with an idempotent operation keyed by the saga step ID (e.g., `E2.Outbox` with `idempotency: seat.id`).",
  "docs_url": "https://gift-lang.org/errors/E-REC-COMPENSATE-NON-IDEMPOTENT"
}
```

### `E-REC-COMPENSATE-EXCEEDS-BUDGET`
- **Code ID**: `E-REC-COMPENSATE-EXCEEDS-BUDGET`
- **Compiler Pass**: `P3.0` (`gift-check` Saga Frame Budget Checker)
- **Trigger Rule**: Registering a `compensate` block inside an unbounded `while` loop or exceeding `[limits.durable].max_compensate_frames` (default 256) statically.
- **Minimal Failing Snippet**:
```gift
fn bulk_reserve(items: Stream<ItemId>) with Inventory -> Unit ! InvErr {
  for item in items {
    let hold = Inventory.hold(item)? compensate { Inventory.release(hold) }
  }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — register a single batch compensation frame outside the stream loop, or bound the loop with a fixed-capacity batch `BoundedVec<ItemId, N>` where $N \le \text{max\_compensate\_frames}$.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-REC-COMPENSATE-EXCEEDS-BUDGET",
  "severity": "error",
  "pass": "P3.0",
  "title": "Unbounded `compensate` registration inside stream loop",
  "message": "Registering `compensate` per element of an unbounded `Stream` can exceed `limits.durable.max_compensate_frames` (256).",
  "primary_span": { "file": "src/inv.gift", "start_byte": 127, "end_byte": 166, "line": 3, "col": 38, "label": "unbounded `compensate` stack growth" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Chunk the stream into bounded batches or record a single batch-level `compensate` frame referencing a durable reservation manifest.",
  "docs_url": "https://gift-lang.org/errors/E-REC-COMPENSATE-EXCEEDS-BUDGET"
}
```

### `E-REC-CATCH-HALT`
- **Code ID**: `E-REC-CATCH-HALT`
- **Compiler Pass**: `P3.0` (`gift-check` 4-Way Outcome Lattice Checker)
- **Trigger Rule**: A `catch` clause attempts to match or suppress a `Halt(h)` fatal outcome (`AMBIGUOUS_HALT`, `QuarantineGuard`, or unrecoverable invariant halt). In the 4-way Outcome Lattice ($\text{Ok}(v) \sqsubseteq \text{Fail}(e) \sqsubseteq \text{Cancel}(tid, r) \sqsubseteq \text{Halt}(h)$), `Halt` dominates all joins and cannot be swallowed.
- **Minimal Failing Snippet**:
```gift
fn swallow_halt(op: fn() -> Unit ! Halt) -> Unit {
  op() catch _ => ()
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — only catch typed domain errors `Fail(e)` (`! DomainErr`); allow `Halt` to propagate to the Zone C `gift_host_firewall` / operator incident workflow.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-REC-CATCH-HALT",
  "severity": "error",
  "pass": "P3.0",
  "title": "Cannot intercept fatal `Halt` outcome in `catch`",
  "message": "`catch` can only recover typed `Fail(e)` errors; `Halt` outcomes dominate the outcome lattice and cannot be suppressed.",
  "primary_span": { "file": "src/recover.gift", "start_byte": 58, "end_byte": 71, "line": 2, "col": 8, "label": "`catch` cannot absorb `Halt`" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Catch typed `Fail(e)` errors only; let `Halt` propagate to `gift_host_firewall` and reconciliation ops.",
  "docs_url": "https://gift-lang.org/errors/E-REC-CATCH-HALT"
}
```

---

## Namespace 8: `E-VER-*` — Formal Verification, Evidence Lattice & Wall 2 (`P6` / `P8`)

### `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`
- **Code ID**: `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`
- **Compiler Pass**: `P6` (`gift-verify` Evidence Lattice Enforcer)
- **Trigger Rule**: A `spec` clause claiming strong deductive evidence (`by smt` or `by induction`) depends on an imported lemma, callee postcondition, or invariant backed only by weaker evidence (`by dst` or `by trust`) in the strict Evidence Lattice ($\text{Proven} > \text{Dst} > \text{Trust}$), unless explicitly downgraded or recorded as `VerifiedModulo` in Wall 2.
- **Minimal Failing Snippet**:
```gift
spec FeeSpec {
  must fee_rate(x) <= 500 by trust(reason: "legacy table", ticket: "PAY-41", expires: "2027-01-01")
  must net_amount(x) >= 0 by smt // imports `fee_rate` backed only by `trust`
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — upgrade the upstream assumption to `by smt` / `by induction`, or explicitly downgrade the dependent clause to `by dst` / `by trust` so Wall 2 never emits an unconditional `Proven` certificate.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-VER-ASSUMPTION-WEAKER-THAN-PROOF",
  "severity": "error",
  "pass": "P6",
  "title": "`by smt` proof depends on weaker `by trust` assumption",
  "message": "Clause `net_amount(x) >= 0` claims `by smt` (`Proven`), but depends on `fee_rate(x) <= 500` backed only by `by trust` (`Trust`).",
  "primary_span": { "file": "src/fee.gift", "start_byte": 117, "end_byte": 147, "line": 3, "col": 3, "label": "cannot prove `Proven` from `Trust`" },
  "secondary_spans": [
    { "file": "src/fee.gift", "start_byte": 17, "end_byte": 114, "line": 2, "col": 3, "label": "weaker `by trust` assumption here" }
  ],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Prove `fee_rate(x) <= 500` with `by smt`, or downgrade `net_amount(x) >= 0` to `by dst` / `by trust`.",
  "docs_url": "https://gift-lang.org/errors/E-VER-ASSUMPTION-WEAKER-THAN-PROOF"
}
```

### `E-VER-WALL2-REJECT`
- **Code ID**: `E-VER-WALL2-REJECT`
- **Compiler Pass**: `P8` (`gift-verifier` Wall 2 TCB, `{syn, sha2}` only)
- **Trigger Rule**: Independent Wall 2 verification of a `GFC1 v2` certificate or `core_m0` bundle fails any gate G1–G6: unknown/disallowed opcode (`0x00`, `0x0C..0x0F`, `0x1A..0xFE`, or `0xFF DevHole` under `--strict`/`--release`), invalid RUP/EqChain/Farkas(`I256`)/PolyCone/IntervalCert step, `vc_sha256` / `ast_fn_sha256` mismatch, forbidden `unsafe`/panicking syntax, or `prealloc > remaining / min_elem`.
- **Minimal Failing Snippet**:
```gift
// Triggered during `gift build --release` when an unfinished `decide` hole
// emits `0xFF DevHole` into `GFC1 v2`:
on settle() -> Unit ! PayErr {
  decide "finish settlement math"
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — resolve all `decide` holes before `--strict`/`--release`, re-run `gift verify --regenerate-certs` if `GFC1 v2` is stale, or file a compiler bug if `gift-verify` emitted an invalid proof step.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-VER-WALL2-REJECT",
  "severity": "error",
  "pass": "P8",
  "title": "Wall 2 rejected `GFC1 v2` bundle (`0xFF DevHole` in release)",
  "message": "`gift-verifier` rejected `Pay.settle`: opcode `0xFF DevHole` is forbidden under `--release` / `--strict`.",
  "primary_span": { "file": "src/pay.gift", "start_byte": 115, "end_byte": 146, "line": 4, "col": 3, "label": "unfinished `decide` hole emits `0xFF DevHole`" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Implement the `decide` hole and re-run `gift verify` so Wall 2 can independently check a complete `GFC1 v2` proof.",
  "docs_url": "https://gift-lang.org/errors/E-VER-WALL2-REJECT"
}
```

### `E-VER-TRUST-EXPIRED`
- **Code ID**: `E-VER-TRUST-EXPIRED`
- **Compiler Pass**: `P6` (`gift-verify` Time-Bombed Trust Auditor)
- **Trigger Rule**: A `by trust(reason: ..., ticket: ..., expires: "YYYY-MM-DD")` clause's ISO-8601 `expires` date is strictly earlier than the current build date in CI/release mode without an audited `gift build --emergency-hotfix --incident INC-...` override (which logs `TrustExpiredOverride` to `GFAUDIT1`).
- **Minimal Failing Snippet**:
```gift
spec Settlement {
  must balance >= 0
    by trust(reason: "non-linear FX rounding", ticket: "FIN-88", expires: "2026-10-01")
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — replace `by trust(...)` with `by smt` / `by induction` / `by dst`, or renew the ticket with an approved future `expires` date (or invoke `--emergency-hotfix --incident INC-...` during an active outage).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-VER-TRUST-EXPIRED",
  "severity": "error",
  "pass": "P6",
  "title": "`by trust` waiver expired on 2026-10-01",
  "message": "Trust waiver for `Settlement` (ticket `FIN-88`) expired on `2026-10-01` and blocks CI/release builds.",
  "primary_span": { "file": "src/settle.gift", "start_byte": 42, "end_byte": 125, "line": 3, "col": 5, "label": "expired on `2026-10-01`" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Discharge the obligation via `by smt`/`by dst`, or for an active production incident pass `--emergency-hotfix --incident INC-...`.",
  "docs_url": "https://gift-lang.org/errors/E-VER-TRUST-EXPIRED"
}
```

### `E-VER-SPEC-FALSIFIED`
- **Code ID**: `E-VER-SPEC-FALSIFIED`
- **Compiler Pass**: `P6` (`gift-verify` Tier 1–3 SMT + MARCO MUS)
- **Trigger Rule**: The SMT solver finds a concrete satisfying assignment to the negated verification condition ($\neg \text{VC}$) of a `must`, `forbid`, `conserves`, `unique`, or `eventually` clause, decoded via `MARCO` MUS into native Gift syntax.
- **Minimal Failing Snippet**:
```gift
design Account(id: Str<32>) {
  var balance: I64 #1
  on withdraw(amt: I64) { balance = balance - amt }
  spec NonNegative { must balance >= 0 by smt }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` (`spec_immutable: true`) — add the missing guard in the implementation (`when amt >= 0 && amt <= balance else fail .InsufficientFunds`) rather than weakening the `spec`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-VER-SPEC-FALSIFIED",
  "severity": "error",
  "pass": "P6",
  "title": "Specification `NonNegative` falsified by SMT counterexample",
  "message": "Transition `Account.withdraw` violates `must balance >= 0` when `old(balance) = 0` and `amt = 1`.",
  "primary_span": { "file": "src/account.gift", "start_byte": 54, "end_byte": 103, "line": 3, "col": 3, "label": "post-state `balance = -1` violates spec" },
  "secondary_spans": [
    { "file": "src/account.gift", "start_byte": 125, "end_byte": 148, "line": 4, "col": 22, "label": "falsified `spec` clause (immutable)" }
  ],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": {
    "bindings": { "old(balance)": "0", "amt": "1", "balance": "-1" },
    "repro_example": "example repro_withdraw { var a = Account.init(balance: 0); a.withdraw(1) }"
  },
  "help": "Guard `withdraw` with `when amt >= 0 && amt <= balance else fail .InsufficientFunds`.",
  "docs_url": "https://gift-lang.org/errors/E-VER-SPEC-FALSIFIED"
}
```

### `E-VER-TIMEOUT-UNRESCUED`
- **Code ID**: `E-VER-TIMEOUT-UNRESCUED`
- **Compiler Pass**: `P6` (`gift-verify` 30-Second SMT Rescue Pipeline)
- **Trigger Rule**: Tier 1–3 SMT verification returns `Unknown(Timeout)` within the configured solver budget (`-T:5` LSP / `--timeout` CLI) and no `by induction`, `by rank`, `by dst`, or time-bombed `by trust` fallback is specified.
- **Minimal Failing Snippet**:
```gift
spec CompoundInterest {
  must compound(p, r, n) >= p by smt // non-linear exponentiation exceeds SMT timeout
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` (`spec_immutable: true`) — run `gift verify --explain` (`<= 1.5s` branch split + 5-class cause classifier + 500ms DST boundary fuzzer), then supply `by induction(n)`, `by rank(...)`, `by dst(seeds: 10_000)`, or a time-bombed `by trust(...)`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-VER-TIMEOUT-UNRESCUED",
  "severity": "error",
  "pass": "P6",
  "title": "SMT solver timed out on `CompoundInterest`",
  "message": "Non-linear arithmetic in `compound(p, r, n) >= p` exceeded the 5s SMT budget with no rescue strategy.",
  "primary_span": { "file": "src/interest.gift", "start_byte": 26, "end_byte": 60, "line": 2, "col": 3, "label": "SMT timeout (class: NonLinearArith)" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Run `gift verify --explain` to inspect bottleneck branches, then add `by induction(n)` or `by dst(seeds: 10_000)`.",
  "docs_url": "https://gift-lang.org/errors/E-VER-TIMEOUT-UNRESCUED"
}
```

---

## Namespace 9: `E-WIRE-*` — Schema Evolution & Binary Wire Integrity (`P3.0` / `P7`)

### `E-WIRE-SCHEMA-DRIFT`
- **Code ID**: `E-WIRE-SCHEMA-DRIFT`
- **Compiler Pass**: `P3.0` / `P7` (`gift-check` + `GFI1 v2` `SCHEMA_WIRE_MANIFEST`)
- **Trigger Rule**: A persisted `design` or `type` changes wire layout incompatibly relative to `schema.lock` / `SchemaCompatHash([u8; 32])`: changing an existing field's wire type, removing a field without a tombstone, or renaming a field without preserving its local wire name (`as "old_name"`).
- **Minimal Failing Snippet**:
```gift
// Previously persisted in `schema.lock` as `cents: I64` (wire_name = "cents"):
design Invoice(id: Str<32>) in Db {
  amount_cents: I64 // Renamed without `as "cents"` -> breaks persisted rows
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` (or `MachineApplicable` when `schema.lock` identifies a single renamed field) — preserve the wire name via `amount_cents as "cents": I64`, or add an explicit Axiom A2 `SchemaLens` migration handle.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-WIRE-SCHEMA-DRIFT",
  "severity": "error",
  "pass": "P3.0",
  "title": "Breaking wire schema drift on `design Invoice`",
  "message": "Field `cents` in `schema.lock` is missing from `Invoice`; renaming without `as \"cents\"` breaks persisted DB rows.",
  "primary_span": { "file": "src/invoice.gift", "start_byte": 116, "end_byte": 133, "line": 3, "col": 3, "label": "wire name changed from `\"cents\"` to `\"amount_cents\"`" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Preserve wire identity with `amount_cents as \"cents\": I64`, or define an Axiom A2 `SchemaLens` migration.",
  "docs_url": "https://gift-lang.org/errors/E-WIRE-SCHEMA-DRIFT"
}
```

### `E-WIRE-TAG-COLLISION`
- **Code ID**: `E-WIRE-TAG-COLLISION`
- **Compiler Pass**: `P3.0` (`gift-check` Wire Tag Validator)
- **Trigger Rule**: Two fields in the same record/`design` or two variants in the same sum `type` resolve to the same explicit Tier-3 `#N` integer tag or the same Tier-2 `BLAKE3("GIFT:FIELD:V2\0" || wire_name)` wire identity.
- **Minimal Failing Snippet**:
```gift
type WireMsg = {
  sender: Str<32> #1
  receiver: Str<32> #1
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — assign a unique unused `#N` tag to the colliding field/variant (e.g., `#2`).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-WIRE-TAG-COLLISION",
  "severity": "error",
  "pass": "P3.0",
  "title": "Duplicate wire tag `#1` in `WireMsg`",
  "message": "Field `receiver` uses wire tag `#1`, which is already assigned to `sender`.",
  "primary_span": { "file": "src/msg.gift", "start_byte": 58, "end_byte": 60, "line": 3, "col": 21, "label": "duplicate tag `#1`" },
  "secondary_spans": [
    { "file": "src/msg.gift", "start_byte": 35, "end_byte": 37, "line": 2, "col": 19, "label": "`#1` first assigned here" }
  ],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Assign a fresh, unused wire tag such as `#2` to `receiver`.",
  "docs_url": "https://gift-lang.org/errors/E-WIRE-TAG-COLLISION"
}
```

### `E-WIRE-TOMBSTONE-REUSE`
- **Code ID**: `E-WIRE-TOMBSTONE-REUSE`
- **Compiler Pass**: `P3.0` (`gift-check` Wire Evolution Tombstone Guard)
- **Trigger Rule**: A field or variant declares a tag `#N` or `as "wire_name"` that falls within a tombstoned range (`_ #5..=6` or `_ as "legacy_col"`) declared in the type or recorded in `schema.lock`.
- **Minimal Failing Snippet**:
```gift
type Event = {
  id: Str<32> #1
  _ #2..=4
  payload: Bytes #3
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — allocate a strictly new tag outside all tombstoned ranges (e.g., `#5`).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-WIRE-TOMBSTONE-REUSE",
  "severity": "error",
  "pass": "P3.0",
  "title": "Wire tag `#3` reuses tombstoned range `#2..=4`",
  "message": "Field `payload` cannot use `#3` because `#2..=4` is permanently tombstoned in `Event`.",
  "primary_span": { "file": "src/event.gift", "start_byte": 58, "end_byte": 60, "line": 4, "col": 18, "label": "`#3` is tombstoned" },
  "secondary_spans": [
    { "file": "src/event.gift", "start_byte": 34, "end_byte": 42, "line": 3, "col": 3, "label": "tombstone range `#2..=4` declared here" }
  ],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Use the next fresh tag (`#5`) and never reuse retired wire tags.",
  "docs_url": "https://gift-lang.org/errors/E-WIRE-TOMBSTONE-REUSE"
}
```

---

## Namespace 10: `E-SEC-*` & `E-REFLECT-*` — Mode 3 IFC/TINI, Supply Chain & Comptime Reflection (`P3.0` / `P3.75`)

### `E-SEC-DEP-EFFECT-ESCALATION`
- **Code ID**: `E-SEC-DEP-EFFECT-ESCALATION`
- **Compiler Pass**: `P3.0` (`gift-check` Zero-RCE Supply-Chain Effect-Budget Sandbox)
- **Trigger Rule**: A third-party dependency in `gift.lock v2` declares or transitively invokes an effect capability (`Net`, `Fs`, `Env`, `Proc`, `extern`) that exceeds the maximum effect budget granted to that dependency in `gift.toml`.
- **Minimal Failing Snippet**:
```gift
// `gift.toml` grants `csv-parser = { effects = [] }` (pure only),
// but `csv-parser` v1.2.1 introduces `with Net`:
use csv_parser.parse_row
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` (`spec_immutable: true`) — audit the dependency upgrade for supply-chain compromise, pin the prior pure version in `gift.lock`, or explicitly approve the required effect in `gift.toml [dependencies.<pkg>.effects]`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-SEC-DEP-EFFECT-ESCALATION",
  "severity": "error",
  "pass": "P3.0",
  "title": "Dependency `csv-parser` escalated effect budget to `Net`",
  "message": "`csv-parser` is restricted to `effects = []` in `gift.toml`, but `csv_parser.parse_row` requests `Net`.",
  "primary_span": { "file": "src/import.gift", "start_byte": 0, "end_byte": 24, "line": 1, "col": 1, "label": "imports effect-escalating dependency" },
  "secondary_spans": [
    { "file": "gift.toml", "start_byte": 312, "end_byte": 350, "line": 14, "col": 1, "label": "`effects = []` budget declared here" }
  ],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Inspect the dependency diff for unauthorized I/O, or explicitly grant `Net` in `gift.toml` if intended.",
  "docs_url": "https://gift-lang.org/errors/E-SEC-DEP-EFFECT-ESCALATION"
}
```

### `E-SEC-SECRET-BRANCH`
- **Code ID**: `E-SEC-SECRET-BRANCH`
- **Compiler Pass**: `P3.0` (`gift-check` Mode 3 Constant-Time IFC Checker)
- **Trigger Rule**: Using a `Secret<T>` value (or any value derived from `Secret<T>`) as a branch condition (`if`, `match`, `while`), array/slice index, or variable-time division/modulo operand, creating a timing side-channel.
- **Minimal Failing Snippet**:
```gift
fn verify_mac(expected: Secret<[U8; 32]>, actual: [U8; 32]) -> Bool {
  if expected == actual { true } else { false }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` (`spec_immutable: true`) — use constant-time comparison and selection primitives (`CtChoice.ct_eq(expected, actual)` / `CtChoice.select(...)`).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-SEC-SECRET-BRANCH",
  "severity": "error",
  "pass": "P3.0",
  "title": "Secret-dependent control-flow branch forbidden",
  "message": "Branching on `Secret<[U8; 32]>` creates a timing side-channel; use constant-time `CtChoice` primitives.",
  "primary_span": { "file": "src/mac.gift", "start_byte": 75, "end_byte": 93, "line": 2, "col": 6, "label": "secret-dependent branch condition" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Use `expected.ct_eq(actual).declassify_bool()` for constant-time MAC verification.",
  "docs_url": "https://gift-lang.org/errors/E-SEC-SECRET-BRANCH"
}
```

### `E-IFC-SECRET-LEAK`
- **Code ID**: `E-IFC-SECRET-LEAK`
- **Compiler Pass**: `P3.0` / `P3.75` (`gift-check` Mode 3 TINI & `std.reflect` IFC Guard)
- **Trigger Rule**: Flowing a `Secret<T>` or `SealedPii<T, S, P>` value (directly, via string interpolation `"{secret}"`, via structural `Display`/`Debug`/`Codec`/`ObsSafe` telemetry, or via `P3.75` `std.reflect` serialization) into a public/low-security sink without explicit redaction or audited declassification.
- **Minimal Failing Snippet**:
```gift
fn log_token(tok: Secret<Str<64>>) with Observe -> Unit {
  Observe.info("token={tok}")
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` (`spec_immutable: true`) — omit the secret from logs/telemetry, log a redacted placeholder or keyed fingerprint, or invoke an audited `Declassify` seam where legally required.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-IFC-SECRET-LEAK",
  "severity": "error",
  "pass": "P3.0",
  "title": "`Secret<Str<64>>` flows into public `Observe` sink",
  "message": "`Secret<Str<64>>` does not implement `Display` or `ObsSafe`; interpolating `tok` leaks secret data into logs.",
  "primary_span": { "file": "src/auth.gift", "start_byte": 80, "end_byte": 85, "line": 2, "col": 23, "label": "secret value interpolated into public log" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Remove `{tok}` from the log message or log a non-reversible redacted identifier instead.",
  "docs_url": "https://gift-lang.org/errors/E-IFC-SECRET-LEAK"
}
```

### `E-SEC-UNTRUSTED-SINK`
- **Code ID**: `E-SEC-UNTRUSTED-SINK`
- **Compiler Pass**: `P3.0` (`gift-check` Mode 3 TaintGate & `StaleView` Redline Enforcer)
- **Trigger Rule**: Passing an `Untrusted<T>` ingress value (HTTP body, LLM `Untrusted<AgentProposal>`, raw user input) or a `StaleView<T>` value (cache/OLAP/search result under `pc_stale` redline) directly into a Zone A state transition, authorization decision, or SQL write without first validating through a `TaintGate` (`Verified<T>`).
- **Minimal Failing Snippet**:
```gift
fn apply_ai(proposal: Untrusted<TransferCmd>, var acct: Account<Active>) -> Unit ! AppErr {
  acct.transfer(proposal.amount)?
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` (`spec_immutable: true`) — validate and sanitize through a `TaintGate` (`let cmd: Verified<TransferCmd> = TransferGate.verify(proposal)?`) before passing to Zone A or SQL.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-SEC-UNTRUSTED-SINK",
  "severity": "error",
  "pass": "P3.0",
  "title": "`Untrusted<TransferCmd>` passed to Zone A transition",
  "message": "Interior field `proposal.amount` inherits `Untrusted` taint and cannot enter `Account.transfer` without a `TaintGate`.",
  "primary_span": { "file": "src/agent.gift", "start_byte": 108, "end_byte": 123, "line": 2, "col": 17, "label": "unvalidated `Untrusted` value" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Validate `proposal` through a `TaintGate` producing `Verified<TransferCmd>` before calling `acct.transfer`.",
  "docs_url": "https://gift-lang.org/errors/E-SEC-UNTRUSTED-SINK"
}
```

### `E-REFLECT-OPAQUE-TYPE`
- **Code ID**: `E-REFLECT-OPAQUE-TYPE`
- **Compiler Pass**: `P3.75` (`gift-vm` Role 4 Comptime Reflection Firewall)
- **Trigger Rule**: Calling `std.reflect.fields_of<T>()` or `std.reflect.variants_of<T>()` on a type declared `opaque type` from outside its defining module (enforces representation hiding and abstraction boundaries).
- **Minimal Failing Snippet**:
```gift
use std.reflect.fields_of
use payments.VaultKey // declared `export opaque type VaultKey = ...`

const let N = fields_of<VaultKey>().len()
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` (`spec_immutable: true`) — inspect only non-opaque structural types, or expose an explicit public constructor/accessor from `payments`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-REFLECT-OPAQUE-TYPE",
  "severity": "error",
  "pass": "P3.75",
  "title": "Cannot reflect on `opaque type VaultKey` across module boundary",
  "message": "`VaultKey` is declared `opaque` in `payments`; `std.reflect.fields_of` cannot inspect its private representation.",
  "primary_span": { "file": "src/inspect.gift", "start_byte": 112, "end_byte": 133, "line": 4, "col": 15, "label": "`VaultKey` is `opaque`" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Use the public API exported by `payments` instead of reflecting on `opaque type VaultKey`.",
  "docs_url": "https://gift-lang.org/errors/E-REFLECT-OPAQUE-TYPE"
}
```

### `E-REFLECT-RUNTIME-ESCAPE`
- **Code ID**: `E-REFLECT-RUNTIME-ESCAPE`
- **Compiler Pass**: `P3.75` (`gift-vm` Role 4 Zero-RTTI Erasure Guard)
- **Trigger Rule**: Invoking any `std.reflect` API outside a `const` context (`const fn` / `const let` / `const if` / `const for`), or letting a comptime-only `TypeInfo`, `FieldInfo`, or `VariantInfo` value survive past `P3.75` into runtime code.
- **Minimal Failing Snippet**:
```gift
use std.reflect.type_info
fn debug_name<T>() -> TypeInfo {
  type_info<T>() // `TypeInfo` cannot exist at runtime (zero RTTI)
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — evaluate `type_info<T>()` inside a `const fn` and project it to a plain runtime value (`const let NAME: Str<64> = type_info<T>().name`).
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-REFLECT-RUNTIME-ESCAPE",
  "severity": "error",
  "pass": "P3.75",
  "title": "Comptime `TypeInfo` escapes into runtime code",
  "message": "`std.reflect.type_info` is strictly comptime (`P3.75`) and cannot be returned or stored at runtime (zero RTTI).",
  "primary_span": { "file": "src/meta.gift", "start_byte": 61, "end_byte": 75, "line": 3, "col": 3, "label": "`TypeInfo` cannot escape `const` evaluation" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Extract a plain value inside `const fn` or `const let` (e.g., `const let name = type_info<T>().name`).",
  "docs_url": "https://gift-lang.org/errors/E-REFLECT-RUNTIME-ESCAPE"
}
```

### `E-REFLECT-CONST-FUEL-EXCEEDED`
- **Code ID**: `E-REFLECT-CONST-FUEL-EXCEEDED`
- **Compiler Pass**: `P3.75` (`gift-vm` Role 4 Air-Gapped Comptime Evaluator)
- **Trigger Rule**: Comptime `const fn` / `const for` evaluation in `gift-vm` Role 4 exhausts `[limits.vm].plugin_fuel_budget` (default `10_000_000`) or `max_arena_bytes` (default `64 MiB`), or attempts to invoke any effect outside pure `with []`.
- **Minimal Failing Snippet**:
```gift
const fn spin(n: Int) -> Int {
  var i = 0
  while true { i = i + 1 }
  i
}
const let X = spin(1)
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — ensure termination of `const fn` loops, reduce comptime table size, or move heavy computation out of `const` into build-time/runtime initialization.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "E-REFLECT-CONST-FUEL-EXCEEDED",
  "severity": "error",
  "pass": "P3.75",
  "title": "Comptime `const` evaluation exceeded fuel budget",
  "message": "Evaluating `spin(1)` in `gift-vm` Role 4 exhausted `limits.vm.plugin_fuel_budget` (10,000,000 fuel).",
  "primary_span": { "file": "src/const.gift", "start_byte": 81, "end_byte": 88, "line": 6, "col": 15, "label": "fuel budget exhausted here" },
  "secondary_spans": [
    { "file": "src/const.gift", "start_byte": 45, "end_byte": 69, "line": 3, "col": 3, "label": "non-terminating loop in `const fn spin`" }
  ],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Bound the loop in `const fn spin` so it terminates within `limits.vm.plugin_fuel_budget`.",
  "docs_url": "https://gift-lang.org/errors/E-REFLECT-CONST-FUEL-EXCEEDED"
}
```

---

## Namespace 11: `W-*` — First-Class Actionable Warnings (`P3`–`P6`)

### `W-MEM-COW-QUADRATIC`
- **Code ID**: `W-MEM-COW-QUADRATIC` *(supersedes legacy `W-MEM-001`)*
- **Compiler Pass**: `P4` (`gift-memir` Loop CoW Hoisting Analyzer)
- **Trigger Rule**: A Zone B `CowArc`-backed collection (`Vec`, `Map`, `Set`) is mutated inside a `for`/`while` loop while another live reference aliases the same `CowArc`, triggering $O(N)$ deep cloning per iteration ($O(N^2)$ total).
- **Minimal Failing Snippet**:
```gift
fn append_all(orig: Vec<Int>, extra: Vec<Int>) -> (Vec<Int>, Vec<Int>) {
  var copy = orig
  for x in extra {
    copy.push(x) // `orig` is still live -> CoW clone risk if unhoisted
  }
  (orig, copy)
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `MaybeIncorrect` — detach/clone once before the loop (`var copy = orig.clone_unique()`) or consume `orig` if no longer needed after the loop.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "W-MEM-COW-QUADRATIC",
  "severity": "warning",
  "pass": "P4",
  "title": "Potential O(N^2) `CowArc` copy-on-write cloning in loop",
  "message": "`copy` shares backing storage with `orig` while being mutated inside `for x in extra`.",
  "primary_span": { "file": "src/batch.gift", "start_byte": 114, "end_byte": 126, "line": 4, "col": 5, "label": "mutates shared `CowArc` inside loop" },
  "secondary_spans": [
    { "file": "src/batch.gift", "start_byte": 135, "end_byte": 139, "line": 6, "col": 4, "label": "`orig` remains live here" }
  ],
  "spec_immutable": false,
  "applicability": "MaybeIncorrect",
  "fix_edits": [
    { "file": "src/batch.gift", "start_byte": 86, "end_byte": 90, "replacement": "orig.clone_unique()" }
  ],
  "counterexample": null,
  "help": "Call `orig.clone_unique()` once before the loop to detach `copy` in O(N) total time.",
  "docs_url": "https://gift-lang.org/warnings/W-MEM-COW-QUADRATIC"
}
```

### `W-IDEMP-MISSING`
- **Code ID**: `W-IDEMP-MISSING`
- **Compiler Pass**: `P3.0` (`gift-check` Production Ops Idempotency Auditor)
- **Trigger Rule**: Entering `with Db.tx { ... }` inside a durable workflow, `on` handler exposed to external HTTP/gRPC/EventInbox ingress, or `Retry`-wrapped block without specifying `idempotency: key` (backed by the `gift_idempotency` table).
- **Minimal Failing Snippet**:
```gift
on charge(amt: Money<Usd>) -> TxId ! PayErr with Db {
  with Db.tx {
    // Missing `idempotency: key` for retry-safe settlement
    Db.insert_charge(amt)?
  }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `HasPlaceholders` — add `idempotency: cmd.key` to `with Db.tx(idempotency: ...)`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "W-IDEMP-MISSING",
  "severity": "warning",
  "pass": "P3.0",
  "title": "`Db.tx` omits `idempotency:` key in external handler",
  "message": "Transaction inside `on charge` lacks an explicit `idempotency:` key; retried client requests may execute twice.",
  "primary_span": { "file": "src/pay.gift", "start_byte": 56, "end_byte": 66, "line": 2, "col": 3, "label": "add `(idempotency: key)`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "HasPlaceholders",
  "fix_edits": [
    { "file": "src/pay.gift", "start_byte": 66, "end_byte": 66, "replacement": "(idempotency: key)" }
  ],
  "counterexample": null,
  "help": "Pass a caller-supplied idempotency key (`with Db.tx(idempotency: key)`) backed by `gift_idempotency`.",
  "docs_url": "https://gift-lang.org/warnings/W-IDEMP-MISSING"
}
```

### `W-SPEC-TRUST-EXPIRING-SOON`
- **Code ID**: `W-SPEC-TRUST-EXPIRING-SOON`
- **Compiler Pass**: `P6` (`gift-verify` Time-Bombed Trust Auditor)
- **Trigger Rule**: A `by trust(reason, ticket, expires)` clause's ISO-8601 `expires` date is within 14 calendar days of the current build date ($0 \le \text{expires} - \text{today} \le 14\text{ days}$).
- **Minimal Failing Snippet**:
```gift
spec Settlement {
  must fee <= total
    by trust(reason: "awaiting lemma", ticket: "PAY-102", expires: "2026-12-01")
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — discharge the clause via `by smt` / `by induction` / `by dst` before `expires` turns into a hard `E-VER-TRUST-EXPIRED` CI failure.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "W-SPEC-TRUST-EXPIRING-SOON",
  "severity": "warning",
  "pass": "P6",
  "title": "`by trust` waiver expires in 7 days (2026-12-01)",
  "message": "Trust waiver for `Settlement` (ticket `PAY-102`) expires on `2026-12-01`; builds will fail with `E-VER-TRUST-EXPIRED` after that date.",
  "primary_span": { "file": "src/settle.gift", "start_byte": 42, "end_byte": 118, "line": 3, "col": 5, "label": "expires in 7 days" },
  "secondary_spans": [],
  "spec_immutable": true,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Replace `by trust(...)` with a verified `by smt` or `by dst` proof before `2026-12-01`.",
  "docs_url": "https://gift-lang.org/warnings/W-SPEC-TRUST-EXPIRING-SOON"
}
```

### `W-MEM-STEP-STACK-HIGH`
- **Code ID**: `W-MEM-STEP-STACK-HIGH`
- **Compiler Pass**: `P4` (`gift-memir` Static Stack Analyzer)
- **Trigger Rule**: Static Zone A `step` stack upper bound exceeds `limits.core_m0.warn_step_stack_ratio * max_step_stack_bytes` (default `0.75 * 16_384 = 12_288` bytes) while remaining below the hard `E-MEM-STACK-BOUND` ceiling.
- **Minimal Failing Snippet**:
```gift
design Matcher(id: Str<32>) {
  on match_order() {
    let tmp: [U8; 13312] = [0; 13312] // 81% of 16 KiB limit
  }
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — shrink stack temporaries or hoist large scratch arrays into `design` state fields / `step_mode = "in_place"`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "W-MEM-STEP-STACK-HIGH",
  "severity": "warning",
  "pass": "P4",
  "title": "Zone A stack usage at 81% of limit (13376B / 16384B)",
  "message": "`Matcher.match_order` uses 13,376 bytes of stack, exceeding the 75% warning threshold (12,288 bytes).",
  "primary_span": { "file": "src/matcher.gift", "start_byte": 56, "end_byte": 89, "line": 3, "col": 5, "label": "13,312B local buffer" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Reduce local array size or move scratch buffers into `design` state to stay well below `E-MEM-STACK-BOUND`.",
  "docs_url": "https://gift-lang.org/warnings/W-MEM-STEP-STACK-HIGH"
}
```

### `W-EFF-CPS-FRAME-LARGE`
- **Code ID**: `W-EFF-CPS-FRAME-LARGE`
- **Compiler Pass**: `P4` (`gift-memir` `PersistedCps<S>` Frame Sizer)
- **Trigger Rule**: Static serialized size estimate of a `PersistedCps<S>` (`GSP2`) checkpoint frame exceeds `[limits.durable].warn_cps_frame_bytes` (default `65_536` bytes), warning of approaching `max_cps_frame_bytes` (`262_144` bytes).
- **Minimal Failing Snippet**:
```gift
fn process_doc(blob: BoundedBytes<81920>) with Db + Http -> Unit ! AppErr {
  Http.notify("started")? // `blob` (80 KiB) is live across CPS yield
  Db.save_len(blob.len())?
}
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — store large blobs in `GFCAS2` and hold only a 32-byte `CasStreamRef` live across CPS suspension points, or drop/project `blob` before the yield.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "W-EFF-CPS-FRAME-LARGE",
  "severity": "warning",
  "pass": "P4",
  "title": "Persisted CPS checkpoint frame exceeds 64 KiB (82048B)",
  "message": "`blob` (`BoundedBytes<81920>`) is live across CPS yield `Http.notify`, inflating `GSP2` checkpoint size above 65,536 bytes.",
  "primary_span": { "file": "src/doc.gift", "start_byte": 78, "end_byte": 101, "line": 2, "col": 3, "label": "CPS suspension point captures 80 KiB `blob`" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Extract `let n = blob.len()` before the yield or pass a `GFCAS2` `CasStreamRef` instead of holding large payloads across yields.",
  "docs_url": "https://gift-lang.org/warnings/W-EFF-CPS-FRAME-LARGE"
}
```

### `W-CODEGEN-MONO-BLOAT`
- **Code ID**: `W-CODEGEN-MONO-BLOAT`
- **Compiler Pass**: `P3.5` / `P7` (`gift-check` Monomorphization Deduplicator)
- **Trigger Rule**: A single generic function generates more than 32 distinct monomorphized instances in `MonoKey` space (triggering binary size & compile-time inflation).
- **Minimal Failing Snippet**:
```gift
// User function taking `BoundedVec<T, N>` instantiated at 40 distinct sizes N:
fn normalize<T, const N: UInt>(var xs: BoundedVec<T, N>) { ... }
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — delegate the body to a non-generic `N`-erased slice helper (`.as_slice_parts_mut()`) so `P3.5` emits a single inner function.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "W-CODEGEN-MONO-BLOAT",
  "severity": "warning",
  "pass": "P3.5",
  "title": "Generic `normalize` monomorphized 40 times (> 32)",
  "message": "`normalize<T, N>` produced 40 monomorphized instances, exceeding the 32-instance bloat threshold.",
  "primary_span": { "file": "src/norm.gift", "start_byte": 77, "end_byte": 141, "line": 2, "col": 1, "label": "40 monomorphized instances" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Factor the body into an `N`-erased slice helper taking `&mut [T]` to collapse const-generic instantiations.",
  "docs_url": "https://gift-lang.org/warnings/W-CODEGEN-MONO-BLOAT"
}
```

### `W-DEPRECATED`
- **Code ID**: `W-DEPRECATED`
- **Compiler Pass**: `P3.0` (`gift-check` `GFI1 v2` Deprecation Checker)
- **Trigger Rule**: Referencing a type, function, effect, or `design` annotated with structured `/// Deprecated(since = "X.Y.Z"): <reason>` in `TriviaMap` / `GFI1 v2`, without an active non-expired `[[lints.allow]]` waiver in `gift.toml`.
- **Minimal Failing Snippet**:
```gift
use acme.legacy.old_charge // `/// Deprecated(since = "1.2.0"): use charge_v2`
fn pay(amt: Money<Usd>) { old_charge(amt) }
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — migrate to the replacement named in the deprecation notice, or add a time-bombed `[[lints.allow]]` entry in `gift.toml` with `code = "W-DEPRECATED"` and `expires`.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "W-DEPRECATED",
  "severity": "warning",
  "pass": "P3.0",
  "title": "Use of deprecated item `old_charge` (since 1.2.0)",
  "message": "`acme.legacy.old_charge` is deprecated since 1.2.0: use `charge_v2`.",
  "primary_span": { "file": "src/pay.gift", "start_byte": 105, "end_byte": 115, "line": 2, "col": 27, "label": "deprecated since 1.2.0" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Migrate to `charge_v2`, or add a time-bombed `[[lints.allow]]` entry in `gift.toml`.",
  "docs_url": "https://gift-lang.org/warnings/W-DEPRECATED"
}
```

### `W-DOC-BROKEN-LINK`
- **Code ID**: `W-DOC-BROKEN-LINK` *(supersedes legacy `W-DOC-001` & `W-DOC-002`)*
- **Compiler Pass**: `P5` (`gift-causal` / `gift-doc` `WorkspaceSymbolTable` Linker)
- **Trigger Rule**: A `///` or `//!` doc comment contains an intra-doc symbol link ``[`Path`]`` that fails to resolve in `WorkspaceSymbolTable`, or an `export` public API item lacks a `///` doc comment under `gift doc --strict`.
- **Minimal Failing Snippet**:
```gift
/// Charges an [`InvoiceV1`] (renamed to `Invoice`).
export fn charge(inv: Invoice) -> Unit { ... }
```
- **Exact Remediation / `MachineApplicable` Fix Strategy**: `Manual` — update the intra-doc link to a valid exported symbol path (``[`Invoice`]``) and ensure `export` items carry concise `///` documentation.
- **`gift.diag.v1` JSON Schema Example**:
```json
{
  "schema": "gift.diag.v1",
  "code": "W-DOC-BROKEN-LINK",
  "severity": "warning",
  "pass": "P5",
  "title": "Unresolved intra-doc link `[`InvoiceV1`]`",
  "message": "Symbol `InvoiceV1` does not exist in `WorkspaceSymbolTable` (did you mean `Invoice`?).",
  "primary_span": { "file": "src/pay.gift", "start_byte": 15, "end_byte": 28, "line": 1, "col": 16, "label": "unresolved doc link" },
  "secondary_spans": [],
  "spec_immutable": false,
  "applicability": "Manual",
  "fix_edits": [],
  "counterexample": null,
  "help": "Update the intra-doc link to `[`Invoice`]`.",
  "docs_url": "https://gift-lang.org/warnings/W-DOC-BROKEN-LINK"
}
```

---

## Appendix A: M1–M32 Audit, Deduplication & Legacy Alias / Tombstone Ledger

Every error and warning code introduced across Milestones 1 through 32 has been audited against `gift_vnext_master_spec_m1_m32/`. Zero codes were dropped; overlapping pre-v1.0 prefixes were unified into the 11 orthogonal namespaces below. `gift explain <LEGACY_CODE>` resolves all legacy aliases transparently.

| Legacy / Pre-v1.0 Code | Origin Milestone | Canonical v1.0 Code ID | Disposition |
| :--- | :---: | :--- | :--- |
| `E-SYN-NO-AT-ATTRS` | M29–M30 | `E-LEX-NO-AT` | Consolidated into `E-LEX-*` (`P0.0` Lexer deletes `TokenKind::At`) |
| `E-COH-ORPHAN` | M23 | `E-TYP-ORPHAN` | Consolidated into `E-TYP-*` (`P1.5` Coherence) |
| `E-COH-OVERLAP` | M23 | `E-TYP-OVERLAP` | Consolidated into `E-TYP-*` (`P1.5` Coherence) |
| `E-DRV-SUPER-MISMATCH` | M23 | `E-TYP-DRV-SUPER-MISMATCH` | Consolidated into `E-TYP-*` (`P1.5` Structural Induction) |
| `E-STD-DERIVABLE-BLANKET` | M23 | `E-TYP-DERIVABLE-BLANKET` | Consolidated into `E-TYP-*` (`P1.5` `std` Bootstrap Coherence) |
| `E-CRON-UTC-RECURRENCE` | M26 | `E-EFF-CRON-UTC-RECURRENCE` | Consolidated into `E-EFF-*` (`P3.0` Effect/Domain Law) |
| `W-MEM-001` | M20–M21 | `W-MEM-COW-QUADRATIC` | Renamed to semantic ID (`P4` Loop CoW Hoisting) |
| `W-DOC-001` / `W-DOC-002` | M20 | `W-DOC-BROKEN-LINK` | Unified into single semantic `gift doc` warning (`P5`) |
| All other 26 harvested M1–M32 codes | M1–M32 | Preserved verbatim | Retained 1:1 as canonical v1.0 Code IDs |

- `E-SYN-NO-PIPE-LAMBDA` -> `E-SYN-NO-PIPE-CLOSURE`
- `E-MVS-MISSING-CALLSITE-VAR` -> `E-SYN-CALLSITE-VAR-REQUIRED`

### Completeness Audit Summary
- **Harvested unique `E-*`/`W-*` codes from `gift_vnext_master_spec_m1_m32/`**: **31 / 31** accounted for (**100%**, zero missed, zero duplicates).
- **Total canonical Gift v1.0 Diagnostic Constitution codes**: **65** (**57** `E-*` static errors + **8** `W-*` first-class actionable warnings) across **11** orthogonal namespaces.
- **Compiler Pass Coverage**: `P0.0`, `P0.5`, `P1.0`, `P1.5`, `P2.0`, `P2.5`, `P3.0`, `P3.5`, `P3.75`, `P4`, `P5`, `P6`, `P7`, `P8` — 100% covered.
- **Wall 2 TCB Impact**: **+0 LOC** (diagnostic formatting and `gift.diag.v1` serialization live strictly outside `gift-verifier`).
