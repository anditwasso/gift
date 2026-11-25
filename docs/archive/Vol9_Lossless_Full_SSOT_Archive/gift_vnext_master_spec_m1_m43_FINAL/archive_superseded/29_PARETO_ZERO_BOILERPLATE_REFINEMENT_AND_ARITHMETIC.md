# 29. Pareto-Optimal Zero-Boilerplate Refinement & Flow-Sensitive Arithmetic Discharge

> **Pure Gift v1.0 Design Specification — Milestone 35 (Zero Rust Implementation)**
>
> **Governing Directive:** *"顶层语法与表达力 形式化 帕累托最优 不惧一切复杂！"*
> (Top-level syntax, expressiveness, and formalization MUST be Pareto-optimal — push ALL complexity into the compiler and formal engine so the user surface stays effortlessly clean.)
>
> **Constitutional Invariants Preserved:**
> - **+0 Global Keywords** (frozen at exactly 30 global reserved words; Constitution Law #6)
> - **0 `@` Attributes** (`TokenKind::At` remains permanently deleted; Constitution Law #4)
> - **+0 LOC Wall 2 TCB & +0 New `GFC1 v2` Opcodes** (`{syn, sha2}` closed quarantine untouched; Constitution Law #12)
> - **100% SSOT Alignment** with M1–M34 (`04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`, `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `24_GOD_TIER_END_TO_END_MASTERPIECES_M33.md`).

---

## 1. The Pareto Frontier Diagnosis: Why Mandatory `+?` / `-?` Is Sub-Optimal

In M29–M34, Gift v1.0 eliminated silent integer wraparound and hidden arithmetic panics by introducing checked-propagate operators (`+?`, `-?`, `*?`, `/?`, `%?`) alongside transparent `Wrap<U>` / `Sat<U>` wrappers. While vastly safer than C/Rust release-wrap or Go silent overflow, **forcing `+?` / `-?` even when surrounding control flow, type refinements, or design invariants already mathematically prove overflow is impossible** creates a **double Pareto loss**:

1. **Ergonomic Noise & Error-Channel Contagion**:
   - Even immediately after `if src < amt { fail .InsufficientFunds }`, the developer was forced to write `src -? amt` and pollute `LedgerErr` with a dead `| Overflow` variant — or write awkward shims like `eur_nostro -? leg.bought catch _ => fail .InsufficientTreasury`.
   - Every caller up the stack inherited `! Overflow` noise for an error state that is mathematically unreachable.
2. **Formal Weakening (Runtime Catching vs. Static Proof)**:
   - `src -? amt` only asserts *"if subtraction ever overflows at runtime, return `Err(Overflow)`."* It leaves a dead branch in the control-flow graph and never proves to the auditor that overflow cannot happen.
   - Flow-sensitive proven `src - amt` asserts a **strictly stronger mathematical theorem**: *"under the active path conditions, type refinements, and `spec` invariants, `src - amt` is provably inside `[MIN, MAX]` for every reachable execution state — verified by Wall 2 `GFC1 v2`."*

| Paradigm | Representative Languages | Ergonomics | Overflow Safety | Formal Strength |
| :--- | :--- | :--- | :--- | :--- |
| **Silent Wrap / Debug-Panic** | C/C++ (UB/wrap), Go, Rust (`+`) | High | Unsafe in release / panics in debug | None |
| **Verbose Checked Methods** | Rust (`.checked_add()?`), Java (`Math.addExact`) | Low | Runtime error / exception | Runtime catch only |
| **Mandatory Checked Ops** | Gift M29–M34 (`+?`, `-?`, `*?`) | Medium | Runtime `! Overflow` | Runtime catch only |
| **Manual Proof Obligations** | LiquidHaskell, SPARK, Dafny | Medium-Low (annotations) | Static proof | Strong, high ceremony |
| **Gift v1.0 M35 (Pareto-Optimal)** | **Plain `+`/`-`/`*`/`/`/`%` (SMT-Discharged) + `+?` + `Wrap`/`Sat`** | **Maximal (plain math)** | **Static proof OR explicit `! Overflow`** | **Wall 2 `GFC1 v2` `Proven` + Zero Dead Errors** |

---

## 2. The 3-Tier Pareto-Optimal Arithmetic Surface

Gift v1.0 locks a strictly orthogonal **3-Tier Arithmetic Surface** across all numeric types (`I8..I128`, `Int`, `U8..U128`, `UInt`, `Decimal<S>`, `Money<C>`), adding **zero keywords** and **zero new operator symbols**:

### Tier 1: Plain `+`, `-`, `*`, `/`, `%` — Statically Proven Safe (Default)
- **Meaning**: Exact, overflow-free, division-by-zero-free arithmetic.
- **Zero Error Pollution**: Expression type is plain `T` (NOT `T ! Overflow` / `T ! DivByZero`).
- **Automatic Discharge**: `P1.0` / `P1.5` / `P6` automatically extracts the flow-sensitive path condition $\Phi$ from the surrounding program and discharges the exact bounds obligation via Tier 1 (`<2ms` Interval + `QF_IDL` SPFA) or Tier 2 (`cvc5`/`Z3` warm pool):
  - **If provable (`Unsat` of negated bounds VC)** $\rightarrow$ compiles to direct overflow-free machine/Rust-0 arithmetic backed by a Wall 2 `GFC1 v2` certificate, with **zero `! Overflow` noise** and **zero runtime overflow branches**.
  - **If NOT provable (`Sat` counterexample or budget cap)** $\rightarrow$ emits **`E-TYP-UNCHECKED-OVERFLOW`** with a concrete counterexample AND **two `MachineApplicable` Quick-Fixes**:
    1. **Fix (a) — SMT-Synthesized `when` Guard**: Inserts the exact minimal, self-safe `when` precondition (or `if` guard) synthesized by abductive bound projection.
    2. **Fix (b) — Switch to Checked-Propagate (`+?`, `-?`, `*?`, `/?`, `%?`)**: Rewrites the operator to its checked-propagate form (and updates the `! E` error channel if needed).
- **Special Rule inside `spec` Blocks**: Inside `spec` clauses (`must`, `forbid`, `conserves`, `property`, `forall`), plain `+`, `-`, `*` denote **exact mathematical integers $\mathbb{Z}$ / exact scaled rationals** — they never overflow and never require `+?` / `-?`.

### Tier 2: Checked-Propagate `+?`, `-?`, `*?`, `/?`, `%?` — Explicit Fallible Domain Arithmetic
- **Meaning**: Fallible arithmetic when overflow or division-by-zero is a **genuine runtime domain error** (e.g., unbounded external deposit `balance +? deposit`, untrusted user-supplied divisor `total /? count`).
- **Typing**: Produces `T ! Overflow` (for `+?`, `-?`, `*?`) or `T ! DivByZero` / `T ! NumErr` (for `/?`, `%?`), propagating cleanly through Gift's `-> T ! E` error channel or handled inline via `catch`.
- **Preserved ADR-004 Discipline**: Compound `+?=` remains banned; error propagation is always explicit at the call/expression site.

### Tier 3: Intentional `Wrap<U>` / `Sat<U>` — Explicit Modular & Saturating Arithmetic
- **Meaning**: Transparent nominal `opaque U` wrappers from `std.num` (`Wrap<U>`, `Sat<U>`) for domains where modular wraparound or clamping is the **desired mathematical specification**:
  - `Wrap<U>`: Exact $\bmod 2^W$ arithmetic on plain `+`, `-`, `*`, `<<`, `>>` (cryptographic primitives, SipHash/BLAKE3, ring-buffer cursors, deterministic PRNGs).
  - `Sat<U>`: Clamped arithmetic on `[U.MIN, U.MAX]` on plain `+`, `-`, `*` (telemetry counters, token-bucket rate limiters, audio/DSP gain, UI progress bars).
- **Verification**: Total and panic-free in Zone A; generates **zero** overflow VCs. Operators `+%` and `+|` remain permanently banned (ADR-004).

| Tier | Syntax | Domain Intent | Error Channel | Wall 2 VC Required? | Codegen (Zone A Rust-0) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **1 (Default)** | `a + b`, `a - b`, `a * b`, `a / b`, `a % b` | Overflow is **impossible** by domain logic | None (`T`) | **Yes** (`0x06 Farkas` / `0x08 EuclidScale` / `0x09 NonNegMul`) | Direct proven-safe arithmetic (`proven_add` / `wrapping_add` under Wall 2 cert) |
| **2 (Fallible)** | `a +? b`, `a -? b`, `a *? b`, `a /? b`, `a %? b` | Overflow is a **real runtime error** | `! Overflow` / `! DivByZero` | No (checked branch in `core_m0`) | `checked_add` $\rightarrow$ `CoreErr::Overflow` |
| **3 (Modular/Clamp)** | `Wrap<U>` / `Sat<U>` with `+`, `-`, `*` | Wrap or saturate **by specification** | None (`Wrap<U>` / `Sat<U>`) | No (total by definition) | `wrapping_*` / `saturating_*` |

---

## 3. Compiler & Formal-Engine Architecture (Flow-Sensitive Extraction, Discharge & Abduction)

To keep the user surface effortless while preserving `<30ms` LSP responsiveness and 100% Wall 2 soundness, arithmetic discharge is split into **four deterministic compiler stages** across `P1.0`, `P1.5`, `P6`, and Wall 2.

### 3.1 Formal Typing & Discharge Judgments (Core $\lambda_{\text{Gift}}$ v2 Extension)

Extending `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, the expression typing judgment carries a **flow-sensitive path-condition context** $\Phi$ (a conjunction of SSA-indexed linear/refinement predicates):

$$\Gamma; \Phi \vdash e : \tau \mid \varepsilon$$

For any plain arithmetic operator $\oplus \in \{+, -, *, /, \%\}$ on bounded numeric type $\tau \in \{\texttt{I}w, \texttt{U}w, \texttt{Decimal}\langle S\rangle, \texttt{Money}\langle C\rangle\}$ with mathematical domain $[\text{MIN}_\tau, \text{MAX}_\tau]$:

$$
\frac{
  \Gamma; \Phi \vdash e_1 : \tau \mid \varepsilon_1 \qquad
  \Gamma; \Phi \vdash e_2 : \tau \mid \varepsilon_2 \qquad
  \Gamma; \Phi \models_{\text{SMT}} \mathsf{SafeOp}_\tau(\oplus, \llbracket e_1 \rrbracket, \llbracket e_2 \rrbracket)
}{
  \Gamma; \Phi \vdash e_1 \oplus e_2 : \tau \mid \varepsilon_1 \cup \varepsilon_2
} \quad (\textsc{T-Arith-Proven})
$$

where the exact safety predicate $\mathsf{SafeOp}_\tau(\oplus, x, y)$ over mathematical integers $\mathbb{Z}$ (or scaled mantissas for `Decimal<S>` / `Money<C>`) is:

| Operator $\oplus$ | Exact Safety Predicate $\mathsf{SafeOp}_\tau(\oplus, x, y)$ | Notes |
| :--- | :--- | :--- |
| `+` | $\text{MIN}_\tau \le x +_{\mathbb{Z}} y \le \text{MAX}_\tau$ | Both lower & upper bounds checked |
| `-` | $\text{MIN}_\tau \le x -_{\mathbb{Z}} y \le \text{MAX}_\tau$ | Catches unsigned underflow ($x < y$) & signed underflow/overflow |
| `*` | $\text{MIN}_\tau \le x \cdot_{\mathbb{Z}} y \le \text{MAX}_\tau$ | Discharged via interval bounds, `0x09 NonNegMul`, or `0x08 EuclidScale` |
| `/` | $y \neq 0 \;\land\; (\text{signed}(\tau) \implies \neg(x = \text{MIN}_\tau \land y = -1))$ | Explicitly catches signed `MIN / -1` overflow |
| `%` | $y \neq 0 \;\land\; (\text{signed}(\tau) \implies \neg(x = \text{MIN}_\tau \land y = -1))$ | Matches Rust/LLVM trap-free remainder semantics |

### 3.2 Nine Automatic Sources of Path-Condition Context $\Phi$

`P1.0` lowers every function and `on` handler to SSA-versioned `M0-ANF` and populates $\Phi$ from **nine zero-ceremony sources**:

1. **Primitive & Refined Types**: Every binding `x: T` injects its base range ($\text{MIN}_T \le x_0 \le \text{MAX}_T$) plus any `type T = Base when P(self)` refinement predicate $P(x_0)$.
2. **Function / `on` / `init` `when` Preconditions**: `on transfer(...) when from != to` injects $from_0 \neq to_0$ into $\Phi$ at entry.
3. **Branch Guards & Diverging Early Returns**:
   - Inside `if c { B1 } else { B2 }`: `B1` receives $\Phi \land \llbracket c \rrbracket$; `B2` receives $\Phi \land \neg\llbracket c \rrbracket$.
   - If `B1` unconditionally diverges (`fail`, `return`, `break`, `continue`), the post-`if` continuation receives $\Phi \land \neg\llbracket c \rrbracket$! Thus `if src < amt { fail .InsufficientFunds }` automatically injects $src_0 \ge amt_0$ into every subsequent line.
4. **`match` Patterns, `when` Arm Guards & `is` Narrowing**: Each `match` arm receives the pattern's structural equalities plus its `when` guard and the negation of all preceding arms.
5. **Design `spec` Entry Invariants (Inductive Hypothesis)**: At entry to any `on` transition or `fn(var self)` on a `design D`, all `Proven` `spec` invariants (`must P by smt`, `conserves S by smt`) hold on the entry state `self_0` and are injected into $\Phi$. (Their preservation on `self_final` is verified at exit as usual.)
6. **Collection & Array Bounds**: `v: BoundedVec<T, N>` injects $0 \le \text{len}(v_0) \le N$; `a: [T; N]` injects $\text{len}(a_0) = N$; `m: BoundedMap<K, V, N>` injects $0 \le \text{len}(m_0) \le N$.
7. **Loop & `for` Induction Bounds**:
   - `for i in lo..hi` injects $lo \le i < hi$ (immediately proving `i + 1 <= hi` and `hi - i >= 1`).
   - `for x in vec` (auto-`BoundedFold` in Zone A) injects $0 \le idx < \text{len}(vec) \le N$.
   - `while c { ... }` injects $\llbracket c \rrbracket$ inside the loop body and $\neg\llbracket c \rrbracket$ after loop exit.
8. **Callee `spec` Postconditions (`GFI1 v2` Modular Summaries)**: Calling `let leg = FxQuote.convert(funded_usd, quote)?` injects `MoneyLaws`'s `Proven` postconditions (`leg.bought > 0`, `abs(leg.rounding_residual) <= half_ulp(Dst.SCALE)`, and the `0x08 EuclidScale` conservation identity) into $\Phi$.
9. **SSA Mutation Tracking (`var`)**: Reassigning `var x` creates a fresh SSA symbol $x_{k+1}$ bound to the RHS expression ($x_{k+1} = \llbracket \text{rhs} \rrbracket$); old constraints on $x_k$ remain valid for $x_k$ and never leak unsoundly onto $x_{k+1}$.

### 3.3 Two-Stage Discharge Pipeline (`P1.5` Fast-Path + `P6` Full SMT)

To ensure zero LSP stutter while maintaining full formal power:

| Stage | Pass | Engine | Budget (`gift.toml [limits.arith_discharge]`) | Expected Coverage | Role |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Stage 1** | `P1.5` (Sync LSP) | In-process `gift-verify::tier1` (`simplify.rs` + `Interval` + `idl.rs` SPFA) | `tier1_budget_ms = 2` (default) | **~85–92%** of all arithmetic sites | Discharges interval bounds, `src >= amt => src - amt >= 0`, `for i in 0..n => i + 1`, `U8 + U8` in `U16`, `BoundedVec` indices in `<0.1–0.8ms`. Emits unit-weight `0x06 Farkas` steps directly. |
| **Stage 2** | `P6` (Background / CLI) | Persistent warm `cvc5` / `Z3` SMT-LIB2 worker pool | `tier2_budget_ms = 50` (LSP) / `200` (CLI) | **~8–15%** remaining provable sites | Discharges multi-variable `QF_LIA` (e.g., `conserves` sum bounds `dst + src <= TOTAL_SUPPLY`), `0x08 EuclidScale` FX residuals, and `0x09 NonNegMul` / `0x0A PolyCone` products. Translates `cvc5` Alethe proofs to `GFC1 v2`. |
| **Stage 3** | `P6` (On `Sat` / Fail) | Abductive Guard Synthesizer + `MARCO` MUS | `abduction_budget_ms = 25` | Failed obligations only | Synthesizes concrete counterexample + **two `MachineApplicable` Quick-Fixes** for `E-TYP-UNCHECKED-OVERFLOW`. |

> **Zero Magic Numbers (Constitution Law #9)**: Every latency budget and clause cap (`tier1_budget_ms`, `tier2_budget_ms`, `abduction_budget_ms`, `abduction_max_clauses`) is a configurable Class 2 default in `gift.toml [limits.arith_discharge]`, never a hardcoded magic limit.

### 3.4 Abductive Synthesis of Self-Safe `MachineApplicable` Quick-Fixes

When `P6` fails to prove $\Phi \models \mathsf{SafeOp}_\tau(\oplus, e_1, e_2)$, it does **not** merely tell the user "might overflow." It synthesizes **two `MachineApplicable` fixes**, ensuring that **Fix (a)'s synthesized `when` guard is ITSELF guaranteed overflow-free**:

> **Critical Soundness Rule (Self-Safe Guard Invariant):**
> Never synthesize `when a + b <= I64.MAX` — evaluating `a + b` at runtime inside the guard would itself overflow! Every synthesized guard MUST satisfy $\Phi_{\text{entry}} \models \mathsf{SafeOp}_\tau(\text{guard})$.

| Failing Operation | Known Sign Context in $\Phi$ | Synthesized Self-Safe `when` Guard (Fix a) | Checked-Propagate Rewrite (Fix b) |
| :--- | :--- | :--- | :--- |
| `a + b` (unsigned or $a \ge 0 \land b \ge 0$) | $b \ge 0$ | `when a <= T.MAX - b` *(safe since $0 \le b \le T.\text{MAX}$)* | `a +? b` (adds `! Overflow`) |
| `a + b` (general signed) | Unknown signs | `when (b >= 0 && a <= T.MAX - b) \|\| (b < 0 && a >= T.MIN - b)` | `a +? b` (adds `! Overflow`) |
| `a - b` (unsigned or non-neg `Decimal`) | $a \ge 0 \land b \ge 0$ | `when a >= b` | `a -? b` (adds `! Overflow`) |
| `a - b` (general signed) | Unknown signs | `when (b >= 0 && a >= T.MIN + b) \|\| (b < 0 && a <= T.MAX + b)` | `a -? b` (adds `! Overflow`) |
| `a * b` ($a \ge 0 \land b \ge 0$) | $a \ge 0 \land b \ge 0$ | `when b == 0 \|\| a <= T.MAX / b` *(safe since short-circuit $b \neq 0$)* | `a *? b` (adds `! Overflow`) |
| `a / b` or `a % b` (unsigned) | $a \ge 0, b \ge 0$ | `when b != 0` | `a /? b` (adds `! DivByZero`) |
| `a / b` or `a % b` (signed) | Any | `when b != 0 && !(a == T.MIN && b == -1)` | `a /? b` (adds `! NumErr`) |

#### Upgraded `E-TYP-UNCHECKED-OVERFLOW` (`gift.diag.v1` JSON Payload)

Upgrading `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` §3 (`E-TYP-UNCHECKED-OVERFLOW`) from `MaybeIncorrect` to dual `MachineApplicable` fixes:

```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-UNCHECKED-OVERFLOW",
  "severity": "error",
  "pass": "P6",
  "title": "Unproven arithmetic overflow on `price + fee`",
  "message": "`price + fee` may exceed `Decimal<2>.MAX`; active path conditions only establish `price >= 0.00 && fee >= 0.00`.",
  "primary_span": {
    "file": "src/pricing.gift",
    "start_byte": 78,
    "end_byte": 89,
    "line": 3,
    "col": 3,
    "label": "overflow not discharged by Tier 1/2 SMT"
  },
  "secondary_spans": [
    {
      "file": "src/pricing.gift",
      "start_byte": 0,
      "end_byte": 62,
      "line": 1,
      "col": 1,
      "label": "no upper bound on `price` or `fee` in function signature"
    }
  ],
  "spec_immutable": false,
  "counterexample": {
    "price": "1701411834604692317316873037158841057.27",
    "fee": "0.01"
  },
  "quick_fixes": [
    {
      "id": "add_when_guard",
      "title": "Prove overflow impossible by adding synthesized `when` guard",
      "applicability": "MachineApplicable",
      "edits": [
        {
          "file": "src/pricing.gift",
          "start_byte": 62,
          "end_byte": 62,
          "replacement": " when price <= Decimal<2>.MAX - fee"
        }
      ]
    },
    {
      "id": "use_checked_propagate",
      "title": "Treat overflow as a runtime error using `+?` and `! Overflow`",
      "applicability": "MachineApplicable",
      "edits": [
        {
          "file": "src/pricing.gift",
          "start_byte": 50,
          "end_byte": 61,
          "replacement": "-> Decimal<2> ! Overflow"
        },
        {
          "file": "src/pricing.gift",
          "start_byte": 84,
          "end_byte": 85,
          "replacement": "+?"
        }
      ]
    }
  ],
  "help": "Choose Quick-Fix (a) to statically prove overflow impossible, or Quick-Fix (b) to propagate `! Overflow` at runtime. For intentional wrap/clamp, use `Wrap<U>` or `Sat<U>`.",
  "docs_url": "https://gift-lang.org/errors/E-TYP-UNCHECKED-OVERFLOW"
}
```

---

## 4. Before / After Production Code Comparisons

### 4.1 Case Study 1: `01_sharded_ledger.gift` (100% Arithmetic Noise Eliminated + `Overflow` Variant Deleted!)

#### BEFORE (M34 — Mandatory `+?` / `-?` with Dead `Overflow` Error Variant)

```gift
use std.{auth, db, decimal, outbox, observe}
type PosCents = Decimal<2> when self > 0.00
type LedgerErr = | SameAccount | NotFound | InsufficientFunds | Overflow // <-- NOISE!
type TransferErr = | ..LedgerErr | Auth(AuthErr) | Db(DbErr) | Outbox(OutboxErr)
type Receipt = | Posted(TxId, PosCents) | Duplicate(TxId)
effect LedgerOps = Auth + Db + Outbox + Observe

design Ledger(shard: ShardId) in Db {
  var balances: Map<AccountId, Decimal<2>>
  var applied: Set<TxId>
  on transfer(id: TxId, from: AccountId, to: AccountId, amt: PosCents)
    -> Receipt ! LedgerErr
    when from != to else .SameAccount {
    if !applied.insert(id) { return .Duplicate(id) }
    let (src, dst) = (balances[from] ?? fail .NotFound, balances[to] ?? fail .NotFound)
    if src < amt { fail .InsufficientFunds }
    balances[from] = src -? amt; balances[to] = dst +? amt // <-- 2 redundant checked ops!
    .Posted(id, amt)
  }
}

spec LedgerLaws on Ledger {
  conserves balances.values().sum() residual 0.00
  must balances.values().all(b => b >= 0.00)
  on transfer { must old(applied.contains(id)) ==> balances == old(balances) }
}
```

#### AFTER (M35 Pareto-Optimal — Plain `-` / `+`, Zero `Overflow`, Strictly Stronger Proof)

```gift
use std.{auth, db, decimal, outbox, observe}
type PosCents = Decimal<2> when self > 0.00
type LedgerErr = | SameAccount | NotFound | InsufficientFunds // Overflow PROVEN IMPOSSIBLE!
type TransferErr = | ..LedgerErr | Auth(AuthErr) | Db(DbErr) | Outbox(OutboxErr)
type Receipt = | Posted(TxId, PosCents) | Duplicate(TxId)
effect LedgerOps = Auth + Db + Outbox + Observe

design Ledger(shard: ShardId) in Db {
  var balances: Map<AccountId, Decimal<2>>
  var applied: Set<TxId>
  on transfer(id: TxId, from: AccountId, to: AccountId, amt: PosCents)
    -> Receipt ! LedgerErr
    when from != to else .SameAccount {
    if !applied.insert(id) { return .Duplicate(id) }
    let (src, dst) = (balances[from] ?? fail .NotFound, balances[to] ?? fail .NotFound)
    if src < amt { fail .InsufficientFunds }
    balances[from] = src - amt; balances[to] = dst + amt // <-- PROVEN SAFE by Tier 1/2!
    .Posted(id, amt)
  }
}

spec LedgerLaws on Ledger {
  conserves balances.values().sum() residual 0.00
  must balances.values().sum() <= Decimal<2>.MAX
  must balances.values().all(b => b >= 0.00)
  on transfer { must old(applied.contains(id)) ==> balances == old(balances) }
}
```

#### Exact Discharge Walkthrough for `01_sharded_ledger.gift`
1. **`src - amt`** (Tier 1 `P1.5`, `<0.1ms`):
   - From `LedgerLaws`: $0 \le src \le \text{MAX}$.
   - From `PosCents`: $amt > 0$.
   - From `if src < amt { fail .InsufficientFunds }` (diverging branch negation): $src \ge amt$.
   - Therefore $0 \le src - amt < src \le \text{MAX}$. Discharged by a 3-literal unit-weight `0x06 Farkas` proof!
2. **`dst + amt`** (Tier 2 `P6`, `<2ms` — **The Conservation Synergy Breakthrough**):
   - From `LedgerLaws`: $\forall b \in \text{balances.values()},\; b \ge 0$, and $\sum_{k} \text{balances}[k] \le \text{MAX}$.
   - From `when from != to`: $from$ and $to$ are distinct map keys, so $src + dst \le \sum_k \text{balances}[k] \le \text{MAX}$ (via `0x15 MapDelta` + non-negativity).
   - From `if src < amt { fail .InsufficientFunds }`: $amt \le src$.
   - Therefore $0 < dst + amt \le dst + src \le \text{MAX}$. **Overflow is mathematically impossible**, so `| Overflow` disappears from `LedgerErr` and `TransferErr`!

---

### 4.2 Case Study 2: Multi-Currency FX Treasury Escrow (`24_GOD_TIER_END_TO_END_MASTERPIECES_M33.md` Masterpiece 1)

#### BEFORE (M34 — 4 Checked Ops + 3 Redundant `catch _ => fail .InsufficientTreasury` Shims)

```gift
export design TreasuryBook(id: Str<16>) {
  var usd_nostro: Money<Usd> #1
  var eur_nostro: Money<Eur> #2
  var rounding_dust_eur: Decimal<8> #3

  fn apply_fx_leg(var self, leg: FxLeg<Usd, Eur>) -> Unit ! EscrowErr {
    if eur_nostro < leg.bought {
      fail .InsufficientTreasury
    }
    usd_nostro = usd_nostro +? leg.sold catch _ => fail .InsufficientTreasury
    eur_nostro = eur_nostro -? leg.bought catch _ => fail .InsufficientTreasury
    rounding_dust_eur = rounding_dust_eur +? leg.rounding_residual catch _ => fail .InsufficientTreasury
    ()
  }
}

export spec MultiCurrencyConservation {
  conserves sum(escrows, e => e.funded_usd -? e.refunded_usd) + book.usd_nostro by smt
  conserves sum(escrows, e => e.settled_eur) + book.eur_nostro by smt
}
```

#### AFTER (M35 Pareto-Optimal — 75–100% Noise Dropped, Zero `catch` Shims, Exact Domain Bounds)

```gift
export type TreasuryUsd = Money<Usd> when self >= Money.zero<Usd>() && self <= Money.from_minor<Usd>(100_000_000_000_000) // <= $1T
export type TreasuryEur = Money<Eur> when self >= Money.zero<Eur>() && self <= Money.from_minor<Eur>(100_000_000_000_000) // <= €1T
export type SettlementUsd = Money<Usd> when self > Money.zero<Usd>() && self <= Money.from_minor<Usd>(10_000_000_000_000)  // <= $100B
export type DustEur = Decimal<8> when self >= -1_000_000.00000000 && self <= 1_000_000.00000000

export design TreasuryBook(id: Str<16>) {
  var usd_nostro: TreasuryUsd #1
  var eur_nostro: TreasuryEur #2
  var rounding_dust_eur: DustEur #3

  fn apply_fx_leg(var self, leg: FxLeg<Usd, Eur>)
    -> Unit ! EscrowErr
    when usd_nostro <= TreasuryUsd.MAX - leg.sold
      && rounding_dust_eur <= DustEur.MAX - leg.rounding_residual
      && rounding_dust_eur >= DustEur.MIN - leg.rounding_residual {
    if eur_nostro < leg.bought {
      fail .InsufficientTreasury
    }
    usd_nostro = usd_nostro + leg.sold                   // PROVEN SAFE (Tier 1 <0.1ms)
    eur_nostro = eur_nostro - leg.bought                 // PROVEN SAFE (Tier 1 <0.1ms)
    rounding_dust_eur = rounding_dust_eur + leg.rounding_residual // PROVEN SAFE (0x08 EuclidScale)
    ()
  }
}

export spec MultiCurrencyConservation {
  conserves sum(escrows, e => e.funded_usd - e.refunded_usd) + book.usd_nostro by smt
  conserves sum(escrows, e => e.settled_eur) + book.eur_nostro by smt
}
```

*(Note: If `usd_nostro` hitting the `$1T` cap is considered a genuine runtime domain error rather than a caller precondition, the developer can keep `usd_nostro +? leg.sold` ONLY on that one line while still eliminating `eur_nostro -? leg.bought`, `rounding_dust_eur +? leg.rounding_residual`, and `e.funded_usd -? e.refunded_usd` — a **75% reduction** even without a `when` guard, and **100% reduction** with it!)*

### 4.3 Quantified Ergonomics & Proof-Strength Impact Summary

| Benchmark Program | M34 Checked Ops (`+?`/`-?`/`*?`) | M35 Checked Ops | Noise Reduction | Dead Error Variants / `catch` Shims Removed | Formal Strength Delta |
| :--- | :---: | :---: | :---: | :---: | :--- |
| `01_sharded_ledger.gift` | 2 (`-?`, `+?`) | **0** | **-100%** | `\| Overflow` deleted from `LedgerErr` & `TransferErr` | Runtime catch $\rightarrow$ **Wall 2 `Proven` impossibility** |
| FX Treasury Escrow (`Masterpiece 1`) | 4 (`+?`, `-?`, `+?`, `-?`) | **0** *(or 1 opt-in)* | **-75% to -100%** | 3 `catch _ => fail ...` shims eliminated | `0x08 EuclidScale` + `0x06 Farkas` `Proven` |
| HFT Order Book (`Masterpiece 5`) | 6 (`+?`, `-?`, `*?`) | **1** *(unbounded notional)* | **-83%** | 5 redundant checked branches removed from hot path | Sub-$\mu$s zero-branch proven arithmetic |
| Zone A `BoundedVec<T, N>` loops | 5 (`+?`, `-?`) | **0** | **-100%** | `! Overflow` removed from pure Zone A helpers | `0x07 SliceLen` + `0x11 CollBounds` `Proven` |

---

## 5. Formal Soundness & Wall 2 `GFC1 v2` Proof Architecture (+0 LOC TCB)

### 5.1 SSOT Opcode Reconciliation Note

Per `04_WALL2_WIRE_CRYPTO_REGISTRY.md` §1 and `ADR-014` (Universe Closure #1), the canonical `GFC1 v2` opcode table assigns:
- `0x01 Input`, `0x02 Rup`, `0x03 EqChain`, `0x04 AdtInj`, `0x05 AdtDisj`, **`0x06 Farkas`** (checked `I256` `[u64; 4]`), **`0x07 SliceLen`**, **`0x08 EuclidScale`**, **`0x09 NonNegMul`**, `0x0A PolyCone`, `0x0B IntervalCert`, `0x10..0x18` (`CollBounds`, `MapDelta`, etc.), `0x19 SlabUndoInv`.
*(Note: `Farkas` is canonically **`0x06`** in `GFC1 v2`, while `0x04` is `AdtInj`. All proof obligations below emit canonical `0x06 Farkas` + `0x08 EuclidScale` / `0x07 SliceLen` / `0x09 NonNegMul` / `0x15 MapDelta`, preserving 100% zero-drift SSOT alignment and **+0 LOC Wall 2 TCB**.)*

### 5.2 Theorem 1 (Flow-Sensitive Arithmetic Soundness)

**Theorem (End-to-End Overflow Freedom):**
Let $f$ be a Gift function or `on` handler lowered to Zone A Rust-0 `syn::ItemFn` $f_{\text{rs}}$ with `GFC1 v2` certificate $\pi$. If Wall 2 `gift-verifier` accepts `verify_bundle(f_rs, pi) == Ok(Proven)`, then:
1. Every plain arithmetic expression $e_1 \oplus e_2$ in $f$ has its exact bounds VC $\Phi_e \implies \mathsf{SafeOp}_\tau(\oplus, e_1, e_2)$ extracted deterministically by Wall 2's `ExtractVC(syn::ItemFn)` and bound via `ast_fn_sha256` and `vc_sha256`.
2. For every concrete reachable execution state $\sigma$ satisfying $f$'s preconditions and design invariants, $\llbracket e_1 \rrbracket_\sigma \oplus_{\mathbb{Z}} \llbracket e_2 \rrbracket_\sigma \in [\text{MIN}_\tau, \text{MAX}_\tau]$ (and $\llbracket e_2 \rrbracket_\sigma \neq 0$ for `/`, `%`).
3. Consequently, the lowered Rust-0 arithmetic operation is bit-for-bit observationally equivalent to mathematical $\mathbb{Z}$ / scaled exact arithmetic, with zero panics, zero silent wraparound, and zero `unsafe` code.

### 5.3 Exact `GFC1 v2` Proof Traces (Using Existing Opcodes Only)

#### Trace 1: `src - amt` in `01_sharded_ledger.gift` (`0x01 Input` + `0x06 Farkas`)
- **Negated VC (Upper & Lower Bounds)**:
  - Lower-bound refutation: Assume $src \ge amt$ (`Input #1`: $amt - src \le 0$) and negated safety $src - amt < 0$ (`Input #2`: $src - amt \le -1$, scaled in integer cents).
  - **`0x06 Farkas`** with unit weights $\lambda_1 = 1, \lambda_2 = 1$:
    $$1 \cdot (amt - src) + 1 \cdot (src - amt) \le 0 + (-1) \implies 0 \le -1 \quad (\bot)$$
  - Upper-bound refutation: Assume $src \le \text{MAX}$ (`Input #3`), $amt \ge 1$ (`Input #4`: $-amt \le -1$), and negated safety $src - amt > \text{MAX}$ (`Input #5`: $\text{MAX} - src + amt \le -1$).
  - **`0x06 Farkas`** with unit weights $\lambda_3 = 1, \lambda_4 = 1, \lambda_5 = 1$:
    $$(src - \text{MAX}) + (-amt) + (\text{MAX} - src + amt) \le 0 + (-1) + (-1) \implies 0 \le -2 \quad (\bot)$$
- **Wall 2 Cost**: 2 `0x06 Farkas` steps in checked `I256`, `<10 µs` verification, **+0 LOC Wall 2 TCB**.

#### Trace 2: `rounding_dust_eur + leg.rounding_residual` in FX Escrow (`0x08 EuclidScale` + `0x06 Farkas`)
- **`0x08 EuclidScale`** (from `FxQuote.convert` postcondition): Establishes exact integer residual bound $|r| \le 500{,}000$ (i.e., $0.00500000$ EUR in `Decimal<8>` minor units: $r \le 500{,}000$ and $-r \le 500{,}000$).
- **Inputs**: `DustEur` invariant $-10^{14} \le dust \le 10^{14}$ (`Input #1, #2`), plus `when` guard $dust \le 10^{14} - r$ (`Input #3`), plus negated overflow $dust + r \ge 10^{14} + 1$ (`Input #4`).
- **`0x06 Farkas`** combines `Input #3` ($dust + r - 10^{14} \le 0$) and `Input #4` ($10^{14} - dust - r \le -1$) $\implies 0 \le -1\; (\bot)$.
- **Wall 2 Cost**: 1 `0x08 EuclidScale` + 1 `0x06 Farkas` step, **+0 LOC Wall 2 TCB**.

#### Trace 3: `qty * price` Bounded Product (`0x09 NonNegMul` + `0x06 Farkas`)
- Given `0 <= qty <= 10_000` and `0 <= price <= 100_000`:
  - **`0x09 NonNegMul`** applied to $(10{,}000 - qty) \ge 0$ and $price \ge 0$ yields $10{,}000 \cdot price - qty \cdot price \ge 0$.
  - **`0x06 Farkas`** combines with $price \le 100{,}000$ (weight $10{,}000$) and negated overflow $qty \cdot price \ge 10^9 + 1$ $\implies 0 \le -1\; (\bot)$.

#### Trace 4: `i + 1` in `BoundedVec<T, N>` Loop (`0x07 SliceLen` + `0x11 CollBounds` + `0x06 Farkas`)
- **`0x07 SliceLen`** + **`0x11 CollBounds`**: $0 \le \text{len}(v) \le N < \text{UInt.MAX}$.
- Loop guard: $0 \le i \le \text{len}(v) - 1$.
- **`0x06 Farkas`** refutes $i + 1 > \text{UInt.MAX}$ in 1 step $\implies 0 \le -1\; (\bot)$.

### 5.4 Defense-in-Depth: Wall 2 AST Verification of Lowered Rust-0 (`#![forbid(unsafe_code)]`)

In Zone A `core_m0`, all generated Rust-0 code obeys `#![forbid(unsafe_code)]` and `#![deny(clippy::arithmetic_side_effects)]`:
- **How Proven Arithmetic Lowers**: P7 lowers every proven-safe `a + b` to a thin, `#![no_std]`, zero-`unsafe` helper in `gift_core_axioms::proven::{proven_add, proven_sub, proven_mul, proven_div, proven_rem}` (implemented internally via `wrapping_add` / `wrapping_sub` / `wrapping_mul`, or guarded division).
- **How Wall 2 Prevents Codegen Cheating**: Wall 2's `ExtractVC(syn::ItemFn)` **recognizes every call to `proven_*` in the generated Rust-0 AST and unconditionally emits the corresponding $\mathsf{SafeOp}_\tau$ VC** into `vc_sha256`. Even if P1/P6/P7 had a compiler bug and emitted `proven_add(a, b)` without a valid proof, Wall 2 immediately rejects the bundle (`E-TCB-UNPROVEN-ARITH`).
- **Wall 2 TCB Delta**: **+0 LOC** in the proof checker kernel, **+0 opcodes**, **+0 crates** (`{syn, sha2}` remains strictly closed).

---

## 6. Adversarial Edge Cases & Anti-Footgun Locks

| Edge Case | Potential Footgun | M35 Locked Defense |
| :--- | :--- | :--- |
| **1. Signed `MIN / -1` & `MIN % -1`** | Guarding only `b != 0` still traps on `I64.MIN / -1` (overflows `I64.MAX`). | $\mathsf{SafeOp}$ for signed `/` and `%` unconditionally includes $\neg(a = \text{MIN} \land b = -1)$; Fix (a) synthesizes `when b != 0 && !(a == I64.MIN && b == -1)`. |
| **2. Self-Overflowing Quick-Fix Guards** | Synthesizing `when a + b <= MAX` causes runtime overflow while evaluating the guard itself! | Abductive synthesizer is restricted to **self-safe algebraic forms** (`a <= MAX - b` when $b \ge 0$; `b == 0 \|\| a <= MAX / b` for `*`), verified by `P1.5` before emitting the Quick-Fix. |
| **3. Map Aliasing (`from == to`)** | Without `from != to`, `dst + src = 2 * src`, which is NOT bounded by `balances.values().sum()`. | `0x15 MapDelta` explicitly requires $k_1 \neq k_2$ to deduce $m[k_1] + m[k_2] \le \sum m$; omitting `when from != to` causes `P6` to reject `dst + amt` with a counterexample where `from == to` and `src == MAX`. |
| **4. Stale Bounds After `var` Mutation** | Checking `if x < 100` then mutating `x = y` must NOT let `x + 1` use the stale `x < 100` bound. | `P1.0` SSA-versions every `var` write ($x_0 \to x_1$); path conditions on $x_0$ never apply to $x_1$. |
| **5. Cross-Crate Modular Verification** | Calling a helper in another crate shouldn't require re-verifying the callee body. | Refined types (`type PosCents = ...`) and `when` / `spec` postconditions are serialized in `GFI1 v2` (`0x0003 CONTRACTS` section), enabling $O(1)$ modular path-condition injection. |
| **6. `spec` Mathematical Arithmetic** | Writing `e.funded_usd -? e.refunded_usd` inside a `spec` mixes runtime error syntax into math logic. | Inside `spec` blocks, `+`, `-`, `*` are pure $\mathbb{Z}$ / exact scaled math; `+?`/`-?` inside `spec` emits a clean `W-SPEC-REDUNDANT-CHECKED-OP` Quick-Fix to simplify to `+`/`-`. |

---

## 7. Architecture Decision Record (`ADR-043`) & 25-Point Constitution Audit

### `ADR-043`: Flow-Sensitive SMT-Discharged Plain Arithmetic (`+`, `-`, `*`, `/`, `%`) with Dual `MachineApplicable` Quick-Fixes

- **Status**: Locked (Milestone 35)
- **Affected Passes & Crates**: `P1.0` (`gift-check` SSA path extractor), `P1.5` (`gift-verify::tier1`), `P6` (`gift-verify::tier2` + abductive synthesizer), `P7` (`gift-codegen` `proven_*` lowering), `gift-lsp` (`gift.diag.v1` dual quick-fixes).
- **Rejected Alternatives**:
  1. *Keep Mandatory `+?`/`-?` Everywhere (M29–M34 status quo)*: Rejected — forces dead `! Overflow` error variants and `catch` shims even when `when` guards, `if` checks, or `conserves` laws already prove overflow impossible; formally weaker (catches at runtime instead of proving impossible).
  2. *Default to Arbitrary-Precision `BigInt`*: Rejected — violates Zone A zero-`alloc`, `#![no_std]`, and sub-$\mu$s HFT deterministic latency guarantees.
  3. *Silent Wrap or Silent Saturation on Plain `+`*: Rejected — violates ADR-004 Financial Exactness (turns overflow into silently forged money).
- **Locked Decision**: Plain `+`, `-`, `*`, `/`, `%` are **statically proven overflow-free** via flow-sensitive Tier 1 (`<2ms`) / Tier 2 SMT discharge backed by Wall 2 `GFC1 v2` (`0x06 Farkas`, `0x08 EuclidScale`, `0x09 NonNegMul`, `0x07 SliceLen`, `0x11 CollBounds`, `0x15 MapDelta`); unproven sites emit `E-TYP-UNCHECKED-OVERFLOW` with dual `MachineApplicable` Quick-Fixes (synthesized self-safe `when` guard vs. `+?`). Explicit `+?`/`-?`/`*?`/`/?`/`%?` remain for genuine runtime domain errors; `Wrap<U>`/`Sat<U>` remain for intentional modular/saturating math.

### 25-Point Supreme Audit Constitution Check

| Constitution Law | Compliance Verification |
| :--- | :--- |
| **Law #1 (Zero-Fear-of-Backend-Complexity)** | Pushes SSA path-condition extraction, Tier 1/2 SMT discharge, and abductive self-safe guard synthesis into `P1.0`/`P1.5`/`P6` so user code uses plain `+`/`-`/`*` with zero boilerplate. |
| **Law #4 (Zero-`@`) & Law #6 (30-Keyword Freeze)** | **0** `@` attributes, **+0** global keywords, **+0** new operator tokens. |
| **Law #9 (Zero Magic Numbers)** | All solver & abduction budgets live in `gift.toml [limits.arith_discharge]`. |
| **Law #12 (Dual-Wall & `{syn, sha2}` Hygiene)** | **+0 LOC Wall 2 TCB**, **+0 new `GFC1 v2` opcodes**, `{syn, sha2}` quarantine 100% preserved. |
| **Law #14 (3-Zone Isolation) & Law #20 (Financial Exactness)** | Zero-`alloc`, zero-`unsafe` Zone A `core_m0`; exact `Decimal<S>` / `Money<C>` `0x08 EuclidScale` conservation preserved. |
| **Law #23 (Human-AI Synergy & Diagnostics)** | `E-TYP-UNCHECKED-OVERFLOW` upgraded to dual `MachineApplicable` Quick-Fixes with concrete counterexample in `gift.diag.v1`. |
| **Law #25 (100% Zero-Drift SSOT)** | Reconciles `0x06 Farkas` vs `0x04 AdtInj` canonically against `04_WALL2_WIRE_CRYPTO_REGISTRY.md` and `ADR-014`. |
