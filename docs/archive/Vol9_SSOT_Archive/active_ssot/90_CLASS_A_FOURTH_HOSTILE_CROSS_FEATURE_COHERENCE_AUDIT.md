# 90. Gift v1.0 — Fourth-Round Ruthless Hostile Cross-Feature Collision & Self-Consistency Audit (Class A27: Full A1–A26 Closure)

> **Status:** FROZEN v1.0 IRREVERSIBLE AUDIT LOCK (`Class A — A27`, Milestone 41)
> **Mode:** PURE DESIGN ONLY (Zero Rust implementation code; specification-level formal soundness, grammar, ABI, and SemVer closure)
> **Scope:** Exhaustive adversarial cross-feature collision audit across **ALL 26 Class A Irreversible Locks** (`M39 A1–A8` Docs `64_–72_` + `M40 A9–A18` Docs `73_–81_` + `M41 A19–A26` Docs `82_–89_`)
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)
> **Grammar & TCB Invariants:** `169` closed LL(2)/$O(N)$ EBNF productions (`+0`), `30` global keywords (`+0`), `0` `@` tokens (`E-LEX-NO-AT`), `+0` LOC Wall 2 `gift-verifier` TCB

---

## 0. Executive Audit Verdict & 6-Expert Adversarial Panel Charter

Before declaring Gift v1.0's **Class A (Irreversible Surface, Type System, Semantics, Wire & ABI)** boundary permanently sealed, an adversarial **6-expert PL & Formal-Methods Red-Team Panel** was convened to attack the *intersections* of all 26 Class A locks (`A1–A26`). Individual features can each be locally sound yet still produce catastrophic soundness holes, ABI undefined behavior, SMT/runtime divergence, SemVer lies, or parser ambiguities when composed together.

### 0.1 The 6-Expert Adversarial Panel

| Panel Seat | Domain Specialization | Primary Attack Surface |
| :--- | :--- | :--- |
| **Expert 1 (Type Theory & Subtyping)** | Bottom types, variance, existential Skolems, row polymorphism, flow-sensitive narrowing | Collisions 1, 5, 7 |
| **Expert 2 (Memory, Ownership & Concurrency)** | MVS-2A `var` borrows, escaping closures, `PersistedCps`, `parallel`/`race`, partial moves | Collisions 2, 7, 8 |
| **Expert 3 (SMT, Verification & Numerics)** | `TotalF64`/`FiniteF64`, `QF_FP` vs `QF_BV`, `Decimal<S>`/`Money<C>`, `P3.75 const let`, `BoundedFold` | Collisions 3, 4, 8 |
| **Expert 4 (Lexing, Grammar & Unicode Security)** | 169-prod LL(2) EBNF, `InterpStr`, byte/raw literals, CVE-2021-42574 Trojan Source Bidi | Collision 10 |
| **Expert 5 (ABI, FFI & Runtime Systems)** | `extern "c"` `FfiSafe`, ZST layout, `T?` niche optimization, Zone C panic/unwind firewall | Collision 6 |
| **Expert 6 (Ecosystem Evolution & SemVer)** | `GFI1 v2` mechanical `gift check --semver`, HOF row polymorphism, record defaults (`..`), `export use` | Collisions 5, 7, 9 |

### 0.2 Master 10-Collision Executive Scorecard

| # | Cross-Feature Collision Zone | Interacting Class A Locks | Severity Found | Verdict | Surgical Lock ID | New Keywords / Wall 2 LOC |
| :---: | :--- | :--- | :---: | :---: | :---: | :---: |
| **1** | `Never` ($\bot$) × `on_err` / `defer` / `match` exhaustiveness / `\|>` pipelines | A1, A6a, A9, A11, A14 | **HIGH** | **PATCHED** | `LOCK-A27-C1` | `+0` / `+0` |
| **2** | Non-escaping `var` closure capture × `parallel` / `race` / `PersistedCps` suspension | A1, A6b, A12, A19–A20 | **CRITICAL** | **PATCHED** | `LOCK-A27-C2` | `+0` / `+0` |
| **3** | `TotalF64` (`NaN` quarantine) × `spec` SMT encoding × `GFI1` wire (`-0.0` vs `+0.0`) | A6c, A10, A15, A21 | **CRITICAL** | **PATCHED** | `LOCK-A27-C3` | `+0` / `+0` |
| **4** | `P3.75 const let` × `Decimal` / `Money` rounding × `Str<N>` / `BoundedVec<T, N>` indices | A3, A10, A13, A22 | **HIGH** | **PATCHED** | `LOCK-A27-C4` | `+0` / `+0` |
| **5** | Implicit HOF `! ..E with ..Eff` polymorphism × `gift check --semver` compatibility | A1, A5, A15, A23 | **HIGH** | **PATCHED** | `LOCK-A27-C5` | `+0` / `+0` |
| **6** | `extern "c"` `FfiSafe` × ZSTs (`TenantCap`, `()`) × `T?` niche layout × Zone C panic firewall | A6a, A11, A16, A24 | **CRITICAL** | **PATCHED** | `LOCK-A27-C6` | `+0` / `+0` |
| **7** | `Design<*>` existential Skolems × `match` narrowing × `var` invariance × `export use` | A5, A6a, A14, A25 | **HIGH** | **SEALED + PATCHED** | `LOCK-A27-C7` | `+0` / `+0` |
| **8** | `PatOr` bindings × `when` guards × partial moves × `for` auto-`BoundedFold` in Zone A | A6c, A9, A11, A14 | **HIGH** | **SEALED + PATCHED** | `LOCK-A27-C8` | `+0` / `+0` |
| **9** | Record defaults (`..`) × SemVer adding a defaulted field (named vs spread vs destructure) | A4, A14, A15, A23 | **CRITICAL** | **PATCHED** | `LOCK-A27-C9` | `+0` / `+0` |
| **10** | `b"..."` / `r"..."` / `"""..."""` / `{expr:.2}` × Trojan Source Bidi × 169-prod LL(2) EBNF | A1, A2, A3, A17, A26 | **HIGH** | **PATCHED** | `LOCK-A27-C10` | `+0` / `+0` |

**Headline Outcome:** Out of 10 hostile multi-feature intersections, the panel uncovered **4 critical** and **6 high-severity** subtle seam hazards that would have survived single-feature reviews. Every single hazard is closed cleanly via **10 surgical compiler/wire/lexer locks (`LOCK-A27-C1`..`LOCK-A27-C10`)** requiring **`+0` global keywords**, **`+0` EBNF productions** (frozen at `169`), **`+0` `@` tokens**, and **`+0` LOC Wall 2 `gift-verifier` TCB**.

---

## 1. Collision 1: `Never` ($\bot$) × `on_err` / `defer` / `match` Exhaustiveness / `|>` Pipelines

- **Lead Attackers:** Expert 1 (Type Theory) & Expert 2 (Control-Flow Semantics)
- **Interacting Locks:** `64_` (A1 `|>` pipelines), `69_` (A6a `Never <: T`), `73_` (A9 left-to-right eval & LIFO `on_err`/`defer`), `75_` (A11 `Never` & control-flow totality), `78_` (A14 Maranget exhaustiveness)

### 1.1 Attack / Counterexample

Three distinct control-flow collisions emerge when `Never` ($\bot$) interacts with cleanup scopes, pipelines, and uninhabited products:

```gift
// Attack 1A: Divergence hijacking inside on_err / defer
fn charge_card(id: OrderId) -> Receipt ! PayErr with Db {
  let lease = Db.acquire_lease(id)?
  defer {
    // What if a defer/on_err block executes `return` or `fail`?
    // Does it swallow PayErr, skip outer defers, or type-check as Unit via Never <: Unit?
    if lease.expired { return Receipt.dummy() }
  }
  on_err {
    // Masks the original PayErr with a different failure or breaks out of an outer loop!
    fail PayErr.Timeout
  }
  Db.charge(lease)?
}

// Attack 1B: Never inside a pipeline |> with side-effecting later stages
fn pipe_diverge(flag: Bool) -> Int ! AppErr {
  let x = (if flag { return 0 } else { fail AppErr.Bad })
    |> log_and_inc   // Never <: Int, so this type-checks! Does log_and_inc run?
    |> double        // And does on_err fire on `return 0` vs `fail AppErr.Bad`?
  x
}

// Attack 1C: Uninhabited product / Result<Never, E> exhaustiveness + guard reachability
fn unwrap_err(res: Result<Never, PayErr>) -> PayErr {
  match res {
    .Err(e) => e
    // Is omitting .Ok(_) exhaustive because Never is uninhabited?
    // What if a tuple is (Never, Bool) inside an outer Option<(Never, Bool)>?
  }
}
```

### 1.2 Root-Cause Analysis

