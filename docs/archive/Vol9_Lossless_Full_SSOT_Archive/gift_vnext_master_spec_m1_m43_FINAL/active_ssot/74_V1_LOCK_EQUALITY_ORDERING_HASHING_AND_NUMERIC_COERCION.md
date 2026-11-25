# 74. Gift v1.0 Irreversible Lock A10: Total `Eq`/`Ord`/`Hash` Constitution & Zero-Implicit-Widening Numeric Conversion Laws

> **Document ID:** `74_V1_LOCK_EQUALITY_ORDERING_HASHING_AND_NUMERIC_COERCION.md`  
> **Milestone:** Milestone 40 — Pure Design Only (Zero Rust Implementation, Law 2)  
> **Problem Solved:** **v1.0 Irreversible Class A10** — Eliminating Rust's `PartialEq`/`Eq` & `PartialOrd`/`Ord` Ecosystem Split, Quarantining IEEE-754 Floats, and Locking Zero-Implicit-Widening Numeric Conversion & Contextual Literal Range Laws  
> **Constitutional Authority:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`), `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md` (M33), `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (M34), `31_PARETO_DEPENDENT_DIMENSION_AND_UNITS_CALCULUS.md` (M35), `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md` (M36), `40_AUDIT_FLOW_SMT_ARITHMETIC_AND_DIMENSION_RULES.md` (M36), `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (M36), and `68_V1_LOCK_STD_PRELUDE_MAIN_ENTRYPOINT_AND_REEXPORTS.md` (M39)  
> **Budget Impact:** **`+0` global keywords** (frozen at 30, Law 6) · **`+0` `@` tokens** (Law 4) · **`+0` top-level constructs** (frozen at 7, Law 5) · **`+0` frozen stdlib modules** (frozen at 30) · **`+0` lexer tokens** (reuses frozen `IntLit`/`DecimalLit`) · **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB** (Law 12) · **Zero `.rs` implementation** (Law 2)

---

## Executive Summary

Two of the deepest, most permanent scars across mainstream systems and application languages are **irreversible once v1.0 ships**:

1. **The `PartialEq`/`Eq` & `PartialOrd`/`Ord` Ecosystem Split (Rust's IEEE-754 Tax):** To accommodate IEEE-754 floating-point `NaN != NaN` inside the universal `==` and `<` operators, Rust bifurcated its entire comparison hierarchy into `PartialEq` vs. `Eq` and `PartialOrd` vs. `Ord`. Every generic algorithm, collection bound, and custom type pays this tax forever: `partial_cmp` returns `Option<Ordering>`, `slice::sort` vs. `sort_by(f64::total_cmp)` traps developers, `HashMap` / `BTreeMap` reject `f64` only after exposing confusing two-tier bounds, and custom `Eq`/`Ord`/`Hash` implementations routinely violate transitivity or hash congruence (`a == b ==> hash(a) == hash(b)`) silently at runtime.
2. **Silent Numeric Promotion & Lossy Implicit Coercion (C / C++ / JavaScript / Rust `as` Tax):** C/C++ usual arithmetic conversions silently promote `uint8_t + int64_t` or `int64_t + double` (silently losing 11 bits of precision above $2^{53}$); JavaScript coerces across numbers and strings; and Rust's `as` operator silently truncates `u64 as u8`, wraps negative signed integers to unsigned, and rounds `i64 as f64` with zero warning. In financial, dimensional, and safety-critical systems, silent width promotion, silent sign reinterpretation, or silent scale promotion (`Decimal<2> + Decimal<4>`) is an unacceptable source of precision loss and ledger drift.

This specification permanently locks **v1.0 Irreversible Class A10** across six mutually reinforcing pillars:

### M40-A10 Irreversible Lock Summary

| Sub-Lock | Canonical v1.0 Contract | Static Enforcement / Proof | Zone Scope | Wall 2 TCB |
| :--- | :--- | :--- | :---: | :---: |
| **A10.1 Total `Eq`/`Ord`/`Hash` Algebra** | **Zero `PartialEq`/`PartialOrd`**. `Eq<T>` is ALWAYS a total equivalence relation; `Ord<T>` is ALWAYS a total order consistent with `Eq<T>`; `Hash<T>` ALWAYS obeys `a == b ==> hash(a) == hash(b)`. | `derive(Eq, Ord, Hash)` structurally proven by induction (`P1.5`/`P3.75`); manual `coherent handle` must discharge `OpsLaws` via `spec` (`P6` SMT/induction/audited evidence). | Zones A, B, C | `+0` LOC |
| **A10.2 IEEE-754 Float Quarantine** | Raw `F32`/`F64` are **Zone B/C scientific math only** (`E-TYP-FLOAT-IN-ZONE-A`) and do **NOT** implement `Eq`/`Ord`/`Hash` (`E-TYP-FLOAT-NOT-TOTAL`). Explicit `.approx_eq(eps)`, `.ieee_eq()`, `.total_cmp()`, and zero-cost `TotalF32`/`TotalF64` (`totalOrder` + canonical NaN) for sorting/maps. | `P1.0` rejects `==`, `<`, `Map<F64, V>`, `Set<F64>`, `sort()` on raw `F32`/`F64` with `MachineApplicable` fixes. | Zone B/C only (`E-TYP-FLOAT-IN-ZONE-A` in Zone A) | `+0` LOC |
| **A10.3 Canonical Stdlib Totality** | `Decimal<S>`, `Money<C>`, `Qty<D, S>`, `Int`, `UInt`, `I8..I128`, `U8..U128`, `Wrap<U>`, `Sat<U>`, `Str<N>`, `Text`, `Bytes`, `BoundedBytes<N>`, `[U8; N]`, `WallTime`, `MonoTime`, `Duration`, `TotalF32`, `TotalF64` all proven to satisfy total `Eq`/`Ord`/`Hash`. | Pre-discharged `std.ops` / `std.num` / `std.text` / `std.time` proof certificates; `Secret<T>` intentionally excluded from `Ord`/`Hash` (Mode 3 CT IFC). | Zone A (`core_m0`) + B/C | `+0` LOC |
| **A10.4 Zero-Implicit-Widening Ban** | Absolute compile-time ban on silent mixed-width, mixed-sign, mixed-scale, or int-to-float operations (`U8 + I64`, `I64 + F64`, `Decimal<2> + Decimal<4>`). `as` is **never** a numeric cast. | `P1.0` emits **`E-TYP-NO-IMPLICIT-WIDENING`** with `MachineApplicable` conversion suggestions. | Zones A, B, C | `+0` LOC |
| **A10.5 Four Exact Conversion Laws** | **(a)** Lossless widening: `.into()` / `Int.from(x)`; **(b)** Explicit fallible narrowing: `U8.try_from(x) -> U8 ! Overflow`; **(c)** Explicit rounding/rescaling: `dec.rescale<2>(.HalfEven)`; **(d)** Contextual untyped numeric literals with compile-time range/scale fit. | `P1.0` bidirectional HM typing + Flow-SMT (`U8.from_proven(x)`) + `I256` `0x08 EuclidScale` single rounding. | Zones A, B, C | `+0` LOC |
| **A10.6 Literal Range & Scale Checking** | `let x: U8 = 42` succeeds; `let x: U8 = 256`, `let y: I8 = -129`, and `let d: Decimal<2> = 19.995` fail at compile time with **`E-TYP-LITERAL-OUT-OF-RANGE`**. Unary `-` folds into `IntLit`/`DecimalLit` before range checking (`let m: I8 = -128` succeeds). | `P1.0` exact arbitrary-precision literal folder (`IntLit`/`DecimalLit`); no silent default of `DecimalLit` to `F64`. | Zones A, B, C | `+0` LOC |

---

## 1. Problem Statement: Why These Two Decisions Are Irreversible Post-v1.0

### 1.1 The `PartialEq`/`PartialOrd` Ecosystem Split

Once a language's standard library and operator desugaring (`==`, `!=`, `<`, `<=`, `>`, `>=`) bind to partial comparison traits, every generic container, sorting routine, and third-party library must split its API surface permanently:

1. **Two-Tier Bound Pollution:** Generic functions that only want equality or ordering must choose between `PartialEq` (accepts `f64`, breaks mathematical invariants) and `Eq` (rejects `f64`, forces duplicate helper traits).
2. **`Option<Ordering>` Ergonomic Tax:** `a.partial_cmp(&b)` returns `Option<Ordering>`, forcing `.unwrap()` or `.unwrap_or(Ordering::Equal)` across user code — the exact source of silent panic bugs and broken binary-search / B-Tree invariants when a `NaN` slips into a dataset.
3. **Unverified Hash Congruence:** In Rust, Java, and Go, nothing verifies that a hand-written `Eq` and `Hash` obey $a = b \implies \text{hash}(a) = \text{hash}(b)$. Violating this law silently loses keys in `HashMap` / `HashSet` without throwing an error.
4. **Cross-Architecture NaN Nondeterminism:** IEEE-754 leaves NaN sign bits and signaling/quiet payloads architecture-dependent (x86-64 vs. ARM64 vs. RISC-V). Hashing or storing uncanonicalized NaN bit patterns violates Gift's **Deterministic Simulation Testing (DST)** and reproducible-build guarantees (Law 11 & Law 14).

### 1.2 The Silent Numeric Promotion & Implicit Coercion Trap

Implicit numeric widening and C-style casts look convenient in 5-line scripts and cause catastrophic defects in production systems:

1. **Silent Precision Loss (`I64 -> F64`):** An `I64` holds 63 bits of signed magnitude; an IEEE-754 `F64` has only a 53-bit significand. Promoting `9_007_199_254_740_993` (`I64`) to `F64` silently rounds it to `9_007_199_254_740_992.0`. In payment IDs, nanosecond timestamps (`WallTime`), or ledger minor units, silent `I64 -> F64` promotion is data corruption.
2. **Silent Sign & Width Bugs (`U8 + I64`, `U64 + I64`):** C's usual arithmetic conversions silently promote `int` to `unsigned int` when mixed, turning `-1 < 1u` into `false`. Even "safe" implicit widening (`U8 + I64`) hides type boundaries, masks overflow checks in Flow-SMT (`P1.0`), and breaks bidirectional type inference when the programmer intended `U8` arithmetic.
3. **Silent Financial Scale Drift (`Decimal<2> + Decimal<4>`):** Adding cents (`Decimal<2>`) and basis-point fractional prices (`Decimal<4>`) without an explicit `.rescale<S>(mode)` hides whether the caller wanted exact promotion to scale `4` (which can overflow `I128` on large totals) or banker's rounding to scale `2`.
4. **Lossy `as` Casts:** Rust's `x as u8` silently drops upper bits, `(-1i64) as u64` silently wraps to `u64::MAX`, and `f64::NAN as i64` silently yields `0`. Gift permanently bans `as` for numeric conversion.

### 1.3 Why Class A10 Is Irreversible

Changing `==`/`<` from partial to total, removing `F64: Eq/Ord`, or banning implicit numeric widening after v1.0 would break every existing generic signature, collection bound, and arithmetic expression in the ecosystem. Locking Class A10 before v1.0 ensures Gift's entire standard library and every future package share one clean, mathematically total, zero-surprise algebraic foundation.

---

## 2. Part I — The Total `Eq` / `Ord` / `Hash` Algebraic Constitution (Lock A10.1)

### 2.1 Single Total Comparison & Hashing Hierarchy (`std.ops`)

Gift v1.0 has **NO `PartialEq`** and **NO `PartialOrd`**. The frozen `std.ops` module defines exactly three total algebraic effects (`!CPS`, Zone A `core_m0`, zero-`alloc`, zero-vtable monomorphized via `P3.5`):

```gift
// Frozen std.ops — Total Algebraic Comparison & Hashing Hierarchy
export type Ordering = Less | Equal | Greater

