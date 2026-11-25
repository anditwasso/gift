# 22 — Gift v1.0 Human-AI Synergy & Hallucination Immunity

> **Status:** Locked Pure Design Specification (M34) · **Scope:** Pure Language, Protocol, & Tooling Design (Zero Rust Implementation)  
> **Depends On:** M30–M33 Locks (`30` Global Keywords, `7` Constructs, Zero-`@`, `GFI1 v2`, `GFC1 v2`, `gift.diag.v1`, `MARCO` MUS, `Decimal<S>`, `Money<C>`, Rank-2 `'t` Tenant Brand)  
> **Core Thesis:** A language optimized for human comprehension and a language optimized for LLM `pass@1` and zero-hallucination verification are the **exact same language** — provided every ambiguity, implicit coercion, syntactic trap, and unverified context boundary is eliminated at the grammar and type-system level.

---

## Executive Summary

Most programming languages force a false trade-off between **human ergonomics** (concise syntax, implicit conversions, flexible formatting) and **machine verifiability / AI reliability** (explicit types, deterministic parsing, bounded context, formal proof obligations). Gift v1.0 dissolves this trade-off through four mutually reinforcing architectural pillars:

1. **Hallucination-Immune Surface Design:** Exactly **30 global keywords**, **7 top-level constructs**, **zero `@` attributes**, lexer-enforced **`UpperIdent`/`LowerIdent` namespace partitioning**, turbofish-free **`<T>` generics**, native **`-> T ! E`** typed errors, **`|>` dataflow pipelines**, **Zero Column Alignment (`O(1)` diffs)**, and **`MachineApplicable` diagnostics** eliminate the top syntactic and semantic failure modes of both human engineers and LLMs.
2. **The `decide "..."` Typed-Hole Co-Authoring Protocol:** Contextual `decide "intent description"` holes act as compiler-checked collaboration contracts between human architects, AI coding agents, and the `gift-verify` / Wall 2 pipeline across a strict 4-stage lifecycle: `Hole -> Proposed (Untrusted) -> Verified (Tier 1/2 + Wall 2 / DST) -> Committed`.
3. **`GFI1 v2` Compact Context Stubs & `gift.diag.v1` Agent Loop:** Section `0x0006 LLM_CONTEXT_STUB` inside `GFI1 v2` compresses transitive dependency context by **85–95%** (`~10x` token reduction) with **KV-cache stability**, while `gift.diag.v1` NDJSON pairs byte-exact `MachineApplicable` patches with `MARCO` MUS counterexamples and an anti-reward-hacking `spec_immutable: true` guard to heal errors in **1–2 turns**.
4. **Human-First Proof Narration (`gift verify --explain`):** Translates `GFC1 v2` proof certificates and `MARCO` Minimal Unsatisfiable Subset (MUS) counterexamples into plain-language engineering explanations with exact `Decimal<S>` and `Money<C>` concrete values — zero SMT-LIB bitvector or lowered IR jargon.

---

## 1. Why Gift Maximizes LLM `pass@1` AND Human Comprehension

### 1.1 Quantitative & Structural Comparison

Every surface-syntax decision in Gift v1.0 was audited against two simultaneous metrics: **human cognitive load** (time-to-comprehend during 10-engineer code review) and **LLM token-prediction entropy** (probability of emitting a syntactically or semantically invalid token on `pass@1`).