1. **Cleanup Hijacking (`Attack 1A`):** Because `[S-BOT]` permits `Never <: Unit` (`75_` §1.1), a naive type-checker accepts `return expr`, `break`, `continue`, or `?` inside a `defer { ... }` or `on_err { ... }` block (which expects `Unit`). At runtime, that non-local jump would **silently overwrite** an in-flight `Fail(e)` or `Cancel` outcome, violating Recovery Law `R2` (no silent failure/cancel loss) and skipping outer LIFO `defer` frames.
2. **Pipeline Evaluation & Cleanup Trigger Matrix (`Attack 1B`):** Under `73_` (strict left-to-right), `e1 |> f |> g` desugars to `g(f(e1))`, where `e1` is evaluated first. Because `e1 : Never`, `f` and `g` are dead code (`W-SYN-UNREACHABLE`). However, a specification gap existed on whether `on_err` triggers on normal `return` (answer: **NO** — only on `Fail(e)` and `Cancel`, never on `Ok` return or `break`/`continue`), while `defer` triggers on `Ok`, `Fail`, and `Cancel` (and **never** on `Halt`, where only Zone C `QuarantineGuard`/`zeroize` runs).
3. **Uninhabited Product Collapse (`Attack 1C`):** `78_` locks Maranget exhaustiveness for enums, and `75_` defines `Never` as empty sum `|`, but the inductive **uninhabitedness predicate $\text{Uninhabited}(\tau)$** for records, tuples, and enum payloads (`Ok(Never)`, `(Never, T)`, `{ a: Never, b: Int }`) must be explicitly wired into Maranget's column specialization so `.Ok(_)` is provably unreachable without requiring a dummy arm.

### 1.3 Verdict

**PATCHED** (`LOCK-A27-C1`)

### 1.4 Exact Surgical Rule (`LOCK-A27-C1`)

1. **Cleanup-Block Non-Local Control Fence (`P1.0`, `E-SYN-CONTROL-CROSSES-BOUNDARY`):**
   - `defer { body }` and `on_err { body }` are **hard non-local control-flow boundaries** (identical to closure boundaries in `75_` §4).
   - `return`, `break` (targeting an outer loop), `continue` (targeting an outer loop), `fail`, and `?` are **statically forbidden** from escaping `defer` or `on_err` (`E-SYN-CONTROL-CROSSES-BOUNDARY`).
   - Internal `while` loops *inside* a `defer`/`on_err` block may `break`/`continue` locally, and fallible cleanup calls must be handled locally (e.g., `catch` / `??` / logged best-effort).
   - **4-Way Outcome Cleanup Matrix:**
     - `Ok` (`return` / block completion / `break` / `continue`): runs `defer` (LIFO); skips `on_err`.
     - `Fail(e)`: runs `on_err` and `defer` interleaved in strict reverse registration order (LIFO).
     - `Cancel`: runs `on_err` and `defer` interleaved in strict reverse registration order (LIFO).
     - `Halt`: aborts task immediately without running user `defer`/`on_err`; only runtime `QuarantineGuard` / `zeroize` executes.
2. **Pipeline `Never` Short-Circuit (`P1.0` + `P2.0`):**
   - In `e |> f(args)`, if `e : Never`, the entire pipeline has type `Never`, `f` and all downstream stages are marked unreachable (`W-SYN-UNREACHABLE`), and `P2.0` MemIR elides downstream call frames completely.
3. **Inductive Uninhabitedness in Maranget Exhaustiveness (`P1.0`):**
   - Define $\text{Uninhabited}(\tau)$ inductively:
     - $\text{Uninhabited}(\text{Never}) = \text{true}$
     - $\text{Uninhabited}((\tau_1, \dots, \tau_n)) = \bigvee_i \text{Uninhabited}(\tau_i)$
     - $\text{Uninhabited}(\{ f_i : \tau_i \}) = \bigvee_i \text{Uninhabited}(\tau_i)$
     - $\text{Uninhabited}(E) = \bigwedge_{c \in \text{ctors}(E)} \text{Uninhabited}(\text{payload}(c))$
   - Maranget's `is_useful` prunes any constructor arm whose payload satisfies $\text{Uninhabited}(\tau)$ (provided the scrutinee is a valid initialized value, not behind an unverified FFI boundary). Thus `match res: Result<Never, PayErr> { .Err(e) => e }` is **100% exhaustive**; writing `.Ok(_)` emits `W-TYP-UNREACHABLE-ARM`.
- **Deltas:** `+0` global keywords, `+0` EBNF productions, `+0` LOC Wall 2 TCB.

---

## 2. Collision 2: Non-Escaping `var` Closure Capture × `parallel` / `race` / `PersistedCps` Suspension Points

- **Lead Attackers:** Expert 2 (Memory & Concurrency) & Expert 1 (Type Theory)
- **Interacting Locks:** `64_` (A1 implicit `with ..Eff`), `70_` (A6b `PersistedCps` × `parallel`/`race`/`compensate`), `76_` (A12 dual-discipline closure capture)

### 2.1 Attack / Counterexample

`76_` bans `var` capture in escaping closures (`E-MVS-VAR-ESCAPE`) and bans shared `var` capture across `parallel`/`race` (`E-MVS-PARALLEL-VAR-RACE`). **However**, consider a **non-escaping** closure passed to an effect-polymorphic HOF inside a durable `PersistedCps` workflow:

```gift
// HOF in stdlib: non-escaping callback `f`, polymorphic in ..Eff
export fn retry_three<T>(f: fn() -> T ! ..E with ..Eff) -> T ! ..E with ..Eff {
  // calls f() synchronously on stack; f never escapes retry_three!
  ...
}

// Attack 2A: Non-escaping `var` capture + implicit `PersistedCps` suspension!
fn workflow_order(id: OrderId) -> Receipt ! OrderErr with PersistedCps, Payment {
  var attempts: U32 = 0
  // `f` is non-escaping AND only called sequentially (no parallel/race),
  // so 76_'s escape check and parallel-race check BOTH pass!
  // YET `Payment.await_webhook(id)` suspends the PersistedCps state machine
  // and serializes the active stack frame into GSP2!
  retry_three(() => {
    attempts = attempts + 1
    Payment.await_webhook(id)?   // <--- SUSPENSION POINT holding `&mut attempts`!
  })
}
```

### 2.2 Root-Cause Analysis

This is a **CRITICAL** cross-feature soundness collision between **A1** (implicit `with ..Eff` polymorphism), **A6b** (`PersistedCps` `GSP2` frame serialization), and **A12** (non-escaping `var` borrow capture):
- In `76_`, a non-escaping closure capturing `var attempts` lowers to a stack-bound Rust `&mut u32` borrow inside the closure environment struct.
- In `70_`, a `PersistedCps` suspension point (`yield` / durable `await`) must serialize the entire live continuation frame into a deterministic, relocatable `GSP2` binary snapshot (`CpsFrame`), persist it to durable storage, tear down the OS stack, and resume later on a *different* machine/process!
- A raw stack `&mut u32` pointing into the caller's stack frame (`attempts`) **cannot be serialized into `GSP2`** and would become a dangling self-referential pointer on resume!
- Meanwhile, `parallel` / `race` concurrent `var` capture is already blocked by `E-MVS-PARALLEL-VAR-RACE` (`76_` §3.2), and escaping `var` capture is blocked by `E-MVS-VAR-ESCAPE` (`76_` §2.2) — only the **non-escaping `var` × `PersistedCps` suspension** intersection slipped between the two locks!

### 2.3 Verdict

**PATCHED** (`LOCK-A27-C2`)

### 2.4 Exact Surgical Rule (`LOCK-A27-C2`)

1. **No Stack `var` Borrow Across `PersistedCps` Suspension (`P2.0`, `E-MVS-VAR-ACROSS-SUSPEND`):**
   - Define the **Suspendable Effect Predicate** $\text{MaySuspend}(\text{Eff}) \iff \text{PersistedCps} \in \text{Eff} \lor \text{Suspend} \in \text{Eff}$ (checked after `P1.0` instantiates every implicit `..Eff` row variable).
   - **Rule `[CPS-NO-VAR-BORROW]`:** A closure environment capturing any outer `var` binding by borrow (`CaptureMode::VarBorrow`) is **statically forbidden** from having $\text{MaySuspend}(\text{Eff}_{\text{closure}})$!
   - If a non-escaping closure captures `var x` and its body (directly or via an instantiated `..Eff` call) performs a `PersistedCps` suspension, `P2.0` emits **`E-MVS-VAR-ACROSS-SUSPEND`** with a `MachineApplicable` refactor hint: either move the mutable variable into the `PersistedCps` workflow's own local loop (e.g., `for attempt in 0..3 { ... }` where `P4` lifts `attempt` cleanly into the `GSP2` state enum) or thread the state functionally `(state => (next_state, res))`.
2. **Reinforced `parallel` / `race` × `var` Closure Rule (Confirmed SEALED):**
   - Any branch of `parallel { ... }` or `race { ... }` is an **asynchronous fork boundary** (`70_`, `76_`): capturing any outer `var` binding (even in only *one* branch while the parent or another branch reads it) is rejected with `E-MVS-PARALLEL-VAR-RACE`. Only immutable MVS-2A value captures (`CowArc` O(1) structural sharing) or explicit `design` handles may cross `parallel`/`race` boundaries.
- **Deltas:** `+0` global keywords, `+0` EBNF productions, `+0` LOC Wall 2 TCB.

---

## 3. Collision 3: `TotalF64` (`NaN` Quarantine) × `spec` SMT Encoding × `GFI1` Wire Canonicalization (`-0.0` vs `+0.0`)