export effect Eq<T>: !CPS {
  fn eq(a: T, b: T) -> Bool
  fn ne(a: T, b: T) -> Bool { !Eq.eq(a, b) }
}

export effect Ord<T>: Eq<T> + !CPS {
  fn cmp(a: T, b: T) -> Ordering
  fn lt(a: T, b: T) -> Bool { Ord.cmp(a, b) == .Less }
  fn le(a: T, b: T) -> Bool { Ord.cmp(a, b) != .Greater }
  fn gt(a: T, b: T) -> Bool { Ord.cmp(a, b) == .Greater }
  fn ge(a: T, b: T) -> Bool { Ord.cmp(a, b) != .Less }
}

export effect Hash<T>: Eq<T> + !CPS {
  fn hash(val: T, var h: Hasher) -> Unit
}
```

**Operator Desugaring (`P1.0`):**
- `a == b` desugars strictly to `Eq.eq(a, b)` (requiring coherent `Eq<T>`).
- `a != b` desugars strictly to `Eq.ne(a, b)` (default `!Eq.eq(a, b)`).
- `a < b`, `a <= b`, `a > b`, `a >= b` desugar strictly to `Ord.lt(a, b)`, `Ord.le(a, b)`, `Ord.gt(a, b)`, `Ord.ge(a, b)` (requiring coherent `Ord<T>`).
- **Same-Type Operand Law:** All six comparison operators require both operands to unify to the **exact same type `T`** (`E-TYP-NO-IMPLICIT-WIDENING` if numeric types differ; `E-TYP-CURRENCY-MISMATCH` for `Money<C1>` vs. `Money<C2>`; `E-TYP-DIM-MISMATCH` for `Qty<D1, S1>` vs. `Qty<D2, S2>`).

### 2.2 Mandatory `spec` Algebraic Laws (Provable Equivalence, Total Order & Hash Congruence)

Every `coherent handle` for `Eq<T>`, `Ord<T>`, or `Hash<T>` in Gift v1.0 is governed by the frozen **`std.ops.OpsLaws`** specification. Unlike Rust's unverified documentation comments, these laws are **first-class `spec` obligations** verified by `P6` (and audited under the Law 13 Evidence Lattice: `Proven > Dst > Trust`):

```gift
export spec OpsLaws {
  // ── Eq<T>: Total Equivalence Relation (3 Laws) ─────────────────────────
  property<T: Eq> eq_reflexive:
    forall x: T. Eq.eq(x, x) == true by smt

  property<T: Eq> eq_symmetric:
    forall a: T, b: T. Eq.eq(a, b) == Eq.eq(b, a) by smt

  property<T: Eq> eq_transitive:
    forall a: T, b: T, c: T.
      (Eq.eq(a, b) && Eq.eq(b, c)) ==> Eq.eq(a, c) by smt

  property<T: Eq> ne_dual:
    forall a: T, b: T. Eq.ne(a, b) == !Eq.eq(a, b) by smt

  // ── Ord<T>: Strict Total Order Consistent with Eq<T> (4 Laws) ──────────
  property<T: Ord> ord_eq_consistent:
    forall a: T, b: T. (Ord.cmp(a, b) == .Equal) <==> Eq.eq(a, b) by smt

  property<T: Ord> ord_antisymmetric:
    forall a: T, b: T.
      (Ord.cmp(a, b) == .Less) <==> (Ord.cmp(b, a) == .Greater) by smt

  property<T: Ord> ord_transitive:
    forall a: T, b: T, c: T.
      (Ord.le(a, b) && Ord.le(b, c)) ==> Ord.le(a, c) by smt

  property<T: Ord> ord_total:
    forall a: T, b: T.
      Ord.le(a, b) || Ord.le(b, a) by smt

  // ── Hash<T>: Congruence & Pure Determinism (2 Laws) ────────────────────
  // ghost fn hash_finish<T: Hash>(x: T, seed: U64) -> U64 models pure Hasher output
  property<T: Hash> hash_congruence:
    forall a: T, b: T, seed: U64.
      Eq.eq(a, b) ==> (hash_finish(a, seed) == hash_finish(b, seed)) by smt

  property<T: Hash> hash_deterministic:
    forall a: T, seed: U64.
      hash_finish(a, seed) == hash_finish(a, seed) by smt
}
```

**Why `ord_eq_consistent` + `ord_antisymmetric` + `ord_transitive` + `ord_total` Is Complete:**
- Reflexivity of `<=`: From `eq_reflexive` and `ord_eq_consistent`, `Ord.cmp(x, x) == .Equal`, hence `Ord.le(x, x) == true`.
- Antisymmetry of `<=`: If `Ord.le(a, b) && Ord.le(b, a)`, then neither `cmp(a, b) == .Greater` nor `cmp(b, a) == .Greater` (which by `ord_antisymmetric` forbids `cmp(a, b) == .Less`), forcing `cmp(a, b) == .Equal`, hence `Eq.eq(a, b)` by `ord_eq_consistent`.
- Totality (Connexity): `Ordering` is a closed 3-variant sum type (`Less | Equal | Greater`), and `cmp` is a total `!CPS` function (no panics, no `Option`, no divergence), so `Ord.cmp(a, b)` always produces exactly one of `.Less`, `.Equal`, or `.Greater`.

### 2.3 Structural `derive(Eq, Ord, Hash)` Inductive Soundness (`P3.75` + `P1.5`)

For 99% of user-defined product types (records, tuples) and sum types (enums), developers attach `derive(Eq, Ord, Hash)` (using Gift's macro-free `P3.75` structural synthesis locked in `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md`):

```gift
export type OrderKey = {
  tenant_id: U64,
  created_at: WallTime,
  seq: U32,
} derive(Eq, Ord, Hash)
```

**Inductive Proof Theorem (Zero Per-Type SMT Overhead, `+0` Wall 2 TCB):**
1. **Product Types (`{ f1: T1, ..., fk: Tk }`):**
   - `Eq`: $\bigwedge_{i=1}^k \text{Eq.eq}(a.f_i, b.f_i)$. Reflexivity, symmetry, and transitivity follow immediately by field-wise conjunction.
   - `Ord`: Lexicographical comparison in declaration order (`f1`, then `f2`, ..., then `fk`). Because each $T_i$ satisfies `Ord<T_i>` (total order consistent with `Eq<T_i>`), lexicographical product order is provably a total order consistent with product `Eq`.
   - `Hash`: Feeds each field sequentially into `h` in declaration order (`Hash.hash(val.f1, var h); ...; Hash.hash(val.fk, var h)`). Because `a == b` implies `a.fi == b.fi` for all $i$, inductive hash congruence guarantees identical byte streams fed to `Hasher`, hence identical hash outputs.
2. **Sum Types (`V1(T1) | V2(T2) | ... | Vm(Tm)`):**
   - `Eq`: Discriminant equality `tag(a) == tag(b)` followed by payload equality.
   - `Ord`: Discriminant order in declaration order (`0 < 1 < ... < m-1`), breaking ties by payload `Ord`.
   - `Hash`: Feeds the canonical discriminant tag `U32` into `Hasher` **first** (mandatory domain separation preventing `Left(0)` and `Right(0)` hash collisions), followed by payload `Hash`.
3. **Anti-Split Guard (`E-TYP-DRV-SUPER-MISMATCH`, `P1.5`):**
   - Pairing a **manual** `coherent handle for Eq<T>` with a **derived** `Ord<T>` or `Hash<T>` is **statically rejected** (`E-TYP-DRV-SUPER-MISMATCH`), because structural `derive(Ord)` / `derive(Hash)` compares/hashes all fields even if manual `Eq` ignores a cached field — which would immediately violate `ord_eq_consistent` or `hash_congruence`!
   - If a type overrides `Eq` manually (e.g., an `opaque type` with normalized representation), it MUST also write manual `Ord`/`Hash` handles (if needed) and discharge `OpsLaws`.

### 2.4 Manual `coherent handle` Verification & `Hasher` Determinism

When a developer writes a manual `coherent handle` for `Eq<T>`, `Ord<T>`, or `Hash<T>` (e.g., case-insensitive ASCII identifiers or custom canonical keys):

```gift
export type CaseInsensitiveKey = opaque Str<64>

