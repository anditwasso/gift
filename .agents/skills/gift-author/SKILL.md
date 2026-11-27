---
name: gift-author
description: Author, refactor, and statically validate Gift (.gift) source modules, standard library units, negative UI diagnostic fixtures, decide("INCIDENT-...") hole closures, and giftc spec-trace RequirementId->ConstraintId traceability against the P-1 22-keyword LL(1) surface grammar, diagnostics registry, and WS-01..WS-43 world standards.
compatibility: Requires Python 3.10+ (stdlib only) and a Gift repository checkout containing docs/spec/ref/{tokens.json,grammar.ebnf,diagnostics.json}. Do not invoke cargo, rustc, lean, or lake.
allowed-tools: Read Write Edit Glob Grep Bash(PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-author/scripts/check_gift_surface.py*)
---

# Gift Authoring Skill (`gift-author`)

Author idiomatic, contract-verified `.gift` modules, `tests/ui/fail/` negative fixtures, and four-stage closed-loop `decide("INCIDENT-...")` / `giftc spec-trace` bindings aligned with the live P-1 surface grammar and all **43 World Standards (`WS-01..WS-43`)**.

## When to Use

- Writing new `.gift` domain modules, `std/*.gift` library units, or `examples/*.gift` programs.
- Adding or updating negative diagnostic fixtures under `tests/ui/fail/`, or closing Stage 4 `giftc feedback-ingest` `decide("INCIDENT-...")` holes with `giftc spec-trace` traceability.
- Diagnosing and minimally fixing surface syntax, checker, Wall 2, or security errors (`E-LEX`, `E-SYN`, `E-PAR`, `E-TYP`/`E-EFF`/`E-INV`, `E-W2`, `E-SEC`) in `.gift` code.
- Validating `.gift` files for forbidden lexemes, Trojan Source Bidi characters, Zone A float leaks, or `WS-39..WS-43` compliance.

## Do NOT Use When

- Modifying Rust compiler crates, Wall 2 verifier code, VM opcodes, CLI/LSP, or binary wire codecs — use `gift-compiler-tcb` instead.
- Authoring, refactoring, or auditing Lean 4 proofs under `proofs/lean4/` — use `gift-formal-proofs` instead.
- Editing repository-wide SSOT projections, ADRs, or release metadata — use `gift-ssot-docs` or `gift-release-audit` instead.

## Procedural Workflow

### Step 1: Load Live Surface Truth (Never Guess Keywords)

1. Read `docs/spec/ref/tokens.json` and `docs/spec/ref/grammar.ebnf` before authoring non-trivial syntax. Never rely on memorized or retired keywords from older drafts.
2. Consult `references/p1-syntax-cheatsheet.md` for concise P-1 (16 global + 4 contextual + 2 loop-domain) idioms aligned with `std/*.gift`.
3. For a new Zone A module, start from `assets/zone_a_unit.gift.tmpl`. For a new negative diagnostic fixture under `tests/ui/fail/`, start from `assets/ui_fail_fixture.gift.tmpl`.

### Step 2: Author Under Three-Zone, Closed-Loop & `WS-01..WS-43` Discipline

1. **Zone A (`core_m0` pure kernel)**:
   - Use exact `Int`, `Decimal`, or `unit`-typed quantities — never raw IEEE-754 floats (`f32`/`f64`/`Float` or float suffixes).
   - Keep functions total and pure: no `port` calls, no unbounded loops, no recursive ADTs.
   - Express invariants declaratively inside `type ... { always ... keep ... never ... }` and guard transitions with `check <cond> else .Variant(...)`.
2. **Zone B (`dist_m2` orchestration)**:
   - Model failure with the 4-state `Outcome<T, E>` lattice (`Ok | Fail | Cancel | Halt`) and explicit `match` / `check` / `?` propagation; use single `{ ... }` blocks and newline statement termination only.
3. **Zone C (`app_host` boundary)**:
   - Isolate all external I/O behind `port` declarations; validate untrusted ingress before crossing into Zone A/B.
4. **Closed-Loop `decide("INCIDENT-...")` & `giftc spec-trace`**:
   - Capture unresolved spec or Stage 4 `giftc feedback-ingest` ambiguities via `decide("INCIDENT-...")` holes, then close every hole into total invariants (`always`/`keep`/`never`) and `check ... else .Variant(...)` guards before release; verify `RequirementId -> ConstraintId` graph completeness via `giftc spec-trace` on the host toolchain.