- **Lead Attackers:** Expert 3 (SMT & Numerics) & Expert 6 (Wire & Ecosystem)
- **Interacting Locks:** `71_` (A6c `spec` SMT lowering), `74_` (A10 `TotalF64` / `FiniteF64`), `79_` (A15 `GFI1 v2`), `23_` (`GFCBOR1` wire determinism)

### 3.1 Attack / Counterexample

In `74_` §3.2, `TotalF64` implements IEEE-754 `totalOrder`:
$$-\infty < -\text{finite} < -0.0 < +0.0 < +\text{finite} < +\infty < +\text{qNaN}_{\text{canon}}$$
So at runtime, `TotalF64.from_f64(-0.0) != TotalF64.from_f64(+0.0)` and `TotalF64.from_f64(-0.0) < TotalF64.from_f64(+0.0)`.

Now consider three hostile attacks:

```gift
// Attack 3A: SMT QF_FP vs Runtime TotalF64 Soundness Contradiction!
spec zero_paradox {
  let neg = TotalF64.from_f64(-0.0)
  let pos = TotalF64.from_f64(+0.0)
  // In SMT-LIB2 QF_FP, (fp.eq -0.0 +0.0) is TRUE!
  // At runtime in Rust/Gift, TotalF64(-0.0) == TotalF64(+0.0) is FALSE!
  // If spec lowers TotalF64.eq to fp.eq, the prover proves `neg == pos` -> EX FALSO!
  assert neg == pos
}

// Attack 3B: GFI1 v2 / GFCBOR1 CBOR "Preferred Serialization" Float Compression!
// RFC 8949 §4.2.1 preferred serialization compresses +0.0 (64-bit) to float16 0xf90000
// and -0.0 (64-bit) to float16 0xf98000, OR naive JSON/CBOR encoders normalize -0.0 -> 0.
// If a Map<TotalF64, Int> containing both -0.0 and +0.0 is serialized via GFCBOR1
// or stored as a const let in GFI1 v2, normalization collapses two distinct keys into one!

// Attack 3C: Non-canonical NaN payload smuggling via FFI -> TotalF64
// C returns a signaling NaN with payload 0x7FF0_0000_0000_0001 on x86 vs 0x7FF8_0000_0000_0000 on ARM64.
```

### 3.2 Root-Cause Analysis

This is a **CRITICAL** soundness and cross-platform determinism collision:
- **SMT Divergence (`Attack 3A`):** Standard IEEE-754 `fp.eq` in SMT-LIB2 equates `-0.0` and `+0.0` and returns `false` for `NaN == NaN`. `TotalF64`'s `Eq` is **bit-level equality on canonicalized bits**, NOT `fp.eq`. Lowering `TotalF64` `==` or `<` to `QF_FP` `fp.eq`/`fp.lt` breaks the soundness of Wall 1/2 proofs (proving `false` theorems!).
- **Wire Collapse (`Attack 3B`):** If `GFI1 v2` or `GFCBOR1` applies naive float-width shrinking or `-0.0 -> +0.0` normalization to `TotalF64`, then two distinct `Map<TotalF64, V>` keys collide upon deserialization, breaking `Eq`/`Hash` round-trip congruence and DST bit-exactness.
- **FFI NaN Payload Drift (`Attack 3C`):** Raw `F64` crossing `extern "c"` can carry arbitrary architecture-dependent NaN payloads; `TotalF64.from_f64(x)` must unconditionally canonicalize every NaN bit pattern (quiet or signaling, positive or negative) to the single canonical quiet NaN `0x7FF8_0000_0000_0000` (`0x7FC0_0000` for `TotalF32`).

### 3.3 Verdict

**PATCHED** (`LOCK-A27-C3`)

### 3.4 Exact Surgical Rule (`LOCK-A27-C3`)

1. **Exact `BitVec` SMT Lowering for `TotalF64` / `TotalF32` (`P3.0` → Wall 1/2):**
   - `TotalF64` is modeled in SMT strictly as a **canonicalized `(_ BitVec 64)`** (`TotalF32` as `(_ BitVec 32)`), NEVER via `fp.eq` or `fp.lt`:
     - Canonicalization axiom at `from_f64(x)`:
       $$\text{canon64}(b) = \text{ite}(\text{is\_nan}(b),\ \texttt{0x7FF8\_0000\_0000\_0000},\ b)$$
     - Total-order bijective sort key (exact match with `f64::total_cmp` in Rust):
       $$\text{ord\_key64}(b) = \text{bvxor}(b,\ \text{ite}(\text{extract}_{63,63}(b) = 1,\ \texttt{0x7FFF\_FFFF\_FFFF\_FFFF},\ \texttt{0x0000\_0000\_0000\_0000}))$$
     - `TotalF64.eq(a, b)` $\leadsto$ `(= a b)`; `TotalF64.lt(a, b)` $\leadsto$ `(bvslt (ord_key64 a) (ord_key64 b))`.
   - **`FiniteF64` Separation:** `FiniteF64` additionally enforces `(!is_nan && !is_inf)` and normalizes `-0.0` (`0x8000_0000_0000_0000`) $\mapsto$ `+0.0` (`0x0000_0000_0000_0000`) at construction (`to_finite()`). Consequently, `FiniteF64` has a **single zero** where `(= a b)` and `(fp.eq a b)` are 100% equivalent!
2. **Exact Fixed-Width `GFI1 v2` & `GFCBOR1` Wire Canonicalization:**
   - `TotalF64` ALWAYS serializes as fixed **IEEE-754 binary64 (8 bytes)** (CBOR major type 7, AI `27` / `0xFB` — **forbidding** float16/float32 preferred-serialization compression) with canonical NaN `0x7FF8_0000_0000_0000` and exact sign bit preserved for `-0.0` vs `+0.0`.
   - `TotalF32` ALWAYS serializes as fixed **IEEE-754 binary32 (4 bytes)** (CBOR `0xFA`) with canonical NaN `0x7FC0_0000`.
   - `GFI1 v2` constant-table hashes (`SHA-256`) hash the exact 8-byte / 4-byte canonical payload, ensuring `-0.0` and `+0.0` never alias in `GFI1 v2` signatures or `Map<TotalF64, V>` wire snapshots.
- **Deltas:** `+0` global keywords, `+0` EBNF productions, `+0` LOC Wall 2 TCB (uses existing `QF_BV` bit-vector primitives).

---

## 4. Collision 4: `P3.75 const let` × `Decimal` / `Money` Rounding × `Str<N>` / `BoundedVec<T, N>` Length Indices

- **Lead Attackers:** Expert 3 (SMT & Numerics) & Expert 1 (Type Theory)
- **Interacting Locks:** `66_` (A3 `Str<N>` & literals), `74_` (A10 `Decimal<S>`/`Money<C>`), `77_` (A13 `P3.75 const let`), `31_` (dimensional/length calculus)

### 4.1 Attack / Counterexample

Three subtle collisions arise when `P3.75 const let` interacts with exact financial arithmetic (`Decimal<S>`, `Money<C>`) and type-level capacity indices (`Str<N>`, `BoundedVec<T, N>`):

```gift
// Attack 4A: Silent rounding ambiguity in const let financial expression
const let third_dollar: Money<Usd> = Money<Usd>.from_dec(1.00) / 3
// Is this 0.33 (Floor / HalfEven) or 0.34 (Ceil)? If P3.75 picks a default
// rounding mode silently, Law 20 (Financial Exactness) is violated!

// Attack 4B: Phase-ordering cycle between P1.0 type-checking and P3.75 const-eval
const let label: Str<4> = "e\u{0301}x"   // Decomposed NFD (4 bytes) vs NFC "éx" (3 bytes)
const let n: UInt = label.byte_len()     // Depends on P3.75 evaluation of `label`!
type Buf = BoundedVec<U8, n>             // Type P1.0 needs `n` BEFORE P3.75 runs!

// Attack 4C: Non-LIA / fallible const expression as a type-level length index
const let cap: UInt = (Decimal<2>.from_raw(1050).round_half_even_to_uint())
type Slots = BoundedVec<U64, cap>        // Can P1.0 unify BoundedVec<U64, cap> with BoundedVec<U64, 10>?
```

### 4.2 Root-Cause Analysis

1. **Financial Rounding Drift (`Attack 4A`):** `77_` specifies that `P3.75` Role 4 shares `gift-core-axioms::kernels` (`I256` single-rounding) with Zone A runtime, but does not explicitly state whether `/` on `Decimal<S>`/`Money<C>` inside `const let` is forbidden without an explicit `RoundingMode`. Allowing implicit `/` rounding in `const let` would violate Law 20.
2. **Phase Stratification Hazard (`Attack 4B` & `4C`):** Gift's pipeline runs `P1.0` (type checking & length-index unification) **before** `P3.75` (full `gift-vm` Role 4 const evaluation). If a type-level length index `N` in `Str<N>` or `BoundedVec<T, N>` could reference arbitrary `P3.75` `const let` values (like `label.byte_len()` or `Decimal` rounding), `P1.0` would either deadlock waiting for `P3.75` or fail to unify `BoundedVec<U64, cap>` with `BoundedVec<U64, 10>` deterministically!
3. **UTF-8 NFC Length Accounting (`Attack 4B`):** A string literal containing decomposed Unicode (`"e\u{0301}"`, 3 UTF-8 bytes) has a different byte length before vs. after NFC normalization (`"é"`, 2 UTF-8 bytes). `Str<N>` capacity checking must have one unambiguous stage.