| Dimension | Legacy Systems Languages (e.g., Rust / C++) | Dynamic / Scripting (e.g., TS / Python) | **Gift v1.0** | Why It Improves Both Human Comprehension & LLM `pass@1` |
| :--- | :--- | :--- | :--- | :--- |
| **Global Reserved Keywords** | 50–95+ | 35–65+ | **30 exact** (`28` syntax + `true`/`false`) | Smaller vocabulary prior; zero keyword-collision hallucinations (`loop`, `async`, `await`, `mut`, `pub`, `do`, `module` deleted). |
| **Top-Level Constructs** | 12–18+ (traits, impls, macros, mods, statics) | 10–15+ (classes, decorators, namespaces) | **7 irreducible** (`use`, `type`, `effect`, `fn`, `handle`, `spec`, `design`) | Every file has a predictable, flat structural skeleton; humans and LLMs never guess between `class`/`interface`/`struct`/`trait`. |
| **Attribute / Decorator Syntax** | `#[...]` / `@...` (open-ended proc-macros) | `@decorator` (arbitrary runtime mutation) | **Zero `@`** (`TokenKind::At` deleted -> `E-LEX-NO-AT`) | Eliminates hidden control-flow/code-gen hallucinations; all persistence, state, and wire metadata live in explicit syntax. |
| **Identifier Namespace Rule** | Convention-only (`CamelCase` vs `snake_case`) | Convention-only | **Lexer-enforced** `UpperIdent` vs `LowerIdent` (`E-LEX-CASE-VIOLATION`) | An LLM or reviewer knows at a single token glance whether `Order` is a type/effect/constructor or `order` is a value/field/fn. |
| **Generic Call Syntax** | `f::<T>(x)` turbofish trap | `f<T>(x)` (ambiguous with `<` in some grammars) | **`f<T>(x)` zero-turbofish** ($O(N)$ `failed_lt` + `STRICT_FOLLOW` / `BINOP_FOLLOW`) | Eliminates the #1 Rust LLM syntax error (`::<T>` / `.<T>` -> `E-SYN-NO-TURBOFISH` with `MachineApplicable` auto-fix). |
| **Error & Optional Model** | `Result<T, E>` + `Option<T>` + `panic!` + `.unwrap()` | Exceptions + `null`/`undefined` + `?.` | **`-> T ! E`** + `fail e` + `?` + `catch` + `T?` + `??` (`nil`/`null` banned) | Zero unhandled exception paths, zero null-pointer dereferences (`E-LEX-NO-NIL`), zero `?.` vs `?` precedence confusion. |
| **Dataflow Composition** | Nested calls `d(c(b(a(x))))` or method chains | Method chains + callbacks | **`\|>` pipelines** + Pratt `x => expr` lambdas | Left-to-right reading order for humans; linear token generation order for autoregressive LLMs (no lookahead nesting depth). |
| **Formatting & Diff Locality** | Configurable (`rustfmt`, column alignment traps) | Configurable (`prettier`, ESLint) | **Zero Column Alignment** (`gift fmt` rules `F1`–`F10`) | Changing one field name or `#N` tag touches **1 line (`O(1)` diff)** instead of cascading whitespace diffs across 20 sibling lines. |
| **Self-Repair Loop** | Human-oriented prose warnings; partial `--message-format=json` | Untyped runtime stack traces | **`gift.diag.v1` NDJSON** + `MachineApplicable` + `MARCO` MUS | Mechanical slips auto-heal in 0 LLM tokens; semantic/proof bugs receive exact minimal conflicting spans & concrete witness values. |

---

### 1.2 Structural Deep-Dive: Every Anti-Hallucination Choice

#### 1. 30 Global Keywords & 7 Irreducible Constructs
- **Frozen Keyword Budget:** Exactly `use, type, effect, fn, handle, spec, design, export, as, let, var, if, else, match, in, for, while, break, continue, return, with, when, fail, catch, is, parallel, race, self, true, false`.
- **Contextual Specialization Without Global Pollution:** `const`, `states`, `from`, `decide`, and `default` are strictly contextual (`LL(2)` disjoint), freeing common domain words (`state`, `status`, `kind`, `type` variants) and preventing LLMs from hallucinating reserved-word collisions.
- **7 Constructs Only:** `use`, `type`, `effect`, `fn`, `handle`, `spec`, `design`. There is no `module` keyword (file path = module), no `trait`/`impl` split (`effect` + `coherent handle` unifies capabilities and polymorphism), and no `async`/`await` function coloring (`parallel` / `race` / `with` handle concurrency uniformly).

