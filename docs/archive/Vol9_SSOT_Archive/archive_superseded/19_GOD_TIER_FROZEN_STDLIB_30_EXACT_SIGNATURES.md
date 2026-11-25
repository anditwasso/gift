# 19. Frozen 30-Module Standard Library — Exact M33 API & `spec` Signature Catalog

**Pure Unified Gift v1.0 — Normative Standard Library Specification (Milestone 33 / M34 Lock)**  
**Status:** Frozen Normative API Catalog (Pure Design Only · Zero Rust Implementation)  
**Invariants:** 30 Frozen `std.*` Modules · Zero `@` Attributes · Strictly 30 Global Reserved Words · `UpperIdent` Types/Effects/Constructors · `LowerIdent` Functions/Fields/Modules · Zero `::` Path Separators (`.` Only) · Zero `unsafe` in Zone A/B · +0 LOC to Wall 2 TCB

---

## 0. M33 Standard Library Constitution & Cross-Module Invariants

### 0.1 Lexicon, Syntax & Type Discipline
1. **30 Global Reserved Words Only:** `use`, `type`, `effect`, `fn`, `handle`, `spec`, `design`, `export`, `as`, `let`, `var`, `if`, `else`, `match`, `in`, `for`, `while`, `break`, `continue`, `return`, `with`, `when`, `fail`, `catch`, `is`, `parallel`, `race`, `self`, `true`, `false`. All other modifiers (`coherent`, `opaque`, `const`, `out`, `states`, `from`, `init`, `on`, `by`, `must`, `forbid`, `conserves`, `eventually`, `unique`, `within`, `residual`, `example`, `property`, `simulate`, `extern`, `timeout`, `compensate`, `decide`) are strictly contextual.
2. **Namespace Partition (Lexer-Enforced):**
   - `UpperIdent` (`[A-Z][A-Za-z0-9]*`, PascalCase, no `_`): 100% of Types, Effects, Designs, Constructors, and Error variants.
   - `LowerIdent` (`[a-z_][a-z0-9_]*`, snake_case): 100% of functions, methods, fields, parameters, `on` transitions, and modules.
3. **Canonical Primitives:** `Unit` (`()`), `Never`, `Bool`, `Char`, `I8..I128`, `Int`, `U8..U128`, `UInt`, `F32`, `F64`, `Decimal<S>`, `Wrap<U>`, `Sat<U>`, `Text`, `Str<N>`, `Bytes`, `BoundedBytes<N>`, `[U8; N]`, `WallTime`, `MonoTime`, `Duration`, `Option<T>` (`T?`), `Result<T, E>`, `Vec<T>`, `BoundedVec<T, N>`, `Map<K, V>`, `BoundedMap<K, V, N>`, `Set<T>`, `BoundedSet<T, N>`, `Stream<T>`.
4. **Effect & Error Discipline:**
   - Fallible returns use `-> T ! E` (desugaring to 0-shot `Fail<E>` row-effect).
   - Non-error capability/context effects use `with Eff1 + Eff2` (e.g., `with Db`, `with Tenant`, `with Session<Admin> + Tenant`).
   - Polymorphic contracts are `effect` declarations marked `!CPS` and implemented via globally unique `coherent handle`.
5. **Mode 3 Security Wrappers:**
   - `Untrusted<T>`: All external ingress (HTTP, SQL/OLAP, Search, CDC, AI, Plugin); cannot cross into trusted sinks without `Verified<T>` or domain validation.
   - `Verified<T>`: Transparently validated value (`Verified.inner(v)`).
   - `StaleView<T, M = ()>`: Read-only snapshot across CPS suspension (`TS-CPS-2`), cache, or OLAP; statically rejects mutating `on` transitions (`E-STATE-STALE-ACROSS-YIELD`).
   - `Secret<T>`: Non-interference wrapper (`!Persist`, `!Observe`, `!ReflectLayout`, zeroize-on-drop, `E-IFC-SECRET-LEAK`, `E-IFC-SECRET-SIZE-LEAK`).

### 0.2 The 30 Frozen Modules (3-Group / 3-Zone Architecture)
| Group | Zone / Crate Tier | Modules (10 per Group, 30 Total) |
| :--- | :--- | :--- |
| **Group 1: Foundation & Pure Core** | Zone A (`core_m0`, `#![no_std]`) | `std.core`, `std.ops`, `std.num`, `std.money`, `std.time`, `std.text`, `std.bytes`, `std.coll`, `std.err`, `std.reflect` (`P3.75` comptime-only) |
| **Group 2: Effects, Concurrency & Persistence** | Zone B (`dist_m2`, `#![no_std]` core + async/DST shell) | `std.conc`, `std.durable`, `std.db`, `std.events`, `std.auth`, `std.crypto`, `std.cache`, `std.ratelimit`, `std.flags`, `std.cron` |
| **Group 3: Data, Pipelines, Audit & Boundary** | Zone B/C (`host_rt`, `gift_host_firewall`) | `std.search`, `std.analytics`, `std.cdc`, `std.stream`, `std.reconcile`, `std.bitemporal`, `std.audit`, `std.ai`, `std.observe`, `std.plugin` |

*(Note: In M33, earlier working names `std.prim`/`std.prelude` are consolidated into `std.core` + `std.ops`; `std.collections` is canonicalized as `std.coll`; `std.codec`/`std.regex` are housed cleanly inside `std.bytes`/`std.text`; `std.session` is unified into `std.auth`; `std.money` is promoted to a first-class Group 1 module.)*

---

## Group 1 — Foundation & Zone A (`core_m0`)

---