export coherent handle for Eq<CaseInsensitiveKey> {
  fn eq(a: CaseInsensitiveKey, b: CaseInsensitiveKey) -> Bool {
    ascii_lower(a.inner()) == ascii_lower(b.inner())
  }
}

export coherent handle for Hash<CaseInsensitiveKey> {
  fn hash(val: CaseInsensitiveKey, var h: Hasher) -> Unit {
    Hash.hash(ascii_lower(val.inner()), var h)
  }
}
```

- **Compile-Time Law Check (`P6`):** `gift-check` automatically generates the `OpsLaws` proof obligations for every manual `coherent handle` of `Eq`, `Ord`, and `Hash`.
  - If `P6` discharges them via `by smt` (default) or `by induction`, the handle receives `Proven` evidence.
  - If a bug violates a law — e.g., `Hash` hashes `val.inner()` directly instead of `ascii_lower(val.inner())` — `P6` emits **`E-TYP-UNPROVEN-EQ-ORD-HASH-LAW`** with a concrete SMT counterexample (`a = "Abc"`, `b = "abc"`, `Eq.eq(a, b) == true`, `hash_finish(a) != hash_finish(b)`)!
  - For complex types beyond `QF_LIA`/SMT decidability, the developer may attach an explicit `spec` block using `by induction(...)`, `by dst(cases: 10_000)`, or time-bombed `by trust(reason: ..., ticket: ..., expires: ...)`, recorded honestly in the Law 13 Evidence Lattice (`Proven > Dst > Trust`) with zero proof laundering.
- **Deterministic `Hasher` Contract:**
  - In **Zone A (`core_m0`)** and **DST (`simulate`)**, `Hasher` uses a fixed-seed deterministic keyed PRF (SipHash-1-3 with explicit deterministic seed `0` in `core_m0` / PRNG-derived seed in DST), guaranteeing 100% reproducible iteration order and `BoundedMap` probe sequences across runs and CPUs.
  - In **Zone B/C host runtime**, `Map<K, V>` and `Set<T>` seed `Hasher` per process from OS entropy (HashDoS resistance) while preserving `hash_congruence` for every fixed seed `s`.
- **Mode 3 Security Guard (`Secret<T>` & `SealedPii<T, S, P>`):**
  - `Secret<T>` and `SealedPii<T, Subject, Purpose>` **intentionally do NOT implement `Ord<T>` or `Hash<T>`** (and `derive(Ord, Hash)` on any struct containing a `Secret<T>` fails with `E-IFC-SECRET-LEAK`), because tree comparisons and hash-table bucket probing leak secret bits via timing and cache side-channels.
  - Equality on `Secret<T>` uses explicit constant-time `Secret.ct_eq(a, b) -> Bool` (`std.crypto`, verified under BINSEC/Rel CT discipline).

---

## 3. IEEE-754 Float Quarantine: `F32`/`F64` vs. `TotalF32`/`TotalF64` (Lock A10.2)

### 3.1 Strict Zone B/C Scientific Quarantine (`E-TYP-FLOAT-IN-ZONE-A`)

IEEE-754 binary floating-point numbers (`F32`, `F64`) are essential for scientific computing, ML/vector similarity, signal processing, physics, and graphics — and **catastrophically wrong** for financial ledgers, state-machine consensus, deterministic billing, and exact protocol invariants.

Gift v1.0 locks a hard architectural boundary (Law 14 & Law 20):

| Type | Zone A (`core_m0`) | Zone B (`dist_m2`) | Zone C (`host_rt` / FFI) | Primary Use Case |
| :--- | :---: | :---: | :---: | :--- |
| `Decimal<S>`, `Money<C>`, `Qty<D, S>` | **Allowed** | **Allowed** | **Allowed** | Finance, billing, exact SI units, state machines |
| `Int`, `UInt`, `I8..I128`, `U8..U128` | **Allowed** | **Allowed** | **Allowed** | Counters, IDs, bitfields, indices, timestamps |
| `F32`, `F64` | **BANNED (`E-TYP-FLOAT-IN-ZONE-A`)** | **Allowed** | **Allowed** | Scientific math, ML embeddings, graphics, stats |
| `TotalF32`, `TotalF64` | **BANNED (`E-TYP-FLOAT-IN-ZONE-A`)** | **Allowed** | **Allowed** | Sorting/deduping/indexing float datasets in Zone B/C |
| `FiniteF32`, `FiniteF64` | **BANNED (`E-TYP-FLOAT-IN-ZONE-A`)** | **Allowed** | **Allowed** | Scientific models statically forbidding `NaN`/`±Inf` |

> **Why Zone A Bans Even `TotalF64`:** Zone A `core_m0` is verified purely in `QF_LIA` + `0x08 EuclidScale` (zero `QF_FP` solver dependency in Wall 2) and must execute bit-identically across x86-64, ARM64, RISC-V, and Wasm without FMA contraction or subnormal flush-to-zero drift. Quarantine keeps Wall 2 at `+0` LOC.

### 3.2 Deliberate Exclusion of Raw `F32` / `F64` from `Eq`, `Ord`, and `Hash`

Raw `F32` and `F64` do **NOT** have `coherent handle` implementations for `Eq`, `Ord`, or `Hash`:

- Writing `x == y`, `x != y`, `x < y`, `x <= y`, `x > y`, `x >= y` on raw `F32`/`F64` is a **compile-time error** **`E-TYP-FLOAT-NOT-TOTAL`**.
- Using raw `F32`/`F64` as a key in `Map<F64, V>`, element of `Set<F64>`, or argument to `xs.sort()` / `min(a, b)` / `max(a, b)` / `clamp(x, lo, hi)` is a **compile-time error** **`E-TYP-FLOAT-NOT-TOTAL`**.
- Deriving `Eq`, `Ord`, or `Hash` on a record containing a raw `F32`/`F64` field is a **compile-time error** **`E-TYP-FLOAT-NOT-TOTAL`** (with a `MachineApplicable` suggestion to wrap the field in `TotalF64` or use `Decimal<S>`).

#### Explicit, Honest API on Raw `F32` / `F64` (`std.num`, Zone B/C)

Instead of hiding IEEE-754 traps behind `==` and `<`, `std.num` provides explicit, self-documenting methods:

```gift
// Frozen std.num — Explicit IEEE-754 Operations on F64 (symmetric API on F32)
export fn f64_approx_eq(a: F64, b: F64, eps: F64) -> Bool
// Semantics: !a.is_nan() && !b.is_nan() && eps.ieee_ge(0.0) && (a - b).abs().ieee_le(eps)
// Method syntax: a.approx_eq(b, eps = 1.0e-9)

export fn f64_approx_eq_rel(a: F64, b: F64, rel_eps: F64, abs_eps: F64) -> Bool
// Semantics: handles near-zero via abs_eps and large magnitudes via rel_eps * max(|a|, |b|)

export fn f64_total_cmp(a: F64, b: F64) -> Ordering
// Semantics: Exact IEEE 754-2008 §5.10 totalOrder predicate (with canonical NaN collapse in TotalF64)
// Method syntax: a.total_cmp(b)

export fn f64_ieee_eq(a: F64, b: F64) -> Bool   // Explicit IEEE-754 == (NaN != NaN, -0.0 == +0.0)
export fn f64_ieee_lt(a: F64, b: F64) -> Bool   // Explicit IEEE-754 <  (false if either is NaN)
export fn f64_ieee_le(a: F64, b: F64) -> Bool   // Explicit IEEE-754 <= (false if either is NaN)
export fn f64_ieee_gt(a: F64, b: F64) -> Bool   // Explicit IEEE-754 >  (false if either is NaN)
export fn f64_ieee_ge(a: F64, b: F64) -> Bool   // Explicit IEEE-754 >= (false if either is NaN)

export fn f64_is_nan(x: F64) -> Bool
export fn f64_is_finite(x: F64) -> Bool
export fn f64_is_infinite(x: F64) -> Bool
export fn f64_to_bits(x: F64) -> U64
export fn f64_from_bits(bits: U64) -> F64
export fn f64_to_total(x: F64) -> TotalF64
export fn f64_to_finite(x: F64) -> FiniteF64 ! FloatErr
```

### 3.3 Zero-Cost `TotalF64` & `TotalF32` (IEEE-754 `totalOrder` + Canonical NaN)

Whenever floats must be sorted, deduplicated, stored in a `Map`/`Set`, or embedded inside a `derive(Eq, Ord, Hash)` struct in Zone B/C, Gift provides zero-cost opaque wrappers in `std.num`:

```gift
export type TotalF64 = opaque F64   // #[repr(transparent)], 8 bytes, 0 overhead
export type TotalF32 = opaque F32   // #[repr(transparent)], 4 bytes, 0 overhead