#### 2. Zero `@` Attributes (`E-LEX-NO-AT`)
- LLMs trained on Rust, Java, TypeScript, and Python frequently hallucinate non-existent decorators (`@derive`, `@tokio::main`, `@serde(rename = ...)`, `@wire(1)`, `@test`).
- Gift deletes `TokenKind::At` from the lexer altogether (`P0.0`). Any `@` token immediately triggers `E-LEX-NO-AT` with a `MachineApplicable` fix edit for known legacy patterns (e.g., `@wire(N)` -> trailing `#N`, `@test` -> `spec example "..." { ... }`, `@derive(...)` -> deleted because structural `Eq`/`Ord`/`Hash`/`Codec` are inferred or `P3.75`-derived cleanly without macros).

#### 3. Lexer-Enforced `UpperIdent` / `LowerIdent` Namespace Partition
- `UpperIdent` (`[A-Z][A-Za-z0-9]*`, PascalCase, no underscores) is **exclusively** for `type`, `effect`, `design`, and variant/constructor names.
- `LowerIdent` (`[a-z_][a-z0-9_]*`, snake_case) is **exclusively** for values, variables, parameters, fields, `fn`, `on` transitions, and module paths.
- **Why it stops hallucinations:** An LLM can never confuse a value with a type or a constructor with a local variable, and `E-LEX-CASE-VIOLATION` catches casing drift deterministically at `P0.0` before type-checking even begins.