### 1. `std.core`
- **Zone:** `A` (`core_m0`)
- **`#![no_std]` Status:** `#![no_std]` (zero `alloc`, zero `unsafe`)
- **Backing Rust Wheel:** `gift-core-axioms` (built-in Moat #1/#2 shared kernels)
- **Exported Types & Effects:**
  ```gift
  export type Option<T> = Some(T) | None
  export type Result<T, E> = Ok(T) | Err(E)
  export type Ordering = Less | Equal | Greater

  export type Untrusted<T> = opaque T
  export type Verified<T> = opaque T
  export type StaleView<T, M = ()> = opaque { value: T, meta: M, captured_at: WallTime }

  export effect Default<T>: !CPS {
    fn default() -> T
  }
  export effect DropSafe<T>: !CPS {
    fn validate_drop(val: T) -> Unit
  }
  ```
- **Error Types:**
  ```gift
  export type CoreErr =
    | UnexpectedNone
    | VerificationFailed(Str<64>)
    | StaleSnapshot(WallTime)
  ```
- **Exact Function Signatures:**
  ```gift
  export fn identity<T>(x: T) -> T
  export fn is_some<T>(opt: T?) -> Bool
  export fn is_none<T>(opt: T?) -> Bool
  export fn unwrap_or<T>(opt: T?, fallback: T) -> T
  export fn map_opt<T, U>(opt: T?, f: T => U) -> U?
  export fn ok_or<T, E>(opt: T?, err: E) -> T ! E

  export fn untrusted_new<T>(raw: T) -> Untrusted<T>
  export fn verify_with<T, E>(raw: Untrusted<T>, pred: T => Bool ! E) -> Verified<T> ! E
  export fn verified_inner<T>(v: Verified<T>) -> T
  export fn stale_read<T, M>(view: StaleView<T, M>) -> T
  export fn stale_meta<T, M>(view: StaleView<T, M>) -> M
  ```
- **Key `spec` Laws:**
  ```gift
  export spec CoreLaws {
    property<T> opt_roundtrip: forall x: T. unwrap_or(Some(x), x) == x by smt
    property<T> verified_extract: forall v: Verified<T>. verified_inner(v) == verified_inner(v) by smt
    forbid verify_with(raw, _ => true) // trivial tautology bypass flagged in P6
  }
  ```

---

### 2. `std.ops`
- **Zone:** `A` (`core_m0`)
- **`#![no_std]` Status:** `#![no_std]` (zero `alloc`, zero `unsafe`, 0% vtable overhead via `P3.5` monomorphization)
- **Backing Rust Wheel:** `gift-core-axioms` + Rust-0 static generics
- **Exported Types & Effects:**
  ```gift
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
  export effect Into<Src, Dst>: !CPS {
    fn into(src: Src) -> Dst
  }
  export effect TryInto<Src, Dst, E>: !CPS {
    fn try_into(src: Src) -> Dst ! E
  }
  export effect Add<T>: !CPS { fn add(a: T, b: T) -> T }
  export effect Sub<T>: !CPS { fn sub(a: T, b: T) -> T }
  export effect Mul<T>: !CPS { fn mul(a: T, b: T) -> T }
  export effect CheckedAdd<T, E>: !CPS { fn checked_add(a: T, b: T) -> T ! E }
  export effect CheckedSub<T, E>: !CPS { fn checked_sub(a: T, b: T) -> T ! E }

  export coherent handle<T> for Into<T, T> {
    fn into(src: T) -> T { src }
  }
  ```
- **Error Types:**
  ```gift
  export type OpsErr =
    | ArithmeticOverflow
    | ArithmeticUnderflow
    | DivisionByZero
  ```
- **Exact Function Signatures:**
  ```gift
  export fn min<T: Ord>(a: T, b: T) -> T
  export fn max<T: Ord>(a: T, b: T) -> T
  export fn clamp<T: Ord>(val: T, lo: T, hi: T) -> T ! OpsErr
  export fn swap<T>(var a: T, var b: T) -> Unit
  ```
- **Key `spec` Laws:**
  ```gift
  export spec OpsLaws {
    property<T: Eq> eq_reflexive: forall x: T. Eq.eq(x, x) by smt
    property<T: Eq> eq_symmetric: forall a: T, b: T. Eq.eq(a, b) == Eq.eq(b, a) by smt
    property<T: Ord> ord_antisym: forall a: T, b: T. (Ord.le(a, b) && Ord.le(b, a)) ==> Eq.eq(a, b) by smt
    property<T: Hash> hash_congruence: forall a: T, b: T, h: Hasher. Eq.eq(a, b) ==> (hash_val(a) == hash_val(b)) by smt
    must<T: Ord> clamp(val, lo, hi) when lo <= hi ==> (lo <= result && result <= hi) by smt
  }
  ```

---

### 3. `std.num`
- **Zone:** `A` (`core_m0`)
- **`#![no_std]` Status:** `#![no_std]` (zero `alloc`, zero `unsafe`)
- **Backing Rust Wheel:** `gift-core-axioms::kernels` (shared with `gift-vm` `GFVM1` for zero-drift arithmetic)
- **Exported Types & Effects:**
  ```gift
  export type Decimal<const S: U8> = opaque I128
  export type Wrap<U> = opaque U
  export type Sat<U> = opaque U
  export type RoundingMode = HalfEven | HalfUp | Floor | Ceiling | Truncate
  export type ScaledI64 = { mantissa: I64, scale: U8 }
  ```
- **Error Types:**
  ```gift
  export type NumErr =
    | Overflow
    | Underflow
    | DivByZero
    | ScaleMismatch(U8, U8)
    | InvalidDecimalFormat
  ```
- **Exact Function Signatures:**
  ```gift
  export const fn dec_zero<const S: U8>() -> Decimal<S>
  export const fn dec_from_minor<const S: U8>(minor: I128) -> Decimal<S>
  export const fn dec_minor<const S: U8>(d: Decimal<S>) -> I128
  export fn dec_add<const S: U8>(a: Decimal<S>, b: Decimal<S>) -> Decimal<S> ! NumErr
  export fn dec_sub<const S: U8>(a: Decimal<S>, b: Decimal<S>) -> Decimal<S> ! NumErr
  export fn dec_mul_scaled<const S1: U8, const S2: U8, const Sout: U8>(
    a: Decimal<S1>,
    b: Decimal<S2>,
    mode: RoundingMode
  ) -> Decimal<Sout> ! NumErr
  export fn dec_div_scaled<const S1: U8, const S2: U8, const Sout: U8>(
    a: Decimal<S1>,
    b: Decimal<S2>,
    mode: RoundingMode
  ) -> Decimal<Sout> ! NumErr
  export fn dec_rescale<const Sin: U8, const Sout: U8>(
    d: Decimal<Sin>,
    mode: RoundingMode
  ) -> Decimal<Sout> ! NumErr
  export fn dec_abs<const S: U8>(d: Decimal<S>) -> Decimal<S> ! NumErr
  export fn wrap_add<U>(a: Wrap<U>, b: Wrap<U>) -> Wrap<U>
  export fn sat_add<U>(a: Sat<U>, b: Sat<U>) -> Sat<U>
  ```
- **Key `spec` Laws:**
  ```gift
  export spec NumLaws {
    property<const S: U8> dec_add_comm:
      forall a: Decimal<S>, b: Decimal<S>. dec_add(a, b) == dec_add(b, a) by smt
    property<const S: U8> dec_rescale_exact_up:
      forall d: Decimal<2>. dec_minor(dec_rescale<2, 4>(d, .HalfEven)) == dec_minor(d) * 100 by smt
    // Discharged in Wall 2 via GFC1 v2 opcode 0x08 EuclidScale:
    must<const S1: U8, const S2: U8, const Sout: U8>
      dec_mul_scaled(a, b, .HalfEven) ==> abs_residual(result) <= half_ulp(Sout) by smt
  }
  ```

---

### 4. `std.money`
- **Zone:** `A` (`core_m0`)
- **`#![no_std]` Status:** `#![no_std]` (zero `alloc`, zero `unsafe`, zero-cost phantom over `Decimal<C.SCALE>`)
- **Backing Rust Wheel:** `gift-core-axioms::kernels` (`0x08 EuclidScale` verified fixed-point)
- **Exported Types & Effects:**
  ```gift
  export effect Currency: !CPS {
    const SCALE: U8
    const ISO_CODE: Str<3>
  }

  export type Usd = {}
  export type Eur = {}
  export type Gbp = {}
  export type Jpy = {}
  export type Sgd = {}

  export coherent handle for Currency<Usd> { const SCALE: U8 = 2; const ISO_CODE: Str<3> = "USD" }
  export coherent handle for Currency<Eur> { const SCALE: U8 = 2; const ISO_CODE: Str<3> = "EUR" }
  export coherent handle for Currency<Gbp> { const SCALE: U8 = 2; const ISO_CODE: Str<3> = "GBP" }
  export coherent handle for Currency<Jpy> { const SCALE: U8 = 0; const ISO_CODE: Str<3> = "JPY" }
  export coherent handle for Currency<Sgd> { const SCALE: U8 = 2; const ISO_CODE: Str<3> = "SGD" }

  export type Money<C: Currency> = opaque Decimal<C.SCALE>

  export type RawFxQuote = {
    src_iso: Str<3>,
    dst_iso: Str<3>,
    rate_scaled: I128,
    rate_scale: U8,
    valid_until: WallTime,
    provider_sig: BoundedBytes<64>
  }

  export type FxQuote<Src: Currency, Dst: Currency> = opaque {
    rate_scaled: I128,
    rate_scale: U8,
    valid_until: WallTime
  }

  export type FxLeg<Src: Currency, Dst: Currency> = {
    debited: Money<Src>,
    credited: Money<Dst>,
    rounding_residual: Decimal<8>,
    quote_valid_until: WallTime
  }
  ```
- **Error Types:**
  ```gift
  export type MoneyErr =
    | Overflow
    | NegativeAmount
    | AllocationRemainderNonZero

  export type FxErr =
    | InvalidQuoteRate
    | ExpiredQuote(WallTime)
    | CurrencyCodeMismatch
    | InvalidQuoteSignature
    | ConversionOverflow
  ```
- **Exact Function Signatures:**
  ```gift
  export const fn zero<C: Currency>() -> Money<C>
  export const fn from_minor<C: Currency>(minor: I128) -> Money<C>
  export const fn minor_units<C: Currency>(m: Money<C>) -> I128
  export const fn scale<C: Currency>() -> U8
  export fn add<C: Currency>(a: Money<C>, b: Money<C>) -> Money<C> ! MoneyErr
  export fn sub<C: Currency>(a: Money<C>, b: Money<C>) -> Money<C> ! MoneyErr
  export fn allocate<C: Currency, const N: UInt>(
    total: Money<C>,
    weights: BoundedVec<U32, N>
  ) -> BoundedVec<Money<C>, N> ! MoneyErr

  export fn verify_fx_quote<Src: Currency, Dst: Currency>(
    raw: Untrusted<RawFxQuote>,
    now: WallTime
  ) -> FxQuote<Src, Dst> ! FxErr

  export fn convert<Src: Currency, Dst: Currency>(
    amt: Money<Src>,
    quote: FxQuote<Src, Dst>,
    now: WallTime
  ) -> FxLeg<Src, Dst> ! FxErr
  ```
- **Key `spec` Laws:**
  ```gift
  export spec MoneyLaws {
    // Strictly homogeneous addition; Money<Usd> + Money<Eur> is E-TYP-MISMATCH
    property<C: Currency> add_conserves:
      forall a: Money<C>, b: Money<C>. minor_units(add(a, b)) == minor_units(a) + minor_units(b) by smt

    // Penny-exact weighted allocation with zero lost cents
    must<C: Currency, const N: UInt> allocate(total, weights) ==>
      sum(result, m => minor_units(m)) == minor_units(total) by smt

    // Verified FX conversion conservation via GFC1 v2 opcode 0x08 EuclidScale
    must<Src: Currency, Dst: Currency> convert(amt, quote, now) ==>
      (now <= quote.valid_until && abs(result.rounding_residual) <= half_ulp(Dst.SCALE)) by smt
  }
  ```

---

### 5. `std.time`
- **Zone:** `A` (`core_m0` pure math) / `B` (`Clock` effect)
- **`#![no_std]` Status:** `#![no_std]` for `WallTime`, `MonoTime`, `Duration`, `CivilDateTime`; `TzDb` host-backed in Zone B/C
- **Backing Rust Wheel:** `jiff` (pinned IANA `TzDb` snapshot) + `SimClock` DST
- **Exported Types & Effects:**
  ```gift
  export type WallTime = opaque I64       // UTC nanoseconds since Unix epoch
  export type MonoTime = opaque U64       // Monotonic nanoseconds
  export type Duration = opaque U64       // Non-negative nanoseconds (SI suffixes: ns/us/ms/s/m/h)
  export type TzId = opaque Str<64>       // Pinned IANA timezone identifier
  export type Disambiguation = Compatible | Earlier | Later | RejectAmbiguous

  export type CivilDateTime = {
    year: I32,
    month: U8,
    day: U8,
    hour: U8,
    minute: U8,
    second: U8,
    nano: U32
  }

  export effect Clock {
    fn now_wall() -> WallTime
    fn now_mono() -> MonoTime
  }
  ```
- **Error Types:**
  ```gift
  export type TimeErr =
    | DurationOverflow
    | InvalidTzId(Str<64>)
    | AmbiguousLocalTime(CivilDateTime)
    | SkippedLocalTime(CivilDateTime)
    | InvalidCivilDate
  ```
- **Exact Function Signatures:**
  ```gift
  export const fn dur_from_ms(ms: U64) -> Duration
  export const fn dur_as_ms(d: Duration) -> U64
  export fn wall_add(t: WallTime, d: Duration) -> WallTime ! TimeErr
  export fn wall_sub(t: WallTime, d: Duration) -> WallTime ! TimeErr
  export fn mono_elapsed(earlier: MonoTime, later: MonoTime) -> Duration
  export fn to_civil(t: WallTime, tz: TzId) -> CivilDateTime ! TimeErr
  export fn resolve_civil(
    dt: CivilDateTime,
    tz: TzId,
    policy: Disambiguation
  ) -> WallTime ! TimeErr
  ```
- **Key `spec` Laws:**
  ```gift
  export spec TimeLaws {
    property mono_non_negative: forall a: MonoTime, b: MonoTime. (b >= a) ==> dur_as_ms(mono_elapsed(a, b)) >= 0 by smt
    forbid civil_arithmetic_on_duration // Ban d/w/mo/y literals on Duration
    must resolve_civil(dt, tz, .RejectAmbiguous) ==> unique_instant(result) by dst
  }
  ```

---

### 6. `std.text`
- **Zone:** `A` (`core_m0` for `Str<N>`, `StaticDfa`) / `B` (`Text` heap)
- **`#![no_std]` Status:** `#![no_std]` for `Str<N>`, `TextBuf`, `StaticDfa`; `Text` uses Zone B MVS-2A `CowArc`
- **Backing Rust Wheel:** `regex-automata` (dense linear-time DFA/NFA, zero ReDoS) + Unicode 16.0.0 tables
- **Exported Types & Effects:**
  ```gift
  export type Str<const N: UInt> = opaque { len: U32, buf: [U8; N] }
  export type Text = opaque { inner: Bytes }
  export type TextBuf<const N: UInt> = opaque { len: U32, buf: [U8; N] }
  export type StaticDfa = opaque { table_id: U32 }
  export type NormForm = Nfc | Nfkc
  export type ConfusablePolicy = RejectMixedScript | RejectBidiOverride | StrictAscii

  export effect Display<T>: !CPS {
    fn fmt<const N: UInt>(val: T, var out: TextBuf<N>) -> Unit ! TextErr
  }
  ```
- **Error Types:**
  ```gift
  export type TextErr =
    | CapacityExceeded(UInt)
    | InvalidUtf8
    | RegexCompileError(Str<64>)
    | ConfusableDetected
    | BidiOverrideDetected
  ```
- **Exact Function Signatures:**
  ```gift
  export const fn str_empty<const N: UInt>() -> Str<N>
  export fn str_from_utf8<const N: UInt>(raw: Untrusted<BoundedBytes<N>>) -> Verified<Str<N>> ! TextErr
  export fn str_len<const N: UInt>(s: Str<N>) -> UInt
  export fn str_eq<const N: UInt, const M: UInt>(a: Str<N>, b: Str<M>) -> Bool

  export fn sanitize_unicode<const N: UInt>(
    raw: Untrusted<Str<N>>,
    form: NormForm,
    policy: ConfusablePolicy
  ) -> Verified<Str<N>> ! TextErr

  export const fn compile_dfa(pattern: Str<128>) -> StaticDfa ! TextErr
  export fn dfa_is_match<const N: UInt>(dfa: StaticDfa, input: Str<N>) -> Bool
  export fn text_concat(a: Text, b: Text) -> Text
  ```
- **Key `spec` Laws:**
  ```gift
  export spec TextLaws {
    must<const N: UInt> str_from_utf8(raw) ==> valid_utf8(result) && str_len(result) <= N by smt
    must<const N: UInt> dfa_is_match(dfa, input) ==> time_complexity_linear(str_len(input)) by trust(regex_automata_dfa)
    forbid backtracking_regex_engine // E-TCB-BACKTRACKING-REGEX
  }
  ```

---

### 7. `std.bytes`
- **Zone:** `A` (`core_m0` for `BoundedBytes<N>`, `GFCBOR1`) / `B` (`Bytes` `CowArc`)
- **`#![no_std]` Status:** `#![no_std]` (`minicbor` CDE canonical codec)
- **Backing Rust Wheel:** `minicbor` (`#![no_std]`) + `ciborium` (host) behind ~120-LOC `GFCBOR1` safety wrapper
- **Exported Types & Effects:**
  ```gift
  export type BoundedBytes<const N: UInt> = opaque { len: U32, data: [U8; N] }
  export type Bytes = opaque { len: UInt }
  export type Encoder = opaque { pos: UInt }
  export type Decoder = opaque { pos: UInt, depth: U8 }

  export effect Codec<T>: !CPS {
    fn encode(val: T, var enc: Encoder) -> Unit ! CodecErr
    fn decode(var dec: Decoder) -> Untrusted<T> ! CodecErr
  }
  ```
- **Error Types:**
  ```gift
  export type CodecErr =
    | BufferOverflow
    | UnexpectedEof
    | NonCanonicalCbor
    | NestingDepthExceeded(U8)
    | PreallocCapExceeded(UInt)
    | Crc32cMismatch
  ```
- **Exact Function Signatures:**
  ```gift
  export fn bounded_bytes_new<const N: UInt>(slice: [U8; N], len: UInt) -> BoundedBytes<N> ! CodecErr
  export fn cbor_encode<T: Codec, const N: UInt>(val: T) -> BoundedBytes<N> ! CodecErr
  export fn cbor_decode<T: Codec, const N: UInt>(raw: Untrusted<BoundedBytes<N>>) -> Untrusted<T> ! CodecErr
  export fn ct_bytes_eq<const N: UInt>(a: BoundedBytes<N>, b: BoundedBytes<N>) -> Bool
  export fn crc32c<const N: UInt>(data: BoundedBytes<N>) -> U32
  ```
- **Key `spec` Laws:**
  ```gift
  export spec BytesLaws {
    property<T: Codec + Eq, const N: UInt> cbor_roundtrip:
      forall v: T. (cbor_encode<T, N>(v) is Ok(b)) ==> (verified_unsafe_test_decode(cbor_decode<T, N>(b)) == v) by dst
    must cbor_decode(raw) ==> depth <= 32 && prealloc <= 16MiB by smt
  }
  ```

---

### 8. `std.coll`
- **Zone:** `A` (`core_m0` for `Bounded*` + `BoundedFold`) / `B` (`Vec`, `Map`, `Set` MVS-2A `CowArc`)
- **`#![no_std]` Status:** `#![no_std]` for `BoundedVec<T, N>`, `BoundedMap<K, V, N>`, `BoundedSet<T, N>` (SoA layout + in-place `clone_from`)
- **Backing Rust Wheel:** `gift-core-axioms::coll` (SoA open-addressing hash tables with deterministic probe bounds)
- **Exported Types & Effects:**
  ```gift
  export type BoundedVec<T, const N: UInt> = opaque { len: U32 }
  export type BoundedMap<K: Hash + Eq, V, const N: UInt> = opaque { len: U32 }
  export type BoundedSet<T: Hash + Eq, const N: UInt> = opaque { len: U32 }
  export type Vec<T> = opaque { len: UInt }
  export type Map<K: Hash + Eq, V> = opaque { len: UInt }
  export type Set<T: Hash + Eq> = opaque { len: UInt }
  ```
- **Error Types:**
  ```gift
  export type CollErr =
    | CapacityFull(UInt)
    | IndexOutOfBounds(UInt, UInt)
    | KeyNotFound
  ```
- **Exact Function Signatures:**
  ```gift
  export fn bvec_new<T, const N: UInt>() -> BoundedVec<T, N>
  export fn bvec_push<T, const N: UInt>(var v: BoundedVec<T, N>, item: T) -> Unit ! CollErr
  export fn bvec_get<T, const N: UInt>(v: BoundedVec<T, N>, idx: UInt) -> T?
  export fn bvec_len<T, const N: UInt>(v: BoundedVec<T, N>) -> UInt

  export fn bmap_new<K: Hash + Eq, V, const N: UInt>() -> BoundedMap<K, V, N>
  export fn bmap_insert<K: Hash + Eq, V, const N: UInt>(var m: BoundedMap<K, V, N>, k: K, val: V) -> V? ! CollErr
  export fn bmap_get<K: Hash + Eq, V, const N: UInt>(m: BoundedMap<K, V, N>, k: K) -> V?

  export fn fold<T, Acc, const N: UInt>(xs: BoundedVec<T, N>, init: Acc, f: (Acc, T) => Acc) -> Acc
  export fn filter_bounded<T, const N: UInt>(xs: BoundedVec<T, N>, pred: T => Bool) -> BoundedVec<T, N>
  export fn split_at_mut<T>(var xs: Vec<T>, i: UInt, j: UInt) -> Unit ! CollErr
  ```
- **Key `spec` Laws:**
  ```gift
  export spec CollLaws {
    property<T, const N: UInt> bvec_push_len:
      forall v: BoundedVec<T, N>, x: T. (bvec_len(v) < N) ==> (bvec_len(after_push(v, x)) == bvec_len(v) + 1) by smt
    property<K: Hash + Eq, V, const N: UInt> bmap_get_after_insert:
      forall m: BoundedMap<K, V, N>, k: K, v: V. bmap_get(after_insert(m, k, v), k) == Some(v) by smt
    forbid aliasing_mut_indices // E-MVS-ALIAS-INDEX
  }
  ```

---

### 9. `std.err`
- **Zone:** `A` (`core_m0`)
- **`#![no_std]` Status:** `#![no_std]` (zero `alloc`, zero `unsafe`)
- **Backing Rust Wheel:** `gift-core-axioms::err` (4-way Outcome Lattice + `ErrorCode` / `SpanId`)
- **Exported Types & Effects:**
  ```gift
  export type ErrorCode = opaque Str<32>
  export type SpanId = opaque U64
  export type CancelReason = UserRequested | DeadlineExceeded | LeaseRevoked | ParentFailed
  export type HaltReason = AssertViolation | TenantIsolationViolation | OpaqueAmbiguousHalt | FatalInvariant

  export type Outcome<T, E> =
    | Ok(T)
    | Fail(E)
    | Cancel(U64, CancelReason)
    | Halt(HaltReason)

  export type IdempotencyState =
    | CommittedOk
    | CommittedFail
    | Compensated
    | Halted

  export type ErrContext = {
    code: ErrorCode,
    span_id: SpanId,
    retryable: Bool
  }
  ```
- **Error Types:**
  ```gift
  export type ErrMeta =
    | Unrecoverable(ErrorCode)
    | Transient(ErrorCode, Duration)
  ```
- **Exact Function Signatures:**
  ```gift
  export const fn error_code(raw: Str<32>) -> ErrorCode
  export fn is_ok<T, E>(o: Outcome<T, E>) -> Bool
  export fn is_halt<T, E>(o: Outcome<T, E>) -> Bool
  export fn lattice_join<T, E>(a: Outcome<T, E>, b: Outcome<T, E>) -> Outcome<T, E>
  export fn context_attach<T, E>(res: T ! E, ctx: ErrContext) -> T ! E
  ```
- **Key `spec` Laws:**
  ```gift
  export spec ErrLaws {
    // 4-way Outcome Lattice dominance: Ok < Fail < Cancel < Halt
    property<T, E> halt_dominates_join:
      forall a: Outcome<T, E>, h: HaltReason. is_halt(lattice_join(a, .Halt(h))) by smt
    property<T, E> join_commutative_kind:
      forall a: Outcome<T, E>, b: Outcome<T, E>. rank(lattice_join(a, b)) == max(rank(a), rank(b)) by smt
  }
  ```

---

### 10. `std.reflect` (`P3.75` Comptime-Only)
- **Zone:** `A` (`P3.75` air-gapped `gift-vm` Role 4; erased before `P6`/`P8`, **zero RTTI**, **+0 LOC Wall 2 TCB**)
- **`#![no_std]` Status:** `#![no_std]` (compile-time `const` only; runtime call fails with `E-REFLECT-RUNTIME-ESCAPE`)
- **Backing Rust Wheel:** `gift-vm` (`GFVM1` Role 4 `SafeBumpSlab`, `BLAKE3("GIFT:CONST:V1\0")`)
- **Exported Types & Effects:**
  ```gift
  export type TypeKind = Struct | Sum | Design | Primitive | Opaque
  export type TypeInfo = {
    name: Str<128>,
    kind: TypeKind,
    size_bytes: UInt?,        // None when contains_secret(T) == true (REF-SECRET-2)
    align_bytes: UInt?,
    is_opaque: Bool,
    contains_secret: Bool
  }
  export type FieldInfo = {
    name: Str<64>,
    ty_name: Str<128>,        // "<redacted:Secret>" when is_secret == true
    wire_tag: U32?,
    is_var: Bool,
    is_secret: Bool,
    size_bytes: UInt?
  }
  export type VariantInfo = {
    name: Str<64>,
    tag: U16,
    arity: UInt
  }
  ```
- **Error Types:**
  ```gift
  export type ReflectErr =
    | OpaqueTypeBlocked       // E-REFLECT-OPAQUE-TYPE
    | SecretSizeOracleBlocked // E-IFC-SECRET-SIZE-LEAK
    | RuntimeEscapeBlocked    // E-REFLECT-RUNTIME-ESCAPE
  ```
- **Exact Function Signatures:**
  ```gift
  export const fn type_info<T>() -> TypeInfo ! ReflectErr
  export const fn fields_of<T>() -> Vec<FieldInfo> ! ReflectErr
  export const fn variants_of<T>() -> Vec<VariantInfo> ! ReflectErr
  export const fn size_of<T>() -> UInt ! ReflectErr
  export const fn contains_secret<T>() -> Bool
  ```
- **Key `spec` Laws:**
  ```gift
  export spec ReflectLaws {
    forbid runtime_reflection_escape // E-REFLECT-RUNTIME-ESCAPE
    must<T> contains_secret<T>() ==> (size_of<T>() is Err(.SecretSizeOracleBlocked)) by smt
    must<T> type_info<T>().is_opaque ==> (fields_of<T>() is Err(.OpaqueTypeBlocked)) by smt
  }
  ```

---

## Group 2 — Effects, Concurrency & Persistence (Zone B `dist_m2`)

---

### 11. `std.conc`
- **Zone:** `B` (`dist_m2` structured concurrency; pure `Channel` queue semantics in Zone A/B)
- **`#![no_std]` Status:** `#![no_std]` core (`rtrb` wait-free SPSC + `ScopeLease`); `std` `dist_m2` MPMC & task nursery (`crossbeam` + `SimRuntime`)
- **Backing Rust Wheel:** `rtrb` (wait-free SPSC) + `crossbeam` (MPMC) + `gift-runtime` `SimRuntime`
- **Exported Types & Effects:**
  ```gift
  export type TaskId = opaque U64
  export type ScopeLease = opaque U64
  export type SpscTx<T, const N: UInt> = opaque { cap: UInt }
  export type SpscRx<T, const N: UInt> = opaque { cap: UInt }
  export type MpmcTx<T> = opaque { channel_id: U64 }
  export type MpmcRx<T> = opaque { channel_id: U64 }

  export effect Conc {
    fn current_task() -> TaskId
    fn yield_now() -> Unit
    fn sleep(dur: Duration) -> Unit ! ConcErr
    fn register_lease(cleanup: Unit => Unit) -> ScopeLease
  }
  ```
- **Error Types:**
  ```gift
  export type ConcErr =
    | Cancelled(CancelReason)
    | TimedOut(Duration)
    | ChannelClosed
    | ChannelFull
    | ChannelEmpty
    | DeadlockDetected
  ```
- **Exact Function Signatures:**
  ```gift
  export fn spsc_channel<T, const N: UInt>() -> (SpscTx<T, N>, SpscRx<T, N>)
  export fn spsc_try_send<T, const N: UInt>(var tx: SpscTx<T, N>, item: T) -> Unit ! ConcErr
  export fn spsc_try_recv<T, const N: UInt>(var rx: SpscRx<T, N>) -> T ! ConcErr

  export fn mpmc_bounded<T>(cap: UInt) -> (MpmcTx<T>, MpmcRx<T>) with Conc
  export fn mpmc_send<T>(tx: MpmcTx<T>, item: T) -> Unit ! ConcErr with Conc
  export fn mpmc_recv<T>(rx: MpmcRx<T>) -> T ! ConcErr with Conc

  export fn with_timeout<T, E>(dur: Duration, body: Unit => T ! E) -> T ! (E | ConcErr) with Conc
  ```
- **Key `spec` Laws:**
  ```gift
  export spec ConcLaws {
    // Structured concurrency: parallel/race inherit ambient Tenant brand 't (TEN-PAR-1)
    must parallel_children_bounded_by_parent_scope by smt
    // Affine Cont finalizer: Abort(Cont) unwinds LIFO ScopeLease before returning
    must abort_unwinds_leases_lifo by dst
    forbid detached_background_spawn // All tasks bound to structured nursery
  }
  ```

---

### 12. `std.durable`
- **Zone:** `B` (`dist_m2` selective `PersistedCps<S>` over `GSP2`)
- **`#![no_std]` Status:** `#![no_std]` E2 lattice & state descriptors; `std` `dist_m2` CPS runtime & Postgres/Sim checkpointing
- **Backing Rust Wheel:** `gift-codegen-rust` (`PersistedCps<S>`) + `gift-runtime` (`GSP2`, `DRR`, `SimRuntime`)
- **Exported Types & Effects:**
  ```gift
  export type WorkflowId = opaque Str<64>
  export type FenceToken = opaque U64
  export type E2Tier = IdempotentE2 | ReconcilableE2 | OpaqueNonIdempotentE2

  export type RetryPolicy = {
    max_attempts: U32,
    initial_backoff: Duration,
    max_backoff: Duration,
    jitter_seed: U64
  }

  export type CpsTenantHeader = {
    tenant_id: Str<64>,
    principal_id: Str<64>,
    role_tag: U32,
    mac_tag: BoundedBytes<32>
  }

  export type DurableLease<out Role, Tenant> = opaque {
    workflow_id: WorkflowId,
    fence_token: FenceToken,
    header: CpsTenantHeader
  }

  export type EscrowQuota<C: Currency> = opaque {
    quota_id: Str<64>,
    reserved: Money<C>
  }

  export effect Durable {
    fn workflow_id() -> WorkflowId
    fn checkpoint<S: Codec>(label: Str<64>, state: S) -> Unit ! DurableErr
    fn await_signal<T: Codec>(signal_name: Str<64>, within: Duration) -> Untrusted<T> ! DurableErr
    fn retry_with<T, E>(policy: RetryPolicy, tier: E2Tier, op: Unit => T ! E) -> T ! (E | DurableErr)
    fn compensate(undo: Unit => Unit ! DurableErr) -> Unit ! DurableErr
  }
  ```
- **Error Types:**
  ```gift
  export type DurableErr =
    | FenceTokenStale(FenceToken)
    | SignalTimedOut(Str<64>)
    | LeaseRevoked
    | RetriesExhausted(U32)
    | RetryNonIdempotentForbidden   // E-REC-RETRY-NON-IDEMPOTENT
    | CompensateInTxForbidden       // E-REC-COMPENSATE-IN-TX
    | AmbiguousOpaqueHalt           // OpaqueNonIdempotentE2 -> Halt(.OpaqueAmbiguousHalt)
    | CpsMigrationMismatch
  ```
- **Exact Function Signatures:**
  ```gift
  export fn reverify_lease<Role>(header: CpsTenantHeader) -> DurableLease<Role, Tenant> ! DurableErr with Durable
  export fn escrow_reserve<C: Currency>(key: Str<64>, amount: Money<C>) -> EscrowQuota<C> ! DurableErr with Durable
  export fn escrow_commit<C: Currency>(lease: EscrowQuota<C>, actual: Money<C>) -> Unit ! DurableErr with Durable
  export fn escrow_release<C: Currency>(lease: EscrowQuota<C>) -> Unit ! DurableErr with Durable
  ```
- **Key `spec` Laws:**
  ```gift
  export spec DurableLaws {
    // 8-Law Recovery Algebra (M32 Track 7 / IDEMP-1..3)
    forbid compensate_inside_db_tx // E-REC-COMPENSATE-IN-TX
    forbid retry_on_opaque_non_idempotent // E-REC-RETRY-NON-IDEMPOTENT
    must persistent_design_decays_to_stale_view_across_yield // TS-CPS-2
    must compensate_unmasks_expired_forward_timeout by dst
  }
  ```

---

### 13. `std.db`
- **Zone:** `B` (`dist_m2` SQL AST & `RelPlan` + `Db.tx` effect) / `C` (`sqlx` Postgres driver)
- **`#![no_std]` Status:** `#![no_std]` pure `Query<Row, B>` / `RelPlan<Row, B>` AST; `std` `sqlx` + `MemDb` DST parity
- **Backing Rust Wheel:** `sea-query` (`#![forbid(unsafe_code)]`) + `sqlx` + `MemDb` (DST)
- **Exported Types & Effects:**
  ```gift
  export type TxId = opaque Str<64>
  export type Query<Row, B> = opaque { ast_hash: U64 }
  export type RelPlan<Row, B> = opaque { ast_hash: U64 }
  export type GroupedQuery<Key, Row, B> = opaque { ast_hash: U64 }
  export type KeysetCursor<K: Ord + Codec> = opaque { after_key: K?, limit: U32 }

  export type KeysetPage<Row> = {
    items: Vec<Row>,
    next_cursor: Str<128>?,
    has_more: Bool
  }

  export effect Db {
    fn tx<T, E>(idempotency: Str<64>, body: Unit => T ! E) -> T ! (E | DbErr) with Tenant
    fn read_snapshot<T, E>(body: Unit => T ! E) -> T ! (E | DbErr) with Tenant
    fn exec_plan<Row: Codec, B>(plan: RelPlan<Row, B>) -> Vec<Row> ! DbErr with Tenant
    fn exec_keyset<Row: Codec, K: Ord + Codec, B>(
      plan: RelPlan<Row, B>,
      cursor: KeysetCursor<K>
    ) -> KeysetPage<Row> ! DbErr with Tenant
  }
  ```
- **Error Types:**
  ```gift
  export type DbErr =
    | StateConflict                // 0 rows affected on typestate CAS WHERE state_tag = ANY($from) AND version = $v
    | IdempotencyCompensated(Str<64>) // Free-Money Exploit guard (IDEMP-2)
    | IdempotencyInProgress(Str<64>)
    | UniqueViolation(Str<64>)
    | UnboundedQueryForbidden      // E-DB-UNBOUNDED-QUERY (must use keyset or explicit limit)
    | RowLevelSecurityViolation
    | SerializationFailure
    | ConnectionUnavailable
  ```
- **Exact Function Signatures (Pure `|>` Relational Combinators + Typestate Recovery):**
  ```gift
  export fn from_table<Row>() -> Query<Row, Row>
  export fn filter<Row, B>(q: Query<Row, B>, pred: Row => Bool) -> Query<Row, B>
  export fn map_row<Row, B, Out>(q: Query<Row, B>, proj: Row => Out) -> Query<Row, Out>
  export fn group_by<Row, B, Key: Eq + Ord>(q: Query<Row, B>, key_fn: Row => Key) -> GroupedQuery<Key, Row, B>
  export fn agg<Key, Row, B, Out>(gq: GroupedQuery<Key, Row, B>, reducer: (Key, Vec<Row>) => Out) -> Query<Row, Out>
  export fn sort_by<Row, B, K: Ord>(q: Query<Row, B>, key_fn: Row => K) -> Query<Row, B>
  export fn take<Row, B>(q: Query<Row, B>, limit: U32) -> RelPlan<Row, B> ! DbErr

  export fn reload_state<D, S>(id: Str<64>) -> D ! DbErr with Db + Tenant
  export fn verify_version<D, S>(snap: StaleView<D>) -> D ! DbErr with Db + Tenant
  ```
- **Key `spec` Laws:**
  ```gift
  export spec DbLaws {
    // Mandatory RLS pushdown: Tenant brand 't injects WHERE tenant_id = $t (TEN-REL-2)
    must<Row, B> Db.exec_plan(plan) ==> rls_tenant_scoped(plan) by smt
    // 4-state gift_idempotency lifecycle: CommittedOk -> Compensated rejects replay
    must retry_after_compensated_returns_err by dst
    forbid unbounded_select_without_limit_or_keyset // E-DB-UNBOUNDED-QUERY
  }
  ```

---

### 14. `std.events`
- **Zone:** `B` (`dist_m2` outbox/inbox) / `C` (`rdkafka`, `async-nats`, `aws-sdk-sqs`)
- **`#![no_std]` Status:** `#![no_std]` `CloudEvent<T>` & `WatermarkTracker`; `std` broker adapters + `SimEventBus` DST
- **Backing Rust Wheel:** `rdkafka` / `async-nats` / `aws-sdk-sqs` + `SimEventBus` (DST)
- **Exported Types & Effects:**
  ```gift
  export type EventId = opaque Str<64>
  export type TopicName = opaque Str<128>
  export type OrderMode = PerKey | Global | Unordered

  export type CloudEvent<T: Codec> = {
    id: EventId,
    source: Str<128>,
    event_type: Str<128>,
    partition_key: Str<64>,
    schema_fp: U64,
    occurred_at: WallTime,
    payload: T
  }

  export type WatermarkTracker = opaque { contiguous_seq: U64 }

  export effect Events {
    fn publish_outbox<T: Codec>(topic: TopicName, ev: CloudEvent<T>) -> Unit ! EventErr with Db + Tenant
    fn ack_inbox(id: EventId) -> Bool ! EventErr with Db + Tenant
    fn send_dlt(topic: TopicName, raw: Untrusted<Bytes>, reason: Str<128>) -> Unit ! EventErr with Tenant
  }
  ```
- **Error Types:**
  ```gift
  export type EventErr =
    | SchemaGateRejected(U64)
    | DuplicateEvent(EventId)
    | BrokerUnavailable
    | PayloadTooLargeClaimCheckRequired
    | WatermarkGap(U64)
  ```
- **Exact Function Signatures:**
  ```gift
  export fn make_event<T: Codec>(
    id: EventId,
    topic: TopicName,
    key: Str<64>,
    payload: T,
    now: WallTime
  ) -> CloudEvent<T>
  export fn schema_gate_decode<T: Codec>(
    raw: Untrusted<Bytes>,
    expected_fp: U64
  ) -> Verified<CloudEvent<T>> ! EventErr
  export fn watermark_advance(var w: WatermarkTracker, seq: U64) -> U64
  ```
- **Key `spec` Laws:**
  ```gift
  export spec EventsLaws {
    // Symmetric Outbox/Inbox atomicity within same Db.tx
    must publish_outbox_atomic_with_db_tx by dst
    must ack_inbox_idempotent_on_replay by dst
  }
  ```

---

### 15. `std.auth`
- **Zone:** `B` (`dist_m2` capability flow & RBAC) / `C` (`spicedb-grpc-tonic`, `openfga-client`, `jsonwebtoken`, `openidconnect`, `webauthn-rs`)
- **`#![no_std]` Status:** `#![no_std]` `RoleSpec` / `Principal<C>` / `AuthzProof<P, R>`; `std` Zone C OIDC/ReBAC + `SimAuthzGraph` DST
- **Backing Rust Wheel:** `jsonwebtoken` + `openidconnect` + `webauthn-rs` + `spicedb-grpc-tonic` / `openfga-client` (`tonic`) + `SimAuthzGraph`
- **Exported Types & Effects:**
  ```gift
  export effect RoleSpec: !CPS {
    const ROLE_LEVEL: U8
  }

  export type Guest = {}
  export type Member = {}
  export type TenantAdmin = {}
  export type SystemAdmin = {}

  export coherent handle for RoleSpec<Guest> { const ROLE_LEVEL: U8 = 1 }
  export coherent handle for RoleSpec<Member> { const ROLE_LEVEL: U8 = 2 }
  export coherent handle for RoleSpec<TenantAdmin> { const ROLE_LEVEL: U8 = 3 }
  export coherent handle for RoleSpec<SystemAdmin> { const ROLE_LEVEL: U8 = 4 }

  export type Principal<C> = opaque { subject_id: Str<64>, claims: C }
  export type ZedToken = opaque Str<128>
  export type AuthzProof<P, R> = opaque { zed_token: ZedToken }
  export type AuthRequest = { bearer_token: Secret<Str<2048>>, source_ip: Str<45> }

  export effect Session<out Role: RoleSpec> {
    fn principal_id() -> Str<64>
    fn role_level() -> U8
  }

  export effect Tenant {
    fn tenant_id() -> Str<64>
    fn zed_token() -> ZedToken
  }
  ```
- **Error Types:**
  ```gift
  export type AuthErr =
    | Unauthenticated
    | TokenExpired(WallTime)
    | InsufficientRole(U8, U8)
    | PermissionDenied(Str<64>)
    | TenantBrandMismatch          // E-EFF-TENANT-BRAND-MISMATCH
    | ShadowedTenantForbidden      // E-EFF-SHADOWED-TENANT
    | RoleEscalationForbidden      // E-EFF-ROLE-ESCALATION
  ```
- **Exact Function Signatures:**
  ```gift
  // Installs composite Handler<Session<Role> + Tenant> with rank-2 existential brand 't
  export fn authenticate<Role: RoleSpec, Out, E>(
    req: Untrusted<AuthRequest>,
    body: Unit => Out ! E with Session<Role> + Tenant
  ) -> Out ! (E | AuthErr)

  // Audited impersonation introducing skolem 't_imp (requires Session<SystemAdmin>)
  export fn impersonate<Out, E>(
    target_tenant: Str<64>,
    reason: Str<128>,
    body: Unit => Out ! E with Session<SystemAdmin> + Tenant
  ) -> Out ! (E | AuthErr) with Session<SystemAdmin>

  export fn check_rebac<P, R>(
    principal: Principal<P>,
    resource: R,
    relation: Str<32>,
    token: ZedToken
  ) -> AuthzProof<P, R> ! AuthErr with Tenant
  ```
- **Key `spec` Laws:**
  ```gift
  export spec AuthLaws {
    forbid shadowed_tenant_installation // E-EFF-SHADOWED-TENANT (Tenant not in Delta)
    forbid role_escalation_in_attenuation // E-EFF-ROLE-ESCALATION
    must impersonate_emits_gfaudit1_entry by dst
  }
  ```

---

### 16. `std.crypto`
- **Zone:** `A` (`core_m0` `Secret<T>`, `blake3`, `sha2`, `subtle`, `zeroize`) / `C` (KMS/HSM/Nitro/TDX `SecretSink`)
- **`#![no_std]` Status:** `#![no_std]` core (`aws-lc-rs`, `blake3`, `sha2`, `subtle`, `zeroize`)
- **Backing Rust Wheel:** `aws-lc-rs` + `blake3` + `sha2` + `subtle` + `zeroize`
- **Exported Types & Effects:**
  ```gift
  export type Secret<T> = opaque T      // !Persist, !Observe, !ReflectLayout, zeroize-on-drop
  export type Digest32 = opaque [U8; 32]
  export type Nonce24 = opaque [U8; 24]
  export type AeadCiphertext = opaque { nonce: Nonce24, ciphertext: Bytes }

  export effect SecretSink {
    fn seal_with_kms(key_id: Str<64>, plaintext: Secret<Bytes>) -> Bytes ! CryptoErr
    fn unseal_with_kms(key_id: Str<64>, ciphertext: Untrusted<Bytes>) -> Secret<Bytes> ! CryptoErr
  }
  ```
- **Error Types:**
  ```gift
  export type CryptoErr =
    | AuthenticationTagFailed
    | InvalidKeyLength
    | KmsUnavailable
    | SecretLeakBlocked            // E-IFC-SECRET-LEAK
  ```
- **Exact Function Signatures:**
  ```gift
  export fn secret_wrap<T>(val: T) -> Secret<T>
  export fn secret_ct_eq<const N: UInt>(a: Secret<BoundedBytes<N>>, b: Secret<BoundedBytes<N>>) -> Bool
  export fn blake3_hash<const N: UInt>(domain: Str<32>, data: BoundedBytes<N>) -> Digest32
  export fn sha256<const N: UInt>(data: BoundedBytes<N>) -> Digest32
  export fn aead_seal(key: Secret<Digest32>, nonce: Nonce24, aad: Bytes, plaintext: Secret<Bytes>) -> AeadCiphertext ! CryptoErr
  export fn aead_open(key: Secret<Digest32>, aad: Bytes, box: Untrusted<AeadCiphertext>) -> Secret<Bytes> ! CryptoErr
  ```
- **Key `spec` Laws:**
  ```gift
  export spec CryptoLaws {
    forbid secret_in_observe_or_db_or_reflect // E-IFC-SECRET-LEAK, E-IFC-SECRET-SIZE-LEAK
    must secret_ct_eq_constant_time by trust(subtle_constant_time_eq)
    must aead_seal_open_roundtrip by dst
  }
  ```

---

### 17. `std.cache`
- **Zone:** `B` (`dist_m2` unified `StaleView<T, CacheMeta>`) / `C` (`moka`, `fred`/`redis`, `singleflight-async`)
- **`#![no_std]` Status:** `#![no_std]` `CacheMeta` / `CacheTag`; `std` `moka` (L1) + `fred` (L2 Valkey/Redis) + `singleflight-async`
- **Backing Rust Wheel:** `moka` + `fred` + `singleflight-async`
- **Exported Types & Effects:**
  ```gift
  export type CacheTag = opaque Str<64>
  export type CacheMeta = {
    tag_gen: U64,
    ttl_remaining: Duration,
    source_node: Str<32>
  }
  export type StaleCache<T> = StaleView<T, CacheMeta>

  export effect Cache {
    fn get<T: Codec>(key: Str<128>) -> StaleCache<T>? ! CacheErr with Tenant
    fn set<T: Codec>(key: Str<128>, val: T, ttl: Duration, tag: CacheTag) -> Unit ! CacheErr with Tenant
    fn invalidate_tag(tag: CacheTag) -> U64 ! CacheErr with Tenant
    fn singleflight<T: Codec, E>(
      key: Str<128>,
      ttl: Duration,
      loader: Unit => T ! E
    ) -> StaleCache<T> ! (E | CacheErr) with Tenant
  }
  ```
- **Error Types:**
  ```gift
  export type CacheErr =
    | BackendUnavailable
    | SerializationFailed
    | StampedeAborted
  ```
- **Exact Function Signatures:**
  ```gift
  export fn cache_is_fresh<T>(entry: StaleCache<T>, max_age: Duration, now: WallTime) -> Bool
  export fn cache_value<T>(entry: StaleCache<T>) -> T
  ```
- **Key `spec` Laws:**
  ```gift
  export spec CacheLaws {
    // Cache entries are StaleView<T, CacheMeta>; never directly treated as authoritative DB state
    must cache_keys_tenant_prefixed by smt
    must invalidate_tag_o1_generation_bump by dst
  }
  ```

---

### 18. `std.ratelimit`
- **Zone:** `A` (pure GCRA math) / `B` (`RateLimit` effect) / `C` (`governor` + Valkey Lua / `redis-cell`)
- **`#![no_std]` Status:** `#![no_std]` GCRA state machine (`core_m0`); `std` distributed Valkey Lua backend
- **Backing Rust Wheel:** `governor` (GCRA) + Valkey Lua / `redis-cell`
- **Exported Types & Effects:**
  ```gift
  export type DegradeMode = FailClosed | DegradeToLocal
  export type RateQuota = {
    burst: U32,
    period: Duration,
    degrade: DegradeMode
  }
  export type RateDecision =
    | Allowed(U32, MonoTime)
    | Limited(Duration)

  export effect RateLimit {
    fn check(bucket_key: Str<128>, quota: RateQuota, cost: U32) -> RateDecision ! RateErr with Tenant
  }
  ```
- **Error Types:**
  ```gift
  export type RateErr =
    | StoreUnavailableFailClosed
    | InvalidQuota
  ```
- **Exact Function Signatures:**
  ```gift
  export fn gcra_step(
    tat_ns: U64,
    now_ns: U64,
    emission_interval_ns: U64,
    burst_offset_ns: U64
  ) -> (Bool, U64)
  ```
- **Key `spec` Laws:**
  ```gift
  export spec RateLimitLaws {
    property gcra_monotonic_tat:
      forall tat: U64, now: U64, e: U64, b: U64. gcra_step(tat, now, e, b).1 >= tat by smt
    must fail_closed_denies_on_store_outage by dst
  }
  ```

---

### 19. `std.flags`
- **Zone:** `B` (`dist_m2` deterministic `eval_pinned` into `CpsFrameHeader.pinned_flags`) / `C` (`open-feature`)
- **`#![no_std]` Status:** `#![no_std]` `FlagKey<T>` / `PinnedFlagSet`; `std` `open-feature` (`flagd` / `launchdarkly` / `unleash`)
- **Backing Rust Wheel:** `open-feature` (`flagd` / `launchdarkly` / `unleash`)
- **Exported Types & Effects:**
  ```gift
  export type FlagKey<T> = opaque Str<64>
  export type KillSwitch = opaque Str<64>
  export type PinnedFlagSet = opaque { epoch: U64 }

  export effect Flags {
    fn eval_bool(key: FlagKey<Bool>, default: Bool) -> Bool with Tenant
    fn eval_pinned<T: Codec>(key: FlagKey<T>, default: T) -> T with Durable + Tenant
    fn is_killed(sw: KillSwitch) -> Bool
  }
  ```
- **Error Types:**
  ```gift
  export type FlagErr =
    | ProviderUnavailable
    | FlagTypeMismatch(Str<64>)
  ```
- **Exact Function Signatures:**
  ```gift
  export const fn bool_flag(key: Str<64>) -> FlagKey<Bool>
  export const fn kill_switch(key: Str<64>) -> KillSwitch
  ```
- **Key `spec` Laws:**
  ```gift
  export spec FlagsLaws {
    // Determinism across CPS replay: eval_pinned freezes flag value on first evaluation
    must eval_pinned_immutable_across_cps_replay by dst
    must kill_switch_defaults_safe_on_outage by dst
  }
  ```

---

### 20. `std.cron`
- **Zone:** `A` (pure `CivilRecurrence` validation) / `B` (`Cron` scheduler & CAS `occurrence_id`) / `C` (`jiff` + `croner`)
- **`#![no_std]` Status:** `#![no_std]` recurrence descriptors; `std` `jiff` + `croner` on pinned `TzDb`
- **Backing Rust Wheel:** `jiff` + `croner` (pinned `TzDb`)
- **Exported Types & Effects:**
  ```gift
  export type OverlapPolicy = SkipIfRunning | QueueOne | AllowConcurrent
  export type MisfirePolicy = FireOnce | CatchUpBounded(U32) | SkipMisfired

  export type CivilRecurrence = opaque {
    minute: Str<32>,
    hour: Str<32>,
    day_of_month: Str<32>,
    month: Str<32>,
    day_of_week: Str<32>
  }

  export type CronSchedule = {
    name: Str<64>,
    recurrence: CivilRecurrence,
    tz: TzId,
    disambiguation: Disambiguation,
    overlap: OverlapPolicy,
    misfire: MisfirePolicy
  }

  export effect Cron {
    fn schedule(spec_cfg: CronSchedule) -> Str<64> ! CronErr with Tenant
    fn next_fire_time(sched: CronSchedule, after: WallTime) -> WallTime ! CronErr
  }
  ```
- **Error Types:**
  ```gift
  export type CronErr =
    | UtcAnchorForbidden           // E-CRON-UTC-RECURRENCE
    | InvalidCronExpression(Str<64>)
    | OccurrenceCasConflict(Digest32)
  ```
- **Exact Function Signatures:**
  ```gift
  export const fn civil_cron(min: Str<32>, hr: Str<32>, dom: Str<32>, mon: Str<32>, dow: Str<32>) -> CivilRecurrence ! CronErr
  export fn occurrence_id(sched_name: Str<64>, nominal_civil: CivilDateTime, tz: TzId) -> Digest32
  ```
- **Key `spec` Laws:**
  ```gift
  export spec CronLaws {
    forbid utc_anchor_in_civil_cron // E-CRON-UTC-RECURRENCE: must supply explicit IANA TzId
    must dst_transition_13_month_virtual_calendar_no_duplicate_occurrence by dst
  }
  ```

---

## Group 3 — Data, Pipelines, Audit & Boundary (Zone B/C `host_rt`)

---

### 21. `std.search`
- **Zone:** `C` (`host_rt` behind `gift_host_firewall`) / `B` (`RelPlan` query AST)
- **`#![no_std]` Status:** `std` (`host_rt` — Tantivy / Meilisearch / OpenSearch)
- **Backing Rust Wheel:** `tantivy` + `meilisearch-sdk` + `opensearch`
- **Exported Types & Effects:**
  ```gift
  export type IndexName = opaque Str<64>
  export type SearchHit<Doc> = {
    doc_id: Str<64>,
    score: ScaledI64,           // Deterministic ScaledI64 RRF score (zero F64 non-determinism)
    doc: Doc
  }
  export type HybridQuery = {
    bm25_text: Str<512>,
    dense_vec: BoundedVec<F32, 1536>?,
    top_k: U32,
    rrf_k: U32
  }

  export effect Search {
    fn hybrid<Doc: Codec>(
      index: IndexName,
      q: HybridQuery
    ) -> Vec<StaleView<Untrusted<SearchHit<Doc>>>> ! SearchErr with Tenant
    fn index_doc<Doc: Codec>(index: IndexName, doc_id: Str<64>, doc: Doc) -> Unit ! SearchErr with Tenant
  }
  ```
- **Error Types:**
  ```gift
  export type SearchErr =
    | IndexNotFound(IndexName)
    | QueryTooComplex
    | BackendTimeout
    | TenantFilterMissing
  ```
- **Exact Function Signatures:**
  ```gift
  export fn rrf_fuse_scores(bm25_rank: U32, vec_rank: U32, k: U32) -> ScaledI64
  ```
- **Key `spec` Laws:**
  ```gift
  export spec SearchLaws {
    // Pre-RRF mandatory tenant filter pushdown (TEN-REL-2: Tantivy BooleanQuery::Must)
    must Search.hybrid(idx, q) ==> pre_rrf_tenant_filter_applied(idx) by smt
    must<Doc> Search.hybrid(idx, q) ==> len(result) <= q.top_k by smt
  }
  ```

---

### 22. `std.analytics`
- **Zone:** `C` (`host_rt` OLAP over `GFCAS2` Arrow/Parquet) / `B` (`RelPlan` & `feldera/dbsp`)
- **`#![no_std]` Status:** `std` (`host_rt` — DuckDB / Arrow / ClickHouse / `feldera/dbsp`)
- **Backing Rust Wheel:** `duckdb` + `arrow` + `clickhouse` + `feldera/dbsp`
- **Exported Types & Effects:**
  ```gift
  export type ParquetDataset = opaque Str<128>
  export type MaterializedViewId = opaque Str<64>
  export type OlapMeta = {
    snapshot_lsn: U64,
    scanned_bytes: U64
  }

  export effect Analytics {
    fn query_olap<Row: Codec, B>(
      dataset: ParquetDataset,
      plan: RelPlan<Row, B>
    ) -> Vec<StaleView<Untrusted<Row>, OlapMeta>> ! AnalyticsErr with Tenant

    fn dbsp_step<Row: Codec, Out: Codec>(
      view: MaterializedViewId,
      delta: Vec<Row>
    ) -> Vec<StaleView<Out, OlapMeta>> ! AnalyticsErr with Tenant
  }
  ```
- **Error Types:**
  ```gift
  export type AnalyticsErr =
    | DatasetNotFound(ParquetDataset)
    | MemoryBudgetExceeded(U64)
    | ParquetCorrupt
    | OlapTimeout
  ```
- **Exact Function Signatures:**
  ```gift
  export fn olap_plan_bounded<Row, B>(q: Query<Row, B>, max_rows: U32) -> RelPlan<Row, B> ! AnalyticsErr
  ```
- **Key `spec` Laws:**
  ```gift
  export spec AnalyticsLaws {
    // Mandatory partition/predicate pushdown WHERE tenant_id = $t over GFCAS2 (TEN-REL-2)
    must Analytics.query_olap(ds, plan) ==> tenant_partition_pushdown(ds, plan) by smt
    // Output always wrapped in StaleView<Untrusted<Row>, OlapMeta>
    forbid direct_olap_to_trusted_mutation
  }
  ```

---

### 23. `std.cdc`
- **Zone:** `B` (`dist_m2` dual-lane `e2_outbox` + anti-resurrection LSN fence) / `C` (`pgoutput` / Debezium)
- **`#![no_std]` Status:** `#![no_std]` `CdcLsn` / `CdcOp`; `std` `pgoutput` & Debezium stream consumers
- **Backing Rust Wheel:** `sqlx` (`pgoutput` logical replication) + Debezium wire adapter
- **Exported Types & Effects:**
  ```gift
  export type CdcLsn = opaque U64
  export type CdcOp = Insert | Update | Delete | GdprTombstone

  export type CdcRecord<T: Codec> = {
    lsn: CdcLsn,
    tenant_id: Str<64>,
    table_name: Str<64>,
    op: CdcOp,
    payload: Untrusted<T>?,
    occurred_at: WallTime
  }

  export effect Cdc {
    fn poll_batch<T: Codec>(slot: Str<64>, after_lsn: CdcLsn, max_items: U32) -> Vec<CdcRecord<T>> ! CdcErr with Tenant
    fn commit_lsn(slot: Str<64>, lsn: CdcLsn) -> Unit ! CdcErr with Tenant
    fn record_gdpr_fence(entity_id: Str<64>, fence_lsn: CdcLsn) -> Unit ! CdcErr with Db + Tenant
  }
  ```
- **Error Types:**
  ```gift
  export type CdcErr =
    | ReplicationSlotMissing(Str<64>)
    | LsnResurrectionBlocked(CdcLsn)
    | DecodeFailed
    | StreamDisconnected
  ```
- **Exact Function Signatures:**
  ```gift
  export fn is_lsn_fenced(record_lsn: CdcLsn, erasure_fence: CdcLsn) -> Bool
  ```
- **Key `spec` Laws:**
  ```gift
  export spec CdcLaws {
    // Anti-resurrection LSN fence: any record with lsn <= erasure_fence for shredded entity is dropped
    property<T: Codec> no_gdpr_resurrection:
      forall r: CdcRecord<T>, fence: CdcLsn. (r.lsn <= fence) ==> is_lsn_fenced(r.lsn, fence) by smt
  }
  ```

---

### 24. `std.stream`
- **Zone:** `A` (bounded pull-stream & `Yield<T>` combinators) / `C` (`GFCAS2` Merkle `CasStreamRef` 50GB+ $O(1)$-RAM)
- **`#![no_std]` Status:** `#![no_std]` pull-stream core (`Yield<T>`); `std` `GFCAS2` chunked NVMe/object-store streaming
- **Backing Rust Wheel:** `gift-core-axioms::stream` + `blake3` (`GFCAS2` Merkle DAG)
- **Exported Types & Effects:**
  ```gift
  export type Stream<T> = opaque { handle_id: U64 }
  export type CasStreamRef = opaque {
    root_hash: Digest32,
    total_bytes: U64,
    chunk_count: U32
  }

  export effect Yield<T> {
    fn emit(item: T) -> Unit
  }

  export effect CasStream {
    fn open_read(cas_ref: CasStreamRef) -> Stream<Untrusted<Bytes>> ! StreamErr with Tenant
    fn open_write(expected_max_bytes: U64) -> CasStreamRef ! StreamErr with Tenant
    fn write_chunk(cas_ref: CasStreamRef, chunk: Bytes) -> Unit ! StreamErr with Tenant
    fn seal_merkle(cas_ref: CasStreamRef) -> CasStreamRef ! StreamErr with Tenant
  }
  ```
- **Error Types:**
  ```gift
  export type StreamErr =
    | MerkleVerificationFailed(Digest32)
    | StreamAborted
    | MaxBytesExceeded(U64)
    | UnexpectedEndOfStream
  ```
- **Exact Function Signatures:**
  ```gift
  export fn stream_fold<T, Acc, E>(
    var s: Stream<T>,
    init: Acc,
    max_items: U64,
    f: (Acc, T) => Acc ! E
  ) -> Acc ! (E | StreamErr)
  ```
- **Key `spec` Laws:**
  ```gift
  export spec StreamLaws {
    // O(1) RAM streaming invariant: chunk buffer bounded by [limits.stream]
    must cas_stream_merkle_root_matches_chunks by dst
    must stream_fold_bounded_by_max_items by smt
  }
  ```

---

### 25. `std.reconcile`
- **Zone:** `A` (pure 4-class break classifier) / `B` (`Durable` 3-way Saga) / `C` (`csv`, `quick-xml`, `mt940` 50GB+ $O(1)$-RAM)
- **`#![no_std]` Status:** `#![no_std]` 4-class break classifier (`core_m0`); `std` streaming parsers + NVMe external sort-merge
- **Backing Rust Wheel:** `csv` + `quick-xml` (StAX ISO 20022 `camt.053`/`camt.054`) + `mt940`
- **Exported Types & Effects:**
  ```gift
  export type ReconcileWindow = {
    window_start: WallTime,
    window_end: WallTime,
    bank_file_sha256: Digest32,
    ledger_lsn: U64
  }

  export type SettlementEntry<C: Currency> = {
    ext_ref: Str<64>,
    amount: Money<C>,
    settled_at: WallTime
  }

  export type ReconcileBreak<C: Currency> =
    | TimingInTransit(Str<64>, Money<C>)
    | DuplicateCharge(Str<64>, Money<C>)
    | SilentReversal(Str<64>, Money<C>)
    | UnexplainedDrift(Str<64>, Money<C>)

  export effect Reconcile {
    fn parse_camt053<C: Currency>(cas_ref: CasStreamRef) -> Stream<Untrusted<SettlementEntry<C>>> ! ReconcileErr with Tenant
    fn parse_mt940<C: Currency>(cas_ref: CasStreamRef) -> Stream<Untrusted<SettlementEntry<C>>> ! ReconcileErr with Tenant
    fn parse_csv<C: Currency>(cas_ref: CasStreamRef) -> Stream<Untrusted<SettlementEntry<C>>> ! ReconcileErr with Tenant
  }
  ```
- **Error Types:**
  ```gift
  export type ReconcileErr =
    | MalformedBankStatement(U64)
    | AutoRefundCapExceeded(I128)
    | SortMergeDiskExhausted
    | CurrencyMismatchInStatement
  ```
- **Exact Function Signatures:**
  ```gift
  export fn reconcile_idempotency_key(w: ReconcileWindow) -> Digest32
  export fn classify_break<C: Currency>(
    ledger_amt: Money<C>?,
    gateway_amt: Money<C>?,
    bank_amt: Money<C>?,
    ext_ref: Str<64>
  ) -> ReconcileBreak<C>?
  ```
- **Key `spec` Laws:**
  ```gift
  export spec ReconcileLaws {
    // Matched entries produce None; any discrepancy yields exact 1 of 4 break classes
    property<C: Currency> matched_is_clean:
      forall amt: Money<C>, r: Str<64>. classify_break(Some(amt), Some(amt), Some(amt), r) == None by smt
    must duplicate_charge_auto_refund_bounded_by_cap by smt
  }
  ```

---

### 26. `std.bitemporal`
- **Zone:** `A` (pure `BiTemporalLog<T>` interval math & `Pii` state) / `B` (PG `tstzrange` / `WITHOUT OVERLAPS`, `GFENV1`/`GFSHRED1`)
- **`#![no_std]` Status:** `#![no_std]` interval logic (`core_m0`); `std` Postgres `tstzrange` & KMS erasure
- **Backing Rust Wheel:** `sea-query` + `sqlx` (Postgres `tstzrange` / `WITHOUT OVERLAPS`) + `aws-lc-rs` (`GFENV1` / `GFSHRED1`)
- **Exported Types & Effects:**
  ```gift
  export type ValidRange = { valid_from: WallTime, valid_until: WallTime }
  export type BiTemporalRecord<T> = {
    valid_from: WallTime,
    valid_until: WallTime,
    tx_from: WallTime,
    tx_until: WallTime?,
    value: T
  }
  export type BiTemporalLog<T> = opaque { entity_id: Str<64> }

  export type Pii<T, Subject, Purpose> = opaque T
  export type SealedPii<T, Subject, Purpose> = opaque { key_id: Str<64>, envelope: AeadCiphertext }
  export type ErasureCert = opaque {
    subject_hash: Digest32,
    shredded_at: WallTime,
    fence_lsn: U64,
    cert_sig: BoundedBytes<64>
  }

  export effect BiTemporal {
    fn as_of<T: Codec>(entity_id: Str<64>, valid_at: WallTime, tx_at: WallTime) -> BiTemporalRecord<T>? ! BiTempErr with Db + Tenant
    fn append_version<T: Codec>(entity_id: Str<64>, range: ValidRange, val: T) -> Unit ! BiTempErr with Db + Tenant
    fn crypto_shred(subject_id: Str<64>) -> ErasureCert ! BiTempErr with Db + Tenant + SecretSink
  }
  ```
- **Error Types:**
  ```gift
  export type BiTempErr =
    | InvalidTimeRange(WallTime, WallTime)
    | OverlappingValidInterval
    | SubjectAlreadyShredded
    | ErasureCertFailed
  ```
- **Exact Function Signatures:**
  ```gift
  export fn intervals_overlap(a: ValidRange, b: ValidRange) -> Bool
  export fn seal_pii<T: Codec, S, P>(pii: Pii<T, S, P>, key: Secret<Digest32>, nonce: Nonce24) -> SealedPii<T, S, P> ! BiTempErr
  ```
- **Key `spec` Laws:**
  ```gift
  export spec BiTemporalLaws {
    // Non-overlapping active valid_time intervals per entity (PG WITHOUT OVERLAPS)
    property overlap_symmetric: forall a: ValidRange, b: ValidRange. intervals_overlap(a, b) == intervals_overlap(b, a) by smt
    must crypto_shred_emits_gfshred1_and_cdc_fence by dst
  }
  ```

---

### 27. `std.audit`
- **Zone:** `A` (pure `GFAUDIT1` hash-chain step) / `B` (append-only `AuditChain<E>` sink)
- **`#![no_std]` Status:** `#![no_std]` `AuditEntry<E>` & `verify_chain_step`; `std` append-only Postgres/WORM sink
- **Backing Rust Wheel:** `blake3` + `minicbor` (`GFAUDIT1`)
- **Exported Types & Effects:**
  ```gift
  export type AuditSeq = opaque U64
  export type AuditEntry<E: Codec> = {
    seq: AuditSeq,
    prev_hash: Digest32,
    entry_hash: Digest32,
    tenant_id: Str<64>,
    actor_id: Str<64>,
    occurred_at: WallTime,
    event: E
  }
  export type AuditChain<E: Codec> = opaque { head_seq: AuditSeq, head_hash: Digest32 }

  export effect Audit {
    fn append<E: Codec + ObsSafe>(event: E) -> AuditEntry<E> ! AuditErr with Tenant
    fn verify_range<E: Codec>(from_seq: AuditSeq, to_seq: AuditSeq) -> Bool ! AuditErr with Tenant
  }
  ```
- **Error Types:**
  ```gift
  export type AuditErr =
    | HashChainBroken(AuditSeq)
    | AppendSinkUnavailable
    | NonObsSafeAuditEvent
  ```
- **Exact Function Signatures:**
  ```gift
  export fn compute_entry_hash<E: Codec>(
    seq: AuditSeq,
    prev_hash: Digest32,
    tenant_id: Str<64>,
    occurred_at: WallTime,
    event: E
  ) -> Digest32 ! AuditErr
  export fn verify_chain_link<E: Codec>(prev: AuditEntry<E>, next: AuditEntry<E>) -> Bool
  ```
- **Key `spec` Laws:**
  ```gift
  export spec AuditLaws {
    // Tamper-evident hash chain: next.prev_hash == prev.entry_hash && next.seq == prev.seq + 1
    property<E: Codec> chain_link_contiguous:
      forall a: AuditEntry<E>, b: AuditEntry<E>. verify_chain_link(a, b) ==> (b.prev_hash == a.entry_hash) by smt
    forbid secret_in_audit_entry // E-IFC-SECRET-LEAK
  }
  ```

---

### 28. `std.ai`
- **Zone:** `C` (`host_rt` LLM/MCP/Vector clients) / `A` (deterministic policy, conservation & HITL airlock gates)
- **`#![no_std]` Status:** `std` (`host_rt` — `reqwest`, `rmcp`, `pgvector`, `qdrant-client`) + `SimLlm` prompt-injection DST
- **Backing Rust Wheel:** `reqwest` + `rmcp` (MCP) + `pgvector` / `qdrant-client` + `SimLlm` (DST)
- **Exported Types & Effects:**
  ```gift
  export type ModelId = opaque Str<64>
  export type PromptText = opaque Str<4096>
  export type ToolCallSpec = {
    tool_name: Str<64>,
    args_cbor: Bytes,
    requires_hitl: Bool
  }
  export type AgentProposal<T> = {
    proposal_id: Str<64>,
    model: ModelId,
    structured: T,
    tool_calls: Vec<ToolCallSpec>
  }
  export type HitlApproval = opaque { approver_id: Str<64>, approved_at: WallTime }

  export effect Ai {
    fn propose<T: Codec>(model: ModelId, prompt: PromptText) -> Untrusted<AgentProposal<T>> ! AiErr with Tenant
    fn request_hitl<T>(proposal: Untrusted<AgentProposal<T>>, reason: Str<128>) -> HitlApproval ! AiErr with Session<TenantAdmin> + Tenant
  }
  ```
- **Error Types:**
  ```gift
  export type AiErr =
    | ModelTimeout
    | StructuredDecodeFailed
    | PolicyAirlockRejected(Str<64>)
    | HitlDenied
    | PromptInjectionDetected
  ```
- **Exact Function Signatures:**
  ```gift
  export fn validate_proposal<T, E>(
    raw: Untrusted<AgentProposal<T>>,
    policy: AgentProposal<T> => Bool ! E
  ) -> Verified<AgentProposal<T>> ! (E | AiErr)
  ```
- **Key `spec` Laws:**
  ```gift
  export spec AiLaws {
    // Mode 3 Airlock: Untrusted<AgentProposal<T>> can NEVER invoke Db.tx or Money transfers without validate_proposal
    forbid untrusted_ai_proposal_direct_write
    must ai_write_actions_pass_sim_llm_prompt_injection_dst by dst
  }
  ```

---

### 29. `std.observe`
- **Zone:** `A` (`ObsSafe<T>` & `BoundedCardinality` compile-time gates) / `C` (`opentelemetry-rust`, `rtrb`, `GFTREC01`)
- **`#![no_std]` Status:** `#![no_std]` `ObsSafe<T>` / `BoundedCardinality` / `rtrb` SPSC ring; `std` OTel exporter
- **Backing Rust Wheel:** `opentelemetry-rust` + `rtrb` (wait-free SPSC) + `GFTREC01` flight recorder
- **Exported Types & Effects:**
  ```gift
  export effect ObsSafe<T>: !CPS {
    fn fmt_obs<const N: UInt>(val: T, var out: TextBuf<N>) -> Unit ! TextErr
  }
  export effect BoundedCardinality<T>: !CPS {
    const MAX_CARDINALITY: U32
  }

  export type MetricName = opaque Str<64>
  export type LogLevel = Trace | Debug | Info | Warn | Error

  export effect Observe {
    fn log<T: ObsSafe>(level: LogLevel, msg: Str<128>, fields: T) -> Unit
    fn span<T, E>(name: Str<64>, body: Unit => T ! E) -> T ! E
    fn counter_inc<L: BoundedCardinality + ObsSafe>(name: MetricName, labels: L, delta: U64) -> Unit
    fn record_flight_slice(tag: Str<32>) -> SpanId
  }
  ```
- **Error Types:**
  ```gift
  export type ObserveErr =
    | RingBufferDropped(U64)
    | SecretLeakBlocked            // E-OBS-SECRET-LEAK
    | UnboundedCardinalityBlocked  // E-OBS-UNBOUNDED-CARDINALITY
  ```
- **Exact Function Signatures:**
  ```gift
  export const fn metric_name(raw: Str<64>) -> MetricName
  ```
- **Key `spec` Laws:**
  ```gift
  export spec ObserveLaws {
    forbid secret_in_obs_safe // E-OBS-SECRET-LEAK
    forbid unbounded_label_cardinality // E-OBS-UNBOUNDED-CARDINALITY
  }
  ```

---

### 30. `std.plugin`
- **Zone:** `C` (`host_rt` sandboxed host extensions via `GFPLG1` / `wasmtime`)
- **`#![no_std]` Status:** `std` (`host_rt` — `gift-vm` `GFVM1` Role 2 + `wasmtime` `wasm32-wasip2` WIT)
- **Backing Rust Wheel:** `gift-vm` (`GFPLG1` weighted fuel + `SafeBumpSlab`) + `wasmtime` (`wasm32-wasip2`)
- **Exported Types & Effects:**
  ```gift
  export type PluginId = opaque Str<64>
  export type PluginVersion = { major: U16, minor: U16, patch: U16 }
  export type FuelBudget = opaque U64

  export type PluginManifest = {
    plugin_id: PluginId,
    version: PluginVersion,
    bytecode_sha256: Digest32,
    fuel_budget: FuelBudget,
    max_slab_bytes: UInt
  }

  export effect Plugin {
    fn invoke<In: Codec, Out: Codec>(
      manifest: PluginManifest,
      fn_name: Str<64>,
      input: In
    ) -> Untrusted<Out> ! PluginErr with Tenant
    fn hot_reload(manifest: PluginManifest, artifact: Untrusted<Bytes>) -> Unit ! PluginErr with Session<TenantAdmin> + Tenant
  }
  ```
- **Error Types:**
  ```gift
  export type PluginErr =
    | FuelExhausted(FuelBudget)
    | SlabOom(UInt)
    | DigestMismatch(Digest32)
    | SandboxTrap(Str<64>)
    | PluginNotLoaded(PluginId)
  ```
- **Exact Function Signatures:**
  ```gift
  export const fn fuel_budget(units: U64) -> FuelBudget
  ```
- **Key `spec` Laws:**
  ```gift
  export spec PluginLaws {
    // Plugin outputs are strictly Untrusted<Out> and fuel/memory-bounded
    must Plugin.invoke(m, f, inp) ==> fuel_consumed <= m.fuel_budget by smt
    forbid plugin_ambient_fs_or_net_escape
  }
  ```

---

## Appendix — 30-Module Master Summary Matrix

| # | Module | Zone | `#![no_std]` Status | Primary Backing Rust Wheel(s) | Core Security / Verification Guarantee |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `std.core` | A | `#![no_std]` | `gift-core-axioms` | `Untrusted<T>` / `Verified<T>` / `StaleView<T, M>` |
| 2 | `std.ops` | A | `#![no_std]` | `gift-core-axioms` | `Eq`/`Ord`/`Hash`/`Into` via `coherent handle` (0% vtable) |
| 3 | `std.num` | A | `#![no_std]` | `gift-core-axioms::kernels` | `Decimal<S>`, `0x08 EuclidScale`, `Wrap<U>`/`Sat<U>` |
| 4 | `std.money` | A | `#![no_std]` | `gift-core-axioms::kernels` | `Money<C: Currency>`, `FxQuote`/`FxLeg` conservation |
| 5 | `std.time` | A/B | `#![no_std]` core | `jiff`, `SimClock` | `WallTime`/`MonoTime`/`Duration` (SI-only, no civil `Duration`) |
| 6 | `std.text` | A/B | `#![no_std]` core | `regex-automata` | `Str<N>`, Unicode 16 UTS#39, linear-time `StaticDfa` |
| 7 | `std.bytes` | A/B | `#![no_std]` core | `minicbor`, `ciborium` | `GFCBOR1` CDE canonical CBOR, depth/prealloc DoS caps |
| 8 | `std.coll` | A/B | `#![no_std]` core | `gift-core-axioms::coll` | SoA `BoundedVec`/`BoundedMap`/`BoundedSet`, `split_at_mut` |
| 9 | `std.err` | A | `#![no_std]` | `gift-core-axioms::err` | 4-way Outcome Lattice `Ok < Fail < Cancel < Halt` |
| 10 | `std.reflect` | A (`P3.75`) | `#![no_std]` comptime | `gift-vm` Role 4 | `opaque` firewall + `Secret<T>` redaction (+0 Wall 2 LOC) |
| 11 | `std.conc` | B | `#![no_std]` core | `rtrb`, `crossbeam`, `SimRuntime` | `parallel`/`race` + affine `Cont` `ScopeLease` LIFO unwind |
| 12 | `std.durable` | B | `#![no_std]` core | `PersistedCps<S>`, `GSP2` | 3-tier E2, `DurableLease`, 8-Law Recovery Algebra |
| 13 | `std.db` | B/C | `#![no_std]` AST | `sea-query`, `sqlx`, `MemDb` | `Db.tx(idempotency:)`, `RelPlan`, keyset, typestate CAS |
| 14 | `std.events` | B/C | `#![no_std]` core | `rdkafka`, `async-nats`, `aws-sdk-sqs` | Symmetric outbox/inbox, `SchemaGate`, `WatermarkTracker` |
| 15 | `std.auth` | B/C | `#![no_std]` core | `jsonwebtoken`, `spicedb`, `openfga` | Rank-2 `'t` `Session<out Role> + Tenant`, `ZedToken` ReBAC |
| 16 | `std.crypto` | A/C | `#![no_std]` core | `aws-lc-rs`, `blake3`, `sha2`, `subtle`, `zeroize` | `Secret<T>` TINI non-interference, `GFENV1` AEAD |
| 17 | `std.cache` | B/C | `#![no_std]` core | `moka`, `fred`, `singleflight-async` | `StaleCache<T>`, O(1) tag generation invalidation |
| 18 | `std.ratelimit` | A/B/C | `#![no_std]` core | `governor`, Valkey Lua | Pure GCRA `gcra_step` + `FailClosed`/`DegradeToLocal` |
| 19 | `std.flags` | B/C | `#![no_std]` core | `open-feature` (`flagd`/`ld`/`unleash`) | `eval_pinned` into `CpsFrameHeader.pinned_flags` |
| 20 | `std.cron` | A/B/C | `#![no_std]` core | `jiff`, `croner` | Static UTC-anchor ban, pinned `TzDb`, BLAKE3 CAS |
| 21 | `std.search` | B/C | `std` (`host_rt`) | `tantivy`, `meilisearch-sdk`, `opensearch` | Pre-RRF tenant filter, deterministic `ScaledI64` RRF |
| 22 | `std.analytics` | B/C | `std` (`host_rt`) | `duckdb`, `arrow`, `clickhouse`, `feldera/dbsp` | Tenant-pushed OLAP over `GFCAS2` -> `StaleView<Untrusted>` |
| 23 | `std.cdc` | B/C | `#![no_std]` core | `pgoutput`, Debezium | Dual-lane CDC + GDPR anti-resurrection LSN fence |
| 24 | `std.stream` | A/C | `#![no_std]` core | `blake3` (`GFCAS2`) | Bounded pull-streams + 50GB+ Merkle `CasStreamRef` |
| 25 | `std.reconcile` | A/B/C | `#![no_std]` core | `csv`, `quick-xml`, `mt940` | 3-way ledger/gateway/bank reconciliation + 4-class breaks |
| 26 | `std.bitemporal` | A/B | `#![no_std]` core | `sqlx` (`tstzrange`), `aws-lc-rs` | `BiTemporalLog<T>`, `WITHOUT OVERLAPS`, `GFSHRED1` |
| 27 | `std.audit` | A/B | `#![no_std]` core | `blake3`, `minicbor` (`GFAUDIT1`) | Tamper-evident hash chain + `ObsSafe` enforcement |
| 28 | `std.ai` | A/C | `std` (`host_rt`) | `reqwest`, `rmcp`, `qdrant-client`, `SimLlm` | `Untrusted<AgentProposal>` airlock + HITL + DST |
| 29 | `std.observe` | A/C | `#![no_std]` core | `opentelemetry-rust`, `rtrb` | `ObsSafe<T>`, `BoundedCardinality`, `GFTREC01` |
| 30 | `std.plugin` | C | `std` (`host_rt`) | `gift-vm` (`GFPLG1`), `wasmtime` | Fuel + `SafeBumpSlab` + `Untrusted<Out>` isolation |