export type FiniteF64 = opaque F64  // #[repr(transparent)], invariant: !is_nan && !is_infinite
export type FiniteF32 = opaque F32  // #[repr(transparent)], invariant: !is_nan && !is_infinite
```

#### Exact Canonicalization & Bit-Level Total Order Law

To guarantee that `TotalF64` satisfies **all 9 `OpsLaws`** (`Eq` equivalence, `Ord` total order consistent with `Eq`, and `Hash` congruence) **bit-identically across x86-64, ARM64, RISC-V, and Wasm**:

1. **Canonical NaN Collapse on Construction (`TotalF64.from_f64(x)` / `x.to_total()`):**
   - If `x.is_nan()`, replace `x` with the single **Canonical Quiet Positive NaN**:
     - `TotalF64`: `0x7FF8_0000_0000_0000_U64` (`+qNaN`, zero payload)
     - `TotalF32`: `0x7FC0_0000_U32` (`+qNaN`, zero payload)
   - All non-NaN bit patterns are preserved verbatim.
   - *Result:* Every NaN (quiet, signaling, negative, or hardware-payloaded) collapses to one canonical value. Thus `TotalF64(NaN) == TotalF64(NaN)` is **`true`**, `hash(TotalF64(NaN))` is 100% deterministic across CPUs, and `Map<TotalF64, V>` never leaks or corrupts entries!
2. **Exact IEEE 754-2008 §5.10 `totalOrder` Ordering:**
   On the canonicalized 64-bit word `b = to_bits(x)`, `TotalF64` defines the bijective sign-magnitude-to-two's-complement order key:
   $$\text{ord\_key}(b) = b \oplus \left(\text{arith\_shr}(b, 63) \gg_{\text{logical}} 1\right) \in \mathbb{Z}_{[-2^{63}, 2^{63}-1]}$$
   This exact branchless bijection yields the strict IEEE 754-2008 `totalOrder`:
   $$-\infty < -\text{finite} < -0.0 < +0.0 < +\text{finite} < +\infty < +\text{qNaN}_{\text{canon}}$$
3. **Trivial Congruence Proof (`Eq` $\iff$ `Ord == .Equal` $\iff$ `canonical_bits ==`):**
   - `Eq.eq(a, b)` $\equiv$ `a.canonical_bits() == b.canonical_bits()`
   - `Ord.cmp(a, b)` $\equiv$ `Ord.cmp(ord_key(a.canonical_bits()), ord_key(b.canonical_bits()))`
   - `Hash.hash(a, var h)` $\equiv$ `Hash.hash(a.canonical_bits(), var h)`
   - Because `ord_key` is a **strict bijection** on `U64` $\to$ `I64`:
     - `Eq.eq(a, b)` $\iff$ `a.canonical_bits() == b.canonical_bits()` $\iff$ `ord_key(a) == ord_key(b)` $\iff$ `Ord.cmp(a, b) == .Equal`.
     - `Eq.eq(a, b)` $\implies$ `Hash.hash(a, h)` feeds identical 8 bytes as `Hash.hash(b, h)`.
     - **Note on `-0.0` vs. `+0.0`:** Under IEEE-754 `totalOrder`, `-0.0 < +0.0`, so `TotalF64(-0.0) != TotalF64(+0.0)` and they hash distinctly — preserving `ord_eq_consistent` with zero contradiction! Callers who explicitly want `-0.0` merged into `+0.0` (e.g., histogram buckets) call `TotalF64.from_f64_norm_zero(x)` (which maps `-0.0` $\mapsto$ `+0.0` at construction time, preserving the exact same bit-level bijection invariant).
   - `FiniteF64` additionally guarantees `!is_nan && !is_infinite` at construction (`x.to_finite() -> FiniteF64 ! FloatErr`), normalizing `-0.0` $\mapsto$ `+0.0` so `FiniteF64` models a finite subset of $\mathbb{R}$ cleanly.

---

## 4. Canonical Standard Library Totality Verification Matrix (Lock A10.3)

Every core value type in Gift v1.0 is verified below against all three total effects (`Eq`, `Ord`, `Hash`) and their canonical mathematical representations:

| Type | Module & Zone | Underlying Representation | `Eq` Definition | `Ord` Definition | `Hash` Definition | Congruence & Totality Proof Status |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`Int`** (`I64`), `I8`, `I16`, `I32`, `I128` | `std.core` (Zone A) | Two's-complement signed integer | Bit/value equality | Standard $\le$ on $\mathbb{Z}$ | Little-endian fixed-width bytes | **Proven (`QF_LIA`)** — canonical bijection with $\mathbb{Z}$ |
| **`UInt`** (`U64`), `U8`, `U16`, `U32`, `U128` | `std.core` (Zone A) | Unsigned integer | Bit/value equality | Standard $\le$ on $\mathbb{N}$ | Little-endian fixed-width bytes | **Proven (`QF_LIA`)** — canonical bijection with $\mathbb{N}$ |
| **`Wrap<U>`**, **`Sat<U>`** | `std.num` (Zone A) | `opaque U` (`#[repr(transparent)]`) | Delegates to `U` | Delegates to `U` | Delegates to `U` | **Proven (`QF_LIA`)** — transparent wrapper |
| **`Decimal<const S: U8>`** | `std.num` (Zone A) | `opaque I128` (mantissa $m$ for $m \cdot 10^{-S}$) | $m_a = m_b$ (fixed same `S`) | $m_a \le m_b$ (monotone in $10^{-S} > 0$) | `I128` mantissa LE bytes | **Proven (`QF_LIA`)** — exact bijection at fixed `S` |
| **`Money<C: Currency>`** | `std.money` (Zone A) | `opaque Decimal<C.SCALE>` (0B phantom `C`) | Delegates to `Decimal<C.SCALE>` | Delegates to `Decimal<C.SCALE>` | Delegates to `Decimal<C.SCALE>` | **Proven (`QF_LIA`)** — cross-currency banned (`E-TYP-CURRENCY-MISMATCH`) |
| **`Qty<D: Dimension, const S: U8>`** | `std.units` (Zone A) | `opaque Decimal<S>` (0B phantom `D`) | Delegates to `Decimal<S>` | Delegates to `Decimal<S>` | Delegates to `Decimal<S>` | **Proven (`QF_LIA`)** — cross-dim banned (`E-TYP-DIM-MISMATCH`) |
| **`Str<const N: U64>`** & **`Text`** | `std.text` (Zone A / B) | Valid UTF-8 byte slice (`len` + UTF-8 bytes) | Exact active-length UTF-8 byte equality | Lexicographical unsigned UTF-8 byte order (= Unicode scalar value order!) | Length-prefixed active bytes `buf[0..len]` (**ignores capacity `N` & trailing zeroes**) | **Proven (Structural)** — UTF-8 preserves code-point order; `Str<16>("hi")` and `Str<64>("hi")` hash identically |
| **`Bytes`**, **`BoundedBytes<N>`**, **`[U8; N]`** | `std.bytes` (Zone A / B) | Unsigned byte sequence | Exact active-length byte equality | Lexicographical unsigned byte order | Length-prefixed active bytes `buf[0..len]` (**ignores capacity `N` & slack**) | **Proven (Structural)** — injective length-prefix encoding prevents prefix collisions |
| **`WallTime`** | `std.time` (Zone A) | `opaque I64` (UTC ns since Unix epoch) | `ns_a == ns_b` | `ns_a <= ns_b` | `I64` LE bytes | **Proven (`QF_LIA`)** — exact total chronological order |
| **`MonoTime`** | `std.time` (Zone A) | `opaque U64` (monotonic ns) | `ns_a == ns_b` | `ns_a <= ns_b` | `U64` LE bytes | **Proven (`QF_LIA`)** — exact monotonic order |
| **`Duration`** | `std.time` (Zone A) | `opaque U64` (non-negative ns) | `ns_a == ns_b` | `ns_a <= ns_b` | `U64` LE bytes | **Proven (`QF_LIA`)** — exact non-negative magnitude order |
| **`Bool`**, **`Char`**, **`Unit`** | `std.core` (Zone A) | 1-bit / Unicode scalar `U32` / 0-byte | Exact value equality | `false < true`; scalar order; `() == ()` | Canonical byte(s) | **Proven (`QF_LIA`)** |
| **`TotalF32`**, **`TotalF64`** | `std.num` (Zone B/C) | `opaque F32/F64` (canonical `+qNaN`) | Canonical bit equality | IEEE-754 `totalOrder` via `ord_key` | Canonical LE bits | **Proven (`QF_BV`)** — strict bijection on canonical bits |
| **`Option<T>`**, **`Result<T, E>`** | `std.core` (Zone A) | Tagged sum type | Discriminant + payload `Eq` | `None < Some(x)`; `Ok(x) < Err(e)` | Discriminant tag + payload `Hash` | **Proven (Inductive)** when `T, E: Eq/Ord/Hash` |
| **`Vec<T>`**, **`BoundedVec<T, N>`** | `std.coll` (Zone A / B) | Contiguous sequence of `T` | Length + elementwise `Eq` | Lexicographical elementwise `Ord` | Length + elementwise `Hash` | **Proven (Inductive)** when `T: Eq/Ord/Hash` |
| **`Set<T>`**, **`BoundedSet<T, N>`** | `std.coll` (Zone A / B) | Canonical set (`T: Eq + Hash`) | Cardinality + mutual membership | *(Requires `T: Ord`)* Lexicographical sorted-element order | Order-independent commutative mix (or sorted hash for `T: Ord`) | **Proven (Algebraic)** — `Set` equality/hash invariant to insertion order! |
| **`Map<K, V>`**, **`BoundedMap<K, V, N>`** | `std.coll` (Zone A / B) | Associative map (`K: Eq + Hash`) | Same key set + value `Eq` per key | *(Requires `K: Ord, V: Ord`)* Lexicographical sorted `(k, v)` order | Order-independent commutative `(k, v)` mix | **Proven (Algebraic)** — `Map` equality/hash invariant to insertion order! |