5. **Negative UI Fixtures (`tests/ui/fail/*.gift`)**:
   - Place `//~ ERROR <CODE>` immediately above the offending line and verify `<CODE>` exists in `docs/spec/ref/diagnostics.json` (never invent ad-hoc error codes).
6. **World-Standard Engineering Hard Lines (`WS-39..WS-43`, part of `WS-01..WS-43`)**:
   - **`WS-39` (Naming Hygiene Ratchet)**: Never introduce `v27_`, `v28_`, `p1_`, `gate\d+`, `omega`, or legacy/versioned prefixes in `.gift` filenames, module names, or UI fixture identifiers.
   - **`WS-40` (Tiered Testing SLA)**: Keep default surface checks and fast UI fixtures sub-second (`PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py` runs the 5 Core Hard Gates in `< 1.2s`); isolate heavy host `rustc`/fuzzer/DST harnesses behind `#[ignore = "slow: ..."]`.
   - **`WS-41` (Strict MSRV Rust 1.85 & Zero Warnings)**: Any Rust-0 lowered output or host test harness paired with `.gift` examples must remain compatible with MSRV `1.85` (ban `&& let` chains) and compile cleanly under `-D warnings`.
   - **`WS-42` (Container & CI Low-Resource Build Budget)**: In offline agent sandboxes never invoke `cargo`, `rustc`, `lean`, or `lake`, and always run Python checks with `PYTHONDONTWRITEBYTECODE=1`. On constrained host/CI runners, use isolated `CARGO_TARGET_DIR`, `debug = 0`, `CARGO_INCREMENTAL=0`, and single-threaded execution (`just test-serial` / `CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1`).
   - **`WS-43` (Zero Junk Tests & Zero Performative Gates)**: Every negative UI fixture or example contract must be falsifiable and assert a real registered diagnostic or invariant — never empty assertions, tautological fixtures, rubber-stamp gates, or unexecuted placeholder proofs.

### Step 3: Verify Surface Compliance (Mandatory Loop)

Run the pure-Python surface checker on every created or modified `.gift` file:

```bash
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-author/scripts/check_gift_surface.py <path-to-file-or-dir>
```

- Exit code `0` means zero forbidden surface constructs and (for `tests/ui/fail/`) valid, registered `//~ ERROR <CODE>` directives.
- Exit code `1` prints structured JSON violations (`file`, `line`, `col`, `code`, `message`).
- For each reported diagnostic code, consult `references/diag-fix-playbook.md`, apply the minimal targeted fix, and re-run `check_gift_surface.py` until exit code `0`.

## Gotchas

- **Zero `;`, `/* */`, `@`, `?.`**: All four are lexically/syntactically forbidden. Use newline continuation, `//` line comments, declarative `type`/`port`/`unit` blocks, and `match`/`check`/`?` instead.
- **Duration Units**: Use `ns | us | ms | s | min | h` (`min` avoids clashing with SI meter `m`; days `d` are rejected with `E-LIT-DURATION-NO-DAYS`).
- **Immutability vs. State Transition**: `bind x = expr` is immutable; state updates use `<-`, `+=`, `-=` only on mutable entity fields, never on loop induction variables or external parameters.
- **No Chained Comparisons & ASCII Visibility**: Write `a < b && b < c` (never `a < b < c`); `_Name` / `_helper` is module-private, standalone `_` is wildcard, and identifiers are strictly ASCII.
- **Naming Ratchet & Falsifiable Fixtures (`WS-39` / `WS-43`)**: Never name fixtures with `v27_`/`v28_`/`p1_`/`gate\d+`/`omega` prefixes, and never add pass-through fixtures that do not trigger a concrete registered diagnostic.
- **Closed-Loop Hole Zero-Escape**: Production release paths must leave zero unclosed `decide("INCIDENT-...")` holes; audit `RequirementId -> ConstraintId` links with `giftc spec-trace` on host CI.
- **No Compiler Binary Execution (`WS-42`)**: Never run `cargo`, `rustc`, `lean`, or `lake` from this skill; rely on `check_gift_surface.py` (with `PYTHONDONTWRITEBYTECODE=1`) and spec references.