#### 4. Familiar `<T>` Generics Without Turbofish (`E-SYN-NO-TURBOFISH`)
- LLMs overwhelmingly emit `fn_name<T>(x)` (from TypeScript/Java/C#/Go/C++ priors) and fail on Rust's `fn_name::<T>(x)` turbofish.
- Gift supports `f<T>(x)` and `Order.load<Paid>(id)` directly using a type-independent, guaranteed-$O(N)$ `failed_lt` 1-bit memoized lookahead paired with `STRICT_FOLLOW` and arity-1 `BINOP_FOLLOW` sets (`G-LT-1`).
- If an LLM slips into Rust habits and writes `::<T>` or `.<T>`, `P0.5` emits `E-SYN-NO-TURBOFISH` with a `MachineApplicable` edit stripping `::` or `.`.

#### 5. Native `-> T ! E` Errors, `T?`, and Banned `?.` / `nil`
- Function signatures place effects **before** the arrow and errors **after**:
  `fn debit(var acc: Account<Active>, amt: Money<Usd>) with [Db.Tx] -> Receipt ! AccountErr`
- `-> T ! E` lowers cleanly to a zero-shot `Fail<E>` row-effect (`| ..SubErr` lifts sub-errors without `From` boilerplate).
- `nil` and `null` are lexer-banned (`E-LEX-NO-NIL` -> `MachineApplicable` replacement with `None`).
- `?.` is permanently banned because `Db.load(id)?.balance` collides visually and grammatically with error propagation `?`. Optionals use `T?` and `??` coalescing (`opt ?? fail .NotFound`).

#### 6. `|>` Pipelines & Pratt `x => expr` Lambdas
- Data transformations, relational `RelPlan<Row, B>` queries, and hybrid search compose linearly with `|>`:
  ```gift
  orders
    |> where(o => o.status is .Paid && o.total >= Money<Usd>.from_cents(5000))
    |> sort_by(o => o.created_at, .Desc)
    |> take(25)
  ```
- Autoregressive LLMs predict `|>` chains step-by-step with far higher accuracy than deeply nested function calls or multi-line `|pat| { ... }` closures (`E-SYN-NO-PIPE-CLOSURE` auto-rewrites `|x| expr` to `x => expr`).

#### 7. Zero Column Alignment Law (`O(1)` Diffs)
- `gift fmt` (`F1`–`F10`) forbids vertical column padding across sibling lines for `=`, `:`, `=>`, and `#N` wire tags:
  ```gift
  type Invoice {
    id: InvoiceId #1,
    total_amount: Money<Usd> #2,
    issued_at: WallTime #3,
  }
  ```
- **Human + AI benefit:** Adding `customer_tax_registration_id: Text #4` modifies **1 line** instead of re-indenting 3 unrelated lines. Both human PR diffs and LLM search-and-replace patches stay minimal, conflict-free, and $O(1)$.

#### 8. `MachineApplicable` Diagnostics
- Every mechanical cross-language LLM slip (`@`, `::<T>`, `let mut`, `nil`/`null`, `|x| expr`, post-arrow `with [...]`, missing call-site `var` in `push(var buf, item)`) maps to a deterministic, byte-exact `MachineApplicable` edit in `gift.diag.v1`. The toolchain (`gift check --fix`) or agent harness heals these in **zero additional LLM turns**.

---

## 2. The `decide "..."` Typed-Hole Co-Authoring Protocol

When a human engineer or an AI planner designs a system top-down, they should not have to invent every edge-case implementation upfront — nor should an AI agent silently guess business logic when requirements are underspecified. Gift v1.0 makes **typed-hole co-authoring** a first-class, compiler-verified protocol via the contextual `decide` construct.

### 2.1 Contextual Syntax (Zero Global Keywords)

`decide` is parsed strictly contextually (`Ident("decide") StrLit` in expression position, or top-level `decide name: Type "intent"`), consuming **0** of Gift's 30 global keywords:

1. **Open Intent Hole (Expression):**
   ```gift
   on apply_discount(amt: Money<Usd>, tier: LoyaltyTier) -> Money<Usd> ! BillingErr {
     decide "compute tier discount without violating non-negative balance or rounding conservation"
   }
   ```
2. **Finite Choice Hole (Bounded Decision):**
   ```gift
   let rounding_policy = decide "select penny-rounding rule for split invoices" {
     half_even: RoundingMode.HalfEven,
     floor_remainder_to_last: RoundingMode.FloorWithRemainder,
   } default half_even
   ```
3. **Top-Level Named Decision Item:**
   ```gift
   decide fee_schedule: FeeSchedule "per-region card interchange schedule" {
     standard: FeeSchedule.flat_bps(290),
     enterprise: FeeSchedule.flat_bps(220),
   } default standard
   ```

Every hole receives a deterministic, content-addressed identity:
$$\text{DecideId} = \text{BLAKE3}(\text{"GIFT:DECIDE:ID:V1\textbackslash 0"} \parallel \text{module\_path} \parallel \text{def\_name} \parallel \text{id\_or\_question})[0..8]$$

### 2.2 Full Compiler Context Captured at Every `decide` Hole

Unlike naive `TODO()` or `unimplemented!()` macros that erase all surrounding invariants, `gift-check` (`P2`/`P3`/`P6`) extracts a complete **Typed-Hole Context Frame** at the exact AST span of `decide "..."` and exposes it via `gift decide inspect <id> --json` and `gift-lsp`:

| Context Field | Extracted From | What It Constrains for the AI Agent / Human |
| :--- | :--- | :--- |
| **Expected Type `T`** | Bidirectional type inference (`P2`) | Exact return type, `Decimal<S>` scale, `Money<C>` currency phantom, or `Order<Shipped>` typestate. |
| **Available Effect Row `ε`** | Enclosing `with [...]` clause (`P2`) | Exact capabilities in scope (e.g., `[Db.Tx, Clock]`); AI cannot smuggle `Http` or `Email` if absent from `ε`. |
| **Rank-2 Tenant Brand `'t`** | Enclosing `Session<Role> + Tenant` (`P2`) | Proves any DB query or capability inside the hole cannot escape `'t` (`E-EFF-TENANT-BRAND-MISMATCH`). |
| **MVS-2A `var` Permissions** | Borrow/ownership state (`P4`) | Which locals are `let` (immutable), `var` (exclusively mutable), or already moved/consumed. |
| **Enclosing `spec` Invariants** | `when`, `must`, `forbid`, `conserves`, `unique` (`P6`) | Exact formal postconditions and conservation laws that any candidate replacement **must** prove. |
| **Typestate Transition Edges** | Enclosing `design` `states { ... }` (`P2.5`) | Allowed source states (`from Paid`) and required target state (`-> Shipped`). |

### 2.3 The 4-Stage `decide` Lifecycle

```
  [1. Hole]  --->  [2. Proposed (Untrusted)]  --->  [3. Verified (Tier 1/2 + Wall 2 / DST)]  --->  [4. Committed]
```

#### Stage 1: `Hole` (Open Contract)
- **Dev Mode (`gift build --dev` / `gift test`):** Emits `W-UNRESOLVED-DECIDE`. If a `default` arm exists, execution runs the `default` branch and emits an `Observe` trace event (`decide_default_used(id)`). If no `default` exists, hitting the hole at runtime performs an honest, deterministic halt (`halt_unresolved_decide(id, span)`).
- **Release / Strict / Wall 2 (`gift build --release`, `gift verify --strict`):** Hard compile error (`E-UNRESOLVED-DECIDE` / `E-VER-WALL2-REJECT`). Lowering emits `0xFF DevHole` in `GFC1 v2`, which Wall 2 Gate G1 permanently rejects in `core_m0` production bundles.
- **Finite Choice SMT Pre-Check (`P6`):** For finite choice holes `{ a: E1, b: E2 }`, the verifier universally quantifies `forall opt, VC(opt)` and displays per-option `[PASS]` / `[FAIL]` badges directly in `gift decide list` and IDE CodeLens.

#### Stage 2: `Proposed (Untrusted)` (AI or Human Candidate)
- An AI agent (via `gift.diag.v1` / LSP) or `std.ai` generates one or more candidate expressions/blocks for `DecideId`.
- Every candidate enters the compiler pipeline tagged **`Untrusted<CandidatePatch>`**: it has zero authority to alter surrounding `spec` blocks (`spec_immutable: true`), weaken `with [...]` effects, or bypass `core_m0` Zone A gates.

#### Stage 3: `Verified (Tier 1/2 + Wall 2 / DST)` (Multi-Gate Proof)
The candidate patch is spliced into an isolated Salsa shadow slot and must pass **all** applicable gates before promotion:
1. **Static & Effect Gate (`P1`–`P5`):** Type-checks against `T`, effect row `ε`, rank-2 `'t` tenant brand, MVS-2A `var` aliasing, and `states {}` reachability.
2. **Formal Proof Gate (`P6`):** Tier 1 (`core_m0` symbolic) or Tier 2 (`cvc5` + Alethe -> `GFC1 v2`) proves all enclosing `spec` clauses (`must`, `conserves`, `forbid`, non-overflow). On failure, `MARCO` extracts the MUS counterexample and feeds it back to Stage 2 without modifying the source file.
3. **Deterministic Simulation Gate (`gift test --dst`):** Runs all `spec simulate` / `@dst` fault-injection schedules (`SimRuntime`, `SimClock`, `ChaCha8Rng`, `SimLlm`) checking invariants after every `step()`.
4. **Wall 2 Independent Audit (`P8`):** `gift-verifier` (`{syn, sha2}` only) independently validates `GFC1 v2` and `core_m0` purity.

#### Stage 4: `Committed` (Two Clean Materialization Modes)
Once Stage 3 passes, `gift decide resolve <id>` (or the IDE quick-action) commits the solution in one of two deterministic ways:
- **`--inline` (Code Materialization):** Uses the lossless `TriviaMap` to rewrite the `decide "..."` AST node in-place with the verified Gift code and an optional provenance comment (`// decided: <id> (GFC1 sha256:...)`).
- **`--lock` (`gift.decisions.toml` Binding):** For finite-choice configuration holes, records the chosen arm and source digest in `gift.decisions.toml`. At `P0.5`, the compiler verifies the lockfile hash against the source AST; any drift triggers `E-STALE-DECISION-LOCK` so stale decisions can never silently apply to modified code.

---

## 3. `GFI1 v2` Compact Context Stubs & `gift.diag.v1` Agent Loop

Autonomous coding agents fail in legacy languages for two predictable reasons: **(1) context bloat** (reading 50,000 tokens of dependency implementation details just to call 3 functions) and **(2) unstructured compiler errors** (parsing prose stderr and guessing byte offsets, often "fixing" a bug by deleting tests or weakening assertions). Gift v1.0 solves both at the binary wire level.

### 3.1 `GFI1 v2` Section `0x0006 LLM_CONTEXT_STUB`: 10x Context Compression & KV-Cache Stability

Every compiled Gift package emits `<pkg>.gift_iface` using the **`GFI1 v2`** binary format:
- **208-Byte Fixed Header:** `magic = "GFI1"`, `version = 2`, `flags`, `unicode_ver`, `section_count`, and **6 SHA-256 domain-tagged hashes** (`type_effect_hash`, `zone_seam_hash`, `memir_contract_hash`, `spec_summary_hash`, `schema_compat_hash`, `core_m0_surface_hash`).
- **Section `0x0006 LLM_CONTEXT_STUB`:** A pre-rendered, deterministic, zstd-compressed canonical Gift API stub containing **only**:
  - `export` and `export(workspace)` type/design/effect/fn signatures
  - First-line doc-comments (`/// ...`)
  - `design` `states { ... }` transition graphs
  - Exported `spec` invariants (`when`, `must`, `conserves`, `forbid`) and Evidence Lattice tier (`Proven` / `Dst` / `Trust`)
  - **Zero** private function bodies, **zero** `FileId`s, **zero** byte spans, and **zero** internal helper declarations.

#### Why This Delivers ~85–95% Token Reduction AND KV-Cache Stability
1. **10x Context Compression:** Instead of ingesting a 12,000-token `ledger/src/account.gift` file (with private helpers, SQL projections, and proof hints), `gift context --gfi1 packages/ledger` emits a ~900-token `GFI1 v2` stub containing 100% of the types, effects, `states {}`, and `spec` laws needed to call `ledger` accurately on `pass@1`.
2. **4-Hash Early Cutoff & KV-Cache Stability:** Because Section `0x0006` is deterministically sorted and keyed strictly by `(type_effect_hash, spec_summary_hash)`, editing any function body in an upstream package leaves all 6 header hashes unchanged. The agent's **LLM KV-cache prefix remains 100% warm** across iterative edits to implementation bodies.

### 3.2 The `gift.diag.v1` Self-Healing Agent Loop (1–2 Turns)

When an agent writes or edits `.gift` code (or fills a `decide "..."` hole), it runs `gift check --json` (or `gift verify --json`), receiving a strict **NDJSON** stream conforming to `gift.diag.v1`:

```
  [Turn 0: Context]     gift context --gfi1 <target>  -->  KV-cached ~900-tok stubs
          |
          v
  [Turn 1: Generate]    Agent writes Gift code / candidate for `decide "..."`
          |
          v
  [Auto-Heal: 0 Tok]    gift check --fix  -->  applies all `MachineApplicable` fix_edits
          |
          v
  [Turn 2: Verify]      gift verify --json  -->  `gift.diag.v1` NDJSON
          |                 |-- PASS --> GFC1 v2 + Wall 2 Sealed!
          |                 |-- FAIL --> `mus_explanation` (MARCO MUS + concrete witness)
          |                              + `spec_immutable: true` guard
          v
  [Turn 2b: Repair]     Agent fixes impl from exact MUS witness  -->  PASS
```

#### Key Agent-Loop Guarantees in `gift.diag.v1`
1. **Zero-Token Mechanical Repair (`MachineApplicable`):** Cross-language slips (`E-LEX-NO-AT`, `E-LEX-NO-NIL`, `E-LEX-CASE-VIOLATION`, `E-SYN-NO-TURBOFISH`, `E-SYN-NO-PIPE-CLOSURE`, `E-SYN-CALLSITE-VAR-REQUIRED`, `E-SYN-POST-ARROW-WITH`) emit byte-exact `fix_edits` with `"applicability": "MachineApplicable"`. Applying them deterministically before re-invoking the LLM eliminates an entire class of wasted repair turns.
2. **`MARCO` Minimal Unsatisfiable Subset (`mus_explanation`):** When `P6` (`gift-verify`) falsifies a `spec` clause (`E-VER-SPEC-FALSIFIED`, `E-VER-POSTCOND-FAILED`), `gift.diag.v1` does **not** return a vague `"SMT returned SAT"` message. It runs bounded `MARCO` MUS extraction (`marco_max_mus_queries = 32`, $\le 1.5\text{ s}$) and populates:
   - `minimal_unsat_spans`: Only the 2–4 exact source lines that conflict (ignoring irrelevant lines in the function).
   - `counterexample_gift`: Decoded native Gift values (e.g., `"self.balance": "Money<Usd>.from_cents(1000)"`, `"amount": "Money<Usd>.from_cents(1001)"`).
   - `runnable_spec_example`: A ready-to-paste `spec example "..."` reproducing the failure.
3. **Anti-Reward-Hacking Guard (`spec_immutable: true`):** Any diagnostic originating from a `spec` failure sets `"spec_immutable": true`. Any candidate patch whose byte spans intersect a `spec` block is flagged `"spec_mutating": true` and automatically rejected by agent harnesses and CI (`enforce_spec_immutable_ci = true`). An agent **cannot** cheat the verifier by weakening or deleting specifications.

---

## 4. Human-First Proof Narration (`gift verify --explain`)

Formal verification fails in industry when its outputs are readable only by SMT researchers. Gift v1.0 treats **proof explainability** as a primary compiler product via `gift verify --explain`.

### 4.1 Design Principles for Proof & Counterexample Narration

1. **Zero Lowered-IR or Solver Jargon:** `gift verify --explain` never prints SMT-LIB (`bvadd`, `ite`, `declare-fun`), Alethe proof step IDs, or generated Rust symbols (`_s0`, `__bb3`, `core_m0::step_slice`). Every symbol, field, and state is resolved through `GFTSPAN2` back to the exact `.gift` identifier and source line.
2. **Exact `Decimal<S>` & `Money<C>` Concrete Numbers:** Fixed-point `Decimal<S>` (scaled `i64` with compile-time scale `S`) and currency-phantom `Money<C: Currency>` values are decoded from SMT bitvector/integer models and formatted with exact units, scale, and currency codes (e.g., `$10.00 USD (1000 cents)` for `Money<Usd>`, `¥1,500 JPY` for 0-decimal `Money<Jpy>`, `0.0250` for `Decimal<4>`), never raw unscaled integers or IEEE-754 floats.
3. **Evidence Lattice Transparency:** Every explained claim explicitly states its proof tier from the Evidence Lattice (`Proven` > `Dst` > `Trust`) and, for `by trust`, displays the ticket ID and expiration countdown (`W-SPEC-TRUST-EXPIRING-SOON` within 14 days).

### 4.2 Example 1: Narrating a Verified Proof (`PASS`)

Running `gift verify --explain Account.transfer`:

```text
✓ PROVEN (Tier 1 / GFC1 v2 · sha256:7f3a..91c0) — Account.transfer (packages/ledger/src/account.gift:48–67)

1. Conservation Law (`conserves total_balance` @ line 64):
   - Entry state: `from.balance = A`, `to.balance = B`, sum = `A + B` (type `Money<Usd>`, scale 2).
   - Guard @ line 52 ensures `amount >= $0.00 USD` and `amount <= from.balance`.
   - Checked arithmetic (`-?` / `+?`) guarantees no `i64` underflow or overflow in `Money<Usd>` cents.
   - Exit state: `from'.balance = A - amount`, `to'.balance = B + amount`.
   - Sum preserved: `(A - amount) + (B + amount) == A + B` for all valid `Money<Usd>` inputs.

2. Non-Negative Balance Invariant (`must self.balance >= $0.00 USD` @ line 18):
   - Holds on `from` because `amount <= from.balance` (@ line 52) implies `from.balance - amount >= $0.00 USD`.
   - Holds on `to` because `to.balance >= $0.00 USD` (entry invariant) and `amount >= $0.00 USD` (@ line 51).

3. Typestate & Multi-Tenant Isolation:
   - `from` and `to` both carry `Account<Active>` and share rank-2 tenant brand `'t` (cross-tenant transfer statically impossible).
   - Sorted-key lock order (`id ASC`) prevents deadlock when `Account.transfer(a, b)` races `Account.transfer(b, a)`.
```

### 4.3 Example 2: Narrating a `MARCO` MUS Counterexample (`FAIL`)

Running `gift verify --explain Invoice.split`:

```text
✗ FALSIFIED (E-VER-SPEC-FALSIFIED) — Invoice.split (packages/billing/src/invoice.gift:88)

Why it failed (Minimal Unsatisfiable Subset — 2 conflicting constraints):
  • Line 82: `share = total.div_euclid(parts)` rounds down remainder cents.
  • Line 88: `spec conserves total` requires `sum(shares) == total` (exact cent conservation).

Concrete Counterexample (decoded from MARCO MUS):
  • Input `total` = $10.00 USD (`Money<Usd>.from_cents(1000)`)
  • Input `parts` = 3
  • Computed `shares` = [$3.33 USD, $3.33 USD, $3.33 USD] (333 cents × 3 = 999 cents)
  • Deficit = $0.01 USD (1 cent lost: `999 != 1000`)

Suggested Fix:
  Route the `total.rem_euclid(parts)` remainder (1 cent) to the first or last `share`
  using `Money<Usd>.split_exact(total, parts)` (already proven in `std.money`).

Reproducible Regression Test (`spec example`):
  spec example "repro_split_penny_loss" {
    let shares = Invoice.split(Money<Usd>.from_cents(1000), parts: 3)
    assert_eq(shares.sum(), Money<Usd>.from_cents(1000))
  }
```

### 4.4 CLI & IDE Surface Summary

| Interface | Command / Trigger | Output | Primary Consumer |
| :--- | :--- | :--- | :--- |
| **CLI Human Narration** | `gift verify --explain [target]` | Plain-language proof steps or `MARCO` MUS counterexample with `Money<C>` / `Decimal<S>` values | Human engineers, PR reviewers, auditors |
| **CLI Structured Narration** | `gift verify --explain --json` | `gift.diag.v1` NDJSON + structured `proof_steps` / `mus_explanation` | IDE hover cards, CI PR comment bots, AI agents |
| **Context Stub Export** | `gift context --gfi1 <pkg_or_file>` | `GFI1 v2` Section `0x0006` KV-cache-stable API + `spec` + `states` stubs | Autonomous coding agents, IDE copilots |
| **Interactive Hole TUI/CLI** | `gift decide list \| inspect \| resolve` | Finite-choice `[PASS]`/`[FAIL]` badges, `--inline` AST rewrite, or `--lock` `gift.decisions.toml` | Human + AI pair-programming workflow |