#### Deliberate Non-Implementors (Zero Accidental Footguns)

| Type | `Eq` | `Ord` | `Hash` | Constitutional Rationale |
| :--- | :---: | :---: | :---: | :--- |
| **`F32`**, **`F64`** | No | No | No | `NaN != NaN` breaks reflexivity & map invariants (`E-TYP-FLOAT-NOT-TOTAL`); use `.approx_eq()`, `.total_cmp()`, or `TotalF32`/`TotalF64`. |
| **`Secret<T>`**, **`SealedPii<T, S, P>`** | No* | No | No | Mode 3 CT IFC (Law 14): branching equality, tree ordering, and hash bucketing leak secret bits; use explicit `Secret.ct_eq(a, b)`. |
| **`StaleView<T, M>`** | No | No | No | Typestate soundness (`TS-CPS-1`): stale snapshots must be re-verified via `reenter<S>` or `.read_stale_copy()` before comparison. |
| **Closures (`fn(A) -> B`)**, **`Cont<A, B>`** | No | No | No | Function extensionality is undecidable (Law 11); continuations are affine linear resources. |

> **Subtlety Closed — `Str<N>` / `BoundedBytes<N>` Capacity Independence:** `Str<16>` and `Str<64>` are distinct types, so `Str<16> == Str<64>` requires explicit widening (`a.widen<64>() == b`) or `str_eq(a, b)`. Crucially, `Hash<Str<N>>` hashes **only the length prefix and active UTF-8 bytes `buf[0..len]`** — never the capacity `N` or unused trailing buffer bytes — ensuring `Str<N>` and `Text` produce identical hashes for equal strings (enabling zero-alloc `BoundedMap` lookup via borrowed `Str` views).

---

## 5. Part II — The Zero-Implicit-Widening Numeric Conversion Constitution (Lock A10.4 & A10.5)

### 5.1 Absolute Ban on Silent Promotion & Mixed-Type Arithmetic (`E-TYP-NO-IMPLICIT-WIDENING`)

In Gift v1.0, **every binary arithmetic, bitwise, shift-value, and comparison operator requires identical operand types** (with the sole explicit dimensional exceptions locked in Doc 31 & Doc 40: `WallTime + Duration -> WallTime`, `WallTime - WallTime -> Duration`, and exact dimensional multiplication/division `Qty<D1, S1> * Qty<D2, S2>` with explicit scale/rounding):

| Illegal Expression | Why Banned | Diagnostic | Canonical Gift v1.0 Fix |
| :--- | :--- | :--- | :--- |
| `u8_val + i64_val` | Silent unsigned-to-signed widening | `E-TYP-NO-IMPLICIT-WIDENING` | `Int.from(u8_val) + i64_val` or `u8_val.into() + i64_val` |
| `i32_val + i64_val` | Silent signed width promotion | `E-TYP-NO-IMPLICIT-WIDENING` | `i32_val.into() + i64_val` |
| `u64_val + i64_val` | Signed/unsigned ambiguity & overflow | `E-TYP-NO-IMPLICIT-WIDENING` | `I128.from(u64_val) + I128.from(i64_val)` or `Int.try_from(u64_val)? + i64_val` |
| `i64_val + f64_val` | Silent 11-bit precision loss above $2^{53}$ | `E-TYP-NO-IMPLICIT-WIDENING` | `i64_val.to_f64_lossy(.HalfEven) + f64_val` or `F64.try_from_exact(i64_val)? + f64_val` |
| `f32_val + f64_val` | Silent float width promotion | `E-TYP-NO-IMPLICIT-WIDENING` | `F64.from(f32_val) + f64_val` |
| `dec2 + dec4` (`Decimal<2> + Decimal<4>`) | Silent scale promotion / potential `I128` overflow or rounding | `E-TYP-NO-IMPLICIT-WIDENING` | `dec2.rescale<4>(.HalfEven)? + dec4` or `dec2 + dec4.rescale<2>(.HalfEven)?` |
| `wrap_u32 + raw_u32` | Mixing wrapping and checked arithmetic domains | `E-TYP-NO-IMPLICIT-WIDENING` | `wrap_u32 + Wrap.new(raw_u32)` or `wrap_u32.inner() + raw_u32` |
| `sat_i64 + raw_i64` | Mixing saturating and checked arithmetic domains | `E-TYP-NO-IMPLICIT-WIDENING` | `sat_i64 + Sat.new(raw_i64)` or `sat_i64.inner() + raw_i64` |
| `usd_amt + dec2` (`Money<Usd> + Decimal<2>`) | Unwrapping currency safety boundary | `E-TYP-CURRENCY-MISMATCH` | `usd_amt + Money<Usd>.from_decimal(dec2)` |
| `x as U8` | C/Rust lossy truncation cast | `E-SYN-NO-NUMERIC-AS-CAST` | `U8.try_from(x)?` or `U8.truncate_low(x)` |

> **Permanent Lock on `as`:** In Gift v1.0, the keyword `as` appears **exclusively** in import aliases (`use std.time as time`) and pattern bindings (`Pat as name`). Numeric `expr as Type` is **permanently non-existent** in the grammar and type system.

### 5.2 The Four Exact, Unambiguous Conversion Laws

Gift v1.0 replaces C implicit promotion and Rust `as` with **four orthogonal, self-documenting conversion mechanisms**:

---

#### Law N1 — Lossless Widening: `.into()` & `Dst.from(x)` (Infallible, Zero-Cost, Exact)

A conversion `Src -> Dst` is granted a `coherent handle for Into<Src, Dst>` in `std.num` **if and only if** it is a **total, injective, zero-precision-loss mathematical embedding** ($\forall x \in \text{Src}.\; \text{val}(\text{into}(x)) = \text{val}(x)$):

```gift
// Both call styles are identical (Dst.from(x) is a static associated helper on Dst calling Into<Src, Dst>.into(x)):
let a: U8 = 42
let b: Int = Int.from(a)     // Explicit target type at call site (recommended in complex expressions)
let c: Int = a.into()        // Bidirectional target type inferred from `let c: Int`
```

**Complete Frozen Lossless Widening DAG (`std.num`):**

| Source Type | Exact Lossless `Into` Targets | Explicitly **EXCLUDED** (Not Lossless!) |
| :--- | :--- | :--- |
| **`U8`** | `U16`, `U32`, `U64` (`UInt`), `U128`, `I16`, `I32`, `I64` (`Int`), `I128`, `Decimal<0>`, `F32` (B/C), `F64` (B/C) | `I8` (128..255 overflows `I8`) |
| **`U16`** | `U32`, `U64` (`UInt`), `U128`, `I32`, `I64` (`Int`), `I128`, `Decimal<0>`, `F32` (B/C), `F64` (B/C) | `I16` (overflows), `U8` (narrowing) |
| **`U32`** | `U64` (`UInt`), `U128`, `I64` (`Int`), `I128`, `Decimal<0>`, `F64` (B/C) | **`F32`** (24-bit mantissa loses precision above $2^{24}$!), `I32` |
| **`U64` (`UInt`)** | `U128`, `I128`, `Decimal<0>` | **`F64`** (53-bit mantissa loses precision above $2^{53}$!), `I64` |
| **`U128`** | *(none — widest unsigned)* | `I128`, `Decimal<0>` (`I128` max is $2^{127}-1$), `F64` |
| **`I8`** | `I16`, `I32`, `I64` (`Int`), `I128`, `Decimal<0>`, `F32` (B/C), `F64` (B/C) | All unsigned types (negative values) |
| **`I16`** | `I32`, `I64` (`Int`), `I128`, `Decimal<0>`, `F32` (B/C), `F64` (B/C) | All unsigned types |
| **`I32`** | `I64` (`Int`), `I128`, `Decimal<0>`, `F64` (B/C) | **`F32`** (loses precision above $2^{24}$!), all unsigned |
| **`I64` (`Int`)** | `I128`, `Decimal<0>` | **`F64`** (loses precision above $2^{53}$!), all unsigned |
| **`I128`** | `Decimal<0>` (exact `opaque I128` wrapper) | All narrower / unsigned / float types |
| **`F32`** (Zone B/C) | `F64` (exact IEEE-754 widening; signaling/quiet NaN preserved) | All integer/decimal types |
| **`TotalF32`** (Zone B/C) | `TotalF64` (exact widening preserving canonical `+qNaN`) | Raw `F32`/`F64` via explicit `.inner()` |
| **`Str<N>`** | `Str<M>` (when `N <= M`, via `s.widen<M>()`) and `Text` (Zone B) | Narrowing `Str<M> -> Str<N>` (fallible) |

**SMT Soundness Guarantee:** Because every `Into<Src, Dst>` edge in `std.num` is strictly value-preserving, `P6` encodes `Int.from(x)` as the mathematical identity on $\mathbb{Z}$ with the range fact `min(Src) <= result <= max(Src)` automatically injected into the `QF_LIA` context!

---

#### Law N2 — Explicit Fallible Narrowing: `Dst.try_from(x)` -> `Dst ! Overflow`

Every narrowing, cross-sign, or bounded integer/decimal conversion uses `TryInto<Src, Dst, Overflow>` (invoked ergonomically as `Dst.try_from(x)` or `x.try_into()`):