### 4.3 Verdict

**PATCHED** (`LOCK-A27-C4`)

### 4.4 Exact Surgical Rule (`LOCK-A27-C4`)

1. **Zero Implicit Rounding in `Decimal<S>` / `Money<C>` (`P1.0` + `P3.75`, `E-TYP-ROUNDING-MODE-REQUIRED`):**
   - Division and scale-reducing conversions on `Decimal<S>` and `Money<C>` **always** require an explicit `RoundingMode` (`.div_round(d, .HalfEven)`, `.rescale_round(s, .HalfUp)`), identically in `P3.75 const let` and runtime Zone A/B/C. Raw `/` on `Decimal<S>`/`Money<C>` is rejected at `P1.0` (`E-TYP-ROUNDING-MODE-REQUIRED`).
   - Exact scale-preserving ops (`+`, `-`, `*` widening `Decimal<S1> * Decimal<S2> -> Decimal<S1+S2>`) execute on the shared `I256` kernel with zero rounding and overflow-checked `E-CONST-EVAL-FAILED`.
2. **Two-Tier `const let` Stratification (`P1.0` Type-Level Index vs. `P3.75` Value Const):**
   - **Tier 1 (`TypeIndexConst` — evaluated eagerly in `P1.0`):** A `const let` usable as a type-level length/scale index `N` in `Str<N>`, `Bytes<N>`, `[T; N]`, `BoundedVec<T, N>`, `BoundedMap<K, V, N>`, or `Decimal<S>` MUST be a pure, acyclic **`QF_LIA` `UInt` expression** built strictly from integer literals, `+`, `-`, `*`, exact integer `/` / `%`, `min`, `max`, and other `TypeIndexConst` bindings.
   - Any attempt to use a `P3.75`-only value (such as `Decimal` methods, `Str.byte_len()`, `StaticDfa`, or `std.reflect`) inside a type-level index position is rejected immediately at `P1.0` with **`E-CONST-NON-LIA-INDEX`**, completely eliminating `P1.0 <-> P3.75` phase cycles and keeping length unification 100% decidable in `QF_LIA`!
3. **Deterministic `Str<N>` NFC Capacity Check (`P0.0` + `P1.0`):**
   - `P0.0` lexing normalizes string literal content (after escape resolution) into **Unicode 16.0.0 NFC** (unless raw `b"..."` / `br#"..."#` byte literals are used), and `P1.0` checks `nfc_byte_len <= N` (`E-TYP-BOUNDED-CAP-EXCEEDED`). Thus `P1.0`, `P3.75`, and Zone A runtime agree on `byte_len` to the exact byte.
- **Deltas:** `+0` global keywords, `+0` EBNF productions, `+0` LOC Wall 2 TCB.

---

## 5. Collision 5: Implicit HOF `! ..E with ..Eff` Polymorphism × `gift check --semver` Mechanical Compatibility

- **Lead Attackers:** Expert 6 (SemVer & Ecosystem) & Expert 1 (Type Theory)
- **Interacting Locks:** `64_` (A1 implicit HOF `! ..E with ..Eff`), `68_` (A5 `export use`), `79_` (A15 `gift check --semver` & `GFI1 v2`)

### 5.1 Attack / Counterexample

`79_` locks `F1–F20` for function SemVer compatibility, and `64_` locks implicit row quantification `fn map<A, B>(xs: Vec<A>, f: fn(A) -> B ! ..E with ..Eff) -> Vec<B> ! ..E with ..Eff` with De Bruijn encoding (`TAG_ERR_ROW_VAR = 0x42`, `TAG_EFF_ROW_VAR = 0x43`). Consider 5 sneaky v1.0 $\to$ v1.1 refactors:

```gift
// Case 5A: Alpha-renaming implicit row variables
// v1.0: export fn map<A, B>(xs: Vec<A>, f: fn(A) -> B ! ..E with ..Eff) -> Vec<B> ! ..E with ..Eff
// v1.1: export fn map<A, B>(xs: Vec<A>, f: fn(A) -> B ! ..Err with ..Io) -> Vec<B> ! ..Err with ..Io

// Case 5B: Generalizing a pure HOF to an implicitly row-polymorphic HOF
// v1.0: export fn map<A, B>(xs: Vec<A>, f: fn(A) -> B) -> Vec<B>
// v1.1: export fn map<A, B>(xs: Vec<A>, f: fn(A) -> B ! ..E with ..Eff) -> Vec<B> ! ..E with ..Eff
// Trap: What about `let g: fn(Vec<Int>, fn(Int) -> Int) -> Vec<Int> = map`?

// Case 5C: Adding a concrete effect alongside an existing open row tail
// v1.0: export fn each<A>(xs: Vec<A>, f: fn(A) -> Unit with ..Eff) -> Unit with ..Eff
// v1.1: export fn each<A>(xs: Vec<A>, f: fn(A) -> Unit with ..Eff) -> Unit with Log, ..Eff

// Case 5D: Splitting one shared row var into two independent row vars in a 2-callback HOF
// v1.0: export fn bi<A, B>(f: fn(A) -> B ! ..E, g: fn(B) -> A ! ..E) -> A ! ..E
// v1.1: export fn bi<A, B>(f: fn(A) -> B ! ..E1, g: fn(B) -> A ! ..E2) -> A ! ..E1 | ..E2

// Case 5E: Moving a row variable from positive+negative to positive-only (or removing it)
// v1.0: export fn map<A, B>(xs: Vec<A>, f: fn(A) -> B ! ..E) -> Vec<B> ! ..E
// v1.1: export fn map<A, B>(xs: Vec<A>, f: fn(A) -> B) -> Vec<B>
```

### 5.2 Root-Cause Analysis

Without an explicit **Row-Polymorphism SemVer Subtyping Matrix (`F21–F25`)**, `gift check --semver` could either:
- Falsely flag `Case 5A` (alpha-renaming) as Major if it compared raw identifier strings instead of De Bruijn `GFI1 v2` hashes;
- Falsely flag `Case 5B` (pure $\to$ row-polymorphic generalization) as Major, OR fail to ensure HM specialization works for first-class function values `let g: fn(...) = map`;
- Falsely permit `Case 5C` (adding `Log` alongside `..Eff`) as Minor because the row is "still open", when in fact it **breaks every Zone A and pure caller** that instantiated `..Eff := <>`!

### 5.3 Verdict

**PATCHED** (`LOCK-A27-C5`)

### 5.4 Exact Surgical Rule (`LOCK-A27-C5`)

Extend `79_` §2.1 (`gift check --semver` Function Matrix) with **5 exact mechanical Row-Polymorphism Compatibility Rules (`F21–F25`)** computed directly on `GFI1 v2` De Bruijn-canonicalized `TAG_ERR_ROW_VAR (0x42)` / `TAG_EFF_ROW_VAR (0x43)` ASTs:

| Rule ID | Signature Change (v1.0 $\to$ v1.1) | SemVer Class | Mechanical Proof / Justification |
| :---: | :--- | :---: | :--- |
| **F21** | Alpha-rename implicit row vars (`..E` $\to$ `..Err`, `..Eff` $\to$ `..Io`) preserving De Bruijn binding graph | **Patch** (`0`-diff) | Identical `GFI1 v2` SHA-256 stub; 0 downstream recompilations (`64_` §4). |
| **F22** | Generalize pure callback HOF (`fn(A) -> B` $\to$ `fn(A) -> B ! ..E with ..Eff`) where `..E`/`..Eff` appear strictly in matching contravariant-input / covariant-output positions with zero added concrete effects/errors | **Minor** | Direct callers instantiate `..E := ∅, ..Eff := <>`; first-class fn values `let g: fn(...) = map` auto-specialize via `P1.0` HM instantiation. |
| **F23** | Restrict row-polymorphic HOF by removing `! ..E` or `with ..Eff` (forcing pure/infallible callback) | **Major** | Breaks existing callers passing fallible or effectful closures. |
| **F24** | Add ANY concrete error `E_new` or concrete effect `Eff_new` to the output alongside `..E`/`..Eff` (e.g., `with ..Eff` $\to$ `with Log, ..Eff`) | **Major** | Breaks all callers whose enclosing function does not declare `with Log` (especially Zone A callers where `..Eff := <>`). |
| **F25** | Split/merge shared row vars across callbacks (`..E, ..E -> ..E` $\leftrightarrow$ `..E1, ..E2 -> ..E1 \| ..E2`) | **Patch** (when strictly in ACI union output); **Major** (if in invariant position) | Under ACI error/effect unions (`30_`, `64_`), `..E1 \| ..E2` with independent instantiations is observationally equivalent to a single unified union row `..E` at all call sites! |

- **Deltas:** `+0` global keywords, `+0` EBNF productions, `+0` LOC Wall 2 TCB.

---

## 6. Collision 6: `extern "c"` `FfiSafe` × ZSTs (`TenantCap`, `()`) × `T?` Niche Layout × Zone C Panic Firewall