```gift
// Frozen std.num — Explicit Fallible Narrowing
export type Overflow = {
  source_type: Str<16>,   // Zero-alloc compile-time tag in diagnostics/logs (erased in core_m0 if unused)
  target_type: Str<16>,
} derive(Eq, Ord, Hash, Codec)

// Ergonomic usage with unified `?` and `catch`:
fn parse_port(raw: Int) -> U16 ! Overflow {
  U16.try_from(raw)
}

fn clamp_or_fail(x: Int) -> U8 ! Overflow {
  let byte = U8.try_from(x)?      // Fails cleanly with Overflow if x < 0 || x > 255
  byte
}
```

**Synergy with Flow-SMT (`P1.0`) — Zero-Overhead Proven Narrowing (`Dst.from_proven(x)`):**
When path conditions already prove that `x` is in-bounds, developers do not need a redundant `! Overflow` error path:
```gift
fn to_byte_proven(x: Int) -> U8 {
  if x >= 0 && x <= 255 {
    U8.from_proven(x)   // P1.0 Flow-SMT proves 0 <= x <= 255 -> infallible, 0 runtime check!
  } else {
    0
  }
}
```
If the Flow-SMT context cannot prove `min(Dst) <= x <= max(Dst)`, `U8.from_proven(x)` fails at compile time with `E-TYP-ARITH-UNPROVEN-OVERFLOW` and a `MachineApplicable` fix to `U8.try_from(x)?`.

**Explicit Lossy / Bit-Level Escape Hatches (Never Hidden Behind `as`):**
When low-level cryptography, networking, or hashing genuinely requires truncation, clamping, or bit-reinterpretation, the intent is spelled out verbatim:
- `U8.truncate_low(x: U64) -> U8` — explicit bitmask (`x & 0xFF`).
- `U8.saturating_from(x: Int) -> U8` — explicit clamp to `[0, 255]`.
- `I64.from_bits_u64(bits: U64) -> I64` / `U64.from_bits_i64(bits: I64) -> U64` — explicit two's-complement bitcast.
- `I64.to_f64_lossy(x: I64, mode: RoundingMode) -> F64` (Zone B/C) and `F64.try_from_exact(x: I64) -> F64 ! PrecisionLoss` (Zone B/C, succeeds iff $|x| \le 2^{53}$ or trailing bits are zero).

---

#### Law N3 — Explicit Rounding & Rescaling: `dec.rescale<S2>(.HalfEven)`

Changing the decimal scale of `Decimal<S>` or `Qty<D, S>`, or converting `F32`/`F64` to integers/decimals, **never** happens implicitly and **never** uses a hidden default rounding mode:

```gift
// Frozen std.num — Explicit Rescaling & Rounding
export type RoundingMode = HalfEven | HalfUp | Floor | Ceiling | Truncate

// Method syntax (delegates to std.num.dec_rescale<Sin, Sout>):
// dec.rescale<Sout>(mode: RoundingMode) -> Decimal<Sout> ! Overflow
let raw_rate: Decimal<4> = 19.9950
let billed: Decimal<2> = raw_rate.rescale<2>(.HalfEven)?   // 20.00 (banker's rounding)
let exact_up: Decimal<4> = billed.rescale<4>(.HalfEven)?   // 20.0000 (may still overflow I128 if |m| * 10^2 > I128::MAX)

// Exact rescaling without rounding (fails with NumErr.InexactScale if any non-zero digit would be dropped):
let exact_down: Decimal<2> = raw_rate.rescale_exact<2>()?  // Fails with .InexactScale (since 50 != 0)
```

**Key Laws on `rescale` & Float Rounding:**
1. **Single-Rounding `I256` `0x08 EuclidScale`:** Every `rescale`, `dec_mul`, `dec_div`, `qty_mul`, `qty_div`, and `fx_convert` executes in exact `I256` with a single Euclidean division/rounding step (`0x08 EuclidScale`), eliminating double-rounding drift.
2. **Even Scale-Up (`S1 < S2`) Is Checked (`! Overflow`):** Widening `Decimal<2>` to `Decimal<4>` multiplies the `I128` mantissa by $10^2$. If `|m| > I128::MAX / 100`, it returns `fail .Overflow` rather than wrapping silently. When Flow-SMT proves `|m| <= I128::MAX / 10^(S2 - S1)`, `dec.rescale_proven<S2>(.HalfEven)` compiles infallibly.
3. **Float-to-Integer / Float-to-Decimal (Zone B/C Only):**
   - `f.to_i64(mode: RoundingMode) -> I64 ! FloatConvErr` where `FloatConvErr = IsNan | IsInfinite | OutOfRange`.
   - `f.to_decimal<S>(mode: RoundingMode) -> Decimal<S> ! FloatConvErr`.
   - Zero silent `NaN -> 0` or `Inf -> I64::MAX` truncation!

---

#### Law N4 — Contextual Untyped Numeric Literals & Compile-Time Range Fit (`E-TYP-LITERAL-OUT-OF-RANGE`)

Zero-implicit-widening does **not** force ugly type suffixes on every constant (`42u8`, `0i128`). Gift uses **bidirectional contextual literal typing (`P1.0`)** with exact arbitrary-precision compile-time range and scale checking:

1. **Untyped Literal Representation in `P1.0`:**
   - `IntLit` (`42`, `0xFF`, `1_000_000`) is parsed into an exact arbitrary-precision mathematical integer $v \in \mathbb{Z}$ with type variable `?IntLit`.
   - `DecimalLit` (`19.99`, `0.0005`, `3.14159`) is parsed into an exact rational pair $(m \in \mathbb{Z}, k \in \mathbb{N})$ representing $m \cdot 10^{-k}$ with type variable `?DecLit`.
   - **Unary Negation Folding (Pre-Range-Check):** Unary `-` immediately applied to an untyped `IntLit` or `DecimalLit` folds directly into the literal's exact signed value **before** range checking!
     - `let min_i8: I8 = -128` $\implies$ folds to $-128 \in [-128, 127]$ $\implies$ **VALID!** (Avoids the classic parser bug where `128` overflows `I8` before negation is applied.)
     - `let bad_i8: I8 = -129` $\implies$ folds to $-129 \notin [-128, 127]$ $\implies$ **`E-TYP-LITERAL-OUT-OF-RANGE`**.
     - `let bad_u8: U8 = -1` $\implies$ folds to $-1 \notin [0, 255]$ $\implies$ **`E-TYP-LITERAL-OUT-OF-RANGE`**.

2. **Contextual Resolution & Range/Scale Checks:**
   - **Integer Targets (`I8..I128`, `U8..U128`, `Wrap<U>`, `Sat<U>`):**
     - `let x: U8 = 42` $\implies$ `42 ∈ [0, 255]` $\implies$ typed as `U8(42)`.
     - `let x: U8 = 256` $\implies$ `256 ∉ [0, 255]` $\implies$ **`E-TYP-LITERAL-OUT-OF-RANGE`**.
     - `let a: U8 = 10; let b = a + 5` $\implies$ `5` adopts expected type `U8` from `a + _`, verified `5 ∈ [0, 255]` $\implies$ `b: U8` (zero noise!).
     - `let b = a + 300` $\implies$ `300` adopts expected type `U8`, fails range check $\implies$ **`E-TYP-LITERAL-OUT-OF-RANGE`**.
   - **Fixed-Scale Decimal Targets (`Decimal<S>`, `Money<C>`, `Qty<D, S>`):**
     - Both `IntLit` ($k = 0$) and `DecimalLit` ($m \cdot 10^{-k}$) are accepted when:
       1. **Zero Silent Scale Truncation:** $k_{\text{reduced}} \le S$ (after stripping trailing fractional zeroes, e.g., `19.900` has $k_{\text{reduced}} = 1 \le 2$, valid for `Decimal<2>`, whereas `19.995` has $k_{\text{reduced}} = 3 > 2$ $\implies$ **`E-TYP-LITERAL-OUT-OF-RANGE`** with message `"literal 19.995 has 3 fractional digits, exceeding Decimal<2> scale"`!).
       2. **Exact `I128` Mantissa Fit:** $m \cdot 10^{S - k} \in [-2^{127}, 2^{127}-1]$; otherwise **`E-TYP-LITERAL-OUT-OF-RANGE`**.
     - Example: `let price: Money<Usd> = 19.99` $\implies$ `Usd.SCALE == 2`, $k = 2 \le 2$, mantissa `1999` fits `I128` $\implies$ **VALID!**
     - Example: `let bad: Money<Jpy> = 10.5` $\implies$ `Jpy.SCALE == 0`, $k = 1 > 0$ $\implies$ **`E-TYP-LITERAL-OUT-OF-RANGE`**!
   - **Float Targets (`F32`, `F64`, `TotalF32`, `TotalF64`, `FiniteF32`, `FiniteF64`) — Zone B/C Only:**
     - Accepts `DecimalLit` (and `IntLit` when explicitly annotated as `F32`/`F64`, e.g., `let x: F64 = 1`) using IEEE-754 round-to-nearest-even (`E-TYP-LITERAL-OUT-OF-RANGE` if magnitude overflows to `±Inf`, e.g., `let x: F32 = 1e40`).
     - Using a float target in Zone A fails with **`E-TYP-FLOAT-IN-ZONE-A`**.