- **Lead Attackers:** Expert 5 (ABI & Runtime Systems) & Expert 2 (Memory & Capability Safety)
- **Interacting Locks:** `50_` (niche layout), `69_` (A6a `TenantCap` / `Session<out Role>`), `75_` (A11 `Never`), `80_` (A16 `extern "c"` `FfiSafe` & panic firewall)

### 6.1 Attack / Counterexample

Four lethal C-ABI / capability / unwind collisions emerge at the `extern "c"` boundary:

```gift
// Attack 6A: Zero-Sized Types (ZSTs) & Capability Tokens inside derive(FfiSafe)
type BadHdr = {
  cap: TenantCap,   // ZST capability token! C23 has NO 0-byte struct fields!
  unit: Unit,       // Also ZST! MSVC=1B, GCC=0B -> silent ABI struct-offset corruption!
  len: U32
} derive(FfiSafe)

// Attack 6B: General T? niche layout crossing extern "c"
extern "c" effect NativeCodec {
  fn decode_u32(buf: Bytes) -> U32?   // U32? is an internal tagged niche enum, NOT a C23 ABI type!
  fn open_ctx(cfg: BadHdr) -> CtxHandle? // OpaqueHandle? IS a nullable C pointer (void*)!
}

// Attack 6C: Reverse-FFI callback unwinding across extern "C"
extern "c" effect NativeSort {
  // Gift passes a pure callback fn(I32, I32) -> I32 to C's qsort().
  // What if the Gift callback hits a Halt (e.g., stack guard / assertion / OOM)?
  // Unwinding across a C stack frame is immediate LLVM Undefined Behavior!
  fn c_sort(data: [I32; 64], cmp: fn(I32, I32) -> I32) -> Unit
}
```

### 6.2 Root-Cause Analysis

This is a **CRITICAL** ABI-soundness and security collision:
1. **ZST ABI Mismatch & Capability Laundering (`Attack 6A`):** C23 forbids empty structs and zero-sized fields (compilers diverge: `0 B` vs `1 B`). Even worse, permitting a ZST capability (`TenantCap`, `Session<Role>`) in `FfiSafe` would let foreign C code return a **forged** `TenantCap` out of thin air, shattering Law 18 (Multi-Tenant Capability Isolation)!
2. **Niche-Layout Leakage (`Attack 6B`):** Gift's `50_` memory layout optimizes `U32?` and `PacketHdr?` using compiler-private tag/niche placement. Exposing arbitrary `T?` across `extern "c"` ties Gift's internal niche layout permanently to C23 struct layouts — violating both C ABI portability and Class B layout evolution! By contrast, `OpaqueHandle?` (where `OpaqueHandle` is a nominal `opaque` FFI handle backed by `NonNull<c_void>`) has a **guaranteed 1-to-1 C23 pointer bijection** (`NULL` $\leftrightarrow$ `.None`).
3. **Bidirectional Unwind UB (`Attack 6C`):** `80_` locks the `Gift -> C` panic firewall (`catch_unwind` + `QuarantineGuard`), but a **reverse callback** (`Gift -> C -> Gift`) can panic/Halt inside the Gift callback; unwinding back through the C `qsort` frame is immediate UB in LLVM/Rust!

### 6.3 Verdict

**PATCHED** (`LOCK-A27-C6`)

### 6.4 Exact Surgical Rule (`LOCK-A27-C6`)

1. **Strict ZST Ban in $\text{FfiSafe}_C$ (`P1.5`, `E-FFI-ZST-FORBIDDEN`):**
   - No zero-sized type — `Unit` (`()`), `Never`, empty record `{}`, `[U8; 0]`, or any capability/brand ZST (`TenantCap`, `Session<Role>`, phantom tokens) — may appear as a field of a `derive(FfiSafe)` record or as an `extern "c"` parameter.
   - **Sole Exception:** `-> Unit` in the direct return position of an `extern "c"` method is permitted and lowers to C `void`.
   - Zero-padding proof for `derive(FfiSafe)` records additionally verifies `size_of::<T>() > 0` and exact C23 alignment/padding match (`E-FFI-NON-FLAT-RECORD`).
2. **Closed Optional Rule at `extern "c"` (`P1.5`, `E-FFI-UNSAFE-TYPE`):**
   - General `T?` (e.g., `U32?`, `Bool?`, `PacketHdr?`) is **rejected** in `extern "c"` signatures (`E-FFI-UNSAFE-TYPE` with hint: return a `#[repr(C)]` `(Bool, T)` status struct or `Result` via `errno` mapping).
   - **Sole Permitted Optional:** `H?` where `H` is a nominal `opaque` FFI handle (`NonNull<c_void>`), which lowers unconditionally to C `*mut c_void` (`NULL` $\leftrightarrow$ `.None`).
3. **Bidirectional Zone C Panic Firewall (`P7` Reverse-FFI Trampoline):**
   - Every pure `fn(...) -> R` callback passed into an `extern "c"` function is wrapped by `P7` in an `extern "C-unwind"`-free **`extern "C"` trampoline** containing `std::panic::catch_unwind` + `QuarantineGuard`.
   - If the Gift callback triggers `Halt`, the trampoline catches it **before crossing back into C**, records the `ForeignPanic` payload in a thread-local `PENDING_CALLBACK_HALT` slot, returns a safe zero-initialized sentinel to C, and the outer `Gift -> C` Zone C boundary immediately inspects `PENDING_CALLBACK_HALT` upon return from C and escalates to `Halt(ForeignPanic)` — guaranteeing **zero unwind UB in both directions**.
- **Deltas:** `+0` global keywords, `+0` EBNF productions, `+0` LOC Wall 2 TCB.

---

## 7. Collision 7: `Design<*>` Existential Skolems × `match` Narrowing × `var` Invariance × `export use` Re-Exports

- **Lead Attackers:** Expert 1 (Type Theory) & Expert 6 (Module Facades)
- **Interacting Locks:** `68_` (A5 `export use`), `69_` (A6a `Design<*>` Skolems & `var` invariance), `78_` (A14 flow-sensitive `is` narrowing)

### 7.1 Attack / Counterexample

```gift
// Module `orders/core.gift`
export design Order {
  states { Draft, Paid, Shipped }
  var total: Money<Usd>
  on pay() from Draft -> Paid { ... }
  on ship() from Paid -> Shipped { ... }
}

// Module `orders/mod.gift`
export use orders.core.Order   // Re-export facade (68_)

// Attack 7A: Flow-sensitive narrowing + `var` mutation aliasing hazard!
fn confuse_state(var ord: Order<*>) -> Unit {
  if ord is .Paid {
    // Flow-sensitive narrowing narrows `ord` to `Order<Paid>` here.
    // Now we pass `var ord` to a helper expecting `var Order<*>`!
    reset_to_draft(var ord)   // Overwrites `ord` with `Order<Draft>`!
    // If `ord` is STILL narrowed to `Order<Paid>` on the next line,
    // `ord.ship()` executes a Paid->Shipped transition on a Draft order -> TYPESTATE UNSOUNDNESS!
    ord = ord.ship()
  }
}

// Attack 7B: Diamond `export use` Skolem / coherence split
// Module C imports `orders.core.Order` AND `orders.mod.Order`.
// Do both refer to the exact same nominal `Design<*>` existential & coherent handles?
```

### 7.2 Root-Cause Analysis

1. **Diamond `export use` Identity (`Attack 7B`) — ALREADY SEALED:** Under `68_` §3, `export use` creates a pure symbol-table alias pointing to the single canonical `DefId(PackageId, ModulePath, ItemName)`. Both import paths resolve to the exact same `DefId`, so `Order<*>` Skolems, state sets, and coherent `handle` instances never duplicate or split.
2. **Narrowing Invalidation Across `var` Mutation (`Attack 7A`) — GENUINE SEAM:** `69_` §3 bans passing `var x: Order<Paid>` (a statically concrete `var`) to `var Order<*>` (`E-TYP-VAR-INVARIANCE`), and `78_` §4 locks flow-sensitive `is` narrowing on immutable bindings. However, when the *declared* type of `var ord` is `Order<*>` and flow-sensitive narrowing *temporarily* refines it to `Order<Paid>` inside `if ord is .Paid { ... }`, calling `reset_to_draft(var ord)` passes a binding whose declared type **is** `Order<*>`! If the flow-narrowing pass does not **kill (invalidate)** the `.Paid` refinement at every `var ord` mutation or reassignment point, the subsequent `ord.ship()` call is **unsound**!

### 7.3 Verdict

**SEALED (`export use` nominal identity) + PATCHED (`var` narrowing invalidation)** (`LOCK-A27-C7`)

### 7.4 Exact Surgical Rule (`LOCK-A27-C7`)