3. **Unconstrained Literal Defaulting Rules (Zero Ambiguity, Zero Silent Float Leaks):**
   - **Unconstrained `IntLit`** (e.g., `let n = 42`): Defaults to **`Int`** (`I64`) if $v \in [-2^{63}, 2^{63}-1]$. If $|v|$ exceeds `I64` bounds (e.g., `let big = 10_000_000_000_000_000_000`), emits **`E-TYP-LITERAL-OUT-OF-RANGE`** suggesting explicit `: U64`, `: I128`, or `: U128` annotation.
   - **Unconstrained `DecimalLit`** (e.g., `let x = 19.99` with no surrounding type context): **NEVER** silently defaults to `F64`! Emits **`E-TYP-AMBIGUOUS-NUMERIC-LITERAL`** with `MachineApplicable` fixes proposing `: Decimal<2>` (matching the literal's exact scale `k`) or (in Zone B/C) `: F64`. This permanently prevents a financial developer from accidentally creating an IEEE-754 float by writing `let fee = 0.025`.

---

## 6. Formal Type-Checking & Proof-Obligation Rules

Let $\Gamma$ be the typing environment, $Z \in \{\text{ZoneA}, \text{ZoneB}, \text{ZoneC}\}$ the current compilation zone, and $\mathcal{I}(T) = [\text{min}(T), \text{max}(T)]$ the exact integer range of numeric type $T$.

### 6.1 Contextual Numeric Literal Rules (`P1.0`)

$$\frac{v \in \mathbb{Z} \quad T \in \{\text{I8..I128}, \text{U8..U128}, \text{Wrap}\langle U \rangle, \text{Sat}\langle U \rangle\} \quad v \in \mathcal{I}(T)}{\Gamma; Z \vdash \text{IntLit}(v) \Leftarrow T} \quad \text{(T-IntLit-Check)}$$

$$\frac{v \in \mathbb{Z} \quad v \notin \mathcal{I}(T)}{\Gamma; Z \vdash \text{IntLit}(v) \Leftarrow T \;\leadsto\; \text{ERR}(\texttt{E-TYP-LITERAL-OUT-OF-RANGE})} \quad \text{(T-IntLit-OOR)}$$

$$\frac{m \cdot 10^{-k} \text{ reduced to } m' \cdot 10^{-k'} \quad k' \le S \quad m' \cdot 10^{S - k'} \in \mathcal{I}(\text{I128})}{\Gamma; Z \vdash \text{DecimalLit}(m, k) \Leftarrow \text{Decimal}\langle S \rangle} \quad \text{(T-DecLit-Check)}$$

$$\frac{T \in \{\text{F32}, \text{F64}, \text{TotalF32}, \text{TotalF64}, \text{FiniteF32}, \text{FiniteF64}\} \quad Z = \text{ZoneA}}{\Gamma; Z \vdash e \Leftarrow T \;\leadsto\; \text{ERR}(\texttt{E-TYP-FLOAT-IN-ZONE-A})} \quad \text{(T-Float-ZoneA-Ban)}$$

### 6.2 Strict Same-Type Binary Operator & Total Comparison Rules (`P1.0`)

$$\frac{\Gamma; Z \vdash e_1 \Rightarrow T_1 \quad \Gamma; Z \vdash e_2 \Rightarrow T_2 \quad T_1 \neq T_2 \quad T_1, T_2 \in \text{Numeric}}{\Gamma; Z \vdash e_1 \oplus e_2 \;\leadsto\; \text{ERR}(\texttt{E-TYP-NO-IMPLICIT-WIDENING})} \quad \text{(T-No-Implicit-Widen)}$$

$$\frac{\Gamma; Z \vdash e_1 \Rightarrow T \quad \Gamma; Z \vdash e_2 \Leftarrow T \quad T \in \{\text{F32}, \text{F64}\} \quad \text{op} \in \{==, !=, <, \le, >, \ge\}}{\Gamma; Z \vdash e_1 \;\text{op}\; e_2 \;\leadsto\; \text{ERR}(\texttt{E-TYP-FLOAT-NOT-TOTAL})} \quad \text{(T-Float-Cmp-Ban)}$$

$$\frac{\Gamma; Z \vdash e_1 \Rightarrow T \quad \Gamma; Z \vdash e_2 \Leftarrow T \quad \text{coherent}(\text{Ord}\langle T \rangle) \quad \text{op} \in \{<, \le, >, \ge\}}{\Gamma; Z \vdash e_1 \;\text{op}\; e_2 \Rightarrow \text{Bool}} \quad \text{(T-Ord-Total)}$$

### 6.3 Manual `coherent handle` Law Verification Rule (`P6`)

For any manual `coherent handle for E<T>` where $E \in \{\text{Eq}, \text{Ord}, \text{Hash}\}$:
1. `P1.5` verifies Ordered Covered-Type orphan rule (`E-TYP-ORPHAN`), open-world non-overlap (`E-TYP-OVERLAP`), and super-effect consistency (`E-TYP-DRV-SUPER-MISMATCH`).
2. `P6` synthesizes the exact `OpsLaws` verification conditions for `E<T>` and submits them to Tier 1/2 SMT (`QF_LIA`/`QF_BV`) unless an explicit `spec` block provides `by induction(...)`, `by dst(...)`, or `by trust(...)`.
3. Failure to discharge emits **`E-TYP-UNPROVEN-EQ-ORD-HASH-LAW`** with the concrete counterexample model from the solver.

---

## 7. Rust-0 Lowering, Memory Layout & Zero-Overhead Guarantees (`P7`)

All Class A10 constructs compile to **100% safe, `-F unsafe_code` Rust-0** with **zero runtime vtables**, **zero heap allocation in Zone A**, and **`+0` LOC added to Wall 2 `gift-verifier`**:

| Gift v1.0 Construct | Rust-0 Monomorphized Lowering (`P7`) | Memory / CPU Overhead |
| :--- | :--- | :--- |
| `Eq<T>`, `Ord<T>`, `Hash<T>` | Static Rust traits `GiftEq`, `GiftOrd: GiftEq`, `GiftHash: GiftEq` (zero `dyn`, zero `PartialEq`/`PartialOrd` leakage) | **0% vtable, 0 alloc**, identical to native `cmp`/`eq` instructions |
| `TotalF64` / `TotalF32` | `#[repr(transparent)] pub struct TotalF64(f64);` with canonical NaN collapse on construction (`if x.is_nan() { f64::from_bits(0x7FF8_0000_0000_0000) } else { x }`) and branchless `ord_key` (`let b = self.0.to_bits() as i64; b ^ (((b >> 63) as u64) >> 1) as i64`) | **0B wrapper overhead**, 3-cycle branchless `cmp`, 100% cross-CPU deterministic `Hash` |
| `Int.from(u8_val)` / `u8_val.into()` | Inlined lossless Rust `i64::from(u8_val)` (`movzx` / `movsx`) | **0 runtime checks**, 1 CPU instruction |
| `U8.try_from(i64_val)` | `u8::try_from(i64_val).map_err(\|_\| Overflow { ... })` | 1 branch (`cmp` + `ja`), zero panic |
| `U8.from_proven(i64_val)` | `P1.0` Flow-SMT proof certificate + `debug_assert!`, lowered via safe `u8::try_from(x).unwrap_or_else(\|_\| unreachable!())` elided by LLVM range metadata | **0 runtime branches** after LLVM DCE |
| `dec.rescale<S2>(.HalfEven)` | `gift_core::euclid_scale_i256(dec.0, S1, S2, RoundingMode::HalfEven)` | Exact single-rounding `I256`, `#![no_std]`, zero `unsafe` |
| `let x: U8 = 42` | Constant-folded at `P1.0` to `42u8` | **0 runtime cost** |

---

## 8. Unified Diagnostic Catalog Additions (`gift.diag.v1`)

Class A10 adds **6 orthogonal diagnostic codes** to `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (with `MachineApplicable` patches wherever an unambiguous rewrite exists):

| Code | Severity | Pass | Fixability | `spec_immutable` | Trigger Condition |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **`E-TYP-LITERAL-OUT-OF-RANGE`** | `E` | `P1.0` | `Man` / `MA` | `false` | Untyped `IntLit` or `DecimalLit` exceeds target type's numeric range, overflows `F32`/`F64` to `±Inf`, or has more reduced fractional digits than `Decimal<S>`/`Money<C>`/`Qty<D, S>` scale `S`. |
| **`E-TYP-NO-IMPLICIT-WIDENING`** | `E` | `P1.0` | `MA` | `false` | Binary arithmetic, bitwise, or comparison operator combines distinct numeric types (`U8 + I64`, `I64 + F64`, `Decimal<2> + Decimal<4>`, `Wrap<U32> + U32`). |
| **`E-TYP-FLOAT-NOT-TOTAL`** | `E` | `P1.0` | `MA` | `false` | Raw `F32` or `F64` used with `==`/`!=`/`<`/`<=`/`>`/`>=`, `derive(Eq/Ord/Hash)`, or a generic bound requiring `Eq`/`Ord`/`Hash` (`Map<F64, V>`, `Set<F64>`, `sort()`). |
| **`E-TYP-FLOAT-IN-ZONE-A`** | `E` | `P1.0` | `Man` | `false` | `F32`, `F64`, `TotalF32`, `TotalF64`, `FiniteF32`, or `FiniteF64` used inside Zone A `core_m0` code. |
| **`E-TYP-UNPROVEN-EQ-ORD-HASH-LAW`** | `E` | `P6` | `Man` | `true` | Manual `coherent handle` for `Eq<T>`, `Ord<T>`, or `Hash<T>` fails to discharge its mandatory `OpsLaws` proof obligations (`eq_reflexive`, `ord_eq_consistent`, `hash_congruence`, etc.). |
| **`E-TYP-AMBIGUOUS-NUMERIC-LITERAL`** | `E` | `P1.0` | `MA` | `false` | Unconstrained `DecimalLit` (e.g., `let x = 19.99`) has no contextual target type; refuses silent default to `F64`. |

### Concrete `gift.diag.v1` JSON Payloads

#### Example 1: `E-TYP-LITERAL-OUT-OF-RANGE`
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-LITERAL-OUT-OF-RANGE",
  "severity": "error",
  "pass": "P1.0",
  "span": { "file": "src/packet.gift", "line": 12, "col": 16, "end_col": 19 },
  "message": "numeric literal `256` is out of range for type `U8` (valid range: `0..=255`)",
  "notes": [
    "Gift checks untyped numeric literals against their target type's exact range at compile time."
  ],
  "suggestions": [
    {
      "applicability": "MaybeIncorrect",
      "message": "widen the binding type to `U16` if values above 255 are expected",
      "replacement": "let hdr_len: U16 = 256"
    }
  ]
}
```

#### Example 2: `E-TYP-NO-IMPLICIT-WIDENING`
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-NO-IMPLICIT-WIDENING",
  "severity": "error",
  "pass": "P1.0",
  "span": { "file": "src/ledger.gift", "line": 44, "col": 15, "end_col": 27 },
  "message": "cannot add `Decimal<2>` and `Decimal<4>` without explicit rescaling",
  "suggestions": [
    {
      "applicability": "MachineApplicable",
      "message": "rescale left operand to `Decimal<4>` explicitly",
      "replacement": "subtotal.rescale<4>(.HalfEven)? + tax_fine"
    },
    {
      "applicability": "MachineApplicable",
      "message": "round right operand to `Decimal<2>` with banker's rounding",
      "replacement": "subtotal + tax_fine.rescale<2>(.HalfEven)?"
    }
  ]
}
```

#### Example 3: `E-TYP-FLOAT-NOT-TOTAL`
```json
{
  "schema": "gift.diag.v1",
  "code": "E-TYP-FLOAT-NOT-TOTAL",
  "severity": "error",
  "pass": "P1.0",
  "span": { "file": "src/rank.gift", "line": 19, "col": 11, "end_col": 24 },
  "message": "raw `F64` does not implement `Ord` or `Hash` (IEEE-754 `NaN` violates totality)",
  "suggestions": [
    {
      "applicability": "MachineApplicable",
      "message": "use `TotalF64` (IEEE-754 totalOrder with canonical NaN) for sorting and map keys",
      "replacement": "scores.map(x => x.to_total()).sort()"
    },
    {
      "applicability": "MachineApplicable",
      "message": "for approximate float equality, use `.approx_eq(other, eps: ...)`",
      "replacement": "a.approx_eq(b, eps: 1.0e-9)"
    }
  ]
}
```

---

## 9. End-to-End Worked Examples (Gift v1.0)

### 9.1 Zone B Scientific Sorting & Histogram Map with `TotalF64` (Zero `NaN` Corruption)

```gift
use std.num.{ F64, TotalF64 }
use std.coll.{ Vec, Map }

// Raw F64: explicit approximate comparison & total_cmp
export fn converged(prev: F64, next: F64) -> Bool {
  prev.approx_eq(next, eps: 1.0e-12)
}

// TotalF64: total Eq + Ord + Hash, safe in sort() and Map keys
export fn top_scores(samples: Vec<F64>) -> (sorted: Vec<TotalF64>, freq: Map<TotalF64, UInt>) {
  let totals = samples.map(x => x.to_total())
  let sorted = totals.sort()
  var freq: Map<TotalF64, UInt> = [:]
  for s in totals {
    let prev = freq.get(s) ?? 0
    freq.insert(s, prev +? 1)
  }
  (sorted: sorted, freq: freq)
}
```

### 9.2 Zone A Financial & Multi-Width Integer Conversions (Zero Implicit Widening)

```gift
use std.num.{ Decimal, Overflow, RoundingMode }
use std.money.{ Money, Usd }

export fn compute_invoice(
  qty_u8: U8,
  unit_price: Decimal<4>,
  discount_bps: U16,
) -> (total: Money<Usd>, capped_qty: U8) ! Overflow {
  // 1. Contextual untyped literals checked at compile time:
  let min_qty: U8 = 1            // Valid: 1 in 0..=255
  let max_qty: U8 = 255          // Valid: 255 in 0..=255
  // let bad: U8 = 256           // Compile Error: E-TYP-LITERAL-OUT-OF-RANGE

  // 2. Lossless widening via Int.from / .into():
  let qty_i64: Int = Int.from(qty_u8)
  let qty_dec: Decimal<0> = qty_i64.into()

  // 3. Explicit single-rounding I256 rescaling (no silent Decimal<0> + Decimal<4>):
  let line_4: Decimal<4> = qty_dec.rescale<4>(.HalfEven)? *? unit_price
  let line_2: Decimal<2> = line_4.rescale<2>(.HalfEven)?

  // 4. Explicit fallible narrowing back to U8:
  let adjusted_i64 = qty_i64 +? 0
  let capped_qty: U8 = U8.try_from(adjusted_i64)?

  // 5. Explicit currency boundary (Money<Usd> requires Decimal<2>):
  let total = Money<Usd>.from_decimal(line_2)
  (total: total, capped_qty: capped_qty)
}
```

---

## 10. Permanent 25-Point Supreme Audit Constitution Sign-Off & ADR Anchor

| Constitutional Law | Class A10 Verification | Status |
| :--- | :--- | :---: |
| **Law 1 (Zero-Fear-of-Backend-Complexity)** | Bidirectional literal checking, `P6` `OpsLaws` proof obligation synthesis, and `U8.from_proven` Flow-SMT discharge absorb complexity into the compiler while keeping user code clean. | **PASS** |
| **Law 2 (Pure Design First)** | Zero `.rs` files modified or compiled; pure Milestone 40 specification lock. | **PASS** |
| **Law 3 (Full Rationale Preservation)** | All trade-offs (`PartialEq`/`PartialOrd` elimination, `-0.0 < +0.0` `totalOrder` vs. `from_f64_norm_zero`, `I64 -> F64` exclusion from `Into`, banning `DecimalLit` silent default to `F64`) permanently recorded. | **PASS** |
| **Law 4 (Zero-`@` Surface)** | `+0` `@` tokens introduced. | **PASS** |
| **Law 5 (7 Irreducible Constructs)** | Uses only existing `type`, `effect`, `fn`, `handle`, `spec`. | **PASS** |
| **Law 6 (30 Global Keywords Freeze)** | `+0` global keywords; `as` stays strictly banned for numeric casts. | **PASS** |
| **Law 7 (Lexer-Enforced Naming)** | All types/effects/variants are `UpperIdent` (`TotalF64`, `RoundingMode`, `HalfEven`, `Overflow`); all methods/fields are `LowerIdent` (`approx_eq`, `total_cmp`, `try_from`, `rescale`). | **PASS** |
| **Law 8 (Zero-Turbofish `<T>`)** | `dec.rescale<2>(.HalfEven)` and `Money<Usd>` use clean `<T>` zero-turbofish syntax. | **PASS** |
| **Law 12 (Dual-Wall & `{syn, sha2}` Wall 2 Hygiene)** | `+0` LOC and `+0` crates added to Wall 2 `gift-verifier`; floats quarantined out of Zone A (`+0` `QF_FP` in Wall 2). | **PASS** |
| **Law 13 (Strict Evidence Lattice)** | Manual `Eq`/`Ord`/`Hash` handles discharge `OpsLaws` honestly (`Proven > Dst > Trust`); zero proof laundering. | **PASS** |
| **Law 14 (3-Zone / Mode 3 Isolation)** | Raw & total floats quarantined strictly to Zone B/C (`E-TYP-FLOAT-IN-ZONE-A`); `Secret<T>` excluded from `Ord`/`Hash` (CT IFC). | **PASS** |
| **Law 20 (Financial & Dimensional Exactness)** | `Decimal<S>`, `Money<C>`, `Qty<D, S>` satisfy total `Eq`/`Ord`/`Hash`; cross-scale and cross-currency implicit promotion statically banned; single-rounding `I256` `0x08 EuclidScale` enforced. | **PASS** |
| **Law 23 (Diagnostic Excellence)** | 6 orthogonal `gift.diag.v1` codes (`E-TYP-LITERAL-OUT-OF-RANGE`, `E-TYP-NO-IMPLICIT-WIDENING`, `E-TYP-FLOAT-NOT-TOTAL`, `E-TYP-FLOAT-IN-ZONE-A`, `E-TYP-UNPROVEN-EQ-ORD-HASH-LAW`, `E-TYP-AMBIGUOUS-NUMERIC-LITERAL`) with `MachineApplicable` patches. | **PASS** |
| **Law 25 (100% Zero-Drift SSOT)** | Fully synchronized with M33 Doc 15 (`std.ops`), M34 Doc 19 (`std.num`/`std.money`/`std.time`/`std.text`), M35 Doc 31 (`Qty<D, S>`), M36 Doc 37 (`IntLit`/`DecimalLit`), Doc 40 (`0x08 EuclidScale`), and Doc 44 (`gift.diag.v1`). | **PASS** |

> **Proposed ADR Anchor (M40 Part 11):** **`ADR-094`** — *Eliminating `PartialEq`/`PartialOrd` via Provable Total `Eq`/`Ord`/`Hash`, Zone B/C IEEE-754 Float Quarantine (`TotalF64`), and Zero-Implicit-Widening Numeric Conversion Laws*.