1. **Flow-Sensitive Refinement Kill Rule (`P1.0`, `E-STATE-NARROWING-INVALIDATED-BY-VAR`):**
   - Flow-sensitive state narrowing (`if x is .S`, `match x`) attaches a **flow fact** $\Phi(x) = \text{State}(S)$ to the local binding `x` in the dataflow environment.
   - **Kill Transfer Function:** Any write to `x` — direct reassignment `x = expr` OR passing `var x` to any function/method/closure — **immediately kills** $\Phi(x)$:
     - If `x = expr` where `expr : Order<S'>`, $\Phi(x)$ is updated to $\text{State}(S')$ (so `ord = ord.ship()` cleanly transitions the flow fact to `.Shipped`!).
     - If `var x` is passed to a parameter of type `var Order<*>`, $\Phi(x)$ is **widened back to $\top$ (`Order<*>`)** for all statements after the call! Any subsequent state-specific call like `ord.ship()` without re-matching fails immediately with **`E-STATE-NARROWING-INVALIDATED-BY-VAR`** (pointing to the exact `var ord` call site that invalidated `.Paid`).
   - Passing a statically concrete `var x: Order<Paid>` (declared type `Order<Paid>`, not `Order<*>`) to `var Order<*>` remains permanently rejected by `E-TYP-VAR-INVARIANCE` (`69_`).
2. **Skolem Non-Escape Under `export use` (Confirmed SEALED):**
   - Opening `ord: Order<*>` introduces a fresh Skolem $\alpha$ scoped strictly to the `match`/`if` block; any attempt to return a value mentioning $\alpha$ (e.g., `StateProof<alpha>`) fails with `E-TYP-EXISTENTIAL-ESCAPE` (`69_` §4.2), independent of whether `Order` was imported directly or via `export use`.
- **Deltas:** `+0` global keywords, `+0` EBNF productions, `+0` LOC Wall 2 TCB.

---

## 8. Collision 8: `PatOr` Bindings × `when` Guards × Partial Moves × `for` Auto-`BoundedFold` in Zone A

- **Lead Attackers:** Expert 2 (Ownership & MemIR) & Expert 3 (Zone A Totality)
- **Interacting Locks:** `34_` (Zone A `for` $\to$ `BoundedFold`), `73_` (A9 eval order), `75_` (A11 `break`/`continue`), `78_` (A14 `PatOr` & `when` guards)

### 8.1 Attack / Counterexample

```gift
// Attack 8A: PatOr + when guard + linear/non-Copy binding + fallback arm
fn route_packet(pkt: Packet, lease: OneShotLease) -> Action {
  match (pkt, lease) {
    // If `l` (linear OneShotLease) were moved when binding the PatOr BEFORE
    // `is_priority(hdr)` runs, and `is_priority(hdr)` returns `false`,
    // falling through to `other` would use a MOVED linear value!
    (.Fast(hdr), l) | (.Bulk(hdr), l) when is_priority(hdr) => dispatch_fast(hdr, l)
    other => dispatch_default(other)
  }
}

// Attack 8B: Zone A `for` loop (auto-lowered to M0-ANF BoundedFold) with PatOr + early break
fn scan_orders(orders: BoundedVec<OrderMsg, 64>) -> OrderId? {
  for msg in orders {
    match msg {
      .Urgent(id, _) | .Escalated(id, _) when id.is_valid() => {
        break .Some(id)
      }
      _ => continue
    }
  }
  .None
}
```

### 8.2 Root-Cause Analysis

1. **Two-Phase Guard Binding (`Attack 8A`):** `78_` §1.4 forbids mutating `var` or moving linear values *inside* the `when` guard (`E-TYP-IMPURE-MATCH-GUARD` / `E-GUARD-MOVES-LINEAR`). However, if `P2.0` MemIR lowered `PatOr` by *moving* non-`Copy` bindings (`l`) into the shared join-block phi nodes *before* evaluating the `when` guard, a `false` guard would leave the original scrutinee `(pkt, lease)` **partially moved**, making the fallback arm `other => dispatch_default(other)` unsound!
2. **Zone A `BoundedFold` + `PatOr` Code-Size & Stack Bound (`Attack 8B`):** In Zone A (`core_m0`), `for` lowers to total `BoundedFold` (`34_`). If `PatOr` duplicated the arm body (or allocated temporary `Option` wrappers for `break val`) inside the fold step, it could blow up Zone A's verified `16 KB` / `limits.zone_a.max_stack_bytes` stack bound and complicate Wall 2 M0-ANF verification.

### 8.3 Verdict

**SEALED (`when` purity) + PATCHED (Two-Phase Guard Commit & `BoundedFold` `StepCtrl`)** (`LOCK-A27-C8`)

### 8.4 Exact Surgical Rule (`LOCK-A27-C8`)

1. **Two-Phase Guard Commitment in `P2.0` MemIR (`[MEMIR-GUARD-BORROW-THEN-MOVE]`):**
   - For any `match` arm (including `PatOr` arms) carrying a `when g` guard:
     - **Phase 1 (Test & Guard):** Every bound variable in the pattern (across all `PatOr` alternatives) is projected as a **read-only borrow (`&T`)** into the single shared guard basic block. Zero bytes are moved out of the scrutinee.
     - **Phase 2 (Commit Edge):** Only on the `g == true` branch edge does `P2.0` emit the `Move` / `Copy` instructions transferring ownership of bound linear/non-`Copy` slots into the arm body.
     - **Fallback Edge (`g == false`):** Drops zero moved slots; the scrutinee remains 100% intact for all subsequent match arms (`other => ...`).
2. **Zero-Duplication `PatOr` + `StepCtrl` Lowering in Zone A `BoundedFold` (`P2.0` $\to$ M0-ANF):**
   - `PatOr` alternatives jump to a **single** shared guard/body block using discriminant-indexed field projections (never duplicating the arm body), keeping Zone A stack usage $O(1)$ in the number of `PatOr` alternatives.
   - `break` / `continue` inside Zone A `for` lowers to a flat 2-variant M0-ANF control enum `StepCtrl<Acc, Ret> = | .Cont(Acc) | .Done(Ret)` threaded directly through `BoundedFold` with zero heap allocation and zero Wall 2 TCB additions (desugars purely in Wall 1 `P2.0` before `GFC1 v2` emission).
- **Deltas:** `+0` global keywords, `+0` EBNF productions, `+0` LOC Wall 2 TCB.

---

## 9. Collision 9: Record Defaults (`..`) × SemVer Adding a Defaulted Field (Named vs. Spread vs. Destructure Callers)

- **Lead Attackers:** Expert 6 (SemVer & Ecosystem) & Expert 1 (Type Theory)
- **Interacting Locks:** `67_` (A4 record defaults `..` & nested spread updates), `78_` (A14 record destructuring), `79_` (A15 `gift check --semver` Rule `R1`)

### 9.1 Attack / Counterexample

This is one of the most dangerous subtle SemVer traps in modern PL design:

```gift
// Package `http` v1.0.0:
// Scenario A (Closed Record: 0 defaults in v1.0.0)
export type Timeout = { connect_ms: U32, read_ms: U32 }

// Scenario B (Default-Open Record: >=1 default in v1.0.0)
export type HttpCfg = { host: Str, port: U16 = 8080 }

// Scenario C (Exported Enum with a Record Variant carrying a default)
export type Req = | .Get { path: Str, retries: U8 = 3 } | .Health

// External Package `app` (compiling against http v1.0.0):
let t = Timeout { connect_ms: 100, read_ms: 500 }        // Valid: Closed record, no `..`
let c1 = HttpCfg { host: "api.io", port: 443 }           // TRAP! Caller supplied all fields & omitted `..`!
let c2 = HttpCfg { ..c1, port: 8443 }                    // Spread update
let HttpCfg { host, port } = c1                          // TRAP! Destructuring omitted `..`!
match req {
  .Get { path, retries } => ...                          // TRAP! Variant destructuring omitted `..`!
  .Health => ...
}

// Package `http` v1.1.0 adds a defaulted field to ALL THREE:
// - Timeout adds `write_ms: U32 = 500`
// - HttpCfg adds `tls: Bool = true`
// - Req.Get adds `follow_redirects: Bool = true`
```

### 9.2 Root-Cause Analysis

If `http` v1.1.0 is classified as **Minor** (`79_` Rule `R1`), look what breaks in `app`:
1. **`Timeout` (0 defaults $\to$ 1 default):** `app`'s `Timeout { connect_ms: 100, read_ms: 500 }` **FAILS TO COMPILE** because `write_ms` is missing and `..` was not written! Transitioning a **Closed** record (0 defaults) into a **Default-Open** record is **BREAKING (Major)**, NOT Minor!
2. **`HttpCfg` (`c1` & destructuring omitting `..`):** Even though `HttpCfg` already had `port: U16 = 8080`, if `P1.0` allowed external package `app` to omit `..` when `app` happened to list both `host` and `port` (`HttpCfg { host: "api.io", port: 443 }` or `let HttpCfg { host, port } = c1`), then adding `tls: Bool = true` in v1.1.0 **BREAKS `app`**!
3. **`Req.Get` (Enum Record Variant):** Same exact hazard on enum record variants with defaults (`match req { .Get { path, retries } => ... }`)!
4. **Positional vs. Named:** Gift records are strictly **named-only** (positional record literals do not exist), while tuple structs/enum tuple variants are strictly **positional-only** and cannot carry `..` defaults — so positional callers are never affected by record defaults, and adding any field to a positional tuple variant is always **Major**.
5. **Struct-Update / Spread (`{ ..c1, port: 8443 }`):** **100% SAFE (Minor)** — spread automatically copies `c1.tls` without naming it!

### 9.3 Verdict

**PATCHED** (`LOCK-A27-C9`)

### 9.4 Exact Surgical Rule (`LOCK-A27-C9`)

1. **Mandatory External `..` Rule for Default-Open Records & Enum Record Variants (`P1.0`, `E-TYP-EXTERNAL-DEFAULT-OPEN-REQUIRES-DOTDOT`):**
   - Any `export type` nominal record (or `export type` enum record variant) that declares **at least one defaulted field** (`= expr`) is tagged `FLAG_DEFAULT_OPEN` in `GFI1 v2` Section `0x0001`.
   - **Within the defining package:** `..` may be omitted when all fields are explicitly supplied.
   - **Across package boundaries (external callers):** Every construction (`HttpCfg { host: "api.io", port: 443, .. }`), every destructuring pattern (`let HttpCfg { host, port, .. } = c1`), and every enum record-variant pattern (`.Get { path, retries, .. }`) on a `FLAG_DEFAULT_OPEN` type **MUST** include trailing `..` — even when all currently-published fields are named! Omitting `..` in an external package is a compile error (`E-TYP-EXTERNAL-DEFAULT-OPEN-REQUIRES-DOTDOT`, with `MachineApplicable` fix inserting `, ..`).
   - Spread-first updates (`HttpCfg { ..c1, port: 8443 }`) already carry `..c1` and satisfy the rule automatically.
2. **Tightened Mechanical SemVer Matrix (`79_` §2.2 Refinement):**
   - **Closed Record (0 defaults) $\to$ Add defaulted field:** **MAJOR** (breaks external callers that legally omitted `..`).
   - **Default-Open Record ($\ge 1$ default) $\to$ Add new defaulted field (with fresh `#N` / `wire_name`):** **MINOR** (`SAFE_ROLLING` — 100% mathematically guaranteed not to break any external constructor, spread update, or pattern match!).
   - **Default-Open Record $\to$ Remove last defaulted field (making it Closed) or remove a default `= expr`:** **MAJOR**.
   - **Positional Tuple Struct / Enum Tuple Variant $\to$ Add any field:** **MAJOR** (positional variants never support `..` defaults).
- **Deltas:** `+0` global keywords, `+0` EBNF productions, `+0` LOC Wall 2 TCB.

---

## 10. Collision 10: `b"..."` / `r"..."` / `"""..."""` / `{expr:.2}` × Trojan Source Bidi Rejection × 169-Production LL(2) EBNF

- **Lead Attackers:** Expert 4 (Lexing, Grammar & Unicode Security)
- **Interacting Locks:** `37_` (A1 Unicode 16.0.0 / Bidi), `66_` (A3 byte/raw/multiline/interp literals), `81_` (A17 169-prod LL(2) EBNF)

### 10.1 Attack / Counterexample

Three subtle lexer/parser collisions test the boundaries of Gift's single-pass DFA and 169-production LL(2) EBNF:

```gift
// Attack 10A: CVE-2021-42574 Trojan Source Bidi smuggling inside raw / multiline strings or comments
let access = "user"
// If P0.0 exempts raw strings r#"..."# or comments from Bidi rejection,
// an attacker embeds U+202E (RLO) + U+2066 (LRI) inside r#"..."# to visually
// invert `if access != "user<RLO> " { grant_admin() }` in code review!
let tricky = r#"prefix \u{202E} raw-literal-with-actual-RLO-byte"#

// Attack 10B: Colon `:` collision inside `{expr:spec}` interpolation!
// Does the `:` inside `Cfg { a: 1 }` or map literal `[k: v]` trigger FormatSpec?
let s1 = "cfg = {Cfg { a: 1 }:?}"
let s2 = "map = {["x": 42]:?}"
let s3 = "val = {amount:.2}"

// Attack 10C: Byte/raw prefix collision with normal LowerIdent variables `b`, `r`, `x`, `br`
fn math(b: Int, r: Int, x: Int, br: Int) -> Int {
  let raw_bytes = b"GSP2\x01"      // Must NOT trigger `{expr}` interpolation even for b"{x}"!
  let raw_lit = r"hello {not_interp}"
  let hex_lit = x"DE AD BE EF"
  b + r + x + br
}
```

### 10.2 Root-Cause Analysis

1. **Trojan Source Bidi Loophole (`Attack 10A`):** If `P0.0` applied UTS #39 Bidi rejection only to identifiers and standard `"..."` strings while treating `r#"..."#`, `"""..."""`, or `/* ... */` comments as opaque raw spans, CVE-2021-42574 visual-reordering attacks would survive into Gift v1.0!
2. **Interpolation Colon Ambiguity (`Attack 10B`):** In `81_` (`InterpSeg ::= "{" Expr ( ":" FormatSpec )? "}"`), `Expr` itself can contain `:` tokens inside nested record literals (`Cfg { a: 1 }`) or Swift-style map literals (`["x": 42]`). A naive lexer that switched into `FormatSpec` mode on the *first* `:` after `{` would misparse `Cfg { a: 1 }` as `Expr = Cfg { a` and `FormatSpec = 1 }:?`!
3. **Byte-String Interpolation & Keyword Creep (`Attack 10C`):** `b"..."` / `br#"..."#` / `r"..."` / `r#"..."#` / `r"""..."""` must never interpolate `{...}` (preventing accidental brace-escaping bugs in binary protocol fixtures and regexes), and maximal-munch lookahead must leave `b`, `r`, `x`, `br` 100% unreserved as `LowerIdent`.

### 10.3 Verdict

**PATCHED** (`LOCK-A27-C10`)

### 10.4 Exact Surgical Rule (`LOCK-A27-C10`)

1. **Zero-Exception Global Pre-Tokenization Bidi Rejection (`P0.0`, `E-LEX-BIDI`):**
   - `P0.0` rejects all **12 Unicode Bidi control characters** (`U+061C`, `U+200E`, `U+200F`, `U+202A..U+202E`, `U+2066..U+2069`) **globally across 100% of the UTF-8 source file** — including `//` line comments, `/* */` block comments, `r"..."`, `r#"..."#`, `"""..."""`, `r"""..."""`, and `InterpStr` — before token emission (`E-LEX-BIDI`).
   - Legitimate Bidi characters in string data MUST be written using explicit ASCII Unicode escapes (`"\u{202E}"`), which are visually unambiguous in every editor and diff viewer.
   - `b"..."` and `br#"..."#` continue to reject all non-ASCII bytes (`> 0x7F`, `E-LEX-NON-ASCII-BYTE-LIT`).
2. **Depth-0 Interpolation Colon Rule (`P0.0` `interp_stack` — Preserves 169-Prod LL(2)/$O(N)$):**
   - Each frame on `P0.0`'s `interp_stack` maintains a nesting counter `delim_depth: u32` (initialized to `0` upon entering `{` of an `InterpSeg`, incremented on `{`, `[`, `(`, decremented on `}`, `]`, `)`).
   - A `:` token switches the lexer into `FormatSpec` mode **if and only if** `delim_depth == 0`!
   - A `}` token closes the `InterpSeg` **if and only if** `delim_depth == 0`!
   - Consequently, `{Cfg { a: 1 }:?}` sees `:` at `delim_depth == 1` (normal record colon), `}` at `delim_depth == 1` (closes record), `:` at `delim_depth == 0` (enters `FormatSpec` = `?`), and `}` at `delim_depth == 0` (closes `InterpSeg`).
   - **Grammar Impact:** `0` new EBNF productions (remains **169 closed LL(2)/$O(N)$ productions**); `0` backtracking.
3. **Strict Non-Interpolating Raw/Byte Forms & 2-Char Lookahead Disjointness (`P0.0`):**
   - Only `"..."` and `"""..."""` (without `r`/`b`/`x` prefix) activate `interp_stack`. All raw and byte forms (`r"..."`, `r#"..."#`, `r"""..."""`, `b"..."`, `br#"..."#`, `x"..."`) treat `{` and `}` as literal characters.
   - Maximal-munch 2-character lookahead (`b"`, `b'`, `br"`, `br#`, `r"`, `r#`, `x"`) leaves `b`, `r`, `x`, `br` 100% available as `LowerIdent` (`+0` global keywords).
- **Deltas:** `+0` global keywords, `+0` EBNF productions, `+0` LOC Wall 2 TCB.

---

## 11. Consolidated New / Tightened Diagnostic Codes Ledger (Class A27)

All 5 surgical diagnostic codes introduced or tightened by `LOCK-A27-C1`..`LOCK-A27-C10` conform strictly to `gift.diag.v1` (`17_`, Law 23):

| Diagnostic Code | Phase | Lock ID | Trigger Condition | `MachineApplicable` Patch |
| :--- | :---: | :---: | :--- | :--- |
| `E-MVS-VAR-ACROSS-SUSPEND` | `P2.0` | `LOCK-A27-C2` | Non-escaping closure capturing outer `var` instantiates `PersistedCps`/`Suspend` | Refactor to workflow-local loop or state-threading return |
| `E-CONST-NON-LIA-INDEX` | `P1.0` | `LOCK-A27-C4` | Type-level length/scale index `N` references non-`QF_LIA` `P3.75` `const let` | Replace with pure `QF_LIA` `UInt` `const let` expression |
| `E-TYP-ROUNDING-MODE-REQUIRED` | `P1.0` | `LOCK-A27-C4` | Scale-reducing `Decimal<S>`/`Money<C>` division or rescale lacks explicit `RoundingMode` | Replace `/` with `.div_round(d, .HalfEven)` |
| `E-FFI-ZST-FORBIDDEN` | `P1.5` | `LOCK-A27-C6` | ZST (`Unit`, `Never`, `{}`, `TenantCap`, `Session<Role>`) in `derive(FfiSafe)` or `extern "c"` param | Remove ZST field or pass opaque handle |
| `E-STATE-NARROWING-INVALIDATED-BY-VAR` | `P1.0` | `LOCK-A27-C7` | State-specific method called after `var x` widened flow-narrowed `Design<*>` | Re-match `x` on its state before transitioning |
| `E-TYP-EXTERNAL-DEFAULT-OPEN-REQUIRES-DOTDOT` | `P1.0` | `LOCK-A27-C9` | External package constructs/destructures `FLAG_DEFAULT_OPEN` record/variant without `..` | Insert trailing `, ..` |

*(Existing codes reinforced without redefinition: `E-SYN-CONTROL-CROSSES-BOUNDARY`, `W-SYN-UNREACHABLE`, `W-TYP-UNREACHABLE-ARM`, `E-MVS-PARALLEL-VAR-RACE`, `E-TYP-BOUNDED-CAP-EXCEEDED`, `E-FFI-UNSAFE-TYPE`, `E-TYP-VAR-INVARIANCE`, `E-GUARD-MOVES-LINEAR`, `E-LEX-BIDI`, `E-LEX-NON-ASCII-BYTE-LIT`.)*

---

## 12. Full 25/25 Permanent Supreme Audit Constitution Verification Matrix

Every surgical lock (`LOCK-A27-C1`..`LOCK-A27-C10`) and the unified A1–A26 Class A closure were audited against **ALL 25 Laws** of `00_SUPREME_AUDIT_CONSTITUTION.md`:

| Law # | Constitutional Law | Audit Verification Across A1–A27 | Status |
| :---: | :--- | :--- | :---: |
| **1** | Zero-Fear-of-Backend-Complexity | Complexity pushed into `P1.0` flow-kill (`C7`), `P2.0` two-phase guard MemIR (`C8`), `P7` reverse-FFI trampoline (`C6`), and `GFI1 v2` De Bruijn SemVer (`C5`) — zero user syntax tax. | **PASS** |
| **2** | Pure Design First (When Directed) | Zero Rust implementation files written or compiled; 100% pure formal specification and counterexample audit. | **PASS** |
| **3** | Full Knowledge & Rationale Preservation | All 10 hostile attacks, root causes, rejected alternatives, and surgical locks recorded verbatim in `LOCK-A27-C1`..`C10`. | **PASS** |
| **4** | Zero-`@` Surface Law | `TokenKind::At` remains permanently banned (`E-LEX-NO-AT`); zero `@` attributes in any A1–A27 construct. | **PASS** |
| **5** | 7 Irreducible Top-Level Constructs | Unchanged: `use, type, effect, fn, handle, spec, design` (`+0` constructs). | **PASS** |
| **6** | Exact 30 Global Reserved Words Freeze | Unchanged: `30` frozen global keywords (`+0`); `b`, `r`, `x`, `br` remain unreserved `LowerIdent` (`C10`). | **PASS** |
| **7** | Lexer-Enforced Naming Constitution | 100% `UpperIdent` (`PascalCase`, no `_`) for Types/Effects/Designs/RowVars (`..E`, `..Eff`, `Never`, `TotalF64`); 100% `LowerIdent` for values/fields/fns. | **PASS** |
| **8** | Zero-Turbofish `<T>` & Clean Operators | Preserved across all 10 collisions (`x => expr`, `-> T ! E`, `T?`/`??`, `|>`, no `?.`, no `|x|`, no `state {}`). | **PASS** |
| **9** | Zero Arbitrary / Magic-Number Limits | Zero hardcoded operational ceilings or Wall 2 LOC caps added; all bounds reference `gift.toml [limits.*]`. | **PASS** |
| **10** | Wheel-First Anti-NIH | Reuses IEEE-754 `total_cmp` bit-key, RFC 8949 fixed-width CBOR `0xFB`/`0xFA`, Unicode 16.0.0 NFC, and UTS #39 Bidi list. | **PASS** |
| **11** | Honest 5 Fundamental Impossibilities | Preserves DST bit-exactness (`C3`, `C4`), eliminates SMT/runtime float drift (`C3`), and isolates foreign UB (`C6`). | **PASS** |
| **12** | Dual-Wall Verification & `{syn, sha2}` Wall 2 Hygiene | **`+0` LOC Wall 2 `gift-verifier` TCB** across all 10 locks; `TotalF64` lowers to existing `QF_BV`, `BoundedFold` `StepCtrl` desugars in Wall 1 `P2.0`. | **PASS** |
| **13** | Strict Evidence Lattice (`Proven > Dst > Trust`) | Zero proof laundering; `C3` seals a critical `TotalF64` SMT-vs-runtime soundness hole before v1.0 freeze. | **PASS** |
| **14** | 3-Zone / 6-Layer Isolation | Zone A stays zero-`alloc`, zero-float (`E-TYP-FLOAT-IN-ZONE-A`), zero-FFI (`E-ZON-FFI-IN-ZONE-A`), stack-bounded (`C8`); Zone C panic firewall is now bidirectional (`C6`). | **PASS** |
| **15** | MVS-2A Zero-Lifetime Ergonomics | Two-phase guard borrow-then-move (`C8`) and `E-MVS-VAR-ACROSS-SUSPEND` (`C2`) seal MVS-2A without introducing lifetime syntax. | **PASS** |
| **16** | First-Class Typestate & CPS Soundness | `C2` seals `var` × `PersistedCps` suspension; `C7` seals `Design<*>` narrowing across `var` mutation. | **PASS** |
| **17** | Unified `\|>` Zero-String Querying | `C1` locks `Never` short-circuiting in `\|>` pipelines; `C8` keeps Zone A `for` $\to$ `BoundedFold` zero-alloc and total. | **PASS** |
| **18** | Zero-Ceremony Multi-Tenant Capability Flow | `C6` permanently blocks `TenantCap` / `Session<Role>` ZST forging across `extern "c"` (`E-FFI-ZST-FORBIDDEN`). | **PASS** |
| **19** | Unified 4-Way Recovery & Idempotency Algebra | `C1` locks the exact 4-way outcome matrix (`Ok`/`Fail`/`Cancel`/`Halt`) for `defer`/`on_err` and forbids cleanup hijacking (`E-SYN-CONTROL-CROSSES-BOUNDARY`). | **PASS** |
| **20** | Financial & Dimensional Exactness | `C4` bans implicit rounding on `Decimal<S>`/`Money<C>` in `P3.75 const let` (`E-TYP-ROUNDING-MODE-REQUIRED`) and enforces `I256` kernel parity. | **PASS** |
| **21** | Zero-Downtime Rolling Evolution | `C9` makes `SAFE_ROLLING` Minor addition of defaulted fields 100% sound by enforcing external `..` on `FLAG_DEFAULT_OPEN` types. | **PASS** |
| **22** | Zero-RCE Supply Chain & Air-Gapped Comptime | `C4` stratifies `TypeIndexConst` (`P1.0` `QF_LIA`) from `P3.75` Role 4; `C10` closes Trojan Source Bidi globally at `P0.0` (`E-LEX-BIDI`). | **PASS** |
| **23** | Human-AI Co-Authoring & Diagnostic Excellence | All 6 new/tightened codes emit structured `gift.diag.v1` JSON with `MachineApplicable` fixes and Zero Column Alignment. | **PASS** |
| **24** | Single Shared Cargo Cache | Unaffected (Pure Design Only; zero Cargo builds invoked). | **PASS** |
| **25** | 100% Zero-Drift SSOT Archive | 169-production LL(2) EBNF (`+0`), 30 global keywords (`+0`), `+0` Wall 2 TCB, and all cross-doc locks reconciled for M41 final freeze. | **PASS** |

---

## 13. Final Class A27 Sign-Off Verdict

- **Total Cross-Feature Collisions Audited:** `10 / 10` (spanning ALL `A1–A26` irreversible v1.0 locks)
- **Critical / High Seams Identified & Permanently Closed:** `10 / 10` (`LOCK-A27-C1` through `LOCK-A27-C10`)
- **Constitutional Compliance:** **`25 / 25` Laws PASS**
- **Global Keywords Delta:** **`+0`** (frozen at `30`)
- **Master EBNF Productions Delta:** **`+0`** (frozen at `169` closed LL(2)/$O(N)$ productions)
- **Wall 2 `gift-verifier` TCB Delta:** **`+0` LOC**
- **Class A v1.0 Irreversible Surface Status:** **SEALED — ZERO OPEN CROSS-FEATURE CONTRADICTIONS**
